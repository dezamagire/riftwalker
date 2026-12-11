import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import {
	closePopover,
	focusWindow,
	getState,
	getSwitcher,
	switchDesktop,
	type AppWindow,
	type BarState,
	type SwitcherState,
} from "../lib/ipc.ts";
import { shortTitle } from "./bar/WindowList.tsx";

const Badge = ({ win }: { win: AppWindow }) =>
	win.icon ? (
		<img className="app-icon" src={win.icon} alt="" />
	) : (
		<span className="badge">{(win.app || win.title).charAt(0).toUpperCase()}</span>
	);

/** Alt+Tab: the list of windows, with the selection moved by the hook. */
export function Switcher({ openId }: { openId: number }) {
	const [state, setState] = useState<SwitcherState | null>(null);
	const selected = useRef<HTMLDivElement>(null);

	useEffect(() => {
		getSwitcher()
			.then(setState)
			.catch((error) => console.error("get_switcher failed:", error));

		const unlisten = listen<number>("switcher-index", (event) =>
			setState((current) => (current ? { ...current, index: event.payload } : current)),
		);
		return () => {
			unlisten.then((fn) => fn());
		};
	}, [openId]);

	useEffect(() => {
		selected.current?.scrollIntoView({ block: "nearest" });
	}, [state?.index]);

	if (!state) return <div className="dim pad">Switching…</div>;

	return (
		<div className="switcher" role="listbox" aria-label="Windows">
			{state.items.map((win, i) => (
				<div
					key={win.hwnd}
					ref={i === state.index ? selected : undefined}
					role="option"
					aria-selected={i === state.index}
					className={`switch-row${i === state.index ? " sel" : ""}`}
				>
					<Badge win={win} />
					<span className="tt grow">{win.title}</span>
					<span className="dim tt switch-app">{win.app}</span>
				</div>
			))}
			<div className="dim tiny center">Tab to choose · release Alt to switch · Esc to cancel</div>
		</div>
	);
}

/** Win+Tab: every desktop as a column of its windows. */
export function TaskView({ openId }: { openId: number }) {
	const [state, setState] = useState<BarState | null>(null);
	/** Column highlighted by Tab / Shift+Tab (0-based). */
	const [column, setColumn] = useState(0);

	useEffect(() => {
		getState()
			.then((snapshot) => {
				setState(snapshot);
				setColumn(snapshot.workspaces.active - 1);
			})
			.catch((error) => console.error("get_state failed:", error));

		const unlisten = listen<number>("taskview-column", (event) => setColumn(event.payload));
		return () => {
			unlisten.then((fn) => fn());
		};
	}, [openId]);

	if (!state) return <div className="dim pad">Loading…</div>;

	const { count, active } = state.workspaces;
	const columns = Array.from({ length: Math.max(count, 1) }, (_, i) => i + 1);

	// Close first: hiding the popover hands focus to the next window, which
	// would undo a focus request made before it.
	const choose = (action: () => Promise<void>) => closePopover().then(action);

	return (
		<div className="taskview">
			{columns.map((ws) => {
				// Windows pinned to all desktops (workspace 0) live in the active column.
				const windows = state.windows.filter(
					(win) => win.workspace === ws || (win.workspace === 0 && ws === active),
				);
				return (
					<div
						key={ws}
						className={`tv-col${ws === active ? " on" : ""}${ws - 1 === column ? " focus" : ""}`}
					>
						<button
							className="tv-head"
							onClick={() => choose(() => switchDesktop(ws - 1))}
							aria-label={`Desktop ${ws}`}
						>
							<span>Desktop {ws}</span>
							<span className="dim">{windows.length}</span>
						</button>
						{windows.map((win) => (
							<button
								key={win.hwnd}
								className={`tv-win${win.focused ? " sel" : ""}`}
								title={`${win.title}\n${win.app}`}
								onClick={() => choose(() => focusWindow(win.hwnd))}
							>
								<Badge win={win} />
								<span className="tt">{shortTitle(win.title)}</span>
							</button>
						))}
						{windows.length === 0 && <div className="dim tiny tv-empty">No windows</div>}
					</div>
				);
			})}
		</div>
	);
}
