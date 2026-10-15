import { trayClick, type TrayIcon, type TrayState } from "../../lib/ipc.ts";
import Icon from "../Icon.tsx";
import { popoverButton } from "../../lib/popover.ts";

export function TrayButton({ icon, className = "b" }: { icon: TrayIcon; className?: string }) {
	return (
		<button
			className={className}
			title={icon.tooltip || icon.process}
			aria-label={icon.tooltip || icon.process}
			onClick={() => trayClick(icon.id, "left")}
			onDoubleClick={() => trayClick(icon.id, "double")}
			onContextMenu={(event) => {
				event.preventDefault();
				event.stopPropagation();
				trayClick(icon.id, "right");
			}}
		>
			{icon.image ? (
				<img className="tray-img" src={icon.image} alt="" />
			) : (
				<span className="badge">{(icon.process || "?").charAt(0).toUpperCase()}</span>
			)}
		</button>
	);
}

/** App tray icons live behind a chevron; system status has its own icons. */
function Tray({ tray }: { tray: TrayState }) {
	if (!tray.available || tray.icons.length === 0) return null;

	return (
		<button
			className="b"
			data-popover="ov"
			aria-label={`${tray.icons.length} tray icons`}
			title={`${tray.icons.length} tray icons`}
			onClick={popoverButton("ov")}
		>
			<Icon name="chevron" />
		</button>
	);
}

export default Tray;
