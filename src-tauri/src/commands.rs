use crate::appwindows::{self, AppWindow};
use crate::workspaces::{WorkspaceState, Workspaces};

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, State};

/// Last foreground app name seen by the foreground poller.
#[derive(Default)]
pub struct Foreground(pub Mutex<String>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BarState {
    workspaces: WorkspaceState,
    windows: Vec<AppWindow>,
    foreground_app: String,
}

#[tauri::command]
pub fn get_state(
    workspaces: State<'_, Workspaces>,
    foreground: State<'_, Foreground>,
) -> BarState {
    BarState {
        workspaces: workspaces.snapshot(),
        windows: workspaces.windows(),
        foreground_app: foreground.0.lock().unwrap().clone(),
    }
}

/// `index` is 0-based. Runs off the main thread because it waits on the
/// COM worker.
#[tauri::command(async)]
pub fn switch_desktop(
    index: usize,
    workspaces: State<'_, Workspaces>,
) -> Result<(), String> {
    workspaces.switch(index)
}

#[tauri::command]
pub fn focus_window(hwnd: isize) -> Result<(), String> {
    appwindows::focus(hwnd)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn restart_app(app: AppHandle) {
    // restart() exits the process without destroying windows, so release
    // the reserved screen area first.
    crate::appbar::unregister();
    app.restart();
}
