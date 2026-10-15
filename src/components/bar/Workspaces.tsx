import { useRef, type WheelEvent } from "react";
import { switchDesktop, type AppWindow, type WorkspaceState } from "../../lib/ipc.ts";

const WHEEL_COOLDOWN_MS = 200;

const switchTo = (workspace: number) =>
	switchDesktop(workspace - 1).catch((error) =>
		console.error("switch_desktop failed:", error),
	);

type Props = {
	workspaces: WorkspaceState;
	windows: AppWindow[];
	/** Optional labels from the config, by position. */
	names?: string[];
};

function Workspaces({ workspaces, windows, names = [] }: Props) {
	const lastWheel = useRef(0);
	const { active, count } = workspaces;

	const onWheel = (event: WheelEvent) => {
		if (event.deltaY === 0 || count < 2) return;

		const now = Date.now();
		if (now - lastWheel.current < WHEEL_COOLDOWN_MS) return;
		lastWheel.current = now;

		const step = event.deltaY > 0 ? 1 : -1;
		switchTo(((active - 1 + step + count) % count) + 1);
	};

	// `error` is only set once a connection attempt has actually failed.
	if (!workspaces.available && workspaces.error) {
		return (
			<span className="workspaces-unavailable" title={workspaces.error}>
				workspaces unavailable on this Windows build
			</span>
		);
	}

	return (
		<nav className="workspaces" onWheel={onWheel}>
			{/* Slides between pips on every switch (Win+1–4, clicks, wheel). */}
			<span
				className="ws-indicator"
				style={{ transform: `translateX(calc(${active - 1} * var(--pip-step)))` }}
			/>
			{Array.from({ length: count }, (_, index) => index + 1).map(
				(workspace) => {
					const here = windows.filter(
						(win) => win.workspace === workspace,
					);
					const occupied = here.length > 0;
					const urgent = here.some((win) => win.urgent);

					return (
						<button
							key={workspace}
							className={
								workspace === active
									? "active"
									: urgent
										? "urgent"
										: occupied
											? "occupied"
											: ""
							}
							aria-label={`Workspace ${workspace}`}
							onClick={() => switchTo(workspace)}
						>
							{names[workspace - 1] || workspace}
						</button>
					);
				},
			)}
		</nav>
	);
}

export default Workspaces;
