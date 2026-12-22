//! S34: Android document picker/saver and sharing through the existing
//! FileProvider. Files move by path/stream (never base64 over IPC); the
//! Kotlin plugin copies to app-private cache and deletes plaintext temps.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;

/// Maximum backup file accepted by the picker (matches core limit).
pub const MAX_BACKUP_BYTES: u64 = 512 * 1024 * 1024;

#[cfg(target_os = "android")]
pub struct DocumentHandle(pub PluginHandle<Wry>);

#[derive(Debug, Clone, Serialize)]
pub struct DocumentOutcome {
    pub cancelled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Registers the Android `DocumentPlugin`. Inert on host builds.
pub fn init() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("soma-document")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api
                    .register_android_plugin("com.soma.calorias", "DocumentPlugin")
                    .map_err(|err| {
                        Box::new(std::io::Error::other(err.to_string()))
                            as Box<dyn std::error::Error>
                    })?;
                app.manage(DocumentHandle(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

/// App-private cache directory where the Kotlin plugin stages documents.
pub fn docs_cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| "No pude acceder a la carpeta temporal de la app.".to_string())?;
    let dir = cache.join("soma-docs");
    std::fs::create_dir_all(&dir)
        .map_err(|_| "No pude preparar la carpeta temporal de la app.".to_string())?;
    Ok(dir)
}

/// Validates that a path returned by the plugin is a file inside our cache dir.
pub fn validate_staged_path(app: &AppHandle, raw_path: &str) -> Result<PathBuf, String> {
    if raw_path.is_empty() || raw_path.len() > 1024 || raw_path.contains('\0') {
        return Err("La ruta del archivo no es válida.".into());
    }
    let docs = docs_cache_dir(app)?;
    let docs_canon = std::fs::canonicalize(&docs)
        .map_err(|_| "No pude preparar la carpeta temporal de la app.".to_string())?;
    let candidate = Path::new(raw_path);
    let canon = std::fs::canonicalize(candidate)
        .map_err(|_| "No pude leer el archivo seleccionado.".to_string())?;
    if !canon.starts_with(&docs_canon) || canon == docs_canon {
        return Err("El archivo está fuera de la carpeta temporal de la app.".into());
    }
    let meta = std::fs::metadata(&canon)
        .map_err(|_| "No pude leer el archivo seleccionado.".to_string())?;
    if !meta.is_file() {
        return Err("El archivo seleccionado no es válido.".into());
    }
    if meta.len() > MAX_BACKUP_BYTES {
        return Err("El archivo es demasiado grande para ser una copia de sôma.".into());
    }
    Ok(canon)
}

/// Cleans leftover plaintext exports/imports/shared backups at app startup.
pub fn cleanup_stale_files(app: &AppHandle) {
    let Ok(cache) = app.path().app_cache_dir() else {
        return;
    };
    for (dir_name, prefixes) in [
        (
            "soma-docs",
            &["export-", "import-", "decrypt-", "photo-", ".soma-plain-"][..],
        ),
        ("shared_docs", &["soma-copia-"][..]),
    ] {
        let dir = cache.join(dir_name);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if prefixes.iter().any(|prefix| name.starts_with(prefix)) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Removes a staged temp file if it is inside our cache directory.
pub fn cleanup_staged(app: &AppHandle, path: &Path) {
    let Ok(docs) = docs_cache_dir(app) else {
        return;
    };
    let Ok(docs_canon) = std::fs::canonicalize(&docs) else {
        return;
    };
    let Ok(canon) = std::fs::canonicalize(path) else {
        return;
    };
    if canon.starts_with(&docs_canon) && canon != docs_canon && canon.is_file() {
        let _ = std::fs::remove_file(&canon);
    }
}

#[cfg(target_os = "android")]
fn plugin_error(err: impl std::fmt::Display, fallback: &str) -> String {
    let message = err.to_string();
    let trimmed = message.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(target_os = "android")]
async fn call_plugin(
    app: &AppHandle,
    command: &str,
    args: serde_json::Value,
    fallback: &str,
) -> Result<DocumentOutcome, String> {
    let handle = app
        .try_state::<DocumentHandle>()
        .ok_or_else(|| fallback.to_string())?;
    let value: serde_json::Value = handle
        .0
        .run_mobile_plugin_async(command, args)
        .await
        .map_err(|err| plugin_error(err, fallback))?;
    Ok(DocumentOutcome {
        cancelled: value
            .get("cancelled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        path: value
            .get("path")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
    })
}

/// Saves `source` through ACTION_CREATE_DOCUMENT. The plugin deletes the temp.
#[cfg(target_os = "android")]
pub async fn save_to_document(
    app: &AppHandle,
    source: &Path,
    file_name: &str,
) -> Result<DocumentOutcome, String> {
    let source_str = source
        .to_str()
        .ok_or_else(|| "No pude preparar el archivo de la copia.".to_string())?;
    call_plugin(
        app,
        "saveDocument",
        serde_json::json!({
            "sourcePath": source_str,
            "fileName": file_name,
        }),
        "No pude abrir el selector para guardar la copia.",
    )
    .await
}

/// Opens ACTION_OPEN_DOCUMENT and returns the path copied to app cache.
#[cfg(target_os = "android")]
pub async fn pick_document(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let outcome = call_plugin(
        app,
        "openDocument",
        serde_json::json!({}),
        "No pude abrir el selector de archivos.",
    )
    .await?;
    if outcome.cancelled {
        return Ok(None);
    }
    let path = outcome
        .path
        .ok_or_else(|| "No pude leer el archivo seleccionado.".to_string())?;
    Ok(Some(validate_staged_path(app, &path)?))
}

#[cfg(target_os = "android")]
pub async fn share_document(
    app: &AppHandle,
    source: &Path,
    file_name: &str,
) -> Result<DocumentOutcome, String> {
    let source_str = source
        .to_str()
        .ok_or_else(|| "No pude preparar el archivo de la copia.".to_string())?;
    call_plugin(
        app,
        "shareDocument",
        serde_json::json!({
            "sourcePath": source_str,
            "fileName": file_name,
        }),
        "No pude compartir la copia.",
    )
    .await
}

#[cfg(not(target_os = "android"))]
pub async fn save_to_document(
    _app: &AppHandle,
    _source: &Path,
    _file_name: &str,
) -> Result<DocumentOutcome, String> {
    Err("Guardar copias solo está disponible en Android.".into())
}

#[cfg(not(target_os = "android"))]
pub async fn pick_document(_app: &AppHandle) -> Result<Option<PathBuf>, String> {
    Err("Elegir archivos solo está disponible en Android.".into())
}

#[cfg(not(target_os = "android"))]
pub async fn share_document(
    _app: &AppHandle,
    _source: &Path,
    _file_name: &str,
) -> Result<DocumentOutcome, String> {
    Err("Compartir copias solo está disponible en Android.".into())
}
