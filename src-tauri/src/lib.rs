mod backend;
mod installer;
mod updater;

use std::path::PathBuf;
use std::sync::Mutex;

use calorias_core::adapters::gemini::GeminiRecognizer;
use calorias_core::adapters::sqlite::MealLog;
use calorias_core::domain::{FoodItem, Meal, Nutrients};
use calorias_core::plan::{Measurement, Profile};
use calorias_core::recognition::FoodRecognizer;
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};

use backend::{
    AnalyzeError, PlanOverviewDto, SaveItemInput, build_meal_items, build_plan_overview,
    effective_goal_kcal, is_configured_key, is_valid_date, map_recognize_error,
    normalize_text_description, parse_image_data_url, parse_stored_goal, should_store_manual_goal,
    stored_model, validate_measurement_payload, validate_photo_data_url, validate_plan_payload,
    validate_settings,
};

struct AppState {
    log: Mutex<MealLog>,
    photos_dir: PathBuf,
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

#[tauri::command]
fn load_today(state: State<'_, AppState>, payload: LoadTodayPayload) -> Result<TodayDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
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
    let meals = meals
        .into_iter()
        .map(|meal| {
            let id = meal.id.unwrap_or(0);
            let photo = std::fs::read_to_string(state.photos_dir.join(format!("{id}.dataurl"))).ok();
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
    Ok(TodayDto {
        date: payload.date,
        goal_kcal,
        consumed: summary.consumed,
        remaining_kcal: summary.remaining_kcal(),
        has_api_key: is_configured_key(api_key.as_deref()),
        has_plan,
        model,
        meals,
    })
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
    validate_plan_payload(&payload.profile, &payload.measurement, &payload.today)?;
    let mut log = state.log.lock().map_err(|_| lock_err())?;
    log.save_profile(&payload.profile).map_err(store_err)?;
    log.upsert_measurement(&payload.measurement)
        .map_err(store_err)?;
    overview_after_write(&log, Some(payload.profile), &payload.today)
}

#[tauri::command]
fn save_measurement(
    state: State<'_, AppState>,
    payload: SaveMeasurementPayload,
) -> Result<PlanOverviewDto, String> {
    if !is_valid_date(&payload.today) {
        return Err("Fecha inválida.".into());
    }
    validate_measurement_payload(&payload.measurement)?;
    let mut log = state.log.lock().map_err(|_| lock_err())?;
    log.upsert_measurement(&payload.measurement)
        .map_err(store_err)?;
    overview_after_write(&log, None, &payload.today)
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
    let recognizer = GeminiRecognizer::new(api_key, model);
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
    let recognizer = GeminiRecognizer::new(api_key, model);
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
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    if payload.eaten_at_unix < 0 {
        return Err("Hora inválida.".into());
    }
    let items = build_meal_items(payload.items)?;
    if items.is_empty() {
        return Err("No hay alimentos para guardar.".into());
    }
    let meal = Meal {
        id: None,
        date: payload.date,
        eaten_at_unix: payload.eaten_at_unix,
        items,
    };
    let id = {
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        log.add_meal(&meal).map_err(store_err)?
    };
    if let Some(photo) = payload.photo.as_deref().filter(|p| validate_photo_data_url(p)) {
        let _ = std::fs::write(state.photos_dir.join(format!("{id}.dataurl")), photo);
    }
    Ok(id)
}

#[tauri::command]
fn delete_meal(state: State<'_, AppState>, payload: DeleteMealPayload) -> Result<(), String> {
    if payload.id <= 0 {
        return Err("Comida inválida.".into());
    }
    {
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        log.delete_meal(payload.id).map_err(store_err)?;
    }
    let _ = std::fs::remove_file(state.photos_dir.join(format!("{}.dataurl", payload.id)));
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(installer::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let photos_dir = dir.join("photos");
            std::fs::create_dir_all(&photos_dir)?;
            let log = MealLog::open(dir.join("soma.db"))?;
            app.manage(AppState {
                log: Mutex::new(log),
                photos_dir,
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
            updater::app_version,
            updater::check_update,
            updater::download_update,
            updater::install_update,
            updater::open_update_url
        ])
        .run(tauri::generate_context!())
        .expect("error while running sôma");
}
