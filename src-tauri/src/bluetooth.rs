//! Bluetooth radio state (Windows.Devices.Radios) and paired devices with
//! their connection status (Windows.Devices.Bluetooth).

use crate::live::{self, Live};

use std::sync::mpsc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

const POLL_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothDeviceInfo {
    pub name: String,
    pub connected: bool,
    /// Bluetooth Low Energy (e.g. mice, watches) rather than classic.
    pub low_energy: bool,
}

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothState {
    /// A Bluetooth radio exists.
    pub available: bool,
    pub on: bool,
    pub devices: Vec<BluetoothDeviceInfo>,
}

#[derive(Default)]
pub struct Bluetooth(Mutex<Option<mpsc::Sender<bool>>>);

fn radio() -> Option<Radio> {
    Radio::GetRadiosAsync()
        .and_then(|op| op.join())
        .ok()?
        .into_iter()
        .find(|radio| radio.Kind().is_ok_and(|kind| kind == RadioKind::Bluetooth))
}

fn devices() -> Vec<BluetoothDeviceInfo> {
    let mut devices = Vec::new();

    let classic = BluetoothDevice::GetDeviceSelectorFromPairingState(true)
        .and_then(|selector| DeviceInformation::FindAllAsyncAqsFilter(&selector))
        .and_then(|op| op.join());
    if let Ok(found) = classic {
        for info in found {
            let Ok(id) = info.Id() else { continue };
            if let Ok(device) = BluetoothDevice::FromIdAsync(&id).and_then(|op| op.join()) {
                devices.push(BluetoothDeviceInfo {
                    name: device.Name().map(|n| n.to_string()).unwrap_or_default(),
                    connected: device.ConnectionStatus().is_ok_and(|s| s == BluetoothConnectionStatus::Connected),
                    low_energy: false,
                });
            }
        }
    }

    let low_energy = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)
        .and_then(|selector| DeviceInformation::FindAllAsyncAqsFilter(&selector))
        .and_then(|op| op.join());
    if let Ok(found) = low_energy {
        for info in found {
            let Ok(id) = info.Id() else { continue };
            if let Ok(device) = BluetoothLEDevice::FromIdAsync(&id).and_then(|op| op.join()) {
                let name = device.Name().map(|n| n.to_string()).unwrap_or_default();
                // The same physical device often shows up as classic and LE.
                if devices.iter().any(|known| known.name == name) {
                    continue;
                }
                devices.push(BluetoothDeviceInfo {
                    name,
                    connected: device.ConnectionStatus().is_ok_and(|s| s == BluetoothConnectionStatus::Connected),
                    low_energy: true,
                });
            }
        }
    }

    devices.retain(|device| !device.name.is_empty());
    devices.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
    devices
}

fn read() -> BluetoothState {
    let Some(radio) = radio() else {
        return BluetoothState::default();
    };

    let on = radio.State().is_ok_and(|state| state == RadioState::On);
    BluetoothState { available: true, on, devices: if on { devices() } else { Vec::new() } }
}

pub fn start(app: AppHandle) {
    let (sender, receiver) = mpsc::channel::<bool>();
    *app.state::<Bluetooth>().0.lock().unwrap() = Some(sender);

    thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }

        loop {
            live::publish(&app, "bluetooth", read());

            match receiver.recv_timeout(POLL_INTERVAL) {
                Ok(on) => {
                    let wanted = if on { RadioState::On } else { RadioState::Off };
                    if let Some(radio) = radio() {
                        if let Err(error) = radio.SetStateAsync(wanted).and_then(|op| op.join()) {
                            eprintln!("BLUETOOTH: could not switch the radio: {error}");
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });
}

#[tauri::command]
pub fn get_bluetooth(state: State<'_, Live<BluetoothState>>) -> BluetoothState {
    state.get()
}

#[tauri::command]
pub fn set_bluetooth(on: bool, bluetooth: State<'_, Bluetooth>) -> Result<(), String> {
    bluetooth
        .0
        .lock()
        .unwrap()
        .as_ref()
        .ok_or("bluetooth worker is not running")?
        .send(on)
        .map_err(|_| "bluetooth worker stopped".to_string())
}
