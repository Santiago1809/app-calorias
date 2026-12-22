# Dictado local (sherpa-onnx)

El dictado usa **sherpa-onnx** en el teléfono (plugin Kotlin `SttPlugin`) y
**no incluye ningún modelo en el APK**. Los modelos se descargan desde la app
(Ajustes > Dictado de voz, tarea T42) y se guardan en `models/<id>/` dentro de
los datos de la app.

## Catálogo y descarga

- Catálogo fijo en `src-tauri/src/models.rs`: Moonshine base español cuantizado
  (recomendado, ~50 MB), Whisper small int8 (~640 MB) y Parakeet TDT 0.6b v3
  int8 (experimental y pesado, ~488 MB).
- Rust descarga el `.tar.bz2` por HTTPS (solo `github.com` y sus hosts de
  descarga de GitHub), con `Range` para reanudar, progreso por el evento
  `stt-model-progress`, cancelación, comprobación de espacio libre, sha256 del
  paquete y de cada archivo, extracción segura (sin rutas absolutas, `..` ni
  enlaces) y finalización atómica.
- El modelo elegido se guarda en la tabla de ajustes (`stt.model`).

## Comandos Tauri

- `transcribe_audio({pcm_base64, sample_rate}) -> {text, duration_ms}` (contrato existente de la UI).
- `cancel_transcription()`.
- `release_stt_model()`.
- `stt_models_list()` -> lista de modelos con estado `not_installed`, `downloading` (con `progress`) o `installed`.
- `stt_model_download({id})`, `stt_model_cancel_download({id})`.
- `stt_model_delete({id})`, `stt_model_select({id})`.
- `stt_model_test({id, pcm_base64}) -> {text, load_ms, decode_ms, audio_ms}`.

Si no hay modelo instalado, `transcribe_audio` devuelve
`Aún no hay un modelo de voz instalado. Descárgalo en Ajustes.`

## Librerías nativas

`scripts/fetch-sherpa-libs.sh` descarga y verifica (sha256 fijado) sherpa-onnx
v2.0.4: `libonnxruntime.so` y `libsherpa-onnx-jni.so` para `arm64-v8a` en
`src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a/`, y
`sherpa-onnx-jvm-2.0.4.jar` en `src-tauri/gen/android/app/libs/`. Esas rutas
están en `.gitignore`; `scripts/publish-release.sh` llama al script antes de
compilar. El dictado sigue apagado en la UI (`dictation`) y sin permiso de
micrófono en el manifiesto en esta tarea.
