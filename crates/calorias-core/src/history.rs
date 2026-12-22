//! Calorie history aggregation, goal history lookup and period filtering.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::plan::{
    DailyIntake, Measurement, civil_from_days, days_from_civil, format_date, parse_date_raw,
};

pub const DEFAULT_GOAL_KCAL: f64 = 2000.0;

/// Period selector used by Historial and Progreso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryRange {
    #[serde(rename = "7")]
    D7,
    #[serde(rename = "14")]
    D14,
    #[serde(rename = "30")]
    D30,
    #[serde(rename = "90")]
    D90,
    #[serde(rename = "all")]
    All,
}

impl HistoryRange {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "7" => Some(Self::D7),
            "14" => Some(Self::D14),
            "30" => Some(Self::D30),
            "90" => Some(Self::D90),
            "all" | "todo" => Some(Self::All),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::D7 => "7",
            Self::D14 => "14",
            Self::D30 => "30",
            Self::D90 => "90",
            Self::All => "all",
        }
    }

    /// Number of calendar days for fixed ranges; `None` means all logged data.
    pub fn days(self) -> Option<i64> {
        match self {
            Self::D7 => Some(7),
            Self::D14 => Some(14),
            Self::D30 => Some(30),
            Self::D90 => Some(90),
            Self::All => None,
        }
    }
}

/// One row of `goal_history`. A row applies from its date forward until the next row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalEntry {
    pub date: String,
    pub kcal: f64,
}

/// Per-day status against that day's goal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DayStatus {
    InGoal,
    Over { excess_kcal: f64 },
    NoLog,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryDay {
    pub date: String,
    pub kcal: Option<f64>,
    pub goal_kcal: f64,
    pub status: DayStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryReport {
    pub range: HistoryRange,
    /// Calendar days of the period in chronological order (oldest first).
    pub days: Vec<HistoryDay>,
    pub days_in_goal: u32,
    pub days_over: u32,
    /// Average kcal over logged days only; `None` when nothing was logged.
    pub average_kcal: Option<f64>,
    /// Consecutive InGoal days ending at the last day of the period (today).
    pub streak_days: u32,
}

pub fn is_valid_date(date: &str) -> bool {
    parse_date_raw(date).is_ok()
}

fn sanitize_goal(kcal: f64, fallback: f64) -> f64 {
    if kcal.is_finite() && kcal > 0.0 {
        kcal
    } else {
        fallback
    }
}

/// Normalizes goal history: valid rows only, sorted by date; when the same date
/// appears more than once the last occurrence in input order wins.
fn normalize_goals(goals: &[GoalEntry]) -> Vec<GoalEntry> {
    let mut valid: Vec<GoalEntry> = goals
        .iter()
        .filter(|entry| is_valid_date(&entry.date) && entry.kcal.is_finite() && entry.kcal > 0.0)
        .cloned()
        .collect();
    valid.sort_by(|a, b| a.date.cmp(&b.date));
    let mut deduped: BTreeMap<String, f64> = BTreeMap::new();
    for entry in valid {
        deduped.insert(entry.date, entry.kcal);
    }
    deduped
        .into_iter()
        .map(|(date, kcal)| GoalEntry { date, kcal })
        .collect()
}

fn goal_for_date(goals: &[GoalEntry], date: &str, current_goal: f64) -> f64 {
    if goals.is_empty() {
        return sanitize_goal(current_goal, DEFAULT_GOAL_KCAL);
    }
    let idx = goals.partition_point(|entry| entry.date.as_str() <= date);
    if idx == 0 {
        goals[0].kcal
    } else {
        goals[idx - 1].kcal
    }
}

/// Builds the calorie history report for the period ending on `today`.
pub fn build_history(
    today: &str,
    range: HistoryRange,
    intake: &[DailyIntake],
    goals: &[GoalEntry],
    current_goal_kcal: f64,
) -> HistoryReport {
    let empty = || HistoryReport {
        range,
        days: Vec::new(),
        days_in_goal: 0,
        days_over: 0,
        average_kcal: None,
        streak_days: 0,
    };
    let Ok(today_date) = parse_date_raw(today) else {
        return empty();
    };
    let today_day = days_from_civil(today_date);

    let mut totals: BTreeMap<i64, f64> = BTreeMap::new();
    for entry in intake {
        let Ok(date) = parse_date_raw(&entry.date) else {
            continue;
        };
        if !entry.kcal.is_finite() {
            continue;
        }
        let day = days_from_civil(date);
        if day > today_day {
            continue;
        }
        *totals.entry(day).or_insert(0.0) += entry.kcal;
    }

    let start_day = match range.days() {
        Some(n) => today_day - (n - 1),
        None => totals.keys().next().copied().unwrap_or(today_day),
    };
    let goals = normalize_goals(goals);
    let current_goal = sanitize_goal(current_goal_kcal, DEFAULT_GOAL_KCAL);

    let mut days = Vec::new();
    let mut days_in_goal = 0u32;
    let mut days_over = 0u32;
    let mut logged_sum = 0.0;
    let mut logged_count = 0u32;
    for day in start_day..=today_day {
        let date = format_date(civil_from_days(day));
        let goal_kcal = goal_for_date(&goals, &date, current_goal);
        let kcal = totals.get(&day).copied();
        let status = match kcal {
            None => DayStatus::NoLog,
            Some(kcal) if kcal <= goal_kcal => {
                days_in_goal += 1;
                logged_sum += kcal;
                logged_count += 1;
                DayStatus::InGoal
            }
            Some(kcal) => {
                days_over += 1;
                logged_sum += kcal;
                logged_count += 1;
                DayStatus::Over {
                    excess_kcal: kcal - goal_kcal,
                }
            }
        };
        days.push(HistoryDay {
            date,
            kcal,
            goal_kcal,
            status,
        });
    }

    let streak_days = days
        .iter()
        .rev()
        .take_while(|day| matches!(day.status, DayStatus::InGoal))
        .count() as u32;

    HistoryReport {
        range,
        days,
        days_in_goal,
        days_over,
        average_kcal: if logged_count > 0 {
            Some(logged_sum / f64::from(logged_count))
        } else {
            None
        },
        streak_days,
    }
}

/// Filters measurements to the selected period ending on `today`, sorted by date.
pub fn filter_measurements_range(
    measurements: &[Measurement],
    today: &str,
    range: HistoryRange,
) -> Vec<Measurement> {
    let Ok(today_date) = parse_date_raw(today) else {
        return Vec::new();
    };
    let today_day = days_from_civil(today_date);
    let start_day = range.days().map(|n| today_day - (n - 1));
    let mut filtered: Vec<Measurement> = measurements
        .iter()
        .filter(|measurement| {
            let Ok(date) = parse_date_raw(&measurement.date) else {
                return false;
            };
            let day = days_from_civil(date);
            day <= today_day && start_day.is_none_or(|start| day >= start)
        })
        .cloned()
        .collect();
    filtered.sort_by(|a, b| a.date.cmp(&b.date));
    filtered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intake(date: &str, kcal: f64) -> DailyIntake {
        DailyIntake {
            date: date.into(),
            kcal,
        }
    }

    fn goal(date: &str, kcal: f64) -> GoalEntry {
        GoalEntry {
            date: date.into(),
            kcal,
        }
    }

    fn measurement(date: &str, weight: f64) -> Measurement {
        Measurement {
            date: date.into(),
            weight_kg: weight,
            waist_cm: None,
            neck_cm: None,
            hip_cm: None,
        }
    }

    fn day<'a>(report: &'a HistoryReport, date: &str) -> &'a HistoryDay {
        report
            .days
            .iter()
            .find(|d| d.date == date)
            .unwrap_or_else(|| panic!("missing day {date}"))
    }

    #[test]
    fn range_parse_covers_all_options_and_rejects_unknown() {
        for (raw, expected) in [
            ("7", HistoryRange::D7),
            (" 14 ", HistoryRange::D14),
            ("30", HistoryRange::D30),
            ("90", HistoryRange::D90),
            ("all", HistoryRange::All),
            ("todo", HistoryRange::All),
        ] {
            assert_eq!(HistoryRange::parse(raw), Some(expected), "{raw:?}");
            assert_eq!(HistoryRange::parse(expected.as_str()), Some(expected));
        }
        for bad in ["", "1", "365", "week", "0", "-7"] {
            assert_eq!(HistoryRange::parse(bad), None, "{bad:?}");
        }
        assert_eq!(HistoryRange::D14.days(), Some(14));
        assert_eq!(HistoryRange::All.days(), None);
    }

    #[test]
    fn empty_db_produces_no_log_days_without_average_or_streak() {
        let report = build_history(
            "2026-12-18",
            HistoryRange::D7,
            &[],
            &[],
            DEFAULT_GOAL_KCAL,
        );
        assert_eq!(report.days.len(), 7);
        assert!(report.days.iter().all(|d| d.status == DayStatus::NoLog));
        assert_eq!(report.days_in_goal, 0);
        assert_eq!(report.days_over, 0);
        assert_eq!(report.average_kcal, None);
        assert_eq!(report.streak_days, 0);
        assert_eq!(day(&report, "2026-12-18").goal_kcal, 2000.0);
    }

    #[test]
    fn goal_change_mid_period_uses_each_days_goal() {
        let entries: Vec<DailyIntake> = (4..=10)
            .map(|d| intake(&format!("2026-12-{d:02}"), 1900.0))
            .collect();
        let goals = vec![goal("2026-12-01", 2000.0), goal("2026-12-07", 1800.0)];
        let report = build_history("2026-12-10", HistoryRange::D7, &entries, &goals, 1800.0);
        assert_eq!(report.days.len(), 7);
        for date in ["2026-12-04", "2026-12-05", "2026-12-06"] {
            let d = day(&report, date);
            assert_eq!(d.goal_kcal, 2000.0);
            assert_eq!(d.status, DayStatus::InGoal);
        }
        for date in [
            "2026-12-07",
            "2026-12-08",
            "2026-12-09",
            "2026-12-10",
        ] {
            let d = day(&report, date);
            assert_eq!(d.goal_kcal, 1800.0);
            assert_eq!(d.status, DayStatus::Over { excess_kcal: 100.0 });
        }
        assert_eq!(report.days_in_goal, 3);
        assert_eq!(report.days_over, 4);
        assert_eq!(report.average_kcal, Some(1900.0));
        assert_eq!(report.streak_days, 0);
    }

    #[test]
    fn dates_before_first_known_goal_use_first_goal_row() {
        let goals = vec![goal("2026-12-07", 1800.0), goal("2026-12-09", 1600.0)];
        let entries = vec![intake("2026-12-05", 1700.0), intake("2026-12-10", 1700.0)];
        let report = build_history("2026-12-10", HistoryRange::D7, &entries, &goals, 1500.0);
        // Before the first goal row, the first known goal (1800) applies, not current (1500).
        let d = day(&report, "2026-12-05");
        assert_eq!(d.goal_kcal, 1800.0);
        assert_eq!(d.status, DayStatus::InGoal);
        let d = day(&report, "2026-12-10");
        assert_eq!(d.goal_kcal, 1600.0);
        assert_eq!(d.status, DayStatus::Over { excess_kcal: 100.0 });
    }

    #[test]
    fn goal_history_handles_gaps_unordered_input_and_same_date_ties() {
        let goals = vec![
            goal("2026-12-05", 1900.0),
            goal("2026-12-01", 2000.0),
            goal("2026-12-05", 1700.0),
        ];
        let entries = vec![
            intake("2026-12-02", 1950.0),
            intake("2026-12-04", 1950.0),
            intake("2026-12-05", 1800.0),
            intake("2026-12-06", 1800.0),
        ];
        let report = build_history("2026-12-06", HistoryRange::D7, &entries, &goals, 2000.0);
        assert_eq!(day(&report, "2026-12-02").goal_kcal, 2000.0);
        assert_eq!(day(&report, "2026-12-04").goal_kcal, 2000.0);
        // Duplicate date row: last occurrence in input (1700) wins.
        assert_eq!(day(&report, "2026-12-05").goal_kcal, 1700.0);
        assert_eq!(day(&report, "2026-12-06").goal_kcal, 1700.0);
        assert_eq!(
            day(&report, "2026-12-05").status,
            DayStatus::Over { excess_kcal: 100.0 }
        );
        assert_eq!(day(&report, "2026-12-06").status, DayStatus::Over { excess_kcal: 100.0 });
        // Invalid goal rows and non-finite kcal do not crash or poison totals.
        let hostile = vec![goal("bad", 1000.0), goal("2026-12-06", f64::NAN)];
        let report = build_history(
            "2026-12-06",
            HistoryRange::D7,
            &[intake("2026-12-06", f64::INFINITY)],
            &hostile,
            f64::NAN,
        );
        assert_eq!(report.average_kcal, None);
        assert_eq!(day(&report, "2026-12-06").status, DayStatus::NoLog);
        assert_eq!(day(&report, "2026-12-06").goal_kcal, DEFAULT_GOAL_KCAL);
    }

    #[test]
    fn days_with_no_meals_are_no_log_and_outside_summary_counts() {
        let entries = vec![
            intake("2026-12-15", 2000.0),
            intake("2026-12-17", 2500.0),
        ];
        let report = build_history("2026-12-18", HistoryRange::D7, &entries, &[], 2000.0);
        main_assert_no_log(&report);
        assert_eq!(report.days_in_goal, 1);
        assert_eq!(report.days_over, 1);
        assert_eq!(report.average_kcal, Some(2250.0));
        assert_eq!(day(&report, "2026-12-15").status, DayStatus::InGoal);
        assert_eq!(
            day(&report, "2026-12-17").status,
            DayStatus::Over { excess_kcal: 500.0 }
        );
        assert_eq!(day(&report, "2026-12-16").status, DayStatus::NoLog);
    }

    fn main_assert_no_log(report: &HistoryReport) {
        for date in ["2026-12-12", "2026-12-13", "2026-12-14", "2026-12-16", "2026-12-18"] {
            let d = day(report, date);
            assert_eq!(d.status, DayStatus::NoLog);
            assert_eq!(d.kcal, None);
        }
    }

    #[test]
    fn zero_kcal_entry_counts_as_logged_and_stays_in_goal() {
        let entries = vec![intake("2026-12-18", 0.0), intake("2026-12-17", 2100.0)];
        let report = build_history("2026-12-18", HistoryRange::D7, &entries, &[], 2000.0);
        let zero = day(&report, "2026-12-18");
        assert_eq!(zero.kcal, Some(0.0));
        assert_eq!(zero.status, DayStatus::InGoal);
        assert_eq!(report.average_kcal, Some(1050.0));
        assert_eq!(report.streak_days, 1);
    }

    #[test]
    fn midnight_and_year_boundaries_roll_back_correctly() {
        let entries = vec![
            intake("2025-12-31", 1500.0),
            intake("2026-01-01", 1600.0),
            intake("2026-01-02", 3000.0),
        ];
        let report = build_history("2026-01-01", HistoryRange::D7, &entries, &[], 2000.0);
        assert_eq!(
            report.days.iter().map(|d| d.date.as_str()).collect::<Vec<_>>(),
            vec![
                "2025-12-26",
                "2025-12-27",
                "2025-12-28",
                "2025-12-29",
                "2025-12-30",
                "2025-12-31",
                "2026-01-01",
            ]
        );
        assert_eq!(day(&report, "2025-12-31").kcal, Some(1500.0));
        assert_eq!(day(&report, "2026-01-01").kcal, Some(1600.0));
        // Future-dated meal on 2026-01-02 is ignored for a report on 2026-01-01.
        assert!(report.days.iter().all(|d| d.date != "2026-01-02"));
        assert_eq!(report.average_kcal, Some(1550.0));
        assert_eq!(report.streak_days, 2);

        // Leap-day window: 7 days ending 2024-03-01 includes 2024-02-24..29.
        let leap = build_history("2024-03-01", HistoryRange::D7, &[], &[], 2000.0);
        assert_eq!(leap.days.first().unwrap().date, "2024-02-24");
        assert_eq!(leap.days.last().unwrap().date, "2024-03-01");
        assert_eq!(leap.days.len(), 7);
    }

    #[test]
    fn period_longer_than_data_fills_empty_days() {
        let entries = vec![intake("2026-12-17", 1800.0)];
        let report = build_history("2026-12-18", HistoryRange::D90, &entries, &[], 2000.0);
        assert_eq!(report.days.len(), 90);
        assert_eq!(report.days_in_goal, 1);
        assert_eq!(report.days_over, 0);
        assert_eq!(report.average_kcal, Some(1800.0));
        assert_eq!(report.streak_days, 0);
        let no_log = report
            .days
            .iter()
            .filter(|d| d.status == DayStatus::NoLog)
            .count();
        assert_eq!(no_log, 89);
    }

    #[test]
    fn single_day_all_range_and_single_log() {
        let report = build_history(
            "2026-12-18",
            HistoryRange::All,
            &[intake("2026-12-18", 1500.0)],
            &[],
            2000.0,
        );
        assert_eq!(report.days.len(), 1);
        assert_eq!(report.days[0].date, "2026-12-18");
        assert_eq!(report.days_in_goal, 1);
        assert_eq!(report.average_kcal, Some(1500.0));
        assert_eq!(report.streak_days, 1);

        let fixed = build_history(
            "2026-12-18",
            HistoryRange::D7,
            &[intake("2026-12-18", 1500.0)],
            &[],
            2000.0,
        );
        assert_eq!(fixed.days.len(), 7);
        assert_eq!(fixed.days_in_goal, 1);
        assert_eq!(fixed.average_kcal, Some(1500.0));
        assert_eq!(fixed.streak_days, 1);
    }

    #[test]
    fn future_dated_meals_are_ignored_even_in_all_range() {
        let only_future = build_history(
            "2026-12-18",
            HistoryRange::All,
            &[intake("2026-12-19", 2000.0), intake("2027-01-01", 1800.0)],
            &[],
            2000.0,
        );
        assert_eq!(only_future.days.len(), 1);
        assert_eq!(only_future.days[0].date, "2026-12-18");
        assert_eq!(only_future.days[0].status, DayStatus::NoLog);
        assert_eq!(only_future.average_kcal, None);
        assert_eq!(only_future.days_in_goal, 0);

        let mixed = build_history(
            "2026-12-18",
            HistoryRange::D7,
            &[intake("2026-12-17", 1500.0), intake("2026-12-19", 9999.0)],
            &[],
            2000.0,
        );
        assert_eq!(mixed.average_kcal, Some(1500.0));
        assert_eq!(mixed.days_over, 0);
    }

    #[test]
    fn huge_kcal_is_reported_and_excess_stays_finite() {
        let huge = 1_000_000_000_000.0;
        let report = build_history(
            "2026-12-18",
            HistoryRange::D7,
            &[intake("2026-12-18", huge)],
            &[],
            2000.0,
        );
        let d = day(&report, "2026-12-18");
        assert_eq!(d.kcal, Some(huge));
        assert_eq!(d.status, DayStatus::Over { excess_kcal: huge - 2000.0 });
        assert_eq!(report.average_kcal, Some(huge));
        assert_eq!(report.days_over, 1);
        assert_eq!(report.days_in_goal, 0);
        assert_eq!(report.streak_days, 0);
    }

    #[test]
    fn streak_is_broken_by_no_log_and_by_over_days() {
        let entries = vec![
            intake("2026-12-15", 1500.0),
            intake("2026-12-16", 1500.0),
            // 2026-12-17 is NoLog and breaks the streak.
            intake("2026-12-18", 1500.0),
        ];
        let report = build_history("2026-12-18", HistoryRange::D7, &entries, &[], 2000.0);
        assert_eq!(report.streak_days, 1);
        assert_eq!(report.days_in_goal, 3);

        let two_in_goal_at_start = vec![
            intake("2026-12-14", 1500.0),
            intake("2026-12-15", 1500.0),
            intake("2026-12-16", 1500.0),
            intake("2026-12-17", 1500.0),
            intake("2026-12-18", 1500.0),
        ];
        let report = build_history("2026-12-18", HistoryRange::D7, &two_in_goal_at_start, &[], 2000.0);
        assert_eq!(report.streak_days, 5);

        let mut broken_by_over = two_in_goal_at_start;
        broken_by_over.push(intake("2026-12-18", 2500.0));
        // Duplicate same date should sum rather than replace.
        let report = build_history("2026-12-18", HistoryRange::D7, &broken_by_over, &[], 2000.0);
        // 1500 + 2500 = 4000 on 2026-12-18 -> over, streak 0.
        assert_eq!(report.streak_days, 0);
        assert_eq!(report.days_over, 1);
        assert_eq!(report.average_kcal, Some(2000.0));
    }

    #[test]
    fn average_excludes_no_log_days() {
        let entries = vec![
            intake("2026-12-16", 1000.0),
            intake("2026-12-18", 3000.0),
        ];
        let report = build_history("2026-12-18", HistoryRange::D7, &entries, &[], 2000.0);
        assert_eq!(report.average_kcal, Some(2000.0));
        assert_eq!(report.days_in_goal, 1);
        assert_eq!(report.days_over, 1);
    }

    #[test]
    fn invalid_today_returns_empty_report() {
        for bad in ["", "2026-13-01", "2026-02-30", "not-a-date"] {
            let report = build_history(bad, HistoryRange::D14, &[], &[], 2000.0);
            assert!(report.days.is_empty());
            assert_eq!(report.average_kcal, None);
        }
    }

    #[test]
    fn measurement_range_filter_respects_period_and_today() {
        let measurements = vec![
            measurement("2026-09-01", 90.0),
            measurement("2026-11-20", 89.0),
            measurement("2026-12-17", 88.0),
            measurement("2026-12-19", 87.0),
        ];
        let last30 = filter_measurements_range(&measurements, "2026-12-18", HistoryRange::D30);
        assert_eq!(
            last30.iter().map(|m| m.date.as_str()).collect::<Vec<_>>(),
            vec!["2026-11-20", "2026-12-17"]
        );
        let last90 = filter_measurements_range(&measurements, "2026-12-18", HistoryRange::D90);
        assert_eq!(last90.len(), 2);
        let all = filter_measurements_range(&measurements, "2026-12-18", HistoryRange::All);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].date, "2026-09-01");
        assert!(filter_measurements_range(&measurements, "bad", HistoryRange::All).is_empty());
    }
}
