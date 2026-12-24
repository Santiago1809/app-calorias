//! Adversarial tests for S43 backend (a)-(f), (h)-(j), (l).
//!
//! Uses an in-memory vault with injected faults, a local mock HTTP server and
//! temporary SQLite databases. Never contacts the real cloud.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use calorias_core::adapters::sqlite::MealLog;
use calorias_core::backup::BackupMeal;
use calorias_core::cloud_crypto::{MasterKey, encrypt_record};
use calorias_core::cloud_sync::record::{
    KEY_CHECK_PLAINTEXT, KEY_CHECK_RECORD_ID, RECORD_SCHEMA_VERSION, RecordKind, canonicalize_payload,
    encrypt_canonical,
};
use calorias_core::cloud_sync::transport::{RemoteRecord, SupabaseTransport};
use calorias_core::cloud_sync::{
    ConsentInfo, SyncEngine, linked_account, sync_meta_value, sync_state_count,
};
use calorias_core::domain::{FoodItem, Meal, Nutrients, PortionUnit};
use calorias_core::plan::Measurement;
use serde_json::{Value, json};
use super::auth::{CloudSession, sha256_hex};
use super::env::CloudEnv;
use super::google_plugin::{GoogleSignIn, GoogleSignInError};
use super::session;
use super::CloudConfig;
use super::worker::{CloudService, DEFAULT_DEBOUNCE, WorkerConfig, backoff_delay};
use super::CloudNotifier;
use crate::secrets::{InMemoryVault, SecretVault, VaultFaults};

fn vault_entry_count(vault: &dyn SecretVault) -> usize {
    let mut count = 0usize;
    if vault.exists(session::SESSION_ENTRY).unwrap_or(false) {
        count += 1;
    }
    if vault.exists(session::MASTER_KEY_ENTRY).unwrap_or(false) {
        count += 1;
    }
    count
}

static TEMP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct TempEnv {
    root: PathBuf,
    db: PathBuf,
    photos: PathBuf,
    data: PathBuf,
}

impl TempEnv {
    fn new(tag: &str) -> Self {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "soma-cloud-test-{tag}-{}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let photos = root.join("photos");
        let data = root.join("data");
        std::fs::create_dir_all(&photos).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let db = root.join("soma.db");
        Self {
            root,
            db,
            photos,
            data,
        }
    }

    fn files(&self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let path = PathBuf::from(format!("{}{suffix}", self.db.display()));
            if let Ok(bytes) = std::fs::read(path) {
                out.push(bytes);
            }
        }
        out
    }

    fn contains_bytes(&self, needle: &[u8]) -> bool {
        self.files()
            .iter()
            .any(|bytes| bytes.windows(needle.len()).any(|window| window == needle))
    }
}

impl Drop for TempEnv {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Fault {
    Status(u16),
    Drop,
    Unauthorized,
    Region,
}

#[derive(Default)]
struct MockState {
    accounts: HashMap<String, MockAccount>,
    access_tokens: HashMap<String, String>,
    refresh_tokens: HashMap<String, String>,
    token_identity: HashMap<String, (String, String)>,
    user_emails: HashMap<String, String>,
    token_counter: u64,
    expires_in: i64,
    captures: Vec<CapturedRequest>,
    next_faults: HashMap<String, VecDeque<Fault>>,
    rpc_down: Option<u16>,
    delays: HashMap<String, u64>,
    in_flight: usize,
    max_in_flight: usize,
    drop_next_delete_response: bool,
}

struct MockAccount {
    salt_hex: String,
    key_check: String,
    last_seq: i64,
    records: Vec<RemoteRecord>,
}

#[derive(Clone, Debug)]
struct CapturedRequest {
    method: String,
    path: String,
    route: String,
    headers: HashMap<String, String>,
    body: Value,
}

#[derive(Clone)]
struct MockCloud {
    url: String,
    state: Arc<Mutex<MockState>>,
    stop: Arc<AtomicBool>,
    join: Arc<Mutex<Option<std::thread::JoinHandle<()>>>>,
}

impl MockCloud {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(MockState {
            token_counter: 0,
            expires_in: 3600,
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let state_thread = state.clone();
        let join = std::thread::spawn(move || {
            while !stop_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let state = state_thread.clone();
                        std::thread::spawn(move || handle_connection(stream, state));
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://127.0.0.1:{}", addr.port()),
            state,
            stop,
            join: Arc::new(Mutex::new(Some(join))),
        }
    }

    fn config(&self) -> CloudConfig {
        CloudConfig {
            url: self.url.clone(),
            publishable_key: "publishable-test-key".to_string(),
            google_client_id: "web-client.apps.googleusercontent.com".to_string(),
        }
    }

    fn captures(&self) -> Vec<CapturedRequest> {
        self.state.lock().unwrap().captures.clone()
    }

    fn clear_captures(&self) {
        self.state.lock().unwrap().captures.clear();
    }

    fn requests(&self, route: &str) -> Vec<CapturedRequest> {
        self.captures()
            .into_iter()
            .filter(|r| r.route == route)
            .collect()
    }

    fn push_fault(&self, route: &str, fault: Fault) {
        self.state
            .lock()
            .unwrap()
            .next_faults
            .entry(route.to_string())
            .or_default()
            .push_back(fault);
    }

    fn set_rpc_down(&self, status: Option<u16>) {
        self.state.lock().unwrap().rpc_down = status;
    }

    fn set_delay(&self, route: &str, delay_ms: u64) {
        self.state
            .lock()
            .unwrap()
            .delays
            .insert(route.to_string(), delay_ms);
    }

    fn register_id_token(&self, id_token: &str, user_id: &str, email: &str) {
        self.state
            .lock()
            .unwrap()
            .token_identity
            .insert(id_token.to_string(), (user_id.to_string(), email.to_string()));
    }

    fn issue_session(&self, user_id: &str, email: &str, expires_at_ms: i64) -> CloudSession {
        let mut state = self.state.lock().unwrap();
        let (access, refresh) = issue_tokens(&mut state, user_id, email);
        CloudSession {
            access_token: access,
            refresh_token: refresh,
            expires_at_ms,
            user_id: user_id.to_string(),
            email: email.to_string(),
            signed_out: false,
        }
    }

    fn seed_account(&self, user_id: &str, salt: [u8; 16], key_check: String) {
        let salt_hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
        self.state.lock().unwrap().accounts.insert(
            user_id.to_string(),
            MockAccount {
                salt_hex,
                key_check,
                last_seq: 0,
                records: Vec::new(),
            },
        );
    }

    fn push_remote(&self, user_id: &str, mut record: RemoteRecord) -> RemoteRecord {
        let mut state = self.state.lock().unwrap();
        let account = state.accounts.get_mut(user_id).expect("seeded account");
        account.last_seq += 1;
        record.seq = account.last_seq;
        account.records.push(record.clone());
        record
    }

    fn drop_next_delete_response(&self) {
        self.state.lock().unwrap().drop_next_delete_response = true;
    }

    fn max_in_flight(&self) -> usize {
        self.state.lock().unwrap().max_in_flight
    }

    fn account(&self, user_id: &str) -> Option<([u8; 16], String, i64)> {
        let state = self.state.lock().unwrap();
        state.accounts.get(user_id).map(|a| {
            let mut salt = [0u8; 16];
            let bytes = a.salt_hex.as_bytes();
            for (i, out) in salt.iter_mut().enumerate() {
                let hi = (bytes[i * 2] as char).to_digit(16).unwrap() as u8;
                let lo = (bytes[i * 2 + 1] as char).to_digit(16).unwrap() as u8;
                *out = (hi << 4) | lo;
            }
            (salt, a.key_check.clone(), a.last_seq)
        })
    }

    fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join.lock().unwrap().take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MockCloud {
    fn drop(&mut self) {
        self.stop();
    }
}

fn issue_tokens(state: &mut MockState, user_id: &str, email: &str) -> (String, String) {
    state.token_counter += 1;
    let n = state.token_counter;
    let access = format!("access-{user_id}-{n}-secret");
    let refresh = format!("refresh-{user_id}-{n}-secret");
    state.access_tokens.insert(access.clone(), user_id.to_string());
    state
        .refresh_tokens
        .insert(refresh.clone(), format!("{user_id}\u{0}{email}"));
    state
        .user_emails
        .insert(user_id.to_string(), email.to_string());
    (access, refresh)
}

struct InFlight(Arc<Mutex<MockState>>);

impl Drop for InFlight {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.lock() {
            state.in_flight = state.in_flight.saturating_sub(1);
        }
    }
}

fn send_response(stream: &mut TcpStream, status: u16, body: Option<Value>) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        540 => "Paused",
        _ => "Status",
    };
    let body_bytes = match body {
        Some(value) => serde_json::to_vec(&value).unwrap_or_else(|_| b"null".to_vec()),
        None => Vec::new(),
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body_bytes.len()
    )
    .into_bytes();
    head.extend_from_slice(&body_bytes);
    let _ = stream.write_all(&head);
    let _ = stream.flush();
}

fn route_for(path: &str) -> String {
    let path_only = path.split('?').next().unwrap_or(path);
    if path_only == "/auth/v1/token" {
        if path.contains("grant_type=id_token") {
            "token_id".to_string()
        } else if path.contains("grant_type=refresh_token") {
            "refresh".to_string()
        } else {
            "token_other".to_string()
        }
    } else if path_only == "/auth/v1/logout" {
        "logout".to_string()
    } else if let Some(route) = path_only.strip_prefix("/rest/v1/rpc/") {
        route.to_string()
    } else {
        "unknown".to_string()
    }
}

fn handle_connection(mut stream: TcpStream, state: Arc<Mutex<MockState>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buffer = Vec::new();
    let mut temp = [0u8; 4096];
    let header_end = loop {
        match stream.read(&mut temp) {
            Ok(0) => return,
            Ok(n) => {
                buffer.extend_from_slice(&temp[..n]);
                if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos;
                }
                if buffer.len() > 2 * 1024 * 1024 {
                    return;
                }
            }
            Err(_) => return,
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.lines();
    let Some(request_line) = lines.next() else {
        return;
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    while buffer.len() < header_end + 4 + content_length {
        match stream.read(&mut temp) {
            Ok(0) => break,
            Ok(n) => buffer.extend_from_slice(&temp[..n]),
            Err(_) => break,
        }
    }
    let body_start = header_end + 4;
    let body_end = (body_start + content_length).min(buffer.len());
    let body: Value = if body_end > body_start {
        serde_json::from_slice(&buffer[body_start..body_end]).unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    let route = route_for(&path);
    let captured = CapturedRequest {
        method: method.clone(),
        path: path.clone(),
        route: route.clone(),
        headers: headers.clone(),
        body: body.clone(),
    };

    {
        let mut guard = state.lock().unwrap();
        guard.captures.push(captured);
        guard.in_flight += 1;
        if guard.in_flight > guard.max_in_flight {
            guard.max_in_flight = guard.in_flight;
        }
    }
    let _inflight = InFlight(state.clone());

    // Fault injection and artificial delay.
    let mut fault = None;
    let delay;
    {
        let mut guard = state.lock().unwrap();
        if let Some(queue) = guard.next_faults.get_mut(&route) {
            fault = queue.pop_front();
        }
        delay = guard.delays.get(&route).copied().unwrap_or(0);
    }
    if let Some(fault) = fault {
        match fault {
            Fault::Status(status) => {
                send_response(
                    &mut stream,
                    status,
                    Some(json!({"message": "injected fault"})),
                );
                return;
            }
            Fault::Drop => return,
            Fault::Unauthorized => {
                send_response(&mut stream, 401, Some(json!({"message": "unauthorized"})));
                return;
            }
            Fault::Region => {
                send_response(
                    &mut stream,
                    200,
                    Some(json!({"created": false, "reason": "region"})),
                );
                return;
            }
        }
    }
    if delay > 0 {
        std::thread::sleep(Duration::from_millis(delay));
    }

    let bearer = headers
        .get("authorization")
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_string);

    let rpc_routes = [
        "get_account",
        "create_account",
        "push_records",
        "pull_records",
        "delete_account",
    ];
    let pending = {
        let mut guard = state.lock().unwrap();
        if rpc_routes.contains(&route.as_str())
            && let Some(code) = guard.rpc_down
        {
            Some((code, Some(json!({"message": "paused"}))))
        } else {
            process_request(&mut guard, &method, &route, &body, bearer.as_deref())
        }
    };
    match pending {
        None => {} // drop connection after applying (lost response)
        Some((status, body)) => send_response(&mut stream, status, body),
    }
}

fn process_request(
    state: &mut MockState,
    method: &str,
    route: &str,
    body: &Value,
    bearer: Option<&str>,
) -> Option<(u16, Option<Value>)> {
    match route {
        "token_id" => {
            if method != "POST" {
                return Some((405, Some(json!({"error": "method"}))));
            }
            let provider = body.get("provider").and_then(Value::as_str).unwrap_or("");
            let id_token = body.get("id_token").and_then(Value::as_str).unwrap_or("");
            let nonce = body.get("nonce").and_then(Value::as_str).unwrap_or("");
            if provider != "google" || id_token.is_empty() || nonce.is_empty() {
                return Some((400, Some(json!({"error": "invalid request"}))));
            }
            let (user, email) = state
                .token_identity
                .get(id_token)
                .cloned()
                .unwrap_or_else(|| ("user-1".to_string(), "user@example.test".to_string()));
            let (access, refresh) = issue_tokens(state, &user, &email);
            Some((
                200,
                Some(json!({
                    "access_token": access,
                    "refresh_token": refresh,
                    "expires_in": state.expires_in,
                    "token_type": "bearer",
                    "user": {"id": user, "email": email}
                })),
            ))
        }
        "refresh" => {
            let token = body.get("refresh_token").and_then(Value::as_str).unwrap_or("");
            let Some(owner) = state.refresh_tokens.remove(token) else {
                return Some((400, Some(json!({"error": "invalid_grant"}))));
            };
            let (user, email) = owner
                .split_once('\u{0}')
                .map(|(u, e)| (u.to_string(), e.to_string()))
                .unwrap_or_else(|| (owner.clone(), String::new()));
            let (access, refresh) = issue_tokens(state, &user, &email);
            Some((
                200,
                Some(json!({
                    "access_token": access,
                    "refresh_token": refresh,
                    "expires_in": state.expires_in,
                    "token_type": "bearer",
                    "user": {"id": user, "email": email}
                })),
            ))
        }
        "logout" => {
            let Some(token) = bearer else {
                return Some((401, Some(json!({"error": "unauthorized"}))));
            };
            if state.access_tokens.remove(token).is_none() {
                return Some((401, Some(json!({"error": "unauthorized"}))));
            }
            Some((204, None))
        }
        "get_account" => {
            let Some(token) = bearer else {
                return Some((401, Some(json!({"error": "unauthorized"}))));
            };
            let Some(user) = state.access_tokens.get(token).cloned() else {
                return Some((401, Some(json!({"error": "unauthorized"}))));
            };
            match state.accounts.get(&user) {
                Some(account) => Some((
                    200,
                    Some(json!({
                        "kdf_salt": account.salt_hex,
                        "key_check": account.key_check,
                        "last_seq": account.last_seq
                    })),
                )),
                None => Some((200, Some(Value::Null))),
            }
        }
        "create_account" => {
            let Some(user) = authorized_user(state, bearer) else {
                return Some((401, Some(json!({"error": "unauthorized"}))));
            };
            let salt = body.get("p_kdf_salt").and_then(Value::as_str).unwrap_or("");
            let key_check = body.get("p_key_check").and_then(Value::as_str).unwrap_or("");
            let consent = body
                .get("p_consent_version")
                .and_then(Value::as_str)
                .unwrap_or("");
            let adult = body
                .get("p_adult_confirmed")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if salt.len() != 32
                || !salt.bytes().all(|b| b.is_ascii_hexdigit())
                || key_check.is_empty()
                || consent.is_empty()
                || !adult
            {
                return Some((400, Some(json!({"error": "invalid account"}))));
            }
            if state.accounts.contains_key(&user) {
                return Some((200, Some(json!({"created": false}))));
            }
            state.accounts.insert(
                user,
                MockAccount {
                    salt_hex: salt.to_string(),
                    key_check: key_check.to_string(),
                    last_seq: 0,
                    records: Vec::new(),
                },
            );
            Some((200, Some(json!({"created": true}))))
        }
        "push_records" => {
            let Some(user) = authorized_user(state, bearer) else {
                return Some((401, Some(json!({"error": "unauthorized"}))));
            };
            let records = body
                .get("p_records")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if records.len() > 100 {
                return Some((400, Some(json!({"message": "too many records"}))));
            }
            let Some(account) = state.accounts.get_mut(&user) else {
                return Some((400, Some(json!({"message": "no account"}))));
            };
            let mut applied = Vec::new();
            let mut conflicts = Vec::new();
            for record in records {
                let record_id = record
                    .get("record_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let base_seq = record.get("base_seq").and_then(Value::as_i64).unwrap_or(0);
                let edited = record
                    .get("edited_at_ms")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let device_id = record
                    .get("device_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let deleted = record
                    .get("deleted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let schema_version = record
                    .get("schema_version")
                    .and_then(Value::as_u64)
                    .unwrap_or(1) as u32;
                let payload = record
                    .get("payload")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let existing_index = account
                    .records
                    .iter()
                    .position(|r| r.record_id == record_id);
                if let Some(index) = existing_index {
                    let existing = &account.records[index];
                    let same_retry = existing.device_id == device_id
                        && existing.edited_at_ms == edited
                        && existing.deleted == deleted
                        && existing.payload == payload;
                    if same_retry {
                        applied.push(json!({
                            "record_id": existing.record_id,
                            "seq": existing.seq,
                            "edited_at_ms": existing.edited_at_ms
                        }));
                        continue;
                    }
                    if existing.seq != base_seq {
                        conflicts.push(json!({
                            "record_id": record_id,
                            "stored": remote_json(existing)
                        }));
                        continue;
                    }
                    account.last_seq += 1;
                    let updated = RemoteRecord {
                        record_id: record_id.clone(),
                        seq: account.last_seq,
                        edited_at_ms: edited,
                        device_id,
                        deleted,
                        schema_version,
                        payload,
                    };
                    account.records[index] = updated.clone();
                    applied.push(json!({
                        "record_id": updated.record_id,
                        "seq": updated.seq,
                        "edited_at_ms": updated.edited_at_ms
                    }));
                } else if base_seq != 0 {
                    conflicts.push(json!({
                        "record_id": record_id,
                        "stored": null
                    }));
                } else {
                    account.last_seq += 1;
                    let created = RemoteRecord {
                        record_id: record_id.clone(),
                        seq: account.last_seq,
                        edited_at_ms: edited,
                        device_id,
                        deleted,
                        schema_version,
                        payload,
                    };
                    account.records.push(created.clone());
                    applied.push(json!({
                        "record_id": created.record_id,
                        "seq": created.seq,
                        "edited_at_ms": created.edited_at_ms
                    }));
                }
            }
            Some((
                200,
                Some(json!({
                    "applied": applied,
                    "conflicts": conflicts,
                    "last_seq": account.last_seq
                })),
            ))
        }
        "pull_records" => {
            let Some(user) = authorized_user(state, bearer) else {
                return Some((401, Some(json!({"error": "unauthorized"}))));
            };
            let after = body.get("p_after_seq").and_then(Value::as_i64).unwrap_or(0);
            let limit = body
                .get("p_limit")
                .and_then(Value::as_i64)
                .unwrap_or(200)
                .clamp(1, 500) as usize;
            let Some(account) = state.accounts.get(&user) else {
                return Some((200, Some(json!([]))));
            };
            let mut rows: Vec<&RemoteRecord> = account
                .records
                .iter()
                .filter(|r| r.seq > after)
                .collect();
            rows.sort_by_key(|r| r.seq);
            rows.truncate(limit);
            let values: Vec<Value> = rows.into_iter().map(remote_json).collect();
            Some((200, Some(Value::Array(values))))
        }
        "delete_account" => {
            let Some(user) = authorized_user(state, bearer) else {
                return Some((401, Some(json!({"error": "unauthorized"}))));
            };
            state.accounts.remove(&user);
            if state.drop_next_delete_response {
                state.drop_next_delete_response = false;
                return None;
            }
            Some((200, Some(Value::Null)))
        }
        _ => Some((404, Some(json!({"error": "not found"})))),
    }
}

fn authorized_user(state: &MockState, bearer: Option<&str>) -> Option<String> {
    bearer.and_then(|token| state.access_tokens.get(token).cloned())
}

fn remote_json(record: &RemoteRecord) -> Value {
    json!({
        "record_id": record.record_id,
        "seq": record.seq,
        "edited_at_ms": record.edited_at_ms,
        "device_id": record.device_id,
        "deleted": record.deleted,
        "schema_version": record.schema_version,
        "payload": record.payload
    })
}

struct FakeGoogle {
    script: Mutex<VecDeque<Result<String, GoogleSignInError>>>,
    default_token: Mutex<Option<String>>,
    calls: Mutex<Vec<(String, String, String)>>,
}

impl FakeGoogle {
    fn new() -> Self {
        Self {
            script: Mutex::new(VecDeque::new()),
            default_token: Mutex::new(None),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn set_token(&self, token: &str) {
        *self.default_token.lock().unwrap() = Some(token.to_string());
    }

    fn push_result(&self, result: Result<String, GoogleSignInError>) {
        self.script.lock().unwrap().push_back(result);
    }

    fn calls(&self) -> Vec<(String, String, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl GoogleSignIn for FakeGoogle {
    fn id_token(
        &self,
        client_id: &str,
        hashed_nonce_hex: &str,
    ) -> Result<String, GoogleSignInError> {
        self.calls.lock().unwrap().push((
            client_id.to_string(),
            hashed_nonce_hex.to_string(),
            String::new(),
        ));
        if let Some(result) = self.script.lock().unwrap().pop_front() {
            return result;
        }
        if let Some(token) = self.default_token.lock().unwrap().clone() {
            return Ok(token);
        }
        Err(GoogleSignInError::Other)
    }
}

#[derive(Default)]
struct RecordingNotifier {
    events: Mutex<Vec<bool>>,
}

impl RecordingNotifier {
    fn events(&self) -> Vec<bool> {
        self.events.lock().unwrap().clone()
    }
    fn clear(&self) {
        self.events.lock().unwrap().clear();
    }
}

impl CloudNotifier for RecordingNotifier {
    fn cloud_changed(&self, data_changed: bool) {
        self.events.lock().unwrap().push(data_changed);
    }
}

fn test_worker_config(
    env: &TempEnv,
    vault: Arc<dyn SecretVault>,
    config: Option<CloudConfig>,
    google: Arc<dyn GoogleSignIn>,
    notifier: Arc<dyn CloudNotifier>,
    clock_ms: i64,
) -> WorkerConfig {
    WorkerConfig {
        db_path: env.db.clone(),
        photos_dir: env.photos.clone(),
        data_dir: env.data.clone(),
        vault,
        config,
        google,
        notifier,
        clock_ms: Arc::new(move || clock_ms),
        debounce: Duration::from_millis(80),
        retry_base: Duration::from_millis(40),
        retry_max: Duration::from_millis(160),
        refresh_margin_ms: 60_000,
        startup_sync: false,
    }
}

fn synthetic_master(seed: u8) -> MasterKey {
    let mut raw = [0u8; 48];
    for (i, byte) in raw.iter_mut().enumerate() {
        *byte = seed.wrapping_add(i as u8).wrapping_mul(3).wrapping_add(7);
    }
    MasterKey::import_bytes(&raw).unwrap()
}

fn key_check_for(master: &MasterKey, user_id: &str) -> String {
    encrypt_record(
        &master.data_key(),
        KEY_CHECK_RECORD_ID,
        RECORD_SCHEMA_VERSION,
        user_id,
        KEY_CHECK_PLAINTEXT,
    )
    .unwrap()
}

fn consent() -> ConsentInfo {
    ConsentInfo {
        consent_version: "test-v1".into(),
        consent_at_unix_ms: 1_700_000_000_000,
        adult_confirmed: true,
    }
}

/// Seeds a local link + vault + mock account without Argon2 (test shortcut).
async fn seed_linked_device(
    env: &TempEnv,
    vault: &Arc<dyn SecretVault>,
    mock: &MockCloud,
    user_id: &str,
    email: &str,
    master: &MasterKey,
    session_expires_at_ms: i64,
) -> CloudSession {
    mock.seed_account(user_id, master.account_salt(), key_check_for(master, user_id));
    let session = mock.issue_session(user_id, email, session_expires_at_ms);
    session::store_master_key(vault.as_ref(), master).unwrap();
    session::store_session(vault.as_ref(), &session).unwrap();
    let transport = SupabaseTransport::new(&mock.url, "publishable-test-key").unwrap();
    let mut log = MealLog::open(&env.db).unwrap();
    let mut engine = SyncEngine::new(
        &mut log,
        &env.photos,
        &transport,
        master,
        user_id,
    );
    engine.link_account(&session.access_token, &consent()).await.unwrap();
    session
}

fn local_meal(date: &str, kcal: f64) -> Meal {
    Meal {
        id: None,
        date: date.to_string(),
        eaten_at_unix: 1_700_000_000,
        items: vec![FoodItem {
            name: "Arroz".into(),
            grams: 100.0,
            nutrients: Nutrients {
                kcal,
                protein_g: 2.0,
                carbs_g: 28.0,
                fat_g: 0.3,
            },
            unit: PortionUnit::G,
            source: None,
        }],
    }
}

fn remote_measurement_record(
    master: &MasterKey,
    user_id: &str,
    date: &str,
    weight_kg: f64,
    edited_at_ms: i64,
) -> RemoteRecord {
    let measurement = Measurement {
        date: date.to_string(),
        weight_kg,
        waist_cm: None,
        neck_cm: None,
        hip_cm: None,
    };
    let canonical = canonicalize_payload(
        RecordKind::Measurement,
        date,
        serde_json::to_value(&measurement).unwrap(),
    )
    .unwrap();
    let record_id = master.record_id_key().record_id("measurement", date);
    let payload = encrypt_canonical(&master.data_key(), user_id, &canonical, &record_id).unwrap();
    RemoteRecord {
        record_id,
        seq: 0,
        edited_at_ms,
        device_id: "remote-device".into(),
        deleted: false,
        schema_version: RECORD_SCHEMA_VERSION,
        payload: Some(payload),
    }
}

fn remote_meal_record(
    master: &MasterKey,
    user_id: &str,
    date: &str,
    kcal: f64,
    edited_at_ms: i64,
) -> RemoteRecord {
    let backup_id = "remote-meal-backup-id";
    let meal = BackupMeal {
        id: backup_id.to_string(),
        date: date.to_string(),
        eaten_at_unix: 1_700_000_100,
        items: vec![FoodItem {
            name: "Cena remota".into(),
            grams: 200.0,
            nutrients: Nutrients {
                kcal,
                protein_g: 20.0,
                carbs_g: 30.0,
                fat_g: 10.0,
            },
            unit: PortionUnit::G,
            source: None,
        }],
        photo: None,
    };
    let canonical = canonicalize_payload(
        RecordKind::Meal,
        backup_id,
        serde_json::to_value(&meal).unwrap(),
    )
    .unwrap();
    let record_id = master.record_id_key().record_id("meal", backup_id);
    let payload = encrypt_canonical(&master.data_key(), user_id, &canonical, &record_id).unwrap();
    RemoteRecord {
        record_id,
        seq: 0,
        edited_at_ms,
        device_id: "remote-device".into(),
        deleted: false,
        schema_version: RECORD_SCHEMA_VERSION,
        payload: Some(payload),
    }
}


#[tokio::test]
async fn config_unavailable_without_env_has_no_network_or_google() {
    assert!(CloudEnv::parse("SOMA_CLOUD_URL=https://example.test\n").is_none());
    let complete = CloudEnv::parse(
        "SOMA_CLOUD_URL=https://example.test\nSOMA_CLOUD_PUBLISHABLE_KEY=k\nSOMA_GOOGLE_WEB_CLIENT_ID=c\n",
    )
    .unwrap();
    let config = super::CloudConfig::from_env(Some(complete)).unwrap();
    assert_eq!(config.url, "https://example.test");
    assert!(super::CloudConfig::from_env(None).is_none());
    assert!(!format!("{config:?}").contains("example.test"));
    assert!(!format!("{config:?}").contains("publishable"));
    assert!(!format!("{config:?}").contains("k"));

    let env = TempEnv::new("unavailable");
    let vault = Arc::new(InMemoryVault::new());
    let google = Arc::new(FakeGoogle::new());
    let notifier = Arc::new(RecordingNotifier::default());
    let mock = MockCloud::new();
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        None,
        google.clone(),
        notifier.clone(),
        1_700_000_000_000,
    ))
    .unwrap();
    let status = service.status();
    assert!(!status.available);
    assert_eq!(status.state, "off");
    let err = service.sign_in(true, true, true).await.unwrap_err();
    assert!(err.contains("no están configuradas"), "{err}");
    assert!(google.calls().is_empty());
    assert!(mock.captures().is_empty());
    service.kick();
    service.sign_out().await.unwrap();
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn worker_that_cannot_start_leaves_a_harmless_service() {
    let env = TempEnv::new("cannot-start");
    let mut config = test_worker_config(
        &env,
        Arc::new(InMemoryVault::new()),
        None,
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_000,
    );
    config.db_path = env.db.join("not-a-directory").join("soma.db");
    assert!(CloudService::start(config).is_err());

    let service = CloudService::disabled();
    assert!(!service.status().available);
    service.kick();
    service.foreground();
    assert!(service.sign_in(true, true, true).await.is_err());
    assert!(service.sync_now().await.is_err());
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn google_rejecting_the_app_is_an_error_and_not_a_silent_cancel() {
    let mock = MockCloud::new();
    let env = TempEnv::new("not-recognized");
    let google = Arc::new(FakeGoogle::new());
    google.script.lock().unwrap().extend([
        Err(GoogleSignInError::NotRecognized),
        Err(GoogleSignInError::Cancelled),
    ]);
    let service = CloudService::start(test_worker_config(
        &env,
        Arc::new(InMemoryVault::new()),
        Some(mock.config()),
        google,
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_000,
    ))
    .unwrap();
    let err = service.sign_in(true, true, true).await.unwrap_err();
    assert!(err.contains("no reconoció esta app"), "{err}");
    let cancelled = service.sign_in(true, true, true).await.unwrap();
    assert_eq!(cancelled.outcome, "cancelled");
    assert!(mock.captures().is_empty());
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn signing_in_again_replaces_an_unfinished_setup() {
    let mock = MockCloud::new();
    let env = TempEnv::new("stale-setup");
    mock.register_id_token("token-again", "user-z", "zoe@example.test");
    let google = Arc::new(FakeGoogle::new());
    google.set_token("token-again");
    let service = CloudService::start(test_worker_config(
        &env,
        Arc::new(InMemoryVault::new()),
        Some(mock.config()),
        google,
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_000,
    ))
    .unwrap();
    let first = service.sign_in(true, true, true).await.unwrap();
    let second = service.sign_in(true, true, true).await.unwrap();
    assert_eq!(second.outcome, "new");
    let old_words = first.words.unwrap();
    let new_words = second.words.unwrap();
    assert_ne!(old_words, new_words);
    // The abandoned phrase can no longer create the account; the new one can.
    let check = second.check.unwrap();
    assert!(service.create(answers_for(&old_words, &check)).await.is_err());
    assert!(mock.requests("create_account").is_empty());
    let status = service.create(answers_for(&new_words, &check)).await.unwrap();
    assert_eq!(status.state, "linked");
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn last_sync_time_survives_a_restart_and_is_cleared_on_sign_out() {
    let mock = MockCloud::new();
    let env = TempEnv::new("last-sync");
    let vault: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let now = 1_700_000_000_000;
    seed_linked_device(
        &env, &vault, &mock, "user-a", "alice@example.test", &synthetic_master(17), now + 3_600_000,
    )
    .await;
    let start = |clock| {
        CloudService::start(test_worker_config(
            &env,
            vault.clone(),
            Some(mock.config()),
            Arc::new(FakeGoogle::new()),
            Arc::new(RecordingNotifier::default()),
            clock,
        ))
        .unwrap()
    };
    let service = start(now);
    assert_eq!(service.sync_now().await.unwrap().last_sync_ms, Some(now));
    service.shutdown().await;

    let service = start(now + 60_000);
    assert_eq!(service.status().last_sync_ms, Some(now));
    let status = service.sign_out().await.unwrap();
    assert_eq!(status.last_sync_ms, None);
    service.shutdown().await;
    let service = start(now + 120_000);
    assert_eq!(service.status().last_sync_ms, None);
    service.shutdown().await;
}

async fn wait_until(timeout: Duration, mut check: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if check() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    check()
}

fn answers_for(words: &[String], check: &[usize]) -> Vec<String> {
    check
        .iter()
        .map(|position| words[*position - 1].clone())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn google_sign_in_new_account_existing_device_and_secrets() {
    let mock = MockCloud::new();
    let env1 = TempEnv::new("new-flow");
    let vault1 = Arc::new(InMemoryVault::new());
    let google1 = Arc::new(FakeGoogle::new());
    let token_a = "id-token-alice";
    mock.register_id_token(token_a, "user-a", "alice@example.test");
    google1.set_token(token_a);
    let notifier1 = Arc::new(RecordingNotifier::default());
    let service1 = CloudService::start(test_worker_config(
        &env1,
        vault1.clone(),
        Some(mock.config()),
        google1.clone(),
        notifier1.clone(),
        1_700_000_000_000,
    ))
    .unwrap();

    let err = service1.sign_in(true, false, true).await.unwrap_err();
    assert!(err.contains("tres casillas"), "{err}");
    assert!(google1.calls().is_empty());
    assert!(mock.captures().is_empty());
    assert_eq!(vault_entry_count(vault1.as_ref()), 0);

    let first = service1.sign_in(true, true, true).await.unwrap();
    assert_eq!(first.outcome, "new");
    let words1 = first.words.clone().unwrap();
    let check1 = first.check.clone().unwrap();
    assert_eq!(words1.len(), 24);
    assert_eq!(check1.len(), 3);
    let mut unique = check1.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 3);
    assert!(check1.iter().all(|p| (1..=24).contains(p)));
    assert_eq!(vault_entry_count(vault1.as_ref()), 0, "nothing stored before activation");
    let token_requests = mock.requests("token_id");
    assert_eq!(token_requests.len(), 1);
    let raw_nonce1 = token_requests[0].body["nonce"].as_str().unwrap().to_string();
    assert_eq!(raw_nonce1.len(), 64);
    assert_eq!(token_requests[0].method, "POST");
    assert!(token_requests[0].path.contains("/auth/v1/token?grant_type=id_token"));
    assert_eq!(token_requests[0].body["provider"], "google");
    assert_eq!(token_requests[0].body["id_token"], token_a);
    assert_eq!(
        token_requests[0].headers.get("apikey").map(String::as_str),
        Some("publishable-test-key")
    );
    let google_calls = google1.calls();
    assert_eq!(google_calls.len(), 1);
    assert_eq!(google_calls[0].0, "web-client.apps.googleusercontent.com");
    assert_eq!(google_calls[0].1, sha256_hex(raw_nonce1.as_bytes()));
    assert_ne!(google_calls[0].1, raw_nonce1);

    let cancelled_state = service1.cancel_setup().await.unwrap();
    assert_eq!(cancelled_state.state, "off");
    let err = service1
        .create(vec!["x".into(), "y".into(), "z".into()])
        .await
        .unwrap_err();
    assert!(err.contains("frase pendiente"), "{err}");
    let second = service1.sign_in(true, true, true).await.unwrap();
    assert_eq!(second.outcome, "new");
    let words2 = second.words.clone().unwrap();
    let check2 = second.check.clone().unwrap();
    let token_requests = mock.requests("token_id");
    assert_eq!(token_requests.len(), 2);
    let raw_nonce2 = token_requests[1].body["nonce"].as_str().unwrap().to_string();
    assert_ne!(raw_nonce1, raw_nonce2);
    let calls = google1.calls();
    assert_eq!(calls[1].1, sha256_hex(raw_nonce2.as_bytes()));

    let err = service1
        .create(vec!["wrong".into(), "wrong".into(), "wrong".into()])
        .await
        .unwrap_err();
    assert!(err.contains("no coinciden"), "{err}");
    assert!(mock.requests("create_account").is_empty());
    assert_eq!(vault_entry_count(vault1.as_ref()), 0);

    mock.clear_captures();
    let status = service1
        .create(answers_for(&words2, &check2))
        .await
        .unwrap();
    assert_eq!(status.state, "linked");
    assert_eq!(status.email.as_deref(), Some("alice@example.test"));
    assert!(status.last_sync_ms.is_some());
    assert_eq!(vault_entry_count(vault1.as_ref()), 2);
    let create_requests = mock.requests("create_account");
    assert_eq!(create_requests.len(), 1);
    assert_eq!(create_requests[0].body["p_adult_confirmed"], true);
    assert!(
        create_requests[0]
            .body
            .get("p_consent_version")
            .and_then(Value::as_str)
            .is_some_and(|v| !v.is_empty())
    );
    assert!(
        create_requests[0]
            .headers
            .get("authorization")
            .is_some_and(|v| v.starts_with("Bearer "))
    );
    let stored_session = session::load_session(vault1.as_ref()).unwrap().unwrap();
    let stored_key = session::load_master_key(vault1.as_ref()).unwrap().unwrap();
    assert_eq!(stored_session.user_id, "user-a");
    assert!(!stored_session.access_token.is_empty());
    assert!(!stored_session.refresh_token.is_empty());
    assert_eq!(stored_key.account_salt(), mock.account("user-a").unwrap().0);

    let err = service1
        .create(answers_for(&words2, &check2))
        .await
        .unwrap_err();
    assert!(err.contains("frase pendiente"), "{err}");
    assert_eq!(mock.requests("create_account").len(), 1);

    let phrase = words2.join(" ");
    let key_entry = vault1.get(session::MASTER_KEY_ENTRY).unwrap();
    let raw_db_secrets = [
        stored_session.access_token.as_str(),
        stored_session.refresh_token.as_str(),
        phrase.as_str(),
        key_entry.as_str(),
    ];
    for leaked in raw_db_secrets {
        assert!(!env1.contains_bytes(leaked.as_bytes()), "stored in SQLite");
    }
    for window in words2.windows(3) {
        let run = window.join(" ");
        assert!(!env1.contains_bytes(run.as_bytes()), "phrase run stored");
    }
    let debug_session = format!("{stored_session:?}");
    assert!(!debug_session.contains(&stored_session.access_token));
    assert!(!debug_session.contains(&stored_session.refresh_token));
    let debug_status = format!("{status:?}");
    assert!(!debug_status.contains(&stored_session.access_token));

    let date1 = "2026-03-01";
    {
        let mut log = MealLog::open(&env1.db).unwrap();
        log.add_meal(&local_meal(date1, 300.0)).unwrap();
    }
    service1.sync_now().await.unwrap();

    let env2 = TempEnv::new("existing-flow");
    {
        let mut log = MealLog::open(&env2.db).unwrap();
        log.add_meal(&local_meal("2026-03-02", 450.0)).unwrap();
    }
    let vault2 = Arc::new(InMemoryVault::new());
    let google2 = Arc::new(FakeGoogle::new());
    google2.set_token(token_a);
    let service2 = CloudService::start(test_worker_config(
        &env2,
        vault2.clone(),
        Some(mock.config()),
        google2,
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_500,
    ))
    .unwrap();
    mock.clear_captures();
    let existing = service2.sign_in(true, true, true).await.unwrap();
    assert_eq!(existing.outcome, "existing");
    assert!(existing.words.is_none());
    assert!(existing.check.is_none());
    assert_eq!(vault_entry_count(vault2.as_ref()), 0);
    assert_eq!(mock.requests("create_account").len(), 0);

    let err = service2.enter("not a valid phrase".into()).await.unwrap_err();
    assert!(err.contains("24 palabras") || err.contains("válida"), "{err}");
    assert_eq!(vault_entry_count(vault2.as_ref()), 0);
    assert!(!err.contains(&phrase));

    let linked = service2.enter(phrase.clone()).await.unwrap();
    assert_eq!(linked.state, "linked");
    assert_eq!(vault_entry_count(vault2.as_ref()), 2);
    assert_eq!(mock.requests("create_account").len(), 0);
    {
        let log = MealLog::open(&env2.db).unwrap();
        assert_eq!(log.meals_on(date1).unwrap().len(), 1);
        assert_eq!(log.meals_on("2026-03-02").unwrap().len(), 1);
    }
    assert!(!env2.contains_bytes(phrase.as_bytes()));
    assert!(!env2.contains_bytes(stored_session.access_token.as_bytes()));

    service2.shutdown().await;
    service1.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn google_errors_cancelled_and_rejected_token_never_leak() {
    let mock = MockCloud::new();
    let env = TempEnv::new("google-errors");
    let vault = Arc::new(InMemoryVault::new());
    let google = Arc::new(FakeGoogle::new());
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        google.clone(),
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_000,
    ))
    .unwrap();

    google.push_result(Err(GoogleSignInError::Cancelled));
    let cancelled = service.sign_in(true, true, true).await.unwrap();
    assert_eq!(cancelled.outcome, "cancelled");
    assert!(mock.captures().is_empty());
    assert_eq!(vault_entry_count(vault.as_ref()), 0);

    google.push_result(Err(GoogleSignInError::NoAccount));
    let err = service.sign_in(true, true, true).await.unwrap_err();
    assert!(err.contains("Play Services") || err.contains("cuenta de Google"));
    assert!(mock.captures().is_empty());

    google.push_result(Err(GoogleSignInError::NoNetwork));
    let err = service.sign_in(true, true, true).await.unwrap_err();
    assert!(err.contains("conexión"));
    assert!(mock.captures().is_empty());

    mock.register_id_token("raw-id-token-xyz", "user-x", "x@example.test");
    google.set_token("raw-id-token-xyz");
    mock.push_fault("token_id", Fault::Status(400));
    let err = service.sign_in(true, true, true).await.unwrap_err();
    assert!(err.contains("rechazó") || err.contains("cuenta"));
    assert!(!err.contains("raw-id-token-xyz"));
    assert!(!err.contains("access-"));
    assert_eq!(vault_entry_count(vault.as_ref()), 0);
    assert_eq!(service.status().state, "off");
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rotation_is_persisted_before_network_and_401_refreshes_once() {
    let mock = MockCloud::new();
    let env = TempEnv::new("rotation-flow");
    let fault_vault = Arc::new(InMemoryVault::new());
    let vault: Arc<dyn SecretVault> = fault_vault.clone();
    let master = synthetic_master(11);
    let now = 1_700_000_000_000;
    seed_linked_device(
        &env,
        &vault,
        &mock,
        "user-a",
        "alice@example.test",
        &master,
        now + 3_600_000,
    )
    .await;
    let google = Arc::new(FakeGoogle::new());
    mock.register_id_token("token-a", "user-a", "alice@example.test");
    mock.register_id_token("token-b", "user-b", "bob@example.test");
    google.set_token("token-a");
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        google.clone(),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();

    let near_expiry = mock.issue_session("user-a", "alice@example.test", now + 10_000);
    session::store_session(vault.as_ref(), &near_expiry).unwrap();
    mock.clear_captures();
    fault_vault.set_faults(VaultFaults {
        fail_set: true,
        ..Default::default()
    });
    let err = service.sync_now().await.unwrap_err();
    assert!(err.contains("sesión renovada") || err.contains("bóveda"), "{err}");
    assert_eq!(mock.requests("refresh").len(), 1);
    assert_eq!(mock.requests("pull_records").len(), 0);
    assert_eq!(mock.requests("push_records").len(), 0);
    assert_eq!(service.status().state, "linked");
    let still_old = session::load_session(vault.as_ref()).unwrap().unwrap();
    assert_eq!(still_old.refresh_token, near_expiry.refresh_token);

    fault_vault.set_faults(VaultFaults::default());
    mock.clear_captures();
    let status = service.sync_now().await.unwrap();
    assert_eq!(status.state, "linked");
    assert_eq!(mock.requests("refresh").len(), 0, "staged session reused");
    let new_session = session::load_session(vault.as_ref()).unwrap().unwrap();
    assert_ne!(new_session.refresh_token, near_expiry.refresh_token);
    assert_ne!(new_session.access_token, near_expiry.access_token);
    let pulls = mock.requests("pull_records");
    assert!(!pulls.is_empty());
    let expected_auth = format!("Bearer {}", new_session.access_token);
    assert_eq!(
        pulls.last().unwrap().headers.get("authorization").map(String::as_str),
        Some(expected_auth.as_str())
    );

    let far_expiry = mock.issue_session("user-a", "alice@example.test", now + 3_600_000);
    session::store_session(vault.as_ref(), &far_expiry).unwrap();
    mock.clear_captures();
    mock.push_fault("pull_records", Fault::Unauthorized);
    let status = service.sync_now().await.unwrap();
    assert_eq!(status.state, "linked");
    assert_eq!(mock.requests("refresh").len(), 1);
    assert_eq!(mock.requests("pull_records").len(), 2);
    let refreshed = session::load_session(vault.as_ref()).unwrap().unwrap();
    assert_ne!(refreshed.access_token, far_expiry.access_token);
    let expected_auth = format!("Bearer {}", refreshed.access_token);
    assert_eq!(
        mock.requests("pull_records").last().unwrap().headers.get("authorization").map(String::as_str),
        Some(expected_auth.as_str())
    );

    {
        let mut meal_log = MealLog::open(&env.db).unwrap();
        meal_log.add_meal(&local_meal("2026-04-01", 200.0)).unwrap();
    }
    let rejected = CloudSession {
        access_token: "expired-access".into(),
        refresh_token: "invalid-refresh".into(),
        expires_at_ms: now + 1000,
        user_id: "user-a".into(),
        email: "alice@example.test".into(),
        signed_out: false,
    };
    session::store_session(vault.as_ref(), &rejected).unwrap();
    mock.clear_captures();
    let err = service.sync_now().await.unwrap_err();
    assert!(err.contains("sesión caducó"), "{err}");
    assert!(!err.contains("invalid-refresh"));
    let status = service.status();
    assert_eq!(status.state, "signed_out");
    assert_eq!(status.email.as_deref(), Some("alice@example.test"));
    assert!(session::load_master_key(vault.as_ref()).unwrap().is_some());
    assert_eq!(
        linked_account(&MealLog::open(&env.db).unwrap()).unwrap().as_deref(),
        Some("user-a")
    );
    assert_eq!(
        MealLog::open(&env.db).unwrap().meals_on("2026-04-01").unwrap().len(),
        1
    );

    mock.clear_captures();
    let resumed = service.sign_in(true, true, true).await.unwrap();
    assert_eq!(resumed.outcome, "linked");
    assert!(resumed.words.is_none());
    assert_eq!(service.status().state, "linked");
    let active = session::load_session(vault.as_ref()).unwrap().unwrap();
    assert!(!active.signed_out);
    assert!(!active.access_token.is_empty());

    session::store_session(vault.as_ref(), &rejected).unwrap();
    let err = service.sync_now().await.unwrap_err();
    assert!(err.contains("sesión caducó"));
    let raw_session_before = vault.get(session::SESSION_ENTRY).unwrap().as_str().to_string();
    let raw_key_before = vault.get(session::MASTER_KEY_ENTRY).unwrap().as_str().to_string();
    google.set_token("token-b");
    let err = service.sign_in(true, true, true).await.unwrap_err();
    assert!(err.contains("no coincide"), "{err}");
    assert_eq!(
        vault.get(session::SESSION_ENTRY).unwrap().as_str(),
        raw_session_before.as_str()
    );
    assert_eq!(
        vault.get(session::MASTER_KEY_ENTRY).unwrap().as_str(),
        raw_key_before.as_str()
    );
    assert_eq!(
        linked_account(&MealLog::open(&env.db).unwrap()).unwrap().as_deref(),
        Some("user-a")
    );
    assert!(mock.account("user-b").is_none());
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn network_and_server_pause_do_not_sign_out() {
    let mock = MockCloud::new();
    let env = TempEnv::new("paused-flow");
    let vault: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let master = synthetic_master(21);
    let now = 1_700_000_000_000;
    seed_linked_device(
        &env,
        &vault,
        &mock,
        "user-a",
        "alice@example.test",
        &master,
        now + 3_600_000,
    )
    .await;
    let google = Arc::new(FakeGoogle::new());
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        google,
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    {
        let mut log = MealLog::open(&env.db).unwrap();
        log.add_meal(&local_meal("2026-04-02", 250.0)).unwrap();
    }

    let near = mock.issue_session("user-a", "alice@example.test", now + 5_000);
    session::store_session(vault.as_ref(), &near).unwrap();
    mock.clear_captures();
    mock.push_fault("refresh", Fault::Drop);
    let err = service.sync_now().await.unwrap_err();
    assert!(err.contains("conexión") || err.contains("cuentas"), "{err}");
    assert_eq!(service.status().state, "linked");
    let kept = session::load_session(vault.as_ref()).unwrap().unwrap();
    assert!(!kept.signed_out);
    assert_eq!(kept.refresh_token, near.refresh_token);

    mock.clear_captures();
    mock.push_fault("refresh", Fault::Status(503));
    let err = service.sync_now().await.unwrap_err();
    assert!(err.contains("no está disponible"), "{err}");
    assert_eq!(service.status().state, "linked");
    assert!(!session::load_session(vault.as_ref()).unwrap().unwrap().signed_out);

    let far = mock.issue_session("user-a", "alice@example.test", now + 3_600_000);
    session::store_session(vault.as_ref(), &far).unwrap();
    mock.clear_captures();
    mock.set_rpc_down(Some(540));
    let err = service.sync_now().await.unwrap_err();
    assert!(err.contains("no está disponible"), "{err}");
    let status = service.status();
    assert_eq!(status.state, "linked");
    assert!(status.error.is_some());
    assert!(session::load_master_key(vault.as_ref()).unwrap().is_some());
    assert_eq!(
        MealLog::open(&env.db).unwrap().meals_on("2026-04-02").unwrap().len(),
        1
    );

    mock.set_rpc_down(None);
    let ok = service.sync_now().await.unwrap();
    assert_eq!(ok.state, "linked");
    assert!(ok.error.is_none());
    service.shutdown().await;
}

fn push_tombstone(mock: &MockCloud, user_id: &str, record_id: &str, edited_at_ms: i64) {
    let mut state = mock.state.lock().unwrap();
    let account = state.accounts.get_mut(user_id).unwrap();
    account.last_seq += 1;
    let seq = account.last_seq;
    account.records.push(RemoteRecord {
        record_id: record_id.to_string(),
        seq,
        edited_at_ms,
        device_id: "remote-device".into(),
        deleted: true,
        schema_version: RECORD_SCHEMA_VERSION,
        payload: None,
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_records_apply_widget_event_and_no_echo_or_tombstone_revive() {
    let mock = MockCloud::new();
    let env = TempEnv::new("remote-apply");
    let vault: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let master = synthetic_master(31);
    let now = 1_700_000_000_000;
    seed_linked_device(
        &env,
        &vault,
        &mock,
        "user-a",
        "alice@example.test",
        &master,
        now + 3_600_000,
    )
    .await;
    let today = crate::widget::current_local_ymd().unwrap();
    let remote_meal = remote_meal_record(&master, "user-a", &today, 500.0, now - 5_000);
    assert!(!remote_meal.payload.as_ref().unwrap().contains("Cena remota"));
    let remote_meal_id = remote_meal.record_id.clone();
    mock.push_remote("user-a", remote_meal);
    let remote_measure = remote_measurement_record(&master, "user-a", &today, 70.5, now - 4_000);
    mock.push_remote("user-a", remote_measure);

    let notifier = Arc::new(RecordingNotifier::default());
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        notifier.clone(),
        now,
    ))
    .unwrap();
    mock.clear_captures();
    notifier.clear();
    let status = service.sync_now().await.unwrap();
    assert_eq!(status.state, "linked");
    assert_eq!(status.skipped, 0);
    assert_eq!(status.last_sync_ms, Some(now));
    assert!(notifier.events().iter().any(|changed| *changed));
    {
        let log = MealLog::open(&env.db).unwrap();
        let meals = log.meals_on(&today).unwrap();
        assert_eq!(meals.len(), 1);
        assert_eq!(meals[0].items[0].name, "Cena remota");
        let measurements = log.list_measurements().unwrap();
        assert_eq!(measurements.len(), 1);
        assert_eq!(measurements[0].weight_kg, 70.5);
    }
    let widget_path = env.data.join(crate::widget::WIDGET_FILE_NAME);
    let widget: Value = serde_json::from_slice(&std::fs::read(&widget_path).unwrap()).unwrap();
    assert_eq!(widget["consumed_kcal"], 500);
    assert_eq!(mock.requests("push_records").len(), 0, "no echo of pulled data");

    // Retrying the same sync is harmless and produces no data_changed event.
    mock.clear_captures();
    notifier.clear();
    service.sync_now().await.unwrap();
    assert_eq!(mock.requests("push_records").len(), 0);
    assert!(!notifier.events().iter().any(|changed| *changed));
    {
        let log = MealLog::open(&env.db).unwrap();
        assert_eq!(log.meals_on(&today).unwrap().len(), 1);
    }

    // A remote tombstone deletes the local meal and refreshes widget/event.
    push_tombstone(&mock, "user-a", &remote_meal_id, now + 1_000);
    mock.clear_captures();
    notifier.clear();
    service.sync_now().await.unwrap();
    assert!(notifier.events().iter().any(|changed| *changed));
    {
        let log = MealLog::open(&env.db).unwrap();
        assert!(log.meals_on(&today).unwrap().is_empty());
    }
    let widget: Value = serde_json::from_slice(&std::fs::read(&widget_path).unwrap()).unwrap();
    assert_eq!(widget["consumed_kcal"], 0);
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sign_out_waits_for_running_sync_and_keeps_local_data() {
    let mock = MockCloud::new();
    let env = TempEnv::new("signout-flow");
    let vault: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let master = synthetic_master(41);
    let now = 1_700_000_000_000;
    let seeded = seed_linked_device(
        &env,
        &vault,
        &mock,
        "user-a",
        "alice@example.test",
        &master,
        now + 3_600_000,
    )
    .await;
    {
        let mut log = MealLog::open(&env.db).unwrap();
        log.add_meal(&local_meal("2026-05-01", 420.0)).unwrap();
    }
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    mock.set_delay("pull_records", 200);
    mock.clear_captures();
    let syncing = {
        let service = service.clone();
        tokio::spawn(async move { service.sync_now().await })
    };
    tokio::time::sleep(Duration::from_millis(40)).await;
    let status = service.sign_out().await.unwrap();
    assert_eq!(status.state, "off");
    let _ = syncing.await.unwrap();
    assert_eq!(vault_entry_count(vault.as_ref()), 0);
    assert_eq!(linked_account(&MealLog::open(&env.db).unwrap()).unwrap(), None);
    {
        let log = MealLog::open(&env.db).unwrap();
        assert_eq!(log.meals_on("2026-05-01").unwrap().len(), 1);
    }
    let captures = mock.captures();
    let logout_index = captures
        .iter()
        .position(|c| c.route == "logout")
        .expect("logout request");
    let logout = &captures[logout_index];
    // Only this phone: the default scope would sign out every phone.
    assert_eq!(logout.path, "/auth/v1/logout?scope=local");
    assert_eq!(
        logout.headers.get("authorization").map(String::as_str),
        Some(format!("Bearer {}", seeded.access_token).as_str())
    );
    assert!(
        captures[..logout_index]
            .iter()
            .all(|c| c.route != "push_records" || c.headers.get("authorization").map(String::as_str) == Some(format!("Bearer {}", seeded.access_token).as_str()))
    );
    // A second tap is harmless and does not revoke again.
    let status = service.sign_out().await.unwrap();
    assert_eq!(status.state, "off");
    assert_eq!(mock.requests("logout").len(), 1);
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delete_account_failures_keep_link_but_success_keeps_local_data() {
    let mock = MockCloud::new();
    let env = TempEnv::new("delete-flow");
    let vault: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let master = synthetic_master(51);
    let now = 1_700_000_000_000;
    seed_linked_device(
        &env,
        &vault,
        &mock,
        "user-a",
        "alice@example.test",
        &master,
        now + 3_600_000,
    )
    .await;
    {
        let mut log = MealLog::open(&env.db).unwrap();
        log.add_meal(&local_meal("2026-05-02", 410.0)).unwrap();
    }
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    mock.clear_captures();

    mock.push_fault("delete_account", Fault::Status(500));
    let err = service.delete_account().await.unwrap_err();
    assert!(err.contains("nube") || err.contains("disponible"), "{err}");
    assert_eq!(service.status().state, "linked");
    assert_eq!(vault_entry_count(vault.as_ref()), 2);
    assert_eq!(
        linked_account(&MealLog::open(&env.db).unwrap()).unwrap().as_deref(),
        Some("user-a")
    );
    assert!(mock.account("user-a").is_some());

    mock.drop_next_delete_response();
    let err = service.delete_account().await.unwrap_err();
    assert!(err.contains("nube") || err.contains("conexión"), "{err}");
    assert_eq!(service.status().state, "linked");
    assert_eq!(vault_entry_count(vault.as_ref()), 2);
    assert_eq!(
        linked_account(&MealLog::open(&env.db).unwrap()).unwrap().as_deref(),
        Some("user-a")
    );

    let status = service.delete_account().await.unwrap();
    assert_eq!(status.state, "off");
    assert_eq!(vault_entry_count(vault.as_ref()), 0);
    assert_eq!(linked_account(&MealLog::open(&env.db).unwrap()).unwrap(), None);
    {
        let log = MealLog::open(&env.db).unwrap();
        assert_eq!(log.meals_on("2026-05-02").unwrap().len(), 1);
    }
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delete_account_mid_existing_phrase_and_running_sync() {
    let mock = MockCloud::new();
    let env = TempEnv::new("delete-pending");
    let vault = Arc::new(InMemoryVault::new());
    let master = synthetic_master(61);
    mock.seed_account("user-a", master.account_salt(), key_check_for(&master, "user-a"));
    {
        let mut log = MealLog::open(&env.db).unwrap();
        log.add_meal(&local_meal("2026-05-03", 300.0)).unwrap();
    }
    let google = Arc::new(FakeGoogle::new());
    mock.register_id_token("token-a", "user-a", "alice@example.test");
    google.set_token("token-a");
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        google,
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_000,
    ))
    .unwrap();
    let outcome = service.sign_in(true, true, true).await.unwrap();
    assert_eq!(outcome.outcome, "existing");
    let status = service.delete_account().await.unwrap();
    assert_eq!(status.state, "off");
    assert_eq!(vault_entry_count(vault.as_ref()), 0);
    assert!(mock.account("user-a").is_none());
    assert_eq!(
        MealLog::open(&env.db).unwrap().meals_on("2026-05-03").unwrap().len(),
        1
    );
    let err = service.delete_account().await.unwrap_err();
    assert!(err.contains("No hay una cuenta vinculada"));
    service.shutdown().await;

    // Delete while a sync is running waits for it, then deletes.
    let mock2 = MockCloud::new();
    let env2 = TempEnv::new("delete-running");
    let vault2: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let master2 = synthetic_master(62);
    seed_linked_device(
        &env2,
        &vault2,
        &mock2,
        "user-b",
        "bob@example.test",
        &master2,
        1_700_003_600_000,
    )
    .await;
    let service2 = CloudService::start(test_worker_config(
        &env2,
        vault2.clone(),
        Some(mock2.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_000,
    ))
    .unwrap();
    mock2.set_delay("pull_records", 180);
    mock2.clear_captures();
    let syncing = {
        let service = service2.clone();
        tokio::spawn(async move { service.sync_now().await })
    };
    tokio::time::sleep(Duration::from_millis(30)).await;
    let status = service2.delete_account().await.unwrap();
    assert_eq!(status.state, "off");
    let _ = syncing.await.unwrap();
    assert_eq!(vault_entry_count(vault2.as_ref()), 0);
    assert_eq!(linked_account(&MealLog::open(&env2.db).unwrap()).unwrap(), None);
    assert!(mock2.account("user-b").is_none());
    let captures = mock2.captures();
    let delete_index = captures
        .iter()
        .position(|c| c.route == "delete_account")
        .unwrap();
    let last_pull = captures
        .iter()
        .rposition(|c| c.route == "pull_records")
        .unwrap();
    assert!(last_pull < delete_index, "delete waited for the running sync");
    service2.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restored_phone_missing_key_unlinks_but_temporary_vault_does_not() {
    let mock = MockCloud::new();
    let master = synthetic_master(71);
    let now = 1_700_000_000_000;

    // Restored/cloned phone: SQLite link exists, vault has no key.
    let env1 = TempEnv::new("cloned");
    let vault1: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    {
        let mut log = MealLog::open(&env1.db).unwrap();
        log.add_meal(&local_meal("2026-06-01", 330.0)).unwrap();
    }
    seed_linked_device(&env1, &vault1, &mock, "user-a", "alice@example.test", &master, now + 3_600_000).await;
    let old_device = sync_meta_value(&MealLog::open(&env1.db).unwrap(), "device_id").unwrap().unwrap();
    assert!(sync_state_count(&MealLog::open(&env1.db).unwrap()).unwrap() > 0);
    session::delete_all(vault1.as_ref()).unwrap();
    mock.clear_captures();
    let service1 = CloudService::start(test_worker_config(
        &env1,
        vault1.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    let status = service1.status_reconciled().await;
    assert_eq!(status.state, "off");
    assert_eq!(linked_account(&MealLog::open(&env1.db).unwrap()).unwrap(), None);
    assert_eq!(sync_state_count(&MealLog::open(&env1.db).unwrap()).unwrap(), 0);
    assert_eq!(sync_meta_value(&MealLog::open(&env1.db).unwrap(), "device_id").unwrap(), None);
    assert_eq!(MealLog::open(&env1.db).unwrap().meals_on("2026-06-01").unwrap().len(), 1);
    assert!(mock.captures().is_empty());
    let transport = SupabaseTransport::new(&mock.url, "publishable-test-key").unwrap();
    let mut log = MealLog::open(&env1.db).unwrap();
    let new_device = SyncEngine::new(&mut log, &env1.photos, &transport, &master, "user-a")
        .device_id()
        .unwrap();
    assert_ne!(new_device, old_device);
    service1.shutdown().await;

    // Temporary vault failure must not unlink.
    let env2 = TempEnv::new("vault-temp");
    let fault_vault = Arc::new(InMemoryVault::new());
    let vault2: Arc<dyn SecretVault> = fault_vault.clone();
    seed_linked_device(&env2, &vault2, &mock, "user-b", "bob@example.test", &master, now + 3_600_000).await;
    {
        let mut log = MealLog::open(&env2.db).unwrap();
        log.add_meal(&local_meal("2026-06-02", 340.0)).unwrap();
    }
    let old_device2 = sync_meta_value(&MealLog::open(&env2.db).unwrap(), "device_id").unwrap().unwrap();
    fault_vault.set_faults(VaultFaults {
        unavailable: true,
        ..Default::default()
    });
    mock.clear_captures();
    let service2 = CloudService::start(test_worker_config(
        &env2,
        vault2.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    let status = service2.status_reconciled().await;
    assert!(
        status
            .error
            .as_deref()
            .is_some_and(|e| e.contains("bóveda") || e.contains("clave")),
        "{status:?}"
    );
    assert_eq!(linked_account(&MealLog::open(&env2.db).unwrap()).unwrap().as_deref(), Some("user-b"));
    assert_eq!(
        sync_meta_value(&MealLog::open(&env2.db).unwrap(), "device_id").unwrap().as_deref(),
        Some(old_device2.as_str())
    );
    assert_eq!(MealLog::open(&env2.db).unwrap().meals_on("2026-06-02").unwrap().len(), 1);
    assert!(mock.captures().is_empty());
    fault_vault.set_faults(VaultFaults::default());
    let status = service2.status_reconciled().await;
    assert_eq!(status.state, "linked");
    service2.sync_now().await.unwrap();
    assert_eq!(MealLog::open(&env2.db).unwrap().meals_on("2026-06-02").unwrap().len(), 1);
    service2.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn orphan_vault_entries_and_account_mismatch_never_mix() {
    let mock = MockCloud::new();
    let now = 1_700_000_000_000;
    let master = synthetic_master(81);

    // Orphan vault entries with no local link are discarded.
    let env1 = TempEnv::new("orphan-vault");
    {
        let mut log = MealLog::open(&env1.db).unwrap();
        log.add_meal(&local_meal("2026-06-03", 310.0)).unwrap();
    }
    let vault1 = Arc::new(InMemoryVault::new());
    let orphan_session = mock.issue_session("user-a", "alice@example.test", now + 3_600_000);
    session::store_master_key(vault1.as_ref(), &master).unwrap();
    session::store_session(vault1.as_ref(), &orphan_session).unwrap();
    assert_eq!(vault_entry_count(vault1.as_ref()), 2);
    mock.clear_captures();
    let service1 = CloudService::start(test_worker_config(
        &env1,
        vault1.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    let status = service1.status_reconciled().await;
    assert_eq!(status.state, "off");
    assert_eq!(vault_entry_count(vault1.as_ref()), 0);
    assert_eq!(MealLog::open(&env1.db).unwrap().meals_on("2026-06-03").unwrap().len(), 1);
    assert!(mock.captures().is_empty());
    service1.shutdown().await;

    // A vault session for another account than the SQLite link is never mixed.
    let env2 = TempEnv::new("mismatch");
    let vault2: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    seed_linked_device(&env2, &vault2, &mock, "user-a", "alice@example.test", &master, now + 3_600_000).await;
    {
        let mut log = MealLog::open(&env2.db).unwrap();
        log.add_meal(&local_meal("2026-06-04", 320.0)).unwrap();
    }
    let wrong_session = mock.issue_session("user-b", "bob@example.test", now + 3_600_000);
    session::store_session(vault2.as_ref(), &wrong_session).unwrap();
    mock.clear_captures();
    let service2 = CloudService::start(test_worker_config(
        &env2,
        vault2.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    let status = service2.status_reconciled().await;
    assert_eq!(status.state, "off");
    assert!(status.error.as_deref().is_some_and(|e| e.contains("no coincide")), "{status:?}");
    assert_eq!(vault_entry_count(vault2.as_ref()), 0);
    assert_eq!(linked_account(&MealLog::open(&env2.db).unwrap()).unwrap(), None);
    assert_eq!(MealLog::open(&env2.db).unwrap().meals_on("2026-06-04").unwrap().len(), 1);
    assert!(mock.captures().is_empty());
    service2.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn partial_activation_stays_linked_with_warning_and_retries() {
    let mock = MockCloud::new();
    let env = TempEnv::new("partial-activation");
    let vault = Arc::new(InMemoryVault::new());
    let token = "token-partial";
    mock.register_id_token(token, "user-c", "carol@example.test");
    let google = Arc::new(FakeGoogle::new());
    google.set_token(token);
    let notifier = Arc::new(RecordingNotifier::default());
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        google,
        notifier,
        1_700_000_000_000,
    ))
    .unwrap();
    {
        let mut log = MealLog::open(&env.db).unwrap();
        log.add_meal(&local_meal("2026-06-05", 250.0)).unwrap();
    }
    let sign_in = service.sign_in(true, true, true).await.unwrap();
    let words = sign_in.words.clone().unwrap();
    let check = sign_in.check.clone().unwrap();
    mock.clear_captures();
    mock.push_fault("pull_records", Fault::Status(500));
    let status = service.create(answers_for(&words, &check)).await.unwrap();
    assert_eq!(status.state, "linked");
    assert!(status.error.as_deref().is_some_and(|e| e.contains("sincronizaci")), "{status:?}");
    assert_eq!(mock.requests("create_account").len(), 1);
    assert_eq!(vault_entry_count(vault.as_ref()), 2);
    assert_eq!(
        linked_account(&MealLog::open(&env.db).unwrap()).unwrap().as_deref(),
        Some("user-c")
    );
    let err = service.create(answers_for(&words, &check)).await.unwrap_err();
    assert!(err.contains("frase pendiente"), "{err}");

    let ok = service.sync_now().await.unwrap();
    assert_eq!(ok.state, "linked");
    assert!(ok.error.is_none());
    assert_eq!(mock.requests("create_account").len(), 1);
    assert_eq!(MealLog::open(&env.db).unwrap().meals_on("2026-06-05").unwrap().len(), 1);
    let phrase = words.join(" ");
    let stored_session = session::load_session(vault.as_ref()).unwrap().unwrap();
    assert!(!env.contains_bytes(phrase.as_bytes()));
    assert!(!env.contains_bytes(stored_session.access_token.as_bytes()));
    assert!(!env.contains_bytes(stored_session.refresh_token.as_bytes()));
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vault_write_failure_prevents_server_account_creation() {
    let mock = MockCloud::new();
    let env = TempEnv::new("vault-fail-create");
    let fault_vault = Arc::new(InMemoryVault::new());
    let vault: Arc<dyn SecretVault> = fault_vault.clone();
    let token = "token-vault-fail";
    mock.register_id_token(token, "user-d", "dave@example.test");
    let google = Arc::new(FakeGoogle::new());
    google.set_token(token);
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        google,
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_000,
    ))
    .unwrap();
    let sign_in = service.sign_in(true, true, true).await.unwrap();
    let words = sign_in.words.clone().unwrap();
    let check = sign_in.check.clone().unwrap();
    mock.clear_captures();
    fault_vault.set_faults(VaultFaults {
        fail_set: true,
        ..Default::default()
    });
    let err = service.create(answers_for(&words, &check)).await.unwrap_err();
    assert!(err.contains("guardar") || err.contains("bóveda"), "{err}");
    assert!(!err.contains(&words.join(" ")));
    assert!(mock.requests("create_account").is_empty());
    assert_eq!(vault_entry_count(vault.as_ref()), 0);
    assert_eq!(linked_account(&MealLog::open(&env.db).unwrap()).unwrap(), None);
    assert_eq!(service.status().state, "off");
    assert!(!env.contains_bytes(words.join(" ").as_bytes()));
    fault_vault.set_faults(VaultFaults::default());
    let cancelled = service.cancel_setup().await.unwrap();
    assert_eq!(cancelled.state, "off");
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_account_region_rejection_leaves_no_local_session_or_pending() {
    let mock = MockCloud::new();
    let env = TempEnv::new("region-create");
    let vault = Arc::new(InMemoryVault::new());
    let token = "token-region";
    mock.register_id_token(token, "user-region", "region@example.test");
    let google = Arc::new(FakeGoogle::new());
    google.set_token(token);
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        google,
        Arc::new(RecordingNotifier::default()),
        1_700_000_000_000,
    ))
    .unwrap();
    let sign_in = service.sign_in(true, true, true).await.unwrap();
    assert_eq!(sign_in.outcome, "new");
    let words = sign_in.words.clone().unwrap();
    let check = sign_in.check.clone().unwrap();
    mock.clear_captures();
    mock.push_fault("create_account", Fault::Region);
    let err = service.create(answers_for(&words, &check)).await.unwrap_err();
    assert_eq!(err, "sôma solo está disponible en Colombia por ahora.");
    assert!(!err.contains("region@example.test"));
    assert_eq!(vault_entry_count(vault.as_ref()), 0);
    assert_eq!(service.status().state, "off");
    assert_eq!(
        linked_account(&MealLog::open(&env.db).unwrap()).unwrap(),
        None
    );
    assert_eq!(mock.requests("create_account").len(), 1);
    // The rejected pending session was cleared from memory too.
    let retry = service.create(answers_for(&words, &check)).await.unwrap_err();
    assert!(retry.contains("No hay una frase pendiente"), "{retry}");
    assert_eq!(mock.requests("create_account").len(), 1);
    assert_eq!(vault_entry_count(vault.as_ref()), 0);
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kicks_are_debounced_and_push_encrypted_records() {
    let mock = MockCloud::new();
    let env = TempEnv::new("debounce");
    let vault: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let master = synthetic_master(91);
    let now = 1_700_000_000_000;
    seed_linked_device(&env, &vault, &mock, "user-a", "alice@example.test", &master, now + 3_600_000).await;
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    mock.clear_captures();
    {
        let mut log = MealLog::open(&env.db).unwrap();
        log.add_meal(&local_meal("2026-07-01", 350.0)).unwrap();
    }
    let start = Instant::now();
    service.kick();
    service.kick();
    service.kick();
    assert!(start.elapsed() < Duration::from_millis(100));
    assert!(wait_until(Duration::from_secs(2), || !mock.requests("push_records").is_empty()).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let pushes = mock.requests("push_records");
    assert_eq!(pushes.len(), 1, "three kicks grouped into one sync");
    let records = pushes[0].body["p_records"].as_array().unwrap();
    assert_eq!(records.len(), 1);
    let record_id = records[0]["record_id"].as_str().unwrap();
    assert_eq!(record_id.len(), 64);
    assert!(!record_id.contains("2026-07-01"));
    let payload = records[0]["payload"].as_str().unwrap();
    assert!(!payload.contains("Arroz"));
    assert!(!payload.contains("350"));
    assert_eq!(records[0]["deleted"], false);
    assert_eq!(records[0]["base_seq"], 0);
    assert_eq!(records[0]["device_id"].as_str().unwrap().len(), 32);

    {
        let mut log = MealLog::open(&env.db).unwrap();
        log.add_meal(&local_meal("2026-07-02", 150.0)).unwrap();
    }
    service.kick();
    assert!(wait_until(Duration::from_secs(2), || mock.requests("push_records").len() >= 2).await);
    service.shutdown().await;
}

#[test]
fn backoff_grows_and_caps_at_fifteen_minutes() {
    assert_eq!(DEFAULT_DEBOUNCE, Duration::from_secs(3));
    let base = Duration::from_secs(5);
    let max = Duration::from_secs(15 * 60);
    assert_eq!(backoff_delay(0, base, max), Duration::from_secs(5));
    assert_eq!(backoff_delay(1, base, max), Duration::from_secs(10));
    assert_eq!(backoff_delay(2, base, max), Duration::from_secs(20));
    assert_eq!(backoff_delay(8, base, max), max);
    assert_eq!(backoff_delay(31, base, max), max);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_writer_threads_and_sync_pages_never_lose_meals_or_lock() {
    let mock = MockCloud::new();
    let env = TempEnv::new("concurrency");
    let vault: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let master = synthetic_master(101);
    let now = 1_700_000_000_000;
    seed_linked_device(&env, &vault, &mock, "user-a", "alice@example.test", &master, now + 3_600_000).await;
    let base_date = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    for i in 0..450i64 {
        let date = (base_date + chrono::Duration::days(i))
            .format("%Y-%m-%d")
            .to_string();
        let record = remote_measurement_record(
            &master,
            "user-a",
            &date,
            60.0 + (i as f64) * 0.01,
            now - 100_000 + i,
        );
        mock.push_remote("user-a", record);
    }
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    mock.set_delay("pull_records", 15);
    let shared_log = Arc::new(Mutex::new(MealLog::open(&env.db).unwrap()));
    let barrier = Arc::new(std::sync::Barrier::new(3));
    let mut handles = Vec::new();
    for thread_index in 0..2 {
        let shared_log = shared_log.clone();
        let barrier = barrier.clone();
        handles.push(std::thread::spawn(move || -> Result<usize, String> {
            barrier.wait();
            let mut written = 0usize;
            for i in 0..60 {
                let mut log = shared_log.lock().map_err(|_| "poisoned".to_string())?;
                log.add_meal(&local_meal("2026-08-01", 100.0 + thread_index as f64 * 1000.0 + i as f64))
                    .map_err(|err| err.to_string())?;
                written += 1;
            }
            Ok(written)
        }));
    }
    barrier.wait();
    let status = service.sync_now().await.unwrap();
    assert_eq!(status.state, "linked");
    assert_eq!(status.skipped, 0);
    for handle in handles {
        let written = handle.join().expect("writer thread panicked").expect("writer error");
        assert_eq!(written, 60);
    }
    {
        let log = MealLog::open(&env.db).unwrap();
        let meals = log.meals_on("2026-08-01").unwrap();
        assert_eq!(meals.len(), 120, "no lost meals");
        let measurements = log.list_measurements().unwrap();
        assert_eq!(measurements.len(), 450, "all remote pages applied");
    }
    for capture in mock.captures() {
        assert!(!format!("{capture:?}").contains("database is locked"));
    }
    service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn foreground_meal_save_does_not_wait_for_network() {
    let mock = MockCloud::new();
    let env = TempEnv::new("nonblocking");
    let vault: Arc<dyn SecretVault> = Arc::new(InMemoryVault::new());
    let master = synthetic_master(111);
    let now = 1_700_000_000_000;
    seed_linked_device(&env, &vault, &mock, "user-a", "alice@example.test", &master, now + 3_600_000).await;
    let service = CloudService::start(test_worker_config(
        &env,
        vault.clone(),
        Some(mock.config()),
        Arc::new(FakeGoogle::new()),
        Arc::new(RecordingNotifier::default()),
        now,
    ))
    .unwrap();
    mock.set_delay("pull_records", 400);
    mock.clear_captures();
    let mut log = MealLog::open(&env.db).unwrap();
    let sync = {
        let service = service.clone();
        tokio::spawn(async move { service.sync_now().await })
    };
    tokio::time::sleep(Duration::from_millis(60)).await;
    let start = Instant::now();
    log.add_meal(&local_meal("2026-08-02", 275.0)).unwrap();
    let save_elapsed = start.elapsed();
    let kick_start = Instant::now();
    service.kick();
    let kick_elapsed = kick_start.elapsed();
    assert!(save_elapsed < Duration::from_millis(300), "save waited for network: {save_elapsed:?}");
    assert!(kick_elapsed < Duration::from_millis(100));
    let _ = sync.await.unwrap().unwrap();
    assert_eq!(MealLog::open(&env.db).unwrap().meals_on("2026-08-02").unwrap().len(), 1);
    assert!(mock.max_in_flight() <= 1, "sync requests must never overlap");
    service.shutdown().await;
}
