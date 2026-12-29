use std::path::{Path, PathBuf};
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;
use zeroize::Zeroize;
use crate::commands::encryption::{escape_pragma, is_db_encrypted};
use crate::db::migrations::run_migrations;
use crate::db::{remove_db_files, with_suffix, DbState};
use crate::error::{AppError, AppResult};
use crate::helpers::paths::validate_path;

// ── BackupInfo ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub file_size_bytes: u64,
    pub account_count: i64,
    pub category_count: i64,
    pub transaction_count: i64,
    pub recurring_count: i64,
    pub date_range_from: Option<String>,
    pub date_range_to: Option<String>,
}

// ── create_backup ───────────────────────────────────────────────────

#[tauri::command]
pub fn create_backup(
    path: String,
    state: State<DbState>,
) -> AppResult<()> {
    validate_path(&path)?;
    create_backup_inner(&state, Path::new(&path))
}

fn create_backup_inner(state: &DbState, dest: &Path) -> AppResult<()> {
    // Held throughout, so the database file cannot change while it is copied.
    let conn = state.write_conn.lock().unwrap();
    let live = db_file(&conn);
    if is_live_file(dest, live.as_deref()) {
        return Err(AppError::Validation(
            "Choose a different file: that one is the database in use".into(),
        ));
    }

    // Verify source integrity before backup
    check_integrity(&conn, "Source database")?;

    // Built beside the destination, so a failure cannot harm an existing file.
    let tmp = with_suffix(dest, &format!(".{}.tmp", uuid::Uuid::new_v4()));
    let result = write_backup(state, &conn, live.as_deref(), &tmp)
        .and_then(|()| Ok(std::fs::rename(&tmp, dest)?));
    if result.is_ok() {
        // Side files of a replaced backup must not be applied to the new one.
        for suffix in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(with_suffix(dest, suffix));
        }
    } else {
        remove_db_files(&tmp);
    }
    result
}

/// Writes a copy of the live database to `tmp`, encrypted if the original is.
fn write_backup(state: &DbState, conn: &Connection, live: Option<&Path>, tmp: &Path) -> AppResult<()> {
    match live {
        Some(live) if is_db_encrypted(live)? => {
            // SQLite's backup API refuses keyed databases, so copy the file itself.
            // Everything must be in it first; the lock keeps our reader out of the way.
            let _read = state.read_conn.lock().unwrap();
            let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
            if busy != 0 {
                return Err(AppError::Validation("Database is busy, try the backup again".into()));
            }
            copy_file(live, tmp)?;
        }
        _ => {
            // Use SQLite backup API for safe, consistent copy
            let mut dst = Connection::open(tmp)?;
            rusqlite::backup::Backup::new(conn, &mut dst)?
                .run_to_completion(100, std::time::Duration::from_millis(10), None)?;
            dst.close().map_err(|(_, e)| e)?;
        }
    }
    Ok(())
}

// ── restore_backup ──────────────────────────────────────────────────

#[tauri::command]
pub fn restore_backup(
    path: String,
    mut password: Option<String>,
    state: State<DbState>,
) -> AppResult<()> {
    validate_path(&path)?;
    let mut write_conn = state.write_conn.lock().unwrap();
    let result = restore_backup_inner(&path, password.as_deref(), &mut write_conn);
    password.zeroize();
    result
}

/// Replaces the live data with the backup's. The live file keeps its own
/// encryption and password, and is unchanged if anything fails.
fn restore_backup_inner(path: &str, password: Option<&str>, write_conn: &mut Connection) -> AppResult<()> {
    let live = db_file(write_conn);
    let staged = stage_backup(Path::new(path), password, live.as_deref())?;

    // An empty key attaches a plain file.
    write_conn.execute(
        "ATTACH DATABASE ?1 AS staged KEY ?2",
        rusqlite::params![staged.path.to_string_lossy(), staged.key],
    )?;
    let result = copy_staged_rows(write_conn);
    let _ = write_conn.execute_batch("DETACH DATABASE staged");
    let _ = write_conn.execute_batch("PRAGMA foreign_keys = ON");
    result
}

/// Swaps every table's rows for the staged ones in a single transaction.
fn copy_staged_rows(conn: &mut Connection) -> AppResult<()> {
    // Rows go in table by table, so foreign keys are checked once at the end.
    conn.execute_batch("PRAGMA foreign_keys = OFF")?;
    let tx = conn.transaction()?;
    let tables: Vec<String> = tx
        .prepare(
            "SELECT name FROM main.sqlite_master WHERE type = 'table'
             AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'transactions_fts%'",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;

    // Emptied first: the delete trigger would otherwise scan it once per row.
    tx.execute("DELETE FROM main.transactions_fts", [])?;
    for table in &tables {
        tx.execute(&format!("DELETE FROM main.\"{table}\""), [])?;
    }
    for table in &tables {
        let wanted = columns(&tx, "main", table)?;
        let found = columns(&tx, "staged", table)?;
        // Checked because SQLite reads an unknown quoted name as a string.
        if !wanted.iter().all(|c| found.contains(c)) {
            return Err(AppError::Validation(NOT_A_BACKUP.into()));
        }
        let list = format!("\"{}\"", wanted.join("\", \""));
        tx.execute(
            &format!("INSERT INTO main.\"{table}\" ({list}) SELECT {list} FROM staged.\"{table}\""),
            [],
        )?;
    }
    // Refilled by the insert trigger; rebuilding also drops the replaced words.
    tx.execute("INSERT INTO main.transactions_fts(transactions_fts) VALUES('rebuild')", [])?;

    if tx.prepare("PRAGMA main.foreign_key_check")?.exists([])? {
        return Err(AppError::Validation(
            "Backup has records that point to missing data, so it was not restored".into(),
        ));
    }
    tx.commit()?;
    Ok(())
}

// ── Staging ─────────────────────────────────────────────────────────

const NEEDS_PASSWORD: &str = "This backup is encrypted. Enter the password it was made with.";
const NOT_A_BACKUP: &str = "This file is not a PrivacyFinance backup";

/// Tables and columns every version of the app has had. Migrations add the rest.
const REQUIRED: [(&str, &str); 6] = [
    ("accounts", "id name type currency_code opening_balance sort_order is_archived created_at updated_at"),
    ("categories", "id name color icon type sort_order is_archived created_at updated_at"),
    ("import_batches", "id filename file_hash account_id profile_id row_count created_at"),
    ("import_profiles", "id name mapping created_at"),
    (
        "transactions",
        "id account_id date amount kind category_id payee description is_cleared \
         transfer_group_id import_batch_id import_row_hash created_at updated_at",
    ),
    ("settings", "key value updated_at"),
];

/// A private copy of a chosen backup, checked and brought up to the current
/// schema. The original is only ever read. The copy is deleted on drop.
struct StagedBackup {
    path: PathBuf,
    /// Empty for a plain backup.
    key: String,
}

impl StagedBackup {
    fn open(&self) -> AppResult<Connection> {
        let conn = Connection::open(&self.path)?;
        if !self.key.is_empty() {
            conn.execute_batch(&format!("PRAGMA key = '{}';", escape_pragma(&self.key)))?;
        }
        Ok(conn)
    }
}

impl Drop for StagedBackup {
    fn drop(&mut self) {
        self.key.zeroize();
        remove_db_files(&self.path);
    }
}

/// Callers hold the write lock, so only one staged copy exists beside the live database.
fn stage_backup(source: &Path, password: Option<&str>, live: Option<&Path>) -> AppResult<StagedBackup> {
    if is_live_file(source, live) {
        return Err(AppError::Validation(
            "That file is the database in use. Choose a backup file.".into(),
        ));
    }
    let encrypted = is_db_encrypted(source)?;
    let key = match password {
        Some(p) if encrypted && !p.is_empty() => p.to_string(),
        _ if encrypted => return Err(AppError::Validation(NEEDS_PASSWORD.into())),
        _ => String::new(),
    };

    let path = match live {
        Some(live) => with_suffix(live, ".restore"),
        None => std::env::temp_dir().join(format!("privacyfinance-{}.restore", uuid::Uuid::new_v4())),
    };
    let staged = StagedBackup { path, key };
    remove_db_files(&staged.path);
    copy_file(source, &staged.path)?;
    let wal = with_suffix(source, "-wal");
    if wal.exists() {
        copy_file(&wal, &with_suffix(&staged.path, "-wal"))?;
    }

    let conn = staged.open()?;
    if conn.execute_batch("SELECT count(*) FROM sqlite_master;").is_err() {
        let message = if encrypted {
            "Incorrect password, or this file is not a PrivacyFinance backup"
        } else {
            NOT_A_BACKUP
        };
        return Err(AppError::Validation(message.into()));
    }
    check_integrity(&conn, "Backup")?;
    // Checked before migrating, which would turn any database into an empty one of ours.
    for (table, required) in REQUIRED {
        let found = columns(&conn, "main", table)?;
        if !required.split_whitespace().all(|c| found.iter().any(|f| f == c)) {
            return Err(AppError::Validation(NOT_A_BACKUP.into()));
        }
    }
    // The backup may predate the current schema
    run_migrations(&conn)?;
    conn.close().map_err(|(_, e)| e)?;
    Ok(staged)
}

// ── get_backup_info ─────────────────────────────────────────────────

#[tauri::command]
pub fn get_backup_info(
    path: String,
    mut password: Option<String>,
    state: State<DbState>,
) -> AppResult<BackupInfo> {
    validate_path(&path)?;
    let conn = state.write_conn.lock().unwrap();
    let result = backup_info_inner(&path, password.as_deref(), db_file(&conn).as_deref());
    password.zeroize();
    result
}

fn backup_info_inner(path: &str, password: Option<&str>, live: Option<&Path>) -> AppResult<BackupInfo> {
    let file_size_bytes = std::fs::metadata(path)?.len();
    let staged = stage_backup(Path::new(path), password, live)?;
    let conn = staged.open()?;

    let account_count = count_table(&conn, "accounts")?;
    let category_count = count_table(&conn, "categories")?;
    let transaction_count = count_table(&conn, "transactions")?;
    let recurring_count = count_table(&conn, "recurring_transactions")?;

    let (date_range_from, date_range_to): (Option<String>, Option<String>) = conn.query_row(
        "SELECT MIN(date), MAX(date) FROM transactions",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).unwrap_or((None, None));

    Ok(BackupInfo {
        file_size_bytes,
        account_count,
        category_count,
        transaction_count,
        recurring_count,
        date_range_from,
        date_range_to,
    })
}

// ── Helpers ─────────────────────────────────────────────────────────

/// The file behind a connection; None for an in-memory database.
fn db_file(conn: &Connection) -> Option<PathBuf> {
    conn.path().filter(|p| !p.is_empty()).map(PathBuf::from)
}

/// True if `path` is the live database or one of its WAL files.
fn is_live_file(path: &Path, live: Option<&Path>) -> bool {
    live.is_some_and(|live| {
        ["", "-wal", "-shm"].iter().any(|s| same_file(path, &with_suffix(live, s)))
    })
}

/// True if both paths name the same file, whether or not it exists yet.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(x), Ok(y)) = (std::fs::metadata(a), std::fs::metadata(b)) {
            if (x.dev(), x.ino()) == (y.dev(), y.ino()) {
                return true;
            }
        }
    }
    // Ignores case, as macOS and Windows file systems do by default.
    let resolve = |p: &Path| {
        let full = std::fs::canonicalize(p).ok().or_else(|| {
            let parent = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
            Some(std::fs::canonicalize(parent).ok()?.join(p.file_name()?))
        })?;
        Some(full.to_string_lossy().to_lowercase())
    };
    matches!((resolve(a), resolve(b)), (Some(x), Some(y)) if x == y)
}

/// Copies contents only, so a read-only original still gives a writable copy.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut copy = std::fs::File::create(to)?;
    std::io::copy(&mut source, &mut copy)?;
    copy.sync_all()
}

fn check_integrity(conn: &Connection, what: &str) -> AppResult<()> {
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if integrity != "ok" {
        return Err(AppError::Validation(
            format!("{} integrity check failed: {}", what, integrity),
        ));
    }
    Ok(())
}

/// Column names of a table; empty if there is no such table.
fn columns(conn: &Connection, schema: &str, table: &str) -> AppResult<Vec<String>> {
    let names = conn
        .prepare("SELECT name FROM pragma_table_info(?1, ?2)")?
        .query_map([table, schema], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(names)
}

fn count_table(conn: &Connection, table: &str) -> AppResult<i64> {
    let sql = format!("SELECT COUNT(*) FROM {}", table);
    let count: i64 = conn.query_row(&sql, [], |row| row.get(0))?;
    Ok(count)
}

// ── Tests ───────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::encryption::enable_encryption_inner;
    use crate::db::open_db;
    use crate::db::migrations::{run_migrations, seed_test_data};

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        conn
    }

    #[test]
    fn test_backup_creates_valid_copy() {
        let conn = setup_db();
        let dir = tempfile::tempdir().unwrap();
        let backup_path = dir.path().join("backup.db");

        // Use backup API directly (mirroring create_backup logic)
        let mut dst = Connection::open(&backup_path).unwrap();
        let backup = rusqlite::backup::Backup::new(&conn, &mut dst).unwrap();
        backup.run_to_completion(100, std::time::Duration::from_millis(10), None).unwrap();
        drop(backup);
        drop(dst);

        // Verify the backup is valid
        let backup_conn = Connection::open(&backup_path).unwrap();
        let integrity: String = backup_conn.query_row(
            "PRAGMA integrity_check", [], |row| row.get(0),
        ).unwrap();
        assert_eq!(integrity, "ok");

        // Verify data was copied
        let count: i64 = backup_conn.query_row(
            "SELECT COUNT(*) FROM accounts", [], |row| row.get(0),
        ).unwrap();
        assert!(count > 0, "Backup should contain accounts");
    }

    #[test]
    fn test_backup_info() {
        let conn = setup_db();
        let dir = tempfile::tempdir().unwrap();
        let backup_path = dir.path().join("info_test.db");

        let mut dst = Connection::open(&backup_path).unwrap();
        let backup = rusqlite::backup::Backup::new(&conn, &mut dst).unwrap();
        backup.run_to_completion(100, std::time::Duration::from_millis(10), None).unwrap();
        drop(backup);
        drop(dst);

        let info = backup_info_inner(backup_path.to_str().unwrap(), None, None).unwrap();
        assert!(info.account_count > 0);
        assert!(info.category_count > 0);
        assert!(info.file_size_bytes > 0);
    }

    #[test]
    fn test_restore_backup() {
        let mut conn = setup_db();

        // Create a backup
        let dir = tempfile::tempdir().unwrap();
        let backup_path = dir.path().join("restore_test.db");
        let mut dst = Connection::open(&backup_path).unwrap();
        let backup = rusqlite::backup::Backup::new(&conn, &mut dst).unwrap();
        backup.run_to_completion(100, std::time::Duration::from_millis(10), None).unwrap();
        drop(backup);
        drop(dst);

        // Modify the original DB
        let now = "2026-01-01T00:00:00Z";
        let account_id: String = conn.query_row(
            "SELECT id FROM accounts LIMIT 1", [], |row| row.get(0),
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_id, date, amount, kind, payee, description, is_cleared, created_at, updated_at)
             VALUES ('extra-tx', ?1, '2026-06-01', 9999, 'expense', 'Extra', 'Should be gone after restore', 0, ?2, ?2)",
            rusqlite::params![account_id, now],
        ).unwrap();
        let count_before: i64 = conn.query_row(
            "SELECT COUNT(*) FROM transactions", [], |row| row.get(0),
        ).unwrap();

        // Restore from backup (need &mut for destination)
        {
            let src = Connection::open(&backup_path).unwrap();
            let restore = rusqlite::backup::Backup::new(&src, &mut conn).unwrap();
            restore.run_to_completion(100, std::time::Duration::from_millis(10), None).unwrap();
        }

        let count_after: i64 = conn.query_row(
            "SELECT COUNT(*) FROM transactions", [], |row| row.get(0),
        ).unwrap();
        assert!(count_after < count_before, "Restore should remove extra transaction");

        // Verify the extra transaction is gone
        let extra_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM transactions WHERE id = 'extra-tx'", [], |row| row.get(0),
        ).unwrap();
        assert_eq!(extra_count, 0, "Extra transaction should be gone after restore");
    }

    #[test]
    fn restoring_a_backup_from_before_debt_payoff_upgrades_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        let count = |c: &Connection, sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();

        // Put the backup file back to the layout before debt payoff was added.
        let old = Connection::open(&path).unwrap();
        run_migrations(&old).unwrap();
        seed_test_data(&old).unwrap();
        old.execute_batch(
            "INSERT INTO recurring_transactions (id, account_id, payee, amount, kind, frequency, start_date, next_date, created_at, updated_at)
             SELECT 'old-bill', id, 'Rent', 100, 'expense', 'monthly', '2026-01-01', '2026-01-01', '', '' FROM accounts LIMIT 1;
             DROP TABLE debts;
             ALTER TABLE recurring_transactions DROP COLUMN is_debt;
             DELETE FROM tags WHERE name = 'Debt';",
        ).unwrap();
        assert!(old.prepare("SELECT * FROM debts").is_err());
        assert!(old.prepare("SELECT is_debt FROM recurring_transactions").is_err());
        let transactions = count(&old, "SELECT COUNT(*) FROM transactions");
        let accounts = count(&old, "SELECT COUNT(*) FROM accounts");
        assert!(transactions > 0 && accounts > 0);
        drop(old);

        let mut live = Connection::open_in_memory().unwrap();
        run_migrations(&live).unwrap();
        restore_backup_inner(path.to_str().unwrap(), None, &mut live).unwrap();

        assert_eq!(count(&live, "SELECT COUNT(*) FROM transactions"), transactions);
        assert_eq!(count(&live, "SELECT COUNT(*) FROM accounts"), accounts);
        assert_eq!(count(&live, "SELECT is_debt FROM recurring_transactions WHERE id = 'old-bill'"), 0);
        assert_eq!(count(&live, "SELECT COUNT(*) FROM debts"), 0);
        assert_eq!(count(&live, "SELECT COUNT(*) FROM tags WHERE name = 'Debt'"), 1);
    }

    #[test]
    fn restoring_keeps_category_groups_as_the_backup_had_them() {
        const GROUPS: &str = "SELECT COUNT(*) FROM category_groups";
        const GROUPED: &str = "SELECT COUNT(*) FROM categories WHERE group_id IS NOT NULL";
        let count = |c: &Connection, sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        let cases = [
            // Every group deleted: none may come back.
            ("UPDATE categories SET group_id = NULL; DELETE FROM category_groups", 0, 0),
            // A backup from before groups gets the defaults.
            ("ALTER TABLE categories DROP COLUMN group_id; DROP TABLE category_groups", 4, 15),
            // A group of the user's own comes back with its category.
            ("UPDATE categories SET group_id = NULL; DELETE FROM category_groups;
              INSERT INTO category_groups VALUES ('g', 'Pets', 0, '', '');
              UPDATE categories SET group_id = 'g' WHERE name = 'Food'", 1, 1),
        ];
        for (sql, groups, grouped) in cases {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("backup.db");
            let old = Connection::open(&path).unwrap();
            run_migrations(&old).unwrap();
            old.execute_batch(sql).unwrap();
            drop(old);

            let mut live = Connection::open_in_memory().unwrap();
            run_migrations(&live).unwrap();
            restore_backup_inner(path.to_str().unwrap(), None, &mut live).unwrap();
            // The next start must not change the result either.
            run_migrations(&live).unwrap();

            assert_eq!(count(&live, GROUPS), groups, "{sql}");
            assert_eq!(count(&live, GROUPED), grouped, "{sql}");
        }
    }

    #[test]
    fn test_integrity_check_on_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        let corrupt_path = dir.path().join("corrupt.db");
        std::fs::write(&corrupt_path, b"not a database").unwrap();

        let result = backup_info_inner(corrupt_path.to_str().unwrap(), None, None);
        assert!(result.is_err(), "Should fail on corrupt file");
    }

    const PW: &str = "it's secret";

    /// A file-backed state like the running app's, holding the test data.
    fn app_state(dir: &Path, password: Option<&str>) -> (DbState, PathBuf) {
        let path = dir.join("privacyfinance.db");
        let state = open_db(&path).unwrap();
        seed_test_data(&state.write_conn.lock().unwrap()).unwrap();
        if let Some(password) = password {
            enable_encryption_inner(&state, &path, password).unwrap();
        }
        (state, path)
    }

    fn run(state: &DbState, sql: &str) {
        state.write_conn.lock().unwrap().execute_batch(sql).unwrap();
    }

    fn number(state: &DbState, sql: &str) -> i64 {
        state.read_conn.lock().unwrap().query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// Every user row, to show that data did or did not change.
    fn snapshot(state: &DbState) -> Vec<String> {
        let conn = state.read_conn.lock().unwrap();
        let mut statement = conn.prepare(
            "SELECT name FROM accounts UNION ALL
             SELECT id || payee || amount FROM transactions UNION ALL
             SELECT key || value FROM settings UNION ALL
             SELECT name FROM categories ORDER BY 1",
        ).unwrap();
        let rows = statement.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        rows
    }

    fn restore(state: &DbState, path: &Path, password: Option<&str>) -> AppResult<()> {
        restore_backup_inner(path.to_str().unwrap(), password, &mut state.write_conn.lock().unwrap())
    }

    /// A backup made by the app from its own separate database.
    fn backup_in(dir: &Path, password: Option<&str>) -> (PathBuf, Vec<String>) {
        let (state, _) = app_state(dir, password);
        run(&state, "INSERT INTO settings VALUES ('currency_symbol', 'kr', '')");
        let backup = dir.join("backup.db");
        create_backup_inner(&state, &backup).unwrap();
        (backup, snapshot(&state))
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn backup_of_encrypted_database_is_encrypted_with_the_same_password() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let (state, _) = app_state(dir.path(), Some(PW));
        run(&state, "INSERT INTO settings VALUES ('latest', 'still in the WAL', '')");
        let backup = out.path().join("backup.db");

        create_backup_inner(&state, &backup).unwrap();

        assert!(is_db_encrypted(&backup).unwrap());
        assert_eq!(files_in(out.path()), ["backup.db"]);
        let conn = Connection::open(&backup).unwrap();
        conn.execute_batch(&format!("PRAGMA key = '{}';", escape_pragma(PW))).unwrap();
        check_integrity(&conn, "Backup").unwrap();
        assert_eq!(count_table(&conn, "settings").unwrap(), 1);
        assert_eq!(count_table(&conn, "accounts").unwrap(), 3);
    }

    #[test]
    fn backup_of_plain_database_is_plain_and_replaces_an_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let (state, _) = app_state(dir.path(), None);
        let backup = out.path().join("backup.db");
        std::fs::write(&backup, b"an older file").unwrap();

        create_backup_inner(&state, &backup).unwrap();

        assert!(!is_db_encrypted(&backup).unwrap());
        assert_eq!(files_in(out.path()), ["backup.db"]);
        assert_eq!(count_table(&Connection::open(&backup).unwrap(), "accounts").unwrap(), 3);
    }

    #[test]
    fn failed_backup_leaves_no_file_and_keeps_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let (state, path) = app_state(dir.path(), Some(PW));
        let backup = out.path().join("backup.db");
        std::fs::write(&backup, b"an older backup").unwrap();

        // Another reader keeps the WAL from being checkpointed.
        let other = Connection::open(&path).unwrap();
        other.execute_batch(&format!("PRAGMA key = '{}';", escape_pragma(PW))).unwrap();
        other.execute_batch("BEGIN; SELECT count(*) FROM accounts;").unwrap();
        run(&state, "INSERT INTO settings VALUES ('newer', 'than the reader', '')");

        assert!(create_backup_inner(&state, &backup).is_err());
        assert_eq!(std::fs::read(&backup).unwrap(), b"an older backup");
        assert_eq!(files_in(out.path()), ["backup.db"]);
    }

    #[test]
    fn backup_and_restore_refuse_the_database_in_use() {
        for password in [None, Some(PW)] {
            let dir = tempfile::tempdir().unwrap();
            let (state, path) = app_state(dir.path(), password);
            let before = snapshot(&state);

            let mut targets = vec![
                path.clone(),
                with_suffix(&path, "-wal"),
                with_suffix(&path, "-shm"),
                dir.path().join("PrivacyFinance.DB"),
            ];
            #[cfg(unix)]
            {
                let link = dir.path().join("link.db");
                std::os::unix::fs::symlink(&path, &link).unwrap();
                targets.push(link);
            }
            for target in targets {
                let error = create_backup_inner(&state, &target).unwrap_err().to_string();
                assert!(error.contains("database in use"), "{error}");
                let error = restore(&state, &target, password).unwrap_err().to_string();
                assert!(error.contains("database in use"), "{error}");
            }
            assert_eq!(snapshot(&state), before);
        }
    }

    #[test]
    fn restore_works_for_every_mix_of_plain_and_encrypted() {
        for backup_password in [None, Some(PW)] {
            for live_password in [None, Some("live password")] {
                let source = tempfile::tempdir().unwrap();
                let (backup, expected) = backup_in(source.path(), backup_password);
                let original = std::fs::read(&backup).unwrap();
                let dir = tempfile::tempdir().unwrap();
                let (state, path) = app_state(dir.path(), live_password);
                run(&state, "UPDATE accounts SET name = name || ' (changed)';
                             INSERT INTO settings VALUES ('only_live', '1', '')");

                restore(&state, &backup, backup_password).unwrap();

                assert_eq!(snapshot(&state), expected);
                let indexed = number(&state, "SELECT COUNT(*) FROM transactions_fts");
                assert_eq!(indexed, number(&state, "SELECT COUNT(*) FROM transactions"));
                let matches = number(&state, "SELECT COUNT(*) FROM transactions_fts WHERE transactions_fts MATCH 'acme'");
                assert!(matches > 0);
                assert_eq!(is_db_encrypted(&path).unwrap(), live_password.is_some());
                if let Some(password) = live_password {
                    let conn = Connection::open(&path).unwrap();
                    conn.execute_batch(&format!("PRAGMA key = '{password}';")).unwrap();
                    assert_eq!(count_table(&conn, "accounts").unwrap(), 3);
                }
                let foreign_keys: i64 = state.write_conn.lock().unwrap()
                    .query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
                assert_eq!(foreign_keys, 1);
                assert!(!with_suffix(&path, ".restore").exists());
                assert_eq!(std::fs::read(&backup).unwrap(), original);
            }
        }
    }

    #[test]
    fn failed_restore_changes_nothing() {
        let source = tempfile::tempdir().unwrap();
        let (encrypted, _) = backup_in(source.path(), Some(PW));
        let other = tempfile::tempdir().unwrap();
        let (plain, _) = backup_in(other.path(), None);
        // A copy of the plain backup, damaged by `sql`.
        let damaged = |name: &str, sql: &str| {
            let copy = other.path().join(name);
            std::fs::copy(&plain, &copy).unwrap();
            let conn = Connection::open(&copy).unwrap();
            conn.execute_batch(&format!("PRAGMA foreign_keys = OFF; {sql}")).unwrap();
            copy
        };
        let foreign = other.path().join("foreign.db");
        Connection::open(&foreign).unwrap().execute_batch("CREATE TABLE notes (x)").unwrap();
        let empty = other.path().join("empty.db");
        std::fs::write(&empty, b"").unwrap();
        let wrong_columns = damaged("columns.db", "ALTER TABLE accounts DROP COLUMN currency_code");
        // Only found after the live tables have been emptied and refilled.
        let orphan = damaged("orphan.db", "UPDATE transactions SET account_id = 'gone'");

        for live_password in [None, Some("live password")] {
            let dir = tempfile::tempdir().unwrap();
            let (state, path) = app_state(dir.path(), live_password);
            run(&state, "INSERT INTO settings VALUES ('only_live', '1', '')");
            let before = snapshot(&state);
            let fails = |file: &Path, password: Option<&str>, expected: &str| {
                let error = restore(&state, file, password).unwrap_err().to_string();
                assert!(error.contains(expected), "{file:?}: {error}");
                assert_eq!(snapshot(&state), before);
                assert!(!with_suffix(&path, ".restore").exists());
            };

            fails(&encrypted, None, NEEDS_PASSWORD);
            fails(&encrypted, Some(""), NEEDS_PASSWORD);
            fails(&encrypted, Some("wrong"), "Incorrect password");
            fails(&foreign, None, NOT_A_BACKUP);
            fails(&empty, None, NOT_A_BACKUP);
            fails(&wrong_columns, None, NOT_A_BACKUP);
            fails(&orphan, None, "missing data");
            let missing = other.path().join("missing.db");
            fails(&missing, None, "IO error");
            assert!(!missing.exists());
            // Still writable, with foreign keys enforced.
            let orphan_insert = state.write_conn.lock().unwrap().execute(
                "INSERT INTO transaction_tags VALUES ('none', 'none', '')", []);
            assert!(orphan_insert.is_err());
        }
    }

    #[test]
    fn info_of_encrypted_backup_needs_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let (backup, _) = backup_in(dir.path(), Some(PW));
        let path = backup.to_str().unwrap();

        let error = backup_info_inner(path, None, None).unwrap_err().to_string();
        assert!(error.contains(NEEDS_PASSWORD), "{error}");
        let info = backup_info_inner(path, Some(PW), None).unwrap();
        assert_eq!(info.account_count, 3);
        assert!(info.transaction_count > 0);
    }

    #[test]
    fn read_only_backup_can_be_restored() {
        let source = tempfile::tempdir().unwrap();
        let (backup, expected) = backup_in(source.path(), None);
        let mut permissions = std::fs::metadata(&backup).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&backup, permissions).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (state, _) = app_state(dir.path(), None);
        run(&state, "UPDATE accounts SET name = name || ' (changed)'");

        restore(&state, &backup, None).unwrap();

        assert_eq!(snapshot(&state), expected);
    }
}
