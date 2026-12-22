//! Gestor de modelos de voz descargables (sherpa-onnx, en el dispositivo).
//! El APK no empaqueta ningún modelo: Rust descarga, verifica sha256, extrae con
//! seguridad y guarda bajo `models/<id>/`; Kotlin solo hace la inferencia.

use std::ffi::CString;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use base64::Engine as _;
use calorias_core::adapters::sqlite::MealLog;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, State};
#[cfg(target_os = "android")]
use tauri::Manager;
use tokio::io::AsyncWriteExt;

#[cfg(target_os = "android")]
use crate::stt::{SttHandle, TranscribePluginResponse};

pub const SELECTED_MODEL_KEY: &str = "stt.model";
pub const RECOMMENDED_MODEL_ID: &str = "moonshine-base-es-q";
const MAX_PCM_BASE64_BYTES: usize = 3 * 1024 * 1024;
const MAX_EXTRACT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_TAR_ENTRIES: usize = 256;
const EXTRA_FREE_SPACE_BYTES: u64 = 32 * 1024 * 1024;
const ALLOWED_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

const DOWNLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_READ_TIMEOUT: Duration = Duration::from_secs(30);

const DOWNLOAD_CANCELLED_ERROR: &str = "Se canceló la descarga.";
const DOWNLOAD_BUSY_ERROR: &str = "Ya hay una descarga en curso.";
const DOWNLOAD_CONNECT_ERROR: &str =
    "No pude conectar para descargar el modelo de voz. Revisa tu conexión.";
const DOWNLOAD_INTERRUPTED_ERROR: &str =
    "La descarga se cortó o dejó de recibir datos. Revisa tu conexión e inténtalo de nuevo.";
const DOWNLOAD_HTTP_ERROR: &str =
    "El servidor del modelo de voz respondió con un error. Inténtalo de nuevo más tarde.";
const DOWNLOAD_SAVE_ERROR: &str =
    "No pude guardar el modelo de voz. Revisa el espacio libre del dispositivo.";
const DOWNLOAD_MISMATCH_ERROR: &str =
    "El modelo descargado no coincide con lo publicado. Inténtalo de nuevo.";
const NO_SPACE_ERROR: &str =
    "No hay suficiente espacio libre para descargar el modelo de voz.";
const INVALID_ARCHIVE_ERROR: &str = "El archivo del modelo de voz no es válido.";
const INVALID_MODEL_ERROR: &str = "El modelo de voz elegido no existe.";
const NOT_INSTALLED_ERROR: &str = "El modelo de voz no está descargado.";
const DELETE_WHILE_DOWNLOADING_ERROR: &str =
    "No puedo borrar un modelo mientras se está descargando.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineType {
    Moonshine,
    Whisper,
    Transducer,
}

impl EngineType {
    pub fn as_str(self) -> &'static str {
        match self {
            EngineType::Moonshine => "moonshine",
            EngineType::Whisper => "whisper",
            EngineType::Transducer => "transducer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    pub name: &'static str,
    pub sha256: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub language: &'static str,
    pub size_bytes: u64,
    pub url: &'static str,
    pub sha256: &'static str,
    pub engine: EngineType,
    pub files: &'static [ModelFile],
    pub recommended: bool,
    pub experimental: bool,
}

const MOONSHINE_FILES: &[ModelFile] = &[
    ModelFile {
        name: "encoder_model.ort",
        sha256: "331aafa2fc7f7e55ba28376eef08eaf919ae105bb719cd64ba6875505dca72b3",
    },
    ModelFile {
        name: "decoder_model_merged.ort",
        sha256: "8e6513ad66a3a71ca86824746a09051eeb60468940eaf8201ce758e8919e2b5d",
    },
    ModelFile {
        name: "tokens.txt",
        sha256: "c6e35883ba038f70ceea8b4a21cf79742adbda7e6730cbff27460857e0667a02",
    },
];

const WHISPER_SMALL_FILES: &[ModelFile] = &[
    ModelFile {
        name: "small-encoder.int8.onnx",
        sha256: "4cbe7b22fa9026b843b60a68640c747de05bafb1a11b57edc0e66c232d9f33a9",
    },
    ModelFile {
        name: "small-decoder.int8.onnx",
        sha256: "acad50b5c782696e91b55914cc5ab4f756f1532f76e22aa6fc615f39fb69a8ee",
    },
    ModelFile {
        name: "small-tokens.txt",
        sha256: "b34b360dbb493e781e479794586d661700670d65564001f23024971d1f2fa126",
    },
];

const PARAKEET_FILES: &[ModelFile] = &[
    ModelFile {
        name: "encoder.int8.onnx",
        sha256: "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8",
    },
    ModelFile {
        name: "decoder.int8.onnx",
        sha256: "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5",
    },
    ModelFile {
        name: "joiner.int8.onnx",
        sha256: "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98",
    },
    ModelFile {
        name: "tokens.txt",
        sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
    },
];

pub const CATALOG: &[ModelSpec] = &[
    ModelSpec {
        id: RECOMMENDED_MODEL_ID,
        name: "Moonshine base (español)",
        description: "Recomendado. Solo español y cuantizado (~50 MB): rápido y con muy buena exactitud en las pruebas medidas.",
        language: "es",
        size_bytes: 50_846_902,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-moonshine-base-es-quantized-2026-02-27.tar.bz2",
        sha256: "850c3dcc5dfccc8b1feb10bb221b11d6039b6f5c626241729f46863771016383",
        engine: EngineType::Moonshine,
        files: MOONSHINE_FILES,
        recommended: true,
        experimental: false,
    },
    ModelSpec {
        id: "whisper-small-int8",
        name: "Whisper small (int8)",
        description: "Multilingüe y más pesado (~640 MB): buena exactitud, pero tarda más y ocupa bastante más memoria.",
        language: "es",
        size_bytes: 639_387_718,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-whisper-small.tar.bz2",
        sha256: "486a46afbb7ba798507190ffe02fea2dd726049af212e774537efac6afb210a6",
        engine: EngineType::Whisper,
        files: WHISPER_SMALL_FILES,
        recommended: false,
        experimental: false,
    },
    ModelSpec {
        id: "parakeet-tdt-0.6b-v3-int8",
        name: "Parakeet TDT 0.6b v3 (int8, experimental)",
        description: "Experimental y pesado (~488 MB): muy buena exactitud, pero puede no caber en la memoria del teléfono.",
        language: "es",
        size_bytes: 488_251_891,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
        sha256: "a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1",
        engine: EngineType::Transducer,
        files: PARAKEET_FILES,
        recommended: false,
        experimental: true,
    },
];

pub fn catalog_spec(id: &str) -> Option<&'static ModelSpec> {
    CATALOG.iter().find(|spec| spec.id == id)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SttModelDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub language: String,
    pub size_bytes: u64,
    pub engine_type: String,
    pub recommended: bool,
    pub experimental: bool,
    /// `not_installed` | `downloading` | `installed`
    pub state: String,
    pub progress: Option<u8>,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ModelProgressEvent {
    pub id: String,
    pub downloaded: u64,
    pub total: u64,
    pub pct: u8,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SttModelTestDto {
    pub text: String,
    pub load_ms: u64,
    pub decode_ms: u64,
    pub audio_ms: u64,
}

#[derive(Debug, Deserialize)]
pub struct ModelIdPayload {
    pub id: String,
}

#[derive(Debug, Deserialize)]
pub struct ModelTestPayload {
    pub id: String,
    pub pcm_base64: String,
}

struct ActiveDownload {
    id: String,
    cancel: Arc<AtomicBool>,
    downloaded: u64,
    total: u64,
}

static ACTIVE_DOWNLOAD: StdMutex<Option<ActiveDownload>> = StdMutex::new(None);

pub fn begin_download(id: &str) -> Result<Arc<AtomicBool>, String> {
    let mut guard = ACTIVE_DOWNLOAD
        .lock()
        .map_err(|_| DOWNLOAD_BUSY_ERROR.to_string())?;
    if guard.is_some() {
        return Err(DOWNLOAD_BUSY_ERROR.to_string());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *guard = Some(ActiveDownload {
        id: id.to_string(),
        cancel: Arc::clone(&cancel),
        downloaded: 0,
        total: 0,
    });
    Ok(cancel)
}

pub fn update_download_progress(id: &str, downloaded: u64, total: u64) {
    if let Ok(mut guard) = ACTIVE_DOWNLOAD.lock()
        && let Some(active) = guard.as_mut()
        && active.id == id
    {
        active.downloaded = downloaded;
        active.total = total;
    }
}

pub fn end_download(id: &str) {
    if let Ok(mut guard) = ACTIVE_DOWNLOAD.lock()
        && guard.as_ref().is_some_and(|active| active.id == id)
    {
        *guard = None;
    }
}

pub fn cancel_download(id: &str) -> bool {
    if let Ok(guard) = ACTIVE_DOWNLOAD.lock()
        && let Some(active) = guard.as_ref()
        && active.id == id
    {
        active.cancel.store(true, Ordering::Relaxed);
        return true;
    }
    false
}

fn active_download_snapshot() -> Option<(String, u64, u64)> {
    ACTIVE_DOWNLOAD.lock().ok().and_then(|guard| {
        guard
            .as_ref()
            .map(|active| (active.id.clone(), active.downloaded, active.total))
    })
}

pub fn models_root(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("models")
}

pub struct ModelStore {
    root: PathBuf,
}

impl ModelStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn model_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    fn partial_dir(&self) -> PathBuf {
        self.root.join(".partial")
    }

    fn partial_tar(&self, id: &str) -> PathBuf {
        self.partial_dir().join(format!("{id}.tar.partial"))
    }

    fn staging_dir(&self, id: &str) -> PathBuf {
        self.partial_dir().join(format!("{id}.extract"))
    }

    pub fn is_installed(&self, spec: &ModelSpec) -> bool {
        let dir = self.model_dir(spec.id);
        dir.is_dir() && spec.files.iter().all(|file| dir.join(file.name).is_file())
    }

    pub fn list(&self, log: &MealLog) -> Result<Vec<SttModelDto>, String> {
        let selected = selected_model_id(log)?;
        let active = active_download_snapshot();
        Ok(CATALOG
            .iter()
            .map(|spec| {
                let installed = self.is_installed(spec);
                let (state, progress) = if installed {
                    ("installed".to_string(), None)
                } else if let Some((id, downloaded, total)) = active.as_ref()
                    && id == spec.id
                {
                    ("downloading".to_string(), Some(download_pct(*downloaded, *total)))
                } else {
                    ("not_installed".to_string(), None)
                };
                SttModelDto {
                    id: spec.id.to_string(),
                    name: spec.name.to_string(),
                    description: spec.description.to_string(),
                    language: spec.language.to_string(),
                    size_bytes: spec.size_bytes,
                    engine_type: spec.engine.as_str().to_string(),
                    recommended: spec.recommended,
                    experimental: spec.experimental,
                    state,
                    progress,
                    selected: installed && selected.as_deref() == Some(spec.id),
                }
            })
            .collect())
    }

    pub fn select_model(&self, id: &str, log: &mut MealLog) -> Result<(), String> {
        let spec = catalog_spec(id).ok_or_else(|| INVALID_MODEL_ERROR.to_string())?;
        if !self.is_installed(spec) {
            return Err(NOT_INSTALLED_ERROR.to_string());
        }
        log.set_setting(SELECTED_MODEL_KEY, id)
            .map_err(|err| format!("No pude guardar el modelo de voz elegido: {err}"))
    }

    pub fn delete_model(&self, id: &str, log: &mut MealLog) -> Result<(), String> {
        let spec = catalog_spec(id).ok_or_else(|| INVALID_MODEL_ERROR.to_string())?;
        if active_download_snapshot().is_some_and(|(active_id, _, _)| active_id == id) {
            return Err(DELETE_WHILE_DOWNLOADING_ERROR.to_string());
        }
        let dir = self.model_dir(spec.id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)
                .map_err(|err| format!("No pude borrar el modelo de voz: {err}"))?;
        }
        let _ = std::fs::remove_file(self.partial_tar(id));
        let _ = std::fs::remove_dir_all(self.staging_dir(id));
        if selected_model_id(log)?.as_deref() == Some(id) {
            log.set_setting(SELECTED_MODEL_KEY, "")
                .map_err(|err| format!("No pude actualizar el modelo de voz elegido: {err}"))?;
        }
        Ok(())
    }

    /// Devuelve el modelo seleccionado solo si sigue instalado.
    pub fn selected_installed(&self, log: &MealLog) -> Result<Option<&'static ModelSpec>, String> {
        let Some(id) = selected_model_id(log)? else {
            return Ok(None);
        };
        let Some(spec) = catalog_spec(&id) else {
            return Ok(None);
        };
        if self.is_installed(spec) {
            Ok(Some(spec))
        } else {
            Ok(None)
        }
    }
}

pub fn selected_model_id(log: &MealLog) -> Result<Option<String>, String> {
    let value = log
        .get_setting(SELECTED_MODEL_KEY)
        .map_err(|err| format!("No pude leer el modelo de voz elegido: {err}"))?;
    Ok(value.filter(|id| !id.trim().is_empty()))
}

pub struct ModelsState {
    pub store: ModelStore,
    pub log: StdMutex<MealLog>,
}

impl ModelsState {
    pub fn new(root: impl Into<PathBuf>, log: MealLog) -> Self {
        Self {
            store: ModelStore::new(root),
            log: StdMutex::new(log),
        }
    }
}

pub fn models_available_bytes(path: &Path) -> u64 {
    let Ok(c_path) = CString::new(path.to_string_lossy().as_bytes()) else {
        return 0;
    };
    // SAFETY: c_path es una cadena C válida; statvfs solo escribe en la estructura local.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::statvfs(c_path.as_ptr(), &mut stats) };
    if result != 0 {
        return 0;
    }
    (stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64)
}

fn download_pct(downloaded: u64, total: u64) -> u8 {
    downloaded
        .saturating_mul(100)
        .checked_div(total)
        .unwrap_or(0)
        .min(100) as u8
}

pub fn required_free_bytes(size_bytes: u64) -> u64 {
    size_bytes
        .saturating_add(size_bytes / 2)
        .saturating_add(EXTRA_FREE_SPACE_BYTES)
}

pub fn check_free_space(available_bytes: u64, required_bytes: u64) -> Result<(), String> {
    if available_bytes < required_bytes {
        Err(NO_SPACE_ERROR.to_string())
    } else {
        Ok(())
    }
}

pub fn is_allowed_host(host: Option<&str>, allow_local_http: bool) -> bool {
    let Some(host) = host else {
        return false;
    };
    if ALLOWED_HOSTS.contains(&host) {
        return true;
    }
    allow_local_http && host == "127.0.0.1"
}

pub fn validate_model_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("El enlace del modelo de voz no es válido.".to_string());
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '@' || c == '\\') {
        return Err("El enlace del modelo de voz no es válido.".to_string());
    }
    let rest = &url["https://".len()..];
    let host = rest.split('/').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or(host);
    if !is_allowed_host(Some(host), false) {
        return Err("El enlace del modelo de voz no es válido.".to_string());
    }
    let path = rest.split_once('/').map(|(_, p)| p).unwrap_or("");
    if path.is_empty() || path.contains("..") || path.contains('?') || path.contains('#') {
        return Err("El enlace del modelo de voz no es válido.".to_string());
    }
    Ok(())
}

fn build_download_client(allow_local_http: bool) -> Result<reqwest::Client, String> {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error(std::io::Error::other("too many redirects"));
        }
        let url = attempt.url();
        let scheme_ok = url.scheme() == "https"
            || (allow_local_http && url.scheme() == "http");
        if scheme_ok && is_allowed_host(url.host_str(), allow_local_http) {
            attempt.follow()
        } else {
            attempt.error(std::io::Error::other("redirect not allowed"))
        }
    });
    calorias_core::http::client_builder()
        .connect_timeout(DOWNLOAD_CONNECT_TIMEOUT)
        .read_timeout(DOWNLOAD_READ_TIMEOUT)
        .redirect(policy)
        .user_agent(format!("soma-models/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| DOWNLOAD_CONNECT_ERROR.to_string())
}

fn hex_digest(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_digest(&hasher.finalize()))
}

fn validate_archive_path(path: &Path) -> Result<(), String> {
    if path.is_absolute() {
        return Err(INVALID_ARCHIVE_ERROR.to_string());
    }
    for component in path.components() {
        match component {
            Component::Normal(_) => {}
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(INVALID_ARCHIVE_ERROR.to_string());
            }
        }
    }
    Ok(())
}

fn extract_tar_bz2(
    archive_path: &Path,
    spec: &ModelSpec,
    dest: &Path,
) -> Result<(), String> {
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    }
    std::fs::create_dir_all(dest).map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    let file = std::fs::File::open(archive_path).map_err(|_| INVALID_ARCHIVE_ERROR.to_string())?;
    let decoder = bzip2::read::BzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|_| INVALID_ARCHIVE_ERROR.to_string())?;
    let mut count = 0usize;
    let mut written_total = 0u64;
    for entry in entries {
        let mut entry = entry.map_err(|_| INVALID_ARCHIVE_ERROR.to_string())?;
        count += 1;
        if count > MAX_TAR_ENTRIES {
            return Err(INVALID_ARCHIVE_ERROR.to_string());
        }
        let entry_path = entry
            .path()
            .map_err(|_| INVALID_ARCHIVE_ERROR.to_string())?
            .into_owned();
        validate_archive_path(&entry_path)?;
        let entry_type = entry.header().entry_type();
        if entry_type.is_dir() {
            continue;
        }
        if !entry_type.is_file() {
            // Enlaces simbólicos, duros, dispositivos, etc. se rechazan.
            return Err(INVALID_ARCHIVE_ERROR.to_string());
        }
        let size = entry.size();
        if size > MAX_EXTRACT_BYTES || written_total.saturating_add(size) > MAX_EXTRACT_BYTES {
            return Err(INVALID_ARCHIVE_ERROR.to_string());
        }
        let Some(file_name) = entry_path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !spec.files.iter().any(|expected| expected.name == file_name) {
            continue;
        }
        let target = dest.join(file_name);
        let mut output = std::fs::File::create(&target)
            .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
        let copied = std::io::copy(&mut entry.by_ref().take(size.saturating_add(1)), &mut output)
            .map_err(|_| INVALID_ARCHIVE_ERROR.to_string())?;
        if copied != size {
            return Err(INVALID_ARCHIVE_ERROR.to_string());
        }
        written_total = written_total.saturating_add(copied);
    }
    for expected in spec.files {
        let path = dest.join(expected.name);
        if !path.is_file() {
            return Err(INVALID_ARCHIVE_ERROR.to_string());
        }
        let actual = sha256_file(&path)?;
        if actual != expected.sha256 {
            return Err(DOWNLOAD_MISMATCH_ERROR.to_string());
        }
    }
    Ok(())
}

pub struct InstallOptions {
    pub allow_local_http: bool,
    pub free_space_override: Option<u64>,
}

/// Descarga, verifica y extrae un modelo. En tests se usa `url` local y
/// `free_space_override`; en la app se valida la URL HTTPS y se mide el disco.
pub async fn install_model(
    store: &ModelStore,
    spec: &ModelSpec,
    url: &str,
    options: &InstallOptions,
    cancel: Arc<AtomicBool>,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    if !options.allow_local_http {
        validate_model_url(url)?;
    }
    std::fs::create_dir_all(&store.root).map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    if store.is_installed(spec) {
        return Ok(());
    }
    let available = options
        .free_space_override
        .unwrap_or_else(|| models_available_bytes(&store.root));
    check_free_space(available, required_free_bytes(spec.size_bytes))?;

    let partial_dir = store.partial_dir();
    std::fs::create_dir_all(&partial_dir).map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    let partial = store.partial_tar(spec.id);

    if let Ok(meta) = std::fs::metadata(&partial) {
        let len = meta.len();
        if len > spec.size_bytes {
            let _ = std::fs::remove_file(&partial);
        } else if len == spec.size_bytes {
            let existing_sha = {
                let path = partial.clone();
                tokio::task::spawn_blocking(move || sha256_file(&path))
                    .await
                    .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())??
            };
            if existing_sha == spec.sha256 {
                return finalize_download(store, spec, &partial, cancel).await;
            }
            let _ = std::fs::remove_file(&partial);
        }
    }

    let start = std::fs::metadata(&partial).map(|meta| meta.len()).unwrap_or(0);
    if cancel.load(Ordering::Relaxed) {
        return Err(DOWNLOAD_CANCELLED_ERROR.to_string());
    }
    let client = build_download_client(options.allow_local_http)?;
    let mut request = client.get(url);
    if start > 0 {
        request = request.header(
            reqwest::header::RANGE,
            format!("bytes={start}-"),
        );
    }
    let response = request.send().await.map_err(|err| {
        if err.is_connect() {
            DOWNLOAD_CONNECT_ERROR.to_string()
        } else {
            DOWNLOAD_INTERRUPTED_ERROR.to_string()
        }
    })?;
    let status = response.status();
    let append = if status == reqwest::StatusCode::PARTIAL_CONTENT {
        true
    } else if status.is_success() {
        false
    } else {
        return Err(DOWNLOAD_HTTP_ERROR.to_string());
    };
    if append
        && start > 0
        && let Some(range) = response.headers().get(reqwest::header::CONTENT_RANGE)
    {
        let range = range.to_str().unwrap_or("");
        let expected_prefix = format!("bytes {start}-");
        if !range.starts_with(&expected_prefix) {
            return Err(DOWNLOAD_MISMATCH_ERROR.to_string());
        }
    }
    let mut downloaded = if append { start } else { 0u64 };
    if !append && partial.exists() {
        let _ = std::fs::remove_file(&partial);
    }
    let mut file = if append {
        tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&partial)
            .await
            .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?
    } else {
        tokio::fs::File::create(&partial)
            .await
            .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?
    };
    let mut last_pct = download_pct(downloaded, spec.size_bytes);
    on_progress(downloaded, spec.size_bytes);
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            return Err(DOWNLOAD_CANCELLED_ERROR.to_string());
        }
        let chunk = chunk.map_err(|err| {
            if err.is_connect() {
                DOWNLOAD_CONNECT_ERROR.to_string()
            } else {
                DOWNLOAD_INTERRUPTED_ERROR.to_string()
            }
        })?;
        if downloaded.saturating_add(chunk.len() as u64) > spec.size_bytes {
            drop(file);
            let _ = std::fs::remove_file(&partial);
            return Err(DOWNLOAD_MISMATCH_ERROR.to_string());
        }
        downloaded += chunk.len() as u64;
        file.write_all(&chunk)
            .await
            .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
        let pct = download_pct(downloaded, spec.size_bytes);
        if pct != last_pct {
            last_pct = pct;
            on_progress(downloaded, spec.size_bytes);
        }
    }
    file.flush()
        .await
        .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    drop(file);
    if cancel.load(Ordering::Relaxed) {
        return Err(DOWNLOAD_CANCELLED_ERROR.to_string());
    }
    if downloaded < spec.size_bytes {
        return Err(DOWNLOAD_INTERRUPTED_ERROR.to_string());
    }
    if downloaded != spec.size_bytes {
        let _ = std::fs::remove_file(&partial);
        return Err(DOWNLOAD_MISMATCH_ERROR.to_string());
    }
    let verify_path = partial.clone();
    let expected_sha = spec.sha256.to_string();
    let actual_sha = tokio::task::spawn_blocking(move || sha256_file(&verify_path))
        .await
        .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())??;
    if actual_sha != expected_sha {
        let _ = std::fs::remove_file(&partial);
        return Err(DOWNLOAD_MISMATCH_ERROR.to_string());
    }
    on_progress(downloaded, spec.size_bytes);
    finalize_download(store, spec, &partial, cancel).await
}

async fn finalize_download(
    store: &ModelStore,
    spec: &ModelSpec,
    partial: &Path,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    let staging = store.staging_dir(spec.id);
    let archive = partial.to_path_buf();
    let dest = staging.clone();
    let spec_copy = *spec;
    tokio::task::spawn_blocking(move || extract_tar_bz2(&archive, &spec_copy, &dest))
        .await
        .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())??;
    if cancel.load(Ordering::Relaxed) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(DOWNLOAD_CANCELLED_ERROR.to_string());
    }
    let final_dir = store.model_dir(spec.id);
    if final_dir.exists() {
        std::fs::remove_dir_all(&final_dir).map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    }
    std::fs::rename(&staging, &final_dir).map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    let _ = std::fs::remove_file(partial);
    Ok(())
}

fn lock_log(state: &ModelsState) -> Result<std::sync::MutexGuard<'_, MealLog>, String> {
    state
        .log
        .lock()
        .map_err(|_| "No pude acceder al registro local.".to_string())
}

#[tauri::command]
pub fn stt_models_list(state: State<'_, ModelsState>) -> Result<Vec<SttModelDto>, String> {
    let log = lock_log(&state)?;
    state.store.list(&log)
}

#[tauri::command]
pub async fn stt_model_download(
    app: AppHandle,
    state: State<'_, ModelsState>,
    payload: ModelIdPayload,
) -> Result<(), String> {
    let spec = catalog_spec(&payload.id).ok_or_else(|| INVALID_MODEL_ERROR.to_string())?;
    if state.store.is_installed(spec) {
        return Ok(());
    }
    validate_model_url(spec.url)?;
    let cancel = begin_download(spec.id)?;
    let store = ModelStore::new(state.store.root());
    let id = spec.id.to_string();
    let result = {
        let app_for_progress = app.clone();
        let id_for_progress = id.clone();
        let options = InstallOptions {
            allow_local_http: false,
            free_space_override: None,
        };
        install_model(
            &store,
            spec,
            spec.url,
            &options,
            cancel,
            move |downloaded, total| {
                update_download_progress(&id_for_progress, downloaded, total);
                let pct = download_pct(downloaded, total);
                let _ = app_for_progress.emit(
                    "stt-model-progress",
                    ModelProgressEvent {
                        id: id_for_progress.clone(),
                        downloaded,
                        total,
                        pct,
                    },
                );
            },
        )
        .await
    };
    end_download(&id);
    result
}

#[tauri::command]
pub fn stt_model_cancel_download(payload: ModelIdPayload) -> Result<(), String> {
    if catalog_spec(&payload.id).is_none() {
        return Err(INVALID_MODEL_ERROR.to_string());
    }
    cancel_download(&payload.id);
    Ok(())
}

#[tauri::command]
pub fn stt_model_delete(
    state: State<'_, ModelsState>,
    payload: ModelIdPayload,
) -> Result<(), String> {
    let mut log = lock_log(&state)?;
    state.store.delete_model(&payload.id, &mut log)
}

#[tauri::command]
pub fn stt_model_select(
    state: State<'_, ModelsState>,
    payload: ModelIdPayload,
) -> Result<(), String> {
    let mut log = lock_log(&state)?;
    state.store.select_model(&payload.id, &mut log)
}

#[cfg(target_os = "android")]
pub(crate) async fn plugin_transcribe(
    app: &AppHandle,
    model: &ModelSpec,
    model_dir: &Path,
    pcm_base64: &str,
) -> Result<TranscribePluginResponse, String> {
    let handle = app
        .try_state::<SttHandle>()
        .ok_or_else(|| "No pude preparar el dictado en el teléfono.".to_string())?;
    let dir = model_dir.to_string_lossy().to_string();
    #[derive(Deserialize)]
    struct LoadPluginResponse {
        #[serde(rename = "loadMs")]
        load_ms: u64,
    }
    let loaded: LoadPluginResponse = handle
        .0
        .run_mobile_plugin_async(
            "load",
            serde_json::json!({ "modelDir": dir, "engineType": model.engine.as_str() }),
        )
        .await
        .map_err(|_| "No pude cargar el modelo de voz en el teléfono.".to_string())?;
    let mut response: TranscribePluginResponse = handle
        .0
        .run_mobile_plugin_async(
            "transcribe",
            serde_json::json!({ "pcmBase64": pcm_base64 }),
        )
        .await
        .map_err(|err| {
            let message = err.to_string();
            if message.trim().is_empty() {
                "No pude transcribir el audio.".to_string()
            } else {
                message
            }
        })?;
    response.load_ms = loaded.load_ms;
    Ok(response)
}

#[tauri::command]
pub async fn stt_model_test(
    app: AppHandle,
    state: State<'_, ModelsState>,
    payload: ModelTestPayload,
) -> Result<SttModelTestDto, String> {
    let spec = catalog_spec(&payload.id).ok_or_else(|| INVALID_MODEL_ERROR.to_string())?;
    if !state.store.is_installed(spec) {
        return Err(NOT_INSTALLED_ERROR.to_string());
    }
    if payload.pcm_base64.len() > MAX_PCM_BASE64_BYTES {
        return Err("El audio es demasiado grande para dictarlo.".to_string());
    }
    let pcm = base64::engine::general_purpose::STANDARD
        .decode(payload.pcm_base64.trim())
        .map_err(|_| "No pude leer el audio.".to_string())?;
    let prepared = soma_stt::prepare_audio(&pcm, 16_000).map_err(|err| err.to_string())?;
    #[cfg(not(target_os = "android"))]
    {
        let _ = (&app, &prepared, spec);
        Err(crate::stt::PLATFORM_ERROR.to_string())
    }
    #[cfg(target_os = "android")]
    {
        let pcm_bytes = soma_stt::f32_to_pcm_le(&prepared.samples);
        let pcm_base64 = base64::engine::general_purpose::STANDARD.encode(pcm_bytes);
        let model_dir = state.store.model_dir(spec.id);
        let response = plugin_transcribe(&app, spec, &model_dir, &pcm_base64).await?;
        let text = crate::stt::finalize_transcript(&response.text, &prepared.samples)?;
        Ok(SttModelTestDto {
            text,
            load_ms: response.load_ms,
            decode_ms: response.decode_ms,
            audio_ms: prepared.duration_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener, TcpStream};
    use std::time::SystemTime;

    static TEMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// The active download is process-wide: tests that touch it must not overlap.
    fn download_state_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: StdMutex<()> = StdMutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let nanos = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "soma-models-test-{}-{nanos}-{seq}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        hex_digest(&Sha256::digest(bytes))
    }

    fn build_tar_bz2(entries: &[(&str, &[u8], u8)]) -> Vec<u8> {
        let mut tar_bytes = Vec::new();
        for (name, data, typeflag) in entries {
            let mut header = [0u8; 512];
            let name_bytes = name.as_bytes();
            header[..name_bytes.len()].copy_from_slice(name_bytes);
            let mode = b"0000644\0";
            header[100..108].copy_from_slice(mode);
            let uid = b"0000000\0";
            header[108..116].copy_from_slice(uid);
            header[116..124].copy_from_slice(uid);
            let size = format!("{:011o}\0", data.len());
            header[124..136].copy_from_slice(size.as_bytes());
            let mtime = b"00000000000\0";
            header[136..148].copy_from_slice(mtime);
            header[156] = *typeflag;
            header[148..156].fill(b' ');
            for b in header[148..156].iter_mut() {
                *b = b' ';
            }
            let mut checksum = 0u32;
            for (i, b) in header.iter().enumerate() {
                checksum += if (148..156).contains(&i) { b' ' as u32 } else { *b as u32 };
            }
            let sum = format!("{:06o}\0 ", checksum);
            header[148..156].copy_from_slice(sum.as_bytes());
            tar_bytes.extend_from_slice(&header);
            tar_bytes.extend_from_slice(data);
            let pad = (512 - (data.len() % 512)) % 512;
            tar_bytes.extend(std::iter::repeat_n(0u8, pad));
        }
        tar_bytes.extend(std::iter::repeat_n(0u8, 1024));
        let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
        use std::io::Write as _;
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap()
    }

    fn test_spec(id: &'static str, data: &[u8], file_name: &'static str, tar: &[u8]) -> ModelSpec {
        // Los hashes por archivo son estáticos: se validan con el catálogo real en
        // otro test; aquí se usa una spec dinámica mediante Box::leak.
        let files: &'static [ModelFile] = Box::leak(Box::new([ModelFile {
            name: file_name,
            sha256: Box::leak(sha256_hex(data).into_boxed_str()),
        }]));
        ModelSpec {
            id: Box::leak(id.to_string().into_boxed_str()),
            name: "Prueba",
            description: "Prueba",
            language: "es",
            size_bytes: tar.len() as u64,
            url: "https://github.com/example/model.tar.bz2",
            sha256: Box::leak(sha256_hex(tar).into_boxed_str()),
            engine: EngineType::Moonshine,
            files,
            recommended: false,
            experimental: false,
        }
    }

    fn read_request(stream: &mut TcpStream) -> String {
        let mut raw = Vec::new();
        let mut buf = [0u8; 1024];
        while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(read) => raw.extend_from_slice(&buf[..read]),
            }
        }
        String::from_utf8_lossy(&raw).to_string()
    }

    fn finish_response(stream: &mut TcpStream) {
        let _ = stream.flush();
        let _ = stream.shutdown(Shutdown::Write);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
        let mut buf = [0u8; 256];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }

    fn serve_once<F>(handler: F) -> String
    where
        F: FnOnce(TcpStream) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                handler(stream);
            }
        });
        format!("http://{addr}/model.tar.bz2")
    }

    fn spawn_full_server(body: Vec<u8>) -> String {
        serve_once(move |mut stream| {
            read_request(&mut stream);
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(headers.as_bytes());
            let _ = stream.write_all(&body);
            finish_response(&mut stream);
        })
    }

    fn extract_bytes(spec_data: &[u8], tar: &[u8], dest: &Path) -> Result<(), String> {
        let dir = TempDir::new();
        let archive = dir.path().join("a.tar.bz2");
        std::fs::write(&archive, tar).unwrap();
        let files: &'static [ModelFile] = Box::leak(Box::new([ModelFile {
            name: "model.onnx",
            sha256: Box::leak(sha256_hex(spec_data).into_boxed_str()),
        }]));
        let spec = ModelSpec {
            id: "test",
            name: "t",
            description: "t",
            language: "es",
            size_bytes: tar.len() as u64,
            url: "https://github.com/x",
            sha256: "0",
            engine: EngineType::Moonshine,
            files,
            recommended: false,
            experimental: false,
        };
        extract_tar_bz2(&archive, &spec, dest)
    }

    #[test]
    fn catalog_invariants_and_expected_hashes() {
        let mut ids = std::collections::HashSet::new();
        for spec in CATALOG {
            assert!(ids.insert(spec.id), "id duplicado {}", spec.id);
            assert!(spec.url.starts_with("https://"), "url no https: {}", spec.id);
            validate_model_url(spec.url).unwrap();
            assert_eq!(spec.sha256.len(), 64);
            assert!(spec.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(spec.size_bytes > 0);
            assert!(!spec.files.is_empty());
            for file in spec.files {
                assert_eq!(file.sha256.len(), 64);
                assert!(file.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            }
            assert!(!spec.description.is_empty());
        }
        let recommended: Vec<_> = CATALOG.iter().filter(|s| s.recommended).collect();
        assert_eq!(recommended.len(), 1);
        assert_eq!(recommended[0].id, RECOMMENDED_MODEL_ID);
        assert_eq!(recommended[0].engine, EngineType::Moonshine);
        assert_eq!(recommended[0].size_bytes, 50_846_902);
        assert_eq!(
            recommended[0].sha256,
            "850c3dcc5dfccc8b1feb10bb221b11d6039b6f5c626241729f46863771016383"
        );
        let parakeet = catalog_spec("parakeet-tdt-0.6b-v3-int8").unwrap();
        assert!(parakeet.experimental);
    }

    #[test]
    fn validates_urls_and_hosts() {
        assert!(validate_model_url("https://github.com/a/b.tar.bz2").is_ok());
        assert!(validate_model_url("http://github.com/a/b.tar.bz2").is_err());
        assert!(validate_model_url("https://evil.example/a.tar.bz2").is_err());
        assert!(validate_model_url("https://github.com/../a.tar.bz2").is_err());
        assert!(validate_model_url("https://user@github.com/a.tar.bz2").is_err());
        assert!(!is_allowed_host(Some("evil.example"), false));
        assert!(!is_allowed_host(Some("127.0.0.1"), false));
        assert!(is_allowed_host(Some("objects.githubusercontent.com"), false));
        assert!(is_allowed_host(Some("127.0.0.1"), true));
    }

    #[test]
    fn rejects_traversal_absolute_and_symlink_tar_entries() {
        let dest = TempDir::new();
        let data = b"modelo valido";

        let tar = build_tar_bz2(&[("../evil.onnx", data, b'0'), ("model.onnx", data, b'0')]);
        assert_eq!(
            extract_bytes(data, &tar, &dest.path().join("t1")).unwrap_err(),
            INVALID_ARCHIVE_ERROR
        );

        let tar_abs = build_tar_bz2(&[("/tmp/evil.onnx", data, b'0'), ("model.onnx", data, b'0')]);
        assert_eq!(
            extract_bytes(data, &tar_abs, &dest.path().join("t2")).unwrap_err(),
            INVALID_ARCHIVE_ERROR
        );

        let tar_link = build_tar_bz2(&[("link.onnx", data, b'2'), ("model.onnx", data, b'0')]);
        assert_eq!(
            extract_bytes(data, &tar_link, &dest.path().join("t3")).unwrap_err(),
            INVALID_ARCHIVE_ERROR
        );

        // Un archivo válido se extrae y verifica.
        let good = build_tar_bz2(&[("model.onnx", data, b'0')]);
        extract_bytes(data, &good, &dest.path().join("t4")).unwrap();
        assert_eq!(
            std::fs::read(dest.path().join("t4").join("model.onnx")).unwrap(),
            data
        );
    }

    #[tokio::test]
    async fn truncated_download_resumes_with_range_and_verifies_sha() {
        let dir = TempDir::new();
        let store = ModelStore::new(dir.path().join("models"));
        let data = b"contenido del modelo";
        let tar = build_tar_bz2(&[("model.onnx", data, b'0')]);
        let spec = test_spec("resume-test", data, "model.onnx", &tar);
        let size = tar.len();
        let prefix = tar[..size / 2].to_vec();
        let prefix_for_server = prefix.clone();
        let rest = tar[size / 2..].to_vec();
        let url = serve_once(move |mut stream| {
            let request = read_request(&mut stream);
            let range_ok = request
                .to_ascii_lowercase()
                .contains(&format!("range: bytes={}-", prefix_for_server.len()));
            assert!(range_ok, "petición sin Range correcto: {request}");
            let headers = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{} \r\nConnection: close\r\n\r\n",
                rest.len(),
                prefix_for_server.len(),
                size - 1,
                size
            );
            let _ = stream.write_all(headers.as_bytes());
            let _ = stream.write_all(&rest);
            finish_response(&mut stream);
        });
        // Simula una descarga previa truncada.
        std::fs::create_dir_all(store.partial_dir()).unwrap();
        std::fs::write(store.partial_tar(spec.id), &prefix).unwrap();
        let options = InstallOptions {
            allow_local_http: true,
            free_space_override: Some(u64::MAX),
        };
        install_model(
            &store,
            &spec,
            &url,
            &options,
            Arc::new(AtomicBool::new(false)),
            |_, _| {},
        )
        .await
        .unwrap();
        assert!(store.is_installed(&spec));
        assert_eq!(
            std::fs::read(store.model_dir(spec.id).join("model.onnx")).unwrap(),
            data
        );
        assert!(!store.partial_tar(spec.id).exists());
    }

    #[tokio::test]
    async fn wrong_sha256_is_rejected_and_partial_removed() {
        let dir = TempDir::new();
        let store = ModelStore::new(dir.path().join("models"));
        let data = b"modelo";
        let tar = build_tar_bz2(&[("model.onnx", data, b'0')]);
        let mut spec = test_spec("bad-sha", data, "model.onnx", &tar);
        spec.sha256 = "0000000000000000000000000000000000000000000000000000000000000000";
        let url = spawn_full_server(tar);
        let options = InstallOptions {
            allow_local_http: true,
            free_space_override: Some(u64::MAX),
        };
        let err = install_model(
            &store,
            &spec,
            &url,
            &options,
            Arc::new(AtomicBool::new(false)),
            |_, _| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err, DOWNLOAD_MISMATCH_ERROR);
        assert!(!store.is_installed(&spec));
        assert!(!store.partial_tar(spec.id).exists());
    }

    #[tokio::test]
    async fn refuses_download_without_free_space() {
        let dir = TempDir::new();
        let store = ModelStore::new(dir.path().join("models"));
        let data = b"modelo";
        let tar = build_tar_bz2(&[("model.onnx", data, b'0')]);
        let spec = test_spec("no-space", data, "model.onnx", &tar);
        let options = InstallOptions {
            allow_local_http: true,
            free_space_override: Some(0),
        };
        let err = install_model(
            &store,
            &spec,
            "http://127.0.0.1:1/nope",
            &options,
            Arc::new(AtomicBool::new(false)),
            |_, _| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err, NO_SPACE_ERROR);
        assert!(check_free_space(99, 100).is_err());
        assert!(check_free_space(100, 100).is_ok());
        assert!(required_free_bytes(1_000) > 1_000);
    }

    #[tokio::test]
    async fn cancel_mid_download_leaves_no_installed_model() {
        let dir = TempDir::new();
        let store = ModelStore::new(dir.path().join("models"));
        let data = b"modelo";
        let tar = build_tar_bz2(&[("model.onnx", data, b'0')]);
        let spec = test_spec("cancel-test", data, "model.onnx", &tar);
        let body = tar.clone();
        let url = serve_once(move |mut stream| {
            read_request(&mut stream);
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            if stream.write_all(headers.as_bytes()).is_err() {
                return;
            }
            for chunk in body.chunks(1) {
                if stream.write_all(chunk).is_err() || stream.flush().is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            finish_response(&mut stream);
        });
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_for_progress = Arc::clone(&cancel);
        let options = InstallOptions {
            allow_local_http: true,
            free_space_override: Some(u64::MAX),
        };
        let err = install_model(
            &store,
            &spec,
            &url,
            &options,
            cancel,
            move |downloaded, _| {
                if downloaded > 0 {
                    cancel_for_progress.store(true, Ordering::Relaxed);
                }
            },
        )
        .await
        .unwrap_err();
        assert_eq!(err, DOWNLOAD_CANCELLED_ERROR);
        assert!(!store.is_installed(&spec));
        assert!(!store.model_dir(spec.id).exists());
    }

    #[test]
    fn concurrent_download_of_same_id_is_rejected() {
        let _serial = download_state_lock();
        let _first = begin_download("concurrent-test").unwrap();
        assert_eq!(
            begin_download("concurrent-test").unwrap_err(),
            DOWNLOAD_BUSY_ERROR
        );
        assert!(cancel_download("concurrent-test"));
        end_download("concurrent-test");
        let _second = begin_download("concurrent-test").unwrap();
        end_download("concurrent-test");
    }

    #[test]
    fn delete_selected_clears_selection_and_select_requires_installed() {
        let _serial = download_state_lock();
        let dir = TempDir::new();
        let store = ModelStore::new(dir.path().join("models"));
        let mut log = MealLog::open_in_memory().unwrap();
        let spec = catalog_spec(RECOMMENDED_MODEL_ID).unwrap();

        // No está instalado: no se puede elegir.
        assert_eq!(
            store.select_model(spec.id, &mut log).unwrap_err(),
            NOT_INSTALLED_ERROR
        );
        assert!(selected_model_id(&log).unwrap().is_none());

        // Simula un modelo instalado con sus archivos.
        let model_dir = store.model_dir(spec.id);
        std::fs::create_dir_all(&model_dir).unwrap();
        for file in spec.files {
            std::fs::write(model_dir.join(file.name), b"x").unwrap();
        }
        assert!(store.is_installed(spec));
        store.select_model(spec.id, &mut log).unwrap();
        assert_eq!(
            selected_model_id(&log).unwrap().as_deref(),
            Some(spec.id)
        );
        let list = store.list(&log).unwrap();
        let item = list.iter().find(|m| m.id == spec.id).unwrap();
        assert_eq!(item.state, "installed");
        assert!(item.selected);

        // Borrar el seleccionado limpia la selección.
        store.delete_model(spec.id, &mut log).unwrap();
        assert!(selected_model_id(&log).unwrap().is_none());
        assert!(!store.is_installed(spec));
        let list = store.list(&log).unwrap();
        let item = list.iter().find(|m| m.id == spec.id).unwrap();
        assert_eq!(item.state, "not_installed");
        assert!(!item.selected);
    }

    #[test]
    fn list_reports_downloading_progress() {
        let _serial = download_state_lock();
        let dir = TempDir::new();
        let store = ModelStore::new(dir.path().join("models"));
        let log = MealLog::open_in_memory().unwrap();
        let spec = catalog_spec(RECOMMENDED_MODEL_ID).unwrap();
        let _cancel = begin_download(spec.id).unwrap();
        update_download_progress(spec.id, 25_423_451, 50_846_902);
        let list = store.list(&log).unwrap();
        let item = list.iter().find(|m| m.id == spec.id).unwrap();
        assert_eq!(item.state, "downloading");
        assert_eq!(item.progress, Some(50));
        end_download(spec.id);
    }

    #[test]
    fn postprocessing_strips_marker_collapses_and_discards_echo() {
        assert_eq!(
            soma_stt::postprocess_engine_text("\u{2581}100 gramos de avena"),
            "100 Gramos de avena"
        );
        assert_eq!(
            soma_stt::postprocess_engine_text("hola amigo hola amigo hola amigo"),
            "Hola amigo"
        );
        let prompt = soma_stt::initial_prompt();
        assert!(soma_stt::echo_should_be_discarded(
            &soma_stt::postprocess_engine_text(&format!("\u{2581}{prompt}")),
            true
        ));
    }

    #[tokio::test]
    #[ignore = "descarga real del modelo recomendado (~50 MB)"]
    async fn real_catalog_model_downloads_and_verifies() {
        let dir = TempDir::new();
        let store = ModelStore::new(dir.path().join("models"));
        let spec = catalog_spec(RECOMMENDED_MODEL_ID).unwrap();
        let options = InstallOptions {
            allow_local_http: false,
            free_space_override: Some(u64::MAX),
        };
        install_model(
            &store,
            spec,
            spec.url,
            &options,
            Arc::new(AtomicBool::new(false)),
            |_, _| {},
        )
        .await
        .unwrap();
        assert!(store.is_installed(spec));
    }
}
