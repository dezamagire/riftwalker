import { useRef } from "react";
import { focusWindow, type AppWindow } from "../../lib/ipc.ts";

/** "App.tsx (8ni9f1) - riftwalker - VSCodium" -> "VSCodium": Windows titles
 * end with the app name, which is the brief part. Full title on hover. */
export const shortTitle = (title: string) => {
	const last = title.split(/\s+[-–—|]\s+/).pop()?.trim();
	return last && last.length >= 2 ? last : title;
};

/** Windows on the current workspace (plus ones pinned to all workspaces). */
function WindowList({ windows, active }: { windows: AppWindow[]; active: number }) {
	const visible = windows.filter(
		(win) => win.workspace === active || win.workspace === 0,
	);

	// Chips slide in from the side of the workspace being switched to.
	const previous = useRef(active);
	const direction = useRef("");
	if (previous.current !== active) {
		direction.current = active > previous.current ? "from-right" : "from-left";
		previous.current = active;
	}

	if (visible.length === 0) return null;

	return (
		<div className={`window-list ${direction.current}`} key={active}>
			{visible.map((win) => (
				<button
					key={win.hwnd}
					className={`window-chip${win.focused ? " active" : ""}${win.urgent ? " urgent" : ""}`}
					title={win.app ? `${win.title}\n${win.app}` : win.title}
					onClick={() =>
						focusWindow(win.hwnd).catch((error) =>
							console.error("focus_window failed:", error),
						)
					}
				>
					{win.icon ? (
						<img className="window-icon" src={win.icon} alt="" />
					) : (
						<span className="badge">
							{(win.app || win.title).charAt(0).toUpperCase()}
						</span>
					)}
					<span className="window-title">{shortTitle(win.title)}</span>
				</button>
			))}
		</div>
	);
}

export default WindowList;
