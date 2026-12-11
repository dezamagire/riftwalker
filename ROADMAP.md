# Riftwalker roadmap: from bar to full Windows shell

Status today: a bar that runs next to Explorer. Explorer still owns the taskbar, Start, the real tray, toast pop-ups and the desktop.

Phases are ordered by dependency. Each lists the approach, the main risk and a rough size (S = a day, M = a few days, L = a week or more).

## Phase 1: own the taskbar area (M)

1. **Hide Explorer's taskbar.** Set the taskbar appbar to auto-hide through `SHAppBarMessage(ABM_SETSTATE)` and hide `Shell_TrayWnd` / `Shell_SecondaryTrayWnd`. Restore on exit so a crash never leaves the user without a taskbar.
   Risk: Explorer re-shows it on some events; poll or hook `TaskbarCreated`.
2. **Sole tray host.** Today `tray.rs` forwards every message to Explorer. Stop forwarding once the taskbar is hidden, and handle `NIM_*` fully (balloon info, versions 3/4, `NIN_POPUPOPEN` hover tooltips, `NIF_REALTIME`).
   Risk: Explorer's own icons (volume, network, battery) disappear when it stops hosting them, which is fine since Riftwalker has widgets for those.
3. **Shell hook duties.** Extend `shellhook.rs` to track taskbar progress (`ITaskbarList3`), overlay icons and flashing per window, and show them on chips.
4. **Minimise/restore targets** so animations fly to the chips (`HSHELL_GETMINRECT`).

## Phase 3: launcher and session (M)

1. **Search beyond apps:** files (Windows Search via OLE DB / `ISearchQueryHelper`), settings pages (`ms-settings:` list), calculator, web fallback.
2. **Pinned and recent:** pins stored in config; recents from `shell:recent` and launch history.
3. **Power menu:** shut down, restart, sleep, hibernate, sign out, lock (`ExitWindowsEx`, `SetSuspendState`, `LockWorkStation`), with confirmation.
4. **User switcher / account info** in the bar menu.

## Phase 4: notifications and quick settings (L)

1. **Own toasts.** `UserNotificationListener` already reads them. Draw Riftwalker pop-ups, then suppress Windows' own (needs Focus Assist / Do Not Disturb set programmatically; there is no clean public API, so evaluate before committing).
2. **Do not disturb, grouping by app, action buttons.** Actions need `UserNotification` activation, which is not exposed; likely limited to dismiss and open app.
3. **Quick toggles:** airplane mode (Radios API, already used for Bluetooth), night light (registry blob, undocumented), hotspot (`NetworkOperatorTetheringManager`), power mode (`PowerSetActiveOverlayScheme`).
4. **Cast / project / VPN** shortcuts through `ms-settings:` and `ms-actioncenter:`.

## Phase 5: desktop (M)

1. **Wallpaper control:** `IDesktopWallpaper` (set, per-monitor, slideshow). Optional per-workspace wallpapers swapped on switch.
2. **Desktop icons:** decide. Either leave Explorer's icons alone (current behaviour) or draw a Riftwalker desktop grid reading `shell:Desktop`. Recommend leaving Explorer's until Phase 7.
3. **Full desktop context menu** including icon right-clicks: needs `IContextMenu` hosting for shell items. Medium risk; defer unless the desktop grid is built.

## Phase 6: window management (L)

1. **Alt+Tab replacement.** The low-level keyboard hook already in `hotkeys.rs` swallows Alt+Tab and Alt+Shift+Tab and opens a switcher popover: most-recently-used order, Tab cycles, releasing Alt focuses, Esc cancels. Window list and icons already exist; MRU order comes from the shell hook (`HSHELL_WINDOWACTIVATED`). Optional thumbnails via `PrintWindow` or Windows.Graphics.Capture (DWM thumbnails cannot be drawn under a webview).
   Limits: no key events while an elevated window is focused (UIPI), and Ctrl+Alt+Del is untouchable.
2. **Task View replacement.** Swallow Win+Tab and show an overview of all workspaces with their windows; click focuses, drag a chip onto another workspace moves it (`MoveViewToDesktop` is already wired), plus add and remove desktops.
3. **Snapping and layouts.** Either integrate with GlazeWM (already on the machine, config-driven) or implement a small tiling layer with `SetWindowPos`. Recommend integrating, not reimplementing.
4. **Workspace management:** create and remove desktops (`IVirtualDesktopManagerInternal::CreateDesktop/RemoveDesktop`, vtable already declared), rename, drag a chip onto a pip to move a window.
   Risk: virtual desktop COM vtables change per Windows build; keep behind the existing "unavailable on this build" fallback.

## Phase 7: run as the shell (M)

1. **Autostart** at sign-in (Run key or scheduled task) as the first, safe step.
2. **Optional shell replacement:** `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Shell`, with a watchdog that falls back to `explorer.exe` if Riftwalker crashes three times in a minute. This only becomes viable after Phases 1, 3 and 5; without Explorer there is no Start, no desktop and no file manager.
3. **Crash and Explorer-restart recovery:** re-register the appbar, tray and hooks on `TaskbarCreated`, and release everything on exit (already done for the appbar).
4. **Safe mode:** a hotkey or flag (`--no-shell`) that disables replacement for debugging.

## Phase 8: polish and distribution (M)

1. **Settings UI** replacing `config.json`: widgets, order, per-monitor options, hotkeys.
2. **Configurable shortcuts** instead of the hard-coded Win+/ and friends.
3. **Accessibility:** keyboard navigation through the whole bar, screen-reader labels (partly there), a high-contrast theme.
4. **Installer and updates:** Tauri bundler (`msi`/NSIS) plus the updater plugin; signed builds (also needed if UIAccess is ever wanted).
5. **Tests:** CI that runs `cargo check`, `bun run build`, and a handful of Rust unit tests for pure logic (tray ordering, title shortening, config parsing).

## Suggested order

1 -> 6 (switcher, Task View, workspace management) -> 3 -> 4 -> 5 -> 7 -> 8.
Phase 1 turns "a bar on top of Windows" into "the taskbar"; phase 6 replaces Alt+Tab and Task View. Multi-monitor is out of scope.

## Known limits to design around

- Windows' desktop-switch animation is drawn by the system, and always-on-top bars slide with it; there is no public way to exempt a window.
- Virtual desktop and notification internals are undocumented or restricted; each needs a fallback and a clear "unavailable on this build" state.
- Replacing the shell removes things Explorer provides (file manager, Start, desktop). Do not ship shell replacement by default.
