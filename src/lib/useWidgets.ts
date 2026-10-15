import { useEffect, useState } from "react";
import {
	getMedia,
	getNetwork,
	getNotifications,
	getBluetooth,
	getPower,
	getStats,
	getTray,
	getVolume,
	type MediaState,
	type NetworkState,
	type NotificationState,
	type BluetoothState,
	type PowerState,
	type SysStats,
	type TrayState,
	type VolumeState,
} from "./ipc.ts";
import { useLive } from "./useLive.ts";

const noVolume: VolumeState = { available: false, level: 0, muted: false };
const noMedia: MediaState = {
	available: false,
	app: "",
	title: "",
	artist: "",
	album: "",
	playing: false,
	position: 0,
	duration: 0,
	updatedAt: 0,
	canPrevious: false,
	canNext: false,
	canSeek: false,
	thumbnail: null,
};
const noNetwork: NetworkState = { connections: [], wifiAvailable: false, wifi: [] };
const noNotifications: NotificationState = { access: "", error: null, items: [] };
const noTray: TrayState = { available: false, error: null, icons: [] };
const noStats: SysStats | null = null;
const noPower: PowerState = { hasBattery: false, percent: 0, charging: false, secondsLeft: null, saver: false };
const noBluetooth: BluetoothState = { available: false, on: false, devices: [] };

const getStatsOrNull = () =>
	getStats().then((stats) => (stats.totalMemory ? stats : null));

/** Every Rust-backed widget's live state, shared by the bar and popover. */
export function useWidgets() {
	return {
		stats: useLive(getStatsOrNull, "sys-stats", noStats),
		volume: useLive(getVolume, "volume", noVolume),
		media: useLive(getMedia, "media", noMedia),
		network: useLive(getNetwork, "network", noNetwork),
		notifications: useLive(getNotifications, "notifications", noNotifications),
		tray: useLive(getTray, "tray", noTray),
		power: useLive(getPower, "power", noPower),
		bluetooth: useLive(getBluetooth, "bluetooth", noBluetooth),
	};
}

export type Widgets = ReturnType<typeof useWidgets>;

/** Playback position extrapolated from the player's last report. */
export function useMediaPosition(media: MediaState) {
	const compute = () => {
		if (!media.available) return 0;
		const elapsed = media.playing ? (Date.now() - media.updatedAt) / 1000 : 0;
		const position = media.position + Math.max(0, elapsed);
		return media.duration > 0 ? Math.min(position, media.duration) : position;
	};

	const [position, setPosition] = useState(compute);

	useEffect(() => {
		setPosition(compute());
		if (!media.playing) return;
		const timer = setInterval(() => setPosition(compute()), 1000);
		return () => clearInterval(timer);
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [media]);

	return position;
}

export const formatTime = (seconds: number) => {
	const s = Math.max(0, Math.floor(seconds));
	const h = Math.floor(s / 3600);
	const m = Math.floor((s % 3600) / 60);
	const rest = String(s % 60).padStart(2, "0");
	return h ? `${h}:${String(m).padStart(2, "0")}:${rest}` : `${m}:${rest}`;
};
