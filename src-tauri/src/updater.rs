//! In-app update check, APK download and Android installer launch.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

pub const MANIFEST_URL: &str =
    "https://github.com/Santiago1809/app-calorias/releases/latest/download/latest.json";
const RELEASES_PAGE_URL: &str =
    "https://github.com/Santiago1809/app-calorias/releases/latest";
const ALLOWED_APK_PREFIX: &str = "https://github.com/Santiago1809/app-calorias/releases/";
pub const PRIVACY_POLICY_URL: &str = "https://aioniq-soma.vercel.app/privacidad";
pub const AI_STUDIO_URL: &str = "https://aistudio.google.com/apikey";
const MAX_APK_BYTES: u64 = 512 * 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_NOTES_CHARS: usize = 300;

const MANIFEST_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const MANIFEST_TOTAL_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
// Tiempo máximo sin recibir datos; se reinicia con cada lectura exitosa.
const DOWNLOAD_READ_TIMEOUT: Duration = Duration::from_secs(30);

const CHECK_NETWORK_ERROR: &str = "No pude comprobar actualizaciones. Revisa tu conexión.";
const PARSE_ERROR: &str = "No pude leer la información de la actualización.";
const INVALID_MANIFEST_ERROR: &str = "La información de la actualización no es válida.";
const DOWNLOAD_CONNECT_ERROR: &str =
    "No pude conectar para descargar la actualización. Revisa tu conexión.";
const DOWNLOAD_INTERRUPTED_ERROR: &str =
    "La descarga se cortó o dejó de recibir datos. Revisa tu conexión e inténtalo de nuevo.";
const DOWNLOAD_HTTP_ERROR: &str =
    "El servidor de la actualización respondió con un error. Inténtalo de nuevo más tarde.";
const DOWNLOAD_SAVE_ERROR: &str =
    "No pude guardar la actualización. Revisa el espacio libre del dispositivo y los permisos.";
const DOWNLOAD_MISMATCH_ERROR: &str =
    "La descarga no coincide con lo publicado. Inténtalo de nuevo.";

const INSTALL_PATH_ERROR: &str = "La ruta de la actualización no es válida.";
#[cfg_attr(target_os = "android", allow(dead_code))]
const INSTALL_PLATFORM_ERROR: &str = "La instalación automática solo está disponible en Android.";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const INSTALL_PLUGIN_ERROR: &str =
    "No pude abrir el instalador de Android. Intenta abrir el enlace en el navegador.";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const OPEN_URL_ERROR: &str = "No pude abrir el navegador. Copia el enlace del release.";

static DOWNLOAD_LOCK: Mutex<()> = Mutex::const_new(());

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub version_code: Option<u64>,
    pub apk_url: String,
    pub sha256: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UpdateCheckDto {
    pub current_version: String,
    pub latest_version: String,
    pub available: bool,
    pub notes: Option<String>,
    pub size_bytes: Option<u64>,
    pub apk_url: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct InstallOutcomeDto {
    pub needs_permission: bool,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct InstallUpdatePayload {
    pub path: String,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Debug, Deserialize)]
struct MobileInstallResponse {
    #[serde(rename = "needsPermission")]
    needs_permission: bool,
}

fn parse_semver(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.');
    let major = parse_semver_part(parts.next()?)?;
    let minor = parse_semver_part(parts.next()?)?;
    let patch = parse_semver_part(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_semver_part(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if part.len() > 1 && part.starts_with('0') {
        return None;
    }
    part.parse::<u64>().ok()
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(new)) => new > cur,
        _ => false,
    }
}

pub fn validate_apk_url(url: &str) -> Result<(), String> {
    let invalid = || "El enlace de descarga no es válido.".to_string();
    if !url.starts_with(ALLOWED_APK_PREFIX) {
        return Err(invalid());
    }
    let path = &url[ALLOWED_APK_PREFIX.len()..];
    if path.is_empty()
        || path
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '\\' | '@' | '?' | '#' | '%'))
        || path.contains("..")
    {
        return Err(invalid());
    }
    if path == "latest" {
        return Ok(());
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() != 3 {
        return Err(invalid());
    }
    match (parts[0], parts[1], parts[2]) {
        ("latest", "download", "soma.apk") => Ok(()),
        ("download", tag, file) => {
            let version = tag.strip_prefix('v').ok_or_else(invalid)?;
            if parse_semver(version).is_none() {
                return Err(invalid());
            }
            if file == "soma.apk" || file == format!("soma-{version}.apk") {
                Ok(())
            } else {
                Err(invalid())
            }
        }
        _ => Err(invalid()),
    }
}

pub fn is_valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn sanitize_notes(notes: Option<String>) -> Option<String> {
    let trimmed = notes?.trim().to_string();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().count() <= MAX_NOTES_CHARS {
        return Some(trimmed);
    }
    Some(trimmed.chars().take(MAX_NOTES_CHARS).collect())
}

pub fn validate_manifest(manifest: Manifest) -> Result<Manifest, String> {
    if parse_semver(&manifest.version).is_none() {
        return Err(INVALID_MANIFEST_ERROR.into());
    }
    validate_apk_url(&manifest.apk_url)?;
    if !is_valid_sha256(&manifest.sha256) {
        return Err(INVALID_MANIFEST_ERROR.into());
    }
    if manifest.size_bytes == 0 || manifest.size_bytes > MAX_APK_BYTES {
        return Err(INVALID_MANIFEST_ERROR.into());
    }
    Ok(Manifest {
        version: manifest.version,
        version_code: manifest.version_code,
        apk_url: manifest.apk_url,
        sha256: manifest.sha256.to_ascii_lowercase(),
        size_bytes: manifest.size_bytes,
        notes: sanitize_notes(manifest.notes),
    })
}

pub fn parse_manifest(raw: &str) -> Result<Manifest, String> {
    if raw.len() > MAX_MANIFEST_BYTES {
        return Err(PARSE_ERROR.into());
    }
    let manifest: Manifest = serde_json::from_str(raw).map_err(|_| PARSE_ERROR.to_string())?;
    validate_manifest(manifest)
}

pub fn safe_apk_filename(version: &str) -> Result<String, String> {
    if parse_semver(version).is_none() {
        return Err(INVALID_MANIFEST_ERROR.into());
    }
    Ok(format!("soma-{version}.apk"))
}

pub fn validate_apk_path(updates_dir: &Path, candidate: &str) -> Result<PathBuf, String> {
    if candidate.is_empty() || candidate.contains('\0') || !candidate.ends_with(".apk") {
        return Err(INSTALL_PATH_ERROR.into());
    }
    let canonical_updates =
        std::fs::canonicalize(updates_dir).map_err(|_| INSTALL_PATH_ERROR.to_string())?;
    let canonical =
        std::fs::canonicalize(candidate).map_err(|_| INSTALL_PATH_ERROR.to_string())?;
    if !canonical.is_file() || canonical.parent() != Some(canonical_updates.as_path()) {
        return Err(INSTALL_PATH_ERROR.into());
    }
    if canonical.extension().and_then(|e| e.to_str()) != Some("apk") {
        return Err(INSTALL_PATH_ERROR.into());
    }
    Ok(canonical)
}

pub fn download_limit(manifest_size: u64) -> u64 {
    manifest_size.min(MAX_APK_BYTES)
}

pub fn chunk_within_limit(current: u64, chunk_len: usize, limit: u64) -> bool {
    current
        .checked_add(chunk_len as u64)
        .is_some_and(|total| total <= limit)
}

pub fn digest_matches(expected_hex: &str, actual_hex: &str) -> bool {
    expected_hex.eq_ignore_ascii_case(actual_hex)
}

pub fn verify_download_digest(
    total: u64,
    expected_size: u64,
    limit: u64,
    expected_sha: &str,
    actual_sha: &str,
) -> Result<(), String> {
    if total != expected_size || total > limit || !digest_matches(expected_sha, actual_sha) {
        return Err(DOWNLOAD_MISMATCH_ERROR.to_string());
    }
    Ok(())
}

fn build_manifest_client_with(
    connect_timeout: Duration,
    total_timeout: Duration,
) -> Result<reqwest::Client, String> {
    calorias_core::http::client_builder()
        .connect_timeout(connect_timeout)
        .timeout(total_timeout)
        .user_agent(format!("soma-updater/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| CHECK_NETWORK_ERROR.to_string())
}

fn build_client() -> Result<reqwest::Client, String> {
    build_manifest_client_with(MANIFEST_CONNECT_TIMEOUT, MANIFEST_TOTAL_TIMEOUT)
}

// Sin timeout total: un APK grande puede tardar minutos siempre que siga recibiendo datos.
fn build_download_client_with(
    connect_timeout: Duration,
    read_timeout: Duration,
) -> Result<reqwest::Client, String> {
    calorias_core::http::client_builder()
        .connect_timeout(connect_timeout)
        .read_timeout(read_timeout)
        .user_agent(format!("soma-updater/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| DOWNLOAD_CONNECT_ERROR.to_string())
}

fn build_download_client() -> Result<reqwest::Client, String> {
    build_download_client_with(DOWNLOAD_CONNECT_TIMEOUT, DOWNLOAD_READ_TIMEOUT)
}

fn map_download_send_error(err: reqwest::Error) -> String {
    eprintln!("[updater] descarga: fallo al conectar o esperar respuesta: {err}");
    if err.is_connect() {
        DOWNLOAD_CONNECT_ERROR.to_string()
    } else {
        DOWNLOAD_INTERRUPTED_ERROR.to_string()
    }
}

fn map_download_stream_error(err: reqwest::Error) -> String {
    eprintln!("[updater] descarga: corte o falta de datos: {err}");
    DOWNLOAD_INTERRUPTED_ERROR.to_string()
}

fn log_save_error(context: &str, err: impl std::fmt::Display) -> String {
    eprintln!("[updater] descarga: {context}: {err}");
    DOWNLOAD_SAVE_ERROR.to_string()
}

async fn fetch_manifest(client: &reqwest::Client) -> Result<Manifest, String> {
    fetch_manifest_from(client, MANIFEST_URL).await
}

async fn fetch_manifest_from(
    client: &reqwest::Client,
    url: &str,
) -> Result<Manifest, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|err| {
            eprintln!("[updater] manifiesto: fallo de red: {err}");
            CHECK_NETWORK_ERROR.to_string()
        })?;
    if !response.status().is_success() {
        return Err(CHECK_NETWORK_ERROR.into());
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_MANIFEST_BYTES as u64)
    {
        return Err(PARSE_ERROR.into());
    }
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| CHECK_NETWORK_ERROR.to_string())?;
        if body.len().saturating_add(chunk.len()) > MAX_MANIFEST_BYTES {
            return Err(PARSE_ERROR.into());
        }
        body.extend_from_slice(&chunk);
    }
    let text = String::from_utf8(body).map_err(|_| PARSE_ERROR.to_string())?;
    parse_manifest(&text)
}

async fn hash_file(path: &Path) -> Result<(u64, String), String> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        use tokio::io::AsyncReadExt;
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        hasher.update(&buffer[..read]);
    }
    Ok((total, hex_digest(hasher.finalize())))
}

fn hex_digest(digest: impl AsRef<[u8]>) -> String {
    let mut out = String::with_capacity(64);
    for byte in digest.as_ref() {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

async fn cached_file_matches(path: &Path, size: u64, sha256: &str) -> bool {
    match hash_file(path).await {
        Ok((actual_size, actual_sha)) => {
            actual_size == size && digest_matches(sha256, &actual_sha)
        }
        Err(_) => false,
    }
}

async fn updates_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    let dir = cache.join("updates");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|_| DOWNLOAD_SAVE_ERROR.to_string())?;
    Ok(dir)
}

#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

async fn check_update_inner(app: &AppHandle) -> Result<UpdateCheckDto, String> {
    let current_version = app.package_info().version.to_string();
    let client = build_client()?;
    let manifest = fetch_manifest(&client).await?;
    let available = is_newer_version(&current_version, &manifest.version);
    Ok(UpdateCheckDto {
        current_version,
        latest_version: manifest.version,
        available,
        notes: manifest.notes,
        size_bytes: Some(manifest.size_bytes),
        apk_url: manifest.apk_url,
    })
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<UpdateCheckDto, String> {
    check_update_inner(&app).await
}

async fn download_apk(
    client: &reqwest::Client,
    manifest: &Manifest,
    target: &Path,
) -> Result<(), String> {
    let response = client
        .get(&manifest.apk_url)
        .send()
        .await
        .map_err(map_download_send_error)?;
    if !response.status().is_success() {
        eprintln!("[updater] descarga: estado HTTP {}", response.status());
        return Err(DOWNLOAD_HTTP_ERROR.into());
    }
    let limit = download_limit(manifest.size_bytes);
    if response.content_length().is_some_and(|len| len > limit) {
        eprintln!(
            "[updater] descarga: content-length {} supera el límite {limit}",
            response.content_length().unwrap_or(0)
        );
        return Err(DOWNLOAD_MISMATCH_ERROR.into());
    }
    let temp = target.with_extension("apk.part");
    let result = async {
        let mut file = tokio::fs::File::create(&temp)
            .await
            .map_err(|err| log_save_error("no se pudo crear el archivo temporal", err))?;
        let mut hasher = Sha256::new();
        let mut total = 0u64;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(map_download_stream_error)?;
            if !chunk_within_limit(total, chunk.len(), limit) {
                eprintln!(
                    "[updater] descarga: cuerpo supera el límite {limit} (llevaba {total}, trozo {})",
                    chunk.len()
                );
                return Err(DOWNLOAD_MISMATCH_ERROR.to_string());
            }
            total += chunk.len() as u64;
            hasher.update(&chunk);
            file.write_all(&chunk)
                .await
                .map_err(|err| log_save_error("no se pudo escribir el APK", err))?;
        }
        file.flush()
            .await
            .map_err(|err| log_save_error("no se pudo volcar el APK a disco", err))?;
        drop(file);
        let actual_sha = hex_digest(hasher.finalize());
        if let Err(err) = verify_download_digest(
            total,
            manifest.size_bytes,
            limit,
            &manifest.sha256,
            &actual_sha,
        ) {
            eprintln!(
                "[updater] descarga: archivo incorrecto: total={total}, esperado={}, sha256={actual_sha}, esperado={}",
                manifest.size_bytes, manifest.sha256
            );
            return Err(err);
        }
        tokio::fs::rename(&temp, target)
            .await
            .map_err(|err| log_save_error("no se pudo mover el APK final", err))?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temp).await;
    }
    result
}

async fn download_update_inner(app: &AppHandle) -> Result<String, String> {
    let _guard = DOWNLOAD_LOCK.lock().await;
    let manifest = fetch_manifest(&build_client()?).await?;
    let dir = updates_dir(app).await?;
    let filename = safe_apk_filename(&manifest.version)?;
    let target = dir.join(filename);
    if target.is_file()
        && cached_file_matches(&target, manifest.size_bytes, &manifest.sha256).await
    {
        return Ok(target.to_string_lossy().to_string());
    }
    if target.is_file() {
        let _ = tokio::fs::remove_file(&target).await;
    }
    let download_client = build_download_client()?;
    download_apk(&download_client, &manifest, &target).await?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<String, String> {
    download_update_inner(&app).await
}

async fn install_update_inner(
    app: &AppHandle,
    path: &str,
) -> Result<InstallOutcomeDto, String> {
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| INSTALL_PATH_ERROR.to_string())?;
    let updates_dir = cache.join("updates");
    let validated = validate_apk_path(&updates_dir, path)?;

    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<crate::installer::InstallerHandle>()
            .ok_or_else(|| INSTALL_PLUGIN_ERROR.to_string())?;
        let path_string = validated
            .to_str()
            .ok_or_else(|| INSTALL_PATH_ERROR.to_string())?
            .to_string();
        let response: MobileInstallResponse = handle
            .0
            .run_mobile_plugin_async(
                "installApk",
                serde_json::json!({ "path": path_string }),
            )
            .await
            .map_err(|_| INSTALL_PLUGIN_ERROR.to_string())?;
        Ok(InstallOutcomeDto {
            needs_permission: response.needs_permission,
        })
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = validated;
        Err(INSTALL_PLATFORM_ERROR.into())
    }
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    payload: InstallUpdatePayload,
) -> Result<InstallOutcomeDto, String> {
    install_update_inner(&app, &payload.path).await
}

async fn resolve_browser_url(client: &reqwest::Client, manifest_url: &str) -> String {
    match fetch_manifest_from(client, manifest_url).await {
        Ok(manifest) if validate_apk_url(&manifest.apk_url).is_ok() => manifest.apk_url,
        _ => RELEASES_PAGE_URL.to_string(),
    }
}

async fn open_external_url(app: &AppHandle, url: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<crate::installer::InstallerHandle>()
            .ok_or_else(|| OPEN_URL_ERROR.to_string())?;
        handle
            .0
            .run_mobile_plugin_async::<serde_json::Value>(
                "openUrl",
                serde_json::json!({ "url": url }),
            )
            .await
            .map_err(|_| OPEN_URL_ERROR.to_string())?;
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Err(format!("Abre este enlace en tu navegador: {url}"))
    }
}

#[tauri::command]
pub async fn open_update_url(app: AppHandle) -> Result<(), String> {
    let url = match build_client() {
        Ok(client) => resolve_browser_url(&client, MANIFEST_URL).await,
        Err(_) => RELEASES_PAGE_URL.to_string(),
    };
    validate_apk_url(&url)?;
    open_external_url(&app, &url).await
}

#[tauri::command]
pub async fn open_privacy_policy(app: AppHandle) -> Result<(), String> {
    open_external_url(&app, PRIVACY_POLICY_URL).await
}

/// S49(d): fixed browser destination; the UI can never pass a free URL.
#[tauri::command]
pub async fn open_ai_studio(app: AppHandle) -> Result<(), String> {
    open_external_url(&app, AI_STUDIO_URL).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    static TEMP_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    const GOOD_SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const GOOD_URL: &str =
        "https://github.com/Santiago1809/app-calorias/releases/latest/download/soma.apk";

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "soma-updater-test-{}-{nanos}-{seq}",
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

    fn valid_manifest_json() -> String {
        json!({
            "version": "0.3.0",
            "version_code": 3000,
            "apk_url": GOOD_URL,
            "sha256": GOOD_SHA,
            "size_bytes": 3,
            "notes": "Mejoras."
        })
        .to_string()
    }

    fn spawn_http_server(response: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                read_request(&mut stream);
                let _ = stream.write_all(response.as_bytes());
                finish_response(&mut stream);
            }
        });
        format!("http://{addr}/latest.json")
    }

    fn http_response(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    fn manifest_json_with_apk_url(apk_url: &str) -> String {
        json!({
            "version": "0.3.0",
            "version_code": 3000,
            "apk_url": apk_url,
            "sha256": GOOD_SHA,
            "size_bytes": 3,
            "notes": "Mejoras."
        })
        .to_string()
    }

    fn read_request(stream: &mut TcpStream) {
        let mut raw = Vec::new();
        let mut buf = [0u8; 1024];
        while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(read) => raw.extend_from_slice(&buf[..read]),
            }
        }
    }

    // Cierra de forma ordenada: FIN tras los datos y drena lo que el cliente deje en el buffer,
    // para que el kernel no responda con RST y se pierda la respuesta ya escrita.
    fn finish_response(stream: &mut TcpStream) {
        let _ = stream.flush();
        let _ = stream.shutdown(Shutdown::Write);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let mut buf = [0u8; 256];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }

    // Espera hasta que el cliente cierre la conexión; devuelve true si la cerró antes del límite.
    fn wait_for_client_close(stream: &mut TcpStream, limit: Duration) -> bool {
        let _ = stream.set_read_timeout(Some(limit));
        let mut buf = [0u8; 256];
        match stream.read(&mut buf) {
            Ok(0) => true,
            Err(err) => !matches!(
                err.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ),
            Ok(_) => false,
        }
    }

    fn serve_once<F>(handler: F) -> SocketAddr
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
        addr
    }

    fn ok_headers(content_length: usize) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {content_length}\r\nConnection: close\r\n\r\n"
        )
    }

    fn spawn_body_server(body: Vec<u8>) -> SocketAddr {
        serve_once(move |mut stream| {
            read_request(&mut stream);
            let _ = stream.write_all(ok_headers(body.len()).as_bytes());
            let _ = stream.write_all(&body);
            finish_response(&mut stream);
        })
    }

    fn spawn_slow_body_server(body: Vec<u8>, chunk_size: usize, delay: Duration) -> SocketAddr {
        serve_once(move |mut stream| {
            read_request(&mut stream);
            if stream.write_all(ok_headers(body.len()).as_bytes()).is_err() {
                return;
            }
            for chunk in body.chunks(chunk_size) {
                if stream.write_all(chunk).is_err() || stream.flush().is_err() {
                    return;
                }
                std::thread::sleep(delay);
            }
            finish_response(&mut stream);
        })
    }

    fn test_manifest(apk_url: &str, body: &[u8]) -> Manifest {
        Manifest {
            version: "0.3.0".into(),
            version_code: Some(3000),
            apk_url: apk_url.into(),
            sha256: sha256_hex(body),
            size_bytes: body.len() as u64,
            notes: None,
        }
    }

    fn part_path(target: &Path) -> PathBuf {
        target.with_extension("apk.part")
    }

    #[test]
    fn semver_comparison_handles_valid_and_hostile_versions() {
        assert!(is_newer_version("0.2.0", "0.2.1"));
        assert!(is_newer_version("0.2.0", "0.3.0"));
        assert!(is_newer_version("0.9.9", "0.10.0"));
        assert!(is_newer_version("0.2.0", "1.0.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.3.0", "0.2.1"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        for hostile in [
            "",
            "v0.3.0",
            "0.3",
            "0.3.0.0",
            "00.3.0",
            "0.3.0-rc1",
            "0.3.0+build",
            " 0.3.0",
            "0.3.0 ",
            "0.3.x",
            "-1.0.0",
            "0.3.-1",
            "999999999999999999999999.0.0",
            "0.3.0\n",
        ] {
            assert!(!is_newer_version("0.2.0", hostile), "hostile latest: {hostile:?}");
            assert!(!is_newer_version(hostile, "0.3.0"), "hostile current: {hostile:?}");
        }
    }

    #[test]
    fn apk_url_allowlist_accepts_release_assets_and_rejects_lookalikes_and_injection() {
        for good in [
            GOOD_URL,
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.0.apk",
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma.apk",
            "https://github.com/Santiago1809/app-calorias/releases/download/v10.20.30/soma-10.20.30.apk",
            "https://github.com/Santiago1809/app-calorias/releases/latest",
            RELEASES_PAGE_URL,
        ] {
            assert!(validate_apk_url(good).is_ok(), "should accept {good}");
        }
        for bad in [
            "",
            "https://github.com/Santiago1809/app-calorias/releases/",
            "https://github.com/Santiago1809/app-calorias/releases/latest/",
            "http://github.com/Santiago1809/app-calorias/releases/latest/download/soma.apk",
            "http://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.0.apk",
            "https://github.com.evil.com/Santiago1809/app-calorias/releases/soma.apk",
            "https://github.com@evil.com/Santiago1809/app-calorias/releases/soma.apk",
            "https://github.com/Santiago1809/app-calorias-evil/releases/soma.apk",
            "https://github.com/Santiago1809/app-calorias/releases.evil.com/soma.apk",
            "https://github.com/OtherUser/app-calorias/releases/soma.apk",
            "https://github.com/OtherUser/app-calorias/releases/download/v0.3.0/soma-0.3.0.apk",
            "https://github.com/Santiago1809/other-repo/releases/download/v0.3.0/soma-0.3.0.apk",
            "https://github.com/Santiago1809/app-calorias/releases/../../evil/soma.apk",
            "https://github.com/Santiago1809/app-calorias/releases/%2e%2e/evil",
            "https://github.com/Santiago1809/app-calorias/releases/soma.apk?redirect=evil",
            "https://github.com/Santiago1809/app-calorias/releases/soma.apk#x",
            "https://github.com/Santiago1809/app-calorias/releases/latest/download/soma.apk?x=1",
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.0.apk#x",
            "https://github.com/Santiago1809/app-calorias/releases/latest\n",
            "https://github.com/Santiago1809/app-calorias/releases/soma apk",
            "https://github.com/Santiago1809/app-calorias/releases/..\\evil",
            "https://github.com/Santiago1809/app-calorias/releases/latest/download/soma@apk",
            "HTTPS://github.com/Santiago1809/app-calorias/releases/soma.apk",
            "javascript:alert(1)",
            "file:///data/local/tmp/soma.apk",
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.1.apk",
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.4.0.apk",
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.0.apk/extra",
            "https://github.com/Santiago1809/app-calorias/releases/download/0.3.0/soma-0.3.0.apk",
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3/soma-0.3.apk",
            "https://github.com/Santiago1809/app-calorias/releases/latest/download/soma-0.3.0.apk",
            "https://github.com/Santiago1809/app-calorias/releases/latest/download/latest.json",
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/otro.apk",
            "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.0.apkextra",
            "https://github.com/Santiago1809/app-calorias/releases/latest/download",
            "https://github.com/Santiago1809/app-calorias/releases/latest/other",
        ] {
            assert!(validate_apk_url(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn manifest_requires_all_install_fields_and_sanitizes_values() {
        let parsed = parse_manifest(&valid_manifest_json()).unwrap();
        assert_eq!(parsed.version, "0.3.0");
        assert_eq!(parsed.sha256, GOOD_SHA);
        assert_eq!(parsed.notes.as_deref(), Some("Mejoras."));

        let with_upper_sha = json!({
            "version": "0.3.0",
            "apk_url": GOOD_URL,
            "sha256": GOOD_SHA.to_ascii_uppercase(),
            "size_bytes": 3,
            "notes": "  con espacios  "
        })
        .to_string();
        let parsed = parse_manifest(&with_upper_sha).unwrap();
        assert_eq!(parsed.sha256, GOOD_SHA);
        assert_eq!(parsed.notes.as_deref(), Some("con espacios"));

        let without_notes = json!({
            "version": "0.3.0",
            "apk_url": GOOD_URL,
            "sha256": GOOD_SHA,
            "size_bytes": 3
        })
        .to_string();
        assert_eq!(parse_manifest(&without_notes).unwrap().notes, None);

        let blank_notes = json!({
            "version": "0.3.0",
            "apk_url": GOOD_URL,
            "sha256": GOOD_SHA,
            "size_bytes": 3,
            "notes": "  \n\t "
        })
        .to_string();
        assert_eq!(parse_manifest(&blank_notes).unwrap().notes, None);

        let huge_notes = json!({
            "version": "0.3.0",
            "apk_url": GOOD_URL,
            "sha256": GOOD_SHA,
            "size_bytes": 3,
            "notes": "a".repeat(5000)
        })
        .to_string();
        let notes = parse_manifest(&huge_notes).unwrap().notes.unwrap();
        assert_eq!(notes.chars().count(), MAX_NOTES_CHARS);
    }

    #[test]
    fn manifest_rejects_malformed_missing_negative_and_oversized_fields() {
        for raw in [
            "",
            "{}",
            "{bad json",
            "[]",
            "null",
            &valid_manifest_json()[..valid_manifest_json().len() - 1],
            &" ".repeat(MAX_MANIFEST_BYTES + 1),
        ] {
            assert!(parse_manifest(raw).is_err(), "should reject malformed manifest");
        }

        let base: serde_json::Value = serde_json::from_str(&valid_manifest_json()).unwrap();
        for field in ["version", "apk_url", "sha256", "size_bytes"] {
            let mut obj = base.clone();
            obj.as_object_mut().unwrap().remove(field);
            assert!(
                parse_manifest(&obj.to_string()).is_err(),
                "missing {field} should be rejected"
            );
        }

        for (field, value) in [
            ("size_bytes", json!(-1)),
            ("size_bytes", json!(0)),
            ("size_bytes", json!(1.5)),
            ("size_bytes", json!("3")),
            ("size_bytes", json!(MAX_APK_BYTES + 1)),
            ("version_code", json!(-1)),
            ("version", json!(3)),
            ("version", json!("v0.3.0")),
            ("version", json!("0.3.0-rc1")),
            ("sha256", json!("abc")),
            ("sha256", json!("z".repeat(64))),
            ("sha256", json!(format!("{GOOD_SHA} "))),
            ("apk_url", json!("https://github.com.evil.com/Santiago1809/app-calorias/releases/soma.apk")),
        ] {
            let mut obj = base.clone();
            obj[field] = value;
            assert!(
                parse_manifest(&obj.to_string()).is_err(),
                "{field} hostile value should be rejected: {obj}"
            );
        }
    }

    #[test]
    fn sha256_helpers_match_known_vector_and_reject_bad_digests() {
        assert_eq!(sha256_hex(b"abc"), GOOD_SHA);
        assert!(is_valid_sha256(GOOD_SHA));
        assert!(is_valid_sha256(&GOOD_SHA.to_ascii_uppercase()));
        for bad in ["", "abc", &"a".repeat(63), &"a".repeat(65), &"g".repeat(64), &format!("{GOOD_SHA}\n")] {
            assert!(!is_valid_sha256(bad));
        }
        assert!(digest_matches(GOOD_SHA, &GOOD_SHA.to_ascii_uppercase()));
        assert!(!digest_matches(GOOD_SHA, &"0".repeat(64)));
    }

    #[test]
    fn download_digest_and_chunk_limits_catch_tampering_and_overflow() {
        assert!(verify_download_digest(3, 3, 3, GOOD_SHA, GOOD_SHA).is_ok());
        for (total, expected, limit, actual) in [
            (4, 3, 3, GOOD_SHA),
            (2, 3, 3, GOOD_SHA),
            (3, 3, 2, GOOD_SHA),
            (3, 3, 3, &"0".repeat(64) as &str),
            (u64::MAX, 3, 3, GOOD_SHA),
        ] {
            assert!(verify_download_digest(total, expected, limit, GOOD_SHA, actual).is_err());
        }
        assert!(chunk_within_limit(0, 10, 10));
        assert!(!chunk_within_limit(0, 11, 10));
        assert!(!chunk_within_limit(u64::MAX, 1, u64::MAX));
        assert!(!chunk_within_limit(u64::MAX - 1, 3, u64::MAX));
        assert_eq!(download_limit(u64::MAX), MAX_APK_BYTES);
    }

    #[test]
    fn apk_filename_and_path_validation_block_traversal_symlinks_and_wrong_files() {
        assert_eq!(safe_apk_filename("0.3.0").unwrap(), "soma-0.3.0.apk");
        for bad in ["", "../evil", "0.3.0/../../x", "0.3.0.apk", "v0.3.0", "0.3.0\0"] {
            assert!(safe_apk_filename(bad).is_err(), "should reject version {bad:?}");
        }

        let tmp = TempDir::new();
        let updates = tmp.path().join("updates");
        std::fs::create_dir_all(&updates).unwrap();
        let valid = updates.join("soma-0.3.0.apk");
        std::fs::write(&valid, b"abc").unwrap();

        assert_eq!(
            validate_apk_path(&updates, valid.to_str().unwrap()).unwrap(),
            std::fs::canonicalize(&valid).unwrap()
        );

        let outside = tmp.path().join("outside.apk");
        std::fs::write(&outside, b"abc").unwrap();
        let text = updates.join("evil.txt");
        std::fs::write(&text, b"abc").unwrap();
        let dir_apk = updates.join("dir.apk");
        std::fs::create_dir(&dir_apk).unwrap();
        let nested = updates.join("nested");
        std::fs::create_dir(&nested).unwrap();
        let nested_apk = nested.join("nested.apk");
        std::fs::write(&nested_apk, b"abc").unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = updates.join("link.apk");
            symlink(&outside, &link).unwrap();
            assert!(validate_apk_path(&updates, link.to_str().unwrap()).is_err());
        }

        for bad in [
            outside.to_string_lossy().to_string(),
            text.to_string_lossy().to_string(),
            dir_apk.to_string_lossy().to_string(),
            nested_apk.to_string_lossy().to_string(),
            updates.join("..").join("outside.apk").to_string_lossy().to_string(),
            updates.join("missing.apk").to_string_lossy().to_string(),
            String::new(),
            format!("{}\0", valid.display()),
            valid.with_extension("APK").to_string_lossy().to_string(),
        ] {
            assert!(validate_apk_path(&updates, &bad).is_err(), "should reject {bad:?}");
        }

        let missing_dir = tmp.path().join("nope");
        assert!(validate_apk_path(&missing_dir, valid.to_str().unwrap()).is_err());
    }

    #[tokio::test]
    async fn cached_file_must_match_size_and_digest_and_survives_tampering_checks() {
        let tmp = TempDir::new();
        let cached = tmp.path().join("soma-0.3.0.apk");
        std::fs::write(&cached, b"abc").unwrap();
        assert!(cached_file_matches(&cached, 3, GOOD_SHA).await);
        assert!(!cached_file_matches(&cached, 4, GOOD_SHA).await);
        assert!(!cached_file_matches(&cached, 3, &"0".repeat(64)).await);

        std::fs::write(&cached, b"abd").unwrap();
        assert!(!cached_file_matches(&cached, 3, GOOD_SHA).await);

        let missing = tmp.path().join("missing.apk");
        assert!(!cached_file_matches(&missing, 3, GOOD_SHA).await);
    }

    #[tokio::test]
    async fn manifest_fetch_maps_http_errors_corrupt_json_oversize_and_timeouts() {
        let bad_status = spawn_http_server(http_response("500 Internal Server Error", "nope"));
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        assert_eq!(
            fetch_manifest_from(&client, &bad_status).await.unwrap_err(),
            CHECK_NETWORK_ERROR
        );

        let corrupt = spawn_http_server(http_response("200 OK", "{bad json"));
        assert_eq!(
            fetch_manifest_from(&client, &corrupt).await.unwrap_err(),
            PARSE_ERROR
        );

        let oversized_header = spawn_http_server(format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            MAX_MANIFEST_BYTES + 1
        ));
        assert_eq!(
            fetch_manifest_from(&client, &oversized_header)
                .await
                .unwrap_err(),
            PARSE_ERROR
        );

        let good = spawn_http_server(http_response("200 OK", &valid_manifest_json()));
        let manifest = fetch_manifest_from(&client, &good).await.unwrap();
        assert_eq!(manifest.version, "0.3.0");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                read_request(&mut stream);
                std::thread::sleep(Duration::from_millis(400));
                let _ = stream.write_all(http_response("200 OK", &valid_manifest_json()).as_bytes());
            }
        });
        let slow_client = reqwest::Client::builder()
            .timeout(Duration::from_millis(100))
            .build()
            .unwrap();
        assert_eq!(
            fetch_manifest_from(&slow_client, &format!("http://{addr}/latest.json"))
                .await
                .unwrap_err(),
            CHECK_NETWORK_ERROR
        );
    }

    #[tokio::test]
    async fn download_lock_prevents_concurrent_writers() {
        let guard = DOWNLOAD_LOCK.lock().await;
        assert!(DOWNLOAD_LOCK.try_lock().is_err());
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (done_tx, mut done_rx) = tokio::sync::oneshot::channel();
        let waiter = tokio::spawn(async move {
            let _ = started_tx.send(());
            let _guard = DOWNLOAD_LOCK.lock().await;
            let _ = done_tx.send(());
        });
        started_rx.await.unwrap();
        tokio::task::yield_now().await;
        assert!(
            done_rx.try_recv().is_err(),
            "a second download acquired the lock while the first held it"
        );
        drop(guard);
        waiter.await.unwrap();
        done_rx.await.unwrap();
        assert!(DOWNLOAD_LOCK.try_lock().is_ok());
    }

    #[tokio::test]
    async fn download_reports_connect_error_when_nothing_listens() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let manifest = test_manifest(&format!("http://{addr}/apk"), b"abc");
        let tmp = TempDir::new();
        let target = tmp.path().join("soma-0.3.0.apk");
        let client =
            build_download_client_with(Duration::from_millis(500), Duration::from_secs(1)).unwrap();
        assert_eq!(
            download_apk(&client, &manifest, &target)
                .await
                .unwrap_err(),
            DOWNLOAD_CONNECT_ERROR
        );
        assert!(!target.exists());
        assert!(!part_path(&target).exists());
    }

    #[tokio::test]
    async fn download_reports_http_error_for_error_status_without_writing_part() {
        let failing = serve_once(|mut stream| {
            read_request(&mut stream);
            let _ = stream.write_all(
                b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 3\r\nConnection: close\r\n\r\nbad",
            );
            finish_response(&mut stream);
        });
        let manifest = test_manifest(&format!("http://{failing}/apk"), b"abc");
        let tmp = TempDir::new();
        let target = tmp.path().join("soma-0.3.0.apk");
        let client =
            build_download_client_with(Duration::from_secs(1), Duration::from_secs(1)).unwrap();
        assert_eq!(
            download_apk(&client, &manifest, &target)
                .await
                .unwrap_err(),
            DOWNLOAD_HTTP_ERROR
        );
        assert!(!target.exists());
        assert!(!part_path(&target).exists());
    }

    #[test]
    fn manifest_keeps_short_total_timeout_while_download_uses_idle_timeout() {
        assert_eq!(MANIFEST_TOTAL_TIMEOUT, Duration::from_secs(15));
        assert_eq!(MANIFEST_CONNECT_TIMEOUT, Duration::from_secs(5));
        assert_eq!(DOWNLOAD_CONNECT_TIMEOUT, Duration::from_secs(10));
        assert_eq!(DOWNLOAD_READ_TIMEOUT, Duration::from_secs(30));
        assert!(build_client().is_ok());
        assert!(build_download_client().is_ok());
    }

    #[tokio::test]
    async fn manifest_fails_fast_when_server_never_answers() {
        let (closed_tx, closed_rx) = tokio::sync::oneshot::channel();
        let mute = serve_once(move |mut stream| {
            read_request(&mut stream);
            let closed = wait_for_client_close(&mut stream, Duration::from_secs(5));
            let _ = closed_tx.send(closed);
        });
        let client =
            build_manifest_client_with(Duration::from_secs(1), Duration::from_millis(120)).unwrap();
        let err = tokio::time::timeout(
            Duration::from_secs(10),
            fetch_manifest_from(&client, &format!("http://{mute}/latest.json")),
        )
        .await
        .expect("manifest timeout should fire")
        .unwrap_err();
        assert_eq!(err, CHECK_NETWORK_ERROR);
        // Si el timeout de 120 ms disparó, el cliente cerró la conexión mientras el servidor
        // seguía mudo (sin medir el reloj de pared del test).
        let closed = tokio::time::timeout(Duration::from_secs(5), closed_rx)
            .await
            .expect("server did not observe client close")
            .unwrap();
        assert!(closed, "client did not abandon the connection on timeout");
    }

    #[tokio::test]
    async fn slow_download_outlives_manifest_total_timeout_and_still_completes() {
        let body: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        // Total ~500 ms, gaps of 50 ms between 100-byte chunks.
        let slow_addr = spawn_slow_body_server(body.clone(), 100, Duration::from_millis(50));
        let manifest = test_manifest(&format!("http://{slow_addr}/apk"), &body);
        let tmp = TempDir::new();

        // Escala del timeout total antiguo (15 s -> 250 ms): el cuerpo lento lo dispara.
        let total_timeout_client =
            build_manifest_client_with(Duration::from_secs(1), Duration::from_millis(250)).unwrap();
        let old_target = tmp.path().join("old.apk");
        assert_eq!(
            download_apk(&total_timeout_client, &manifest, &old_target)
                .await
                .unwrap_err(),
            DOWNLOAD_INTERRUPTED_ERROR
        );
        assert!(!old_target.exists());
        assert!(!part_path(&old_target).exists());

        // Cliente de descarga: solo le importa el tiempo sin datos (50 ms << 1000 ms de margen),
        // aunque el total (~500 ms) supere de largo el timeout total anterior.
        let slow_addr = spawn_slow_body_server(body.clone(), 100, Duration::from_millis(50));
        let manifest = test_manifest(&format!("http://{slow_addr}/apk"), &body);
        let download_client =
            build_download_client_with(Duration::from_secs(1), Duration::from_millis(1000))
                .unwrap();
        let target = tmp.path().join("soma-0.3.0.apk");
        download_apk(&download_client, &manifest, &target)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), body);
        assert!(!part_path(&target).exists());
    }

    #[tokio::test]
    async fn download_fails_with_stalled_error_and_cleans_part_when_server_goes_mute() {
        let (closed_tx, closed_rx) = tokio::sync::oneshot::channel();
        let mute_midway = serve_once(move |mut stream| {
            read_request(&mut stream);
            let _ = stream.write_all(ok_headers(1000).as_bytes());
            let _ = stream.write_all(&[b'a'; 200]);
            let _ = stream.flush();
            let closed = wait_for_client_close(&mut stream, Duration::from_secs(5));
            let _ = closed_tx.send(closed);
        });
        let expected = vec![b'a'; 1000];
        let manifest = test_manifest(&format!("http://{mute_midway}/apk"), &expected);
        let tmp = TempDir::new();
        let target = tmp.path().join("soma-0.3.0.apk");
        let client =
            build_download_client_with(Duration::from_secs(1), Duration::from_millis(120)).unwrap();
        let err = tokio::time::timeout(
            Duration::from_secs(10),
            download_apk(&client, &manifest, &target),
        )
        .await
        .expect("read timeout should fire")
        .unwrap_err();
        assert_eq!(err, DOWNLOAD_INTERRUPTED_ERROR);
        // El servidor seguía con la conexión abierta y sin más datos; que haya visto cerrar al
        // cliente demuestra que el timeout sin datos disparó sin depender del reloj de pared.
        let closed = tokio::time::timeout(Duration::from_secs(5), closed_rx)
            .await
            .expect("server did not observe client close")
            .unwrap();
        assert!(closed, "client did not abandon the stalled download");
        assert!(!target.exists());
        assert!(!part_path(&target).exists());
    }

    #[tokio::test]
    async fn download_fails_with_interrupted_error_when_connection_closes_midway() {
        let cuts_off = serve_once(|mut stream| {
            read_request(&mut stream);
            let _ = stream.write_all(ok_headers(1000).as_bytes());
            let _ = stream.write_all(&[b'a'; 200]);
            finish_response(&mut stream);
        });
        let expected = vec![b'a'; 1000];
        let manifest = test_manifest(&format!("http://{cuts_off}/apk"), &expected);
        let tmp = TempDir::new();
        let target = tmp.path().join("soma-0.3.0.apk");
        let client =
            build_download_client_with(Duration::from_secs(1), Duration::from_secs(1)).unwrap();
        assert_eq!(
            download_apk(&client, &manifest, &target)
                .await
                .unwrap_err(),
            DOWNLOAD_INTERRUPTED_ERROR
        );
        assert!(!target.exists());
        assert!(!part_path(&target).exists());
    }

    #[tokio::test]
    async fn download_follows_302_redirect_like_the_shared_client() {
        // El cliente compartido (calorias_core::http) deja la política de redirecciones
        // por defecto de reqwest (hasta 10 saltos, sin https_only). Mantenemos ese patrón.
        let body = b"abc".to_vec();
        let destination = spawn_body_server(body.clone());
        let redirects = serve_once(move |mut stream| {
            read_request(&mut stream);
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{destination}/real.apk\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(response.as_bytes());
            finish_response(&mut stream);
        });
        let manifest = test_manifest(&format!("http://{redirects}/start"), &body);
        let tmp = TempDir::new();
        let target = tmp.path().join("soma-0.3.0.apk");
        let client =
            build_download_client_with(Duration::from_secs(1), Duration::from_secs(1)).unwrap();
        download_apk(&client, &manifest, &target)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), body);
    }

    #[tokio::test]
    async fn download_rejects_oversized_content_length_and_oversized_body() {
        let tmp = TempDir::new();
        let client =
            build_download_client_with(Duration::from_secs(1), Duration::from_secs(1)).unwrap();

        let declares_too_much = serve_once(|mut stream| {
            read_request(&mut stream);
            let _ = stream.write_all(ok_headers(10).as_bytes());
            let _ = stream.write_all(b"abcdefghij");
            finish_response(&mut stream);
        });
        let manifest = test_manifest(&format!("http://{declares_too_much}/apk"), b"abc");
        let target = tmp.path().join("too-large.apk");
        assert_eq!(
            download_apk(&client, &manifest, &target)
                .await
                .unwrap_err(),
            DOWNLOAD_MISMATCH_ERROR
        );
        assert!(!target.exists());
        assert!(!part_path(&target).exists());

        let chunked_too_much = serve_once(|mut stream| {
            read_request(&mut stream);
            let response = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n";
            let _ = stream.write_all(response.as_bytes());
            finish_response(&mut stream);
        });
        let manifest = test_manifest(&format!("http://{chunked_too_much}/apk"), b"abc");
        let target = tmp.path().join("long-body.apk");
        assert_eq!(
            download_apk(&client, &manifest, &target)
                .await
                .unwrap_err(),
            DOWNLOAD_MISMATCH_ERROR
        );
        assert!(!target.exists());
        assert!(!part_path(&target).exists());
    }

    #[tokio::test]
    async fn download_rejects_wrong_sha256_and_removes_part() {
        let body = b"abc";
        let addr = spawn_body_server(body.to_vec());
        let mut manifest = test_manifest(&format!("http://{addr}/apk"), body);
        manifest.sha256 = "0".repeat(64);
        let tmp = TempDir::new();
        let target = tmp.path().join("soma-0.3.0.apk");
        let client =
            build_download_client_with(Duration::from_secs(1), Duration::from_secs(1)).unwrap();
        assert_eq!(
            download_apk(&client, &manifest, &target)
                .await
                .unwrap_err(),
            DOWNLOAD_MISMATCH_ERROR
        );
        assert!(!target.exists());
        assert!(!part_path(&target).exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn download_reports_save_error_for_read_only_directory() {
        use std::os::unix::fs::PermissionsExt;
        let addr = spawn_body_server(b"abc".to_vec());
        let manifest = test_manifest(&format!("http://{addr}/apk"), b"abc");
        let tmp = TempDir::new();
        let updates = tmp.path().join("updates");
        std::fs::create_dir_all(&updates).unwrap();
        let target = updates.join("soma-0.3.0.apk");
        let mut perms = std::fs::metadata(&updates).unwrap().permissions();
        perms.set_mode(0o555);
        std::fs::set_permissions(&updates, perms).unwrap();
        let client =
            build_download_client_with(Duration::from_secs(1), Duration::from_secs(1)).unwrap();
        let result = download_apk(&client, &manifest, &target).await;
        let probe_writable = std::fs::write(updates.join("probe"), b"x").is_ok();
        let mut restore = std::fs::metadata(&updates).unwrap().permissions();
        restore.set_mode(0o755);
        std::fs::set_permissions(&updates, restore).unwrap();
        assert!(
            !probe_writable,
            "read-only directory was writable; cannot exercise save error"
        );
        assert_eq!(result.unwrap_err(), DOWNLOAD_SAVE_ERROR);
        assert!(!target.exists());
        assert!(!part_path(&target).exists());
    }

    #[tokio::test]
    async fn open_update_url_uses_manifest_apk_url_validated_or_releases_page() {
        let client =
            build_manifest_client_with(Duration::from_secs(1), Duration::from_secs(1)).unwrap();

        let versioned = "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.0.apk";
        let good = spawn_http_server(http_response("200 OK", &manifest_json_with_apk_url(versioned)));
        assert_eq!(resolve_browser_url(&client, &good).await, versioned);

        let legacy = spawn_http_server(http_response("200 OK", &manifest_json_with_apk_url(GOOD_URL)));
        assert_eq!(resolve_browser_url(&client, &legacy).await, GOOD_URL);

        let corrupt = spawn_http_server(http_response("200 OK", "{bad"));
        assert_eq!(resolve_browser_url(&client, &corrupt).await, RELEASES_PAGE_URL);

        let hostile = spawn_http_server(http_response(
            "200 OK",
            &manifest_json_with_apk_url("https://evil.example/soma.apk"),
        ));
        assert_eq!(resolve_browser_url(&client, &hostile).await, RELEASES_PAGE_URL);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_addr = listener.local_addr().unwrap();
        drop(listener);
        assert_eq!(
            resolve_browser_url(&client, &format!("http://{dead_addr}/latest.json")).await,
            RELEASES_PAGE_URL
        );
        assert!(validate_apk_url(RELEASES_PAGE_URL).is_ok());
    }

    #[test]
    fn ai_studio_url_is_fixed_https_destination() {
        assert_eq!(AI_STUDIO_URL, "https://aistudio.google.com/apikey");
        assert!(AI_STUDIO_URL.starts_with("https://"));
    }

    #[test]
    fn fixed_urls_match_android_plugin() {
        let plugin = include_str!(
            "../gen/android/app/src/main/java/com/soma/calorias/InstallerPlugin.kt"
        );
        assert!(plugin.contains(&format!(
            "PRIVACY_POLICY_URL = \"{PRIVACY_POLICY_URL}\""
        )));
        assert!(plugin.contains(&format!("AI_STUDIO_URL = \"{AI_STUDIO_URL}\"")));
        assert!(plugin.contains("rawUrl != AI_STUDIO_URL"));
    }

    #[test]
    fn manifest_accepts_versioned_apk_url_and_rejects_version_mismatch() {
        let versioned = json!({
            "version": "0.3.0",
            "apk_url": "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.0.apk",
            "sha256": GOOD_SHA,
            "size_bytes": 3
        })
        .to_string();
        assert_eq!(parse_manifest(&versioned).unwrap().version, "0.3.0");
        let mismatch = json!({
            "version": "0.3.0",
            "apk_url": "https://github.com/Santiago1809/app-calorias/releases/download/v0.3.0/soma-0.3.1.apk",
            "sha256": GOOD_SHA,
            "size_bytes": 3
        })
        .to_string();
        assert!(parse_manifest(&mismatch).is_err());
    }

    #[test]
    fn mobile_install_response_and_frontend_dto_use_expected_fields() {
        let yes: MobileInstallResponse =
            serde_json::from_str(r#"{"needsPermission":true}"#).unwrap();
        assert!(yes.needs_permission);
        let no: MobileInstallResponse =
            serde_json::from_str(r#"{"needsPermission":false}"#).unwrap();
        assert!(!no.needs_permission);
        assert!(serde_json::from_str::<MobileInstallResponse>("{}").is_err());
        assert!(serde_json::from_str::<MobileInstallResponse>(
            r#"{"needs_permission":true}"#
        )
        .is_err());

        let dto = serde_json::to_value(InstallOutcomeDto {
            needs_permission: true,
        })
        .unwrap();
        assert_eq!(dto, json!({"needs_permission": true}));
    }

    #[test]
    fn install_update_payload_deserializes_ui_shape() {
        let payload: InstallUpdatePayload =
            serde_json::from_value(json!({"path": "/x/y.apk"})).unwrap();
        assert_eq!(
            payload,
            InstallUpdatePayload {
                path: "/x/y.apk".to_string()
            }
        );
        assert!(serde_json::from_value::<InstallUpdatePayload>(json!({})).is_err());
        assert!(serde_json::from_value::<InstallUpdatePayload>(json!({"path": 1})).is_err());
        assert!(serde_json::from_value::<InstallUpdatePayload>(
            json!({"path": "/x/y.apk", "extra": true})
        )
        .is_ok());
    }

    #[test]
    fn install_update_uses_the_app_wide_payload_wrapper() {
        // bridge.rs sends every command argument object under one `payload` key.
        let wrapper = json!({"payload": {"path": "/x/y.apk"}});
        let sent = wrapper.get("payload").expect("wrapped payload");
        let payload: InstallUpdatePayload = serde_json::from_value(sent.clone()).unwrap();
        assert_eq!(payload.path, "/x/y.apk");
        // A bare `path` key at the top level is what Tauri rejects.
        assert!(serde_json::from_value::<InstallUpdatePayload>(json!({"path": "/x/y.apk"}))
            .is_ok());
        assert!(serde_json::from_value::<InstallUpdatePayload>(json!({"payload": {"path": 1}}))
            .is_err());
    }
}
