//! Battery (GetSystemPowerStatus) and display brightness (WMI, through a
//! hidden PowerShell, since only laptop panels support it).

use crate::live::{self, Live};

use std::os::windows::process::CommandExt;
use std::process::Command;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, State};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerState {
    pub has_battery: bool,
    pub percent: u32,
    pub charging: bool,
    /// Estimated seconds of battery left; None while charging or unknown.
    pub seconds_left: Option<u32>,
    /// Battery saver is on.
    pub saver: bool,
}

fn read() -> PowerState {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return PowerState::default();
    }

    // 128 = no system battery, 255 = unknown.
    let has_battery = status.BatteryFlag != 128 && status.BatteryFlag != 255;
    PowerState {
        has_battery,
        percent: if status.BatteryLifePercent <= 100 { status.BatteryLifePercent as u32 } else { 0 },
        charging: status.ACLineStatus == 1,
        seconds_left: (status.BatteryLifeTime != u32::MAX && status.ACLineStatus != 1)
            .then_some(status.BatteryLifeTime),
        saver: status.SystemStatusFlag == 1,
    }
}

pub fn start(app: AppHandle) {
    thread::spawn(move || loop {
        live::publish(&app, "power", read());
        thread::sleep(Duration::from_secs(10));
    });
}

fn powershell(script: &str) -> Result<String, String> {
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| error.to_string())?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[tauri::command]
pub fn get_power(state: State<'_, Live<PowerState>>) -> PowerState {
    state.get()
}

/// Current brightness 0..=100, or None when the display doesn't support it.
#[tauri::command(async)]
pub fn get_brightness() -> Option<u32> {
    powershell("(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness")
        .ok()
        .and_then(|text| text.parse().ok())
}

#[tauri::command(async)]
pub fn set_brightness(level: u32) -> Result<(), String> {
    let level = level.min(100);
    powershell(&format!(
        "Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=0;Brightness={level}}} | Out-Null"
    ))
    .map(|_| ())
}
