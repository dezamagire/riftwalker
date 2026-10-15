import type { PowerState } from "../../lib/ipc.ts";

/** Battery outline with a fill proportional to charge. */
function Battery({ power }: { power: PowerState }) {
	const width = Math.max(1.5, (power.percent / 100) * 14);
	const low = power.percent <= 15 && !power.charging;

	return (
		<svg viewBox="0 0 24 24" width={16} height={16} aria-hidden="true">
			<rect x="2" y="7" width="18" height="10" rx="2.5" fill="none" stroke="currentColor" strokeWidth="1.7" />
			<path d="M22 10.5v3" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
			<rect x="4" y="9" width={width} height="6" rx="1" fill={low ? "var(--color-error)" : "currentColor"} />
			{power.charging && (
				<path d="M12.5 8.5l-3 4h3l-1 3 3-4h-3z" fill="var(--color-bg)" stroke="var(--color-bg)" strokeWidth="0.6" />
			)}
		</svg>
	);
}

export default Battery;
