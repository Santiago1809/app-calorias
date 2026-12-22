//! Removal of plaintext secrets left in the local database (S42).
//!
//! Migration moves AI provider keys into the Android Keystore-backed vault and
//! deletes the legacy `settings` rows. SQLite can leave the old values behind in
//! free pages and in the WAL, so this module scrubs them with `secure_delete`,
//! a truncating WAL checkpoint and `VACUUM`. A marker row makes an interrupted
//! or disk-full scrub retry on the next startup without risking user data.

use rusqlite::{Connection, OptionalExtension, params};

use crate::adapters::sqlite::{MealLog, StoreError};

/// Legacy plaintext setting keys that held AI provider keys.
pub const SECRET_SETTING_KEYS: &[&str] = &["api_key", "api_key_openai", "api_key_anthropic"];

/// Internal non-secret marker used to finish an interrupted scrub next start.
const SCRUB_PENDING_KEY: &str = "vault.scrub_pending";

#[derive(Debug, thiserror::Error)]
pub enum ScrubError {
    #[error("database error: {0}")]
    Database(#[from] StoreError),
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("WAL checkpoint is busy")]
    CheckpointBusy,
    #[error("VACUUM failed: {0}")]
    Vacuum(rusqlite::Error),
    #[error("checkpoint failed: {0}")]
    Checkpoint(rusqlite::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrubReport {
    /// Number of legacy secret rows removed in this pass.
    pub removed_rows: usize,
    /// Whether a scrub pass ran (rows were removed or a pending marker existed).
    pub scrubbed: bool,
}

/// Returns the legacy secret keys still present in `settings`.
pub fn pending_secret_keys(log: &MealLog) -> Result<Vec<String>, StoreError> {
    let mut stmt = log
        .conn
        .prepare("SELECT key FROM settings WHERE key IN (?1, ?2, ?3) ORDER BY key")?;
    let rows = stmt.query_map(
        params![
            SECRET_SETTING_KEYS[0],
            SECRET_SETTING_KEYS[1],
            SECRET_SETTING_KEYS[2]
        ],
        |row| row.get::<_, String>(0),
    )?;
    let mut keys = Vec::new();
    for row in rows {
        keys.push(row?);
    }
    Ok(keys)
}

/// Deletes one legacy secret row without scrubbing yet.
pub fn delete_secret_setting(log: &mut MealLog, key: &str) -> Result<usize, StoreError> {
    if !SECRET_SETTING_KEYS.contains(&key) {
        return Ok(0);
    }
    let removed = log
        .conn
        .execute("DELETE FROM settings WHERE key = ?1", params![key])?;
    if removed > 0 {
        // Leave a non-secret marker so the next scrub pass vacuums even if the
        // caller deletes the row before calling `scrub_pending`.
        set_scrub_marker(log)?;
    }
    Ok(removed)
}

/// Deletes every legacy secret row without scrubbing yet.
pub fn delete_secret_settings(log: &mut MealLog) -> Result<usize, StoreError> {
    let mut removed = 0;
    for key in SECRET_SETTING_KEYS {
        removed += delete_secret_setting(log, key)?;
    }
    Ok(removed)
}

fn scrub_marker_present(log: &MealLog) -> Result<bool, StoreError> {
    let value: Option<String> = log
        .conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![SCRUB_PENDING_KEY],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value.is_some())
}

fn set_scrub_marker(log: &MealLog) -> Result<(), StoreError> {
    log.conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, '1')
         ON CONFLICT(key) DO UPDATE SET value = '1'",
        params![SCRUB_PENDING_KEY],
    )?;
    Ok(())
}

fn clear_scrub_marker(log: &MealLog) -> Result<(), StoreError> {
    log.conn
        .execute("DELETE FROM settings WHERE key = ?1", params![SCRUB_PENDING_KEY])?;
    Ok(())
}

fn checkpoint_truncate(conn: &Connection) -> Result<(), ScrubError> {
    let (busy, _log, _checkpointed): (i64, i64, i64) = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map_err(ScrubError::Checkpoint)?;
    if busy != 0 {
        return Err(ScrubError::CheckpointBusy);
    }
    Ok(())
}

/// Scrubs plaintext secret rows and their leftovers from the DB and WAL.
///
/// If `VACUUM` fails (for example because the disk is full), the marker row
/// stays behind and the data rows are untouched; the next startup retries.
pub fn scrub_pending(log: &mut MealLog) -> Result<ScrubReport, ScrubError> {
    scrub_with(log, |conn| conn.execute_batch("VACUUM"))
}

fn scrub_with<F>(log: &mut MealLog, vacuum: F) -> Result<ScrubReport, ScrubError>
where
    F: FnOnce(&Connection) -> Result<(), rusqlite::Error>,
{
    let had_marker = scrub_marker_present(log)?;
    let had_rows = !pending_secret_keys(log)?.is_empty();
    if !had_marker && !had_rows {
        return Ok(ScrubReport {
            removed_rows: 0,
            scrubbed: false,
        });
    }

    // Overwrite deleted cell content instead of leaving it in free pages.
    log.conn.execute_batch("PRAGMA secure_delete = ON")?;
    let removed_rows = delete_secret_settings(log)?;
    // The marker is committed before the expensive step so a crash or disk-full
    // failure retries on the next start. It contains no secret.
    set_scrub_marker(log)?;
    checkpoint_truncate(&log.conn)?;

    vacuum(&log.conn).map_err(ScrubError::Vacuum)?;

    checkpoint_truncate(&log.conn)?;
    clear_scrub_marker(log)?;
    // Best effort: keeping the marker deletion out of a later WAL is not
    // required for secrecy, but a truncate checkpoint leaves no stale pages.
    let _ = checkpoint_truncate(&log.conn);
    Ok(ScrubReport {
        removed_rows,
        scrubbed: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    struct TempDb {
        path: PathBuf,
    }

    impl TempDb {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "soma-scrub-{tag}-{}-{}.db",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
            }
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
            }
        }
    }

    fn raw_files_contain(db: &TempDb, needle: &str) -> bool {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let path = format!("{}{suffix}", db.path().display());
            if let Ok(bytes) = std::fs::read(&path)
                && bytes
                    .windows(needle.len())
                    .any(|window| window == needle.as_bytes())
            {
                return true;
            }
        }
        false
    }

    fn seed_large_db(db: &TempDb) -> MealLog {
        let mut log = MealLog::open(db.path()).unwrap();
        // Plant the keys in the plaintext settings table.
        log.set_setting("api_key", "planted-gemini-key-S42").unwrap();
        log.set_setting("api_key_openai", "planted-openai-key-S42").unwrap();
        log.set_setting("api_key_anthropic", "planted-anthropic-key-S42")
            .unwrap();
        log.set_setting("goal_kcal", "2100").unwrap();
        for i in 0..2500 {
            let meal = crate::domain::Meal {
                id: None,
                date: format!("2026-01-{:02}", (i % 28) + 1),
                eaten_at_unix: 1_700_000_000 + i,
                items: vec![crate::domain::FoodItem {
                    name: format!("Alimento {i} con suficiente texto para ocupar páginas"),
                    grams: 100.0,
                    nutrients: crate::domain::Nutrients {
                        kcal: 120.0,
                        protein_g: 4.0,
                        carbs_g: 18.0,
                        fat_g: 3.0,
                    },
                    unit: crate::domain::PortionUnit::G,
                    source: None,
                }],
            };
            log.add_meal(&meal).unwrap();
        }
        // Delete a big chunk so the old pages become free pages while the keys are
        // still present in the table, then rewrite the keys to leave old copies too.
        for id in 1..=600 {
            log.delete_meal(id).unwrap();
        }
        log.set_setting("api_key", "planted-gemini-key-S42")
            .unwrap();
        log
    }

    #[test]
    fn scrub_removes_secret_rows_and_their_raw_bytes_from_db_wal_and_shm() {
        let db = TempDb::new("bytes");
        let mut log = seed_large_db(&db);
        let report = scrub_pending(&mut log).unwrap();
        assert!(report.scrubbed);
        assert_eq!(report.removed_rows, 3);
        assert!(pending_secret_keys(&log).unwrap().is_empty());
        assert_eq!(
            log.get_setting("goal_kcal").unwrap().as_deref(),
            Some("2100")
        );
        // User data survives.
        assert!(!log.meals_on("2026-01-01").unwrap().is_empty());
        drop(log);
        for planted in [
            "planted-gemini-key-S42",
            "planted-openai-key-S42",
            "planted-anthropic-key-S42",
        ] {
            assert!(
                !raw_files_contain(&db, planted),
                "secret bytes leaked: {planted}"
            );
        }
        // Second pass is a no-op.
        let mut log = MealLog::open(db.path()).unwrap();
        let second = scrub_pending(&mut log).unwrap();
        assert_eq!(
            second,
            ScrubReport {
                removed_rows: 0,
                scrubbed: false
            }
        );
    }

    #[test]
    fn failed_vacuum_keeps_data_and_marker_and_retries_next_start() {
        let db = TempDb::new("retry");
        let mut log = seed_large_db(&db);
        let failure = scrub_with(&mut log, |_| {
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(13),
                Some("database or disk is full".into()),
            ))
        });
        assert!(matches!(failure, Err(ScrubError::Vacuum(_))));
        // Secret rows are gone, the marker stays and meals are intact.
        assert!(pending_secret_keys(&log).unwrap().is_empty());
        assert!(scrub_marker_present(&log).unwrap());
        assert!(!log.meals_on("2026-01-01").unwrap().is_empty());
        drop(log);

        // Next start: marker triggers the retry even though there are no rows.
        let mut log = MealLog::open(db.path()).unwrap();
        let retry = scrub_pending(&mut log).unwrap();
        assert!(retry.scrubbed);
        assert_eq!(retry.removed_rows, 0);
        assert!(!scrub_marker_present(&log).unwrap());
        assert!(!raw_files_contain(&db, "planted-gemini-key-S42"));
    }

    #[test]
    fn wal_mode_is_checkpointed_and_truncated() {
        let db = TempDb::new("wal");
        let mut log = MealLog::open(db.path()).unwrap();
        log.conn
            .execute_batch("PRAGMA journal_mode = WAL")
            .unwrap();
        log.set_setting("api_key", "wal-planted-secret-key").unwrap();
        log.set_setting("goal_kcal", "1900").unwrap();
        for i in 0..50 {
            let meal = crate::domain::Meal {
                id: None,
                date: "2026-02-01".into(),
                eaten_at_unix: 1_700_000_000 + i,
                items: vec![crate::domain::FoodItem {
                    name: format!("Comida {i}"),
                    grams: 100.0,
                    nutrients: crate::domain::Nutrients {
                        kcal: 100.0,
                        protein_g: 1.0,
                        carbs_g: 1.0,
                        fat_g: 1.0,
                    },
                    unit: crate::domain::PortionUnit::G,
                    source: None,
                }],
            };
            log.add_meal(&meal).unwrap();
        }
        scrub_pending(&mut log).unwrap();
        drop(log);
        assert!(!raw_files_contain(&db, "wal-planted-secret-key"));
    }

    #[test]
    fn no_secret_rows_is_a_cheap_noop() {
        let db = TempDb::new("noop");
        let mut log = MealLog::open(db.path()).unwrap();
        log.set_setting("goal_kcal", "2000").unwrap();
        let report = scrub_pending(&mut log).unwrap();
        assert_eq!(
            report,
            ScrubReport {
                removed_rows: 0,
                scrubbed: false
            }
        );
    }
}
