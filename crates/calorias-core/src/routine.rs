//! Personalized gym routine: preferences, generated routine, validation and storage shape.

use std::future::Future;

use serde::{Deserialize, Serialize};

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
}

impl Default for RoutinePreferences {
    fn default() -> Self {
        Self {
            days_per_week: 4,
            level: "beginner".to_owned(),
            session_minutes: 60,
            equipment: "full_gym".to_owned(),
            limitations: None,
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
        if !(30..=120).contains(&self.session_minutes) {
            return Err(invalid(
                "La duración por sesión debe estar entre 30 y 120 minutos",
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
        )
    }
}

/// One exercise inside a routine day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exercise {
    pub name: String,
    pub sets: u8,
    pub reps: String,
    #[serde(default)]
    pub rest_seconds: Option<u16>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Exercise {
    pub fn normalized(&self) -> Self {
        Self {
            name: self.name.trim().to_owned(),
            sets: self.sets,
            reps: self.reps.trim().to_owned(),
            rest_seconds: self.rest_seconds,
            notes: trimmed_optional(self.notes.as_deref()),
        }
    }

    fn validate(&self) -> Result<(), RoutineError> {
        validate_required_text("El nombre del ejercicio", &self.name, 80)?;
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

        for minutes in [0u16, 29, 121, 65535] {
            let mut p = base.clone();
            p.session_minutes = minutes;
            assert!(p.validate().is_err(), "minutes {minutes} should fail");
        }
        for minutes in [30u16, 45, 60, 75, 120] {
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
}
