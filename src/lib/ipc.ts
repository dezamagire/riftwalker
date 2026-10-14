import { invoke } from "@tauri-apps/api/core";

export type WorkspaceState = {
	available: boolean;
	/** 1-based index of the current virtual desktop. */
	active: number;
	count: number;
	error: string | null;
};

export type AppWindow = {
	hwnd: number;
	title: string;
	app: string;
	/** 1-based desktop; 0 = on all desktops or unknown. */
	workspace: number;
	focused: boolean;
};

export type SysStats = {
	cpu: number;
	usedMemory: number;
	totalMemory: number;
	topProcess: string | null;
};

export type BarState = {
	workspaces: WorkspaceState;
	windows: AppWindow[];
	foregroundApp: string;
};

export const getState = () => invoke<BarState>("get_state");

/** `index` is 0-based. */
export const switchDesktop = (index: number) =>
	invoke<void>("switch_desktop", { index });

export const focusWindow = (hwnd: number) =>
	invoke<void>("focus_window", { hwnd });

export const quitApp = () => invoke<void>("quit_app");

export const restartApp = () => invoke<void>("restart_app");
