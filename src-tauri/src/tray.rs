//! System tray host.
//!
//! Apps add tray icons with Shell_NotifyIcon, which sends WM_COPYDATA to the
//! first window of class "Shell_TrayWnd" that FindWindow returns. Riftwalker
//! creates its own topmost window of that class, so it is found first, records
//! every icon message and forwards *everything* to Explorer's real tray, which
//! keeps working unchanged. A "TaskbarCreated" broadcast makes running apps
//! re-add their icons so the list starts complete.
//!
//! Clicks are replayed by posting the icon's callback message to its owner
//! window, the same way Explorer does.

use crate::icons;
use crate::live::{self, Live};

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::thread;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowExW,
    GetCursorPos, GetMessageW, GetWindowThreadProcessId, IsWindow, PostMessageW, RegisterClassW,
    RegisterWindowMessageW, SendMessageTimeoutW, SendNotifyMessageW, SetTimer, SetWindowPos,
    TranslateMessage, HICON, HWND_BROADCAST, HWND_TOPMOST, MSG, SMTO_ABORTIFHUNG, SMTO_NORMAL,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_COMMAND, WM_CONTEXTMENU, WM_COPYDATA, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER, WM_USER,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const TRAY_SIGNATURE: u32 = 0x3475_3423;
const COPYDATA_TRAY: usize = 1;
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIM_SETVERSION: u32 = 4;
const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_STATE: u32 = 0x08;
const NIF_GUID: u32 = 0x20;
const NIS_HIDDEN: u32 = 0x01;
const NIN_SELECT: u32 = WM_USER;
const TOPMOST_TIMER: usize = 1;
const PRUNE_TIMER: usize = 2;

/// NOTIFYICONDATAW as Shell_NotifyIcon sends it: handles are 32-bit so 32-
/// and 64-bit processes share one layout.
#[repr(C)]
struct NotifyIconData32 {
    size: u32,
    hwnd: u32,
    uid: u32,
    flags: u32,
    callback_message: u32,
    icon: u32,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: GUID,
    balloon_icon: u32,
}

#[repr(C)]
struct TrayMessage {
    signature: u32,
    message: u32,
    data: NotifyIconData32,
}

#[derive(Clone)]
struct Icon {
    hwnd: isize,
    uid: u32,
    guid: Option<GUID>,
    callback_message: u32,
    version: u32,
    tooltip: String,
    image: Option<String>,
    hidden: bool,
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayIcon {
    pub id: String,
    pub tooltip: String,
    /// PNG data URL; None when the icon couldn't be read.
    pub image: Option<String>,
    pub process: String,
    /// Set to show in the taskbar in Windows' settings, or always-useful
    /// status (battery).
    pub promoted: bool,
}

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayState {
    pub available: bool,
    pub error: Option<String>,
    pub icons: Vec<TrayIcon>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrayButton {
    Left,
    Right,
    Double,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static SPY: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Icons in the order apps added them.
static ICONS: Mutex<Vec<Icon>> = Mutex::new(Vec::new());
static PROCESS_NAMES: OnceLock<Mutex<HashMap<isize, String>>> = OnceLock::new();

fn key(icon: &Icon) -> String {
    match icon.guid {
        Some(guid) => format!("{guid:?}"),
        None => format!("{}:{}", icon.hwnd, icon.uid),
    }
}

fn wide(text: &[u16]) -> String {
    let length = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..length])
}

fn process_of(hwnd: isize) -> String {
    let names = PROCESS_NAMES.get_or_init(Default::default);
    let mut names = names.lock().unwrap();
    names
        .entry(hwnd)
        .or_insert_with(|| {
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
            }
            crate::foreground::process_name(pid).unwrap_or_default()
        })
        .clone()
}

fn publish() {
    let Some(app) = APP.get() else { return };

    let promoted = promoted_apps();
    let mut icons: Vec<(u8, TrayIcon)> = ICONS
        .lock()
        .unwrap()
        .iter()
        .filter(|icon| !icon.hidden && !duplicates_bar_widget(icon))
        .map(|icon| {
            let process = process_of(icon.hwnd);
            let rank = rank(icon, &process, &promoted);
            (
                rank,
                TrayIcon {
                    id: key(icon),
                    tooltip: icon.tooltip.clone(),
                    image: icon.image.clone(),
                    promoted: rank == 0,
                    process,
                },
            )
        })
        .collect();

    // Stable sort keeps the order apps added their icons within a tier.
    icons.sort_by_key(|(rank, _)| *rank);
    let icons = icons.into_iter().map(|(_, icon)| icon).collect();

    live::publish(app, "tray", TrayState { available: true, error: None, icons });
}

fn record(message: &TrayMessage) {
    let data = &message.data;
    let hwnd = data.hwnd as i32 as isize;
    let guid = (data.flags & NIF_GUID != 0).then_some(data.guid);

    let mut icons = ICONS.lock().unwrap();
    let position = icons.iter().position(|icon| match (icon.guid, guid) {
        (Some(a), Some(b)) => a == b,
        _ => icon.hwnd == hwnd && icon.uid == data.uid,
    });

    match message.message {
        NIM_DELETE => {
            if let Some(index) = position {
                icons.remove(index);
            }
        }
        NIM_ADD | NIM_MODIFY | NIM_SETVERSION => {
            let index = match position {
                Some(index) => index,
                // A modify for an icon added before Riftwalker started.
                None => {
                    icons.push(Icon {
                        hwnd,
                        uid: data.uid,
                        guid,
                        callback_message: 0,
                        version: 0,
                        tooltip: String::new(),
                        image: None,
                        hidden: false,
                    });
                    icons.len() - 1
                }
            };

            let icon = &mut icons[index];

            if message.message == NIM_SETVERSION {
                icon.version = data.version;
            }
            if data.flags & NIF_MESSAGE != 0 {
                icon.callback_message = data.callback_message;
            }
            if data.flags & NIF_TIP != 0 {
                icon.tooltip = wide(&data.tip);
            }
            if data.flags & NIF_ICON != 0 {
                icon.image = icons::icon_to_data_url(HICON(data.icon as i32 as isize as *mut _));
            }
            if data.flags & NIF_STATE != 0 && data.state_mask & NIS_HIDDEN != 0 {
                icon.hidden = data.state & NIS_HIDDEN != 0;
            }
        }
        _ => return,
    }

    drop(icons);
    publish();
}

/// Explorer's Shell_TrayWnd: the first window of that class that isn't ours.
fn real_tray() -> Option<HWND> {
    let ours = SPY.load(std::sync::atomic::Ordering::SeqCst);
    let mut after: Option<HWND> = None;

    loop {
        let found = unsafe { FindWindowExW(None, after, w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()?;
        if found.0 as isize != ours {
            return Some(found);
        }
        after = Some(found);
    }
}

unsafe fn forward(message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(tray) = real_tray() else {
        return LRESULT(0);
    };

    let mut result = 0usize;
    SendMessageTimeoutW(
        tray,
        message,
        wparam,
        lparam,
        SMTO_NORMAL | SMTO_ABORTIFHUNG,
        5000,
        Some(&mut result),
    );
    LRESULT(result as isize)
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_COPYDATA => {
            let data = &*(lparam.0 as *const COPYDATASTRUCT);

            if data.dwData == COPYDATA_TRAY
                && data.cbData as usize >= size_of::<TrayMessage>()
                && !data.lpData.is_null()
            {
                let tray = &*(data.lpData as *const TrayMessage);
                if tray.signature == TRAY_SIGNATURE {
                    // Forward first so the sender gets Explorer's real answer.
                    let result = forward(message, wparam, lparam);
                    record(tray);
                    return result;
                }
            }

            // Appbar (dwData 0) and other shell messages.
            forward(message, wparam, lparam)
        }
        WM_TIMER => {
            if wparam.0 == TOPMOST_TIMER {
                // Stay ahead of Explorer's tray in FindWindow's z-order search.
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            } else if wparam.0 == PRUNE_TIMER {
                let before = ICONS.lock().unwrap().len();
                ICONS
                    .lock()
                    .unwrap()
                    .retain(|icon| IsWindow(Some(HWND(icon.hwnd as *mut _))).as_bool());
                if ICONS.lock().unwrap().len() != before {
                    publish();
                }
            }
            LRESULT(0)
        }
        // Commands and private messages meant for the taskbar. Registered
        // (broadcast) messages reach Explorer on their own.
        WM_COMMAND => forward(message, wparam, lparam),
        m if (WM_USER..0xC000).contains(&m) => forward(message, wparam, lparam),
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app.clone());

    thread::spawn(move || unsafe {
        let fail = |error: String| {
            eprintln!("TRAY: {error}");
            live::publish(&app, "tray", TrayState { available: false, error: Some(error), icons: Vec::new() });
        };

        let instance = match GetModuleHandleW(None) {
            Ok(instance) => instance,
            Err(error) => return fail(error.to_string()),
        };

        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: w!("Shell_TrayWnd"),
            ..Default::default()
        };

        if RegisterClassW(&class) == 0 {
            return fail("could not register the tray window class".into());
        }

        let hwnd = match CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("Shell_TrayWnd"),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(error) => return fail(format!("could not create the tray window: {error}")),
        };

        SPY.store(hwnd.0 as isize, std::sync::atomic::Ordering::SeqCst);
        SetTimer(Some(hwnd), TOPMOST_TIMER, 100, None);
        SetTimer(Some(hwnd), PRUNE_TIMER, 5000, None);
        publish();

        // Ask running apps to re-add their icons (they now reach us first).
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        let _ = SendNotifyMessageW(HWND_BROADCAST, taskbar_created, WPARAM(0), LPARAM(0));
        println!("TRAY: host window created");

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });
}

fn make_long(low: u32, high: u32) -> usize {
    ((high & 0xFFFF) << 16 | (low & 0xFFFF)) as usize
}

#[tauri::command]
pub fn get_tray(state: State<'_, Live<TrayState>>) -> TrayState {
    state.get()
}

/// Replays a click on an icon to its owning app.
#[tauri::command]
pub fn tray_click(id: String, button: TrayButton) -> Result<(), String> {
    let icon = ICONS
        .lock()
        .unwrap()
        .iter()
        .find(|icon| key(icon) == id)
        .cloned()
        .ok_or("tray icon is gone")?;

    if icon.callback_message == 0 {
        return Err("this icon doesn't accept clicks".into());
    }

    let hwnd = HWND(icon.hwnd as *mut _);

    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // Lets the app bring its window or menu to the front.
        let _ = AllowSetForegroundWindow(pid);

        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);

        let events: &[u32] = match button {
            TrayButton::Left => &[WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP],
            TrayButton::Right => &[WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP],
            TrayButton::Double => &[WM_LBUTTONDBLCLK, WM_LBUTTONUP],
        };

        let post = |event: u32| {
            let (wparam, lparam) = if icon.version >= 4 {
                (
                    make_long(cursor.x as u32, cursor.y as u32),
                    make_long(event, icon.uid) as isize,
                )
            } else {
                (icon.uid as usize, event as isize)
            };
            PostMessageW(Some(hwnd), icon.callback_message, WPARAM(wparam), LPARAM(lparam))
                .map_err(|error| error.to_string())
        };

        for &event in events {
            post(event)?;
        }

        if icon.version >= 4 {
            match button {
                TrayButton::Left => post(NIN_SELECT)?,
                TrayButton::Right => post(WM_CONTEXTMENU)?,
                TrayButton::Double => {}
            }
        }
    }

    Ok(())
}

/* Which icons go on the bar */

/// Explorer's own tray icons have fixed GUIDs.
const EXPLORER_VOLUME: GUID = GUID::from_u128(0x7820ae73_23e3_4229_82c1_e41cb67d5b9c);
const EXPLORER_NETWORK: GUID = GUID::from_u128(0x7820ae74_23e3_4229_82c1_e41cb67d5b9c);
const EXPLORER_BATTERY: GUID = GUID::from_u128(0x7820ae75_23e3_4229_82c1_e41cb67d5b9c);
const EXPLORER_BLUETOOTH: GUID = GUID::from_u128(0x6da68f06_00f1_4e6e_8158_7f1ffd4f9db9);

/// Windows components whose icons are rarely worth bar space.
const SYSTEM_PROCESSES: &[&str] = &[
    "explorer",
    "securityhealthsystray",
    "monotificationux",
    "nvdisplay.container",
    "taskmgr",
];

/// The bar has its own volume and network widgets.
fn duplicates_bar_widget(icon: &Icon) -> bool {
    matches!(icon.guid, Some(guid) if guid == EXPLORER_VOLUME || guid == EXPLORER_NETWORK || guid == EXPLORER_BATTERY || guid == EXPLORER_BLUETOOTH)
}

/// 0 = on the bar first, 1 = regular apps, 2 = Windows' own icons.
fn rank(icon: &Icon, process: &str, promoted: &[String]) -> u8 {
    let process = process.to_lowercase();
    let process = process.strip_suffix(".exe").unwrap_or(&process).to_string();

    if icon.guid == Some(EXPLORER_BATTERY) || promoted.contains(&process) {
        0
    } else if SYSTEM_PROCESSES.contains(&process.as_str()) {
        2
    } else {
        1
    }
}

/// Executables whose icons the user set to "show in taskbar" (Settings >
/// Personalization > Taskbar > Other system tray icons), lowercased without
/// ".exe". Re-read at most every 10 seconds.
fn promoted_apps() -> Vec<String> {
    use std::time::{Duration, Instant};
    use windows::core::PWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
        KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };

    static CACHE: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);

    let mut cache = CACHE.lock().unwrap();
    if let Some((at, apps)) = cache.as_ref() {
        if at.elapsed() < Duration::from_secs(10) {
            return apps.clone();
        }
    }

    let mut apps = Vec::new();

    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!(r"Control Panel\NotifyIconSettings"), Some(0), KEY_READ, &mut root).is_ok() {
            for index in 0.. {
                let mut name = [0u16; 64];
                let mut length = name.len() as u32;
                if RegEnumKeyExW(root, index, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, None, None).is_err() {
                    break;
                }

                let subkey = PCWSTR(name.as_ptr());
                let mut promoted = 0u32;
                let mut size = size_of::<u32>() as u32;
                let found = RegGetValueW(
                    root,
                    subkey,
                    w!("IsPromoted"),
                    RRF_RT_REG_DWORD,
                    None,
                    Some(&mut promoted as *mut u32 as *mut _),
                    Some(&mut size),
                );
                if found.is_err() || promoted == 0 {
                    continue;
                }

                let mut path = [0u16; 1024];
                let mut size = (path.len() * 2) as u32;
                if RegGetValueW(root, subkey, w!("ExecutablePath"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr() as *mut _), Some(&mut size)).is_ok() {
                    let path = wide(&path);
                    let file = path.rsplit('\\').next().unwrap_or(&path).to_lowercase();
                    apps.push(file.strip_suffix(".exe").unwrap_or(&file).to_string());
                }
            }

            let _ = RegCloseKey(root);
        }
    }

    *cache = Some((Instant::now(), apps.clone()));
    apps
}
