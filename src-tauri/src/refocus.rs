//! Remembers the last focused window on each virtual desktop and focuses it
//! again when that desktop becomes active, however the switch happened.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::IVirtualDesktopManager;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, SetForegroundWindow, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};

/// Let Windows finish the switch (and pick its own window) before refocusing.
const SETTLE: Duration = Duration::from_millis(150);
/// Ignore foreground changes this long after a switch, so Windows' own pick
/// doesn't overwrite what the user last used.
const QUIET: Duration = Duration::from_millis(700);

#[derive(Default)]
pub struct Refocus {
    last: HashMap<GUID, isize>,
    desktop: Option<GUID>,
    switched: Option<Instant>,
    pending: bool,
}

/// Desktop a window lives on; None for windows on all desktops or without one.
fn desktop_of(manager: &IVirtualDesktopManager, hwnd: HWND) -> Option<GUID> {
    unsafe { manager.GetWindowDesktopId(hwnd).ok().filter(|id| *id != GUID::zeroed()) }
}

/// SetForegroundWindow only works for the process that received the last
/// input event, so send a harmless unassigned key first.
pub fn force_focus(hwnd: HWND) {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: flags, ..Default::default() },
        },
    };

    unsafe {
        SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(hwnd);
    }
}

impl Refocus {
    /// Called on every workspace poll with the current desktop's id.
    pub fn tick(&mut self, manager: &IVirtualDesktopManager, current: GUID) {
        if self.desktop != Some(current) {
            // The first poll only learns where we are; later changes are switches.
            self.pending = self.desktop.is_some();
            self.desktop = Some(current);
            self.switched = Some(Instant::now());
        }

        let since = self.switched.map_or(Duration::MAX, |at| at.elapsed());

        if self.pending {
            if since < SETTLE {
                return;
            }
            self.pending = false;

            if let Some(&raw) = self.last.get(&current) {
                let hwnd = HWND(raw as *mut _);
                unsafe {
                    let usable = IsWindow(Some(hwnd)).as_bool()
                        && IsWindowVisible(hwnd).as_bool()
                        && !IsIconic(hwnd).as_bool();
                    if usable
                        && GetForegroundWindow() != hwnd
                        && desktop_of(manager, hwnd) == Some(current)
                    {
                        force_focus(hwnd);
                    }
                }
            }
            return;
        }

        if since < QUIET {
            return;
        }

        unsafe {
            let foreground = GetForegroundWindow();
            if foreground.0.is_null() || !IsWindowVisible(foreground).as_bool() {
                return;
            }

            let mut pid = 0u32;
            GetWindowThreadProcessId(foreground, Some(&mut pid));
            let tool = GetWindowLongW(foreground, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
            if pid == std::process::id() || tool {
                return;
            }

            if desktop_of(manager, foreground) == Some(current) {
                self.last.insert(current, foreground.0 as isize);
            }
        }
    }
}
