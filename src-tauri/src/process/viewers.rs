use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::async_runtime::JoinHandle;

/// Tasks that send output to the UI until it says that nobody is looking any more.
#[derive(Default)]
pub struct Viewers {
    tasks: Mutex<HashMap<u32, JoinHandle<()>>>,
    next: AtomicU32,
}

impl Viewers {
    /// Returns a number for `end`.
    pub fn start(&self, work: impl Future<Output = ()> + Send + 'static) -> u32 {
        let viewer = self.next.fetch_add(1, Ordering::Relaxed);
        let task = tauri::async_runtime::spawn(work);
        self.tasks().insert(viewer, task);
        viewer
    }

    pub fn end(&self, viewer: u32) {
        if let Some(task) = self.tasks().remove(&viewer) {
            task.abort();
        }
    }

    /// For when the page that shows the output is gone, so that it cannot say so itself.
    pub fn end_all(&self) {
        for (_, task) in self.tasks().drain() {
            task.abort();
        }
    }

    fn tasks(&self) -> MutexGuard<'_, HashMap<u32, JoinHandle<()>>> {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
