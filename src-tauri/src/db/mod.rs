pub mod migrations;
mod tests;

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use crate::error::AppResult;
use migrations::run_migrations;

/// Holds the database connections.
/// write_conn is mutex-protected — only one writer at a time.
/// read_conn is for queries and dashboard aggregation (WAL allows concurrent reads).
pub struct DbState {
    pub write_conn: Mutex<Connection>,
    pub read_conn: Mutex<Connection>,
}

/// Tests whether a SQLite file is encrypted by checking its 16-byte header.
fn is_db_encrypted(path: &std::path::Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut buf = [0u8; 16];
    match f.read_exact(&mut buf) {
        Ok(()) => &buf != b"SQLite format 3\0",
        Err(_) => false,
    }
}

/// `path` with `suffix` appended to the file name (`x.db` + `-wal` = `x.db-wal`).
pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Removes a database file and its SQLite side files. Missing files are fine.
pub(crate) fn remove_db_files(path: &Path) {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(with_suffix(path, suffix));
    }
}

/// Removes the copies an interrupted encryption change or restore leaves beside
/// the database; some of them are readable without the password. Does nothing
/// without a main database, when a copy could be all that is left.
pub(crate) fn remove_leftovers(db_path: &Path) {
    if !db_path.exists() {
        return;
    }
    for suffix in [".enc", ".plain", ".restore"] {
        remove_db_files(&with_suffix(db_path, suffix));
    }
}

/// Opens the database, runs migrations, and returns a DbState.
/// DB file lives in the Tauri app data directory.
/// If the DB is encrypted, connections are opened but migrations are skipped
/// until the user provides the password via unlock_database.
pub fn init_db(app: &AppHandle) -> AppResult<DbState> {
    let app_dir = app
        .path()
        .app_data_dir()
        .expect("failed to resolve app data directory");

    std::fs::create_dir_all(&app_dir)?;

    open_db(&app_dir.join("privacyfinance.db"))
}

pub(crate) fn open_db(db_path: &Path) -> AppResult<DbState> {
    remove_leftovers(db_path);

    if is_db_encrypted(db_path) {
        // DB is encrypted — open connections but don't run migrations.
        // The unlock_database command will set the key and reinitialize.
        let write_conn = Connection::open(db_path)?;
        let read_conn = Connection::open(db_path)?;
        return Ok(DbState {
            write_conn: Mutex::new(write_conn),
            read_conn: Mutex::new(read_conn),
        });
    }

    let write_conn = Connection::open(db_path)?;
    write_conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    run_migrations(&write_conn)?;

    let read_conn = Connection::open(db_path)?;
    read_conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;

    Ok(DbState {
        write_conn: Mutex::new(write_conn),
        read_conn: Mutex::new(read_conn),
    })
}

#[cfg(test)]
mod leftover_tests {
    use super::*;

    #[test]
    fn startup_removes_copies_left_by_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("privacyfinance.db");
        let names = ["privacyfinance.db.plain", "privacyfinance.db.enc", "privacyfinance.db.restore"];
        let copies: Vec<PathBuf> = names.iter().map(|n| dir.path().join(n)).collect();
        for copy in &copies {
            std::fs::write(copy, b"readable").unwrap();
        }

        // No main database yet: a copy could be all that is left, so keep it.
        remove_leftovers(&path);
        assert!(copies.iter().all(|c| c.exists()));

        std::fs::File::create(&path).unwrap();
        drop(open_db(&path).unwrap());
        assert!(copies.iter().all(|c| !c.exists()));
        assert!(path.exists());
    }
}
