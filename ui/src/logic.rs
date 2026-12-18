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
}
