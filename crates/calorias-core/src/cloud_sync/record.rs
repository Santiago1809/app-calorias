//! Record kinds, canonical payloads, validation and local extraction.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::adapters::sqlite::MealLog;
use crate::backup::{
    self, BackupCustomProduct, BackupError, BackupMeal, SETTINGS_ALLOWLIST,
};
use crate::barcode::Product;
use crate::cloud_crypto::{DataKey, RecordIdKey, decrypt_record};
use crate::domain::{FoodItem, Nutrients, PortionUnit};
use crate::history::GoalEntry;
use crate::plan::{Measurement, Profile};
use crate::routine::RoutineRecord;
use crate::routine_log::{ExerciseLog, normalize_exercise_name, validate_exercise_log};

use super::SyncError;

pub const RECORD_SCHEMA_VERSION: u32 = 1;
pub const KEY_CHECK_RECORD_ID: &str = "key-check";
pub const KEY_CHECK_PLAINTEXT: &[u8] = b"soma/cloud/v1/key-check";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecordKind {
    Meal,
    Measurement,
    CustomProduct,
    ExerciseLog,
    Goal,
    Profile,
    Routine,
    Setting,
}

impl RecordKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Meal => "meal",
            Self::Measurement => "measurement",
            Self::CustomProduct => "custom_product",
            Self::ExerciseLog => "exercise_log",
            Self::Goal => "goal",
            Self::Profile => "profile",
            Self::Routine => "routine",
            Self::Setting => "setting",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "meal" => Some(Self::Meal),
            "measurement" => Some(Self::Measurement),
            "custom_product" => Some(Self::CustomProduct),
            "exercise_log" => Some(Self::ExerciseLog),
            "goal" => Some(Self::Goal),
            "profile" => Some(Self::Profile),
            "routine" => Some(Self::Routine),
            "setting" => Some(Self::Setting),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordPayload {
    pub kind: String,
    pub local_id: String,
    pub data: Value,
}

#[derive(Debug, Clone)]
pub struct CanonicalRecord {
    pub kind: RecordKind,
    pub local_id: String,
    pub data: Value,
    pub bytes: Vec<u8>,
    pub fingerprint: String,
}

/// Per-record download failure. Reported and skipped, never fatal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    UnsupportedSchema(u32),
    BadEnvelope,
    WrongRecordId,
    InvalidPayload,
    InvalidLocalData,
    UnsupportedLocalSchema,
    /// The encrypted record exceeds what the server accepts.
    TooLarge,
}

impl std::fmt::Display for SkipReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchema(v) => write!(f, "unsupported schema version {v}"),
            Self::BadEnvelope => write!(f, "malformed or unauthentic envelope"),
            Self::WrongRecordId => write!(f, "record id does not match payload"),
            Self::InvalidPayload => write!(f, "invalid record payload"),
            Self::InvalidLocalData => write!(f, "invalid local record"),
            Self::UnsupportedLocalSchema => write!(f, "local record schema newer than app"),
            Self::TooLarge => f.write_str("record too large"),
        }
    }
}

#[derive(Debug)]
pub(crate) enum LocalLoadError {
    Invalid(SkipReason),
    Store(SyncError),
}

impl From<SyncError> for LocalLoadError {
    fn from(err: SyncError) -> Self {
        Self::Store(err)
    }
}

impl From<rusqlite::Error> for LocalLoadError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Store(SyncError::Store(err.to_string()))
    }
}

impl From<serde_json::Error> for LocalLoadError {
    fn from(_: serde_json::Error) -> Self {
        Self::Invalid(SkipReason::InvalidLocalData)
    }
}

pub fn exercise_local_id(date: &str, day_index: u8, exercise_name: &str) -> String {
    format!("{date}|{day_index}|{exercise_name}")
}

pub fn parse_exercise_local_id(local_id: &str) -> Option<(String, u8, String)> {
    if local_id.len() < 13 {
        return None;
    }
    let (date, rest) = local_id.split_at(10);
    let rest = rest.strip_prefix('|')?;
    let (day, name) = rest.split_once('|')?;
    let day_index: u8 = day.parse().ok()?;
    if name.is_empty() {
        return None;
    }
    let date = date.to_string();
    let name = name.to_string();
    if exercise_local_id(&date, day_index, &name) != local_id {
        return None;
    }
    Some((date, day_index, name))
}

fn normalize_json_numbers(value: &mut Value) {
    match value {
        Value::Number(n) => {
            // Only normalize floating-point negative zero; integers (like
            // day_index = 0) must stay integers for typed deserialization.
            if n.is_f64()
                && let Some(f) = n.as_f64()
                && f == 0.0
            {
                *value = serde_json::json!(0.0);
            }
        }
        Value::Array(items) => {
            for item in items {
                normalize_json_numbers(item);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                normalize_json_numbers(item);
            }
        }
        _ => {}
    }
}

pub fn make_canonical_record(
    kind: RecordKind,
    local_id: impl Into<String>,
    mut data: Value,
) -> Result<CanonicalRecord, SyncError> {
    let local_id = local_id.into();
    normalize_json_numbers(&mut data);
    let payload = RecordPayload {
        kind: kind.as_str().to_string(),
        local_id: local_id.clone(),
        data: data.clone(),
    };
    let bytes = serde_json::to_vec(&payload)
        .map_err(|e| SyncError::Json(e.to_string()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = hasher.finalize();
    let mut fingerprint = String::with_capacity(digest.len() * 2);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for b in digest {
        fingerprint.push(HEX[(b >> 4) as usize] as char);
        fingerprint.push(HEX[(b & 0x0f) as usize] as char);
    }
    Ok(CanonicalRecord {
        kind,
        local_id,
        data,
        bytes,
        fingerprint,
    })
}

fn value_of<T: Serialize>(value: &T) -> Result<Value, SkipReason> {
    serde_json::to_value(value).map_err(|_| SkipReason::InvalidPayload)
}

fn map_backup_error(_: BackupError) -> SkipReason {
    SkipReason::InvalidPayload
}

/// Validates a decrypted payload against the backup rules and produces the
/// canonical representation used for fingerprints and local writes.
pub fn canonicalize_payload(
    kind: RecordKind,
    local_id: &str,
    data: Value,
) -> Result<CanonicalRecord, SkipReason> {
    match kind {
        RecordKind::Meal => {
            let meal: BackupMeal =
                serde_json::from_value(data).map_err(|_| SkipReason::InvalidPayload)?;
            if meal.id != local_id || meal.photo.is_some() {
                return Err(SkipReason::InvalidPayload);
            }
            let meal = backup::canonicalize_meal_record(&meal).map_err(map_backup_error)?;
            let value = value_of(&meal)?;
            make_canonical_record(kind, local_id, value).map_err(|_| SkipReason::InvalidPayload)
        }
        RecordKind::Measurement => {
            let m: Measurement =
                serde_json::from_value(data).map_err(|_| SkipReason::InvalidPayload)?;
            if m.date != local_id {
                return Err(SkipReason::InvalidPayload);
            }
            backup::validate_measurement_record(&m).map_err(map_backup_error)?;
            let value = value_of(&m)?;
            make_canonical_record(kind, local_id, value).map_err(|_| SkipReason::InvalidPayload)
        }
        RecordKind::CustomProduct => {
            let cp: BackupCustomProduct =
                serde_json::from_value(data).map_err(|_| SkipReason::InvalidPayload)?;
            if cp.product.barcode != local_id {
                return Err(SkipReason::InvalidPayload);
            }
            backup::validate_custom_product_record(&cp).map_err(map_backup_error)?;
            let value = value_of(&cp)?;
            make_canonical_record(kind, local_id, value).map_err(|_| SkipReason::InvalidPayload)
        }
        RecordKind::ExerciseLog => {
            let log: ExerciseLog =
                serde_json::from_value(data).map_err(|_| SkipReason::InvalidPayload)?;
            let normalized =
                backup::validate_exercise_record(&log).map_err(map_backup_error)?;
            let expected = exercise_local_id(&log.date, log.day_index, &normalized);
            if expected != local_id {
                return Err(SkipReason::InvalidPayload);
            }
            let canonical = ExerciseLog {
                date: log.date,
                day_index: log.day_index,
                exercise_name: normalized,
                kg: log.kg,
                sets_mask: log.sets_mask,
            };
            let value = value_of(&canonical)?;
            make_canonical_record(kind, local_id, value).map_err(|_| SkipReason::InvalidPayload)
        }
        RecordKind::Goal => {
            let goal: GoalEntry =
                serde_json::from_value(data).map_err(|_| SkipReason::InvalidPayload)?;
            if goal.date != local_id {
                return Err(SkipReason::InvalidPayload);
            }
            backup::validate_goal_record(&goal).map_err(map_backup_error)?;
            let value = value_of(&goal)?;
            make_canonical_record(kind, local_id, value).map_err(|_| SkipReason::InvalidPayload)
        }
        RecordKind::Profile => {
            if local_id != "profile" {
                return Err(SkipReason::InvalidPayload);
            }
            let profile: Profile =
                serde_json::from_value(data).map_err(|_| SkipReason::InvalidPayload)?;
            profile.validate().map_err(|_| SkipReason::InvalidPayload)?;
            let value = value_of(&profile)?;
            make_canonical_record(kind, local_id, value).map_err(|_| SkipReason::InvalidPayload)
        }
        RecordKind::Routine => {
            if local_id != "routine" {
                return Err(SkipReason::InvalidPayload);
            }
            let record: RoutineRecord =
                serde_json::from_value(data).map_err(|_| SkipReason::InvalidPayload)?;
            let normalized = record.normalized();
            normalized.validate().map_err(|_| SkipReason::InvalidPayload)?;
            let value = value_of(&normalized)?;
            make_canonical_record(kind, local_id, value).map_err(|_| SkipReason::InvalidPayload)
        }
        RecordKind::Setting => {
            if !SETTINGS_ALLOWLIST.contains(&local_id) {
                return Err(SkipReason::InvalidPayload);
            }
            let Value::String(value) = data else {
                return Err(SkipReason::InvalidPayload);
            };
            backup::validate_setting_record(local_id, &value).map_err(map_backup_error)?;
            make_canonical_record(kind, local_id, Value::String(value))
                .map_err(|_| SkipReason::InvalidPayload)
        }
    }
}

pub fn encrypt_canonical(
    data_key: &DataKey,
    user_id: &str,
    canonical: &CanonicalRecord,
    record_id: &str,
) -> Result<String, SkipReason> {
    crate::cloud_crypto::encrypt_record(
        data_key,
        record_id,
        RECORD_SCHEMA_VERSION,
        user_id,
        &canonical.bytes,
    )
    .map_err(|_| SkipReason::BadEnvelope)
}

pub struct DecodedRemote {
    pub canonical: CanonicalRecord,
}

/// Decrypts and validates one live remote record. Checks the payload kind and
/// local id against the opaque HMAC record id.
pub fn decode_remote_live(
    data_key: &DataKey,
    record_id_key: &RecordIdKey,
    user_id: &str,
    record_id: &str,
    schema_version: u32,
    payload: &str,
) -> Result<DecodedRemote, SkipReason> {
    if schema_version == 0 || schema_version > RECORD_SCHEMA_VERSION {
        return Err(SkipReason::UnsupportedSchema(schema_version));
    }
    let plaintext = decrypt_record(
        data_key,
        record_id,
        schema_version,
        user_id,
        payload,
    )
    .map_err(|err| match err {
        crate::cloud_crypto::CryptoError::UnsupportedVersion(v) => {
            SkipReason::UnsupportedSchema(v as u32)
        }
        _ => SkipReason::BadEnvelope,
    })?;
    let payload: RecordPayload =
        serde_json::from_slice(&plaintext).map_err(|_| SkipReason::InvalidPayload)?;
    let kind = RecordKind::parse(&payload.kind).ok_or(SkipReason::InvalidPayload)?;
    let expected_id = record_id_key.record_id(kind.as_str(), &payload.local_id);
    if expected_id != record_id {
        return Err(SkipReason::WrongRecordId);
    }
    let canonical = canonicalize_payload(kind, &payload.local_id, payload.data)?;
    Ok(DecodedRemote { canonical })
}

pub struct LocalSnapshot {
    pub records: HashMap<(RecordKind, String), CanonicalRecord>,
    pub invalid: HashSet<(RecordKind, String)>,
}

impl LocalSnapshot {
    pub fn has_invalid(&self, kind: RecordKind, local_id: &str) -> bool {
        self.invalid.contains(&(kind, local_id.to_string()))
    }
}

fn insert_invalid(snapshot: &mut LocalSnapshot, kind: RecordKind, local_id: String) {
    snapshot.invalid.insert((kind, local_id));
}

pub fn load_snapshot(log: &MealLog) -> Result<LocalSnapshot, SyncError> {
    log.ensure_backup_ids()?;
    let mut snapshot = LocalSnapshot {
        records: HashMap::new(),
        invalid: HashSet::new(),
    };
    let conn = &log.conn;

    // Meals (two queries total).
    let meals = backup::export_meals(log).map_err(|e| SyncError::Backup(e.to_string()))?;
    let mut valid_meal_ids = HashSet::new();
    for row in meals {
        let meal = BackupMeal {
            id: row.backup_id.clone(),
            date: row.date,
            eaten_at_unix: row.eaten_at_unix,
            items: row.items,
            photo: None,
        };
        let data = serde_json::to_value(&meal).map_err(|e| SyncError::Json(e.to_string()))?;
        let canonical = make_canonical_record(RecordKind::Meal, row.backup_id.clone(), data)?;
        valid_meal_ids.insert(row.backup_id.clone());
        snapshot
            .records
            .insert((RecordKind::Meal, row.backup_id), canonical);
    }
    {
        let mut stmt = conn.prepare("SELECT COALESCE(backup_id, '') FROM meals")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            let id = row?;
            if !id.is_empty() && !valid_meal_ids.contains(&id) {
                insert_invalid(&mut snapshot, RecordKind::Meal, id);
            }
        }
    }

    // Measurements.
    let (measurements, _) =
        backup::export_measurements(log).map_err(|e| SyncError::Backup(e.to_string()))?;
    let mut valid_dates = HashSet::new();
    for m in measurements {
        let data = serde_json::to_value(&m).map_err(|e| SyncError::Json(e.to_string()))?;
        let canonical = make_canonical_record(RecordKind::Measurement, m.date.clone(), data)?;
        valid_dates.insert(m.date);
        snapshot
            .records
            .insert((RecordKind::Measurement, canonical.local_id.clone()), canonical);
    }
    {
        let mut stmt = conn.prepare("SELECT date FROM measurements")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            let date = row?;
            if !valid_dates.contains(&date) {
                insert_invalid(&mut snapshot, RecordKind::Measurement, date);
            }
        }
    }

    // Goals.
    let (goals, _) = backup::export_goals(log).map_err(|e| SyncError::Backup(e.to_string()))?;
    let mut valid_goal_dates = HashSet::new();
    for g in goals {
        let data = serde_json::to_value(&g).map_err(|e| SyncError::Json(e.to_string()))?;
        let canonical = make_canonical_record(RecordKind::Goal, g.date.clone(), data)?;
        valid_goal_dates.insert(g.date);
        snapshot
            .records
            .insert((RecordKind::Goal, canonical.local_id.clone()), canonical);
    }
    {
        let mut stmt = conn.prepare("SELECT date FROM goal_history")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            let date = row?;
            if !valid_goal_dates.contains(&date) {
                insert_invalid(&mut snapshot, RecordKind::Goal, date);
            }
        }
    }

    // Exercise logs.
    let (logs, _) = backup::export_logs(log).map_err(|e| SyncError::Backup(e.to_string()))?;
    let mut valid_log_ids = HashSet::new();
    for l in logs {
        let local_id = exercise_local_id(&l.date, l.day_index, &l.exercise_name);
        let data = serde_json::to_value(&l).map_err(|e| SyncError::Json(e.to_string()))?;
        let canonical = make_canonical_record(RecordKind::ExerciseLog, local_id.clone(), data)?;
        valid_log_ids.insert(local_id);
        snapshot
            .records
            .insert((RecordKind::ExerciseLog, canonical.local_id.clone()), canonical);
    }
    {
        let mut stmt =
            conn.prepare("SELECT date, day_index, exercise_name FROM exercise_logs")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (date, day_index, name) = row?;
            let key = match u8::try_from(day_index)
                .ok()
                .and_then(|d| normalize_exercise_name(&name).ok().map(|n| (d, n)))
            {
                Some((d, n)) => exercise_local_id(&date, d, &n),
                None => format!("{date}|{day_index}|{name}"),
            };
            if !valid_log_ids.contains(&key) {
                insert_invalid(&mut snapshot, RecordKind::ExerciseLog, key);
            }
        }
    }

    // Custom products.
    let (products, _) =
        backup::export_custom_products(log).map_err(|e| SyncError::Backup(e.to_string()))?;
    let mut valid_barcodes = HashSet::new();
    for cp in products {
        let data = serde_json::to_value(&cp).map_err(|e| SyncError::Json(e.to_string()))?;
        let canonical =
            make_canonical_record(RecordKind::CustomProduct, cp.product.barcode.clone(), data)?;
        valid_barcodes.insert(cp.product.barcode);
        snapshot.records.insert(
            (RecordKind::CustomProduct, canonical.local_id.clone()),
            canonical,
        );
    }
    {
        let mut stmt = conn.prepare("SELECT barcode FROM custom_products")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            let barcode = row?;
            if !valid_barcodes.contains(&barcode) {
                insert_invalid(&mut snapshot, RecordKind::CustomProduct, barcode);
            }
        }
    }

    // Profile and routine.
    if let Some(json) = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'profile'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?
    {
        match serde_json::from_str::<Profile>(&json)
            .ok()
            .filter(|p| p.validate().is_ok())
        {
            Some(profile) => {
                let data =
                    serde_json::to_value(&profile).map_err(|e| SyncError::Json(e.to_string()))?;
                let canonical =
                    make_canonical_record(RecordKind::Profile, "profile", data)?;
                snapshot
                    .records
                    .insert((RecordKind::Profile, "profile".to_string()), canonical);
            }
            None => insert_invalid(&mut snapshot, RecordKind::Profile, "profile".into()),
        }
    }
    if let Some(json) = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'routine'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?
    {
        match serde_json::from_str::<RoutineRecord>(&json)
            .ok()
            .map(|r| r.normalized())
            .filter(|r| r.validate().is_ok())
        {
            Some(record) => {
                let data =
                    serde_json::to_value(&record).map_err(|e| SyncError::Json(e.to_string()))?;
                let canonical = make_canonical_record(RecordKind::Routine, "routine", data)?;
                snapshot
                    .records
                    .insert((RecordKind::Routine, "routine".to_string()), canonical);
            }
            None => insert_invalid(&mut snapshot, RecordKind::Routine, "routine".into()),
        }
    }

    // Allowed settings only.
    {
        let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (key, value) = row?;
            if !SETTINGS_ALLOWLIST.contains(&key.as_str()) {
                continue;
            }
            if backup::validate_setting_record(&key, &value).is_err() {
                insert_invalid(&mut snapshot, RecordKind::Setting, key);
                continue;
            }
            let canonical =
                make_canonical_record(RecordKind::Setting, key, Value::String(value))?;
            snapshot
                .records
                .insert((RecordKind::Setting, canonical.local_id.clone()), canonical);
        }
    }

    Ok(snapshot)
}

fn load_meal_local(
    conn: &Connection,
    local_id: &str,
) -> Result<Option<CanonicalRecord>, LocalLoadError> {
    let row: Option<(i64, String, i64)> = conn
        .query_row(
            "SELECT id, date, eaten_at_unix FROM meals WHERE backup_id = ?1",
            params![local_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((id, raw_date, raw_eaten)) = row else {
        return Ok(None);
    };
    let mut stmt = conn.prepare(
        "SELECT name, grams, kcal, protein_g, carbs_g, fat_g, unit
         FROM meal_items WHERE meal_id = ?1 ORDER BY position, id",
    )?;
    let rows = stmt.query_map(params![id], |row| {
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
    for item in rows {
        items.push(backup::normalize_export_item(&item?));
    }
    let date = if crate::routine::is_valid_date(&raw_date) {
        raw_date
    } else {
        "1970-01-01".to_string()
    };
    let meal = BackupMeal {
        id: local_id.to_string(),
        date,
        eaten_at_unix: raw_eaten.clamp(0, 4_102_444_800),
        items,
        photo: None,
    };
    let data = serde_json::to_value(&meal)?;
    make_canonical_record(RecordKind::Meal, local_id, data).map(Some).map_err(|_| {
        LocalLoadError::Invalid(SkipReason::InvalidLocalData)
    })
}

pub(crate) fn load_local_record(
    conn: &Connection,
    kind: RecordKind,
    local_id: &str,
) -> Result<Option<CanonicalRecord>, LocalLoadError> {
    match kind {
        RecordKind::Meal => load_meal_local(conn, local_id),
        RecordKind::Measurement => {
            let row: Option<Measurement> = conn
                .query_row(
                    "SELECT date, weight_kg, waist_cm, neck_cm, hip_cm
                     FROM measurements WHERE date = ?1",
                    params![local_id],
                    |row| {
                        Ok(Measurement {
                            date: row.get(0)?,
                            weight_kg: row.get(1)?,
                            waist_cm: row.get(2)?,
                            neck_cm: row.get(3)?,
                            hip_cm: row.get(4)?,
                        })
                    },
                )
                .optional()?;
            let Some(m) = row else { return Ok(None) };
            if m.date != local_id || backup::validate_measurement_record(&m).is_err() {
                return Err(LocalLoadError::Invalid(SkipReason::InvalidLocalData));
            }
            let data = serde_json::to_value(&m)?;
            make_canonical_record(kind, local_id, data)
                .map(Some)
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidLocalData))
        }
        RecordKind::Goal => {
            let row: Option<GoalEntry> = conn
                .query_row(
                    "SELECT date, kcal FROM goal_history WHERE date = ?1",
                    params![local_id],
                    |row| {
                        Ok(GoalEntry {
                            date: row.get(0)?,
                            kcal: row.get(1)?,
                        })
                    },
                )
                .optional()?;
            let Some(g) = row else { return Ok(None) };
            if g.date != local_id || backup::validate_goal_record(&g).is_err() {
                return Err(LocalLoadError::Invalid(SkipReason::InvalidLocalData));
            }
            let data = serde_json::to_value(&g)?;
            make_canonical_record(kind, local_id, data)
                .map(Some)
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidLocalData))
        }
        RecordKind::CustomProduct => {
            let row: Option<(String, i64, String)> = conn
                .query_row(
                    "SELECT product_json, updated_at, unit FROM custom_products WHERE barcode = ?1",
                    params![local_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            let Some((json, updated_at, unit)) = row else {
                return Ok(None);
            };
            let mut product: Product = serde_json::from_str(&json)?;
            product.unit = PortionUnit::from_str_lossy(&unit);
            let cp = BackupCustomProduct {
                product,
                updated_at,
            };
            if cp.product.barcode != local_id
                || backup::validate_custom_product_record(&cp).is_err()
            {
                return Err(LocalLoadError::Invalid(SkipReason::InvalidLocalData));
            }
            let data = serde_json::to_value(&cp)?;
            make_canonical_record(kind, local_id, data)
                .map(Some)
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidLocalData))
        }
        RecordKind::ExerciseLog => {
            let Some((date, day_index, _name)) = parse_exercise_local_id(local_id) else {
                return Err(LocalLoadError::Invalid(SkipReason::InvalidLocalData));
            };
            let mut stmt = conn.prepare(
                "SELECT date, day_index, exercise_name, kg, sets_mask
                 FROM exercise_logs WHERE date = ?1 AND day_index = ?2",
            )?;
            let rows = stmt.query_map(params![date, i64::from(day_index)], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<f64>>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })?;
            let mut found = None;
            for row in rows {
                let (d, day, raw_name, kg, mask) = row?;
                let Ok(day) = u8::try_from(day) else {
                    continue;
                };
                let Ok(mask) = u16::try_from(mask) else {
                    continue;
                };
                let Ok(normalized) = validate_exercise_log(&d, day, &raw_name, kg, mask) else {
                    continue;
                };
                if exercise_local_id(&d, day, &normalized) == local_id {
                    found = Some(ExerciseLog {
                        date: d,
                        day_index: day,
                        exercise_name: normalized,
                        kg,
                        sets_mask: mask,
                    });
                    break;
                }
            }
            let Some(l) = found else { return Ok(None) };
            let canonical = canonicalize_payload(
                kind,
                local_id,
                serde_json::to_value(&l)?,
            )
            .map_err(LocalLoadError::Invalid)?;
            Ok(Some(canonical))
        }
        RecordKind::Profile => {
            let row: Option<String> = conn
                .query_row(
                    "SELECT value FROM settings WHERE key = 'profile'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(json) = row else { return Ok(None) };
            let profile: Profile = serde_json::from_str(&json)?;
            profile
                .validate()
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidLocalData))?;
            let data = serde_json::to_value(&profile)?;
            make_canonical_record(kind, "profile", data)
                .map(Some)
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidLocalData))
        }
        RecordKind::Routine => {
            let row: Option<String> = conn
                .query_row(
                    "SELECT value FROM settings WHERE key = 'routine'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(json) = row else { return Ok(None) };
            let record: RoutineRecord = serde_json::from_str(&json)?;
            let normalized = record.normalized();
            normalized
                .validate()
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidLocalData))?;
            let data = serde_json::to_value(&normalized)?;
            make_canonical_record(kind, "routine", data)
                .map(Some)
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidLocalData))
        }
        RecordKind::Setting => {
            if !SETTINGS_ALLOWLIST.contains(&local_id) {
                return Err(LocalLoadError::Invalid(SkipReason::InvalidLocalData));
            }
            let row: Option<String> = conn
                .query_row(
                    "SELECT value FROM settings WHERE key = ?1",
                    params![local_id],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(value) = row else { return Ok(None) };
            if backup::validate_setting_record(local_id, &value).is_err() {
                return Err(LocalLoadError::Invalid(SkipReason::InvalidLocalData));
            }
            make_canonical_record(kind, local_id, Value::String(value))
                .map(Some)
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidLocalData))
        }
    }
}

/// Applies a canonical live record to local tables, preserving the local photo
/// of an existing meal. Runs inside the caller's transaction.
pub(crate) fn apply_live_record(
    tx: &rusqlite::Transaction<'_>,
    canonical: &CanonicalRecord,
) -> Result<(), LocalLoadError> {
    let backup_store = |err: BackupError| LocalLoadError::Store(SyncError::Backup(err.to_string()));
    match canonical.kind {
        RecordKind::Meal => {
            let meal: BackupMeal =
                serde_json::from_value(canonical.data.clone()).map_err(|_| {
                    LocalLoadError::Invalid(SkipReason::InvalidPayload)
                })?;
            let existing: Option<i64> = tx
                .query_row(
                    "SELECT id FROM meals WHERE backup_id = ?1",
                    params![meal.id],
                    |row| row.get(0),
                )
                .optional()?;
            backup::write_meal_record(tx, existing, &meal).map_err(backup_store)?;
        }
        RecordKind::Measurement => {
            let m: Measurement = serde_json::from_value(canonical.data.clone())
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidPayload))?;
            backup::write_measurement_record(tx, &m).map_err(backup_store)?;
        }
        RecordKind::CustomProduct => {
            let cp: BackupCustomProduct = serde_json::from_value(canonical.data.clone())
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidPayload))?;
            backup::write_custom_product_record(tx, &cp).map_err(backup_store)?;
        }
        RecordKind::ExerciseLog => {
            let l: ExerciseLog = serde_json::from_value(canonical.data.clone())
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidPayload))?;
            backup::write_exercise_log_record(tx, &l, &l.exercise_name)
                .map_err(backup_store)?;
        }
        RecordKind::Goal => {
            let g: GoalEntry = serde_json::from_value(canonical.data.clone())
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidPayload))?;
            backup::write_goal_record(tx, &g).map_err(backup_store)?;
        }
        RecordKind::Profile => {
            let p: Profile = serde_json::from_value(canonical.data.clone())
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidPayload))?;
            backup::write_profile_record(tx, &p).map_err(backup_store)?;
        }
        RecordKind::Routine => {
            let r: RoutineRecord = serde_json::from_value(canonical.data.clone())
                .map_err(|_| LocalLoadError::Invalid(SkipReason::InvalidPayload))?;
            backup::write_routine_record(tx, &r).map_err(backup_store)?;
        }
        RecordKind::Setting => {
            let Value::String(value) = &canonical.data else {
                return Err(LocalLoadError::Invalid(SkipReason::InvalidPayload));
            };
            backup::write_setting_record(tx, &canonical.local_id, value)
                .map_err(backup_store)?;
        }
    }
    Ok(())
}

/// Applies a tombstone locally. Returns the local meal id whose photo file
/// should be removed after commit (same cleanup as deleting a meal in the app).
pub(crate) fn apply_tombstone(
    tx: &rusqlite::Transaction<'_>,
    kind: RecordKind,
    local_id: &str,
) -> Result<Option<i64>, LocalLoadError> {
    let backup_store = |err: BackupError| LocalLoadError::Store(SyncError::Backup(err.to_string()));
    match kind {
        RecordKind::Meal => {
            let row_id = backup::delete_meal_record_by_backup_id(tx, local_id)
                .map_err(backup_store)?;
            Ok(row_id)
        }
        RecordKind::Measurement => {
            if crate::routine::is_valid_date(local_id) {
                backup::delete_measurement_record(tx, local_id).map_err(backup_store)?;
            }
            Ok(None)
        }
        RecordKind::CustomProduct => {
            backup::delete_custom_product_record(tx, local_id).map_err(backup_store)?;
            Ok(None)
        }
        RecordKind::ExerciseLog => {
            if let Some((date, day, name)) = parse_exercise_local_id(local_id) {
                backup::delete_exercise_log_record(tx, &date, day, &name)
                    .map_err(backup_store)?;
            }
            Ok(None)
        }
        RecordKind::Goal => {
            if crate::routine::is_valid_date(local_id) {
                backup::delete_goal_record(tx, local_id).map_err(backup_store)?;
            }
            Ok(None)
        }
        RecordKind::Profile => {
            backup::delete_setting_record(tx, "profile").map_err(backup_store)?;
            Ok(None)
        }
        RecordKind::Routine => {
            backup::delete_setting_record(tx, "routine").map_err(backup_store)?;
            Ok(None)
        }
        RecordKind::Setting => {
            if SETTINGS_ALLOWLIST.contains(&local_id) {
                backup::delete_setting_record(tx, local_id).map_err(backup_store)?;
            }
            Ok(None)
        }
    }
}
