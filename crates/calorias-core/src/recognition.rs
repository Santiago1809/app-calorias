use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::{FoodItem, Nutrients, PortionUnit};
use crate::routine::{Routine, RoutineRequest};

#[derive(Debug, thiserror::Error)]
pub enum RecognizeError {
    #[error("network error: {0}")]
    Network(String),
    #[error("the AI service rejected the request: {0}")]
    Api(String),
    #[error("could not understand the AI response: {0}")]
    BadResponse(String),
    #[error("{message}")]
    FreeAi { code: String, message: String },
}

/// Port: anything that can turn a food photo or a free-text meal description into estimated food items.
pub trait FoodRecognizer {
    fn recognize(
        &self,
        image: &[u8],
        mime_type: &str,
    ) -> impl Future<Output = Result<Vec<FoodItem>, RecognizeError>>;

    fn estimate_text(
        &self,
        description: &str,
    ) -> impl Future<Output = Result<Vec<FoodItem>, RecognizeError>>;
}

/// AI provider choices exposed in settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    Gemini,
    OpenAi,
    Anthropic,
    Soma,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub vision: bool,
    pub structured_output: bool,
    pub web_research: bool,
}

impl AiProvider {
    /// Providers with a user-owned API key. `Soma` (free AI) is added to
    /// settings only when the cloud build config is present.
    pub const ALL: [AiProvider; 3] = [AiProvider::Gemini, AiProvider::OpenAi, AiProvider::Anthropic];

    pub fn id(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Soma => "soma",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Anthropic",
            Self::Soma => "IA gratis de sôma",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "gemini" => Some(Self::Gemini),
            "openai" | "open_ai" => Some(Self::OpenAi),
            "anthropic" => Some(Self::Anthropic),
            "soma" => Some(Self::Soma),
            _ => None,
        }
    }

    pub fn capabilities(self) -> ProviderCapabilities {
        match self {
            Self::Gemini => ProviderCapabilities {
                vision: true,
                structured_output: true,
                web_research: true,
            },
            Self::OpenAi => ProviderCapabilities {
                vision: true,
                structured_output: true,
                web_research: false,
            },
            Self::Anthropic => ProviderCapabilities {
                vision: true,
                structured_output: true,
                web_research: false,
            },
            Self::Soma => ProviderCapabilities {
                vision: true,
                structured_output: true,
                web_research: false,
            },
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::Gemini => "gemini-3.5-flash-lite",
            Self::OpenAi => "gpt-6-luna",
            Self::Anthropic => "claude-sonnet-5-5",
            Self::Soma => "soma",
        }
    }

    pub fn bundled_models(self) -> Vec<AiModelOption> {
        let rows: &[(&str, &str)] = match self {
            Self::Gemini => &[
                ("gemini-3.5-flash-lite", "Gemini 3.5 Flash Lite"),
                ("gemini-3.5-flash", "Gemini 3.5 Flash"),
                ("gemini-3.1-pro", "Gemini 3.1 Pro"),
            ],
            Self::OpenAi => &[
                ("gpt-6-luna", "GPT-6 Luna"),
                ("gpt-6.1-terra", "GPT-6.1 Terra"),
                ("gpt-6.2-sol", "GPT-6.2 Sol"),
            ],
            Self::Anthropic => &[
                ("claude-opus-5-5", "Claude Opus 5.5"),
                ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
                ("claude-haiku-5-5", "Claude Haiku 5.5"),
            ],
            Self::Soma => &[],
        };
        rows.iter()
            .map(|&(id, label)| AiModelOption {
                id: id.to_string(),
                label: label.to_string(),
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiModelOption {
    pub id: String,
    pub label: String,
}

/// Whether a model returned by a provider's list endpoint can accept text and images.
pub fn is_compatible_model(provider: AiProvider, raw_id: &str) -> bool {
    let mut id = raw_id.trim();
    if let Some(stripped) = id.strip_prefix("models/") {
        id = stripped;
    }
    if id.is_empty()
        || id.len() > 128
        || id.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return false;
    }
    let lower = id.to_ascii_lowercase();
    match provider {
        AiProvider::Gemini => {
            const BLOCKED: &[&str] = &[
                "embedding",
                "embed",
                "imagen",
                "image",
                "veo",
                "tts",
                "audio",
                "live",
                "aqa",
                "computer-use",
                "learnlm",
            ];
            lower.starts_with("gemini-")
                && !BLOCKED.iter().any(|blocked| lower.contains(blocked))
        }
        AiProvider::OpenAi => {
            const BLOCKED: &[&str] = &[
                "embedding",
                "tts",
                "whisper",
                "dall-e",
                "gpt-image",
                "moderation",
                "audio",
                "realtime",
                "transcribe",
                "search",
                "codex",
                "sora",
                "instruct",
            ];
            const FAMILIES: &[&str] = &[
                "gpt-6",
                "gpt-5",
                "gpt-4.5",
                "gpt-4.1",
                "gpt-4o",
                "chatgpt-4o",
                "o1",
                "o3",
                "o4",
            ];
            FAMILIES.iter().any(|family| lower.starts_with(family))
                && !BLOCKED.iter().any(|blocked| lower.contains(blocked))
        }
        AiProvider::Anthropic => {
            lower.starts_with("claude-")
                && !lower.starts_with("claude-2")
                && !lower.starts_with("claude-instant")
                && !lower.contains("embedding")
        }
        AiProvider::Soma => false,
    }
}

/// Parses a provider's list-models response, dropping junk and non vision/text models.
pub fn parse_models_response(
    provider: AiProvider,
    body: &str,
) -> Result<Vec<AiModelOption>, RecognizeError> {
    if provider == AiProvider::Soma {
        return Err(RecognizeError::BadResponse(
            "La IA gratis de sôma no tiene lista de modelos.".into(),
        ));
    }
    let value: Value = serde_json::from_str(body)
        .map_err(|e| RecognizeError::BadResponse(e.to_string()))?;
    let items = match provider {
        AiProvider::Gemini => value
            .get("models")
            .and_then(Value::as_array)
            .ok_or_else(|| RecognizeError::BadResponse("models list missing".into()))?,
        AiProvider::OpenAi | AiProvider::Anthropic | AiProvider::Soma => value
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| RecognizeError::BadResponse("models list missing".into()))?,
    };
    let mut out: Vec<AiModelOption> = Vec::new();
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let (raw_id, raw_label) = match provider {
            AiProvider::Gemini => {
                if let Some(methods) = object.get("supportedGenerationMethods") {
                    let Some(methods) = methods.as_array() else {
                        continue;
                    };
                    let has_generate = methods
                        .iter()
                        .any(|m| m.as_str() == Some("generateContent"));
                    if !has_generate {
                        continue;
                    }
                }
                (
                    object.get("name").and_then(Value::as_str),
                    object.get("displayName").and_then(Value::as_str),
                )
            }
            AiProvider::OpenAi => (object.get("id").and_then(Value::as_str), None),
            AiProvider::Anthropic => (
                object.get("id").and_then(Value::as_str),
                object.get("display_name").and_then(Value::as_str),
            ),
            AiProvider::Soma => (None, None),
        };
        let Some(raw_id) = raw_id else {
            continue;
        };
        let id = raw_id.trim().strip_prefix("models/").unwrap_or(raw_id.trim());
        if !is_compatible_model(provider, id) {
            continue;
        }
        if out.iter().any(|existing| existing.id == id) {
            continue;
        }
        let label = raw_label
            .map(str::trim)
            .filter(|label| {
                !label.is_empty()
                    && label.chars().count() <= 120
                    && !label.chars().any(char::is_control)
            })
            .map(str::to_string)
            .unwrap_or_else(|| id.to_string());
        out.push(AiModelOption {
            id: id.to_string(),
            label,
        });
    }
    Ok(out)
}

/// Shared HTTP error copy: 429/5xx are overload, 400/401/403 are bad-key errors.
pub fn provider_api_error_message(provider: AiProvider, status: u16, body: &str) -> String {
    if matches!(status, 429 | 500 | 502 | 503 | 504) {
        let copy = match provider {
            AiProvider::Gemini => "Gemini está saturado en este momento. Reintenta en unos minutos.",
            AiProvider::OpenAi => {
                "OpenAI está saturado en este momento. Reintenta en unos minutos."
            }
            AiProvider::Anthropic => {
                "Anthropic está saturado en este momento. Reintenta en unos minutos."
            }
            AiProvider::Soma => "La IA no respondió. Intenta de nuevo.",
        };
        return format!("HTTP {status}: {copy}");
    }
    if provider == AiProvider::Soma {
        return "La IA no respondió. Intenta de nuevo.".to_string();
    }
    if provider != AiProvider::Gemini && matches!(status, 400 | 401 | 403) {
        return format!(
            "HTTP {status}: {} rechazó la clave. Revísala en Ajustes.",
            provider.display_name()
        );
    }
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
    match message {
        Some(message) => format!("HTTP {status}: {message}"),
        None => format!("HTTP {status}"),
    }
}

/// Converts the Gemini-style schema (uppercase types, nullable flag) into standard JSON Schema.
pub fn gemini_schema_to_json_schema(schema: &Value) -> Value {
    match schema {
        Value::Object(map) => {
            let nullable = map
                .get("nullable")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut out = serde_json::Map::new();
            for (key, value) in map {
                match key.as_str() {
                    "nullable" => {}
                    "type" => {
                        if let Some(kind) = value.as_str() {
                            let lower = kind.to_ascii_lowercase();
                            if nullable {
                                out.insert("type".into(), json!([lower, "null"]));
                            } else {
                                out.insert("type".into(), json!(lower));
                            }
                        } else {
                            out.insert(key.clone(), gemini_schema_to_json_schema(value));
                        }
                    }
                    "properties" => {
                        if let Some(props) = value.as_object() {
                            let converted = props
                                .iter()
                                .map(|(name, prop)| {
                                    (name.clone(), gemini_schema_to_json_schema(prop))
                                })
                                .collect();
                            out.insert(key.clone(), Value::Object(converted));
                        } else {
                            out.insert(key.clone(), value.clone());
                        }
                    }
                    _ => {
                        out.insert(key.clone(), gemini_schema_to_json_schema(value));
                    }
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => {
            Value::Array(items.iter().map(gemini_schema_to_json_schema).collect())
        }
        other => other.clone(),
    }
}

/// Nutrition label values per 100 g and optional name/serving read from a photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelReading {
    pub name: Option<String>,
    pub per_100g: Option<Nutrients>,
    pub serving_g: Option<f64>,
    #[serde(default)]
    pub unit: PortionUnit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CouncilDecision {
    Known,
    Research,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CouncilVote {
    pub decision: CouncilDecision,
    pub confidence: f64,
}

/// Provider-agnostic AI port used by the app for every model call.
pub trait AiPort {
    fn provider(&self) -> AiProvider;

    fn recognize_photo(
        &self,
        image: &[u8],
        mime_type: &str,
    ) -> impl Future<Output = Result<Vec<FoodItem>, RecognizeError>>;

    fn estimate_meal_text(
        &self,
        description: &str,
    ) -> impl Future<Output = Result<Vec<FoodItem>, RecognizeError>>;

    fn read_label_photo(
        &self,
        image: &[u8],
        mime_type: &str,
    ) -> impl Future<Output = Result<LabelReading, RecognizeError>>;

    fn recognize_machines(
        &self,
        images: &[(&[u8], &str)],
    ) -> impl Future<Output = Result<Vec<String>, RecognizeError>>;

    fn generate_routine_plan(
        &self,
        request: &RoutineRequest,
    ) -> impl Future<Output = Result<Routine, RecognizeError>>;

    fn council_vote(
        &self,
        item_name: &str,
        persona: &str,
    ) -> impl Future<Output = Result<CouncilVote, RecognizeError>>;

    fn resolve_reference_names(
        &self,
        names: &[String],
    ) -> impl Future<Output = Result<Vec<(String, Option<String>)>, RecognizeError>>;

    fn list_models(
        &self,
        api_key: &str,
    ) -> impl Future<Output = Result<Vec<AiModelOption>, RecognizeError>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_declare_capabilities_defaults_and_ids() {
        let gemini = AiProvider::Gemini;
        let openai = AiProvider::OpenAi;
        let anthropic = AiProvider::Anthropic;
        assert!(gemini.capabilities().vision && gemini.capabilities().structured_output);
        assert!(gemini.capabilities().web_research);
        for provider in [openai, anthropic] {
            assert!(provider.capabilities().vision);
            assert!(provider.capabilities().structured_output);
            assert!(!provider.capabilities().web_research);
        }
        assert_eq!(AiProvider::parse(" Gemini "), Some(AiProvider::Gemini));
        assert_eq!(AiProvider::parse("OPENAI"), Some(AiProvider::OpenAi));
        assert_eq!(AiProvider::parse("anthropic"), Some(AiProvider::Anthropic));
        assert_eq!(AiProvider::parse("otro"), None);
        for provider in AiProvider::ALL {
            let models = provider.bundled_models();
            assert!(models.iter().any(|model| model.id == provider.default_model()));
        }
    }

    #[test]
    fn model_list_parsing_filters_junk_and_incompatible_models() {
        let gemini = parse_models_response(
            AiProvider::Gemini,
            &json!({
                "models": [
                    { "name": "models/gemini-3.5-flash", "displayName": "Gemini 3.5 Flash", "supportedGenerationMethods": ["generateContent"] },
                    { "name": "models/gemini-3.5-flash", "displayName": "Duplicado", "supportedGenerationMethods": ["generateContent"] },
                    { "name": "models/text-embedding-005", "displayName": "Embedding", "supportedGenerationMethods": ["embedContent"] },
                    { "name": "models/gemini-embedding-001", "displayName": "Embedding 2", "supportedGenerationMethods": ["generateContent"] },
                    { "name": "models/imagen-4", "displayName": "Imagen", "supportedGenerationMethods": ["generateContent"] },
                    { "name": "models/gemini-3.1-pro", "displayName": "Pro\t3", "supportedGenerationMethods": ["generateContent"] },
                    "junk",
                    { "name": 42 },
                    { "name": "models/", "supportedGenerationMethods": ["generateContent"] }
                ]
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(gemini.len(), 2);
        assert_eq!(gemini[0].id, "gemini-3.5-flash");
        assert_eq!(gemini[0].label, "Gemini 3.5 Flash");
        assert_eq!(gemini[1].id, "gemini-3.1-pro");
        assert_eq!(gemini[1].label, "gemini-3.1-pro");

        let openai = parse_models_response(
            AiProvider::OpenAi,
            &json!({
                "data": [
                    { "id": "gpt-6-luna" },
                    { "id": "gpt-6-luna-audio-preview" },
                    { "id": "text-embedding-3-small" },
                    { "id": "gpt-6.1-terra" },
                    { "id": "gpt-6-luna" },
                    { "id": 7 },
                    { "id": "  " },
                    null
                ]
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            openai.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["gpt-6-luna", "gpt-6.1-terra"]
        );

        let anthropic = parse_models_response(
            AiProvider::Anthropic,
            &json!({
                "data": [
                    { "id": "claude-sonnet-5-5", "display_name": "Claude Sonnet 5.5" },
                    { "id": "claude-2.1" },
                    { "id": "claude-instant-1.2" },
                    { "id": "claude-haiku-5-5" },
                    {}
                ]
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            anthropic.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["claude-sonnet-5-5", "claude-haiku-5-5"]
        );

        assert!(parse_models_response(AiProvider::OpenAi, "not json").is_err());
        assert!(parse_models_response(AiProvider::OpenAi, "{}").is_err());
        assert_eq!(
            parse_models_response(AiProvider::OpenAi, r#"{"data":[]}"#).unwrap().len(),
            0
        );
    }

    #[test]
    fn schema_conversion_lowercases_types_and_expresses_nullable() {
        let converted = gemini_schema_to_json_schema(&json!({
            "type": "OBJECT",
            "properties": {
                "name": { "type": "STRING", "nullable": true },
                "items": {
                    "type": "ARRAY",
                    "items": {
                        "type": "OBJECT",
                        "properties": { "unit": { "type": "STRING", "enum": ["g", "ml"] } },
                        "required": ["unit"]
                    }
                }
            },
            "required": ["name", "items"]
        }));
        assert_eq!(converted.pointer("/type"), Some(&json!("object")));
        assert_eq!(converted.pointer("/properties/name/type"), Some(&json!(["string", "null"])));
        assert_eq!(converted.pointer("/properties/items/type"), Some(&json!("array")));
        assert_eq!(converted.pointer("/properties/items/items/properties/unit/type"), Some(&json!("string")));
        assert_eq!(converted.pointer("/properties/items/items/properties/unit/enum"), Some(&json!(["g", "ml"])));
        assert!(!converted.to_string().contains("nullable"));
    }

    #[test]
    fn shared_http_errors_distinguish_overload_and_bad_key() {
        for provider in AiProvider::ALL {
            for status in [429u16, 500, 502, 503, 504] {
                let message = provider_api_error_message(provider, status, "{}");
                assert!(message.contains("saturado"), "{provider:?} {status}: {message}");
                assert!(!message.to_lowercase().contains("clave"), "{message}");
            }
            let bad = provider_api_error_message(provider, 401, r#"{"error":{"message":"API key not valid"}}"#);
            assert!(bad.contains("HTTP 401"));
            if provider == AiProvider::Gemini {
                assert!(bad.contains("API key not valid"));
            } else {
                assert!(bad.contains("clave"), "{bad}");
                assert!(!bad.contains("saturado"));
            }
            assert_eq!(provider_api_error_message(provider, 404, "oops"), "HTTP 404");
        }
    }
}
