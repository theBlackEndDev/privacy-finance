use crate::db::migrations::run_migrations;
use crate::db::{remove_leftovers, DbState};
use crate::error::{AppError, AppResult};
use crate::models::encryption::EncryptionStatus;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use zeroize::Zeroize;

/// Resolves the DB path from the Tauri app data directory.
fn db_path(app: &AppHandle) -> AppResult<PathBuf> {
    let app_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| AppError::Validation("failed to resolve app data dir".into()))?;
    Ok(app_dir.join("privacyfinance.db"))
}

/// Tests whether a SQLite file is encrypted by checking its 16-byte header.
pub(crate) fn is_db_encrypted(path: &Path) -> AppResult<bool> {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else { return Ok(false) };
    let mut buf = [0u8; 16];
    match f.read_exact(&mut buf) {
        Ok(()) => Ok(&buf != b"SQLite format 3\0"),
        Err(_) => Ok(false),
    }
}

/// Escapes a string for use in SQLCipher PRAGMA values.
pub(crate) fn escape_pragma(s: &str) -> String {
    s.replace('\'', "''")
}

/// Escapes a path for use in SQLite ATTACH DATABASE statements.
fn escape_path(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

/// Opens a connection, applies the key (if any), and sets standard PRAGMAs.
fn open_keyed_conn(path: &Path, key: Option<&str>) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    if let Some(k) = key {
        conn.execute_batch(&format!("PRAGMA key = '{}';", k))?;
    }
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    Ok(conn)
}

/// Replaces both managed DB connections with fresh ones and runs migrations on the new write connection.
fn replace_connections(state: &DbState, path: &Path, key: Option<&str>) -> AppResult<()> {
    let wc = open_keyed_conn(path, key)?;
    let rc = open_keyed_conn(path, key)?;
    run_migrations(&wc)?;
    {
        let mut w = state.write_conn.lock().unwrap();
        *w = wc;
    }
    {
        let mut r = state.read_conn.lock().unwrap();
        *r = rc;
    }
    Ok(())
}

#[tauri::command]
pub fn check_encryption_status(app: AppHandle) -> AppResult<EncryptionStatus> {
    let path = db_path(&app)?;
    let encrypted = is_db_encrypted(&path)?;
    Ok(EncryptionStatus {
        is_encrypted: encrypted,
    })
}

/// Replaces both managed connections with in-memory ones so the file-backed
/// connections close and checkpoint the WAL (D5). Without this the export
/// misses WAL contents and plaintext survives in the `-wal` file.
fn close_file_connections(state: &DbState) -> AppResult<()> {
    let wc = Connection::open_in_memory()?;
    let rc = Connection::open_in_memory()?;
    *state.write_conn.lock().unwrap() = wc;
    *state.read_conn.lock().unwrap() = rc;
    Ok(())
}

/// Encrypts the plaintext DB at `path` and swaps the managed connections to the encrypted file.
pub(crate) fn enable_encryption_inner(state: &DbState, path: &Path, password: &str) -> AppResult<()> {
    if password.is_empty() {
        return Err(AppError::Validation("Password cannot be empty".into()));
    }
    if is_db_encrypted(path)? {
        return Err(AppError::Validation("Database is already encrypted".into()));
    }

    let tmp_path = path.with_extension("db.enc");
    let mut escaped_pw = escape_pragma(password);

    remove_leftovers(path);
    close_file_connections(state)?;

    let export = || -> AppResult<()> {
        let plain_conn = Connection::open(path)?;
        plain_conn.execute_batch(&format!(
            "ATTACH DATABASE '{}' AS encrypted KEY '{}'",
            escape_path(&tmp_path),
            escaped_pw
        ))?;
        plain_conn.execute_batch(
            "SELECT sqlcipher_export('encrypted'); DETACH DATABASE encrypted;"
        )?;
        drop(plain_conn);

        // Atomic swap: replace plaintext with encrypted
        std::fs::rename(&tmp_path, path)?;
        Ok(())
    };

    let result = match export() {
        Ok(()) => replace_connections(state, path, Some(&escaped_pw)),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_path);
            // Best effort: reopen the untouched plaintext DB so the app keeps working.
            let _ = replace_connections(state, path, None);
            Err(e)
        }
    };
    escaped_pw.zeroize();
    result
}

#[tauri::command]
pub fn enable_encryption(app: AppHandle, mut password: String) -> AppResult<()> {
    let path = db_path(&app)?;
    let state: State<DbState> = app.state();
    let result = enable_encryption_inner(&state, &path, &password);
    password.zeroize();
    result
}

#[tauri::command]
pub fn unlock_database(app: AppHandle, mut password: String) -> AppResult<()> {
    let path = db_path(&app)?;

    if !is_db_encrypted(&path)? {
        password.zeroize();
        return Err(AppError::Validation("Database is not encrypted".into()));
    }

    let mut escaped_pw = escape_pragma(&password);
    password.zeroize();

    // Verify the password works before replacing connections
    let test_conn = Connection::open(&path)?;
    test_conn.execute_batch(&format!("PRAGMA key = '{}';", escaped_pw))?;
    test_conn
        .execute_batch("SELECT count(*) FROM sqlite_master;")
        .map_err(|_| {
            escaped_pw.zeroize();
            AppError::Validation("Incorrect password".into())
        })?;
    drop(test_conn);

    let state: State<DbState> = app.state();
    let result = replace_connections(&state, &path, Some(&escaped_pw));
    escaped_pw.zeroize();

    result
}

/// True if `escaped_key` decrypts the database at `path`.
fn key_opens(path: &Path, escaped_key: &str) -> AppResult<bool> {
    let conn = Connection::open(path)?;
    conn.execute_batch(&format!("PRAGMA key = '{}';", escaped_key))?;
    Ok(conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_ok())
}

/// Re-encrypts the DB at `path` under a new password. On failure the managed
/// connections are reopened with the old one.
pub(crate) fn change_password_inner(state: &DbState, path: &Path, current: &str, new: &str) -> AppResult<()> {
    if new.is_empty() {
        return Err(AppError::Validation("New password cannot be empty".into()));
    }
    if !is_db_encrypted(path)? {
        return Err(AppError::Validation("Database is not encrypted".into()));
    }

    let mut escaped_current = escape_pragma(current);
    let mut escaped_new = escape_pragma(new);

    // Verify the password before closing the live connections
    if !key_opens(path, &escaped_current)? {
        escaped_current.zeroize();
        escaped_new.zeroize();
        return Err(AppError::Validation("Current password is incorrect".into()));
    }

    remove_leftovers(path);
    close_file_connections(state)?;

    let rekey = || -> AppResult<()> {
        let conn = Connection::open(path)?;
        conn.execute_batch(&format!("PRAGMA key = '{}';", escaped_current))?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        // Out of WAL mode the rekey is one journaled transaction, and leaving
        // WAL mode fails if anything else still has the database open.
        let mode: String = conn.query_row("PRAGMA journal_mode=DELETE", [], |row| row.get(0))?;
        if mode != "delete" {
            return Err(AppError::Validation("Database is in use, password not changed".into()));
        }
        conn.execute_batch(&format!("PRAGMA rekey = '{}';", escaped_new))?;
        drop(conn);

        // rekey can fail without an error, so prove the new password works
        if !key_opens(path, &escaped_new)? {
            return Err(AppError::Validation("Could not change the password".into()));
        }
        Ok(())
    };

    let result = rekey().and_then(|()| replace_connections(state, path, Some(&escaped_new)));
    if result.is_err() {
        // Best effort: reopen with the old password so the app keeps working.
        let _ = replace_connections(state, path, Some(&escaped_current));
    }
    escaped_current.zeroize();
    escaped_new.zeroize();
    result
}

#[tauri::command]
pub fn change_password(app: AppHandle, mut current_password: String, mut new_password: String) -> AppResult<()> {
    let path = db_path(&app)?;
    let state: State<DbState> = app.state();
    let result = change_password_inner(&state, &path, &current_password, &new_password);
    current_password.zeroize();
    new_password.zeroize();
    result
}

/// Decrypts the DB at `path` to plaintext and swaps the managed connections to the plaintext file.
pub(crate) fn disable_encryption_inner(state: &DbState, path: &Path, password: &str) -> AppResult<()> {
    if !is_db_encrypted(path)? {
        return Err(AppError::Validation("Database is not encrypted".into()));
    }

    let mut escaped_pw = escape_pragma(password);
    let tmp_path = path.with_extension("db.plain");

    // Verify the password before closing the live connections
    let test_conn = Connection::open(path)?;
    test_conn.execute_batch(&format!("PRAGMA key = '{}';", escaped_pw))?;
    if test_conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_err() {
        escaped_pw.zeroize();
        return Err(AppError::Validation("Incorrect password".into()));
    }
    drop(test_conn);

    remove_leftovers(path);
    close_file_connections(state)?;

    let export = || -> AppResult<()> {
        let enc_conn = Connection::open(path)?;
        enc_conn.execute_batch(&format!("PRAGMA key = '{}';", escaped_pw))?;
        enc_conn.execute_batch(&format!(
            "ATTACH DATABASE '{}' AS plaintext KEY ''",
            escape_path(&tmp_path)
        ))?;
        enc_conn.execute_batch(
            "SELECT sqlcipher_export('plaintext'); DETACH DATABASE plaintext;"
        )?;
        drop(enc_conn);

        // Atomic swap
        std::fs::rename(&tmp_path, path)?;
        Ok(())
    };

    let result = match export() {
        Ok(()) => replace_connections(state, path, None),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_path);
            // Best effort: reopen the untouched encrypted DB so the app keeps working.
            let _ = replace_connections(state, path, Some(&escaped_pw));
            Err(e)
        }
    };
    escaped_pw.zeroize();
    result
}

#[tauri::command]
pub fn disable_encryption(app: AppHandle, mut password: String) -> AppResult<()> {
    let path = db_path(&app)?;
    let state: State<DbState> = app.state();
    let result = disable_encryption_inner(&state, &path, &password);
    password.zeroize();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn create_test_db(dir: &TempDir) -> PathBuf {
        let path = dir.path().join("privacyfinance.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE test_data (id INTEGER PRIMARY KEY, value TEXT);
             INSERT INTO test_data VALUES (1, 'hello');
             INSERT INTO test_data VALUES (2, 'world');"
        ).unwrap();
        path
    }

    fn encrypt_test_db(path: &Path, password: &str) {
        let conn = Connection::open(path).unwrap();
        let enc_path = path.with_extension("db.enc");
        conn.execute_batch(&format!(
            "ATTACH DATABASE '{}' AS encrypted KEY '{}'",
            enc_path.to_string_lossy(),
            password
        )).unwrap();
        conn.execute_batch("SELECT sqlcipher_export('encrypted'); DETACH DATABASE encrypted;").unwrap();
        drop(conn);
        std::fs::rename(&enc_path, path).unwrap();
    }

    #[test]
    fn test_is_db_encrypted_plaintext() {
        let dir = TempDir::new().unwrap();
        let path = create_test_db(&dir);
        assert!(!is_db_encrypted(&path).unwrap());
    }

    #[test]
    fn test_enable_makes_db_unreadable() {
        let dir = TempDir::new().unwrap();
        let path = create_test_db(&dir);
        encrypt_test_db(&path, "testpass123");

        assert!(is_db_encrypted(&path).unwrap());

        // Plaintext read should fail
        let plain_conn = Connection::open(&path).unwrap();
        assert!(plain_conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_err());
    }

    #[test]
    fn test_unlock_succeeds_with_correct_password() {
        let dir = TempDir::new().unwrap();
        let path = create_test_db(&dir);
        encrypt_test_db(&path, "mypassword");

        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA key = 'mypassword';").unwrap();
        assert!(conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_ok());
    }

    #[test]
    fn test_unlock_fails_with_wrong_password() {
        let dir = TempDir::new().unwrap();
        let path = create_test_db(&dir);
        encrypt_test_db(&path, "correctpass");

        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA key = 'wrongpass';").unwrap();
        assert!(conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_err());
    }

    #[test]
    fn test_change_password_allows_new_only() {
        let dir = TempDir::new().unwrap();
        let path = create_test_db(&dir);
        encrypt_test_db(&path, "original");

        // Change password
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA key = 'original';").unwrap();
        conn.execute_batch("SELECT count(*) FROM sqlite_master;").unwrap();
        conn.execute_batch("PRAGMA rekey = 'newpassword';").unwrap();
        drop(conn);

        // Old password should fail
        let old_conn = Connection::open(&path).unwrap();
        old_conn.execute_batch("PRAGMA key = 'original';").unwrap();
        assert!(old_conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_err());

        // New password should work
        let new_conn = Connection::open(&path).unwrap();
        new_conn.execute_batch("PRAGMA key = 'newpassword';").unwrap();
        assert!(new_conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_ok());
    }

    #[test]
    fn test_disable_encryption_restores_plaintext() {
        let dir = TempDir::new().unwrap();
        let path = create_test_db(&dir);
        encrypt_test_db(&path, "temppass");
        assert!(is_db_encrypted(&path).unwrap());

        // Decrypt
        let enc_conn = Connection::open(&path).unwrap();
        enc_conn.execute_batch("PRAGMA key = 'temppass';").unwrap();
        enc_conn.execute_batch("SELECT count(*) FROM sqlite_master;").unwrap();
        let plain_path = path.with_extension("db.plain");
        enc_conn.execute_batch(&format!(
            "ATTACH DATABASE '{}' AS plaintext KEY ''",
            plain_path.to_string_lossy()
        )).unwrap();
        enc_conn.execute_batch("SELECT sqlcipher_export('plaintext'); DETACH DATABASE plaintext;").unwrap();
        drop(enc_conn);
        std::fs::rename(&plain_path, &path).unwrap();

        assert!(!is_db_encrypted(&path).unwrap());
        let plain_conn = Connection::open(&path).unwrap();
        assert!(plain_conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_ok());
    }

    #[test]
    fn unlock_runs_migrations() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("privacyfinance.db");

        // Build a DB from before the is_split migration
        let conn = Connection::open(&path).unwrap();
        run_migrations(&conn).unwrap();
        conn.execute_batch("ALTER TABLE transactions DROP COLUMN is_split;").unwrap();
        let has_is_split = |c: &Connection| -> bool {
            c.prepare("PRAGMA table_info(transactions)").unwrap()
                .query_map([], |r| r.get::<_, String>(1)).unwrap()
                .any(|n| n.as_deref() == Ok("is_split"))
        };
        assert!(!has_is_split(&conn));
        drop(conn);
        encrypt_test_db(&path, "pw123");

        // Locked state: in-memory placeholders, as after init_db on an encrypted DB
        let state = DbState {
            write_conn: std::sync::Mutex::new(Connection::open_in_memory().unwrap()),
            read_conn: std::sync::Mutex::new(Connection::open_in_memory().unwrap()),
        };
        replace_connections(&state, &path, Some("pw123")).unwrap();

        assert!(has_is_split(&state.write_conn.lock().unwrap()));
        assert!(has_is_split(&state.read_conn.lock().unwrap()));
    }

    fn file_contains(path: &Path, needle: &[u8]) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => bytes.windows(needle.len()).any(|w| w == needle),
            Err(_) => false,
        }
    }

    #[test]
    fn encryption_with_open_wal_keeps_data() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("privacyfinance.db");

        let wc = open_keyed_conn(&path, None).unwrap();
        let rc = open_keyed_conn(&path, None).unwrap();
        wc.execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT);").unwrap();
        for i in 0..50 {
            wc.execute("INSERT INTO t (id, v) VALUES (?1, 'SECRET')", [i]).unwrap();
        }
        // Reader must see the data so its snapshot keeps the WAL in use
        let n: i64 = rc.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 50);
        let state = DbState {
            write_conn: std::sync::Mutex::new(wc),
            read_conn: std::sync::Mutex::new(rc),
        };

        enable_encryption_inner(&state, &path, "pw123").unwrap();

        // Managed connections now read the encrypted file
        let n: i64 = state.read_conn.lock().unwrap()
            .query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 50);

        // Reopen independently with the key
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA key = 'pw123';").unwrap();
        let n: i64 = conn.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 50);
        drop(conn);

        assert!(!file_contains(&path, b"SECRET"));
        assert!(!file_contains(&dir.path().join("privacyfinance.db-wal"), b"SECRET"));

        // And back again
        disable_encryption_inner(&state, &path, "pw123").unwrap();
        assert!(!is_db_encrypted(&path).unwrap());
        let n: i64 = state.write_conn.lock().unwrap()
            .query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 50);
    }

    /// File-backed state like the running app, encrypted with `password`, holding one row.
    fn encrypted_state(dir: &TempDir, password: &str) -> (DbState, PathBuf) {
        let path = dir.path().join("privacyfinance.db");
        let state = crate::db::open_db(&path).unwrap();
        add_account(&state, "First");
        enable_encryption_inner(&state, &path, password).unwrap();
        (state, path)
    }

    fn add_account(state: &DbState, name: &str) {
        state.write_conn.lock().unwrap().execute(
            "INSERT INTO accounts (id, name, type, created_at, updated_at) VALUES (?1, ?1, 'cash', '', '')",
            [name],
        ).unwrap();
    }

    fn accounts_seen(state: &DbState) -> i64 {
        state.read_conn.lock().unwrap()
            .query_row("SELECT count(*) FROM accounts", [], |r| r.get(0)).unwrap()
    }

    fn opens(path: &Path, password: &str) -> bool {
        key_opens(path, &escape_pragma(password)).unwrap()
    }

    #[test]
    fn change_password_with_open_connections() {
        let dir = TempDir::new().unwrap();
        let (state, path) = encrypted_state(&dir, "old pw");
        add_account(&state, "Second"); // sits in the WAL
        assert_eq!(accounts_seen(&state), 2);

        change_password_inner(&state, &path, "old pw", "it's new").unwrap();

        assert!(!opens(&path, "old pw"));
        assert!(opens(&path, "it's new"));
        add_account(&state, "Third");
        assert_eq!(accounts_seen(&state), 3);
    }

    #[test]
    fn failed_password_change_keeps_the_old_password_and_the_app_working() {
        let dir = TempDir::new().unwrap();
        let (state, path) = encrypted_state(&dir, "old");

        let wrong = change_password_inner(&state, &path, "nope", "new");
        assert!(wrong.unwrap_err().to_string().contains("Current password is incorrect"));

        // Something else holding the database open makes the change itself fail.
        let other = open_keyed_conn(&path, Some("old")).unwrap();
        other.execute_batch("BEGIN; SELECT count(*) FROM accounts;").unwrap();
        assert!(change_password_inner(&state, &path, "old", "new").is_err());
        drop(other);

        assert!(opens(&path, "old"));
        assert!(!opens(&path, "new"));
        add_account(&state, "Second");
        assert_eq!(accounts_seen(&state), 2);
    }

    #[test]
    fn stale_copies_do_not_block_encryption_changes() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("privacyfinance.db");
        let state = crate::db::open_db(&path).unwrap();
        add_account(&state, "First");

        let enc = dir.path().join("privacyfinance.db.enc");
        std::fs::write(&enc, [7u8; 4096]).unwrap();
        enable_encryption_inner(&state, &path, "pw").unwrap();
        assert!(!enc.exists());

        let plain = dir.path().join("privacyfinance.db.plain");
        let stale = Connection::open(&plain).unwrap();
        stale.execute_batch("CREATE TABLE accounts (x);").unwrap();
        drop(stale);
        disable_encryption_inner(&state, &path, "pw").unwrap();
        assert!(!plain.exists());
        assert_eq!(accounts_seen(&state), 1);
    }
}
