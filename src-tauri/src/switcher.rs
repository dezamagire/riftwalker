//! Alt+Tab switcher and Win+Tab Task View. Both are shown in the popover
//! window; the keyboard hook (hotkeys.rs) routes the keys here.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::HWND;

use crate::appwindows::{self, AppWindow};
use crate::workspaces::Workspaces;

struct Switch {
    items: Vec<AppWindow>,
    index: usize,
}

static STATE: Mutex<Option<Switch>> = Mutex::new(None);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitcherState {
    items: Vec<AppWindow>,
    index: usize,
}

/// True while the Alt+Tab switcher is open (Alt is still held).
pub fn active() -> bool {
    STATE.lock().unwrap().is_some()
}

/// Forgets an open switcher without focusing anything (popover closed).
pub fn clear() {
    *STATE.lock().unwrap() = None;
    TASK_VIEW.store(false, std::sync::atomic::Ordering::SeqCst);
}

/// Alt+Tab (or Alt+Shift+Tab): opens the switcher on the previous window, or
/// moves the selection while it is open. Windows are in z-order, so the
/// window before the focused one is the one Alt+Tab should return to.
pub fn step(app: &AppHandle, backwards: bool) {
    let mut state = STATE.lock().unwrap();

    match state.as_mut() {
        Some(switch) => {
            let count = switch.items.len();
            switch.index = if backwards {
                (switch.index + count - 1) % count
            } else {
                (switch.index + 1) % count
            };
            let index = switch.index;
            drop(state);
            let _ = app.emit("switcher-index", index);
        }
        None => {
            let mut items = app.state::<Workspaces>().windows();
            if items.len() < 2 {
                return;
            }
            // Alt+Tab goes by recent use, not the stable bar order.
            let mru = appwindows::mru_order();
            items.sort_by_key(|window| mru.iter().position(|hwnd| *hwnd == window.hwnd).unwrap_or(usize::MAX));

            let current = items.iter().position(|window| window.focused).unwrap_or(0);
            let count = items.len();
            let index = if backwards {
                (current + count - 1) % count
            } else {
                (current + 1) % count
            };

            *state = Some(Switch { items, index });
            drop(state);
            crate::popover::open_centered(app, "switch");
        }
    }
}

/// Alt released: focus the selected window and close the switcher.
pub fn commit(app: &AppHandle) {
    let Some(switch) = STATE.lock().unwrap().take() else {
        return;
    };
    let Some(target) = switch.items.get(switch.index).map(|window| window.hwnd) else {
        return;
    };

    crate::popover::close_popover(app.clone());
    focus(target);
}

/// Esc while the switcher is open: close without changing focus.
pub fn cancel(app: &AppHandle) {
    clear();
    crate::popover::close_popover(app.clone());
}

/// Win+Tab: Task View, shown centred in the popover window.
pub fn open_task_view(app: &AppHandle) {
    TASK_VIEW.store(true, std::sync::atomic::Ordering::SeqCst);
    TV_COLUMN.store(app.state::<Workspaces>().snapshot().active.saturating_sub(1), std::sync::atomic::Ordering::SeqCst);
    crate::popover::open_centered(app, "taskview");
}

fn focus(hwnd: isize) {
    if appwindows::focus(hwnd).is_err() {
        // Windows' foreground lock refused; the same key trick as the
        // workspace refocus gets past it.
        crate::refocus::force_focus(HWND(hwnd as *mut _));
    }
}

#[tauri::command]
pub fn get_switcher() -> Option<SwitcherState> {
    STATE.lock().unwrap().as_ref().map(|switch| SwitcherState {
        items: switch.items.clone(),
        index: switch.index,
    })
}

/// Task View is on screen. While it is, Tab belongs to it and never reaches
/// Windows (whose Task View would open on top of ours).
static TASK_VIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn task_view_open() -> bool {
    TASK_VIEW.load(std::sync::atomic::Ordering::SeqCst)
}

static TV_COLUMN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Tab / Shift+Tab inside Task View: moves the highlighted desktop column.
pub fn task_view_step(app: &AppHandle, backwards: bool) {
    use std::sync::atomic::Ordering;

    let count = app.state::<Workspaces>().snapshot().count.max(1);
    let current = TV_COLUMN.load(Ordering::SeqCst) % count;
    let next = if backwards { (current + count - 1) % count } else { (current + 1) % count };
    TV_COLUMN.store(next, Ordering::SeqCst);
    let _ = app.emit("taskview-column", next);
}
