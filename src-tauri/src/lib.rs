mod backend;
mod cloud;
mod document;
mod free_ai;
mod installer;
mod models;
mod photo;
mod secrets;
mod stt;
mod tutorial;
mod updater;

#[cfg(test)]
mod command_contract;
mod vault_plugin;
mod widget;
mod widget_plugin;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use calorias_core::adapters::build_recognizer;
use calorias_core::adapters::openfoodfacts::OpenFoodFactsLookup;
use calorias_core::adapters::sqlite::MealLog;
use calorias_core::backup;
use calorias_core::barcode::{ProductLookup, CachedProductImage};
use calorias_core::exercise_image::fetch_exercise_image;
use calorias_core::product_image::{fetch_product_image, is_valid_product_image_url};
use calorias_core::barcode_decode::{DecodeError, decode_barcode_image as decode_barcode_bytes};
use calorias_core::domain::{FoodItem, Meal, Nutrients};
use calorias_core::history::{HistoryRange, HistoryReport, build_history, filter_measurements_range};
use calorias_core::plan::{Measurement, Profile, summarize_progress};
use calorias_core::adapters::AiRecognizer;
use calorias_core::recognition::{AiProvider, LabelReading, RecognizeError};
use calorias_core::routine::{RoutinePreferences, RoutineRecord};
use calorias_core::routine_log::ExerciseLog;
use calorias_core::secret_scrub::delete_secret_setting;
use secrets::{SecretKey, SecretVault, VaultError, VAULT_UNDECRYPTABLE_MESSAGE};
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};

use backend::{
    AnalyzeError, BarcodeLookupDto, CustomProductInput, PlanOverviewDto, RoutineLogDto, WeightSeriesDto,
    RoutineRecordDto, attach_lookup_image, product_image_data_url,
    apply_and_save_resolution_mapped, missing_reference_names,
    RoutineStateDto, SaveItemInput, barcode_dto_from_custom, barcode_dto_from_outcome,
    barcode_product_to_cache, build_custom_product, build_meal_items, build_plan_overview,
    build_routine_log_state, build_routine_record, build_routine_state,
    build_routine_request,
    PROVIDER_SETTING, default_adaptive, default_web_research,
    effective_goal_kcal, is_valid_date, map_recognize_error,
    missing_provider_key_message,
    normalize_text_description, parse_barcode_input, parse_image_data_url, parse_machine_images,
    parse_stored_goal, provider_key_setting, provider_model_setting, provider_models_setting,
    provider_models_and_source,
    resolve_effective_provider, resolve_failed_barcode_lookup, resolve_saved_model,
    resolve_stored_barcode_lookup,
    sanitize_exercise_log_kg, serialize_models, should_store_manual_goal, stored_adaptive,
    stored_web_research,
    validate_measurement_payload, validate_photo_data_url, validate_plan_payload, validate_settings,
};

struct AppState {
    log: Mutex<MealLog>,
    photos_dir: PathBuf,
    data_dir: PathBuf,
    vault: Arc<dyn SecretVault>,
    cloud: cloud::CloudService,
    free_ai: free_ai::FreeAiService,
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
struct RecognizeMachinesPayload {
    images: Vec<String>,
}

fn default_provider() -> String {
    "gemini".to_string()
}

#[derive(Deserialize)]
struct SaveSettingsPayload {
    #[serde(default)]
    goal_kcal: Option<f64>,
    #[serde(default = "default_provider")]
    provider: String,
    #[serde(default)]
    api_key: String,
    model: String,
    #[serde(default = "default_adaptive")]
    adaptive: bool,
    #[serde(default = "default_web_research")]
    web_research: bool,
}

#[derive(Deserialize)]
struct RefreshModelsPayload {
    provider: String,
    #[serde(default)]
    api_key: String,
}

#[derive(Deserialize)]
struct LoadPlanOverviewPayload {
    date: String,
}

#[derive(Deserialize)]
struct LoadHistoryPayload {
    date: String,
    range: String,
}

#[derive(Deserialize)]
struct LoadWeightSeriesPayload {
    date: String,
    range: String,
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
struct PhotoPayload {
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
struct ExerciseImagePayload {
    reference_id: String,
    frame: u8,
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
    provider: String,
    free_ai_available: bool,
    free_ai_active: bool,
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

#[derive(Clone, Serialize)]
struct ModelOptionDto {
    id: String,
    label: String,
}

impl From<calorias_core::recognition::AiModelOption> for ModelOptionDto {
    fn from(option: calorias_core::recognition::AiModelOption) -> Self {
        Self {
            id: option.id,
            label: option.label,
        }
    }
}

#[derive(Clone, Serialize)]
struct ProviderSettingsDto {
    provider: String,
    label: String,
    has_api_key: bool,
    model: String,
    models: Vec<ModelOptionDto>,
    model_notice: Option<String>,
    key_notice: Option<String>,
    web_research_supported: bool,
}

#[derive(Serialize)]
struct SettingsDto {
    goal_kcal: f64,
    provider: String,
    has_api_key: bool,
    model: String,
    models: Vec<ModelOptionDto>,
    model_notice: Option<String>,
    key_notice: Option<String>,
    adaptive: bool,
    web_research: bool,
    web_research_supported: bool,
    providers: Vec<ProviderSettingsDto>,
}

#[derive(Serialize)]
struct ModelListDto {
    provider: String,
    models: Vec<ModelOptionDto>,
    model: String,
    model_notice: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyState {
    Present,
    Missing,
    Undecryptable,
    Temporary,
}

fn key_state(vault: &dyn SecretVault, name: &str) -> KeyState {
    match vault.exists(name) {
        Ok(true) => KeyState::Present,
        Ok(false) | Err(VaultError::NotFound) => KeyState::Missing,
        Err(VaultError::PermanentlyUndecryptable) => KeyState::Undecryptable,
        Err(VaultError::Temporary) | Err(VaultError::Unavailable) => KeyState::Temporary,
    }
}

const VAULT_TEMPORARY_MESSAGE: &str = "No pude leer tu clave guardada. Inténtalo de nuevo.";
const VAULT_SAVE_MESSAGE: &str = "No pude guardar la clave de forma segura. Inténtalo de nuevo.";
const VAULT_DELETE_MESSAGE: &str = "No pude borrar la clave guardada. Inténtalo de nuevo.";

enum FetchKeyError {
    Missing,
    Undecryptable,
    Temporary,
}

fn fetch_key(vault: &dyn SecretVault, name: &str) -> Result<SecretKey, FetchKeyError> {
    match vault.get(name) {
        Ok(secret) if secret.is_configured() => Ok(secret),
        Ok(_) | Err(VaultError::NotFound) => Err(FetchKeyError::Missing),
        Err(VaultError::PermanentlyUndecryptable) => Err(FetchKeyError::Undecryptable),
        Err(VaultError::Temporary) | Err(VaultError::Unavailable) => {
            Err(FetchKeyError::Temporary)
        }
    }
}

fn key_error_message(provider: AiProvider, err: FetchKeyError) -> String {
    match err {
        FetchKeyError::Missing => missing_provider_key_message(provider),
        FetchKeyError::Undecryptable => VAULT_UNDECRYPTABLE_MESSAGE.to_string(),
        FetchKeyError::Temporary => VAULT_TEMPORARY_MESSAGE.to_string(),
    }
}

fn fetch_key_analyze_error(provider: AiProvider, err: FetchKeyError) -> AnalyzeError {
    match err {
        FetchKeyError::Missing => AnalyzeError::new(
            "missingKey",
            missing_provider_key_message(provider),
        ),
        FetchKeyError::Undecryptable => {
            AnalyzeError::new("missingKey", VAULT_UNDECRYPTABLE_MESSAGE)
        }
        FetchKeyError::Temporary => AnalyzeError::new("api", VAULT_TEMPORARY_MESSAGE),
    }
}

#[cfg(test)]
#[allow(dead_code)]
#[derive(Debug)]
struct RecognizerSettings {
    provider: AiProvider,
    api_key: SecretKey,
    model: String,
    web_research: bool,
}

enum PreparedAi {
    Owned(AiRecognizer),
    Soma,
}

async fn prepare_ai(app: &tauri::AppHandle) -> Result<PreparedAi, AnalyzeError> {
    let app_state = app.clone();
    let (provider, model, web_research, key) = tokio::task::spawn_blocking(move || {
        let state = app_state.state::<AppState>();
        let raw = {
            let log = state
                .log
                .lock()
                .map_err(|_| AnalyzeError::new("api", "No pude leer los ajustes guardados."))?;
            log.get_setting(PROVIDER_SETTING)
                .map_err(|e| AnalyzeError::new("api", e.to_string()))?
        };
        let free_ai_available = state.free_ai.available(raw.as_deref());
        let has_owned = owned_key_present(state.vault.as_ref());
        let (provider, model, web_research) = {
            let log = state
                .log
                .lock()
                .map_err(|_| AnalyzeError::new("api", "No pude leer los ajustes guardados."))?;
            let provider =
                resolve_effective_provider(raw.as_deref(), has_owned, free_ai_available);
            let web_research = stored_web_research(
                log.get_setting("web_research")
                    .map_err(|e| AnalyzeError::new("api", e.to_string()))?
                    .as_deref(),
            );
            if provider == AiProvider::Soma {
                (provider, "soma".to_string(), false)
            } else {
                let saved_model = log
                    .get_setting(provider_model_setting(provider))
                    .map_err(|e| AnalyzeError::new("api", e.to_string()))?;
                let stored_models = log
                    .get_setting(provider_models_setting(provider))
                    .map_err(|e| AnalyzeError::new("api", e.to_string()))?;
                let (models, refreshed) =
                    provider_models_and_source(provider, stored_models.as_deref());
                let (model, _) =
                    resolve_saved_model(provider, saved_model.as_deref(), &models, refreshed);
                (provider, model, web_research)
            }
        };
        let key = if provider == AiProvider::Soma {
            None
        } else {
            Some(
                fetch_key(state.vault.as_ref(), provider_key_setting(provider))
                    .map_err(|err| fetch_key_analyze_error(provider, err))?,
            )
        };
        Ok::<_, AnalyzeError>((provider, model, web_research, key))
    })
    .await
    .map_err(|err| {
        AnalyzeError::new(
            "api",
            format!("No pude leer los ajustes guardados: {err}"),
        )
    })??;
    match provider {
        AiProvider::Soma => Ok(PreparedAi::Soma),
        _ => {
            let key = key
                .ok_or_else(|| AnalyzeError::new("api", "No pude leer los ajustes guardados."))?;
            Ok(PreparedAi::Owned(build_recognizer(
                provider,
                key.as_str().to_owned(),
                model,
                web_research,
            )))
        }
    }
}

fn free_ai_error_clears_session(code: &str) -> bool {
    matches!(code, "unauthorized" | "consent_required")
}

macro_rules! call_ai {
    ($app:expr, |$rec:ident| $call:expr) => {{
        let app_ref = &$app;
        let free_ai = app_ref.state::<AppState>().free_ai.clone();
        async {
            match prepare_ai(app_ref).await? {
                PreparedAi::Owned($rec) => ($call).await.map_err(map_recognize_error),
                PreparedAi::Soma => {
                    let ($rec, token) = free_ai
                        .soma_recognizer()
                        .await
                        .map_err(|err| AnalyzeError::new("api", err.message_es()))?;
                    let first = ($call).await;
                    match first {
                        Err(RecognizeError::FreeAi { code, .. }) if code == "unauthorized" => {
                            let ($rec, _) = free_ai
                                .refreshed_recognizer(&token)
                                .await
                                .map_err(|err| AnalyzeError::new("api", err.message_es()))?;
                            match ($call).await {
                                Err(RecognizeError::FreeAi { code, message })
                                    if free_ai_error_clears_session(&code) =>
                                {
                                    let _ = free_ai.clear_session().await;
                                    Err(AnalyzeError::new("api", message))
                                }
                                other => other.map_err(map_recognize_error),
                            }
                        }
                        Err(RecognizeError::FreeAi { code, message })
                            if free_ai_error_clears_session(&code) =>
                        {
                            let _ = free_ai.clear_session().await;
                            Err(AnalyzeError::new("api", message))
                        }
                        other => other.map_err(map_recognize_error),
                    }
                }
            }
        }
        .await
    }};
}

struct ProviderSettingsBase {
    provider: AiProvider,
    model: String,
    models: Vec<ModelOptionDto>,
    model_notice: Option<String>,
}

struct SettingsSnapshot {
    goal_kcal: f64,
    provider: AiProvider,
    adaptive: bool,
    web_research: bool,
    providers: Vec<ProviderSettingsBase>,
}

fn provider_settings_base_from_log(
    log: &MealLog,
    provider: AiProvider,
) -> Result<ProviderSettingsBase, String> {
    if provider == AiProvider::Soma {
        return Ok(ProviderSettingsBase {
            provider,
            model: String::new(),
            models: Vec::new(),
            model_notice: None,
        });
    }
    let saved_model = log
        .get_setting(provider_model_setting(provider))
        .map_err(store_err)?;
    let stored_models = log
        .get_setting(provider_models_setting(provider))
        .map_err(store_err)?;
    let (models, refreshed) = provider_models_and_source(provider, stored_models.as_deref());
    let (model, model_notice) = resolve_saved_model(
        provider,
        saved_model.as_deref(),
        &models,
        refreshed,
    );
    Ok(ProviderSettingsBase {
        provider,
        model,
        models: models.into_iter().map(ModelOptionDto::from).collect(),
        model_notice,
    })
}

fn settings_snapshot_from_log(
    log: &MealLog,
    provider: AiProvider,
    free_ai_available: bool,
) -> Result<SettingsSnapshot, String> {
    let goal_kcal = parse_stored_goal(
        log.get_setting("goal_kcal").map_err(store_err)?.as_deref(),
    );
    let adaptive =
        stored_adaptive(log.get_setting("adaptive").map_err(store_err)?.as_deref());
    let web_research =
        stored_web_research(log.get_setting("web_research").map_err(store_err)?.as_deref());
    let mut providers = Vec::new();
    if free_ai_available {
        providers.push(provider_settings_base_from_log(log, AiProvider::Soma)?);
    }
    for candidate in AiProvider::ALL {
        providers.push(provider_settings_base_from_log(log, candidate)?);
    }
    Ok(SettingsSnapshot {
        goal_kcal,
        provider,
        adaptive,
        web_research,
        providers,
    })
}

fn settings_dto_from_snapshot(
    snapshot: SettingsSnapshot,
    states: &[(AiProvider, KeyState)],
) -> Result<SettingsDto, String> {
    let state_for = |provider: AiProvider| {
        states
            .iter()
            .find(|(candidate, _)| *candidate == provider)
            .map(|(_, state)| *state)
            .unwrap_or(KeyState::Missing)
    };
    let mut providers = Vec::new();
    for base in snapshot.providers {
        let state = state_for(base.provider);
        let key_notice = (state == KeyState::Undecryptable)
            .then(|| VAULT_UNDECRYPTABLE_MESSAGE.to_string());
        let model_notice = if key_notice.is_some() {
            key_notice.clone()
        } else {
            base.model_notice
        };
        providers.push(ProviderSettingsDto {
            provider: base.provider.id().to_string(),
            label: base.provider.display_name().to_string(),
            has_api_key: state == KeyState::Present,
            model: base.model,
            models: base.models,
            model_notice,
            key_notice,
            web_research_supported: base.provider.capabilities().web_research,
        });
    }
    let current = providers
        .iter()
        .find(|entry| entry.provider == snapshot.provider.id())
        .cloned()
        .ok_or_else(|| "No pude leer los ajustes guardados.".to_string())?;
    Ok(SettingsDto {
        goal_kcal: snapshot.goal_kcal,
        provider: current.provider.clone(),
        has_api_key: current.has_api_key,
        model: current.model.clone(),
        models: current.models.clone(),
        model_notice: current.model_notice.clone(),
        key_notice: current.key_notice.clone(),
        adaptive: snapshot.adaptive,
        web_research: snapshot.web_research,
        web_research_supported: snapshot.provider.capabilities().web_research,
        providers,
    })
}

/// A key that cannot be read right now still counts: its owner must not be moved to the free AI.
fn owned_key_present(vault: &dyn SecretVault) -> bool {
    AiProvider::ALL
        .iter()
        .any(|candidate| key_state(vault, provider_key_setting(*candidate)) != KeyState::Missing)
}

#[cfg(test)]
fn settings_dto_with_vault(
    log: &Mutex<MealLog>,
    vault: &dyn SecretVault,
) -> Result<SettingsDto, String> {
    settings_dto_with_vault_options(log, vault, false, false)
}

fn settings_dto_with_vault_options(
    log: &Mutex<MealLog>,
    vault: &dyn SecretVault,
    free_ai_available: bool,
    free_ai_active: bool,
) -> Result<SettingsDto, String> {
    let has_owned = owned_key_present(vault);
    let snapshot = {
        let log = log.lock().map_err(|_| lock_err())?;
        let raw = log.get_setting(PROVIDER_SETTING).map_err(store_err)?;
        let provider = resolve_effective_provider(raw.as_deref(), has_owned, free_ai_available);
        settings_snapshot_from_log(&log, provider, free_ai_available)?
    };
    let mut states = Vec::new();
    if free_ai_available {
        states.push((
            AiProvider::Soma,
            if free_ai_active {
                KeyState::Present
            } else {
                KeyState::Missing
            },
        ));
    }
    for candidate in AiProvider::ALL {
        states.push((
            candidate,
            key_state(vault, provider_key_setting(candidate)),
        ));
    }
    settings_dto_from_snapshot(snapshot, &states)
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

fn plan_overview_for(
    log: &MealLog,
    profile: Option<Profile>,
    today: &str,
    fallback_goal: f64,
) -> Result<PlanOverviewDto, String> {
    let measurements = log.list_measurements().map_err(store_err)?;
    let intake = log.intake_by_day().map_err(store_err)?;
    let adaptive = stored_adaptive(log.get_setting("adaptive").map_err(store_err)?.as_deref());
    Ok(build_plan_overview(
        profile,
        measurements,
        today,
        fallback_goal,
        &intake,
        adaptive,
    ))
}

fn record_daily_goal(
    log: &mut MealLog,
    date: &str,
    fallback_goal: f64,
    overview: &PlanOverviewDto,
) -> Result<(), String> {
    let goal_kcal = effective_goal_kcal(fallback_goal, overview.plan.as_ref());
    log.record_goal(date, goal_kcal).map_err(store_err)
}

#[tauri::command]
async fn load_today(
    app: tauri::AppHandle,
    payload: LoadTodayPayload,
) -> Result<TodayDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let app_state = app.clone();
    tokio::task::spawn_blocking(move || {
        let state = app_state.state::<AppState>();
        let session_usable = state.free_ai.session_usable();
        let has_owned = owned_key_present(state.vault.as_ref());
        let (mut dto, widget_summary, provider) = {
            let mut log = state.log.lock().map_err(|_| lock_err())?;
            let fallback_goal = parse_stored_goal(
                log.get_setting("goal_kcal").map_err(store_err)?.as_deref(),
            );
            let profile = log.load_profile().ok().flatten();
            let overview = plan_overview_for(&log, profile.clone(), &payload.date, fallback_goal)?;
            let goal_kcal = effective_goal_kcal(fallback_goal, overview.plan.as_ref());
            record_daily_goal(&mut log, &payload.date, fallback_goal, &overview)?;
            let has_plan = overview.plan.is_some();
            let raw_provider = log
                .get_setting(PROVIDER_SETTING)
                .map_err(store_err)?;
            let free_ai_available = state
                .free_ai
                .available_with_session(raw_provider.as_deref(), session_usable);
            let provider = resolve_effective_provider(
                raw_provider.as_deref(),
                has_owned,
                free_ai_available,
            );
            let model = if provider == AiProvider::Soma {
                "soma".to_string()
            } else {
                let saved_model = log
                    .get_setting(provider_model_setting(provider))
                    .map_err(store_err)?;
                let stored_models = log
                    .get_setting(provider_models_setting(provider))
                    .map_err(store_err)?;
                let (models, refreshed) =
                    provider_models_and_source(provider, stored_models.as_deref());
                let (model, _) = resolve_saved_model(
                    provider,
                    saved_model.as_deref(),
                    &models,
                    refreshed,
                );
                model
            };
            let meals = log.meals_on(&payload.date).map_err(store_err)?;
            let summary = log
                .daily_summary(&payload.date, goal_kcal)
                .map_err(store_err)?;
            let consumed_kcal = summary.consumed.kcal;
            let meals = meals
                .into_iter()
                .map(|meal| {
                    let id = meal.id.unwrap_or(0);
                    let photo = std::fs::read_to_string(
                        state.photos_dir.join(format!("{id}.dataurl")),
                    )
                    .ok();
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
                has_api_key: false,
                has_plan,
                model,
                provider: provider.id().to_string(),
                free_ai_available,
                free_ai_active: false,
                meals,
            };
            let widget_summary = Some(widget::build_summary(
                &payload.date,
                goal_kcal,
                consumed_kcal,
                widget::now_unix_secs(),
            ));
            (dto, widget_summary, provider)
        };
        // Vault access happens with the database lock released.
        let free_ai_active = session_usable;
        dto.free_ai_active = free_ai_active;
        dto.has_api_key = if provider == AiProvider::Soma {
            free_ai_active
        } else {
            key_state(state.vault.as_ref(), provider_key_setting(provider)) == KeyState::Present
        };
        persist_widget_summary(&state.data_dir, widget_summary);
        state.cloud.kick();
        Ok(dto)
    })
    .await
    .map_err(|err| format!("No pude cargar el día: {err}"))?
}

fn save_settings_into_log(
    log: &mut MealLog,
    payload: &SaveSettingsPayload,
) -> Result<(), String> {
    let provider = AiProvider::parse(&payload.provider)
        .ok_or_else(|| "Proveedor de IA inválido.".to_string())?;
    let model = if provider == AiProvider::Soma {
        String::new()
    } else {
        validate_settings(payload.goal_kcal, &payload.model)?
    };
    if provider == AiProvider::Soma
        && let Some(goal_kcal) = payload.goal_kcal
        && (!goal_kcal.is_finite() || goal_kcal <= 0.0 || goal_kcal > 100_000.0)
    {
        return Err("La meta diaria debe estar entre 1 y 100.000 kcal.".into());
    }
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
        if let Some(today) = widget::current_local_ymd() {
            log.record_goal(&today, goal_kcal).map_err(store_err)?;
        }
    }
    log.set_setting(PROVIDER_SETTING, provider.id())
        .map_err(store_err)?;
    if provider != AiProvider::Soma {
        log.set_setting(provider_model_setting(provider), &model)
            .map_err(store_err)?;
    }
    log.set_setting("adaptive", if payload.adaptive { "true" } else { "false" })
        .map_err(store_err)?;
    log.set_setting(
        "web_research",
        if payload.web_research { "true" } else { "false" },
    )
    .map_err(store_err)?;
    Ok(())
}

fn save_settings_with_vault(
    log: &Mutex<MealLog>,
    vault: &dyn SecretVault,
    payload: &SaveSettingsPayload,
) -> Result<(), String> {
    let provider = AiProvider::parse(&payload.provider)
        .ok_or_else(|| "Proveedor de IA inválido.".to_string())?;
    // Validate before touching the vault so a bad payload cannot store a key.
    if provider != AiProvider::Soma {
        validate_settings(payload.goal_kcal, &payload.model)?;
    }
    let api_key = if provider == AiProvider::Soma {
        String::new()
    } else {
        payload.api_key.trim().to_string()
    };
    if !api_key.is_empty() {
        vault
            .set(provider_key_setting(provider), &api_key)
            .map_err(|_| VAULT_SAVE_MESSAGE.to_string())?;
    }
    let removed_legacy = {
        let mut guard = log.lock().map_err(|_| lock_err())?;
        save_settings_into_log(&mut guard, payload)?;
        if api_key.is_empty() || provider == AiProvider::Soma {
            0
        } else {
            delete_secret_setting(&mut guard, provider_key_setting(provider))
                .map_err(store_err)?
        }
    };
    if removed_legacy > 0 {
        let _ = secrets::scrub_if_clean(log);
    }
    Ok(())
}

#[tauri::command]
async fn load_settings(app: tauri::AppHandle) -> Result<SettingsDto, String> {
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let saved_provider = {
            let log = state.log.lock().map_err(|_| lock_err())?;
            log.get_setting(PROVIDER_SETTING).map_err(store_err)?
        };
        let free_ai_status = state.free_ai.status(saved_provider.as_deref());
        settings_dto_with_vault_options(
            &state.log,
            state.vault.as_ref(),
            free_ai_status.available,
            free_ai_status.active,
        )
    })
    .await
    .map_err(|err| format!("No pude leer los ajustes guardados: {err}"))?
}

#[tauri::command]
async fn save_settings(
    app: tauri::AppHandle,
    payload: SaveSettingsPayload,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        save_settings_with_vault(&state.log, state.vault.as_ref(), &payload)?;
        let widget_summary = {
            let log = state.log.lock().map_err(|_| lock_err())?;
            today_widget_summary(&log)
        };
        persist_widget_summary(&state.data_dir, widget_summary);
        state.cloud.kick();
        Ok(())
    })
    .await
    .map_err(|err| format!("No pude guardar los ajustes: {err}"))?
}

#[derive(Deserialize)]
struct DeleteAiKeyPayload {
    provider: String,
}

fn delete_provider_key(
    log: &Mutex<MealLog>,
    vault: &dyn SecretVault,
    provider: AiProvider,
) -> Result<(), String> {
    if provider == AiProvider::Soma {
        return Err("La IA gratis de sôma no usa clave.".to_string());
    }
    let name = provider_key_setting(provider);
    // Erase any legacy plaintext row first: if the vault delete then fails, the
    // key was not deleted (the user sees an error) and can never be resurrected
    // by the next migration from a leftover plaintext row.
    {
        let mut guard = log.lock().map_err(|_| lock_err())?;
        delete_secret_setting(&mut guard, name).map_err(store_err)?;
    }
    vault
        .delete(name)
        .map_err(|_| VAULT_DELETE_MESSAGE.to_string())?;
    let _ = secrets::scrub_if_clean(log);
    Ok(())
}

#[tauri::command]
async fn delete_ai_key(
    app: tauri::AppHandle,
    payload: DeleteAiKeyPayload,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let provider = AiProvider::parse(&payload.provider)
            .ok_or_else(|| "Proveedor de IA inválido.".to_string())?;
        delete_provider_key(&state.log, state.vault.as_ref(), provider)
    })
    .await
    .map_err(|err| format!("No pude borrar la clave: {err}"))?
}

#[tauri::command]
async fn refresh_ai_models(
    app: tauri::AppHandle,
    payload: RefreshModelsPayload,
) -> Result<ModelListDto, String> {
    let provider = AiProvider::parse(&payload.provider)
        .ok_or_else(|| "Proveedor de IA inválido.".to_string())?;
    if provider == AiProvider::Soma {
        return Err("La IA gratis de sôma no tiene lista de modelos.".to_string());
    }
    let payload_key = payload.api_key.trim().to_string();
    let key = if payload_key.is_empty() {
        let app_state = app.clone();
        tokio::task::spawn_blocking(move || {
            let state = app_state.state::<AppState>();
            fetch_key(state.vault.as_ref(), provider_key_setting(provider))
        })
        .await
        .map_err(|err| format!("No pude leer la clave guardada: {err}"))?
        .map_err(|err| key_error_message(provider, err))?
    } else {
        SecretKey::new(payload_key)
    };
    if !key.is_configured() {
        return Err(missing_provider_key_message(provider));
    }
    let client = build_recognizer(
        provider,
        key.as_str().to_owned(),
        provider.default_model(),
        false,
    );
    let models = client
        .list_models(key.as_str())
        .await
        .map_err(|err| map_recognize_error(err).message)?;
    if models.is_empty() {
        return Err(
            "El proveedor no devolvió modelos compatibles con visión y texto.".to_string(),
        );
    }
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        log.set_setting(provider_models_setting(provider), &serialize_models(&models))
            .map_err(store_err)?;
        let saved = log
            .get_setting(provider_model_setting(provider))
            .map_err(store_err)?;
        let (model, notice) = resolve_saved_model(provider, saved.as_deref(), &models, true);
        Ok(ModelListDto {
            provider: provider.id().to_string(),
            models: models.into_iter().map(ModelOptionDto::from).collect(),
            model,
            model_notice: notice,
        })
    })
    .await
    .map_err(|err| format!("No pude guardar los modelos: {err}"))?
}

fn overview_after_write(
    log: &mut MealLog,
    payload_profile: Option<Profile>,
    today: &str,
) -> Result<PlanOverviewDto, String> {
    let fallback = parse_stored_goal(log.get_setting("goal_kcal").map_err(store_err)?.as_deref());
    let profile = match payload_profile {
        Some(profile) => Some(profile),
        None => log.load_profile().ok().flatten(),
    };
    let overview = plan_overview_for(log, profile, today, fallback)?;
    record_daily_goal(log, today, fallback, &overview)?;
    Ok(overview)
}

#[tauri::command]
fn load_plan_overview(
    state: State<'_, AppState>,
    payload: LoadPlanOverviewPayload,
) -> Result<PlanOverviewDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let mut log = state.log.lock().map_err(|_| lock_err())?;
    let overview = overview_after_write(&mut log, None, &payload.date)?;
    drop(log);
    state.cloud.kick();
    Ok(overview)
}

#[tauri::command]
fn load_history(
    state: State<'_, AppState>,
    payload: LoadHistoryPayload,
) -> Result<HistoryReport, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let range = HistoryRange::parse(&payload.range).ok_or_else(|| "Periodo inválido.".to_string())?;
    let log = state.log.lock().map_err(|_| lock_err())?;
    let fallback_goal = parse_stored_goal(log.get_setting("goal_kcal").map_err(store_err)?.as_deref());
    let profile = log.load_profile().ok().flatten();
    let overview = plan_overview_for(&log, profile, &payload.date, fallback_goal)?;
    let current_goal = effective_goal_kcal(fallback_goal, overview.plan.as_ref());
    let intake = log.intake_by_day().map_err(store_err)?;
    let goals = log.goal_history().map_err(store_err)?;
    Ok(build_history(
        &payload.date,
        range,
        &intake,
        &goals,
        current_goal,
    ))
}

#[tauri::command]
fn load_weight_series(
    state: State<'_, AppState>,
    payload: LoadWeightSeriesPayload,
) -> Result<WeightSeriesDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let range = HistoryRange::parse(&payload.range).ok_or_else(|| "Periodo inválido.".to_string())?;
    let log = state.log.lock().map_err(|_| lock_err())?;
    let measurements = log.list_measurements().map_err(store_err)?;
    let filtered = filter_measurements_range(&measurements, &payload.date, range);
    let progress = summarize_progress(&filtered).ok().flatten();
    Ok(WeightSeriesDto {
        range: range.as_str().to_string(),
        measurements: filtered,
        progress,
    })
}

#[tauri::command]
fn save_plan(
    state: State<'_, AppState>,
    payload: SavePlanPayload,
) -> Result<PlanOverviewDto, String> {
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
        let overview = overview_after_write(&mut log, Some(profile), &today)?;
        let widget_summary = widget::summary_for_log(&log, &today, widget::now_unix_secs()).ok();
        (overview, widget_summary)
    };
    persist_widget_summary(&state.data_dir, widget_summary);
    state.cloud.kick();
    Ok(overview)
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
    let (overview, widget_summary) = {
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        log.upsert_measurement(&payload.measurement)
            .map_err(store_err)?;
        let overview = overview_after_write(&mut log, None, &payload.today)?;
        let widget_summary =
            widget::summary_for_log(&log, &payload.today, widget::now_unix_secs()).ok();
        (overview, widget_summary)
    };
    persist_widget_summary(&state.data_dir, widget_summary);
    state.cloud.kick();
    Ok(overview)
}

#[tauri::command]
async fn load_routine(
    app: tauri::AppHandle,
    payload: LoadRoutinePayload,
) -> Result<RoutineStateDto, String> {
    if !is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let saved_provider = {
            let log = state.log.lock().map_err(|_| lock_err())?;
            log.get_setting(PROVIDER_SETTING).map_err(store_err)?
        };
        let free_ai_available = state.free_ai.available(saved_provider.as_deref());
        let has_owned = owned_key_present(state.vault.as_ref());
        let (routine_result, provider, profile, measurements) = {
            let log = state.log.lock().map_err(|_| lock_err())?;
            let routine_result = log.load_routine();
            let provider = resolve_effective_provider(
                saved_provider.as_deref(),
                has_owned,
                free_ai_available,
            );
            let profile = log.load_profile().ok().flatten();
            let measurements = log.list_measurements().map_err(store_err)?;
            (routine_result, provider, profile, measurements)
        };
        let present = if provider == AiProvider::Soma {
            state.free_ai.session_usable()
        } else {
            key_state(state.vault.as_ref(), provider_key_setting(provider)) == KeyState::Present
        };
        build_routine_state(
            &payload.date,
            routine_result,
            if present { Some("present") } else { None },
            profile,
            measurements,
        )
    })
    .await
    .map_err(|err| format!("No pude cargar la rutina: {err}"))?
}

#[tauri::command]
async fn generate_routine(
    app: tauri::AppHandle,
    payload: GenerateRoutinePayload,
) -> Result<RoutineRecordDto, AnalyzeError> {
    let app_state = app.clone();
    let generation = tokio::task::spawn_blocking(move || {
        let state = app_state.state::<AppState>();
        let (profile, measurements) = {
            let log = state
                .log
                .lock()
                .map_err(|_| AnalyzeError::new("store", lock_err()))?;
            let profile = log.load_profile().ok().flatten();
            let measurements = log
                .list_measurements()
                .map_err(|err| AnalyzeError::new("store", store_err(err)))?;
            (profile, measurements)
        };
        let request = build_routine_request(
            &payload.today,
            profile,
            measurements,
            &payload.preferences,
        )?;
        Ok::<_, AnalyzeError>((request, payload.preferences))
    })
    .await
    .map_err(|err| AnalyzeError::new("store", format!("No pude preparar la rutina: {err}")))??;
    let (request, preferences) = generation;
    let today = request.today.clone();
    let routine = call_ai!(app, |rec| rec.generate_routine(&request))?;
    build_routine_record(routine, &preferences, &today).map(RoutineRecordDto::from)
}

#[tauri::command]
fn save_routine(
    state: State<'_, AppState>,
    payload: SaveRoutinePayload,
) -> Result<RoutineRecordDto, AnalyzeError> {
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
    state.cloud.kick();
    Ok(RoutineRecordDto::from(record))
}

#[tauri::command]
async fn resolve_routine_references(
    app: tauri::AppHandle,
) -> Result<RoutineRecordDto, AnalyzeError> {
    let app_state = app.clone();
    let prepared = tokio::task::spawn_blocking(move || {
        let state = app_state.state::<AppState>();
        let log = state
            .log
            .lock()
            .map_err(|_| AnalyzeError::new("store", lock_err()))?;
        let record = match log.load_routine() {
            Ok(record) => record,
            Err(calorias_core::adapters::sqlite::StoreError::CorruptRoutine(_))
            | Err(calorias_core::adapters::sqlite::StoreError::Routine(_)) => None,
            Err(err) => return Err(AnalyzeError::new("store", store_err(err))),
        };
        let Some(record) = record else {
            return Err(AnalyzeError::new(
                "validation",
                backend::ROUTINE_MISSING_MESSAGE,
            ));
        };
        let names = missing_reference_names(&record);
        if names.is_empty() {
            return Ok((Some(RoutineRecordDto::from(record)), Vec::new()));
        }
        Ok((None, names))
    })
    .await
    .map_err(|err| AnalyzeError::new("store", format!("No pude preparar la rutina: {err}")))??;
    if let Some(done) = prepared.0 {
        return Ok(done);
    }
    let names = prepared.1;
    let resolution = call_ai!(app, |rec| rec.resolve_exercise_references(&names));
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut log = state
            .log
            .lock()
            .map_err(|_| AnalyzeError::new("store", lock_err()))?;
        let (updated, _changed) = apply_and_save_resolution_mapped(&mut log, resolution)?;
        state.cloud.kick();
        Ok::<_, AnalyzeError>(RoutineRecordDto::from(updated))
    })
    .await
    .map_err(|err| AnalyzeError::new("store", format!("No pude guardar la rutina: {err}")))?
}

#[tauri::command]
async fn exercise_image(
    state: State<'_, AppState>,
    payload: ExerciseImagePayload,
) -> Result<backend::ExerciseImageDto, AnalyzeError> {
    backend::resolve_exercise_image(
        &state.data_dir,
        &payload.reference_id,
        payload.frame,
        |url| async move { fetch_exercise_image(&url).await },
    )
    .await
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

#[tauri::command]
async fn lookup_barcode(
    state: State<'_, AppState>,
    payload: LookupBarcodePayload,
) -> Result<BarcodeLookupDto, String> {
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
            Ok(dto)
        }
        Err(err) => {
            let mut dto = match resolve_failed_barcode_lookup(cached.as_ref(), err) {
                Ok(dto) => dto,
                Err(err) => return Err(err),
            };
            let image_url = cached.as_ref().and_then(|c| c.product.image_url.clone());
            let image = resolve_product_image_data(&state, &barcode, image_url.as_deref()).await;
            attach_lookup_image(&mut dto, image);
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
    app: tauri::AppHandle,
    payload: AnalyzePayload,
) -> Result<LabelReading, AnalyzeError> {
    let (image, mime) = parse_image_data_url(&payload.data_url)?;
    call_ai!(app, |rec| rec.read_label(&image, &mime))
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
    state.cloud.kick();
    Ok(barcode_dto_from_custom(&product))
}

#[tauri::command]
fn delete_custom_product(
    state: State<'_, AppState>,
    payload: DeleteCustomProductPayload,
) -> Result<(), String> {
    let barcode = parse_barcode_input(&payload.barcode)?;
    {
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        log.delete_custom_product(&barcode).map_err(store_err)?;
    }
    state.cloud.kick();
    Ok(())
}

#[tauri::command]
fn save_exercise_log(
    state: State<'_, AppState>,
    payload: SaveExerciseLogPayload,
) -> Result<ExerciseLog, String> {
    let mut log = state.log.lock().map_err(|_| lock_err())?;
    let record = match log.load_routine() {
        Ok(record) => record,
        Err(calorias_core::adapters::sqlite::StoreError::CorruptRoutine(_))
        | Err(calorias_core::adapters::sqlite::StoreError::Routine(_)) => None,
        Err(err) => return Err(store_err(err)),
    };
    let kg = sanitize_exercise_log_kg(
        record.as_ref(),
        payload.day_index,
        &payload.exercise_name,
        payload.kg,
    );
    let result = log
        .save_exercise_log(
            &payload.date,
            payload.day_index,
            &payload.exercise_name,
            kg,
            payload.sets_mask,
        )
        .map_err(exercise_log_err);
    if result.is_ok() {
        state.cloud.kick();
    }
    result
}

#[cfg(test)]
fn recognizer_settings_with(
    log: &Mutex<MealLog>,
    vault: &dyn SecretVault,
) -> Result<RecognizerSettings, AnalyzeError> {
    let (provider, saved_model, stored_models, web_research) = {
        let log = log
            .lock()
            .map_err(|_| AnalyzeError::new("api", "No pude leer los ajustes guardados."))?;
        let provider = backend::stored_provider(
            log.get_setting(PROVIDER_SETTING)
                .map_err(|e| AnalyzeError::new("api", e.to_string()))?
                .as_deref(),
        );
        let saved_model = log
            .get_setting(provider_model_setting(provider))
            .map_err(|e| AnalyzeError::new("api", e.to_string()))?;
        let stored_models = log
            .get_setting(provider_models_setting(provider))
            .map_err(|e| AnalyzeError::new("api", e.to_string()))?;
        let web_research = stored_web_research(
            log.get_setting("web_research")
                .map_err(|e| AnalyzeError::new("api", e.to_string()))?
                .as_deref(),
        );
        (provider, saved_model, stored_models, web_research)
    };
    let key = fetch_key(vault, provider_key_setting(provider))
        .map_err(|err| fetch_key_analyze_error(provider, err))?;
    let (models, refreshed) = provider_models_and_source(provider, stored_models.as_deref());
    let (model, _) = resolve_saved_model(provider, saved_model.as_deref(), &models, refreshed);
    Ok(RecognizerSettings {
        provider,
        api_key: key,
        model,
        web_research,
    })
}

#[tauri::command]
async fn analyze_photo(
    app: tauri::AppHandle,
    payload: AnalyzePayload,
) -> Result<Vec<FoodItem>, AnalyzeError> {
    let (image, mime) = parse_image_data_url(&payload.data_url)?;
    match call_ai!(app, |rec| rec.recognize_photo(&image, &mime)) {
        Ok(items) if items.is_empty() => Err(AnalyzeError::new(
            "badResponse",
            "Respuesta sin lista de alimentos",
        )),
        Ok(items) => Ok(items),
        Err(err) => Err(err),
    }
}

#[tauri::command]
async fn recognize_machines(
    app: tauri::AppHandle,
    payload: RecognizeMachinesPayload,
) -> Result<Vec<String>, AnalyzeError> {
    let images = parse_machine_images(&payload.images)?;
    let refs: Vec<(&[u8], &str)> = images
        .iter()
        .map(|(bytes, mime)| (bytes.as_slice(), mime.as_str()))
        .collect();
    call_ai!(app, |rec| rec.recognize_machines(&refs))
}

#[tauri::command]
async fn analyze_text(
    app: tauri::AppHandle,
    payload: AnalyzeTextPayload,
) -> Result<Vec<FoodItem>, AnalyzeError> {
    let description = normalize_text_description(&payload.description)?;
    match call_ai!(app, |rec| rec.estimate_text(&description)) {
        Ok(items) if items.is_empty() => Err(AnalyzeError::new(
            "badResponse",
            "Respuesta sin lista de alimentos",
        )),
        Ok(items) => Ok(items),
        Err(err) => Err(err),
    }
}

fn persist_meal_photo(photos_dir: &std::path::Path, id: i64, photo: Option<&str>) {
    let path = photos_dir.join(format!("{id}.dataurl"));
    match photo.filter(|p| validate_photo_data_url(p)) {
        Some(photo) => {
            let _ = std::fs::write(path, photo);
        }
        None => {
            // A re-used row id must never inherit an orphan photo file.
            let _ = std::fs::remove_file(path);
        }
    }
}

#[tauri::command]
fn save_meal(state: State<'_, AppState>, payload: SaveMealPayload) -> Result<i64, String> {
    let SaveMealPayload {
        date,
        eaten_at_unix,
        photo,
        items,
    } = payload;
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
    persist_meal_photo(&state.photos_dir, id, photo.as_deref());
    state.cloud.kick();
    Ok(id)
}

#[tauri::command]
fn delete_meal(state: State<'_, AppState>, payload: DeleteMealPayload) -> Result<(), String> {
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
    state.cloud.kick();
    Ok(())
}

#[tauri::command]
async fn save_photo(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    payload: PhotoPayload,
) -> Result<(), String> {
    let bytes = photo::read_meal_photo(&state.photos_dir, payload.id)?;
    photo::save_to_gallery(&app, bytes).await
}

#[tauri::command]
async fn share_photo(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    payload: PhotoPayload,
) -> Result<(), String> {
    let bytes = photo::read_meal_photo(&state.photos_dir, payload.id)?;
    photo::share(&app, bytes).await
}

#[derive(Serialize)]
struct BackupSummaryDto {
    meals: u64,
    measurements: u64,
    routines: u64,
    custom_products: u64,
    exercise_logs: u64,
    goals: u64,
    photos: u64,
    photo_bytes: u64,
    first_date: Option<String>,
    last_date: Option<String>,
    latest_safety: Option<String>,
}

#[derive(Serialize)]
struct BackupCountsDto {
    meals: u64,
    measurements: u64,
    routines: u64,
    custom_products: u64,
    exercise_logs: u64,
    goals: u64,
    photos: u64,
}

#[derive(Serialize)]
struct BackupPreviewDto {
    encrypted: bool,
    app_version: String,
    date: String,
    schema_version: u32,
    counts: BackupCountsDto,
    first_date: Option<String>,
    last_date: Option<String>,
}

#[derive(Serialize)]
struct DocumentOutcomeDto {
    cancelled: bool,
    skipped_photos: u64,
    skipped_rows: u64,
}

#[derive(Serialize)]
struct PickBackupDto {
    cancelled: bool,
    path: Option<String>,
}

#[derive(Serialize)]
struct ImportResultDto {
    replaced: bool,
    added_meals: u64,
    skipped_meals: u64,
    added_measurements: u64,
    added_goals: u64,
    added_custom_products: u64,
    added_exercise_logs: u64,
    photos_written: u64,
    safety_name: Option<String>,
}

#[derive(Deserialize)]
struct ExportBackupPayload {
    #[serde(default = "default_include_photos")]
    include_photos: bool,
    #[serde(default)]
    password: Option<String>,
    date: String,
}

fn default_include_photos() -> bool {
    true
}

#[derive(Deserialize)]
struct PreviewBackupPayload {
    path: String,
    #[serde(default)]
    password: Option<String>,
}

#[derive(Deserialize)]
struct ImportBackupPayload {
    path: String,
    #[serde(default)]
    password: Option<String>,
    mode: String,
    date: String,
}

#[derive(Deserialize)]
struct RestoreSafetyPayload {
    name: String,
    date: String,
}

#[derive(Deserialize)]
struct CleanupBackupPayload {
    path: String,
}

fn safety_dir(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("seguridad")
}

fn latest_safety_name(data_dir: &std::path::Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(safety_dir(data_dir))
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().map(|t| t.is_file()).unwrap_or(false))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            name.starts_with("soma-seguridad-")
                && name.ends_with(".soma")
                && !name.contains('/')
                && !name.contains('\\')
                && !name.contains("..")
        })
        .collect();
    names.sort();
    names.pop()
}

fn write_safety_copy(
    log: &MealLog,
    photos_dir: &std::path::Path,
    backups_dir: &std::path::Path,
    app_version: &str,
    date: &str,
) -> Result<String, String> {
    std::fs::create_dir_all(backups_dir).map_err(|_| {
        "No pude crear la carpeta de la copia de seguridad automática. No se reemplazaron tus datos."
            .to_string()
    })?;
    let mut now = now_unix_secs();
    let mut target = backup::safety_copy_path(backups_dir, now);
    while target.exists() {
        now = now.saturating_add(1);
        target = backup::safety_copy_path(backups_dir, now);
    }
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "No pude preparar la copia de seguridad automática.".to_string())?
        .to_string();
    let tmp = backups_dir.join(format!(
        ".tmp-{}-{now}.soma",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp);
    if let Err(err) = backup::export_backup_to_file(
        log,
        photos_dir,
        &tmp,
        app_version,
        date,
        true,
        None,
    ) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "No pude crear la copia de seguridad automática ({}). No se reemplazaron tus datos.",
            err
        ));
    }
    if std::fs::rename(&tmp, &target).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(
            "No pude guardar la copia de seguridad automática. No se reemplazaron tus datos."
                .to_string(),
        );
    }
    Ok(file_name)
}

fn refresh_widget_after_import(state: &AppState, log: &MealLog) {
    let summary = today_widget_summary(log);
    persist_widget_summary(&state.data_dir, summary);
}

fn import_result_dto(
    outcome: backup::ImportOutcome,
    safety_name: Option<String>,
) -> ImportResultDto {
    ImportResultDto {
        replaced: outcome.mode_replace,
        added_meals: outcome.added_meals,
        skipped_meals: outcome.skipped_meals,
        added_measurements: outcome.added_measurements,
        added_goals: outcome.added_goals,
        added_custom_products: outcome.added_custom_products,
        added_exercise_logs: outcome.added_exercise_logs,
        photos_written: outcome.photos_written,
        safety_name,
    }
}

async fn spawn_backup_blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|err| format!("No pude completar la copia: {err}"))?
}

#[tauri::command]
async fn load_backup_summary(app: tauri::AppHandle) -> Result<BackupSummaryDto, String> {
    spawn_backup_blocking(move || {
        let state = app.state::<AppState>();
        let log = state.log.lock().map_err(|_| lock_err())?;
        let stats = backup::summarize_log(&log, &state.photos_dir).map_err(|e| e.to_string())?;
        Ok(BackupSummaryDto {
            meals: stats.meals,
            measurements: stats.measurements,
            routines: stats.routines,
            custom_products: stats.custom_products,
            exercise_logs: stats.exercise_logs,
            goals: stats.goals,
            photos: stats.photos,
            photo_bytes: stats.photo_bytes,
            first_date: stats.first_date,
            last_date: stats.last_date,
            latest_safety: latest_safety_name(&state.data_dir),
        })
    })
    .await
}

async fn export_backup_common(
    app: &tauri::AppHandle,
    payload: ExportBackupPayload,
    share: bool,
) -> Result<DocumentOutcomeDto, String> {
    if !backend::is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let date = payload.date.clone();
    let version = app.package_info().version.to_string();
    let docs = document::docs_cache_dir(app)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let source = docs.join(format!("export-{}-{nonce}.soma", std::process::id()));
    let state_app = app.clone();
    let export_source = source.clone();
    let export_date = date.clone();
    let include_photos = payload.include_photos;
    let password = payload.password.clone();
    let export_result = spawn_backup_blocking(move || {
        let state = state_app.state::<AppState>();
        let log = state.log.lock().map_err(|_| lock_err())?;
        backup::export_backup_to_file(
            &log,
            &state.photos_dir,
            &export_source,
            &version,
            &export_date,
            include_photos,
            password.as_deref(),
        )
        .map_err(|e| e.to_string())
    })
    .await;
    let result = match export_result {
        Ok(result) => result,
        Err(err) => {
            document::cleanup_staged(app, &source);
            return Err(err);
        }
    };
    let file_name = format!("soma-copia-{date}.soma");
    let document_result = if share {
        document::share_document(app, &source, &file_name).await
    } else {
        document::save_to_document(app, &source, &file_name).await
    };
    match document_result {
        Ok(outcome) => {
            if share || outcome.cancelled {
                document::cleanup_staged(app, &source);
            }
            Ok(DocumentOutcomeDto {
                cancelled: outcome.cancelled,
                skipped_photos: result.skipped_photos,
                skipped_rows: result.skipped_rows,
            })
        }
        Err(err) => {
            document::cleanup_staged(app, &source);
            Err(err)
        }
    }
}

#[tauri::command]
async fn export_backup(
    app: tauri::AppHandle,
    payload: ExportBackupPayload,
) -> Result<DocumentOutcomeDto, String> {
    export_backup_common(&app, payload, false).await
}

#[tauri::command]
async fn share_backup(
    app: tauri::AppHandle,
    payload: ExportBackupPayload,
) -> Result<DocumentOutcomeDto, String> {
    export_backup_common(&app, payload, true).await
}

#[tauri::command]
async fn pick_backup_file(app: tauri::AppHandle) -> Result<PickBackupDto, String> {
    match document::pick_document(&app).await? {
        Some(path) => Ok(PickBackupDto {
            cancelled: false,
            path: Some(path.to_string_lossy().to_string()),
        }),
        None => Ok(PickBackupDto {
            cancelled: true,
            path: None,
        }),
    }
}

#[tauri::command]
async fn preview_backup_file(
    app: tauri::AppHandle,
    payload: PreviewBackupPayload,
) -> Result<BackupPreviewDto, String> {
    let path = document::validate_staged_path(&app, &payload.path)?;
    let docs = document::docs_cache_dir(&app)?;
    let password = payload.password;
    spawn_backup_blocking(move || {
        let preview =
            backup::preview_backup_file_in(&path, password.as_deref(), &docs).map_err(|e| e.to_string())?;
        Ok(BackupPreviewDto {
            encrypted: preview.encrypted,
            app_version: preview.app_version,
            date: preview.date,
            schema_version: preview.schema_version,
            counts: BackupCountsDto {
                meals: preview.counts.meals,
                measurements: preview.counts.measurements,
                routines: preview.counts.routines,
                custom_products: preview.counts.custom_products,
                exercise_logs: preview.counts.exercise_logs,
                goals: preview.counts.goals,
                photos: preview.counts.photos,
            },
            first_date: preview.first_date,
            last_date: preview.last_date,
        })
    })
    .await
}

#[tauri::command]
async fn import_backup_file(
    app: tauri::AppHandle,
    payload: ImportBackupPayload,
) -> Result<ImportResultDto, String> {
    if !backend::is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let path = document::validate_staged_path(&app, &payload.path)?;
    let docs = document::docs_cache_dir(&app)?;
    let mode = match payload.mode.as_str() {
        "merge" => backup::ImportMode::Merge,
        "replace" => backup::ImportMode::Replace,
        _ => return Err("Modo de importación inválido.".into()),
    };
    let version = app.package_info().version.to_string();
    let date = payload.date.clone();
    let password = payload.password;
    let app_for_import = app.clone();
    let path_for_import = path.clone();
    let result = spawn_backup_blocking(move || {
        let state = app_for_import.state::<AppState>();
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        let safety_name = if mode == backup::ImportMode::Replace {
            Some(write_safety_copy(
                &log,
                &state.photos_dir,
                &safety_dir(&state.data_dir),
                &version,
                &date,
            )?)
        } else {
            None
        };
        let outcome = backup::import_backup_file_in(
            &mut log,
            &state.photos_dir,
            &path_for_import,
            password.as_deref(),
            mode,
            &docs,
        )
        .map_err(|e| e.to_string())?;
        refresh_widget_after_import(&state, &log);
        state.cloud.kick();
        let result = import_result_dto(outcome, safety_name.clone());
        if mode == backup::ImportMode::Replace {
            let _ = backup::prune_safety_copies(
                &safety_dir(&state.data_dir),
                3,
                safety_name.as_deref(),
            );
        }
        Ok(result)
    })
    .await;
    if result.is_ok() {
        document::cleanup_staged(&app, &path);
    }
    result
}

#[tauri::command]
async fn restore_safety_backup(
    app: tauri::AppHandle,
    payload: RestoreSafetyPayload,
) -> Result<ImportResultDto, String> {
    if !backend::is_valid_date(&payload.date) {
        return Err("Fecha inválida.".into());
    }
    let name = payload.name.trim().to_string();
    if !name.starts_with("soma-seguridad-")
        || !name.ends_with(".soma")
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
    {
        return Err("La copia de seguridad indicada no es válida.".into());
    }
    let docs = document::docs_cache_dir(&app)?;
    let app_state = app.clone();
    let dir = safety_dir(&app.state::<AppState>().data_dir);
    let version = app.package_info().version.to_string();
    let date = payload.date.clone();
    spawn_backup_blocking(move || {
        let root = std::fs::canonicalize(&dir)
            .map_err(|_| "No encontré la copia de seguridad.".to_string())?;
        let path = std::fs::canonicalize(dir.join(&name))
            .map_err(|_| "No encontré la copia de seguridad.".to_string())?;
        if !path.starts_with(&root) || !path.is_file() {
            return Err("La copia de seguridad indicada no es válida.".into());
        }
        let meta = std::fs::metadata(&path)
            .map_err(|_| "No pude leer la copia de seguridad.".to_string())?;
        if meta.len() > backup::MAX_BACKUP_FILE_BYTES {
            return Err("La copia de seguridad es demasiado grande.".into());
        }
        let state = app_state.state::<AppState>();
        let mut log = state.log.lock().map_err(|_| lock_err())?;
        let new_safety = write_safety_copy(
            &log,
            &state.photos_dir,
            &dir,
            &version,
            &date,
        )?;
        let outcome = backup::import_backup_file_in(
            &mut log,
            &state.photos_dir,
            &path,
            None,
            backup::ImportMode::Replace,
            &docs,
        )
        .map_err(|e| e.to_string())?;
        refresh_widget_after_import(&state, &log);
        state.cloud.kick();
        let result = import_result_dto(outcome, Some(new_safety.clone()));
        let _ = backup::prune_safety_copies(&dir, 3, Some(&new_safety));
        Ok(result)
    })
    .await
}

#[tauri::command]
fn cleanup_backup_file(
    app: tauri::AppHandle,
    payload: CleanupBackupPayload,
) -> Result<(), String> {
    if let Ok(path) = document::validate_staged_path(&app, &payload.path) {
        document::cleanup_staged(&app, &path);
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(installer::init())
        .plugin(document::init())
        .plugin(photo::init())
        .plugin(widget_plugin::init())
        .plugin(stt::init())
        .plugin(vault_plugin::init())
        .plugin(cloud::google_plugin::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let photos_dir = dir.join("photos");
            std::fs::create_dir_all(&photos_dir)?;
            let log = Mutex::new(MealLog::open(dir.join("soma.db"))?);
            let vault: Arc<dyn SecretVault> = {
                #[cfg(target_os = "android")]
                {
                    if let Some(handle) = app.try_state::<vault_plugin::VaultHandle>() {
                        Arc::new(secrets::AndroidVault::new(handle.0.clone()))
                    } else {
                        Arc::new(secrets::UnavailableVault)
                    }
                }
                #[cfg(not(target_os = "android"))]
                {
                    Arc::new(secrets::UnavailableVault)
                }
            };
            let migration = secrets::migrate_startup(&log, vault.as_ref());
            if migration.failed > 0 || migration.scrub_pending {
                eprintln!(
                    "Aviso: quedaron claves pendientes de migrar o limpiar (fallidas: {}, limpieza pendiente: {}).",
                    migration.failed, migration.scrub_pending
                );
            }
            {
                let guard = log
                    .lock()
                    .map_err(|_| std::io::Error::other("estado local bloqueado"))?;
                if let Err(err) = backup::recover_photos(&guard, &photos_dir) {
                    eprintln!("No pude recuperar las fotos pendientes: {err}");
                }
            }
            document::cleanup_stale_files(&app.handle().clone());
            let cloud = cloud::start_worker(
                &app.handle().clone(),
                dir.join("soma.db"),
                photos_dir.clone(),
                dir.clone(),
                vault.clone(),
            )
            .unwrap_or_else(|err| {
                // The cloud is optional: never keep the app from opening.
                eprintln!("Cuenta y nube no disponibles: {err}");
                cloud::CloudService::disabled()
            });
            let free_ai = free_ai::production_for(&app.handle().clone(), vault.clone());
            app.manage(AppState {
                log,
                photos_dir,
                data_dir: dir.clone(),
                vault,
                cloud,
                free_ai,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_today,
            load_settings,
            save_settings,
            delete_ai_key,
            refresh_ai_models,
            analyze_photo,
            analyze_text,
            recognize_machines,
            save_meal,
            delete_meal,
            save_photo,
            share_photo,
            load_plan_overview,
            load_history,
            load_weight_series,
            save_plan,
            save_measurement,
            load_routine,
            generate_routine,
            save_routine,
            resolve_routine_references,
            exercise_image,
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
            updater::open_privacy_policy,
            stt::transcribe_audio,
            stt::cancel_transcription,
            stt::release_stt_model,
            models::stt_models_list,
            models::stt_model_download,
            models::stt_model_cancel_download,
            models::stt_model_delete,
            models::stt_model_select,
            models::stt_model_test,
            load_backup_summary,
            export_backup,
            share_backup,
            pick_backup_file,
            preview_backup_file,
            import_backup_file,
            restore_safety_backup,
            cleanup_backup_file,
            cloud::cloud_status,
            cloud::cloud_sign_in,
            cloud::cloud_create,
            cloud::cloud_enter,
            cloud::cloud_cancel_setup,
            cloud::cloud_sync_now,
            cloud::cloud_sign_out,
            cloud::cloud_delete_account,
            free_ai::free_ai_status,
            free_ai::free_ai_activate,
            free_ai::free_ai_deactivate,
            updater::open_ai_studio,
            tutorial::tutorial_status,
            tutorial::tutorial_begin,
            tutorial::tutorial_set_state,
            tutorial::tutorial_check_key,
            tutorial::tutorial_save_key
        ])
        .build(tauri::generate_context!())
        .expect("error while building sôma");
    app.run(|app_handle, event| {
        #[cfg(target_os = "android")]
        if let tauri::RunEvent::Resumed = event {
            app_handle.state::<AppState>().cloud.foreground();
        }
        #[cfg(not(target_os = "android"))]
        let _ = (app_handle, event);
    });
}

#[cfg(test)]
mod s31_settings_tests {
    use super::*;
    use secrets::{InMemoryVault, VaultFaults};
    use std::path::PathBuf;

    struct TempDb {
        path: PathBuf,
    }

    impl TempDb {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "soma-s31-{tag}-{}-{}.db",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
            }
            Self { path }
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
            }
        }
    }

    fn open_log(db: &TempDb) -> MealLog {
        MealLog::open(db.path.clone()).unwrap()
    }

    #[test]
    fn s47_region_error_does_not_clear_free_ai_session() {
        assert!(!free_ai_error_clears_session("region"));
        assert!(!free_ai_error_clears_session("daily_limit"));
        assert!(free_ai_error_clears_session("unauthorized"));
        assert!(free_ai_error_clears_session("consent_required"));
        let mapped = map_recognize_error(RecognizeError::FreeAi {
            code: "region".into(),
            message: calorias_core::adapters::openai::soma_error_message("region").into(),
        });
        assert_eq!(mapped.message, "sôma solo está disponible en Colombia por ahora.");
        assert_eq!(
            cloud::auth::AuthError::Closed.message_es(),
            "La IA gratis no está disponible por ahora. Usa tu propia clave en Ajustes."
        );
    }

    #[test]
    fn s48_closed_matrix_saved_provider_session_and_own_key() {
        let config = Some(cloud::CloudConfig {
            url: "http://127.0.0.1:1".to_string(),
            publishable_key: "publishable-test-key".to_string(),
            google_client_id: "web-client.apps.googleusercontent.com".to_string(),
        });
        let saved_providers = [None, Some("soma"), Some("gemini"), Some("openai"), Some("garbage")];
        // None = no session, Some(false) = signed out, Some(true) = usable.
        let sessions = [None, Some(false), Some(true)];
        for saved in saved_providers {
            for session in sessions {
                for has_key in [false, true] {
                    let db = TempDb::new("s48-matrix");
                    let log = Mutex::new(open_log(&db));
                    if let Some(saved) = saved {
                        log.lock().unwrap().set_setting(PROVIDER_SETTING, saved).unwrap();
                    }
                    let vault = std::sync::Arc::new(InMemoryVault::new());
                    if let Some(usable) = session {
                        let body = if usable {
                            serde_json::json!({
                                "access_token": "access",
                                "refresh_token": "refresh",
                                "expires_at_ms": 9_000_000,
                                "user_id": "user-1",
                                "email": "correo@ejemplo.com",
                                "signed_out": false
                            })
                        } else {
                            serde_json::json!({
                                "access_token": "",
                                "refresh_token": "",
                                "expires_at_ms": 0,
                                "user_id": "user-1",
                                "email": "correo@ejemplo.com",
                                "signed_out": true
                            })
                        };
                        vault
                            .set(free_ai::FREE_AI_SESSION_ENTRY, &body.to_string())
                            .unwrap();
                    }
                    if has_key {
                        vault.set("api_key", "AIza-own-key").unwrap();
                    }
                    let service = free_ai::FreeAiService::new_closed(
                        config.clone(),
                        vault.clone(),
                        std::sync::Arc::new(cloud::google_plugin::UnavailableGoogleSignIn),
                        std::sync::Arc::new(|| 0),
                    );
                    let session_usable = session == Some(true);
                    let expected_available =
                        saved == Some("soma") || session_usable;
                    let status = service.status(saved);
                    let label = format!("saved={saved:?} session={session:?} key={has_key}");
                    assert_eq!(status.available, expected_available, "{label}");
                    assert_eq!(status.active, session_usable, "{label}");
                    assert_eq!(service.available(saved), expected_available, "{label}");
                    let dto = settings_dto_with_vault_options(
                        &log,
                        vault.as_ref(),
                        status.available,
                        status.active,
                    )
                    .unwrap();
                    let expected_provider =
                        resolve_effective_provider(saved, has_key, expected_available);
                    assert_eq!(dto.provider, expected_provider.id(), "{label}");
                    let listed_soma =
                        dto.providers.iter().any(|entry| entry.provider == "soma");
                    assert_eq!(listed_soma, expected_available, "{label}");
                    assert!(!dto.key_notice.as_deref().unwrap_or("").contains("AIza"));
                    assert_eq!(
                        resolve_effective_provider(None, false, false),
                        AiProvider::Gemini,
                        "{label}"
                    );
                }
            }
        }
    }

    #[test]
    fn legacy_gemini_settings_migrate_without_leaking_keys() {
        let db = TempDb::new("legacy");
        let log = Mutex::new(open_log(&db));
        {
            let mut guard = log.lock().unwrap();
            guard
                .set_setting("api_key", "AIza-legacy-secret-key-1234567890")
                .unwrap();
            guard.set_setting("model", "gemini-3.8-flash").unwrap();
            guard.set_setting("adaptive", "false").unwrap();
            guard.set_setting("web_research", "false").unwrap();
        }
        let vault = InMemoryVault::new();
        let report = secrets::migrate_startup(&log, &vault);
        assert_eq!(report.migrated, 1);
        assert!(report.scrub_ok);
        assert_eq!(
            vault.get("api_key").unwrap().as_str(),
            "AIza-legacy-secret-key-1234567890"
        );
        {
            let guard = log.lock().unwrap();
            assert_eq!(guard.get_setting("api_key").unwrap(), None);
        }

        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        assert_eq!(dto.provider, "gemini");
        assert!(dto.has_api_key);
        assert_eq!(dto.model, "gemini-3.5-flash-lite");
        assert!(dto.model_notice.is_none());
        assert!(!dto.adaptive);
        assert!(!dto.web_research);
        assert!(dto.web_research_supported);
        let openai = dto
            .providers
            .iter()
            .find(|p| p.provider == "openai")
            .unwrap();
        assert!(!openai.has_api_key);
        assert_eq!(openai.model, "gpt-6-luna");
        assert!(!openai.web_research_supported);
        let anthropic = dto
            .providers
            .iter()
            .find(|p| p.provider == "anthropic")
            .unwrap();
        assert!(!anthropic.has_api_key);
        assert_eq!(anthropic.model, "claude-sonnet-5-5");

        let serialized = serde_json::to_string(&dto).unwrap();
        assert!(!serialized.contains("legacy-secret"));
        assert!(!serialized.contains("AIza-"));
        assert!(!serialized.contains("\"api_key\""));
        assert!(serialized.contains("\"has_api_key\""));
        let guard = log.lock().unwrap();
        assert_eq!(
            guard.get_setting("model").unwrap().as_deref(),
            Some("gemini-3.8-flash")
        );
        assert_eq!(guard.get_setting("api_key").unwrap(), None);
    }

    #[test]
    fn legacy_free_text_gemini_model_and_key_survive_loading_settings() {
        let db = TempDb::new("freetext");
        let log = Mutex::new(open_log(&db));
        {
            let mut guard = log.lock().unwrap();
            guard
                .set_setting("api_key", "AIza-legacy-key-1234567890abcdef")
                .unwrap();
            guard.set_setting("model", "gemini-2.5-pro").unwrap();
        }
        let vault = InMemoryVault::new();
        secrets::migrate_startup(&log, &vault);
        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        assert_eq!(dto.provider, "gemini");
        assert!(dto.has_api_key);
        assert_eq!(dto.model, "gemini-2.5-pro");
        assert!(dto.model_notice.is_none());
        let gemini = dto.providers.iter().find(|p| p.provider == "gemini").unwrap();
        assert!(gemini.models.iter().all(|m| m.id != "gemini-2.5-pro"));
        let guard = log.lock().unwrap();
        assert_eq!(
            guard.get_setting("model").unwrap().as_deref(),
            Some("gemini-2.5-pro")
        );
        assert_eq!(guard.get_setting("api_key").unwrap(), None);
        drop(guard);
        assert_eq!(
            vault.get("api_key").unwrap().as_str(),
            "AIza-legacy-key-1234567890abcdef"
        );
        let serialized = serde_json::to_string(&dto).unwrap();
        assert!(!serialized.contains("AIza-legacy-key"));
    }

    #[test]
    fn switching_provider_preserves_every_providers_key_and_model() {
        let db = TempDb::new("switch");
        let log = Mutex::new(open_log(&db));
        let vault = InMemoryVault::new();
        let payload = |provider: &str, key: &str, model: &str| SaveSettingsPayload {
            goal_kcal: None,
            provider: provider.into(),
            api_key: key.into(),
            model: model.into(),
            adaptive: true,
            web_research: true,
        };
        save_settings_with_vault(
            &log,
            &vault,
            &payload("gemini", "AIza-gemini-key-1234567890abcdef", "gemini-3.5-flash"),
        )
        .unwrap();
        save_settings_with_vault(
            &log,
            &vault,
            &payload("openai", "sk-proj-openai-key-1234567890abcdef", "gpt-6.1-terra"),
        )
        .unwrap();
        save_settings_with_vault(
            &log,
            &vault,
            &payload("anthropic", "sk-ant-anthropic-key-1234567890abcdef", "claude-haiku-5-5"),
        )
        .unwrap();
        save_settings_with_vault(&log, &vault, &payload("openai", "", "gpt-6-luna")).unwrap();
        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        assert_eq!(dto.provider, "openai");
        assert!(dto.has_api_key);
        assert_eq!(dto.model, "gpt-6-luna");
        assert!(!dto.web_research_supported);
        for (provider, model) in [
            ("gemini", "gemini-3.5-flash"),
            ("openai", "gpt-6-luna"),
            ("anthropic", "claude-haiku-5-5"),
        ] {
            let entry = dto.providers.iter().find(|p| p.provider == provider).unwrap();
            assert!(entry.has_api_key, "{provider}");
            assert_eq!(entry.model, model);
        }
        // Keys live in the vault, never in the SQLite settings table.
        {
            let guard = log.lock().unwrap();
            for key in ["api_key", "api_key_openai", "api_key_anthropic"] {
                assert_eq!(guard.get_setting(key).unwrap(), None);
            }
        }
        assert_eq!(
            vault.get("api_key").unwrap().as_str(),
            "AIza-gemini-key-1234567890abcdef"
        );
        assert_eq!(
            vault.get("api_key_openai").unwrap().as_str(),
            "sk-proj-openai-key-1234567890abcdef"
        );
        assert_eq!(
            vault.get("api_key_anthropic").unwrap().as_str(),
            "sk-ant-anthropic-key-1234567890abcdef"
        );
        save_settings_with_vault(&log, &vault, &payload("gemini", "", "gemini-3.1-pro")).unwrap();
        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        assert_eq!(dto.provider, "gemini");
        assert!(dto.has_api_key);
        assert_eq!(dto.model, "gemini-3.1-pro");
        let openai = dto.providers.iter().find(|p| p.provider == "openai").unwrap();
        assert!(openai.has_api_key);
        let serialized = serde_json::to_string(&dto).unwrap();
        for secret in [
            "AIza-gemini-key",
            "sk-proj-openai-key",
            "sk-ant-anthropic-key",
        ] {
            assert!(!serialized.contains(secret), "leaked {secret}");
        }
        assert!(serialized.contains("has_api_key"));
    }

    #[test]
    fn refreshed_list_falls_back_with_notice_without_overwriting_until_save() {
        let db = TempDb::new("fallback");
        let log = Mutex::new(open_log(&db));
        let vault = InMemoryVault::new();
        let invalid = SaveSettingsPayload {
            goal_kcal: None,
            provider: "otro".into(),
            api_key: "x".into(),
            model: "gpt-6-luna".into(),
            adaptive: true,
            web_research: true,
        };
        assert!(save_settings_with_vault(&log, &vault, &invalid).is_err());
        assert_eq!(vault.entry_count(), 0);
        {
            let guard = log.lock().unwrap();
            assert!(guard.get_setting(PROVIDER_SETTING).unwrap().is_none());
        }

        let refreshed = serde_json::to_string(&vec![
            calorias_core::recognition::AiModelOption {
                id: "gpt-6-luna".into(),
                label: "GPT-6 Luna".into(),
            },
            calorias_core::recognition::AiModelOption {
                id: "gpt-6.1-terra".into(),
                label: "GPT-6.1 Terra".into(),
            },
        ])
        .unwrap();
        log.lock().unwrap().set_setting("models_openai", &refreshed).unwrap();
        let payload = SaveSettingsPayload {
            goal_kcal: None,
            provider: "openai".into(),
            api_key: "sk-openai-secret-1234567890".into(),
            model: "gpt-6.2-sol".into(),
            adaptive: true,
            web_research: true,
        };
        save_settings_with_vault(&log, &vault, &payload).unwrap();
        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        assert_eq!(dto.model, "gpt-6-luna");
        assert_eq!(
            dto.model_notice.as_deref(),
            Some(backend::MODEL_FALLBACK_NOTICE)
        );
        assert_eq!(
            log.lock().unwrap().get_setting("model_openai").unwrap().as_deref(),
            Some("gpt-6.2-sol")
        );
        let again = settings_dto_with_vault(&log, &vault).unwrap();
        assert_eq!(again.model, "gpt-6-luna");
        assert_eq!(
            again.model_notice.as_deref(),
            Some(backend::MODEL_FALLBACK_NOTICE)
        );
        let serialized = serde_json::to_string(&again).unwrap();
        assert!(!serialized.contains("sk-openai-secret"));

        let saved = SaveSettingsPayload {
            goal_kcal: None,
            provider: "openai".into(),
            api_key: String::new(),
            model: again.model.clone(),
            adaptive: true,
            web_research: true,
        };
        save_settings_with_vault(&log, &vault, &saved).unwrap();
        let after_save = settings_dto_with_vault(&log, &vault).unwrap();
        assert_eq!(after_save.model, "gpt-6-luna");
        assert!(after_save.model_notice.is_none());
    }

    #[test]
    fn deleting_one_provider_key_keeps_other_keys_and_serialized_settings_safe() {
        let db = TempDb::new("deletekey");
        let log = Mutex::new(open_log(&db));
        let vault = InMemoryVault::new();
        let payload = |provider: &str, key: &str, model: &str| SaveSettingsPayload {
            goal_kcal: None,
            provider: provider.into(),
            api_key: key.into(),
            model: model.into(),
            adaptive: true,
            web_research: true,
        };
        save_settings_with_vault(
            &log,
            &vault,
            &payload("gemini", "AIza-gemini-key-1234567890abcdef", "gemini-3.5-flash-lite"),
        )
        .unwrap();
        save_settings_with_vault(
            &log,
            &vault,
            &payload("openai", "sk-proj-openai-key-1234567890abcdef", "gpt-6-luna"),
        )
        .unwrap();
        save_settings_with_vault(
            &log,
            &vault,
            &payload("anthropic", "sk-ant-anthropic-key-1234567890abcdef", "claude-sonnet-5-5"),
        )
        .unwrap();

        delete_provider_key(&log, &vault, AiProvider::OpenAi).unwrap();
        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        let key_state = |id: &str| {
            dto.providers
                .iter()
                .find(|p| p.provider == id)
                .unwrap()
                .has_api_key
        };
        assert!(!key_state("openai"));
        assert!(key_state("gemini"));
        assert!(key_state("anthropic"));
        assert_eq!(
            vault.get("api_key").unwrap().as_str(),
            "AIza-gemini-key-1234567890abcdef"
        );
        assert_eq!(
            vault.get("api_key_anthropic").unwrap().as_str(),
            "sk-ant-anthropic-key-1234567890abcdef"
        );
        assert!(vault.get("api_key_openai").is_err());
        let serialized = serde_json::to_string(&dto).unwrap();
        assert!(!serialized.contains("AIza-gemini-key"));
        assert!(!serialized.contains("sk-ant-anthropic-key"));
        assert!(!serialized.contains("sk-proj-openai-key"));
    }

    #[test]
    fn missing_provider_key_message_matches_provider() {
        let db = TempDb::new("missing");
        let log = Mutex::new(open_log(&db));
        log.lock().unwrap().set_setting(PROVIDER_SETTING, "anthropic").unwrap();
        let vault = InMemoryVault::new();
        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        assert_eq!(dto.provider, "anthropic");
        assert!(!dto.has_api_key);
        assert!(!dto.web_research_supported);
        assert_eq!(
            missing_provider_key_message(AiProvider::Anthropic),
            "Falta tu clave de Anthropic."
        );
    }

    #[test]
    fn host_build_refuses_to_persist_and_keeps_key_out_of_sqlite() {
        let db = TempDb::new("hostrefuse");
        let log = Mutex::new(open_log(&db));
        let vault = secrets::UnavailableVault;
        let payload = SaveSettingsPayload {
            goal_kcal: None,
            provider: "gemini".into(),
            api_key: "AIza-host-secret-1234567890".into(),
            model: "gemini-3.5-flash-lite".into(),
            adaptive: true,
            web_research: true,
        };
        let err = save_settings_with_vault(&log, &vault, &payload).unwrap_err();
        assert!(!err.contains("AIza-host-secret"));
        let guard = log.lock().unwrap();
        assert_eq!(guard.get_setting("api_key").unwrap(), None);
        assert_eq!(guard.get_setting(PROVIDER_SETTING).unwrap(), None);
        drop(guard);
        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        assert!(!dto.has_api_key);
    }

    #[test]
    fn permanently_undecryptable_key_reports_false_and_exact_message_without_crashing() {
        let db = TempDb::new("undecryptable");
        let log = Mutex::new(open_log(&db));
        let vault = InMemoryVault::new();
        vault.set("api_key", "AIza-undecryptable-1234567890").unwrap();
        vault.set_faults(VaultFaults {
            permanent_on_get: true,
            ..Default::default()
        });
        let dto = settings_dto_with_vault(&log, &vault).unwrap();
        assert!(!dto.has_api_key);
        assert_eq!(
            dto.key_notice.as_deref(),
            Some("No pude leer tu clave guardada. Escríbela de nuevo en Ajustes.")
        );
        assert_eq!(
            dto.model_notice.as_deref(),
            Some("No pude leer tu clave guardada. Escríbela de nuevo en Ajustes.")
        );
        let serialized = serde_json::to_string(&dto).unwrap();
        assert!(!serialized.contains("AIza-undecryptable"));
        // Using the key fails with the same message and never crashes.
        let err = recognizer_settings_with(&log, &vault).unwrap_err();
        assert_eq!(err.kind, "missingKey");
        assert_eq!(
            err.message,
            "No pude leer tu clave guardada. Escríbela de nuevo en Ajustes."
        );
    }
}

#[cfg(test)]
mod meal_photo_persistence_tests {
    use super::persist_meal_photo;

    #[test]
    fn saving_without_photo_removes_inherited_file() {
        let dir = std::env::temp_dir().join(format!(
            "soma-meal-photo-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let orphan = dir.join("7.dataurl");
        std::fs::write(&orphan, "data:image/png;base64,AAAA").unwrap();
        persist_meal_photo(&dir, 7, None);
        assert!(!orphan.exists());
        persist_meal_photo(&dir, 8, Some("data:image/png;base64,AAAA"));
        assert!(dir.join("8.dataurl").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
