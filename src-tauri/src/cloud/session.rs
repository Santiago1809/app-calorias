//! Encrypted device-vault storage for cloud session tokens and master key (S43(d)).
//!
//! Only vault entry names are fixed here. Values never touch SQLite, backups,
//! widget files, logs or errors; `MasterKey` stays zeroized when dropped.

use base64::{Engine as _, engine::general_purpose::STANDARD_NO_PAD};
use calorias_core::cloud_crypto::MasterKey;
use zeroize::Zeroizing;

use super::auth::CloudSession;
use crate::secrets::{SecretVault, VaultError};

pub const SESSION_ENTRY: &str = "cloud.session";
pub const MASTER_KEY_ENTRY: &str = "cloud.master_key";

pub fn store_session(vault: &dyn SecretVault, session: &CloudSession) -> Result<(), VaultError> {
    let encoded = Zeroizing::new(
        serde_json::to_string(session).map_err(|_| VaultError::Temporary)?,
    );
    vault.set(SESSION_ENTRY, &encoded)
}

pub fn load_session(vault: &dyn SecretVault) -> Result<Option<CloudSession>, VaultError> {
    match vault.get(SESSION_ENTRY) {
        Ok(secret) => {
            let parsed: CloudSession =
                serde_json::from_str(secret.as_str()).map_err(|_| VaultError::PermanentlyUndecryptable)?;
            Ok(Some(parsed))
        }
        Err(VaultError::NotFound) => Ok(None),
        Err(err) => Err(err),
    }
}

pub fn store_master_key(vault: &dyn SecretVault, key: &MasterKey) -> Result<(), VaultError> {
    let bytes = key.export_bytes();
    let encoded = Zeroizing::new(STANDARD_NO_PAD.encode(bytes.as_ref()));
    vault.set(MASTER_KEY_ENTRY, &encoded)
}

pub fn load_master_key(vault: &dyn SecretVault) -> Result<Option<MasterKey>, VaultError> {
    match vault.get(MASTER_KEY_ENTRY) {
        Ok(secret) => {
            let bytes = STANDARD_NO_PAD
                .decode(secret.as_str().trim().as_bytes())
                .map_err(|_| VaultError::PermanentlyUndecryptable)?;
            let key = MasterKey::import_bytes(&bytes)
                .map_err(|_| VaultError::PermanentlyUndecryptable)?;
            Ok(Some(key))
        }
        Err(VaultError::NotFound) => Ok(None),
        Err(err) => Err(err),
    }
}

pub fn exists_session(vault: &dyn SecretVault) -> Result<bool, VaultError> {
    vault.exists(SESSION_ENTRY)
}

pub fn exists_master_key(vault: &dyn SecretVault) -> Result<bool, VaultError> {
    vault.exists(MASTER_KEY_ENTRY)
}

/// Deletes both cloud entries, attempting both even when the first fails.
pub fn delete_all(vault: &dyn SecretVault) -> Result<(), VaultError> {
    let first = delete_session(vault);
    let second = delete_master_key(vault);
    match (first, second) {
        (Err(err), _) | (_, Err(err)) => Err(err),
        (Ok(()), Ok(())) => Ok(()),
    }
}

pub fn delete_session(vault: &dyn SecretVault) -> Result<(), VaultError> {
    vault.delete(SESSION_ENTRY)
}

pub fn delete_master_key(vault: &dyn SecretVault) -> Result<(), VaultError> {
    vault.delete(MASTER_KEY_ENTRY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::InMemoryVault;

    fn session() -> CloudSession {
        CloudSession {
            access_token: "access-123".into(),
            refresh_token: "refresh-456".into(),
            expires_at_ms: 999,
            user_id: "u1".into(),
            email: "a@b.test".into(),
            signed_out: false,
        }
    }

    #[test]
    fn session_and_key_roundtrip_only_through_vault() {
        let vault = InMemoryVault::new();
        let s = session();
        store_session(&vault, &s).unwrap();
        let loaded = load_session(&vault).unwrap().unwrap();
        assert_eq!(loaded.access_token, "access-123");
        assert_eq!(loaded.refresh_token, "refresh-456");
        assert_eq!(loaded.user_id, "u1");
        // Synthetic raw key fixture without Argon2.
        let raw = [7u8; 48];
        let master = MasterKey::import_bytes(&raw).unwrap();
        store_master_key(&vault, &master).unwrap();
        let loaded_key = load_master_key(&vault).unwrap().unwrap();
        assert_eq!(loaded_key.account_salt(), master.account_salt());
        assert_eq!(loaded_key.record_id_key().record_id("meal", "x"), master.record_id_key().record_id("meal", "x"));
    }

    #[test]
    fn corrupt_key_entry_is_not_a_secret_leak() {
        let vault = InMemoryVault::new();
        vault.set(MASTER_KEY_ENTRY, "not-base64!").unwrap();
        assert!(matches!(
            load_master_key(&vault),
            Err(VaultError::PermanentlyUndecryptable)
        ));
        let err = match load_master_key(&vault) {
            Err(err) => err,
            Ok(_) => panic!("corrupt key must fail"),
        };
        assert!(!format!("{err:?}").contains("not-base64"));
    }
}
