//! Google Sign-In via Android Credential Manager (S43(c)).
//!
//! The native plugin is registered from Rust with no ACL grant, so the WebView
//! cannot call it directly. Only the ID token crosses to Rust; the token is
//! never logged. The nonce is generated in Rust: Google receives the SHA-256
//! hex, Supabase receives the original.

use std::fmt;

#[cfg(target_os = "android")]
use serde_json::Value;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::Wry;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoogleSignInError {
    Cancelled,
    NoAccount,
    NoNetwork,
    /// Google does not accept this app: the OAuth client does not match it.
    NotRecognized,
    Other,
}

impl GoogleSignInError {
    pub fn message_es(self) -> &'static str {
        match self {
            GoogleSignInError::Cancelled => "Cancelaste el acceso con Google.",
            GoogleSignInError::NoAccount => {
                "No hay una cuenta de Google disponible o Play Services no responde en este teléfono."
            }
            GoogleSignInError::NoNetwork => "No hay conexión para entrar con Google.",
            GoogleSignInError::NotRecognized => {
                "Google no reconoció esta app, así que no se pudo entrar. No es un problema de tu cuenta: falta ajustar la configuración de sôma en Google. Si no tienes internet, conéctate e inténtalo de nuevo."
            }
            GoogleSignInError::Other => "No pude entrar con Google. Inténtalo de nuevo.",
        }
    }
}

impl fmt::Display for GoogleSignInError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message_es())
    }
}

pub trait GoogleSignIn: Send + Sync {
    fn id_token(&self, client_id: &str, hashed_nonce_hex: &str)
    -> Result<String, GoogleSignInError>;
}

/// Host builds and tests without Android have no Credential Manager.
pub struct UnavailableGoogleSignIn;

impl GoogleSignIn for UnavailableGoogleSignIn {
    fn id_token(
        &self,
        _client_id: &str,
        _hashed_nonce_hex: &str,
    ) -> Result<String, GoogleSignInError> {
        Err(GoogleSignInError::Other)
    }
}

pub fn init() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("soma-google-signin")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api
                    .register_android_plugin("com.soma.calorias", "GoogleSignInPlugin")
                    .map_err(|err| {
                        Box::new(std::io::Error::other(err.to_string()))
                            as Box<dyn std::error::Error>
                    })?;
                use tauri::Manager;
                app.manage(GoogleSignInHandle(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
#[derive(Clone)]
pub struct GoogleSignInHandle(pub tauri::plugin::PluginHandle<Wry>);

#[cfg(target_os = "android")]
pub struct AndroidGoogleSignIn {
    handle: tauri::plugin::PluginHandle<Wry>,
}

#[cfg(target_os = "android")]
impl AndroidGoogleSignIn {
    pub fn new(handle: tauri::plugin::PluginHandle<Wry>) -> Self {
        Self { handle }
    }
}

#[cfg(target_os = "android")]
impl GoogleSignIn for AndroidGoogleSignIn {
    fn id_token(
        &self,
        client_id: &str,
        hashed_nonce_hex: &str,
    ) -> Result<String, GoogleSignInError> {
        let value = self
            .handle
            .run_mobile_plugin::<Value>(
                "signIn",
                serde_json::json!({
                    "clientId": client_id,
                    "hashedNonce": hashed_nonce_hex,
                }),
            )
            .map_err(|err| match err {
                tauri::plugin::mobile::PluginInvokeError::InvokeRejected(response) => {
                    match response.code.as_deref() {
                        Some("CANCELLED") => GoogleSignInError::Cancelled,
                        Some("NO_ACCOUNT") => GoogleSignInError::NoAccount,
                        Some("NOT_RECOGNIZED") => GoogleSignInError::NotRecognized,
                        Some("NO_NETWORK") => GoogleSignInError::NoNetwork,
                        _ => GoogleSignInError::Other,
                    }
                }
                _ => GoogleSignInError::Other,
            })?;
        value
            .get("idToken")
            .and_then(Value::as_str)
            .filter(|token| !token.trim().is_empty())
            .map(str::to_string)
            .ok_or(GoogleSignInError::Other)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn google_plugin_has_no_webview_acl_and_is_registered_from_rust() {
        let capabilities = include_str!("../../capabilities/default.json");
        assert!(!capabilities.contains("soma-google"));
        assert!(!capabilities.contains("google"));
        let acl = include_str!("../../gen/schemas/acl-manifests.json");
        assert!(!acl.contains("soma-google-signin"));
        assert!(!acl.contains("GoogleSignInPlugin"));
        let src = include_str!("google_plugin.rs");
        assert!(src.contains("register_android_plugin"));
        assert!(src.contains("GoogleSignInPlugin"));
    }
}
