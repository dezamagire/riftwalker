//! Tracks windows that ask for attention (FlashWindowEx, the taskbar's
//! orange flash) through shell hook messages, so workspace pips can show
//! urgency.

use std::collections::HashSet;
use std::sync::Mutex;
use std::thread;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    RegisterShellHookWindow, RegisterWindowMessageW, TranslateMessage, MSG, WINDOW_EX_STYLE,
    WNDCLASSW, WS_POPUP,
};

const HSHELL_WINDOWDESTROYED: usize = 2;
const HSHELL_WINDOWACTIVATED: usize = 4;
const HSHELL_RUDEAPPACTIVATED: usize = 0x8004;
const HSHELL_FLASH: usize = 0x8006;

static URGENT: Mutex<Option<HashSet<isize>>> = Mutex::new(None);
static SHELLHOOK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn is_urgent(hwnd: isize) -> bool {
    URGENT.lock().unwrap().as_ref().is_some_and(|set| set.contains(&hwnd))
}

/// Focusing a window answers its request for attention.
pub fn clear(hwnd: isize) {
    if let Some(set) = URGENT.lock().unwrap().as_mut() {
        set.remove(&hwnd);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message != 0 && message == SHELLHOOK.load(std::sync::atomic::Ordering::SeqCst) {
        let target = lparam.0;
        let mut urgent = URGENT.lock().unwrap();
        let set = urgent.get_or_insert_with(HashSet::new);

        match wparam.0 {
            HSHELL_FLASH => {
                set.insert(target);
            }
            HSHELL_WINDOWACTIVATED | HSHELL_RUDEAPPACTIVATED | HSHELL_WINDOWDESTROYED => {
                set.remove(&target);
            }
            _ => {}
        }

        return LRESULT(0);
    }

    DefWindowProcW(hwnd, message, wparam, lparam)
}

pub fn start() {
    thread::spawn(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };

        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: w!("RiftwalkerShellHook"),
            ..Default::default()
        };
        RegisterClassW(&class);

        // Shell hook messages only reach top-level windows, not message-only ones.
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("RiftwalkerShellHook"),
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
        ) else {
            return;
        };

        SHELLHOOK.store(RegisterWindowMessageW(w!("SHELLHOOK")), std::sync::atomic::Ordering::SeqCst);

        if !RegisterShellHookWindow(hwnd).as_bool() {
            return;
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });
}
