mod commands;
mod ingest;
mod paths;
mod state;
mod store;
mod watcher;

use parking_lot::Mutex;
use state::AppState;
use store::Store;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db_path = paths::database_path();
    let store = Store::open(&db_path).expect("open heimdall sqlite store");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            store: store.clone(),
            _watch: Mutex::new(None),
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let state = app.state::<AppState>();
            match watcher::start_watcher(handle, state.store.clone()) {
                Ok(w) => {
                    *state._watch.lock() = Some(w);
                }
                Err(err) => {
                    eprintln!("heimdall: watcher failed to start ({err}); UI still works via rescan");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_paths,
            commands::list_sessions,
            commands::get_session_detail,
            commands::rescan,
            commands::import_fixture,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Heimdall");
}
