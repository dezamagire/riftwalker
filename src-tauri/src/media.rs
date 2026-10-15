use crate::live::{self, Live};

use std::sync::mpsc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// 100 ns ticks between 1601-01-01 and 1970-01-01.
const EPOCH_DIFF_TICKS: i64 = 116_444_736_000_000_000;
/// Largest cover art passed to the frontend as a data URL.
const MAX_THUMBNAIL_BYTES: u32 = 1024 * 1024;

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    /// A media session (any app using system media controls) exists.
    pub available: bool,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Seconds, as last reported by the app at `updatedAt`.
    pub position: f64,
    /// Seconds; 0 when the app doesn't report a timeline.
    pub duration: f64,
    /// Unix ms when `position` was sampled by the app.
    pub updated_at: i64,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_seek: bool,
    /// Cover art as a data URL.
    pub thumbnail: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaAction {
    Previous,
    Toggle,
    Next,
}

enum Request {
    Action(MediaAction),
    Seek(f64),
}

#[derive(Default)]
pub struct Media(Mutex<Option<mpsc::Sender<Request>>>);

impl Media {
    fn send(&self, request: Request) -> Result<(), String> {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .ok_or("media worker is not running")?
            .send(request)
            .map_err(|_| "media worker stopped".to_string())
    }
}

fn thumbnail(reference: &IRandomAccessStreamReference) -> windows::core::Result<Option<String>> {
    let stream = reference.OpenReadAsync()?.join()?;
    let size = stream.Size()? as u32;

    if size == 0 || size > MAX_THUMBNAIL_BYTES {
        return Ok(None);
    }

    let mime = stream.ContentType().map(|t| t.to_string()).unwrap_or_default();
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;

    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes)?;

    let mime = if mime.starts_with("image/") { mime } else { "image/png".into() };

    Ok(Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )))
}

/// Cover art is only fetched again when the track changes.
struct Cache {
    key: String,
    thumbnail: Option<String>,
}

fn read(session: &Session, cache: &mut Cache) -> windows::core::Result<MediaState> {
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let playback = session.GetPlaybackInfo()?;
    let controls = playback.Controls()?;
    let timeline = session.GetTimelineProperties()?;

    let title = properties.Title()?.to_string();
    let artist = properties.Artist()?.to_string();
    let album = properties.AlbumTitle().map(|a| a.to_string()).unwrap_or_default();
    let app = session.SourceAppUserModelId()?.to_string();

    let key = format!("{app}\u{1}{title}\u{1}{artist}");
    if cache.key != key {
        cache.key = key;
        cache.thumbnail = properties
            .Thumbnail()
            .ok()
            .and_then(|reference| thumbnail(&reference).ok().flatten());
    }

    let start = timeline.StartTime()?.Duration;
    let end = timeline.EndTime()?.Duration;
    let position = timeline.Position()?.Duration - start;
    let updated = timeline.LastUpdatedTime()?.UniversalTime;

    Ok(MediaState {
        available: true,
        app: friendly_app(&app),
        title,
        artist,
        album,
        playing: playback.PlaybackStatus()? == PlaybackStatus::Playing,
        position: position.max(0) as f64 / 1e7,
        duration: (end - start).max(0) as f64 / 1e7,
        updated_at: (updated - EPOCH_DIFF_TICKS) / 10_000,
        can_previous: controls.IsPreviousEnabled()?,
        can_next: controls.IsNextEnabled()?,
        can_seek: controls.IsPlaybackPositionEnabled()?,
        thumbnail: cache.thumbnail.clone(),
    })
}

/// "Spotify.exe" / "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" -> "Spotify".
fn friendly_app(id: &str) -> String {
    // Some browsers register a bare hash as their id; it means nothing to people.
    if id.len() >= 12 && id.chars().all(|c| c.is_ascii_hexdigit()) {
        return String::new();
    }
    let id = id.rsplit('!').next().unwrap_or(id);
    let id = id.strip_suffix(".exe").unwrap_or(id);
    id.rsplit(['\\', '.']).next().unwrap_or(id).to_string()
}

fn handle(session: &Session, request: Request) -> windows::core::Result<()> {
    let accepted = match request {
        Request::Action(MediaAction::Previous) => session.TrySkipPreviousAsync()?.join()?,
        Request::Action(MediaAction::Toggle) => session.TryTogglePlayPauseAsync()?.join()?,
        Request::Action(MediaAction::Next) => session.TrySkipNextAsync()?.join()?,
        Request::Seek(seconds) => {
            let start = session.GetTimelineProperties()?.StartTime()?.Duration;
            let ticks = start + (seconds.max(0.0) * 1e7) as i64;
            session.TryChangePlaybackPositionAsync(ticks)?.join()?
        }
    };

    if !accepted {
        eprintln!("MEDIA: the player refused the request");
    }

    Ok(())
}

pub fn start(app: AppHandle) {
    let (sender, receiver) = mpsc::channel();
    *app.state::<Media>().0.lock().unwrap() = Some(sender);

    thread::spawn(move || {
        unsafe {
            if let Err(error) = RoInitialize(RO_INIT_MULTITHREADED) {
                eprintln!("MEDIA: WinRT initialization failed: {error}");
                return;
            }
        }

        let manager = match SessionManager::RequestAsync().and_then(|op| op.join()) {
            Ok(manager) => manager,
            Err(error) => {
                eprintln!("MEDIA: session manager unavailable: {error}");
                return;
            }
        };

        let mut cache = Cache { key: String::new(), thumbnail: None };

        loop {
            let session = manager.GetCurrentSession().ok();

            match receiver.recv_timeout(POLL_INTERVAL) {
                Ok(request) => {
                    if let Some(session) = &session {
                        if let Err(error) = handle(session, request) {
                            eprintln!("MEDIA: request failed: {error}");
                        }
                    }
                    // Give the player a moment to update its state.
                    thread::sleep(Duration::from_millis(150));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let state = manager
                .GetCurrentSession()
                .ok()
                .and_then(|session| read(&session, &mut cache).ok())
                .unwrap_or_default();

            live::publish(&app, "media", state);
        }
    });
}

#[tauri::command]
pub fn get_media(state: State<'_, Live<MediaState>>) -> MediaState {
    state.get()
}

#[tauri::command]
pub fn media_action(action: MediaAction, media: State<'_, Media>) -> Result<(), String> {
    media.send(Request::Action(action))
}

#[tauri::command]
pub fn media_seek(seconds: f64, media: State<'_, Media>) -> Result<(), String> {
    media.send(Request::Seek(seconds))
}
