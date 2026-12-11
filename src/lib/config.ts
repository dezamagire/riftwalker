import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Appearance = {
	borderWidth: number;
	borderRadius: number;
	bgOpacity: number;
};

export type Layout = "docked" | "frame";

export type Config = {
	theme: string;
	layout: Layout;
	appearance: Appearance;
	workspaceNames: string[];
	terminal: string;
	systray: boolean;
	takeOverWinTab: boolean;
};

export const getConfig = () => invoke<Config>("get_config");

/** Rust persists the change and broadcasts "config-changed". */
export const updateConfig = (patch: {
	theme?: string;
	layout?: Layout;
	takeOverWinTab?: boolean;
	appearance?: Appearance;
}) => invoke<Config>("update_config", { patch });

/** Applies theme + appearance tokens to this window's document. */
export function applyConfig(config: Config) {
	const root = document.documentElement;
	root.dataset.theme = config.theme === "void" ? "" : config.theme;
	root.dataset.layout = config.layout ?? "docked";
	root.style.setProperty("--border-width", `${config.appearance.borderWidth}px`);
	root.style.setProperty(
		"--border-radius",
		`${config.appearance.borderRadius}px`,
	);
	root.style.setProperty("--bg-opacity", `${config.appearance.bgOpacity}%`);
}

/** Current config, kept in sync with "config-changed". */
export function useConfig() {
	const [config, setConfig] = useState<Config | null>(null);

	useEffect(() => {
		getConfig()
			.then(setConfig)
			.catch((error) => console.error("get_config failed:", error));

		const unlisten = listen<Config>("config-changed", (event) =>
			setConfig(event.payload),
		);

		return () => {
			unlisten.then((fn) => fn());
		};
	}, []);

	return config;
}
