import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { getState, switchDesktop, type WorkspaceState } from "../lib/ipc.ts";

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
	const [workspaceCount, setWorkspaceCount] = useState(4);
	const [foregroundApp, setForegroundApp] = useState("");

	useEffect(() => {
		const applyWorkspaces = (workspaces: WorkspaceState) => {
			if (!workspaces.available) return;
			setActiveWorkspace(workspaces.active);
			setWorkspaceCount(workspaces.count);
		};

		getState()
			.then((state) => {
				applyWorkspaces(state.workspaces);
				setForegroundApp(state.foregroundApp);
			})
			.catch((error) => console.error("get_state failed:", error));

		const unlistenWorkspaceState = listen<WorkspaceState>(
			"workspace-state",
			(event) => applyWorkspaces(event.payload),
		);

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
			unlistenWorkspaceState.then((fn) => fn());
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
					{Array.from(
						{ length: workspaceCount },
						(_, index) => index + 1,
					).map((workspace) => (
						<button
							key={workspace}
							className={
								activeWorkspace === workspace ? "active" : ""
							}
							onClick={() =>
								switchDesktop(workspace - 1).catch((error) =>
									console.error("switch_desktop failed:", error),
								)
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
