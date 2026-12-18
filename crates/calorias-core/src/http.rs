//! Shared HTTP client construction.
//!
//! reqwest 0.13's default TLS on Android uses `rustls-platform-verifier`, which needs
//! a JNI/Kotlin initialization step that Tauri Android apps do not perform. Without it
//! the first HTTPS request can panic or stall. On Android we hand reqwest a rustls
//! config backed by the bundled Mozilla root store instead.

use reqwest::ClientBuilder;

/// Returns a reqwest client builder with Android-safe TLS.
pub fn client_builder() -> ClientBuilder {
    let builder = reqwest::Client::builder();
    #[cfg(target_os = "android")]
    let builder = builder.use_preconfigured_tls(bundled_tls_config());
    builder
}

#[cfg(any(target_os = "android", test))]
fn bundled_tls_config() -> rustls::ClientConfig {
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("valid default TLS protocol versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_tls_config_loads_roots_and_builds_client() {
        let config = bundled_tls_config();
        assert!(!config.alpn_protocols.is_empty());
        assert!(client_builder().build().is_ok());
    }
}
