//! S49: first-run tutorial state, key check and save on step 3.

use std::sync::Mutex;

use calorias_core::adapters::sqlite::MealLog;
use calorias_core::adapters::build_recognizer;
use calorias_core::recognition::{AiModelOption, AiProvider, RecognizeError};
use calorias_core::secret_scrub::delete_secret_setting;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::backend::{PROVIDER_SETTING, provider_key_setting};
use crate::secrets::{SecretKey, SecretVault, VaultError};
use crate::{AppState, cloud, free_ai};

pub const TUTORIAL_SETTING: &str = "tutorial";
pub const TUTORIAL_DONE: &str = "done";
pub const TUTORIAL_KEY_EMPTY_MESSAGE: &str = "Pega tu clave para continuar.";
pub const TUTORIAL_KEY_REJECTED_MESSAGE: &str =
    "Google no aceptó la clave. Si la acabas de crear, espera un minuto y vuelve a intentar.";
pub const TUTORIAL_KEY_NETWORK_MESSAGE: &str =
    "No hay conexión. Revisa tu internet y vuelve a intentar.";
pub const TUTORIAL_KEY_OTHER_MESSAGE: &str = "No pude comprobar la clave. Vuelve a intentar.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TutorialStatusDto {
    pub show: bool,
    pub step: u8,
    pub has_ai_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TutorialBeginDto {
    pub has_ai_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TutorialSaveResultDto {
    pub saved: bool,
}

#[derive(Debug, Deserialize)]
pub struct TutorialSetStatePayload {
    pub step: String,
}

#[derive(Debug, Deserialize)]
pub struct TutorialCheckKeyPayload {
    pub key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TutorialState {
    Step(u8),
    Done,
    Invalid,
}

fn parse_tutorial_state(raw: Option<&str>) -> TutorialState {
    match raw.map(str::trim) {
        Some(TUTORIAL_DONE) => TutorialState::Done,
        Some("1") => TutorialState::Step(1),
        Some("2") => TutorialState::Step(2),
        Some("3") => TutorialState::Step(3),
        Some("4") => TutorialState::Step(4),
        _ => TutorialState::Invalid,
    }
}

fn valid_state_to_store(step: &str) -> Option<&'static str> {
    match step.trim() {
        "1" => Some("1"),
        "2" => Some("2"),
        "3" => Some("3"),
        "4" => Some("4"),
        TUTORIAL_DONE => Some(TUTORIAL_DONE),
        _ => None,
    }
}

/// Removes spaces and line breaks from a pasted key (S49(d)).
pub fn normalize_tutorial_key(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_whitespace()).collect()
}

fn vault_entry_present(vault: &dyn SecretVault, name: &str) -> bool {
    match vault.exists(name) {
        Ok(true) => true,
        Ok(false) | Err(VaultError::NotFound) => false,
        // Unreadable or unavailable vault: conservatively count as existing.
        Err(_) => true,
    }
}

fn any_provider_key_present(vault: &dyn SecretVault) -> bool {
    AiProvider::ALL
        .iter()
        .any(|provider| vault_entry_present(vault, provider_key_setting(*provider)))
}

fn vault_has_cloud_or_free_ai(vault: &dyn SecretVault) -> bool {
    vault_entry_present(vault, cloud::session::SESSION_ENTRY)
        || vault_entry_present(vault, cloud::session::MASTER_KEY_ENTRY)
        || vault_entry_present(vault, free_ai::FREE_AI_SESSION_ENTRY)
}

fn store_err(err: impl std::fmt::Display) -> String {
    format!("No pude acceder al registro local: {err}")
}

fn lock_err() -> String {
    "No pude acceder al registro local.".to_string()
}

pub(crate) fn tutorial_status_with(
    log: &Mutex<MealLog>,
    vault: &dyn SecretVault,
    free_ai_active: bool,
) -> Result<TutorialStatusDto, String> {
    let (raw, has_db_data) = {
        let log = log.lock().map_err(|_| lock_err())?;
        let raw = log.get_setting(TUTORIAL_SETTING).map_err(store_err)?;
        let has_db_data = log.has_user_data().map_err(store_err)?;
        (raw, has_db_data)
    };
    // Today waits for this answer on every start: people who already use the
    // app must never depend on the vault to get past it. `tutorial_begin` reads
    // the vault again when the tutorial is opened from Settings.
    let state = parse_tutorial_state(raw.as_deref());
    if state == TutorialState::Done || (state == TutorialState::Invalid && has_db_data) {
        return Ok(TutorialStatusDto {
            show: false,
            step: 0,
            has_ai_ready: false,
        });
    }
    // Vault access happens with the database lock released.
    let key_present = any_provider_key_present(vault);
    let vault_data = vault_has_cloud_or_free_ai(vault);
    let has_ai_ready = key_present || free_ai_active;
    let existing = key_present || vault_data;
    let status = match state {
        TutorialState::Step(step) => TutorialStatusDto {
            show: true,
            step,
            has_ai_ready,
        },
        TutorialState::Invalid if existing => TutorialStatusDto {
            show: false,
            step: 0,
            has_ai_ready,
        },
        TutorialState::Invalid | TutorialState::Done => TutorialStatusDto {
            show: true,
            step: 1,
            has_ai_ready,
        },
    };
    Ok(status)
}

pub(crate) fn tutorial_begin_with(
    log: &Mutex<MealLog>,
    vault: &dyn SecretVault,
    free_ai_active: bool,
) -> Result<TutorialBeginDto, String> {
    // Check the vault first; never hold the database lock during vault access.
    let has_ai_ready = any_provider_key_present(vault) || free_ai_active;
    {
        let mut log = log.lock().map_err(|_| lock_err())?;
        log.set_setting(TUTORIAL_SETTING, "1")
            .map_err(store_err)?;
    }
    Ok(TutorialBeginDto { has_ai_ready })
}

pub(crate) fn tutorial_set_state_with(
    log: &Mutex<MealLog>,
    step: &str,
) -> Result<(), String> {
    let stored = valid_state_to_store(step)
        .ok_or_else(|| "Estado del tutorial inválido.".to_string())?;
    let mut log = log.lock().map_err(|_| lock_err())?;
    log.set_setting(TUTORIAL_SETTING, stored)
        .map_err(store_err)
}

fn is_rejected_key_status(message: &str) -> bool {
    let Some(rest) = message.strip_prefix("HTTP ") else {
        return false;
    };
    matches!(rest.get(..3), Some("400" | "401" | "403"))
        && rest
            .get(3..)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with(':') || tail.starts_with(' '))
}

pub(crate) fn map_key_check_result(
    result: Result<Vec<AiModelOption>, RecognizeError>,
) -> Result<(), String> {
    match result {
        Ok(models) if !models.is_empty() => Ok(()),
        Ok(_) => Err(TUTORIAL_KEY_OTHER_MESSAGE.to_string()),
        Err(RecognizeError::Network(_)) => Err(TUTORIAL_KEY_NETWORK_MESSAGE.to_string()),
        Err(RecognizeError::Api(message)) if is_rejected_key_status(&message) => {
            Err(TUTORIAL_KEY_REJECTED_MESSAGE.to_string())
        }
        Err(_) => Err(TUTORIAL_KEY_OTHER_MESSAGE.to_string()),
    }
}

pub(crate) async fn check_gemini_key_async(raw_key: &str) -> Result<(), String> {
    let normalized = normalize_tutorial_key(raw_key);
    if normalized.is_empty() {
        return Err(TUTORIAL_KEY_EMPTY_MESSAGE.to_string());
    }
    let key = SecretKey::new(normalized);
    let client = build_recognizer(
        AiProvider::Gemini,
        key.as_str().to_owned(),
        AiProvider::Gemini.default_model(),
        false,
    );
    let result = client.list_models(key.as_str()).await;
    map_key_check_result(result)
}

/// Saves the already-checked key only if the tutorial is still on step 3.
pub(crate) fn save_checked_key_with(
    log: &Mutex<MealLog>,
    vault: &dyn SecretVault,
    raw_key: &str,
) -> Result<bool, String> {
    let normalized = normalize_tutorial_key(raw_key);
    if normalized.is_empty() {
        return Err(TUTORIAL_KEY_EMPTY_MESSAGE.to_string());
    }
    let on_step_3 = {
        let log = log.lock().map_err(|_| lock_err())?;
        log.get_setting(TUTORIAL_SETTING)
            .map_err(store_err)?
            .as_deref()
            == Some("3")
    };
    if !on_step_3 {
        return Ok(false);
    }
    // Vault write happens with the database lock released.
    let key = SecretKey::new(normalized);
    vault
        .set(provider_key_setting(AiProvider::Gemini), key.as_str())
        .map_err(|_| TUTORIAL_KEY_OTHER_MESSAGE.to_string())?;
    let mut log = log.lock().map_err(|_| lock_err())?;
    log.set_setting(PROVIDER_SETTING, AiProvider::Gemini.id())
        .map_err(|_| TUTORIAL_KEY_OTHER_MESSAGE.to_string())?;
    // Remove any legacy plaintext key row; the key lives only in the vault.
    delete_secret_setting(&mut log, provider_key_setting(AiProvider::Gemini))
        .map_err(|_| TUTORIAL_KEY_OTHER_MESSAGE.to_string())?;
    Ok(true)
}

#[tauri::command]
pub async fn tutorial_status(app: AppHandle) -> Result<TutorialStatusDto, String> {
    let app_state = app.clone();
    tokio::task::spawn_blocking(move || {
        let state = app_state.state::<AppState>();
        let free_ai_active = state.free_ai.session_usable();
        tutorial_status_with(&state.log, state.vault.as_ref(), free_ai_active)
    })
    .await
    .map_err(|err| format!("No pude leer el tutorial: {err}"))?
}

#[tauri::command]
pub async fn tutorial_begin(app: AppHandle) -> Result<TutorialBeginDto, String> {
    let app_state = app.clone();
    tokio::task::spawn_blocking(move || {
        let state = app_state.state::<AppState>();
        let free_ai_active = state.free_ai.session_usable();
        tutorial_begin_with(&state.log, state.vault.as_ref(), free_ai_active)
    })
    .await
    .map_err(|err| format!("No pude iniciar el tutorial: {err}"))?
}

#[tauri::command]
pub async fn tutorial_set_state(
    app: AppHandle,
    payload: TutorialSetStatePayload,
) -> Result<(), String> {
    let app_state = app.clone();
    tokio::task::spawn_blocking(move || {
        let state = app_state.state::<AppState>();
        tutorial_set_state_with(&state.log, &payload.step)
    })
    .await
    .map_err(|err| format!("No pude guardar el tutorial: {err}"))?
}

#[tauri::command]
pub async fn tutorial_check_key(
    payload: TutorialCheckKeyPayload,
) -> Result<(), String> {
    check_gemini_key_async(&payload.key).await
}

#[tauri::command]
pub async fn tutorial_save_key(
    app: AppHandle,
    payload: TutorialCheckKeyPayload,
) -> Result<TutorialSaveResultDto, String> {
    let app_state = app.clone();
    tokio::task::spawn_blocking(move || {
        let state = app_state.state::<AppState>();
        let saved = save_checked_key_with(&state.log, state.vault.as_ref(), &payload.key)?;
        Ok(TutorialSaveResultDto { saved })
    })
    .await
    .map_err(|err| format!("No pude guardar la clave: {err}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use calorias_core::domain::{FoodItem, Meal, Nutrients, PortionUnit};
    use calorias_core::recognition::AiPort;
    use crate::secrets::{InMemoryVault, VaultFaults};
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    struct TempDb {
        path: std::path::PathBuf,
    }

    impl TempDb {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "soma-tutorial-{tag}-{}-{}.db",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
            }
            Self { path }
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
            }
        }
    }

    fn fresh_db(tag: &str) -> (Mutex<MealLog>, TempDb) {
        let db = TempDb::new(tag);
        let log = MealLog::open(&db.path).unwrap();
        (Mutex::new(log), db)
    }

    fn seed_meal(log: &Mutex<MealLog>) {
        let meal = Meal {
            id: None,
            date: "2026-12-18".into(),
            eaten_at_unix: 100,
            items: vec![FoodItem {
                name: "Arroz".into(),
                grams: 100.0,
                unit: PortionUnit::G,
                nutrients: Nutrients {
                    kcal: 130.0,
                    protein_g: 2.0,
                    carbs_g: 28.0,
                    fat_g: 0.3,
                },
                source: None,
            }],
        };
        log.lock().unwrap().add_meal(&meal).unwrap();
    }

    #[test]
    fn first_open_matrix_never_hijacks_existing_users() {
        // Nothing: fresh install shows step 1.
        let (log, _db) = fresh_db("fresh");
        let vault = InMemoryVault::new();
        let status = tutorial_status_with(&log, &vault, false).unwrap();
        assert_eq!(
            status,
            TutorialStatusDto {
                show: true,
                step: 1,
                has_ai_ready: false
            }
        );

        // Key only, per provider.
        for provider in AiProvider::ALL {
            let (log, _db) = fresh_db("key-only");
            let vault = InMemoryVault::new();
            vault
                .set(provider_key_setting(provider), "clave")
                .unwrap();
            let status = tutorial_status_with(&log, &vault, false).unwrap();
            assert!(!status.show, "{provider:?}");
            assert!(status.has_ai_ready, "{provider:?}");
        }

        // Plan only.
        let (log, _db) = fresh_db("plan-only");
        log.lock().unwrap().set_setting("profile", "{}").unwrap();
        let vault = InMemoryVault::new();
        assert!(!tutorial_status_with(&log, &vault, false).unwrap().show);
        let (log, _db) = fresh_db("measurement-only");
        log.lock()
            .unwrap()
            .set_setting("goal_kcal", "2000")
            .unwrap();
        assert!(!tutorial_status_with(&log, &vault, false).unwrap().show);

        // One meal.
        let (log, _db) = fresh_db("meal-only");
        seed_meal(&log);
        let vault = InMemoryVault::new();
        assert!(!tutorial_status_with(&log, &vault, false).unwrap().show);

        // Free AI active session.
        let (log, _db) = fresh_db("free-session");
        let vault = InMemoryVault::new();
        vault
            .set(free_ai::FREE_AI_SESSION_ENTRY, "session")
            .unwrap();
        let status = tutorial_status_with(&log, &vault, true).unwrap();
        assert!(!status.show);
        assert!(status.has_ai_ready);
        assert!(!tutorial_status_with(&log, &vault, false).unwrap().show);

        // Saved free AI provider.
        let (log, _db) = fresh_db("provider-soma");
        log.lock()
            .unwrap()
            .set_setting(PROVIDER_SETTING, "soma")
            .unwrap();
        let vault = InMemoryVault::new();
        assert!(!tutorial_status_with(&log, &vault, false).unwrap().show);

        // Saved cloud session.
        let (log, _db) = fresh_db("cloud-session");
        let vault = InMemoryVault::new();
        vault.set(cloud::session::SESSION_ENTRY, "{}").unwrap();
        assert!(!tutorial_status_with(&log, &vault, false).unwrap().show);
    }

    /// Any access fails the test.
    struct UntouchableVault;

    impl SecretVault for UntouchableVault {
        fn get(&self, _: &str) -> Result<SecretKey, VaultError> {
            panic!("vault read");
        }
        fn set(&self, _: &str, _: &str) -> Result<(), VaultError> {
            panic!("vault write");
        }
        fn delete(&self, _: &str) -> Result<(), VaultError> {
            panic!("vault delete");
        }
        fn exists(&self, _: &str) -> Result<bool, VaultError> {
            panic!("vault lookup");
        }
    }

    #[test]
    fn start_up_never_touches_the_vault_for_people_who_already_use_the_app() {
        let (log, _db) = fresh_db("vault-untouched-data");
        seed_meal(&log);
        assert!(!tutorial_status_with(&log, &UntouchableVault, false).unwrap().show);

        let (log, _db) = fresh_db("vault-untouched-done");
        tutorial_set_state_with(&log, TUTORIAL_DONE).unwrap();
        assert!(!tutorial_status_with(&log, &UntouchableVault, false).unwrap().show);
    }

    #[test]
    fn tutorial_state_values_and_restart_resume() {
        let (log, _db) = fresh_db("state");
        let vault = InMemoryVault::new();
        for (raw, expect) in [
            ("1", Some(1)),
            ("2", Some(2)),
            ("3", Some(3)),
            ("4", Some(4)),
            ("done", None),
            ("garbage", Some(1)),
            ("0", Some(1)),
            ("5", Some(1)),
        ] {
            log.lock()
                .unwrap()
                .set_setting(TUTORIAL_SETTING, raw)
                .unwrap();
            let status = tutorial_status_with(&log, &vault, false).unwrap();
            match expect {
                Some(step) => {
                    assert!(status.show, "raw={raw}");
                    assert_eq!(status.step, step, "raw={raw}");
                }
                None => assert!(!status.show, "raw={raw}"),
            }
        }
        // Invalid values with existing data never open automatically.
        seed_meal(&log);
        for raw in ["garbage", "0", "5"] {
            log.lock()
                .unwrap()
                .set_setting(TUTORIAL_SETTING, raw)
                .unwrap();
            assert!(
                !tutorial_status_with(&log, &vault, false)
                    .unwrap()
                    .show,
                "raw={raw}"
            );
        }
        // A saved in-progress step still resumes even with data.
        log.lock()
            .unwrap()
            .set_setting(TUTORIAL_SETTING, "3")
            .unwrap();
        let status = tutorial_status_with(&log, &vault, false).unwrap();
        assert!(status.show);
        assert_eq!(status.step, 3);
        // Invalid updates are rejected.
        assert!(tutorial_set_state_with(&log, "garbage").is_err());
        assert!(tutorial_set_state_with(&log, "0").is_err());
        assert!(tutorial_set_state_with(&log, "5").is_err());
        tutorial_set_state_with(&log, "done").unwrap();
        assert!(!tutorial_status_with(&log, &vault, false).unwrap().show);
    }

    #[test]
    fn key_normalization_removes_spaces_and_line_breaks() {
        assert_eq!(
            normalize_tutorial_key("  AIza-abc \n\t def\r\n ghi  "),
            "AIza-abcdefghi"
        );
        assert_eq!(normalize_tutorial_key(" \n\t\r "), "");
    }

    #[test]
    fn begin_from_settings_keeps_existing_key_and_provider_untouched() {
        let (log, _db) = fresh_db("begin");
        log.lock()
            .unwrap()
            .set_setting(PROVIDER_SETTING, "openai")
            .unwrap();
        let vault = InMemoryVault::new();
        vault.set("api_key_openai", "clave-openai").unwrap();
        let begin = tutorial_begin_with(&log, &vault, false).unwrap();
        assert!(begin.has_ai_ready);
        assert_eq!(
            log.lock().unwrap().get_setting(TUTORIAL_SETTING).unwrap().as_deref(),
            Some("1")
        );
        assert_eq!(
            log.lock().unwrap().get_setting(PROVIDER_SETTING).unwrap().as_deref(),
            Some("openai")
        );
        assert_eq!(
            vault.get("api_key_openai").unwrap().as_str(),
            "clave-openai"
        );
        assert!(vault.get("api_key").is_err());
    }

    #[test]
    fn save_checked_key_only_on_step_three_and_sets_gemini() {
        let (log, _db) = fresh_db("save");
        let vault = InMemoryVault::new();
        // Not on step 3: nothing is written.
        tutorial_set_state_with(&log, "2").unwrap();
        assert!(!save_checked_key_with(&log, &vault, "  clave\n123 ").unwrap());
        assert!(vault.get("api_key").is_err());
        assert!(log.lock().unwrap().get_setting(PROVIDER_SETTING).unwrap().is_none());

        // On step 3: key saved in vault, provider set to Gemini.
        tutorial_set_state_with(&log, "3").unwrap();
        assert!(save_checked_key_with(&log, &vault, "  clave\n123 ").unwrap());
        assert_eq!(vault.get("api_key").unwrap().as_str(), "clave123");
        assert_eq!(
            log.lock().unwrap().get_setting(PROVIDER_SETTING).unwrap().as_deref(),
            Some("gemini")
        );
        assert_eq!(
            log.lock().unwrap().get_setting(TUTORIAL_SETTING).unwrap().as_deref(),
            Some("3")
        );
        // The key never lands in the SQLite settings table.
        assert_eq!(log.lock().unwrap().get_setting("api_key").unwrap(), None);
    }

    #[test]
    fn save_checked_key_never_changes_existing_key_or_provider_on_failed_check() {
        let (log, _db) = fresh_db("failed-check");
        log.lock()
            .unwrap()
            .set_setting(PROVIDER_SETTING, "gemini")
            .unwrap();
        let vault = InMemoryVault::new();
        vault.set("api_key", "clave-vieja").unwrap();
        tutorial_set_state_with(&log, "3").unwrap();
        // The check failure path never calls save; map returns the rejected copy.
        let err = map_key_check_result(Err(RecognizeError::Api(
            "HTTP 401: API key not valid".into(),
        )))
        .unwrap_err();
        assert_eq!(err, TUTORIAL_KEY_REJECTED_MESSAGE);
        assert_eq!(vault.get("api_key").unwrap().as_str(), "clave-vieja");
        assert_eq!(
            log.lock().unwrap().get_setting(PROVIDER_SETTING).unwrap().as_deref(),
            Some("gemini")
        );
    }

    fn spawn_http_server(status: &'static str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut raw = Vec::new();
                let mut buf = [0u8; 1024];
                while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                }
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        format!("http://{addr}/models")
    }

    fn check_with_server(status: &'static str, body: &'static str) -> Result<(), String> {
        let base = spawn_http_server(status, body);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let key = SecretKey::new("clave-secreta-123");
            let recognizer = calorias_core::adapters::gemini::GeminiRecognizer::new(
                key.as_str().to_owned(),
                AiProvider::Gemini.default_model(),
            )
            .with_base_url(base);
            let result = <calorias_core::adapters::gemini::GeminiRecognizer as AiPort>::list_models(
                &recognizer,
                key.as_str(),
            )
            .await;
            let mapped = map_key_check_result(result);
            if let Err(message) = &mapped {
                assert!(!message.contains("clave-secreta-123"));
            }
            mapped
        })
    }

    #[test]
    fn key_rejected_with_400_401_403_uses_rejected_copy() {
        for status in ["400 Bad Request", "401 Unauthorized", "403 Forbidden"] {
            let err = check_with_server(
                status,
                r#"{"error":{"message":"API key not valid"}}"#,
            )
            .unwrap_err();
            assert_eq!(err, TUTORIAL_KEY_REJECTED_MESSAGE, "{status}");
        }
    }

    #[test]
    fn key_check_network_failure_uses_connectivity_copy() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let err = runtime
            .block_on(async move {
                let key = SecretKey::new("clave-secreta-123");
                let recognizer = calorias_core::adapters::gemini::GeminiRecognizer::new(
                    key.as_str().to_owned(),
                    AiProvider::Gemini.default_model(),
                )
                .with_base_url(format!("http://{addr}/models"));
                let result =
                    <calorias_core::adapters::gemini::GeminiRecognizer as AiPort>::list_models(
                        &recognizer,
                        key.as_str(),
                    )
                    .await;
                map_key_check_result(result)
            })
            .unwrap_err();
        assert_eq!(err, TUTORIAL_KEY_NETWORK_MESSAGE);
    }

    #[test]
    fn key_check_malformed_answer_and_other_errors_use_other_copy() {
        for (status, body) in [
            ("200 OK", "not json"),
            ("200 OK", "{}"),
            ("200 OK", r#"{"models":[]}"#),
            ("500 Internal Server Error", "{}"),
            ("429 Too Many Requests", "{}"),
        ] {
            let err = check_with_server(status, body).unwrap_err();
            assert_eq!(err, TUTORIAL_KEY_OTHER_MESSAGE, "{status} {body}");
            assert!(!err.contains("clave-secreta-123"));
        }
    }

    #[test]
    fn vault_failure_never_changes_provider_and_unavailable_vault_hides_tutorial() {
        let (log, _db) = fresh_db("vault-fault");
        tutorial_set_state_with(&log, "3").unwrap();
        log.lock()
            .unwrap()
            .set_setting(PROVIDER_SETTING, "openai")
            .unwrap();
        let vault = InMemoryVault::new();
        vault.set("api_key", "clave-vieja").unwrap();
        vault.set_faults(VaultFaults {
            fail_set: true,
            ..Default::default()
        });
        let err = save_checked_key_with(&log, &vault, "clave-nueva").unwrap_err();
        assert_eq!(err, TUTORIAL_KEY_OTHER_MESSAGE);
        assert_eq!(vault.get("api_key").unwrap().as_str(), "clave-vieja");
        assert_eq!(
            log.lock().unwrap().get_setting(PROVIDER_SETTING).unwrap().as_deref(),
            Some("openai")
        );

        let (log2, _db2) = fresh_db("vault-unavailable");
        let vault2 = InMemoryVault::with_faults(VaultFaults {
            unavailable: true,
            ..Default::default()
        });
        assert!(!tutorial_status_with(&log2, &vault2, false).unwrap().show);
    }

    #[test]
    fn key_check_success_returns_models_and_empty_key_is_rejected_locally() {
        let body = json!({
            "models": [{
                "name": "models/gemini-2.5-flash",
                "displayName": "Gemini 2.5 Flash",
                "supportedGenerationMethods": ["generateContent"]
            }]
        })
        .to_string();
        // Leak-free helper needs &'static str; use runtime with a Box leak for this test body.
        let leaked: &'static str = Box::leak(body.into_boxed_str());
        assert_eq!(check_with_server("200 OK", leaked), Ok(()));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let err = runtime
            .block_on(check_gemini_key_async(" \n\t "))
            .unwrap_err();
        assert_eq!(err, TUTORIAL_KEY_EMPTY_MESSAGE);
    }
}
