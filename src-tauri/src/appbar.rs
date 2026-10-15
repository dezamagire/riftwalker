use std::mem::size_of;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
        Shell::{
            DefSubclassProc,
            SetWindowSubclass,
            SHAppBarMessage,
            ABE_TOP,
            ABM_ACTIVATE,
            ABM_NEW,
            ABM_QUERYPOS,
            ABM_REMOVE,
            ABM_SETPOS,
            ABM_WINDOWPOSCHANGED,
            ABN_FULLSCREENAPP,
            ABN_POSCHANGED,
            APPBARDATA,
        },
        WindowsAndMessaging::{
            SetWindowPos,
            HWND_TOP,
            SWP_NOACTIVATE,
            SWP_NOZORDER,
            WM_ACTIVATE,
            WM_APP,
            WM_DESTROY,
            WM_DISPLAYCHANGE,
            WM_DPICHANGED,
            WM_WINDOWPOSCHANGED,
        },
    },
};

/// Bar height in logical (96 DPI) pixels; must match `.bar` height in CSS.
pub const BAR_HEIGHT: i32 = 40;

const CALLBACK_MESSAGE: u32 = WM_APP + 0x52;
const SUBCLASS_ID: usize = 0x5257; // "RW"

/// Registered appbar window; 0 when not registered.
static REGISTERED: AtomicIsize = AtomicIsize::new(0);

fn appbar_data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: CALLBACK_MESSAGE,
        uEdge: ABE_TOP,
        ..Default::default()
    }
}

/// Registers `hwnd` as a top-edge appbar on the primary monitor.
///
/// Must run on the thread that owns `hwnd` (the subclass is per-thread).
///
/// TODO: multi-monitor (one bar per monitor).
pub fn register(hwnd: HWND) -> windows::core::Result<()> {
    unsafe {
        if !SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0).as_bool() {
            eprintln!("APPBAR: SetWindowSubclass failed; position changes won't be tracked");
        }

        let mut appbar = appbar_data(hwnd);

        if SHAppBarMessage(ABM_NEW, &mut appbar) == 0 {
            eprintln!("APPBAR: ABM_NEW refused (already registered?)");
        }

        REGISTERED.store(hwnd.0 as isize, Ordering::SeqCst);
    }

    position(hwnd)
}

/// Reserves the bar's strip of the primary monitor and moves the window there.
fn position(hwnd: HWND) -> windows::core::Result<()> {
    unsafe {
        // The primary monitor always contains (0, 0).
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);

        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };

        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return Err(windows::core::Error::from_thread());
        }

        let (mut dpi, mut dpi_y) = (0u32, 0u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y).is_err() {
            dpi = GetDpiForWindow(hwnd);
        }

        let height = (BAR_HEIGHT * dpi.max(96) as i32 + 48) / 96;
        let screen = info.rcMonitor;

        let mut appbar = appbar_data(hwnd);
        appbar.rc = RECT {
            left: screen.left,
            top: screen.top,
            right: screen.right,
            bottom: screen.top + height,
        };

        // Explorer may push us down below other top-edge appbars.
        SHAppBarMessage(ABM_QUERYPOS, &mut appbar);
        appbar.rc.bottom = appbar.rc.top + height;
        SHAppBarMessage(ABM_SETPOS, &mut appbar);

        println!(
            "APPBAR: dpi={} rect=({}, {}, {}, {})",
            dpi, appbar.rc.left, appbar.rc.top, appbar.rc.right, appbar.rc.bottom
        );

        SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            appbar.rc.left,
            appbar.rc.top,
            appbar.rc.right - appbar.rc.left,
            appbar.rc.bottom - appbar.rc.top,
            SWP_NOACTIVATE | SWP_NOZORDER,
        )
    }
}

/// Releases the reserved screen area. Safe to call more than once and from
/// any thread.
pub fn unregister() {
    let raw = REGISTERED.swap(0, Ordering::SeqCst);

    if raw == 0 {
        return;
    }

    unsafe {
        let mut appbar = appbar_data(HWND(raw as *mut std::ffi::c_void));
        SHAppBarMessage(ABM_REMOVE, &mut appbar);
    }

    println!("APPBAR: removed");
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        CALLBACK_MESSAGE => {
            match wparam.0 as u32 {
                ABN_POSCHANGED => {
                    if let Err(error) = position(hwnd) {
                        eprintln!("APPBAR: reposition failed: {error}");
                    }
                }
                // TODO: hide/lower the bar while a fullscreen app is active
                // (lparam != 0 means one opened).
                ABN_FULLSCREENAPP => {}
                _ => {}
            }

            return LRESULT(0);
        }

        // Required by the appbar contract so Explorer keeps z-order right.
        WM_ACTIVATE if REGISTERED.load(Ordering::SeqCst) != 0 => {
            let mut appbar = appbar_data(hwnd);
            SHAppBarMessage(ABM_ACTIVATE, &mut appbar);
        }

        WM_WINDOWPOSCHANGED if REGISTERED.load(Ordering::SeqCst) != 0 => {
            let mut appbar = appbar_data(hwnd);
            SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut appbar);
        }

        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            // Let the default handling (tao resizes on DPI change) run first.
            let result = DefSubclassProc(hwnd, message, wparam, lparam);

            if REGISTERED.load(Ordering::SeqCst) != 0 {
                if let Err(error) = position(hwnd) {
                    eprintln!("APPBAR: reposition failed: {error}");
                }
            }

            return result;
        }

        WM_DESTROY => unregister(),

        _ => {}
    }

    DefSubclassProc(hwnd, message, wparam, lparam)
}

