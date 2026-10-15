use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use windows::core::PWSTR;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
    KF_FLAG_DEFAULT, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchApp {
    /// Parsing name inside shell:AppsFolder (an AppUserModelID or a path).
    pub id: String,
    pub name: String,
    /// Short hint shown next to the name.
    pub detail: String,
    /// PNG data URL of the app's icon.
    pub icon: Option<String>,
}

unsafe fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    let name: PWSTR = item.GetDisplayName(kind).ok()?;
    let text = name.to_string().ok();
    CoTaskMemFree(Some(name.0 as *const _));
    text
}

fn detail(id: &str) -> String {
    if id.contains('!') {
        return "Store app".into();
    }

    let file = id.rsplit(['\\', '/']).next().unwrap_or(id);
    if file.contains('.') {
        file.to_string()
    } else {
        "App".into()
    }
}

/// Everything in Start's "All apps" list (Win32 shortcuts and packaged apps),
/// read from the shell's Applications folder.
fn list() -> windows::core::Result<Vec<LaunchApp>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;

        let mut apps = Vec::new();

        loop {
            let mut batch: [Option<IShellItem>; 32] = Default::default();
            let mut fetched = 0u32;

            if items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }

            for item in batch.iter().take(fetched as usize).flatten() {
                let (Some(name), Some(id)) = (
                    display_name(item, SIGDN_NORMALDISPLAY),
                    display_name(item, SIGDN_PARENTRELATIVEPARSING),
                ) else {
                    continue;
                };

                let lower = name.to_lowercase();
                if lower.starts_with("uninstall") || id.starts_with("http") {
                    continue;
                }

                apps.push(LaunchApp { detail: detail(&id), icon: None, id, name });
            }
        }

        apps.sort_by_key(|app| app.name.to_lowercase());
        apps.dedup_by(|a, b| a.name == b.name);

        // Icons are cached across opens; only new apps cost a shell lookup.
        static ICONS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
        let mut cache = ICONS.lock().unwrap();
        let cache = cache.get_or_insert_with(HashMap::new);
        for app in &mut apps {
            app.icon = cache
                .entry(app.id.clone())
                .or_insert_with(|| crate::icons::shell_icon(&format!(r"shell:AppsFolder\{}", app.id)))
                .clone();
        }

        Ok(apps)
    }
}

#[tauri::command(async)]
pub fn list_apps() -> Result<Vec<LaunchApp>, String> {
    list().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn launch_app(id: String) -> Result<(), String> {
    crate::shell::open(&format!("shell:AppsFolder\\{id}"), None)
}

/// Opens the terminal from the config (default Windows Terminal, falling
/// back to cmd).
#[tauri::command]
pub fn new_terminal(config: tauri::State<'_, crate::config::ConfigState>) -> Result<(), String> {
    let terminal = config.get().terminal;

    crate::shell::open(&terminal, None).or_else(|error| {
        eprintln!("LAUNCHER: {error}, falling back to cmd.exe");
        crate::shell::open("cmd.exe", None)
    })
}
