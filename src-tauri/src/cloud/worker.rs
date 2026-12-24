//! Dedicated cloud sync worker (S43(f), (h), (j), (l)).
//!
//! One OS thread owns its own SQLite connection and a current-thread Tokio
//! runtime. The foreground never waits for network: commands send messages;
//! `kick()` only schedules a debounced sync. All sync/refresh/link operations
//! run sequentially on the worker so there are never two syncs or two token
//! refreshes at once.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use calorias_core::adapters::sqlite::MealLog;
use calorias_core::cloud_crypto::{
    CryptoError, MasterKey, RecoveryPhrase, decrypt_record, derive_master_key,
    generate_account_salt,
};
use calorias_core::cloud_sync::record::{
    KEY_CHECK_PLAINTEXT, KEY_CHECK_RECORD_ID, RECORD_SCHEMA_VERSION,
};
use calorias_core::cloud_sync::transport::{CloudTransport, SupabaseTransport, TransportError};
use calorias_core::cloud_sync::{
    ConsentInfo, LinkOutcome, SyncEngine, SyncError, last_sync_ms, linked_account,
    record_last_sync, unlink_local_state,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

use super::CloudConfig;
use super::auth::{AuthError, AuthHttp, CloudSession, random_nonce_hex, sha256_hex};
use super::google_plugin::{GoogleSignIn, GoogleSignInError};
use super::session;
use crate::secrets::{SecretVault, VaultError};

pub const DEFAULT_DEBOUNCE: Duration = Duration::from_secs(3);
pub const DEFAULT_RETRY_BASE: Duration = Duration::from_secs(5);
pub const DEFAULT_RETRY_MAX: Duration = Duration::from_secs(15 * 60);
pub const DEFAULT_REFRESH_MARGIN_MS: i64 = 60_000;
// Must match `version` in landing/src/pages/privacidad.astro.
pub(crate) const CONSENT_VERSION: &str = "2026-12-v4";
const CLOUD_SYNC_ERROR_FALLBACK: &str = "No pude sincronizar con la nube.";
const VAULT_KEY_ERROR: &str =
    "No pude leer la clave de la cuenta en este teléfono. Se reintentará.";
const VAULT_SESSION_ERROR: &str = "No pude leer la sesión de la cuenta en este teléfono.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudStatusDto {
    pub available: bool,
    pub state: String,
    pub email: Option<String>,
    pub syncing: bool,
    pub last_sync_ms: Option<i64>,
    pub error: Option<String>,
    pub skipped: usize,
}

impl CloudStatusDto {
    pub fn unavailable() -> Self {
        Self {
            available: false,
            state: "off".into(),
            email: None,
            syncing: false,
            last_sync_ms: None,
            error: None,
            skipped: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInDto {
    pub outcome: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<Vec<usize>>,
}

impl SignInDto {
    fn outcome(outcome: &str) -> Self {
        Self {
            outcome: outcome.to_string(),
            words: None,
            check: None,
        }
    }
}

/// Public cloud notification sink (`cloud-changed` Tauri event in production).
pub trait CloudNotifier: Send + Sync {
    fn cloud_changed(&self, data_changed: bool);
}

#[allow(dead_code)]
pub struct NoopNotifier;

impl CloudNotifier for NoopNotifier {
    fn cloud_changed(&self, _data_changed: bool) {}
}

pub struct WorkerConfig {
    pub db_path: PathBuf,
    pub photos_dir: PathBuf,
    pub data_dir: PathBuf,
    pub vault: Arc<dyn SecretVault>,
    pub config: Option<CloudConfig>,
    pub google: Arc<dyn GoogleSignIn>,
    pub notifier: Arc<dyn CloudNotifier>,
    pub clock_ms: Arc<dyn Fn() -> i64 + Send + Sync>,
    pub debounce: Duration,
    pub retry_base: Duration,
    pub retry_max: Duration,
    pub refresh_margin_ms: i64,
    pub startup_sync: bool,
}

impl WorkerConfig {
    pub fn production(
        db_path: PathBuf,
        photos_dir: PathBuf,
        data_dir: PathBuf,
        vault: Arc<dyn SecretVault>,
        config: Option<CloudConfig>,
        google: Arc<dyn GoogleSignIn>,
        notifier: Arc<dyn CloudNotifier>,
    ) -> Self {
        Self {
            db_path,
            photos_dir,
            data_dir,
            vault,
            config,
            google,
            notifier,
            clock_ms: Arc::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0)
            }),
            debounce: DEFAULT_DEBOUNCE,
            retry_base: DEFAULT_RETRY_BASE,
            retry_max: DEFAULT_RETRY_MAX,
            refresh_margin_ms: DEFAULT_REFRESH_MARGIN_MS,
            startup_sync: true,
        }
    }
}

pub enum Command {
    Status(oneshot::Sender<CloudStatusDto>),
    SignIn {
        adult: bool,
        health: bool,
        phrase_loss: bool,
        reply: oneshot::Sender<Result<SignInDto, String>>,
    },
    Create {
        answers: Vec<String>,
        reply: oneshot::Sender<Result<CloudStatusDto, String>>,
    },
    Enter {
        phrase: String,
        reply: oneshot::Sender<Result<CloudStatusDto, String>>,
    },
    CancelSetup(oneshot::Sender<Result<CloudStatusDto, String>>),
    SyncNow(oneshot::Sender<Result<CloudStatusDto, String>>),
    SignOut(oneshot::Sender<Result<CloudStatusDto, String>>),
    DeleteAccount(oneshot::Sender<Result<CloudStatusDto, String>>),
    Kick,
    Foreground,
    Shutdown(oneshot::Sender<()>),
}

struct PendingSetup {
    session: CloudSession,
    consent: ConsentInfo,
    kind: PendingKind,
}

enum PendingKind {
    New {
        phrase: RecoveryPhrase,
        positions: [usize; 3],
    },
    Existing,
}

enum KeyLoad {
    Present(MasterKey),
    Missing,
    Temporary,
}

enum SyncOutcome {
    Synced,
    SignedOut(String),
    Unlinked(String),
}

struct SyncFailure {
    message: String,
    retry: bool,
}

enum RefreshOutcome {
    Updated(CloudSession),
    SignedOut(String),
    Failed { message: String, retry: bool },
}

pub fn backoff_delay(attempt: u32, base: Duration, max: Duration) -> Duration {
    if base.is_zero() || max.is_zero() {
        return Duration::ZERO;
    }
    let mut delay = base;
    for _ in 0..attempt.min(31) {
        if delay >= max {
            break;
        }
        delay = delay.saturating_mul(2).min(max);
    }
    delay.min(max)
}

fn map_auth_error(err: &AuthError) -> String {
    err.message_es()
}

fn map_transport_error(err: &TransportError) -> String {
    match err {
        TransportError::Network => "No hay conexión con la nube.".to_string(),
        TransportError::Unauthorized => "El servicio de cuentas rechazó la sesión.".to_string(),
        TransportError::Quota => "Se alcanzó el límite de datos de la nube.".to_string(),
        TransportError::Conflict => "Hubo un conflicto al sincronizar. Se reintentará.".to_string(),
        TransportError::SchemaTooNew => "La nube usa una versión más nueva de la app.".to_string(),
        TransportError::SchemaTooOld => {
            "La nube usa una versión más antigua de la app.".to_string()
        }
        TransportError::Server => "La nube no está disponible ahora. Inténtalo más tarde.".to_string(),
        TransportError::InvalidConfig(_) => "La configuración de la nube no es válida.".to_string(),
        TransportError::Region => "sôma solo está disponible en Colombia por ahora.".to_string(),
    }
}

fn map_sync_error(err: &SyncError) -> String {
    match err {
        SyncError::Transport(t) => map_transport_error(t),
        SyncError::WrongRecoveryPhrase | SyncError::WrongAccountSalt => {
            "La clave de este teléfono no coincide con la cuenta en la nube.".to_string()
        }
        SyncError::NotLinked => "Este teléfono no está vinculado a una cuenta.".to_string(),
        SyncError::Crypto(CryptoError::AuthenticationFailed) => {
            "La clave de este teléfono no coincide con la cuenta en la nube.".to_string()
        }
        _ => CLOUD_SYNC_ERROR_FALLBACK.to_string(),
    }
}

fn should_retry_sync(err: &SyncError) -> bool {
    matches!(
        err,
        SyncError::Transport(TransportError::Network)
            | SyncError::Transport(TransportError::Server)
            | SyncError::Transport(TransportError::Conflict)
            | SyncError::Store(_)
            | SyncError::Json(_)
    )
}

fn random_positions() -> Result<[usize; 3], String> {
    let mut pool: Vec<usize> = (1..=24).collect();
    let mut chosen = Vec::with_capacity(3);
    while chosen.len() < 3 {
        let mut bytes = [0u8; 8];
        getrandom::getrandom(&mut bytes)
            .map_err(|_| "No pude generar la comprobación de la frase.".to_string())?;
        let mut value = u64::from_le_bytes(bytes);
        let remaining = pool.len();
        let index = (value % remaining as u64) as usize;
        // Mix again in case modulo lands repeatedly on the same index.
        value ^= value >> 17;
        chosen.push(pool.remove(index));
    }
    chosen.sort_unstable();
    Ok([chosen[0], chosen[1], chosen[2]])
}

struct Worker {
    log: MealLog,
    photos_dir: PathBuf,
    data_dir: PathBuf,
    vault: Arc<dyn SecretVault>,
    config: Option<CloudConfig>,
    auth: Option<AuthHttp>,
    transport: Option<SupabaseTransport>,
    google: Arc<dyn GoogleSignIn>,
    notifier: Arc<dyn CloudNotifier>,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    debounce: Duration,
    retry_base: Duration,
    retry_max: Duration,
    refresh_margin_ms: i64,
    startup_sync: bool,
    status: CloudStatusDto,
    shared_status: Arc<Mutex<CloudStatusDto>>,
    pending: Option<PendingSetup>,
    staged_session: Option<CloudSession>,
    master_key: Option<MasterKey>,
    next_sync: Option<tokio::time::Instant>,
    retry_attempt: u32,
}

#[derive(Clone)]
pub struct CloudService {
    inner: Arc<CloudInner>,
}

struct CloudInner {
    status: Arc<Mutex<CloudStatusDto>>,
    tx: mpsc::UnboundedSender<Command>,
    join: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl CloudService {
    pub fn start(config: WorkerConfig) -> Result<Self, String> {
        let (tx, rx) = mpsc::unbounded_channel();
        let shared_status = Arc::new(Mutex::new(CloudStatusDto::unavailable()));
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        let shared_for_worker = shared_status.clone();
        let handle = std::thread::Builder::new()
            .name("soma-cloud-worker".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(_) => {
                        let _ = ready_tx.send(Err(
                            "No pude iniciar la sincronización en este teléfono.".to_string(),
                        ));
                        return;
                    }
                };
                runtime.block_on(async move {
                    let mut worker = match Worker::new(config, shared_for_worker).await {
                        Ok(worker) => worker,
                        Err(msg) => {
                            let _ = ready_tx.send(Err(msg));
                            return;
                        }
                    };
                    worker.startup().await;
                    let _ = ready_tx.send(Ok(()));
                    worker.run(rx).await;
                });
            })
            .map_err(|_| "No pude iniciar el hilo de sincronización.".to_string())?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                inner: Arc::new(CloudInner {
                    status: shared_status,
                    tx,
                    join: Mutex::new(Some(handle)),
                }),
            }),
            Ok(Err(msg)) => {
                let _ = handle.join();
                Err(msg)
            }
            Err(_) => Err("No pude iniciar el hilo de sincronización.".to_string()),
        }
    }

    /// Service used when the worker cannot start: the cloud row stays hidden and
    /// every request fails, but the rest of the app keeps working.
    pub fn disabled() -> Self {
        let (tx, _) = mpsc::unbounded_channel();
        Self {
            inner: Arc::new(CloudInner {
                status: Arc::new(Mutex::new(CloudStatusDto::unavailable())),
                tx,
                join: Mutex::new(None),
            }),
        }
    }

    pub fn status(&self) -> CloudStatusDto {
        self.inner
            .status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| CloudStatusDto::unavailable())
    }

    async fn request<T>(
        &self,
        build: impl FnOnce(oneshot::Sender<Result<T, String>>) -> Command,
    ) -> Result<T, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.inner
            .tx
            .send(build(reply_tx))
            .map_err(|_| "La sincronización con la nube no está disponible.".to_string())?;
        reply_rx
            .await
            .map_err(|_| "La sincronización con la nube se detuvo.".to_string())?
    }

    #[allow(dead_code)]
    pub async fn status_reconciled(&self) -> CloudStatusDto {
        let (reply_tx, reply_rx) = oneshot::channel();
        if self.inner.tx.send(Command::Status(reply_tx)).is_ok()
            && let Ok(status) = reply_rx.await
        {
            return status;
        }
        self.status()
    }

    pub async fn sign_in(
        &self,
        adult: bool,
        health: bool,
        phrase_loss: bool,
    ) -> Result<SignInDto, String> {
        self.request(|reply| Command::SignIn {
            adult,
            health,
            phrase_loss,
            reply,
        })
        .await
    }

    pub async fn create(&self, answers: Vec<String>) -> Result<CloudStatusDto, String> {
        self.request(|reply| Command::Create { answers, reply })
            .await
    }

    pub async fn enter(&self, phrase: String) -> Result<CloudStatusDto, String> {
        self.request(|reply| Command::Enter { phrase, reply })
            .await
    }

    pub async fn cancel_setup(&self) -> Result<CloudStatusDto, String> {
        self.request(Command::CancelSetup).await
    }

    pub async fn sync_now(&self) -> Result<CloudStatusDto, String> {
        self.request(Command::SyncNow).await
    }

    pub async fn sign_out(&self) -> Result<CloudStatusDto, String> {
        self.request(Command::SignOut).await
    }

    pub async fn delete_account(&self) -> Result<CloudStatusDto, String> {
        self.request(Command::DeleteAccount).await
    }

    /// Non-blocking hint after every local write of synced data. Without an
    /// account it does nothing and never touches the network.
    pub fn kick(&self) {
        let linked = self
            .inner
            .status
            .lock()
            .map(|s| s.available && s.state == "linked")
            .unwrap_or(false);
        if linked {
            let _ = self.inner.tx.send(Command::Kick);
        }
    }

    #[allow(dead_code)]
    pub fn foreground(&self) {
        let linked = self
            .inner
            .status
            .lock()
            .map(|s| s.available && s.state == "linked")
            .unwrap_or(false);
        if linked {
            let _ = self.inner.tx.send(Command::Foreground);
        }
    }

    #[allow(dead_code)]
    pub async fn shutdown(&self) {
        let (tx, rx) = oneshot::channel();
        if self.inner.tx.send(Command::Shutdown(tx)).is_ok() {
            let _ = rx.await;
        }
        let handle = self
            .inner
            .join
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

impl Worker {
    async fn new(
        config: WorkerConfig,
        shared_status: Arc<Mutex<CloudStatusDto>>,
    ) -> Result<Self, String> {
        let log = MealLog::open(&config.db_path)
            .map_err(|_| "No pude abrir la base de datos de sincronización.".to_string())?;
        let mut validated_config = config.config;
        let mut auth = None;
        let mut transport = None;
        if let Some(candidate) = validated_config.clone() {
            match (
                AuthHttp::new(&candidate.url, &candidate.publishable_key),
                SupabaseTransport::new(&candidate.url, &candidate.publishable_key),
            ) {
                (Ok(a), Ok(t)) => {
                    auth = Some(a);
                    transport = Some(t);
                }
                _ => {
                    validated_config = None;
                }
            }
        }
        let available = validated_config.is_some() && auth.is_some() && transport.is_some();
        let status = CloudStatusDto {
            available,
            state: "off".into(),
            email: None,
            syncing: false,
            last_sync_ms: None,
            error: None,
            skipped: 0,
        };
        Ok(Self {
            log,
            photos_dir: config.photos_dir,
            data_dir: config.data_dir,
            vault: config.vault,
            config: validated_config,
            auth,
            transport,
            google: config.google,
            notifier: config.notifier,
            clock: config.clock_ms,
            debounce: config.debounce,
            retry_base: config.retry_base,
            retry_max: config.retry_max,
            refresh_margin_ms: config.refresh_margin_ms,
            startup_sync: config.startup_sync,
            status,
            shared_status,
            pending: None,
            staged_session: None,
            master_key: None,
            next_sync: None,
            retry_attempt: 0,
        })
    }

    fn now_ms(&self) -> i64 {
        (self.clock)()
    }

    fn mark_synced(&mut self) {
        let now = self.now_ms();
        self.status.last_sync_ms = Some(now);
        // Only informative: failing to store it must not fail the sync.
        let _ = record_last_sync(&self.log, now);
    }

    fn publish(&mut self, data_changed: bool) {
        let snapshot = self.status.clone();
        let changed = match self.shared_status.lock() {
            Ok(mut guard) => {
                let changed = *guard != snapshot;
                *guard = snapshot;
                changed
            }
            Err(_) => true,
        };
        if changed || data_changed {
            self.notifier.cloud_changed(data_changed);
        }
    }

    async fn startup(&mut self) {
        self.reconcile_binding();
        self.publish(false);
        if self.startup_sync && self.status.available && self.status.state == "linked" {
            self.next_sync = Some(tokio::time::Instant::now());
        }
    }

    fn key_state(&mut self) -> KeyLoad {
        match session::load_master_key(self.vault.as_ref()) {
            Ok(Some(key)) => KeyLoad::Present(key),
            Ok(None) => KeyLoad::Missing,
            Err(VaultError::NotFound) | Err(VaultError::PermanentlyUndecryptable) => {
                KeyLoad::Missing
            }
            Err(VaultError::Temporary) | Err(VaultError::Unavailable) => KeyLoad::Temporary,
        }
    }

    /// Local-only consistency pass (S43(j)): never deletes user data, never
    /// creates tombstones. Missing key or orphan vault entries unlink locally;
    /// temporary vault failures leave the binding untouched.
    fn reconcile_binding(&mut self) {
        if self.config.is_none() {
            self.status.available = false;
            self.status.state = "off".into();
            self.status.last_sync_ms = None;
            self.status.email = None;
            self.status.syncing = false;
            self.status.error = None;
            return;
        }
        self.status.available = true;
        let link = match linked_account(&self.log) {
            Ok(link) => link,
            Err(_) => {
                self.status.error =
                    Some("No pude leer el estado de sincronización del teléfono.".to_string());
                return;
            }
        };
        let key = self.key_state();
        let session_result = session::load_session(self.vault.as_ref());
        let (loaded_session, session_temp) = match session_result {
            Ok(session) => (session, false),
            Err(VaultError::NotFound) | Err(VaultError::PermanentlyUndecryptable) => (None, false),
            Err(VaultError::Temporary) | Err(VaultError::Unavailable) => (None, true),
        };
        match link {
            Some(account) => {
                if self.status.last_sync_ms.is_none() {
                    self.status.last_sync_ms = last_sync_ms(&self.log).ok().flatten();
                }
                match key {
                    KeyLoad::Present(key) => {
                        self.master_key = Some(key);
                    }
                    KeyLoad::Missing => {
                        // A link without its vault key is not linked on this phone.
                        let _ = unlink_local_state(&mut self.log);
                        let _ = session::delete_all(self.vault.as_ref());
                        self.master_key = None;
                        self.staged_session = None;
                        self.status.state = "off".into();
                        self.status.last_sync_ms = None;
                        self.status.email = None;
                        self.status.syncing = false;
                        self.status.error = None;
                        self.status.skipped = 0;
                        return;
                    }
                    KeyLoad::Temporary => {
                        self.status.state = if loaded_session
                            .as_ref()
                            .is_some_and(|s| !s.signed_out && !s.refresh_token.is_empty())
                        {
                            "linked".into()
                        } else {
                            "signed_out".into()
                        };
                        self.status.email = loaded_session.as_ref().map(|s| s.email.clone());
                        self.status.error = Some(VAULT_KEY_ERROR.to_string());
                        return;
                    }
                }
                if session_temp {
                    self.status.state = "linked".into();
                    self.status.email = None;
                    self.status.error = Some(VAULT_SESSION_ERROR.to_string());
                    return;
                }
                match loaded_session {
                    Some(session) if session.user_id != account => {
                        // Never mix a session with another account's link or key.
                        let _ = unlink_local_state(&mut self.log);
                        let _ = session::delete_all(self.vault.as_ref());
                        self.master_key = None;
                        self.staged_session = None;
                        self.status.state = "off".into();
                        self.status.last_sync_ms = None;
                        self.status.email = None;
                        self.status.syncing = false;
                        self.status.error = Some(
                            "La sesión guardada no coincide con la cuenta de este teléfono. Se desvinculó sin borrar tus datos."
                                .to_string(),
                        );
                    }
                    Some(session) => {
                        self.status.email = Some(session.email.clone());
                        self.status.state = if session.signed_out || session.refresh_token.is_empty()
                        {
                            "signed_out".into()
                        } else {
                            "linked".into()
                        };
                        if self.status.error.as_deref() == Some(VAULT_KEY_ERROR)
                            || self.status.error.as_deref() == Some(VAULT_SESSION_ERROR)
                        {
                            self.status.error = None;
                        }
                    }
                    None => {
                        self.status.state = "signed_out".into();
                        self.status.email = None;
                    }
                }
                if self.status.state == "off" {
                    self.status.skipped = 0;
                }
            }
            None => {
                // Stale vault entries with no local link are orphans from an
                // interrupted activation; remove them without touching data.
                if !matches!(key, KeyLoad::Temporary) && !session_temp {
                    let has_orphan = matches!(key, KeyLoad::Present(_))
                        || session::exists_session(self.vault.as_ref()).unwrap_or(false)
                        || session::exists_master_key(self.vault.as_ref()).unwrap_or(false);
                    if has_orphan {
                        let _ = session::delete_all(self.vault.as_ref());
                    }
                }
                self.master_key = None;
                self.staged_session = None;
                self.status.state = "off".into();
                self.status.last_sync_ms = None;
                self.status.email = None;
                self.status.syncing = false;
            }
        }
    }

    fn refresh_widget(&self) {
        let Some(today) = crate::widget::current_local_ymd() else {
            return;
        };
        let now = crate::widget::now_unix_secs();
        if let Ok(summary) = crate::widget::summary_for_log(&self.log, &today, now) {
            let _ = crate::widget::write_summary(&self.data_dir, &summary);
        }
    }

    fn schedule_debounced_sync(&mut self) {
        if !self.status.available || self.status.state != "linked" {
            return;
        }
        self.next_sync = Some(tokio::time::Instant::now() + self.debounce);
    }

    fn schedule_immediate_sync(&mut self) {
        if !self.status.available || self.status.state != "linked" {
            return;
        }
        self.next_sync = Some(tokio::time::Instant::now());
    }

    fn schedule_retry(&mut self) {
        if !self.status.available || self.status.state != "linked" {
            return;
        }
        let delay = backoff_delay(self.retry_attempt, self.retry_base, self.retry_max);
        self.retry_attempt = self.retry_attempt.saturating_add(1);
        self.next_sync = Some(tokio::time::Instant::now() + delay);
    }

    async fn run(&mut self, mut rx: mpsc::UnboundedReceiver<Command>) {
        loop {
            let next = self.next_sync;
            let sleep = async move {
                match next {
                    Some(instant) => tokio::time::sleep_until(instant).await,
                    None => std::future::pending::<()>().await,
                }
            };
            tokio::select! {
                cmd = rx.recv() => {
                    match cmd {
                        None => break,
                        Some(Command::Shutdown(reply)) => {
                            let _ = reply.send(());
                            break;
                        }
                        Some(Command::Kick) => {
                            self.schedule_debounced_sync();
                        }
                        Some(Command::Foreground) => {
                            self.schedule_immediate_sync();
                        }
                        Some(cmd) => self.handle_command(cmd).await,
                    }
                }
                _ = sleep => {
                    self.next_sync = None;
                    self.run_background_sync().await;
                }
            }
        }
    }

    async fn handle_command(&mut self, cmd: Command) {
        match cmd {
            Command::Status(reply) => {
                self.reconcile_binding();
                self.publish(false);
                let _ = reply.send(self.status.clone());
            }
            Command::SignIn {
                adult,
                health,
                phrase_loss,
                reply,
            } => {
                let result = self.cmd_sign_in(adult, health, phrase_loss).await;
                let _ = reply.send(result);
            }
            Command::Create { answers, reply } => {
                let result = self.cmd_create(answers).await;
                let _ = reply.send(result);
            }
            Command::Enter { phrase, reply } => {
                let result = self.cmd_enter(phrase).await;
                let _ = reply.send(result);
            }
            Command::CancelSetup(reply) => {
                let result = self.cmd_cancel_setup();
                let _ = reply.send(result);
            }
            Command::SyncNow(reply) => {
                let result = self.cmd_sync_now().await;
                let _ = reply.send(result);
            }
            Command::SignOut(reply) => {
                let result = self.cmd_sign_out().await;
                let _ = reply.send(result);
            }
            Command::DeleteAccount(reply) => {
                let result = self.cmd_delete_account().await;
                let _ = reply.send(result);
            }
            Command::Kick | Command::Foreground | Command::Shutdown(_) => {}
        }
    }

    fn ensure_available(&self) -> Result<(), String> {
        if self.status.available && self.config.is_some() && self.auth.is_some() && self.transport.is_some() {
            Ok(())
        } else {
            Err("La cuenta y la nube no están configuradas en esta versión.".to_string())
        }
    }

    async fn cmd_sign_in(
        &mut self,
        adult: bool,
        health: bool,
        phrase_loss: bool,
    ) -> Result<SignInDto, String> {
        self.ensure_available()?;
        if !(adult && health && phrase_loss) {
            return Err(
                "Marca las tres casillas: edad, permiso de datos de salud y aviso sobre la frase."
                    .to_string(),
            );
        }
        self.reconcile_binding();
        self.publish(false);
        if self.status.state == "linked" {
            return Err("Ya hay una cuenta vinculada en este teléfono.".to_string());
        }
        // A setup left halfway (for example after the screen reloaded) can no
        // longer be finished from the UI: start over instead of blocking it.
        self.pending = None;
        let config = self.config.clone().ok_or_else(|| {
            "La cuenta y la nube no están configuradas en esta versión.".to_string()
        })?;
        let now = self.now_ms();
        let raw_nonce = random_nonce_hex().map_err(|e| map_auth_error(&e))?;
        let hashed_nonce = sha256_hex(raw_nonce.as_bytes());
        let id_token = match self
            .google
            .id_token(&config.google_client_id, &hashed_nonce)
        {
            Ok(token) => token,
            Err(GoogleSignInError::Cancelled) => {
                self.status.error = None;
                self.publish(false);
                return Ok(SignInDto::outcome("cancelled"));
            }
            Err(err) => return Err(err.message_es().to_string()),
        };
        let auth = self
            .auth
            .as_ref()
            .ok_or_else(|| "La cuenta y la nube no están configuradas en esta versión.".to_string())?;
        let session = auth
            .exchange_google(&id_token, &raw_nonce, now)
            .await
            .map_err(|err| map_auth_error(&err))?;

        // Identity from the auth response binds everything below.
        let link = linked_account(&self.log)
            .map_err(|_| "No pude leer el estado de sincronización del teléfono.".to_string())?;
        let vault_session = match session::load_session(self.vault.as_ref()) {
            Ok(session) => session,
            Err(VaultError::Temporary) | Err(VaultError::Unavailable) => {
                return Err("No pude acceder a la bóveda de este teléfono. Inténtalo de nuevo.".to_string());
            }
            Err(_) => None,
        };
        let bound = link
            .clone()
            .or_else(|| vault_session.as_ref().map(|s| s.user_id.clone()));
        if let Some(bound_user) = bound
            && bound_user != session.user_id
        {
            return Err(
                "Esta cuenta de Google no coincide con la cuenta vinculada en este teléfono. Cierra sesión primero para usar otra."
                    .to_string(),
            );
        }
        let consent = ConsentInfo {
            consent_version: CONSENT_VERSION.to_string(),
            consent_at_unix_ms: now,
            adult_confirmed: true,
        };

        if link.as_deref() == Some(session.user_id.as_str()) && self.master_key.is_some() {
            // Same account resumes without asking for the phrase (S43(e)).
            if session::store_session(self.vault.as_ref(), &session).is_err() {
                return Err("No pude guardar la sesión en la bóveda de este teléfono.".to_string());
            }
            self.staged_session = None;
            let master_key = self.master_key.take();
            let Some(master_key) = master_key else {
                return Err("No pude leer la clave de la cuenta en este teléfono.".to_string());
            };
            let link_result = {
                let transport = self.transport.as_ref().expect("transport checked");
                let mut engine = SyncEngine::new(
                    &mut self.log,
                    &self.photos_dir,
                    transport,
                    &master_key,
                    &session.user_id,
                );
                engine.link_account(&session.access_token, &consent).await
            };
            self.master_key = Some(master_key);
            self.status.state = "linked".into();
            self.status.email = Some(session.email.clone());
            match link_result {
                Ok(outcome) => {
                    self.apply_link_success(&session, outcome, false);
                }
                Err(err) => {
                    if linked_account(&self.log).ok().flatten().as_deref()
                        == Some(session.user_id.as_str())
                    {
                        let message =
                            "No pude sincronizar ahora. Se reintentará automáticamente.".to_string();
                        self.status.error = Some(message);
                        self.schedule_retry();
                        self.publish(false);
                    } else {
                        self.status.error = Some(map_sync_error(&err));
                        self.publish(false);
                        return Err(map_sync_error(&err));
                    }
                }
            }
            return Ok(SignInDto::outcome("linked"));
        }

        // Not resumable locally: ask the server whether the account exists.
        let transport = self.transport.as_ref().expect("transport checked");
        let account = transport
            .get_account(&session.access_token)
            .await
            .map_err(|err| map_transport_error(&err))?;
        if account.is_some() {
            self.pending = Some(PendingSetup {
                session,
                consent,
                kind: PendingKind::Existing,
            });
            Ok(SignInDto::outcome("existing"))
        } else {
            let phrase = RecoveryPhrase::generate()
                .map_err(|_| "No pude generar tu frase de recuperación.".to_string())?;
            let positions = random_positions()?;
            let words: Vec<String> = phrase
                .as_str()
                .split_whitespace()
                .map(str::to_string)
                .collect();
            if words.len() != 24 {
                return Err("No pude generar tu frase de recuperación.".to_string());
            }
            self.pending = Some(PendingSetup {
                session,
                consent,
                kind: PendingKind::New { phrase, positions },
            });
            Ok(SignInDto {
                outcome: "new".into(),
                words: Some(words),
                check: Some(positions.to_vec()),
            })
        }
    }

    fn apply_link_success(
        &mut self,
        session: &CloudSession,
        outcome: LinkOutcome,
        refresh_widget: bool,
    ) {
        let data_changed = outcome.report.applied_remote > 0;
        self.staged_session = None;
        self.status.state = "linked".into();
        self.status.email = Some(session.email.clone());
        self.status.syncing = false;
        self.mark_synced();
        self.status.skipped = outcome.report.skipped.len();
        self.status.error = None;
        self.retry_attempt = 0;
        self.next_sync = None;
        if data_changed && refresh_widget {
            self.refresh_widget();
        }
        self.publish(data_changed);
    }

    fn store_key_and_session(
        &mut self,
        master_key: &MasterKey,
        session: &CloudSession,
    ) -> Result<(), String> {
        if session::store_master_key(self.vault.as_ref(), master_key).is_err() {
            let _ = session::delete_all(self.vault.as_ref());
            return Err("No pude guardar la clave de la cuenta en la bóveda de este teléfono.".to_string());
        }
        if session::store_session(self.vault.as_ref(), session).is_err() {
            let _ = session::delete_all(self.vault.as_ref());
            return Err("No pude guardar la sesión en la bóveda de este teléfono.".to_string());
        }
        Ok(())
    }

    async fn cmd_create(&mut self, answers: Vec<String>) -> Result<CloudStatusDto, String> {
        self.ensure_available()?;
        let Some(pending) = self.pending.take() else {
            return Err("No hay una frase pendiente de confirmar.".to_string());
        };
        let PendingKind::New { phrase, positions } = pending.kind else {
            self.pending = Some(PendingSetup {
                session: pending.session,
                consent: pending.consent,
                kind: PendingKind::Existing,
            });
            return Err("Escribe tu frase de recuperación para entrar.".to_string());
        };
        let words: Vec<&str> = phrase.as_str().split_whitespace().collect();
        let fails = |msg: &str, worker: &mut Self| {
            worker.pending = Some(PendingSetup {
                session: pending.session.clone_for_pending(),
                consent: pending.consent.clone(),
                kind: PendingKind::New {
                    phrase: RecoveryPhrase::parse(phrase.as_str())
                        .expect("generated phrase parses"),
                    positions,
                },
            });
            Err(msg.to_string())
        };
        if answers.len() != 3 {
            return fails("Escribe las tres palabras que se te piden.", self);
        }
        for (index, answer) in answers.iter().enumerate() {
            let expected = words
                .get(positions[index].saturating_sub(1))
                .copied()
                .unwrap_or("");
            let given = answer.trim().to_lowercase();
            if given.is_empty() || given != expected {
                return fails(
                    "Las palabras no coinciden con tu frase. Revísala e inténtalo de nuevo.",
                    self,
                );
            }
        }
        if linked_account(&self.log).ok().flatten().is_some() {
            return Err("Ya hay una cuenta vinculada en este teléfono.".to_string());
        }
        let salt = generate_account_salt().map_err(|_| {
            "No pude preparar tu clave de la nube. Inténtalo de nuevo.".to_string()
        })?;
        let master_key = derive_master_key(&phrase, &salt).map_err(|_| {
            "No pude preparar tu clave de la nube. Inténtalo de nuevo.".to_string()
        })?;
        // Never create a server account before the vault can hold both secrets.
        if let Err(msg) = self.store_key_and_session(&master_key, &pending.session) {
            let _ = session::delete_all(self.vault.as_ref());
            return fails(&msg, self);
        }
        let consent = pending.consent.clone();
        let session = pending.session.clone_for_pending();
        let link_result = {
            let transport = self.transport.as_ref().expect("transport checked");
            let mut engine = SyncEngine::new(
                &mut self.log,
                &self.photos_dir,
                transport,
                &master_key,
                &session.user_id,
            );
            engine.link_account(&session.access_token, &consent).await
        };
        match link_result {
            Ok(outcome) => {
                self.master_key = Some(master_key);
                self.apply_link_success(&session, outcome, true);
                Ok(self.status.clone())
            }
            Err(err) => {
                let linked_now = linked_account(&self.log).ok().flatten().as_deref()
                    == Some(session.user_id.as_str());
                if linked_now {
                    // Account created and linked locally, but first sync failed:
                    // stay linked with a warning and retry (S43(l)).
                    self.master_key = Some(master_key);
                    self.staged_session = None;
                    self.status.state = "linked".into();
                    self.status.email = Some(session.email.clone());
                    self.status.syncing = false;
                    self.status.error = Some(
                        "Tu cuenta quedó activada, pero la primera sincronización falló. Se reintentará automáticamente."
                            .to_string(),
                    );
                    self.schedule_retry();
                    self.publish(false);
                    Ok(self.status.clone())
                } else {
                    let _ = session::delete_all(self.vault.as_ref());
                    let message = map_sync_error(&err);
                    if matches!(&err, SyncError::Transport(TransportError::Region)) {
                        self.pending = None;
                        self.staged_session = None;
                        self.publish(false);
                        return Err(message);
                    }
                    let _ = fails(&message, self);
                    Err(message)
                }
            }
        }
    }

    async fn cmd_enter(&mut self, phrase_text: String) -> Result<CloudStatusDto, String> {
        self.ensure_available()?;
        let Some(mut pending) = self.pending.take() else {
            return Err("No hay un inicio de sesión pendiente.".to_string());
        };
        if !matches!(pending.kind, PendingKind::Existing) {
            self.pending = Some(pending);
            return Err("Completa la comprobación de tu frase para activar la cuenta.".to_string());
        }
        let phrase = match RecoveryPhrase::parse(&phrase_text) {
            Ok(phrase) => phrase,
            Err(_) => {
                self.pending = Some(pending);
                return Err(
                    "La frase no es válida. Deben ser 24 palabras en inglés separadas por espacios."
                        .to_string(),
                );
            }
        };
        if linked_account(&self.log).ok().flatten().is_some() {
            return Err("Ya hay una cuenta vinculada en este teléfono.".to_string());
        }
        let now = self.now_ms();
        // Fetch the account salt/key-check, refreshing once if the fresh token is refused.
        let account = {
            let transport = self.transport.as_ref().expect("transport checked");
            match transport.get_account(&pending.session.access_token).await {
                Ok(account) => account,
                Err(TransportError::Unauthorized) => {
                    let refreshed = self.refresh_session(pending.session.clone_for_pending(), now).await;
                    match refreshed {
                        RefreshOutcome::Updated(updated) => {
                            pending.session = updated;
                            let transport = self.transport.as_ref().expect("transport checked");
                            match transport.get_account(&pending.session.access_token).await {
                                Ok(account) => account,
                                Err(err) => {
                                    let msg = map_transport_error(&err);
                                    self.pending = Some(pending);
                                    return Err(msg);
                                }
                            }
                        }
                        RefreshOutcome::SignedOut(msg) => {
                            return Err(msg);
                        }
                        RefreshOutcome::Failed { message, retry } => {
                            self.status.error = Some(message.clone());
                            self.publish(false);
                            if retry {
                                // Keep the pending session in memory for a retry.
                                self.pending = Some(pending);
                            }
                            return Err(message);
                        }
                    }
                }
                Err(err) => {
                    let msg = map_transport_error(&err);
                    self.pending = Some(pending);
                    return Err(msg);
                }
            }
        };
        let Some(account) = account else {
            self.pending = Some(pending);
            return Err("No encontré la cuenta en la nube. Vuelve a intentarlo.".to_string());
        };
        let master_key = match derive_master_key(&phrase, &account.salt) {
            Ok(key) => key,
            Err(_) => {
                self.pending = Some(pending);
                return Err("No pude preparar tu clave de la nube. Inténtalo de nuevo.".to_string());
            }
        };
        let data_key = master_key.data_key();
        let key_check = decrypt_record(
            &data_key,
            KEY_CHECK_RECORD_ID,
            RECORD_SCHEMA_VERSION,
            &pending.session.user_id,
            &account.key_check,
        )
        .and_then(|plain| {
            if plain == KEY_CHECK_PLAINTEXT {
                Ok(())
            } else {
                Err(CryptoError::AuthenticationFailed)
            }
        });
        if key_check.is_err() {
            self.pending = Some(pending);
            return Err(
                "La frase no coincide con esta cuenta. Revísala e inténtalo de nuevo.".to_string(),
            );
        }
        if let Err(msg) = self.store_key_and_session(&master_key, &pending.session) {
            let _ = session::delete_all(self.vault.as_ref());
            self.pending = Some(pending);
            return Err(msg);
        }
        let consent = pending.consent.clone();
        let session = pending.session.clone_for_pending();
        let link_result = {
            let transport = self.transport.as_ref().expect("transport checked");
            let mut engine = SyncEngine::new(
                &mut self.log,
                &self.photos_dir,
                transport,
                &master_key,
                &session.user_id,
            );
            engine.link_account(&session.access_token, &consent).await
        };
        match link_result {
            Ok(outcome) => {
                self.master_key = Some(master_key);
                self.apply_link_success(&session, outcome, true);
                Ok(self.status.clone())
            }
            Err(err) => {
                let linked_now = linked_account(&self.log).ok().flatten().as_deref()
                    == Some(session.user_id.as_str());
                if linked_now {
                    self.master_key = Some(master_key);
                    self.staged_session = None;
                    self.status.state = "linked".into();
                    self.status.email = Some(session.email.clone());
                    self.status.syncing = false;
                    self.status.error = Some(
                        "Tu cuenta quedó vinculada, pero la primera sincronización falló. Se reintentará automáticamente."
                            .to_string(),
                    );
                    self.schedule_retry();
                    self.publish(false);
                    Ok(self.status.clone())
                } else {
                    let _ = session::delete_all(self.vault.as_ref());
                    let _ = master_key;
                    let message = map_sync_error(&err);
                    if matches!(&err, SyncError::Transport(TransportError::Region)) {
                        self.pending = None;
                        self.staged_session = None;
                        self.publish(false);
                        return Err(message);
                    }
                    self.pending = Some(PendingSetup {
                        session,
                        consent,
                        kind: PendingKind::Existing,
                    });
                    Err(message)
                }
            }
        }
    }

    fn cmd_cancel_setup(&mut self) -> Result<CloudStatusDto, String> {
        let changed = self.pending.take().is_some();
        if changed {
            self.publish(false);
        }
        Ok(self.status.clone())
    }

    async fn refresh_session(
        &mut self,
        session: CloudSession,
        now_ms: i64,
    ) -> RefreshOutcome {
        let Some(auth) = self.auth.as_ref() else {
            return RefreshOutcome::Failed {
                message: "La cuenta y la nube no están configuradas en esta versión.".to_string(),
                retry: false,
            };
        };
        let result = auth.refresh(&session, now_ms).await;
        match result {
            Ok(updated) => {
                if updated.user_id != session.user_id {
                    return RefreshOutcome::Failed {
                        message: "La cuenta de la sesión no coincide con este teléfono."
                            .to_string(),
                        retry: false,
                    };
                }
                if session::store_session(self.vault.as_ref(), &updated).is_err() {
                    self.staged_session = Some(updated);
                    return RefreshOutcome::Failed {
                        message:
                            "No pude guardar la sesión renovada en la bóveda de este teléfono."
                                .to_string(),
                        retry: true,
                    };
                }
                self.staged_session = None;
                RefreshOutcome::Updated(updated)
            }
            Err(AuthError::Rejected) => {
                let email = session.email.clone();
                let mut signed_out = session;
                signed_out.mark_signed_out();
                if session::store_session(self.vault.as_ref(), &signed_out).is_err() {
                    self.staged_session = Some(signed_out);
                }
                RefreshOutcome::SignedOut(format!(
                    "Tu sesión caducó. Vuelve a entrar con Google con la misma cuenta ({}).",
                    if email.is_empty() { "cuenta vinculada" } else { &email }
                ))
            }
            Err(err) => {
                let retry = matches!(err, AuthError::Network | AuthError::Server);
                RefreshOutcome::Failed {
                    message: map_auth_error(&err),
                    retry,
                }
            }
        }
    }

    async fn run_sync_once(&mut self) -> Result<SyncOutcome, SyncFailure> {
        if !self.status.available {
            return Err(SyncFailure {
                message: "La cuenta y la nube no están configuradas en esta versión.".to_string(),
                retry: false,
            });
        }
        // First persist any session rotated during an earlier vault failure.
        if let Some(staged) = self.staged_session.take()
            && session::store_session(self.vault.as_ref(), &staged).is_err()
        {
            self.staged_session = Some(staged);
            return Err(SyncFailure {
                message: "No pude guardar la sesión renovada en la bóveda de este teléfono."
                    .to_string(),
                retry: true,
            });
        }
        let link = linked_account(&self.log).map_err(|_| SyncFailure {
            message: "No pude leer el estado de sincronización del teléfono.".to_string(),
            retry: true,
        })?;
        let Some(account) = link else {
            self.status.state = "off".into();
            self.status.last_sync_ms = None;
            self.status.email = None;
            self.publish(false);
            return Err(SyncFailure {
                message: "No hay una cuenta vinculada en este teléfono.".to_string(),
                retry: false,
            });
        };
        if self.master_key.is_none() {
            match session::load_master_key(self.vault.as_ref()) {
                Ok(Some(key)) => self.master_key = Some(key),
                Ok(None)
                | Err(VaultError::NotFound)
                | Err(VaultError::PermanentlyUndecryptable) => {
                    let _ = unlink_local_state(&mut self.log);
                    let _ = session::delete_all(self.vault.as_ref());
                    self.master_key = None;
                    self.staged_session = None;
                    self.status.state = "off".into();
                    self.status.last_sync_ms = None;
                    self.status.email = None;
                    self.status.syncing = false;
                    self.status.error = None;
                    self.publish(false);
                    return Ok(SyncOutcome::Unlinked(
                        "Este teléfono ya no tiene la clave de la cuenta. Se desvinculó sin borrar tus datos."
                            .to_string(),
                    ));
                }
                Err(VaultError::Temporary) | Err(VaultError::Unavailable) => {
                    return Err(SyncFailure {
                        message:
                            "No pude leer la clave de la cuenta en la bóveda de este teléfono."
                                .to_string(),
                        retry: true,
                    });
                }
            }
        }
        let now = self.now_ms();
        let session = match session::load_session(self.vault.as_ref()) {
            Ok(Some(session)) => session,
            Ok(None) => {
                self.status.state = "signed_out".into();
                self.status.email = None;
                self.publish(false);
                return Ok(SyncOutcome::SignedOut(
                    "Tu sesión caducó. Vuelve a entrar con Google con la misma cuenta.".to_string(),
                ));
            }
            Err(VaultError::NotFound) | Err(VaultError::PermanentlyUndecryptable) => {
                self.status.state = "signed_out".into();
                self.status.email = None;
                self.publish(false);
                return Ok(SyncOutcome::SignedOut(
                    "Tu sesión caducó. Vuelve a entrar con Google con la misma cuenta.".to_string(),
                ));
            }
            Err(VaultError::Temporary) | Err(VaultError::Unavailable) => {
                return Err(SyncFailure {
                    message: "No pude leer la sesión en la bóveda de este teléfono.".to_string(),
                    retry: true,
                });
            }
        };
        if session.user_id != account {
            // Never mix a session with another account's local link/key.
            return Err(SyncFailure {
                message: "La sesión guardada no coincide con la cuenta vinculada en este teléfono."
                    .to_string(),
                retry: false,
            });
        }
        if session.signed_out || session.refresh_token.is_empty() {
            self.status.state = "signed_out".into();
            self.status.email = Some(session.email.clone());
            self.publish(false);
            return Ok(SyncOutcome::SignedOut(format!(
                "Tu sesión caducó. Vuelve a entrar con Google con la misma cuenta ({}).",
                if session.email.is_empty() {
                    "cuenta vinculada"
                } else {
                    &session.email
                }
            )));
        }
        let mut session = session;
        let mut refreshed = false;
        if session.expires_at_ms.saturating_sub(now) <= self.refresh_margin_ms
            || session.access_token.is_empty()
        {
            match self.refresh_session(session, now).await {
                RefreshOutcome::Updated(updated) => {
                    session = updated;
                    refreshed = true;
                }
                RefreshOutcome::SignedOut(message) => {
                    self.status.state = "signed_out".into();
                    self.status.error = Some(message.clone());
                    self.status.syncing = false;
                    self.publish(false);
                    return Ok(SyncOutcome::SignedOut(message));
                }
                RefreshOutcome::Failed { message, retry } => {
                    return Err(SyncFailure { message, retry });
                }
            }
        }
        // Sync attempt with at most one extra refresh after a 401.
        loop {
            let result = {
                let transport = self.transport.as_ref().expect("transport checked");
                let master_key = self.master_key.as_ref().expect("master key loaded");
                let mut engine = SyncEngine::new(
                    &mut self.log,
                    &self.photos_dir,
                    transport,
                    master_key,
                    &session.user_id,
                );
                engine.sync_once(&session.access_token).await
            };
            match result {
                Ok(report) => {
                    let data_changed = report.applied_remote > 0;
                    self.retry_attempt = 0;
                    self.next_sync = None;
                    self.staged_session = None;
                    self.status.state = "linked".into();
                    self.status.email = Some(session.email.clone());
                    self.status.syncing = false;
                    self.mark_synced();
                    self.status.skipped = report.skipped.len();
                    self.status.error = None;
                    if data_changed {
                        self.refresh_widget();
                    }
                    self.publish(data_changed);
                    return Ok(SyncOutcome::Synced);
                }
                Err(SyncError::Transport(TransportError::Unauthorized)) if !refreshed => {
                    match self.refresh_session(session, self.now_ms()).await {
                        RefreshOutcome::Updated(updated) => {
                            session = updated;
                            refreshed = true;
                            continue;
                        }
                        RefreshOutcome::SignedOut(message) => {
                            self.status.state = "signed_out".into();
                            self.status.error = Some(message.clone());
                            self.status.syncing = false;
                            self.publish(false);
                            return Ok(SyncOutcome::SignedOut(message));
                        }
                        RefreshOutcome::Failed { message, retry } => {
                            return Err(SyncFailure { message, retry });
                        }
                    }
                }
                Err(SyncError::Transport(TransportError::Unauthorized)) => {
                    let email = session.email.clone();
                    let mut signed_out = session;
                    signed_out.mark_signed_out();
                    if session::store_session(self.vault.as_ref(), &signed_out).is_err() {
                        self.staged_session = Some(signed_out);
                    }
                    let message = "Tu sesión caducó. Vuelve a entrar con Google con la misma cuenta."
                        .to_string();
                    self.status.state = "signed_out".into();
                    self.status.email = Some(email);
                    self.status.syncing = false;
                    self.status.error = Some(message.clone());
                    self.publish(false);
                    return Ok(SyncOutcome::SignedOut(message));
                }
                Err(err) => {
                    let retry = should_retry_sync(&err);
                    return Err(SyncFailure {
                        message: map_sync_error(&err),
                        retry,
                    });
                }
            }
        }
    }

    async fn perform_sync(&mut self, manual: bool) -> Result<CloudStatusDto, String> {
        if !self.status.available {
            return Err("La cuenta y la nube no están configuradas en esta versión.".to_string());
        }
        if self.status.state == "signed_out" {
            return Err(
                "Tu sesión caducó. Vuelve a entrar con Google con la misma cuenta.".to_string(),
            );
        }
        if self.status.state == "off" {
            return Err("No hay una cuenta vinculada en este teléfono.".to_string());
        }
        self.status.syncing = true;
        self.status.error = None;
        self.publish(false);
        let result = self.run_sync_once().await;
        match result {
            Ok(SyncOutcome::Synced) => Ok(self.status.clone()),
            Ok(SyncOutcome::SignedOut(message)) | Ok(SyncOutcome::Unlinked(message)) => {
                self.status.syncing = false;
                self.status.error = Some(message.clone());
                self.publish(false);
                Err(message)
            }
            Err(SyncFailure { message, retry }) => {
                let _ = manual;
                self.status.syncing = false;
                self.status.error = Some(message.clone());
                if retry {
                    self.schedule_retry();
                } else {
                    self.next_sync = None;
                }
                self.publish(false);
                Err(message)
            }
        }
    }

    async fn run_background_sync(&mut self) {
        if !self.status.available || self.status.state != "linked" {
            return;
        }
        self.status.syncing = true;
        self.status.error = None;
        self.publish(false);
        match self.run_sync_once().await {
            Ok(_) => {}
            Err(SyncFailure { message, retry }) => {
                self.status.syncing = false;
                self.status.error = Some(message);
                if retry {
                    self.schedule_retry();
                }
                self.publish(false);
            }
        }
    }

    async fn cmd_sync_now(&mut self) -> Result<CloudStatusDto, String> {
        self.reconcile_binding();
        self.perform_sync(true).await
    }

    async fn cmd_sign_out(&mut self) -> Result<CloudStatusDto, String> {
        self.pending = None;
        self.staged_session = None;
        let link = linked_account(&self.log).ok().flatten();
        if !self.status.available && link.is_none() {
            return Ok(self.status.clone());
        }
        let existing_session = session::load_session(self.vault.as_ref()).ok().flatten();
        let key_present = session::exists_master_key(self.vault.as_ref()).unwrap_or(false)
            || self.master_key.is_some();
        if link.is_none() && !key_present && existing_session.is_none() {
            // Idempotent double sign-out.
            self.status.state = "off".into();
            self.status.last_sync_ms = None;
            self.status.email = None;
            self.status.syncing = false;
            self.status.error = None;
            self.status.skipped = 0;
            self.master_key = None;
            self.next_sync = None;
            self.publish(false);
            return Ok(self.status.clone());
        }
        // Best-effort server revoke if there is a live access token and network.
        if let Some(session) = existing_session
            && !session.signed_out
            && !session.access_token.is_empty()
        {
            let mut token = session.access_token.clone();
            let logout_result = {
                if let Some(auth) = self.auth.as_ref() {
                    auth.logout(&token).await
                } else {
                    Ok(())
                }
            };
            if logout_result == Err(AuthError::Rejected) {
                // Access may be stale: refresh once, persist, then revoke.
                let now = self.now_ms();
                if let RefreshOutcome::Updated(updated) = self.refresh_session(session, now).await {
                    token = updated.access_token.clone();
                    if let Some(auth) = self.auth.as_ref() {
                        let _ = auth.logout(&token).await;
                    }
                }
            }
        }
        if session::delete_all(self.vault.as_ref()).is_err() {
            self.status.error =
                Some("No pude borrar la sesión de este teléfono. Inténtalo de nuevo.".to_string());
            self.publish(false);
            return Err("No pude borrar la sesión de este teléfono. Inténtalo de nuevo.".to_string());
        }
        if unlink_local_state(&mut self.log).is_err() {
            let message = "No pude desvincular la cuenta en este teléfono. Inténtalo de nuevo."
                .to_string();
            self.status.error = Some(message.clone());
            self.publish(false);
            return Err(message);
        }
        self.master_key = None;
        self.staged_session = None;
        self.pending = None;
        self.next_sync = None;
        self.retry_attempt = 0;
        self.status.state = "off".into();
        self.status.last_sync_ms = None;
        self.status.email = None;
        self.status.syncing = false;
        self.status.error = None;
        self.status.skipped = 0;
        self.publish(false);
        Ok(self.status.clone())
    }

    async fn cmd_delete_account(&mut self) -> Result<CloudStatusDto, String> {
        self.ensure_available()?;
        if let Some(mut pending) = self.pending.take() {
            match pending.kind {
                PendingKind::New { .. } => {
                    // No server account exists yet for a pending new phrase.
                    self.publish(false);
                    Ok(self.status.clone())
                }
                PendingKind::Existing => {
                    let transport = self.transport.as_ref().expect("transport checked");
                    let mut result = transport.delete_account(&pending.session.access_token).await;
                    if result == Err(TransportError::Unauthorized) {
                        let now = self.now_ms();
                        match self.refresh_session(pending.session.clone_for_pending(), now).await {
                            RefreshOutcome::Updated(updated) => {
                                pending.session = updated;
                                let transport = self.transport.as_ref().expect("transport checked");
                                result = transport.delete_account(&pending.session.access_token).await;
                            }
                            RefreshOutcome::SignedOut(message) => {
                                return Err(message);
                            }
                            RefreshOutcome::Failed { message, .. } => {
                                self.pending = Some(pending);
                                return Err(message);
                            }
                        }
                    }
                    match result {
                        Ok(()) => {
                            self.master_key = None;
                            self.staged_session = None;
                            self.status.state = "off".into();
                            self.status.last_sync_ms = None;
                            self.status.email = None;
                            self.status.error = None;
                            self.publish(false);
                            Ok(self.status.clone())
                        }
                        Err(err) => {
                            let message = map_transport_error(&err);
                            self.pending = Some(pending);
                            self.status.error = Some(message.clone());
                            self.publish(false);
                            Err(message)
                        }
                    }
                }
            }
        } else {
            let link = linked_account(&self.log).ok().flatten();
            if link.is_none() {
                let has_bound = session::exists_master_key(self.vault.as_ref()).unwrap_or(false)
                    || session::exists_session(self.vault.as_ref()).unwrap_or(false);
                if !has_bound {
                    return Err("No hay una cuenta vinculada en este teléfono.".to_string());
                }
            }
            let mut session = match session::load_session(self.vault.as_ref()) {
                Ok(Some(session)) => session,
                Ok(None) => {
                    return Err(
                        "Tu sesión caducó. Vuelve a entrar con Google para borrar la cuenta."
                            .to_string(),
                    );
                }
                Err(VaultError::Temporary) | Err(VaultError::Unavailable) => {
                    return Err("No pude acceder a la bóveda de este teléfono. Inténtalo de nuevo."
                        .to_string());
                }
                Err(_) => {
                    return Err(
                        "Tu sesión caducó. Vuelve a entrar con Google para borrar la cuenta."
                            .to_string(),
                    );
                }
            };
            if session.signed_out || session.refresh_token.is_empty() {
                return Err(
                    "Tu sesión caducó. Vuelve a entrar con Google para borrar la cuenta."
                        .to_string(),
                );
            }
            let now = self.now_ms();
            let mut refreshed = false;
            if session.expires_at_ms.saturating_sub(now) <= self.refresh_margin_ms
                || session.access_token.is_empty()
            {
                match self.refresh_session(session.clone_for_pending(), now).await {
                    RefreshOutcome::Updated(updated) => {
                        session = updated;
                        refreshed = true;
                    }
                    RefreshOutcome::SignedOut(message) => {
                        self.status.state = "signed_out".into();
                        self.status.error = Some(message.clone());
                        self.publish(false);
                        return Err(message);
                    }
                    RefreshOutcome::Failed { message, .. } => {
                        self.status.error = Some(message.clone());
                        self.publish(false);
                        return Err(message);
                    }
                }
            }
            let transport = self.transport.as_ref().expect("transport checked");
            let mut result = transport.delete_account(&session.access_token).await;
            if result == Err(TransportError::Unauthorized) && !refreshed {
                match self.refresh_session(session.clone_for_pending(), now).await {
                    RefreshOutcome::Updated(updated) => {
                        session = updated;
                        let transport = self.transport.as_ref().expect("transport checked");
                        result = transport.delete_account(&session.access_token).await;
                    }
                    RefreshOutcome::SignedOut(message) => {
                        self.status.state = "signed_out".into();
                        self.status.error = Some(message.clone());
                        self.publish(false);
                        return Err(message);
                    }
                    RefreshOutcome::Failed { message, .. } => {
                        self.status.error = Some(message.clone());
                        self.publish(false);
                        return Err(message);
                    }
                }
            }
            match result {
                Ok(()) => {
                    let vault_error = session::delete_all(self.vault.as_ref()).err();
                    if unlink_local_state(&mut self.log).is_err() {
                        return Err(
                            "No pude desvincular la cuenta en este teléfono. Inténtalo de nuevo."
                                .to_string(),
                        );
                    }
                    self.master_key = None;
                    self.staged_session = None;
                    self.pending = None;
                    self.next_sync = None;
                    self.retry_attempt = 0;
                    self.status.state = "off".into();
                    self.status.last_sync_ms = None;
                    self.status.email = None;
                    self.status.syncing = false;
                    self.status.skipped = 0;
                    if vault_error.is_some() {
                        let message = "La cuenta se borró en la nube, pero no pude limpiar la bóveda de este teléfono.".to_string();
                        self.status.error = Some(message.clone());
                        self.publish(false);
                        return Err(message);
                    }
                    self.status.error = None;
                    self.publish(false);
                    Ok(self.status.clone())
                }
                Err(err) => {
                    // Server failure: keep the link and vault intact and report it.
                    let message = map_transport_error(&err);
                    self.status.error = Some(message.clone());
                    self.publish(false);
                    Err(message)
                }
            }
        }
    }

}

impl CloudSession {
    fn clone_for_pending(&self) -> Self {
        CloudSession {
            access_token: self.access_token.clone(),
            refresh_token: self.refresh_token.clone(),
            expires_at_ms: self.expires_at_ms,
            user_id: self.user_id.clone(),
            email: self.email.clone(),
            signed_out: self.signed_out,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn consent_version_matches_privacy_policy() {
        let policy = include_str!("../../../landing/src/pages/privacidad.astro");
        assert!(policy.contains(&format!(
            "version = '{}'",
            super::CONSENT_VERSION
        )));
    }
}
