mod appbar;
mod appwindows;
mod audio;
mod bluetooth;
mod commands;
mod config;
#[allow(non_snake_case, non_camel_case_types, dead_code)]
mod desktops;
mod foreground;
mod frame;
mod hotkeys;
mod icons;
mod launcher;
mod live;
mod media;
mod mouse;
mod network;
mod notifications;
mod popover;
mod powertoys;
mod refocus;
mod power;
mod shell;
mod shellhook;
mod switcher;
mod sysstats;
mod tray;
mod workspaces;

use live::Live;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::Manager;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

use std::thread;
use std::time::Duration;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (workspace_state, workspace_worker) = workspaces::new();

    tauri::Builder::default()
        .manage(workspace_state)
        .manage(config::ConfigState::default())
        .manage(Live::<sysstats::SysStats>::default())
        .manage(Live::<audio::VolumeState>::default())
        .manage(audio::Audio::default())
        .manage(Live::<media::MediaState>::default())
        .manage(media::Media::default())
        .manage(Live::<network::NetworkState>::default())
        .manage(network::Network::default())
        .manage(Live::<notifications::NotificationState>::default())
        .manage(notifications::Notifications::default())
        .manage(Live::<tray::TrayState>::default())
        .manage(popover::Popover::default())
        .manage(Live::<bluetooth::BluetoothState>::default())
        .manage(bluetooth::Bluetooth::default())
        .manage(Live::<power::PowerState>::default())
        .on_window_event(|window, event| {
            if window.label() == popover::LABEL {
                if let tauri::WindowEvent::Focused(false) = event {
                    popover::on_blur(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::switch_desktop,
            commands::focus_window,
            commands::quit_app,
            commands::restart_app,
            commands::get_config,
            commands::update_config,
            commands::get_stats,
            commands::move_window,
            audio::get_volume,
            audio::set_volume,
            audio::toggle_mute,
            media::get_media,
            media::media_action,
            media::media_seek,
            network::get_network,
            network::wifi_scan,
            network::wifi_connect,
            network::wifi_disconnect,
            notifications::get_notifications,
            notifications::dismiss_notification,
            notifications::clear_notifications,
            notifications::request_notification_access,
            tray::get_tray,
            tray::tray_click,
            launcher::list_apps,
            launcher::launch_app,
            launcher::new_terminal,
            popover::open_popover,
            popover::place_popover,
            popover::close_popover,
            popover::current_popover,
            popover::switch_popover,
            shell::open_settings,
            switcher::get_switcher,
            power::get_power,
            bluetooth::get_bluetooth,
            bluetooth::set_bluetooth,
            power::get_brightness,
            power::set_brightness,
        ])
        .setup(|app| {
            config::init(app.handle());

            let window = app
                .get_webview_window("main")
                .expect("main window not found");

            window.set_always_on_top(true)?;

            let handle = window.window_handle()?;

            if let RawWindowHandle::Win32(handle) = handle.as_raw() {
                let hwnd = HWND(handle.hwnd.get() as *mut std::ffi::c_void);

                // Everything below fails soft: the bar still runs, and the
                // workspace worker reports unavailability to the frontend.
                println!("SETUP: registering appbar");
                match appbar::register(hwnd) {
                    Ok(()) => println!("SETUP: appbar registered"),
                    Err(error) => eprintln!("SETUP: appbar registration failed: {error}"),
                }

                println!("SETUP: initializing desktops");
                match desktops::init(hwnd) {
                    Ok(()) => println!("SETUP: desktops initialized"),
                    Err(error) => eprintln!("SETUP: desktops unavailable: {error}"),
                }

                pin_when_shown(hwnd);

                unsafe {
                    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);

                    let new_style = (ex_style & !(WS_EX_APPWINDOW.0 as i32))
                        | (WS_EX_TOOLWINDOW.0 as i32)
                        | (WS_EX_NOACTIVATE.0 as i32)
                        | (WS_EX_TOPMOST.0 as i32);

                    SetWindowLongW(hwnd, GWL_EXSTYLE, new_style);
                }
            }

            println!("SETUP: starting hotkeys");
            hotkeys::start(app.handle().clone());

            if let Some(popover) = app.get_webview_window(popover::LABEL) {
                popover::style_window(&popover);
            }

            workspaces::start(app.handle(), workspace_worker);
            sysstats::start(app.handle().clone());
            audio::start(app.handle().clone());
            media::start(app.handle().clone());
            network::start(app.handle().clone());
            notifications::start(app.handle().clone());
            shellhook::start();
            power::start(app.handle().clone());
            bluetooth::start(app.handle().clone());
            mouse::start(app.handle().clone());

            if app.state::<config::ConfigState>().get().systray {
                tray::start(app.handle().clone());
            } else {
                println!("SETUP: systray disabled in config");
            }
            println!("SETUP: complete");

            window.show()?;

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Riftwalker")
        .run(|_app, event| {
            // WM_DESTROY normally unregisters already; this covers exits
            // that skip window destruction.
            if let tauri::RunEvent::Exit = event {
                appbar::unregister();
                frame::release_edges();
            }
        });
}
/// Keeps the bar out of virtual desktops, the taskbar and Alt+Tab.
///
/// Tao re-applies its own styles when the window is first shown, so it
/// briefly becomes a normal app window with a virtual-desktop view. Once it
/// is up, re-show it as a tool window so that view goes away: the bar is
/// then on every desktop and doesn't take part in the switch animation.
fn pin_when_shown(hwnd: HWND) {
    let raw = hwnd.0 as isize;

    thread::spawn(move || {
        thread::sleep(Duration::from_millis(500));
        shell::detach_from_desktops(HWND(raw as *mut std::ffi::c_void));
        println!("SETUP: bar detached from virtual desktops");
    });
}
