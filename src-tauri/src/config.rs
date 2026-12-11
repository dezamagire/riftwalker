use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

const FILE_NAME: &str = "config.json";
const WATCH_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    pub border_width: u32,
    pub border_radius: u32,
    pub bg_opacity: u32,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            border_width: 1,
            border_radius: 8,
            bg_opacity: 100,
        }
    }
}

impl Appearance {
    fn clamped(self) -> Self {
        Self {
            border_width: self.border_width.min(10),
            border_radius: self.border_radius.min(32),
            bg_opacity: self.bg_opacity.min(100),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub theme: String,
    pub appearance: Appearance,
    /// "docked" (just the bar) or "frame" (the bar plus a thin border around
    /// the screen, so windows sit inside Riftwalker).
    pub layout: String,
    /// Optional labels for workspace pills, by position.
    pub workspace_names: Vec<String>,
    /// Program opened by the desktop menu's "New terminal".
    pub terminal: String,
    /// Host the system tray (see tray.rs). Read once at startup.
    pub systray: bool,
    /// Win+Tab is remapped to Win+F24 by PowerToys Keyboard Manager (see powertoys.rs).
    pub take_over_win_tab: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "void".into(),
            layout: "docked".into(),
            appearance: Appearance::default(),
            workspace_names: Vec::new(),
            terminal: "wt.exe".into(),
            systray: true,
            take_over_win_tab: false,
        }
    }
}

/// The subset of the config the UI may change.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigPatch {
    theme: Option<String>,
    layout: Option<String>,
    take_over_win_tab: Option<bool>,
    appearance: Option<Appearance>,
}

struct Loaded {
    config: Config,
    path: Option<PathBuf>,
    modified: Option<SystemTime>,
    /// Set when the file exists but can't be parsed; writes are refused so
    /// the user's file isn't clobbered.
    error: Option<String>,
}

pub struct ConfigState(Mutex<Loaded>);

impl Default for ConfigState {
    fn default() -> Self {
        Self(Mutex::new(Loaded {
            config: Config::default(),
            path: None,
            modified: None,
            error: None,
        }))
    }
}

impl ConfigState {
    pub fn get(&self) -> Config {
        self.0.lock().unwrap().config.clone()
    }
}

fn read(path: &PathBuf) -> Result<Config, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<Config>(&text)
            .map(|config| Config {
                appearance: config.appearance.clone().clamped(),
                ..config
            })
            .map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn modified(path: &PathBuf) -> Option<SystemTime> {
    fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// Loads the config file and starts watching it for hand edits.
pub fn init(app: &AppHandle) {
    let path = match app.path().app_config_dir() {
        Ok(dir) => dir.join(FILE_NAME),
        Err(error) => {
            eprintln!("CONFIG: no config dir, using defaults: {error}");
            return;
        }
    };

    println!("CONFIG: {}", path.display());
    reload(app, &path);

    let app = app.clone();

    thread::spawn(move || loop {
        thread::sleep(WATCH_INTERVAL);

        let state = app.state::<ConfigState>();
        let known = state.0.lock().unwrap().modified;

        if modified(&path) != known {
            reload(&app, &path);
        }
    });
}

fn reload(app: &AppHandle, path: &PathBuf) {
    let state = app.state::<ConfigState>();
    let mut loaded = state.0.lock().unwrap();

    loaded.path = Some(path.clone());
    loaded.modified = modified(path);

    match read(path) {
        Ok(config) => {
            loaded.error = None;

            if loaded.config == config {
                return;
            }

            loaded.config = config.clone();
            drop(loaded);
            emit(app, config);
        }
        Err(error) => {
            // Keep the last good config running.
            eprintln!("CONFIG: {error}");
            loaded.error = Some(error);
        }
    }
}

fn emit(app: &AppHandle, config: Config) {
    crate::frame::apply(app, &config.layout);

    if let Err(error) = app.emit("config-changed", config) {
        eprintln!("Failed to emit config change: {error}");
    }
}

pub fn update(app: &AppHandle, patch: ConfigPatch) -> Result<Config, String> {
    let state = app.state::<ConfigState>();
    let mut loaded = state.0.lock().unwrap();

    if let Some(error) = &loaded.error {
        return Err(format!("config file has errors, fix it first: {error}"));
    }

    let mut config = loaded.config.clone();

    if let Some(theme) = patch.theme {
        config.theme = theme;
    }

    if let Some(enabled) = patch.take_over_win_tab {
        crate::powertoys::set_win_tab(enabled)?;
        config.take_over_win_tab = enabled;
    }

    if let Some(layout) = patch.layout {
        if !matches!(layout.as_str(), "docked" | "frame") {
            return Err(format!("unknown layout {layout}"));
        }
        config.layout = layout;
    }

    if let Some(appearance) = patch.appearance {
        config.appearance = appearance.clamped();
    }

    if let Some(path) = &loaded.path {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        }

        let text = serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?;
        fs::write(path, text).map_err(|error| error.to_string())?;
        loaded.modified = modified(path);
    }

    loaded.config = config.clone();
    drop(loaded);
    emit(app, config.clone());

    Ok(config)
}
