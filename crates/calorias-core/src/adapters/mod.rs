pub mod anthropic;
pub mod gemini;
pub mod openai;
pub mod openfoodfacts;
pub mod sqlite;

use crate::adapters::anthropic::AnthropicRecognizer;
use crate::adapters::gemini::GeminiRecognizer;
use crate::adapters::openai::OpenAiRecognizer;
use crate::domain::FoodItem;
use crate::recognition::{
    AiModelOption, AiPort, AiProvider, CouncilVote, LabelReading, RecognizeError,
};
use crate::routine::{Routine, RoutineRequest};

/// Concrete recognizer chosen at runtime from settings; every call dispatches by provider.
pub enum AiRecognizer {
    Gemini(Box<GeminiRecognizer>),
    OpenAi(Box<OpenAiRecognizer>),
    Anthropic(Box<AnthropicRecognizer>),
    Soma(Box<OpenAiRecognizer>),
}

/// Builds the provider client with the web-research flag.
pub fn build_recognizer(
    provider: AiProvider,
    api_key: impl Into<String>,
    model: impl Into<String>,
    web_research: bool,
) -> AiRecognizer {
    match provider {
        AiProvider::Gemini => {
            let mut recognizer = GeminiRecognizer::new(api_key, model);
            recognizer.set_web_research(web_research);
            AiRecognizer::Gemini(Box::new(recognizer))
        }
        AiProvider::OpenAi => {
            let mut recognizer = OpenAiRecognizer::new(api_key, model);
            recognizer.set_web_research(web_research);
            AiRecognizer::OpenAi(Box::new(recognizer))
        }
        AiProvider::Anthropic => {
            let mut recognizer = AnthropicRecognizer::new(api_key, model);
            recognizer.set_web_research(web_research);
            AiRecognizer::Anthropic(Box::new(recognizer))
        }
        AiProvider::Soma => {
            panic!("free AI recognizer requires build_soma_recognizer")
        }
    }
}

/// Builds the free-AI recognizer using the sôma endpoint and `apikey` header.
pub fn build_soma_recognizer(
    base_url: impl Into<String>,
    publishable_key: impl Into<String>,
    access_token: impl Into<String>,
    model: impl Into<String>,
) -> AiRecognizer {
    let mut recognizer = OpenAiRecognizer::for_soma(base_url, publishable_key, access_token);
    recognizer.set_model(model.into());
    AiRecognizer::Soma(Box::new(recognizer))
}

impl AiRecognizer {
    pub fn provider(&self) -> AiProvider {
        match self {
            Self::Gemini(_) => AiProvider::Gemini,
            Self::OpenAi(_) => AiProvider::OpenAi,
            Self::Anthropic(_) => AiProvider::Anthropic,
            Self::Soma(_) => AiProvider::Soma,
        }
    }

    pub async fn recognize_photo(
        &self,
        image: &[u8],
        mime_type: &str,
    ) -> Result<Vec<FoodItem>, RecognizeError> {
        match self {
            Self::Gemini(client) => {
                <GeminiRecognizer as AiPort>::recognize_photo(client, image, mime_type).await
            }
            Self::OpenAi(client) => {
                <OpenAiRecognizer as AiPort>::recognize_photo(client, image, mime_type).await
            }
            Self::Anthropic(client) => {
                <AnthropicRecognizer as AiPort>::recognize_photo(client, image, mime_type).await
            }
            Self::Soma(client) => {
                <OpenAiRecognizer as AiPort>::recognize_photo(client, image, mime_type).await
            }
        }
    }

    pub async fn estimate_text(&self, description: &str) -> Result<Vec<FoodItem>, RecognizeError> {
        match self {
            Self::Gemini(client) => {
                <GeminiRecognizer as AiPort>::estimate_meal_text(client, description).await
            }
            Self::OpenAi(client) => {
                <OpenAiRecognizer as AiPort>::estimate_meal_text(client, description).await
            }
            Self::Anthropic(client) => {
                <AnthropicRecognizer as AiPort>::estimate_meal_text(client, description).await
            }
            Self::Soma(client) => {
                <OpenAiRecognizer as AiPort>::estimate_meal_text(client, description).await
            }
        }
    }

    pub async fn recognize_machines(
        &self,
        images: &[(&[u8], &str)],
    ) -> Result<Vec<String>, RecognizeError> {
        match self {
            Self::Gemini(client) => {
                <GeminiRecognizer as AiPort>::recognize_machines(client, images).await
            }
            Self::OpenAi(client) => {
                <OpenAiRecognizer as AiPort>::recognize_machines(client, images).await
            }
            Self::Anthropic(client) => {
                <AnthropicRecognizer as AiPort>::recognize_machines(client, images).await
            }
            Self::Soma(client) => {
                <OpenAiRecognizer as AiPort>::recognize_machines(client, images).await
            }
        }
    }

    pub async fn read_label(
        &self,
        image: &[u8],
        mime_type: &str,
    ) -> Result<LabelReading, RecognizeError> {
        match self {
            Self::Gemini(client) => {
                <GeminiRecognizer as AiPort>::read_label_photo(client, image, mime_type).await
            }
            Self::OpenAi(client) => {
                <OpenAiRecognizer as AiPort>::read_label_photo(client, image, mime_type).await
            }
            Self::Anthropic(client) => {
                <AnthropicRecognizer as AiPort>::read_label_photo(client, image, mime_type).await
            }
            Self::Soma(client) => {
                <OpenAiRecognizer as AiPort>::read_label_photo(client, image, mime_type).await
            }
        }
    }

    pub async fn generate_routine(
        &self,
        request: &RoutineRequest,
    ) -> Result<Routine, RecognizeError> {
        match self {
            Self::Gemini(client) => {
                <GeminiRecognizer as AiPort>::generate_routine_plan(client, request).await
            }
            Self::OpenAi(client) => {
                <OpenAiRecognizer as AiPort>::generate_routine_plan(client, request).await
            }
            Self::Anthropic(client) => {
                <AnthropicRecognizer as AiPort>::generate_routine_plan(client, request).await
            }
            Self::Soma(client) => {
                <OpenAiRecognizer as AiPort>::generate_routine_plan(client, request).await
            }
        }
    }

    pub async fn council_vote(
        &self,
        item_name: &str,
        persona: &str,
    ) -> Result<CouncilVote, RecognizeError> {
        match self {
            Self::Gemini(client) => {
                <GeminiRecognizer as AiPort>::council_vote(client, item_name, persona).await
            }
            Self::OpenAi(client) => {
                <OpenAiRecognizer as AiPort>::council_vote(client, item_name, persona).await
            }
            Self::Anthropic(client) => {
                <AnthropicRecognizer as AiPort>::council_vote(client, item_name, persona).await
            }
            Self::Soma(client) => {
                <OpenAiRecognizer as AiPort>::council_vote(client, item_name, persona).await
            }
        }
    }

    pub async fn resolve_exercise_references(
        &self,
        names: &[String],
    ) -> Result<Vec<(String, Option<String>)>, RecognizeError> {
        match self {
            Self::Gemini(client) => {
                <GeminiRecognizer as AiPort>::resolve_reference_names(client, names).await
            }
            Self::OpenAi(client) => {
                <OpenAiRecognizer as AiPort>::resolve_reference_names(client, names).await
            }
            Self::Anthropic(client) => {
                <AnthropicRecognizer as AiPort>::resolve_reference_names(client, names).await
            }
            Self::Soma(client) => {
                <OpenAiRecognizer as AiPort>::resolve_reference_names(client, names).await
            }
        }
    }

    pub async fn list_models(
        &self,
        api_key: &str,
    ) -> Result<Vec<AiModelOption>, RecognizeError> {
        match self {
            Self::Gemini(client) => {
                <GeminiRecognizer as AiPort>::list_models(client, api_key).await
            }
            Self::OpenAi(client) => {
                <OpenAiRecognizer as AiPort>::list_models(client, api_key).await
            }
            Self::Anthropic(client) => {
                <AnthropicRecognizer as AiPort>::list_models(client, api_key).await
            }
            Self::Soma(client) => {
                <OpenAiRecognizer as AiPort>::list_models(client, api_key).await
            }
        }
    }
}
