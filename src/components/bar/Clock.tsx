import { useEffect, useState } from "react";

const format = (date: Date) =>
	date.toLocaleTimeString([], {
		hour: "2-digit",
		minute: "2-digit",
		hour12: false,
	});

function Clock() {
	const [time, setTime] = useState(() => format(new Date()));

	useEffect(() => {
		// React skips the re-render when the string is unchanged.
		const timer = setInterval(() => setTime(format(new Date())), 1000);
		return () => clearInterval(timer);
	}, []);

	return <span className="clock">{time}</span>;
}

export default Clock;
