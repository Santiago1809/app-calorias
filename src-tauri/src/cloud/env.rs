// Build-time cloud configuration (S43(a)).
//
// This file has no crate dependencies: `src-tauri/build.rs` includes it to
// parse `src-tauri/cloud.env` and the runtime includes it as a normal module.
// Values are never logged, quoted in errors or persisted. A missing or
// incomplete file makes the cloud feature unavailable without breaking builds.

use std::path::Path;

pub const URL_KEY: &str = "SOMA_CLOUD_URL";
pub const PUBLISHABLE_KEY_KEY: &str = "SOMA_CLOUD_PUBLISHABLE_KEY";
pub const GOOGLE_CLIENT_ID_KEY: &str = "SOMA_GOOGLE_WEB_CLIENT_ID";

#[derive(Clone, PartialEq, Eq)]
pub struct CloudEnv {
    pub url: String,
    pub publishable_key: String,
    pub google_client_id: String,
}

impl std::fmt::Debug for CloudEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CloudEnv([REDACTED])")
    }
}

#[allow(dead_code)]
impl CloudEnv {
    /// Parses `KEY=VALUE` lines. Returns `None` unless all three required keys
    /// are present with non-empty single-line values.
    pub fn parse(content: &str) -> Option<Self> {
        let mut url: Option<String> = None;
        let mut publishable_key: Option<String> = None;
        let mut google_client_id: Option<String> = None;
        let _ = (URL_KEY, PUBLISHABLE_KEY_KEY, GOOGLE_CLIENT_ID_KEY);
        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, raw_value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let mut value = raw_value.trim();
            if value.len() >= 2
                && ((value.starts_with('"') && value.ends_with('"'))
                    || (value.starts_with('\'') && value.ends_with('\'')))
            {
                value = &value[1..value.len() - 1];
            }
            let value = value.trim();
            if value.is_empty() || value.contains('\r') || value.contains('\n') {
                continue;
            }
            match key {
                URL_KEY => url = Some(value.to_string()),
                PUBLISHABLE_KEY_KEY => publishable_key = Some(value.to_string()),
                GOOGLE_CLIENT_ID_KEY => google_client_id = Some(value.to_string()),
                _ => {}
            }
        }
        Some(Self {
            url: url?,
            publishable_key: publishable_key?,
            google_client_id: google_client_id?,
        })
    }

    pub fn load_file(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        Self::parse(&text)
    }

    /// Configuration emitted by `build.rs` via `cargo:rustc-env`. Empty or
    /// missing variables mean the feature is not configured in this build.
    pub fn from_compile_time() -> Option<Self> {
        let url = option_env!("SOMA_CLOUD_URL")?.trim().to_string();
        let publishable_key = option_env!("SOMA_CLOUD_PUBLISHABLE_KEY")?
            .trim()
            .to_string();
        let google_client_id = option_env!("SOMA_GOOGLE_WEB_CLIENT_ID")?
            .trim()
            .to_string();
        if url.is_empty() || publishable_key.is_empty() || google_client_id.is_empty() {
            return None;
        }
        Some(Self {
            url,
            publishable_key,
            google_client_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_complete_file_and_ignores_comments_and_other_keys() {
        let parsed = CloudEnv::parse(
            "# comment\nSOMA_CLOUD_URL = https://example.test\n\
             OTHER=x\nSOMA_CLOUD_PUBLISHABLE_KEY=\"publishable\"\n\
             SOMA_GOOGLE_WEB_CLIENT_ID=client.apps.googleusercontent.com\n",
        )
        .unwrap();
        assert_eq!(parsed.url, "https://example.test");
        assert_eq!(parsed.publishable_key, "publishable");
        assert_eq!(parsed.google_client_id, "client.apps.googleusercontent.com");
        assert!(!format!("{parsed:?}").contains("publishable"));
        assert!(!format!("{parsed:?}").contains("example.test"));
    }

    #[test]
    fn incomplete_or_missing_file_is_unavailable() {
        assert!(CloudEnv::parse("SOMA_CLOUD_URL=https://example.test\n").is_none());
        assert!(
            CloudEnv::parse(
                "SOMA_CLOUD_URL=\nSOMA_CLOUD_PUBLISHABLE_KEY=k\nSOMA_GOOGLE_WEB_CLIENT_ID=c"
            )
            .is_none()
        );
        assert!(
            CloudEnv::parse(
                "SOMA_CLOUD_URL=https://example.test\nSOMA_CLOUD_PUBLISHABLE_KEY=k\nSOMA_GOOGLE_WEB_CLIENT_ID="
            )
            .is_none()
        );
        assert!(CloudEnv::load_file(Path::new("/nonexistent/soma-cloud.env")).is_none());
    }
}
