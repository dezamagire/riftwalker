import { useEffect } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { applyConfig, useConfig } from "./lib/config.ts";
import Bar from "./components/Bar.tsx";
import Frame from "./components/Frame.tsx";
import Popover from "./components/Popover.tsx";

function App() {
	const label = getCurrentWebviewWindow().label;
	const config = useConfig();

	useEffect(() => {
		if (config) applyConfig(config);
	}, [config]);

	if (label === "frame") {
		return <Frame />;
	}

	if (label === "popover") {
		return <Popover config={config} />;
	}

	return (
		<main className="app">
			<Bar config={config} />
		</main>
	);
}

export default App;
