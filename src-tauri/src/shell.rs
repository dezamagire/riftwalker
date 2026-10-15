use windows::core::{HSTRING, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Opens a file, program, URI or shell: path the way Explorer would.
pub fn open(target: &str, args: Option<&str>) -> Result<(), String> {
    let target = HSTRING::from(target);
    let args = args.map(HSTRING::from);

    let result = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &target,
            args.as_ref().map_or(PCWSTR::null(), |args| PCWSTR(args.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };

    // Values above 32 mean success.
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!("could not open {target} (code {})", result.0 as isize))
    }
}

/// Only fixed settings pages; the frontend never passes arbitrary targets.
#[tauri::command]
pub fn open_settings(page: String) -> Result<(), String> {
    let uri = match page.as_str() {
        "sound" => "ms-settings:sound",
        "network" => "ms-settings:network",
        "wifi" => "ms-availablenetworks:",
        "notifications" => "ms-settings:notifications",
        "notification-access" => "ms-settings:privacy-notifications",
        "datetime" => "ms-settings:dateandtime",
        "bluetooth" => "ms-settings:bluetooth",
        "power" => "ms-settings:batterysaver",
        "display" => "ms-settings:display",
        "taskmgr" => "taskmgr.exe",
        _ => return Err(format!("unknown settings page {page}")),
    };

    open(uri, None)
}

/// Keeps one of Riftwalker's own windows out of the taskbar and Alt+Tab:
/// tool-window style instead of app-window, plus removing any taskbar
/// button Explorer already made for it.
pub fn hide_from_taskbar(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let wanted = (style & !(WS_EX_APPWINDOW.0 as i32)) | WS_EX_TOOLWINDOW.0 as i32;

        if wanted != style {
            SetWindowLongW(hwnd, GWL_EXSTYLE, wanted);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }

        if let Ok(taskbar) = CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_ALL) {
            if taskbar.HrInit().is_ok() {
                let _ = taskbar.DeleteTab(hwnd);
            }
        }
    }
}

/// Takes one of Riftwalker's always-visible windows out of virtual desktops
/// entirely: re-shows it as a tool window so Windows drops its app view.
/// Without a view the window is on every desktop and stays put during the
/// desktop-switch animation (a pinned view gets drawn into each desktop's
/// slide, which looks like a copy of the bar on every desktop).
pub fn detach_from_desktops(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};

    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    hide_from_taskbar(hwnd);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}
