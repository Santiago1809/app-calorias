//! SQLite adapter: local meal log and key/value settings.

use rusqlite::{Connection, OptionalExtension, params};

use crate::domain::{DailySummary, FoodItem, Meal, Nutrients};
use crate::plan::{Measurement, PlanError, Profile};
use crate::routine::{RoutineError, RoutineRecord};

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
}

const SCHEMA: &str = "
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS meals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL,
    eaten_at_unix INTEGER NOT NULL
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
    fat_g REAL NOT NULL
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
";

pub struct MealLog {
    conn: Connection,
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
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn add_meal(&mut self, meal: &Meal) -> Result<i64, StoreError> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO meals (date, eaten_at_unix) VALUES (?1, ?2)",
            params![meal.date, meal.eaten_at_unix],
        )?;
        let id = tx.last_insert_rowid();
        for (position, item) in meal.items.iter().enumerate() {
            insert_item(&tx, id, position as i64, item)?;
        }
        tx.commit()?;
        Ok(id)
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
            "SELECT name, grams, kcal, protein_g, carbs_g, fat_g
             FROM meal_items WHERE meal_id = ?1 ORDER BY position, id",
        )?;
        let rows = stmt.query_map(params![meal_id], |row| {
            Ok(FoodItem {
                name: row.get(0)?,
                grams: row.get(1)?,
                nutrients: Nutrients {
                    kcal: row.get(2)?,
                    protein_g: row.get(3)?,
                    carbs_g: row.get(4)?,
                    fat_g: row.get(5)?,
                },
            })
        })?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn delete_meal(&mut self, id: i64) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM meal_items WHERE meal_id = ?1", params![id])?;
        tx.execute("DELETE FROM meals WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn daily_summary(&self, date: &str, goal_kcal: f64) -> Result<DailySummary, StoreError> {
        let meals = self.meals_on(date)?;
        Ok(DailySummary::from_meals(date, &meals, goal_kcal))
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
         (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            meal_id,
            position,
            item.name,
            item.grams,
            item.nutrients.kcal,
            item.nutrients.protein_g,
            item.nutrients.carbs_g,
            item.nutrients.fat_g,
        ],
    )?;
    Ok(())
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
        log.save_routine(&updated).unwrap();
        let loaded = log.load_routine().unwrap().unwrap();
        assert_eq!(loaded.routine.name, "Nueva rutina");
        assert_eq!(loaded.preferences.level, "intermediate");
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
}
