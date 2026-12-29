use tauri::State;
use crate::db::DbState;
use crate::db::migrations::reset_all_data;
use crate::error::{AppError, AppResult};
use crate::helpers::timestamps::now_utc;

#[tauri::command]
pub fn get_setting(key: String, state: State<'_, DbState>) -> AppResult<Option<String>> {
    let conn = state.read_conn.lock().unwrap();
    let result = conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        rusqlite::params![key],
        |row| row.get::<_, String>(0),
    );
    match result {
        Ok(val) => Ok(Some(val)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[tauri::command]
pub fn set_setting(key: String, value: String, state: State<'_, DbState>) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();
    let now = now_utc();
    conn.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        rusqlite::params![key, value, now],
    )?;
    Ok(())
}

/// Delete ALL user data and re-seed defaults. Irreversible.
#[tauri::command]
pub fn delete_all_data(state: State<'_, DbState>) -> AppResult<()> {
    delete_all_data_inner(&state)
}

/// Deleted rows stay readable in the database file and its WAL unless overwritten.
fn delete_all_data_inner(state: &DbState) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();
    // Held so our own reader cannot keep the old WAL pages in use.
    let _read = state.read_conn.lock().unwrap();

    conn.execute_batch("PRAGMA secure_delete = ON;")?;
    let reset = reset_all_data(&conn);
    conn.execute_batch("PRAGMA secure_delete = OFF;")?;
    reset?;

    conn.execute_batch("VACUUM;")?;
    let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
    if busy != 0 {
        return Err(AppError::Validation(
            "Your data was deleted, but traces remain on disk because the database is in use. \
             Restart the app and delete again."
                .into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::encryption::enable_encryption_inner;
    use crate::db::{open_db, with_suffix};

    /// Case-insensitive, because the search index stores words in lower case.
    fn found_on_disk(db: &std::path::Path, needle: &str) -> bool {
        ["", "-wal"].iter().any(|suffix| {
            let bytes = std::fs::read(with_suffix(db, suffix)).unwrap_or_default();
            bytes.to_ascii_lowercase().windows(needle.len()).any(|w| w == needle.as_bytes())
        })
    }

    fn add_named_rows(state: &DbState) {
        let conn = state.write_conn.lock().unwrap();
        conn.execute_batch(
            "INSERT INTO accounts (id, name, type, created_at, updated_at)
             VALUES ('a', 'Zzyzx Savings', 'cash', '', '');",
        ).unwrap();
        for i in 0..300 {
            conn.execute(
                "INSERT INTO transactions (id, account_id, date, amount, payee, created_at, updated_at)
                 VALUES (?1, 'a', '2026-01-01', 1, 'Quagmire Clinic', '', '')",
                [i],
            ).unwrap();
        }
    }

    fn transaction_count(state: &DbState) -> i64 {
        state.read_conn.lock().unwrap()
            .query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn deleting_all_data_leaves_no_names_in_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("privacyfinance.db");
        let state = open_db(&path).unwrap();
        add_named_rows(&state);
        // The app's reader has been in use.
        assert_eq!(transaction_count(&state), 300);
        assert!(found_on_disk(&path, "zzyzx"));
        assert!(found_on_disk(&path, "quagmir"));

        delete_all_data_inner(&state).unwrap();

        assert!(!found_on_disk(&path, "zzyzx"));
        assert!(!found_on_disk(&path, "quagmir"));
    }

    #[test]
    fn deleting_all_data_works_when_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("privacyfinance.db");
        let state = open_db(&path).unwrap();
        add_named_rows(&state);
        enable_encryption_inner(&state, &path, "pw").unwrap();

        delete_all_data_inner(&state).unwrap();

        assert_eq!(transaction_count(&state), 0);
    }
}
