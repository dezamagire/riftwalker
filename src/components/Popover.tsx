import {
	useEffect,
	useLayoutEffect,
	useRef,
	useState,
	type KeyboardEvent,
	type CSSProperties,
	type ReactNode,
} from "react";
import { listen } from "@tauri-apps/api/event";
import { updateConfig, type Appearance, type Config, type Layout } from "../lib/config.ts";
import {
	clearNotifications,
	closePopover,
	getBrightness,
	setBrightness,
	setBluetooth,
	dismissNotification,
	launchApp,
	listApps,
	mediaSeek,
	newTerminal,
	openSettings,
	placePopover,
	quitApp,
	requestNotificationAccess,
	restartApp,
	setVolume,
	switchDesktop,
	switchPopover,
	toggleMute,
	wifiConnect,
	wifiDisconnect,
	wifiScan,
	type LaunchApp,
	type PopoverKind,
} from "../lib/ipc.ts";
import { themes } from "../lib/themes.ts";
import { formatTime, useMediaPosition, useWidgets, type Widgets } from "../lib/useWidgets.ts";
import Icon from "./Icon.tsx";
import { MediaControls } from "./bar/Media.tsx";
import { TrayButton } from "./bar/Tray.tsx";
import { Switcher, TaskView } from "./Switcher.tsx";

const GB = 1024 ** 3;

const widths: Record<string, number> = {
	launch: 340,
	song: 320,
	stats: 240,
	vol: 250,
	net: 270,
	ov: 210,
	bell: 340,
	switch: 620,
	taskview: 1000,
	bright: 250,
	bt: 280,
	battery: 260,
	clock: 260,
	chroma: 340,
	menu: 210,
	ctx: 200,
};

function MenuItem({ children, onClick, selected = false }: { children: ReactNode; onClick: () => void; selected?: boolean }) {
	return (
		<button className={`mi${selected ? " sel" : ""}`} onClick={onClick}>
			{children}
		</button>
	);
}

/* Bar menu and desktop menu */

function BarMenu() {
	return (
		<>
			<MenuItem onClick={() => switchPopover("chroma")}>Appearance</MenuItem>
			<MenuItem onClick={() => switchPopover("launch")}>Launcher</MenuItem>
			<MenuItem onClick={() => switchPopover("bell")}>Notifications</MenuItem>
			<MenuItem onClick={() => restartApp()}>Restart bar</MenuItem>
			<MenuItem onClick={() => quitApp()}>Quit Riftwalker</MenuItem>
		</>
	);
}

function DesktopMenu() {
	return (
		<>
			<MenuItem
				onClick={() => {
					closePopover();
					newTerminal();
				}}
			>
				New terminal
			</MenuItem>
			<MenuItem onClick={() => switchPopover("chroma")}>Appearance</MenuItem>
			<MenuItem onClick={() => switchPopover("launch")}>Launcher</MenuItem>
		</>
	);
}

/* Launcher */

function Launcher({ openId }: { openId: number }) {
	const [apps, setApps] = useState<LaunchApp[]>([]);
	const [query, setQuery] = useState("");
	const [index, setIndex] = useState(0);
	const input = useRef<HTMLInputElement>(null);
	const list = useRef<HTMLDivElement>(null);

	useEffect(() => {
		setQuery("");
		setIndex(0);
		input.current?.focus();
		listApps()
			.then(setApps)
			.catch((error) => console.error("list_apps failed:", error));
	}, [openId]);

	const needle = query.trim().toLowerCase();
	const results = (
		needle
			? apps
					.map((app) => {
						const name = app.name.toLowerCase();
						const rank = name.startsWith(needle)
							? 0
							: name.split(/\s+/).some((word) => word.startsWith(needle))
								? 1
								: name.includes(needle)
									? 2
									: -1;
						return { app, rank };
					})
					.filter(({ rank }) => rank >= 0)
					.sort((a, b) => a.rank - b.rank)
					.map(({ app }) => app)
			: apps
	).slice(0, 8);

	useEffect(() => {
		list.current?.querySelector(".sel")?.scrollIntoView({ block: "nearest" });
	}, [index]);

	const launch = (app: LaunchApp) => {
		closePopover();
		launchApp(app.id);
	};

	const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
		if (event.key === "ArrowDown") {
			setIndex((i) => Math.min(results.length - 1, i + 1));
			event.preventDefault();
		} else if (event.key === "ArrowUp") {
			setIndex((i) => Math.max(0, i - 1));
			event.preventDefault();
		} else if (event.key === "Enter" && results[index]) {
			launch(results[index]);
		}
	};

	return (
		<>
			<input
				ref={input}
				className="in"
				placeholder="Search apps"
				autoComplete="off"
				aria-label="Search apps"
				value={query}
				onChange={(event) => {
					setQuery(event.target.value);
					setIndex(0);
				}}
				onKeyDown={onKeyDown}
			/>
			<div ref={list}>
				{results.length === 0 ? (
					<div className="dim pad">{apps.length ? "No matches" : "Loading apps…"}</div>
				) : (
					results.map((app, i) => (
						<button
							key={app.id}
							className={`mi${i === index ? " sel" : ""}`}
							onMouseEnter={() => setIndex(i)}
							onClick={() => launch(app)}
						>
							{app.icon ? (
								<img className="app-icon" src={app.icon} alt="" />
							) : (
								<span className="badge">{app.name.charAt(0).toUpperCase()}</span>
							)}
							<span className="tt grow">{app.name}</span>
							<span className="dim tt">{app.detail}</span>
						</button>
					))
				)}
			</div>
		</>
	);
}

/* System stats */

function Stats({ stats }: { stats: Widgets["stats"] }) {
	if (!stats) return <div className="dim pad">Sampling…</div>;

	const used = stats.usedMemory / GB;
	const total = stats.totalMemory / GB;

	return (
		<>
			<h4>System</h4>
			<div className="row">
				<span>CPU</span>
				<span>{Math.round(stats.cpu)}%</span>
			</div>
			<div className="meter">
				<i style={{ width: `${Math.min(100, stats.cpu)}%` }} />
			</div>
			<div className="row">
				<span>Memory</span>
				<span>
					{used.toFixed(1)} / {total.toFixed(1)} GB
				</span>
			</div>
			<div className="meter">
				<i style={{ width: `${(used / total) * 100}%` }} />
			</div>
			<div className="row">
				<span>Top process</span>
				<span>{stats.topProcess ?? "idle"}</span>
			</div>
			<MenuItem onClick={() => openSettings("taskmgr")}>Task Manager</MenuItem>
		</>
	);
}

/* Media */

function Song({ media }: { media: Widgets["media"] }) {
	const position = useMediaPosition(media);
	const [drag, setDrag] = useState<number | null>(null);

	if (!media.available) {
		return <div className="dim pad">Nothing is playing</div>;
	}

	const commit = () => {
		if (drag !== null) mediaSeek(drag);
		setDrag(null);
	};

	return (
		<div className="player">
			{media.thumbnail && <img className="player-backdrop" src={media.thumbnail} alt="" />}
			<div className="pr">
				{media.thumbnail ? (
					<img className="big" src={media.thumbnail} alt="" />
				) : (
					<span className="badge big">
						<Icon name="note" size={26} />
					</span>
				)}
				<div className="min0">
					<b className="player-title">{media.title || "Unknown title"}</b>
					<div className="dim tt block">{media.artist || media.app}</div>
					{media.album && <div className="dim tt block tiny">{media.album}</div>}
					<div className="tiny dim">{media.playing ? "Playing" : "Paused"}{media.app ? ` · ${media.app}` : ""}</div>
				</div>
			</div>
			{media.duration > 0 && (
				<>
					<input
						type="range"
						min={0}
						max={Math.ceil(media.duration)}
						step={1}
						value={Math.round(drag ?? position)}
						style={{ "--fill": `${((drag ?? position) / media.duration) * 100}%` } as CSSProperties}
						disabled={!media.canSeek}
						aria-label="Seek"
						className="full"
						onChange={(event) => setDrag(Number(event.target.value))}
						onPointerUp={commit}
						onKeyUp={commit}
					/>
					<div className="row">
						<span>{formatTime(drag ?? position)}</span>
						<span>{formatTime(media.duration)}</span>
					</div>
				</>
			)}
			{media.duration === 0 && <div className="tiny dim center">This player doesn't report its position</div>}
			<div className="pc">
				<MediaControls media={media} big />
			</div>
		</div>
	);
}

/* Volume */

function Volume({ volume }: { volume: Widgets["volume"] }) {
	const [level, setLevel] = useState(volume.level);

	useEffect(() => setLevel(volume.level), [volume.level]);

	if (!volume.available) {
		return <div className="dim pad">No audio output device</div>;
	}

	return (
		<>
			<h4>Volume</h4>
			<div className="rw">
				<button className="b" aria-label={volume.muted ? "Unmute" : "Mute"} onClick={() => toggleMute()}>
					<Icon name={volume.muted ? "mute" : "vol"} />
				</button>
				<input
					type="range"
					min={0}
					max={100}
					value={level}
					style={{ "--fill": `${level}%` } as CSSProperties}
					aria-label="Volume"
					onChange={(event) => {
						const next = Number(event.target.value);
						setLevel(next);
						setVolume(next);
					}}
				/>
				<output>{volume.muted ? "muted" : `${level}%`}</output>
			</div>
			<MenuItem onClick={() => openSettings("sound")}>Sound settings</MenuItem>
		</>
	);
}

/* Brightness */

function Brightness({ openId }: { openId: number }) {
	const [level, setLevel] = useState<number | null | undefined>(undefined);

	useEffect(() => {
		setLevel(undefined);
		getBrightness()
			.then(setLevel)
			.catch(() => setLevel(null));
	}, [openId]);

	return (
		<>
			<h4>Brightness</h4>
			{level === undefined && <div className="dim pad">Reading…</div>}
			{level === null && <div className="dim pad">This display doesn't support brightness control</div>}
			{typeof level === "number" && (
				<div className="rw">
					<Icon name="sun" />
					<input
						type="range"
						min={0}
						max={100}
						value={level}
						style={{ "--fill": `${level}%` } as CSSProperties}
						aria-label="Brightness"
						onChange={(event) => setLevel(Number(event.target.value))}
						onPointerUp={() => setBrightness(level)}
						onKeyUp={() => setBrightness(level)}
					/>
					<output>{level}%</output>
				</div>
			)}
			<MenuItem onClick={() => openSettings("display")}>Display settings</MenuItem>
		</>
	);
}

/* Bluetooth */

function Bluetooth({ bluetooth }: { bluetooth: Widgets["bluetooth"] }) {
	if (!bluetooth.available) {
		return (
			<>
				<h4>Bluetooth</h4>
				<div className="dim pad">No Bluetooth adapter</div>
				<MenuItem onClick={() => openSettings("bluetooth")}>Bluetooth settings</MenuItem>
			</>
		);
	}

	return (
		<>
			<h4>
				Bluetooth
				<button
					className={`switch${bluetooth.on ? " on" : ""}`}
					role="switch"
					aria-checked={bluetooth.on}
					aria-label="Bluetooth"
					onClick={() => setBluetooth(!bluetooth.on)}
				>
					<i />
				</button>
			</h4>
			{!bluetooth.on ? (
				<div className="dim pad">Bluetooth is off</div>
			) : bluetooth.devices.length === 0 ? (
				<div className="dim pad">No paired devices</div>
			) : (
				<div className="scroll-list">
					{bluetooth.devices.map((device) => (
						<div key={device.name} className={`device${device.connected ? " connected" : ""}`}>
							<Icon name="bluetooth" />
							<span className="tt grow">{device.name}</span>
							<span className="device-state">{device.connected ? "Connected" : "Paired"}</span>
						</div>
					))}
				</div>
			)}
			<MenuItem onClick={() => openSettings("bluetooth")}>Bluetooth settings</MenuItem>
		</>
	);
}

/* Battery */

const formatDuration = (seconds: number) => {
	const h = Math.floor(seconds / 3600);
	const m = Math.round((seconds % 3600) / 60);
	return h ? `${h} h ${m} min` : `${m} min`;
};

function BatteryDetail({ power }: { power: Widgets["power"] }) {
	if (!power.hasBattery) return <div className="dim pad">No battery</div>;

	const status = power.charging
		? power.percent >= 100
			? "Fully charged"
			: "Charging"
		: power.secondsLeft
			? `${formatDuration(power.secondsLeft)} left`
			: "On battery";

	return (
		<>
			<h4>Battery</h4>
			<div className="battery-hero">
				<span className="battery-percent">{power.percent}%</span>
				<span className="dim">{status}</span>
			</div>
			<div className={`meter${power.percent <= 15 && !power.charging ? " low" : ""}`}>
				<i style={{ width: `${power.percent}%` }} />
			</div>
			<div className="row">
				<span>Power source</span>
				<span>{power.charging ? "Plugged in" : "Battery"}</span>
			</div>
			<div className="row">
				<span>Battery saver</span>
				<span>{power.saver ? "On" : "Off"}</span>
			</div>
			<MenuItem onClick={() => openSettings("power")}>Power settings</MenuItem>
		</>
	);
}

/* Network */

function Networks({ network, openId }: { network: Widgets["network"]; openId: number }) {
	const [message, setMessage] = useState<string | null>(null);

	useEffect(() => {
		setMessage(null);
		wifiScan();
	}, [openId]);

	const connect = (ssid: string) => {
		setMessage(`Connecting to ${ssid}…`);
		wifiConnect(ssid)
			.then((flyout) => {
				if (flyout) {
					closePopover();
				}
			})
			.catch((error) => setMessage(String(error)));
	};

	return (
		<>
			<h4>Network</h4>
			{network.connections.length === 0 ? (
				<div className="dim pad">Offline</div>
			) : (
				network.connections.map((connection) => (
					<div className="row pad" key={connection.name}>
						<span>{connection.name}</span>
						<span>Connected</span>
					</div>
				))
			)}
			{network.wifiAvailable && (
				<>
					<h4 className="sp-top">Wi-Fi</h4>
					{network.wifi.length === 0 && <div className="dim pad">Scanning…</div>}
					<div className="scroll-list">
						{network.wifi.map((wifi) => (
							<button
								key={wifi.ssid}
								className={`mi${wifi.connected ? " sel" : ""}`}
								title={wifi.known ? "Saved network" : "Opens Windows' network list to enter a password"}
								onClick={() => (wifi.connected ? wifiDisconnect() : connect(wifi.ssid))}
							>
								<Icon name="net" />
								<span className="tt grow">{wifi.ssid}</span>
								<span className="dim">
									{wifi.connected
										? "Connected"
										: `${wifi.signal}% · ${wifi.secured ? "Secured" : "Open"}`}
								</span>
							</button>
						))}
					</div>
				</>
			)}
			{message && <div className="dim pad">{message}</div>}
			<MenuItem onClick={() => openSettings("network")}>Network settings</MenuItem>
		</>
	);
}

/* Tray overflow */

function Overflow({ tray }: { tray: Widgets["tray"] }) {
	const hidden = tray.icons;
	if (hidden.length === 0) return <div className="dim pad">No tray icons</div>;

	return (
		<div className="grid">
			{hidden.map((icon) => (
				<div className="tray-row" key={icon.id}>
					<TrayButton icon={icon} className="mi" />
					<span className="tt dim">{icon.tooltip.split("\n")[0] || icon.process}</span>
				</div>
			))}
		</div>
	);
}

/* Notifications */

const timeAgo = (ms: number) => {
	const minutes = Math.round((Date.now() - ms) / 60000);
	if (minutes < 1) return "now";
	if (minutes < 60) return `${minutes}m`;
	const hours = Math.round(minutes / 60);
	return hours < 24 ? `${hours}h` : `${Math.round(hours / 24)}d`;
};

function Notifications({ notifications }: { notifications: Widgets["notifications"] }) {
	const { access, items, error } = notifications;

	return (
		<>
			<h4 className="spread">
				Notifications
				{items.length > 0 && (
					<button className="mi auto" onClick={() => clearNotifications()}>
						Clear all
					</button>
				)}
			</h4>
			{access === "allowed" &&
				(items.length === 0 ? (
					<div className="dim pad">Nothing new</div>
				) : (
					<div className="scroll-list">
						{items.map((item) => (
							<button
								key={item.id}
								className="mi note"
								title="Dismiss"
								onClick={() => dismissNotification(item.id)}
							>
								<div className="note-meta">
									<span>{item.app || "Windows"}</span>
									<span>{timeAgo(item.time)}</span>
								</div>
								{item.title && <div className="note-title">{item.title}</div>}
								{item.body.trim() && (
									<div className="note-body">{item.body.replace(/\n\s*\n/g, "\n").trim()}</div>
								)}
							</button>
						))}
					</div>
				))}
			{access === "denied" && (
				<>
					<div className="dim pad">Windows denied Riftwalker access to notifications.</div>
					<MenuItem onClick={() => openSettings("notification-access")}>Open privacy settings</MenuItem>
				</>
			)}
			{access === "unspecified" && (
				<MenuItem onClick={() => requestNotificationAccess()}>Allow notification access</MenuItem>
			)}
			{(access === "unavailable" || access === "") && (
				<div className="dim pad">Notifications unavailable{error ? `: ${error}` : ""}</div>
			)}
			{error && access === "allowed" && <div className="dim pad">{error}</div>}
		</>
	);
}

/* Calendar */

function Calendar({ openId }: { openId: number }) {
	const [offset, setOffset] = useState(0);
	useEffect(() => setOffset(0), [openId]);

	const today = new Date();
	const month = new Date(today.getFullYear(), today.getMonth() + offset, 1);
	const lead = (month.getDay() + 6) % 7;
	const days = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();

	return (
		<>
			<div className="dim center">
				{today.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric" })}
			</div>
			<h4 className="spread center-items">
				<button className="b" aria-label="Previous month" onClick={() => setOffset((o) => o - 1)}>
					‹
				</button>
				<button className="mi auto" onClick={() => setOffset(0)} title="Back to today">
					{month.toLocaleString(undefined, { month: "long", year: "numeric" })}
				</button>
				<button className="b" aria-label="Next month" onClick={() => setOffset((o) => o + 1)}>
					›
				</button>
			</h4>
			<div className="cal">
				{["M", "T", "W", "T", "F", "S", "S"].map((day, i) => (
					<span key={`h${i}`} className="h">
						{day}
					</span>
				))}
				{Array.from({ length: lead }, (_, i) => (
					<span key={`l${i}`} />
				))}
				{Array.from({ length: days }, (_, i) => (
					<span key={i} className={offset === 0 && i + 1 === today.getDate() ? "td" : ""}>
						{i + 1}
					</span>
				))}
			</div>
			<MenuItem onClick={() => openSettings("datetime")}>Date &amp; time settings</MenuItem>
		</>
	);
}

/* Chroma */

const layouts: { id: Layout; name: string }[] = [
	{ id: "docked", name: "Bar" },
	{ id: "frame", name: "Frame" },
];

const sliders: { key: keyof Appearance; label: string; min: number; max: number; unit: string }[] = [
	{ key: "borderWidth", label: "Border", min: 0, max: 6, unit: "px" },
	{ key: "borderRadius", label: "Radius", min: 0, max: 24, unit: "px" },
	{ key: "bgOpacity", label: "Opacity", min: 20, max: 100, unit: "%" },
];

function Chroma({ config }: { config: Config | null }) {
	const [appearance, setAppearance] = useState<Appearance | null>(config?.appearance ?? null);
	useEffect(() => setAppearance(config?.appearance ?? null), [config]);

	if (!config || !appearance) return <div className="dim pad">Loading…</div>;

	const [takeoverError, setTakeoverError] = useState<string | null>(null);

	const save = (patch: Parameters<typeof updateConfig>[0]) =>
		updateConfig(patch).catch((error) => console.error("update_config failed:", error));

	const setTakeover = (enabled: boolean) =>
		updateConfig({ takeOverWinTab: enabled })
			.then(() => setTakeoverError(null))
			.catch((error) => setTakeoverError(String(error)));

	return (
		<div className="chroma">
			<h4>Appearance</h4>

			<section>
				<div className="section-label">Layout</div>
				<div className="segmented" role="radiogroup" aria-label="Layout">
					{layouts.map((layout) => (
						<button
							key={layout.id}
							role="radio"
							aria-checked={config.layout === layout.id}
							className={config.layout === layout.id ? "on" : ""}
							onClick={() => save({ layout: layout.id })}
						>
							<span className={`layout-glyph glyph-${layout.id}`} />
							{layout.name}
						</button>
					))}
				</div>
			</section>

			<section>
				<div className="section-label">Theme</div>
				<div className="theme-cards">
					{themes.map((theme) => (
						<button
							key={theme.id}
							className={`theme-card${config.theme === theme.id ? " on" : ""}`}
							data-theme={theme.id}
							title={theme.description}
							onClick={() => save({ theme: theme.id })}
						>
							{/* Rendered in the theme's own tokens via data-theme. */}
							<span className="theme-preview">
								<i className="tp-bar">
									<b />
									<em />
									<em />
								</i>
							</span>
							<span className="theme-name">{theme.name}</span>
						</button>
					))}
				</div>
			</section>

			<section>
				<div className="section-label">Windows</div>
				<label className="check">
					<input
						type="checkbox"
						checked={config.takeOverWinTab}
						onChange={(event) => setTakeover(event.target.checked)}
					/>
					<span>
						Take over Win+Tab <span className="dim">(requires PowerToys)</span>
					</span>
				</label>
				{takeoverError && <div className="error tiny">{takeoverError}</div>}
			</section>

			<section>
				<div className="section-label">Shape</div>
				{sliders.map((slider) => {
					const value = appearance[slider.key];
					const fill = ((value - slider.min) / (slider.max - slider.min)) * 100;
					return (
						<label className="slider" key={slider.key}>
							<span className="slider-head">
								<span>{slider.label}</span>
								<output>
									{value}
									{slider.unit}
								</output>
							</span>
							<input
								type="range"
								min={slider.min}
								max={slider.max}
								value={value}
								style={{ "--fill": `${fill}%` } as CSSProperties}
								onChange={(event) => {
									const next = { ...appearance, [slider.key]: Number(event.target.value) };
									setAppearance(next);
									save({ appearance: next });
								}}
							/>
						</label>
					);
				})}
			</section>
		</div>
	);
}

function Content({ kind, widgets, config, openId }: { kind: PopoverKind; widgets: Widgets; config: Config | null; openId: number }) {
	switch (kind) {
		case "menu":
			return <BarMenu />;
		case "switch":
			return <Switcher openId={openId} />;
		case "taskview":
			return <TaskView openId={openId} />;
		case "ctx":
			return <DesktopMenu />;
		case "launch":
			return <Launcher openId={openId} />;
		case "stats":
			return <Stats stats={widgets.stats} />;
		case "song":
			return <Song media={widgets.media} />;
		case "vol":
			return <Volume volume={widgets.volume} />;
		case "net":
			return <Networks network={widgets.network} openId={openId} />;
		case "ov":
			return <Overflow tray={widgets.tray} />;
		case "bell":
			return <Notifications notifications={widgets.notifications} />;
		case "clock":
			return <Calendar openId={openId} />;
		case "bt":
			return <Bluetooth bluetooth={widgets.bluetooth} />;
		case "battery":
			return <BatteryDetail power={widgets.power} />;
		case "bright":
			return <Brightness openId={openId} />;
		case "chroma":
			return <Chroma config={config} />;
	}
	return null;
}

/** Root of the "popover" window: one popover at a time, sized to fit. */
function Popover({ config }: { config: Config | null }) {
	const widgets = useWidgets();
	const [open, setOpen] = useState<{ kind: PopoverKind; id: number } | null>(null);
	const root = useRef<HTMLDivElement>(null);

	useEffect(() => {
		const unlisten = listen<{ kind: PopoverKind }>("popover-open", (event) =>
			setOpen((current) => ({ kind: event.payload.kind, id: (current?.id ?? 0) + 1 })),
		);
		return () => {
			unlisten.then((fn) => fn());
		};
	}, []);

	// Size the window to the content on open and whenever it changes size.
	useLayoutEffect(() => {
		const element = root.current;
		if (!open || !element) return;

		const place = () => placePopover(element.offsetWidth, element.offsetHeight);
		place();

		const observer = new ResizeObserver(place);
		observer.observe(element);
		return () => observer.disconnect();
	}, [open]);

	useEffect(() => {
		const onKey = (event: globalThis.KeyboardEvent) => {
			if (event.key === "Escape") {
				closePopover();
				return;
			}

			const target = event.target as HTMLElement;
			const typing = target.tagName === "TEXTAREA" || (target.tagName === "INPUT" && (target as HTMLInputElement).type !== "range");
			if (typing) return;

			if (event.key === "/") {
				event.preventDefault();
				switchPopover("launch");
				return;
			}

			const digit = /^Digit([1-4])$/.exec(event.code);
			if (digit && !event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey) {
				closePopover();
				switchDesktop(Number(digit[1]) - 1).catch((error) => console.error("switch_desktop failed:", error));
			}
		};

		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, []);

	if (!open) return null;

	const base = open.kind.split(":")[0];

	return (
		<div ref={root} className="pop" style={{ width: widths[base] ?? 220 }} role="dialog" aria-label={base}>
			<Content kind={open.kind} widgets={widgets} config={config} openId={open.id} />
		</div>
	);
}

export default Popover;
