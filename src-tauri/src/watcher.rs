//! Filesystem watcher for Claude Code session JSONL (append-safe).

use crate::ingest;
use crate::paths::{claude_projects_dir, is_session_transcript};
use crate::store::Store;
use notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, DebouncedEventKind};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub struct WatchHandle {
    _debouncer: notify_debouncer_mini::Debouncer<RecommendedWatcher>,
    _thread: std::thread::JoinHandle<()>,
}

pub fn start_watcher(app: AppHandle, store: Store) -> Result<WatchHandle, String> {
    let projects = claude_projects_dir();
    std::fs::create_dir_all(&projects).map_err(|e| e.to_string())?;

    // Initial scan
    let n = ingest::scan_all(&store, &projects).map_err(|e| e.to_string())?;
    let _ = app.emit("heimdall://sessions-updated", n);

    let (tx, rx) = mpsc::channel::<PathBuf>();

    let mut debouncer = new_debouncer(
        Duration::from_millis(400),
        move |res: DebounceEventResult| {
            if let Ok(events) = res {
                for e in events {
                    if e.kind == DebouncedEventKind::Any {
                        let _ = tx.send(e.path);
                    }
                }
            }
        },
    )
    .map_err(|e| e.to_string())?;

    debouncer
        .watcher()
        .watch(&projects, RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;

    let store_thread = store.clone();
    let app_thread = app.clone();
    let thread = std::thread::spawn(move || {
        while let Ok(path) = rx.recv() {
            if !is_session_transcript(&path) {
                // New project dir created — ignore non-jsonl; recursive watch covers new files.
                continue;
            }
            if let Err(err) = ingest::ingest_file(&store_thread, &path) {
                eprintln!("heimdall ingest error for {}: {err}", path.display());
                continue;
            }
            let _ = app_thread.emit("heimdall://sessions-updated", path.display().to_string());
        }
    });

    Ok(WatchHandle {
        _debouncer: debouncer,
        _thread: thread,
    })
}
