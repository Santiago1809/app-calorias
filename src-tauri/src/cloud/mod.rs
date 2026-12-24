//! Optional cloud account backend (S43): build-time configuration, Google
//! sign-in, encrypted vault storage, dedicated sync worker and Tauri commands.
//!
//! Tokens and the master key live only in the encrypted device vault. The
//! WebView sees status, the 24 phrase words during setup and the 3 checks; it
//! never receives tokens or keys.

pub mod auth;
pub mod env;
pub mod google_plugin;
pub mod session;
mod worker;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use tauri::{Emitter, State};
#[cfg(target_os = "android")]
use tauri::Manager;

use crate::AppState;
pub use worker::{CloudNotifier, CloudService, CloudStatusDto, SignInDto, WorkerConfig};
pub(crate) use worker::CONSENT_VERSION;

#[derive(Clone)]
pub struct CloudConfig {
    pub url: String,
    pub publishable_key: String,
    pub google_client_id: String,
}

impl std::fmt::Debug for CloudConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CloudConfig([REDACTED])")
    }
}

impl CloudConfig {
    /// Builds runtime config from compiled env values; `None` when incomplete.
    pub fn from_env(value: Option<env::CloudEnv>) -> Option<Self> {
        let value = value?;
        let url = value.url.trim();
        let publishable_key = value.publishable_key.trim();
        let google_client_id = value.google_client_id.trim();
        if url.is_empty() || publishable_key.is_empty() || google_client_id.is_empty() {
            return None;
        }
        Some(Self {
            url: url.to_string(),
            publishable_key: publishable_key.to_string(),
            google_client_id: google_client_id.to_string(),
        })
    }

    pub fn built() -> Option<Self> {
        Self::from_env(env::CloudEnv::from_compile_time())
    }
}

#[derive(Clone, Serialize)]
struct CloudChangedPayload {
    data_changed: bool,
}

/// Production notifier: emits the `cloud-changed` Tauri event.
pub struct TauriNotifier {
    app: tauri::AppHandle,
}

impl TauriNotifier {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl CloudNotifier for TauriNotifier {
    fn cloud_changed(&self, data_changed: bool) {
        let _ = self
            .app
            .emit("cloud-changed", CloudChangedPayload { data_changed });
    }
}

#[derive(Debug, Deserialize)]
pub struct PermissionPayload {
    #[serde(default)]
    pub adult: bool,
    #[serde(default)]
    pub health: bool,
    #[serde(default)]
    pub phrase_loss: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateAccountPayload {
    #[serde(default)]
    pub answers: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct EnterPhrasePayload {
    #[serde(default)]
    pub phrase: String,
}

#[tauri::command]
pub fn cloud_status(state: State<'_, AppState>) -> CloudStatusDto {
    state.cloud.status()
}

#[tauri::command]
pub async fn cloud_sign_in(
    state: State<'_, AppState>,
    payload: PermissionPayload,
) -> Result<SignInDto, String> {
    let cloud = state.cloud.clone();
    cloud
        .sign_in(payload.adult, payload.health, payload.phrase_loss)
        .await
}

#[tauri::command]
pub async fn cloud_create(
    state: State<'_, AppState>,
    payload: CreateAccountPayload,
) -> Result<CloudStatusDto, String> {
    let cloud = state.cloud.clone();
    cloud.create(payload.answers).await
}

#[tauri::command]
pub async fn cloud_enter(
    state: State<'_, AppState>,
    payload: EnterPhrasePayload,
) -> Result<CloudStatusDto, String> {
    let cloud = state.cloud.clone();
    cloud.enter(payload.phrase).await
}

#[tauri::command]
pub async fn cloud_cancel_setup(state: State<'_, AppState>) -> Result<CloudStatusDto, String> {
    let cloud = state.cloud.clone();
    cloud.cancel_setup().await
}

#[tauri::command]
pub async fn cloud_sync_now(state: State<'_, AppState>) -> Result<CloudStatusDto, String> {
    let cloud = state.cloud.clone();
    cloud.sync_now().await
}

#[tauri::command]
pub async fn cloud_sign_out(state: State<'_, AppState>) -> Result<CloudStatusDto, String> {
    let cloud = state.cloud.clone();
    cloud.sign_out().await
}

#[tauri::command]
pub async fn cloud_delete_account(state: State<'_, AppState>) -> Result<CloudStatusDto, String> {
    let cloud = state.cloud.clone();
    cloud.delete_account().await
}

/// Starts the Android Google Sign-In plugin (no ACL grant) and the cloud worker.
pub fn start_worker(
    app: &tauri::AppHandle,
    db_path: std::path::PathBuf,
    photos_dir: std::path::PathBuf,
    data_dir: std::path::PathBuf,
    vault: std::sync::Arc<dyn crate::secrets::SecretVault>,
) -> Result<CloudService, String> {
    let google: std::sync::Arc<dyn google_plugin::GoogleSignIn> = {
        #[cfg(target_os = "android")]
        {
            if let Some(handle) = app.try_state::<google_plugin::GoogleSignInHandle>() {
                std::sync::Arc::new(google_plugin::AndroidGoogleSignIn::new(handle.0.clone()))
            } else {
                std::sync::Arc::new(google_plugin::UnavailableGoogleSignIn)
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = app;
            std::sync::Arc::new(google_plugin::UnavailableGoogleSignIn)
        }
    };
    let config = CloudConfig::built();
    let notifier = std::sync::Arc::new(TauriNotifier::new(app.clone()));
    let worker_config = WorkerConfig::production(
        db_path,
        photos_dir,
        data_dir,
        vault,
        config,
        google,
        notifier,
    );
    CloudService::start(worker_config)
}
