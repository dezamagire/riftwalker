import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import Bar from "./components/Bar.tsx";
import ThemePicker from "./components/ThemePicker.tsx";

function App() {
	const isThemePicker = getCurrentWebviewWindow().label === "theme-picker";

	useEffect(() => {
		const unlistenAppearance = listen<{
			borderWidth: number;
			borderRadius: number;
			bgOpacity: number;
		}>("appearance-change", (event) => {
			const style = document.documentElement.style;
			style.setProperty("--border-width", `${event.payload.borderWidth}px`);
			style.setProperty(
				"--border-radius",
				`${event.payload.borderRadius}px`,
			);
			style.setProperty("--bg-opacity", `${event.payload.bgOpacity}%`);
		});

		if (isThemePicker) {
			return () => {
				unlistenAppearance.then((fn) => fn());
			};
		}

		const unlistenTheme = listen<string>("theme-change", (event) => {
			document.documentElement.dataset.theme =
				event.payload === "void" ? "" : event.payload;
		});

		return () => {
			unlistenTheme.then((fn) => fn());
			unlistenAppearance.then((fn) => fn());
		};
	}, [isThemePicker]);

	if (isThemePicker) {
		return <ThemePicker />;
	}

	return (
		<main className="app">
			<Bar />
		</main>
	);
}

export default App;
