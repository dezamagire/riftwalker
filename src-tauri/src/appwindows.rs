use crate::foreground;

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use windows::core::{BOOL, GUID};
use windows::Win32::{
    Foundation::{HWND, LPARAM},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWM_CLOAKED_APP},
    UI::{
        Shell::IVirtualDesktopManager,
        WindowsAndMessaging::{
            EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow,
            GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
            IsWindowVisible, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GW_OWNER,
            SW_RESTORE, WS_EX_TOOLWINDOW,
        },
    },
};

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppWindow {
    pub hwnd: isize,
    title: String,
    app: String,
    /// 1-based desktop index; 0 when the window is on all desktops or its
    /// desktop is unknown.
    workspace: usize,
    pub focused: bool,
    /// The window flashed for attention and hasn't been focused since.
    urgent: bool,
    /// PNG data URL of the app's icon.
    icon: Option<String>,
}

/// Window classes that pass the alt-tab filter but aren't user windows.
/// Top-level CoreWindows are shell UI (Start, Search, the touch keyboard host);
/// real Store apps sit inside an ApplicationFrameWindow.
const IGNORED_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow"];

/// Top-level windows roughly matching what Alt+Tab shows, across all desktops.
///
/// Windows on other desktops are shell-cloaked, so only app-cloaked windows
/// (suspended UWP frames) are filtered out.
fn list_raw(
    manager: &IVirtualDesktopManager,
    desktop_ids: &[GUID],
    names: &mut HashMap<u32, String>,
    icons: &mut HashMap<isize, Option<String>>,
) -> Vec<AppWindow> {
    let mut handles: Vec<HWND> = Vec::new();

    unsafe {
        let _ = EnumWindows(
            Some(collect),
            LPARAM(&mut handles as *mut Vec<HWND> as isize),
        );
    }

    let own_pid = std::process::id();
    let foreground = unsafe { GetForegroundWindow() };

    handles
        .into_iter()
        .filter_map(|hwnd| unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return None;
            }

            if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null()) {
                return None;
            }

            if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
                return None;
            }

            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut _,
                size_of::<u32>() as u32,
            );

            if cloaked & DWM_CLOAKED_APP != 0 {
                return None;
            }

            let mut class = [0u16; 256];
            let class_len = GetClassNameW(hwnd, &mut class).max(0) as usize;
            let class = String::from_utf16_lossy(&class[..class_len]);

            if IGNORED_CLASSES.contains(&class.as_str()) {
                return None;
            }

            let mut title = [0u16; 512];
            let title_len = GetWindowTextW(hwnd, &mut title).max(0) as usize;

            if title_len == 0 {
                return None;
            }

            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));

            if pid == own_pid {
                return None;
            }

            let app = names
                .entry(pid)
                .or_insert_with(|| foreground::process_name(pid).unwrap_or_default())
                .clone();

            let workspace = manager
                .GetWindowDesktopId(hwnd)
                .ok()
                .and_then(|id| desktop_ids.iter().position(|known| *known == id))
                .map_or(0, |index| index + 1);

            Some(AppWindow {
                hwnd: hwnd.0 as isize,
                title: String::from_utf16_lossy(&title[..title_len]),
                app,
                workspace,
                focused: hwnd == foreground,
                urgent: hwnd != foreground && crate::shellhook::is_urgent(hwnd.0 as isize),
                icon: icons
                    .entry(hwnd.0 as isize)
                    .or_insert_with(|| crate::icons::window_icon(hwnd, pid))
                    .clone(),
            })
        })
        .collect()
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let handles = &mut *(lparam.0 as *mut Vec<HWND>);
    handles.push(hwnd);
    true.into()
}

/// Brings a window to the front, restoring it if minimized.
///
/// Relies on the bar's process having received the click that triggered
/// this, otherwise Windows' foreground lock rejects the request.
pub fn focus(hwnd: isize) -> Result<(), String> {
    let hwnd = HWND(hwnd as *mut std::ffi::c_void);

    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }

        crate::shellhook::clear(hwnd.0 as isize);

        if SetForegroundWindow(hwnd).as_bool() {
            Ok(())
        } else {
            Err("SetForegroundWindow was refused".to_string())
        }
    }
}

/// First-seen order: windows keep their place in the bar and Task View, and
/// new windows go on the end.
static STABLE: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// Most recently focused first; Alt+Tab uses this order.
static MRU: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// Current windows in stable order, with the MRU order updated as a side effect.
pub fn list(
    manager: &IVirtualDesktopManager,
    desktop_ids: &[GUID],
    names: &mut HashMap<u32, String>,
    icons: &mut HashMap<isize, Option<String>>,
) -> Vec<AppWindow> {
    let mut windows = list_raw(manager, desktop_ids, names, icons);
    let live: Vec<isize> = windows.iter().map(|window| window.hwnd).collect();

    {
        let mut stable = STABLE.lock().unwrap();
        stable.retain(|hwnd| live.contains(hwnd));
        for hwnd in &live {
            if !stable.contains(hwnd) {
                stable.push(*hwnd);
            }
        }
        windows.sort_by_key(|window| stable.iter().position(|hwnd| *hwnd == window.hwnd));
    }

    {
        let mut mru = MRU.lock().unwrap();
        mru.retain(|hwnd| live.contains(hwnd));
        for hwnd in &live {
            if !mru.contains(hwnd) {
                mru.push(*hwnd);
            }
        }
        if let Some(focused) = windows.iter().find(|window| window.focused) {
            if let Some(pos) = mru.iter().position(|hwnd| *hwnd == focused.hwnd) {
                let hwnd = mru.remove(pos);
                mru.insert(0, hwnd);
            }
        }
    }

    windows
}

/// Window handles, most recently focused first.
pub fn mru_order() -> Vec<isize> {
    MRU.lock().unwrap().clone()
}
