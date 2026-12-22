//! Per-exercise routine log: completed sets mask and recorded load per local date.

use serde::{Deserialize, Serialize};

use crate::routine::is_valid_date;

pub const MAX_EXERCISE_NAME_CHARS: usize = 120;
pub const MAX_SET_BIT: u16 = 9;
pub const MAX_SET_MASK: u16 = (1 << (MAX_SET_BIT + 1)) - 1;
pub const MAX_DAY_INDEX: u8 = 6;
pub const MAX_KG: f64 = 1000.0;

/// Validation errors for the routine exercise log.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ExerciseLogError {
    #[error("{0}")]
    Invalid(String),
}

fn invalid(message: impl Into<String>) -> ExerciseLogError {
    ExerciseLogError::Invalid(message.into())
}

/// Saved state of one exercise for one routine day on one local date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExerciseLog {
    pub date: String,
    pub day_index: u8,
    pub exercise_name: String,
    pub kg: Option<f64>,
    pub sets_mask: u16,
}

pub fn validate_log_date(date: &str) -> Result<(), ExerciseLogError> {
    if is_valid_date(date) {
        Ok(())
    } else {
        Err(invalid("La fecha debe ser una fecha válida YYYY-MM-DD"))
    }
}

/// Trims, lowercases and collapses spaces so differently typed names match.
pub fn normalize_exercise_name(name: &str) -> Result<String, ExerciseLogError> {
    if name.chars().any(char::is_control) {
        return Err(invalid(
            "El nombre del ejercicio contiene caracteres no permitidos",
        ));
    }
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(invalid("El nombre del ejercicio no puede estar vacío"));
    }
    if trimmed.chars().count() > MAX_EXERCISE_NAME_CHARS {
        return Err(invalid(format!(
            "El nombre del ejercicio no puede superar {MAX_EXERCISE_NAME_CHARS} caracteres"
        )));
    }
    let normalized: String = trimmed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .flat_map(char::to_lowercase)
        .collect();
    if normalized.chars().count() > MAX_EXERCISE_NAME_CHARS {
        return Err(invalid(format!(
            "El nombre del ejercicio no puede superar {MAX_EXERCISE_NAME_CHARS} caracteres"
        )));
    }
    Ok(normalized)
}

/// Validates every field and returns the normalized exercise name.
pub fn validate_exercise_log(
    date: &str,
    day_index: u8,
    exercise_name: &str,
    kg: Option<f64>,
    sets_mask: u16,
) -> Result<String, ExerciseLogError> {
    validate_log_date(date)?;
    if day_index > MAX_DAY_INDEX {
        return Err(invalid("El día de la rutina debe estar entre 0 y 6"));
    }
    if sets_mask & !MAX_SET_MASK != 0 {
        return Err(invalid(
            "Las series hechas solo pueden usar los bits 0 a 9",
        ));
    }
    if let Some(value) = kg
        && (!value.is_finite() || !(0.0..=MAX_KG).contains(&value))
    {
        return Err(invalid("El peso debe ser un número finito entre 0 y 1000 kg"));
    }
    normalize_exercise_name(exercise_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> (&'static str, u8, &'static str, Option<f64>, u16) {
        ("2026-12-18", 0, "Press de banca con barra", Some(60.0), 0b101)
    }

    #[test]
    fn names_are_trimmed_lowercased_and_space_collapsed() {
        let a = normalize_exercise_name("Press de banca con barra ").unwrap();
        let b = normalize_exercise_name("  press   de   banca con barra").unwrap();
        assert_eq!(a, "press de banca con barra");
        assert_eq!(b, a);
        assert_eq!(
            normalize_exercise_name("  SENTADILLA  ").unwrap(),
            "sentadilla"
        );
        assert_eq!(
            normalize_exercise_name("Elevación de talones").unwrap(),
            "elevación de talones"
        );
    }

    #[test]
    fn rejects_blank_oversized_and_control_character_names() {
        for bad in ["", "   ", "\t", "Press\nBanca", "Press\r", "Press\u{0}"] {
            assert!(
                normalize_exercise_name(bad).is_err(),
                "name should be rejected: {bad:?}"
            );
        }
        let limit = "x".repeat(120);
        assert_eq!(normalize_exercise_name(&limit).unwrap(), limit);
        assert!(normalize_exercise_name(&"x".repeat(121)).is_err());
        assert!(normalize_exercise_name(&format!("  {}  ", "x".repeat(121))).is_err());
    }

    #[test]
    fn rejects_invalid_dates_including_non_leap_february_29() {
        for bad in [
            "",
            "2026-1-1",
            "2026-13-01",
            "2026-00-10",
            "2026-02-29",
            "2025-02-29",
            "1900-02-29",
            "2026-04-31",
            "2026-12-32",
            "2026/12/18",
            "2026-12-18T10:00:00",
            "abcd-ef-gh",
        ] {
            assert!(
                validate_log_date(bad).is_err(),
                "date should be rejected: {bad:?}"
            );
        }
        for good in ["2026-12-18", "2024-02-29", "2000-02-29", "2026-01-01"] {
            assert!(validate_log_date(good).is_ok(), "date should pass: {good}");
        }
    }

    #[test]
    fn rejects_bad_day_index_kg_and_set_mask() {
        let (d, _, n, _, _) = valid();
        assert!(validate_exercise_log(d, 0, n, Some(0.0), 0).is_ok());
        assert!(validate_exercise_log(d, 6, n, Some(1000.0), MAX_SET_MASK).is_ok());
        assert!(validate_exercise_log(d, 2, n, None, 0b111).is_ok());
        assert!(validate_exercise_log(d, 7, n, None, 0).is_err());
        assert!(validate_exercise_log(d, 255, n, None, 0).is_err());

        for bad_kg in [
            -0.01,
            -100.0,
            1000.01,
            1001.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MAX,
        ] {
            assert!(
                validate_exercise_log(d, 0, n, Some(bad_kg), 0).is_err(),
                "kg should be rejected: {bad_kg}"
            );
        }

        for bad_mask in [1u16 << 10, 1 << 11, 1 << 15, u16::MAX] {
            assert!(
                validate_exercise_log(d, 0, n, None, bad_mask).is_err(),
                "mask should be rejected: {bad_mask:#b}"
            );
        }
        assert!(validate_exercise_log(d, 0, n, None, 0x3FF).is_ok());
        assert!(validate_exercise_log(d, 0, n, None, 0x400).is_err());
    }
}
