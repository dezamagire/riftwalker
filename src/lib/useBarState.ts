import { useEffect, useRef, useState } from "react";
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
	const [stats, setStats] = useState<SysStats | null>(null);
	const predicted = useRef<{ active: number; until: number } | null>(null);

	useEffect(() => {
		getState()
			.then((state) => {
				setWorkspaces(state.workspaces);
				setWindows(state.windows);
			})
			.catch((error) => console.error("get_state failed:", error));

		const unlisteners = [
			listen<WorkspaceState>("workspace-state", (event) => {
				// While a predicted switch is in flight, the poll still reports
				// the old desktop; don't snap back until it confirms or times out.
				const held = predicted.current;
				if (held && Date.now() < held.until && event.payload.active !== held.active) {
					setWorkspaces({ ...event.payload, active: held.active });
					return;
				}
				predicted.current = null;
				setWorkspaces(event.payload);
			}),
			// The hotkey hook emits this as the key goes down, ahead of the poll.
			listen<number>("workspace-hotkey", (event) => {
				predicted.current = { active: event.payload, until: Date.now() + 1300 };
				setWorkspaces((current) => ({
					...current,
					active: event.payload,
				}));
			}),
			listen<AppWindow[]>("windows-changed", (event) =>
				setWindows(event.payload),
			),
			listen<SysStats>("sys-stats", (event) => setStats(event.payload)),
		];

		return () => {
			unlisteners.forEach((unlisten) => unlisten.then((fn) => fn()));
		};
	}, []);

	return { workspaces, windows, stats };
}
