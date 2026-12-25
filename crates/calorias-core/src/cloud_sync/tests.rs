use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::merge::{LocalVersion, MergeDecision, RemoteVersion, clamp_timestamp, decide_merge};
use super::record::{
    RECORD_SCHEMA_VERSION, RecordKind, SkipReason, load_snapshot,
    make_canonical_record,
};
use super::transport::{
    AccountInfo, AppliedRecord, CloudTransport, ConflictEntry, PushRecord, PushResult,
    RemoteRecord, TransportError,
};
use super::{
    ConsentInfo, LinkOutcome, MAX_PUSH_BATCH, SyncEngine, SyncError, SyncReport,
};
use crate::adapters::sqlite::MealLog;
use crate::backup::SETTINGS_ALLOWLIST;
use crate::barcode::Product;
use crate::cloud_crypto::{MasterKey, encrypt_record, test_master_key};
use crate::domain::{FoodItem, Meal, Nutrients, PortionUnit};
use crate::plan::{ActivityLevel, Goal, Measurement, Profile, Sex};
use crate::routine::{Exercise, Routine, RoutineDay, RoutinePreferences, RoutineRecord};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "soma-sync-test-{tag}-{}-{n}",
            std::process::id()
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

#[derive(Clone)]
struct CloudAccount {
    salt: [u8; 16],
    key_check: String,
    last_seq: i64,
}

#[derive(Default)]
struct CloudState {
    token_user: HashMap<String, String>,
    accounts: HashMap<String, CloudAccount>,
    records: HashMap<String, HashMap<String, RemoteRecord>>,
    sent_history: Vec<PushRecord>,
}

#[derive(Default)]
struct Faults {
    drop_next_push_answer: bool,
    fail_next_push_before: bool,
    reverse_push: bool,
    reverse_pull: bool,
    fail_next_pull: bool,
}

struct InMemoryTransport {
    state: Arc<Mutex<CloudState>>,
    faults: Arc<Mutex<Faults>>,
}

impl InMemoryTransport {
    fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(CloudState::default())),
            faults: Arc::new(Mutex::new(Faults::default())),
        }
    }

    fn add_user(&self, token: &str, user: &str) {
        self.state
            .lock()
            .unwrap()
            .token_user
            .insert(token.to_string(), user.to_string());
    }

    fn set_fault(&self, f: impl FnOnce(&mut Faults)) {
        f(&mut self.faults.lock().unwrap());
    }

    fn cloud_records(&self, user: &str) -> Vec<RemoteRecord> {
        self.state
            .lock()
            .unwrap()
            .records
            .get(user)
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    fn inject_record(&self, user: &str, record: RemoteRecord) {
        let mut state = self.state.lock().unwrap();
        state
            .records
            .entry(user.to_string())
            .or_default()
            .insert(record.record_id.clone(), record.clone());
        if let Some(account) = state.accounts.get_mut(user) {
            account.last_seq = account.last_seq.max(record.seq);
        }
    }
}

fn token_user(state: &CloudState, token: &str) -> Result<String, TransportError> {
    state
        .token_user
        .get(token)
        .cloned()
        .ok_or(TransportError::Unauthorized)
}

impl CloudTransport for InMemoryTransport {
    fn get_account(
        &self,
        access_token: &str,
    ) -> impl std::future::Future<Output = Result<Option<AccountInfo>, TransportError>> {
        let state = self.state.clone();
        let token = access_token.to_string();
        async move {
            let state = state.lock().unwrap();
            let user = token_user(&state, &token)?;
            Ok(state.accounts.get(&user).map(|a| AccountInfo {
                salt: a.salt,
                key_check: a.key_check.clone(),
                last_seq: a.last_seq,
            }))
        }
    }

    fn create_account(
        &self,
        access_token: &str,
        salt: &[u8; 16],
        key_check: &str,
        consent: &ConsentInfo,
    ) -> impl std::future::Future<Output = Result<bool, TransportError>> {
        let state = self.state.clone();
        let token = access_token.to_string();
        let salt = *salt;
        let key_check = key_check.to_string();
        let consent = consent.clone();
        async move {
            if !consent.adult_confirmed {
                return Err(TransportError::Server);
            }
            let mut state = state.lock().unwrap();
            let user = token_user(&state, &token)?;
            if state.accounts.contains_key(&user) {
                return Ok(false);
            }
            state.accounts.insert(
                user,
                CloudAccount {
                    salt,
                    key_check,
                    last_seq: 0,
                },
            );
            Ok(true)
        }
    }

    fn push_records(
        &self,
        access_token: &str,
        records: &[PushRecord],
    ) -> impl std::future::Future<Output = Result<PushResult, TransportError>> {
        let state = self.state.clone();
        let faults = self.faults.clone();
        let token = access_token.to_string();
        let mut records = records.to_vec();
        async move {
            let (drop_answer, fail_before, reverse) = {
                let mut f = faults.lock().unwrap();
                let flags = (
                    f.drop_next_push_answer,
                    f.fail_next_push_before,
                    f.reverse_push,
                );
                f.drop_next_push_answer = false;
                f.fail_next_push_before = false;
                f.reverse_push = false;
                flags
            };
            if fail_before {
                return Err(TransportError::Network);
            }
            if records.len() > MAX_PUSH_BATCH {
                return Err(TransportError::Server);
            }
            if reverse {
                records.reverse();
            }
            let mut state = state.lock().unwrap();
            let user = token_user(&state, &token)?;
            let last_seq = state
                .accounts
                .get(&user)
                .ok_or(TransportError::Server)?
                .last_seq;
            state.sent_history.extend(records.iter().cloned());
            let mut next_seq = last_seq;
            let server_now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let map = state.records.entry(user.clone()).or_default();
            let mut applied = Vec::new();
            let mut conflicts = Vec::new();
            for record in &records {
                let edited = clamp_timestamp(record.edited_at_ms, server_now);
                if let Some(stored) = map.get(&record.record_id).cloned() {
                    let same = stored.device_id == record.device_id
                        && stored.deleted == record.deleted
                        && stored.schema_version == record.schema_version
                        && stored.payload == record.payload;
                    if same {
                        applied.push(AppliedRecord {
                            record_id: record.record_id.clone(),
                            seq: stored.seq,
                            edited_at_ms: stored.edited_at_ms,
                        });
                    } else if record.base_seq != stored.seq {
                        conflicts.push(ConflictEntry {
                            record_id: record.record_id.clone(),
                            stored: Some(stored),
                        });
                    } else {
                        next_seq += 1;
                        let row = RemoteRecord {
                            record_id: record.record_id.clone(),
                            seq: next_seq,
                            edited_at_ms: edited,
                            device_id: record.device_id.clone(),
                            deleted: record.deleted,
                            schema_version: record.schema_version,
                            payload: record.payload.clone(),
                        };
                        map.insert(record.record_id.clone(), row.clone());
                        applied.push(AppliedRecord {
                            record_id: record.record_id.clone(),
                            seq: row.seq,
                            edited_at_ms: row.edited_at_ms,
                        });
                    }
                } else if record.base_seq != 0 {
                    conflicts.push(ConflictEntry {
                        record_id: record.record_id.clone(),
                        stored: None,
                    });
                } else {
                    next_seq += 1;
                    let row = RemoteRecord {
                        record_id: record.record_id.clone(),
                        seq: next_seq,
                        edited_at_ms: edited,
                        device_id: record.device_id.clone(),
                        deleted: record.deleted,
                        schema_version: record.schema_version,
                        payload: record.payload.clone(),
                    };
                    map.insert(record.record_id.clone(), row.clone());
                    applied.push(AppliedRecord {
                        record_id: record.record_id.clone(),
                        seq: row.seq,
                        edited_at_ms: row.edited_at_ms,
                    });
                }
            }
            if let Some(account) = state.accounts.get_mut(&user) {
                account.last_seq = next_seq;
            }
            let result = PushResult {
                applied,
                conflicts,
                last_seq: next_seq,
            };
            if drop_answer {
                return Err(TransportError::Network);
            }
            Ok(result)
        }
    }

    fn pull_records(
        &self,
        access_token: &str,
        after_seq: i64,
        limit: u32,
    ) -> impl std::future::Future<Output = Result<Vec<RemoteRecord>, TransportError>> {
        let state = self.state.clone();
        let faults = self.faults.clone();
        let token = access_token.to_string();
        async move {
            let (fail, reverse) = {
                let mut f = faults.lock().unwrap();
                let fail = f.fail_next_pull;
                let rev = f.reverse_pull;
                f.fail_next_pull = false;
                f.reverse_pull = false;
                (fail, rev)
            };
            if fail {
                return Err(TransportError::Network);
            }
            let state = state.lock().unwrap();
            let user = token_user(&state, &token)?;
            let mut rows: Vec<RemoteRecord> = state
                .records
                .get(&user)
                .map(|m| {
                    m.values()
                        .filter(|r| r.seq > after_seq)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            rows.sort_by_key(|r| r.seq);
            rows.truncate(limit as usize);
            if reverse {
                rows.reverse();
            }
            Ok(rows)
        }
    }

    fn delete_account(
        &self,
        access_token: &str,
    ) -> impl std::future::Future<Output = Result<(), TransportError>> {
        let state = self.state.clone();
        let token = access_token.to_string();
        async move {
            let mut state = state.lock().unwrap();
            let user = token_user(&state, &token)?;
            state.accounts.remove(&user);
            state.records.remove(&user);
            state.token_user.retain(|_, value| value != &user);
            Ok(())
        }
    }
}

fn master(seed: u8) -> MasterKey {
    test_master_key([seed; 32], [seed.wrapping_add(1); 16])
}

fn consent() -> ConsentInfo {
    ConsentInfo {
        consent_version: "v1".into(),
        consent_at_unix_ms: 1_700_000_000_000,
        adult_confirmed: true,
    }
}

fn clock(value: i64) -> Arc<AtomicI64> {
    Arc::new(AtomicI64::new(value))
}

fn make_engine<'a>(
    log: &'a mut MealLog,
    photos: &'a Path,
    transport: &'a InMemoryTransport,
    master_key: &'a MasterKey,
    user: &'a str,
    shared_clock: Arc<AtomicI64>,
) -> SyncEngine<'a, InMemoryTransport> {
    SyncEngine::with_clock(log, photos, transport, master_key, user, move || {
        shared_clock.load(Ordering::SeqCst)
    })
}

fn food(name: &str, grams: f64, kcal: f64) -> FoodItem {
    FoodItem {
        name: name.into(),
        grams,
        nutrients: Nutrients {
            kcal,
            protein_g: 1.0,
            carbs_g: 2.0,
            fat_g: 3.0,
        },
        unit: PortionUnit::G,
        source: None,
    }
}

fn add_meal(log: &mut MealLog, date: &str, eaten: i64, kcal: f64) -> i64 {
    log.add_meal(&Meal {
        id: None,
        date: date.into(),
        eaten_at_unix: eaten,
        items: vec![food("Arroz", 100.0, kcal)],
    })
    .unwrap()
}

fn meal_backup_id(log: &MealLog, id: i64) -> String {
    log.conn
        .query_row(
            "SELECT backup_id FROM meals WHERE id = ?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .unwrap()
}

fn meal_kcal(log: &MealLog, id: i64) -> f64 {
    log.conn
        .query_row(
            "SELECT mi.kcal FROM meals m JOIN meal_items mi ON mi.meal_id = m.id WHERE m.id = ?1 ORDER BY mi.id LIMIT 1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .unwrap()
}

async fn link(
    log: &mut MealLog,
    photos: &Path,
    transport: &InMemoryTransport,
    master_key: &MasterKey,
    user: &str,
    token: &str,
    shared_clock: Arc<AtomicI64>,
) -> Result<LinkOutcome, SyncError> {
    let mut engine = make_engine(log, photos, transport, master_key, user, shared_clock);
    engine.link_account(token, &consent()).await
}

async fn sync(
    log: &mut MealLog,
    photos: &Path,
    transport: &InMemoryTransport,
    master_key: &MasterKey,
    user: &str,
    token: &str,
    shared_clock: Arc<AtomicI64>,
) -> Result<SyncReport, SyncError> {
    let mut engine = make_engine(log, photos, transport, master_key, user, shared_clock);
    engine.sync_once(token).await
}

fn profile(weight_offset: f64) -> Profile {
    Profile {
        sex: Sex::Male,
        birth_date: "1990-01-01".into(),
        height_cm: 175.0 + weight_offset,
        activity_level: ActivityLevel::Moderate,
        goal: Goal::Lose,
        pace_kg_per_week: 0.5,
        target_weight_kg: Some(75.0),
    }
}

fn routine(name: &str) -> RoutineRecord {
    RoutineRecord {
        routine: Routine {
            name: name.into(),
            summary: "Rutina de prueba".into(),
            goal: "lose".into(),
            days_per_week: 2,
            days: (1..=2)
                .map(|day| RoutineDay {
                    label: format!("Día {day}"),
                    focus: "Fuerza".into(),
                    warmup: Some("Movilidad".into()),
                    exercises: vec![Exercise {
                        name: "Sentadilla".into(),
                        sets: 4,
                        reps: "8-12".into(),
                        kind: None,
                        reference_id: None,
                        rest_seconds: Some(90),
                        notes: None,
                    }],
                })
                .collect(),
            progression: "Sube carga".into(),
            notes: None,
        },
        preferences: RoutinePreferences {
            days_per_week: 2,
            level: "beginner".into(),
            session_minutes: 60,
            equipment: "full_gym".into(),
            limitations: None,
            machines: vec!["Prensa".into()],
        },
        generated_at: "2026-12-18".into(),
    }
}

fn product(kcal: f64) -> Product {
    Product {
        barcode: "3017620422003".into(),
        name: "Crema".into(),
        brand: Some("Marca".into()),
        per_100g: Some(Nutrients {
            kcal,
            protein_g: 1.0,
            carbs_g: 2.0,
            fat_g: 3.0,
        }),
        serving_g: Some(15.0),
        package_g: Some(300.0),
        image_url: None,
        unit: PortionUnit::G,
    }
}

#[test]
fn merge_is_symmetric_and_breaks_ties_by_device_and_clamps_future() {
    let now = 1_000_000;
    let base = LocalVersion {
        fingerprint: Some("aaa".into()),
        edited_at_ms: 500,
        device_id: "dev-a".into(),
        deleted: false,
        pending: false,
        synced: true,
    };
    let remote_newer = RemoteVersion {
        fingerprint: Some("bbb".into()),
        edited_at_ms: 600,
        device_id: "dev-b".into(),
        deleted: false,
    };
    assert_eq!(
        decide_merge(Some(&base), &remote_newer, now),
        MergeDecision::ApplyRemote
    );
    let local_newer = LocalVersion {
        edited_at_ms: 700,
        ..base.clone()
    };
    assert_eq!(
        decide_merge(Some(&local_newer), &remote_newer, now),
        MergeDecision::PushLocal
    );

    // Tie on timestamp: higher device id wins on both sides.
    let tie_a = LocalVersion {
        edited_at_ms: 600,
        device_id: "dev-a".into(),
        ..base.clone()
    };
    let tie_b_remote = RemoteVersion {
        edited_at_ms: 600,
        device_id: "dev-b".into(),
        ..remote_newer.clone()
    };
    assert_eq!(
        decide_merge(Some(&tie_a), &tie_b_remote, now),
        MergeDecision::ApplyRemote
    );
    let tie_b_local = LocalVersion {
        edited_at_ms: 600,
        device_id: "dev-b".into(),
        fingerprint: Some("bbb".into()),
        ..base.clone()
    };
    let tie_a_remote = RemoteVersion {
        edited_at_ms: 600,
        device_id: "dev-a".into(),
        fingerprint: Some("aaa".into()),
        deleted: false,
    };
    assert_eq!(
        decide_merge(Some(&tie_b_local), &tie_a_remote, now),
        MergeDecision::PushLocal
    );

    // Delete vs edit follows timestamp; tombstones are included.
    let deleted = LocalVersion {
        fingerprint: None,
        deleted: true,
        edited_at_ms: 900,
        ..base.clone()
    };
    let edit = RemoteVersion {
        fingerprint: Some("ccc".into()),
        edited_at_ms: 800,
        device_id: "dev-c".into(),
        deleted: false,
    };
    assert_eq!(
        decide_merge(Some(&deleted), &edit, now),
        MergeDecision::PushLocal
    );
    let edit_newer = RemoteVersion {
        edited_at_ms: 950,
        ..edit.clone()
    };
    assert_eq!(
        decide_merge(Some(&deleted), &edit_newer, now),
        MergeDecision::ApplyRemote
    );

    // An absurd future clock is clamped and cannot win forever.
    let evil = LocalVersion {
        edited_at_ms: now + 100_000_000,
        device_id: "a-evil".into(),
        ..base.clone()
    };
    let normal = RemoteVersion {
        edited_at_ms: now + 10 * 60 * 1000,
        device_id: "z-normal".into(),
        ..remote_newer.clone()
    };
    assert_eq!(
        decide_merge(Some(&evil), &normal, now),
        MergeDecision::ApplyRemote
    );
    // The server stores a fixed clamped timestamp, so a later normal edit wins.
    let stored_remote = RemoteVersion {
        edited_at_ms: now + 5 * 60 * 1000,
        ..normal
    };
    let later = now + 10 * 60 * 1000;
    let later_local = LocalVersion {
        edited_at_ms: later,
        device_id: "a-evil".into(),
        ..base.clone()
    };
    assert_eq!(
        decide_merge(Some(&later_local), &stored_remote, later),
        MergeDecision::PushLocal
    );
    assert_eq!(clamp_timestamp(-5, now), 0);
    assert_eq!(clamp_timestamp(now + 999_999_999, now), now + 300_000);
}

#[test]
fn record_id_is_keyed_opaque_hmac() {
    let key = master(3);
    let ids = key.record_id_key();
    let a = ids.record_id("meal", "backup-1");
    let b = ids.record_id("meal", "backup-1");
    assert_eq!(a, b);
    assert_eq!(a.len(), 64);
    assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, ids.record_id("measurement", "backup-1"));
    assert_ne!(a, ids.record_id("meal", "backup-2"));
    assert!(!a.contains("backup-1"));
    let other = master(4).record_id_key();
    assert_ne!(a, other.record_id("meal", "backup-1"));
    // Record id key is independent from the payload data key.
    let data_key = key.data_key();
    let ciphertext = encrypt_record(&data_key, &a, 1, "user-a", b"x").unwrap();
    assert!(!ciphertext.contains(&a));
}

#[test]
fn scan_marks_added_edited_deleted_and_ignores_representation_changes() {
    let photos = TempDir::new("scan");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(1);
    let c = clock(100_000);
    let mut log = MealLog::open_in_memory().unwrap();
    assert!(log.set_setting("api_key", "secret-key").is_ok());
    let meal_id = add_meal(&mut log, "2026-12-18", 1_700_000_000, 300.0);
    log.upsert_measurement(&Measurement {
        date: "2026-12-18".into(),
        weight_kg: 70.0,
        waist_cm: None,
        neck_cm: None,
        hip_cm: None,
    })
    .unwrap();
    log.record_goal("2026-12-18", 1900.0).unwrap();
    log.save_exercise_log("2026-12-18", 0, "Sentadilla", Some(80.0), 7)
        .unwrap();
    log.save_custom_product(&product(500.0)).unwrap();
    log.save_profile(&profile(0.0)).unwrap();
    log.save_routine(&routine("Fuerza")).unwrap();
    log.set_setting("goal_kcal", "1900").unwrap();
    log.conn
        .execute(
            "UPDATE meal_items SET grams = 0.0 WHERE meal_id = ?1",
            rusqlite::params![meal_id],
        )
        .unwrap();

    let scan = {
        let mut engine = make_engine(&mut log, photos.path(), &transport, &master, "user-a", c.clone());
        engine.scan().unwrap()
    };
    // meal, measurement, goal, exercise, custom product, profile, routine, setting
    assert_eq!(scan.added, 8);
    assert_eq!(scan.deleted, 0);

    let second = {
        let mut engine = make_engine(&mut log, photos.path(), &transport, &master, "user-a", c.clone());
        engine.scan().unwrap()
    };
    assert_eq!(second.added, 0);
    assert_eq!(second.edited, 0);
    assert_eq!(second.deleted, 0);

    // Photo file presence/change and -0.0/0.0 representation do not count.
    std::fs::write(photos.path().join(format!("{meal_id}.dataurl")), b"photo").unwrap();
    log.conn
        .execute(
            "UPDATE meal_items SET grams = -0.0 WHERE meal_id = ?1",
            rusqlite::params![meal_id],
        )
        .unwrap();
    // Same profile with reordered JSON keys.
    let profile_json = serde_json::to_string(&profile(0.0)).unwrap();
    let reordered = "{\"target_weight_kg\":75.0,\"pace_kg_per_week\":0.5,\"goal\":\"lose\",\"activity_level\":\"moderate\",\"height_cm\":175.0,\"birth_date\":\"1990-01-01\",\"sex\":\"male\"}".to_string();
    assert!(profile_json.contains("birth_date"));
    log.set_setting("profile", &reordered).unwrap();
    let repr = {
        let mut engine = make_engine(&mut log, photos.path(), &transport, &master, "user-a", c.clone());
        engine.scan().unwrap()
    };
    assert_eq!(repr.added + repr.edited + repr.deleted, 0);

    log.conn
        .execute(
            "UPDATE meal_items SET kcal = 350.0 WHERE meal_id = ?1",
            rusqlite::params![meal_id],
        )
        .unwrap();
    log.delete_custom_product(&crate::barcode::Barcode::parse("3017620422003").unwrap())
        .unwrap();
    let edited = {
        let mut engine = make_engine(&mut log, photos.path(), &transport, &master, "user-a", c.clone());
        engine.scan().unwrap()
    };
    assert_eq!(edited.edited, 1);
    assert_eq!(edited.deleted, 1);

    // AI keys never become sync records.
    let state_count: i64 = log
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE kind = 'setting' AND local_id = 'api_key'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(state_count, 0);
}

#[tokio::test]
async fn first_link_cloud_wins_conflicts_and_empty_phone_creates_no_tombstones() {
    let photos_a = TempDir::new("link-a");
    let photos_b = TempDir::new("link-b");
    let photos_c = TempDir::new("link-c");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(2);
    let c = clock(100_000);

    let mut log_a = MealLog::open_in_memory().unwrap();
    let meal_a = add_meal(&mut log_a, "2026-12-18", 100, 300.0);
    let backup_a = meal_backup_id(&log_a, meal_a);
    log_a
        .upsert_measurement(&Measurement {
            date: "2026-12-18".into(),
            weight_kg: 70.0,
            waist_cm: None,
            neck_cm: None,
            hip_cm: None,
        })
        .unwrap();
    let outcome_a = link(
        &mut log_a,
        photos_a.path(),
        &transport,
        &master,
        "user-a",
        "token-a",
        c.clone(),
    )
    .await
    .unwrap();
    assert!(outcome_a.created_account);
    let cloud_after_a = transport.cloud_records("user-a");
    assert_eq!(cloud_after_a.len(), 2);
    assert!(cloud_after_a.iter().all(|r| !r.deleted));

    // Empty phone: union, no tombstones, no overwrite with defaults.
    let mut log_b = MealLog::open_in_memory().unwrap();
    let outcome_b = link(
        &mut log_b,
        photos_b.path(),
        &transport,
        &master,
        "user-a",
        "token-a",
        c.clone(),
    )
    .await
    .unwrap();
    assert!(!outcome_b.created_account);
    assert_eq!(log_b.meals_on("2026-12-18").unwrap().len(), 1);
    assert_eq!(log_b.list_measurements().unwrap().len(), 1);
    let cloud_after_b = transport.cloud_records("user-a");
    assert_eq!(cloud_after_b.len(), 2);
    assert!(cloud_after_b.iter().all(|r| !r.deleted));
    let pending_b: i64 = log_b
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE pending = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(pending_b, 0);

    // Phone with local conflicting data and extra new record: union, cloud wins conflict.
    let mut log_c = MealLog::open_in_memory().unwrap();
    {
        let tx = log_c.conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO meals (date, eaten_at_unix, backup_id) VALUES (?1, ?2, ?3)",
            rusqlite::params!["2026-12-18", 100_i64, backup_a],
        )
        .unwrap();
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g, unit)
             VALUES (?1, 0, 'Conflicto', 100, 999, 1, 1, 1, 'g')",
            rusqlite::params![id],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO measurements (date, weight_kg) VALUES ('2026-12-18', 99.0)",
            [],
        )
        .unwrap();
        tx.commit().unwrap();
    }
    let extra_c = add_meal(&mut log_c, "2026-12-19", 200, 450.0);
    let extra_backup = meal_backup_id(&log_c, extra_c);
    link(
        &mut log_c,
        photos_c.path(),
        &transport,
        &master,
        "user-a",
        "token-a",
        c.clone(),
    )
    .await
    .unwrap();
    let c_meals = log_c.meals_on("2026-12-18").unwrap();
    assert_eq!(c_meals[0].items[0].name, "Arroz");
    assert_eq!(c_meals[0].items[0].nutrients.kcal, 300.0);
    assert_eq!(
        log_c.list_measurements().unwrap()[0].weight_kg,
        70.0
    );
    assert!(log_c.meals_on("2026-12-19").unwrap().len() == 1);
    let cloud = transport.cloud_records("user-a");
    assert_eq!(cloud.len(), 3);
    let cloud_ids: Vec<String> = cloud.iter().map(|r| r.record_id.clone()).collect();
    let rk = master.record_id_key();
    assert!(cloud_ids.contains(&rk.record_id("meal", &extra_backup)));
}

#[tokio::test]
async fn delete_vs_edit_converges_with_last_write_wins() {
    let photos_a = TempDir::new("dw-a");
    let photos_b = TempDir::new("dw-b");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(5);
    let ca = clock(100_000);
    let cb = clock(100_000);

    let mut log_a = MealLog::open_in_memory().unwrap();
    let mut log_b = MealLog::open_in_memory().unwrap();
    let id_a = add_meal(&mut log_a, "2026-12-18", 100, 300.0);
    link(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    link(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();
    let id_b = log_b.meals_on("2026-12-18").unwrap()[0].id.unwrap();

    // Delete at 200_000 (A), edit at 300_000 (B): edit must survive.
    ca.store(200_000, Ordering::SeqCst);
    cb.store(300_000, Ordering::SeqCst);
    log_a.delete_meal(id_a).unwrap();
    log_b
        .conn
        .execute(
            "UPDATE meal_items SET kcal = 777.0 WHERE meal_id = ?1",
            rusqlite::params![id_b],
        )
        .unwrap();
    sync(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    sync(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();
    sync(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    assert_eq!(log_a.meals_on("2026-12-18").unwrap().len(), 1);
    assert_eq!(
        log_a.meals_on("2026-12-18").unwrap()[0].items[0].nutrients.kcal,
        777.0
    );

    // Edit at 350_000 (B), delete at 400_000 (A): tombstone must survive.
    ca.store(400_000, Ordering::SeqCst);
    cb.store(350_000, Ordering::SeqCst);
    log_b
        .conn
        .execute(
            "UPDATE meal_items SET kcal = 555.0 WHERE meal_id = ?1",
            rusqlite::params![id_b],
        )
        .unwrap();
    let id_a2 = log_a.meals_on("2026-12-18").unwrap()[0].id.unwrap();
    log_a.delete_meal(id_a2).unwrap();
    sync(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();
    sync(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    sync(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();
    assert!(log_a.meals_on("2026-12-18").unwrap().is_empty());
    assert!(log_b.meals_on("2026-12-18").unwrap().is_empty());
}

#[tokio::test]
async fn lost_push_answer_is_idempotent() {
    let photos = TempDir::new("lost");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(6);
    let c = clock(100_000);
    let mut log = MealLog::open_in_memory().unwrap();
    add_meal(&mut log, "2026-12-18", 100, 300.0);
    link(&mut log, photos.path(), &transport, &master, "user-a", "token-a", c.clone())
        .await
        .unwrap();
    add_meal(&mut log, "2026-12-19", 200, 400.0);
    transport.set_fault(|f| f.drop_next_push_answer = true);
    let err = sync(&mut log, photos.path(), &transport, &master, "user-a", "token-a", c.clone())
        .await
        .unwrap_err();
    assert!(matches!(err, SyncError::Transport(TransportError::Network)));
    let cloud_after_drop = transport.cloud_records("user-a");
    assert_eq!(cloud_after_drop.len(), 2);
    let last_seq = transport
        .state
        .lock()
        .unwrap()
        .accounts
        .get("user-a")
        .unwrap()
        .last_seq;
    let pending: i64 = log
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE pending = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(pending, 1);
    sync(&mut log, photos.path(), &transport, &master, "user-a", "token-a", c.clone())
        .await
        .unwrap();
    let cloud_after_retry = transport.cloud_records("user-a");
    assert_eq!(cloud_after_retry.len(), 2);
    assert_eq!(
        transport
            .state
            .lock()
            .unwrap()
            .accounts
            .get("user-a")
            .unwrap()
            .last_seq,
        last_seq
    );
    let pending: i64 = log
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE pending = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(pending, 0);
}

#[tokio::test]
async fn local_edit_between_scan_and_apply_is_not_lost() {
    let photos_a = TempDir::new("dur-a");
    let photos_b = TempDir::new("dur-b");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(7);
    let ca = clock(100_000);
    let cb = clock(100_000);
    let mut log_a = MealLog::open_in_memory().unwrap();
    let mut log_b = MealLog::open_in_memory().unwrap();
    add_meal(&mut log_a, "2026-12-18", 100, 300.0);
    link(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    link(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();

    // A pushes an edit with timestamp 200_000.
    ca.store(200_000, Ordering::SeqCst);
    let id_a = log_a.meals_on("2026-12-18").unwrap()[0].id.unwrap();
    log_a
        .conn
        .execute(
            "UPDATE meal_items SET kcal = 444.0 WHERE meal_id = ?1",
            rusqlite::params![id_a],
        )
        .unwrap();
    sync(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();

    // B scanned already; then edits locally without scanning, then applies page.
    cb.store(500_000, Ordering::SeqCst);
    let mut engine = make_engine(&mut log_b, photos_b.path(), &transport, &master, "user-a", cb.clone());
    engine.scan().unwrap();
    let id_b = engine.log.meals_on("2026-12-18").unwrap()[0].id.unwrap();
    engine
        .log
        .conn
        .execute(
            "UPDATE meal_items SET kcal = 888.0 WHERE meal_id = ?1",
            rusqlite::params![id_b],
        )
        .unwrap();
    let device_id = engine.device_id().unwrap();
    let (pulled, _applied, _skipped) = engine.pull_all("token-a", &device_id).await.unwrap();
    assert_eq!(pulled, 1);
    // Local edit survived the apply and is pending.
    assert_eq!(meal_kcal(engine.log, id_b), 888.0);
    let pending: i64 = engine
        .log
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE pending = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(pending, 1);
    drop(engine);
    sync(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();
    sync(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    assert_eq!(meal_kcal(&log_a, id_a), 888.0);
}

#[tokio::test]
async fn malicious_or_corrupt_remote_records_are_skipped_and_reported() {
    let photos_a = TempDir::new("bad-a");
    let photos_b = TempDir::new("bad-b");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(8);
    let c = clock(100_000);
    let mut log_a = MealLog::open_in_memory().unwrap();
    let meal_id = add_meal(&mut log_a, "2026-12-18", 100, 300.0);
    let valid_backup = meal_backup_id(&log_a, meal_id);
    link(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", c.clone())
        .await
        .unwrap();
    let rk = master.record_id_key();
    let dk = master.data_key();

    // 1. Malformed envelope.
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id: rk.record_id("meal", "bad-1"),
            seq: 2,
            edited_at_ms: 1000,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: 1,
            payload: Some("{not-json".into()),
        },
    );
    // 2. Envelope encrypted for another user.
    let cross_user = encrypt_record(
        &dk,
        &rk.record_id("meal", "bad-2"),
        1,
        "user-other",
        b"{}",
    )
    .unwrap();
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id: rk.record_id("meal", "bad-2"),
            seq: 3,
            edited_at_ms: 1000,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: 1,
            payload: Some(cross_user),
        },
    );
    // 3. Valid ciphertext moved to another id / mismatched payload local id.
    let moved_payload = {
        let payload_local = "moved-local";
        let canonical = make_canonical_record(
            RecordKind::Meal,
            payload_local,
            serde_json::to_value(crate::backup::BackupMeal {
                id: payload_local.into(),
                date: "2026-12-18".into(),
                eaten_at_unix: 1,
                items: vec![food("Arroz", 100.0, 200.0)],
                photo: None,
            })
            .unwrap(),
        )
        .unwrap();
        let wrong_record_id = rk.record_id("meal", "other-local");
        encrypt_record(
            &dk,
            &wrong_record_id,
            RECORD_SCHEMA_VERSION,
            "user-a",
            &canonical.bytes,
        )
        .unwrap()
    };
    let wrong_id = rk.record_id("meal", "other-local");
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id: wrong_id,
            seq: 4,
            edited_at_ms: 1000,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: 1,
            payload: Some(moved_payload),
        },
    );
    // 4. Disallowed setting attempt (api_key).
    let api_key_payload = make_canonical_record(
        RecordKind::Setting,
        "api_key",
        serde_json::Value::String("evil-key".into()),
    )
    .unwrap();
    let api_key_id = rk.record_id("setting", "api_key");
    let api_key_envelope = encrypt_record(
        &dk,
        &api_key_id,
        RECORD_SCHEMA_VERSION,
        "user-a",
        &api_key_payload.bytes,
    )
    .unwrap();
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id: api_key_id,
            seq: 5,
            edited_at_ms: 1000,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: 1,
            payload: Some(api_key_envelope),
        },
    );
    // 5. Absurd meal values (valid envelope/id, invalid payload).
    let absurd_local = valid_backup.clone();
    let absurd_payload = make_canonical_record(
        RecordKind::Meal,
        &absurd_local,
        serde_json::to_value(crate::backup::BackupMeal {
            id: absurd_local.clone(),
            date: "2026-12-18".into(),
            eaten_at_unix: 1,
            items: vec![food("Arroz", -5.0, 1.0)],
            photo: None,
        })
        .unwrap(),
    )
    .unwrap();
    // Re-encrypt under the valid record id would overwrite seq1; use a new id.
    let absurd_id = rk.record_id("meal", "absurd-local");
    let absurd_env = encrypt_record(
        &dk,
        &absurd_id,
        RECORD_SCHEMA_VERSION,
        "user-a",
        &absurd_payload.bytes,
    )
    .unwrap();
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id: absurd_id,
            seq: 6,
            edited_at_ms: 1000,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: 1,
            payload: Some(absurd_env),
        },
    );
    // 6. Newer schema record must stay on the server.
    let future_id = rk.record_id("meal", "future-local");
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id: future_id.clone(),
            seq: 7,
            edited_at_ms: 1000,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: RECORD_SCHEMA_VERSION + 1,
            payload: Some("future".into()),
        },
    );
    // 7. Corrupt record reusing the local id but wrong opaque id must not delete local meal.
    let corrupt_same_local = {
        let canonical = make_canonical_record(
            RecordKind::Meal,
            &valid_backup,
            serde_json::to_value(crate::backup::BackupMeal {
                id: valid_backup.clone(),
                date: "2026-12-18".into(),
                eaten_at_unix: 1,
                items: vec![food("Arroz", 100.0, 200.0)],
                photo: None,
            })
            .unwrap(),
        )
        .unwrap();
        let some_other_id = rk.record_id("meal", "some-other");
        encrypt_record(&dk, &some_other_id, 1, "user-a", &canonical.bytes).unwrap()
    };
    let corrupt_id = rk.record_id("meal", "some-other");
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id: corrupt_id,
            seq: 8,
            edited_at_ms: 1000,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: 1,
            payload: Some(corrupt_same_local),
        },
    );

    let mut log_b = MealLog::open_in_memory().unwrap();
    let outcome = link(
        &mut log_b,
        photos_b.path(),
        &transport,
        &master,
        "user-a",
        "token-a",
        c.clone(),
    )
    .await
    .unwrap();
    assert_eq!(log_b.meals_on("2026-12-18").unwrap().len(), 1);
    assert_eq!(
        log_b.meals_on("2026-12-18").unwrap()[0].items[0].nutrients.kcal,
        300.0
    );
    assert_eq!(log_b.get_setting("api_key").unwrap(), None);
    let reasons: Vec<SkipReason> = outcome
        .report
        .skipped
        .iter()
        .map(|s| s.reason.clone())
        .collect();
    assert!(reasons.iter().any(|r| matches!(r, SkipReason::BadEnvelope)));
    assert!(reasons.iter().any(|r| matches!(r, SkipReason::WrongRecordId)));
    assert!(reasons.iter().any(|r| matches!(r, SkipReason::InvalidPayload)));
    assert!(
        reasons
            .iter()
            .any(|r| matches!(r, SkipReason::UnsupportedSchema(v) if *v == RECORD_SCHEMA_VERSION + 1))
    );
    // Newer schema record remains on server untouched.
    assert!(
        transport
            .cloud_records("user-a")
            .iter()
            .any(|r| r.record_id == future_id && r.schema_version == RECORD_SCHEMA_VERSION + 1)
    );
}

#[tokio::test]
async fn ai_keys_never_leave_and_remote_cannot_write_disallowed_settings() {
    let photos_a = TempDir::new("keys-a");
    let photos_b = TempDir::new("keys-b");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(9);
    let c = clock(100_000);
    let secrets = [
        "planted-gemini-key-abc",
        "planted-openai-key-def",
        "planted-anthropic-key-ghi",
    ];
    let mut log_a = MealLog::open_in_memory().unwrap();
    log_a.set_setting("api_key", secrets[0]).unwrap();
    log_a.set_setting("api_key_openai", secrets[1]).unwrap();
    log_a.set_setting("api_key_anthropic", secrets[2]).unwrap();
    log_a.set_setting("tutorial", "3").unwrap();
    log_a.set_setting("goal_kcal", "1900").unwrap();
    add_meal(&mut log_a, "2026-12-18", 100, 300.0);
    link(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", c.clone())
        .await
        .unwrap();

    let rk = master.record_id_key();
    let dk = master.data_key();
    let cloud = transport.cloud_records("user-a");
    assert_eq!(cloud.len(), 2);
    assert!(
        cloud
            .iter()
            .all(|r| r.record_id != rk.record_id("setting", "api_key"))
    );
    let pushed = transport.state.lock().unwrap().sent_history.clone();
    assert!(!pushed.is_empty());
    for record in &pushed {
        if let Some(payload) = &record.payload {
            for secret in secrets {
                assert!(!payload.contains(secret));
            }
            let plain = crate::cloud_crypto::decrypt_record(
                &dk,
                &record.record_id,
                record.schema_version,
                "user-a",
                payload,
            )
            .unwrap();
            let text = String::from_utf8(plain).unwrap();
            for secret in secrets {
                assert!(!text.contains(secret));
            }
            assert!(!text.contains("api_key"));
            assert!(!text.contains("\"tutorial\""));
        }
    }

    // Inject a valid remote attempt to write api_key.
    let mut log_b = MealLog::open_in_memory().unwrap();
    log_b.set_setting("api_key", "local-secret").unwrap();
    let payload = make_canonical_record(
        RecordKind::Setting,
        "api_key",
        serde_json::Value::String("remote-evil".into()),
    )
    .unwrap();
    let id = rk.record_id("setting", "api_key");
    let env = encrypt_record(
        &dk,
        &id,
        RECORD_SCHEMA_VERSION,
        "user-a",
        &payload.bytes,
    )
    .unwrap();
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id: id,
            seq: 3,
            edited_at_ms: 50_000,
            device_id: "evil".into(),
            deleted: false,
            schema_version: 1,
            payload: Some(env),
        },
    );
    let outcome = link(
        &mut log_b,
        photos_b.path(),
        &transport,
        &master,
        "user-a",
        "token-a",
        c.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        log_b.get_setting("api_key").unwrap().as_deref(),
        Some("local-secret")
    );
    assert!(
        outcome
            .report
            .skipped
            .iter()
            .any(|s| s.reason == SkipReason::InvalidPayload)
    );
    // Only allowlisted setting keys are synced.
    assert!(!SETTINGS_ALLOWLIST.contains(&"api_key"));
    assert!(!SETTINGS_ALLOWLIST.contains(&"tutorial"));
}

#[tokio::test]
async fn remote_meal_update_keeps_photo_and_deletion_removes_it() {
    let photos_a = TempDir::new("photo-a");
    let photos_b = TempDir::new("photo-b");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(10);
    let ca = clock(100_000);
    let cb = clock(100_000);
    let mut log_a = MealLog::open_in_memory().unwrap();
    let mut log_b = MealLog::open_in_memory().unwrap();
    add_meal(&mut log_a, "2026-12-18", 100, 300.0);
    link(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    link(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();
    let id_b = log_b.meals_on("2026-12-18").unwrap()[0].id.unwrap();
    let photo_b = photos_b.path().join(format!("{id_b}.dataurl"));
    std::fs::write(&photo_b, b"local-photo").unwrap();

    // Update from A keeps B's photo.
    ca.store(200_000, Ordering::SeqCst);
    let id_a = log_a.meals_on("2026-12-18").unwrap()[0].id.unwrap();
    log_a
        .conn
        .execute(
            "UPDATE meal_items SET kcal = 333.0 WHERE meal_id = ?1",
            rusqlite::params![id_a],
        )
        .unwrap();
    sync(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    sync(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();
    assert_eq!(meal_kcal(&log_b, id_b), 333.0);
    assert!(photo_b.exists());

    // Delete from A removes B's local meal and its photo file.
    ca.store(300_000, Ordering::SeqCst);
    log_a.delete_meal(id_a).unwrap();
    sync(&mut log_a, photos_a.path(), &transport, &master, "user-a", "token-a", ca.clone())
        .await
        .unwrap();
    sync(&mut log_b, photos_b.path(), &transport, &master, "user-a", "token-a", cb.clone())
        .await
        .unwrap();
    assert!(log_b.meals_on("2026-12-18").unwrap().is_empty());
    assert!(!photo_b.exists());
}

#[tokio::test]
async fn wrong_phrase_is_rejected_before_syncing() {
    let photos_a = TempDir::new("wrong-a");
    let photos_b = TempDir::new("wrong-b");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let good = master(11);
    let bad = master(12);
    let c = clock(100_000);
    let mut log_a = MealLog::open_in_memory().unwrap();
    add_meal(&mut log_a, "2026-12-18", 100, 300.0);
    link(&mut log_a, photos_a.path(), &transport, &good, "user-a", "token-a", c.clone())
        .await
        .unwrap();
    let mut log_b = MealLog::open_in_memory().unwrap();
    let err = link(
        &mut log_b,
        photos_b.path(),
        &transport,
        &bad,
        "user-a",
        "token-a",
        c.clone(),
    )
    .await
    .unwrap_err();
    assert!(matches!(
        err,
        SyncError::WrongRecoveryPhrase | SyncError::WrongAccountSalt
    ));
    assert!(log_b.meals_on("2026-12-18").unwrap().is_empty());

    // Same salt, different phrase: fails the key-check envelope specifically.
    let wrong_phrase_same_salt =
        test_master_key([99; 32], good.account_salt());
    let photos_c = TempDir::new("wrong-c");
    let mut log_c = MealLog::open_in_memory().unwrap();
    let err = link(
        &mut log_c,
        photos_c.path(),
        &transport,
        &wrong_phrase_same_salt,
        "user-a",
        "token-a",
        c.clone(),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, SyncError::WrongRecoveryPhrase));
    assert!(log_c.meals_on("2026-12-18").unwrap().is_empty());
}

#[tokio::test]
async fn unlink_and_delete_account_keep_local_data() {
    let photos = TempDir::new("unlink");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(13);
    let c = clock(100_000);
    let mut log = MealLog::open_in_memory().unwrap();
    add_meal(&mut log, "2026-12-18", 100, 300.0);
    link(&mut log, photos.path(), &transport, &master, "user-a", "token-a", c.clone())
        .await
        .unwrap();
    {
        let mut engine = make_engine(&mut log, photos.path(), &transport, &master, "user-a", c.clone());
        engine.unlink_account().unwrap();
    }
    assert_eq!(log.meals_on("2026-12-18").unwrap().len(), 1);
    for table in ["sync_state", "sync_meta"] {
        let count: i64 = log
            .conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0, "{table} should be empty");
    }

    link(&mut log, photos.path(), &transport, &master, "user-a", "token-a", c.clone())
        .await
        .unwrap();
    {
        let mut engine = make_engine(&mut log, photos.path(), &transport, &master, "user-a", c.clone());
        engine.delete_account("token-a").await.unwrap();
    }
    assert_eq!(log.meals_on("2026-12-18").unwrap().len(), 1);
    assert!(transport.cloud_records("user-a").is_empty());
    assert!(
        !transport
            .state
            .lock()
            .unwrap()
            .accounts
            .contains_key("user-a")
    );
}

#[test]
fn old_database_is_upgraded_additively() {
    let dir = TempDir::new("old-db");
    let path = dir.path().join("soma.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE meals (id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL, eaten_at_unix INTEGER NOT NULL);
             CREATE TABLE meal_items (id INTEGER PRIMARY KEY AUTOINCREMENT, meal_id INTEGER NOT NULL, position INTEGER NOT NULL, name TEXT NOT NULL, grams REAL NOT NULL, kcal REAL NOT NULL, protein_g REAL NOT NULL, carbs_g REAL NOT NULL, fat_g REAL NOT NULL);
             CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO meals (date, eaten_at_unix) VALUES ('2026-12-18', 100);
             INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g) VALUES (1, 0, 'Avena', 80, 300, 10, 50, 6);
             INSERT INTO settings (key, value) VALUES ('api_key', 'old-secret'), ('goal_kcal', '1900');",
        )
        .unwrap();
    }
    let log = MealLog::open(&path).unwrap();
    let meal_count: i64 = log
        .conn
        .query_row("SELECT COUNT(*) FROM meals", [], |row| row.get(0))
        .unwrap();
    assert_eq!(meal_count, 1);
    let backup_id: String = log
        .conn
        .query_row("SELECT backup_id FROM meals WHERE id = 1", [], |row| row.get(0))
        .unwrap();
    assert!(!backup_id.is_empty());
    assert_eq!(
        log.get_setting("api_key").unwrap().as_deref(),
        Some("old-secret")
    );
    for table in ["sync_state", "sync_meta"] {
        let count: i64 = log
            .conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
    let snapshot = load_snapshot(&log).unwrap();
    assert!(
        snapshot
            .records
            .contains_key(&(RecordKind::Meal, backup_id))
    );
}

#[test]
fn scan_of_two_thousand_meals_is_cheap() {
    let photos = TempDir::new("perf");
    let transport = InMemoryTransport::new();
    let master = master(14);
    let c = clock(100_000);
    let mut log = MealLog::open_in_memory().unwrap();
    {
        let tx = log.conn.transaction().unwrap();
        for i in 0..2000 {
            let date = format!("2026-{:02}-{:02}", (i % 12) + 1, (i % 28) + 1);
            let backup_id = format!("{:032x}", i + 1);
            tx.execute(
                "INSERT INTO meals (date, eaten_at_unix, backup_id) VALUES (?1, ?2, ?3)",
                rusqlite::params![date, 1_700_000_000_i64 + i, backup_id],
            )
            .unwrap();
            let id = tx.last_insert_rowid();
            for (pos, (name, kcal)) in [("Arroz", 300.0), ("Pollo", 250.0)]
                .iter()
                .enumerate()
            {
                tx.execute(
                    "INSERT INTO meal_items (meal_id, position, name, grams, kcal, protein_g, carbs_g, fat_g, unit)
                     VALUES (?1, ?2, ?3, 100, ?4, 10, 20, 5, 'g')",
                    rusqlite::params![id, pos as i64, name, kcal],
                )
                .unwrap();
            }
        }
        tx.commit().unwrap();
    }
    let first = {
        let mut engine = make_engine(&mut log, photos.path(), &transport, &master, "user-a", c.clone());
        let start = Instant::now();
        let report = engine.scan().unwrap();
        let elapsed = start.elapsed();
        eprintln!("first scan of 2000 meals (writes state): {elapsed:?}");
        assert_eq!(report.added, 2000);
        elapsed
    };
    let second = {
        let mut engine = make_engine(&mut log, photos.path(), &transport, &master, "user-a", c.clone());
        let start = Instant::now();
        let report = engine.scan().unwrap();
        let elapsed = start.elapsed();
        eprintln!("steady scan of 2000 meals: {elapsed:?}");
        assert_eq!(report.added + report.edited + report.deleted, 0);
        elapsed
    };
    assert!(first.as_secs() < 20);
    assert!(second.as_secs() < 10);
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0
    }
    fn pick(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[tokio::test]
async fn random_operations_converge_across_three_devices() {
    let photos: Vec<TempDir> = (0..3).map(|i| TempDir::new(&format!("rand-{i}"))).collect();
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let master = master(15);
    let shared_clock = Arc::new(AtomicI64::new(1_000_000));
    let shared_counter = shared_clock.clone();
    let clock_fn = move || shared_counter.fetch_add(1, Ordering::SeqCst);
    let mut logs: Vec<MealLog> = (0..3)
        .map(|_| MealLog::open_in_memory().unwrap())
        .collect();
    for (i, log) in logs.iter_mut().enumerate() {
        let mut engine = SyncEngine::with_clock(
            log,
            photos[i].path(),
            &transport,
            &master,
            "user-a",
            &clock_fn,
        );
        engine.link_account("token-a", &consent()).await.unwrap();
    }

    let mut rng = Lcg(0xC0FFEE);
    let mut device_ids: Vec<Vec<i64>> = vec![Vec::new(), Vec::new(), Vec::new()];
    for step in 0..90 {
        let device = (rng.pick(3)) as usize;
        let op = rng.pick(10);
        let log = &mut logs[device];
        match op {
            0 => {
                let id = add_meal(
                    log,
                    "2026-12-18",
                    1_700_000_000 + step * 100,
                    200.0 + (rng.pick(500) as f64),
                );
                device_ids[device].push(id);
            }
            1 => {
                if let Some(id) = device_ids[device].last().copied() {
                    if log.delete_meal(id).is_ok() && !log.meals_on("2026-12-18").unwrap().is_empty() {
                        // keep id list only as hint; SQL updates below check existence
                    }
                    device_ids[device].pop();
                }
            }
            2 => {
                let kcal = 300.0 + rng.pick(300) as f64;
                let rows: Vec<i64> = {
                    let mut stmt = log.conn.prepare("SELECT id FROM meals WHERE date = '2026-12-18'").unwrap();
                    let mapped = stmt.query_map([], |r| r.get(0)).unwrap();
                    mapped.map(Result::unwrap).collect()
                };
                if let Some(id) = rows.get((rng.pick(rows.len().max(1) as u64)) as usize) {
                    log.conn
                        .execute(
                            "UPDATE meal_items SET kcal = ?1 WHERE meal_id = ?2",
                            rusqlite::params![kcal, id],
                        )
                        .unwrap();
                }
            }
            3 => {
                let day = rng.pick(10) + 1;
                let date = format!("2026-01-{day:02}");
                log.upsert_measurement(&Measurement {
                    date,
                    weight_kg: 60.0 + rng.pick(30) as f64,
                    waist_cm: None,
                    neck_cm: None,
                    hip_cm: None,
                })
                .unwrap();
            }
            4 => {
                let day = rng.pick(10) + 1;
                let date = format!("2026-01-{day:02}");
                log.record_goal(&date, 1500.0 + rng.pick(800) as f64)
                    .unwrap();
            }
            5 => {
                let day = rng.pick(5);
                let kg = Some(20.0 + rng.pick(80) as f64);
                log.save_exercise_log(
                    "2026-12-18",
                    day as u8,
                    if rng.pick(2) == 0 { "Sentadilla" } else { "Press banca" },
                    kg,
                    (rng.pick(1024)) as u16,
                )
                .unwrap();
            }
            6 => {
                log.save_custom_product(&product(400.0 + rng.pick(200) as f64))
                    .unwrap();
            }
            7 => {
                let height = 160.0 + rng.pick(30) as f64;
                log.save_profile(&profile(height - 175.0)).unwrap();
            }
            8 => {
                let name = format!("Rutina {}", rng.pick(3));
                log.save_routine(&routine(&name)).unwrap();
            }
            _ => {
                let key = SETTINGS_ALLOWLIST[rng.pick(SETTINGS_ALLOWLIST.len() as u64) as usize];
                let value = match key {
                    "goal_kcal" => format!("{}", 1500 + rng.pick(1000)),
                    "adaptive" | "web_research" => {
                        if rng.pick(2) == 0 { "true" } else { "false" }.to_string()
                    }
                    "provider" => "gemini".to_string(),
                    "model" | "model_openai" | "model_anthropic" => "m".to_string(),
                    _ => "model".to_string(),
                };
                log.set_setting(key, &value).unwrap();
            }
        }

        // Scan cheaply after each save, sometimes sync with injected faults.
        {
            let mut engine = SyncEngine::with_clock(
                log,
                photos[device].path(),
                &transport,
                &master,
                "user-a",
                &clock_fn,
            );
            let _ = engine.scan().unwrap();
        }
        if rng.pick(3) == 0 {
            if rng.pick(5) == 0 {
                transport.set_fault(|f| f.drop_next_push_answer = true);
            }
            if rng.pick(7) == 0 {
                transport.set_fault(|f| {
                    f.reverse_push = true;
                    f.reverse_pull = true;
                });
            }
            let mut engine = SyncEngine::with_clock(
                log,
                photos[device].path(),
                &transport,
                &master,
                "user-a",
                &clock_fn,
            );
            let result = engine.sync_once("token-a").await;
            if let Err(err) = result {
                assert!(matches!(err, SyncError::Transport(TransportError::Network)));
            }
        }
    }

    // Finish with clean syncs on every device until stable.
    transport.set_fault(|f| {
        f.drop_next_push_answer = false;
        f.reverse_push = false;
        f.reverse_pull = false;
    });
    for _ in 0..4 {
        for (i, log) in logs.iter_mut().enumerate() {
            let mut engine = SyncEngine::with_clock(
                log,
                photos[i].path(),
                &transport,
                &master,
                "user-a",
                &clock_fn,
            );
            engine.sync_once("token-a").await.unwrap();
        }
    }

    let snapshots: Vec<_> = logs
        .iter()
        .map(|log| {
            let snap = load_snapshot(log).unwrap();
            let mut map = HashMap::new();
            for (key, rec) in snap.records {
                map.insert(key, rec.fingerprint);
            }
            map
        })
        .collect();
    for i in 1..snapshots.len() {
        if snapshots[0] != snapshots[i] {
            let only_left: Vec<_> = snapshots[0]
                .keys()
                .filter(|k| !snapshots[i].contains_key(*k))
                .collect();
            let only_right: Vec<_> = snapshots[i]
                .keys()
                .filter(|k| !snapshots[0].contains_key(*k))
                .collect();
            eprintln!("only device 0: {only_left:?}");
            eprintln!("only device {i}: {only_right:?}");
            for (d, log) in logs.iter().enumerate() {
                let pending: i64 = log
                    .conn
                    .query_row(
                        "SELECT COUNT(*) FROM sync_state WHERE pending = 1",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                eprintln!("device {d} pending={pending}");
            }
        }
        assert_eq!(
            snapshots[0], snapshots[i],
            "device 0 and device {i} did not converge"
        );
    }
}

#[tokio::test]
async fn schema_change_pulls_again_what_the_old_app_skipped_without_losing_local_edits() {
    let photos = TempDir::new("schema");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let key = master(7);
    let c = clock(1_000_000);
    let mut log = MealLog::open_in_memory().unwrap();
    let edited = add_meal(&mut log, "2026-12-18", 1, 100.0);
    let deleted = add_meal(&mut log, "2026-12-18", 2, 150.0);
    link(&mut log, photos.path(), &transport, &key, "user-a", "token-a", c.clone())
        .await
        .unwrap();

    // A record the previous version could not read, already behind the cursor.
    let canonical = make_canonical_record(
        RecordKind::Meal,
        "from-newer-app",
        serde_json::to_value(crate::backup::BackupMeal {
            id: "from-newer-app".into(),
            date: "2026-12-19".into(),
            eaten_at_unix: 5,
            items: vec![food("Pan", 50.0, 130.0)],
            photo: None,
        })
        .unwrap(),
    )
    .unwrap();
    let record_id = key.record_id_key().record_id("meal", "from-newer-app");
    let payload = encrypt_record(
        &key.data_key(),
        &record_id,
        RECORD_SCHEMA_VERSION,
        "user-a",
        &canonical.bytes,
    )
    .unwrap();
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id,
            seq: 50,
            edited_at_ms: 900_000,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: RECORD_SCHEMA_VERSION,
            payload: Some(payload),
        },
    );
    log.conn
        .execute_batch(
            "UPDATE sync_meta SET value = '50' WHERE key = 'cursor';
             UPDATE sync_meta SET value = '0' WHERE key = 'schema_version';",
        )
        .unwrap();
    // Offline changes made right before the upgrade.
    c.store(2_000_000, Ordering::SeqCst);
    log.conn
        .execute("UPDATE meal_items SET kcal = 111 WHERE meal_id = ?1", [edited])
        .unwrap();
    log.delete_meal(deleted).unwrap();

    sync(&mut log, photos.path(), &transport, &key, "user-a", "token-a", c.clone())
        .await
        .unwrap();
    assert_eq!(log.meals_on("2026-12-19").unwrap().len(), 1);
    assert_eq!(meal_kcal(&log, edited), 111.0);
    assert_eq!(log.meals_on("2026-12-18").unwrap().len(), 1);

    let again = sync(&mut log, photos.path(), &transport, &key, "user-a", "token-a", c)
        .await
        .unwrap();
    assert_eq!((again.pulled, again.pushed, again.rounds), (0, 0, 1));
}

#[tokio::test]
async fn oversized_record_is_reported_and_does_not_block_or_spin() {
    let photos = TempDir::new("oversize");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let key = master(8);
    let c = clock(1_000_000);
    let mut log = MealLog::open_in_memory().unwrap();
    let huge = add_meal(&mut log, "2026-12-18", 1, 100.0);
    log.conn
        .execute(
            "UPDATE meal_items SET name = ?1 WHERE meal_id = ?2",
            rusqlite::params!["x".repeat(300), huge],
        )
        .unwrap();
    for i in 0..3 {
        add_meal(&mut log, "2026-12-19", 10 + i, 200.0);
    }
    // Real records are far below the server limit, so lower it for the test.
    let limit = 600;
    let outcome = {
        let mut engine =
            make_engine(&mut log, photos.path(), &transport, &key, "user-a", c.clone());
        engine.max_payload_bytes = limit;
        engine.link_account("token-a", &consent()).await.unwrap()
    };
    assert!(outcome.report.rounds < super::MAX_SYNC_ROUNDS);
    let huge_id = key
        .record_id_key()
        .record_id("meal", &meal_backup_id(&log, huge));
    let stored = |id: &str| {
        transport
            .cloud_records("user-a")
            .iter()
            .any(|record| record.record_id == id)
    };
    assert!(transport.cloud_records("user-a").len() >= 3);
    assert!(!stored(&huge_id));
    assert!(
        outcome
            .report
            .skipped
            .iter()
            .all(|s| s.record_id == huge_id && s.reason == SkipReason::TooLarge)
            && !outcome.report.skipped.is_empty()
    );

    let again = {
        let mut engine =
            make_engine(&mut log, photos.path(), &transport, &key, "user-a", c.clone());
        engine.max_payload_bytes = limit;
        engine.sync_once("token-a").await.unwrap()
    };
    assert_eq!((again.rounds, again.pushed), (1, 0));
    // The meal stays on the phone and syncs once it fits.
    assert_eq!(log.meals_on("2026-12-18").unwrap().len(), 1);
    log.conn
        .execute("UPDATE meal_items SET name = 'Arroz' WHERE meal_id = ?1", [huge])
        .unwrap();
    sync(&mut log, photos.path(), &transport, &key, "user-a", "token-a", c)
        .await
        .unwrap();
    assert!(stored(&huge_id));
}

#[tokio::test]
async fn corrupt_cloud_copy_of_a_local_record_does_not_spin() {
    let photos = TempDir::new("corrupt-conflict");
    let transport = InMemoryTransport::new();
    transport.add_user("token-a", "user-a");
    let key = master(9);
    let c = clock(1_000_000);
    let mut log = MealLog::open_in_memory().unwrap();
    let id = add_meal(&mut log, "2026-12-18", 1, 100.0);
    link(&mut log, photos.path(), &transport, &key, "user-a", "token-a", c.clone())
        .await
        .unwrap();
    let record_id = key
        .record_id_key()
        .record_id("meal", &meal_backup_id(&log, id));
    transport.inject_record(
        "user-a",
        RemoteRecord {
            record_id,
            seq: 40,
            edited_at_ms: 1,
            device_id: "dev-x".into(),
            deleted: false,
            schema_version: RECORD_SCHEMA_VERSION,
            payload: Some("garbage".into()),
        },
    );
    c.store(2_000_000, Ordering::SeqCst);
    log.conn
        .execute("UPDATE meal_items SET kcal = 111 WHERE meal_id = ?1", [id])
        .unwrap();
    let report = sync(&mut log, photos.path(), &transport, &key, "user-a", "token-a", c)
        .await
        .unwrap();
    assert!(report.rounds <= 2, "rounds: {}", report.rounds);
    assert_eq!(meal_kcal(&log, id), 111.0);
}

#[test]
fn push_batches_respect_count_and_bytes_and_keep_every_record() {
    let entry = |size: usize| {
        (
            PushRecord {
                record_id: "r".into(),
                base_seq: 0,
                edited_at_ms: 1,
                device_id: "d".into(),
                deleted: false,
                schema_version: 1,
                payload: Some("x".repeat(size)),
            },
            super::SyncStateRow {
                kind: RecordKind::Meal,
                local_id: "l".into(),
                record_id: "r".into(),
                fingerprint: None,
                seq: None,
                edited_at_ms: 1,
                device_id: "d".into(),
                pending: true,
                deleted: false,
                schema_version: 1,
            },
        )
    };
    assert!(super::push_batches(&[]).is_empty());
    let small: Vec<_> = (0..205).map(|_| entry(10)).collect();
    let sizes: Vec<_> = super::push_batches(&small).iter().map(|b| b.len()).collect();
    assert_eq!(sizes, [100, 100, 5]);
    let big: Vec<_> = (0..9).map(|_| entry(super::MAX_PAYLOAD_BYTES)).collect();
    let sizes: Vec<_> = super::push_batches(&big).iter().map(|b| b.len()).collect();
    assert_eq!(sizes, [4, 4, 1]);
}
