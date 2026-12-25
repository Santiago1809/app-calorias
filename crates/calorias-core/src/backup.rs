//! S34: local export/import (`soma-copia-AAAA-MM-DD.soma`).
//!
//! Backups are streamed: a ZIP file with `manifest.json`, `data.json` and
//! optional `fotos/<stable-id>.<ext>` entries is written straight to disk and
//! read entry-by-entry from a seekable file. Optional password protection
//! wraps the ZIP in a binary header + XChaCha20-Poly1305 STREAM container
//! (1 MiB chunks, header bound as AAD) defined in `cloud_crypto`.
//! Import runs in one SQLite transaction with crash-safe photo swap recovery.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use crc32fast::Hasher as Crc32;
use flate2::read::DeflateDecoder;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::adapters::sqlite::{MealLog, StoreError};
use crate::barcode::Product;
use crate::cloud_crypto::{self, CryptoError, BACKUP_PASSWORD_MIN_CHARS};
use crate::domain::{FoodItem, Nutrients, PortionUnit};
use crate::history::GoalEntry;
use crate::plan::{Measurement, Profile};
use crate::routine::RoutineRecord;
use crate::routine_log::{ExerciseLog, validate_exercise_log};

pub const BACKUP_FORMAT: &str = "soma-backup";
pub const BACKUP_SCHEMA_VERSION: u32 = 1;
pub const MAX_BACKUP_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const MAX_BACKUP_ENTRIES: usize = 50_000;
pub const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_DATA_JSON_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
pub const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const MAX_CENTRAL_DIR_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_PHOTO_BYTES: usize = 25 * 1024 * 1024;
pub const MAX_PHOTO_DATA_URL_BYTES: usize = 40 * 1024 * 1024;
pub const MAX_PHOTO_PIXELS: u64 = 40_000_000;
pub const MAX_PHOTO_SIDE: u32 = 12_000;
pub const MAX_SETTING_VALUE_BYTES: usize = 10_000;
const MAX_ITEMS_PER_MEAL: usize = 1000;
const MAX_ROWS_PER_KIND: usize = 200_000;
pub const PHOTO_SWAP_TOKEN_SETTING: &str = "backup.photo_swap_token";

/// Non-secret settings allowed in a backup. Anything not listed (AI keys,
/// local-only settings, unknown future keys) is never exported nor imported.
pub const SETTINGS_ALLOWLIST: &[&str] = &[
    "goal_kcal",
    "adaptive",
    "web_research",
    "provider",
    "model",
    "model_openai",
    "model_anthropic",
    "stt.model",
];

const STRUCTURED_SETTING_KEYS: &[&str] = &["profile", "routine"];

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("El archivo es demasiado grande para ser una copia de sôma.")]
    TooLarge,
    #[error("La copia supera el límite de 2 GB o 50 000 archivos. Prueba a exportar sin fotos.")]
    ExportLimit,
    #[error("No hay suficiente espacio libre para guardar la copia.")]
    NoSpace,
    #[error("El archivo no es una copia válida de sôma o está dañado.")]
    BadZip,
    #[error("La copia está dañada o no es válida: {0}")]
    BadManifest(String),
    #[error("Esta copia es de una versión más nueva de sôma y no se puede abrir aquí.")]
    FutureVersion(u32),
    #[error("La copia está dañada o no es válida: {0}")]
    BadData(String),
    #[error("La copia incluye una foto dañada o no permitida.")]
    BadPhoto,
    #[error("La contraseña debe tener al menos 8 caracteres.")]
    PasswordTooShort,
    #[error("Esta copia está protegida con contraseña. Escríbela para abrirla.")]
    EncryptedNeedsPassword,
    #[error("No pude abrir la copia: contraseña incorrecta o archivo dañado.")]
    DecryptFailed,
    #[error("No pude cifrar la copia: {0}")]
    Crypto(String),
    #[error("No pude leer o escribir el archivo: {0}")]
    Io(String),
    #[error("No pude terminar de limpiar la copia anterior de tus fotos. Reinicia la app e inténtalo de nuevo.")]
    StalePhotoDirs,
    #[error("No se pudo guardar en la base de datos: {0}")]
    Store(String),
}

impl From<StoreError> for BackupError {
    fn from(err: StoreError) -> Self {
        Self::Store(err.to_string())
    }
}

impl From<rusqlite::Error> for BackupError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Store(err.to_string())
    }
}

fn looks_out_of_space(message: &str) -> bool {
    let lower = message.to_lowercase();
    lower.contains("no space left")
        || lower.contains("not enough space")
        || lower.contains("disk full")
        || lower.contains("espacio libre")
}

fn map_io(err: std::io::Error) -> BackupError {
    let code = err.raw_os_error();
    if err.kind() == std::io::ErrorKind::StorageFull
        || matches!(code, Some(28) | Some(112))
        || looks_out_of_space(&err.to_string())
    {
        BackupError::NoSpace
    } else {
        BackupError::Io(err.to_string())
    }
}

impl From<CryptoError> for BackupError {
    fn from(err: CryptoError) -> Self {
        match err {
            CryptoError::AuthenticationFailed => Self::DecryptFailed,
            CryptoError::UnsupportedVersion(_) => Self::FutureVersion(u32::MAX),
            CryptoError::Malformed(_) | CryptoError::UnsupportedAlgorithm => Self::DecryptFailed,
            CryptoError::Io(message) if looks_out_of_space(&message) => Self::NoSpace,
            CryptoError::Io(message) => Self::Io(message),
            other => Self::Crypto(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    Merge,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupCounts {
    pub meals: u64,
    pub measurements: u64,
    pub routines: u64,
    pub custom_products: u64,
    pub exercise_logs: u64,
    pub goals: u64,
    pub photos: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub schema_version: u32,
    pub app_version: String,
    pub date: String,
    pub counts: BackupCounts,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupMeal {
    pub id: String,
    pub date: String,
    pub eaten_at_unix: i64,
    pub items: Vec<FoodItem>,
    #[serde(default)]
    pub photo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupCustomProduct {
    pub product: Product,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupData {
    pub profile: Option<Profile>,
    #[serde(default)]
    pub goal_history: Vec<GoalEntry>,
    pub meals: Vec<BackupMeal>,
    pub measurements: Vec<Measurement>,
    pub routine: Option<RoutineRecord>,
    #[serde(default)]
    pub exercise_logs: Vec<ExerciseLog>,
    pub custom_products: Vec<BackupCustomProduct>,
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupPreview {
    pub encrypted: bool,
    pub app_version: String,
    pub date: String,
    pub schema_version: u32,
    pub counts: BackupCounts,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BackupStats {
    pub meals: u64,
    pub measurements: u64,
    pub routines: u64,
    pub custom_products: u64,
    pub exercise_logs: u64,
    pub goals: u64,
    pub photos: u64,
    pub photo_bytes: u64,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportResult {
    pub skipped_photos: u64,
    pub skipped_rows: u64,
    pub encrypted: bool,
    pub entries: u64,
    pub file_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    pub mode_replace: bool,
    pub added_meals: u64,
    pub skipped_meals: u64,
    pub added_measurements: u64,
    pub added_exercise_logs: u64,
    pub added_custom_products: u64,
    pub added_goals: u64,
    pub photos_written: u64,
    pub rows_skipped_bad_photo: u64,
}

pub(crate) fn stable_meal_id(row_id: i64, date: &str, eaten_at: i64, items: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"soma-meal-v1\0");
    hasher.update(row_id.to_be_bytes());
    hasher.update(b"\0");
    hasher.update(date.as_bytes());
    hasher.update(b"\0");
    hasher.update(eaten_at.to_be_bytes());
    hasher.update(b"\0");
    hasher.update(items.as_bytes());
    hex_lower(&hasher.finalize())
}

fn content_meal_id(date: &str, eaten_at: i64, items_json: &str, occurrence: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"soma-meal-v0\0");
    hasher.update(date.as_bytes());
    hasher.update(b"\0");
    hasher.update(eaten_at.to_be_bytes());
    hasher.update(b"\0");
    hasher.update(occurrence.to_be_bytes());
    hasher.update(b"\0");
    hasher.update(items_json.as_bytes());
    hex_lower(&hasher.finalize())
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn random_token() -> Result<String, BackupError> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes)
        .map_err(|_| BackupError::Crypto("no se pudo generar el identificador temporal".into()))?;
    Ok(hex_lower(&bytes))
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempArtifact {
    path: PathBuf,
    dir: bool,
}

impl TempArtifact {
    fn file(path: PathBuf) -> Self {
        Self { path, dir: false }
    }
    fn dir(path: PathBuf) -> Self {
        Self { path, dir: true }
    }
    fn path(&self) -> &Path {
        &self.path
    }
    fn disarm(&mut self) {
        self.path = PathBuf::new();
    }
}

impl Drop for TempArtifact {
    fn drop(&mut self) {
        if self.path.as_os_str().is_empty() {
            return;
        }
        if self.dir {
            let _ = std::fs::remove_dir_all(&self.path);
        } else {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn unique_temp_path(temp_dir: &Path, prefix: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    temp_dir.join(format!("{prefix}-{}-{n}-{nanos}.tmp", std::process::id()))
}

fn open_private_new(path: &Path) -> Result<File, BackupError> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map_err(map_io)
}

fn open_output(path: &Path) -> Result<File, BackupError> {
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map_err(map_io)
}

fn validate_date(date: &str, field: &str) -> Result<(), BackupError> {
    if !crate::routine::is_valid_date(date) {
        return Err(BackupError::BadData(format!(
            "{field} no es una fecha válida"
        )));
    }
    Ok(())
}

fn validate_meal_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn validate_item_strict(item: &FoodItem) -> Result<(), BackupError> {
    let name = item.name.trim();
    if name.is_empty() || name.chars().count() > 300 {
        return Err(BackupError::BadData("nombre de alimento inválido".into()));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(BackupError::BadData("nombre de alimento inválido".into()));
    }
    let valid_num = |v: f64, max: f64| v.is_finite() && (0.0..=max).contains(&v);
    if !valid_num(item.grams, 1_000_000.0) {
        return Err(BackupError::BadData("cantidad de alimento inválida".into()));
    }
    let n = item.nutrients;
    if !valid_num(n.kcal, 1_000_000.0)
        || !valid_num(n.protein_g, 1_000_000.0)
        || !valid_num(n.carbs_g, 1_000_000.0)
        || !valid_num(n.fat_g, 1_000_000.0)
    {
        return Err(BackupError::BadData(
            "nutrientes de alimento inválidos".into(),
        ));
    }
    if let Some(source) = &item.source {
        match source {
            crate::domain::FoodSource::Researched { title, url } => {
                if title.trim().is_empty()
                    || title.chars().count() > 300
                    || title.chars().any(char::is_control)
                {
                    return Err(BackupError::BadData("fuente de alimento inválida".into()));
                }
                if url.len() > 2048
                    || !(url.starts_with("https://") || url.starts_with("http://"))
                    || url.chars().any(char::is_control)
                {
                    return Err(BackupError::BadData("fuente de alimento inválida".into()));
                }
            }
            crate::domain::FoodSource::Estimated => {}
        }
    }
    Ok(())
}

pub(crate) fn validate_meal_record(meal: &BackupMeal) -> Result<(), BackupError> {
    validate_date(&meal.date, "fecha de comida")?;
    if !validate_meal_id(&meal.id) {
        return Err(BackupError::BadData("identificador de comida inválido".into()));
    }
    if !(0..=4_102_444_800).contains(&meal.eaten_at_unix) {
        return Err(BackupError::BadData("hora de comida inválida".into()));
    }
    if meal.items.len() > MAX_ITEMS_PER_MEAL {
        return Err(BackupError::BadData(
            "una comida tiene demasiados alimentos".into(),
        ));
    }
    for item in &meal.items {
        validate_item_strict(item)?;
    }
    if let Some(photo) = &meal.photo
        && !valid_photo_entry_name(photo)
    {
        return Err(BackupError::BadPhoto);
    }
    Ok(())
}

pub(crate) fn validate_measurement_record(m: &Measurement) -> Result<(), BackupError> {
    m.validate()
        .map_err(|e| BackupError::BadData(e.to_string()))
}

pub(crate) fn validate_goal_record(g: &GoalEntry) -> Result<(), BackupError> {
    validate_date(&g.date, "fecha de meta")?;
    if !g.kcal.is_finite() || g.kcal <= 0.0 || g.kcal > 100_000.0 {
        return Err(BackupError::BadData("meta calórica inválida".into()));
    }
    Ok(())
}

pub(crate) fn validate_exercise_record(log: &ExerciseLog) -> Result<String, BackupError> {
    validate_exercise_log(
        &log.date,
        log.day_index,
        &log.exercise_name,
        log.kg,
        log.sets_mask,
    )
    .map_err(|e| BackupError::BadData(e.to_string()))
}

pub(crate) fn validate_custom_product_record(
    cp: &BackupCustomProduct,
) -> Result<(), BackupError> {
    if !cp.product.is_valid() || !cp.product.has_nutrition() {
        return Err(BackupError::BadData("producto propio inválido".into()));
    }
    if cp.updated_at < 0 || cp.updated_at > 4_102_444_800 {
        return Err(BackupError::BadData(
            "fecha de producto propio inválida".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_setting_record(key: &str, value: &str) -> Result<(), BackupError> {
    if key.is_empty() || key.len() > 100 {
        return Err(BackupError::BadData("ajuste inválido".into()));
    }
    if value.len() > MAX_SETTING_VALUE_BYTES || value.contains('\0') {
        return Err(BackupError::BadData("valor de ajuste inválido".into()));
    }
    Ok(())
}

pub(crate) fn canonicalize_meal_record(meal: &BackupMeal) -> Result<BackupMeal, BackupError> {
    validate_meal_record(meal)?;
    Ok(BackupMeal {
        id: meal.id.clone(),
        date: meal.date.clone(),
        eaten_at_unix: meal.eaten_at_unix,
        items: meal.items.iter().map(normalize_export_item).collect(),
        photo: None,
    })
}

fn validate_data(data: &BackupData) -> Result<BackupData, BackupError> {
    if data.meals.len() > MAX_ROWS_PER_KIND
        || data.measurements.len() > MAX_ROWS_PER_KIND
        || data.goal_history.len() > MAX_ROWS_PER_KIND
        || data.exercise_logs.len() > MAX_ROWS_PER_KIND
        || data.custom_products.len() > MAX_ROWS_PER_KIND
    {
        return Err(BackupError::BadData("demasiados registros en la copia".into()));
    }
    if let Some(profile) = &data.profile {
        profile
            .validate()
            .map_err(|e| BackupError::BadData(e.to_string()))?;
    }
    let mut meal_ids = HashSet::new();
    for meal in &data.meals {
        validate_meal_record(meal)?;
        if !meal_ids.insert(meal.id.clone()) {
            return Err(BackupError::BadData(
                "identificador de comida duplicado".into(),
            ));
        }
    }
    let mut measurement_dates = HashSet::new();
    for m in &data.measurements {
        validate_measurement_record(m)?;
        if !measurement_dates.insert(m.date.clone()) {
            return Err(BackupError::BadData("medición duplicada".into()));
        }
    }
    let mut goal_dates = HashSet::new();
    for g in &data.goal_history {
        validate_goal_record(g)?;
        if !goal_dates.insert(g.date.clone()) {
            return Err(BackupError::BadData("meta duplicada".into()));
        }
    }
    if let Some(routine) = &data.routine {
        routine
            .validate()
            .map_err(|e| BackupError::BadData(e.to_string()))?;
    }
    let mut log_keys = HashSet::new();
    for log in &data.exercise_logs {
        let normalized = validate_exercise_record(log)?;
        if !log_keys.insert((log.date.clone(), log.day_index, normalized)) {
            return Err(BackupError::BadData(
                "registro de rutina duplicado".into(),
            ));
        }
    }
    let mut barcodes = HashSet::new();
    for cp in &data.custom_products {
        validate_custom_product_record(cp)?;
        if !barcodes.insert(cp.product.barcode.clone()) {
            return Err(BackupError::BadData("producto propio duplicado".into()));
        }
    }
    for (key, value) in &data.settings {
        validate_setting_record(key, value)?;
    }
    Ok(data.clone())
}

fn valid_photo_entry_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("fotos/") else {
        return false;
    };
    let Some((stem, ext)) = rest.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem.len() <= 80
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && matches!(ext, "jpg" | "jpeg" | "png")
}

fn sanitize_export_name(name: &str) -> String {
    let mut cleaned = String::with_capacity(name.len());
    let mut last_space = false;
    for ch in name.chars() {
        let ch = if ch.is_control() { ' ' } else { ch };
        if ch == '\u{feff}' || ch == '\u{200b}' {
            continue;
        }
        if ch.is_whitespace() {
            if !last_space {
                cleaned.push(' ');
                last_space = true;
            }
        } else {
            cleaned.push(ch);
            last_space = false;
        }
    }
    let trimmed = cleaned.trim();
    let mut out: String = trimmed.chars().take(300).collect();
    if out.is_empty() {
        out = "Alimento".to_string();
    }
    out
}

fn normalize_export_number(value: f64, max: f64) -> f64 {
    if !value.is_finite() || value < 0.0 {
        0.0
    } else if value > max {
        max
    } else {
        value
    }
}

pub(crate) fn normalize_export_item(item: &FoodItem) -> FoodItem {
    FoodItem {
        name: sanitize_export_name(&item.name),
        grams: normalize_export_number(item.grams, 1_000_000.0),
        nutrients: Nutrients {
            kcal: normalize_export_number(item.nutrients.kcal, 1_000_000.0),
            protein_g: normalize_export_number(item.nutrients.protein_g, 1_000_000.0),
            carbs_g: normalize_export_number(item.nutrients.carbs_g, 1_000_000.0),
            fat_g: normalize_export_number(item.nutrients.fat_g, 1_000_000.0),
        },
        unit: item.unit,
        source: item.source.clone(),
    }
}

fn validate_photo_bytes(data: &[u8]) -> Result<(&'static str, String), BackupError> {
    if data.is_empty() || data.len() > MAX_PHOTO_BYTES {
        return Err(BackupError::BadPhoto);
    }
    let mut reader = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| BackupError::BadPhoto)?;
    let format = reader.format().ok_or(BackupError::BadPhoto)?;
    if !matches!(format, image::ImageFormat::Jpeg | image::ImageFormat::Png) {
        return Err(BackupError::BadPhoto);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PHOTO_SIDE);
    limits.max_image_height = Some(MAX_PHOTO_SIDE);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| BackupError::BadPhoto)?;
    let (w, h) = (u64::from(image.width()), u64::from(image.height()));
    if w == 0 || h == 0 || w * h > MAX_PHOTO_PIXELS {
        return Err(BackupError::BadPhoto);
    }
    let mime = match format {
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Png => "image/png",
        _ => return Err(BackupError::BadPhoto),
    };
    Ok((mime, format!("data:{mime};base64,{}", STANDARD.encode(data))))
}

fn validate_photo_file(path: &Path) -> Result<&'static str, BackupError> {
    let meta = std::fs::metadata(path).map_err(map_io)?;
    if meta.len() == 0 || meta.len() > MAX_PHOTO_BYTES as u64 {
        return Err(BackupError::BadPhoto);
    }
    let file = File::open(path).map_err(map_io)?;
    let mut reader = image::ImageReader::new(BufReader::new(file))
        .with_guessed_format()
        .map_err(|_| BackupError::BadPhoto)?;
    let format = reader.format().ok_or(BackupError::BadPhoto)?;
    if !matches!(format, image::ImageFormat::Jpeg | image::ImageFormat::Png) {
        return Err(BackupError::BadPhoto);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PHOTO_SIDE);
    limits.max_image_height = Some(MAX_PHOTO_SIDE);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| BackupError::BadPhoto)?;
    let (w, h) = (u64::from(image.width()), u64::from(image.height()));
    if w == 0 || h == 0 || w * h > MAX_PHOTO_PIXELS {
        return Err(BackupError::BadPhoto);
    }
    Ok(match format {
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Png => "image/png",
        _ => return Err(BackupError::BadPhoto),
    })
}

fn data_url_bytes(data_url: &str) -> Option<(Vec<u8>, &'static str, &'static str)> {
    let (encoded, mime, ext) = if let Some(rest) = data_url
        .strip_prefix("data:image/jpeg;base64,")
        .or_else(|| data_url.strip_prefix("data:image/jpg;base64,"))
    {
        (rest, "image/jpeg", "jpg")
    } else {
        (
            data_url.strip_prefix("data:image/png;base64,")?,
            "image/png",
            "png",
        )
    };
    let bytes = STANDARD.decode(encoded.trim()).ok()?;
    Some((bytes, mime, ext))
}

fn write_data_url_file(mime: &str, raw_path: &Path, dest: &Path) -> Result<(), BackupError> {
    let mut input = File::open(raw_path).map_err(map_io)?;
    let mut out = open_private_new(dest)?;
    out.write_all(format!("data:{mime};base64,").as_bytes())
        .map_err(map_io)?;
    let mut buf = vec![0u8; 48 * 1024]; // multiple of 3 for clean base64 chunks
    loop {
        let read = input.read(&mut buf).map_err(map_io)?;
        if read == 0 {
            break;
        }
        let encoded = STANDARD.encode(&buf[..read]);
        out.write_all(encoded.as_bytes()).map_err(map_io)?;
    }
    out.flush().map_err(map_io)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Streaming ZIP writer (stored entries, seekable output file)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ZipOutEntry {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
}

struct ZipFileWriter {
    file: File,
    entries: Vec<ZipOutEntry>,
    total_uncompressed: u64,
    position: u64,
}

struct ZipEntryWriter<'a> {
    writer: &'a mut ZipFileWriter,
    name: String,
    header_offset: u64,
    crc: Crc32,
    written: u64,
}

impl ZipFileWriter {
    fn create(path: &Path) -> Result<Self, BackupError> {
        let mut file = open_output(path)?;
        file.seek(SeekFrom::Start(0)).map_err(map_io)?;
        Ok(Self {
            file,
            entries: Vec::new(),
            total_uncompressed: 0,
            position: 0,
        })
    }

    fn begin_entry(&mut self, name: &str) -> Result<ZipEntryWriter<'_>, BackupError> {
        safe_zip_name(name).map_err(|_| BackupError::BadData("nombre de entrada inválido".into()))?;
        if self.entries.len() >= MAX_BACKUP_ENTRIES {
            return Err(BackupError::ExportLimit);
        }
        let name_bytes = name.as_bytes();
        let header_offset = self.position;
        let mut header = Vec::with_capacity(30 + name_bytes.len());
        header.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        header.extend_from_slice(&20u16.to_le_bytes());
        header.extend_from_slice(&0x0800u16.to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        header.extend_from_slice(&0x0021u16.to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes());
        header.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        header.extend_from_slice(name_bytes);
        self.file.write_all(&header).map_err(map_io)?;
        self.position += header.len() as u64;
        if self.position > MAX_BACKUP_FILE_BYTES {
            return Err(BackupError::ExportLimit);
        }
        Ok(ZipEntryWriter {
            writer: self,
            name: name.to_string(),
            header_offset,
            crc: Crc32::new(),
            written: 0,
        })
    }

    fn finish(mut self) -> Result<(u64, u64), BackupError> {
        let count = u16::try_from(self.entries.len()).map_err(|_| BackupError::ExportLimit)?;
        let cd_offset = u32::try_from(self.position).map_err(|_| BackupError::ExportLimit)?;
        for entry in &self.entries {
            let name_bytes = entry.name.as_bytes();
            let mut central = Vec::with_capacity(46 + name_bytes.len());
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0x0021u16.to_le_bytes());
            central.extend_from_slice(&entry.crc.to_le_bytes());
            central.extend_from_slice(&entry.size.to_le_bytes());
            central.extend_from_slice(&entry.size.to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&entry.offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
            self.file.write_all(&central).map_err(map_io)?;
            self.position += central.len() as u64;
        }
        let cd_size = u32::try_from(
            self.entries
                .iter()
                .map(|e| 46 + e.name.len())
                .sum::<usize>(),
        )
        .map_err(|_| BackupError::ExportLimit)?;
        if self.position > MAX_BACKUP_FILE_BYTES {
            return Err(BackupError::ExportLimit);
        }
        let comment = b"soma-backup-v1";
        let mut eocd = Vec::with_capacity(22 + comment.len());
        eocd.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        eocd.extend_from_slice(&count.to_le_bytes());
        eocd.extend_from_slice(&count.to_le_bytes());
        eocd.extend_from_slice(&cd_size.to_le_bytes());
        eocd.extend_from_slice(&cd_offset.to_le_bytes());
        eocd.extend_from_slice(&(comment.len() as u16).to_le_bytes());
        eocd.extend_from_slice(comment);
        self.file.write_all(&eocd).map_err(map_io)?;
        self.position += eocd.len() as u64;
        self.file.flush().map_err(map_io)?;
        if self.position > MAX_BACKUP_FILE_BYTES {
            return Err(BackupError::ExportLimit);
        }
        Ok((self.entries.len() as u64, self.position))
    }
}

impl ZipEntryWriter<'_> {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), BackupError> {
        if bytes.is_empty() {
            return Ok(());
        }
        let new_written = self
            .written
            .checked_add(bytes.len() as u64)
            .ok_or(BackupError::ExportLimit)?;
        if new_written > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(BackupError::ExportLimit);
        }
        let new_total = self
            .writer
            .total_uncompressed
            .checked_add(bytes.len() as u64)
            .ok_or(BackupError::ExportLimit)?;
        if new_total > MAX_TOTAL_UNCOMPRESSED_BYTES
            || self.writer.position + bytes.len() as u64 > MAX_BACKUP_FILE_BYTES
        {
            return Err(BackupError::ExportLimit);
        }
        self.crc.update(bytes);
        self.writer.file.write_all(bytes).map_err(map_io)?;
        self.writer.position += bytes.len() as u64;
        self.writer.total_uncompressed = new_total;
        self.written = new_written;
        Ok(())
    }

    fn finish(self) -> Result<(), BackupError> {
        let crc = self.crc.clone().finalize();
        let size = u32::try_from(self.written).map_err(|_| BackupError::ExportLimit)?;
        let end = self.writer.position;
        self.writer
            .file
            .seek(SeekFrom::Start(self.header_offset + 14))
            .map_err(map_io)?;
        let mut patch = Vec::with_capacity(12);
        patch.extend_from_slice(&crc.to_le_bytes());
        patch.extend_from_slice(&size.to_le_bytes());
        patch.extend_from_slice(&size.to_le_bytes());
        self.writer.file.write_all(&patch).map_err(map_io)?;
        self.writer
            .file
            .seek(SeekFrom::Start(end))
            .map_err(map_io)?;
        self.writer.entries.push(ZipOutEntry {
            name: self.name,
            crc,
            size,
            offset: u32::try_from(self.header_offset).map_err(|_| BackupError::ExportLimit)?,
        });
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Streaming ZIP reader (seekable file, stored or deflate)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ZipEntryMeta {
    name: String,
    method: u16,
    flags: u16,
    crc: u32,
    comp_size: u64,
    uncomp_size: u64,
    local_offset: u64,
    time: u16,
    date: u16,
}

struct ZipFileReader {
    file: File,
    entries: BTreeMap<String, ZipEntryMeta>,
    strict: bool,
    cd_offset: u64,
}

fn read_u16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}
fn read_u32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn safe_zip_name(name: &str) -> Result<(), BackupError> {
    if name.is_empty()
        || name.len() > 180
        || name.starts_with('/')
        || name.contains('\\')
        || name.chars().any(|c| c.is_control() || c == '\0')
    {
        return Err(BackupError::BadZip);
    }
    for part in name.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') {
            return Err(BackupError::BadZip);
        }
    }
    Ok(())
}

impl ZipFileReader {
    fn open(mut file: File) -> Result<Self, BackupError> {
        let len = file.metadata().map_err(map_io)?.len();
        if len > MAX_BACKUP_FILE_BYTES {
            return Err(BackupError::TooLarge);
        }
        if len < 22 {
            return Err(BackupError::BadZip);
        }
        let tail_len = len.min(22 + 65_535);
        let tail_start = len - tail_len;
        file.seek(SeekFrom::Start(tail_start)).map_err(map_io)?;
        let mut tail = vec![0u8; tail_len as usize];
        file.read_exact(&mut tail).map_err(map_io)?;
        let mut eocd = None;
        let mut pos = tail.len() - 22;
        loop {
            if read_u32(&tail, pos) == Some(0x0605_4b50) {
                let comment_len = read_u16(&tail, pos + 20).unwrap_or(0) as usize;
                if pos + 22 + comment_len == tail.len() {
                    eocd = Some(pos);
                    break;
                }
            }
            if pos == 0 {
                break;
            }
            pos -= 1;
        }
        let eocd = eocd.ok_or(BackupError::BadZip)?;
        let eocd_abs = tail_start + eocd as u64;
        let comment_start = eocd + 22;
        let comment = &tail[comment_start..];
        if !comment.is_empty() && comment != b"soma-backup-v1" {
            return Err(BackupError::BadZip);
        }
        let strict = comment == b"soma-backup-v1";
        let disk = read_u16(&tail, eocd + 4).ok_or(BackupError::BadZip)?;
        let cd_disk = read_u16(&tail, eocd + 6).ok_or(BackupError::BadZip)?;
        let disk_entries = read_u16(&tail, eocd + 8).ok_or(BackupError::BadZip)?;
        let total_entries = read_u16(&tail, eocd + 10).ok_or(BackupError::BadZip)?;
        if disk != 0 || cd_disk != 0 || disk_entries != total_entries {
            return Err(BackupError::BadZip);
        }
        let entries_count = total_entries as usize;
        if entries_count == 0 || entries_count > MAX_BACKUP_ENTRIES {
            return Err(BackupError::BadZip);
        }
        let cd_size = read_u32(&tail, eocd + 12).ok_or(BackupError::BadZip)? as u64;
        let cd_offset = read_u32(&tail, eocd + 16).ok_or(BackupError::BadZip)? as u64;
        if cd_size > MAX_CENTRAL_DIR_BYTES {
            return Err(BackupError::TooLarge);
        }
        let cd_end = cd_offset.checked_add(cd_size).ok_or(BackupError::BadZip)?;
        if cd_end > eocd_abs || cd_offset > eocd_abs {
            return Err(BackupError::BadZip);
        }
        file.seek(SeekFrom::Start(cd_offset)).map_err(map_io)?;
        let mut cd = vec![0u8; cd_size as usize];
        file.read_exact(&mut cd).map_err(map_io)?;
        let mut entries = BTreeMap::new();
        let mut total_uncompressed = 0u64;
        let mut cursor = 0usize;
        for _ in 0..entries_count {
            if cursor + 46 > cd.len() || read_u32(&cd, cursor) != Some(0x0201_4b50) {
                return Err(BackupError::BadZip);
            }
            let made_by = read_u16(&cd, cursor + 4).ok_or(BackupError::BadZip)?;
            let needed = read_u16(&cd, cursor + 6).ok_or(BackupError::BadZip)?;
            let flags = read_u16(&cd, cursor + 8).ok_or(BackupError::BadZip)?;
            let method = read_u16(&cd, cursor + 10).ok_or(BackupError::BadZip)?;
            let ctime = read_u16(&cd, cursor + 12).ok_or(BackupError::BadZip)?;
            let cdate = read_u16(&cd, cursor + 14).ok_or(BackupError::BadZip)?;
            let crc = read_u32(&cd, cursor + 16).ok_or(BackupError::BadZip)?;
            let comp_size = read_u32(&cd, cursor + 20).ok_or(BackupError::BadZip)? as u64;
            let uncomp_size = read_u32(&cd, cursor + 24).ok_or(BackupError::BadZip)? as u64;
            let name_len = read_u16(&cd, cursor + 28).ok_or(BackupError::BadZip)? as usize;
            let extra_len = read_u16(&cd, cursor + 30).ok_or(BackupError::BadZip)? as usize;
            let comment_len = read_u16(&cd, cursor + 32).ok_or(BackupError::BadZip)? as usize;
            let disk_start = read_u16(&cd, cursor + 34).ok_or(BackupError::BadZip)?;
            let internal_attr = read_u16(&cd, cursor + 36).ok_or(BackupError::BadZip)?;
            let external_attr = read_u32(&cd, cursor + 38).ok_or(BackupError::BadZip)?;
            let local_offset = read_u32(&cd, cursor + 42).ok_or(BackupError::BadZip)? as u64;
            let name_start = cursor + 46;
            let name_end = name_start.checked_add(name_len).ok_or(BackupError::BadZip)?;
            let next_cursor = name_end
                .checked_add(extra_len)
                .and_then(|v| v.checked_add(comment_len))
                .ok_or(BackupError::BadZip)?;
            if next_cursor > cd.len() {
                return Err(BackupError::BadZip);
            }
            let name = std::str::from_utf8(&cd[name_start..name_end])
                .map_err(|_| BackupError::BadZip)?
                .to_string();
            safe_zip_name(&name)?;
            if entries.contains_key(&name) {
                return Err(BackupError::BadZip);
            }
            if flags & 0x0001 != 0 || flags & !0x0808 != 0 || disk_start != 0 {
                return Err(BackupError::BadZip);
            }
            if !matches!(method, 0 | 8) {
                return Err(BackupError::BadZip);
            }
            if uncomp_size > MAX_ENTRY_UNCOMPRESSED_BYTES || comp_size > MAX_BACKUP_FILE_BYTES {
                return Err(BackupError::TooLarge);
            }
            if strict
                && (made_by != 20
                    || needed != 20
                    || internal_attr != 0
                    || external_attr != 0
                    || extra_len != 0
                    || comment_len != 0
                    || flags != 0x0800)
            {
                return Err(BackupError::BadZip);
            }
            if !strict && !(10..=63).contains(&needed) {
                return Err(BackupError::BadZip);
            }
            total_uncompressed = total_uncompressed
                .checked_add(uncomp_size)
                .ok_or(BackupError::TooLarge)?;
            if total_uncompressed > MAX_TOTAL_UNCOMPRESSED_BYTES {
                return Err(BackupError::TooLarge);
            }
            entries.insert(
                name.clone(),
                ZipEntryMeta {
                    name,
                    method,
                    flags,
                    crc,
                    comp_size,
                    uncomp_size,
                    local_offset,
                    time: ctime,
                    date: cdate,
                },
            );
            cursor = next_cursor;
        }
        if cursor != cd.len() {
            return Err(BackupError::BadZip);
        }
        Ok(Self {
            file,
            entries,
            strict,
            cd_offset,
        })
    }

    fn read_entry_to(
        &mut self,
        name: &str,
        writer: &mut impl Write,
        limit: u64,
    ) -> Result<u64, BackupError> {
        let meta = self
            .entries
            .get(name)
            .cloned()
            .ok_or(BackupError::BadZip)?;
        if meta.uncomp_size > limit || meta.uncomp_size > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(BackupError::TooLarge);
        }
        let lh = meta.local_offset;
        if lh + 30 > self.cd_offset {
            return Err(BackupError::BadZip);
        }
        self.file.seek(SeekFrom::Start(lh)).map_err(map_io)?;
        let mut header = [0u8; 30];
        self.file.read_exact(&mut header).map_err(map_io)?;
        if read_u32(&header, 0) != Some(0x0403_4b50) {
            return Err(BackupError::BadZip);
        }
        let lneeded = read_u16(&header, 4).ok_or(BackupError::BadZip)?;
        let lflags = read_u16(&header, 6).ok_or(BackupError::BadZip)?;
        let lmethod = read_u16(&header, 8).ok_or(BackupError::BadZip)?;
        let ltime = read_u16(&header, 10).ok_or(BackupError::BadZip)?;
        let ldate = read_u16(&header, 12).ok_or(BackupError::BadZip)?;
        let lcrc = read_u32(&header, 14).ok_or(BackupError::BadZip)?;
        let lcomp = read_u32(&header, 18).ok_or(BackupError::BadZip)? as u64;
        let luncomp = read_u32(&header, 22).ok_or(BackupError::BadZip)? as u64;
        let lname_len = read_u16(&header, 26).ok_or(BackupError::BadZip)? as usize;
        let lextra_len = read_u16(&header, 28).ok_or(BackupError::BadZip)? as usize;
        let bad_local = lflags & 0x0001 != 0
            || lmethod != meta.method
            || lflags != meta.flags
            || ltime != meta.time
            || ldate != meta.date
            || (self.strict
                && (lneeded != 20
                    || lcrc != meta.crc
                    || lcomp != meta.comp_size
                    || luncomp != meta.uncomp_size
                    || lextra_len != 0))
            || (!self.strict
                && lflags & 0x0008 == 0
                && (lcrc != meta.crc
                    || lcomp != meta.comp_size
                    || luncomp != meta.uncomp_size));
        if bad_local {
            return Err(BackupError::BadZip);
        }
        let mut name_buf = vec![0u8; lname_len];
        self.file.read_exact(&mut name_buf).map_err(map_io)?;
        if name_buf != meta.name.as_bytes() {
            return Err(BackupError::BadZip);
        }
        if lextra_len > 0 {
            let mut skip = vec![0u8; lextra_len];
            self.file.read_exact(&mut skip).map_err(map_io)?;
        }
        let data_start = lh
            .checked_add(30 + lname_len as u64 + lextra_len as u64)
            .ok_or(BackupError::BadZip)?;
        let data_end = data_start
            .checked_add(meta.comp_size)
            .ok_or(BackupError::BadZip)?;
        if data_end > self.cd_offset {
            return Err(BackupError::BadZip);
        }
        self.file
            .seek(SeekFrom::Start(data_start))
            .map_err(map_io)?;
        let mut crc = Crc32::new();
        let mut written = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        match meta.method {
            0 => {
                if meta.comp_size != meta.uncomp_size {
                    return Err(BackupError::BadZip);
                }
                let mut remaining = meta.comp_size;
                while remaining > 0 {
                    let want = remaining.min(buf.len() as u64) as usize;
                    self.file
                        .read_exact(&mut buf[..want])
                        .map_err(map_io)?;
                    crc.update(&buf[..want]);
                    writer.write_all(&buf[..want]).map_err(map_io)?;
                    written += want as u64;
                    remaining -= want as u64;
                }
            }
            8 => {
                let allowed = limit.min(meta.uncomp_size);
                let take = (&mut self.file).take(meta.comp_size);
                let decoder = DeflateDecoder::new(take);
                let mut limited = decoder.take(allowed + 1);
                loop {
                    let read = limited.read(&mut buf).map_err(|_| BackupError::BadZip)?;
                    if read == 0 {
                        break;
                    }
                    written += read as u64;
                    if written > allowed {
                        return Err(BackupError::TooLarge);
                    }
                    crc.update(&buf[..read]);
                    writer.write_all(&buf[..read]).map_err(map_io)?;
                }
                let decoder = limited.into_inner();
                let take = decoder.into_inner();
                if take.limit() != 0 {
                    return Err(BackupError::BadZip);
                }
            }
            _ => return Err(BackupError::BadZip),
        }
        if written != meta.uncomp_size {
            return Err(BackupError::BadZip);
        }
        if crc.finalize() != meta.crc {
            return Err(BackupError::BadZip);
        }
        Ok(written)
    }

    fn read_entry_to_vec(&mut self, name: &str, limit: u64) -> Result<Vec<u8>, BackupError> {
        let mut out = Vec::new();
        self.read_entry_to(name, &mut out, limit)?;
        Ok(out)
    }

    fn entry_names(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

}

// ---------------------------------------------------------------------------
// Manifest/data parsing + migration
// ---------------------------------------------------------------------------

fn parse_manifest(bytes: &[u8]) -> Result<Manifest, BackupError> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(BackupError::BadManifest("manifiesto demasiado grande".into()));
    }
    let mut value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|_| BackupError::BadManifest("manifest.json ilegible".into()))?;
    let schema = value
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| BackupError::BadManifest("falta la versión del esquema".into()))?;
    if schema > u64::from(BACKUP_SCHEMA_VERSION) {
        return Err(BackupError::FutureVersion(
            u32::try_from(schema).unwrap_or(u32::MAX),
        ));
    }
    if schema == 0 {
        let Some(obj) = value.as_object_mut() else {
            return Err(BackupError::BadManifest("manifiesto inválido".into()));
        };
        let counts = obj
            .entry("counts".to_string())
            .or_insert_with(|| serde_json::json!({}));
        if let Some(map) = counts.as_object_mut() {
            for key in [
                "meals",
                "measurements",
                "routines",
                "custom_products",
                "exercise_logs",
                "goals",
                "photos",
            ] {
                map.entry(key.to_string()).or_insert(serde_json::json!(0));
            }
        }
    }
    let manifest: Manifest = serde_json::from_value(value)
        .map_err(|e| BackupError::BadManifest(e.to_string()))?;
    if manifest.format != BACKUP_FORMAT {
        return Err(BackupError::BadManifest("formato desconocido".into()));
    }
    validate_date(&manifest.date, "fecha de la copia")?;
    if manifest.app_version.trim().is_empty()
        || manifest.app_version.chars().count() > 100
        || manifest.app_version.chars().any(char::is_control)
    {
        return Err(BackupError::BadManifest("versión de la app inválida".into()));
    }
    Ok(manifest)
}

fn migrate_data_value(mut value: serde_json::Value) -> Result<serde_json::Value, BackupError> {
    let Some(obj) = value.as_object_mut() else {
        return Err(BackupError::BadData("data.json no es un objeto".into()));
    };
    if !obj.contains_key("profile") {
        obj.insert("profile".into(), serde_json::Value::Null);
    }
    for key in [
        "goal_history",
        "meals",
        "measurements",
        "exercise_logs",
        "custom_products",
        "settings",
    ] {
        if !obj.contains_key(key) {
            let default = if key == "settings" {
                serde_json::Value::Object(serde_json::Map::new())
            } else {
                serde_json::Value::Array(Vec::new())
            };
            obj.insert(key.into(), default);
        }
    }
    if !obj.contains_key("routine") {
        obj.insert("routine".into(), serde_json::Value::Null);
    }
    Ok(value)
}

fn parse_data(bytes: &[u8], schema_version: u32) -> Result<BackupData, BackupError> {
    if bytes.len() as u64 > MAX_DATA_JSON_BYTES {
        return Err(BackupError::TooLarge);
    }
    let raw: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|_| BackupError::BadData("data.json ilegible".into()))?;
    if schema_version == 0 {
        let mut migrated = migrate_data_value(raw)?;
        if let Some(meals) = migrated.get_mut("meals").and_then(|v| v.as_array_mut()) {
            let mut occurrences: BTreeMap<String, u64> = BTreeMap::new();
            for meal in meals.iter_mut() {
                let Some(obj) = meal.as_object_mut() else {
                    return Err(BackupError::BadData("comida inválida".into()));
                };
                if !obj.get("id").is_some_and(|v| v.is_string()) {
                    let date = obj
                        .get("date")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let eaten = obj
                        .get("eaten_at_unix")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    let items_value = obj
                        .get("items")
                        .cloned()
                        .unwrap_or(serde_json::Value::Array(Vec::new()));
                    let fp = format!("{date}\0{eaten}\0{items_value}");
                    let count = occurrences.entry(fp).or_insert(0);
                    let id = content_meal_id(&date, eaten, &items_value.to_string(), *count);
                    *count += 1;
                    obj.insert("id".into(), serde_json::Value::String(id));
                }
                obj.entry("photo").or_insert(serde_json::Value::Null);
            }
        }
        migrated = migrate_data_value(migrated)?;
        let data: BackupData = serde_json::from_value(migrated)
            .map_err(|e| BackupError::BadData(e.to_string()))?;
        return validate_data(&data);
    }
    let data: BackupData =
        serde_json::from_value(raw).map_err(|e| BackupError::BadData(e.to_string()))?;
    validate_data(&data)
}

struct ParsedBackup {
    manifest: Manifest,
    data: BackupData,
    photo_names: Vec<String>,
}

fn parse_structure(zip: &mut ZipFileReader) -> Result<ParsedBackup, BackupError> {
    let manifest_bytes = zip.read_entry_to_vec("manifest.json", MAX_MANIFEST_BYTES)?;
    let manifest = parse_manifest(&manifest_bytes)?;
    let data_bytes = zip.read_entry_to_vec("data.json", MAX_DATA_JSON_BYTES)?;
    let data = parse_data(&data_bytes, manifest.schema_version)?;
    let expected = BackupCounts {
        meals: data.meals.len() as u64,
        measurements: data.measurements.len() as u64,
        routines: u64::from(data.routine.is_some()),
        custom_products: data.custom_products.len() as u64,
        exercise_logs: data.exercise_logs.len() as u64,
        goals: data.goal_history.len() as u64,
        photos: manifest.counts.photos,
    };
    if manifest.schema_version >= 1 && manifest.counts != expected {
        return Err(BackupError::BadManifest(
            "los conteos del manifiesto no coinciden".into(),
        ));
    }
    let mut photos = Vec::new();
    for name in zip.entry_names() {
        if name == "manifest.json" || name == "data.json" {
            continue;
        }
        if !valid_photo_entry_name(&name) {
            return Err(BackupError::BadZip);
        }
        photos.push(name);
    }
    let photo_set: HashSet<String> = photos.iter().cloned().collect();
    let mut referenced = HashSet::new();
    for meal in &data.meals {
        if let Some(photo) = &meal.photo
            && (!photo_set.contains(photo) || !referenced.insert(photo.clone()))
        {
            return Err(BackupError::BadPhoto);
        }
    }
    if referenced.len() != photo_set.len() {
        return Err(BackupError::BadPhoto);
    }
    if manifest.schema_version >= 1 && manifest.counts.photos != photos.len() as u64 {
        return Err(BackupError::BadManifest(
            "conteo de fotos no coincide".into(),
        ));
    }
    let mut manifest = manifest;
    if manifest.schema_version == 0 {
        manifest.counts = BackupCounts {
            meals: data.meals.len() as u64,
            measurements: data.measurements.len() as u64,
            routines: u64::from(data.routine.is_some()),
            custom_products: data.custom_products.len() as u64,
            exercise_logs: data.exercise_logs.len() as u64,
            goals: data.goal_history.len() as u64,
            photos: photos.len() as u64,
        };
    }
    Ok(ParsedBackup {
        manifest,
        data,
        photo_names: photos,
    })
}

fn date_range(data: &BackupData) -> (Option<String>, Option<String>) {
    let mut dates: Vec<&str> = Vec::new();
    dates.extend(data.meals.iter().map(|m| m.date.as_str()));
    dates.extend(data.measurements.iter().map(|m| m.date.as_str()));
    dates.extend(data.goal_history.iter().map(|g| g.date.as_str()));
    dates.extend(data.exercise_logs.iter().map(|l| l.date.as_str()));
    dates.sort_unstable();
    (
        dates.first().map(|s| (*s).to_string()),
        dates.last().map(|s| (*s).to_string()),
    )
}

// ---------------------------------------------------------------------------
// Encrypted container file I/O
// ---------------------------------------------------------------------------

fn open_backup_source(
    path: &Path,
    password: Option<&str>,
    temp_dir: &Path,
) -> Result<(ZipFileReader, bool, Option<TempArtifact>), BackupError> {
    let meta = std::fs::metadata(path).map_err(|_| BackupError::BadZip)?;
    if meta.len() > MAX_BACKUP_FILE_BYTES {
        return Err(BackupError::TooLarge);
    }
    let mut input = File::open(path).map_err(map_io)?;
    let mut magic = [0u8; 8];
    let read = input.read(&mut magic).map_err(map_io)?;
    let encrypted = if read >= 8 && cloud_crypto::is_backup_encrypted_magic(&magic[..read]) {
        true
    } else if read >= 2 && &magic[..2] == b"PK" {
        false
    } else {
        return Err(BackupError::BadZip);
    };
    if !encrypted {
        input.seek(SeekFrom::Start(0)).map_err(map_io)?;
        return Ok((ZipFileReader::open(input)?, false, None));
    }
    let Some(password) = password else {
        return Err(BackupError::EncryptedNeedsPassword);
    };
    let decrypted_path = unique_temp_path(temp_dir, "decrypt");
    let guard = TempArtifact::file(decrypted_path.clone());
    let mut plain = open_private_new(&decrypted_path)?;
    input.seek(SeekFrom::Start(0)).map_err(map_io)?;
    if let Err(err) = cloud_crypto::decrypt_backup_stream(password, &mut input, &mut plain) {
        return Err(err.into());
    }
    plain.flush().map_err(map_io)?;
    drop(plain);
    let meta = std::fs::metadata(&decrypted_path).map_err(map_io)?;
    if meta.len() > MAX_BACKUP_FILE_BYTES {
        return Err(BackupError::TooLarge);
    }
    let file = File::open(&decrypted_path).map_err(map_io)?;
    let reader = ZipFileReader::open(file)?;
    Ok((reader, true, Some(guard)))
}

fn extract_photo_to_raw(
    zip: &mut ZipFileReader,
    entry_name: &str,
    temp_dir: &Path,
) -> Result<(TempArtifact, &'static str), BackupError> {
    let raw_path = unique_temp_path(temp_dir, "photo");
    let mut raw = open_private_new(&raw_path)?;
    let guard = TempArtifact::file(raw_path.clone());
    zip.read_entry_to(entry_name, &mut raw, MAX_PHOTO_BYTES as u64)?;
    raw.flush().map_err(map_io)?;
    drop(raw);
    let mime = validate_photo_file(&raw_path)?;
    Ok((guard, mime))
}

fn verify_all_photos(
    zip: &mut ZipFileReader,
    parsed: &ParsedBackup,
    temp_dir: &Path,
) -> Result<(), BackupError> {
    for name in &parsed.photo_names {
        let (_guard, _mime) = extract_photo_to_raw(zip, name, temp_dir)?;
    }
    Ok(())
}

fn preview_from_source(
    zip: &mut ZipFileReader,
    encrypted: bool,
    temp_dir: &Path,
) -> Result<BackupPreview, BackupError> {
    let parsed = parse_structure(zip)?;
    verify_all_photos(zip, &parsed, temp_dir)?;
    let (first_date, last_date) = date_range(&parsed.data);
    Ok(BackupPreview {
        encrypted,
        app_version: parsed.manifest.app_version,
        date: parsed.manifest.date,
        schema_version: parsed.manifest.schema_version,
        counts: parsed.manifest.counts,
        first_date,
        last_date,
    })
}

/// Reads manifest/data and validates all photos by streaming entry-by-entry.
pub fn preview_backup_file_in(
    path: &Path,
    password: Option<&str>,
    temp_dir: &Path,
) -> Result<BackupPreview, BackupError> {
    let (mut zip, encrypted, _guard) = open_backup_source(path, password, temp_dir)?;
    preview_from_source(&mut zip, encrypted, temp_dir)
}

pub fn preview_backup_file(
    path: &Path,
    password: Option<&str>,
) -> Result<BackupPreview, BackupError> {
    preview_backup_file_in(path, password, &std::env::temp_dir())
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

pub(crate) fn export_settings(log: &MealLog) -> Result<BTreeMap<String, String>, BackupError> {
    let mut stmt = log
        .conn
        .prepare("SELECT key, value FROM settings ORDER BY key")?;
    let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (key, value) = row?;
        if SETTINGS_ALLOWLIST.contains(&key.as_str())
            && value.len() <= MAX_SETTING_VALUE_BYTES
            && !value.contains('\0')
        {
            out.insert(key, value);
        }
    }
    Ok(out)
}

pub(crate) struct ExportMealRow {
    pub(crate) local_id: i64,
    pub(crate) backup_id: String,
    pub(crate) date: String,
    pub(crate) eaten_at_unix: i64,
    pub(crate) items: Vec<FoodItem>,
}

pub(crate) fn export_meals(log: &MealLog) -> Result<Vec<ExportMealRow>, BackupError> {
    let mut items_by_meal: HashMap<i64, Vec<FoodItem>> = HashMap::new();
    {
        let mut items_stmt = log.conn.prepare(
            "SELECT meal_id, name, grams, kcal, protein_g, carbs_g, fat_g, unit
             FROM meal_items ORDER BY meal_id, position, id",
        )?;
        let item_rows = items_stmt.query_map([], |row| {
            let meal_id: i64 = row.get(0)?;
            let unit: String = row.get(7)?;
            Ok((
                meal_id,
                FoodItem {
                    name: row.get(1)?,
                    grams: row.get(2)?,
                    nutrients: Nutrients {
                        kcal: row.get(3)?,
                        protein_g: row.get(4)?,
                        carbs_g: row.get(5)?,
                        fat_g: row.get(6)?,
                    },
                    unit: PortionUnit::from_str_lossy(&unit),
                    source: None,
                },
            ))
        })?;
        for item in item_rows {
            let (meal_id, item) = item?;
            items_by_meal
                .entry(meal_id)
                .or_default()
                .push(normalize_export_item(&item));
        }
    }
    let mut meals_stmt = log.conn.prepare(
        "SELECT id, date, eaten_at_unix, COALESCE(backup_id, '') FROM meals ORDER BY date, eaten_at_unix, id",
    )?;
    let rows = meals_stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, raw_date, raw_eaten, backup_id) = row?;
        if backup_id.is_empty() || !validate_meal_id(&backup_id) {
            return Err(BackupError::BadData(
                "una comida no tiene identificador estable".into(),
            ));
        }
        let mut items = items_by_meal.remove(&id).unwrap_or_default();
        if items.len() > MAX_ITEMS_PER_MEAL {
            items.truncate(MAX_ITEMS_PER_MEAL);
        }
        let date = if crate::routine::is_valid_date(&raw_date) {
            raw_date
        } else {
            "1970-01-01".to_string()
        };
        let eaten_at_unix = raw_eaten.clamp(0, 4_102_444_800);
        out.push(ExportMealRow {
            local_id: id,
            backup_id,
            date,
            eaten_at_unix,
            items,
        });
    }
    Ok(out)
}

pub(crate) fn export_measurements(log: &MealLog) -> Result<(Vec<Measurement>, u64), BackupError> {
    let mut stmt = log.conn.prepare(
        "SELECT date, weight_kg, waist_cm, neck_cm, hip_cm FROM measurements ORDER BY date",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Measurement {
            date: row.get(0)?,
            weight_kg: row.get(1)?,
            waist_cm: row.get(2)?,
            neck_cm: row.get(3)?,
            hip_cm: row.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    let mut skipped = 0u64;
    let mut seen = HashSet::new();
    for row in rows {
        let m = row?;
        if validate_measurement_record(&m).is_err() || !seen.insert(m.date.clone()) {
            skipped += 1;
            continue;
        }
        out.push(m);
    }
    Ok((out, skipped))
}

pub(crate) fn export_goals(log: &MealLog) -> Result<(Vec<GoalEntry>, u64), BackupError> {
    let mut stmt = log
        .conn
        .prepare("SELECT date, kcal FROM goal_history ORDER BY date")?;
    let rows = stmt.query_map([], |row| {
        Ok(GoalEntry {
            date: row.get(0)?,
            kcal: row.get(1)?,
        })
    })?;
    let mut out = Vec::new();
    let mut skipped = 0u64;
    let mut seen = HashSet::new();
    for row in rows {
        let g = row?;
        if validate_goal_record(&g).is_err() || !seen.insert(g.date.clone()) {
            skipped += 1;
            continue;
        }
        out.push(g);
    }
    Ok((out, skipped))
}

pub(crate) fn export_logs(log: &MealLog) -> Result<(Vec<ExerciseLog>, u64), BackupError> {
    let mut stmt = log.conn.prepare(
        "SELECT date, day_index, exercise_name, kg, sets_mask FROM exercise_logs ORDER BY date, day_index, exercise_name",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<f64>>(3)?,
            row.get::<_, i64>(4)?,
        ))
    })?;
    let mut out = Vec::new();
    let mut skipped = 0u64;
    let mut seen = HashSet::new();
    for row in rows {
        let (date, day_index, name, kg, mask) = row?;
        let Ok(day_index) = u8::try_from(day_index) else {
            skipped += 1;
            continue;
        };
        let Ok(mask) = u16::try_from(mask) else {
            skipped += 1;
            continue;
        };
        let Ok(normalized) = validate_exercise_log(&date, day_index, &name, kg, mask) else {
            skipped += 1;
            continue;
        };
        if !seen.insert((date.clone(), day_index, normalized.clone())) {
            skipped += 1;
            continue;
        }
        out.push(ExerciseLog {
            date,
            day_index,
            exercise_name: normalized,
            kg,
            sets_mask: mask,
        });
    }
    Ok((out, skipped))
}

pub(crate) fn export_custom_products(
    log: &MealLog,
) -> Result<(Vec<BackupCustomProduct>, u64), BackupError> {
    let mut stmt = log
        .conn
        .prepare("SELECT product_json, updated_at, unit FROM custom_products ORDER BY barcode")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    let mut skipped = 0u64;
    let mut seen = HashSet::new();
    for row in rows {
        let (json, updated_at, unit) = row?;
        let Ok(mut product) = serde_json::from_str::<Product>(&json) else {
            skipped += 1;
            continue;
        };
        product.unit = PortionUnit::from_str_lossy(&unit);
        let cp = BackupCustomProduct {
            product,
            updated_at,
        };
        if validate_custom_product_record(&cp).is_err()
            || !seen.insert(cp.product.barcode.clone())
        {
            skipped += 1;
            continue;
        }
        out.push(cp);
    }
    Ok((out, skipped))
}

struct ExportPhotoPlan {
    entry_name: String,
    local_id: i64,
}

fn read_valid_photo_for_export(path: &Path) -> Option<(Vec<u8>, &'static str)> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() == 0 || meta.len() > MAX_PHOTO_DATA_URL_BYTES as u64 {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    let (bytes, _mime, ext) = data_url_bytes(raw.trim())?;
    let _ = validate_photo_bytes(&bytes).ok()?;
    Some((bytes, ext))
}

/// Summary used by the export screen (counts, photo count/size, date span).
pub fn summarize_log(log: &MealLog, photos_dir: &Path) -> Result<BackupStats, BackupError> {
    log.ensure_backup_ids()?;
    let meals = export_meals(log)?;
    let (measurements, _) = export_measurements(log)?;
    let (goals, _) = export_goals(log)?;
    let (logs, _) = export_logs(log)?;
    let (custom, _) = export_custom_products(log)?;
    let profile = log
        .get_setting("profile")
        .map_err(BackupError::from)?
        .and_then(|json| serde_json::from_str::<Profile>(&json).ok())
        .filter(|p| p.validate().is_ok());
    let routine = log
        .get_setting("routine")
        .map_err(BackupError::from)?
        .and_then(|json| serde_json::from_str::<RoutineRecord>(&json).ok())
        .filter(|r| r.validate().is_ok());
    let data = BackupData {
        profile,
        goal_history: goals,
        meals: meals
            .iter()
            .map(|m| BackupMeal {
                id: m.backup_id.clone(),
                date: m.date.clone(),
                eaten_at_unix: m.eaten_at_unix,
                items: m.items.clone(),
                photo: None,
            })
            .collect(),
        measurements,
        routine,
        exercise_logs: logs,
        custom_products: custom,
        settings: export_settings(log)?,
    };
    let (first_date, last_date) = date_range(&data);
    let mut photos = 0u64;
    let mut photo_bytes = 0u64;
    for meal in &meals {
        let path = photos_dir.join(format!("{}.dataurl", meal.local_id));
        if let Some((bytes, _)) = read_valid_photo_for_export(&path) {
            photos += 1;
            photo_bytes += bytes.len() as u64;
        }
    }
    Ok(BackupStats {
        meals: data.meals.len() as u64,
        measurements: data.measurements.len() as u64,
        routines: u64::from(data.routine.is_some()),
        custom_products: data.custom_products.len() as u64,
        exercise_logs: data.exercise_logs.len() as u64,
        goals: data.goal_history.len() as u64,
        photos,
        photo_bytes,
        first_date,
        last_date,
    })
}

fn write_zip_export(
    log: &MealLog,
    photos_dir: &Path,
    zip_path: &Path,
    app_version: &str,
    date: &str,
    include_photos: bool,
) -> Result<(u64, u64), BackupError> {
    let meals = export_meals(log)?;
    let (measurements, mut skipped_rows) = export_measurements(log)?;
    let (goal_history, goals_skipped) = export_goals(log)?;
    skipped_rows += goals_skipped;
    let (exercise_logs, logs_skipped) = export_logs(log)?;
    skipped_rows += logs_skipped;
    let (custom_products, custom_skipped) = export_custom_products(log)?;
    skipped_rows += custom_skipped;
    let profile = match log.get_setting("profile").map_err(BackupError::from)? {
        None => None,
        Some(json) => match serde_json::from_str::<Profile>(&json) {
            Ok(p) if p.validate().is_ok() => Some(p),
            _ => {
                skipped_rows += 1;
                None
            }
        },
    };
    let routine = match log.get_setting("routine").map_err(BackupError::from)? {
        None => None,
        Some(json) => match serde_json::from_str::<RoutineRecord>(&json) {
            Ok(r) if r.validate().is_ok() => Some(r),
            _ => {
                skipped_rows += 1;
                None
            }
        },
    };
    let settings = export_settings(log)?;

    let mut plan: Vec<ExportPhotoPlan> = Vec::new();
    let mut skipped_photos = 0u64;
    if include_photos {
        for meal in &meals {
            let path = photos_dir.join(format!("{}.dataurl", meal.local_id));
            if !path.exists() {
                continue;
            }
            if let Some((_bytes, ext)) = read_valid_photo_for_export(&path) {
                plan.push(ExportPhotoPlan {
                    entry_name: format!("fotos/{}.{}", meal.backup_id, ext),
                    local_id: meal.local_id,
                });
            } else {
                skipped_photos += 1;
            }
        }
    }
    if 2 + plan.len() > MAX_BACKUP_ENTRIES {
        return Err(BackupError::ExportLimit);
    }

    let mut zip = ZipFileWriter::create(zip_path)?;
    let mut included_photos: BTreeMap<i64, String> = BTreeMap::new();
    for item in &plan {
        let path = photos_dir.join(format!("{}.dataurl", item.local_id));
        let Some((bytes, _ext)) = read_valid_photo_for_export(&path) else {
            skipped_photos += 1;
            continue;
        };
        let mut entry = zip.begin_entry(&item.entry_name)?;
        entry.write_chunk(&bytes)?;
        entry.finish()?;
        included_photos.insert(item.local_id, item.entry_name.clone());
    }
    let mut backup_meals = Vec::with_capacity(meals.len());
    for meal in &meals {
        let photo = included_photos.get(&meal.local_id).cloned();
        backup_meals.push(BackupMeal {
            id: meal.backup_id.clone(),
            date: meal.date.clone(),
            eaten_at_unix: meal.eaten_at_unix,
            items: meal.items.clone(),
            photo,
        });
    }
    let data = BackupData {
        profile,
        goal_history,
        meals: backup_meals,
        measurements,
        routine,
        exercise_logs,
        custom_products,
        settings,
    };
    let manifest = Manifest {
        format: BACKUP_FORMAT.to_string(),
        schema_version: BACKUP_SCHEMA_VERSION,
        app_version: app_version.to_string(),
        date: date.to_string(),
        counts: BackupCounts {
            meals: data.meals.len() as u64,
            measurements: data.measurements.len() as u64,
            routines: u64::from(data.routine.is_some()),
            custom_products: data.custom_products.len() as u64,
            exercise_logs: data.exercise_logs.len() as u64,
            goals: data.goal_history.len() as u64,
            photos: included_photos.len() as u64,
        },
    };
    let manifest_json =
        serde_json::to_vec(&manifest).map_err(|e| BackupError::BadData(e.to_string()))?;
    let data_json = serde_json::to_vec(&data).map_err(|e| BackupError::BadData(e.to_string()))?;
    if data_json.len() as u64 > MAX_DATA_JSON_BYTES {
        return Err(BackupError::ExportLimit);
    }
    let mut entry = zip.begin_entry("data.json")?;
    entry.write_chunk(&data_json)?;
    entry.finish()?;
    let mut entry = zip.begin_entry("manifest.json")?;
    entry.write_chunk(&manifest_json)?;
    entry.finish()?;
    let (_entries, _file_bytes) = zip.finish()?;
    Ok((skipped_photos, skipped_rows))
}

/// Streams the ZIP straight to `output_path` (or through the streaming
/// password container), one photo at a time. Partial files are removed on error.
pub fn export_backup_to_file(
    log: &MealLog,
    photos_dir: &Path,
    output_path: &Path,
    app_version: &str,
    date: &str,
    include_photos: bool,
    password: Option<&str>,
) -> Result<ExportResult, BackupError> {
    validate_date(date, "fecha de la copia")?;
    let app_version = app_version.trim();
    if app_version.is_empty()
        || app_version.chars().count() > 100
        || app_version.chars().any(char::is_control)
    {
        return Err(BackupError::BadData("versión de la app inválida".into()));
    }
    if let Some(pwd) = password
        && pwd.chars().count() < BACKUP_PASSWORD_MIN_CHARS
    {
        return Err(BackupError::PasswordTooShort);
    }
    log.ensure_backup_ids()?;
    let tmp_plain = if password.is_some() {
        let sibling = output_path.with_file_name(format!(
            ".soma-plain-{}-{}.tmp",
            std::process::id(),
            random_token()?
        ));
        Some(TempArtifact::file(sibling))
    } else {
        None
    };
    let zip_path = tmp_plain
        .as_ref()
        .map(|g| g.path().to_path_buf())
        .unwrap_or_else(|| output_path.to_path_buf());
    let mut output_guard = TempArtifact::file(output_path.to_path_buf());
    (|| -> Result<ExportResult, BackupError> {
        let (skipped_photos, skipped_rows) =
            write_zip_export(log, photos_dir, &zip_path, app_version, date, include_photos)?;
        let mut encrypted = false;
        if let Some(pwd) = password {
            let mut plain = File::open(&zip_path).map_err(map_io)?;
            let mut out = open_output(output_path)?;
            cloud_crypto::encrypt_backup_stream(pwd, &mut plain, &mut out)?;
            out.flush().map_err(map_io)?;
            let size = out.metadata().map_err(map_io)?.len();
            if size > MAX_BACKUP_FILE_BYTES {
                return Err(BackupError::ExportLimit);
            }
            encrypted = true;
        }
        let file_bytes = std::fs::metadata(output_path).map_err(map_io)?.len();
        if file_bytes > MAX_BACKUP_FILE_BYTES {
            return Err(BackupError::ExportLimit);
        }
        let entries = count_zip_entries(&zip_path)?;
        output_guard.disarm();
        Ok(ExportResult {
            skipped_photos,
            skipped_rows,
            encrypted,
            entries,
            file_bytes,
        })
    })()
}

fn count_zip_entries(path: &Path) -> Result<u64, BackupError> {
    let file = File::open(path).map_err(map_io)?;
    let reader = ZipFileReader::open(file)?;
    Ok(reader.entries.len() as u64)
}

// ---------------------------------------------------------------------------
// Import + crash-safe photo handling
// ---------------------------------------------------------------------------

fn set_setting_if_missing(
    tx: &rusqlite::Transaction<'_>,
    key: &str,
    value: &str,
) -> Result<bool, BackupError> {
    let changed = tx.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(changed > 0)
}

fn insert_meal_items(
    tx: &rusqlite::Transaction<'_>,
    meal_id: i64,
    items: &[FoodItem],
) -> Result<(), BackupError> {
    for (position, item) in items.iter().enumerate() {
        tx.execute(
            "INSERT INTO meal_items
             (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g, unit)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                meal_id,
                position as i64,
                item.name.trim(),
                item.grams,
                item.nutrients.kcal,
                item.nutrients.protein_g,
                item.nutrients.carbs_g,
                item.nutrients.fat_g,
                item.unit.as_str(),
            ],
        )?;
    }
    Ok(())
}

fn insert_meal_rows(
    tx: &rusqlite::Transaction<'_>,
    meal: &BackupMeal,
    skip_if_exists: bool,
) -> Result<Option<i64>, BackupError> {
    if skip_if_exists {
        let existing: Option<i64> = tx
            .query_row(
                "SELECT id FROM meals WHERE backup_id = ?1",
                params![meal.id],
                |row| row.get(0),
            )
            .optional()?;
        if existing.is_some() {
            return Ok(None);
        }
    }
    tx.execute(
        "INSERT INTO meals (date, eaten_at_unix, backup_id) VALUES (?1, ?2, ?3)",
        params![meal.date, meal.eaten_at_unix, meal.id],
    )?;
    let id = tx.last_insert_rowid();
    insert_meal_items(tx, id, &meal.items)?;
    Ok(Some(id))
}

pub(crate) fn write_meal_record(
    tx: &rusqlite::Transaction<'_>,
    existing_id: Option<i64>,
    meal: &BackupMeal,
) -> Result<i64, BackupError> {
    if let Some(id) = existing_id {
        tx.execute(
            "UPDATE meals SET date = ?1, eaten_at_unix = ?2, backup_id = ?3 WHERE id = ?4",
            params![meal.date, meal.eaten_at_unix, meal.id, id],
        )?;
        tx.execute("DELETE FROM meal_items WHERE meal_id = ?1", params![id])?;
        insert_meal_items(tx, id, &meal.items)?;
        Ok(id)
    } else {
        insert_meal_rows(tx, meal, false)?
            .ok_or_else(|| BackupError::Store("no se insertó la comida".into()))
    }
}

pub(crate) fn delete_meal_record_by_backup_id(
    tx: &rusqlite::Transaction<'_>,
    backup_id: &str,
) -> Result<Option<i64>, BackupError> {
    let existing: Option<i64> = tx
        .query_row(
            "SELECT id FROM meals WHERE backup_id = ?1",
            params![backup_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        tx.execute("DELETE FROM meal_items WHERE meal_id = ?1", params![id])?;
        tx.execute("DELETE FROM meals WHERE id = ?1", params![id])?;
    }
    Ok(existing)
}

pub(crate) fn write_measurement_record(
    tx: &rusqlite::Transaction<'_>,
    m: &Measurement,
) -> Result<(), BackupError> {
    tx.execute(
        "INSERT INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(date) DO UPDATE SET
            weight_kg = excluded.weight_kg,
            waist_cm = excluded.waist_cm,
            neck_cm = excluded.neck_cm,
            hip_cm = excluded.hip_cm",
        params![
            m.date,
            m.weight_kg,
            m.waist_cm,
            m.neck_cm,
            m.hip_cm
        ],
    )?;
    Ok(())
}

pub(crate) fn write_goal_record(
    tx: &rusqlite::Transaction<'_>,
    g: &GoalEntry,
) -> Result<(), BackupError> {
    tx.execute(
        "INSERT INTO goal_history (date, kcal) VALUES (?1, ?2)
         ON CONFLICT(date) DO UPDATE SET kcal = excluded.kcal",
        params![g.date, g.kcal],
    )?;
    Ok(())
}

pub(crate) fn write_exercise_log_record(
    tx: &rusqlite::Transaction<'_>,
    l: &ExerciseLog,
    normalized_name: &str,
) -> Result<(), BackupError> {
    tx.execute(
        "INSERT INTO exercise_logs (date, day_index, exercise_name, kg, sets_mask)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(date, day_index, exercise_name) DO UPDATE SET
            kg = excluded.kg,
            sets_mask = excluded.sets_mask",
        params![
            l.date,
            i64::from(l.day_index),
            normalized_name,
            l.kg,
            i64::from(l.sets_mask)
        ],
    )?;
    Ok(())
}

pub(crate) fn write_custom_product_record(
    tx: &rusqlite::Transaction<'_>,
    cp: &BackupCustomProduct,
) -> Result<(), BackupError> {
    let json = serde_json::to_string(&cp.product)
        .map_err(|e| BackupError::BadData(e.to_string()))?;
    tx.execute(
        "INSERT INTO custom_products (barcode, product_json, updated_at, unit)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(barcode) DO UPDATE SET
            product_json = excluded.product_json,
            updated_at = excluded.updated_at,
            unit = excluded.unit",
        params![
            cp.product.barcode,
            json,
            cp.updated_at,
            cp.product.unit.as_str()
        ],
    )?;
    Ok(())
}

pub(crate) fn write_setting_record(
    tx: &rusqlite::Transaction<'_>,
    key: &str,
    value: &str,
) -> Result<(), BackupError> {
    tx.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub(crate) fn write_profile_record(
    tx: &rusqlite::Transaction<'_>,
    profile: &Profile,
) -> Result<(), BackupError> {
    let json = serde_json::to_string(profile)
        .map_err(|e| BackupError::BadData(e.to_string()))?;
    write_setting_record(tx, "profile", &json)
}

pub(crate) fn write_routine_record(
    tx: &rusqlite::Transaction<'_>,
    record: &RoutineRecord,
) -> Result<(), BackupError> {
    let json = serde_json::to_string(&record.normalized())
        .map_err(|e| BackupError::BadData(e.to_string()))?;
    write_setting_record(tx, "routine", &json)
}

pub(crate) fn delete_measurement_record(
    tx: &rusqlite::Transaction<'_>,
    date: &str,
) -> Result<(), BackupError> {
    tx.execute("DELETE FROM measurements WHERE date = ?1", params![date])?;
    Ok(())
}

pub(crate) fn delete_goal_record(
    tx: &rusqlite::Transaction<'_>,
    date: &str,
) -> Result<(), BackupError> {
    tx.execute("DELETE FROM goal_history WHERE date = ?1", params![date])?;
    Ok(())
}

pub(crate) fn delete_exercise_log_record(
    tx: &rusqlite::Transaction<'_>,
    date: &str,
    day_index: u8,
    exercise_name: &str,
) -> Result<(), BackupError> {
    tx.execute(
        "DELETE FROM exercise_logs WHERE date = ?1 AND day_index = ?2 AND exercise_name = ?3",
        params![date, i64::from(day_index), exercise_name],
    )?;
    Ok(())
}

pub(crate) fn delete_custom_product_record(
    tx: &rusqlite::Transaction<'_>,
    barcode: &str,
) -> Result<(), BackupError> {
    tx.execute(
        "DELETE FROM custom_products WHERE barcode = ?1",
        params![barcode],
    )?;
    Ok(())
}

pub(crate) fn delete_setting_record(
    tx: &rusqlite::Transaction<'_>,
    key: &str,
) -> Result<(), BackupError> {
    tx.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
    Ok(())
}

fn stage_photo_from_zip(
    zip: &mut ZipFileReader,
    photo_entry: &str,
    dest: &Path,
    temp_dir: &Path,
) -> Result<(), BackupError> {
    let (raw_guard, mime) = extract_photo_to_raw(zip, photo_entry, temp_dir)?;
    write_data_url_file(mime, raw_guard.path(), dest)?;
    Ok(())
}

fn remove_path_any(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return true;
    };
    if meta.is_dir() {
        std::fs::remove_dir_all(path).is_ok()
    } else {
        std::fs::remove_file(path).is_ok()
    }
}

fn retire_old_photos_dir(old_dir: &Path, token: &str) -> Result<(), BackupError> {
    let trash = old_dir.with_file_name(format!(".photos-trash-{token}"));
    if trash.exists() {
        let _ = remove_path_any(&trash);
    }
    std::fs::rename(old_dir, &trash).map_err(|_| BackupError::StalePhotoDirs)?;
    let _ = remove_path_any(&trash);
    Ok(())
}

fn has_old_photo_dirs(photos_dir: &Path) -> Result<bool, BackupError> {
    let parent = photos_dir.parent().unwrap_or_else(|| Path::new("."));
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(map_io(err)),
    };
    for entry in entries {
        let entry = entry.map_err(map_io)?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(".photos-old-") {
            return Ok(true);
        }
    }
    Ok(false)
}

fn cleanup_orphan_photos(log: &MealLog, photos_dir: &Path) {
    let Ok(meal_count) = log
        .conn
        .query_row("SELECT COUNT(*) FROM meals", [], |row| row.get::<_, i64>(0))
    else {
        return;
    };
    if meal_count <= 0 {
        return;
    }
    let seq: Option<i64> = log
        .conn
        .query_row(
            "SELECT seq FROM sqlite_sequence WHERE name = 'meals'",
            [],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let Some(seq) = seq else {
        return;
    };
    if seq < 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(photos_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(stem) = name.strip_suffix(".dataurl") else {
            continue;
        };
        let Ok(id) = stem.parse::<i64>() else {
            continue;
        };
        if id > seq {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub fn recover_photos(log: &MealLog, photos_dir: &Path) -> Result<(), BackupError> {
    let Some(parent) = photos_dir.parent() else {
        return Ok(());
    };
    let token = log
        .get_setting(PHOTO_SWAP_TOKEN_SETTING)
        .map_err(BackupError::from)?
        .filter(|value| !value.is_empty());
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            cleanup_orphan_photos(log, photos_dir);
            return Ok(());
        }
        Err(err) => return Err(map_io(err)),
    };
    let mut old_dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(map_io)?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(".photos-stage-") || name.starts_with(".photos-trash-") {
            let _ = remove_path_any(&entry.path());
        } else if name.starts_with(".photos-old-") && entry.path().is_dir() {
            old_dirs.push((name, entry.path()));
        }
    }
    old_dirs.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in old_dirs {
        let old_token = name.trim_start_matches(".photos-old-");
        if token.as_deref() == Some(old_token) {
            // Commit happened: atomically move out of the "old" namespace
            // before deleting so a later replace can never restore it.
            retire_old_photos_dir(&path, old_token)?;
        } else {
            if photos_dir.exists() {
                let _ = remove_path_any(photos_dir);
            }
            std::fs::rename(&path, photos_dir).map_err(|_| BackupError::StalePhotoDirs)?;
        }
    }
    cleanup_orphan_photos(log, photos_dir);
    Ok(())
}

pub fn prune_safety_copies(
    backups_dir: &Path,
    keep: usize,
    protect: Option<&str>,
) -> Result<u64, BackupError> {
    let entries = match std::fs::read_dir(backups_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(map_io(err)),
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(map_io)?;
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("soma-seguridad-") && name.ends_with(".soma") {
            names.push(name);
        }
    }
    names.sort();
    names.reverse();
    let mut removed = 0u64;
    for (index, name) in names.iter().enumerate() {
        if index < keep || protect == Some(name.as_str()) {
            continue;
        }
        if std::fs::remove_file(backups_dir.join(name)).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn safety_copy_path(backups_dir: &Path, now_unix: i64) -> PathBuf {
    backups_dir.join(format!("soma-seguridad-{now_unix}.soma"))
}

pub fn import_backup_file_in(
    log: &mut MealLog,
    photos_dir: &Path,
    path: &Path,
    password: Option<&str>,
    mode: ImportMode,
    temp_dir: &Path,
) -> Result<ImportOutcome, BackupError> {
    log.ensure_backup_ids()?;
    recover_photos(log, photos_dir)?;
    let replace = mode == ImportMode::Replace;
    if replace && has_old_photo_dirs(photos_dir)? {
        return Err(BackupError::StalePhotoDirs);
    }
    let (mut zip, _encrypted, _zip_guard) = open_backup_source(path, password, temp_dir)?;
    let parsed = parse_structure(&mut zip)?;
    let backup = &parsed.data;

    let mut outcome = ImportOutcome {
        mode_replace: replace,
        added_meals: 0,
        skipped_meals: 0,
        added_measurements: 0,
        added_exercise_logs: 0,
        added_custom_products: 0,
        added_goals: 0,
        photos_written: 0,
        rows_skipped_bad_photo: 0,
    };

    let parent = photos_dir.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(map_io)?;

    if replace {
        let tx = log
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let stage_path = unique_temp_path(parent, ".photos-stage");
        let mut stage_guard = TempArtifact::dir(stage_path.clone());
        let result = (|| -> Result<(), BackupError> {
            std::fs::create_dir_all(&stage_path).map_err(map_io)?;
            tx.execute("DELETE FROM meal_items", [])?;
            tx.execute("DELETE FROM meals", [])?;
            tx.execute("DELETE FROM measurements", [])?;
            tx.execute("DELETE FROM exercise_logs", [])?;
            tx.execute("DELETE FROM custom_products", [])?;
            tx.execute("DELETE FROM goal_history", [])?;
            for key in STRUCTURED_SETTING_KEYS
                .iter()
                .chain(SETTINGS_ALLOWLIST.iter())
            {
                tx.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
            }
            if let Some(profile) = &backup.profile {
                let json = serde_json::to_string(profile)
                    .map_err(|e| BackupError::BadData(e.to_string()))?;
                set_setting_if_missing(&tx, "profile", &json)?;
            }
            if let Some(routine) = &backup.routine {
                let json = serde_json::to_string(routine)
                    .map_err(|e| BackupError::BadData(e.to_string()))?;
                set_setting_if_missing(&tx, "routine", &json)?;
            }
            for (key, value) in &backup.settings {
                if SETTINGS_ALLOWLIST.contains(&key.as_str()) {
                    set_setting_if_missing(&tx, key, value)?;
                }
            }
            for goal in &backup.goal_history {
                let changed = tx.execute(
                    "INSERT OR IGNORE INTO goal_history (date, kcal) VALUES (?1, ?2)",
                    params![goal.date, goal.kcal],
                )?;
                if changed > 0 {
                    outcome.added_goals += 1;
                }
            }
            for m in &backup.measurements {
                let changed = tx.execute(
                    "INSERT OR IGNORE INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![m.date, m.weight_kg, m.waist_cm, m.neck_cm, m.hip_cm],
                )?;
                if changed > 0 {
                    outcome.added_measurements += 1;
                }
            }
            for log_entry in &backup.exercise_logs {
                let normalized = validate_exercise_log(
                    &log_entry.date,
                    log_entry.day_index,
                    &log_entry.exercise_name,
                    log_entry.kg,
                    log_entry.sets_mask,
                )
                .map_err(|e| BackupError::BadData(e.to_string()))?;
                let changed = tx.execute(
                    "INSERT OR IGNORE INTO exercise_logs (date, day_index, exercise_name, kg, sets_mask)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        log_entry.date,
                        i64::from(log_entry.day_index),
                        normalized,
                        log_entry.kg,
                        i64::from(log_entry.sets_mask)
                    ],
                )?;
                if changed > 0 {
                    outcome.added_exercise_logs += 1;
                }
            }
            for cp in &backup.custom_products {
                let json = serde_json::to_string(&cp.product)
                    .map_err(|e| BackupError::BadData(e.to_string()))?;
                let changed = tx.execute(
                    "INSERT OR IGNORE INTO custom_products (barcode, product_json, updated_at, unit)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        cp.product.barcode,
                        json,
                        cp.updated_at,
                        cp.product.unit.as_str()
                    ],
                )?;
                if changed > 0 {
                    outcome.added_custom_products += 1;
                }
            }
            let mut photo_jobs: Vec<(i64, String)> = Vec::new();
            for meal in &backup.meals {
                let local_id = insert_meal_rows(&tx, meal, false)?
                    .ok_or(BackupError::Store("no se insertó la comida".into()))?;
                outcome.added_meals += 1;
                if let Some(photo_name) = &meal.photo {
                    photo_jobs.push((local_id, photo_name.clone()));
                }
            }
            for (local_id, photo_name) in &photo_jobs {
                let dest = stage_path.join(format!("{local_id}.dataurl"));
                stage_photo_from_zip(&mut zip, photo_name, &dest, temp_dir)?;
            }
            let token = random_token()?;
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![PHOTO_SWAP_TOKEN_SETTING, token],
            )?;
            let old_dir = photos_dir.with_file_name(format!(".photos-old-{token}"));
            if old_dir.exists() {
                let _ = std::fs::remove_dir_all(&old_dir);
            }
            let had_old = photos_dir.exists();
            if had_old {
                std::fs::rename(photos_dir, &old_dir).map_err(map_io)?;
            }
            if let Err(err) = std::fs::rename(&stage_path, photos_dir) {
                if had_old {
                    let _ = std::fs::rename(&old_dir, photos_dir);
                }
                return Err(map_io(err));
            }
            stage_guard.disarm();
            match tx.commit() {
                Ok(()) => {
                    if had_old {
                        let _ = retire_old_photos_dir(&old_dir, &token);
                    }
                    outcome.photos_written = photo_jobs.len() as u64;
                    Ok(())
                }
                Err(err) => {
                    let _ = std::fs::remove_dir_all(photos_dir);
                    if had_old {
                        let _ = std::fs::rename(&old_dir, photos_dir);
                    }
                    Err(BackupError::Store(err.to_string()))
                }
            }
        })();
        result?;
        return Ok(outcome);
    }

    // Merge: add only the missing meals and their new photo files.
    std::fs::create_dir_all(photos_dir).map_err(map_io)?;
    let tx = log
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut created_photos: Vec<PathBuf> = Vec::new();
    let result = (|| -> Result<(), BackupError> {
        if let Some(profile) = &backup.profile {
            let json = serde_json::to_string(profile)
                .map_err(|e| BackupError::BadData(e.to_string()))?;
            set_setting_if_missing(&tx, "profile", &json)?;
        }
        if let Some(routine) = &backup.routine {
            let json = serde_json::to_string(routine)
                .map_err(|e| BackupError::BadData(e.to_string()))?;
            set_setting_if_missing(&tx, "routine", &json)?;
        }
        for (key, value) in &backup.settings {
            if SETTINGS_ALLOWLIST.contains(&key.as_str()) {
                set_setting_if_missing(&tx, key, value)?;
            }
        }
        for goal in &backup.goal_history {
            let changed = tx.execute(
                "INSERT OR IGNORE INTO goal_history (date, kcal) VALUES (?1, ?2)",
                params![goal.date, goal.kcal],
            )?;
            if changed > 0 {
                outcome.added_goals += 1;
            }
        }
        for m in &backup.measurements {
            let changed = tx.execute(
                "INSERT OR IGNORE INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![m.date, m.weight_kg, m.waist_cm, m.neck_cm, m.hip_cm],
            )?;
            if changed > 0 {
                outcome.added_measurements += 1;
            }
        }
        for log_entry in &backup.exercise_logs {
            let normalized = validate_exercise_log(
                &log_entry.date,
                log_entry.day_index,
                &log_entry.exercise_name,
                log_entry.kg,
                log_entry.sets_mask,
            )
            .map_err(|e| BackupError::BadData(e.to_string()))?;
            let changed = tx.execute(
                "INSERT OR IGNORE INTO exercise_logs (date, day_index, exercise_name, kg, sets_mask)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    log_entry.date,
                    i64::from(log_entry.day_index),
                    normalized,
                    log_entry.kg,
                    i64::from(log_entry.sets_mask)
                ],
            )?;
            if changed > 0 {
                outcome.added_exercise_logs += 1;
            }
        }
        for cp in &backup.custom_products {
            let json = serde_json::to_string(&cp.product)
                .map_err(|e| BackupError::BadData(e.to_string()))?;
            let changed = tx.execute(
                "INSERT OR IGNORE INTO custom_products (barcode, product_json, updated_at, unit)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    cp.product.barcode,
                    json,
                    cp.updated_at,
                    cp.product.unit.as_str()
                ],
            )?;
            if changed > 0 {
                outcome.added_custom_products += 1;
            }
        }
        let mut photo_jobs: Vec<(i64, String)> = Vec::new();
        for meal in &backup.meals {
            match insert_meal_rows(&tx, meal, true)? {
                Some(local_id) => {
                    outcome.added_meals += 1;
                    if let Some(photo_name) = &meal.photo {
                        photo_jobs.push((local_id, photo_name.clone()));
                    }
                }
                None => outcome.skipped_meals += 1,
            }
        }
        for (local_id, photo_name) in &photo_jobs {
            let dest = photos_dir.join(format!("{local_id}.dataurl"));
            if let Err(err) = stage_photo_from_zip(&mut zip, photo_name, &dest, temp_dir) {
                let _ = std::fs::remove_file(&dest);
                return Err(err);
            }
            created_photos.push(dest);
        }
        match tx.commit() {
            Ok(()) => {
                outcome.photos_written = created_photos.len() as u64;
                Ok(())
            }
            Err(err) => {
                for path in &created_photos {
                    let _ = std::fs::remove_file(path);
                }
                Err(BackupError::Store(err.to_string()))
            }
        }
    })();
    if let Err(err) = result {
        for path in &created_photos {
            let _ = std::fs::remove_file(path);
        }
        return Err(err);
    }
    Ok(outcome)
}

pub fn import_backup_file(
    log: &mut MealLog,
    photos_dir: &Path,
    path: &Path,
    password: Option<&str>,
    mode: ImportMode,
) -> Result<ImportOutcome, BackupError> {
    import_backup_file_in(
        log,
        photos_dir,
        path,
        password,
        mode,
        &std::env::temp_dir(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Meal;
    use crate::plan::{ActivityLevel, Goal, Profile, Sex};

    fn valid_profile() -> Profile {
        Profile {
            sex: Sex::Female,
            birth_date: "1990-05-10".into(),
            height_cm: 165.0,
            activity_level: ActivityLevel::Light,
            goal: Goal::Lose,
            pace_kg_per_week: 0.5,
            target_weight_kg: Some(60.0),
        }
    }

    fn food(name: &str, grams: f64, kcal: f64) -> FoodItem {
        FoodItem {
            name: name.into(),
            grams,
            nutrients: Nutrients {
                kcal,
                protein_g: 10.0,
                carbs_g: 20.0,
                fat_g: 5.0,
            },
            unit: PortionUnit::G,
            source: None,
        }
    }

    fn sample_meal(date: &str, eaten: i64, name: &str, kcal: f64) -> Meal {
        Meal {
            id: None,
            date: date.into(),
            eaten_at_unix: eaten,
            items: vec![food(name, 100.0, kcal)],
        }
    }

    const PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, b'I', b'D', b'A', b'T', 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];

    fn png_data_url() -> String {
        format!("data:image/png;base64,{}", STANDARD.encode(PNG))
    }

    fn noisy_png(seed: u32) -> Vec<u8> {
        let mut img = image::RgbaImage::new(550, 550);
        let mut state = seed;
        for pixel in img.pixels_mut() {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            *pixel = image::Rgba([
                (state >> 24) as u8,
                (state >> 16) as u8,
                (state >> 8) as u8,
                255,
            ]);
        }
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "soma-backup2-{tag}-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    struct TestDir(PathBuf);
    impl TestDir {
        fn new(tag: &str) -> Self {
            Self(temp_dir(tag))
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn seed_full_log(log: &mut MealLog, photos_dir: &Path) -> i64 {
        log.save_profile(&valid_profile()).unwrap();
        log.record_goal("2026-12-18", 1900.0).unwrap();
        log.set_setting("goal_kcal", "1900").unwrap();
        log.set_setting("adaptive", "true").unwrap();
        log.set_setting("web_research", "false").unwrap();
        log.set_setting("provider", "openai").unwrap();
        log.set_setting("model", "gemini-x").unwrap();
        log.set_setting("stt.model", "moonshine-base-es-q").unwrap();
        log.set_setting("api_key", "planted-gemini-key-1").unwrap();
        log.set_setting("api_key_openai", "planted-openai-key-2").unwrap();
        log.set_setting("api_key_anthropic", "planted-anthropic-key-3").unwrap();
        log.set_setting("tutorial", "planted-tutorial-step").unwrap();
        log.set_setting("local.unknown_setting", "planted-local-value-4")
            .unwrap();
        log.set_setting("local.unknown_flag", "true").unwrap();
        log.set_setting("future.unknown", "planted-unknown-value")
            .unwrap();
        let m = sample_meal("2026-12-18", 1_700_000_000, "Arroz", 195.0);
        let id1 = log.add_meal(&m).unwrap();
        log.upsert_measurement(&Measurement {
            date: "2026-12-18".into(),
            weight_kg: 70.0,
            waist_cm: Some(80.0),
            neck_cm: Some(32.0),
            hip_cm: Some(98.0),
        })
        .unwrap();
        log.save_exercise_log("2026-12-18", 0, "Press de banca", Some(50.0), 0b11)
            .unwrap();
        let product = Product {
            barcode: "4006381333931".into(),
            name: "Producto propio".into(),
            brand: None,
            per_100g: Some(Nutrients {
                kcal: 250.0,
                protein_g: 5.0,
                carbs_g: 40.0,
                fat_g: 8.0,
            }),
            serving_g: Some(30.0),
            package_g: None,
            image_url: None,
            unit: PortionUnit::G,
        };
        log.save_custom_product(&product).unwrap();
        std::fs::write(photos_dir.join(format!("{id1}.dataurl")), png_data_url()).unwrap();
        id1
    }

    fn export_file(
        log: &MealLog,
        photos: &Path,
        dir: &Path,
        name: &str,
        include_photos: bool,
        password: Option<&str>,
    ) -> (PathBuf, ExportResult) {
        let out = dir.join(name);
        let result = export_backup_to_file(
            log,
            photos,
            &out,
            "0.4.10",
            "2026-12-21",
            include_photos,
            password,
        )
        .unwrap();
        (out, result)
    }

    fn read_entry(path: &Path, name: &str) -> Vec<u8> {
        let mut zip = ZipFileReader::open(File::open(path).unwrap()).unwrap();
        zip.read_entry_to_vec(name, MAX_ENTRY_UNCOMPRESSED_BYTES)
            .unwrap()
    }

    fn read_data(path: &Path) -> BackupData {
        serde_json::from_slice(&read_entry(path, "data.json")).unwrap()
    }

    fn raw_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        let mut metas = Vec::new();
        for (name, data) in entries {
            let crc = crc32fast::hash(data);
            let offset = out.len() as u32;
            let name_b = name.as_bytes();
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0x0800u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0x0021u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_b);
            out.extend_from_slice(data);
            metas.push((name.to_string(), crc, data.len() as u32, offset));
        }
        for (name, crc, size, offset) in &metas {
            let name_b = name.as_bytes();
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0x0021u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0u8; 12]);
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_b);
        }
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0u8; 4]);
        out.extend_from_slice(&(metas.len() as u16).to_le_bytes());
        out.extend_from_slice(&(metas.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn crafted_backup(entries: Vec<(String, Vec<u8>)>, manifest: &Manifest, data: &BackupData) -> Vec<u8> {
        let mut all: Vec<(String, Vec<u8>)> = vec![
            (
                "manifest.json".into(),
                serde_json::to_vec(manifest).unwrap(),
            ),
            ("data.json".into(), serde_json::to_vec(data).unwrap()),
        ];
        all.extend(entries);
        let refs: Vec<(&str, &[u8])> = all.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
        raw_zip(&refs)
    }

    fn write_bytes(path: &Path, bytes: &[u8]) {
        std::fs::write(path, bytes).unwrap();
    }

    fn minimal_manifest() -> Manifest {
        Manifest {
            format: BACKUP_FORMAT.into(),
            schema_version: 1,
            app_version: "0.4.10".into(),
            date: "2026-12-21".into(),
            counts: BackupCounts {
                meals: 0,
                measurements: 0,
                routines: 0,
                custom_products: 0,
                exercise_logs: 0,
                goals: 0,
                photos: 0,
            },
        }
    }

    fn minimal_data() -> BackupData {
        BackupData {
            profile: None,
            goal_history: vec![],
            meals: vec![],
            measurements: vec![],
            routine: None,
            exercise_logs: vec![],
            custom_products: vec![],
            settings: BTreeMap::new(),
        }
    }

    #[test]
    fn routine_with_180_minutes_survives_export_and_import() {
        use crate::routine::{Exercise, Routine, RoutineDay, RoutinePreferences, RoutineRecord};
        let work = TestDir::new("routine-180");
        let photos = work.path().join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        let record = RoutineRecord {
            routine: Routine {
                name: "Fuerza total".into(),
                summary: "Rutina de dos días".into(),
                goal: "lose".into(),
                days_per_week: 2,
                days: (1..=2)
                    .map(|day| RoutineDay {
                        label: format!("Día {day}"),
                        focus: "Fuerza".into(),
                        warmup: Some("Movilidad 5 minutos".into()),
                        exercises: vec![Exercise {
                            name: "Sentadilla".into(),
                            sets: 4,
                            reps: "8-12".into(),
                            kind: None,
                            reference_id: None,
                            rest_seconds: Some(90),
                            notes: None,
                        }],
                    })
                    .collect(),
                progression: "Sube carga al completar el rango".into(),
                notes: None,
            },
            preferences: RoutinePreferences {
                days_per_week: 2,
                session_minutes: 180,
                ..RoutinePreferences::default()
            },
            generated_at: "2026-12-21".into(),
        };
        record.validate().unwrap();
        log.save_routine(&record).unwrap();
        let (file, _) = export_file(&log, &photos, work.path(), "rutina.soma", false, None);
        let mut target = MealLog::open_in_memory().unwrap();
        let target_photos = work.path().join("photos-dst");
        import_backup_file_in(&mut target, &target_photos, &file, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(target.load_routine().unwrap(), Some(record));
    }

    #[test]
    fn export_never_contains_planted_keys_and_roundtrips_with_photos() {
        let work = TestDir::new("export");
        let photos = work.path().join("photos-src");
        let target_photos = work.path().join("photos-dst");
        std::fs::create_dir_all(&photos).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        seed_full_log(&mut log, &photos);
        let (file, result) = export_file(&log, &photos, work.path(), "copia.soma", true, None);
        assert_eq!(result.skipped_photos, 0);
        assert_eq!(result.entries, 3);
        let bytes = std::fs::read(&file).unwrap();
        for secret in [
            b"planted-gemini-key-1".as_slice(),
            b"planted-openai-key-2",
            b"planted-anthropic-key-3",
            b"planted-local-value-4",
            b"planted-unknown-value",
            b"planted-tutorial-step",
            b"local.unknown_setting",
            b"api_key",
            b"\"tutorial\"",
        ] {
            assert!(
                !bytes.windows(secret.len()).any(|w| w == secret),
                "secret leaked: {:?}",
                String::from_utf8_lossy(secret)
            );
        }
        let preview = preview_backup_file_in(&file, None, work.path()).unwrap();
        assert_eq!(preview.counts.meals, 1);
        assert_eq!(preview.counts.photos, 1);
        assert_eq!(preview.counts.measurements, 1);
        assert_eq!(preview.schema_version, 1);

        let mut target = MealLog::open_in_memory().unwrap();
        let out =
            import_backup_file_in(&mut target, &target_photos, &file, None, ImportMode::Merge, work.path())
                .unwrap();
        assert_eq!(out.added_meals, 1);
        assert_eq!(out.photos_written, 1);
        assert_eq!(target.load_profile().unwrap(), Some(valid_profile()));
        assert_eq!(target.goal_history().unwrap().len(), 1);
        assert_eq!(target.list_measurements().unwrap().len(), 1);
        assert_eq!(target.exercise_logs_on("2026-12-18").unwrap().len(), 1);
        let barcode = crate::barcode::Barcode::parse("4006381333931").unwrap();
        assert!(target.custom_product(&barcode).unwrap().is_some());
        assert_eq!(target.get_setting("api_key").unwrap(), None);
        assert_eq!(target.get_setting("tutorial").unwrap(), None);
        let meals = target.meals_on("2026-12-18").unwrap();
        assert_eq!(meals.len(), 1);
        assert_eq!(meals[0].items[0].name, "Arroz");
        assert!(target_photos
            .join(format!("{}.dataurl", meals[0].id.unwrap()))
            .exists());
        let again = import_backup_file_in(
            &mut target,
            &target_photos,
            &file,
            None,
            ImportMode::Merge,
            work.path(),
        )
        .unwrap();
        assert_eq!(again.added_meals, 0);
        assert_eq!(again.skipped_meals, 1);
    }

    #[test]
    fn duplicate_prevention_same_session_and_reopened_file_db() {
        let work = TestDir::new("dups");
        let db_path = work.path().join("soma.db");
        let photos = work.path().join("photos");
        let target_photos = work.path().join("photos-dst");
        std::fs::create_dir_all(&photos).unwrap();
        let artifact = work.path().join("copia.soma");

        let mut log = MealLog::open(&db_path).unwrap();
        log.add_meal(&sample_meal("2026-12-18", 100, "Arepa", 200.0))
            .unwrap();
        export_backup_to_file(
            &log,
            &photos,
            &artifact,
            "0.4.10",
            "2026-12-21",
            false,
            None,
        )
        .unwrap();
        // Same session, same DB: importing its own export must not duplicate.
        let out = import_backup_file_in(
            &mut log,
            &photos,
            &artifact,
            None,
            ImportMode::Merge,
            work.path(),
        )
        .unwrap();
        assert_eq!(out.added_meals, 0);
        assert_eq!(out.skipped_meals, 1);
        assert_eq!(log.meals_on("2026-12-18").unwrap().len(), 1);
        drop(log);

        // Really close and reopen the file database, then import the old export.
        let mut reopened = MealLog::open(&db_path).unwrap();
        let out = import_backup_file_in(
            &mut reopened,
            &photos,
            &artifact,
            None,
            ImportMode::Merge,
            work.path(),
        )
        .unwrap();
        assert_eq!(out.added_meals, 0);
        assert_eq!(out.skipped_meals, 1);
        assert_eq!(reopened.meals_on("2026-12-18").unwrap().len(), 1);

        // Export again after restart and import into a fresh target.
        let artifact2 = work.path().join("copia2.soma");
        export_backup_to_file(
            &reopened,
            &photos,
            &artifact2,
            "0.4.10",
            "2026-12-21",
            false,
            None,
        )
        .unwrap();
        let mut target = MealLog::open_in_memory().unwrap();
        let out = import_backup_file_in(
            &mut target,
            &target_photos,
            &artifact2,
            None,
            ImportMode::Merge,
            work.path(),
        )
        .unwrap();
        assert_eq!(out.added_meals, 1);
        assert_eq!(target.meals_on("2026-12-18").unwrap().len(), 1);
    }

    #[test]
    fn identical_meals_stay_distinct_and_editing_keeps_stable_id() {
        let work = TestDir::new("identical");
        let photos = work.path().join("photos");
        let target_photos = work.path().join("photos-dst");
        std::fs::create_dir_all(&photos).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        log.add_meal(&sample_meal("2026-12-18", 100, "Arepa", 200.0))
            .unwrap();
        log.add_meal(&sample_meal("2026-12-18", 100, "Arepa", 200.0))
            .unwrap();
        let (a, _) = export_file(&log, &photos, work.path(), "a.soma", false, None);
        let data_a = read_data(&a);
        assert_eq!(data_a.meals.len(), 2);
        assert_ne!(data_a.meals[0].id, data_a.meals[1].id);
        let first_id = data_a.meals[0].id.clone();
        let local_id = log.meals_on("2026-12-18").unwrap()[0].id.unwrap();
        log.conn
            .execute(
                "UPDATE meal_items SET name = 'Pollo' WHERE meal_id = ?1",
                params![local_id],
            )
            .unwrap();
        let (b, _) = export_file(&log, &photos, work.path(), "b.soma", false, None);
        let data_b = read_data(&b);
        assert_eq!(data_b.meals[0].id, first_id);
        assert_eq!(data_b.meals[0].items[0].name, "Pollo");

        let mut target = MealLog::open_in_memory().unwrap();
        import_backup_file_in(&mut target, &target_photos, &a, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(target.meals_on("2026-12-18").unwrap().len(), 2);
        import_backup_file_in(&mut target, &target_photos, &b, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(target.meals_on("2026-12-18").unwrap().len(), 2);
        import_backup_file_in(&mut target, &target_photos, &a, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(target.meals_on("2026-12-18").unwrap().len(), 2);
        let mut fresh = MealLog::open_in_memory().unwrap();
        import_backup_file_in(&mut fresh, &target_photos, &b, None, ImportMode::Merge, work.path())
            .unwrap();
        let meals = fresh.meals_on("2026-12-18").unwrap();
        assert!(meals.iter().any(|m| m.items[0].name == "Pollo"));
    }

    #[test]
    fn corrupt_photos_are_skipped_and_reported() {
        let work = TestDir::new("badph");
        let photos = work.path().join("photos");
        let target_photos = work.path().join("photos-dst");
        std::fs::create_dir_all(&photos).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        for i in 0..2 {
            let id = log
                .add_meal(&sample_meal("2026-12-18", 100 + i, "Arepa", 200.0))
                .unwrap();
            std::fs::write(photos.join(format!("{id}.dataurl")), "not a valid photo").unwrap();
        }
        let (file, result) = export_file(&log, &photos, work.path(), "bad.soma", true, None);
        assert_eq!(result.skipped_photos, 2);
        assert_eq!(result.entries, 2);
        let preview = preview_backup_file_in(&file, None, work.path()).unwrap();
        assert_eq!(preview.counts.meals, 2);
        assert_eq!(preview.counts.photos, 0);
        let mut target = MealLog::open_in_memory().unwrap();
        import_backup_file_in(&mut target, &target_photos, &file, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(target.meals_on("2026-12-18").unwrap().len(), 2);
    }

    #[test]
    fn legacy_odd_values_are_normalized_and_never_drop_meals() {
        let work = TestDir::new("legacy");
        let photos = work.path().join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        log.add_meal(&Meal {
            id: None,
            date: "2026-12-18".into(),
            eaten_at_unix: 100,
            items: vec![food("Arroz\u{0}\ncon pollo", 0.0, 0.0)],
        })
        .unwrap();
        log.add_meal(&Meal {
            id: None,
            date: "2026-12-18".into(),
            eaten_at_unix: 101,
            items: vec![food("   ", 0.0, 0.0)],
        })
        .unwrap();
        log.add_meal(&Meal {
            id: None,
            date: "2026-12-18".into(),
            eaten_at_unix: 102,
            items: vec![],
        })
        .unwrap();
        // Legacy invalid row that export reports as skipped, not crashing.
        log.conn
            .execute(
                "INSERT INTO measurements (date, weight_kg, waist_cm, neck_cm, hip_cm)
                 VALUES ('bad-date', -5, NULL, NULL, NULL)",
                [],
            )
            .unwrap();
        let (file, result) = export_file(&log, &photos, work.path(), "legacy.soma", false, None);
        assert_eq!(result.skipped_photos, 0);
        assert_eq!(result.skipped_rows, 1);
        let preview = preview_backup_file_in(&file, None, work.path()).unwrap();
        assert_eq!(preview.counts.meals, 3);
        let mut target = MealLog::open_in_memory().unwrap();
        import_backup_file_in(&mut target, &photos, &file, None, ImportMode::Merge, work.path())
            .unwrap();
        let meals = target.meals_on("2026-12-18").unwrap();
        assert_eq!(meals.len(), 3);
        assert!(meals.iter().any(|m| m.items.is_empty()));
        assert!(meals
            .iter()
            .flat_map(|m| m.items.iter())
            .any(|i| !i.name.contains('\u{0}') && !i.name.trim().is_empty()));
    }

    #[test]
    fn password_stream_rejects_short_wrong_truncated_swapped_and_appended_files() {
        let work = TestDir::new("stream");
        let photos = work.path().join("photos");
        let target_photos = work.path().join("photos-dst");
        let temp = work.path().join("temp");
        std::fs::create_dir_all(&photos).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        for i in 0..3u32 {
            let id = log
                .add_meal(&sample_meal("2026-12-18", 100 + i as i64, "Comida", 200.0))
                .unwrap();
            let png = noisy_png(i + 1);
            let url = format!("data:image/png;base64,{}", STANDARD.encode(&png));
            std::fs::write(photos.join(format!("{id}.dataurl")), url).unwrap();
        }
        assert!(matches!(
            export_backup_to_file(
                &log,
                &photos,
                &work.path().join("short.soma"),
                "0.4.10",
                "2026-12-21",
                false,
                Some("short")
            ),
            Err(BackupError::PasswordTooShort)
        ));
        let (file, result) = export_file(
            &log,
            &photos,
            work.path(),
            "enc.soma",
            true,
            Some("clave-segura-1"),
        );
        assert!(result.encrypted);
        assert!(result.file_bytes > 2 * 1024 * 1024);
        let raw = std::fs::read(&file).unwrap();
        assert!(cloud_crypto::is_backup_encrypted_magic(&raw[..8]));
        let preview = preview_backup_file_in(&file, Some("clave-segura-1"), &temp).unwrap();
        assert!(preview.encrypted);
        assert_eq!(preview.counts.photos, 3);
        assert!(matches!(
            preview_backup_file_in(&file, None, &temp),
            Err(BackupError::EncryptedNeedsPassword)
        ));
        assert!(matches!(
            preview_backup_file_in(&file, Some("clave-equivocada"), &temp),
            Err(BackupError::DecryptFailed)
        ));
        // Every decrypted temp file was deleted.
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);

        // Parse header and frame boundaries.
        let header_len = u32::from_le_bytes(raw[10..14].try_into().unwrap()) as usize;
        let mut pos = 14 + header_len;
        let mut boundaries = Vec::new();
        while pos < raw.len() {
            let frame_len = u32::from_le_bytes(raw[pos..pos + 4].try_into().unwrap()) as usize;
            boundaries.push(pos);
            pos += 4 + frame_len;
        }
        assert_eq!(pos, raw.len());
        assert!(boundaries.len() >= 3, "expected multiple chunks");
        for boundary in &boundaries[..boundaries.len() - 1] {
            let truncated = work.path().join("trunc.soma");
            std::fs::write(&truncated, &raw[..*boundary]).unwrap();
            assert!(
                preview_backup_file_in(&truncated, Some("clave-segura-1"), &temp).is_err(),
                "truncation at {boundary} must fail"
            );
            assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
        }
        let truncated = work.path().join("trunc.soma");
        std::fs::write(&truncated, &raw[..raw.len() - 1]).unwrap();
        assert!(preview_backup_file_in(&truncated, Some("clave-segura-1"), &temp).is_err());
        // Swap two chunks.
        let first = boundaries[0];
        let second = boundaries[1];
        let third = boundaries[2];
        let mut swapped = raw.clone();
        let chunk1 = raw[first..second].to_vec();
        let chunk2 = raw[second..third].to_vec();
        swapped[first..third].copy_from_slice(&[chunk2, chunk1].concat());
        let swapped_path = work.path().join("swapped.soma");
        std::fs::write(&swapped_path, &swapped).unwrap();
        assert!(matches!(
            preview_backup_file_in(&swapped_path, Some("clave-segura-1"), &temp),
            Err(BackupError::DecryptFailed)
        ));
        // Duplicate a chunk.
        let mut duplicated = raw.clone();
        duplicated.extend_from_slice(&raw[first..second]);
        let dup_path = work.path().join("dup.soma");
        std::fs::write(&dup_path, &duplicated).unwrap();
        assert!(matches!(
            preview_backup_file_in(&dup_path, Some("clave-segura-1"), &temp),
            Err(BackupError::DecryptFailed)
        ));
        // Append trailing data.
        let mut appended = raw.clone();
        appended.extend_from_slice(b"trailing");
        let app_path = work.path().join("app.soma");
        std::fs::write(&app_path, &appended).unwrap();
        assert!(matches!(
            preview_backup_file_in(&app_path, Some("clave-segura-1"), &temp),
            Err(BackupError::DecryptFailed)
        ));
        // Wrong password must never write a usable plaintext.
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);

        let mut target = MealLog::open_in_memory().unwrap();
        let out = import_backup_file_in(
            &mut target,
            &target_photos,
            &file,
            Some("clave-segura-1"),
            ImportMode::Merge,
            &temp,
        )
        .unwrap();
        assert_eq!(out.added_meals, 3);
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
    }

    #[test]
    fn absurd_kdf_header_is_rejected_before_deriving() {
        let work = TestDir::new("kdf");
        let header = serde_json::json!({
            "kdf": {"algorithm":"argon2id","m_cost_kib":4294967295u32,"t_cost":3,"p_cost":1},
            "salt": "AAAAAAAAAAAAAAAAAAAAAA",
            "nonce_prefix": "AAAAAAAAAAAAAAAAAAAAAAAAAA"
        });
        let header_bytes = serde_json::to_vec(&header).unwrap();
        let mut file = Vec::new();
        file.extend_from_slice(b"SOMABKUP");
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&(header_bytes.len() as u32).to_le_bytes());
        file.extend_from_slice(&header_bytes);
        let path = work.path().join("absurd.soma");
        std::fs::write(&path, &file).unwrap();
        let started = std::time::Instant::now();
        assert!(preview_backup_file_in(&path, Some("clave-segura-1"), work.path()).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn future_schema_is_rejected_and_old_schema_migrates() {
        let work = TestDir::new("schema");
        let manifest = minimal_manifest();
        let mut future = manifest.clone();
        future.schema_version = 999;
        future.counts.meals = 1;
        let data = BackupData {
            meals: vec![BackupMeal {
                id: "abc".into(),
                date: "2026-12-18".into(),
                eaten_at_unix: 100,
                items: vec![food("Arepa", 100.0, 200.0)],
                photo: None,
            }],
            ..minimal_data()
        };
        let bytes = crafted_backup(vec![], &future, &data);
        let path = work.path().join("future.soma");
        write_bytes(&path, &bytes);
        assert!(matches!(
            preview_backup_file_in(&path, None, work.path()),
            Err(BackupError::FutureVersion(999))
        ));

        let legacy_manifest = Manifest {
            schema_version: 0,
            ..manifest
        };
        let legacy_data = serde_json::json!({
            "meals": [{
                "date": "2026-12-18",
                "eaten_at_unix": 100,
                "items": [{"name":"Arepa","grams":100,"nutrients":{"kcal":200,"protein_g":10,"carbs_g":20,"fat_g":5}}]
            }],
            "measurements": []
        });
        let bytes = raw_zip(&[
            (
                "manifest.json",
                &serde_json::to_vec(&legacy_manifest).unwrap(),
            ),
            ("data.json", &serde_json::to_vec(&legacy_data).unwrap()),
        ]);
        let path = work.path().join("v0.soma");
        write_bytes(&path, &bytes);
        let preview = preview_backup_file_in(&path, None, work.path()).unwrap();
        assert_eq!(preview.schema_version, 0);
        assert_eq!(preview.counts.meals, 1);
        let mut target = MealLog::open_in_memory().unwrap();
        let photos = work.path().join("photos");
        let out = import_backup_file_in(&mut target, &photos, &path, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(out.added_meals, 1);
        import_backup_file_in(&mut target, &photos, &path, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(target.meals_on("2026-12-18").unwrap().len(), 1);
    }

    #[test]
    fn hostile_zip_paths_duplicates_types_and_photos_are_rejected() {
        let work = TestDir::new("hostile");
        let manifest = minimal_manifest();
        let data = minimal_data();
        for name in ["../evil", "/abs", "fotos/../x.jpg", "fotos/a\\b.jpg", "foo/bar"] {
            let bytes = crafted_backup(
                vec![(name.into(), PNG.to_vec())],
                &manifest,
                &data,
            );
            let path = work.path().join("hostile.soma");
            write_bytes(&path, &bytes);
            assert!(preview_backup_file_in(&path, None, work.path()).is_err(), "{name}");
        }
        let dup = raw_zip(&[
            (
                "manifest.json",
                &serde_json::to_vec(&manifest).unwrap(),
            ),
            (
                "manifest.json",
                &serde_json::to_vec(&manifest).unwrap(),
            ),
        ]);
        let path = work.path().join("dup.soma");
        write_bytes(&path, &dup);
        assert!(preview_backup_file_in(&path, None, work.path()).is_err());

        let mut with_meal = data.clone();
        with_meal.meals = vec![BackupMeal {
            id: "ok".into(),
            date: "2026-12-18".into(),
            eaten_at_unix: 100,
            items: vec![food("Arroz", 100.0, 200.0)],
            photo: None,
        }];
        let mut m = manifest.clone();
        m.counts.meals = 1;
        let mutations: Vec<fn(&mut BackupData)> = vec![
            |m| m.meals[0].items[0].grams = -1.0,
            |m| m.meals[0].items[0].grams = f64::NAN,
            |m| m.meals[0].items[0].grams = 1e300,
            |m| m.meals[0].items[0].nutrients.kcal = -5.0,
            |m| m.meals[0].date = "2026-02-30".into(),
            |m| m.meals[0].eaten_at_unix = -1,
            |m| m.meals[0].id = "../bad".into(),
        ];
        for mutate in mutations {
            let mut candidate = with_meal.clone();
            mutate(&mut candidate);
            let bytes = crafted_backup(vec![], &m, &candidate);
            let path = work.path().join("badval.soma");
            write_bytes(&path, &bytes);
            assert!(preview_backup_file_in(&path, None, work.path()).is_err());
        }
        let mut with_photo = with_meal.clone();
        with_photo.meals[0].photo = Some("fotos/ok.jpg".into());
        let mut m2 = m.clone();
        m2.counts.photos = 1;
        let bytes = crafted_backup(
            vec![("fotos/ok.jpg".into(), b"not an image".to_vec())],
            &m2,
            &with_photo,
        );
        let path = work.path().join("badphoto.soma");
        write_bytes(&path, &bytes);
        assert!(matches!(
            preview_backup_file_in(&path, None, work.path()),
            Err(BackupError::BadPhoto)
        ));
        let mut with_settings = with_meal.clone();
        with_settings.settings.insert("api_key".into(), "injected".into());
        with_settings.settings.insert("goal_kcal".into(), "1800".into());
        let bytes = crafted_backup(vec![], &m, &with_settings);
        let path = work.path().join("settings.soma");
        write_bytes(&path, &bytes);
        let mut target = MealLog::open_in_memory().unwrap();
        let photos = work.path().join("photos");
        import_backup_file_in(&mut target, &photos, &path, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(target.get_setting("api_key").unwrap(), None);
        assert_eq!(
            target.get_setting("goal_kcal").unwrap().as_deref(),
            Some("1800")
        );
    }

    #[test]
    fn truncated_and_bit_flipped_zip_is_rejected() {
        let work = TestDir::new("flip");
        let photos = work.path().join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        seed_full_log(&mut log, &photos);
        let (file, _) = export_file(&log, &photos, work.path(), "copia.soma", true, None);
        let bytes = std::fs::read(&file).unwrap();
        for cut in [0, 1, 22, bytes.len() / 2, bytes.len() - 1] {
            let path = work.path().join("cut.soma");
            write_bytes(&path, &bytes[..cut]);
            assert!(preview_backup_file_in(&path, None, work.path()).is_err(), "cut {cut}");
        }
        let mut positions: Vec<usize> = (0..bytes.len())
            .step_by((bytes.len() / 97).max(1))
            .collect();
        positions.push(0);
        positions.push(bytes.len() - 1);
        for pos in positions {
            let mut flipped = bytes.clone();
            flipped[pos] ^= 0x01;
            let path = work.path().join("flip.soma");
            write_bytes(&path, &flipped);
            assert!(
                preview_backup_file_in(&path, None, work.path()).is_err(),
                "bit flip at {pos}"
            );
        }
    }

    #[test]
    fn rollback_removes_new_photos_and_failed_replace_preserves_everything() {
        let work = TestDir::new("rollback");
        let src_photos = work.path().join("photos-src");
        let target_photos = work.path().join("photos-dst");
        std::fs::create_dir_all(&src_photos).unwrap();
        let mut source = MealLog::open_in_memory().unwrap();
        let source_id = seed_full_log(&mut source, &src_photos);
        assert!(source_id > 0);
        let (good, _) = export_file(&source, &src_photos, work.path(), "good.soma", true, None);

        let mut target = MealLog::open_in_memory().unwrap();
        let old_id = target
            .add_meal(&sample_meal("2026-12-01", 5, "Antes", 111.0))
            .unwrap();
        std::fs::create_dir_all(&target_photos).unwrap();
        std::fs::write(target_photos.join(format!("{old_id}.dataurl")), png_data_url()).unwrap();
        target.set_setting("goal_kcal", "2222").unwrap();
        target
            .conn
            .execute_batch(
                "CREATE TRIGGER fail_import BEFORE INSERT ON meal_items
                 WHEN (SELECT COUNT(*) FROM meal_items) >= 1
                 BEGIN SELECT RAISE(ABORT, 'boom'); END;",
            )
            .unwrap();
        assert!(import_backup_file_in(
            &mut target,
            &target_photos,
            &good,
            None,
            ImportMode::Merge,
            work.path(),
        )
        .is_err());
        assert_eq!(target.meals_on("2026-12-01").unwrap().len(), 1);
        assert_eq!(target.get_setting("goal_kcal").unwrap().as_deref(), Some("2222"));
        assert!(target.meals_on("2026-12-18").unwrap().is_empty());
        assert!(target_photos.join(format!("{old_id}.dataurl")).exists());
        assert_eq!(std::fs::read_dir(&target_photos).unwrap().count(), 1);
        target.conn.execute_batch("DROP TRIGGER fail_import").unwrap();

        // Replace with a structurally valid backup whose photo is corrupt:
        // photo staging fails after SQL inserts -> full rollback.
        let data = read_data(&good);
        let photo_name = data.meals[0].photo.clone().unwrap();
        let manifest: Manifest =
            serde_json::from_slice(&read_entry(&good, "manifest.json")).unwrap();
        let bad = crafted_backup(
            vec![(photo_name, b"corrupt".to_vec())],
            &manifest,
            &data,
        );
        let bad_path = work.path().join("badphoto.soma");
        write_bytes(&bad_path, &bad);
        let before_token = target
            .get_setting(PHOTO_SWAP_TOKEN_SETTING)
            .unwrap();
        assert!(import_backup_file_in(
            &mut target,
            &target_photos,
            &bad_path,
            None,
            ImportMode::Replace,
            work.path(),
        )
        .is_err());
        assert_eq!(target.meals_on("2026-12-01").unwrap().len(), 1);
        assert_eq!(target.get_setting("goal_kcal").unwrap().as_deref(), Some("2222"));
        assert_eq!(
            target.get_setting(PHOTO_SWAP_TOKEN_SETTING).unwrap(),
            before_token
        );
        assert!(target_photos.join(format!("{old_id}.dataurl")).exists());
        assert_eq!(std::fs::read_dir(&target_photos).unwrap().count(), 1);
        let leftover: Vec<_> = std::fs::read_dir(work.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with(".photos-stage-") || n.starts_with(".photos-old-")
            })
            .collect();
        assert!(leftover.is_empty());
        assert_eq!(manifest.schema_version, 1);
        assert_eq!(data.meals.len(), 1);
    }

    #[test]
    fn crash_recovery_restores_or_deletes_old_photo_dir_from_token() {
        let work = TestDir::new("recover");
        let db = work.path().join("soma.db");
        let photos = work.path().join("photos");
        let photos_parent = photos.parent().unwrap().to_path_buf();

        // 1) Commit did not happen: old dir token differs from DB token -> restore.
        {
            let mut log = MealLog::open(&db).unwrap();
            log.set_setting(PHOTO_SWAP_TOKEN_SETTING, "committed-token")
                .unwrap();
            std::fs::create_dir_all(&photos).unwrap();
            std::fs::write(photos.join("new.marker"), b"new").unwrap();
            let old = photos_parent.join(".photos-old-uncommitted-token");
            std::fs::create_dir_all(&old).unwrap();
            std::fs::write(old.join("old.marker"), b"old").unwrap();
            std::fs::create_dir_all(photos_parent.join(".photos-stage-stale")).unwrap();
            drop(log);
        }
        {
            let log = MealLog::open(&db).unwrap();
            recover_photos(&log, &photos).unwrap();
            assert!(photos.join("old.marker").exists());
            assert!(!photos.join("new.marker").exists());
            assert!(!photos_parent.join(".photos-old-uncommitted-token").exists());
            assert!(!photos_parent.join(".photos-stage-stale").exists());
        }

        // 1b) Crash after renaming old away but before installing new: photos dir missing.
        {
            let log = MealLog::open(&db).unwrap();
            let _ = std::fs::remove_dir_all(&photos);
            let old = photos_parent.join(".photos-old-half-swapped");
            std::fs::create_dir_all(&old).unwrap();
            std::fs::write(old.join("old-half.marker"), b"old").unwrap();
            drop(log);
        }
        {
            let log = MealLog::open(&db).unwrap();
            recover_photos(&log, &photos).unwrap();
            assert!(photos.join("old-half.marker").exists());
            assert!(!photos_parent.join(".photos-old-half-swapped").exists());
        }

        // 2) Commit happened: DB token matches old dir token -> keep new, delete old.
        let token = "committed-token-2";
        {
            let mut log = MealLog::open(&db).unwrap();
            log.set_setting(PHOTO_SWAP_TOKEN_SETTING, token).unwrap();
            std::fs::write(photos.join("new2.marker"), b"new2").unwrap();
            let old = photos_parent.join(format!(".photos-old-{token}"));
            std::fs::create_dir_all(&old).unwrap();
            std::fs::write(old.join("old2.marker"), b"old2").unwrap();
            drop(log);
        }
        {
            let log = MealLog::open(&db).unwrap();
            recover_photos(&log, &photos).unwrap();
            assert!(photos.join("new2.marker").exists());
            assert!(!photos.join("old2.marker").exists());
            assert!(!photos_parent.join(format!(".photos-old-{token}")).exists());
        }
    }

    #[test]
    fn safety_copies_keep_three_newest_and_never_the_protected_one() {
        let work = TestDir::new("safety");
        let dir = work.path().join("seguridad");
        std::fs::create_dir_all(&dir).unwrap();
        for i in 1..=5 {
            std::fs::write(dir.join(format!("soma-seguridad-{i}.soma")), b"x").unwrap();
        }
        std::fs::write(dir.join("other.txt"), b"x").unwrap();
        let removed = prune_safety_copies(&dir, 3, Some("soma-seguridad-5.soma")).unwrap();
        assert_eq!(removed, 2);
        let mut remaining: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        remaining.sort();
        assert_eq!(
            remaining,
            vec![
                "other.txt",
                "soma-seguridad-3.soma",
                "soma-seguridad-4.soma",
                "soma-seguridad-5.soma"
            ]
        );
    }

    #[test]
    fn five_thousand_photos_roundtrip_streamed() {
        let work = TestDir::new("5000");
        let photos = work.path().join("photos");
        let target_photos = work.path().join("photos-dst");
        std::fs::create_dir_all(&photos).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        let url = png_data_url();
        for i in 0..5000 {
            let id = log
                .add_meal(&sample_meal("2026-12-18", 100 + i, "Bocado", 10.0))
                .unwrap();
            std::fs::write(photos.join(format!("{id}.dataurl")), &url).unwrap();
        }
        let (file, result) = export_file(&log, &photos, work.path(), "big.soma", true, None);
        assert_eq!(result.skipped_photos, 0);
        assert_eq!(result.entries, 5002);
        let preview = preview_backup_file_in(&file, None, work.path()).unwrap();
        assert_eq!(preview.counts.meals, 5000);
        assert_eq!(preview.counts.photos, 5000);
        let mut target = MealLog::open_in_memory().unwrap();
        let out = import_backup_file_in(
            &mut target,
            &target_photos,
            &file,
            None,
            ImportMode::Merge,
            work.path(),
        )
        .unwrap();
        assert_eq!(out.added_meals, 5000);
        assert_eq!(out.photos_written, 5000);
        assert_eq!(target.meals_on("2026-12-18").unwrap().len(), 5000);
        assert_eq!(std::fs::read_dir(&target_photos).unwrap().count(), 5000);
    }

    #[test]
    fn replace_keeps_local_ai_keys_and_local_settings_untouched() {
        let work = TestDir::new("replace");
        let src_photos = work.path().join("photos-src");
        let target_photos = work.path().join("photos-dst");
        std::fs::create_dir_all(&src_photos).unwrap();
        let mut source = MealLog::open_in_memory().unwrap();
        seed_full_log(&mut source, &src_photos);
        let (file, _) = export_file(&source, &src_photos, work.path(), "copia.soma", true, None);
        let mut target = MealLog::open_in_memory().unwrap();
        target.set_setting("api_key", "local-key").unwrap();
        target.set_setting("api_key_openai", "local-oai").unwrap();
        target.set_setting("api_key_anthropic", "local-ant").unwrap();
        target
            .set_setting("local.unknown_setting", "local-value")
            .unwrap();
        target.set_setting("local.unknown_flag", "true").unwrap();
        target.set_setting("goal_kcal", "9999").unwrap();
        target
            .add_meal(&sample_meal("2020-01-01", 1, "Viejo", 100.0))
            .unwrap();
        import_backup_file_in(
            &mut target,
            &target_photos,
            &file,
            None,
            ImportMode::Replace,
            work.path(),
        )
        .unwrap();
        assert_eq!(
            target.get_setting("api_key").unwrap().as_deref(),
            Some("local-key")
        );
        assert_eq!(
            target.get_setting("api_key_openai").unwrap().as_deref(),
            Some("local-oai")
        );
        assert_eq!(
            target.get_setting("api_key_anthropic").unwrap().as_deref(),
            Some("local-ant")
        );
        assert_eq!(
            target.get_setting("local.unknown_setting").unwrap().as_deref(),
            Some("local-value")
        );
        assert_eq!(
            target.get_setting("local.unknown_flag").unwrap().as_deref(),
            Some("true")
        );
        assert_eq!(
            target.get_setting("goal_kcal").unwrap().as_deref(),
            Some("1900")
        );
        assert!(target.meals_on("2020-01-01").unwrap().is_empty());
        assert_eq!(target.meals_on("2026-12-18").unwrap().len(), 1);
    }

    #[test]
    fn old_photo_dirs_are_retired_to_trash_and_never_restored() {
        let work = TestDir::new("trash");
        let src_photos = work.path().join("photos-src");
        std::fs::create_dir_all(&src_photos).unwrap();
        let mut source = MealLog::open_in_memory().unwrap();
        seed_full_log(&mut source, &src_photos);
        let (good, _) = export_file(&source, &src_photos, work.path(), "good.soma", true, None);

        let db = work.path().join("soma.db");
        let photos = work.path().join("photos");
        let import_dir = work.path().join("import-tmp");
        std::fs::create_dir_all(&import_dir).unwrap();
        {
            let mut log = MealLog::open(&db).unwrap();
            let old_id = log
                .add_meal(&sample_meal("2026-12-01", 5, "Viejo", 111.0))
                .unwrap();
            log.set_setting(PHOTO_SWAP_TOKEN_SETTING, "tokenA").unwrap();
            std::fs::create_dir_all(&photos).unwrap();
            std::fs::write(photos.join(format!("{old_id}.dataurl")), png_data_url()).unwrap();
            let old_a = photos.parent().unwrap().join(".photos-old-tokenA");
            std::fs::create_dir_all(&old_a).unwrap();
            std::fs::write(old_a.join("stale.marker"), b"old-A").unwrap();
            // Half-deleted trash from an earlier crash must be removed at startup.
            let trash = photos.parent().unwrap().join(".photos-trash-tokenA");
            std::fs::create_dir_all(trash.join("sub")).unwrap();
            std::fs::write(trash.join("sub").join("partial"), b"partial").unwrap();
            drop(log);
        }
        {
            let mut log = MealLog::open(&db).unwrap();
            import_backup_file_in(
                &mut log,
                &photos,
                &good,
                None,
                ImportMode::Replace,
                &import_dir,
            )
            .unwrap();
            let parent = photos.parent().unwrap();
            assert!(!parent.join(".photos-old-tokenA").exists());
            assert!(!parent.join(".photos-trash-tokenA").exists());
            assert!(!photos.join("stale.marker").exists());
            assert_eq!(log.meals_on("2026-12-01").unwrap().len(), 0);
            assert_eq!(log.meals_on("2026-12-18").unwrap().len(), 1);
            let imported = log.meals_on("2026-12-18").unwrap()[0].id.unwrap();
            assert!(photos.join(format!("{imported}.dataurl")).exists());
            assert_ne!(
                log.get_setting(PHOTO_SWAP_TOKEN_SETTING).unwrap().as_deref(),
                Some("tokenA")
            );
        }
        // A matching old directory is also retired (renamed to trash and deleted)
        // by startup recovery without touching current photos.
        let token = "token-match";
        {
            let mut log = MealLog::open(&db).unwrap();
            log.set_setting(PHOTO_SWAP_TOKEN_SETTING, token).unwrap();
            std::fs::write(photos.join("current.marker"), b"current").unwrap();
            let old = photos.parent().unwrap().join(format!(".photos-old-{token}"));
            std::fs::create_dir_all(&old).unwrap();
            std::fs::write(old.join("old.marker"), b"old").unwrap();
            drop(log);
        }
        {
            let log = MealLog::open(&db).unwrap();
            recover_photos(&log, &photos).unwrap();
            assert!(photos.join("current.marker").exists());
            assert!(!photos.join("old.marker").exists());
            assert!(!photos
                .parent()
                .unwrap()
                .join(format!(".photos-old-{token}"))
                .exists());
            assert!(!photos
                .parent()
                .unwrap()
                .join(format!(".photos-trash-{token}"))
                .exists());
        }
        // Any surviving .photos-old-* makes a new replace refuse before changing anything.
        let leftover = photos.parent().unwrap().join(".photos-old-zombie");
        std::fs::write(&leftover, b"not a dir but still old").unwrap();
        {
            let mut log = MealLog::open(&db).unwrap();
            let before_today = log.meals_on("2026-12-18").unwrap().len();
            let err = import_backup_file_in(
                &mut log,
                &photos,
                &good,
                None,
                ImportMode::Replace,
                &import_dir,
            )
            .unwrap_err();
            assert!(matches!(err, BackupError::StalePhotoDirs), "{err}");
            assert_eq!(log.meals_on("2026-12-18").unwrap().len(), before_today);
            assert!(photos.join("current.marker").exists());
            assert!(leftover.exists());
        }
        let _ = std::fs::remove_file(&leftover);
    }

    #[test]
    fn orphan_photos_above_last_meal_id_are_removed_and_valid_ones_kept() {
        let work = TestDir::new("orphan");
        let db = work.path().join("soma.db");
        let photos = work.path().join("photos");
        let import_dir = work.path().join("import-tmp");
        std::fs::create_dir_all(&photos).unwrap();
        std::fs::create_dir_all(&import_dir).unwrap();
        let seq_before;
        {
            let mut log = MealLog::open(&db).unwrap();
            let id = log
                .add_meal(&sample_meal("2026-12-18", 100, "Valida", 200.0))
                .unwrap();
            assert_eq!(id, 1);
            std::fs::write(photos.join("1.dataurl"), png_data_url()).unwrap();
            // Simulate a merge crash: rolled-back meal id 2 left its photo behind.
            std::fs::write(photos.join("2.dataurl"), png_data_url()).unwrap();
            std::fs::write(photos.join("999.dataurl"), png_data_url()).unwrap();
            std::fs::write(photos.join("not-a-number.dataurl"), b"keep").unwrap();
            let seq: i64 = log
                .conn
                .query_row(
                    "SELECT seq FROM sqlite_sequence WHERE name = 'meals'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            seq_before = seq;
            assert_eq!(seq_before, 1);
            drop(log);
        }
        {
            let mut log = MealLog::open(&db).unwrap();
            recover_photos(&log, &photos).unwrap();
            assert!(photos.join("1.dataurl").exists());
            assert!(photos.join("not-a-number.dataurl").exists());
            assert!(!photos.join("2.dataurl").exists());
            assert!(!photos.join("999.dataurl").exists());
            // The next meal without photo gets id 2 and must not inherit anything.
            let new_id = log
                .add_meal(&sample_meal("2026-12-19", 101, "Sin foto", 100.0))
                .unwrap();
            assert_eq!(new_id, 2);
            assert!(!photos.join("2.dataurl").exists());
            assert!(photos.join("1.dataurl").exists());
        }
        // A fresh DB with no meals does nothing even if photo files exist.
        let empty_db = work.path().join("empty.db");
        let empty_photos = work.path().join("empty-photos");
        std::fs::create_dir_all(&empty_photos).unwrap();
        std::fs::write(empty_photos.join("1.dataurl"), b"keep").unwrap();
        {
            let log = MealLog::open(&empty_db).unwrap();
            recover_photos(&log, &empty_photos).unwrap();
            assert!(empty_photos.join("1.dataurl").exists());
        }
        // Before an import (merge) orphan files above sqlite_sequence are cleaned too.
        {
            let mut source = MealLog::open_in_memory().unwrap();
            let src_photos = work.path().join("src-photos");
            std::fs::create_dir_all(&src_photos).unwrap();
            seed_full_log(&mut source, &src_photos);
            let (good, _) =
                export_file(&source, &src_photos, work.path(), "good.soma", true, None);
            let mut target = MealLog::open(&db).unwrap();
            std::fs::write(photos.join("50.dataurl"), png_data_url()).unwrap();
            import_backup_file_in(
                &mut target,
                &photos,
                &good,
                None,
                ImportMode::Merge,
                &import_dir,
            )
            .unwrap();
            assert!(!photos.join("50.dataurl").exists());
            assert!(photos.join("1.dataurl").exists());
        }
    }

    #[test]
    fn include_photos_false_omits_photo_entries() {
        let work = TestDir::new("nophoto");
        let photos = work.path().join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        seed_full_log(&mut log, &photos);
        let (file, result) = export_file(&log, &photos, work.path(), "nophoto.soma", false, None);
        assert_eq!(result.skipped_photos, 0);
        assert_eq!(result.entries, 2);
        let preview = preview_backup_file_in(&file, None, work.path()).unwrap();
        assert_eq!(preview.counts.photos, 0);
        let zip = ZipFileReader::open(File::open(&file).unwrap()).unwrap();
        assert!(!zip.entry_names().iter().any(|k| k.starts_with("fotos/")));
    }

    #[test]
    fn routine_machines_survive_backup_roundtrip_and_old_backups_load_empty() {
        use crate::routine::{Exercise, Routine, RoutineDay, RoutinePreferences, RoutineRecord};
        let work = TestDir::new("routine-machines");
        let photos = work.path().join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        let base = RoutineRecord {
            routine: Routine {
                name: "Fuerza total".into(),
                summary: "Rutina de dos días".into(),
                goal: "lose".into(),
                days_per_week: 2,
                days: (1..=2)
                    .map(|day| RoutineDay {
                        label: format!("Día {day}"),
                        focus: "Fuerza".into(),
                        warmup: Some("Movilidad 5 minutos".into()),
                        exercises: vec![Exercise {
                            name: "Prensa de piernas".into(),
                            sets: 4,
                            reps: "8-12".into(),
                            kind: None,
                            reference_id: None,
                            rest_seconds: Some(90),
                            notes: None,
                        }],
                    })
                    .collect(),
                progression: "Sube carga".into(),
                notes: None,
            },
            preferences: RoutinePreferences {
                days_per_week: 2,
                machines: vec!["Prensa de piernas".into(), "Polea alta".into()],
                ..RoutinePreferences::default()
            },
            generated_at: "2026-12-21".into(),
        };
        base.validate().unwrap();
        let mut log = MealLog::open_in_memory().unwrap();
        log.save_routine(&base).unwrap();
        let (file, _) = export_file(&log, &photos, work.path(), "maquinas.soma", false, None);
        let mut target = MealLog::open_in_memory().unwrap();
        let target_photos = work.path().join("photos-dst");
        import_backup_file_in(&mut target, &target_photos, &file, None, ImportMode::Merge, work.path())
            .unwrap();
        assert_eq!(target.load_routine().unwrap(), Some(base.clone()));

        let mut without = base.clone();
        without.preferences.machines.clear();
        let mut log2 = MealLog::open_in_memory().unwrap();
        log2.save_routine(&without).unwrap();
        let (file2, _) = export_file(&log2, &photos, work.path(), "sin-maquinas.soma", false, None);
        let mut target2 = MealLog::open_in_memory().unwrap();
        import_backup_file_in(&mut target2, &target_photos, &file2, None, ImportMode::Merge, work.path())
            .unwrap();
        let loaded = target2.load_routine().unwrap().unwrap();
        assert!(loaded.preferences.machines.is_empty());

        let old = serde_json::to_value(&base).unwrap();
        let mut old_json = old.clone();
        old_json["preferences"].as_object_mut().unwrap().remove("machines");
        let old_record: RoutineRecord = serde_json::from_value(old_json).unwrap();
        assert!(old_record.preferences.machines.is_empty());
    }

}
