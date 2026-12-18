//! Gemini API adapter for [`FoodRecognizer`].

use std::time::Duration;

use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::domain::{FoodItem, Nutrients};
use crate::recognition::{FoodRecognizer, RecognizeError};

pub const DEFAULT_MODEL: &str = "gemini-3.5-flash-lite";
const ENDPOINT: &str = "https://generativelanguage.googleapis.com/v1beta/models";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);

const PROMPT: &str = "You are a nutritionist. Identify every distinct food and drink visible in \
this photo. For each one estimate the portion actually served in grams and its nutrition for \
that portion: kcal, protein, carbohydrates and fat in grams. Split mixed plates into their \
components (e.g. rice, chicken, salad). Use common Latin American serving sizes when unsure. \
Write food names in Spanish. If there is no food, return an empty list.";

const TEXT_PROMPT: &str = "You are a nutritionist. Estimate every distinct food and drink in the \
user's free-text meal description. Honor explicit quantities and units (for example, if the user \
says a glass of 250 milliliters, estimate grams reasonably and keep that assumption in mind); \
return the portion in grams and its nutrition for that portion: kcal, protein, carbohydrates and \
fat in grams. Split mixed meals into their components (e.g. rice, chicken, salad). Use common \
Latin American serving sizes when unspecified. Write food names in Spanish. If the description \
contains no food, return an empty list.";

pub struct GeminiRecognizer {
    client: reqwest::Client,
    api_key: String,
    model: String,
}

impl GeminiRecognizer {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        let client = crate::http::client_builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to build Gemini HTTP client");
        Self { client, api_key: api_key.into(), model: model.into() }
    }

    async fn send(&self, request: &Value) -> Result<Vec<FoodItem>, RecognizeError> {
        let url = format!("{ENDPOINT}/{}:generateContent", self.model);
        let response = self
            .client
            .post(url)
            .header("x-goog-api-key", &self.api_key)
            .json(request)
            .send()
            .await
            .map_err(network_error)?;
        let status = response.status();
        let body = response.text().await.map_err(network_error)?;
        if !status.is_success() {
            return Err(RecognizeError::Api(api_error_message(status.as_u16(), &body)));
        }
        parse_response(&body)
    }
}

fn network_error(e: reqwest::Error) -> RecognizeError {
    if e.is_timeout() {
        RecognizeError::Network(format!(
            "request timed out after {} seconds",
            REQUEST_TIMEOUT.as_secs()
        ))
    } else if e.is_connect() {
        RecognizeError::Network(format!("could not connect to Gemini: {e}"))
    } else {
        RecognizeError::Network(e.to_string())
    }
}

impl FoodRecognizer for GeminiRecognizer {
    async fn recognize(&self, image: &[u8], mime_type: &str) -> Result<Vec<FoodItem>, RecognizeError> {
        self.send(&build_request(image, mime_type)).await
    }

    async fn estimate_text(&self, description: &str) -> Result<Vec<FoodItem>, RecognizeError> {
        if description.trim().is_empty() {
            return Err(RecognizeError::BadResponse("meal description is empty".into()));
        }
        self.send(&build_text_request(description)).await
    }
}

fn generation_config() -> Value {
    let number = json!({ "type": "NUMBER" });
    json!({
        "responseMimeType": "application/json",
        "responseSchema": {
            "type": "OBJECT",
            "properties": {
                "items": {
                    "type": "ARRAY",
                    "items": {
                        "type": "OBJECT",
                        "properties": {
                            "name": { "type": "STRING" },
                            "grams": number, "kcal": number,
                            "protein_g": number, "carbs_g": number, "fat_g": number
                        },
                        "required": ["name", "grams", "kcal", "protein_g", "carbs_g", "fat_g"]
                    }
                }
            },
            "required": ["items"]
        }
    })
}

pub fn build_request(image: &[u8], mime_type: &str) -> Value {
    let data = base64::engine::general_purpose::STANDARD.encode(image);
    json!({
        "contents": [{
            "parts": [
                { "inline_data": { "mime_type": mime_type, "data": data } },
                { "text": PROMPT }
            ]
        }],
        "generationConfig": generation_config()
    })
}

pub fn build_text_request(description: &str) -> Value {
    json!({
        "contents": [{
            "parts": [
                { "text": format!("{TEXT_PROMPT}\n\nMeal description: {description}") }
            ]
        }],
        "generationConfig": generation_config()
    })
}

#[derive(Deserialize)]
struct Estimate {
    items: Vec<EstimatedItem>,
}

#[derive(Deserialize)]
struct EstimatedItem {
    name: String,
    grams: f64,
    kcal: f64,
    protein_g: f64,
    carbs_g: f64,
    fat_g: f64,
}

pub fn parse_response(body: &str) -> Result<Vec<FoodItem>, RecognizeError> {
    let bad = |m: String| RecognizeError::BadResponse(m);
    let v: Value = serde_json::from_str(body).map_err(|e| bad(e.to_string()))?;
    if let Some(reason) = v.pointer("/promptFeedback/blockReason").and_then(Value::as_str) {
        return Err(RecognizeError::Api(format!("request blocked: {reason}")));
    }
    let text = v
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("no candidate text in response".into()))?;
    let estimate: Estimate = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
    Ok(estimate
        .items
        .into_iter()
        .map(|i| FoodItem {
            name: i.name,
            grams: i.grams.max(0.0),
            nutrients: Nutrients {
                kcal: i.kcal.max(0.0),
                protein_g: i.protein_g.max(0.0),
                carbs_g: i.carbs_g.max(0.0),
                fat_g: i.fat_g.max(0.0),
            },
        })
        .collect())
}

fn api_error_message(status: u16, body: &str) -> String {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.pointer("/error/message").and_then(Value::as_str).map(str::to_owned));
    match message {
        Some(m) => format!("HTTP {status}: {m}"),
        None => format!("HTTP {status}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_embeds_image_as_base64_and_asks_for_json() {
        let req = build_request(b"abc", "image/jpeg");
        assert_eq!(req.pointer("/contents/0/parts/0/inline_data/data").unwrap(), "YWJj");
        assert_eq!(req.pointer("/contents/0/parts/0/inline_data/mime_type").unwrap(), "image/jpeg");
        assert_eq!(req.pointer("/generationConfig/responseMimeType").unwrap(), "application/json");
    }

    #[test]
    fn parses_items_from_candidate_text() {
        let inner = r#"{"items":[{"name":"Arroz","grams":150,"kcal":195,"protein_g":4,"carbs_g":42,"fat_g":0.4}]}"#;
        let body = json!({ "candidates": [{ "content": { "parts": [{ "text": inner }] } }] }).to_string();
        let items = parse_response(&body).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Arroz");
        assert_eq!(items[0].grams, 150.0);
        assert_eq!(items[0].nutrients.kcal, 195.0);
    }

    #[test]
    fn negative_estimates_are_clamped() {
        let inner = r#"{"items":[{"name":"x","grams":-1,"kcal":-5,"protein_g":0,"carbs_g":0,"fat_g":0}]}"#;
        let body = json!({ "candidates": [{ "content": { "parts": [{ "text": inner }] } }] }).to_string();
        let item = &parse_response(&body).unwrap()[0];
        assert_eq!((item.grams, item.nutrients.kcal), (0.0, 0.0));
    }

    #[test]
    fn blocked_prompt_is_an_api_error() {
        let body = json!({ "promptFeedback": { "blockReason": "SAFETY" } }).to_string();
        assert!(matches!(parse_response(&body), Err(RecognizeError::Api(m)) if m.contains("SAFETY")));
    }

    #[test]
    fn missing_candidates_is_a_bad_response() {
        assert!(matches!(parse_response("{}"), Err(RecognizeError::BadResponse(_))));
    }

    #[test]
    fn api_error_message_surfaces_google_message() {
        let body = r#"{"error":{"code":400,"message":"API key not valid"}}"#;
        assert_eq!(api_error_message(400, body), "HTTP 400: API key not valid");
        assert_eq!(api_error_message(500, "oops"), "HTTP 500");
    }

    #[test]
    fn text_request_contains_description_without_image_and_asks_for_json() {
        let description = "batido de frutos rojos con yogur griego, vaso de 250 mililitros";
        let req = build_text_request(description);
        let parts = req.pointer("/contents/0/parts").unwrap().as_array().unwrap();
        let text = parts.iter().find_map(|p| p.get("text")).unwrap().as_str().unwrap();
        assert!(text.contains(description));
        assert!(text.contains("Spanish"));
        assert!(parts.iter().all(|p| p.get("inline_data").is_none()));
        assert_eq!(req.pointer("/generationConfig/responseMimeType").unwrap(), "application/json");
        let required = req
            .pointer("/generationConfig/responseSchema/properties/items/items/required")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(required.iter().any(|v| v == "name"));
    }

    #[test]
    fn photo_and_text_requests_share_the_response_schema() {
        let photo = build_request(b"abc", "image/jpeg");
        let text = build_text_request("una manzana");
        assert_eq!(
            photo.pointer("/generationConfig"),
            text.pointer("/generationConfig")
        );
    }

    #[tokio::test]
    async fn empty_description_is_a_bad_response_without_network() {
        let recognizer = GeminiRecognizer::new("test-key", DEFAULT_MODEL);
        let err = recognizer.estimate_text("   \n\t").await.unwrap_err();
        assert!(matches!(err, RecognizeError::BadResponse(m) if m.contains("description")));
    }
}
