import { invoke } from "@tauri-apps/api/core";

export type WorkspaceState = {
	available: boolean;
	/** 1-based index of the current virtual desktop. */
	active: number;
	count: number;
	error: string | null;
};

export type AppWindow = {
	hwnd: number;
	title: string;
	app: string;
	/** 1-based desktop; 0 = on all desktops or unknown. */
	workspace: number;
	focused: boolean;
	/** Flashed for attention and not focused since. */
	urgent: boolean;
	/** PNG data URL of the app's icon. */
	icon: string | null;
};

export type SysStats = {
	cpu: number;
	usedMemory: number;
	totalMemory: number;
	topProcess: string | null;
};

export type BarState = {
	workspaces: WorkspaceState;
	windows: AppWindow[];
};

export const getState = () => invoke<BarState>("get_state");

/** `index` is 0-based. */
export const switchDesktop = (index: number) =>
	invoke<void>("switch_desktop", { index });

export const focusWindow = (hwnd: number) =>
	invoke<void>("focus_window", { hwnd });

export const quitApp = () => invoke<void>("quit_app");

export const restartApp = () => invoke<void>("restart_app");

export type VolumeState = { available: boolean; level: number; muted: boolean };

export type MediaState = {
	available: boolean;
	app: string;
	title: string;
	artist: string;
	album: string;
	playing: boolean;
	/** Seconds, as sampled by the player at `updatedAt` (unix ms). */
	position: number;
	duration: number;
	updatedAt: number;
	canPrevious: boolean;
	canNext: boolean;
	canSeek: boolean;
	thumbnail: string | null;
};

export type WifiNetwork = {
	ssid: string;
	signal: number;
	secured: boolean;
	connected: boolean;
	known: boolean;
};

export type NetworkState = {
	connections: { name: string; kind: "ethernet" | "wifi" }[];
	wifiAvailable: boolean;
	wifi: WifiNetwork[];
};

export type NotificationItem = {
	id: number;
	app: string;
	title: string;
	body: string;
	time: number;
};

export type NotificationState = {
	access: "allowed" | "denied" | "unspecified" | "unavailable" | "";
	error: string | null;
	items: NotificationItem[];
};

export type TrayIcon = {
	id: string;
	tooltip: string;
	image: string | null;
	process: string;
	/** Set to show in the taskbar in Windows, or battery. */
	promoted: boolean;
};

export type TrayState = { available: boolean; error: string | null; icons: TrayIcon[] };

export type LaunchApp = { id: string; name: string; detail: string; icon: string | null };

export type PopoverKind =
	| "menu"
	| "launch"
	| "stats"
	| "song"
	| "vol"
	| "net"
	| "ov"
	| "bell"
	| "clock"
	| "chroma"
	| "ctx"
	| "bright"
	| "bt"
	| "battery"
	| "switch"
	| "taskview";

const log = (name: string) => (error: unknown) =>
	console.error(`${name} failed:`, error);

export const getStats = () => invoke<SysStats>("get_stats");
export const getVolume = () => invoke<VolumeState>("get_volume");
export const setVolume = (level: number) =>
	invoke<void>("set_volume", { level }).catch(log("set_volume"));
export const toggleMute = () =>
	invoke<void>("toggle_mute").catch(log("toggle_mute"));

export const getMedia = () => invoke<MediaState>("get_media");
export const mediaAction = (action: "previous" | "toggle" | "next") =>
	invoke<void>("media_action", { action }).catch(log("media_action"));
export const mediaSeek = (seconds: number) =>
	invoke<void>("media_seek", { seconds }).catch(log("media_seek"));

export const getNetwork = () => invoke<NetworkState>("get_network");
export const wifiScan = () => invoke<void>("wifi_scan").catch(log("wifi_scan"));
/** Resolves true when Windows' own network flyout was opened instead. */
export const wifiConnect = (ssid: string) => invoke<boolean>("wifi_connect", { ssid });
export const wifiDisconnect = () =>
	invoke<void>("wifi_disconnect").catch(log("wifi_disconnect"));

export const getNotifications = () =>
	invoke<NotificationState>("get_notifications");
export const dismissNotification = (id: number) =>
	invoke<void>("dismiss_notification", { id }).catch(log("dismiss_notification"));
export const clearNotifications = () =>
	invoke<void>("clear_notifications").catch(log("clear_notifications"));
export const requestNotificationAccess = () =>
	invoke<void>("request_notification_access").catch(log("request_notification_access"));

export const getTray = () => invoke<TrayState>("get_tray");
export const trayClick = (id: string, button: "left" | "right" | "double") =>
	invoke<void>("tray_click", { id, button }).catch(log("tray_click"));

export const listApps = () => invoke<LaunchApp[]>("list_apps");
export const launchApp = (id: string) =>
	invoke<void>("launch_app", { id }).catch(log("launch_app"));
export const newTerminal = () =>
	invoke<void>("new_terminal").catch(log("new_terminal"));

export const moveWindow = (hwnd: number, index: number) =>
	invoke<void>("move_window", { hwnd, index }).catch(log("move_window"));

export const openSettings = (
	page:
		| "sound"
		| "network"
		| "wifi"
		| "notifications"
		| "notification-access"
		| "datetime"
		| "taskmgr"
		| "bluetooth"
		| "power"
		| "display",
) => invoke<void>("open_settings", { page }).catch(log("open_settings"));

/** Opens (or, if already open, closes) a popover under `anchor`. */
export const openPopover = (kind: PopoverKind, anchor: Element | null) => {
	const rect = anchor?.getBoundingClientRect();
	return invoke<void>("open_popover", {
		kind,
		left: rect?.left ?? 0,
		width: rect?.width ?? 0,
	}).catch(log("open_popover"));
};

export const placePopover = (width: number, height: number) =>
	invoke<void>("place_popover", { width, height }).catch(log("place_popover"));

export const closePopover = () =>
	invoke<void>("close_popover").catch(log("close_popover"));

/** Shows another popover in place of the open one. */
export const switchPopover = (kind: PopoverKind) =>
	invoke<void>("switch_popover", { kind }).catch(log("switch_popover"));

export type PowerState = {
	hasBattery: boolean;
	percent: number;
	charging: boolean;
	secondsLeft: number | null;
	saver: boolean;
};
export const getPower = () => invoke<PowerState>("get_power");
export const getBrightness = () => invoke<number | null>("get_brightness");
export const setBrightness = (level: number) =>
	invoke<void>("set_brightness", { level }).catch(log("set_brightness"));

export type BluetoothState = {
	available: boolean;
	on: boolean;
	devices: { name: string; connected: boolean; lowEnergy: boolean }[];
};
export const getBluetooth = () => invoke<BluetoothState>("get_bluetooth");
export const setBluetooth = (on: boolean) =>
	invoke<void>("set_bluetooth", { on }).catch(log("set_bluetooth"));

export type SwitcherState = { items: AppWindow[]; index: number };
export const getSwitcher = () => invoke<SwitcherState | null>("get_switcher");
