use tauri::plugin::{Builder, TauriPlugin};
use tauri::Wry;

/// Registers the Android secret vault plugin. The plugin has no ACL grant in
/// `capabilities/default.json`, so the WebView cannot call its commands; only
/// Rust reaches it through the managed `PluginHandle`.
pub fn init() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("soma-vault")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api
                    .register_android_plugin("com.soma.calorias", "VaultPlugin")
                    .map_err(|err| {
                        Box::new(std::io::Error::other(err.to_string()))
                            as Box<dyn std::error::Error>
                    })?;
                use tauri::Manager;
                app.manage(VaultHandle(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
#[derive(Clone)]
pub struct VaultHandle(pub tauri::plugin::PluginHandle<Wry>);


#[cfg(test)]
mod tests {
    /// S42: the vault plugin exposes no ACL grant to the WebView and the
    /// published configuration disables WebView inspection and cleartext.
    #[test]
    fn vault_is_not_callable_from_the_webview_and_inspection_is_off() {
        let capabilities = include_str!("../capabilities/default.json");
        assert!(!capabilities.contains("soma-vault"));
        assert!(!capabilities.contains("vault"));
        let acl = include_str!("../gen/schemas/acl-manifests.json");
        assert!(!acl.contains("soma-vault"));
        assert!(!acl.contains("VaultPlugin"));
        let config = include_str!("../tauri.conf.json");
        assert!(config.contains("\"devtools\": false"));
        assert!(config.contains("\"useHttpsScheme\": true"));
    }
}
