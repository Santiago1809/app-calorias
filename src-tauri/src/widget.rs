//! Android home-screen balance widget summary.
//!
//! The Rust side writes an atomic, small JSON snapshot (`soma-widget.json`)
//! into `app_data_dir()` (the app data directory root on Android) that the
//! native Kotlin widget reads on `onUpdate` and refreshes through a
//! `FileObserver` whenever a new snapshot lands.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use calorias_core::adapters::sqlite::MealLog;
use serde::{Deserialize, Serialize};

use crate::backend::{
    DEFAULT_GOAL_KCAL, build_plan_overview, effective_goal_kcal, is_valid_date, parse_stored_goal,
    stored_adaptive,
};

pub const WIDGET_FILE_NAME: &str = "soma-widget.json";
const MAX_KCAL: f64 = 1_000_000.0;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Snapshot consumed by `WidgetProvider` in the Android app.
///
/// Shape (exact keys, snake_case):
/// `{"date":"YYYY-MM-DD","goal_kcal":2000,"consumed_kcal":865,"remaining_kcal":1135,"updated_at_unix":123}`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetSummary {
    pub date: String,
    pub goal_kcal: i64,
    pub consumed_kcal: i64,
    pub remaining_kcal: i64,
    pub updated_at_unix: i64,
}

fn sanitize_goal(value: f64) -> i64 {
    if !value.is_finite() || value <= 0.0 || value > MAX_KCAL {
        DEFAULT_GOAL_KCAL as i64
    } else {
        (value.round() as i64).max(1)
    }
}

fn sanitize_consumed(value: f64) -> i64 {
    if !value.is_finite() || value < 0.0 {
        0
    } else if value > MAX_KCAL {
        MAX_KCAL as i64
    } else {
        (value.round() as i64).max(0)
    }
}

fn sanitize_timestamp(value: i64) -> i64 {
    value.max(0)
}

/// Builds a sanitized summary. Non-finite, negative or huge kcal values never
/// reach the widget: the goal falls back to the default and consumed is clamped.
pub fn build_summary(
    date: &str,
    goal_kcal: f64,
    consumed_kcal: f64,
    updated_at_unix: i64,
) -> WidgetSummary {
    let goal = sanitize_goal(goal_kcal);
    let consumed = sanitize_consumed(consumed_kcal);
    WidgetSummary {
        date: date.to_string(),
        goal_kcal: goal,
        consumed_kcal: consumed,
        remaining_kcal: goal.saturating_sub(consumed),
        updated_at_unix: sanitize_timestamp(updated_at_unix),
    }
}

/// Serializes a summary, rejecting malformed dates before anything is written.
pub fn summary_json(summary: &WidgetSummary) -> Result<String, String> {
    if !is_valid_date(&summary.date) {
        return Err("Fecha inválida.".into());
    }
    serde_json::to_string(summary).map_err(|err| format!("No pude serializar el widget: {err}"))
}

/// Computes the effective daily summary exactly like `load_today` (profile +
/// latest measurement plan target when available, otherwise `goal_kcal`).
pub fn summary_for_log(
    log: &MealLog,
    date: &str,
    now_unix: i64,
) -> Result<WidgetSummary, String> {
    if !is_valid_date(date) {
        return Err("Fecha inválida.".into());
    }
    let fallback_goal = parse_stored_goal(
        log.get_setting("goal_kcal")
            .map_err(|err| format!("No pude leer los ajustes del widget: {err}"))?
            .as_deref(),
    );
    let profile = log.load_profile().ok().flatten();
    let measurements = log
        .list_measurements()
        .map_err(|err| format!("No pude leer las mediciones del widget: {err}"))?;
    let intake = log
        .intake_by_day()
        .map_err(|err| format!("No pude leer la ingesta del widget: {err}"))?;
    let adaptive = stored_adaptive(
        log.get_setting("adaptive")
            .map_err(|err| format!("No pude leer los ajustes del widget: {err}"))?
            .as_deref(),
    );
    let overview = build_plan_overview(
        profile,
        measurements,
        date,
        fallback_goal,
        &intake,
        adaptive,
    );
    let goal_kcal = effective_goal_kcal(fallback_goal, overview.plan.as_ref());
    let daily = log
        .daily_summary(date, goal_kcal)
        .map_err(|err| format!("No pude resumir el día del widget: {err}"))?;
    Ok(build_summary(date, goal_kcal, daily.consumed.kcal, now_unix))
}

/// Atomically writes the summary into `dir/soma-widget.json` (temp file in the
/// same directory + rename) so the widget never reads a half-written file.
pub fn write_summary(dir: &Path, summary: &WidgetSummary) -> Result<PathBuf, String> {
    let json = summary_json(summary)?;
    fs::create_dir_all(dir).map_err(|err| format!("No pude crear la carpeta del widget: {err}"))?;
    let target = dir.join(WIDGET_FILE_NAME);
    let nonce = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = dir.join(format!(
        ".{WIDGET_FILE_NAME}.{}.{}.tmp",
        std::process::id(),
        nonce
    ));

    let write_result = (|| -> Result<(), String> {
        let mut file =
            File::create(&temp).map_err(|err| format!("No pude escribir el widget: {err}"))?;
        file.write_all(json.as_bytes())
            .map_err(|err| format!("No pude escribir el widget: {err}"))?;
        let _ = file.sync_all();
        drop(file);
        fs::rename(&temp, &target)
            .map_err(|err| format!("No pude guardar el widget: {err}"))?;
        Ok(())
    })();

    if write_result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    write_result.map(|()| target)
}

/// Current local calendar date (`YYYY-MM-DD`) for hooks without an explicit day.
pub fn current_local_ymd() -> Option<String> {
    let formatted = chrono::Local::now().format("%Y-%m-%d").to_string();
    is_valid_date(&formatted).then_some(formatted)
}

/// Unix epoch seconds, clamped to 0 for clocks before 1970.
pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().min(i64::MAX as u64) as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use calorias_core::domain::{FoodItem, Meal, Nutrients};
    use calorias_core::plan::{ActivityLevel, Goal, Measurement, Profile, Sex};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "soma-widget-test-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn meal(date: &str, kcal: f64) -> Meal {
        Meal {
            id: None,
            date: date.into(),
            eaten_at_unix: 1_700_000_000,
            items: vec![FoodItem {
                name: "Arroz".into(),
                grams: 100.0,
                nutrients: Nutrients {
                    kcal,
                    protein_g: 2.7,
                    carbs_g: 28.0,
                    fat_g: 0.3,
                },
                unit: calorias_core::domain::PortionUnit::G,
                source: None,
            }],
        }
    }

    fn profile() -> Profile {
        Profile {
            sex: Sex::Male,
            birth_date: "1996-01-01".into(),
            height_cm: 180.0,
            activity_level: ActivityLevel::Moderate,
            goal: Goal::Lose,
            pace_kg_per_week: 0.5,
            target_weight_kg: Some(75.0),
        }
    }

    fn measurement(date: &str, weight_kg: f64) -> Measurement {
        Measurement {
            date: date.into(),
            weight_kg,
            waist_cm: Some(90.0),
            neck_cm: Some(38.0),
            hip_cm: None,
        }
    }

    #[test]
    fn summary_rounds_negative_remaining_and_sanitizes_hostile_numbers() {
        let normal = build_summary("2026-12-18", 2000.0, 865.4, 123);
        assert_eq!(
            normal,
            WidgetSummary {
                date: "2026-12-18".into(),
                goal_kcal: 2000,
                consumed_kcal: 865,
                remaining_kcal: 1135,
                updated_at_unix: 123,
            }
        );

        let over = build_summary("2026-12-18", 2000.0, 2125.6, -50);
        assert_eq!(over.goal_kcal, 2000);
        assert_eq!(over.consumed_kcal, 2126);
        assert_eq!(over.remaining_kcal, -126);
        assert_eq!(over.updated_at_unix, 0);

        for hostile_goal in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -5.0, 0.0, 1e12] {
            let summary = build_summary("2026-12-18", hostile_goal, 100.0, 1);
            assert_eq!(summary.goal_kcal, DEFAULT_GOAL_KCAL as i64, "goal {hostile_goal}");
        }
        for (hostile_consumed, expected) in [
            (f64::NAN, 0),
            (f64::INFINITY, 0),
            (f64::NEG_INFINITY, 0),
            (-1.0, 0),
            (1e12, MAX_KCAL as i64),
        ] {
            let summary = build_summary("2026-12-18", 2000.0, hostile_consumed, 1);
            assert_eq!(summary.consumed_kcal, expected, "consumed {hostile_consumed}");
            assert_eq!(summary.remaining_kcal, summary.goal_kcal - expected);
        }
        let huge = build_summary("2026-12-18", f64::MAX, f64::MAX, i64::MIN);
        assert_eq!(huge.goal_kcal, DEFAULT_GOAL_KCAL as i64);
        assert_eq!(huge.consumed_kcal, MAX_KCAL as i64);
        assert_eq!(huge.remaining_kcal, DEFAULT_GOAL_KCAL as i64 - MAX_KCAL as i64);
        assert_eq!(huge.updated_at_unix, 0);
    }

    #[test]
    fn json_has_exact_shape_and_rejects_bad_dates() {
        let summary = build_summary("2026-12-18", 2000.0, 865.0, 123);
        let json = summary_json(&summary).unwrap();
        assert_eq!(
            json,
            r#"{"date":"2026-12-18","goal_kcal":2000,"consumed_kcal":865,"remaining_kcal":1135,"updated_at_unix":123}"#
        );
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "date": "2026-12-18",
                "goal_kcal": 2000,
                "consumed_kcal": 865,
                "remaining_kcal": 1135,
                "updated_at_unix": 123
            })
        );

        for bad_date in ["", "2026-13-01", "2026-02-30", "18-12-2026", "2026-12-18\n", "hoy"] {
            let bad = build_summary(bad_date, 2000.0, 0.0, 1);
            assert!(summary_json(&bad).is_err(), "date {bad_date:?}");
        }
    }

    #[test]
    fn atomic_write_creates_directory_replaces_and_leaves_no_temp_files() {
        let tmp = TempDir::new();
        let dir = tmp.path().join("nested").join("files");
        let first = build_summary("2026-12-18", 2000.0, 865.0, 1);
        let second = build_summary("2026-12-18", 2000.0, 900.0, 2);

        let target = write_summary(&dir, &first).unwrap();
        assert_eq!(target, dir.join(WIDGET_FILE_NAME));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), summary_json(&first).unwrap());

        write_summary(&dir, &second).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), summary_json(&second).unwrap());

        let entries: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![WIDGET_FILE_NAME.to_string()]);

        let bad = build_summary("not-a-date", 2000.0, 0.0, 3);
        assert!(write_summary(&dir, &bad).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), summary_json(&second).unwrap());
        let entries_after: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries_after, vec![WIDGET_FILE_NAME.to_string()]);

        let file_as_dir = tmp.path().join("not-a-dir");
        std::fs::write(&file_as_dir, b"x").unwrap();
        assert!(write_summary(&file_as_dir, &first).is_err());
        assert_eq!(std::fs::read_to_string(&file_as_dir).unwrap(), "x");
    }

    #[test]
    fn concurrent_readers_never_observe_partial_json() {
        let tmp = TempDir::new();
        let dir = tmp.path().to_path_buf();
        let initial = build_summary("2026-12-18", 2000.0, 0.0, 1);
        write_summary(&dir, &initial).unwrap();
        let target = dir.join(WIDGET_FILE_NAME);

        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reader_done = done.clone();
        let reader_target = target.clone();
        let reader = std::thread::spawn(move || {
            let mut reads = 0u32;
            while !reader_done.load(Ordering::Relaxed) || reads < 200 {
                match std::fs::read_to_string(&reader_target) {
                    Ok(raw) => {
                        let parsed: WidgetSummary = serde_json::from_str(&raw)
                            .unwrap_or_else(|err| panic!("partial JSON observed: {err}: {raw:?}"));
                        assert_eq!(parsed.date, "2026-12-18");
                        reads += 1;
                    }
                    Err(err) => panic!("summary disappeared mid-write: {err}"),
                }
                if reads > 5000 {
                    break;
                }
            }
        });

        for i in 0..200 {
            let summary = build_summary("2026-12-18", 2000.0, i as f64, i);
            write_summary(&dir, &summary).unwrap();
        }
        done.store(true, Ordering::Relaxed);
        reader.join().unwrap();
    }

    #[test]
    fn summary_for_log_uses_effective_goal_meals_and_ignores_other_days() {
        let mut log = MealLog::open_in_memory().unwrap();
        let empty = summary_for_log(&log, "2026-12-18", 42).unwrap();
        assert_eq!(
            empty,
            build_summary("2026-12-18", 2000.0, 0.0, 42)
        );

        log.set_setting("goal_kcal", "1800").unwrap();
        log.add_meal(&meal("2026-12-18", 400.0)).unwrap();
        log.add_meal(&meal("2026-12-18", 300.0)).unwrap();
        log.add_meal(&meal("2026-12-17", 900.0)).unwrap();
        let with_meals = summary_for_log(&log, "2026-12-18", 43).unwrap();
        assert_eq!(with_meals.goal_kcal, 1800);
        assert_eq!(with_meals.consumed_kcal, 700);
        assert_eq!(with_meals.remaining_kcal, 1100);
        assert_eq!(with_meals.updated_at_unix, 43);

        let over = summary_for_log(&log, "2026-12-16", 44).unwrap();
        let day = summary_for_log(&log, "2026-12-18", 44).unwrap();
        assert_eq!(over.goal_kcal, day.goal_kcal);
        assert!(summary_for_log(&log, "2026-13-01", 1).is_err());
        assert!(summary_for_log(&log, "", 1).is_err());
    }

    #[test]
    fn summary_for_log_plan_target_overrides_manual_goal_and_can_go_negative() {
        let mut log = MealLog::open_in_memory().unwrap();
        log.set_setting("goal_kcal", "1800").unwrap();
        log.save_profile(&profile()).unwrap();
        log.upsert_measurement(&measurement("2026-01-01", 80.0)).unwrap();
        log.add_meal(&meal("2026-12-18", 2500.0)).unwrap();

        let summary = summary_for_log(&log, "2026-12-18", 7).unwrap();
        assert_eq!(summary.goal_kcal, 2210);
        assert_eq!(summary.consumed_kcal, 2500);
        assert_eq!(summary.remaining_kcal, -290);
        assert_eq!(summary.updated_at_unix, 7);
        assert_eq!(summary.date, "2026-12-18");

        // Corrupt profile behaves like no plan, falling back to the manual goal.
        log.set_setting("profile", "not json").unwrap();
        let fallback = summary_for_log(&log, "2026-12-18", 7).unwrap();
        assert_eq!(fallback.goal_kcal, 1800);
        assert_eq!(fallback.remaining_kcal, 1800 - 2500);
    }

    #[test]
    fn summary_for_log_does_not_write_files_by_itself() {
        let tmp = TempDir::new();
        let log = MealLog::open_in_memory().unwrap();
        let _ = summary_for_log(&log, "2026-12-18", 1).unwrap();
        let count = std::fs::read_dir(tmp.path()).unwrap().count();
        assert_eq!(count, 0);
        assert!(!tmp.path().join(WIDGET_FILE_NAME).exists());
    }

    #[test]
    fn date_and_clock_helpers_return_sane_values() {
        let today = current_local_ymd().unwrap();
        assert!(is_valid_date(&today));
        assert_eq!(today.len(), 10);
        assert!(now_unix_secs() > 0);
    }
}
