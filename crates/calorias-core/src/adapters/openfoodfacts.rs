//! Open Food Facts v2 adapter for [`ProductLookup`].
//!
//! Only the barcode leaves the device; the request has no photo, keys or personal data.

use std::time::Duration;

use serde_json::{Map, Value};

use crate::barcode::{
    Barcode, LookupError, LookupOutcome, PACKAGE_MAX_G, Product, PRODUCT_NAME_MAX_CHARS,
    ProductLookup, SERVING_MAX_G, valid_kcal, valid_macro,
};
use crate::domain::{Nutrients, PortionUnit};

const BASE_URL: &str = "https://world.openfoodfacts.org/api/v2/product";
const FIELDS: &str =
    "code,product_name,product_name_es,brands,quantity,serving_size,serving_quantity,nutriments,categories_tags,image_front_small_url,image_front_url";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024;
pub const USER_AGENT: &str =
    concat!("soma-calorias/", env!("CARGO_PKG_VERSION"), " (app personal)");

pub struct OpenFoodFactsLookup {
    client: reqwest::Client,
    base_url: String,
}

impl Default for OpenFoodFactsLookup {
    fn default() -> Self {
        Self::new()
    }
}

impl OpenFoodFactsLookup {
    pub fn new() -> Self {
        Self::with_base_url(BASE_URL)
    }

    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        let client = crate::http::client_builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to build Open Food Facts HTTP client");
        Self {
            client,
            base_url: base_url.into(),
        }
    }

    pub async fn fetch(&self, barcode: &Barcode) -> Result<LookupOutcome, LookupError> {
        let response = self
            .client
            .get(format!(
                "{}/{}.json?fields={FIELDS}",
                self.base_url.trim_end_matches('/'),
                barcode.as_str()
            ))
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(map_request_error)?;
        let status = response.status();
        if status.as_u16() == 404 {
            return Ok(LookupOutcome::NotFound);
        }
        if status.as_u16() == 429 {
            return Err(LookupError::RateLimited);
        }
        if !status.is_success() {
            return Err(LookupError::Api(status.as_u16()));
        }
        let mut body = Vec::new();
        let mut response = response;
        while let Some(chunk) = response.chunk().await.map_err(map_request_error)? {
            if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                return Err(LookupError::BadResponse(
                    "la respuesta es demasiado grande".into(),
                ));
            }
            body.extend_from_slice(&chunk);
        }
        let body = String::from_utf8(body)
            .map_err(|_| LookupError::BadResponse("la respuesta no es texto válido".into()))?;
        parse_product_response(barcode, &body)
    }
}

impl ProductLookup for OpenFoodFactsLookup {
    async fn lookup(&self, barcode: &Barcode) -> Result<LookupOutcome, LookupError> {
        self.fetch(barcode).await
    }
}

fn map_request_error(error: reqwest::Error) -> LookupError {
    if error.is_timeout() {
        LookupError::Timeout
    } else {
        LookupError::Network(error.to_string())
    }
}

pub fn product_url(barcode: &Barcode) -> String {
    format!("{BASE_URL}/{}.json?fields={FIELDS}", barcode.as_str())
}

/// Pure parser for an Open Food Facts v2 product response.
pub fn parse_product_response(
    barcode: &Barcode,
    body: &str,
) -> Result<LookupOutcome, LookupError> {
    let bad = |message: &str| LookupError::BadResponse(message.to_string());
    if body.len() > MAX_RESPONSE_BYTES {
        return Err(bad("la respuesta es demasiado grande"));
    }
    let root: Value =
        serde_json::from_str(body).map_err(|e| LookupError::BadResponse(e.to_string()))?;
    let status = root
        .get("status")
        .and_then(Value::as_i64)
        .ok_or_else(|| bad("falta el estado de la respuesta"))?;
    match status {
        0 => return Ok(LookupOutcome::NotFound),
        1 => {}
        _ => return Err(bad("estado de respuesta desconocido")),
    }
    let product = root
        .get("product")
        .and_then(Value::as_object)
        .ok_or_else(|| bad("falta el producto en la respuesta"))?;

    let name = pick_name(product).ok_or_else(|| bad("el producto no tiene nombre"))?;
    let brand = product
        .get("brands")
        .and_then(Value::as_str)
        .map(sanitize_text)
        .filter(|value| !value.is_empty());
    let nutriments = product.get("nutriments").and_then(Value::as_object);
    let per_100g = parse_nutrition(nutriments);
    let serving_g = parse_serving_quantity(product.get("serving_quantity"));
    let package_g = parse_package_g(product.get("quantity"));
    let image_url = parse_image_url(product);
    let unit = parse_unit(product);

    let product = Product {
        barcode: barcode.as_str().to_string(),
        name,
        brand,
        per_100g,
        serving_g,
        package_g,
        image_url,
        unit,
    };
    Ok(LookupOutcome::from_product(product))
}

fn parse_unit(product: &Map<String, Value>) -> PortionUnit {
    let liquid_quantity = product
        .get("quantity")
        .and_then(Value::as_str)
        .is_some_and(quantity_is_liquid);
    let liquid_category = product
        .get("categories_tags")
        .and_then(Value::as_array)
        .is_some_and(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .any(is_beverage_category)
        });
    if liquid_quantity || liquid_category {
        PortionUnit::Ml
    } else {
        PortionUnit::G
    }
}

/// Conservative: only a numeric amount explicitly followed by a liquid unit counts.
/// Accepts forms such as "500 ml", "1,5 L", "33cl", "1.5l" and "x 6 x 330 ml".
pub fn quantity_is_liquid(raw: &str) -> bool {
    let normalized = raw.trim().to_lowercase().replace(',', ".");
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    let mut previous_numeric = false;
    for token in tokens {
        let mut chars = token.chars().peekable();
        let mut digits = 0usize;
        let mut dots = 0usize;
        let mut rest = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() {
                digits += 1;
                chars.next();
            } else if c == '.' && digits > 0 && dots == 0 {
                dots += 1;
                chars.next();
            } else {
                break;
            }
        }
        rest.extend(chars);
        let pure_numeric = digits > 0 && rest.is_empty();
        let unit = rest.trim();
        if matches!(unit, "ml" | "cl" | "l" | "lt" | "litro" | "litros" | "cc" | "dl")
            && (digits > 0 || previous_numeric)
        {
            return true;
        }
        previous_numeric = pure_numeric;
    }
    false
}

fn is_beverage_category(raw: &str) -> bool {
    let normalized = raw.trim().to_lowercase();
    const WORDS: &[&str] = &[
        "beverage", "beverages", "drink", "drinks", "waters", "water", "juice", "juices",
        "nectar", "nectars", "soda", "sodas", "milk", "milks", "coffee", "coffees", "tea",
        "teas", "broth", "broths", "smoothie", "smoothies", "alcoholic", "wine", "wines",
        "beer", "beers", "spirits", "oil", "oils",
    ];
    normalized
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| WORDS.contains(&word))
}

fn parse_image_url(product: &Map<String, Value>) -> Option<String> {
    for key in ["image_front_small_url", "image_front_url"] {
        if let Some(url) = product.get(key).and_then(Value::as_str)
            && crate::product_image::is_valid_product_image_url(url)
        {
            return Some(url.to_string());
        }
    }
    None
}

fn pick_name(product: &Map<String, Value>) -> Option<String> {
    for key in ["product_name_es", "product_name"] {
        if let Some(raw) = product.get(key).and_then(Value::as_str) {
            let cleaned = sanitize_text(raw);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }
    None
}

pub fn sanitize_text(raw: &str) -> String {
    let without_controls: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed = without_controls.trim();
    trimmed
        .chars()
        .take(PRODUCT_NAME_MAX_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64().filter(|v| v.is_finite()),
        _ => None,
    }
}

fn parse_kcal(nutriments: &Map<String, Value>) -> Option<f64> {
    match nutriments.get("energy-kcal_100g") {
        None | Some(Value::Null) => {
            let kj = number(nutriments.get("energy_100g"))?;
            let kcal = kj / 4.184;
            valid_kcal(kcal).then_some(kcal)
        }
        Some(value) => {
            let kcal = number(Some(value))?;
            valid_kcal(kcal).then_some(kcal)
        }
    }
}

fn parse_macro(value: Option<&Value>) -> Option<f64> {
    match value {
        None | Some(Value::Null) => Some(0.0),
        Some(value) => {
            let grams = number(Some(value))?;
            valid_macro(grams).then_some(grams)
        }
    }
}

fn parse_nutrition(nutriments: Option<&Map<String, Value>>) -> Option<Nutrients> {
    let nutriments = nutriments?;
    let kcal = parse_kcal(nutriments)?;
    let protein_g = parse_macro(nutriments.get("proteins_100g"))?;
    let carbs_g = parse_macro(nutriments.get("carbohydrates_100g"))?;
    let fat_g = parse_macro(nutriments.get("fat_100g"))?;
    let nutrients = Nutrients {
        kcal,
        protein_g,
        carbs_g,
        fat_g,
    };
    (valid_kcal(kcal)
        && valid_macro(protein_g)
        && valid_macro(carbs_g)
        && valid_macro(fat_g))
    .then_some(nutrients)
}

fn parse_serving_quantity(value: Option<&Value>) -> Option<f64> {
    let grams = number(value)?;
    (grams > 0.0 && grams <= SERVING_MAX_G).then_some(grams)
}

fn parse_package_g(value: Option<&Value>) -> Option<f64> {
    let grams = match value? {
        Value::Number(number) => number.as_f64()?,
        Value::String(text) => parse_quantity_text(text)?,
        _ => return None,
    };
    (grams.is_finite() && grams > 0.0 && grams <= PACKAGE_MAX_G).then_some(grams)
}

fn parse_quantity_text(raw: &str) -> Option<f64> {
    let normalized = raw.trim().to_lowercase().replace(',', ".");
    let mut parts = normalized.split_whitespace();
    let amount: f64 = parts.next()?.parse().ok()?;
    let unit = parts.next().unwrap_or("g");
    let multiplier = match unit {
        "g" | "gr" | "grs" | "gramo" | "gramos" => 1.0,
        "kg" => 1000.0,
        "mg" => 0.001,
        "l" | "lt" | "litro" | "litros" => 1000.0,
        "ml" | "cc" => 1.0,
        "cl" => 10.0,
        "dl" => 100.0,
        "oz" => 28.349_5,
        "lb" => 453.592,
        _ => return None,
    };
    Some(amount * multiplier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn barcode() -> Barcode {
        Barcode::parse("3017620422003").unwrap()
    }

    fn body(product: Value) -> String {
        json!({ "status": 1, "product": product }).to_string()
    }

    fn with_nutriments(nutriments: Value) -> String {
        body(json!({
            "code": "3017620422003",
            "product_name": "Producto",
            "nutriments": nutriments
        }))
    }

    #[test]
    fn parses_product_with_spanish_name_kcal_and_macros() {
        let response = body(json!({
            "code": "3017620422003",
            "product_name": "Hazelnut spread",
            "product_name_es": "  Crema de avellanas  ",
            "brands": "  Ferrero  ",
            "quantity": "400 g",
            "serving_size": "15 g",
            "serving_quantity": 15,
            "nutriments": {
                "energy-kcal_100g": 539,
                "proteins_100g": 6.3,
                "carbohydrates_100g": 57.5,
                "fat_100g": 30.9,
                "extra": 1
            }
        }));
        let outcome = parse_product_response(&barcode(), &response).unwrap();
        let LookupOutcome::Found(product) = outcome else {
            panic!("expected Found");
        };
        assert_eq!(product.barcode, "3017620422003");
        assert_eq!(product.name, "Crema de avellanas");
        assert_eq!(product.brand.as_deref(), Some("Ferrero"));
        assert_eq!(product.serving_g, Some(15.0));
        assert_eq!(product.package_g, Some(400.0));
        let n = product.per_100g.unwrap();
        assert_eq!(n.kcal, 539.0);
        assert_eq!(n.protein_g, 6.3);
        assert_eq!(n.carbs_g, 57.5);
        assert_eq!(n.fat_g, 30.9);
    }

    #[test]
    fn missing_macros_are_zero_only_when_kcal_exists() {
        let response = with_nutriments(json!({ "energy-kcal_100g": 120 }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        let n = product.per_100g.unwrap();
        assert_eq!(n.kcal, 120.0);
        assert_eq!((n.protein_g, n.carbs_g, n.fat_g), (0.0, 0.0, 0.0));

        let response = with_nutriments(json!({ "proteins_100g": 5 }));
        let LookupOutcome::FoundWithoutNutrition(product) =
            parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected FoundWithoutNutrition");
        };
        assert!(product.per_100g.is_none());
    }

    #[test]
    fn kj_is_used_when_kcal_field_is_missing() {
        let response = with_nutriments(json!({
            "energy_100g": 418.4,
            "proteins_100g": 1,
            "carbohydrates_100g": 2,
            "fat_100g": 3
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        let n = product.per_100g.unwrap();
        assert!((n.kcal - 100.0).abs() < 1e-9);
    }

    #[test]
    fn invalid_kcal_values_treat_product_as_without_nutrition() {
        for nutriments in [
            json!({ "energy-kcal_100g": -5 }),
            json!({ "energy-kcal_100g": 9999 }),
            json!({ "energy-kcal_100g": "NaN" }),
            json!({ "energy-kcal_100g": "120" }),
            json!({ "energy-kcal_100g": null }),
            json!({ "energy_100g": 99999 }),
            json!({ "energy_100g": "mucho" }),
        ] {
            let outcome = parse_product_response(&barcode(), &with_nutriments(nutriments.clone()))
                .unwrap_or_else(|e| panic!("{nutriments}: unexpected error {e}"));
            assert!(
                matches!(outcome, LookupOutcome::FoundWithoutNutrition(_)),
                "{nutriments} should be without nutrition"
            );
        }
        // Bare NaN is not valid JSON and must be a bad response, never a panic.
        let raw = r#"{"status":1,"product":{"product_name":"x","nutriments":{"energy-kcal_100g":NaN}}}"#;
        assert!(matches!(
            parse_product_response(&barcode(), raw),
            Err(LookupError::BadResponse(_))
        ));
    }

    #[test]
    fn out_of_range_macros_invalidate_nutrition() {
        for macros in [
            json!({ "proteins_100g": 101 }),
            json!({ "carbohydrates_100g": -1 }),
            json!({ "fat_100g": "texto" }),
            json!({ "proteins_100g": 1e300 }),
        ] {
            let mut nutriments = macros.as_object().unwrap().clone();
            nutriments.insert("energy-kcal_100g".into(), json!(200));
            let outcome = parse_product_response(
                &barcode(),
                &with_nutriments(Value::Object(nutriments)),
            )
            .unwrap();
            assert!(
                matches!(outcome, LookupOutcome::FoundWithoutNutrition(_)),
                "{macros} should invalidate nutrition"
            );
        }
        // Boundary values are accepted.
        let outcome = parse_product_response(
            &barcode(),
            &with_nutriments(json!({
                "energy-kcal_100g": 950,
                "proteins_100g": 100,
                "carbohydrates_100g": 0,
                "fat_100g": 100
            })),
        )
        .unwrap();
        assert!(matches!(outcome, LookupOutcome::Found(_)));
    }

    #[test]
    fn serving_quantity_accepts_only_valid_numbers_in_range() {
        for (value, expected) in [
            (json!(30), Some(30.0)),
            (json!(2000), Some(2000.0)),
            (json!(0), None),
            (json!(-5), None),
            (json!(5000), None),
            (json!("30 g"), None),
            (json!("30"), None),
            (json!(null), None),
        ] {
            let response = body(json!({
                "product_name": "Producto",
                "serving_quantity": value,
                "nutriments": { "energy-kcal_100g": 100 }
            }));
            let LookupOutcome::Found(product) =
                parse_product_response(&barcode(), &response).unwrap()
            else {
                panic!("expected Found");
            };
            assert_eq!(product.serving_g, expected, "value {value}");
        }
    }

    #[test]
    fn names_are_sanitized_trimmed_and_limited_to_200_characters() {
        let response = body(json!({
            "product_name_es": "\u{0000}  Jugo\u{0007} de naranja\n  ",
            "nutriments": { "energy-kcal_100g": 45 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.name, "Jugo de naranja");

        let response = body(json!({
            "product_name_es": "   ",
            "product_name": &"x".repeat(500),
            "nutriments": { "energy-kcal_100g": 45 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.name.chars().count(), 200);
        assert_eq!(product.name, "x".repeat(200));
    }

    #[test]
    fn empty_name_control_only_name_and_weird_fields_are_rejected() {
        for product in [
            json!({ "nutriments": { "energy-kcal_100g": 100 } }),
            json!({ "product_name": "", "nutriments": { "energy-kcal_100g": 100 } }),
            json!({ "product_name": "   \u{0001}\u{0002}  " }),
            json!(null),
            json!("texto"),
        ] {
            let response = body(product.clone());
            assert!(
                matches!(
                    parse_product_response(&barcode(), &response),
                    Err(LookupError::BadResponse(_))
                ),
                "product {product} should be BadResponse"
            );
        }
    }

    #[test]
    fn status_zero_is_not_found_and_missing_product_is_bad_response() {
        let not_found = json!({ "status": 0, "status_verbose": "product not found" }).to_string();
        assert_eq!(
            parse_product_response(&barcode(), &not_found).unwrap(),
            LookupOutcome::NotFound
        );

        for response in [
            json!({ "status": 1 }).to_string(),
            json!({ "status": 1, "product": null }).to_string(),
            json!({ "status": 2, "product": {} }).to_string(),
            json!({ "product": { "product_name": "x" } }).to_string(),
            json!({ "status": "1", "product": { "product_name": "x" } }).to_string(),
        ] {
            assert!(
                matches!(
                    parse_product_response(&barcode(), &response),
                    Err(LookupError::BadResponse(_))
                ),
                "response {response} should be BadResponse"
            );
        }
    }

    #[test]
    fn broken_empty_and_oversized_bodies_are_bad_responses() {
        for raw in ["", "{", "null", "[]", "not json"] {
            assert!(
                matches!(
                    parse_product_response(&barcode(), raw),
                    Err(LookupError::BadResponse(_))
                ),
                "body {raw:?} should be BadResponse"
            );
        }
        let huge = format!(
            r#"{{"status":1,"product":{{"product_name":"x"}},"pad":"{}"}}"#,
            "a".repeat(MAX_RESPONSE_BYTES)
        );
        assert!(matches!(
            parse_product_response(&barcode(), &huge),
            Err(LookupError::BadResponse(_))
        ));
    }

    #[test]
    fn quantity_and_brand_are_optional_and_invalid_values_ignored() {
        let response = body(json!({
            "product_name": "Refresco",
            "brands": "  \u{0007} ",
            "quantity": "5000 kg",
            "nutriments": { "energy-kcal_100g": 42 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.brand, None);
        assert_eq!(product.package_g, None);

        let response = body(json!({
            "product_name": "Refresco",
            "quantity": "1,5 L",
            "nutriments": { "energy-kcal_100g": 42 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.package_g, Some(1500.0));
    }

    #[test]
    fn product_image_url_prefers_small_then_front_and_rejects_bad_hosts() {
        let response = body(json!({
            "product_name": "Producto",
            "image_front_url": "https://static.openfoodfacts.org/images/front.jpg",
            "image_front_small_url": "https://images.openfoodfacts.org/images/small.jpg",
            "nutriments": { "energy-kcal_100g": 100 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(
            product.image_url.as_deref(),
            Some("https://images.openfoodfacts.org/images/small.jpg")
        );

        let response = body(json!({
            "product_name": "Producto",
            "image_front_url": "https://static.openfoodfacts.org/images/front.jpg",
            "nutriments": { "energy-kcal_100g": 100 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(
            product.image_url.as_deref(),
            Some("https://static.openfoodfacts.org/images/front.jpg")
        );

        for bad in [
            "https://images.openfoodfacts.org.evil.com/a.jpg",
            "https://evil.com/images.openfoodfacts.org/a.jpg",
            "https://evil@images.openfoodfacts.org/a.jpg",
            "https://images.openfoodfacts.org:8443/a.jpg",
            "http://images.openfoodfacts.org/a.jpg",
            "https://images.openfoodfacts.org/a/../b.jpg",
            &format!("https://images.openfoodfacts.org/{}", "a".repeat(300)),
            "https://images.openfoodfacts.org/a.jpg\n",
        ] {
            let response = body(json!({
                "product_name": "Producto",
                "image_front_small_url": bad,
                "image_front_url": "https://static.openfoodfacts.org/ok.jpg",
                "nutriments": { "energy-kcal_100g": 100 }
            }));
            let LookupOutcome::Found(product) =
                parse_product_response(&barcode(), &response).unwrap()
            else {
                panic!("expected Found");
            };
            assert_eq!(
                product.image_url.as_deref(),
                Some("https://static.openfoodfacts.org/ok.jpg"),
                "{bad:?} should be rejected"
            );
        }

        let response = body(json!({
            "product_name": "Producto",
            "image_front_small_url": "https://evil.com/a.jpg",
            "image_front_url": "https://evil.com/b.jpg",
            "nutriments": { "energy-kcal_100g": 100 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.image_url, None);
    }

    #[test]
    fn url_only_carries_code_and_fields_and_user_agent_is_generic() {
        let url = product_url(&barcode());
        assert!(url.starts_with("https://world.openfoodfacts.org/api/v2/product/3017620422003.json?fields="));
        assert!(url.contains("nutriments"));
        assert!(url.contains("image_front_small_url"));
        assert!(url.contains("image_front_url"));
        assert_eq!(
            USER_AGENT,
            format!("soma-calorias/{} (app personal)", env!("CARGO_PKG_VERSION"))
        );
        assert!(!USER_AGENT.contains("santiago") && !USER_AGENT.contains('@'));
    }

    #[test]
    fn error_display_messages_are_clear_spanish() {
        assert!(LookupError::Timeout.to_string().contains("tardó demasiado"));
        assert!(LookupError::RateLimited.to_string().contains("demasiadas consultas"));
        assert!(LookupError::Network("x".into()).to_string().contains("conectar"));
        assert!(LookupError::BadResponse("x".into()).to_string().contains("entender"));
        assert!(LookupError::Api(500).to_string().contains("HTTP 500"));
    }

    #[tokio::test]
    #[ignore = "consulta real a Open Food Facts; ejecutar manualmente"]
    async fn real_lookup_known_product() {
        let lookup = OpenFoodFactsLookup::new();
        let outcome = lookup.lookup(&barcode()).await.unwrap();
        match outcome {
            LookupOutcome::Found(product) => {
                assert!(product.per_100g.unwrap().kcal > 0.0);
                assert!(!product.name.is_empty());
            }
            other => panic!("expected Found, got {other:?}"),
        }
    }

    #[test]
    fn liquid_quantity_strings_are_detected_conservatively() {
        for liquid in ["500 ml", "1,5 L", "33cl", "1.5l", "x 6 x 330 ml", " 500\u{00a0}ml ", "1L"] {
            assert!(quantity_is_liquid(liquid), "{liquid:?} should be liquid");
        }
        for solid in ["", "ml", "ML", "100 g", "500\u{00a0}g", "1 kg", "2 x 250 g", "1e9 ml", "aceite"] {
            assert!(!quantity_is_liquid(solid), "{solid:?} should not be liquid");
        }
        // Huge amounts stay finite and must not panic.
        assert!(quantity_is_liquid("999999999999999999999999 ml"));
    }

    #[test]
    fn liquid_quantity_or_beverage_category_sets_ml_unit() {
        let response = body(json!({
            "code": "3017620422003",
            "product_name": "Agua mineral",
            "quantity": "1,5 L",
            "serving_quantity": 500,
            "nutriments": { "energy-kcal_100g": 0 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.unit, PortionUnit::Ml);
        assert_eq!(product.serving_g, Some(500.0));
        assert_eq!(product.package_g, Some(1500.0));

        let response = body(json!({
            "code": "3017620422003",
            "product_name": "Jugo de naranja",
            "quantity": "1 L",
            "serving_quantity": 250,
            "categories_tags": ["en:beverages", "en:juices-and-nectars"],
            "nutriments": { "energy-kcal_100g": 45 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.unit, PortionUnit::Ml);
        assert_eq!(product.serving_g, Some(250.0));

        let response = body(json!({
            "code": "3017620422003",
            "product_name": "Aceite de oliva",
            "categories_tags": ["en:olive-oils"],
            "nutriments": { "energy-kcal_100g": 884 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.unit, PortionUnit::Ml);

        let response = body(json!({
            "code": "3017620422003",
            "product_name": "Galletas",
            "quantity": "100 g",
            "serving_quantity": 30,
            "categories_tags": ["en:snacks", "en:sweet-snacks"],
            "nutriments": { "energy-kcal_100g": 450 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.unit, PortionUnit::G);

        let response = body(json!({
            "code": "3017620422003",
            "product_name": "Producto raro",
            "quantity": "ML",
            "categories_tags": "en:beverages",
            "nutriments": { "energy-kcal_100g": 100 }
        }));
        let LookupOutcome::Found(product) = parse_product_response(&barcode(), &response).unwrap()
        else {
            panic!("expected Found");
        };
        assert_eq!(product.unit, PortionUnit::G);
    }

    fn serve_once(status: &'static str, content_type: &'static str, body: &'static str) -> String {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn http_404_is_not_found_for_any_body() {
        let body = r#"{"code":"7709027046062","status":0,"status_verbose":"product not found"}"#;
        for (content_type, body) in [
            ("application/json", body),
            ("text/html", "<html><body>404 Not Found</body></html>"),
            ("text/plain", ""),
        ] {
            let lookup = OpenFoodFactsLookup::with_base_url(serve_once("404 Not Found", content_type, body));
            let outcome = lookup.lookup(&barcode()).await.unwrap();
            assert_eq!(outcome, LookupOutcome::NotFound, "body {body:?}");
        }
    }

    #[tokio::test]
    async fn other_http_errors_keep_their_existing_errors() {
        let lookup = OpenFoodFactsLookup::with_base_url(serve_once(
            "429 Too Many Requests",
            "text/plain",
            "slow down",
        ));
        assert!(matches!(lookup.lookup(&barcode()).await, Err(LookupError::RateLimited)));

        for (status_line, code) in [("500 Internal Server Error", 500), ("403 Forbidden", 403)] {
            let lookup = OpenFoodFactsLookup::with_base_url(serve_once(
                status_line,
                "text/plain",
                "nope",
            ));
            assert!(
                matches!(lookup.lookup(&barcode()).await, Err(LookupError::Api(status)) if status == code),
                "status {code}"
            );
        }
    }

}
