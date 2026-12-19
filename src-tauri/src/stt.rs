//! Dictado local en Android con sherpa-onnx (plugin Kotlin `SttPlugin`).
//! Rust prepara el audio, valida el modelo descargado, llama al plugin para la
//! inferencia y posprocesa el texto. Los comandos `transcribe_audio` y
//! `cancel_transcription` mantienen el contrato con la UI.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

#[cfg(target_os = "android")]
use crate::models::plugin_transcribe;
use crate::models::{ModelsState, models_root};

#[cfg_attr(target_os = "android", allow(dead_code))]
pub const PLATFORM_ERROR: &str = "El dictado local solo está disponible en Android.";
pub const NO_MODEL_ERROR: &str =
    "Aún no hay un modelo de voz instalado. Descárgalo en Ajustes.";
/// Límite del base64 recibido desde el WebView (~3 MB).
pub const MAX_PCM_BASE64_BYTES: usize = 3 * 1024 * 1024;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SHORT_AUDIO_MS: u64 = 800;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const QUIET_RMS: f32 = 0.02;

#[derive(Debug, Deserialize)]
pub struct TranscribeAudioPayload {
    pub pcm_base64: String,
    pub sample_rate: u32,
}

#[derive(Debug, Serialize)]
pub struct TranscribeAudioDto {
    pub text: String,
    pub duration_ms: u64,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Debug, Deserialize)]
pub(crate) struct TranscribePluginResponse {
    pub text: String,
    #[serde(rename = "loadMs")]
    pub load_ms: u64,
    #[serde(rename = "decodeMs")]
    pub decode_ms: u64,
}

#[cfg(target_os = "android")]
pub struct SttHandle(pub tauri::plugin::PluginHandle<Wry>);

/// Registra el plugin Android `SttPlugin` y el estado del gestor de modelos.
pub fn init() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("soma-stt")
        .setup(|app, api| {
            let dir = app.path().app_data_dir()?;
            let root = models_root(&dir);
            std::fs::create_dir_all(&root)?;
            let log = calorias_core::adapters::sqlite::MealLog::open(dir.join("soma.db"))?;
            app.manage(ModelsState::new(root, log));
            #[cfg(target_os = "android")]
            {
                let handle = api
                    .register_android_plugin("com.soma.calorias", "SttPlugin")
                    .map_err(|err| {
                        Box::new(std::io::Error::other(err.to_string()))
                            as Box<dyn std::error::Error>
                    })?;
                app.manage(SttHandle(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = api;
            Ok(())
        })
        .build()
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn audio_is_short_or_quiet(samples: &[f32]) -> bool {
    if samples.is_empty() {
        return true;
    }
    let duration_ms = (samples.len() as u64 * 1_000) / u64::from(soma_stt::TARGET_SAMPLE_RATE);
    if duration_ms < SHORT_AUDIO_MS {
        return true;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    let rms = (sum_sq / samples.len() as f32).sqrt();
    rms < QUIET_RMS
}

/// Posprocesa la salida cruda del motor y descarta ecos de la pista cuando el
/// audio es corto o casi silencio.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn finalize_transcript(raw: &str, samples: &[f32]) -> Result<String, String> {
    let processed = soma_stt::postprocess_engine_text(raw);
    if processed.is_empty()
        || soma_stt::echo_should_be_discarded(&processed, audio_is_short_or_quiet(samples))
    {
        return Err(soma_stt::SttError::Silence.to_string());
    }
    Ok(processed)
}

fn decode_audio(payload: &TranscribeAudioPayload) -> Result<soma_stt::PreparedAudio, String> {
    if payload.pcm_base64.len() > MAX_PCM_BASE64_BYTES {
        return Err("El audio es demasiado grande para dictarlo.".to_string());
    }
    let pcm = base64::engine::general_purpose::STANDARD
        .decode(payload.pcm_base64.trim())
        .map_err(|_| "No pude leer el audio.".to_string())?;
    soma_stt::prepare_audio(&pcm, payload.sample_rate).map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn cancel_transcription(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "android")]
    if let Some(handle) = app.try_state::<SttHandle>() {
        let _: Result<serde_json::Value, _> =
            handle.0.run_mobile_plugin_async("cancel", serde_json::json!({})).await;
    }
    let _ = &app;
    Ok(())
}

#[tauri::command]
pub async fn transcribe_audio(
    app: AppHandle,
    payload: TranscribeAudioPayload,
) -> Result<TranscribeAudioDto, String> {
    let prepared = decode_audio(&payload)?;
    let Some(state) = app.try_state::<ModelsState>() else {
        return Err(NO_MODEL_ERROR.to_string());
    };
    let spec = {
        let log = state
            .log
            .lock()
            .map_err(|_| "No pude acceder al registro local.".to_string())?;
        state.store.selected_installed(&log)?
    };
    let Some(spec) = spec else {
        return Err(NO_MODEL_ERROR.to_string());
    };

    #[cfg(not(target_os = "android"))]
    {
        let _ = (spec, prepared);
        Err(PLATFORM_ERROR.to_string())
    }

    #[cfg(target_os = "android")]
    {
        let pcm_bytes = soma_stt::f32_to_pcm_le(&prepared.samples);
        let pcm_base64 = base64::engine::general_purpose::STANDARD.encode(pcm_bytes);
        let model_dir = state.store.model_dir(spec.id);
        let response = plugin_transcribe(&app, spec, &model_dir, &pcm_base64).await?;
        let text = finalize_transcript(&response.text, &prepared.samples)?;
        Ok(TranscribeAudioDto {
            text,
            duration_ms: prepared.duration_ms,
        })
    }
}

#[tauri::command]
pub async fn release_stt_model(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "android")]
    if let Some(handle) = app.try_state::<SttHandle>() {
        let _: Result<serde_json::Value, _> =
            handle.0.run_mobile_plugin_async("unload", serde_json::json!({})).await;
    }
    let _ = &app;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::catalog_spec;

    #[test]
    fn constants_are_exact() {
        assert_eq!(
            PLATFORM_ERROR,
            "El dictado local solo está disponible en Android."
        );
        assert_eq!(
            NO_MODEL_ERROR,
            "Aún no hay un modelo de voz instalado. Descárgalo en Ajustes."
        );
        assert_eq!(MAX_PCM_BASE64_BYTES, 3 * 1024 * 1024);
        assert!(catalog_spec(crate::models::RECOMMENDED_MODEL_ID).is_some());
    }

    #[test]
    fn reject_audio_decoding_errors() {
        let payload = TranscribeAudioPayload {
            pcm_base64: "no-es-base64!!".into(),
            sample_rate: 16_000,
        };
        assert_eq!(decode_audio(&payload).unwrap_err(), "No pude leer el audio.");
        let too_big = TranscribeAudioPayload {
            pcm_base64: "A".repeat(MAX_PCM_BASE64_BYTES + 1),
            sample_rate: 16_000,
        };
        assert_eq!(
            decode_audio(&too_big).unwrap_err(),
            "El audio es demasiado grande para dictarlo."
        );
    }

    #[test]
    fn finalize_transcript_strips_marker_and_collapses_repetition() {
        let samples = vec![0.2_f32; 16_000];
        assert_eq!(
            finalize_transcript("\u{2581}100 gramos de avena", &samples).unwrap(),
            "100 Gramos de avena"
        );
        let repeated = "hola amigo hola amigo hola amigo";
        assert_eq!(
            finalize_transcript(repeated, &samples).unwrap(),
            "Hola amigo"
        );
    }

    #[test]
    fn finalize_transcript_discards_prompt_echo_on_short_audio() {
        let prompt = soma_stt::initial_prompt();
        let raw = format!("\u{2581}{prompt}");
        let short = vec![0.2_f32; 4_000];
        assert_eq!(
            finalize_transcript(&raw, &short).unwrap_err(),
            "No se escuchó nada."
        );
        let long = vec![0.2_f32; 16_000 * 3];
        assert!(finalize_transcript(&raw, &long).is_ok());
        let normal = finalize_transcript("salí a caminar por el parque", &short).unwrap();
        assert_eq!(normal, "Salí a caminar por el parque");
        assert_eq!(
            finalize_transcript("   ", &long).unwrap_err(),
            "No se escuchó nada."
        );
    }

    #[test]
    fn short_or_quiet_detection() {
        assert!(audio_is_short_or_quiet(&[]));
        assert!(audio_is_short_or_quiet(&vec![0.5; 4_000]));
        assert!(audio_is_short_or_quiet(&vec![0.001; 16_000]));
        assert!(!audio_is_short_or_quiet(&vec![0.5; 16_000]));
    }
}
