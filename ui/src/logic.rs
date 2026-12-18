//! Pure presentation logic for sôma (formatting, screen state, draft scaling).
//! Kept free of wasm/DOM so it can be tested on the host.

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Nutrients {
    pub kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
}

impl Nutrients {
    pub fn scaled(self, factor: f64) -> Self {
        Self {
            kcal: self.kcal * factor,
            protein_g: self.protein_g * factor,
            carbs_g: self.carbs_g * factor,
            fat_g: self.fat_g * factor,
        }
    }
}

pub fn fmt_number(n: f64) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    let rounded = n.round() as i64;
    if rounded == 0 {
        return "0".into();
    }
    let sign = if rounded < 0 { "−" } else { "" };
    let digits = rounded.unsigned_abs().to_string();
    let mut grouped = String::new();
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    format!("{sign}{grouped}")
}

pub fn fmt_debit(kcal: f64) -> String {
    format!("−{}", fmt_number(kcal.abs()))
}

pub fn fmt_plain(n: f64) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    if n == n.trunc() {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

pub fn fmt_decimal(n: f64, decimals: usize) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    let mut text = format!("{n:.decimals$}");
    text = text.replace('-', "−");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "−0" {
        return "0".into();
    }
    text.replace('.', ",")
}

pub fn signed_decimal(n: f64, decimals: usize) -> String {
    if !n.is_finite() || n.abs() < 0.000_001 {
        return "0".into();
    }
    let body = fmt_decimal(n.abs(), decimals);
    if n < 0.0 {
        format!("−{body}")
    } else {
        format!("+{body}")
    }
}

pub fn goal_headline(goal: &str, pace: f64) -> String {
    match goal {
        "lose" => format!("Para perder {} kg por semana", fmt_decimal(pace, 2)),
        "gain" => format!("Para ganar {} kg por semana", fmt_decimal(pace, 2)),
        _ => "Para mantener tu peso".into(),
    }
}

pub fn plan_goal_summary(goal: &str, pace: f64) -> String {
    match goal {
        "lose" => format!("Perder grasa · {} kg por semana", fmt_decimal(pace, 2)),
        "gain" => format!("Ganar músculo · {} kg por semana", fmt_decimal(pace, 2)),
        _ => "Mantener peso".into(),
    }
}

pub fn bmi_category_label(category: &str) -> &'static str {
    match category {
        "underweight" => "Bajo peso",
        "normal" => "Normal",
        "overweight" => "Sobrepeso",
        "obese" => "Obesidad",
        _ => "—",
    }
}

pub fn waist_category_label(category: &str) -> &'static str {
    match category {
        "healthy" => "Saludable",
        "elevated" => "Elevada",
        "high" => "Alta",
        _ => "—",
    }
}

pub fn breakdown_rows(
    goal: &str,
    bmr_kcal: f64,
    activity_factor: f64,
    tdee_kcal: f64,
    applied_daily_adjustment_kcal: f64,
) -> Vec<(String, String)> {
    let adjustment = match goal {
        "lose" => (
            "Déficit diario".to_string(),
            format!("{} kcal", fmt_number(applied_daily_adjustment_kcal)),
        ),
        "gain" if applied_daily_adjustment_kcal > 0.0 => (
            "Superávit diario".to_string(),
            format!("+{} kcal", fmt_number(applied_daily_adjustment_kcal)),
        ),
        "gain" => (
            "Superávit diario".to_string(),
            format!("{} kcal", fmt_number(applied_daily_adjustment_kcal)),
        ),
        _ => ("Balance diario".to_string(), "0 kcal".to_string()),
    };
    vec![
        (
            "Metabolismo basal".to_string(),
            format!("{} kcal", fmt_number(bmr_kcal)),
        ),
        (
            format!("Gasto con actividad (×{})", fmt_decimal(activity_factor, 3)),
            format!("{} kcal", fmt_number(tdee_kcal)),
        ),
        adjustment,
    ]
}

pub fn indicator_rows(
    bmi: f64,
    bmi_category: &str,
    waist_to_height_ratio: Option<f64>,
    waist_category: Option<&str>,
    body_fat_percent: Option<f64>,
) -> Vec<(String, String)> {
    let waist = match (waist_to_height_ratio, waist_category) {
        (Some(ratio), Some(category)) => {
            format!("{} · {}", fmt_decimal(ratio, 2), waist_category_label(category))
        }
        _ => "—".to_string(),
    };
    let fat = match body_fat_percent {
        Some(percent) => format!("{} %", fmt_decimal(percent, 1)),
        None => "—".to_string(),
    };
    vec![
        (
            "IMC".to_string(),
            format!("{} · {}", fmt_decimal(bmi, 1), bmi_category_label(bmi_category)),
        ),
        ("Cintura / estatura".to_string(), waist),
        ("Grasa estimada".to_string(), fat),
    ]
}

pub fn adjusted_note(
    floor_applied: bool,
    cap_applied: bool,
    goal: &str,
    safety_floor_kcal: f64,
) -> Option<String> {
    if floor_applied {
        Some(format!(
            "Meta ajustada por seguridad al piso de {} kcal.",
            fmt_number(safety_floor_kcal)
        ))
    } else if cap_applied {
        if goal == "gain" {
            Some("Meta ajustada al límite de superávit del 20 % del gasto diario.".into())
        } else {
            Some("Meta ajustada al límite de déficit del 25 % del gasto diario.".into())
        }
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanField {
    BirthDate,
    Height,
    Weight,
    Waist,
    Neck,
    Hip,
    Pace,
    TargetWeight,
    Form,
}

pub fn plan_error_field(message: &str) -> PlanField {
    let lower = message.to_lowercase();
    if lower.contains("peso objetivo") {
        PlanField::TargetWeight
    } else if lower.contains("estatura") {
        PlanField::Height
    } else if lower.contains("cintura") {
        PlanField::Waist
    } else if lower.contains("cuello") {
        PlanField::Neck
    } else if lower.contains("cadera") {
        PlanField::Hip
    } else if lower.contains("ritmo") {
        PlanField::Pace
    } else if lower.contains("fecha") || lower.contains("edad") || lower.contains("calendario") {
        PlanField::BirthDate
    } else if lower.contains("peso") {
        PlanField::Weight
    } else {
        PlanField::Form
    }
}

pub fn parse_decimal_text(text: &str) -> Option<f64> {
    let cleaned = text.trim().replace(',', ".");
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub const NUMBER_ERROR: &str = "Escribe un número válido.";

pub fn parse_optional_decimal_text(text: &str) -> Result<Option<f64>, &'static str> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    parse_decimal_text(text).map(Some).ok_or(NUMBER_ERROR)
}

pub fn short_date(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return "—".into();
    }
    let (Ok(month), Ok(day)) = (
        date[5..7].parse::<usize>(),
        date[8..10].parse::<u32>(),
    ) else {
        return "—".into();
    };
    if !(1..=12).contains(&month) || day == 0 {
        return "—".into();
    }
    format!("{day} {}", MONTHS[month - 1])
}

pub fn goal_progress_line(
    target_weight: Option<f64>,
    current_weight: f64,
    goal: &str,
    weeks: Option<f64>,
) -> String {
    let Some(target) = target_weight else {
        return "Sin peso objetivo".into();
    };
    let remaining = match goal {
        "lose" => (current_weight - target).max(0.0),
        "gain" => (target - current_weight).max(0.0),
        _ => (target - current_weight).abs(),
    };
    if remaining < 0.05 {
        return format!("Objetivo {} kg · lo alcanzaste", fmt_decimal(target, 1));
    }
    let base = format!(
        "Objetivo {} kg · faltan {} kg",
        fmt_decimal(target, 1),
        fmt_decimal(remaining, 1)
    );
    match weeks {
        Some(weeks) if weeks.is_finite() && weeks > 0.0 => {
            let rounded = weeks.round() as i64;
            let unit = if rounded == 1 { "semana" } else { "semanas" };
            format!("{base} (≈ {rounded} {unit})")
        }
        _ => base,
    }
}

pub fn progress_weight_label(first_date: &str) -> String {
    format!("Cambio desde el {}", short_date(first_date))
}

pub fn signed_weight(change_kg: f64, decimals: usize) -> String {
    format!("{} kg", signed_decimal(change_kg, decimals))
}

pub fn weekly_average_line(average: Option<f64>) -> String {
    match average {
        Some(value) => format!("{} kg", signed_decimal(value, 2)),
        None => "—".into(),
    }
}

pub fn waist_summary_line(waist: Option<f64>, change: Option<f64>) -> String {
    let Some(waist) = waist else {
        return "—".into();
    };
    match change {
        Some(change) => format!(
            "{} cm · {} cm",
            fmt_decimal(waist, 1),
            signed_decimal(change, 1)
        ),
        None => format!("{} cm", fmt_decimal(waist, 1)),
    }
}

pub fn newest_first(dates: &[String]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..dates.len()).collect();
    order.sort_by(|&a, &b| dates[b].cmp(&dates[a]).then(b.cmp(&a)));
    order
}

pub fn measurement_meta(index_desc: usize, total: usize, date: &str, today: &str) -> String {
    if total <= 1 {
        "Inicio".into()
    } else if index_desc == 0 {
        if date == today {
            "Hoy".into()
        } else {
            "Última".into()
        }
    } else if index_desc + 1 == total {
        "Inicio".into()
    } else {
        format!("Medición {}", total - index_desc)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartTick {
    pub y: f64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartPoint {
    pub x: f64,
    pub y: f64,
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrendChart {
    pub ticks: Vec<ChartTick>,
    pub points: Vec<ChartPoint>,
    pub target_y: Option<f64>,
    pub target_label: Option<String>,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
    pub aria_label: String,
    pub empty: bool,
}

pub fn chart_layout(weights: &[(String, f64)], target: Option<f64>) -> TrendChart {
    if weights.is_empty() {
        return TrendChart {
            ticks: vec![],
            points: vec![],
            target_y: None,
            target_label: None,
            first_date: None,
            last_date: None,
            aria_label: "Sin mediciones todavía".into(),
            empty: true,
        };
    }
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for (_, weight) in weights {
        min = min.min(*weight);
        max = max.max(*weight);
    }
    if let Some(target) = target {
        min = min.min(target);
        max = max.max(target);
    }
    let top = max.ceil();
    let bottom = min.floor();
    let (top, bottom) = if top <= bottom {
        (bottom + 1.0, bottom)
    } else {
        (top, bottom)
    };
    let y_for = |value: f64| 16.0 + (top - value) / (top - bottom) * 108.0;
    let ticks = (0..4)
        .map(|i| {
            let y = 16.0 + 36.0 * i as f64;
            let value = top - (top - bottom) * i as f64 / 3.0;
            ChartTick {
                y,
                label: fmt_number(value.round()),
            }
        })
        .collect();
    let count = weights.len();
    let points = weights
        .iter()
        .enumerate()
        .map(|(i, (_, weight))| {
            let x = if count == 1 {
                170.0
            } else {
                40.0 + 260.0 * i as f64 / (count - 1) as f64
            };
            ChartPoint {
                x,
                y: y_for(*weight),
                weight: *weight,
            }
        })
        .collect();
    let target_y = target.map(&y_for);
    let target_label = target.map(|t| format!("Objetivo {} kg", fmt_decimal(t, 1)));
    let first_date = Some(short_date(&weights[0].0));
    let last_date = Some(short_date(&weights[count - 1].0));
    let mut aria = if count == 1 {
        format!(
            "Peso de {} kg el {}",
            fmt_decimal(weights[0].1, 1),
            short_date(&weights[0].0)
        )
    } else {
        format!(
            "Peso de {} kg el {} a {} kg el {}",
            fmt_decimal(weights[0].1, 1),
            short_date(&weights[0].0),
            fmt_decimal(weights[count - 1].1, 1),
            short_date(&weights[count - 1].0)
        )
    };
    if let Some(target) = target {
        aria.push_str(&format!("; objetivo {} kg", fmt_decimal(target, 1)));
    }
    TrendChart {
        ticks,
        points,
        target_y,
        target_label,
        first_date,
        last_date,
        aria_label: aria,
        empty: false,
    }
}

pub const MAX_PHOTO_SIDE: u32 = 1536;
pub const PHOTO_JPEG_QUALITY: f64 = 0.82;

/// Bounds the longest side to `max`, preserving aspect ratio and never upscaling.
pub fn scaled_dimensions(width: u32, height: u32, max: u32) -> (u32, u32) {
    if width == 0 || height == 0 || max == 0 {
        return (width, height);
    }
    let longest = width.max(height);
    if longest <= max {
        return (width, height);
    }
    let scale = f64::from(max) / f64::from(longest);
    let scaled_w = (f64::from(width) * scale).round().max(1.0) as u32;
    let scaled_h = (f64::from(height) * scale).round().max(1.0) as u32;
    if width >= height {
        (max, scaled_h.min(max))
    } else {
        (scaled_w.min(max), max)
    }
}

pub fn format_ymd(y: i32, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn spanish_date(y: i32, m: u32, d: u32) -> String {
    const WEEKDAYS: [&str; 7] = [
        "Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado", "Domingo",
    ];
    const MONTHS: [&str; 12] = [
        "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto",
        "septiembre", "octubre", "noviembre", "diciembre",
    ];
    let weekday = WEEKDAYS[((days_from_civil(y, m, d) + 3).rem_euclid(7)) as usize];
    let month = MONTHS[(m.clamp(1, 12) - 1) as usize];
    format!("{weekday} {d} de {month}")
}

pub fn local_hhmm(unix_secs: i64, offset_minutes: i32) -> String {
    let local = unix_secs + i64::from(offset_minutes) * 60;
    let day_secs = local.rem_euclid(86_400);
    format!("{:02}:{:02}", day_secs / 3600, (day_secs % 3600) / 60)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodayVariant {
    PrimeraVez,
    SinPlan,
    Vacio,
    Excedido,
    Normal,
}

pub fn today_variant(
    has_api_key: bool,
    has_plan: bool,
    meal_count: usize,
    remaining_kcal: f64,
) -> TodayVariant {
    if !has_api_key {
        TodayVariant::PrimeraVez
    } else if !has_plan {
        TodayVariant::SinPlan
    } else if remaining_kcal < 0.0 {
        TodayVariant::Excedido
    } else if meal_count == 0 {
        TodayVariant::Vacio
    } else {
        TodayVariant::Normal
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedgerRow {
    pub debit_kcal: f64,
    pub after_kcal: f64,
    pub last: bool,
}

pub fn ledger_rows(goal_kcal: f64, meal_kcals: &[f64]) -> Vec<LedgerRow> {
    let mut cumulative = 0.0;
    let last_index = meal_kcals.len().saturating_sub(1);
    meal_kcals
        .iter()
        .enumerate()
        .map(|(i, kcal)| {
            cumulative += kcal;
            LedgerRow {
                debit_kcal: *kcal,
                after_kcal: goal_kcal - cumulative,
                last: i == last_index,
            }
        })
        .collect()
}

pub fn qualifier(last: bool) -> &'static str {
    if last { "quedan" } else { "quedaban" }
}

pub fn next_meal_foot(remaining_kcal: f64) -> String {
    format!("La próxima comida saldrá de {}", fmt_number(remaining_kcal))
}

#[derive(Debug, Clone, PartialEq)]
pub struct DraftItem {
    pub name: String,
    pub base_grams: f64,
    pub base_nutrients: Nutrients,
    pub grams_text: String,
}

impl DraftItem {
    pub fn new(name: impl Into<String>, grams: f64, nutrients: Nutrients) -> Self {
        Self {
            name: name.into(),
            base_grams: grams,
            base_nutrients: nutrients,
            grams_text: fmt_plain(grams),
        }
    }

    pub fn set_grams_text(&mut self, text: String) {
        self.grams_text = text;
    }

    pub fn normalize_grams_text(&mut self) {
        self.grams_text = fmt_plain(self.grams());
    }

    pub fn grams(&self) -> f64 {
        parse_grams(&self.grams_text)
    }

    pub fn is_changed(&self) -> bool {
        (self.grams() - self.base_grams).abs() > 1e-9
    }

    pub fn nutrients(&self) -> Nutrients {
        let grams = self.grams();
        if self.base_grams > 0.0 {
            self.base_nutrients.scaled(grams / self.base_grams)
        } else {
            self.base_nutrients
        }
    }
}

pub fn parse_grams(text: &str) -> f64 {
    let cleaned = text.trim().replace(',', ".");
    cleaned
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .max(0.0)
}

pub const MODEL_ERROR: &str = "Escribe un modelo.";

pub fn validate_model(text: &str) -> Result<String, &'static str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Err(MODEL_ERROR)
    } else {
        Ok(trimmed.to_string())
    }
}

pub fn review_hint(any_changed: bool) -> &'static str {
    if any_changed {
        "Los valores en naranja son tus correcciones; se aplican al guardar."
    } else {
        "Estimación de Gemini. Puedes corregirla."
    }
}

pub fn items_caption(count: usize) -> String {
    if count == 1 {
        "1 alimento".into()
    } else {
        format!("{count} alimentos")
    }
}

pub fn macro_line(n: &Nutrients) -> String {
    format!(
        "P {} · C {} · G {} g",
        fmt_number(n.protein_g),
        fmt_number(n.carbs_g),
        fmt_number(n.fat_g)
    )
}

pub fn detail_macros(n: &Nutrients) -> String {
    format!(
        "Proteína {} g · Carbos {} g · Grasa {} g",
        fmt_number(n.protein_g),
        fmt_number(n.carbs_g),
        fmt_number(n.fat_g)
    )
}

pub fn foods_summary(names: &[String]) -> String {
    names.join(", ")
}

pub const TEXT_DESCRIPTION_LABEL: &str = "Describe lo que comiste";
pub const TEXT_DESCRIPTION_PLACEHOLDER: &str =
    "Batido de frutos rojos con yogur griego, sin azúcar, en un vaso de 250 ml";
pub const TEXT_DESCRIPTION_HELP: &str =
    "Incluye cantidades y marcas si las sabes; sôma estima el resto.";
pub const TEXT_SUBMIT_LABEL: &str = "Estimar comida";
pub const TEXT_QUOTE_LABEL: &str = "Tu descripción";
pub const NO_PHOTO_LABEL: &str = "Sin foto";
pub const NO_PHOTO_BODY: &str = "Comida registrada con texto.";
pub const CAPTURE_PHOTO_LABEL: &str = "Tomar foto";
pub const CAPTURE_GALLERY_LABEL: &str = "Elegir de la galería";
pub const CAPTURE_TEXT_LABEL: &str = "Escribir comida";

pub const TEXT_DESCRIPTION_ERROR: &str = "Escribe lo que comiste para estimar.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MealSource {
    Photo(String),
    Text(String),
}

impl MealSource {
    pub fn photo_data_url(&self) -> Option<&str> {
        match self {
            Self::Photo(url) => Some(url),
            Self::Text(_) => None,
        }
    }

    pub fn description(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Photo(_) => None,
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self, Self::Text(_))
    }
}

pub fn source_from_photo(data_url: String) -> Option<MealSource> {
    (!data_url.trim().is_empty()).then_some(MealSource::Photo(data_url))
}

pub fn source_from_text(description: &str) -> Result<MealSource, &'static str> {
    let trimmed = description.trim();
    if trimmed.is_empty() {
        Err(TEXT_DESCRIPTION_ERROR)
    } else {
        Ok(MealSource::Text(trimmed.to_string()))
    }
}

pub fn retry_source(source: &MealSource) -> MealSource {
    source.clone()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorCopy {
    pub icon: &'static str,
    pub title: &'static str,
    pub body: &'static str,
}

pub fn error_copy(kind: &str, is_text: bool) -> ErrorCopy {
    match (kind, is_text) {
        ("network", true) => ErrorCopy {
            icon: "#i-wifi",
            title: "Sin conexión",
            body: "No pude enviar tu descripción a Gemini. Revisa tu internet y vuelve a intentarlo; lo que escribiste sigue aquí.",
        },
        ("network", false) => ErrorCopy {
            icon: "#i-wifi",
            title: "Sin conexión",
            body: "No pude enviar la foto a Gemini. Revisa tu internet y vuelve a intentarlo; la foto sigue aquí.",
        },
        ("api", _) => ErrorCopy {
            icon: "#i-key",
            title: "Gemini rechazó la clave",
            body: "Tu clave no es válida o se venció. Crea una nueva en AI Studio y pégala en Ajustes.",
        },
        (_, true) => ErrorCopy {
            icon: "#i-alert",
            title: "No pude leer la respuesta",
            body: "Tu descripción sigue aquí; vuelve a intentarlo.",
        },
        (_, false) => ErrorCopy {
            icon: "#i-alert",
            title: "No pude leer la respuesta",
            body: "Gemini respondió, pero no se pudo entender qué alimentos hay en el plato. La foto sigue aquí; vuelve a intentarlo.",
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorScreen {
    SinRed,
    Api,
    Ilegible,
    PrimeraVez,
}

pub fn error_screen(kind: &str) -> ErrorScreen {
    match kind {
        "network" => ErrorScreen::SinRed,
        "api" => ErrorScreen::Api,
        "missingKey" => ErrorScreen::PrimeraVez,
        _ => ErrorScreen::Ilegible,
    }
}

pub fn error_code_line(kind: &str, message: &str) -> String {
    if kind == "badResponse" && message.trim().is_empty() {
        "Respuesta sin lista de alimentos".into()
    } else {
        message.to_string()
    }
}

pub const UPDATE_FALLBACK_BODY: &str = "Hay una actualización disponible.";
pub const UPDATE_DOWNLOADING_LABEL: &str = "Descargando…";
pub const UPDATE_ACTION_LABEL: &str = "Actualizar";
pub const UPDATE_DISMISS_LABEL: &str = "Ahora no";
pub const UPDATE_PERMISSION_MESSAGE: &str =
    "Permite instalar apps desconocidas para sôma y vuelve a tocar Actualizar.";
pub const UPDATE_OPENING_MESSAGE: &str = "Abriendo instalador…";
pub const UPDATE_FALLBACK_LABEL: &str = "Abrir en el navegador";
pub const UPDATE_UP_TO_DATE: &str = "Estás al día";

pub fn format_update_size(size_bytes: Option<u64>) -> Option<String> {
    let bytes = size_bytes?;
    if bytes >= 1_048_576 {
        let mb = (bytes as f64 / 1_048_576.0).round() as u64;
        Some(format!("{mb} MB"))
    } else {
        let kb = ((bytes as f64 / 1024.0).ceil() as u64).max(1);
        Some(format!("{kb} KB"))
    }
}

pub fn update_card_body(notes: Option<&str>, size_bytes: Option<u64>) -> String {
    let trimmed = notes.map(str::trim).unwrap_or_default();
    let base = if trimmed.is_empty() {
        UPDATE_FALLBACK_BODY.to_string()
    } else {
        let mut chars: String = trimmed.chars().take(280).collect();
        if trimmed.chars().count() > 280 {
            chars.push('…');
        }
        let last = chars.chars().last();
        if !matches!(last, Some('.') | Some('!') | Some('?') | Some('…')) {
            chars.push('.');
        }
        chars
    };
    match format_update_size(size_bytes) {
        Some(size) => format!("{base} {size}."),
        None => base,
    }
}

pub fn update_heading(latest_version: &str) -> String {
    format!("Nueva versión {}", latest_version.trim())
}

pub fn settings_update_status(available: bool, latest_version: &str) -> String {
    if available {
        format!("Nueva versión {} disponible", latest_version.trim())
    } else {
        UPDATE_UP_TO_DATE.to_string()
    }
}

pub fn version_label(current_version: &str) -> String {
    let trimmed = current_version.trim();
    if trimmed.is_empty() {
        "Versión".to_string()
    } else {
        format!("Versión {trimmed}")
    }
}

pub fn should_show_update_card(available: bool, dismissed: bool) -> bool {
    available && !dismissed
}

pub fn can_start_update(busy: bool) -> bool {
    !busy
}

pub fn update_action_label(busy: bool) -> &'static str {
    if busy { UPDATE_DOWNLOADING_LABEL } else { UPDATE_ACTION_LABEL }
}

pub fn install_outcome_view(needs_permission: bool) -> (bool, &'static str) {
    if needs_permission {
        (false, UPDATE_PERMISSION_MESSAGE)
    } else {
        (false, UPDATE_OPENING_MESSAGE)
    }
}

pub fn update_error_view(message: &str) -> (bool, String) {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        (
            true,
            "No pude actualizar la aplicación. Inténtalo de nuevo.".to_string(),
        )
    } else {
        (true, trimmed.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutinePrefs {
    pub days_per_week: u8,
    pub level: String,
    pub session_minutes: u16,
    pub equipment: String,
    pub limitations: Option<String>,
}

impl Default for RoutinePrefs {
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

pub const ROUTINE_TITLE: &str = "Rutina";
pub const ROUTINE_CREATE_LABEL: &str = "Crear rutina";
pub const ROUTINE_UPDATE_LABEL: &str = "Actualizar rutina";
pub const ROUTINE_CREATING_LABEL: &str = "Creando rutina…";
pub const ROUTINE_RETRY_LABEL: &str = "Reintentar";
pub const ROUTINE_MISSING_KEY_TITLE: &str = "Falta tu clave de Gemini";
pub const ROUTINE_MISSING_KEY_BODY: &str =
    "sôma usa tu propia clave para crear tu rutina. Pégala en Ajustes; solo se guarda en este teléfono.";
pub const ROUTINE_MISSING_PLAN_TITLE: &str = "Completa tu plan y tu última medición";
pub const ROUTINE_MISSING_PLAN_BODY: &str =
    "Para adaptar tu rutina a tu progreso y objetivo, primero crea tu plan y guarda una medición.";
pub const ROUTINE_CORRUPT_TITLE: &str = "No pude leer tu rutina guardada";
pub const ROUTINE_EMPTY_LABEL: &str = "Tu rutina";
pub const ROUTINE_EMPTY_BODY: &str =
    "Tu rutina se adapta a tu plan, tu última medición y tu progreso. Ajusta las preferencias y crea una rutina para tu objetivo.";
pub const ROUTINE_FAILED_TITLE: &str = "No pude crear la rutina";
pub const ROUTINE_GO_TO_SETTINGS_LABEL: &str = "Ir a Ajustes";
pub const ROUTINE_GO_TO_PLAN_LABEL: &str = "Ir a Mi plan";

pub fn equipment_label(value: &str) -> &'static str {
    match value {
        "full_gym" => "Gimnasio completo",
        "dumbbells" => "Mancuernas y banco",
        "home" => "Casa",
        "bodyweight" => "Peso corporal",
        _ => "—",
    }
}

pub fn level_label(value: &str) -> &'static str {
    match value {
        "beginner" => "Principiante",
        "intermediate" => "Intermedio",
        "advanced" => "Avanzado",
        _ => "—",
    }
}

pub fn routine_goal_label(goal: &str) -> &'static str {
    match goal {
        "lose" => "Perder grasa",
        "maintain" => "Mantener",
        "gain" => "Ganar músculo",
        _ => "Tu plan",
    }
}

pub fn routine_goal_phrase(goal: &str) -> String {
    match goal {
        "lose" | "maintain" | "gain" => {
            format!("Para {}", routine_goal_label(goal).to_lowercase())
        }
        _ => "Tu plan".into(),
    }
}

pub fn routine_context_line(
    goal: Option<&str>,
    latest_weight_kg: Option<f64>,
    weekly_average_kg: Option<f64>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(goal) = goal {
        parts.push(routine_goal_phrase(goal));
    }
    if let Some(weight) = latest_weight_kg
        && weight.is_finite()
        && weight > 0.0
    {
        parts.push(format!("{} kg", fmt_decimal(weight, 1)));
    }
    if let Some(average) = weekly_average_kg
        && average.is_finite()
    {
        parts.push(format!("{} kg/semana", signed_decimal(average, 2)));
    }
    if parts.is_empty() {
        "Tu plan actual".into()
    } else {
        parts.join(" · ")
    }
}

pub fn routine_meta_line(
    session_minutes: u16,
    equipment: &str,
    generated_at: &str,
) -> String {
    format!(
        "{session_minutes} min por sesión · {} · Actualizada el {}",
        equipment_label(equipment),
        short_date(generated_at)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineStats {
    pub goal: String,
    pub weight: String,
    pub pace: String,
}

pub fn routine_stats(
    goal: Option<&str>,
    latest_weight_kg: Option<f64>,
    weekly_average_kg: Option<f64>,
) -> RoutineStats {
    let goal = match goal {
        Some(value @ ("lose" | "maintain" | "gain")) => routine_goal_label(value).to_string(),
        _ => "—".into(),
    };
    let weight = latest_weight_kg
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|kg| format!("{} kg", fmt_decimal(kg, 1)))
        .unwrap_or_else(|| "—".into());
    let pace = weekly_average_kg
        .filter(|v| v.is_finite())
        .map(|kg| format!("{} kg/sem", signed_decimal(kg, 2)))
        .unwrap_or_else(|| "—".into());
    RoutineStats { goal, weight, pace }
}

/// Mirrors calorias_core::routine_log::normalize_exercise_name for valid names.
pub fn normalize_exercise_name_ui(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .flat_map(char::to_lowercase)
        .collect()
}

/// Number of set checkboxes: first number in the dose line, capped at 10.
pub fn exercise_set_count(dose: &str) -> usize {
    let mut value: u32 = 0;
    let mut started = false;
    for ch in dose.chars() {
        if let Some(digit) = ch.to_digit(10) {
            started = true;
            value = value.saturating_mul(10).saturating_add(digit);
            if value > 10 {
                return 10;
            }
        } else if started {
            break;
        }
    }
    if started { value as usize } else { 0 }
}

pub fn set_mask_for_count(mask: u16, count: usize) -> u16 {
    let count = count.min(10);
    let allowed = if count == 0 { 0 } else { (1u16 << count) - 1 };
    mask & allowed
}

pub fn set_chip_done(mask: u16, index: usize) -> bool {
    index < 10 && (mask & (1u16 << index)) != 0
}

pub fn toggle_set_mask(mask: u16, index: usize, count: usize) -> u16 {
    let sanitized = set_mask_for_count(mask, count);
    if index >= count.min(10) {
        return sanitized;
    }
    sanitized ^ (1u16 << index)
}

pub const KG_ERROR: &str = "Escribe un peso entre 0 y 1000 kg.";

/// Parses the kg field: empty means no load, comma or dot decimal, range 0-1000.
pub fn parse_kg_input(text: &str) -> Result<Option<f64>, &'static str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let mut digits = false;
    let mut separator = false;
    for ch in trimmed.chars() {
        match ch {
            '0'..='9' => digits = true,
            ',' | '.' => {
                if separator {
                    return Err(KG_ERROR);
                }
                separator = true;
            }
            _ => return Err(KG_ERROR),
        }
    }
    let first = trimmed.chars().next().unwrap_or(' ');
    let last = trimmed.chars().last().unwrap_or(' ');
    if !digits || matches!(first, ',' | '.') || matches!(last, ',' | '.') {
        return Err(KG_ERROR);
    }
    let value: f64 = trimmed
        .replace(',', ".")
        .parse()
        .map_err(|_| KG_ERROR)?;
    if !value.is_finite() || !(0.0..=1000.0).contains(&value) {
        return Err(KG_ERROR);
    }
    Ok(Some(value))
}

pub fn exercise_last_line(last_kg: Option<f64>) -> String {
    match last_kg.filter(|v| v.is_finite() && (0.0..=1000.0).contains(v)) {
        Some(kg) => format!("Última vez: {} kg", fmt_decimal(kg, 2)),
        None => "Primera vez".into(),
    }
}

pub fn last_load_kg_for(
    entries: &[(u8, &str, Option<f64>)],
    day_index: u8,
    exercise_name: &str,
) -> Option<f64> {
    let normalized = normalize_exercise_name_ui(exercise_name);
    entries
        .iter()
        .find(|(day, name, _)| *day == day_index && *name == normalized.as_str())
        .and_then(|(_, _, kg)| *kg)
}

pub fn routine_log_error_message(message: &str) -> String {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        "No pude guardar el ejercicio. Inténtalo de nuevo.".into()
    } else {
        format!("No pude guardar el ejercicio: {trimmed}")
    }
}

pub fn exercise_dose_line(sets: u8, reps: &str) -> String {
    let reps = reps.trim();
    if reps.is_empty() {
        format!("{sets} × —")
    } else {
        format!("{sets} × {reps}")
    }
}

pub fn exercise_rest_line(rest_seconds: Option<u16>) -> String {
    match rest_seconds {
        Some(seconds) => format!("{seconds} s descanso"),
        None => "—".into(),
    }
}

pub fn warmup_line(warmup: Option<&str>) -> Option<String> {
    let text = warmup?.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    if lower.starts_with("calentamiento") {
        Some(text.to_string())
    } else {
        Some(format!("Calentamiento: {text}"))
    }
}

pub const ROUTINE_DRAFT_TITLE: &str = "Nueva rutina";
pub const ROUTINE_DRAFT_LABEL: &str = "Borrador · aún no reemplaza la actual";
pub const ROUTINE_KEEP_CURRENT_LABEL: &str = "Conservar actual";
pub const ROUTINE_USE_THIS_LABEL: &str = "Usar esta";
pub const ROUTINE_TODAY_LABEL: &str = "Te toca hoy";
pub const ROUTINE_PENDING_COPY: &str =
    "Cambios sin aplicar · se usan al actualizar la rutina";

const ROUTINE_SLOTS_2: [u8; 2] = [0, 3];
const ROUTINE_SLOTS_3: [u8; 3] = [0, 2, 4];
const ROUTINE_SLOTS_4: [u8; 4] = [0, 1, 3, 5];
const ROUTINE_SLOTS_5: [u8; 5] = [0, 1, 2, 4, 5];
const ROUTINE_SLOTS_6: [u8; 6] = [0, 1, 2, 3, 4, 5];

const ROUTINE_NAMES_2: [&str; 2] = ["Lun", "Jue"];
const ROUTINE_NAMES_3: [&str; 3] = ["Lun", "Mié", "Vie"];
const ROUTINE_NAMES_4: [&str; 4] = ["Lun", "Mar", "Jue", "Sáb"];
const ROUTINE_NAMES_5: [&str; 5] = ["Lun", "Mar", "Mié", "Vie", "Sáb"];
const ROUTINE_NAMES_6: [&str; 6] = ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb"];

fn routine_slots(days_per_week: u8) -> &'static [u8] {
    match days_per_week {
        2 => &ROUTINE_SLOTS_2,
        3 => &ROUTINE_SLOTS_3,
        4 => &ROUTINE_SLOTS_4,
        5 => &ROUTINE_SLOTS_5,
        6 => &ROUTINE_SLOTS_6,
        _ => &[],
    }
}

/// Suggested training weekdays for a weekly frequency (`2..=6`), Monday first.
pub fn routine_day_names(days_per_week: u8) -> &'static [&'static str] {
    match days_per_week {
        2 => &ROUTINE_NAMES_2,
        3 => &ROUTINE_NAMES_3,
        4 => &ROUTINE_NAMES_4,
        5 => &ROUTINE_NAMES_5,
        6 => &ROUTINE_NAMES_6,
        _ => &[],
    }
}

fn parse_valid_ymd(date: &str) -> Option<(i32, u32, u32)> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = |slice: &[u8]| -> Option<u32> {
        slice.iter().try_fold(0u32, |acc, &byte| {
            byte.is_ascii_digit()
                .then(|| acc * 10 + u32::from(byte - b'0'))
        })
    };
    let year = i32::try_from(digits(&bytes[0..4])?).ok()?;
    let month = digits(&bytes[5..7])?;
    let day = digits(&bytes[8..10])?;
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    (day <= max_day).then_some((year, month, day))
}

/// Weekday of a local `YYYY-MM-DD` date with Monday as `0` and Sunday as `6`.
pub fn weekday_monday_zero(date: &str) -> Option<u8> {
    let (year, month, day) = parse_valid_ymd(date)?;
    Some(((days_from_civil(year, month, day) + 3).rem_euclid(7)) as u8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutineTodayTab {
    pub index: usize,
    pub is_today: bool,
}

/// Tab opened by default: today's training day, or the next one when today is rest.
pub fn routine_today_tab(days_per_week: u8, today: &str) -> RoutineTodayTab {
    let slots = routine_slots(days_per_week);
    if slots.is_empty() {
        return RoutineTodayTab {
            index: 0,
            is_today: false,
        };
    }
    let Some(weekday) = weekday_monday_zero(today) else {
        return RoutineTodayTab {
            index: 0,
            is_today: false,
        };
    };
    if let Some(index) = slots.iter().position(|&slot| slot == weekday) {
        return RoutineTodayTab {
            index,
            is_today: true,
        };
    }
    let mut index = 0usize;
    let mut best_delta = 8u8;
    for (position, &slot) in slots.iter().enumerate() {
        let delta = (slot + 7 - weekday) % 7;
        if delta > 0 && delta < best_delta {
            best_delta = delta;
            index = position;
        }
    }
    RoutineTodayTab {
        index,
        is_today: false,
    }
}

pub fn routine_day_is_today(days_per_week: u8, today: &str, index: usize) -> bool {
    let tab = routine_today_tab(days_per_week, today);
    tab.is_today && tab.index == index
}

pub fn routine_day_sublabel(days_per_week: u8, today: &str, index: usize) -> &'static str {
    if routine_day_is_today(days_per_week, today, index) {
        return ROUTINE_TODAY_LABEL;
    }
    routine_day_names(days_per_week)
        .get(index)
        .copied()
        .unwrap_or("")
}

fn normalize_prefs_for_compare(prefs: &RoutinePrefs) -> RoutinePrefs {
    RoutinePrefs {
        days_per_week: prefs.days_per_week,
        level: prefs.level.trim().to_owned(),
        session_minutes: prefs.session_minutes,
        equipment: prefs.equipment.trim().to_owned(),
        limitations: prefs
            .limitations
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
    }
}

/// True when form preferences differ from the ones that generated the saved routine.
pub fn routine_prefs_changed(generated: &RoutinePrefs, current: &RoutinePrefs) -> bool {
    normalize_prefs_for_compare(generated) != normalize_prefs_for_compare(current)
}

pub fn routine_days_minutes_line(days_per_week: u8, session_minutes: u16) -> String {
    let days = if days_per_week == 1 {
        "1 día".to_string()
    } else {
        format!("{days_per_week} días")
    };
    format!("{days} · {session_minutes} min")
}

pub fn routine_draft_meta_line(
    days_per_week: u8,
    session_minutes: u16,
    equipment: &str,
) -> String {
    let days = if days_per_week == 1 {
        "1 día/semana".to_string()
    } else {
        format!("{days_per_week} días/semana")
    };
    format!(
        "{days} · {session_minutes} min · {}",
        equipment_label(equipment)
    )
}

pub fn routine_dock_label(has_record: bool, busy: bool) -> &'static str {
    if busy {
        ROUTINE_CREATING_LABEL
    } else if has_record {
        ROUTINE_UPDATE_LABEL
    } else {
        ROUTINE_CREATE_LABEL
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutineGuard {
    Ready,
    MissingKey,
    MissingPlan,
}

pub fn routine_guard(has_api_key: bool, can_generate: bool) -> RoutineGuard {
    if !has_api_key {
        RoutineGuard::MissingKey
    } else if !can_generate {
        RoutineGuard::MissingPlan
    } else {
        RoutineGuard::Ready
    }
}

pub fn validate_routine_prefs(prefs: &RoutinePrefs) -> Result<RoutinePrefs, String> {
    let trimmed_limitations = prefs
        .limitations
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let normalized = RoutinePrefs {
        days_per_week: prefs.days_per_week,
        level: prefs.level.trim().to_string(),
        session_minutes: prefs.session_minutes,
        equipment: prefs.equipment.trim().to_string(),
        limitations: trimmed_limitations,
    };
    if !(2..=6).contains(&normalized.days_per_week) {
        return Err("Los días por semana deben estar entre 2 y 6".into());
    }
    if !matches!(
        normalized.level.as_str(),
        "beginner" | "intermediate" | "advanced"
    ) {
        return Err("El nivel debe ser beginner, intermediate o advanced".into());
    }
    if !(30..=120).contains(&normalized.session_minutes) {
        return Err("La duración por sesión debe estar entre 30 y 120 minutos".into());
    }
    if !matches!(
        normalized.equipment.as_str(),
        "full_gym" | "dumbbells" | "home" | "bodyweight"
    ) {
        return Err("El equipo debe ser full_gym, dumbbells, home o bodyweight".into());
    }
    if let Some(limitations) = &normalized.limitations {
        if limitations
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err("El texto de limitaciones contiene caracteres no permitidos".into());
        }
        if limitations.chars().count() > 500 {
            return Err("El texto de limitaciones no puede superar 500 caracteres".into());
        }
    }
    Ok(normalized)
}

pub fn routine_error_message(kind: &str, message: &str) -> String {
    let message = message.trim();
    match kind {
        "missingKey" => {
            "Falta tu clave de Gemini. Pégala en Ajustes para crear tu rutina.".into()
        }
        "missingPlan" => {
            "Completa tu plan y tu última medición para crear tu rutina.".into()
        }
        "network" => {
            if message.is_empty() {
                "Sin conexión. Revisa tu internet y vuelve a intentarlo.".into()
            } else {
                format!("Sin conexión: {message}. Revisa tu internet y vuelve a intentarlo.")
            }
        }
        "api" => {
            if message.is_empty() {
                "Gemini rechazó la clave. Revísala en Ajustes.".into()
            } else {
                format!("Gemini rechazó la clave: {message}")
            }
        }
        "badResponse" => {
            if message.is_empty() {
                "No pude leer la rutina que respondió Gemini. Vuelve a intentarlo.".into()
            } else {
                format!("No pude leer la rutina que respondió Gemini: {message}")
            }
        }
        "validation" => {
            if message.is_empty() {
                "Revisa las preferencias de la rutina.".into()
            } else {
                message.to_string()
            }
        }
        "store" => {
            if message.is_empty() {
                "No pude guardar la rutina en este teléfono.".into()
            } else {
                message.to_string()
            }
        }
        _ => {
            if message.is_empty() {
                "No pude crear la rutina. Vuelve a intentarlo.".into()
            } else {
                message.to_string()
            }
        }
    }
}


// ---------- barcode flow ----------

pub const BARCODE_PHOTO_SIDE: u32 = 2048;
pub const BARCODE_JPEG_QUALITY: f64 = 0.85;
pub const BARCODE_AMOUNT_MAX_G: f64 = 5000.0;
pub const BARCODE_DEFAULT_GRAMS: f64 = 100.0;
pub const MANUAL_NAME_MAX_CHARS: usize = 200;
pub const MANUAL_KCAL_MAX: f64 = 950.0;
pub const MANUAL_MACRO_MAX: f64 = 100.0;
pub const MANUAL_SERVING_MAX: f64 = 2000.0;
pub const PACKAGE_MAX_G: f64 = 100_000.0;

pub const CAPTURE_BARCODE_LABEL: &str = "Escanear código de barras";
pub const BARCODE_SCAN_TITLE: &str = "Escanear código";
pub const BARCODE_SCAN_HINT: &str = "Apunta al código y toma la foto";
pub const BARCODE_PHOTO_LABEL: &str = "Foto del código";
pub const BARCODE_NUMBER_LABEL: &str = "Número";
pub const BARCODE_NUMBER_TITLE: &str = "Número del código";
pub const BARCODE_SEARCH_LABEL: &str = "Buscar producto";
pub const BARCODE_SEARCHING_TITLE: &str = "Buscando producto";
pub const BARCODE_SEARCHING_BODY: &str = "Solo se envía el número del código, nada más.";
pub const BARCODE_RETRY_LABEL: &str = "Reintentar";
pub const BARCODE_DECODE_NO_BARCODE: &str =
    "No pude leer el código. Acércate, evita reflejos y que se vea completo.";
pub const BARCODE_AMOUNT_ERROR: &str = "Escribe una cantidad mayor que 0 y hasta 5000 g.";
pub const PRODUCT_WITHOUT_NUTRITION_TITLE: &str = "Este producto no trae calorías";
pub const PRODUCT_WITHOUT_NUTRITION_BODY: &str =
    "Existe en la base, pero nadie ha cargado su tabla nutricional. Puedes leerla de la etiqueta o escribirla tú.";
pub const PRODUCT_NOT_FOUND_TITLE: &str = "No encontré este código";
pub const PRODUCT_NOT_FOUND_BODY: &str =
    "No está en Open Food Facts. Puedes leer la etiqueta del producto o escribir los datos tú.";
pub const PRODUCT_REVIEW_LABEL: &str = "Revisar y guardar";
pub const PRODUCT_CORRECT_LABEL: &str = "Corregir datos";
pub const PRODUCT_LABEL_READ_LABEL: &str = "Leer etiqueta";
pub const PRODUCT_WRITE_LABEL: &str = "Escribir";
pub const PRODUCT_SAVED_BY_YOU: &str = "Guardado por ti";
pub const PRODUCT_OFF_FOOTER: &str =
    "Datos de Open Food Facts, una base abierta hecha por usuarios. Puede tener errores.";
pub const PRODUCT_STALE_SUFFIX: &str = "Sin conexión: datos guardados antes.";
pub const LABEL_SCREEN_TITLE: &str = "Leyendo etiqueta";
pub const LABEL_SCREEN_BODY: &str = "Apunta a la tabla «Información nutricional» y que se vea completa.";
pub const LABEL_PARTIAL_MESSAGE: &str = "No pude leer toda la tabla, completa lo que falte";
pub const MANUAL_TITLE: &str = "Datos del producto";
pub const MANUAL_SAVE_LABEL: &str = "Guardar y usar";
pub const MANUAL_DELETE_LABEL: &str = "Borrar producto guardado";
pub const MANUAL_DELETE_CONFIRM_LABEL: &str = "Toca otra vez para borrar";

pub const BARCODE_CHARS_ERROR: &str =
    "El código de barras solo puede contener dígitos, espacios o guiones.";
pub const BARCODE_LENGTH_ERROR: &str = "El código de barras debe tener 8, 12, 13 o 14 dígitos.";
pub const BARCODE_CHECK_ERROR: &str = "El dígito verificador del código de barras no es válido.";
pub const MANUAL_NAME_EMPTY: &str = "Escribe el nombre del producto.";
pub const MANUAL_NAME_LONG: &str =
    "El nombre del producto no puede superar los 200 caracteres.";
pub const MANUAL_NAME_CONTROL: &str = "El nombre del producto contiene caracteres no válidos.";
pub const MANUAL_KCAL_REQUIRED: &str = "Las calorías por 100 g son obligatorias.";
pub const MANUAL_KCAL_RANGE: &str = "Las calorías por 100 g deben estar entre 0 y 950.";
pub const MANUAL_SERVING_RANGE: &str = "La porción debe ser mayor que 0 y hasta 2000 g.";
pub const MANUAL_MACRO_RANGE: &str = "Los macronutrientes por 100 g deben estar entre 0 y 100 g.";

/// Validates and normalizes a barcode with the same rules as `calorias_core::barcode::Barcode`.
pub fn validate_barcode_input(input: &str) -> Result<String, &'static str> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    if cleaned.is_empty() || !cleaned.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BARCODE_CHARS_ERROR);
    }
    let digits = cleaned.as_bytes();
    let length = digits.len();
    if !matches!(length, 8 | 12 | 13 | 14) {
        return Err(BARCODE_LENGTH_ERROR);
    }
    let (data, check) = digits.split_at(length - 1);
    let sum: u32 = data
        .iter()
        .rev()
        .enumerate()
        .map(|(index, byte)| {
            let digit = u32::from(byte - b'0');
            let weight = if index % 2 == 0 { 3 } else { 1 };
            digit * weight
        })
        .sum();
    let expected = (10 - (sum % 10)) % 10;
    if u32::from(check[0] - b'0') != expected {
        return Err(BARCODE_CHECK_ERROR);
    }
    if length == 12 {
        Ok(format!("0{cleaned}"))
    } else {
        Ok(cleaned)
    }
}

fn parse_plain_decimal(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let mut seen_sep = false;
    let mut digits = 0usize;
    let mut normalized = String::with_capacity(t.len());
    let len = t.len();
    for (i, ch) in t.char_indices() {
        match ch {
            '0'..='9' => {
                digits += 1;
                normalized.push(ch);
            }
            ',' | '.' => {
                if seen_sep || digits == 0 || i + 1 == len {
                    return None;
                }
                seen_sep = true;
                normalized.push('.');
            }
            '-' if i == 0 => normalized.push('-'),
            '+' if i == 0 => {}
            _ => return None,
        }
    }
    if digits == 0 {
        return None;
    }
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn parse_bc_amount(text: &str) -> Result<f64, &'static str> {
    let value = parse_plain_decimal(text).ok_or(BARCODE_AMOUNT_ERROR)?;
    if value > 0.0 && value <= BARCODE_AMOUNT_MAX_G {
        Ok(value)
    } else {
        Err(BARCODE_AMOUNT_ERROR)
    }
}

pub fn parse_manual_kcal_text(text: &str) -> Result<f64, &'static str> {
    if text.trim().is_empty() {
        return Err(MANUAL_KCAL_REQUIRED);
    }
    let value = parse_plain_decimal(text).ok_or(NUMBER_ERROR)?;
    if (0.0..=MANUAL_KCAL_MAX).contains(&value) {
        Ok(value)
    } else {
        Err(MANUAL_KCAL_RANGE)
    }
}

pub fn parse_manual_serving_text(text: &str) -> Result<Option<f64>, &'static str> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let value = parse_plain_decimal(text).ok_or(NUMBER_ERROR)?;
    if value > 0.0 && value <= MANUAL_SERVING_MAX {
        Ok(Some(value))
    } else {
        Err(MANUAL_SERVING_RANGE)
    }
}

pub fn parse_manual_macro_text(text: &str) -> Result<Option<f64>, &'static str> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let value = parse_plain_decimal(text).ok_or(NUMBER_ERROR)?;
    if (0.0..=MANUAL_MACRO_MAX).contains(&value) {
        Ok(Some(value))
    } else {
        Err(MANUAL_MACRO_RANGE)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuantityChoice {
    Serving,
    Other,
    Package,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuantityOption {
    pub choice: QuantityChoice,
    pub label: String,
    pub grams: f64,
}

fn valid_serving(value: f64) -> bool {
    value.is_finite() && value > 0.0 && value <= MANUAL_SERVING_MAX
}

fn valid_package(value: f64) -> bool {
    value.is_finite() && value > 0.0 && value <= PACKAGE_MAX_G
}

pub fn quantity_options(serving_g: Option<f64>, package_g: Option<f64>) -> Vec<QuantityOption> {
    let mut options = Vec::new();
    if let Some(serving) = serving_g.filter(|v| valid_serving(*v)) {
        options.push(QuantityOption {
            choice: QuantityChoice::Serving,
            label: format!("1 porción · {} g", fmt_decimal(serving, 2)),
            grams: serving,
        });
    }
    options.push(QuantityOption {
        choice: QuantityChoice::Other,
        label: "Otro".into(),
        grams: BARCODE_DEFAULT_GRAMS,
    });
    if let Some(package) = package_g.filter(|v| valid_package(*v)) {
        options.push(QuantityOption {
            choice: QuantityChoice::Package,
            label: format!("Todo · {} g", fmt_decimal(package, 2)),
            grams: package,
        });
    }
    options
}

pub fn default_quantity(serving_g: Option<f64>, _package_g: Option<f64>) -> (QuantityChoice, f64) {
    match serving_g.filter(|v| valid_serving(*v)) {
        Some(serving) => (QuantityChoice::Serving, serving),
        None => (QuantityChoice::Other, BARCODE_DEFAULT_GRAMS),
    }
}

pub fn product_grams_note(package_g: Option<f64>) -> Option<String> {
    let package = package_g.filter(|v| valid_package(*v))?;
    Some(format!("de {} g del envase", fmt_decimal(package, 2)))
}

pub fn product_food_name(name: &str, brand: Option<&str>) -> String {
    let clean = |raw: &str| {
        raw.chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .chars()
            .take(MANUAL_NAME_MAX_CHARS)
            .collect::<String>()
            .trim()
            .to_string()
    };
    let name = clean(name);
    let brand = brand.map(clean).unwrap_or_default();
    match (name.is_empty(), brand.is_empty()) {
        (true, true) => String::new(),
        (true, false) => brand,
        (false, true) => name,
        (false, false) => format!("{name} ({brand})"),
    }
}

pub fn scaled_product_nutrients(per_100g: Nutrients, grams: f64) -> Nutrients {
    per_100g.scaled(grams.max(0.0) / 100.0)
}

pub fn product_per100_kcal(nutes: &Nutrients) -> String {
    fmt_decimal(nutes.kcal, 1)
}

pub fn product_per100_macros(nutes: &Nutrients) -> String {
    format!(
        "P {} · C {} · G {} g",
        fmt_decimal(nutes.protein_g, 1),
        fmt_decimal(nutes.carbs_g, 1),
        fmt_decimal(nutes.fat_g, 1)
    )
}

pub fn product_after_kcal(remaining_kcal: f64, debit_kcal: f64) -> f64 {
    remaining_kcal - debit_kcal
}

pub fn product_origin_line(source: &str, stale: bool) -> String {
    let mut line = if source == "custom" {
        PRODUCT_SAVED_BY_YOU.to_string()
    } else {
        PRODUCT_OFF_FOOTER.to_string()
    };
    if stale {
        line.push(' ');
        line.push_str(PRODUCT_STALE_SUFFIX);
    }
    line
}

pub fn decode_error_message(kind: &str, _detail: &str) -> String {
    match kind {
        "noBarcode" => BARCODE_DECODE_NO_BARCODE.into(),
        "invalidImage" => "No pude leer la foto del código. Toma otra.".into(),
        "tooLarge" => "La foto del código es demasiado grande. Toma otra.".into(),
        "invalidBarcode" => {
            "El código que se ve en la foto no es válido. Toma otra o escríbelo a mano.".into()
        }
        _ => "No pude leer el código de la foto. Inténtalo de nuevo.".into(),
    }
}

pub fn lookup_error_message(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "No pude consultar el producto. Revisa tu conexión e inténtalo de nuevo.".into()
    } else {
        trimmed.to_string()
    }
}

pub fn barcode_save_error_message(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "No pude guardar el producto. Inténtalo de nuevo.".into()
    } else {
        trimmed.to_string()
    }
}

pub fn barcode_delete_error_message(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "No pude borrar el producto. Inténtalo de nuevo.".into()
    } else {
        trimmed.to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelErrorCopy {
    pub icon: &'static str,
    pub title: &'static str,
    pub body: &'static str,
    pub show_settings: bool,
}

pub fn label_error_copy(kind: &str) -> LabelErrorCopy {
    match kind {
        "missingKey" => LabelErrorCopy {
            icon: "#i-key",
            title: "Falta tu clave de Gemini",
            body: "sôma usa tu propia clave para leer la etiqueta. Pégala en Ajustes; solo se guarda en este teléfono.",
            show_settings: true,
        },
        "network" => LabelErrorCopy {
            icon: "#i-wifi",
            title: "Sin conexión",
            body: "No pude enviar la foto de la etiqueta a Gemini. Revisa tu internet y vuelve a intentarlo; la foto sigue aquí.",
            show_settings: false,
        },
        "api" => LabelErrorCopy {
            icon: "#i-key",
            title: "Gemini rechazó la clave",
            body: "Tu clave no es válida o se venció. Crea una nueva en AI Studio y pégala en Ajustes.",
            show_settings: true,
        },
        _ => LabelErrorCopy {
            icon: "#i-alert",
            title: "No pude leer la etiqueta",
            body: "Gemini respondió, pero no pude entender la tabla nutricional. La foto sigue aquí; vuelve a intentarlo.",
            show_settings: false,
        },
    }
}

pub fn label_is_incomplete(per_100g_present: bool) -> bool {
    !per_100g_present
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ManualField {
    Name,
    Kcal,
    Serving,
    Protein,
    Carbs,
    Fat,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManualFormValues {
    pub name: String,
    pub kcal: String,
    pub serving: String,
    pub protein: String,
    pub carbs: String,
    pub fat: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ManualProduct {
    pub name: String,
    pub kcal: f64,
    pub serving_g: Option<f64>,
    pub protein_g: Option<f64>,
    pub carbs_g: Option<f64>,
    pub fat_g: Option<f64>,
}

pub fn validate_manual_product(
    values: &ManualFormValues,
) -> Result<ManualProduct, Vec<(ManualField, String)>> {
    let mut errors: Vec<(ManualField, String)> = Vec::new();
    let mut name_out = String::new();
    if values.name.chars().any(char::is_control) {
        errors.push((ManualField::Name, MANUAL_NAME_CONTROL.into()));
    } else {
        let trimmed = values.name.trim();
        if trimmed.is_empty() {
            errors.push((ManualField::Name, MANUAL_NAME_EMPTY.into()));
        } else if trimmed.chars().count() > MANUAL_NAME_MAX_CHARS {
            errors.push((ManualField::Name, MANUAL_NAME_LONG.into()));
        } else {
            name_out = trimmed.to_string();
        }
    }
    let kcal = match parse_manual_kcal_text(&values.kcal) {
        Ok(v) => v,
        Err(msg) => {
            errors.push((ManualField::Kcal, msg.into()));
            0.0
        }
    };
    let serving_g = match parse_manual_serving_text(&values.serving) {
        Ok(v) => v,
        Err(msg) => {
            errors.push((ManualField::Serving, msg.into()));
            None
        }
    };
    let mut macro_field = |field: ManualField, text: &str| match parse_manual_macro_text(text) {
        Ok(v) => v,
        Err(msg) => {
            errors.push((field, msg.into()));
            None
        }
    };
    let protein_g = macro_field(ManualField::Protein, &values.protein);
    let carbs_g = macro_field(ManualField::Carbs, &values.carbs);
    let fat_g = macro_field(ManualField::Fat, &values.fat);
    if errors.is_empty() {
        Ok(ManualProduct {
            name: name_out,
            kcal,
            serving_g,
            protein_g,
            carbs_g,
            fat_g,
        })
    } else {
        Err(errors)
    }
}

pub fn manual_field_error(errors: &[(ManualField, String)], field: ManualField) -> Option<String> {
    errors
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, msg)| msg.clone())
}

pub fn can_start_barcode_action(busy: bool) -> bool {
    !busy
}

// ---------- live barcode scanner (S11) ----------

pub const SCANNER_TIMEOUT_MS: u64 = 8_000;
pub const SCANNER_POLL_MS: u32 = 250;
pub const SCANNER_FRAME_MIN_INTERVAL_MS: u64 = 500;
pub const SCANNER_FRAME_SIDE: u32 = 1024;
pub const SCANNER_FRAME_JPEG_QUALITY: f64 = 0.8;
pub const SCANNER_BARCODE_FORMATS: [&str; 4] = ["ean_13", "ean_8", "upc_a", "upc_e"];

pub const SCAN_HINT_LIVE: &str = "Apunta al código de barras del producto";
pub const SCAN_HINT_STATIC: &str = BARCODE_SCAN_HINT;
pub const SCAN_HINT_REQUESTING: &str = "Abriendo la cámara…";
pub const SCAN_TORCH_LABEL: &str = "Linterna";
pub const SCAN_FAILED_UNKNOWN: &str =
    "No pude abrir la cámara en vivo. Usa la foto del código.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScannerFailReason {
    Denied,
    NoCamera,
    Timeout,
    Unsupported,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScannerState {
    Idle,
    Requesting,
    Live,
    Detected,
    Failed(ScannerFailReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScannerEvent {
    Start,
    StreamReady,
    StreamFailed(ScannerFailReason),
    Detected,
    Stop,
}

/// Pure scanner state machine. `None` means the event is ignored in that state.
pub fn scanner_step(state: ScannerState, event: ScannerEvent) -> Option<ScannerState> {
    use ScannerEvent as Ev;
    use ScannerState as St;
    match (state, event) {
        (St::Idle, Ev::Start) | (St::Failed(_), Ev::Start) | (St::Detected, Ev::Start) => {
            Some(St::Requesting)
        }
        (St::Requesting, Ev::StreamReady) => Some(St::Live),
        (St::Requesting, Ev::StreamFailed(r)) | (St::Live, Ev::StreamFailed(r)) => {
            Some(St::Failed(r))
        }
        (St::Live, Ev::Detected) => Some(St::Detected),
        (St::Idle, Ev::Stop) => None,
        (_, Ev::Stop) => Some(St::Idle),
        _ => None,
    }
}

pub fn scan_hint(state: ScannerState) -> &'static str {
    match state {
        ScannerState::Live => SCAN_HINT_LIVE,
        ScannerState::Requesting => SCAN_HINT_REQUESTING,
        ScannerState::Idle | ScannerState::Detected | ScannerState::Failed(_) => SCAN_HINT_STATIC,
    }
}

pub fn scanner_failure_message(reason: ScannerFailReason) -> &'static str {
    match reason {
        ScannerFailReason::Denied => {
            "No pude abrir la cámara en vivo: falta permiso de cámara. Usa la foto del código."
        }
        ScannerFailReason::NoCamera => {
            "No pude abrir la cámara en vivo: no encontré una cámara. Usa la foto del código."
        }
        ScannerFailReason::Timeout => {
            "No pude abrir la cámara en vivo: tardó demasiado. Usa la foto del código."
        }
        ScannerFailReason::Unsupported => {
            "No pude abrir la cámara en vivo: no está disponible aquí. Usa la foto del código."
        }
        ScannerFailReason::Unknown => SCAN_FAILED_UNKNOWN,
    }
}

pub fn classify_scan_error(name: &str, message: &str) -> ScannerFailReason {
    let name = name.trim().to_ascii_lowercase();
    match name.as_str() {
        "notallowederror" | "permissiondeniederror" | "securityerror" => {
            ScannerFailReason::Denied
        }
        "notfounderror" | "devicesnotfounderror" | "overconstrainederror" => {
            ScannerFailReason::NoCamera
        }
        "notsupportederror" => ScannerFailReason::Unsupported,
        "timeouterror" => ScannerFailReason::Timeout,
        _ => {
            let msg = message.to_ascii_lowercase();
            if msg.contains("permission") || msg.contains("denied") {
                ScannerFailReason::Denied
            } else if msg.contains("not found") || msg.contains("no camera") {
                ScannerFailReason::NoCamera
            } else if msg.contains("timed out") || msg.contains("timeout") {
                ScannerFailReason::Timeout
            } else if msg.contains("not supported") {
                ScannerFailReason::Unsupported
            } else {
                ScannerFailReason::Unknown
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectMethod {
    BarcodeDetector,
    FrameUpload,
}

pub fn barcode_detector_usable(has_api: bool, supported_formats: &[String]) -> bool {
    has_api
        && SCANNER_BARCODE_FORMATS
            .iter()
            .all(|required| supported_formats.iter().any(|f| f == required))
}

pub fn choose_detect_method(has_api: bool, supported_formats: &[String]) -> DetectMethod {
    if barcode_detector_usable(has_api, supported_formats) {
        DetectMethod::BarcodeDetector
    } else {
        DetectMethod::FrameUpload
    }
}

pub fn can_send_frame(
    state: ScannerState,
    in_flight: bool,
    last_sent_ms: Option<u64>,
    now_ms: u64,
) -> bool {
    if state != ScannerState::Live || in_flight {
        return false;
    }
    match last_sent_ms {
        None => true,
        Some(last) => {
            now_ms < last || now_ms.saturating_sub(last) >= SCANNER_FRAME_MIN_INTERVAL_MS
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScanCodeOutcome {
    Accept(String),
    IgnoreInvalid,
    IgnoreDuplicate,
}

pub fn accept_scanned_code(last_accepted: Option<&str>, raw: &str) -> ScanCodeOutcome {
    match validate_barcode_input(raw) {
        Err(_) => ScanCodeOutcome::IgnoreInvalid,
        Ok(code) => match last_accepted {
            Some(prev) if prev == code => ScanCodeOutcome::IgnoreDuplicate,
            _ => ScanCodeOutcome::Accept(code),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(kcal: f64, protein_g: f64, carbs_g: f64, fat_g: f64) -> Nutrients {
        Nutrients { kcal, protein_g, carbs_g, fat_g }
    }

    #[test]
    fn numbers_use_spanish_grouping_and_minus_sign() {
        assert_eq!(fmt_number(1135.0), "1.135");
        assert_eq!(fmt_number(0.0), "0");
        assert_eq!(fmt_number(2000.0), "2.000");
        assert_eq!(fmt_number(-120.0), "−120");
        assert_eq!(fmt_number(-120.6), "−121");
        assert_eq!(fmt_number(-0.2), "0");
        assert_eq!(fmt_number(410.4), "410");
    }

    #[test]
    fn debit_is_always_prefixed_with_minus_sign() {
        assert_eq!(fmt_debit(455.0), "−455");
        assert_eq!(fmt_debit(1255.0), "−1.255");
    }

    #[test]
    fn plain_numbers_have_no_grouping_for_inputs() {
        assert_eq!(fmt_plain(2000.0), "2000");
        assert_eq!(fmt_plain(150.0), "150");
        assert_eq!(fmt_plain(120.5), "120.5");
    }

    #[test]
    fn local_date_is_iso_yyyy_mm_dd() {
        assert_eq!(format_ymd(2026, 12, 5), "2026-12-05");
        assert_eq!(format_ymd(2026, 12, 18), "2026-12-18");
    }

    #[test]
    fn spanish_date_matches_prototype_copy() {
        assert_eq!(spanish_date(2026, 12, 18), "Viernes 18 de diciembre");
        assert_eq!(spanish_date(2026, 12, 19), "Sábado 19 de diciembre");
        assert_eq!(spanish_date(2026, 1, 5), "Lunes 5 de enero");
        assert_eq!(spanish_date(2026, 1, 4), "Domingo 4 de enero");
    }

    #[test]
    fn time_uses_local_offset() {
        assert_eq!(local_hhmm(0, 0), "00:00");
        assert_eq!(local_hhmm(7 * 3600 + 42 * 60, 0), "07:42");
        assert_eq!(local_hhmm(0, -300), "19:00");
    }

    #[test]
    fn today_variant_orders_first_visit_then_over_then_empty() {
        assert_eq!(today_variant(false, true, 0, 2000.0), TodayVariant::PrimeraVez);
        assert_eq!(today_variant(false, true, 2, 500.0), TodayVariant::PrimeraVez);
        assert_eq!(today_variant(true, false, 0, 2000.0), TodayVariant::SinPlan);
        assert_eq!(today_variant(true, false, 2, 500.0), TodayVariant::SinPlan);
        assert_eq!(today_variant(true, true, 0, 2000.0), TodayVariant::Vacio);
        assert_eq!(today_variant(true, true, 1, 0.0), TodayVariant::Normal);
        assert_eq!(today_variant(true, true, 3, -120.0), TodayVariant::Excedido);
    }

    #[test]
    fn ledger_running_balance_matches_prototype() {
        let rows = ledger_rows(2000.0, &[410.0, 455.0]);
        assert_eq!(
            rows,
            vec![
                LedgerRow { debit_kcal: 410.0, after_kcal: 1590.0, last: false },
                LedgerRow { debit_kcal: 455.0, after_kcal: 1135.0, last: true },
            ]
        );
        let over = ledger_rows(2000.0, &[410.0, 455.0, 1255.0]);
        assert_eq!(over.last().unwrap().after_kcal, -120.0);
        assert!(ledger_rows(2000.0, &[]).is_empty());
    }

    #[test]
    fn qualifier_is_quedaban_except_last_row() {
        assert_eq!(qualifier(false), "quedaban");
        assert_eq!(qualifier(true), "quedan");
    }

    #[test]
    fn next_meal_foot_uses_remaining_kcal() {
        assert_eq!(next_meal_foot(1135.0), "La próxima comida saldrá de 1.135");
        assert_eq!(next_meal_foot(0.0), "La próxima comida saldrá de 0");
    }

    #[test]
    fn editing_grams_rescales_nutrients_proportionally() {
        let mut item = DraftItem::new("Arroz", 100.0, n(130.0, 2.7, 28.0, 0.3));
        assert!(!item.is_changed());
        assert_eq!(item.grams_text, "100");

        item.set_grams_text("150".into());
        assert_eq!(item.grams(), 150.0);
        assert!(item.is_changed());
        let scaled = item.nutrients();
        assert!((scaled.kcal - 195.0).abs() < 1e-9);
        assert!((scaled.carbs_g - 42.0).abs() < 1e-9);

        item.set_grams_text("100".into());
        assert!(!item.is_changed());
    }

    #[test]
    fn invalid_or_negative_grams_become_zero() {
        assert_eq!(parse_grams("120"), 120.0);
        assert_eq!(parse_grams(" 120 "), 120.0);
        assert_eq!(parse_grams(""), 0.0);
        assert_eq!(parse_grams("abc"), 0.0);
        assert_eq!(parse_grams("-5"), 0.0);

        let mut item = DraftItem::new("Arroz", 100.0, n(130.0, 2.7, 28.0, 0.3));
        item.set_grams_text("-5".into());
        assert_eq!(item.grams(), 0.0);
        assert_eq!(item.nutrients().kcal, 0.0);
        assert!(item.is_changed());

        item.set_grams_text("".into());
        item.normalize_grams_text();
        assert_eq!(item.grams_text, "0");
    }

    #[test]
    fn zero_base_grams_keeps_nutrients() {
        let item = DraftItem::new("Salsa", 0.0, n(10.0, 0.0, 2.0, 0.0));
        assert_eq!(item.nutrients(), n(10.0, 0.0, 2.0, 0.0));
        let changed = {
            let mut i = item.clone();
            i.set_grams_text("50".into());
            i
        };
        assert_eq!(changed.nutrients(), n(10.0, 0.0, 2.0, 0.0));
    }

    #[test]
    fn model_validation_requires_non_empty_text() {
        assert_eq!(validate_model(" gemini-3.5-flash-lite "), Ok("gemini-3.5-flash-lite".into()));
        assert!(validate_model("").is_err());
        assert!(validate_model("   ").is_err());
    }

    #[test]
    fn review_hint_switches_when_grams_change() {
        assert_eq!(
            review_hint(false),
            "Estimación de Gemini. Puedes corregirla."
        );
        assert_eq!(
            review_hint(true),
            "Los valores en naranja son tus correcciones; se aplican al guardar."
        );
    }

    #[test]
    fn review_copy_matches_prototype() {
        assert_eq!(items_caption(1), "1 alimento");
        assert_eq!(items_caption(3), "3 alimentos");
        assert_eq!(macro_line(&n(450.0, 27.0, 54.0, 12.0)), "P 27 · C 54 · G 12 g");
        assert_eq!(
            detail_macros(&n(455.0, 34.0, 58.0, 9.0)),
            "Proteína 34 g · Carbos 58 g · Grasa 9 g"
        );
        assert_eq!(
            foods_summary(&["Arepa con huevo".into(), "Café con leche".into()]),
            "Arepa con huevo, Café con leche"
        );
    }

    #[test]
    fn recognize_error_kinds_map_to_distinct_screens() {
        assert_eq!(error_screen("network"), ErrorScreen::SinRed);
        assert_eq!(error_screen("api"), ErrorScreen::Api);
        assert_eq!(error_screen("badResponse"), ErrorScreen::Ilegible);
        assert_eq!(error_screen("missingKey"), ErrorScreen::PrimeraVez);
        assert_eq!(error_screen("anythingElse"), ErrorScreen::Ilegible);
    }

    #[test]
    fn plan_copy_formats_goal_pace_and_categories_in_spanish() {
        assert_eq!(fmt_decimal(88.7, 1), "88,7");
        assert_eq!(fmt_decimal(0.56, 2), "0,56");
        assert_eq!(fmt_decimal(0.5, 2), "0,5");
        assert_eq!(fmt_decimal(82.0, 1), "82");
        assert_eq!(fmt_decimal(f64::NAN, 1), "0");
        assert_eq!(signed_decimal(-2.2, 1), "−2,2");
        assert_eq!(signed_decimal(1.0, 1), "+1");
        assert_eq!(signed_decimal(0.0, 1), "0");

        assert_eq!(goal_headline("lose", 0.5), "Para perder 0,5 kg por semana");
        assert_eq!(goal_headline("maintain", 0.5), "Para mantener tu peso");
        assert_eq!(goal_headline("gain", 0.25), "Para ganar 0,25 kg por semana");
        assert_eq!(plan_goal_summary("lose", 0.5), "Perder grasa · 0,5 kg por semana");
        assert_eq!(plan_goal_summary("maintain", 0.0), "Mantener peso");
        assert_eq!(plan_goal_summary("gain", 0.75), "Ganar músculo · 0,75 kg por semana");

        assert_eq!(bmi_category_label("underweight"), "Bajo peso");
        assert_eq!(bmi_category_label("normal"), "Normal");
        assert_eq!(bmi_category_label("overweight"), "Sobrepeso");
        assert_eq!(bmi_category_label("obese"), "Obesidad");
        assert_eq!(waist_category_label("healthy"), "Saludable");
        assert_eq!(waist_category_label("elevated"), "Elevada");
        assert_eq!(waist_category_label("high"), "Alta");
    }

    #[test]
    fn plan_breakdown_and_indicator_rows_match_prototype() {
        let rows = breakdown_rows("lose", 1855.0, 1.375, 2550.0, -550.0);
        assert_eq!(
            rows,
            vec![
                ("Metabolismo basal".to_string(), "1.855 kcal".to_string()),
                ("Gasto con actividad (×1,375)".to_string(), "2.550 kcal".to_string()),
                ("Déficit diario".to_string(), "−550 kcal".to_string()),
            ]
        );
        let maintain = breakdown_rows("maintain", 1855.0, 1.55, 2875.25, 0.0);
        assert_eq!(maintain[2].0, "Balance diario");
        assert_eq!(maintain[2].1, "0 kcal");
        let gain = breakdown_rows("gain", 1855.0, 1.55, 2875.25, 275.0);
        assert_eq!(gain[2].0, "Superávit diario");
        assert_eq!(gain[2].1, "+275 kcal");

        assert_eq!(
            indicator_rows(28.04, "overweight", Some(0.56), Some("elevated"), Some(24.9)),
            vec![
                ("IMC".to_string(), "28 · Sobrepeso".to_string()),
                ("Cintura / estatura".to_string(), "0,56 · Elevada".to_string()),
                ("Grasa estimada".to_string(), "24,9 %".to_string()),
            ]
        );
        assert_eq!(
            indicator_rows(22.0, "normal", None, None, None),
            vec![
                ("IMC".to_string(), "22 · Normal".to_string()),
                ("Cintura / estatura".to_string(), "—".to_string()),
                ("Grasa estimada".to_string(), "—".to_string()),
            ]
        );
    }

    #[test]
    fn adjusted_note_explains_floor_and_cap() {
        assert_eq!(adjusted_note(true, false, "lose", 1500.0), Some("Meta ajustada por seguridad al piso de 1.500 kcal.".into()));
        assert_eq!(adjusted_note(false, true, "lose", 1500.0), Some("Meta ajustada al límite de déficit del 25 % del gasto diario.".into()));
        assert_eq!(adjusted_note(false, true, "gain", 1200.0), Some("Meta ajustada al límite de superávit del 20 % del gasto diario.".into()));
        assert_eq!(adjusted_note(true, true, "lose", 1200.0), Some("Meta ajustada por seguridad al piso de 1.200 kcal.".into()));
        assert_eq!(adjusted_note(false, false, "lose", 1500.0), None);
    }

    #[test]
    fn plan_error_messages_map_to_form_fields() {
        assert_eq!(plan_error_field("La estatura debe estar entre 100 y 250 cm"), PlanField::Height);
        assert_eq!(plan_error_field("El peso debe estar entre 30 y 350 kg"), PlanField::Weight);
        assert_eq!(plan_error_field("El peso objetivo debe estar entre 30 y 350 kg"), PlanField::TargetWeight);
        assert_eq!(plan_error_field("La cintura debe estar entre 40 y 250 cm"), PlanField::Waist);
        assert_eq!(plan_error_field("El cuello debe estar entre 20 y 100 cm"), PlanField::Neck);
        assert_eq!(plan_error_field("La cadera debe estar entre 50 y 250 cm"), PlanField::Hip);
        assert_eq!(plan_error_field("El ritmo debe ser mayor que 0 y hasta 1 kg por semana"), PlanField::Pace);
        assert_eq!(plan_error_field("La edad debe estar entre 13 y 100 años"), PlanField::BirthDate);
        assert_eq!(plan_error_field("La fecha no existe en el calendario: 2025-02-29"), PlanField::BirthDate);
        assert_eq!(plan_error_field("Error inesperado"), PlanField::Form);
    }

    #[test]
    fn decimal_text_accepts_commas_and_rejects_garbage() {
        assert_eq!(parse_decimal_text("88,7"), Some(88.7));
        assert_eq!(parse_decimal_text(" 90 "), Some(90.0));
        assert_eq!(parse_decimal_text(""), None);
        assert_eq!(parse_decimal_text("abc"), None);
        assert_eq!(parse_decimal_text("NaN"), None);
        assert_eq!(parse_optional_decimal_text("").unwrap(), None);
        assert_eq!(parse_optional_decimal_text("  ").unwrap(), None);
        assert_eq!(parse_optional_decimal_text("40").unwrap(), Some(40.0));
        assert!(parse_optional_decimal_text("x").is_err());
    }

    fn dated(date: &str, kg: f64) -> (String, f64) {
        (date.into(), kg)
    }

    #[test]
    fn trend_chart_scales_points_like_prototype() {
        let chart = chart_layout(
            &[
                dated("2026-11-18", 90.9),
                dated("2026-12-09", 89.2),
                dated("2026-12-18", 88.7),
            ],
            Some(82.0),
        );
        assert!(!chart.empty);
        assert_eq!(chart.ticks.len(), 4);
        assert_eq!(chart.ticks[0].y, 16.0);
        assert_eq!(chart.ticks[3].y, 124.0);
        assert_eq!(chart.ticks[0].label, "91");
        assert_eq!(chart.ticks[3].label, "82");
        assert_eq!(chart.points.len(), 3);
        assert_eq!(chart.points[0].x, 40.0);
        assert_eq!(chart.points[2].x, 300.0);
        assert!((chart.points[0].y - 17.2).abs() < 0.11);
        assert!((chart.points[2].y - 43.6).abs() < 0.11);
        assert_eq!(chart.target_y, Some(124.0));
        assert_eq!(chart.target_label.as_deref(), Some("Objetivo 82 kg"));
        assert_eq!(chart.first_date.as_deref(), Some("18 nov"));
        assert_eq!(chart.last_date.as_deref(), Some("18 dic"));
        assert_eq!(
            chart.aria_label,
            "Peso de 90,9 kg el 18 nov a 88,7 kg el 18 dic; objetivo 82 kg"
        );
    }

    #[test]
    fn trend_chart_handles_zero_and_one_measurement() {
        let empty = chart_layout(&[], Some(82.0));
        assert!(empty.empty);
        assert!(empty.points.is_empty());
        assert_eq!(empty.aria_label, "Sin mediciones todavía");

        let single = chart_layout(&[dated("2026-12-18", 88.7)], None);
        assert!(!single.empty);
        assert_eq!(single.points.len(), 1);
        assert!(single.points[0].y >= 16.0 && single.points[0].y <= 124.0);
        assert_eq!(single.points[0].x, 170.0);
        assert_eq!(single.target_y, None);
        assert_eq!(single.first_date.as_deref(), Some("18 dic"));
        assert_eq!(single.last_date.as_deref(), Some("18 dic"));
        assert_eq!(single.aria_label, "Peso de 88,7 kg el 18 dic");

        let flat = chart_layout(
            &[dated("2026-01-01", 80.0), dated("2026-01-08", 80.0)],
            Some(80.0),
        );
        assert!(flat.ticks[0].y < flat.ticks[3].y);
        assert!(flat.points.iter().all(|p| p.y >= 16.0 && p.y <= 124.0));
    }

    #[test]
    fn progress_copy_matches_prototype() {
        assert_eq!(
            goal_progress_line(Some(82.0), 88.7, "lose", Some(13.0)),
            "Objetivo 82 kg · faltan 6,7 kg (≈ 13 semanas)"
        );
        assert_eq!(
            goal_progress_line(Some(82.0), 88.7, "lose", None),
            "Objetivo 82 kg · faltan 6,7 kg"
        );
        assert_eq!(
            goal_progress_line(Some(82.0), 82.0, "lose", Some(0.0)),
            "Objetivo 82 kg · lo alcanzaste"
        );
        assert_eq!(goal_progress_line(None, 88.7, "lose", None), "Sin peso objetivo");
        assert_eq!(
            goal_progress_line(Some(75.0), 70.0, "gain", Some(10.0)),
            "Objetivo 75 kg · faltan 5 kg (≈ 10 semanas)"
        );
        assert_eq!(
            goal_progress_line(Some(75.0), 70.0, "gain", Some(1.0)),
            "Objetivo 75 kg · faltan 5 kg (≈ 1 semana)"
        );

        assert_eq!(progress_weight_label("2026-11-18"), "Cambio desde el 18 nov");
        assert_eq!(signed_weight(-2.2, 1), "−2,2 kg");
        assert_eq!(weekly_average_line(Some(-0.514)), "−0,51 kg");
        assert_eq!(weekly_average_line(None), "—");
        assert_eq!(waist_summary_line(Some(99.0), Some(-2.0)), "99 cm · −2 cm");
        assert_eq!(waist_summary_line(Some(99.0), None), "99 cm");
        assert_eq!(waist_summary_line(None, None), "—");
        assert_eq!(short_date("2026-12-18"), "18 dic");
        assert_eq!(short_date("2026-01-05"), "5 ene");
        assert_eq!(short_date("bad"), "—");
    }

    #[test]
    fn measurement_history_is_newest_first_with_meta() {
        let dates = vec![
            "2026-11-18".to_string(),
            "2026-12-09".to_string(),
            "2026-12-18".to_string(),
        ];
        let order = newest_first(&dates);
        assert_eq!(order, vec![2, 1, 0]);
        assert_eq!(measurement_meta(0, 3, "2026-12-18", "2026-12-18"), "Hoy");
        assert_eq!(measurement_meta(0, 3, "2026-12-17", "2026-12-18"), "Última");
        assert_eq!(measurement_meta(1, 3, "2026-12-09", "2026-12-18"), "Medición 2");
        assert_eq!(measurement_meta(2, 3, "2026-11-18", "2026-12-18"), "Inicio");
        assert_eq!(measurement_meta(0, 1, "2026-11-18", "2026-12-18"), "Inicio");
    }

    #[test]
    fn scaled_dimensions_bounds_longest_side_without_upscaling() {
        assert_eq!(scaled_dimensions(4000, 3000, 1536), (1536, 1152));
        assert_eq!(scaled_dimensions(3000, 4000, 1536), (1152, 1536));
        assert_eq!(scaled_dimensions(4000, 4000, 1536), (1536, 1536));
        assert_eq!(scaled_dimensions(4000, 1, 1536), (1536, 1));
        assert_eq!(scaled_dimensions(1536, 1000, 1536), (1536, 1000));
        assert_eq!(scaled_dimensions(1000, 800, 1536), (1000, 800));
        assert_eq!(scaled_dimensions(0, 800, 1536), (0, 800));
    }

    #[test]
    fn meal_source_tracks_photo_or_text_and_retry_reuses_it() {
        let photo = source_from_photo("data:image/jpeg;base64,YWJj".into()).unwrap();
        assert_eq!(photo.photo_data_url(), Some("data:image/jpeg;base64,YWJj"));
        assert_eq!(photo.description(), None);
        assert!(!photo.is_text());
        assert!(source_from_photo("   ".into()).is_none());

        let text = source_from_text("  Batido de frutos rojos  ").unwrap();
        assert_eq!(text.description(), Some("Batido de frutos rojos"));
        assert_eq!(text.photo_data_url(), None);
        assert!(text.is_text());
        assert_eq!(source_from_text("  \n\t "), Err(TEXT_DESCRIPTION_ERROR));

        assert_eq!(retry_source(&photo), photo);
        assert_eq!(retry_source(&text), text);
    }

    #[test]
    fn text_flow_copy_and_dock_labels_match_prototype() {
        assert_eq!(TEXT_DESCRIPTION_LABEL, "Describe lo que comiste");
        assert_eq!(TEXT_SUBMIT_LABEL, "Estimar comida");
        assert_eq!(TEXT_QUOTE_LABEL, "Tu descripción");
        assert_eq!(NO_PHOTO_LABEL, "Sin foto");
        assert_eq!(NO_PHOTO_BODY, "Comida registrada con texto.");
        assert_eq!(CAPTURE_PHOTO_LABEL, "Tomar foto");
        assert_eq!(CAPTURE_GALLERY_LABEL, "Elegir de la galería");
        assert_eq!(CAPTURE_TEXT_LABEL, "Escribir comida");
        assert!(
            TEXT_DESCRIPTION_PLACEHOLDER
                .contains("Batido de frutos rojos con yogur griego, sin azúcar, en un vaso de 250 ml")
        );
    }

    #[test]
    fn error_copy_adapts_to_text_or_photo_source() {
        let text_network = error_copy("network", true);
        assert_eq!(text_network.title, "Sin conexión");
        assert_eq!(
            text_network.body,
            "No pude enviar tu descripción a Gemini. Revisa tu internet y vuelve a intentarlo; lo que escribiste sigue aquí."
        );
        let text_bad = error_copy("badResponse", true);
        assert_eq!(text_bad.body, "Tu descripción sigue aquí; vuelve a intentarlo.");

        let photo_network = error_copy("network", false);
        assert_eq!(
            photo_network.body,
            "No pude enviar la foto a Gemini. Revisa tu internet y vuelve a intentarlo; la foto sigue aquí."
        );
        let photo_bad = error_copy("badResponse", false);
        assert!(photo_bad.body.contains("La foto sigue aquí"));

        let api_text = error_copy("api", true);
        let api_photo = error_copy("api", false);
        assert_eq!(api_text.title, "Gemini rechazó la clave");
        assert_eq!(api_text.body, api_photo.body);
    }

    #[test]
    fn code_line_shows_google_message_or_default_ilegible_copy() {
        assert_eq!(
            error_code_line("api", "HTTP 400: API key not valid"),
            "HTTP 400: API key not valid"
        );
        assert_eq!(
            error_code_line("badResponse", ""),
            "Respuesta sin lista de alimentos"
        );
        assert_eq!(
            error_code_line("badResponse", "Respuesta sin lista de alimentos"),
            "Respuesta sin lista de alimentos"
        );
    }

    #[test]
    fn update_copy_falls_back_sanitizes_and_formats_sizes() {
        assert_eq!(update_card_body(None, None), UPDATE_FALLBACK_BODY);
        assert_eq!(update_card_body(Some("   \n\t "), None), UPDATE_FALLBACK_BODY);
        assert_eq!(
            update_card_body(Some("Mejoras de velocidad y registro por texto."), Some(190_840_832)),
            "Mejoras de velocidad y registro por texto. 182 MB."
        );
        assert_eq!(
            update_card_body(None, Some(190_840_832)),
            "Hay una actualización disponible. 182 MB."
        );
        assert_eq!(update_card_body(Some("Sin punto"), None), "Sin punto.");
        assert_eq!(update_card_body(Some("¿Listo?"), None), "¿Listo?");
        assert_eq!(update_card_body(Some("¡Hecho!"), None), "¡Hecho!");

        let huge = "x".repeat(5000);
        let body = update_card_body(Some(&huge), Some(190_840_832));
        assert!(body.chars().count() <= 289);
        assert!(body.contains('…'));
        assert!(body.ends_with("182 MB."));

        assert_eq!(format_update_size(None), None);
        assert_eq!(format_update_size(Some(0)).as_deref(), Some("1 KB"));
        assert_eq!(format_update_size(Some(1024)).as_deref(), Some("1 KB"));
        assert_eq!(format_update_size(Some(1_048_575)).as_deref(), Some("1024 KB"));
        assert_eq!(format_update_size(Some(1_048_576)).as_deref(), Some("1 MB"));
        assert_eq!(format_update_size(Some(190_840_832)).as_deref(), Some("182 MB"));
        let max = format_update_size(Some(u64::MAX)).unwrap();
        assert!(max.ends_with(" MB"));
    }

    #[test]
    fn update_heading_status_and_version_labels_handle_hostile_text() {
        assert_eq!(update_heading("0.3.0"), "Nueva versión 0.3.0");
        assert_eq!(update_heading("  0.3.0  "), "Nueva versión 0.3.0");
        assert_eq!(settings_update_status(true, "0.3.0"), "Nueva versión 0.3.0 disponible");
        assert_eq!(settings_update_status(true, " 0.3.0 "), "Nueva versión 0.3.0 disponible");
        assert_eq!(settings_update_status(false, "0.3.0"), UPDATE_UP_TO_DATE);
        assert_eq!(version_label("0.2.0"), "Versión 0.2.0");
        assert_eq!(version_label(" 0.2.0 "), "Versión 0.2.0");
        assert_eq!(version_label(""), "Versión");
        assert_eq!(version_label(" \n\t "), "Versión");
    }

    #[test]
    fn update_card_state_and_install_outcomes_do_not_flip_or_leak_busy() {
        assert!(should_show_update_card(true, false));
        assert!(!should_show_update_card(true, true));
        assert!(!should_show_update_card(false, false));
        assert!(!should_show_update_card(false, true));

        assert!(can_start_update(false));
        assert!(!can_start_update(true));
        assert_eq!(update_action_label(true), UPDATE_DOWNLOADING_LABEL);
        assert_eq!(update_action_label(false), UPDATE_ACTION_LABEL);

        let (failed, message) = install_outcome_view(true);
        assert!(!failed);
        assert_eq!(message, UPDATE_PERMISSION_MESSAGE);

        let (failed, message) = install_outcome_view(false);
        assert!(!failed);
        assert_eq!(message, UPDATE_OPENING_MESSAGE);

        let (failed, message) = update_error_view("No pude abrir el instalador de Android.");
        assert!(failed);
        assert_eq!(message, "No pude abrir el instalador de Android.");
        let (failed, message) = update_error_view("   ");
        assert!(failed);
        assert!(!message.is_empty());
    }

    #[test]
    fn routine_context_line_formats_and_ignores_hostile_values() {
        assert_eq!(
            routine_context_line(Some("lose"), Some(88.7), Some(-0.5143)),
            "Para perder grasa · 88,7 kg · −0,51 kg/semana"
        );
        assert_eq!(
            routine_context_line(Some("maintain"), Some(70.0), None),
            "Para mantener · 70 kg"
        );
        assert_eq!(
            routine_context_line(Some("gain"), None, Some(0.25)),
            "Para ganar músculo · +0,25 kg/semana"
        );
        assert_eq!(routine_context_line(Some("lose"), None, Some(0.0)), "Para perder grasa · 0 kg/semana");
        assert_eq!(routine_context_line(Some("unknown"), None, None), "Tu plan");
        assert_eq!(
            routine_context_line(Some("lose"), Some(f64::NAN), Some(f64::INFINITY)),
            "Para perder grasa"
        );
        assert_eq!(
            routine_context_line(None, Some(-5.0), Some(f64::NEG_INFINITY)),
            "Tu plan actual"
        );
        assert_eq!(routine_context_line(None, Some(0.0), Some(f64::NAN)), "Tu plan actual");
        assert_eq!(routine_context_line(None, None, None), "Tu plan actual");
        assert_eq!(routine_context_line(None, Some(80.0), None), "80 kg");
    }

    #[test]
    fn routine_dose_rest_warmup_and_dock_labels_handle_edges() {
        assert_eq!(exercise_dose_line(4, "6-10"), "4 × 6-10");
        assert_eq!(exercise_dose_line(3, " 10 por pierna "), "3 × 10 por pierna");
        assert_eq!(exercise_dose_line(3, ""), "3 × —");
        assert_eq!(exercise_dose_line(0, "5"), "0 × 5");
        assert_eq!(exercise_dose_line(255, &"x".repeat(40)).chars().count(), 46);

        assert_eq!(exercise_rest_line(None), "—");
        assert_eq!(exercise_rest_line(Some(0)), "0 s descanso");
        assert_eq!(exercise_rest_line(Some(60)), "60 s descanso");
        assert_eq!(exercise_rest_line(Some(120)), "120 s descanso");
        assert_eq!(exercise_rest_line(Some(u16::MAX)), "65535 s descanso");

        assert_eq!(warmup_line(None), None);
        assert_eq!(warmup_line(Some("   ")), None);
        assert_eq!(warmup_line(Some("8 min bici")), Some("Calentamiento: 8 min bici".into()));
        assert_eq!(
            warmup_line(Some("Calentamiento: 5 min remo")),
            Some("Calentamiento: 5 min remo".into())
        );
        assert_eq!(
            warmup_line(Some("  calentamiento de hombro  ")),
            Some("calentamiento de hombro".into())
        );

        assert_eq!(routine_dock_label(false, false), ROUTINE_CREATE_LABEL);
        assert_eq!(routine_dock_label(true, false), ROUTINE_UPDATE_LABEL);
        assert_eq!(routine_dock_label(false, true), ROUTINE_CREATING_LABEL);
        assert_eq!(routine_dock_label(true, true), ROUTINE_CREATING_LABEL);
        assert_eq!(ROUTINE_CREATE_LABEL, "Crear rutina");
        assert_eq!(ROUTINE_UPDATE_LABEL, "Actualizar rutina");
        assert_eq!(ROUTINE_CREATING_LABEL, "Creando rutina…");
    }

    #[test]
    fn routine_preferences_validation_matches_core_edges() {
        let default = RoutinePrefs::default();
        assert_eq!(default.days_per_week, 4);
        assert_eq!(default.level, "beginner");
        assert_eq!(default.session_minutes, 60);
        assert_eq!(default.equipment, "full_gym");
        assert_eq!(default.limitations, None);
        assert_eq!(validate_routine_prefs(&default).unwrap(), default);

        for days in [0u8, 1, 7, 255] {
            let prefs = RoutinePrefs { days_per_week: days, ..default.clone() };
            assert_eq!(
                validate_routine_prefs(&prefs).unwrap_err(),
                "Los días por semana deben estar entre 2 y 6"
            );
        }
        for days in [2u8, 6] {
            let prefs = RoutinePrefs { days_per_week: days, ..default.clone() };
            assert!(validate_routine_prefs(&prefs).is_ok());
        }

        for minutes in [0u16, 29, 121, 65535] {
            let prefs = RoutinePrefs { session_minutes: minutes, ..default.clone() };
            assert_eq!(
                validate_routine_prefs(&prefs).unwrap_err(),
                "La duración por sesión debe estar entre 30 y 120 minutos"
            );
        }
        for minutes in [30u16, 45, 60, 75, 120] {
            let prefs = RoutinePrefs { session_minutes: minutes, ..default.clone() };
            assert!(validate_routine_prefs(&prefs).is_ok());
        }

        for level in ["", "Beginner", "BEGINNER", "experto", "beginner\u{0}"] {
            let prefs = RoutinePrefs { level: level.into(), ..default.clone() };
            assert_eq!(
                validate_routine_prefs(&prefs).unwrap_err(),
                "El nivel debe ser beginner, intermediate o advanced"
            );
        }
        let padded = RoutinePrefs { level: "  advanced ".into(), ..default.clone() };
        assert_eq!(validate_routine_prefs(&padded).unwrap().level, "advanced");

        for equipment in ["", "gym", "FULL_GYM", "mancuernas"] {
            let prefs = RoutinePrefs { equipment: equipment.into(), ..default.clone() };
            assert_eq!(
                validate_routine_prefs(&prefs).unwrap_err(),
                "El equipo debe ser full_gym, dumbbells, home o bodyweight"
            );
        }
        for equipment in ["full_gym", "dumbbells", "home", "bodyweight"] {
            let prefs = RoutinePrefs { equipment: equipment.into(), ..default.clone() };
            assert!(validate_routine_prefs(&prefs).is_ok());
        }

        let exact = RoutinePrefs { limitations: Some("x".repeat(500)), ..default.clone() };
        assert!(validate_routine_prefs(&exact).is_ok());
        let too_long = RoutinePrefs { limitations: Some("x".repeat(501)), ..default.clone() };
        assert_eq!(
            validate_routine_prefs(&too_long).unwrap_err(),
            "El texto de limitaciones no puede superar 500 caracteres"
        );
        let unicode = RoutinePrefs { limitations: Some("á".repeat(501)), ..default.clone() };
        assert!(validate_routine_prefs(&unicode).is_err());
        let unicode_ok = RoutinePrefs { limitations: Some("á".repeat(500)), ..default.clone() };
        assert!(validate_routine_prefs(&unicode_ok).is_ok());

        let blank = RoutinePrefs { limitations: Some("  \n\t ".into()), ..default.clone() };
        assert_eq!(validate_routine_prefs(&blank).unwrap().limitations, None);
        let trimmed = RoutinePrefs { limitations: Some("  dolor de rodilla  ".into()), ..default.clone() };
        assert_eq!(
            validate_routine_prefs(&trimmed).unwrap().limitations.as_deref(),
            Some("dolor de rodilla")
        );
        let control = RoutinePrefs { limitations: Some("dolor\u{0007}".into()), ..default.clone() };
        assert_eq!(
            validate_routine_prefs(&control).unwrap_err(),
            "El texto de limitaciones contiene caracteres no permitidos"
        );
        let multiline = RoutinePrefs { limitations: Some("dolor\nrodilla\ttabla".into()), ..default.clone() };
        assert!(validate_routine_prefs(&multiline).is_ok());
    }

    #[test]
    fn routine_guards_prefer_missing_key_then_plan() {
        assert_eq!(routine_guard(false, false), RoutineGuard::MissingKey);
        assert_eq!(routine_guard(false, true), RoutineGuard::MissingKey);
        assert_eq!(routine_guard(true, false), RoutineGuard::MissingPlan);
        assert_eq!(routine_guard(true, true), RoutineGuard::Ready);
    }

    #[test]
    fn routine_meta_labels_and_goal_copy_cover_edges() {
        assert_eq!(
            routine_meta_line(60, "full_gym", "2026-12-18"),
            "60 min por sesión · Gimnasio completo · Actualizada el 18 dic"
        );
        assert_eq!(
            routine_meta_line(30, "bodyweight", "2026-01-05"),
            "30 min por sesión · Peso corporal · Actualizada el 5 ene"
        );
        assert_eq!(
            routine_meta_line(75, "unknown", "bad"),
            "75 min por sesión · — · Actualizada el —"
        );
        assert_eq!(
            routine_meta_line(120, "dumbbells", "2026-12-18"),
            "120 min por sesión · Mancuernas y banco · Actualizada el 18 dic"
        );

        assert_eq!(equipment_label("full_gym"), "Gimnasio completo");
        assert_eq!(equipment_label("dumbbells"), "Mancuernas y banco");
        assert_eq!(equipment_label("home"), "Casa");
        assert_eq!(equipment_label("bodyweight"), "Peso corporal");
        assert_eq!(equipment_label(""), "—");
        assert_eq!(equipment_label("FULL_GYM"), "—");

        assert_eq!(level_label("beginner"), "Principiante");
        assert_eq!(level_label("intermediate"), "Intermedio");
        assert_eq!(level_label("advanced"), "Avanzado");
        assert_eq!(level_label(""), "—");

        assert_eq!(routine_goal_label("lose"), "Perder grasa");
        assert_eq!(routine_goal_label("maintain"), "Mantener");
        assert_eq!(routine_goal_label("gain"), "Ganar músculo");
        assert_eq!(routine_goal_label("other"), "Tu plan");
        assert_eq!(routine_goal_phrase("lose"), "Para perder grasa");
        assert_eq!(routine_goal_phrase("maintain"), "Para mantener");
        assert_eq!(routine_goal_phrase("gain"), "Para ganar músculo");
        assert_eq!(routine_goal_phrase("other"), "Tu plan");
    }

    #[test]
    fn routine_error_messages_are_spanish_and_keep_google_detail() {
        assert_eq!(
            routine_error_message("missingKey", "ignored"),
            "Falta tu clave de Gemini. Pégala en Ajustes para crear tu rutina."
        );
        assert_eq!(
            routine_error_message("missingPlan", ""),
            "Completa tu plan y tu última medición para crear tu rutina."
        );
        assert_eq!(
            routine_error_message("network", "  "),
            "Sin conexión. Revisa tu internet y vuelve a intentarlo."
        );
        assert_eq!(
            routine_error_message("network", "request timed out after 45 seconds"),
            "Sin conexión: request timed out after 45 seconds. Revisa tu internet y vuelve a intentarlo."
        );
        assert_eq!(
            routine_error_message("api", "HTTP 400: API key not valid"),
            "Gemini rechazó la clave: HTTP 400: API key not valid"
        );
        assert_eq!(
            routine_error_message("api", ""),
            "Gemini rechazó la clave. Revísala en Ajustes."
        );
        assert_eq!(
            routine_error_message("badResponse", "expected value"),
            "No pude leer la rutina que respondió Gemini: expected value"
        );
        assert_eq!(
            routine_error_message("badResponse", " "),
            "No pude leer la rutina que respondió Gemini. Vuelve a intentarlo."
        );
        assert_eq!(
            routine_error_message("validation", "Los días por semana deben estar entre 2 y 6"),
            "Los días por semana deben estar entre 2 y 6"
        );
        assert_eq!(
            routine_error_message("validation", ""),
            "Revisa las preferencias de la rutina."
        );
        assert_eq!(
            routine_error_message("store", ""),
            "No pude guardar la rutina en este teléfono."
        );
        assert_eq!(
            routine_error_message("store", "No pude acceder al registro local."),
            "No pude acceder al registro local."
        );
        assert_eq!(
            routine_error_message("weird", ""),
            "No pude crear la rutina. Vuelve a intentarlo."
        );
        assert_eq!(routine_error_message("weird", "detalle"), "detalle");
    }
    #[test]
    fn routine_day_names_and_default_tab_cover_all_weekdays_and_edges() {
        assert_eq!(routine_day_names(2), &["Lun", "Jue"]);
        assert_eq!(routine_day_names(3), &["Lun", "Mié", "Vie"]);
        assert_eq!(routine_day_names(4), &["Lun", "Mar", "Jue", "Sáb"]);
        assert_eq!(routine_day_names(5), &["Lun", "Mar", "Mié", "Vie", "Sáb"]);
        assert_eq!(routine_day_names(6), &["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb"]);
        for invalid in [0u8, 1, 7, 8, 255] {
            assert!(routine_day_names(invalid).is_empty());
            assert_eq!(
                routine_today_tab(invalid, "2026-12-18"),
                RoutineTodayTab { index: 0, is_today: false }
            );
            assert_eq!(routine_day_sublabel(invalid, "2026-12-18", 0), "");
        }

        assert_eq!(weekday_monday_zero("1970-01-01"), Some(3));
        assert_eq!(weekday_monday_zero("2026-12-18"), Some(4));
        assert_eq!(weekday_monday_zero("2026-12-20"), Some(6));
        assert_eq!(weekday_monday_zero("2026-12-21"), Some(0));
        assert_eq!(weekday_monday_zero("2026-12-31"), Some(3));
        assert_eq!(weekday_monday_zero("2027-01-01"), Some(4));
        assert_eq!(weekday_monday_zero("2028-02-29"), Some(1));
        assert_eq!(weekday_monday_zero("2024-02-29"), Some(3));
        assert_eq!(weekday_monday_zero("2026-02-29"), None);
        assert_eq!(weekday_monday_zero("2026-13-01"), None);
        assert_eq!(weekday_monday_zero("2026-00-10"), None);
        assert_eq!(weekday_monday_zero("2026-12-32"), None);
        assert_eq!(weekday_monday_zero("2026-1-1"), None);
        assert_eq!(weekday_monday_zero(""), None);

        // 4 days Mon/Tue/Thu/Sat around Friday, weekend, month/year change and leap day.
        assert_eq!(routine_today_tab(4, "2026-12-17"), RoutineTodayTab { index: 2, is_today: true });
        assert_eq!(routine_today_tab(4, "2026-12-18"), RoutineTodayTab { index: 3, is_today: false });
        assert_eq!(routine_today_tab(4, "2026-12-20"), RoutineTodayTab { index: 0, is_today: false });
        assert_eq!(routine_today_tab(4, "2026-12-31"), RoutineTodayTab { index: 2, is_today: true });
        assert_eq!(routine_today_tab(4, "2027-01-01"), RoutineTodayTab { index: 3, is_today: false });
        assert_eq!(routine_today_tab(4, "2028-02-29"), RoutineTodayTab { index: 1, is_today: true });
        assert_eq!(routine_today_tab(4, "2026-03-01"), RoutineTodayTab { index: 0, is_today: false });

        // 2 days Mon/Thu and 6 days Mon-Sat.
        assert_eq!(routine_today_tab(2, "2026-12-20"), RoutineTodayTab { index: 0, is_today: false });
        assert_eq!(routine_today_tab(2, "2026-12-19"), RoutineTodayTab { index: 0, is_today: false });
        assert_eq!(routine_today_tab(2, "2026-12-17"), RoutineTodayTab { index: 1, is_today: true });
        assert_eq!(routine_today_tab(6, "2026-12-20"), RoutineTodayTab { index: 0, is_today: false });
        assert_eq!(routine_today_tab(6, "2026-12-19"), RoutineTodayTab { index: 5, is_today: true });
        assert_eq!(routine_today_tab(3, "2026-12-16"), RoutineTodayTab { index: 1, is_today: true });

        // Invalid local date falls back safely without panicking.
        assert_eq!(routine_today_tab(4, "bad"), RoutineTodayTab { index: 0, is_today: false });

        assert_eq!(routine_day_sublabel(4, "2026-12-17", 2), "Te toca hoy");
        assert_eq!(routine_day_sublabel(4, "2026-12-17", 0), "Lun");
        assert_eq!(routine_day_sublabel(4, "2026-12-17", 1), "Mar");
        assert_eq!(routine_day_sublabel(4, "2026-12-17", 3), "Sáb");
        assert_eq!(routine_day_sublabel(4, "2026-12-17", 9), "");
        assert_eq!(routine_day_sublabel(4, "2026-12-20", 0), "Lun");
        assert_eq!(routine_day_sublabel(4, "2026-12-20", 1), "Mar");
        assert_eq!(routine_day_sublabel(2, "2026-12-20", 0), "Lun");
        assert_eq!(routine_day_sublabel(6, "2026-12-20", 5), "Sáb");
        assert!(routine_day_is_today(4, "2026-12-17", 2));
        assert!(!routine_day_is_today(4, "2026-12-17", 0));
        assert!(!routine_day_is_today(4, "2026-12-18", 2));
        assert!(!routine_day_is_today(4, "2026-12-20", 0));
    }

    #[test]
    fn routine_prefs_comparison_trims_edges_and_flags_real_changes() {
        let base = RoutinePrefs {
            days_per_week: 4,
            level: "beginner".into(),
            session_minutes: 60,
            equipment: "full_gym".into(),
            limitations: Some("dolor de rodilla".into()),
        };
        let padded = RoutinePrefs {
            days_per_week: 4,
            level: "  beginner  ".into(),
            session_minutes: 60,
            equipment: "\tfull_gym ".into(),
            limitations: Some("  dolor de rodilla  ".into()),
        };
        assert!(!routine_prefs_changed(&base, &padded));
        assert!(!routine_prefs_changed(&padded, &base));

        let blank = RoutinePrefs {
            limitations: Some("  \n\t ".into()),
            ..base.clone()
        };
        let none = RoutinePrefs {
            limitations: None,
            ..base.clone()
        };
        assert!(!routine_prefs_changed(&blank, &none));

        let long = "á".repeat(500);
        let long_saved = RoutinePrefs { limitations: Some(long.clone()), ..base.clone() };
        let long_padded = RoutinePrefs {
            limitations: Some(format!("  {long} \t")),
            ..base.clone()
        };
        assert!(!routine_prefs_changed(&long_saved, &long_padded));
        let too_long = RoutinePrefs { limitations: Some("á".repeat(501)), ..base.clone() };
        assert!(routine_prefs_changed(&long_saved, &too_long));

        assert!(routine_prefs_changed(&base, &RoutinePrefs { days_per_week: 5, ..base.clone() }));
        assert!(routine_prefs_changed(&base, &RoutinePrefs { session_minutes: 45, ..base.clone() }));
        assert!(routine_prefs_changed(&base, &RoutinePrefs { level: "advanced".into(), ..base.clone() }));
        assert!(routine_prefs_changed(&base, &RoutinePrefs { equipment: "home".into(), ..base.clone() }));
        assert!(routine_prefs_changed(&base, &RoutinePrefs { limitations: Some("dolor de rodilla\nbajo carga".into()), ..base.clone() }));
        assert!(routine_prefs_changed(&base, &none));
        assert!(!routine_prefs_changed(&base, &base));
    }

    #[test]
    fn routine_diff_and_draft_meta_lines_match_copy() {
        assert_eq!(routine_days_minutes_line(4, 60), "4 días · 60 min");
        assert_eq!(routine_days_minutes_line(5, 45), "5 días · 45 min");
        assert_eq!(routine_days_minutes_line(1, 30), "1 día · 30 min");
        assert_eq!(routine_days_minutes_line(0, 0), "0 días · 0 min");
        assert_eq!(
            routine_draft_meta_line(5, 45, "full_gym"),
            "5 días/semana · 45 min · Gimnasio completo"
        );
        assert_eq!(
            routine_draft_meta_line(2, 30, "bodyweight"),
            "2 días/semana · 30 min · Peso corporal"
        );
        assert_eq!(routine_draft_meta_line(1, 60, "weird"), "1 día/semana · 60 min · —");
        assert_eq!(ROUTINE_DRAFT_TITLE, "Nueva rutina");
        assert_eq!(ROUTINE_DRAFT_LABEL, "Borrador · aún no reemplaza la actual");
        assert_eq!(ROUTINE_KEEP_CURRENT_LABEL, "Conservar actual");
        assert_eq!(ROUTINE_USE_THIS_LABEL, "Usar esta");
        assert_eq!(ROUTINE_TODAY_LABEL, "Te toca hoy");
        assert_eq!(
            ROUTINE_PENDING_COPY,
            "Cambios sin aplicar · se usan al actualizar la rutina"
        );
    }


    #[test]
    fn exercise_set_count_handles_zero_ten_eleven_and_text_without_number() {
        assert_eq!(exercise_set_count("0 × 10"), 0);
        assert_eq!(exercise_set_count("0 × —"), 0);
        assert_eq!(exercise_set_count("4 × 6-10"), 4);
        assert_eq!(exercise_set_count("10 × 5"), 10);
        assert_eq!(exercise_set_count("11 × 5"), 10);
        assert_eq!(exercise_set_count("999999999999999999999 × 5"), 10);
        assert_eq!(exercise_set_count("1 × 10 min"), 1);
        assert_eq!(exercise_set_count("3 × 10 por pierna"), 3);
        assert_eq!(exercise_set_count("AMRAP"), 0);
        assert_eq!(exercise_set_count(""), 0);
        assert_eq!(exercise_set_count("—"), 0);
        assert_eq!(exercise_set_count("5"), 5);
    }

    #[test]
    fn kg_input_accepts_spanish_and_dot_decimals_and_rejects_hostile_text() {
        assert_eq!(parse_kg_input("62,5"), Ok(Some(62.5)));
        assert_eq!(parse_kg_input("62.5"), Ok(Some(62.5)));
        assert_eq!(parse_kg_input(" 62,5 "), Ok(Some(62.5)));
        assert_eq!(parse_kg_input(""), Ok(None));
        assert_eq!(parse_kg_input("  "), Ok(None));
        assert_eq!(parse_kg_input("0"), Ok(Some(0.0)));
        assert_eq!(parse_kg_input("1000"), Ok(Some(1000.0)));
        assert_eq!(parse_kg_input("1000,0"), Ok(Some(1000.0)));
        for bad in [
            "abc",
            "-5",
            "-0",
            "1000,01",
            "1e3",
            "NaN",
            "inf",
            "62,5.1",
            "62,",
            ",5",
            "+5",
            "62 kg",
        ] {
            assert_eq!(parse_kg_input(bad), Err(KG_ERROR), "should reject {bad:?}");
        }
    }

    #[test]
    fn set_masks_ignore_bits_outside_the_visible_range() {
        assert_eq!(set_mask_for_count(0xFFFF, 0), 0);
        assert_eq!(set_mask_for_count(0xFFFF, 3), 0b111);
        assert_eq!(set_mask_for_count(0xFFFF, 10), 0b11_1111_1111);
        assert_eq!(set_mask_for_count(0xFFFF, 20), 0b11_1111_1111);
        assert_eq!(toggle_set_mask(0xFFFF, 0, 3), 0b110);
        assert_eq!(toggle_set_mask(0xFFFF, 2, 3), 0b011);
        assert_eq!(toggle_set_mask(0xFFFF, 3, 3), 0b111);
        assert_eq!(toggle_set_mask(0b111, 9, 10), 0b10_0000_0111);
        assert_eq!(toggle_set_mask(0xFFFF, 10, 10), 0b11_1111_1111);
        assert_eq!(toggle_set_mask(0xFFFF, 0, 0), 0);
        assert!(set_chip_done(0b101, 0));
        assert!(!set_chip_done(0b101, 1));
        assert!(set_chip_done(0b101, 2));
        assert!(!set_chip_done(0xFFFF, 10));
    }

    #[test]
    fn normalized_names_match_the_core_examples_and_select_by_day() {
        assert_eq!(
            normalize_exercise_name_ui("Press de banca con barra "),
            "press de banca con barra"
        );
        assert_eq!(
            normalize_exercise_name_ui("  press   de   banca con barra"),
            "press de banca con barra"
        );
        assert_eq!(normalize_exercise_name_ui("  SENTADILLA  "), "sentadilla");
        assert_eq!(
            normalize_exercise_name_ui("Elevación de talones"),
            "elevación de talones"
        );
        let entries = [
            (0u8, "press de banca con barra", Some(60.0)),
            (1u8, "sentadilla", None),
        ];
        assert_eq!(
            last_load_kg_for(&entries, 0, "  PRESS DE BANCA CON BARRA "),
            Some(60.0)
        );
        assert_eq!(
            last_load_kg_for(&entries, 0, "press   de banca con barra"),
            Some(60.0)
        );
        assert_eq!(last_load_kg_for(&entries, 1, "Sentadilla"), None);
        assert_eq!(last_load_kg_for(&entries, 2, "Press de banca con barra"), None);
        assert_eq!(last_load_kg_for(&entries, 0, "Remo"), None);
        assert_eq!(last_load_kg_for(&[], 0, "Remo"), None);
    }

    #[test]
    fn last_load_line_formats_spanish_kg_and_first_time() {
        assert_eq!(exercise_last_line(Some(62.5)), "Última vez: 62,5 kg");
        assert_eq!(exercise_last_line(Some(60.0)), "Última vez: 60 kg");
        assert_eq!(exercise_last_line(Some(0.0)), "Última vez: 0 kg");
        assert_eq!(exercise_last_line(None), "Primera vez");
        assert_eq!(exercise_last_line(Some(f64::NAN)), "Primera vez");
        assert_eq!(exercise_last_line(Some(-5.0)), "Primera vez");
        assert_eq!(exercise_last_line(Some(1000.01)), "Primera vez");
    }

    #[test]
    fn routine_stats_use_dashes_for_missing_or_hostile_values() {
        let full = routine_stats(Some("lose"), Some(88.7), Some(-0.5143));
        assert_eq!(full.goal, "Perder grasa");
        assert_eq!(full.weight, "88,7 kg");
        assert_eq!(full.pace, "−0,51 kg/sem");
        let missing = routine_stats(None, None, None);
        assert_eq!(missing.goal, "—");
        assert_eq!(missing.weight, "—");
        assert_eq!(missing.pace, "—");
        let known = routine_stats(Some("gain"), None, Some(0.0));
        assert_eq!(known.goal, "Ganar músculo");
        assert_eq!(known.weight, "—");
        assert_eq!(known.pace, "0 kg/sem");
        let hostile = routine_stats(Some("weird"), Some(f64::NAN), Some(f64::INFINITY));
        assert_eq!(hostile.goal, "—");
        assert_eq!(hostile.weight, "—");
        assert_eq!(hostile.pace, "—");
        let negative = routine_stats(Some("maintain"), Some(-5.0), Some(f64::NEG_INFINITY));
        assert_eq!(negative.goal, "Mantener");
        assert_eq!(negative.weight, "—");
        assert_eq!(negative.pace, "—");
    }

    #[test]
    fn segmented_preference_changes_trigger_pending_notice() {
        let base = RoutinePrefs::default();
        let generated = validate_routine_prefs(&base).unwrap();
        assert!(!routine_prefs_changed(&generated, &base));
        for days in 2..=6u8 {
            let changed = RoutinePrefs { days_per_week: days, ..base.clone() };
            if days != base.days_per_week {
                assert!(routine_prefs_changed(&generated, &changed), "days {days}");
            }
        }
        for minutes in [30u16, 45, 60, 75] {
            let changed = RoutinePrefs { session_minutes: minutes, ..base.clone() };
            if minutes != base.session_minutes {
                assert!(routine_prefs_changed(&generated, &changed), "minutes {minutes}");
            }
            assert!(validate_routine_prefs(&changed).is_ok());
        }
        assert_eq!(
            routine_log_error_message("  "),
            "No pude guardar el ejercicio. Inténtalo de nuevo."
        );
        assert_eq!(
            routine_log_error_message("Fecha inválida."),
            "No pude guardar el ejercicio: Fecha inválida."
        );
    }
    // ---------- barcode adversarial tests ----------

    #[test]
    fn barcode_validation_matches_core_rules_on_real_codes() {
        assert_eq!(validate_barcode_input("3017620422003"), Ok("3017620422003".into()));
        assert_eq!(validate_barcode_input("7702004003508"), Ok("7702004003508".into()));
        assert_eq!(
            validate_barcode_input("3017620422004"),
            Err(BARCODE_CHECK_ERROR)
        );
        assert_eq!(validate_barcode_input(" 3017-6204 22003 "), Ok("3017620422003".into()));
        // UPC-A is normalized to EAN-13 by prepending zero, like the core.
        assert_eq!(validate_barcode_input("036000291452"), Ok("0036000291452".into()));
        // Leading zeros are preserved, never parsed as an integer.
        assert_eq!(validate_barcode_input("0036000291452"), Ok("0036000291452".into()));
        assert_eq!(validate_barcode_input("96385074"), Ok("96385074".into()));
        assert_eq!(validate_barcode_input("03017620422003"), Ok("03017620422003".into()));
    }

    #[test]
    fn barcode_validation_rejects_hostile_input() {
        assert_eq!(validate_barcode_input("3017620422003\n"), Ok("3017620422003".into()));
        for bad in ["", "   ", "30176204220O3", "abc", "٣٠١٧٦٢٠٤٢٢٠٠٣", "3017620422003/"] {
            assert_eq!(validate_barcode_input(bad), Err(BARCODE_CHARS_ERROR), "{bad:?}");
        }
        for length_bad in ["1234567", "123456789", "12345678901", "123456789012345"] {
            assert_eq!(
                validate_barcode_input(length_bad),
                Err(BARCODE_LENGTH_ERROR),
                "{length_bad:?}"
            );
        }
        for bad_check in ["3017620422000", "7702004003500", "96385071", "036000291451"] {
            assert_eq!(validate_barcode_input(bad_check), Err(BARCODE_CHECK_ERROR), "{bad_check:?}");
        }
    }

    #[test]
    fn grams_and_macro_parsers_accept_only_plain_in_range_numbers() {
        assert_eq!(parse_bc_amount("62,5"), Ok(62.5));
        assert_eq!(parse_bc_amount("62.5"), Ok(62.5));
        assert_eq!(parse_bc_amount(" 30 "), Ok(30.0));
        assert_eq!(parse_bc_amount("5000"), Ok(5000.0));
        for bad in [
            "1e3", "-5", "  ", "", "abc", "0", "5000,01", "NaN", "inf", "Infinity", "62,5,1",
            ",5", "62,", "62.", ".5", "+0", "1_000",
        ] {
            assert_eq!(parse_bc_amount(bad), Err(BARCODE_AMOUNT_ERROR), "{bad:?}");
        }
    }

    #[test]
    fn manual_kcal_parser_checks_required_range_and_decimal() {
        assert_eq!(parse_manual_kcal_text("0"), Ok(0.0));
        assert_eq!(parse_manual_kcal_text("950"), Ok(950.0));
        assert_eq!(parse_manual_kcal_text("539,5"), Ok(539.5));
        assert_eq!(parse_manual_kcal_text(""), Err(MANUAL_KCAL_REQUIRED));
        assert_eq!(parse_manual_kcal_text("  "), Err(MANUAL_KCAL_REQUIRED));
        assert_eq!(parse_manual_kcal_text("abc"), Err(NUMBER_ERROR));
        assert_eq!(parse_manual_kcal_text("1e2"), Err(NUMBER_ERROR));
        assert_eq!(parse_manual_kcal_text("NaN"), Err(NUMBER_ERROR));
        assert_eq!(parse_manual_kcal_text("-1"), Err(MANUAL_KCAL_RANGE));
        assert_eq!(parse_manual_kcal_text("950,01"), Err(MANUAL_KCAL_RANGE));
        assert_eq!(parse_manual_kcal_text("1000"), Err(MANUAL_KCAL_RANGE));
    }

    #[test]
    fn manual_serving_and_macro_parsers_cover_optional_borders() {
        assert_eq!(parse_manual_serving_text(""), Ok(None));
        assert_eq!(parse_manual_serving_text("  "), Ok(None));
        assert_eq!(parse_manual_serving_text("0,5"), Ok(Some(0.5)));
        assert_eq!(parse_manual_serving_text("2000"), Ok(Some(2000.0)));
        for bad in ["0", "-5", "2000,01"] {
            assert_eq!(parse_manual_serving_text(bad), Err(MANUAL_SERVING_RANGE), "{bad:?}");
        }
        for bad in ["abc", "NaN", "inf"] {
            assert_eq!(parse_manual_serving_text(bad), Err(NUMBER_ERROR), "{bad:?}");
        }

        assert_eq!(parse_manual_macro_text(""), Ok(None));
        assert_eq!(parse_manual_macro_text("0"), Ok(Some(0.0)));
        assert_eq!(parse_manual_macro_text("100"), Ok(Some(100.0)));
        assert_eq!(parse_manual_macro_text("57,5"), Ok(Some(57.5)));
        for bad in ["-0,1", "100,01", "250"] {
            assert_eq!(parse_manual_macro_text(bad), Err(MANUAL_MACRO_RANGE), "{bad:?}");
        }
        for bad in ["abc", "NaN", "inf"] {
            assert_eq!(parse_manual_macro_text(bad), Err(NUMBER_ERROR), "{bad:?}");
        }
    }

    #[test]
    fn quantity_options_follow_available_data() {
        let full = quantity_options(Some(15.0), Some(400.0));
        assert_eq!(
            full.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(),
            vec!["1 porción · 15 g", "Otro", "Todo · 400 g"]
        );
        assert_eq!(
            full.iter().map(|o| o.choice).collect::<Vec<_>>(),
            vec![QuantityChoice::Serving, QuantityChoice::Other, QuantityChoice::Package]
        );
        assert_eq!(default_quantity(Some(15.0), Some(400.0)), (QuantityChoice::Serving, 15.0));

        let bare = quantity_options(None, None);
        assert_eq!(bare.len(), 1);
        assert_eq!(bare[0].choice, QuantityChoice::Other);
        assert_eq!(bare[0].grams, 100.0);
        assert_eq!(default_quantity(None, None), (QuantityChoice::Other, 100.0));

        let only_serving = quantity_options(Some(30.0), None);
        assert_eq!(only_serving.len(), 2);
        assert_eq!(default_quantity(Some(30.0), None), (QuantityChoice::Serving, 30.0));

        let only_package = quantity_options(None, Some(500.0));
        assert_eq!(only_package.len(), 2);
        assert_eq!(only_package[1].label, "Todo · 500 g");
        assert_eq!(default_quantity(None, Some(500.0)), (QuantityChoice::Other, 100.0));
    }

    #[test]
    fn quantity_options_discard_invalid_values_and_tolerate_serving_over_package() {
        for bad in [Some(0.0), Some(-5.0), Some(f64::NAN), Some(f64::INFINITY), Some(2000.01), None] {
            let options = quantity_options(bad, Some(500.0));
            assert!(!options.iter().any(|o| o.choice == QuantityChoice::Serving), "{bad:?}");
            assert_eq!(default_quantity(bad, Some(500.0)), (QuantityChoice::Other, 100.0));
        }
        for bad in [Some(0.0), Some(-5.0), Some(f64::NAN), Some(f64::INFINITY), Some(100_000.01), None] {
            let options = quantity_options(Some(30.0), bad);
            assert!(!options.iter().any(|o| o.choice == QuantityChoice::Package), "{bad:?}");
            assert_eq!(product_grams_note(bad), None);
        }
        let odd = quantity_options(Some(500.0), Some(400.0));
        assert_eq!(odd.len(), 3);
        assert_eq!(default_quantity(Some(500.0), Some(400.0)), (QuantityChoice::Serving, 500.0));
        assert_eq!(product_grams_note(Some(400.0)).as_deref(), Some("de 400 g del envase"));
    }

    #[test]
    fn product_scaling_matches_food_item_with_grams_at_edges() {
        let nutella = n(539.0, 6.3, 57.5, 30.9);
        let one_g = scaled_product_nutrients(nutella, 1.0);
        assert!((one_g.kcal - 5.39).abs() < 1e-9);
        assert!((one_g.protein_g - 0.063).abs() < 1e-9);
        assert!((one_g.carbs_g - 0.575).abs() < 1e-9);
        assert!((one_g.fat_g - 0.309).abs() < 1e-9);

        let five_kg = scaled_product_nutrients(nutella, 5000.0);
        assert!((five_kg.kcal - 26_950.0).abs() < 1e-9);
        assert!((five_kg.fat_g - 1545.0).abs() < 1e-9);

        let no_macros = scaled_product_nutrients(n(200.0, 0.0, 0.0, 0.0), 250.0);
        assert_eq!(no_macros.kcal, 500.0);
        assert_eq!(no_macros.protein_g, 0.0);
        assert_eq!(no_macros.carbs_g, 0.0);
        assert_eq!(no_macros.fat_g, 0.0);

        for bad in [-5.0, f64::NAN, f64::NEG_INFINITY] {
            let zero = scaled_product_nutrients(nutella, bad);
            assert!(zero.kcal.is_finite());
            assert_eq!(zero.kcal, 0.0);
        }
    }

    #[test]
    fn remaining_balance_can_go_negative_and_formats_with_minus() {
        assert_eq!(product_after_kcal(135.0, 162.0), -27.0);
        assert_eq!(fmt_number(product_after_kcal(135.0, 162.0)), "−27");
        assert_eq!(product_after_kcal(1000.0, 1000.0), 0.0);
        assert_eq!(fmt_number(product_after_kcal(1000.0, 1000.0)), "0");
    }

    #[test]
    fn product_food_name_combines_and_sanitizes_name_and_brand() {
        assert_eq!(product_food_name("Nutella", Some("Ferrero")), "Nutella (Ferrero)");
        assert_eq!(product_food_name("  Nutella  ", Some("  Ferrero ")), "Nutella (Ferrero)");
        assert_eq!(product_food_name("Nutella", Some("   ")), "Nutella");
        assert_eq!(product_food_name("Nutella", Some("")), "Nutella");
        assert_eq!(product_food_name("Nutella", None), "Nutella");
        assert_eq!(product_food_name("  ", Some("Marca")), "Marca");
        assert_eq!(product_food_name("  ", None), "");
        assert_eq!(
            product_food_name("Club\nColombia", Some("Bavaria\u{0007}")),
            "ClubColombia (Bavaria)"
        );
        let long_brand = "M".repeat(500);
        let combined = product_food_name("Nombre", Some(&long_brand));
        assert!(combined.starts_with("Nombre (MMMM"));
        assert!(combined.chars().count() <= MANUAL_NAME_MAX_CHARS + 3 + MANUAL_NAME_MAX_CHARS);
        assert!(!combined.chars().any(char::is_control));
    }

    #[test]
    fn per100_copy_formats_spanish_decimals() {
        let nutella = n(539.0, 6.3, 57.5, 30.9);
        assert_eq!(product_per100_kcal(&nutella), "539");
        assert_eq!(product_per100_macros(&nutella), "P 6,3 · C 57,5 · G 30,9 g");
        let zeros = n(0.0, 0.0, 0.0, 0.0);
        assert_eq!(product_per100_kcal(&zeros), "0");
        assert_eq!(product_per100_macros(&zeros), "P 0 · C 0 · G 0 g");
    }

    #[test]
    fn product_origin_line_handles_source_and_stale_copy() {
        assert_eq!(product_origin_line("web", false), PRODUCT_OFF_FOOTER);
        assert_eq!(product_origin_line("cache", false), PRODUCT_OFF_FOOTER);
        assert_eq!(
            product_origin_line("web", true),
            format!("{PRODUCT_OFF_FOOTER} {PRODUCT_STALE_SUFFIX}")
        );
        assert_eq!(product_origin_line("custom", false), PRODUCT_SAVED_BY_YOU);
        assert_eq!(
            product_origin_line("custom", true),
            format!("{PRODUCT_SAVED_BY_YOU} {PRODUCT_STALE_SUFFIX}")
        );
    }

    #[test]
    fn manual_form_validates_each_border_with_spanish_messages() {
        let base = ManualFormValues {
            name: "Club Colombia".into(),
            kcal: "0".into(),
            ..Default::default()
        };
        let ok = validate_manual_product(&base).unwrap();
        assert_eq!(ok.name, "Club Colombia");
        assert_eq!(ok.kcal, 0.0);
        assert_eq!(ok.serving_g, None);
        assert_eq!(ok.protein_g, None);
        assert_eq!(ok.carbs_g, None);
        assert_eq!(ok.fat_g, None);

        let full = ManualFormValues {
            name: " Nutella ".into(),
            kcal: "539,5".into(),
            serving: "15".into(),
            protein: "6,3".into(),
            carbs: "57,5".into(),
            fat: "30,9".into(),
        };
        let ok = validate_manual_product(&full).unwrap();
        assert_eq!(ok.name, "Nutella");
        assert_eq!(ok.kcal, 539.5);
        assert_eq!(ok.serving_g, Some(15.0));
        assert_eq!(ok.protein_g, Some(6.3));
        assert_eq!(ok.carbs_g, Some(57.5));
        assert_eq!(ok.fat_g, Some(30.9));

        let assert_err = |values: ManualFormValues, field: ManualField, message: &str| {
            let errors = validate_manual_product(&values).unwrap_err();
            assert_eq!(manual_field_error(&errors, field).as_deref(), Some(message));
        };
        assert_err(
            ManualFormValues { name: "  ".into(), kcal: "10".into(), ..Default::default() },
            ManualField::Name,
            MANUAL_NAME_EMPTY,
        );
        let long_name = "A".repeat(201);
        assert_err(
            ManualFormValues { name: long_name, kcal: "10".into(), ..Default::default() },
            ManualField::Name,
            MANUAL_NAME_LONG,
        );
        let exactly_200 = "A".repeat(200);
        assert!(validate_manual_product(&ManualFormValues {
            name: exactly_200,
            kcal: "10".into(),
            ..Default::default()
        })
        .is_ok());
        assert_err(
            ManualFormValues { name: "A\u{0000}B".into(), kcal: "10".into(), ..Default::default() },
            ManualField::Name,
            MANUAL_NAME_CONTROL,
        );
        assert_err(
            ManualFormValues { name: "Club".into(), ..Default::default() },
            ManualField::Kcal,
            MANUAL_KCAL_REQUIRED,
        );
        for (kcal, expected) in [
            ("abc", NUMBER_ERROR),
            ("1e2", NUMBER_ERROR),
            ("-1", MANUAL_KCAL_RANGE),
            ("950,01", MANUAL_KCAL_RANGE),
            ("NaN", NUMBER_ERROR),
        ] {
            assert_err(
                ManualFormValues { name: "Club".into(), kcal: kcal.into(), ..Default::default() },
                ManualField::Kcal,
                expected,
            );
        }
        for (serving, expected) in [
            ("0", MANUAL_SERVING_RANGE),
            ("-5", MANUAL_SERVING_RANGE),
            ("2000,01", MANUAL_SERVING_RANGE),
            ("abc", NUMBER_ERROR),
        ] {
            assert_err(
                ManualFormValues {
                    name: "Club".into(),
                    kcal: "10".into(),
                    serving: serving.into(),
                    ..Default::default()
                },
                ManualField::Serving,
                expected,
            );
        }
        for (protein, expected) in [
            ("-1", MANUAL_MACRO_RANGE),
            ("100,01", MANUAL_MACRO_RANGE),
            ("abc", NUMBER_ERROR),
        ] {
            assert_err(
                ManualFormValues {
                    name: "Club".into(),
                    kcal: "10".into(),
                    protein: protein.into(),
                    ..Default::default()
                },
                ManualField::Protein,
                expected,
            );
        }
        let all_bad = ManualFormValues {
            name: "".into(),
            kcal: "abc".into(),
            serving: "-1".into(),
            protein: "-2".into(),
            carbs: "101".into(),
            fat: "x".into(),
        };
        let errors = validate_manual_product(&all_bad).unwrap_err();
        assert_eq!(errors.len(), 6);
        assert_eq!(manual_field_error(&errors, ManualField::Fat).as_deref(), Some(NUMBER_ERROR));
    }

    #[test]
    fn backend_errors_map_to_spanish_copy() {
        assert_eq!(decode_error_message("noBarcode", "x"), BARCODE_DECODE_NO_BARCODE);
        for kind in ["invalidImage", "tooLarge", "invalidBarcode", "badResponse", "weird"] {
            let msg = decode_error_message(kind, "detail");
            assert!(!msg.trim().is_empty(), "{kind}");
            assert!(msg.contains("foto") || msg.contains("código"), "{kind}: {msg}");
        }
        let missing = label_error_copy("missingKey");
        assert!(missing.show_settings);
        assert_eq!(missing.title, "Falta tu clave de Gemini");
        let network = label_error_copy("network");
        assert!(!network.show_settings);
        assert_eq!(network.title, "Sin conexión");
        let api = label_error_copy("api");
        assert!(api.show_settings);
        let bad = label_error_copy("badResponse");
        assert_eq!(bad.title, "No pude leer la etiqueta");
        assert!(!bad.show_settings);
        assert_eq!(
            lookup_error_message("  "),
            "No pude consultar el producto. Revisa tu conexión e inténtalo de nuevo."
        );
        assert_eq!(
            lookup_error_message(" La consulta del producto tardó demasiado. "),
            "La consulta del producto tardó demasiado."
        );
        assert_eq!(
            barcode_save_error_message(""),
            "No pude guardar el producto. Inténtalo de nuevo."
        );
        assert_eq!(barcode_save_error_message(" Error del servidor "), "Error del servidor");
        assert_eq!(
            barcode_delete_error_message(" "),
            "No pude borrar el producto. Inténtalo de nuevo."
        );
        assert_eq!(barcode_delete_error_message("falló"), "falló");
    }

    #[test]
    fn busy_state_blocks_double_submission_and_label_flags_missing_table() {
        assert!(can_start_barcode_action(false));
        assert!(!can_start_barcode_action(true));
        assert!(label_is_incomplete(false));
        assert!(!label_is_incomplete(true));
    }

    // ---------- live scanner adversarial tests (S11 / T30) ----------

    #[test]
    fn scanner_accepts_only_legal_transitions() {
        use ScannerEvent as Ev;
        use ScannerState as St;
        assert_eq!(scanner_step(St::Idle, Ev::Start), Some(St::Requesting));
        assert_eq!(scanner_step(St::Requesting, Ev::StreamReady), Some(St::Live));
        assert_eq!(scanner_step(St::Live, Ev::Detected), Some(St::Detected));
        assert_eq!(
            scanner_step(St::Requesting, Ev::StreamFailed(ScannerFailReason::Denied)),
            Some(St::Failed(ScannerFailReason::Denied))
        );
        assert_eq!(
            scanner_step(St::Live, Ev::StreamFailed(ScannerFailReason::NoCamera)),
            Some(St::Failed(ScannerFailReason::NoCamera))
        );
        assert_eq!(scanner_step(St::Live, Ev::Stop), Some(St::Idle));
        assert_eq!(scanner_step(St::Requesting, Ev::Stop), Some(St::Idle));
        assert_eq!(scanner_step(St::Detected, Ev::Stop), Some(St::Idle));
        assert_eq!(scanner_step(St::Detected, Ev::Start), Some(St::Requesting));
        assert_eq!(
            scanner_step(St::Failed(ScannerFailReason::Timeout), Ev::Start),
            Some(St::Requesting)
        );
    }

    #[test]
    fn scanner_ignores_invalid_events_and_double_start() {
        use ScannerEvent as Ev;
        use ScannerState as St;
        let failed = St::Failed(ScannerFailReason::Unsupported);
        // Un stream que llega tarde no revive una máquina detenida o fallida.
        assert_eq!(scanner_step(St::Idle, Ev::StreamReady), None);
        assert_eq!(scanner_step(St::Idle, Ev::Detected), None);
        assert_eq!(
            scanner_step(St::Idle, Ev::StreamFailed(ScannerFailReason::Unknown)),
            None
        );
        assert_eq!(scanner_step(St::Idle, Ev::Stop), None);
        assert_eq!(scanner_step(failed, Ev::StreamReady), None);
        assert_eq!(scanner_step(failed, Ev::Detected), None);
        assert_eq!(scanner_step(failed, Ev::Stop), Some(St::Idle));
        // Doble inicio / inicio mientras vive: no debe abrir un segundo stream.
        assert_eq!(scanner_step(St::Requesting, Ev::Start), None);
        assert_eq!(scanner_step(St::Live, Ev::Start), None);
        assert_eq!(scanner_step(St::Detected, Ev::StreamReady), None);
        assert_eq!(scanner_step(St::Detected, Ev::Detected), None);
        assert_eq!(
            scanner_step(St::Detected, Ev::StreamFailed(ScannerFailReason::Unknown)),
            None
        );
        // Detección después de cancelar o mientras se solicita cámara.
        assert_eq!(scanner_step(St::Requesting, Ev::Detected), None);
        assert_eq!(scanner_step(failed, Ev::Detected), None);
        // Fallar dos veces no cambia la razón ni se acepta StreamReady en vivo.
        assert_eq!(scanner_step(St::Live, Ev::StreamReady), None);
        assert_eq!(
            scanner_step(failed, Ev::StreamFailed(ScannerFailReason::Timeout)),
            None
        );
    }

    #[test]
    fn scanner_hint_matches_camera_liveness() {
        use ScannerState as St;
        assert_eq!(scan_hint(St::Live), SCAN_HINT_LIVE);
        assert_eq!(scan_hint(St::Live), "Apunta al código de barras del producto");
        for state in [
            St::Idle,
            St::Requesting,
            St::Detected,
            St::Failed(ScannerFailReason::Denied),
            St::Failed(ScannerFailReason::Unknown),
        ] {
            assert_ne!(scan_hint(state), SCAN_HINT_LIVE);
        }
        assert_eq!(scan_hint(St::Requesting), SCAN_HINT_REQUESTING);
        assert_eq!(scan_hint(St::Idle), "Apunta al código y toma la foto");
        assert_eq!(scan_hint(St::Detected), SCAN_HINT_STATIC);
        assert_eq!(scan_hint(St::Failed(ScannerFailReason::Timeout)), SCAN_HINT_STATIC);
    }

    #[test]
    fn frame_gate_requires_live_idle_slot_and_interval() {
        use ScannerState as St;
        // Solo en vivo.
        assert!(!can_send_frame(St::Idle, false, None, 0));
        assert!(!can_send_frame(St::Requesting, false, None, 10_000));
        assert!(!can_send_frame(St::Detected, false, None, 10_000));
        assert!(!can_send_frame(St::Failed(ScannerFailReason::Denied), false, None, 10_000));
        // Primero siempre (en vivo) sin cuadro en vuelo.
        assert!(can_send_frame(St::Live, false, None, 0));
        assert!(!can_send_frame(St::Live, true, None, 0));
        // Un cuadro en vuelo bloquea aunque haya pasado el intervalo.
        assert!(!can_send_frame(St::Live, true, Some(1_000), 50_000));
        // Intervalo mínimo ~2/s.
        assert!(!can_send_frame(St::Live, false, Some(1_000), 1_000));
        assert!(!can_send_frame(St::Live, false, Some(1_000), 1_499));
        assert!(can_send_frame(St::Live, false, Some(1_000), 1_500));
        assert!(can_send_frame(St::Live, false, Some(1_000), 1_501));
        // Reloj hacia atrás: no se queda bloqueado para siempre.
        assert!(can_send_frame(St::Live, false, Some(5_000), 4_000));
        assert!(can_send_frame(St::Live, false, Some(5_000), 0));
        // Nunca satura ni entra en pánico con extremos.
        assert!(can_send_frame(St::Live, false, Some(u64::MAX), 0));
        assert!(can_send_frame(St::Live, false, Some(0), u64::MAX));
    }

    #[test]
    fn detection_method_requires_detector_and_all_formats() {
        let all: Vec<String> = ["ean_13", "ean_8", "upc_a", "upc_e", "code_128"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(barcode_detector_usable(true, &all));
        assert_eq!(choose_detect_method(true, &all), DetectMethod::BarcodeDetector);
        // Sin API o sin alguno de los formatos obligatorios: se cae a cuadros.
        assert_eq!(choose_detect_method(false, &all), DetectMethod::FrameUpload);
        for missing in ["ean_13", "ean_8", "upc_a", "upc_e"] {
            let partial: Vec<String> = all
                .iter()
                .filter(|f| f.as_str() != missing)
                .cloned()
                .collect();
            assert!(!barcode_detector_usable(true, &partial), "falta {missing}");
            assert_eq!(choose_detect_method(true, &partial), DetectMethod::FrameUpload);
        }
        assert_eq!(choose_detect_method(true, &[]), DetectMethod::FrameUpload);
        assert_eq!(choose_detect_method(false, &[]), DetectMethod::FrameUpload);
        // Una API hostil con mayúsculas o basura no habilita el detector nativo.
        let hostile: Vec<String> = vec!["EAN_13".into(), "ean_8".into(), "upc_a".into(), "upc_e".into()];
        assert_eq!(choose_detect_method(true, &hostile), DetectMethod::FrameUpload);
    }

    #[test]
    fn failure_copy_covers_each_reason_and_unknown() {
        let cases = [
            (ScannerFailReason::Denied, "permiso"),
            (ScannerFailReason::NoCamera, "cámara"),
            (ScannerFailReason::Timeout, "tardó"),
            (ScannerFailReason::Unsupported, "disponible"),
            (ScannerFailReason::Unknown, "No pude abrir la cámara en vivo"),
        ];
        for (reason, needle) in cases {
            let msg = scanner_failure_message(reason);
            assert!(msg.contains(needle), "{reason:?}: {msg}");
            assert!(msg.contains("Usa la foto del código."), "{reason:?}: {msg}");
        }
        assert_eq!(
            scanner_failure_message(ScannerFailReason::Unknown),
            "No pude abrir la cámara en vivo. Usa la foto del código."
        );
    }

    #[test]
    fn error_classification_maps_known_and_hostile_names() {
        assert_eq!(classify_scan_error("NotAllowedError", ""), ScannerFailReason::Denied);
        assert_eq!(classify_scan_error(" PermissionDeniedError ", ""), ScannerFailReason::Denied);
        assert_eq!(classify_scan_error("NotFoundError", ""), ScannerFailReason::NoCamera);
        assert_eq!(classify_scan_error("DevicesNotFoundError", ""), ScannerFailReason::NoCamera);
        assert_eq!(classify_scan_error("OverconstrainedError", ""), ScannerFailReason::NoCamera);
        assert_eq!(classify_scan_error("NotSupportedError", ""), ScannerFailReason::Unsupported);
        assert_eq!(classify_scan_error("TimeoutError", ""), ScannerFailReason::Timeout);
        // Nombres desconocidos o vacíos caen a Unknown; el mensaje puede orientar.
        assert_eq!(classify_scan_error("", ""), ScannerFailReason::Unknown);
        assert_eq!(classify_scan_error("WeirdError", "algo raro"), ScannerFailReason::Unknown);
        assert_eq!(classify_scan_error("???", "!!!"), ScannerFailReason::Unknown);
        assert_eq!(classify_scan_error("Other", "Permission denied"), ScannerFailReason::Denied);
        assert_eq!(classify_scan_error("Other", "Requested device not found"), ScannerFailReason::NoCamera);
        assert_eq!(classify_scan_error("Other", "Operation timed out"), ScannerFailReason::Timeout);
        assert_eq!(classify_scan_error("Other", "not supported"), ScannerFailReason::Unsupported);
    }

    #[test]
    fn scanned_codes_ignore_invalid_and_repeated_codes() {
        // Válido EAN-13 (Nutella) y UPC-A que se normaliza a EAN-13 con 0.
        assert_eq!(
            accept_scanned_code(None, "3017620422003"),
            ScanCodeOutcome::Accept("3017620422003".into())
        );
        assert_eq!(
            accept_scanned_code(None, " 3017-6204 22003 "),
            ScanCodeOutcome::Accept("3017620422003".into())
        );
        assert_eq!(
            accept_scanned_code(None, "036000291452"),
            ScanCodeOutcome::Accept("0036000291452".into())
        );
        // El mismo código dos veces seguidas: la segunda no se reenvía.
        assert_eq!(
            accept_scanned_code(Some("3017620422003"), "3017620422003"),
            ScanCodeOutcome::IgnoreDuplicate
        );
        assert_eq!(
            accept_scanned_code(Some("0036000291452"), "036000291452"),
            ScanCodeOutcome::IgnoreDuplicate
        );
        // Otro código válido distinto sí entra.
        assert_eq!(
            accept_scanned_code(Some("3017620422003"), "7702004003508"),
            ScanCodeOutcome::Accept("7702004003508".into())
        );
        // Inválidos: vacío, dígito verificador mal, longitud rara, basura.
        for bad in [
            "",
            "   ",
            "3017620422004",
            "301762042200",
            "30176204220031",
            "1234567",
            "123456789",
            "036000291453",
            "abc",
            "3017O20422003",
            "3017620422003\0",
        ] {
            assert_eq!(
                accept_scanned_code(Some("3017620422003"), bad),
                ScanCodeOutcome::IgnoreInvalid,
                "{bad:?}"
            );
            assert_eq!(accept_scanned_code(None, bad), ScanCodeOutcome::IgnoreInvalid, "{bad:?}");
        }
    }

    #[test]
    fn product_names_of_all_supported_lengths_are_kept_without_unsafe_characters() {
        assert_eq!(product_food_name("A", None), "A");
        let n120 = "B".repeat(120);
        assert_eq!(product_food_name(&n120, None), n120);
        let n200 = "C".repeat(200);
        assert_eq!(product_food_name(&n200, None), n200);
        let n201 = "D".repeat(201);
        assert_eq!(product_food_name(&n201, None), "D".repeat(200));

        assert_eq!(
            product_food_name("Nombre\ncon\tsaltos", None),
            "Nombreconsaltos"
        );
        let word = "E".repeat(150);
        assert_eq!(product_food_name(&word, None), word);
        let emoji = "🍫🥛".repeat(60);
        assert_eq!(product_food_name(&emoji, None), emoji);
        assert_eq!(emoji.chars().count(), 120);
        assert!(!product_food_name("Malo\u{0000}Nombre", None).contains('\u{0000}'));
    }

    #[test]
    fn manual_name_form_accepts_up_to_200_and_rejects_201_and_controls() {
        for valid in ["A", &"B".repeat(120), &"C".repeat(200), "🍫🥛"] {
            let values = ManualFormValues {
                name: valid.into(),
                kcal: "10".into(),
                ..Default::default()
            };
            assert!(validate_manual_product(&values).is_ok(), "{valid:?} should pass");
        }
        for (invalid, expected) in [
            ("D".repeat(201), MANUAL_NAME_LONG),
            ("A\nB".into(), MANUAL_NAME_CONTROL),
            ("A\u{0007}B".into(), MANUAL_NAME_CONTROL),
        ] {
            let values = ManualFormValues {
                name: invalid,
                kcal: "10".into(),
                ..Default::default()
            };
            let errors = validate_manual_product(&values).unwrap_err();
            assert!(
                errors.iter().any(|(field, msg)| *field == ManualField::Name && msg == expected),
                "expected {expected:?}"
            );
        }
    }

}
