//! Lógica pura de dictado local para sôma: validación y preparación de PCM,
//! cálculo de ventana de audio y tokens, posprocesado del texto y vocabulario.
//! La inferencia vive en el plugin Kotlin `SttPlugin` (sherpa-onnx).

pub mod error;
pub mod pcm;
pub mod postprocess;
pub mod vocabulary;

pub use error::SttError;
pub use pcm::{
    MAX_AUDIO_CTX, MAX_DURATION_MS, MAX_SAMPLE_RATE, MIN_AUDIO_CTX, MIN_DURATION_MS,
    MIN_SAMPLE_RATE, PreparedAudio, TARGET_SAMPLE_RATE, audio_ctx_for_duration_ms,
    estimate_transcription_seconds, f32_to_pcm_le, max_tokens_for_duration_ms,
    normalize_level, pcm_le_to_f32, prepare_audio, resample_linear, trim_silence, validate_pcm,
};
pub use postprocess::{
    MAX_TEXT_CHARS, PROMPT_ECHO_MIN_PERCENT, is_prompt_echo, postprocess_engine_text,
    postprocess_text,
};
pub use vocabulary::{
    INITIAL_PROMPT, PROMPT_MAX_CHARS, PROMPT_MAX_WORDS, echo_should_be_discarded,
    initial_prompt, prompt_token_budget_ok,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm_from_i16(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    fn pcm_const(value: i16, count: usize) -> Vec<u8> {
        pcm_from_i16(&vec![value; count])
    }

    fn to_i16(samples: &[f32]) -> Vec<i16> {
        samples
            .iter()
            .map(|s| (s * 32767.0).round().clamp(-32768.0, 32767.0) as i16)
            .collect()
    }

    fn sine(rate: u32, duration_ms: u64, freq: f32, amp: f32) -> Vec<u8> {
        let count = ((rate as u64 * duration_ms) / 1000) as usize;
        let samples: Vec<i16> = (0..count)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let value = (amp * (2.0 * std::f32::consts::PI * freq * t).sin()) * 32767.0;
                value.round().clamp(-32768.0, 32767.0) as i16
            })
            .collect();
        pcm_from_i16(&samples)
    }

    #[test]
    fn rejects_empty_odd_and_short_pcm() {
        assert_eq!(
            prepare_audio(&[], 16_000).unwrap_err(),
            SttError::EmptyAudio
        );
        // 1 muestra (2 bytes): par pero demasiado corto.
        assert_eq!(
            prepare_audio(&[0, 0], 16_000).unwrap_err(),
            SttError::TooShort
        );
        // Longitud impar.
        assert_eq!(
            prepare_audio(&[0, 0, 0], 16_000).unwrap_err(),
            SttError::OddByteLength
        );
        // 4799 muestras = 299,9 ms.
        let short = pcm_const(100_i16, 4_799);
        assert_eq!(
            prepare_audio(&short, 16_000).unwrap_err(),
            SttError::TooShort
        );
        // Exactamente 0,3 s es válido.
        let ok = pcm_const(1000_i16, 4_800);
        assert!(prepare_audio(&ok, 16_000).is_ok());
    }

    #[test]
    fn rejects_more_than_30_seconds() {
        let ok_30s = pcm_const(2000_i16, 16_000 * 30);
        assert!(prepare_audio(&ok_30s, 16_000).is_ok());
        let over = pcm_const(2000_i16, 16_000 * 30 + 1);
        assert_eq!(
            prepare_audio(&over, 16_000).unwrap_err(),
            SttError::TooLong
        );
        // 31 s explícitos.
        let thirty_one = pcm_const(2000_i16, 16_000 * 31);
        assert_eq!(
            prepare_audio(&thirty_one, 16_000).unwrap_err(),
            SttError::TooLong
        );
        // Límite a 8 kHz (241600 muestras = 30,2 s).
        let over_low = pcm_const(2000_i16, 8_000 * 31);
        assert_eq!(
            prepare_audio(&over_low, 8_000).unwrap_err(),
            SttError::TooLong
        );
    }

    #[test]
    fn validates_sample_rate_boundaries() {
        let pcm = sine(16_000, 1_000, 440.0, 0.5);
        assert_eq!(
            prepare_audio(&pcm, 0).unwrap_err(),
            SttError::UnsupportedSampleRate
        );
        assert_eq!(
            prepare_audio(&pcm, 7_999).unwrap_err(),
            SttError::UnsupportedSampleRate
        );
        assert_eq!(
            prepare_audio(&pcm, 48_001).unwrap_err(),
            SttError::UnsupportedSampleRate
        );
        // 8000 y 48000 son válidos.
        assert!(prepare_audio(&sine(8_000, 1_000, 440.0, 0.5), 8_000).is_ok());
        assert!(prepare_audio(&sine(48_000, 1_000, 440.0, 0.5), 48_000).is_ok());
        assert_eq!(
            resample_linear(&[0.1; 10], 7_999).unwrap_err(),
            SttError::UnsupportedSampleRate
        );
        assert_eq!(
            resample_linear(&[0.1; 10], 48_001).unwrap_err(),
            SttError::UnsupportedSampleRate
        );
    }

    #[test]
    fn all_zeros_is_silence() {
        let zeros = pcm_const(0_i16, 16_000);
        assert_eq!(prepare_audio(&zeros, 16_000).unwrap_err(), SttError::Silence);
        let mut tiny = vec![0.009_f32; 1000];
        assert_eq!(normalize_level(&mut tiny).unwrap_err(), SttError::Silence);
    }

    #[test]
    fn single_peak_is_normalized_and_trimmed() {
        let mut samples = vec![0_i16; 16_000];
        samples[8_000] = 4_000; // pico 0.122
        let prepared = prepare_audio(&pcm_from_i16(&samples), 16_000).unwrap();
        let peak = prepared
            .samples
            .iter()
            .fold(0.0_f32, |acc, s| acc.max(s.abs()));
        assert!((peak - 0.9).abs() < 0.01, "pico normalizado: {peak}");
        // Recorte: el clic con margen de 150 ms a cada lado, nunca menos de 0,3 s.
        assert!(prepared.samples.len() >= 4_800, "len {}", prepared.samples.len());
        assert!(prepared.samples.len() < 5_000, "len {}", prepared.samples.len());
        assert_eq!(prepared.duration_ms, 1_000);
    }

    #[test]
    fn total_clipping_is_left_untouched() {
        let samples = pcm_const(32_767_i16, 16_000);
        let mut f = pcm_le_to_f32(&samples).unwrap();
        assert!(f.iter().all(|s| *s <= 1.0 && *s >= -1.0));
        let before = f.clone();
        normalize_level(&mut f).unwrap();
        assert_eq!(f, before);
        // -32768 se comporta como -1.0.
        let neg = pcm_le_to_f32(&pcm_const(-32_768_i16, 10)).unwrap();
        assert!(neg.iter().all(|s| (*s + 1.0).abs() < 1e-6));
    }

    #[test]
    fn white_noise_is_not_amplified_beyond_limit() {
        let mut state = 0x1234_5678u32;
        let mut noise = Vec::with_capacity(16_000);
        for _ in 0..16_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let value = f32::from((state >> 16) as i16) / 32768.0;
            noise.push(value * 0.3);
        }
        let peak_before = noise.iter().fold(0.0_f32, |a, s| a.max(s.abs()));
        normalize_level(&mut noise).unwrap();
        let peak_after = noise.iter().fold(0.0_f32, |a, s| a.max(s.abs()));
        assert!(peak_after <= 0.9001);
        assert!(peak_after > peak_before);
        // Ruido muy bajo (< 0,01) es silencio, no se amplifica.
        let mut quiet_noise: Vec<f32> = (0..16_000).map(|i| ((i % 7) as f32 - 3.0) * 0.001).collect();
        assert_eq!(
            normalize_level(&mut quiet_noise).unwrap_err(),
            SttError::Silence
        );
    }

    #[test]
    fn silence_with_a_click_keeps_only_the_click() {
        let mut samples = vec![0_i16; 16_000 * 2];
        for s in samples[10_000..10_200].iter_mut() {
            *s = 6_000;
        }
        let prepared = prepare_audio(&pcm_from_i16(&samples), 16_000).unwrap();
        assert_eq!(prepared.samples.len(), 5_000);
        assert!(prepared.samples.iter().any(|s| s.abs() > 0.5));
        // El silencio inicial/final se fue, pero se conservan los 150 ms de margen.
        let first_loud = prepared
            .samples
            .iter()
            .position(|s| s.abs() > 0.5)
            .expect("clic presente");
        assert_eq!(first_loud, 2_400);
        assert_eq!(prepared.samples.iter().rev().position(|s| s.abs() > 0.5).unwrap(), 2_400);
    }

    #[test]
    fn trims_leading_and_trailing_silence() {
        let tone = pcm_le_to_f32(&sine(16_000, 500, 440.0, 0.5)).unwrap();
        let silence = vec![0_i16; 16_000];
        let mut raw = pcm_from_i16(&silence);
        raw.extend_from_slice(&sine(16_000, 500, 440.0, 0.5));
        raw.extend_from_slice(&pcm_from_i16(&silence));
        let prepared = prepare_audio(&raw, 16_000).unwrap();
        assert!(prepared.samples.len() < 16_000, "len {}", prepared.samples.len());
        assert!(prepared.samples.len() >= tone.len());
    }

    #[test]
    fn resamples_44100_to_16000_preserving_length_and_sine() {
        let input = pcm_le_to_f32(&sine(44_100, 1_000, 440.0, 0.5)).unwrap();
        assert_eq!(input.len(), 44_100);
        let out = resample_linear(&input, 44_100).unwrap();
        assert_eq!(out.len(), 16_000);
        let peak = out.iter().fold(0.0_f32, |a, s| a.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.05, "pico {peak}");
        // Cero cruces ascendentes ~ 440 en 1 s.
        let mut crossings = 0;
        for pair in out.windows(2) {
            if pair[0] <= 0.0 && pair[1] > 0.0 {
                crossings += 1;
            }
        }
        assert!((430..=450).contains(&crossings), "cruces {crossings}");
    }

    #[test]
    fn resamples_8000_to_16000_preserving_length_and_sine() {
        let input = pcm_le_to_f32(&sine(8_000, 1_000, 440.0, 0.5)).unwrap();
        assert_eq!(input.len(), 8_000);
        let out = resample_linear(&input, 8_000).unwrap();
        assert_eq!(out.len(), 16_000);
        let peak = out.iter().fold(0.0_f32, |a, s| a.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.05, "pico {peak}");
        let mut crossings = 0;
        for pair in out.windows(2) {
            if pair[0] <= 0.0 && pair[1] > 0.0 {
                crossings += 1;
            }
        }
        assert!((430..=450).contains(&crossings), "cruces {crossings}");
    }

    fn ramp_sine(rate: u32, ms: u64, attack_ms: u64, freq: f32, amp: f32) -> Vec<f32> {
        let count = ((rate as u64 * ms) / 1000) as usize;
        let attack = ((rate as u64 * attack_ms) / 1000).max(1) as usize;
        (0..count)
            .map(|i| {
                let ramp = (i as f32 / attack as f32).min(1.0);
                let t = i as f32 / rate as f32;
                let value = (amp * (2.0 * std::f32::consts::PI * freq * t).sin()) * ramp;
                value.clamp(-1.0, 1.0)
            })
            .collect()
    }

    #[test]
    fn trim_preserves_150ms_before_soft_attack() {
        let attack_ms = 50u64;
        let speech = ramp_sine(16_000, 500, attack_ms, 440.0, 0.5);
        let onset = 16_000usize;
        let mut signal = vec![0.0_f32; onset + speech.len() + 16_000];
        signal[onset..onset + speech.len()].copy_from_slice(&speech);
        let prepared = prepare_audio(&pcm_from_i16(&to_i16(&signal)), 16_000).unwrap();
        let peak = prepared
            .samples
            .iter()
            .fold(0.0_f32, |acc, s| acc.max(s.abs()));
        let threshold = (peak * 0.02).max(0.005);
        let first_loud = prepared
            .samples
            .iter()
            .position(|s| s.abs() >= threshold)
            .expect("habla presente");
        // El margen completo de 150 ms queda antes del primer sonido sobre umbral.
        assert_eq!(first_loud, 2_400);
        // El ataque suave no se corta: hay señal no nula antes del primer pico.
        let first_nonzero = prepared
            .samples
            .iter()
            .position(|s| s.abs() > 1e-6)
            .expect("ataque presente");
        assert!(first_nonzero < 2_400, "ataque recortado: {first_nonzero}");
    }

    #[test]
    fn trim_handles_short_audio_silence_and_no_silence() {
        // Audio más corto que el margen: se devuelve completo.
        let short = vec![0.5_f32; 1_600];
        assert_eq!(trim_silence(&short).len(), 1_600);
        // Todo silencio: vacío.
        assert!(trim_silence(&vec![0.0_f32; 16_000]).is_empty());
        // Audio sin silencio: completo.
        let full = vec![0.5_f32; 16_000];
        assert_eq!(trim_silence(&full).len(), 16_000);
        // Una sola muestra audible en el borde: nunca menos de 0,3 s.
        let mut edge = vec![0.0_f32; 16_000];
        edge[0] = 0.5;
        assert!(trim_silence(&edge).len() >= 4_800);
    }

    #[test]
    fn estimate_transcription_seconds_edges() {
        assert_eq!(estimate_transcription_seconds(0), 6);
        assert_eq!(estimate_transcription_seconds(1_000), 6);
        assert_eq!(estimate_transcription_seconds(2_000), 6);
        assert_eq!(estimate_transcription_seconds(2_001), 7);
        assert_eq!(estimate_transcription_seconds(4_000), 12);
        assert_eq!(estimate_transcription_seconds(7_000), 21);
        assert_eq!(estimate_transcription_seconds(20_000), 60);
        assert_eq!(estimate_transcription_seconds(40_000), 120);
        assert_eq!(estimate_transcription_seconds(41_000), 120);
        assert_eq!(estimate_transcription_seconds(u64::MAX), 120);
    }

    #[test]
    fn audio_ctx_is_dynamic_and_bounded() {
        assert_eq!(audio_ctx_for_duration_ms(300), 256);
        assert_eq!(audio_ctx_for_duration_ms(1_000), 256);
        assert_eq!(audio_ctx_for_duration_ms(5_000), 384);
        assert_eq!(audio_ctx_for_duration_ms(11_000), 704);
        assert_eq!(audio_ctx_for_duration_ms(29_900), 1_500);
        assert_eq!(audio_ctx_for_duration_ms(30_000), 1_500);
        // Todos son múltiplos de 64 dentro del rango (salvo el tope 1500).
        for ms in [300u64, 1_000, 5_000, 11_000, 20_000] {
            let ctx = audio_ctx_for_duration_ms(ms);
            assert_eq!(ctx % 64, 0);
            assert!((256..=1500).contains(&ctx));
        }
        // Cubre el audio: 11 s = 550 cuadros.
        assert!(audio_ctx_for_duration_ms(11_000) > 550);
    }

    #[test]
    fn max_tokens_scales_with_duration_and_is_capped() {
        assert_eq!(max_tokens_for_duration_ms(300), 16);
        assert_eq!(max_tokens_for_duration_ms(1_000), 16);
        assert_eq!(max_tokens_for_duration_ms(5_000), 20);
        assert_eq!(max_tokens_for_duration_ms(11_000), 44);
        assert_eq!(max_tokens_for_duration_ms(30_000), 120);
        assert_eq!(max_tokens_for_duration_ms(120_000), 200);
    }

    #[test]
    fn collapses_looped_phrase() {
        let phrase = "ask what you can do for your country";
        let mut raw = std::iter::repeat_n(phrase, 20)
            .collect::<Vec<_>>()
            .join(" ");
        raw.push_str(" [BLANK_AUDIO]");
        let out = postprocess_text(&raw);
        assert_eq!(out, "Ask what you can do for your country");
        assert_eq!(out.matches("country").count(), 1);
    }

    #[test]
    fn keeps_two_repetitions_but_collapses_three() {
        let twice = "hola amigo hola amigo";
        assert_eq!(postprocess_text(twice), "Hola amigo hola amigo");
        let thrice = "hola amigo hola amigo hola amigo";
        assert_eq!(postprocess_text(thrice), "Hola amigo");
        let mixed = "hola amigo hola amigo hola amigo y adiós";
        assert_eq!(postprocess_text(mixed), "Hola amigo y adiós");
    }

    #[test]
    fn does_not_collapse_single_word_repetition() {
        assert_eq!(postprocess_text("no no no no"), "No no no no");
        assert_eq!(postprocess_text("muy muy bueno"), "Muy muy bueno");
    }

    #[test]
    fn leaves_non_repetitive_food_text_untouched() {
        assert_eq!(
            postprocess_text("dos huevos, dos arepas, dos cafés"),
            "Dos huevos, dos arepas, dos cafés"
        );
        assert_eq!(
            postprocess_text("me tomé un batido de frutos rojos con yogur griego"),
            "Me tomé un batido de frutos rojos con yogur griego"
        );
    }

    #[test]
    fn removes_blank_audio_and_sound_markers() {
        assert_eq!(postprocess_text("[BLANK_AUDIO]"), "");
        assert_eq!(postprocess_text("  [BLANK_AUDIO]  [MÚSICA] "), "");
        assert_eq!(
            postprocess_text("[MÚSICA] hola   mundo [BLANK_AUDIO]"),
            "Hola mundo"
        );
        assert_eq!(postprocess_text("hola (risas) mundo *susurro*"), "Hola mundo");
        assert_eq!(postprocess_text("hola [sin cerrar"), "Hola");
        assert_eq!(postprocess_text("texto con  \n\t espacios"), "Texto con espacios");
    }

    #[test]
    fn keeps_accents_ene_and_emoji() {
        assert_eq!(
            postprocess_text("ñandú, piña y café con leche 🥤"),
            "Ñandú, piña y café con leche 🥤"
        );
        assert_eq!(postprocess_text("🍎 manzana verde"), "🍎 Manzana verde");
        assert_eq!(postprocess_text("ya está: ¡qué rico!"), "Ya está: ¡qué rico!");
    }

    #[test]
    fn truncates_ten_thousand_chars_to_at_most_600() {
        let long = "palabra ".repeat(1_251);
        assert!(long.chars().count() > 10_000);
        let out = postprocess_text(&long);
        assert!(out.chars().count() <= MAX_TEXT_CHARS, "len {}", out.chars().count());
        assert!(!out.is_empty());
        // No corta a mitad de palabra ni de carácter (UTF-8 válido).
        assert!(out.starts_with("Palabra palabra"));
        assert!(!out.ends_with("palabr"));

        let long_emoji = "ñ🥤".repeat(5_000);
        let out = postprocess_text(&long_emoji);
        assert!(out.chars().count() <= MAX_TEXT_CHARS);
        assert!(out.chars().all(|c| c == 'Ñ' || c == 'ñ' || c == '🥤'));
    }

    #[test]
    fn collapses_long_repeated_blocks_in_one_pass() {
        let block = "uno dos tres cuatro cinco seis siete ocho nueve diez";
        let raw = std::iter::repeat_n(block, 12).collect::<Vec<_>>().join(" ");
        let out = postprocess_text(&raw);
        assert_eq!(out, "Uno dos tres cuatro cinco seis siete ocho nueve diez");
    }

    #[test]
    fn errors_have_spanish_messages() {
        let errors = [
            SttError::EmptyAudio,
            SttError::OddByteLength,
            SttError::TooShort,
            SttError::TooLong,
            SttError::UnsupportedSampleRate,
            SttError::Silence,
            SttError::Cancelled,
        ];
        for err in errors {
            let msg = err.to_string();
            assert!(!msg.is_empty());
            assert!(
                msg.chars().any(|c| "áéíóúñ".contains(c))
                    || msg.contains("audio")
                    || msg.contains("No se escuchó")
                    || msg.contains("dictado")
                    || msg.contains("frecuencia"),
                "mensaje inesperado: {msg}"
            );
        }
    }
}
