//! Pure backend helpers: payload validation, settings defaults, error mapping.

use base64::Engine;
use serde::{Deserialize, Serialize};

use calorias_core::adapters::gemini::DEFAULT_MODEL;
use calorias_core::domain::{FoodItem, Nutrients};
use calorias_core::plan::{
    Measurement, PersonalPlan, PlanError, Profile, ProgressSummary, calculate_plan,
    summarize_progress,
};
use calorias_core::recognition::RecognizeError;

pub const DEFAULT_GOAL_KCAL: f64 = 2000.0;
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const MAX_DATA_URL_BYTES: usize = 32 * 1024 * 1024;
const MAX_PHOTO_DATA_URL_BYTES: usize = 30 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzeError {
    pub kind: String,
    pub message: String,
}

impl AnalyzeError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            kind: kind.to_string(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveItemInput {
    pub name: String,
    pub grams: f64,
    pub original_grams: f64,
    pub nutrients: Nutrients,
}

pub fn parse_image_data_url(data_url: &str) -> Result<(Vec<u8>, String), AnalyzeError> {
    let bad = |msg: &str| AnalyzeError::new("badResponse", msg);
    let Some(rest) = data_url.strip_prefix("data:") else {
        return Err(bad("No pude leer la foto."));
    };
    let Some((header, encoded)) = rest.split_once(',') else {
        return Err(bad("No pude leer la foto."));
    };
    let Some(mime_raw) = header.strip_suffix(";base64") else {
        return Err(bad("No pude leer la foto."));
    };
    let mime = match mime_raw.trim().to_ascii_lowercase().as_str() {
        "image/jpg" | "image/jpeg" => "image/jpeg",
        "image/png" => "image/png",
        "image/webp" => "image/webp",
        "image/gif" => "image/gif",
        "image/heic" => "image/heic",
        "image/heif" => "image/heif",
        _ => return Err(bad("Formato de imagen no compatible.")),
    };
    if data_url.len() > MAX_DATA_URL_BYTES {
        return Err(bad("La foto es demasiado grande."));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| bad("No pude leer la foto."))?;
    if bytes.is_empty() {
        return Err(bad("No pude leer la foto."));
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(bad("La foto es demasiado grande."));
    }
    Ok((bytes, mime.to_string()))
}

pub fn normalize_text_description(description: &str) -> Result<String, AnalyzeError> {
    let trimmed = description.trim();
    if trimmed.is_empty() {
        Err(AnalyzeError::new("badResponse", "meal description is empty"))
    } else {
        Ok(trimmed.to_string())
    }
}

pub fn map_recognize_error(err: RecognizeError) -> AnalyzeError {
    match err {
        RecognizeError::Network(message) => AnalyzeError::new("network", message),
        RecognizeError::Api(message) => AnalyzeError::new("api", message),
        RecognizeError::BadResponse(message) => AnalyzeError::new("badResponse", message),
    }
}

fn parse_digits(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

pub fn is_valid_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let Some(year) = parse_digits(&bytes[0..4]) else {
        return false;
    };
    let Some(month) = parse_digits(&bytes[5..7]) else {
        return false;
    };
    let Some(day) = parse_digits(&bytes[8..10]) else {
        return false;
    };
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day <= days_in_month
}

pub fn parse_stored_goal(value: Option<&str>) -> f64 {
    value
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 100_000.0)
        .unwrap_or(DEFAULT_GOAL_KCAL)
}

const LEGACY_DEFAULT_MODEL: &str = "gemini-3.8-flash";

pub fn stored_model(value: Option<&str>) -> String {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        None => DEFAULT_MODEL.to_string(),
        Some(LEGACY_DEFAULT_MODEL) => DEFAULT_MODEL.to_string(),
        Some(v) => v.to_string(),
    }
}

pub fn is_configured_key(value: Option<&str>) -> bool {
    value.map(|v| !v.trim().is_empty()).unwrap_or(false)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanOverviewDto {
    pub profile: Option<Profile>,
    pub latest_measurement: Option<Measurement>,
    pub measurements: Vec<Measurement>,
    pub progress: Option<ProgressSummary>,
    pub plan: Option<PersonalPlan>,
    pub fallback_goal_kcal: f64,
}

pub fn validate_settings(goal_kcal: Option<f64>, model: &str) -> Result<String, String> {
    if let Some(goal_kcal) = goal_kcal
        && (!goal_kcal.is_finite() || goal_kcal <= 0.0 || goal_kcal > 100_000.0)
    {
        return Err("La meta diaria debe estar entre 1 y 100.000 kcal.".into());
    }
    let model = model.trim();
    if model.is_empty() {
        return Err("Escribe un modelo.".into());
    }
    Ok(model.to_string())
}

pub fn plan_error_message(err: PlanError) -> String {
    err.to_string()
}

pub fn validate_plan_payload(
    profile: &Profile,
    measurement: &Measurement,
    today: &str,
) -> Result<(), String> {
    if !is_valid_date(today) {
        return Err("Fecha inválida.".into());
    }
    calculate_plan(profile, measurement, today)
        .map(|_| ())
        .map_err(plan_error_message)
}

pub fn validate_measurement_payload(measurement: &Measurement) -> Result<(), String> {
    measurement.validate().map_err(plan_error_message)
}

pub fn effective_goal_kcal(fallback: f64, plan: Option<&PersonalPlan>) -> f64 {
    plan.map(|plan| plan.target_kcal).unwrap_or(fallback)
}

pub fn should_store_manual_goal(profile: Option<&Profile>) -> bool {
    profile.is_none()
}

pub fn build_plan_overview(
    profile: Option<Profile>,
    mut measurements: Vec<Measurement>,
    today: &str,
    fallback_goal_kcal: f64,
) -> PlanOverviewDto {
    measurements.sort_by(|a, b| a.date.cmp(&b.date));
    let latest_measurement = measurements.last().cloned();
    let progress = summarize_progress(&measurements).ok().flatten();
    let plan = match (&profile, &latest_measurement) {
        (Some(profile), Some(measurement)) if is_valid_date(today) => {
            calculate_plan(profile, measurement, today).ok()
        }
        _ => None,
    };
    PlanOverviewDto {
        profile,
        latest_measurement,
        measurements,
        progress,
        plan,
        fallback_goal_kcal,
    }
}

pub fn build_meal_items(inputs: Vec<SaveItemInput>) -> Result<Vec<FoodItem>, String> {
    inputs
        .into_iter()
        .map(|input| {
            let name = input.name.trim().to_string();
            if name.is_empty() {
                return Err("Un alimento no tiene nombre.".into());
            }
            if !input.grams.is_finite() || input.grams < 0.0 {
                return Err("Los gramos deben ser un número mayor o igual que 0.".into());
            }
            if !input.original_grams.is_finite() || input.original_grams < 0.0 {
                return Err("La porción original no es válida.".into());
            }
            let n = input.nutrients;
            let valid = [n.kcal, n.protein_g, n.carbs_g, n.fat_g]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.0);
            if !valid {
                return Err("Los nutrientes no son válidos.".into());
            }
            let original = FoodItem {
                name,
                grams: input.original_grams,
                nutrients: n,
            };
            Ok(original.with_grams(input.grams))
        })
        .collect()
}

pub fn validate_photo_data_url(photo: &str) -> bool {
    photo.starts_with("data:image/")
        && photo.len() <= MAX_PHOTO_DATA_URL_BYTES
        && photo.contains(',')
}

#[cfg(test)]
mod tests {
    use super::*;
    use calorias_core::domain::Nutrients;

    fn n(kcal: f64, p: f64, c: f64, f: f64) -> Nutrients {
        Nutrients {
            kcal,
            protein_g: p,
            carbs_g: c,
            fat_g: f,
        }
    }

    #[test]
    fn data_url_decodes_image_bytes_and_mime() {
        let (bytes, mime) =
            parse_image_data_url("data:image/jpeg;base64,YWJj").unwrap();
        assert_eq!(bytes, b"abc");
        assert_eq!(mime, "image/jpeg");
    }

    #[test]
    fn data_url_normalizes_jpg_and_rejects_bad_input() {
        let (_, mime) = parse_image_data_url("data:image/jpg;base64,YWJj").unwrap();
        assert_eq!(mime, "image/jpeg");
        for bad in [
            "",
            "YWJj",
            "data:image/jpeg;base64",
            "data:text/plain;base64,YWJj",
            "data:image/jpeg;base64,***",
        ] {
            let err = parse_image_data_url(bad).unwrap_err();
            assert_eq!(err.kind, "badResponse", "input: {bad}");
        }
    }

    #[test]
    fn text_description_is_trimmed_and_required() {
        assert_eq!(
            normalize_text_description("  Batido de frutos rojos \n").unwrap(),
            "Batido de frutos rojos"
        );
        for blank in ["", "   ", "\n\t"] {
            let err = normalize_text_description(blank).unwrap_err();
            assert_eq!(err.kind, "badResponse");
            assert_eq!(err.message, "meal description is empty");
        }
    }

    #[test]
    fn compressed_jpeg_data_url_passes_photo_validation() {
        let data = "data:image/jpeg;base64,YWJj";
        assert!(validate_photo_data_url(data));
        let (bytes, mime) = parse_image_data_url(data).unwrap();
        assert_eq!(bytes, b"abc");
        assert_eq!(mime, "image/jpeg");
    }

    #[test]
    fn recognize_errors_map_to_distinct_kinds() {
        let network = map_recognize_error(RecognizeError::Network("offline".into()));
        assert_eq!(network.kind, "network");
        assert_eq!(network.message, "offline");

        let api = map_recognize_error(RecognizeError::Api(
            "HTTP 400: API key not valid".into(),
        ));
        assert_eq!(api.kind, "api");
        assert_eq!(api.message, "HTTP 400: API key not valid");

        let bad = map_recognize_error(RecognizeError::BadResponse("nope".into()));
        assert_eq!(bad.kind, "badResponse");
        assert_eq!(bad.message, "nope");
    }

    #[test]
    fn date_shape_is_validated() {
        assert!(is_valid_date("2026-12-18"));
        assert!(is_valid_date("2024-02-29"));
        assert!(!is_valid_date(""));
        assert!(!is_valid_date("2026-1-1"));
        assert!(!is_valid_date("2026-13-01"));
        assert!(!is_valid_date("2026-00-10"));
        assert!(!is_valid_date("2026-12-32"));
        assert!(!is_valid_date("abcd-ef-gh"));
        assert!(!is_valid_date("2026/12/18"));
    }

    #[test]
    fn stored_goal_falls_back_to_default() {
        assert_eq!(parse_stored_goal(None), DEFAULT_GOAL_KCAL);
        assert_eq!(parse_stored_goal(Some("1800")), 1800.0);
        assert_eq!(parse_stored_goal(Some("2200.5")), 2200.5);
        assert_eq!(parse_stored_goal(Some("0")), DEFAULT_GOAL_KCAL);
        assert_eq!(parse_stored_goal(Some("-5")), DEFAULT_GOAL_KCAL);
        assert_eq!(parse_stored_goal(Some("abc")), DEFAULT_GOAL_KCAL);
        assert_eq!(parse_stored_goal(Some("NaN")), DEFAULT_GOAL_KCAL);
    }

    #[test]
    fn stored_model_is_trimmed_with_default_and_migrates_legacy_default() {
        assert_eq!(stored_model(None), DEFAULT_MODEL);
        assert_eq!(stored_model(Some("")), DEFAULT_MODEL);
        assert_eq!(stored_model(Some("   ")), DEFAULT_MODEL);
        assert_eq!(stored_model(Some(" gemini-3.8-flash ")), DEFAULT_MODEL);
        assert_eq!(stored_model(Some(" gemini-3.5-flash-lite ")), "gemini-3.5-flash-lite");
        assert_eq!(stored_model(Some(" custom-model ")), "custom-model");
    }

    #[test]
    fn api_key_presence_ignores_whitespace() {
        assert!(!is_configured_key(None));
        assert!(!is_configured_key(Some("")));
        assert!(!is_configured_key(Some("   ")));
        assert!(is_configured_key(Some("AIza-secret")));
    }

    #[test]
    fn settings_are_validated_at_the_boundary() {
        assert_eq!(
            validate_settings(Some(2000.0), " gemini-3.8-flash "),
            Ok("gemini-3.8-flash".into())
        );
        assert_eq!(validate_settings(None, "m"), Ok("m".into()));
        assert!(validate_settings(Some(0.0), "m").is_err());
        assert!(validate_settings(Some(-10.0), "m").is_err());
        assert!(validate_settings(Some(f64::NAN), "m").is_err());
        assert!(validate_settings(Some(f64::INFINITY), "m").is_err());
        assert!(validate_settings(Some(200_000.0), "m").is_err());
        assert!(validate_settings(Some(2000.0), "   ").is_err());
        assert!(validate_settings(None, "   ").is_err());
    }

    fn plan_profile() -> Profile {
        use calorias_core::plan::{ActivityLevel, Goal, Sex};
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

    fn plan_measurement(date: &str, weight_kg: f64) -> Measurement {
        Measurement {
            date: date.into(),
            weight_kg,
            waist_cm: Some(90.0),
            neck_cm: Some(38.0),
            hip_cm: None,
        }
    }

    #[test]
    fn overview_computes_plan_only_with_profile_and_measurement() {
        let profile = plan_profile();
        let measurement = plan_measurement("2026-01-01", 80.0);

        let empty = build_plan_overview(None, vec![], "2026-01-01", 2000.0);
        assert!(empty.plan.is_none());
        assert!(empty.progress.is_none());
        assert_eq!(empty.latest_measurement, None);
        assert_eq!(empty.fallback_goal_kcal, 2000.0);

        let profile_only = build_plan_overview(Some(profile.clone()), vec![], "2026-01-01", 2000.0);
        assert!(profile_only.plan.is_none());
        assert_eq!(profile_only.profile, Some(profile.clone()));

        let measurement_only =
            build_plan_overview(None, vec![measurement.clone()], "2026-01-01", 1800.0);
        assert!(measurement_only.plan.is_none());
        assert_eq!(measurement_only.latest_measurement, Some(measurement.clone()));

        let overview = build_plan_overview(
            Some(profile),
            vec![measurement.clone()],
            "2026-01-01",
            1800.0,
        );
        let plan = overview.plan.expect("plan should be calculated");
        assert_eq!(plan.target_kcal, 2210.0);
        assert_eq!(overview.latest_measurement, Some(measurement));
        assert_eq!(overview.progress.unwrap().measurements_count, 1);
    }

    #[test]
    fn overview_sorts_measurements_and_progress_uses_chronology() {
        let first = plan_measurement("2026-01-01", 82.0);
        let last = plan_measurement("2026-01-29", 80.0);
        let overview = build_plan_overview(
            Some(plan_profile()),
            vec![last.clone(), first.clone()],
            "2026-01-29",
            2000.0,
        );
        assert_eq!(overview.measurements, vec![first.clone(), last.clone()]);
        assert_eq!(overview.latest_measurement, Some(last));
        let progress = overview.progress.unwrap();
        assert_eq!(progress.first_measurement, first);
        assert!((progress.weight_change_kg + 2.0).abs() < 1e-9);
    }

    #[test]
    fn plan_payload_validation_returns_spanish_errors() {
        let mut profile = plan_profile();
        let measurement = plan_measurement("2026-01-01", 80.0);
        assert!(validate_plan_payload(&profile, &measurement, "2026-01-01").is_ok());

        profile.height_cm = 50.0;
        let err = validate_plan_payload(&profile, &measurement, "2026-01-01").unwrap_err();
        assert_eq!(err, "La estatura debe estar entre 100 y 250 cm");
        profile.height_cm = 180.0;

        let mut bad_measurement = measurement.clone();
        bad_measurement.weight_kg = 10.0;
        let err =
            validate_plan_payload(&profile, &bad_measurement, "2026-01-01").unwrap_err();
        assert_eq!(err, "El peso debe estar entre 30 y 350 kg");

        let mut young = profile.clone();
        young.birth_date = "2020-01-01".into();
        let err = validate_plan_payload(&young, &measurement, "2026-01-01").unwrap_err();
        assert_eq!(err, "La edad debe estar entre 13 y 100 años");

        let err = validate_plan_payload(&profile, &measurement, "2026-13-01").unwrap_err();
        assert_eq!(err, "Fecha inválida.");

        let mut bad_date = measurement.clone();
        bad_date.date = "2026-02-30".into();
        assert!(validate_measurement_payload(&bad_date)
            .unwrap_err()
            .contains("no existe en el calendario"));
    }

    #[test]
    fn effective_goal_prefers_calculated_plan_target() {
        let profile = plan_profile();
        let overview = build_plan_overview(
            Some(profile),
            vec![plan_measurement("2026-01-01", 80.0)],
            "2026-01-01",
            2000.0,
        );
        assert_eq!(
            effective_goal_kcal(2000.0, overview.plan.as_ref()),
            2210.0
        );
        assert_eq!(effective_goal_kcal(2000.0, None), 2000.0);
    }

    #[test]
    fn manual_goal_setting_is_only_kept_without_profile() {
        let profile = plan_profile();
        assert!(should_store_manual_goal(None));
        assert!(!should_store_manual_goal(Some(&profile)));
    }

    #[test]
    fn meal_items_rescale_with_core_and_reject_bad_values() {
        let items = build_meal_items(vec![SaveItemInput {
            name: " Arroz ".into(),
            grams: 150.0,
            original_grams: 100.0,
            nutrients: n(130.0, 2.7, 28.0, 0.3),
        }])
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Arroz");
        assert_eq!(items[0].grams, 150.0);
        assert!((items[0].nutrients.kcal - 195.0).abs() < 1e-9);
        assert!((items[0].nutrients.carbs_g - 42.0).abs() < 1e-9);

        let bad_cases = vec![
            SaveItemInput {
                name: "  ".into(),
                grams: 100.0,
                original_grams: 100.0,
                nutrients: n(100.0, 1.0, 1.0, 1.0),
            },
            SaveItemInput {
                name: "Arroz".into(),
                grams: -1.0,
                original_grams: 100.0,
                nutrients: n(100.0, 1.0, 1.0, 1.0),
            },
            SaveItemInput {
                name: "Arroz".into(),
                grams: 100.0,
                original_grams: 100.0,
                nutrients: n(f64::NAN, 1.0, 1.0, 1.0),
            },
            SaveItemInput {
                name: "Arroz".into(),
                grams: 100.0,
                original_grams: 100.0,
                nutrients: n(100.0, -1.0, 1.0, 1.0),
            },
            SaveItemInput {
                name: "Arroz".into(),
                grams: 100.0,
                original_grams: -5.0,
                nutrients: n(100.0, 1.0, 1.0, 1.0),
            },
        ];
        for bad in bad_cases {
            assert!(build_meal_items(vec![bad]).is_err());
        }
    }

    #[test]
    fn photo_data_url_is_checked_before_persisting() {
        assert!(validate_photo_data_url("data:image/jpeg;base64,YWJj"));
        assert!(!validate_photo_data_url(""));
        assert!(!validate_photo_data_url("data:text/plain;base64,YWJj"));
        assert!(!validate_photo_data_url("https://example.com/a.jpg"));
    }
}
