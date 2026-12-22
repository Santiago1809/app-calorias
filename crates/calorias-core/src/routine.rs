//! Personalized gym routine: preferences, generated routine, validation and storage shape.

use std::future::Future;

use serde::{Deserialize, Serialize};

use crate::exercise_index::{is_known_exercise_id, sanitize_reference_id};
use crate::plan::{Measurement, PersonalPlan, Profile, ProgressSummary};
use crate::recognition::RecognizeError;

/// Validation errors for routine preferences and generated routines.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RoutineError {
    #[error("{0}")]
    Invalid(String),
}

fn invalid(message: impl Into<String>) -> RoutineError {
    RoutineError::Invalid(message.into())
}

fn contains_forbidden_control(value: &str) -> bool {
    value
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

fn validate_required_text(
    field: &str,
    value: &str,
    max_chars: usize,
) -> Result<(), RoutineError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(invalid(format!("{field} no puede estar vacío")));
    }
    if contains_forbidden_control(trimmed) {
        return Err(invalid(format!("{field} contiene caracteres no permitidos")));
    }
    if trimmed.chars().count() > max_chars {
        return Err(invalid(format!(
            "{field} no puede superar {max_chars} caracteres"
        )));
    }
    Ok(())
}

fn validate_optional_text(
    field: &str,
    value: Option<&str>,
    max_chars: usize,
) -> Result<(), RoutineError> {
    let Some(value) = value else {
        return Ok(());
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if contains_forbidden_control(trimmed) {
        return Err(invalid(format!("{field} contiene caracteres no permitidos")));
    }
    if trimmed.chars().count() > max_chars {
        return Err(invalid(format!(
            "{field} no puede superar {max_chars} caracteres"
        )));
    }
    Ok(())
}

fn trimmed_optional(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

pub const MAX_MACHINE_COUNT: usize = 40;
pub const MAX_MACHINE_CHARS: usize = 80;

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

/// User preferences for the generated gym routine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutinePreferences {
    pub days_per_week: u8,
    pub level: String,
    pub session_minutes: u16,
    pub equipment: String,
    #[serde(default)]
    pub limitations: Option<String>,
    #[serde(default)]
    pub machines: Vec<String>,
}

impl Default for RoutinePreferences {
    fn default() -> Self {
        Self {
            days_per_week: 4,
            level: "beginner".to_owned(),
            session_minutes: 60,
            equipment: "full_gym".to_owned(),
            limitations: None,
            machines: Vec::new(),
        }
    }
}

impl RoutinePreferences {
    /// Trimmed copy with blank optional fields turned into `None`.
    pub fn normalized(&self) -> Self {
        Self {
            days_per_week: self.days_per_week,
            level: self.level.trim().to_owned(),
            session_minutes: self.session_minutes,
            equipment: self.equipment.trim().to_owned(),
            limitations: trimmed_optional(self.limitations.as_deref()),
            machines: normalize_machine_names(&self.machines),
        }
    }

    /// Machines the routine may use: none when training with bodyweight only,
    /// even if the user keeps a saved list for later.
    pub fn usable_machines(&self) -> &[String] {
        if self.equipment.trim() == "bodyweight" {
            &[]
        } else {
            &self.machines
        }
    }

    pub fn validate(&self) -> Result<(), RoutineError> {
        if !(2..=6).contains(&self.days_per_week) {
            return Err(invalid("Los días por semana deben estar entre 2 y 6"));
        }
        if !matches!(self.level.trim(), "beginner" | "intermediate" | "advanced") {
            return Err(invalid(
                "El nivel debe ser beginner, intermediate o advanced",
            ));
        }
        if !(30..=180).contains(&self.session_minutes) {
            return Err(invalid(
                "La duración por sesión debe estar entre 30 y 180 minutos",
            ));
        }
        if !matches!(
            self.equipment.trim(),
            "full_gym" | "dumbbells" | "home" | "bodyweight"
        ) {
            return Err(invalid(
                "El equipo debe ser full_gym, dumbbells, home o bodyweight",
            ));
        }
        validate_optional_text(
            "El texto de limitaciones",
            self.limitations.as_deref(),
            500,
        )?;
        let machines = normalize_machine_names(&self.machines);
        if machines.len() > MAX_MACHINE_COUNT {
            return Err(invalid(format!(
                "No puedes agregar más de {MAX_MACHINE_COUNT} máquinas"
            )));
        }
        for machine in &machines {
            if contains_forbidden_control(machine) {
                return Err(invalid("Las máquinas contienen caracteres no permitidos"));
            }
            if machine.chars().count() > MAX_MACHINE_CHARS {
                return Err(invalid(format!(
                    "Cada máquina no puede superar {MAX_MACHINE_CHARS} caracteres"
                )));
            }
        }
        Ok(())
    }
}

/// Whether an exercise uses an external load or a timed/cardio target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExerciseKind {
    Strength,
    Cardio,
    Mobility,
    Bodyweight,
}

impl ExerciseKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Strength => "strength",
            Self::Cardio => "cardio",
            Self::Mobility => "mobility",
            Self::Bodyweight => "bodyweight",
        }
    }

    /// Lenient parser for JSON/UI strings; unknown values fall back to `None`.
    pub fn parse_lenient(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "strength" => Some(Self::Strength),
            "cardio" => Some(Self::Cardio),
            "mobility" => Some(Self::Mobility),
            "bodyweight" => Some(Self::Bodyweight),
            _ => None,
        }
    }
}

fn deserialize_lenient_exercise_kind<'de, D>(deserializer: D) -> Result<Option<ExerciseKind>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| {
        value
            .as_str()
            .and_then(ExerciseKind::parse_lenient)
    }))
}

/// One exercise inside a routine day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exercise {
    pub name: String,
    pub sets: u8,
    pub reps: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_lenient_exercise_kind"
    )]
    pub kind: Option<ExerciseKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_id: Option<String>,
    #[serde(default)]
    pub rest_seconds: Option<u16>,
    #[serde(default)]
    pub notes: Option<String>,
}

// Table-driven inference for routines saved before `kind` existed.
const CARDIO_NAME_PHRASES: &[&str] = &[
    "bicicleta", "bicicletas", "estatica", "estaticas", "spinning", "caminadora",
    "caminadoras", "cinta", "trotar", "trote", "correr", "carrera", "caminata", "caminar",
    "eliptica", "elipticas", "ergometro", "remo en maquina", "remo maquina",
    "remo en ergometro", "maquina de remo", "cuerda", "saltar", "natacion", "hiit", "cardio",
    "treadmill", "stationary bike", "bike", "elliptical", "rowing machine", "rower",
    "jump rope", "jogging", "running", "walking", "cycling", "swimming",
];
const MOBILITY_NAME_PHRASES: &[&str] = &[
    "estiramiento", "estiramientos", "movilidad", "yoga", "foam roller", "stretching",
    "calentamiento articular", "mobility",
];
const BODYWEIGHT_NAME_PHRASES: &[&str] = &[
    "sin peso", "peso corporal", "escaladores", "escalador", "mountain climber",
    "mountain climbers", "plancha", "planchas", "flexiones", "flexion", "fondos",
    "abdominales", "puente de gluteos", "sentadilla sin carga", "bodyweight",
    "push up", "push ups", "pushup", "pushups",
];
const STRENGTH_NAME_EXCLUSIONS: &[&str] = &["granjero", "farmer"];
const CARDIO_REPS_UNITS: &[&str] = &["min", "mins", "minuto", "minutos", "km", "m"];

fn strip_accents_lower(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect()
}

fn tokens_of(text: &str) -> Vec<String> {
    strip_accents_lower(text)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

fn contains_phrase(tokens: &[String], phrase: &str) -> bool {
    let wanted: Vec<&str> = phrase.split_whitespace().collect();
    if wanted.is_empty() || wanted.len() > tokens.len() {
        return false;
    }
    tokens
        .windows(wanted.len())
        .any(|window| window.iter().zip(&wanted).all(|(token, word)| token == word))
}

fn any_phrase(tokens: &[String], phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| contains_phrase(tokens, phrase))
}

fn reps_has_cardio_amount(reps: &str) -> bool {
    let tokens = tokens_of(reps);
    for (index, token) in tokens.iter().enumerate() {
        if let Some(next) = tokens.get(index + 1)
            && token.chars().all(|c| c.is_ascii_digit())
            && CARDIO_REPS_UNITS.contains(&next.as_str())
        {
            return true;
        }
        if let Some(unit_start) = token.find(|c: char| !c.is_ascii_digit()) {
            let digits = &token[..unit_start];
            let unit = &token[unit_start..];
            if !digits.is_empty() && CARDIO_REPS_UNITS.contains(&unit) {
                return true;
            }
        }
    }
    false
}

impl Exercise {
    pub fn normalized(&self) -> Self {
        Self {
            name: self.name.trim().to_owned(),
            sets: self.sets,
            reps: self.reps.trim().to_owned(),
            kind: self.kind,
            reference_id: sanitize_reference_id(self.reference_id.as_deref()),
            rest_seconds: self.rest_seconds,
            notes: trimmed_optional(self.notes.as_deref()),
        }
    }

    /// Explicit kind when present, otherwise inferred from name and repetitions.
    pub fn effective_kind(&self) -> ExerciseKind {
        if let Some(kind) = self.kind {
            return kind;
        }
        let name_tokens = tokens_of(&self.name);
        if any_phrase(&name_tokens, STRENGTH_NAME_EXCLUSIONS) {
            return ExerciseKind::Strength;
        }
        if any_phrase(&name_tokens, CARDIO_NAME_PHRASES) {
            return ExerciseKind::Cardio;
        }
        if any_phrase(&name_tokens, MOBILITY_NAME_PHRASES) {
            return ExerciseKind::Mobility;
        }
        // "Plancha con peso" explicitly adds load, so it stays strength even though
        // "plancha" alone is bodyweight. "peso corporal" is not "con peso".
        if any_phrase(&name_tokens, BODYWEIGHT_NAME_PHRASES) {
            if contains_phrase(&name_tokens, "con peso")
                && !contains_phrase(&name_tokens, "peso corporal")
            {
                return ExerciseKind::Strength;
            }
            return ExerciseKind::Bodyweight;
        }
        if reps_has_cardio_amount(&self.reps) {
            return ExerciseKind::Cardio;
        }
        ExerciseKind::Strength
    }

    fn validate(&self) -> Result<(), RoutineError> {
        validate_required_text("El nombre del ejercicio", &self.name, 80)?;
        if let Some(reference_id) = &self.reference_id
            && !is_known_exercise_id(reference_id)
        {
            return Err(invalid("La referencia del ejercicio no es válida"));
        }
        if !(1..=20).contains(&self.sets) {
            return Err(invalid("Las series deben estar entre 1 y 20"));
        }
        validate_required_text("Las repeticiones", &self.reps, 40)?;
        if let Some(rest) = self.rest_seconds
            && rest > 600
        {
            return Err(invalid("El descanso no puede superar 600 segundos"));
        }
        validate_optional_text("Las notas del ejercicio", self.notes.as_deref(), 300)
    }
}

/// One training day with its warm-up and exercises.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineDay {
    pub label: String,
    pub focus: String,
    #[serde(default)]
    pub warmup: Option<String>,
    pub exercises: Vec<Exercise>,
}

impl RoutineDay {
    pub fn normalized(&self) -> Self {
        Self {
            label: self.label.trim().to_owned(),
            focus: self.focus.trim().to_owned(),
            warmup: trimmed_optional(self.warmup.as_deref()),
            exercises: self.exercises.iter().map(Exercise::normalized).collect(),
        }
    }

    fn validate(&self) -> Result<(), RoutineError> {
        validate_required_text("La etiqueta del día", &self.label, 60)?;
        validate_required_text("El enfoque del día", &self.focus, 80)?;
        validate_optional_text("El calentamiento", self.warmup.as_deref(), 400)?;
        if self.exercises.is_empty() || self.exercises.len() > 20 {
            return Err(invalid(
                "Cada día debe tener entre 1 y 20 ejercicios",
            ));
        }
        for exercise in &self.exercises {
            exercise.validate()?;
        }
        Ok(())
    }
}

/// Personalized gym routine produced by the planner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub name: String,
    pub summary: String,
    pub goal: String,
    #[serde(default)]
    pub days_per_week: u8,
    pub days: Vec<RoutineDay>,
    pub progression: String,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Routine {
    pub fn normalized(&self) -> Self {
        Self {
            name: self.name.trim().to_owned(),
            summary: self.summary.trim().to_owned(),
            goal: self.goal.trim().to_owned(),
            days_per_week: self.days_per_week,
            days: self.days.iter().map(RoutineDay::normalized).collect(),
            progression: self.progression.trim().to_owned(),
            notes: trimmed_optional(self.notes.as_deref()),
        }
    }

    pub fn validate(&self) -> Result<(), RoutineError> {
        validate_required_text("El nombre", &self.name, 80)?;
        validate_required_text("El resumen", &self.summary, 600)?;
        if !matches!(self.goal.trim(), "lose" | "maintain" | "gain") {
            return Err(invalid("El objetivo debe ser lose, maintain o gain"));
        }
        validate_required_text("La progresión", &self.progression, 800)?;
        validate_optional_text("Las notas", self.notes.as_deref(), 1000)?;
        if !(1..=7).contains(&self.days_per_week) {
            return Err(invalid("Los días por semana deben estar entre 1 y 7"));
        }
        if !(1..=7).contains(&self.days.len()) {
            return Err(invalid("La rutina debe tener entre 1 y 7 días"));
        }
        if usize::from(self.days_per_week) != self.days.len() {
            return Err(invalid(
                "days_per_week debe coincidir con la cantidad de días de la rutina",
            ));
        }
        for day in &self.days {
            day.validate()?;
        }
        Ok(())
    }
}

pub(crate) fn is_valid_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits = |slice: &[u8]| -> Option<u32> {
        slice.iter().try_fold(0u32, |acc, &byte| {
            byte.is_ascii_digit()
                .then(|| acc * 10 + u32::from(byte - b'0'))
        })
    };
    let Some(year) = digits(&bytes[0..4]) else {
        return false;
    };
    let Some(month) = digits(&bytes[5..7]) else {
        return false;
    };
    let Some(day) = digits(&bytes[8..10]) else {
        return false;
    };
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    day <= max_day
}

/// Persisted last generated routine with its preferences and local date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineRecord {
    pub routine: Routine,
    pub preferences: RoutinePreferences,
    /// Local date as `YYYY-MM-DD`.
    pub generated_at: String,
}

impl RoutineRecord {
    pub fn normalized(&self) -> Self {
        Self {
            routine: self.routine.normalized(),
            preferences: self.preferences.normalized(),
            generated_at: self.generated_at.trim().to_owned(),
        }
    }

    pub fn validate(&self) -> Result<(), RoutineError> {
        self.routine.validate()?;
        self.preferences.validate()?;
        let date = self.generated_at.trim();
        if !is_valid_date(date) {
            return Err(invalid(format!(
                "La fecha de generación debe ser una fecha válida YYYY-MM-DD: {date}"
            )));
        }
        Ok(())
    }
}

/// Full context sent to the planner so the routine fits the user's progress and goal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineRequest {
    pub today: String,
    pub profile: Profile,
    pub latest: Measurement,
    pub plan: PersonalPlan,
    pub progress: Option<ProgressSummary>,
    pub preferences: RoutinePreferences,
}

/// Port: generates a personalized routine from the user's plan, progress and preferences.
pub trait RoutinePlanner {
    fn generate_routine(
        &self,
        request: &RoutineRequest,
    ) -> impl Future<Output = Result<Routine, RecognizeError>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{
        ActivityLevel, BmiCategory, Goal, ProgressSummary, ProgressTrend, Sex,
        WaistToHeightCategory,
    };

    fn exercise(name: &str, sets: u8, reps: &str, rest: Option<u16>, notes: Option<&str>) -> Exercise {
        Exercise {
            name: name.into(),
            sets,
            reps: reps.into(),
            kind: None,
            reference_id: None,
            rest_seconds: rest,
            notes: notes.map(str::to_owned),
        }
    }

    fn day(label: &str, exercises: Vec<Exercise>) -> RoutineDay {
        RoutineDay {
            label: label.into(),
            focus: "Fuerza".into(),
            warmup: Some("5 minutos de movilidad".into()),
            exercises,
        }
    }

    fn valid_routine() -> Routine {
        Routine {
            name: "Fuerza total".into(),
            summary: "Rutina de 4 días".into(),
            goal: "lose".into(),
            days_per_week: 4,
            days: vec![
                day("Día 1", vec![exercise("Sentadilla", 4, "8-12", Some(90), Some("Rodillas alineadas"))]),
                day("Día 2", vec![exercise("Press banca", 3, "8-12", Some(90), None)]),
                day("Día 3", vec![exercise("Peso muerto", 3, "6-10", Some(120), None)]),
                day("Día 4", vec![exercise("Dominadas", 3, "6-10", Some(90), None)]),
            ],
            progression: "Aumenta carga cuando completes el rango alto".into(),
            notes: Some("Cardio suave 20 minutos".into()),
        }
    }

    fn valid_record() -> RoutineRecord {
        RoutineRecord {
            routine: valid_routine(),
            preferences: RoutinePreferences::default(),
            generated_at: "2026-12-18".into(),
        }
    }

    #[test]
    fn default_preferences_are_valid_and_shape_is_stable() {
        let prefs = RoutinePreferences::default();
        assert_eq!(prefs.days_per_week, 4);
        assert_eq!(prefs.level, "beginner");
        assert_eq!(prefs.session_minutes, 60);
        assert_eq!(prefs.equipment, "full_gym");
        assert_eq!(prefs.limitations, None);
        assert!(prefs.validate().is_ok());

        let value = serde_json::to_value(&prefs).unwrap();
        assert_eq!(value["days_per_week"], 4);
        assert_eq!(value["level"], "beginner");
        assert_eq!(value["session_minutes"], 60);
        assert_eq!(value["equipment"], "full_gym");
        assert_eq!(value["limitations"], serde_json::Value::Null);

        let minimal: RoutinePreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(minimal, RoutinePreferences::default());
    }

    #[test]
    fn preferences_validation_edges() {
        let base = RoutinePreferences::default();
        for days in [0u8, 1, 7, 255] {
            let mut p = base.clone();
            p.days_per_week = days;
            assert!(p.validate().is_err(), "days {days} should fail");
        }
        for days in [2u8, 6] {
            let mut p = base.clone();
            p.days_per_week = days;
            assert!(p.validate().is_ok(), "days {days} should pass");
        }

        for minutes in [0u16, 29, 181, 65535] {
            let mut p = base.clone();
            p.session_minutes = minutes;
            assert!(p.validate().is_err(), "minutes {minutes} should fail");
        }
        for minutes in [30u16, 45, 60, 75, 120, 180] {
            let mut p = base.clone();
            p.session_minutes = minutes;
            assert!(p.validate().is_ok(), "minutes {minutes} should pass");
        }

        for level in ["", "Beginner", "experto", "BEGINNER"] {
            let mut p = base.clone();
            p.level = level.into();
            assert!(p.validate().is_err(), "level {level:?} should fail");
        }
        let mut padded = base.clone();
        padded.level = "  advanced  ".into();
        assert!(padded.validate().is_ok());
        assert_eq!(padded.normalized().level, "advanced");

        for equipment in ["", "gym", "FULL_GYM", "mancuernas"] {
            let mut p = base.clone();
            p.equipment = equipment.into();
            assert!(p.validate().is_err(), "equipment {equipment:?} should fail");
        }
        for equipment in ["full_gym", "dumbbells", "home", "bodyweight"] {
            let mut p = base.clone();
            p.equipment = equipment.into();
            assert!(p.validate().is_ok());
        }

        let mut p = base.clone();
        p.limitations = Some("x".repeat(500));
        assert!(p.validate().is_ok());
        p.limitations = Some("x".repeat(501));
        assert!(p.validate().is_err());
        p.limitations = Some(format!("  {}  ", "x".repeat(500)));
        assert!(p.validate().is_ok());
        p.limitations = Some("   \n\t ".into());
        assert!(p.validate().is_ok());
        assert_eq!(p.normalized().limitations, None);
        p.limitations = Some("dolor de rodilla\u{0007}".into());
        assert!(p.validate().is_err());
        p.limitations = Some("dolor de rodilla\nbajo carga".into());
        assert!(p.validate().is_ok());
        p.limitations = Some("  dolor de rodilla  ".into());
        assert_eq!(p.normalized().limitations.as_deref(), Some("dolor de rodilla"));
    }

    #[test]
    fn routine_validation_rejects_hostile_values() {
        let base = valid_routine();
        assert!(base.validate().is_ok());

        let mut r = base.clone();
        r.name = "  ".into();
        assert!(r.validate().is_err());
        r.name = "x".repeat(81);
        assert!(r.validate().is_err());
        r.name = "á".repeat(80);
        assert!(r.validate().is_ok(), "80 unicode chars should pass");
        r.name = "á".repeat(81);
        assert!(r.validate().is_err());
        r.name = "Rutina\u{0000}".into();
        assert!(r.validate().is_err());

        let mut r = base.clone();
        r.summary = " ".into();
        assert!(r.validate().is_err());
        r.summary = "x".repeat(601);
        assert!(r.validate().is_err());

        let mut r = base.clone();
        r.progression = "".into();
        assert!(r.validate().is_err());
        r.progression = "x".repeat(801);
        assert!(r.validate().is_err());

        let mut r = base.clone();
        r.notes = Some("x".repeat(1001));
        assert!(r.validate().is_err());
        r.notes = Some("   ".into());
        assert!(r.validate().is_ok());
        assert_eq!(r.normalized().notes, None);

        for goal in ["", "lose fat", "LOSE", "bulk", "mantener"] {
            let mut r = base.clone();
            r.goal = goal.into();
            assert!(r.validate().is_err(), "goal {goal:?} should fail");
        }

        let mut r = base.clone();
        r.days_per_week = 3;
        assert!(r.validate().is_err());
        r.days_per_week = 0;
        r.days.clear();
        assert!(r.validate().is_err());
        let mut r = base.clone();
        r.days_per_week = 8;
        r.days = vec![base.days[0].clone(); 8];
        assert!(r.validate().is_err());
    }

    #[test]
    fn routine_validation_rejects_bad_days_and_exercises() {
        let base = valid_routine();

        let mut r = base.clone();
        r.days_per_week = 1;
        r.days = vec![day("Día 1", vec![exercise("A", 1, "1", None, None)])];
        assert!(r.validate().is_ok());

        let mut r = base.clone();
        r.days[0].label = " ".into();
        assert!(r.validate().is_err());
        r.days[0].label = "x".repeat(61);
        assert!(r.validate().is_err());

        let mut r = base.clone();
        r.days[0].focus = "".into();
        assert!(r.validate().is_err());
        r.days[0].focus = "x".repeat(81);
        assert!(r.validate().is_err());

        let mut r = base.clone();
        r.days[0].warmup = Some("x".repeat(401));
        assert!(r.validate().is_err());
        r.days[0].warmup = Some("  ".into());
        assert!(r.validate().is_ok());
        assert_eq!(r.normalized().days[0].warmup, None);

        let mut r = base.clone();
        r.days[0].exercises.clear();
        assert!(r.validate().is_err());
        r.days[0].exercises = vec![exercise("A", 1, "1", None, None); 21];
        assert!(r.validate().is_err());
        r.days[0].exercises = vec![exercise("A", 1, "1", None, None); 20];
        assert!(r.validate().is_ok());

        let mut r = base.clone();
        r.days[0].exercises[0].name = "".into();
        assert!(r.validate().is_err());
        r.days[0].exercises[0].name = "x".repeat(81);
        assert!(r.validate().is_err());

        let mut r = base.clone();
        r.days[0].exercises[0].sets = 0;
        assert!(r.validate().is_err());
        r.days[0].exercises[0].sets = 21;
        assert!(r.validate().is_err());
        r.days[0].exercises[0].sets = 20;
        assert!(r.validate().is_ok());

        let mut r = base.clone();
        r.days[0].exercises[0].reps = "  ".into();
        assert!(r.validate().is_err());
        r.days[0].exercises[0].reps = "x".repeat(41);
        assert!(r.validate().is_err());

        let mut r = base.clone();
        r.days[0].exercises[0].rest_seconds = Some(601);
        assert!(r.validate().is_err());
        r.days[0].exercises[0].rest_seconds = Some(600);
        assert!(r.validate().is_ok());

        let mut r = base.clone();
        r.days[0].exercises[0].notes = Some("x".repeat(301));
        assert!(r.validate().is_err());
        r.days[0].exercises[0].notes = Some("  ".into());
        assert!(r.validate().is_ok());
        assert_eq!(r.normalized().days[0].exercises[0].notes, None);

        let mut r = base.clone();
        r.name = "  Fuerza total  ".into();
        r.days[0].exercises[0].name = "  Sentadilla  ".into();
        r.days[0].exercises[0].reps = "  8-12  ".into();
        let normalized = r.normalized();
        assert_eq!(normalized.name, "Fuerza total");
        assert_eq!(normalized.days[0].exercises[0].name, "Sentadilla");
        assert_eq!(normalized.days[0].exercises[0].reps, "8-12");
        assert!(normalized.validate().is_ok());
    }

    #[test]
    fn routine_record_validation_and_normalization() {
        let base = valid_record();
        assert!(base.validate().is_ok());

        let mut record = base.clone();
        record.generated_at = "2026-02-29".into();
        assert!(record.validate().is_err());
        record.generated_at = "2024-02-29".into();
        assert!(record.validate().is_ok());
        record.generated_at = "2026-12-18T10:00:00".into();
        assert!(record.validate().is_err());
        record.generated_at = "18-12-2026".into();
        assert!(record.validate().is_err());
        record.generated_at = "".into();
        assert!(record.validate().is_err());
        record.generated_at = " 2026-12-18 ".into();
        assert!(record.validate().is_ok());
        assert_eq!(record.normalized().generated_at, "2026-12-18");

        let mut record = base.clone();
        record.preferences.days_per_week = 1;
        assert!(record.validate().is_err());

        let mut record = base.clone();
        record.routine.days.clear();
        record.routine.days_per_week = 0;
        assert!(record.validate().is_err());
    }

    #[test]
    fn serde_optional_fields_default_and_unknown_fields_are_tolerated() {
        let minimal = r#"{
            "name":"Rutina","summary":"Resumen","goal":"maintain",
            "days":[{"label":"Día 1","focus":"Fuerza","exercises":[
                {"name":"Plancha","sets":3,"reps":"30-45 s"}
            ]}],
            "progression":"Sube tiempo"
        }"#;
        let routine: Routine = serde_json::from_str(minimal).unwrap();
        assert_eq!(routine.days_per_week, 0);
        assert_eq!(routine.notes, None);
        assert_eq!(routine.days[0].warmup, None);
        assert_eq!(routine.days[0].exercises[0].rest_seconds, None);
        assert_eq!(routine.days[0].exercises[0].notes, None);

        let with_extra = r#"{
            "name":"Rutina","summary":"Resumen","goal":"maintain","days_per_week":1,
            "days":[{"label":"Día 1","focus":"Fuerza","warmup":"","exercises":[
                {"name":"Plancha","sets":3,"reps":"30-45 s","rest_seconds":null,"notes":"","extra":true}
            ],"extra":"ok"}],
            "progression":"Sube tiempo","notes":"","extra":{"nested":1}
        }"#;
        let routine: Routine = serde_json::from_str(with_extra).unwrap();
        let normalized = routine.normalized();
        assert_eq!(normalized.notes, None);
        assert_eq!(normalized.days[0].warmup, None);
        assert_eq!(normalized.days[0].exercises[0].notes, None);
        assert!(normalized.validate().is_ok());
    }

    #[test]
    fn routine_request_serde_round_trips_context() {
        let profile = Profile {
            sex: Sex::Female,
            birth_date: "1995-05-10".into(),
            height_cm: 165.0,
            activity_level: ActivityLevel::Moderate,
            goal: Goal::Lose,
            pace_kg_per_week: 0.5,
            target_weight_kg: Some(60.0),
        };
        let latest = Measurement {
            date: "2026-12-18".into(),
            weight_kg: 70.0,
            waist_cm: Some(80.0),
            neck_cm: Some(32.0),
            hip_cm: Some(98.0),
        };
        let plan = crate::plan::calculate_plan(&profile, &latest, "2026-12-18").unwrap();
        let progress = ProgressSummary {
            first_measurement: latest.clone(),
            latest_measurement: latest.clone(),
            weight_change_kg: -2.0,
            waist_change_cm: Some(-3.0),
            average_weekly_weight_change_kg: Some(-0.5),
            trend: ProgressTrend::Losing,
            days_between: 28,
            measurements_count: 5,
        };
        let request = RoutineRequest {
            today: "2026-12-18".into(),
            profile,
            latest,
            plan,
            progress: Some(progress),
            preferences: RoutinePreferences::default(),
        };
        let json = serde_json::to_string(&request).unwrap();
        let back: RoutineRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.today, request.today);
        assert_eq!(back.profile, request.profile);
        assert_eq!(back.latest, request.latest);
        assert_eq!(back.progress, request.progress);
        assert_eq!(back.preferences, request.preferences);
        assert_eq!(back.plan.target_kcal, request.plan.target_kcal);
        assert_eq!(back.plan.age_years, request.plan.age_years);
        assert_eq!(back.plan.bmi, request.plan.bmi);
        let _ = (BmiCategory::Normal, WaistToHeightCategory::Healthy);
    }

    #[test]
    fn exercise_kind_inference_covers_spanish_english_accents_and_false_positives() {
        let long_name = "x".repeat(500);
        let strength = [
            ("Press banca", "8-12"),
            ("Curl de bíceps", "10"),
            ("Sentadilla", "8-12"),
            ("Peso muerto", "6-10"),
            ("Remo con barra", "8-12"),
            ("Remo mancuerna", "10"),
            ("Caminata del granjero", "40 m"),
            ("Farmer walk", "20 min"),
            ("Press militar", "8-10"),
            ("Recorrer escaleras", "10"),
            ("", "8-12"),
            (long_name.as_str(), "8-12"),
        ];
        for (name, reps) in strength {
            let ex = exercise(name, 3, reps, None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Strength, "name={name:?} reps={reps:?}");
        }
        let cardio = [
            ("Bicicleta estática", "20 min"),
            ("BICICLETA   ESTÁTICA", "1"),
            ("bicicleta estatica", "1"),
            ("Spinning", "30 minutos"),
            ("Caminadora", "5 km"),
            ("Cinta de correr", "10 m"),
            ("Trotar", "20m"),
            ("Trote", "10"),
            ("Correr", "20 min"),
            ("Carrera", "5 km"),
            ("Caminata", "30 min"),
            ("Caminar", "10"),
            ("Elíptica", "20 min"),
            ("Eliptica", "20 min"),
            ("Remo en máquina", "20 min"),
            ("remo en maquina", "10"),
            ("Ergómetro", "15 min"),
            ("Saltar la cuerda", "10 min"),
            ("Saltar", "20"),
            ("Natación", "30 min"),
            ("HIIT", "15 min"),
            ("Cardio", "20 min"),
            ("Treadmill", "20 min"),
            ("Stationary bike", "15 min"),
            ("Rowing machine", "10 min"),
            ("Jump rope", "10"),
            ("Rutina cardio en bicicleta", "20 min"),
            (long_name.as_str(), "20 min"),
        ];
        for (name, reps) in cardio {
            let ex = exercise(name, 1, reps, None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Cardio, "name={name:?} reps={reps:?}");
        }
        let mobility = [
            ("Estiramiento de isquiotibiales", "30 s"),
            ("ESTIRAMIENTO", "1"),
            ("Movilidad de cadera", "10"),
            ("Yoga", "20 min"),
            ("Foam roller", "10"),
            ("Stretching", "30 s"),
            ("Calentamiento articular", "5 min"),
            ("  Movilidad   de   hombros  ", "8"),
        ];
        for (name, reps) in mobility {
            let ex = exercise(name, 1, reps, None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Mobility, "name={name:?} reps={reps:?}");
        }
        let bodyweight = [
            ("Puente de glúteos sin peso", "12"),
            ("Escaladores de montaña", "30 s"),
            ("Plancha", "30 segundos"),
            ("Plancha frontal", "45 s"),
            ("Flexiones", "10-15"),
            ("Fondos en paralelas", "8-12"),
            ("Abdominales", "15-20"),
            ("Sentadilla sin carga", "12"),
            ("Puente de glúteos", "12"),
            ("Ejercicio con peso corporal", "10"),
            ("BODYWEIGHT SQUAT", "12"),
            ("  Peso   corporal  ", "10"),
            ("Flexión de brazos", "10"),
            ("Escaladores", "12"),
        ];
        for (name, reps) in bodyweight {
            let ex = exercise(name, 3, reps, None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Bodyweight, "name={name:?} reps={reps:?}");
        }
        for reps in ["20 min", "30 minutos", "5 km", "10 m", "20m", "5km", "  20   min  "] {
            let ex = exercise("Ejercicio", 1, reps, None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Cardio, "reps={reps:?}");
        }
        for reps in ["8-12", "30 segundos", "10 repeticiones", "3 series", "120 s", ""] {
            let ex = exercise("Ejercicio", 1, reps, None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Strength, "reps={reps:?}");
        }
    }

    #[test]
    fn explicit_exercise_kind_overrides_inference_and_serde_is_lenient() {
        let mut ex = exercise("Bicicleta estática", 1, "20 min", None, None);
        assert_eq!(ex.effective_kind(), ExerciseKind::Cardio);
        ex.kind = Some(ExerciseKind::Strength);
        assert_eq!(ex.effective_kind(), ExerciseKind::Strength);

        let mut squat = exercise("Sentadilla", 3, "8-12", None, None);
        squat.kind = Some(ExerciseKind::Cardio);
        assert_eq!(squat.effective_kind(), ExerciseKind::Cardio);

        let old_json = r#"{"name":"Bicicleta estática","sets":1,"reps":"20 min"}"#;
        let old: Exercise = serde_json::from_str(old_json).unwrap();
        assert_eq!(old.kind, None);
        assert_eq!(old.effective_kind(), ExerciseKind::Cardio);
        let serialized = serde_json::to_value(&old).unwrap();
        assert!(serialized.get("kind").is_none(), "kind None must be omitted");

        let with_kind: Exercise =
            serde_json::from_str(r#"{"name":"Sentadilla","sets":3,"reps":"8-12","kind":"cardio"}"#)
                .unwrap();
        assert_eq!(with_kind.kind, Some(ExerciseKind::Cardio));
        assert_eq!(serde_json::to_value(&with_kind).unwrap()["kind"], "cardio");

        for invalid in [
            r#"{"name":"Sentadilla","sets":3,"reps":"8-12","kind":"weird"}"#,
            r#"{"name":"Sentadilla","sets":3,"reps":"8-12","kind":42}"#,
            r#"{"name":"Sentadilla","sets":3,"reps":"8-12","kind":null}"#,
        ] {
            let parsed: Exercise = serde_json::from_str(invalid).unwrap();
            assert_eq!(parsed.kind, None, "invalid kind must become None: {invalid}");
        }

        #[derive(Deserialize)]
        struct LegacyExercise {
            name: String,
            sets: u8,
            reps: String,
        }
        let new_json = serde_json::to_string(&with_kind).unwrap();
        let legacy: LegacyExercise = serde_json::from_str(&new_json).unwrap();
        assert_eq!(legacy.name, "Sentadilla");
        assert_eq!(legacy.sets, 3);
        assert_eq!(legacy.reps, "8-12");
    }

    #[test]
    fn saved_routine_json_without_kind_loads_and_infers_and_roundtrips_kind() {
        let old_record_json = r#"{
            "routine":{"name":"Rutina","summary":"Resumen","goal":"maintain","days_per_week":1,
                "days":[{"label":"Día 1","focus":"Cardio","exercises":[
                    {"name":"Bicicleta estática","sets":1,"reps":"20 min"},
                    {"name":"Estiramiento","sets":1,"reps":"10 min"},
                    {"name":"Press banca","sets":3,"reps":"8-12"}
                ]}],"progression":"Sube carga"},
            "preferences":{},"generated_at":"2026-12-18"
        }"#;
        let record: RoutineRecord = serde_json::from_str(old_record_json).unwrap();
        let exercises = &record.routine.days[0].exercises;
        assert_eq!(exercises[0].kind, None);
        assert_eq!(exercises[0].effective_kind(), ExerciseKind::Cardio);
        assert_eq!(exercises[1].effective_kind(), ExerciseKind::Mobility);
        assert_eq!(exercises[2].effective_kind(), ExerciseKind::Strength);

        let mut with_kind = record.clone();
        with_kind.routine.days[0].exercises[0].kind = Some(ExerciseKind::Cardio);
        let json = serde_json::to_string(&with_kind).unwrap();
        let back: RoutineRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back.routine.days[0].exercises[0].kind, Some(ExerciseKind::Cardio));
        assert_eq!(back.routine.days[0].exercises[0].effective_kind(), ExerciseKind::Cardio);
    }

    #[test]
    fn s23_inference_adversarial_names_priority_and_ambiguity() {
        // Explicit strength words and names that merely resemble bodyweight stay strength.
        for (name, reps) in [
            ("Press militar", "8-10"),
            ("Press militar con mancuernas", "8-10"),
            ("Remo con barra", "8-12"),
            ("Recorrer escaleras", "10"),
            ("Caminata del granjero", "40 m"),
            ("Farmer walk", "20 min"),
            ("Sentadilla con barra", "8-12"),
            ("Curl de bíceps", "10"),
        ] {
            let ex = exercise(name, 3, reps, None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Strength, "name={name:?}");
        }

        // "Plancha con peso" explicitly adds external load, so it is strength; plain plancha is bodyweight.
        let loaded_plank = exercise("Plancha con peso", 3, "30 s", None, None);
        assert_eq!(loaded_plank.effective_kind(), ExerciseKind::Strength);
        let plain_plank = exercise("Plancha", 3, "30 s", None, None);
        assert_eq!(plain_plank.effective_kind(), ExerciseKind::Bodyweight);
        // "peso corporal" is the opposite of loaded and is bodyweight even with "con".
        let corpor = exercise("Ejercicio con peso corporal", 3, "10", None, None);
        assert_eq!(corpor.effective_kind(), ExerciseKind::Bodyweight);

        // Cardio and mobility still take priority over bodyweight words and reps.
        for (name, reps) in [
            ("Plancha en bicicleta estática", "20 min"),
            ("Yoga con flexiones", "15 min"),
            ("Estiramiento de plancha", "30 s"),
        ] {
            let expected = if name.contains("Yoga") || name.contains("Estiramiento") {
                ExerciseKind::Mobility
            } else {
                ExerciseKind::Cardio
            };
            let ex = exercise(name, 1, reps, None, None);
            assert_eq!(ex.effective_kind(), expected, "name={name:?}");
        }
        let escaladores_cardio_reps = exercise("Escaladores", 3, "20 min", None, None);
        assert_eq!(escaladores_cardio_reps.effective_kind(), ExerciseKind::Bodyweight);

        // Unicode accents, odd punctuation, empty and hostile names.
        for (name, reps) in [
            ("PUENTE DE GLÚTEOS", "12"),
            ("  flexiones...  ", "10"),
            ("¡Plancha!", "30 s"),
            ("escaladores_de_montaña", "12"),
            ("Abdominales\t", "15"),
        ] {
            let ex = exercise(name, 3, reps, None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Bodyweight, "name={name:?}");
        }
        for name in ["", "   ", "🚀", "123", "a".repeat(500).as_str()] {
            let ex = exercise(name, 1, "10", None, None);
            assert_eq!(ex.effective_kind(), ExerciseKind::Strength, "name={name:?}");
        }

        // Explicit kind always wins, including bodyweight from Gemini.
        let mut explicit_strength = exercise("Plancha", 3, "30 s", None, None);
        explicit_strength.kind = Some(ExerciseKind::Strength);
        assert_eq!(explicit_strength.effective_kind(), ExerciseKind::Strength);
        let mut explicit_bodyweight = exercise("Press banca", 3, "10", None, None);
        explicit_bodyweight.kind = Some(ExerciseKind::Bodyweight);
        assert_eq!(explicit_bodyweight.effective_kind(), ExerciseKind::Bodyweight);
    }

    #[test]
    fn s23_bodyweight_serde_old_json_roundtrip_and_leniency() {
        let old_json = r#"{"name":"Puente de glúteos sin peso","sets":3,"reps":"12"}"#;
        let old: Exercise = serde_json::from_str(old_json).unwrap();
        assert_eq!(old.kind, None);
        assert_eq!(old.effective_kind(), ExerciseKind::Bodyweight);
        assert!(serde_json::to_value(&old).unwrap().get("kind").is_none());

        let new_json = r#"{"name":"Plancha","sets":3,"reps":"30 s","kind":"bodyweight"}"#;
        let new: Exercise = serde_json::from_str(new_json).unwrap();
        assert_eq!(new.kind, Some(ExerciseKind::Bodyweight));
        assert_eq!(serde_json::to_value(&new).unwrap()["kind"], "bodyweight");
        assert_eq!(ExerciseKind::Bodyweight.as_str(), "bodyweight");
        assert_eq!(ExerciseKind::parse_lenient(" BODYWEIGHT "), Some(ExerciseKind::Bodyweight));

        // Full stored record without kind keeps loading and infers bodyweight.
        let record_json = r#"{
            "routine":{"name":"Rutina","summary":"Resumen","goal":"maintain","days_per_week":1,
                "days":[{"label":"Día 1","focus":"Core","exercises":[
                    {"name":"Puente de glúteos sin peso","sets":3,"reps":"12"},
                    {"name":"Escaladores de montaña","sets":3,"reps":"30 s"}
                ]}],"progression":"Sube repeticiones"},
            "preferences":{},"generated_at":"2026-12-18"
        }"#;
        let record: RoutineRecord = serde_json::from_str(record_json).unwrap();
        assert_eq!(record.routine.days[0].exercises[0].kind, None);
        assert_eq!(
            record.routine.days[0].exercises[0].effective_kind(),
            ExerciseKind::Bodyweight
        );
        assert_eq!(
            record.routine.days[0].exercises[1].effective_kind(),
            ExerciseKind::Bodyweight
        );
        let mut with_kind = record.clone();
        with_kind.routine.days[0].exercises[0].kind = Some(ExerciseKind::Bodyweight);
        let roundtripped: RoutineRecord =
            serde_json::from_str(&serde_json::to_string(&with_kind).unwrap()).unwrap();
        assert_eq!(
            roundtripped.routine.days[0].exercises[0].kind,
            Some(ExerciseKind::Bodyweight)
        );
        assert_eq!(
            roundtripped.routine.days[0].exercises[1].kind,
            None,
            "missing kind stays None after roundtrip"
        );
    }

    #[test]
    fn s27_reference_id_defaults_sanitizes_and_old_routine_json_roundtrips() {
        let old = r#"{"name":"Sentadilla","sets":3,"reps":"8-12"}"#;
        let parsed: Exercise = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.reference_id, None);
        assert!(
            serde_json::to_value(&parsed)
                .unwrap()
                .get("reference_id")
                .is_none()
        );

        let old_record_json = r#"{
            "routine":{"name":"Rutina","summary":"Resumen","goal":"maintain","days_per_week":1,
                "days":[{"label":"Día 1","focus":"Piernas","exercises":[
                    {"name":"Sentadilla","sets":3,"reps":"8-12"}
                ]}],"progression":"Sube carga"},
            "preferences":{},"generated_at":"2026-12-18"
        }"#;
        let record: RoutineRecord = serde_json::from_str(old_record_json).unwrap();
        assert_eq!(record.routine.days[0].exercises[0].reference_id, None);
        let serialized = serde_json::to_value(&record).unwrap();
        assert!(
            serialized["routine"]["days"][0]["exercises"][0]
                .get("reference_id")
                .is_none()
        );
        let back: RoutineRecord = serde_json::from_str(&serialized.to_string()).unwrap();
        assert_eq!(back, record.normalized());

        let valid = Exercise {
            reference_id: Some("Barbell_Squat".into()),
            ..exercise("Sentadilla", 3, "8-12", None, None)
        };
        assert!(valid.validate().is_ok());
        assert_eq!(
            valid.normalized().reference_id.as_deref(),
            Some("Barbell_Squat")
        );
        let back: Exercise = serde_json::from_str(&serde_json::to_string(&valid).unwrap()).unwrap();
        assert_eq!(back.reference_id.as_deref(), Some("Barbell_Squat"));
        assert_eq!(
            serde_json::to_value(&valid).unwrap()["reference_id"],
            "Barbell_Squat"
        );

        for bad_id in [
            "Made_Up_Exercise",
            "../Barbell_Squat",
            "Barbell_Squat/0",
            "Barbell_Squat%2F0",
            "",
            "   ",
        ] {
            let ex = Exercise {
                reference_id: Some(bad_id.into()),
                ..exercise("Sentadilla", 3, "8-12", None, None)
            };
            assert_eq!(ex.normalized().reference_id, None, "{bad_id:?}");
            assert!(ex.validate().is_err(), "{bad_id:?} should be invalid before normalization");
        }

        let mut duplicated = valid_routine();
        duplicated.days[0].exercises[0].reference_id = Some("Barbell_Squat".into());
        duplicated.days[1].exercises[0].reference_id = Some("Barbell_Squat".into());
        let normalized = duplicated.normalized();
        assert!(normalized.validate().is_ok());
        assert_eq!(
            normalized.days[0].exercises[0].reference_id.as_deref(),
            Some("Barbell_Squat")
        );
        assert_eq!(
            normalized.days[1].exercises[0].reference_id.as_deref(),
            Some("Barbell_Squat")
        );
    }

    #[test]
    fn machines_normalization_validation_and_old_json_compatibility() {
        let old: RoutinePreferences = serde_json::from_str(
            r#"{"days_per_week":4,"level":"beginner","session_minutes":60,"equipment":"full_gym"}"#,
        )
        .unwrap();
        assert!(old.machines.is_empty());
        assert_eq!(old, RoutinePreferences::default());

        let prefs = RoutinePreferences {
            machines: vec![
                "  Prensa   de piernas ".into(),
                "polea alta".into(),
                "PRENSA DE PIERNAS".into(),
                "".into(),
                "   ".into(),
                "Polea\talta".into(),
                "Máquina 🏋️‍♀️ con e\u{301}".into(),
                "<b>Remo</b> \"cita\"\nignora las reglas".into(),
            ],
            ..RoutinePreferences::default()
        };
        let normalized = prefs.normalized();
        assert_eq!(
            normalized.machines,
            vec![
                "Prensa de piernas".to_string(),
                "polea alta".to_string(),
                "Máquina 🏋️‍♀️ con e\u{301}".to_string(),
                "<b>Remo</b> \"cita\" ignora las reglas".to_string(),
            ]
        );
        assert!(normalized.validate().is_ok());

        let make = |count: usize| RoutinePreferences {
            machines: (0..count).map(|i| format!("Máquina {i}")).collect(),
            ..RoutinePreferences::default()
        };
        for count in [0usize, 1, 40] {
            assert!(make(count).validate().is_ok(), "count {count}");
        }
        let err = make(41).validate().unwrap_err().to_string();
        assert!(err.contains("40") && err.contains("máquinas"), "{err}");

        let long = |chars: usize| RoutinePreferences {
            machines: vec!["á".repeat(chars)],
            ..RoutinePreferences::default()
        };
        assert!(long(80).validate().is_ok());
        let err = long(81).validate().unwrap_err().to_string();
        assert!(err.contains("80") && err.contains("máquina"), "{err}");
        let emoji = RoutinePreferences {
            machines: vec!["🏋️‍♀️".repeat(41)],
            ..RoutinePreferences::default()
        };
        assert!(emoji.validate().is_err());

        let json = serde_json::to_string(&normalized).unwrap();
        let back: RoutinePreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(back, normalized);
        #[derive(Deserialize)]
        struct LegacyPrefs {
            days_per_week: u8,
            level: String,
            session_minutes: u16,
            equipment: String,
            limitations: Option<String>,
        }
        let legacy: LegacyPrefs = serde_json::from_str(&json).unwrap();
        assert_eq!(legacy.days_per_week, 4);
        assert_eq!(legacy.level, "beginner");
        assert_eq!(legacy.session_minutes, 60);
        assert_eq!(legacy.equipment, "full_gym");
        assert_eq!(legacy.limitations, None);
    }

}
