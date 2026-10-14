import { invoke } from "@tauri-apps/api/core";

export type WorkspaceState = {
	available: boolean;
	/** 1-based index of the current virtual desktop. */
	active: number;
	count: number;
	error: string | null;
};

export type BarState = {
	workspaces: WorkspaceState;
	foregroundApp: string;
};

export const getState = () => invoke<BarState>("get_state");

/** `index` is 0-based. */
export const switchDesktop = (index: number) =>
	invoke<void>("switch_desktop", { index });

export const quitApp = () => invoke<void>("quit_app");

export const restartApp = () => invoke<void>("restart_app");
