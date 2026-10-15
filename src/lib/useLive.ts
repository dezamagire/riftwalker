import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

/** A widget's state: snapshot from `get`, then every `event` Rust emits. */
export function useLive<T>(get: () => Promise<T>, event: string, initial: T) {
	const [value, setValue] = useState<T>(initial);

	useEffect(() => {
		let live = false;

		get()
			.then((snapshot) => {
				if (!live) setValue(snapshot);
			})
			.catch((error) => console.error(`snapshot for ${event} failed:`, error));

		const unlisten = listen<T>(event, (message) => {
			live = true;
			setValue(message.payload);
		});

		return () => {
			unlisten.then((fn) => fn());
		};
	}, [get, event]);

	return value;
}
