use tauri::{State, AppHandle, Emitter};
use crate::error::{AppError, AppResult};
use crate::helpers::ai_local_model::{self, DownloadGuard, ModelStatus};

/// Managed state for the local AI model
pub struct InferenceServerState {
    pub app_data_dir: std::path::PathBuf,
}

/// Run blocking work (inference, download, hashing) off the async worker threads.
pub(crate) async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Validation(format!("background task failed: {e}")))?
}

/// Check the current status of the AI model. Blocking: the first check of a model file
/// without a verification marker hashes it.
#[tauri::command]
pub async fn ai_model_status(state: State<'_, InferenceServerState>) -> AppResult<ModelStatus> {
    let app_data_dir = state.app_data_dir.clone();
    run_blocking(move || Ok(ai_local_model::check_model_status(&app_data_dir))).await
}

/// Download the AI model, emitting progress events.
#[tauri::command]
pub async fn ai_model_download(app: AppHandle, state: State<'_, InferenceServerState>) -> AppResult<()> {
    let app_data_dir = state.app_data_dir.clone();
    // Refused before any event is emitted, so the running download's listeners are not told it failed.
    let guard = DownloadGuard::acquire()?;

    run_blocking(move || {
        let app_clone = app.clone();
        let result = ai_local_model::download_model(guard, &app_data_dir, move |downloaded, total| {
            let _ = app_clone.emit("ai-model-download-progress", serde_json::json!({
                "downloaded": downloaded,
                "total": total,
                "percent": if total > 0 { (downloaded as f64 / total as f64 * 100.0).min(100.0) as u32 } else { 0 },
            }));
        });

        let payload = match &result {
            Ok(()) => serde_json::json!({ "success": true }),
            Err(e) => serde_json::json!({ "success": false, "error": e.to_string() }),
        };
        let _ = app.emit("ai-model-download-complete", payload);

        result
    })
    .await
}
