//! Downloads exercise reference images from the free-exercise-db dataset on GitHub.
//!
//! Only `raw.githubusercontent.com` with a fixed path built from a known index id is
//! accepted. Responses must be JPEG (`image/jpeg` header and JPEG magic bytes) and fit
//! within the size cap. The caller caches bytes on disk and hands a data URL to the UI.

use std::time::Duration;

use crate::adapters::openfoodfacts::USER_AGENT;
use crate::exercise_index::{EXERCISE_REFERENCE_FRAMES, is_known_exercise_id};

pub const EXERCISE_IMAGE_MAX_BYTES: usize = 1024 * 1024;
pub const EXERCISE_IMAGE_URL_MAX_CHARS: usize = 300;
pub const EXERCISE_IMAGE_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const EXERCISE_IMAGE_TOTAL_TIMEOUT: Duration = Duration::from_secs(10);

const EXERCISE_IMAGE_PREFIX: &str =
    "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/";

fn is_valid_frame(frame: u8) -> bool {
    EXERCISE_REFERENCE_FRAMES.contains(&frame)
}

/// Builds the fixed HTTPS URL for a known index id and frame (0 or 1).
pub fn exercise_image_url(reference_id: &str, frame: u8) -> Option<String> {
    if !is_valid_frame(frame) {
        return None;
    }
    if !is_known_exercise_id(reference_id) {
        return None;
    }
    if reference_id
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
    {
        return None;
    }
    Some(format!("{EXERCISE_IMAGE_PREFIX}{reference_id}/{frame}.jpg"))
}

/// Accepts only exact exercise reference URLs for ids in the bundled index.
pub fn is_valid_exercise_image_url(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > EXERCISE_IMAGE_URL_MAX_CHARS {
        return false;
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    if raw.contains("..") || raw.contains('\\') || raw.contains('%') {
        return false;
    }
    let Some(rest) = raw.strip_prefix(EXERCISE_IMAGE_PREFIX) else {
        return false;
    };
    let Some((reference_id, file)) = rest.split_once('/') else {
        return false;
    };
    let frame = match file {
        "0.jpg" => 0u8,
        "1.jpg" => 1u8,
        _ => return false,
    };
    is_valid_frame(frame) && is_known_exercise_id(reference_id)
}

fn is_jpeg_content_type(value: &str) -> bool {
    value
        .split(';')
        .next()
        .map(str::trim)
        .is_some_and(|mime| mime.eq_ignore_ascii_case("image/jpeg"))
}

/// True when the bytes are a non-empty JPEG within the size cap.
pub fn is_valid_exercise_image_bytes(bytes: &[u8]) -> bool {
    !bytes.is_empty()
        && bytes.len() <= EXERCISE_IMAGE_MAX_BYTES
        && bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Validates the declared content type and the JPEG magic bytes together.
pub fn valid_exercise_image(content_type: &str, bytes: &[u8]) -> bool {
    is_jpeg_content_type(content_type) && is_valid_exercise_image_bytes(bytes)
}

fn build_image_client_with<F>(is_allowed: F) -> Option<reqwest::Client>
where
    F: Fn(&str) -> bool + Send + Sync + 'static,
{
    crate::http::client_builder()
        .connect_timeout(EXERCISE_IMAGE_CONNECT_TIMEOUT)
        .timeout(EXERCISE_IMAGE_TOTAL_TIMEOUT)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if is_allowed(attempt.url().as_str()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .ok()
}

/// Downloads a validated exercise reference image; any failure is `None`.
pub async fn fetch_exercise_image(url: &str) -> Option<Vec<u8>> {
    if !is_valid_exercise_image_url(url) {
        return None;
    }
    let client = build_image_client_with(is_valid_exercise_image_url)?;
    fetch_exercise_image_with(&client, url, is_valid_exercise_image_url).await
}

async fn fetch_exercise_image_with<F>(
    client: &reqwest::Client,
    url: &str,
    is_allowed: F,
) -> Option<Vec<u8>>
where
    F: Fn(&str) -> bool,
{
    if !is_allowed(url) {
        return None;
    }
    let mut response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)?
        .to_str()
        .ok()?
        .to_owned();
    if !is_jpeg_content_type(&content_type) {
        return None;
    }
    if let Some(length) = response.content_length()
        && length > EXERCISE_IMAGE_MAX_BYTES as u64
    {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len().saturating_add(chunk.len()) > EXERCISE_IMAGE_MAX_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    if !is_valid_exercise_image_bytes(&bytes) {
        return None;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F'];
    const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];

    #[test]
    fn builds_only_fixed_paths_for_known_ids_and_frames() {
        assert_eq!(
            exercise_image_url("Barbell_Squat", 0).as_deref(),
            Some("https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg")
        );
        assert_eq!(
            exercise_image_url("3_4_Sit-Up", 1).as_deref(),
            Some("https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/3_4_Sit-Up/1.jpg")
        );
        for (id, frame) in [
            ("", 0),
            ("../Barbell_Squat", 0),
            ("Barbell_Squat/../x", 0),
            ("Barbell_Squat%2F0", 0),
            ("Barbell_Squat/0", 0),
            ("Unknown_Exercise", 0),
            ("barbell_squat", 0),
            ("Barbell_Squat", 2),
            ("Barbell_Squat", 255),
        ] {
            assert!(exercise_image_url(id, frame).is_none(), "id={id:?} frame={frame}");
        }
    }

    #[test]
    fn rejects_hostile_urls_uppercase_host_userinfo_port_and_encoded_slashes() {
        assert!(is_valid_exercise_image_url(
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg"
        ));
        for bad in [
            "",
            "http://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "https://RAW.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "https://raw.githubusercontent.com.evil.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "https://evil.com/raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "https://raw.githubusercontent.com@evil.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "https://user:pass@raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "https://raw.githubusercontent.com:443/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/../Barbell_Squat/0.jpg",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell%5FSquat/0.jpg",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat%2F0/0.jpg",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Unknown_Exercise/0.jpg",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/2.jpg",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg?x=1",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg#x",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg\n",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg ",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/",
            &format!(
                "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/{}",
                "a".repeat(300)
            ),
        ] {
            assert!(!is_valid_exercise_image_url(bad), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn validates_jpeg_content_type_and_magic_bytes() {
        assert!(valid_exercise_image("image/jpeg", JPEG));
        assert!(valid_exercise_image("IMAGE/JPEG; charset=binary", JPEG));
        assert!(!valid_exercise_image("image/png", JPEG));
        assert!(!valid_exercise_image("text/html", JPEG));
        assert!(!valid_exercise_image("image/jpeg", PNG));
        assert!(!valid_exercise_image("image/jpeg", b"<html></html>"));
        assert!(!valid_exercise_image("image/jpeg", b""));
        assert!(!valid_exercise_image("image/jpeg", &[0xFF, 0xD8]));
        assert!(!valid_exercise_image(
            "image/jpeg",
            &vec![0xFF; EXERCISE_IMAGE_MAX_BYTES + 1]
        ));
        assert!(is_valid_exercise_image_bytes(JPEG));
        assert!(valid_exercise_image(
            "image/jpeg",
            &{
                let mut body = vec![b'a'; EXERCISE_IMAGE_MAX_BYTES];
                body[..JPEG.len()].copy_from_slice(JPEG);
                body
            }
        ));
    }

    enum Reply {
        Bytes {
            content_type: &'static str,
            body: Vec<u8>,
            declared_length: Option<usize>,
        },
        Redirect(String),
        Slow(Duration),
        HalfClose,
    }

    struct TestServer {
        base: String,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl TestServer {
        fn start<F>(route: F) -> Self
        where
            F: Fn(&str) -> Reply + Send + Sync + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let base = format!("http://{addr}");
            listener.set_nonblocking(true).unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = stop.clone();
            let route = Arc::new(route);
            let handle = std::thread::spawn(move || {
                while !stop_flag.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let route = route.clone();
                            handle_connection(&mut stream, route.as_ref());
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                base,
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn handle_connection(stream: &mut TcpStream, route: &dyn Fn(&str) -> Reply) {
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = Vec::new();
        let mut buf = [0u8; 512];
        loop {
            match stream.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => {
                    request.extend_from_slice(&buf[..n]);
                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                Err(_) => return,
            }
        }
        let text = String::from_utf8_lossy(&request);
        let path = text
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("/");
        match route(path) {
            Reply::Bytes {
                content_type,
                body,
                declared_length,
            } => {
                let length = declared_length.unwrap_or(body.len());
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
            Reply::Redirect(location) => {
                let header = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
            Reply::Slow(delay) => {
                std::thread::sleep(delay);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            }
            Reply::HalfClose => {
                let header = "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&JPEG[..4]);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
        }
    }

    fn test_client(base: &str, timeout: Duration) -> reqwest::Client {
        let base = base.to_string();
        crate::http::client_builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                if attempt.url().as_str().starts_with(&base) {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .build()
            .unwrap()
    }

    fn allows_base(base: &str) -> impl Fn(&str) -> bool {
        let base = base.to_string();
        move |url| url.starts_with(&base)
    }

    #[tokio::test]
    async fn downloads_valid_jpeg_and_rejects_bad_headers_bodies_and_oversize() {
        let server = TestServer::start(|path| match path {
            "/ok.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: JPEG.to_vec(),
                declared_length: None,
            },
            "/wrong-header.jpg" => Reply::Bytes {
                content_type: "text/html",
                body: JPEG.to_vec(),
                declared_length: None,
            },
            "/wrong-body.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: b"<html>not really</html>".to_vec(),
                declared_length: None,
            },
            "/empty.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: Vec::new(),
                declared_length: None,
            },
            "/big.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: vec![0xFF; EXERCISE_IMAGE_MAX_BYTES + 1],
                declared_length: None,
            },
            "/declared-big.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: JPEG.to_vec(),
                declared_length: Some(EXERCISE_IMAGE_MAX_BYTES + 1),
            },
            "/cut.jpg" => Reply::HalfClose,
            _ => Reply::Bytes {
                content_type: "text/plain",
                body: b"nope".to_vec(),
                declared_length: None,
            },
        });
        let client = test_client(&server.base, Duration::from_secs(5));
        let ok = format!("{}/ok.jpg", server.base);
        let bytes =
            fetch_exercise_image_with(&client, &ok, allows_base(&server.base)).await.unwrap();
        assert_eq!(bytes, JPEG);

        for path in [
            "/wrong-header.jpg",
            "/wrong-body.jpg",
            "/empty.jpg",
            "/big.jpg",
            "/declared-big.jpg",
            "/cut.jpg",
            "/missing.jpg",
        ] {
            let url = format!("{}{path}", server.base);
            assert!(
                fetch_exercise_image_with(&client, &url, allows_base(&server.base))
                    .await
                    .is_none(),
                "{path} should fail"
            );
        }
    }

    #[tokio::test]
    async fn follows_same_host_redirect_and_refuses_foreign_host() {
        let foreign = TestServer::start(|_| Reply::Bytes {
            content_type: "image/jpeg",
            body: JPEG.to_vec(),
            declared_length: None,
        });
        let foreign_base = foreign.base.clone();
        let server = TestServer::start(move |path| match path {
            "/same" => Reply::Redirect("/final.jpg".into()),
            "/other" => Reply::Redirect(format!("{foreign_base}/final.jpg")),
            "/final.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: JPEG.to_vec(),
                declared_length: None,
            },
            _ => Reply::Bytes {
                content_type: "text/plain",
                body: b"nope".to_vec(),
                declared_length: None,
            },
        });
        let client = test_client(&server.base, Duration::from_secs(5));
        let same = format!("{}/same", server.base);
        assert!(fetch_exercise_image_with(&client, &same, allows_base(&server.base)).await.is_some());

        let other = format!("{}/other", server.base);
        assert!(fetch_exercise_image_with(&client, &other, allows_base(&server.base)).await.is_none());
    }

    #[tokio::test]
    async fn times_out_when_image_exceeds_total_limit() {
        let server = TestServer::start(|_| Reply::Slow(Duration::from_millis(400)));
        let client = test_client(&server.base, Duration::from_millis(120));
        let url = format!("{}/slow.jpg", server.base);
        assert!(fetch_exercise_image_with(&client, &url, allows_base(&server.base)).await.is_none());
    }

    #[tokio::test]
    async fn production_fetch_rejects_non_allowlisted_urls_without_network() {
        for bad in [
            "https://raw.githubusercontent.com.evil.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "http://127.0.0.1/0.jpg",
            "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Unknown/0.jpg",
            "https://RAW.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
            "https://raw.githubusercontent.com:443/yuhonas/free-exercise-db/main/exercises/Barbell_Squat/0.jpg",
        ] {
            assert!(fetch_exercise_image(bad).await.is_none(), "{bad:?}");
        }
    }
}
