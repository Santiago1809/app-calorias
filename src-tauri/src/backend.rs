//! Pure backend helpers: payload validation, settings defaults, error mapping.

use base64::Engine;
use serde::{Deserialize, Serialize};

use calorias_core::adapters::gemini::DEFAULT_MODEL;
use calorias_core::adapters::sqlite::StoreError;
use calorias_core::barcode::{
    Barcode, CachedProduct, CachedProductImage, LookupError, LookupOutcome,
    PRODUCT_NAME_MAX_CHARS, Product,
    KCAL_MAX_PER_100G, MACRO_MAX_G, SERVING_MAX_G,
};
use calorias_core::domain::{FoodItem, Nutrients};
use calorias_core::plan::{
    Measurement, PersonalPlan, PlanError, Profile, ProgressSummary, calculate_plan,
    summarize_progress,
};
use calorias_core::recognition::RecognizeError;
use calorias_core::routine::{
    Routine, RoutinePreferences, RoutineRecord, RoutineRequest,
};
use calorias_core::routine_log::{ExerciseLog, normalize_exercise_name};

pub const DEFAULT_GOAL_KCAL: f64 = 2000.0;
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const MAX_DATA_URL_BYTES: usize = 32 * 1024 * 1024;
const MAX_PHOTO_DATA_URL_BYTES: usize = 30 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzeError {
    pub kind: String,
    pub message: String,
}

impl AnalyzeError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            kind: kind.to_string(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveItemInput {
    pub name: String,
    pub grams: f64,
    pub original_grams: f64,
    pub nutrients: Nutrients,
}

pub fn parse_image_data_url(data_url: &str) -> Result<(Vec<u8>, String), AnalyzeError> {
    let bad = |msg: &str| AnalyzeError::new("badResponse", msg);
    let Some(rest) = data_url.strip_prefix("data:") else {
        return Err(bad("No pude leer la foto."));
    };
    let Some((header, encoded)) = rest.split_once(',') else {
        return Err(bad("No pude leer la foto."));
    };
    let Some(mime_raw) = header.strip_suffix(";base64") else {
        return Err(bad("No pude leer la foto."));
    };
    let mime = match mime_raw.trim().to_ascii_lowercase().as_str() {
        "image/jpg" | "image/jpeg" => "image/jpeg",
        "image/png" => "image/png",
        "image/webp" => "image/webp",
        "image/gif" => "image/gif",
        "image/heic" => "image/heic",
        "image/heif" => "image/heif",
        _ => return Err(bad("Formato de imagen no compatible.")),
    };
    if data_url.len() > MAX_DATA_URL_BYTES {
        return Err(bad("La foto es demasiado grande."));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| bad("No pude leer la foto."))?;
    if bytes.is_empty() {
        return Err(bad("No pude leer la foto."));
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(bad("La foto es demasiado grande."));
    }
    Ok((bytes, mime.to_string()))
}

pub fn normalize_text_description(description: &str) -> Result<String, AnalyzeError> {
    let trimmed = description.trim();
    if trimmed.is_empty() {
        Err(AnalyzeError::new("badResponse", "meal description is empty"))
    } else {
        Ok(trimmed.to_string())
    }
}

pub fn map_recognize_error(err: RecognizeError) -> AnalyzeError {
    match err {
        RecognizeError::Network(message) => AnalyzeError::new("network", message),
        RecognizeError::Api(message) => AnalyzeError::new("api", message),
        RecognizeError::BadResponse(message) => AnalyzeError::new("badResponse", message),
    }
}

fn parse_digits(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

pub fn is_valid_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let Some(year) = parse_digits(&bytes[0..4]) else {
        return false;
    };
    let Some(month) = parse_digits(&bytes[5..7]) else {
        return false;
    };
    let Some(day) = parse_digits(&bytes[8..10]) else {
        return false;
    };
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day <= days_in_month
}

pub fn parse_stored_goal(value: Option<&str>) -> f64 {
    value
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 100_000.0)
        .unwrap_or(DEFAULT_GOAL_KCAL)
}

const LEGACY_DEFAULT_MODEL: &str = "gemini-3.8-flash";

pub fn stored_model(value: Option<&str>) -> String {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        None => DEFAULT_MODEL.to_string(),
        Some(LEGACY_DEFAULT_MODEL) => DEFAULT_MODEL.to_string(),
        Some(v) => v.to_string(),
    }
}

pub fn is_configured_key(value: Option<&str>) -> bool {
    value.map(|v| !v.trim().is_empty()).unwrap_or(false)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanOverviewDto {
    pub profile: Option<Profile>,
    pub latest_measurement: Option<Measurement>,
    pub measurements: Vec<Measurement>,
    pub progress: Option<ProgressSummary>,
    pub plan: Option<PersonalPlan>,
    pub fallback_goal_kcal: f64,
}


pub const BARCODE_STATUS_FOUND: &str = "found";
pub const BARCODE_SOURCE_CUSTOM: &str = "custom";
pub const BARCODE_SOURCE_CACHE: &str = "cache";
pub const BARCODE_SOURCE_WEB: &str = "web";
pub const BARCODE_STATUS_WITHOUT_NUTRITION: &str = "without_nutrition";
pub const BARCODE_STATUS_NOT_FOUND: &str = "not_found";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarcodeProductDto {
    pub barcode: String,
    pub name: String,
    pub brand: Option<String>,
    pub per_100g: Option<Nutrients>,
    pub serving_g: Option<f64>,
    pub package_g: Option<f64>,
    #[serde(default)]
    pub image_data_url: Option<String>,
}

impl From<&Product> for BarcodeProductDto {
    fn from(product: &Product) -> Self {
        Self {
            barcode: product.barcode.clone(),
            name: product.name.clone(),
            brand: product.brand.clone(),
            per_100g: product.per_100g,
            serving_g: product.serving_g,
            package_g: product.package_g,
            image_data_url: None,
        }
    }
}

/// Builds a data URL from a validated image, ignoring invalid/corrupted payloads.
pub fn product_image_data_url(mime: &str, bytes: &[u8]) -> Option<String> {
    if !calorias_core::product_image::valid_product_image(mime, bytes) {
        return None;
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

/// Picks the image to show: fresh cache, then a successful download, then stale cache.
pub fn pick_product_image(
    cached: Option<&CachedProductImage>,
    now_unix: i64,
    downloaded: Option<(String, Vec<u8>)>,
) -> Option<(String, Vec<u8>)> {
    if let Some(fresh) = cached.filter(|image| image.is_fresh(now_unix)) {
        return Some((fresh.mime.clone(), fresh.bytes.clone()));
    }
    if let Some((mime, bytes)) = downloaded
        && calorias_core::product_image::valid_product_image(&mime, &bytes)
    {
        return Some((mime, bytes));
    }
    cached.map(|image| (image.mime.clone(), image.bytes.clone()))
}

/// Attaches an image only to non-manual products; manual products never carry a photo.
pub fn attach_lookup_image(dto: &mut BarcodeLookupDto, image: Option<String>) {
    if dto.source == BARCODE_SOURCE_CUSTOM {
        return;
    }
    if let Some(product) = dto.product.as_mut() {
        product.image_data_url = image.filter(|value| value.starts_with("data:image/"));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarcodeLookupDto {
    pub status: String,
    pub product: Option<BarcodeProductDto>,
    pub from_cache: bool,
    pub stale: bool,
    pub source: String,
}

pub fn parse_barcode_input(input: &str) -> Result<Barcode, String> {
    Barcode::parse(input).map_err(|err| err.to_string())
}

pub fn map_lookup_error(err: LookupError) -> String {
    match err {
        LookupError::Network(_) => {
            "No pude conectar con el servicio de productos. Revisa tu conexión a internet.".into()
        }
        LookupError::Timeout => {
            "La consulta del producto tardó demasiado. Inténtalo de nuevo.".into()
        }
        LookupError::RateLimited => {
            "El servicio de productos recibió demasiadas consultas. Espera un momento y vuelve a intentar."
                .into()
        }
        LookupError::BadResponse(detail) => {
            format!("El servicio de productos respondió algo que no pude entender: {detail}")
        }
        LookupError::Api(status) => {
            format!("El servicio de productos respondió con error HTTP {status}.")
        }
    }
}

pub fn barcode_status(product: &Product) -> &'static str {
    if product.per_100g.is_some() {
        BARCODE_STATUS_FOUND
    } else {
        BARCODE_STATUS_WITHOUT_NUTRITION
    }
}

pub fn barcode_dto_from_product(
    product: &Product,
    from_cache: bool,
    stale: bool,
) -> BarcodeLookupDto {
    BarcodeLookupDto {
        status: barcode_status(product).into(),
        product: Some(BarcodeProductDto::from(product)),
        from_cache,
        stale,
        source: if from_cache {
            BARCODE_SOURCE_CACHE
        } else {
            BARCODE_SOURCE_WEB
        }
        .into(),
    }
}

pub fn barcode_dto_from_custom(product: &Product) -> BarcodeLookupDto {
    BarcodeLookupDto {
        status: barcode_status(product).into(),
        product: Some(BarcodeProductDto::from(product)),
        from_cache: false,
        stale: false,
        source: BARCODE_SOURCE_CUSTOM.into(),
    }
}

pub fn barcode_dto_from_cached(cached: &CachedProduct, stale: bool) -> BarcodeLookupDto {
    barcode_dto_from_product(&cached.product, true, stale)
}

pub fn barcode_dto_from_outcome(outcome: LookupOutcome) -> BarcodeLookupDto {
    match outcome {
        LookupOutcome::Found(product) | LookupOutcome::FoundWithoutNutrition(product) => {
            barcode_dto_from_product(&product, false, false)
        }
        LookupOutcome::NotFound => BarcodeLookupDto {
            status: BARCODE_STATUS_NOT_FOUND.into(),
            product: None,
            from_cache: false,
            stale: false,
            source: BARCODE_SOURCE_WEB.into(),
        },
    }
}

/// Priority before any network lookup: manual product first, then fresh cache.
pub fn resolve_stored_barcode_lookup(
    custom: Option<Product>,
    cached: Option<&CachedProduct>,
    now_unix: i64,
) -> Option<BarcodeLookupDto> {
    if let Some(product) = custom {
        return Some(barcode_dto_from_custom(&product));
    }
    cached
        .filter(|c| c.is_fresh(now_unix))
        .map(|c| barcode_dto_from_cached(c, false))
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CustomNutrientsInput {
    #[serde(default)]
    pub kcal: Option<f64>,
    #[serde(default)]
    pub protein_g: Option<f64>,
    #[serde(default)]
    pub carbs_g: Option<f64>,
    #[serde(default)]
    pub fat_g: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CustomProductInput {
    pub barcode: String,
    pub name: String,
    #[serde(default)]
    pub brand: Option<String>,
    #[serde(default)]
    pub per_100g: Option<CustomNutrientsInput>,
    #[serde(default)]
    pub serving_g: Option<f64>,
}

/// Validates and normalizes a manual product payload into a storable [`Product`].
pub fn build_custom_product(input: CustomProductInput) -> Result<Product, String> {
    let barcode = parse_barcode_input(&input.barcode)?;
    let raw_name = input.name;
    if raw_name.chars().any(char::is_control) {
        return Err("El nombre del producto contiene caracteres no válidos.".into());
    }
    let name = raw_name.trim();
    if name.is_empty() {
        return Err("Escribe el nombre del producto.".into());
    }
    if name.chars().count() > PRODUCT_NAME_MAX_CHARS {
        return Err(format!(
            "El nombre del producto no puede superar los {PRODUCT_NAME_MAX_CHARS} caracteres."
        ));
    }
    let Some(per_100g) = input.per_100g else {
        return Err("Las calorías por 100 g son obligatorias.".into());
    };
    let Some(kcal) = per_100g.kcal.filter(|v| v.is_finite()) else {
        return Err("Las calorías por 100 g son obligatorias.".into());
    };
    if !(0.0..=KCAL_MAX_PER_100G).contains(&kcal) {
        return Err(format!(
            "Las calorías por 100 g deben estar entre 0 y {KCAL_MAX_PER_100G:.0}."
        ));
    }
    let macro_value = |value: Option<f64>| -> Result<f64, String> {
        let grams = value.unwrap_or(0.0);
        if grams.is_finite() && (0.0..=MACRO_MAX_G).contains(&grams) {
            Ok(grams)
        } else {
            Err(format!(
                "Los macronutrientes por 100 g deben estar entre 0 y {MACRO_MAX_G:.0} g."
            ))
        }
    };
    let protein_g = macro_value(per_100g.protein_g)?;
    let carbs_g = macro_value(per_100g.carbs_g)?;
    let fat_g = macro_value(per_100g.fat_g)?;
    if let Some(serving) = input.serving_g
        && !(serving.is_finite() && serving > 0.0 && serving <= SERVING_MAX_G)
    {
        return Err(format!(
            "La porción debe ser mayor que 0 y hasta {SERVING_MAX_G:.0} g."
        ));
    }
    let brand = input
        .brand
        .as_deref()
        .map(calorias_core::adapters::openfoodfacts::sanitize_text)
        .filter(|value| !value.is_empty());
    let product = Product {
        barcode: barcode.as_str().to_string(),
        name: name.to_string(),
        brand,
        per_100g: Some(Nutrients {
            kcal,
            protein_g,
            carbs_g,
            fat_g,
        }),
        serving_g: input.serving_g,
        package_g: None,
        image_url: None,
    };
    if !product.is_valid() {
        return Err("El producto no es válido.".into());
    }
    Ok(product)
}

/// Only found products are cached; `NotFound` may be added to the database later.
pub fn barcode_product_to_cache(outcome: &LookupOutcome) -> Option<Product> {
    match outcome {
        LookupOutcome::Found(product) | LookupOutcome::FoundWithoutNutrition(product) => {
            Some(product.clone())
        }
        LookupOutcome::NotFound => None,
    }
}

/// Uses a stale cached product when the network lookup fails.
pub fn resolve_failed_barcode_lookup(
    cached: Option<&CachedProduct>,
    error: LookupError,
) -> Result<BarcodeLookupDto, String> {
    match cached {
        Some(cached) => Ok(barcode_dto_from_cached(cached, true)),
        None => Err(map_lookup_error(error)),
    }
}

pub fn validate_settings(goal_kcal: Option<f64>, model: &str) -> Result<String, String> {
    if let Some(goal_kcal) = goal_kcal
        && (!goal_kcal.is_finite() || goal_kcal <= 0.0 || goal_kcal > 100_000.0)
    {
        return Err("La meta diaria debe estar entre 1 y 100.000 kcal.".into());
    }
    let model = model.trim();
    if model.is_empty() {
        return Err("Escribe un modelo.".into());
    }
    Ok(model.to_string())
}

pub fn plan_error_message(err: PlanError) -> String {
    err.to_string()
}

pub fn validate_plan_payload(
    profile: &Profile,
    measurement: &Measurement,
    today: &str,
) -> Result<(), String> {
    if !is_valid_date(today) {
        return Err("Fecha inválida.".into());
    }
    calculate_plan(profile, measurement, today)
        .map(|_| ())
        .map_err(plan_error_message)
}

pub fn validate_measurement_payload(measurement: &Measurement) -> Result<(), String> {
    measurement.validate().map_err(plan_error_message)
}

pub fn effective_goal_kcal(fallback: f64, plan: Option<&PersonalPlan>) -> f64 {
    plan.map(|plan| plan.target_kcal).unwrap_or(fallback)
}

pub fn should_store_manual_goal(profile: Option<&Profile>) -> bool {
    profile.is_none()
}

pub fn build_plan_overview(
    profile: Option<Profile>,
    mut measurements: Vec<Measurement>,
    today: &str,
    fallback_goal_kcal: f64,
) -> PlanOverviewDto {
    measurements.sort_by(|a, b| a.date.cmp(&b.date));
    let latest_measurement = measurements.last().cloned();
    let progress = summarize_progress(&measurements).ok().flatten();
    let plan = match (&profile, &latest_measurement) {
        (Some(profile), Some(measurement)) if is_valid_date(today) => {
            calculate_plan(profile, measurement, today).ok()
        }
        _ => None,
    };
    PlanOverviewDto {
        profile,
        latest_measurement,
        measurements,
        progress,
        plan,
        fallback_goal_kcal,
    }
}

pub fn build_meal_items(inputs: Vec<SaveItemInput>) -> Result<Vec<FoodItem>, String> {
    inputs
        .into_iter()
        .map(|input| {
            let name = input.name.trim().to_string();
            if name.is_empty() {
                return Err("Un alimento no tiene nombre.".into());
            }
            if !input.grams.is_finite() || input.grams < 0.0 {
                return Err("Los gramos deben ser un número mayor o igual que 0.".into());
            }
            if !input.original_grams.is_finite() || input.original_grams < 0.0 {
                return Err("La porción original no es válida.".into());
            }
            let n = input.nutrients;
            let valid = [n.kcal, n.protein_g, n.carbs_g, n.fat_g]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.0);
            if !valid {
                return Err("Los nutrientes no son válidos.".into());
            }
            let original = FoodItem {
                name,
                grams: input.original_grams,
                nutrients: n,
            };
            Ok(original.with_grams(input.grams))
        })
        .collect()
}

pub fn validate_photo_data_url(photo: &str) -> bool {
    photo.starts_with("data:image/")
        && photo.len() <= MAX_PHOTO_DATA_URL_BYTES
        && photo.contains(',')
}

pub const ROUTINE_CORRUPT_MESSAGE: &str =
    "No pude leer tu rutina guardada; está dañada. Crea una nueva.";
pub const ROUTINE_MISSING_KEY_MESSAGE: &str = "Falta tu clave de Gemini.";
pub const ROUTINE_MISSING_PLAN_MESSAGE: &str = "Completa tu plan y tu última medición.";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineStateDto {
    pub record: Option<RoutineRecord>,
    pub preferences: RoutinePreferences,
    pub corrupt_message: Option<String>,
    pub has_api_key: bool,
    pub can_generate: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastLoadDto {
    pub kg: f64,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExerciseLastLoadDto {
    pub day_index: u8,
    pub exercise_name: String,
    pub normalized_name: String,
    pub last: Option<LastLoadDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineLogDto {
    pub date: String,
    pub logs: Vec<ExerciseLog>,
    pub last_loads: Vec<ExerciseLastLoadDto>,
}

/// Combines the day's exercise logs with the last previous load of each saved-routine exercise.
pub fn build_routine_log_state(
    date: &str,
    record: Option<&RoutineRecord>,
    logs: Vec<ExerciseLog>,
    last_loads: &std::collections::HashMap<String, (f64, String)>,
) -> Result<RoutineLogDto, String> {
    if !is_valid_date(date) {
        return Err("Fecha inválida.".into());
    }
    let mut exercise_last_loads = Vec::new();
    if let Some(record) = record {
        if record.validate().is_err() {
            return Err(ROUTINE_CORRUPT_MESSAGE.into());
        }
        for (day_position, day) in record.routine.days.iter().enumerate() {
            let day_index = u8::try_from(day_position)
                .map_err(|_| ROUTINE_CORRUPT_MESSAGE.to_string())?;
            for exercise in &day.exercises {
                let normalized_name = normalize_exercise_name(&exercise.name)
                    .map_err(|err| err.to_string())?;
                let last = last_loads.get(&normalized_name).map(|(kg, date)| LastLoadDto {
                    kg: *kg,
                    date: date.clone(),
                });
                exercise_last_loads.push(ExerciseLastLoadDto {
                    day_index,
                    exercise_name: exercise.name.clone(),
                    normalized_name,
                    last,
                });
            }
        }
    }
    Ok(RoutineLogDto {
        date: date.to_string(),
        logs,
        last_loads: exercise_last_loads,
    })
}

/// Normalized and validated routine preferences, mapped to a typed payload error.
pub fn validate_routine_preferences(
    preferences: &RoutinePreferences,
) -> Result<RoutinePreferences, AnalyzeError> {
    let normalized = preferences.normalized();
    normalized
        .validate()
        .map_err(|err| AnalyzeError::new("validation", err.to_string()))?;
    Ok(normalized)
}

/// Converts a stored routine read into UI state; corrupt rows become a Spanish notice.
pub fn map_stored_routine_result(
    result: Result<Option<RoutineRecord>, StoreError>,
) -> Result<(Option<RoutineRecord>, Option<String>), String> {
    match result {
        Ok(record) => Ok((record, None)),
        Err(StoreError::CorruptRoutine(_)) | Err(StoreError::Routine(_)) => Ok((
            None,
            Some(ROUTINE_CORRUPT_MESSAGE.to_string()),
        )),
        Err(other) => Err(format!("No pude acceder al registro local: {other}")),
    }
}

/// Pure routine screen state: saved record, preferences, corrupt notice and guards.
pub fn build_routine_state(
    today: &str,
    load_result: Result<Option<RoutineRecord>, StoreError>,
    api_key: Option<&str>,
    profile: Option<Profile>,
    measurements: Vec<Measurement>,
) -> Result<RoutineStateDto, String> {
    if !is_valid_date(today) {
        return Err("Fecha inválida.".into());
    }
    let (record, corrupt_message) = map_stored_routine_result(load_result)?;
    let overview = build_plan_overview(profile, measurements, today, DEFAULT_GOAL_KCAL);
    let can_generate = overview.profile.is_some()
        && overview.latest_measurement.is_some()
        && overview.plan.is_some();
    let preferences = record
        .as_ref()
        .map(|record| record.preferences.normalized())
        .unwrap_or_default();
    Ok(RoutineStateDto {
        record,
        preferences,
        corrupt_message,
        has_api_key: is_configured_key(api_key),
        can_generate,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoutineGeneration {
    pub request: RoutineRequest,
    pub api_key: String,
    pub model: String,
}

/// Builds the planner request from the stored plan context and settings.
pub fn build_routine_generation(
    today: &str,
    profile: Option<Profile>,
    measurements: Vec<Measurement>,
    api_key: Option<&str>,
    model: Option<&str>,
    preferences: &RoutinePreferences,
) -> Result<RoutineGeneration, AnalyzeError> {
    if !is_valid_date(today) {
        return Err(AnalyzeError::new("validation", "Fecha inválida."));
    }
    let preferences = validate_routine_preferences(preferences)?;
    if !is_configured_key(api_key) {
        return Err(AnalyzeError::new(
            "missingKey",
            ROUTINE_MISSING_KEY_MESSAGE,
        ));
    }
    let api_key = api_key.map(str::trim).unwrap_or_default().to_string();
    let overview = build_plan_overview(profile, measurements, today, DEFAULT_GOAL_KCAL);
    let (Some(profile), Some(latest), Some(plan)) = (
        overview.profile,
        overview.latest_measurement,
        overview.plan,
    ) else {
        return Err(AnalyzeError::new(
            "missingPlan",
            ROUTINE_MISSING_PLAN_MESSAGE,
        ));
    };
    Ok(RoutineGeneration {
        request: RoutineRequest {
            today: today.to_string(),
            profile,
            latest,
            plan,
            progress: overview.progress,
            preferences,
        },
        api_key,
        model: stored_model(model),
    })
}

/// Wraps a validated routine with the preferences and local date before persisting it.
pub fn build_routine_record(
    routine: Routine,
    preferences: &RoutinePreferences,
    today: &str,
) -> Result<RoutineRecord, AnalyzeError> {
    let preferences = preferences.normalized();
    if routine.days.len() != usize::from(preferences.days_per_week) {
        return Err(AnalyzeError::new(
            "badResponse",
            "La rutina no coincide con los días por semana elegidos.",
        ));
    }
    if !is_valid_date(today) {
        return Err(AnalyzeError::new("validation", "Fecha inválida."));
    }
    let record = RoutineRecord {
        routine: routine.normalized(),
        preferences,
        generated_at: today.to_string(),
    }
    .normalized();
    record
        .validate()
        .map_err(|err| AnalyzeError::new("badResponse", err.to_string()))?;
    Ok(record)
}

pub const ROUTINE_CONFLICT_MESSAGE: &str =
    "Tu rutina guardada cambió mientras veías el borrador. Vuelve a abrir Rutina e inténtalo de nuevo.";

/// Validates a routine to persist and rejects stale drafts whose saved baseline changed.
pub fn validate_routine_apply(
    record: RoutineRecord,
    expected_current: Option<&RoutineRecord>,
    current: Option<&RoutineRecord>,
) -> Result<RoutineRecord, AnalyzeError> {
    let record = record.normalized();
    record
        .validate()
        .map_err(|err| AnalyzeError::new("validation", err.to_string()))?;
    let expected = expected_current.map(RoutineRecord::normalized);
    let current = current.map(RoutineRecord::normalized);
    if expected != current {
        return Err(AnalyzeError::new("validation", ROUTINE_CONFLICT_MESSAGE));
    }
    Ok(record)
}

/// Maps planner failures to the same kinds the meal analyzer exposes.
pub fn map_routine_error(err: RecognizeError) -> AnalyzeError {
    map_recognize_error(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calorias_core::domain::Nutrients;

    fn n(kcal: f64, p: f64, c: f64, f: f64) -> Nutrients {
        Nutrients {
            kcal,
            protein_g: p,
            carbs_g: c,
            fat_g: f,
        }
    }

    #[test]
    fn data_url_decodes_image_bytes_and_mime() {
        let (bytes, mime) =
            parse_image_data_url("data:image/jpeg;base64,YWJj").unwrap();
        assert_eq!(bytes, b"abc");
        assert_eq!(mime, "image/jpeg");
    }

    #[test]
    fn data_url_normalizes_jpg_and_rejects_bad_input() {
        let (_, mime) = parse_image_data_url("data:image/jpg;base64,YWJj").unwrap();
        assert_eq!(mime, "image/jpeg");
        for bad in [
            "",
            "YWJj",
            "data:image/jpeg;base64",
            "data:text/plain;base64,YWJj",
            "data:image/jpeg;base64,***",
        ] {
            let err = parse_image_data_url(bad).unwrap_err();
            assert_eq!(err.kind, "badResponse", "input: {bad}");
        }
    }

    #[test]
    fn text_description_is_trimmed_and_required() {
        assert_eq!(
            normalize_text_description("  Batido de frutos rojos \n").unwrap(),
            "Batido de frutos rojos"
        );
        for blank in ["", "   ", "\n\t"] {
            let err = normalize_text_description(blank).unwrap_err();
            assert_eq!(err.kind, "badResponse");
            assert_eq!(err.message, "meal description is empty");
        }
    }

    #[test]
    fn compressed_jpeg_data_url_passes_photo_validation() {
        let data = "data:image/jpeg;base64,YWJj";
        assert!(validate_photo_data_url(data));
        let (bytes, mime) = parse_image_data_url(data).unwrap();
        assert_eq!(bytes, b"abc");
        assert_eq!(mime, "image/jpeg");
    }

    #[test]
    fn recognize_errors_map_to_distinct_kinds() {
        let network = map_recognize_error(RecognizeError::Network("offline".into()));
        assert_eq!(network.kind, "network");
        assert_eq!(network.message, "offline");

        let api = map_recognize_error(RecognizeError::Api(
            "HTTP 400: API key not valid".into(),
        ));
        assert_eq!(api.kind, "api");
        assert_eq!(api.message, "HTTP 400: API key not valid");

        let bad = map_recognize_error(RecognizeError::BadResponse("nope".into()));
        assert_eq!(bad.kind, "badResponse");
        assert_eq!(bad.message, "nope");
    }

    #[test]
    fn date_shape_is_validated() {
        assert!(is_valid_date("2026-12-18"));
        assert!(is_valid_date("2024-02-29"));
        assert!(!is_valid_date(""));
        assert!(!is_valid_date("2026-1-1"));
        assert!(!is_valid_date("2026-13-01"));
        assert!(!is_valid_date("2026-00-10"));
        assert!(!is_valid_date("2026-12-32"));
        assert!(!is_valid_date("abcd-ef-gh"));
        assert!(!is_valid_date("2026/12/18"));
    }

    #[test]
    fn stored_goal_falls_back_to_default() {
        assert_eq!(parse_stored_goal(None), DEFAULT_GOAL_KCAL);
        assert_eq!(parse_stored_goal(Some("1800")), 1800.0);
        assert_eq!(parse_stored_goal(Some("2200.5")), 2200.5);
        assert_eq!(parse_stored_goal(Some("0")), DEFAULT_GOAL_KCAL);
        assert_eq!(parse_stored_goal(Some("-5")), DEFAULT_GOAL_KCAL);
        assert_eq!(parse_stored_goal(Some("abc")), DEFAULT_GOAL_KCAL);
        assert_eq!(parse_stored_goal(Some("NaN")), DEFAULT_GOAL_KCAL);
    }

    #[test]
    fn stored_model_is_trimmed_with_default_and_migrates_legacy_default() {
        assert_eq!(stored_model(None), DEFAULT_MODEL);
        assert_eq!(stored_model(Some("")), DEFAULT_MODEL);
        assert_eq!(stored_model(Some("   ")), DEFAULT_MODEL);
        assert_eq!(stored_model(Some(" gemini-3.8-flash ")), DEFAULT_MODEL);
        assert_eq!(stored_model(Some(" gemini-3.5-flash-lite ")), "gemini-3.5-flash-lite");
        assert_eq!(stored_model(Some(" custom-model ")), "custom-model");
    }

    #[test]
    fn api_key_presence_ignores_whitespace() {
        assert!(!is_configured_key(None));
        assert!(!is_configured_key(Some("")));
        assert!(!is_configured_key(Some("   ")));
        assert!(is_configured_key(Some("AIza-secret")));
    }

    #[test]
    fn settings_are_validated_at_the_boundary() {
        assert_eq!(
            validate_settings(Some(2000.0), " gemini-3.8-flash "),
            Ok("gemini-3.8-flash".into())
        );
        assert_eq!(validate_settings(None, "m"), Ok("m".into()));
        assert!(validate_settings(Some(0.0), "m").is_err());
        assert!(validate_settings(Some(-10.0), "m").is_err());
        assert!(validate_settings(Some(f64::NAN), "m").is_err());
        assert!(validate_settings(Some(f64::INFINITY), "m").is_err());
        assert!(validate_settings(Some(200_000.0), "m").is_err());
        assert!(validate_settings(Some(2000.0), "   ").is_err());
        assert!(validate_settings(None, "   ").is_err());
    }

    fn plan_profile() -> Profile {
        use calorias_core::plan::{ActivityLevel, Goal, Sex};
        Profile {
            sex: Sex::Male,
            birth_date: "1996-01-01".into(),
            height_cm: 180.0,
            activity_level: ActivityLevel::Moderate,
            goal: Goal::Lose,
            pace_kg_per_week: 0.5,
            target_weight_kg: Some(75.0),
        }
    }

    fn plan_measurement(date: &str, weight_kg: f64) -> Measurement {
        Measurement {
            date: date.into(),
            weight_kg,
            waist_cm: Some(90.0),
            neck_cm: Some(38.0),
            hip_cm: None,
        }
    }

    #[test]
    fn overview_computes_plan_only_with_profile_and_measurement() {
        let profile = plan_profile();
        let measurement = plan_measurement("2026-01-01", 80.0);

        let empty = build_plan_overview(None, vec![], "2026-01-01", 2000.0);
        assert!(empty.plan.is_none());
        assert!(empty.progress.is_none());
        assert_eq!(empty.latest_measurement, None);
        assert_eq!(empty.fallback_goal_kcal, 2000.0);

        let profile_only = build_plan_overview(Some(profile.clone()), vec![], "2026-01-01", 2000.0);
        assert!(profile_only.plan.is_none());
        assert_eq!(profile_only.profile, Some(profile.clone()));

        let measurement_only =
            build_plan_overview(None, vec![measurement.clone()], "2026-01-01", 1800.0);
        assert!(measurement_only.plan.is_none());
        assert_eq!(measurement_only.latest_measurement, Some(measurement.clone()));

        let overview = build_plan_overview(
            Some(profile),
            vec![measurement.clone()],
            "2026-01-01",
            1800.0,
        );
        let plan = overview.plan.expect("plan should be calculated");
        assert_eq!(plan.target_kcal, 2210.0);
        assert_eq!(overview.latest_measurement, Some(measurement));
        assert_eq!(overview.progress.unwrap().measurements_count, 1);
    }

    #[test]
    fn overview_sorts_measurements_and_progress_uses_chronology() {
        let first = plan_measurement("2026-01-01", 82.0);
        let last = plan_measurement("2026-01-29", 80.0);
        let overview = build_plan_overview(
            Some(plan_profile()),
            vec![last.clone(), first.clone()],
            "2026-01-29",
            2000.0,
        );
        assert_eq!(overview.measurements, vec![first.clone(), last.clone()]);
        assert_eq!(overview.latest_measurement, Some(last));
        let progress = overview.progress.unwrap();
        assert_eq!(progress.first_measurement, first);
        assert!((progress.weight_change_kg + 2.0).abs() < 1e-9);
    }

    #[test]
    fn plan_payload_validation_returns_spanish_errors() {
        let mut profile = plan_profile();
        let measurement = plan_measurement("2026-01-01", 80.0);
        assert!(validate_plan_payload(&profile, &measurement, "2026-01-01").is_ok());

        profile.height_cm = 50.0;
        let err = validate_plan_payload(&profile, &measurement, "2026-01-01").unwrap_err();
        assert_eq!(err, "La estatura debe estar entre 100 y 250 cm");
        profile.height_cm = 180.0;

        let mut bad_measurement = measurement.clone();
        bad_measurement.weight_kg = 10.0;
        let err =
            validate_plan_payload(&profile, &bad_measurement, "2026-01-01").unwrap_err();
        assert_eq!(err, "El peso debe estar entre 30 y 350 kg");

        let mut young = profile.clone();
        young.birth_date = "2020-01-01".into();
        let err = validate_plan_payload(&young, &measurement, "2026-01-01").unwrap_err();
        assert_eq!(err, "La edad debe estar entre 13 y 100 años");

        let err = validate_plan_payload(&profile, &measurement, "2026-13-01").unwrap_err();
        assert_eq!(err, "Fecha inválida.");

        let mut bad_date = measurement.clone();
        bad_date.date = "2026-02-30".into();
        assert!(validate_measurement_payload(&bad_date)
            .unwrap_err()
            .contains("no existe en el calendario"));
    }

    #[test]
    fn effective_goal_prefers_calculated_plan_target() {
        let profile = plan_profile();
        let overview = build_plan_overview(
            Some(profile),
            vec![plan_measurement("2026-01-01", 80.0)],
            "2026-01-01",
            2000.0,
        );
        assert_eq!(
            effective_goal_kcal(2000.0, overview.plan.as_ref()),
            2210.0
        );
        assert_eq!(effective_goal_kcal(2000.0, None), 2000.0);
    }

    #[test]
    fn manual_goal_setting_is_only_kept_without_profile() {
        let profile = plan_profile();
        assert!(should_store_manual_goal(None));
        assert!(!should_store_manual_goal(Some(&profile)));
    }

    #[test]
    fn meal_items_rescale_with_core_and_reject_bad_values() {
        let items = build_meal_items(vec![SaveItemInput {
            name: " Arroz ".into(),
            grams: 150.0,
            original_grams: 100.0,
            nutrients: n(130.0, 2.7, 28.0, 0.3),
        }])
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Arroz");
        assert_eq!(items[0].grams, 150.0);
        assert!((items[0].nutrients.kcal - 195.0).abs() < 1e-9);
        assert!((items[0].nutrients.carbs_g - 42.0).abs() < 1e-9);

        let bad_cases = vec![
            SaveItemInput {
                name: "  ".into(),
                grams: 100.0,
                original_grams: 100.0,
                nutrients: n(100.0, 1.0, 1.0, 1.0),
            },
            SaveItemInput {
                name: "Arroz".into(),
                grams: -1.0,
                original_grams: 100.0,
                nutrients: n(100.0, 1.0, 1.0, 1.0),
            },
            SaveItemInput {
                name: "Arroz".into(),
                grams: 100.0,
                original_grams: 100.0,
                nutrients: n(f64::NAN, 1.0, 1.0, 1.0),
            },
            SaveItemInput {
                name: "Arroz".into(),
                grams: 100.0,
                original_grams: 100.0,
                nutrients: n(100.0, -1.0, 1.0, 1.0),
            },
            SaveItemInput {
                name: "Arroz".into(),
                grams: 100.0,
                original_grams: -5.0,
                nutrients: n(100.0, 1.0, 1.0, 1.0),
            },
        ];
        for bad in bad_cases {
            assert!(build_meal_items(vec![bad]).is_err());
        }
    }

    #[test]
    fn photo_data_url_is_checked_before_persisting() {
        assert!(validate_photo_data_url("data:image/jpeg;base64,YWJj"));
        assert!(!validate_photo_data_url(""));
        assert!(!validate_photo_data_url("data:text/plain;base64,YWJj"));
        assert!(!validate_photo_data_url("https://example.com/a.jpg"));
    }

    fn routine_record_two_days(preferences: RoutinePreferences) -> RoutineRecord {
        use calorias_core::routine::{Exercise, Routine, RoutineDay};
        let day = |label: &str| RoutineDay {
            label: label.into(),
            focus: "Fuerza".into(),
            warmup: Some("5 min movilidad".into()),
            exercises: vec![Exercise {
                name: "Sentadilla".into(),
                sets: 3,
                reps: "8-12".into(),
                rest_seconds: Some(90),
                notes: Some("Técnica primero".into()),
            }],
        };
        RoutineRecord {
            routine: Routine {
                name: "  Fuerza total  ".into(),
                summary: " Dos días ".into(),
                goal: "lose".into(),
                days_per_week: 2,
                days: vec![day("Día 1"), day("Día 2")],
                progression: "Sube carga".into(),
                notes: Some("  Camina 8.000 pasos  ".into()),
            },
            preferences,
            generated_at: "2026-12-18".into(),
        }
    }

    #[test]
    fn routine_state_reports_guards_preferences_and_corrupt_rows() {
        let profile = plan_profile();
        let measurement = plan_measurement("2026-01-01", 80.0);

        let empty = build_routine_state("2026-01-01", Ok(None), None, None, vec![]).unwrap();
        assert_eq!(empty.record, None);
        assert_eq!(empty.preferences, RoutinePreferences::default());
        assert_eq!(empty.corrupt_message, None);
        assert!(!empty.has_api_key);
        assert!(!empty.can_generate);

        let key_only =
            build_routine_state("2026-01-01", Ok(None), Some("  AIza  "), None, vec![]).unwrap();
        assert!(key_only.has_api_key);
        assert!(!key_only.can_generate);

        let profile_only = build_routine_state(
            "2026-01-01",
            Ok(None),
            Some("k"),
            Some(profile.clone()),
            vec![],
        )
        .unwrap();
        assert!(!profile_only.can_generate);

        let measurement_only = build_routine_state(
            "2026-01-01",
            Ok(None),
            Some("k"),
            None,
            vec![measurement.clone()],
        )
        .unwrap();
        assert!(!measurement_only.can_generate);

        let ready = build_routine_state(
            "2026-01-01",
            Ok(None),
            Some("k"),
            Some(profile.clone()),
            vec![measurement.clone()],
        )
        .unwrap();
        assert!(ready.can_generate);

        let prefs = RoutinePreferences {
            days_per_week: 2,
            level: "  advanced ".into(),
            equipment: " dumbbells ".into(),
            limitations: Some("  rodilla  ".into()),
            ..RoutinePreferences::default()
        };
        let record = routine_record_two_days(prefs);
        let loaded = build_routine_state(
            "2026-01-01",
            Ok(Some(record.clone())),
            Some("k"),
            Some(profile.clone()),
            vec![measurement.clone()],
        )
        .unwrap();
        assert!(loaded.record.is_some());
        assert_eq!(loaded.preferences.level, "advanced");
        assert_eq!(loaded.preferences.equipment, "dumbbells");
        assert_eq!(loaded.preferences.limitations.as_deref(), Some("rodilla"));
        assert_eq!(loaded.corrupt_message, None);

        let corrupt = build_routine_state(
            "2026-01-01",
            Err(StoreError::CorruptRoutine("bad json".into())),
            Some("k"),
            Some(profile.clone()),
            vec![measurement.clone()],
        )
        .unwrap();
        assert_eq!(corrupt.record, None);
        assert_eq!(corrupt.corrupt_message.as_deref(), Some(ROUTINE_CORRUPT_MESSAGE));
        assert!(corrupt.can_generate);

        let invalid_row = build_routine_state(
            "2026-01-01",
            Err(StoreError::Routine(calorias_core::routine::RoutineError::Invalid(
                "bad".into(),
            ))),
            Some("k"),
            Some(profile.clone()),
            vec![measurement.clone()],
        )
        .unwrap();
        assert_eq!(invalid_row.record, None);
        assert_eq!(invalid_row.corrupt_message.as_deref(), Some(ROUTINE_CORRUPT_MESSAGE));

        let other_err = build_routine_state(
            "2026-01-01",
            Err(StoreError::CorruptProfile("nope".into())),
            Some("k"),
            Some(profile),
            vec![measurement],
        )
        .unwrap_err();
        assert!(other_err.contains("No pude acceder al registro local"));

        let bad_date = build_routine_state("2026-13-01", Ok(None), None, None, vec![]).unwrap_err();
        assert_eq!(bad_date, "Fecha inválida.");
    }

    #[test]
    fn routine_generation_builds_request_and_guards_context() {
        let profile = plan_profile();
        let measurement = plan_measurement("2026-01-01", 80.0);
        let prefs = RoutinePreferences {
            days_per_week: 2,
            level: "  advanced ".into(),
            equipment: " dumbbells ".into(),
            limitations: Some("  dolor de rodilla  ".into()),
            ..RoutinePreferences::default()
        };

        let generation = build_routine_generation(
            "2026-01-01",
            Some(profile.clone()),
            vec![measurement.clone()],
            Some("  AIza-key  "),
            None,
            &prefs,
        )
        .unwrap();
        assert_eq!(generation.api_key, "AIza-key");
        assert_eq!(generation.model, DEFAULT_MODEL);
        assert_eq!(generation.request.today, "2026-01-01");
        assert_eq!(generation.request.profile, profile);
        assert_eq!(generation.request.latest, measurement);
        assert_eq!(
            generation.request.plan.target_kcal,
            calculate_plan(&profile, &measurement, "2026-01-01").unwrap().target_kcal
        );
        assert!(generation.request.progress.is_some());
        assert_eq!(generation.request.preferences.level, "advanced");
        assert_eq!(generation.request.preferences.equipment, "dumbbells");
        assert_eq!(
            generation.request.preferences.limitations.as_deref(),
            Some("dolor de rodilla")
        );

        let custom_model = build_routine_generation(
            "2026-01-01",
            Some(profile.clone()),
            vec![measurement.clone()],
            Some("k"),
            Some(" gemini-3.8-flash "),
            &RoutinePreferences::default(),
        )
        .unwrap();
        assert_eq!(custom_model.model, DEFAULT_MODEL);
        let legacy_other = build_routine_generation(
            "2026-01-01",
            Some(profile.clone()),
            vec![measurement.clone()],
            Some("k"),
            Some(" custom-model "),
            &RoutinePreferences::default(),
        )
        .unwrap();
        assert_eq!(legacy_other.model, "custom-model");

        let bad_date = build_routine_generation(
            "bad",
            Some(profile.clone()),
            vec![measurement.clone()],
            Some("k"),
            None,
            &RoutinePreferences::default(),
        )
        .unwrap_err();
        assert_eq!(bad_date.kind, "validation");
        assert_eq!(bad_date.message, "Fecha inválida.");

        let bad_prefs = RoutinePreferences {
            days_per_week: 1,
            ..RoutinePreferences::default()
        };
        let validation = build_routine_generation(
            "2026-01-01",
            Some(profile.clone()),
            vec![measurement.clone()],
            Some("k"),
            None,
            &bad_prefs,
        )
        .unwrap_err();
        assert_eq!(validation.kind, "validation");
        assert_eq!(validation.message, "Los días por semana deben estar entre 2 y 6");

        let hostile_prefs = RoutinePreferences {
            limitations: Some("x".repeat(501)),
            ..RoutinePreferences::default()
        };
        let too_long = build_routine_generation(
            "2026-01-01",
            Some(profile.clone()),
            vec![measurement.clone()],
            Some("k"),
            None,
            &hostile_prefs,
        )
        .unwrap_err();
        assert_eq!(too_long.kind, "validation");
        assert_eq!(too_long.message, "El texto de limitaciones no puede superar 500 caracteres");

        for key in [None, Some(""), Some("   ")] {
            let missing_key = build_routine_generation(
                "2026-01-01",
                Some(profile.clone()),
                vec![measurement.clone()],
                key,
                None,
                &RoutinePreferences::default(),
            )
            .unwrap_err();
            assert_eq!(missing_key.kind, "missingKey");
            assert_eq!(missing_key.message, ROUTINE_MISSING_KEY_MESSAGE);
        }

        let no_profile = build_routine_generation(
            "2026-01-01",
            None,
            vec![measurement.clone()],
            Some("k"),
            None,
            &RoutinePreferences::default(),
        )
        .unwrap_err();
        assert_eq!(no_profile.kind, "missingPlan");
        assert_eq!(no_profile.message, ROUTINE_MISSING_PLAN_MESSAGE);

        let no_measurement = build_routine_generation(
            "2026-01-01",
            Some(profile.clone()),
            vec![],
            Some("k"),
            None,
            &RoutinePreferences::default(),
        )
        .unwrap_err();
        assert_eq!(no_measurement.kind, "missingPlan");

        let invalid_measurement = build_routine_generation(
            "2026-01-01",
            Some(profile),
            vec![plan_measurement("2026-01-01", 10.0)],
            Some("k"),
            None,
            &RoutinePreferences::default(),
        )
        .unwrap_err();
        assert_eq!(invalid_measurement.kind, "missingPlan");
    }

    #[test]
    fn routine_record_and_error_mapping_keep_contract() {
        let routine = routine_record_two_days(RoutinePreferences::default()).routine;
        let prefs = RoutinePreferences {
            days_per_week: 2,
            level: "  intermediate ".into(),
            limitations: Some("   ".into()),
            ..RoutinePreferences::default()
        };

        let record = build_routine_record(routine.clone(), &prefs, "2026-12-18").unwrap();
        assert_eq!(record.routine.name, "Fuerza total");
        assert_eq!(record.routine.summary, "Dos días");
        assert_eq!(record.routine.notes.as_deref(), Some("Camina 8.000 pasos"));
        assert_eq!(record.preferences.level, "intermediate");
        assert_eq!(record.preferences.limitations, None);
        assert_eq!(record.generated_at, "2026-12-18");
        assert!(record.validate().is_ok());

        let mismatch = build_routine_record(
            routine.clone(),
            &RoutinePreferences::default(),
            "2026-12-18",
        )
        .unwrap_err();
        assert_eq!(mismatch.kind, "badResponse");
        assert_eq!(
            mismatch.message,
            "La rutina no coincide con los días por semana elegidos."
        );

        let mut invalid_routine = routine.clone();
        invalid_routine.name = "   ".into();
        let invalid = build_routine_record(invalid_routine, &prefs, "2026-12-18").unwrap_err();
        assert_eq!(invalid.kind, "badResponse");
        assert!(invalid.message.contains("El nombre no puede estar vacío"));

        let bad_date = build_routine_record(routine, &prefs, "2026-02-30").unwrap_err();
        assert_eq!(bad_date.kind, "validation");
        assert_eq!(bad_date.message, "Fecha inválida.");

        let network = map_routine_error(RecognizeError::Network("timeout".into()));
        assert_eq!(network.kind, "network");
        assert_eq!(network.message, "timeout");
        let api = map_routine_error(RecognizeError::Api("HTTP 400: API key not valid".into()));
        assert_eq!(api.kind, "api");
        assert_eq!(api.message, "HTTP 400: API key not valid");
        let bad = map_routine_error(RecognizeError::BadResponse("no candidate text".into()));
        assert_eq!(bad.kind, "badResponse");
        assert_eq!(bad.message, "no candidate text");

        let valid_prefs = RoutinePreferences {
            level: " beginner ".into(),
            equipment: " home ".into(),
            limitations: Some("  lesión leve  ".into()),
            ..RoutinePreferences::default()
        };
        let normalized = validate_routine_preferences(&valid_prefs).unwrap();
        assert_eq!(normalized.level, "beginner");
        assert_eq!(normalized.equipment, "home");
        assert_eq!(normalized.limitations.as_deref(), Some("lesión leve"));

        let control = RoutinePreferences {
            limitations: Some("dolor\u{0007}".into()),
            ..RoutinePreferences::default()
        };
        let err = validate_routine_preferences(&control).unwrap_err();
        assert_eq!(err.kind, "validation");
        assert_eq!(err.message, "El texto de limitaciones contiene caracteres no permitidos");

        let bad_level = RoutinePreferences {
            level: "BEGINNER".into(),
            ..RoutinePreferences::default()
        };
        let err = validate_routine_preferences(&bad_level).unwrap_err();
        assert_eq!(err.kind, "validation");
        assert_eq!(err.message, "El nivel debe ser beginner, intermediate o advanced");
    }
    #[test]
    fn routine_apply_validates_strictly_and_rejects_hostile_drafts() {
        use calorias_core::routine::{Exercise, RoutineRecord};

        let prefs = RoutinePreferences::default();
        let record = routine_record_two_days(prefs);
        let normalized = validate_routine_apply(record.clone(), None, None).unwrap();
        assert_eq!(normalized.routine.name, "Fuerza total");
        assert_eq!(normalized.routine.summary, "Dos días");
        assert_eq!(normalized.routine.notes.as_deref(), Some("Camina 8.000 pasos"));
        assert_eq!(normalized.generated_at, "2026-12-18");

        let mut empty_exercises = record.clone();
        empty_exercises.routine.days[0].exercises.clear();
        let err = validate_routine_apply(empty_exercises, None, None).unwrap_err();
        assert_eq!(err.kind, "validation");
        assert!(err.message.contains("entre 1 y 20 ejercicios"));

        let mut too_many_exercises = record.clone();
        too_many_exercises.routine.days[0].exercises = vec![
            Exercise {
                name: "Sentadilla".into(),
                sets: 3,
                reps: "8-12".into(),
                rest_seconds: Some(90),
                notes: None,
            };
            21
        ];
        assert!(validate_routine_apply(too_many_exercises, None, None).is_err());

        let mut huge_summary = record.clone();
        huge_summary.routine.summary = "x".repeat(601);
        assert!(validate_routine_apply(huge_summary, None, None).is_err());

        let mut huge_limitations = record.clone();
        huge_limitations.preferences.limitations = Some("x".repeat(501));
        assert!(validate_routine_apply(huge_limitations, None, None).is_err());

        let mut too_many_days = record.clone();
        too_many_days.routine.days_per_week = 8;
        too_many_days.routine.days = vec![record.routine.days[0].clone(); 8];
        assert!(validate_routine_apply(too_many_days, None, None).is_err());

        let mut bad_prefs_days = record.clone();
        bad_prefs_days.preferences.days_per_week = 7;
        assert!(validate_routine_apply(bad_prefs_days, None, None).is_err());

        let mut bad_date = record.clone();
        bad_date.generated_at = "2026-02-30".into();
        assert!(validate_routine_apply(bad_date, None, None).is_err());

        let mut control = record.clone();
        control.preferences.limitations = Some("dolor\u{0007}".into());
        assert!(validate_routine_apply(control, None, None).is_err());

        assert!(serde_json::from_str::<RoutineRecord>("{not json").is_err());
        assert!(serde_json::from_str::<RoutineRecord>("{\"routine\":{}}").is_err());
    }

    #[test]
    fn routine_apply_keeps_saved_intact_on_stale_draft_and_double_tap() {
        use calorias_core::adapters::sqlite::MealLog;

        let mut log = MealLog::open_in_memory().unwrap();
        let old = routine_record_two_days(RoutinePreferences::default()).normalized();
        log.save_routine(&old).unwrap();

        // A failed generation or invalid draft never touches the saved routine.
        let mut invalid = old.clone();
        invalid.routine.name = "   ".into();
        let err = validate_routine_apply(invalid, Some(&old), Some(&old)).unwrap_err();
        assert_eq!(err.kind, "validation");
        assert_eq!(log.load_routine().unwrap(), Some(old.clone()));

        let mut newer = old.clone();
        newer.routine.name = "Cambiada".into();
        newer.routine.summary = "Rutina guardada más nueva".into();
        newer.generated_at = "2026-12-20".into();
        log.save_routine(&newer).unwrap();

        let mut stale = old.clone();
        stale.routine.name = "Borrador viejo".into();
        stale.generated_at = "2026-12-21".into();
        let current = log.load_routine().unwrap();
        let err = validate_routine_apply(stale.clone(), Some(&old), current.as_ref()).unwrap_err();
        assert_eq!(err.kind, "validation");
        assert_eq!(err.message, ROUTINE_CONFLICT_MESSAGE);
        assert_eq!(log.load_routine().unwrap(), Some(newer.clone()));

        // First apply succeeds; a fast double tap repeats the same baseline and is rejected.
        let applied = validate_routine_apply(stale.clone(), Some(&newer), current.as_ref()).unwrap();
        log.save_routine(&applied).unwrap();
        let current = log.load_routine().unwrap();
        let err = validate_routine_apply(stale, Some(&newer), current.as_ref()).unwrap_err();
        assert_eq!(err.message, ROUTINE_CONFLICT_MESSAGE);
        assert_eq!(log.load_routine().unwrap(), Some(applied.clone()));

        // Creating directly from scratch: first tap saves, second tap with no baseline conflicts.
        let mut fresh = MealLog::open_in_memory().unwrap();
        let created = validate_routine_apply(old.clone(), None, None).unwrap();
        fresh.save_routine(&created).unwrap();
        let current = fresh.load_routine().unwrap();
        let err = validate_routine_apply(old, None, current.as_ref()).unwrap_err();
        assert_eq!(err.message, ROUTINE_CONFLICT_MESSAGE);
        assert_eq!(fresh.load_routine().unwrap(), Some(created));
    }


    #[test]
    fn routine_log_state_combines_logs_and_last_loads_of_every_exercise() {
        use calorias_core::routine_log::ExerciseLog;
        use std::collections::HashMap;

        let prefs = RoutinePreferences {
            days_per_week: 2,
            ..RoutinePreferences::default()
        };
        let mut record = routine_record_two_days(prefs);
        record.routine.days[1].exercises[0].name = "  Press de banca con barra ".into();
        record.routine.days[0].exercises[0].name = "Sentadilla".into();

        let mut last = HashMap::new();
        last.insert(
            "sentadilla".to_string(),
            (80.0, "2026-12-15".to_string()),
        );
        last.insert(
            "press de banca con barra".to_string(),
            (50.0, "2026-12-10".to_string()),
        );
        let logs = vec![
            ExerciseLog {
                date: "2026-12-18".into(),
                day_index: 0,
                exercise_name: "sentadilla".into(),
                kg: Some(82.5),
                sets_mask: 0b111,
            },
            ExerciseLog {
                date: "2026-12-18".into(),
                day_index: 1,
                exercise_name: "press de banca con barra".into(),
                kg: None,
                sets_mask: 0,
            },
        ];

        let state =
            build_routine_log_state("2026-12-18", Some(&record), logs.clone(), &last).unwrap();
        assert_eq!(state.date, "2026-12-18");
        assert_eq!(state.logs, logs);
        assert_eq!(state.last_loads.len(), 2);
        assert_eq!(state.last_loads[0].day_index, 0);
        assert_eq!(state.last_loads[0].exercise_name, "Sentadilla");
        assert_eq!(state.last_loads[0].normalized_name, "sentadilla");
        assert_eq!(
            state.last_loads[0].last,
            Some(LastLoadDto {
                kg: 80.0,
                date: "2026-12-15".into()
            })
        );
        assert_eq!(state.last_loads[1].day_index, 1);
        assert_eq!(state.last_loads[1].normalized_name, "press de banca con barra");
        assert_eq!(
            state.last_loads[1].last,
            Some(LastLoadDto {
                kg: 50.0,
                date: "2026-12-10".into()
            })
        );
    }

    #[test]
    fn routine_log_state_handles_missing_or_corrupt_routine_and_bad_date() {
        use std::collections::HashMap;

        let empty = build_routine_log_state("2026-12-18", None, vec![], &HashMap::new()).unwrap();
        assert_eq!(empty.date, "2026-12-18");
        assert!(empty.logs.is_empty());
        assert!(empty.last_loads.is_empty());

        let prefs = RoutinePreferences {
            days_per_week: 2,
            ..RoutinePreferences::default()
        };
        let mut corrupt = routine_record_two_days(prefs);
        corrupt.routine.days.clear();
        corrupt.routine.days_per_week = 0;
        let err = build_routine_log_state("2026-12-18", Some(&corrupt), vec![], &HashMap::new())
            .unwrap_err();
        assert_eq!(err, ROUTINE_CORRUPT_MESSAGE);

        for bad_date in ["", "2026-02-29", "2026-13-01", "2026-1-1", "2026-12-18T00:00:00"] {
            assert!(build_routine_log_state(bad_date, None, vec![], &HashMap::new()).is_err());
        }
    }
    fn sample_barcode_product(with_kcal: bool) -> Product {
        Product {
            barcode: "3017620422003".into(),
            name: "Crema de avellanas".into(),
            brand: Some("Marca".into()),
            per_100g: with_kcal.then_some(Nutrients {
                kcal: 539.0,
                protein_g: 6.3,
                carbs_g: 57.5,
                fat_g: 30.9,
            }),
            serving_g: Some(15.0),
            package_g: Some(400.0),
            image_url: None,
        }
    }

    #[test]
    fn barcode_dtos_cover_found_without_nutrition_and_not_found() {
        let found = barcode_dto_from_outcome(LookupOutcome::Found(sample_barcode_product(true)));
        assert_eq!(found.status, "found");
        assert_eq!(found.product.unwrap().name, "Crema de avellanas");
        assert!(!found.from_cache && !found.stale);
        assert_eq!(found.source, "web");

        let without =
            barcode_dto_from_outcome(LookupOutcome::FoundWithoutNutrition(sample_barcode_product(
                false,
            )));
        assert_eq!(without.status, "without_nutrition");
        assert!(without.product.unwrap().per_100g.is_none());

        let none = barcode_dto_from_outcome(LookupOutcome::NotFound);
        assert_eq!(none.status, "not_found");
        assert_eq!(none.product, None);
        assert!(!none.from_cache && !none.stale);
        assert_eq!(none.source, "web");
    }

    #[test]
    fn barcode_cache_only_stores_found_outcomes() {
        let found = LookupOutcome::Found(sample_barcode_product(true));
        assert!(barcode_product_to_cache(&found).is_some());
        let without = LookupOutcome::FoundWithoutNutrition(sample_barcode_product(false));
        assert!(barcode_product_to_cache(&without).is_some());
        assert!(barcode_product_to_cache(&LookupOutcome::NotFound).is_none());
    }

    #[test]
    fn stale_cache_is_used_when_network_fails_and_errors_are_clear() {
        let now = 100_000_000;
        let cached = CachedProduct {
            product: sample_barcode_product(true),
            fetched_at_unix: now - calorias_core::barcode::CACHE_MAX_AGE_SECS - 1,
        };
        assert!(!cached.is_fresh(now));

        let dto = resolve_failed_barcode_lookup(Some(&cached), LookupError::Timeout).unwrap();
        assert_eq!(dto.status, "found");
        assert!(dto.from_cache);
        assert!(dto.stale);
        assert_eq!(dto.source, "cache");
        assert_eq!(dto.product.unwrap().per_100g.unwrap().kcal, 539.0);

        let err = resolve_failed_barcode_lookup(None, LookupError::Network("boom".into()))
            .unwrap_err();
        assert!(err.contains("conectar") && err.contains("internet"), "{err}");
        let err = resolve_failed_barcode_lookup(None, LookupError::Timeout).unwrap_err();
        assert!(err.contains("tardó demasiado"), "{err}");
        let err = resolve_failed_barcode_lookup(None, LookupError::RateLimited).unwrap_err();
        assert!(err.contains("demasiadas consultas"), "{err}");
        let err = resolve_failed_barcode_lookup(None, LookupError::Api(500)).unwrap_err();
        assert!(err.contains("HTTP 500"), "{err}");
        let err = resolve_failed_barcode_lookup(None, LookupError::BadResponse("x".into()))
            .unwrap_err();
        assert!(err.contains("entender"), "{err}");
    }

    #[test]
    fn barcode_input_validation_errors_are_spanish() {
        let ok = parse_barcode_input(" 301-7620-422003 ").unwrap();
        assert_eq!(ok.as_str(), "3017620422003");
        let err = parse_barcode_input("abc").unwrap_err();
        assert!(err.contains("solo puede contener dígitos"), "{err}");
        let err = parse_barcode_input("1234567").unwrap_err();
        assert!(err.contains("8, 12, 13 o 14"), "{err}");
        let err = parse_barcode_input("3017620422004").unwrap_err();
        assert!(err.contains("dígito verificador"), "{err}");
    }


    #[test]
    fn custom_product_validation_rejects_abusive_payloads() {
        let base = || CustomProductInput {
            barcode: "3017620422003".into(),
            name: "Producto".into(),
            brand: Some("Marca".into()),
            per_100g: Some(CustomNutrientsInput {
                kcal: Some(250.0),
                protein_g: Some(10.0),
                carbs_g: Some(30.0),
                fat_g: Some(9.0),
            }),
            serving_g: Some(25.0),
        };
        let product = build_custom_product(base()).unwrap();
        assert_eq!(product.barcode, "3017620422003");
        assert_eq!(product.name, "Producto");
        assert_eq!(product.per_100g.unwrap().kcal, 250.0);

        // Missing kcal (or missing per_100g) is rejected.
        for mutate in [
            |p: &mut CustomProductInput| p.per_100g = None,
            |p: &mut CustomProductInput| p.per_100g.as_mut().unwrap().kcal = None,
            |p: &mut CustomProductInput| p.per_100g.as_mut().unwrap().kcal = Some(f64::NAN),
        ] {
            let mut input = base();
            mutate(&mut input);
            let err = build_custom_product(input).unwrap_err();
            assert!(err.contains("calorías"), "{err}");
        }
        for kcal in [-1.0, 951.0, f64::INFINITY] {
            let mut input = base();
            input.per_100g.as_mut().unwrap().kcal = Some(kcal);
            assert!(build_custom_product(input).unwrap_err().contains("calorías"));
        }
        for macro_value in [-1.0, 101.0, f64::NAN] {
            let mut input = base();
            input.per_100g.as_mut().unwrap().protein_g = Some(macro_value);
            assert!(build_custom_product(input).unwrap_err().contains("macronutrientes"));
        }
        for name in ["", "   ", "mal\u{0007}nombre", "\n"] {
            let mut input = base();
            input.name = name.into();
            assert!(build_custom_product(input).is_err(), "name {name:?} should be rejected");
        }
        let mut input = base();
        input.name = "x".repeat(201);
        assert!(build_custom_product(input).unwrap_err().contains("200"));
        let mut input = base();
        input.name = "x".repeat(200);
        assert!(build_custom_product(input).is_ok());
        let mut input = base();
        input.serving_g = Some(0.0);
        assert!(build_custom_product(input).is_err());
        let mut input = base();
        input.barcode = "no-es-codigo".into();
        assert!(build_custom_product(input).is_err());
        // Optional macros default to zero and invalid brand is sanitized.
        let mut input = base();
        input.per_100g = Some(CustomNutrientsInput { kcal: Some(100.0), ..Default::default() });
        input.brand = Some("  \u{0007} ".into());
        let product = build_custom_product(input).unwrap();
        assert_eq!(product.per_100g.unwrap().protein_g, 0.0);
        assert_eq!(product.brand, None);
    }

    #[test]
    fn manual_product_wins_over_fresh_and_stale_cache() {
        let barcode = Barcode::parse("3017620422003").unwrap();
        let custom_product = sample_barcode_product(true);
        assert_eq!(custom_product.barcode, barcode.as_str());
        let mut cached_product = sample_barcode_product(true);
        cached_product.name = "De caché".into();
        let cached = CachedProduct {
            product: cached_product,
            fetched_at_unix: 1000,
        };
        let dto = resolve_stored_barcode_lookup(Some(custom_product.clone()), Some(&cached), 1001)
            .unwrap();
        assert_eq!(dto.source, "custom");
        assert_eq!(dto.status, "found");
        assert!(!dto.from_cache && !dto.stale);
        assert_eq!(dto.product.unwrap().name, custom_product.name);

        let dto = resolve_stored_barcode_lookup(None, Some(&cached), 1001).unwrap();
        assert_eq!(dto.source, "cache");
        assert!(dto.from_cache && !dto.stale);

        // Stale cache yields None so the web lookup can run; if it fails the stale cache is used.
        assert!(resolve_stored_barcode_lookup(None, Some(&cached), 1000 + 31 * 24 * 60 * 60).is_none());
        assert!(resolve_stored_barcode_lookup(None, None, 1001).is_none());
    }

    #[test]
    fn product_image_data_url_encodes_valid_bytes_and_rejects_corrupt_ones() {
        let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
        let url = product_image_data_url("image/png", &png).unwrap();
        let prefix = "data:image/png;base64,";
        assert!(url.starts_with(prefix));
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(&url[prefix.len()..])
            .unwrap();
        assert_eq!(decoded, png);

        assert!(product_image_data_url("image/jpeg", &png).is_none());
        assert!(product_image_data_url("image/png", b"<html>").is_none());
        assert!(product_image_data_url("text/html", b"<html>").is_none());
        assert!(product_image_data_url("image/png", &[]).is_none());
    }

    #[test]
    fn product_image_selection_prefers_fresh_then_download_then_stale() {
        let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1];
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 2];
        let stale = CachedProductImage {
            mime: "image/png".into(),
            bytes: png.clone(),
            fetched_at_unix: 1_000,
        };
        let now = 1_000 + calorias_core::barcode::CACHE_MAX_AGE_SECS + 10;
        let fresh = CachedProductImage {
            mime: "image/jpeg".into(),
            bytes: jpeg.clone(),
            fetched_at_unix: now - 1,
        };

        // Fresh cache wins even if a download also succeeded.
        let chosen = pick_product_image(Some(&fresh), now, Some(("image/png".into(), png.clone())))
            .unwrap();
        assert_eq!(chosen.0, "image/jpeg");

        // Expired cache plus a successful download uses the download.
        let chosen = pick_product_image(Some(&stale), now, Some(("image/jpeg".into(), jpeg.clone())))
            .unwrap();
        assert_eq!(chosen.0, "image/jpeg");
        assert_eq!(chosen.1, jpeg);

        // Expired cache with network failure (no download) still uses the stale image.
        let chosen = pick_product_image(Some(&stale), now, None).unwrap();
        assert_eq!(chosen.0, "image/png");
        assert_eq!(chosen.1, png);

        // Corrupt downloaded bytes are ignored in favor of the stale cache.
        let chosen = pick_product_image(
            Some(&stale),
            now,
            Some(("image/jpeg".into(), b"<html>".to_vec())),
        )
        .unwrap();
        assert_eq!(chosen.0, "image/png");

        // No cache and failed download yields no photo.
        assert!(pick_product_image(None, now, None).is_none());
    }

    #[test]
    fn custom_products_never_get_a_photo_and_existing_fields_stay() {
        let mut dto = barcode_dto_from_custom(&sample_barcode_product(true));
        let png_url = product_image_data_url(
            "image/png",
            &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1],
        );
        attach_lookup_image(&mut dto, png_url.clone());
        let product = dto.product.unwrap();
        assert_eq!(product.image_data_url, None);
        assert_eq!(product.barcode, "3017620422003");
        assert_eq!(product.name, "Crema de avellanas");
        assert_eq!(product.brand.as_deref(), Some("Marca"));
        assert_eq!(product.per_100g.unwrap().kcal, 539.0);
        assert_eq!(product.serving_g, Some(15.0));
        assert_eq!(product.package_g, Some(400.0));

        let mut web = barcode_dto_from_outcome(LookupOutcome::Found(sample_barcode_product(true)));
        attach_lookup_image(&mut web, png_url.clone());
        assert_eq!(web.product.unwrap().image_data_url, png_url);

        // Non-image data URLs are dropped.
        let mut web = barcode_dto_from_outcome(LookupOutcome::Found(sample_barcode_product(true)));
        attach_lookup_image(&mut web, Some("https://evil.com/a.jpg".into()));
        assert_eq!(web.product.unwrap().image_data_url, None);
    }

}
