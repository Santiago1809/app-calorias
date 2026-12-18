//! Personalized calorie plan, body metrics and progress calculations.

use serde::{Deserialize, Serialize};

/// Biological sex used by Mifflin-St Jeor and the US Navy body fat formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    Male,
    Female,
}

impl Sex {
    /// Minimum daily calories allowed by the safety floor.
    pub fn safety_floor_kcal(self) -> f64 {
        match self {
            Sex::Male => 1500.0,
            Sex::Female => 1200.0,
        }
    }
}

/// Daily activity multiplier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityLevel {
    Sedentary,
    Light,
    Moderate,
    Active,
    VeryActive,
}

impl ActivityLevel {
    pub fn factor(self) -> f64 {
        match self {
            ActivityLevel::Sedentary => 1.2,
            ActivityLevel::Light => 1.375,
            ActivityLevel::Moderate => 1.55,
            ActivityLevel::Active => 1.725,
            ActivityLevel::VeryActive => 1.9,
        }
    }
}

/// Weight goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Goal {
    Lose,
    Maintain,
    Gain,
}

/// BMI category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BmiCategory {
    Underweight,
    Normal,
    Overweight,
    Obese,
}

/// Waist-to-height ratio category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaistToHeightCategory {
    Healthy,
    Elevated,
    High,
}

/// Direction of the weight trend in a progress summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressTrend {
    Losing,
    Gaining,
    Stable,
}

/// Validation errors for profile, measurements and plan calculations.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PlanError {
    #[error("La fecha debe tener el formato YYYY-MM-DD: {0}")]
    InvalidDate(String),
    #[error("La fecha no existe en el calendario: {0}")]
    InvalidCalendarDate(String),
    #[error("La edad debe estar entre 13 y 100 años")]
    AgeOutOfRange,
    #[error("La estatura debe estar entre 100 y 250 cm")]
    HeightOutOfRange,
    #[error("El peso debe estar entre 30 y 350 kg")]
    WeightOutOfRange,
    #[error("La cintura debe estar entre 40 y 250 cm")]
    WaistOutOfRange,
    #[error("El cuello debe estar entre 20 y 100 cm")]
    NeckOutOfRange,
    #[error("La cadera debe estar entre 50 y 250 cm")]
    HipOutOfRange,
    #[error("El ritmo debe ser mayor que 0 y hasta 1 kg por semana")]
    PaceOutOfRange,
    #[error("El peso objetivo debe estar entre 30 y 350 kg")]
    TargetWeightOutOfRange,
}

/// Profile needed to calculate a personalized calorie plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub sex: Sex,
    pub birth_date: String,
    pub height_cm: f64,
    pub activity_level: ActivityLevel,
    pub goal: Goal,
    #[serde(default)]
    pub pace_kg_per_week: f64,
    #[serde(default)]
    pub target_weight_kg: Option<f64>,
}

impl Profile {
    /// Validates ranges and calendar date (age is checked with a reference date in `calculate_plan`).
    pub fn validate(&self) -> Result<(), PlanError> {
        parse_date_raw(&self.birth_date)?;
        if !in_range(self.height_cm, 100.0, 250.0) {
            return Err(PlanError::HeightOutOfRange);
        }
        if !self.pace_kg_per_week.is_finite() {
            return Err(PlanError::PaceOutOfRange);
        }
        if self.goal != Goal::Maintain
            && !(self.pace_kg_per_week > 0.0 && self.pace_kg_per_week <= 1.0)
        {
            return Err(PlanError::PaceOutOfRange);
        }
        if let Some(target_weight_kg) = self.target_weight_kg
            && !in_range(target_weight_kg, 30.0, 350.0)
        {
            return Err(PlanError::TargetWeightOutOfRange);
        }
        Ok(())
    }
}

/// One body measurement keyed by local date (`YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measurement {
    pub date: String,
    pub weight_kg: f64,
    #[serde(default)]
    pub waist_cm: Option<f64>,
    #[serde(default)]
    pub neck_cm: Option<f64>,
    #[serde(default)]
    pub hip_cm: Option<f64>,
}

impl Measurement {
    pub fn validate(&self) -> Result<(), PlanError> {
        parse_date_raw(&self.date)?;
        if !in_range(self.weight_kg, 30.0, 350.0) {
            return Err(PlanError::WeightOutOfRange);
        }
        if let Some(waist_cm) = self.waist_cm
            && !in_range(waist_cm, 40.0, 250.0)
        {
            return Err(PlanError::WaistOutOfRange);
        }
        if let Some(neck_cm) = self.neck_cm
            && !in_range(neck_cm, 20.0, 100.0)
        {
            return Err(PlanError::NeckOutOfRange);
        }
        if let Some(hip_cm) = self.hip_cm
            && !in_range(hip_cm, 50.0, 250.0)
        {
            return Err(PlanError::HipOutOfRange);
        }
        Ok(())
    }
}

/// Calculated personalized plan with the breakdown needed by the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonalPlan {
    pub sex: Sex,
    pub goal: Goal,
    pub age_years: u32,
    pub weight_kg: f64,
    pub height_cm: f64,
    pub bmr_kcal: f64,
    pub activity_level: ActivityLevel,
    pub activity_factor: f64,
    pub tdee_kcal: f64,
    /// Daily adjustment requested by the pace (magnitude, 0 for maintain).
    pub requested_daily_adjustment_kcal: f64,
    /// Target before deficit/surplus cap and before the safety floor.
    pub raw_target_kcal: f64,
    /// Signed final delta from TDEE before rounding (negative = deficit, positive = surplus).
    pub applied_daily_adjustment_kcal: f64,
    /// Final daily calorie target rounded to the nearest 10 kcal.
    pub target_kcal: f64,
    /// True when the cap and/or the safety floor changed the raw target.
    pub adjusted: bool,
    pub cap_applied: bool,
    pub floor_applied: bool,
    pub safety_floor_kcal: f64,
    /// Effective pace after caps/floor (kg per week, magnitude; 0 for maintain).
    pub effective_weekly_pace_kg: Option<f64>,
    /// Weeks to reach target weight when it moves in the goal direction; 0 if already reached.
    pub weeks_to_target: Option<f64>,
    pub bmi: f64,
    pub bmi_category: BmiCategory,
    pub waist_to_height_ratio: Option<f64>,
    pub waist_to_height_category: Option<WaistToHeightCategory>,
    pub body_fat_percent: Option<f64>,
}

/// Summary of progress across measurements ordered by date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressSummary {
    pub first_measurement: Measurement,
    pub latest_measurement: Measurement,
    pub weight_change_kg: f64,
    pub waist_change_cm: Option<f64>,
    pub average_weekly_weight_change_kg: Option<f64>,
    /// Trend threshold: |average weekly change| > 0.05 kg/week; otherwise stable.
    pub trend: ProgressTrend,
    pub days_between: i64,
    pub measurements_count: usize,
}

/// Age in completed years at `today`, enforcing the 13..=100 range.
pub fn age_on(birth_date: &str, today: &str) -> Result<u32, PlanError> {
    let birth = parse_date_raw(birth_date)?;
    let today = parse_date_raw(today)?;
    let mut age = today.year - birth.year;
    if (today.month, today.day) < (birth.month, birth.day) {
        age -= 1;
    }
    if !(13..=100).contains(&age) {
        return Err(PlanError::AgeOutOfRange);
    }
    Ok(age as u32)
}

pub fn bmr_kcal(sex: Sex, weight_kg: f64, height_cm: f64, age_years: u32) -> f64 {
    let age = f64::from(age_years);
    match sex {
        Sex::Male => 10.0 * weight_kg + 6.25 * height_cm - 5.0 * age + 5.0,
        Sex::Female => 10.0 * weight_kg + 6.25 * height_cm - 5.0 * age - 161.0,
    }
}

pub fn tdee_kcal(bmr_kcal: f64, activity: ActivityLevel) -> f64 {
    bmr_kcal * activity.factor()
}

pub fn bmi(weight_kg: f64, height_cm: f64) -> Result<f64, PlanError> {
    if !in_range(weight_kg, 30.0, 350.0) {
        return Err(PlanError::WeightOutOfRange);
    }
    if !in_range(height_cm, 100.0, 250.0) {
        return Err(PlanError::HeightOutOfRange);
    }
    let height_m = height_cm / 100.0;
    Ok(weight_kg / (height_m * height_m))
}

pub fn bmi_category(bmi: f64) -> BmiCategory {
    if bmi < 18.5 {
        BmiCategory::Underweight
    } else if bmi < 25.0 {
        BmiCategory::Normal
    } else if bmi < 30.0 {
        BmiCategory::Overweight
    } else {
        BmiCategory::Obese
    }
}

pub fn waist_to_height_ratio(waist_cm: f64, height_cm: f64) -> Result<f64, PlanError> {
    if !in_range(waist_cm, 40.0, 250.0) {
        return Err(PlanError::WaistOutOfRange);
    }
    if !in_range(height_cm, 100.0, 250.0) {
        return Err(PlanError::HeightOutOfRange);
    }
    Ok(waist_cm / height_cm)
}

pub fn waist_to_height_category(ratio: f64) -> WaistToHeightCategory {
    if ratio <= 0.50 {
        WaistToHeightCategory::Healthy
    } else if ratio <= 0.60 {
        WaistToHeightCategory::Elevated
    } else {
        WaistToHeightCategory::High
    }
}

pub fn body_fat_percent(
    sex: Sex,
    height_cm: f64,
    neck_cm: f64,
    waist_cm: f64,
    hip_cm: Option<f64>,
) -> Option<f64> {
    if !height_cm.is_finite()
        || height_cm <= 0.0
        || !neck_cm.is_finite()
        || neck_cm <= 0.0
        || !waist_cm.is_finite()
        || waist_cm <= 0.0
    {
        return None;
    }
    let log_height = height_cm.log10();
    if !log_height.is_finite() {
        return None;
    }
    let denominator = match sex {
        Sex::Male => {
            let diff = waist_cm - neck_cm;
            if !diff.is_finite() || diff <= 0.0 {
                return None;
            }
            let log_diff = diff.log10();
            if !log_diff.is_finite() {
                return None;
            }
            1.0324 - 0.19077 * log_diff + 0.15456 * log_height
        }
        Sex::Female => {
            let hip_cm = hip_cm?;
            if !hip_cm.is_finite() || hip_cm <= 0.0 {
                return None;
            }
            let sum = waist_cm + hip_cm - neck_cm;
            if !sum.is_finite() || sum <= 0.0 {
                return None;
            }
            let log_sum = sum.log10();
            if !log_sum.is_finite() {
                return None;
            }
            1.29579 - 0.35004 * log_sum + 0.22100 * log_height
        }
    };
    if !denominator.is_finite() || denominator <= 0.0 {
        return None;
    }
    let value = 495.0 / denominator - 450.0;
    if value.is_finite() && value > 0.0 && value < 100.0 {
        Some(value)
    } else {
        None
    }
}

pub fn calculate_plan(
    profile: &Profile,
    measurement: &Measurement,
    today: &str,
) -> Result<PersonalPlan, PlanError> {
    profile.validate()?;
    measurement.validate()?;
    let age = age_on(&profile.birth_date, today)?;

    let bmr = bmr_kcal(
        profile.sex,
        measurement.weight_kg,
        profile.height_cm,
        age,
    );
    let activity_factor = profile.activity_level.factor();
    let tdee = tdee_kcal(bmr, profile.activity_level);
    let requested = match profile.goal {
        Goal::Maintain => 0.0,
        Goal::Lose | Goal::Gain => profile.pace_kg_per_week * 7700.0 / 7.0,
    };
    let raw_target = match profile.goal {
        Goal::Lose => tdee - requested,
        Goal::Maintain => tdee,
        Goal::Gain => tdee + requested,
    };

    let mut target = raw_target;
    let mut cap_applied = false;
    match profile.goal {
        Goal::Lose => {
            let max_deficit = 0.25 * tdee;
            if requested > max_deficit {
                target = tdee - max_deficit;
                cap_applied = true;
            }
        }
        Goal::Gain => {
            let max_surplus = 0.20 * tdee;
            if requested > max_surplus {
                target = tdee + max_surplus;
                cap_applied = true;
            }
        }
        Goal::Maintain => {}
    }

    let safety_floor_kcal = profile.sex.safety_floor_kcal();
    let floor_applied = target < safety_floor_kcal;
    if floor_applied {
        target = safety_floor_kcal;
    }
    let adjusted = cap_applied || floor_applied;
    let applied_daily_adjustment_kcal = target - tdee;
    let target_kcal = (target / 10.0).round() * 10.0;
    let effective_weekly_pace_kg = Some(match profile.goal {
        Goal::Lose => (-applied_daily_adjustment_kcal).max(0.0) * 7.0 / 7700.0,
        Goal::Gain => applied_daily_adjustment_kcal.max(0.0) * 7.0 / 7700.0,
        Goal::Maintain => 0.0,
    });
    let weeks_to_target = match profile.target_weight_kg {
        None => None,
        Some(target_weight) => match profile.goal {
            Goal::Maintain => {
                if (target_weight - measurement.weight_kg).abs() < 1e-9 {
                    Some(0.0)
                } else {
                    None
                }
            }
            Goal::Lose => {
                if target_weight >= measurement.weight_kg {
                    Some(0.0)
                } else {
                    let deficit = tdee - target;
                    if deficit > 0.0 {
                        Some(
                            (measurement.weight_kg - target_weight) * 7700.0 / (deficit * 7.0),
                        )
                    } else {
                        None
                    }
                }
            }
            Goal::Gain => {
                if target_weight <= measurement.weight_kg {
                    Some(0.0)
                } else {
                    let surplus = target - tdee;
                    if surplus > 0.0 {
                        Some(
                            (target_weight - measurement.weight_kg) * 7700.0 / (surplus * 7.0),
                        )
                    } else {
                        None
                    }
                }
            }
        },
    };

    let bmi_value = bmi(measurement.weight_kg, profile.height_cm)?;
    let bmi_category = bmi_category(bmi_value);
    let (waist_to_height_ratio, waist_to_height_category) = match measurement.waist_cm {
        Some(waist_cm) => {
            let ratio = waist_to_height_ratio(waist_cm, profile.height_cm)?;
            (Some(ratio), Some(waist_to_height_category(ratio)))
        }
        None => (None, None),
    };
    let body_fat_percent = match (measurement.waist_cm, measurement.neck_cm) {
        (Some(waist_cm), Some(neck_cm)) => body_fat_percent(
            profile.sex,
            profile.height_cm,
            neck_cm,
            waist_cm,
            measurement.hip_cm,
        ),
        _ => None,
    };

    Ok(PersonalPlan {
        sex: profile.sex,
        goal: profile.goal,
        age_years: age,
        weight_kg: measurement.weight_kg,
        height_cm: profile.height_cm,
        bmr_kcal: bmr,
        activity_level: profile.activity_level,
        activity_factor,
        tdee_kcal: tdee,
        requested_daily_adjustment_kcal: requested,
        raw_target_kcal: raw_target,
        applied_daily_adjustment_kcal,
        target_kcal,
        adjusted,
        cap_applied,
        floor_applied,
        safety_floor_kcal,
        effective_weekly_pace_kg,
        weeks_to_target,
        bmi: bmi_value,
        bmi_category,
        waist_to_height_ratio,
        waist_to_height_category,
        body_fat_percent,
    })
}

/// Summarizes measurements ordered by date. Empty input returns `Ok(None)`;
/// input is validated and sorted ascending by date. Averages use days between
/// first and latest (`None` when they are the same day, e.g. a single entry).
pub fn summarize_progress(
    measurements: &[Measurement],
) -> Result<Option<ProgressSummary>, PlanError> {
    if measurements.is_empty() {
        return Ok(None);
    }
    for measurement in measurements {
        measurement.validate()?;
    }
    let mut sorted = measurements.to_vec();
    sorted.sort_by(|a, b| a.date.cmp(&b.date));
    let first_measurement = sorted[0].clone();
    let latest_measurement = sorted[sorted.len() - 1].clone();

    let first_date = parse_date_raw(&first_measurement.date)?;
    let latest_date = parse_date_raw(&latest_measurement.date)?;
    let days_between = days_from_civil(latest_date) - days_from_civil(first_date);
    let weight_change_kg = latest_measurement.weight_kg - first_measurement.weight_kg;
    let waist_change_cm = match (first_measurement.waist_cm, latest_measurement.waist_cm) {
        (Some(first), Some(latest)) => Some(latest - first),
        _ => None,
    };
    let average_weekly_weight_change_kg = if days_between >= 1 {
        Some(weight_change_kg * 7.0 / days_between as f64)
    } else {
        None
    };
    let trend = match average_weekly_weight_change_kg {
        Some(average) if average > 0.05 => ProgressTrend::Gaining,
        Some(average) if average < -0.05 => ProgressTrend::Losing,
        _ => ProgressTrend::Stable,
    };

    Ok(Some(ProgressSummary {
        first_measurement,
        latest_measurement,
        weight_change_kg,
        waist_change_cm,
        average_weekly_weight_change_kg,
        trend,
        days_between,
        measurements_count: measurements.len(),
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Date {
    year: i32,
    month: u32,
    day: u32,
}

fn in_range(value: f64, min: f64, max: f64) -> bool {
    value.is_finite() && value >= min && value <= max
}

fn parse_date_raw(date: &str) -> Result<Date, PlanError> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(PlanError::InvalidDate(date.to_owned()));
    }
    let year = parse_digits(&bytes[0..4])
        .ok_or_else(|| PlanError::InvalidDate(date.to_owned()))?;
    let month = parse_digits(&bytes[5..7])
        .ok_or_else(|| PlanError::InvalidDate(date.to_owned()))?;
    let day = parse_digits(&bytes[8..10])
        .ok_or_else(|| PlanError::InvalidDate(date.to_owned()))?;
    if year == 0
        || !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year as i32, month)
    {
        return Err(PlanError::InvalidCalendarDate(date.to_owned()));
    }
    Ok(Date {
        year: year as i32,
        month,
        day,
    })
}

fn parse_digits(bytes: &[u8]) -> Option<u32> {
    bytes.iter().try_fold(0u32, |acc, &byte| {
        if byte.is_ascii_digit() {
            Some(acc * 10 + u32::from(byte - b'0'))
        } else {
            None
        }
    })
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(date: Date) -> i64 {
    let year = i64::from(date.year) - if date.month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (i64::from(date.month) + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + i64::from(date.day) - 1;
    let day_of_era =
        year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_profile() -> Profile {
        Profile {
            sex: Sex::Male,
            birth_date: "1996-01-01".into(),
            height_cm: 180.0,
            activity_level: ActivityLevel::Moderate,
            goal: Goal::Maintain,
            pace_kg_per_week: 0.0,
            target_weight_kg: None,
        }
    }

    fn clean_measurement(date: &str, weight_kg: f64) -> Measurement {
        Measurement {
            date: date.into(),
            weight_kg,
            waist_cm: None,
            neck_cm: None,
            hip_cm: None,
        }
    }

    #[test]
    fn bmr_uses_mifflin_st_jeor_for_both_sexes() {
        assert!((bmr_kcal(Sex::Male, 80.0, 180.0, 30) - 1780.0).abs() < 1e-9);
        assert!((bmr_kcal(Sex::Female, 60.0, 165.0, 30) - 1320.25).abs() < 1e-9);
    }

    #[test]
    fn activity_factors_and_tdee() {
        let cases = [
            (ActivityLevel::Sedentary, 1200.0),
            (ActivityLevel::Light, 1375.0),
            (ActivityLevel::Moderate, 1550.0),
            (ActivityLevel::Active, 1725.0),
            (ActivityLevel::VeryActive, 1900.0),
        ];
        for (level, expected) in cases {
            assert!((level.factor() - expected / 1000.0).abs() < 1e-12);
            assert!((tdee_kcal(1000.0, level) - expected).abs() < 1e-9);
        }
    }

    #[test]
    fn maintain_goal_ignores_pace_and_rounds_to_ten() {
        let mut profile = valid_profile();
        profile.pace_kg_per_week = 0.75;
        let plan = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 80.0),
            "2026-01-01",
        )
        .unwrap();

        assert_eq!(plan.age_years, 30);
        assert!((plan.bmr_kcal - 1780.0).abs() < 1e-9);
        assert!((plan.tdee_kcal - 2759.0).abs() < 1e-9);
        assert_eq!(plan.requested_daily_adjustment_kcal, 0.0);
        assert_eq!(plan.raw_target_kcal, 2759.0);
        assert_eq!(plan.target_kcal, 2760.0);
        assert_eq!(plan.applied_daily_adjustment_kcal, 0.0);
        assert!(!plan.adjusted);
        assert!(!plan.cap_applied);
        assert!(!plan.floor_applied);
        assert_eq!(plan.safety_floor_kcal, 1500.0);
        assert_eq!(plan.effective_weekly_pace_kg, Some(0.0));
        assert_eq!(plan.weeks_to_target, None);
        assert!((plan.bmi - 24.691358024691358).abs() < 1e-9);
        assert_eq!(plan.bmi_category, BmiCategory::Normal);
        assert_eq!(plan.waist_to_height_ratio, None);
        assert_eq!(plan.waist_to_height_category, None);
        assert_eq!(plan.body_fat_percent, None);
    }

    #[test]
    fn lose_goal_with_target_weight_reports_pace_and_weeks() {
        let mut profile = valid_profile();
        profile.goal = Goal::Lose;
        profile.pace_kg_per_week = 0.5;
        profile.target_weight_kg = Some(75.0);
        let plan = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 80.0),
            "2026-01-01",
        )
        .unwrap();

        assert!((plan.tdee_kcal - 2759.0).abs() < 1e-9);
        assert!((plan.requested_daily_adjustment_kcal - 550.0).abs() < 1e-9);
        assert!((plan.raw_target_kcal - 2209.0).abs() < 1e-9);
        assert_eq!(plan.target_kcal, 2210.0);
        assert!((plan.applied_daily_adjustment_kcal + 550.0).abs() < 1e-9);
        assert!(!plan.adjusted);
        assert!(!plan.cap_applied);
        assert!(!plan.floor_applied);
        assert!((plan.effective_weekly_pace_kg.unwrap() - 0.5).abs() < 1e-9);
        assert!((plan.weeks_to_target.unwrap() - 10.0).abs() < 1e-9);
    }

    #[test]
    fn lose_goal_caps_deficit_at_quarter_of_tdee() {
        let mut profile = valid_profile();
        profile.activity_level = ActivityLevel::Sedentary;
        profile.goal = Goal::Lose;
        profile.pace_kg_per_week = 1.0;
        profile.target_weight_kg = Some(70.0);
        let plan = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 80.0),
            "2026-01-01",
        )
        .unwrap();

        assert!((plan.tdee_kcal - 2136.0).abs() < 1e-9);
        assert!((plan.requested_daily_adjustment_kcal - 1100.0).abs() < 1e-9);
        assert!((plan.raw_target_kcal - 1036.0).abs() < 1e-9);
        assert_eq!(plan.target_kcal, 1600.0);
        assert!((plan.applied_daily_adjustment_kcal + 534.0).abs() < 1e-9);
        assert!(plan.adjusted);
        assert!(plan.cap_applied);
        assert!(!plan.floor_applied);
        assert!((plan.effective_weekly_pace_kg.unwrap() - 0.48545454545454547).abs() < 1e-9);
        assert!((plan.weeks_to_target.unwrap() - 20.59925093632959).abs() < 1e-9);
    }

    #[test]
    fn safety_floor_applies_for_female_1200_and_marks_adjusted() {
        let mut profile = valid_profile();
        profile.sex = Sex::Female;
        profile.birth_date = "1966-01-01".into();
        profile.height_cm = 150.0;
        profile.activity_level = ActivityLevel::Sedentary;
        let plan = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 45.0),
            "2026-01-01",
        )
        .unwrap();

        assert!((plan.bmr_kcal - 926.5).abs() < 1e-9);
        assert!((plan.tdee_kcal - 1111.8).abs() < 1e-9);
        assert_eq!(plan.target_kcal, 1200.0);
        assert!((plan.applied_daily_adjustment_kcal - 88.2).abs() < 1e-9);
        assert!(plan.adjusted);
        assert!(!plan.cap_applied);
        assert!(plan.floor_applied);
        assert_eq!(plan.safety_floor_kcal, 1200.0);
    }

    #[test]
    fn safety_floor_applies_for_male_1500() {
        let mut profile = valid_profile();
        profile.birth_date = "1966-01-01".into();
        profile.height_cm = 150.0;
        profile.activity_level = ActivityLevel::Sedentary;
        let plan = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 45.0),
            "2026-01-01",
        )
        .unwrap();

        assert!((plan.tdee_kcal - 1311.0).abs() < 1e-9);
        assert_eq!(plan.target_kcal, 1500.0);
        assert!(plan.adjusted);
        assert!(!plan.cap_applied);
        assert!(plan.floor_applied);
        assert_eq!(plan.safety_floor_kcal, 1500.0);
    }

    #[test]
    fn gain_goal_caps_surplus_at_twenty_percent() {
        let mut profile = valid_profile();
        profile.birth_date = "1996-01-01".into();
        profile.height_cm = 175.0;
        profile.activity_level = ActivityLevel::Moderate;
        profile.goal = Goal::Gain;
        profile.pace_kg_per_week = 1.0;
        profile.target_weight_kg = Some(75.0);
        let plan = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 70.0),
            "2026-01-01",
        )
        .unwrap();

        assert!((plan.bmr_kcal - 1648.75).abs() < 1e-9);
        assert!((plan.tdee_kcal - 2555.5625).abs() < 1e-9);
        assert!((plan.requested_daily_adjustment_kcal - 1100.0).abs() < 1e-9);
        assert!((plan.raw_target_kcal - 3655.5625).abs() < 1e-9);
        assert!((plan.applied_daily_adjustment_kcal - 511.1125).abs() < 1e-9);
        assert_eq!(plan.target_kcal, 3070.0);
        assert!(plan.adjusted);
        assert!(plan.cap_applied);
        assert!(!plan.floor_applied);
        assert!((plan.effective_weekly_pace_kg.unwrap() - 0.46464772727272724).abs() < 1e-9);
        assert!((plan.weeks_to_target.unwrap() - 10.760840323803468).abs() < 1e-9);
    }

    #[test]
    fn gain_goal_within_cap_has_no_adjustment() {
        let mut profile = valid_profile();
        profile.height_cm = 175.0;
        profile.goal = Goal::Gain;
        profile.pace_kg_per_week = 0.25;
        let plan = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 70.0),
            "2026-01-01",
        )
        .unwrap();

        assert!((plan.tdee_kcal - 2555.5625).abs() < 1e-9);
        assert!((plan.requested_daily_adjustment_kcal - 275.0).abs() < 1e-9);
        assert!((plan.raw_target_kcal - 2830.5625).abs() < 1e-9);
        assert_eq!(plan.target_kcal, 2830.0);
        assert!((plan.applied_daily_adjustment_kcal - 275.0).abs() < 1e-9);
        assert!(!plan.adjusted);
        assert!(!plan.cap_applied);
        assert!(!plan.floor_applied);
        assert!((plan.effective_weekly_pace_kg.unwrap() - 0.25).abs() < 1e-9);
        assert_eq!(plan.weeks_to_target, None);
    }

    #[test]
    fn already_at_or_past_target_gives_zero_weeks() {
        let mut profile = valid_profile();
        profile.goal = Goal::Lose;
        profile.pace_kg_per_week = 0.5;

        profile.target_weight_kg = Some(80.0);
        let at_target = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 80.0),
            "2026-01-01",
        )
        .unwrap();
        assert_eq!(at_target.weeks_to_target, Some(0.0));

        profile.target_weight_kg = Some(85.0);
        let past_target = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 80.0),
            "2026-01-01",
        )
        .unwrap();
        assert_eq!(past_target.weeks_to_target, Some(0.0));

        profile.goal = Goal::Gain;
        profile.target_weight_kg = Some(80.0);
        let gain_at_target = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 80.0),
            "2026-01-01",
        )
        .unwrap();
        assert_eq!(gain_at_target.weeks_to_target, Some(0.0));

        profile.goal = Goal::Maintain;
        profile.target_weight_kg = Some(75.0);
        let maintain_mismatch = calculate_plan(
            &profile,
            &clean_measurement("2026-01-01", 80.0),
            "2026-01-01",
        )
        .unwrap();
        assert_eq!(maintain_mismatch.weeks_to_target, None);
    }

    #[test]
    fn age_handles_leap_years_and_rejects_invalid_dates() {
        assert_eq!(age_on("2012-02-29", "2026-02-28").unwrap(), 13);
        assert_eq!(age_on("2012-02-29", "2026-03-01").unwrap(), 14);
        assert_eq!(age_on("2000-06-15", "2026-06-14").unwrap(), 25);
        assert_eq!(age_on("2000-06-15", "2026-06-15").unwrap(), 26);
        assert_eq!(age_on("2013-01-01", "2026-01-01").unwrap(), 13);
        assert_eq!(age_on("1926-01-01", "2026-01-01").unwrap(), 100);

        assert!(matches!(
            age_on("2011-02-29", "2026-03-01"),
            Err(PlanError::InvalidCalendarDate(_))
        ));
        assert!(matches!(
            age_on("2012-2-29", "2026-03-01"),
            Err(PlanError::InvalidDate(_))
        ));
        assert!(matches!(
            age_on("2020-01-01", "2026-01-01"),
            Err(PlanError::AgeOutOfRange)
        ));
        assert!(matches!(
            age_on("1920-01-01", "2026-01-01"),
            Err(PlanError::AgeOutOfRange)
        ));
    }

    #[test]
    fn bmi_and_waist_to_height_classify_boundaries() {
        assert!((bmi(80.0, 180.0).unwrap() - 24.691358024691358).abs() < 1e-9);
        assert_eq!(bmi_category(18.49), BmiCategory::Underweight);
        assert_eq!(bmi_category(18.5), BmiCategory::Normal);
        assert_eq!(bmi_category(24.999), BmiCategory::Normal);
        assert_eq!(bmi_category(25.0), BmiCategory::Overweight);
        assert_eq!(bmi_category(29.999), BmiCategory::Overweight);
        assert_eq!(bmi_category(30.0), BmiCategory::Obese);

        assert_eq!(waist_to_height_category(0.50), WaistToHeightCategory::Healthy);
        assert_eq!(waist_to_height_category(0.5001), WaistToHeightCategory::Elevated);
        assert_eq!(waist_to_height_category(0.60), WaistToHeightCategory::Elevated);
        assert_eq!(waist_to_height_category(0.6001), WaistToHeightCategory::High);
        assert!((waist_to_height_ratio(90.0, 180.0).unwrap() - 0.5).abs() < 1e-12);
        assert!(matches!(
            waist_to_height_ratio(39.0, 180.0),
            Err(PlanError::WaistOutOfRange)
        ));
    }

    #[test]
    fn body_fat_us_navy_male_female_and_invalid() {
        let male = body_fat_percent(Sex::Male, 180.0, 38.0, 90.0, None).unwrap();
        assert!((male - 19.811988411785478).abs() < 1e-9);

        let female = body_fat_percent(Sex::Female, 165.0, 32.0, 75.0, Some(100.0)).unwrap();
        assert!((female - 29.930133752743814).abs() < 1e-9);

        assert_eq!(body_fat_percent(Sex::Male, 180.0, 38.0, 38.0, None), None);
        assert_eq!(body_fat_percent(Sex::Male, 180.0, 38.0, 30.0, None), None);
        assert_eq!(body_fat_percent(Sex::Female, 165.0, 32.0, 75.0, None), None);
        assert_eq!(
            body_fat_percent(Sex::Female, 165.0, 40.0, 20.0, Some(15.0)),
            None
        );
        assert_eq!(body_fat_percent(Sex::Male, 0.0, 38.0, 90.0, None), None);
    }

    #[test]
    fn plan_includes_waist_ratio_and_body_fat_when_measurements_present() {
        let mut profile = valid_profile();
        profile.sex = Sex::Female;
        profile.height_cm = 165.0;
        let measurement = Measurement {
            date: "2026-01-01".into(),
            weight_kg: 60.0,
            waist_cm: Some(75.0),
            neck_cm: Some(32.0),
            hip_cm: Some(100.0),
        };
        let plan = calculate_plan(&profile, &measurement, "2026-01-01").unwrap();

        assert!((plan.waist_to_height_ratio.unwrap() - 0.45454545454545453).abs() < 1e-9);
        assert_eq!(plan.waist_to_height_category, Some(WaistToHeightCategory::Healthy));
        assert!((plan.bmi - 22.03856749311295).abs() < 1e-9);
        assert_eq!(plan.bmi_category, BmiCategory::Normal);
        assert!((plan.body_fat_percent.unwrap() - 29.930133752743814).abs() < 1e-9);
    }

    #[test]
    fn progress_summary_computes_trend_and_week_average() {
        let first = Measurement {
            date: "2026-01-01".into(),
            weight_kg: 80.0,
            waist_cm: Some(90.0),
            neck_cm: None,
            hip_cm: None,
        };
        let middle = Measurement {
            date: "2026-01-15".into(),
            weight_kg: 78.0,
            waist_cm: Some(86.0),
            neck_cm: None,
            hip_cm: None,
        };
        let latest = Measurement {
            date: "2026-02-12".into(),
            weight_kg: 75.0,
            waist_cm: Some(83.0),
            neck_cm: None,
            hip_cm: None,
        };
        let summary = summarize_progress(&[latest.clone(), first.clone(), middle])
            .unwrap()
            .unwrap();

        assert_eq!(summary.first_measurement, first);
        assert_eq!(summary.latest_measurement, latest);
        assert_eq!(summary.measurements_count, 3);
        assert_eq!(summary.days_between, 42);
        assert!((summary.weight_change_kg + 5.0).abs() < 1e-9);
        assert!((summary.waist_change_cm.unwrap() + 7.0).abs() < 1e-9);
        assert!((summary.average_weekly_weight_change_kg.unwrap() + 0.8333333333333334).abs() < 1e-9);
        assert_eq!(summary.trend, ProgressTrend::Losing);
    }

    #[test]
    fn progress_summary_handles_single_empty_and_other_trends() {
        let single = clean_measurement("2026-01-01", 80.0);
        assert_eq!(summarize_progress(&[]).unwrap(), None);
        let summary = summarize_progress(std::slice::from_ref(&single))
            .unwrap()
            .unwrap();
        assert_eq!(summary.weight_change_kg, 0.0);
        assert_eq!(summary.waist_change_cm, None);
        assert_eq!(summary.average_weekly_weight_change_kg, None);
        assert_eq!(summary.trend, ProgressTrend::Stable);
        assert_eq!(summary.days_between, 0);

        let one_week_later = clean_measurement("2026-01-08", 81.0);
        let gaining = summarize_progress(&[single.clone(), one_week_later])
            .unwrap()
            .unwrap();
        assert_eq!(gaining.trend, ProgressTrend::Gaining);
        assert!((gaining.average_weekly_weight_change_kg.unwrap() - 1.0).abs() < 1e-9);

        let stable = clean_measurement("2026-01-08", 80.01);
        let steady = summarize_progress(&[single, stable]).unwrap().unwrap();
        assert_eq!(steady.trend, ProgressTrend::Stable);
    }

    #[test]
    fn profile_and_measurement_validation_reject_bad_ranges_and_dates() {
        let mut profile = valid_profile();
        profile.height_cm = 99.0;
        assert_eq!(profile.validate(), Err(PlanError::HeightOutOfRange));
        profile.height_cm = 251.0;
        assert_eq!(profile.validate(), Err(PlanError::HeightOutOfRange));
        profile.height_cm = 180.0;

        profile.birth_date = "2025-02-29".into();
        assert!(matches!(
            profile.validate(),
            Err(PlanError::InvalidCalendarDate(_))
        ));
        profile.birth_date = "1995-13-01".into();
        assert!(matches!(
            profile.validate(),
            Err(PlanError::InvalidCalendarDate(_))
        ));
        profile.birth_date = "1995-5-10".into();
        assert!(matches!(profile.validate(), Err(PlanError::InvalidDate(_))));
        profile.birth_date = "1996-01-01".into();

        profile.goal = Goal::Lose;
        profile.pace_kg_per_week = 0.0;
        assert_eq!(profile.validate(), Err(PlanError::PaceOutOfRange));
        profile.pace_kg_per_week = 1.01;
        assert_eq!(profile.validate(), Err(PlanError::PaceOutOfRange));
        profile.pace_kg_per_week = -0.5;
        assert_eq!(profile.validate(), Err(PlanError::PaceOutOfRange));
        profile.pace_kg_per_week = f64::NAN;
        assert_eq!(profile.validate(), Err(PlanError::PaceOutOfRange));

        profile.pace_kg_per_week = 0.5;
        profile.target_weight_kg = Some(20.0);
        assert_eq!(profile.validate(), Err(PlanError::TargetWeightOutOfRange));
        profile.target_weight_kg = Some(400.0);
        assert_eq!(profile.validate(), Err(PlanError::TargetWeightOutOfRange));
        profile.target_weight_kg = None;

        profile.goal = Goal::Maintain;
        profile.pace_kg_per_week = 0.0;
        assert!(profile.validate().is_ok());
        profile.pace_kg_per_week = 2.0;
        assert!(profile.validate().is_ok());

        let mut measurement = clean_measurement("2026-01-01", 80.0);
        measurement.weight_kg = 29.0;
        assert_eq!(measurement.validate(), Err(PlanError::WeightOutOfRange));
        measurement.weight_kg = 351.0;
        assert_eq!(measurement.validate(), Err(PlanError::WeightOutOfRange));
        measurement.weight_kg = 80.0;

        measurement.waist_cm = Some(39.0);
        assert_eq!(measurement.validate(), Err(PlanError::WaistOutOfRange));
        measurement.waist_cm = Some(251.0);
        assert_eq!(measurement.validate(), Err(PlanError::WaistOutOfRange));
        measurement.waist_cm = Some(90.0);

        measurement.neck_cm = Some(19.5);
        assert_eq!(measurement.validate(), Err(PlanError::NeckOutOfRange));
        measurement.neck_cm = Some(101.0);
        assert_eq!(measurement.validate(), Err(PlanError::NeckOutOfRange));
        measurement.neck_cm = Some(38.0);

        measurement.hip_cm = Some(49.0);
        assert_eq!(measurement.validate(), Err(PlanError::HipOutOfRange));
        measurement.hip_cm = Some(251.0);
        assert_eq!(measurement.validate(), Err(PlanError::HipOutOfRange));
        measurement.hip_cm = Some(100.0);

        measurement.date = "2026-02-30".into();
        assert!(matches!(
            measurement.validate(),
            Err(PlanError::InvalidCalendarDate(_))
        ));
        measurement.date = "2026-02-29".into();
        assert!(matches!(
            measurement.validate(),
            Err(PlanError::InvalidCalendarDate(_))
        ));
    }

    #[test]
    fn calculate_plan_rejects_age_and_measurement_out_of_range() {
        let mut profile = valid_profile();
        profile.birth_date = "2020-01-01".into();
        assert_eq!(
            calculate_plan(
                &profile,
                &clean_measurement("2026-01-01", 80.0),
                "2026-01-01"
            ),
            Err(PlanError::AgeOutOfRange)
        );

        profile.birth_date = "1996-01-01".into();
        assert_eq!(
            calculate_plan(
                &profile,
                &clean_measurement("2026-01-01", 29.0),
                "2026-01-01"
            ),
            Err(PlanError::WeightOutOfRange)
        );

        assert!(matches!(
            calculate_plan(
                &profile,
                &clean_measurement("2026-01-01", 80.0),
                "2026-13-01"
            ),
            Err(PlanError::InvalidCalendarDate(_))
        ));
    }

    #[test]
    fn serde_uses_documented_lowercase_and_snake_case_shapes() {
        assert_eq!(serde_json::to_string(&Sex::Female).unwrap(), "\"female\"");
        assert_eq!(
            serde_json::to_string(&ActivityLevel::VeryActive).unwrap(),
            "\"very_active\""
        );
        assert_eq!(serde_json::to_string(&Goal::Lose).unwrap(), "\"lose\"");
        assert_eq!(
            serde_json::to_string(&BmiCategory::Underweight).unwrap(),
            "\"underweight\""
        );
        assert_eq!(
            serde_json::to_string(&WaistToHeightCategory::Elevated).unwrap(),
            "\"elevated\""
        );
        assert_eq!(
            serde_json::to_string(&ProgressTrend::Losing).unwrap(),
            "\"losing\""
        );

        let profile = valid_profile();
        let value = serde_json::to_value(&profile).unwrap();
        assert_eq!(value["sex"], "male");
        assert_eq!(value["birth_date"], "1996-01-01");
        assert_eq!(value["activity_level"], "moderate");
        assert_eq!(value["goal"], "maintain");

        let minimal_profile: Profile = serde_json::from_str(
            r#"{"sex":"female","birth_date":"1995-05-10","height_cm":165.0,"activity_level":"light","goal":"maintain"}"#,
        )
        .unwrap();
        assert_eq!(minimal_profile.pace_kg_per_week, 0.0);
        assert_eq!(minimal_profile.target_weight_kg, None);

        let measurement: Measurement = serde_json::from_str(
            r#"{"date":"2026-01-01","weight_kg":70.0}"#,
        )
        .unwrap();
        assert_eq!(measurement.waist_cm, None);
        assert_eq!(measurement.neck_cm, None);
        assert_eq!(measurement.hip_cm, None);

        assert!(serde_json::from_str::<Profile>(
            r#"{"sex":"female","birth_date":"1995-05-10","height_cm":165.0,"activity_level":"light","goal":"maintain","extra":1}"#
        )
        .is_err());
    }
}
