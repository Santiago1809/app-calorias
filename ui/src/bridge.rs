//! Thin wasm bridge to the Tauri commands in `src-tauri`.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NutrientsDto {
    pub kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
}

impl From<NutrientsDto> for crate::logic::Nutrients {
    fn from(n: NutrientsDto) -> Self {
        Self {
            kcal: n.kcal,
            protein_g: n.protein_g,
            carbs_g: n.carbs_g,
            fat_g: n.fat_g,
        }
    }
}

fn default_unit() -> String {
    "g".to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FoodSourceDto {
    Researched { title: String, url: String },
    Estimated,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FoodItemDto {
    pub name: String,
    pub grams: f64,
    #[serde(default = "default_unit")]
    pub unit: String,
    pub nutrients: NutrientsDto,
    #[serde(default)]
    pub source: Option<FoodSourceDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct MealDto {
    pub id: i64,
    pub eaten_at_unix: i64,
    pub photo: Option<String>,
    pub items: Vec<FoodItemDto>,
    pub totals: NutrientsDto,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct TodayDto {
    pub goal_kcal: f64,
    pub consumed: NutrientsDto,
    pub remaining_kcal: f64,
    pub has_api_key: bool,
    pub has_plan: bool,
    #[allow(dead_code)]
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub free_ai_available: bool,
    #[allow(dead_code)]
    #[serde(default)]
    pub free_ai_active: bool,
    pub meals: Vec<MealDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileDto {
    pub sex: String,
    pub birth_date: String,
    pub height_cm: f64,
    pub activity_level: String,
    pub goal: String,
    #[serde(default)]
    pub pace_kg_per_week: f64,
    #[serde(default)]
    pub target_weight_kg: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeasurementDto {
    pub date: String,
    pub weight_kg: f64,
    #[serde(default)]
    pub waist_cm: Option<f64>,
    #[serde(default)]
    pub neck_cm: Option<f64>,
    #[serde(default)]
    pub hip_cm: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct PersonalPlanDto {
    pub goal: String,
    pub target_kcal: f64,
    pub bmr_kcal: f64,
    pub activity_factor: f64,
    pub tdee_kcal: f64,
    #[serde(default)]
    pub tdee_formula: f64,
    #[serde(default)]
    pub tdee_observed: Option<f64>,
    #[serde(default)]
    pub adaptive_confidence: f64,
    #[serde(default)]
    pub adaptive_days: u32,
    pub applied_daily_adjustment_kcal: f64,
    pub adjusted: bool,
    pub cap_applied: bool,
    pub floor_applied: bool,
    pub safety_floor_kcal: f64,
    pub weeks_to_target: Option<f64>,
    pub bmi: f64,
    pub bmi_category: String,
    pub waist_to_height_ratio: Option<f64>,
    pub waist_to_height_category: Option<String>,
    pub body_fat_percent: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ProgressSummaryDto {
    pub first_measurement: MeasurementDto,
    pub latest_measurement: MeasurementDto,
    pub weight_change_kg: f64,
    pub waist_change_cm: Option<f64>,
    pub average_weekly_weight_change_kg: Option<f64>,
    pub days_between: i64,
    pub measurements_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct PlanOverviewDto {
    pub profile: Option<ProfileDto>,
    pub latest_measurement: Option<MeasurementDto>,
    pub measurements: Vec<MeasurementDto>,
    pub progress: Option<ProgressSummaryDto>,
    pub plan: Option<PersonalPlanDto>,
    pub fallback_goal_kcal: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DayStatusDto {
    InGoal,
    Over { excess_kcal: f64 },
    NoLog,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HistoryDayDto {
    pub date: String,
    pub kcal: Option<f64>,
    pub goal_kcal: f64,
    pub status: DayStatusDto,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HistoryReportDto {
    #[serde(default)]
    pub range: String,
    #[serde(default)]
    pub days: Vec<HistoryDayDto>,
    #[serde(default)]
    pub days_in_goal: u32,
    #[serde(default)]
    pub days_over: u32,
    #[serde(default)]
    pub average_kcal: Option<f64>,
    #[serde(default)]
    pub streak_days: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct WeightSeriesDto {
    #[serde(default)]
    pub range: String,
    #[serde(default)]
    pub measurements: Vec<MeasurementDto>,
    #[serde(default)]
    pub progress: Option<ProgressSummaryDto>,
}

fn default_adaptive() -> bool {
    true
}

fn default_web_research() -> bool {
    true
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelOptionDto {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ProviderSettingsDto {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub has_api_key: bool,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub models: Vec<ModelOptionDto>,
    #[serde(default)]
    pub model_notice: Option<String>,
    #[serde(default = "default_web_research")]
    pub web_research_supported: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SettingsDto {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub has_api_key: bool,
    pub model: String,
    #[serde(default)]
    pub models: Vec<ModelOptionDto>,
    #[serde(default)]
    pub model_notice: Option<String>,
    #[serde(default = "default_adaptive")]
    pub adaptive: bool,
    #[serde(default = "default_web_research")]
    pub web_research: bool,
    #[serde(default = "default_web_research")]
    pub web_research_supported: bool,
    #[serde(default)]
    pub providers: Vec<ProviderSettingsDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ModelListDto {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub models: Vec<ModelOptionDto>,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub model_notice: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoutinePreferencesDto {
    pub days_per_week: u8,
    pub level: String,
    pub session_minutes: u16,
    pub equipment: String,
    #[serde(default)]
    pub limitations: Option<String>,
    #[serde(default)]
    pub machines: Vec<String>,
}

impl Default for RoutinePreferencesDto {
    fn default() -> Self {
        Self {
            days_per_week: 4,
            level: "beginner".into(),
            session_minutes: 60,
            equipment: "full_gym".into(),
            limitations: None,
            machines: Vec::new(),
        }
    }
}

fn default_strength_kind() -> String {
    "strength".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExerciseDto {
    pub name: String,
    pub sets: u8,
    pub reps: String,
    #[serde(default = "default_strength_kind")]
    pub kind: String,
    #[serde(default)]
    pub reference_id: Option<String>,
    #[serde(default)]
    pub rest_seconds: Option<u16>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Default for ExerciseDto {
    fn default() -> Self {
        Self {
            name: String::new(),
            sets: 0,
            reps: String::new(),
            kind: default_strength_kind(),
            reference_id: None,
            rest_seconds: None,
            notes: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ExerciseImageDto {
    pub reference_id: String,
    pub frame: u8,
    pub data_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoutineDayDto {
    pub label: String,
    pub focus: String,
    #[serde(default)]
    pub warmup: Option<String>,
    pub exercises: Vec<ExerciseDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoutineDto {
    pub name: String,
    pub summary: String,
    pub goal: String,
    #[serde(default)]
    pub days_per_week: u8,
    pub days: Vec<RoutineDayDto>,
    pub progression: String,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoutineRecordDto {
    pub routine: RoutineDto,
    pub preferences: RoutinePreferencesDto,
    pub generated_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct RoutineStateDto {
    pub record: Option<RoutineRecordDto>,
    pub preferences: RoutinePreferencesDto,
    pub corrupt_message: Option<String>,
    pub has_api_key: bool,
    pub can_generate: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct AnalyzeErrorDto {
    pub kind: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BarcodeProductDto {
    pub barcode: String,
    pub name: String,
    pub brand: Option<String>,
    pub per_100g: Option<NutrientsDto>,
    pub serving_g: Option<f64>,
    pub package_g: Option<f64>,
    #[serde(default = "default_unit")]
    pub unit: String,
    #[serde(default)]
    pub image_data_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BarcodeLookupDto {
    pub status: String,
    pub product: Option<BarcodeProductDto>,
    pub from_cache: bool,
    pub stale: bool,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct LabelReadingDto {
    pub name: Option<String>,
    pub per_100g: Option<NutrientsDto>,
    pub serving_g: Option<f64>,
    #[serde(default = "default_unit")]
    pub unit: String,
}

#[derive(Serialize)]
struct LoadTodayPayload<'a> {
    date: &'a str,
}

#[derive(Serialize)]
struct AnalyzePayload<'a> {
    data_url: &'a str,
}

#[derive(Serialize)]
struct AnalyzeTextPayload<'a> {
    description: &'a str,
}

#[derive(Serialize)]
struct RecognizeMachinesPayload<'a> {
    images: &'a [String],
}

#[derive(Serialize)]
struct LookupBarcodePayload<'a> {
    barcode: &'a str,
}

#[derive(Serialize)]
struct CustomNutrientsPayload {
    kcal: Option<f64>,
    protein_g: Option<f64>,
    carbs_g: Option<f64>,
    fat_g: Option<f64>,
}

#[derive(Serialize)]
struct SaveCustomProductPayload<'a> {
    barcode: &'a str,
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    brand: Option<&'a str>,
    per_100g: CustomNutrientsPayload,
    #[serde(skip_serializing_if = "Option::is_none")]
    serving_g: Option<f64>,
    unit: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct NewCustomProduct<'a> {
    pub barcode: &'a str,
    pub name: &'a str,
    pub brand: Option<&'a str>,
    pub kcal: Option<f64>,
    pub protein_g: Option<f64>,
    pub carbs_g: Option<f64>,
    pub fat_g: Option<f64>,
    pub serving_g: Option<f64>,
    pub unit: &'a str,
}

#[derive(Serialize)]
struct DeleteCustomProductPayload<'a> {
    barcode: &'a str,
}

#[derive(Serialize)]
struct SaveSettingsPayload<'a> {
    provider: &'a str,
    api_key: &'a str,
    model: &'a str,
    adaptive: bool,
    web_research: bool,
}

#[derive(Serialize)]
struct RefreshModelsPayload<'a> {
    provider: &'a str,
    api_key: &'a str,
}

#[derive(Serialize)]
struct DeleteAiKeyPayload<'a> {
    provider: &'a str,
}

#[derive(Serialize)]
struct DatePayload<'a> {
    date: &'a str,
}

#[derive(Serialize)]
struct RangePayload<'a> {
    date: &'a str,
    range: &'a str,
}

#[derive(Serialize)]
struct SavePlanPayload<'a> {
    profile: &'a ProfileDto,
    measurement: &'a MeasurementDto,
    today: &'a str,
}

#[derive(Serialize)]
struct SaveMeasurementPayload<'a> {
    measurement: &'a MeasurementDto,
    today: &'a str,
}

#[derive(Serialize)]
pub struct SaveItemPayload {
    pub name: String,
    pub grams: f64,
    pub original_grams: f64,
    pub unit: String,
    pub nutrients: NutrientsDto,
}

#[derive(Serialize)]
struct SaveMealPayload<'a> {
    date: &'a str,
    eaten_at_unix: i64,
    photo: Option<&'a str>,
    items: &'a [SaveItemPayload],
}

#[derive(Serialize)]
struct DeleteMealPayload {
    id: i64,
}

#[derive(Serialize)]
struct LoadRoutinePayload<'a> {
    date: &'a str,
}

#[derive(Serialize)]
struct GenerateRoutinePayload<'a> {
    today: &'a str,
    preferences: &'a RoutinePreferencesDto,
}

#[derive(Serialize)]
struct SaveRoutinePayload<'a> {
    record: &'a RoutineRecordDto,
    expected_current: Option<&'a RoutineRecordDto>,
}

#[derive(Serialize)]
struct ExerciseImagePayload<'a> {
    reference_id: &'a str,
    frame: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct UpdateCheckDto {
    pub current_version: String,
    pub latest_version: String,
    pub available: bool,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    pub apk_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct InstallOutcomeDto {
    #[serde(default)]
    pub needs_permission: bool,
}

#[derive(Serialize)]
struct InstallUpdatePayload<'a> {
    path: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BackupSummaryDto {
    #[serde(default)]
    pub meals: u64,
    #[serde(default)]
    pub measurements: u64,
    #[serde(default)]
    pub routines: u64,
    #[serde(default)]
    pub custom_products: u64,
    #[serde(default)]
    pub exercise_logs: u64,
    #[serde(default)]
    pub goals: u64,
    #[serde(default)]
    pub photos: u64,
    #[serde(default)]
    pub photo_bytes: u64,
    #[serde(default)]
    pub first_date: Option<String>,
    #[serde(default)]
    pub last_date: Option<String>,
    #[serde(default)]
    pub latest_safety: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BackupCountsDto {
    #[serde(default)]
    pub meals: u64,
    #[serde(default)]
    pub measurements: u64,
    #[serde(default)]
    pub routines: u64,
    #[serde(default)]
    pub custom_products: u64,
    #[serde(default)]
    pub exercise_logs: u64,
    #[serde(default)]
    pub goals: u64,
    #[serde(default)]
    pub photos: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BackupPreviewDto {
    #[serde(default)]
    pub encrypted: bool,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub counts: BackupCountsDto,
    #[serde(default)]
    pub first_date: Option<String>,
    #[serde(default)]
    pub last_date: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct DocumentOutcomeDto {
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub skipped_photos: u64,
    #[serde(default)]
    pub skipped_rows: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct PickBackupDto {
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ImportResultDto {
    #[serde(default)]
    pub replaced: bool,
    #[serde(default)]
    pub added_meals: u64,
    #[serde(default)]
    pub skipped_meals: u64,
    #[serde(default)]
    pub added_measurements: u64,
    #[serde(default)]
    pub added_goals: u64,
    #[serde(default)]
    pub added_custom_products: u64,
    #[serde(default)]
    pub added_exercise_logs: u64,
    #[serde(default)]
    pub photos_written: u64,
    #[serde(default)]
    pub safety_name: Option<String>,
}

#[derive(Serialize)]
struct ExportBackupPayload<'a> {
    include_photos: bool,
    password: Option<&'a str>,
    date: &'a str,
}

#[derive(Serialize)]
struct PreviewBackupPayload<'a> {
    path: &'a str,
    password: Option<&'a str>,
}

#[derive(Serialize)]
struct ImportBackupPayload<'a> {
    path: &'a str,
    password: Option<&'a str>,
    mode: &'a str,
    date: &'a str,
}

#[derive(Serialize)]
struct RestoreSafetyPayload<'a> {
    name: &'a str,
    date: &'a str,
}

#[derive(Serialize)]
struct CleanupBackupPayload<'a> {
    path: &'a str,
}

fn js_err(value: JsValue) -> String {
    value
        .as_string()
        .or_else(|| js_sys::JSON::stringify(&value).ok().and_then(|s| s.as_string()))
        .unwrap_or_else(|| "Error inesperado".into())
}

async fn invoke_raw(cmd: &str, args: JsValue) -> Result<JsValue, JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let tauri = ["__TAURI__", "__TAURI_INTERNALS__"]
        .iter()
        .find_map(|name| {
            js_sys::Reflect::get(&window, &JsValue::from_str(name))
                .ok()
                .filter(|v| !v.is_undefined() && !v.is_null())
        })
        .ok_or_else(|| JsValue::from_str("Tauri no está disponible"))?;
    let core = js_sys::Reflect::get(&tauri, &JsValue::from_str("core"))
        .ok()
        .filter(|v| !v.is_undefined() && !v.is_null());
    let holder = core.unwrap_or_else(|| tauri.clone());
    let invoke_fn = js_sys::Reflect::get(&holder, &JsValue::from_str("invoke"))
        .ok()
        .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        .ok_or_else(|| JsValue::from_str("Tauri invoke no está disponible"))?;
    let promise = invoke_fn
        .call2(&holder, &JsValue::from_str(cmd), &args)?
        .dyn_into::<js_sys::Promise>()?;
    JsFuture::from(promise).await
}

async fn invoke<T: DeserializeOwned>(cmd: &str, payload: Option<JsValue>) -> Result<T, String> {
    let args = js_sys::Object::new();
    if let Some(payload) = payload {
        let key = JsValue::from_str("payload");
        js_sys::Reflect::set(&args, &key, &payload).map_err(js_err)?;
    }
    let value = invoke_raw(cmd, args.into()).await.map_err(js_err)?;
    serde_wasm_bindgen::from_value(value).map_err(|e| e.to_string())
}

fn payload_of<T: Serialize>(payload: &T) -> Result<JsValue, String> {
    serde_wasm_bindgen::to_value(payload).map_err(|e| e.to_string())
}

pub async fn load_today(date: &str) -> Result<TodayDto, String> {
    let payload = payload_of(&LoadTodayPayload { date })?;
    invoke("load_today", Some(payload)).await
}

pub async fn load_settings() -> Result<SettingsDto, String> {
    invoke("load_settings", None).await
}

pub async fn save_settings(
    provider: &str,
    api_key: &str,
    model: &str,
    adaptive: bool,
    web_research: bool,
) -> Result<(), String> {
    let payload = payload_of(&SaveSettingsPayload {
        provider,
        api_key,
        model,
        adaptive,
        web_research,
    })?;
    invoke::<serde::de::IgnoredAny>("save_settings", Some(payload))
        .await
        .map(|_| ())
}

pub async fn refresh_ai_models(
    provider: &str,
    api_key: &str,
) -> Result<ModelListDto, String> {
    let payload = payload_of(&RefreshModelsPayload { provider, api_key })?;
    invoke("refresh_ai_models", Some(payload)).await
}

pub async fn delete_ai_key(provider: &str) -> Result<(), String> {
    let payload = payload_of(&DeleteAiKeyPayload { provider })?;
    invoke::<serde::de::IgnoredAny>("delete_ai_key", Some(payload))
        .await
        .map(|_| ())
}

pub async fn load_plan_overview(date: &str) -> Result<PlanOverviewDto, String> {
    let payload = payload_of(&DatePayload { date })?;
    invoke("load_plan_overview", Some(payload)).await
}

pub async fn save_plan(
    profile: &ProfileDto,
    measurement: &MeasurementDto,
    today: &str,
) -> Result<PlanOverviewDto, String> {
    let payload = payload_of(&SavePlanPayload {
        profile,
        measurement,
        today,
    })?;
    invoke("save_plan", Some(payload)).await
}

pub async fn save_measurement(
    measurement: &MeasurementDto,
    today: &str,
) -> Result<PlanOverviewDto, String> {
    let payload = payload_of(&SaveMeasurementPayload { measurement, today })?;
    invoke("save_measurement", Some(payload)).await
}

pub async fn load_history(date: &str, range: &str) -> Result<HistoryReportDto, String> {
    let payload = payload_of(&RangePayload { date, range })?;
    invoke("load_history", Some(payload)).await
}

pub async fn load_weight_series(date: &str, range: &str) -> Result<WeightSeriesDto, String> {
    let payload = payload_of(&RangePayload { date, range })?;
    invoke("load_weight_series", Some(payload)).await
}

pub async fn app_version() -> Result<String, String> {
    invoke("app_version", None).await
}

pub async fn check_update() -> Result<UpdateCheckDto, String> {
    invoke("check_update", None).await
}

pub async fn download_update() -> Result<String, String> {
    invoke("download_update", None).await
}

pub async fn install_update(path: &str) -> Result<InstallOutcomeDto, String> {
    let payload = payload_of(&InstallUpdatePayload { path })?;
    invoke("install_update", Some(payload)).await
}

pub async fn open_update_url() -> Result<(), String> {
    invoke::<serde::de::IgnoredAny>("open_update_url", None)
        .await
        .map(|_| ())
}

pub async fn open_privacy_policy() -> Result<(), String> {
    invoke::<serde::de::IgnoredAny>("open_privacy_policy", None)
        .await
        .map(|_| ())
}

async fn analyze_command(
    cmd: &str,
    payload: Result<JsValue, String>,
    prepare_error: &str,
) -> Result<Vec<FoodItemDto>, AnalyzeErrorDto> {
    let payload = match payload {
        Ok(p) => p,
        Err(message) => {
            return Err(AnalyzeErrorDto {
                kind: "badResponse".into(),
                message,
            });
        }
    };
    let args = js_sys::Object::new();
    if js_sys::Reflect::set(&args, &JsValue::from_str("payload"), &payload).is_err() {
        return Err(AnalyzeErrorDto {
            kind: "badResponse".into(),
            message: prepare_error.into(),
        });
    }
    match invoke_raw(cmd, args.into()).await {
        Ok(value) => serde_wasm_bindgen::from_value(value).map_err(|e| AnalyzeErrorDto {
            kind: "badResponse".into(),
            message: e.to_string(),
        }),
        Err(err) => {
            let fallback = js_err(err.clone());
            Err(serde_wasm_bindgen::from_value::<AnalyzeErrorDto>(err).unwrap_or(AnalyzeErrorDto {
                kind: "badResponse".into(),
                message: fallback,
            }))
        }
    }
}

pub async fn analyze_photo(data_url: &str) -> Result<Vec<FoodItemDto>, AnalyzeErrorDto> {
    analyze_command(
        "analyze_photo",
        payload_of(&AnalyzePayload { data_url }),
        "No pude preparar la foto.",
    )
    .await
}

pub async fn analyze_text(description: &str) -> Result<Vec<FoodItemDto>, AnalyzeErrorDto> {
    analyze_command(
        "analyze_text",
        payload_of(&AnalyzeTextPayload { description }),
        "No pude preparar la descripción.",
    )
    .await
}

pub async fn recognize_machines(images: &[String]) -> Result<Vec<String>, AnalyzeErrorDto> {
    invoke_error_command(
        "recognize_machines",
        payload_of(&RecognizeMachinesPayload { images }),
        "No pude preparar las fotos.",
    )
    .await
}

async fn invoke_error_command<T: DeserializeOwned>(
    cmd: &str,
    payload: Result<JsValue, String>,
    prepare_error: &str,
) -> Result<T, AnalyzeErrorDto> {
    let payload = match payload {
        Ok(p) => p,
        Err(message) => {
            return Err(AnalyzeErrorDto {
                kind: "badResponse".into(),
                message,
            });
        }
    };
    let args = js_sys::Object::new();
    if js_sys::Reflect::set(&args, &JsValue::from_str("payload"), &payload).is_err() {
        return Err(AnalyzeErrorDto {
            kind: "badResponse".into(),
            message: prepare_error.into(),
        });
    }
    match invoke_raw(cmd, args.into()).await {
        Ok(value) => serde_wasm_bindgen::from_value(value).map_err(|e| AnalyzeErrorDto {
            kind: "badResponse".into(),
            message: e.to_string(),
        }),
        Err(err) => {
            let fallback = js_err(err.clone());
            Err(serde_wasm_bindgen::from_value::<AnalyzeErrorDto>(err).unwrap_or(AnalyzeErrorDto {
                kind: "badResponse".into(),
                message: fallback,
            }))
        }
    }
}

pub async fn lookup_barcode(barcode: &str) -> Result<BarcodeLookupDto, String> {
    let payload = payload_of(&LookupBarcodePayload { barcode })?;
    invoke("lookup_barcode", Some(payload)).await
}

pub async fn decode_barcode_image(data_url: &str) -> Result<String, AnalyzeErrorDto> {
    invoke_error_command(
        "decode_barcode_image",
        payload_of(&AnalyzePayload { data_url }),
        "No pude preparar la foto.",
    )
    .await
}

pub async fn read_nutrition_label(data_url: &str) -> Result<LabelReadingDto, AnalyzeErrorDto> {
    invoke_error_command(
        "read_nutrition_label",
        payload_of(&AnalyzePayload { data_url }),
        "No pude preparar la foto.",
    )
    .await
}

pub async fn save_custom_product(
    product: NewCustomProduct<'_>,
) -> Result<BarcodeLookupDto, String> {
    let payload = payload_of(&SaveCustomProductPayload {
        barcode: product.barcode,
        name: product.name,
        brand: product.brand,
        per_100g: CustomNutrientsPayload {
            kcal: product.kcal,
            protein_g: product.protein_g,
            carbs_g: product.carbs_g,
            fat_g: product.fat_g,
        },
        serving_g: product.serving_g,
        unit: product.unit,
    })?;
    invoke("save_custom_product", Some(payload)).await
}

pub async fn delete_custom_product(barcode: &str) -> Result<(), String> {
    let payload = payload_of(&DeleteCustomProductPayload { barcode })?;
    invoke::<serde::de::IgnoredAny>("delete_custom_product", Some(payload))
        .await
        .map(|_| ())
}

pub async fn save_meal(
    date: &str,
    eaten_at_unix: i64,
    photo: Option<&str>,
    items: &[SaveItemPayload],
) -> Result<i64, String> {
    let payload = payload_of(&SaveMealPayload {
        date,
        eaten_at_unix,
        photo,
        items,
    })?;
    invoke("save_meal", Some(payload)).await
}

#[derive(Serialize)]
struct PhotoPayload {
    id: i64,
}

pub async fn save_photo(id: i64) -> Result<(), String> {
    let payload = payload_of(&PhotoPayload { id })?;
    invoke::<serde::de::IgnoredAny>("save_photo", Some(payload))
        .await
        .map(|_| ())
}

pub async fn share_photo(id: i64) -> Result<(), String> {
    let payload = payload_of(&PhotoPayload { id })?;
    invoke::<serde::de::IgnoredAny>("share_photo", Some(payload))
        .await
        .map(|_| ())
}

pub async fn delete_meal(id: i64) -> Result<(), String> {
    let payload = payload_of(&DeleteMealPayload { id })?;
    invoke::<serde::de::IgnoredAny>("delete_meal", Some(payload))
        .await
        .map(|_| ())
}

async fn load_image_element(data_url: &str) -> Option<web_sys::HtmlImageElement> {
    let img = web_sys::HtmlImageElement::new().ok()?;
    let img_for_events = img.clone();
    let img_for_src = img.clone();
    let promise = js_sys::Promise::new(&mut move |resolve, reject| {
        let img_onload = img_for_events.clone();
        let onload = Closure::once_into_js(move || {
            let _ = resolve.call1(&JsValue::UNDEFINED, &img_onload);
        });
        let onerror = Closure::once_into_js(move || {
            reject.call0(&JsValue::UNDEFINED).ok();
        });
        img_for_events.set_onload(Some(onload.unchecked_ref()));
        img_for_events.set_onerror(Some(onerror.unchecked_ref()));
        img_for_src.set_src(data_url);
    });
    JsFuture::from(promise)
        .await
        .ok()?
        .dyn_into::<web_sys::HtmlImageElement>()
        .ok()
}

async fn compress_image_data_url(data_url: &str, max_side: u32, quality: f64) -> Option<String> {
    let img = load_image_element(data_url).await?;
    let (width, height) = crate::logic::scaled_dimensions(
        img.natural_width(),
        img.natural_height(),
        max_side,
    );
    if width == 0 || height == 0 {
        return None;
    }
    let canvas = web_sys::window()?
        .document()?
        .create_element("canvas")
        .ok()?
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .ok()?;
    canvas.set_width(width);
    canvas.set_height(height);
    let context = canvas
        .get_context("2d")
        .ok()??
        .dyn_into::<web_sys::CanvasRenderingContext2d>()
        .ok()?;
    context
        .draw_image_with_html_image_element_and_dw_and_dh(
            &img,
            0.0,
            0.0,
            f64::from(width),
            f64::from(height),
        )
        .ok()?;
    let out = canvas
        .to_data_url_with_type_and_encoder_options(
            "image/jpeg",
            &JsValue::from_f64(quality),
        )
        .ok()?;
    if out.starts_with("data:image/jpeg;base64,") && out.len() > "data:image/jpeg;base64,".len() {
        Some(out)
    } else {
        None
    }
}

pub async fn read_file_data_url(input: &web_sys::HtmlInputElement) -> Option<String> {
    read_file_data_url_sized(
        input,
        crate::logic::MAX_PHOTO_SIDE,
        crate::logic::PHOTO_JPEG_QUALITY,
    )
    .await
}

pub async fn read_file_data_url_sized(
    input: &web_sys::HtmlInputElement,
    max_side: u32,
    quality: f64,
) -> Option<String> {
    read_file_data_urls_sized(input, max_side, quality, 1)
        .await
        .into_iter()
        .next()
}

/// Reads up to `max_files` chosen images, compressing each one. Skips unreadable files.
pub async fn read_file_data_urls_sized(
    input: &web_sys::HtmlInputElement,
    max_side: u32,
    quality: f64,
    max_files: u32,
) -> Vec<String> {
    let out = read_files_data_urls_sized_uncompressed(input, max_files).await;
    let mut compressed = Vec::new();
    for raw in out {
        compressed.push(compress_image_data_url(&raw, max_side, quality).await.unwrap_or(raw));
    }
    compressed
}

async fn read_files_data_urls_sized_uncompressed(
    input: &web_sys::HtmlInputElement,
    max_files: u32,
) -> Vec<String> {
    let Some(files) = input.files() else {
        return Vec::new();
    };
    let count = files.length().min(max_files);
    let mut out = Vec::new();
    for index in 0..count {
        let Some(file) = files.get(index) else {
            continue;
        };
        if let Some(data_url) = read_one_file_data_url(&file).await {
            out.push(data_url);
        }
    }
    input.set_value("");
    out
}

async fn read_one_file_data_url(file: &web_sys::File) -> Option<String> {
    let reader = web_sys::FileReader::new().ok()?;
    let reader_for_promise = reader.clone();
    let promise = js_sys::Promise::new(&mut move |resolve, reject| {
        let reject_onload = reject.clone();
        let reader_onload = reader_for_promise.clone();
        let onload = Closure::once_into_js(move || match reader_onload.result() {
            Ok(value) => {
                let _ = resolve.call1(&JsValue::UNDEFINED, &value);
            }
            Err(_) => {
                let _ = reject_onload.call0(&JsValue::UNDEFINED);
            }
        });
        let reader_onerror = reader_for_promise.clone();
        let onerror = Closure::once_into_js(move || {
            let _ = reader_onerror;
            reject.call0(&JsValue::UNDEFINED).ok();
        });
        reader_for_promise.set_onload(Some(onload.unchecked_ref()));
        reader_for_promise.set_onerror(Some(onerror.unchecked_ref()));
        let _ = reader_for_promise.read_as_data_url(file);
    });
    let raw = JsFuture::from(promise).await.ok()?.as_string()?;
    Some(raw)
}

fn local_now() -> js_sys::Date {
    js_sys::Date::new_0()
}

pub fn today_local_ymd() -> String {
    let d = local_now();
    crate::logic::format_ymd(
        d.get_full_year() as i32,
        d.get_month() + 1,
        d.get_date(),
    )
}

pub fn today_spanish() -> String {
    let d = local_now();
    crate::logic::spanish_date(
        d.get_full_year() as i32,
        d.get_month() + 1,
        d.get_date(),
    )
}

pub fn now_unix_secs() -> i64 {
    (js_sys::Date::now() / 1000.0).floor() as i64
}

pub fn local_offset_minutes() -> i32 {
    -(local_now().get_timezone_offset() as i32)
}

pub fn local_hhmm(unix_secs: i64) -> String {
    crate::logic::local_hhmm(unix_secs, local_offset_minutes())
}

pub async fn load_routine(date: &str) -> Result<RoutineStateDto, String> {
    let payload = payload_of(&LoadRoutinePayload { date })?;
    invoke("load_routine", Some(payload)).await
}

pub async fn generate_routine(
    today: &str,
    preferences: &RoutinePreferencesDto,
) -> Result<RoutineRecordDto, AnalyzeErrorDto> {
    let payload = payload_of(&GenerateRoutinePayload { today, preferences }).map_err(|message| {
        AnalyzeErrorDto {
            kind: "validation".into(),
            message,
        }
    })?;
    let args = js_sys::Object::new();
    if js_sys::Reflect::set(&args, &JsValue::from_str("payload"), &payload).is_err() {
        return Err(AnalyzeErrorDto {
            kind: "validation".into(),
            message: "No pude preparar las preferencias.".into(),
        });
    }
    match invoke_raw("generate_routine", args.into()).await {
        Ok(value) => serde_wasm_bindgen::from_value(value).map_err(|err| AnalyzeErrorDto {
            kind: "badResponse".into(),
            message: err.to_string(),
        }),
        Err(err) => {
            let fallback = js_err(err.clone());
            Err(serde_wasm_bindgen::from_value::<AnalyzeErrorDto>(err).unwrap_or(AnalyzeErrorDto {
                kind: "badResponse".into(),
                message: fallback,
            }))
        }
    }
}

pub async fn save_routine(
    record: &RoutineRecordDto,
    expected_current: Option<&RoutineRecordDto>,
) -> Result<RoutineRecordDto, AnalyzeErrorDto> {
    let payload = payload_of(&SaveRoutinePayload {
        record,
        expected_current,
    })
    .map_err(|message| AnalyzeErrorDto {
        kind: "validation".into(),
        message,
    })?;
    let args = js_sys::Object::new();
    if js_sys::Reflect::set(&args, &JsValue::from_str("payload"), &payload).is_err() {
        return Err(AnalyzeErrorDto {
            kind: "validation".into(),
            message: "No pude preparar la rutina.".into(),
        });
    }
    match invoke_raw("save_routine", args.into()).await {
        Ok(value) => serde_wasm_bindgen::from_value(value).map_err(|err| AnalyzeErrorDto {
            kind: "badResponse".into(),
            message: err.to_string(),
        }),
        Err(err) => {
            let fallback = js_err(err.clone());
            Err(serde_wasm_bindgen::from_value::<AnalyzeErrorDto>(err).unwrap_or(AnalyzeErrorDto {
                kind: "badResponse".into(),
                message: fallback,
            }))
        }
    }
}

pub async fn resolve_routine_references() -> Result<RoutineRecordDto, AnalyzeErrorDto> {
    let args = js_sys::Object::new();
    match invoke_raw("resolve_routine_references", args.into()).await {
        Ok(value) => serde_wasm_bindgen::from_value(value).map_err(|err| AnalyzeErrorDto {
            kind: "badResponse".into(),
            message: err.to_string(),
        }),
        Err(err) => {
            let fallback = js_err(err.clone());
            Err(serde_wasm_bindgen::from_value::<AnalyzeErrorDto>(err).unwrap_or(AnalyzeErrorDto {
                kind: "badResponse".into(),
                message: fallback,
            }))
        }
    }
}

pub async fn exercise_image(
    reference_id: &str,
    frame: u8,
) -> Result<ExerciseImageDto, AnalyzeErrorDto> {
    invoke_error_command(
        "exercise_image",
        payload_of(&ExerciseImagePayload { reference_id, frame }),
        "No pude preparar la imagen del ejercicio.",
    )
    .await
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ExerciseLogDto {
    pub date: String,
    pub day_index: u8,
    pub exercise_name: String,
    #[serde(default)]
    pub kg: Option<f64>,
    pub sets_mask: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct LastLoadDto {
    pub kg: f64,
    pub date: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ExerciseLastLoadDto {
    pub day_index: u8,
    pub exercise_name: String,
    pub normalized_name: String,
    #[serde(default)]
    pub last: Option<LastLoadDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct RoutineLogDto {
    pub date: String,
    pub logs: Vec<ExerciseLogDto>,
    pub last_loads: Vec<ExerciseLastLoadDto>,
}

#[derive(Serialize)]
struct LoadRoutineLogPayload<'a> {
    date: &'a str,
}

#[derive(Serialize)]
struct SaveExerciseLogPayload<'a> {
    date: &'a str,
    day_index: u8,
    exercise_name: &'a str,
    kg: Option<f64>,
    sets_mask: u16,
}

pub async fn load_routine_log(date: &str) -> Result<RoutineLogDto, String> {
    let payload = payload_of(&LoadRoutineLogPayload { date })?;
    invoke("load_routine_log", Some(payload)).await
}

pub async fn save_exercise_log(
    date: &str,
    day_index: u8,
    exercise_name: &str,
    kg: Option<f64>,
    sets_mask: u16,
) -> Result<ExerciseLogDto, String> {
    let payload = payload_of(&SaveExerciseLogPayload {
        date,
        day_index,
        exercise_name,
        kg,
        sets_mask,
    })?;
    invoke("save_exercise_log", Some(payload)).await
}

#[cfg(feature = "dictation")]
#[derive(Serialize)]
struct TranscribeAudioPayload<'a> {
    pcm_base64: &'a str,
    sample_rate: u32,
}

#[cfg(feature = "dictation")]
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct TranscribeAudioDto {
    pub text: String,
    pub duration_ms: u64,
}

#[cfg(feature = "dictation")]
pub async fn transcribe_audio(
    pcm_base64: &str,
    sample_rate: u32,
) -> Result<TranscribeAudioDto, String> {
    let payload = payload_of(&TranscribeAudioPayload {
        pcm_base64,
        sample_rate,
    })?;
    invoke("transcribe_audio", Some(payload)).await
}

#[cfg(feature = "dictation")]
pub async fn cancel_transcription() -> Result<(), String> {
    invoke::<serde::de::IgnoredAny>("cancel_transcription", None)
        .await
        .map(|_| ())
}

// ---------- modelos de voz descargables (S19 / T42) ----------

#[derive(Serialize)]
struct ModelIdPayload<'a> {
    id: &'a str,
}

#[derive(Serialize)]
struct ModelTestPayload<'a> {
    id: &'a str,
    pcm_base64: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct SttModelTestDto {
    pub text: String,
    pub load_ms: u64,
    pub decode_ms: u64,
    pub audio_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ModelProgressEvent {
    pub id: String,
    pub downloaded: u64,
    pub total: u64,
    pub pct: u8,
}

pub async fn stt_models_list() -> Result<Vec<crate::logic::VoiceModel>, String> {
    invoke("stt_models_list", None).await
}

pub async fn stt_model_download(id: &str) -> Result<(), String> {
    let payload = payload_of(&ModelIdPayload { id })?;
    invoke::<serde::de::IgnoredAny>("stt_model_download", Some(payload))
        .await
        .map(|_| ())
}

pub async fn stt_model_cancel_download(id: &str) -> Result<(), String> {
    let payload = payload_of(&ModelIdPayload { id })?;
    invoke::<serde::de::IgnoredAny>("stt_model_cancel_download", Some(payload))
        .await
        .map(|_| ())
}

pub async fn stt_model_delete(id: &str) -> Result<(), String> {
    let payload = payload_of(&ModelIdPayload { id })?;
    invoke::<serde::de::IgnoredAny>("stt_model_delete", Some(payload))
        .await
        .map(|_| ())
}

pub async fn stt_model_select(id: &str) -> Result<(), String> {
    let payload = payload_of(&ModelIdPayload { id })?;
    invoke::<serde::de::IgnoredAny>("stt_model_select", Some(payload))
        .await
        .map(|_| ())
}

pub async fn stt_model_test(id: &str, pcm_base64: &str) -> Result<SttModelTestDto, String> {
    let payload = payload_of(&ModelTestPayload { id, pcm_base64 })?;
    invoke("stt_model_test", Some(payload)).await
}

/// Keeps the `stt-model-progress` Tauri listener alive until dropped.
pub struct ModelProgressListener {
    _callback: Closure<dyn FnMut(JsValue)>,
    unlisten: Option<js_sys::Function>,
}

impl Drop for ModelProgressListener {
    fn drop(&mut self) {
        if let Some(unlisten) = self.unlisten.take() {
            let _ = unlisten.call0(&JsValue::UNDEFINED);
        }
    }
}

pub async fn listen_model_progress<F: Fn(ModelProgressEvent) + 'static>(
    handler: F,
) -> Option<ModelProgressListener> {
    let window = web_sys::window()?;
    let tauri = ["__TAURI__", "__TAURI_INTERNALS__"]
        .iter()
        .find_map(|name| {
            js_sys::Reflect::get(&window, &JsValue::from_str(name))
                .ok()
                .filter(|v| !v.is_undefined() && !v.is_null())
        })?;
    let event = js_sys::Reflect::get(&tauri, &JsValue::from_str("event"))
        .ok()
        .filter(|v| !v.is_undefined() && !v.is_null())?;
    let listen_fn = js_sys::Reflect::get(&event, &JsValue::from_str("listen"))
        .ok()
        .and_then(|f| f.dyn_into::<js_sys::Function>().ok())?;
    let callback = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
        let payload = js_sys::Reflect::get(&ev, &JsValue::from_str("payload"))
            .ok()
            .filter(|v| !v.is_undefined() && !v.is_null())
            .unwrap_or_else(|| ev.clone());
        if let Ok(event) = serde_wasm_bindgen::from_value::<ModelProgressEvent>(payload) {
            handler(event);
        }
    });
    let promise = listen_fn
        .call2(
            &event,
            &JsValue::from_str("stt-model-progress"),
            callback.as_ref().unchecked_ref(),
        )
        .ok()?
        .dyn_into::<js_sys::Promise>()
        .ok()?;
    let unlisten = JsFuture::from(promise)
        .await
        .ok()
        .and_then(|v| v.dyn_into::<js_sys::Function>().ok());
    Some(ModelProgressListener {
        _callback: callback,
        unlisten,
    })
}

pub async fn load_backup_summary() -> Result<BackupSummaryDto, String> {
    invoke("load_backup_summary", None).await
}

pub async fn export_backup(
    include_photos: bool,
    password: Option<&str>,
    date: &str,
) -> Result<DocumentOutcomeDto, String> {
    let payload = payload_of(&ExportBackupPayload {
        include_photos,
        password,
        date,
    })?;
    invoke("export_backup", Some(payload)).await
}

pub async fn share_backup(
    include_photos: bool,
    password: Option<&str>,
    date: &str,
) -> Result<DocumentOutcomeDto, String> {
    let payload = payload_of(&ExportBackupPayload {
        include_photos,
        password,
        date,
    })?;
    invoke("share_backup", Some(payload)).await
}

pub async fn pick_backup_file() -> Result<PickBackupDto, String> {
    invoke("pick_backup_file", None).await
}

pub async fn preview_backup_file(
    path: &str,
    password: Option<&str>,
) -> Result<BackupPreviewDto, String> {
    let payload = payload_of(&PreviewBackupPayload { path, password })?;
    invoke("preview_backup_file", Some(payload)).await
}

pub async fn import_backup_file(
    path: &str,
    password: Option<&str>,
    mode: &str,
    date: &str,
) -> Result<ImportResultDto, String> {
    let payload = payload_of(&ImportBackupPayload {
        path,
        password,
        mode,
        date,
    })?;
    invoke("import_backup_file", Some(payload)).await
}

pub async fn restore_safety_backup(name: &str, date: &str) -> Result<ImportResultDto, String> {
    let payload = payload_of(&RestoreSafetyPayload { name, date })?;
    invoke("restore_safety_backup", Some(payload)).await
}

pub async fn cleanup_backup_file(path: &str) -> Result<(), String> {
    let payload = payload_of(&CleanupBackupPayload { path })?;
    invoke::<serde::de::IgnoredAny>("cleanup_backup_file", Some(payload))
        .await
        .map(|_| ())
}

// ---------- cuenta y nube (S43) ----------

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CloudStatusDto {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub syncing: bool,
    #[serde(default)]
    pub last_sync_ms: Option<i64>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub skipped: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CloudSignInDto {
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub words: Option<Vec<String>>,
    #[serde(default)]
    pub check: Option<Vec<usize>>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CloudChangedEvent {
    #[serde(default)]
    pub data_changed: bool,
}

#[derive(Serialize)]
struct CloudSignInPayload {
    adult: bool,
    health: bool,
    phrase_loss: bool,
}

#[derive(Serialize)]
struct CloudCreatePayload<'a> {
    answers: &'a [String],
}

#[derive(Serialize)]
struct CloudEnterPayload<'a> {
    phrase: &'a str,
}

pub async fn cloud_status() -> Result<CloudStatusDto, String> {
    invoke("cloud_status", None).await
}

pub async fn cloud_sign_in(
    adult: bool,
    health: bool,
    phrase_loss: bool,
) -> Result<CloudSignInDto, String> {
    let payload = payload_of(&CloudSignInPayload {
        adult,
        health,
        phrase_loss,
    })?;
    invoke("cloud_sign_in", Some(payload)).await
}

pub async fn cloud_create(answers: &[String]) -> Result<CloudStatusDto, String> {
    let payload = payload_of(&CloudCreatePayload { answers })?;
    invoke("cloud_create", Some(payload)).await
}

pub async fn cloud_enter(phrase: &str) -> Result<CloudStatusDto, String> {
    let payload = payload_of(&CloudEnterPayload { phrase })?;
    invoke("cloud_enter", Some(payload)).await
}

pub async fn cloud_sync_now() -> Result<CloudStatusDto, String> {
    invoke("cloud_sync_now", None).await
}

pub async fn cloud_sign_out() -> Result<CloudStatusDto, String> {
    invoke("cloud_sign_out", None).await
}

pub async fn cloud_delete_account() -> Result<CloudStatusDto, String> {
    invoke("cloud_delete_account", None).await
}

pub async fn cloud_cancel_setup() -> Result<(), String> {
    invoke::<serde::de::IgnoredAny>("cloud_cancel_setup", None)
        .await
        .map(|_| ())
}

// ---------- IA gratis de sôma (S45) ----------

#[derive(Clone, Debug, Default, Deserialize)]
pub struct TutorialStatusDto {
    #[serde(default)]
    pub show: bool,
    #[serde(default)]
    pub step: u8,
    #[serde(default)]
    pub has_ai_ready: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct TutorialBeginDto {
    #[serde(default)]
    pub has_ai_ready: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct TutorialSaveResultDto {
    #[serde(default)]
    pub saved: bool,
}

#[derive(Serialize)]
struct TutorialSetStatePayload<'a> {
    step: &'a str,
}

#[derive(Serialize)]
struct TutorialKeyPayload<'a> {
    key: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct FreeAiStatusDto {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub active: bool,
}

#[derive(Serialize)]
struct FreeAiActivatePayload {
    adult: bool,
    health: bool,
}

pub async fn free_ai_status() -> Result<FreeAiStatusDto, String> {
    invoke("free_ai_status", None).await
}

pub async fn free_ai_activate(adult: bool, health: bool) -> Result<FreeAiStatusDto, String> {
    let payload = payload_of(&FreeAiActivatePayload { adult, health })?;
    invoke("free_ai_activate", Some(payload)).await
}

pub async fn free_ai_deactivate() -> Result<FreeAiStatusDto, String> {
    invoke("free_ai_deactivate", None).await
}

pub async fn open_ai_studio() -> Result<(), String> {
    invoke::<serde::de::IgnoredAny>("open_ai_studio", None)
        .await
        .map(|_| ())
}

pub async fn tutorial_status() -> Result<TutorialStatusDto, String> {
    invoke("tutorial_status", None).await
}

pub async fn tutorial_begin() -> Result<TutorialBeginDto, String> {
    invoke("tutorial_begin", None).await
}

pub async fn tutorial_set_state(step: &str) -> Result<(), String> {
    let payload = payload_of(&TutorialSetStatePayload { step })?;
    invoke::<serde::de::IgnoredAny>("tutorial_set_state", Some(payload))
        .await
        .map(|_| ())
}

pub async fn tutorial_check_key(key: &str) -> Result<(), String> {
    let payload = payload_of(&TutorialKeyPayload { key })?;
    invoke::<serde::de::IgnoredAny>("tutorial_check_key", Some(payload))
        .await
        .map(|_| ())
}

pub async fn tutorial_save_key(key: &str) -> Result<TutorialSaveResultDto, String> {
    let payload = payload_of(&TutorialKeyPayload { key })?;
    invoke("tutorial_save_key", Some(payload)).await
}

/// Keeps the `cloud-changed` Tauri listener alive until dropped.
pub struct CloudChangedListener {
    _callback: Closure<dyn FnMut(JsValue)>,
    unlisten: Option<js_sys::Function>,
}

impl Drop for CloudChangedListener {
    fn drop(&mut self) {
        if let Some(unlisten) = self.unlisten.take() {
            let _ = unlisten.call0(&JsValue::UNDEFINED);
        }
    }
}

pub async fn listen_cloud_changed<F: Fn(CloudChangedEvent) + 'static>(
    handler: F,
) -> Option<CloudChangedListener> {
    let window = web_sys::window()?;
    let tauri = ["__TAURI__", "__TAURI_INTERNALS__"]
        .iter()
        .find_map(|name| {
            js_sys::Reflect::get(&window, &JsValue::from_str(name))
                .ok()
                .filter(|v| !v.is_undefined() && !v.is_null())
        })?;
    let event = js_sys::Reflect::get(&tauri, &JsValue::from_str("event"))
        .ok()
        .filter(|v| !v.is_undefined() && !v.is_null())?;
    let listen_fn = js_sys::Reflect::get(&event, &JsValue::from_str("listen"))
        .ok()
        .and_then(|f| f.dyn_into::<js_sys::Function>().ok())?;
    let callback = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
        let payload = js_sys::Reflect::get(&ev, &JsValue::from_str("payload"))
            .ok()
            .filter(|v| !v.is_undefined() && !v.is_null())
            .unwrap_or_else(|| ev.clone());
        if let Ok(event) = serde_wasm_bindgen::from_value::<CloudChangedEvent>(payload) {
            handler(event);
        }
    });
    let promise = listen_fn
        .call2(
            &event,
            &JsValue::from_str("cloud-changed"),
            callback.as_ref().unchecked_ref(),
        )
        .ok()?
        .dyn_into::<js_sys::Promise>()
        .ok()?;
    let unlisten = JsFuture::from(promise)
        .await
        .ok()
        .and_then(|v| v.dyn_into::<js_sys::Function>().ok());
    Some(CloudChangedListener {
        _callback: callback,
        unlisten,
    })
}
