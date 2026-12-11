//! The bar is only 40px tall, so popovers live in their own transparent
//! window ("popover") that is sized to its content and placed under the
//! widget that opened it, or at the cursor for the desktop menu.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow};

pub const LABEL: &str = "popover";
/// A click on the widget that opened a popover first blurs (closes) it; a
/// reopen this soon after is that same click, so it stays closed.
const TOGGLE_GRACE: Duration = Duration::from_millis(300);
const GAP: f64 = 6.0;
const MARGIN: f64 = 8.0;

#[derive(Clone, Copy)]
enum Anchor {
    /// Centre x and top y, physical screen pixels.
    Below { x: f64, y: f64 },
    /// Top-left corner at a screen point (desktop menu).
    Point { x: f64, y: f64 },
    /// Centred on the primary monitor's work area (switcher, Task View).
    Center,
}

#[derive(Default)]
struct Inner {
    kind: Option<String>,
    anchor: Option<Anchor>,
    closed: Option<(String, Instant)>,
}

#[derive(Default)]
pub struct Popover(Mutex<Inner>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenEvent {
    kind: String,
}

fn window(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window(LABEL).ok_or("popover window missing".to_string())
}

fn show(app: &AppHandle, kind: String, anchor: Anchor) -> Result<(), String> {
    let popover = app.state::<Popover>();
    let mut inner = popover.0.lock().unwrap();
    inner.kind = Some(kind.clone());
    inner.anchor = Some(anchor);
    drop(inner);

    // The popover page renders, measures itself and calls place_popover.
    app.emit_to(LABEL, "popover-open", OpenEvent { kind })
        .map_err(|error| error.to_string())
}

fn hide(app: &AppHandle) {
    crate::switcher::clear();
    let popover = app.state::<Popover>();
    let mut inner = popover.0.lock().unwrap();
    if let Some(kind) = inner.kind.take() {
        inner.closed = Some((kind, Instant::now()));
    }
    drop(inner);

    if let Ok(window) = window(app) {
        let _ = window.hide();
    }
    let _ = app.emit("popover-closed", ());
}

/// Called when the popover window loses focus.
pub fn on_blur(app: &AppHandle) {
    // The switcher and Task View are driven by the keyboard hook, so they can
    // lose focus freely (Esc closes them).
    if crate::switcher::active() || crate::switcher::task_view_open() {
        return;
    }
    hide(app);
}

/// Opens the desktop menu at a screen point (from the mouse hook).
pub fn open_at_point(app: &AppHandle, kind: &str, x: i32, y: i32) {
    if let Err(error) = show(app, kind.into(), Anchor::Point { x: x as f64, y: y as f64 }) {
        eprintln!("POPOVER: {error}");
    }
}

/// Opens a popover centred on the primary monitor (Alt+Tab switcher, Task View).
pub fn open_centered(app: &AppHandle, kind: &str) {
    if let Err(error) = show(app, kind.into(), Anchor::Center) {
        eprintln!("POPOVER: {error}");
    }
}

/// `left` and `width` are the anchor element's bar-relative CSS pixels.
/// Opening the popover that is already open closes it.
#[tauri::command]
pub fn open_popover(
    app: AppHandle,
    kind: String,
    left: f64,
    width: f64,
    popover: State<'_, Popover>,
) -> Result<(), String> {
    {
        let inner = popover.0.lock().unwrap();
        if inner.kind.as_deref() == Some(&kind) {
            drop(inner);
            hide(&app);
            return Ok(());
        }
        if let Some((closed, at)) = &inner.closed {
            if *closed == kind && at.elapsed() < TOGGLE_GRACE {
                return Ok(());
            }
        }
    }

    let bar = app.get_webview_window("main").ok_or("main window missing")?;
    let scale = bar.scale_factor().map_err(|error| error.to_string())?;
    let position = bar.outer_position().map_err(|error| error.to_string())?;
    let size = bar.outer_size().map_err(|error| error.to_string())?;

    show(
        &app,
        kind,
        Anchor::Below {
            x: position.x as f64 + (left + width / 2.0) * scale,
            y: position.y as f64 + size.height as f64 + GAP * scale,
        },
    )
}

/// Sizes the popover window to its content (CSS pixels) and shows it.
#[tauri::command]
pub fn place_popover(
    app: AppHandle,
    width: f64,
    height: f64,
    popover: State<'_, Popover>,
) -> Result<(), String> {
    let Some(anchor) = popover.0.lock().unwrap().anchor else {
        return Ok(());
    };

    let window = window(&app)?;
    let monitor = match anchor {
        Anchor::Below { x, y } | Anchor::Point { x, y } => app.monitor_from_point(x, y).ok().flatten(),
        Anchor::Center => None,
    }
    .or_else(|| window.primary_monitor().ok().flatten())
    .ok_or("no monitor")?;

    let scale = monitor.scale_factor();
    let w = (width * scale).ceil();
    let h = (height * scale).ceil();
    let area = monitor.work_area();
    let (min_x, min_y) = (area.position.x as f64, area.position.y as f64);
    let (max_x, max_y) = (min_x + area.size.width as f64, min_y + area.size.height as f64);
    let margin = MARGIN * scale;

    let (left, top) = match anchor {
        Anchor::Below { x, y } => (x - w / 2.0, y),
        Anchor::Point { x, y } => (x, y),
        Anchor::Center => (
            min_x + (max_x - min_x - w) / 2.0,
            min_y + (max_y - min_y - h) / 2.0,
        ),
    };
    let left = left.min(max_x - w - margin).max(min_x + margin);
    let top = top.min(max_y - h - margin).max(min_y.min(top));

    window
        .set_size(PhysicalSize::new(w as u32, h as u32))
        .and_then(|_| window.set_position(PhysicalPosition::new(left as i32, top as i32)))
        .map_err(|error| error.to_string())?;

    if !window.is_visible().unwrap_or(false) {
        window.show().map_err(|error| error.to_string())?;
        pin_once(&window);
        // Tao re-applies styles on show; keep the popover out of Alt+Tab.
        if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
            crate::shell::hide_from_taskbar(windows::Win32::Foundation::HWND(handle.hwnd.get() as *mut _));
        }
    }
    let keyboard_driven = popover.0.lock().unwrap().kind.as_deref() == Some("switch");
    if keyboard_driven {
        return Ok(());
    }
    window.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn close_popover(app: AppHandle) {
    hide(&app);
}

/// Which popover is open, for highlighting its bar button.
#[tauri::command]
pub fn current_popover(popover: State<'_, Popover>) -> Option<String> {
    popover.0.lock().unwrap().kind.clone()
}

/// Replaces the open popover's content, keeping its anchor (menu items that
/// open another popover).
#[tauri::command]
pub fn switch_popover(app: AppHandle, kind: String, popover: State<'_, Popover>) -> Result<(), String> {
    let anchor = popover.0.lock().unwrap().anchor.ok_or("no popover is open")?;
    show(&app, kind, anchor)
}

/// A hidden window can't be pinned, so the popover is pinned to all desktops
/// the first time it is shown.
fn pin_once(window: &WebviewWindow) {
    use std::sync::atomic::{AtomicBool, Ordering};

    static PINNED: AtomicBool = AtomicBool::new(false);
    if PINNED.load(Ordering::SeqCst) {
        return;
    }

    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw()) {
        let hwnd = windows::Win32::Foundation::HWND(handle.hwnd.get() as *mut std::ffi::c_void);
        match crate::desktops::pin_window(hwnd) {
            Ok(()) => PINNED.store(true, Ordering::SeqCst),
            Err(error) => eprintln!("POPOVER: pinning failed: {error}"),
        }
    }
}

/// Blurred, translucent backdrop (DWM blur, no built-in tint) and Windows 11 rounded
/// corners for the popover window; the page draws a tinted layer on top.
pub fn style_window(window: &WebviewWindow) {
    use tauri::window::{Effect, EffectsBuilder};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };

    if let Err(error) = window.set_effects(EffectsBuilder::new().effect(Effect::Blur).build()) {
        eprintln!("POPOVER: blur unavailable: {error}");
    }

    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
        let hwnd = windows::Win32::Foundation::HWND(handle.hwnd.get() as *mut _);
        let preference = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &preference as *const _ as *const _,
                size_of_val(&preference) as u32,
            );
        }
    }
}

/// Which popover is open right now (None when hidden).
pub fn open_kind(app: &AppHandle) -> Option<String> {
    app.state::<Popover>().0.lock().unwrap().kind.clone()
}
