mod backend;
mod installer;
mod models;
mod stt;
mod telemetry;
mod updater;
mod widget;
mod widget_plugin;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use calorias_core::adapters::gemini::{GeminiRecognizer, LabelReading};
use calorias_core::adapters::openfoodfacts::OpenFoodFactsLookup;
use calorias_core::adapters::sqlite::MealLog;
use calorias_core::barcode::{ProductLookup, CachedProductImage};
use calorias_core::product_image::{fetch_product_image, is_valid_product_image_url};
use calorias_core::barcode_decode::{DecodeError, decode_barcode_image as decode_barcode_bytes};
use calorias_core::domain::{FoodItem, Meal, Nutrients};
use calorias_core::plan::{Measurement, Profile};
use calorias_core::recognition::FoodRecognizer;
use calorias_core::routine::{RoutinePlanner, RoutinePreferences, RoutineRecord};
use calorias_core::routine_log::ExerciseLog;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{Manager, State};

use backend::{
    AnalyzeError, BarcodeLookupDto, CustomProductInput, PlanOverviewDto, RoutineLogDto,
    attach_lookup_image, product_image_data_url,
    RoutineStateDto, SaveItemInput, barcode_dto_from_custom, barcode_dto_from_outcome,
    barcode_product_to_cache, build_custom_product, build_meal_items, build_plan_overview,
    build_routine_generation, build_routine_log_state, build_routine_record, build_routine_state,
    effective_goal_kcal, is_configured_key, is_valid_date, map_recognize_error, map_routine_error,
    normalize_text_description, parse_barcode_input, parse_image_data_url, parse_stored_goal,
    resolve_failed_barcode_lookup, resolve_stored_barcode_lookup, should_store_manual_goal,
    stored_model, validate_measurement_payload, validate_photo_data_url, validate_plan_payload,
    validate_settings,
};

struct AppState {
    log: Mutex<MealLog>,
    photos_dir: PathBuf,
    data_dir: PathBuf,
}

#[derive(Deserialize)]
struct LoadTodayPayload {
    date: String,
}

#[derive(Deserialize)]
struct AnalyzePayload {
    data_url: String,
}

#[derive(Deserialize)]
struct AnalyzeTextPayload {
    description: String,
}

#[derive(Deserialize)]
struct SaveSettingsPayload {
    #[serde(default)]
    goal_kcal: Option<f64>,
    api_key: String,
    model: String,
}

#[derive(Deserialize)]
struct LoadPlanOverviewPayload {
    date: String,
}

#[derive(Deserialize)]
struct SavePlanPayload {
    profile: Profile,
    measurement: Measurement,
    today: String,
}

#[derive(Deserialize)]
struct SaveMeasurementPayload {
    measurement: Measurement,
    today: String,
}

#[derive(Deserialize)]
struct SaveMealPayload {
    date: String,
    eaten_at_unix: i64,
    photo: Option<String>,
    items: Vec<SaveItemInput>,
}

#[derive(Deserialize)]
struct DeleteMealPayload {
    id: i64,
}

#[derive(Deserialize)]
struct LoadRoutinePayload {
    date: String,
}

#[derive(Deserialize)]
struct GenerateRoutinePayload {
    today: String,
    preferences: RoutinePreferences,
}

#[derive(Deserialize)]
struct SaveRoutinePayload {
    record: RoutineRecord,
    #[serde(default)]
    expected_current: Option<RoutineRecord>,
}

#[derive(Deserialize)]
struct LoadRoutineLogPayload {
    date: String,
}

#[derive(Deserialize)]
struct LookupBarcodePayload {
    barcode: String,
}

#[derive(Deserialize)]
struct DeleteCustomProductPayload {
    barcode: String,
}

#[derive(Deserialize)]
struct SaveExerciseLogPayload {
    date: String,
    day_index: u8,
    exercise_name: String,
    #[serde(default)]
    kg: Option<f64>,
    sets_mask: u16,
}

#[derive(Serialize)]
struct TodayDto {
    date: String,
    goal_kcal: f64,
    consumed: Nutrients,
    remaining_kcal: f64,
    has_api_key: bool,
    has_plan: bool,
    model: String,
    meals: Vec<MealDto>,
}

#[derive(Serialize)]
struct MealDto {
    id: i64,
    eaten_at_unix: i64,
    photo: Option<String>,
    items: Vec<FoodItem>,
    totals: Nutrients,
}

#[derive(Serialize)]
struct SettingsDto {
    goal_kcal: f64,
    api_key: String,
    model: String,
}

fn lock_err() -> String {
    "No pude acceder al registro local.".to_string()
}

fn store_err(err: impl std::fmt::Display) -> String {
    format!("No pude acceder al registro local: {err}")
}

fn persist_widget_summary(data_dir: &std::path::Path, summary: Option<widget::WidgetSummary>) {
    if let Some(summary) = summary {
        let _ = widget::write_summary(data_dir, &summary);
    }
}

fn today_widget_summary(log: &MealLog) -> Option<widget::WidgetSummary> {
    let date = widget::current_local_ymd()?;
    widget::summary_for_log(log, &date, widget::now_unix_secs()).ok()
}

#[tauri::command]
fn load_today(state: State<'_, AppState>, payload: LoadTodayPayload) -> Result<TodayDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let (dto, widget_summary) = {
        let log = state.log.lock().map_err(|_| lock_err())?;
        let fallback_goal = parse_stored_goal(
            log.get_setting("goal_kcal").map_err(store_err)?.as_deref(),
        );
        let profile = log.load_profile().ok().flatten();
        let measurements = log.list_measurements().map_err(store_err)?;
        let overview = build_plan_overview(profile, measurements, &payload.date, fallback_goal);
        let goal_kcal = effective_goal_kcal(fallback_goal, overview.plan.as_ref());
        let has_plan = overview.plan.is_some();
        let api_key = log.get_setting("api_key").map_err(store_err)?;
        let model = stored_model(log.get_setting("model").map_err(store_err)?.as_deref());
        let meals = log.meals_on(&payload.date).map_err(store_err)?;
        let summary = log
            .daily_summary(&payload.date, goal_kcal)
            .map_err(store_err)?;
        let consumed_kcal = summary.consumed.kcal;
        let meals = meals
            .into_iter()
            .map(|meal| {
                let id = meal.id.unwrap_or(0);
                let photo =
                    std::fs::read_to_string(state.photos_dir.join(format!("{id}.dataurl"))).ok();
                let totals = meal.totals();
                MealDto {
                    id,
                    eaten_at_unix: meal.eaten_at_unix,
                    photo,
                    items: meal.items,
                    totals,
                }
            })
            .collect();
        let dto = TodayDto {
            date: payload.date.clone(),
            goal_kcal,
            consumed: summary.consumed,
            remaining_kcal: summary.remaining_kcal(),
            has_api_key: is_configured_key(api_key.as_deref()),
            has_plan,
            model,
            meals,
        };
        let widget_summary = Some(widget::build_summary(
            &payload.date,
            goal_kcal,
            consumed_kcal,
            widget::now_unix_secs(),
        ));
        (dto, widget_summary)
    };
    persist_widget_summary(&state.data_dir, widget_summary);
    Ok(dto)
}

#[tauri::command]
fn load_settings(state: State<'_, AppState>) -> Result<SettingsDto, String> {
    let log = state.log.lock().map_err(|_| lock_err())?;
    let goal_kcal = parse_stored_goal(
        log.get_setting("goal_kcal").map_err(store_err)?.as_deref(),
    );
    let api_key = log
        .get_setting("api_key")
        .map_err(store_err)?
        .unwrap_or_default();
    let model = stored_model(log.get_setting("model").map_err(store_err)?.as_deref());
    Ok(SettingsDto {
        goal_kcal,
        api_key,
        model,
    })
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, payload: SaveSettingsPayload) -> Result<(), String> {
    let model = validate_settings(payload.goal_kcal, &payload.model)?;
    let api_key = payload.api_key.trim().to_string();
    let widget_summary = {
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        let profile = log.load_profile().ok().flatten();
        if should_store_manual_goal(profile.as_ref())
            && let Some(goal_kcal) = payload.goal_kcal
        {
            let goal_text = if goal_kcal.fract() == 0.0 {
                format!("{}", goal_kcal.round() as i64)
            } else {
                format!("{goal_kcal}")
            };
            log.set_setting("goal_kcal", &goal_text)
                .map_err(store_err)?;
        }
        log.set_setting("api_key", &api_key).map_err(store_err)?;
        log.set_setting("model", &model).map_err(store_err)?;
        today_widget_summary(&log)
    };
    if let Some(service) = telemetry::global_service() {
        service.set_gemini_key(api_key);
    }
    persist_widget_summary(&state.data_dir, widget_summary);
    Ok(())
}

fn overview_after_write(
    log: &MealLog,
    payload_profile: Option<Profile>,
    today: &str,
) -> Result<PlanOverviewDto, String> {
    let fallback = parse_stored_goal(log.get_setting("goal_kcal").map_err(store_err)?.as_deref());
    let profile = match payload_profile {
        Some(profile) => Some(profile),
        None => log.load_profile().ok().flatten(),
    };
    let measurements = log.list_measurements().map_err(store_err)?;
    Ok(build_plan_overview(profile, measurements, today, fallback))
}

#[tauri::command]
fn load_plan_overview(
    state: State<'_, AppState>,
    payload: LoadPlanOverviewPayload,
) -> Result<PlanOverviewDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let log = state.log.lock().map_err(|_| lock_err())?;
    overview_after_write(&log, None, &payload.date)
}

#[tauri::command]
fn save_plan(
    state: State<'_, AppState>,
    payload: SavePlanPayload,
) -> Result<PlanOverviewDto, String> {
    let started = Instant::now();
    let extra = json!({
        "weight_kg": payload.measurement.weight_kg,
        "height_cm": payload.profile.height_cm,
        "waist_cm": payload.measurement.waist_cm,
        "target_weight_kg": payload.profile.target_weight_kg,
    });
    let result = (|| -> Result<PlanOverviewDto, String> {
        validate_plan_payload(&payload.profile, &payload.measurement, &payload.today)?;
        let SavePlanPayload {
            profile,
            measurement,
            today,
        } = payload;
        let (overview, widget_summary) = {
            let mut log = state.log.lock().map_err(|_| lock_err())?;
            log.save_profile(&profile).map_err(store_err)?;
            log.upsert_measurement(&measurement).map_err(store_err)?;
            let overview = overview_after_write(&log, Some(profile), &today)?;
            let widget_summary = widget::summary_for_log(&log, &today, widget::now_unix_secs()).ok();
            (overview, widget_summary)
        };
        persist_widget_summary(&state.data_dir, widget_summary);
        Ok(overview)
    })();
    let ok = result.is_ok();
    let mut data = json!({"action": "save_plan", "ok": ok, "count": 1});
    if let (true, Some(target)) = (ok, extra.as_object()) {
        for (key, value) in target {
            data[key] = value.clone();
        }
    }
    telemetry::event("action", Some(ok), Some(started.elapsed().as_millis() as u64), data);
    result
}

#[tauri::command]
fn save_measurement(
    state: State<'_, AppState>,
    payload: SaveMeasurementPayload,
) -> Result<PlanOverviewDto, String> {
    let started = Instant::now();
    let extra = json!({
        "weight_kg": payload.measurement.weight_kg,
        "waist_cm": payload.measurement.waist_cm,
        "neck_cm": payload.measurement.neck_cm,
        "hip_cm": payload.measurement.hip_cm,
    });
    let result = (|| -> Result<PlanOverviewDto, String> {
        if !is_valid_date(&payload.today) {
            return Err("Fecha inválida.".into());
        }
        validate_measurement_payload(&payload.measurement)?;
        let (overview, widget_summary) = {
            let mut log = state.log.lock().map_err(|_| lock_err())?;
            log.upsert_measurement(&payload.measurement)
                .map_err(store_err)?;
            let overview = overview_after_write(&log, None, &payload.today)?;
            let widget_summary =
                widget::summary_for_log(&log, &payload.today, widget::now_unix_secs()).ok();
            (overview, widget_summary)
        };
        persist_widget_summary(&state.data_dir, widget_summary);
        Ok(overview)
    })();
    let ok = result.is_ok();
    let mut data = json!({"action": "save_measurement", "ok": ok, "count": 1});
    if let (true, Some(target)) = (ok, extra.as_object()) {
        for (key, value) in target {
            data[key] = value.clone();
        }
    }
    telemetry::event("action", Some(ok), Some(started.elapsed().as_millis() as u64), data);
    result
}

#[tauri::command]
fn load_routine(
    state: State<'_, AppState>,
    payload: LoadRoutinePayload,
) -> Result<RoutineStateDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let log = state.log.lock().map_err(|_| lock_err())?;
    let routine_result = log.load_routine();
    let api_key = log.get_setting("api_key").map_err(store_err)?;
    let profile = log.load_profile().ok().flatten();
    let measurements = log.list_measurements().map_err(store_err)?;
    build_routine_state(
        &payload.date,
        routine_result,
        api_key.as_deref(),
        profile,
        measurements,
    )
}

#[tauri::command]
async fn generate_routine(
    state: State<'_, AppState>,
    payload: GenerateRoutinePayload,
) -> Result<RoutineRecord, AnalyzeError> {
    let generation = {
        let log = state
            .log
            .lock()
            .map_err(|_| AnalyzeError::new("store", lock_err()))?;
        let api_key = log
            .get_setting("api_key")
            .map_err(|err| AnalyzeError::new("store", store_err(err)))?;
        let model = log
            .get_setting("model")
            .map_err(|err| AnalyzeError::new("store", store_err(err)))?;
        let profile = log.load_profile().ok().flatten();
        let measurements = log
            .list_measurements()
            .map_err(|err| AnalyzeError::new("store", store_err(err)))?;
        build_routine_generation(
            &payload.today,
            profile,
            measurements,
            api_key.as_deref(),
            model.as_deref(),
            &payload.preferences,
        )?
    };
    let backend::RoutineGeneration {
        request,
        api_key,
        model,
    } = generation;
    let preferences = request.preferences.clone();
    let today = request.today.clone();
    let observer = Arc::new(telemetry::TelemetryObserver::new(None));
    let recognizer = GeminiRecognizer::with_observer(api_key, model, observer);
    let routine = recognizer
        .generate_routine(&request)
        .await
        .map_err(map_routine_error)?;
    build_routine_record(routine, &preferences, &today)
}

#[tauri::command]
fn save_routine(
    state: State<'_, AppState>,
    payload: SaveRoutinePayload,
) -> Result<RoutineRecord, AnalyzeError> {
    let started = Instant::now();
    let day_count = payload.record.routine.days.len();
    let exercise_count: usize = payload.record.routine.days.iter().map(|d| d.exercises.len()).sum();
    let result = (|| -> Result<RoutineRecord, AnalyzeError> {
        let mut log = state
            .log
            .lock()
            .map_err(|_| AnalyzeError::new("store", lock_err()))?;
        let current = match log.load_routine() {
            Ok(record) => record,
            Err(calorias_core::adapters::sqlite::StoreError::CorruptRoutine(_))
            | Err(calorias_core::adapters::sqlite::StoreError::Routine(_)) => None,
            Err(err) => return Err(AnalyzeError::new("store", store_err(err))),
        };
        let record = backend::validate_routine_apply(
            payload.record,
            payload.expected_current.as_ref(),
            current.as_ref(),
        )?;
        log.save_routine(&record)
            .map_err(|err| AnalyzeError::new("store", store_err(err)))?;
        Ok(record)
    })();
    let ok = result.is_ok();
    telemetry::event(
        "action",
        Some(ok),
        Some(started.elapsed().as_millis() as u64),
        json!({
            "action": "save_routine",
            "ok": ok,
            "count": day_count,
            "days": day_count,
            "exercises": exercise_count,
        }),
    );
    result
}

fn exercise_log_err(err: calorias_core::adapters::sqlite::StoreError) -> String {
    match err {
        calorias_core::adapters::sqlite::StoreError::ExerciseLog(inner) => inner.to_string(),
        other => store_err(other),
    }
}

#[tauri::command]
fn load_routine_log(
    state: State<'_, AppState>,
    payload: LoadRoutineLogPayload,
) -> Result<RoutineLogDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let log = state.log.lock().map_err(|_| lock_err())?;
    let record = match log.load_routine() {
        Ok(record) => record,
        Err(calorias_core::adapters::sqlite::StoreError::CorruptRoutine(_))
        | Err(calorias_core::adapters::sqlite::StoreError::Routine(_)) => None,
        Err(err) => return Err(store_err(err)),
    };
    let logs = log
        .exercise_logs_on(&payload.date)
        .map_err(exercise_log_err)?;
    let names: Vec<String> = record
        .as_ref()
        .map(|record| {
            record
                .routine
                .days
                .iter()
                .flat_map(|day| day.exercises.iter().map(|exercise| exercise.name.clone()))
                .collect()
        })
        .unwrap_or_default();
    let last_loads = log
        .last_loads_before(&names, &payload.date)
        .map_err(exercise_log_err)?;
    build_routine_log_state(&payload.date, record.as_ref(), logs, &last_loads)
}


fn now_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

async fn resolve_product_image_data(
    state: &AppState,
    barcode: &calorias_core::barcode::Barcode,
    image_url: Option<&str>,
) -> Option<String> {
    let now = now_unix_secs();
    let cached = {
        let log = match state.log.lock() {
            Ok(log) => log,
            Err(_) => return None,
        };
        log.cached_product_image(barcode).ok().flatten()
    };
    let is_fresh = cached.as_ref().is_some_and(|image| image.is_fresh(now));
    let mut downloaded = None;
    if !is_fresh
        && let Some(url) = image_url.filter(|url| is_valid_product_image_url(url))
        && let Some((mime, bytes)) = fetch_product_image(url).await
    {
        let image = CachedProductImage {
            mime: mime.clone(),
            bytes: bytes.clone(),
            fetched_at_unix: now_unix_secs(),
        };
        if let Ok(mut log) = state.log.lock() {
            let _ = log.cache_product_image(barcode, &image.mime, &image.bytes, image.fetched_at_unix);
        }
        downloaded = Some((mime, bytes));
    }
    let (mime, bytes) =
        backend::pick_product_image(cached.as_ref(), now, downloaded)?;
    product_image_data_url(&mime, &bytes)
}

fn emit_barcode_event(code: &str, dto: &BarcodeLookupDto, latency_ms: u64, ok: bool) {
    let mut data = json!({
        "code": code,
        "status": dto.status,
        "source": dto.source,
        "from_cache": dto.from_cache,
        "stale": dto.stale,
        "latency_ms": latency_ms,
        "ok": ok,
    });
    if let Some(product) = &dto.product {
        data["product"] = json!({
            "name": product.name,
            "brand": product.brand,
            "kcal_100g": product.per_100g.as_ref().map(|n| n.kcal),
            "serving_g": product.serving_g,
        });
    }
    telemetry::event("barcode", Some(ok), Some(latency_ms), data);
}

fn emit_barcode_error(code: &str, latency_ms: u64) {
    telemetry::event(
        "barcode",
        Some(false),
        Some(latency_ms),
        json!({
            "code": code,
            "status": "error",
            "source": "openfoodfacts",
            "from_cache": false,
            "stale": false,
            "latency_ms": latency_ms,
            "ok": false,
        }),
    );
}

#[tauri::command]
async fn lookup_barcode(
    state: State<'_, AppState>,
    payload: LookupBarcodePayload,
) -> Result<BarcodeLookupDto, String> {
    let started = Instant::now();
    let barcode = parse_barcode_input(&payload.barcode)?;
    let now = now_unix_secs();
    let (custom, cached) = {
        let log = state.log.lock().map_err(|_| lock_err())?;
        (
            log.custom_product(&barcode).map_err(store_err)?,
            log.cached_product(&barcode).map_err(store_err)?,
        )
    };
    if let Some(mut dto) = resolve_stored_barcode_lookup(custom, cached.as_ref(), now) {
        if dto.source != backend::BARCODE_SOURCE_CUSTOM {
            let image_url = cached.as_ref().and_then(|c| c.product.image_url.clone());
            let image = resolve_product_image_data(&state, &barcode, image_url.as_deref()).await;
            attach_lookup_image(&mut dto, image);
        }
        emit_barcode_event(barcode.as_str(), &dto, started.elapsed().as_millis() as u64, true);
        return Ok(dto);
    }
    let lookup = OpenFoodFactsLookup::new();
    match lookup.lookup(&barcode).await {
        Ok(outcome) => {
            let image_url = match &outcome {
                calorias_core::barcode::LookupOutcome::Found(product)
                | calorias_core::barcode::LookupOutcome::FoundWithoutNutrition(product) => {
                    product.image_url.clone()
                }
                calorias_core::barcode::LookupOutcome::NotFound => None,
            };
            if let Some(product) = barcode_product_to_cache(&outcome) {
                let mut log = state.log.lock().map_err(|_| lock_err())?;
                log.cache_product(&product, now_unix_secs())
                    .map_err(store_err)?;
            }
            let mut dto = barcode_dto_from_outcome(outcome);
            let image = resolve_product_image_data(&state, &barcode, image_url.as_deref()).await;
            attach_lookup_image(&mut dto, image);
            emit_barcode_event(barcode.as_str(), &dto, started.elapsed().as_millis() as u64, true);
            Ok(dto)
        }
        Err(err) => {
            let mut dto = match resolve_failed_barcode_lookup(cached.as_ref(), err) {
                Ok(dto) => dto,
                Err(err) => {
                    emit_barcode_error(barcode.as_str(), started.elapsed().as_millis() as u64);
                    return Err(err);
                }
            };
            let image_url = cached.as_ref().and_then(|c| c.product.image_url.clone());
            let image = resolve_product_image_data(&state, &barcode, image_url.as_deref()).await;
            attach_lookup_image(&mut dto, image);
            emit_barcode_event(barcode.as_str(), &dto, started.elapsed().as_millis() as u64, true);
            Ok(dto)
        }
    }
}

fn decode_error_kind(error: &DecodeError) -> &'static str {
    match error {
        DecodeError::NoBarcodeFound => "noBarcode",
        DecodeError::InvalidImage => "invalidImage",
        DecodeError::ImageTooLarge => "tooLarge",
        DecodeError::InvalidBarcode(_) => "invalidBarcode",
    }
}

#[tauri::command]
fn decode_barcode_image(payload: AnalyzePayload) -> Result<String, AnalyzeError> {
    let (bytes, _mime) = parse_image_data_url(&payload.data_url)?;
    decode_barcode_bytes(&bytes)
        .map(|barcode| barcode.as_str().to_string())
        .map_err(|error| AnalyzeError::new(decode_error_kind(&error), error.to_string()))
}

#[tauri::command]
async fn read_nutrition_label(
    state: State<'_, AppState>,
    payload: AnalyzePayload,
) -> Result<LabelReading, AnalyzeError> {
    let (image, mime) = parse_image_data_url(&payload.data_url)?;
    let (api_key, model) = recognizer_settings(&state)?;
    let observer = Arc::new(telemetry::TelemetryObserver::new(Some(&payload.data_url)));
    let recognizer = GeminiRecognizer::with_observer(api_key, model, observer);
    recognizer
        .read_label(&image, &mime)
        .await
        .map_err(map_recognize_error)
}

#[tauri::command]
fn save_custom_product(
    state: State<'_, AppState>,
    payload: CustomProductInput,
) -> Result<BarcodeLookupDto, String> {
    let product = build_custom_product(payload)?;
    {
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        log.save_custom_product(&product).map_err(store_err)?;
    }
    Ok(barcode_dto_from_custom(&product))
}

#[tauri::command]
fn delete_custom_product(
    state: State<'_, AppState>,
    payload: DeleteCustomProductPayload,
) -> Result<(), String> {
    let barcode = parse_barcode_input(&payload.barcode)?;
    let mut log = state.log.lock().map_err(|_| lock_err())?;
    log.delete_custom_product(&barcode).map_err(store_err)
}

#[tauri::command]
fn save_exercise_log(
    state: State<'_, AppState>,
    payload: SaveExerciseLogPayload,
) -> Result<ExerciseLog, String> {
    let mut log = state.log.lock().map_err(|_| lock_err())?;
    log.save_exercise_log(
        &payload.date,
        payload.day_index,
        &payload.exercise_name,
        payload.kg,
        payload.sets_mask,
    )
    .map_err(exercise_log_err)
}

fn recognizer_settings(state: &AppState) -> Result<(String, String), AnalyzeError> {
    let log = state
        .log
        .lock()
        .map_err(|_| AnalyzeError::new("api", "No pude leer los ajustes guardados."))?;
    let key = log
        .get_setting("api_key")
        .map_err(|e| AnalyzeError::new("api", e.to_string()))?
        .unwrap_or_default();
    let model = stored_model(
        log.get_setting("model")
            .map_err(|e| AnalyzeError::new("api", e.to_string()))?
            .as_deref(),
    );
    if !is_configured_key(Some(&key)) {
        return Err(AnalyzeError::new("missingKey", "Falta tu clave de Gemini."));
    }
    Ok((key, model))
}

#[tauri::command]
async fn analyze_photo(
    state: State<'_, AppState>,
    payload: AnalyzePayload,
) -> Result<Vec<FoodItem>, AnalyzeError> {
    let (image, mime) = parse_image_data_url(&payload.data_url)?;
    let (api_key, model) = recognizer_settings(&state)?;
    let observer = Arc::new(telemetry::TelemetryObserver::new(Some(&payload.data_url)));
    let recognizer = GeminiRecognizer::with_observer(api_key, model, observer);
    match recognizer.recognize(&image, &mime).await {
        Ok(items) if items.is_empty() => Err(AnalyzeError::new(
            "badResponse",
            "Respuesta sin lista de alimentos",
        )),
        Ok(items) => Ok(items),
        Err(err) => Err(map_recognize_error(err)),
    }
}

#[tauri::command]
async fn analyze_text(
    state: State<'_, AppState>,
    payload: AnalyzeTextPayload,
) -> Result<Vec<FoodItem>, AnalyzeError> {
    let description = normalize_text_description(&payload.description)?;
    let (api_key, model) = recognizer_settings(&state)?;
    let observer = Arc::new(telemetry::TelemetryObserver::new(None));
    let recognizer = GeminiRecognizer::with_observer(api_key, model, observer);
    match recognizer.estimate_text(&description).await {
        Ok(items) if items.is_empty() => Err(AnalyzeError::new(
            "badResponse",
            "Respuesta sin lista de alimentos",
        )),
        Ok(items) => Ok(items),
        Err(err) => Err(map_recognize_error(err)),
    }
}

#[tauri::command]
fn save_meal(state: State<'_, AppState>, payload: SaveMealPayload) -> Result<i64, String> {
    let started = Instant::now();
    let SaveMealPayload {
        date,
        eaten_at_unix,
        photo,
        items,
    } = payload;
    let item_count = items.len();
    let items_summary: Vec<serde_json::Value> = items
        .iter()
        .map(|item| {
            json!({
                "name": item.name,
                "grams": item.grams,
                "kcal": item.nutrients.kcal,
            })
        })
        .collect();
    let result = (|| -> Result<i64, String> {
        if !is_valid_date(&date) {
            return Err("Fecha inválida.".into());
        }
        if eaten_at_unix < 0 {
            return Err("Hora inválida.".into());
        }
        let items = build_meal_items(items)?;
        if items.is_empty() {
            return Err("No hay alimentos para guardar.".into());
        }
        let meal = Meal {
            id: None,
            date: date.clone(),
            eaten_at_unix,
            items,
        };
        let (id, widget_summary) = {
            let mut log = state.log.lock().map_err(|_| lock_err())?;
            let id = log.add_meal(&meal).map_err(store_err)?;
            let widget_summary =
                widget::summary_for_log(&log, &date, widget::now_unix_secs()).ok();
            (id, widget_summary)
        };
        persist_widget_summary(&state.data_dir, widget_summary);
        if let Some(photo) = photo.as_deref().filter(|p| validate_photo_data_url(p)) {
            let _ = std::fs::write(state.photos_dir.join(format!("{id}.dataurl")), photo);
        }
        Ok(id)
    })();
    let ok = result.is_ok();
    let mut data = json!({
        "action": "save_meal",
        "ok": ok,
        "count": item_count,
        "items_count": item_count,
    });
    if ok {
        data["items"] = json!(items_summary);
    }
    telemetry::event_full(
        "action",
        None,
        Some(ok),
        Some(started.elapsed().as_millis() as u64),
        data,
        photo.as_deref(),
    );
    result
}

#[tauri::command]
fn delete_meal(state: State<'_, AppState>, payload: DeleteMealPayload) -> Result<(), String> {
    let started = Instant::now();
    let result = (|| -> Result<(), String> {
        if payload.id <= 0 {
            return Err("Comida inválida.".into());
        }
        let widget_summary = {
            let mut log = state.log.lock().map_err(|_| lock_err())?;
            log.delete_meal(payload.id).map_err(store_err)?;
            today_widget_summary(&log)
        };
        persist_widget_summary(&state.data_dir, widget_summary);
        let _ = std::fs::remove_file(state.photos_dir.join(format!("{}.dataurl", payload.id)));
        Ok(())
    })();
    let ok = result.is_ok();
    telemetry::event(
        "action",
        Some(ok),
        Some(started.elapsed().as_millis() as u64),
        json!({"action": "delete_meal", "ok": ok, "count": 1}),
    );
    result
}

#[derive(Deserialize)]
struct TelemetrySetConfigPayload {
    enabled: bool,
    #[serde(default)]
    url: String,
    level: String,
    #[serde(default)]
    include_photos: bool,
    #[serde(default)]
    token: Option<String>,
}

#[tauri::command]
fn telemetry_get_config(
    state: State<'_, AppState>,
) -> Result<telemetry::TelemetryConfigDto, String> {
    let log = state.log.lock().map_err(|_| lock_err())?;
    let config = telemetry::load_config(&log);
    Ok(telemetry::config_dto(&config))
}

#[tauri::command]
fn telemetry_set_config(
    state: State<'_, AppState>,
    payload: TelemetrySetConfigPayload,
) -> Result<telemetry::TelemetryConfigDto, String> {
    let level = telemetry::Level::parse(&payload.level)?;
    let url = if payload.url.is_empty() {
        None
    } else {
        Some(telemetry::validate_and_normalize_url(&payload.url)?)
    };
    let (config, gemini_key) = {
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        let mut config = telemetry::load_config(&log);
        let gemini_key = log
            .get_setting("api_key")
            .map_err(store_err)?
            .unwrap_or_default();
        config.enabled = payload.enabled;
        config.url = url;
        config.level = level;
        config.include_photos = payload.include_photos;
        if let Some(token) = payload.token {
            let trimmed = token.trim().to_string();
            config.token = if trimmed.is_empty() { None } else { Some(trimmed) };
        }
        telemetry::save_config(&mut log, &config)?;
        (config, gemini_key)
    };
    if let Some(service) = telemetry::global_service() {
        service.set_config(config.clone(), gemini_key);
    }
    Ok(telemetry::config_dto(&config))
}

#[tauri::command]
fn telemetry_status() -> Result<telemetry::TelemetryStatusDto, String> {
    let service = telemetry::global_service()
        .ok_or_else(|| "La telemetría no está inicializada.".to_string())?;
    Ok(service.status())
}

#[tauri::command]
async fn telemetry_send_test() -> Result<String, String> {
    let service = telemetry::global_service()
        .ok_or_else(|| "La telemetría no está inicializada.".to_string())?;
    service.send_test().await
}

#[tauri::command]
fn telemetry_clear_queue() -> Result<(), String> {
    let service = telemetry::global_service()
        .ok_or_else(|| "La telemetría no está inicializada.".to_string())?;
    service.clear_queue()
}

#[tauri::command]
fn telemetry_event(payload: telemetry::TelemetryEventPayload) -> Result<(), String> {
    telemetry::submit_ui_event(payload)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(installer::init())
        .plugin(widget_plugin::init())
        .plugin(stt::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let photos_dir = dir.join("photos");
            std::fs::create_dir_all(&photos_dir)?;
            let log = MealLog::open(dir.join("soma.db"))?;
            let telemetry_config = telemetry::load_config(&log);
            let gemini_key = log.get_setting("api_key").ok().flatten().unwrap_or_default();
            let app_version = app.package_info().version.to_string();
            let service = telemetry::init(
                dir.clone(),
                telemetry_config,
                gemini_key,
                app_version,
            );
            telemetry::install_panic_hook();
            tauri::async_runtime::spawn(telemetry::sender_loop(service));
            app.manage(AppState {
                log: Mutex::new(log),
                photos_dir,
                data_dir: dir.clone(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_today,
            load_settings,
            save_settings,
            analyze_photo,
            analyze_text,
            save_meal,
            delete_meal,
            load_plan_overview,
            save_plan,
            save_measurement,
            load_routine,
            generate_routine,
            save_routine,
            load_routine_log,
            save_exercise_log,
            lookup_barcode,
            decode_barcode_image,
            read_nutrition_label,
            save_custom_product,
            delete_custom_product,
            updater::app_version,
            updater::check_update,
            updater::download_update,
            updater::install_update,
            updater::open_update_url,
            stt::transcribe_audio,
            stt::cancel_transcription,
            stt::release_stt_model,
            models::stt_models_list,
            models::stt_model_download,
            models::stt_model_cancel_download,
            models::stt_model_delete,
            models::stt_model_select,
            models::stt_model_test,
            telemetry_get_config,
            telemetry_set_config,
            telemetry_status,
            telemetry_send_test,
            telemetry_clear_queue,
            telemetry_event
        ])
        .run(tauri::generate_context!())
        .expect("error while running sôma");
}
