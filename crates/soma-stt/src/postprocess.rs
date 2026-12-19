//! Posprocesado del texto de dictado: marcadores, repeticiones, mayúscula y límite.

pub const MAX_TEXT_CHARS: usize = 600;

/// Porcentaje mínimo de palabras del texto transcito que deben aparecer
/// contiguas en la pista para considerarlo un eco de la pista inicial.
pub const PROMPT_ECHO_MIN_PERCENT: usize = 70;

/// Indica si `transcript` es (casi) idéntico a un fragmento de `prompt`:
/// ≥ 70 % de sus palabras forman la secuencia contigua más larga compartida
/// con la pista. Texto vacío o solo signos nunca es eco.
pub fn is_prompt_echo(transcript: &str, prompt: &str) -> bool {
    let spoken = tokenize_words(transcript);
    let prompt_words = tokenize_words(prompt);
    if spoken.is_empty() || prompt_words.is_empty() {
        return false;
    }
    let matched = longest_common_contiguous_words(&spoken, &prompt_words);
    matched * 100 >= spoken.len() * PROMPT_ECHO_MIN_PERCENT
}

fn tokenize_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            current.extend(ch.to_lowercase());
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn longest_common_contiguous_words(a: &[String], b: &[String]) -> usize {
    let mut prev = vec![0usize; b.len() + 1];
    let mut best = 0usize;
    for wa in a {
        let mut cur = vec![0usize; b.len() + 1];
        for (j, wb) in b.iter().enumerate() {
            if wa == wb {
                cur[j + 1] = prev[j] + 1;
                best = best.max(cur[j + 1]);
            }
        }
        prev = cur;
    }
    best
}

/// Limpia la salida cruda del motor sherpa-onnx: quita el marcador U+2581
/// (▁) que emiten algunos modelos como Moonshine y aplica `postprocess_text`.
pub fn postprocess_engine_text(raw: &str) -> String {
    let without_markers = if raw.contains('\u{2581}') {
        raw.replace('\u{2581}', " ")
    } else {
        raw.to_string()
    };
    postprocess_text(&without_markers)
}

/// Limpia marcadores y espacios, colapsa bucles de frases y limita el texto.
pub fn postprocess_text(raw: &str) -> String {
    let without_markers = strip_markers(raw);
    let spaced = normalize_spaces(&without_markers);
    let collapsed = collapse_repetitions(&spaced);
    let capitalized = capitalize_first_letter(&collapsed);
    truncate_chars(&capitalized, MAX_TEXT_CHARS).to_string()
}

/// Quita marcadores entre `[...]`, `(...)` y `*...*` (p. ej. `[BLANK_AUDIO]`, `[MÚSICA]`).
fn strip_markers(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let closing = match ch {
            '[' => Some(']'),
            '(' => Some(')'),
            '*' => Some('*'),
            _ => None,
        };
        if let Some(closing) = closing {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == closing) {
                i += rel_end + 2;
            } else {
                // Marcador sin cerrar: se descarta hasta el final.
                break;
            }
        } else {
            out.push(ch);
            i += 1;
        }
    }
    out
}

fn normalize_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Una frase o n-grama de >=2 palabras repetido 3 o más veces seguidas se reduce a una.
fn collapse_repetitions(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 6 {
        return text.to_string();
    }
    let mut out: Vec<&str> = Vec::with_capacity(words.len());
    let mut i = 0;
    while i < words.len() {
        let remaining = words.len() - i;
        let max_block = remaining / 3;
        let mut collapsed = false;
        for block_len in 2..=max_block {
            let mut copies = 1;
            while i + (copies + 1) * block_len <= words.len()
                && words[i..i + block_len] == words[i + copies * block_len..i + (copies + 1) * block_len]
            {
                copies += 1;
            }
            if copies >= 3 {
                out.extend_from_slice(&words[i..i + block_len]);
                i += copies * block_len;
                collapsed = true;
                break;
            }
        }
        if !collapsed {
            out.push(words[i]);
            i += 1;
        }
    }
    out.join(" ")
}

fn capitalize_first_letter(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = false;
    for ch in text.chars() {
        if !done && ch.is_alphabetic() {
            out.extend(ch.to_uppercase());
            done = true;
        } else {
            out.push(ch);
        }
    }
    out
}

fn truncate_chars(text: &str, max_chars: usize) -> &str {
    if text.chars().count() <= max_chars {
        return text;
    }
    let mut byte_end = text.len();
    for (count, (idx, _)) in text.char_indices().enumerate() {
        if count == max_chars {
            byte_end = idx;
            break;
        }
    }
    let cut = &text[..byte_end];
    // Si hay un espacio cerca del corte, cortar en la última palabra completa.
    match cut.rfind(' ') {
        Some(pos) if pos > 0 => cut[..pos].trim_end(),
        _ => cut.trim_end(),
    }
}

#[cfg(test)]
mod engine_text_tests {
    use super::*;

    #[test]
    fn strips_moonshine_marker_and_capitalizes() {
        assert_eq!(
            postprocess_engine_text("\u{2581}100 gramos de avena con un banano y miel."),
            "100 Gramos de avena con un banano y miel."
        );
        assert_eq!(
            postprocess_engine_text("\u{2581}Me comí dos huevos"),
            "Me comí dos huevos"
        );
        assert_eq!(
            postprocess_engine_text("π\u{2581}hola\u{2581}mundo"),
            "Π hola mundo"
        );
    }

    #[test]
    fn collapses_repetition_after_stripping_marker() {
        let raw = "\u{2581}hola amigo hola amigo hola amigo";
        assert_eq!(postprocess_engine_text(raw), "Hola amigo");
        let raw2 = "\u{2581}me tomé un batido de frutos rojos";
        assert_eq!(postprocess_engine_text(raw2), "Me tomé un batido de frutos rojos");
    }

    #[test]
    fn prompt_echo_is_discarded_for_short_or_quiet_audio() {
        let prompt = crate::vocabulary::initial_prompt();
        let processed = postprocess_engine_text(&format!("\u{2581}{prompt}"));
        assert!(crate::vocabulary::echo_should_be_discarded(&processed, true));
        assert!(!crate::vocabulary::echo_should_be_discarded(&processed, false));
        assert!(!crate::vocabulary::echo_should_be_discarded(
            &postprocess_engine_text("\u{2581}salí a caminar por el parque"),
            true
        ));
    }
}

#[cfg(test)]
mod prompt_echo_tests {
    use super::*;

    const PROMPT: &str = "Arepa, huevos revueltos, arroz con pollo, frijoles, plátano maduro, banano, avena, batido de frutos rojos, yogur griego, cien gramos, una porción, un vaso";

    #[test]
    fn full_prompt_transcript_is_detected_as_echo() {
        assert!(is_prompt_echo(PROMPT, PROMPT));
        assert!(is_prompt_echo(&PROMPT.to_uppercase(), PROMPT));
        assert!(is_prompt_echo(&PROMPT.replace(',', " "), PROMPT));
    }

    #[test]
    fn prompt_fragment_is_detected_as_echo() {
        assert!(is_prompt_echo("batido de frutos rojos, yogur griego", PROMPT));
        assert!(is_prompt_echo("cien gramos una porción un vaso", PROMPT));
        assert!(is_prompt_echo("plátano maduro, banano", PROMPT));
    }

    #[test]
    fn real_sentence_sharing_prompt_words_is_not_echo() {
        assert!(!is_prompt_echo("arroz con pollo y banano", PROMPT));
        assert!(!is_prompt_echo("me comí una arepa con huevos revueltos", PROMPT));
        assert!(!is_prompt_echo("pizza hawaiana y una gaseosa", PROMPT));
        assert!(!is_prompt_echo("batido de frutos rojos con leche y azúcar", PROMPT));
    }

    #[test]
    fn empty_and_punctuation_transcripts_are_not_echo() {
        assert!(!is_prompt_echo("", PROMPT));
        assert!(!is_prompt_echo("   ", PROMPT));
        assert!(!is_prompt_echo("... , ; ¡!?", PROMPT));
        assert!(!is_prompt_echo("¿?", PROMPT));
        assert!(!is_prompt_echo(PROMPT, ""));
        assert!(!is_prompt_echo(PROMPT, "   "));
    }
}
