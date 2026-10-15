use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// Last published value of one widget, so windows that load late (or the
/// popover, which is hidden most of the time) can ask for a snapshot.
pub struct Live<T>(Mutex<T>);

impl<T: Clone + Default> Default for Live<T> {
    fn default() -> Self {
        Self(Mutex::new(T::default()))
    }
}

impl<T: Clone> Live<T> {
    pub fn get(&self) -> T {
        self.0.lock().unwrap().clone()
    }
}

/// Stores `next` and emits it as `event`, unless it equals the last value.
pub fn publish<T>(app: &AppHandle, event: &str, next: T)
where
    T: Clone + PartialEq + Serialize + Send + Sync + 'static,
{
    let live = app.state::<Live<T>>();
    let mut current = live.0.lock().unwrap();

    if *current == next {
        return;
    }

    *current = next.clone();
    drop(current);

    if let Err(error) = app.emit(event, next) {
        eprintln!("Failed to emit {event}: {error}");
    }
}
