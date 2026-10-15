//! Reads and clears Windows' own toast notifications (Action Center) through
//! UserNotificationListener. Windows only grants this when notification
//! access is allowed for the app; when it isn't, the state says so.

use crate::live::{self, Live};

use std::sync::mpsc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus as Access,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

const POLL_INTERVAL: Duration = Duration::from_secs(3);
const EPOCH_DIFF_TICKS: i64 = 116_444_736_000_000_000;

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationItem {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    /// Unix ms.
    pub time: i64,
}

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationState {
    /// "allowed" | "denied" | "unspecified" | "unavailable"
    pub access: String,
    pub error: Option<String>,
    pub items: Vec<NotificationItem>,
}

enum Request {
    Dismiss(u32),
    ClearAll,
    RequestAccess,
}

#[derive(Default)]
pub struct Notifications(Mutex<Option<mpsc::Sender<Request>>>);

impl Notifications {
    fn send(&self, request: Request) -> Result<(), String> {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .ok_or("notification worker is not running")?
            .send(request)
            .map_err(|_| "notification worker stopped".to_string())
    }
}

fn access_name(access: Access) -> &'static str {
    match access {
        Access::Allowed => "allowed",
        Access::Denied => "denied",
        _ => "unspecified",
    }
}

fn item(notification: &UserNotification) -> windows::core::Result<NotificationItem> {
    let app = notification
        .AppInfo()
        .and_then(|info| info.DisplayInfo())
        .and_then(|display| display.DisplayName())
        .map(|name| name.to_string())
        .unwrap_or_default();

    let binding = notification
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;

    let texts: Vec<String> = binding
        .GetTextElements()?
        .into_iter()
        .filter_map(|text| text.Text().ok().map(|t| t.to_string()))
        .collect();

    Ok(NotificationItem {
        id: notification.Id()?,
        app,
        title: texts.first().cloned().unwrap_or_default(),
        body: texts.get(1..).map(|rest| rest.join("\n")).unwrap_or_default(),
        time: (notification.CreationTime()?.UniversalTime - EPOCH_DIFF_TICKS) / 10_000,
    })
}

fn read(listener: &UserNotificationListener) -> NotificationState {
    let access = match listener.GetAccessStatus() {
        Ok(access) => access,
        Err(error) => {
            return NotificationState {
                access: "unavailable".into(),
                error: Some(error.message().to_string()),
                items: Vec::new(),
            }
        }
    };

    if access != Access::Allowed {
        return NotificationState {
            access: access_name(access).into(),
            ..Default::default()
        };
    }

    match listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
    {
        Ok(list) => {
            let mut items: Vec<NotificationItem> =
                list.into_iter().filter_map(|n| item(&n).ok()).collect();
            items.sort_by(|a, b| b.time.cmp(&a.time));
            NotificationState { access: "allowed".into(), error: None, items }
        }
        Err(error) => NotificationState {
            access: "allowed".into(),
            error: Some(error.message().to_string()),
            items: Vec::new(),
        },
    }
}

pub fn start(app: AppHandle) {
    let (sender, receiver) = mpsc::channel();
    *app.state::<Notifications>().0.lock().unwrap() = Some(sender);

    thread::spawn(move || {
        unsafe {
            if let Err(error) = RoInitialize(RO_INIT_MULTITHREADED) {
                eprintln!("NOTIFICATIONS: WinRT initialization failed: {error}");
            }
        }

        let listener = match UserNotificationListener::Current() {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("NOTIFICATIONS: listener unavailable: {error}");
                live::publish(&app, "notifications", NotificationState {
                    access: "unavailable".into(),
                    error: Some(error.message().to_string()),
                    items: Vec::new(),
                });
                return;
            }
        };

        // Ask once at startup; Windows remembers the answer.
        if matches!(listener.GetAccessStatus(), Ok(Access::Unspecified)) {
            match listener.RequestAccessAsync().and_then(|op| op.join()) {
                Ok(access) => println!("NOTIFICATIONS: access {}", access_name(access)),
                Err(error) => eprintln!("NOTIFICATIONS: access request failed: {error}"),
            }
        }

        loop {
            let state = read(&listener);
            live::publish(&app, "notifications", state);

            match receiver.recv_timeout(POLL_INTERVAL) {
                Ok(request) => {
                    let result = match request {
                        Request::Dismiss(id) => listener.RemoveNotification(id),
                        Request::ClearAll => listener.ClearNotifications(),
                        Request::RequestAccess => {
                            listener.RequestAccessAsync().and_then(|op| op.join()).map(|_| ())
                        }
                    };

                    if let Err(error) = result {
                        eprintln!("NOTIFICATIONS: request failed: {error}");
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });
}

#[tauri::command]
pub fn get_notifications(state: State<'_, Live<NotificationState>>) -> NotificationState {
    state.get()
}

#[tauri::command]
pub fn dismiss_notification(id: u32, notifications: State<'_, Notifications>) -> Result<(), String> {
    notifications.send(Request::Dismiss(id))
}

#[tauri::command]
pub fn clear_notifications(notifications: State<'_, Notifications>) -> Result<(), String> {
    notifications.send(Request::ClearAll)
}

#[tauri::command]
pub fn request_notification_access(notifications: State<'_, Notifications>) -> Result<(), String> {
    notifications.send(Request::RequestAccess)
}
