import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";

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
	const [activeWorkspace, setActiveWorkspace] = useState(1);
	const [foregroundApp, setForegroundApp] = useState("");

	useEffect(() => {
		const unlistenForegroundApp = listen<string>(
			"foreground-app",
			(event) => {
				setForegroundApp(event.payload);
			},
		);

		const unlistenWorkspace = listen<number>(
			"workspace-hotkey",
			(event) => {
				setActiveWorkspace(event.payload);
			},
		);

		return () => {
			unlistenWorkspace.then((fn) => fn());
			unlistenForegroundApp.then((fn) => fn());
		};
	}, []);

	return (
		<div className="bar">
			<div className="bar-left">
				<div className="brand">
					<span className="rift-icon" onClick={openThemePicker}>
						✦
					</span>
					<span>RIFTWALKER</span>
				</div>

				<nav className="workspaces">
					{[1, 2, 3, 4].map((workspace) => (
						<button
							key={workspace}
							className={
								activeWorkspace === workspace ? "active" : ""
							}
						>
							{workspace}
						</button>
					))}
				</nav>
			</div>

			<div className="bar-center">
				<span className="foreground-app">
					{foregroundApp || "Desktop"}
				</span>
			</div>

			<div className="bar-right">
				<span>12% CPU</span>
				<span>7.4 GB RAM</span>
				<span>21:37</span>
			</div>
		</div>
	);
}

export default Bar;
