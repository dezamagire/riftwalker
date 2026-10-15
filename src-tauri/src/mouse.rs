//! Right-clicks on empty desktop background open Riftwalker's desktop menu
//! instead of Explorer's. Clicks on desktop icons, and Shift+right-click,
//! still go to Explorer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;

use tauri::AppHandle;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::Memory::{VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, PAGE_READWRITE};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetAncestor, GetClassNameW, GetMessageW, GetParent,
    GetWindowThreadProcessId, SendMessageTimeoutW, SetWindowsHookExW, TranslateMessage,
    WindowFromPoint, GA_ROOT, MSG, MSLLHOOKSTRUCT, SMTO_ABORTIFHUNG, WH_MOUSE_LL, WM_RBUTTONDOWN,
    WM_RBUTTONUP,
};

const LVM_HITTEST: u32 = 0x1000 + 18;

#[repr(C)]
#[derive(Default)]
struct HitTestInfo {
    pt: POINT,
    flags: u32,
    item: i32,
    sub_item: i32,
    group: i32,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static SWALLOWED: AtomicBool = AtomicBool::new(false);

fn class_of(hwnd: HWND) -> String {
    let mut buffer = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

/// Index of the desktop icon under `point`, via a list-view hit test in
/// Explorer's address space. None if the test can't be done.
unsafe fn icon_at(list: HWND, point: POINT) -> Option<i32> {
    let mut local = point;
    if !ScreenToClient(list, &mut local).as_bool() {
        return None;
    }

    let mut pid = 0u32;
    GetWindowThreadProcessId(list, Some(&mut pid));
    let process = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE, false, pid).ok()?;

    let size = size_of::<HitTestInfo>();
    let remote = VirtualAllocEx(process, None, size, MEM_COMMIT, PAGE_READWRITE);
    let mut result = None;

    if !remote.is_null() {
        let mut info = HitTestInfo { pt: local, item: -1, ..Default::default() };

        if WriteProcessMemory(process, remote, &info as *const _ as *const _, size, None).is_ok() {
            let mut reply = 0usize;
            let sent = SendMessageTimeoutW(
                list,
                LVM_HITTEST,
                WPARAM(0),
                LPARAM(remote as isize),
                SMTO_ABORTIFHUNG,
                150,
                Some(&mut reply),
            );

            if sent.0 != 0
                && ReadProcessMemory(process, remote, &mut info as *mut _ as *mut _, size, None).is_ok()
            {
                result = Some(info.item);
            }
        }

        let _ = VirtualFreeEx(process, remote, 0, MEM_RELEASE);
    }

    let _ = CloseHandle(process);
    result
}

/// True when `point` is on the desktop itself and not on an icon.
unsafe fn is_desktop_background(point: POINT) -> bool {
    let hwnd = WindowFromPoint(point);
    if hwnd.0.is_null() {
        return false;
    }

    let root = class_of(GetAncestor(hwnd, GA_ROOT));
    if root != "Progman" && root != "WorkerW" {
        return false;
    }

    match class_of(hwnd).as_str() {
        "SysListView32" => {
            let parent = GetParent(hwnd).ok().map(class_of).unwrap_or_default();
            parent == "SHELLDLL_DefView" && icon_at(hwnd, point) == Some(-1)
        }
        "SHELLDLL_DefView" | "Progman" | "WorkerW" => true,
        _ => false,
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let event = &*(lparam.0 as *const MSLLHOOKSTRUCT);

        match wparam.0 as u32 {
            WM_RBUTTONDOWN => {
                let shift = GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000 != 0;
                if !shift && is_desktop_background(event.pt) {
                    SWALLOWED.store(true, Ordering::SeqCst);
                    return LRESULT(1);
                }
            }
            WM_RBUTTONUP if SWALLOWED.swap(false, Ordering::SeqCst) => {
                let point = event.pt;
                if let Some(app) = APP.get() {
                    let app = app.clone();
                    // Window work happens off the hook thread.
                    thread::spawn(move || {
                        crate::popover::open_at_point(&app, "ctx", point.x, point.y);
                    });
                }
                return LRESULT(1);
            }
            _ => {}
        }
    }

    CallNextHookEx(None, code, wparam, lparam)
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);

    thread::spawn(|| unsafe {
        let hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) {
            Ok(hook) => hook,
            Err(error) => {
                eprintln!("MOUSE: could not install the mouse hook: {error}");
                return;
            }
        };

        println!("MOUSE: desktop menu hook installed");

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }

        let _ = windows::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx(hook);
    });
}
