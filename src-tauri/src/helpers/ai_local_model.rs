use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use serde::Serialize;
use crate::error::{AppError, AppResult};

/// Status of the local AI model
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub installed: bool,
    pub model_name: String,
    pub model_path: Option<String>,
    pub model_size_bytes: Option<u64>,
    pub ready: bool,
    pub downloading: bool,
}

/// Configuration for the local model
pub const MODEL_NAME: &str = "qwen2.5-coder-1.5b-instruct";
pub const MODEL_FILENAME: &str = "qwen2.5-coder-1.5b-instruct-q4_k_m.gguf";
pub const MODEL_URL: &str = "https://huggingface.co/Qwen/Qwen2.5-Coder-1.5B-Instruct-GGUF/resolve/f86cb2c1fa58255f8052cc32aeede1b7482d4361/qwen2.5-coder-1.5b-instruct-q4_k_m.gguf";
pub const MODEL_SIZE_APPROX: u64 = 1_000_000_000; // ~1GB
/// Expected SHA-256 checksum for the model file (verified after download)
pub const MODEL_SHA256: &str = "cc324af070c2ecbfd324a30884d2f951a7ff756aba85cb811a6ec436933bb046";

/// Get the model storage directory
pub fn get_models_dir(app_data_dir: &PathBuf) -> PathBuf {
    app_data_dir.join("models")
}

/// Get the full path to the model file
pub fn get_model_path(app_data_dir: &PathBuf) -> PathBuf {
    get_models_dir(app_data_dir).join(MODEL_FILENAME)
}

static DOWNLOADING: AtomicBool = AtomicBool::new(false);
/// Guards the final model file: verification may delete it, a download renames onto it.
static MODEL_FILE_LOCK: Mutex<()> = Mutex::new(());

/// Held for the length of a download; only one can exist at a time.
pub struct DownloadGuard(());

impl DownloadGuard {
    pub fn acquire() -> AppResult<Self> {
        if DOWNLOADING.swap(true, Ordering::SeqCst) {
            return Err(AppError::Validation("A model download is already running".to_string()));
        }
        Ok(DownloadGuard(()))
    }
}

impl Drop for DownloadGuard {
    fn drop(&mut self) {
        DOWNLOADING.store(false, Ordering::SeqCst);
    }
}

/// Check if the model is installed
pub fn check_model_status(app_data_dir: &PathBuf) -> ModelStatus {
    let model_path = get_model_path(app_data_dir);
    let model_installed = verified_model(&model_path, MODEL_SHA256);
    let size = if model_installed {
        std::fs::metadata(&model_path).ok().map(|m| m.len())
    } else {
        None
    };

    ModelStatus {
        installed: model_installed,
        model_name: MODEL_NAME.to_string(),
        model_path: if model_installed { Some(model_path.to_string_lossy().to_string()) } else { None },
        model_size_bytes: size,
        ready: model_installed,
        downloading: DOWNLOADING.load(Ordering::SeqCst),
    }
}

/// Download the GGUF model (if not already present).
/// Progress callback receives (downloaded_bytes, total_bytes).
pub fn download_model(
    _guard: DownloadGuard,
    app_data_dir: &PathBuf,
    progress_callback: impl Fn(u64, u64) + Send + 'static,
) -> AppResult<()> {
    let models_dir = get_models_dir(app_data_dir);
    std::fs::create_dir_all(&models_dir).map_err(AppError::Io)?;

    let model_path = get_model_path(app_data_dir);
    if verified_model(&model_path, MODEL_SHA256) {
        return Ok(());
    }

    eprintln!("[AI Search] Downloading model from {}", MODEL_URL);
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(60))
        .build();
    let response = agent.get(MODEL_URL)
        .call()
        .map_err(|e| AppError::Validation(format!("failed to download model: {e}")))?;

    let model_total = response.header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(MODEL_SIZE_APPROX);

    save_verified(response.into_reader(), model_total, &model_path, MODEL_SHA256, progress_callback)?;
    eprintln!("[AI Search] Model downloaded and verified at {:?}", model_path);
    Ok(())
}

/// Stream into `<model>.part`, verify its checksum, then rename it to the final path.
/// The `.part` file is removed on any error.
fn save_verified(
    reader: impl Read,
    total: u64,
    model_path: &Path,
    sha256: &str,
    progress_callback: impl Fn(u64, u64),
) -> AppResult<()> {
    let part_path = model_path.with_extension("gguf.part");
    // `write_part` closes the file before returning, so it can be removed on Windows too.
    let result = write_part(reader, total, &part_path, progress_callback).and_then(|()| {
        let hash = file_sha256(&part_path)?;
        if hash != sha256 {
            return Err(AppError::Validation(format!(
                "Model checksum mismatch: expected {sha256}, got {hash}. The download may be incomplete or corrupted."
            )));
        }
        let _lock = MODEL_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::rename(&part_path, model_path).map_err(AppError::Io)?;
        write_marker(model_path, sha256);
        Ok(())
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    result
}

/// Copy `reader` into a new file, reporting progress once per percent of `total`.
fn write_part(
    mut reader: impl Read,
    total: u64,
    part_path: &Path,
    progress_callback: impl Fn(u64, u64),
) -> AppResult<()> {
    let mut file = std::fs::File::create(part_path).map_err(AppError::Io)?;
    let mut buffer = [0u8; 65536];
    let mut downloaded: u64 = 0;
    let mut last_percent = 0;
    loop {
        let n = reader.read(&mut buffer).map_err(AppError::Io)?;
        if n == 0 { break; }
        file.write_all(&buffer[..n]).map_err(AppError::Io)?;
        downloaded += n as u64;
        let percent = (downloaded.saturating_mul(100) / total.max(1)).min(100);
        if percent > last_percent {
            last_percent = percent;
            progress_callback(downloaded, total);
        }
    }
    file.sync_all().map_err(AppError::Io)?;
    Ok(())
}

fn marker_path(model_path: &Path) -> PathBuf {
    model_path.with_extension("gguf.verified")
}

/// What the marker holds when the file at `model_path`, at its current size, passed.
fn marker_contents(model_path: &Path, sha256: &str) -> Option<String> {
    let size = std::fs::metadata(model_path).ok()?.len();
    Some(format!("{sha256} {size}"))
}

fn write_marker(model_path: &Path, sha256: &str) {
    if let Some(contents) = marker_contents(model_path, sha256) {
        // Losing the marker only costs one more hash on the next check.
        let _ = std::fs::write(marker_path(model_path), contents);
    }
}

/// True when the file at `model_path` is the complete model. It is hashed only when it has
/// no matching marker: a pass writes one, and a file that fails (a truncated download from
/// an older version) is deleted, so neither is hashed again.
fn verified_model(model_path: &Path, sha256: &str) -> bool {
    let _lock = MODEL_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(expected) = marker_contents(model_path, sha256) else { return false };
    if std::fs::read_to_string(marker_path(model_path)).is_ok_and(|m| m == expected) {
        return true;
    }
    match file_sha256(model_path) {
        Ok(hash) if hash == sha256 => {
            write_marker(model_path, sha256);
            true
        }
        Ok(_) => {
            eprintln!("[AI Search] Removing incomplete or corrupted model at {:?}", model_path);
            let _ = std::fs::remove_file(model_path);
            false
        }
        Err(e) => {
            eprintln!("[AI Search] Could not verify model: {e}");
            false
        }
    }
}

fn file_sha256(path: &Path) -> AppResult<String> {
    use sha2::{Sha256, Digest};

    let mut file = std::fs::File::open(path).map_err(AppError::Io)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let n = file.read(&mut buffer).map_err(AppError::Io)?;
        if n == 0 { break; }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// SHA-256 of `abc`.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn good_download_is_renamed_and_marked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.gguf");
        save_verified(&b"abc"[..], 3, &path, ABC, |_, _| {}).unwrap();
        assert_eq!(files(dir.path()), ["m.gguf", "m.gguf.verified"]);
        assert!(verified_model(&path, ABC));
    }

    #[test]
    fn truncated_download_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.gguf");
        assert!(save_verified(&b"ab"[..], 3, &path, ABC, |_, _| {}).is_err());
        assert!(files(dir.path()).is_empty());
    }

    #[test]
    fn failed_read_removes_part_file() {
        struct Broken(bool);
        impl Read for Broken {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if std::mem::replace(&mut self.0, true) {
                    return Err(std::io::Error::other("connection reset"));
                }
                buf[0] = b'a';
                Ok(1)
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.gguf");
        assert!(save_verified(Broken(false), 3, &path, ABC, |_, _| {}).is_err());
        assert!(files(dir.path()).is_empty());
    }

    #[test]
    fn truncated_file_from_old_version_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.gguf");
        std::fs::write(&path, "ab").unwrap();
        assert!(!verified_model(&path, ABC));
        assert!(!path.exists(), "removed so it can be downloaded again");
    }

    #[test]
    fn truncated_model_reports_not_installed_in_status() {
        let dir = tempfile::tempdir().unwrap();
        let app_dir = dir.path().to_path_buf();
        std::fs::create_dir_all(get_models_dir(&app_dir)).unwrap();
        std::fs::write(get_model_path(&app_dir), "half a model").unwrap();
        let status = check_model_status(&app_dir);
        assert!(!status.installed && !status.ready);
    }

    #[test]
    fn marker_skips_rehash_until_the_size_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.gguf");
        std::fs::write(&path, "abc").unwrap();
        assert!(verified_model(&path, ABC), "a good file without a marker is accepted");
        // Same size, different bytes: still accepted, so the file was not read again.
        std::fs::write(&path, "xyz").unwrap();
        assert!(verified_model(&path, ABC));
        std::fs::write(&path, "xy").unwrap();
        assert!(!verified_model(&path, ABC));
    }

    #[test]
    fn progress_is_sent_at_most_once_per_percent() {
        // One byte per read: 1000 reads must not mean 1000 events.
        struct Slow(usize);
        impl Read for Slow {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0 == 0 { return Ok(0); }
                self.0 -= 1;
                buf[0] = 0;
                Ok(1)
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let seen = RefCell::new(Vec::new());
        write_part(Slow(1000), 1000, &dir.path().join("p"), |d, _| seen.borrow_mut().push(d)).unwrap();
        assert_eq!(seen.borrow().len(), 100);
        assert_eq!(seen.borrow().last(), Some(&1000));
    }

    #[test]
    fn only_one_download_at_a_time() {
        let first = DownloadGuard::acquire().unwrap();
        assert!(DownloadGuard::acquire().is_err());
        drop(first);
        assert!(DownloadGuard::acquire().is_ok());
    }
}
