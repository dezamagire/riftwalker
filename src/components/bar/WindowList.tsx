import { focusWindow, type AppWindow } from "../../lib/ipc.ts";

type Props = {
	windows: AppWindow[];
	active: number;
};

/** Windows on the current workspace (plus ones pinned to all workspaces). */
function WindowList({ windows, active }: Props) {
	const visible = windows.filter(
		(win) => win.workspace === active || win.workspace === 0,
	);

	if (visible.length === 0) return null;

	return (
		<div className="window-list">
			{visible.map((win) => (
				<button
					key={win.hwnd}
					className={`window-chip${win.focused ? " active" : ""}`}
					title={`${win.app} — ${win.title}`}
					onClick={() =>
						focusWindow(win.hwnd).catch((error) =>
							console.error("focus_window failed:", error),
						)
					}
				>
					<span className="badge">
						{(win.app || win.title).charAt(0).toUpperCase()}
					</span>
					<span className="window-title">{win.title}</span>
				</button>
			))}
		</div>
	);
}

export default WindowList;
