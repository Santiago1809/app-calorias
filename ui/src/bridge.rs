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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FoodItemDto {
    pub name: String,
    pub grams: f64,
    pub nutrients: NutrientsDto,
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

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SettingsDto {
    pub api_key: String,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoutinePreferencesDto {
    pub days_per_week: u8,
    pub level: String,
    pub session_minutes: u16,
    pub equipment: String,
    #[serde(default)]
    pub limitations: Option<String>,
}

impl Default for RoutinePreferencesDto {
    fn default() -> Self {
        Self {
            days_per_week: 4,
            level: "beginner".into(),
            session_minutes: 60,
            equipment: "full_gym".into(),
            limitations: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExerciseDto {
    pub name: String,
    pub sets: u8,
    pub reps: String,
    #[serde(default)]
    pub rest_seconds: Option<u16>,
    #[serde(default)]
    pub notes: Option<String>,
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
}

#[derive(Serialize)]
struct DeleteCustomProductPayload<'a> {
    barcode: &'a str,
}

#[derive(Serialize)]
struct SaveSettingsPayload<'a> {
    api_key: &'a str,
    model: &'a str,
}

#[derive(Serialize)]
struct DatePayload<'a> {
    date: &'a str,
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

pub async fn save_settings(api_key: &str, model: &str) -> Result<(), String> {
    let payload = payload_of(&SaveSettingsPayload { api_key, model })?;
    invoke::<serde::de::IgnoredAny>("save_settings", Some(payload))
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
    let files = input.files()?;
    let file = files.get(0)?;
    input.set_value("");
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
        let _ = reader_for_promise.read_as_data_url(&file);
    });
    let raw = JsFuture::from(promise).await.ok()?.as_string()?;
    Some(compress_image_data_url(&raw, max_side, quality).await.unwrap_or(raw))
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

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct TelemetryConfigDto {
    pub enabled: bool,
    pub url: String,
    pub level: String,
    pub include_photos: bool,
    pub has_token: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct TelemetryStatusDto {
    pub state: String,
    pub enabled: bool,
    pub queue_len: usize,
    pub dropped: u64,
    pub corrupt_lines: u64,
    pub last_ok_at: Option<i64>,
    pub last_error: Option<String>,
    pub next_retry_in_s: Option<u64>,
}

#[derive(Serialize)]
struct TelemetrySetConfigPayload<'a> {
    enabled: bool,
    url: &'a str,
    level: &'a str,
    include_photos: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<&'a str>,
}

#[derive(Serialize)]
struct TelemetryEventPayload<'a> {
    kind: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    screen: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<std::collections::HashMap<String, String>>,
}

pub async fn telemetry_get_config() -> Result<TelemetryConfigDto, String> {
    invoke("telemetry_get_config", None).await
}

pub async fn telemetry_set_config(
    enabled: bool,
    url: &str,
    level: &str,
    include_photos: bool,
    token: Option<&str>,
) -> Result<TelemetryConfigDto, String> {
    let payload = payload_of(&TelemetrySetConfigPayload {
        enabled,
        url,
        level,
        include_photos,
        token,
    })?;
    invoke("telemetry_set_config", Some(payload)).await
}

pub async fn telemetry_status() -> Result<TelemetryStatusDto, String> {
    invoke("telemetry_status", None).await
}

pub async fn telemetry_send_test() -> Result<String, String> {
    invoke("telemetry_send_test", None).await
}

pub async fn telemetry_clear_queue() -> Result<(), String> {
    invoke::<serde::de::IgnoredAny>("telemetry_clear_queue", None)
        .await
        .map(|_| ())
}

/// Fire-and-forget UI event: never blocks or surfaces errors to the user.
pub fn telemetry_event_fire_and_forget(event: crate::logic::TelemetryEventDraft) {
    debug_assert!(
        event.data.as_ref().is_none_or(|entries| {
            crate::logic::telemetry_data_json_len(entries) <= crate::logic::EVENT_DATA_MAX_BYTES
        }),
        "telemetry event data exceeds 8 KiB"
    );
    wasm_bindgen_futures::spawn_local(async move {
        let data = event
            .data
            .map(|entries| entries.into_iter().collect::<std::collections::HashMap<_, _>>());
        let payload = TelemetryEventPayload {
            kind: event.kind,
            screen: event.screen.as_deref(),
            data,
        };
        if let Ok(payload) = payload_of(&payload) {
            let _ = invoke::<serde::de::IgnoredAny>("telemetry_event", Some(payload)).await;
        }
    });
}
