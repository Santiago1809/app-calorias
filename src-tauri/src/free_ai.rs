//! Free AI for sôma (S45): independent Google session in the device vault,
//! server-side consent and activation commands. Tokens never leave the vault
//! except on the HTTPS request to the Edge function.

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use calorias_core::adapters::{AiRecognizer, build_soma_recognizer};
use calorias_core::adapters::sqlite::MealLog;
use calorias_core::recognition::AiProvider;
use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::AppState;
use crate::backend::PROVIDER_SETTING;
use crate::cloud::auth::{AuthError, AuthHttp, CloudSession, random_nonce_hex, sha256_hex};
use crate::cloud::google_plugin::{GoogleSignIn, GoogleSignInError};
use crate::cloud::{CONSENT_VERSION, CloudConfig};
use crate::secrets::{SecretVault, VaultError};

pub const FREE_AI_SESSION_ENTRY: &str = "free_ai.session";
/// S48: when false, only people with saved provider `soma` or a usable session
/// keep the free AI. Reopening is flipping this constant and free_ai_open().
pub const FREE_AI_OPEN: bool = false;
pub const FREE_AI_CLOSED_MESSAGE: &str =
    "La IA gratis no está disponible por ahora. Usa tu propia clave en Ajustes.";
const REFRESH_MARGIN_MS: i64 = 60_000;
const FREE_AI_ACTIVATE_MESSAGE: &str = "Activa otra vez la IA gratis en Ajustes.";
const FREE_AI_UPSTREAM_MESSAGE: &str = "La IA no respondió. Intenta de nuevo.";
const FREE_AI_UNAVAILABLE_MESSAGE: &str =
    "La IA gratis de sôma no está disponible en esta versión.";
const FREE_AI_VAULT_MESSAGE: &str =
    "No pude acceder a la bóveda de este teléfono. Inténtalo de nuevo.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreeAiStatusDto {
    pub available: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeAiSessionError {
    NotActive,
    Rejected,
    Network,
    Vault,
}

impl FreeAiSessionError {
    pub fn message_es(self) -> &'static str {
        match self {
            FreeAiSessionError::NotActive | FreeAiSessionError::Rejected => FREE_AI_ACTIVATE_MESSAGE,
            FreeAiSessionError::Network => FREE_AI_UPSTREAM_MESSAGE,
            FreeAiSessionError::Vault => FREE_AI_VAULT_MESSAGE,
        }
    }
}

fn store_session(vault: &dyn SecretVault, session: &CloudSession) -> Result<(), VaultError> {
    let encoded = zeroize::Zeroizing::new(
        serde_json::to_string(session).map_err(|_| VaultError::Temporary)?,
    );
    vault.set(FREE_AI_SESSION_ENTRY, &encoded)
}

fn load_session(vault: &dyn SecretVault) -> Result<Option<CloudSession>, VaultError> {
    match vault.get(FREE_AI_SESSION_ENTRY) {
        Ok(secret) => {
            let parsed: CloudSession = serde_json::from_str(secret.as_str())
                .map_err(|_| VaultError::PermanentlyUndecryptable)?;
            Ok(Some(parsed))
        }
        Err(VaultError::NotFound) => Ok(None),
        Err(err) => Err(err),
    }
}

fn delete_session(vault: &dyn SecretVault) -> Result<(), VaultError> {
    match vault.delete(FREE_AI_SESSION_ENTRY) {
        Ok(()) | Err(VaultError::NotFound) => Ok(()),
        Err(err) => Err(err),
    }
}

fn session_is_usable(session: &CloudSession) -> bool {
    !session.signed_out
        && !session.access_token.trim().is_empty()
        && !session.refresh_token.trim().is_empty()
}

struct FreeAiInner {
    config: Option<CloudConfig>,
    vault: Arc<dyn SecretVault>,
    google: Arc<dyn GoogleSignIn>,
    auth: Option<AuthHttp>,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    open: bool,
    refresh_lock: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
pub struct FreeAiService {
    inner: Arc<FreeAiInner>,
}

impl FreeAiService {
    pub fn new(
        config: Option<CloudConfig>,
        vault: Arc<dyn SecretVault>,
        google: Arc<dyn GoogleSignIn>,
        clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    ) -> Self {
        Self::with_open(config, vault, google, clock, FREE_AI_OPEN)
    }

    #[cfg(test)]
    pub fn new_open(
        config: Option<CloudConfig>,
        vault: Arc<dyn SecretVault>,
        google: Arc<dyn GoogleSignIn>,
        clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    ) -> Self {
        Self::with_open(config, vault, google, clock, true)
    }

    #[cfg(test)]
    pub fn new_closed(
        config: Option<CloudConfig>,
        vault: Arc<dyn SecretVault>,
        google: Arc<dyn GoogleSignIn>,
        clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    ) -> Self {
        Self::with_open(config, vault, google, clock, false)
    }

    fn with_open(
        config: Option<CloudConfig>,
        vault: Arc<dyn SecretVault>,
        google: Arc<dyn GoogleSignIn>,
        clock: Arc<dyn Fn() -> i64 + Send + Sync>,
        open: bool,
    ) -> Self {
        let auth = config
            .as_ref()
            .and_then(|config| AuthHttp::new(&config.url, &config.publishable_key).ok());
        Self {
            inner: Arc::new(FreeAiInner {
                config,
                vault,
                google,
                auth,
                clock,
                open,
                refresh_lock: tokio::sync::Mutex::new(()),
            }),
        }
    }

    pub fn is_open(&self) -> bool {
        self.inner.open
    }

    fn cloud_configured(&self) -> bool {
        self.inner.config.is_some() && self.inner.auth.is_some()
    }

    pub fn session_usable(&self) -> bool {
        matches!(
            load_session(self.inner.vault.as_ref()),
            Ok(Some(session)) if session_is_usable(&session)
        )
    }

    pub fn available_with_session(&self, saved_provider: Option<&str>, session_usable: bool) -> bool {
        if !self.cloud_configured() {
            return false;
        }
        if self.inner.open {
            return true;
        }
        saved_provider.and_then(AiProvider::parse) == Some(AiProvider::Soma) || session_usable
    }

    pub fn production(vault: Arc<dyn SecretVault>, google: Arc<dyn GoogleSignIn>) -> Self {
        Self::new(
            CloudConfig::built(),
            vault,
            google,
            Arc::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0)
            }),
        )
    }

    pub fn available(&self, saved_provider: Option<&str>) -> bool {
        if !self.cloud_configured() {
            return false;
        }
        if self.inner.open {
            return true;
        }
        if saved_provider.and_then(AiProvider::parse) == Some(AiProvider::Soma) {
            return true;
        }
        self.session_usable()
    }

    pub fn status(&self, saved_provider: Option<&str>) -> FreeAiStatusDto {
        let active = self.session_usable();
        FreeAiStatusDto {
            available: self.available_with_session(saved_provider, active),
            active,
        }
    }

    fn now_ms(&self) -> i64 {
        (self.inner.clock)()
    }

    fn require_config(&self) -> Result<&CloudConfig, String> {
        if !self.cloud_configured() {
            return Err(FREE_AI_UNAVAILABLE_MESSAGE.to_string());
        }
        self.inner
            .config
            .as_ref()
            .ok_or_else(|| FREE_AI_UNAVAILABLE_MESSAGE.to_string())
    }

    /// Refuses before Google sign-in when closed and this person is not
    /// entitled to the free AI (S48).
    pub async fn activate_for(
        &self,
        saved_provider: Option<&str>,
        adult: bool,
        health: bool,
    ) -> Result<FreeAiStatusDto, String> {
        if !self.available(saved_provider) {
            return Err(if self.inner.open {
                FREE_AI_UNAVAILABLE_MESSAGE
            } else {
                FREE_AI_CLOSED_MESSAGE
            }
            .to_string());
        }
        self.activate(adult, health).await
    }

    /// Sends Google, exchanges the ID token and records consent on the server.
    /// The session is stored only after `free_ai_accept` succeeds.
    pub async fn activate(&self, adult: bool, health: bool) -> Result<FreeAiStatusDto, String> {
        if !(adult && health) {
            return Err(
                "Marca las dos casillas: edad y autorización para enviar lo que pidas analizar."
                    .to_string(),
            );
        }
        let config = self.require_config()?.clone();
        let auth = self
            .inner
            .auth
            .as_ref()
            .ok_or_else(|| FREE_AI_UNAVAILABLE_MESSAGE.to_string())?;
        let raw_nonce = random_nonce_hex()
            .map_err(|_| "No pude iniciar el acceso con Google. Inténtalo de nuevo.".to_string())?;
        let hashed_nonce = sha256_hex(raw_nonce.as_bytes());
        let google = self.inner.google.clone();
        let client_id = config.google_client_id.clone();
        let id_token = tokio::task::spawn_blocking(move || {
            google.id_token(&client_id, &hashed_nonce)
        })
        .await
        .map_err(|_| "No pude iniciar el acceso con Google. Inténtalo de nuevo.".to_string())?
        .map_err(|err: GoogleSignInError| err.message_es().to_string())?;
        let session = auth
            .exchange_google(&id_token, &raw_nonce, self.now_ms())
            .await
            .map_err(|err| err.message_es())?;
        if let Err(err) = auth
            .accept_free_ai(&session.access_token, CONSENT_VERSION, adult)
            .await
        {
            if matches!(err, AuthError::Region | AuthError::Closed) {
                let _ = delete_session(self.inner.vault.as_ref());
            }
            return Err(err.message_es());
        }
        store_session(self.inner.vault.as_ref(), &session)
            .map_err(|_| "No pude guardar la sesión de la IA gratis en este teléfono.".to_string())?;
        Ok(self.status(None))
    }

    /// Activates the free AI and leaves it as the selected provider. If
    /// accepting fails, nothing is stored; if setting the provider fails, the
    /// freshly stored session is removed.
    #[allow(dead_code)]
    pub async fn activate_with_provider(
        &self,
        log: &Mutex<MealLog>,
        adult: bool,
        health: bool,
    ) -> Result<FreeAiStatusDto, String> {
        let status = self.activate(adult, health).await?;
        let saved = {
            let mut guard = log
                .lock()
                .map_err(|_| "No pude acceder al registro local.".to_string())?;
            guard
                .set_setting(PROVIDER_SETTING, "soma")
                .map_err(|err| format!("No pude guardar el proveedor: {err}"))
        };
        if let Err(message) = saved {
            let _ = self.clear_session().await;
            return Err(message);
        }
        let _ = status;
        Ok(self.status(Some("soma")))
    }

    /// Calls `free_ai_forget` and deletes the local session only on success.
    pub async fn deactivate(&self, saved_provider: Option<&str>) -> Result<FreeAiStatusDto, String> {
        self.require_config()?;
        match load_session(self.inner.vault.as_ref()) {
            Ok(Some(session)) if session_is_usable(&session) => {}
            Ok(_) => {
                return Ok(self.status(saved_provider));
            }
            Err(VaultError::PermanentlyUndecryptable) => {
                let _ = self.clear_session().await;
                return Ok(self.status(saved_provider));
            }
            Err(_) => return Err(FREE_AI_VAULT_MESSAGE.to_string()),
        }
        let auth = self
            .inner
            .auth
            .as_ref()
            .ok_or_else(|| FREE_AI_UNAVAILABLE_MESSAGE.to_string())?;
        let refreshed = match self.ensure_session(None).await {
            Ok(session) => session,
            Err(FreeAiSessionError::NotActive | FreeAiSessionError::Rejected) => {
                return Err(FREE_AI_ACTIVATE_MESSAGE.to_string());
            }
            Err(_) => return Err("No pude desactivar la IA gratis. Inténtalo de nuevo.".to_string()),
        };
        if let Err(err) = auth.forget_free_ai(&refreshed.access_token).await {
            return Err(match err {
                AuthError::Network | AuthError::Server => {
                    "No pude desactivar la IA gratis. Revisa tu conexión.".to_string()
                }
                _ => "No pude desactivar la IA gratis. Inténtalo de nuevo.".to_string(),
            });
        }
        delete_session(self.inner.vault.as_ref())
            .map_err(|_| "No pude borrar la sesión de la IA gratis en este teléfono.".to_string())?;
        Ok(self.status(saved_provider))
    }

    async fn ensure_session(
        &self,
        failed_access_token: Option<&str>,
    ) -> Result<CloudSession, FreeAiSessionError> {
        let _guard = self.inner.refresh_lock.lock().await;
        let current = match load_session(self.inner.vault.as_ref()) {
            Ok(Some(session)) => session,
            Ok(None) => return Err(FreeAiSessionError::NotActive),
            Err(VaultError::PermanentlyUndecryptable) => {
                let _ = delete_session(self.inner.vault.as_ref());
                return Err(FreeAiSessionError::NotActive);
            }
            Err(_) => return Err(FreeAiSessionError::Vault),
        };
        if !session_is_usable(&current) {
            let _ = delete_session(self.inner.vault.as_ref());
            return Err(FreeAiSessionError::NotActive);
        }
        let now = self.now_ms();
        let needs_refresh = match failed_access_token {
            Some(failed) => current.access_token == failed,
            None => now.saturating_add(REFRESH_MARGIN_MS) >= current.expires_at_ms,
        };
        if !needs_refresh {
            return Ok(current);
        }
        let auth = self
            .inner
            .auth
            .as_ref()
            .ok_or(FreeAiSessionError::NotActive)?;
        match auth.refresh(&current, now).await {
            Ok(updated) => {
                if updated.user_id != current.user_id || !session_is_usable(&updated) {
                    let _ = delete_session(self.inner.vault.as_ref());
                    return Err(FreeAiSessionError::Rejected);
                }
                store_session(self.inner.vault.as_ref(), &updated).map_err(|_| {
                    FreeAiSessionError::Vault
                })?;
                Ok(updated)
            }
            Err(AuthError::Rejected) => {
                let _ = delete_session(self.inner.vault.as_ref());
                Err(FreeAiSessionError::Rejected)
            }
            Err(_) => Err(FreeAiSessionError::Network),
        }
    }

    /// Returns a usable access token, refreshing once under a single lock.
    #[allow(dead_code)]
    pub async fn access_token(&self) -> Result<String, FreeAiSessionError> {
        self.ensure_session(None)
            .await
            .map(|session| session.access_token.clone())
    }

    fn build_recognizer(&self, token: &str) -> Result<AiRecognizer, FreeAiSessionError> {
        let config = self
            .inner
            .config
            .as_ref()
            .ok_or(FreeAiSessionError::NotActive)?;
        let base = format!("{}/functions/v1/free-ai", config.url.trim_end_matches('/'));
        Ok(build_soma_recognizer(
            base,
            &config.publishable_key,
            token,
            "soma",
        ))
    }

    pub async fn soma_recognizer(
        &self,
    ) -> Result<(AiRecognizer, String), FreeAiSessionError> {
        let session = self.ensure_session(None).await?;
        let recognizer = self.build_recognizer(&session.access_token)?;
        Ok((recognizer, session.access_token.clone()))
    }

    /// After a 401, re-read the vault and refresh only if nobody else already
    /// rotated the token; a concurrent refresh cannot consume the token twice.
    pub async fn refreshed_recognizer(
        &self,
        failed_access_token: &str,
    ) -> Result<(AiRecognizer, String), FreeAiSessionError> {
        let session = self.ensure_session(Some(failed_access_token)).await?;
        let recognizer = self.build_recognizer(&session.access_token)?;
        Ok((recognizer, session.access_token.clone()))
    }

    pub async fn clear_session(&self) -> Result<(), String> {
        let _guard = self.inner.refresh_lock.lock().await;
        delete_session(self.inner.vault.as_ref()).map_err(|_| FREE_AI_VAULT_MESSAGE.to_string())
    }
}

pub fn production_for(app: &tauri::AppHandle, vault: Arc<dyn SecretVault>) -> FreeAiService {
    let google: Arc<dyn GoogleSignIn> = {
        #[cfg(target_os = "android")]
        {
            use tauri::Manager;
            if let Some(handle) = app.try_state::<crate::cloud::google_plugin::GoogleSignInHandle>()
            {
                Arc::new(crate::cloud::google_plugin::AndroidGoogleSignIn::new(handle.0.clone()))
            } else {
                Arc::new(crate::cloud::google_plugin::UnavailableGoogleSignIn)
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = app;
            Arc::new(crate::cloud::google_plugin::UnavailableGoogleSignIn)
        }
    };
    FreeAiService::production(vault, google)
}

#[derive(Debug, Deserialize)]
pub struct FreeAiActivatePayload {
    #[serde(default)]
    pub adult: bool,
    #[serde(default)]
    pub health: bool,
}

async fn saved_provider_from_db(app: &tauri::AppHandle) -> Result<Option<String>, String> {
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let log = state
            .log
            .lock()
            .map_err(|_| "No pude acceder al registro local.".to_string())?;
        log.get_setting(PROVIDER_SETTING)
            .map_err(|err| format!("No pude leer los ajustes guardados: {err}"))
    })
    .await
    .map_err(|err| format!("No pude leer los ajustes guardados: {err}"))?
}

#[tauri::command]
pub async fn free_ai_status(app: tauri::AppHandle) -> Result<FreeAiStatusDto, String> {
    // Reading the vault waits for the Android plugin: never on the main thread.
    let app_state = app.clone();
    tokio::task::spawn_blocking(
        move || -> Result<FreeAiStatusDto, String> {
            let state = app_state.state::<AppState>();
            let saved = {
                let log = state
                    .log
                    .lock()
                    .map_err(|_| "No pude acceder al registro local.".to_string())?;
                log.get_setting(PROVIDER_SETTING)
                    .map_err(|err| format!("No pude leer los ajustes guardados: {err}"))?
            };
            Ok(state.free_ai.status(saved.as_deref()))
        },
    )
    .await
    .map_err(|_| FREE_AI_VAULT_MESSAGE.to_string())?
}

#[tauri::command]
pub async fn free_ai_activate(
    app: tauri::AppHandle,
    payload: FreeAiActivatePayload,
) -> Result<FreeAiStatusDto, String> {
    let service = app.state::<AppState>().free_ai.clone();
    let open = service.is_open();
    let app_for_check = app.clone();
    let (saved_provider, allowed) =
        tokio::task::spawn_blocking(move || -> Result<(Option<String>, bool), String> {
            let state = app_for_check.state::<AppState>();
            let saved = {
                let log = state
                    .log
                    .lock()
                    .map_err(|_| "No pude acceder al registro local.".to_string())?;
                log.get_setting(PROVIDER_SETTING)
                    .map_err(|err| format!("No pude leer los ajustes guardados: {err}"))?
            };
            let allowed = state.free_ai.available(saved.as_deref());
            Ok((saved, allowed))
        })
        .await
        .map_err(|err| format!("No pude leer los ajustes guardados: {err}"))??;
    if !allowed {
        return Err(if open {
            FREE_AI_UNAVAILABLE_MESSAGE
        } else {
            FREE_AI_CLOSED_MESSAGE
        }
        .to_string());
    }
    if !(payload.adult && payload.health) {
        return Err(
            "Marca las dos casillas: edad y autorización para enviar lo que pidas analizar."
                .to_string(),
        );
    }
    let status = service
        .activate_for(saved_provider.as_deref(), payload.adult, payload.health)
        .await?;
    let app_for_save = app.clone();
    let saved = tokio::task::spawn_blocking(move || {
        let state = app_for_save.state::<AppState>();
        let mut log = state
            .log
            .lock()
            .map_err(|_| "No pude acceder al registro local.".to_string())?;
        log.set_setting(PROVIDER_SETTING, "soma")
            .map_err(|err| format!("No pude guardar el proveedor: {err}"))
    })
    .await
    .map_err(|err| format!("No pude guardar el proveedor: {err}"))?;
    if let Err(message) = saved {
        let _ = service.clear_session().await;
        return Err(message);
    }
    let app_state = app.state::<AppState>();
    app_state.cloud.kick();
    Ok(status)
}

#[tauri::command]
pub async fn free_ai_deactivate(app: tauri::AppHandle) -> Result<FreeAiStatusDto, String> {
    let service = app.state::<AppState>().free_ai.clone();
    let saved = saved_provider_from_db(&app).await?;
    let status = service.deactivate(saved.as_deref()).await?;
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::{InMemoryVault, SecretVault};
    use serde_json::{Value, json};
    use std::collections::{HashMap, VecDeque};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[derive(Default)]
    struct MockState {
        refresh_tokens: HashMap<String, String>,
        next_refresh: u64,
        access_counter: u64,
        refresh_count: usize,
        refresh_faults: VecDeque<MockFault>,
        accept_faults: VecDeque<MockFault>,
        forget_faults: VecDeque<MockFault>,
        accept_version: Option<String>,
        forget_count: usize,
        chat_calls: usize,
        chat_faults: VecDeque<MockFault>,
        captured: Vec<(String, HashMap<String, String>, Value)>,
        issued_access: Vec<String>,
    }

    #[derive(Clone, Debug)]
    enum MockFault {
        Drop,
        Status(u16),
        Json(u16, Value),
    }

    struct MockCloud {
        url: String,
        state: Arc<Mutex<MockState>>,
        stop: Arc<AtomicBool>,
        join: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for MockCloud {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }

    impl MockCloud {
        fn new() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let addr = listener.local_addr().unwrap();
            let state = Arc::new(Mutex::new(MockState::default()));
            let stop = Arc::new(AtomicBool::new(false));
            let state_thread = state.clone();
            let stop_thread = stop.clone();
            let join = std::thread::spawn(move || {
                while !stop_thread.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let state = state_thread.clone();
                            std::thread::spawn(move || handle(stream, state));
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                url: format!("http://127.0.0.1:{}", addr.port()),
                state,
                stop,
                join: Some(join),
            }
        }

        fn config(&self) -> CloudConfig {
            CloudConfig {
                url: self.url.clone(),
                publishable_key: "publishable-test-key".to_string(),
                google_client_id: "web-client.apps.googleusercontent.com".to_string(),
            }
        }
    }

    struct FakeGoogle {
        script: Mutex<VecDeque<Result<String, GoogleSignInError>>>,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl FakeGoogle {
        fn new() -> Self {
            Self {
                script: Mutex::new(VecDeque::new()),
                calls: std::sync::atomic::AtomicUsize::new(0),
            }
        }
        fn push(&self, result: Result<String, GoogleSignInError>) {
            self.script.lock().unwrap().push_back(result);
        }
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl GoogleSignIn for FakeGoogle {
        fn id_token(
            &self,
            _client_id: &str,
            _hashed_nonce_hex: &str,
        ) -> Result<String, GoogleSignInError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.script
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(GoogleSignInError::Other))
        }
    }

    fn handle(mut stream: std::net::TcpStream, state: Arc<Mutex<MockState>>) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let header_end = loop {
            match stream.read(&mut tmp) {
                Ok(0) => return,
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos;
                    }
                }
                Err(_) => return,
            }
        };
        let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
        let mut lines = head.lines();
        let request_line = lines.next().unwrap_or("");
        let method = request_line.split_whitespace().next().unwrap_or("");
        let path = request_line.split_whitespace().nth(1).unwrap_or("");
        let mut headers = HashMap::new();
        for line in lines {
            if let Some((key, value)) = line.split_once(':') {
                headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
            }
        }
        let content_length = headers
            .get("content-length")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let body_start = header_end + 4;
        while buf.len() < body_start + content_length {
            match stream.read(&mut tmp) {
                Ok(0) | Err(_) => break,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
            }
        }
        let end = buf.len().min(body_start + content_length);
        let body: Value = serde_json::from_slice(&buf[body_start..end]).unwrap_or(Value::Null);
        let (status, response_body) = {
            let mut st = state.lock().unwrap();
            st.captured
                .push((path.to_string(), headers.clone(), body.clone()));
            if path.starts_with("/auth/v1/token?grant_type=id_token") {
                st.access_counter += 1;
                let access = format!("access-{}", st.access_counter);
                st.next_refresh += 1;
                let refresh = format!("refresh-{}", st.next_refresh);
                st.refresh_tokens.insert(
                    refresh.clone(),
                    "user-1\u{0}correo@ejemplo.com".to_string(),
                );
                st.issued_access.push(access.clone());
                (
                    200,
                    json!({
                        "access_token": access,
                        "refresh_token": refresh,
                        "expires_in": 3600,
                        "user": { "id": "user-1", "email": "correo@ejemplo.com" }
                    }),
                )
            } else if path.starts_with("/auth/v1/token?grant_type=refresh_token") {
                st.refresh_count += 1;
                if let Some(fault) = st.refresh_faults.pop_front() {
                    match fault {
                        MockFault::Drop => return,
                        MockFault::Status(status) => (status, json!({"error":"fault"})),
                        MockFault::Json(status, body) => (status, body),
                    }
                } else {
                    let token = body
                        .get("refresh_token")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    match st.refresh_tokens.remove(token) {
                        Some(identity) => {
                            let (user_id, email) = identity.split_once('\u{0}').unwrap();
                            st.access_counter += 1;
                            let access = format!("access-{}", st.access_counter);
                            st.next_refresh += 1;
                            let refresh = format!("refresh-{}", st.next_refresh);
                            st.refresh_tokens
                                .insert(refresh.clone(), identity.clone());
                            st.issued_access.push(access.clone());
                            (
                                200,
                                json!({
                                    "access_token": access,
                                    "refresh_token": refresh,
                                    "expires_in": 3600,
                                    "user": { "id": user_id, "email": email }
                                }),
                            )
                        }
                        None => (401, json!({"error":"invalid_grant"})),
                    }
                }
            } else if path == "/rest/v1/rpc/free_ai_accept" {
                if let Some(fault) = st.accept_faults.pop_front() {
                    match fault {
                        MockFault::Drop => return,
                        MockFault::Status(status) => (status, json!({"error":"fault"})),
                        MockFault::Json(status, body) => (status, body),
                    }
                } else {
                    st.accept_version = body
                        .get("p_version")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    (204, Value::Null)
                }
            } else if path == "/rest/v1/rpc/free_ai_forget" {
                st.forget_count += 1;
                if let Some(fault) = st.forget_faults.pop_front() {
                    match fault {
                        MockFault::Drop => return,
                        MockFault::Status(status) => (status, json!({"error":"fault"})),
                        MockFault::Json(status, body) => (status, body),
                    }
                } else {
                    (204, Value::Null)
                }
            } else if path == "/functions/v1/free-ai/chat/completions" {
                st.chat_calls += 1;
                if let Some(fault) = st.chat_faults.pop_front() {
                    match fault {
                        MockFault::Drop => return,
                        MockFault::Status(status) => (status, json!({"error":"fault"})),
                        MockFault::Json(status, body) => (status, body),
                    }
                } else {
                    (
                        200,
                        json!({
                            "choices": [{
                                "finish_reason": "stop",
                                "message": {
                                    "role": "assistant",
                                    "content": json!({
                                        "items": [{
                                            "name": "Arroz",
                                            "grams": 150,
                                            "unit": "g",
                                            "kcal": 195,
                                            "protein_g": 4,
                                            "carbs_g": 42,
                                            "fat_g": 0.4
                                        }]
                                    }).to_string()
                                }
                            }]
                        }),
                    )
                }
            } else {
                let _ = method;
                (404, json!({"error":"not_found"}))
            }
        };
        let reason = match status {
            200 => "OK",
            204 => "No Content",
            401 => "Unauthorized",
            403 => "Forbidden",
            503 => "Service Unavailable",
            _ => "Error",
        };
        let body_text = if status == 204 {
            String::new()
        } else {
            response_body.to_string()
        };
        let response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_text}",
            body_text.len()
        );
        let _ = stream.write_all(response.as_bytes());
    }

    fn vault_session(vault: &InMemoryVault, access: &str, refresh: &str, expires_at_ms: i64) {
        vault
            .set(
                FREE_AI_SESSION_ENTRY,
                &json!({
                    "access_token": access,
                    "refresh_token": refresh,
                    "expires_at_ms": expires_at_ms,
                    "user_id": "user-1",
                    "email": "correo@ejemplo.com",
                    "signed_out": false
                })
                .to_string(),
            )
            .unwrap();
    }

    struct Fixture {
        mock: MockCloud,
        google: Arc<FakeGoogle>,
        vault: Arc<InMemoryVault>,
        service: FreeAiService,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_open(true)
        }

        fn closed() -> Self {
            Self::with_open(false)
        }

        fn with_open(open: bool) -> Self {
            let mock = MockCloud::new();
            let google = Arc::new(FakeGoogle::new());
            let now = Arc::new(Mutex::new(1_000_000));
            let vault = Arc::new(InMemoryVault::new());
            let clock = now.clone();
            let config = Some(mock.config());
            let service = if open {
                FreeAiService::new_open(
                    config,
                    vault.clone(),
                    google.clone(),
                    Arc::new(move || *clock.lock().unwrap()),
                )
            } else {
                FreeAiService::new_closed(
                    config,
                    vault.clone(),
                    google.clone(),
                    Arc::new(move || *clock.lock().unwrap()),
                )
            };
            let _ = now;
            Self {
                mock,
                google,
                vault,
                service,
            }
        }
    }

    #[tokio::test]
    async fn concurrent_requests_share_one_refresh_and_never_lose_the_session() {
        let fx = Fixture::new();
        fx.vault
            .set(
                FREE_AI_SESSION_ENTRY,
                &json!({
                    "access_token": "old-access",
                    "refresh_token": "single-use-refresh",
                    "expires_at_ms": 1_000_000 + 30_000,
                    "user_id": "user-1",
                    "email": "correo@ejemplo.com",
                    "signed_out": false
                })
                .to_string(),
            )
            .unwrap();
        fx.mock
            .state
            .lock()
            .unwrap()
            .refresh_tokens
            .insert(
                "single-use-refresh".into(),
                "user-1\u{0}correo@ejemplo.com".into(),
            );
        let (a, b) = tokio::join!(
            fx.service.access_token(),
            fx.service.access_token(),
        );
        let a = a.expect("first token");
        let b = b.expect("second token");
        assert_eq!(a, b);
        assert_ne!(a, "old-access");
        assert_eq!(fx.mock.state.lock().unwrap().refresh_count, 1);
        let stored = load_session(fx.vault.as_ref()).unwrap().unwrap();
        assert_eq!(stored.access_token, a);
        assert_ne!(stored.refresh_token, "single-use-refresh");
        assert!(fx.service.status(None).active);
    }

    #[tokio::test]
    async fn network_failure_keeps_the_session_and_rejection_clears_it() {
        let fx = Fixture::new();
        vault_session(&fx.vault, "old-access", "refresh-keep", 1_000_000);
        fx.mock
            .state
            .lock()
            .unwrap()
            .refresh_tokens
            .insert("refresh-keep".into(), "user-1\u{0}correo@ejemplo.com".into());
        fx.mock
            .state
            .lock()
            .unwrap()
            .refresh_faults
            .push_back(MockFault::Drop);
        let err = fx.service.access_token().await.unwrap_err();
        assert_eq!(err.message_es(), FREE_AI_UPSTREAM_MESSAGE);
        assert!(load_session(fx.vault.as_ref()).unwrap().is_some());
        assert!(fx.service.status(None).active);

        for status in [400u16, 401, 403] {
            let fx = Fixture::new();
            vault_session(&fx.vault, "old-access", "refresh-bad", 1_000_000);
            fx.mock
                .state
                .lock()
                .unwrap()
                .refresh_tokens
                .insert("refresh-bad".into(), "user-1\u{0}correo@ejemplo.com".into());
            fx.mock
                .state
                .lock()
                .unwrap()
                .refresh_faults
                .push_back(MockFault::Status(status));
            let err = fx.service.access_token().await.unwrap_err();
            assert_eq!(err, FreeAiSessionError::Rejected, "status {status}");
            assert_eq!(err.message_es(), FREE_AI_ACTIVATE_MESSAGE);
            assert!(load_session(fx.vault.as_ref()).unwrap().is_none(), "status {status}");
            assert!(!fx.service.status(None).active);
            assert!(!err.message_es().contains("old-access"));
            assert!(!err.message_es().contains("refresh-bad"));
        }
    }

    #[tokio::test]
    async fn activation_stores_session_only_after_accept_and_uses_shared_consent_version() {
        let fx = Fixture::new();
        fx.google.push(Ok("id-token-secret".into()));
        fx.mock
            .state
            .lock()
            .unwrap()
            .accept_faults
            .push_back(MockFault::Drop);
        let db_path = std::env::temp_dir().join(format!(
            "soma-free-ai-test-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", db_path.display()));
        }
        let log = Mutex::new(MealLog::open(&db_path).unwrap());
        let err = fx
            .service
            .activate_with_provider(&log, true, true)
            .await
            .unwrap_err();
        assert!(!err.contains("id-token-secret"));
        assert!(load_session(fx.vault.as_ref()).unwrap().is_none());
        assert_eq!(
            log.lock().unwrap().get_setting(PROVIDER_SETTING).unwrap(),
            None
        );
        assert!(!fx.service.status(None).active);

        fx.google.push(Ok("id-token-secret".into()));
        let status = fx
            .service
            .activate_with_provider(&log, true, true)
            .await
            .unwrap();
        assert!(status.available && status.active);
        {
            let st = fx.mock.state.lock().unwrap();
            assert_eq!(st.accept_version.as_deref(), Some(CONSENT_VERSION));
        }
        assert_eq!(CONSENT_VERSION, "2026-12-v4");
        let session = load_session(fx.vault.as_ref()).unwrap().unwrap();
        assert!(!format!("{session:?}").contains(&session.access_token));
        let dto_json = serde_json::to_string(&status).unwrap();
        assert!(!dto_json.contains(&session.access_token));
        assert!(!dto_json.contains("id-token-secret"));
        assert_eq!(
            log.lock().unwrap().get_setting(PROVIDER_SETTING).unwrap().as_deref(),
            Some("soma")
        );
        // No token is stored in SQLite or backup allowlist.
        let db_dump = {
            let guard = log.lock().unwrap();
            serde_json::to_string(&guard.get_setting("free_ai.session").unwrap()).unwrap()
        };
        assert!(!db_dump.contains(&session.access_token));
        assert!(
            !calorias_core::backup::SETTINGS_ALLOWLIST
                .iter()
                .any(|key| key.contains("free_ai"))
        );
        assert!(load_session(fx.vault.as_ref()).is_ok());
        drop(log);
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", db_path.display()));
        }
        // Activation requires both checkboxes.
        let err = fx.service.activate(false, true).await.unwrap_err();
        assert!(err.contains("casillas"));
    }

    #[tokio::test]
    async fn deactivation_failure_is_reported_and_keeps_session_then_success_deletes_it() {
        let fx = Fixture::new();
        vault_session(&fx.vault, "access-keep", "refresh-keep", 9_000_000);
        fx.mock
            .state
            .lock()
            .unwrap()
            .forget_faults
            .push_back(MockFault::Status(503));
        let err = fx.service.deactivate(None).await.unwrap_err();
        assert!(err.contains("No pude desactivar"));
        assert!(load_session(fx.vault.as_ref()).unwrap().is_some());
        assert!(fx.service.status(None).active);

        let status = fx.service.deactivate(None).await.unwrap();
        assert!(!status.active);
        assert!(load_session(fx.vault.as_ref()).unwrap().is_none());
        assert_eq!(fx.mock.state.lock().unwrap().forget_count, 2);
    }

    #[tokio::test]
    async fn free_ai_request_uses_soma_endpoint_and_apikey_and_401_retries_once() {
        let fx = Fixture::new();
        vault_session(&fx.vault, "access-ok", "refresh-ok", 9_000_000);
        fx.mock
            .state
            .lock()
            .unwrap()
            .refresh_tokens
            .insert("refresh-ok".into(), "user-1\u{0}correo@ejemplo.com".into());
        let (recognizer, token) = fx.service.soma_recognizer().await.unwrap();
        assert_eq!(token, "access-ok");
        let items = recognizer.estimate_text("una arepa").await.unwrap();
        assert_eq!(items[0].name, "Arroz");
        {
            let st = fx.mock.state.lock().unwrap();
            assert_eq!(st.chat_calls, 1);
            let (path, headers, body) = st
                .captured
                .iter()
                .find(|(p, _, _)| p == "/functions/v1/free-ai/chat/completions")
                .unwrap();
            assert_eq!(path, "/functions/v1/free-ai/chat/completions");
            assert_eq!(
                headers.get("apikey").map(String::as_str),
                Some("publishable-test-key")
            );
            assert_eq!(
                headers.get("authorization").map(String::as_str),
                Some("Bearer access-ok")
            );
            assert!(body.pointer("/response_format/json_schema").is_some());
        }
        // Simulate a 401: the recognizer is refreshed once and succeeds.
        fx.mock
            .state
            .lock()
            .unwrap()
            .chat_faults
            .push_back(MockFault::Status(401));
        let (recognizer, token) = fx.service.soma_recognizer().await.unwrap();
        let err = recognizer.estimate_text("una arepa").await.unwrap_err();
        match err {
            calorias_core::recognition::RecognizeError::FreeAi { code, .. } => {
                assert_eq!(code, "unauthorized")
            }
            other => panic!("expected unauthorized, got {other:?}"),
        }
        let (retried, new_token) = fx
            .service
            .refreshed_recognizer(&token)
            .await
            .unwrap();
        assert_ne!(new_token, token);
        let items = retried.estimate_text("una arepa").await.unwrap();
        assert_eq!(items[0].name, "Arroz");
        assert_eq!(fx.mock.state.lock().unwrap().refresh_count, 1);
    }

    #[tokio::test]
    async fn missing_session_is_inactive_and_reports_s45_copy_without_tokens() {
        let fx = Fixture::new();
        assert_eq!(
            fx.service.status(None),
            FreeAiStatusDto {
                available: true,
                active: false
            }
        );
        let err = fx.service.access_token().await.unwrap_err();
        assert_eq!(err.message_es(), FREE_AI_ACTIVATE_MESSAGE);
        let unavailable = FreeAiService::new(
            None,
            fx.vault.clone(),
            fx.google.clone(),
            Arc::new(|| 0),
        );
        assert!(!unavailable.status(None).available);
        assert_eq!(
            unavailable.activate(true, true).await.unwrap_err(),
            FREE_AI_UNAVAILABLE_MESSAGE
        );
    }

    #[tokio::test]
    async fn region_rejection_on_activation_leaves_no_session_and_sets_no_provider() {
        let fx = Fixture::new();
        fx.google.push(Ok("id-token-region-secret".into()));
        fx.mock.state.lock().unwrap().accept_faults.push_back(MockFault::Json(
            200,
            json!({"accepted": false, "reason": "region"}),
        ));
        let db_path = std::env::temp_dir().join(format!(
            "soma-free-ai-region-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", db_path.display()));
        }
        let log = Mutex::new(MealLog::open(&db_path).unwrap());
        let err = fx
            .service
            .activate_with_provider(&log, true, true)
            .await
            .unwrap_err();
        assert_eq!(err, "sôma solo está disponible en Colombia por ahora.");
        assert!(!err.contains("id-token-region-secret"));
        assert!(load_session(fx.vault.as_ref()).unwrap().is_none());
        assert_eq!(
            log.lock().unwrap().get_setting(PROVIDER_SETTING).unwrap(),
            None
        );
        assert!(!fx.service.status(None).active);
        drop(log);
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", db_path.display()));
        }
    }

    #[tokio::test]
    async fn region_during_analysis_keeps_session_and_consent() {
        let fx = Fixture::new();
        vault_session(&fx.vault, "access-co", "refresh-co", 9_000_000);
        fx.mock.state.lock().unwrap().chat_faults.push_back(MockFault::Json(
            403,
            json!({
                "error": {
                    "code": "region",
                    "message": "sôma solo está disponible en Colombia por ahora."
                }
            }),
        ));
        let (recognizer, token) = fx.service.soma_recognizer().await.unwrap();
        let err = recognizer.estimate_text("una arepa").await.unwrap_err();
        match err {
            calorias_core::recognition::RecognizeError::FreeAi { code, message } => {
                assert_eq!(code, "region");
                assert_eq!(message, "sôma solo está disponible en Colombia por ahora.");
            }
            other => panic!("expected FreeAi region, got {other:?}"),
        }
        assert_eq!(token, "access-co");
        assert!(load_session(fx.vault.as_ref()).unwrap().is_some());
        assert!(fx.service.status(None).active);
        assert_eq!(fx.mock.state.lock().unwrap().refresh_count, 0);
    }


    #[tokio::test]
    async fn s48_closed_rejects_before_google_and_accept_closed_clears_session() {
        let fx = Fixture::closed();
        let err = fx
            .service
            .activate_for(Some("gemini"), true, true)
            .await
            .unwrap_err();
        assert_eq!(err, FREE_AI_CLOSED_MESSAGE);
        assert_eq!(
            err,
            "La IA gratis no está disponible por ahora. Usa tu propia clave en Ajustes."
        );
        assert_eq!(fx.google.calls(), 0);
        assert!(load_session(fx.vault.as_ref()).unwrap().is_none());
        // Also when no provider is saved and no session exists.
        let err = fx
            .service
            .activate_for(None, true, true)
            .await
            .unwrap_err();
        assert_eq!(err, FREE_AI_CLOSED_MESSAGE);
        assert_eq!(fx.google.calls(), 0);

        // An entitled person (saved `soma`) reaches Google, and a `closed`
        // answer stores no session and returns the S48(c) copy.
        fx.google.push(Ok("id-token-closed-secret".into()));
        fx.mock.state.lock().unwrap().accept_faults.push_back(MockFault::Json(
            200,
            json!({"accepted": false, "reason": "closed"}),
        ));
        let err = fx
            .service
            .activate_for(Some("soma"), true, true)
            .await
            .unwrap_err();
        assert_eq!(err, FREE_AI_CLOSED_MESSAGE);
        assert!(!err.contains("id-token-closed-secret"));
        assert_eq!(fx.google.calls(), 1);
        assert!(load_session(fx.vault.as_ref()).unwrap().is_none());
        assert!(!fx.service.status(Some("soma")).active);
    }

    #[tokio::test]
    async fn s48_closed_existing_user_keeps_working_and_can_reactivate() {
        let fx = Fixture::closed();
        vault_session(&fx.vault, "access-co", "refresh-co", 9_000_000);
        fx.mock
            .state
            .lock()
            .unwrap()
            .refresh_tokens
            .insert("refresh-co".into(), "user-1\u{0}correo@ejemplo.com".into());
        // Usable session makes it available without saved provider.
        let status = fx.service.status(Some("gemini"));
        assert!(status.available && status.active);
        // A signed-out session stays inactive and not usable.
        fx.vault
            .set(
                FREE_AI_SESSION_ENTRY,
                &json!({
                    "access_token": "",
                    "refresh_token": "",
                    "expires_at_ms": 0,
                    "user_id": "user-1",
                    "email": "correo@ejemplo.com",
                    "signed_out": true
                })
                .to_string(),
            )
            .unwrap();
        let status = fx.service.status(Some("gemini"));
        assert!(!status.available && !status.active);
        // Saved `soma` remains available even with no usable session.
        assert!(fx.service.available(Some("soma")));
        assert!(!fx.service.available(None));
    }

}
