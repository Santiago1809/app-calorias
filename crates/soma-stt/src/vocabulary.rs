//! Pista inicial (`initial_prompt`) de vocabulario de comidas en español.
//!
//! El prompt ocupa contexto del decodificador (máx. ~224 tokens en total entre
//! pista y salida), así que se mantiene corto (≤ ~400 caracteres, ≤ 60 palabras)
//! y como una sola frase natural separada por comas, no como lista de etiquetas:
//! así sesga la ortografía de palabras medidas («pizza hawaiana», «cien gramos»)
//! sin inducir al modelo a alucinar términos que no se dijeron.

use crate::postprocess::is_prompt_echo;

/// Límites del presupuesto aproximado de la pista (≈ 110 tokens).
pub const PROMPT_MAX_CHARS: usize = 420;
pub const PROMPT_MAX_WORDS: usize = 60;

/// Vocabulario de comidas cotidianas colombianas/latinoamericanas y cantidades
/// dichas en voz alta, en una sola cadena natural (sin saltos de línea).
pub const INITIAL_PROMPT: &str = "Arepa, huevos revueltos, arroz con pollo, frijoles, plátano maduro, tajadas, sancocho, bandeja paisa, empanada, pizza hawaiana, hamburguesa, banano, aguacate, avena, batido de frutos rojos, yogur griego, jugo de mora, café con leche, aguapanela, gaseosa, galletas, pan tajado, queso, jamón, cien gramos, doscientos cincuenta mililitros, trescientos gramos, una porción, un vaso, una taza, una cucharada, un plato";

/// Devuelve la pista inicial de vocabulario para whisper.cpp.
pub fn initial_prompt() -> &'static str {
    INITIAL_PROMPT
}

/// Comprueba de forma aproximada que la pista cabe en el presupuesto del
/// decodificador y que es texto plano válido para `set_initial_prompt`.
pub fn prompt_token_budget_ok() -> bool {
    prompt_is_valid(INITIAL_PROMPT)
}

fn prompt_is_valid(prompt: &str) -> bool {
    let chars = prompt.chars().count();
    let words = prompt.split_whitespace().count();
    chars > 0
        && chars <= PROMPT_MAX_CHARS
        && words <= PROMPT_MAX_WORDS
        && !prompt.chars().any(|c| c.is_control() || c == '\n' || c == '\r' || c == '\0')
}

/// Indica si un texto transcrito parece eco de la pista y debe descartarse
/// cuando el audio era corto o casi silencio.
pub fn echo_should_be_discarded(transcript: &str, short_or_quiet_audio: bool) -> bool {
    short_or_quiet_audio && is_prompt_echo(transcript, INITIAL_PROMPT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_fits_budget_and_is_plain_text() {
        let prompt = initial_prompt();
        assert!(prompt_token_budget_ok(), "pista fuera de presupuesto: {prompt}");
        assert!(prompt.chars().count() <= PROMPT_MAX_CHARS);
        assert!(prompt.chars().count() <= 420);
        assert!(prompt.split_whitespace().count() <= PROMPT_MAX_WORDS);
        assert!(prompt.split_whitespace().count() <= 60);
        assert!(!prompt.contains('\n') && !prompt.contains('\r') && !prompt.contains('\t'));
        assert!(!prompt.chars().any(char::is_control));
        assert!(!prompt.contains('\0'));
        // Solo caracteres latinos imprimibles (letras con tilde incluidas).
        assert!(
            prompt
                .chars()
                .all(|c| c.is_ascii() || "áéíóúüñÁÉÍÓÚÜÑ".contains(c)),
            "carácter no latino en la pista"
        );
        // Texto natural con separadores por comas, sin etiquetas tipo lista.
        assert!(prompt.contains(", "));
        assert!(!prompt.contains(':'));
        assert!(!prompt.contains('\u{2022}'));
    }

    #[test]
    fn prompt_includes_measured_food_and_quantity_terms() {
        let prompt = initial_prompt().to_lowercase();
        for term in [
            "arepa",
            "huevos revueltos",
            "arroz con pollo",
            "frijoles",
            "plátano maduro",
            "tajadas",
            "sancocho",
            "bandeja paisa",
            "empanada",
            "pizza hawaiana",
            "hamburguesa",
            "banano",
            "aguacate",
            "avena",
            "batido de frutos rojos",
            "yogur griego",
            "jugo de mora",
            "café con leche",
            "aguapanela",
            "gaseosa",
            "galletas",
            "pan tajado",
            "queso",
            "jamón",
            "cien gramos",
            "doscientos cincuenta mililitros",
            "trescientos gramos",
            "una porción",
            "un vaso",
            "una taza",
            "una cucharada",
            "un plato",
        ] {
            assert!(prompt.contains(term), "falta término: {term}");
        }
    }

    #[test]
    fn echo_of_prompt_is_discarded_only_for_short_or_quiet_audio() {
        let prompt = initial_prompt();
        assert!(echo_should_be_discarded(prompt, true));
        assert!(echo_should_be_discarded("arepa, huevos revueltos, arroz con pollo", true));
        assert!(!echo_should_be_discarded(prompt, false));
        assert!(!echo_should_be_discarded("arroz con pollo y banano", true));
        assert!(!echo_should_be_discarded("", true));
        assert!(!echo_should_be_discarded("...", true));
    }
}
