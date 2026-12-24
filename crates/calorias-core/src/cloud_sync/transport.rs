//! Transport port for cloud sync and the Supabase PostgREST adapter.

use std::future::Future;

use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

use super::ConsentInfo;

pub const PULL_LIMIT: u32 = 200;
pub const MAX_PULL_LIMIT: u32 = 500;

/// Typed transport failures. They never carry tokens, envelopes or plaintext.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TransportError {
    #[error("no network connection")]
    Network,
    #[error("access token expired or unauthorized")]
    Unauthorized,
    #[error("account storage quota exceeded")]
    Quota,
    #[error("conflict while updating a record")]
    Conflict,
    #[error("server schema is newer than this app supports")]
    SchemaTooNew,
    #[error("server is older than this app requires")]
    SchemaTooOld,
    #[error("server error")]
    Server,
    #[error("invalid server address or publishable key: {0}")]
    InvalidConfig(&'static str),
    #[error("region not allowed")]
    Region,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountInfo {
    pub salt: [u8; 16],
    pub key_check: String,
    pub last_seq: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PushRecord {
    pub record_id: String,
    pub base_seq: i64,
    pub edited_at_ms: i64,
    pub device_id: String,
    pub deleted: bool,
    pub schema_version: u32,
    pub payload: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AppliedRecord {
    pub record_id: String,
    pub seq: i64,
    pub edited_at_ms: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteRecord {
    pub record_id: String,
    pub seq: i64,
    pub edited_at_ms: i64,
    pub device_id: String,
    pub deleted: bool,
    pub schema_version: u32,
    #[serde(default)]
    pub payload: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConflictEntry {
    pub record_id: String,
    #[serde(default)]
    pub stored: Option<RemoteRecord>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PushResult {
    #[serde(default)]
    pub applied: Vec<AppliedRecord>,
    #[serde(default)]
    pub conflicts: Vec<ConflictEntry>,
    #[serde(default)]
    pub last_seq: i64,
}

/// Async transport port. Credentials are passed per call; the server derives
/// the caller's user id from the access token (`auth.uid()`), never a parameter.
pub trait CloudTransport {
    fn get_account(
        &self,
        access_token: &str,
    ) -> impl Future<Output = Result<Option<AccountInfo>, TransportError>>;

    fn create_account(
        &self,
        access_token: &str,
        salt: &[u8; 16],
        key_check: &str,
        consent: &ConsentInfo,
    ) -> impl Future<Output = Result<bool, TransportError>>;

    fn push_records(
        &self,
        access_token: &str,
        records: &[PushRecord],
    ) -> impl Future<Output = Result<PushResult, TransportError>>;

    fn pull_records(
        &self,
        access_token: &str,
        after_seq: i64,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<RemoteRecord>, TransportError>>;

    fn delete_account(
        &self,
        access_token: &str,
    ) -> impl Future<Output = Result<(), TransportError>>;
}

/// Supabase PostgREST adapter. Holds only the public endpoint and publishable
/// key; tokens are supplied per call. Never logs requests or responses.
pub struct SupabaseTransport {
    base_url: String,
    publishable_key: String,
    client: reqwest::Client,
}

impl SupabaseTransport {
    pub fn new(
        base_url: impl Into<String>,
        publishable_key: impl Into<String>,
    ) -> Result<Self, TransportError> {
        let raw_base = base_url.into();
        let base_url = validate_base_url(&raw_base)?;
        let publishable_key = publishable_key.into();
        if publishable_key.trim().is_empty()
            || publishable_key.contains(['\r', '\n'])
        {
            return Err(TransportError::InvalidConfig(
                "publishable key is empty or invalid",
            ));
        }
        let client = crate::http::client_builder()
            .build()
            .map_err(|_| TransportError::Server)?;
        Ok(Self {
            base_url,
            publishable_key,
            client,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    async fn rpc(
        &self,
        access_token: &str,
        function: &str,
        body: &Value,
    ) -> Result<Value, TransportError> {
        if access_token.trim().is_empty() || access_token.contains(['\r', '\n']) {
            return Err(TransportError::Unauthorized);
        }
        let url = format!("{}/rest/v1/rpc/{function}", self.base_url);
        let response = self
            .client
            .post(url)
            .header("apikey", &self.publishable_key)
            .header("Authorization", format!("Bearer {access_token}"))
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .json(body)
            .send()
            .await
            .map_err(|_| TransportError::Network)?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(|_| TransportError::Network)?;
        if status.is_success() {
            return serde_json::from_slice::<Value>(&bytes)
                .map_err(|_| TransportError::Server);
        }
        let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
        Err(classify_failure(status.as_u16(), &text))
    }
}

fn validate_base_url(raw: &str) -> Result<String, TransportError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['\r', '\n']) {
        return Err(TransportError::InvalidConfig("empty server address"));
    }
    let url = Url::parse(trimmed)
        .map_err(|_| TransportError::InvalidConfig("not a valid URL"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(TransportError::InvalidConfig(
            "credentials in the server address are not allowed",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(TransportError::InvalidConfig(
            "query string or fragment in the server address",
        ));
    }
    match url.scheme() {
        "https" => {}
        "http" => {
            let host = url.host_str().unwrap_or("");
            let loopback = matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]");
            if !loopback {
                return Err(TransportError::InvalidConfig(
                    "plain HTTP is only allowed for loopback",
                ));
            }
        }
        _ => {
            return Err(TransportError::InvalidConfig(
                "only https (or loopback http) is allowed",
            ));
        }
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

fn classify_failure(status: u16, body_lower: &str) -> TransportError {
    if status == 401 || status == 403 || body_lower.contains("unauthorized") {
        TransportError::Unauthorized
    } else if body_lower.contains("quota") {
        TransportError::Quota
    } else if body_lower.contains("schema_too_old") {
        TransportError::SchemaTooOld
    } else if body_lower.contains("schema_too_new") {
        TransportError::SchemaTooNew
    } else if status == 409 || body_lower.contains("conflict") {
        TransportError::Conflict
    } else {
        TransportError::Server
    }
}

#[derive(Deserialize)]
struct AccountWire {
    kdf_salt: String,
    key_check: String,
    last_seq: i64,
}

impl CloudTransport for SupabaseTransport {
    fn get_account(
        &self,
        access_token: &str,
    ) -> impl Future<Output = Result<Option<AccountInfo>, TransportError>> {
        let token = access_token.to_string();
        async move {
            let value = self.rpc(&token, "get_account", &json!({})).await?;
            if value.is_null() {
                return Ok(None);
            }
            let wire: AccountWire =
                serde_json::from_value(value).map_err(|_| TransportError::Server)?;
            let salt_vec = decode_hex_16(&wire.kdf_salt)
                .ok_or(TransportError::Server)?;
            let mut salt = [0u8; 16];
            salt.copy_from_slice(&salt_vec);
            Ok(Some(AccountInfo {
                salt,
                key_check: wire.key_check,
                last_seq: wire.last_seq,
            }))
        }
    }

    fn create_account(
        &self,
        access_token: &str,
        salt: &[u8; 16],
        key_check: &str,
        consent: &ConsentInfo,
    ) -> impl Future<Output = Result<bool, TransportError>> {
        let token = access_token.to_string();
        let salt_hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
        let key_check = key_check.to_string();
        let consent = consent.clone();
        async move {
            let value = self
                .rpc(
                    &token,
                    "create_account",
                    &json!({
                        "p_kdf_salt": salt_hex,
                        "p_key_check": key_check,
                        "p_consent_version": consent.consent_version,
                        "p_consent_at": consent.consent_at_unix_ms,
                        "p_adult_confirmed": consent.adult_confirmed,
                    }),
                )
                .await?;
            if value.get("reason").and_then(Value::as_str) == Some("region") {
                return Err(TransportError::Region);
            }
            value
                .get("created")
                .and_then(Value::as_bool)
                .ok_or(TransportError::Server)
        }
    }

    fn push_records(
        &self,
        access_token: &str,
        records: &[PushRecord],
    ) -> impl Future<Output = Result<PushResult, TransportError>> {
        let token = access_token.to_string();
        let records = records.to_vec();
        async move {
            let value = self
                .rpc(&token, "push_records", &json!({ "p_records": records }))
                .await?;
            serde_json::from_value(value).map_err(|_| TransportError::Server)
        }
    }

    fn pull_records(
        &self,
        access_token: &str,
        after_seq: i64,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<RemoteRecord>, TransportError>> {
        let token = access_token.to_string();
        let limit = limit.clamp(1, MAX_PULL_LIMIT);
        async move {
            let value = self
                .rpc(
                    &token,
                    "pull_records",
                    &json!({ "p_after_seq": after_seq, "p_limit": limit }),
                )
                .await?;
            if value.is_null() {
                return Ok(Vec::new());
            }
            serde_json::from_value(value).map_err(|_| TransportError::Server)
        }
    }

    fn delete_account(
        &self,
        access_token: &str,
    ) -> impl Future<Output = Result<(), TransportError>> {
        let token = access_token.to_string();
        async move {
            self.rpc(&token, "delete_account", &json!({})).await?;
            Ok(())
        }
    }
}

fn decode_hex_16(hex: &str) -> Option<Vec<u8>> {
    let bytes = hex.as_bytes();
    if bytes.len() != 32 {
        return None;
    }
    let mut out = Vec::with_capacity(16);
    for pair in bytes.chunks(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

