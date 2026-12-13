use crate::ingest;
use crate::paths::{claude_projects_dir, database_path, heimdall_data_dir};
use crate::state::AppState;
use crate::store::{SessionDetail, SessionSummary};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathsInfo {
    pub claude_projects_dir: String,
    pub heimdall_data_dir: String,
    pub database_path: String,
}

#[tauri::command]
pub fn get_paths() -> PathsInfo {
    PathsInfo {
        claude_projects_dir: claude_projects_dir().display().to_string(),
        heimdall_data_dir: heimdall_data_dir().display().to_string(),
        database_path: database_path().display().to_string(),
    }
}

#[tauri::command]
pub fn list_sessions(state: tauri::State<'_, AppState>) -> Result<Vec<SessionSummary>, String> {
    state.store.list_sessions().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_session_detail(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Option<SessionDetail>, String> {
    state
        .store
        .get_session_detail(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn rescan(state: tauri::State<'_, AppState>) -> Result<usize, String> {
    ingest::scan_all(&state.store, &claude_projects_dir()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_fixture(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<String, String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(format!("fixture not found: {path}"));
    }
    // Place under a synthetic projects slug so layout matches production.
    let dest_root = claude_projects_dir().join("-heimdall-fixtures");
    std::fs::create_dir_all(&dest_root).map_err(|e| e.to_string())?;
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("fixture.jsonl");
    let dest = dest_root.join(name);
    std::fs::copy(&p, &dest).map_err(|e| e.to_string())?;
    ingest::ingest_file(&state.store, &dest).map_err(|e| e.to_string())?;
    Ok(dest.display().to_string())
}
