use leptos::html;
use leptos::prelude::*;
use leptos::tachys::view::any_view::{AnyView, IntoAny};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{spawn_local, JsFuture};

mod bridge;
mod dialog;
mod logic;

use bridge::{
    AnalyzeErrorDto, BarcodeLookupDto, BarcodeProductDto, LabelReadingDto, MealDto, MeasurementDto,
    NutrientsDto, PlanOverviewDto, ProfileDto, RoutineLogDto, RoutinePreferencesDto,
    RoutineRecordDto, RoutineStateDto, SaveItemPayload, SettingsDto, TelemetryConfigDto,
    TelemetryStatusDto, TodayDto, UpdateCheckDto,
};
use dialog::{ConfirmDialog, ConfirmDialogCopy};
use logic::{
    RoutineGuard, RoutinePrefs, adjusted_note, breakdown_rows, chart_layout, detail_macros,
    equipment_label, error_code_line, error_copy,
    error_screen, fmt_debit, fmt_decimal, fmt_number, fmt_plain, foods_summary, goal_headline,
    goal_progress_line, indicator_rows, items_caption, ledger_rows, macro_line, measurement_meta,
    newest_first, next_meal_foot, parse_decimal_text, parse_optional_decimal_text, plan_error_field,
    plan_goal_summary, progress_weight_label, qualifier, retry_source, review_hint,
    can_start_update, install_outcome_view, settings_update_status, short_date,
    should_show_update_card, signed_weight, source_from_photo, source_from_text, today_variant,
    exercise_dose_line, exercise_last_line, exercise_rest_line, exercise_set_count, last_load_kg_for,
    level_label, normalize_exercise_name_ui, parse_kg_input, routine_context_line, routine_day_is_today,
    routine_day_sublabel, routine_days_minutes_line, routine_dock_label, routine_draft_meta_line,
    routine_error_message, routine_guard, routine_log_error_message, routine_meta_line,
    routine_prefs_changed, routine_stats, routine_today_tab, set_chip_done, set_mask_for_count,
    toggle_set_mask, update_action_label, update_card_body,
    update_error_view, update_heading, validate_model, validate_routine_prefs, version_label,
    warmup_line,
    waist_summary_line, weekly_average_line, DraftItem, ErrorScreen, MealSource, Nutrients,
    PlanField, TodayVariant, CAPTURE_GALLERY_LABEL, CAPTURE_PHOTO_LABEL, CAPTURE_TEXT_LABEL,
    NO_PHOTO_BODY, NO_PHOTO_LABEL, TEXT_DESCRIPTION_HELP, TEXT_DESCRIPTION_LABEL,
    TEXT_DESCRIPTION_PLACEHOLDER, TEXT_QUOTE_LABEL, TEXT_SUBMIT_LABEL, UPDATE_DISMISS_LABEL,
    UPDATE_DOWNLOADING_LABEL, UPDATE_FALLBACK_LABEL, UPDATE_OPENING_MESSAGE,
    ROUTINE_CORRUPT_TITLE, ROUTINE_EMPTY_BODY,
    ROUTINE_EMPTY_LABEL, ROUTINE_FAILED_TITLE, ROUTINE_GO_TO_PLAN_LABEL,
    ROUTINE_GO_TO_SETTINGS_LABEL, ROUTINE_MISSING_KEY_BODY, ROUTINE_MISSING_KEY_TITLE,
    ROUTINE_MISSING_PLAN_BODY, ROUTINE_MISSING_PLAN_TITLE, ROUTINE_RETRY_LABEL, ROUTINE_TITLE,
    ROUTINE_DRAFT_LABEL, ROUTINE_DRAFT_TITLE, ROUTINE_KEEP_CURRENT_LABEL, ROUTINE_PENDING_COPY,
    ROUTINE_USE_THIS_LABEL,
    barcode_delete_error_message, barcode_save_error_message, can_start_barcode_action,
    decode_error_message, default_quantity, label_error_copy, label_is_incomplete,
    lookup_error_message, manual_field_error, parse_bc_amount, product_after_kcal,
    product_food_name, product_grams_note, product_origin_line, product_per100_kcal,
    product_per100_macros, quantity_options, scaled_product_nutrients, validate_barcode_input,
    validate_manual_product, ManualField, ManualFormValues, QuantityChoice,
    BARCODE_DEFAULT_GRAMS, BARCODE_JPEG_QUALITY, BARCODE_NUMBER_LABEL,
    BARCODE_NUMBER_TITLE, BARCODE_PHOTO_LABEL, BARCODE_PHOTO_SIDE, BARCODE_RETRY_LABEL,
    BARCODE_SCAN_TITLE, BARCODE_SEARCHING_BODY, BARCODE_SEARCHING_TITLE,
    BARCODE_SEARCH_LABEL, CAPTURE_BARCODE_LABEL, LABEL_PARTIAL_MESSAGE, LABEL_SCREEN_BODY,
    LABEL_SCREEN_TITLE, MANUAL_DELETE_CONFIRM_LABEL, MANUAL_DELETE_LABEL, MANUAL_SAVE_LABEL,
    MANUAL_TITLE, PRODUCT_CORRECT_LABEL, PRODUCT_LABEL_READ_LABEL, PRODUCT_NOT_FOUND_BODY,
    PRODUCT_NOT_FOUND_TITLE, PRODUCT_REVIEW_LABEL, PRODUCT_WITHOUT_NUTRITION_BODY,
    PRODUCT_WITHOUT_NUTRITION_TITLE, PRODUCT_WRITE_LABEL,
    accept_scanned_code, choose_detect_method, classify_scan_error, can_send_frame, scan_hint,
    scanner_failure_message, scanner_step, DetectMethod, ScanCodeOutcome, ScannerEvent,
    ScannerFailReason, ScannerState, SCANNER_BARCODE_FORMATS, SCANNER_FRAME_JPEG_QUALITY,
    SCANNER_FRAME_SIDE, SCANNER_POLL_MS, SCANNER_TIMEOUT_MS, SCAN_TORCH_LABEL,
    exercise_reading, ledger_reading, product_found_announcement, review_item_reading,
    routine_tab_reading, spoken_kcal, spoken_kg, MEAL_SAVED_ANNOUNCEMENT,
    SCANNER_CAMERA_OPEN_ANNOUNCEMENT, SCANNER_CODE_DETECTED_ANNOUNCEMENT,
    can_clear_diag_queue, diag_banner, diag_clear_queue_copy, diag_dock_label, diag_is_dirty,
    diag_switch_description, diag_token_help, diag_token_payload, diag_token_placeholder,
    js_error_event_draft, js_error_message, nav_event_draft, queue_pending_heading,
    rejection_message, set_diag_level, validate_diag_form, DiagForm, DiagLevel,
    DiagSaved, DIAG_HELP, DIAG_LEVEL_HELP, DIAG_QUEUE_HELP, DIAG_QUEUE_MAX, DIAG_URL_HELP,
};

#[cfg(feature = "dictation")]
use logic::dictation::{
    DictationEvent, DictationMachine, DictationOutcome, DictationState, MicErrorKind,
    DICTATION_ANNOUNCE_CANCELLED_BG, DICTATION_ANNOUNCE_READY, DICTATION_ANNOUNCE_RECORDING,
    DICTATION_ANNOUNCE_STOPPED_MAX, DICTATION_ANNOUNCE_TRANSCRIBING,
    DICTATION_CANCEL_LABEL,
    DICTATION_CONFIRM_RECORDING_BODY, DICTATION_CONFIRM_RECORDING_DANGER,
    DICTATION_CONFIRM_RECORDING_SAFE, DICTATION_CONFIRM_RECORDING_TITLE,
    DICTATION_CONFIRM_TRANSCRIBING_BODY, DICTATION_CONFIRM_TRANSCRIBING_DANGER,
    DICTATION_CONFIRM_TRANSCRIBING_SAFE, DICTATION_CONFIRM_TRANSCRIBING_TITLE,
    DICTATION_KEYBOARD_LABEL, DICTATION_NO_PERMISSION_BODY, DICTATION_NO_PERMISSION_TITLE,
    DICTATION_RECORDING_BODY, DICTATION_RECORDING_TITLE, DICTATION_START_ARIA_LABEL,
    DICTATION_START_LABEL, DICTATION_STOP_LABEL, DICTATION_TRANSCRIBING_BODY,
    DICTATION_MAX_DURATION_MS, DICTATION_TOO_SHORT, DICTATION_TRANSCRIBE_PROGRESS_LABEL,
    DICTATION_TRANSCRIBING_TITLE, classify_mic_error,
    dictation_elapsed_ms, dictation_is_full, dictation_max_samples, dictation_outcome_message,
    dictation_pcm_payload, dictation_tick_announcement, dictation_time_aria,
    dictation_time_label, dictation_too_short, dictation_transcribe_progress_percent,
    estimate_transcribe_seconds, insert_dictated_text, transcribe_slow_announcement,
    transcribe_wait_label,
    is_mic_permission_denied, meter_bar_height, mic_error_message, rms_level,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Hoy,
    Analizando,
    SinRed,
    Api,
    Ilegible,
    Revisar,
    Detalle,
    Ajustes,
    Plan,
    Progreso,
    Texto,
    Rutina,
    Escanear,
    ManualCodigo,
    Buscando,
    Producto,
    ProductoSinDatos,
    Etiqueta,
    Manual,
    Diagnostico,
}

impl Screen {
    fn title(self) -> &'static str {
        match self {
            Screen::Hoy => "Hoy",
            Screen::Analizando | Screen::SinRed | Screen::Api | Screen::Ilegible | Screen::Texto => {
                "Nueva comida"
            }
            Screen::Revisar => "Revisa y guarda",
            Screen::Detalle => "Detalle de la comida",
            Screen::Ajustes => "Ajustes",
            Screen::Plan => "Mi plan",
            Screen::Progreso => "Progreso",
            Screen::Rutina => "Rutina",
            Screen::Escanear => "Escanear código de barras",
            Screen::ManualCodigo => "Código de barras",
            Screen::Buscando => "Buscando producto",
            Screen::Producto | Screen::ProductoSinDatos => "Producto",
            Screen::Etiqueta => "Etiqueta nutricional",
            Screen::Manual => "Producto manual",
            Screen::Diagnostico => "Diagnóstico",
        }
    }

    fn nav_name(self) -> &'static str {
        match self {
            Screen::Hoy => "hoy",
            Screen::Analizando => "analizando",
            Screen::SinRed => "sin_red",
            Screen::Api => "api",
            Screen::Ilegible => "ilegible",
            Screen::Revisar => "revisar",
            Screen::Detalle => "detalle",
            Screen::Ajustes => "ajustes",
            Screen::Plan => "plan",
            Screen::Progreso => "progreso",
            Screen::Texto => "texto",
            Screen::Rutina => "rutina",
            Screen::Escanear => "escanear",
            Screen::ManualCodigo => "manual_codigo",
            Screen::Buscando => "buscando",
            Screen::Producto => "producto",
            Screen::ProductoSinDatos => "producto_sin_datos",
            Screen::Etiqueta => "etiqueta",
            Screen::Manual => "manual",
            Screen::Diagnostico => "diagnostico",
        }
    }
}

/// Fields of the plan and measurement forms (both share one state, see `BodyForm`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Birth,
    Height,
    Weight,
    Waist,
    Neck,
    Hip,
    Target,
    Date,
    Form,
}

#[derive(Clone, Debug)]
struct BodyForm {
    sex: String,
    birth: String,
    height: String,
    weight: String,
    waist: String,
    neck: String,
    hip: String,
    target: String,
    activity: String,
    goal: String,
    pace: f64,
    date: String,
    error: Option<(Field, String)>,
}

impl BodyForm {
    fn blank(today: &str) -> Self {
        Self {
            sex: "male".into(),
            birth: String::new(),
            height: String::new(),
            weight: String::new(),
            waist: String::new(),
            neck: String::new(),
            hip: String::new(),
            target: String::new(),
            activity: "moderate".into(),
            goal: "lose".into(),
            pace: 0.5,
            date: today.into(),
            error: None,
        }
    }

    fn from_overview(o: &PlanOverviewDto, today: &str) -> Self {
        let mut f = Self::blank(today);
        if let Some(p) = &o.profile {
            f.sex = p.sex.clone();
            f.birth = p.birth_date.clone();
            f.height = fmt_decimal(p.height_cm, 1);
            f.activity = p.activity_level.clone();
            f.goal = p.goal.clone();
            f.pace = if p.goal == "maintain" {
                0.0
            } else if p.pace_kg_per_week > 0.0 {
                p.pace_kg_per_week
            } else {
                0.5
            };
            f.target = p.target_weight_kg.map(|v| fmt_decimal(v, 1)).unwrap_or_default();
        }
        if let Some(m) = &o.latest_measurement {
            f.weight = fmt_decimal(m.weight_kg, 1);
            f.waist = m.waist_cm.map(|v| fmt_decimal(v, 1)).unwrap_or_default();
            f.neck = m.neck_cm.map(|v| fmt_decimal(v, 1)).unwrap_or_default();
            f.hip = m.hip_cm.map(|v| fmt_decimal(v, 1)).unwrap_or_default();
        }
        f
    }

    fn text(&self, field: Field) -> String {
        match field {
            Field::Birth => self.birth.clone(),
            Field::Height => self.height.clone(),
            Field::Weight => self.weight.clone(),
            Field::Waist => self.waist.clone(),
            Field::Neck => self.neck.clone(),
            Field::Hip => self.hip.clone(),
            Field::Target => self.target.clone(),
            Field::Date => self.date.clone(),
            Field::Form => String::new(),
        }
    }

    fn set_text(&mut self, field: Field, value: String) {
        match field {
            Field::Birth => self.birth = value,
            Field::Height => self.height = value,
            Field::Weight => self.weight = value,
            Field::Waist => self.waist = value,
            Field::Neck => self.neck = value,
            Field::Hip => self.hip = value,
            Field::Target => self.target = value,
            Field::Date => self.date = value,
            Field::Form => {}
        }
        self.error = None;
    }
}

/// Maps a core validation message to the field that should show it.
fn backend_field(message: &str, measurement_form: bool) -> Field {
    match plan_error_field(message) {
        PlanField::Height => Field::Height,
        PlanField::Weight => Field::Weight,
        PlanField::Waist => Field::Waist,
        PlanField::Neck => Field::Neck,
        PlanField::Hip => Field::Hip,
        PlanField::TargetWeight => Field::Target,
        PlanField::BirthDate if measurement_form => Field::Date,
        PlanField::BirthDate => Field::Birth,
        PlanField::Pace | PlanField::Form => Field::Form,
    }
}

fn field_error(form: &BodyForm, field: Field) -> Option<String> {
    form.error
        .as_ref()
        .filter(|(f, _)| *f == field)
        .map(|(_, msg)| msg.clone())
}

fn form_error(form: &BodyForm) -> Option<String> {
    field_error(form, Field::Form)
}

fn required_number(text: &str, field: Field, message: &str) -> Result<f64, (Field, String)> {
    parse_decimal_text(text).ok_or_else(|| (field, message.to_string()))
}

fn optional_number(text: &str, field: Field) -> Result<Option<f64>, (Field, String)> {
    parse_optional_decimal_text(text).map_err(|msg| (field, msg.to_string()))
}

fn plan_payloads(f: &BodyForm, today: &str) -> Result<(ProfileDto, MeasurementDto), (Field, String)> {
    if f.birth.trim().is_empty() {
        return Err((Field::Birth, "Escribe tu fecha de nacimiento.".into()));
    }
    let height = required_number(&f.height, Field::Height, "Escribe tu estatura.")?;
    let weight = required_number(&f.weight, Field::Weight, "Escribe tu peso.")?;
    let waist = optional_number(&f.waist, Field::Waist)?;
    let neck = optional_number(&f.neck, Field::Neck)?;
    let hip = optional_number(&f.hip, Field::Hip)?;
    let target = optional_number(&f.target, Field::Target)?;
    let pace = if f.goal == "maintain" { 0.0 } else { f.pace };
    Ok((
        ProfileDto {
            sex: f.sex.clone(),
            birth_date: f.birth.trim().to_string(),
            height_cm: height,
            activity_level: f.activity.clone(),
            goal: f.goal.clone(),
            pace_kg_per_week: pace,
            target_weight_kg: target,
        },
        MeasurementDto {
            date: today.to_string(),
            weight_kg: weight,
            waist_cm: waist,
            neck_cm: neck,
            hip_cm: hip,
        },
    ))
}

fn measurement_payload(f: &BodyForm) -> Result<MeasurementDto, (Field, String)> {
    let weight = required_number(&f.weight, Field::Weight, "Escribe tu peso.")?;
    Ok(MeasurementDto {
        date: f.date.trim().to_string(),
        weight_kg: weight,
        waist_cm: optional_number(&f.waist, Field::Waist)?,
        neck_cm: optional_number(&f.neck, Field::Neck)?,
        hip_cm: optional_number(&f.hip, Field::Hip)?,
    })
}

#[derive(Clone, Debug, Default)]
struct SettingsForm {
    api_key: String,
    model: String,
    reveal: bool,
    model_error: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct ManualForm {
    name: String,
    kcal: String,
    serving: String,
    protein: String,
    carbs: String,
    fat: String,
    brand: Option<String>,
    errors: Vec<(ManualField, String)>,
    save_error: Option<String>,
}

impl ManualForm {
    fn from_product(product: &BarcodeProductDto) -> Self {
        let n = product.per_100g;
        Self {
            name: product.name.clone(),
            brand: product.brand.clone(),
            kcal: n.map(|v| fmt_plain(v.kcal)).unwrap_or_default(),
            protein: n.map(|v| fmt_plain(v.protein_g)).unwrap_or_default(),
            carbs: n.map(|v| fmt_plain(v.carbs_g)).unwrap_or_default(),
            fat: n.map(|v| fmt_plain(v.fat_g)).unwrap_or_default(),
            serving: product.serving_g.map(fmt_plain).unwrap_or_default(),
            ..Default::default()
        }
    }

    fn from_label(product: Option<&BarcodeProductDto>, reading: &LabelReadingDto) -> Self {
        let n = reading.per_100g;
        let serving = reading.serving_g.or_else(|| product.and_then(|p| p.serving_g));
        Self {
            name: reading
                .name
                .clone()
                .or_else(|| product.map(|p| p.name.clone()))
                .unwrap_or_default(),
            brand: product.and_then(|p| p.brand.clone()),
            kcal: n.map(|v| fmt_plain(v.kcal)).unwrap_or_default(),
            protein: n.map(|v| fmt_plain(v.protein_g)).unwrap_or_default(),
            carbs: n.map(|v| fmt_plain(v.carbs_g)).unwrap_or_default(),
            fat: n.map(|v| fmt_plain(v.fat_g)).unwrap_or_default(),
            serving: serving.map(fmt_plain).unwrap_or_default(),
            ..Default::default()
        }
    }

    fn values(&self) -> ManualFormValues {
        ManualFormValues {
            name: self.name.clone(),
            kcal: self.kcal.clone(),
            serving: self.serving.clone(),
            protein: self.protein.clone(),
            carbs: self.carbs.clone(),
            fat: self.fat.clone(),
        }
    }
}

#[derive(Clone, Copy)]
struct Ctx {
    screen: RwSignal<Screen>,
    loaded: RwSignal<bool>,
    today: RwSignal<TodayDto>,
    source: RwSignal<Option<MealSource>>,
    draft: RwSignal<Vec<DraftItem>>,
    error: RwSignal<Option<AnalyzeErrorDto>>,
    detail: RwSignal<Option<MealDto>>,
    form: RwSignal<SettingsForm>,
    body: RwSignal<BodyForm>,
    overview: RwSignal<PlanOverviewDto>,
    plan_note: RwSignal<Option<String>>,
    saving: RwSignal<bool>,
    landing_id: RwSignal<Option<i64>>,
    request_seq: RwSignal<u64>,
    save_error: RwSignal<Option<String>>,
    app_version: RwSignal<String>,
    update_check: RwSignal<Option<UpdateCheckDto>>,
    update_dismissed: RwSignal<bool>,
    update_busy: RwSignal<bool>,
    update_status: RwSignal<Option<String>>,
    update_failed: RwSignal<bool>,
    settings_check_busy: RwSignal<bool>,
    settings_update_msg: RwSignal<Option<String>>,
    settings_update_error: RwSignal<Option<String>>,
    routine_state: RwSignal<Option<RoutineStateDto>>,
    routine_form: RwSignal<RoutineForm>,
    routine_busy: RwSignal<bool>,
    routine_saving: RwSignal<bool>,
    routine_draft: RwSignal<Option<RoutineDraft>>,
    routine_day_tab: RwSignal<usize>,
    routine_error: RwSignal<Option<AnalyzeErrorDto>>,
    routine_load_error: RwSignal<Option<String>>,
    routine_log: RwSignal<Option<RoutineLogDto>>,
    routine_edits: RwSignal<HashMap<ExerciseLogKey, ExerciseLogEdit>>,
    routine_log_active: RwSignal<HashSet<ExerciseLogKey>>,
    routine_log_pending: RwSignal<HashMap<ExerciseLogKey, ExerciseSaveJob>>,
    routine_log_load_error: RwSignal<Option<String>>,
    bc_code: RwSignal<String>,
    bc_number: RwSignal<String>,
    bc_lookup: RwSignal<Option<BarcodeLookupDto>>,
    bc_busy: RwSignal<bool>,
    bc_error: RwSignal<Option<AnalyzeErrorDto>>,
    bc_photo: RwSignal<Option<String>>,
    bc_grams_text: RwSignal<String>,
    bc_choice: RwSignal<QuantityChoice>,
    bc_manual: RwSignal<ManualForm>,
    bc_manual_from: RwSignal<Screen>,
    bc_label_partial: RwSignal<bool>,
    bc_delete_armed: RwSignal<bool>,
    bc_seq: RwSignal<u64>,
    bc_live: RwSignal<ScannerState>,
    bc_scan_seq: RwSignal<u64>,
    bc_torch: RwSignal<bool>,
    bc_torch_available: RwSignal<bool>,
    #[cfg(feature = "dictation")]
    dictation_machine: RwSignal<DictationMachine>,
    #[cfg(feature = "dictation")]
    dictation_elapsed_ms: RwSignal<u64>,
    #[cfg(feature = "dictation")]
    dictation_transcribe_ms: RwSignal<u64>,
    #[cfg(feature = "dictation")]
    dictation_level: RwSignal<f32>,
    #[cfg(feature = "dictation")]
    dictation_error: RwSignal<Option<String>>,
    #[cfg(feature = "dictation")]
    dictation_permission_denied: RwSignal<bool>,
    #[cfg(feature = "dictation")]
    dictation_confirm: RwSignal<Option<ConfirmDialogCopy>>,
    #[cfg(feature = "dictation")]
    dictation_restore_cursor: RwSignal<Option<usize>>,
    dictation_text: RwSignal<String>,
    #[cfg(feature = "dictation")]
    dictation_selection: RwSignal<(usize, usize)>,
    diag_saved: RwSignal<DiagSaved>,
    diag_form: RwSignal<DiagForm>,
    diag_status: RwSignal<Option<TelemetryStatusDto>>,
    diag_now: RwSignal<i64>,
    diag_test_msg: RwSignal<Option<String>>,
    diag_test_busy: RwSignal<bool>,
    diag_busy: RwSignal<bool>,
    diag_save_error: RwSignal<Option<String>>,
    diag_clear_confirm: RwSignal<Option<ConfirmDialogCopy>>,
    diag_leave_confirm: RwSignal<Option<ConfirmDialogCopy>>,
    diag_poll_seq: RwSignal<u64>,
    announce: RwSignal<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ExerciseLogKey {
    day_index: u8,
    normalized_name: String,
}

#[derive(Clone, Debug, Default)]
struct ExerciseLogEdit {
    sets_mask: u16,
    kg_text: String,
    error: Option<String>,
    revision: u64,
}

#[derive(Clone, Debug)]
struct ExerciseSaveJob {
    date: String,
    day_index: u8,
    exercise_name: String,
    kg: Option<f64>,
    sets_mask: u16,
    revision: u64,
}

#[derive(Clone, Debug)]
struct RoutineDraft {
    record: RoutineRecordDto,
    base: Option<RoutineRecordDto>,
}

#[derive(Clone, Debug, Default)]
struct RoutineForm {
    days_per_week: u8,
    level: String,
    session_minutes: u16,
    equipment: String,
    limitations: String,
    error: Option<String>,
}

impl RoutineForm {
    fn from_prefs(prefs: &RoutinePreferencesDto) -> Self {
        Self {
            days_per_week: prefs.days_per_week,
            level: prefs.level.clone(),
            session_minutes: prefs.session_minutes,
            equipment: prefs.equipment.clone(),
            limitations: prefs.limitations.clone().unwrap_or_default(),
            error: None,
        }
    }

    fn to_prefs(&self) -> RoutinePrefs {
        RoutinePrefs {
            days_per_week: self.days_per_week,
            level: self.level.clone(),
            session_minutes: self.session_minutes,
            equipment: self.equipment.clone(),
            limitations: if self.limitations.trim().is_empty() {
                None
            } else {
                Some(self.limitations.clone())
            },
        }
    }

    fn to_dto(&self, prefs: &RoutinePrefs) -> RoutinePreferencesDto {
        RoutinePreferencesDto {
            days_per_week: prefs.days_per_week,
            level: prefs.level.clone(),
            session_minutes: prefs.session_minutes,
            equipment: prefs.equipment.clone(),
            limitations: prefs.limitations.clone(),
        }
    }
}

fn run_update(ctx: Ctx) {
    if !can_start_update(ctx.update_busy.get_untracked()) {
        return;
    }
    ctx.update_busy.set(true);
    ctx.update_failed.set(false);
    ctx.update_status.set(Some(UPDATE_DOWNLOADING_LABEL.to_string()));
    spawn_local(async move {
        match bridge::download_update().await {
            Ok(path) => {
                ctx.update_status.set(Some(UPDATE_OPENING_MESSAGE.to_string()));
                match bridge::install_update(&path).await {
                    Ok(outcome) => {
                        let (failed, status) = install_outcome_view(outcome.needs_permission);
                        ctx.update_failed.set(failed);
                        ctx.update_status.set(Some(status.to_string()));
                    }
                    Err(message) => {
                        let (failed, status) = update_error_view(&message);
                        ctx.update_failed.set(failed);
                        ctx.update_status.set(Some(status));
                    }
                }
            }
            Err(message) => {
                let (failed, status) = update_error_view(&message);
                ctx.update_failed.set(failed);
                ctx.update_status.set(Some(status));
            }
        }
        ctx.update_busy.set(false);
    });
}

fn open_update_browser(ctx: Ctx) {
    spawn_local(async move {
        match bridge::open_update_url().await {
            Ok(()) => ctx
                .update_status
                .set(Some("Abriendo el navegador…".to_string())),
            Err(message) => ctx.update_status.set(Some(message)),
        }
    });
}

fn check_update_for_settings(ctx: Ctx) {
    if ctx.settings_check_busy.get_untracked() {
        return;
    }
    ctx.settings_check_busy.set(true);
    ctx.settings_update_msg.set(None);
    ctx.settings_update_error.set(None);
    spawn_local(async move {
        match bridge::check_update().await {
            Ok(info) => {
                ctx.app_version.set(info.current_version.clone());
                ctx.settings_update_msg.set(Some(settings_update_status(
                    info.available,
                    &info.latest_version,
                )));
                if info.available {
                    ctx.update_dismissed.set(false);
                    ctx.update_check.set(Some(info));
                } else {
                    ctx.update_check.set(None);
                }
            }
            Err(message) => {
                ctx.settings_update_error.set(Some(message));
            }
        }
        ctx.settings_check_busy.set(false);
    });
}

fn update_card_view(ctx: Ctx) -> AnyView {
    view! {
        <div class="update-card">
            <div class="update-head">
                <svg aria-hidden="true" focusable="false"><use href="#i-download"></use></svg>
                <div>
                    <h2>{move || ctx.update_check.with(|c| c.as_ref().map(|i| update_heading(&i.latest_version)).unwrap_or_default())}</h2>
                    <p>{move || ctx.update_check.with(|c| c.as_ref().map(|i| update_card_body(i.notes.as_deref(), i.size_bytes)).unwrap_or_default())}</p>
                </div>
            </div>
            {move || ctx.update_status.get().map(|msg| view! { <p class="help" role=move || if ctx.update_failed.get() { "alert" } else { "status" }>{msg}</p> })}
            <div class="update-actions">
                <button
                    class="btn btn-primary"
                    type="button"
                    class:loading=move || ctx.update_busy.get()
                    disabled=move || ctx.update_busy.get()
                    on:click=move |_| run_update(ctx)
                >
                    {move || if ctx.update_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                    {move || update_action_label(ctx.update_busy.get())}
                </button>
                <button
                    class="btn btn-secondary"
                    type="button"
                    disabled=move || ctx.update_busy.get()
                    on:click=move |_| {
                        ctx.update_dismissed.set(true);
                        ctx.update_status.set(None);
                        ctx.update_failed.set(false);
                    }
                >{UPDATE_DISMISS_LABEL}</button>
            </div>
            {move || if ctx.update_failed.get() { Some(view! {
                <button class="btn btn-secondary" type="button" on:click=move |_| open_update_browser(ctx)>
                    {UPDATE_FALLBACK_LABEL}
                </button>
            }) } else { None }}
        </div>
    }
    .into_any()
}

fn update_slot(ctx: Ctx) -> AnyView {
    view! {
        {move || {
            let available = ctx
                .update_check
                .with(|c| c.as_ref().is_some_and(|i| i.available));
            if should_show_update_card(available, ctx.update_dismissed.get()) {
                Some(update_card_view(ctx))
            } else {
                None
            }
        }}
    }
    .into_any()
}

fn refresh_today(ctx: Ctx) {
    spawn_local(async move {
        let date = bridge::today_local_ymd();
        if let Ok(today) = bridge::load_today(&date).await {
            ctx.today.set(today);
        }
    });
}

fn next_request(ctx: Ctx) -> u64 {
    let seq = ctx.request_seq.get_untracked() + 1;
    ctx.request_seq.set(seq);
    seq
}

fn event_value(ev: &web_sys::Event) -> String {
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|input| input.value())
        .unwrap_or_default()
}

fn event_select_value(ev: &web_sys::Event) -> String {
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok())
        .map(|select| select.value())
        .unwrap_or_default()
}

fn event_input(ev: &web_sys::Event) -> Option<web_sys::HtmlInputElement> {
    ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
}

fn event_textarea_value(ev: &web_sys::Event) -> String {
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
        .map(|el| el.value())
        .unwrap_or_default()
}

/// Speaks a message through the persistent polite live region of the app.
fn announce(ctx: Ctx, message: impl Into<String>) {
    let message = message.into();
    if message.trim().is_empty() {
        return;
    }
    ctx.announce.set(String::new());
    spawn_local(async move {
        sleep_ms(20).await;
        ctx.announce.set(message);
    });
}

fn start_analysis(ctx: Ctx, input: web_sys::HtmlInputElement) {
    spawn_local(async move {
        if let Some(data_url) = bridge::read_file_data_url(&input).await
            && let Some(source) = source_from_photo(data_url)
        {
            begin_analysis(ctx, source);
        }
    });
}

fn begin_analysis(ctx: Ctx, source: MealSource) {
    let seq = next_request(ctx);
    ctx.source.set(Some(source.clone()));
    ctx.error.set(None);
    ctx.draft.set(vec![]);
    ctx.save_error.set(None);
    ctx.screen.set(Screen::Analizando);
    spawn_local(async move {
        let outcome = match source {
            MealSource::Photo(data_url) => bridge::analyze_photo(&data_url).await,
            MealSource::Text(description) => bridge::analyze_text(&description).await,
        };
        if ctx.request_seq.get_untracked() != seq {
            return;
        }
        match outcome {
            Ok(items) => {
                let draft: Vec<DraftItem> = items
                    .into_iter()
                    .map(|item| {
                        DraftItem::new(item.name, item.grams, item.nutrients.into())
                    })
                    .collect();
                if draft.is_empty() {
                    ctx.error.set(Some(AnalyzeErrorDto {
                        kind: "badResponse".into(),
                        message: "Respuesta sin lista de alimentos".into(),
                    }));
                    ctx.screen.set(Screen::Ilegible);
                } else {
                    ctx.draft.set(draft);
                    ctx.screen.set(Screen::Revisar);
                }
            }
            Err(err) => match error_screen(&err.kind) {
                ErrorScreen::PrimeraVez => {
                    ctx.source.set(None);
                    ctx.error.set(None);
                    ctx.today.update(|t| t.has_api_key = false);
                    ctx.screen.set(Screen::Hoy);
                }
                ErrorScreen::SinRed => {
                    ctx.error.set(Some(err));
                    ctx.screen.set(Screen::SinRed);
                }
                ErrorScreen::Api => {
                    ctx.error.set(Some(err));
                    ctx.screen.set(Screen::Api);
                }
                ErrorScreen::Ilegible => {
                    ctx.error.set(Some(err));
                    ctx.screen.set(Screen::Ilegible);
                }
            },
        }
    });
}

fn retry_analysis(ctx: Ctx) {
    if let Some(source) = ctx.source.get_untracked() {
        begin_analysis(ctx, retry_source(&source));
    }
}

fn cancel_analysis(ctx: Ctx) {
    next_request(ctx);
    ctx.source.set(None);
    ctx.error.set(None);
    ctx.screen.set(Screen::Hoy);
}

fn open_text_screen(ctx: Ctx) {
    next_request(ctx);
    #[cfg(feature = "dictation")]
    abort_dictation(ctx);
    ctx.source.set(None);
    ctx.error.set(None);
    ctx.dictation_text.set(String::new());
    #[cfg(feature = "dictation")]
    {
        ctx.dictation_error.set(None);
        ctx.dictation_permission_denied.set(false);
        ctx.dictation_machine.set(DictationMachine::new());
        ctx.dictation_elapsed_ms.set(0);
        ctx.dictation_transcribe_ms.set(0);
        ctx.dictation_level.set(0.0);
        ctx.dictation_restore_cursor.set(None);
        ctx.dictation_selection.set((0, 0));
    }
    ctx.screen.set(Screen::Texto);
}

fn open_settings(ctx: Ctx) {
    spawn_local(async move {
        let date = bridge::today_local_ymd();
        if let Ok(overview) = bridge::load_plan_overview(&date).await {
            ctx.overview.set(overview);
        }
        let (api_key, model) = match bridge::load_settings().await {
            Ok(SettingsDto { api_key, model, .. }) => (api_key, model),
            Err(_) => (String::new(), String::new()),
        };
        ctx.form.set(SettingsForm {
            api_key,
            model: if model.is_empty() {
                "gemini-3.5-flash-lite".into()
            } else {
                model
            },
            reveal: false,
            model_error: None,
        });
        if let Ok(config) = bridge::telemetry_get_config().await {
            let saved = diag_saved_from_dto(&config);
            ctx.diag_form.set(DiagForm::from_saved(&saved));
            ctx.diag_saved.set(saved);
        }
        ctx.screen.set(Screen::Ajustes);
    });
}

fn open_plan(ctx: Ctx) {
    spawn_local(async move {
        let date = bridge::today_local_ymd();
        if let Ok(overview) = bridge::load_plan_overview(&date).await {
            ctx.overview.set(overview);
        }
        let overview = ctx.overview.get_untracked();
        ctx.body.set(BodyForm::from_overview(&overview, &date));
        ctx.screen.set(Screen::Plan);
    });
}

fn open_progress(ctx: Ctx) {
    spawn_local(async move {
        let date = bridge::today_local_ymd();
        if let Ok(overview) = bridge::load_plan_overview(&date).await {
            ctx.overview.set(overview);
        }
        let overview = ctx.overview.get_untracked();
        ctx.body.set(BodyForm::from_overview(&overview, &date));
        ctx.screen.set(Screen::Progreso);
    });
}

fn routine_tab_index(prefs: &RoutinePreferencesDto) -> usize {
    let today = bridge::today_local_ymd();
    routine_today_tab(prefs.days_per_week, &today).index
}

fn apply_routine_state(ctx: Ctx, state: RoutineStateDto) {
    ctx.routine_form.set(RoutineForm::from_prefs(&state.preferences));
    ctx.routine_draft.set(None);
    ctx.routine_day_tab.set(routine_tab_index(&state.preferences));
    ctx.routine_state.set(Some(state));
}

fn set_routine_error(ctx: Ctx, err: AnalyzeErrorDto) {
    match err.kind.as_str() {
        "missingKey" => ctx.routine_state.update(|state| {
            if let Some(state) = state {
                state.has_api_key = false;
            }
        }),
        "missingPlan" => ctx.routine_state.update(|state| {
            if let Some(state) = state {
                state.can_generate = false;
            }
        }),
        _ => {}
    }
    ctx.routine_error.set(Some(err));
}

fn discard_routine_draft(ctx: Ctx) {
    ctx.routine_draft.set(None);
    ctx.routine_error.set(None);
    if let Some(state) = ctx.routine_state.get_untracked() {
        ctx.routine_form.set(RoutineForm::from_prefs(&state.preferences));
        ctx.routine_day_tab.set(routine_tab_index(&state.preferences));
    }
}

fn apply_routine_draft(ctx: Ctx) {
    if ctx.routine_busy.get_untracked() || ctx.routine_saving.get_untracked() {
        return;
    }
    let Some(draft) = ctx.routine_draft.get_untracked() else {
        return;
    };
    ctx.routine_saving.set(true);
    ctx.routine_error.set(None);
    spawn_local(async move {
        match bridge::save_routine(&draft.record, draft.base.as_ref()).await {
            Ok(saved) => {
                let saved_for_state = saved.clone();
                ctx.routine_state.update(|state| {
                    if let Some(state) = state {
                        state.record = Some(saved_for_state.clone());
                        state.preferences = saved_for_state.preferences.clone();
                        state.corrupt_message = None;
                    } else {
                        *state = Some(RoutineStateDto {
                            record: Some(saved_for_state.clone()),
                            preferences: saved_for_state.preferences.clone(),
                            corrupt_message: None,
                            has_api_key: true,
                            can_generate: true,
                        });
                    }
                });
                ctx.routine_form.set(RoutineForm::from_prefs(&saved.preferences));
                ctx.routine_draft.set(None);
                ctx.routine_day_tab.set(routine_tab_index(&saved.preferences));
                ctx.routine_error.set(None);
            }
            Err(err) => set_routine_error(ctx, err),
        }
        ctx.routine_saving.set(false);
    });
}

fn apply_routine_log(ctx: Ctx, dto: RoutineLogDto) {
    let mut edits = HashMap::new();
    for log in &dto.logs {
        let key = ExerciseLogKey {
            day_index: log.day_index,
            normalized_name: normalize_exercise_name_ui(&log.exercise_name),
        };
        edits.insert(
            key,
            ExerciseLogEdit {
                sets_mask: log.sets_mask,
                kg_text: log
                    .kg
                    .map(|v| fmt_decimal(v, 2))
                    .unwrap_or_default(),
                error: None,
                revision: 0,
            },
        );
    }
    ctx.routine_edits.set(edits);
    ctx.routine_log.set(Some(dto));
}

async fn fetch_routine_log(ctx: Ctx) {
    let date = bridge::today_local_ymd();
    match bridge::load_routine_log(&date).await {
        Ok(dto) => {
            ctx.routine_log_load_error.set(None);
            apply_routine_log(ctx, dto);
        }
        Err(message) => {
            ctx.routine_log_load_error.set(Some(message));
        }
    }
}

fn refresh_routine_log(ctx: Ctx) {
    spawn_local(async move {
        fetch_routine_log(ctx).await;
    });
}

fn queue_exercise_save(ctx: Ctx, key: ExerciseLogKey, job: ExerciseSaveJob) {
    if ctx.routine_log_active.with(|active| active.contains(&key)) {
        ctx.routine_log_pending.update(|pending| {
            pending.insert(key, job);
        });
        return;
    }
    ctx.routine_log_active.update(|active| {
        active.insert(key.clone());
    });
    spawn_local(async move {
        let mut current = Some(job);
        while let Some(job) = current.take() {
            let result = bridge::save_exercise_log(
                &job.date,
                job.day_index,
                &job.exercise_name,
                job.kg,
                job.sets_mask,
            )
            .await;
            let mut next = None;
            ctx.routine_log_pending.update(|pending| {
                next = pending.remove(&key);
            });
            if let Some(next) = next {
                current = Some(next);
                continue;
            }
            match result {
                Ok(log) => {
                    ctx.routine_edits.update(|edits| {
                        if let Some(edit) = edits.get_mut(&key)
                            && edit.revision == job.revision
                        {
                            edit.error = None;
                        }
                    });
                    ctx.routine_log.update(|dto| {
                        if let Some(dto) = dto {
                            if let Some(existing) = dto.logs.iter_mut().find(|entry| {
                                entry.day_index == log.day_index
                                    && normalize_exercise_name_ui(&entry.exercise_name)
                                        == key.normalized_name
                            }) {
                                *existing = log;
                            } else {
                                dto.logs.push(log);
                            }
                        }
                    });
                }
                Err(message) => {
                    let message = routine_log_error_message(&message);
                    ctx.routine_edits.update(|edits| {
                        if let Some(edit) = edits.get_mut(&key)
                            && edit.revision == job.revision
                        {
                            edit.error = Some(message);
                        }
                    });
                }
            }
            ctx.routine_log_active.update(|active| {
                active.remove(&key);
            });
            break;
        }
    });
}

fn toggle_exercise_set(
    ctx: Ctx,
    key: ExerciseLogKey,
    day_index: u8,
    exercise_name: String,
    set_count: usize,
    index: usize,
) {
    let mut save = None;
    ctx.routine_edits.update(|edits| {
        let edit = edits.entry(key.clone()).or_default();
        let sanitized = set_mask_for_count(edit.sets_mask, set_count);
        edit.sets_mask = toggle_set_mask(sanitized, index, set_count);
        edit.revision = edit.revision.wrapping_add(1);
        match parse_kg_input(&edit.kg_text) {
            Ok(kg) => {
                edit.error = None;
                save = Some((kg, edit.sets_mask, edit.revision));
            }
            Err(message) => {
                edit.error = Some(message.to_string());
            }
        }
    });
    if let Some((kg, sets_mask, revision)) = save {
        queue_exercise_save(
            ctx,
            key,
            ExerciseSaveJob {
                date: bridge::today_local_ymd(),
                day_index,
                exercise_name,
                kg,
                sets_mask,
                revision,
            },
        );
    }
}

fn update_exercise_kg(
    ctx: Ctx,
    key: ExerciseLogKey,
    day_index: u8,
    exercise_name: String,
    set_count: usize,
    value: String,
) {
    let mut save = None;
    ctx.routine_edits.update(|edits| {
        let edit = edits.entry(key.clone()).or_default();
        edit.kg_text = value;
        edit.revision = edit.revision.wrapping_add(1);
        edit.sets_mask = set_mask_for_count(edit.sets_mask, set_count);
        match parse_kg_input(&edit.kg_text) {
            Ok(kg) => {
                edit.error = None;
                save = Some((kg, edit.sets_mask, edit.revision));
            }
            Err(message) => {
                edit.error = Some(message.to_string());
            }
        }
    });
    if let Some((kg, sets_mask, revision)) = save {
        queue_exercise_save(
            ctx,
            key,
            ExerciseSaveJob {
                date: bridge::today_local_ymd(),
                day_index,
                exercise_name,
                kg,
                sets_mask,
                revision,
            },
        );
    }
}

async fn fetch_routine_state(ctx: Ctx) {
    let date = bridge::today_local_ymd();
    if let Ok(overview) = bridge::load_plan_overview(&date).await {
        ctx.overview.set(overview);
    }
    match bridge::load_routine(&date).await {
        Ok(state) => {
            ctx.routine_load_error.set(None);
            apply_routine_state(ctx, state);
        }
        Err(message) => {
            ctx.routine_load_error.set(Some(message));
        }
    }
    fetch_routine_log(ctx).await;
}

fn open_routine(ctx: Ctx) {
    ctx.routine_error.set(None);
    spawn_local(async move {
        fetch_routine_state(ctx).await;
        ctx.screen.set(Screen::Rutina);
    });
}

fn generate_routine(ctx: Ctx) {
    if ctx.routine_busy.get_untracked() {
        return;
    }
    let allowed = ctx.routine_state.with(|state| {
        state
            .as_ref()
            .is_some_and(|s| routine_guard(s.has_api_key, s.can_generate) == RoutineGuard::Ready)
    });
    if !allowed {
        return;
    }
    let form = ctx.routine_form.get_untracked();
    let prefs = form.to_prefs();
    let normalized = match validate_routine_prefs(&prefs) {
        Ok(prefs) => prefs,
        Err(message) => {
            ctx.routine_form.update(|f| f.error = Some(message));
            return;
        }
    };
    let dto = form.to_dto(&normalized);
    let today = bridge::today_local_ymd();
    let base = ctx
        .routine_state
        .with(|state| state.as_ref().and_then(|s| s.record.clone()));
    ctx.routine_busy.set(true);
    ctx.routine_error.set(None);
    ctx.routine_form.update(|f| f.error = None);
    spawn_local(async move {
        match bridge::generate_routine(&today, &dto).await {
            Ok(record) => {
                if let Some(saved) = base {
                    ctx.routine_day_tab.set(routine_tab_index(&record.preferences));
                    ctx.routine_draft.set(Some(RoutineDraft {
                        record,
                        base: Some(saved),
                    }));
                    ctx.routine_error.set(None);
                } else {
                    ctx.routine_saving.set(true);
                    match bridge::save_routine(&record, None).await {
                        Ok(saved) => {
                            let saved_for_state = saved.clone();
                            ctx.routine_state.update(|state| {
                                if let Some(state) = state {
                                    state.record = Some(saved_for_state.clone());
                                    state.preferences = saved_for_state.preferences.clone();
                                    state.corrupt_message = None;
                                } else {
                                    *state = Some(RoutineStateDto {
                                        record: Some(saved_for_state.clone()),
                                        preferences: saved_for_state.preferences.clone(),
                                        corrupt_message: None,
                                        has_api_key: true,
                                        can_generate: true,
                                    });
                                }
                            });
                            ctx.routine_form.update(|f| {
                                *f = RoutineForm::from_prefs(&saved.preferences);
                            });
                            ctx.routine_draft.set(None);
                            ctx.routine_day_tab.set(routine_tab_index(&saved.preferences));
                            ctx.routine_error.set(None);
                        }
                        Err(err) => set_routine_error(ctx, err),
                    }
                    ctx.routine_saving.set(false);
                }
            }
            Err(err) => set_routine_error(ctx, err),
        }
        ctx.routine_busy.set(false);
    });
}

fn save_plan_form(ctx: Ctx) {
    if ctx.saving.get_untracked() {
        return;
    }
    let date = bridge::today_local_ymd();
    let form = ctx.body.get_untracked();
    let (profile, measurement) = match plan_payloads(&form, &date) {
        Ok(payloads) => payloads,
        Err((field, msg)) => {
            ctx.body.update(|f| f.error = Some((field, msg)));
            return;
        }
    };
    ctx.saving.set(true);
    spawn_local(async move {
        match bridge::save_plan(&profile, &measurement, &date).await {
            Ok(overview) => {
                let note = overview.plan.as_ref().and_then(|plan| {
                    adjusted_note(
                        plan.floor_applied,
                        plan.cap_applied,
                        &plan.goal,
                        plan.safety_floor_kcal,
                    )
                });
                ctx.plan_note.set(note);
                ctx.overview.set(overview);
                refresh_today(ctx);
                ctx.screen.set(Screen::Hoy);
            }
            Err(msg) => {
                let field = backend_field(&msg, false);
                ctx.body.update(|f| f.error = Some((field, msg)));
            }
        }
        ctx.saving.set(false);
    });
}

fn save_measurement_form(ctx: Ctx) {
    if ctx.saving.get_untracked() {
        return;
    }
    let date = bridge::today_local_ymd();
    let form = ctx.body.get_untracked();
    let measurement = match measurement_payload(&form) {
        Ok(m) => m,
        Err((field, msg)) => {
            ctx.body.update(|f| f.error = Some((field, msg)));
            return;
        }
    };
    ctx.saving.set(true);
    spawn_local(async move {
        match bridge::save_measurement(&measurement, &date).await {
            Ok(overview) => {
                ctx.overview.set(overview);
                refresh_today(ctx);
                ctx.body.update(|f| f.error = None);
                ctx.screen.set(Screen::Progreso);
            }
            Err(msg) => {
                let field = backend_field(&msg, true);
                ctx.body.update(|f| f.error = Some((field, msg)));
            }
        }
        ctx.saving.set(false);
    });
}

fn open_detail(ctx: Ctx, meal: MealDto) {
    ctx.detail.set(Some(meal));
    ctx.screen.set(Screen::Detalle);
}

fn save_draft(ctx: Ctx) {
    if ctx.saving.get_untracked() {
        return;
    }
    let items: Vec<SaveItemPayload> = ctx.draft.with(|items| {
        items
            .iter()
            .map(|item| {
                let n = item.base_nutrients;
                SaveItemPayload {
                    name: item.name.clone(),
                    grams: item.grams(),
                    original_grams: item.base_grams,
                    nutrients: NutrientsDto {
                        kcal: n.kcal,
                        protein_g: n.protein_g,
                        carbs_g: n.carbs_g,
                        fat_g: n.fat_g,
                    },
                }
            })
            .collect()
    });
    if items.is_empty() {
        return;
    }
    let date = bridge::today_local_ymd();
    let eaten_at_unix = bridge::now_unix_secs();
    let photo = ctx
        .source
        .get_untracked()
        .and_then(|source| source.photo_data_url().map(str::to_string));
    ctx.saving.set(true);
    ctx.save_error.set(None);
    spawn_local(async move {
        match bridge::save_meal(&date, eaten_at_unix, photo.as_deref(), &items).await {
            Ok(id) => {
                let date = bridge::today_local_ymd();
                if let Ok(today) = bridge::load_today(&date).await {
                    ctx.today.set(today);
                }
                ctx.landing_id.set(Some(id));
                ctx.draft.set(vec![]);
                ctx.source.set(None);
                ctx.save_error.set(None);
                ctx.screen.set(Screen::Hoy);
                announce(ctx, MEAL_SAVED_ANNOUNCEMENT);
            }
            Err(_) => {
                let message = "No pude guardar la comida. Inténtalo de nuevo.";
                ctx.save_error.set(Some(message.into()));
                announce(ctx, message);
            }
        }
        ctx.saving.set(false);
    });
}

fn delete_detail_meal(ctx: Ctx) {
    let Some(meal) = ctx.detail.get_untracked() else {
        return;
    };
    if ctx.saving.get_untracked() {
        return;
    }
    ctx.saving.set(true);
    spawn_local(async move {
        if bridge::delete_meal(meal.id).await.is_ok() {
            let date = bridge::today_local_ymd();
            if let Ok(today) = bridge::load_today(&date).await {
                ctx.today.set(today);
            }
            ctx.detail.set(None);
            ctx.landing_id.set(None);
            ctx.screen.set(Screen::Hoy);
            announce(ctx, "Comida borrada");
        }
        ctx.saving.set(false);
    });
}

fn save_settings_form(ctx: Ctx) {
    if ctx.saving.get_untracked() {
        return;
    }
    let form = ctx.form.get_untracked();
    let model = validate_model(&form.model);
    let Ok(model) = model else {
        ctx.form.update(|f| f.model_error = model.err().map(|s| s.to_string()));
        return;
    };
    let api_key = form.api_key.trim().to_string();
    ctx.saving.set(true);
    spawn_local(async move {
        if bridge::save_settings(&api_key, &model).await.is_ok() {
            let date = bridge::today_local_ymd();
            if let Ok(today) = bridge::load_today(&date).await {
                ctx.today.set(today);
            }
            ctx.landing_id.set(None);
            ctx.screen.set(Screen::Hoy);
        }
        ctx.saving.set(false);
    });
}

fn capture_dock(ctx: Ctx, cam: NodeRef<html::Input>, gal: NodeRef<html::Input>) -> AnyView {
    view! {
        <nav class="dock dense">
            <button
                type="button"
                class="btn btn-primary"
                on:click=move |_| {
                    if let Some(input) = cam.get() {
                        input.click();
                    }
                }
            >
                <svg aria-hidden="true" focusable="false"><use href="#i-camera"></use></svg>{CAPTURE_PHOTO_LABEL}
            </button>
            <button
                type="button"
                class="btn btn-secondary btn-square"
                aria-label=CAPTURE_GALLERY_LABEL
                on:click=move |_| {
                    if let Some(input) = gal.get() {
                        input.click();
                    }
                }
            >
                <svg aria-hidden="true" focusable="false"><use href="#i-gallery"></use></svg>
            </button>
            <button
                type="button"
                class="btn btn-secondary btn-square"
                aria-label=CAPTURE_TEXT_LABEL
                title=CAPTURE_TEXT_LABEL
                on:click=move |_| open_text_screen(ctx)
            >
                <svg aria-hidden="true" focusable="false"><use href="#i-pencil"></use></svg>
            </button>
            <button
                type="button"
                class="btn btn-secondary btn-square"
                aria-label=CAPTURE_BARCODE_LABEL
                title=CAPTURE_BARCODE_LABEL
                on:click=move |_| open_scan(ctx)
            >
                <svg aria-hidden="true" focusable="false"><use href="#i-barcode"></use></svg>
            </button>
        </nav>
    }
    .into_any()
}

fn ledger_view(ctx: Ctx, t: &TodayDto) -> AnyView {
    let meal_kcals: Vec<f64> = t.meals.iter().map(|m| m.totals.kcal).collect();
    let rows = ledger_rows(t.goal_kcal, &meal_kcals);
    let landing_id = ctx.landing_id.get_untracked();
    let items = t
        .meals
        .iter()
        .zip(rows.iter())
        .map(|(meal, row)| {
            let landing = landing_id == Some(meal.id);
            let time = bridge::local_hhmm(meal.eaten_at_unix);
            let names: Vec<String> = meal.items.iter().map(|i| i.name.clone()).collect();
            let foods = foods_summary(&names);
            let photo = match meal.photo.clone() {
                Some(src) => view! { <img class="thumb" src=src alt="" /> }.into_any(),
                None => view! {
                    <div class="thumb placeholder" aria-hidden="true">
                        <svg aria-hidden="true" focusable="false"><use href="#i-pencil"></use></svg>
                    </div>
                }
                .into_any(),
            };
            let meal_click = meal.clone();
            let row_label = ledger_reading(
                &time,
                &foods,
                row.debit_kcal,
                row.after_kcal,
                row.last,
            );
            view! {
                <li>
                    <button
                        type="button"
                        class="line"
                        class:landing=landing
                        aria-label=row_label
                        on:click=move |_| open_detail(ctx, meal_click.clone())
                    >
                        {photo}
                        <div>
                            <div class="time">{time}</div>
                            <div class="foods">{foods}</div>
                        </div>
                        <div class="amounts">
                            <div class="debit">{fmt_debit(row.debit_kcal)}</div>
                            <div class="after">
                                {fmt_number(row.after_kcal)} " "
                                <small>{qualifier(row.last)}</small>
                            </div>
                        </div>
                    </button>
                </li>
            }
        })
        .collect_view();
    view! { <ul class="ledger">{items}</ul> }.into_any()
}

fn today_body(
    ctx: Ctx,
    cam_click: NodeRef<html::Input>,
    gal_click: NodeRef<html::Input>,
) -> AnyView {
    let t = ctx.today.get();
    let variant = today_variant(t.has_api_key, t.has_plan, t.meals.len(), t.remaining_kcal);
    let goal = fmt_number(t.goal_kcal);
    let consumed = fmt_number(t.consumed.kcal);
    let remaining = fmt_number(t.remaining_kcal);

    match variant {
        TodayVariant::PrimeraVez => view! {
            <section class="balance" aria-label="Balance del día">
                <div class="label">"Te quedan hoy"</div>
                <div class="figure" role="img" aria-label=format!("Te quedan hoy: {}", spoken_kcal(t.goal_kcal))><span aria-hidden="true">{goal.clone()}</span><span class="unit" aria-hidden="true">"kcal"</span></div>
                <p class="of">{format!("Meta provisional: {goal} kcal")}</p>
            </section>
            <div class="notice" role="status">
                <svg aria-hidden="true" focusable="false"><use href="#i-key"></use></svg>
                <div>
                    <h2>"Falta tu clave de Gemini"</h2>
                    <p>"sôma usa tu propia clave para reconocer la comida. Pégala en Ajustes; solo se guarda en este teléfono."</p>
                </div>
            </div>
            <nav class="dock">
                <button type="button" class="btn btn-primary" on:click=move |_| open_settings(ctx)>"Ir a Ajustes"</button>
            </nav>
        }
        .into_any(),
        TodayVariant::SinPlan => view! {
            <section class="balance" aria-label="Balance del día">
                <div class="label">"Te quedan hoy"</div>
                <div class="figure" role="img" aria-label=format!("Te quedan hoy: {}", spoken_kcal(t.remaining_kcal))><span aria-hidden="true">{goal.clone()}</span><span class="unit" aria-hidden="true">"kcal"</span></div>
                <p class="of">{format!("Llevas {consumed} de {goal} kcal")}</p>
                <p class="macros">
                    <span>"Proteína " <b>{format!("{} g", fmt_number(t.consumed.protein_g))}</b></span>
                    <span>"Carbos " <b>{format!("{} g", fmt_number(t.consumed.carbs_g))}</b></span>
                    <span>"Grasa " <b>{format!("{} g", fmt_number(t.consumed.fat_g))}</b></span>
                </p>
            </section>
            {update_slot(ctx)}
            <div class="notice" role="status">
                <svg aria-hidden="true" focusable="false"><use href="#i-target"></use></svg>
                <div>
                    <h2>"Crea tu plan personalizado"</h2>
                    <p>{format!("sôma calcula tu meta con tu peso, estatura, cintura y nivel de actividad. Sin plan se usa la meta provisional de {goal} kcal.")}</p>
                    <button type="button" class="btn btn-secondary" on:click=move |_| open_plan(ctx)>"Crear mi plan"</button>
                </div>
            </div>
            {capture_dock(ctx, cam_click, gal_click)}
        }
        .into_any(),
        TodayVariant::Vacio => view! {
            <section class="balance" aria-label="Balance del día">
                <div class="label">"Te quedan hoy"</div>
                <div class="figure" role="img" aria-label=format!("Te quedan hoy: {}", spoken_kcal(t.remaining_kcal))><span aria-hidden="true">{remaining}</span><span class="unit" aria-hidden="true">"kcal"</span></div>
                <p class="of">{format!("Llevas 0 de {goal} kcal")}</p>
                <p class="macros">
                    <span>"Proteína " <b>{format!("{} g", fmt_number(t.consumed.protein_g))}</b></span>
                    <span>"Carbos " <b>{format!("{} g", fmt_number(t.consumed.carbs_g))}</b></span>
                    <span>"Grasa " <b>{format!("{} g", fmt_number(t.consumed.fat_g))}</b></span>
                </p>
            </section>
            {update_slot(ctx)}
            <div class="empty">
                <h2>"Día en blanco"</h2>
                <p>"Toma una foto de tu plato antes de comer. sôma identifica los alimentos y resta sus calorías de este saldo."</p>
            </div>
            {capture_dock(ctx, cam_click, gal_click)}
        }
        .into_any(),
        TodayVariant::Excedido => view! {
            <section class="balance over" aria-label="Balance del día">
                <div class="label">"Pasaste tu meta por"</div>
                <div class="figure" role="img" aria-label=format!("Pasaste tu meta por {}", spoken_kcal(t.remaining_kcal.abs()))>
                    <span aria-hidden="true">{fmt_number(t.remaining_kcal.abs())}</span>
                    <span class="unit" aria-hidden="true">"kcal"</span>
                </div>
                <p class="of">"Llevas " <b>{consumed}</b> " de " {goal} " kcal"</p>
                <p class="macros">
                    <span>"Proteína " <b>{format!("{} g", fmt_number(t.consumed.protein_g))}</b></span>
                    <span>"Carbos " <b>{format!("{} g", fmt_number(t.consumed.carbs_g))}</b></span>
                    <span>"Grasa " <b>{format!("{} g", fmt_number(t.consumed.fat_g))}</b></span>
                </p>
            </section>
            {update_slot(ctx)}
            <div class="ledger-head" aria-hidden="true"><span>"Comidas"</span><span>"Resta · saldo"</span></div>
            {ledger_view(ctx, &t)}
            {capture_dock(ctx, cam_click, gal_click)}
        }
        .into_any(),
        TodayVariant::Normal => view! {
            <section class="balance" aria-label="Balance del día">
                <div class="label">"Te quedan hoy"</div>
                <div class="figure" role="img" aria-label=format!("Te quedan hoy: {}", spoken_kcal(t.remaining_kcal))><span aria-hidden="true">{remaining}</span><span class="unit" aria-hidden="true">"kcal"</span></div>
                <p class="of">"Llevas " <b>{consumed}</b> " de " {goal} " kcal"</p>
                <p class="macros">
                    <span>"Proteína " <b>{format!("{} g", fmt_number(t.consumed.protein_g))}</b></span>
                    <span>"Carbos " <b>{format!("{} g", fmt_number(t.consumed.carbs_g))}</b></span>
                    <span>"Grasa " <b>{format!("{} g", fmt_number(t.consumed.fat_g))}</b></span>
                </p>
            </section>
            {update_slot(ctx)}
            <div class="ledger-head" aria-hidden="true"><span>"Comidas"</span><span>"Resta · saldo"</span></div>
            {ledger_view(ctx, &t)}
            <p class="ledger-foot">{next_meal_foot(t.remaining_kcal)}</p>
            {capture_dock(ctx, cam_click, gal_click)}
        }
        .into_any(),
    }
}

#[component]
fn HoyView(ctx: Ctx) -> impl IntoView {
    let camera_input = NodeRef::<html::Input>::new();
    let gallery_input = NodeRef::<html::Input>::new();
    let date_label = bridge::today_spanish();

    let body = move || today_body(ctx, camera_input, gallery_input);

    let on_camera = move |ev: web_sys::Event| {
        if let Some(input) = event_input(&ev) {
            start_analysis(ctx, input);
        }
    };
    let on_gallery = move |ev: web_sys::Event| {
        if let Some(input) = event_input(&ev) {
            start_analysis(ctx, input);
        }
    };

    view! {
        <main class="screen">
            <h1 class="visually-hidden" tabindex="-1">"Hoy"</h1>
            <header class="topbar">
                <div>
                    <img class="brand-logo" src="img/logo.svg" alt="sôma" />
                    <div class="date">{date_label}</div>
                </div>
                <div class="topbar-actions">
                    <button type="button" class="icon-btn" aria-label="Rutina" on:click=move |_| open_routine(ctx)>
                        <svg aria-hidden="true" focusable="false"><use href="#i-dumbbell"></use></svg>
                    </button>
                    <button type="button" class="icon-btn" aria-label="Ajustes" on:click=move |_| open_settings(ctx)>
                        <svg aria-hidden="true" focusable="false"><use href="#i-settings"></use></svg>
                    </button>
                </div>
            </header>
            {move || ctx.plan_note.get().map(|note| view! {
                <div class="notice" role="status">
                    <svg aria-hidden="true" focusable="false"><use href="#i-target"></use></svg>
                    <div><h2>"Plan actualizado"</h2><p>{note}</p></div>
                </div>
            })}
            {body}
            <input
                type="file"
                accept="image/*"
                capture="environment"
                class="visually-hidden"
                aria-label="Tomar foto con la cámara"
                node_ref=camera_input
                on:change=on_camera
            />
            <input
                type="file"
                accept="image/*"
                class="visually-hidden"
                aria-label="Elegir foto de la galería"
                node_ref=gallery_input
                on:change=on_gallery
            />
        </main>
    }
}


// ---------- dictado de voz (S15 / S18) ----------
// Apagado por defecto en 0.4.2 (feature `dictation`, ver ui/Cargo.toml). Para
// reactivarlo: `cd ui && trunk build --release --features dictation`.

#[cfg(feature = "dictation")]
const DICTATION_WORKLET_CODE: &str = r#"
class SomaRecProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buf = new Float32Array(4096);
    this.len = 0;
  }
  process(inputs) {
    const input = inputs[0];
    const ch = input && input[0];
    if (ch) {
      for (let i = 0; i < ch.length; i++) {
        this.buf[this.len++] = ch[i];
        if (this.len === this.buf.length) {
          this.port.postMessage(this.buf.slice(0));
          this.len = 0;
        }
      }
    }
    return true;
  }
}
registerProcessor('soma-rec', SomaRecProcessor);
"#;

#[cfg(feature = "dictation")]
struct DictationCapture {
    stream: web_sys::MediaStream,
    context: web_sys::AudioContext,
    source: web_sys::MediaStreamAudioSourceNode,
    node: web_sys::AudioNode,
    gain: web_sys::GainNode,
    script: Option<web_sys::ScriptProcessorNode>,
    port: Option<web_sys::MessagePort>,
    closure: Option<Closure<dyn FnMut(JsValue)>>,
    samples: Rc<RefCell<Vec<f32>>>,
    sample_rate: u32,
}

#[cfg(feature = "dictation")]
thread_local! {
    static DICTATION_CAPTURE: RefCell<Option<DictationCapture>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg(feature = "dictation")]
enum DictationView {
    Inactivo,
    Solicitando,
    Grabando,
    Transcribiendo,
    SinMicrofono,
}

#[cfg(feature = "dictation")]
fn dictation_view(ctx: Ctx) -> DictationView {
    if ctx.dictation_permission_denied.get() {
        return DictationView::SinMicrofono;
    }
    match ctx.dictation_machine.get().state {
        DictationState::Solicitando => DictationView::Solicitando,
        DictationState::Grabando => DictationView::Grabando,
        DictationState::Transcribiendo => DictationView::Transcribiendo,
        _ => DictationView::Inactivo,
    }
}

#[cfg(feature = "dictation")]
fn stop_audio_parts(
    stream: Option<&web_sys::MediaStream>,
    context: Option<&web_sys::AudioContext>,
    source: Option<&web_sys::MediaStreamAudioSourceNode>,
    node: Option<&web_sys::AudioNode>,
    gain: Option<&web_sys::GainNode>,
    script: Option<&web_sys::ScriptProcessorNode>,
    port: Option<&web_sys::MessagePort>,
) {
    if let Some(port) = port {
        port.set_onmessage(None);
    }
    if let Some(sp) = script {
        sp.set_onaudioprocess(None);
    }
    if let Some(node) = node {
        let _ = node.disconnect();
    }
    if let Some(source) = source {
        let _ = source.disconnect();
    }
    if let Some(gain) = gain {
        let _ = gain.disconnect();
    }
    if let Some(stream) = stream {
        stop_stream(stream);
    }
    if let Some(context) = context {
        let _ = context.close();
    }
}

#[cfg(feature = "dictation")]
fn take_capture() -> Option<(DictationCapture, Vec<f32>)> {
    DICTATION_CAPTURE.with(|cell| {
        let cap = cell.borrow_mut().take()?;
        let samples = std::mem::take(&mut *cap.samples.borrow_mut());
        Some((cap, samples))
    })
}

#[cfg(feature = "dictation")]
fn drop_capture_parts(cap: DictationCapture) {
    stop_audio_parts(
        Some(&cap.stream),
        Some(&cap.context),
        Some(&cap.source),
        Some(&cap.node),
        Some(&cap.gain),
        cap.script.as_ref(),
        cap.port.as_ref(),
    );
    drop(cap.closure);
}

#[cfg(feature = "dictation")]
fn release_dictation_capture() {
    if let Some((cap, _)) = take_capture() {
        drop_capture_parts(cap);
    }
}

#[cfg(feature = "dictation")]
fn stop_capture_with_samples() -> Option<(Vec<f32>, u32)> {
    let (cap, samples) = take_capture()?;
    let rate = cap.sample_rate;
    drop_capture_parts(cap);
    Some((samples, rate))
}

#[cfg(feature = "dictation")]
fn abort_dictation(ctx: Ctx) {
    let m = ctx.dictation_machine.get_untracked();
    let was_transcribing = m.state == DictationState::Transcribiendo;
    release_dictation_capture();
    let next = m
        .transition(DictationEvent::Cancel)
        .unwrap_or_default();
    ctx.dictation_machine.set(next);
    ctx.dictation_elapsed_ms.set(0);
    ctx.dictation_transcribe_ms.set(0);
    ctx.dictation_level.set(0.0);
    ctx.dictation_error.set(None);
    ctx.dictation_permission_denied.set(false);
    ctx.dictation_confirm.set(None);
    ctx.dictation_restore_cursor.set(None);
    if was_transcribing {
        spawn_local(async move {
            let _ = bridge::cancel_transcription().await;
        });
    }
}

#[cfg(feature = "dictation")]
fn js_error_name(err: &JsValue) -> String {
    if let Ok(name) = js_sys::Reflect::get(err, &JsValue::from_str("name"))
        && let Some(name) = name.as_string()
    {
        return name;
    }
    if let Some(text) = err.as_string() {
        if text.contains("NotAllowed") {
            return "NotAllowedError".into();
        }
        if text.contains("NotFound") {
            return "NotFoundError".into();
        }
        if text.contains("NotReadable") {
            return "NotReadableError".into();
        }
        if text.contains("NotSupported") {
            return "NotSupportedError".into();
        }
        if text.contains("Security") {
            return "SecurityError".into();
        }
    }
    String::new()
}

#[cfg(feature = "dictation")]
fn dictation_audio_constraints() -> JsValue {
    let audio = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &audio,
        &JsValue::from_str("channelCount"),
        &JsValue::from(1),
    );
    for key in [
        "echoCancellation",
        "noiseSuppression",
        "autoGainControl",
    ] {
        let _ = js_sys::Reflect::set(
            &audio,
            &JsValue::from_str(key),
            &JsValue::TRUE,
        );
    }
    let constraints = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&constraints, &JsValue::from_str("audio"), &audio);
    let _ = js_sys::Reflect::set(
        &constraints,
        &JsValue::from_str("video"),
        &JsValue::FALSE,
    );
    constraints.into()
}

#[cfg(feature = "dictation")]
fn create_dictation_context() -> Result<web_sys::AudioContext, JsValue> {
    let options = web_sys::AudioContextOptions::new();
    options.set_sample_rate(16_000.0);
    web_sys::AudioContext::new_with_context_options(&options)
        .or_else(|_| web_sys::AudioContext::new())
}

#[cfg(feature = "dictation")]
async fn try_worklet_node(
    context: &web_sys::AudioContext,
    on_chunk: &Closure<dyn FnMut(JsValue)>,
) -> Option<(web_sys::AudioWorkletNode, web_sys::MessagePort)> {
    let base: &web_sys::BaseAudioContext = context.unchecked_ref();
    let worklet = base.audio_worklet().ok()?;
    let parts = js_sys::Array::of1(&JsValue::from_str(DICTATION_WORKLET_CODE));
    let bag = web_sys::BlobPropertyBag::new();
    bag.set_type("application/javascript");
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts.into(), &bag).ok()?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).ok()?;
    let added = match worklet.add_module(&url) {
        Ok(promise) => JsFuture::from(promise).await.is_ok(),
        Err(_) => false,
    };
    let _ = web_sys::Url::revoke_object_url(&url);
    if !added {
        return None;
    }
    let options = web_sys::AudioWorkletNodeOptions::new();
    options.set_number_of_inputs(1);
    options.set_number_of_outputs(1);
    options.set_channel_count(1);
    let out_channels = js_sys::Array::of1(&JsValue::from(1));
    options.set_output_channel_count(&out_channels.into());
    let node = web_sys::AudioWorkletNode::new_with_options(base, "soma-rec", &options).ok()?;
    let port = node.port().ok()?;
    port.set_onmessage(Some(on_chunk.as_ref().unchecked_ref()));
    Some((node, port))
}

#[cfg(feature = "dictation")]
fn extract_dictation_chunk(ev: &JsValue) -> Vec<f32> {
    if let Some(event) = ev.dyn_ref::<web_sys::AudioProcessingEvent>()
        && let Ok(buffer) = event.input_buffer()
        && let Ok(data) = buffer.get_channel_data(0)
    {
        return data;
    }
    if let Ok(data) = js_sys::Reflect::get(ev, &JsValue::from_str("data")) {
        if let Some(arr) = data.dyn_ref::<js_sys::Float32Array>() {
            return arr.to_vec();
        }
        if let Ok(arr) = data.dyn_into::<js_sys::Array>() {
            let mut out = Vec::with_capacity(arr.length() as usize);
            for value in arr.iter() {
                if let Some(v) = value.as_f64() {
                    out.push(v as f32);
                }
            }
            return out;
        }
    }
    Vec::new()
}

#[cfg(feature = "dictation")]
fn fail_dictation_start(ctx: Ctx, generation: u64, kind: MicErrorKind) {
    let current = ctx.dictation_machine.get_untracked();
    if current.state != DictationState::Solicitando || current.generation != generation {
        return;
    }
    release_dictation_capture();
    ctx.dictation_elapsed_ms.set(0);
    ctx.dictation_level.set(0.0);
    if is_mic_permission_denied(kind) {
        if let Some(next) = current.transition(DictationEvent::PermissionDenied) {
            ctx.dictation_machine.set(next);
        }
        ctx.dictation_error.set(None);
        ctx.dictation_permission_denied.set(true);
        announce(ctx, DICTATION_NO_PERMISSION_TITLE);
    } else {
        let Some(err_state) = current.transition(DictationEvent::StartFailed) else {
            return;
        };
        let next = err_state
            .transition(DictationEvent::Dismiss)
            .unwrap_or(err_state);
        ctx.dictation_machine.set(next);
        let message = mic_error_message(kind).to_string();
        ctx.dictation_error.set(Some(message.clone()));
        announce(ctx, message);
    }
}

#[cfg(feature = "dictation")]
async fn start_dictation_capture(ctx: Ctx, generation: u64) {
    let Some(window) = web_sys::window() else {
        fail_dictation_start(ctx, generation, MicErrorKind::NotSupported);
        return;
    };
    let nav = window.navigator();
    let media_devices = match js_sys::Reflect::get(&nav, &JsValue::from_str("mediaDevices")) {
        Ok(v) if !v.is_undefined() && !v.is_null() => v,
        _ => {
            fail_dictation_start(ctx, generation, MicErrorKind::NotSupported);
            return;
        }
    };
    let get_user_media = match js_sys::Reflect::get(
        &media_devices,
        &JsValue::from_str("getUserMedia"),
    )
    .ok()
    .and_then(|v| v.dyn_into::<js_sys::Function>().ok())
    {
        Some(f) => f,
        None => {
            fail_dictation_start(ctx, generation, MicErrorKind::NotSupported);
            return;
        }
    };
    let promise_val = match get_user_media.call1(&media_devices, &dictation_audio_constraints())
    {
        Ok(v) => v,
        Err(err) => {
            fail_dictation_start(ctx, generation, classify_mic_error(&js_error_name(&err)));
            return;
        }
    };
    let promise: js_sys::Promise = match promise_val.dyn_into() {
        Ok(p) => p,
        Err(_) => {
            fail_dictation_start(ctx, generation, MicErrorKind::Unknown);
            return;
        }
    };
    let stream_val = match JsFuture::from(promise).await {
        Ok(v) => v,
        Err(err) => {
            fail_dictation_start(ctx, generation, classify_mic_error(&js_error_name(&err)));
            return;
        }
    };
    let current = ctx.dictation_machine.get_untracked();
    if current.state != DictationState::Solicitando
        || current.generation != generation
        || ctx.screen.get_untracked() != Screen::Texto
    {
        stop_stream_value(&stream_val);
        return;
    }
    let stream: web_sys::MediaStream = match stream_val.dyn_into() {
        Ok(s) => s,
        Err(_) => {
            fail_dictation_start(ctx, generation, MicErrorKind::Unknown);
            return;
        }
    };
    let tracks = stream.get_tracks();
    let mut has_audio = false;
    for i in 0..tracks.length() {
        if let Ok(track) = tracks.get(i).dyn_into::<web_sys::MediaStreamTrack>()
            && track.kind() == "audio"
        {
            has_audio = true;
            break;
        }
    }
    if !has_audio {
        stop_stream(&stream);
        fail_dictation_start(ctx, generation, MicErrorKind::NotFound);
        return;
    }
    let context = match create_dictation_context() {
        Ok(c) => c,
        Err(_) => {
            stop_stream(&stream);
            fail_dictation_start(ctx, generation, MicErrorKind::NotSupported);
            return;
        }
    };
    if context.state() == web_sys::AudioContextState::Suspended
        && let Ok(promise) = context.resume()
    {
        let _ = JsFuture::from(promise).await;
    }
    let sample_rate = context.sample_rate().round() as u32;
    if !(8000..=48000).contains(&sample_rate) {
        let _ = context.close();
        stop_stream(&stream);
        fail_dictation_start(ctx, generation, MicErrorKind::NotSupported);
        return;
    }
    let source = match context.create_media_stream_source(&stream) {
        Ok(s) => s,
        Err(_) => {
            let _ = context.close();
            stop_stream(&stream);
            fail_dictation_start(ctx, generation, MicErrorKind::Unknown);
            return;
        }
    };
    let gain = match context.create_gain() {
        Ok(g) => g,
        Err(_) => {
            let _ = source.disconnect();
            let _ = context.close();
            stop_stream(&stream);
            fail_dictation_start(ctx, generation, MicErrorKind::Unknown);
            return;
        }
    };
    gain.gain().set_value(0.0);
    let samples = Rc::new(RefCell::new(Vec::<f32>::with_capacity(
        dictation_max_samples(sample_rate),
    )));
    let last_announced = Rc::new(Cell::new(0u64));
    let full_flag = Rc::new(Cell::new(false));
    let chunk_samples = samples.clone();
    let chunk_last = last_announced.clone();
    let chunk_full = full_flag.clone();
    let on_chunk = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
        if chunk_full.get() {
            return;
        }
        let current = ctx.dictation_machine.get_untracked();
        if current.state != DictationState::Grabando
            || current.generation != generation
            || ctx.screen.get_untracked() != Screen::Texto
        {
            return;
        }
        let chunk = extract_dictation_chunk(&ev);
        if chunk.is_empty() {
            return;
        }
        {
            let mut buffer = chunk_samples.borrow_mut();
            let max = dictation_max_samples(sample_rate);
            let remaining = max.saturating_sub(buffer.len());
            if remaining == 0 {
                return;
            }
            let take = chunk.len().min(remaining);
            buffer.extend_from_slice(&chunk[..take]);
        }
        let count = chunk_samples.borrow().len();
        let elapsed = dictation_elapsed_ms(count, sample_rate);
        ctx.dictation_elapsed_ms.set(elapsed);
        ctx.dictation_level.set(rms_level(&chunk));
        if let Some((milestone, message)) =
            dictation_tick_announcement(elapsed, chunk_last.get())
        {
            chunk_last.set(milestone);
            announce(ctx, message);
        }
        if dictation_is_full(count, sample_rate) && !chunk_full.get() {
            chunk_full.set(true);
            // Fuera del callback: finish libera y destruye este mismo Closure.
            spawn_local(async move {
                finish_dictation(ctx, generation, true);
            });
        }
    });
    let mut port: Option<web_sys::MessagePort> = None;
    let mut script: Option<web_sys::ScriptProcessorNode> = None;
    let worklet = try_worklet_node(&context, &on_chunk).await;
    let current = ctx.dictation_machine.get_untracked();
    if current.state != DictationState::Solicitando
        || current.generation != generation
        || ctx.screen.get_untracked() != Screen::Texto
    {
        if let Some((node, node_port)) = worklet {
            let node: web_sys::AudioNode = node.unchecked_into();
            stop_audio_parts(
                Some(&stream),
                Some(&context),
                Some(&source),
                Some(&node),
                Some(&gain),
                None,
                Some(&node_port),
            );
        } else {
            stop_audio_parts(
                Some(&stream),
                Some(&context),
                Some(&source),
                None,
                Some(&gain),
                None,
                None,
            );
        }
        return;
    }
    let node: web_sys::AudioNode = if let Some((worklet_node, worklet_port)) = worklet {
        port = Some(worklet_port);
        worklet_node.unchecked_into()
    } else {
        match context
            .create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(
                4096, 1, 1,
            ) {
            Ok(sp) => {
                sp.set_onaudioprocess(Some(on_chunk.as_ref().unchecked_ref()));
                let node: web_sys::AudioNode = sp.clone().unchecked_into();
                script = Some(sp);
                node
            }
            Err(_) => {
                stop_audio_parts(
                    Some(&stream),
                    Some(&context),
                    Some(&source),
                    None,
                    Some(&gain),
                    None,
                    None,
                );
                fail_dictation_start(ctx, generation, MicErrorKind::NotSupported);
                return;
            }
        }
    };
    let destination: web_sys::AudioNode = context.destination().unchecked_into();
    let connected = source.connect_with_audio_node(&node).is_ok()
        && node.connect_with_audio_node(&gain).is_ok()
        && gain.connect_with_audio_node(&destination).is_ok();
    if !connected {
        stop_audio_parts(
            Some(&stream),
            Some(&context),
            Some(&source),
            Some(&node),
            Some(&gain),
            script.as_ref(),
            port.as_ref(),
        );
        fail_dictation_start(ctx, generation, MicErrorKind::NotSupported);
        return;
    }
    let capture = DictationCapture {
        stream,
        context,
        source,
        node,
        gain,
        script,
        port,
        closure: Some(on_chunk),
        samples,
        sample_rate,
    };
    let replaced = DICTATION_CAPTURE.with(|cell| cell.borrow_mut().replace(capture));
    if let Some(old) = replaced {
        drop_capture_parts(old);
    }
    let current = ctx.dictation_machine.get_untracked();
    let Some(next) = current.transition(DictationEvent::PermissionGranted) else {
        release_dictation_capture();
        return;
    };
    if next.generation != generation {
        release_dictation_capture();
        return;
    }
    ctx.dictation_machine.set(next);
    ctx.dictation_elapsed_ms.set(0);
    ctx.dictation_level.set(0.0);
    announce(ctx, DICTATION_ANNOUNCE_RECORDING);
}

#[cfg(feature = "dictation")]
fn start_dictation(ctx: Ctx) {
    if ctx.screen.get_untracked() != Screen::Texto
        || ctx.dictation_permission_denied.get_untracked()
    {
        return;
    }
    let current = ctx.dictation_machine.get_untracked();
    if !current.state.can_start() {
        return;
    }
    let Some(next) = current.transition(DictationEvent::Start) else {
        return;
    };
    // Guarda la selección del cuadro antes de que el WebView lo desmonte.
    let len = ctx.dictation_text.get_untracked().encode_utf16().count();
    let selection = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.query_selector("#meal-text").ok().flatten())
        .and_then(|el| el.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
        .map(|ta| {
            let start = ta
                .selection_start()
                .ok()
                .flatten()
                .map(|v| v as usize)
                .unwrap_or(len);
            let end = ta
                .selection_end()
                .ok()
                .flatten()
                .map(|v| v as usize)
                .unwrap_or(start);
            (start.min(len), end.min(len))
        })
        .unwrap_or((len, len));
    ctx.dictation_selection.set(selection);
    release_dictation_capture();
    ctx.dictation_error.set(None);
    ctx.dictation_elapsed_ms.set(0);
    ctx.dictation_transcribe_ms.set(0);
    ctx.dictation_level.set(0.0);
    ctx.dictation_restore_cursor.set(None);
    ctx.dictation_machine.set(next);
    let generation = next.generation;
    spawn_local(async move {
        start_dictation_capture(ctx, generation).await;
    });
}

#[cfg(feature = "dictation")]
fn apply_dictation_result(ctx: Ctx, dictated: &str) -> bool {
    let existing = ctx.dictation_text.get_untracked();
    let len = existing.encode_utf16().count();
    let (start, end) = ctx.dictation_selection.get_untracked();
    let insertion = insert_dictated_text(
        &existing,
        start.min(len),
        end.min(len),
        dictated,
    );
    ctx.dictation_text.set(insertion.text);
    ctx.dictation_restore_cursor.set(Some(insertion.cursor));
    true
}

#[cfg(feature = "dictation")]
fn fail_dictation_result(ctx: Ctx, generation: u64, message: &str) {
    let current = ctx.dictation_machine.get_untracked();
    if current.state != DictationState::Transcribiendo
        || !current.accepts_generation(generation)
        || ctx.screen.get_untracked() != Screen::Texto
    {
        return;
    }
    let Some(err_state) = current.apply_result(generation, false) else {
        return;
    };
    let next = err_state
        .transition(DictationEvent::Dismiss)
        .unwrap_or(err_state);
    ctx.dictation_machine.set(next);
    ctx.dictation_transcribe_ms.set(0);
    ctx.dictation_restore_cursor.set(None);
    ctx.dictation_error.set(Some(message.to_string()));
    announce(ctx, message);
}

#[cfg(feature = "dictation")]
fn finish_dictation(ctx: Ctx, generation: u64, from_auto: bool) {
    let current = ctx.dictation_machine.get_untracked();
    if current.state != DictationState::Grabando || current.generation != generation {
        return;
    }
    let Some((samples, sample_rate)) = stop_capture_with_samples() else {
        fail_dictation_start(ctx, generation, MicErrorKind::Unknown);
        return;
    };
    let count = samples.len();
    ctx.dictation_level.set(0.0);
    ctx.dictation_confirm.set(None);
    if sample_rate == 0 || dictation_too_short(count, sample_rate) {
        let Some(machine) = current.transition(DictationEvent::Stop) else {
            return;
        };
        let Some(machine) = machine.transition(DictationEvent::ResultFailed) else {
            return;
        };
        let machine = machine.transition(DictationEvent::Dismiss).unwrap_or(machine);
        ctx.dictation_machine.set(machine);
        ctx.dictation_transcribe_ms.set(0);
        ctx.dictation_restore_cursor.set(None);
        ctx.dictation_error.set(Some(DICTATION_TOO_SHORT.to_string()));
        announce(ctx, DICTATION_TOO_SHORT);
        return;
    }
    let (pcm_base64, sent_rate) = dictation_pcm_payload(&samples, sample_rate);
    let elapsed =
        dictation_elapsed_ms(count, sample_rate).min(DICTATION_MAX_DURATION_MS);
    ctx.dictation_elapsed_ms.set(elapsed);
    ctx.dictation_transcribe_ms.set(0);
    let Some(next) = current.transition(DictationEvent::Stop) else {
        return;
    };
    ctx.dictation_machine.set(next);
    if from_auto {
        announce(
            ctx,
            format!("{DICTATION_ANNOUNCE_STOPPED_MAX} {DICTATION_ANNOUNCE_TRANSCRIBING}"),
        );
    } else {
        announce(ctx, DICTATION_ANNOUNCE_TRANSCRIBING);
    }
    spawn_local(async move {
        let mut announced_slow = false;
        loop {
            sleep_ms(250).await;
            let tick = ctx.dictation_machine.get_untracked();
            if tick.state != DictationState::Transcribiendo
                || !tick.accepts_generation(generation)
                || ctx.screen.get_untracked() != Screen::Texto
            {
                break;
            }
            let transcribe_elapsed =
                ctx.dictation_transcribe_ms.get_untracked().saturating_add(250);
            ctx.dictation_transcribe_ms.set(transcribe_elapsed);
            if let Some(message) =
                transcribe_slow_announcement(transcribe_elapsed, announced_slow)
            {
                announced_slow = true;
                announce(ctx, message);
            }
        }
    });
    spawn_local(async move {
        let outcome = bridge::transcribe_audio(&pcm_base64, sent_rate).await;
        let current = ctx.dictation_machine.get_untracked();
        if current.state != DictationState::Transcribiendo
            || !current.accepts_generation(generation)
            || ctx.screen.get_untracked() != Screen::Texto
        {
            return;
        }
        let outcome = match outcome {
            Ok(dto) => dictation_outcome_message(Ok(dto.text.as_str())),
            Err(raw) => dictation_outcome_message(Err(raw.as_str())),
        };
        match outcome {
            DictationOutcome::Ready(text) => {
                let Some(ready) = current.apply_result(generation, true) else {
                    return;
                };
                ctx.dictation_machine.set(ready);
                apply_dictation_result(ctx, &text);
                let Some(next) = ctx
                    .dictation_machine
                    .get_untracked()
                    .transition(DictationEvent::Dismiss)
                else {
                    return;
                };
                ctx.dictation_machine.set(next);
                ctx.dictation_transcribe_ms.set(0);
                ctx.dictation_error.set(None);
                announce(ctx, DICTATION_ANNOUNCE_READY);
            }
            DictationOutcome::Failed(message) => {
                fail_dictation_result(ctx, generation, &message)
            }
        }
    });
}

#[cfg(feature = "dictation")]
fn request_cancel_dictation(ctx: Ctx) {
    let state = ctx.dictation_machine.get_untracked().state;
    match state {
        DictationState::Grabando => {
            ctx.dictation_confirm.set(Some(ConfirmDialogCopy::new(
                DICTATION_CONFIRM_RECORDING_TITLE,
                DICTATION_CONFIRM_RECORDING_BODY,
                DICTATION_CONFIRM_RECORDING_SAFE,
                DICTATION_CONFIRM_RECORDING_DANGER,
            )));
        }
        DictationState::Transcribiendo => {
            ctx.dictation_confirm.set(Some(ConfirmDialogCopy::new(
                DICTATION_CONFIRM_TRANSCRIBING_TITLE,
                DICTATION_CONFIRM_TRANSCRIBING_BODY,
                DICTATION_CONFIRM_TRANSCRIBING_SAFE,
                DICTATION_CONFIRM_TRANSCRIBING_DANGER,
            )));
        }
        DictationState::Solicitando => abort_dictation(ctx),
        _ => {}
    }
}

#[cfg(feature = "dictation")]
fn confirm_cancel_dictation(ctx: Ctx) {
    let state = ctx.dictation_machine.get_untracked().state;
    abort_dictation(ctx);
    if state == DictationState::Transcribiendo {
        spawn_local(async move {
            let _ = bridge::cancel_transcription().await;
        });
    }
}

#[cfg(feature = "dictation")]
fn current_meal_cursor() -> Option<usize> {
    let doc = web_sys::window()?.document()?;
    let el = doc.query_selector("#meal-text").ok()??;
    let ta = el.dyn_into::<web_sys::HtmlTextAreaElement>().ok()?;
    Some(
        ta.selection_end()
            .ok()
            .flatten()
            .map(|v| v as usize)
            .unwrap_or_else(|| ta.value().encode_utf16().count()),
    )
}

#[cfg(feature = "dictation")]
fn return_to_keyboard(ctx: Ctx) {
    let cursor = current_meal_cursor().unwrap_or_else(|| {
        ctx.dictation_text
            .get_untracked()
            .encode_utf16()
            .count()
    });
    ctx.dictation_permission_denied.set(false);
    let current = ctx.dictation_machine.get_untracked();
    if let Some(next) = current.transition(DictationEvent::Dismiss) {
        ctx.dictation_machine.set(next);
    } else if let Some(next) = current.transition(DictationEvent::Cancel) {
        ctx.dictation_machine.set(next);
    }
    ctx.dictation_restore_cursor.set(Some(cursor));
}

#[cfg(feature = "dictation")]
fn sync_meal_textarea(ctx: Ctx) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(Some(el)) = doc.query_selector("#meal-text") else {
        return;
    };
    let Ok(ta) = el.dyn_into::<web_sys::HtmlTextAreaElement>() else {
        return;
    };
    let value = ctx.dictation_text.get_untracked();
    if ta.value() != value {
        ta.set_value(&value);
    }
}

#[cfg(feature = "dictation")]
fn focus_meal_textarea(cursor: Option<usize>) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(Some(el)) = doc.query_selector("#meal-text") else {
        return;
    };
    let Ok(ta) = el.dyn_into::<web_sys::HtmlTextAreaElement>() else {
        return;
    };
    let pos = cursor.unwrap_or_else(|| ta.value().encode_utf16().count());
    let _ = ta.focus();
    let _ = ta.set_selection_range(pos as u32, pos as u32);
}

#[cfg(feature = "dictation")]
fn focus_main_heading() {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if let Ok(Some(el)) = doc.query_selector("main h1")
        && let Some(heading) = el.dyn_ref::<web_sys::HtmlElement>()
    {
        let _ = heading.focus();
    }
}

#[cfg(feature = "dictation")]
#[component]
fn TextView(ctx: Ctx) -> impl IntoView {
    let text = ctx.dictation_text;
    let error = RwSignal::new(Option::<String>::None);
    let on_input = move |ev: web_sys::Event| {
        text.set(event_textarea_value(&ev));
        error.set(None);
    };
    let submit = move |_| match source_from_text(&text.get_untracked()) {
        Ok(source) => begin_analysis(ctx, source),
        Err(message) => error.set(Some(message.to_string())),
    };
    let back = move |_| {
        if ctx.dictation_permission_denied.get_untracked() {
            return_to_keyboard(ctx);
            return;
        }
        let state = ctx.dictation_machine.get_untracked().state;
        if state.is_busy() {
            request_cancel_dictation(ctx);
            return;
        }
        abort_dictation(ctx);
        ctx.source.set(None);
        ctx.error.set(None);
        ctx.screen.set(Screen::Hoy);
    };
    let keyboard = move |_| return_to_keyboard(ctx);
    let start_click = move |_| start_dictation(ctx);
    let finish_click = move |_| {
        let generation = ctx.dictation_machine.get_untracked().generation;
        finish_dictation(ctx, generation, false);
    };
    let cancel_click = move |_| request_cancel_dictation(ctx);
    let on_safe = Callback::new(move |_: ()| {});
    let on_danger = Callback::new(move |_: ()| confirm_cancel_dictation(ctx));

    let last_view = Rc::new(Cell::new(dictation_view(ctx)));
    Effect::new(move |_| {
        let view = dictation_view(ctx);
        if view != last_view.get() {
            last_view.set(view);
            let restore = if view == DictationView::Inactivo {
                ctx.dictation_restore_cursor.get_untracked()
            } else {
                None
            };
            spawn_local(async move {
                sleep_ms(0).await;
                if view == DictationView::Inactivo {
                    sync_meal_textarea(ctx);
                    if let Some(cursor) = restore {
                        ctx.dictation_restore_cursor.set(None);
                        focus_meal_textarea(Some(cursor));
                    } else {
                        focus_main_heading();
                    }
                } else {
                    focus_main_heading();
                }
            });
        }
    });

    on_cleanup(move || {
        abort_dictation(ctx);
    });

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button
                    type="button"
                    class="icon-btn"
                    aria-label=move || if ctx.dictation_permission_denied.get() { "Volver" } else { "Cancelar" }
                    on:click=back
                >
                    {move || if ctx.dictation_permission_denied.get() {
                        view! { <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg> }.into_any()
                    } else {
                        view! { <svg aria-hidden="true" focusable="false"><use href="#i-close"></use></svg> }.into_any()
                    }}
                </button>
                <h1 class="title" tabindex="-1">"Nueva comida"</h1>
            </header>
            {move || match dictation_view(ctx) {
                DictationView::Inactivo | DictationView::Solicitando => view! {
                    <div class="describe">
                        <label class="describe-label" for="meal-text">{TEXT_DESCRIPTION_LABEL}</label>
                        <textarea
                            id="meal-text"
                            class="textarea"
                            rows="4"
                            placeholder=TEXT_DESCRIPTION_PLACEHOLDER
                            aria-describedby="meal-text-help meal-text-error"
                            aria-invalid=move || if error.get().is_some() { "true" } else { "false" }
                            on:input=on_input
                        ></textarea>
                        {move || error.get().map(|message| view! {
                            <p class="help" id="meal-text-error" role="alert" style="color:var(--danger)">{message}</p>
                        })}
                        {move || ctx.dictation_error.get().map(|message| view! {
                            <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                        })}
                        {move || if ctx.dictation_machine.get().state == DictationState::Solicitando {
                            Some(view! { <p class="help" role="status">"Pidiendo permiso para el micrófono…"</p> })
                        } else {
                            None
                        }}
                        <p class="help" id="meal-text-help">{TEXT_DESCRIPTION_HELP}</p>
                    </div>
                    <nav class="dock">
                        <button
                            type="button"
                            class="btn btn-secondary"
                            aria-label=DICTATION_START_ARIA_LABEL
                            disabled=move || ctx.dictation_machine.get().state.is_busy()
                            aria-busy=move || if ctx.dictation_machine.get().state.is_busy() { "true" } else { "false" }
                            on:click=start_click
                        >
                            <svg aria-hidden="true" focusable="false"><use href="#i-mic"></use></svg>
                            {DICTATION_START_LABEL}
                        </button>
                        <button type="button" class="btn btn-primary wide" on:click=submit>{TEXT_SUBMIT_LABEL}</button>
                    </nav>
                }.into_any(),
                DictationView::Grabando => view! {
                    <div class="describe">
                        <span class="describe-label">{TEXT_DESCRIPTION_LABEL}</span>
                        <div class="textarea dictation-preview" aria-hidden="true">{move || text.get()}</div>
                    </div>
                    <section class="recording" role="status" aria-live="polite">
                        <div class="rec-dot" aria-hidden="true"></div>
                        <div
                            class="rec-time"
                            aria-label=move || dictation_time_aria(ctx.dictation_elapsed_ms.get())
                        >
                            {move || dictation_time_label(ctx.dictation_elapsed_ms.get())}
                            <small>" de 0:30"</small>
                        </div>
                        <div class="rec-bars" aria-hidden="true">
                            {[0.45f32, 0.7, 0.9, 1.0, 0.85, 1.0, 0.75, 0.9, 0.55].into_iter().map(|factor| view! {
                                <i style=move || {
                                    let level = ctx.dictation_level.get() * factor;
                                    format!("height:{}px;animation:none", meter_bar_height(level))
                                }></i>
                            }).collect_view()}
                        </div>
                        <h2>{DICTATION_RECORDING_TITLE}</h2>
                        <p>{DICTATION_RECORDING_BODY}</p>
                    </section>
                    <nav class="dock dictation-dock">
                        <button type="button" class="btn btn-secondary" on:click=cancel_click>{DICTATION_CANCEL_LABEL}</button>
                        <button type="button" class="btn btn-primary" on:click=finish_click>
                            <svg aria-hidden="true" focusable="false"><use href="#i-stop"></use></svg>
                            {DICTATION_STOP_LABEL}
                        </button>
                    </nav>
                }.into_any(),
                DictationView::Transcribiendo => view! {
                    <section class="recording" role="status" aria-live="polite">
                        <h2>{DICTATION_TRANSCRIBING_TITLE}</h2>
                        <p>{DICTATION_TRANSCRIBING_BODY}</p>
                        <p class="rec-estimate">
                            {move || transcribe_wait_label(estimate_transcribe_seconds(ctx.dictation_elapsed_ms.get()))}
                        </p>
                        <div
                            class="rec-progress"
                            role="progressbar"
                            aria-label=DICTATION_TRANSCRIBE_PROGRESS_LABEL
                            aria-valuemin="0"
                            aria-valuemax="100"
                            aria-valuenow=move || {
                                dictation_transcribe_progress_percent(
                                    ctx.dictation_transcribe_ms.get(),
                                    estimate_transcribe_seconds(ctx.dictation_elapsed_ms.get()),
                                ).to_string()
                            }
                            aria-valuetext=move || {
                                format!(
                                    "Transcribiendo, unos {} segundos",
                                    estimate_transcribe_seconds(ctx.dictation_elapsed_ms.get())
                                )
                            }
                        >
                            <i style=move || {
                                format!(
                                    "width:{}%",
                                    dictation_transcribe_progress_percent(
                                        ctx.dictation_transcribe_ms.get(),
                                        estimate_transcribe_seconds(ctx.dictation_elapsed_ms.get()),
                                    )
                                )
                            }></i>
                        </div>
                    </section>
                    <nav class="dock">
                        <button type="button" class="btn btn-secondary" on:click=cancel_click>{DICTATION_CANCEL_LABEL}</button>
                    </nav>
                }.into_any(),
                DictationView::SinMicrofono => view! {
                    <div class="notice" role="alert">
                        <svg aria-hidden="true" focusable="false"><use href="#i-mic"></use></svg>
                        <div>
                            <h2>{DICTATION_NO_PERMISSION_TITLE}</h2>
                            <p>{DICTATION_NO_PERMISSION_BODY}</p>
                        </div>
                    </div>
                    <nav class="dock">
                        <button type="button" class="btn btn-primary" on:click=keyboard>{DICTATION_KEYBOARD_LABEL}</button>
                    </nav>
                }.into_any(),
            }}
            <ConfirmDialog request=ctx.dictation_confirm on_safe=on_safe on_danger=on_danger />
        </main>
    }
}



// Vista sin dictado (feature `dictation` apagada): solo el cuadro de texto y
// «Estimar comida» a ancho completo. No registra micrófono ni AudioContext.
#[cfg(not(feature = "dictation"))]
#[component]
fn TextView(ctx: Ctx) -> impl IntoView {
    let text = ctx.dictation_text;
    let error = RwSignal::new(Option::<String>::None);
    let on_input = move |ev: web_sys::Event| {
        text.set(event_textarea_value(&ev));
        error.set(None);
    };
    let submit = move |_| match source_from_text(&text.get_untracked()) {
        Ok(source) => begin_analysis(ctx, source),
        Err(message) => error.set(Some(message.to_string())),
    };
    let back = move |_| {
        ctx.source.set(None);
        ctx.error.set(None);
        ctx.screen.set(Screen::Hoy);
    };

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Cancelar" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-close"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Nueva comida"</h1>
            </header>
            <div class="describe">
                <label class="describe-label" for="meal-text">{TEXT_DESCRIPTION_LABEL}</label>
                <textarea
                    id="meal-text"
                    class="textarea"
                    rows="4"
                    placeholder=TEXT_DESCRIPTION_PLACEHOLDER
                    aria-describedby="meal-text-help meal-text-error"
                    aria-invalid=move || if error.get().is_some() { "true" } else { "false" }
                    on:input=on_input
                ></textarea>
                {move || error.get().map(|message| view! {
                    <p class="help" id="meal-text-error" role="alert" style="color:var(--danger)">{message}</p>
                })}
                <p class="help" id="meal-text-help">{TEXT_DESCRIPTION_HELP}</p>
            </div>
            <nav class="dock">
                <button type="button" class="btn btn-primary wide" on:click=submit>{TEXT_SUBMIT_LABEL}</button>
            </nav>
        </main>
    }
}

#[component]
fn AnalyzingView(ctx: Ctx) -> impl IntoView {
    let source = ctx.source.get_untracked();
    let source_view = if let Some(description) = source.as_ref().and_then(MealSource::description) {
        view! {
            <div class="quote">
                <div class="label">{TEXT_QUOTE_LABEL}</div>
                <p>{description}</p>
            </div>
        }
        .into_any()
    } else if let Some(src) = source.as_ref().and_then(MealSource::photo_data_url) {
        let src = src.to_string();
        view! { <div class="photo scanning"><img src=src alt="Foto del plato" /></div> }.into_any()
    } else {
        view! { <div class="photo scanning"></div> }.into_any()
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Cancelar" on:click=move |_| cancel_analysis(ctx)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-close"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Nueva comida"</h1>
            </header>
            {source_view}
            <div class="status" role="status" aria-live="polite">
                <h2>"Identificando alimentos…"</h2>
                <p>"Gemini está estimando porciones y calorías."</p>
            </div>
            <div class="skeleton" aria-hidden="true"><i></i><i></i></div>
            <div class="skeleton" aria-hidden="true"><i style="width:70%"></i><i></i></div>
            <div class="skeleton" aria-hidden="true"><i style="width:55%"></i><i></i></div>
        </main>
    }
}

#[component]
fn ErrorView(ctx: Ctx, kind: &'static str) -> impl IntoView {
    let source = ctx.source.get_untracked();
    let is_text = source.as_ref().map(MealSource::is_text).unwrap_or(false);
    let source_view = if let Some(description) = source.as_ref().and_then(MealSource::description) {
        view! {
            <div class="quote">
                <div class="label">{TEXT_QUOTE_LABEL}</div>
                <p>{description}</p>
            </div>
        }
        .into_any()
    } else if let Some(src) = source.as_ref().and_then(MealSource::photo_data_url) {
        let src = src.to_string();
        view! { <div class="photo"><img src=src alt="Foto del plato" /></div> }.into_any()
    } else {
        view! { <div class="photo"></div> }.into_any()
    };
    let err = ctx.error.get_untracked();
    let copy = error_copy(kind, is_text);
    let icon = copy.icon;
    let title = copy.title;
    let body = copy.body;
    let message = err.as_ref().map(|e| e.message.as_str()).unwrap_or("");
    let code = error_code_line(kind, message);
    let show_code = kind != "network" && !code.is_empty();
    let is_api = kind == "api";
    let close_label = if is_api { "Descartar" } else { "Cancelar" };

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label=close_label on:click=move |_| cancel_analysis(ctx)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-close"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Nueva comida"</h1>
            </header>
            {source_view}
            <div class="notice" role="alert">
                <svg aria-hidden="true" focusable="false"><use href=icon></use></svg>
                <div>
                    <h2>{title}</h2>
                    <p>{body}</p>
                    {if show_code { Some(view! { <code>{code}</code> }) } else { None }}
                </div>
            </div>
            <nav class="dock">
                {if is_api {
                    view! {
                        <button type="button" class="btn btn-primary" on:click=move |_| open_settings(ctx)>"Abrir Ajustes"</button>
                        <button type="button" class="btn btn-secondary" on:click=move |_| retry_analysis(ctx)>"Reintentar"</button>
                    }.into_any()
                } else {
                    view! {
                        <button type="button" class="btn btn-primary" on:click=move |_| retry_analysis(ctx)>"Reintentar"</button>
                        <button type="button" class="btn btn-secondary" on:click=move |_| cancel_analysis(ctx)>"Descartar"</button>
                    }.into_any()
                }}
            </nav>
        </main>
    }
}

#[component]
fn ReviewView(ctx: Ctx) -> impl IntoView {
    let source = ctx.source.get_untracked();

    let caption = move || ctx.draft.with(|items| items_caption(items.len()));
    let debit = move || {
        ctx.draft
            .with(|items| items.iter().map(|i| i.nutrients().kcal).sum::<f64>())
    };
    let after = move || ctx.today.with(|t| t.goal_kcal - t.consumed.kcal) - debit();
    let any_changed = move || ctx.draft.with(|items| items.iter().any(|i| i.is_changed()));
    let hint = move || {
        if let Some(message) = ctx.save_error.get() {
            message
        } else {
            review_hint(any_changed()).to_string()
        }
    };

    let items_view = move || {
        ctx.draft.with(|items| {
            items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    let changed = item.is_changed();
                    let nutrients = item.nutrients();
                    let name = item.name.clone();
                    let grams_text = item.grams_text.clone();
                    let on_input = move |ev: web_sys::Event| {
                        let text = event_value(&ev);
                        ctx.draft.update(|items| {
                            if let Some(it) = items.get_mut(index) {
                                it.set_grams_text(text);
                            }
                        });
                    };
                    let on_change = move |ev: web_sys::Event| {
                        let text = event_value(&ev);
                        ctx.draft.update(|items| {
                            if let Some(it) = items.get_mut(index) {
                                it.set_grams_text(text);
                                it.normalize_grams_text();
                            }
                        });
                    };
                    let row_label = review_item_reading(&name, item.grams(), nutrients.kcal, changed);
                    view! {
                        <div class=if changed { "item changed" } else { "item" } role="group" aria-label=row_label>
                            <div>
                                <div class="name">{name.clone()}</div>
                                <div class="macro">{macro_line(&nutrients)}</div>
                                {if changed {
                                    Some(view! { <span class="visually-hidden">"Modificado sin guardar"</span> })
                                } else {
                                    None
                                }}
                            </div>
                            <label class="grams">
                                <span class="visually-hidden">{format!("Gramos de {name}")}</span>
                                <input
                                    inputmode="numeric"
                                    aria-label=format!("Gramos de {name}")
                                    prop:value=grams_text
                                    on:input=on_input
                                    on:change=on_change
                                />
                                <span>"g"</span>
                            </label>
                            <div class="kcal">{fmt_number(nutrients.kcal)}</div>
                        </div>
                    }
                })
                .collect_view()
        })
    };

    let source_view = match source {
        Some(MealSource::Text(description)) => view! {
            <div class="quote">
                <div class="label">{TEXT_QUOTE_LABEL}</div>
                <p>{description}</p>
            </div>
        }
        .into_any(),
        Some(MealSource::Photo(src)) => view! {
            <div class="review-photo">
                <img src=src alt="Foto del plato" />
                <p><strong>{caption}</strong>"Toca los gramos solo si algo no cuadra."</p>
            </div>
        }
        .into_any(),
        None => view! { <div class="review-photo"></div> }.into_any(),
    };

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Descartar comida" on:click=move |_| cancel_analysis(ctx)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-close"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Revisa y guarda"</h1>
            </header>
            {source_view}
            <div class="items-head" aria-hidden="true">
                <span>"Alimento"</span><span>"Porción"</span><span>"kcal"</span>
            </div>
            {items_view}
            <dl class="summary">
                <div><dt>"Resta"</dt><dd class="debit-total" aria-label=move || format!("Resta {}", spoken_kcal(debit()))>{move || fmt_debit(debit())}</dd></div>
                <div>
                    <dt>"Te quedarán"</dt>
                    <dd class="after-total" role="img" aria-label=move || spoken_kcal(after())>
                        <span aria-hidden="true">{move || fmt_number(after())}</span>" "
                        <span aria-hidden="true" style="font:500 var(--t-sm) var(--font-ui);color:var(--text-3)">"kcal"</span>
                    </dd>
                </div>
            </dl>
            <p class="hint" role=move || if ctx.save_error.get().is_some() { "alert" } else { "status" }>{hint}</p>
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.saving.get()
                    disabled=move || ctx.saving.get()
                    on:click=move |_| save_draft(ctx)
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-check"></use></svg>"Guardar comida"
                </button>
            </nav>
        </main>
    }
}

#[component]
fn DetailView(ctx: Ctx) -> AnyView {
    let Some(meal) = ctx.detail.get_untracked() else {
        return view! { <main class="screen"></main> }.into_any();
    };
    let time = bridge::local_hhmm(meal.eaten_at_unix);
    let totals = Nutrients::from(meal.totals);
    let photo_view = match meal.photo.clone() {
        Some(src) => view! { <div class="photo detail-photo"><img src=src alt="Foto de la comida" /></div> }.into_any(),
        None => view! {
            <div class="quote">
                <div class="label">{NO_PHOTO_LABEL}</div>
                <p>{NO_PHOTO_BODY}</p>
            </div>
        }
        .into_any(),
    };
    let item_rows = meal
        .items
        .iter()
        .map(|item| {
            let row_label = review_item_reading(
                &item.name,
                item.grams,
                item.nutrients.kcal,
                false,
            );
            view! {
                <div class="item" role="group" aria-label=row_label>
                    <div><div class="name">{item.name.clone()}</div></div>
                    <div style="text-align:right;color:var(--text-2)">{format!("{} g", fmt_number(item.grams))}</div>
                    <div class="kcal">{fmt_number(item.nutrients.kcal)}</div>
                </div>
            }
        })
        .collect_view();

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=move |_| ctx.screen.set(Screen::Hoy)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">{time}</h1>
            </header>
            {photo_view}
            <section class="detail-head">
                <div class="label" style="color:var(--text-3);font-size:var(--t-sm)">"Restó"</div>
                <div class="figure" role="img" aria-label=format!("Restó {}", spoken_kcal(totals.kcal))>
                    <span aria-hidden="true">{fmt_debit(totals.kcal)}</span>" "
                    <span aria-hidden="true" style="font:500 var(--t-md) var(--font-ui);color:var(--text-3)">"kcal"</span>
                </div>
                <p>{detail_macros(&totals)}</p>
            </section>
            {item_rows}
            <div class="danger-zone">
                <p>{format!("Borrar devuelve {} kcal a tu saldo de hoy.", fmt_number(totals.kcal))}</p>
                <button
                    type="button"
                    class="btn btn-danger"
                    class:loading=move || ctx.saving.get()
                    disabled=move || ctx.saving.get()
                    on:click=move |_| delete_detail_meal(ctx)
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-trash"></use></svg>"Borrar esta comida"
                </button>
            </div>
        </main>
    }
    .into_any()
}

fn plan_card_sub(o: &PlanOverviewDto) -> String {
    match (&o.profile, &o.plan) {
        (Some(p), Some(_)) => plan_goal_summary(&p.goal, p.pace_kg_per_week),
        (Some(_), None) => "Falta una medición para calcular tu meta".into(),
        (None, _) => "Sin plan: meta provisional".into(),
    }
}

#[component]
fn SettingsView(ctx: Ctx) -> impl IntoView {
    let back = move |_| ctx.screen.set(Screen::Hoy);
    let key_input = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.form.update(|f| f.api_key = text);
    };
    let model_input = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.form.update(|f| {
            f.model = text;
            f.model_error = None;
        });
    };
    let toggle_reveal = move |_| {
        ctx.form.update(|f| f.reveal = !f.reveal);
    };
    let model_help = move || {
        ctx.form.with(|f| {
            f.model_error
                .clone()
                .unwrap_or_else(|| "Cámbialo solo si Google retira este modelo.".into())
        })
    };
    let plan_figure = move || {
        let o = ctx.overview.get();
        let kcal = o.plan.as_ref().map(|p| p.target_kcal).unwrap_or(o.fallback_goal_kcal);
        fmt_number(kcal)
    };
    let has_plan = move || ctx.overview.with(|o| o.plan.is_some());
    let current_version = move || {
        let version = ctx.app_version.get();
        if !version.trim().is_empty() {
            version
        } else {
            ctx.update_check
                .with(|c| c.as_ref().map(|i| i.current_version.clone()).unwrap_or_default())
        }
    };

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Ajustes"</h1>
            </header>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                <section class="plan-card" aria-label="Tu plan">
                    <div class="label">"Tu plan"</div>
                    <div class="plan-card-figure" role="img" aria-label=move || format!("Meta diaria: {} al día", spoken_kcal(ctx.overview.with(|o| o.plan.as_ref().map(|p| p.target_kcal).unwrap_or(o.fallback_goal_kcal))))>{plan_figure}<span class="unit" aria-hidden="true">"kcal/día"</span></div>
                    <div class="plan-card-sub">{move || ctx.overview.with(plan_card_sub)}</div>
                    <div class="plan-card-actions">
                        <button type="button" class="btn btn-secondary" on:click=move |_| open_plan(ctx)>
                            {move || if has_plan() { "Editar mi plan" } else { "Crear mi plan" }}
                        </button>
                        <button type="button" class="btn btn-secondary" on:click=move |_| open_progress(ctx)>
                            "Ver progreso"
                        </button>
                    </div>
                </section>
                <div class="field">
                    <label for="key">"Clave de Gemini"</label>
                    <div class="input">
                        <input
                            id="key"
                            type=move || if ctx.form.with(|f| f.reveal) { "text" } else { "password" }
                            aria-describedby="key-help"
                            prop:value=move || ctx.form.with(|f| f.api_key.clone())
                            autocomplete="off"
                            autocapitalize="off"
                            spellcheck="false"
                            on:input=key_input
                        />
                        <button
                            type="button"
                            aria-label=move || if ctx.form.with(|f| f.reveal) { "Ocultar clave" } else { "Mostrar clave" }
                            aria-controls="key"
                            on:click=toggle_reveal
                        >
                            {move || ctx.form.with(|f| if f.reveal { "Ocultar" } else { "Mostrar" })}
                        </button>
                    </div>
                    <p class="help" id="key-help">"Créala en aistudio.google.com. Se guarda solo en este teléfono."</p>
                </div>
                <div class="field" class:invalid=move || ctx.form.with(|f| f.model_error.is_some())>
                    <label for="model">"Modelo"</label>
                    <div class="input">
                        <input
                            id="model"
                            aria-describedby="model-help"
                            aria-invalid=move || if ctx.form.with(|f| f.model_error.is_some()) { "true" } else { "false" }
                            prop:value=move || ctx.form.with(|f| f.model.clone())
                            autocapitalize="off"
                            spellcheck="false"
                            on:input=model_input
                        />
                    </div>
                    <p class="help" id="model-help" role=move || if ctx.form.with(|f| f.model_error.is_some()) { "alert" } else { "" }>{model_help}</p>
                </div>
                <div class="field">
                    <span class="field-label">"Actualizaciones"</span>
                    <div class="update-card">
                        <div class="update-head">
                            <svg aria-hidden="true" focusable="false"><use href="#i-download"></use></svg>
                            <div>
                                <h2>{move || version_label(&current_version())}</h2>
                                <p>"Comprueba si hay una versión nueva publicada."</p>
                            </div>
                        </div>
                        {move || ctx.settings_update_msg.get().map(|msg| view! { <p role="status">{msg}</p> })}
                        {move || ctx.settings_update_error.get().map(|msg| view! { <p class="help" role="alert" style="color:var(--danger)">{msg}</p> })}
                        {move || ctx.update_status.get().map(|msg| view! { <p class="help" role=move || if ctx.update_failed.get() { "alert" } else { "status" }>{msg}</p> })}
                        {move || {
                            let available = ctx
                                .update_check
                                .with(|c| c.as_ref().is_some_and(|i| i.available));
                            if available {
                                view! {
                                    <button
                                        class="btn btn-primary"
                                        type="button"
                                        class:loading=move || ctx.update_busy.get()
                                        disabled=move || ctx.update_busy.get()
                                        on:click=move |_| run_update(ctx)
                                    >
                                        {move || if ctx.update_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                                        {move || update_action_label(ctx.update_busy.get())}
                                    </button>
                                    {move || if ctx.update_failed.get() { Some(view! {
                                        <button class="btn btn-secondary" type="button" on:click=move |_| open_update_browser(ctx)>
                                            {UPDATE_FALLBACK_LABEL}
                                        </button>
                                    }) } else { None }}
                                }
                                .into_any()
                            } else {
                                view! {
                                    <button
                                        class="btn btn-secondary"
                                        type="button"
                                        class:loading=move || ctx.settings_check_busy.get()
                                        disabled=move || ctx.settings_check_busy.get()
                                        on:click=move |_| check_update_for_settings(ctx)
                                    >
                                        {move || if ctx.settings_check_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                                        {move || if ctx.settings_check_busy.get() { "Buscando…" } else { "Buscar actualización" }}
                                    </button>
                                }
                                .into_any()
                            }
                        }}
                    </div>
                    <p class="help">"Si hay una nueva versión, sôma la descarga y abre el instalador de Android."</p>
                </div>
                <button type="button" class="nav-row" on:click=move |_| open_diagnostico(ctx)>
                    <span>
                        <strong>"Diagnóstico"</strong>
                        <small>{move || if ctx.diag_saved.get().enabled { "Encendido" } else { "Apagado" }}</small>
                    </span>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
            </form>
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.saving.get()
                    disabled=move || ctx.saving.get()
                    on:click=move |_| save_settings_form(ctx)
                >
                    "Guardar ajustes"
                </button>
            </nav>
        </main>
    }
}

/// Text input bound to one `BodyForm` field, with its inline error or help copy.
fn body_input(
    ctx: Ctx,
    field: Field,
    id: &'static str,
    label: &'static str,
    help: &'static str,
    inputmode: &'static str,
    suffix: &'static str,
) -> impl IntoView {
    let on_input = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.body.update(|f| f.set_text(field, text));
    };
    let invalid = move || ctx.body.with(|f| field_error(f, field).is_some());
    let help_text = move || {
        ctx.body
            .with(|f| field_error(f, field))
            .unwrap_or_else(|| help.to_string())
    };
    let help_id = format!("{id}-help");
    view! {
        <div class="field" class:invalid=invalid>
            <label for=id>{label}</label>
            <div class="input">
                <input
                    id=id
                    inputmode=inputmode
                    aria-describedby=help_id.clone()
                    aria-invalid=move || if invalid() { "true" } else { "false" }
                    prop:value=move || ctx.body.with(|f| f.text(field))
                    on:input=on_input
                />
                {if suffix.is_empty() {
                    None
                } else {
                    Some(view! { <span class="suffix">{suffix}</span> })
                }}
            </div>
            <p class="help" id=help_id role=move || if invalid() { "alert" } else { "" }>{help_text}</p>
        </div>
    }
}

fn seg_button(
    ctx: Ctx,
    label: &'static str,
    selected: fn(&BodyForm) -> bool,
    pick: fn(&mut BodyForm),
    disabled: fn(&BodyForm) -> bool,
) -> impl IntoView {
    view! {
        <button
            type="button"
            role="radio"
            class:on=move || ctx.body.with(selected)
            aria-checked=move || if ctx.body.with(selected) { "true" } else { "false" }
            disabled=move || ctx.body.with(disabled)
            on:click=move |_| ctx.body.update(|f| {
                pick(f);
                f.error = None;
            })
        >
            {label}
        </button>
    }
}

#[component]
fn PlanView(ctx: Ctx) -> impl IntoView {
    let back = move |_| ctx.screen.set(Screen::Ajustes);
    let headline = move || {
        let f = ctx.body.get();
        goal_headline(&f.goal, f.pace)
    };
    let activity_change = move |ev: web_sys::Event| {
        let value = event_select_value(&ev);
        ctx.body.update(|f| {
            f.activity = value;
            f.error = None;
        });
    };
    let figure = move || {
        ctx.overview
            .with(|o| o.plan.as_ref().map(|p| fmt_number(p.target_kcal)))
            .unwrap_or_else(|| "—".into())
    };
    let breakdown = move || {
        ctx.overview.with(|o| {
            o.plan.as_ref().map(|p| {
                breakdown_rows(
                    &p.goal,
                    p.bmr_kcal,
                    p.activity_factor,
                    p.tdee_kcal,
                    p.applied_daily_adjustment_kcal,
                )
            })
        })
    };
    let indicators = move || {
        ctx.overview.with(|o| {
            o.plan.as_ref().map(|p| {
                indicator_rows(
                    p.bmi,
                    &p.bmi_category,
                    p.waist_to_height_ratio,
                    p.waist_to_height_category.as_deref(),
                    p.body_fat_percent,
                )
            })
        })
    };
    let note = move || {
        ctx.overview.with(|o| {
            o.plan.as_ref().and_then(|p| {
                adjusted_note(p.floor_applied, p.cap_applied, &p.goal, p.safety_floor_kcal)
            })
        })
    };
    let is_maintain = move |f: &BodyForm| f.goal == "maintain";

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver a Ajustes" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Mi plan"</h1>
            </header>
            <section class="balance" aria-label="Meta diaria calculada">
                <div class="label">"Tu meta diaria"</div>
                <div class="figure" role="img" aria-label=move || format!("Tu meta diaria: {}", spoken_kcal(ctx.overview.with(|o| o.plan.as_ref().map(|p| p.target_kcal).unwrap_or(2000.0))))><span aria-hidden="true">{figure}</span><span class="unit" aria-hidden="true">"kcal"</span></div>
                <p class="of">{headline}</p>
            </section>
            {move || breakdown().map(|rows| view! {
                <dl class="summary">
                    {rows.into_iter().map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}
                </dl>
            })}
            {move || indicators().map(|rows| view! {
                <dl class="summary">
                    {rows.into_iter().map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}
                </dl>
            })}
            {move || note().map(|msg| view! { <p class="hint" role="status">{msg}</p> })}
            <p class="hint">"Estimación orientativa con la fórmula Mifflin-St Jeor; no reemplaza una evaluación médica."</p>
            <h2 class="subhead">"Tu perfil y medidas"</h2>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                {move || form_error(&ctx.body.get()).map(|msg| view! { <p class="help" role="alert">{msg}</p> })}
                <div class="field">
                    <span id="sex-label" class="field-label">"Sexo"</span>
                    <div class="seg" role="radiogroup" aria-labelledby="sex-label">
                        {seg_button(ctx, "Hombre", |f| f.sex == "male", |f| f.sex = "male".into(), |_| false)}
                        {seg_button(ctx, "Mujer", |f| f.sex == "female", |f| f.sex = "female".into(), |_| false)}
                    </div>
                </div>
                {body_input(ctx, Field::Birth, "birth", "Fecha de nacimiento", "Formato AAAA-MM-DD.", "text", "")}
                <div class="field-grid">
                    {body_input(ctx, Field::Height, "height", "Estatura", "", "decimal", "cm")}
                    {body_input(ctx, Field::Weight, "weight", "Peso", "", "decimal", "kg")}
                </div>
                <div class="field-grid">
                    {body_input(ctx, Field::Waist, "waist", "Cintura al ombligo", "Mide a la altura del ombligo, sin apretar.", "decimal", "cm")}
                    {body_input(ctx, Field::Neck, "neck", "Cuello", "Opcional; mejora la estimación de grasa.", "decimal", "cm")}
                </div>
                <div class="field-grid">
                    {body_input(ctx, Field::Hip, "hip", "Cadera", "Opcional; solo mejora la estimación en mujeres.", "decimal", "cm")}
                    {body_input(ctx, Field::Target, "target", "Peso objetivo", "Opcional.", "decimal", "kg")}
                </div>
                <div class="field">
                    <label for="activity">"Actividad"</label>
                    <div class="input">
                        <select id="activity" on:change=activity_change>
                            <option value="sedentary" selected=move || ctx.body.with(|f| f.activity == "sedentary")>"Sedentaria — poco o ningún ejercicio"</option>
                            <option value="light" selected=move || ctx.body.with(|f| f.activity == "light")>"Ligera — ejercicio 1–3 días"</option>
                            <option value="moderate" selected=move || ctx.body.with(|f| f.activity == "moderate")>"Moderada — ejercicio 3–5 días"</option>
                            <option value="active" selected=move || ctx.body.with(|f| f.activity == "active")>"Activa — ejercicio 6–7 días"</option>
                            <option value="very_active" selected=move || ctx.body.with(|f| f.activity == "very_active")>"Muy activa — trabajo físico o doble turno"</option>
                        </select>
                    </div>
                </div>
                <div class="field">
                    <span id="goal-label" class="field-label">"Objetivo"</span>
                    <div class="seg" role="radiogroup" aria-labelledby="goal-label">
                        {seg_button(ctx, "Perder grasa", |f| f.goal == "lose", |f| f.goal = "lose".into(), |_| false)}
                        {seg_button(ctx, "Mantener", |f| f.goal == "maintain", |f| f.goal = "maintain".into(), |_| false)}
                        {seg_button(ctx, "Ganar músculo", |f| f.goal == "gain", |f| f.goal = "gain".into(), |_| false)}
                    </div>
                </div>
                <div class="field">
                    <span id="pace-label" class="field-label">"Ritmo (kg por semana)"</span>
                    <div class="seg" role="radiogroup" aria-labelledby="pace-label">
                        {seg_button(ctx, "0,25", |f| f.pace == 0.25, |f| f.pace = 0.25, is_maintain)}
                        {seg_button(ctx, "0,5", |f| f.pace == 0.5, |f| f.pace = 0.5, is_maintain)}
                        {seg_button(ctx, "0,75", |f| f.pace == 0.75, |f| f.pace = 0.75, is_maintain)}
                    </div>
                    <p class="help">{move || if ctx.body.with(|f| f.goal == "maintain") { "Mantener no usa ritmo.".to_string() } else { "Ritmo recomendado: 0,5 kg por semana.".to_string() }}</p>
                </div>
            </form>
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.saving.get()
                    disabled=move || ctx.saving.get()
                    on:click=move |_| save_plan_form(ctx)
                >
                    "Guardar plan"
                </button>
            </nav>
        </main>
    }
}

fn trend_svg(ctx: Ctx) -> AnyView {
    let weights = ctx.overview.with(|o| {
        o.measurements
            .iter()
            .map(|m| (m.date.clone(), m.weight_kg))
            .collect::<Vec<_>>()
    });
    let target = ctx.overview.with(|o| o.profile.as_ref().and_then(|p| p.target_weight_kg));
    let chart = chart_layout(&weights, target);
    if chart.empty {
        return view! {
            <div class="empty">
                <h2>"Sin mediciones todavía"</h2>
                <p>"Guarda tu primera medición abajo para empezar la gráfica."</p>
            </div>
        }
        .into_any();
    }
    let polyline = chart
        .points
        .iter()
        .map(|p| format!("{:.1},{:.1}", p.x, p.y))
        .collect::<Vec<_>>()
        .join(" ");
    let show_line = chart.points.len() > 1;
    let last = chart.points.len().saturating_sub(1);
    let target_line = chart.target_y.map(|ty| {
        let label = chart.target_label.clone().unwrap_or_default();
        view! {
            <line x1="36" y1=format!("{ty:.1}") x2="300" y2=format!("{ty:.1}") stroke="#A3A3A3" stroke-dasharray="4 4"/>
            <text x="36" y=format!("{:.1}", ty - 8.0)>{label}</text>
        }
    });
    view! {
        <div class="trend-head"><span>"Peso"</span><span>{format!("{} – {}", chart.first_date.clone().unwrap_or_default(), chart.last_date.clone().unwrap_or_default())}</span></div>
        <svg viewBox="0 0 320 150" aria-hidden="true" focusable="false">
            {chart.ticks.iter().map(|t| view! {
                <line x1="36" y1=format!("{:.1}", t.y) x2="300" y2=format!("{:.1}", t.y) stroke="#2E2E2E"/>
                <text x="28" y=format!("{:.1}", t.y + 4.0) text-anchor="end">{t.label.clone()}</text>
            }).collect_view()}
            {target_line}
            {if show_line {
                Some(view! { <polyline points=polyline fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/> })
            } else {
                None
            }}
            {chart.points.iter().enumerate().map(|(i, p)| {
                let (r, fill) = if i == last { ("4", "#FFFFFF") } else { ("2.5", "#1A1A1A") };
                view! { <circle cx=format!("{:.1}", p.x) cy=format!("{:.1}", p.y) r=r fill=fill stroke="#FFFFFF" stroke-width="1.5"/> }
            }).collect_view()}
        </svg>
    }
    .into_any()
}

#[component]
fn ProgressView(ctx: Ctx) -> impl IntoView {
    let back = move |_| ctx.screen.set(Screen::Ajustes);
    let current = move || {
        ctx.overview
            .with(|o| o.latest_measurement.as_ref().map(|m| fmt_decimal(m.weight_kg, 1)))
            .unwrap_or_else(|| "—".into())
    };
    let of_line = move || {
        ctx.overview.with(|o| {
            let (Some(latest), Some(profile)) = (&o.latest_measurement, &o.profile) else {
                return "Crea tu plan para ver tu objetivo.".to_string();
            };
            let weeks = o.plan.as_ref().and_then(|p| p.weeks_to_target);
            goal_progress_line(profile.target_weight_kg, latest.weight_kg, &profile.goal, weeks)
        })
    };
    let summary = move || {
        ctx.overview.with(|o| {
            let (change, avg, waist) = match &o.progress {
                Some(p) => (
                    Some(p.weight_change_kg),
                    p.average_weekly_weight_change_kg,
                    Some((p.latest_measurement.waist_cm, p.waist_change_cm)),
                ),
                None => (None, None, None),
            };
            let first_date = o
                .progress
                .as_ref()
                .map(|p| p.first_measurement.date.clone())
                .unwrap_or_default();
            let waist_text = match waist {
                Some((latest_waist, change)) => waist_summary_line(latest_waist, change),
                None => "—".into(),
            };
            (
                progress_weight_label(&first_date),
                change.map(|c| signed_weight(c, 1)).unwrap_or_else(|| "—".into()),
                weekly_average_line(avg),
                waist_text,
            )
        })
    };
    let history = move || {
        ctx.overview.with(|o| {
            let dates: Vec<String> = o.measurements.iter().map(|m| m.date.clone()).collect();
            let today = bridge::today_local_ymd();
            newest_first(&dates)
                .into_iter()
                .enumerate()
                .map(|(desc, idx)| {
                    let m = &o.measurements[idx];
                    let meta = measurement_meta(desc, dates.len(), &m.date, &today);
                    let waist = m
                        .waist_cm
                        .map(|w| format!("Cintura {} cm", fmt_decimal(w, 1)))
                        .unwrap_or_else(|| "Sin cintura".into());
                    (
                        short_date(&m.date),
                        meta,
                        format!("{} kg", fmt_decimal(m.weight_kg, 1)),
                        waist,
                    )
                })
                .collect::<Vec<_>>()
        })
    };
    let trend_dates = move || {
        ctx.overview.with(|o| {
            let first = o.measurements.first().map(|m| short_date(&m.date)).unwrap_or_default();
            let last = o.measurements.last().map(|m| short_date(&m.date)).unwrap_or_default();
            (first, last)
        })
    };
    let aria = move || {
        ctx.overview.with(|o| {
            let weights: Vec<(String, f64)> =
                o.measurements.iter().map(|m| (m.date.clone(), m.weight_kg)).collect();
            let target = o.profile.as_ref().and_then(|p| p.target_weight_kg);
            chart_layout(&weights, target).aria_label
        })
    };
    let on_date = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.body.update(|f| f.set_text(Field::Date, text));
    };

    let current_label = move || {
        ctx.overview
            .with(|o| o.latest_measurement.as_ref().map(|m| spoken_kg(m.weight_kg)))
            .unwrap_or_else(|| "sin mediciones".into())
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver a Ajustes" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Progreso"</h1>
            </header>
            <section class="balance" aria-label="Peso actual">
                <div class="label">"Peso actual"</div>
                <div class="figure" role="img" aria-label=move || format!("Peso actual: {}", current_label())><span aria-hidden="true">{current}</span><span class="unit" aria-hidden="true">"kg"</span></div>
                <p class="of">{of_line}</p>
            </section>
            <dl class="summary">
                <div><dt>{move || summary().0}</dt><dd>{move || summary().1}</dd></div>
                <div><dt>"Promedio semanal"</dt><dd>{move || summary().2}</dd></div>
                <div><dt>"Cintura"</dt><dd>{move || summary().3}</dd></div>
            </dl>
            <div class="trend" role="img" aria-label=aria>
                {trend_svg(ctx)}
                <div class="trend-dates"><span>{move || trend_dates().0}</span><span>{move || trend_dates().1}</span></div>
            </div>
            <div class="ledger-head" aria-hidden="true"><span>"Mediciones"</span><span>"Peso · cintura"</span></div>
            <div class="measures">
                {move || history().into_iter().map(|(date, meta, weight, waist)| {
                    let label = format!("{date}, {meta}: peso {weight}, {waist}");
                    view! {
                        <div class="measure" role="group" aria-label=label>
                            <div><div class="date">{date}</div><div class="meta">{meta}</div></div>
                            <div class="vals"><div class="weight">{weight}</div><div class="waist">{waist}</div></div>
                        </div>
                    }
                }).collect_view()}
            </div>
            <h2 class="subhead">"Nueva medición"</h2>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                {move || form_error(&ctx.body.get()).map(|msg| view! { <p class="help" role="alert">{msg}</p> })}
                <div class="field" class:invalid=move || ctx.body.with(|f| field_error(f, Field::Date).is_some())>
                    <label for="m-date">"Fecha"</label>
                    <div class="input">
                        <input
                            id="m-date"
                            type="date"
                            aria-describedby="m-date-help"
                            aria-invalid=move || if ctx.body.with(|f| field_error(f, Field::Date).is_some()) { "true" } else { "false" }
                            prop:value=move || ctx.body.with(|f| f.date.clone())
                            on:input=on_date
                        />
                    </div>
                    <p class="help" id="m-date-help" role=move || if ctx.body.with(|f| field_error(f, Field::Date).is_some()) { "alert" } else { "" }>{move || ctx.body.with(|f| field_error(f, Field::Date)).unwrap_or_default()}</p>
                </div>
                <div class="field-grid">
                    {body_input(ctx, Field::Weight, "m-weight", "Peso", "", "decimal", "kg")}
                    {body_input(ctx, Field::Waist, "m-waist", "Cintura", "", "decimal", "cm")}
                </div>
                <div class="field-grid">
                    {body_input(ctx, Field::Neck, "m-neck", "Cuello", "", "decimal", "cm")}
                    {body_input(ctx, Field::Hip, "m-hip", "Cadera", "", "decimal", "cm")}
                </div>
            </form>
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.saving.get()
                    disabled=move || ctx.saving.get()
                    on:click=move |_| save_measurement_form(ctx)
                >
                    "Guardar medición"
                </button>
            </nav>
        </main>
    }
}

fn routine_last_kg(ctx: Ctx, day_index: u8, name: &str) -> Option<f64> {
    ctx.routine_log.with(|dto| {
        dto.as_ref().and_then(|dto| {
            let entries: Vec<(u8, &str, Option<f64>)> = dto
                .last_loads
                .iter()
                .map(|entry| {
                    (
                        entry.day_index,
                        entry.normalized_name.as_str(),
                        entry.last.as_ref().map(|last| last.kg),
                    )
                })
                .collect();
            last_load_kg_for(&entries, day_index, name)
        })
    })
}

fn routine_day_view(ctx: Ctx, day_index: u8, day: bridge::RoutineDayDto, logging: bool) -> AnyView {
    let warmup = warmup_line(day.warmup.as_deref()).map(|line| {
        view! { <p class="warmup">{line}</p> }.into_any()
    });
    let exercises = day
        .exercises
        .into_iter()
        .map(|exercise| {
            let notes = exercise.notes.clone().filter(|n| !n.trim().is_empty()).map(|n| {
                view! { <div class="notes">{n}</div> }.into_any()
            });
            let dose_line = exercise_dose_line(exercise.sets, &exercise.reps);
            let name = exercise.name.clone();
            let summary_name = exercise.name.clone();
            let summary_name_label = exercise.name.clone();
            let summary_sets = exercise.sets;
            let summary_reps = exercise.reps.clone();
            let summary_rest = exercise.rest_seconds;
            let log_view = if logging {
                let set_count = exercise_set_count(&dose_line);
                let key = ExerciseLogKey {
                    day_index,
                    normalized_name: normalize_exercise_name_ui(&name),
                };
                let chips = (0..set_count)
                    .map(|index| {
                        let key_done = key.clone();
                        let key_pressed = key.clone();
                        let key_click = key.clone();
                        let key_label = key.clone();
                        let name_click = name.clone();
                        let done = move || {
                            ctx.routine_edits.with(|edits| {
                                edits
                                    .get(&key_done)
                                    .is_some_and(|edit| set_chip_done(edit.sets_mask, index))
                            })
                        };
                        let checked = move || {
                            if ctx.routine_edits.with(|edits| {
                                edits
                                    .get(&key_pressed)
                                    .is_some_and(|edit| set_chip_done(edit.sets_mask, index))
                            }) {
                                "true"
                            } else {
                                "false"
                            }
                        };
                        let label = move || {
                            let done = ctx.routine_edits.with(|edits| {
                                edits
                                    .get(&key_label)
                                    .is_some_and(|edit| set_chip_done(edit.sets_mask, index))
                            });
                            format!(
                                "Serie {} de {}, {}",
                                index + 1,
                                set_count,
                                if done { "hecha" } else { "pendiente" }
                            )
                        };
                        view! {
                            <button
                                type="button"
                                role="checkbox"
                                class:done=done
                                aria-checked=checked
                                aria-label=label
                                on:click=move |_| {
                                    toggle_exercise_set(
                                        ctx,
                                        key_click.clone(),
                                        day_index,
                                        name_click.clone(),
                                        set_count,
                                        index,
                                    );
                                }
                            >
                                {index + 1}
                            </button>
                        }
                    })
                    .collect_view();
                let key_value = key.clone();
                let key_input = key.clone();
                let key_error = key.clone();
                let key_invalid = key.clone();
                let name_input = name.clone();
                let name_last = name.clone();
                let setchips = if set_count > 0 {
                    Some(
                        view! {
                            <div class="setchips" role="group" aria-label="Series hechas">
                                {chips}
                            </div>
                        }
                        .into_any(),
                    )
                } else {
                    None
                };
                Some(view! {
                    <div class="log">
                        {setchips}
                        <label class="load">
                            <span class="visually-hidden">
                                {format!("Peso en kilos de {name_input}")}
                            </span>
                            <input
                                inputmode="decimal"
                                placeholder="0"
                                aria-label=format!("Peso en kilos de {name_input}")
                                aria-invalid=move || {
                                    let has_error = ctx.routine_edits.with(|edits| {
                                        edits
                                            .get(&key_invalid)
                                            .is_some_and(|edit| edit.error.is_some())
                                    });
                                    if has_error { "true" } else { "false" }
                                }
                                prop:value=move || {
                                    ctx.routine_edits.with(|edits| {
                                        edits
                                            .get(&key_value)
                                            .map(|edit| edit.kg_text.clone())
                                            .unwrap_or_default()
                                    })
                                }
                                on:input=move |ev| {
                                    update_exercise_kg(
                                        ctx,
                                        key_input.clone(),
                                        day_index,
                                        name_input.clone(),
                                        set_count,
                                        event_value(&ev),
                                    );
                                }
                            />
                            <span>"kg"</span>
                        </label>
                        <span class="last">
                            {move || {
                                let kg = routine_last_kg(ctx, day_index, &name_last);
                                exercise_last_line(kg)
                            }}
                        </span>
                        {move || {
                            ctx.routine_edits
                                .with(|edits| edits.get(&key_error).and_then(|edit| edit.error.clone()))
                                .map(|message| {
                                    view! {
                                        <span class="last" role="alert" style="color:var(--danger)">
                                            {message}
                                        </span>
                                    }
                                })
                        }}
                    </div>
                }
                .into_any())
            } else {
                None
            };
            let summary_label = move || {
                let last = routine_last_kg(ctx, day_index, &summary_name);
                exercise_reading(
                    &summary_name_label,
                    summary_sets,
                    &summary_reps,
                    summary_rest,
                    last,
                )
            };
            view! {
                <div class="exercise" role="group" aria-label=summary_label>
                    <div class="info">
                        <div class="name">{exercise.name.clone()}</div>
                        {notes}
                    </div>
                    <div class="dose">
                        <div class="sets">{dose_line}</div>
                        <div class="rest">{exercise_rest_line(exercise.rest_seconds)}</div>
                    </div>
                    {log_view}
                </div>
            }
        })
        .collect_view();
    view! {
        <section class="routine-day" role="tabpanel" id="routine-day-panel" aria-labelledby=format!("routine-tab-{day_index}")>
            <div class="day-head">
                <div class="day-label">{day.label}</div>
                <h2>{day.focus}</h2>
                {warmup}
            </div>
            {exercises}
        </section>
    }
    .into_any()
}

fn routine_context_text(ctx: Ctx) -> String {
    ctx.overview.with(|o| {
        let goal = o.profile.as_ref().map(|p| p.goal.as_str());
        let weight = o.latest_measurement.as_ref().map(|m| m.weight_kg);
        let average = o
            .progress
            .as_ref()
            .and_then(|p| p.average_weekly_weight_change_kg);
        routine_context_line(goal, weight, average)
    })
}

fn routine_tabs_view(
    ctx: Ctx,
    days_per_week: u8,
    day_count: usize,
    today: String,
    aria_label: &'static str,
    logging: bool,
) -> AnyView {
    view! {
        <div class="day-tabs" role="tablist" aria-label=aria_label>
            {(0..day_count)
                .map(|index| {
                    let is_today = routine_day_is_today(days_per_week, &today, index);
                    let sublabel = routine_day_sublabel(days_per_week, &today, index);
                    let tab_label = routine_tab_reading(days_per_week, &today, index);
                    view! {
                        <button
                            type="button"
                            role="tab"
                            id=format!("routine-tab-{index}")
                            aria-controls="routine-day-panel"
                            aria-label=tab_label
                            class:on=move || ctx.routine_day_tab.get() == index
                            aria-selected=move || if ctx.routine_day_tab.get() == index { "true" } else { "false" }
                            on:click=move |_| {
                                ctx.routine_day_tab.set(index);
                                if logging {
                                    refresh_routine_log(ctx);
                                }
                            }
                        >
                            <span>{format!("Día {}", index + 1)}</span>
                            <small class:today=is_today>{sublabel}</small>
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
    .into_any()
}

fn routine_selected_day(ctx: Ctx, days: Vec<bridge::RoutineDayDto>, logging: bool) -> AnyView {
    view! {
        {move || {
            let index = ctx.routine_day_tab.get();
            match days.get(index).cloned() {
                Some(day) => {
                    let day_index = u8::try_from(index).unwrap_or(0);
                    routine_day_view(ctx, day_index, day, logging)
                }
                None => view! { <div></div> }.into_any(),
            }
        }}
    }
    .into_any()
}

fn routine_body(ctx: Ctx, record: Option<RoutineRecordDto>) -> AnyView {
    let Some(record) = record else {
        return view! {
            <div class="empty routine-head">
                <div class="label">{move || routine_context_text(ctx)}</div>
                <h2>{ROUTINE_EMPTY_LABEL}</h2>
                <p>{ROUTINE_EMPTY_BODY}</p>
            </div>
        }
        .into_any();
    };
    let routine = &record.routine;
    let today = bridge::today_local_ymd();
    let tabs = routine_tabs_view(
        ctx,
        record.preferences.days_per_week,
        routine.days.len(),
        today,
        "Días de la rutina",
        true,
    );
    let day = routine_selected_day(ctx, routine.days.clone(), true);
    let mut content: Vec<AnyView> = Vec::new();
    let stats = move || {
        let stats = ctx.overview.with(|overview| {
            let goal = overview.profile.as_ref().map(|profile| profile.goal.as_str());
            let weight = overview
                .latest_measurement
                .as_ref()
                .map(|measurement| measurement.weight_kg);
            let average = overview
                .progress
                .as_ref()
                .and_then(|progress| progress.average_weekly_weight_change_kg);
            routine_stats(goal, weight, average)
        });
        view! {
            <a
                class="routine-stats"
                href="#plan"
                on:click=move |ev| {
                    ev.prevent_default();
                    open_plan(ctx);
                }
            >
                <div><span>"Objetivo"</span><b>{stats.goal}</b></div>
                <div><span>"Peso"</span><b>{stats.weight}</b></div>
                <div><span>"Ritmo"</span><b>{stats.pace}</b></div>
                <span class="visually-hidden">"Editar mi plan"</span>
            </a>
        }
    };
    content.push(
        view! {
            <section class="routine-head" aria-label="Tu rutina">
                <h1 tabindex="-1">{routine.name.clone()}</h1>
                <p class="routine-summary">{routine.summary.clone()}</p>
                {stats}
                <div class="routine-meta">
                    {routine_meta_line(
                        record.preferences.session_minutes,
                        &record.preferences.equipment,
                        &record.generated_at,
                    )}
                </div>
            </section>
        }
        .into_any(),
    );
    if let Some(message) = ctx.routine_log_load_error.get() {
        content.push(
            view! {
                <p class="help" role="alert" style="color:var(--danger)">{message}</p>
            }
            .into_any(),
        );
    }
    content.push(tabs);
    content.push(day);
    content.push(
        view! {
            <section class="routine-block">
                <div class="label">"Progresión"</div>
                <p>{routine.progression.clone()}</p>
            </section>
        }
        .into_any(),
    );
    if let Some(notes) = routine.notes.clone().filter(|n| !n.trim().is_empty()) {
        content.push(
            view! {
                <section class="routine-block">
                    <div class="label">"Notas"</div>
                    <p>{notes}</p>
                </section>
            }
            .into_any(),
        );
    }
    content.into_iter().collect_view().into_any()
}

fn routine_draft_screen(ctx: Ctx, draft: RoutineDraft) -> AnyView {
    let record = draft.record;
    let routine = record.routine;
    let today = bridge::today_local_ymd();
    let actual_prefs = draft
        .base
        .as_ref()
        .map(|base| &base.preferences)
        .unwrap_or(&record.preferences);
    let actual_line =
        routine_days_minutes_line(actual_prefs.days_per_week, actual_prefs.session_minutes);
    let new_line = routine_days_minutes_line(
        record.preferences.days_per_week,
        record.preferences.session_minutes,
    );
    let draft_meta = routine_draft_meta_line(
        record.preferences.days_per_week,
        record.preferences.session_minutes,
        &record.preferences.equipment,
    );
    let tabs = routine_tabs_view(
        ctx,
        record.preferences.days_per_week,
        routine.days.len(),
        today,
        "Días de la rutina nueva",
        false,
    );
    let day = routine_selected_day(ctx, routine.days.clone(), false);
    let draft_error = move || {
        ctx.routine_error.get().map(|err| {
            let message = routine_error_message(&err.kind, &err.message);
            view! {
                <div class="notice" role="alert">
                    <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                    <div>
                        <h2>{ROUTINE_FAILED_TITLE}</h2>
                        <p>{message}</p>
                    </div>
                </div>
            }
        })
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button
                    type="button"
                    class="icon-btn"
                    aria-label="Volver a la rutina actual"
                    on:click=move |_| discard_routine_draft(ctx)
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <div class="title">{ROUTINE_DRAFT_TITLE}</div>
            </header>
            <section class="routine-head" aria-label="Rutina nueva">
                <div class="label">{ROUTINE_DRAFT_LABEL}</div>
                <h1 tabindex="-1">{routine.name.clone()}</h1>
                <p class="routine-summary">{routine.summary.clone()}</p>
                <div class="routine-meta">{draft_meta}</div>
            </section>
            <dl class="summary diff">
                <div><dt>"Actual"</dt><dd>{actual_line}</dd></div>
                <div><dt>"Nueva"</dt><dd>{new_line}</dd></div>
            </dl>
            {tabs}
            {day}
            {draft_error}
            <nav class="dock">
                <button
                    class="btn btn-secondary"
                    type="button"
                    disabled=move || ctx.routine_saving.get()
                    on:click=move |_| discard_routine_draft(ctx)
                >
                    {ROUTINE_KEEP_CURRENT_LABEL}
                </button>
                <button
                    class="btn btn-primary"
                    type="button"
                    class:loading=move || ctx.routine_saving.get()
                    disabled=move || ctx.routine_saving.get() || ctx.routine_busy.get()
                    aria-busy=move || if ctx.routine_saving.get() { "true" } else { "false" }
                    on:click=move |_| apply_routine_draft(ctx)
                >
                    {move || if ctx.routine_saving.get() {
                        Some(view! { <span class="spinner" aria-hidden="true"></span> })
                    } else {
                        None
                    }}
                    {ROUTINE_USE_THIS_LABEL}
                </button>
            </nav>
        </main>
    }
    .into_any()
}

fn routine_screen(ctx: Ctx) -> AnyView {
    let back = move |_| ctx.screen.set(Screen::Hoy);
    let load_error = ctx.routine_load_error.get();

    if let Some(message) = load_error {
        return view! {
            <main class="screen">
                <header class="topbar sub">
                    <button type="button" class="icon-btn" aria-label="Volver a Hoy" on:click=back>
                        <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                    </button>
                    <h1 class="title" tabindex="-1">{ROUTINE_TITLE}</h1>
                </header>
                <div class="notice" role="alert">
                    <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                    <div>
                        <h2>"No pude cargar tu rutina"</h2>
                        <p>{message}</p>
                    </div>
                </div>
                <nav class="dock">
                    <button type="button" class="btn btn-primary" on:click=move |_| open_routine(ctx)>
                        {ROUTINE_RETRY_LABEL}
                    </button>
                </nav>
            </main>
        }
        .into_any();
    }

    let Some(state) = ctx.routine_state.get() else {
        return view! {
            <main class="screen">
                <header class="topbar sub">
                    <button type="button" class="icon-btn" aria-label="Volver a Hoy" on:click=back>
                        <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                    </button>
                    <h1 class="title" tabindex="-1">{ROUTINE_TITLE}</h1>
                </header>
                <div class="status" role="status">
                    <h2>"Cargando tu rutina…"</h2>
                </div>
            </main>
        }
        .into_any();
    };

    if let Some(draft) = ctx.routine_draft.get() {
        return routine_draft_screen(ctx, draft);
    }

    let guard = routine_guard(state.has_api_key, state.can_generate);
    if guard != RoutineGuard::Ready {
        let (icon, title, body, action_label) = match guard {
            RoutineGuard::MissingKey => (
                "#i-key",
                ROUTINE_MISSING_KEY_TITLE,
                ROUTINE_MISSING_KEY_BODY,
                ROUTINE_GO_TO_SETTINGS_LABEL,
            ),
            _ => (
                "#i-target",
                ROUTINE_MISSING_PLAN_TITLE,
                ROUTINE_MISSING_PLAN_BODY,
                ROUTINE_GO_TO_PLAN_LABEL,
            ),
        };
        return view! {
            <main class="screen">
                <header class="topbar sub">
                    <button type="button" class="icon-btn" aria-label="Volver a Hoy" on:click=back>
                        <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                    </button>
                    <h1 class="title" tabindex="-1">{ROUTINE_TITLE}</h1>
                </header>
                <div class="notice" role="status">
                    <svg aria-hidden="true" focusable="false"><use href=icon></use></svg>
                    <div>
                        <h2>{title}</h2>
                        <p>{body}</p>
                    </div>
                </div>
                <nav class="dock">
                    <button type="button" class="btn btn-primary" on:click=move |_| match guard {
                        RoutineGuard::MissingKey => open_settings(ctx),
                        _ => open_plan(ctx),
                    }>
                        {action_label}
                    </button>
                </nav>
            </main>
        }
        .into_any();
    }

    let equipment_change = move |ev: web_sys::Event| {
        let value = event_select_value(&ev);
        ctx.routine_form.update(|f| {
            f.equipment = value;
            f.error = None;
        });
    };
    let limits_input = move |ev: web_sys::Event| {
        let value = event_textarea_value(&ev);
        ctx.routine_form.update(|f| {
            f.limitations = value;
            f.error = None;
        });
    };
    let routine_error_view = move || {
        ctx.routine_error.get().map(|err| {
            let message = routine_error_message(&err.kind, &err.message);
            let kind = err.kind.clone();
            view! {
                <div class="notice" role="alert">
                    <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                    <div>
                        <h2>{ROUTINE_FAILED_TITLE}</h2>
                        <p>{message}</p>
                        {if kind == "missingKey" {
                            view! {
                                <button class="btn btn-secondary" type="button" on:click=move |_| open_settings(ctx)>
                                    {ROUTINE_GO_TO_SETTINGS_LABEL}
                                </button>
                            }.into_any()
                        } else if kind == "missingPlan" {
                            view! {
                                <button class="btn btn-secondary" type="button" on:click=move |_| open_plan(ctx)>
                                    {ROUTINE_GO_TO_PLAN_LABEL}
                                </button>
                            }.into_any()
                        } else {
                            view! {
                                <button
                                    class="btn btn-secondary"
                                    type="button"
                                    disabled=move || ctx.routine_busy.get()
                                    on:click=move |_| generate_routine(ctx)
                                >
                                    {ROUTINE_RETRY_LABEL}
                                </button>
                            }.into_any()
                        }}
                    </div>
                </div>
            }
        })
    };
    let pending_view = move || -> Option<AnyView> {
        let record = ctx
            .routine_state
            .with(|s| s.as_ref().and_then(|st| st.record.clone()))?;
        let generated = RoutinePrefs {
            days_per_week: record.preferences.days_per_week,
            level: record.preferences.level.clone(),
            session_minutes: record.preferences.session_minutes,
            equipment: record.preferences.equipment.clone(),
            limitations: record.preferences.limitations.clone(),
        };
        let current = ctx.routine_form.get().to_prefs();
        routine_prefs_changed(&generated, &current).then(|| {
            view! { <p class="pending" role="status">{ROUTINE_PENDING_COPY}</p> }.into_any()
        })
    };
    let has_record = ctx
        .routine_state
        .with(|s| s.as_ref().and_then(|st| st.record.as_ref()).is_some());
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver a Hoy" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                {if has_record {
                    view! { <div class="title">{ROUTINE_TITLE}</div> }.into_any()
                } else {
                    view! { <h1 class="title" tabindex="-1">{ROUTINE_TITLE}</h1> }.into_any()
                }}
            </header>
            {move || ctx.routine_state.with(|s| s.as_ref().and_then(|st| st.corrupt_message.clone())).map(|message| view! {
                <div class="notice" role="alert">
                    <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                    <div>
                        <h2>{ROUTINE_CORRUPT_TITLE}</h2>
                        <p>{message}</p>
                    </div>
                </div>
            })}
            {move || routine_body(ctx, ctx.routine_state.with(|s| s.as_ref().and_then(|st| st.record.clone())))}
            <h2 class="subhead">"Preferencias"</h2>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                {move || ctx.routine_form.with(|f| f.error.clone()).map(|message| view! {
                    <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                })}
                <div class="field">
                    <span id="r-days-label" class="field-label">"Días por semana"</span>
                    <div class="seg" role="radiogroup" aria-labelledby="r-days-label">
                        {(2..=6u8)
                            .map(|days| view! {
                                <button
                                    type="button"
                                    role="radio"
                                    class:on=move || ctx.routine_form.with(|f| f.days_per_week == days)
                                    aria-checked=move || if ctx.routine_form.with(|f| f.days_per_week == days) { "true" } else { "false" }
                                    on:click=move |_| ctx.routine_form.update(|f| {
                                        f.days_per_week = days;
                                        f.error = None;
                                    })
                                >
                                    {days.to_string()}
                                </button>
                            })
                            .collect_view()}
                    </div>
                </div>
                <div class="field">
                    <span id="r-level-label" class="field-label">"Nivel"</span>
                    <div class="seg" role="radiogroup" aria-labelledby="r-level-label">
                        {["beginner", "intermediate", "advanced"]
                            .into_iter()
                            .map(|value| {
                                let label = level_label(value);
                                view! {
                                <button
                                    type="button"
                                    role="radio"
                                    class:on=move || ctx.routine_form.with(|f| f.level == value)
                                    aria-checked=move || if ctx.routine_form.with(|f| f.level == value) { "true" } else { "false" }
                                    on:click=move |_| ctx.routine_form.update(|f| {
                                        f.level = value.to_string();
                                        f.error = None;
                                    })
                                >
                                    {label}
                                </button>
                            }
                            })
                            .collect_view()}
                    </div>
                </div>
                <div class="field">
                    <span id="r-duration-label" class="field-label">"Duración por sesión"</span>
                    <div class="seg" role="radiogroup" aria-labelledby="r-duration-label">
                        {[30u16, 45, 60, 75]
                            .into_iter()
                            .map(|minutes| view! {
                                <button
                                    type="button"
                                    role="radio"
                                    class:on=move || ctx.routine_form.with(|f| f.session_minutes == minutes)
                                    aria-checked=move || if ctx.routine_form.with(|f| f.session_minutes == minutes) { "true" } else { "false" }
                                    on:click=move |_| ctx.routine_form.update(|f| {
                                        f.session_minutes = minutes;
                                        f.error = None;
                                    })
                                >
                                    {format!("{minutes} min")}
                                </button>
                            })
                            .collect_view()}
                    </div>
                </div>
                <div class="field">
                    <label for="r-equipment">"Equipo"</label>
                    <div class="input">
                        <select id="r-equipment" on:change=equipment_change>
                            {["full_gym", "dumbbells", "home", "bodyweight"].into_iter().map(|value| view! {
                                <option value=value selected=move || ctx.routine_form.with(|f| f.equipment == value)>
                                    {equipment_label(value)}
                                </option>
                            }).collect_view()}
                        </select>
                        <svg class="chev" aria-hidden="true" focusable="false"><use href="#i-chevron"></use></svg>
                    </div>
                </div>
                <div class="field">
                    <label for="r-limits">"Limitaciones o lesiones"</label>
                    <textarea
                        id="r-limits"
                        class="textarea"
                        rows="3"
                        aria-describedby="r-limits-help"
                        placeholder="Opcional: molestias o lesiones que deba respetar."
                        prop:value=move || ctx.routine_form.with(|f| f.limitations.clone())
                        on:input=limits_input
                    ></textarea>
                    <p class="help" id="r-limits-help">"La rutina se adapta a lo que escribas aquí."</p>
                </div>
            </form>
            {routine_error_view}
            {pending_view}
            <nav class="dock">
                <button
                    class="btn btn-primary"
                    type="button"
                    class:loading=move || ctx.routine_busy.get() || ctx.routine_saving.get()
                    disabled=move || ctx.routine_busy.get() || ctx.routine_saving.get()
                    aria-busy=move || if ctx.routine_busy.get() || ctx.routine_saving.get() { "true" } else { "false" }
                    on:click=move |_| generate_routine(ctx)
                >
                    {move || if ctx.routine_busy.get() || ctx.routine_saving.get() {
                        Some(view! { <span class="spinner" aria-hidden="true"></span> })
                    } else {
                        None
                    }}
                    {move || {
                        let busy = ctx.routine_busy.get() || ctx.routine_saving.get();
                        let has_record = ctx.routine_state.with(|s| {
                            s.as_ref().and_then(|st| st.record.as_ref()).is_some()
                        });
                        routine_dock_label(has_record, busy)
                    }}
                </button>
            </nav>
        </main>
    }
    .into_any()
}

#[component]
fn RoutineView(ctx: Ctx) -> AnyView {
    view! { {move || routine_screen(ctx)} }.into_any()
}


// ---------- barcode flow ----------

fn next_bc_seq(ctx: Ctx) -> u64 {
    let seq = ctx.bc_seq.get_untracked() + 1;
    ctx.bc_seq.set(seq);
    seq
}

// ---------- live barcode scanner (S11) ----------

struct ScanSession {
    stream: web_sys::MediaStream,
    track: web_sys::MediaStreamTrack,
    torch: bool,
}

thread_local! {
    static SCAN_SESSION: RefCell<Option<ScanSession>> = const { RefCell::new(None) };
    static SCAN_VIDEO: RefCell<Option<web_sys::HtmlVideoElement>> = const { RefCell::new(None) };
}

fn next_scan_seq(ctx: Ctx) -> u64 {
    let seq = ctx.bc_scan_seq.get_untracked() + 1;
    ctx.bc_scan_seq.set(seq);
    seq
}

fn stop_stream(stream: &web_sys::MediaStream) {
    let tracks = stream.get_tracks();
    for i in 0..tracks.length() {
        if let Ok(track) = tracks.get(i).dyn_into::<web_sys::MediaStreamTrack>() {
            track.stop();
        }
    }
}

fn stop_stream_value(stream_val: &JsValue) {
    if let Ok(stream) = stream_val.clone().dyn_into::<web_sys::MediaStream>() {
        stop_stream(&stream);
    }
}

fn release_scan_session() {
    SCAN_SESSION.with(|cell| {
        if let Some(session) = cell.borrow_mut().take() {
            stop_stream(&session.stream);
            session.track.stop();
        }
    });
    SCAN_VIDEO.with(|cell| {
        if let Some(video) = cell.borrow().as_ref() {
            video.set_src_object(None);
            let _ = video.pause();
        }
    });
}

fn stop_live_scan(ctx: Ctx) {
    let next = scanner_step(ctx.bc_live.get_untracked(), ScannerEvent::Stop)
        .unwrap_or(ScannerState::Idle);
    next_scan_seq(ctx);
    release_scan_session();
    ctx.bc_torch.set(false);
    ctx.bc_torch_available.set(false);
    ctx.bc_live.set(next);
}

fn start_live_scan(ctx: Ctx) {
    let Some(next) = scanner_step(ctx.bc_live.get_untracked(), ScannerEvent::Start) else {
        return;
    };
    // Nunca debe quedar un stream anterior vivo si se reintenta.
    release_scan_session();
    ctx.bc_live.set(next);
    ctx.bc_torch.set(false);
    ctx.bc_torch_available.set(false);
    let generation = next_scan_seq(ctx);
    spawn_local(async move {
        run_live_camera(ctx, generation).await;
    });
}

fn fail_live_scan(ctx: Ctx, generation: u64, reason: ScannerFailReason) {
    if ctx.bc_scan_seq.get_untracked() != generation {
        return;
    }
    let Some(next) = scanner_step(
        ctx.bc_live.get_untracked(),
        ScannerEvent::StreamFailed(reason),
    ) else {
        return;
    };
    next_scan_seq(ctx);
    release_scan_session();
    ctx.bc_torch.set(false);
    ctx.bc_torch_available.set(false);
    ctx.bc_live.set(next);
}

fn scan_constraints() -> JsValue {
    let video = js_sys::Object::new();
    let facing_ideal = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &facing_ideal,
        &JsValue::from_str("ideal"),
        &JsValue::from_str("environment"),
    );
    let _ = js_sys::Reflect::set(&video, &JsValue::from_str("facingMode"), &facing_ideal);
    let width = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&width, &JsValue::from_str("ideal"), &JsValue::from_f64(1280.0));
    let _ = js_sys::Reflect::set(&video, &JsValue::from_str("width"), &width);
    let height = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&height, &JsValue::from_str("ideal"), &JsValue::from_f64(720.0));
    let _ = js_sys::Reflect::set(&video, &JsValue::from_str("height"), &height);
    let constraints = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&constraints, &JsValue::from_str("video"), &video);
    let _ = js_sys::Reflect::set(&constraints, &JsValue::from_str("audio"), &JsValue::FALSE);
    constraints.into()
}

fn classify_js_scan_error(err: &JsValue) -> ScannerFailReason {
    let name = js_sys::Reflect::get(err, &JsValue::from_str("name"))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    let message = js_sys::Reflect::get(err, &JsValue::from_str("message"))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    classify_scan_error(&name, &message)
}

async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let cb: js_sys::Function = Closure::once_into_js(move || {
            let _ = resolve.call0(&JsValue::UNDEFINED);
        })
        .unchecked_into();
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&cb, ms);
        }
    });
    let _ = JsFuture::from(promise).await;
}

fn attach_scan_video() {
    let stream = SCAN_SESSION.with(|cell| cell.borrow().as_ref().map(|s| s.stream.clone()));
    let Some(stream) = stream else {
        return;
    };
    SCAN_VIDEO.with(|cell| {
        if let Some(video) = cell.borrow().as_ref() {
            video.set_src_object(Some(&stream));
            let _ = video.play();
        }
    });
}

async fn barcode_detector_formats() -> Option<Vec<String>> {
    let global = js_sys::global();
    let ctor = js_sys::Reflect::get(&global, &JsValue::from_str("BarcodeDetector")).ok()?;
    if !ctor.is_function() {
        return None;
    }
    let func = js_sys::Reflect::get(&ctor, &JsValue::from_str("getSupportedFormats"))
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    let promise = func
        .call0(&ctor)
        .ok()?
        .dyn_into::<js_sys::Promise>()
        .ok()?;
    let result = JsFuture::from(promise).await.ok()?;
    let arr: js_sys::Array = result.dyn_into().ok()?;
    let mut formats = Vec::new();
    for i in 0..arr.length() {
        if let Some(format) = arr.get(i).as_string() {
            formats.push(format);
        }
    }
    Some(formats)
}

async fn detect_method() -> DetectMethod {
    match barcode_detector_formats().await {
        Some(formats) => choose_detect_method(true, &formats),
        None => choose_detect_method(false, &[]),
    }
}

fn barcode_detector_instance() -> Option<JsValue> {
    let global = js_sys::global();
    let ctor = js_sys::Reflect::get(&global, &JsValue::from_str("BarcodeDetector")).ok()?;
    let ctor = ctor.dyn_into::<js_sys::Function>().ok()?;
    let opts = js_sys::Object::new();
    let formats = js_sys::Array::new();
    for format in SCANNER_BARCODE_FORMATS {
        formats.push(&JsValue::from_str(format));
    }
    js_sys::Reflect::set(&opts, &JsValue::from_str("formats"), &formats).ok()?;
    let args = js_sys::Array::of1(&JsValue::from(opts));
    js_sys::Reflect::construct(&ctor, &args).ok()
}

async fn run_live_camera(ctx: Ctx, generation: u64) {
    let Some(window) = web_sys::window() else {
        fail_live_scan(ctx, generation, ScannerFailReason::Unsupported);
        return;
    };
    let nav = window.navigator();
    let media_devices = match js_sys::Reflect::get(&nav, &JsValue::from_str("mediaDevices")) {
        Ok(v) if !v.is_undefined() && !v.is_null() => v,
        _ => {
            fail_live_scan(ctx, generation, ScannerFailReason::Unsupported);
            return;
        }
    };
    let get_user_media = match js_sys::Reflect::get(&media_devices, &JsValue::from_str("getUserMedia"))
        .ok()
        .and_then(|v| v.dyn_into::<js_sys::Function>().ok())
    {
        Some(f) => f,
        None => {
            fail_live_scan(ctx, generation, ScannerFailReason::Unsupported);
            return;
        }
    };
    let promise_val = match get_user_media.call1(&media_devices, &scan_constraints()) {
        Ok(v) => v,
        Err(err) => {
            fail_live_scan(ctx, generation, classify_js_scan_error(&err));
            return;
        }
    };
    let promise: js_sys::Promise = match promise_val.dyn_into() {
        Ok(p) => p,
        Err(_) => {
            fail_live_scan(ctx, generation, ScannerFailReason::Unknown);
            return;
        }
    };
    spawn_local(async move {
        sleep_ms(SCANNER_TIMEOUT_MS as i32).await;
        if ctx.bc_scan_seq.get_untracked() == generation
            && ctx.bc_live.get_untracked() == ScannerState::Requesting
        {
            fail_live_scan(ctx, generation, ScannerFailReason::Timeout);
        }
    });
    let stream_val = match JsFuture::from(promise).await {
        Ok(v) => v,
        Err(err) => {
            if ctx.bc_scan_seq.get_untracked() == generation
                && ctx.bc_live.get_untracked() == ScannerState::Requesting
            {
                fail_live_scan(ctx, generation, classify_js_scan_error(&err));
            }
            return;
        }
    };
    if ctx.bc_scan_seq.get_untracked() != generation
        || ctx.bc_live.get_untracked() != ScannerState::Requesting
    {
        stop_stream_value(&stream_val);
        return;
    }
    let stream: web_sys::MediaStream = match stream_val.clone().dyn_into() {
        Ok(s) => s,
        Err(_) => {
            fail_live_scan(ctx, generation, ScannerFailReason::Unknown);
            return;
        }
    };
    let tracks = stream.get_tracks();
    let mut video_track = None;
    for i in 0..tracks.length() {
        if let Ok(track) = tracks.get(i).dyn_into::<web_sys::MediaStreamTrack>()
            && track.kind() == "video"
        {
            video_track = Some(track);
            break;
        }
    }
    let Some(track) = video_track else {
        stop_stream(&stream);
        fail_live_scan(ctx, generation, ScannerFailReason::NoCamera);
        return;
    };
    let torch = track_torch_capable(&track);
    SCAN_SESSION.with(|cell| {
        if let Some(old) = cell.borrow_mut().replace(ScanSession {
            stream: stream.clone(),
            track: track.clone(),
            torch,
        }) {
            stop_stream(&old.stream);
        }
    });
    attach_scan_video();
    let Some(next) = scanner_step(ctx.bc_live.get_untracked(), ScannerEvent::StreamReady) else {
        return;
    };
    ctx.bc_live.set(next);
    ctx.bc_torch_available.set(torch);
    ctx.bc_torch.set(false);
    let Some(video) = SCAN_VIDEO.with(|cell| cell.borrow().clone()) else {
        fail_live_scan(ctx, generation, ScannerFailReason::Unknown);
        return;
    };
    let method = detect_method().await;
    if ctx.bc_scan_seq.get_untracked() != generation
        || ctx.bc_live.get_untracked() != ScannerState::Live
    {
        return;
    }
    let last = Rc::new(RefCell::new(None::<String>));
    match method {
        DetectMethod::BarcodeDetector => run_native_detection(ctx, generation, video, last).await,
        DetectMethod::FrameUpload => run_frame_detection(ctx, generation, video, last).await,
    }
}

fn track_torch_capable(track: &web_sys::MediaStreamTrack) -> bool {
    let track_val = JsValue::from(track.clone());
    let Ok(get_caps) = js_sys::Reflect::get(&track_val, &JsValue::from_str("getCapabilities"))
    else {
        return false;
    };
    let Ok(get_caps) = get_caps.dyn_into::<js_sys::Function>() else {
        return false;
    };
    let Ok(caps) = get_caps.call0(&track_val) else {
        return false;
    };
    if caps.is_undefined() || caps.is_null() {
        return false;
    }
    js_sys::Reflect::get(&caps, &JsValue::from_str("torch"))
        .map(|v| v.is_truthy())
        .unwrap_or(false)
}

fn apply_torch(track: &web_sys::MediaStreamTrack, on: bool) -> bool {
    let track_val = JsValue::from(track.clone());
    let advanced_item = js_sys::Object::new();
    if js_sys::Reflect::set(
        &advanced_item,
        &JsValue::from_str("torch"),
        &JsValue::from_bool(on),
    )
    .is_err()
    {
        return false;
    }
    let advanced = js_sys::Array::of1(&JsValue::from(advanced_item));
    let constraints = js_sys::Object::new();
    if js_sys::Reflect::set(&constraints, &JsValue::from_str("advanced"), &advanced).is_err() {
        return false;
    }
    let Ok(apply) = js_sys::Reflect::get(&track_val, &JsValue::from_str("applyConstraints")) else {
        return false;
    };
    let Ok(apply) = apply.dyn_into::<js_sys::Function>() else {
        return false;
    };
    apply.call1(&track_val, &JsValue::from(constraints)).is_ok()
}

fn toggle_torch(ctx: Ctx) {
    if ctx.bc_live.get_untracked() != ScannerState::Live
        || !ctx.bc_torch_available.get_untracked()
    {
        return;
    }
    let next = !ctx.bc_torch.get_untracked();
    let ok = SCAN_SESSION.with(|cell| {
        let borrow = cell.borrow();
        let Some(session) = borrow.as_ref() else {
            return false;
        };
        if !session.torch {
            return false;
        }
        apply_torch(&session.track, next)
    });
    if ok {
        ctx.bc_torch.set(next);
    }
}

fn vibrate_short() {
    if let Some(window) = web_sys::window() {
        let _ = window.navigator().vibrate_with_duration(60);
    }
}

fn create_scan_canvas() -> Option<web_sys::HtmlCanvasElement> {
    web_sys::window()?
        .document()?
        .create_element("canvas")
        .ok()?
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .ok()
}

fn capture_video_frame(
    canvas: &web_sys::HtmlCanvasElement,
    video: &web_sys::HtmlVideoElement,
) -> Option<String> {
    let (width, height) = logic::scaled_dimensions(
        video.video_width(),
        video.video_height(),
        SCANNER_FRAME_SIDE,
    );
    if width == 0 || height == 0 {
        return None;
    }
    canvas.set_width(width);
    canvas.set_height(height);
    let context = canvas
        .get_context("2d")
        .ok()??
        .dyn_into::<web_sys::CanvasRenderingContext2d>()
        .ok()?;
    context
        .draw_image_with_html_video_element_and_dw_and_dh(
            video,
            0.0,
            0.0,
            f64::from(width),
            f64::from(height),
        )
        .ok()?;
    let out = canvas
        .to_data_url_with_type_and_encoder_options(
            "image/jpeg",
            &JsValue::from_f64(SCANNER_FRAME_JPEG_QUALITY),
        )
        .ok()?;
    if out.starts_with("data:image/jpeg;base64,")
        && out.len() > "data:image/jpeg;base64,".len()
    {
        Some(out)
    } else {
        None
    }
}

async fn native_detect_once(
    detector: &JsValue,
    video: &web_sys::HtmlVideoElement,
) -> Vec<String> {
    let mut codes = Vec::new();
    let Ok(detect_fn) = js_sys::Reflect::get(detector, &JsValue::from_str("detect"))
        .and_then(|v| {
            v.dyn_into::<js_sys::Function>()
                .map_err(|_| JsValue::UNDEFINED)
        })
    else {
        return codes;
    };
    let Ok(promise_val) = detect_fn.call1(detector, &JsValue::from(video.clone())) else {
        return codes;
    };
    let Ok(promise) = promise_val.dyn_into::<js_sys::Promise>() else {
        return codes;
    };
    let Ok(result) = JsFuture::from(promise).await else {
        return codes;
    };
    let Ok(arr) = result.dyn_into::<js_sys::Array>() else {
        return codes;
    };
    for i in 0..arr.length() {
        let item = arr.get(i);
        if let Ok(raw) = js_sys::Reflect::get(&item, &JsValue::from_str("rawValue"))
            && let Some(raw) = raw.as_string()
        {
            codes.push(raw);
        }
    }
    codes
}

fn handle_detected_raw(
    ctx: Ctx,
    generation: u64,
    last: &Rc<RefCell<Option<String>>>,
    raw: &str,
) -> bool {
    if ctx.bc_scan_seq.get_untracked() != generation
        || ctx.bc_live.get_untracked() != ScannerState::Live
    {
        return true;
    }
    let previous = last.borrow().clone();
    match accept_scanned_code(previous.as_deref(), raw) {
        ScanCodeOutcome::Accept(code) => {
            *last.borrow_mut() = Some(code.clone());
            if let Some(next) = scanner_step(ScannerState::Live, ScannerEvent::Detected) {
                ctx.bc_live.set(next);
            }
            next_scan_seq(ctx);
            release_scan_session();
            ctx.bc_torch.set(false);
            ctx.bc_torch_available.set(false);
            vibrate_short();
            announce(ctx, SCANNER_CODE_DETECTED_ANNOUNCEMENT);
            start_lookup(ctx, code);
            true
        }
        _ => false,
    }
}

async fn run_native_detection(
    ctx: Ctx,
    generation: u64,
    video: web_sys::HtmlVideoElement,
    last: Rc<RefCell<Option<String>>>,
) {
    let Some(detector) = barcode_detector_instance() else {
        run_frame_detection(ctx, generation, video, last).await;
        return;
    };
    loop {
        if ctx.bc_scan_seq.get_untracked() != generation
            || ctx.bc_live.get_untracked() != ScannerState::Live
        {
            return;
        }
        sleep_ms(SCANNER_POLL_MS as i32).await;
        if ctx.bc_scan_seq.get_untracked() != generation
            || ctx.bc_live.get_untracked() != ScannerState::Live
        {
            return;
        }
        if video.video_width() == 0 || video.video_height() == 0 {
            continue;
        }
        for raw in native_detect_once(&detector, &video).await {
            if handle_detected_raw(ctx, generation, &last, &raw) {
                return;
            }
        }
    }
}

async fn run_frame_detection(
    ctx: Ctx,
    generation: u64,
    video: web_sys::HtmlVideoElement,
    last: Rc<RefCell<Option<String>>>,
) {
    let Some(canvas) = create_scan_canvas() else {
        return;
    };
    let in_flight = Rc::new(Cell::new(false));
    let mut last_sent: Option<u64> = None;
    loop {
        if ctx.bc_scan_seq.get_untracked() != generation
            || ctx.bc_live.get_untracked() != ScannerState::Live
        {
            return;
        }
        let state = ctx.bc_live.get_untracked();
        let now = js_sys::Date::now();
        let now_ms = if now > 0.0 { now as u64 } else { 0 };
        if can_send_frame(state, in_flight.get(), last_sent, now_ms)
            && video.video_width() > 0
            && video.video_height() > 0
            && let Some(data_url) = capture_video_frame(&canvas, &video)
        {
            in_flight.set(true);
            last_sent = Some(now_ms);
            let task_in_flight = in_flight.clone();
            let task_last = last.clone();
            spawn_local(async move {
                let outcome = bridge::decode_barcode_image(&data_url).await;
                task_in_flight.set(false);
                if let Ok(raw) = outcome {
                    let _ = handle_detected_raw(ctx, generation, &task_last, &raw);
                }
            });
        }
        sleep_ms(SCANNER_POLL_MS as i32).await;
    }
}

fn reset_barcode_flow(ctx: Ctx) {
    stop_live_scan(ctx);
    next_bc_seq(ctx);
    ctx.bc_busy.set(false);
    ctx.bc_error.set(None);
    ctx.bc_lookup.set(None);
    ctx.bc_photo.set(None);
    ctx.bc_code.set(String::new());
    ctx.bc_number.set(String::new());
    ctx.bc_grams_text.set(String::new());
    ctx.bc_choice.set(QuantityChoice::Other);
    ctx.bc_manual.set(ManualForm::default());
    ctx.bc_manual_from.set(Screen::ProductoSinDatos);
    ctx.bc_label_partial.set(false);
    ctx.bc_delete_armed.set(false);
}

fn open_scan(ctx: Ctx) {
    reset_barcode_flow(ctx);
    ctx.screen.set(Screen::Escanear);
}

fn cancel_barcode_flow(ctx: Ctx) {
    reset_barcode_flow(ctx);
    ctx.screen.set(Screen::Hoy);
}

fn open_manual_code(ctx: Ctx) {
    stop_live_scan(ctx);
    ctx.bc_error.set(None);
    ctx.screen.set(Screen::ManualCodigo);
}

fn apply_lookup_dto(ctx: Ctx, dto: BarcodeLookupDto) {
    let status = dto.status.clone();
    let barcode = dto
        .product
        .as_ref()
        .map(|p| p.barcode.clone())
        .unwrap_or_else(|| ctx.bc_code.get_untracked());
    if let Some(product) = &dto.product {
        let (choice, grams) = default_quantity(product.serving_g, product.package_g);
        ctx.bc_choice.set(choice);
        ctx.bc_grams_text.set(fmt_plain(grams));
    } else {
        ctx.bc_choice.set(QuantityChoice::Other);
        ctx.bc_grams_text.set(fmt_plain(BARCODE_DEFAULT_GRAMS));
    }
    ctx.bc_code.set(barcode);
    let found_announcement = dto.product.as_ref().map(|p| {
        product_found_announcement(&p.name, p.per_100g.map(|n| n.kcal).unwrap_or(0.0))
    });
    ctx.bc_lookup.set(Some(dto));
    ctx.bc_error.set(None);
    match status.as_str() {
        "found" => {
            ctx.bc_label_partial.set(false);
            ctx.screen.set(Screen::Producto);
            if let Some(message) = found_announcement {
                announce(ctx, message);
            }
        }
        "without_nutrition" | "not_found" => {
            ctx.screen.set(Screen::ProductoSinDatos);
            announce(
                ctx,
                if status == "not_found" {
                    PRODUCT_NOT_FOUND_TITLE
                } else {
                    PRODUCT_WITHOUT_NUTRITION_TITLE
                },
            );
        }
        _ => {
            let message = "El servicio de productos respondió algo que no pude entender.";
            ctx.bc_error.set(Some(AnalyzeErrorDto {
                kind: "lookup".into(),
                message: message.into(),
            }));
            ctx.screen.set(Screen::Buscando);
            announce(ctx, message);
        }
    }
}

fn start_lookup(ctx: Ctx, code: String) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    let seq = next_bc_seq(ctx);
    ctx.bc_code.set(code.clone());
    ctx.bc_lookup.set(None);
    ctx.bc_error.set(None);
    ctx.bc_photo.set(None);
    ctx.bc_busy.set(true);
    ctx.screen.set(Screen::Buscando);
    spawn_local(async move {
        let outcome = bridge::lookup_barcode(&code).await;
        if ctx.bc_seq.get_untracked() != seq {
            return;
        }
        ctx.bc_busy.set(false);
        match outcome {
            Ok(dto) => apply_lookup_dto(ctx, dto),
            Err(raw) => {
                let message = lookup_error_message(&raw);
                ctx.bc_error.set(Some(AnalyzeErrorDto {
                    kind: "lookup".into(),
                    message: message.clone(),
                }));
                announce(ctx, message);
            }
        }
    });
}

fn retry_lookup(ctx: Ctx) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    let code = ctx.bc_code.get_untracked();
    if code.trim().is_empty() {
        return;
    }
    start_lookup(ctx, code);
}

fn submit_barcode_number(ctx: Ctx) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    let text = ctx.bc_number.get_untracked();
    if let Ok(code) = validate_barcode_input(&text) {
        start_lookup(ctx, code);
    }
}

fn start_barcode_photo_decode(ctx: Ctx, data_url: String) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    let seq = next_bc_seq(ctx);
    ctx.bc_photo.set(Some(data_url.clone()));
    ctx.bc_error.set(None);
    ctx.bc_busy.set(true);
    spawn_local(async move {
        let outcome = bridge::decode_barcode_image(&data_url).await;
        if ctx.bc_seq.get_untracked() != seq {
            return;
        }
        ctx.bc_busy.set(false);
        match outcome {
            Ok(raw_code) => match validate_barcode_input(&raw_code) {
                Ok(code) => {
                    announce(ctx, SCANNER_CODE_DETECTED_ANNOUNCEMENT);
                    start_lookup(ctx, code);
                }
                Err(_) => {
                    let message = decode_error_message("invalidBarcode", "");
                    ctx.bc_error.set(Some(AnalyzeErrorDto {
                        kind: "invalidBarcode".into(),
                        message: message.clone(),
                    }));
                    announce(ctx, message);
                }
            },
            Err(err) => ctx.bc_error.set(Some(AnalyzeErrorDto {
                message: decode_error_message(&err.kind, &err.message),
                kind: err.kind,
            })),
        }
    });
}

fn read_barcode_photo_input(ctx: Ctx, input: web_sys::HtmlInputElement) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    stop_live_scan(ctx);
    spawn_local(async move {
        match bridge::read_file_data_url_sized(
            &input,
            BARCODE_PHOTO_SIDE,
            BARCODE_JPEG_QUALITY,
        )
        .await
        {
            Some(data_url) => start_barcode_photo_decode(ctx, data_url),
            None => ctx.bc_error.set(Some(AnalyzeErrorDto {
                kind: "invalidImage".into(),
                message: decode_error_message("invalidImage", ""),
            })),
        }
    });
}

fn start_label_reading(ctx: Ctx, data_url: String) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    let seq = next_bc_seq(ctx);
    ctx.bc_photo.set(Some(data_url.clone()));
    ctx.bc_error.set(None);
    ctx.bc_busy.set(true);
    ctx.screen.set(Screen::Etiqueta);
    spawn_local(async move {
        let outcome = bridge::read_nutrition_label(&data_url).await;
        if ctx.bc_seq.get_untracked() != seq {
            return;
        }
        ctx.bc_busy.set(false);
        match outcome {
            Ok(reading) => {
                let product = ctx.bc_lookup.get_untracked().and_then(|l| l.product);
                let partial = label_is_incomplete(reading.per_100g.is_some());
                ctx.bc_label_partial.set(partial);
                ctx.bc_manual
                    .set(ManualForm::from_label(product.as_ref(), &reading));
                ctx.bc_manual_from.set(Screen::ProductoSinDatos);
                ctx.bc_delete_armed.set(false);
                ctx.screen.set(Screen::Manual);
            }
            Err(err) => ctx.bc_error.set(Some(AnalyzeErrorDto {
                kind: err.kind,
                message: err.message,
            })),
        }
    });
}

fn read_label_photo_input(ctx: Ctx, input: web_sys::HtmlInputElement) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    spawn_local(async move {
        if let Some(data_url) = bridge::read_file_data_url_sized(
            &input,
            BARCODE_PHOTO_SIDE,
            BARCODE_JPEG_QUALITY,
        )
        .await
        {
            start_label_reading(ctx, data_url);
        }
    });
}

fn cancel_label_reading(ctx: Ctx) {
    next_bc_seq(ctx);
    ctx.bc_busy.set(false);
    ctx.bc_error.set(None);
    ctx.bc_photo.set(None);
    ctx.screen.set(Screen::ProductoSinDatos);
}

fn open_manual_from_product(ctx: Ctx, back: Screen) {
    let product = ctx.bc_lookup.get_untracked().and_then(|l| l.product);
    ctx.bc_manual.set(
        product
            .as_ref()
            .map(ManualForm::from_product)
            .unwrap_or_default(),
    );
    ctx.bc_manual_from.set(back);
    ctx.bc_label_partial.set(false);
    ctx.bc_delete_armed.set(false);
    ctx.screen.set(Screen::Manual);
}

fn save_manual_product(ctx: Ctx) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    let form = ctx.bc_manual.get_untracked();
    let code = ctx.bc_code.get_untracked();
    match validate_manual_product(&form.values()) {
        Err(errors) => ctx.bc_manual.update(|f| {
            f.errors = errors;
            f.save_error = None;
        }),
        Ok(product) => {
            let seq = next_bc_seq(ctx);
            ctx.bc_busy.set(true);
            ctx.bc_manual.update(|f| {
                f.errors.clear();
                f.save_error = None;
            });
            let brand = form.brand.clone();
            spawn_local(async move {
                let outcome = bridge::save_custom_product(bridge::NewCustomProduct {
                    barcode: &code,
                    name: &product.name,
                    brand: brand.as_deref(),
                    kcal: Some(product.kcal),
                    protein_g: product.protein_g,
                    carbs_g: product.carbs_g,
                    fat_g: product.fat_g,
                    serving_g: product.serving_g,
                })
                .await;
                if ctx.bc_seq.get_untracked() != seq {
                    return;
                }
                ctx.bc_busy.set(false);
                match outcome {
                    Ok(dto) => {
                        ctx.bc_label_partial.set(false);
                        apply_lookup_dto(ctx, dto);
                    }
                    Err(raw) => ctx.bc_manual.update(|f| {
                        f.save_error = Some(barcode_save_error_message(&raw));
                    }),
                }
            });
        }
    }
}

fn delete_manual_product(ctx: Ctx) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    if !ctx.bc_delete_armed.get_untracked() {
        ctx.bc_delete_armed.set(true);
        return;
    }
    let code = ctx.bc_code.get_untracked();
    let seq = next_bc_seq(ctx);
    ctx.bc_busy.set(true);
    ctx.bc_manual.update(|f| f.save_error = None);
    spawn_local(async move {
        let outcome = bridge::delete_custom_product(&code).await;
        if ctx.bc_seq.get_untracked() != seq {
            return;
        }
        ctx.bc_busy.set(false);
        match outcome {
            Ok(()) => {
                reset_barcode_flow(ctx);
                ctx.screen.set(Screen::Escanear);
            }
            Err(raw) => {
                ctx.bc_delete_armed.set(false);
                ctx.bc_manual.update(|f| {
                    f.save_error = Some(barcode_delete_error_message(&raw));
                });
            }
        }
    });
}

fn review_barcode_product(ctx: Ctx) {
    let Some(lookup) = ctx.bc_lookup.get_untracked() else {
        return;
    };
    let Some(product) = lookup.product else {
        return;
    };
    let Some(per_100g) = product.per_100g else {
        return;
    };
    let Ok(grams) = parse_bc_amount(&ctx.bc_grams_text.get_untracked()) else {
        return;
    };
    let scaled = scaled_product_nutrients(per_100g.into(), grams);
    let name = product_food_name(&product.name, product.brand.as_deref());
    let item = DraftItem::new(name, grams, scaled);
    let photo_source = product
        .image_data_url
        .as_deref()
        .filter(|src| src.starts_with("data:image/"))
        .and_then(|src| source_from_photo(src.to_string()));
    ctx.source.set(photo_source);
    ctx.draft.set(vec![item]);
    ctx.save_error.set(None);
    ctx.screen.set(Screen::Revisar);
}

#[component]
fn ScanView(ctx: Ctx) -> impl IntoView {
    let camera_input = NodeRef::<html::Input>::new();
    let video_ref = NodeRef::<html::Video>::new();
    let on_camera = move |ev: web_sys::Event| {
        if let Some(input) = event_input(&ev) {
            read_barcode_photo_input(ctx, input);
        }
    };
    let open_camera = move |_| {
        stop_live_scan(ctx);
        if let Some(input) = camera_input.get() {
            input.click();
        }
    };
    let retry = move |_| {
        if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
            return;
        }
        stop_live_scan(ctx);
        if let Some(input) = camera_input.get() {
            input.click();
        }
    };
    Effect::new(move |_| {
        if let Some(video) = video_ref.get() {
            SCAN_VIDEO.with(|cell| *cell.borrow_mut() = Some(video));
            attach_scan_video();
        }
    });
    on_cleanup(move || {
        stop_live_scan(ctx);
        SCAN_VIDEO.with(|cell| *cell.borrow_mut() = None);
    });
    Effect::new(move |_| {
        match ctx.bc_live.get() {
            ScannerState::Live => announce(ctx, SCANNER_CAMERA_OPEN_ANNOUNCEMENT),
            ScannerState::Failed(reason) => announce(ctx, scanner_failure_message(reason)),
            _ => {}
        }
    });
    let live_state = move || ctx.bc_live.get();
    let is_live = move || live_state() == ScannerState::Live;
    let failure = move || match live_state() {
        ScannerState::Failed(reason) => Some(reason),
        _ => None,
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Cancelar" on:click=move |_| cancel_barcode_flow(ctx)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-close"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">{BARCODE_SCAN_TITLE}</h1>
            </header>
            <div
                class="viewfinder"
                class:live=is_live
                role="group"
                aria-label=move || if is_live() { "Vista de la cámara" } else { "Guía para enfocar el código de barras" }
            >
                <video
                    node_ref=video_ref
                    class="vf-video"
                    class:live=is_live
                    autoplay=true
                    playsinline=true
                    muted=true
                    aria-hidden="true"
                ></video>
                <div class="frame" aria-hidden="true">
                    <i></i><i></i><i></i><i></i>
                    <div class="beam" class:live=is_live></div>
                </div>
                <p class="vf-hint">{move || scan_hint(live_state())}</p>
                {move || (is_live() && ctx.bc_torch_available.get()).then(|| view! {
                    <button
                        class="vf-torch"
                        class:on=move || ctx.bc_torch.get()
                        type="button"
                        aria-pressed=move || if ctx.bc_torch.get() { "true" } else { "false" }
                        on:click=move |_| toggle_torch(ctx)
                    >
                        {SCAN_TORCH_LABEL}
                    </button>
                })}
            </div>
            {move || failure().map(|reason| view! {
                <p class="hint" role="alert">{scanner_failure_message(reason)}</p>
            })}
            {move || ctx.bc_error.get().map(|err| view! {
                <div class="notice" role="alert">
                    <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                    <div>
                        <h2>"No pude leer el código"</h2>
                        <p>{err.message}</p>
                        <button
                            class="btn btn-secondary"
                            type="button"
                            style="margin-top:var(--s-3);height:var(--tap)"
                            disabled=move || ctx.bc_busy.get()
                            on:click=retry
                        >
                            {BARCODE_RETRY_LABEL}
                        </button>
                    </div>
                </div>
            })}
            <nav class="dock">
                <button
                    class="btn btn-primary wide"
                    type="button"
                    class:loading=move || ctx.bc_busy.get()
                    disabled=move || ctx.bc_busy.get()
                    on:click=open_camera
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-camera"></use></svg>{BARCODE_PHOTO_LABEL}
                </button>
                <button
                    class="btn btn-secondary"
                    type="button"
                    disabled=move || ctx.bc_busy.get()
                    on:click=move |_| open_manual_code(ctx)
                >
                    {BARCODE_NUMBER_LABEL}
                </button>
            </nav>
            <input
                type="file"
                accept="image/*"
                capture="environment"
                class="visually-hidden"
                aria-label="Elegir foto del código de barras"
                node_ref=camera_input
                on:change=on_camera
            />
        </main>
    }
}

#[component]
fn ManualCodeView(ctx: Ctx) -> impl IntoView {
    let live_error = move || {
        let text = ctx.bc_number.get();
        if text.trim().is_empty() {
            None
        } else {
            validate_barcode_input(&text).err().map(str::to_string)
        }
    };
    let invalid = move || live_error().is_some();
    let help = move || {
        live_error().unwrap_or_else(|| "Son 8, 12, 13 o 14 números, debajo de las barras.".into())
    };
    let on_input = move |ev: web_sys::Event| {
        ctx.bc_number.set(event_value(&ev));
    };
    let disabled = move || {
        ctx.bc_busy.get() || validate_barcode_input(&ctx.bc_number.get()).is_err()
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=move |_| ctx.screen.set(Screen::Escanear)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">{BARCODE_NUMBER_TITLE}</h1>
            </header>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                <div class="field" class:invalid=invalid>
                    <label for="bc">"Código de barras"</label>
                    <div class="input">
                        <input
                            id="bc"
                            inputmode="numeric"
                            autocomplete="off"
                            placeholder="7702004003508"
                            aria-describedby="bc-help"
                            aria-invalid=move || if invalid() { "true" } else { "false" }
                            prop:value=move || ctx.bc_number.get()
                            on:input=on_input
                        />
                    </div>
                    <p class="help" id="bc-help" role=move || if invalid() { "alert" } else { "" }>{help}</p>
                </div>
            </form>
            <nav class="dock">
                <button
                    class="btn btn-primary"
                    type="button"
                    class:loading=move || ctx.bc_busy.get()
                    disabled=disabled
                    on:click=move |_| submit_barcode_number(ctx)
                >
                    {BARCODE_SEARCH_LABEL}
                </button>
            </nav>
        </main>
    }
}

#[component]
fn SearchingView(ctx: Ctx) -> impl IntoView {
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Cancelar" on:click=move |_| cancel_barcode_flow(ctx)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-close"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">{BARCODE_SEARCHING_TITLE}</h1>
            </header>
            <div class="status" role="status" aria-live="polite">
                <div class="code-chip">{move || ctx.bc_code.get()}</div>
                <h2>"Consultando Open Food Facts…"</h2>
                <p>{BARCODE_SEARCHING_BODY}</p>
            </div>
            {move || ctx.bc_error.get().map(|err| view! {
                <div class="notice" role="alert">
                    <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                    <div>
                        <h2>"No pude buscar el producto"</h2>
                        <p>{err.message}</p>
                    </div>
                </div>
            })}
            {move || if ctx.bc_error.get().is_none() {
                Some(view! { <div class="skeleton" aria-hidden="true"><i></i><i></i></div> })
            } else {
                None
            }}
            {move || if ctx.bc_error.get().is_none() {
                Some(view! { <div class="skeleton" aria-hidden="true"><i style="width:60%"></i><i></i></div> })
            } else {
                None
            }}
            {move || ctx.bc_error.get().map(|_| view! {
                <nav class="dock">
                    <button
                        class="btn btn-primary"
                        type="button"
                        class:loading=move || ctx.bc_busy.get()
                        disabled=move || ctx.bc_busy.get()
                        on:click=move |_| retry_lookup(ctx)
                    >
                        {BARCODE_RETRY_LABEL}
                    </button>
                    <button class="btn btn-secondary" type="button" on:click=move |_| cancel_barcode_flow(ctx)>
                        "Cancelar"
                    </button>
                </nav>
            })}
        </main>
    }
}

#[component]
fn ProductView(ctx: Ctx) -> AnyView {
    let Some(lookup) = ctx.bc_lookup.get_untracked() else {
        return view! {
            <main class="screen">
                <h1 class="visually-hidden" tabindex="-1">"Producto"</h1>
                <header class="topbar sub">
                    <button type="button" class="icon-btn" aria-label="Escanear otro" on:click=move |_| open_scan(ctx)>
                        <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                    </button>
                    <div class="title">"Producto"</div>
                </header>
            </main>
        }
        .into_any();
    };
    let Some(product) = lookup.product else {
        return view! {
            <main class="screen">
                <h1 class="visually-hidden" tabindex="-1">"Producto"</h1>
                <header class="topbar sub">
                    <button type="button" class="icon-btn" aria-label="Escanear otro" on:click=move |_| open_scan(ctx)>
                        <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                    </button>
                    <div class="title">"Producto"</div>
                </header>
            </main>
        }
        .into_any();
    };
    let Some(per_100g) = product.per_100g else {
        return view! {
            <main class="screen">
                <h1 class="visually-hidden" tabindex="-1">"Producto"</h1>
                <header class="topbar sub">
                    <button type="button" class="icon-btn" aria-label="Escanear otro" on:click=move |_| open_scan(ctx)>
                        <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                    </button>
                    <div class="title">"Producto"</div>
                </header>
            </main>
        }
        .into_any();
    };
    let nutrients = Nutrients::from(per_100g);
    let options = quantity_options(product.serving_g, product.package_g);
    let package_note = product_grams_note(product.package_g);
    let source = lookup.source.clone();
    let stale = lookup.stale;
    let origin_line = product_origin_line(&source, stale);
    let is_custom = source == "custom";
    let on_grams_input = move |ev: web_sys::Event| {
        ctx.bc_grams_text.set(event_value(&ev));
        ctx.bc_choice.set(QuantityChoice::Other);
    };
    let amount_error = move || {
        parse_bc_amount(&ctx.bc_grams_text.get())
            .err()
            .map(str::to_string)
    };
    let grams_value = move || parse_bc_amount(&ctx.bc_grams_text.get()).unwrap_or(0.0);
    let debit = move || scaled_product_nutrients(nutrients, grams_value()).kcal;
    let after = move || {
        product_after_kcal(
            ctx.today.with(|t| t.goal_kcal - t.consumed.kcal),
            debit(),
        )
    };
    let can_save = move || amount_error().is_none();
    let product_image = product.image_data_url.clone().filter(|src| !src.trim().is_empty());
    let product_name = product.name.clone();
    let product_grams_label = format!("Gramos comidos de {product_name}");
    let product_brand = product.brand.clone().filter(|b| !b.trim().is_empty());
    let product_code = product.barcode.clone();
    let head_view = if let Some(src) = product_image {
        view! {
            <section class="product-head with-photo">
                <div class="code-chip">{product_code}</div>
                <img class="product-photo" src=src alt="Foto del producto" />
                <div>
                    <h1 tabindex="-1">{product_name}</h1>
                    {product_brand.map(|brand| view! {
                        <p class="brand">{brand}</p>
                    })}
                </div>
                <p class="per100 per100-wrap">
                    <b>{product_per100_kcal(&nutrients)}</b>
                    " kcal por 100 g · " {product_per100_macros(&nutrients)}
                </p>
            </section>
        }
        .into_any()
    } else {
        view! {
            <section class="product-head">
                <div class="code-chip">{product_code}</div>
                <h1 tabindex="-1">{product_name}</h1>
                {product_brand.map(|brand| view! {
                    <p class="brand">{brand}</p>
                })}
                <p class="per100">
                    <b>{product_per100_kcal(&nutrients)}</b>
                    " kcal por 100 g · " {product_per100_macros(&nutrients)}
                </p>
            </section>
        }
        .into_any()
    };

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Escanear otro" on:click=move |_| open_scan(ctx)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <div class="title">"Producto"</div>
            </header>
            {head_view}
            <div class="field amount">
                <span id="am-label" class="field-label">"¿Cuánto comiste?"</span>
                <div class="seg" role="radiogroup" aria-labelledby="am-label">
                    {options.into_iter().map(|option| {
                        let label = option.label;
                        let choice = option.choice;
                        let grams = option.grams;
                        view! {
                            <button
                                type="button"
                                role="radio"
                                class:on=move || ctx.bc_choice.get() == choice
                                aria-checked=move || if ctx.bc_choice.get() == choice { "true" } else { "false" }
                                on:click=move |_| {
                                    ctx.bc_choice.set(choice);
                                    ctx.bc_grams_text.set(fmt_plain(grams));
                                }
                            >
                                {label}
                            </button>
                        }
                    }).collect_view()}
                </div>
                <div class="grams-row">
                    <label class="grams">
                        <span class="visually-hidden">{product_grams_label.clone()}</span>
                        <input
                            inputmode="decimal"
                            aria-label=product_grams_label.clone()
                            aria-describedby="bc-amount-help"
                            aria-invalid=move || if amount_error().is_some() { "true" } else { "false" }
                            prop:value=move || ctx.bc_grams_text.get()
                            on:input=on_grams_input
                        />
                        <span>"g"</span>
                    </label>
                    {package_note.map(|note| view! { <span class="grams-note">{note}</span> })}
                </div>
                {move || amount_error().map(|msg| view! {
                    <p class="help" id="bc-amount-help" role="alert" style="color:var(--danger)">{msg}</p>
                })}
            </div>
            <dl class="summary">
                <div><dt>"Resta"</dt><dd class="debit-total">{move || fmt_debit(debit())}</dd></div>
                <div>
                    <dt>"Te quedarán"</dt>
                    <dd class="after-total" role="img" aria-label=move || spoken_kcal(after())>
                        <span aria-hidden="true">{move || fmt_number(after())}</span>" "
                        <span aria-hidden="true" style="font:500 var(--t-sm) var(--font-ui);color:var(--text-3)">"kcal"</span>
                    </dd>
                </div>
            </dl>
            <p class="hint">{origin_line}</p>
            {if is_custom {
                Some(view! {
                    <p class="hint">
                        <button
                            type="button"
                            style="color:var(--text);text-decoration:underline;min-height:var(--tap);padding:var(--s-2) 0"
                            on:click=move |_| open_manual_from_product(ctx, Screen::Producto)
                        >
                            {PRODUCT_CORRECT_LABEL}
                        </button>
                    </p>
                })
            } else {
                None
            }}
            <nav class="dock">
                <button
                    class="btn btn-primary"
                    type="button"
                    disabled=move || !can_save()
                    on:click=move |_| review_barcode_product(ctx)
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-check"></use></svg>{PRODUCT_REVIEW_LABEL}
                </button>
            </nav>
        </main>
    }
    .into_any()
}

#[component]
fn ProductMissingView(ctx: Ctx) -> impl IntoView {
    let label_input = NodeRef::<html::Input>::new();
    let lookup = ctx.bc_lookup.get_untracked();
    let status = lookup.as_ref().map(|l| l.status.clone()).unwrap_or_default();
    let product = lookup.and_then(|l| l.product);
    let code = product
        .as_ref()
        .map(|p| p.barcode.clone())
        .unwrap_or_else(|| ctx.bc_code.get_untracked());
    let (title, body) = if status == "not_found" {
        (PRODUCT_NOT_FOUND_TITLE, PRODUCT_NOT_FOUND_BODY)
    } else {
        (PRODUCT_WITHOUT_NUTRITION_TITLE, PRODUCT_WITHOUT_NUTRITION_BODY)
    };
    let product_image = product
        .as_ref()
        .and_then(|p| p.image_data_url.clone())
        .filter(|src| !src.trim().is_empty());
    let on_label = move |ev: web_sys::Event| {
        if let Some(input) = event_input(&ev) {
            read_label_photo_input(ctx, input);
        }
    };
    let open_label = move |_| {
        if let Some(input) = label_input.get() {
            input.click();
        }
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Escanear otro" on:click=move |_| open_scan(ctx)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <div class="title">"Producto"</div>
            </header>
            {if product.is_none() {
                Some(view! { <h1 class="visually-hidden" tabindex="-1">"Producto"</h1> })
            } else {
                None
            }}
            {if let Some(src) = product_image {
                view! {
                    <section class="product-head with-photo">
                        <div class="code-chip">{code.clone()}</div>
                        <img class="product-photo" src=src alt="Foto del producto" />
                        {product.as_ref().map(|p| view! {
                            <div>
                                <h1 tabindex="-1">{p.name.clone()}</h1>
                                {p.brand.clone().filter(|b| !b.trim().is_empty()).map(|brand| view! {
                                    <p class="brand">{brand}</p>
                                })}
                            </div>
                        })}
                    </section>
                }
                .into_any()
            } else {
                view! {
                    <section class="product-head">
                        <div class="code-chip">{code.clone()}</div>
                        {product.as_ref().map(|p| view! {
                            <h1 tabindex="-1">{p.name.clone()}</h1>
                            {p.brand.clone().filter(|b| !b.trim().is_empty()).map(|brand| view! {
                                <p class="brand">{brand}</p>
                            })}
                        })}
                    </section>
                }
                .into_any()
            }}
            <div class="notice" role="status">
                <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                <div>
                    <h2>{title}</h2>
                    <p>{body}</p>
                </div>
            </div>
            <nav class="dock">
                <button
                    class="btn btn-primary wide"
                    type="button"
                    class:loading=move || ctx.bc_busy.get()
                    disabled=move || ctx.bc_busy.get()
                    on:click=open_label
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-camera"></use></svg>{PRODUCT_LABEL_READ_LABEL}
                </button>
                <button
                    class="btn btn-secondary"
                    type="button"
                    on:click=move |_| open_manual_from_product(ctx, Screen::ProductoSinDatos)
                >
                    {PRODUCT_WRITE_LABEL}
                </button>
            </nav>
            <input
                type="file"
                accept="image/*"
                capture="environment"
                class="visually-hidden"
                aria-label="Elegir foto de la etiqueta nutricional"
                node_ref=label_input
                on:change=on_label
            />
        </main>
    }
}

#[component]
fn LabelReadingView(ctx: Ctx) -> impl IntoView {
    let photo = ctx.bc_photo.get_untracked();
    let photo_view = match photo {
        Some(src) => view! { <div class="photo scanning"><img src=src alt="Foto de la etiqueta" /></div> }.into_any(),
        None => view! { <div class="photo scanning"></div> }.into_any(),
    };
    let retry = move |_| {
        if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
            return;
        }
        if let Some(photo) = ctx.bc_photo.get_untracked() {
            start_label_reading(ctx, photo);
        }
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Cancelar" on:click=move |_| cancel_label_reading(ctx)>
                    <svg aria-hidden="true" focusable="false"><use href="#i-close"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">{LABEL_SCREEN_TITLE}</h1>
            </header>
            {photo_view}
            <div class="status" role="status" aria-live="polite">
                <h2>"Leyendo la tabla nutricional…"</h2>
                <p>{LABEL_SCREEN_BODY}</p>
            </div>
            {move || ctx.bc_error.get().map(|err| {
                let copy = label_error_copy(&err.kind);
                view! {
                    <div class="notice" role="alert">
                        <svg aria-hidden="true" focusable="false"><use href=copy.icon></use></svg>
                        <div>
                            <h2>{copy.title}</h2>
                            <p>{copy.body}</p>
                            {if !err.message.trim().is_empty() {
                                Some(view! { <code>{err.message.clone()}</code> })
                            } else {
                                None
                            }}
                        </div>
                    </div>
                }
            })}
            {move || ctx.bc_error.get().map(|err| {
                let copy = label_error_copy(&err.kind);
                view! {
                    <nav class="dock">
                        {if copy.show_settings {
                            view! {
                                <button class="btn btn-primary" type="button" on:click=move |_| open_settings(ctx)>
                                    "Abrir Ajustes"
                                </button>
                            }.into_any()
                        } else {
                            view! {
                                <button
                                    class="btn btn-primary"
                                    type="button"
                                    class:loading=move || ctx.bc_busy.get()
                                    disabled=move || ctx.bc_busy.get()
                                    on:click=retry
                                >
                                    {BARCODE_RETRY_LABEL}
                                </button>
                            }.into_any()
                        }}
                        {if copy.show_settings {
                            view! {
                                <button class="btn btn-secondary" type="button" on:click=retry>
                                    {BARCODE_RETRY_LABEL}
                                </button>
                            }.into_any()
                        } else {
                            view! {
                                <button
                                    class="btn btn-secondary"
                                    type="button"
                                    on:click=move |_| cancel_label_reading(ctx)
                                >
                                    "Descartar"
                                </button>
                            }.into_any()
                        }}
                    </nav>
                }
            })}
        </main>
    }
}

fn manual_input(
    ctx: Ctx,
    field: ManualField,
    id: &'static str,
    label: &'static str,
    help: &'static str,
    inputmode: &'static str,
    suffix: &'static str,
) -> impl IntoView {
    let get_text = move || {
        ctx.bc_manual.with(|f| match field {
            ManualField::Name => f.name.clone(),
            ManualField::Kcal => f.kcal.clone(),
            ManualField::Serving => f.serving.clone(),
            ManualField::Protein => f.protein.clone(),
            ManualField::Carbs => f.carbs.clone(),
            ManualField::Fat => f.fat.clone(),
        })
    };
    let on_input = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.bc_manual.update(|f| {
            match field {
                ManualField::Name => f.name = text,
                ManualField::Kcal => f.kcal = text,
                ManualField::Serving => f.serving = text,
                ManualField::Protein => f.protein = text,
                ManualField::Carbs => f.carbs = text,
                ManualField::Fat => f.fat = text,
            }
            f.errors.retain(|(fld, _)| *fld != field);
            f.save_error = None;
        });
    };
    let error = move || ctx.bc_manual.with(|f| manual_field_error(&f.errors, field));
    let invalid = move || error().is_some();
    let help_id = format!("{id}-help");
    view! {
        <div class="field" class:invalid=invalid>
            <label for=id>{label}</label>
            <div class="input">
                <input
                    id=id
                    aria-label=label
                    aria-describedby=help_id.clone()
                    aria-invalid=move || if invalid() { "true" } else { "false" }
                    inputmode=inputmode
                    prop:value=get_text
                    on:input=on_input
                />
                <span class="suffix">{suffix}</span>
            </div>
            {move || {
                let message = error();
                if message.is_some() || !help.is_empty() {
                    let text = message.unwrap_or_else(|| help.to_string());
                    Some(view! {
                        <p class="help" id=help_id.clone() role=move || if invalid() { "alert" } else { "" }>{text}</p>
                    })
                } else {
                    None
                }
            }}
        </div>
    }
}

#[component]
fn ManualView(ctx: Ctx) -> impl IntoView {
    let macro_error = move || {
        ctx.bc_manual.with(|f| {
            [ManualField::Protein, ManualField::Carbs, ManualField::Fat]
                .into_iter()
                .find_map(|field| manual_field_error(&f.errors, field))
        })
    };
    let macro_invalid = move || macro_error().is_some();
    let on_protein = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.bc_manual.update(|f| {
            f.protein = text;
            f.errors.retain(|(fld, _)| *fld != ManualField::Protein);
            f.save_error = None;
        });
    };
    let on_carbs = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.bc_manual.update(|f| {
            f.carbs = text;
            f.errors.retain(|(fld, _)| *fld != ManualField::Carbs);
            f.save_error = None;
        });
    };
    let on_fat = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.bc_manual.update(|f| {
            f.fat = text;
            f.errors.retain(|(fld, _)| *fld != ManualField::Fat);
            f.save_error = None;
        });
    };
    let can_delete = move || {
        let lookup = ctx.bc_lookup.get();
        let code = ctx.bc_code.get();
        lookup.as_ref().is_some_and(|l| {
            l.source == "custom"
                && l.product
                    .as_ref()
                    .is_some_and(|p| p.barcode == code)
        })
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button
                    type="button"
                    class="icon-btn"
                    aria-label="Volver"
                    on:click=move |_| {
                        ctx.bc_delete_armed.set(false);
                        let back = ctx.bc_manual_from.get_untracked();
                        ctx.screen.set(back);
                    }
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">{MANUAL_TITLE}</h1>
            </header>
            {move || if ctx.bc_label_partial.get() {
                Some(view! {
                    <p class="hint" role="status">{LABEL_PARTIAL_MESSAGE}</p>
                })
            } else {
                None
            }}
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                {manual_input(
                    ctx,
                    ManualField::Name,
                    "pn",
                    "Nombre",
                    "",
                    "text",
                    "",
                )}
                {manual_input(
                    ctx,
                    ManualField::Kcal,
                    "pk",
                    "Calorías por 100 g (o 100 ml)",
                    "Está en la tabla nutricional, columna «por 100».",
                    "decimal",
                    "kcal",
                )}
                {manual_input(
                    ctx,
                    ManualField::Serving,
                    "pp",
                    "Tamaño de una porción (opcional)",
                    "",
                    "decimal",
                    "g",
                )}
                <div class="field" class:invalid=macro_invalid>
                    <span id="ps-label" class="field-label">"Proteína, carbohidratos y grasa (opcional)"</span>
                    <div class="trio" role="group" aria-labelledby="ps-label" aria-describedby="ps-help">
                        <div class="input">
                            <input
                                id="p-protein"
                                aria-label="Proteína"
                                aria-describedby="ps-help"
                                aria-invalid=move || if macro_invalid() { "true" } else { "false" }
                                inputmode="decimal"
                                placeholder="P"
                                prop:value=move || ctx.bc_manual.with(|f| f.protein.clone())
                                on:input=on_protein
                            />
                            <span class="suffix">"g"</span>
                        </div>
                        <div class="input">
                            <input
                                id="p-carbs"
                                aria-label="Carbohidratos"
                                aria-describedby="ps-help"
                                aria-invalid=move || if macro_invalid() { "true" } else { "false" }
                                inputmode="decimal"
                                placeholder="C"
                                prop:value=move || ctx.bc_manual.with(|f| f.carbs.clone())
                                on:input=on_carbs
                            />
                            <span class="suffix">"g"</span>
                        </div>
                        <div class="input">
                            <input
                                id="p-fat"
                                aria-label="Grasa"
                                aria-describedby="ps-help"
                                aria-invalid=move || if macro_invalid() { "true" } else { "false" }
                                inputmode="decimal"
                                placeholder="G"
                                prop:value=move || ctx.bc_manual.with(|f| f.fat.clone())
                                on:input=on_fat
                            />
                            <span class="suffix">"g"</span>
                        </div>
                    </div>
                    <p class="help" id="ps-help" role=move || if macro_invalid() { "alert" } else { "" }>
                        {move || macro_error().unwrap_or_else(|| "Se guarda para la próxima vez que escanees este código.".into())}
                    </p>
                </div>
                {move || ctx.bc_manual.with(|f| f.save_error.clone()).map(|message| view! {
                    <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                })}
            </form>
            {move || if can_delete() {
                Some(view! {
                    <div class="danger-zone">
                        <button
                            class="btn btn-danger"
                            type="button"
                            disabled=move || ctx.bc_busy.get()
                            on:click=move |_| delete_manual_product(ctx)
                        >
                            <svg aria-hidden="true" focusable="false"><use href="#i-trash"></use></svg>
                            {move || if ctx.bc_delete_armed.get() {
                                MANUAL_DELETE_CONFIRM_LABEL
                            } else {
                                MANUAL_DELETE_LABEL
                            }}
                        </button>
                    </div>
                })
            } else {
                None
            }}
            <nav class="dock">
                <button
                    class="btn btn-primary"
                    type="button"
                    class:loading=move || ctx.bc_busy.get()
                    disabled=move || ctx.bc_busy.get()
                    on:click=move |_| save_manual_product(ctx)
                >
                    {MANUAL_SAVE_LABEL}
                </button>
            </nav>
        </main>
    }
}

fn diag_saved_from_dto(dto: &TelemetryConfigDto) -> DiagSaved {
    let level = DiagLevel::parse(&dto.level);
    DiagSaved {
        enabled: dto.enabled,
        url: dto.url.clone(),
        level,
        include_photos: dto.include_photos && level == DiagLevel::Full,
        has_token: dto.has_token,
    }
}

async fn refresh_diag_status(ctx: Ctx) {
    ctx.diag_now.set(bridge::now_unix_secs());
    match bridge::telemetry_status().await {
        Ok(status) => ctx.diag_status.set(Some(status)),
        Err(_) => ctx.diag_status.set(None),
    }
}

fn open_diagnostico(ctx: Ctx) {
    ctx.diag_test_msg.set(None);
    ctx.diag_save_error.set(None);
    ctx.diag_clear_confirm.set(None);
    ctx.diag_leave_confirm.set(None);
    spawn_local(async move {
        if let Ok(config) = bridge::telemetry_get_config().await {
            let saved = diag_saved_from_dto(&config);
            ctx.diag_form.set(DiagForm::from_saved(&saved));
            ctx.diag_saved.set(saved);
        }
        refresh_diag_status(ctx).await;
        ctx.screen.set(Screen::Diagnostico);
    });
}

fn leave_diag(ctx: Ctx) {
    ctx.diag_clear_confirm.set(None);
    ctx.diag_leave_confirm.set(None);
    ctx.screen.set(Screen::Ajustes);
}

fn try_leave_diag(ctx: Ctx) {
    let saved = ctx.diag_saved.get_untracked();
    let form = ctx.diag_form.get_untracked();
    if diag_is_dirty(&saved, &form) {
        ctx.diag_leave_confirm.set(Some(ConfirmDialogCopy::new(
            "¿Salir sin guardar?",
            "Se pierden los cambios de Diagnóstico que no guardaste.",
            "Seguir editando",
            "Salir sin guardar",
        )));
    } else {
        leave_diag(ctx);
    }
}

fn save_diag_form(ctx: Ctx) {
    if ctx.diag_busy.get_untracked() {
        return;
    }
    let form = ctx.diag_form.get_untracked();
    let saved = ctx.diag_saved.get_untracked();
    let token_invalid = ctx
        .diag_status
        .with(|status| status.as_ref().is_some_and(|s| s.state == "token_invalid"));
    let errors = validate_diag_form(
        form.enabled,
        token_invalid,
        &form.url,
        &form.token,
        saved.has_token,
    );
    ctx.diag_form.update(|f| {
        f.url_error = errors.url.clone();
        f.token_error = errors.token.clone();
    });
    if errors.url.is_some() || errors.token.is_some() {
        return;
    }
    let token = diag_token_payload(&form.token);
    let include_photos = form.level == DiagLevel::Full && form.include_photos;
    let url = form.url.trim().to_string();
    ctx.diag_busy.set(true);
    ctx.diag_save_error.set(None);
    spawn_local(async move {
        let result = bridge::telemetry_set_config(
            form.enabled,
            &url,
            form.level.as_str(),
            include_photos,
            token.as_deref(),
        )
        .await;
        match result {
            Ok(config) => {
                let saved = diag_saved_from_dto(&config);
                ctx.diag_form.set(DiagForm::from_saved(&saved));
                ctx.diag_saved.set(saved);
                refresh_diag_status(ctx).await;
            }
            Err(message) => ctx.diag_save_error.set(Some(message)),
        }
        ctx.diag_busy.set(false);
    });
}

fn send_diag_test(ctx: Ctx) {
    if ctx.diag_test_busy.get_untracked() {
        return;
    }
    ctx.diag_test_busy.set(true);
    ctx.diag_test_msg.set(None);
    spawn_local(async move {
        let message = match bridge::telemetry_send_test().await {
            Ok(text) => text,
            Err(text) => text,
        };
        ctx.diag_test_msg.set(Some(message));
        ctx.diag_test_busy.set(false);
        refresh_diag_status(ctx).await;
    });
}

fn ask_clear_diag_queue(ctx: Ctx) {
    let queue_len = ctx
        .diag_status
        .with(|status| status.as_ref().map(|s| s.queue_len).unwrap_or(0));
    if !can_clear_diag_queue(queue_len) {
        return;
    }
    let (title, body, safe, danger) = diag_clear_queue_copy(queue_len);
    ctx.diag_clear_confirm.set(Some(ConfirmDialogCopy::new(
        title, body, safe, danger,
    )));
}

fn confirm_clear_diag_queue(ctx: Ctx) {
    spawn_local(async move {
        let _ = bridge::telemetry_clear_queue().await;
        refresh_diag_status(ctx).await;
    });
}

#[component]
fn DiagnosticoView(ctx: Ctx) -> impl IntoView {
    let state = move || {
        ctx.diag_status
            .with(|status| status.as_ref().map(|s| s.state.clone()).unwrap_or_default())
    };
    let token_invalid = move || state() == "token_invalid";
    let queue_len = move || {
        ctx.diag_status
            .with(|status| status.as_ref().map(|s| s.queue_len).unwrap_or(0))
    };
    let enabled = move || ctx.diag_form.with(|f| f.enabled);
    let dirty = move || {
        let saved = ctx.diag_saved.get();
        let form = ctx.diag_form.get();
        diag_is_dirty(&saved, &form)
    };
    let banner = move || {
        let status = ctx.diag_status.get()?;
        diag_banner(
            &status.state,
            status.queue_len,
            status.last_ok_at,
            status.next_retry_in_s,
            ctx.diag_now.get(),
        )
    };
    let url_error = move || ctx.diag_form.with(|f| f.url_error.clone());
    let token_error = move || ctx.diag_form.with(|f| f.token_error.clone());
    let token_field_invalid = move || {
        token_error().is_some()
            || (token_invalid()
                && enabled()
                && ctx.diag_form.with(|f| f.token.trim().is_empty()))
    };
    let token_help = move || {
        let has_token = ctx.diag_saved.with(|s| s.has_token);
        diag_token_help(has_token, token_invalid(), token_error().as_deref())
    };
    let switch_description = move || diag_switch_description(enabled(), token_invalid());
    let dock_label = move || diag_dock_label(token_invalid());
    let back = move |_| try_leave_diag(ctx);
    let toggle_enabled = move |_| {
        ctx.diag_form.update(|f| {
            f.enabled = !f.enabled;
            if !f.enabled {
                f.url_error = None;
                f.token_error = None;
            }
        });
    };
    let url_input = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.diag_form.update(|f| {
            f.url = text;
            f.url_error = None;
        });
    };
    let token_input = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.diag_form.update(|f| {
            f.token = text;
            f.token_error = None;
        });
    };
    let toggle_reveal = move |_| ctx.diag_form.update(|f| f.reveal = !f.reveal);
    let pick_basic = move |_| ctx.diag_form.update(|f| set_diag_level(f, DiagLevel::Basic));
    let pick_full = move |_| ctx.diag_form.update(|f| set_diag_level(f, DiagLevel::Full));
    let toggle_photos = move |_| {
        ctx.diag_form.update(|f| {
            if f.level == DiagLevel::Full {
                f.include_photos = !f.include_photos;
            }
        })
    };
    let on_safe = Callback::new(move |_: ()| {});
    let on_clear = Callback::new(move |_: ()| confirm_clear_diag_queue(ctx));
    let on_leave = Callback::new(move |_: ()| leave_diag(ctx));

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Diagnóstico"</h1>
            </header>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                <div class="diag-switch">
                    <div>
                        <h2 id="dg-sw-l">"Enviar diagnóstico"</h2>
                        <p id="dg-sw-d">{switch_description}</p>
                    </div>
                    <button
                        type="button"
                        class="switch"
                        class:on=move || enabled()
                        role="switch"
                        aria-checked=move || if enabled() { "true" } else { "false" }
                        aria-labelledby="dg-sw-l"
                        aria-describedby="dg-sw-d"
                        on:click=toggle_enabled
                    ><span></span></button>
                </div>
                {move || if !enabled() {
                    Some(view! { <p class="help">{DIAG_HELP}</p> })
                } else {
                    None
                }}
                {move || banner().map(|b| {
                    let alert = b.is_alert();
                    if alert {
                        view! {
                            <div class="diag-status bad" role="alert">
                                <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                                <div><strong>{b.title}</strong><span>{b.body}</span></div>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <div class="diag-status" role="status">
                                <svg aria-hidden="true" focusable="false"><use href="#i-check"></use></svg>
                                <div><strong>{b.title}</strong><span>{b.body}</span></div>
                            </div>
                        }.into_any()
                    }
                })}
                {move || if enabled() {
                    Some(view! {
                        <div class="field" class:invalid=move || url_error().is_some()>
                            <label for="dg-url">"Dirección del recolector"</label>
                            <div class="input">
                                <input
                                    id="dg-url"
                                    inputmode="url"
                                    autocapitalize="off"
                                    spellcheck="false"
                                    aria-describedby="dg-url-help"
                                    aria-invalid=move || if url_error().is_some() { "true" } else { "false" }
                                    prop:value=move || ctx.diag_form.with(|f| f.url.clone())
                                    on:input=url_input
                                />
                            </div>
                            <p class="help" id="dg-url-help" role=move || if url_error().is_some() { "alert" } else { "" }>
                                {move || url_error().unwrap_or_else(|| DIAG_URL_HELP.to_string())}
                            </p>
                        </div>
                        <div class="field" class:invalid=token_field_invalid>
                            <label for="dg-token">"Token"</label>
                            <div class="input">
                                <input
                                    id="dg-token"
                                    type=move || if ctx.diag_form.with(|f| f.reveal) { "text" } else { "password" }
                                    autocomplete="off"
                                    aria-describedby="dg-token-help"
                                    aria-invalid=move || if token_field_invalid() { "true" } else { "false" }
                                    placeholder=move || {
                                        let has_token = ctx.diag_saved.with(|s| s.has_token);
                                        ctx.diag_form.with(|f| diag_token_placeholder(has_token, &f.token))
                                    }
                                    prop:value=move || ctx.diag_form.with(|f| f.token.clone())
                                    on:input=token_input
                                />
                                <button
                                    type="button"
                                    aria-label=move || if ctx.diag_form.with(|f| f.reveal) { "Ocultar token" } else { "Mostrar token" }
                                    aria-controls="dg-token"
                                    on:click=toggle_reveal
                                >
                                    {move || ctx.diag_form.with(|f| if f.reveal { "Ocultar" } else { "Mostrar" })}
                                </button>
                            </div>
                            <p class="help" id="dg-token-help" role=move || if token_field_invalid() { "alert" } else { "" }>
                                {token_help}
                            </p>
                        </div>
                        <div class="field">
                            <label id="dg-level-l">"Qué se envía"</label>
                            <div class="seg" role="group" aria-labelledby="dg-level-l">
                                <button
                                    type="button"
                                    class:on=move || ctx.diag_form.with(|f| f.level == DiagLevel::Basic)
                                    aria-pressed=move || if ctx.diag_form.with(|f| f.level == DiagLevel::Basic) { "true" } else { "false" }
                                    on:click=pick_basic
                                >{DiagLevel::Basic.label()}</button>
                                <button
                                    type="button"
                                    class:on=move || ctx.diag_form.with(|f| f.level == DiagLevel::Full)
                                    aria-pressed=move || if ctx.diag_form.with(|f| f.level == DiagLevel::Full) { "true" } else { "false" }
                                    on:click=pick_full
                                >{DiagLevel::Full.label()}</button>
                            </div>
                            <p class="help">{DIAG_LEVEL_HELP}</p>
                        </div>
                        <div class="diag-switch">
                            <div>
                                <h2 id="dg-ph-l">"Incluir miniatura de la foto"</h2>
                                <p id="dg-ph-d">"Solo con «Completo». Máximo 80 KB por foto."</p>
                            </div>
                            <button
                                type="button"
                                class="switch"
                                class:on=move || ctx.diag_form.with(|f| f.include_photos && f.level == DiagLevel::Full)
                                role="switch"
                                aria-checked=move || if ctx.diag_form.with(|f| f.include_photos && f.level == DiagLevel::Full) { "true" } else { "false" }
                                aria-labelledby="dg-ph-l"
                                aria-describedby="dg-ph-d"
                                disabled=move || ctx.diag_form.with(|f| f.level != DiagLevel::Full)
                                on:click=toggle_photos
                            ><span></span></button>
                        </div>
                        <div class="field">
                            <span class="field-label">"Cola de eventos"</span>
                            <div class="update-card">
                                <div class="update-head">
                                    <svg aria-hidden="true" focusable="false"><use href="#i-wifi"></use></svg>
                                    <div>
                                        <h2>{move || queue_pending_heading(queue_len())}</h2>
                                        <p>{format!("{DIAG_QUEUE_HELP} Máximo {DIAG_QUEUE_MAX}.")}</p>
                                    </div>
                                </div>
                                <div class="update-actions">
                                    <button
                                        class="btn btn-secondary"
                                        type="button"
                                        disabled=move || ctx.diag_test_busy.get()
                                        on:click=move |_| send_diag_test(ctx)
                                    >
                                        {move || if ctx.diag_test_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                                        {move || if ctx.diag_test_busy.get() { "Enviando…" } else { "Enviar evento de prueba" }}
                                    </button>
                                    <button
                                        class="btn btn-secondary"
                                        type="button"
                                        disabled=move || !can_clear_diag_queue(queue_len())
                                        on:click=move |_| ask_clear_diag_queue(ctx)
                                    >"Borrar la cola"</button>
                                </div>
                            </div>
                            {move || ctx.diag_test_msg.get().map(|msg| view! {
                                <p class="help" role="status">{msg}</p>
                            })}
                        </div>
                        {move || ctx.diag_save_error.get().map(|msg| view! {
                            <p class="help" role="alert" style="color:var(--danger)">{msg}</p>
                        })}
                    }.into_any())
                } else {
                    None
                }}
            </form>
            {move || if enabled() || dirty() {
                Some(view! {
                    <nav class="dock">
                        <button
                            type="button"
                            class="btn btn-primary"
                            class:loading=move || ctx.diag_busy.get()
                            disabled=move || ctx.diag_busy.get() || !dirty()
                            on:click=move |_| save_diag_form(ctx)
                        >
                            {move || if ctx.diag_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                            {dock_label}
                        </button>
                    </nav>
                })
            } else {
                None
            }}
            <ConfirmDialog request=ctx.diag_clear_confirm on_safe=on_safe on_danger=on_clear />
            <ConfirmDialog request=ctx.diag_leave_confirm on_safe=on_safe on_danger=on_leave />
        </main>
    }
}

#[component]
fn App() -> impl IntoView {
    let ctx = Ctx {
        screen: RwSignal::new(Screen::Hoy),
        loaded: RwSignal::new(false),
        today: RwSignal::new(TodayDto::default()),
        source: RwSignal::new(None),
        draft: RwSignal::new(Vec::new()),
        error: RwSignal::new(None),
        detail: RwSignal::new(None),
        form: RwSignal::new(SettingsForm::default()),
        body: RwSignal::new(BodyForm::blank(&bridge::today_local_ymd())),
        overview: RwSignal::new(PlanOverviewDto::default()),
        plan_note: RwSignal::new(None),
        saving: RwSignal::new(false),
        landing_id: RwSignal::new(None),
        request_seq: RwSignal::new(0),
        save_error: RwSignal::new(None),
        app_version: RwSignal::new(String::new()),
        update_check: RwSignal::new(None),
        update_dismissed: RwSignal::new(false),
        update_busy: RwSignal::new(false),
        update_status: RwSignal::new(None),
        update_failed: RwSignal::new(false),
        settings_check_busy: RwSignal::new(false),
        settings_update_msg: RwSignal::new(None),
        settings_update_error: RwSignal::new(None),
        routine_state: RwSignal::new(None),
        routine_form: RwSignal::new(RoutineForm::from_prefs(&RoutinePreferencesDto::default())),
        routine_busy: RwSignal::new(false),
        routine_saving: RwSignal::new(false),
        routine_draft: RwSignal::new(None),
        routine_day_tab: RwSignal::new(0),
        routine_error: RwSignal::new(None),
        routine_load_error: RwSignal::new(None),
        routine_log: RwSignal::new(None),
        routine_edits: RwSignal::new(HashMap::new()),
        routine_log_active: RwSignal::new(HashSet::new()),
        routine_log_pending: RwSignal::new(HashMap::new()),
        routine_log_load_error: RwSignal::new(None),
        bc_code: RwSignal::new(String::new()),
        bc_number: RwSignal::new(String::new()),
        bc_lookup: RwSignal::new(None),
        bc_busy: RwSignal::new(false),
        bc_error: RwSignal::new(None),
        bc_photo: RwSignal::new(None),
        bc_grams_text: RwSignal::new(String::new()),
        bc_choice: RwSignal::new(QuantityChoice::Other),
        bc_manual: RwSignal::new(ManualForm::default()),
        bc_manual_from: RwSignal::new(Screen::ProductoSinDatos),
        bc_label_partial: RwSignal::new(false),
        bc_delete_armed: RwSignal::new(false),
        bc_seq: RwSignal::new(0),
        bc_live: RwSignal::new(ScannerState::Idle),
        bc_scan_seq: RwSignal::new(0),
        bc_torch: RwSignal::new(false),
        bc_torch_available: RwSignal::new(false),
        #[cfg(feature = "dictation")]
        dictation_machine: RwSignal::new(DictationMachine::new()),
        #[cfg(feature = "dictation")]
        dictation_elapsed_ms: RwSignal::new(0),
        #[cfg(feature = "dictation")]
        dictation_transcribe_ms: RwSignal::new(0),
        #[cfg(feature = "dictation")]
        dictation_level: RwSignal::new(0.0),
        #[cfg(feature = "dictation")]
        dictation_error: RwSignal::new(None),
        #[cfg(feature = "dictation")]
        dictation_permission_denied: RwSignal::new(false),
        #[cfg(feature = "dictation")]
        dictation_confirm: RwSignal::new(None),
        #[cfg(feature = "dictation")]
        dictation_restore_cursor: RwSignal::new(None),
        dictation_text: RwSignal::new(String::new()),
        #[cfg(feature = "dictation")]
        dictation_selection: RwSignal::new((0, 0)),
        diag_saved: RwSignal::new(DiagSaved::default()),
        diag_form: RwSignal::new(DiagForm::from_saved(&DiagSaved::default())),
        diag_status: RwSignal::new(None),
        diag_now: RwSignal::new(0),
        diag_test_msg: RwSignal::new(None),
        diag_test_busy: RwSignal::new(false),
        diag_busy: RwSignal::new(false),
        diag_save_error: RwSignal::new(None),
        diag_clear_confirm: RwSignal::new(None),
        diag_leave_confirm: RwSignal::new(None),
        diag_poll_seq: RwSignal::new(0),
        announce: RwSignal::new(String::new()),
    };

    Effect::new(move |_| {
        let screen = ctx.screen.get();
        let loaded = ctx.loaded.get();
        let routine_draft = ctx.routine_draft.get().is_some();
        let title = if loaded {
            format!("{} · sôma", screen.title())
        } else {
            "Cargando… · sôma".to_string()
        };
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title(&title);
        }
        spawn_local(async move {
            for _ in 0..25 {
                sleep_ms(16).await;
                if ctx.screen.get_untracked() != screen
                    || ctx.loaded.get_untracked() != loaded
                    || ctx.routine_draft.get_untracked().is_some() != routine_draft
                {
                    return;
                }
                let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
                    return;
                };
                let Some(element) = doc.query_selector("main h1").ok().flatten() else {
                    continue;
                };
                if let Ok(heading) = element.dyn_into::<web_sys::HtmlElement>() {
                    let _ = heading.focus();
                }
                return;
            }
        });
    });

    Effect::new(move |_| {
        if ctx.screen.get() == Screen::Escanear {
            start_live_scan(ctx);
        } else {
            stop_live_scan(ctx);
        }
    });

    // Rastro de navegación (S20): un evento solo cuando la pantalla cambia de verdad.
    let last_nav: Rc<Cell<Option<Screen>>> = Rc::new(Cell::new(None));
    Effect::new(move |_| {
        let screen = ctx.screen.get();
        if last_nav.get() != Some(screen) {
            last_nav.set(Some(screen));
            bridge::telemetry_event_fire_and_forget(nav_event_draft(screen.nav_name()));
        }
    });

    // Errores de JavaScript y promesas rechazadas (S20), sin bloquear ni fallar.
    Effect::new(move |_| {
        let Some(window) = web_sys::window() else {
            return;
        };
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            let message = js_sys::Reflect::get(&ev, &JsValue::from_str("message"))
                .ok()
                .and_then(|v| v.as_string());
            let error_message = js_sys::Reflect::get(&ev, &JsValue::from_str("error"))
                .ok()
                .and_then(|error| {
                    js_sys::Reflect::get(&error, &JsValue::from_str("message")).ok()
                })
                .and_then(|v| v.as_string());
            let text = js_error_message(message.as_deref(), error_message.as_deref());
            bridge::telemetry_event_fire_and_forget(js_error_event_draft(&text));
        });
        let _ = window.add_event_listener_with_callback("error", on_error.as_ref().unchecked_ref());
        on_error.forget();
        let on_rejection =
            Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
                let reason = js_sys::Reflect::get(&ev, &JsValue::from_str("reason")).ok();
                let reason_message = reason
                    .as_ref()
                    .and_then(|reason| {
                        js_sys::Reflect::get(reason, &JsValue::from_str("message")).ok()
                    })
                    .and_then(|v| v.as_string());
                let reason_text = reason.as_ref().and_then(|reason| reason.as_string());
                let text = rejection_message(reason_message.as_deref(), reason_text.as_deref());
                bridge::telemetry_event_fire_and_forget(js_error_event_draft(&text));
            });
        let _ = window.add_event_listener_with_callback(
            "unhandledrejection",
            on_rejection.as_ref().unchecked_ref(),
        );
        on_rejection.forget();
    });

    // Diagnóstico (S20): estado al entrar y cada 5 s solo mientras la pantalla está visible.
    Effect::new(move |_| {
        let screen = ctx.screen.get();
        if screen == Screen::Diagnostico {
            let seq = ctx.diag_poll_seq.get_untracked() + 1;
            ctx.diag_poll_seq.set(seq);
            spawn_local(async move {
                refresh_diag_status(ctx).await;
                loop {
                    sleep_ms(5000).await;
                    if ctx.screen.get_untracked() != Screen::Diagnostico
                        || ctx.diag_poll_seq.get_untracked() != seq
                    {
                        break;
                    }
                    refresh_diag_status(ctx).await;
                }
            });
        } else if ctx.diag_poll_seq.get_untracked() != 0 {
            let seq = ctx.diag_poll_seq.get_untracked() + 1;
            ctx.diag_poll_seq.set(seq);
        }
    });

#[cfg(feature = "dictation")]
    Effect::new(move |_| {
        if ctx.screen.get() != Screen::Texto {
            let m = ctx.dictation_machine.get_untracked();
            if m.state != DictationState::Inactivo
                || ctx.dictation_permission_denied.get_untracked()
                || ctx.dictation_confirm.get_untracked().is_some()
            {
                abort_dictation(ctx);
            } else {
                release_dictation_capture();
            }
        }
    });

    Effect::new(move |_| {
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            let cb = Closure::<dyn FnMut()>::new(move || {
                let hidden = web_sys::window()
                    .and_then(|w| w.document())
                    .map(|d| d.hidden())
                    .unwrap_or(false);
                if hidden {
                    stop_live_scan(ctx);
                    #[cfg(feature = "dictation")]
                    {
                        let state = ctx.dictation_machine.get_untracked().state;
                        if state == DictationState::Solicitando || state.is_recording() {
                            ctx.dictation_confirm.set(None);
                            abort_dictation(ctx);
                            announce(ctx, DICTATION_ANNOUNCE_CANCELLED_BG);
                        }
                    }
                } else if ctx.screen.get_untracked() == Screen::Escanear {
                    start_live_scan(ctx);
                }
            });
            let _ = doc.add_event_listener_with_callback(
                "visibilitychange",
                cb.as_ref().unchecked_ref(),
            );
            cb.forget();
        }
    });

    spawn_local(async move {
        let date = bridge::today_local_ymd();
        match bridge::load_today(&date).await {
            Ok(today) => ctx.today.set(today),
            Err(_) => ctx.today.set(TodayDto {
                goal_kcal: 2000.0,
                remaining_kcal: 2000.0,
                ..Default::default()
            }),
        }
        if let Ok(overview) = bridge::load_plan_overview(&date).await {
            ctx.overview.set(overview);
        }
        fetch_routine_state(ctx).await;
        ctx.loaded.set(true);
    });

    spawn_local(async move {
        if let Ok(version) = bridge::app_version().await {
            ctx.app_version.set(version);
        }
        if let Ok(info) = bridge::check_update().await {
            ctx.app_version.set(info.current_version.clone());
            if info.available {
                ctx.update_check.set(Some(info));
            }
        }
    });

    view! {
        <div>
        {move || {
            if !ctx.loaded.get() {
                return view! { <main class="screen"><h1 class="visually-hidden" tabindex="-1">"Cargando…"</h1></main> }.into_any();
            }
            match ctx.screen.get() {
                Screen::Hoy => view! { <HoyView ctx=ctx /> }.into_any(),
                Screen::Texto => view! { <TextView ctx=ctx /> }.into_any(),
                Screen::Analizando => view! { <AnalyzingView ctx=ctx /> }.into_any(),
                Screen::SinRed => view! { <ErrorView ctx=ctx kind="network" /> }.into_any(),
                Screen::Api => view! { <ErrorView ctx=ctx kind="api" /> }.into_any(),
                Screen::Ilegible => view! { <ErrorView ctx=ctx kind="badResponse" /> }.into_any(),
                Screen::Revisar => view! { <ReviewView ctx=ctx /> }.into_any(),
                Screen::Detalle => view! { <DetailView ctx=ctx /> }.into_any(),
                Screen::Ajustes => view! { <SettingsView ctx=ctx /> }.into_any(),
                Screen::Plan => view! { <PlanView ctx=ctx /> }.into_any(),
                Screen::Progreso => view! { <ProgressView ctx=ctx /> }.into_any(),
                Screen::Rutina => view! { <RoutineView ctx=ctx /> }.into_any(),
                Screen::Escanear => view! { <ScanView ctx=ctx /> }.into_any(),
                Screen::ManualCodigo => view! { <ManualCodeView ctx=ctx /> }.into_any(),
                Screen::Buscando => view! { <SearchingView ctx=ctx /> }.into_any(),
                Screen::Producto => view! { <ProductView ctx=ctx /> }.into_any(),
                Screen::ProductoSinDatos => view! { <ProductMissingView ctx=ctx /> }.into_any(),
                Screen::Etiqueta => view! { <LabelReadingView ctx=ctx /> }.into_any(),
                Screen::Manual => view! { <ManualView ctx=ctx /> }.into_any(),
                Screen::Diagnostico => view! { <DiagnosticoView ctx=ctx /> }.into_any(),
            }
        }}
        <div id="live-region" class="visually-hidden" role="status" aria-live="polite" aria-atomic="true">
            {move || ctx.announce.get()}
        </div>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}
