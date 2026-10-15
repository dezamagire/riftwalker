const paths = {
	prev: <path d="M7 5v14M19 5L9 12l10 7V5z" />,
	next: <path d="M17 5v14M5 5l10 7-10 7V5z" />,
	play: <path d="M7 4l13 8-13 8V4z" />,
	pause: <path d="M7 4h4v16H7zM13 4h4v16h-4z" />,
	note: (
		<path d="M9 18V6l10-2v12M9 18a3 3 0 1 1-3-3 3 3 0 0 1 3 3zM19 16a3 3 0 1 1-3-3 3 3 0 0 1 3 3z" />
	),
	grid: <path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z" />,
	bell: <path d="M6 16v-5a6 6 0 0 1 12 0v5l2 2H4l2-2zM10 21h4" />,
	vol: <path d="M4 9v6h4l5 4V5L8 9H4zM16 9a4 4 0 0 1 0 6" />,
	mute: <path d="M4 9v6h4l5 4V5L8 9H4zM17 9l5 6M22 9l-5 6" />,
	net: (
		<>
			<path d="M2 9a14 14 0 0 1 20 0M5 12.5a9.5 9.5 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0" />
			<circle cx="12" cy="19" r="1" />
		</>
	),
	wired: <path d="M9 3h6v5H9zM12 8v5M5 13h14v4H5zM8 17v4M16 17v4" />,
	offline: <path d="M2 9a14 14 0 0 1 20 0M8.5 16a5 5 0 0 1 7 0M3 3l18 18" />,
	up: <path d="M6 15l6-6 6 6" />,
	x: <path d="M6 6l12 12M18 6L6 18" />,
	lock: <path d="M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3" />,
	bluetooth: <path d="M7 7l10 10-5 5V2l5 5L7 17" />,
	sun: (
		<>
			<circle cx="12" cy="12" r="4" />
			<path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
		</>
	),
	chevron: <path d="M6 9l6 6 6-6" />,
	bolt: <path d="M13 2L4 14h7l-1 8 9-12h-7l1-8z" />,
	branch: (
		<path d="M6 3v12M18 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM18 9a9 9 0 0 1-9 9" />
	),
};

export type IconName = keyof typeof paths;

function Icon({ name, filled = false, size = 14 }: { name: IconName; filled?: boolean; size?: number }) {
	return (
		<svg
			viewBox="0 0 24 24"
			width={size}
			height={size}
			fill={filled ? "currentColor" : "none"}
			stroke="currentColor"
			strokeWidth="1.7"
			strokeLinecap="round"
			strokeLinejoin="round"
			aria-hidden="true"
		>
			{paths[name]}
		</svg>
	);
}

export default Icon;
