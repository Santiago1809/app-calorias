use crate::domain::FoodItem;

#[derive(Debug, thiserror::Error)]
pub enum RecognizeError {
    #[error("network error: {0}")]
    Network(String),
    #[error("the AI service rejected the request: {0}")]
    Api(String),
    #[error("could not understand the AI response: {0}")]
    BadResponse(String),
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
