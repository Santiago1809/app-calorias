//! SQLite adapter: local meal log and key/value settings.

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use crate::barcode::{Barcode, CachedProduct, CachedProductImage, Product};
use crate::domain::{DailySummary, FoodItem, Meal, Nutrients, PortionUnit};
use crate::history::GoalEntry;
use crate::plan::{DailyIntake, Measurement, PlanError, Profile};
use crate::routine::{RoutineError, RoutineRecord};
use crate::routine_log::{
    ExerciseLog, ExerciseLogError, normalize_exercise_name, validate_exercise_log,
    validate_log_date,
};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("validation error: {0}")]
    Validation(#[from] PlanError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("corrupted stored profile: {0}")]
    CorruptProfile(String),
    #[error("routine validation error: {0}")]
    Routine(#[from] RoutineError),
    #[error("corrupted stored routine: {0}")]
    CorruptRoutine(String),
    #[error("{0}")]
    ExerciseLog(#[from] ExerciseLogError),
    #[error("producto inválido: {0}")]
    InvalidProduct(String),
    #[error("meta inválida: {0}")]
    InvalidGoal(String),
    #[error("random number generator failed")]
    Rng,
}

const SCHEMA: &str = "
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS meals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL,
    eaten_at_unix INTEGER NOT NULL,
    backup_id TEXT
);

CREATE INDEX IF NOT EXISTS idx_meals_date ON meals(date);

CREATE TABLE IF NOT EXISTS meal_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    grams REAL NOT NULL,
    kcal REAL NOT NULL,
    protein_g REAL NOT NULL,
    carbs_g REAL NOT NULL,
    fat_g REAL NOT NULL,
    unit TEXT NOT NULL DEFAULT 'g'
);

CREATE INDEX IF NOT EXISTS idx_meal_items_meal ON meal_items(meal_id);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS measurements (
    date TEXT PRIMARY KEY,
    weight_kg REAL NOT NULL,
    waist_cm REAL,
    neck_cm REAL,
    hip_cm REAL
);

CREATE TABLE IF NOT EXISTS exercise_logs (
    date TEXT NOT NULL,
    day_index INTEGER NOT NULL,
    exercise_name TEXT NOT NULL,
    kg REAL,
    sets_mask INTEGER NOT NULL,
    PRIMARY KEY (date, day_index, exercise_name)
);

CREATE INDEX IF NOT EXISTS idx_exercise_logs_name_date
    ON exercise_logs(exercise_name, date);

CREATE TABLE IF NOT EXISTS barcode_cache (
    barcode TEXT PRIMARY KEY,
    product_json TEXT NOT NULL,
    fetched_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS custom_products (
    barcode TEXT PRIMARY KEY,
    product_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    unit TEXT NOT NULL DEFAULT 'g'
);

CREATE TABLE IF NOT EXISTS product_images (
    barcode TEXT PRIMARY KEY,
    mime TEXT NOT NULL,
    bytes BLOB NOT NULL,
    fetched_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS goal_history (
    date TEXT PRIMARY KEY,
    kcal REAL NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_state (
    kind TEXT NOT NULL,
    local_id TEXT NOT NULL,
    record_id TEXT NOT NULL,
    fingerprint TEXT,
    seq INTEGER,
    edited_at_ms INTEGER NOT NULL DEFAULT 0,
    device_id TEXT NOT NULL,
    pending INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0,
    schema_version INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (kind, local_id)
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_sync_state_record_id ON sync_state(record_id);

CREATE TABLE IF NOT EXISTS sync_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

pub struct MealLog {
    pub(crate) conn: Connection,
}

impl MealLog {
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        Self::with_connection(conn)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::with_connection(conn)
    }

    fn with_connection(conn: Connection) -> Result<Self, StoreError> {
        // Both the UI connection and the sync worker connection wait for a
        // concurrent writer instead of failing with "database is locked".
        conn.busy_timeout(std::time::Duration::from_secs(30))?;
        let _: String = conn
            .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
            .unwrap_or_default();
        conn.execute_batch(SCHEMA)?;
        migrate_unit_columns(&conn)?;
        migrate_backup_ids(&conn)?;
        Ok(Self { conn })
    }

    pub fn add_meal(&mut self, meal: &Meal) -> Result<i64, StoreError> {
        let backup_id = new_random_backup_id()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO meals (date, eaten_at_unix, backup_id) VALUES (?1, ?2, ?3)",
            params![meal.date, meal.eaten_at_unix, backup_id],
        )?;
        let id = tx.last_insert_rowid();
        for (position, item) in meal.items.iter().enumerate() {
            insert_item(&tx, id, position as i64, item)?;
        }
        tx.commit()?;
        Ok(id)
    }

    /// Fills a stable backup id for any legacy row still missing one.
    pub(crate) fn ensure_backup_ids(&self) -> Result<(), StoreError> {
        backfill_missing_backup_ids(&self.conn)?;
        Ok(())
    }

    /// Whether this install already holds any user data (S49 first-run).
    /// The tutorial setting itself is ignored so a saved step never hides data.
    pub fn has_user_data(&self) -> Result<bool, StoreError> {
        for table in [
            "meals",
            "meal_items",
            "measurements",
            "exercise_logs",
            "goal_history",
            "barcode_cache",
            "custom_products",
            "product_images",
            "sync_state",
            "sync_meta",
        ] {
            let exists: i64 = self.conn.query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM {table})"),
                [],
                |row| row.get(0),
            )?;
            if exists != 0 {
                return Ok(true);
            }
        }
        let setting: i64 = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE key <> 'tutorial')",
            [],
            |row| row.get(0),
        )?;
        Ok(setting != 0)
    }

    pub fn meals_on(&self, date: &str) -> Result<Vec<Meal>, StoreError> {
        let mut meals_stmt = self.conn.prepare(
            "SELECT id, eaten_at_unix FROM meals WHERE date = ?1 ORDER BY eaten_at_unix, id",
        )?;
        let rows = meals_stmt.query_map(params![date], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut meals = Vec::new();
        for row in rows {
            let (id, eaten_at_unix) = row?;
            meals.push(Meal {
                id: Some(id),
                date: date.to_owned(),
                eaten_at_unix,
                items: self.items_for(id)?,
            });
        }
        Ok(meals)
    }

    fn items_for(&self, meal_id: i64) -> Result<Vec<FoodItem>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT name, grams, kcal, protein_g, carbs_g, fat_g, unit
             FROM meal_items WHERE meal_id = ?1 ORDER BY position, id",
        )?;
        let rows = stmt.query_map(params![meal_id], |row| {
            let unit: String = row.get(6)?;
            Ok(FoodItem {
                name: row.get(0)?,
                grams: row.get(1)?,
                nutrients: Nutrients {
                    kcal: row.get(2)?,
                    protein_g: row.get(3)?,
                    carbs_g: row.get(4)?,
                    fat_g: row.get(5)?,
                },
                unit: PortionUnit::from_str_lossy(&unit),
                source: None,
            })
        })?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn delete_meal(&mut self, id: i64) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM meal_items WHERE meal_id = ?1", params![id])?;
        tx.execute("DELETE FROM meals WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn daily_summary(&self, date: &str, goal_kcal: f64) -> Result<DailySummary, StoreError> {
        let meals = self.meals_on(date)?;
        Ok(DailySummary::from_meals(date, &meals, goal_kcal))
    }

    /// Records the daily goal for a local date; one row per date, latest write wins.
    pub fn record_goal(&mut self, date: &str, kcal: f64) -> Result<(), StoreError> {
        if !crate::history::is_valid_date(date) {
            return Err(StoreError::InvalidGoal(format!("fecha inválida: {date}")));
        }
        if !kcal.is_finite() || kcal <= 0.0 {
            return Err(StoreError::InvalidGoal(format!("kcal inválida: {kcal}")));
        }
        self.conn.execute(
            "INSERT INTO goal_history (date, kcal) VALUES (?1, ?2)
             ON CONFLICT(date) DO UPDATE SET kcal = excluded.kcal",
            params![date, kcal],
        )?;
        Ok(())
    }

    /// Goal history ordered by date ascending (oldest first).
    pub fn goal_history(&self) -> Result<Vec<GoalEntry>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT date, kcal FROM goal_history ORDER BY date ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok(GoalEntry {
                date: row.get(0)?,
                kcal: row.get(1)?,
            })
        })?;
        let mut goals = Vec::new();
        for row in rows {
            goals.push(row?);
        }
        Ok(goals)
    }

    /// Total logged kcal per local date, used by the adaptive TDEE estimate.
    pub fn intake_by_day(&self) -> Result<Vec<DailyIntake>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT m.date, COALESCE(SUM(mi.kcal), 0)
             FROM meals m JOIN meal_items mi ON mi.meal_id = m.id
             GROUP BY m.date ORDER BY m.date ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(DailyIntake {
                date: row.get(0)?,
                kcal: row.get(1)?,
            })
        })?;
        let mut days = Vec::new();
        for row in rows {
            days.push(row?);
        }
        Ok(days)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        let value = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(value)
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn save_profile(&mut self, profile: &Profile) -> Result<(), StoreError> {
        profile.validate()?;
        let json = serde_json::to_string(profile)?;
        self.set_setting("profile", &json)
    }

    pub fn load_profile(&self) -> Result<Option<Profile>, StoreError> {
        let Some(json) = self.get_setting("profile")? else {
            return Ok(None);
        };
        let profile: Profile = serde_json::from_str(&json)
            .map_err(|error| StoreError::CorruptProfile(error.to_string()))?;
        profile.validate()?;
        Ok(Some(profile))
    }

    pub fn save_routine(&mut self, record: &RoutineRecord) -> Result<(), StoreError> {
        let record = record.normalized();
        record.validate()?;
        let json = serde_json::to_string(&record)?;
        self.set_setting("routine", &json)
    }

    pub fn load_routine(&self) -> Result<Option<RoutineRecord>, StoreError> {
        let Some(json) = self.get_setting("routine")? else {
            return Ok(None);
        };
        let record: RoutineRecord = serde_json::from_str(&json)
            .map_err(|error| StoreError::CorruptRoutine(error.to_string()))?;
        record.validate()?;
        Ok(Some(record.normalized()))
    }

    pub fn upsert_measurement(&mut self, measurement: &Measurement) -> Result<(), StoreError> {
        measurement.validate()?;
        self.conn.execute(
            "INSERT INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(date) DO UPDATE SET
                weight_kg = excluded.weight_kg,
                waist_cm = excluded.waist_cm,
                neck_cm = excluded.neck_cm,
                hip_cm = excluded.hip_cm",
            params![
                measurement.date,
                measurement.weight_kg,
                measurement.waist_cm,
                measurement.neck_cm,
                measurement.hip_cm,
            ],
        )?;
        Ok(())
    }

    pub fn list_measurements(&self) -> Result<Vec<Measurement>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT date, weight_kg, waist_cm, neck_cm, hip_cm
             FROM measurements ORDER BY date ASC",
        )?;
        let rows = stmt.query_map([], measurement_from_row)?;
        let mut measurements = Vec::new();
        for row in rows {
            measurements.push(row?);
        }
        Ok(measurements)
    }

    pub fn save_exercise_log(
        &mut self,
        date: &str,
        day_index: u8,
        exercise_name: &str,
        kg: Option<f64>,
        sets_mask: u16,
    ) -> Result<ExerciseLog, StoreError> {
        let name = validate_exercise_log(date, day_index, exercise_name, kg, sets_mask)?;
        self.conn.execute(
            "INSERT INTO exercise_logs (date, day_index, exercise_name, kg, sets_mask)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(date, day_index, exercise_name) DO UPDATE SET
                kg = excluded.kg,
                sets_mask = excluded.sets_mask",
            params![date, i64::from(day_index), name, kg, i64::from(sets_mask)],
        )?;
        Ok(ExerciseLog {
            date: date.to_owned(),
            day_index,
            exercise_name: name,
            kg,
            sets_mask,
        })
    }

    pub fn exercise_logs_on(&self, date: &str) -> Result<Vec<ExerciseLog>, StoreError> {
        validate_log_date(date)?;
        let mut stmt = self.conn.prepare(
            "SELECT date, day_index, exercise_name, kg, sets_mask
             FROM exercise_logs WHERE date = ?1
             ORDER BY day_index ASC, exercise_name ASC",
        )?;
        let rows = stmt.query_map(params![date], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<f64>>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?;
        let mut logs = Vec::new();
        for row in rows {
            let (date, day_index, exercise_name, kg, sets_mask) = row?;
            let day_index = u8::try_from(day_index)
                .map_err(|_| ExerciseLogError::Invalid("Día de rutina inválido".into()))?;
            let sets_mask = u16::try_from(sets_mask)
                .map_err(|_| ExerciseLogError::Invalid("Máscara de series inválida".into()))?;
            validate_exercise_log(&date, day_index, &exercise_name, kg, sets_mask)?;
            logs.push(ExerciseLog {
                date,
                day_index,
                exercise_name,
                kg,
                sets_mask,
            });
        }
        Ok(logs)
    }

    /// Latest recorded load for an exercise on a date strictly before `date`.
    pub fn last_load_before(
        &self,
        exercise_name: &str,
        date: &str,
    ) -> Result<Option<(f64, String)>, StoreError> {
        validate_log_date(date)?;
        let name = normalize_exercise_name(exercise_name)?;
        let found = self
            .conn
            .query_row(
                "SELECT kg, date FROM exercise_logs
                 WHERE exercise_name = ?1 AND date < ?2 AND kg IS NOT NULL
                 ORDER BY date DESC, day_index DESC LIMIT 1",
                params![name, date],
                |row| Ok((row.get::<_, f64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        Ok(found)
    }

    /// Latest previous load per exercise name, keyed by normalized name.
    pub fn last_loads_before(
        &self,
        exercise_names: &[String],
        date: &str,
    ) -> Result<std::collections::HashMap<String, (f64, String)>, StoreError> {
        validate_log_date(date)?;
        let mut unique = std::collections::BTreeSet::new();
        for name in exercise_names {
            unique.insert(normalize_exercise_name(name)?);
        }
        let mut result = std::collections::HashMap::new();
        for name in unique {
            if let Some(found) = self.last_load_before(&name, date)? {
                result.insert(name, found);
            }
        }
        Ok(result)
    }

    pub fn cache_product(
        &mut self,
        product: &Product,
        fetched_at_unix: i64,
    ) -> Result<(), StoreError> {
        if !product.is_valid() {
            return Err(StoreError::InvalidProduct(product.barcode.clone()));
        }
        let json = serde_json::to_string(product)?;
        self.conn.execute(
            "INSERT INTO barcode_cache (barcode, product_json, fetched_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(barcode) DO UPDATE SET
                product_json = excluded.product_json,
                fetched_at = excluded.fetched_at",
            params![product.barcode, json, fetched_at_unix.to_string()],
        )?;
        Ok(())
    }

    /// Reads a cached product; corrupted or invalid rows are ignored as `None`.
    pub fn cached_product(
        &self,
        barcode: &Barcode,
    ) -> Result<Option<CachedProduct>, StoreError> {
        let row = self
            .conn
            .query_row(
                "SELECT product_json, fetched_at FROM barcode_cache WHERE barcode = ?1",
                params![barcode.as_str()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        let Some((json, fetched_at)) = row else {
            return Ok(None);
        };
        let Ok(fetched_at_unix) = fetched_at.trim().parse::<i64>() else {
            return Ok(None);
        };
        let Ok(product) = serde_json::from_str::<Product>(&json) else {
            return Ok(None);
        };
        if product.barcode != barcode.as_str() || !product.is_valid() {
            return Ok(None);
        }
        Ok(Some(CachedProduct {
            product,
            fetched_at_unix,
        }))
    }

    /// Saves a user-entered product for a barcode; requires valid nutrition with kcal.
    pub fn save_custom_product(&mut self, product: &Product) -> Result<(), StoreError> {
        if !product.is_valid() || !product.has_nutrition() {
            return Err(StoreError::InvalidProduct(product.barcode.clone()));
        }
        let json = serde_json::to_string(product)?;
        let updated_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.conn.execute(
            "INSERT INTO custom_products (barcode, product_json, updated_at, unit)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(barcode) DO UPDATE SET
                product_json = excluded.product_json,
                updated_at = excluded.updated_at,
                unit = excluded.unit",
            params![product.barcode, json, updated_at, product.unit.as_str()],
        )?;
        Ok(())
    }

    /// Reads a manually saved product; corrupted or invalid rows are ignored as `None`.
    pub fn custom_product(&self, barcode: &Barcode) -> Result<Option<Product>, StoreError> {
        let row = self
            .conn
            .query_row(
                "SELECT product_json, unit FROM custom_products WHERE barcode = ?1",
                params![barcode.as_str()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        let Some((json, unit)) = row else {
            return Ok(None);
        };
        let Ok(mut product) = serde_json::from_str::<Product>(&json) else {
            return Ok(None);
        };
        if product.barcode != barcode.as_str() || !product.is_valid() || !product.has_nutrition() {
            return Ok(None);
        }
        product.unit = PortionUnit::from_str_lossy(&unit);
        Ok(Some(product))
    }

    pub fn delete_custom_product(&mut self, barcode: &Barcode) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM custom_products WHERE barcode = ?1",
            params![barcode.as_str()],
        )?;
        Ok(())
    }

    pub fn cache_product_image(
        &mut self,
        barcode: &Barcode,
        mime: &str,
        bytes: &[u8],
        fetched_at_unix: i64,
    ) -> Result<(), StoreError> {
        if !crate::product_image::valid_product_image(mime, bytes) {
            return Err(StoreError::InvalidProduct(barcode.as_str().to_string()));
        }
        self.conn.execute(
            "INSERT INTO product_images (barcode, mime, bytes, fetched_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(barcode) DO UPDATE SET
                mime = excluded.mime,
                bytes = excluded.bytes,
                fetched_at = excluded.fetched_at",
            params![barcode.as_str(), mime, bytes, fetched_at_unix],
        )?;
        Ok(())
    }

    /// Reads a cached product image; corrupted rows (bad mime or bytes) are ignored.
    pub fn cached_product_image(
        &self,
        barcode: &Barcode,
    ) -> Result<Option<CachedProductImage>, StoreError> {
        let row = self
            .conn
            .query_row(
                "SELECT mime, bytes, fetched_at FROM product_images WHERE barcode = ?1",
                params![barcode.as_str()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Vec<u8>>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((mime, bytes, fetched_at_unix)) = row else {
            return Ok(None);
        };
        if !crate::product_image::valid_product_image(&mime, &bytes) {
            return Ok(None);
        }
        Ok(Some(CachedProductImage {
            mime,
            bytes,
            fetched_at_unix,
        }))
    }

    pub fn latest_measurement(&self) -> Result<Option<Measurement>, StoreError> {
        let measurement = self
            .conn
            .query_row(
                "SELECT date, weight_kg, waist_cm, neck_cm, hip_cm
                 FROM measurements ORDER BY date DESC LIMIT 1",
                [],
                measurement_from_row,
            )
            .optional()?;
        Ok(measurement)
    }
}

fn measurement_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Measurement> {
    Ok(Measurement {
        date: row.get(0)?,
        weight_kg: row.get(1)?,
        waist_cm: row.get(2)?,
        neck_cm: row.get(3)?,
        hip_cm: row.get(4)?,
    })
}

fn insert_item(conn: &Connection, meal_id: i64, position: i64, item: &FoodItem) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO meal_items
         (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g, unit)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            meal_id,
            position,
            item.name,
            item.grams,
            item.nutrients.kcal,
            item.nutrients.protein_g,
            item.nutrients.carbs_g,
            item.nutrients.fat_g,
            item.unit.as_str(),
        ],
    )?;
    Ok(())
}

fn migrate_unit_columns(conn: &Connection) -> Result<(), StoreError> {
    for table in ["meal_items", "custom_products"] {
        if !table_has_column(conn, table, "unit")? {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN unit TEXT NOT NULL DEFAULT 'g'"),
                [],
            )?;
        }
    }
    Ok(())
}

fn new_random_backup_id() -> Result<String, StoreError> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| StoreError::Rng)?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

fn backfill_missing_backup_ids(conn: &Connection) -> Result<(), StoreError> {
    let pending: Vec<(i64, String, i64)> = {
        let mut stmt = conn.prepare(
            "SELECT id, date, eaten_at_unix FROM meals WHERE backup_id IS NULL OR backup_id = '' ORDER BY id",
        )?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        out
    };
    for (id, date, eaten_at_unix) in pending {
        let mut items_stmt = conn.prepare(
            "SELECT position, name, grams, kcal, protein_g, carbs_g, fat_g, unit
             FROM meal_items WHERE meal_id = ?1 ORDER BY position, id",
        )?;
        let items = items_stmt.query_map(params![id], |row| {
            Ok(format!(
                "{}|{}|{}|{}|{}|{}|{}|{}",
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, f64>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, f64>(5)?,
                row.get::<_, f64>(6)?,
                row.get::<_, String>(7)?,
            ))
        })?;
        let mut joined = String::new();
        for item in items {
            joined.push_str(&item?);
            joined.push('\n');
        }
        let backup_id = crate::backup::stable_meal_id(id, &date, eaten_at_unix, &joined);
        conn.execute(
            "UPDATE meals SET backup_id = ?1 WHERE id = ?2 AND (backup_id IS NULL OR backup_id = '')",
            params![backup_id, id],
        )?;
    }
    Ok(())
}

fn migrate_backup_ids(conn: &Connection) -> Result<(), StoreError> {
    if !table_has_column(conn, "meals", "backup_id")? {
        conn.execute("ALTER TABLE meals ADD COLUMN backup_id TEXT", [])?;
    }
    backfill_missing_backup_ids(conn)?;
    conn.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_meals_backup_id ON meals(backup_id) WHERE backup_id IS NOT NULL",
        [],
    )?;
    Ok(())
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, StoreError> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, grams: f64, kcal: f64) -> FoodItem {
        FoodItem {
            name: name.into(),
            grams,
            nutrients: Nutrients {
                kcal,
                protein_g: 1.0,
                carbs_g: 2.0,
                fat_g: 3.0,
            },
            unit: PortionUnit::G,
            source: None,
        }
    }

    fn meal(date: &str, eaten_at_unix: i64, items: Vec<FoodItem>) -> Meal {
        Meal { id: None, date: date.into(), eaten_at_unix, items }
    }

    #[test]
    fn meal_with_several_items_round_trips_in_order() {
        let mut log = MealLog::open_in_memory().unwrap();
        let original = meal(
            "2026-12-18",
            1_700_000_000,
            vec![item("Arroz", 150.0, 195.0), item("Pollo", 120.0, 200.0)],
        );
        let id = log.add_meal(&original).unwrap();

        let meals = log.meals_on("2026-12-18").unwrap();
        assert_eq!(meals.len(), 1);
        assert_eq!(meals[0].id, Some(id));
        assert_eq!(meals[0].date, "2026-12-18");
        assert_eq!(meals[0].eaten_at_unix, 1_700_000_000);
        assert_eq!(meals[0].items, original.items);
    }

    #[test]
    fn meals_are_isolated_by_date_and_sorted_by_time() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.add_meal(&meal("2026-12-18", 200, vec![item("Cena", 100.0, 300.0)])).unwrap();
        log.add_meal(&meal("2026-12-18", 100, vec![item("Desayuno", 100.0, 200.0)])).unwrap();
        log.add_meal(&meal("2026-12-19", 50, vec![item("Otro día", 100.0, 400.0)])).unwrap();

        let today = log.meals_on("2026-12-18").unwrap();
        assert_eq!(today.len(), 2);
        assert_eq!(today[0].items[0].name, "Desayuno");
        assert_eq!(today[1].items[0].name, "Cena");

        let tomorrow = log.meals_on("2026-12-19").unwrap();
        assert_eq!(tomorrow.len(), 1);
        assert_eq!(tomorrow[0].items[0].name, "Otro día");

        assert!(log.meals_on("2026-12-20").unwrap().is_empty());
    }

    #[test]
    fn deleting_a_meal_removes_it_and_its_items() {
        let mut log = MealLog::open_in_memory().unwrap();
        let id = log
            .add_meal(&meal("2026-12-18", 1, vec![item("A", 10.0, 20.0), item("B", 30.0, 40.0)]))
            .unwrap();
        let other = log.add_meal(&meal("2026-12-18", 2, vec![item("C", 5.0, 6.0)])).unwrap();

        log.delete_meal(id).unwrap();

        let remaining = log.meals_on("2026-12-18").unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, Some(other));

        let orphan_items: i64 = log
            .conn
            .query_row("SELECT COUNT(*) FROM meal_items WHERE meal_id = ?1", params![id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(orphan_items, 0);
    }

    #[test]
    fn daily_summary_uses_meals_of_the_day_and_goal() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.add_meal(&meal("2026-12-18", 1, vec![item("Arroz", 100.0, 300.0)])).unwrap();
        log.add_meal(&meal("2026-12-18", 2, vec![item("Pollo", 100.0, 500.0)])).unwrap();
        log.add_meal(&meal("2026-12-19", 3, vec![item("Otro", 100.0, 1000.0)])).unwrap();

        let summary = log.daily_summary("2026-12-18", 2000.0).unwrap();
        assert_eq!(summary.date, "2026-12-18");
        assert_eq!(summary.consumed.kcal, 800.0);
        assert_eq!(summary.consumed.protein_g, 2.0);
        assert_eq!(summary.consumed.carbs_g, 4.0);
        assert_eq!(summary.consumed.fat_g, 6.0);
        assert_eq!(summary.goal_kcal, 2000.0);
        assert_eq!(summary.remaining_kcal(), 1200.0);
    }

    #[test]
    fn missing_setting_is_none_and_setting_can_be_overwritten() {
        let mut log = MealLog::open_in_memory().unwrap();
        assert_eq!(log.get_setting("goal_kcal").unwrap(), None);

        log.set_setting("goal_kcal", "2000").unwrap();
        assert_eq!(log.get_setting("goal_kcal").unwrap().as_deref(), Some("2000"));

        log.set_setting("goal_kcal", "1800").unwrap();
        assert_eq!(log.get_setting("goal_kcal").unwrap().as_deref(), Some("1800"));
        assert_eq!(log.get_setting("api_key").unwrap(), None);
    }

    fn profile() -> Profile {
        use crate::plan::{ActivityLevel, Goal, Sex};
        Profile {
            sex: Sex::Female,
            birth_date: "1995-05-10".into(),
            height_cm: 165.0,
            activity_level: ActivityLevel::Moderate,
            goal: Goal::Lose,
            pace_kg_per_week: 0.5,
            target_weight_kg: Some(60.0),
        }
    }

    fn measurement(date: &str, weight_kg: f64) -> Measurement {
        Measurement {
            date: date.into(),
            weight_kg,
            waist_cm: Some(80.0),
            neck_cm: None,
            hip_cm: Some(98.0),
        }
    }

    #[test]
    fn profile_round_trips_under_settings_profile_key() {
        let mut log = MealLog::open_in_memory().unwrap();
        assert_eq!(log.load_profile().unwrap(), None);

        let original = profile();
        log.save_profile(&original).unwrap();
        let stored = log.get_setting("profile").unwrap().unwrap();
        assert!(stored.contains("\"sex\":\"female\""));
        assert_eq!(log.load_profile().unwrap(), Some(original.clone()));

        let mut invalid = original.clone();
        invalid.height_cm = 50.0;
        assert!(matches!(
            log.save_profile(&invalid),
            Err(StoreError::Validation(PlanError::HeightOutOfRange))
        ));
        assert_eq!(log.load_profile().unwrap(), Some(original));
    }

    #[test]
    fn corrupted_profile_json_returns_error_without_panicking() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.set_setting("profile", "{not valid json").unwrap();
        assert!(matches!(
            log.load_profile(),
            Err(StoreError::CorruptProfile(_))
        ));

        log.set_setting("profile", r#"{"sex":"female"}"#).unwrap();
        assert!(matches!(
            log.load_profile(),
            Err(StoreError::CorruptProfile(_))
        ));

        log.set_setting(
            "profile",
            r#"{"sex":"female","birth_date":"1995-05-10","height_cm":50.0,"activity_level":"moderate","goal":"maintain"}"#,
        )
        .unwrap();
        assert!(matches!(
            log.load_profile(),
            Err(StoreError::Validation(PlanError::HeightOutOfRange))
        ));

        let valid = profile();
        log.save_profile(&valid).unwrap();
        assert_eq!(log.load_profile().unwrap(), Some(valid));
    }

    #[test]
    fn measurement_upsert_orders_by_date_and_latest() {
        let mut log = MealLog::open_in_memory().unwrap();
        assert!(log.list_measurements().unwrap().is_empty());
        assert_eq!(log.latest_measurement().unwrap(), None);

        let jan10 = Measurement {
            date: "2026-01-10".into(),
            weight_kg: 80.0,
            waist_cm: Some(90.0),
            neck_cm: None,
            hip_cm: Some(100.0),
        };
        let jan01 = Measurement {
            date: "2026-01-01".into(),
            weight_kg: 81.0,
            waist_cm: None,
            neck_cm: Some(38.0),
            hip_cm: None,
        };
        let jan05 = Measurement {
            date: "2026-01-05".into(),
            weight_kg: 80.5,
            waist_cm: Some(90.5),
            neck_cm: None,
            hip_cm: None,
        };
        let jan05_updated = Measurement {
            date: "2026-01-05".into(),
            weight_kg: 79.5,
            waist_cm: Some(88.0),
            neck_cm: Some(38.0),
            hip_cm: None,
        };

        log.upsert_measurement(&jan10).unwrap();
        log.upsert_measurement(&jan01).unwrap();
        log.upsert_measurement(&jan05).unwrap();
        log.upsert_measurement(&jan05_updated).unwrap();

        let all = log.list_measurements().unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(
            all.iter().map(|m| m.date.as_str()).collect::<Vec<_>>(),
            vec!["2026-01-01", "2026-01-05", "2026-01-10"]
        );
        assert_eq!(all[0], jan01);
        assert_eq!(all[1], jan05_updated);
        assert_eq!(all[2], jan10);
        assert_eq!(log.latest_measurement().unwrap(), Some(jan10));
    }

    #[test]
    fn invalid_measurement_is_rejected_without_writing() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.upsert_measurement(&measurement("2026-01-01", 80.0)).unwrap();

        let invalid = measurement("2026-01-02", 20.0);
        assert!(matches!(
            log.upsert_measurement(&invalid),
            Err(StoreError::Validation(PlanError::WeightOutOfRange))
        ));
        assert_eq!(log.list_measurements().unwrap().len(), 1);

        let bad_date = measurement("2026-02-30", 80.0);
        assert!(matches!(
            log.upsert_measurement(&bad_date),
            Err(StoreError::Validation(PlanError::InvalidCalendarDate(_)))
        ));
        assert_eq!(log.list_measurements().unwrap().len(), 1);
    }

    #[test]
    fn migration_preserves_existing_meals_and_settings() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "calorias-core-migration-{}-{nanos}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);

        const OLD_SCHEMA: &str = "
            PRAGMA foreign_keys = ON;
            CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
            CREATE INDEX idx_meals_date ON meals(date);
            CREATE TABLE meal_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE,
                position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL,
                kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL
            );
            CREATE INDEX idx_meal_items_meal ON meal_items(meal_id);
            CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        ";
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(OLD_SCHEMA).unwrap();
            conn.execute(
                "INSERT INTO meals (id, date, eaten_at_unix) VALUES (?1, ?2, ?3)",
                params![1_i64, "2026-12-18", 100_i64],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![1_i64, 0_i64, "Arroz", 150.0, 195.0, 4.0, 42.0, 0.5],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)",
                params!["goal_kcal", "2000"],
            )
            .unwrap();
        }

        let mut log = MealLog::open(&path).unwrap();
        let meals = log.meals_on("2026-12-18").unwrap();
        assert_eq!(meals.len(), 1);
        assert_eq!(meals[0].id, Some(1));
        assert_eq!(meals[0].items.len(), 1);
        assert_eq!(meals[0].items[0].name, "Arroz");
        assert_eq!(log.get_setting("goal_kcal").unwrap().as_deref(), Some("2000"));

        let plan_profile = profile();
        log.save_profile(&plan_profile).unwrap();
        assert_eq!(log.load_profile().unwrap(), Some(plan_profile));

        let entry = measurement("2026-12-18", 70.0);
        log.upsert_measurement(&entry).unwrap();
        assert_eq!(log.latest_measurement().unwrap(), Some(entry));
        assert_eq!(log.list_measurements().unwrap().len(), 1);

        drop(log);
        std::fs::remove_file(&path).unwrap();
    }

    fn routine_record(generated_at: &str) -> RoutineRecord {
        use crate::routine::{Exercise, Routine, RoutineDay, RoutinePreferences, RoutineRecord};
        RoutineRecord {
            routine: Routine {
                name: "Fuerza total".into(),
                summary: "Rutina de 4 días".into(),
                goal: "lose".into(),
                days_per_week: 4,
                days: (1..=4)
                    .map(|d| RoutineDay {
                        label: format!("Día {d}"),
                        focus: "Fuerza".into(),
                        warmup: Some("Movilidad 5 minutos".into()),
                        exercises: vec![Exercise {
                            name: "Sentadilla".into(),
                            sets: 4,
                            reps: "8-12".into(),
                            kind: None,
                            reference_id: None,
                            rest_seconds: Some(90),
                            notes: Some("Rodillas alineadas".into()),
                        }],
                    })
                    .collect(),
                progression: "Sube carga al completar el rango".into(),
                notes: Some("Cardio suave 20 minutos".into()),
            },
            preferences: RoutinePreferences::default(),
            generated_at: generated_at.into(),
        }
    }

    #[test]
    fn routine_round_trips_overwrites_and_normalizes_under_settings_key() {
        let mut log = MealLog::open_in_memory().unwrap();
        assert_eq!(log.load_routine().unwrap(), None);

        let mut original = routine_record("2026-12-18");
        original.routine.name = "  Fuerza total  ".into();
        original.routine.notes = Some("   ".into());
        original.preferences.limitations = Some("  dolor de rodilla  ".into());
        log.save_routine(&original).unwrap();

        let stored = log.get_setting("routine").unwrap().unwrap();
        assert!(stored.contains("\"generated_at\":\"2026-12-18\""));
        let loaded = log.load_routine().unwrap().unwrap();
        assert_eq!(loaded.routine.name, "Fuerza total");
        assert_eq!(loaded.routine.notes, None);
        assert_eq!(loaded.preferences.limitations.as_deref(), Some("dolor de rodilla"));
        assert_eq!(loaded.generated_at, "2026-12-18");

        let mut updated = routine_record("2026-12-20");
        updated.routine.name = "Nueva rutina".into();
        updated.preferences.days_per_week = 4;
        updated.preferences.level = "intermediate".into();
        updated.preferences.session_minutes = 180;
        log.save_routine(&updated).unwrap();
        let loaded = log.load_routine().unwrap().unwrap();
        assert_eq!(loaded.routine.name, "Nueva rutina");
        assert_eq!(loaded.preferences.level, "intermediate");
        assert_eq!(loaded.preferences.session_minutes, 180);
        assert_eq!(loaded.generated_at, "2026-12-20");
    }

    #[test]
    fn routine_storage_survives_alongside_meals_settings_and_profile() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.add_meal(&meal("2026-12-18", 1, vec![item("Arroz", 100.0, 200.0)])).unwrap();
        log.set_setting("goal_kcal", "2000").unwrap();
        log.save_profile(&profile()).unwrap();
        log.upsert_measurement(&measurement("2026-12-18", 70.0)).unwrap();
        let record = routine_record("2026-12-18");
        log.save_routine(&record).unwrap();

        assert_eq!(log.load_routine().unwrap(), Some(record));
        assert_eq!(log.meals_on("2026-12-18").unwrap().len(), 1);
        assert_eq!(log.get_setting("goal_kcal").unwrap().as_deref(), Some("2000"));
        assert_eq!(log.load_profile().unwrap(), Some(profile()));
        assert_eq!(log.latest_measurement().unwrap(), Some(measurement("2026-12-18", 70.0)));
    }

    #[test]
    fn corrupted_routine_json_reports_error_without_panicking() {
        let mut log = MealLog::open_in_memory().unwrap();
        for corrupt in [
            "{not valid json",
            "null",
            "[]",
            r#"{"routine":{}}"#,
            r#"{"routine":null,"preferences":{},"generated_at":"2026-12-18"}"#,
        ] {
            log.set_setting("routine", corrupt).unwrap();
            assert!(
                matches!(log.load_routine(), Err(StoreError::CorruptRoutine(_))),
                "payload {corrupt:?} should be corrupt"
            );
        }
    }

    #[test]
    fn stored_routine_with_invalid_fields_is_rejected_by_validation() {
        let mut log = MealLog::open_in_memory().unwrap();
        let mut record = routine_record("2026-12-18");
        record.routine.days_per_week = 3;
        log.set_setting("routine", &serde_json::to_string(&record).unwrap()).unwrap();
        assert!(matches!(log.load_routine(), Err(StoreError::Routine(_))));

        let mut record = routine_record("2026-12-18");
        record.routine.days[0].exercises[0].sets = 0;
        log.set_setting("routine", &serde_json::to_string(&record).unwrap()).unwrap();
        assert!(matches!(log.load_routine(), Err(StoreError::Routine(_))));

        let record = routine_record("2026-02-30");
        log.set_setting("routine", &serde_json::to_string(&record).unwrap()).unwrap();
        assert!(matches!(log.load_routine(), Err(StoreError::Routine(_))));

        let mut record = routine_record("2026-12-18");
        record.preferences.days_per_week = 1;
        log.set_setting("routine", &serde_json::to_string(&record).unwrap()).unwrap();
        assert!(matches!(log.load_routine(), Err(StoreError::Routine(_))));
    }

    #[test]
    fn save_routine_rejects_invalid_input_and_keeps_previous_routine() {
        let mut log = MealLog::open_in_memory().unwrap();
        let original = routine_record("2026-12-18");
        log.save_routine(&original).unwrap();

        let mut bad_routine = original.clone();
        bad_routine.routine.days[0].exercises[0].sets = 0;
        assert!(matches!(log.save_routine(&bad_routine), Err(StoreError::Routine(_))));

        let mut bad_prefs = original.clone();
        bad_prefs.preferences.days_per_week = 7;
        assert!(matches!(log.save_routine(&bad_prefs), Err(StoreError::Routine(_))));

        let bad_date = routine_record("2026-13-01");
        assert!(matches!(log.save_routine(&bad_date), Err(StoreError::Routine(_))));

        let mut emptied = original.clone();
        emptied.routine.days.clear();
        emptied.routine.days_per_week = 0;
        assert!(matches!(log.save_routine(&emptied), Err(StoreError::Routine(_))));

        assert_eq!(log.load_routine().unwrap(), Some(original));
    }

    #[test]
    fn exercise_log_upsert_normalizes_name_and_keeps_dates_separate() {
        let mut log = MealLog::open_in_memory().unwrap();
        let first = log
            .save_exercise_log("2026-12-18", 1, "Press de banca con barra ", Some(60.0), 0b011)
            .unwrap();
        assert_eq!(first.exercise_name, "press de banca con barra");

        let second = log
            .save_exercise_log("2026-12-18", 1, "  PRESS   DE BANCA CON BARRA", Some(62.5), 0b1111)
            .unwrap();
        assert_eq!(second.exercise_name, "press de banca con barra");
        assert_eq!(second.kg, Some(62.5));
        assert_eq!(second.sets_mask, 0b1111);

        log.save_exercise_log("2026-12-18", 0, "Sentadilla", None, 0).unwrap();
        log.save_exercise_log("2026-12-19", 1, "Press de banca con barra", Some(65.0), 0b1)
            .unwrap();

        let today = log.exercise_logs_on("2026-12-18").unwrap();
        assert_eq!(today.len(), 2, "upsert must not duplicate rows");
        assert_eq!(today[0].day_index, 0);
        assert_eq!(today[0].exercise_name, "sentadilla");
        assert_eq!(today[0].kg, None);
        assert_eq!(today[1].exercise_name, "press de banca con barra");
        assert_eq!(today[1].kg, Some(62.5));
        assert_eq!(today[1].sets_mask, 0b1111);

        let tomorrow = log.exercise_logs_on("2026-12-19").unwrap();
        assert_eq!(tomorrow.len(), 1);
        assert_eq!(tomorrow[0].kg, Some(65.0));
        assert!(log.exercise_logs_on("2026-12-20").unwrap().is_empty());
    }

    #[test]
    fn last_load_before_uses_most_recent_previous_date_and_ignores_missing_kg_or_today() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.save_exercise_log("2026-12-15", 0, "Press de banca con barra", Some(55.0), 1)
            .unwrap();
        log.save_exercise_log("2026-12-16", 0, "Press de banca con barra", Some(60.0), 1)
            .unwrap();
        // A later entry without kg must not hide the previous load.
        log.save_exercise_log("2026-12-17", 0, "Press de banca con barra", None, 0b11)
            .unwrap();
        // Same date and future dates must never count as "última vez".
        log.save_exercise_log("2026-12-18", 0, "Press de banca con barra", Some(70.0), 1)
            .unwrap();
        log.save_exercise_log("2026-12-19", 0, "Press de banca con barra", Some(80.0), 1)
            .unwrap();
        log.save_exercise_log("2026-12-16", 1, "Sentadilla", Some(100.0), 1)
            .unwrap();

        let last = log
            .last_load_before("  press de banca con barra ", "2026-12-18")
            .unwrap();
        assert_eq!(last, Some((60.0, "2026-12-16".into())));

        assert_eq!(
            log.last_load_before("Sentadilla", "2026-12-16").unwrap(),
            None
        );
        assert_eq!(
            log.last_load_before("Sentadilla", "2026-12-17").unwrap(),
            Some((100.0, "2026-12-16".into()))
        );
        assert_eq!(
            log.last_load_before("Inexistente", "2026-12-18").unwrap(),
            None
        );
    }

    #[test]
    fn last_loads_before_batches_by_normalized_name() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.save_exercise_log("2026-12-10", 0, "Press de banca con barra", Some(50.0), 1)
            .unwrap();
        log.save_exercise_log("2026-12-12", 0, "Sentadilla", Some(90.0), 1)
            .unwrap();
        log.save_exercise_log("2026-12-18", 0, "Dominadas", Some(10.0), 1)
            .unwrap();

        let names = vec![
            "  PRESS de banca con barra".to_string(),
            "Press de banca con barra".to_string(),
            "Sentadilla".to_string(),
            "Dominadas".to_string(),
            "Inexistente".to_string(),
        ];
        let map = log.last_loads_before(&names, "2026-12-18").unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(
            map.get("press de banca con barra"),
            Some(&(50.0, "2026-12-10".into()))
        );
        assert_eq!(map.get("sentadilla"), Some(&(90.0, "2026-12-12".into())));
        assert!(!map.contains_key("dominadas"));
    }

    #[test]
    fn invalid_exercise_logs_are_rejected_without_touching_stored_data() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.save_exercise_log("2026-12-18", 2, "Remo con barra", Some(45.0), 0b111)
            .unwrap();

        let bad_kg = [
            (Some(f64::NAN), "nan"),
            (Some(f64::INFINITY), "inf"),
            (Some(f64::NEG_INFINITY), "-inf"),
            (Some(-0.01), "negative"),
            (Some(1000.01), "over max"),
        ];
        for (kg, label) in bad_kg {
            assert!(
                log.save_exercise_log("2026-12-18", 2, "Remo con barra", kg, 0).is_err(),
                "kg should fail: {label}"
            );
        }
        for mask in [1u16 << 10, 1 << 15, u16::MAX] {
            assert!(
                log.save_exercise_log("2026-12-18", 2, "Remo con barra", Some(45.0), mask)
                    .is_err(),
                "mask should fail: {mask:#b}"
            );
        }
        for bad_name in ["", "   ", "Remo\ncon barra", "Remo\u{0}", &"x".repeat(121)] {
            assert!(
                log.save_exercise_log("2026-12-18", 2, bad_name, Some(45.0), 1)
                    .is_err(),
                "name should fail: {bad_name:?}"
            );
        }
        for bad_date in ["", "2026-02-29", "2026-13-01", "2026-1-1", "2026/12/18"] {
            assert!(
                log.save_exercise_log(bad_date, 0, "Remo con barra", Some(45.0), 1)
                    .is_err(),
                "date should fail: {bad_date:?}"
            );
            assert!(log.exercise_logs_on(bad_date).is_err());
            assert!(log.last_load_before("Remo con barra", bad_date).is_err());
            assert!(log.last_loads_before(&[], bad_date).is_err());
        }
        assert!(log.save_exercise_log("2026-12-18", 7, "Remo con barra", Some(45.0), 1).is_err());
        assert!(log.save_exercise_log("2026-12-18", 255, "Remo con barra", Some(45.0), 1).is_err());
        assert!(log.last_load_before("Remo\ncon barra", "2026-12-19").is_err());

        let stored = log.exercise_logs_on("2026-12-18").unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].exercise_name, "remo con barra");
        assert_eq!(stored[0].kg, Some(45.0));
        assert_eq!(stored[0].sets_mask, 0b111);
    }

    #[test]
    fn migration_preserves_meals_routine_plan_and_reopening_is_idempotent() {
        use rusqlite::Connection;
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "calorias-core-migration-{}-{unique}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);

        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
                 CREATE INDEX idx_meals_date ON meals(date);
                 CREATE TABLE meal_items (id INTEGER PRIMARY KEY AUTOINCREMENT, meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE, position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL, kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL);
                 CREATE INDEX idx_meal_items_meal ON meal_items(meal_id);
                 CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE measurements (date TEXT PRIMARY KEY, weight_kg REAL NOT NULL, waist_cm REAL, neck_cm REAL, hip_cm REAL);
                 INSERT INTO meals (id, date, eaten_at_unix) VALUES (1, '2026-12-18', 100);
                 INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g) VALUES (1, 0, 'Avena', 80, 300, 10, 50, 6);
                 INSERT INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm) VALUES ('2026-12-18', 70, 80, 32, 98);",
            )
            .unwrap();
            let profile_json = serde_json::to_string(&profile()).unwrap();
            let routine_json = serde_json::to_string(&routine_record("2026-12-18")).unwrap();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('goal_kcal', '1900'), ('profile', ?1), ('routine', ?2)",
                params![profile_json, routine_json],
            )
            .unwrap();
        }

        let mut log = MealLog::open(&path).unwrap();
        let meals = log.meals_on("2026-12-18").unwrap();
        assert_eq!(meals.len(), 1);
        assert_eq!(meals[0].items[0].name, "Avena");
        assert_eq!(log.load_profile().unwrap(), Some(profile()));
        assert_eq!(log.load_routine().unwrap(), Some(routine_record("2026-12-18")));
        assert_eq!(log.get_setting("goal_kcal").unwrap().as_deref(), Some("1900"));
        assert_eq!(
            log.latest_measurement().unwrap(),
            Some(Measurement {
                date: "2026-12-18".into(),
                weight_kg: 70.0,
                waist_cm: Some(80.0),
                neck_cm: Some(32.0),
                hip_cm: Some(98.0),
            })
        );
        assert!(log.exercise_logs_on("2026-12-18").unwrap().is_empty());

        // Opening the same database a second time must not lose or duplicate anything.
        let mut second = MealLog::open(&path).unwrap();
        assert_eq!(second.meals_on("2026-12-18").unwrap().len(), 1);
        assert_eq!(second.load_routine().unwrap(), Some(routine_record("2026-12-18")));

        log.save_exercise_log("2026-12-18", 0, "Sentadilla", Some(80.0), 0b111)
            .unwrap();
        second
            .save_exercise_log("2026-12-18", 0, " sentadilla ", Some(82.5), 0b11)
            .unwrap();
        drop(log);

        let reopened = MealLog::open(&path).unwrap();
        let saved = reopened.exercise_logs_on("2026-12-18").unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].kg, Some(82.5));
        assert_eq!(saved[0].sets_mask, 0b11);
        assert_eq!(reopened.meals_on("2026-12-18").unwrap().len(), 1);
        assert_eq!(reopened.load_profile().unwrap(), Some(profile()));

        drop(reopened);
        drop(second);
        std::fs::remove_file(&path).unwrap();
    }
    fn cached_product_sample(barcode: &str) -> Product {
        Product {
            barcode: barcode.into(),
            name: "Crema de avellanas".into(),
            brand: Some("Marca".into()),
            per_100g: Some(Nutrients {
                kcal: 539.0,
                protein_g: 6.3,
                carbs_g: 57.5,
                fat_g: 30.9,
            }),
            serving_g: Some(15.0),
            package_g: Some(400.0),
            image_url: None,
            unit: PortionUnit::G,
        }
    }

    #[test]
    fn barcode_cache_round_trips_and_overwrites() {
        let mut log = MealLog::open_in_memory().unwrap();
        let barcode = Barcode::parse("3017620422003").unwrap();
        assert_eq!(log.cached_product(&barcode).unwrap(), None);

        let product = cached_product_sample(barcode.as_str());
        log.cache_product(&product, 1_000).unwrap();
        let cached = log.cached_product(&barcode).unwrap().unwrap();
        assert_eq!(cached.product, product);
        assert_eq!(cached.fetched_at_unix, 1_000);

        let mut updated = product.clone();
        updated.name = "Otro nombre".into();
        updated.per_100g = None;
        log.cache_product(&updated, 2_000).unwrap();
        let cached = log.cached_product(&barcode).unwrap().unwrap();
        assert_eq!(cached.product, updated);
        assert_eq!(cached.fetched_at_unix, 2_000);
        let count: i64 = log
            .conn
            .query_row("SELECT COUNT(*) FROM barcode_cache", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn corrupted_cache_json_and_bad_timestamps_are_ignored() {
        let log = MealLog::open_in_memory().unwrap();
        let barcode = Barcode::parse("3017620422003").unwrap();
        for (json, fetched) in [
            ("{not json", "1000"),
            ("null", "1000"),
            ("{}", "1000"),
            ("{\"barcode\":\"3017620422003\"}", "1000"),
            (&serde_json::to_string(&cached_product_sample("3017620422004")).unwrap(), "1000"),
            (&serde_json::to_string(&cached_product_sample("3017620422003")).unwrap(), "not-a-number"),
        ] {
            log.conn
                .execute(
                    "INSERT INTO barcode_cache (barcode, product_json, fetched_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(barcode) DO UPDATE SET product_json = excluded.product_json, fetched_at = excluded.fetched_at",
                    params![barcode.as_str(), json, fetched],
                )
                .unwrap();
            assert!(
                log.cached_product(&barcode).unwrap().is_none(),
                "row {json} / {fetched} should be ignored"
            );
        }
    }

    #[test]
    fn cache_rejects_invalid_product_without_overwriting_valid_row() {
        let mut log = MealLog::open_in_memory().unwrap();
        let barcode = Barcode::parse("3017620422003").unwrap();
        let valid = cached_product_sample(barcode.as_str());
        log.cache_product(&valid, 1_000).unwrap();

        let mut invalid = valid.clone();
        invalid.per_100g = Some(Nutrients {
            kcal: -10.0,
            ..Default::default()
        });
        assert!(matches!(
            log.cache_product(&invalid, 2_000),
            Err(StoreError::InvalidProduct(_))
        ));
        assert_eq!(log.cached_product(&barcode).unwrap().unwrap().product, valid);
    }

    #[test]
    fn migration_creates_barcode_cache_and_preserves_meals_routine_and_measurements() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "calorias-core-barcode-migration-{}-{unique}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);

        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
                 CREATE INDEX idx_meals_date ON meals(date);
                 CREATE TABLE meal_items (id INTEGER PRIMARY KEY AUTOINCREMENT, meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE, position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL, kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL);
                 CREATE INDEX idx_meal_items_meal ON meal_items(meal_id);
                 CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE measurements (date TEXT PRIMARY KEY, weight_kg REAL NOT NULL, waist_cm REAL, neck_cm REAL, hip_cm REAL);
                 CREATE TABLE exercise_logs (date TEXT NOT NULL, day_index INTEGER NOT NULL, exercise_name TEXT NOT NULL, kg REAL, sets_mask INTEGER NOT NULL, PRIMARY KEY (date, day_index, exercise_name));
                 CREATE INDEX idx_exercise_logs_name_date ON exercise_logs(exercise_name, date);
                 INSERT INTO meals (id, date, eaten_at_unix) VALUES (1, '2026-12-18', 100);
                 INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g) VALUES (1, 0, 'Avena', 80, 300, 10, 50, 6);
                 INSERT INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm) VALUES ('2026-12-18', 70, 80, 32, 98);
                 INSERT INTO exercise_logs (date, day_index, exercise_name, kg, sets_mask) VALUES ('2026-12-18', 0, 'sentadilla', 80, 7);",
            )
            .unwrap();
            let profile_json = serde_json::to_string(&profile()).unwrap();
            let routine_json = serde_json::to_string(&routine_record("2026-12-18")).unwrap();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('goal_kcal', '1900'), ('profile', ?1), ('routine', ?2)",
                params![profile_json, routine_json],
            )
            .unwrap();
        }

        let mut log = MealLog::open(&path).unwrap();
        assert_eq!(log.meals_on("2026-12-18").unwrap()[0].items[0].name, "Avena");
        assert_eq!(log.load_profile().unwrap(), Some(profile()));
        assert_eq!(log.load_routine().unwrap(), Some(routine_record("2026-12-18")));
        assert_eq!(log.get_setting("goal_kcal").unwrap().as_deref(), Some("1900"));
        assert_eq!(
            log.latest_measurement().unwrap().unwrap().weight_kg,
            70.0
        );
        assert_eq!(
            log.exercise_logs_on("2026-12-18").unwrap()[0].exercise_name,
            "sentadilla"
        );

        let barcode = Barcode::parse("3017620422003").unwrap();
        log.cache_product(&cached_product_sample(barcode.as_str()), 500)
            .unwrap();

        // Reopening twice keeps schema and data intact.
        let second = MealLog::open(&path).unwrap();
        let third = MealLog::open(&path).unwrap();
        assert_eq!(
            second.cached_product(&barcode).unwrap().unwrap().product,
            cached_product_sample(barcode.as_str())
        );
        assert_eq!(third.meals_on("2026-12-18").unwrap().len(), 1);
        assert_eq!(third.load_routine().unwrap(), Some(routine_record("2026-12-18")));
        let table_count: i64 = third
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='barcode_cache'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(table_count, 1);

        drop(third);
        drop(second);
        drop(log);
        std::fs::remove_file(&path).unwrap();
    }


    fn custom_product_sample(barcode: &str) -> Product {
        Product {
            barcode: barcode.into(),
            name: "Producto manual".into(),
            brand: Some("Marca".into()),
            per_100g: Some(Nutrients {
                kcal: 250.0,
                protein_g: 10.0,
                carbs_g: 30.0,
                fat_g: 9.0,
            }),
            serving_g: Some(25.0),
            package_g: None,
            image_url: None,
            unit: PortionUnit::G,
        }
    }

    #[test]
    fn custom_products_upsert_delete_and_reject_invalid_input() {
        let mut log = MealLog::open_in_memory().unwrap();
        let barcode = Barcode::parse("3017620422003").unwrap();
        assert_eq!(log.custom_product(&barcode).unwrap(), None);

        let mut product = custom_product_sample(barcode.as_str());
        log.save_custom_product(&product).unwrap();
        assert_eq!(log.custom_product(&barcode).unwrap().as_ref(), Some(&product));

        product.name = "Producto actualizado".into();
        product.per_100g.as_mut().unwrap().kcal = 300.0;
        log.save_custom_product(&product).unwrap();
        assert_eq!(log.custom_product(&barcode).unwrap().as_ref(), Some(&product));
        let count: i64 = log
            .conn
            .query_row("SELECT COUNT(*) FROM custom_products", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        // Without kcal cannot be saved manually.
        let mut no_kcal = custom_product_sample(barcode.as_str());
        no_kcal.per_100g = None;
        assert!(matches!(
            log.save_custom_product(&no_kcal),
            Err(StoreError::InvalidProduct(_))
        ));
        assert_eq!(log.custom_product(&barcode).unwrap().as_ref(), Some(&product));

        for mutate in [
            |p: &mut Product| p.per_100g.as_mut().unwrap().kcal = 9999.0,
            |p: &mut Product| p.per_100g.as_mut().unwrap().kcal = -1.0,
            |p: &mut Product| p.per_100g.as_mut().unwrap().protein_g = 101.0,
            |p: &mut Product| p.name = "   ".into(),
            |p: &mut Product| p.name = "mal\u{0007}nombre".into(),
            |p: &mut Product| p.serving_g = Some(0.0),
        ] {
            let mut bad = custom_product_sample(barcode.as_str());
            mutate(&mut bad);
            assert!(matches!(
                log.save_custom_product(&bad),
                Err(StoreError::InvalidProduct(_))
            ));
        }
        // Previous valid row survived all rejected writes.
        assert_eq!(log.custom_product(&barcode).unwrap().as_ref(), Some(&product));

        log.delete_custom_product(&barcode).unwrap();
        assert_eq!(log.custom_product(&barcode).unwrap(), None);
        log.delete_custom_product(&barcode).unwrap();
    }

    #[test]
    fn custom_products_ignore_corrupted_rows() {
        let log = MealLog::open_in_memory().unwrap();
        let barcode = Barcode::parse("3017620422003").unwrap();
        for raw in ["{\"barcode\":\"3017620422003\"}", "null", "not json"] {
            log.conn
                .execute(
                    "INSERT INTO custom_products (barcode, product_json, updated_at)
                     VALUES (?1, ?2, 1)
                     ON CONFLICT(barcode) DO UPDATE SET product_json = excluded.product_json",
                    params![barcode.as_str(), raw],
                )
                .unwrap();
            assert_eq!(log.custom_product(&barcode).unwrap(), None);
        }
    }

    #[test]
    fn migration_adds_custom_products_and_preserves_existing_data_across_reopens() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "calorias-core-custom-migration-{}-{unique}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);

        {
            let conn = Connection::open(&path).unwrap();
            // Schema from before T28: no custom_products table yet.
            conn.execute_batch(
                "CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
                 CREATE INDEX idx_meals_date ON meals(date);
                 CREATE TABLE meal_items (id INTEGER PRIMARY KEY AUTOINCREMENT, meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE, position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL, kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL);
                 CREATE INDEX idx_meal_items_meal ON meal_items(meal_id);
                 CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE measurements (date TEXT PRIMARY KEY, weight_kg REAL NOT NULL, waist_cm REAL, neck_cm REAL, hip_cm REAL);
                 CREATE TABLE exercise_logs (date TEXT NOT NULL, day_index INTEGER NOT NULL, exercise_name TEXT NOT NULL, kg REAL, sets_mask INTEGER NOT NULL, PRIMARY KEY (date, day_index, exercise_name));
                 CREATE INDEX idx_exercise_logs_name_date ON exercise_logs(exercise_name, date);
                 CREATE TABLE barcode_cache (barcode TEXT PRIMARY KEY, product_json TEXT NOT NULL, fetched_at TEXT NOT NULL);
                 INSERT INTO meals (id, date, eaten_at_unix) VALUES (1, '2026-12-18', 100);
                 INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g) VALUES (1, 0, 'Avena', 80, 300, 10, 50, 6);
                 INSERT INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm) VALUES ('2026-12-18', 70, 80, 32, 98);
                 INSERT INTO exercise_logs (date, day_index, exercise_name, kg, sets_mask) VALUES ('2026-12-18', 0, 'sentadilla', 80, 7);",
            )
            .unwrap();
            let profile_json = serde_json::to_string(&profile()).unwrap();
            let routine_json = serde_json::to_string(&routine_record("2026-12-18")).unwrap();
            let cached_json =
                serde_json::to_string(&cached_product_sample("3017620422003")).unwrap();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('goal_kcal', '1900'), ('profile', ?1), ('routine', ?2)",
                params![profile_json, routine_json],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO barcode_cache (barcode, product_json, fetched_at) VALUES ('3017620422003', ?1, '500')",
                params![cached_json],
            )
            .unwrap();
        }

        let mut log = MealLog::open(&path).unwrap();
        let barcode = Barcode::parse("3017620422003").unwrap();
        let custom = custom_product_sample(barcode.as_str());
        log.save_custom_product(&custom).unwrap();

        let second = MealLog::open(&path).unwrap();
        let third = MealLog::open(&path).unwrap();
        assert_eq!(third.meals_on("2026-12-18").unwrap()[0].items[0].name, "Avena");
        assert_eq!(third.load_profile().unwrap(), Some(profile()));
        assert_eq!(third.load_routine().unwrap(), Some(routine_record("2026-12-18")));
        assert_eq!(third.get_setting("goal_kcal").unwrap().as_deref(), Some("1900"));
        assert_eq!(third.latest_measurement().unwrap().unwrap().weight_kg, 70.0);
        assert_eq!(third.exercise_logs_on("2026-12-18").unwrap()[0].exercise_name, "sentadilla");
        assert_eq!(
            third.cached_product(&barcode).unwrap().unwrap().product,
            cached_product_sample("3017620422003")
        );
        assert_eq!(second.custom_product(&barcode).unwrap().as_ref(), Some(&custom));
        assert_eq!(third.custom_product(&barcode).unwrap().as_ref(), Some(&custom));

        drop(third);
        drop(second);
        drop(log);
        std::fs::remove_file(&path).unwrap();
    }

    fn sample_png() -> Vec<u8> {
        vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3]
    }

    #[test]
    fn product_images_cache_round_trips_rejects_invalid_and_ignores_corruption() {
        let mut log = MealLog::open_in_memory().unwrap();
        let barcode = Barcode::parse("3017620422003").unwrap();
        assert_eq!(log.cached_product_image(&barcode).unwrap(), None);

        let png = sample_png();
        log.cache_product_image(&barcode, "image/png", &png, 1_000).unwrap();
        let cached = log.cached_product_image(&barcode).unwrap().unwrap();
        assert_eq!(cached.mime, "image/png");
        assert_eq!(cached.bytes, png);
        assert_eq!(cached.fetched_at_unix, 1_000);
        assert!(cached.is_fresh(1_000));
        assert!(cached.is_fresh(1_000 + crate::barcode::CACHE_MAX_AGE_SECS - 1));
        assert!(!cached.is_fresh(1_000 + crate::barcode::CACHE_MAX_AGE_SECS));

        // Invalid mime/bytes are rejected on write and do not overwrite a valid row.
        for (mime, bytes) in [
            ("image/gif", png.clone()),
            ("image/jpeg", png.clone()),
            ("image/png", b"not an image".to_vec()),
            ("image/png", Vec::new()),
            ("image/png", vec![0u8; crate::product_image::IMAGE_MAX_BYTES + 1]),
        ] {
            assert!(log.cache_product_image(&barcode, mime, &bytes, 2_000).is_err());
        }
        assert_eq!(log.cached_product_image(&barcode).unwrap().unwrap().bytes, png);

        // Corrupted rows are ignored instead of breaking lookups.
        for (mime, bytes) in [
            ("image/jpeg", b"<html>fake</html>".to_vec()),
            ("text/plain", png.clone()),
            ("image/png", vec![0, 1, 2, 3]),
        ] {
            log.conn
                .execute(
                    "INSERT INTO product_images (barcode, mime, bytes, fetched_at)
                     VALUES (?1, ?2, ?3, 5)
                     ON CONFLICT(barcode) DO UPDATE SET mime = excluded.mime, bytes = excluded.bytes, fetched_at = excluded.fetched_at",
                    params![barcode.as_str(), mime, bytes],
                )
                .unwrap();
            assert_eq!(log.cached_product_image(&barcode).unwrap(), None, "{mime}");
        }

        // Upsert replaces an existing valid image.
        log.conn
            .execute(
                "INSERT INTO product_images (barcode, mime, bytes, fetched_at)
                 VALUES (?1, 'image/png', ?2, 7)
                 ON CONFLICT(barcode) DO UPDATE SET mime = excluded.mime, bytes = excluded.bytes, fetched_at = excluded.fetched_at",
                params![barcode.as_str(), &png],
            )
            .unwrap();
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2];
        log.cache_product_image(&barcode, "image/jpeg", &jpeg, 3_000).unwrap();
        let updated = log.cached_product_image(&barcode).unwrap().unwrap();
        assert_eq!(updated.mime, "image/jpeg");
        assert_eq!(updated.bytes, jpeg);
        assert_eq!(updated.fetched_at_unix, 3_000);
    }

    #[test]
    fn product_images_migration_preserves_existing_data_and_reopens_idempotently() {
        let path = std::env::temp_dir().join(format!(
            "soma-product-images-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
                 CREATE TABLE meal_items (id INTEGER PRIMARY KEY AUTOINCREMENT, meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE, position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL, kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL);
                 CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE measurements (date TEXT PRIMARY KEY, weight_kg REAL NOT NULL, waist_cm REAL, neck_cm REAL, hip_cm REAL);
                 CREATE TABLE exercise_logs (date TEXT NOT NULL, day_index INTEGER NOT NULL, exercise_name TEXT NOT NULL, kg REAL, sets_mask INTEGER NOT NULL, PRIMARY KEY (date, day_index, exercise_name));
                 CREATE TABLE barcode_cache (barcode TEXT PRIMARY KEY, product_json TEXT NOT NULL, fetched_at TEXT NOT NULL);
                 CREATE TABLE custom_products (barcode TEXT PRIMARY KEY, product_json TEXT NOT NULL, updated_at INTEGER NOT NULL);
                 INSERT INTO meals (id, date, eaten_at_unix) VALUES (1, '2026-12-18', 100);
                 INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g) VALUES (1, 0, 'Avena', 80, 300, 10, 50, 6);
                 INSERT INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm) VALUES ('2026-12-18', 70, 80, 32, 98);",
            )
            .unwrap();
            let profile_json = serde_json::to_string(&profile()).unwrap();
            let routine_json = serde_json::to_string(&routine_record("2026-12-18")).unwrap();
            let cached_json = serde_json::to_string(&cached_product_sample("3017620422003")).unwrap();
            let custom_json = serde_json::to_string(&custom_product_sample("3017620422003")).unwrap();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('goal_kcal', '1900'), ('profile', ?1), ('routine', ?2)",
                params![profile_json, routine_json],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO barcode_cache (barcode, product_json, fetched_at) VALUES ('3017620422003', ?1, '500')",
                params![cached_json],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO custom_products (barcode, product_json, updated_at) VALUES ('3017620422003', ?1, 600)",
                params![custom_json],
            )
            .unwrap();
        }

        let barcode = Barcode::parse("3017620422003").unwrap();
        let png = sample_png();
        let mut first = MealLog::open(&path).unwrap();
        first.cache_product_image(&barcode, "image/png", &png, 900).unwrap();
        let second = MealLog::open(&path).unwrap();
        let third = MealLog::open(&path).unwrap();
        assert_eq!(third.meals_on("2026-12-18").unwrap()[0].items[0].name, "Avena");
        assert_eq!(third.load_profile().unwrap(), Some(profile()));
        assert_eq!(third.load_routine().unwrap(), Some(routine_record("2026-12-18")));
        assert_eq!(third.get_setting("goal_kcal").unwrap().as_deref(), Some("1900"));
        assert_eq!(third.latest_measurement().unwrap().unwrap().weight_kg, 70.0);
        assert!(third.cached_product(&barcode).unwrap().is_some());
        assert_eq!(
            third.custom_product(&barcode).unwrap().as_ref(),
            Some(&custom_product_sample("3017620422003"))
        );
        assert_eq!(third.cached_product_image(&barcode).unwrap().unwrap().bytes, png);
        assert_eq!(second.cached_product_image(&barcode).unwrap().unwrap().bytes, png);

        drop(third);
        drop(second);
        drop(first);
        std::fs::remove_file(&path).unwrap();
    }


    #[test]
    fn meal_items_round_trip_unit_and_invalid_stored_value_reads_as_grams() {
        let mut log = MealLog::open_in_memory().unwrap();
        let water = FoodItem {
            name: "Agua".into(),
            grams: 250.0,
            nutrients: Nutrients { kcal: 0.0, protein_g: 0.0, carbs_g: 0.0, fat_g: 0.0 },
            unit: PortionUnit::Ml,
            source: None,
        };
        let chicken = item("Pollo", 120.0, 200.0);
        log.add_meal(&meal("2026-12-19", 10, vec![chicken.clone(), water.clone()]))
            .unwrap();
        let saved = log.meals_on("2026-12-19").unwrap();
        assert_eq!(saved[0].items[0].unit, PortionUnit::G);
        assert_eq!(saved[0].items[1].unit, PortionUnit::Ml);
        assert_eq!(saved[0].items[0], chicken);
        assert_eq!(saved[0].items[1], water);

        // Corrupted unit text in an existing row must read as grams without panicking.
        log.conn
            .execute("UPDATE meal_items SET unit = 'L' WHERE name = 'Agua'", [])
            .unwrap();
        let reread = log.meals_on("2026-12-19").unwrap();
        assert_eq!(reread[0].items[1].unit, PortionUnit::G);
        assert_eq!(reread[0].items[1].grams, 250.0);
    }

    #[test]
    fn unit_migration_preserves_real_rows_columns_and_is_idempotent() {
        use rusqlite::Connection;
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "calorias-core-unit-migration-{}-{unique}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);

        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
                 CREATE INDEX idx_meals_date ON meals(date);
                 CREATE TABLE meal_items (id INTEGER PRIMARY KEY AUTOINCREMENT, meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE, position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL, kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL);
                 CREATE INDEX idx_meal_items_meal ON meal_items(meal_id);
                 CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE measurements (date TEXT PRIMARY KEY, weight_kg REAL NOT NULL, waist_cm REAL, neck_cm REAL, hip_cm REAL);
                 CREATE TABLE exercise_logs (date TEXT NOT NULL, day_index INTEGER NOT NULL, exercise_name TEXT NOT NULL, kg REAL, sets_mask INTEGER NOT NULL, PRIMARY KEY (date, day_index, exercise_name));
                 CREATE TABLE barcode_cache (barcode TEXT PRIMARY KEY, product_json TEXT NOT NULL, fetched_at TEXT NOT NULL);
                 CREATE TABLE custom_products (barcode TEXT PRIMARY KEY, product_json TEXT NOT NULL, updated_at INTEGER NOT NULL);
                 INSERT INTO meals (id, date, eaten_at_unix) VALUES (1, '2026-12-18', 100), (2, '2026-12-19', 200);
                 INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g) VALUES
                    (1, 0, 'Avena', 80, 300.12345678901234, 10, 50, 6),
                    (1, 1, 'Agua', 250, 0, 0, 0, 0),
                    (2, 0, 'Pollo', 120.5, 200.75, 30.25, 0, 4.5);
                 INSERT INTO settings (key, value) VALUES ('goal_kcal', '1900');",
            )
            .unwrap();
            let custom_json = serde_json::to_string(&custom_product_sample("3017620422003")).unwrap();
            conn.execute(
                "INSERT INTO custom_products (barcode, product_json, updated_at) VALUES ('3017620422003', ?1, 600)",
                params![custom_json],
            )
            .unwrap();
        }

        let first = MealLog::open(&path).unwrap();
        let meals = first.meals_on("2026-12-18").unwrap();
        assert_eq!(meals.len(), 1);
        assert_eq!(meals[0].items.len(), 2);
        assert_eq!(meals[0].items[0].name, "Avena");
        assert_eq!(meals[0].items[0].grams, 80.0);
        assert_eq!(meals[0].items[0].nutrients.kcal, 300.123_456_789_012_3);
        assert_eq!(meals[0].items[0].nutrients.protein_g, 10.0);
        assert_eq!(meals[0].items[0].nutrients.carbs_g, 50.0);
        assert_eq!(meals[0].items[0].nutrients.fat_g, 6.0);
        assert_eq!(meals[0].items[0].unit, PortionUnit::G);
        assert_eq!(meals[0].items[1].name, "Agua");
        assert_eq!(meals[0].items[1].grams, 250.0);
        assert_eq!(meals[0].items[1].unit, PortionUnit::G);
        let second_day = first.meals_on("2026-12-19").unwrap();
        assert_eq!(second_day[0].items[0].grams, 120.5);
        assert_eq!(second_day[0].items[0].nutrients.kcal, 200.75);
        assert_eq!(second_day[0].items[0].unit, PortionUnit::G);
        assert_eq!(first.get_setting("goal_kcal").unwrap().as_deref(), Some("1900"));

        let barcode = Barcode::parse("3017620422003").unwrap();
        let custom = first.custom_product(&barcode).unwrap().unwrap();
        assert_eq!(custom.unit, PortionUnit::G);
        assert_eq!(custom.name, "Producto manual");

        let conn = Connection::open(&path).unwrap();
        let item_columns: Vec<String> = conn
            .prepare("PRAGMA table_info(meal_items)")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert!(item_columns.contains(&"unit".to_string()));
        for old in ["name", "grams", "kcal", "protein_g", "carbs_g", "fat_g", "position", "meal_id"] {
            assert!(item_columns.iter().any(|c| c == old), "missing old column {old}");
        }
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM meal_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 3);
        let row_unit: String = conn
            .query_row("SELECT unit FROM meal_items WHERE name = 'Avena'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(row_unit, "g");
        let custom_columns: Vec<String> = conn
            .prepare("PRAGMA table_info(custom_products)")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert!(custom_columns.contains(&"unit".to_string()));
        assert!(custom_columns.contains(&"product_json".to_string()));
        assert!(custom_columns.contains(&"updated_at".to_string()));
        drop(conn);
        drop(first);

        // Reopening must be a no-op: rows and columns survive another migration pass.
        let second = MealLog::open(&path).unwrap();
        assert_eq!(second.meals_on("2026-12-18").unwrap()[0].items.len(), 2);
        assert_eq!(second.meals_on("2026-12-19").unwrap().len(), 1);

        // Half-migrated database: one table already has the column, the other does not.
        let half = path.with_extension("half.db");
        let _ = std::fs::remove_file(&half);
        {
            let conn = Connection::open(&half).unwrap();
            conn.execute_batch(
                "CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
                 CREATE TABLE meal_items (id INTEGER PRIMARY KEY AUTOINCREMENT, meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE, position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL, kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL, unit TEXT NOT NULL DEFAULT 'g');
                 CREATE TABLE custom_products (barcode TEXT PRIMARY KEY, product_json TEXT NOT NULL, updated_at INTEGER NOT NULL);
                 INSERT INTO meals (id, date, eaten_at_unix) VALUES (1, '2026-12-18', 100);
                 INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g, unit) VALUES (1, 0, 'Jugo', 200, 90, 1, 22, 0, 'ml');",
            )
            .unwrap();
        }
        let half_log = MealLog::open(&half).unwrap();
        let half_meals = half_log.meals_on("2026-12-18").unwrap();
        assert_eq!(half_meals[0].items[0].unit, PortionUnit::Ml);
        assert_eq!(half_meals[0].items[0].grams, 200.0);
        drop(half_log);
        drop(second);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(&half).unwrap();
    }

    #[test]
    fn custom_product_unit_round_trips_including_old_json_without_unit() {
        let mut log = MealLog::open_in_memory().unwrap();
        let barcode = Barcode::parse("3017620422003").unwrap();
        let mut product = custom_product_sample(barcode.as_str());
        product.unit = PortionUnit::Ml;
        log.save_custom_product(&product).unwrap();
        assert_eq!(log.custom_product(&barcode).unwrap().as_ref(), Some(&product));
        let stored_unit: String = log
            .conn
            .query_row("SELECT unit FROM custom_products", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stored_unit, "ml");

        // Old row whose JSON predates `unit` and whose column defaults to 'g'.
        let old_json = r#"{"barcode":"3017620422003","name":"Producto viejo","brand":null,"per_100g":{"kcal":100,"protein_g":1,"carbs_g":2,"fat_g":3},"serving_g":30,"package_g":null}"#;
        log.conn
            .execute(
                "UPDATE custom_products SET product_json = ?1, unit = 'g'",
                params![old_json],
            )
            .unwrap();
        let old = log.custom_product(&barcode).unwrap().unwrap();
        assert_eq!(old.name, "Producto viejo");
        assert_eq!(old.unit, PortionUnit::G);

        // Corrupted unit text must read as grams.
        log.conn
            .execute("UPDATE custom_products SET unit = 'kg'", [])
            .unwrap();
        assert_eq!(log.custom_product(&barcode).unwrap().unwrap().unit, PortionUnit::G);
    }
    #[test]
    fn routine_kind_persistence_is_additive_and_keeps_old_routines_and_logs() {
        use crate::routine::ExerciseKind;
        let mut log = MealLog::open_in_memory().unwrap();

        // (a) An old stored routine JSON without `kind` still loads; cardio is inferred.
        let old_json = r#"{
            "routine":{"name":"Vieja","summary":"Resumen","goal":"maintain","days_per_week":1,
                "days":[{"label":"Día 1","focus":"Cardio","exercises":[
                    {"name":"Bicicleta estática","sets":1,"reps":"20 min"}
                ]}],"progression":"Sube carga"},
            "preferences":{},"generated_at":"2026-12-18"
        }"#;
        log.set_setting("routine", old_json).unwrap();
        let old = log.load_routine().unwrap().unwrap();
        assert_eq!(old.routine.days[0].exercises[0].kind, None);
        assert_eq!(
            old.routine.days[0].exercises[0].effective_kind(),
            ExerciseKind::Cardio
        );

        // (d) Existing exercise logs stay untouched when a routine with kind is saved later.
        let existing = log
            .save_exercise_log("2026-12-17", 0, "Bicicleta estática", Some(25.0), 0b111)
            .unwrap();
        let mut record = routine_record("2026-12-18");
        record.routine.days[0].exercises[0].kind = Some(ExerciseKind::Cardio);
        log.save_routine(&record).unwrap();

        // (c) Save/load roundtrip keeps kind.
        let loaded = log.load_routine().unwrap().unwrap();
        assert_eq!(
            loaded.routine.days[0].exercises[0].kind,
            Some(ExerciseKind::Cardio)
        );
        assert_eq!(loaded, record.normalized());

        // (b) New JSON with kind is readable by a legacy struct ignoring unknown fields.
        #[derive(serde::Deserialize)]
        struct LegacyExercise {
            name: String,
            sets: u8,
            reps: String,
        }
        let stored = log.get_setting("routine").unwrap().unwrap();
        let parsed = serde_json::from_str::<serde_json::Value>(&stored).unwrap();
        let exercise = &parsed["routine"]["days"][0]["exercises"][0];
        assert_eq!(exercise["kind"], "cardio");
        let legacy: LegacyExercise = serde_json::from_value(exercise.clone()).unwrap();
        assert_eq!(legacy.name, "Sentadilla");
        assert_eq!(legacy.sets, 4);
        assert_eq!(legacy.reps, "8-12");

        let logs = log.exercise_logs_on("2026-12-17").unwrap();
        assert_eq!(logs, vec![existing]);
        assert_eq!(logs[0].kg, Some(25.0));
        assert_eq!(logs[0].sets_mask, 0b111);
    }


    #[test]
    fn intake_by_day_sums_items_and_preserves_days_with_meals() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.add_meal(&meal("2026-12-18", 1, vec![item("Arroz", 100.0, 130.0), item("Pollo", 100.0, 165.0)]))
            .unwrap();
        log.add_meal(&meal("2026-12-18", 2, vec![item("Avena", 100.0, 389.0)]))
            .unwrap();
        log.add_meal(&meal("2026-12-17", 3, vec![item("Nada", 1.0, 0.0)]))
            .unwrap();

        let days = log.intake_by_day().unwrap();
        assert_eq!(
            days,
            vec![
                DailyIntake { date: "2026-12-17".into(), kcal: 0.0 },
                DailyIntake { date: "2026-12-18".into(), kcal: 684.0 },
            ]
        );
        assert!(log.intake_by_day().unwrap().iter().all(|d| d.date != "2026-12-19"));
    }

    #[test]
    fn goal_history_upserts_one_row_per_date_latest_wins() {
        let mut log = MealLog::open_in_memory().unwrap();
        assert!(log.goal_history().unwrap().is_empty());
        log.record_goal("2026-12-10", 2000.0).unwrap();
        log.record_goal("2026-12-01", 2100.0).unwrap();
        log.record_goal("2026-12-10", 1800.0).unwrap();
        let goals = log.goal_history().unwrap();
        assert_eq!(
            goals,
            vec![
                GoalEntry { date: "2026-12-01".into(), kcal: 2100.0 },
                GoalEntry { date: "2026-12-10".into(), kcal: 1800.0 },
            ]
        );
        assert!(log.record_goal("2026-13-01", 2000.0).is_err());
        assert!(log.record_goal("2026-12-10", f64::NAN).is_err());
        assert!(log.record_goal("2026-12-10", 0.0).is_err());
        assert_eq!(log.goal_history().unwrap().len(), 2);
    }

    #[test]
    fn old_database_without_goal_history_opens_untouched_and_gains_goals() {
        let path = std::env::temp_dir().join(format!(
            "soma-old-db-goal-history-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
                 CREATE TABLE meal_items (id INTEGER PRIMARY KEY AUTOINCREMENT, meal_id INTEGER NOT NULL REFERENCES meals(id) ON DELETE CASCADE, position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL, kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL);
                 CREATE INDEX idx_meals_date ON meals(date);
                 CREATE INDEX idx_meal_items_meal ON meal_items(meal_id);
                 CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE measurements (date TEXT PRIMARY KEY, weight_kg REAL NOT NULL, waist_cm REAL, neck_cm REAL, hip_cm REAL);
                 INSERT INTO meals (date, eaten_at_unix) VALUES ('2026-12-18', 1000);
                 INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g) VALUES (1, 0, 'Arroz', 100, 130, 2.7, 28, 0.3);
                 INSERT INTO settings (key, value) VALUES ('goal_kcal', '1900');
                 INSERT INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm) VALUES ('2026-12-18', 70, 80, 32, 98);",
            )
            .unwrap();
            let before: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='goal_history'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(before, 0);
        }
        let mut log = MealLog::open(&path).unwrap();
        assert_eq!(log.meals_on("2026-12-18").unwrap().len(), 1);
        assert_eq!(log.get_setting("goal_kcal").unwrap().as_deref(), Some("1900"));
        assert_eq!(log.list_measurements().unwrap().len(), 1);
        assert!(log.goal_history().unwrap().is_empty());
        log.record_goal("2026-12-18", 1900.0).unwrap();
        drop(log);
        let reopened = MealLog::open(&path).unwrap();
        assert_eq!(reopened.goal_history().unwrap().len(), 1);
        assert_eq!(reopened.meals_on("2026-12-18").unwrap().len(), 1);
        let _ = std::fs::remove_file(&path);
    }
}
