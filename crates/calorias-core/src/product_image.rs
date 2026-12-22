//! Downloads a product image from Open Food Facts with strict URL and size rules.
//!
//! The image is cached locally and handed to the UI as a data URL, so the WebView
//! never talks to third-party servers.

use std::time::Duration;

use crate::adapters::openfoodfacts::USER_AGENT;

pub const IMAGE_MAX_BYTES: usize = 400 * 1024;
pub const IMAGE_URL_MAX_CHARS: usize = 300;
pub const IMAGE_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const IMAGE_TOTAL_TIMEOUT: Duration = Duration::from_secs(10);

const ALLOWED_IMAGE_HOSTS: [&str; 2] = ["images.openfoodfacts.org", "static.openfoodfacts.org"];

/// Accepts only HTTPS URLs on the two exact Open Food Facts image hosts.
pub fn is_valid_product_image_url(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > IMAGE_URL_MAX_CHARS {
        return false;
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    if raw.contains("..") || raw.contains('\\') {
        return false;
    }
    let lower = raw.to_ascii_lowercase();
    if lower.contains("%2e%2e") || lower.contains("%2e.") || lower.contains(".%2e") {
        return false;
    }
    let Some(rest) = raw.strip_prefix("https://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    ALLOWED_IMAGE_HOSTS.contains(&host) && !path.is_empty()
}

/// Detects the image type from its magic bytes, never from the HTTP header.
pub fn image_mime_from_magic(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.len() >= 12
        && bytes.starts_with(b"RIFF")
        && &bytes[8..12] == b"WEBP"
    {
        return Some("image/webp");
    }
    None
}

/// Checks that a mime label matches the bytes and that the payload fits the limit.
pub fn valid_product_image(mime: &str, bytes: &[u8]) -> bool {
    matches!(mime, "image/jpeg" | "image/png" | "image/webp")
        && !bytes.is_empty()
        && bytes.len() <= IMAGE_MAX_BYTES
        && image_mime_from_magic(bytes) == Some(mime)
}

fn build_image_client_with<F>(is_allowed: F) -> Option<reqwest::Client>
where
    F: Fn(&str) -> bool + Send + Sync + 'static,
{
    crate::http::client_builder()
        .connect_timeout(IMAGE_CONNECT_TIMEOUT)
        .timeout(IMAGE_TOTAL_TIMEOUT)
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

/// Downloads a product image; any failure is `None` and never breaks a lookup.
pub async fn fetch_product_image(url: &str) -> Option<(String, Vec<u8>)> {
    if !is_valid_product_image_url(url) {
        return None;
    }
    let client = build_image_client_with(is_valid_product_image_url)?;
    fetch_product_image_with(&client, url, is_valid_product_image_url).await
}

async fn fetch_product_image_with<F>(
    client: &reqwest::Client,
    url: &str,
    is_allowed: F,
) -> Option<(String, Vec<u8>)>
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
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len().saturating_add(chunk.len()) > IMAGE_MAX_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return None;
    }
    let mime = image_mime_from_magic(&bytes)?;
    Some((mime.to_string(), bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F'];
    const WEBP: &[u8] = b"RIFF\x24\x00\x00\x00WEBPVP8 ";

    #[test]
    fn accepts_only_exact_openfoodfacts_https_image_hosts() {
        assert!(is_valid_product_image_url(
            "https://images.openfoodfacts.org/images/products/301/762/042/2003/front_es.1.400.jpg"
        ));
        assert!(is_valid_product_image_url(
            "https://static.openfoodfacts.org/images/products/a/b/c.png"
        ));
        for bad in [
            "http://images.openfoodfacts.org/a.jpg",
            "https://images.openfoodfacts.org.evil.com/a.jpg",
            "https://evil.com/images.openfoodfacts.org/a.jpg",
            "https://images.openfoodfacts.org@evil.com/a.jpg",
            "https://user@images.openfoodfacts.org/a.jpg",
            "https://images.openfoodfacts.org:8443/a.jpg",
            "https://images.openfoodfacts.org/a/../b.jpg",
            "https://images.openfoodfacts.org/a/%2e%2e/b.jpg",
            "https://images.openfoodfacts.org/a.jpg\n",
            "https://images.openfoodfacts.org/a.jpg ",
            "https://images.openfoodfacts.org/",
            "https://images.openfoodfacts.org",
            &format!("https://images.openfoodfacts.org/{}", "a".repeat(300)),
            "",
        ] {
            assert!(!is_valid_product_image_url(bad), "{bad:?} should be rejected");
        }
        let exactly_300 = format!(
            "https://images.openfoodfacts.org/{}",
            "a".repeat(IMAGE_URL_MAX_CHARS - "https://images.openfoodfacts.org/".len())
        );
        assert_eq!(exactly_300.len(), 300);
        assert!(is_valid_product_image_url(&exactly_300));
    }

    #[test]
    fn detects_type_by_magic_bytes_and_rejects_truncated_or_fake() {
        assert_eq!(image_mime_from_magic(JPEG), Some("image/jpeg"));
        assert_eq!(image_mime_from_magic(PNG), Some("image/png"));
        assert_eq!(image_mime_from_magic(WEBP), Some("image/webp"));
        assert_eq!(image_mime_from_magic(b"<html>not an image</html>"), None);
        assert_eq!(image_mime_from_magic(&[0xFF, 0xD8]), None);
        assert_eq!(image_mime_from_magic(&[0x89, 0x50, 0x4E]), None);
        assert_eq!(image_mime_from_magic(b"RIFF\x24\x00\x00\x00WAVE"), None);
        assert!(!valid_product_image("image/jpeg", PNG));
        assert!(!valid_product_image("image/png", JPEG));
        assert!(!valid_product_image("image/png", &PNG[..4]));
        assert!(!valid_product_image("image/png", &vec![0u8; IMAGE_MAX_BYTES + 1]));
        assert!(valid_product_image("image/png", PNG));
        assert!(valid_product_image("image/jpeg", JPEG));
        assert!(valid_product_image("image/webp", WEBP));
    }

    enum Reply {
        Bytes { content_type: &'static str, body: Vec<u8> },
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
            Reply::Bytes { content_type, body } => {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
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
    async fn downloads_valid_image_and_ignores_content_type_header() {
        let server = TestServer::start(|path| match path {
            "/ok.jpg" => Reply::Bytes {
                content_type: "text/html",
                body: JPEG.to_vec(),
            },
            "/fake.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: b"<html>not really</html>".to_vec(),
            },
            "/img.png" => Reply::Bytes {
                content_type: "application/octet-stream",
                body: PNG.to_vec(),
            },
            _ => Reply::Bytes {
                content_type: "text/plain",
                body: b"nope".to_vec(),
            },
        });
        let client = test_client(&server.base, Duration::from_secs(5));
        let url = format!("{}/ok.jpg", server.base);
        let (mime, bytes) =
            fetch_product_image_with(&client, &url, allows_base(&server.base)).await.unwrap();
        assert_eq!(mime, "image/jpeg");
        assert_eq!(bytes, JPEG);

        let png_url = format!("{}/img.png", server.base);
        let (mime, _) = fetch_product_image_with(&client, &png_url, allows_base(&server.base))
            .await
            .unwrap();
        assert_eq!(mime, "image/png");

        let fake_url = format!("{}/fake.jpg", server.base);
        assert!(fetch_product_image_with(&client, &fake_url, allows_base(&server.base)).await.is_none());
    }

    #[tokio::test]
    async fn rejects_oversized_truncated_and_over_limit_responses() {
        let server = TestServer::start(|path| match path {
            "/big.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: vec![0xFF; IMAGE_MAX_BYTES + 1],
            },
            "/exact.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: {
                    let mut body = vec![b'a'; IMAGE_MAX_BYTES];
                    body[..JPEG.len()].copy_from_slice(JPEG);
                    body
                },
            },
            "/cut.jpg" => Reply::HalfClose,
            _ => Reply::Bytes {
                content_type: "image/jpeg",
                body: Vec::new(),
            },
        });
        let client = test_client(&server.base, Duration::from_secs(5));
        for path in ["/big.jpg", "/cut.jpg", "/empty"] {
            let url = format!("{}{path}", server.base);
            assert!(
                fetch_product_image_with(&client, &url, allows_base(&server.base)).await.is_none(),
                "{path} should fail"
            );
        }
        let exact = format!("{}/exact.jpg", server.base);
        let (_, bytes) = fetch_product_image_with(&client, &exact, allows_base(&server.base))
            .await
            .unwrap();
        assert_eq!(bytes.len(), IMAGE_MAX_BYTES);
    }

    #[tokio::test]
    async fn follows_same_host_redirect_and_refuses_foreign_host() {
        let foreign = TestServer::start(|_| Reply::Bytes {
            content_type: "image/jpeg",
            body: JPEG.to_vec(),
        });
        let foreign_base = foreign.base.clone();
        let server = TestServer::start(move |path| match path {
            "/same" => Reply::Redirect("/final.jpg".into()),
            "/other" => Reply::Redirect(format!("{foreign_base}/final.jpg")),
            "/final.jpg" => Reply::Bytes {
                content_type: "image/jpeg",
                body: JPEG.to_vec(),
            },
            _ => Reply::Bytes {
                content_type: "text/plain",
                body: b"nope".to_vec(),
            },
        });
        let client = test_client(&server.base, Duration::from_secs(5));
        let same = format!("{}/same", server.base);
        let result = fetch_product_image_with(&client, &same, allows_base(&server.base)).await;
        assert!(result.is_some());

        let other = format!("{}/other", server.base);
        assert!(fetch_product_image_with(&client, &other, allows_base(&server.base)).await.is_none());
    }

    #[tokio::test]
    async fn times_out_when_image_exceeds_total_limit() {
        let server = TestServer::start(|_| Reply::Slow(Duration::from_millis(400)));
        let client = test_client(&server.base, Duration::from_millis(120));
        let url = format!("{}/slow.jpg", server.base);
        assert!(fetch_product_image_with(&client, &url, allows_base(&server.base)).await.is_none());
    }

    #[tokio::test]
    async fn production_fetch_rejects_non_allowlisted_urls_without_network() {
        assert!(fetch_product_image("https://images.openfoodfacts.org.evil.com/a.jpg").await.is_none());
        assert!(fetch_product_image("http://127.0.0.1/a.jpg").await.is_none());
    }
}
