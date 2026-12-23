//! Offline-first cloud sync engine (S41): local change detection, encrypted
//! opaque records, last-write-wins merge, first-link union and push/pull.
//!
//! No UI, no login: callers provide `user_id`, an access token and a derived
//! `MasterKey`. The server sees only ciphertext and minimal metadata.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use thiserror::Error;

use crate::adapters::sqlite::MealLog;
use crate::cloud_crypto::{
    CryptoError, DataKey, MasterKey, RecordIdKey, decrypt_record, encrypt_record,
};

pub mod merge;
pub mod record;
pub mod transport;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod e2e;

use merge::{LocalVersion, MergeDecision, RemoteVersion, clamp_timestamp, decide_merge};
use record::{
    KEY_CHECK_PLAINTEXT, KEY_CHECK_RECORD_ID, LocalLoadError, LocalSnapshot,
    RECORD_SCHEMA_VERSION, RecordKind, SkipReason, apply_live_record, apply_tombstone,
    decode_remote_live, encrypt_canonical, load_local_record, load_snapshot,
};
use transport::{
    AccountInfo, CloudTransport, PULL_LIMIT, PushRecord, PushResult, RemoteRecord,
    TransportError,
};

pub const MAX_PUSH_BATCH: usize = 100;
pub const MAX_SYNC_ROUNDS: usize = 8;
/// Largest encrypted record the server accepts (`cloud_records.payload`).
pub const MAX_PAYLOAD_BYTES: usize = 1_048_576;
/// Upper bound for the payloads of one push request.
pub const MAX_PUSH_BATCH_BYTES: usize = 4 * MAX_PAYLOAD_BYTES;

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("database error: {0}")]
    Store(String),
    #[error("serialization error: {0}")]
    Json(String),
    #[error("backup data error: {0}")]
    Backup(String),
    #[error("crypto error: {0}")]
    Crypto(#[from] CryptoError),
    #[error("transport error: {0}")]
    Transport(#[from] TransportError),
    #[error("adult confirmation is required for cloud sync")]
    AdultRequired,
    #[error("cloud consent is required to create an account")]
    ConsentRequired,
    #[error("cloud account is not linked on this device")]
    NotLinked,
    #[error("recovery phrase does not match this account")]
    WrongRecoveryPhrase,
    #[error("account salt does not match this recovery phrase")]
    WrongAccountSalt,
    #[error("invalid local sync state: {0}")]
    InvalidState(&'static str),
    #[error("random number generator failed")]
    Rng,
}

impl From<rusqlite::Error> for SyncError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Store(err.to_string())
    }
}

impl From<serde_json::Error> for SyncError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err.to_string())
    }
}

impl From<crate::adapters::sqlite::StoreError> for SyncError {
    fn from(err: crate::adapters::sqlite::StoreError) -> Self {
        Self::Store(err.to_string())
    }
}

impl From<LocalLoadError> for SyncError {
    fn from(err: LocalLoadError) -> Self {
        match err {
            LocalLoadError::Store(err) => err,
            LocalLoadError::Invalid(reason) => Self::InvalidState(match reason {
                SkipReason::UnsupportedSchema(_) => "unsupported schema",
                SkipReason::BadEnvelope => "bad envelope",
                SkipReason::WrongRecordId => "wrong record id",
                SkipReason::InvalidPayload => "invalid payload",
                SkipReason::InvalidLocalData => "invalid local data",
                SkipReason::UnsupportedLocalSchema => "unsupported local schema",
                SkipReason::TooLarge => "record too large",
            }),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConsentInfo {
    pub consent_version: String,
    pub consent_at_unix_ms: i64,
    pub adult_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedRecord {
    pub seq: i64,
    pub record_id: String,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub added: usize,
    pub edited: usize,
    pub deleted: usize,
    pub skipped: Vec<SkippedRecord>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub scanned_added: usize,
    pub scanned_edited: usize,
    pub scanned_deleted: usize,
    pub pulled: usize,
    pub applied_remote: usize,
    pub pushed: usize,
    pub conflicts: usize,
    pub rounds: usize,
    pub skipped: Vec<SkippedRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkOutcome {
    pub created_account: bool,
    pub report: SyncReport,
}

/// Splits a push so that no request exceeds the record count or byte limits.
fn push_batches(
    prepared: &[(PushRecord, SyncStateRow)],
) -> Vec<&[(PushRecord, SyncStateRow)]> {
    let mut batches = Vec::new();
    let mut start = 0usize;
    let mut bytes = 0usize;
    for (index, (record, _)) in prepared.iter().enumerate() {
        let size = record.payload.as_ref().map_or(0, String::len);
        if index > start
            && (index - start >= MAX_PUSH_BATCH || bytes + size > MAX_PUSH_BATCH_BYTES)
        {
            batches.push(&prepared[start..index]);
            start = index;
            bytes = 0;
        }
        bytes += size;
    }
    if start < prepared.len() {
        batches.push(&prepared[start..]);
    }
    batches
}

/// Returns the account id currently bound to this phone, if any.
pub fn linked_account(log: &MealLog) -> Result<Option<String>, SyncError> {
    meta_get(&log.conn, "account")
}

/// When this phone last finished a sync, kept across restarts for display only.
pub fn last_sync_ms(log: &MealLog) -> Result<Option<i64>, SyncError> {
    Ok(meta_get(&log.conn, "last_sync_ms")?.and_then(|value| value.parse().ok()))
}

pub fn record_last_sync(log: &MealLog, unix_ms: i64) -> Result<(), SyncError> {
    meta_set(&log.conn, "last_sync_ms", &unix_ms.to_string())
}

/// Returns one local sync metadata value (`account`, `cursor`, `device_id`).
pub fn sync_meta_value(log: &MealLog, key: &str) -> Result<Option<String>, SyncError> {
    meta_get(&log.conn, key)
}

/// Number of rows in `sync_state`, used to prove unlink clears tombstones/mappings.
pub fn sync_state_count(log: &MealLog) -> Result<usize, SyncError> {
    let count: i64 = log
        .conn
        .query_row("SELECT COUNT(*) FROM sync_state", [], |row| row.get(0))?;
    Ok(count as usize)
}

/// Clears every local sync mapping/metadata without touching user data. The
/// next sync device id is freshly generated (used for sign-out and for a
/// restored/cloned phone whose vault has no key).
pub fn unlink_local_state(log: &mut MealLog) -> Result<(), SyncError> {
    let tx = log
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute("DELETE FROM sync_state", [])?;
    tx.execute("DELETE FROM sync_meta", [])?;
    tx.commit()?;
    Ok(())
}

fn system_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn hex16_random() -> Result<String, SyncError> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| SyncError::Rng)?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

fn meta_get(conn: &Connection, key: &str) -> Result<Option<String>, SyncError> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_meta WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?)
}

fn meta_set(conn: &Connection, key: &str, value: &str) -> Result<(), SyncError> {
    conn.execute(
        "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn ensure_device_id(conn: &Connection) -> Result<String, SyncError> {
    if let Some(id) = meta_get(conn, "device_id")?
        && !id.is_empty()
    {
        return Ok(id);
    }
    let id = hex16_random()?;
    meta_set(conn, "device_id", &id)?;
    Ok(id)
}

#[derive(Debug, Clone)]
struct SyncStateRow {
    kind: RecordKind,
    local_id: String,
    record_id: String,
    fingerprint: Option<String>,
    seq: Option<i64>,
    edited_at_ms: i64,
    device_id: String,
    pending: bool,
    deleted: bool,
    schema_version: u32,
}

fn parse_state_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Option<SyncStateRow>> {
    let kind_text: String = row.get(0)?;
    let Some(kind) = RecordKind::parse(&kind_text) else {
        return Ok(None);
    };
    let schema: i64 = row.get(9)?;
    let schema_version = u32::try_from(schema).unwrap_or(0).max(1);
    Ok(Some(SyncStateRow {
        kind,
        local_id: row.get(1)?,
        record_id: row.get(2)?,
        fingerprint: row.get(3)?,
        seq: row.get(4)?,
        edited_at_ms: row.get(5)?,
        device_id: row.get(6)?,
        pending: row.get::<_, i64>(7)? != 0,
        deleted: row.get::<_, i64>(8)? != 0,
        schema_version,
    }))
}

const STATE_COLUMNS: &str = "kind, local_id, record_id, fingerprint, seq, edited_at_ms, \
    device_id, pending, deleted, schema_version";

fn load_state_by_key(
    conn: &Connection,
    kind: RecordKind,
    local_id: &str,
) -> Result<Option<SyncStateRow>, SyncError> {
    let sql = format!(
        "SELECT {STATE_COLUMNS} FROM sync_state WHERE kind = ?1 AND local_id = ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params![kind.as_str(), local_id])?;
    if let Some(row) = rows.next()? {
        Ok(parse_state_row(row)?)
    } else {
        Ok(None)
    }
}

fn load_state_by_record_id(
    conn: &Connection,
    record_id: &str,
) -> Result<Option<SyncStateRow>, SyncError> {
    let sql = format!("SELECT {STATE_COLUMNS} FROM sync_state WHERE record_id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params![record_id])?;
    if let Some(row) = rows.next()? {
        Ok(parse_state_row(row)?)
    } else {
        Ok(None)
    }
}

fn load_all_states(
    conn: &Connection,
) -> Result<HashMap<(RecordKind, String), SyncStateRow>, SyncError> {
    let sql = format!("SELECT {STATE_COLUMNS} FROM sync_state ORDER BY kind, local_id");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], parse_state_row)?;
    let mut out = HashMap::new();
    for row in rows {
        if let Some(state) = row? {
            out.insert((state.kind, state.local_id.clone()), state);
        }
    }
    Ok(out)
}

fn write_state(conn: &Connection, state: &SyncStateRow) -> Result<(), SyncError> {
    conn.execute(
        "INSERT INTO sync_state
         (kind, local_id, record_id, fingerprint, seq, edited_at_ms, device_id, pending, deleted, schema_version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(kind, local_id) DO UPDATE SET
            record_id = excluded.record_id,
            fingerprint = excluded.fingerprint,
            seq = excluded.seq,
            edited_at_ms = excluded.edited_at_ms,
            device_id = excluded.device_id,
            pending = excluded.pending,
            deleted = excluded.deleted,
            schema_version = excluded.schema_version",
        params![
            state.kind.as_str(),
            state.local_id,
            state.record_id,
            state.fingerprint,
            state.seq,
            state.edited_at_ms,
            state.device_id,
            i64::from(state.pending),
            i64::from(state.deleted),
            i64::from(state.schema_version),
        ],
    )?;
    Ok(())
}

struct ApplyContext<'a> {
    data_key: &'a DataKey,
    record_id_key: &'a RecordIdKey,
    user_id: &'a str,
    device_id: &'a str,
    now_ms: i64,
    photos_dir: &'a Path,
}

struct ApplyOutcome {
    applied_remote: bool,
    skipped: Option<SkipReason>,
    photo_paths: Vec<PathBuf>,
}

fn refresh_local_state(
    conn: &Connection,
    ctx: &ApplyContext<'_>,
    kind: RecordKind,
    local_id: &str,
    mut state: Option<SyncStateRow>,
) -> Result<Option<SyncStateRow>, LocalLoadError> {
    let current = load_local_record(conn, kind, local_id)?;
    let now = clamp_timestamp(ctx.now_ms, ctx.now_ms);
    match current {
        Some(canonical) => {
            let fp = canonical.fingerprint;
            match state.as_mut() {
                None => {
                    state = Some(SyncStateRow {
                        kind,
                        local_id: local_id.to_string(),
                        record_id: ctx.record_id_key.record_id(kind.as_str(), local_id),
                        fingerprint: Some(fp),
                        seq: None,
                        edited_at_ms: now,
                        device_id: ctx.device_id.to_string(),
                        pending: true,
                        deleted: false,
                        schema_version: RECORD_SCHEMA_VERSION,
                    });
                }
                Some(existing) => {
                    if existing.deleted || existing.fingerprint.as_deref() != Some(fp.as_str())
                    {
                        existing.fingerprint = Some(fp);
                        existing.deleted = false;
                        existing.pending = true;
                        existing.edited_at_ms = now;
                        existing.device_id = ctx.device_id.to_string();
                    }
                }
            }
        }
        None => {
            if let Some(existing) = state.as_mut()
                && !existing.deleted
            {
                existing.fingerprint = None;
                existing.deleted = true;
                existing.pending = true;
                existing.edited_at_ms = now;
                existing.device_id = ctx.device_id.to_string();
            }
        }
    }
    Ok(state)
}

fn apply_remote_row(
    tx: &rusqlite::Transaction<'_>,
    ctx: &ApplyContext<'_>,
    row: &RemoteRecord,
) -> Result<ApplyOutcome, LocalLoadError> {
    if row.deleted {
        let Some(state) = load_state_by_record_id(tx, &row.record_id)? else {
            // A new device has no local mapping for this tombstone: ignore it.
            return Ok(ApplyOutcome {
                applied_remote: false,
                skipped: None,
                photo_paths: Vec::new(),
            });
        };
        if row.schema_version > RECORD_SCHEMA_VERSION {
            let mut updated = state;
            updated.seq = Some(row.seq);
            updated.schema_version = row.schema_version;
            updated.pending = false;
            write_state(tx, &updated)?;
            return Ok(ApplyOutcome {
                applied_remote: false,
                skipped: Some(SkipReason::UnsupportedSchema(row.schema_version)),
                photo_paths: Vec::new(),
            });
        }
        let kind = state.kind;
        let local_id = state.local_id.clone();
        let refreshed = refresh_local_state(tx, ctx, kind, &local_id, Some(state))?;
        let Some(local_state) = refreshed else {
            return Ok(ApplyOutcome {
                applied_remote: false,
                skipped: None,
                photo_paths: Vec::new(),
            });
        };
        let local_version = LocalVersion {
            fingerprint: local_state.fingerprint.clone(),
            edited_at_ms: local_state.edited_at_ms,
            device_id: local_state.device_id.clone(),
            deleted: local_state.deleted,
            pending: local_state.pending,
            synced: local_state.seq.is_some(),
        };
        let remote_version = RemoteVersion {
            fingerprint: None,
            edited_at_ms: row.edited_at_ms,
            device_id: row.device_id.clone(),
            deleted: true,
        };
        let decision = decide_merge(Some(&local_version), &remote_version, ctx.now_ms);
        let mut updated = local_state;
        let mut photo_paths = Vec::new();
        let mut applied_remote = false;
        match decision {
            MergeDecision::NoOp => {
                updated.fingerprint = None;
                updated.deleted = true;
                updated.seq = Some(row.seq);
                updated.schema_version = row.schema_version;
                updated.pending = false;
                updated.edited_at_ms = clamp_timestamp(row.edited_at_ms, ctx.now_ms);
                updated.device_id = row.device_id.clone();
            }
            MergeDecision::ApplyRemote => {
                let removed_id = apply_tombstone(tx, kind, &local_id)?;
                if let Some(id) = removed_id {
                    photo_paths.push(ctx.photos_dir.join(format!("{id}.dataurl")));
                }
                updated.fingerprint = None;
                updated.deleted = true;
                updated.seq = Some(row.seq);
                updated.schema_version = row.schema_version;
                updated.pending = false;
                updated.edited_at_ms = clamp_timestamp(row.edited_at_ms, ctx.now_ms);
                updated.device_id = row.device_id.clone();
                applied_remote = true;
            }
            MergeDecision::PushLocal => {
                updated.seq = Some(row.seq);
                updated.edited_at_ms = clamp_timestamp(updated.edited_at_ms, ctx.now_ms);
                updated.pending = true;
            }
        }
        write_state(tx, &updated)?;
        return Ok(ApplyOutcome {
            applied_remote,
            skipped: None,
            photo_paths,
        });
    }

    let Some(payload) = row.payload.as_deref() else {
        return Ok(ApplyOutcome {
            applied_remote: false,
            skipped: Some(SkipReason::InvalidPayload),
            photo_paths: Vec::new(),
        });
    };
    let decoded = match decode_remote_live(
        ctx.data_key,
        ctx.record_id_key,
        ctx.user_id,
        &row.record_id,
        row.schema_version,
        payload,
    ) {
        Ok(decoded) => decoded,
        Err(reason) => {
            return Ok(ApplyOutcome {
                applied_remote: false,
                skipped: Some(reason),
                photo_paths: Vec::new(),
            });
        }
    };
    let canonical = decoded.canonical;
    let kind = canonical.kind;
    let local_id = canonical.local_id.clone();
    let existing = load_state_by_key(tx, kind, &local_id)?;
    if let Some(state) = &existing
        && state.schema_version > RECORD_SCHEMA_VERSION
    {
        return Ok(ApplyOutcome {
            applied_remote: false,
            skipped: Some(SkipReason::UnsupportedLocalSchema),
            photo_paths: Vec::new(),
        });
    }
    let refreshed = refresh_local_state(tx, ctx, kind, &local_id, existing)?;
    let local_version = refreshed.as_ref().map(|state| LocalVersion {
        fingerprint: state.fingerprint.clone(),
        edited_at_ms: state.edited_at_ms,
        device_id: state.device_id.clone(),
        deleted: state.deleted,
        pending: state.pending,
        synced: state.seq.is_some(),
    });
    let remote_version = RemoteVersion {
        fingerprint: Some(canonical.fingerprint.clone()),
        edited_at_ms: row.edited_at_ms,
        device_id: row.device_id.clone(),
        deleted: false,
    };
    let decision = decide_merge(local_version.as_ref(), &remote_version, ctx.now_ms);
    let now = clamp_timestamp(ctx.now_ms, ctx.now_ms);
    let mut updated = refreshed.unwrap_or(SyncStateRow {
        kind,
        local_id: local_id.clone(),
        record_id: row.record_id.clone(),
        fingerprint: None,
        seq: None,
        edited_at_ms: now,
        device_id: ctx.device_id.to_string(),
        pending: true,
        deleted: false,
        schema_version: RECORD_SCHEMA_VERSION,
    });
    let mut applied_remote = false;
    match decision {
        MergeDecision::NoOp => {
            updated.record_id = row.record_id.clone();
            updated.fingerprint = Some(canonical.fingerprint.clone());
            updated.deleted = false;
            updated.seq = Some(row.seq);
            updated.schema_version = row.schema_version;
            updated.pending = false;
            updated.edited_at_ms = clamp_timestamp(row.edited_at_ms, ctx.now_ms);
            updated.device_id = row.device_id.clone();
        }
        MergeDecision::ApplyRemote => {
            apply_live_record(tx, &canonical)?;
            updated.record_id = row.record_id.clone();
            updated.fingerprint = Some(canonical.fingerprint.clone());
            updated.deleted = false;
            updated.seq = Some(row.seq);
            updated.schema_version = row.schema_version;
            updated.pending = false;
            updated.edited_at_ms = clamp_timestamp(row.edited_at_ms, ctx.now_ms);
            updated.device_id = row.device_id.clone();
            applied_remote = true;
        }
        MergeDecision::PushLocal => {
            updated.seq = Some(row.seq);
            updated.schema_version = RECORD_SCHEMA_VERSION;
            updated.edited_at_ms = clamp_timestamp(updated.edited_at_ms, ctx.now_ms);
            updated.pending = true;
        }
    }
    write_state(tx, &updated)?;
    Ok(ApplyOutcome {
        applied_remote,
        skipped: None,
        photo_paths: Vec::new(),
    })
}

struct PushOutcome {
    sent: usize,
    conflicts: usize,
    /// Whether the push changed anything that another round could build on.
    progressed: bool,
    skipped: Vec<SkippedRecord>,
}

pub struct SyncEngine<'a, T: CloudTransport> {
    log: &'a mut MealLog,
    photos_dir: &'a Path,
    transport: &'a T,
    master_key: &'a MasterKey,
    user_id: &'a str,
    clock: Box<dyn Fn() -> i64 + 'a>,
    max_payload_bytes: usize,
}

impl<'a, T: CloudTransport> SyncEngine<'a, T> {
    pub fn new(
        log: &'a mut MealLog,
        photos_dir: &'a Path,
        transport: &'a T,
        master_key: &'a MasterKey,
        user_id: &'a str,
    ) -> Self {
        Self::with_clock(
            log,
            photos_dir,
            transport,
            master_key,
            user_id,
            system_now_ms,
        )
    }

    pub fn with_clock<C: Fn() -> i64 + 'a>(
        log: &'a mut MealLog,
        photos_dir: &'a Path,
        transport: &'a T,
        master_key: &'a MasterKey,
        user_id: &'a str,
        clock: C,
    ) -> Self {
        Self {
            log,
            photos_dir,
            transport,
            master_key,
            user_id,
            clock: Box::new(clock),
            max_payload_bytes: MAX_PAYLOAD_BYTES,
        }
    }

    fn now_ms(&self) -> i64 {
        (self.clock)()
    }

    pub fn device_id(&mut self) -> Result<String, SyncError> {
        ensure_device_id(&self.log.conn)
    }

    /// Network-free change detection against `sync_state`. Cheap enough to
    /// call after each save.
    pub fn scan(&mut self) -> Result<ScanReport, SyncError> {
        let device_id = ensure_device_id(&self.log.conn)?;
        // States first: a record saved by another connection between the two
        // reads must look new, never like one that was deleted locally.
        let states = load_all_states(&self.log.conn)?;
        let snapshot: LocalSnapshot = load_snapshot(self.log)?;
        let now = clamp_timestamp(self.now_ms(), self.now_ms());
        let record_id_key = self.master_key.record_id_key();
        let mut report = ScanReport::default();
        let tx = self
            .log
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for canonical in snapshot.records.values() {
            let key = (canonical.kind, canonical.local_id.clone());
            match states.get(&key) {
                None => {
                    let state = SyncStateRow {
                        kind: canonical.kind,
                        local_id: canonical.local_id.clone(),
                        record_id: record_id_key
                            .record_id(canonical.kind.as_str(), &canonical.local_id),
                        fingerprint: Some(canonical.fingerprint.clone()),
                        seq: None,
                        edited_at_ms: now,
                        device_id: device_id.clone(),
                        pending: true,
                        deleted: false,
                        schema_version: RECORD_SCHEMA_VERSION,
                    };
                    write_state(&tx, &state)?;
                    report.added += 1;
                }
                Some(existing) => {
                    if existing.schema_version > RECORD_SCHEMA_VERSION {
                        report.skipped.push(SkippedRecord {
                            seq: existing.seq.unwrap_or(0),
                            record_id: existing.record_id.clone(),
                            reason: SkipReason::UnsupportedLocalSchema,
                        });
                        continue;
                    }
                    let changed = existing.deleted
                        || existing.fingerprint.as_deref()
                            != Some(canonical.fingerprint.as_str());
                    if changed {
                        let mut updated = existing.clone();
                        updated.record_id = record_id_key
                            .record_id(canonical.kind.as_str(), &canonical.local_id);
                        updated.fingerprint = Some(canonical.fingerprint.clone());
                        updated.deleted = false;
                        updated.pending = true;
                        updated.edited_at_ms = now;
                        updated.device_id = device_id.clone();
                        write_state(&tx, &updated)?;
                        report.edited += 1;
                    }
                }
            }
        }
        for (key, existing) in &states {
            if snapshot.records.contains_key(key) || snapshot.has_invalid(key.0, &key.1) {
                continue;
            }
            if existing.deleted {
                continue;
            }
            if existing.schema_version > RECORD_SCHEMA_VERSION {
                report.skipped.push(SkippedRecord {
                    seq: existing.seq.unwrap_or(0),
                    record_id: existing.record_id.clone(),
                    reason: SkipReason::UnsupportedLocalSchema,
                });
                continue;
            }
            let mut updated = existing.clone();
            updated.fingerprint = None;
            updated.deleted = true;
            updated.pending = true;
            updated.edited_at_ms = now;
            updated.device_id = device_id.clone();
            write_state(&tx, &updated)?;
            report.deleted += 1;
        }
        tx.commit()?;
        Ok(report)
    }

    fn encrypt_key_check(&self) -> Result<String, SyncError> {
        let data_key = self.master_key.data_key();
        encrypt_record(
            &data_key,
            KEY_CHECK_RECORD_ID,
            RECORD_SCHEMA_VERSION,
            self.user_id,
            KEY_CHECK_PLAINTEXT,
        )
        .map_err(SyncError::Crypto)
    }

    fn verify_account(&self, account: &AccountInfo) -> Result<(), SyncError> {
        if account.salt != self.master_key.account_salt() {
            return Err(SyncError::WrongAccountSalt);
        }
        let data_key = self.master_key.data_key();
        let plaintext = decrypt_record(
            &data_key,
            KEY_CHECK_RECORD_ID,
            RECORD_SCHEMA_VERSION,
            self.user_id,
            &account.key_check,
        )
        .map_err(|_| SyncError::WrongRecoveryPhrase)?;
        if plaintext != KEY_CHECK_PLAINTEXT {
            return Err(SyncError::WrongRecoveryPhrase);
        }
        Ok(())
    }

    fn ensure_linked(&self) -> Result<(), SyncError> {
        match meta_get(&self.log.conn, "account")? {
            Some(account) if account == self.user_id => Ok(()),
            _ => Err(SyncError::NotLinked),
        }
    }

    pub async fn link_account(
        &mut self,
        access_token: &str,
        consent: &ConsentInfo,
    ) -> Result<LinkOutcome, SyncError> {
        if !consent.adult_confirmed {
            return Err(SyncError::AdultRequired);
        }
        if consent.consent_version.trim().is_empty() || consent.consent_at_unix_ms <= 0 {
            return Err(SyncError::ConsentRequired);
        }
        let existing = self
            .transport
            .get_account(access_token)
            .await
            .map_err(SyncError::Transport)?;
        let created_account = match existing {
            Some(account) => {
                self.verify_account(&account)?;
                false
            }
            None => {
                let key_check = self.encrypt_key_check()?;
                let created = self
                    .transport
                    .create_account(
                        access_token,
                        &self.master_key.account_salt(),
                        &key_check,
                        consent,
                    )
                    .await
                    .map_err(SyncError::Transport)?;
                if !created {
                    let account = self
                        .transport
                        .get_account(access_token)
                        .await
                        .map_err(SyncError::Transport)?
                        .ok_or(SyncError::Transport(TransportError::Server))?;
                    self.verify_account(&account)?;
                    false
                } else {
                    true
                }
            }
        };
        {
            let tx = self
            .log
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let previous = meta_get(&tx, "account")?;
            if previous.as_deref().is_some_and(|prev| prev != self.user_id) {
                tx.execute("DELETE FROM sync_state", [])?;
                meta_set(&tx, "cursor", "0")?;
            }
            meta_set(&tx, "account", self.user_id)?;
            if meta_get(&tx, "cursor")?.is_none() {
                meta_set(&tx, "cursor", "0")?;
            }
            ensure_device_id(&tx)?;
            tx.commit()?;
        }
        let report = self.sync_once(access_token).await?;
        Ok(LinkOutcome {
            created_account,
            report,
        })
    }

    /// Clears local sync metadata and state, keeping every user data table.
    pub fn unlink_account(&mut self) -> Result<(), SyncError> {
        let tx = self
            .log
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM sync_state", [])?;
        tx.execute("DELETE FROM sync_meta", [])?;
        tx.commit()?;
        Ok(())
    }

    /// Deletes the server account (cascade) and unlinks locally, keeping data.
    pub async fn delete_account(&mut self, access_token: &str) -> Result<(), SyncError> {
        self.ensure_linked()?;
        self.transport
            .delete_account(access_token)
            .await
            .map_err(SyncError::Transport)?;
        self.unlink_account()
    }

    /// Pulls everything again after this app learns a new record schema:
    /// records skipped by the older version are already behind the cursor.
    fn rewind_cursor_on_schema_change(&mut self) -> Result<(), SyncError> {
        let current = RECORD_SCHEMA_VERSION.to_string();
        let tx = self
            .log
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if meta_get(&tx, "schema_version")?.as_deref() != Some(current.as_str()) {
            meta_set(&tx, "cursor", "0")?;
            meta_set(&tx, "schema_version", &current)?;
        }
        tx.commit()?;
        Ok(())
    }

    async fn pull_all(
        &mut self,
        access_token: &str,
        device_id: &str,
    ) -> Result<(usize, usize, Vec<SkippedRecord>), SyncError> {
        let mut fetched = 0usize;
        let mut applied = 0usize;
        let mut skipped = Vec::new();
        loop {
            let cursor = meta_get(&self.log.conn, "cursor")?
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            let mut rows = self
                .transport
                .pull_records(access_token, cursor, PULL_LIMIT)
                .await
                .map_err(SyncError::Transport)?;
            if rows.is_empty() {
                break;
            }
            rows.sort_by_key(|row| row.seq);
            let page_len = rows.len();
            let now = self.now_ms();
            let data_key = self.master_key.data_key();
            let record_id_key = self.master_key.record_id_key();
            let ctx = ApplyContext {
                data_key: &data_key,
                record_id_key: &record_id_key,
                user_id: self.user_id,
                device_id,
                now_ms: now,
                photos_dir: self.photos_dir,
            };
            let tx = self
            .log
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let current_cursor = meta_get(&tx, "cursor")?
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            let mut last_seq = current_cursor;
            let mut photo_paths = Vec::new();
            let mut page_processed = 0usize;
            let mut highest_skipped: Vec<SkippedRecord> = Vec::new();
            for row in rows {
                if row.seq <= current_cursor {
                    continue;
                }
                match apply_remote_row(&tx, &ctx, &row) {
                    Ok(outcome) => {
                        last_seq = last_seq.max(row.seq);
                        page_processed += 1;
                        if outcome.applied_remote {
                            applied += 1;
                        }
                        if let Some(reason) = outcome.skipped {
                            highest_skipped.push(SkippedRecord {
                                seq: row.seq,
                                record_id: row.record_id.clone(),
                                reason,
                            });
                        }
                        photo_paths.extend(outcome.photo_paths);
                    }
                    Err(LocalLoadError::Invalid(reason)) => {
                        last_seq = last_seq.max(row.seq);
                        page_processed += 1;
                        highest_skipped.push(SkippedRecord {
                            seq: row.seq,
                            record_id: row.record_id.clone(),
                            reason,
                        });
                    }
                    Err(LocalLoadError::Store(err)) => return Err(err),
                }
            }
            if page_processed > 0 {
                meta_set(&tx, "cursor", &last_seq.to_string())?;
            }
            tx.commit()?;
            for path in photo_paths {
                let _ = std::fs::remove_file(path);
            }
            fetched += page_processed;
            skipped.extend(highest_skipped);
            if page_len < PULL_LIMIT as usize || page_processed == 0 {
                break;
            }
        }
        Ok((fetched, applied, skipped))
    }

    async fn push_all(
        &mut self,
        access_token: &str,
        device_id: &str,
    ) -> Result<PushOutcome, SyncError> {
        let pending = {
            let mut stmt = self.log.conn.prepare(
                "SELECT kind, local_id FROM sync_state WHERE pending = 1 ORDER BY kind, local_id",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            out
        };
        let mut report_skipped = Vec::new();
        let mut prepared: Vec<(PushRecord, SyncStateRow)> = Vec::new();
        let now = self.now_ms();
        let data_key = self.master_key.data_key();
        let record_id_key = self.master_key.record_id_key();
        {
            let tx = self
            .log
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
            for (kind_text, local_id) in pending {
                let Some(kind) = RecordKind::parse(&kind_text) else {
                    continue;
                };
                let Some(existing) = load_state_by_key(&tx, kind, &local_id)? else {
                    continue;
                };
                if existing.schema_version > RECORD_SCHEMA_VERSION {
                    let mut updated = existing;
                    updated.pending = false;
                    write_state(&tx, &updated)?;
                    report_skipped.push(SkippedRecord {
                        seq: updated.seq.unwrap_or(0),
                        record_id: updated.record_id,
                        reason: SkipReason::UnsupportedLocalSchema,
                    });
                    continue;
                }
                let ctx = ApplyContext {
                    data_key: &data_key,
                    record_id_key: &record_id_key,
                    user_id: self.user_id,
                    device_id,
                    now_ms: now,
                    photos_dir: self.photos_dir,
                };
                let refreshed =
                    match refresh_local_state(&tx, &ctx, kind, &local_id, Some(existing.clone()))
                    {
                        Ok(Some(state)) => state,
                        Ok(None) => continue,
                        Err(LocalLoadError::Invalid(reason)) => {
                            report_skipped.push(SkippedRecord {
                                seq: existing.seq.unwrap_or(0),
                                record_id: existing.record_id.clone(),
                                reason,
                            });
                            continue;
                        }
                        Err(LocalLoadError::Store(err)) => return Err(err),
                    };
                let current = match load_local_record(&tx, kind, &local_id) {
                    Ok(current) => current,
                    Err(LocalLoadError::Invalid(reason)) => {
                        report_skipped.push(SkippedRecord {
                            seq: refreshed.seq.unwrap_or(0),
                            record_id: refreshed.record_id.clone(),
                            reason,
                        });
                        continue;
                    }
                    Err(LocalLoadError::Store(err)) => return Err(err),
                };
                let record_id = record_id_key.record_id(kind.as_str(), &local_id);
                let mut state = refreshed;
                state.record_id = record_id.clone();
                state.edited_at_ms = clamp_timestamp(state.edited_at_ms, now);
                write_state(&tx, &state)?;
                let payload = if state.deleted {
                    None
                } else {
                    let Some(canonical) = current else {
                        continue;
                    };
                    if Some(canonical.fingerprint.as_str())
                        != state.fingerprint.as_deref()
                    {
                        continue;
                    }
                    // One unsendable record must not block every other one.
                    let encrypted =
                        encrypt_canonical(&data_key, self.user_id, &canonical, &record_id)
                            .and_then(|payload| {
                                if payload.len() > self.max_payload_bytes {
                                    Err(SkipReason::TooLarge)
                                } else {
                                    Ok(payload)
                                }
                            });
                    match encrypted {
                        Ok(payload) => Some(payload),
                        Err(reason) => {
                            report_skipped.push(SkippedRecord {
                                seq: state.seq.unwrap_or(0),
                                record_id,
                                reason,
                            });
                            continue;
                        }
                    }
                };
                let push_record = PushRecord {
                    record_id,
                    base_seq: state.seq.unwrap_or(0),
                    edited_at_ms: state.edited_at_ms,
                    device_id: state.device_id.clone(),
                    deleted: state.deleted,
                    schema_version: RECORD_SCHEMA_VERSION,
                    payload,
                };
                prepared.push((push_record, state));
            }
            tx.commit()?;
        }

        let mut sent = 0usize;
        let mut applied = 0usize;
        let mut conflicts = 0usize;
        let mut unresolved = 0usize;
        for chunk in push_batches(&prepared) {
            let records: Vec<PushRecord> =
                chunk.iter().map(|(record, _)| record.clone()).collect();
            sent += records.len();
            let result = self
                .transport
                .push_records(access_token, &records)
                .await
                .map_err(SyncError::Transport)?;
            let (chunk_applied, chunk_conflicts, chunk_skipped) =
                self.process_push_result(chunk, &result, device_id, now)?;
            applied += chunk_applied;
            conflicts += chunk_conflicts;
            unresolved += chunk_skipped.len();
            report_skipped.extend(chunk_skipped);
        }
        Ok(PushOutcome {
            sent,
            conflicts,
            progressed: applied > 0 || conflicts > unresolved,
            skipped: report_skipped,
        })
    }

    fn process_push_result(
        &mut self,
        sent: &[(PushRecord, SyncStateRow)],
        result: &PushResult,
        device_id: &str,
        now_ms: i64,
    ) -> Result<(usize, usize, Vec<SkippedRecord>), SyncError> {
        let mut sent_by_record: HashMap<&str, (&PushRecord, &SyncStateRow)> = HashMap::new();
        for (record, state) in sent {
            sent_by_record.insert(record.record_id.as_str(), (record, state));
        }
        let data_key = self.master_key.data_key();
        let record_id_key = self.master_key.record_id_key();
        let ctx = ApplyContext {
            data_key: &data_key,
            record_id_key: &record_id_key,
            user_id: self.user_id,
            device_id,
            now_ms,
            photos_dir: self.photos_dir,
        };
        let mut applied_count = 0usize;
        let mut conflict_count = 0usize;
        let mut skipped = Vec::new();
        let mut photo_paths = Vec::new();
        {
            let tx = self
            .log
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
            for applied_row in &result.applied {
                let Some(mut state) = load_state_by_record_id(&tx, &applied_row.record_id)?
                else {
                    continue;
                };
                let still_same = sent_by_record
                    .get(applied_row.record_id.as_str())
                    .is_some_and(|(sent_record, sent_state)| {
                        state.deleted == sent_record.deleted
                            && state.fingerprint == sent_state.fingerprint
                            && state.device_id == sent_record.device_id
                    });
                state.seq = Some(applied_row.seq);
                state.schema_version = RECORD_SCHEMA_VERSION;
                if still_same {
                    state.pending = false;
                    state.edited_at_ms = clamp_timestamp(applied_row.edited_at_ms, now_ms);
                } else {
                    state.pending = true;
                }
                write_state(&tx, &state)?;
                applied_count += 1;
            }
            for conflict in &result.conflicts {
                conflict_count += 1;
                let Some(state) = load_state_by_record_id(&tx, &conflict.record_id)? else {
                    continue;
                };
                match &conflict.stored {
                    None => {
                        let mut updated = state;
                        updated.seq = None;
                        updated.pending = true;
                        write_state(&tx, &updated)?;
                    }
                    Some(stored) if stored.schema_version > RECORD_SCHEMA_VERSION => {
                        let mut updated = state;
                        updated.seq = Some(stored.seq);
                        updated.schema_version = stored.schema_version;
                        updated.pending = false;
                        write_state(&tx, &updated)?;
                        skipped.push(SkippedRecord {
                            seq: stored.seq,
                            record_id: stored.record_id.clone(),
                            reason: SkipReason::UnsupportedSchema(stored.schema_version),
                        });
                    }
                    Some(stored) => match apply_remote_row(&tx, &ctx, stored) {
                        Ok(outcome) => {
                            if outcome.applied_remote {
                                applied_count += 1;
                            }
                            if let Some(reason) = outcome.skipped {
                                skipped.push(SkippedRecord {
                                    seq: stored.seq,
                                    record_id: stored.record_id.clone(),
                                    reason,
                                });
                            }
                            photo_paths.extend(outcome.photo_paths);
                        }
                        Err(LocalLoadError::Invalid(reason)) => {
                            skipped.push(SkippedRecord {
                                seq: stored.seq,
                                record_id: stored.record_id.clone(),
                                reason,
                            });
                        }
                        Err(LocalLoadError::Store(err)) => return Err(err),
                    },
                }
            }
            tx.commit()?;
        }
        for path in photo_paths {
            let _ = std::fs::remove_file(path);
        }
        Ok((applied_count, conflict_count, skipped))
    }

    pub async fn sync_once(&mut self, access_token: &str) -> Result<SyncReport, SyncError> {
        self.ensure_linked()?;
        let device_id = ensure_device_id(&self.log.conn)?;
        self.rewind_cursor_on_schema_change()?;
        let mut report = SyncReport::default();
        for round in 0..MAX_SYNC_ROUNDS {
            let scan = self.scan()?;
            report.scanned_added += scan.added;
            report.scanned_edited += scan.edited;
            report.scanned_deleted += scan.deleted;
            report.skipped.extend(scan.skipped);

            let (pulled, applied_remote, pull_skipped) =
                self.pull_all(access_token, &device_id).await?;
            report.pulled += pulled;
            report.applied_remote += applied_remote;
            report.skipped.extend(pull_skipped);

            let push = self.push_all(access_token, &device_id).await?;
            report.pushed += push.sent;
            report.conflicts += push.conflicts;
            report.skipped.extend(push.skipped);
            report.rounds = round + 1;

            // Records that cannot be sent stay pending for a later sync; they
            // must not keep this one spinning against the network.
            if pulled == 0 && !push.progressed {
                break;
            }
        }
        Ok(report)
    }
}
