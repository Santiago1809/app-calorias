//! S42: device-bound secret vault abstraction and startup migration.
//!
//! Secrets are encrypted by the Android Keystore plugin and never persisted in
//! plaintext on host builds. The trait is deliberately generic so cloud session
//! tokens and the cloud key can use the same vault later.

#[cfg(test)]
use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use calorias_core::adapters::sqlite::MealLog;
use calorias_core::secret_scrub::{
    SECRET_SETTING_KEYS, delete_secret_setting, pending_secret_keys, scrub_pending,
};
use zeroize::Zeroizing;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultError {
    Unavailable,
    NotFound,
    PermanentlyUndecryptable,
    Temporary,
}

impl VaultError {
    #[allow(dead_code)]
    pub fn code(self) -> &'static str {
        match self {
            VaultError::Unavailable => "unavailable",
            VaultError::NotFound => "not-found",
            VaultError::PermanentlyUndecryptable => "permanently-undecryptable",
            VaultError::Temporary => "temporary",
        }
    }
}

/// A secret value in memory that zeroizes on drop and never prints its content.
pub struct SecretKey(Zeroizing<String>);

impl SecretKey {
    pub fn new(value: impl Into<String>) -> Self {
        Self(Zeroizing::new(value.into()))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn is_configured(&self) -> bool {
        !self.as_str().trim().is_empty()
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey([REDACTED])")
    }
}

pub const VAULT_UNDECRYPTABLE_MESSAGE: &str =
    "No pude leer tu clave guardada. Escríbela de nuevo en Ajustes.";

pub trait SecretVault: Send + Sync {
    fn set(&self, name: &str, value: &str) -> Result<(), VaultError>;
    fn get(&self, name: &str) -> Result<SecretKey, VaultError>;
    fn delete(&self, name: &str) -> Result<(), VaultError>;
    fn exists(&self, name: &str) -> Result<bool, VaultError>;
}

/// Host builds refuse to persist secrets instead of falling back to plaintext.
pub struct UnavailableVault;

impl SecretVault for UnavailableVault {
    fn set(&self, _name: &str, _value: &str) -> Result<(), VaultError> {
        Err(VaultError::Unavailable)
    }

    fn get(&self, _name: &str) -> Result<SecretKey, VaultError> {
        Err(VaultError::Unavailable)
    }

    fn delete(&self, _name: &str) -> Result<(), VaultError> {
        Err(VaultError::Unavailable)
    }

    fn exists(&self, _name: &str) -> Result<bool, VaultError> {
        Err(VaultError::Unavailable)
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, Default)]
pub struct VaultFaults {
    pub fail_set: bool,
    pub fail_get: bool,
    pub fail_delete: bool,
    pub fail_exists: bool,
    pub unavailable: bool,
    pub permanent_on_get: bool,
}

#[cfg(test)]
#[derive(Default)]
pub struct InMemoryVault {
    entries: Mutex<HashMap<String, Zeroizing<String>>>,
    faults: Mutex<VaultFaults>,
}

#[cfg(test)]
impl InMemoryVault {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_faults(faults: VaultFaults) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            faults: Mutex::new(faults),
        }
    }

    pub fn set_faults(&self, faults: VaultFaults) {
        *self.faults.lock().unwrap() = faults;
    }

    pub fn entry_count(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

}

#[cfg(test)]
impl SecretVault for InMemoryVault {
    fn set(&self, name: &str, value: &str) -> Result<(), VaultError> {
        let faults = *self.faults.lock().unwrap();
        if faults.unavailable {
            return Err(VaultError::Unavailable);
        }
        if faults.fail_set {
            return Err(VaultError::Temporary);
        }
        if value.is_empty() {
            return Err(VaultError::Temporary);
        }
        self.entries
            .lock()
            .unwrap()
            .insert(name.to_owned(), Zeroizing::new(value.to_owned()));
        Ok(())
    }

    fn get(&self, name: &str) -> Result<SecretKey, VaultError> {
        let faults = *self.faults.lock().unwrap();
        if faults.unavailable {
            return Err(VaultError::Unavailable);
        }
        if faults.fail_get {
            return Err(VaultError::Temporary);
        }
        if faults.permanent_on_get {
            return Err(VaultError::PermanentlyUndecryptable);
        }
        let entries = self.entries.lock().unwrap();
        match entries.get(name) {
            Some(value) => Ok(SecretKey::new(value.as_str())),
            None => Err(VaultError::NotFound),
        }
    }

    fn delete(&self, name: &str) -> Result<(), VaultError> {
        let faults = *self.faults.lock().unwrap();
        if faults.unavailable {
            return Err(VaultError::Unavailable);
        }
        if faults.fail_delete {
            return Err(VaultError::Temporary);
        }
        self.entries.lock().unwrap().remove(name);
        Ok(())
    }

    fn exists(&self, name: &str) -> Result<bool, VaultError> {
        let faults = *self.faults.lock().unwrap();
        if faults.unavailable {
            return Err(VaultError::Unavailable);
        }
        if faults.fail_exists {
            return Err(VaultError::Temporary);
        }
        if faults.permanent_on_get {
            return Err(VaultError::PermanentlyUndecryptable);
        }
        Ok(self.entries.lock().unwrap().contains_key(name))
    }
}

#[cfg(target_os = "android")]
pub struct AndroidVault {
    handle: tauri::plugin::PluginHandle<tauri::Wry>,
}

#[cfg(target_os = "android")]
impl AndroidVault {
    pub fn new(handle: tauri::plugin::PluginHandle<tauri::Wry>) -> Self {
        Self { handle }
    }

    fn call(
        &self,
        command: &str,
        payload: serde_json::Value,
    ) -> Result<serde_json::Value, VaultError> {
        self.handle
            .run_mobile_plugin::<serde_json::Value>(command, payload)
            .map_err(map_plugin_error)
    }
}

#[cfg(target_os = "android")]
fn map_plugin_error(err: tauri::plugin::mobile::PluginInvokeError) -> VaultError {
    use tauri::plugin::mobile::PluginInvokeError;
    match err {
        PluginInvokeError::InvokeRejected(response) => match response.code.as_deref() {
            Some("NOT_FOUND") => VaultError::NotFound,
            Some("PERMANENTLY_UNDECRYPTABLE") => VaultError::PermanentlyUndecryptable,
            Some("UNAVAILABLE") => VaultError::Unavailable,
            _ => VaultError::Temporary,
        },
        _ => VaultError::Temporary,
    }
}

#[cfg(target_os = "android")]
impl SecretVault for AndroidVault {
    fn set(&self, name: &str, value: &str) -> Result<(), VaultError> {
        self.call(
            "setSecret",
            serde_json::json!({ "name": name, "value": value }),
        )
        .map(|_| ())
    }

    fn get(&self, name: &str) -> Result<SecretKey, VaultError> {
        let value = self.call("getSecret", serde_json::json!({ "name": name }))?;
        let raw = value
            .get("value")
            .and_then(|v| v.as_str())
            .ok_or(VaultError::Temporary)?;
        Ok(SecretKey::new(raw))
    }

    fn delete(&self, name: &str) -> Result<(), VaultError> {
        self.call("deleteSecret", serde_json::json!({ "name": name }))
            .map(|_| ())
    }

    fn exists(&self, name: &str) -> Result<bool, VaultError> {
        let value = self.call("existsSecret", serde_json::json!({ "name": name }))?;
        value
            .get("exists")
            .and_then(|v| v.as_bool())
            .ok_or(VaultError::Temporary)
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub migrated: usize,
    pub failed: usize,
    pub erased_plaintext: usize,
    pub scrub_ok: bool,
    pub scrub_pending: bool,
}

fn encrypt_and_verify(vault: &dyn SecretVault, name: &str, secret: &str) -> bool {
    if vault.set(name, secret).is_err() {
        return false;
    }
    match vault.get(name) {
        Ok(readback) => readback.as_str() == secret,
        Err(VaultError::PermanentlyUndecryptable) => {
            // The stored blob cannot be read back; remove the bad entry so a
            // retry can encrypt the still-preserved plaintext again.
            let _ = vault.delete(name);
            false
        }
        Err(_) => false,
    }
}

/// Migrates legacy plaintext `settings` keys into the vault, then scrubs the DB.
///
/// Idempotent and crash-safe at each step: a `VACUUM` or vault failure leaves
/// plaintext in place and retries on the next start. When both a vault entry
/// and plaintext exist, the vault entry wins; if it is permanently undecryptable
/// the plaintext is re-encrypted instead of being erased.
pub fn migrate_startup(log: &Mutex<MealLog>, vault: &dyn SecretVault) -> MigrationReport {
    let mut report = MigrationReport::default();
    for &name in SECRET_SETTING_KEYS {
        let plaintext = {
            let guard = match log.lock() {
                Ok(guard) => guard,
                Err(_) => {
                    report.failed += 1;
                    continue;
                }
            };
            match guard.get_setting(name) {
                Ok(value) => value,
                Err(_) => {
                    report.failed += 1;
                    continue;
                }
            }
        };
        let Some(raw) = plaintext else {
            continue;
        };
        let secret = raw.trim();
        if secret.is_empty() {
            // Empty legacy rows hold no secret; delete and scrub below.
            if let Ok(mut guard) = log.lock()
                && let Ok(removed) = delete_secret_setting(&mut guard, name)
            {
                report.erased_plaintext += removed;
            }
            continue;
        }

        let migrated = match vault.exists(name) {
            Ok(true) => match vault.get(name) {
                Ok(_) => {
                    // Both exist: the vault value wins.
                    true
                }
                Err(VaultError::PermanentlyUndecryptable) => {
                    let _ = vault.delete(name);
                    encrypt_and_verify(vault, name, secret)
                }
                Err(VaultError::NotFound) => encrypt_and_verify(vault, name, secret),
                Err(VaultError::Temporary) | Err(VaultError::Unavailable) => false,
            },
            Ok(false) => encrypt_and_verify(vault, name, secret),
            Err(VaultError::PermanentlyUndecryptable) => {
                let _ = vault.delete(name);
                encrypt_and_verify(vault, name, secret)
            }
            Err(VaultError::NotFound) => encrypt_and_verify(vault, name, secret),
            Err(VaultError::Temporary) | Err(VaultError::Unavailable) => false,
        };

        if !migrated {
            report.failed += 1;
            // Keep the plaintext for the next startup.
            continue;
        }
        report.migrated += 1;
        if let Ok(mut guard) = log.lock() {
            match delete_secret_setting(&mut guard, name) {
                Ok(removed) => {
                    report.erased_plaintext += removed;
                }
                Err(_) => {
                    report.failed += 1;
                }
            }
        } else {
            report.failed += 1;
        }
    }

    // Only scrub after every plaintext secret is gone; scrub deletes all legacy
    // secret rows and must never touch one whose encryption failed.
    let Ok(mut guard) = log.lock() else {
        report.scrub_pending = true;
        return report;
    };
    let still_plaintext = pending_secret_keys(&guard)
        .map(|keys| !keys.is_empty())
        .unwrap_or(true);
    if still_plaintext {
        report.scrub_pending = true;
        return report;
    }
    match scrub_pending(&mut guard) {
        Ok(_) => report.scrub_ok = true,
        Err(_) => report.scrub_pending = true,
    }
    report
}

/// Scrubs leftover plaintext rows only when no other legacy secret remains.
pub fn scrub_if_clean(log: &Mutex<MealLog>) -> bool {
    let Ok(mut guard) = log.lock() else {
        return false;
    };
    let has_pending = pending_secret_keys(&guard)
        .map(|keys| !keys.is_empty())
        .unwrap_or(true);
    if has_pending {
        return false;
    }
    scrub_pending(&mut guard).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use calorias_core::domain::{FoodItem, Meal, Nutrients, PortionUnit};
    use std::path::{Path, PathBuf};

    struct TempDb {
        path: PathBuf,
    }

    impl TempDb {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "soma-secrets-{tag}-{}-{}.db",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
            }
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
            }
        }
    }

    fn seed_keys(log: &mut MealLog, keys: &[(&str, &str)]) {
        for (name, value) in keys {
            log.set_setting(name, value).unwrap();
        }
        log.set_setting("goal_kcal", "2000").unwrap();
    }

    fn raw_contains(db: &TempDb, needle: &str) -> bool {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let path = format!("{}{suffix}", db.path().display());
            if let Ok(bytes) = std::fs::read(&path)
                && bytes
                    .windows(needle.len())
                    .any(|window| window == needle.as_bytes())
            {
                return true;
            }
        }
        false
    }

    fn sample_meal() -> Meal {
        Meal {
            id: None,
            date: "2026-03-01".into(),
            eaten_at_unix: 1_700_000_000,
            items: vec![FoodItem {
                name: "Arroz".into(),
                grams: 150.0,
                nutrients: Nutrients {
                    kcal: 195.0,
                    protein_g: 4.0,
                    carbs_g: 43.0,
                    fat_g: 0.4,
                },
                unit: PortionUnit::G,
                source: None,
            }],
        }
    }

    #[test]
    fn migrates_three_keys_into_vault_and_removes_plaintext_bytes() {
        let db = TempDb::new("three");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        seed_keys(
            &mut log.lock().unwrap(),
            &[
                ("api_key", "AIza-vault-gemini-123"),
                ("api_key_openai", "sk-vault-openai-456"),
                ("api_key_anthropic", "sk-ant-vault-789"),
            ],
        );
        log.lock().unwrap().add_meal(&sample_meal()).unwrap();
        let vault = InMemoryVault::new();
        let report = migrate_startup(&log, &vault);
        assert_eq!(report.migrated, 3);
        assert_eq!(report.failed, 0);
        assert_eq!(report.erased_plaintext, 3);
        assert!(report.scrub_ok);
        assert_eq!(vault.entry_count(), 3);
        for (name, expected) in [
            ("api_key", "AIza-vault-gemini-123"),
            ("api_key_openai", "sk-vault-openai-456"),
            ("api_key_anthropic", "sk-ant-vault-789"),
        ] {
            assert_eq!(vault.get(name).unwrap().as_str(), expected);
            assert_eq!(log.lock().unwrap().get_setting(name).unwrap(), None);
        }
        // Non-secret setting and user data survive.
        assert_eq!(
            log.lock().unwrap().get_setting("goal_kcal").unwrap().as_deref(),
            Some("2000")
        );
        assert_eq!(log.lock().unwrap().meals_on("2026-03-01").unwrap().len(), 1);
        drop(log);
        for planted in [
            "AIza-vault-gemini-123",
            "sk-vault-openai-456",
            "sk-ant-vault-789",
        ] {
            assert!(!raw_contains(&db, planted), "leaked {planted}");
        }
    }

    #[test]
    fn second_run_is_a_noop() {
        let db = TempDb::new("noop");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        seed_keys(&mut log.lock().unwrap(), &[("api_key", "AIza-once-123")]);
        let vault = InMemoryVault::new();
        let first = migrate_startup(&log, &vault);
        assert_eq!(first.migrated, 1);
        let second = migrate_startup(&log, &vault);
        assert_eq!(second.migrated, 0);
        assert_eq!(second.failed, 0);
        assert!(!second.scrub_pending);
        assert_eq!(vault.entry_count(), 1);
        assert_eq!(vault.get("api_key").unwrap().as_str(), "AIza-once-123");
    }

    #[test]
    fn vault_failure_keeps_plaintext_and_app_still_reads_it_next_start() {
        let db = TempDb::new("keep");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        seed_keys(&mut log.lock().unwrap(), &[("api_key", "AIza-keep-plain-123")]);
        let vault = InMemoryVault::with_faults(VaultFaults {
            fail_set: true,
            ..Default::default()
        });
        let failed = migrate_startup(&log, &vault);
        assert_eq!(failed.failed, 1);
        assert_eq!(failed.migrated, 0);
        assert_eq!(failed.erased_plaintext, 0);
        assert!(failed.scrub_pending);
        assert_eq!(
            log.lock().unwrap().get_setting("api_key").unwrap().as_deref(),
            Some("AIza-keep-plain-123")
        );
        drop(log);
        assert!(raw_contains(&db, "AIza-keep-plain-123"));

        // Next start with the vault available retries and succeeds.
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        let vault = InMemoryVault::new();
        let retry = migrate_startup(&log, &vault);
        assert_eq!(retry.migrated, 1);
        assert_eq!(retry.failed, 0);
        assert!(retry.scrub_ok);
        assert_eq!(
            log.lock().unwrap().get_setting("api_key").unwrap(),
            None
        );
        assert_eq!(vault.get("api_key").unwrap().as_str(), "AIza-keep-plain-123");
    }

    #[test]
    fn crash_after_encrypt_before_db_delete_keeps_vault_value() {
        // Simulates a crash after vault.set/verify but before deleting the row.
        let db = TempDb::new("crash1");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        seed_keys(
            &mut log.lock().unwrap(),
            &[("api_key", "AIza-both-same-123")],
        );
        let vault = InMemoryVault::new();
        vault.set("api_key", "AIza-both-same-123").unwrap();
        let report = migrate_startup(&log, &vault);
        assert_eq!(report.failed, 0);
        assert_eq!(report.erased_plaintext, 1);
        assert_eq!(log.lock().unwrap().get_setting("api_key").unwrap(), None);
        assert_eq!(vault.get("api_key").unwrap().as_str(), "AIza-both-same-123");
    }

    #[test]
    fn crash_before_verify_with_both_existing_prefers_vault_even_if_different() {
        let db = TempDb::new("crash2");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        seed_keys(&mut log.lock().unwrap(), &[("api_key", "AIza-old-plain-123")]);
        let vault = InMemoryVault::new();
        vault.set("api_key", "AIza-new-vault-456").unwrap();
        let report = migrate_startup(&log, &vault);
        assert_eq!(report.failed, 0);
        assert_eq!(log.lock().unwrap().get_setting("api_key").unwrap(), None);
        assert_eq!(vault.get("api_key").unwrap().as_str(), "AIza-new-vault-456");
        drop(log);
        assert!(!raw_contains(&db, "AIza-old-plain-123"));
    }

    #[test]
    fn crash_after_db_delete_before_scrub_cleans_bytes_next_start() {
        let db = TempDb::new("crash3");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        {
            let mut guard = log.lock().unwrap();
            guard.set_setting("api_key", "AIza-scrub-later-123").unwrap();
            delete_secret_setting(&mut guard, "api_key").unwrap();
        }
        let vault = InMemoryVault::new();
        vault.set("api_key", "AIza-scrub-later-123").unwrap();
        drop(log);
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        let report = migrate_startup(&log, &vault);
        assert!(report.scrub_ok);
        assert!(!report.scrub_pending);
        drop(log);
        assert!(!raw_contains(&db, "AIza-scrub-later-123"));
    }

    #[test]
    fn permanent_vault_error_with_plaintext_recovers_by_reencrypting() {
        let db = TempDb::new("permanent");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        seed_keys(
            &mut log.lock().unwrap(),
            &[("api_key", "AIza-recover-plain-123")],
        );
        // exists also reports permanent; delete succeeds, set fails only if get
        // permanent remains, so use a vault whose get is broken but exists works.
        struct BrokenGetVault {
            inner: InMemoryVault,
        }
        impl SecretVault for BrokenGetVault {
            fn set(&self, name: &str, value: &str) -> Result<(), VaultError> {
                self.inner.set(name, value)
            }
            fn get(&self, _name: &str) -> Result<SecretKey, VaultError> {
                Err(VaultError::PermanentlyUndecryptable)
            }
            fn delete(&self, name: &str) -> Result<(), VaultError> {
                self.inner.delete(name)
            }
            fn exists(&self, name: &str) -> Result<bool, VaultError> {
                self.inner.exists(name)
            }
        }
        let broken = BrokenGetVault {
            inner: InMemoryVault::new(),
        };
        let report = migrate_startup(&log, &broken);
        // set succeeds, verification fails permanently, so plaintext is kept.
        assert_eq!(report.failed, 1);
        assert_eq!(
            log.lock().unwrap().get_setting("api_key").unwrap().as_deref(),
            Some("AIza-recover-plain-123")
        );
        // Next start with a working vault migrates normally.
        let good = InMemoryVault::new();
        let retry = migrate_startup(&log, &good);
        assert_eq!(retry.failed, 0);
        assert_eq!(good.get("api_key").unwrap().as_str(), "AIza-recover-plain-123");
    }

    #[test]
    fn in_memory_vault_surfaces_every_typed_error_without_secret() {
        let vault = InMemoryVault::new();
        vault.set("api_key", "AIza-typed-secret-123").unwrap();
        assert!(vault.exists("api_key").unwrap());
        vault.set_faults(VaultFaults {
            fail_get: true,
            ..Default::default()
        });
        assert_eq!(vault.get("api_key").unwrap_err(), VaultError::Temporary);
        vault.set_faults(VaultFaults {
            fail_exists: true,
            ..Default::default()
        });
        assert_eq!(vault.exists("api_key").unwrap_err(), VaultError::Temporary);
        vault.set_faults(VaultFaults {
            fail_delete: true,
            ..Default::default()
        });
        assert_eq!(vault.delete("api_key").unwrap_err(), VaultError::Temporary);
        assert_eq!(vault.get("api_key").unwrap().as_str(), "AIza-typed-secret-123");
        vault.set_faults(VaultFaults {
            fail_set: true,
            ..Default::default()
        });
        assert_eq!(
            vault.set("api_key", "new-secret").unwrap_err(),
            VaultError::Temporary
        );
        vault.set_faults(VaultFaults {
            unavailable: true,
            ..Default::default()
        });
        for result in [
            vault.set("api_key", "x").map(|_| ()),
            vault.get("api_key").map(|_| ()),
            vault.delete("api_key"),
            vault.exists("api_key").map(|_| ()),
        ] {
            assert_eq!(result.unwrap_err(), VaultError::Unavailable);
        }
        // No error text contains the planted secret.
        for err in [VaultError::Unavailable, VaultError::NotFound, VaultError::PermanentlyUndecryptable, VaultError::Temporary] {
            let text = format!("{} {:?}", err.code(), err);
            assert!(!text.contains("AIza-typed-secret-123"));
        }
    }

    #[test]
    fn delete_does_not_resurrect_and_scrubs_plaintext() {
        let db = TempDb::new("delete");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        seed_keys(&mut log.lock().unwrap(), &[("api_key", "AIza-delete-me-123")]);
        let vault = InMemoryVault::new();
        migrate_startup(&log, &vault);
        // User deletes the key: remove DB legacy row (if any) then vault entry.
        {
            let mut guard = log.lock().unwrap();
            delete_secret_setting(&mut guard, "api_key").unwrap();
        }
        vault.delete("api_key").unwrap();
        assert!(scrub_if_clean(&log));
        assert!(!vault.exists("api_key").unwrap());
        // Restart migration: no plaintext, no vault entry, key stays gone.
        let report = migrate_startup(&log, &vault);
        assert_eq!(report.migrated, 0);
        assert!(!vault.exists("api_key").unwrap());
        assert_eq!(
            log.lock().unwrap().get_setting("api_key").unwrap(),
            None
        );
        drop(log);
        assert!(!raw_contains(&db, "AIza-delete-me-123"));
    }

    #[test]
    fn failed_migration_of_one_key_does_not_scrub_another_pending_key() {
        let db = TempDb::new("partial");
        let log = Mutex::new(MealLog::open(db.path()).unwrap());
        seed_keys(
            &mut log.lock().unwrap(),
            &[
                ("api_key", "AIza-partial-a-123"),
                ("api_key_openai", "sk-partial-b-456"),
            ],
        );
        // Vault rejects set only for OpenAI via a small wrapper.
        struct OneKeyFails {
            inner: InMemoryVault,
            fail: &'static str,
        }
        impl SecretVault for OneKeyFails {
            fn set(&self, name: &str, value: &str) -> Result<(), VaultError> {
                if name == self.fail {
                    return Err(VaultError::Temporary);
                }
                self.inner.set(name, value)
            }
            fn get(&self, name: &str) -> Result<SecretKey, VaultError> {
                self.inner.get(name)
            }
            fn delete(&self, name: &str) -> Result<(), VaultError> {
                self.inner.delete(name)
            }
            fn exists(&self, name: &str) -> Result<bool, VaultError> {
                self.inner.exists(name)
            }
        }
        let vault = OneKeyFails {
            inner: InMemoryVault::new(),
            fail: "api_key_openai",
        };
        let report = migrate_startup(&log, &vault);
        assert_eq!(report.migrated, 1);
        assert_eq!(report.failed, 1);
        assert!(report.scrub_pending);
        // The failed key's plaintext is preserved, not scrubbed away.
        assert_eq!(
            log.lock().unwrap().get_setting("api_key_openai").unwrap().as_deref(),
            Some("sk-partial-b-456")
        );
        assert_eq!(log.lock().unwrap().get_setting("api_key").unwrap(), None);
        assert_eq!(vault.get("api_key").unwrap().as_str(), "AIza-partial-a-123");
        // The pending marker is kept because another plaintext key still exists.
        drop(log);
    }

    #[test]
    fn secret_key_redacts_debug_output() {
        let key = SecretKey::new("AIza-debug-secret-123");
        let debug = format!("{key:?}");
        assert!(!debug.contains("AIza-debug-secret"));
        assert!(debug.contains("REDACTED"));
    }

    #[test]
    fn errors_do_not_contain_secret_values() {
        for err in [
            VaultError::Unavailable,
            VaultError::NotFound,
            VaultError::PermanentlyUndecryptable,
            VaultError::Temporary,
        ] {
            let text = format!("{} {:?}", err.code(), err);
            assert!(!text.contains("AIza"));
            assert!(!text.contains("sk-"));
        }
        assert_eq!(
            VAULT_UNDECRYPTABLE_MESSAGE,
            "No pude leer tu clave guardada. Escríbela de nuevo en Ajustes."
        );
    }
}
