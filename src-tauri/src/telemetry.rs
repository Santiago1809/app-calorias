//! Telemetría de diagnóstico: cola local persistente, redacción y envío por lotes.

use std::collections::{HashSet, VecDeque};
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use calorias_core::adapters::gemini::{CallObserver, CallRecord};
use calorias_core::adapters::sqlite::MealLog;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::Notify;

const QUEUE_FILE: &str = "telemetry-queue.jsonl";
const MAX_QUEUE_EVENTS: usize = 500;
const MAX_QUEUE_BYTES: usize = 2 * 1024 * 1024;
const MAX_BATCH_EVENTS: usize = 100;
const MAX_BATCH_BYTES: usize = 512 * 1024;
const CHANNEL_CAPACITY: usize = 4096;
const MAX_STRING_CHARS: usize = 20_000;
const MAX_UI_DATA_BYTES: usize = 8 * 1024;
const MAX_PHOTO_THUMB_BYTES: usize = 80 * 1024;
const SEND_INTERVAL: Duration = Duration::from_secs(10);
const IMMEDIATE_BATCH: usize = 20;
const BACKOFF_BASE_SECS: u64 = 5;
const BACKOFF_CAP_SECS: u64 = 300;
const MAX_RETRY_AFTER_SECS: u64 = 86_400;
const SENDER_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const SENDER_TOTAL_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_KIND_CHARS: usize = 40;
const MAX_SCREEN_CHARS: usize = 200;
const MAX_PANIC_MESSAGE_BYTES: usize = 2000;

const SETTING_ENABLED: &str = "telemetry.enabled";
const SETTING_URL: &str = "telemetry.url";
const SETTING_TOKEN: &str = "telemetry.token";
const SETTING_LEVEL: &str = "telemetry.level";
const SETTING_PHOTOS: &str = "telemetry.include_photos";

const REDACTED: &str = "[REDACTADO]";
const BANNED_BASIC_KEYS: &[&str] = &[
    "input",
    "output",
    "prompt",
    "response",
    "transcript",
    "items",
    "product_name",
    "text",
    "photo",
    "photo_thumb_b64",
    "parsed",
    "product",
];

static GLOBAL: OnceLock<Arc<Service>> = OnceLock::new();
static BOOT_RANDOM: OnceLock<u64> = OnceLock::new();
static ID_COUNTER: AtomicU64 = AtomicU64::new(0);
static JITTER_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Basic,
    Full,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Basic => "basic",
            Level::Full => "full",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "basic" | "basico" | "básico" => Ok(Level::Basic),
            "full" | "completo" => Ok(Level::Full),
            _ => Err("El nivel debe ser «basic» o «full».".into()),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub url: Option<String>,
    pub token: Option<String>,
    pub level: Level,
    pub include_photos: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            url: None,
            token: None,
            level: Level::Full,
            include_photos: false,
        }
    }
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("enabled", &self.enabled)
            .field("url", &self.url)
            .field(
                "token",
                &self.token.as_ref().map(|_| "[REDACTADO]"),
            )
            .field("level", &self.level)
            .field("include_photos", &self.include_photos)
            .finish()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub model: String,
    pub manufacturer: String,
    pub android: String,
    pub locale: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredEvent {
    pub id: String,
    pub ts: String,
    pub kind: String,
    pub session_id: String,
    pub seq: u64,
    pub level: String,
    pub app_version: String,
    pub device: DeviceInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
    #[serde(default)]
    pub data: Value,
}

#[derive(Clone, Debug)]
pub struct RawEvent {
    pub kind: String,
    pub screen: Option<String>,
    pub ok: Option<bool>,
    pub duration_ms: Option<u64>,
    pub data: Value,
    pub photo_data_url: Option<String>,
}

struct QueuedEvent {
    event: StoredEvent,
    bytes: usize,
}

pub struct Queue {
    events: VecDeque<QueuedEvent>,
    max_events: usize,
    max_bytes: usize,
    pub corrupt_lines: u64,
}

impl Queue {
    pub fn new(max_events: usize, max_bytes: usize) -> Self {
        Self {
            events: VecDeque::new(),
            max_events,
            max_bytes,
            corrupt_lines: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn total_bytes(&self) -> usize {
        self.events.iter().map(|queued| queued.bytes).sum()
    }

    pub fn push(&mut self, event: StoredEvent) -> u64 {
        let bytes = serde_json::to_vec(&event).map(|v| v.len()).unwrap_or(0) + 1;
        self.events.push_back(QueuedEvent { event, bytes });
        let mut dropped = 0;
        while self.events.len() > self.max_events || self.total_bytes() > self.max_bytes {
            if self.events.pop_front().is_some() {
                dropped += 1;
            } else {
                break;
            }
        }
        dropped
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for queued in &self.events {
            if let Ok(line) = serde_json::to_string(&queued.event) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        out
    }

    pub fn parse(text: &str, max_events: usize, max_bytes: usize) -> (Self, u64) {
        let mut queue = Queue::new(max_events, max_bytes);
        let mut corrupt = 0u64;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<StoredEvent>(line) {
                Ok(event) => {
                    let bytes = line.len() + 1;
                    queue.events.push_back(QueuedEvent { event, bytes });
                    while queue.events.len() > queue.max_events
                        || queue.total_bytes() > queue.max_bytes
                    {
                        if queue.events.pop_front().is_none() {
                            break;
                        }
                    }
                }
                Err(_) => corrupt += 1,
            }
        }
        queue.corrupt_lines = corrupt;
        (queue, corrupt)
    }

    pub fn load(path: &Path, max_events: usize, max_bytes: usize) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let (queue, _) = Queue::parse(&text, max_events, max_bytes);
                queue
            }
            Err(_) => Queue::new(max_events, max_bytes),
        }
    }

    pub fn write_atomic(&self, path: &Path) -> std::io::Result<()> {
        write_queue_atomic(path, &self.serialize())
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.corrupt_lines = 0;
    }

    fn remove_ids(&mut self, ids: &HashSet<String>) -> usize {
        let before = self.events.len();
        self.events.retain(|queued| !ids.contains(&queued.event.id));
        before - self.events.len()
    }

    fn partition_batch(&self, max_events: usize, max_bytes: usize) -> Vec<StoredEvent> {
        let mut batch = Vec::new();
        let mut bytes = 14usize; // {"events":[]}
        for queued in self.events.iter().take(max_events) {
            let extra = queued.bytes + if batch.is_empty() { 0 } else { 1 };
            if !batch.is_empty() && bytes + extra > max_bytes {
                break;
            }
            bytes += extra;
            batch.push(queued.event.clone());
        }
        batch
    }
}

pub fn write_queue_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    write_queue_with(path, content, None)
}

pub fn write_queue_with(
    path: &Path,
    content: &str,
    fail_after: Option<usize>,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(QUEUE_FILE)
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        let bytes = content.as_bytes();
        if let Some(limit) = fail_after {
            let end = limit.min(bytes.len());
            file.write_all(&bytes[..end])?;
            file.flush()?;
            return Err(std::io::Error::other("escritura interrumpida"));
        }
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    std::fs::rename(&tmp, path)
}

pub fn validate_and_normalize_url(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err("La dirección no puede estar vacía.".into());
    }
    if raw.chars().count() > 300 {
        return Err("La dirección es demasiado larga (máximo 300 caracteres).".into());
    }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("La dirección no puede contener espacios.".into());
    }
    let Some((scheme_raw, rest)) = raw.split_once("://") else {
        return Err("La dirección debe empezar por https://.".into());
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err("La dirección debe empezar por https://.".into());
    }
    if rest.is_empty() {
        return Err("La dirección no tiene un dominio válido.".into());
    }
    if rest.contains('#') {
        return Err("La dirección no puede incluir fragmento (#).".into());
    }
    if rest.contains('?') {
        return Err("La dirección no puede incluir parámetros de consulta.".into());
    }
    let (authority, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err("La dirección no tiene un dominio válido.".into());
    }
    if authority.contains('@') {
        return Err("La dirección no puede incluir usuario ni contraseña.".into());
    }
    let (host, port) = parse_authority(authority)?;
    if scheme == "http" {
        let local = matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]");
        if !local {
            return Err(
                "La dirección debe usar https:// (solo se permite http:// en 127.0.0.1, localhost o [::1])."
                    .into(),
            );
        }
    }
    let path = normalize_base_path(path_raw);
    let port_part = port.map(|p| format!(":{p}")).unwrap_or_default();
    let normalized = format!("{scheme}://{host}{port_part}{path}");
    if normalized.chars().count() > 300 {
        return Err("La dirección es demasiado larga (máximo 300 caracteres).".into());
    }
    Ok(normalized)
}

fn parse_authority(authority: &str) -> Result<(String, Option<u16>), String> {
    if let Some(rest) = authority.strip_prefix('[') {
        let Some(end) = rest.find(']') else {
            return Err("La dirección no tiene un dominio válido.".into());
        };
        let inside = &rest[..end];
        let after = &rest[end + 1..];
        let ip: std::net::Ipv6Addr = inside
            .parse()
            .map_err(|_| "La dirección no tiene un dominio válido.".to_string())?;
        let port = if after.is_empty() {
            None
        } else {
            let Some(port_str) = after.strip_prefix(':') else {
                return Err("La dirección no tiene un dominio válido.".into());
            };
            Some(parse_port(port_str)?)
        };
        return Ok((format!("[{}]", ip), port));
    }
    let (host_raw, port) = match authority.matches(':').count() {
        0 => (authority, None),
        1 => {
            let (host, port_str) = authority.split_once(':').unwrap();
            (host, Some(parse_port(port_str)?))
        }
        _ => return Err("La dirección no tiene un dominio válido.".into()),
    };
    let host = host_raw.to_ascii_lowercase();
    validate_host(&host)?;
    Ok((host, port))
}

fn parse_port(port_str: &str) -> Result<u16, String> {
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err("El puerto de la dirección no es válido.".into());
    }
    let port: u16 = port_str
        .parse()
        .map_err(|_| "El puerto de la dirección no es válido.".to_string())?;
    if port == 0 {
        return Err("El puerto de la dirección no es válido.".into());
    }
    Ok(port)
}

fn validate_host(host: &str) -> Result<(), String> {
    let bad = || "El dominio de la dirección no es válido.".to_string();
    if host.is_empty() || !host.is_ascii() {
        return Err(bad());
    }
    if host.parse::<std::net::Ipv4Addr>().is_ok() {
        return Ok(());
    }
    if host.len() > 253 {
        return Err(bad());
    }
    if host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return Err(bad());
    }
    for label in host.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(bad());
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(bad());
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(bad());
        }
    }
    Ok(())
}

fn normalize_base_path(path_raw: &str) -> String {
    let mut path = path_raw.trim_end_matches('/').to_string();
    let lower = path.to_ascii_lowercase();
    if lower.ends_with("/v1/events") {
        let cut = path.len() - "/v1/events".len();
        path.truncate(cut);
        while path.ends_with('/') {
            path.pop();
        }
    }
    path
}

fn contains_gemini_key_pattern(value: &str) -> bool {
    for pat in ["AIza", "AQ."] {
        let mut rest = value;
        while let Some(idx) = rest.find(pat) {
            let after = &rest[idx + pat.len()..];
            let count = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .count();
            if count >= 20 {
                return true;
            }
            rest = after;
        }
    }
    false
}

fn is_sensitive_string(value: &str, secrets: &[String]) -> bool {
    if contains_gemini_key_pattern(value) {
        return true;
    }
    let lower = value.to_ascii_lowercase();
    if lower.contains("key=") || lower.contains("bearer ") {
        return true;
    }
    secrets
        .iter()
        .any(|secret| !secret.is_empty() && value.contains(secret.as_str()))
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    let total = value.chars().count();
    if total <= max_chars {
        return value.to_string();
    }
    let kept: String = value.chars().take(max_chars).collect();
    let removed = total - max_chars;
    format!("{kept}…[recortado {removed}]")
}

pub fn redact_with(value: &mut Value, secrets: &[String]) {
    match value {
        Value::String(text) => {
            if is_sensitive_string(text, secrets) {
                *text = REDACTED.to_string();
            } else if text.chars().count() > MAX_STRING_CHARS {
                *text = truncate_chars(text, MAX_STRING_CHARS);
            }
        }
        Value::Array(items) => {
            for item in items {
                redact_with(item, secrets);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                redact_with(item, secrets);
            }
        }
        _ => {}
    }
}

pub fn redact(value: &mut Value) {
    let secrets = global_secrets();
    redact_with(value, &secrets);
}

fn global_secrets() -> Vec<String> {
    GLOBAL
        .get()
        .map(|service| service.secret_list())
        .unwrap_or_default()
}

fn strip_banned_keys(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !BANNED_BASIC_KEYS.contains(&key.as_str()));
            for item in map.values_mut() {
                strip_banned_keys(item);
            }
        }
        Value::Array(items) => {
            for item in items {
                strip_banned_keys(item);
            }
        }
        _ => {}
    }
}

fn basic_whitelist(kind: &str) -> &'static [&'static str] {
    match kind {
        "gemini" => &["op", "model", "status", "latency_ms", "ok", "error_kind", "items_count"],
        "barcode" => &["code", "status", "source", "from_cache", "stale", "latency_ms", "ok"],
        "updater" => &["stage", "ok", "cause", "bytes", "ms"],
        "action" => &["action", "ok", "count", "items_count", "duration_ms"],
        "app_start" => &["version", "session_id", "device", "level", "include_photos", "ok"],
        "nav" => &["screen", "ok", "duration_ms"],
        "ui_error" | "js_error" => &["where", "code", "message", "screen", "ok"],
        "model_test" => &["model", "audio_ms", "duration_ms", "ok"],
        "user_action" => &["action", "screen", "ok"],
        "test" => &["message", "device", "version", "ok"],
        "panic" => &["message", "location", "ok"],
        _ => &[],
    }
}

pub fn sanitize_for_level(kind: &str, level: Level, data: Value) -> Value {
    if level == Level::Full {
        return data;
    }
    let mut value = data;
    strip_banned_keys(&mut value);
    if let Value::Object(map) = &mut value {
        let allowed = basic_whitelist(kind);
        map.retain(|key, _| allowed.contains(&key.as_str()));
    }
    value
}

pub fn backoff_delay(attempt: u32, jitter_unit: f64) -> u64 {
    let exp = attempt.saturating_sub(1).min(16);
    let base = BACKOFF_BASE_SECS
        .saturating_mul(1u64 << exp)
        .min(BACKOFF_CAP_SECS);
    if base >= BACKOFF_CAP_SECS {
        return BACKOFF_CAP_SECS;
    }
    let unit = if jitter_unit.is_finite() {
        jitter_unit.clamp(0.0, 0.999_999)
    } else {
        0.0
    };
    let jitter_cap = base / 4;
    base + ((jitter_cap as f64) * unit) as u64
}

pub fn parse_retry_after(value: &str) -> Option<u64> {
    let trimmed = value.trim();
    if let Ok(secs) = trimmed.parse::<u64>() {
        return Some(secs.min(MAX_RETRY_AFTER_SECS));
    }
    if let Ok(date) = chrono::DateTime::parse_from_rfc2822(trimmed) {
        let now = chrono::Utc::now();
        let delta = date.with_timezone(&chrono::Utc) - now;
        let secs = delta.num_seconds().max(0) as u64;
        return Some(secs.min(MAX_RETRY_AFTER_SECS));
    }
    None
}

fn random_bytes() -> [u8; 16] {
    let mut buf = [0u8; 16];
    if let Ok(mut file) = std::fs::File::open("/dev/urandom")
        && file.read_exact(&mut buf).is_ok()
    {
        return buf;
    }
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ (std::process::id() as u64).rotate_left(17)
        ^ ID_COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut state = seed;
    for chunk in buf.chunks_mut(8) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let bytes = state.to_le_bytes();
        chunk.copy_from_slice(&bytes[..chunk.len()]);
    }
    buf
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn boot_random() -> u64 {
    *BOOT_RANDOM.get_or_init(|| {
        let bytes = random_bytes();
        u64::from_le_bytes(bytes[..8].try_into().unwrap_or([0; 8]))
    })
}

fn next_event_id() -> String {
    let counter = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{:016x}{:016x}", boot_random(), counter)
}

fn new_session_id() -> String {
    to_hex(&random_bytes())
}

fn random_unit() -> f64 {
    let raw = random_bytes();
    let value = u64::from_le_bytes(raw[..8].try_into().unwrap_or([0; 8]));
    let mixed = value ^ JITTER_COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (mixed as f64) / (u64::MAX as f64)
}

fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn getprop(name: &str) -> Option<String> {
    let output = std::process::Command::new("getprop").arg(name).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

pub fn detect_device() -> DeviceInfo {
    let or_unknown = |value: Option<String>| value.unwrap_or_else(|| "unknown".into());
    DeviceInfo {
        model: or_unknown(getprop("ro.product.model")),
        manufacturer: or_unknown(getprop("ro.product.manufacturer")),
        android: or_unknown(getprop("ro.build.version.release")),
        locale: or_unknown(
            getprop("persist.sys.locale").or_else(|| getprop("ro.product.locale")),
        ),
    }
}

pub fn load_config(log: &MealLog) -> Config {
    let get = |key: &str| log.get_setting(key).ok().flatten();
    let enabled = matches!(
        get(SETTING_ENABLED).as_deref(),
        Some("true") | Some("1")
    );
    let url = get(SETTING_URL)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let token = get(SETTING_TOKEN)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let level = get(SETTING_LEVEL)
        .and_then(|s| Level::parse(&s).ok())
        .unwrap_or(Level::Full);
    let include_photos = matches!(
        get(SETTING_PHOTOS).as_deref(),
        Some("true") | Some("1")
    );
    Config {
        enabled,
        url,
        token,
        level,
        include_photos,
    }
}

pub fn save_config(log: &mut MealLog, config: &Config) -> Result<(), String> {
    let err = |e: calorias_core::adapters::sqlite::StoreError| {
        format!("No pude guardar la configuración de diagnóstico: {e}")
    };
    log.set_setting(SETTING_ENABLED, if config.enabled { "true" } else { "false" })
        .map_err(err)?;
    log.set_setting(SETTING_URL, config.url.as_deref().unwrap_or(""))
        .map_err(err)?;
    log.set_setting(SETTING_TOKEN, config.token.as_deref().unwrap_or(""))
        .map_err(err)?;
    log.set_setting(SETTING_LEVEL, config.level.as_str())
        .map_err(err)?;
    log.set_setting(
        SETTING_PHOTOS,
        if config.include_photos { "true" } else { "false" },
    )
    .map_err(err)?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryConfigDto {
    pub enabled: bool,
    pub url: String,
    pub level: String,
    pub include_photos: bool,
    pub has_token: bool,
}

pub fn config_dto(config: &Config) -> TelemetryConfigDto {
    TelemetryConfigDto {
        enabled: config.enabled,
        url: config.url.clone().unwrap_or_default(),
        level: config.level.as_str().to_string(),
        include_photos: config.include_photos,
        has_token: config.token.as_ref().is_some_and(|t| !t.is_empty()),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryStatusDto {
    pub state: String,
    pub enabled: bool,
    pub queue_len: usize,
    pub dropped: u64,
    pub corrupt_lines: u64,
    pub last_ok_at: Option<i64>,
    pub last_error: Option<String>,
    pub next_retry_in_s: Option<u64>,
}

pub fn photo_thumb_b64(data_url: &str) -> Result<String, &'static str> {
    let rest = data_url.strip_prefix("data:").ok_or("decode")?;
    let (header, encoded) = rest.split_once(',').ok_or("decode")?;
    if !header.ends_with(";base64") {
        return Err("decode");
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| "decode")?;
    let image = image::load_from_memory(&bytes).map_err(|_| "decode")?;
    let thumb = image.thumbnail(256, 256);
    let rgb = thumb.to_rgb8();
    let (width, height) = rgb.dimensions();
    let mut out = Vec::new();
    {
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 60);
        encoder
            .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
            .map_err(|_| "encode")?;
    }
    if out.len() > MAX_PHOTO_THUMB_BYTES {
        return Err("too_large");
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(&out))
}

pub fn append_photo_data(map: &mut Map<String, Value>, data_url: &str) {
    match photo_thumb_b64(data_url) {
        Ok(encoded) => {
            map.insert("photo_thumb_b64".into(), Value::String(encoded));
        }
        Err(_) => {
            map.insert("photo_skipped".into(), Value::String("too_large".into()));
        }
    }
}

pub struct Service {
    data_dir: PathBuf,
    state: Mutex<Inner>,
    notify: Notify,
    enabled: AtomicBool,
    channel_drops: AtomicU64,
    worker_tx: OnceLock<SyncSender<RawEvent>>,
}

struct Inner {
    queue: Queue,
    config: Config,
    gemini_key: String,
    session_id: String,
    seq: u64,
    app_version: String,
    device: DeviceInfo,
    dropped: u64,
    last_ok_at: Option<i64>,
    last_error: Option<String>,
    invalid_token: bool,
    sending: bool,
    retry_at: Option<Instant>,
    fail_streak: u32,
    last_send_at: Option<Instant>,
}

fn lock_inner(service: &Service) -> std::sync::MutexGuard<'_, Inner> {
    service.state.lock().unwrap_or_else(|e| e.into_inner())
}

impl Service {
    pub fn new(
        data_dir: PathBuf,
        config: Config,
        gemini_key: String,
        app_version: String,
        device: DeviceInfo,
        session_id: String,
    ) -> Arc<Self> {
        let queue_path = data_dir.join(QUEUE_FILE);
        let queue = Queue::load(&queue_path, MAX_QUEUE_EVENTS, MAX_QUEUE_BYTES);
        let enabled = config.enabled;
        Arc::new(Self {
            data_dir,
            state: Mutex::new(Inner {
                queue,
                config,
                gemini_key,
                session_id,
                seq: 0,
                app_version,
                device,
                dropped: 0,
                last_ok_at: None,
                last_error: None,
                invalid_token: false,
                sending: false,
                retry_at: None,
                fail_streak: 0,
                last_send_at: Some(Instant::now()),
            }),
            notify: Notify::new(),
            enabled: AtomicBool::new(enabled),
            channel_drops: AtomicU64::new(0),
            worker_tx: OnceLock::new(),
        })
    }

    fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn photos_enabled(&self) -> bool {
        if !self.enabled() {
            return false;
        }
        let inner = lock_inner(self);
        inner.config.level == Level::Full && inner.config.include_photos
    }

    fn secret_list(&self) -> Vec<String> {
        let inner = lock_inner(self);
        let mut secrets = Vec::new();
        if let Some(token) = &inner.config.token
            && !token.is_empty()
        {
            secrets.push(token.clone());
        }
        if !inner.gemini_key.is_empty() {
            secrets.push(inner.gemini_key.clone());
        }
        secrets
    }

    pub fn set_config(&self, config: Config, gemini_key: String) {
        let mut inner = lock_inner(self);
        let enabled = config.enabled;
        inner.config = config;
        inner.gemini_key = gemini_key;
        inner.invalid_token = false;
        inner.retry_at = None;
        inner.fail_streak = 0;
        inner.last_send_at = Some(Instant::now());
        inner.last_error = None;
        self.enabled.store(enabled, Ordering::SeqCst);
        drop(inner);
        self.notify.notify_waiters();
    }

    pub fn set_gemini_key(&self, gemini_key: String) {
        let mut inner = lock_inner(self);
        inner.gemini_key = gemini_key;
    }

    pub fn start_worker(self: &Arc<Self>) {
        if self.worker_tx.get().is_some() {
            return;
        }
        let (tx, rx) = sync_channel::<RawEvent>(CHANNEL_CAPACITY);
        if self.worker_tx.set(tx).is_err() {
            return;
        }
        let service = Arc::clone(self);
        std::thread::Builder::new()
            .name("telemetry-queue".into())
            .spawn(move || {
                while let Ok(raw) = rx.recv() {
                    service.ingest_sync(raw);
                }
            })
            .ok();
    }

    pub fn submit_raw(&self, raw: RawEvent) {
        if !self.enabled() {
            return;
        }
        if let Some(tx) = self.worker_tx.get() {
            match tx.try_send(raw) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                    self.channel_drops.fetch_add(1, Ordering::Relaxed);
                }
            }
        } else {
            self.ingest_sync(raw);
        }
    }

    fn ingest_sync(&self, raw: RawEvent) {
        let mut inner = lock_inner(self);
        if !inner.config.enabled {
            return;
        }
        if let Some(event) = self.build_event(&mut inner, raw) {
            let dropped = inner.queue.push(event);
            inner.dropped += dropped;
            let path = self.data_dir.join(QUEUE_FILE);
            let _ = inner.queue.write_atomic(&path);
            drop(inner);
            self.notify.notify_waiters();
        }
    }

    fn build_event(&self, inner: &mut Inner, raw: RawEvent) -> Option<StoredEvent> {
        let level = inner.config.level;
        let kind = truncate_kind(&raw.kind);
        if kind.is_empty() {
            return None;
        }
        let mut data = match raw.data {
            Value::Null => json!({}),
            Value::Object(map) => Value::Object(map),
            other => json!({ "value": other }),
        };
        if level == Level::Full
            && inner.config.include_photos
            && let Some(photo) = raw.photo_data_url.as_deref()
            && let Value::Object(map) = &mut data
        {
            append_photo_data(map, photo);
        }
        let mut data = sanitize_for_level(&kind, level, data);
        let mut secrets = Vec::new();
        if let Some(token) = &inner.config.token
            && !token.is_empty()
        {
            secrets.push(token.clone());
        }
        if !inner.gemini_key.is_empty() {
            secrets.push(inner.gemini_key.clone());
        }
        redact_with(&mut data, &secrets);
        let screen = raw.screen.map(|screen| {
            let clipped: String = screen.chars().take(MAX_SCREEN_CHARS).collect();
            let mut value = Value::String(clipped);
            redact_with(&mut value, &secrets);
            match value {
                Value::String(text) => text,
                _ => REDACTED.to_string(),
            }
        });
        inner.seq += 1;
        Some(StoredEvent {
            id: next_event_id(),
            ts: now_iso(),
            kind,
            session_id: inner.session_id.clone(),
            seq: inner.seq,
            level: level.as_str().to_string(),
            app_version: inner.app_version.clone(),
            device: inner.device.clone(),
            screen,
            duration_ms: raw.duration_ms,
            ok: raw.ok,
            data,
        })
    }

    pub fn emit_start(&self) {
        let data = {
            let inner = lock_inner(self);
            json!({
                "version": inner.app_version,
                "session_id": inner.session_id,
                "device": inner.device,
                "level": inner.config.level.as_str(),
                "include_photos": inner.config.include_photos,
            })
        };
        self.submit_raw(RawEvent {
            kind: "app_start".into(),
            screen: None,
            ok: Some(true),
            duration_ms: None,
            data,
            photo_data_url: None,
        });
    }

    pub fn status(&self) -> TelemetryStatusDto {
        let inner = lock_inner(self);
        let queued = inner.queue.len();
        let dropped = inner.dropped + self.channel_drops.load(Ordering::Relaxed);
        let configured = inner.config.url.is_some() && inner.config.token.is_some();
        let state = if !inner.config.enabled {
            "off"
        } else if !configured {
            "unconfigured"
        } else if inner.invalid_token {
            "token_invalid"
        } else if inner.sending {
            "sending"
        } else if inner.retry_at.is_some() {
            "retry_wait"
        } else {
            "active"
        };
        let next_retry_in_s = if inner.config.enabled && !inner.invalid_token {
            inner.retry_at.map(|at| {
                let now = Instant::now();
                if at > now {
                    let remaining = at.duration_since(now);
                    remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0)
                } else {
                    0
                }
            })
        } else {
            None
        };
        TelemetryStatusDto {
            state: state.to_string(),
            enabled: inner.config.enabled,
            queue_len: queued,
            dropped,
            corrupt_lines: inner.queue.corrupt_lines,
            last_ok_at: inner.last_ok_at,
            last_error: inner.last_error.clone(),
            next_retry_in_s,
        }
    }

    pub fn clear_queue(&self) -> Result<(), String> {
        let mut inner = lock_inner(self);
        inner.queue.clear();
        let path = self.data_dir.join(QUEUE_FILE);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                let _ = inner.queue.write_atomic(&path);
            }
        }
        drop(inner);
        self.notify.notify_waiters();
        Ok(())
    }

    fn next_wait(&self) -> Option<Duration> {
        let inner = lock_inner(self);
        if !inner.config.enabled || inner.invalid_token {
            return None;
        }
        if inner.config.url.is_none() || inner.config.token.is_none() {
            return None;
        }
        if inner.queue.is_empty() {
            return None;
        }
        let now = Instant::now();
        if let Some(retry_at) = inner.retry_at {
            return Some(retry_at.saturating_duration_since(now));
        }
        if inner.queue.len() >= IMMEDIATE_BATCH {
            return Some(Duration::ZERO);
        }
        match inner.last_send_at {
            Some(last) => {
                let elapsed = now.saturating_duration_since(last);
                Some(SEND_INTERVAL.saturating_sub(elapsed))
            }
            None => Some(Duration::ZERO),
        }
    }

    pub async fn deliver_once(&self, client: &reqwest::Client) -> DeliveryOutcome {
        let (batch, url, token, batch_ids) = {
            let mut inner = lock_inner(self);
            if !inner.config.enabled {
                return DeliveryOutcome::Skipped;
            }
            let (Some(url), Some(token)) =
                (inner.config.url.clone(), inner.config.token.clone())
            else {
                return DeliveryOutcome::Skipped;
            };
            if inner.invalid_token {
                return DeliveryOutcome::Skipped;
            }
            if inner.queue.is_empty() {
                return DeliveryOutcome::Empty;
            }
            if let Some(retry_at) = inner.retry_at
                && retry_at > Instant::now()
            {
                return DeliveryOutcome::Skipped;
            }
            let batch = inner.queue.partition_batch(MAX_BATCH_EVENTS, MAX_BATCH_BYTES);
            if batch.is_empty() {
                return DeliveryOutcome::Empty;
            }
            let ids: HashSet<String> = batch.iter().map(|event| event.id.clone()).collect();
            inner.sending = true;
            (batch, url, token, ids)
        };
        let result = send_events(client, &url, &token, &batch).await;
        let mut inner = lock_inner(self);
        inner.sending = false;
        let now = Instant::now();
        match result {
            Ok(accepted) => {
                inner.queue.remove_ids(&batch_ids);
                let path = self.data_dir.join(QUEUE_FILE);
                let _ = inner.queue.write_atomic(&path);
                inner.last_ok_at = Some(now_unix_secs());
                inner.last_error = None;
                inner.retry_at = None;
                inner.fail_streak = 0;
                inner.last_send_at = Some(now);
                drop(inner);
                self.notify.notify_waiters();
                DeliveryOutcome::Sent { accepted }
            }
            Err(err) => {
                let too_large = matches!(err, SendError::TooLargeSingle);
                if too_large {
                    let removed = inner.queue.remove_ids(&batch_ids);
                    inner.dropped += removed as u64;
                    let path = self.data_dir.join(QUEUE_FILE);
                    let _ = inner.queue.write_atomic(&path);
                }
                apply_send_error(&mut inner, err, now);
                let outcome = match inner.invalid_token {
                    true => DeliveryOutcome::AuthFailed,
                    false => DeliveryOutcome::RetryScheduled,
                };
                drop(inner);
                self.notify.notify_waiters();
                outcome
            }
        }
    }

    pub async fn send_test(&self) -> Result<String, String> {
        let (url, token, test_event) = {
            let mut inner = lock_inner(self);
            let Some(url) = inner.config.url.clone() else {
                return Err("Dirección no válida".into());
            };
            let Some(token) = inner.config.token.clone() else {
                return Err("Falta el token del recolector.".into());
            };
            let raw = RawEvent {
                kind: "test".into(),
                screen: None,
                ok: Some(true),
                duration_ms: Some(0),
                data: json!({
                    "message": "Evento de prueba",
                    "version": inner.app_version.clone(),
                    "device": format!(
                        "{} {}",
                        inner.device.manufacturer, inner.device.model
                    ),
                }),
                photo_data_url: None,
            };
            let force_config = Config {
                enabled: true,
                ..inner.config.clone()
            };
            let saved_config = std::mem::replace(&mut inner.config, force_config);
            let event = self.build_event(&mut inner, raw);
            inner.config = saved_config;
            let Some(event) = event else {
                return Err("No pude preparar el evento de prueba.".into());
            };
            let dropped = inner.queue.push(event.clone());
            inner.dropped += dropped;
            let path = self.data_dir.join(QUEUE_FILE);
            let _ = inner.queue.write_atomic(&path);
            (url, token, event)
        };
        self.notify.notify_waiters();
        let client = build_sender_client().map_err(|_| "Sin conexión".to_string())?;
        let result = send_events(&client, &url, &token, std::slice::from_ref(&test_event)).await;
        let mut inner = lock_inner(self);
        let now = Instant::now();
        match result {
            Ok(accepted) => {
                let ids: HashSet<String> = [test_event.id.clone()].into_iter().collect();
                inner.queue.remove_ids(&ids);
                let path = self.data_dir.join(QUEUE_FILE);
                let _ = inner.queue.write_atomic(&path);
                inner.last_ok_at = Some(now_unix_secs());
                inner.last_error = None;
                inner.retry_at = None;
                inner.fail_streak = 0;
                inner.last_send_at = Some(now);
                drop(inner);
                self.notify.notify_waiters();
                let message = if accepted == 1 {
                    "OK · 1 evento aceptado".to_string()
                } else {
                    format!("OK · {accepted} eventos aceptados")
                };
                Ok(message)
            }
            Err(err) => {
                let user_message = test_error_string(&err);
                if matches!(err, SendError::TooLargeSingle) {
                    let ids: HashSet<String> = [test_event.id.clone()].into_iter().collect();
                    let removed = inner.queue.remove_ids(&ids);
                    inner.dropped += removed as u64;
                    let path = self.data_dir.join(QUEUE_FILE);
                    let _ = inner.queue.write_atomic(&path);
                }
                apply_send_error(&mut inner, err, now);
                drop(inner);
                self.notify.notify_waiters();
                Err(user_message)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryOutcome {
    Sent { accepted: u64 },
    Empty,
    Skipped,
    AuthFailed,
    RetryScheduled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    Unauthorized,
    TooLargeSingle,
    RateLimited { retry_after: Option<u64> },
    Server(u16),
    Client(u16),
    Network,
    Timeout,
    Closed,
    InvalidUrl,
}

fn apply_send_error(inner: &mut Inner, err: SendError, now: Instant) {
    inner.last_send_at = Some(now);
    match err {
        SendError::Unauthorized => {
            inner.invalid_token = true;
            inner.retry_at = None;
            inner.last_error = Some("Token rechazado (401)".into());
        }
        SendError::TooLargeSingle => {
            inner.last_error = Some("El servidor respondió 413 al evento individual".into());
            inner.retry_at = None;
        }
        SendError::RateLimited { retry_after } => {
            inner.fail_streak = inner.fail_streak.saturating_add(1);
            let secs = retry_after
                .unwrap_or_else(|| backoff_delay(inner.fail_streak, random_unit()))
                .max(1);
            inner.retry_at = Some(now + Duration::from_secs(secs));
            inner.last_error = Some(format!(
                "El recolector limitó las peticiones (429). Reintento en {secs} s."
            ));
        }
        SendError::Server(code) => {
            inner.fail_streak = inner.fail_streak.saturating_add(1);
            let secs = backoff_delay(inner.fail_streak, random_unit());
            inner.retry_at = Some(now + Duration::from_secs(secs));
            inner.last_error = Some(format!(
                "El servidor respondió {code}. Reintento en {secs} s."
            ));
        }
        SendError::Client(code) => {
            inner.fail_streak = inner.fail_streak.saturating_add(1);
            let secs = backoff_delay(inner.fail_streak, random_unit());
            inner.retry_at = Some(now + Duration::from_secs(secs));
            inner.last_error = Some(format!(
                "El servidor respondió {code}. Reintento en {secs} s."
            ));
        }
        SendError::Network => {
            inner.fail_streak = inner.fail_streak.saturating_add(1);
            let secs = backoff_delay(inner.fail_streak, random_unit());
            inner.retry_at = Some(now + Duration::from_secs(secs));
            inner.last_error = Some(format!("Sin conexión. Reintento en {secs} s."));
        }
        SendError::Timeout => {
            inner.fail_streak = inner.fail_streak.saturating_add(1);
            let secs = backoff_delay(inner.fail_streak, random_unit());
            inner.retry_at = Some(now + Duration::from_secs(secs));
            inner.last_error = Some(format!("Tiempo agotado. Reintento en {secs} s."));
        }
        SendError::Closed => {
            inner.fail_streak = inner.fail_streak.saturating_add(1);
            let secs = backoff_delay(inner.fail_streak, random_unit());
            inner.retry_at = Some(now + Duration::from_secs(secs));
            inner.last_error = Some(format!(
                "El servidor cerró la conexión. Reintento en {secs} s."
            ));
        }
        SendError::InvalidUrl => {
            inner.retry_at = Some(now + Duration::from_secs(BACKOFF_CAP_SECS));
            inner.last_error = Some("Dirección no válida".into());
        }
    }
}

fn test_error_string(err: &SendError) -> String {
    match err {
        SendError::Unauthorized => "Token rechazado (401)".into(),
        SendError::Network | SendError::Closed => "Sin conexión".into(),
        SendError::Timeout => "Tiempo agotado".into(),
        SendError::InvalidUrl => "Dirección no válida".into(),
        SendError::Server(code) | SendError::Client(code) => {
            format!("El servidor respondió {code}")
        }
        SendError::TooLargeSingle => "El servidor respondió 413".into(),
        SendError::RateLimited { .. } => "El servidor respondió 429".into(),
    }
}

fn truncate_kind(kind: &str) -> String {
    kind.chars().take(MAX_KIND_CHARS).collect()
}

fn build_sender_client() -> Result<reqwest::Client, reqwest::Error> {
    calorias_core::http::client_builder()
        .connect_timeout(SENDER_CONNECT_TIMEOUT)
        .timeout(SENDER_TOTAL_TIMEOUT)
        .user_agent(format!("soma-telemetry/{}", env!("CARGO_PKG_VERSION")))
        .build()
}

#[derive(Deserialize)]
struct AcceptedResponse {
    #[serde(default)]
    accepted: u64,
    #[serde(default)]
    #[allow(dead_code)]
    duplicates: u64,
}

enum BatchResponse {
    Ok { accepted: u64 },
    Unauthorized,
    TooLarge,
    RateLimited { retry_after: Option<u64> },
    Status(u16),
    Network,
    Timeout,
    Closed,
    InvalidUrl,
}

async fn post_batch(
    client: &reqwest::Client,
    base_url: &str,
    token: &str,
    events: &[StoredEvent],
) -> BatchResponse {
    if validate_and_normalize_url(base_url).is_err() {
        return BatchResponse::InvalidUrl;
    }
    let url = format!("{}/v1/events", base_url.trim_end_matches('/'));
    let body = match serde_json::to_vec(&json!({ "events": events })) {
        Ok(body) => body,
        Err(_) => return BatchResponse::InvalidUrl,
    };
    let response = match client
        .post(url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(body)
        .send()
        .await
    {
        Ok(response) => response,
        Err(err) => {
            if err.is_timeout() {
                return BatchResponse::Timeout;
            }
            if err.is_connect() {
                return BatchResponse::Network;
            }
            if err.is_body() || err.is_decode() || err.is_request() {
                return BatchResponse::Closed;
            }
            return BatchResponse::Network;
        }
    };
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(parse_retry_after);
    let text = match response.text().await {
        Ok(text) => text,
        Err(_) => {
            if status == 200 {
                return BatchResponse::Closed;
            }
            String::new()
        }
    };
    match status {
        200 => {
            let accepted = serde_json::from_str::<AcceptedResponse>(&text)
                .map(|parsed| parsed.accepted)
                .unwrap_or(events.len() as u64);
            BatchResponse::Ok { accepted }
        }
        401 => BatchResponse::Unauthorized,
        413 => BatchResponse::TooLarge,
        429 => BatchResponse::RateLimited { retry_after },
        other => BatchResponse::Status(other),
    }
}

pub async fn send_events(
    client: &reqwest::Client,
    base_url: &str,
    token: &str,
    events: &[StoredEvent],
) -> Result<u64, SendError> {
    let mut pending: Vec<Vec<StoredEvent>> = vec![events.to_vec()];
    let mut accepted_total = 0u64;
    while let Some(batch) = pending.pop() {
        if batch.is_empty() {
            continue;
        }
        match post_batch(client, base_url, token, &batch).await {
            BatchResponse::Ok { accepted } => {
                accepted_total += accepted;
            }
            BatchResponse::TooLarge => {
                if batch.len() <= 1 {
                    return Err(SendError::TooLargeSingle);
                }
                let mid = batch.len() / 2;
                pending.push(batch[mid..].to_vec());
                pending.push(batch[..mid].to_vec());
            }
            BatchResponse::Unauthorized => return Err(SendError::Unauthorized),
            BatchResponse::RateLimited { retry_after } => {
                return Err(SendError::RateLimited { retry_after });
            }
            BatchResponse::Status(code) if code >= 500 => {
                return Err(SendError::Server(code));
            }
            BatchResponse::Status(code) => return Err(SendError::Client(code)),
            BatchResponse::Network => return Err(SendError::Network),
            BatchResponse::Timeout => return Err(SendError::Timeout),
            BatchResponse::Closed => return Err(SendError::Closed),
            BatchResponse::InvalidUrl => return Err(SendError::InvalidUrl),
        }
    }
    Ok(accepted_total)
}

pub async fn sender_loop(service: Arc<Service>) {
    let Ok(client) = build_sender_client() else {
        return;
    };
    loop {
        match service.next_wait() {
            None => {
                tokio::select! {
                    _ = service.notify.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                }
            }
            Some(wait) if !wait.is_zero() => {
                tokio::select! {
                    _ = service.notify.notified() => {}
                    _ = tokio::time::sleep(wait) => {}
                }
            }
            Some(_) => {
                let _ = service.deliver_once(&client).await;
            }
        }
    }
}

pub fn init(
    data_dir: PathBuf,
    config: Config,
    gemini_key: String,
    app_version: String,
) -> Arc<Service> {
    if let Some(existing) = GLOBAL.get() {
        return Arc::clone(existing);
    }
    let device = detect_device();
    let session_id = new_session_id();
    let service = Service::new(
        data_dir,
        config,
        gemini_key,
        app_version,
        device,
        session_id,
    );
    let _ = GLOBAL.set(Arc::clone(&service));
    service.start_worker();
    service.emit_start();
    service
}

pub fn global_service() -> Option<Arc<Service>> {
    GLOBAL.get().map(Arc::clone)
}

pub fn event(kind: &str, ok: Option<bool>, duration_ms: Option<u64>, data: Value) {
    event_full(kind, None, ok, duration_ms, data, None);
}

pub fn event_full(
    kind: &str,
    screen: Option<&str>,
    ok: Option<bool>,
    duration_ms: Option<u64>,
    data: Value,
    photo_data_url: Option<&str>,
) {
    let Some(service) = GLOBAL.get() else {
        return;
    };
    if !service.enabled() {
        return;
    }
    let photo_data_url = if photo_data_url.is_some() && service.photos_enabled() {
        photo_data_url.map(str::to_string)
    } else {
        None
    };
    service.submit_raw(RawEvent {
        kind: kind.to_string(),
        screen: screen.map(str::to_string),
        ok,
        duration_ms,
        data,
        photo_data_url,
    });
}

pub fn event_with_screen(
    kind: &str,
    screen: Option<&str>,
    ok: Option<bool>,
    duration_ms: Option<u64>,
    data: Value,
) {
    event_full(kind, screen, ok, duration_ms, data, None);
}

pub fn photos_enabled() -> bool {
    GLOBAL
        .get()
        .is_some_and(|service| service.photos_enabled())
}

pub fn event_blocking_flush() {
    let Some(service) = GLOBAL.get() else {
        return;
    };
    let inner = lock_inner(service);
    if !inner.config.enabled {
        return;
    }
    let path = service.data_dir.join(QUEUE_FILE);
    let _ = inner.queue.write_atomic(&path);
}

pub fn panic_payload_data(message: &str, location: &str) -> Value {
    let mut text = if location.is_empty() {
        message.to_string()
    } else {
        format!("{message} ({location})")
    };
    if text.len() > MAX_PANIC_MESSAGE_BYTES {
        let mut cut = MAX_PANIC_MESSAGE_BYTES;
        while cut > 0 && !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
    }
    json!({
        "message": text,
        "location": location.chars().take(MAX_SCREEN_CHARS).collect::<String>(),
    })
}

pub fn record_panic_to(service: &Service, message: &str, location: &str) {
    if !service.enabled() {
        return;
    }
    let data = panic_payload_data(message, location);
    let raw = RawEvent {
        kind: "panic".into(),
        screen: None,
        ok: Some(false),
        duration_ms: None,
        data,
        photo_data_url: None,
    };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        service.ingest_sync(raw);
        let inner = lock_inner(service);
        let path = service.data_dir.join(QUEUE_FILE);
        let _ = inner.queue.write_atomic(&path);
    }));
}

pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let message = if let Some(text) = info.payload().downcast_ref::<&str>() {
                (*text).to_string()
            } else if let Some(text) = info.payload().downcast_ref::<String>() {
                text.clone()
            } else {
                "panic".to_string()
            };
            let location = info
                .location()
                .map(|loc| format!("{}:{}", loc.file(), loc.line()))
                .unwrap_or_else(|| "desconocida".to_string());
            if let Some(service) = GLOBAL.get() {
                record_panic_to(service, &message, &location);
            }
            event_blocking_flush();
        }));
        previous(info);
    }));
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelemetryEventPayload {
    pub kind: String,
    #[serde(default)]
    pub data: Value,
    #[serde(default)]
    pub screen: Option<String>,
    #[serde(default)]
    pub ok: Option<bool>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

pub const ALLOWED_UI_KINDS: &[&str] = &[
    "nav",
    "ui_error",
    "js_error",
    "model_test",
    "user_action",
];

pub fn submit_ui_event(payload: TelemetryEventPayload) -> Result<(), String> {
    if !ALLOWED_UI_KINDS.contains(&payload.kind.as_str()) {
        return Err("Tipo de evento no permitido.".into());
    }
    let data = match payload.data {
        Value::Null => json!({}),
        Value::Object(map) => Value::Object(map),
        _ => return Err("Los datos del evento deben ser un objeto JSON.".into()),
    };
    let size = serde_json::to_vec(&data)
        .map(|bytes| bytes.len())
        .map_err(|_| "No pude leer los datos del evento.".to_string())?;
    if size > MAX_UI_DATA_BYTES {
        return Err("Los datos del evento superan el límite de 8 KiB.".into());
    }
    if let Some(screen) = &payload.screen
        && screen.chars().count() > MAX_SCREEN_CHARS
    {
        return Err("El nombre de pantalla es demasiado largo.".into());
    }
    let mut data = data;
    redact(&mut data);
    event_with_screen(
        &payload.kind,
        payload.screen.as_deref(),
        payload.ok,
        payload.duration_ms,
        data,
    );
    Ok(())
}

pub struct TelemetryObserver {
    photo_data_url: Option<String>,
}

impl TelemetryObserver {
    pub fn new(photo_data_url: Option<&str>) -> Self {
        Self {
            photo_data_url: photo_data_url
                .filter(|_| photos_enabled())
                .map(str::to_string),
        }
    }
}

impl CallObserver for TelemetryObserver {
    fn on_call(&self, record: &CallRecord) {
        let mut map = Map::new();
        map.insert("op".into(), json!(record.op));
        map.insert("model".into(), json!(record.model));
        map.insert("latency_ms".into(), json!(record.latency_ms));
        map.insert("ok".into(), json!(record.ok));
        if let Some(status) = record.status {
            map.insert("status".into(), json!(status));
        }
        if let Some(error_kind) = &record.error_kind {
            map.insert("error_kind".into(), json!(error_kind));
        }
        if let Some(items_count) = record.items_count {
            map.insert("items_count".into(), json!(items_count));
        }
        if let Some(input) = &record.input {
            map.insert("input".into(), json!(input));
        }
        if let Some(output) = &record.output {
            map.insert("output".into(), json!(output));
        }
        if let Some(parsed) = &record.parsed {
            map.insert("parsed".into(), parsed.clone());
        }
        event_full(
            "gemini",
            None,
            Some(record.ok),
            Some(record.latency_ms),
            Value::Object(map),
            self.photo_data_url.as_deref(),
        );
    }
}

#[cfg(test)]
mod telemetry_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Barrier, Mutex};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "soma-telemetry-{tag}-{}-{}",
                std::process::id(),
                ID_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn device() -> DeviceInfo {
        DeviceInfo {
            model: "Pixel".into(),
            manufacturer: "Acme".into(),
            android: "14".into(),
            locale: "es-CO".into(),
        }
    }

    fn test_service(dir: &Path, config: Config, token: &str) -> Arc<Service> {
        let mut config = config;
        if !token.is_empty() {
            config.token = Some(token.to_string());
        }
        Service::new(
            dir.to_path_buf(),
            config,
            "gemini-secret-value".into(),
            "9.9.9".into(),
            device(),
            "session-abc".into(),
        )
    }

    fn ingest(service: &Service, kind: &str, data: Value) -> usize {
        service.ingest_sync(RawEvent {
            kind: kind.into(),
            screen: None,
            ok: Some(true),
            duration_ms: Some(12),
            data,
            photo_data_url: None,
        });
        service.status().queue_len
    }

    fn make_event(id: &str) -> StoredEvent {
        StoredEvent {
            id: id.into(),
            ts: now_iso(),
            kind: "nav".into(),
            session_id: "session".into(),
            seq: 1,
            level: "full".into(),
            app_version: "1.0".into(),
            device: device(),
            screen: Some("hoy".into()),
            duration_ms: Some(1),
            ok: Some(true),
            data: json!({"screen": "hoy"}),
        }
    }

    fn assert_no_banned_keys(value: &Value) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    assert!(
                        !BANNED_BASIC_KEYS.contains(&key.as_str()),
                        "basic data kept banned key {key}"
                    );
                    assert_no_banned_keys(inner);
                }
            }
            Value::Array(items) => {
                for item in items {
                    assert_no_banned_keys(item);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn redacts_nested_patterns_and_truncates_long_strings() {
        let token = "telemetry-token-0123456789abcdef";
        let gemini_key = "AIzaSyA1234567890abcdefghijklmnopqrstuvw";
        let mut value = json!({
            "object": {
                "list": [
                    token,
                    format!("Authorization: Bearer {token}"),
                    "AIza1234567890abcdefghijklmnop",
                    "AQ.Ab8dEfGhIjKlMnOpQrStUvWxYz0123",
                    "https://collector.example/v1/events?key=super-secret",
                    "texto normal sin secretos",
                    format!("prefijo {gemini_key} sufijo"),
                ]
            },
            "long": "x".repeat(20_050),
            "boundary_short": format!("AIza{}", "a".repeat(19)),
        });
        redact_with(&mut value, &[token.to_string()]);
        let list = value["object"]["list"].as_array().unwrap();
        for (index, item) in list.iter().enumerate().take(5) {
            assert_eq!(item, REDACTED, "item {index} should be redacted");
        }
        assert_eq!(list[5], "texto normal sin secretos");
        assert_eq!(list[6], REDACTED);
        assert_eq!(value["boundary_short"].as_str().unwrap().len(), 23);
        let long = value["long"].as_str().unwrap();
        assert_eq!(long.chars().filter(|c| *c == 'x').count(), 20_000);
        assert!(long.ends_with("…[recortado 50]"));
    }

    #[test]
    fn basic_level_strips_content_for_every_event_kind() {
        let kinds = [
            "gemini", "barcode", "updater", "action", "app_start", "nav", "ui_error",
            "js_error", "model_test", "user_action", "test", "panic",
        ];
        for kind in kinds {
            let original = json!({
                "input": "secret-input",
                "output": "secret-output",
                "prompt": "secret-prompt",
                "response": "secret-response",
                "transcript": "secret-transcript",
                "items": [{"name": "secreto"}],
                "product_name": "Producto Secreto",
                "text": "texto dictado",
                "photo": "data:image/jpeg;base64,AAAA",
                "photo_thumb_b64": "AAAA",
                "parsed": {"name": "secreto"},
                "product": {"name": "secreto"},
                "nested": {"input": "secret-input", "text": "secreto", "keep": 1},
                "op": "analyze_photo",
                "model": "gemini",
                "status": 200,
                "latency_ms": 10,
                "error_kind": "none",
                "items_count": 2,
                "code": "3017620422003",
                "source": "openfoodfacts",
                "from_cache": false,
                "stale": false,
                "stage": "check",
                "cause": "fallo",
                "bytes": 10,
                "ms": 5,
                "action": "save_meal",
                "count": 2,
                "ok": true,
                "version": "1.0",
                "session_id": "s",
                "device": {"model": "Pixel", "manufacturer": "Acme", "android": "14", "locale": "es-CO"},
                "level": "basic",
                "include_photos": false,
                "screen": "hoy",
                "where": "ui",
                "message": "error",
                "audio_ms": 10,
                "duration_ms": 20,
                "location": "main.rs:1",
            });
            let basic = sanitize_for_level(kind, Level::Basic, original.clone());
            assert_no_banned_keys(&basic);
            let allowed = basic_whitelist(kind);
            let object = basic.as_object().unwrap();
            for key in object.keys() {
                assert!(
                    allowed.contains(&key.as_str()),
                    "kind {kind} kept non-whitelisted key {key}"
                );
            }
            assert!(object.contains_key("ok"), "kind {kind} lost ok");
            for banned in BANNED_BASIC_KEYS {
                assert!(!object.contains_key(*banned));
            }
            let full = sanitize_for_level(kind, Level::Full, original);
            assert_eq!(full["input"], "secret-input");
            assert_eq!(full["output"], "secret-output");
            assert_eq!(full["transcript"], "secret-transcript");
        }
        assert!(!basic_whitelist("gemini").contains(&"input"));
    }

    #[test]
    fn basic_whitelist_keeps_a_minimum_diagnostic_summary_per_kind() {
        let gemini = sanitize_for_level(
            "gemini",
            Level::Basic,
            json!({"op": "analyze_photo", "model": "m", "status": 200, "latency_ms": 5, "ok": true, "input": "x", "output": "y", "parsed": []}),
        );
        assert_eq!(gemini, json!({"op": "analyze_photo", "model": "m", "status": 200, "latency_ms": 5, "ok": true}));
        let barcode = sanitize_for_level(
            "barcode",
            Level::Basic,
            json!({"code": "123", "status": "found", "source": "openfoodfacts", "from_cache": true, "stale": false, "latency_ms": 9, "ok": true, "product": {"name": "x"}}),
        );
        assert!(barcode.get("product").is_none());
        assert_eq!(barcode["code"], "123");
        let action = sanitize_for_level(
            "action",
            Level::Basic,
            json!({"action": "save_plan", "ok": true, "count": 1, "weight_kg": 80.5, "height_cm": 175.0, "items": []}),
        );
        assert_eq!(action, json!({"action": "save_plan", "ok": true, "count": 1}));
    }

    #[test]
    fn queue_respects_event_and_byte_caps_discarding_oldest() {
        let mut queue = Queue::new(3, 1_000_000);
        let mut dropped = 0;
        for i in 0..5 {
            dropped += queue.push(make_event(&format!("event-{i}")));
        }
        assert_eq!(queue.len(), 3);
        assert_eq!(dropped, 2);
        let (parsed, corrupt) = Queue::parse(&queue.serialize(), 10, 1_000_000);
        assert_eq!(corrupt, 0);
        let ids: Vec<String> = parsed.events.iter().map(|q| q.event.id.clone()).collect();
        assert_eq!(ids, vec!["event-2", "event-3", "event-4"]);

        let mut cap = Queue::new(100, 1024);
        let mut dropped = 0;
        for i in 0..20 {
            let mut event = make_event(&format!("pad-{i}"));
            event.data = json!({"pad": "z".repeat(300)});
            dropped += cap.push(event);
            assert!(cap.total_bytes() <= 1024);
        }
        assert!(cap.len() < 20);
        assert!(dropped > 0);
        assert_eq!(cap.total_bytes(), cap.events.iter().map(|q| q.bytes).sum::<usize>());
        let last = cap.events.back().unwrap().event.id.clone();
        assert_eq!(last, "pad-19");
    }

    #[test]
    fn queue_survives_corrupt_lines_empty_and_missing_files() {
        let dir = TempDir::new("corrupt");
        let path = dir.path().join(QUEUE_FILE);
        let missing = Queue::load(&path, MAX_QUEUE_EVENTS, MAX_QUEUE_BYTES);
        assert_eq!(missing.len(), 0);
        assert_eq!(missing.corrupt_lines, 0);
        std::fs::write(&path, "").unwrap();
        let empty = Queue::load(&path, MAX_QUEUE_EVENTS, MAX_QUEUE_BYTES);
        assert_eq!(empty.len(), 0);
        let good1 = serde_json::to_string(&make_event("good-1")).unwrap();
        let good2 = serde_json::to_string(&make_event("good-2")).unwrap();
        let content = format!(
            "{good1}\n{{\"id\":\"roto\nnot json at all\n{good2}\n{{\"kind\":\"partial\"}}\n\n"
        );
        std::fs::write(&path, &content).unwrap();
        let mut loaded = Queue::load(&path, MAX_QUEUE_EVENTS, MAX_QUEUE_BYTES);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.corrupt_lines, 3);
        assert_eq!(loaded.events[0].event.id, "good-1");
        assert_eq!(loaded.events[1].event.id, "good-2");
        let dropped = loaded.push(make_event("new"));
        assert_eq!(dropped, 0);
        loaded.write_atomic(&path).unwrap();
        let reloaded = Queue::load(&path, MAX_QUEUE_EVENTS, MAX_QUEUE_BYTES);
        assert_eq!(reloaded.len(), 3);
        assert_eq!(reloaded.corrupt_lines, 0);
    }

    #[test]
    fn atomic_write_interruption_preserves_previous_file() {
        let dir = TempDir::new("atomic");
        let path = dir.path().join(QUEUE_FILE);
        std::fs::write(&path, "previous-content\n").unwrap();
        let err = write_queue_with(&path, "new-content-that-is-longer\n", Some(4)).unwrap_err();
        assert!(err.to_string().contains("interrumpida"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "previous-content\n");
        let tmp = dir.path().join("telemetry-queue.jsonl.tmp");
        assert!(!tmp.exists());
        write_queue_atomic(&path, "final-content\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "final-content\n");
        assert!(!tmp.exists());
    }

    #[test]
    fn backoff_grows_caps_and_jitter_stays_bounded() {
        assert_eq!(backoff_delay(1, 0.0), 5);
        assert_eq!(backoff_delay(2, 0.0), 10);
        assert_eq!(backoff_delay(3, 0.0), 20);
        assert_eq!(backoff_delay(4, 0.0), 40);
        assert_eq!(backoff_delay(5, 0.0), 80);
        assert_eq!(backoff_delay(6, 0.0), 160);
        assert_eq!(backoff_delay(7, 0.0), 300);
        assert_eq!(backoff_delay(30, 0.5), 300);
        for attempt in 1..=20 {
            let base = backoff_delay(attempt, 0.0);
            assert!((5..=300).contains(&base));
            for jitter in [-1.0, 0.0, 0.25, 0.5, 0.999, 1.0, f64::NAN] {
                let delay = backoff_delay(attempt, jitter);
                assert!((base..=300).contains(&delay), "attempt {attempt} jitter {jitter}");
                if base < 300 {
                    assert!(delay <= base + base / 4);
                }
            }
        }
    }

    #[test]
    fn url_validation_rejects_unsafe_inputs_and_normalizes_valid_ones() {
        let ok = |raw: &str, expected: &str| {
            assert_eq!(validate_and_normalize_url(raw).unwrap(), expected, "{raw}");
        };
        let bad = |raw: &str| {
            assert!(validate_and_normalize_url(raw).is_err(), "{raw} should fail");
        };
        ok("https://soma.trycloudflare.com", "https://soma.trycloudflare.com");
        ok("https://soma.trycloudflare.com/", "https://soma.trycloudflare.com");
        ok(
            "https://soma.trycloudflare.com/v1/events",
            "https://soma.trycloudflare.com",
        );
        ok(
            "https://soma.trycloudflare.com/v1/events/",
            "https://soma.trycloudflare.com",
        );
        ok("HTTPS://EXAMPLE.COM/V1/EVENTS", "https://example.com");
        ok("http://127.0.0.1:7878/", "http://127.0.0.1:7878");
        ok("http://localhost:7878", "http://localhost:7878");
        ok("http://[::1]:7878", "http://[::1]:7878");
        ok("https://Sub.Domain.example:8443/base", "https://sub.domain.example:8443/base");

        bad("");
        bad("   ");
        bad("https://example.com ");
        bad("https://exa mple.com");
        bad("http://example.com");
        bad("http://10.0.0.2:7878");
        bad("javascript:alert(1)");
        bad("file:///etc/passwd");
        bad("ftp://example.com");
        bad("https://user:pw@example.com");
        bad("https://user@example.com");
        bad("https://example.com#frag");
        bad("https://example.com?a=1");
        bad("https://exämple.com");
        bad("https://exa_mple.com");
        bad("https://-bad.example.com");
        bad("https://bad-.example.com");
        bad("https://a..b.example.com");
        bad("https://.example.com");
        bad("https://example.com:0");
        bad("https://example.com:99999");
        bad("https://example.com:abc");
        bad("https://");
        bad(&format!("https://example.com/{}", "a".repeat(300)));
        bad(&format!("https://{}", "a".repeat(301)));
        bad("https://[::1");
    }

    struct FakeReply {
        status: &'static str,
        headers: Vec<(&'static str, &'static str)>,
        body: String,
        delay: Duration,
        close: bool,
    }

    impl FakeReply {
        fn ok(accepted: u64) -> Self {
            Self {
                status: "200 OK",
                headers: vec![("Content-Type", "application/json")],
                body: format!("{{\"accepted\":{accepted},\"duplicates\":0}}"),
                delay: Duration::ZERO,
                close: false,
            }
        }

        fn status(status: &'static str) -> Self {
            Self {
                status,
                headers: vec![("Content-Type", "application/json")],
                body: "{}".into(),
                delay: Duration::ZERO,
                close: false,
            }
        }
    }

    fn read_http_request(stream: &mut std::net::TcpStream) -> String {
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let read = match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => break,
            };
            data.extend_from_slice(&buf[..read]);
            if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&data[..pos]).to_string();
                let len = head
                    .lines()
                    .find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        if key.eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                if data.len() >= pos + 4 + len {
                    break;
                }
            }
        }
        String::from_utf8_lossy(&data).to_string()
    }

    struct TestServer {
        base_url: String,
        requests: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl TestServer {
        fn start<F>(handler: F) -> Self
        where
            F: Fn(usize, &str) -> FakeReply + Send + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let addr = listener.local_addr().unwrap();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let requests_clone = Arc::clone(&requests);
            let stop_clone = Arc::clone(&stop);
            let handle = std::thread::spawn(move || {
                while !stop_clone.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                            let raw = read_http_request(&mut stream);
                            let index = {
                                let mut guard = requests_clone.lock().unwrap();
                                guard.push(raw.clone());
                                guard.len() - 1
                            };
                            let reply = handler(index, &raw);
                            if !reply.delay.is_zero() {
                                std::thread::sleep(reply.delay);
                            }
                            if !reply.close {
                                let mut head = format!(
                                    "HTTP/1.1 {}\r\nConnection: close\r\nContent-Length: {}\r\n",
                                    reply.status,
                                    reply.body.len()
                                );
                                for (key, value) in &reply.headers {
                                    head.push_str(&format!("{key}: {value}\r\n"));
                                }
                                head.push_str("\r\n");
                                let _ = stream.write_all(head.as_bytes());
                                let _ = stream.write_all(reply.body.as_bytes());
                                let _ = stream.flush();
                            }
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                base_url: format!("http://{addr}"),
                requests,
                stop,
                handle: Some(handle),
            }
        }

        fn bodies(&self) -> Vec<Value> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .filter_map(|raw| {
                    raw.split_once("\r\n\r\n")
                        .and_then(|(_, body)| serde_json::from_str(body).ok())
                })
                .collect()
        }

        fn request_count(&self) -> usize {
            self.requests.lock().unwrap().len()
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn test_client() -> reqwest::Client {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(300))
            .timeout(Duration::from_millis(600))
            .build()
            .unwrap()
    }

    fn server_config(url: &str) -> Config {
        Config {
            enabled: true,
            url: Some(url.to_string()),
            token: None,
            level: Level::Full,
            include_photos: false,
        }
    }

    #[tokio::test]
    async fn http_200_sends_contract_body_headers_and_removes_queue() {
        let server = TestServer::start(|_, _| FakeReply::ok(1));
        let dir = TempDir::new("http200");
        let service = test_service(dir.path(), server_config(&server.base_url), "tok-secret-123");
        ingest(&service, "nav", json!({"screen": "hoy"}));
        let outcome = service.deliver_once(&test_client()).await;
        assert_eq!(outcome, DeliveryOutcome::Sent { accepted: 1 });
        let status = service.status();
        assert_eq!(status.queue_len, 0);
        assert_eq!(status.state, "active");
        assert!(status.last_ok_at.is_some());
        assert!(status.last_error.is_none());
        assert_eq!(server.request_count(), 1);
        let raw = server.requests.lock().unwrap()[0].clone();
        assert!(raw.starts_with("POST /v1/events "));
        assert!(raw
            .to_ascii_lowercase()
            .contains("authorization: bearer tok-secret-123"));
        assert!(raw.to_ascii_lowercase().contains("content-type: application/json"));
        let bodies = server.bodies();
        let events = bodies[0]["events"].as_array().unwrap();
        assert_eq!(events.len(), 1);
        let event = &events[0];
        assert_eq!(event["kind"], "nav");
        assert_eq!(event["session_id"], "session-abc");
        assert_eq!(event["seq"], 1);
        assert_eq!(event["level"], "full");
        assert_eq!(event["device"]["model"], "Pixel");
        assert_eq!(event["id"].as_str().unwrap().len(), 32);
        assert!(event["ts"].as_str().unwrap().ends_with('Z'));
        let json_text = serde_json::to_string(event).unwrap();
        assert!(!json_text.contains("tok-secret-123"));
    }

    #[tokio::test]
    async fn http_401_pauses_until_config_changes() {
        let server = TestServer::start(|index, _| {
            if index == 0 {
                FakeReply::status("401 Unauthorized")
            } else {
                FakeReply::ok(1)
            }
        });
        let dir = TempDir::new("http401");
        let config = server_config(&server.base_url);
        let mut service_config = config.clone();
        service_config.token = Some("bad-token".into());
        let service = test_service(dir.path(), service_config.clone(), "bad-token");
        ingest(&service, "nav", json!({"screen": "hoy"}));
        let outcome = service.deliver_once(&test_client()).await;
        assert_eq!(outcome, DeliveryOutcome::AuthFailed);
        let status = service.status();
        assert_eq!(status.state, "token_invalid");
        assert_eq!(status.queue_len, 1);
        assert_eq!(status.last_error.as_deref(), Some("Token rechazado (401)"));
        assert_eq!(service.deliver_once(&test_client()).await, DeliveryOutcome::Skipped);
        assert_eq!(server.request_count(), 1);
        service.set_config(service_config, "gemini-secret-value".into());
        assert_eq!(service.status().state, "active");
        let outcome = service.deliver_once(&test_client()).await;
        assert_eq!(outcome, DeliveryOutcome::Sent { accepted: 1 });
        assert_eq!(service.status().queue_len, 0);
        assert_eq!(server.request_count(), 2);
    }

    #[tokio::test]
    async fn http_413_splits_batch_into_halves() {
        let server = TestServer::start(|_, raw| {
            let body = raw.split_once("\r\n\r\n").map(|(_, body)| body).unwrap_or("");
            let count = serde_json::from_str::<Value>(body)
                .ok()
                .and_then(|value| value["events"].as_array().map(|a| a.len()))
                .unwrap_or(0);
            if count > 2 {
                FakeReply::status("413 Payload Too Large")
            } else {
                FakeReply::ok(count as u64)
            }
        });
        let dir = TempDir::new("http413");
        let service = test_service(dir.path(), server_config(&server.base_url), "tok");
        for i in 0..4 {
            ingest(&service, "nav", json!({"screen": format!("s{i}")}));
        }
        let outcome = service.deliver_once(&test_client()).await;
        assert_eq!(outcome, DeliveryOutcome::Sent { accepted: 4 });
        assert_eq!(service.status().queue_len, 0);
        assert_eq!(server.request_count(), 3);
        let counts: Vec<usize> = server
            .bodies()
            .iter()
            .map(|body| body["events"].as_array().unwrap().len())
            .collect();
        assert_eq!(counts, vec![4, 2, 2]);
    }

    #[tokio::test]
    async fn http_413_single_event_is_dropped_and_counted() {
        let server = TestServer::start(|_, _| FakeReply::status("413 Payload Too Large"));
        let dir = TempDir::new("http413single");
        let service = test_service(dir.path(), server_config(&server.base_url), "tok");
        ingest(&service, "nav", json!({"screen": "hoy"}));
        let outcome = service.deliver_once(&test_client()).await;
        assert_eq!(outcome, DeliveryOutcome::RetryScheduled);
        let status = service.status();
        assert_eq!(status.queue_len, 0);
        assert_eq!(status.dropped, 1);
        assert!(status.last_error.as_deref().unwrap().contains("413"));
    }

    #[tokio::test]
    async fn http_429_respects_retry_after_and_keeps_queue() {
        let server = TestServer::start(|_, _| FakeReply {
            status: "429 Too Many Requests",
            headers: vec![("Retry-After", "2")],
            body: "{}".into(),
            delay: Duration::ZERO,
            close: false,
        });
        let dir = TempDir::new("http429");
        let service = test_service(dir.path(), server_config(&server.base_url), "tok");
        ingest(&service, "nav", json!({"screen": "hoy"}));
        let outcome = service.deliver_once(&test_client()).await;
        assert_eq!(outcome, DeliveryOutcome::RetryScheduled);
        let status = service.status();
        assert_eq!(status.queue_len, 1);
        assert_eq!(status.state, "retry_wait");
        assert!(status.next_retry_in_s.unwrap() <= 2);
        assert!(status.next_retry_in_s.unwrap() >= 1);
        assert!(status.last_error.as_deref().unwrap().contains("429"));
        assert_eq!(service.deliver_once(&test_client()).await, DeliveryOutcome::Skipped);
        assert_eq!(server.request_count(), 1);
    }

    #[tokio::test]
    async fn http_500_schedules_retry_and_keeps_queue() {
        let server = TestServer::start(|_, _| FakeReply::status("500 Internal Server Error"));
        let dir = TempDir::new("http500");
        let service = test_service(dir.path(), server_config(&server.base_url), "tok");
        ingest(&service, "nav", json!({"screen": "hoy"}));
        let outcome = service.deliver_once(&test_client()).await;
        assert_eq!(outcome, DeliveryOutcome::RetryScheduled);
        let status = service.status();
        assert_eq!(status.queue_len, 1);
        assert_eq!(status.state, "retry_wait");
        assert!(status.next_retry_in_s.unwrap() >= 1);
        assert!(status.last_error.as_deref().unwrap().contains("500"));
        assert_eq!(service.deliver_once(&test_client()).await, DeliveryOutcome::Skipped);
        assert_eq!(server.request_count(), 1);
    }

    #[tokio::test]
    async fn hanging_server_times_out_and_keeps_queue() {
        let server = TestServer::start(|_, _| FakeReply {
            status: "200 OK",
            headers: vec![],
            body: "{}".into(),
            delay: Duration::from_millis(250),
            close: false,
        });
        let dir = TempDir::new("timeout");
        let service = test_service(dir.path(), server_config(&server.base_url), "tok");
        ingest(&service, "nav", json!({"screen": "hoy"}));
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(100))
            .timeout(Duration::from_millis(120))
            .build()
            .unwrap();
        let outcome = service.deliver_once(&client).await;
        assert_eq!(outcome, DeliveryOutcome::RetryScheduled);
        let status = service.status();
        assert_eq!(status.queue_len, 1);
        assert_eq!(status.state, "retry_wait");
        assert!(status.last_error.as_deref().unwrap().contains("Tiempo agotado"));
    }

    #[tokio::test]
    async fn server_closing_connection_schedules_retry_and_keeps_queue() {
        let server = TestServer::start(|_, _| FakeReply {
            status: "200 OK",
            headers: vec![],
            body: String::new(),
            delay: Duration::ZERO,
            close: true,
        });
        let dir = TempDir::new("closed");
        let service = test_service(dir.path(), server_config(&server.base_url), "tok");
        ingest(&service, "nav", json!({"screen": "hoy"}));
        let outcome = service.deliver_once(&test_client()).await;
        assert_eq!(outcome, DeliveryOutcome::RetryScheduled);
        let status = service.status();
        assert_eq!(status.queue_len, 1);
        assert_eq!(status.state, "retry_wait");
        assert!(status.last_error.is_some());
    }

    #[tokio::test]
    async fn send_test_reports_clear_results_in_spanish() {
        let server = TestServer::start(|_, _| FakeReply::ok(1));
        let dir = TempDir::new("testok");
        let mut test_config = server_config(&server.base_url);
        test_config.token = Some("tok-test".into());
        let service = test_service(dir.path(), test_config.clone(), "tok-test");
        service.set_config(
            Config {
                enabled: false,
                ..test_config
            },
            "gemini-secret-value".into(),
        );
        ingest(&service, "nav", json!({"screen": "hoy"}));
        assert_eq!(service.status().queue_len, 0);
        let message = service.send_test().await.unwrap();
        assert!(message.contains("OK") && message.contains("1 evento"));
        assert_eq!(service.status().queue_len, 0);
        let bodies = server.bodies();
        assert_eq!(bodies.len(), 1);
        let event = &bodies[0]["events"][0];
        assert_eq!(event["kind"], "test");
        assert!(event["data"]["device"].as_str().unwrap().contains("Pixel"));
        assert!(!service.status().last_error.is_some());

        let unauthorized = TestServer::start(|_, _| FakeReply::status("401 Unauthorized"));
        let dir = TempDir::new("test401");
        let service = test_service(dir.path(), server_config(&unauthorized.base_url), "tok");
        assert_eq!(service.send_test().await.unwrap_err(), "Token rechazado (401)");
        assert_eq!(service.status().queue_len, 1);

        let failing = TestServer::start(|_, _| FakeReply::status("500 Internal Server Error"));
        let dir = TempDir::new("test500");
        let service = test_service(dir.path(), server_config(&failing.base_url), "tok");
        assert_eq!(service.send_test().await.unwrap_err(), "El servidor respondió 500");

        let dir = TempDir::new("testbadurl");
        let mut cfg = server_config("http://127.0.0.1:1");
        cfg.url = Some("ftp://invalid".into());
        let service = test_service(dir.path(), cfg, "tok");
        assert_eq!(service.send_test().await.unwrap_err(), "Dirección no válida");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = listener.local_addr().unwrap().port();
        drop(listener);
        let dir = TempDir::new("testconnect");
        let cfg = server_config(&format!("http://127.0.0.1:{closed_port}"));
        let service = test_service(dir.path(), cfg, "tok");
        assert_eq!(service.send_test().await.unwrap_err(), "Sin conexión");
    }

    #[test]
    fn disabled_telemetry_writes_no_queue_and_makes_no_requests() {
        let dir = TempDir::new("off");
        let server = TestServer::start(|_, _| FakeReply::ok(1));
        let mut config = server_config(&server.base_url);
        config.enabled = false;
        let service = test_service(dir.path(), config, "tok");
        service.emit_start();
        service.ingest_sync(RawEvent {
            kind: "nav".into(),
            screen: Some("hoy".into()),
            ok: Some(true),
            duration_ms: Some(1),
            data: json!({"screen": "hoy"}),
            photo_data_url: None,
        });
        assert_eq!(service.status().queue_len, 0);
        assert_eq!(service.status().state, "off");
        assert!(!dir.path().join(QUEUE_FILE).exists());
        let client = test_client();
        let handle = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert_eq!(
            handle.block_on(service.deliver_once(&client)),
            DeliveryOutcome::Skipped
        );
        assert_eq!(server.request_count(), 0);
        assert!(!dir.path().join(QUEUE_FILE).exists());
    }

    #[test]
    fn turning_off_keeps_queue_but_stops_sending_and_clear_removes_it() {
        let dir = TempDir::new("toggle");
        let server = TestServer::start(|_, _| FakeReply::ok(1));
        let enabled_config = server_config(&server.base_url);
        let service = test_service(dir.path(), enabled_config.clone(), "tok");
        ingest(&service, "nav", json!({"screen": "hoy"}));
        assert_eq!(service.status().queue_len, 1);
        assert!(dir.path().join(QUEUE_FILE).exists());
        service.set_config(
            Config {
                enabled: false,
                ..enabled_config
            },
            "gemini-secret-value".into(),
        );
        assert_eq!(service.status().queue_len, 1);
        assert_eq!(service.status().state, "off");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let client = test_client();
        assert_eq!(
            runtime.block_on(service.deliver_once(&client)),
            DeliveryOutcome::Skipped
        );
        assert_eq!(server.request_count(), 0);
        service.clear_queue().unwrap();
        assert_eq!(service.status().queue_len, 0);
        assert!(!dir.path().join(QUEUE_FILE).exists());
    }

    #[test]
    fn event_ids_are_unique_across_threads() {
        let mut ids = HashSet::new();
        for _ in 0..2000 {
            assert!(ids.insert(next_event_id()));
        }
        let dir = TempDir::new("ids");
        let service = test_service(dir.path(), Config { enabled: true, ..Config::default() }, "");
        let mut handles = Vec::new();
        for thread in 0..4 {
            let service = Arc::clone(&service);
            handles.push(std::thread::spawn(move || {
                for i in 0..50 {
                    ingest(&service, "nav", json!({"screen": thread * 100 + i}));
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        let queue = Queue::load(
            &dir.path().join(QUEUE_FILE),
            MAX_QUEUE_EVENTS,
            MAX_QUEUE_BYTES,
        );
        let mut event_ids = HashSet::new();
        for queued in &queue.events {
            assert!(event_ids.insert(queued.event.id.clone()));
        }
    }

    #[test]
    fn eight_threads_push_1000_events_each_without_loss_or_corruption() {
        let queue = Arc::new(Mutex::new(Queue::new(10_000, 64 * 1024 * 1024)));
        let barrier = Arc::new(Barrier::new(8));
        let mut handles = Vec::new();
        for thread in 0..8 {
            let queue = Arc::clone(&queue);
            let barrier = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                for i in 0..1000 {
                    let mut event = make_event(&format!("t{thread}-{i}"));
                    event.seq = thread * 1000 + i;
                    let mut guard = queue.lock().unwrap();
                    let dropped = guard.push(event);
                    assert_eq!(dropped, 0);
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        let guard = queue.lock().unwrap();
        assert_eq!(guard.len(), 8000);
        assert_eq!(guard.corrupt_lines, 0);
        let serialized = guard.serialize();
        let (reloaded, corrupt) = Queue::parse(&serialized, 10_000, 64 * 1024 * 1024);
        assert_eq!(corrupt, 0);
        assert_eq!(reloaded.len(), 8000);
        let mut ids = HashSet::new();
        for queued in &reloaded.events {
            assert!(ids.insert(queued.event.id.clone()));
        }
        assert_eq!(ids.len(), 8000);
    }

    #[test]
    fn token_never_appears_in_events_status_or_debug() {
        let token = "tok-super-secret-0123456789";
        let dir = TempDir::new("secrets");
        let service = Service::new(
            dir.path().to_path_buf(),
            Config {
                enabled: true,
                url: Some("https://collector.example".into()),
                token: Some(token.into()),
                level: Level::Full,
                include_photos: false,
            },
            "gemini-key-secret-abc".into(),
            "1.0".into(),
            device(),
            "session".into(),
        );
        service.ingest_sync(RawEvent {
            kind: "gemini".into(),
            screen: Some(token.into()),
            ok: Some(false),
            duration_ms: Some(5),
            data: json!({
                "op": "analyze_text",
                "input": token,
                "output": format!("Authorization: Bearer {token}"),
                "parsed": {"text": "gemini-key-secret-abc"},
                "url": "https://x?key=abc123",
            }),
            photo_data_url: None,
        });
        let config = Config {
            enabled: true,
            url: Some("https://collector.example".into()),
            token: Some(token.into()),
            level: Level::Full,
            include_photos: false,
        };
        let debug = format!("{config:?}");
        assert!(!debug.contains(token));
        assert!(debug.contains("REDACTADO"));
        let status = service.status();
        let status_json = serde_json::to_string(&status).unwrap();
        let status_debug = format!("{status:?}");
        assert!(!status_json.contains(token));
        assert!(!status_debug.contains(token));
        let file = std::fs::read_to_string(dir.path().join(QUEUE_FILE)).unwrap();
        assert!(!file.contains(token));
        assert!(!file.contains("gemini-key-secret-abc"));
        assert!(!file.contains("key=abc123"));
        assert!(!file.contains("Bearer "));
        assert!(file.contains(REDACTED));
    }

    #[test]
    fn panic_event_is_saved_synchronously_and_truncated() {
        let dir = TempDir::new("panic");
        let service = test_service(dir.path(), Config { enabled: true, ..Config::default() }, "");
        record_panic_to(&service, "índice fuera de rango", "src-tauri/src/lib.rs:42");
        assert_eq!(service.status().queue_len, 1);
        let file = std::fs::read_to_string(dir.path().join(QUEUE_FILE)).unwrap();
        assert!(file.contains("\"kind\":\"panic\""));
        assert!(file.contains("índice fuera de rango"));
        assert!(file.contains("src-tauri/src/lib.rs:42"));
        let queue = Queue::load(
            &dir.path().join(QUEUE_FILE),
            MAX_QUEUE_EVENTS,
            MAX_QUEUE_BYTES,
        );
        assert_eq!(queue.events[0].event.data["location"], "src-tauri/src/lib.rs:42");

        let data = panic_payload_data(&"x".repeat(5000), "src/main.rs:1");
        assert!(data["message"].as_str().unwrap().len() <= MAX_PANIC_MESSAGE_BYTES);

        let dir_off = TempDir::new("panic-off");
        let disabled = test_service(dir_off.path(), Config::default(), "");
        record_panic_to(&disabled, "boom", "loc");
        assert_eq!(disabled.status().queue_len, 0);
        assert!(!dir_off.path().join(QUEUE_FILE).exists());
    }

    #[test]
    fn ui_event_command_rejects_unknown_kind_bad_data_and_oversized_payload() {
        let unknown = TelemetryEventPayload {
            kind: "rm_rf".into(),
            data: json!({"a": 1}),
            screen: None,
            ok: None,
            duration_ms: None,
        };
        assert_eq!(submit_ui_event(unknown).unwrap_err(), "Tipo de evento no permitido.");
        let oversized = TelemetryEventPayload {
            kind: "nav".into(),
            data: json!({"blob": "x".repeat(9_000)}),
            screen: None,
            ok: None,
            duration_ms: None,
        };
        assert!(submit_ui_event(oversized).unwrap_err().contains("8 KiB"));
        let non_object = TelemetryEventPayload {
            kind: "nav".into(),
            data: json!(["x"]),
            screen: None,
            ok: None,
            duration_ms: None,
        };
        assert!(submit_ui_event(non_object).is_err());
        let long_screen = TelemetryEventPayload {
            kind: "nav".into(),
            data: json!({}),
            screen: Some("s".repeat(201)),
            ok: None,
            duration_ms: None,
        };
        assert!(submit_ui_event(long_screen).is_err());
        for kind in ALLOWED_UI_KINDS {
            let payload = TelemetryEventPayload {
                kind: (*kind).into(),
                data: json!({"screen": "hoy"}),
                screen: Some("hoy".into()),
                ok: Some(true),
                duration_ms: Some(3),
            };
            assert!(submit_ui_event(payload).is_ok(), "kind {kind}");
        }
    }

    #[test]
    fn photo_thumbnails_are_small_jpeg_and_never_send_original() {
        let source = image::RgbImage::from_fn(600, 300, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 100])
        });
        let mut jpeg = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85);
        encoder
            .encode(&source, 600, 300, image::ExtendedColorType::Rgb8)
            .unwrap();
        let data_url = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&jpeg)
        );
        let thumb = photo_thumb_b64(&data_url).unwrap();
        let thumb_bytes = base64::engine::general_purpose::STANDARD
            .decode(&thumb)
            .unwrap();
        assert!(!thumb_bytes.is_empty());
        assert!(thumb_bytes.len() <= MAX_PHOTO_THUMB_BYTES);
        let decoded = image::load_from_memory(&thumb_bytes).unwrap();
        assert_eq!(decoded.width(), 256);
        assert_eq!(decoded.height(), 128);
        assert!(photo_thumb_b64("data:image/jpeg;base64,@@@").is_err());
        assert!(photo_thumb_b64("not-a-data-url").is_err());

        let dir = TempDir::new("photo-full");
        let service = test_service(
            dir.path(),
            Config {
                enabled: true,
                include_photos: true,
                level: Level::Full,
                ..Config::default()
            },
            "",
        );
        service.ingest_sync(RawEvent {
            kind: "gemini".into(),
            screen: None,
            ok: Some(true),
            duration_ms: Some(1),
            data: json!({"op": "analyze_photo"}),
            photo_data_url: Some(data_url.clone()),
        });
        let file = std::fs::read_to_string(dir.path().join(QUEUE_FILE)).unwrap();
        assert!(!file.contains(&data_url));
        let queue = Queue::load(
            &dir.path().join(QUEUE_FILE),
            MAX_QUEUE_EVENTS,
            MAX_QUEUE_BYTES,
        );
        assert!(queue.events[0].event.data["photo_thumb_b64"].is_string());

        let dir_off = TempDir::new("photo-off");
        let service = test_service(
            dir_off.path(),
            Config {
                enabled: true,
                include_photos: false,
                level: Level::Full,
                ..Config::default()
            },
            "",
        );
        service.ingest_sync(RawEvent {
            kind: "gemini".into(),
            screen: None,
            ok: Some(true),
            duration_ms: Some(1),
            data: json!({"op": "analyze_photo"}),
            photo_data_url: Some(data_url.clone()),
        });
        let queue = Queue::load(
            &dir_off.path().join(QUEUE_FILE),
            MAX_QUEUE_EVENTS,
            MAX_QUEUE_BYTES,
        );
        assert!(queue.events[0].event.data.get("photo_thumb_b64").is_none());

        let dir_basic = TempDir::new("photo-basic");
        let service = test_service(
            dir_basic.path(),
            Config {
                enabled: true,
                include_photos: true,
                level: Level::Basic,
                ..Config::default()
            },
            "",
        );
        service.ingest_sync(RawEvent {
            kind: "nav".into(),
            screen: None,
            ok: Some(true),
            duration_ms: Some(1),
            data: json!({"screen": "hoy"}),
            photo_data_url: Some(data_url),
        });
        let queue = Queue::load(
            &dir_basic.path().join(QUEUE_FILE),
            MAX_QUEUE_EVENTS,
            MAX_QUEUE_BYTES,
        );
        assert!(queue.events[0].event.data.get("photo_thumb_b64").is_none());
    }

    #[test]
    fn config_persists_in_settings_table_with_safe_defaults_and_clears_token() {
        let mut log = MealLog::open_in_memory().unwrap();
        let default = load_config(&log);
        assert!(!default.enabled);
        assert_eq!(default.level, Level::Full);
        assert!(!default.include_photos);
        assert!(default.url.is_none());
        assert!(default.token.is_none());

        let config = Config {
            enabled: true,
            url: Some("https://collector.example".into()),
            token: Some("token-abc".into()),
            level: Level::Basic,
            include_photos: true,
        };
        save_config(&mut log, &config).unwrap();
        let loaded = load_config(&log);
        assert_eq!(loaded, config);
        let dto = config_dto(&loaded);
        assert!(dto.has_token);
        assert_eq!(dto.level, "basic");
        assert_eq!(dto.url, "https://collector.example");

        let cleared = Config {
            token: None,
            ..config
        };
        save_config(&mut log, &cleared).unwrap();
        let loaded = load_config(&log);
        assert!(loaded.token.is_none());
        assert!(!config_dto(&loaded).has_token);
        assert_eq!(log.get_setting(SETTING_TOKEN).unwrap().as_deref(), Some(""));
        assert_eq!(Level::parse("BASIC").unwrap(), Level::Basic);
        assert_eq!(Level::parse("full").unwrap(), Level::Full);
        assert!(Level::parse("verbose").is_err());
    }

    #[test]
    fn app_start_event_reports_version_device_and_active_config() {
        let dir = TempDir::new("start");
        let service = test_service(
            dir.path(),
            Config {
                enabled: true,
                include_photos: true,
                level: Level::Basic,
                ..Config::default()
            },
            "",
        );
        service.emit_start();
        assert_eq!(service.status().queue_len, 1);
        let queue = Queue::load(
            &dir.path().join(QUEUE_FILE),
            MAX_QUEUE_EVENTS,
            MAX_QUEUE_BYTES,
        );
        let event = &queue.events[0].event;
        assert_eq!(event.kind, "app_start");
        assert_eq!(event.data["version"], "9.9.9");
        assert_eq!(event.data["session_id"], "session-abc");
        assert_eq!(event.data["device"]["model"], "Pixel");
        assert_eq!(event.data["level"], "basic");
        assert_eq!(event.data["include_photos"], true);
    }

    #[test]
    fn retry_after_parses_seconds_and_http_date() {
        assert_eq!(parse_retry_after("7"), Some(7));
        assert_eq!(parse_retry_after(" 0 "), Some(0));
        assert_eq!(parse_retry_after("soon"), None);
        assert_eq!(parse_retry_after("999999999"), Some(MAX_RETRY_AFTER_SECS));
        let future = (chrono::Utc::now() + chrono::Duration::seconds(30)).to_rfc2822();
        let parsed = parse_retry_after(&future).unwrap();
        assert!((25..=32).contains(&parsed));
    }

    #[test]
    fn batch_partition_respects_100_events_and_512_kib() {
        let mut queue = Queue::new(MAX_QUEUE_EVENTS, MAX_QUEUE_BYTES);
        for i in 0..150 {
            queue.push(make_event(&format!("b-{i}")));
        }
        let batch = queue.partition_batch(MAX_BATCH_EVENTS, MAX_BATCH_BYTES);
        assert_eq!(batch.len(), 100);
        let mut bytes_queue = Queue::new(MAX_QUEUE_EVENTS, MAX_QUEUE_BYTES);
        for i in 0..10 {
            let mut event = make_event(&format!("big-{i}"));
            event.data = json!({"blob": "x".repeat(60_000)});
            bytes_queue.push(event);
        }
        let small = bytes_queue.partition_batch(MAX_BATCH_EVENTS, MAX_BATCH_BYTES);
        assert!(small.len() < 10);
        assert!(!small.is_empty());
        let serialized = serde_json::to_vec(&json!({"events": small})).unwrap();
        assert!(serialized.len() <= MAX_BATCH_BYTES + 1024);
    }
}
