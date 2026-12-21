<div align="center">

# ✦ Riftwalker

**Workspaces and now playing for the stock Windows 11 taskbar.**

Two small [Windhawk](https://windhawk.net) mods that give Windows the feel of a Linux bar,<br>
without a tiling window manager or another app running in the background.

![Windhawk mods](https://img.shields.io/badge/Windhawk-mods-6b4fbb?style=flat-square)
![Windows 11 24H2](https://img.shields.io/badge/Windows%2011-24H2-0078d4?style=flat-square)
![C++](https://img.shields.io/badge/C%2B%2B-23-00599c?style=flat-square)
![Themes](https://img.shields.io/badge/themes-13-30d158?style=flat-square)

<br>

![The whole taskbar: workspace dots in the middle, now playing beside the tray](screenshots/taskbar.png)

</div>

<br>

## The mods

<table>
<tr>
<td width="50%" valign="top">

### ◉ Workspaces

<img src="screenshots/workspaces.png" alt="Workspace dots, the active one a green pill" height="44">

Your virtual desktops as pips or dots on the taskbar.

- **Click** a pip to switch, or **scroll** over them to step through
- **Win + 1…9** jumps to a desktop
- **Win + Shift + 1…9** sends the focused window there
- Remembers the **last window you used** on each desktop and focuses it again when you come back
- Shows which desktops have windows on them
- Custom names, like `web, code, chat`

</td>
<td width="50%" valign="top">

### ♫ Now Playing

<img src="screenshots/nowplaying.png" alt="Now playing: play glyph, title and artist" height="44">

What's playing, on its own island just left of the tray.

- Works with **any player** in Windows' media controls: Spotify, browsers, Media Player…
- **Title – artist**, optional cover art, previous / play / next and a progress line
- **Click** to bring the player forward
- Hides itself when nothing is playing
- Event-driven: it never polls the player, and the progress line redraws only when it moves by a pixel

</td>
</tr>
</table>

<br>

## Themes

Both mods share the same palettes. Pick one in each mod's **theme** setting, or set your own **accent**.

| | | | |
|---|---|---|---|
| `void` | `nord` | `catppuccin` | `rosepine` |
| `gruvbox` | `jade` | `tokyonight` | `everforest` |
| `kanagawa` | `dracula` | `oneui` | `lotus` |
| `windows` | | | |

- `windows` follows your Windows accent colour and light/dark mode.
- `lotus` is the look in the screenshots: 28px pill islands, dot workspaces that stretch into a green pill, and a compact now playing cell.
- `oneui` is One UI 8.5 style: rounder islands with a light glass edge.

<br>

## Install

1. Install [Windhawk](https://windhawk.net).
2. In Windhawk, choose **Create a new mod**, paste in [`riftwalker-workspaces.wh.cpp`](riftwalker-workspaces.wh.cpp), then **Compile** and **Enable**.
3. Do the same for [`riftwalker-nowplaying.wh.cpp`](riftwalker-nowplaying.wh.cpp).
4. Open each mod's **Settings** tab and pick a theme.

> [!TIP]
> With the workspaces centred, set **Settings → Personalization → Taskbar → Taskbar behaviors → Taskbar alignment** to **Left**, so your app icons don't sit under the pips.

<br>

## Settings

<details>
<summary><b>Workspaces</b></summary>

| Setting | Default | What it does |
|---|---|---|
| `anchor` | `center` | Where the pips sit: centre, left edge, or left of the tray |
| `offset` | `0` | Nudge them sideways, in pixels |
| `hotkeys` | on | Win + 1…9 and Win + Shift + 1…9 |
| `theme` | `void` | Colour theme |
| `names` | blank | Desktop labels by position, e.g. `web,code,chat` |
| `wheel` | on | Scroll over the pips to switch |
| `wrap` | on | Scrolling past the last desktop wraps to the first |
| `refocus` | on | Focus the last window used on each desktop |
| `animate` | on | Play Windows' own slide when switching from the pips or hotkeys |
| `island` | on | Draw the pips on their own rounded island |
| `accent` | blank | Hex colour overriding the theme's accent |

</details>

<details>
<summary><b>Now Playing</b></summary>

| Setting | Default | What it does |
|---|---|---|
| `theme` | `void` | Colour theme |
| `accent` | blank | Hex colour overriding the theme's accent |
| `art` | on | Cover art in its own squircle island |
| `controls` | on | Previous / play-pause / next buttons |
| `progress` | on | Thin progress line along the bottom |
| `hidePaused` | off | Hide the island while paused |
| `gap` | `6` | Space between the island and the tray, in pixels |

Compact themes like `lotus` always show just the play glyph and *title – artist*.

</details>

<br>

## Light on your laptop

Both mods draw one small layered window each over the taskbar, with GDI+, owned by the taskbar so they follow its position and auto-hide.

- **No polling.** Desktop switches and media changes come from Windows' own events.
- **No blur.** Glass looks are faked with translucent fills.
- **Animations stop when they finish.** The dot animation lasts 260 ms, then the timer is gone.
- **One idle timer.** A cheap check twice a second keeps now playing beside the tray when the tray changes width.

<br>

## Limits

- Workspaces uses Windows' undocumented virtual desktop interfaces for **Windows 11 24H2** (build 26100). On other builds the pips don't appear; check the mod's log in Windhawk.
- Primary taskbar only.
- The mono themes use **JetBrains Mono**, falling back to Cascadia Mono, then Consolas. `lotus`, `oneui` and `windows` use Segoe UI.

<br>

<div align="center">
<sub>Made by dezamagire · runs inside <code>explorer.exe</code> via Windhawk</sub>
</div>
