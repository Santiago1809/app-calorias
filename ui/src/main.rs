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
    AnalyzeErrorDto, BackupPreviewDto, BackupSummaryDto, BarcodeLookupDto,
    BarcodeProductDto, CloudChangedEvent, CloudStatusDto, DayStatusDto, HistoryReportDto,
    LabelReadingDto, MealDto, MeasurementDto, NutrientsDto, PlanOverviewDto, ProfileDto,
    ModelOptionDto, ProviderSettingsDto, RoutineLogDto, RoutinePreferencesDto, RoutineRecordDto,
    RoutineStateDto, SaveItemPayload, SettingsDto, SttModelTestDto, TodayDto,
    UpdateCheckDto, WeightSeriesDto,
};
use dialog::{AddFoodDialog, AddFoodDialogCopy, ConfirmDialog, ConfirmDialogCopy};
use logic::{
    ConfirmReason, NavStack, NavState, PopDecision, RoutineGuard, RoutinePrefs, ScreenKind,
    adaptive_basis_line, adjusted_note, append_draft_items, breakdown_rows, can_start_back, chart_layout, choose_meal_photo, confirm_can_open, first_photo,
    confirm_copy as confirm_copy_for, confirm_request_is_valid, decide_popstate, detail_macros,
    equipment_label, error_code_line, error_copy_for,
    error_screen, gemini_error_overloaded, fmt_debit, fmt_decimal, fmt_number, fmt_plain, foods_summary, goal_headline,
    goal_progress_line, indicator_rows, items_caption, ledger_rows, macro_line, measurement_meta,
    needs_confirmation, newest_first, next_meal_foot, parse_decimal_text, parse_optional_decimal_text,
    parse_nav_stack,
    plan_error_field,
    birth_date_bounds, pace_help, plan_goal_summary, progress_weight_label, qualifier,
    remove_draft_item, retry_source, return_to_screen, review_hint, validate_birth_date,
    can_start_update, install_outcome_view, settings_update_status, short_date,
    should_show_update_card, signed_weight, source_from_photo, source_from_text, today_variant,
    history_average_label, history_chart_layout, history_day_reading,
    history_status_label, history_streak_label, HistoryChartDay, HistoryDayStatus,
    HISTORY_RANGES, WEIGHT_RANGES,
    exercise_dose_line_for_kind, exercise_has_weight, exercise_last_line, exercise_rest_line_for_kind,
    last_load_kg_for, carousel_card_aria_label, carousel_clamp_index,
    carousel_final_aria_label, carousel_image_alt, carousel_image_plan, carousel_index_for_day_change,
    carousel_index_from_scroll, carousel_step,
    level_label, normalize_exercise_name_ui, parse_kg_input, parse_routine_minutes,
    request_result_is_stale, routine_duration_changed, routine_duration_edit_text,
    merge_machine_names, normalize_machine_names, machine_found_status, machine_batch_note,
    MACHINE_ANALYZING_LABEL, MACHINE_EMPTY_RESULT, MACHINE_HELP, MACHINE_MAX_COUNT,
    MACHINE_MAX_PHOTOS,
    routine_duration_from_saved, routine_duration_select_custom, routine_duration_select_preset,
    RoutineDurationForm,
    routine_context_line, routine_day_is_today,
    routine_day_sublabel, routine_days_minutes_line, routine_dock_label, routine_draft_meta_line,
    routine_error_message, routine_guard, routine_log_error_message, routine_meta_line,
    routine_prefs_changed, routine_stats, routine_today_tab, set_chip_done, set_mask_for_count,
    toggle_set_mask, update_action_label, update_card_body,
    update_error_view, update_heading, validate_model, validate_routine_prefs, version_label,
    warmup_line,
    waist_summary_line, weekly_average_line, DraftItem, ErrorScreen, FoodSource, MealSource, Nutrients,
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
    amount_label, barcode_delete_error_message, barcode_save_error_message, can_start_barcode_action,
    decode_error_message, default_quantity, label_error_copy_for, label_is_incomplete,
    lookup_error_message, manual_field_error, parse_bc_amount, product_after_kcal,
    product_food_name, product_grams_note, product_origin_line, product_per100_kcal,
    product_per100_macros, quantity_options, scaled_product_nutrients, validate_barcode_input,
    validate_manual_product, ManualField, ManualFormValues, QuantityChoice, UnitKind,
    BARCODE_DEFAULT_GRAMS, BARCODE_JPEG_QUALITY, BARCODE_NUMBER_LABEL,
    BARCODE_NUMBER_TITLE, BARCODE_PHOTO_LABEL, BARCODE_PHOTO_SIDE, BARCODE_RETRY_LABEL,
    BARCODE_SCAN_TITLE, BARCODE_SEARCHING_BODY, BARCODE_SEARCHING_TITLE,
    BARCODE_SEARCH_LABEL, CAPTURE_BARCODE_LABEL, LABEL_PARTIAL_MESSAGE, LABEL_SCREEN_BODY,
    LABEL_SCREEN_TITLE, MANUAL_DELETE_LABEL, MANUAL_SAVE_LABEL,
    MANUAL_TITLE, PRODUCT_CORRECT_LABEL, PRODUCT_LABEL_READ_LABEL, PRODUCT_NOT_FOUND_BODY,
    PRODUCT_NOT_FOUND_TITLE, PRODUCT_REVIEW_LABEL, PRODUCT_WITHOUT_NUTRITION_BODY,
    PRODUCT_WITHOUT_NUTRITION_TITLE, PRODUCT_WRITE_LABEL,
    accept_scanned_code, choose_detect_method, classify_scan_error, can_send_frame, scan_hint,
    scanner_failure_message, scanner_step, DetectMethod, ScanCodeOutcome, ScannerEvent,
    ScannerFailReason, ScannerState, SCANNER_BARCODE_FORMATS, SCANNER_FRAME_JPEG_QUALITY,
    SCANNER_FRAME_SIDE, SCANNER_POLL_MS, SCANNER_TIMEOUT_MS, SCAN_TORCH_LABEL,
    exercise_reading_for_kind, is_http_source_url, ledger_reading, product_found_announcement,
    review_item_reading, review_item_reading_with_source, source_chip_label,
    routine_tab_reading, spoken_kcal, spoken_kg, MEAL_SAVED_ANNOUNCEMENT,
    SCANNER_CAMERA_OPEN_ANNOUNCEMENT, SCANNER_CODE_DETECTED_ANNOUNCEMENT,
    cancel_download_dialog_copy, clamp_progress_percent, delete_model_dialog_copy,
    dictation_has_model, download_gate, download_progress_label, format_seconds_from_ms,
    normalize_progress_pct, progress_bytes_for_model,
    sort_voice_models, voice_card_state, voice_settings_summary, DownloadGate,
    VoiceCardState, VoiceModel, DICTATION_GO_TO_VOICE_LABEL, DICTATION_NO_MODEL_MESSAGE,
    backup_photo_note, backup_period_label, backup_preview_meta, export_password_values,
    export_result_message, import_preview_line, import_result_summary, safety_location,
    cloud_check_answers_payload, cloud_check_answers_valid, cloud_consent_error,
    free_ai_consent_error,
    cloud_data_dialog_suffix, cloud_data_intro, cloud_finish_stack, cloud_is_linked,
    cloud_last_sync_label, cloud_leave_flow_stack, cloud_phrase_count_label,
    cloud_phrase_payload, cloud_phrase_ready, cloud_refresh_allowed, cloud_settings_subtitle,
    cloud_skipped_note, cloud_status_label,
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
    Foto,
    Ajustes,
    Plan,
    Progreso,
    Historial,
    Texto,
    Rutina,
    Escanear,
    ManualCodigo,
    Buscando,
    Producto,
    ProductoSinDatos,
    Etiqueta,
    Manual,
    Voz,
    VozPrueba,
    Datos,
    DatosImportar,
    Nube,
    NubeFrase,
    NubeComprobar,
    NubeEscribir,
    NubeActiva,
    IaGratis,
    Tutorial1,
    Tutorial2,
    Tutorial3,
    Tutorial4,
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
            Screen::Foto => "Foto de la comida",
            Screen::Ajustes => "Ajustes",
            Screen::Plan => "Mi plan",
            Screen::Progreso => "Progreso",
            Screen::Historial => "Historial",
            Screen::Rutina => "Rutina",
            Screen::Escanear => "Escanear código de barras",
            Screen::ManualCodigo => "Código de barras",
            Screen::Buscando => "Buscando producto",
            Screen::Producto | Screen::ProductoSinDatos => "Producto",
            Screen::Etiqueta => "Etiqueta nutricional",
            Screen::Manual => "Producto manual",
            Screen::Voz => "Dictado de voz",
            Screen::VozPrueba => "Probar modelo de voz",
            Screen::Datos => "Tus datos",
            Screen::DatosImportar => "Importar",
            Screen::Nube | Screen::NubeActiva => "Cuenta y nube",
            Screen::NubeFrase => "Tu frase",
            Screen::NubeComprobar => "Comprueba tu frase",
            Screen::NubeEscribir => "Escribe tu frase",
            Screen::IaGratis => "IA gratis de sôma",
            Screen::Tutorial1 | Screen::Tutorial2 | Screen::Tutorial3 | Screen::Tutorial4 => "Tutorial",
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
            Screen::Foto => "foto",
            Screen::Ajustes => "ajustes",
            Screen::Plan => "plan",
            Screen::Progreso => "progreso",
            Screen::Historial => "historial",
            Screen::Texto => "texto",
            Screen::Rutina => "rutina",
            Screen::Escanear => "escanear",
            Screen::ManualCodigo => "manual_codigo",
            Screen::Buscando => "buscando",
            Screen::Producto => "producto",
            Screen::ProductoSinDatos => "producto_sin_datos",
            Screen::Etiqueta => "etiqueta",
            Screen::Manual => "manual",
            Screen::Voz => "voz",
            Screen::VozPrueba => "voz_prueba",
            Screen::Datos => "datos",
            Screen::DatosImportar => "datos_importar",
            Screen::Nube => "nube",
            Screen::NubeFrase => "nube_frase",
            Screen::NubeComprobar => "nube_comprobar",
            Screen::NubeEscribir => "nube_escribir",
            Screen::NubeActiva => "nube_activa",
            Screen::IaGratis => "ia-gratis",
            Screen::Tutorial1 => "tutorial-1",
            Screen::Tutorial2 => "tutorial-2",
            Screen::Tutorial3 => "tutorial-3",
            Screen::Tutorial4 => "tutorial-4",
        }
    }

    /// Role in the S16 navigation stack. A catch-all keeps new screen variants
    /// stacked by default so concurrent additions only need a compile pass.
    fn kind(self) -> ScreenKind {
        match self {
            Screen::Hoy => ScreenKind::Root,
            Screen::Analizando
            | Screen::SinRed
            | Screen::Api
            | Screen::Ilegible
            | Screen::Buscando
            | Screen::Etiqueta => ScreenKind::Transient,
            _ => ScreenKind::Stacked,
        }
    }

    fn from_nav_name(name: &str) -> Option<Self> {
        Some(match name {
            "hoy" => Screen::Hoy,
            "analizando" => Screen::Analizando,
            "sin_red" => Screen::SinRed,
            "api" => Screen::Api,
            "ilegible" => Screen::Ilegible,
            "revisar" => Screen::Revisar,
            "detalle" => Screen::Detalle,
            "foto" => Screen::Foto,
            "ajustes" => Screen::Ajustes,
            "plan" => Screen::Plan,
            "progreso" => Screen::Progreso,
            "historial" => Screen::Historial,
            "texto" => Screen::Texto,
            "rutina" => Screen::Rutina,
            "escanear" => Screen::Escanear,
            "manual_codigo" => Screen::ManualCodigo,
            "buscando" => Screen::Buscando,
            "producto" => Screen::Producto,
            "producto_sin_datos" => Screen::ProductoSinDatos,
            "etiqueta" => Screen::Etiqueta,
            "manual" => Screen::Manual,
            "voz" => Screen::Voz,
            "voz_prueba" => Screen::VozPrueba,
            "datos" => Screen::Datos,
            "datos_importar" => Screen::DatosImportar,
            "nube" => Screen::Nube,
            "nube_frase" => Screen::NubeFrase,
            "nube_comprobar" => Screen::NubeComprobar,
            "nube_escribir" => Screen::NubeEscribir,
            "nube_activa" => Screen::NubeActiva,
            "ia-gratis" | "ia_gratis" => Screen::IaGratis,
            "tutorial-1" | "tutorial_1" => Screen::Tutorial1,
            "tutorial-2" | "tutorial_2" => Screen::Tutorial2,
            "tutorial-3" | "tutorial_3" => Screen::Tutorial3,
            "tutorial-4" | "tutorial_4" => Screen::Tutorial4,
            _ => return None,
        })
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

#[derive(Clone, Debug, PartialEq)]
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

fn validate_optional_measures(
    waist: Option<f64>,
    neck: Option<f64>,
    hip: Option<f64>,
) -> Result<(), (Field, String)> {
    if let Some(neck) = neck {
        if !(20.0..=100.0).contains(&neck) {
            return Err((Field::Neck, "El cuello debe estar entre 20 y 100 cm.".into()));
        }
        if let Some(waist) = waist
            && neck >= waist
        {
            return Err((Field::Neck, "El cuello debe ser menor que la cintura.".into()));
        }
    }
    if let Some(hip) = hip
        && !(50.0..=250.0).contains(&hip)
    {
        return Err((Field::Hip, "La cadera debe estar entre 50 y 250 cm.".into()));
    }
    Ok(())
}

fn plan_payloads(f: &BodyForm, today: &str) -> Result<(ProfileDto, MeasurementDto), (Field, String)> {
    validate_birth_date(&f.birth, today).map_err(|msg| (Field::Birth, msg.to_string()))?;
    let height = required_number(&f.height, Field::Height, "Escribe tu estatura.")?;
    let weight = required_number(&f.weight, Field::Weight, "Escribe tu peso.")?;
    let waist = optional_number(&f.waist, Field::Waist)?;
    let neck = optional_number(&f.neck, Field::Neck)?;
    let hip = optional_number(&f.hip, Field::Hip)?;
    validate_optional_measures(waist, neck, hip)?;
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
    let waist = optional_number(&f.waist, Field::Waist)?;
    let neck = optional_number(&f.neck, Field::Neck)?;
    let hip = optional_number(&f.hip, Field::Hip)?;
    validate_optional_measures(waist, neck, hip)?;
    Ok(MeasurementDto {
        date: f.date.trim().to_string(),
        weight_kg: weight,
        waist_cm: waist,
        neck_cm: neck,
        hip_cm: hip,
    })
}

#[derive(Clone, Debug, PartialEq)]
struct ProviderForm {
    provider: String,
    label: String,
    api_key: String,
    has_api_key: bool,
    model: String,
    models: Vec<ModelOptionDto>,
    model_notice: Option<String>,
    web_research_supported: bool,
}

impl ProviderForm {
    fn from_dto(dto: ProviderSettingsDto) -> Self {
        Self {
            provider: dto.provider,
            label: dto.label,
            api_key: String::new(),
            has_api_key: dto.has_api_key,
            model: dto.model,
            models: dto.models,
            model_notice: dto.model_notice,
            web_research_supported: dto.web_research_supported,
        }
    }
}

fn default_provider_forms() -> Vec<ProviderForm> {
    vec![
        ProviderForm {
            provider: "gemini".into(),
            label: "Gemini".into(),
            api_key: String::new(),
            has_api_key: false,
            model: "gemini-3.5-flash-lite".into(),
            models: Vec::new(),
            model_notice: None,
            web_research_supported: true,
        },
        ProviderForm {
            provider: "openai".into(),
            label: "OpenAI".into(),
            api_key: String::new(),
            has_api_key: false,
            model: "gpt-6-luna".into(),
            models: Vec::new(),
            model_notice: None,
            web_research_supported: false,
        },
        ProviderForm {
            provider: "anthropic".into(),
            label: "Anthropic".into(),
            api_key: String::new(),
            has_api_key: false,
            model: "claude-sonnet-5-5".into(),
            models: Vec::new(),
            model_notice: None,
            web_research_supported: false,
        },
    ]
}

fn current_provider_index(form: &SettingsForm) -> usize {
    form.providers
        .iter()
        .position(|entry| entry.provider == form.provider)
        .unwrap_or(0)
}

fn settings_form_from_dto(dto: SettingsDto) -> SettingsForm {
    let provider = if dto.provider.trim().is_empty() {
        "gemini".to_string()
    } else {
        dto.provider.clone()
    };
    let mut providers: Vec<ProviderForm> = dto
        .providers
        .into_iter()
        .map(ProviderForm::from_dto)
        .collect();
    if providers.is_empty() {
        providers = default_provider_forms();
        let idx = providers
            .iter()
            .position(|entry| entry.provider == provider)
            .unwrap_or(0);
        providers[idx].has_api_key = dto.has_api_key;
        if !dto.model.is_empty() {
            providers[idx].model = dto.model.clone();
        }
        providers[idx].models = dto.models.clone();
        providers[idx].model_notice = dto.model_notice.clone();
        providers[idx].web_research_supported = dto.web_research_supported;
    }
    let provider = if providers
        .iter()
        .any(|entry| entry.provider == provider)
    {
        provider
    } else {
        providers[0].provider.clone()
    };
    SettingsForm {
        provider,
        providers,
        adaptive: dto.adaptive,
        web_research: dto.web_research,
        reveal: false,
        model_error: None,
    }
}

#[derive(Clone, Debug, PartialEq)]
struct SettingsForm {
    provider: String,
    providers: Vec<ProviderForm>,
    adaptive: bool,
    web_research: bool,
    reveal: bool,
    model_error: Option<String>,
}

impl Default for SettingsForm {
    fn default() -> Self {
        Self {
            provider: "gemini".into(),
            providers: default_provider_forms(),
            adaptive: false,
            web_research: true,
            reveal: false,
            model_error: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct ManualForm {
    name: String,
    kcal: String,
    serving: String,
    protein: String,
    carbs: String,
    fat: String,
    unit: UnitKind,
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
            unit: UnitKind::parse(&product.unit),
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
            unit: if reading.unit.trim().is_empty() {
                product.map(|p| UnitKind::parse(&p.unit)).unwrap_or_default()
            } else {
                UnitKind::parse(&reading.unit)
            },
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
struct CloudUi {
    status: RwSignal<Option<CloudStatusDto>>,
    words: RwSignal<Vec<String>>,
    check_positions: RwSignal<Vec<usize>>,
    answers: RwSignal<[String; 3]>,
    phrase_input: RwSignal<String>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    seq: RwSignal<u64>,
    sync_busy: RwSignal<bool>,
    status_seq: RwSignal<u64>,
}

impl CloudUi {
    fn new() -> Self {
        Self {
            status: RwSignal::new(None),
            words: RwSignal::new(Vec::new()),
            check_positions: RwSignal::new(Vec::new()),
            answers: RwSignal::new([String::new(), String::new(), String::new()]),
            phrase_input: RwSignal::new(String::new()),
            busy: RwSignal::new(false),
            error: RwSignal::new(None),
            seq: RwSignal::new(0),
            sync_busy: RwSignal::new(false),
            status_seq: RwSignal::new(0),
        }
    }
}

#[derive(Clone, Copy)]
struct FreeAiUi {
    available: RwSignal<bool>,
    active: RwSignal<bool>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    seq: RwSignal<u64>,
}

impl FreeAiUi {
    fn new() -> Self {
        Self {
            available: RwSignal::new(false),
            active: RwSignal::new(false),
            busy: RwSignal::new(false),
            error: RwSignal::new(None),
            seq: RwSignal::new(0),
        }
    }
}

#[derive(Clone, Copy)]
struct Ctx {
    screen: RwSignal<Screen>,
    nav_stack: RwSignal<NavStack<Screen>>,
    nav_epoch: RwSignal<u64>,
    nav_history_pending: RwSignal<bool>,
    nav_restoring: RwSignal<bool>,
    nav_bypass_confirm: RwSignal<bool>,
    nav_resetting: RwSignal<bool>,
    nav_settle_replace: RwSignal<Option<NavStack<Screen>>>,
    cloud: CloudUi,
    free_ai: FreeAiUi,
    tutorial_ready: RwSignal<bool>,
    tutorial_key: RwSignal<String>,
    tutorial_reveal: RwSignal<bool>,
    tutorial_busy: RwSignal<bool>,
    tutorial_error: RwSignal<Option<String>>,
    tutorial_seq: RwSignal<u64>,
    confirm_copy: RwSignal<Option<ConfirmDialogCopy>>,
    confirm_meta: RwSignal<Option<ConfirmMeta>>,
    confirm_guard: RwSignal<bool>,
    manual_initial: RwSignal<ManualForm>,
    body_initial: RwSignal<BodyForm>,
    form_initial: RwSignal<SettingsForm>,
    update_seq: RwSignal<u64>,
    routine_gen_seq: RwSignal<u64>,
    machine_busy: RwSignal<bool>,
    machine_seq: RwSignal<u64>,
    machine_count: RwSignal<usize>,
    machine_error: RwSignal<Option<AnalyzeErrorDto>>,
    machine_status: RwSignal<Option<String>>,
    machine_notice: RwSignal<Option<String>>,
    machine_retry_photos: RwSignal<Vec<String>>,
    loaded: RwSignal<bool>,
    today: RwSignal<TodayDto>,
    source: RwSignal<Option<MealSource>>,
    draft: RwSignal<Vec<DraftItem>>,
    adding: RwSignal<bool>,
    meal_photo: RwSignal<Option<String>>,
    product_photo: RwSignal<Option<String>>,
    meal_texts: RwSignal<Vec<String>>,
    add_dialog: RwSignal<Option<AddFoodDialogCopy>>,
    auto_dictate: RwSignal<bool>,
    error: RwSignal<Option<AnalyzeErrorDto>>,
    detail: RwSignal<Option<MealDto>>,
    photo_busy: RwSignal<bool>,
    photo_message: RwSignal<Option<String>>,
    photo_error: RwSignal<Option<String>>,
    form: RwSignal<SettingsForm>,
    body: RwSignal<BodyForm>,
    overview: RwSignal<PlanOverviewDto>,
    history: RwSignal<Option<HistoryReportDto>>,
    history_range: RwSignal<String>,
    history_seq: RwSignal<u64>,
    weight_series: RwSignal<Option<WeightSeriesDto>>,
    weight_range: RwSignal<String>,
    weight_seq: RwSignal<u64>,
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
    settings_models_busy: RwSignal<bool>,
    settings_models_msg: RwSignal<Option<String>>,
    settings_models_error: RwSignal<Option<String>>,
    settings_key_confirm: RwSignal<Option<ConfirmDialogCopy>>,
    settings_key_target: RwSignal<Option<String>>,
    settings_key_error: RwSignal<Option<String>>,
    routine_state: RwSignal<Option<RoutineStateDto>>,
    routine_form: RwSignal<RoutineForm>,
    routine_busy: RwSignal<bool>,
    routine_saving: RwSignal<bool>,
    routine_draft: RwSignal<Option<RoutineDraft>>,
    routine_day_tab: RwSignal<usize>,
    routine_card_index: RwSignal<usize>,
    routine_scroll_target: RwSignal<Option<usize>>,
    routine_images: RwSignal<HashMap<(String, u8), ExerciseImageEntry>>,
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
    bc_label_partial: RwSignal<bool>,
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
    voz_models: RwSignal<Vec<VoiceModel>>,
    voz_progress: RwSignal<HashMap<String, (u64, u64)>>,
    voz_errors: RwSignal<HashMap<String, String>>,
    voz_list_error: RwSignal<Option<String>>,
    voz_confirm: RwSignal<Option<ConfirmDialogCopy>>,
    voz_confirm_action: RwSignal<Option<VozConfirmAction>>,
    voz_test_model: RwSignal<Option<(String, String)>>,
    voz_test_result: RwSignal<Option<SttModelTestDto>>,
    voz_dictation_blocked: RwSignal<bool>,
    voz_return: RwSignal<Screen>,
    backup_summary: RwSignal<Option<BackupSummaryDto>>,
    backup_include_photos: RwSignal<bool>,
    backup_use_password: RwSignal<bool>,
    backup_password: RwSignal<String>,
    backup_password_confirm: RwSignal<String>,
    backup_busy: RwSignal<bool>,
    backup_message: RwSignal<Option<String>>,
    backup_error: RwSignal<Option<String>>,
    import_path: RwSignal<Option<String>>,
    import_password: RwSignal<String>,
    import_preview: RwSignal<Option<BackupPreviewDto>>,
    import_busy: RwSignal<bool>,
    import_error: RwSignal<Option<String>>,
    announce: RwSignal<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum VozConfirmAction {
    CancelDownload(String),
    Delete(String),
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

#[derive(Clone, Debug, PartialEq)]
enum ExerciseImageEntry {
    Loading,
    Ready(String),
    Failed,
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
    duration: RoutineDurationForm,
    equipment: String,
    limitations: String,
    machines: Vec<String>,
    session_error: Option<String>,
    error: Option<String>,
}

impl RoutineForm {
    fn from_prefs(prefs: &RoutinePreferencesDto) -> Self {
        Self {
            days_per_week: prefs.days_per_week,
            level: prefs.level.clone(),
            duration: routine_duration_from_saved(prefs.session_minutes),
            equipment: prefs.equipment.clone(),
            limitations: prefs.limitations.clone().unwrap_or_default(),
            machines: normalize_machine_names(&prefs.machines),
            session_error: None,
            error: None,
        }
    }

    fn to_prefs(&self) -> RoutinePrefs {
        RoutinePrefs {
            days_per_week: self.days_per_week,
            level: self.level.clone(),
            session_minutes: self.duration.minutes,
            equipment: self.equipment.clone(),
            limitations: if self.limitations.trim().is_empty() {
                None
            } else {
                Some(self.limitations.clone())
            },
            machines: normalize_machine_names(&self.machines),
        }
    }

    fn to_dto(&self, prefs: &RoutinePrefs) -> RoutinePreferencesDto {
        RoutinePreferencesDto {
            days_per_week: prefs.days_per_week,
            level: prefs.level.clone(),
            session_minutes: prefs.session_minutes,
            equipment: prefs.equipment.clone(),
            limitations: prefs.limitations.clone(),
            machines: prefs.machines.clone(),
        }
    }
}

fn run_update(ctx: Ctx) {
    if !can_start_update(ctx.update_busy.get_untracked()) {
        return;
    }
    let seq = ctx.update_seq.get_untracked().wrapping_add(1);
    ctx.update_seq.set(seq);
    ctx.update_busy.set(true);
    ctx.update_failed.set(false);
    ctx.update_status.set(Some(UPDATE_DOWNLOADING_LABEL.to_string()));
    spawn_local(async move {
        let result = bridge::download_update().await;
        if request_result_is_stale(seq, ctx.update_seq.get_untracked()) {
            return;
        }
        match result {
            Ok(path) => {
                ctx.update_status.set(Some(UPDATE_OPENING_MESSAGE.to_string()));
                match bridge::install_update(&path).await {
                    Ok(outcome) => {
                        if request_result_is_stale(seq, ctx.update_seq.get_untracked()) {
                            return;
                        }
                        let (failed, status) = install_outcome_view(outcome.needs_permission);
                        ctx.update_failed.set(failed);
                        ctx.update_status.set(Some(status.to_string()));
                    }
                    Err(message) => {
                        if request_result_is_stale(seq, ctx.update_seq.get_untracked()) {
                            return;
                        }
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

fn request_cancel_update(ctx: Ctx) {
    if !ctx.update_busy.get_untracked() {
        return;
    }
    open_confirm(
        ctx,
        ConfirmReason::CancelUpdateDownload,
        ConfirmAction::CancelUpdateDownload,
    );
}

fn cancel_update_download(ctx: Ctx) {
    let seq = ctx.update_seq.get_untracked().wrapping_add(1);
    ctx.update_seq.set(seq);
    ctx.update_busy.set(false);
    ctx.update_failed.set(false);
    ctx.update_status.set(Some("Descarga cancelada.".to_string()));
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
                    <p class="update-notes" style="white-space: pre-line">{move || ctx.update_check.with(|c| c.as_ref().map(|i| update_card_body(i.notes.as_deref(), i.size_bytes)).unwrap_or_default())}</p>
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
                {move || ctx.update_busy.get().then(|| view! {
                    <button
                        class="btn btn-secondary"
                        type="button"
                        on:click=move |_| request_cancel_update(ctx)
                    >"Cancelar descarga"</button>
                })}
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
            if tutorial_step_of(ctx.screen.get()).is_some() {
                return None;
            }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmAction {
    LeaveScreen(ConfirmReason),
    DeleteMeal,
    DeleteSavedProduct,
    CancelUpdateDownload,
    CancelRoutineGenerationStay,
    RemoveAllMachines,
    RemoveDraftItem(usize),
    CloudSignOut,
    CloudDeleteAccount,
    FreeAiDeactivate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ConfirmMeta {
    action: ConfirmAction,
    opened_on: Screen,
    epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavOp {
    Push(Screen),
    Replace(Screen),
    ReturnToReview,
    ResetToHome,
    ResetToScan,
}

const ADD_PHOTO_UNREADABLE: &str = "No pude leer esa foto. Prueba con otra.";
const ADD_NEEDS_KEY: &str = "Para añadir con foto, texto o voz necesitas tu clave de IA. Guarda esta comida y configúrala en Ajustes.";

fn is_add_flow_screen(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::Analizando
            | Screen::SinRed
            | Screen::Api
            | Screen::Ilegible
            | Screen::Texto
            | Screen::Escanear
            | Screen::ManualCodigo
            | Screen::Buscando
            | Screen::Producto
            | Screen::ProductoSinDatos
            | Screen::Etiqueta
            | Screen::Manual
    )
}

/// Drops the in-progress "add another food" attempt without touching the
/// already-reviewed items or the meal photo/texts.
fn clear_add_attempt(ctx: Ctx) {
    next_request(ctx);
    reset_barcode_flow(ctx);
    ctx.source.set(None);
    ctx.error.set(None);
    ctx.save_error.set(None);
    ctx.dictation_text.set(String::new());
    ctx.auto_dictate.set(false);
    #[cfg(feature = "dictation")]
    {
        abort_dictation(ctx);
        ctx.dictation_confirm.set(None);
    }
    ctx.adding.set(false);
}

/// Clears everything tied to the current meal draft, including add mode (S40 i).
fn reset_meal_state(ctx: Ctx) {
    ctx.draft.set(vec![]);
    ctx.meal_photo.set(None);
    ctx.product_photo.set(None);
    ctx.meal_texts.set(vec![]);
    ctx.auto_dictate.set(false);
    clear_add_attempt(ctx);
    ctx.save_error.set(None);
}

fn nav_encode(stack: &NavStack<Screen>) -> String {
    stack
        .entries()
        .iter()
        .map(|screen| screen.nav_name())
        .collect::<Vec<_>>()
        .join("|")
}

fn nav_parse(raw: Option<&str>) -> NavStack<Screen> {
    parse_nav_stack(raw, Screen::from_nav_name, Screen::Hoy)
}

fn history_push_state(stack: &NavStack<Screen>) {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let state = JsValue::from_str(&nav_encode(stack));
        let _ = history.push_state_with_url(&state, "", None);
    }
}

fn history_replace_state(stack: &NavStack<Screen>) {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let state = JsValue::from_str(&nav_encode(stack));
        let _ = history.replace_state_with_url(&state, "", None);
    }
}

fn restore_current_history(stack: &NavStack<Screen>) -> bool {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok())
        && history.forward().ok().is_some()
    {
        return true;
    }
    history_push_state(stack);
    false
}

fn apply_screen(ctx: Ctx, screen: Screen) {
    if screen == Screen::Revisar && ctx.adding.get_untracked() {
        clear_add_attempt(ctx);
    }
    if screen != Screen::Rutina && ctx.machine_busy.get_untracked() {
        cancel_machine_analysis(ctx);
    }
    let next_epoch = ctx.nav_epoch.get_untracked().wrapping_add(1);
    ctx.nav_epoch.set(next_epoch);
    if let Some(meta) = ctx.confirm_meta.get_untracked()
        && !confirm_request_is_valid(
            meta.opened_on.nav_name(),
            screen.nav_name(),
            meta.epoch,
            next_epoch,
        )
    {
        ctx.confirm_copy.set(None);
        ctx.confirm_meta.set(None);
        if ctx.confirm_guard.get_untracked() {
            ctx.confirm_guard.set(false);
            if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
                let _ = history.back();
            }
        }
    }
    if ctx.screen.get_untracked() != screen {
        ctx.screen.set(screen);
    }
}

/// The single navigation entry point for every screen change (S16).
fn nav(ctx: Ctx, op: NavOp) {
    match op {
        NavOp::Push(screen) => {
            if screen == Screen::Hoy {
                nav(ctx, NavOp::ResetToHome);
                return;
            }
            let mut stack = ctx.nav_stack.get_untracked();
            if stack.current() == screen {
                return;
            }
            // While adding, keep exactly one working screen above the existing
            // Revisar so back/history never creates a second Revisar (S40 c).
            let collapse = ctx.adding.get_untracked()
                && stack.current() != Screen::Revisar
                && is_add_flow_screen(stack.current())
                && is_add_flow_screen(screen);
            if collapse {
                stack.replace(screen);
                ctx.nav_stack.set(stack.clone());
                history_replace_state(&stack);
                apply_screen(ctx, stack.current());
                return;
            }
            let new_entry = stack.push(screen);
            ctx.nav_stack.set(stack.clone());
            if new_entry {
                history_push_state(&stack);
            } else {
                history_replace_state(&stack);
            }
            apply_screen(ctx, stack.current());
        }
        NavOp::Replace(screen) => {
            if screen == Screen::Hoy {
                nav(ctx, NavOp::ResetToHome);
                return;
            }
            let mut stack = ctx.nav_stack.get_untracked();
            if stack.depth() <= 1 {
                nav(ctx, NavOp::Push(screen));
                return;
            }
            stack.replace(screen);
            ctx.nav_stack.set(stack.clone());
            history_replace_state(&stack);
            apply_screen(ctx, stack.current());
        }
        NavOp::ReturnToReview => {
            let Some((stack, popped)) =
                return_to_screen(&ctx.nav_stack.get_untracked(), Screen::Revisar)
            else {
                nav(ctx, NavOp::ResetToHome);
                return;
            };
            ctx.nav_stack.set(stack.clone());
            ctx.nav_history_pending.set(false);
            ctx.nav_bypass_confirm.set(false);
            apply_screen(ctx, Screen::Revisar);
            if popped > 0 {
                ctx.nav_resetting.set(true);
                if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
                    let _ = history.go_with_delta(-(popped as i32));
                }
            } else {
                ctx.nav_resetting.set(false);
                history_replace_state(&stack);
            }
        }
        NavOp::ResetToScan => {
            let depth = ctx.nav_stack.get_untracked().depth();
            let mut stack = ctx.nav_stack.get_untracked();
            stack.reset(Screen::Hoy);
            stack.push(Screen::Escanear);
            ctx.nav_stack.set(stack.clone());
            ctx.nav_history_pending.set(false);
            ctx.nav_bypass_confirm.set(false);
            apply_screen(ctx, Screen::Escanear);
            if depth > 2 {
                ctx.nav_resetting.set(true);
                if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
                    let _ = history.go_with_delta(-((depth - 2) as i32));
                }
            } else if depth == 1 {
                ctx.nav_resetting.set(false);
                history_push_state(&stack);
            } else {
                ctx.nav_resetting.set(false);
                history_replace_state(&stack);
            }
        }
        NavOp::ResetToHome => {
            let depth = ctx.nav_stack.get_untracked().depth();
            let mut stack = ctx.nav_stack.get_untracked();
            stack.reset(Screen::Hoy);
            ctx.nav_stack.set(stack.clone());
            ctx.nav_history_pending.set(false);
            ctx.nav_bypass_confirm.set(false);
            apply_screen(ctx, Screen::Hoy);
            if depth > 1 {
                ctx.nav_resetting.set(true);
                if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
                    let _ = history.go_with_delta(-((depth - 1) as i32));
                }
            } else {
                ctx.nav_resetting.set(false);
                history_replace_state(&stack);
            }
        }
    }
}

fn perform_back(ctx: Ctx) {
    let stack = ctx.nav_stack.get_untracked();
    if stack.is_root() || !can_start_back(ctx.nav_history_pending.get_untracked()) {
        return;
    }
    ctx.nav_history_pending.set(true);
    ctx.nav_bypass_confirm.set(true);
    let went_back = web_sys::window()
        .and_then(|w| w.history().ok())
        .and_then(|history| history.back().ok())
        .is_some();
    if !went_back {
        ctx.nav_history_pending.set(false);
        ctx.nav_bypass_confirm.set(false);
        let mut fallback = stack;
        if fallback.pop().is_some() {
            ctx.nav_stack.set(fallback.clone());
            history_replace_state(&fallback);
            apply_screen(ctx, fallback.current());
        }
    }
}

fn body_form_dirty(initial: &BodyForm, current: &BodyForm) -> bool {
    initial.sex != current.sex
        || initial.birth != current.birth
        || initial.height != current.height
        || initial.weight != current.weight
        || initial.waist != current.waist
        || initial.neck != current.neck
        || initial.hip != current.hip
        || initial.target != current.target
        || initial.activity != current.activity
        || initial.goal != current.goal
        || initial.pace != current.pace
        || initial.date != current.date
}

fn provider_form_dirty(initial: &ProviderForm, current: &ProviderForm) -> bool {
    initial.provider != current.provider
        || initial.api_key != current.api_key
        || initial.has_api_key != current.has_api_key
        || initial.model != current.model
}

fn settings_form_dirty(initial: &SettingsForm, current: &SettingsForm) -> bool {
    initial.provider != current.provider
        || initial.providers.len() != current.providers.len()
        || initial
            .providers
            .iter()
            .zip(current.providers.iter())
            .any(|(a, b)| provider_form_dirty(a, b))
        || initial.adaptive != current.adaptive
        || initial.web_research != current.web_research
}

fn manual_form_dirty(initial: &ManualForm, current: &ManualForm) -> bool {
    initial.name != current.name
        || initial.kcal != current.kcal
        || initial.serving != current.serving
        || initial.protein != current.protein
        || initial.carbs != current.carbs
        || initial.fat != current.fat
        || initial.unit != current.unit
        || initial.brand != current.brand
}

fn routine_prefs_dirty(ctx: Ctx) -> bool {
    let Some(state) = ctx.routine_state.get_untracked() else {
        return false;
    };
    let generated = RoutinePrefs {
        days_per_week: state.preferences.days_per_week,
        level: state.preferences.level.clone(),
        session_minutes: state.preferences.session_minutes,
        equipment: state.preferences.equipment.clone(),
        limitations: state.preferences.limitations.clone(),
        machines: state.preferences.machines.clone(),
    };
    let form = ctx.routine_form.get_untracked();
    routine_prefs_changed(&generated, &form.to_prefs())
        || routine_duration_changed(state.preferences.session_minutes, &form.duration)
}

#[cfg(feature = "dictation")]
fn dictation_is_busy(ctx: Ctx) -> bool {
    ctx.dictation_machine.get_untracked().state.is_busy()
}

#[cfg(not(feature = "dictation"))]
fn dictation_is_busy(_ctx: Ctx) -> bool {
    false
}

fn nav_state_for(ctx: Ctx, screen: Screen) -> NavState {
    let dirty = match screen {
        Screen::Revisar => true,
        Screen::Manual => manual_form_dirty(
            &ctx.manual_initial.get_untracked(),
            &ctx.bc_manual.get_untracked(),
        ),
        Screen::Plan | Screen::Progreso => body_form_dirty(
            &ctx.body_initial.get_untracked(),
            &ctx.body.get_untracked(),
        ),
        Screen::Ajustes => settings_form_dirty(
            &ctx.form_initial.get_untracked(),
            &ctx.form.get_untracked(),
        ),
        Screen::Rutina => {
            ctx.routine_draft.get_untracked().is_some()
                || ctx.routine_busy.get_untracked()
                || routine_prefs_dirty(ctx)
        }
        Screen::Texto => {
            !ctx.dictation_text.get_untracked().trim().is_empty() || dictation_is_busy(ctx)
        }
        Screen::NubeFrase | Screen::NubeComprobar | Screen::NubeEscribir => true,
        _ => false,
    };
    NavState {
        dirty,
        source_is_text: ctx
            .source
            .get_untracked()
            .as_ref()
            .is_some_and(MealSource::is_text),
    }
}

fn nav_leave_reason(ctx: Ctx, screen: Screen) -> ConfirmReason {
    if ctx.adding.get_untracked() && is_add_flow_screen(screen) {
        return ConfirmReason::CancelAdd;
    }
    match screen {
        Screen::Analizando | Screen::SinRed | Screen::Api | Screen::Ilegible => {
            if ctx
                .source
                .get_untracked()
                .as_ref()
                .is_some_and(MealSource::is_text)
            {
                ConfirmReason::CancelAnalysisText
            } else {
                ConfirmReason::CancelAnalysisPhoto
            }
        }
        Screen::Buscando => ConfirmReason::CancelLookup,
        Screen::Etiqueta => ConfirmReason::CancelLabel,
        Screen::Revisar => ConfirmReason::DiscardReview,
        Screen::Manual => ConfirmReason::DiscardManual,
        Screen::Plan => ConfirmReason::DiscardPlan,
        Screen::Progreso => ConfirmReason::DiscardMeasurements,
        Screen::Ajustes => ConfirmReason::DiscardSettings,
        Screen::Rutina => {
            if ctx.routine_draft.get_untracked().is_some() || !ctx.routine_busy.get_untracked() {
                ConfirmReason::DiscardRoutineDraft
            } else {
                ConfirmReason::CancelRoutineGeneration
            }
        }
        Screen::Texto => ConfirmReason::DiscardText,
        Screen::NubeFrase | Screen::NubeComprobar | Screen::NubeEscribir => {
            ConfirmReason::CloudLeaveSetup
        }
        _ => ConfirmReason::DiscardText,
    }
}

fn close_confirm(ctx: Ctx) {
    ctx.confirm_copy.set(None);
    ctx.confirm_meta.set(None);
}

fn open_confirm(ctx: Ctx, reason: ConfirmReason, action: ConfirmAction) {
    if !confirm_can_open(ctx.confirm_meta.get_untracked().is_some()) {
        return;
    }
    let copy = confirm_copy_for(reason);
    ctx.confirm_copy.set(Some(ConfirmDialogCopy::new(
        copy.title,
        copy.body,
        copy.safe_label,
        copy.danger_label,
    )));
    ctx.confirm_meta.set(Some(ConfirmMeta {
        action,
        opened_on: ctx.screen.get_untracked(),
        epoch: ctx.nav_epoch.get_untracked(),
    }));
    if ctx.nav_stack.get_untracked().depth() == 1 {
        history_push_state(&ctx.nav_stack.get_untracked());
        ctx.confirm_guard.set(true);
    }
}

fn dismiss_confirm_safe(ctx: Ctx) {
    close_confirm(ctx);
    if ctx.confirm_guard.get_untracked() {
        ctx.confirm_guard.set(false);
        if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = history.back();
        }
    }
}

fn request_leave_confirm(ctx: Ctx) {
    let screen = ctx.screen.get_untracked();
    let reason = nav_leave_reason(ctx, screen);
    open_confirm(ctx, reason, ConfirmAction::LeaveScreen(reason));
}

fn request_back(ctx: Ctx) {
    if ctx.confirm_meta.get_untracked().is_some() {
        dismiss_confirm_safe(ctx);
        return;
    }
    let screen = ctx.screen.get_untracked();
    let state = nav_state_for(ctx, screen);
    if needs_confirmation(screen.kind(), state) {
        request_leave_confirm(ctx);
    } else {
        perform_back(ctx);
    }
}

fn cancel_routine_generation(ctx: Ctx) {
    let seq = ctx.routine_gen_seq.get_untracked().wrapping_add(1);
    ctx.routine_gen_seq.set(seq);
    ctx.routine_busy.set(false);
    ctx.routine_error.set(None);
}

fn apply_leave_confirmation(ctx: Ctx, reason: ConfirmReason) {
    match reason {
        ConfirmReason::DiscardReview => {
            reset_meal_state(ctx);
            nav(ctx, NavOp::ResetToHome);
            return;
        }
        ConfirmReason::CancelAdd => {
            clear_add_attempt(ctx);
            nav(ctx, NavOp::ReturnToReview);
            return;
        }
        ConfirmReason::CancelAnalysisPhoto | ConfirmReason::CancelAnalysisText => {
            next_request(ctx);
            ctx.source.set(None);
            ctx.error.set(None);
        }
        ConfirmReason::CancelLookup => {
            reset_barcode_flow(ctx);
        }
        ConfirmReason::CancelLabel => {
            next_bc_seq(ctx);
            ctx.bc_busy.set(false);
            ctx.bc_error.set(None);
            ctx.bc_photo.set(None);
        }
        ConfirmReason::DiscardManual => {
            ctx.bc_manual.set(ctx.manual_initial.get_untracked());
        }
        ConfirmReason::DiscardPlan | ConfirmReason::DiscardMeasurements => {
            ctx.body.set(ctx.body_initial.get_untracked());
        }
        ConfirmReason::DiscardSettings => {
            ctx.form.set(ctx.form_initial.get_untracked());
        }
        ConfirmReason::DiscardText => {
            ctx.dictation_text.set(String::new());
            ctx.source.set(None);
            ctx.error.set(None);
            #[cfg(feature = "dictation")]
            {
                abort_dictation(ctx);
                ctx.dictation_confirm.set(None);
            }
        }
        ConfirmReason::DiscardRoutineDraft => {
            discard_routine_draft(ctx);
        }
        ConfirmReason::CancelRoutineGeneration => {
            cancel_routine_generation(ctx);
        }
        ConfirmReason::CloudLeaveSetup => {
            cloud_leave_flow(ctx, true);
            return;
        }
        ConfirmReason::CloudSignOut
        | ConfirmReason::CloudDeleteAccount
        | ConfirmReason::CloudLostPhrase
        | ConfirmReason::FreeAiDeactivate => {}
        ConfirmReason::DeleteMeal
        | ConfirmReason::DeleteSavedProduct
        | ConfirmReason::RemoveDraftItem => {}
        ConfirmReason::CancelUpdateDownload | ConfirmReason::RemoveAllMachines => {}
    }
    perform_back(ctx);
}

fn confirm_danger(ctx: Ctx) {
    let Some(meta) = ctx.confirm_meta.get_untracked() else {
        close_confirm(ctx);
        return;
    };
    close_confirm(ctx);
    if ctx.confirm_guard.get_untracked() {
        ctx.confirm_guard.set(false);
        if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = history.back();
        }
    }
    if !confirm_request_is_valid(
        meta.opened_on.nav_name(),
        ctx.screen.get_untracked().nav_name(),
        meta.epoch,
        ctx.nav_epoch.get_untracked(),
    ) {
        return;
    }
    match meta.action {
        ConfirmAction::LeaveScreen(reason) => apply_leave_confirmation(ctx, reason),
        ConfirmAction::DeleteMeal => delete_detail_meal_confirmed(ctx),
        ConfirmAction::DeleteSavedProduct => delete_manual_product_confirmed(ctx),
        ConfirmAction::CancelUpdateDownload => cancel_update_download(ctx),
        ConfirmAction::CancelRoutineGenerationStay => cancel_routine_generation(ctx),
        ConfirmAction::RemoveAllMachines => remove_all_machines(ctx),
        ConfirmAction::RemoveDraftItem(index) => remove_draft_item_at(ctx, index),
        ConfirmAction::CloudSignOut => cloud_sign_out_confirmed(ctx),
        ConfirmAction::CloudDeleteAccount => cloud_delete_account_confirmed(ctx),
        ConfirmAction::FreeAiDeactivate => free_ai_deactivate_confirmed(ctx),
    }
}

fn remove_draft_item_at(ctx: Ctx, index: usize) {
    let mut copy = ctx.draft.get_untracked();
    let removed = remove_draft_item(&mut copy, index);
    if removed {
        ctx.draft.set(copy);
        announce(ctx, "Alimento quitado de la comida");
    }
}

fn close_all_dialogs_safe(ctx: Ctx) {
    if ctx.confirm_meta.get_untracked().is_some() {
        close_confirm(ctx);
    }
    if ctx.add_dialog.get_untracked().is_some() {
        ctx.add_dialog.set(None);
    }
    ctx.confirm_guard.set(false);
    #[cfg(feature = "dictation")]
    if ctx.dictation_confirm.get_untracked().is_some() {
        ctx.dictation_confirm.set(None);
    }
}

fn any_dialog_open(ctx: Ctx) -> bool {
    let _ = ctx.screen.get_untracked();
    ctx.confirm_meta.get_untracked().is_some()
        || ctx.add_dialog.get_untracked().is_some()
        || {
            #[cfg(feature = "dictation")]
            {
                ctx.dictation_confirm.get_untracked().is_some()
            }
            #[cfg(not(feature = "dictation"))]
            {
                false
            }
        }
}

fn handle_popstate(ctx: Ctx, raw: Option<&str>) {
    if let Some(target) = ctx.nav_settle_replace.get_untracked() {
        ctx.nav_settle_replace.set(None);
        ctx.nav_restoring.set(false);
        ctx.nav_resetting.set(false);
        ctx.nav_history_pending.set(false);
        ctx.nav_bypass_confirm.set(false);
        ctx.nav_stack.set(target.clone());
        history_replace_state(&target);
        apply_screen(ctx, target.current());
        return;
    }
    if ctx.nav_restoring.get_untracked() {
        ctx.nav_restoring.set(false);
        ctx.nav_history_pending.set(false);
        ctx.nav_bypass_confirm.set(false);
        return;
    }
    let current = ctx.nav_stack.get_untracked();
    let candidate = nav_parse(raw);
    let candidate_is_current = candidate == current;
    let dialog_open = any_dialog_open(ctx);
    let resetting = ctx.nav_resetting.get_untracked();
    let bypass = ctx.nav_bypass_confirm.get_untracked();
    let screen = ctx.screen.get_untracked();
    let state = nav_state_for(ctx, screen);
    let needs = needs_confirmation(screen.kind(), state);
    match decide_popstate(
        dialog_open,
        resetting,
        candidate_is_current,
        bypass,
        needs,
    ) {
        PopDecision::CloseDialogSafe => {
            close_all_dialogs_safe(ctx);
            ctx.nav_bypass_confirm.set(false);
            if candidate_is_current {
                ctx.nav_history_pending.set(false);
            } else {
                ctx.nav_history_pending.set(true);
                let will_restore = restore_current_history(&current);
                ctx.nav_restoring.set(will_restore);
            }
        }
        PopDecision::IgnoreResetIntermediate => {
            ctx.nav_bypass_confirm.set(false);
            ctx.nav_history_pending.set(false);
        }
        PopDecision::ResetSettled => {
            ctx.nav_resetting.set(false);
            ctx.nav_bypass_confirm.set(false);
            ctx.nav_history_pending.set(false);
        }
        PopDecision::NoOp => {
            ctx.nav_bypass_confirm.set(false);
            ctx.nav_history_pending.set(false);
        }
        PopDecision::AdoptCandidate => {
            ctx.nav_history_pending.set(false);
            ctx.nav_bypass_confirm.set(false);
            ctx.nav_stack.set(candidate.clone());
            apply_screen(ctx, candidate.current());
        }
        PopDecision::RestoreAndAskConfirm => {
            ctx.nav_bypass_confirm.set(false);
            ctx.nav_history_pending.set(true);
            let will_restore = restore_current_history(&current);
            ctx.nav_restoring.set(will_restore);
            request_leave_confirm(ctx);
        }
    }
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
    let adding = ctx.adding.get_untracked();
    let seq = next_request(ctx);
    ctx.source.set(Some(source.clone()));
    ctx.error.set(None);
    ctx.save_error.set(None);
    if !adding {
        ctx.draft.set(vec![]);
        ctx.meal_photo.set(None);
        ctx.product_photo.set(None);
        ctx.meal_texts.set(vec![]);
    }
    let current = ctx.screen.get_untracked();
    if current.kind() == ScreenKind::Transient {
        nav(ctx, NavOp::Replace(Screen::Analizando));
    } else {
        nav(ctx, NavOp::Push(Screen::Analizando));
    }
    let source_for_commit = source.clone();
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
                        let unit = UnitKind::parse(&item.unit);
                        let source = item.source.map(|source| match source {
                            bridge::FoodSourceDto::Researched { title, url } => {
                                FoodSource::Researched { title, url }
                            }
                            bridge::FoodSourceDto::Estimated => FoodSource::Estimated,
                        });
                        DraftItem::with_unit(item.name, item.grams, unit, item.nutrients.into())
                            .with_source(source)
                    })
                    .collect();
                if draft.is_empty() {
                    ctx.error.set(Some(AnalyzeErrorDto {
                        kind: "badResponse".into(),
                        message: "Respuesta sin lista de alimentos".into(),
                    }));
                    nav(ctx, NavOp::Replace(Screen::Ilegible));
                } else if adding {
                    ctx.draft
                        .update(|existing| *existing = append_draft_items(existing, draft));
                    match &source_for_commit {
                        MealSource::Photo(url) => {
                            ctx.meal_photo.set(first_photo(
                                ctx.meal_photo.get_untracked().as_deref(),
                                Some(url.as_str()),
                            ));
                        }
                        MealSource::Text(text) => {
                            ctx.meal_texts.update(|texts| texts.push(text.clone()));
                        }
                    }
                    nav(ctx, NavOp::ReturnToReview);
                } else {
                    ctx.draft.set(draft);
                    match &source_for_commit {
                        MealSource::Photo(url) => ctx.meal_photo.set(Some(url.clone())),
                        MealSource::Text(text) => ctx.meal_texts.set(vec![text.clone()]),
                    }
                    nav(ctx, NavOp::Replace(Screen::Revisar));
                }
            }
            Err(err) => match error_screen(&err.kind) {
                ErrorScreen::PrimeraVez => {
                    if adding {
                        nav(ctx, NavOp::ReturnToReview);
                        ctx.save_error.set(Some(ADD_NEEDS_KEY.into()));
                    } else {
                        ctx.source.set(None);
                        ctx.error.set(None);
                        ctx.today.update(|t| t.has_api_key = false);
                        nav(ctx, NavOp::ResetToHome);
                    }
                }
                ErrorScreen::SinRed => {
                    ctx.error.set(Some(err));
                    nav(ctx, NavOp::Replace(Screen::SinRed));
                }
                ErrorScreen::Api => {
                    ctx.error.set(Some(err));
                    nav(ctx, NavOp::Replace(Screen::Api));
                }
                ErrorScreen::Ilegible => {
                    ctx.error.set(Some(err));
                    nav(ctx, NavOp::Replace(Screen::Ilegible));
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
    request_back(ctx);
}

fn start_add_analysis(ctx: Ctx, input: web_sys::HtmlInputElement) {
    let seq = ctx.request_seq.get_untracked();
    ctx.save_error.set(None);
    spawn_local(async move {
        let source = bridge::read_file_data_url(&input)
            .await
            .and_then(source_from_photo);
        // Reading a large photo takes a moment: the meal may have been saved,
        // discarded or continued another way in the meantime.
        if ctx.request_seq.get_untracked() != seq
            || ctx.screen.get_untracked() != Screen::Revisar
            || ctx.saving.get_untracked()
        {
            return;
        }
        let Some(source) = source else {
            ctx.save_error.set(Some(ADD_PHOTO_UNREADABLE.into()));
            return;
        };
        ctx.adding.set(true);
        begin_analysis(ctx, source);
    });
}

fn open_add_dialog(ctx: Ctx) {
    refresh_voz_models(ctx);
    let show_dictate =
        cfg!(feature = "dictation") && dictation_has_model(&ctx.voz_models.get_untracked());
    ctx.add_dialog.set(Some(AddFoodDialogCopy::new(show_dictate)));
}

fn open_text_screen(ctx: Ctx) {
    next_request(ctx);
    #[cfg(feature = "dictation")]
    abort_dictation(ctx);
    ctx.voz_dictation_blocked.set(false);
    refresh_voz_models(ctx);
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
    nav(ctx, NavOp::Push(Screen::Texto));
}

fn open_settings(ctx: Ctx) {
    refresh_free_ai_status(ctx);
    spawn_local(async move {
        let date = bridge::today_local_ymd();
        if let Ok(overview) = bridge::load_plan_overview(&date).await {
            ctx.overview.set(overview);
        }
        let form = match bridge::load_settings().await {
            Ok(dto) => settings_form_from_dto(dto),
            Err(_) => SettingsForm::default(),
        };
        ctx.form.set(form);
        ctx.form_initial.set(ctx.form.get_untracked());
        ctx.settings_models_msg.set(None);
        ctx.settings_models_error.set(None);
        ctx.settings_models_busy.set(false);
        ctx.settings_key_confirm.set(None);
        ctx.settings_key_target.set(None);
        ctx.settings_key_error.set(None);
        if let Ok(mut models) = bridge::stt_models_list().await {
            sort_voice_models(&mut models);
            ctx.voz_models.set(models);
        }
        nav(ctx, NavOp::Push(Screen::Ajustes));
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
        ctx.body_initial.set(ctx.body.get_untracked());
        nav(ctx, NavOp::Push(Screen::Plan));
    });
}

fn request_history(ctx: Ctx, range: String) {
    let seq = ctx.history_seq.get_untracked().wrapping_add(1);
    ctx.history_seq.set(seq);
    spawn_local(async move {
        let date = bridge::today_local_ymd();
        if let Ok(report) = bridge::load_history(&date, &range).await
            && ctx.history_seq.get_untracked() == seq
        {
            ctx.history.set(Some(report));
        }
    });
}

fn open_history(ctx: Ctx) {
    ctx.history.set(None);
    ctx.history_range.set("14".into());
    nav(ctx, NavOp::Push(Screen::Historial));
    request_history(ctx, "14".into());
}

fn select_history_range(ctx: Ctx, range: &'static str) {
    if ctx.history_range.get_untracked() == range {
        return;
    }
    ctx.history_range.set(range.into());
    ctx.history.set(None);
    request_history(ctx, range.into());
}

fn request_weight_series(ctx: Ctx, range: String) {
    let seq = ctx.weight_seq.get_untracked().wrapping_add(1);
    ctx.weight_seq.set(seq);
    spawn_local(async move {
        let date = bridge::today_local_ymd();
        if let Ok(series) = bridge::load_weight_series(&date, &range).await
            && ctx.weight_seq.get_untracked() == seq
        {
            ctx.weight_series.set(Some(series));
        }
    });
}

fn select_weight_range(ctx: Ctx, range: &'static str) {
    if ctx.weight_range.get_untracked() == range {
        return;
    }
    ctx.weight_range.set(range.into());
    request_weight_series(ctx, range.into());
}

fn open_progress(ctx: Ctx) {
    spawn_local(async move {
        let date = bridge::today_local_ymd();
        if let Ok(overview) = bridge::load_plan_overview(&date).await {
            ctx.overview.set(overview);
        }
        let overview = ctx.overview.get_untracked();
        ctx.body.set(BodyForm::from_overview(&overview, &date));
        ctx.body_initial.set(ctx.body.get_untracked());
        ctx.weight_range.set("30".into());
        ctx.weight_series.set(None);
        nav(ctx, NavOp::Push(Screen::Progreso));
        request_weight_series(ctx, "30".into());
    });
}

fn routine_tab_index(prefs: &RoutinePreferencesDto) -> usize {
    let today = bridge::today_local_ymd();
    routine_today_tab(prefs.days_per_week, &today).index
}

fn set_routine_form(ctx: Ctx, form: RoutineForm) {
    ctx.machine_count.set(form.machines.len());
    ctx.routine_form.set(form);
}

fn reset_machine_analysis(ctx: Ctx) {
    let seq = ctx.machine_seq.get_untracked().wrapping_add(1);
    ctx.machine_seq.set(seq);
    ctx.machine_busy.set(false);
    ctx.machine_error.set(None);
    ctx.machine_status.set(None);
    ctx.machine_notice.set(None);
    ctx.machine_retry_photos.set(Vec::new());
}

fn apply_routine_state(ctx: Ctx, state: RoutineStateDto) {
    reset_machine_analysis(ctx);
    set_routine_form(ctx, RoutineForm::from_prefs(&state.preferences));
    ctx.routine_draft.set(None);
    ctx.routine_day_tab.set(routine_tab_index(&state.preferences));
    ctx.routine_card_index.set(0);
    ctx.routine_scroll_target.set(None);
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
    ctx.routine_card_index.set(0);
    ctx.routine_scroll_target.set(None);
    if let Some(state) = ctx.routine_state.get_untracked() {
        set_routine_form(ctx, RoutineForm::from_prefs(&state.preferences));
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
                set_routine_form(ctx, RoutineForm::from_prefs(&saved.preferences));
                ctx.routine_draft.set(None);
                ctx.routine_day_tab.set(routine_tab_index(&saved.preferences));
                ctx.routine_card_index.set(0);
                ctx.routine_scroll_target.set(None);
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

fn routine_exercise_missing_reference(exercise: &bridge::ExerciseDto) -> bool {
    exercise
        .reference_id
        .as_deref()
        .map(str::trim)
        .is_none_or(str::is_empty)
}

fn routine_needs_reference_resolution(record: &RoutineRecordDto) -> bool {
    record
        .routine
        .days
        .iter()
        .any(|day| day.exercises.iter().any(routine_exercise_missing_reference))
}

fn maybe_resolve_routine_references(ctx: Ctx) {
    let needs = ctx.routine_state.with(|state| {
        state
            .as_ref()
            .and_then(|state| state.record.as_ref())
            .is_some_and(routine_needs_reference_resolution)
    });
    if !needs {
        return;
    }
    spawn_local(async move {
        if let Ok(updated) = bridge::resolve_routine_references().await {
            ctx.routine_state.update(|state| {
                if let Some(state) = state {
                    state.record = Some(updated.clone());
                    state.preferences = updated.preferences.clone();
                    state.corrupt_message = None;
                }
            });
        }
    });
}

fn open_routine(ctx: Ctx) {
    ctx.routine_error.set(None);
    spawn_local(async move {
        fetch_routine_state(ctx).await;
        if ctx.screen.get_untracked() != Screen::Rutina {
            nav(ctx, NavOp::Push(Screen::Rutina));
        }
        maybe_resolve_routine_references(ctx);
    });
}

fn generate_routine(ctx: Ctx) {
    if ctx.routine_busy.get_untracked() || ctx.machine_busy.get_untracked() {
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
    let mut prefs = form.to_prefs();
    if form.duration.custom {
        match parse_routine_minutes(&form.duration.text) {
            Ok(minutes) => prefs.session_minutes = minutes,
            Err(message) => {
                ctx.routine_form.update(|f| f.session_error = Some(message));
                focus_custom_minutes();
                return;
            }
        }
    }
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
    let gen_seq = ctx.routine_gen_seq.get_untracked().wrapping_add(1);
    ctx.routine_gen_seq.set(gen_seq);
    ctx.routine_busy.set(true);
    ctx.routine_error.set(None);
    ctx.routine_form.update(|f| {
        f.error = None;
        f.session_error = None;
    });
    spawn_local(async move {
        let outcome = bridge::generate_routine(&today, &dto).await;
        if request_result_is_stale(gen_seq, ctx.routine_gen_seq.get_untracked()) {
            return;
        }
        match outcome {
            Ok(record) => {
                if request_result_is_stale(gen_seq, ctx.routine_gen_seq.get_untracked()) {
                    return;
                }
                ctx.routine_card_index.set(0);
                ctx.routine_scroll_target.set(None);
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
                            set_routine_form(ctx, RoutineForm::from_prefs(&saved.preferences));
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
        if !request_result_is_stale(gen_seq, ctx.routine_gen_seq.get_untracked()) {
            ctx.routine_busy.set(false);
        }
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
                ctx.body_initial.set(ctx.body.get_untracked());
                refresh_today(ctx);
                nav(ctx, NavOp::ResetToHome);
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
                let range = ctx.weight_range.get_untracked();
                request_weight_series(ctx, range);
                refresh_today(ctx);
                ctx.body.update(|f| f.error = None);
                ctx.body_initial.set(ctx.body.get_untracked());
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
    ctx.photo_busy.set(false);
    ctx.photo_message.set(None);
    ctx.photo_error.set(None);
    nav(ctx, NavOp::Push(Screen::Detalle));
}

fn save_photo_action(ctx: Ctx) {
    if ctx.photo_busy.get_untracked() {
        return;
    }
    let Some(meal) = ctx.detail.get_untracked() else {
        return;
    };
    let id = meal.id;
    ctx.photo_busy.set(true);
    ctx.photo_error.set(None);
    ctx.photo_message.set(None);
    spawn_local(async move {
        match bridge::save_photo(id).await {
            Ok(()) => {
                ctx.photo_message.set(Some("Foto guardada".into()));
                announce(ctx, "Foto guardada");
            }
            Err(msg) => ctx.photo_error.set(Some(msg)),
        }
        ctx.photo_busy.set(false);
    });
}

fn share_photo_action(ctx: Ctx) {
    if ctx.photo_busy.get_untracked() {
        return;
    }
    let Some(meal) = ctx.detail.get_untracked() else {
        return;
    };
    let id = meal.id;
    ctx.photo_busy.set(true);
    ctx.photo_error.set(None);
    ctx.photo_message.set(None);
    spawn_local(async move {
        match bridge::share_photo(id).await {
            Ok(()) => announce(ctx, "Foto lista para compartir"),
            Err(msg) => ctx.photo_error.set(Some(msg)),
        }
        ctx.photo_busy.set(false);
    });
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
                    unit: item.unit.short().to_string(),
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
    let photo = choose_meal_photo(
        ctx.meal_photo.get_untracked().as_deref(),
        ctx.product_photo.get_untracked().as_deref(),
    );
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
                reset_meal_state(ctx);
                nav(ctx, NavOp::ResetToHome);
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
    if ctx.detail.get_untracked().is_none() || ctx.saving.get_untracked() {
        return;
    }
    open_confirm(ctx, ConfirmReason::DeleteMeal, ConfirmAction::DeleteMeal);
}

fn delete_detail_meal_confirmed(ctx: Ctx) {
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
            nav(ctx, NavOp::ResetToHome);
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
    let idx = current_provider_index(&form);
    let Some(current) = form.providers.get(idx).cloned() else {
        ctx.form.update(|f| f.model_error = Some("No pude leer los ajustes guardados.".into()));
        return;
    };
    let provider = current.provider.clone();
    let (model, api_key) = if provider == "soma" {
        (String::new(), String::new())
    } else {
        let model = validate_model(&current.model);
        let Ok(model) = model else {
            ctx.form.update(|f| f.model_error = Some("Elige un modelo.".into()));
            return;
        };
        (model, current.api_key.trim().to_string())
    };
    let adaptive = form.adaptive;
    let web_research = form.web_research;
    ctx.saving.set(true);
    spawn_local(async move {
        if bridge::save_settings(&provider, &api_key, &model, adaptive, web_research)
            .await
            .is_ok()
        {
            let date = bridge::today_local_ymd();
            if let Ok(today) = bridge::load_today(&date).await {
                ctx.today.set(today);
            }
            ctx.landing_id.set(None);
            ctx.form.update(|f| {
                let idx = current_provider_index(f);
                if let Some(entry) = f.providers.get_mut(idx) {
                    if !api_key.is_empty() {
                        entry.has_api_key = true;
                    }
                    entry.api_key.clear();
                }
            });
            ctx.form_initial.set(ctx.form.get_untracked());
            nav(ctx, NavOp::ResetToHome);
        }
        ctx.saving.set(false);
    });
}

fn refresh_ai_models_for_settings(ctx: Ctx) {
    if ctx.settings_models_busy.get_untracked() {
        return;
    }
    let form = ctx.form.get_untracked();
    let idx = current_provider_index(&form);
    let Some(current) = form.providers.get(idx).cloned() else {
        return;
    };
    let provider = current.provider.clone();
    let api_key = current.api_key.trim().to_string();
    ctx.settings_models_busy.set(true);
    ctx.settings_models_msg.set(None);
    ctx.settings_models_error.set(None);
    spawn_local(async move {
        match bridge::refresh_ai_models(&provider, &api_key).await {
            Ok(list) => {
                let notice = list.model_notice.clone();
                let models = list.models.clone();
                let model = list.model.clone();
                ctx.form.update(|f| {
                    let idx = current_provider_index(f);
                    if let Some(entry) = f.providers.get_mut(idx)
                        && (list.provider.is_empty() || entry.provider == list.provider)
                    {
                        entry.models = models;
                        entry.model = model;
                        entry.model_notice = notice;
                    }
                    f.model_error = None;
                });
                let message = ctx
                    .form
                    .get_untracked()
                    .providers
                    .get(current_provider_index(&ctx.form.get_untracked()))
                    .and_then(|entry| entry.model_notice.clone())
                    .unwrap_or_else(|| "Lista actualizada.".into());
                ctx.settings_models_msg.set(Some(message));
            }
            Err(message) => ctx.settings_models_error.set(Some(message)),
        }
        ctx.settings_models_busy.set(false);
    });
}

fn request_delete_key_confirm(ctx: Ctx) {
    let form = ctx.form.get_untracked();
    let idx = current_provider_index(&form);
    let Some(entry) = form.providers.get(idx) else {
        return;
    };
    if !entry.has_api_key {
        return;
    }
    ctx.settings_key_error.set(None);
    ctx.settings_key_target.set(Some(entry.provider.clone()));
    ctx.settings_key_confirm.set(Some(ConfirmDialogCopy::new(
        format!("¿Quitar la clave de {}?", entry.label),
        format!(
            "Se borra solo la clave de {} guardada en este teléfono. Las demás claves no se tocan.",
            entry.label
        ),
        "Conservar",
        "Quitar",
    )));
}

fn confirm_delete_ai_key(ctx: Ctx) {
    let provider = ctx.settings_key_target.get_untracked();
    ctx.settings_key_target.set(None);
    let Some(provider) = provider else {
        return;
    };
    spawn_local(async move {
        match bridge::delete_ai_key(&provider).await {
            Ok(()) => {
                ctx.form.update(|f| {
                    let idx = current_provider_index(f);
                    if let Some(entry) = f.providers.get_mut(idx)
                        && entry.provider == provider
                    {
                        entry.api_key.clear();
                        entry.has_api_key = false;
                    }
                });
                ctx.form_initial.update(|f| {
                    if let Some(entry) = f.providers.iter_mut().find(|e| e.provider == provider) {
                        entry.api_key.clear();
                        entry.has_api_key = false;
                    }
                });
                ctx.settings_key_error.set(None);
            }
            Err(message) => ctx.settings_key_error.set(Some(message)),
        }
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
                on:click=move |_| {
                    ctx.auto_dictate.set(false);
                    open_text_screen(ctx);
                }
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
    let no_plan_over = t.remaining_kcal < 0.0;
    let no_plan_label = if no_plan_over {
        "Pasaste tu meta por"
    } else {
        "Te quedan hoy"
    };
    let no_plan_figure = if no_plan_over {
        fmt_number(t.remaining_kcal.abs())
    } else {
        remaining.clone()
    };
    let no_plan_aria = if no_plan_over {
        format!("Pasaste tu meta por {}", spoken_kcal(t.remaining_kcal.abs()))
    } else {
        format!("Te quedan hoy: {}", spoken_kcal(t.remaining_kcal))
    };

    match variant {
        TodayVariant::PrimeraVez => {
            let notice = if t.free_ai_available {
                view! {
                    <div class="notice" role="status">
                        <svg aria-hidden="true" focusable="false"><use href="#i-key"></use></svg>
                        <div>
                            <h2>"Activa la IA gratis"</h2>
                            <p>"Toma una foto y sôma calcula las calorías. Solo necesitas tu cuenta de Google."</p>
                        </div>
                    </div>
                    <nav class="dock">
                        <button type="button" class="btn btn-secondary" on:click=move |_| open_settings(ctx)>"Usar mi propia clave"</button>
                        <button type="button" class="btn btn-primary" on:click=move |_| open_ia_gratis(ctx)>"Activar IA gratis"</button>
                    </nav>
                }
                .into_any()
            } else {
                view! {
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
                .into_any()
            };
            view! {
                <section class="balance" class:over=no_plan_over aria-label="Balance del día">
                    <div class="label">{no_plan_label}</div>
                    <div class="figure" role="img" aria-label=no_plan_aria><span aria-hidden="true">{no_plan_figure}</span><span class="unit" aria-hidden="true">"kcal"</span></div>
                    <p class="of">{if t.meals.is_empty() && !t.has_plan { format!("Meta provisional: {goal} kcal") } else { format!("Llevas {consumed} de {goal} kcal") }}</p>
                </section>
                {(!t.meals.is_empty()).then(|| view! {
                    <div class="ledger-head" aria-hidden="true"><span>"Comidas"</span><span>"Resta · saldo"</span></div>
                    {ledger_view(ctx, &t)}
                })}
                {notice}
            }
            .into_any()
        }
        TodayVariant::SinPlan => {
            let meals = if t.meals.is_empty() {
                None
            } else {
                Some(view! {
                    <div class="ledger-head" aria-hidden="true"><span>"Comidas"</span><span>"Resta · saldo"</span></div>
                    {ledger_view(ctx, &t)}
                    {(!no_plan_over).then(|| view! {
                        <p class="ledger-foot">{next_meal_foot(t.remaining_kcal)}</p>
                    })}
                })
            };
            view! {
                <section class="balance" class:over=no_plan_over aria-label="Balance del día">
                    <div class="label">{no_plan_label}</div>
                    <div class="figure" role="img" aria-label=no_plan_aria><span aria-hidden="true">{no_plan_figure}</span><span class="unit" aria-hidden="true">"kcal"</span></div>
                    <p class="of">"Llevas " <b>{consumed}</b> " de " {goal.clone()} " kcal"</p>
                    <p class="macros">
                        <span>"Proteína " <b>{format!("{} g", fmt_number(t.consumed.protein_g))}</b></span>
                        <span>"Carbos " <b>{format!("{} g", fmt_number(t.consumed.carbs_g))}</b></span>
                        <span>"Grasa " <b>{format!("{} g", fmt_number(t.consumed.fat_g))}</b></span>
                    </p>
                </section>
                {update_slot(ctx)}
                {meals}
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
            .into_any()
        }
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
                    <button type="button" class="icon-btn" aria-label="Historial" on:click=move |_| open_history(ctx)>
                        <svg aria-hidden="true" focusable="false"><use href="#i-chart"></use></svg>
                    </button>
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
fn is_dictation_screen(screen: Screen) -> bool {
    matches!(screen, Screen::Texto | Screen::VozPrueba)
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
        || !is_dictation_screen(ctx.screen.get_untracked())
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
            || !is_dictation_screen(ctx.screen.get_untracked())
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
        || !is_dictation_screen(ctx.screen.get_untracked())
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
    if !is_dictation_screen(ctx.screen.get_untracked())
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
    if ctx.screen.get_untracked() == Screen::VozPrueba {
        let Some((model_id, _)) = ctx.voz_test_model.get_untracked() else {
            ctx.dictation_machine.set(DictationMachine::new());
            ctx.dictation_error
                .set(Some("Elige un modelo de voz para probar.".into()));
            return;
        };
        ctx.voz_test_result.set(None);
        ctx.dictation_transcribe_ms.set(0);
        announce(ctx, "Probando el modelo");
        spawn_local(async move {
            let outcome = bridge::stt_model_test(&model_id, &pcm_base64).await;
            let current = ctx.dictation_machine.get_untracked();
            if current.state != DictationState::Transcribiendo
                || !current.accepts_generation(generation)
                || ctx.screen.get_untracked() != Screen::VozPrueba
            {
                return;
            }
            match outcome {
                Ok(dto) => {
                    let next = current
                        .transition(DictationEvent::ResultReady)
                        .and_then(|ready| ready.transition(DictationEvent::Dismiss))
                        .unwrap_or_default();
                    ctx.dictation_machine.set(next);
                    ctx.voz_test_result.set(Some(dto));
                    ctx.dictation_error.set(None);
                    ctx.dictation_transcribe_ms.set(0);
                    announce(ctx, "Prueba lista, revisa el resultado");
                }
                Err(raw) => {
                    let next = current
                        .transition(DictationEvent::ResultFailed)
                        .and_then(|failed| failed.transition(DictationEvent::Dismiss))
                        .unwrap_or_default();
                    ctx.dictation_machine.set(next);
                    let message = raw.trim();
                    let message = if message.is_empty() {
                        "No pude probar el modelo de voz.".to_string()
                    } else {
                        message.to_string()
                    };
                    ctx.dictation_error.set(Some(message.clone()));
                    ctx.dictation_transcribe_ms.set(0);
                    announce(ctx, message);
                }
            }
        });
        return;
    }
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
        request_back(ctx);
    };
    let keyboard = move |_| return_to_keyboard(ctx);
    let has_model = move || dictation_has_model(&ctx.voz_models.get());
    let start_click = move |_| {
        if has_model() {
            ctx.voz_dictation_blocked.set(false);
            start_dictation(ctx);
        } else {
            ctx.voz_dictation_blocked.set(true);
            announce(ctx, DICTATION_NO_MODEL_MESSAGE);
        }
    };
    let go_voice = move |_| {
        ctx.voz_dictation_blocked.set(false);
        open_voz_from_text(ctx);
    };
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

    Effect::new(move |_| {
        if ctx.auto_dictate.get_untracked() {
            ctx.auto_dictate.set(false);
            if has_model() {
                spawn_local(async move {
                    sleep_ms(0).await;
                    if ctx.screen.get_untracked() == Screen::Texto {
                        ctx.voz_dictation_blocked.set(false);
                        start_dictation(ctx);
                    }
                });
            }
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
                        {move || if ctx.voz_dictation_blocked.get() {
                            Some(view! {
                                <div role="alert">
                                    <p class="help" style="color:var(--danger)">{DICTATION_NO_MODEL_MESSAGE}</p>
                                    <button type="button" class="btn btn-secondary" on:click=go_voice>
                                        {DICTATION_GO_TO_VOICE_LABEL}
                                    </button>
                                </div>
                            })
                        } else {
                            None
                        }}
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
                            aria-disabled=move || if has_model() { "false" } else { "true" }
                            style=move || if has_model() { "" } else { "opacity:.45" }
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



#[cfg(feature = "dictation")]
fn leave_voice_test(ctx: Ctx) {
    abort_dictation(ctx);
    ctx.dictation_error.set(None);
    ctx.dictation_permission_denied.set(false);
    ctx.dictation_machine.set(DictationMachine::new());
    refresh_voz_models(ctx);
    perform_back(ctx);
}

#[cfg(feature = "dictation")]
fn start_voice_test(ctx: Ctx) {
    if ctx.screen.get_untracked() != Screen::VozPrueba {
        return;
    }
    ctx.voz_test_result.set(None);
    ctx.dictation_error.set(None);
    ctx.dictation_transcribe_ms.set(0);
    ctx.dictation_elapsed_ms.set(0);
    ctx.dictation_level.set(0.0);
    start_dictation(ctx);
}

#[cfg(feature = "dictation")]
#[component]
fn VoiceTestView(ctx: Ctx) -> impl IntoView {
    let model_name = move || {
        ctx.voz_test_model
            .with(|model| model.as_ref().map(|(_, name)| name.clone()))
            .unwrap_or_else(|| "modelo".into())
    };
    let back = move |_| {
        if ctx.dictation_permission_denied.get_untracked() {
            leave_voice_test(ctx);
            return;
        }
        let state = ctx.dictation_machine.get_untracked().state;
        if state.is_busy() {
            request_cancel_dictation(ctx);
            return;
        }
        leave_voice_test(ctx);
    };
    let start_click = move |_| start_voice_test(ctx);
    let finish_click = move |_| {
        let generation = ctx.dictation_machine.get_untracked().generation;
        finish_dictation(ctx, generation, false);
    };
    let cancel_click = move |_| request_cancel_dictation(ctx);
    let on_safe = Callback::new(move |_: ()| {});
    let on_danger = Callback::new(move |_: ()| {
        confirm_cancel_dictation(ctx);
        if ctx.screen.get_untracked() == Screen::VozPrueba {
            leave_voice_test(ctx);
        }
    });

    let last_view = Rc::new(Cell::new(dictation_view(ctx)));
    Effect::new(move |_| {
        let view = dictation_view(ctx);
        if view != last_view.get() {
            last_view.set(view);
            spawn_local(async move {
                sleep_ms(0).await;
                focus_main_heading();
            });
        }
    });

    on_cleanup(move || {
        abort_dictation(ctx);
    });

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">{move || format!("Probar {}", model_name())}</h1>
            </header>
            {move || match dictation_view(ctx) {
                DictationView::SinMicrofono => view! {
                    <div class="notice" role="alert">
                        <svg aria-hidden="true" focusable="false"><use href="#i-mic"></use></svg>
                        <div>
                            <h2>{DICTATION_NO_PERMISSION_TITLE}</h2>
                            <p>{DICTATION_NO_PERMISSION_BODY}</p>
                        </div>
                    </div>
                    <nav class="dock">
                        <button type="button" class="btn btn-primary" on:click=back>
                            "Volver a Dictado de voz"
                        </button>
                    </nav>
                }.into_any(),
                DictationView::Grabando => view! {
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
                        <h2>"Probando el modelo…"</h2>
                        <p>"Se hace en tu teléfono, sin internet. Puede tardar unos segundos."</p>
                        <div class="spinner big" aria-hidden="true"></div>
                    </section>
                    <nav class="dock">
                        <button type="button" class="btn btn-secondary" on:click=cancel_click>{DICTATION_CANCEL_LABEL}</button>
                    </nav>
                }.into_any(),
                DictationView::Solicitando | DictationView::Inactivo => view! {
                    <div class="form">
                        <p class="help">"Toca el micrófono, di una frase como «dos huevos con arepa y café» y vuelve a tocar para terminar."</p>
                        {move || if ctx.dictation_machine.get().state == DictationState::Solicitando {
                            Some(view! { <p class="help" role="status">"Pidiendo permiso para el micrófono…"</p> })
                        } else {
                            None
                        }}
                        {move || ctx.dictation_error.get().map(|message| view! {
                            <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                        })}
                        {move || ctx.voz_test_result.get().map(|result| {
                            let text = result.text.trim().to_string();
                            let shown = if text.is_empty() { "No se escuchó nada".to_string() } else { text };
                            let audio = format_seconds_from_ms(result.audio_ms);
                            let load = format_seconds_from_ms(result.load_ms);
                            let decode = format_seconds_from_ms(result.decode_ms);
                            view! {
                                <div class="test-result" role="status">
                                    <p class="label">"Entendió"</p>
                                    <p class="test-text">{shown}</p>
                                    <dl class="test-stats">
                                        <div><dt>"Audio"</dt><dd>{audio}</dd></div>
                                        <div><dt>"Cargar modelo"</dt><dd>{load}</dd></div>
                                        <div><dt>"Transcribir"</dt><dd>{decode}</dd></div>
                                    </dl>
                                </div>
                            }
                        })}
                    </div>
                    <nav class="dock">
                        <button type="button" class="btn btn-primary" on:click=start_click>
                            <svg aria-hidden="true" focusable="false"><use href="#i-mic"></use></svg>
                            {move || if ctx.voz_test_result.get().is_some() { "Grabar otra prueba" } else { "Grabar prueba" }}
                        </button>
                    </nav>
                }.into_any(),
            }}
            <ConfirmDialog request=ctx.dictation_confirm on_safe=on_safe on_danger=on_danger />
        </main>
    }
}

#[cfg(not(feature = "dictation"))]
#[component]
fn VoiceTestView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Probar modelo de voz"</h1>
            </header>
            <div class="form">
                <p class="help" role="alert">"El dictado local solo está disponible en Android."</p>
            </div>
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
        request_back(ctx);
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
    let message = err.as_ref().map(|e| e.message.as_str()).unwrap_or("");
    let overloaded = kind == "api" && gemini_error_overloaded(message);
    let copy = error_copy_for(kind, is_text, message);
    let icon = copy.icon;
    let title = copy.title;
    let body = copy.body;
    let code = error_code_line(kind, message);
    let show_code = kind != "network" && !code.is_empty() && !overloaded;
    let is_api = kind == "api" && !overloaded;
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

fn review_source_view(source: Option<&FoodSource>) -> Option<AnyView> {
    match source {
        Some(FoodSource::Researched { title, url }) => {
            let aria = format!("Investigado: {title}");
            let summary = "Investigado";
            let title = title.clone();
            let url = url.clone();
            let link_aria = format!("Abrir fuente: {title}");
            let inner = if is_http_source_url(&url) {
                view! {
                    <span class="source-title">{title.clone()}</span>
                    <a
                        class="source-link"
                        href=url
                        target="_blank"
                        rel="noopener noreferrer"
                        aria-label=link_aria
                    >"Ver fuente"</a>
                }
                .into_any()
            } else {
                view! { <span class="source-title">{title.clone()}</span> }.into_any()
            };
            Some(view! {
                <details class="source-details">
                    <summary class="source-chip researched" aria-label=aria>{summary}</summary>
                    {inner}
                </details>
            }
            .into_any())
        }
        Some(FoodSource::Estimated) => Some(
            view! {
                <span class="source-chip estimated">{source_chip_label(&FoodSource::Estimated)}</span>
            }
            .into_any(),
        ),
        None => None,
    }
}

#[component]
fn ReviewView(ctx: Ctx) -> impl IntoView {
    let camera_input = NodeRef::<html::Input>::new();
    let gallery_input = NodeRef::<html::Input>::new();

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
            let removable = items.len() > 1;
            items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    let changed = item.is_changed();
                    let nutrients = item.nutrients();
                    let name = item.name.clone();
                    let unit = item.unit;
                    let grams_text = item.grams_text.clone();
                    let source = item.source.clone();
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
                    let on_remove = move |_| {
                        if ctx.draft.with(|items| items.len() <= 1) {
                            return;
                        }
                        open_confirm(
                            ctx,
                            ConfirmReason::RemoveDraftItem,
                            ConfirmAction::RemoveDraftItem(index),
                        );
                    };
                    let row_label = review_item_reading_with_source(
                        &name,
                        item.grams(),
                        unit,
                        nutrients.kcal,
                        changed,
                        source.as_ref(),
                    );
                    let input_label = amount_label(&name, unit);
                    let remove_label = format!("Quitar {name}");
                    let source_view = review_source_view(source.as_ref());
                    view! {
                        <div class=if changed { "item changed" } else { "item" } role="group" aria-label=row_label>
                            <div>
                                <div class="name">{name.clone()}</div>
                                <div class="macro">{macro_line(&nutrients)}</div>
                                {source_view}
                                {if changed {
                                    Some(view! { <span class="visually-hidden">"Modificado sin guardar"</span> })
                                } else {
                                    None
                                }}
                            </div>
                            <label class="grams">
                                <span class="visually-hidden">{input_label.clone()}</span>
                                <input
                                    inputmode="numeric"
                                    aria-label=input_label
                                    prop:value=grams_text
                                    on:input=on_input
                                    on:change=on_change
                                />
                                <span>{unit.short()}</span>
                            </label>
                            <div class="kcal">{fmt_number(nutrients.kcal)}</div>
                            {if removable {
                                Some(view! {
                                    <button
                                        type="button"
                                        class="item-remove"
                                        aria-label=remove_label
                                        on:click=on_remove
                                    >
                                        <svg aria-hidden="true" focusable="false"><use href="#i-trash"></use></svg>
                                        <span>"Quitar"</span>
                                    </button>
                                })
                            } else {
                                None
                            }}
                        </div>
                    }
                })
                .collect_view()
        })
    };

    let source_view = move || {
        let photo = choose_meal_photo(
            ctx.meal_photo.get().as_deref(),
            ctx.product_photo.get().as_deref(),
        );
        if let Some(src) = photo {
            let count_caption = caption();
            return view! {
                <div class="review-photo">
                    <img src=src alt="Foto del plato" />
                    <p><strong>{count_caption}</strong>"Toca la cantidad solo si algo no cuadra."</p>
                </div>
            }
            .into_any();
        }
        let texts = ctx.meal_texts.get();
        if !texts.is_empty() {
            return view! {
                <div class="review-texts">
                    {texts.into_iter().map(|description| view! {
                        <div class="quote">
                            <div class="label">{TEXT_QUOTE_LABEL}</div>
                            <p>{description}</p>
                        </div>
                    }).collect_view()}
                </div>
            }
            .into_any();
        }
        view! { <div class="review-photo"></div> }.into_any()
    };

    let open_add = move |_| open_add_dialog(ctx);
    let on_photo = Callback::new(move |_: ()| {
        if let Some(input) = camera_input.get() {
            input.click();
        }
    });
    let on_gallery_pick = Callback::new(move |_: ()| {
        if let Some(input) = gallery_input.get() {
            input.click();
        }
    });
    let on_text = Callback::new(move |_: ()| {
        ctx.adding.set(true);
        ctx.auto_dictate.set(false);
        open_text_screen(ctx);
    });
    let on_dictate = Callback::new(move |_: ()| {
        ctx.adding.set(true);
        ctx.auto_dictate.set(true);
        open_text_screen(ctx);
    });
    let on_scan = Callback::new(move |_: ()| {
        ctx.adding.set(true);
        open_scan(ctx);
    });
    let on_cancel = Callback::new(move |_: ()| {});
    let on_camera_change = move |ev: web_sys::Event| {
        if let Some(input) = event_input(&ev) {
            start_add_analysis(ctx, input);
        }
    };
    let on_gallery_change = move |ev: web_sys::Event| {
        if let Some(input) = event_input(&ev) {
            start_add_analysis(ctx, input);
        }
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
            <div class="review-add">
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=move || ctx.saving.get()
                    on:click=open_add
                >"Añadir otro alimento"</button>
            </div>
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
            <input
                type="file"
                accept="image/*"
                capture="environment"
                class="visually-hidden"
                aria-label="Tomar foto con la cámara"
                node_ref=camera_input
                on:change=on_camera_change
            />
            <input
                type="file"
                accept="image/*"
                class="visually-hidden"
                aria-label="Elegir foto de la galería"
                node_ref=gallery_input
                on:change=on_gallery_change
            />
            <AddFoodDialog
                request=ctx.add_dialog
                on_photo=on_photo
                on_gallery=on_gallery_pick
                on_text=on_text
                on_dictate=on_dictate
                on_scan=on_scan
                on_cancel=on_cancel
            />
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
        Some(src) => view! {
            <button
                type="button"
                class="photo detail-photo photo-open"
                aria-label="Ver foto a pantalla completa"
                on:click=move |_| nav(ctx, NavOp::Push(Screen::Foto))
            >
                <img src=src alt="Foto de la comida" />
            </button>
        }
        .into_any(),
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
            let unit = UnitKind::parse(&item.unit);
            let row_label = review_item_reading(
                &item.name,
                item.grams,
                unit,
                item.nutrients.kcal,
                false,
            );
            view! {
                <div class="item" role="group" aria-label=row_label>
                    <div><div class="name">{item.name.clone()}</div></div>
                    <div style="text-align:right;color:var(--text-2)">{format!("{} {}", fmt_number(item.grams), unit.short())}</div>
                    <div class="kcal">{fmt_number(item.nutrients.kcal)}</div>
                </div>
            }
        })
        .collect_view();

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=move |_| request_back(ctx)>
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

#[component]
fn PhotoView(ctx: Ctx) -> AnyView {
    let meal = ctx.detail.get_untracked();
    let src = meal.as_ref().and_then(|m| m.photo.clone());
    let Some(src) = src else {
        return view! {
            <main class="screen viewer" data-viewer="true">
                <header class="topbar sub">
                    <h1 class="title" tabindex="-1">"Foto"</h1>
                </header>
                <div class="viewer-actions">
                    <button type="button" class="btn btn-secondary" on:click=move |_| request_back(ctx)>
                        "Cerrar"
                    </button>
                </div>
            </main>
        }
        .into_any();
    };
    let save_ref = NodeRef::<html::Button>::new();
    let share_ref = NodeRef::<html::Button>::new();
    let close_ref = NodeRef::<html::Button>::new();

    Effect::new(move |_| {
        spawn_local(async move {
            sleep_ms(0).await;
            if let Some(button) = close_ref.get_untracked() {
                let _ = button.focus();
            }
        });
    });

    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        let key = ev.key();
        if key == "Escape" {
            ev.prevent_default();
            request_back(ctx);
            return;
        }
        if key != "Tab" {
            return;
        }
        let elements: Vec<web_sys::Element> =
            [save_ref.get_untracked(), share_ref.get_untracked(), close_ref.get_untracked()]
                .into_iter()
                .flatten()
                .map(|button| button.unchecked_into::<web_sys::Element>())
                .collect();
        if elements.is_empty() {
            return;
        }
        let active = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element());
        let current = active
            .as_ref()
            .and_then(|a| elements.iter().position(|el| el == a));
        let next = match (current, ev.shift_key()) {
            (Some(i), false) => (i + 1) % elements.len(),
            (Some(i), true) => (i + elements.len() - 1) % elements.len(),
            (None, false) => 0,
            (None, true) => elements.len() - 1,
        };
        ev.prevent_default();
        if let Some(html) = elements[next].dyn_ref::<web_sys::HtmlElement>() {
            let _ = html.focus();
        }
    };

    view! {
        <main class="screen viewer" data-viewer="true" on:keydown=on_keydown>
            <header class="topbar sub">
                <h1 class="title" tabindex="-1">"Foto"</h1>
            </header>
            <div class="viewer-stage">
                <img src=src alt="Foto de la comida" />
            </div>
            <div class="viewer-actions">
                <button
                    type="button"
                    class="btn btn-secondary"
                    node_ref=save_ref
                    disabled=move || ctx.photo_busy.get()
                    on:click=move |_| save_photo_action(ctx)
                >
                    {move || if ctx.photo_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                    "Guardar en la galería"
                </button>
                <button
                    type="button"
                    class="btn btn-secondary"
                    node_ref=share_ref
                    disabled=move || ctx.photo_busy.get()
                    on:click=move |_| share_photo_action(ctx)
                >
                    "Compartir"
                </button>
                <button
                    type="button"
                    class="btn btn-secondary"
                    node_ref=close_ref
                    on:click=move |_| request_back(ctx)
                >
                    "Cerrar"
                </button>
            </div>
            {move || ctx.photo_message.get().map(|msg| view! {
                <p class="help viewer-msg" role="status">{msg}</p>
            })}
            {move || ctx.photo_error.get().map(|msg| view! {
                <p class="help viewer-msg" role="alert" style="color:var(--danger)">{msg}</p>
            })}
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

fn voz_dialog_copy(copy: logic::VoiceDialogCopy) -> ConfirmDialogCopy {
    ConfirmDialogCopy::new(copy.title, copy.body, copy.safe, copy.danger)
}

fn refresh_voz_models(ctx: Ctx) {
    spawn_local(async move {
        match bridge::stt_models_list().await {
            Ok(mut models) => {
                sort_voice_models(&mut models);
                let downloading: HashSet<String> = models
                    .iter()
                    .filter(|m| m.state == "downloading")
                    .map(|m| m.id.clone())
                    .collect();
                ctx.voz_progress
                    .update(|progress| progress.retain(|id, _| downloading.contains(id)));
                ctx.voz_list_error.set(None);
                ctx.voz_models.set(models);
            }
            Err(message) => ctx.voz_list_error.set(Some(message)),
        }
    });
}

fn open_voz(ctx: Ctx) {
    ctx.voz_return.set(Screen::Ajustes);
    open_voz_common(ctx);
}

fn open_voz_from_text(ctx: Ctx) {
    ctx.voz_return.set(Screen::Texto);
    open_voz_common(ctx);
}

fn open_voz_common(ctx: Ctx) {
    ctx.voz_errors.update(|errors| errors.clear());
    ctx.voz_list_error.set(None);
    ctx.voz_confirm.set(None);
    ctx.voz_confirm_action.set(None);
    refresh_voz_models(ctx);
    nav(ctx, NavOp::Push(Screen::Voz));
}

fn start_model_download(ctx: Ctx, id: String) {
    match download_gate(&ctx.voz_models.get_untracked(), &id) {
        DownloadGate::Allow => {}
        DownloadGate::Busy(_) => {
            ctx.voz_errors.update(|errors| {
                errors.insert(
                    id,
                    "Hay otra descarga en curso. Espera a que termine o cancélala.".into(),
                );
            });
            return;
        }
        DownloadGate::AlreadyInstalled | DownloadGate::Unknown => return,
    }
    ctx.voz_errors.update(|errors| {
        errors.remove(&id);
    });
    ctx.voz_models.update(|models| {
        if let Some(model) = models.iter_mut().find(|m| m.id == id) {
            model.state = "downloading".into();
            model.progress = Some(0);
        }
    });
    ctx.voz_progress.update(|progress| {
        progress.remove(&id);
    });
    spawn_local(async move {
        let result = bridge::stt_model_download(&id).await;
        if let Err(message) = result
            && message != "Se canceló la descarga."
        {
            ctx.voz_errors.update(|errors| {
                errors.insert(id.clone(), message);
            });
        }
        if let Ok(mut models) = bridge::stt_models_list().await {
            sort_voice_models(&mut models);
            ctx.voz_models.set(models);
        }
    });
}

fn select_voice_model(ctx: Ctx, id: String) {
    spawn_local(async move {
        if let Err(message) = bridge::stt_model_select(&id).await {
            ctx.voz_errors.update(|errors| {
                errors.insert(id.clone(), message);
            });
        }
        if let Ok(mut models) = bridge::stt_models_list().await {
            sort_voice_models(&mut models);
            ctx.voz_models.set(models);
        }
    });
}

fn request_cancel_download(ctx: Ctx, model: &VoiceModel) {
    let downloaded = progress_bytes_for_model(
        model,
        ctx.voz_progress.with(|progress| progress.get(&model.id).copied()),
    )
    .0;
    let copy = cancel_download_dialog_copy(model, downloaded);
    ctx.voz_confirm_action
        .set(Some(VozConfirmAction::CancelDownload(model.id.clone())));
    ctx.voz_confirm.set(Some(voz_dialog_copy(copy)));
}

fn request_delete_model(ctx: Ctx, model: &VoiceModel) {
    let copy = delete_model_dialog_copy(model);
    ctx.voz_confirm_action
        .set(Some(VozConfirmAction::Delete(model.id.clone())));
    ctx.voz_confirm.set(Some(voz_dialog_copy(copy)));
}

fn run_voz_confirm_danger(ctx: Ctx) {
    let action = ctx.voz_confirm_action.get_untracked();
    ctx.voz_confirm_action.set(None);
    let Some(action) = action else {
        return;
    };
    spawn_local(async move {
        match action {
            VozConfirmAction::CancelDownload(id) => {
                if let Err(message) = bridge::stt_model_cancel_download(&id).await {
                    ctx.voz_errors.update(|errors| {
                        errors.insert(id.clone(), message);
                    });
                }
                sleep_ms(150).await;
            }
            VozConfirmAction::Delete(id) => {
                if let Err(message) = bridge::stt_model_delete(&id).await {
                    ctx.voz_errors.update(|errors| {
                        errors.insert(id.clone(), message);
                    });
                }
            }
        }
        if let Ok(mut models) = bridge::stt_models_list().await {
            sort_voice_models(&mut models);
            ctx.voz_models.set(models);
        }
    });
}

fn open_voice_test(ctx: Ctx, model: &VoiceModel) {
    #[cfg(feature = "dictation")]
    {
        abort_dictation(ctx);
        ctx.dictation_error.set(None);
        ctx.dictation_permission_denied.set(false);
        ctx.dictation_machine.set(DictationMachine::new());
        ctx.dictation_elapsed_ms.set(0);
        ctx.dictation_transcribe_ms.set(0);
        ctx.dictation_level.set(0.0);
    }
    ctx.voz_test_model
        .set(Some((model.id.clone(), model.name.clone())));
    ctx.voz_test_result.set(None);
    nav(ctx, NavOp::Push(Screen::VozPrueba));
}

fn voice_card(ctx: Ctx, model: VoiceModel) -> AnyView {
    let state = voice_card_state(&model);
    let id = model.id.clone();
    let id_err = id.clone();
    let id_gate = id.clone();
    let id_download = id.clone();
    let id_select = id.clone();
    let model_cancel = model.clone();
    let model_test = model.clone();
    let model_delete = model.clone();
    let name = model.name.clone();
    let description = model.description.clone();
    let recommended = model.recommended;
    let experimental = model.experimental;
    let card_class = if state == VoiceCardState::InstalledSelected {
        "model-card selected"
    } else {
        "model-card"
    };
    let mut tags: Vec<AnyView> = Vec::new();
    if recommended {
        tags.push(view! { <span class="tag">"Recomendado"</span> }.into_any());
    }
    if experimental {
        tags.push(view! { <span class="tag">"Experimental"</span> }.into_any());
    }
    let tags = tags.collect_view();

    let download_disabled = move || {
        ctx.voz_models.with(|models| match download_gate(models, &id_gate) {
            DownloadGate::Busy(active) => active != id_gate,
            _ => false,
        })
    };
    let on_download = move |_| start_model_download(ctx, id_download.clone());
    let on_select = move |_| select_voice_model(ctx, id_select.clone());
    let download_disabled_help = download_disabled.clone();
    let on_test = move |_| open_voice_test(ctx, &model_test);
    let on_delete = move |_| request_delete_model(ctx, &model_delete);
    let on_cancel_download = move |_| request_cancel_download(ctx, &model_cancel);

    let error_view = move || {
        ctx.voz_errors
            .with(|errors| errors.get(&id_err).cloned())
            .map(|message| {
                view! {
                    <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                }
                .into_any()
            })
    };

    let body = match state {
        VoiceCardState::Downloading => {
            let pct = normalize_progress_pct(model.progress.unwrap_or(0));
            let (downloaded, total) = progress_bytes_for_model(
                &model,
                ctx.voz_progress.with(|progress| progress.get(&id).copied()),
            );
            let label = download_progress_label(pct, downloaded, total);
            let progress_label = format!("Descargando {}", name);
            view! {
                <div
                    class="progress"
                    role="progressbar"
                    aria-label=progress_label
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow=pct.to_string()
                >
                    <span style=format!("width:{pct}%")></span>
                </div>
                <p class="model-state" role="status">{label}</p>
                <div class="model-actions">
                    <button type="button" class="btn btn-secondary" on:click=on_cancel_download>
                        "Cancelar descarga"
                    </button>
                </div>
            }.into_any()
        }
        VoiceCardState::InstalledSelected => view! {
            <p class="model-state" role="status">
                <svg aria-hidden="true" focusable="false"><use href="#i-check"></use></svg>
                "En uso"
            </p>
            <div class="model-actions">
                <button type="button" class="btn btn-secondary" on:click=on_test>
                    "Probar este modelo"
                </button>
                <button type="button" class="btn btn-danger-outline" on:click=on_delete>
                    "Borrar"
                </button>
            </div>
        }.into_any(),
        VoiceCardState::InstalledNotSelected => view! {
            <p class="model-state" role="status">
                <svg aria-hidden="true" focusable="false"><use href="#i-check"></use></svg>
                "Listo"
            </p>
            <div class="model-actions">
                <button type="button" class="btn btn-secondary" on:click=on_select>
                    "Usar este modelo"
                </button>
                <button type="button" class="btn btn-secondary" on:click=on_test>
                    "Probar este modelo"
                </button>
                <button type="button" class="btn btn-danger-outline" on:click=on_delete>
                    "Borrar"
                </button>
            </div>
        }.into_any(),
        VoiceCardState::NotInstalled => view! {
            {move || if download_disabled_help() {
                Some(view! {
                    <p class="help">"Hay otra descarga en curso. Espera a que termine o cancélala."</p>
                })
            } else {
                None
            }}
            <div class="model-actions">
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=download_disabled
                    on:click=on_download
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-download"></use></svg>
                    "Descargar"
                </button>
            </div>
        }.into_any(),
    };

    view! {
        <li class=card_class>
            <div class="model-head">
                <h2>{name}</h2>
                {tags}
            </div>
            <p class="model-desc">{description}</p>
            {body}
            {error_view}
        </li>
    }
    .into_any()
}

thread_local! {
    static VOICE_PROGRESS_LISTENER: RefCell<Option<bridge::ModelProgressListener>> =
        const { RefCell::new(None) };
    static VOICE_PROGRESS_ALIVE: Cell<bool> = const { Cell::new(false) };
}

#[component]
fn VoiceView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
    let on_safe = Callback::new(move |_: ()| {
        ctx.voz_confirm.set(None);
        ctx.voz_confirm_action.set(None);
    });
    let on_danger = Callback::new(move |_: ()| {
        ctx.voz_confirm.set(None);
        run_voz_confirm_danger(ctx);
    });

    VOICE_PROGRESS_ALIVE.with(|alive| alive.set(true));
    spawn_local(async move {
        let listener = bridge::listen_model_progress(move |evt| {
            let pct = if evt.total > 0 {
                clamp_progress_percent(evt.downloaded, evt.total)
            } else {
                normalize_progress_pct(evt.pct)
            };
            ctx.voz_progress
                .update(|progress| {
                    progress.insert(evt.id.clone(), (evt.downloaded, evt.total));
                });
            ctx.voz_models.update(|models| {
                if let Some(model) = models.iter_mut().find(|m| m.id == evt.id) {
                    model.state = "downloading".into();
                    model.progress = Some(pct);
                }
            });
        })
        .await;
        if let Some(listener) = listener {
            let alive = VOICE_PROGRESS_ALIVE.with(|alive| alive.get());
            if alive {
                VOICE_PROGRESS_LISTENER.with(|slot| {
                    *slot.borrow_mut() = Some(listener);
                });
            } else {
                drop(listener);
            }
        }
    });
    on_cleanup(move || {
        VOICE_PROGRESS_ALIVE.with(|alive| alive.set(false));
        VOICE_PROGRESS_LISTENER.with(|slot| {
            slot.borrow_mut().take();
        });
    });

    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Dictado de voz"</h1>
            </header>
            <div class="form">
                <p class="help">"El dictado funciona en tu teléfono, sin internet. Descarga un modelo para usarlo; puedes tener varios y cambiar cuando quieras."</p>
                {move || ctx.voz_list_error.get().map(|message| view! {
                    <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                })}
                <ul class="model-list" aria-label="Modelos de voz">
                    {move || {
                        ctx.voz_models
                            .get()
                            .into_iter()
                            .map(|model| voice_card(ctx, model))
                            .collect_view()
                    }}
                </ul>
            </div>
            <ConfirmDialog request=ctx.voz_confirm on_safe=on_safe on_danger=on_danger />
        </main>
    }
}


const TUTORIAL_KEY_EMPTY: &str = "Pega tu clave para continuar.";
const TUTORIAL_KEY_OTHER: &str = "No pude comprobar la clave. Vuelve a intentar.";

fn tutorial_step_of(screen: Screen) -> Option<u8> {
    match screen {
        Screen::Tutorial1 => Some(1),
        Screen::Tutorial2 => Some(2),
        Screen::Tutorial3 => Some(3),
        Screen::Tutorial4 => Some(4),
        _ => None,
    }
}

fn tutorial_screen_for_step(step: u8) -> Option<Screen> {
    match step {
        1 => Some(Screen::Tutorial1),
        2 => Some(Screen::Tutorial2),
        3 => Some(Screen::Tutorial3),
        4 => Some(Screen::Tutorial4),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum TutorialFinish {
    Home,
    Plan,
    Settings,
}

fn finish_tutorial(ctx: Ctx, target: TutorialFinish) {
    let origin = ctx.screen.get_untracked();
    if tutorial_step_of(origin).is_none() {
        return;
    }
    spawn_local(async move {
        let _ = bridge::tutorial_set_state("done").await;
        if ctx.screen.get_untracked() != origin {
            return;
        }
        nav(ctx, NavOp::ResetToHome);
        match target {
            TutorialFinish::Home => {}
            TutorialFinish::Plan => open_plan(ctx),
            TutorialFinish::Settings => open_settings(ctx),
        }
    });
}

fn go_tutorial_step(ctx: Ctx, from: Screen, step: u8, target: Screen) {
    spawn_local(async move {
        let _ = bridge::tutorial_set_state(&step.to_string()).await;
        if ctx.screen.get_untracked() != from {
            return;
        }
        nav(ctx, NavOp::Push(target));
    });
}

fn tutorial_check_key_clicked(ctx: Ctx) {
    if ctx.tutorial_busy.get_untracked() {
        return;
    }
    let key = logic::normalize_tutorial_key(&ctx.tutorial_key.get_untracked());
    if key.is_empty() {
        ctx.tutorial_error.set(Some(TUTORIAL_KEY_EMPTY.to_string()));
        return;
    }
    ctx.tutorial_error.set(None);
    ctx.tutorial_busy.set(true);
    let seq = ctx.tutorial_seq.get_untracked().wrapping_add(1);
    ctx.tutorial_seq.set(seq);
    spawn_local(async move {
        // Persist step 3 first so the backend can verify where the person is.
        let _ = bridge::tutorial_set_state("3").await;
        if ctx.tutorial_seq.get_untracked() != seq
            || ctx.screen.get_untracked() != Screen::Tutorial3
        {
            return;
        }
        match bridge::tutorial_check_key(&key).await {
            Ok(()) => {
                if ctx.tutorial_seq.get_untracked() != seq
                    || ctx.screen.get_untracked() != Screen::Tutorial3
                {
                    return;
                }
                match bridge::tutorial_save_key(&key).await {
                    Ok(result) if result.saved => {
                        if ctx.tutorial_seq.get_untracked() != seq
                            || ctx.screen.get_untracked() != Screen::Tutorial3
                        {
                            return;
                        }
                        ctx.tutorial_busy.set(false);
                        ctx.tutorial_key.set(String::new());
                        ctx.tutorial_reveal.set(false);
                        ctx.tutorial_ready.set(true);
                        nav(ctx, NavOp::Push(Screen::Tutorial4));
                    }
                    Ok(_) | Err(_) => {
                        if ctx.tutorial_seq.get_untracked() == seq
                            && ctx.screen.get_untracked() == Screen::Tutorial3
                        {
                            ctx.tutorial_busy.set(false);
                            ctx.tutorial_error.set(Some(TUTORIAL_KEY_OTHER.to_string()));
                        }
                    }
                }
            }
            Err(message) => {
                if ctx.tutorial_seq.get_untracked() != seq
                    || ctx.screen.get_untracked() != Screen::Tutorial3
                {
                    return;
                }
                ctx.tutorial_busy.set(false);
                ctx.tutorial_error.set(Some(message));
            }
        }
    });
}

fn start_tutorial_from_settings(ctx: Ctx) {
    ctx.tutorial_key.set(String::new());
    ctx.tutorial_reveal.set(false);
    ctx.tutorial_busy.set(false);
    ctx.tutorial_error.set(None);
    let seq = ctx.tutorial_seq.get_untracked().wrapping_add(1);
    ctx.tutorial_seq.set(seq);
    spawn_local(async move {
        let ready = match bridge::tutorial_begin().await {
            Ok(dto) => dto.has_ai_ready,
            Err(_) => {
                ctx.form.with(|f| f.providers.iter().any(|p| p.has_api_key))
                    || ctx.free_ai.active.get_untracked()
            }
        };
        if ctx.screen.get_untracked() != Screen::Ajustes {
            return;
        }
        ctx.tutorial_ready.set(ready);
        nav(ctx, NavOp::Push(Screen::Tutorial1));
    });
}

fn tutorial_topbar(ctx: Ctx, step: u8, with_back: bool) -> AnyView {
    let skip = move |_| finish_tutorial(ctx, TutorialFinish::Home);
    view! {
        <header class="topbar tutorial-bar">
            {if with_back {
                view! {
                    <button type="button" class="icon-btn" aria-label="Paso anterior" on:click=move |_| request_back(ctx)>
                        <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                    </button>
                }.into_any()
            } else {
                view! { <img class="brand-logo" src="img/logo.svg" alt="sôma" /> }.into_any()
            }}
            <span class="tutorial-count">{format!("Paso {step} de 4")}</span>
            <button type="button" class="btn-text" on:click=skip>"Saltar"</button>
        </header>
    }
    .into_any()
}

fn tutorial_open_ai_studio(ctx: Ctx) {
    spawn_local(async move {
        if let Err(message) = bridge::open_ai_studio().await {
            ctx.tutorial_error.set(Some(message));
        }
    });
}

#[component]
fn Tutorial1View(ctx: Ctx) -> impl IntoView {
    let next = move |_| go_tutorial_step(ctx, Screen::Tutorial1, 2, Screen::Tutorial2);
    view! {
        <main class="screen tutorial">
            {tutorial_topbar(ctx, 1, false)}
            <h1 class="title tutorial-title" tabindex="-1">"Tómale foto a tu plato"</h1>
            <p class="tutorial-lead">"sôma reconoce lo que hay y calcula las calorías. Tú revisas, corriges si hace falta y guardas."</p>
            <figure class="tutorial-example">
                <img src="img/almuerzo.svg" alt="" />
                <figcaption>"Ejemplo"</figcaption>
                <ul>
                    <li><span>"Arroz blanco, 150 g"</span><b>"195 kcal"</b></li>
                    <li><span>"Pollo a la plancha, 120 g"</span><b>"198 kcal"</b></li>
                    <li><span>"Ensalada, 80 g"</span><b>"20 kcal"</b></li>
                    <li><span>"Jugo de mora, 200 ml"</span><b>"90 kcal"</b></li>
                </ul>
            </figure>
            <nav class="dock">
                <button type="button" class="btn btn-primary" on:click=next>"Siguiente"</button>
            </nav>
        </main>
    }
}

#[component]
fn Tutorial2View(ctx: Ctx) -> impl IntoView {
    let next = move |_| go_tutorial_step(ctx, Screen::Tutorial2, 3, Screen::Tutorial3);
    view! {
        <main class="screen tutorial">
            {tutorial_topbar(ctx, 2, true)}
            <h1 class="title tutorial-title" tabindex="-1">"Cuatro formas de anotar"</h1>
            <p class="tutorial-lead">"Están siempre abajo, en la pantalla de inicio."</p>
            <ul class="tutorial-ways">
                <li>
                    <svg aria-hidden="true" focusable="false"><use href="#i-camera"></use></svg>
                    <div><b>"Tomar foto"</b><p>"Con el plato servido, desde arriba."</p></div>
                </li>
                <li>
                    <svg aria-hidden="true" focusable="false"><use href="#i-gallery"></use></svg>
                    <div><b>"Elegir de la galería"</b><p>"Si ya tomaste la foto antes."</p></div>
                </li>
                <li>
                    <svg aria-hidden="true" focusable="false"><use href="#i-pencil"></use></svg>
                    <div><b>"Escribir o dictar"</b><p>"Por ejemplo: «dos arepas con queso»."</p></div>
                </li>
                <li>
                    <svg aria-hidden="true" focusable="false"><use href="#i-barcode"></use></svg>
                    <div><b>"Escanear el código de barras"</b><p>"Para productos empacados, incluso sin clave de IA."</p></div>
                </li>
            </ul>
            <nav class="dock">
                <button type="button" class="btn btn-primary" on:click=next>"Siguiente"</button>
            </nav>
        </main>
    }
}

#[component]
fn Tutorial3View(ctx: Ctx) -> impl IntoView {
    let open_ai = move |_| tutorial_open_ai_studio(ctx);
    let key_input = move |ev: web_sys::Event| {
        ctx.tutorial_key.set(event_value(&ev));
        ctx.tutorial_error.set(None);
    };
    let toggle_reveal = move |_| ctx.tutorial_reveal.update(|v| *v = !*v);
    let check = move |_| tutorial_check_key_clicked(ctx);
    let now_later = move |_| go_tutorial_step(ctx, Screen::Tutorial3, 4, Screen::Tutorial4);
    let already_ready_next = move |_| {
        if ctx.screen.get_untracked() == Screen::Tutorial3 {
            go_tutorial_step(ctx, Screen::Tutorial3, 4, Screen::Tutorial4);
        }
    };
    let other_keys = move |_| finish_tutorial(ctx, TutorialFinish::Settings);
    view! {
        <main class="screen tutorial">
            {tutorial_topbar(ctx, 3, true)}
            <h1 class="title tutorial-title" tabindex="-1">"Consigue tu clave gratis"</h1>
            {move || if ctx.tutorial_ready.get() {
                view! {
                    <p class="tutorial-lead" role="status">"Ya tienes la IA lista."</p>
                    <nav class="dock">
                        <button type="button" class="btn btn-primary wide" on:click=already_ready_next>"Siguiente"</button>
                    </nav>
                }.into_any()
            } else {
                view! {
                    <p class="tutorial-lead">"Es como una contraseña que le permite a sôma usar la IA de Google. Se hace una sola vez."</p>
                    <ol class="tutorial-steps">
                        <li>
                            <div>
                                <b>"Abre la página de Google"</b>
                                <p>"Entra con tu cuenta de Google y acepta las condiciones. Debes tener 18 años o más."</p>
                                <button type="button" class="btn btn-secondary" on:click=open_ai>"Abrir Google AI Studio"</button>
                            </div>
                        </li>
                        <li>
                            <div>
                                <b>"Copia la clave"</b>
                                <p>"Si ya aparece una, cópiala. Si no, toca «Crear clave de API» (o «Create API key») y cópiala."</p>
                            </div>
                        </li>
                        <li>
                            <div>
                                <b>"Vuelve a sôma y pégala"</b>
                                <div class="field">
                                    <label for="tutorial-key">"Tu clave de Gemini"</label>
                                    <div class="input">
                                        <input
                                            id="tutorial-key"
                                            type=move || if ctx.tutorial_reveal.get() { "text" } else { "password" }
                                            autocomplete="off"
                                            autocapitalize="off"
                                            spellcheck="false"
                                            placeholder="Pega aquí la clave"
                                            prop:value=move || ctx.tutorial_key.get()
                                            on:input=key_input
                                        />
                                        <button
                                            type="button"
                                            aria-label=move || if ctx.tutorial_reveal.get() { "Ocultar clave" } else { "Mostrar clave" }
                                            aria-controls="tutorial-key"
                                            on:click=toggle_reveal
                                        >
                                            {move || if ctx.tutorial_reveal.get() { "Ocultar" } else { "Mostrar" }}
                                        </button>
                                    </div>
                                    <p class="help">"Se guarda cifrada solo en este teléfono."</p>
                                </div>
                            </div>
                        </li>
                    </ol>
                    <p class="help tutorial-note">"Con la clave gratuita, Google puede leer y usar lo que envías para mejorar sus productos, así que evita las fotos con personas o documentos."</p>
                    {move || ctx.tutorial_error.get().map(|message| view! {
                        <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                    })}
                    <button type="button" class="btn-text tutorial-other" on:click=other_keys>"Tengo clave de OpenAI o Anthropic"</button>
                    <nav class="dock">
                        <button type="button" class="btn btn-secondary" on:click=now_later>"Ahora no"</button>
                        <button
                            type="button"
                            class="btn btn-primary wide"
                            class:loading=move || ctx.tutorial_busy.get()
                            disabled=move || ctx.tutorial_busy.get()
                            on:click=check
                        >
                            {move || if ctx.tutorial_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                            "Comprobar clave"
                        </button>
                    </nav>
                }.into_any()
            }}
        </main>
    }
}

#[component]
fn Tutorial4View(ctx: Ctx) -> impl IntoView {
    let later = move |_| finish_tutorial(ctx, TutorialFinish::Home);
    let create_plan = move |_| finish_tutorial(ctx, TutorialFinish::Plan);
    view! {
        <main class="screen tutorial">
            {tutorial_topbar(ctx, 4, true)}
            <h1 class="title tutorial-title" tabindex="-1">"Tu meta del día"</h1>
            <p class="tutorial-lead">"Con tu peso, estatura y actividad, sôma calcula cuántas calorías te convienen. Sin plan, usa una meta provisional de 2.000 kcal."</p>
            <ul class="facts">
                <li>"El número grande del inicio es lo que te queda por comer hoy."</li>
                <li>"Las cantidades son estimaciones y no reemplazan a un profesional de la salud."</li>
                <li>"Puedes volver a ver este tutorial en Ajustes."</li>
            </ul>
            <nav class="dock">
                <button type="button" class="btn btn-secondary" on:click=later>"Más tarde"</button>
                <button type="button" class="btn btn-primary wide" on:click=create_plan>"Crear mi plan"</button>
            </nav>
        </main>
    }
}

#[component]
fn SettingsView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
    let provider_change = move |ev: web_sys::Event| {
        let value = event_select_value(&ev);
        ctx.form.update(|f| {
            f.provider = value;
            f.model_error = None;
            f.reveal = false;
        });
        ctx.settings_models_msg.set(None);
        ctx.settings_models_error.set(None);
    };
    let is_soma = move || {
        ctx.form.with(|f| {
            let idx = current_provider_index(f);
            f.providers
                .get(idx)
                .is_some_and(|entry| entry.provider == "soma")
        })
    };
    let on_key_safe = Callback::new(move |_| {
        ctx.settings_key_target.set(None);
    });
    let on_key_danger = Callback::new(move |_| confirm_delete_ai_key(ctx));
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
                    <label for="provider">"Proveedor de IA"</label>
                    <div class="input">
                        <select id="provider" aria-describedby="provider-help" on:change=provider_change>
                            {move || {
                                let form = ctx.form.get();
                                let current = form.provider.clone();
                                form.providers
                                    .into_iter()
                                    .map(|entry| {
                                        let selected = entry.provider == current;
                                        view! {
                                            <option value=entry.provider.clone() selected=selected>
                                                {entry.label}
                                            </option>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </select>
                    </div>
                    <p class="help" id="provider-help">"Elige el servicio de IA. Cada proveedor guarda su propia clave en este teléfono."</p>
                </div>
                {move || (!is_soma()).then(|| view! { <ProviderFields ctx=ctx /> })}
                {move || is_soma().then(|| view! {
                    <div class="field" aria-label="IA gratis de sôma">
                        <span class="field-label">"IA gratis de sôma"</span>
                        {if ctx.free_ai.active.get() {
                            view! {
                                <p class="help">"Activa en este teléfono"</p>
                                <button
                                    type="button"
                                    class="btn btn-secondary"
                                    class:loading=move || ctx.free_ai.busy.get()
                                    disabled=move || ctx.free_ai.busy.get()
                                    on:click=move |_| request_free_ai_deactivate(ctx)
                                >
                                    {move || if ctx.free_ai.busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                                    {move || if ctx.free_ai.busy.get() { "Desactivando…" } else { "Desactivar" }}
                                </button>
                            }
                            .into_any()
                        } else {
                            view! {
                                <p class="help">"La IA gratis no está activada en este teléfono."</p>
                                <button
                                    type="button"
                                    class="btn btn-primary"
                                    on:click=move |_| open_ia_gratis(ctx)
                                >"Activar IA gratis"</button>
                            }
                            .into_any()
                        }}
                        {move || ctx.free_ai.error.get().map(|message| view! {
                            <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                        })}
                    </div>
                })}
                <div class="field">
                    <span class="field-label">"Ajuste adaptativo"</span>
                    <div class="toggle-row">
                        <div>
                            <h2 id="adaptive-sw-l">"Ajuste adaptativo"</h2>
                            <p id="adaptive-sw-d">"Ajusta tu gasto con tu peso e ingesta registrados. Apágalo para usar solo la fórmula."</p>
                        </div>
                        <button
                            type="button"
                            class="switch"
                            class:on=move || ctx.form.with(|f| f.adaptive)
                            role="switch"
                            aria-checked=move || if ctx.form.with(|f| f.adaptive) { "true" } else { "false" }
                            aria-labelledby="adaptive-sw-l"
                            aria-describedby="adaptive-sw-d"
                            on:click=move |_| ctx.form.update(|f| f.adaptive = !f.adaptive)
                        ><span></span></button>
                    </div>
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
                                    {move || if ctx.update_busy.get() { Some(view! {
                                        <button class="btn btn-secondary" type="button" on:click=move |_| request_cancel_update(ctx)>
                                            "Cancelar descarga"
                                        </button>
                                    }) } else { None }}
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
                <button type="button" class="nav-row" on:click=move |_| open_voz(ctx)>
                    <span>
                        <strong>"Dictado de voz"</strong>
                        <small>{move || voice_settings_summary(&ctx.voz_models.get())}</small>
                    </span>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                {move || {
                    ctx.cloud.status.get().filter(|s| s.available).map(|status| {
                        let subtitle = cloud_settings_subtitle(&status.state, status.email.as_deref());
                        view! {
                            <button type="button" class="nav-row" on:click=move |_| open_cloud(ctx)>
                                <span>
                                    <strong>"Cuenta y nube"</strong>
                                    <small>{subtitle}</small>
                                </span>
                                <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                            </button>
                        }
                    })
                }}
                <button type="button" class="nav-row" on:click=move |_| start_tutorial_from_settings(ctx)>
                    <span>
                        <strong>"Ver el tutorial"</strong>
                        <small>"Vuelve a ver cómo funciona sôma"</small>
                    </span>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <button type="button" class="nav-row" on:click=move |_| open_datos(ctx)>
                    <span>
                        <strong>"Tus datos"</strong>
                        <small>"Exportar e importar en un archivo"</small>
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
            <ConfirmDialog request=ctx.settings_key_confirm on_safe=on_key_safe on_danger=on_key_danger />
        </main>
    }
}

#[component]
fn ProviderFields(ctx: Ctx) -> impl IntoView {
    let key_input = move |ev: web_sys::Event| {
        let text = event_value(&ev);
        ctx.form.update(|f| {
            let idx = current_provider_index(f);
            if let Some(entry) = f.providers.get_mut(idx) {
                entry.api_key = text;
            }
        });
    };
    let model_change = move |ev: web_sys::Event| {
        let value = event_select_value(&ev);
        ctx.form.update(|f| {
            let idx = current_provider_index(f);
            if let Some(entry) = f.providers.get_mut(idx) {
                entry.model = value;
            }
            f.model_error = None;
        });
    };
    let toggle_reveal = move |_| {
        ctx.form.update(|f| f.reveal = !f.reveal);
    };
    let current_label = move || {
        ctx.form.with(|f| {
            let idx = current_provider_index(f);
            f.providers
                .get(idx)
                .map(|entry| entry.label.clone())
                .unwrap_or_else(|| "Gemini".into())
        })
    };
    let key_placeholder = move || {
        ctx.form.with(|f| {
            let idx = current_provider_index(f);
            match f.providers.get(idx) {
                Some(entry) if entry.has_api_key && entry.api_key.is_empty() => "Clave guardada",
                _ => "",
            }
        })
    };
    let key_saved_visible = move || {
        ctx.form.with(|f| {
            let idx = current_provider_index(f);
            f.providers
                .get(idx)
                .is_some_and(|entry| entry.has_api_key && entry.api_key.is_empty())
        })
    };
    let key_help = move || {
        let name = current_label();
        let base = match name.as_str() {
            "OpenAI" => "Créala en platform.openai.com. Se guarda solo en este teléfono.",
            "Anthropic" => "Créala en console.anthropic.com. Se guarda solo en este teléfono.",
            _ => "Créala en aistudio.google.com. Se guarda solo en este teléfono.",
        };
        if key_saved_visible() {
            format!("Clave guardada en este teléfono. Déjala vacía para conservarla. {base}")
        } else {
            base.to_string()
        }
    };
    let model_help = move || {
        ctx.form.with(|f| {
            if let Some(error) = f.model_error.clone() {
                return error;
            }
            let idx = current_provider_index(f);
            f.providers
                .get(idx)
                .and_then(|entry| entry.model_notice.clone())
                .unwrap_or_else(|| {
                    "Lista curada para este proveedor. Usa «Actualizar lista» para consultar los modelos disponibles."
                        .into()
                })
        })
    };
    let web_research_note = move || {
        ctx.form.with(|f| {
            let idx = current_provider_index(f);
            f.providers
                .get(idx)
                .is_some_and(|entry| !entry.web_research_supported)
        })
        .then_some("La búsqueda en la web solo está disponible con Gemini; con este proveedor los alimentos quedan como «Estimado».")
    };
    let has_saved_key = move || {
        ctx.form.with(|f| {
            let idx = current_provider_index(f);
            f.providers.get(idx).is_some_and(|entry| entry.has_api_key)
        })
    };
    view! {
        <div class="field">
            <label for="key">{move || format!("Clave de {}", current_label())}</label>
            <div class="input">
                <input
                    id="key"
                    type=move || if ctx.form.with(|f| f.reveal) { "text" } else { "password" }
                    aria-describedby="key-help"
                    placeholder=key_placeholder
                    prop:value=move || {
                        ctx.form.with(|f| {
                            let idx = current_provider_index(f);
                            f.providers
                                .get(idx)
                                .map(|entry| entry.api_key.clone())
                                .unwrap_or_default()
                        })
                    }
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
            {move || key_saved_visible().then(|| view! {
                <p class="help" id="key-saved" role="status">"Clave guardada en este teléfono."</p>
            })}
            {move || has_saved_key().then(|| view! {
                <button
                    type="button"
                    class="btn btn-secondary"
                    on:click=move |_| request_delete_key_confirm(ctx)
                >
                    "Quitar clave"
                </button>
            })}
            {move || ctx.settings_key_error.get().map(|message| view! {
                <p class="help" role="alert" style="color:var(--danger)">{message}</p>
            })}
            <p class="help" id="key-help">{key_help}</p>
        </div>
        <div class="field" class:invalid=move || ctx.form.with(|f| f.model_error.is_some())>
            <label for="model">"Modelo"</label>
            <div class="input">
                <select
                    id="model"
                    aria-describedby="model-help"
                    aria-invalid=move || if ctx.form.with(|f| f.model_error.is_some()) { "true" } else { "false" }
                    on:change=model_change
                >
                    {move || {
                        let form = ctx.form.get();
                        let idx = current_provider_index(&form);
                        let Some(entry) = form.providers.get(idx).cloned() else {
                            return Vec::new().collect_view();
                        };
                        let mut options: Vec<ModelOptionDto> = entry.models.clone();
                        if !entry.model.is_empty()
                            && !options.iter().any(|option| option.id == entry.model)
                        {
                            options.push(ModelOptionDto {
                                id: entry.model.clone(),
                                label: entry.model.clone(),
                            });
                        }
                        let current = entry.model.clone();
                        options
                            .into_iter()
                            .map(|option| {
                                let selected = option.id == current;
                                view! {
                                    <option value=option.id.clone() selected=selected>
                                        {option.label}
                                    </option>
                                }
                            })
                            .collect_view()
                    }}
                </select>
            </div>
            <button
                type="button"
                class="btn btn-secondary"
                class:loading=move || ctx.settings_models_busy.get()
                disabled=move || ctx.settings_models_busy.get()
                on:click=move |_| refresh_ai_models_for_settings(ctx)
            >
                {move || if ctx.settings_models_busy.get() { "Actualizando…" } else { "Actualizar lista" }}
            </button>
            {move || ctx.settings_models_msg.get().map(|message| view! {
                <p class="help" role="status">{message}</p>
            })}
            {move || ctx.settings_models_error.get().map(|message| view! {
                <p class="help" role="alert" style="color:var(--danger)">{message}</p>
            })}
            <p class="help" id="model-help" role=move || if ctx.form.with(|f| f.model_error.is_some()) { "alert" } else { "" }>{model_help}</p>
        </div>
        <div class="field">
            <span class="field-label">"Investigar en la web"</span>
            <div class="toggle-row">
                <div>
                    <h2 id="web-research-sw-l">"Investigar en la web"</h2>
                    <p id="web-research-sw-d">"Busca calorías y macros en internet para cada alimento. Apágalo para usar solo la estimación del modelo."</p>
                    {move || web_research_note().map(|note| view! {
                        <p class="help" id="web-research-note">{note}</p>
                    })}
                </div>
                <button
                    type="button"
                    class="switch"
                    class:on=move || ctx.form.with(|f| f.web_research)
                    role="switch"
                    aria-checked=move || if ctx.form.with(|f| f.web_research) { "true" } else { "false" }
                    aria-labelledby="web-research-sw-l"
                    aria-describedby="web-research-sw-d"
                    on:click=move |_| ctx.form.update(|f| f.web_research = !f.web_research)
                ><span></span></button>
            </div>
        </div>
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

fn optional_measures(ctx: Ctx, neck_id: &'static str, hip_id: &'static str) -> impl IntoView {
    let has_values = move || ctx.body.with(|f| !f.neck.trim().is_empty() || !f.hip.trim().is_empty());
    let has_error = move || {
        ctx.body.with(|f| {
            field_error(f, Field::Neck).is_some() || field_error(f, Field::Hip).is_some()
        })
    };
    // The group only ever opens by itself: clearing a field to retype it must not hide it.
    let open = RwSignal::new(untrack(has_values) || untrack(has_error));
    let has_values = Memo::new(move |_| has_values());
    Effect::new(move |_| {
        if has_values.get() {
            open.set(true);
        }
    });
    Effect::new(move |_| {
        if has_error() {
            open.set(true);
        }
    });
    let sync_open = move |ev: web_sys::Event| {
        open.set(event_target::<web_sys::Element>(&ev).has_attribute("open"));
    };
    view! {
        <details class="optional-measures" prop:open=move || open.get() on:toggle=sync_open>
            <summary>"Medidas opcionales"</summary>
            <p class="help">"Sirven para estimar tu porcentaje de grasa. Si no las sabes, déjalas vacías."</p>
            <div class="field-grid">
                {body_input(ctx, Field::Neck, neck_id, "Cuello", "Mide justo debajo de la nuez, sin apretar.", "decimal", "cm")}
                {body_input(ctx, Field::Hip, hip_id, "Cadera", "Mide la parte más ancha de los glúteos. Solo se usa en mujeres.", "decimal", "cm")}
            </div>
        </details>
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
    let back = move |_| request_back(ctx);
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
                    p.tdee_formula,
                    p.applied_daily_adjustment_kcal,
                )
            })
        })
    };
    let observed = move || {
        ctx.overview.with(|o| {
            o.plan.as_ref().and_then(|p| {
                p.tdee_observed
                    .map(|kcal| (kcal, p.adaptive_days, p.adaptive_confidence))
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
    let today = bridge::today_local_ymd();
    let (birth_min, birth_max) = birth_date_bounds(&today).unwrap_or_default();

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
            {move || observed().map(|(kcal, days, confidence)| view! {
                <dl class="summary">
                    <div><dt>"Gasto observado"</dt><dd>{format!("{} kcal", fmt_number(kcal))}</dd></div>
                </dl>
                <p class="hint">{adaptive_basis_line(days, confidence)}</p>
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
                <div class="field" class:invalid=move || ctx.body.with(|f| field_error(f, Field::Birth).is_some())>
                    <label for="birth">"Fecha de nacimiento"</label>
                    <div class="input">
                        <input
                            id="birth"
                            type="date"
                            min=birth_min
                            max=birth_max
                            aria-describedby="birth-help"
                            aria-invalid=move || if ctx.body.with(|f| field_error(f, Field::Birth).is_some()) { "true" } else { "false" }
                            prop:value=move || ctx.body.with(|f| f.birth.clone())
                            on:input=move |ev| {
                                let value = event_value(&ev);
                                ctx.body.update(|f| {
                                    f.birth = value;
                                    f.error = None;
                                });
                            }
                        />
                    </div>
                    <p class="help" id="birth-help" role=move || if ctx.body.with(|f| field_error(f, Field::Birth).is_some()) { "alert" } else { "" }>
                        {move || ctx.body.with(|f| field_error(f, Field::Birth)).unwrap_or_default()}
                    </p>
                </div>
                <div class="field-grid">
                    {body_input(ctx, Field::Height, "height", "Estatura", "", "decimal", "cm")}
                    {body_input(ctx, Field::Weight, "weight", "Peso", "", "decimal", "kg")}
                </div>
                <div class="field-grid">
                    {body_input(ctx, Field::Waist, "waist", "Cintura al ombligo", "Mide a la altura del ombligo, sin apretar.", "decimal", "cm")}
                    {body_input(ctx, Field::Target, "target", "Peso objetivo", "Opcional.", "decimal", "kg")}
                </div>
                {optional_measures(ctx, "neck", "hip")}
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
                    <div class="seg seg-words" role="radiogroup" aria-labelledby="goal-label">
                        {seg_button(ctx, "Perder grasa", |f| f.goal == "lose", |f| f.goal = "lose".into(), |_| false)}
                        {seg_button(ctx, "Mantener", |f| f.goal == "maintain", |f| f.goal = "maintain".into(), |_| false)}
                        {seg_button(ctx, "Ganar músculo", |f| f.goal == "gain", |f| f.goal = "gain".into(), |_| false)}
                    </div>
                </div>
                <div class="field">
                    <span id="pace-label" class="field-label">"¿Qué tan rápido?"</span>
                    <div class="seg seg-words" role="radiogroup" aria-labelledby="pace-label">
                        {seg_button(ctx, "Suave", |f| f.pace == 0.25, |f| f.pace = 0.25, is_maintain)}
                        {seg_button(ctx, "Recomendado", |f| f.pace == 0.5, |f| f.pace = 0.5, is_maintain)}
                        {seg_button(ctx, "Rápido", |f| f.pace == 0.75, |f| f.pace = 0.75, is_maintain)}
                    </div>
                    <p class="help">{move || ctx.body.with(|f| pace_help(&f.goal, f.pace))}</p>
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

fn progress_weight_measurements(ctx: Ctx) -> Vec<(String, f64)> {
    ctx.weight_series.with(|series| {
        series.as_ref().map(|s| {
            s.measurements
                .iter()
                .map(|m| (m.date.clone(), m.weight_kg))
                .collect::<Vec<_>>()
        })
    }).unwrap_or_else(|| {
        ctx.overview.with(|o| {
            o.measurements
                .iter()
                .map(|m| (m.date.clone(), m.weight_kg))
                .collect::<Vec<_>>()
        })
    })
}

fn trend_svg(ctx: Ctx) -> AnyView {
    let weights = progress_weight_measurements(ctx);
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

fn history_day_view(day: &bridge::HistoryDayDto) -> AnyView {
    let status = match &day.status {
        DayStatusDto::InGoal => HistoryDayStatus::InGoal,
        DayStatusDto::Over { excess_kcal } => HistoryDayStatus::Over(*excess_kcal),
        DayStatusDto::NoLog => HistoryDayStatus::NoLog,
    };
    let reading = history_day_reading(&day.date, day.kcal, status);
    let date = short_date(&day.date);
    let kcal_text = day
        .kcal
        .filter(|kcal| kcal.is_finite())
        .map(|kcal| format!("{} kcal", fmt_number(kcal)))
        .unwrap_or_else(|| "—".into());
    let status_text = history_status_label(status);
    let status_class = if matches!(status, HistoryDayStatus::Over(_)) {
        "hs over"
    } else {
        "hs"
    };
    view! {
        <div class="hist-row" role="group" aria-label=reading>
            <div><div class="date">{date}</div></div>
            <div class="vals">
                <div class="weight">{kcal_text}</div>
                <span class=status_class>{status_text}</span>
            </div>
        </div>
    }
    .into_any()
}

fn history_content(report: HistoryReportDto) -> AnyView {
    if !report.days.iter().any(|d| d.kcal.is_some()) {
        return view! {
            <div class="empty">
                <h2>"Sin registros todavía"</h2>
                <p>"Guarda comidas para ver tu consumo y tu racha en el tiempo."</p>
            </div>
        }
        .into_any();
    }
    let total_days = report.days.len();
    let in_goal_line = format!("{} de {}", report.days_in_goal, total_days);
    let over_line = fmt_number(f64::from(report.days_over));
    let average_line = history_average_label(report.average_kcal);
    let streak_line = history_streak_label(report.streak_days);
    let chart_days: Vec<HistoryChartDay> = report
        .days
        .iter()
        .map(|d| HistoryChartDay {
            date: d.date.clone(),
            kcal: d.kcal,
            goal_kcal: d.goal_kcal,
            over: matches!(d.status, DayStatusDto::Over { .. }),
        })
        .collect();
    let chart = history_chart_layout(&chart_days, report.days_over);
    let bars = chart
        .bars
        .iter()
        .map(|bar| {
            let fill = if bar.over { "#FF6B5E" } else { "#A3A3A3" };
            view! {
                <rect
                    x=format!("{:.1}", bar.x)
                    y=format!("{:.1}", bar.y)
                    width=format!("{:.1}", bar.width)
                    height=format!("{:.1}", bar.height)
                    rx="2"
                    fill=fill
                />
            }
        })
        .collect_view();
    let rows = report
        .days
        .iter()
        .rev()
        .map(history_day_view)
        .collect_view();
    let chart_aria = chart.aria_label.clone();
    let goal_label = chart.goal_label.clone();
    let top_label = chart.top_label.clone();
    let first_date = chart.first_date.clone();
    let last_date = chart.last_date.clone();
    view! {
        <dl class="summary">
            <div><dt>"Días en meta"</dt><dd>{in_goal_line}</dd></div>
            <div><dt>"Días pasados"</dt><dd>{over_line}</dd></div>
            <div><dt>"Promedio diario"</dt><dd>{average_line}</dd></div>
            <div><dt>"Racha en meta"</dt><dd>{streak_line}</dd></div>
        </dl>
        <div class="trend" role="img" aria-label=chart_aria>
            <div class="trend-head"><span>"Calorías por día"</span><span>{goal_label}</span></div>
            <svg viewBox="0 0 320 150" aria-hidden="true" focusable="false">
                <line x1="36" y1="130" x2="300" y2="130" stroke="#2E2E2E"/>
                <text x="28" y="24" text-anchor="end">{top_label}</text>
                <text x="28" y="134" text-anchor="end">"0"</text>
                {bars}
                <line x1="36" y1=format!("{:.1}", chart.goal_y) x2="300" y2=format!("{:.1}", chart.goal_y) stroke="#FFFFFF" stroke-dasharray="4 4"/>
            </svg>
            <div class="trend-dates"><span>{first_date}</span><span>{last_date}</span></div>
            <div class="hist-legend" aria-hidden="true">
                <span><i class="k ok"></i>"En meta"</span>
                <span><i class="k over"></i>"Pasaste la meta"</span>
            </div>
        </div>
        <div class="ledger-head" aria-hidden="true"><span>"Días"</span><span>"Consumo · estado"</span></div>
        <div class="measures">{rows}</div>
    }
    .into_any()
}

#[component]
fn HistoryView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
    let select = move |value: &'static str| select_history_range(ctx, value);
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver a Hoy" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Historial"</h1>
            </header>
            <div class="hist-range">
                <div class="seg" role="radiogroup" aria-label="Periodo">
                    {HISTORY_RANGES.into_iter().map(|(value, label)| view! {
                        <button
                            type="button"
                            role="radio"
                            class:on=move || ctx.history_range.get() == value
                            aria-checked=move || if ctx.history_range.get() == value { "true" } else { "false" }
                            on:click=move |_| select(value)
                        >{label}</button>
                    }).collect_view()}
                </div>
            </div>
            {move || match ctx.history.get() {
                None => view! { <p class="help" role="status">"Cargando historial…"</p> }.into_any(),
                Some(report) => history_content(report),
            }}
            <div class="hist-link">
                <button type="button" class="nav-row" on:click=move |_| open_progress(ctx)>
                    <span>
                        <strong>"Peso y medidas"</strong>
                        <small>"Gráfico de peso, cintura y mediciones"</small>
                    </span>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
            </div>
        </main>
    }
}

#[component]
fn ProgressView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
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
        let progress = ctx.weight_series.with(|series| {
            series.as_ref().and_then(|s| s.progress.clone())
        });
        ctx.overview.with(|o| {
            let progress = progress.clone().or_else(|| o.progress.clone());
            let (change, avg, waist) = match &progress {
                Some(p) => (
                    Some(p.weight_change_kg),
                    p.average_weekly_weight_change_kg,
                    Some((p.latest_measurement.waist_cm, p.waist_change_cm)),
                ),
                None => (None, None, None),
            };
            let first_date = progress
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
        let weights = progress_weight_measurements(ctx);
        let first = weights.first().map(|(d, _)| short_date(d)).unwrap_or_default();
        let last = weights.last().map(|(d, _)| short_date(d)).unwrap_or_default();
        (first, last)
    };
    let aria = move || {
        let weights = progress_weight_measurements(ctx);
        let target = ctx.overview.with(|o| o.profile.as_ref().and_then(|p| p.target_weight_kg));
        chart_layout(&weights, target).aria_label
    };
    let back_label = move || {
        ctx.nav_stack.with(|stack| {
            let depth = stack.depth();
            let previous = if depth >= 2 {
                Some(stack.entries()[depth - 2])
            } else {
                None
            };
            match previous {
                Some(Screen::Ajustes) => "Volver a Ajustes",
                Some(Screen::Historial) => "Volver a Historial",
                _ => "Volver",
            }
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
                <button type="button" class="icon-btn" aria-label=back_label on:click=back>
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
            <div class="hist-range">
                <div class="seg" role="radiogroup" aria-label="Periodo de peso">
                    {WEIGHT_RANGES.into_iter().map(|(value, label)| view! {
                        <button
                            type="button"
                            role="radio"
                            class:on=move || ctx.weight_range.get() == value
                            aria-checked=move || if ctx.weight_range.get() == value { "true" } else { "false" }
                            on:click=move |_| select_weight_range(ctx, value)
                        >{label}</button>
                    }).collect_view()}
                </div>
            </div>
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
                {optional_measures(ctx, "m-neck", "m-hip")}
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

fn ensure_routine_images(ctx: Ctx, plan: &[(String, u8)]) {
    let mut to_load: Vec<(String, u8)> = Vec::new();
    ctx.routine_images.update_untracked(|images| {
        for (reference_id, frame) in plan {
            let key = (reference_id.clone(), *frame);
            if !images.contains_key(&key) {
                images.insert(key.clone(), ExerciseImageEntry::Loading);
                to_load.push(key);
            }
        }
    });
    for (reference_id, frame) in to_load {
        spawn_local(async move {
            let entry = match bridge::exercise_image(&reference_id, frame).await {
                Ok(dto)
                    if dto.reference_id == reference_id
                        && dto.frame == frame
                        && dto.data_url.starts_with("data:image/") =>
                {
                    ExerciseImageEntry::Ready(dto.data_url)
                }
                _ => ExerciseImageEntry::Failed,
            };
            // Tracked on purpose: the visible card must redraw when its image arrives.
            ctx.routine_images.update(|images| {
                images.insert((reference_id, frame), entry);
            });
        });
    }
}

fn routine_go_to_card(ctx: Ctx, track: NodeRef<html::Div>, index: usize, total: usize) {
    let target = carousel_clamp_index(index, total);
    let current = carousel_clamp_index(ctx.routine_card_index.get_untracked(), total);
    ctx.routine_card_index.set(target);
    let Some(track_el) = track.get_untracked() else {
        ctx.routine_scroll_target.set(None);
        return;
    };
    let el: web_sys::Element = track_el.unchecked_into();
    let width = f64::from(el.client_width());
    if width <= 0.0 {
        ctx.routine_scroll_target.set(None);
        return;
    }
    if target == current && (f64::from(el.scroll_left()) / width - target as f64).abs() < 0.25 {
        ctx.routine_scroll_target.set(None);
        return;
    }
    ctx.routine_scroll_target.set(Some(target));
    el.scroll_to_with_x_and_y(target as f64 * width, 0.0);
}

fn routine_carousel_day(
    ctx: Ctx,
    day_index: u8,
    day: bridge::RoutineDayDto,
    progression: String,
    notes: Option<String>,
) -> AnyView {
    let warmup = warmup_line(day.warmup.as_deref()).map(|line| {
        view! { <p class="warmup">{line}</p> }.into_any()
    });
    let total_cards = day.exercises.len() + 1;
    let references: Vec<Option<String>> = day
        .exercises
        .iter()
        .map(|exercise| exercise.reference_id.clone())
        .collect();
    let track_ref = NodeRef::<html::Div>::new();

    let cards = day
        .exercises
        .into_iter()
        .enumerate()
        .map(|(card_index, exercise)| {
            let notes = exercise.notes.clone().filter(|n| !n.trim().is_empty()).map(|n| {
                view! {
                    <details class="xnotes">
                        <summary>"Cómo hacerlo"</summary>
                        <p>{n}</p>
                    </details>
                }
                .into_any()
            });
            let kind = exercise.kind.clone();
            let weighted = exercise_has_weight(&kind);
            let dose_line = exercise_dose_line_for_kind(&kind, exercise.sets, &exercise.reps);
            let rest_line = exercise_rest_line_for_kind(&kind, exercise.rest_seconds);
            let name = exercise.name.clone();
            let card_label = carousel_card_aria_label(card_index, total_cards, &name);

            let frame_view = |frame: u8| {
                let frame_name = name.clone();
                let reference_id = exercise.reference_id.clone();
                let alt = carousel_image_alt(&frame_name, frame);
                let frame_label = if frame == 0 { "Inicio" } else { "Final" };
                view! {
                    <div class="xframe">
                        {move || {
                            let url = reference_id.as_ref().and_then(|id| {
                                ctx.routine_images.with(|images| match images.get(&(id.clone(), frame)) {
                                    Some(ExerciseImageEntry::Ready(url)) => Some(url.clone()),
                                    _ => None,
                                })
                            });
                            match url {
                                Some(src) => view! { <img src=src alt=alt.clone() /> }.into_any(),
                                None => view! {
                                    <svg aria-hidden="true" focusable="false"><use href="#i-dumbbell"></use></svg>
                                    <span>{frame_label}</span>
                                }
                                .into_any(),
                            }
                        }}
                    </div>
                }
            };

            let set_count = usize::from(exercise.sets).min(10);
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
            let load_view = if weighted {
                Some(view! {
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
                }
                .into_any())
            } else {
                None
            };
            let weighted_last = weighted;
            let last_view = view! {
                <span class="last">
                    {move || {
                        let last = if weighted_last {
                            routine_last_kg(ctx, day_index, &name_last)
                        } else {
                            None
                        };
                        exercise_last_line(last)
                    }}
                </span>
            };
            let log_view = view! {
                <div class="log">
                    {setchips}
                    {load_view}
                    {last_view}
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
            };
            view! {
                <article
                    class="xcard"
                    role="group"
                    aria-roledescription="diapositiva"
                    aria-label=card_label.clone()
                >
                    <div class="xmedia" aria-label=format!("Referencia de cómo se hace {name}")>
                        {frame_view(0)}
                        {frame_view(1)}
                    </div>
                    <div class="xtitle">
                        <h3>{name.clone()}</h3>
                        <div class="xdose">
                            <b>{dose_line}</b>
                            {rest_line.map(|line| view! { <div class="rest">{line}</div> })}
                        </div>
                    </div>
                    {log_view}
                    {notes}
                </article>
            }
        })
        .collect_view();

    let final_notes = notes.filter(|n| !n.trim().is_empty());
    let final_card = view! {
        <article
            class="xcard xend"
            role="group"
            aria-roledescription="diapositiva"
            aria-label=carousel_final_aria_label()
        >
            <div class="xtitle"><h3>"Progresión"</h3></div>
            <p class="xtext">{progression}</p>
            {final_notes.map(|notes| {
                view! {
                    <>
                        <div class="xtitle"><h3>"Notas"</h3></div>
                        <p class="xtext">{notes}</p>
                    </>
                }
            })}
            <button
                type="button"
                class="btn btn-primary xgenerate"
                class:loading=move || ctx.routine_busy.get() || ctx.routine_saving.get()
                disabled=move || ctx.routine_busy.get() || ctx.routine_saving.get()
                on:click=move |_| generate_routine(ctx)
            >
                "Actualizar rutina"
            </button>
        </article>
    };

    let refs_for_effect = references.clone();
    Effect::new(move |_| {
        let current = ctx.routine_card_index.get();
        let plan = carousel_image_plan(&refs_for_effect, current);
        ensure_routine_images(ctx, &plan);
    });
    Effect::new(move |_| {
        spawn_local(async move {
            sleep_ms(0).await;
            let index = carousel_clamp_index(ctx.routine_card_index.get_untracked(), total_cards);
            ctx.routine_scroll_target.set(None);
            if let Some(track_el) = track_ref.get_untracked() {
                let el: web_sys::Element = track_el.unchecked_into();
                let width = f64::from(el.client_width());
                if width > 0.0 {
                    el.set_scroll_left((index as f64 * width).round() as i32);
                }
            }
        });
    });

    let on_scroll = move |ev: web_sys::Event| {
        let Some(target) = ev
            .current_target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        let width = f64::from(target.client_width());
        let computed = carousel_index_from_scroll(
            f64::from(target.scroll_left()),
            width,
            total_cards,
        );
        if let Some(expected) = ctx.routine_scroll_target.get_untracked() {
            if computed == expected {
                ctx.routine_scroll_target.set(None);
                if ctx.routine_card_index.get_untracked() != expected {
                    ctx.routine_card_index.set(expected);
                }
            }
            return;
        }
        if ctx.routine_card_index.get_untracked() != computed {
            ctx.routine_card_index.set(computed);
        }
    };
    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        let current = carousel_clamp_index(ctx.routine_card_index.get_untracked(), total_cards);
        let target = match ev.key().as_str() {
            "ArrowLeft" => Some(carousel_step(current, -1, total_cards)),
            "ArrowRight" => Some(carousel_step(current, 1, total_cards)),
            "Home" => Some(0),
            "End" => Some(total_cards.saturating_sub(1)),
            _ => None,
        };
        if let Some(target) = target {
            ev.prevent_default();
            routine_go_to_card(ctx, track_ref, target, total_cards);
        }
    };
    let previous_click = move |_| {
        let current = carousel_clamp_index(ctx.routine_card_index.get_untracked(), total_cards);
        let target = carousel_step(current, -1, total_cards);
        routine_go_to_card(ctx, track_ref, target, total_cards);
    };
    let next_click = move |_| {
        let current = carousel_clamp_index(ctx.routine_card_index.get_untracked(), total_cards);
        let target = carousel_step(current, 1, total_cards);
        routine_go_to_card(ctx, track_ref, target, total_cards);
    };

    view! {
        <section
            class="routine-day"
            role="tabpanel"
            id="routine-day-panel"
            aria-labelledby=format!("routine-tab-{day_index}")
        >
            <div class="day-head">
                <div class="day-label">{day.label}</div>
                <h2>{day.focus}</h2>
                {warmup}
            </div>
            <div class="xbar">
                <button
                    type="button"
                    class="xnav"
                    aria-label="Ejercicio anterior"
                    disabled=move || carousel_clamp_index(ctx.routine_card_index.get(), total_cards) == 0
                    on:click=previous_click
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <div class="xcount" role="status" aria-live="polite">
                    <b>{move || carousel_clamp_index(ctx.routine_card_index.get(), total_cards) + 1}</b>
                    {" de "}
                    {total_cards}
                    <div class="xdots" aria-hidden="true">
                        {(0..total_cards)
                            .map(|dot| {
                                view! {
                                    <span class:on=move || {
                                        carousel_clamp_index(ctx.routine_card_index.get(), total_cards) == dot
                                    }></span>
                                }
                            })
                            .collect_view()}
                    </div>
                </div>
                <button
                    type="button"
                    class="xnav next"
                    aria-label="Ejercicio siguiente"
                    disabled=move || {
                        carousel_clamp_index(ctx.routine_card_index.get(), total_cards)
                            >= total_cards.saturating_sub(1)
                    }
                    on:click=next_click
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
            </div>
            <div
                class="xtrack"
                role="region"
                aria-roledescription="carrusel"
                aria-label=format!("Ejercicios del día {}", day_index + 1)
                tabindex="0"
                node_ref=track_ref
                on:scroll=on_scroll
                on:keydown=on_keydown
            >
                {cards}
                {final_card}
            </div>
        </section>
    }
    .into_any()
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
            let kind = exercise.kind.clone();
            let weighted = exercise_has_weight(&kind);
            let dose_line = exercise_dose_line_for_kind(&kind, exercise.sets, &exercise.reps);
            let rest_line = exercise_rest_line_for_kind(&kind, exercise.rest_seconds);
            let name = exercise.name.clone();
            let summary_name = exercise.name.clone();
            let summary_kind = kind.clone();
            let summary_name_label = exercise.name.clone();
            let summary_sets = exercise.sets;
            let summary_reps = exercise.reps.clone();
            let summary_rest = exercise.rest_seconds;
            let log_view = if logging {
                let set_count = usize::from(exercise.sets).min(10);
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
                let load_view = if weighted {
                    Some(view! {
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
                    }
                    .into_any())
                } else {
                    None
                };
                Some(view! {
                    <div class="log">
                        {setchips}
                        {load_view}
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
                let last = if exercise_has_weight(&summary_kind) {
                    routine_last_kg(ctx, day_index, &summary_name)
                } else {
                    None
                };
                exercise_reading_for_kind(
                    &summary_kind,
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
                        {rest_line.map(|line| view! { <div class="rest">{line}</div> })}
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
                                let previous = ctx.routine_day_tab.get_untracked();
                                let current_index = ctx.routine_card_index.get_untracked();
                                ctx.routine_card_index.set(carousel_index_for_day_change(
                                    previous,
                                    index,
                                    current_index,
                                ));
                                ctx.routine_scroll_target.set(None);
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

fn routine_selected_day(
    ctx: Ctx,
    days: Vec<bridge::RoutineDayDto>,
    logging: bool,
    progression: String,
    notes: Option<String>,
) -> AnyView {
    view! {
        {move || {
            let index = ctx.routine_day_tab.get();
            match days.get(index).cloned() {
                Some(day) => {
                    let day_index = u8::try_from(index).unwrap_or(0);
                    if logging {
                        routine_carousel_day(ctx, day_index, day, progression.clone(), notes.clone())
                    } else {
                        routine_day_view(ctx, day_index, day, false)
                    }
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
    let day = routine_selected_day(
        ctx,
        routine.days.clone(),
        true,
        routine.progression.clone(),
        routine.notes.clone(),
    );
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
    let day = routine_selected_day(
        ctx,
        routine.days.clone(),
        false,
        routine.progression.clone(),
        routine.notes.clone(),
    );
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
                    on:click=move |_| request_back(ctx)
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
    let back = move |_| request_back(ctx);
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

    let hide_machines = Memo::new(move |_| ctx.routine_form.with(|f| f.equipment == "bodyweight"));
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
                                    disabled=move || ctx.routine_busy.get() || ctx.machine_busy.get()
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
            machines: record.preferences.machines.clone(),
        };
        let form = ctx.routine_form.get();
        let current = form.to_prefs();
        (routine_prefs_changed(&generated, &current)
            || routine_duration_changed(record.preferences.session_minutes, &form.duration))
            .then(|| {
                view! { <p class="pending" role="status">{ROUTINE_PENDING_COPY}</p> }.into_any()
            })
    };
    let has_record = ctx
        .routine_state
        .with(|s| s.as_ref().and_then(|st| st.record.as_ref()).is_some());
    view! {
        <main class="screen routine-screen">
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
                    <div class="seg-stack" role="radiogroup" aria-labelledby="r-duration-label">
                        <div class="seg">
                            {[30u16, 45, 60, 75]
                                .into_iter()
                                .map(|minutes| view! {
                                    <button
                                        type="button"
                                        role="radio"
                                        class:on=move || !ctx.routine_form.with(|f| f.duration.custom) && ctx.routine_form.with(|f| f.duration.minutes == minutes)
                                        aria-checked=move || if !ctx.routine_form.with(|f| f.duration.custom) && ctx.routine_form.with(|f| f.duration.minutes == minutes) { "true" } else { "false" }
                                        on:click=move |_| ctx.routine_form.update(|f| {
                                            f.duration = routine_duration_select_preset(minutes);
                                            f.session_error = None;
                                            f.error = None;
                                        })
                                    >
                                        {format!("{minutes} min")}
                                    </button>
                                })
                                .collect_view()}
                        </div>
                        <div class="seg">
                            <button
                                type="button"
                                role="radio"
                                class:on=move || ctx.routine_form.with(|f| f.duration.custom)
                                aria-checked=move || if ctx.routine_form.with(|f| f.duration.custom) { "true" } else { "false" }
                                on:click=move |_| {
                                    ctx.routine_form.update(|f| {
                                        f.duration = routine_duration_select_custom(&f.duration);
                                        f.session_error = None;
                                        f.error = None;
                                    });
                                    focus_custom_minutes();
                                }
                            >
                                "Otra duración"
                            </button>
                        </div>
                    </div>
                </div>
                {move || ctx.routine_form.with(|f| f.duration.custom).then(|| view! {
                    <div class="field" class:invalid=move || ctx.routine_form.with(|f| f.session_error.is_some())>
                        <label for="r-custom-minutes">"Minutos por sesión"</label>
                        <div class="input">
                            <input
                                id="r-custom-minutes"
                                type="text"
                                inputmode="numeric"
                                autocomplete="off"
                                aria-describedby=move || if ctx.routine_form.with(|f| f.session_error.is_some()) {
                                    "r-minutes-help r-minutes-error"
                                } else {
                                    "r-minutes-help"
                                }
                                aria-invalid=move || if ctx.routine_form.with(|f| f.session_error.is_some()) { "true" } else { "false" }
                                prop:value=move || ctx.routine_form.with(|f| f.duration.text.clone())
                                on:input=move |ev| {
                                    let text = event_value(&ev);
                                    ctx.routine_form.update(|f| {
                                        f.duration = routine_duration_edit_text(&f.duration, text);
                                        f.session_error = None;
                                    });
                                }
                            />
                            <span class="suffix">"min"</span>
                        </div>
                        <p class="help" id="r-minutes-help">"Entre 30 y 180 minutos, con descansos incluidos."</p>
                        {move || ctx.routine_form.with(|f| f.session_error.clone()).map(|message| view! {
                            <p class="help" id="r-minutes-error" role="alert">{message}</p>
                        })}
                    </div>
                })}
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
                {move || (!hide_machines.get()).then(|| routine_machines_field(ctx))}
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
                {move || ctx.routine_busy.get().then(|| view! {
                    <button
                        class="btn btn-secondary"
                        type="button"
                        on:click=move |_| open_confirm(
                            ctx,
                            ConfirmReason::CancelRoutineGeneration,
                            ConfirmAction::CancelRoutineGenerationStay,
                        )
                    >"Cancelar"</button>
                })}
                <button
                    class="btn btn-primary"
                    type="button"
                    class:loading=move || ctx.routine_busy.get() || ctx.routine_saving.get() || ctx.machine_busy.get()
                    disabled=move || ctx.routine_busy.get() || ctx.routine_saving.get() || ctx.machine_busy.get()
                    aria-busy=move || if ctx.routine_busy.get() || ctx.routine_saving.get() || ctx.machine_busy.get() { "true" } else { "false" }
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

fn next_machine_seq(ctx: Ctx) -> u64 {
    let seq = ctx.machine_seq.get_untracked().wrapping_add(1);
    ctx.machine_seq.set(seq);
    seq
}

fn cancel_machine_analysis(ctx: Ctx) {
    next_machine_seq(ctx);
    ctx.machine_busy.set(false);
    ctx.machine_error.set(None);
    ctx.machine_retry_photos.set(Vec::new());
}

fn focus_machine(selector: String) {
    spawn_local(async move {
        sleep_ms(0).await;
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        if let Ok(Some(el)) = doc.query_selector(&selector)
            && let Some(input) = el.dyn_ref::<web_sys::HtmlElement>()
        {
            let _ = input.focus();
        }
    });
}

fn update_machine_row(ctx: Ctx, index: usize, value: String) {
    ctx.routine_form.update(|f| {
        if let Some(slot) = f.machines.get_mut(index) {
            *slot = value;
        }
        f.error = None;
    });
    ctx.machine_error.set(None);
}

fn add_machine_row(ctx: Ctx) {
    let mut added = None;
    ctx.routine_form.update(|f| {
        if f.machines.len() >= MACHINE_MAX_COUNT {
            f.error = Some(format!("No puedes agregar más de {MACHINE_MAX_COUNT} máquinas"));
            return;
        }
        f.machines.push(String::new());
        f.error = None;
        added = Some(f.machines.len() - 1);
    });
    let len = ctx.routine_form.with(|f| f.machines.len());
    ctx.machine_count.set(len);
    ctx.machine_error.set(None);
    if let Some(idx) = added {
        focus_machine(format!("#r-machine-{idx}"));
    }
}

fn delete_machine_row(ctx: Ctx, index: usize) {
    ctx.routine_form.update(|f| {
        if index < f.machines.len() {
            f.machines.remove(index);
        }
        f.error = None;
    });
    let len = ctx.routine_form.with(|f| f.machines.len());
    ctx.machine_count.set(len);
    ctx.machine_error.set(None);
    if len == 0 {
        focus_machine("#r-machine-add".into());
    } else {
        focus_machine(format!("#r-machine-{}", index.min(len - 1)));
    }
}

fn remove_all_machines(ctx: Ctx) {
    ctx.routine_form.update(|f| {
        f.machines.clear();
        f.error = None;
    });
    ctx.machine_count.set(0);
    ctx.machine_error.set(None);
    ctx.machine_status.set(None);
    focus_machine("#r-machine-add".into());
}

fn start_machine_analysis(ctx: Ctx, images: Vec<String>, note: Option<String>) {
    if images.is_empty() || ctx.machine_busy.get_untracked() || ctx.routine_busy.get_untracked() {
        return;
    }
    let seq = next_machine_seq(ctx);
    let epoch = ctx.nav_epoch.get_untracked();
    ctx.machine_busy.set(true);
    ctx.machine_error.set(None);
    ctx.machine_status.set(None);
    ctx.machine_notice.set(note);
    ctx.machine_retry_photos.set(images.clone());
    spawn_local(async move {
        let outcome = bridge::recognize_machines(&images).await;
        let stale = request_result_is_stale(seq, ctx.machine_seq.get_untracked())
            || ctx.screen.get_untracked() != Screen::Rutina
            || ctx.nav_epoch.get_untracked() != epoch;
        if stale {
            if !request_result_is_stale(seq, ctx.machine_seq.get_untracked()) {
                ctx.machine_busy.set(false);
            }
            return;
        }
        ctx.machine_busy.set(false);
        match outcome {
            Ok(names) => {
                ctx.machine_error.set(None);
                ctx.machine_retry_photos.set(Vec::new());
                let found = normalize_machine_names(&names);
                if found.is_empty() {
                    ctx.machine_status.set(Some(MACHINE_EMPTY_RESULT.into()));
                } else {
                    let count = found.len();
                    ctx.routine_form.update(|f| {
                        f.machines = merge_machine_names(&f.machines, &found);
                        f.error = None;
                    });
                    let len = ctx.routine_form.with(|f| f.machines.len());
                    ctx.machine_count.set(len);
                    ctx.machine_status.set(Some(machine_found_status(count)));
                }
            }
            Err(err) => {
                ctx.machine_status.set(None);
                ctx.machine_error.set(Some(err));
            }
        }
    });
}

fn retry_machine_analysis(ctx: Ctx) {
    let photos = ctx.machine_retry_photos.get_untracked();
    if photos.is_empty() {
        return;
    }
    let note = ctx.machine_notice.get_untracked();
    start_machine_analysis(ctx, photos, note);
}

fn start_machine_from_input(ctx: Ctx, input: web_sys::HtmlInputElement) {
    if ctx.machine_busy.get_untracked() || ctx.routine_busy.get_untracked() {
        return;
    }
    let total = input.files().map(|files| files.length() as usize).unwrap_or(0);
    if total == 0 {
        return;
    }
    // Preparing several photos takes seconds on a phone: show progress and allow cancelling.
    let seq = next_machine_seq(ctx);
    ctx.machine_busy.set(true);
    ctx.machine_error.set(None);
    ctx.machine_status.set(None);
    ctx.machine_notice.set(None);
    ctx.machine_retry_photos.set(Vec::new());
    spawn_local(async move {
        let images = bridge::read_file_data_urls_sized(
            &input,
            logic::MAX_PHOTO_SIDE,
            logic::PHOTO_JPEG_QUALITY,
            MACHINE_MAX_PHOTOS as u32,
        )
        .await;
        if request_result_is_stale(seq, ctx.machine_seq.get_untracked()) {
            return;
        }
        ctx.machine_busy.set(false);
        if ctx.screen.get_untracked() != Screen::Rutina {
            return;
        }
        if images.is_empty() {
            ctx.machine_error.set(Some(AnalyzeErrorDto {
                kind: "invalidImage".into(),
                message: "No pude leer la foto.".into(),
            }));
            return;
        }
        let note = machine_batch_note(total);
        start_machine_analysis(ctx, images, note);
    });
}

fn routine_machines_field(ctx: Ctx) -> AnyView {
    let cam_ref = NodeRef::<html::Input>::new();
    let gal_ref = NodeRef::<html::Input>::new();
    let busy_or_routine = move || ctx.machine_busy.get() || ctx.routine_busy.get();
    let open_camera = move |_| {
        if ctx.machine_busy.get_untracked() || ctx.routine_busy.get_untracked() {
            return;
        }
        if let Some(input) = cam_ref.get() {
            input.click();
        }
    };
    let open_gallery = move |_| {
        if ctx.machine_busy.get_untracked() || ctx.routine_busy.get_untracked() {
            return;
        }
        if let Some(input) = gal_ref.get() {
            input.click();
        }
    };
    let on_camera = move |ev: web_sys::Event| {
        if let Some(input) = event_input(&ev) {
            start_machine_from_input(ctx, input);
        }
    };
    let on_gallery = move |ev: web_sys::Event| {
        if let Some(input) = event_input(&ev) {
            start_machine_from_input(ctx, input);
        }
    };
    let row = move |idx: usize| -> AnyView {
        let remove_label = move || {
            ctx.routine_form.with(|f| {
                f.machines
                    .get(idx)
                    .map(|name| name.trim())
                    .filter(|name| !name.is_empty())
                    .map(|name| format!("Quitar {name}"))
                    .unwrap_or_else(|| format!("Quitar máquina {}", idx + 1))
            })
        };
        view! {
            <div class="machine-row" role="listitem">
                <div class="input">
                    <input
                        type="text"
                        id=format!("r-machine-{idx}")
                        autocomplete="off"
                        aria-label=move || format!("Máquina {}", idx + 1)
                        prop:value=move || ctx.routine_form.with(|f| f.machines.get(idx).cloned().unwrap_or_default())
                        on:input=move |ev| update_machine_row(ctx, idx, event_value(&ev))
                    />
                </div>
                <button
                    type="button"
                    class="icon-btn machine-remove"
                    aria-label=remove_label
                    on:click=move |_| delete_machine_row(ctx, idx)
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-trash"></use></svg>
                </button>
            </div>
        }
        .into_any()
    };
    view! {
        <div class="field machines-field">
            <span class="field-label" id="r-machines-label">"Máquinas disponibles"</span>
            {move || (ctx.machine_count.get() == 0).then(|| view! {
                <p class="help" id="r-machines-help">{MACHINE_HELP}</p>
            })}
            <div class="machines-actions">
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=busy_or_routine
                    on:click=open_camera
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-camera"></use></svg>"Tomar foto"
                </button>
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=busy_or_routine
                    on:click=open_gallery
                >
                    <svg aria-hidden="true" focusable="false"><use href="#i-gallery"></use></svg>"Elegir fotos"
                </button>
            </div>
            <input
                type="file"
                accept="image/*"
                capture="environment"
                class="visually-hidden"
                aria-label="Tomar foto de máquinas"
                node_ref=cam_ref
                on:change=on_camera
            />
            <input
                type="file"
                accept="image/*"
                multiple=true
                class="visually-hidden"
                aria-label="Elegir fotos de máquinas"
                node_ref=gal_ref
                on:change=on_gallery
            />
            {move || ctx.machine_busy.get().then(|| view! {
                <div class="machine-busy" role="status">
                    <span class="spinner" aria-hidden="true"></span>
                    <span>{MACHINE_ANALYZING_LABEL}</span>
                    <button
                        type="button"
                        class="btn btn-secondary"
                        on:click=move |_| cancel_machine_analysis(ctx)
                    >"Cancelar"</button>
                </div>
            })}
            {move || ctx.machine_error.get().map(|err| {
                let message = routine_error_message(&err.kind, &err.message);
                view! {
                    <div class="notice" role="alert">
                        <svg aria-hidden="true" focusable="false"><use href="#i-alert"></use></svg>
                        <div>
                            <h2>"No pude identificar las máquinas"</h2>
                            <p>{message}</p>
                            {move || ctx.machine_retry_photos.with(|p| !p.is_empty()).then(|| view! {
                                <button
                                    type="button"
                                    class="btn btn-secondary"
                                    disabled=busy_or_routine
                                    on:click=move |_| retry_machine_analysis(ctx)
                                >{ROUTINE_RETRY_LABEL}</button>
                            })}
                        </div>
                    </div>
                }
            })}
            {move || ctx.machine_status.get().map(|message| view! {
                <p class="help machine-status" role="status">{message}</p>
            })}
            {move || ctx.machine_notice.get().map(|message| view! {
                <p class="help machine-notice" role="status">{message}</p>
            })}
            <div class="machine-list" role="list">
                <For
                    each=move || { (0..ctx.machine_count.get()).collect::<Vec<_>>() }
                    key=|idx| *idx
                    children=move |idx| row(idx)
                />
            </div>
            <div class="machines-footer">
                <button
                    type="button"
                    id="r-machine-add"
                    class="btn btn-secondary"
                    disabled=busy_or_routine
                    on:click=move |_| add_machine_row(ctx)
                >"Agregar máquina"</button>
                {move || (ctx.machine_count.get() > 0).then(|| view! {
                    <button
                        type="button"
                        class="btn btn-danger-outline"
                        on:click=move |_| open_confirm(
                            ctx,
                            ConfirmReason::RemoveAllMachines,
                            ConfirmAction::RemoveAllMachines,
                        )
                    >"Quitar todas"</button>
                })}
            </div>
        </div>
    }
    .into_any()
}

fn focus_custom_minutes() {
    spawn_local(async move {
        sleep_ms(0).await;
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        if let Ok(Some(el)) = doc.query_selector("#r-custom-minutes")
            && let Some(input) = el.dyn_ref::<web_sys::HtmlElement>()
        {
            let _ = input.focus();
        }
    });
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
    ctx.bc_label_partial.set(false);
}

fn open_scan(ctx: Ctx) {
    let current = ctx.screen.get_untracked();
    if ctx.adding.get_untracked() {
        // From Revisar this pushes the scanner; from any later step it takes
        // that step's place, so the meal below is never dropped (S40 b, c).
        reset_barcode_flow(ctx);
        nav(ctx, NavOp::Push(Screen::Escanear));
        return;
    }
    reset_barcode_flow(ctx);
    if current == Screen::Hoy {
        nav(ctx, NavOp::Push(Screen::Escanear));
        return;
    }
    let stack = ctx.nav_stack.get_untracked();
    let previous_is_scan = stack.depth() >= 2
        && stack.entries()[stack.depth() - 2] == Screen::Escanear;
    if previous_is_scan {
        perform_back(ctx);
    } else {
        nav(ctx, NavOp::ResetToScan);
    }
}

fn cancel_barcode_flow(ctx: Ctx) {
    if ctx.screen.get_untracked() == Screen::Escanear {
        reset_barcode_flow(ctx);
        perform_back(ctx);
    } else {
        request_back(ctx);
    }
}

fn open_manual_code(ctx: Ctx) {
    stop_live_scan(ctx);
    ctx.bc_error.set(None);
    nav(ctx, NavOp::Push(Screen::ManualCodigo));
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
        let unit = UnitKind::parse(&p.unit);
        product_found_announcement(&p.name, p.per_100g.map(|n| n.kcal).unwrap_or(0.0), unit)
    });
    ctx.bc_lookup.set(Some(dto));
    ctx.bc_error.set(None);
    match status.as_str() {
        "found" => {
            ctx.bc_label_partial.set(false);
            nav(ctx, NavOp::Replace(Screen::Producto));
            if let Some(message) = found_announcement {
                announce(ctx, message);
            }
        }
        "without_nutrition" | "not_found" => {
            nav(ctx, NavOp::Replace(Screen::ProductoSinDatos));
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
            if ctx.screen.get_untracked() != Screen::Buscando {
                nav(ctx, NavOp::Replace(Screen::Buscando));
            }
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
    let current = ctx.screen.get_untracked();
    if current != Screen::Buscando {
        if current.kind() == ScreenKind::Transient {
            nav(ctx, NavOp::Replace(Screen::Buscando));
        } else {
            nav(ctx, NavOp::Push(Screen::Buscando));
        }
    }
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
    let current = ctx.screen.get_untracked();
    if current != Screen::Etiqueta {
        if current.kind() == ScreenKind::Transient {
            nav(ctx, NavOp::Replace(Screen::Etiqueta));
        } else {
            nav(ctx, NavOp::Push(Screen::Etiqueta));
        }
    }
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
                ctx.manual_initial.set(ManualForm::default());
                nav(ctx, NavOp::Replace(Screen::Manual));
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
    request_back(ctx);
}

fn open_manual_from_product(ctx: Ctx) {
    let product = ctx.bc_lookup.get_untracked().and_then(|l| l.product);
    ctx.bc_manual.set(
        product
            .as_ref()
            .map(ManualForm::from_product)
            .unwrap_or_default(),
    );
    ctx.manual_initial.set(ctx.bc_manual.get_untracked());
    ctx.bc_label_partial.set(false);
    nav(ctx, NavOp::Push(Screen::Manual));
}

fn save_manual_product(ctx: Ctx) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
        return;
    }
    let form = ctx.bc_manual.get_untracked();
    let code = ctx.bc_code.get_untracked();
    match validate_manual_product(&form.values(), form.unit) {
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
                    unit: product.unit.short(),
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
    open_confirm(
        ctx,
        ConfirmReason::DeleteSavedProduct,
        ConfirmAction::DeleteSavedProduct,
    );
}

fn delete_manual_product_confirmed(ctx: Ctx) {
    if !can_start_barcode_action(ctx.bc_busy.get_untracked()) {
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
                if ctx.adding.get_untracked() {
                    open_scan(ctx);
                } else {
                    reset_barcode_flow(ctx);
                    nav(ctx, NavOp::ResetToScan);
                }
            }
            Err(raw) => {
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
    let unit = UnitKind::parse(&product.unit);
    let item = DraftItem::with_unit(name, grams, unit, scaled);
    let product_photo = product
        .image_data_url
        .as_deref()
        .filter(|src| src.starts_with("data:image/") && !src.trim().is_empty())
        .map(str::to_string);
    let adding = ctx.adding.get_untracked();
    ctx.save_error.set(None);
    if adding {
        ctx.draft
            .update(|existing| *existing = append_draft_items(existing, vec![item]));
        ctx.product_photo.set(first_photo(
            ctx.product_photo.get_untracked().as_deref(),
            product_photo.as_deref(),
        ));
        nav(ctx, NavOp::ReturnToReview);
    } else {
        ctx.draft.set(vec![item]);
        ctx.meal_photo.set(None);
        ctx.product_photo.set(product_photo);
        ctx.meal_texts.set(vec![]);
        ctx.source.set(None);
        nav(ctx, NavOp::Push(Screen::Revisar));
    }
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
                <button type="button" class="icon-btn" aria-label="Volver" on:click=move |_| request_back(ctx)>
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
                <h1 class="title" tabindex="-1">
                    {move || if ctx.bc_error.get().is_some() {
                        "No se pudo buscar"
                    } else {
                        BARCODE_SEARCHING_TITLE
                    }}
                </h1>
            </header>
            <div class="status" role="status" aria-live="polite">
                <div class="code-chip">{move || ctx.bc_code.get()}</div>
                {move || ctx.bc_error.get().is_none().then(|| view! {
                    <h2>"Consultando Open Food Facts…"</h2>
                    <p>{BARCODE_SEARCHING_BODY}</p>
                })}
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
    let unit = UnitKind::parse(&product.unit);
    let options = quantity_options(product.serving_g, product.package_g, unit);
    let package_note = product_grams_note(product.package_g, unit);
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
    let product_grams_label = amount_label(&product_name, unit);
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
                    {format!(" kcal {} · ", unit.per_100_label())} {product_per100_macros(&nutrients)}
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
                    {format!(" kcal {} · ", unit.per_100_label())} {product_per100_macros(&nutrients)}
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
                        <span>{unit.short()}</span>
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
                            on:click=move |_| open_manual_from_product(ctx)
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
                    on:click=move |_| open_manual_from_product(ctx)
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
                let copy = label_error_copy_for(&err.kind, &err.message);
                let show_code = !err.message.trim().is_empty()
                    && !(err.kind == "api" && gemini_error_overloaded(&err.message));
                view! {
                    <div class="notice" role="alert">
                        <svg aria-hidden="true" focusable="false"><use href=copy.icon></use></svg>
                        <div>
                            <h2>{copy.title}</h2>
                            <p>{copy.body}</p>
                            {if show_code {
                                Some(view! { <code>{err.message.clone()}</code> })
                            } else {
                                None
                            }}
                        </div>
                    </div>
                }
            })}
            {move || ctx.bc_error.get().map(|err| {
                let copy = label_error_copy_for(&err.kind, &err.message);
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
    label: impl Fn() -> String + Copy + Send + 'static,
    help: &'static str,
    inputmode: &'static str,
    suffix: impl Fn() -> &'static str + Copy + Send + 'static,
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
            <label for=id>{move || label()}</label>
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
                <span class="suffix">{move || suffix()}</span>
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
                    on:click=move |_| request_back(ctx)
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
                    || "Nombre".to_string(),
                    "",
                    "text",
                    || "",
                )}
                <div class="field">
                    <span id="mu-label" class="field-label">"Medida"</span>
                    <div class="seg" role="group" aria-labelledby="mu-label" aria-describedby="mu-help">
                        <button
                            type="button"
                            class:on=move || ctx.bc_manual.with(|f| f.unit == UnitKind::G)
                            aria-pressed=move || if ctx.bc_manual.with(|f| f.unit == UnitKind::G) { "true" } else { "false" }
                            on:click=move |_| ctx.bc_manual.update(|f| {
                                f.unit = UnitKind::G;
                                f.errors.clear();
                                f.save_error = None;
                            })
                        >
                            "Gramos (g)"
                        </button>
                        <button
                            type="button"
                            class:on=move || ctx.bc_manual.with(|f| f.unit == UnitKind::Ml)
                            aria-pressed=move || if ctx.bc_manual.with(|f| f.unit == UnitKind::Ml) { "true" } else { "false" }
                            on:click=move |_| ctx.bc_manual.update(|f| {
                                f.unit = UnitKind::Ml;
                                f.errors.clear();
                                f.save_error = None;
                            })
                        >
                            "Mililitros (ml)"
                        </button>
                    </div>
                    <p class="help" id="mu-help">"Elige ml para bebidas y líquidos."</p>
                </div>
                {manual_input(
                    ctx,
                    ManualField::Kcal,
                    "pk",
                    move || format!("Calorías {}", ctx.bc_manual.with(|f| f.unit.per_100_label())),
                    "Está en la tabla nutricional, columna «por 100».",
                    "decimal",
                    || "kcal",
                )}
                {manual_input(
                    ctx,
                    ManualField::Serving,
                    "pp",
                    || "Tamaño de una porción (opcional)".to_string(),
                    "",
                    "decimal",
                    move || ctx.bc_manual.with(|f| f.unit.short()),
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
                            {MANUAL_DELETE_LABEL}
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

#[component]
fn App() -> impl IntoView {
    let ctx = Ctx {
        screen: RwSignal::new(Screen::Hoy),
        nav_stack: RwSignal::new(NavStack::new(Screen::Hoy)),
        nav_epoch: RwSignal::new(0),
        nav_history_pending: RwSignal::new(false),
        nav_restoring: RwSignal::new(false),
        nav_bypass_confirm: RwSignal::new(false),
        nav_resetting: RwSignal::new(false),
        nav_settle_replace: RwSignal::new(None),
        cloud: CloudUi::new(),
        free_ai: FreeAiUi::new(),
        tutorial_ready: RwSignal::new(false),
        tutorial_key: RwSignal::new(String::new()),
        tutorial_reveal: RwSignal::new(false),
        tutorial_busy: RwSignal::new(false),
        tutorial_error: RwSignal::new(None),
        tutorial_seq: RwSignal::new(0),
        confirm_copy: RwSignal::new(None),
        confirm_meta: RwSignal::new(None),
        confirm_guard: RwSignal::new(false),
        manual_initial: RwSignal::new(ManualForm::default()),
        body_initial: RwSignal::new(BodyForm::blank(&bridge::today_local_ymd())),
        form_initial: RwSignal::new(SettingsForm::default()),
        update_seq: RwSignal::new(0),
        routine_gen_seq: RwSignal::new(0),
        machine_busy: RwSignal::new(false),
        machine_seq: RwSignal::new(0),
        machine_count: RwSignal::new(0),
        machine_error: RwSignal::new(None),
        machine_status: RwSignal::new(None),
        machine_notice: RwSignal::new(None),
        machine_retry_photos: RwSignal::new(Vec::new()),
        loaded: RwSignal::new(false),
        today: RwSignal::new(TodayDto::default()),
        source: RwSignal::new(None),
        draft: RwSignal::new(Vec::new()),
        adding: RwSignal::new(false),
        meal_photo: RwSignal::new(None),
        product_photo: RwSignal::new(None),
        meal_texts: RwSignal::new(Vec::new()),
        add_dialog: RwSignal::new(None),
        auto_dictate: RwSignal::new(false),
        error: RwSignal::new(None),
        detail: RwSignal::new(None),
        photo_busy: RwSignal::new(false),
        photo_message: RwSignal::new(None),
        photo_error: RwSignal::new(None),
        form: RwSignal::new(SettingsForm::default()),
        body: RwSignal::new(BodyForm::blank(&bridge::today_local_ymd())),
        overview: RwSignal::new(PlanOverviewDto::default()),
        history: RwSignal::new(None),
        history_range: RwSignal::new("14".into()),
        history_seq: RwSignal::new(0),
        weight_series: RwSignal::new(None),
        weight_range: RwSignal::new("30".into()),
        weight_seq: RwSignal::new(0),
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
        settings_models_busy: RwSignal::new(false),
        settings_models_msg: RwSignal::new(None),
        settings_models_error: RwSignal::new(None),
        settings_key_confirm: RwSignal::new(None),
        settings_key_target: RwSignal::new(None),
        settings_key_error: RwSignal::new(None),
        routine_state: RwSignal::new(None),
        routine_form: RwSignal::new(RoutineForm::from_prefs(&RoutinePreferencesDto::default())),
        routine_busy: RwSignal::new(false),
        routine_saving: RwSignal::new(false),
        routine_draft: RwSignal::new(None),
        routine_day_tab: RwSignal::new(0),
        routine_card_index: RwSignal::new(0),
        routine_scroll_target: RwSignal::new(None),
        routine_images: RwSignal::new(HashMap::new()),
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
        bc_label_partial: RwSignal::new(false),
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
        voz_models: RwSignal::new(Vec::new()),
        voz_progress: RwSignal::new(HashMap::new()),
        voz_errors: RwSignal::new(HashMap::new()),
        voz_list_error: RwSignal::new(None),
        voz_confirm: RwSignal::new(None),
        voz_confirm_action: RwSignal::new(None),
        voz_test_model: RwSignal::new(None),
        voz_test_result: RwSignal::new(None),
        voz_dictation_blocked: RwSignal::new(false),
        voz_return: RwSignal::new(Screen::Ajustes),
        backup_summary: RwSignal::new(None),
        backup_include_photos: RwSignal::new(true),
        backup_use_password: RwSignal::new(false),
        backup_password: RwSignal::new(String::new()),
        backup_password_confirm: RwSignal::new(String::new()),
        backup_busy: RwSignal::new(false),
        backup_message: RwSignal::new(None),
        backup_error: RwSignal::new(None),
        import_path: RwSignal::new(None),
        import_password: RwSignal::new(String::new()),
        import_preview: RwSignal::new(None),
        import_busy: RwSignal::new(false),
        import_error: RwSignal::new(None),
        announce: RwSignal::new(String::new()),
    };

    history_replace_state(&ctx.nav_stack.get_untracked());
    refresh_cloud_status(ctx);

    spawn_local(async move {
        let listener = bridge::listen_cloud_changed(move |evt| render_cloud_changed(ctx, evt)).await;
        if let Some(listener) = listener {
            CLOUD_CHANGED_LISTENER.with(|slot| {
                *slot.borrow_mut() = Some(listener);
            });
        }
    });

    // Leave the cloud flow (phrase/check/write) clears the in-memory phrase.
    Effect::new(move |_| {
        let screen = ctx.screen.get();
        if cloud_is_flow_screen(screen) {
            return;
        }
        let cloud = ctx.cloud;
        let has_phrase = !cloud.words.get_untracked().is_empty()
            || !cloud.check_positions.get_untracked().is_empty()
            || !cloud.phrase_input.get_untracked().is_empty()
            || cloud.answers.with(|a| a.iter().any(|v| !v.is_empty()));
        if has_phrase || cloud.busy.get_untracked() {
            cloud_clear_phrase(cloud);
            cloud.busy.set(false);
        }
    });

    // Saves the step the person is on. An effect sees only the final screen, so
    // rebuilding the stack on resume never stores an intermediate step.
    Effect::new(move |_| {
        if let Some(step) = tutorial_step_of(ctx.screen.get()) {
            spawn_local(async move {
                let _ = bridge::tutorial_set_state(&step.to_string()).await;
            });
        }
    });

    // Leaving step 3 cancels a running key check and wipes the typed key.
    Effect::new(move |_| {
        let screen = ctx.screen.get();
        if screen != Screen::Tutorial3
            && (ctx.tutorial_busy.get_untracked()
                || !ctx.tutorial_key.get_untracked().is_empty()
                || ctx.tutorial_reveal.get_untracked()
                || ctx.tutorial_error.get_untracked().is_some())
        {
            let seq = ctx.tutorial_seq.get_untracked().wrapping_add(1);
            ctx.tutorial_seq.set(seq);
            ctx.tutorial_busy.set(false);
            ctx.tutorial_key.set(String::new());
            ctx.tutorial_reveal.set(false);
            ctx.tutorial_error.set(None);
        }
    });

    // popstate keeps the S16 stack aligned with browser/Android back.
    Effect::new(move |_| {
        let Some(window) = web_sys::window() else {
            return;
        };
        let on_popstate = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            let raw = js_sys::Reflect::get(&ev, &JsValue::from_str("state"))
                .ok()
                .and_then(|v| v.as_string());
            handle_popstate(ctx, raw.as_deref());
        });
        let _ = window
            .add_event_listener_with_callback("popstate", on_popstate.as_ref().unchecked_ref());
        on_popstate.forget();
    });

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
        // The photo viewer manages its own initial focus (Cerrar) and trap.
        if screen == Screen::Foto {
            return;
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

#[cfg(feature = "dictation")]
    Effect::new(move |_| {
        if !is_dictation_screen(ctx.screen.get()) {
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
                } else {
                    cloud_sync_on_foreground(ctx);
                    if ctx.screen.get_untracked() == Screen::Escanear {
                        start_live_scan(ctx);
                    }
                }
            });
            let _ = doc.add_event_listener_with_callback(
                "visibilitychange",
                cb.as_ref().unchecked_ref(),
            );
            cb.forget();
        }
    });

    // S34: staged import files are deleted as soon as the import screen closes.
    Effect::new(move |_| {
        let screen = ctx.screen.get();
        if screen != Screen::DatosImportar
            && let Some(path) = ctx.import_path.get_untracked()
        {
            ctx.import_path.set(None);
            ctx.import_preview.set(None);
            ctx.import_error.set(None);
            ctx.import_password.set(String::new());
            spawn_local(async move {
                let _ = bridge::cleanup_backup_file(&path).await;
            });
        }
    });

    spawn_local(async move {
        if let Ok(status) = bridge::tutorial_status().await {
            ctx.tutorial_ready.set(status.has_ai_ready);
            if status.show && (1..=4).contains(&status.step) {
                for step in 1..=status.step {
                    if let Some(target) = tutorial_screen_for_step(step) {
                        nav(ctx, NavOp::Push(target));
                    }
                }
            }
        }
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
        if let Ok(status) = bridge::free_ai_status().await {
            ctx.free_ai.available.set(status.available);
            ctx.free_ai.active.set(status.active);
        }
        fetch_routine_state(ctx).await;
        ctx.loaded.set(true);
        if let Ok(mut models) = bridge::stt_models_list().await {
            sort_voice_models(&mut models);
            ctx.voz_models.set(models);
        }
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

    let on_confirm_safe = Callback::new(move |_: ()| dismiss_confirm_safe(ctx));
    let on_confirm_danger = Callback::new(move |_: ()| confirm_danger(ctx));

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
                Screen::Foto => view! { <PhotoView ctx=ctx /> }.into_any(),
                Screen::Ajustes => view! { <SettingsView ctx=ctx /> }.into_any(),
                Screen::Plan => view! { <PlanView ctx=ctx /> }.into_any(),
                Screen::Progreso => view! { <ProgressView ctx=ctx /> }.into_any(),
                Screen::Historial => view! { <HistoryView ctx=ctx /> }.into_any(),
                Screen::Rutina => view! { <RoutineView ctx=ctx /> }.into_any(),
                Screen::Escanear => view! { <ScanView ctx=ctx /> }.into_any(),
                Screen::ManualCodigo => view! { <ManualCodeView ctx=ctx /> }.into_any(),
                Screen::Buscando => view! { <SearchingView ctx=ctx /> }.into_any(),
                Screen::Producto => view! { <ProductView ctx=ctx /> }.into_any(),
                Screen::ProductoSinDatos => view! { <ProductMissingView ctx=ctx /> }.into_any(),
                Screen::Etiqueta => view! { <LabelReadingView ctx=ctx /> }.into_any(),
                Screen::Manual => view! { <ManualView ctx=ctx /> }.into_any(),
                Screen::Voz => view! { <VoiceView ctx=ctx /> }.into_any(),
                Screen::VozPrueba => view! { <VoiceTestView ctx=ctx /> }.into_any(),
                Screen::Datos => view! { <DatosView ctx=ctx /> }.into_any(),
                Screen::DatosImportar => view! { <DatosImportarView ctx=ctx /> }.into_any(),
                Screen::Nube => view! { <CloudConsentView ctx=ctx /> }.into_any(),
                Screen::NubeFrase => view! { <CloudPhraseView ctx=ctx /> }.into_any(),
                Screen::NubeComprobar => view! { <CloudCheckView ctx=ctx /> }.into_any(),
                Screen::NubeEscribir => view! { <CloudWriteView ctx=ctx /> }.into_any(),
                Screen::NubeActiva => view! { <CloudActiveView ctx=ctx /> }.into_any(),
                Screen::IaGratis => view! { <IaGratisView ctx=ctx /> }.into_any(),
                Screen::Tutorial1 => view! { <Tutorial1View ctx=ctx /> }.into_any(),
                Screen::Tutorial2 => view! { <Tutorial2View ctx=ctx /> }.into_any(),
                Screen::Tutorial3 => view! { <Tutorial3View ctx=ctx /> }.into_any(),
                Screen::Tutorial4 => view! { <Tutorial4View ctx=ctx /> }.into_any(),
            }
        }}
        <div id="live-region" class="visually-hidden" role="status" aria-live="polite" aria-atomic="true">
            {move || ctx.announce.get()}
        </div>
        <ConfirmDialog request=ctx.confirm_copy on_safe=on_confirm_safe on_danger=on_confirm_danger />
        </div>
    }
}


fn cloud_sync_on_foreground(ctx: Ctx) {
    let linked = ctx
        .cloud
        .status
        .with(|s| s.as_ref().is_some_and(|v| cloud_is_linked(&v.state)));
    if !linked {
        return;
    }
    spawn_local(async move {
        let _ = bridge::cloud_sync_now().await;
        refresh_cloud_status(ctx);
    });
}

fn open_cloud(ctx: Ctx) {
    ctx.cloud.error.set(None);
    ctx.cloud.busy.set(false);
    let state = ctx
        .cloud
        .status
        .with(|s| s.as_ref().map(|v| v.state.clone()))
        .unwrap_or_default();
    if state == "linked" || state == "signed_out" {
        refresh_cloud_status(ctx);
        nav(ctx, NavOp::Push(Screen::NubeActiva));
    } else {
        nav(ctx, NavOp::Push(Screen::Nube));
    }
}

fn open_datos(ctx: Ctx) {
    ctx.backup_error.set(None);
    ctx.backup_message.set(None);
    spawn_local(async move {
        match bridge::load_backup_summary().await {
            Ok(summary) => ctx.backup_summary.set(Some(summary)),
            Err(message) => ctx.backup_error.set(Some(message)),
        }
        nav(ctx, NavOp::Push(Screen::Datos));
    });
}

fn cloud_clear_phrase(cloud: CloudUi) {
    cloud.words.set(Vec::new());
    cloud.check_positions.set(Vec::new());
    cloud.answers.set([String::new(), String::new(), String::new()]);
    cloud.phrase_input.set(String::new());
}

fn cloud_is_flow_screen(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::NubeFrase | Screen::NubeComprobar | Screen::NubeEscribir
    )
}

fn refresh_cloud_status(ctx: Ctx) {
    let cloud = ctx.cloud;
    let seq = cloud.status_seq.get_untracked().wrapping_add(1);
    cloud.status_seq.set(seq);
    spawn_local(async move {
        if let Ok(status) = bridge::cloud_status().await
            && cloud.status_seq.get_untracked() == seq
        {
            cloud.status.set(Some(status));
        }
    });
}

fn refresh_free_ai_status(ctx: Ctx) {
    let free = ctx.free_ai;
    let seq = free.seq.get_untracked().wrapping_add(1);
    free.seq.set(seq);
    spawn_local(async move {
        if let Ok(status) = bridge::free_ai_status().await
            && free.seq.get_untracked() == seq
        {
            free.available.set(status.available);
            free.active.set(status.active);
        }
    });
}

fn open_ia_gratis(ctx: Ctx) {
    ctx.free_ai.error.set(None);
    ctx.free_ai.busy.set(false);
    nav(ctx, NavOp::Push(Screen::IaGratis));
}

fn request_free_ai_deactivate(ctx: Ctx) {
    open_confirm(
        ctx,
        ConfirmReason::FreeAiDeactivate,
        ConfirmAction::FreeAiDeactivate,
    );
}

fn free_ai_deactivate_confirmed(ctx: Ctx) {
    let free = ctx.free_ai;
    if free.busy.get_untracked() {
        return;
    }
    free.error.set(None);
    free.busy.set(true);
    let seq = free.seq.get_untracked().wrapping_add(1);
    free.seq.set(seq);
    spawn_local(async move {
        let result = bridge::free_ai_deactivate().await;
        if free.seq.get_untracked() != seq {
            return;
        }
        free.busy.set(false);
        match result {
            Ok(status) => {
                free.available.set(status.available);
                free.active.set(status.active);
                free.error.set(None);
                refresh_today(ctx);
            }
            Err(message) => free.error.set(Some(message)),
        }
    });
}

async fn reload_settings_form(ctx: Ctx) {
    if let Ok(dto) = bridge::load_settings().await {
        ctx.form.set(settings_form_from_dto(dto));
        ctx.form_initial.set(ctx.form.get_untracked());
    }
}

fn replace_stack_landing(ctx: Ctx, new_stack: NavStack<Screen>, current_depth: usize) {
    let target_depth = new_stack.depth();
    let delta = target_depth as isize - current_depth as isize;
    ctx.nav_stack.set(new_stack.clone());
    ctx.nav_history_pending.set(false);
    ctx.nav_bypass_confirm.set(false);
    if delta == 0 {
        ctx.nav_resetting.set(false);
        history_replace_state(&new_stack);
    } else if delta < 0 {
        ctx.nav_settle_replace.set(Some(new_stack.clone()));
        ctx.nav_resetting.set(true);
        if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = history.go_with_delta(delta as i32);
        }
    } else {
        ctx.nav_resetting.set(false);
        history_push_state(&new_stack);
    }
    apply_screen(ctx, new_stack.current());
}

fn cloud_finish_to_active(ctx: Ctx) {
    let stack = ctx.nav_stack.get_untracked();
    let depth = stack.depth();
    cloud_clear_phrase(ctx.cloud);
    ctx.cloud.busy.set(false);
    let target = match cloud_finish_stack(&stack, Screen::Ajustes, Screen::NubeActiva) {
        Some((target, _)) => target,
        None => {
            let mut fallback = NavStack::new(Screen::Hoy);
            fallback.push(Screen::Ajustes);
            fallback.push(Screen::NubeActiva);
            fallback
        }
    };
    replace_stack_landing(ctx, target, depth);
}

fn cloud_return_to_ajustes(ctx: Ctx) {
    let stack = ctx.nav_stack.get_untracked();
    let depth = stack.depth();
    cloud_clear_phrase(ctx.cloud);
    ctx.cloud.busy.set(false);
    if let Some((target, _)) = return_to_screen(&stack, Screen::Ajustes) {
        replace_stack_landing(ctx, target, depth);
    } else {
        nav(ctx, NavOp::ResetToHome);
    }
}

fn cloud_leave_flow(ctx: Ctx, call_cancel_setup: bool) {
    let cloud = ctx.cloud;
    let seq = cloud.seq.get_untracked().wrapping_add(1);
    cloud.seq.set(seq);
    cloud.busy.set(false);
    cloud_clear_phrase(cloud);
    if call_cancel_setup {
        spawn_local(async move {
            let _ = bridge::cloud_cancel_setup().await;
        });
    }
    let stack = ctx.nav_stack.get_untracked();
    let depth = stack.depth();
    if let Some((target, _)) =
        cloud_leave_flow_stack(&stack, &[Screen::Nube, Screen::NubeActiva])
    {
        replace_stack_landing(ctx, target, depth);
    } else if let Some((target, _)) = return_to_screen(&stack, Screen::Ajustes) {
        replace_stack_landing(ctx, target, depth);
    } else {
        nav(ctx, NavOp::ResetToHome);
    }
}

fn cloud_sign_in_clicked(ctx: Ctx, adult: bool, health: bool, phrase_loss: bool) {
    let cloud = ctx.cloud;
    if cloud.busy.get_untracked() {
        return;
    }
    if let Some(message) = cloud_consent_error(adult, health, phrase_loss) {
        cloud.error.set(Some(message.to_string()));
        return;
    }
    cloud.error.set(None);
    cloud.busy.set(true);
    let seq = cloud.seq.get_untracked().wrapping_add(1);
    cloud.seq.set(seq);
    let origin = ctx.screen.get_untracked();
    spawn_local(async move {
        let result = bridge::cloud_sign_in(adult, health, phrase_loss).await;
        if cloud.seq.get_untracked() != seq {
            return;
        }
        if ctx.screen.get_untracked() != origin {
            cloud.busy.set(false);
            // The person left while Google was open: drop the half-made setup.
            if matches!(&result, Ok(dto) if dto.outcome == "new" || dto.outcome == "existing") {
                let _ = bridge::cloud_cancel_setup().await;
            }
            refresh_cloud_status(ctx);
            return;
        }
        match result {
            Ok(dto) => {
                cloud.error.set(None);
                match dto.outcome.as_str() {
                    "cancelled" => cloud.busy.set(false),
                    "new" => {
                        let words = dto.words.unwrap_or_default();
                        let check = dto.check.unwrap_or_default();
                        if words.len() != 24 || check.len() != 3 {
                            cloud.busy.set(false);
                            cloud.error.set(Some(
                                "No se pudo preparar tu frase. Inténtalo de nuevo.".into(),
                            ));
                            return;
                        }
                        cloud_clear_phrase(cloud);
                        cloud.words.set(words);
                        cloud.check_positions.set(check);
                        cloud.busy.set(false);
                        nav(ctx, NavOp::Push(Screen::NubeFrase));
                    }
                    "existing" => {
                        cloud_clear_phrase(cloud);
                        cloud.busy.set(false);
                        nav(ctx, NavOp::Push(Screen::NubeEscribir));
                    }
                    "linked" => {
                        let status_seq = cloud.status_seq.get_untracked().wrapping_add(1);
                        cloud.status_seq.set(status_seq);
                        if let Ok(status) = bridge::cloud_status().await
                            && cloud.status_seq.get_untracked() == status_seq
                        {
                            cloud.status.set(Some(status));
                        }
                        if cloud.seq.get_untracked() != seq
                            || ctx.screen.get_untracked() != origin
                        {
                            cloud.busy.set(false);
                            return;
                        }
                        cloud_finish_to_active(ctx);
                    }
                    _ => {
                        cloud.busy.set(false);
                        cloud.error.set(Some(
                            "Respuesta inesperada del servicio de cuentas.".into(),
                        ));
                    }
                }
            }
            Err(message) => {
                cloud.busy.set(false);
                cloud.error.set(Some(message));
            }
        }
    });
}

fn cloud_create_clicked(ctx: Ctx) {
    let cloud = ctx.cloud;
    if cloud.busy.get_untracked() {
        return;
    }
    let answers = cloud.answers.get_untracked();
    if !cloud_check_answers_valid(&answers) {
        cloud.error.set(Some("Escribe las tres palabras que te pedimos.".into()));
        return;
    }
    let Some(payload) = cloud_check_answers_payload(&answers) else {
        cloud.error.set(Some("Escribe las tres palabras que te pedimos.".into()));
        return;
    };
    cloud.error.set(None);
    cloud.busy.set(true);
    let seq = cloud.seq.get_untracked().wrapping_add(1);
    cloud.seq.set(seq);
    let origin = ctx.screen.get_untracked();
    spawn_local(async move {
        let result = bridge::cloud_create(&payload).await;
        if cloud.seq.get_untracked() != seq {
            return;
        }
        cloud.busy.set(false);
        if ctx.screen.get_untracked() != origin {
            return;
        }
        match result {
            Ok(status) => {
                cloud.status.set(Some(status));
                cloud_finish_to_active(ctx);
            }
            Err(message) => cloud.error.set(Some(message)),
        }
    });
}

fn cloud_enter_clicked(ctx: Ctx) {
    let cloud = ctx.cloud;
    if cloud.busy.get_untracked() {
        return;
    }
    let input = cloud.phrase_input.get_untracked();
    let Some(phrase) = cloud_phrase_payload(&input) else {
        cloud.error.set(Some("Escribe las 24 palabras de tu frase.".into()));
        return;
    };
    cloud.error.set(None);
    cloud.busy.set(true);
    let seq = cloud.seq.get_untracked().wrapping_add(1);
    cloud.seq.set(seq);
    let origin = ctx.screen.get_untracked();
    spawn_local(async move {
        let result = bridge::cloud_enter(&phrase).await;
        if cloud.seq.get_untracked() != seq {
            return;
        }
        cloud.busy.set(false);
        if ctx.screen.get_untracked() != origin {
            return;
        }
        match result {
            Ok(status) => {
                cloud.status.set(Some(status));
                cloud_finish_to_active(ctx);
            }
            Err(message) => cloud.error.set(Some(message)),
        }
    });
}

fn cloud_sync_clicked(ctx: Ctx) {
    let cloud = ctx.cloud;
    if cloud.sync_busy.get_untracked() {
        return;
    }
    cloud.error.set(None);
    cloud.sync_busy.set(true);
    let seq = cloud.seq.get_untracked().wrapping_add(1);
    cloud.seq.set(seq);
    spawn_local(async move {
        let result = bridge::cloud_sync_now().await;
        cloud.sync_busy.set(false);
        if cloud.seq.get_untracked() != seq {
            return;
        }
        match result {
            Ok(status) => cloud.status.set(Some(status)),
            Err(message) => cloud.error.set(Some(message)),
        }
    });
}

fn cloud_sign_out_confirmed(ctx: Ctx) {
    let cloud = ctx.cloud;
    if cloud.busy.get_untracked() {
        return;
    }
    cloud.error.set(None);
    cloud.busy.set(true);
    let seq = cloud.seq.get_untracked().wrapping_add(1);
    cloud.seq.set(seq);
    spawn_local(async move {
        let result = bridge::cloud_sign_out().await;
        if cloud.seq.get_untracked() != seq {
            return;
        }
        cloud.busy.set(false);
        match result {
            Ok(status) => {
                cloud.status.set(Some(status));
                if ctx.screen.get_untracked() == Screen::NubeActiva {
                    cloud_return_to_ajustes(ctx);
                } else {
                    cloud_clear_phrase(cloud);
                }
            }
            Err(message) => cloud.error.set(Some(message)),
        }
    });
}

fn cloud_delete_account_confirmed(ctx: Ctx) {
    let cloud = ctx.cloud;
    if cloud.busy.get_untracked() {
        return;
    }
    cloud.error.set(None);
    cloud.busy.set(true);
    let seq = cloud.seq.get_untracked().wrapping_add(1);
    cloud.seq.set(seq);
    let origin = ctx.screen.get_untracked();
    spawn_local(async move {
        let result = bridge::cloud_delete_account().await;
        if cloud.seq.get_untracked() != seq {
            return;
        }
        cloud.busy.set(false);
        match result {
            Ok(status) => {
                cloud.status.set(Some(status));
                if cloud_is_flow_screen(origin) {
                    cloud_leave_flow(ctx, false);
                } else {
                    cloud_return_to_ajustes(ctx);
                }
            }
            Err(message) => cloud.error.set(Some(message)),
        }
    });
}

fn request_cloud_sign_out(ctx: Ctx) {
    open_confirm(
        ctx,
        ConfirmReason::CloudSignOut,
        ConfirmAction::CloudSignOut,
    );
}

fn request_cloud_delete_account(ctx: Ctx) {
    let reason = if ctx.screen.get_untracked() == Screen::NubeEscribir {
        ConfirmReason::CloudLostPhrase
    } else {
        ConfirmReason::CloudDeleteAccount
    };
    open_confirm(ctx, reason, ConfirmAction::CloudDeleteAccount);
}

fn render_cloud_changed(ctx: Ctx, evt: CloudChangedEvent) {
    refresh_cloud_status(ctx);
    if !evt.data_changed {
        return;
    }
    let screen = ctx.screen.get_untracked();
    let dirty = nav_state_for(ctx, screen).dirty;
    if !cloud_refresh_allowed(screen.nav_name(), dirty) {
        return;
    }
    match screen {
        Screen::Hoy => {
            spawn_local(async move {
                let date = bridge::today_local_ymd();
                if let Ok(today) = bridge::load_today(&date).await {
                    ctx.today.set(today);
                }
                if let Ok(overview) = bridge::load_plan_overview(&date).await {
                    ctx.overview.set(overview);
                }
            });
        }
        Screen::Historial => {
            let range = ctx.history_range.get_untracked();
            request_history(ctx, range);
        }
        _ => {}
    }
}

thread_local! {
    static CLOUD_CHANGED_LISTENER: RefCell<Option<bridge::CloudChangedListener>> =
        const { RefCell::new(None) };
}

fn refresh_backup_summary(ctx: Ctx) {
    spawn_local(async move {
        if let Ok(summary) = bridge::load_backup_summary().await {
            ctx.backup_summary.set(Some(summary));
        }
    });
}

fn export_backup_clicked(ctx: Ctx, share: bool) {
    if ctx.backup_busy.get_untracked() {
        return;
    }
    ctx.backup_error.set(None);
    ctx.backup_message.set(None);
    let password = match export_password_values(
        ctx.backup_use_password.get_untracked(),
        &ctx.backup_password.get_untracked(),
        &ctx.backup_password_confirm.get_untracked(),
    ) {
        Ok(value) => value,
        Err(message) => {
            ctx.backup_error.set(Some(message.to_string()));
            return;
        }
    };
    let include_photos = ctx.backup_include_photos.get_untracked();
    let date = bridge::today_local_ymd();
    ctx.backup_busy.set(true);
    spawn_local(async move {
        let result = if share {
            bridge::share_backup(include_photos, password.as_deref(), &date).await
        } else {
            bridge::export_backup(include_photos, password.as_deref(), &date).await
        };
        ctx.backup_busy.set(false);
        match result {
            Ok(outcome) if outcome.cancelled => {
                ctx.backup_message.set(Some("No se guardó la copia.".into()));
            }
            Ok(outcome) => {
                if password.is_some() {
                    ctx.backup_password.set(String::new());
                    ctx.backup_password_confirm.set(String::new());
                }
                ctx.backup_message.set(Some(export_result_message(
                    share,
                    outcome.skipped_photos,
                    outcome.skipped_rows,
                )));
            }
            Err(message) => ctx.backup_error.set(Some(message)),
        }
    });
}

async fn preview_import_path(ctx: Ctx) {
    let Some(path) = ctx.import_path.get_untracked() else {
        return;
    };
    let raw_password = ctx.import_password.get_untracked();
    let password = if raw_password.is_empty() {
        None
    } else {
        Some(raw_password.as_str())
    };
    match bridge::preview_backup_file(&path, password).await {
        Ok(preview) => {
            ctx.import_preview.set(Some(preview));
            ctx.import_error.set(None);
        }
        Err(message) => {
            ctx.import_preview.set(None);
            ctx.import_error.set(Some(message));
        }
    }
}

fn retry_import_preview(ctx: Ctx) {
    if ctx.import_busy.get_untracked() {
        return;
    }
    ctx.import_error.set(None);
    spawn_local(async move {
        preview_import_path(ctx).await;
    });
}

fn pick_import_clicked(ctx: Ctx) {
    if ctx.import_busy.get_untracked() {
        return;
    }
    ctx.backup_error.set(None);
    ctx.backup_message.set(None);
    ctx.import_error.set(None);
    spawn_local(async move {
        if let Some(old_path) = ctx.import_path.get_untracked() {
            ctx.import_path.set(None);
            let _ = bridge::cleanup_backup_file(&old_path).await;
        }
        ctx.import_preview.set(None);
        ctx.import_password.set(String::new());
        match bridge::pick_backup_file().await {
            Ok(pick) if pick.cancelled => {}
            Ok(pick) => {
                if let Some(path) = pick.path {
                    ctx.import_path.set(Some(path));
                    nav(ctx, NavOp::Push(Screen::DatosImportar));
                    preview_import_path(ctx).await;
                }
            }
            Err(message) => ctx.backup_error.set(Some(message)),
        }
    });
}

fn cancel_import(ctx: Ctx) {
    if ctx.import_busy.get_untracked() {
        return;
    }
    ctx.import_error.set(None);
    let path = ctx.import_path.get_untracked();
    ctx.import_path.set(None);
    ctx.import_preview.set(None);
    ctx.import_password.set(String::new());
    if let Some(path) = path {
        spawn_local(async move {
            let _ = bridge::cleanup_backup_file(&path).await;
        });
    }
    request_back(ctx);
}

fn perform_import(ctx: Ctx, mode: &'static str) {
    if ctx.import_busy.get_untracked() {
        return;
    }
    let Some(path) = ctx.import_path.get_untracked() else {
        ctx.import_error
            .set(Some("Elige primero un archivo .soma.".into()));
        return;
    };
    if ctx.import_preview.get_untracked().is_none() {
        ctx.import_error
            .set(Some("Primero revisa qué contiene la copia.".into()));
        return;
    }
    ctx.import_busy.set(true);
    ctx.import_error.set(None);
    ctx.backup_error.set(None);
    let raw_password = ctx.import_password.get_untracked();
    let password = if raw_password.is_empty() {
        None
    } else {
        Some(raw_password)
    };
    let date = bridge::today_local_ymd();
    spawn_local(async move {
        let result =
            bridge::import_backup_file(&path, password.as_deref(), mode, &date).await;
        ctx.import_busy.set(false);
        match result {
            Ok(outcome) => {
                ctx.backup_message.set(Some(import_result_summary(
                    outcome.replaced,
                    outcome.added_meals,
                    outcome.skipped_meals,
                    outcome.added_measurements,
                    outcome.safety_name.as_deref(),
                )));
                ctx.import_path.set(None);
                ctx.import_preview.set(None);
                ctx.import_error.set(None);
                ctx.import_password.set(String::new());
                refresh_after_import(ctx).await;
                if ctx.screen.get_untracked() == Screen::DatosImportar {
                    request_back(ctx);
                }
            }
            Err(message) => ctx.import_error.set(Some(message)),
        }
    });
}

async fn refresh_after_import(ctx: Ctx) {
    let date = bridge::today_local_ymd();
    if let Ok(today) = bridge::load_today(&date).await {
        ctx.today.set(today);
    }
    if let Ok(overview) = bridge::load_plan_overview(&date).await {
        ctx.overview.set(overview);
    }
    if let Ok(summary) = bridge::load_backup_summary().await {
        ctx.backup_summary.set(Some(summary));
    }
    if let Ok(dto) = bridge::load_settings().await {
        let form = settings_form_from_dto(dto);
        ctx.form.set(form.clone());
        ctx.form_initial.set(form);
    }
    fetch_routine_state(ctx).await;
    fetch_routine_log(ctx).await;
}

fn restore_latest_safety(ctx: Ctx) {
    let Some(name) = ctx
        .backup_summary
        .get_untracked()
        .and_then(|summary| summary.latest_safety)
    else {
        return;
    };
    if ctx.backup_busy.get_untracked() {
        return;
    }
    ctx.backup_busy.set(true);
    ctx.backup_error.set(None);
    ctx.backup_message.set(None);
    let date = bridge::today_local_ymd();
    spawn_local(async move {
        let result = bridge::restore_safety_backup(&name, &date).await;
        ctx.backup_busy.set(false);
        match result {
            Ok(outcome) => {
                ctx.backup_message.set(Some(import_result_summary(
                    outcome.replaced,
                    outcome.added_meals,
                    outcome.skipped_meals,
                    outcome.added_measurements,
                    outcome.safety_name.as_deref(),
                )));
                refresh_after_import(ctx).await;
            }
            Err(message) => ctx.backup_error.set(Some(message)),
        }
    });
}

#[component]
fn DatosView(ctx: Ctx) -> impl IntoView {
    refresh_backup_summary(ctx);
    let restore_confirm = RwSignal::new(None::<ConfirmDialogCopy>);
    let back = move |_| request_back(ctx);
    let toggle_photos = move |_| {
        if !ctx.backup_busy.get_untracked() {
            ctx.backup_include_photos.update(|v| *v = !*v);
        }
    };
    let toggle_password = move |_| {
        if !ctx.backup_busy.get_untracked() {
            ctx.backup_use_password.update(|v| *v = !*v);
        }
    };
    let export_click = move |_| export_backup_clicked(ctx, false);
    let share_click = move |_| export_backup_clicked(ctx, true);
    let pick_click = move |_| pick_import_clicked(ctx);
    let request_restore = move |_| {
        if let Some(summary) = ctx.backup_summary.get_untracked()
            && let Some(name) = summary.latest_safety
        {
            let linked = ctx.cloud.status.with(|s| s.as_ref().is_some_and(|v| cloud_is_linked(&v.state)));
            restore_confirm.set(Some(ConfirmDialogCopy::new(
                "¿Restaurar la copia de seguridad?",
                format!(
                    "Tus datos actuales se sustituyen por los de {}. Antes guardaremos otra copia automática.{}",
                    safety_location(&name),
                    cloud_data_dialog_suffix(linked)
                ),
                "Mejor no",
                "Sí, restaurar",
            )));
        }
    };
    let on_safe = Callback::new(move |_: ()| restore_confirm.set(None));
    let on_danger = Callback::new(move |_: ()| {
        restore_confirm.set(None);
        restore_latest_safety(ctx);
    });
    let summary_value = move |pick: fn(&BackupSummaryDto) -> String| {
        ctx.backup_summary
            .with(|summary| summary.as_ref().map(pick).unwrap_or_else(|| "—".into()))
    };
    let photo_note = move || {
        let (photos, bytes) = ctx
            .backup_summary
            .with(|s| s.as_ref().map(|v| (v.photos, v.photo_bytes)).unwrap_or((0, 0)));
        if ctx.backup_include_photos.get() {
            backup_photo_note(photos, bytes)
        } else {
            "Sin fotos el archivo pesa mucho menos.".to_string()
        }
    };
    let password_help = move || {
        if ctx.backup_use_password.get() {
            "Cifra el archivo en el teléfono. Si la olvidas, nadie podrá abrirlo, tampoco nosotros: no hay recuperación."
        } else {
            "Cifra el archivo en el teléfono. Si la olvidas, nadie podrá abrirlo, tampoco nosotros."
        }
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Tus datos"</h1>
            </header>
            <p class="help data-intro">{move || cloud_data_intro(ctx.cloud.status.with(|s| s.as_ref().is_some_and(|v| cloud_is_linked(&v.state))))}</p>
            {move || ctx.backup_message.get().map(|message| view! {
                <p class="help pending" role="status">{message}</p>
            })}
            {move || ctx.backup_error.get().map(|message| view! {
                <p class="help" role="alert" style="color:var(--danger)">{message}</p>
            })}
            <h2 class="subhead">"Exportar"</h2>
            <dl class="summary">
                <div><dt>"Comidas"</dt><dd>{move || summary_value(|s| s.meals.to_string())}</dd></div>
                <div><dt>"Mediciones"</dt><dd>{move || summary_value(|s| s.measurements.to_string())}</dd></div>
                <div><dt>"Rutinas"</dt><dd>{move || summary_value(|s| s.routines.to_string())}</dd></div>
                <div><dt>"Periodo"</dt><dd>{move || ctx.backup_summary.with(|s| s.as_ref().map(|v| backup_period_label(v.first_date.as_deref(), v.last_date.as_deref())).unwrap_or_else(|| "—".into()))}</dd></div>
            </dl>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                <div class="toggle-row">
                    <div>
                        <h2 id="ex-f-l">"Incluir fotos"</h2>
                        <p id="ex-f-d">{photo_note}</p>
                    </div>
                    <button
                        type="button"
                        class="switch"
                        class:on=move || ctx.backup_include_photos.get()
                        role="switch"
                        aria-checked=move || if ctx.backup_include_photos.get() { "true" } else { "false" }
                        aria-labelledby="ex-f-l"
                        aria-describedby="ex-f-d"
                        disabled=move || ctx.backup_busy.get()
                        on:click=toggle_photos
                    ><span></span></button>
                </div>
                <div class="toggle-row">
                    <div>
                        <h2 id="ex-p-l">"Proteger con contraseña"</h2>
                        <p id="ex-p-d">{password_help}</p>
                    </div>
                    <button
                        type="button"
                        class="switch"
                        class:on=move || ctx.backup_use_password.get()
                        role="switch"
                        aria-checked=move || if ctx.backup_use_password.get() { "true" } else { "false" }
                        aria-labelledby="ex-p-l"
                        aria-describedby="ex-p-d"
                        disabled=move || ctx.backup_busy.get()
                        on:click=toggle_password
                    ><span></span></button>
                </div>
                {move || ctx.backup_use_password.get().then(|| view! {
                    <div class="field">
                        <label for="ex-pass">"Contraseña"</label>
                        <input
                            id="ex-pass"
                            type="password"
                            autocomplete="new-password"
                            aria-describedby="ex-pass-help"
                            disabled=move || ctx.backup_busy.get()
                            prop:value=move || ctx.backup_password.get()
                            on:input=move |ev| ctx.backup_password.set(event_value(&ev))
                        />
                        <label for="ex-pass-confirm">"Repetir contraseña"</label>
                        <input
                            id="ex-pass-confirm"
                            type="password"
                            autocomplete="new-password"
                            aria-describedby="ex-pass-help"
                            disabled=move || ctx.backup_busy.get()
                            prop:value=move || ctx.backup_password_confirm.get()
                            on:input=move |ev| ctx.backup_password_confirm.set(event_value(&ev))
                        />
                        <p class="help" id="ex-pass-help">"Mínimo 8 caracteres. Sin la contraseña el archivo no se puede recuperar."</p>
                    </div>
                })}
                <p class="help">"El archivo nunca incluye tus claves de IA."</p>
                <button
                    type="button"
                    class="btn btn-secondary"
                    class:loading=move || ctx.backup_busy.get()
                    disabled=move || ctx.backup_busy.get()
                    on:click=share_click
                >"Compartir copia"</button>
            </form>
            <h2 class="subhead">"Importar"</h2>
            <p class="help data-intro">"Elige un archivo .soma creado por sôma. Antes de cambiar nada verás qué contiene."</p>
            {move || ctx.backup_summary.with(|summary| {
                summary.as_ref().and_then(|s| s.latest_safety.clone()).map(|name| view! {
                    <section class="plan-card" aria-label="Copia de seguridad">
                        <div class="label">"Copia de seguridad"</div>
                        <p class="help">"Última copia automática: seguridad/"<b>{name.clone()}</b>"."</p>
                        <button
                            type="button"
                            class="btn btn-secondary"
                            disabled=move || ctx.backup_busy.get()
                            on:click=request_restore
                        >"Restaurar copia de seguridad"</button>
                    </section>
                })
            })}
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=move || ctx.backup_busy.get()
                    on:click=pick_click
                >"Importar archivo"</button>
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.backup_busy.get()
                    disabled=move || ctx.backup_busy.get()
                    on:click=export_click
                >
                    {move || if ctx.backup_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                    {move || if ctx.backup_busy.get() { "Exportando…" } else { "Exportar" }}
                </button>
            </nav>
            <ConfirmDialog request=restore_confirm on_safe=on_safe on_danger=on_danger />
        </main>
    }
}

#[component]
fn DatosImportarView(ctx: Ctx) -> impl IntoView {
    let replace_confirm = RwSignal::new(None::<ConfirmDialogCopy>);
    let back = move |_| cancel_import(ctx);
    let cancel_click = move |_| cancel_import(ctx);
    let retry_click = move |_| retry_import_preview(ctx);
    let merge_click = move |_| ctx.import_error.set(None);
    let replace_click = move |_| {
        let linked = ctx.cloud.status.with(|s| s.as_ref().is_some_and(|v| cloud_is_linked(&v.state)));
        replace_confirm.set(Some(ConfirmDialogCopy::new(
            "¿Reemplazar todo lo que tienes?",
            format!(
                "Tus datos actuales se sustituyen por los del archivo. Antes guardaremos una copia de seguridad para que puedas volver atrás.{}",
                cloud_data_dialog_suffix(linked)
            ),
            "Mejor fusionar",
            "Sí, reemplazar",
        )));
    };
    let on_safe = Callback::new(move |_: ()| replace_confirm.set(None));
    let on_danger = Callback::new(move |_: ()| {
        replace_confirm.set(None);
        perform_import(ctx, "replace");
    });
    let import_click = move |_| perform_import(ctx, "merge");
    let file_line = move || {
        ctx.import_preview
            .with(|p| {
                p.as_ref().map(|preview| {
                    format!(
                        "soma-copia-{}.soma · {}",
                        preview.date,
                        backup_preview_meta(&preview.app_version, preview.encrypted)
                    )
                })
            })
            .unwrap_or_else(|| "Copia seleccionada".into())
    };
    let preview_count = move |pick: fn(&BackupPreviewDto) -> u64| {
        ctx.import_preview
            .with(|p| p.as_ref().map(|v| pick(v).to_string()).unwrap_or_else(|| "—".into()))
    };
    let preview_period = move || {
        ctx.import_preview.with(|p| {
            p.as_ref()
                .map(|v| backup_period_label(v.first_date.as_deref(), v.last_date.as_deref()))
                .unwrap_or_else(|| "—".into())
        })
    };
    let import_line = move || {
        ctx.import_preview.with(|p| {
            p.as_ref()
                .map(|v| {
                    import_preview_line(
                        v.counts.meals,
                        v.counts.measurements,
                        v.counts.routines,
                        v.counts.photos,
                    )
                })
                .unwrap_or_default()
        })
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" disabled=move || ctx.import_busy.get() on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Importar"</h1>
            </header>
            <p class="help data-intro">{file_line}</p>
            {move || ctx.import_error.get().map(|message| view! {
                <p class="help" role="alert" style="color:var(--danger)">{message}</p>
            })}
            <dl class="summary">
                <div><dt>"Comidas"</dt><dd>{move || preview_count(|v| v.counts.meals)}</dd></div>
                <div><dt>"Mediciones"</dt><dd>{move || preview_count(|v| v.counts.measurements)}</dd></div>
                <div><dt>"Rutinas"</dt><dd>{move || preview_count(|v| v.counts.routines)}</dd></div>
                <div><dt>"Fotos"</dt><dd>{move || preview_count(|v| v.counts.photos)}</dd></div>
                <div><dt>"Periodo"</dt><dd>{preview_period}</dd></div>
            </dl>
            {move || ctx.import_preview.get().is_none().then(|| view! {
                <form class="form" on:submit=move |ev| ev.prevent_default()>
                    <div class="field">
                        <label for="im-pass">"Contraseña de la copia"</label>
                        <input
                            id="im-pass"
                            type="password"
                            autocomplete="off"
                            aria-describedby="im-pass-help"
                            disabled=move || ctx.import_busy.get()
                            prop:value=move || ctx.import_password.get()
                            on:input=move |ev| ctx.import_password.set(event_value(&ev))
                        />
                        <p class="help" id="im-pass-help">"Solo si la copia está protegida con contraseña."</p>
                    </div>
                    <button
                        type="button"
                        class="btn btn-secondary"
                        disabled=move || ctx.import_busy.get() || ctx.import_path.get().is_none()
                        on:click=retry_click
                    >"Ver copia"</button>
                </form>
            })}
            {move || ctx.import_preview.get().is_some().then(|| view! {
                <section class="form">
                    <h2 class="subhead">"Qué hacer con ella"</h2>
                    <div class="seg" role="radiogroup" aria-label="Modo de importación">
                        <button
                            type="button"
                            role="radio"
                            aria-checked="true"
                            class="on"
                            disabled=move || ctx.import_busy.get()
                            on:click=merge_click
                        >"Fusionar"</button>
                        <button
                            type="button"
                            role="radio"
                            aria-checked="false"
                            disabled=move || ctx.import_busy.get()
                            on:click=replace_click
                        >"Reemplazar todo"</button>
                    </div>
                    <p class="help">"Fusionar añade lo que te falta y conserva lo que ya tienes aquí. Importarla dos veces no duplica nada."</p>
                    <p class="pending" role="status">{import_line}</p>
                </section>
            })}
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=move || ctx.import_busy.get()
                    on:click=cancel_click
                >"Cancelar"</button>
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.import_busy.get()
                    disabled=move || ctx.import_busy.get() || ctx.import_preview.get().is_none()
                    on:click=import_click
                >
                    {move || if ctx.import_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                    {move || if ctx.import_busy.get() { "Importando…" } else { "Importar" }}
                </button>
            </nav>
            <ConfirmDialog request=replace_confirm on_safe=on_safe on_danger=on_danger />
        </main>
    }
}

/// Error above the fixed buttons. It scrolls into view because on long screens
/// it would otherwise appear behind them and the tap would seem to do nothing.
#[component]
fn CloudError(message: String) -> impl IntoView {
    let node = NodeRef::<leptos::html::P>::new();
    Effect::new(move |_| {
        if let Some(element) = node.get() {
            element.scroll_into_view_with_bool(false);
        }
    });
    view! {
        <p node_ref=node class="help" role="alert" style="color:var(--danger)">{message}</p>
    }
}

#[component]
fn CloudConsentView(ctx: Ctx) -> impl IntoView {
    let adult = RwSignal::new(false);
    let health = RwSignal::new(false);
    let phrase_loss = RwSignal::new(false);
    let back = move |_| request_back(ctx);
    let submit = move |_| {
        cloud_sign_in_clicked(
            ctx,
            adult.get_untracked(),
            health.get_untracked(),
            phrase_loss.get_untracked(),
        );
    };
    let skip = move |_| {
        ctx.cloud.error.set(None);
        request_back(ctx);
    };
    let read_policy = move |_| {
        ctx.cloud.error.set(None);
        spawn_local(async move {
            match bridge::open_privacy_policy().await {
                Ok(()) => ctx.cloud.error.set(None),
                Err(message) => ctx.cloud.error.set(Some(message)),
            }
        });
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Cuenta y nube"</h1>
            </header>
            <p class="help data-intro">"Es opcional: sôma funciona completa sin cuenta. Si la activas, tus datos se guardan también en la nube y puedes verlos en otro teléfono."</p>
            <h2 class="subhead">"Qué se guarda"</h2>
            <ul class="facts">
                <li>"Tus comidas, medidas, plan, metas, rutina, registros de ejercicio, productos propios y algunos ajustes."</li>
                <li>"Se cifran en tu teléfono antes de salir. Nosotros no podemos leerlos."</li>
                <li>"El servidor ve tu correo, tu dirección IP y datos técnicos como la fecha y el tamaño de cada cambio. Google puede incluir tu nombre y tu foto de perfil."</li>
                <li>"Nunca se suben tus claves de IA ni tus fotos."</li>
            </ul>
            <h2 class="subhead">"Dónde y para qué"</h2>
            <ul class="facts">
                <li>"En Supabase, en Fráncfort (Alemania). Entras con tu cuenta de Google."</li>
                <li>"Solo para sincronizar tus teléfonos. Sin publicidad y sin vender nada."</li>
                <li>"Se conserva hasta que borres la cuenta. Puedes hacerlo aquí cuando quieras."</li>
            </ul>
            <h2 class="subhead">"Quién responde y tus derechos"</h2>
            <ul class="facts">
                <li>"Santiago Aristizabal Henao, Calle 91c #84-97, Medellín, Colombia. Correo aioniqsas@gmail.com, teléfono 301 525 3814."</li>
                <li>"Puedes conocer, corregir y borrar tus datos, pedir prueba de este permiso, retirarlo cuando quieras y quejarte ante la Superintendencia de Industria y Comercio."</li>
            </ul>
            <button
                type="button"
                class="btn btn-secondary policy-link"
                on:click=read_policy
            >"Leer la política de privacidad"</button>
            <h2 class="subhead">"Tu permiso"</h2>
            <p class="help data-intro">"Tus comidas y medidas son datos sensibles: no estás obligado a autorizar que se guarden en la nube."</p>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                <label class="check">
                    <input
                        type="checkbox"
                        prop:checked=move || adult.get()
                        on:change=move |ev| adult.set(event_input(&ev).map(|i| i.checked()).unwrap_or(false))
                    />
                    <span>"Tengo 18 años o más."</span>
                </label>
                <label class="check">
                    <input
                        type="checkbox"
                        prop:checked=move || health.get()
                        on:change=move |ev| health.set(event_input(&ev).map(|i| i.checked()).unwrap_or(false))
                    />
                    <span>"Autorizo guardar en la nube, cifrados, mis datos de comidas, medidas y ejercicio, que son datos de salud."</span>
                </label>
                <label class="check">
                    <input
                        type="checkbox"
                        prop:checked=move || phrase_loss.get()
                        on:change=move |ev| phrase_loss.set(event_input(&ev).map(|i| i.checked()).unwrap_or(false))
                    />
                    <span>"Entiendo que si pierdo mi frase de 24 palabras nadie podrá recuperar lo que hay en la nube."</span>
                </label>
            </form>
            {move || ctx.cloud.error.get().map(|message| view! { <CloudError message/> })}
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=move || ctx.cloud.busy.get()
                    on:click=skip
                >"Seguir sin cuenta"</button>
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.cloud.busy.get()
                    disabled=move || ctx.cloud.busy.get()
                    on:click=submit
                >
                    {move || if ctx.cloud.busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                    {move || if ctx.cloud.busy.get() { "Entrando…" } else { "Entrar con Google" }}
                </button>
            </nav>
        </main>
    }
}

#[component]
fn CloudPhraseView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
    let continue_click = move |_| {
        ctx.cloud.error.set(None);
        nav(ctx, NavOp::Push(Screen::NubeComprobar));
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Tu frase"</h1>
            </header>
            <p class="help data-intro">"Estas 24 palabras son la única llave de tus datos en la nube. Están en inglés: escríbelas en papel, tal cual y en orden. No volveremos a mostrarlas."</p>
            <ol class="phrase">
                {move || ctx.cloud.words.get().into_iter().map(|word| view! { <li>{word}</li> }).collect_view()}
            </ol>
            <p class="help data-intro">"La necesitarás para entrar en otro teléfono. No la envíes por chat ni la dejes en una captura de pantalla."</p>
            <nav class="dock">
                <button type="button" class="btn btn-primary" on:click=continue_click>"Ya la escribí"</button>
            </nav>
        </main>
    }
}

#[component]
fn CloudCheckView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
    let see_phrase = move |_| {
        if ctx.cloud.busy.get_untracked() {
            return;
        }
        ctx.cloud.error.set(None);
        nav(ctx, NavOp::Replace(Screen::NubeFrase));
    };
    let activate = move |_| cloud_create_clicked(ctx);
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Comprueba tu frase"</h1>
            </header>
            <p class="help data-intro">"Escribe estas tres palabras para confirmar que la tienes bien apuntada."</p>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                {(0..3).map(|idx| {
                    let input_id = format!("w{}", idx + 1);
                    let label_for = input_id.clone();
                    let label = move || {
                        let position = ctx
                            .cloud
                            .check_positions
                            .with(|p| p.get(idx).copied().unwrap_or(idx + 1));
                        format!("Palabra {position}")
                    };
                    view! {
                        <div class="field">
                            <label for=label_for>{label}</label>
                            <div class="input">
                                <input
                                    id=input_id
                                    type="text"
                                    autocomplete="off"
                                    autocapitalize="none"
                                    spellcheck="false"
                                    prop:value=move || ctx.cloud.answers.with(|a| a[idx].clone())
                                    on:input=move |ev| {
                                        let text = event_value(&ev);
                                        ctx.cloud.error.set(None);
                                        ctx.cloud.answers.update(|a| a[idx] = text);
                                    }
                                />
                            </div>
                        </div>
                    }
                }).collect_view()}
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=move || ctx.cloud.busy.get()
                    on:click=see_phrase
                >"Ver la frase"</button>
            </form>
            {move || ctx.cloud.error.get().map(|message| view! { <CloudError message/> })}
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.cloud.busy.get()
                    disabled=move || ctx.cloud.busy.get()
                    on:click=activate
                >
                    {move || if ctx.cloud.busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                    {move || if ctx.cloud.busy.get() { "Activando…" } else { "Activar sincronización" }}
                </button>
            </nav>
        </main>
    }
}

#[component]
fn CloudWriteView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
    let lost = move |_| request_cloud_delete_account(ctx);
    let enter = move |_| cloud_enter_clicked(ctx);
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Escribe tu frase"</h1>
            </header>
            <p class="help data-intro">"Esta cuenta ya tiene datos en la nube. Escribe las 24 palabras que apuntaste, separadas por espacios."</p>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                <div class="field">
                    <label for="fr">"Frase de 24 palabras"</label>
                    <textarea
                        id="fr"
                        class="textarea"
                        rows="5"
                        autocomplete="off"
                        autocapitalize="none"
                        spellcheck="false"
                        prop:value=move || ctx.cloud.phrase_input.get()
                        on:input=move |ev| {
                            ctx.cloud.phrase_input.set(event_textarea_value(&ev));
                            ctx.cloud.error.set(None);
                        }
                    ></textarea>
                    <p class="help" role="status">{move || cloud_phrase_count_label(&ctx.cloud.phrase_input.get())}</p>
                </div>
                <p class="help">"Lo que ya tienes en este teléfono se junta con lo de la nube. Si algo no coincide, se queda la versión de la nube."</p>
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=move || ctx.cloud.busy.get()
                    on:click=lost
                >"Perdí mi frase"</button>
            </form>
            {move || ctx.cloud.error.get().map(|message| view! { <CloudError message/> })}
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.cloud.busy.get()
                    disabled=move || ctx.cloud.busy.get() || !cloud_phrase_ready(&ctx.cloud.phrase_input.get())
                    on:click=enter
                >
                    {move || if ctx.cloud.busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                    {move || if ctx.cloud.busy.get() { "Entrando…" } else { "Entrar" }}
                </button>
            </nav>
        </main>
    }
}

#[component]
fn CloudActiveView(ctx: Ctx) -> impl IntoView {
    let back = move |_| request_back(ctx);
    let sync = move |_| cloud_sync_clicked(ctx);
    let sign_out = move |_| request_cloud_sign_out(ctx);
    let delete_account = move |_| request_cloud_delete_account(ctx);
    let sign_in_again = move |_| cloud_sign_in_clicked(ctx, true, true, true);
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"Cuenta y nube"</h1>
            </header>
            {move || {
                let Some(status) = ctx.cloud.status.get() else {
                    return view! {
                        <p class="help data-intro">"Cargando…"</p>
                    }.into_any();
                };
                if status.state == "signed_out" {
                    return view! {
                        <p class="help data-intro">"Tu sesión se cerró en este teléfono. Tus datos siguen aquí y no se borró nada de la nube. Entra otra vez con la misma cuenta de Google para seguir sincronizando."</p>
                        {status.error.filter(|e| !e.trim().is_empty()).map(|message| view! {
                            <p class="help" role="alert" style="color:var(--danger)">{message}</p>
                        })}
                        {move || ctx.cloud.error.get().map(|message| view! { <CloudError message/> })}
                        <nav class="dock">
                            <button
                                type="button"
                                class="btn btn-secondary"
                                disabled=move || ctx.cloud.busy.get()
                                on:click=sign_out
                            >"Quitar cuenta"</button>
                            <button
                                type="button"
                                class="btn btn-primary"
                                class:loading=move || ctx.cloud.busy.get()
                                disabled=move || ctx.cloud.busy.get()
                                on:click=sign_in_again
                            >
                                {move || if ctx.cloud.busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                                {move || if ctx.cloud.busy.get() { "Entrando…" } else { "Entrar con Google" }}
                            </button>
                        </nav>
                    }.into_any();
                }
                if status.state != "linked" {
                    return view! {
                        <p class="help data-intro">"No hay una cuenta vinculada en este teléfono."</p>
                    }.into_any();
                }
                let email = status.email.clone().unwrap_or_else(|| "—".into());
                let skipped = cloud_skipped_note(status.skipped);
                view! {
                    <dl class="summary">
                        <div><dt>"Cuenta"</dt><dd>{email}</dd></div>
                        <div><dt>"Estado"</dt><dd>{move || ctx.cloud.status.with(|s| s.as_ref().map(|v| cloud_status_label(v.syncing, v.error.as_deref())).unwrap_or_else(|| "Al día".into()))}</dd></div>
                        <div><dt>"Última vez"</dt><dd>{move || ctx.cloud.status.with(|s| s.as_ref().map(|v| cloud_last_sync_label(v.last_sync_ms, js_sys::Date::now() as i64, bridge::local_offset_minutes())).unwrap_or_else(|| "Aún no se ha sincronizado.".into()))}</dd></div>
                    </dl>
                    {skipped.map(|note| view! { <p class="help" role="status">{note}</p> })}
                    {move || ctx.cloud.error.get().map(|message| view! { <CloudError message/> })}
                    <div class="form">
                        <p class="help">"Los cambios se suben solos cuando hay internet. Las fotos y las claves de IA se quedan en este teléfono."</p>
                        <button
                            type="button"
                            class="btn btn-secondary"
                            class:loading=move || ctx.cloud.sync_busy.get()
                            disabled=move || ctx.cloud.sync_busy.get() || ctx.cloud.busy.get()
                            on:click=sync
                        >
                            {move || if ctx.cloud.sync_busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                            {move || if ctx.cloud.sync_busy.get() { "Sincronizando…" } else { "Sincronizar ahora" }}
                        </button>
                        <button
                            type="button"
                            class="btn btn-secondary"
                            class:loading=move || ctx.cloud.busy.get()
                            disabled=move || ctx.cloud.busy.get() || ctx.cloud.sync_busy.get()
                            on:click=sign_out
                        >
                            {move || if ctx.cloud.busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                            {move || if ctx.cloud.busy.get() { "Cerrando sesión…" } else { "Cerrar sesión" }}
                        </button>
                    </div>
                    <section class="danger-zone">
                        <p class="help">"Borra la cuenta y todo lo que hay en la nube. Lo de este teléfono no se toca."</p>
                        <button
                            type="button"
                            class="btn btn-danger-outline"
                            class:loading=move || ctx.cloud.busy.get()
                            disabled=move || ctx.cloud.busy.get() || ctx.cloud.sync_busy.get()
                            on:click=delete_account
                        >
                            {move || if ctx.cloud.busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                            {move || if ctx.cloud.busy.get() { "Borrando…" } else { "Borrar cuenta y nube" }}
                        </button>
                    </section>
                }.into_any()
            }}
        </main>
    }
}

#[component]
fn IaGratisView(ctx: Ctx) -> impl IntoView {
    let adult = RwSignal::new(false);
    let health = RwSignal::new(false);
    let back = move |_| request_back(ctx);
    let skip = move |_| {
        ctx.free_ai.error.set(None);
        request_back(ctx);
    };
    let read_policy = move |_| {
        ctx.free_ai.error.set(None);
        spawn_local(async move {
            match bridge::open_privacy_policy().await {
                Ok(()) => ctx.free_ai.error.set(None),
                Err(message) => ctx.free_ai.error.set(Some(message)),
            }
        });
    };
    let submit = move |_| {
        let free = ctx.free_ai;
        if free.busy.get_untracked() {
            return;
        }
        let adult_checked = adult.get_untracked();
        let health_checked = health.get_untracked();
        if let Some(message) = free_ai_consent_error(adult_checked, health_checked) {
            free.error.set(Some(message.to_string()));
            return;
        }
        free.error.set(None);
        free.busy.set(true);
        let seq = free.seq.get_untracked().wrapping_add(1);
        free.seq.set(seq);
        let origin = ctx.screen.get_untracked();
        spawn_local(async move {
            let result = bridge::free_ai_activate(adult_checked, health_checked).await;
            if free.seq.get_untracked() != seq {
                return;
            }
            if ctx.screen.get_untracked() != origin {
                free.busy.set(false);
                refresh_free_ai_status(ctx);
                return;
            }
            match result {
                Ok(status) => {
                    free.available.set(status.available);
                    free.active.set(status.active);
                    free.busy.set(false);
                    free.error.set(None);
                    let date = bridge::today_local_ymd();
                    if let Ok(today) = bridge::load_today(&date).await {
                        ctx.today.set(today);
                    }
                    if let Ok(overview) = bridge::load_plan_overview(&date).await {
                        ctx.overview.set(overview);
                    }
                    reload_settings_form(ctx).await;
                    request_back(ctx);
                }
                Err(message) => {
                    free.busy.set(false);
                    free.error.set(Some(message));
                }
            }
        });
    };
    view! {
        <main class="screen">
            <header class="topbar sub">
                <button type="button" class="icon-btn" aria-label="Volver" on:click=back>
                    <svg aria-hidden="true" focusable="false"><use href="#i-back"></use></svg>
                </button>
                <h1 class="title" tabindex="-1">"IA gratis de sôma"</h1>
            </header>
            <p class="help data-intro">"Toma una foto o escribe lo que comiste y la IA calcula las calorías. Es gratis y no tienes que configurar nada."</p>
            <h2 class="subhead">"Qué se envía"</h2>
            <ul class="facts">
                <li>"Las fotos y los textos que pides analizar. Si generas una rutina, también tu rango de edad, nivel de actividad, meta y preferencias."</li>
                <li>"Pasan por nuestro servidor y van a Gemini, de Google. Pueden procesarse en Estados Unidos u otros países."</li>
                <li>"Usamos el plan gratis de Gemini: Google puede guardar, leer y usar lo que envías para mejorar sus productos, también con revisores humanos. Nosotros no lo guardamos."</li>
                <li>"No envíes fotos con personas, documentos ni nada que no quieras compartir."</li>
            </ul>
            <h2 class="subhead">"Qué guardamos"</h2>
            <ul class="facts">
                <li>"Tu correo de Google, este permiso y cuántos análisis haces al día. Google puede incluir tu nombre y tu foto de perfil."</li>
                <li>"Hay un límite de análisis por día. Puedes desactivarla y borrar esto en Ajustes."</li>
            </ul>
            <h2 class="subhead">"Quién responde y tus derechos"</h2>
            <ul class="facts">
                <li>"Santiago Aristizabal Henao, Calle 91c #84-97, Medellín, Colombia. Correo aioniqsas@gmail.com, teléfono 301 525 3814."</li>
                <li>"Puedes conocer, corregir y borrar tus datos, pedir prueba de este permiso, retirarlo cuando quieras y quejarte ante la Superintendencia de Industria y Comercio."</li>
            </ul>
            <button
                type="button"
                class="btn btn-secondary policy-link"
                on:click=read_policy
            >"Leer la política de privacidad"</button>
            <h2 class="subhead">"Tu permiso"</h2>
            <p class="help data-intro">"Lo que comes y tus medidas son datos sensibles: no estás obligado a autorizar su envío. También puedes usar tu propia clave de IA."</p>
            <form class="form" on:submit=move |ev| ev.prevent_default()>
                <label class="check">
                    <input
                        type="checkbox"
                        prop:checked=move || adult.get()
                        on:change=move |ev| adult.set(event_input(&ev).map(|i| i.checked()).unwrap_or(false))
                    />
                    <span>"Tengo 18 años o más."</span>
                </label>
                <label class="check">
                    <input
                        type="checkbox"
                        prop:checked=move || health.get()
                        on:change=move |ev| health.set(event_input(&ev).map(|i| i.checked()).unwrap_or(false))
                    />
                    <span>"Autorizo enviar a Google lo que pida analizar, que puede incluir datos de salud, y entiendo que Google puede leerlo y usarlo."</span>
                </label>
            </form>
            {move || ctx.free_ai.error.get().map(|message| view! { <CloudError message/> })}
            <nav class="dock">
                <button
                    type="button"
                    class="btn btn-secondary"
                    disabled=move || ctx.free_ai.busy.get()
                    on:click=skip
                >"Ahora no"</button>
                <button
                    type="button"
                    class="btn btn-primary"
                    class:loading=move || ctx.free_ai.busy.get()
                    disabled=move || ctx.free_ai.busy.get()
                    on:click=submit
                >
                    {move || if ctx.free_ai.busy.get() { Some(view! { <span class="spinner" aria-hidden="true"></span> }) } else { None }}
                    {move || if ctx.free_ai.busy.get() { "Activando…" } else { "Activar con Google" }}
                </button>
            </nav>
        </main>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

#[cfg(test)]
mod nav_ui_tests {
    use super::*;

    fn all_screens() -> Vec<Screen> {
        vec![
            Screen::Hoy,
            Screen::Analizando,
            Screen::SinRed,
            Screen::Api,
            Screen::Ilegible,
            Screen::Revisar,
            Screen::Detalle,
            Screen::Foto,
            Screen::Ajustes,
            Screen::Plan,
            Screen::Progreso,
            Screen::Historial,
            Screen::Texto,
            Screen::Rutina,
            Screen::Escanear,
            Screen::ManualCodigo,
            Screen::Buscando,
            Screen::Producto,
            Screen::ProductoSinDatos,
            Screen::Etiqueta,
            Screen::Manual,
            Screen::Datos,
            Screen::DatosImportar,
            Screen::Nube,
            Screen::NubeFrase,
            Screen::NubeComprobar,
            Screen::NubeEscribir,
            Screen::NubeActiva,
            Screen::IaGratis,
        ]
    }

    #[test]
    fn every_screen_round_trips_nav_name_and_back_reaches_home() {
        for screen in all_screens() {
            assert_eq!(
                Screen::from_nav_name(screen.nav_name()),
                Some(screen),
                "nav_name must round-trip for {screen:?}"
            );
            let mut stack = NavStack::new(Screen::Hoy);
            if screen != Screen::Hoy {
                assert!(stack.push(screen));
                let encoded = nav_encode(&stack);
                assert_eq!(nav_parse(Some(&encoded)), stack);
            }
            let kind = screen.kind();
            let needs_dirty = needs_confirmation(
                kind,
                NavState {
                    dirty: true,
                    source_is_text: false,
                },
            );
            match kind {
                ScreenKind::Root => {
                    assert_eq!(screen, Screen::Hoy);
                    assert!(!needs_dirty);
                    assert_eq!(stack.pop(), None, "root never pops");
                }
                ScreenKind::Transient | ScreenKind::Stacked => {
                    if kind == ScreenKind::Transient {
                        assert!(needs_dirty);
                    }
                    assert_eq!(stack.pop(), Some(Screen::Hoy), "back reaches Hoy");
                }
            }
            assert_eq!(stack.current(), Screen::Hoy);
            assert!(stack.is_root());
        }
    }

    #[test]
    fn transient_screens_are_the_documented_set_and_stacked_default_holds() {
        let transient: Vec<Screen> = all_screens()
            .into_iter()
            .filter(|s| s.kind() == ScreenKind::Transient)
            .collect();
        assert_eq!(
            transient,
            vec![
                Screen::Analizando,
                Screen::SinRed,
                Screen::Api,
                Screen::Ilegible,
                Screen::Buscando,
                Screen::Etiqueta,
            ]
        );
        for screen in all_screens() {
            if screen != Screen::Hoy && !transient.contains(&screen) {
                assert_eq!(screen.kind(), ScreenKind::Stacked, "{screen:?}");
            }
        }
    }

    #[test]
    fn form_dirty_helpers_ignore_error_fields_and_detect_edits() {
        let mut initial = BodyForm::blank("2026-12-19");
        let mut current = initial.clone();
        current.error = Some((Field::Form, "error".into()));
        assert!(!body_form_dirty(&initial, &current));
        current.weight = "80".into();
        assert!(body_form_dirty(&initial, &current));
        initial.weight = "80".into();
        assert!(!body_form_dirty(&initial, &current));

        let initial = ManualForm::default();
        let mut current = initial.clone();
        current.save_error = Some("error".into());
        assert!(!manual_form_dirty(&initial, &current));
        current.name = "Avena".into();
        assert!(manual_form_dirty(&initial, &current));
        current.name = initial.name.clone();
        assert!(!manual_form_dirty(&initial, &current));
        current.unit = UnitKind::Ml;
        assert!(manual_form_dirty(&initial, &current));

        let initial = SettingsForm::default();
        let mut current = initial.clone();
        current.reveal = true;
        current.model_error = Some("error".into());
        assert!(!settings_form_dirty(&initial, &current));
        current.providers[0].model = "gemini-3.5-flash".into();
        assert!(settings_form_dirty(&initial, &current));
        current.providers[0].model = initial.providers[0].model.clone();
        assert!(!settings_form_dirty(&initial, &current));
        current.provider = "openai".into();
        assert!(settings_form_dirty(&initial, &current));
        current.provider = initial.provider.clone();
        current.providers[1].api_key = "sk-prueba".into();
        assert!(settings_form_dirty(&initial, &current));
        current.providers[1].api_key.clear();
        assert!(!settings_form_dirty(&initial, &current));
        let initial = SettingsForm { adaptive: true, ..SettingsForm::default() };
        let mut current = initial.clone();
        current.adaptive = false;
        assert!(settings_form_dirty(&initial, &current));
        current.adaptive = true;
        assert!(!settings_form_dirty(&initial, &current));
        current.web_research = !initial.web_research;
        assert!(settings_form_dirty(&initial, &current));
        current.web_research = initial.web_research;
        assert!(!settings_form_dirty(&initial, &current));
    }
}


    #[test]
    fn birth_date_picker_validation_and_stored_value_roundtrip() {
        let overview = PlanOverviewDto {
            profile: Some(ProfileDto {
                sex: "female".into(),
                birth_date: "1990-05-15".into(),
                height_cm: 165.0,
                activity_level: "moderate".into(),
                goal: "lose".into(),
                pace_kg_per_week: 0.5,
                target_weight_kg: Some(60.0),
            }),
            latest_measurement: Some(MeasurementDto {
                date: "2026-12-18".into(),
                weight_kg: 70.0,
                waist_cm: Some(80.0),
                neck_cm: Some(32.0),
                hip_cm: Some(98.0),
            }),
            ..PlanOverviewDto::default()
        };
        let mut form = BodyForm::from_overview(&overview, "2026-12-18");
        let (profile, _) = plan_payloads(&form, "2026-12-18").unwrap();
        assert_eq!(profile.birth_date, "1990-05-15");

        for (birth, message) in [
            ("", "Escribe tu fecha de nacimiento."),
            ("   ", "Escribe tu fecha de nacimiento."),
            ("2026-12-19", "La fecha de nacimiento no puede estar en el futuro."),
            ("2026-12-18", "La edad debe estar entre 13 y 100 años."),
            ("2013-12-19", "La edad debe estar entre 13 y 100 años."),
            ("1925-12-18", "La edad debe estar entre 13 y 100 años."),
            ("0001-01-01", "La edad debe estar entre 13 y 100 años."),
            ("9999-12-31", "La fecha de nacimiento no puede estar en el futuro."),
            ("2011-02-29", "Escribe una fecha de nacimiento válida."),
        ] {
            form.birth = birth.into();
            assert_eq!(
                plan_payloads(&form, "2026-12-18").unwrap_err(),
                (Field::Birth, message.to_string()),
                "birth {birth:?}"
            );
        }
        for birth in ["2013-12-18", "1925-12-19", "2012-02-29", "2000-02-29"] {
            form.birth = birth.into();
            assert_eq!(
                plan_payloads(&form, "2026-12-18").unwrap().0.birth_date,
                birth,
                "birth {birth:?}"
            );
        }
    }

    #[test]
    fn optional_measures_handle_empty_comma_out_of_range_and_neck_waist() {
        let mut form = BodyForm::blank("2026-12-18");
        form.birth = "1990-05-15".into();
        form.height = "178".into();
        form.weight = "88,7".into();
        form.waist = "99".into();
        form.target = "82".into();
        form.neck.clear();
        form.hip.clear();
        let (_, measurement) = plan_payloads(&form, "2026-12-18").unwrap();
        assert_eq!(measurement.neck_cm, None);
        assert_eq!(measurement.hip_cm, None);

        form.neck = "38,5".into();
        form.hip = "98,5".into();
        let (_, measurement) = plan_payloads(&form, "2026-12-18").unwrap();
        assert_eq!(measurement.neck_cm, Some(38.5));
        assert_eq!(measurement.hip_cm, Some(98.5));

        for (neck, hip, field, message) in [
            ("19,9", "", Field::Neck, "El cuello debe estar entre 20 y 100 cm."),
            ("100,1", "", Field::Neck, "El cuello debe estar entre 20 y 100 cm."),
            ("40", "49,9", Field::Hip, "La cadera debe estar entre 50 y 250 cm."),
            ("40", "250,1", Field::Hip, "La cadera debe estar entre 50 y 250 cm."),
            ("99", "", Field::Neck, "El cuello debe ser menor que la cintura."),
            ("100", "", Field::Neck, "El cuello debe ser menor que la cintura."),
        ] {
            form.neck = neck.into();
            form.hip = hip.into();
            assert_eq!(
                plan_payloads(&form, "2026-12-18").unwrap_err(),
                (field, message.to_string()),
                "neck {neck:?} hip {hip:?}"
            );
            assert_eq!(
                measurement_payload(&form).unwrap_err(),
                (field, message.to_string()),
                "measurement neck {neck:?} hip {hip:?}"
            );
        }
    }
#[cfg(test)]
mod s31_ui_tests {
    use super::*;

    fn provider_dto(id: &str, label: &str, has_api_key: bool, model: &str) -> ProviderSettingsDto {
        ProviderSettingsDto {
            provider: id.into(),
            label: label.into(),
            has_api_key,
            model: model.into(),
            models: vec![ModelOptionDto {
                id: "default-model".into(),
                label: "Default".into(),
            }],
            model_notice: None,
            web_research_supported: id == "gemini",
        }
    }

    #[test]
    fn settings_form_keeps_custom_model_and_flags_deleted_key_as_dirty() {
        let dto = SettingsDto {
            provider: "gemini".into(),
            has_api_key: true,
            model: "gemini-2.5-pro".into(),
            models: vec![ModelOptionDto {
                id: "gemini-3.5-flash-lite".into(),
                label: "Gemini 3.5 Flash Lite".into(),
            }],
            model_notice: None,
            adaptive: true,
            web_research: true,
            web_research_supported: true,
            providers: vec![
                provider_dto("gemini", "Gemini", true, "gemini-2.5-pro"),
                provider_dto("openai", "OpenAI", false, "gpt-6-luna"),
                provider_dto("anthropic", "Anthropic", false, "claude-sonnet-5-5"),
            ],
        };
        let form = settings_form_from_dto(dto);
        let idx = current_provider_index(&form);
        assert_eq!(form.providers[idx].model, "gemini-2.5-pro");
        assert!(form.providers[idx].has_api_key);
        assert!(form.providers[idx].api_key.is_empty());
        assert!(form.providers[idx].models.iter().all(|m| m.id != "gemini-2.5-pro"));
        let initial = form.clone();
        let mut after_delete = form;
        after_delete.providers[idx].has_api_key = false;
        assert!(settings_form_dirty(&initial, &after_delete));
    }
}
