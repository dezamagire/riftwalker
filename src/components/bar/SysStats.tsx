import type { SysStats as Stats } from "../../lib/ipc.ts";

const GB = 1024 ** 3;

/** Shows "–" until the first sample arrives (~2s after launch). */
function SysStats({ stats }: { stats: Stats | null }) {
	return (
		<>
			<span>{stats ? Math.round(stats.cpu) : "–"}% CPU</span>
			<span>{stats ? (stats.usedMemory / GB).toFixed(1) : "–"} GB RAM</span>
		</>
	);
}

export default SysStats;
