//! Supabase Auth HTTP client for Google ID token exchange, rotation and revoke (S43).
//!
//! Never includes tokens, ID tokens, nonces or response bodies in errors or
//! Debug output. Endpoints come from build-time configuration or tests.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

const AUTH_TIMEOUT_SECS: u64 = 15;
const AUTH_CONNECT_TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    Network,
    Rejected,
    Server,
    InvalidResponse,
    InvalidConfig,
    Region,
    Closed,
}

impl AuthError {
    pub fn message_es(&self) -> String {
        match self {
            AuthError::Network => "No hay conexión con el servicio de cuentas.".to_string(),
            AuthError::Rejected => "El servicio de cuentas rechazó el acceso. Inténtalo de nuevo.".to_string(),
            AuthError::Server => "El servicio de cuentas no está disponible ahora. Inténtalo más tarde.".to_string(),
            AuthError::InvalidResponse => "Respuesta inesperada del servicio de cuentas.".to_string(),
            AuthError::InvalidConfig => "La configuración de la cuenta y la nube no es válida.".to_string(),
            AuthError::Region => "sôma solo está disponible en Colombia por ahora.".to_string(),
            AuthError::Closed => {
                "La IA gratis no está disponible por ahora. Usa tu propia clave en Ajustes."
                    .to_string()
            }
        }
    }
}

/// Stored cloud session. Serializes only into the encrypted device vault; never
/// into SQLite, backups, logs or errors.
#[derive(Clone, Serialize, Deserialize)]
pub struct CloudSession {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_ms: i64,
    pub user_id: String,
    pub email: String,
    #[serde(default)]
    pub signed_out: bool,
}

impl fmt::Debug for CloudSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CloudSession")
            .field("user_id", &self.user_id)
            .field("email", &self.email)
            .field("expires_at_ms", &self.expires_at_ms)
            .field("signed_out", &self.signed_out)
            .field("access_token", &"[REDACTED]")
            .field("refresh_token", &"[REDACTED]")
            .finish()
    }
}

impl Drop for CloudSession {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.refresh_token.zeroize();
    }
}

impl CloudSession {
    /// Clears live tokens while preserving the account identity so a signed-out
    /// session can resume with the same Google account without the phrase.
    pub fn mark_signed_out(&mut self) {
        self.access_token.clear();
        self.refresh_token.clear();
        self.expires_at_ms = 0;
        self.signed_out = true;
    }

}

pub fn random_nonce_hex() -> Result<String, AuthError> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|_| AuthError::InvalidResponse)?;
    Ok(hex_lower(&bytes))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex_lower(&digest)
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn validate_base_url(raw: &str) -> Result<String, AuthError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['\r', '\n']) {
        return Err(AuthError::InvalidConfig);
    }
    let Ok(url) = reqwest::Url::parse(trimmed) else {
        return Err(AuthError::InvalidConfig);
    };
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AuthError::InvalidConfig);
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AuthError::InvalidConfig);
    }
    match url.scheme() {
        "https" => {}
        "http" => {
            let host = url.host_str().unwrap_or("");
            if !matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]") {
                return Err(AuthError::InvalidConfig);
            }
        }
        _ => return Err(AuthError::InvalidConfig),
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

pub struct AuthHttp {
    base_url: String,
    publishable_key: String,
    client: reqwest::Client,
}

impl AuthHttp {
    pub fn new(base_url: &str, publishable_key: &str) -> Result<Self, AuthError> {
        let base_url = validate_base_url(base_url)?;
        if publishable_key.trim().is_empty() || publishable_key.contains(['\r', '\n']) {
            return Err(AuthError::InvalidConfig);
        }
        let client = calorias_core::http::client_builder()
            .timeout(Duration::from_secs(AUTH_TIMEOUT_SECS))
            .connect_timeout(Duration::from_secs(AUTH_CONNECT_TIMEOUT_SECS))
            .build()
            .map_err(|_| AuthError::InvalidConfig)?;
        Ok(Self {
            base_url,
            publishable_key: publishable_key.to_string(),
            client,
        })
    }

    #[allow(dead_code)]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    async fn send_json(
        &self,
        request: reqwest::RequestBuilder,
        access_token: Option<&str>,
    ) -> Result<(u16, Option<serde_json::Value>), AuthError> {
        let mut builder = request
            .header("apikey", &self.publishable_key)
            .header("Accept", "application/json");
        if let Some(token) = access_token {
            builder = builder.header("Authorization", format!("Bearer {token}"));
        }
        let response = builder.send().await.map_err(|_| AuthError::Network)?;
        let status = response.status().as_u16();
        let bytes = response.bytes().await.map_err(|_| AuthError::Network)?;
        if (200..300).contains(&status) {
            if bytes.is_empty() {
                return Ok((status, None));
            }
            let value = serde_json::from_slice::<serde_json::Value>(&bytes)
                .map_err(|_| AuthError::InvalidResponse)?;
            return Ok((status, Some(value)));
        }
        Err(classify_status(status))
    }

    pub async fn exchange_google(
        &self,
        id_token: &str,
        nonce: &str,
        now_ms: i64,
    ) -> Result<CloudSession, AuthError> {
        if id_token.trim().is_empty() || nonce.trim().is_empty() {
            return Err(AuthError::InvalidResponse);
        }
        let url = format!("{}/auth/v1/token?grant_type=id_token", self.base_url);
        let request = self
            .client
            .post(url)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({
                "provider": "google",
                "id_token": id_token,
                "nonce": nonce,
            }));
        let (_, value) = self.send_json(request, None).await?;
        let value = value.ok_or(AuthError::InvalidResponse)?;
        parse_session(&value, now_ms, None)
    }

    pub async fn refresh(
        &self,
        session: &CloudSession,
        now_ms: i64,
    ) -> Result<CloudSession, AuthError> {
        if session.refresh_token.trim().is_empty() {
            return Err(AuthError::Rejected);
        }
        let url = format!(
            "{}/auth/v1/token?grant_type=refresh_token",
            self.base_url
        );
        let request = self
            .client
            .post(url)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({ "refresh_token": session.refresh_token }));
        let (_, value) = self.send_json(request, None).await?;
        let value = value.ok_or(AuthError::InvalidResponse)?;
        parse_session(&value, now_ms, Some(session))
    }

    pub async fn logout(&self, access_token: &str) -> Result<(), AuthError> {
        if access_token.trim().is_empty() {
            return Ok(());
        }
        // Supabase defaults to a global logout, which would also sign out the
        // person's other phones.
        let url = format!("{}/auth/v1/logout?scope=local", self.base_url);
        let request = self.client.post(url);
        self.send_json(request, Some(access_token)).await?;
        Ok(())
    }

    /// Records the free-AI consent on the server (S45(f)).
    pub async fn accept_free_ai(
        &self,
        access_token: &str,
        version: &str,
        adult: bool,
    ) -> Result<(), AuthError> {
        if version.trim().is_empty() || version.len() > 64 {
            return Err(AuthError::InvalidConfig);
        }
        let url = format!("{}/rest/v1/rpc/free_ai_accept", self.base_url);
        let request = self
            .client
            .post(url)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({ "p_version": version, "p_adult": adult }));
        let (_, value) = self.send_json(request, Some(access_token)).await?;
        match value
            .as_ref()
            .and_then(|v| v.get("reason"))
            .and_then(serde_json::Value::as_str)
        {
            Some("region") => return Err(AuthError::Region),
            Some("closed") => return Err(AuthError::Closed),
            _ => {}
        }
        Ok(())
    }

    /// Revokes the free-AI consent and usage on the server (S45(f)).
    pub async fn forget_free_ai(&self, access_token: &str) -> Result<(), AuthError> {
        let url = format!("{}/rest/v1/rpc/free_ai_forget", self.base_url);
        let request = self
            .client
            .post(url)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({}));
        self.send_json(request, Some(access_token)).await?;
        Ok(())
    }
}

/// Only definite credential answers count as a rejection, because a rejected
/// refresh signs the phone out. Any other 4xx/5xx is treated as temporary.
fn classify_status(status: u16) -> AuthError {
    if matches!(status, 400 | 401 | 403 | 422) {
        AuthError::Rejected
    } else if (400..600).contains(&status) {
        AuthError::Server
    } else {
        AuthError::InvalidResponse
    }
}

fn parse_session(
    value: &serde_json::Value,
    now_ms: i64,
    previous: Option<&CloudSession>,
) -> Result<CloudSession, AuthError> {
    let access_token = value
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or(AuthError::InvalidResponse)?
        .to_string();
    let refresh_token = value
        .get("refresh_token")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| previous.map(|p| p.refresh_token.clone()))
        .filter(|s| !s.trim().is_empty())
        .ok_or(AuthError::InvalidResponse)?;
    let expires_at_ms = expiry_ms(value, now_ms)?;
    let user = value.get("user");
    let user_id = user
        .and_then(|u| u.get("id"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .or_else(|| previous.map(|p| p.user_id.clone()))
        .filter(|s| !s.trim().is_empty())
        .ok_or(AuthError::InvalidResponse)?;
    let email = user
        .and_then(|u| u.get("email"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .or_else(|| previous.map(|p| p.email.clone()))
        .unwrap_or_default();
    Ok(CloudSession {
        access_token,
        refresh_token,
        expires_at_ms,
        user_id,
        email,
        signed_out: false,
    })
}

/// Prefers the relative lifetime: expiry is later compared with this phone's
/// clock, which may be wrong, so the server's absolute time is only a fallback.
fn expiry_ms(value: &serde_json::Value, now_ms: i64) -> Result<i64, AuthError> {
    let positive = |key: &str| value.get(key).and_then(|v| v.as_i64()).filter(|v| *v > 0);
    if let Some(seconds) = positive("expires_in") {
        return Ok(now_ms.saturating_add(seconds.saturating_mul(1000)));
    }
    positive("expires_at")
        .map(|seconds| seconds.saturating_mul(1000))
        .ok_or(AuthError::InvalidResponse)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_is_32_random_bytes_and_hashes_as_hex() {
        let a = random_nonce_hex().unwrap();
        let b = random_nonce_hex().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_ne!(a, b);
        let hashed = sha256_hex(a.as_bytes());
        assert_eq!(hashed.len(), 64);
        assert_ne!(hashed, a);
    }

    #[test]
    fn session_debug_redacts_tokens() {
        let session = CloudSession {
            access_token: "access-secret".into(),
            refresh_token: "refresh-secret".into(),
            expires_at_ms: 123,
            user_id: "user-1".into(),
            email: "a@example.test".into(),
            signed_out: false,
        };
        let debug = format!("{session:?}");
        assert!(!debug.contains("access-secret"));
        assert!(!debug.contains("refresh-secret"));
        assert!(debug.contains("user-1"));
    }

    #[test]
    fn expiry_follows_the_phone_clock_and_falls_back_to_server_time() {
        let now = 5_000_000;
        let both = serde_json::json!({"expires_in": 3600, "expires_at": 10});
        assert_eq!(expiry_ms(&both, now).unwrap(), now + 3_600_000);
        let only_at = serde_json::json!({"expires_at": 9_000});
        assert_eq!(expiry_ms(&only_at, now).unwrap(), 9_000_000);
        let invalid_in = serde_json::json!({"expires_in": 0, "expires_at": 9_000});
        assert_eq!(expiry_ms(&invalid_in, now).unwrap(), 9_000_000);
        for bad in [serde_json::json!({}), serde_json::json!({"expires_in": -1, "expires_at": 0})] {
            assert_eq!(expiry_ms(&bad, now), Err(AuthError::InvalidResponse));
        }
    }

    #[test]
    fn only_credential_errors_count_as_rejected() {
        for status in [400, 401, 403, 422] {
            assert_eq!(classify_status(status), AuthError::Rejected, "{status}");
        }
        for status in [404, 408, 409, 425, 429, 500, 503, 540] {
            assert_eq!(classify_status(status), AuthError::Server, "{status}");
        }
        assert_eq!(classify_status(302), AuthError::InvalidResponse);
    }

    #[test]
    fn auth_errors_never_include_tokens() {
        let err = AuthError::Rejected;
        let message = err.message_es();
        assert!(message.contains("rechazó"));
        assert!(!message.contains("token"));
    }
}
