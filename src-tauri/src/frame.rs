//! "frame" layout: besides the top bar, a thin border around the rest of the
//! primary screen, so windows sit inside Riftwalker.
//!
//! Two parts:
//! - three invisible helper windows registered as left/right/bottom appbars,
//!   which reserve EDGE pixels so maximized windows stay inside the frame;
//! - the "frame" webview window, covering the whole monitor, click-through,
//!   painting the border and the rounded inner corners (Frame.tsx).

use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, TranslateMessage, MSG,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

pub const LABEL: &str = "frame";
/// Border thickness in logical pixels; must match --frame-edge in widgets.css.
const EDGE: i32 = 6;

static EDGES: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static RESERVED: AtomicBool = AtomicBool::new(false);
static ACTIVE: Mutex<Option<bool>> = Mutex::new(None);

unsafe extern "system" fn edge_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, message, wparam, lparam)
}

/// Creates the three helper windows once, on a thread with a message loop.
fn edge_windows() -> Vec<HWND> {
    static STARTED: OnceLock<()> = OnceLock::new();

    STARTED.get_or_init(|| {
        let (sender, receiver) = std::sync::mpsc::channel();

        thread::spawn(move || unsafe {
            let Ok(instance) = GetModuleHandleW(None) else { return };
            let class = WNDCLASSW {
                lpfnWndProc: Some(edge_proc),
                hInstance: instance.into(),
                lpszClassName: w!("RiftwalkerFrameEdge"),
                ..Default::default()
            };
            RegisterClassW(&class);

            let mut created = Vec::new();
            for _ in 0..3 {
                if let Ok(hwnd) = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    w!("RiftwalkerFrameEdge"),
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
                    created.push(hwnd.0 as isize);
                }
            }
            *EDGES.lock().unwrap() = created;
            let _ = sender.send(());

            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        });

        let _ = receiver.recv_timeout(Duration::from_secs(2));
    });

    EDGES.lock().unwrap().iter().map(|&raw| HWND(raw as *mut _)).collect()
}

fn primary_monitor() -> (RECT, u32) {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        (info.rcMonitor, dpi.max(96))
    }
}

fn reserve_edges() {
    if RESERVED.swap(true, Ordering::SeqCst) {
        return;
    }

    let (screen, dpi) = primary_monitor();
    let edge = (EDGE * dpi as i32 + 48) / 96;

    for (hwnd, side) in edge_windows().into_iter().zip([ABE_LEFT, ABE_RIGHT, ABE_BOTTOM]) {
        unsafe {
            let mut data = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: hwnd,
                uEdge: side,
                rc: screen,
                ..Default::default()
            };
            SHAppBarMessage(ABM_NEW, &mut data);
            SHAppBarMessage(ABM_QUERYPOS, &mut data);
            match side {
                ABE_LEFT => data.rc.right = data.rc.left + edge,
                ABE_RIGHT => data.rc.left = data.rc.right - edge,
                _ => data.rc.top = data.rc.bottom - edge,
            }
            SHAppBarMessage(ABM_SETPOS, &mut data);
        }
    }
}

/// Releases the edge reservations. Safe to call from any thread, repeatedly.
pub fn release_edges() {
    if !RESERVED.swap(false, Ordering::SeqCst) {
        return;
    }

    for hwnd in edge_windows() {
        unsafe {
            let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() };
            SHAppBarMessage(ABM_REMOVE, &mut data);
        }
    }
}

fn show_frame(app: &AppHandle) -> Result<(), String> {
    let window = app.get_webview_window(LABEL).ok_or("frame window missing")?;
    let (screen, _) = primary_monitor();

    window
        .set_position(PhysicalPosition::new(screen.left, screen.top))
        .and_then(|_| {
            window.set_size(PhysicalSize::new(
                (screen.right - screen.left) as u32,
                (screen.bottom - screen.top) as u32,
            ))
        })
        .and_then(|_| window.show())
        .and_then(|_| window.set_ignore_cursor_events(true))
        .map_err(|error| error.to_string())?;

    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
        let raw = handle.hwnd.get() as isize;
        // Pin needs the window's app view, which only exists once shown.
        thread::spawn(move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                );
            }
            let hwnd = HWND(raw as *mut _);
            thread::sleep(Duration::from_millis(300));
            crate::shell::detach_from_desktops(hwnd);
        });
    }

    Ok(())
}

/// Switches the frame on or off for a layout name. Called on every config
/// load/change; does nothing when the state doesn't change.
pub fn apply(app: &AppHandle, layout: &str) {
    let on = layout == "frame";

    {
        let mut active = ACTIVE.lock().unwrap();
        if *active == Some(on) {
            return;
        }
        *active = Some(on);
    }

    let app = app.clone();
    // Window work goes through the event loop; don't block the caller.
    thread::spawn(move || {
        if on {
            reserve_edges();
            if let Err(error) = show_frame(&app) {
                eprintln!("FRAME: {error}");
            }
        } else {
            release_edges();
            if let Some(window) = app.get_webview_window(LABEL) {
                let _ = window.hide();
            }
        }
    });
}
