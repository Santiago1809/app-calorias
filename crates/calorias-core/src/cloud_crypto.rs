//! End-to-end encryption core for the optional cloud sync (S32).
//!
//! Scheme summary (full rationale in `docs/cloud-crypto.md`):
//! 1. A 24-word English BIP-39 recovery phrase is generated on device.
//! 2. The phrase seed (BIP-39 PBKDF2) feeds Argon2id with a per-account
//!    random 16-byte salt prefixed by the fixed context `soma/cloud/v1`,
//!    producing a 32-byte master key.
//! 3. HKDF-SHA256 separates purpose-bound sub-keys (`data`, `auth-binding`).
//! 4. Records are encrypted with XChaCha20-Poly1305 and a fresh 24-byte
//!    nonce; record id, schema version and user id are authenticated as AAD.

use std::io::{Read, Write};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use bip39::{Language, Mnemonic};
use chacha20poly1305::{
    Key, KeyInit, XChaCha20Poly1305, XNonce,
    aead::{
        Aead, Payload,
        stream::{DecryptorBE32, EncryptorBE32, Nonce as StreamNonce, StreamBE32},
    },
};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

const CONTEXT: &[u8] = b"soma/cloud/v1";
const ARGON2_M_COST_KIB: u32 = 65_536; // 64 MiB
const ARGON2_T_COST: u32 = 3;
const ARGON2_P_COST: u32 = 1;
const PHRASE_WORDS: usize = 24;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;
const ALG_NAME: &str = "xchacha20poly1305";
const ENVELOPE_VERSION: u64 = 1;
const TAG_LEN: usize = 16;

/// Errors from the cloud crypto core. Never carries key material or plaintext.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("random number generator failed")]
    Rng,
    #[error("recovery phrase must have 24 words, got {0}")]
    InvalidWordCount(usize),
    #[error("recovery phrase has an unknown word at position {0}")]
    UnknownWord(usize),
    #[error("recovery phrase checksum is invalid")]
    InvalidChecksum,
    #[error("invalid recovery phrase")]
    InvalidPhrase,
    #[error("key derivation failed")]
    Derivation,
    #[error("invalid record context: {0}")]
    InvalidContext(&'static str),
    #[error("malformed envelope: {0}")]
    Malformed(&'static str),
    #[error("unsupported envelope version: {0}")]
    UnsupportedVersion(u64),
    #[error("unsupported envelope algorithm")]
    UnsupportedAlgorithm,
    #[error("authentication failed: wrong key or tampered data")]
    AuthenticationFailed,
    #[error("I/O error: {0}")]
    Io(String),
}

/// Purpose of a derived sub-key. Each purpose yields an independent key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPurpose {
    Data,
    AuthBinding,
    RecordId,
}

impl KeyPurpose {
    fn label(self) -> &'static str {
        match self {
            KeyPurpose::Data => "data",
            KeyPurpose::AuthBinding => "auth-binding",
            KeyPurpose::RecordId => "record-id",
        }
    }
}

/// A validated 24-word BIP-39 recovery phrase. Zeroized on drop; no Debug/Display.
///
/// ```compile_fail
/// let _ = format!("{:?}", calorias_core::cloud_crypto::RecoveryPhrase::parse(""));
/// ```
pub struct RecoveryPhrase {
    phrase: Zeroizing<String>,
}

impl RecoveryPhrase {
    /// Generates a fresh 24-word English BIP-39 phrase from the OS CSPRNG.
    pub fn generate() -> Result<Self, CryptoError> {
        let mut entropy = Zeroizing::new([0u8; 32]);
        getrandom::getrandom(entropy.as_mut()).map_err(|_| CryptoError::Rng)?;
        let mnemonic =
            Mnemonic::from_entropy_in(Language::English, entropy.as_ref()).map_err(map_bip39)?;
        Ok(Self::from_mnemonic(&mnemonic))
    }

    /// Normalizes (NFKD, lowercase, collapsed whitespace) and validates a
    /// user-typed 24-word phrase. Only the English word list is accepted.
    pub fn parse(input: &str) -> Result<Self, CryptoError> {
        let nfkd = Zeroizing::new(input.nfkd().collect::<String>());
        let lowered = Zeroizing::new(nfkd.to_lowercase());
        let normalized = Zeroizing::new(
            lowered
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        );
        let count = normalized.split(' ').filter(|w| !w.is_empty()).count();
        if count != PHRASE_WORDS {
            return Err(CryptoError::InvalidWordCount(count));
        }
        let mnemonic = Mnemonic::parse_in_normalized(Language::English, &normalized)
            .map_err(map_bip39)?;
        Ok(Self::from_mnemonic(&mnemonic))
    }

    fn from_mnemonic(mnemonic: &Mnemonic) -> Self {
        let joined = mnemonic.words().collect::<Vec<_>>().join(" ");
        Self {
            phrase: Zeroizing::new(joined),
        }
    }

    /// Exposes the canonical phrase (needed to display the backup to the user).
    /// Callers must not log or persist it in clear text.
    pub fn as_str(&self) -> &str {
        self.phrase.as_str()
    }
}

fn map_bip39(err: bip39::Error) -> CryptoError {
    match err {
        bip39::Error::BadWordCount(n) => CryptoError::InvalidWordCount(n),
        bip39::Error::UnknownWord(i) => CryptoError::UnknownWord(i),
        bip39::Error::InvalidChecksum => CryptoError::InvalidChecksum,
        _ => CryptoError::InvalidPhrase,
    }
}

/// Generates the per-account random 16-byte KDF salt.
pub fn generate_account_salt() -> Result<[u8; SALT_LEN], CryptoError> {
    let mut salt = [0u8; SALT_LEN];
    getrandom::getrandom(&mut salt).map_err(|_| CryptoError::Rng)?;
    Ok(salt)
}

/// Master key derived from the recovery phrase and account salt.
/// Zeroized on drop; no Debug/Display/Serialize/Clone.
///
/// ```compile_fail
/// fn needs_debug<T: std::fmt::Debug>() {}
/// needs_debug::<calorias_core::cloud_crypto::MasterKey>();
/// ```
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct MasterKey {
    bytes: [u8; KEY_LEN],
    account_salt: [u8; SALT_LEN],
}

/// Key dedicated to record payload encryption (purpose `data`).
/// Zeroized on drop; no Debug/Display/Serialize/Clone.
///
/// ```compile_fail
/// fn needs_debug<T: std::fmt::Debug>() {}
/// needs_debug::<calorias_core::cloud_crypto::DataKey>();
/// ```
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct DataKey {
    bytes: [u8; KEY_LEN],
}

/// Key dedicated to auth binding (purpose `auth-binding`), never used for
/// payload encryption. Zeroized on drop; no Debug/Display/Serialize/Clone.
///
/// ```compile_fail
/// fn needs_debug<T: std::fmt::Debug>() {}
/// needs_debug::<calorias_core::cloud_crypto::AuthBindingKey>();
/// ```
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct AuthBindingKey {
    bytes: [u8; KEY_LEN],
}

/// Key dedicated to deriving opaque server record ids (purpose `record-id`).
/// Zeroized on drop; no Debug/Display/Serialize/Clone.
///
/// ```compile_fail
/// fn needs_debug<T: std::fmt::Debug>() {}
/// needs_debug::<calorias_core::cloud_crypto::RecordIdKey>();
/// ```
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct RecordIdKey {
    bytes: [u8; KEY_LEN],
}

#[cfg(test)]
pub(crate) fn test_master_key(bytes: [u8; KEY_LEN], account_salt: [u8; SALT_LEN]) -> MasterKey {
    MasterKey { bytes, account_salt }
}

impl MasterKey {
    /// Exports the raw master key and account salt for the device vault
    /// (48 bytes: 32-byte key followed by the 16-byte salt). The result
    /// zeroizes on drop; callers must never log or persist it outside the
    /// encrypted vault.
    pub fn export_bytes(&self) -> Zeroizing<[u8; KEY_LEN + SALT_LEN]> {
        let mut out = Zeroizing::new([0u8; KEY_LEN + SALT_LEN]);
        out[..KEY_LEN].copy_from_slice(&self.bytes);
        out[KEY_LEN..].copy_from_slice(&self.account_salt);
        out
    }

    /// Imports a master key exported by [`MasterKey::export_bytes`].
    pub fn import_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        if bytes.len() != KEY_LEN + SALT_LEN {
            return Err(CryptoError::Malformed("invalid master key length"));
        }
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        let mut salt = Zeroizing::new([0u8; SALT_LEN]);
        key.copy_from_slice(&bytes[..KEY_LEN]);
        salt.copy_from_slice(&bytes[KEY_LEN..]);
        Ok(MasterKey {
            bytes: *key,
            account_salt: *salt,
        })
    }

    /// Derives the purpose-bound sub-key for `purpose` via HKDF-SHA256.
    fn derive_subkey(&self, purpose: KeyPurpose) -> [u8; KEY_LEN] {
        let hkdf = Hkdf::<Sha256>::new(Some(&self.account_salt), &self.bytes);
        let mut info = Vec::with_capacity(CONTEXT.len() + 1 + purpose.label().len());
        info.extend_from_slice(CONTEXT);
        info.push(b'/');
        info.extend_from_slice(purpose.label().as_bytes());
        let mut okm = Zeroizing::new([0u8; KEY_LEN]);
        hkdf.expand(&info, okm.as_mut())
            .expect("32 bytes is a valid HKDF-SHA256 output length");
        *okm
    }

    /// Sub-key for record payload encryption.
    pub fn data_key(&self) -> DataKey {
        DataKey {
            bytes: self.derive_subkey(KeyPurpose::Data),
        }
    }

    /// Sub-key for authentication binding; must only be used for that purpose.
    pub fn auth_binding_key(&self) -> AuthBindingKey {
        AuthBindingKey {
            bytes: self.derive_subkey(KeyPurpose::AuthBinding),
        }
    }

    /// Sub-key for opaque record identifiers; must only be used for that purpose.
    pub fn record_id_key(&self) -> RecordIdKey {
        RecordIdKey {
            bytes: self.derive_subkey(KeyPurpose::RecordId),
        }
    }

    /// Returns the per-account KDF salt embedded in the master key.
    pub fn account_salt(&self) -> [u8; SALT_LEN] {
        self.account_salt
    }
}

impl DataKey {
    /// Constant-time equality for key comparison.
    pub fn ct_eq(&self, other: &Self) -> bool {
        bool::from(self.bytes.ct_eq(&other.bytes))
    }
}

impl AuthBindingKey {
    /// Constant-time equality for key comparison.
    pub fn ct_eq(&self, other: &Self) -> bool {
        bool::from(self.bytes.ct_eq(&other.bytes))
    }
}

impl RecordIdKey {
    /// Constant-time equality for key comparison.
    pub fn ct_eq(&self, other: &Self) -> bool {
        bool::from(self.bytes.ct_eq(&other.bytes))
    }

    /// Derives the opaque server record id: HMAC-SHA256 over
    /// `kind || 0x00 || local_id`, returned as lowercase hex.
    pub fn record_id(&self, kind: &str, local_id: &str) -> String {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.bytes)
            .expect("HMAC accepts any key length");
        mac.update(kind.as_bytes());
        mac.update(&[0u8]);
        mac.update(local_id.as_bytes());
        let digest = mac.finalize().into_bytes();
        let mut out = String::with_capacity(digest.len() * 2);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for b in digest {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
        out
    }
}

/// Derives the master key from a 24-word phrase and per-account salt with
/// Argon2id (64 MiB, t=3, p=1), salt = `soma/cloud/v1` || account_salt,
/// password = BIP-39 seed of the phrase (empty passphrase).
pub fn derive_master_key(
    phrase: &RecoveryPhrase,
    account_salt: &[u8; SALT_LEN],
) -> Result<MasterKey, CryptoError> {
    let mnemonic = Mnemonic::parse_in_normalized(Language::English, phrase.as_str())
        .map_err(map_bip39)?;
    let seed = Zeroizing::new(mnemonic.to_seed(""));

    let mut salt = Zeroizing::new([0u8; CONTEXT.len() + SALT_LEN]);
    salt[..CONTEXT.len()].copy_from_slice(CONTEXT);
    salt[CONTEXT.len()..].copy_from_slice(account_salt);

    let params = Params::new(ARGON2_M_COST_KIB, ARGON2_T_COST, ARGON2_P_COST, Some(KEY_LEN))
        .map_err(|_| CryptoError::Derivation)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

    let mut bytes = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(seed.as_ref(), salt.as_ref(), bytes.as_mut())
        .map_err(|_| CryptoError::Derivation)?;

    Ok(MasterKey {
        bytes: *bytes,
        account_salt: *account_salt,
    })
}

fn validate_context(record_id: &str, user_id: &str) -> Result<(), CryptoError> {
    if record_id.is_empty() || record_id.contains(':') {
        return Err(CryptoError::InvalidContext(
            "record_id must be non-empty and contain no ':'",
        ));
    }
    if user_id.is_empty() || user_id.contains(':') {
        return Err(CryptoError::InvalidContext(
            "user_id must be non-empty and contain no ':'",
        ));
    }
    Ok(())
}

fn build_aad(record_id: &str, schema_version: u32, user_id: &str) -> Vec<u8> {
    format!("{record_id}:{schema_version}:{user_id}").into_bytes()
}

fn random_nonce() -> Result<[u8; NONCE_LEN], CryptoError> {
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::getrandom(&mut nonce).map_err(|_| CryptoError::Rng)?;
    Ok(nonce)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    v: u64,
    alg: String,
    nonce: String,
    ct: String,
}

fn seal_with_nonce(
    key: &DataKey,
    record_id: &str,
    schema_version: u32,
    user_id: &str,
    plaintext: &[u8],
    nonce: &[u8; NONCE_LEN],
) -> Result<String, CryptoError> {
    validate_context(record_id, user_id)?;
    let aad = build_aad(record_id, schema_version, user_id);
    let cipher = XChaCha20Poly1305::new(Key::from_slice(&key.bytes));
    let ct = cipher
        .encrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| CryptoError::AuthenticationFailed)?;
    let envelope = Envelope {
        v: ENVELOPE_VERSION,
        alg: ALG_NAME.to_string(),
        nonce: URL_SAFE_NO_PAD.encode(nonce),
        ct: URL_SAFE_NO_PAD.encode(ct),
    };
    serde_json::to_string(&envelope).map_err(|_| CryptoError::Malformed("encoding failed"))
}

/// Encrypts a record payload and returns a compact JSON envelope string.
/// `record_id`, `schema_version` and `user_id` are authenticated as AAD.
pub fn encrypt_record(
    key: &DataKey,
    record_id: &str,
    schema_version: u32,
    user_id: &str,
    plaintext: &[u8],
) -> Result<String, CryptoError> {
    let nonce = random_nonce()?;
    seal_with_nonce(key, record_id, schema_version, user_id, plaintext, &nonce)
}

/// Decrypts a record envelope. Authentication failure intentionally reports a
/// single `AuthenticationFailed` error for wrong key and tampered data alike.
pub fn decrypt_record(
    key: &DataKey,
    record_id: &str,
    schema_version: u32,
    user_id: &str,
    envelope_json: &str,
) -> Result<Vec<u8>, CryptoError> {
    validate_context(record_id, user_id)?;
    let envelope: Envelope =
        serde_json::from_str(envelope_json).map_err(|_| CryptoError::Malformed("invalid JSON"))?;
    if envelope.v != ENVELOPE_VERSION {
        return Err(CryptoError::UnsupportedVersion(envelope.v));
    }
    if envelope.alg != ALG_NAME {
        return Err(CryptoError::UnsupportedAlgorithm);
    }
    let nonce_vec = URL_SAFE_NO_PAD
        .decode(envelope.nonce.as_bytes())
        .map_err(|_| CryptoError::Malformed("invalid nonce encoding"))?;
    let nonce: [u8; NONCE_LEN] = nonce_vec
        .try_into()
        .map_err(|_| CryptoError::Malformed("invalid nonce length"))?;
    let ct = URL_SAFE_NO_PAD
        .decode(envelope.ct.as_bytes())
        .map_err(|_| CryptoError::Malformed("invalid ciphertext encoding"))?;
    if ct.len() < TAG_LEN {
        return Err(CryptoError::Malformed("ciphertext too short"));
    }

    let aad = build_aad(record_id, schema_version, user_id);
    let cipher = XChaCha20Poly1305::new(Key::from_slice(&key.bytes));
    cipher
        .decrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &ct,
                aad: &aad,
            },
        )
        .map_err(|_| CryptoError::AuthenticationFailed)
}



// ---------------------------------------------------------------------------
// Password-protected backup envelopes (S34). Same Argon2id + XChaCha20-Poly1305
// primitives as the cloud scheme, but keyed by a normal user password (>= 8
// characteres) with a random 16-byte salt. KDF parameters read from a file are
// bounded before any expensive derivation.
// ---------------------------------------------------------------------------

const BACKUP_CONTEXT: &[u8] = b"soma/backup/v1";
pub const BACKUP_PASSWORD_MIN_CHARS: usize = 8;
pub const BACKUP_PASSWORD_MAX_BYTES: usize = 1024;
pub const BACKUP_STREAM_CHUNK_BYTES: usize = 1024 * 1024;
const BACKUP_M_COST_KIB: u32 = 65_536;
const BACKUP_T_COST: u32 = 3;
const BACKUP_P_COST: u32 = 1;
const BACKUP_M_MIN_KIB: u32 = 8_192;
const BACKUP_M_MAX_KIB: u32 = 131_072;
const BACKUP_T_MAX: u32 = 10;
const BACKUP_P_MAX: u32 = 4;
const BACKUP_MAGIC: &[u8; 8] = b"SOMABKUP";
const BACKUP_STREAM_VERSION: u16 = 1;
const BACKUP_HEADER_MAX_BYTES: usize = 2048;
const BACKUP_NONCE_PREFIX_LEN: usize = 19;
const BACKUP_TAG_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordKdf {
    algorithm: String,
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BackupHeader {
    kdf: PasswordKdf,
    salt: String,
    nonce_prefix: String,
}

fn validate_kdf(kdf: &PasswordKdf) -> Result<(), CryptoError> {
    if kdf.algorithm != "argon2id"
        || !(BACKUP_M_MIN_KIB..=BACKUP_M_MAX_KIB).contains(&kdf.m_cost_kib)
        || !(1..=BACKUP_T_MAX).contains(&kdf.t_cost)
        || !(1..=BACKUP_P_MAX).contains(&kdf.p_cost)
    {
        return Err(CryptoError::Malformed(
            "unsupported or excessive KDF parameters",
        ));
    }
    Ok(())
}

fn derive_backup_key(
    password: &str,
    salt: &[u8; SALT_LEN],
    kdf: &PasswordKdf,
) -> Result<Zeroizing<[u8; KEY_LEN]>, CryptoError> {
    validate_kdf(kdf)?;
    let params = Params::new(kdf.m_cost_kib, kdf.t_cost, kdf.p_cost, Some(KEY_LEN))
        .map_err(|_| CryptoError::Malformed("invalid KDF parameters"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut salt_input = Zeroizing::new([0u8; BACKUP_CONTEXT.len() + SALT_LEN]);
    salt_input[..BACKUP_CONTEXT.len()].copy_from_slice(BACKUP_CONTEXT);
    salt_input[BACKUP_CONTEXT.len()..].copy_from_slice(salt);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(password.as_bytes(), salt_input.as_ref(), key.as_mut())
        .map_err(|_| CryptoError::Derivation)?;
    Ok(key)
}

fn read_full_or_eof(reader: &mut impl Read, buf: &mut [u8]) -> Result<usize, CryptoError> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(CryptoError::Io(err.to_string())),
        }
    }
    Ok(filled)
}

fn read_exact_io(reader: &mut impl Read, buf: &mut [u8]) -> Result<(), CryptoError> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => return Err(CryptoError::Malformed("truncated encrypted backup")),
            Ok(n) => filled += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(CryptoError::Io(err.to_string())),
        }
    }
    Ok(())
}

/// True when `path` starts with the binary encrypted-backup magic.
pub fn is_backup_encrypted_magic(prefix: &[u8]) -> bool {
    prefix.len() >= BACKUP_MAGIC.len() && &prefix[..BACKUP_MAGIC.len()] == BACKUP_MAGIC
}

fn stream_nonce(
    prefix: &[u8; BACKUP_NONCE_PREFIX_LEN],
) -> StreamNonce<XChaCha20Poly1305, StreamBE32<XChaCha20Poly1305>> {
    *StreamNonce::<XChaCha20Poly1305, StreamBE32<XChaCha20Poly1305>>::from_slice(prefix)
}

fn write_frame(writer: &mut impl Write, ct: &[u8]) -> Result<(), CryptoError> {
    let len = u32::try_from(ct.len()).map_err(|_| CryptoError::Malformed("chunk too large"))?;
    writer
        .write_all(&len.to_le_bytes())
        .map_err(|e| CryptoError::Io(e.to_string()))?;
    writer
        .write_all(ct)
        .map_err(|e| CryptoError::Io(e.to_string()))?;
    Ok(())
}

fn read_frame(reader: &mut impl Read) -> Result<Option<Vec<u8>>, CryptoError> {
    let mut len_buf = [0u8; 4];
    let mut filled = 0usize;
    while filled < 4 {
        match reader.read(&mut len_buf[filled..]) {
            Ok(0) if filled == 0 => return Ok(None),
            Ok(0) => return Err(CryptoError::Malformed("truncated encrypted backup")),
            Ok(n) => filled += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(CryptoError::Io(err.to_string())),
        }
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if !(BACKUP_TAG_BYTES..=BACKUP_STREAM_CHUNK_BYTES + BACKUP_TAG_BYTES).contains(&len) {
        return Err(CryptoError::Malformed("invalid encrypted chunk length"));
    }
    let mut chunk = vec![0u8; len];
    read_exact_io(reader, &mut chunk)?;
    Ok(Some(chunk))
}

/// Encrypts a plaintext stream with a user password using the STREAM
/// construction of XChaCha20-Poly1305 with 1 MiB chunks and a binary
/// length-bounded header (magic, version, KDF parameters, salt, nonce prefix).
/// The complete header is authenticated as AAD of every chunk.
pub fn encrypt_backup_stream(
    password: &str,
    plaintext: &mut impl Read,
    ciphertext: &mut impl Write,
) -> Result<(), CryptoError> {
    if password.chars().count() < BACKUP_PASSWORD_MIN_CHARS
        || password.len() > BACKUP_PASSWORD_MAX_BYTES
    {
        return Err(CryptoError::InvalidPhrase);
    }
    let salt = generate_account_salt()?;
    let kdf = PasswordKdf {
        algorithm: "argon2id".to_string(),
        m_cost_kib: BACKUP_M_COST_KIB,
        t_cost: BACKUP_T_COST,
        p_cost: BACKUP_P_COST,
    };
    let key = derive_backup_key(password, &salt, &kdf)?;
    let mut nonce_prefix = [0u8; BACKUP_NONCE_PREFIX_LEN];
    getrandom::getrandom(&mut nonce_prefix).map_err(|_| CryptoError::Rng)?;
    let header = BackupHeader {
        kdf,
        salt: URL_SAFE_NO_PAD.encode(salt),
        nonce_prefix: URL_SAFE_NO_PAD.encode(nonce_prefix),
    };
    let header_json =
        serde_json::to_vec(&header).map_err(|_| CryptoError::Malformed("encoding failed"))?;
    if header_json.len() > BACKUP_HEADER_MAX_BYTES {
        return Err(CryptoError::Malformed("header too large"));
    }
    let mut prefix = Vec::with_capacity(14 + header_json.len());
    prefix.extend_from_slice(BACKUP_MAGIC);
    prefix.extend_from_slice(&BACKUP_STREAM_VERSION.to_le_bytes());
    prefix.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
    prefix.extend_from_slice(&header_json);
    ciphertext
        .write_all(&prefix)
        .map_err(|e| CryptoError::Io(e.to_string()))?;

    let nonce = stream_nonce(&nonce_prefix);
    let mut encryptor = Some(EncryptorBE32::<XChaCha20Poly1305>::new(
        Key::from_slice(key.as_ref()),
        &nonce,
    ));
    let mut current = vec![0u8; BACKUP_STREAM_CHUNK_BYTES];
    let mut next = vec![0u8; BACKUP_STREAM_CHUNK_BYTES];
    let mut current_len = read_full_or_eof(plaintext, &mut current)?;
    loop {
        let next_len = if current_len == 0 {
            0
        } else {
            read_full_or_eof(plaintext, &mut next)?
        };
        if next_len == 0 {
            let enc = encryptor
                .take()
                .ok_or(CryptoError::Malformed("stream state invalid"))?;
            let ct = enc
                .encrypt_last(Payload {
                    msg: &current[..current_len],
                    aad: &prefix,
                })
                .map_err(|_| CryptoError::AuthenticationFailed)?;
            write_frame(ciphertext, &ct)?;
            break;
        }
        let enc = encryptor
            .as_mut()
            .ok_or(CryptoError::Malformed("stream state invalid"))?;
        let ct = enc
            .encrypt_next(Payload {
                msg: &current[..current_len],
                aad: &prefix,
            })
            .map_err(|_| CryptoError::AuthenticationFailed)?;
        write_frame(ciphertext, &ct)?;
        std::mem::swap(&mut current, &mut next);
        current_len = next_len;
    }
    Ok(())
}

/// Decrypts and authenticates an encrypted backup stream chunk by chunk.
/// Header length and KDF parameters are bounded before Argon2 runs. On any
/// error the caller must discard the partial plaintext output.
pub fn decrypt_backup_stream(
    password: &str,
    ciphertext: &mut impl Read,
    plaintext: &mut impl Write,
) -> Result<(), CryptoError> {
    if password.is_empty() || password.len() > BACKUP_PASSWORD_MAX_BYTES {
        return Err(CryptoError::AuthenticationFailed);
    }
    let mut fixed = [0u8; 14];
    read_exact_io(ciphertext, &mut fixed)?;
    if &fixed[..8] != BACKUP_MAGIC {
        return Err(CryptoError::Malformed("unknown encrypted backup format"));
    }
    let version = u16::from_le_bytes([fixed[8], fixed[9]]);
    if version != BACKUP_STREAM_VERSION {
        return Err(CryptoError::UnsupportedVersion(u64::from(version)));
    }
    let header_len = u32::from_le_bytes([fixed[10], fixed[11], fixed[12], fixed[13]]) as usize;
    if header_len == 0 || header_len > BACKUP_HEADER_MAX_BYTES {
        return Err(CryptoError::Malformed("invalid encrypted header length"));
    }
    let mut header_bytes = vec![0u8; header_len];
    read_exact_io(ciphertext, &mut header_bytes)?;
    let header: BackupHeader = serde_json::from_slice(&header_bytes)
        .map_err(|_| CryptoError::Malformed("invalid encrypted header"))?;
    validate_kdf(&header.kdf)?;
    let salt_vec = URL_SAFE_NO_PAD
        .decode(header.salt.as_bytes())
        .map_err(|_| CryptoError::Malformed("invalid salt encoding"))?;
    let salt: [u8; SALT_LEN] = salt_vec
        .try_into()
        .map_err(|_| CryptoError::Malformed("invalid salt length"))?;
    let nonce_vec = URL_SAFE_NO_PAD
        .decode(header.nonce_prefix.as_bytes())
        .map_err(|_| CryptoError::Malformed("invalid nonce encoding"))?;
    if nonce_vec.len() != BACKUP_NONCE_PREFIX_LEN {
        return Err(CryptoError::Malformed("invalid nonce length"));
    }
    let mut nonce_prefix = [0u8; BACKUP_NONCE_PREFIX_LEN];
    nonce_prefix.copy_from_slice(&nonce_vec);
    let key = derive_backup_key(password, &salt, &header.kdf)?;
    let mut prefix = Vec::with_capacity(14 + header_len);
    prefix.extend_from_slice(&fixed);
    prefix.extend_from_slice(&header_bytes);
    let nonce = stream_nonce(&nonce_prefix);
    let mut decryptor = Some(DecryptorBE32::<XChaCha20Poly1305>::new(
        Key::from_slice(key.as_ref()),
        &nonce,
    ));
    let mut current = read_frame(ciphertext)?
        .ok_or(CryptoError::Malformed("empty encrypted stream"))?;
    loop {
        let next = read_frame(ciphertext)?;
        if let Some(next_chunk) = next {
            let dec = decryptor
                .as_mut()
                .ok_or(CryptoError::Malformed("stream state invalid"))?;
            let pt = dec
                .decrypt_next(Payload {
                    msg: &current,
                    aad: &prefix,
                })
                .map_err(|_| CryptoError::AuthenticationFailed)?;
            plaintext
                .write_all(&pt)
                .map_err(|e| CryptoError::Io(e.to_string()))?;
            current = next_chunk;
        } else {
            let dec = decryptor
                .take()
                .ok_or(CryptoError::Malformed("stream state invalid"))?;
            let pt = dec
                .decrypt_last(Payload {
                    msg: &current,
                    aad: &prefix,
                })
                .map_err(|_| CryptoError::AuthenticationFailed)?;
            plaintext
                .write_all(&pt)
                .map_err(|e| CryptoError::Io(e.to_string()))?;
            break;
        }
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    // Official BIP-39 256-bit zero-entropy vector (English).
    const VECTOR_PHRASE: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art";
    const VECTOR_SEED_TREZOR: &str = "bda85446c68413707090a52022edd26a1c9462295029f2e60cd7c4f2bbd3097170af7a4d73245cafa9c3cca8d561a7c3de6f5d4a10be8ed2a5e608d68f92fcc8";
    const KAT_MASTER: &str = "00fca7d3918096d9cd52e07d4367901269eef37d4ca5ab0ce349f3e4667a4be8";
    const KAT_DATA: &str = "de9c65b63c08d3d254f73791f1f97f3255e12e41a676c883a6b91620e8f689fa";
    const KAT_AUTH: &str = "737d375eb68bdcae8e12e128a06ba2184edfcc9dc43f3bf6af998ec42949fef1";
    const KAT_ENVELOPE: &str = r#"{"v":1,"alg":"xchacha20poly1305","nonce":"AAECAwQFBgcICQoLDA0ODxAREhMUFRYX","ct":"5e87evYf6Lpoy8c1wExkYYXlP2pVwTY"}"#;
    const KAT_MASTER_SALT0: &str = "9bbc29055fdf36c102e2acb2ea4f39d6e88027fe86c540bbaff2d5a2b2b7e3e3";
    const KDF_BUDGET_DEBUG: Duration = Duration::from_secs(30);

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn fixed_salt() -> [u8; 16] {
        let mut salt = [0u8; 16];
        for (i, b) in salt.iter_mut().enumerate() {
            *b = i as u8;
        }
        salt
    }

    fn fixed_nonce() -> [u8; 24] {
        let mut nonce = [0u8; 24];
        for (i, b) in nonce.iter_mut().enumerate() {
            *b = i as u8;
        }
        nonce
    }

    fn other_phrase() -> RecoveryPhrase {
        // Valid 24-word phrase distinct from the vector (replace entropy bits).
        let mnemonic = Mnemonic::from_entropy_in(Language::English, &[0x11u8; 32]).unwrap();
        let phrase = mnemonic.words().collect::<Vec<_>>().join(" ");
        RecoveryPhrase::parse(&phrase).unwrap()
    }

    fn parse_env(json: &str) -> Envelope {
        serde_json::from_str(json).unwrap()
    }

    fn unhex(h: &str) -> [u8; 32] {
        let mut out = [0u8; 32];
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap();
        }
        out
    }

    fn kat_data_key() -> DataKey {
        DataKey {
            bytes: unhex(KAT_DATA),
        }
    }

    fn flip_b64_byte(encoded: &str, index: usize) -> String {
        let mut bytes = URL_SAFE_NO_PAD.decode(encoded.as_bytes()).unwrap();
        bytes[index] ^= 0x01;
        URL_SAFE_NO_PAD.encode(bytes)
    }

    #[test]
    fn official_bip39_vectors() {
        let mnemonic = Mnemonic::parse_in_normalized(Language::English, VECTOR_PHRASE).unwrap();
        assert_eq!(mnemonic.to_entropy(), vec![0u8; 32]);
        assert_eq!(
            hex(&mnemonic.to_seed("TREZOR")),
            VECTOR_SEED_TREZOR
        );
        let parsed = RecoveryPhrase::parse(VECTOR_PHRASE).unwrap();
        assert_eq!(parsed.as_str(), VECTOR_PHRASE);
    }

    #[test]
    fn phrase_normalizes_case_whitespace_and_nfkd() {
        let canonical = RecoveryPhrase::parse(VECTOR_PHRASE).unwrap();
        let messy = format!(
            "  ABANDON\tabandon\nabandon\r\nabandon  abandon {}  ",
            // Fullwidth "ａｂａｎｄｏｎ" normalizes via NFKD to "abandon".
            "ａｂａｎｄｏｎ abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art"
        );
        let parsed = RecoveryPhrase::parse(&messy).unwrap();
        assert_eq!(parsed.as_str(), canonical.as_str());
    }

    #[test]
    fn phrase_rejects_wrong_counts_checksum_and_unknown_words() {
        let words: Vec<&str> = VECTOR_PHRASE.split(' ').collect();
        let twenty_three = words[..23].join(" ");
        assert_eq!(
            RecoveryPhrase::parse(&twenty_three).err(),
            Some(CryptoError::InvalidWordCount(23))
        );
        let twenty_five = format!("{VECTOR_PHRASE} abandon");
        assert_eq!(
            RecoveryPhrase::parse(&twenty_five).err(),
            Some(CryptoError::InvalidWordCount(25))
        );
        assert_eq!(
            RecoveryPhrase::parse("").err(),
            Some(CryptoError::InvalidWordCount(0))
        );
        let mut bad_checksum = words.clone();
        bad_checksum[23] = "abandon";
        assert_eq!(
            RecoveryPhrase::parse(&bad_checksum.join(" ")).err(),
            Some(CryptoError::InvalidChecksum)
        );
        let mut unknown = words.clone();
        unknown[5] = "notaword";
        assert_eq!(
            RecoveryPhrase::parse(&unknown.join(" ")).err(),
            Some(CryptoError::UnknownWord(5))
        );
    }

    #[test]
    fn phrase_generation_is_24_words_and_random() {
        let a = RecoveryPhrase::generate().unwrap();
        let b = RecoveryPhrase::generate().unwrap();
        assert_eq!(a.as_str().split(' ').count(), 24);
        assert_ne!(a.as_str(), b.as_str());
        let parsed = RecoveryPhrase::parse(a.as_str()).unwrap();
        assert_eq!(parsed.as_str(), a.as_str());
    }

    #[test]
    fn key_derivation_kat_and_determinism() {
        let phrase = RecoveryPhrase::parse(VECTOR_PHRASE).unwrap();
        let master = derive_master_key(&phrase, &fixed_salt()).unwrap();
        assert_eq!(hex(&master.bytes), KAT_MASTER);
        let data = master.data_key();
        let auth = master.auth_binding_key();
        assert_eq!(hex(&data.bytes), KAT_DATA);
        assert_eq!(hex(&auth.bytes), KAT_AUTH);
        assert_ne!(data.bytes, auth.bytes);

        let again = derive_master_key(&phrase, &fixed_salt()).unwrap();
        assert_eq!(hex(&again.bytes), KAT_MASTER);
        assert!(again.data_key().ct_eq(&data));
        assert!(again.auth_binding_key().ct_eq(&auth));

        let other_salt = derive_master_key(&phrase, &[0u8; 16]).unwrap();
        assert_eq!(hex(&other_salt.bytes), KAT_MASTER_SALT0);
        assert_ne!(other_salt.bytes, master.bytes);
        assert_ne!(other_salt.data_key().bytes, data.bytes);
        assert!(!other_salt.data_key().ct_eq(&data));

        let other = derive_master_key(&other_phrase(), &fixed_salt()).unwrap();
        assert_ne!(other.bytes, master.bytes);
        assert_ne!(other.data_key().bytes, data.bytes);
    }

    #[test]
    fn envelope_kat_with_fixed_nonce() {
        let data = kat_data_key();
        let env = seal_with_nonce(&data, "rec-1", 1, "user-1", b"{\"x\":1}", &fixed_nonce()).unwrap();
        assert_eq!(env, KAT_ENVELOPE);
        let plain = decrypt_record(&data, "rec-1", 1, "user-1", &env).unwrap();
        assert_eq!(plain, b"{\"x\":1}");
    }

    #[test]
    fn envelope_roundtrips_empty_and_large_payloads() {
        let key = kat_data_key();
        for payload in [vec![], vec![0u8], vec![0xffu8; 1], vec![0x42u8; 65_536], vec![0xabu8; 2 * 1024 * 1024]] {
            let env = encrypt_record(&key, "rec-42", 7, "user-9", &payload).unwrap();
            let out = decrypt_record(&key, "rec-42", 7, "user-9", &env).unwrap();
            assert_eq!(out, payload);
        }
    }

    #[test]
    fn wrong_key_is_rejected() {
        let key = kat_data_key();
        let env = encrypt_record(&key, "rec-1", 1, "user-1", b"secret").unwrap();
        let mut wrong = DataKey { bytes: [0x11u8; 32] };
        assert_eq!(
            decrypt_record(&wrong, "rec-1", 1, "user-1", &env).err(),
            Some(CryptoError::AuthenticationFailed)
        );
        let mut zero = DataKey { bytes: [0u8; 32] };
        assert_eq!(
            decrypt_record(&zero, "rec-1", 1, "user-1", &env).err(),
            Some(CryptoError::AuthenticationFailed)
        );
        wrong.zeroize();
        zero.zeroize();
    }

    #[test]
    fn tampering_and_context_swaps_are_rejected() {
        let key = kat_data_key();
        let env = encrypt_record(&key, "rec-1", 1, "user-1", b"payload").unwrap();
        let base = parse_env(&env);

        let mut e = base;
        e.v = 2;
        let v2 = serde_json::to_string(&e).unwrap();
        assert_eq!(
            decrypt_record(&key, "rec-1", 1, "user-1", &v2).err(),
            Some(CryptoError::UnsupportedVersion(2))
        );

        let e = parse_env(&env);
        let bad_alg = serde_json::to_string(&Envelope { alg: "aes-gcm".to_string(), ..e }).unwrap();
        assert_eq!(
            decrypt_record(&key, "rec-1", 1, "user-1", &bad_alg).err(),
            Some(CryptoError::UnsupportedAlgorithm)
        );

        let e = parse_env(&env);
        let bad_nonce = serde_json::to_string(&Envelope {
            nonce: flip_b64_byte(&e.nonce, 0),
            ..e
        })
        .unwrap();
        assert_eq!(
            decrypt_record(&key, "rec-1", 1, "user-1", &bad_nonce).err(),
            Some(CryptoError::AuthenticationFailed)
        );

        let e = parse_env(&env);
        let bad_ct = serde_json::to_string(&Envelope {
            ct: flip_b64_byte(&e.ct, 0),
            ..e
        })
        .unwrap();
        assert_eq!(
            decrypt_record(&key, "rec-1", 1, "user-1", &bad_ct).err(),
            Some(CryptoError::AuthenticationFailed)
        );

        // Flipped tag bit at the end of ct.
        let e = parse_env(&env);
        let ct_len = URL_SAFE_NO_PAD.decode(e.ct.as_bytes()).unwrap().len();
        let bad_tag = serde_json::to_string(&Envelope {
            ct: flip_b64_byte(&e.ct, ct_len - 1),
            ..e
        })
        .unwrap();
        assert_eq!(
            decrypt_record(&key, "rec-1", 1, "user-1", &bad_tag).err(),
            Some(CryptoError::AuthenticationFailed)
        );

        // AAD swaps.
        for (rid, ver, uid) in [
            ("rec-2", 1u32, "user-1"),
            ("rec-1", 2, "user-1"),
            ("rec-1", 1, "user-2"),
        ] {
            assert_eq!(
                decrypt_record(&key, rid, ver, uid, &env).err(),
                Some(CryptoError::AuthenticationFailed)
            );
        }

        // Truncated / empty / huge / malformed envelopes.
        let e = parse_env(&env);
        let ct_bytes = URL_SAFE_NO_PAD.decode(e.ct.as_bytes()).unwrap();
        let short = serde_json::to_string(&Envelope {
            ct: URL_SAFE_NO_PAD.encode(&ct_bytes[..8]),
            ..parse_env(&env)
        })
        .unwrap();
        assert_eq!(
            decrypt_record(&key, "rec-1", 1, "user-1", &short).err(),
            Some(CryptoError::Malformed("ciphertext too short"))
        );
        let truncated_tag = serde_json::to_string(&Envelope {
            ct: URL_SAFE_NO_PAD.encode(&ct_bytes[..ct_bytes.len() - 1]),
            ..parse_env(&env)
        })
        .unwrap();
        assert_eq!(
            decrypt_record(&key, "rec-1", 1, "user-1", &truncated_tag).err(),
            Some(CryptoError::AuthenticationFailed)
        );
        let empty_ct = serde_json::to_string(&Envelope {
            ct: String::new(),
            ..parse_env(&env)
        })
        .unwrap();
        assert!(matches!(
            decrypt_record(&key, "rec-1", 1, "user-1", &empty_ct),
            Err(CryptoError::Malformed(_))
        ));
        let empty_nonce = serde_json::to_string(&Envelope {
            nonce: String::new(),
            ..parse_env(&env)
        })
        .unwrap();
        assert!(matches!(
            decrypt_record(&key, "rec-1", 1, "user-1", &empty_nonce),
            Err(CryptoError::Malformed(_))
        ));
        let padded_nonce = serde_json::to_string(&Envelope {
            nonce: format!("{}=", parse_env(&env).nonce),
            ..parse_env(&env)
        })
        .unwrap();
        assert!(matches!(
            decrypt_record(&key, "rec-1", 1, "user-1", &padded_nonce),
            Err(CryptoError::Malformed(_))
        ));
        let extra_field = env.replacen('{', r#"{"extra":true,"#, 1);
        assert!(matches!(
            decrypt_record(&key, "rec-1", 1, "user-1", &extra_field),
            Err(CryptoError::Malformed(_))
        ));
        let missing_field = r#"{"v":1,"alg":"xchacha20poly1305","nonce":"AAECAwQFBgcICQoLDA0ODxAREhMUFRYX"}"#;
        assert!(matches!(
            decrypt_record(&key, "rec-1", 1, "user-1", missing_field),
            Err(CryptoError::Malformed(_))
        ));
        let huge_malformed = "x".repeat(2 * 1024 * 1024);
        assert!(matches!(
            decrypt_record(&key, "rec-1", 1, "user-1", &huge_malformed),
            Err(CryptoError::Malformed(_))
        ));
        let huge_ct = serde_json::to_string(&Envelope {
            ct: URL_SAFE_NO_PAD.encode(vec![0u8; 1024 * 1024]),
            ..parse_env(&env)
        })
        .unwrap();
        assert_eq!(
            decrypt_record(&key, "rec-1", 1, "user-1", &huge_ct).err(),
            Some(CryptoError::AuthenticationFailed)
        );
        for bad_json in ["", "{}", "null", "[]", "not json"] {
            assert!(matches!(
                decrypt_record(&key, "rec-1", 1, "user-1", bad_json),
                Err(CryptoError::Malformed(_))
            ));
        }
    }

    #[test]
    fn context_must_be_unambiguous() {
        let key = kat_data_key();
        for (rid, uid) in [("", "u"), ("r", ""), ("a:b", "u"), ("r", "u:v")] {
            assert!(matches!(
                encrypt_record(&key, rid, 1, uid, b"x"),
                Err(CryptoError::InvalidContext(_))
            ));
        }
        let env = encrypt_record(&key, "rec", 1, "user", b"x").unwrap();
        assert!(matches!(
            decrypt_record(&key, "a:b", 1, "user", &env),
            Err(CryptoError::InvalidContext(_))
        ));
    }

    #[test]
    fn nonces_are_unique_and_ciphertexts_differ() {
        let key = kat_data_key();
        let mut nonces = HashSet::new();
        let mut envelopes = HashSet::new();
        for _ in 0..10_000 {
            let env = encrypt_record(&key, "rec-1", 1, "user-1", b"same plaintext").unwrap();
            let nonce = parse_env(&env).nonce;
            assert!(nonces.insert(nonce), "nonce repeated");
            assert!(envelopes.insert(env), "envelope repeated");
        }
        assert_eq!(nonces.len(), 10_000);
        assert_eq!(envelopes.len(), 10_000);
    }

    #[test]
    fn key_types_zeroize_and_traits() {
        fn assert_zeroize_on_drop<T: ZeroizeOnDrop>() {}
        assert_zeroize_on_drop::<MasterKey>();
        assert_zeroize_on_drop::<DataKey>();
        assert_zeroize_on_drop::<AuthBindingKey>();

        let mut data = kat_data_key();
        let mut auth = AuthBindingKey { bytes: [0x5au8; 32] };
        let mut master = MasterKey { bytes: [0xa5u8; 32], account_salt: [7u8; 16] };
        assert!(data.bytes.iter().any(|&b| b != 0));
        data.zeroize();
        auth.zeroize();
        master.zeroize();
        assert!(data.bytes.iter().all(|&b| b == 0));
        assert!(auth.bytes.iter().all(|&b| b == 0));
        assert!(master.bytes.iter().all(|&b| b == 0));
        assert!(master.account_salt.iter().all(|&b| b == 0));
    }

    #[test]
    fn kdf_timing_budget() {
        let phrase = RecoveryPhrase::parse(VECTOR_PHRASE).unwrap();
        let start = Instant::now();
        let _key = derive_master_key(&phrase, &fixed_salt()).unwrap();
        let elapsed = start.elapsed();
        println!("KDF elapsed (current build profile): {} ms", elapsed.as_millis());
        assert!(
            elapsed < KDF_BUDGET_DEBUG,
            "KDF took {:?}, budget {:?}",
            elapsed,
            KDF_BUDGET_DEBUG
        );
    }
    #[test]
    fn master_key_export_import_roundtrips_and_rejects_bad_lengths() {
        let original = MasterKey {
            bytes: [0x3cu8; KEY_LEN],
            account_salt: [0x17u8; SALT_LEN],
        };
        let exported = original.export_bytes();
        assert_eq!(exported.len(), KEY_LEN + SALT_LEN);
        let restored = MasterKey::import_bytes(exported.as_ref()).unwrap();
        assert_eq!(original.bytes, restored.bytes);
        assert_eq!(original.account_salt, restored.account_salt);
        assert_eq!(
            original.record_id_key().record_id("meal", "id-1"),
            restored.record_id_key().record_id("meal", "id-1")
        );
        assert_eq!(
            original.data_key().bytes, restored.data_key().bytes,
            "derived data key preserved"
        );
        for bad in [&[][..], &[0u8; KEY_LEN][..], &[0u8; KEY_LEN + SALT_LEN + 1][..]] {
            assert!(matches!(
                MasterKey::import_bytes(bad),
                Err(CryptoError::Malformed(_))
            ));
        }
    }

}
