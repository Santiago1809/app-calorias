//! Pure presentation logic for sôma (formatting, screen state, draft scaling).
//! Kept free of wasm/DOM so it can be tested on the host.

use serde::{Deserialize, Serialize};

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
    fmt_number(kcal.abs())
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
            Some(
                "Meta ajustada al límite de déficit del 25 % del gasto diario o 1 % del peso por semana."
                    .into(),
            )
        }
    } else {
        None
    }
}

/// Text under the observed expenditure row: window length and confidence in percent.
pub fn adaptive_basis_line(days: u32, confidence: f64) -> String {
    let pct = if confidence.is_finite() {
        (confidence.clamp(0.0, 1.0) * 100.0).round() as u32
    } else {
        0
    };
    format!("Basado en tus últimos {} días · confianza {} %", days, pct)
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

pub const BIRTH_DATE_EMPTY_ERROR: &str = "Escribe tu fecha de nacimiento.";
pub const BIRTH_DATE_INVALID_ERROR: &str = "Escribe una fecha de nacimiento válida.";
pub const BIRTH_DATE_FUTURE_ERROR: &str = "La fecha de nacimiento no puede estar en el futuro.";
pub const BIRTH_DATE_AGE_ERROR: &str = "La edad debe estar entre 13 y 100 años.";

fn month_days(year: i32, month: u32) -> u32 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    }
}

/// Allowed birth-date range `(min, max)` for the core's 13..=100 age rule at `today`.
pub fn birth_date_bounds(today: &str) -> Option<(String, String)> {
    let (ty, tm, td) = parse_valid_ymd(today)?;
    let min_year = ty - 101;
    let max_year = ty - 13;
    if min_year < 1 || max_year < 1 {
        return None;
    }
    let min_day = td.min(month_days(min_year, tm));
    let (mut min_y, mut min_m, mut min_d) = (min_year, tm, min_day);
    if min_d < month_days(min_y, min_m) {
        min_d += 1;
    } else {
        min_d = 1;
        if min_m == 12 {
            min_m = 1;
            min_y += 1;
        } else {
            min_m += 1;
        }
    }
    let max_day = td.min(month_days(max_year, tm));
    Some((
        format_ymd(min_y, min_m, min_d),
        format_ymd(max_year, tm, max_day),
    ))
}

/// Validates a birth date against the core's 13..=100 age rule and clear Spanish copy.
pub fn validate_birth_date(text: &str, today: &str) -> Result<(), &'static str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(BIRTH_DATE_EMPTY_ERROR);
    }
    let Some((by, bm, bd)) = parse_valid_ymd(trimmed) else {
        return Err(BIRTH_DATE_INVALID_ERROR);
    };
    let Some((ty, tm, td)) = parse_valid_ymd(today) else {
        return Err(BIRTH_DATE_INVALID_ERROR);
    };
    if (by, bm, bd) > (ty, tm, td) {
        return Err(BIRTH_DATE_FUTURE_ERROR);
    }
    let mut age = ty - by;
    if (tm, td) < (bm, bd) {
        age -= 1;
    }
    if !(13..=100).contains(&age) {
        return Err(BIRTH_DATE_AGE_ERROR);
    }
    Ok(())
}

/// Help copy under the pace control, adapting to the goal and selected pace.
pub fn pace_help(goal: &str, pace: f64) -> String {
    match goal {
        "maintain" => "Para mantener tu peso no necesitas elegir un ritmo.".into(),
        "gain" => format!(
            "Subir cerca de {} kg por semana (unos {} kg al mes).",
            fmt_decimal(pace, 2),
            fmt_decimal(pace * 4.0, 2)
        ),
        _ => format!(
            "Bajar cerca de {} kg por semana (unos {} kg al mes).",
            fmt_decimal(pace, 2),
            fmt_decimal(pace * 4.0, 2)
        ),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoodSource {
    Researched { title: String, url: String },
    Estimated,
}

pub fn source_chip_label(source: &FoodSource) -> &'static str {
    match source {
        FoodSource::Researched { .. } => "Investigado",
        FoodSource::Estimated => "Estimado",
    }
}

pub fn is_http_source_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 2048
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return false;
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"));
    match rest {
        Some(rest) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            !host.is_empty() && !host.starts_with('.')
        }
        None => false,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DraftItem {
    pub name: String,
    pub base_grams: f64,
    pub base_nutrients: Nutrients,
    pub grams_text: String,
    pub unit: UnitKind,
    pub source: Option<FoodSource>,
}

impl DraftItem {
    pub fn with_unit(
        name: impl Into<String>,
        grams: f64,
        unit: UnitKind,
        nutrients: Nutrients,
    ) -> Self {
        Self {
            name: name.into(),
            base_grams: grams,
            base_nutrients: nutrients,
            grams_text: fmt_plain(grams),
            unit,
            source: None,
        }
    }

    pub fn with_source(mut self, source: Option<FoodSource>) -> Self {
        self.source = source;
        self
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

/// Appends incoming items at the end of the draft, preserving every earlier
/// item and its edited amount text (S40 a).
pub fn append_draft_items(existing: &[DraftItem], incoming: Vec<DraftItem>) -> Vec<DraftItem> {
    let mut merged = existing.to_vec();
    merged.extend(incoming);
    merged
}

/// Removes one item from a meal draft. The last item is never removable and
/// out-of-range indexes are ignored (S40 f).
pub fn remove_draft_item(items: &mut Vec<DraftItem>, index: usize) -> bool {
    if items.len() <= 1 || index >= items.len() {
        return false;
    }
    items.remove(index);
    true
}

/// Keeps the first non-empty value (S40 e).
pub fn first_photo(current: Option<&str>, candidate: Option<&str>) -> Option<String> {
    if let Some(current) = current.filter(|value| !value.trim().is_empty()) {
        return Some(current.to_string());
    }
    candidate
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
}

/// One saved meal photo: a user's photo beats a product picture, and the first
/// value within each kind wins (S40 e).
pub fn choose_meal_photo(user_photo: Option<&str>, product_photo: Option<&str>) -> Option<String> {
    first_photo(None, user_photo).or_else(|| first_photo(None, product_photo))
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
        "Los valores modificados (en naranja) son tus correcciones; se aplican al guardar."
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

pub const GEMINI_OVERLOADED_TITLE: &str = "Gemini está saturado en este momento.";
pub const GEMINI_OVERLOADED_BODY: &str = "Reintenta en unos minutos.";
pub const GEMINI_OVERLOADED_MESSAGE: &str =
    "Gemini está saturado en este momento. Reintenta en unos minutos.";

pub fn gemini_error_overloaded(message: &str) -> bool {
    let trimmed = message.trim();
    let status = trimmed
        .strip_prefix("HTTP ")
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|digits| digits.parse::<u16>().ok());
    matches!(status, Some(429 | 500 | 502 | 503 | 504))
        || trimmed.contains(GEMINI_OVERLOADED_TITLE)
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

pub fn error_copy_for(kind: &str, is_text: bool, message: &str) -> ErrorCopy {
    if kind == "api" && gemini_error_overloaded(message) {
        ErrorCopy {
            icon: "#i-alert",
            title: GEMINI_OVERLOADED_TITLE,
            body: GEMINI_OVERLOADED_BODY,
        }
    } else {
        error_copy(kind, is_text)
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
    let normalized = notes
        .map(|text| {
            text.replace("\r\n", "\n")
                .replace('\r', "\n")
                .split('\n')
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let has_lines = normalized.contains('\n');
    let base = if normalized.is_empty() {
        UPDATE_FALLBACK_BODY.to_string()
    } else {
        let mut chars: String = normalized.chars().take(280).collect();
        let truncated = normalized.chars().count() > 280;
        if truncated {
            while chars.ends_with('\n') {
                chars.pop();
            }
            chars.push('…');
        }
        let last = chars.chars().last();
        if !matches!(last, Some('.') | Some('!') | Some('?') | Some('…')) {
            chars.push('.');
        }
        chars
    };
    match format_update_size(size_bytes) {
        Some(size) if has_lines => format!("{base}\n{size}."),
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
    pub machines: Vec<String>,
}

impl Default for RoutinePrefs {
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

pub const ROUTINE_DURATION_PRESETS: [u16; 4] = [30, 45, 60, 75];
pub const ROUTINE_MINUTES_MIN: u16 = 30;
pub const ROUTINE_MINUTES_MAX: u16 = 180;
pub const ROUTINE_CUSTOM_DURATION_ERROR: &str = "Escribe entre 30 y 180 minutos.";
pub const MACHINE_MAX_COUNT: usize = 40;
pub const MACHINE_MAX_CHARS: usize = 80;
pub const MACHINE_MAX_PHOTOS: usize = 6;
pub const MACHINE_ANALYZING_LABEL: &str = "Identificando máquinas…";
pub const MACHINE_HELP: &str =
    "Opcional. Toma fotos de las máquinas y la rutina usará solo esas.";
pub const MACHINE_EMPTY_RESULT: &str =
    "No reconocimos máquinas en esas fotos. Prueba con más luz o escríbelas a mano.";

/// Trims, collapses inner whitespace, drops blanks and dedupes case-insensitively keeping order.
pub fn normalize_machine_names(machines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for raw in machines {
        let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            continue;
        }
        let key = name.to_lowercase();
        if seen.iter().any(|existing| existing == &key) {
            continue;
        }
        seen.push(key);
        out.push(name);
    }
    out
}

/// Appends recognized machines to the current list without replacing or duplicating entries.
pub fn merge_machine_names(existing: &[String], found: &[String]) -> Vec<String> {
    let mut out = normalize_machine_names(existing);
    for name in normalize_machine_names(found) {
        let key = name.to_lowercase();
        if out.iter().any(|entry| entry.to_lowercase() == key) {
            continue;
        }
        if out.len() >= MACHINE_MAX_COUNT {
            break;
        }
        out.push(name);
    }
    out
}

pub fn machine_found_status(count: usize) -> String {
    if count == 1 {
        "Encontramos 1 máquina. Revisa la lista antes de crear la rutina.".into()
    } else {
        format!("Encontramos {count} máquinas. Revisa la lista antes de crear la rutina.")
    }
}

pub fn machine_batch_note(chosen: usize) -> Option<String> {
    (chosen > MACHINE_MAX_PHOTOS).then(|| "Solo usamos las primeras 6 fotos.".into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineDurationForm {
    pub custom: bool,
    pub minutes: u16,
    pub text: String,
}

impl Default for RoutineDurationForm {
    fn default() -> Self {
        routine_duration_from_saved(60)
    }
}

pub fn routine_duration_is_preset(minutes: u16) -> bool {
    ROUTINE_DURATION_PRESETS.contains(&minutes)
}

pub fn routine_duration_from_saved(minutes: u16) -> RoutineDurationForm {
    RoutineDurationForm {
        custom: !routine_duration_is_preset(minutes),
        minutes,
        text: minutes.to_string(),
    }
}

pub fn routine_duration_select_preset(minutes: u16) -> RoutineDurationForm {
    RoutineDurationForm {
        custom: false,
        minutes,
        text: minutes.to_string(),
    }
}

pub fn routine_duration_select_custom(current: &RoutineDurationForm) -> RoutineDurationForm {
    if current.custom {
        current.clone()
    } else {
        RoutineDurationForm {
            custom: true,
            minutes: current.minutes,
            text: current.minutes.to_string(),
        }
    }
}

pub fn routine_duration_edit_text(current: &RoutineDurationForm, text: String) -> RoutineDurationForm {
    let minutes = parse_routine_minutes(&text).unwrap_or(current.minutes);
    RoutineDurationForm {
        custom: true,
        minutes,
        text,
    }
}

pub fn parse_routine_minutes(text: &str) -> Result<u16, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ROUTINE_CUSTOM_DURATION_ERROR.into());
    }
    let minutes: u16 = trimmed
        .parse()
        .map_err(|_| ROUTINE_CUSTOM_DURATION_ERROR.to_string())?;
    if !(ROUTINE_MINUTES_MIN..=ROUTINE_MINUTES_MAX).contains(&minutes) {
        return Err(ROUTINE_CUSTOM_DURATION_ERROR.into());
    }
    Ok(minutes)
}

pub fn routine_duration_changed(saved_minutes: u16, current: &RoutineDurationForm) -> bool {
    let saved = routine_duration_from_saved(saved_minutes);
    saved.custom != current.custom
        || saved.minutes != current.minutes
        || saved.text != current.text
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

// ---------------------------------------------------------------------------
// S34: export/import copy presentation helpers
// ---------------------------------------------------------------------------

fn es_count(n: u64, singular: &str, plural: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{} {plural}", fmt_number(n as f64))
    }
}

pub fn backup_photo_note(count: u64, bytes: u64) -> String {
    let photos = es_count(count, "foto", "fotos");
    if count == 0 {
        return "No hay fotos para incluir.".into();
    }
    let size = if bytes < 1_000_000 {
        "menos de 1 MB".to_string()
    } else {
        format!("unos {} MB", fmt_number((bytes as f64 / 1_000_000.0).round()))
    };
    format!("{photos} · {size}. Sin ellas el archivo pesa mucho menos.")
}

pub fn backup_period_label(first: Option<&str>, last: Option<&str>) -> String {
    match (first, last) {
        (Some(a), Some(b)) if a == b => short_date(a),
        (Some(a), Some(b)) => format!("{} – {}", short_date(a), short_date(b)),
        (Some(a), None) => short_date(a),
        _ => "—".into(),
    }
}

pub fn backup_preview_meta(app_version: &str, encrypted: bool) -> String {
    let version = app_version.trim();
    let version = if version.is_empty() { "—" } else { version };
    if encrypted {
        format!("hecha con sôma {version} · protegida con contraseña")
    } else {
        format!("hecha con sôma {version}")
    }
}

pub fn import_preview_line(
    meals: u64,
    measurements: u64,
    routines: u64,
    photos: u64,
) -> String {
    let mut parts = vec![es_count(meals, "comida", "comidas")];
    if measurements > 0 {
        parts.push(es_count(measurements, "medición", "mediciones"));
    }
    if routines > 0 {
        parts.push(es_count(routines, "rutina", "rutinas"));
    }
    if photos > 0 {
        parts.push(es_count(photos, "foto", "fotos"));
    }
    format!(
        "Trae {}. Al fusionar se añade lo que falta y se conserva lo tuyo; importarla dos veces no duplica nada.",
        parts.join(", ")
    )
}

pub fn import_result_summary(
    replaced: bool,
    added_meals: u64,
    skipped_meals: u64,
    added_measurements: u64,
    safety_name: Option<&str>,
) -> String {
    let mut text = if replaced {
        let mut parts = vec![es_count(added_meals, "comida", "comidas")];
        if added_measurements > 0 {
            parts.push(es_count(added_measurements, "medición", "mediciones"));
        }
        format!("Datos reemplazados desde la copia: {}.", parts.join(", "))
    } else if added_meals == 0 && skipped_meals > 0 && added_measurements == 0 {
        "No había nada nuevo: lo que ya tenías se conservó.".to_string()
    } else {
        let mut parts = vec![es_count(added_meals, "comida nueva", "comidas nuevas")];
        if added_measurements > 0 {
            parts.push(es_count(added_measurements, "medición nueva", "mediciones nuevas"));
        }
        if skipped_meals > 0 {
            parts.push(format!(
                "{} ya estaban",
                es_count(skipped_meals, "comida", "comidas")
            ));
        }
        format!("Copia fusionada: {}.", parts.join(", "))
    };
    if let Some(name) = safety_name {
        text.push_str(&format!(
            " Copia de seguridad guardada en seguridad/{name}."
        ));
    }
    text
}

pub fn export_password_values(
    enabled: bool,
    password: &str,
    confirm: &str,
) -> Result<Option<String>, &'static str> {
    if !enabled {
        return Ok(None);
    }
    if password.chars().count() < 8 {
        return Err("La contraseña debe tener al menos 8 caracteres.");
    }
    if password != confirm {
        return Err("Las contraseñas no coinciden.");
    }
    Ok(Some(password.to_string()))
}

pub fn safety_location(name: &str) -> String {
    format!("seguridad/{name}")
}
pub fn export_result_message(share: bool, skipped_photos: u64, skipped_rows: u64) -> String {
    let mut message = if share {
        "Copia lista para compartir.".to_string()
    } else {
        "Copia exportada.".to_string()
    };
    if skipped_photos > 0 {
        if skipped_photos == 1 {
            message.push_str(" No se incluyó 1 foto dañada.");
        } else {
            message.push_str(&format!(
                " No se incluyeron {} fotos dañadas.",
                fmt_number(skipped_photos as f64)
            ));
        }
    }
    if skipped_rows > 0 {
        if skipped_rows == 1 {
            message.push_str(" No se incluyó 1 fila dañada.");
        } else {
            message.push_str(&format!(
                " No se incluyeron {} filas dañadas.",
                fmt_number(skipped_rows as f64)
            ));
        }
    }
    message
}

/// S49(d): pasted keys lose spaces and line breaks before being checked.
pub fn normalize_tutorial_key(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Number of set checkboxes: first number in the dose line, capped at 10.
#[cfg(test)]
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

/// True for exercises that show/accept a kg load (strength and unknown old kinds).
pub fn exercise_has_weight(kind: &str) -> bool {
    !matches!(kind, "cardio" | "mobility" | "bodyweight")
}

fn cardio_duration_reps(reps: &str) -> String {
    let trimmed = reps.trim();
    let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
    let numeric = has_digit
        && trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || c == ',' || c == '.');
    if numeric {
        format!("{trimmed} min")
    } else {
        trimmed.to_string()
    }
}

/// Cardio shows its amount target directly instead of "N × reps", with a unit for bare numbers.
pub fn exercise_dose_line_for_kind(kind: &str, sets: u8, reps: &str) -> String {
    if kind == "cardio" {
        let reps = cardio_duration_reps(reps);
        if reps.is_empty() {
            "—".into()
        } else if sets <= 1 {
            reps
        } else {
            format!("{sets} × {reps}")
        }
    } else {
        exercise_dose_line(sets, reps)
    }
}

pub fn exercise_rest_line(rest_seconds: Option<u16>) -> String {
    match rest_seconds {
        Some(seconds) => format!("{seconds} s descanso"),
        None => "—".into(),
    }
}

/// Hides the rest label when rest is 0 s for cardio and mobility.
pub fn exercise_rest_line_for_kind(kind: &str, rest_seconds: Option<u16>) -> Option<String> {
    if matches!(kind, "cardio" | "mobility") && rest_seconds == Some(0) {
        None
    } else {
        Some(exercise_rest_line(rest_seconds))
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

/// Clamps a carousel card index into `0..len` (or 0 when empty).
pub fn carousel_clamp_index(index: usize, len: usize) -> usize {
    if len == 0 { 0 } else { index.min(len - 1) }
}

/// Moves the carousel index by `delta`, clamped to the available cards.
pub fn carousel_step(index: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let current = carousel_clamp_index(index, len) as isize;
    current.saturating_add(delta).clamp(0, len as isize - 1) as usize
}

/// Nearest card index for a horizontal scroll offset and one-card page width.
pub fn carousel_index_from_scroll(scroll_left: f64, page_width: f64, len: usize) -> usize {
    if len == 0 || !page_width.is_finite() || page_width <= 0.0 || !scroll_left.is_finite() {
        return 0;
    }
    let raw = (scroll_left / page_width).round();
    if raw <= 0.0 {
        0
    } else {
        carousel_clamp_index(raw as usize, len)
    }
}

/// Spoken/visible counter, for example «3 de 6».
#[cfg(test)]
pub fn carousel_counter_text(index: usize, len: usize) -> String {
    if len == 0 {
        return "0 de 0".into();
    }
    format!("{} de {}", carousel_clamp_index(index, len) + 1, len)
}

/// Accessible name for one exercise slide, for example «Ejercicio 3 de 6: Press banca».
pub fn carousel_card_aria_label(index: usize, len: usize, name: &str) -> String {
    format!(
        "Ejercicio {} de {}: {}",
        carousel_clamp_index(index, len) + 1,
        len,
        name.trim()
    )
}

pub fn carousel_final_aria_label() -> &'static str {
    "Final: progresión y ajustes"
}

/// Alt text for one movement frame (0 start, 1 end).
pub fn carousel_image_alt(name: &str, frame: u8) -> String {
    let moment = if frame == 0 { "inicio" } else { "final" };
    format!("Referencia: {}, {moment}", name.trim())
}

/// Selecting another day resets the carousel to the first card; same day keeps it.
pub fn carousel_index_for_day_change(previous_day: usize, new_day: usize, index: usize) -> usize {
    if previous_day == new_day { index } else { 0 }
}

/// Image frames to load for the visible card and its adjacent cards, deduplicated by id+frame.
pub fn carousel_image_plan<T: AsRef<str>>(
    references: &[Option<T>],
    current: usize,
) -> Vec<(String, u8)> {
    let len = references.len();
    if len == 0 {
        return Vec::new();
    }
    let first = current.saturating_sub(1);
    if first > len - 1 {
        return Vec::new();
    }
    let last = current.saturating_add(1).min(len - 1);
    let mut plan: Vec<(String, u8)> = Vec::new();
    for reference in &references[first..=last] {
        let Some(reference) = reference.as_ref() else {
            continue;
        };
        let id = reference.as_ref().trim();
        if id.is_empty() {
            continue;
        }
        for frame in [0u8, 1u8] {
            if !plan.iter().any(|(existing, f)| existing == id && *f == frame) {
                plan.push((id.to_string(), frame));
            }
        }
    }
    plan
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
        machines: normalize_machine_names(&prefs.machines),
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
    let machines = normalize_machine_names(&prefs.machines);
    let normalized = RoutinePrefs {
        days_per_week: prefs.days_per_week,
        level: prefs.level.trim().to_string(),
        session_minutes: prefs.session_minutes,
        equipment: prefs.equipment.trim().to_string(),
        limitations: trimmed_limitations,
        machines,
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
    if !(ROUTINE_MINUTES_MIN..=ROUTINE_MINUTES_MAX).contains(&normalized.session_minutes) {
        return Err("La duración por sesión debe estar entre 30 y 180 minutos".into());
    }
    if !matches!(
        normalized.equipment.as_str(),
        "full_gym" | "dumbbells" | "home" | "bodyweight"
    ) {
        return Err("El equipo debe ser full_gym, dumbbells, home o bodyweight".into());
    }
    if normalized.machines.len() > MACHINE_MAX_COUNT {
        return Err(format!(
            "No puedes agregar más de {MACHINE_MAX_COUNT} máquinas"
        ));
    }
    for machine in &normalized.machines {
        if machine.chars().any(char::is_control) {
            return Err("Las máquinas contienen caracteres no permitidos".into());
        }
        if machine.chars().count() > MACHINE_MAX_CHARS {
            return Err(format!(
                "Cada máquina no puede superar {MACHINE_MAX_CHARS} caracteres"
            ));
        }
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
            if gemini_error_overloaded(message) {
                GEMINI_OVERLOADED_MESSAGE.into()
            } else if message.is_empty() {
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

pub fn quantity_options(
    serving_g: Option<f64>,
    package_g: Option<f64>,
    unit: UnitKind,
) -> Vec<QuantityOption> {
    let mut options = Vec::new();
    if let Some(serving) = serving_g.filter(|v| valid_serving(*v)) {
        options.push(QuantityOption {
            choice: QuantityChoice::Serving,
            label: format!("1 porción · {} {}", fmt_decimal(serving, 2), unit.short()),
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
            label: format!("Todo · {} {}", fmt_decimal(package, 2), unit.short()),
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

pub fn product_grams_note(package_g: Option<f64>, unit: UnitKind) -> Option<String> {
    let package = package_g.filter(|v| valid_package(*v))?;
    Some(format!(
        "de {} {} del envase",
        fmt_decimal(package, 2),
        unit.short()
    ))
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

pub fn label_error_copy_for(kind: &str, message: &str) -> LabelErrorCopy {
    if kind == "api" && gemini_error_overloaded(message) {
        LabelErrorCopy {
            icon: "#i-alert",
            title: GEMINI_OVERLOADED_TITLE,
            body: GEMINI_OVERLOADED_BODY,
            show_settings: false,
        }
    } else {
        label_error_copy(kind)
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
    pub unit: UnitKind,
}

pub fn manual_validation_message(message: &str, unit: UnitKind) -> String {
    match unit {
        UnitKind::G => message.to_string(),
        UnitKind::Ml => message
            .replace("por 100 g", "por 100 ml")
            .replace("2000 g", "2000 ml"),
    }
}

pub fn validate_manual_product(
    values: &ManualFormValues,
    unit: UnitKind,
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
            errors.push((ManualField::Kcal, manual_validation_message(msg, unit)));
            0.0
        }
    };
    let serving_g = match parse_manual_serving_text(&values.serving) {
        Ok(v) => v,
        Err(msg) => {
            errors.push((ManualField::Serving, manual_validation_message(msg, unit)));
            None
        }
    };
    let mut macro_field = |field: ManualField, text: &str| match parse_manual_macro_text(text) {
        Ok(v) => v,
        Err(msg) => {
            errors.push((field, manual_validation_message(msg, unit)));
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
            unit,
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


// ---------- accessibility: spoken phrases ----------

pub const SCANNER_CAMERA_OPEN_ANNOUNCEMENT: &str =
    "Cámara abierta, apunta al código de barras del producto";
pub const SCANNER_CODE_DETECTED_ANNOUNCEMENT: &str = "Código detectado, buscando producto";
pub const MEAL_SAVED_ANNOUNCEMENT: &str = "Comida guardada";

/// Removes control and bidi characters and collapses whitespace for spoken labels.
pub fn clean_speech_text(input: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if ch.is_control()
            || matches!(
                ch,
                '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{206F}'
                    | '\u{FEFF}'
            )
        {
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

/// Spoken kilocalories with singular/plural and a spoken minus for negative values.
pub fn spoken_kcal(value: f64) -> String {
    if !value.is_finite() {
        return "0 kilocalorías".into();
    }
    let rounded = value.round();
    if rounded == 0.0 {
        return "0 kilocalorías".into();
    }
    let mag = fmt_number(rounded.abs());
    let unit = if (rounded.abs() - 1.0).abs() < 0.5 {
        "kilocaloría"
    } else {
        "kilocalorías"
    };
    if rounded < 0.0 {
        format!("menos {mag} {unit}")
    } else {
        format!("{mag} {unit}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UnitKind {
    #[default]
    G,
    Ml,
}

impl UnitKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "ml" => Self::Ml,
            _ => Self::G,
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::G => "g",
            Self::Ml => "ml",
        }
    }

    fn spoken_singular(self) -> &'static str {
        match self {
            Self::G => "gramo",
            Self::Ml => "mililitro",
        }
    }

    fn spoken_plural(self) -> &'static str {
        match self {
            Self::G => "gramos",
            Self::Ml => "mililitros",
        }
    }

    pub fn per_100_label(self) -> String {
        format!("por 100 {}", self.short())
    }

    pub fn per_100_spoken(self) -> String {
        format!("por 100 {}", self.spoken_plural())
    }

    pub fn spoken(self, value: f64) -> String {
        if !value.is_finite() {
            return format!("0 {}", self.spoken_plural());
        }
        let rounded = (value.abs() * 10.0).round() / 10.0;
        let mag = if (rounded - rounded.trunc()).abs() < 1e-9 {
            fmt_number(rounded)
        } else {
            fmt_decimal(rounded, 1)
        };
        let unit = if (rounded - 1.0).abs() < 1e-9 {
            self.spoken_singular()
        } else {
            self.spoken_plural()
        };
        if value < 0.0 && rounded > 0.0 {
            format!("menos {mag} {unit}")
        } else {
            format!("{mag} {unit}")
        }
    }
}

pub fn amount_label(name: &str, unit: UnitKind) -> String {
    let noun = match unit {
        UnitKind::G => "Gramos",
        UnitKind::Ml => "Mililitros",
    };
    let clean = clean_speech_text(name);
    if clean.is_empty() {
        noun.to_string()
    } else {
        format!("{noun} de {clean}")
    }
}


pub fn spoken_kg(value: f64) -> String {
    if !value.is_finite() {
        return "0 kilogramos".into();
    }
    let rounded = (value.abs() * 100.0).round() / 100.0;
    let mag = fmt_decimal(rounded, 2);
    let unit = if (rounded - 1.0).abs() < 1e-9 {
        "kilogramo"
    } else {
        "kilogramos"
    };
    if value < 0.0 && rounded > 0.0 {
        format!("menos {mag} {unit}")
    } else {
        format!("{mag} {unit}")
    }
}

/// Full spoken label for one ledger row on Hoy.
pub fn ledger_reading(
    time: &str,
    foods: &str,
    debit_kcal: f64,
    after_kcal: f64,
    last: bool,
) -> String {
    let time = clean_speech_text(time);
    let prefix = if time.is_empty() {
        "Comida".to_string()
    } else {
        format!("A las {time}")
    };
    let foods = clean_speech_text(foods);
    let foods = if foods.is_empty() {
        "sin alimentos".to_string()
    } else {
        foods
    };
    let debit = if debit_kcal.is_finite() {
        debit_kcal.abs()
    } else {
        0.0
    };
    format!(
        "{prefix}: {foods}; resta {}; {} {}",
        spoken_kcal(debit),
        qualifier(last),
        spoken_kcal(after_kcal),
    )
}

/// Full spoken label for one item row in "Revisa y guarda".
pub fn review_item_reading(
    name: &str,
    amount: f64,
    unit: UnitKind,
    kcal: f64,
    changed: bool,
) -> String {
    let clean = clean_speech_text(name);
    let name = if clean.is_empty() {
        "Alimento sin nombre".to_string()
    } else {
        clean
    };
    let mut line = format!(
        "{name}: {}, {}",
        unit.spoken(amount),
        spoken_kcal(kcal)
    );
    if changed {
        line.push_str(", modificado sin guardar");
    }
    line
}

/// Spoken review row including provenance so TalkBack announces it.
pub fn review_item_reading_with_source(
    name: &str,
    amount: f64,
    unit: UnitKind,
    kcal: f64,
    changed: bool,
    source: Option<&FoodSource>,
) -> String {
    let mut line = review_item_reading(name, amount, unit, kcal, changed);
    if let Some(source) = source {
        line.push_str(match source {
            FoodSource::Researched { .. } => ", investigado en la web",
            FoodSource::Estimated => ", estimado",
        });
    }
    line
}

/// Full spoken label for one exercise row of a routine day.
#[cfg(test)]
pub fn exercise_reading(
    name: &str,
    sets: u8,
    reps: &str,
    rest_seconds: Option<u16>,
    last_kg: Option<f64>,
) -> String {
    exercise_reading_for_kind("strength", name, sets, reps, rest_seconds, last_kg)
}

/// Spoken label with weight omitted for cardio and mobility exercises.
pub fn exercise_reading_for_kind(
    kind: &str,
    name: &str,
    sets: u8,
    reps: &str,
    rest_seconds: Option<u16>,
    last_kg: Option<f64>,
) -> String {
    let clean = clean_speech_text(name);
    let name = if clean.is_empty() {
        "Ejercicio".to_string()
    } else {
        clean
    };
    let reps = clean_speech_text(&if kind == "cardio" {
        cardio_duration_reps(reps)
    } else {
        reps.trim().to_string()
    });
    let rest = match rest_seconds {
        Some(1) => "descanso de 1 segundo".to_string(),
        Some(seconds) if seconds > 1 => format!("descanso de {seconds} segundos"),
        _ => "sin descanso".to_string(),
    };
    if !exercise_has_weight(kind) {
        let dose = if reps.is_empty() {
            "sin indicaciones".to_string()
        } else if sets <= 1 {
            reps
        } else {
            format!("{sets} series de {reps}")
        };
        return format!("{name}: {dose}; {rest}");
    }
    let sets_part = if sets == 1 {
        "1 serie".to_string()
    } else {
        format!("{sets} series")
    };
    let dose = if reps.is_empty() {
        format!("{sets_part} sin repeticiones")
    } else if reps.to_lowercase().contains("repeticion") {
        format!("{sets_part} de {reps}")
    } else {
        format!("{sets_part} de {reps} repeticiones")
    };
    let last = match last_kg.filter(|v| v.is_finite() && (0.0..=1000.0).contains(v)) {
        Some(kg) => format!("última vez {}", spoken_kg(kg)),
        None => "primera vez".to_string(),
    };
    format!("{name}: {dose}; {rest}; {last}")
}

/// Spoken label for a routine day tab, including its suggested weekday.
pub fn routine_tab_reading(days_per_week: u8, today: &str, index: usize) -> String {
    let day = routine_day_names(days_per_week)
        .get(index)
        .copied()
        .unwrap_or("");
    let today_flag = routine_day_is_today(days_per_week, today, index);
    match (day.is_empty(), today_flag) {
        (true, true) => format!("Día {}, {}", index + 1, ROUTINE_TODAY_LABEL),
        (true, false) => format!("Día {}", index + 1),
        (false, true) => format!("Día {}, {}, {}", index + 1, day, ROUTINE_TODAY_LABEL),
        (false, false) => format!("Día {}, {}", index + 1, day),
    }
}

/// Announcement when a product lookup succeeds.
pub fn product_found_announcement(name: &str, kcal_per_100g: f64, unit: UnitKind) -> String {
    let clean = clean_speech_text(name);
    let name = if clean.is_empty() {
        "Producto sin nombre".to_string()
    } else {
        clean
    };
    format!(
        "Producto encontrado: {name}, {} {}",
        spoken_kcal(kcal_per_100g),
        unit.per_100_spoken()
    )
}


// Dictado de voz (S15 / S18). Se compila con la feature `dictation` o en
// pruebas para que la lógica pura y sus tests sigan disponibles. Para
// reactivarlo en la app: `trunk build --release --features dictation`
// (y `cargo build/clippy/test -p soma-ui --features dictation`).
#[cfg(any(test, feature = "dictation"))]
pub mod dictation {
// ---------- dictado de voz (S15 / S18) ----------

pub const DICTATION_START_LABEL: &str = "Dictar";
pub const DICTATION_START_ARIA_LABEL: &str = "Dictar con la voz";
pub const DICTATION_STOP_LABEL: &str = "Terminar";
pub const DICTATION_CANCEL_LABEL: &str = "Cancelar";
pub const DICTATION_KEYBOARD_LABEL: &str = "Escribir con el teclado";
pub const DICTATION_RECORDING_TITLE: &str = "Escuchando…";
pub const DICTATION_RECORDING_BODY: &str =
    "Habla con normalidad. Toca «Terminar» cuando acabes.";
pub const DICTATION_TRANSCRIBING_TITLE: &str = "Transcribiendo…";
pub const DICTATION_TRANSCRIBING_BODY: &str =
    "Se hace en tu teléfono, sin internet. Puede tardar unos segundos.";
pub const DICTATION_TRANSCRIBE_PROGRESS_LABEL: &str = "Progreso de la transcripción";
pub const DICTATION_NO_PERMISSION_TITLE: &str = "Falta permiso para el micrófono";
pub const DICTATION_NO_PERMISSION_BODY: &str =
    "sôma lo usa solo mientras dictas y nada sale del teléfono. Actívalo en Ajustes de Android → Aplicaciones → sôma → Permisos, o escribe la comida con el teclado.";
pub const DICTATION_ANNOUNCE_RECORDING: &str = "Grabando";
pub const DICTATION_ANNOUNCE_TRANSCRIBING: &str =
    "Transcribiendo, puede tardar unos segundos";
pub const DICTATION_ANNOUNCE_SLOW: &str = "Sigue transcribiendo, falta poco";
pub const DICTATION_ANNOUNCE_READY: &str = "Dictado listo, revisa el texto";
pub const DICTATION_ANNOUNCE_CANCELLED_BG: &str = "Dictado cancelado al salir de la app";
pub const DICTATION_ANNOUNCE_STOPPED_MAX: &str =
    "Llegaste a los 30 segundos; se detuvo la grabación.";
pub const DICTATION_NOTHING_HEARD: &str =
    "No se escuchó nada. Acerca el teléfono y habla un poco más fuerte.";
pub const DICTATION_TOO_SHORT: &str = "Fue muy corto";
pub const DICTATION_TOO_LONG: &str = "El audio es demasiado largo para dictarlo.";
pub const DICTATION_FAILED: &str = "El dictado falló, escribe la comida.";
pub const DICTATION_PLATFORM_ERROR: &str =
    "El dictado local solo está disponible en Android.";
pub const DICTATION_CONFIRM_RECORDING_TITLE: &str = "¿Cancelar la grabación?";
pub const DICTATION_CONFIRM_RECORDING_BODY: &str =
    "Se pierde el audio que estás grabando y no se transcribe.";
pub const DICTATION_CONFIRM_RECORDING_SAFE: &str = "Seguir grabando";
pub const DICTATION_CONFIRM_RECORDING_DANGER: &str = "Sí, descartar grabación";
pub const DICTATION_CONFIRM_TRANSCRIBING_TITLE: &str = "¿Cancelar la transcripción?";
pub const DICTATION_CONFIRM_TRANSCRIBING_BODY: &str =
    "Se descarta lo grabado y se pierde el texto que se está preparando; vuelves al cuadro de texto.";
pub const DICTATION_CONFIRM_TRANSCRIBING_SAFE: &str = "Seguir esperando";
pub const DICTATION_CONFIRM_TRANSCRIBING_DANGER: &str = "Sí, cancelar";

pub const DICTATION_MIN_DURATION_MS: u64 = 300;
pub const DICTATION_MAX_DURATION_MS: u64 = 30_000;
pub const DICTATION_MAX_SECONDS: u64 = 30;
pub const DICTATION_MAX_PCM_BASE64_BYTES: usize = 3 * 1024 * 1024;
pub const DICTATION_TARGET_SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationState {
    Inactivo,
    Solicitando,
    Grabando,
    Transcribiendo,
    Listo,
    Error,
}

impl DictationState {
    pub fn is_busy(self) -> bool {
        matches!(
            self,
            DictationState::Solicitando
                | DictationState::Grabando
                | DictationState::Transcribiendo
        )
    }

    pub fn can_start(self) -> bool {
        matches!(
            self,
            DictationState::Inactivo | DictationState::Listo | DictationState::Error
        )
    }

    pub fn is_recording(self) -> bool {
        self == DictationState::Grabando
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationEvent {
    Start,
    PermissionGranted,
    PermissionDenied,
    StartFailed,
    Stop,
    Cancel,
    ResultReady,
    ResultFailed,
    Dismiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DictationMachine {
    pub state: DictationState,
    pub generation: u64,
}

impl Default for DictationMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl DictationMachine {
    pub fn new() -> Self {
        Self {
            state: DictationState::Inactivo,
            generation: 0,
        }
    }

    #[cfg(test)]
    pub fn from_parts(state: DictationState, generation: u64) -> Self {
        Self { state, generation }
    }

    pub fn transition(self, event: DictationEvent) -> Option<Self> {
        use DictationEvent as E;
        use DictationState as S;
        let (next, bump) = match (self.state, event) {
            (S::Inactivo, E::Start)
            | (S::Listo, E::Start)
            | (S::Error, E::Start) => (S::Solicitando, true),
            (S::Solicitando, E::PermissionGranted) => (S::Grabando, false),
            (S::Solicitando, E::PermissionDenied) | (S::Solicitando, E::StartFailed) => {
                (S::Error, false)
            }
            (S::Grabando, E::Stop) => (S::Transcribiendo, false),
            (S::Transcribiendo, E::ResultReady) => (S::Listo, false),
            (S::Transcribiendo, E::ResultFailed) => (S::Error, false),
            (S::Listo, E::Dismiss) | (S::Error, E::Dismiss) => (S::Inactivo, true),
            (_, E::Cancel) => (S::Inactivo, true),
            _ => return None,
        };
        Some(Self {
            state: next,
            generation: if bump {
                self.generation.wrapping_add(1)
            } else {
                self.generation
            },
        })
    }

    /// Accepts a transcription result only if it belongs to the active
    /// transcribing generation; late results after cancel/exit are ignored.
    pub fn apply_result(self, generation: u64, ok: bool) -> Option<Self> {
        if self.state != DictationState::Transcribiendo || self.generation == 0 || generation != self.generation {
            return None;
        }
        self.transition(if ok {
            DictationEvent::ResultReady
        } else {
            DictationEvent::ResultFailed
        })
    }

    pub fn accepts_generation(self, generation: u64) -> bool {
        generation != 0 && self.generation == generation
    }
}

pub fn dictation_time_label(elapsed_ms: u64) -> String {
    let seconds = (elapsed_ms / 1000).min(DICTATION_MAX_SECONDS);
    format!("0:{seconds:02}")
}

pub fn dictation_time_aria(elapsed_ms: u64) -> String {
    format!(
        "Tiempo grabado: {} de 0:30",
        dictation_time_label(elapsed_ms)
    )
}

pub fn dictation_max_samples(sample_rate: u32) -> usize {
    if sample_rate == 0 {
        return 0;
    }
    sample_rate as usize * DICTATION_MAX_SECONDS as usize
}

pub fn dictation_min_samples(sample_rate: u32) -> usize {
    if sample_rate == 0 {
        return usize::MAX;
    }
    let rate = sample_rate as u64;
    ((rate * DICTATION_MIN_DURATION_MS).div_ceil(1000)) as usize
}

pub fn dictation_elapsed_ms(sample_count: usize, sample_rate: u32) -> u64 {
    if sample_rate == 0 {
        return 0;
    }
    (sample_count as u64).saturating_mul(1000) / u64::from(sample_rate)
}

pub fn dictation_too_short(sample_count: usize, sample_rate: u32) -> bool {
    sample_count < dictation_min_samples(sample_rate)
}

/// Copies the soma-stt estimate (≈3× audio duration) for the small model.
/// Minimum 6 s, maximum 120 s; deliberately not imported from the crate.
pub fn estimate_transcribe_seconds(duration_ms: u64) -> u32 {
    let seconds = duration_ms.saturating_mul(3).div_ceil(1_000);
    seconds.clamp(6, 120) as u32
}

pub fn transcribe_wait_label(seconds: u32) -> String {
    format!("Tarda unos {seconds} segundos (el modelo preciso es más lento)")
}

pub fn dictation_transcribe_progress_percent(elapsed_ms: u64, estimated_seconds: u32) -> u32 {
    let total_ms = u64::from(estimated_seconds.max(1)).saturating_mul(1_000);
    let percent = elapsed_ms.saturating_mul(95) / total_ms;
    percent.min(95) as u32
}

pub fn transcribe_slow_announcement(
    elapsed_ms: u64,
    already_announced: bool,
) -> Option<&'static str> {
    if !already_announced && elapsed_ms >= 10_000 {
        Some(DICTATION_ANNOUNCE_SLOW)
    } else {
        None
    }
}

pub fn dictation_is_full(sample_count: usize, sample_rate: u32) -> bool {
    let max = dictation_max_samples(sample_rate);
    max > 0 && sample_count >= max
}

/// Returns the milestone at 10s/20s once each, never repeating and never at 30s.
pub fn dictation_tick_announcement(
    elapsed_ms: u64,
    last_announced_secs: u64,
) -> Option<(u64, String)> {
    let secs = elapsed_ms / 1000;
    if !(10..DICTATION_MAX_SECONDS).contains(&secs) {
        return None;
    }
    let milestone = (secs / 10) * 10;
    if milestone >= 10 && milestone > last_announced_secs {
        Some((milestone, format!("Llevas {milestone} segundos")))
    } else {
        None
    }
}

/// Keeps real text; empty or punctuation-only results mean nothing was heard.
pub fn dictation_text_from_result(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.chars().any(|c| c.is_alphanumeric()) {
        return None;
    }
    Some(trimmed.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictationInsertion {
    pub text: String,
    pub cursor: usize,
}

/// Inserts dictated text into `existing` at the DOM selection (UTF-16 units).
/// Selection is replaced, surrounding text is preserved, and missing spaces at
/// word boundaries are added once. `cursor` in the result is also UTF-16 units.
pub fn insert_dictated_text(
    existing: &str,
    selection_start: usize,
    selection_end: usize,
    dictated: &str,
) -> DictationInsertion {
    let dictated = dictated.trim();
    let mut start = selection_start.min(selection_end).min(u16_boundary_len(existing));
    let mut end = selection_start.max(selection_end).min(u16_boundary_len(existing));
    start = floor_utf16_boundary(existing, start);
    end = floor_utf16_boundary(existing, end);
    let start_byte = byte_index_from_utf16(existing, start);
    let end_byte = byte_index_from_utf16(existing, end);
    if dictated.is_empty() {
        return DictationInsertion {
            text: existing.to_string(),
            cursor: start,
        };
    }
    let before = &existing[..start_byte];
    let after = &existing[end_byte..];
    let first = dictated.chars().next().unwrap_or(' ');
    let last = dictated.chars().last().unwrap_or(' ');
    let mut insertion = String::new();
    let needs_before = !before.is_empty()
        && !before.chars().last().is_some_and(char::is_whitespace)
        && !first.is_whitespace();
    if needs_before {
        insertion.push(' ');
    }
    insertion.push_str(dictated);
    let needs_after = !after.is_empty()
        && !after.chars().next().is_some_and(char::is_whitespace)
        && !last.is_whitespace();
    if needs_after {
        insertion.push(' ');
    }
    let mut text = String::with_capacity(existing.len() + insertion.len());
    text.push_str(before);
    text.push_str(&insertion);
    text.push_str(after);
    let cursor_byte = before.len() + insertion.len();
    let cursor = text[..cursor_byte].encode_utf16().count();
    DictationInsertion { text, cursor }
}

fn u16_boundary_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn floor_utf16_boundary(s: &str, units: usize) -> usize {
    let mut acc = 0usize;
    for ch in s.chars() {
        if acc >= units {
            return acc;
        }
        let next = acc + ch.len_utf16();
        if next > units {
            return acc;
        }
        acc = next;
    }
    acc
}

fn byte_index_from_utf16(s: &str, units: usize) -> usize {
    let mut acc = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if acc >= units {
            return byte_idx;
        }
        let next = acc + ch.len_utf16();
        if next > units {
            return byte_idx;
        }
        acc = next;
    }
    s.len()
}

pub fn f32_to_pcm16(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|&s| {
            if s.is_nan() {
                0
            } else if s.is_infinite() {
                if s.is_sign_positive() {
                    i16::MAX
                } else {
                    i16::MIN
                }
            } else {
                (s.clamp(-1.0, 1.0) * 32767.0).round() as i16
            }
        })
        .collect()
}

pub fn pcm16_to_le_bytes(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
pub fn base64_encoded_len(raw_len: usize) -> usize {
    raw_len.div_ceil(3) * 4
}

fn resample_linear_to_16k(samples: &[f32], from_rate: u32) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    if from_rate == DICTATION_TARGET_SAMPLE_RATE || from_rate == 0 {
        return samples.to_vec();
    }
    let from = f64::from(from_rate);
    let to = f64::from(DICTATION_TARGET_SAMPLE_RATE);
    let out_len = ((samples.len() as u64 * u64::from(DICTATION_TARGET_SAMPLE_RATE)
        + u64::from(from_rate) / 2)
        / u64::from(from_rate))
        .max(1) as usize;
    let last_index = samples.len() - 1;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * from / to;
        let idx = pos.floor() as usize;
        if idx >= last_index {
            out.push(samples[last_index]);
        } else {
            let frac = (pos - idx as f64) as f32;
            let a = samples[idx];
            let b = samples[idx + 1];
            out.push(a + (b - a) * frac);
        }
    }
    out
}

/// Converts captured f32 to PCM i16 LE base64. If the payload would exceed the
/// backend's 3 MB base64 limit (e.g. 30 s at 48 kHz), resamples to 16 kHz and
/// returns that rate so the call stays within bounds.
pub fn dictation_pcm_payload(samples: &[f32], sample_rate: u32) -> (String, u32) {
    let pcm = pcm16_to_le_bytes(&f32_to_pcm16(samples));
    let mut encoded = encode_base64(&pcm);
    if encoded.len() <= DICTATION_MAX_PCM_BASE64_BYTES {
        return (encoded, sample_rate);
    }
    let resampled = resample_linear_to_16k(samples, sample_rate);
    let pcm = pcm16_to_le_bytes(&f32_to_pcm16(&resampled));
    encoded = encode_base64(&pcm);
    (encoded, DICTATION_TARGET_SAMPLE_RATE)
}

pub fn rms_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0f64;
    let mut count = 0u64;
    for &s in samples {
        if s.is_finite() {
            let v = f64::from(s.clamp(-1.0, 1.0));
            sum += v * v;
        }
        count += 1;
    }
    if count == 0 {
        return 0.0;
    }
    ((sum / count as f64).sqrt() as f32).clamp(0.0, 1.0)
}

pub fn meter_bar_height(level: f32) -> u32 {
    if !level.is_finite() {
        return 4;
    }
    let scaled = (level.clamp(0.0, 1.0) * 32.0).round() as u32;
    (4 + scaled).min(36)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicErrorKind {
    NotAllowed,
    NotFound,
    NotReadable,
    NotSupported,
    Security,
    Unknown,
}

pub fn classify_mic_error(name: &str) -> MicErrorKind {
    match name.trim() {
        "NotAllowedError" | "PermissionDeniedError" => MicErrorKind::NotAllowed,
        "NotFoundError" | "DevicesNotFoundError" => MicErrorKind::NotFound,
        "NotReadableError" | "TrackStartError" => MicErrorKind::NotReadable,
        "NotSupportedError" | "TypeError" => MicErrorKind::NotSupported,
        "SecurityError" => MicErrorKind::Security,
        _ => MicErrorKind::Unknown,
    }
}

pub fn mic_error_message(kind: MicErrorKind) -> &'static str {
    match kind {
        MicErrorKind::NotAllowed => DICTATION_NO_PERMISSION_BODY,
        MicErrorKind::NotFound => "No encontré un micrófono en el teléfono.",
        MicErrorKind::NotReadable => {
            "El micrófono está ocupado por otra aplicación. Ciérrala e inténtalo de nuevo."
        }
        MicErrorKind::NotSupported => "Tu teléfono no permite grabar audio en la app.",
        MicErrorKind::Security => {
            "No pude usar el micrófono por seguridad. Escribe la comida con el teclado."
        }
        MicErrorKind::Unknown => {
            "No pude acceder al micrófono. Inténtalo de nuevo o escribe la comida."
        }
    }
}

pub fn is_mic_permission_denied(kind: MicErrorKind) -> bool {
    kind == MicErrorKind::NotAllowed
}

pub fn backend_dictation_error_message(raw: &str) -> String {
    let text = raw.trim();
    if text.contains("solo está disponible en Android") {
        return DICTATION_PLATFORM_ERROR.to_string();
    }
    if text.contains("No se escuchó nada") {
        return DICTATION_NOTHING_HEARD.to_string();
    }
    if text.contains("demasiado corto") || text.contains("Fue muy corto") {
        return DICTATION_TOO_SHORT.to_string();
    }
    if text.contains("demasiado largo") || text.contains("demasiado grande") {
        return DICTATION_TOO_LONG.to_string();
    }
    DICTATION_FAILED.to_string()
}

pub fn dictation_result_message(raw_result: &str) -> Result<String, &'static str> {
    dictation_text_from_result(raw_result).ok_or(DICTATION_NOTHING_HEARD)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DictationOutcome {
    Ready(String),
    Failed(String),
}

/// Single classification for both backend result shapes: `Ok(text)` (empty or
/// punctuation-only means nothing was heard) and `Err(raw)` (backend errors,
/// including the silence safeguard).
pub fn dictation_outcome_message(outcome: Result<&str, &str>) -> DictationOutcome {
    match outcome {
        Ok(text) => match dictation_result_message(text) {
            Ok(text) => DictationOutcome::Ready(text),
            Err(message) => DictationOutcome::Failed(message.to_string()),
        },
        Err(raw) => DictationOutcome::Failed(backend_dictation_error_message(raw)),
    }
}

}

// ---------- modelos de voz descargables (S19 / T42) ----------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceModel {
    pub id: String,
    pub name: String,
    pub description: String,
    pub language: String,
    pub size_bytes: u64,
    pub engine_type: String,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default)]
    pub experimental: bool,
    pub state: String,
    #[serde(default)]
    pub progress: Option<u8>,
    #[serde(default)]
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceCardState {
    NotInstalled,
    Downloading,
    InstalledSelected,
    InstalledNotSelected,
}

pub fn voice_card_state(model: &VoiceModel) -> VoiceCardState {
    match model.state.as_str() {
        "installed" if model.selected => VoiceCardState::InstalledSelected,
        "installed" => VoiceCardState::InstalledNotSelected,
        "downloading" => VoiceCardState::Downloading,
        _ => VoiceCardState::NotInstalled,
    }
}

/// Recommended first, experimental last; otherwise keeps catalog order.
pub fn sort_voice_models(models: &mut [VoiceModel]) {
    models.sort_by_key(|m| if m.recommended { 0 } else if m.experimental { 2 } else { 1 });
}

pub fn clamp_progress_percent(downloaded: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    (u128::from(downloaded).saturating_mul(100) / u128::from(total)).min(100) as u8
}

pub fn normalize_progress_pct(pct: u8) -> u8 {
    pct.min(100)
}

/// Decimal megabytes (1 MB = 1 000 000 bytes), grouped as es-CO.
pub fn mb_value(bytes: u64) -> String {
    fmt_number((bytes as f64 / 1_000_000.0).round())
}

pub fn format_mb(bytes: u64) -> String {
    format!("{} MB", mb_value(bytes))
}

pub fn download_progress_label(pct: u8, downloaded: u64, total: u64) -> String {
    let pct = normalize_progress_pct(pct);
    if total == 0 {
        return format!("Descargando… {pct} %");
    }
    format!(
        "Descargando… {pct} % · {} de {} MB",
        mb_value(downloaded),
        mb_value(total)
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadGate {
    Allow,
    AlreadyInstalled,
    Busy(String),
    Unknown,
}

pub fn active_download_id(models: &[VoiceModel]) -> Option<String> {
    models
        .iter()
        .find(|m| m.state == "downloading")
        .map(|m| m.id.clone())
}

/// Only one download at a time: a busy model blocks every other download.
pub fn download_gate(models: &[VoiceModel], id: &str) -> DownloadGate {
    let Some(model) = models.iter().find(|m| m.id == id) else {
        return DownloadGate::Unknown;
    };
    if model.state == "installed" {
        return DownloadGate::AlreadyInstalled;
    }
    if let Some(active) = active_download_id(models) {
        return DownloadGate::Busy(active);
    }
    DownloadGate::Allow
}

pub fn format_seconds_from_ms(ms: u64) -> String {
    let seconds = ms as f64 / 1000.0;
    format!("{seconds:.1} s").replace('.', ",")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceDialogCopy {
    pub title: String,
    pub body: String,
    pub safe: String,
    pub danger: String,
}

pub fn cancel_download_dialog_copy(model: &VoiceModel, downloaded_bytes: u64) -> VoiceDialogCopy {
    VoiceDialogCopy {
        title: "¿Cancelar la descarga?".into(),
        body: format!(
            "Ya bajaste {} MB de {}. Si cancelas, esa descarga se pierde.",
            mb_value(downloaded_bytes),
            model.name
        ),
        safe: "Seguir descargando".into(),
        danger: "Sí, cancelar".into(),
    }
}

pub fn delete_model_dialog_copy(model: &VoiceModel) -> VoiceDialogCopy {
    VoiceDialogCopy {
        title: format!("¿Borrar {}?", model.name),
        body: format!(
            "Se liberan {}. Si quieres dictar de nuevo tendrás que descargarlo otra vez.",
            format_mb(model.size_bytes)
        ),
        safe: "Conservar el modelo".into(),
        danger: "Sí, borrar".into(),
    }
}

pub fn selected_voice_model(models: &[VoiceModel]) -> Option<&VoiceModel> {
    models.iter().find(|m| m.state == "installed" && m.selected)
}

pub fn dictation_has_model(models: &[VoiceModel]) -> bool {
    selected_voice_model(models).is_some()
}

pub const DICTATION_NO_MODEL_MESSAGE: &str = "Descarga un modelo de voz para dictar.";
pub const DICTATION_GO_TO_VOICE_LABEL: &str = "Ir a Dictado de voz";

pub fn voice_settings_summary(models: &[VoiceModel]) -> String {
    match selected_voice_model(models) {
        Some(model) => format!("{} · en uso", model.name),
        None => "Sin modelo".into(),
    }
}

pub fn progress_bytes_for_model(model: &VoiceModel, downloaded: Option<(u64, u64)>) -> (u64, u64) {
    if let Some((d, t)) = downloaded {
        if t > 0 {
            return (d.min(t), t);
        }
        if model.size_bytes > 0 {
            return (d.min(model.size_bytes), model.size_bytes);
        }
    }
    let pct = normalize_progress_pct(model.progress.unwrap_or(0));
    let total = model.size_bytes;
    let downloaded = (u128::from(total) * u128::from(pct) / 100) as u64;
    (downloaded, total)
}

pub const HISTORY_RANGES: [(&str, &str); 5] = [
    ("7", "7 días"),
    ("14", "14 días"),
    ("30", "30 días"),
    ("90", "90 días"),
    ("all", "Todo"),
];

pub const WEIGHT_RANGES: [(&str, &str); 3] = [
    ("30", "30 días"),
    ("90", "90 días"),
    ("all", "Todo"),
];

pub fn history_average_label(average: Option<f64>) -> String {
    match average {
        Some(value) if value.is_finite() => format!("{} kcal", fmt_number(value)),
        _ => "—".into(),
    }
}

pub fn history_streak_label(streak_days: u32) -> String {
    let unit = if streak_days == 1 { "día" } else { "días" };
    format!("{streak_days} {unit}")
}

pub fn spoken_date(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto",
        "septiembre", "octubre", "noviembre", "diciembre",
    ];
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return "—".into();
    }
    let (Ok(month), Ok(day)) = (date[5..7].parse::<usize>(), date[8..10].parse::<u32>()) else {
        return "—".into();
    };
    if !(1..=12).contains(&month) || day == 0 {
        return "—".into();
    }
    format!("{day} de {}", MONTHS[month - 1])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HistoryDayStatus {
    InGoal,
    Over(f64),
    NoLog,
}

pub fn history_status_label(status: HistoryDayStatus) -> String {
    match status {
        HistoryDayStatus::InGoal => "En meta".into(),
        HistoryDayStatus::Over(excess) => format!("Pasaste +{}", fmt_number(excess)),
        HistoryDayStatus::NoLog => "Sin registro".into(),
    }
}

pub fn history_day_reading(date: &str, kcal: Option<f64>, status: HistoryDayStatus) -> String {
    let day = spoken_date(date);
    match (kcal, status) {
        (Some(kcal), _) if kcal.is_finite() => {
            format!("{day}: {} kcal, {}", fmt_number(kcal), history_status_label(status))
        }
        _ => format!("{day}: Sin registro"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryChartBar {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub over: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryChart {
    pub bars: Vec<HistoryChartBar>,
    pub goal_y: f64,
    pub top_label: String,
    pub goal_label: String,
    pub aria_label: String,
    pub first_date: String,
    pub last_date: String,
    pub empty: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryChartDay {
    pub date: String,
    pub kcal: Option<f64>,
    pub goal_kcal: f64,
    pub over: bool,
}

pub fn history_chart_layout(days: &[HistoryChartDay], days_over: u32) -> HistoryChart {
    const LEFT: f64 = 36.0;
    const RIGHT: f64 = 300.0;
    const TOP: f64 = 20.0;
    const BASELINE: f64 = 130.0;
    if days.is_empty() {
        return HistoryChart {
            bars: Vec::new(),
            goal_y: BASELINE,
            top_label: "0".into(),
            goal_label: "Meta —".into(),
            aria_label: "Sin registros todavía".into(),
            first_date: String::new(),
            last_date: String::new(),
            empty: true,
        };
    }
    let last_goal = days.last().map(|d| d.goal_kcal).unwrap_or(0.0);
    let max_logged = days
        .iter()
        .filter_map(|d| d.kcal)
        .filter(|v| v.is_finite())
        .fold(0.0_f64, f64::max);
    let max_goal = days
        .iter()
        .map(|d| d.goal_kcal)
        .filter(|v| v.is_finite())
        .fold(0.0_f64, f64::max);
    let max_value = max_logged.max(max_goal).max(1.0);
    let y_for = |value: f64| BASELINE - (value.clamp(0.0, max_value) / max_value) * (BASELINE - TOP);
    let count = days.len() as f64;
    let slot = (RIGHT - LEFT) / count;
    let bar_width = (slot * 0.72).clamp(1.0, 14.0);
    let bars = days
        .iter()
        .enumerate()
        .filter_map(|(i, day)| {
            let kcal = day.kcal.filter(|v| v.is_finite())?;
            let top = y_for(kcal);
            let height = (BASELINE - top).max(0.0);
            let x = LEFT + slot * i as f64 + (slot - bar_width) / 2.0;
            Some(HistoryChartBar {
                x,
                y: top,
                width: bar_width,
                height,
                over: day.over,
            })
        })
        .collect();
    let first = short_date(&days[0].date);
    let last = short_date(&days[days.len() - 1].date);
    let goal_label = format!("Meta {}", fmt_number(last_goal));
    let top_label = if max_value >= 1000.0 {
        format!("{}k", fmt_decimal(max_value / 1000.0, 1))
    } else {
        fmt_number(max_value)
    };
    let aria_label = format!(
        "Calorías diarias del {} al {}; meta de {} kcal; {} {} por encima de la meta",
        first,
        last,
        fmt_number(last_goal),
        days_over,
        if days_over == 1 { "día" } else { "días" },
    );
    HistoryChart {
        bars,
        goal_y: y_for(last_goal),
        top_label,
        goal_label,
        aria_label,
        first_date: first,
        last_date: last,
        empty: false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tutorial_key_normalization_strips_spaces_and_line_breaks() {
        assert_eq!(normalize_tutorial_key("  clave \n\t 123\r\n"), "clave123");
        assert_eq!(normalize_tutorial_key(" \n\t "), "");
    }

    use super::*;
    use super::dictation::*;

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
    fn debit_is_grouped_without_minus_sign() {
        assert_eq!(fmt_debit(455.0), "455");
        assert_eq!(fmt_debit(1255.0), "1.255");
        assert_eq!(fmt_debit(0.0), "0");
        assert_eq!(fmt_debit(454.6), "455");
        assert_eq!(fmt_debit(454.4), "454");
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
        // S46: sin plan con comidas y excedido sigue siendo SinPlan.
        assert_eq!(today_variant(true, false, 3, 1135.0), TodayVariant::SinPlan);
        assert_eq!(today_variant(true, false, 3, -500.0), TodayVariant::SinPlan);
        assert_eq!(today_variant(true, true, 0, 2000.0), TodayVariant::Vacio);
        assert_eq!(today_variant(true, true, 1, 0.0), TodayVariant::Normal);
        assert_eq!(today_variant(true, true, 3, -120.0), TodayVariant::Excedido);
    }

    #[test]
    fn free_ai_consent_requires_both_boxes_with_exact_copy() {
        assert_eq!(
            free_ai_consent_error(false, false),
            Some("Marca que tienes 18 años o más.")
        );
        assert_eq!(
            free_ai_consent_error(true, false),
            Some("Marca que autorizas enviar a Google lo que pidas analizar.")
        );
        assert_eq!(free_ai_consent_error(true, true), None);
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
        let mut item = DraftItem::with_unit("Arroz", 100.0, UnitKind::G, n(130.0, 2.7, 28.0, 0.3));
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

        let mut item = DraftItem::with_unit("Arroz", 100.0, UnitKind::G, n(130.0, 2.7, 28.0, 0.3));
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
        let item = DraftItem::with_unit("Salsa", 0.0, UnitKind::G, n(10.0, 0.0, 2.0, 0.0));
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
            "Los valores modificados (en naranja) son tus correcciones; se aplican al guardar."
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
        assert_eq!(adjusted_note(false, true, "lose", 1500.0), Some("Meta ajustada al límite de déficit del 25 % del gasto diario o 1 % del peso por semana.".into()));
        assert_eq!(adjusted_note(false, true, "gain", 1200.0), Some("Meta ajustada al límite de superávit del 20 % del gasto diario.".into()));
        assert_eq!(adjusted_note(true, true, "lose", 1200.0), Some("Meta ajustada por seguridad al piso de 1.200 kcal.".into()));
        assert_eq!(adjusted_note(false, false, "lose", 1500.0), None);

        assert_eq!(adaptive_basis_line(28, 0.85), "Basado en tus últimos 28 días · confianza 85 %");
        assert_eq!(adaptive_basis_line(14, 0.0), "Basado en tus últimos 14 días · confianza 0 %");
        assert_eq!(adaptive_basis_line(21, 1.7), "Basado en tus últimos 21 días · confianza 100 %");
        assert_eq!(adaptive_basis_line(14, f64::NAN), "Basado en tus últimos 14 días · confianza 0 %");
    }

    #[test]
    fn birth_date_validation_and_bounds_cover_calendar_and_age_edges() {
        let today = "2026-12-18";
        assert_eq!(
            birth_date_bounds(today),
            Some(("1925-12-19".into(), "2013-12-18".into()))
        );
        assert_eq!(validate_birth_date("2013-12-18", today), Ok(()));
        assert_eq!(
            validate_birth_date("2013-12-19", today),
            Err(BIRTH_DATE_AGE_ERROR)
        );
        assert_eq!(validate_birth_date("1925-12-19", today), Ok(()));
        assert_eq!(
            validate_birth_date("1925-12-18", today),
            Err(BIRTH_DATE_AGE_ERROR)
        );
        assert_eq!(validate_birth_date("1990-05-15", today), Ok(()));
        assert_eq!(validate_birth_date("", today), Err(BIRTH_DATE_EMPTY_ERROR));
        assert_eq!(validate_birth_date("   ", today), Err(BIRTH_DATE_EMPTY_ERROR));
        assert_eq!(
            validate_birth_date("2026-12-19", today),
            Err(BIRTH_DATE_FUTURE_ERROR)
        );
        assert_eq!(
            validate_birth_date("2026-12-18", today),
            Err(BIRTH_DATE_AGE_ERROR)
        );
        assert_eq!(
            validate_birth_date("2024-02-29", "2024-02-29"),
            Err(BIRTH_DATE_AGE_ERROR)
        );
        assert_eq!(validate_birth_date("2012-02-29", "2026-02-28"), Ok(()));
        assert_eq!(validate_birth_date("2012-02-29", "2026-03-01"), Ok(()));
        assert_eq!(
            validate_birth_date("2011-02-29", "2026-03-01"),
            Err(BIRTH_DATE_INVALID_ERROR)
        );
        assert_eq!(
            validate_birth_date("0001-01-01", today),
            Err(BIRTH_DATE_AGE_ERROR)
        );
        assert_eq!(
            validate_birth_date("9999-12-31", today),
            Err(BIRTH_DATE_FUTURE_ERROR)
        );
        assert_eq!(
            birth_date_bounds("2024-02-29"),
            Some(("1923-03-01".into(), "2011-02-28".into()))
        );
    }

    #[test]
    fn pace_help_covers_every_goal_and_pace_pair() {
        assert_eq!(pace_help("maintain", 0.25), "Para mantener tu peso no necesitas elegir un ritmo.");
        assert_eq!(pace_help("maintain", 0.5), "Para mantener tu peso no necesitas elegir un ritmo.");
        assert_eq!(pace_help("maintain", 0.75), "Para mantener tu peso no necesitas elegir un ritmo.");
        assert_eq!(
            pace_help("lose", 0.25),
            "Bajar cerca de 0,25 kg por semana (unos 1 kg al mes)."
        );
        assert_eq!(
            pace_help("lose", 0.5),
            "Bajar cerca de 0,5 kg por semana (unos 2 kg al mes)."
        );
        assert_eq!(
            pace_help("lose", 0.75),
            "Bajar cerca de 0,75 kg por semana (unos 3 kg al mes)."
        );
        assert_eq!(
            pace_help("gain", 0.25),
            "Subir cerca de 0,25 kg por semana (unos 1 kg al mes)."
        );
        assert_eq!(
            pace_help("gain", 0.5),
            "Subir cerca de 0,5 kg por semana (unos 2 kg al mes)."
        );
        assert_eq!(
            pace_help("gain", 0.75),
            "Subir cerca de 0,75 kg por semana (unos 3 kg al mes)."
        );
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
    fn overloaded_gemini_errors_use_saturated_copy_on_every_surface() {
        for status in [429u16, 500, 502, 503, 504] {
            for message in [
                format!("HTTP {status}: Gemini está saturado en este momento. Reintenta en unos minutos."),
                format!("HTTP {status}"),
                format!("HTTP {status}: This model is currently experiencing high demand."),
            ] {
                let food = error_copy_for("api", true, &message);
                assert_eq!(food.title, "Gemini está saturado en este momento.");
                assert_eq!(food.body, "Reintenta en unos minutos.");
                let label = label_error_copy_for("api", &message);
                assert_eq!(label.title, "Gemini está saturado en este momento.");
                assert_eq!(label.body, "Reintenta en unos minutos.");
                assert!(!label.show_settings);
                let routine = routine_error_message("api", &message);
                assert_eq!(
                    routine,
                    "Gemini está saturado en este momento. Reintenta en unos minutos."
                );
                let combined = format!("{} {} {}", food.title, food.body, routine).to_lowercase();
                assert!(!combined.contains("clave"));
                assert!(!combined.contains("api key"));
            }
        }
    }

    #[test]
    fn invalid_key_and_blocked_prompt_keep_existing_copy() {
        for status in [400u16, 401, 403] {
            let message = format!("HTTP {status}: API key not valid");
            assert_eq!(error_copy_for("api", true, &message).title, "Gemini rechazó la clave");
            assert_eq!(label_error_copy_for("api", &message).title, "Gemini rechazó la clave");
            assert_eq!(
                routine_error_message("api", &message),
                format!("Gemini rechazó la clave: {message}")
            );
        }
        let blocked = "request blocked: SAFETY";
        assert_eq!(error_copy_for("api", true, blocked).title, "Gemini rechazó la clave");
        assert_eq!(
            routine_error_message("api", blocked),
            "Gemini rechazó la clave: request blocked: SAFETY"
        );
        assert_eq!(
            routine_error_message("api", ""),
            "Gemini rechazó la clave. Revísala en Ajustes."
        );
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

        assert_eq!(
            update_card_body(Some("Nuevo: A\nMejoras: B\nArreglos: C."), Some(12_345_678)),
            "Nuevo: A\nMejoras: B\nArreglos: C.\n12 MB."
        );
        assert_eq!(
            update_card_body(Some("Nuevo: A\nMejoras: B\nArreglos: C."), None),
            "Nuevo: A\nMejoras: B\nArreglos: C."
        );
        assert_eq!(
            update_card_body(Some("Nuevo: A\r\nMejoras: B\r\nArreglos: C."), Some(12_345_678)),
            "Nuevo: A\nMejoras: B\nArreglos: C.\n12 MB."
        );
        assert_eq!(
            update_card_body(Some("Nuevo: A\rMejoras: B\rArreglos: C."), None),
            "Nuevo: A\nMejoras: B\nArreglos: C."
        );
        let breaks_only = "\r\n".repeat(100);
        let breaks_body = update_card_body(Some(&breaks_only), Some(12_345_678));
        assert_eq!(breaks_body, "Hay una actualización disponible. 12 MB.");
        assert!(!breaks_body.contains('\n'));
        assert_eq!(
            update_card_body(Some("Nuevo: A\r\n\r\n \nMejoras: B"), Some(12_345_678)),
            "Nuevo: A\nMejoras: B.\n12 MB."
        );
        assert_eq!(update_card_body(Some(" \r\n \n "), None), UPDATE_FALLBACK_BODY);

        let line1 = format!("Nuevo: {}", "a".repeat(100));
        let mid_cut = format!("{line1}\nMejoras: {}\nArreglos: fin.", "b".repeat(300));
        let cut_body = update_card_body(Some(&mid_cut), Some(12_345_678));
        let before_size = cut_body.strip_suffix("\n12 MB.").unwrap();
        assert!(before_size.chars().count() <= 281);
        assert!(before_size.contains('…'));
        assert_eq!(before_size.lines().next(), Some(line1.as_str()));
        assert_eq!(before_size.lines().count(), 2);
        assert!(cut_body.ends_with("…\n12 MB."));

        let html = "<b>Nuevo</b> <script>alert(1)</script>.";
        assert_eq!(
            update_card_body(Some(html), None),
            "<b>Nuevo</b> <script>alert(1)</script>."
        );
        assert_eq!(
            update_card_body(Some("<b>Nuevo</b>\n<img src=x onerror=alert(1)>."), Some(12_345_678)),
            "<b>Nuevo</b>\n<img src=x onerror=alert(1)>.\n12 MB."
        );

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

        for minutes in [0u16, 29, 181, 65535] {
            let prefs = RoutinePrefs { session_minutes: minutes, ..default.clone() };
            assert_eq!(
                validate_routine_prefs(&prefs).unwrap_err(),
                "La duración por sesión debe estar entre 30 y 180 minutos"
            );
        }
        for minutes in [30u16, 45, 60, 75, 120, 180] {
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
            machines: vec!["Prensa de piernas".into()],
        };
        let padded = RoutinePrefs {
            days_per_week: 4,
            level: "  beginner  ".into(),
            session_minutes: 60,
            equipment: "\tfull_gym ".into(),
            limitations: Some("  dolor de rodilla  ".into()),
            machines: vec!["  Prensa   de piernas ".into()],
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
    fn routine_duration_parses_and_selects_with_adversarial_edges() {
        for text in ["90", " 90 ", "090"] {
            assert_eq!(parse_routine_minutes(text), Ok(90), "text {text:?}");
        }
        for text in [
            "",
            "  ",
            "90.5",
            "90,5",
            "-90",
            "1e2",
            "٩٠",
            "999999999999",
            "29",
            "181",
            "abc",
        ] {
            assert_eq!(
                parse_routine_minutes(text).unwrap_err(),
                ROUTINE_CUSTOM_DURATION_ERROR,
                "text {text:?}"
            );
        }
        for minutes in [29u16, 30, 180, 181] {
            let result = parse_routine_minutes(&minutes.to_string());
            if (30..=180).contains(&minutes) {
                assert_eq!(result, Ok(minutes));
            } else {
                assert!(result.is_err(), "minutes {minutes}");
            }
        }

        let saved_preset = routine_duration_from_saved(60);
        assert!(!saved_preset.custom);
        assert_eq!(saved_preset.text, "60");
        let saved_custom = routine_duration_from_saved(90);
        assert!(saved_custom.custom);
        assert_eq!(saved_custom.minutes, 90);
        assert_eq!(saved_custom.text, "90");

        let preset = routine_duration_select_preset(60);
        let custom = routine_duration_select_custom(&preset);
        assert!(custom.custom);
        assert_eq!(custom.text, "60");
        let typed = routine_duration_edit_text(&custom, "60".into());
        assert!(typed.custom, "typing a preset value stays in custom mode");
        assert_eq!(typed.minutes, 60);
        let invalid = routine_duration_edit_text(&typed, "181".into());
        assert!(invalid.custom);
        assert_eq!(invalid.minutes, 60, "invalid text keeps last valid minutes");
        assert_eq!(invalid.text, "181");
        let back = routine_duration_select_preset(45);
        assert!(!back.custom);
        assert_eq!(back.text, "45");

        assert!(!routine_duration_changed(90, &routine_duration_from_saved(90)));
        assert!(!routine_duration_changed(60, &routine_duration_from_saved(60)));
        assert!(routine_duration_changed(60, &custom));
        assert!(routine_duration_changed(90, &typed));
        assert!(routine_duration_changed(90, &invalid));
        assert!(routine_duration_changed(30, &saved_custom));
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
        let full = quantity_options(Some(15.0), Some(400.0), UnitKind::G);
        assert_eq!(
            full.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(),
            vec!["1 porción · 15 g", "Otro", "Todo · 400 g"]
        );
        assert_eq!(
            full.iter().map(|o| o.choice).collect::<Vec<_>>(),
            vec![QuantityChoice::Serving, QuantityChoice::Other, QuantityChoice::Package]
        );
        assert_eq!(default_quantity(Some(15.0), Some(400.0)), (QuantityChoice::Serving, 15.0));

        let bare = quantity_options(None, None, UnitKind::G);
        assert_eq!(bare.len(), 1);
        assert_eq!(bare[0].choice, QuantityChoice::Other);
        assert_eq!(bare[0].grams, 100.0);
        assert_eq!(default_quantity(None, None), (QuantityChoice::Other, 100.0));

        let only_serving = quantity_options(Some(30.0), None, UnitKind::G);
        assert_eq!(only_serving.len(), 2);
        assert_eq!(default_quantity(Some(30.0), None), (QuantityChoice::Serving, 30.0));

        let only_package = quantity_options(None, Some(500.0), UnitKind::G);
        assert_eq!(only_package.len(), 2);
        assert_eq!(only_package[1].label, "Todo · 500 g");
        assert_eq!(default_quantity(None, Some(500.0)), (QuantityChoice::Other, 100.0));
    }

    #[test]
    fn quantity_options_discard_invalid_values_and_tolerate_serving_over_package() {
        for bad in [Some(0.0), Some(-5.0), Some(f64::NAN), Some(f64::INFINITY), Some(2000.01), None] {
            let options = quantity_options(bad, Some(500.0), UnitKind::G);
            assert!(!options.iter().any(|o| o.choice == QuantityChoice::Serving), "{bad:?}");
            assert_eq!(default_quantity(bad, Some(500.0)), (QuantityChoice::Other, 100.0));
        }
        for bad in [Some(0.0), Some(-5.0), Some(f64::NAN), Some(f64::INFINITY), Some(100_000.01), None] {
            let options = quantity_options(Some(30.0), bad, UnitKind::G);
            assert!(!options.iter().any(|o| o.choice == QuantityChoice::Package), "{bad:?}");
            assert_eq!(product_grams_note(bad, UnitKind::G), None);
        }
        let odd = quantity_options(Some(500.0), Some(400.0), UnitKind::G);
        assert_eq!(odd.len(), 3);
        assert_eq!(default_quantity(Some(500.0), Some(400.0)), (QuantityChoice::Serving, 500.0));
        assert_eq!(product_grams_note(Some(400.0), UnitKind::G).as_deref(), Some("de 400 g del envase"));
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
        let ok = validate_manual_product(&base, UnitKind::G).unwrap();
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
        let ok = validate_manual_product(&full, UnitKind::G).unwrap();
        assert_eq!(ok.name, "Nutella");
        assert_eq!(ok.kcal, 539.5);
        assert_eq!(ok.serving_g, Some(15.0));
        assert_eq!(ok.protein_g, Some(6.3));
        assert_eq!(ok.carbs_g, Some(57.5));
        assert_eq!(ok.fat_g, Some(30.9));

        let assert_err = |values: ManualFormValues, field: ManualField, message: &str| {
            let errors = validate_manual_product(&values, UnitKind::G).unwrap_err();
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
        assert!(validate_manual_product(
            &ManualFormValues {
                name: exactly_200,
                kcal: "10".into(),
                ..Default::default()
            },
            UnitKind::G
        )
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
        let errors = validate_manual_product(&all_bad, UnitKind::G).unwrap_err();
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
            assert!(validate_manual_product(&values, UnitKind::G).is_ok(), "{valid:?} should pass");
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
            let errors = validate_manual_product(&values, UnitKind::G).unwrap_err();
            assert!(
                errors.iter().any(|(field, msg)| *field == ManualField::Name && msg == expected),
                "expected {expected:?}"
            );
        }
    }

    #[test]
    fn clean_speech_text_strips_controls_and_collapses_whitespace() {
        assert_eq!(clean_speech_text("  Arroz\n\tcon   pollo  "), "Arroz con pollo");
        assert_eq!(clean_speech_text("Malo\u{0000}\u{0007}Nombre"), "MaloNombre");
        assert_eq!(clean_speech_text("\u{202E}Reverso\u{200B}"), "Reverso");
        assert_eq!(clean_speech_text("   \n\t "), "");
    }

    #[test]
    fn spoken_kcal_handles_singular_plural_zero_negative_and_large() {
        assert_eq!(spoken_kcal(1.0), "1 kilocaloría");
        assert_eq!(spoken_kcal(2.0), "2 kilocalorías");
        assert_eq!(spoken_kcal(0.0), "0 kilocalorías");
        assert_eq!(spoken_kcal(-0.0), "0 kilocalorías");
        assert_eq!(spoken_kcal(-1.0), "menos 1 kilocaloría");
        assert_eq!(spoken_kcal(-455.0), "menos 455 kilocalorías");
        assert_eq!(spoken_kcal(1135.0), "1.135 kilocalorías");
        assert_eq!(spoken_kcal(1_000_000.0), "1.000.000 kilocalorías");
        assert_eq!(spoken_kcal(f64::NAN), "0 kilocalorías");
        assert_eq!(spoken_kcal(f64::INFINITY), "0 kilocalorías");
        assert_eq!(spoken_kcal(1.4), "1 kilocaloría");
        assert_eq!(spoken_kcal(1.6), "2 kilocalorías");
    }

    #[test]
    fn spoken_grams_and_kg_handle_singular_plural_and_negatives() {
        assert_eq!(UnitKind::G.spoken(1.0), "1 gramo");
        assert_eq!(UnitKind::G.spoken(2.0), "2 gramos");
        assert_eq!(UnitKind::G.spoken(150.0), "150 gramos");
        assert_eq!(UnitKind::G.spoken(12.5), "12,5 gramos");
        assert_eq!(UnitKind::G.spoken(0.0), "0 gramos");
        assert_eq!(UnitKind::G.spoken(-5.0), "menos 5 gramos");
        assert_eq!(UnitKind::G.spoken(f64::NAN), "0 gramos");
        assert_eq!(spoken_kg(1.0), "1 kilogramo");
        assert_eq!(spoken_kg(40.5), "40,5 kilogramos");
        assert_eq!(spoken_kg(0.0), "0 kilogramos");
        assert_eq!(spoken_kg(-2.25), "menos 2,25 kilogramos");
        assert_eq!(spoken_kg(f64::INFINITY), "0 kilogramos");
    }

    #[test]
    fn ledger_reading_builds_the_prototype_sentence() {
        assert_eq!(
            ledger_reading("12:55", "Arroz, pollo", 455.0, 1135.0, true),
            "A las 12:55: Arroz, pollo; resta 455 kilocalorías; quedan 1.135 kilocalorías"
        );
        assert_eq!(
            ledger_reading("08:05", "Café", 1.0, 1999.0, false),
            "A las 08:05: Café; resta 1 kilocaloría; quedaban 1.999 kilocalorías"
        );
    }

    #[test]
    fn ledger_reading_handles_blanks_negative_and_controls() {
        assert_eq!(
            ledger_reading("\n", "   ", -0.0, -135.0, true),
            "Comida: sin alimentos; resta 0 kilocalorías; quedan menos 135 kilocalorías"
        );
        assert_eq!(
            ledger_reading("12:55", "Arroz\u{0007}", -455.0, 0.0, false),
            "A las 12:55: Arroz; resta 455 kilocalorías; quedaban 0 kilocalorías"
        );
        assert_eq!(
            ledger_reading("12:55", "X".repeat(300).as_str(), 10.0, 20.0, true),
            format!(
                "A las 12:55: {}; resta 10 kilocalorías; quedan 20 kilocalorías",
                "X".repeat(300)
            )
        );
        assert_eq!(
            ledger_reading("12:55", "Arroz", f64::NAN, f64::NAN, true),
            "A las 12:55: Arroz; resta 0 kilocalorías; quedan 0 kilocalorías"
        );
    }

    #[test]
    fn review_item_reading_handles_name_grams_kcal_and_changed() {
        assert_eq!(
            review_item_reading("Arroz", 150.0, UnitKind::G, 195.0, false),
            "Arroz: 150 gramos, 195 kilocalorías"
        );
        assert_eq!(
            review_item_reading("Pollo", 1.0, UnitKind::G, 1.0, true),
            "Pollo: 1 gramo, 1 kilocaloría, modificado sin guardar"
        );
        assert_eq!(
            review_item_reading("  ", 0.0, UnitKind::G, -5.0, false),
            "Alimento sin nombre: 0 gramos, menos 5 kilocalorías"
        );
        assert_eq!(
            review_item_reading("Ar\u{0000}roz\nintegral", 2.5, UnitKind::G, 100.0, false),
            "Arroz integral: 2,5 gramos, 100 kilocalorías"
        );
        let long = "A".repeat(400);
        assert!(review_item_reading(&long, 10.0, UnitKind::G, 10.0, false).starts_with(&long));
    }

    #[test]
    fn exercise_kind_controls_dose_weight_and_spoken_labels() {
        assert!(exercise_has_weight("strength"));
        assert!(exercise_has_weight(""));
        assert!(exercise_has_weight("unknown"));
        assert!(!exercise_has_weight("cardio"));
        assert!(!exercise_has_weight("mobility"));
        assert!(!exercise_has_weight("bodyweight"));

        assert_eq!(exercise_dose_line_for_kind("strength", 4, "6-10"), "4 × 6-10");
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, "20 min"), "20 min");
        assert_eq!(exercise_dose_line_for_kind("cardio", 3, "20 min"), "3 × 20 min");
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, "  "), "—");
        assert_eq!(exercise_dose_line_for_kind("mobility", 1, "30 s"), "1 × 30 s");

        let cardio = exercise_reading_for_kind(
            "cardio",
            "Bicicleta estática",
            1,
            "20 min",
            Some(0),
            Some(50.0),
        );
        assert_eq!(cardio, "Bicicleta estática: 20 min; sin descanso");
        assert!(!cardio.to_lowercase().contains("kg"));
        assert!(!cardio.to_lowercase().contains("peso"));
        assert!(!cardio.to_lowercase().contains("repeticiones"));

        let mobility = exercise_reading_for_kind(
            "mobility",
            "Estiramiento",
            2,
            "30 s",
            Some(15),
            Some(10.0),
        );
        assert_eq!(mobility, "Estiramiento: 2 series de 30 s; descanso de 15 segundos");
        assert!(!mobility.to_lowercase().contains("kg"));

        let strength = exercise_reading_for_kind(
            "strength",
            "Press banca",
            4,
            "10",
            Some(60),
            Some(40.0),
        );
        assert!(strength.contains("4 series de 10 repeticiones"));
        assert!(strength.contains("última vez 40 kilogramos"));
    }

    #[test]
    fn exercise_reading_handles_series_rest_and_last_load() {
        assert_eq!(
            exercise_reading("Press banca", 4, "10", Some(60), Some(40.0)),
            "Press banca: 4 series de 10 repeticiones; descanso de 60 segundos; última vez 40 kilogramos"
        );
        assert_eq!(
            exercise_reading("Sentadilla", 1, "12", Some(1), Some(1.0)),
            "Sentadilla: 1 serie de 12 repeticiones; descanso de 1 segundo; última vez 1 kilogramo"
        );
        assert_eq!(
            exercise_reading("", 0, "  ", None, None),
            "Ejercicio: 0 series sin repeticiones; sin descanso; primera vez"
        );
        assert_eq!(
            exercise_reading("Plancha", 3, "30 segundos", Some(0), Some(-5.0)),
            "Plancha: 3 series de 30 segundos repeticiones; sin descanso; primera vez"
        );
        assert_eq!(
            exercise_reading("Curl", 2, "10 repeticiones", Some(45), Some(12.5)),
            "Curl: 2 series de 10 repeticiones; descanso de 45 segundos; última vez 12,5 kilogramos"
        );
        assert_eq!(
            exercise_reading("Remo\u{0007}", 2, "8-12", Some(90), Some(f64::NAN)),
            "Remo: 2 series de 8-12 repeticiones; descanso de 90 segundos; primera vez"
        );
    }

    #[test]
    fn product_found_announcement_keeps_the_full_name_and_plural() {
        let long = format!("{} con \n sabor intenso", "Chocolate".repeat(40));
        let msg = product_found_announcement(&long, 455.0, UnitKind::G);
        assert!(msg.starts_with("Producto encontrado: Chocolate"));
        assert!(msg.ends_with(", 455 kilocalorías por 100 gramos"));
        assert!(!msg.contains('\n'));
        assert!(msg.contains(&"Chocolate".repeat(40)));
        assert_eq!(
            product_found_announcement("Leche", 1.0, UnitKind::G),
            "Producto encontrado: Leche, 1 kilocaloría por 100 gramos"
        );
        assert_eq!(
            product_found_announcement("  ", 0.0, UnitKind::G),
            "Producto encontrado: Producto sin nombre, 0 kilocalorías por 100 gramos"
        );
    }

    #[test]
    fn routine_tab_reading_names_the_day_and_today() {
        // 2026-12-21 is Monday, first training day of a 4-day routine.
        assert_eq!(routine_tab_reading(4, "2026-12-21", 0), "Día 1, Lun, Te toca hoy");
        assert_eq!(routine_tab_reading(4, "2026-12-21", 2), "Día 3, Jue");
        assert_eq!(routine_tab_reading(4, "not-a-date", 0), "Día 1, Lun");
        assert_eq!(routine_tab_reading(9, "2026-12-21", 2), "Día 3");
    }

    #[test]
    fn dictation_ui_copy_constants_are_present() {
        for text in [
            DICTATION_START_LABEL,
            DICTATION_START_ARIA_LABEL,
            DICTATION_STOP_LABEL,
            DICTATION_CANCEL_LABEL,
            DICTATION_KEYBOARD_LABEL,
            DICTATION_RECORDING_TITLE,
            DICTATION_RECORDING_BODY,
            DICTATION_TRANSCRIBING_TITLE,
            DICTATION_TRANSCRIBING_BODY,
            DICTATION_TRANSCRIBE_PROGRESS_LABEL,
            DICTATION_NO_PERMISSION_TITLE,
            DICTATION_NO_PERMISSION_BODY,
            DICTATION_ANNOUNCE_RECORDING,
            DICTATION_ANNOUNCE_TRANSCRIBING,
            DICTATION_ANNOUNCE_SLOW,
            DICTATION_ANNOUNCE_READY,
            DICTATION_ANNOUNCE_CANCELLED_BG,
            DICTATION_ANNOUNCE_STOPPED_MAX,
            DICTATION_NOTHING_HEARD,
            DICTATION_TOO_SHORT,
            DICTATION_TOO_LONG,
            DICTATION_FAILED,
            DICTATION_PLATFORM_ERROR,
            DICTATION_CONFIRM_RECORDING_TITLE,
            DICTATION_CONFIRM_RECORDING_BODY,
            DICTATION_CONFIRM_RECORDING_SAFE,
            DICTATION_CONFIRM_RECORDING_DANGER,
            DICTATION_CONFIRM_TRANSCRIBING_TITLE,
            DICTATION_CONFIRM_TRANSCRIBING_BODY,
            DICTATION_CONFIRM_TRANSCRIBING_SAFE,
            DICTATION_CONFIRM_TRANSCRIBING_DANGER,
        ] {
            assert!(!text.trim().is_empty());
        }
        assert_eq!(DICTATION_MAX_DURATION_MS, 30_000);
        assert!(DictationState::Grabando.is_recording());
    }

    // ---------- dictado de voz: pruebas adversariales ----------

    #[test]
    fn dictation_machine_happy_path_and_invalid_transitions() {
        use DictationEvent as E;
        use DictationState as S;
        let m = DictationMachine::new();
        assert_eq!(m.state, S::Inactivo);
        assert_eq!(m.generation, 0);
        // Terminar/cancelar resultado sin grabar no hace nada útil.
        assert_eq!(m.transition(E::Stop), None);
        assert_eq!(m.transition(E::Stop), None);
        assert_eq!(m.transition(E::PermissionGranted), None);
        assert_eq!(m.transition(E::ResultReady), None);

        let m = m.transition(E::Start).unwrap();
        assert_eq!(m.state, S::Solicitando);
        assert_eq!(m.generation, 1);
        // Doble inicio mientras solicita permiso.
        assert_eq!(m.transition(E::Start), None);
        assert_eq!(m.transition(E::Stop), None);
        assert_eq!(m.transition(E::Stop), None);

        let m = m.transition(E::PermissionGranted).unwrap();
        assert_eq!(m.state, S::Grabando);
        assert_eq!(m.generation, 1);
        // Doble inicio grabando.
        assert_eq!(m.transition(E::Start), None);
        assert_eq!(m.transition(E::PermissionDenied), None);

        let m = m.transition(E::Stop).unwrap();
        assert_eq!(m.state, S::Transcribiendo);
        assert_eq!(m.transition(E::Start), None);
        assert_eq!(m.transition(E::Stop), None);
        assert_eq!(m.transition(E::Stop), None);

        assert_eq!(m.apply_result(0, true), None);
        assert_eq!(m.apply_result(2, true), None);
        let m = m.apply_result(1, true).unwrap();
        assert_eq!(m.state, S::Listo);
        // Un segundo resultado tardío ya no aplica.
        assert_eq!(m.apply_result(1, true), None);
        assert_eq!(m.transition(E::Start), Some(DictationMachine { state: S::Solicitando, generation: 2 }));
        let m = m.transition(E::Dismiss).unwrap();
        assert_eq!(m.state, S::Inactivo);
    }

    #[test]
    fn dictation_machine_cancel_every_state_and_reject_late_results() {
        use DictationEvent as E;
        use DictationState as S;
        let states = [
            (S::Inactivo, 0),
            (S::Solicitando, 1),
            (S::Grabando, 1),
            (S::Transcribiendo, 1),
            (S::Listo, 1),
            (S::Error, 1),
        ];
        for (state, generation) in states {
            let m = DictationMachine::from_parts(state, generation);
            let cancelled = m.transition(E::Cancel).expect("cancelar en cada estado");
            assert_eq!(cancelled.state, S::Inactivo, "cancelar desde {state:?}");
            assert_eq!(cancelled.generation, generation + 1, "generación tras cancelar {state:?}");
            // Un resultado de la generación anterior es tardío y no inserta.
            let late = DictationMachine::from_parts(S::Transcribiendo, generation);
            assert_eq!(late.apply_result(generation, true).is_some(), generation != 0);
            assert!(!cancelled.accepts_generation(generation));
            if let Some(late_after_cancel) = late.transition(E::Cancel) {
                assert_eq!(late_after_cancel.apply_result(generation, true), None);
                assert_eq!(late_after_cancel.apply_result(late_after_cancel.generation, true), None);
            }
        }
        // Error de permiso y de arranque.
        let m = DictationMachine::from_parts(S::Solicitando, 1);
        assert_eq!(m.transition(E::PermissionDenied).unwrap().state, S::Error);
        assert_eq!(m.transition(E::StartFailed).unwrap().state, S::Error);
        let m = DictationMachine::from_parts(S::Transcribiendo, 1);
        assert_eq!(m.apply_result(1, false).unwrap().state, S::Error);
        assert_eq!(m.apply_result(1, false).unwrap().transition(E::Start).unwrap().state, S::Solicitando);
    }

    #[test]
    fn dictation_machine_busy_and_start_flags() {
        assert!(!DictationState::Inactivo.is_busy());
        assert!(DictationState::Solicitando.is_busy());
        assert!(DictationState::Grabando.is_busy());
        assert!(DictationState::Transcribiendo.is_busy());
        assert!(!DictationState::Listo.is_busy());
        assert!(!DictationState::Error.is_busy());
        assert!(DictationState::Inactivo.can_start());
        assert!(!DictationState::Solicitando.can_start());
        assert!(!DictationState::Grabando.can_start());
        assert!(!DictationState::Transcribiendo.can_start());
        assert!(DictationState::Error.can_start());
        assert!(DictationState::Listo.can_start());
    }

    #[test]
    fn dictation_time_format_and_cap() {
        assert_eq!(dictation_time_label(0), "0:00");
        assert_eq!(dictation_time_label(7_420), "0:07");
        assert_eq!(dictation_time_label(29_999), "0:29");
        assert_eq!(dictation_time_label(30_000), "0:30");
        assert_eq!(dictation_time_label(31_000), "0:30");
        assert_eq!(dictation_time_label(u64::MAX), "0:30");
        assert_eq!(dictation_time_aria(7_000), "Tiempo grabado: 0:07 de 0:30");
        assert_eq!(dictation_elapsed_ms(16_000, 16_000), 1_000);
        assert_eq!(dictation_elapsed_ms(100, 0), 0);
        assert_eq!(dictation_max_samples(16_000), 480_000);
        assert_eq!(dictation_max_samples(0), 0);
        assert_eq!(dictation_min_samples(16_000), 4_800);
        assert_eq!(dictation_min_samples(44_100), 13_230);
        assert!(dictation_too_short(4_799, 16_000));
        assert!(!dictation_too_short(4_800, 16_000));
        assert!(!dictation_is_full(479_999, 16_000));
        assert!(dictation_is_full(480_000, 16_000));
        assert!(!dictation_is_full(1, 0));
    }

    #[test]
    fn dictation_insert_handles_boundaries_selection_and_unicode() {
        let ins = insert_dictated_text("", 0, 0, "arroz con pollo");
        assert_eq!(ins.text, "arroz con pollo");
        assert_eq!(ins.cursor, "arroz con pollo".encode_utf16().count());

        // Inicio sin espacio previo, final con espacio de separación.
        let ins = insert_dictated_text("con pollo", 0, 0, "arroz");
        assert_eq!(ins.text, "arroz con pollo");
        assert_eq!(ins.cursor, 6);

        // Final añade un espacio antes.
        let ins = insert_dictated_text("arroz", 5, 5, "con pollo");
        assert_eq!(ins.text, "arroz con pollo");
        assert_eq!(ins.cursor, "arroz con pollo".encode_utf16().count());

        // Medio con separación a ambos lados.
        let ins = insert_dictated_text("arroz pollo", 5, 5, "con");
        assert_eq!(ins.text, "arroz con pollo");
        assert_eq!(&ins.text[..ins.cursor], "arroz con");

        // Selección reemplazada, el resto se conserva.
        let ins = insert_dictated_text("arroz con pollo", 6, 9, "sin");
        assert_eq!(ins.text, "arroz sin pollo");
        assert_eq!(&ins.text[..ins.cursor], "arroz sin");

        // Texto vacío dictado no cambia nada.
        let ins = insert_dictated_text("arroz", 2, 2, "   ");
        assert_eq!(ins.text, "arroz");
        assert_eq!(ins.cursor, 2);

        // Cursor fuera de rango se fija al final.
        let ins = insert_dictated_text("arroz", 999, 1000, "con pollo");
        assert_eq!(ins.text, "arroz con pollo");
        // Selección invertida se normaliza como inicio..fin.
        let ins = insert_dictated_text("arroz con pollo", 9, 6, "sin");
        assert_eq!(ins.text, "arroz sin pollo");
        // Fin fuera de rango se fija al largo del texto.
        let ins = insert_dictated_text("arroz", 3, 500, "cena");
        assert_eq!(ins.text, "arr cena");

        // Unicode, emoji y tildes: índices UTF-16 del DOM.
        let base = "Café 😀";
        let len = base.encode_utf16().count();
        assert_eq!(len, 7);
        let ins = insert_dictated_text(base, len, len, "con leche");
        assert_eq!(ins.text, "Café 😀 con leche");
        assert_eq!(ins.cursor, "Café 😀 con leche".encode_utf16().count());
        // Un índice que cae dentro del sustituto del emoji se ajusta sin pánico.
        let ins = insert_dictated_text(base, 6, 6, "y");
        assert_eq!(ins.text, "Café y 😀");
        assert!(ins.text.is_char_boundary(ins.text.len()));

        // Saltos de línea se respetan y no se duplican espacios.
        let ins = insert_dictated_text("arroz\n", 6, 6, "con pollo");
        assert_eq!(ins.text, "arroz\ncon pollo");
        let ins = insert_dictated_text("arroz ", 6, 6, " con pollo");
        assert_eq!(ins.text, "arroz con pollo");
        let ins = insert_dictated_text(" arroz", 0, 0, "con ");
        assert_eq!(ins.text, "con arroz");
        let ins = insert_dictated_text("arroz", 5, 5, "con pollo");
        assert_eq!(ins.text, "arroz con pollo");
    }

    #[test]
    fn dictation_pcm_conversion_handles_clipping_nan_and_infinity() {
        let pcm = f32_to_pcm16(&[
            0.0,
            -0.0,
            1.0,
            -1.0,
            2.0,
            -2.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.5,
            -0.5,
            1e-9,
        ]);
        assert_eq!(pcm[0], 0);
        assert_eq!(pcm[1], 0);
        assert_eq!(pcm[2], 32767);
        assert_eq!(pcm[3], -32767);
        assert_eq!(pcm[4], 32767);
        assert_eq!(pcm[5], -32767);
        assert_eq!(pcm[6], 0);
        assert_eq!(pcm[7], i16::MAX);
        assert_eq!(pcm[8], i16::MIN);
        assert_eq!(pcm[9], 16384);
        assert_eq!(pcm[10], -16384);
        assert_eq!(pcm[11], 0);
        assert!(f32_to_pcm16(&[]).is_empty());

        let bytes = pcm16_to_le_bytes(&[1, -1, 256, i16::MIN, i16::MAX]);
        assert_eq!(
            bytes,
            vec![1, 0, 255, 255, 0, 1, 0, 0x80, 0xFF, 0x7F]
        );
        assert!(pcm16_to_le_bytes(&[]).is_empty());
    }

    #[test]
    fn dictation_base64_encoding_and_size_limit() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(&[0, 255, 254]), "AP/+");
        assert_eq!(base64_encoded_len(0), 0);
        assert_eq!(base64_encoded_len(1), 4);
        assert_eq!(base64_encoded_len(2), 4);
        assert_eq!(base64_encoded_len(3), 4);
        assert_eq!(base64_encoded_len(4), 8);

        // 30 s a 16 kHz caben justo en el límite del backend.
        let ok_16k: Vec<f32> = vec![0.1; 16_000 * 30];
        let (b64, rate) = dictation_pcm_payload(&ok_16k, 16_000);
        assert_eq!(rate, 16_000);
        assert!(b64.len() <= DICTATION_MAX_PCM_BASE64_BYTES);
        assert_eq!(b64.len(), base64_encoded_len(16_000 * 30 * 2));

        // 30 s a 48 kHz superarían el límite: se remuestrea a 16 kHz.
        let mut loud_48k: Vec<f32> = vec![0.25; 48_000 * 30];
        loud_48k[0] = 0.8;
        let (b64, rate) = dictation_pcm_payload(&loud_48k, 48_000);
        assert_eq!(rate, DICTATION_TARGET_SAMPLE_RATE);
        assert!(b64.len() <= DICTATION_MAX_PCM_BASE64_BYTES);
        // 10 s a 44,1 kHz no hace falta remuestrear.
        let short_44k: Vec<f32> = vec![0.0; 44_100 * 10];
        let (b64, rate) = dictation_pcm_payload(&short_44k, 44_100);
        assert_eq!(rate, 44_100);
        assert_eq!(b64.len(), base64_encoded_len(44_100 * 10 * 2));
        // Vacío no revienta.
        let (b64, rate) = dictation_pcm_payload(&[], 16_000);
        assert_eq!((b64.as_str(), rate), ("", 16_000));
    }

    #[test]
    fn dictation_error_mapping_covers_browser_and_backend() {
        assert_eq!(classify_mic_error("NotAllowedError"), MicErrorKind::NotAllowed);
        assert_eq!(classify_mic_error("PermissionDeniedError"), MicErrorKind::NotAllowed);
        assert_eq!(classify_mic_error("NotFoundError"), MicErrorKind::NotFound);
        assert_eq!(classify_mic_error("NotReadableError"), MicErrorKind::NotReadable);
        assert_eq!(classify_mic_error("NotSupportedError"), MicErrorKind::NotSupported);
        assert_eq!(classify_mic_error("SecurityError"), MicErrorKind::Security);
        assert_eq!(classify_mic_error("OtroError"), MicErrorKind::Unknown);
        assert_eq!(classify_mic_error(""), MicErrorKind::Unknown);
        assert!(is_mic_permission_denied(MicErrorKind::NotAllowed));
        assert!(!is_mic_permission_denied(MicErrorKind::NotFound));
        for kind in [
            MicErrorKind::NotAllowed,
            MicErrorKind::NotFound,
            MicErrorKind::NotReadable,
            MicErrorKind::NotSupported,
            MicErrorKind::Security,
            MicErrorKind::Unknown,
        ] {
            let msg = mic_error_message(kind);
            assert!(!msg.is_empty());
            assert!(msg.ends_with('.') || msg.ends_with("teclado") || msg.ends_with("app"));
        }
        assert_eq!(mic_error_message(MicErrorKind::NotFound), "No encontré un micrófono en el teléfono.");
        assert_eq!(
            mic_error_message(MicErrorKind::NotSupported),
            "Tu teléfono no permite grabar audio en la app."
        );

        assert_eq!(
            backend_dictation_error_message("El dictado local solo está disponible en Android."),
            DICTATION_PLATFORM_ERROR
        );
        assert_eq!(
            backend_dictation_error_message("  El dictado local solo está disponible en Android. "),
            DICTATION_PLATFORM_ERROR
        );
        assert_eq!(backend_dictation_error_message("No se escuchó nada."), DICTATION_NOTHING_HEARD);
        assert_eq!(
            backend_dictation_error_message("El audio es demasiado corto: dicta al menos 0,3 segundos."),
            "Fue muy corto"
        );
        assert_eq!(
            backend_dictation_error_message("El audio es demasiado largo: el máximo es 30 segundos."),
            "El audio es demasiado largo para dictarlo."
        );
        assert_eq!(
            backend_dictation_error_message("El audio es demasiado grande para dictarlo."),
            "El audio es demasiado largo para dictarlo."
        );
        assert_eq!(
            backend_dictation_error_message("No pude cargar el modelo de dictado: x"),
            "El dictado falló, escribe la comida."
        );
        assert_eq!(backend_dictation_error_message(""), "El dictado falló, escribe la comida.");
        assert_eq!(backend_dictation_error_message("Se canceló el dictado."), DICTATION_FAILED);
    }

    #[test]
    fn dictation_announcements_only_once_per_milestone() {
        assert_eq!(dictation_tick_announcement(0, 0), None);
        assert_eq!(dictation_tick_announcement(9_999, 0), None);
        assert_eq!(
            dictation_tick_announcement(10_000, 0),
            Some((10, "Llevas 10 segundos".to_string()))
        );
        assert_eq!(dictation_tick_announcement(10_500, 10), None);
        assert_eq!(dictation_tick_announcement(19_999, 10), None);
        assert_eq!(
            dictation_tick_announcement(20_000, 10),
            Some((20, "Llevas 20 segundos".to_string()))
        );
        assert_eq!(dictation_tick_announcement(25_000, 20), None);
        // A los 30 s no se anuncia "Llevas 30 segundos": se avisa el corte.
        assert_eq!(dictation_tick_announcement(30_000, 20), None);
        assert_eq!(dictation_tick_announcement(31_000, 20), None);
        // Si el primer aviso llega tarde (p. ej. 12 s) se anuncia una sola vez.
        assert_eq!(
            dictation_tick_announcement(12_000, 0),
            Some((10, "Llevas 10 segundos".to_string()))
        );
        assert_eq!(dictation_tick_announcement(13_000, 10), None);
    }

    #[test]
    fn dictation_result_text_empty_or_punctuation_is_nothing_heard() {
        assert_eq!(dictation_text_from_result(""), None);
        assert_eq!(dictation_text_from_result("   \n\t "), None);
        assert_eq!(dictation_text_from_result("..."), None);
        assert_eq!(dictation_text_from_result("¡!.,;:…—"), None);
        assert_eq!(dictation_text_from_result("😀 🎉"), None);
        assert_eq!(dictation_text_from_result("  arroz con pollo  "), Some("arroz con pollo".into()));
        assert_eq!(dictation_text_from_result("Café con leche."), Some("Café con leche.".into()));
        assert_eq!(dictation_text_from_result("100 g"), Some("100 g".into()));
        assert_eq!(dictation_result_message("  "), Err(DICTATION_NOTHING_HEARD));
        assert_eq!(dictation_result_message("no se escuchó nada"), Ok("no se escuchó nada".into()));
        assert_eq!(
            dictation_outcome_message(Ok("")),
            DictationOutcome::Failed(DICTATION_NOTHING_HEARD.to_string())
        );
        assert_eq!(
            dictation_outcome_message(Ok(" ... ")),
            DictationOutcome::Failed(DICTATION_NOTHING_HEARD.to_string())
        );
        assert_eq!(
            dictation_outcome_message(Ok("  arroz con pollo ")),
            DictationOutcome::Ready("arroz con pollo".to_string())
        );
        assert_eq!(
            dictation_outcome_message(Err("No se escuchó nada.")),
            DictationOutcome::Failed(DICTATION_NOTHING_HEARD.to_string())
        );
        assert_eq!(
            dictation_outcome_message(Err("El audio es demasiado corto: dicta al menos 0,3 segundos.")),
            DictationOutcome::Failed(DICTATION_TOO_SHORT.to_string())
        );
        assert_eq!(
            dictation_outcome_message(Err("El dictado local solo está disponible en Android.")),
            DictationOutcome::Failed(DICTATION_PLATFORM_ERROR.to_string())
        );
        assert_eq!(
            dictation_outcome_message(Err("fallo desconocido")),
            DictationOutcome::Failed(DICTATION_FAILED.to_string())
        );
        assert_eq!(
            DICTATION_NOTHING_HEARD,
            "No se escuchó nada. Acerca el teléfono y habla un poco más fuerte."
        );
        assert_eq!(DICTATION_TOO_SHORT, "Fue muy corto");
        assert_eq!(DICTATION_FAILED, "El dictado falló, escribe la comida.");
        assert_eq!(DICTATION_ANNOUNCE_RECORDING, "Grabando");
        assert_eq!(
            DICTATION_ANNOUNCE_TRANSCRIBING,
            "Transcribiendo, puede tardar unos segundos"
        );
        assert_eq!(DICTATION_ANNOUNCE_READY, "Dictado listo, revisa el texto");
        assert_eq!(DICTATION_ANNOUNCE_CANCELLED_BG, "Dictado cancelado al salir de la app");
        assert_eq!(DICTATION_CONFIRM_RECORDING_SAFE, "Seguir grabando");
        assert_eq!(DICTATION_CONFIRM_RECORDING_DANGER, "Sí, descartar grabación");
        assert_eq!(DICTATION_CONFIRM_TRANSCRIBING_SAFE, "Seguir esperando");
        assert_eq!(DICTATION_CONFIRM_TRANSCRIBING_DANGER, "Sí, cancelar");
    }

    #[test]
    fn dictation_transcribe_estimate_edges() {
        assert_eq!(estimate_transcribe_seconds(0), 6);
        assert_eq!(estimate_transcribe_seconds(299), 6);
        assert_eq!(estimate_transcribe_seconds(1_000), 6);
        assert_eq!(estimate_transcribe_seconds(2_000), 6);
        assert_eq!(estimate_transcribe_seconds(6_000), 18);
        assert_eq!(estimate_transcribe_seconds(10_000), 30);
        assert_eq!(estimate_transcribe_seconds(30_000), 90);
        assert_eq!(estimate_transcribe_seconds(u64::MAX), 120);
        assert_eq!(estimate_transcribe_seconds(40_000), 120);
        assert_eq!(
            transcribe_wait_label(18),
            "Tarda unos 18 segundos (el modelo preciso es más lento)"
        );
        assert_eq!(dictation_transcribe_progress_percent(0, 18), 0);
        assert_eq!(dictation_transcribe_progress_percent(18_000, 18), 95);
        assert_eq!(dictation_transcribe_progress_percent(60_000, 18), 95);
        assert_eq!(dictation_transcribe_progress_percent(9_000, 18), 47);
        assert_eq!(dictation_transcribe_progress_percent(5_000, 10), 47);
        assert_eq!(dictation_transcribe_progress_percent(5_000, 0), 95);
        assert_eq!(
            DICTATION_ANNOUNCE_SLOW,
            "Sigue transcribiendo, falta poco"
        );
        assert_eq!(transcribe_slow_announcement(9_999, false), None);
        assert_eq!(
            transcribe_slow_announcement(10_000, false),
            Some(DICTATION_ANNOUNCE_SLOW)
        );
        assert_eq!(transcribe_slow_announcement(10_000, true), None);
        assert_eq!(transcribe_slow_announcement(20_000, true), None);
        assert!(DICTATION_CONFIRM_TRANSCRIBING_BODY.contains("Se descarta lo grabado"));
    }

    #[test]
    fn dictation_level_and_meter_are_bounded() {
        assert_eq!(rms_level(&[]), 0.0);
        assert_eq!(rms_level(&[0.0, 0.0]), 0.0);
        let full = rms_level(&[1.0, -1.0, 1.0, -1.0]);
        assert!((full - 1.0).abs() < 0.0001);
        let clipped = rms_level(&[10.0, -10.0]);
        assert!((clipped - 1.0).abs() < 0.0001);
        assert_eq!(rms_level(&[f32::NAN, f32::INFINITY]), 0.0);
        assert_eq!(meter_bar_height(0.0), 4);
        assert_eq!(meter_bar_height(f32::NAN), 4);
        assert_eq!(meter_bar_height(1.0), 36);
        assert_eq!(meter_bar_height(-1.0), 4);
        assert_eq!(meter_bar_height(10.0), 36);
    }


}

// ---------- navigation & confirmation (S16 / S17) ----------

/// A screen's role in the navigation stack. The UI maps each screen variant to
/// one kind; new variants fall back to `Stacked` until explicitly classified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenKind {
    Root,
    Stacked,
    Transient,
}

pub const NAV_MAX_DEPTH: usize = 50;

/// Pure screen stack: root is always entry 0, back never pops the root and
/// depth is bounded to `NAV_MAX_DEPTH` history entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavStack<T> {
    entries: Vec<T>,
}

impl<T: Copy + PartialEq + Eq> NavStack<T> {
    pub fn new(root: T) -> Self {
        Self { entries: vec![root] }
    }

    pub fn from_entries(entries: Vec<T>) -> Option<Self> {
        if entries.is_empty() || entries.len() > NAV_MAX_DEPTH {
            None
        } else {
            Some(Self { entries })
        }
    }

    pub fn entries(&self) -> &[T] {
        &self.entries
    }

    pub fn current(&self) -> T {
        *self.entries.last().expect("nav stack never empty")
    }

    pub fn depth(&self) -> usize {
        self.entries.len()
    }

    pub fn is_root(&self) -> bool {
        self.entries.len() == 1
    }

    /// Pushes a new entry. When the stack is already at max depth the top is
    /// replaced instead of growing without bound; returns whether a new
    /// history entry must be pushed (`false` means replace the current entry).
    pub fn push(&mut self, screen: T) -> bool {
        if self.entries.len() >= NAV_MAX_DEPTH {
            if let Some(last) = self.entries.last_mut() {
                *last = screen;
            }
            false
        } else {
            self.entries.push(screen);
            true
        }
    }

    /// Replaces the current top entry (used by transient screens resolving to
    /// their result). Never changes the root.
    pub fn replace(&mut self, screen: T) {
        if let Some(last) = self.entries.last_mut() {
            *last = screen;
        }
    }

    /// Pops back to the previous screen. Returns `None` at the root, so the
    /// root can never be popped (Android back closes the app there).
    pub fn pop(&mut self) -> Option<T> {
        if self.entries.len() > 1 {
            self.entries.pop();
            Some(self.current())
        } else {
            None
        }
    }

    pub fn reset(&mut self, root: T) {
        self.entries.clear();
        self.entries.push(root);
    }
}

/// Truncates a stack back to the existing entry for `target`, returning the
/// new stack and how many history entries must be popped. Never adds a second
/// copy of `target` (S40 c).
pub fn return_to_screen<T: Copy + PartialEq + Eq>(
    stack: &NavStack<T>,
    target: T,
) -> Option<(NavStack<T>, usize)> {
    let entries = stack.entries();
    let position = entries.iter().rposition(|entry| *entry == target)?;
    let kept = entries[..=position].to_vec();
    let popped = entries.len() - kept.len();
    NavStack::from_entries(kept).map(|stack| (stack, popped))
}

/// Parses a serialized history state (`name|name|...`). Unknown, malformed,
/// over-deep or non-root-first states fall back to a root-only stack.
pub fn parse_nav_stack<T: Copy + PartialEq + Eq>(
    raw: Option<&str>,
    lookup: impl Fn(&str) -> Option<T>,
    root: T,
) -> NavStack<T> {
    let Some(raw) = raw else {
        return NavStack::new(root);
    };
    if raw.is_empty() {
        return NavStack::new(root);
    }
    let tokens: Vec<&str> = raw.split('|').collect();
    if tokens.len() > NAV_MAX_DEPTH {
        return NavStack::new(root);
    }
    let mut entries = Vec::with_capacity(tokens.len());
    for token in tokens {
        if token.is_empty() {
            return NavStack::new(root);
        }
        let Some(screen) = lookup(token) else {
            return NavStack::new(root);
        };
        entries.push(screen);
    }
    if entries.first() != Some(&root) {
        return NavStack::new(root);
    }
    NavStack::from_entries(entries).unwrap_or_else(|| NavStack::new(root))
}

/// State used by `needs_confirmation`: whether the current screen has unsaved
/// work, and whether the current analysis source is a text description.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavState {
    pub dirty: bool,
    pub source_is_text: bool,
}

/// Back/close on root never confirms; a transient screen always asks before
/// cancelling; a stacked screen asks only when it holds unsaved work.
pub fn needs_confirmation(kind: ScreenKind, state: NavState) -> bool {
    match kind {
        ScreenKind::Root => false,
        ScreenKind::Transient => true,
        ScreenKind::Stacked => state.dirty,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmReason {
    DiscardReview,
    CancelAnalysisPhoto,
    CancelAnalysisText,
    CancelAdd,
    CancelLookup,
    CancelLabel,
    DiscardManual,
    DiscardPlan,
    DiscardMeasurements,
    DiscardSettings,
    DiscardText,
    DiscardRoutineDraft,
    CancelRoutineGeneration,
    DeleteMeal,
    DeleteSavedProduct,
    RemoveDraftItem,
    CancelUpdateDownload,
    RemoveAllMachines,
    CloudLeaveSetup,
    CloudSignOut,
    CloudDeleteAccount,
    CloudLostPhrase,
    FreeAiDeactivate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmCopy {
    pub title: String,
    pub body: String,
    pub safe_label: String,
    pub danger_label: String,
}

/// Concrete Spanish copy for every S17 confirmation. Safe option always names
/// staying/continuing; destructive option always states the action itself.
pub fn confirm_copy(reason: ConfirmReason) -> ConfirmCopy {
    let (title, body, safe_label, danger_label) = match reason {
        ConfirmReason::DiscardReview => (
            "¿Descartar esta comida?",
            "Se pierde lo que acabas de reconocer y no se guarda en tu día.",
            "Seguir aquí",
            "Sí, descartar",
        ),
        ConfirmReason::CancelAnalysisPhoto => (
            "¿Cancelar el análisis?",
            "Se pierde la foto que acabas de tomar y no se guarda ninguna comida.",
            "Seguir analizando",
            "Sí, cancelar",
        ),
        ConfirmReason::CancelAnalysisText => (
            "¿Cancelar el análisis?",
            "Se pierde la descripción que escribiste y no se guarda ninguna comida.",
            "Seguir analizando",
            "Sí, cancelar",
        ),
        ConfirmReason::CancelAdd => (
            "¿Cancelar el nuevo alimento?",
            "Se descarta este intento y vuelves a la revisión con lo anterior intacto.",
            "Seguir aquí",
            "Sí, cancelar",
        ),
        ConfirmReason::CancelLookup => (
            "¿Cancelar la búsqueda?",
            "Se deja de buscar este producto y no se guarda ninguna comida.",
            "Seguir buscando",
            "Sí, cancelar",
        ),
        ConfirmReason::CancelLabel => (
            "¿Cancelar la lectura?",
            "Se pierde la lectura de la etiqueta en curso.",
            "Seguir leyendo",
            "Sí, cancelar",
        ),
        ConfirmReason::DiscardManual => (
            "¿Descartar este producto?",
            "Se pierden los datos del producto que escribiste y no se guardan.",
            "Seguir aquí",
            "Sí, descartar",
        ),
        ConfirmReason::DiscardPlan => (
            "¿Salir sin guardar tu plan?",
            "Se pierden los cambios de tu plan que no guardaste.",
            "Seguir aquí",
            "Sí, descartar",
        ),
        ConfirmReason::DiscardMeasurements => (
            "¿Salir sin guardar la medición?",
            "Se pierden los datos de la nueva medición que escribiste.",
            "Seguir aquí",
            "Sí, descartar",
        ),
        ConfirmReason::DiscardSettings => (
            "¿Salir sin guardar los ajustes?",
            "Se pierden los cambios de Ajustes que no guardaste.",
            "Seguir aquí",
            "Sí, descartar",
        ),
        ConfirmReason::DiscardText => (
            "¿Descartar la descripción?",
            "Se pierde lo que escribiste para estimar la comida.",
            "Seguir aquí",
            "Sí, descartar",
        ),
        ConfirmReason::DiscardRoutineDraft => (
            "¿Descartar la rutina nueva?",
            "Se pierde el borrador y seguirá tu rutina actual.",
            "Seguir aquí",
            "Sí, descartar",
        ),
        ConfirmReason::CancelRoutineGeneration => (
            "¿Cancelar la generación?",
            "Se descarta la rutina que está creando Gemini.",
            "Seguir esperando",
            "Sí, cancelar",
        ),
        ConfirmReason::DeleteMeal => (
            "¿Borrar esta comida?",
            "Se quita del día y devuelve las kcal a tu saldo de hoy.",
            "Seguir aquí",
            "Sí, borrar",
        ),
        ConfirmReason::DeleteSavedProduct => (
            "¿Borrar este producto?",
            "Se borra el producto guardado de este teléfono.",
            "Seguir aquí",
            "Sí, borrar",
        ),
        ConfirmReason::RemoveDraftItem => (
            "¿Quitar este alimento?",
            "Se quita de esta comida y se actualizan los totales.",
            "Seguir aquí",
            "Sí, quitar",
        ),
        ConfirmReason::CancelUpdateDownload => (
            "¿Cancelar la descarga?",
            "Si cancelas, esta actualización no se instalará.",
            "Seguir descargando",
            "Sí, cancelar",
        ),
        ConfirmReason::RemoveAllMachines => (
            "¿Quitar todas las máquinas?",
            "Se borra la lista de máquinas disponibles para la rutina.",
            "Conservar",
            "Sí, quitar todas",
        ),
        ConfirmReason::CloudLeaveSetup => (
            "¿Salir de la configuración de la nube?",
            "Se descartan las palabras y este inicio de cuenta. Tus datos de este teléfono no se tocan.",
            "Seguir aquí",
            "Sí, salir",
        ),
        ConfirmReason::CloudSignOut => (
            "¿Cerrar sesión?",
            "Se cierra la sesión en este teléfono. Tus datos del teléfono y de la nube se conservan; para volver necesitarás tu frase de 24 palabras.",
            "Seguir conectado",
            "Sí, cerrar sesión",
        ),
        ConfirmReason::CloudDeleteAccount => (
            "¿Borrar cuenta y nube?",
            "Se borra tu cuenta y todo lo que hay en la nube. Los datos de este teléfono no se tocan.",
            "Mejor no",
            "Sí, borrar cuenta y nube",
        ),
        ConfirmReason::CloudLostPhrase => (
            "¿Perdiste tu frase?",
            "Se borra tu cuenta y todo lo que hay en la nube, y se empieza de nuevo con lo de este teléfono. Los datos de este teléfono no se tocan.",
            "Mejor no",
            "Sí, borrar cuenta y nube",
        ),
        ConfirmReason::FreeAiDeactivate => (
            "¿Desactivar la IA gratis?",
            "Se borra tu permiso y la sesión de la IA gratis en este teléfono. Puedes activarla otra vez cuando quieras.",
            "Conservar",
            "Sí, desactivar",
        ),
    };
    ConfirmCopy {
        title: title.to_string(),
        body: body.to_string(),
        safe_label: safe_label.to_string(),
        danger_label: danger_label.to_string(),
    }
}

/// Whether a new confirmation dialog may open (double open is ignored).
pub fn confirm_can_open(already_open: bool) -> bool {
    !already_open
}

/// A pending dialog action is only valid on the exact screen/epoch it was
/// opened on. A request finishing or a screen change invalidates it.
pub fn confirm_request_is_valid(
    opened_screen: &str,
    current_screen: &str,
    opened_epoch: u64,
    current_epoch: u64,
) -> bool {
    opened_screen == current_screen && opened_epoch == current_epoch
}

/// A late async result is stale once the user cancelled or a newer request
/// started.
pub fn request_result_is_stale(job_seq: u64, current_seq: u64) -> bool {
    job_seq != current_seq
}

/// Rapid duplicate back presses are ignored while a history traversal is
/// still in flight.
pub fn can_start_back(pending: bool) -> bool {
    !pending
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopDecision {
    CloseDialogSafe,
    IgnoreResetIntermediate,
    ResetSettled,
    NoOp,
    AdoptCandidate,
    RestoreAndAskConfirm,
}

/// Pure decision for a `popstate` event (Android back or our `history.back()`).
pub fn decide_popstate(
    dialog_open: bool,
    resetting: bool,
    candidate_is_current: bool,
    bypass_confirm: bool,
    needs_confirmation: bool,
) -> PopDecision {
    if dialog_open {
        return PopDecision::CloseDialogSafe;
    }
    if resetting {
        return if candidate_is_current {
            PopDecision::ResetSettled
        } else {
            PopDecision::IgnoreResetIntermediate
        };
    }
    if candidate_is_current {
        return PopDecision::NoOp;
    }
    if bypass_confirm {
        return PopDecision::AdoptCandidate;
    }
    if needs_confirmation {
        PopDecision::RestoreAndAskConfirm
    } else {
        PopDecision::AdoptCandidate
    }
}

#[cfg(test)]
mod voice_ui_tests {
    use super::*;

    fn voice_model(id: &str, state: &str, selected: bool) -> VoiceModel {
        VoiceModel {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            language: "es".into(),
            size_bytes: 100_000_000,
            engine_type: "moonshine".into(),
            recommended: false,
            experimental: false,
            state: state.into(),
            progress: None,
            selected,
        }
    }

    #[test]
    fn voice_models_sort_recommended_first_experimental_last_and_stable() {
        let mut a = voice_model("normal-a", "not_installed", false);
        let mut r = voice_model("rec", "not_installed", false);
        r.recommended = true;
        let mut e = voice_model("exp", "not_installed", false);
        e.experimental = true;
        let b = voice_model("normal-b", "not_installed", false);
        let mut both = voice_model("both", "not_installed", false);
        both.recommended = true;
        both.experimental = true;
        let mut models = vec![a.clone(), e.clone(), b.clone(), both.clone(), r.clone()];
        sort_voice_models(&mut models);
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["both", "rec", "normal-a", "normal-b", "exp"]);
        let mut empty: Vec<VoiceModel> = Vec::new();
        sort_voice_models(&mut empty);
        assert!(empty.is_empty());
        a.experimental = true;
        let mut single = vec![a];
        sort_voice_models(&mut single);
        assert_eq!(single[0].id, "normal-a");
    }

    #[test]
    fn voice_card_state_maps_all_known_and_unknown_states() {
        assert_eq!(voice_card_state(&voice_model("a", "not_installed", false)), VoiceCardState::NotInstalled);
        assert_eq!(voice_card_state(&voice_model("a", "downloading", false)), VoiceCardState::Downloading);
        assert_eq!(voice_card_state(&voice_model("a", "installed", true)), VoiceCardState::InstalledSelected);
        assert_eq!(voice_card_state(&voice_model("a", "installed", false)), VoiceCardState::InstalledNotSelected);
        // Unknown or tampered state never looks installed; selected without installed is not ready.
        assert_eq!(voice_card_state(&voice_model("a", "weird", true)), VoiceCardState::NotInstalled);
        assert_eq!(voice_card_state(&voice_model("a", "", false)), VoiceCardState::NotInstalled);
        assert_eq!(voice_card_state(&voice_model("a", "not_installed", true)), VoiceCardState::NotInstalled);
        assert_eq!(voice_card_state(&voice_model("a", "downloading", true)), VoiceCardState::Downloading);
    }

    #[test]
    fn progress_percent_is_clamped_and_zero_total_is_safe() {
        assert_eq!(clamp_progress_percent(0, 100), 0);
        assert_eq!(clamp_progress_percent(50, 100), 50);
        assert_eq!(clamp_progress_percent(100, 100), 100);
        assert_eq!(clamp_progress_percent(250, 100), 100);
        assert_eq!(clamp_progress_percent(500, 0), 0);
        assert_eq!(clamp_progress_percent(0, 0), 0);
        assert_eq!(clamp_progress_percent(u64::MAX, u64::MAX), 100);
        assert_eq!(clamp_progress_percent(u64::MAX, 1), 100);
        assert_eq!(normalize_progress_pct(0), 0);
        assert_eq!(normalize_progress_pct(100), 100);
        assert_eq!(normalize_progress_pct(101), 100);
        assert_eq!(normalize_progress_pct(255), 100);
    }

    #[test]
    fn model_sizes_and_progress_use_decimal_mb_and_spanish_grouping() {
        assert_eq!(format_mb(50_846_902), "51 MB");
        assert_eq!(format_mb(639_387_718), "639 MB");
        assert_eq!(format_mb(488_251_891), "488 MB");
        assert_eq!(format_mb(1_500_000_000), "1.500 MB");
        assert_eq!(format_mb(0), "0 MB");
        assert_eq!(format_mb(999_999), "1 MB");
        assert_eq!(
            download_progress_label(42, 268_000_000, 639_387_718),
            "Descargando… 42 % · 268 de 639 MB"
        );
        assert_eq!(
            download_progress_label(255, 700_000_000, 639_387_718),
            "Descargando… 100 % · 700 de 639 MB"
        );
        assert_eq!(download_progress_label(10, 10, 0), "Descargando… 10 %");
        assert_eq!(download_progress_label(0, 0, 100), "Descargando… 0 % · 0 de 0 MB");
    }

    #[test]
    fn only_one_model_can_download_at_a_time() {
        let mut a = voice_model("a", "downloading", false);
        a.progress = Some(42);
        let b = voice_model("b", "not_installed", false);
        let c = voice_model("c", "installed", false);
        let models = vec![a, b, c];
        assert_eq!(active_download_id(&models).as_deref(), Some("a"));
        assert_eq!(download_gate(&models, "a"), DownloadGate::Busy("a".into()));
        assert_eq!(download_gate(&models, "b"), DownloadGate::Busy("a".into()));
        assert_eq!(download_gate(&models, "c"), DownloadGate::AlreadyInstalled);
        assert_eq!(download_gate(&models, "missing"), DownloadGate::Unknown);
        let idle = vec![voice_model("b", "not_installed", false)];
        assert_eq!(active_download_id(&idle), None);
        assert_eq!(download_gate(&idle, "b"), DownloadGate::Allow);
    }

    #[test]
    fn test_times_format_with_spanish_comma_and_zero_audio() {
        assert_eq!(format_seconds_from_ms(4_100), "4,1 s");
        assert_eq!(format_seconds_from_ms(1_800), "1,8 s");
        assert_eq!(format_seconds_from_ms(2_300), "2,3 s");
        assert_eq!(format_seconds_from_ms(12_500), "12,5 s");
        assert_eq!(format_seconds_from_ms(1_000), "1,0 s");
        assert_eq!(format_seconds_from_ms(0), "0,0 s");
        assert_eq!(format_seconds_from_ms(45), "0,0 s");
    }

    #[test]
    fn voice_dialog_copy_matches_design_and_uses_dto_sizes() {
        let whisper = VoiceModel {
            id: "whisper-small-int8".into(),
            name: "Whisper small".into(),
            size_bytes: 639_387_718,
            ..voice_model("whisper-small-int8", "downloading", false)
        };
        let cancel = cancel_download_dialog_copy(&whisper, 268_000_000);
        assert_eq!(cancel.title, "¿Cancelar la descarga?");
        assert_eq!(
            cancel.body,
            "Ya bajaste 268 MB de Whisper small. Si cancelas, esa descarga se pierde."
        );
        assert_eq!(cancel.safe, "Seguir descargando");
        assert_eq!(cancel.danger, "Sí, cancelar");

        let moonshine = VoiceModel {
            name: "Moonshine".into(),
            size_bytes: 64_000_000,
            ..voice_model("moonshine", "installed", true)
        };
        let delete = delete_model_dialog_copy(&moonshine);
        assert_eq!(delete.title, "¿Borrar Moonshine?");
        assert_eq!(
            delete.body,
            "Se liberan 64 MB. Si quieres dictar de nuevo tendrás que descargarlo otra vez."
        );
        assert_eq!(delete.safe, "Conservar el modelo");
        assert_eq!(delete.danger, "Sí, borrar");
        assert_ne!(cancel.safe, cancel.danger);
        assert_ne!(delete.safe, delete.danger);
    }

    #[test]
    fn dictation_requires_selected_installed_model() {
        assert!(!dictation_has_model(&[]));
        let mut not_sel = voice_model("a", "installed", false);
        assert!(!dictation_has_model(&[not_sel.clone()]));
        assert_eq!(voice_settings_summary(&[not_sel.clone()]), "Sin modelo");
        not_sel.selected = true;
        assert!(dictation_has_model(&[not_sel.clone()]));
        assert_eq!(voice_settings_summary(&[not_sel.clone()]), "a · en uso");
        let downloading_selected = voice_model("b", "downloading", true);
        assert!(!dictation_has_model(&[downloading_selected]));
        let installed_selected = voice_model("c", "installed", true);
        assert!(dictation_has_model(&[voice_model("a", "installed", true), installed_selected]));
        assert_eq!(DICTATION_NO_MODEL_MESSAGE, "Descarga un modelo de voz para dictar.");
        assert_eq!(DICTATION_GO_TO_VOICE_LABEL, "Ir a Dictado de voz");
    }

    #[test]
    fn progress_bytes_restore_from_list_or_event() {
        let mut model = voice_model("a", "downloading", false);
        model.size_bytes = 600_000_000;
        model.progress = Some(42);
        let (d, t) = progress_bytes_for_model(&model, None);
        assert_eq!(t, 600_000_000);
        assert_eq!(map_mb(d), "252 MB");
        let (d2, t2) = progress_bytes_for_model(&model, Some((268_000_000, 639_387_718)));
        assert_eq!((d2, t2), (268_000_000, 639_387_718));
        let (d3, t3) = progress_bytes_for_model(&model, Some((50_000_000, 0)));
        assert_eq!((d3, t3), (50_000_000, 600_000_000));
        model.progress = Some(255);
        let (d4, t4) = progress_bytes_for_model(&model, None);
        assert_eq!((d4, t4), (600_000_000, 600_000_000));
    }

    fn map_mb(bytes: u64) -> String {
        format_mb(bytes)
    }

}


#[cfg(test)]
mod nav_tests {
    use super::*;

    fn n(kcal: f64, protein_g: f64, carbs_g: f64, fat_g: f64) -> Nutrients {
        Nutrients { kcal, protein_g, carbs_g, fat_g }
    }

    fn screen(name: &str) -> Option<&'static str> {
        match name {
            "hoy" => Some("hoy"),
            "texto" => Some("texto"),
            "revisar" => Some("revisar"),
            "analizando" => Some("analizando"),
            "producto" => Some("producto"),
            _ => None,
        }
    }

    #[test]
    fn nav_stack_pushes_replaces_pops_and_never_pops_root() {
        let mut stack = NavStack::new("hoy");
        assert!(stack.is_root());
        assert_eq!(stack.pop(), None);
        assert_eq!(stack.current(), "hoy");

        assert!(stack.push("texto"));
        assert!(stack.push("revisar"));
        assert_eq!(stack.depth(), 3);
        assert_eq!(stack.current(), "revisar");

        stack.replace("error");
        assert_eq!(stack.entries(), &["hoy", "texto", "error"]);
        assert_eq!(stack.pop(), Some("texto"));
        assert_eq!(stack.pop(), Some("hoy"));
        assert_eq!(stack.pop(), None);
        assert_eq!(stack.pop(), None);

        stack.reset("hoy");
        assert_eq!(stack.entries(), &["hoy"]);
    }

    #[test]
    fn nav_stack_depth_is_bounded_at_fifty() {
        let mut stack = NavStack::new(0u16);
        for i in 1..200u16 {
            let before = stack.depth();
            let pushed = stack.push(i);
            assert!(stack.depth() <= NAV_MAX_DEPTH);
            if before >= NAV_MAX_DEPTH {
                assert!(!pushed);
            } else {
                assert!(pushed);
            }
        }
        assert_eq!(stack.depth(), NAV_MAX_DEPTH);
        assert_eq!(stack.current(), 199);
        assert_eq!(stack.entries()[0], 0);
        // Back forever still reaches the root, never panics or traps.
        while stack.pop().is_some() {}
        assert_eq!(stack.current(), 0);
        assert!(stack.is_root());
    }

    #[test]
    fn parse_nav_stack_rejects_tampered_states() {
        assert_eq!(parse_nav_stack(None, screen, "hoy").entries(), &["hoy"]);
        assert_eq!(parse_nav_stack(Some(""), screen, "hoy").entries(), &["hoy"]);
        assert_eq!(
            parse_nav_stack(Some("hoy|texto|revisar"), screen, "hoy").entries(),
            &["hoy", "texto", "revisar"]
        );
        for bad in [
            "texto",
            "revisar|hoy",
            "hoy|desconocido",
            "hoy||texto",
            "|hoy",
            "hoy|",
            "hoy|texto|texto|;drop",
            "{\"screen\":\"hoy\"}",
            "hoy|texto|null",
        ] {
            assert_eq!(
                parse_nav_stack(Some(bad), screen, "hoy").entries(),
                &["hoy"],
                "bad state {bad:?} must fall back to root"
            );
        }
        let too_deep = std::iter::once("hoy")
            .chain(std::iter::repeat_n("texto", NAV_MAX_DEPTH))
            .collect::<Vec<_>>()
            .join("|");
        assert_eq!(
            parse_nav_stack(Some(&too_deep), screen, "hoy").entries(),
            &["hoy"]
        );
        let max_depth = std::iter::once("hoy")
            .chain(std::iter::repeat_n("texto", NAV_MAX_DEPTH - 1))
            .collect::<Vec<_>>()
            .join("|");
        assert_eq!(
            parse_nav_stack(Some(&max_depth), screen, "hoy").depth(),
            NAV_MAX_DEPTH
        );
    }

    #[test]
    fn needs_confirmation_only_blocks_root_never_transients_or_dirty_stacked() {
        let clean = NavState::default();
        let dirty = NavState {
            dirty: true,
            source_is_text: true,
        };
        assert!(!needs_confirmation(ScreenKind::Root, clean));
        assert!(!needs_confirmation(ScreenKind::Root, dirty));
        assert!(needs_confirmation(ScreenKind::Transient, clean));
        assert!(needs_confirmation(ScreenKind::Transient, dirty));
        assert!(!needs_confirmation(ScreenKind::Stacked, clean));
        assert!(needs_confirmation(ScreenKind::Stacked, dirty));
    }

    #[test]
    fn confirm_copy_names_the_action_and_never_uses_acceptar() {
        let reasons = [
            ConfirmReason::DiscardReview,
            ConfirmReason::CancelAnalysisPhoto,
            ConfirmReason::CancelAnalysisText,
            ConfirmReason::CancelAdd,
            ConfirmReason::CancelLookup,
            ConfirmReason::CancelLabel,
            ConfirmReason::DiscardManual,
            ConfirmReason::DiscardPlan,
            ConfirmReason::DiscardMeasurements,
            ConfirmReason::DiscardSettings,
            ConfirmReason::DiscardText,
            ConfirmReason::DiscardRoutineDraft,
            ConfirmReason::CancelRoutineGeneration,
            ConfirmReason::DeleteMeal,
            ConfirmReason::DeleteSavedProduct,
            ConfirmReason::RemoveDraftItem,
            ConfirmReason::CancelUpdateDownload,
            ConfirmReason::RemoveAllMachines,
            ConfirmReason::CloudLeaveSetup,
            ConfirmReason::CloudSignOut,
            ConfirmReason::CloudDeleteAccount,
            ConfirmReason::CloudLostPhrase,
            ConfirmReason::FreeAiDeactivate,
        ];
        for reason in reasons {
            let copy = confirm_copy(reason);
            assert!(copy.title.starts_with('¿') && copy.title.ends_with('?'), "{reason:?}");
            assert!(!copy.body.trim().is_empty(), "{reason:?}");
            assert!(!copy.safe_label.trim().is_empty(), "{reason:?}");
            assert!(!copy.danger_label.trim().is_empty(), "{reason:?}");
            assert_ne!(copy.safe_label, copy.danger_label, "{reason:?}");
            assert!(!copy.danger_label.to_lowercase().contains("aceptar"), "{reason:?}");
            assert!(!copy.safe_label.to_lowercase().contains("aceptar"), "{reason:?}");
            match reason {
                ConfirmReason::DeleteMeal
                | ConfirmReason::DeleteSavedProduct => assert!(
                    copy.danger_label == "Sí, borrar",
                    "{reason:?}"
                ),
                ConfirmReason::RemoveAllMachines => {
                    assert_eq!(copy.danger_label, "Sí, quitar todas", "{reason:?}")
                }
                ConfirmReason::RemoveDraftItem => {
                    assert_eq!(copy.danger_label, "Sí, quitar", "{reason:?}")
                }
                ConfirmReason::CancelAnalysisPhoto
                | ConfirmReason::CancelAnalysisText
                | ConfirmReason::CancelAdd
                | ConfirmReason::CancelLookup
                | ConfirmReason::CancelLabel
                | ConfirmReason::CancelRoutineGeneration
                | ConfirmReason::CancelUpdateDownload => {
                    assert_eq!(copy.danger_label, "Sí, cancelar", "{reason:?}")
                }
                ConfirmReason::CloudLeaveSetup => {
                    assert_eq!(copy.danger_label, "Sí, salir", "{reason:?}")
                }
                ConfirmReason::CloudSignOut => {
                    assert_eq!(copy.danger_label, "Sí, cerrar sesión", "{reason:?}")
                }
                ConfirmReason::CloudDeleteAccount
                | ConfirmReason::CloudLostPhrase => {
                    assert_eq!(copy.danger_label, "Sí, borrar cuenta y nube", "{reason:?}")
                }
                ConfirmReason::FreeAiDeactivate => {
                    assert_eq!(copy.danger_label, "Sí, desactivar", "{reason:?}")
                }
                _ => assert_eq!(copy.danger_label, "Sí, descartar", "{reason:?}"),
            }
        }
        let review = confirm_copy(ConfirmReason::DiscardReview);
        assert_eq!(review.title, "¿Descartar esta comida?");
        assert_eq!(review.safe_label, "Seguir aquí");
        assert_eq!(review.danger_label, "Sí, descartar");
    }

    #[test]
    fn confirmation_gate_handles_double_open_stale_screen_and_late_cancel() {
        assert!(confirm_can_open(false));
        assert!(!confirm_can_open(true));

        assert!(confirm_request_is_valid("analizando", "analizando", 4, 4));
        assert!(!confirm_request_is_valid("analizando", "revisar", 4, 4));
        assert!(!confirm_request_is_valid("analizando", "analizando", 4, 5));
        assert!(!confirm_request_is_valid("revisar", "hoy", 4, 6));

        assert!(!request_result_is_stale(7, 7));
        assert!(request_result_is_stale(7, 8));
        assert!(request_result_is_stale(8, 7));

        assert!(can_start_back(false));
        assert!(!can_start_back(true));
    }

    #[test]
    fn popstate_decisions_handle_dialog_open_reset_bypass_and_confirmation() {
        assert_eq!(
            decide_popstate(true, false, false, false, true),
            PopDecision::CloseDialogSafe
        );
        assert_eq!(
            decide_popstate(false, true, true, false, false),
            PopDecision::ResetSettled
        );
        assert_eq!(
            decide_popstate(false, true, false, false, true),
            PopDecision::IgnoreResetIntermediate
        );
        assert_eq!(
            decide_popstate(false, false, true, false, false),
            PopDecision::NoOp
        );
        assert_eq!(
            decide_popstate(false, false, false, true, true),
            PopDecision::AdoptCandidate
        );
        assert_eq!(
            decide_popstate(false, false, false, false, true),
            PopDecision::RestoreAndAskConfirm
        );
        assert_eq!(
            decide_popstate(false, false, false, false, false),
            PopDecision::AdoptCandidate
        );
    }

    #[test]
    fn every_kind_back_to_root_after_confirmation_never_traps() {
        for kind in [ScreenKind::Root, ScreenKind::Stacked, ScreenKind::Transient] {
            for dirty in [false, true] {
                let mut stack = NavStack::new("hoy");
                if kind != ScreenKind::Root {
                    stack.push("screen");
                }
                let state = NavState { dirty, source_is_text: false };
                let confirmation = needs_confirmation(kind, state);
                if confirmation {
                    // The dialog stays safe until the user explicitly confirms.
                    assert!(stack.depth() >= 1);
                    // After confirmation, back proceeds to the root.
                }
                if kind != ScreenKind::Root {
                    assert_eq!(stack.pop(), Some("hoy"));
                } else {
                    assert_eq!(stack.pop(), None);
                }
                assert_eq!(stack.current(), "hoy");
            }
        }
    }

    #[test]
    fn unit_kind_parse_is_lenient_and_defaults_to_grams() {
        for raw in ["g", "G", " g ", "gramos", "GR", "", "  ", "\t", "L", "l", "oz", "g/ml", "mlg"] {
            assert_eq!(UnitKind::parse(raw), UnitKind::G, "{raw:?}");
        }
        for raw in ["ml", "ML", " mL ", "\tml\n", "Ml", "mL"] {
            assert_eq!(UnitKind::parse(raw), UnitKind::Ml, "{raw:?}");
        }
        // Fullwidth unicode and control characters are not the ASCII unit.
        assert_eq!(UnitKind::parse("ｍｌ"), UnitKind::G);
        assert_eq!(UnitKind::parse("ml\u{0000}"), UnitKind::G);
        assert_eq!(UnitKind::parse("\u{200B}ml"), UnitKind::G);
        assert_eq!(UnitKind::parse(" ml\u{00A0}"), UnitKind::Ml);
    }

    #[test]
    fn unit_kind_short_and_per100_labels() {
        assert_eq!(UnitKind::G.short(), "g");
        assert_eq!(UnitKind::Ml.short(), "ml");
        assert_eq!(UnitKind::G.per_100_label(), "por 100 g");
        assert_eq!(UnitKind::Ml.per_100_label(), "por 100 ml");
        assert_eq!(UnitKind::G.per_100_spoken(), "por 100 gramos");
        assert_eq!(UnitKind::Ml.per_100_spoken(), "por 100 mililitros");
    }

    #[test]
    fn unit_spoken_handles_singular_plural_zero_and_negatives() {
        for unit in [UnitKind::G, UnitKind::Ml] {
            let (sing, plur) = match unit {
                UnitKind::G => ("gramo", "gramos"),
                UnitKind::Ml => ("mililitro", "mililitros"),
            };
            assert_eq!(unit.spoken(0.0), format!("0 {plur}"));
            assert_eq!(unit.spoken(1.0), format!("1 {sing}"));
            assert_eq!(unit.spoken(1.04), format!("1 {sing}"));
            assert_eq!(unit.spoken(0.5), format!("0,5 {plur}"));
            assert_eq!(unit.spoken(1000.0), format!("1.000 {plur}"));
            assert_eq!(unit.spoken(12.5), format!("12,5 {plur}"));
            assert_eq!(unit.spoken(-1.0), format!("menos 1 {sing}"));
            assert_eq!(unit.spoken(-5.0), format!("menos 5 {plur}"));
            assert_eq!(unit.spoken(-0.0), format!("0 {plur}"));
            assert_eq!(unit.spoken(f64::NAN), format!("0 {plur}"));
            assert_eq!(unit.spoken(f64::INFINITY), format!("0 {plur}"));
            assert_eq!(unit.spoken(f64::NEG_INFINITY), format!("0 {plur}"));
        }
    }

    #[test]
    fn amount_label_uses_the_item_unit_and_sanitizes_the_name() {
        assert_eq!(amount_label("Agua", UnitKind::Ml), "Mililitros de Agua");
        assert_eq!(amount_label("Arroz", UnitKind::G), "Gramos de Arroz");
        assert_eq!(amount_label("  Agua\nfría\u{0007} ", UnitKind::Ml), "Mililitros de Agua fría");
        assert_eq!(amount_label("", UnitKind::G), "Gramos");
        assert_eq!(amount_label("   ", UnitKind::Ml), "Mililitros");
        assert_eq!(amount_label("🍵", UnitKind::Ml), "Mililitros de 🍵");
    }

    #[test]
    fn per100_ml_messages_only_change_the_food_unit() {
        assert_eq!(manual_validation_message(MANUAL_KCAL_REQUIRED, UnitKind::G), MANUAL_KCAL_REQUIRED);
        assert_eq!(
            manual_validation_message(MANUAL_KCAL_REQUIRED, UnitKind::Ml),
            "Las calorías por 100 ml son obligatorias."
        );
        assert_eq!(
            manual_validation_message(MANUAL_KCAL_RANGE, UnitKind::Ml),
            "Las calorías por 100 ml deben estar entre 0 y 950."
        );
        assert_eq!(
            manual_validation_message(MANUAL_SERVING_RANGE, UnitKind::Ml),
            "La porción debe ser mayor que 0 y hasta 2000 ml."
        );
        assert_eq!(
            manual_validation_message(MANUAL_MACRO_RANGE, UnitKind::Ml),
            "Los macronutrientes por 100 ml deben estar entre 0 y 100 g."
        );
    }

    #[test]
    fn validate_manual_product_for_ml_returns_ml_errors_and_unit() {
        let base = ManualFormValues {
            name: "Jugo de naranja".into(),
            kcal: "45".into(),
            serving: "250".into(),
            ..Default::default()
        };
        let ok = validate_manual_product(&base, UnitKind::Ml).unwrap();
        assert_eq!(ok.unit, UnitKind::Ml);
        assert_eq!(ok.serving_g, Some(250.0));

        let errors = validate_manual_product(
            &ManualFormValues {
                name: "Jugo".into(),
                kcal: "".into(),
                serving: "2500".into(),
                protein: "101".into(),
                ..Default::default()
            },
            UnitKind::Ml,
        )
        .unwrap_err();
        assert_eq!(
            manual_field_error(&errors, ManualField::Kcal).as_deref(),
            Some("Las calorías por 100 ml son obligatorias.")
        );
        assert_eq!(
            manual_field_error(&errors, ManualField::Serving).as_deref(),
            Some("La porción debe ser mayor que 0 y hasta 2000 ml.")
        );
        assert_eq!(
            manual_field_error(&errors, ManualField::Protein).as_deref(),
            Some("Los macronutrientes por 100 ml deben estar entre 0 y 100 g.")
        );
    }

    #[test]
    fn quantity_options_and_package_note_follow_ml_unit() {
        let full = quantity_options(Some(15.0), Some(400.0), UnitKind::Ml);
        assert_eq!(
            full.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(),
            vec!["1 porción · 15 ml", "Otro", "Todo · 400 ml"]
        );
        assert_eq!(
            product_grams_note(Some(400.0), UnitKind::Ml).as_deref(),
            Some("de 400 ml del envase")
        );
        assert_eq!(
            product_grams_note(Some(400.0), UnitKind::G).as_deref(),
            Some("de 400 g del envase")
        );
    }

    #[test]
    fn spoken_readings_use_ml_for_liquid_items() {
        assert_eq!(
            review_item_reading("Agua", 250.0, UnitKind::Ml, 0.0, false),
            "Agua: 250 mililitros, 0 kilocalorías"
        );
        assert_eq!(
            review_item_reading("Jugo", 1.0, UnitKind::Ml, 1.0, true),
            "Jugo: 1 mililitro, 1 kilocaloría, modificado sin guardar"
        );
        assert_eq!(
            review_item_reading("Agua", 250.0, UnitKind::G, 0.0, false),
            "Agua: 250 gramos, 0 kilocalorías"
        );
        assert_eq!(
            product_found_announcement("Jugo de naranja", 45.0, UnitKind::Ml),
            "Producto encontrado: Jugo de naranja, 45 kilocalorías por 100 mililitros"
        );
        assert_eq!(
            product_found_announcement("Leche", 1.0, UnitKind::Ml),
            "Producto encontrado: Leche, 1 kilocaloría por 100 mililitros"
        );
    }

    #[test]
    fn draft_item_keeps_its_unit_when_scaled() {
        let item = DraftItem::with_unit("Agua", 250.0, UnitKind::Ml, n(0.0, 0.0, 0.0, 0.0));
        assert_eq!(item.unit, UnitKind::Ml);
        assert_eq!(item.grams(), 250.0);
        let milk = DraftItem::with_unit("Leche", 200.0, UnitKind::Ml, n(120.0, 6.0, 10.0, 6.0));
        assert_eq!(milk.unit, UnitKind::Ml);
        assert_eq!(milk.nutrients().kcal, 120.0);
        assert_eq!(DraftItem::with_unit("Arroz", 100.0, UnitKind::G, n(130.0, 2.7, 28.0, 0.3)).unit, UnitKind::G);
    }


    #[test]
    fn s23_bodyweight_duration_unit_and_zero_rest_label() {
        // Bodyweight hides the kg field like cardio/mobility, keeps its dose.
        assert!(!exercise_has_weight("bodyweight"));
        assert_eq!(exercise_dose_line_for_kind("bodyweight", 3, "12"), "3 × 12");

        // Bare cardio duration numbers get a "min" unit, including whitespace and decimals.
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, "45"), "45 min");
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, "  45  "), "45 min");
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, "45,5"), "45,5 min");
        assert_eq!(exercise_dose_line_for_kind("cardio", 3, "45"), "3 × 45 min");
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, "20 min"), "20 min");
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, "5 km"), "5 km");
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, ""), "—");
        assert_eq!(exercise_dose_line_for_kind("cardio", 1, "45 s"), "45 s");
        assert_eq!(exercise_dose_line_for_kind("strength", 3, "45"), "3 × 45");
        // Mobility must not get a min suffix.
        assert_eq!(exercise_dose_line_for_kind("mobility", 1, "45"), "1 × 45");

        // Rest label is hidden only for cardio/mobility with exactly 0 s.
        assert_eq!(exercise_rest_line_for_kind("cardio", Some(0)), None);
        assert_eq!(exercise_rest_line_for_kind("mobility", Some(0)), None);
        assert_eq!(exercise_rest_line_for_kind("cardio", Some(60)), Some("60 s descanso".into()));
        assert_eq!(exercise_rest_line_for_kind("mobility", None), Some("—".into()));
        assert_eq!(exercise_rest_line_for_kind("bodyweight", Some(0)), Some("0 s descanso".into()));
        assert_eq!(exercise_rest_line_for_kind("strength", Some(0)), Some("0 s descanso".into()));

        // Spoken labels: bodyweight omits weight; cardio bare number speaks "min".
        let bodyweight = exercise_reading_for_kind(
            "bodyweight",
            "Puente de glúteos",
            3,
            "12",
            Some(60),
            Some(120.0),
        );
        assert_eq!(bodyweight, "Puente de glúteos: 3 series de 12; descanso de 60 segundos");
        assert!(!bodyweight.to_lowercase().contains("kg"));
        assert!(!bodyweight.to_lowercase().contains("peso"));

        let cardio = exercise_reading_for_kind(
            "cardio",
            "Caminata",
            1,
            "45",
            Some(0),
            None,
        );
        assert_eq!(cardio, "Caminata: 45 min; sin descanso");
        assert!(!cardio.to_lowercase().contains("kg"));
    }
}


#[cfg(test)]
mod source_tests {
    use super::*;

    #[test]
    fn source_chip_labels_are_spanish() {
        let researched = FoodSource::Researched {
            title: "Tabla".into(),
            url: "https://example.org/a".into(),
        };
        assert_eq!(source_chip_label(&researched), "Investigado");
        assert_eq!(source_chip_label(&FoodSource::Estimated), "Estimado");
    }

    #[test]
    fn source_urls_only_accept_http_and_https() {
        assert!(is_http_source_url("https://example.org/a"));
        assert!(is_http_source_url("http://example.org/a?b=1"));
        for bad in [
            "",
            "javascript:alert(1)",
            "data:text/html,hi",
            "file:///etc/passwd",
            "https://",
            "https:///x",
            "https://exa mple.org",
        ] {
            assert!(!is_http_source_url(bad), "{bad:?}");
        }
    }

    #[test]
    fn review_reading_mentions_source_and_keeps_legacy_reading() {
        let base = review_item_reading("Arroz", 150.0, UnitKind::G, 195.0, false);
        let researched = review_item_reading_with_source(
            "Arroz",
            150.0,
            UnitKind::G,
            195.0,
            false,
            Some(&FoodSource::Researched {
                title: "Tabla".into(),
                url: "https://example.org/a".into(),
            }),
        );
        assert_eq!(researched, format!("{base}, investigado en la web"));
        let estimated = review_item_reading_with_source(
            "Arroz",
            150.0,
            UnitKind::G,
            195.0,
            false,
            Some(&FoodSource::Estimated),
        );
        assert_eq!(estimated, format!("{base}, estimado"));
        assert_eq!(
            review_item_reading_with_source("Arroz", 150.0, UnitKind::G, 195.0, false, None),
            base
        );
    }
}

#[cfg(test)]
mod history_ui_tests {
    use super::*;

    #[test]
    fn history_labels_and_readings() {
        assert_eq!(history_average_label(Some(2013.4)), "2.013 kcal");
        assert_eq!(history_average_label(None), "—");
        assert_eq!(history_streak_label(0), "0 días");
        assert_eq!(history_streak_label(1), "1 día");
        assert_eq!(history_streak_label(2), "2 días");
        assert_eq!(history_status_label(HistoryDayStatus::InGoal), "En meta");
        assert_eq!(history_status_label(HistoryDayStatus::Over(200.0)), "Pasaste +200");
        assert_eq!(history_status_label(HistoryDayStatus::NoLog), "Sin registro");
        assert_eq!(
            history_day_reading("2026-12-18", Some(1750.0), HistoryDayStatus::InGoal),
            "18 de diciembre: 1.750 kcal, En meta"
        );
        assert_eq!(
            history_day_reading("2026-12-18", None, HistoryDayStatus::NoLog),
            "18 de diciembre: Sin registro"
        );
    }

    #[test]
    fn history_chart_handles_empty_single_and_over_days() {
        let empty = history_chart_layout(&[], 0);
        assert!(empty.empty);
        assert!(empty.bars.is_empty());

        let single = history_chart_layout(
            &[
                HistoryChartDay {
                    date: "2026-12-18".into(),
                    kcal: Some(1500.0),
                    goal_kcal: 2000.0,
                    over: false,
                },
                HistoryChartDay {
                    date: "2026-12-19".into(),
                    kcal: None,
                    goal_kcal: 2000.0,
                    over: false,
                },
            ],
            0,
        );
        assert!(!single.empty);
        assert_eq!(single.bars.len(), 1);
        assert!(!single.bars[0].over);
        assert!((single.bars[0].height - (130.0 - 20.0) * 0.75).abs() < 0.11);
        assert_eq!(single.goal_label, "Meta 2.000");
        assert_eq!(single.aria_label, "Calorías diarias del 18 dic al 19 dic; meta de 2.000 kcal; 0 días por encima de la meta");

        let over = history_chart_layout(
            &[HistoryChartDay {
                date: "2026-12-18".into(),
                kcal: Some(2500.0),
                goal_kcal: 2000.0,
                over: true,
            }],
            1,
        );
        assert!(over.bars[0].over);
        assert!((over.bars[0].y - 20.0).abs() < 0.11);
        assert!(over.aria_label.contains("1 día por encima de la meta"));
    }
}

#[cfg(test)]
mod routine_carousel_tests {
    use super::*;

    #[test]
    fn carousel_handles_zero_cards_without_panicking() {
        assert_eq!(carousel_clamp_index(0, 0), 0);
        assert_eq!(carousel_clamp_index(7, 0), 0);
        assert_eq!(carousel_step(3, 1, 0), 0);
        assert_eq!(carousel_step(3, -1, 0), 0);
        assert_eq!(carousel_counter_text(0, 0), "0 de 0");
        assert_eq!(carousel_index_from_scroll(120.0, 300.0, 0), 0);
        assert!(carousel_image_plan::<&str>(&[], 0).is_empty());
    }

    #[test]
    fn carousel_single_card_stays_on_card_one() {
        assert_eq!(carousel_clamp_index(0, 1), 0);
        assert_eq!(carousel_clamp_index(4, 1), 0);
        assert_eq!(carousel_step(0, -1, 1), 0);
        assert_eq!(carousel_step(0, 1, 1), 0);
        assert_eq!(carousel_counter_text(0, 1), "1 de 1");
        assert_eq!(carousel_counter_text(9, 1), "1 de 1");
        assert_eq!(carousel_index_from_scroll(999.0, 300.0, 1), 0);
    }

    #[test]
    fn carousel_clamps_out_of_range_indices() {
        assert_eq!(carousel_clamp_index(99, 6), 5);
        assert_eq!(carousel_step(99, 1, 6), 5);
        assert_eq!(carousel_step(99, -1, 6), 4);
        assert_eq!(carousel_step(0, -1, 6), 0);
        assert_eq!(carousel_step(4, 1, 6), 5);
        assert_eq!(carousel_counter_text(99, 6), "6 de 6");
        assert_eq!(carousel_index_from_scroll(5000.0, 300.0, 6), 5);
        assert_eq!(carousel_index_from_scroll(-50.0, 300.0, 6), 0);
    }

    #[test]
    fn carousel_counter_text_is_one_based() {
        assert_eq!(carousel_counter_text(0, 6), "1 de 6");
        assert_eq!(carousel_counter_text(2, 6), "3 de 6");
        assert_eq!(carousel_counter_text(5, 6), "6 de 6");
        assert_eq!(carousel_counter_text(1, 2), "2 de 2");
    }

    #[test]
    fn carousel_resets_only_when_the_day_changes() {
        assert_eq!(carousel_index_for_day_change(1, 1, 3), 3);
        assert_eq!(carousel_index_for_day_change(1, 2, 3), 0);
        assert_eq!(carousel_index_for_day_change(2, 0, 4), 0);
        assert_eq!(carousel_index_for_day_change(0, 0, 0), 0);
    }

    #[test]
    fn carousel_scroll_rounds_to_nearest_card_and_ignores_bad_widths() {
        assert_eq!(carousel_index_from_scroll(0.0, 300.0, 5), 0);
        assert_eq!(carousel_index_from_scroll(149.0, 300.0, 5), 0);
        assert_eq!(carousel_index_from_scroll(151.0, 300.0, 5), 1);
        assert_eq!(carousel_index_from_scroll(300.0, 300.0, 5), 1);
        assert_eq!(carousel_index_from_scroll(1200.0, 300.0, 5), 4);
        assert_eq!(carousel_index_from_scroll(300.0, 0.0, 5), 0);
        assert_eq!(carousel_index_from_scroll(f64::NAN, 300.0, 5), 0);
    }

    #[test]
    fn carousel_card_and_image_labels_are_spanish() {
        assert_eq!(
            carousel_card_aria_label(2, 6, " Press de banca "),
            "Ejercicio 3 de 6: Press de banca"
        );
        assert_eq!(carousel_final_aria_label(), "Final: progresión y ajustes");
        assert_eq!(
            carousel_image_alt("Press de banca", 0),
            "Referencia: Press de banca, inicio"
        );
        assert_eq!(
            carousel_image_alt("Press de banca", 1),
            "Referencia: Press de banca, final"
        );
        assert_eq!(
            carousel_image_alt("Press de banca", 9),
            "Referencia: Press de banca, final"
        );
    }

    #[test]
    fn image_plan_loads_visible_and_adjacent_cards_only() {
        let refs = [
            Some("a"),
            Some("b"),
            Some("c"),
            Some("d"),
            Some("e"),
        ];
        assert_eq!(
            carousel_image_plan(&refs, 2),
            vec![
                ("b".to_string(), 0),
                ("b".to_string(), 1),
                ("c".to_string(), 0),
                ("c".to_string(), 1),
                ("d".to_string(), 0),
                ("d".to_string(), 1),
            ]
        );
        assert_eq!(
            carousel_image_plan(&refs, 0),
            vec![
                ("a".to_string(), 0),
                ("a".to_string(), 1),
                ("b".to_string(), 0),
                ("b".to_string(), 1),
            ]
        );
        // Final card (index == exercise count) only keeps the last exercise adjacent.
        assert_eq!(
            carousel_image_plan(&refs, 5),
            vec![("e".to_string(), 0), ("e".to_string(), 1)]
        );
        assert!(carousel_image_plan(&refs, 99).is_empty());
    }

    #[test]
    fn image_plan_deduplicates_reference_ids_and_skips_missing_ones() {
        let refs = [Some("a"), Some("a"), Some("b")];
        assert_eq!(
            carousel_image_plan(&refs, 1),
            vec![
                ("a".to_string(), 0),
                ("a".to_string(), 1),
                ("b".to_string(), 0),
                ("b".to_string(), 1),
            ]
        );
        let gaps = [None, Some("b"), None];
        assert_eq!(
            carousel_image_plan(&gaps, 1),
            vec![("b".to_string(), 0), ("b".to_string(), 1)]
        );
        let owned = [Some("pushup".to_string()), Some("pushup".to_string())];
        assert_eq!(
            carousel_image_plan(&owned, 0),
            vec![
                ("pushup".to_string(), 0),
                ("pushup".to_string(), 1),
            ]
        );
        let empty_ids = [Some(""), Some("   ")];
        assert!(carousel_image_plan(&empty_ids, 0).is_empty());
    }
}

#[cfg(test)]
mod backup_ui_tests {
    use super::*;

    #[test]
    fn export_message_reports_skipped_photos_and_rows() {
        assert_eq!(export_result_message(false, 0, 0), "Copia exportada.");
        assert_eq!(
            export_result_message(false, 2, 0),
            "Copia exportada. No se incluyeron 2 fotos dañadas."
        );
        assert_eq!(
            export_result_message(true, 1, 1),
            "Copia lista para compartir. No se incluyó 1 foto dañada. No se incluyó 1 fila dañada."
        );
    }

    #[test]
    fn backup_copy_helpers_format_span_and_counts() {
        assert_eq!(backup_period_label(Some("2026-11-18"), Some("2026-12-21")), "18 nov – 21 dic");
        assert_eq!(backup_photo_note(38, 24_000_000), "38 fotos · unos 24 MB. Sin ellas el archivo pesa mucho menos.");
        assert_eq!(backup_photo_note(1, 500_000), "1 foto · menos de 1 MB. Sin ellas el archivo pesa mucho menos.");
        assert!(export_password_values(true, "short", "short").is_err());
        assert!(export_password_values(true, "clave-segura", "otra-cosa").is_err());
        assert_eq!(
            export_password_values(true, "clave-segura", "clave-segura").unwrap().as_deref(),
            Some("clave-segura")
        );
    }

    #[test]
    fn machine_helpers_normalize_merge_and_validate() {
        assert_eq!(
            normalize_machine_names(&[
                "  Prensa   de piernas ".into(),
                "polea alta".into(),
                "PRENSA DE PIERNAS".into(),
                "".into(),
                "Polea\talta".into(),
                "Máquina 🏋️‍♀️ con e\u{301}".into(),
            ]),
            vec![
                "Prensa de piernas".to_string(),
                "polea alta".to_string(),
                "Máquina 🏋️‍♀️ con e\u{301}".to_string(),
            ]
        );
        let merged = merge_machine_names(
            &["Mi prensa editada".into(), "Polea alta".into()],
            &["polea ALTA".into(), "Prensa de piernas".into(), "  ".into()],
        );
        assert_eq!(
            merged,
            vec!["Mi prensa editada", "Polea alta", "Prensa de piernas"]
        );
        let capped = merge_machine_names(
            &(0..40).map(|i| format!("Máquina {i}")).collect::<Vec<_>>(),
            &["Nueva".into()],
        );
        assert_eq!(capped.len(), 40);
        assert!(!capped.iter().any(|m| m == "Nueva"));
        assert_eq!(
            machine_found_status(5),
            "Encontramos 5 máquinas. Revisa la lista antes de crear la rutina."
        );
        assert_eq!(
            machine_found_status(1),
            "Encontramos 1 máquina. Revisa la lista antes de crear la rutina."
        );
        assert_eq!(machine_batch_note(6), None);
        assert_eq!(
            machine_batch_note(7).as_deref(),
            Some("Solo usamos las primeras 6 fotos.")
        );

        let base = RoutinePrefs::default();
        let prefs = RoutinePrefs {
            machines: vec!["  Prensa   de piernas ".into(), "PRENSA DE PIERNAS".into()],
            ..base.clone()
        };
        let normalized = validate_routine_prefs(&prefs).unwrap();
        assert_eq!(normalized.machines, vec!["Prensa de piernas"]);
        assert!(routine_prefs_changed(&base, &normalized));
        assert!(!routine_prefs_changed(
            &RoutinePrefs { machines: vec!["Prensa de piernas".into()], ..base.clone() },
            &RoutinePrefs { machines: vec!["  Prensa   de piernas ".into()], ..base.clone() }
        ));
        for bad in [
            RoutinePrefs { machines: (0..41).map(|i| format!("Máquina {i}")).collect(), ..base.clone() },
            RoutinePrefs { machines: vec!["x".repeat(81)], ..base.clone() },
        ] {
            let err = validate_routine_prefs(&bad).unwrap_err();
            assert!(err.contains("40") || err.contains("80"), "{err}");
        }
        assert!(validate_routine_prefs(&RoutinePrefs {
            machines: vec!["á".repeat(80)],
            ..base.clone()
        }).is_ok());
        let control = RoutinePrefs { machines: vec!["Prensa\u{7}".into()], ..base };
        assert!(validate_routine_prefs(&control).is_err());
    }

    #[test]
    fn machine_confirm_copy_keeps_safe_option_first() {
        let copy = confirm_copy(ConfirmReason::RemoveAllMachines);
        assert_eq!(copy.title, "¿Quitar todas las máquinas?");
        assert_eq!(copy.safe_label, "Conservar");
        assert_eq!(copy.danger_label, "Sí, quitar todas");
    }

}

#[cfg(test)]
mod s40_ui_tests {
    use super::*;

    fn n(kcal: f64) -> Nutrients {
        Nutrients { kcal, protein_g: 0.0, carbs_g: 0.0, fat_g: 0.0 }
    }

    #[test]
    fn append_keeps_edited_items_and_duplicates_are_separate_rows() {
        let mut first = DraftItem::with_unit("Chocolate", 30.0, UnitKind::G, n(140.0));
        first.set_grams_text("45".into());
        let existing = vec![first.clone()];
        let second = DraftItem::with_unit("Chocolate", 30.0, UnitKind::G, n(140.0));
        let merged = append_draft_items(&existing, vec![second]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].grams_text, "45");
        assert_eq!(merged[0].grams(), 45.0);
        assert_eq!(merged[1].name, "Chocolate");
        assert_eq!(merged[1].grams(), 30.0);
        assert!(!merged[1].is_changed());
        let total: f64 = merged.iter().map(|item| item.nutrients().kcal).sum();
        assert!((total - 350.0).abs() < 1e-9, "{total}");
    }

    #[test]
    fn remove_middle_item_keeps_other_rows_and_never_removes_the_last() {
        let items = vec![
            DraftItem::with_unit("A", 10.0, UnitKind::G, n(10.0)),
            DraftItem::with_unit("B", 20.0, UnitKind::G, n(20.0)),
            DraftItem::with_unit("C", 30.0, UnitKind::G, n(30.0)),
        ];
        let mut draft = items;
        assert!(remove_draft_item(&mut draft, 1));
        let names: Vec<&str> = draft.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["A", "C"]);
        assert!(!remove_draft_item(&mut draft, 5));
        assert!(remove_draft_item(&mut draft, 0));
        assert_eq!(draft.len(), 1);
        assert!(!remove_draft_item(&mut draft, 0));
        assert_eq!(draft.len(), 1);
    }

    #[test]
    fn meal_photo_prefers_first_user_photo_then_first_product_photo() {
        assert_eq!(choose_meal_photo(Some("user1"), Some("prod1")), Some("user1".into()));
        assert_eq!(choose_meal_photo(Some("user1"), None), Some("user1".into()));
        assert_eq!(choose_meal_photo(None, Some("prod1")), Some("prod1".into()));
        assert_eq!(choose_meal_photo(Some("  "), Some("prod1")), Some("prod1".into()));
        assert_eq!(choose_meal_photo(None, None), None);
        assert_eq!(first_photo(Some("first"), Some("second")), Some("first".into()));
        assert_eq!(first_photo(None, Some("first")), Some("first".into()));
        assert_eq!(first_photo(Some("first"), None), Some("first".into()));
    }

    #[test]
    fn return_to_review_truncates_without_duplicate_entries() {
        let mut stack = NavStack::new("hoy");
        stack.push("revisar");
        stack.push("escanear");
        stack.push("producto");
        let (back, popped) = return_to_screen(&stack, "revisar").unwrap();
        assert_eq!(back.entries(), &["hoy", "revisar"]);
        assert_eq!(popped, 2);
        let (same, zero) = return_to_screen(&back, "revisar").unwrap();
        assert_eq!(same.entries(), &["hoy", "revisar"]);
        assert_eq!(zero, 0);
        assert!(return_to_screen(&stack, "texto").is_none());
        let (only, popped) = return_to_screen(&stack, "hoy").unwrap();
        assert_eq!(only.entries(), &["hoy"]);
        assert_eq!(popped, 3);
    }

    #[test]
    fn cancel_add_copy_never_mentions_losing_the_meal() {
        let copy = confirm_copy(ConfirmReason::CancelAdd);
        assert_eq!(copy.title, "¿Cancelar el nuevo alimento?");
        assert_eq!(copy.safe_label, "Seguir aquí");
        assert_eq!(copy.danger_label, "Sí, cancelar");
        assert!(!copy.body.contains("se pierde la comida"));
        assert!(!copy.body.contains("no se guarda"));
        assert!(copy.body.contains("lo anterior intacto"));
        let remove = confirm_copy(ConfirmReason::RemoveDraftItem);
        assert_eq!(remove.safe_label, "Seguir aquí");
        assert_eq!(remove.danger_label, "Sí, quitar");
    }
}

// ---------- cuenta y nube (S43) ----------

/// Normalizes a Spanish cloud-phrase word: lowercase, no diacritics, letters/digits only.
pub fn cloud_normalize_word(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ('\u{0300}'..='\u{036f}').contains(&ch) {
            continue;
        }
        for lower in ch.to_lowercase() {
            let mapped = match lower {
                'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
                'é' | 'è' | 'ë' | 'ê' | 'ẽ' => 'e',
                'í' | 'ì' | 'ï' | 'î' | 'ĩ' => 'i',
                'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => 'o',
                'ú' | 'ù' | 'ü' | 'û' | 'ũ' => 'u',
                'ç' => 'c',
                'ñ' | 'ń' => 'n',
                other => other,
            };
            if mapped.is_alphanumeric() {
                out.push(mapped);
            }
        }
    }
    out
}

/// Splits a 24-word phrase tolerating capitals, accents, extra spaces, line
/// breaks and numbering such as `1. abeja`. Pure tokens without a word
/// (numbering, punctuation) are discarded.
pub fn cloud_phrase_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    for raw in input.split_whitespace() {
        let mut token = raw;
        // Strip leading numbering like "1.", "2)", "3-", "4:" from the token.
        let starts_digit = token.chars().next().is_some_and(|c| c.is_ascii_digit());
        if starts_digit {
            let trimmed = token.trim_start_matches(|c: char| c.is_ascii_digit());
            let trimmed = trimmed.trim_start_matches(['.', ')', '-', ':', ']', '}']);
            if trimmed.is_empty() {
                continue;
            }
            token = trimmed;
        }
        let normalized = cloud_normalize_word(token);
        if !normalized.is_empty() {
            words.push(normalized);
        }
    }
    words
}

/// Status text next to the phrase textarea: `N de 24 palabras`.
pub fn cloud_phrase_count_label(input: &str) -> String {
    format!("{} de 24 palabras", cloud_phrase_words(input).len())
}

/// Whether the phrase input is ready to submit (exactly 24 words).
pub fn cloud_phrase_ready(input: &str) -> bool {
    cloud_phrase_words(input).len() == 24
}

/// Canonical phrase to send to the backend after UI normalization.
pub fn cloud_phrase_payload(input: &str) -> Option<String> {
    let words = cloud_phrase_words(input);
    if words.len() != 24 {
        return None;
    }
    Some(words.join(" "))
}

/// Checks a typed word against one expected word (case/accent/numbering tolerant).
#[cfg(test)]
pub fn cloud_word_matches(input: &str, expected: &str) -> bool {
    let expected = cloud_normalize_word(expected);
    let words = cloud_phrase_words(input);
    words.len() == 1 && words[0] == expected
}

/// Validates the three check answers before sending them.
pub fn cloud_check_answers_valid(answers: &[String; 3]) -> bool {
    answers.iter().all(|answer| cloud_phrase_words(answer).len() == 1)
}

/// Canonical check answers to send.
pub fn cloud_check_answers_payload(answers: &[String; 3]) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(3);
    for answer in answers {
        let mut words = cloud_phrase_words(answer);
        if words.len() != 1 {
            return None;
        }
        out.push(words.remove(0));
    }
    Some(out)
}

/// Returns which consent checkbox is missing, if any.
pub fn cloud_consent_error(adult: bool, health: bool, phrase_loss: bool) -> Option<&'static str> {
    if !adult {
        Some("Marca que tienes 18 años o más.")
    } else if !health {
        Some("Marca que autorizas guardar tus datos de salud en la nube.")
    } else if !phrase_loss {
        Some("Marca que entiendes que sin tu frase nadie podrá recuperar tus datos de la nube.")
    } else {
        None
    }
}

/// Returns which free-AI consent checkbox is missing, if any (S45(g)).
pub fn free_ai_consent_error(adult: bool, health: bool) -> Option<&'static str> {
    if !adult {
        Some("Marca que tienes 18 años o más.")
    } else if !health {
        Some("Marca que autorizas enviar a Google lo que pidas analizar.")
    } else {
        None
    }
}

/// Settings row subtitle for «Cuenta y nube».
pub fn cloud_settings_subtitle(state: &str, email: Option<&str>) -> String {
    match state {
        "linked" => email
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Cuenta vinculada")
            .to_string(),
        "signed_out" => "Vuelve a entrar".to_string(),
        _ => "Opcional · sin activar".to_string(),
    }
}

/// Estado shown on the active cloud screen.
pub fn cloud_status_label(syncing: bool, error: Option<&str>) -> String {
    if syncing {
        return "Sincronizando…".to_string();
    }
    if let Some(error) = error.map(str::trim).filter(|e| !e.is_empty()) {
        return error.to_string();
    }
    "Al día".to_string()
}

/// Short note when some records were skipped during sync.
pub fn cloud_skipped_note(skipped: u32) -> Option<String> {
    match skipped {
        0 => None,
        1 => Some("No se pudo sincronizar 1 registro; se reintentará.".to_string()),
        n => Some(format!(
            "No se pudieron sincronizar {n} registros; se reintentará."
        )),
    }
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Human form for the last sync time: `hoy, 14:32`, `ayer, 23:05` or a date.
pub fn cloud_last_sync_label(last_ms: Option<i64>, now_ms: i64, offset_minutes: i32) -> String {
    let Some(last_ms) = last_ms else {
        return "Aún no se ha sincronizado.".to_string();
    };
    let now_min = now_ms.div_euclid(60_000) + offset_minutes as i64;
    let last_min = last_ms.div_euclid(60_000) + offset_minutes as i64;
    let now_day = now_min.div_euclid(1440);
    let last_day = last_min.div_euclid(1440);
    let mins = last_min.rem_euclid(1440);
    let hhmm = format!("{:02}:{:02}", mins / 60, mins % 60);
    match now_day - last_day {
        0 => format!("hoy, {hhmm}"),
        1 => format!("ayer, {hhmm}"),
        _ => {
            let (_, month, day) = civil_from_days(last_day);
            format!("{day:02}/{month:02}, {hhmm}")
        }
    }
}

/// Whether a `cloud-changed` event with `data_changed=true` may reload data on
/// the visible screen: read-only screens only, never a form, review or draft.
pub fn cloud_refresh_allowed(screen_name: &str, dirty: bool) -> bool {
    !dirty && matches!(screen_name, "hoy" | "historial")
}

/// Whether a cloud status counts as linked.
pub fn cloud_is_linked(state: &str) -> bool {
    state == "linked"
}

/// S43 (k): extra sentence in destructive data dialogs when linked.
pub fn cloud_data_dialog_suffix(linked: bool) -> &'static str {
    if linked {
        " También cambiará en la nube y en tus otros teléfonos."
    } else {
        ""
    }
}

/// S43 (k): «Tus datos» intro stops claiming everything lives only on this phone when linked.
pub fn cloud_data_intro(linked: bool) -> &'static str {
    if linked {
        "Todo vive en este teléfono y, con tu cuenta, también en la nube. Aquí puedes llevarte una copia a un archivo y volver a cargarla cuando quieras, por ejemplo en otro teléfono."
    } else {
        "Todo vive en este teléfono. Aquí puedes llevarte una copia a un archivo y volver a cargarla cuando quieras, por ejemplo en otro teléfono."
    }
}

/// After a cloud flow finishes, stacks only `[..., Ajustes, Activa]`: flow
/// screens (phrase/check/write) never remain and Back from Activa returns to Ajustes.
pub fn cloud_finish_stack<T: Copy + PartialEq + Eq>(
    stack: &NavStack<T>,
    ajustes: T,
    active: T,
) -> Option<(NavStack<T>, usize)> {
    let (mut kept, popped) = return_to_screen(stack, ajustes)?;
    kept.push(active);
    Some((kept, popped))
}

/// Truncates a leaving cloud flow back to its nearest anchor (consent or active).
pub fn cloud_leave_flow_stack<T: Copy + PartialEq + Eq>(
    stack: &NavStack<T>,
    anchors: &[T],
) -> Option<(NavStack<T>, usize)> {
    let entries = stack.entries();
    if entries.len() < 2 {
        return None;
    }
    let position = entries[..entries.len() - 1]
        .iter()
        .rposition(|entry| anchors.contains(entry))?;
    let kept = entries[..=position].to_vec();
    let popped = entries.len() - kept.len();
    NavStack::from_entries(kept).map(|stack| (stack, popped))
}

#[cfg(test)]
mod cloud_ui_tests {
    use super::*;

    #[test]
    fn cloud_phrase_parser_tolerates_capitals_accents_spaces_lines_and_numbering() {
        let input = "  1. Abeja\n2) BARCO\n3- cielo 4: DEDO\n5. eco 6. farol\n7. gato 8. hielo 9. isla 10. JABÓN 11. LÁPIZ 12. mano\n13. nube 14. oveja 15. pan 16. queso 17. río 18. sol\n19. taza 20. uva 21. vaso 22. yate 23. zorro 24. árbol ";
        let words = cloud_phrase_words(input);
        assert_eq!(words.len(), 24);
        assert_eq!(words[0], "abeja");
        assert_eq!(words[3], "dedo");
        assert_eq!(words[17], "sol");
        assert_eq!(words[21], "yate");
        assert_eq!(words[23], "arbol");
        assert!(cloud_phrase_ready(input));
        assert_eq!(cloud_phrase_payload(input).unwrap().split(' ').count(), 24);
        assert_eq!(cloud_phrase_count_label("abeja 2. barco"), "2 de 24 palabras");
        assert_eq!(cloud_phrase_count_label(""), "0 de 24 palabras");
        assert_eq!(cloud_phrase_words("1. 2. 3."), Vec::<String>::new());
        assert!(!cloud_phrase_ready("abeja barco"));
        assert!(cloud_phrase_payload("solo dos palabras").is_none());
    }

    #[test]
    fn cloud_word_and_answer_checks_are_adversarial_but_tolerant() {
        assert!(cloud_word_matches("  JABÓN ", "jabon"));
        assert!(cloud_word_matches("1. arbol", "árbol"));
        assert!(cloud_word_matches("NIÑO", "nino"));
        assert!(!cloud_word_matches("abeja extra", "abeja"));
        assert!(!cloud_word_matches("", "abeja"));
        assert!(!cloud_word_matches("2", "dos"));
        let ok = [
            "1. ABEJA".to_string(),
            "  barco ".to_string(),
            "Cielo.".to_string(),
        ];
        assert!(cloud_check_answers_valid(&ok));
        assert_eq!(
            cloud_check_answers_payload(&ok).unwrap(),
            vec!["abeja".to_string(), "barco".to_string(), "cielo".to_string()]
        );
        let missing = [String::new(), "barco".into(), "cielo".into()];
        assert!(!cloud_check_answers_valid(&missing));
        assert!(cloud_check_answers_payload(&missing).is_none());
        let two = ["a b".into(), "barco".into(), "cielo".into()];
        assert!(!cloud_check_answers_valid(&two));
    }

    #[test]
    fn cloud_consent_names_the_missing_checkbox_and_passes_only_with_all_three() {
        assert_eq!(
            cloud_consent_error(false, true, true),
            Some("Marca que tienes 18 años o más.")
        );
        assert!(cloud_consent_error(true, false, true).unwrap().contains("datos de salud"));
        assert!(cloud_consent_error(true, true, false).unwrap().contains("frase"));
        assert_eq!(cloud_consent_error(false, false, false), Some("Marca que tienes 18 años o más."));
        assert_eq!(cloud_consent_error(true, true, true), None);
    }

    #[test]
    fn cloud_status_texts_cover_syncing_error_offline_skipped_and_subtitles() {
        assert_eq!(cloud_status_label(true, Some("error viejo")), "Sincronizando…");
        assert_eq!(cloud_status_label(false, Some("Sin conexión")), "Sin conexión");
        assert_eq!(cloud_status_label(false, Some("  ")), "Al día");
        assert_eq!(cloud_status_label(false, None), "Al día");
        assert_eq!(cloud_skipped_note(0), None);
        assert!(cloud_skipped_note(1).unwrap().contains("1 registro"));
        assert!(cloud_skipped_note(4).unwrap().contains("4 registros"));
        assert_eq!(
            cloud_settings_subtitle("off", None),
            "Opcional · sin activar"
        );
        assert_eq!(
            cloud_settings_subtitle("linked", Some("correo@ejemplo.com")),
            "correo@ejemplo.com"
        );
        assert_eq!(
            cloud_settings_subtitle("linked", Some("  ")),
            "Cuenta vinculada"
        );
        assert_eq!(cloud_settings_subtitle("signed_out", None), "Vuelve a entrar");
        assert!(cloud_is_linked("linked"));
        assert!(!cloud_is_linked("signed_out"));
    }

    #[test]
    fn cloud_last_sync_label_is_human_and_timezone_aware() {
        let day = 20_000i64 * 86_400_000;
        let now = day + (15 * 60 + 5) * 60_000;
        let last = day + (14 * 60 + 32) * 60_000;
        assert_eq!(cloud_last_sync_label(Some(last), now, 0), "hoy, 14:32");
        assert_eq!(
            cloud_last_sync_label(Some(day - 55 * 60_000), now, 0),
            "ayer, 23:05"
        );
        let older = cloud_last_sync_label(Some(now - 3 * 86_400_000), now, 0);
        assert!(older.contains('/') && older.ends_with(", 15:05"), "{older}");
        // Offset moves the displayed local time and can cross the day boundary.
        assert_eq!(
            cloud_last_sync_label(Some(last), now, -300),
            "hoy, 09:32"
        );
        assert_eq!(
            cloud_last_sync_label(Some(day - 4 * 3_600_000), day + 3_600_000, 0),
            "ayer, 20:00"
        );
        assert_eq!(
            cloud_last_sync_label(None, now, 0),
            "Aún no se ha sincronizado."
        );
    }

    #[test]
    fn cloud_refresh_is_limited_to_read_only_screens_and_not_dirty_ones() {
        assert!(cloud_refresh_allowed("hoy", false));
        assert!(cloud_refresh_allowed("historial", false));
        assert!(!cloud_refresh_allowed("hoy", true));
        for screen in [
            "ajustes", "plan", "progreso", "revisar", "rutina", "texto", "nube",
            "nube_frase", "nube_comprobar", "nube_escribir", "nube_activa", "manual",
        ] {
            assert!(!cloud_refresh_allowed(screen, false), "{screen}");
        }
    }

    #[test]
    fn cloud_data_copy_changes_when_linked() {
        assert!(!cloud_data_intro(false).contains("nube"));
        assert!(cloud_data_intro(false).contains("Todo vive en este teléfono"));
        assert!(cloud_data_intro(true).contains("también en la nube"));
        assert_eq!(cloud_data_dialog_suffix(false), "");
        assert_eq!(
            cloud_data_dialog_suffix(true),
            " También cambiará en la nube y en tus otros teléfonos."
        );
    }

    #[test]
    fn cloud_navigation_finishes_without_flow_screens_and_back_returns_to_settings() {
        let mut stack = NavStack::new("hoy");
        stack.push("ajustes");
        stack.push("nube");
        stack.push("nube_frase");
        stack.push("nube_comprobar");
        let (finished, popped) = cloud_finish_stack(&stack, "ajustes", "nube_activa").unwrap();
        assert_eq!(finished.entries(), &["hoy", "ajustes", "nube_activa"]);
        assert_eq!(popped, 3);
        assert!(!finished.entries().contains(&"nube_frase"));
        assert!(!finished.entries().contains(&"nube_comprobar"));
        assert!(!finished.entries().contains(&"nube"));
        let mut back = finished.clone();
        assert_eq!(back.pop(), Some("ajustes"));
        assert_eq!(back.current(), "ajustes");

        // Coming back from a signed_out active screen flow (active already in stack).
        let mut from_active = NavStack::new("hoy");
        from_active.push("ajustes");
        from_active.push("nube_activa");
        from_active.push("nube_escribir");
        let (finished, _) = cloud_finish_stack(&from_active, "ajustes", "nube_activa").unwrap();
        assert_eq!(finished.entries(), &["hoy", "ajustes", "nube_activa"]);

        // Leaving a flow returns to its nearest anchor and discards the flow.
        let mut consent = NavStack::new("hoy");
        consent.push("ajustes");
        consent.push("nube");
        consent.push("nube_frase");
        consent.push("nube_comprobar");
        let (left, dropped) =
            cloud_leave_flow_stack(&consent, &["nube", "nube_activa"]).unwrap();
        assert_eq!(left.entries(), &["hoy", "ajustes", "nube"]);
        assert_eq!(dropped, 2);
        let mut write = NavStack::new("hoy");
        write.push("ajustes");
        write.push("nube_activa");
        write.push("nube_escribir");
        let (left, dropped) =
            cloud_leave_flow_stack(&write, &["nube", "nube_activa"]).unwrap();
        assert_eq!(left.entries(), &["hoy", "ajustes", "nube_activa"]);
        assert_eq!(dropped, 1);
        assert!(cloud_leave_flow_stack(&NavStack::new("hoy"), &["nube"]).is_none());
    }
}
