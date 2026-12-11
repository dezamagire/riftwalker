use crate::desktops;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;

use tauri::{AppHandle, Emitter};

use windows::Win32::{
    Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::GetAsyncKeyState,
        WindowsAndMessaging::{
            CallNextHookEx,
            DispatchMessageW,
            GetMessageW,
            SetWindowsHookExW,
            TranslateMessage,
            UnhookWindowsHookEx,
            KBDLLHOOKSTRUCT,
            MSG,
            WH_KEYBOARD_LL,
            WM_KEYDOWN,
            WM_KEYUP,
            WM_QUIT,
            WM_SYSKEYDOWN,
            WM_SYSKEYUP,
        },
    },
};

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

const VK_LWIN: i32 = 0x5B;

pub fn start(app: AppHandle) {
    let _ = APP_HANDLE.set(app.clone());

    thread::spawn(|| {
        unsafe {
            let hook = match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_proc),
                Some(HINSTANCE::default()),
                0,
            ) {
                Ok(hook) => hook,
                Err(error) => {
                    eprintln!("Failed to install keyboard hook: {error}");
                    return;
                }
            };

            println!("Riftwalker keyboard hook installed");

            let mut msg = MSG::default();

            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_QUIT {
                    break;
                }

                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = UnhookWindowsHookEx(hook);

            println!("Riftwalker keyboard hook stopped");
        }
    });
}

unsafe extern "system" fn keyboard_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(None, code, wparam, lparam);
    }

    let event = wparam.0 as u32;
    let key = &*(lparam.0 as *const KBDLLHOOKSTRUCT);

    // Our own injected input (Win taps, mask keys) goes straight through.
    if key.flags.0 & 0x10 == 0 && matches!(key.vkCode, 0x5B | 0x5C) {
        if let Some(result) = win_key(event) {
            return result;
        }
    }

    match event {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let win_down = is_down(VK_LWIN) || is_down(VK_RWIN);

            // While our Task View is open, Tab never reaches Windows: after
            // the first Win+Tab the Win key is still held, and a second Tab
            // would open Windows' Task View on top of ours.
            // While our Task View is open, ~ (or Shift+~) moves between desktops
            // like Tab does. Checked before Win+~, which would reopen it.
            if key.vkCode == VK_OEM_3 && crate::switcher::task_view_open() {
                if let Some(app) = APP_HANDLE.get() {
                    let app = app.clone();
                    let backwards = is_down(VK_SHIFT);
                    thread::spawn(move || crate::switcher::task_view_step(&app, backwards));
                }
                return LRESULT(1);
            }

            if key.vkCode == VK_TAB && crate::switcher::task_view_open() {
                if let Some(app) = APP_HANDLE.get() {
                    let app = app.clone();
                    let backwards = is_down(VK_SHIFT);
                    thread::spawn(move || crate::switcher::task_view_step(&app, backwards));
                }
                return LRESULT(1);
            }

            // Win+` (tilde) opens our Task View; Windows keeps Win+Tab.
            if win_down && key.vkCode == VK_OEM_3 {
                mask_win_release();
                if let Some(app) = APP_HANDLE.get() {
                    let app = app.clone();
                    thread::spawn(move || crate::switcher::open_task_view(&app));
                }
                return LRESULT(1);
            }

            // Alt+Tab and Alt+Shift+Tab replace the system switcher.
            if !win_down && key.vkCode == VK_TAB && is_down(VK_MENU) {
                if let Some(app) = APP_HANDLE.get() {
                    let app = app.clone();
                    let backwards = is_down(VK_SHIFT);
                    thread::spawn(move || crate::switcher::step(&app, backwards));
                }
                return LRESULT(1);
            }

            if key.vkCode == VK_ESCAPE && (crate::switcher::active() || crate::switcher::task_view_open()) {
                if let Some(app) = APP_HANDLE.get() {
                    let app = app.clone();
                    thread::spawn(move || crate::switcher::cancel(&app));
                }
                return LRESULT(1);
            }

            if win_down && key.vkCode == VK_OEM_2 {
                // Win+/ opens the launcher; the bar knows where its button is.
                mask_win_release();
                if let Some(app) = APP_HANDLE.get() {
                    let _ = app.emit_to("main", "shortcut", "launcher");
                }
                return LRESULT(1);
            }

            // Ctrl+Win+Left/Right: Windows switches desktops itself; tell the
            // bar right away so its animation runs with the switch instead of
            // after the next workspace poll.
            if win_down && is_down(VK_CONTROL) && (key.vkCode == VK_LEFT || key.vkCode == VK_RIGHT) {
                if let Some(app) = APP_HANDLE.get() {
                    use tauri::Manager;
                    let state = app.state::<crate::workspaces::Workspaces>().snapshot();
                    if state.available && state.count > 0 {
                        let next = if key.vkCode == VK_LEFT {
                            state.active.saturating_sub(1).max(1)
                        } else {
                            (state.active + 1).min(state.count)
                        };
                        if next != state.active {
                            let _ = app.emit("workspace-hotkey", next);
                            resync_soon(app.clone());
                        }
                    }
                }
                forward_pending();
                return CallNextHookEx(None, code, wparam, lparam);
            }

            if win_down && is_down(VK_SHIFT) && (0x31..=0x34).contains(&key.vkCode) {
                mask_win_release();
                move_foreground((key.vkCode - 0x31) as usize);
                return LRESULT(1);
            }

            if (0x31..=0x34).contains(&key.vkCode) {
                if win_down {
                    mask_win_release();
                    let workspace = (key.vkCode - 0x30) as usize;
                    let index = workspace - 1;

                    println!("Riftwalker hotkey: Win+{}", workspace);

                    thread::spawn(move || {
                        unsafe {
                            let com_result = windows::Win32::System::Com::CoInitializeEx(
                                None,
                                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                            );

                            if com_result.is_err() {
                                eprintln!(
                                    "Failed to initialize COM for workspace switch: {com_result:?}"
                                );
                                return;
                            }
                        }

                        match desktops::switch_desktop(index) {
                            Ok(()) => {
                                println!(
                                    "Riftwalker switched to workspace {}",
                                    workspace
                                );

                                if let Some(app) = APP_HANDLE.get() {
                                    if let Err(error) =
                                        app.emit("workspace-hotkey", workspace)
                                    {
                                        eprintln!(
                                            "Failed to emit workspace hotkey: {error}"
                                        );
                                    }
                                }
                            }

                            Err(error) => {
                                eprintln!(
                                    "Failed to switch to workspace {}: {error}",
                                    workspace
                                );
                            }
                        }
                    });

                    return LRESULT(1);
                }
            }
        }

        WM_KEYUP | WM_SYSKEYUP => {
            // Releasing Alt picks the window the switcher is on.
            if matches!(key.vkCode, 0x12 | 0xA4 | 0xA5) && crate::switcher::active() {
                if let Some(app) = APP_HANDLE.get() {
                    let app = app.clone();
                    thread::spawn(move || crate::switcher::commit(&app));
                }
            }
        }

        _ => {}
    }

    if matches!(event, WM_KEYDOWN | WM_SYSKEYDOWN) {
        forward_pending();
    }

    CallNextHookEx(None, code, wparam, lparam)
}
const VK_RWIN: i32 = 0x5C;
const VK_SHIFT: i32 = 0x10;
const VK_OEM_2: u32 = 0xBF;
/// Unassigned virtual key, used to keep Windows from treating a swallowed
/// Win+key combo as a lone Win press (which opens Start on release).
const VK_MASK: u16 = 0xE8;

fn is_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

fn mask_win_release() {
    // A combo consumed the Win key: never send it on, and don't open Start.
    WIN_PENDING.store(false, Ordering::SeqCst);

    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    };

    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(VK_MASK),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };

    unsafe {
        SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
    }
}

/// Moves the foreground window (unless it's Riftwalker's own) to the
/// 0-based desktop `index`.
fn move_foreground(index: usize) {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    let hwnd = unsafe { GetForegroundWindow() };
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }

    if hwnd.0.is_null() || pid == std::process::id() {
        return;
    }

    let raw = hwnd.0 as isize;

    thread::spawn(move || {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }

        let hwnd = windows::Win32::Foundation::HWND(raw as *mut std::ffi::c_void);
        match desktops::move_window(hwnd, index) {
            Ok(()) => println!("Riftwalker moved window to workspace {}", index + 1),
            Err(error) => eprintln!("Failed to move window to workspace {}: {error}", index + 1),
        }
    });
}

const VK_CONTROL: i32 = 0x11;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;

/// A predicted switch can be wrong (the key was swallowed, or the desktop was
/// already at an edge). Re-send the real state once the switch has settled,
/// since the workspace poll only emits on changes.
fn resync_soon(app: AppHandle) {
    thread::spawn(move || {
        thread::sleep(std::time::Duration::from_millis(1500));
        use tauri::Manager;
        let state = app.state::<crate::workspaces::Workspaces>().snapshot();
        let _ = app.emit("workspace-state", state);
    });
}

const VK_TAB: u32 = 0x09;
const VK_ESCAPE: u32 = 0x1B;
const VK_MENU: i32 = 0x12;

/// Win key state as the hook sees it. The Win key-down is held back until we
/// know whether it starts a Riftwalker combo; if a plain key follows, it's
/// sent on, so Windows still gets Win+E and friends.
static WIN_HELD: AtomicBool = AtomicBool::new(false);
/// We swallowed Win's key-down, so Windows hasn't seen it yet.
static WIN_SWALLOWED: AtomicBool = AtomicBool::new(false);
/// Win was pressed on its own so far, so releasing it should open Start.
static WIN_PENDING: AtomicBool = AtomicBool::new(false);

/// The result for a physical Win key event, or None to pass it on.
fn win_key(event: u32) -> Option<LRESULT> {
    match event {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if WIN_HELD.swap(true, Ordering::SeqCst) {
                // Auto-repeat while held.
                return WIN_SWALLOWED.load(Ordering::SeqCst).then_some(LRESULT(1));
            }
            WIN_SWALLOWED.store(true, Ordering::SeqCst);
            WIN_PENDING.store(true, Ordering::SeqCst);
            Some(LRESULT(1))
        }
        WM_KEYUP | WM_SYSKEYUP => {
            WIN_HELD.store(false, Ordering::SeqCst);
            // Our Task View lives only while Win is held. Checked before the
            // swallow flag, which can be out of step with what is on screen.
            if let Some(app) = APP_HANDLE.get() {
                if crate::popover::open_kind(app).as_deref() == Some("taskview") {
                    let app = app.clone();
                    thread::spawn(move || crate::switcher::cancel(&app));
                    WIN_SWALLOWED.store(false, Ordering::SeqCst);
                    WIN_PENDING.store(false, Ordering::SeqCst);
                    return Some(LRESULT(1));
                }
            }
            if !WIN_SWALLOWED.swap(false, Ordering::SeqCst) {
                return None;
            }
            if WIN_PENDING.swap(false, Ordering::SeqCst) {
                // Nothing else was pressed: a plain Win tap, so Start opens.
                send_key(VK_LWIN as u16, false);
                send_key(VK_LWIN as u16, true);
            }
            Some(LRESULT(1))
        }
        _ => None,
    }
}

/// A plain key followed the held-back Win key: send Win down first, so
/// Windows sees the combo.
fn forward_pending() {
    if WIN_PENDING.swap(false, Ordering::SeqCst) {
        send_key(VK_LWIN as u16, false);
        WIN_SWALLOWED.store(false, Ordering::SeqCst);
    }
}

fn send_key(vk: u16, up: bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    };

    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                ..Default::default()
            },
        },
    };

    unsafe {
        SendInput(&[input], size_of::<INPUT>() as i32);
    }
}


/// The key with ~ on US layouts.
const VK_OEM_3: u32 = 0xC0;
