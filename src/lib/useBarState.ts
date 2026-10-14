import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
	getState,
	type AppWindow,
	type SysStats,
	type WorkspaceState,
} from "./ipc.ts";

const initialWorkspaces: WorkspaceState = {
	available: false,
	active: 1,
	count: 4,
	error: null,
};

/** Live bar state: initial snapshot from get_state, then Rust events. */
export function useBarState() {
	const [workspaces, setWorkspaces] =
		useState<WorkspaceState>(initialWorkspaces);
	const [windows, setWindows] = useState<AppWindow[]>([]);
	const [foregroundApp, setForegroundApp] = useState("");
	const [stats, setStats] = useState<SysStats | null>(null);

	useEffect(() => {
		getState()
			.then((state) => {
				setWorkspaces(state.workspaces);
				setWindows(state.windows);
				setForegroundApp(state.foregroundApp);
			})
			.catch((error) => console.error("get_state failed:", error));

		const unlisteners = [
			listen<WorkspaceState>("workspace-state", (event) =>
				setWorkspaces(event.payload),
			),
			// The hotkey thread emits this right after switching, ahead of the
			// next poll.
			listen<number>("workspace-hotkey", (event) =>
				setWorkspaces((current) => ({
					...current,
					active: event.payload,
				})),
			),
			listen<AppWindow[]>("windows-changed", (event) =>
				setWindows(event.payload),
			),
			listen<string>("foreground-app", (event) =>
				setForegroundApp(event.payload),
			),
			listen<SysStats>("sys-stats", (event) => setStats(event.payload)),
		];

		return () => {
			unlisteners.forEach((unlisten) => unlisten.then((fn) => fn()));
		};
	}, []);

	return { workspaces, windows, foregroundApp, stats };
}
