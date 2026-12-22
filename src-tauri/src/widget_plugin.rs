use tauri::plugin::{Builder, TauriPlugin};
use tauri::Wry;

/// Registers the Android widget refresh plugin. Data refreshes happen through
/// the summary file's `FileObserver`; the plugin only needs to be loaded on
/// Android and is inert on host builds.
pub fn init() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("soma-widget")
        .setup(|_app, api| {
            #[cfg(target_os = "android")]
            {
                let _handle = api
                    .register_android_plugin("com.soma.calorias", "WidgetPlugin")
                    .map_err(|err| {
                        Box::new(std::io::Error::other(err.to_string()))
                            as Box<dyn std::error::Error>
                    })?;
            }
            #[cfg(not(target_os = "android"))]
            let _ = (_app, api);
            Ok(())
        })
        .build()
}
