use crate::live::{self, Live};

use std::sync::mpsc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, HANDLE, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_any, wlan_connection_mode_profile, WlanCloseHandle, WlanConnect,
    WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
    WlanOpenHandle, WlanScan, WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_CONNECTED,
    WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_PARAMETERS,
    WLAN_INTERFACE_INFO, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::Networking::WinSock::AF_UNSPEC;

const POLL_INTERVAL: Duration = Duration::from_secs(4);
const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_WIFI: u32 = 71;

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub name: String,
    /// "ethernet" | "wifi"
    pub kind: &'static str,
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiNetwork {
    pub ssid: String,
    /// 0..=100
    pub signal: u32,
    pub secured: bool,
    pub connected: bool,
    /// A saved profile exists, so Riftwalker can connect without a password.
    pub known: bool,
}

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkState {
    /// Active wired/wireless adapters that have a gateway.
    pub connections: Vec<Connection>,
    pub wifi_available: bool,
    pub wifi: Vec<WifiNetwork>,
}

#[derive(Default)]
pub struct Network(Mutex<Option<mpsc::Sender<()>>>);

struct Wlan(HANDLE);

impl Wlan {
    fn open() -> Option<Self> {
        let mut version = 0u32;
        let mut handle = HANDLE::default();
        let result = unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) };
        (result == NO_ERROR.0).then_some(Self(handle))
    }

    fn interfaces(&self) -> Vec<GUID> {
        unsafe {
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(self.0, None, &mut list) != NO_ERROR.0 || list.is_null() {
                return Vec::new();
            }

            let items: &[WLAN_INTERFACE_INFO] = std::slice::from_raw_parts(
                (*list).InterfaceInfo.as_ptr(),
                (*list).dwNumberOfItems as usize,
            );
            let guids = items.iter().map(|item| item.InterfaceGuid).collect();
            WlanFreeMemory(list as *const _);
            guids
        }
    }

    fn networks(&self, interface: &GUID) -> Vec<(WifiNetwork, String)> {
        unsafe {
            let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
            if WlanGetAvailableNetworkList(self.0, interface, 0, None, &mut list) != NO_ERROR.0
                || list.is_null()
            {
                return Vec::new();
            }

            let items: &[WLAN_AVAILABLE_NETWORK] = std::slice::from_raw_parts(
                (*list).Network.as_ptr(),
                (*list).dwNumberOfItems as usize,
            );

            let networks = items
                .iter()
                .filter_map(|item| {
                    let ssid = &item.dot11Ssid;
                    let length = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
                    let name = String::from_utf8_lossy(&ssid.ucSSID[..length]).to_string();
                    if name.is_empty() {
                        return None;
                    }

                    let profile_length = item.strProfileName.iter().position(|&c| c == 0).unwrap_or(0);
                    let profile = String::from_utf16_lossy(&item.strProfileName[..profile_length]);

                    Some((
                        WifiNetwork {
                            ssid: name,
                            signal: item.wlanSignalQuality,
                            secured: item.bSecurityEnabled.as_bool(),
                            connected: item.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                            known: item.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0,
                        },
                        profile,
                    ))
                })
                .collect();

            WlanFreeMemory(list as *const _);
            networks
        }
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, None);
        }
    }
}

/// One entry per SSID: the connected one, else one with a profile, else the
/// strongest.
fn merged(wlan: &Wlan) -> Vec<(WifiNetwork, String)> {
    let mut merged: Vec<(WifiNetwork, String)> = Vec::new();

    for interface in wlan.interfaces() {
        for (network, profile) in wlan.networks(&interface) {
            match merged.iter_mut().find(|(known, _)| known.ssid == network.ssid) {
                Some((existing, existing_profile)) => {
                    existing.signal = existing.signal.max(network.signal);
                    existing.connected |= network.connected;
                    if network.known && !existing.known {
                        existing.known = true;
                        *existing_profile = profile;
                    }
                }
                None => merged.push((network, profile)),
            }
        }
    }

    merged.sort_by(|(a, _), (b, _)| b.connected.cmp(&a.connected).then(b.signal.cmp(&a.signal)));
    merged
}

fn connections() -> Vec<Connection> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size = 16 * 1024u32;
    let mut buffer: Vec<u64>;

    unsafe {
        loop {
            buffer = vec![0u64; size as usize / 8 + 1];
            let result = GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                None,
                Some(buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut size,
            );

            if result == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if result != NO_ERROR.0 {
                return Vec::new();
            }
            break;
        }

        let mut connections = Vec::new();
        let mut adapter = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;

        while !adapter.is_null() {
            let current = &*adapter;
            adapter = current.Next;

            let kind = match current.IfType {
                IF_TYPE_ETHERNET => "ethernet",
                IF_TYPE_WIFI => "wifi",
                _ => continue,
            };

            if current.OperStatus != IfOperStatusUp || current.FirstGatewayAddress.is_null() {
                continue;
            }

            connections.push(Connection {
                name: current.FriendlyName.to_string().unwrap_or_default(),
                kind,
            });
        }

        connections
    }
}

fn read() -> NetworkState {
    let wlan = Wlan::open();

    NetworkState {
        connections: connections(),
        wifi_available: wlan.as_ref().is_some_and(|wlan| !wlan.interfaces().is_empty()),
        wifi: wlan
            .map(|wlan| merged(&wlan).into_iter().map(|(network, _)| network).collect())
            .unwrap_or_default(),
    }
}

pub fn start(app: AppHandle) {
    let (sender, receiver) = mpsc::channel();
    *app.state::<Network>().0.lock().unwrap() = Some(sender);

    thread::spawn(move || loop {
        live::publish(&app, "network", read());

        match receiver.recv_timeout(POLL_INTERVAL) {
            // Refresh requested (after a scan or connect); results trickle
            // in over a few seconds.
            Ok(()) => {
                for _ in 0..3 {
                    thread::sleep(Duration::from_millis(1200));
                    live::publish(&app, "network", read());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    });
}

fn refresh(network: &Network) {
    if let Some(sender) = network.0.lock().unwrap().as_ref() {
        let _ = sender.send(());
    }
}

#[tauri::command]
pub fn get_network(state: State<'_, Live<NetworkState>>) -> NetworkState {
    state.get()
}

#[tauri::command]
pub fn wifi_scan(network: State<'_, Network>) {
    if let Some(wlan) = Wlan::open() {
        for interface in wlan.interfaces() {
            unsafe {
                WlanScan(wlan.0, &interface, None, None, None);
            }
        }
    }
    refresh(&network);
}

/// Connects using a saved profile. Networks without one need a password,
/// which Riftwalker doesn't handle, so Windows' own network flyout opens.
/// Returns true when Windows' flyout was opened instead.
#[tauri::command]
pub fn wifi_connect(ssid: String, network: State<'_, Network>) -> Result<bool, String> {
    let wlan = Wlan::open().ok_or("Wi-Fi service unavailable")?;

    for interface in wlan.interfaces() {
        let profile = merged(&wlan)
            .into_iter()
            .find(|(candidate, profile)| candidate.ssid == ssid && candidate.known && !profile.is_empty())
            .map(|(_, profile)| profile);

        let Some(profile) = profile else {
            continue;
        };

        let profile: Vec<u16> = profile.encode_utf16().chain(Some(0)).collect();
        let parameters = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(profile.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_any,
            dwFlags: 0,
        };

        let result = unsafe { WlanConnect(wlan.0, &interface, &parameters, None) };
        refresh(&network);

        return if result == NO_ERROR.0 {
            Ok(false)
        } else {
            Err(format!("WlanConnect failed with code {result}"))
        };
    }

    crate::shell::open("ms-availablenetworks:", None)?;
    Ok(true)
}

#[tauri::command]
pub fn wifi_disconnect(network: State<'_, Network>) -> Result<(), String> {
    let wlan = Wlan::open().ok_or("Wi-Fi service unavailable")?;

    for interface in wlan.interfaces() {
        unsafe {
            WlanDisconnect(wlan.0, &interface, None);
        }
    }

    refresh(&network);
    Ok(())
}
