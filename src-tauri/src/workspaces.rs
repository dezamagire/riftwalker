use crate::appwindows::{self, AppWindow};
use crate::desktops;

use std::collections::HashMap;
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
const WINDOW_INTERVAL: Duration = Duration::from_secs(1);
const RECONNECT_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceState {
    pub available: bool,
    /// 1-based index of the current virtual desktop.
    pub active: usize,
    pub count: usize,
    pub error: Option<String>,
}

enum Request {
    Switch(usize, mpsc::Sender<Result<(), String>>),
}

pub struct Workspaces {
    state: Mutex<WorkspaceState>,
    windows: Mutex<Vec<AppWindow>>,
    requests: mpsc::Sender<Request>,
}

impl Workspaces {
    pub fn snapshot(&self) -> WorkspaceState {
        self.state.lock().unwrap().clone()
    }

    pub fn windows(&self) -> Vec<AppWindow> {
        self.windows.lock().unwrap().clone()
    }

    /// Blocks until the worker thread has performed the switch.
    pub fn switch(&self, index: usize) -> Result<(), String> {
        let (reply, response) = mpsc::channel();

        self.requests
            .send(Request::Switch(index, reply))
            .map_err(|_| "workspace worker is not running".to_string())?;

        response
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "workspace worker did not respond".to_string())?
    }
}

pub struct WorkerReceiver(mpsc::Receiver<Request>);

/// State is registered on the Builder so commands work before setup runs.
pub fn new() -> (Workspaces, WorkerReceiver) {
    let (requests, receiver) = mpsc::channel();

    (
        Workspaces {
            state: Mutex::new(WorkspaceState::default()),
            windows: Mutex::new(Vec::new()),
            requests,
        },
        WorkerReceiver(receiver),
    )
}

/// Starts the COM worker that owns the virtual desktop connection.
///
/// TODO: replace polling with IVirtualDesktopNotification once its
/// per-build GUID/vtable for this Windows build is confirmed.
pub fn start(app: &AppHandle, WorkerReceiver(receiver): WorkerReceiver) {
    let app = app.clone();

    thread::spawn(move || {
        unsafe {
            if let Err(error) = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
                publish(&app, WorkspaceState {
                    error: Some(format!("COM initialization failed: {error}")),
                    ..Default::default()
                });
                return;
            }
        }

        let mut connection: Option<Connection> = None;
        let mut last_attempt: Option<Instant> = None;
        let mut last_window_scan: Option<Instant> = None;
        let mut process_names = HashMap::new();
        let mut window_icons = HashMap::new();
        let mut refocus = crate::refocus::Refocus::default();

        loop {
            if connection.is_none()
                && last_attempt.is_none_or(|at| at.elapsed() >= RECONNECT_INTERVAL)
            {
                last_attempt = Some(Instant::now());

                match Connection::open() {
                    Ok(opened) => connection = Some(opened),
                    Err(error) => publish(&app, WorkspaceState {
                        error: Some(error.to_string()),
                        ..Default::default()
                    }),
                }
            }

            match receiver.recv_timeout(POLL_INTERVAL) {
                Ok(Request::Switch(index, reply)) => {
                    let result = match &connection {
                        Some(connection) => {
                            desktops::switch_with(&connection.internal, index)
                                .map_err(|error| error.to_string())
                        }
                        None => Err("virtual desktops are unavailable".to_string()),
                    };

                    let _ = reply.send(result);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let Some(open) = &connection else {
                continue;
            };

            match desktops::desktop_ids(&open.internal) {
                Ok((ids, current)) => {
                    publish(&app, WorkspaceState {
                        available: true,
                        active: current + 1,
                        count: ids.len(),
                        error: None,
                    });

                    if let Some(id) = ids.get(current) {
                        refocus.tick(&open.manager, *id);
                    }

                    if last_window_scan.is_none_or(|at| at.elapsed() >= WINDOW_INTERVAL) {
                        last_window_scan = Some(Instant::now());

                        // Bounded cache; pids get reused, so start fresh now and then.
                        if process_names.len() > 256 {
                            process_names.clear();
                        }
                        if window_icons.len() > 256 {
                            window_icons.clear();
                        }

                        let windows =
                            appwindows::list(&open.manager, &ids, &mut process_names, &mut window_icons);
                        publish_windows(&app, windows);
                    }
                }
                Err(error) => {
                    // Explorer restarts invalidate the connection; retry later.
                    eprintln!("Virtual desktop query failed: {error}");
                    connection = None;
                    publish(&app, WorkspaceState {
                        error: Some(error.to_string()),
                        ..Default::default()
                    });
                }
            }
        }
    });
}

struct Connection {
    internal: desktops::IVirtualDesktopManagerInternal,
    /// Documented public interface, used for per-window desktop lookups.
    manager: IVirtualDesktopManager,
}

impl Connection {
    fn open() -> windows::core::Result<Self> {
        Ok(Self {
            internal: desktops::connect()?,
            manager: unsafe {
                CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL)?
            },
        })
    }
}

fn publish(app: &AppHandle, next: WorkspaceState) {
    let workspaces = app.state::<Workspaces>();
    let mut state = workspaces.state.lock().unwrap();

    if *state == next {
        return;
    }

    *state = next.clone();
    drop(state);

    if let Err(error) = app.emit("workspace-state", next) {
        eprintln!("Failed to emit workspace state: {error}");
    }
}

fn publish_windows(app: &AppHandle, next: Vec<AppWindow>) {
    let workspaces = app.state::<Workspaces>();
    let mut windows = workspaces.windows.lock().unwrap();

    if *windows == next {
        return;
    }

    *windows = next.clone();
    drop(windows);

    if let Err(error) = app.emit("windows-changed", next) {
        eprintln!("Failed to emit window list: {error}");
    }
}
