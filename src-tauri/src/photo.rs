//! S26: viewing, saving and sharing a meal photo. The UI only sends the meal
//! id; Rust resolves the photo from the app's private photos directory, checks
//! that it is a real JPEG and hands the bytes to the Android plugin.

use std::path::Path;

use base64::Engine;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::Wry;
#[cfg(target_os = "android")]
use tauri::{Manager, plugin::PluginHandle};

const MAX_PHOTO_DATA_URL_BYTES: usize = 30 * 1024 * 1024;
const MAX_PHOTO_BYTES: usize = 24 * 1024 * 1024;

#[cfg(target_os = "android")]
pub struct PhotoHandle(pub PluginHandle<Wry>);

/// Registers the Android `PhotoPlugin`. Inert on host builds.
pub fn init() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("soma-photo")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api
                    .register_android_plugin("com.soma.calorias", "PhotoPlugin")
                    .map_err(|err| {
                        Box::new(std::io::Error::other(err.to_string()))
                            as Box<dyn std::error::Error>
                    })?;
                app.manage(PhotoHandle(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

/// Decodes a stored meal photo data URL into JPEG bytes. Rejects anything that
/// is not a base64 JPEG: the plugin shares with type `image/jpeg`.
pub fn decode_jpeg_photo(data_url: &str) -> Result<Vec<u8>, String> {
    if data_url.len() > MAX_PHOTO_DATA_URL_BYTES {
        return Err("La foto es demasiado grande.".into());
    }
    let encoded = data_url
        .strip_prefix("data:image/jpeg;base64,")
        .or_else(|| data_url.strip_prefix("data:image/jpg;base64,"))
        .ok_or_else(|| "La foto guardada no es un JPEG válido.".to_string())?;
    if encoded.is_empty() {
        return Err("La foto guardada está dañada.".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| "La foto guardada está dañada.".to_string())?;
    if bytes.len() < 3 || bytes.len() > MAX_PHOTO_BYTES {
        return Err("La foto guardada no es un JPEG válido.".into());
    }
    if bytes[0] != 0xFF || bytes[1] != 0xD8 || bytes[2] != 0xFF {
        return Err("La foto guardada no es un JPEG válido.".into());
    }
    Ok(bytes)
}

/// Resolves a photo strictly by meal id inside the app's private photos folder.
pub fn read_meal_photo(photos_dir: &Path, id: i64) -> Result<Vec<u8>, String> {
    if id <= 0 {
        return Err("Comida inválida.".into());
    }
    let path = photos_dir.join(format!("{id}.dataurl"));
    let data_url = std::fs::read_to_string(&path).map_err(|_| {
        "Esta comida no tiene foto.".to_string()
    })?;
    decode_jpeg_photo(&data_url)
}

#[cfg(target_os = "android")]
fn plugin_error(err: impl std::fmt::Display, fallback: &str) -> String {
    let message = err.to_string();
    let trimmed = message.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(target_os = "android")]
pub async fn save_to_gallery(app: &tauri::AppHandle, bytes: Vec<u8>) -> Result<(), String> {
    let handle = app
        .try_state::<PhotoHandle>()
        .ok_or_else(|| "No pude preparar el guardado de la foto.".to_string())?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    let _: serde_json::Value = handle
        .0
        .run_mobile_plugin_async("savePhoto", serde_json::json!({ "dataBase64": encoded }))
        .await
        .map_err(|err| plugin_error(err, "No pude guardar la foto en la galería."))?;
    Ok(())
}

#[cfg(not(target_os = "android"))]
pub async fn save_to_gallery(_app: &tauri::AppHandle, _bytes: Vec<u8>) -> Result<(), String> {
    Err("Guardar en la galería solo está disponible en Android.".into())
}

#[cfg(target_os = "android")]
pub async fn share(app: &tauri::AppHandle, bytes: Vec<u8>) -> Result<(), String> {
    let handle = app
        .try_state::<PhotoHandle>()
        .ok_or_else(|| "No pude preparar el compartir de la foto.".to_string())?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    let _: serde_json::Value = handle
        .0
        .run_mobile_plugin_async("sharePhoto", serde_json::json!({ "dataBase64": encoded }))
        .await
        .map_err(|err| plugin_error(err, "No pude compartir la foto."))?;
    Ok(())
}

#[cfg(not(target_os = "android"))]
pub async fn share(_app: &tauri::AppHandle, _bytes: Vec<u8>) -> Result<(), String> {
    Err("Compartir fotos solo está disponible en Android.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "soma-photo-test-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const JPEG: [u8; 8] = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0xD9];

    fn jpeg_url(bytes: &[u8]) -> String {
        format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    }

    #[test]
    fn decodes_a_real_jpeg_data_url() {
        let url = jpeg_url(&JPEG);
        assert_eq!(decode_jpeg_photo(&url).unwrap(), JPEG);
        let jpg = format!(
            "data:image/jpg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(JPEG)
        );
        assert_eq!(decode_jpeg_photo(&jpg).unwrap(), JPEG);
    }

    #[test]
    fn rejects_non_jpeg_bytes_even_with_jpeg_header() {
        // PNG signature, WebP signature, plain text and empty payload.
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let webp = [b'R', b'I', b'F', b'F', 0x10, 0x00, 0x00, 0x00, b'W', b'E', b'B', b'P'];
        for bytes in [png.as_slice(), webp.as_slice(), b"hello".as_slice(), b"".as_slice()] {
            let err = decode_jpeg_photo(&jpeg_url(bytes)).unwrap_err();
            assert!(err.contains("JPEG") || err.contains("dañada"), "{err}");
        }
        let png_url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        assert!(decode_jpeg_photo(&png_url).unwrap_err().contains("JPEG"));
    }

    #[test]
    fn rejects_bad_headers_and_corrupt_base64() {
        for bad in [
            "",
            "data:image/jpeg;base64,",
            "data:image/jpeg;base64,@@@",
            "data:image/jpeg;base64,***",
            "data:image/jpeg;base64,YWJj",
            "https://example.com/foto.jpg",
            "data:text/plain;base64,2v8=",
            "data:image/jpeg,2v8=",
        ] {
            assert!(decode_jpeg_photo(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn rejects_oversized_data_url() {
        let mut huge = String::from("data:image/jpeg;base64,");
        huge.push_str(&"A".repeat(MAX_PHOTO_DATA_URL_BYTES));
        let err = decode_jpeg_photo(&huge).unwrap_err();
        assert!(err.contains("grande"), "{err}");
    }

    #[test]
    fn reads_photo_strictly_by_meal_id() {
        let dir = TempDir::new("read");
        std::fs::write(dir.0.join("7.dataurl"), jpeg_url(&JPEG)).unwrap();
        assert_eq!(read_meal_photo(&dir.0, 7).unwrap(), JPEG);

        // Meal without photo and unknown meal id.
        assert!(read_meal_photo(&dir.0, 8).unwrap_err().contains("no tiene foto"));
        assert!(read_meal_photo(&dir.0, 999).unwrap_err().contains("no tiene foto"));

        // Empty, negative, min and max ids never touch the filesystem outside.
        for id in [0, -1, i64::MIN, i64::MAX] {
            assert!(read_meal_photo(&dir.0, id).is_err(), "id {id} must fail");
        }

        // A stray non-photo file in the folder is ignored.
        std::fs::write(dir.0.join("9.dataurl"), "not an image").unwrap();
        assert!(read_meal_photo(&dir.0, 9).is_err());
        assert!(read_meal_photo(&dir.0, 10).is_err());
    }

    #[test]
    fn payload_only_accepts_numeric_ids() {
        #[derive(serde::Deserialize)]
        struct PhotoPayload {
            id: i64,
        }
        let ok: PhotoPayload = serde_json::from_str(r#"{"id": 7}"#).unwrap();
        assert_eq!(ok.id, 7);
        for bad in [
            r#"{"id": "7"}"#,
            r#"{"id": "1/../../etc/passwd"}"#,
            r#"{"id": "7.dataurl"}"#,
            r#"{"id": 1.5}"#,
            r#"{"id": null}"#,
            r#"{"id": 999999999999999999999999999999999999999999}"#,
            r#"{"path": "/etc/passwd"}"#,
            r#"{"uri": "content://media/external/images/media/1"}"#,
        ] {
            assert!(
                serde_json::from_str::<PhotoPayload>(bad).is_err(),
                "must reject {bad}"
            );
        }
    }
}
