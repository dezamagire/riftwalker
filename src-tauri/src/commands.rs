use crate::appwindows::{self, AppWindow};
use crate::config::{self, Config, ConfigPatch, ConfigState};
use crate::workspaces::{WorkspaceState, Workspaces};


use serde::Serialize;
use tauri::{AppHandle, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BarState {
    workspaces: WorkspaceState,
    windows: Vec<AppWindow>,
}

#[tauri::command]
pub fn get_state(
    workspaces: State<'_, Workspaces>,
) -> BarState {
    BarState {
        workspaces: workspaces.snapshot(),
        windows: workspaces.windows(),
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

#[tauri::command]
pub fn get_config(config: State<'_, ConfigState>) -> Config {
    config.get()
}

/// Only theme and appearance can be changed from the UI.
#[tauri::command]
pub fn update_config(app: AppHandle, patch: ConfigPatch) -> Result<Config, String> {
    config::update(&app, patch)
}

#[tauri::command]
pub fn get_stats(stats: State<'_, crate::live::Live<crate::sysstats::SysStats>>) -> crate::sysstats::SysStats {
    stats.get()
}

/// `index` is 0-based. Moves a window (by handle) to another desktop.
#[tauri::command(async)]
pub fn move_window(hwnd: isize, index: usize) -> Result<(), String> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }

    crate::desktops::move_window(windows::Win32::Foundation::HWND(hwnd as *mut std::ffi::c_void), index)
        .map_err(|error| error.to_string())
}
