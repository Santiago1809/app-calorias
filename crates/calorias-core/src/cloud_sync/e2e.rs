use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use super::transport::{CloudTransport, SupabaseTransport, TransportError};
use super::{ConsentInfo, SyncEngine, SyncError};
use crate::adapters::sqlite::MealLog;
use crate::cloud_crypto::{
    RecoveryPhrase, derive_master_key, generate_account_salt,
};
use crate::domain::{FoodItem, Meal, Nutrients, PortionUnit};
use crate::plan::{ActivityLevel, Goal, Measurement, Profile, Sex};

static E2E_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let n = E2E_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "soma-e2e-sync-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn consent() -> ConsentInfo {
    ConsentInfo {
        consent_version: "v1-e2e".into(),
        consent_at_unix_ms: 1_700_000_000_000,
        adult_confirmed: true,
    }
}

async fn signup_token(
    client: &reqwest::Client,
    url: &str,
    anon_key: &str,
    email: &str,
    password: &str,
) -> Result<String, String> {
    let response = client
        .post(format!("{url}/auth/v1/signup"))
        .header("apikey", anon_key)
        .header("Content-Type", "application/json")
        .json(&serde_json::json!({ "email": email, "password": password }))
        .send()
        .await
        .map_err(|e| format!("signup network error: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("signup failed with status {status}"));
    }
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let Some(token) = value.get("access_token").and_then(Value::as_str) {
        return Ok(token.to_string());
    }
    // Some local configs require password grant after signup.
    let response = client
        .post(format!("{url}/auth/v1/token?grant_type=password"))
        .header("apikey", anon_key)
        .header("Content-Type", "application/json")
        .json(&serde_json::json!({ "email": email, "password": password }))
        .send()
        .await
        .map_err(|e| format!("token network error: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("token failed with status {status}"));
    }
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    value
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "auth response missing access_token".to_string())
}

fn add_meal(log: &mut MealLog, date: &str, kcal: f64) -> i64 {
    log.add_meal(&Meal {
        id: None,
        date: date.into(),
        eaten_at_unix: 1_700_000_000,
        items: vec![FoodItem {
            name: "Arroz".into(),
            grams: 100.0,
            nutrients: Nutrients {
                kcal,
                protein_g: 2.0,
                carbs_g: 30.0,
                fat_g: 1.0,
            },
            unit: PortionUnit::G,
            source: None,
        }],
    })
    .unwrap()
}

#[tokio::test]
#[ignore = "requires local Supabase; run supabase/tests/run_e2e.sh"]
async fn e2e_real_adapter_two_local_users() {
    let url = std::env::var("SOMA_SUPABASE_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:54321".to_string());
    let anon_key = std::env::var("SOMA_SUPABASE_ANON_KEY")
        .expect("SOMA_SUPABASE_ANON_KEY must be set (see supabase/tests/run_e2e.sh)");
    let transport = SupabaseTransport::new(&url, &anon_key).expect("transport config");
    let client = crate::http::client_builder().build().unwrap();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let password = "soma-e2e-password-123";
    let email_a = format!("soma-e2e-{stamp}-a@example.test");
    let email_b = format!("soma-e2e-{stamp}-b@example.test");
    let token_a = signup_token(&client, &url, &anon_key, &email_a, password)
        .await
        .unwrap();
    let token_b = signup_token(&client, &url, &anon_key, &email_b, password)
        .await
        .unwrap();

    // Real KDF runs only in this ignored test (slow in debug builds).
    let phrase_a = RecoveryPhrase::generate().unwrap();
    let salt_a = generate_account_salt().unwrap();
    let master_a = derive_master_key(&phrase_a, &salt_a).unwrap();
    let phrase_b = RecoveryPhrase::generate().unwrap();
    let salt_b = generate_account_salt().unwrap();
    let master_b = derive_master_key(&phrase_b, &salt_b).unwrap();

    let photos_a1 = TempDir::new();
    let photos_a2 = TempDir::new();
    let photos_b = TempDir::new();
    let photos_a3 = TempDir::new();

    // User A device 1 creates account and syncs data, including a local AI key.
    let mut log_a1 = MealLog::open_in_memory().unwrap();
    add_meal(&mut log_a1, "2026-12-18", 300.0);
    log_a1.set_setting("goal_kcal", "1900").unwrap();
    log_a1.set_setting("api_key", "e2e-local-secret").unwrap();
    {
        let mut engine = SyncEngine::new(
            &mut log_a1,
            photos_a1.path(),
            &transport,
            &master_a,
            "e2e-user-a",
        );
        let outcome = engine.link_account(&token_a, &consent()).await.unwrap();
        assert!(outcome.created_account);
        assert_eq!(engine.sync_once(&token_a).await.unwrap().skipped.len(), 0);
    }
    let account_a = transport.get_account(&token_a).await.unwrap();
    assert!(account_a.is_some());

    // User A device 2 (empty phone, same phrase) receives the cloud data.
    let mut log_a2 = MealLog::open_in_memory().unwrap();
    {
        let mut engine = SyncEngine::new(
            &mut log_a2,
            photos_a2.path(),
            &transport,
            &master_a,
            "e2e-user-a",
        );
        let outcome = engine.link_account(&token_a, &consent()).await.unwrap();
        assert!(!outcome.created_account);
    }
    assert_eq!(
        log_a2.meals_on("2026-12-18").unwrap()[0].items[0].nutrients.kcal,
        300.0
    );
    assert_eq!(log_a2.get_setting("goal_kcal").unwrap().as_deref(), Some("1900"));
    assert_eq!(log_a2.get_setting("api_key").unwrap(), None);

    // User B cannot see A's data and creates its own.
    let mut log_b = MealLog::open_in_memory().unwrap();
    log_b
        .upsert_measurement(&Measurement {
            date: "2026-12-19".into(),
            weight_kg: 71.5,
            waist_cm: None,
            neck_cm: None,
            hip_cm: None,
        })
        .unwrap();
    log_b
        .save_profile(&Profile {
            sex: Sex::Female,
            birth_date: "1992-05-05".into(),
            height_cm: 165.0,
            activity_level: ActivityLevel::Light,
            goal: Goal::Maintain,
            pace_kg_per_week: 0.0,
            target_weight_kg: None,
        })
        .unwrap();
    {
        let mut engine = SyncEngine::new(
            &mut log_b,
            photos_b.path(),
            &transport,
            &master_b,
            "e2e-user-b",
        );
        let outcome = engine.link_account(&token_b, &consent()).await.unwrap();
        assert!(outcome.created_account);
        let report = engine.sync_once(&token_b).await.unwrap();
        assert_eq!(report.skipped.len(), 0);
    }
    assert!(log_b.meals_on("2026-12-18").unwrap().is_empty());
    let rows_a = transport.pull_records(&token_a, 0, 200).await.unwrap();
    let rows_b = transport.pull_records(&token_b, 0, 200).await.unwrap();
    assert!(!rows_a.is_empty());
    assert_eq!(rows_b.len(), 2);
    let ids_a: std::collections::HashSet<_> =
        rows_a.iter().map(|r| r.record_id.clone()).collect();
    let ids_b: std::collections::HashSet<_> =
        rows_b.iter().map(|r| r.record_id.clone()).collect();
    assert!(ids_a.is_disjoint(&ids_b));

    // Wrong recovery phrase against A's existing account is rejected.
    let mut log_a3 = MealLog::open_in_memory().unwrap();
    {
        let mut engine = SyncEngine::new(
            &mut log_a3,
            photos_a3.path(),
            &transport,
            &master_b,
            "e2e-user-a",
        );
        let err = engine
            .link_account(&token_a, &consent())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            SyncError::WrongRecoveryPhrase | SyncError::WrongAccountSalt
        ));
    }

    // Deleting A's account removes server data but keeps local data.
    {
        let mut engine = SyncEngine::new(
            &mut log_a1,
            photos_a1.path(),
            &transport,
            &master_a,
            "e2e-user-a",
        );
        engine.delete_account(&token_a).await.unwrap();
    }
    assert_eq!(log_a1.meals_on("2026-12-18").unwrap().len(), 1);
    match transport.get_account(&token_a).await {
        Ok(None) | Err(TransportError::Unauthorized) => {}
        other => panic!("account should be gone, got {other:?}"),
    }
    assert!(transport.get_account(&token_b).await.unwrap().is_some());

    // Clean up user B as well.
    {
        let mut engine = SyncEngine::new(
            &mut log_b,
            photos_b.path(),
            &transport,
            &master_b,
            "e2e-user-b",
        );
        engine.delete_account(&token_b).await.unwrap();
    }
}
