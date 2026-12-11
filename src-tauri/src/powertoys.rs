//! Optional Win+Tab takeover through PowerToys Keyboard Manager. Riftwalker adds
//! one remap (Win+Tab -> Win+F24) to PowerToys' files, and removes only that
//! entry again. Riftwalker's own hook treats Win+F24 as its Task View.
//!
//! Keys are Windows virtual-key codes: 91 = Win, 9 = Tab, 135 = F24.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

const ORIGINAL: &str = "91;9";
const TARGET: &str = "91;135";
/// Fixed id for our entry in the new shortcut editor's file.
const ID: &str = "5e7a1d2c-9b3f-4c8e-a1d0-7f2b6c4e9a31";

fn folder() -> Result<PathBuf, String> {
    let local = std::env::var("LOCALAPPDATA").map_err(|_| "LOCALAPPDATA is not set".to_string())?;
    Ok(PathBuf::from(local).join("Microsoft").join("PowerToys").join("Keyboard Manager"))
}

/// True when PowerToys' Keyboard Manager has been set up on this machine.
pub fn installed() -> bool {
    folder().map(|dir| dir.exists()).unwrap_or(false)
}

fn read(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Write via a temp file, so PowerToys never reads a half-written file.
fn write(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, text).map_err(|error| format!("{}: {error}", temp.display()))?;
    fs::rename(&temp, path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Adds or removes the Win+Tab -> Win+F24 remap in both of PowerToys' files.
pub fn set_win_tab(enabled: bool) -> Result<(), String> {
    if !installed() {
        return Err("PowerToys isn't installed. Install it from https://github.com/microsoft/PowerToys, then try again.".into());
    }

    let dir = folder()?;

    // default.json: the remap list PowerToys loads.
    let default = dir.join("default.json");
    let mut doc = if default.exists() { read(&default)? } else { json!({}) };
    let global = doc
        .pointer_mut("/remapShortcuts/global")
        .map(|value| value.take());
    let mut global = match global {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    // Win+Tab can only have one remap: drop any existing one, ours or the user's.
    global.retain(|entry| entry["originalKeys"] != ORIGINAL);
    if enabled {
        global.push(json!({
            "originalKeys": ORIGINAL,
            "exactMatch": false,
            "operationType": 0,
            "newRemapKeys": TARGET,
        }));
    }
    if doc.get("remapShortcuts").is_none() {
        doc["remapShortcuts"] = json!({ "global": [], "appSpecific": [] });
    }
    doc["remapShortcuts"]["global"] = Value::Array(global);
    write(&default, &doc)?;

    // editorSettings.json: the shortcut editor's own copy. Only touched when it
    // exists, which it does once the editor has been used.
    let editor = dir.join("editorSettings.json");
    if editor.exists() {
        let mut doc = read(&editor)?;
        // Same rule as default.json: remove every Win+Tab remap first.
        let stale: Vec<String> = doc["ShortcutSettingsDictionary"]
            .as_object()
            .map(|entries| {
                entries
                    .iter()
                    .filter(|(_, entry)| entry["Shortcut"]["OriginalKeys"] == ORIGINAL)
                    .map(|(id, _)| id.clone())
                    .collect()
            })
            .unwrap_or_default();
        for id in &stale {
            if let Some(entries) = doc["ShortcutSettingsDictionary"].as_object_mut() {
                entries.remove(id);
            }
            if let Some(items) = doc["ShortcutsByOperationType"]["RemapShortcut"].as_array_mut() {
                items.retain(|item| item != id.as_str());
            }
        }

        if enabled {
            doc["ShortcutSettingsDictionary"][ID] = json!({
                "Id": ID,
                "Shortcut": {
                    "OriginalKeys": ORIGINAL,
                    "TargetKeys": TARGET,
                    "TargetApp": "",
                    "OperationType": 0,
                    "TargetText": "",
                    "ProgramPath": "",
                    "ProgramArgs": "",
                    "StartInDirectory": "",
                    "Elevation": 0,
                    "IfRunningAction": 0,
                    "Visibility": 0,
                    "UriToOpen": ""
                },
                "Profiles": [],
                "IsActive": true
            });
            let list = &mut doc["ShortcutsByOperationType"]["RemapShortcut"];
            if !list.as_array().is_some_and(|items| items.iter().any(|item| item == ID)) {
                match list.as_array_mut() {
                    Some(items) => items.push(json!(ID)),
                    None => *list = json!([ID]),
                }
            }
        } else {
            if let Some(entries) = doc["ShortcutSettingsDictionary"].as_object_mut() {
                entries.remove(ID);
            }
            if let Some(items) = doc["ShortcutsByOperationType"]["RemapShortcut"].as_array_mut() {
                items.retain(|item| item != ID);
            }
        }
        write(&editor, &doc)?;
    }

    Ok(())
}
