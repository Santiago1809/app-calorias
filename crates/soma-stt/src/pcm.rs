//! Conversión, validación y preparación del audio PCM del WebView para el motor.

use crate::error::SttError;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
pub const MIN_SAMPLE_RATE: u32 = 8_000;
pub const MAX_SAMPLE_RATE: u32 = 48_000;
pub const MIN_DURATION_MS: u64 = 300;
pub const MAX_DURATION_MS: u64 = 30_000;

/// Por debajo de este pico se considera silencio (no se amplifica ruido).
pub const SILENCE_PEAK_THRESHOLD: f32 = 0.01;
const TARGET_PEAK: f32 = 0.9;
/// Ganancia máxima de la normalización suave (~18 dB).
const MAX_SOFT_GAIN: f32 = 8.0;
const TRIM_RELATIVE_THRESHOLD: f32 = 0.02;
const TRIM_ABSOLUTE_THRESHOLD: f32 = 0.005;
/// Margen que se conserva antes del primer sonido y después del último.
/// En el teléfono «una arepa» salió «una repa» con 10 ms: se sospecha que el
/// recorte se comía el ataque suave de las palabras.
const TRIM_PADDING_MS: u64 = 150;

pub const MIN_AUDIO_CTX: i32 = 256;
pub const MAX_AUDIO_CTX: i32 = 1_500;

/// Audio listo para el motor: 16 kHz mono f32 normalizado y recortado.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedAudio {
    pub samples: Vec<f32>,
    /// Duración del audio original recibido (antes de recortar silencios).
    pub duration_ms: u64,
    /// Ventana de audio dinámica para whisper.cpp.
    pub audio_ctx: i32,
    /// Límite de tokens de salida proporcional a la duración.
    pub max_tokens: u32,
}

/// Valida PCM i16 little-endian mono y devuelve la cantidad de muestras.
pub fn validate_pcm(pcm_le: &[u8], sample_rate: u32) -> Result<usize, SttError> {
    if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&sample_rate) {
        return Err(SttError::UnsupportedSampleRate);
    }
    if pcm_le.is_empty() {
        return Err(SttError::EmptyAudio);
    }
    if !pcm_le.len().is_multiple_of(2) {
        return Err(SttError::OddByteLength);
    }
    let sample_count = pcm_le.len() / 2;
    let rate = u64::from(sample_rate);
    let samples = sample_count as u64;
    if samples * 1_000 < rate * MIN_DURATION_MS {
        return Err(SttError::TooShort);
    }
    if samples * 1_000 > rate * MAX_DURATION_MS {
        return Err(SttError::TooLong);
    }
    Ok(sample_count)
}

/// Convierte PCM i16 little-endian a f32 en [-1, 1].
pub fn pcm_le_to_f32(pcm_le: &[u8]) -> Result<Vec<f32>, SttError> {
    if !pcm_le.len().is_multiple_of(2) {
        return Err(SttError::OddByteLength);
    }
    Ok(pcm_le
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let sample = i16::from_le_bytes(*pair);
            (f32::from(sample) / 32_768.0).clamp(-1.0, 1.0)
        })
        .collect())
}

/// Convierte muestras f32 en [-1, 1] a PCM i16 little-endian (formato del plugin).
pub fn f32_to_pcm_le(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        let value = (sample * 32_767.0).round().clamp(-32_768.0, 32_767.0) as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// Remuestreo lineal a 16 kHz desde cualquier frecuencia entre 8 y 48 kHz.
pub fn resample_linear(samples: &[f32], from_rate: u32) -> Result<Vec<f32>, SttError> {
    if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&from_rate) {
        return Err(SttError::UnsupportedSampleRate);
    }
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    if from_rate == TARGET_SAMPLE_RATE {
        return Ok(samples.to_vec());
    }
    let rate_int = u64::from(from_rate);
    let from_rate = f64::from(from_rate);
    let out_len = ((samples.len() as u64 * u64::from(TARGET_SAMPLE_RATE) + rate_int / 2)
        / rate_int)
        .max(1) as usize;
    let last_index = samples.len() - 1;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * from_rate / f64::from(TARGET_SAMPLE_RATE);
        let idx = src_pos.floor() as usize;
        if idx >= last_index {
            out.push(samples[last_index]);
        } else {
            let frac = (src_pos - idx as f64) as f32;
            let a = samples[idx];
            let b = samples[idx + 1];
            out.push(a + (b - a) * frac);
        }
    }
    Ok(out)
}

/// Normaliza el nivel de forma suave: sube hasta 0,9 de pico con ganancia acotada
/// y trata como silencio lo que no supera 0,01 (no amplifica ruido).
pub fn normalize_level(samples: &mut [f32]) -> Result<(), SttError> {
    let peak = samples.iter().fold(0.0_f32, |acc, s| acc.max(s.abs()));
    if !peak.is_finite() || peak < SILENCE_PEAK_THRESHOLD {
        return Err(SttError::Silence);
    }
    if peak >= TARGET_PEAK {
        return Ok(());
    }
    let gain = (TARGET_PEAK / peak).min(MAX_SOFT_GAIN);
    for sample in samples.iter_mut() {
        *sample = (*sample * gain).clamp(-1.0, 1.0);
    }
    Ok(())
}

/// Recorta silencio inicial y final con umbral prudente y un margen de 150 ms.
pub fn trim_silence(samples: &[f32]) -> &[f32] {
    if samples.is_empty() {
        return samples;
    }
    let peak = samples.iter().fold(0.0_f32, |acc, s| acc.max(s.abs()));
    let threshold = (peak * TRIM_RELATIVE_THRESHOLD).max(TRIM_ABSOLUTE_THRESHOLD);
    let Some(first) = samples.iter().position(|s| s.abs() >= threshold) else {
        return &samples[..0];
    };
    let Some(last) = samples.iter().rposition(|s| s.abs() >= threshold) else {
        return &samples[..0];
    };
    let padding = (TARGET_SAMPLE_RATE as usize * TRIM_PADDING_MS as usize) / 1_000;
    let mut start = first.saturating_sub(padding);
    let mut end = (last + padding + 1).min(samples.len());
    // Nunca por debajo de la duración mínima válida (0,3 s) si había habla.
    let min_len = ((TARGET_SAMPLE_RATE as usize * MIN_DURATION_MS as usize) / 1_000)
        .min(samples.len());
    if end - start < min_len {
        let mut missing = min_len - (end - start);
        let extra_end = (samples.len() - end).min(missing);
        end += extra_end;
        missing -= extra_end;
        start = start.saturating_sub(missing);
    }
    &samples[start..end]
}

/// Ventana de audio dinámica: ceil(duración_s * 50) + 100, múltiplo de 64, 256..1500.
pub fn audio_ctx_for_duration_ms(duration_ms: u64) -> i32 {
    let frames = duration_ms.saturating_mul(50).div_ceil(1_000);
    let raw = frames + 100;
    let rounded = raw.div_ceil(64) * 64;
    rounded
        .clamp(MIN_AUDIO_CTX as u64, MAX_AUDIO_CTX as u64) as i32
}

/// Límite de tokens proporcional a la duración (~4 tokens/s, mín. 16, máx. 200).
pub fn max_tokens_for_duration_ms(duration_ms: u64) -> u32 {
    let tokens = duration_ms.saturating_mul(4).div_ceil(1_000);
    tokens.clamp(16, 200) as u32
}

/// Espera estimada de transcripción para mostrar en la UI: ~3× la duración
/// medida (small q5_1 voraz en el Galaxy A12 tarda 12-18 s por 4-7 s de audio),
/// mínimo 6 s, máximo 120 s, redondeada hacia arriba.
pub fn estimate_transcription_seconds(audio_ms: u64) -> u32 {
    let scaled_ms = u128::from(audio_ms).saturating_mul(3);
    let seconds = scaled_ms.div_ceil(1_000);
    seconds.clamp(6, 120) as u32
}

/// Prepara el audio completo validado para el motor.
pub fn prepare_audio(pcm_le: &[u8], sample_rate: u32) -> Result<PreparedAudio, SttError> {
    let sample_count = validate_pcm(pcm_le, sample_rate)?;
    let sample_count_u64 = sample_count as u64;
    let rate = u64::from(sample_rate);
    let duration_ms = (sample_count_u64 * 1_000) / rate;
    let mut samples = pcm_le_to_f32(pcm_le)?;
    samples = resample_linear(&samples, sample_rate)?;
    normalize_level(&mut samples)?;
    let trimmed = trim_silence(&samples).to_vec();
    if trimmed.is_empty() {
        return Err(SttError::Silence);
    }
    Ok(PreparedAudio {
        samples: trimmed,
        duration_ms,
        audio_ctx: audio_ctx_for_duration_ms(duration_ms),
        max_tokens: max_tokens_for_duration_ms(duration_ms),
    })
}
