import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useBarState } from "../lib/useBarState.ts";
import Clock from "./bar/Clock.tsx";
import SysStats from "./bar/SysStats.tsx";
import WindowList from "./bar/WindowList.tsx";
import Workspaces from "./bar/Workspaces.tsx";

const openThemePicker = async () => {
	const picker = await WebviewWindow.getByLabel("theme-picker");

	if (!picker) {
		console.error("theme-picker window was not found");
		return;
	}

	await picker.show();
	await picker.setFocus();
};

function Bar() {
	const { workspaces, windows, foregroundApp, stats } = useBarState();

	return (
		<div className="bar">
			<div className="bar-left">
				<div className="brand">
					<span className="rift-icon" onClick={openThemePicker}>
						✦
					</span>
					<span>RIFTWALKER</span>
				</div>

				<Workspaces workspaces={workspaces} windows={windows} />

				{workspaces.available && (
					<WindowList windows={windows} active={workspaces.active} />
				)}
			</div>

			<div className="bar-center">
				<span className="foreground-app">
					{foregroundApp || "Desktop"}
				</span>
			</div>

			<div className="bar-right">
				<SysStats stats={stats} />
				<Clock />
			</div>
		</div>
	);
}

export default Bar;
