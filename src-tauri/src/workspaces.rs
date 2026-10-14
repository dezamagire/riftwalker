use crate::desktops;

use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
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
    requests: mpsc::Sender<Request>,
}

impl Workspaces {
    pub fn snapshot(&self) -> WorkspaceState {
        self.state.lock().unwrap().clone()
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

        let mut connection = None;
        let mut last_attempt: Option<Instant> = None;

        loop {
            if connection.is_none()
                && last_attempt.is_none_or(|at| at.elapsed() >= RECONNECT_INTERVAL)
            {
                last_attempt = Some(Instant::now());

                match desktops::connect() {
                    Ok(internal) => connection = Some(internal),
                    Err(error) => publish(&app, WorkspaceState {
                        error: Some(error.to_string()),
                        ..Default::default()
                    }),
                }
            }

            match receiver.recv_timeout(POLL_INTERVAL) {
                Ok(Request::Switch(index, reply)) => {
                    let result = match &connection {
                        Some(internal) => desktops::switch_with(internal, index)
                            .map_err(|error| error.to_string()),
                        None => Err("virtual desktops are unavailable".to_string()),
                    };

                    let _ = reply.send(result);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let Some(internal) = &connection else {
                continue;
            };

            match desktops::desktop_ids(internal) {
                Ok((ids, current)) => publish(&app, WorkspaceState {
                    available: true,
                    active: current + 1,
                    count: ids.len(),
                    error: None,
                }),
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
