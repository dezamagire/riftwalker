import { useEffect, type MouseEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import type { Config } from "../lib/config.ts";
import { openPopover, setVolume } from "../lib/ipc.ts";
import { popoverButton } from "../lib/popover.ts";
import { useBarState } from "../lib/useBarState.ts";
import { useWidgets } from "../lib/useWidgets.ts";
import Icon from "./Icon.tsx";
import Logo from "./Logo.tsx";
import Battery from "./bar/Battery.tsx";
import Clock from "./bar/Clock.tsx";
import Media from "./bar/Media.tsx";
import SysStats from "./bar/SysStats.tsx";
import Tray from "./bar/Tray.tsx";
import WindowList from "./bar/WindowList.tsx";
import Workspaces from "./bar/Workspaces.tsx";

/** Clicks on empty bar space (not on a widget) open the Riftwalker menu. */
const openMenuOnBackground = (event: MouseEvent<HTMLElement>) => {
	if ((event.target as HTMLElement).closest("button, input, a")) return;
	event.preventDefault();
	openPopover("menu", event.target as Element);
};

function Bar({ config }: { config: Config | null }) {
	const { workspaces, windows } = useBarState();
	const widgets = useWidgets();
	const { volume, network, notifications, power } = widgets;

	useEffect(() => {
		// Win+/ from the keyboard hook.
		const unlisten = listen<string>("shortcut", (event) => {
			if (event.payload === "launcher") {
				openPopover("launch", document.querySelector('[data-popover="launch"]'));
			}
		});
		return () => {
			unlisten.then((fn) => fn());
		};
	}, []);

	const online = network.connections.length > 0;
	const wired = network.connections.some((c) => c.kind === "ethernet");

	const launcher = (
		<button
			className="b logo-button"
			data-popover="launch"
			aria-label="Launcher"
			title="Launcher (Win+/) · click empty bar space for the menu"
			onClick={popoverButton("launch")}
		>
			<Logo />
		</button>
	);

	const workspacePips = (
		<Workspaces workspaces={workspaces} windows={windows} names={config?.workspaceNames ?? []} />
	);

	return (
		<div
			className="bar"
			onClick={openMenuOnBackground}
			onContextMenu={(event) => {
				event.preventDefault();
				openPopover("menu", event.target as Element);
			}}
		>
			<div className="bar-left">
				{launcher}
				{workspacePips}

				{workspaces.available && <WindowList windows={windows} active={workspaces.active} />}
			</div>

			<div className="bar-center">
				<button className="b clock" data-popover="clock" onClick={popoverButton("clock")}>
					<Clock />
				</button>
			</div>

			<div className="bar-right">
				<Media media={widgets.media} />

				<Tray tray={widgets.tray} />

				<span className="g sys">
					<button className="b" data-popover="bt" aria-label="Bluetooth" title="Bluetooth" onClick={popoverButton("bt")}>
						<Icon name="bluetooth" />
					</button>

					<button className="b" data-popover="bright" aria-label="Brightness" title="Brightness" onClick={popoverButton("bright")}>
						<Icon name="sun" />
					</button>

					<button
						className="b"
						data-popover="net"
						aria-label="Network"
						title={network.connections.map((c) => c.name).join(", ") || "Offline"}
						onClick={popoverButton("net")}
					>
						<Icon name={!online ? "offline" : wired ? "wired" : "net"} />
					</button>

					<button
						className="b"
						data-popover="vol"
						aria-label={volume.available ? `Volume ${volume.level}%` : "Volume"}
						title={volume.available ? (volume.muted ? "Muted" : `${volume.level}%`) : "No audio device"}
						onClick={popoverButton("vol")}
						onWheel={(event) => {
							if (!volume.available) return;
							const step = event.deltaY < 0 ? 2 : -2;
							setVolume(Math.max(0, Math.min(100, volume.level + step)));
						}}
					>
						<Icon name={volume.muted || !volume.available ? "mute" : "vol"} />
					</button>

					{power.hasBattery && (
						<button
							className="b"
							aria-label={`Battery ${power.percent}%`}
							title={`${power.percent}%${power.charging ? " · charging" : ""}`}
							data-popover="battery"
							onClick={popoverButton("battery")}
						>
							<Battery power={power} />
						</button>
					)}

					<button className="b" data-popover="bell" aria-label="Notifications" onClick={popoverButton("bell")}>
						<Icon name="bell" />
						{notifications.items.length > 0 && <i className="dot" />}
					</button>
				</span>

				<button className="b dim stats" data-popover="stats" onClick={popoverButton("stats")}>
					<SysStats stats={widgets.stats} />
				</button>
			</div>
		</div>
	);
}

export default Bar;
