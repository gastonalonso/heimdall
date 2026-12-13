use crate::store::Store;
use crate::watcher::WatchHandle;
use parking_lot::Mutex;

pub struct AppState {
    pub store: Store,
    pub _watch: Mutex<Option<WatchHandle>>,
}
