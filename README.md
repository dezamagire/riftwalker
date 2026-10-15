# Riftwalker

> A minimal Windows workspace bar inspired by Waybar and Noctalia.

Riftwalker is a lightweight desktop bar for Windows built around **Windows Virtual Desktops**. It provides workspace switching, system information, media, tray and appearance customization in a compact interface designed to stay out of the way.

The goal is simple: bring some of the workflow and visual language of Linux desktop bars to Windows without trying to turn Windows into a fake tiling window manager.

## Screenshots

> Screenshots coming soon.

## Features

* **Virtual desktop workspaces**

  * Switch between Windows Virtual Desktops
  * Workspace indicators showing active, occupied and urgent desktops
  * `Win + 1` through `Win + 4` to switch, `Win + Shift + 1–4` to move the focused window
  * Animated switches, including `Ctrl + Win + ←/→`

* **Windows and apps**

  * Per-desktop window chips with real app icons; click to focus
  * Launcher (`Win + /`) listing everything in Start's "All apps", with search and keyboard navigation

* **System status**

  * Clock with a month calendar
  * CPU and RAM with the top process
  * Volume and mute, Wi-Fi networks, Bluetooth, brightness (laptop panels), battery
  * Windows notifications, with clear-all
  * Now playing from any app using Windows media controls (Spotify, browsers…), with play/pause, skip and seek
  * System tray icons, hosted alongside Explorer's tray, behind a chevron

* **Theme system**

  * Built-in Void theme and 9 more
  * Live theme switching from the Chroma popover
  * **Bar** or **Frame** layout (a thin border around the whole screen, so windows sit inside Riftwalker)
  * Adjustable border width, border radius and background opacity

* **System integration**

  * Windows AppBar integration (reserves screen space)
  * Kept out of the taskbar and Alt+Tab, visible on every desktop
  * Bar menu on empty bar space, Riftwalker menu on right-clicking the desktop
  * Windows-native virtual desktop APIs

## Configuration

`%APPDATA%\dev.riftwalker.app\config.json`, reloaded when saved. Theme, layout and appearance are also changed from the Chroma popover.

```json
{
  "theme": "void",
  "layout": "docked",
  "appearance": { "borderWidth": 1, "borderRadius": 8, "bgOpacity": 100 },
  "workspaceNames": [],
  "terminal": "wt.exe",
  "systray": true
}
```

## Planned

Riftwalker is still in active development. Planned features include:

* More themes
* Custom theme configuration
* Improved multi-monitor support
* Configurable keyboard shortcuts
* Installer and release builds

The feature list will probably change. This is software development, after all. Requirements have a fascinating habit of appearing after the code does.

## Tech Stack

* **Tauri 2**
* **Rust**
* **TypeScript**
* **React**
* **Vite**
* **Bun**
* **Windows API**

Tauri provides the desktop shell and native system integration while React handles the interface. Rust is used for Windows-specific functionality such as virtual desktop management, keyboard and mouse hooks, AppBar registration, audio, media sessions, networking, notifications and the system tray. Tauri is designed around using a system webview rather than bundling a separate browser engine with the application.

## Development

### Requirements

Riftwalker currently targets **Windows 11** (virtual desktop support uses undocumented interfaces matched to 24H2).

You will need:

* Windows 11
* Rust with the MSVC toolchain
* Bun
* Tauri CLI
* Microsoft C++ Build Tools
* WebView2

Tauri's Windows development environment requires Microsoft C++ Build Tools and WebView2.

### Clone

```powershell
git clone https://github.com/dezamagire/riftwalker.git
cd riftwalker
```

### Install dependencies

```powershell
bun install
```

### Run in development

```powershell
bun tauri dev
```

### Build

```powershell
bun tauri build
```

Tauri can produce Windows installers such as `.msi` and NSIS setup executables through its bundling system.

## Project Structure

```text
riftwalker/
├── src/
│   ├── components/      bar, popover and frame views
│   ├── lib/             IPC, config and live-state hooks
│   ├── styles/          tokens, themes, bar and widget styles
│   ├── App.tsx
│   └── index.css
│
├── src-tauri/
│   ├── src/
│   │   ├── appbar.rs    screen reservation
│   │   ├── desktops.rs  virtual desktop COM interfaces
│   │   ├── hotkeys.rs   keyboard shortcuts
│   │   ├── popover.rs   popover window placement
│   │   ├── tray.rs      system tray host
│   │   ├── media.rs, audio.rs, network.rs, notifications.rs, power.rs, …
│   │   └── lib.rs
│   ├── capabilities/
│   └── tauri.conf.json
│
├── package.json
├── bun.lock
└── README.md
```

## Design

Riftwalker intentionally follows a restrained visual direction:

* dark interfaces
* minimal ornamentation
* monochrome foundations
* selective green and purple accents
* compact typography
* technical rather than "gamer" aesthetics

The interface is inspired by tools such as **Waybar** and **Noctalia**, but Riftwalker is built specifically around the Windows desktop environment.

## Status

**Early development**

The bar, its widgets and Windows Virtual Desktop integration are functional. The project is currently focused on polish, customization and multi-monitor support before a first public release.

Expect rough edges. There are currently several of them. They are being domesticated.

## License

License information will be added before the first public release.
