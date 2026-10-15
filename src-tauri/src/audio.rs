use crate::live::{self, Live};

use std::sync::mpsc;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
/// The default output device can change; look it up again this often.
const DEVICE_INTERVAL: Duration = Duration::from_secs(3);

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeState {
    pub available: bool,
    /// 0..=100
    pub level: u32,
    pub muted: bool,
}

enum Request {
    SetLevel(u32),
    ToggleMute,
}

pub struct Audio(Mutex<Option<mpsc::Sender<Request>>>);

impl Default for Audio {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl Audio {
    fn send(&self, request: Request) -> Result<(), String> {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .ok_or("audio worker is not running")?
            .send(request)
            .map_err(|_| "audio worker stopped".to_string())
    }
}

fn default_endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        device.Activate(CLSCTX_ALL, None)
    }
}

fn read(endpoint: &IAudioEndpointVolume) -> windows::core::Result<VolumeState> {
    unsafe {
        Ok(VolumeState {
            available: true,
            level: (endpoint.GetMasterVolumeLevelScalar()? * 100.0).round() as u32,
            muted: endpoint.GetMute()?.as_bool(),
        })
    }
}

pub fn start(app: AppHandle) {
    let (sender, receiver) = mpsc::channel();
    *app.state::<Audio>().0.lock().unwrap() = Some(sender);

    thread::spawn(move || {
        unsafe {
            if let Err(error) = CoInitializeEx(None, COINIT_MULTITHREADED).ok() {
                eprintln!("AUDIO: COM initialization failed: {error}");
                return;
            }
        }

        let mut endpoint: Option<IAudioEndpointVolume> = None;
        let mut looked_up: Option<Instant> = None;

        loop {
            if looked_up.is_none_or(|at| at.elapsed() >= DEVICE_INTERVAL) {
                looked_up = Some(Instant::now());
                endpoint = default_endpoint().ok();
            }

            match receiver.recv_timeout(POLL_INTERVAL) {
                Ok(request) => {
                    if let Some(endpoint) = &endpoint {
                        let result = unsafe {
                            match request {
                                Request::SetLevel(level) => endpoint.SetMasterVolumeLevelScalar(
                                    level.min(100) as f32 / 100.0,
                                    std::ptr::null(),
                                ),
                                Request::ToggleMute => endpoint
                                    .GetMute()
                                    .and_then(|muted| endpoint.SetMute(!muted.as_bool(), std::ptr::null())),
                            }
                        };

                        if let Err(error) = result {
                            eprintln!("AUDIO: request failed: {error}");
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let state = match &endpoint {
                Some(current) => match read(current) {
                    Ok(state) => state,
                    Err(_) => {
                        // Device went away; retry on the next pass.
                        endpoint = None;
                        looked_up = None;
                        VolumeState::default()
                    }
                },
                None => VolumeState::default(),
            };

            live::publish(&app, "volume", state);
        }
    });
}


#[tauri::command]
pub fn get_volume(state: State<'_, Live<VolumeState>>) -> VolumeState {
    state.get()
}

#[tauri::command]
pub fn set_volume(level: u32, audio: State<'_, Audio>) -> Result<(), String> {
    audio.send(Request::SetLevel(level))
}

#[tauri::command]
pub fn toggle_mute(audio: State<'_, Audio>) -> Result<(), String> {
    audio.send(Request::ToggleMute)
}
