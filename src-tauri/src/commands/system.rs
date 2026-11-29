use std::fs;
use std::path::PathBuf;
use std::process::Command;

use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[tauri::command]
pub async fn open_output_folder(path: String) -> AppResult<()> {
    open_folder(path).await
}

#[tauri::command]
pub async fn open_folder(path: String) -> AppResult<()> {
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err(AppError::Validation(format!(
            "folder does not exist: {path}"
        )));
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(AppError::Io)?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(AppError::Io)?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(AppError::Io)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn open_file_in_system(path: String) -> AppResult<()> {
    let target = PathBuf::from(&path);
    if !target.is_file() {
        return Err(AppError::Validation(format!("file does not exist: {path}")));
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(&target)
            .spawn()
            .map_err(AppError::Io)?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(AppError::Io)?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(AppError::Io)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn copy_to_clipboard(text: String) -> AppResult<()> {
    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        use std::process::Stdio;
        let mut child = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "$input | Out-String -Stream | Set-Clipboard",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(AppError::Io)?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes()).map_err(AppError::Io)?;
        }
        let _ = child.wait();
    }
    Ok(())
}

#[tauri::command]
pub async fn get_last_llm_error_log(state: State<'_, AppState>) -> AppResult<Option<String>> {
    let path = state.paths.last_llm_error_log_path();
    if !path.is_file() {
        return Ok(None);
    }
    let content = fs::read_to_string(&path).map_err(AppError::Io)?;
    Ok(Some(content))
}

#[tauri::command]
pub async fn open_last_llm_error_log(state: State<'_, AppState>) -> AppResult<()> {
    let path = state.paths.last_llm_error_log_path();
    open_file_in_system(path.to_string_lossy().to_string()).await
}
