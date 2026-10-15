/** Riftwalker mark: a slim four-point star, like the ✦ it replaces. */
function Logo({ size = 16 }: { size?: number }) {
	return (
		<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" className="logo">
			<path d="M12 1.5c.7 5.6 4.9 9.8 10.5 10.5-5.6.7-9.8 4.9-10.5 10.5C11.3 16.9 7.1 12.7 1.5 12 7.1 11.3 11.3 7.1 12 1.5z" fill="currentColor" />
		</svg>
	);
}

export default Logo;
