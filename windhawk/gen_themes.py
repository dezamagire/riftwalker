"""Generates the Windhawk side of Riftwalker's themes from src/styles/themes/*.css.

- Rewrites the palette table in riftwalker-workspaces.wh.cpp (between the
  GENERATED markers), so the pips use the same colors as the bar.
- Writes taskbar-styler/<theme>.json: settings for the "Windows 11 Taskbar
  Styler" Windhawk mod that restyle the rest of the taskbar to match.

Run from anywhere:  python windhawk/gen_themes.py
"""

import json
import re
from pathlib import Path

import logo_png

HERE = Path(__file__).resolve().parent
THEMES = HERE.parent / "src" / "styles" / "themes"
MOD = HERE / "riftwalker-workspaces.wh.cpp"
OUT = HERE / "taskbar-styler"

FONT = "JetBrains Mono, Cascadia Mono, Consolas"
NEEDED = [
    "surface", "surface-hover", "border", "text", "text-muted", "text-dim",
    "text-active", "accent", "accent-muted", "accent-glow", "warning", "bg",
    "border-subtle",
]


def argb(value: str) -> int:
    """CSS #rgb / #rrggbb / rgba() -> 0xAARRGGBB."""
    value = value.strip()
    if value.startswith("#"):
        hex_ = value[1:]
        if len(hex_) == 3:
            hex_ = "".join(c * 2 for c in hex_)
        return 0xFF000000 | int(hex_[:6], 16)
    m = re.match(r"rgba?\(([^)]+)\)", value)
    if not m:
        raise ValueError(f"unsupported color: {value}")
    parts = [p.strip() for p in m.group(1).split(",")]
    r, g, b = (int(float(p)) for p in parts[:3])
    a = round(float(parts[3]) * 255) if len(parts) > 3 else 255
    return (a << 24) | (r << 16) | (g << 8) | b


def xaml(color: int) -> str:
    return f"#{color:08X}"


def load(path: Path) -> dict[str, int]:
    text = path.read_text(encoding="utf-8")
    colors = {}
    for name in NEEDED:
        m = re.search(rf"--color-{re.escape(name)}:\s*([^;]+);", text)
        if not m:
            raise ValueError(f"{path.name}: missing --color-{name}")
        colors[name] = argb(m.group(1))
    # Attention background: the theme's warning color at the accent-muted alpha.
    colors["warning-muted"] = (colors["accent-muted"] & 0xFF000000) | (colors["warning"] & 0xFFFFFF)
    return colors


START = "Taskbar.ExperienceToggleButton#LaunchListButton[AutomationProperties.AutomationId=StartButton]"
ISLAND_GAP = 6  # px between the Start island and the apps island
START_ICON ="Microsoft.UI.Xaml.Controls.AnimatedVisualPlayer#Icon"


def styler(c: dict[str, int], logo: str, logo_hover: str) -> dict:
    """Settings for the Windows 11 Taskbar Styler mod, mirroring src/styles/bar.css
    and widgets.css. Selectors match the Styler's own built-in themes."""
    panels = ("Grid#IconPanel", "Taskbar.TaskListLabeledButtonPanel")
    app_border = ", ".join(f"{p}@RunningIndicatorStates > Border#BackgroundElement" for p in panels)
    app_panel = ", ".join(f"{p}@CommonStates" for p in panels)
    app_indicator = ", ".join(f"{p}@RunningIndicatorStates > Rectangle#RunningIndicator" for p in panels)

    def toggle_border(button: str) -> str:
        return ", ".join(
            f"{button} > Taskbar.TaskListButtonPanel > {path}Border#BackgroundElement@CommonStates"
            for path in ("Grid > ", "")
        )

    def star(uri: str) -> str:
        return f'<ImageBrush Stretch="Uniform" ImageSource="{uri}" />'

    hover = xaml(c["surface-hover"])
    # .sys group on hover: the group's own surface, doubled.
    sys_hover = xaml(min(0xFF, (c["surface-hover"] >> 24) * 2) << 24 | (c["surface-hover"] & 0xFFFFFF))
    mono = f"FontFamily={FONT}"

    return {
        # A built-in theme (e.g. Pills) would be layered under these styles.
        "theme": "",
        "controlStyles": [
            # Islands: the bar's surface and 1px accent border, 40px tall, 10px
            # corners, floating over the desktop. Left = a Start island, then an
            # apps island (sized to the app list, which needs Taskbar alignment: Left);
            # center = the workspace pips (drawn by Riftwalker Workspaces);
            # right = the tray.
            # Shrink the app frame to its content (as the Styler's Dock theme
            # does), so its background becomes an island around Start + apps.
            {
                "target": "Taskbar.TaskbarFrame",
                "styles": ["Width=Auto", "HorizontalAlignment=Left", "Margin=6,0,0,0"],
            },
            {
                "target": "Taskbar.TaskbarFrame > Grid#RootGrid",
                "styles": ["Padding=6,0,6,0"],
            },
            # Start gets an island of its own: its button panel draws the
            # island, and a right margin leaves the gap before the apps.
            {
                "target": START,
                "styles": [f"Margin=0,0,{ISLAND_GAP},0", "ActualWidth=>RwStartWidth"],
            },
            # Left-aligned, Windows pads Start's panel more on the left (as the
            # Dock theme notes), which pushed the star off center: even it out.
            {
                "target": f"{START} > Taskbar.TaskListButtonPanel",
                "styles": [
                    f"Background={xaml(c['surface'])}",
                    f"BorderBrush={xaml(c['border'])}",
                    "BorderThickness=1",
                    "CornerRadius=10",
                    "Margin=0,4,0,4",
                    "Width=48",
                    "Padding=4,0,4,0",
                ],
            },
            {
                # Windows keeps the frame ~120px wide however few apps there
                # are, so free space can't tell an empty desktop apart. App
                # buttons can: the capture is undefined once none exist.
                "target": "Taskbar.TaskListButton",
                "styles": ["ActualWidth=>RwAppWidth"],
            },
            # The frame's own background is the apps island: it starts after
            # Start's island, and hides on desktops with no apps.
            {
                "target": "Taskbar.TaskbarFrame > Grid#RootGrid > Taskbar.TaskbarBackground > Grid > Rectangle#BackgroundFill",
                "styles": [
                    f"Fill={xaml(c['surface'])}",
                    f"Stroke={xaml(c['border'])}",
                    "StrokeThickness=1",
                    "RadiusX=10",
                    "RadiusY=10",
                    f"Margin={{{{RwStartWidth==``?0:RwStartWidth+{ISLAND_GAP}}}}},4,0,4",
                    "Visibility={{RwAppWidth==``?`Collapsed`:RwAppWidth>0?`Visible`:`Collapsed`}}",
                ],
            },
            {
                "target": "StackPanel#SystemTrayFrameGrid, Grid#SystemTrayFrameGrid",
                "styles": [
                    f"Background={xaml(c['surface'])}",
                    f"BorderBrush={xaml(c['border'])}",
                    "BorderThickness=1",
                    "CornerRadius=10",
                    "Margin=0,4,6,4",
                    "Padding=6,0,6,0",
                ],
            },
            {
                "target": "Rectangle#BackgroundStroke",
                "styles": ["Visibility=Collapsed"],
            },
            # .window-chip: no fill of its own; hover gets the surface, and the
            # focused app is marked only by the accent line under it.
            {
                "target": app_border,
                "styles": [
                    "Background@ActiveRunningIndicator=Transparent",
                    "Background@InactiveRunningIndicator=Transparent",
                    "Background@NoRunningIndicator=Transparent",
                    "BorderThickness=0",
                ],
            },
            {
                "target": app_panel,
                "styles": [
                    "CornerRadius=6",
                    f"Background@InactivePointerOver={hover}",
                    f"Background@InactivePressed={hover}",
                    "Background@ActiveNormal=Transparent",
                    f"Background@ActivePointerOver={hover}",
                    f"Background@ActivePressed={hover}",
                    "Background@MultiWindowActive=Transparent",
                    f"Background@MultiWindowPointerOver={hover}",
                    f"Background@RequestingAttention={xaml(c['warning-muted'])}",
                    f"Background@RequestingAttentionPointerOver={xaml(c['warning-muted'])}",
                ],
            },
            {
                "target": app_indicator,
                "styles": [
                    "RadiusX=1",
                    "RadiusY=1",
                    f"Fill@ActiveRunningIndicator={xaml(c['accent'])}",
                    "Width@ActiveRunningIndicator=24",
                    "Height@ActiveRunningIndicator=2",
                    f"Fill@InactiveRunningIndicator={xaml(c['text-dim'])}",
                    "Width@InactiveRunningIndicator=4",
                    "Height@InactiveRunningIndicator=4",
                    f"Fill@RequestingAttention={xaml(c['warning'])}",
                ],
            },
            # Pip-sized icons. No MinWidth on the buttons: Windows hides apps
            # from other desktops by squashing their buttons to 0 width, and a
            # MinWidth kept them as empty slots in the island.
            {
                "target": "Image#Icon",
                "styles": ["Width=16", "Height=16"],
            },
            # Window titles, when Windows shows them (Combine taskbar buttons: Never).
            {
                "target": "TextBlock#LabelControl",
                "styles": [mono, "FontSize=11", f"Foreground={xaml(c['text-muted'])}"],
            },
            # Search, Task View, Widgets: plain .b buttons.
            {
                "target": toggle_border("Taskbar.ExperienceToggleButton"),
                "styles": [
                    "CornerRadius=6",
                    f"Background@PointerOver={hover}",
                    f"Background@Pressed={hover}",
                    f"Background@Checked={xaml(c['accent-muted'])}",
                    f"Background@CheckedPointerOver={xaml(c['accent-muted'])}",
                    f"Background@CheckedPressed={xaml(c['accent-muted'])}",
                ],
            },
            # .logo-button: the star is painted by the same border that shows
            # hover, so it stays centered in it; hover and open brighten the glow.
            {
                "target": toggle_border(START),
                "styles": [
                    "CornerRadius=6",
                    f"Background:={star(logo)}",
                    f"Background@Normal:={star(logo)}",
                    f"Background@PointerOver:={star(logo_hover)}",
                    f"Background@Pressed:={star(logo_hover)}",
                    f"Background@Checked:={star(logo_hover)}",
                    f"Background@CheckedPointerOver:={star(logo_hover)}",
                    f"Background@CheckedPressed:={star(logo_hover)}",
                ],
            },
            {
                "target": f"{START} > Taskbar.TaskListButtonPanel > Grid > {START_ICON}, "
                          f"{START} > Taskbar.TaskListButtonPanel > {START_ICON}",
                "styles": ["Visibility=Collapsed"],
            },
            # .sys: network, volume and battery sit together on a surface pill.
            {
                "target": "SystemTray.OmniButton#ControlCenterButton > Grid@CommonStates > Border#BackgroundBorder",
                "styles": [
                    "CornerRadius=6",
                    f"Background={hover}",
                    f"Background@Normal={hover}",
                    f"Background@PointerOver={sys_hover}",
                    f"Background@Pressed={sys_hover}",
                ],
            },
            # Other tray buttons: .bar-right .b.
            {
                "target": "SystemTray.NotifyIconView@CommonStates > Grid#ContainerGrid > Border#BackgroundBorder, "
                          "SystemTray.OmniButton#NotificationCenterButton > Grid@CommonStates > Border#BackgroundBorder",
                "styles": [
                    "CornerRadius=6",
                    f"Background@PointerOver={hover}",
                    f"Background@Pressed={hover}",
                ],
            },
            # Tray text (language indicator): 10px muted mono.
            {
                "target": "SystemTray.AdaptiveTextBlock#LanguageInnerTextBlock > TextBlock#InnerTextBlock",
                "styles": [mono, "FontSize=10", f"Foreground={xaml(c['text-muted'])}"],
            },
            # Clock: time only, 11px mono.
            {
                "target": "TextBlock#TimeInnerTextBlock",
                "styles": [mono, "FontSize=11", f"Foreground={xaml(c['text'])}"],
            },
            {
                "target": "TextBlock#DateInnerTextBlock",
                "styles": ["Visibility=Collapsed"],
            },
        ],
    }


def flatten(settings: dict) -> dict[str, str]:
    """Windhawk stores list settings as flat keys like controlStyles[0].styles[1]."""
    flat = {"theme": settings["theme"]}
    for i, rule in enumerate(settings["controlStyles"]):
        flat[f"controlStyles[{i}].target"] = rule["target"]
        for j, style in enumerate(rule["styles"]):
            flat[f"controlStyles[{i}].styles[{j}]"] = style
    for i, variable in enumerate(settings.get("themeResourceVariables", [])):
        flat[f"themeResourceVariables[{i}]"] = variable
    return flat


def resources(c: dict[str, int]) -> list[str]:
    """Riftwalker's tokens mapped onto WinUI's shared theme resources, so whole
    apps pick them up (backgrounds, cards, hovers, accent, text, font, corners).
    Dark only: Riftwalker's themes are all dark."""
    with_alpha = lambda color, alpha: (alpha << 24) | (color & 0xFFFFFF)
    hover = c["surface-hover"]
    hover2 = with_alpha(hover, min(0xFF, (hover >> 24) * 2))
    values = {
        # Page and window backgrounds.
        "SolidBackgroundFillColorBase": c["bg"],
        "SolidBackgroundFillColorSecondary": c["bg"],
        "SolidBackgroundFillColorTertiary": c["bg"],
        "SolidBackgroundFillColorQuarternary": c["bg"],
        "ApplicationPageBackgroundThemeBrush": c["bg"],
        "LayerFillColorDefault": 0,
        "LayerFillColorAlt": 0,
        # Cards and controls: the bar's surface-hover, outlined subtly.
        "CardBackgroundFillColorDefault": hover,
        "CardBackgroundFillColorSecondary": hover,
        "CardStrokeColorDefault": c["border-subtle"],
        "ControlFillColorDefault": hover,
        "ControlFillColorSecondary": hover2,
        "ControlFillColorTertiary": hover,
        "ControlStrokeColorDefault": c["border-subtle"],
        "SurfaceStrokeColorDefault": c["border"],
        "SubtleFillColorSecondary": hover,
        "SubtleFillColorTertiary": hover2,
        # Accent.
        "SystemAccentColor": c["accent"],
        "SystemAccentColorLight1": c["accent"],
        "SystemAccentColorLight2": c["accent"],
        "SystemAccentColorLight3": c["accent"],
        "SystemAccentColorDark1": c["accent"],
        "AccentFillColorDefault": c["accent"],
        "AccentFillColorSecondary": with_alpha(c["accent"], 0xE6),
        "AccentFillColorTertiary": with_alpha(c["accent"], 0xCC),
        "AccentTextFillColorPrimary": c["accent"],
        "AccentTextFillColorSecondary": c["accent"],
        "TextOnAccentFillColorPrimary": c["bg"],
        # Text.
        "TextFillColorPrimary": c["text"],
        "TextFillColorSecondary": c["text-muted"],
        "TextFillColorTertiary": c["text-dim"],
    }
    out = [f"{key}@Dark={xaml(value)}" for key, value in values.items()]
    out += [
        f"ContentControlThemeFontFamily={FONT}",
        "ControlCornerRadius=6",
        "OverlayCornerRadius=8",
    ]
    return out


def file_explorer(c: dict[str, int]) -> dict:
    """Settings for the Windows 11 File Explorer Styler mod. The resources
    recolor the WinUI parts (tabs, address bar, command bar, Home, Gallery);
    the file list itself is classic Win32 and can't be styled this way."""
    return {
        "theme": "",
        "controlStyles": [
            {"target": "TabViewItem > Grid#LayoutRoot > Grid#TabContainer", "styles": ["CornerRadius=6,6,0,0"]},
        ],
        "themeResourceVariables": resources(c),
    }


def settings_app(c: dict[str, int]) -> dict:
    """Settings for the Windows 11 Settings Styler mod: resources only."""
    return {"theme": "", "controlStyles": [], "themeResourceVariables": resources(c)}


def popover(c: dict[str, int]) -> list[str]:
    """Riftwalker's .pop panel: theme background, 1px accent border, 8px corners."""
    return [
        f"Background={xaml(c['bg'])}",
        f"BorderBrush={xaml(c['border'])}",
        "BorderThickness=1",
        "CornerRadius=8",
    ]


def start_menu(c: dict[str, int]) -> dict:
    """Settings for the Windows 11 Start Menu Styler mod."""
    hover = xaml(c["surface-hover"])
    mono = f"FontFamily={FONT}"
    return {
        "theme": "",
        "controlStyles": [
            {"target": "Border#AcrylicBorder", "styles": popover(c)},
            {
                "target": "StartMenu.SearchBoxToggleButton > Grid > Border#BorderElement, "
                          "StartDocked.SearchBoxToggleButton#StartMenuSearchBox > Grid > Border#BorderElement",
                "styles": [f"Background={hover}", f"BorderBrush={xaml(c['border'])}", "BorderThickness=1",
                           "CornerRadius=6"],
            },
            {"target": "TextBlock#PlaceholderText", "styles": [mono, f"Foreground={xaml(c['text-dim'])}"]},
            {
                "target": "ListViewItem > Grid#ContentBorder@CommonStates",
                "styles": ["CornerRadius=6", "Background@Normal=Transparent",
                           f"Background@PointerOver={hover}", f"Background@Pressed={xaml(c['accent-muted'])}"],
            },
            {"target": "TextBlock#AppDisplayName, TextBlock#DisplayName",
             "styles": [mono, "FontSize=11", f"Foreground={xaml(c['text'])}"]},
            # .pop h4: 12px, 600.
            {
                "target": "TextBlock#PinnedListHeaderText, TextBlock#AllListHeadingText, TextBlock#AllAppsHeading, "
                          "Button#Header > Border > TextBlock",
                "styles": [mono, "FontSize=12", "FontWeight=600", f"Foreground={xaml(c['text'])}"],
            },
            {"target": "Button#ShowAllAppsButton", "styles": ["CornerRadius=6"]},
            {"target": "TextBlock#ShowAllAppsButtonText", "styles": [mono, f"Foreground={xaml(c['text-muted'])}"]},
            {
                "target": "StartDocked.NavigationPaneButton#UserTileButton > Grid@CommonStates > Border, "
                          "StartDocked.NavigationPaneButton#PowerButton > Grid@CommonStates > Border",
                "styles": ["CornerRadius=6", "BorderThickness=0", "Background@Normal=Transparent",
                           f"Background@PointerOver={hover}", f"Background@Pressed={hover}"],
            },
        ],
    }


def notification_center(c: dict[str, int]) -> dict:
    """Settings for the Windows 11 Notification Center Styler mod: notifications,
    calendar, quick settings (Wi-Fi, volume...) and toasts."""
    mono = f"FontFamily={FONT}"
    return {
        "theme": "",
        "controlStyles": [
            {"target": "Grid#NotificationCenterGrid, Grid#CalendarCenterGrid, Grid#ControlCenterRegion",
             "styles": popover(c)},
            {"target": "Border#ToastBackgroundBorder, Border#ToastBackgroundBorder2", "styles": popover(c)},
            {"target": "ActionCenter.FlexibleItemView", "styles": ["CornerRadius=6"]},
            # Quick action tiles: .b buttons; on = accent-muted like the active pip.
            {"target": "QuickActions.AccessibleToggleButton#ToggleButton, "
                       "QuickActions.AccessibleToggleButton#SplitL2Button",
             "styles": ["CornerRadius=6", "BorderThickness=0"]},
            {
                "target": "ControlCenter.PaginatedToggleButton > ContentPresenter#ContentPresenter@CommonStates",
                "styles": [
                    "CornerRadius=6",
                    f"Background@Normal={xaml(c['surface-hover'])}",
                    f"Background@Checked={xaml(c['accent-muted'])}",
                    f"Background@CheckedPointerOver={xaml(c['accent-muted'])}",
                    f"Background@CheckedPressed={xaml(c['accent-muted'])}",
                    f"Foreground@Checked={xaml(c['text-active'])}",
                ],
            },
            # Sliders: accent fill on a surface track.
            {"target": "Rectangle#HorizontalDecreaseRect", "styles": [f"Fill={xaml(c['accent'])}", "RadiusX=2", "RadiusY=2"]},
            {"target": "Rectangle#HorizontalTrackRect", "styles": [f"Fill={xaml(c['surface-hover'])}", "RadiusX=2", "RadiusY=2"]},
            {"target": "TextBlock#AppNameText, TextBlock#Title, TextBlock#Subtitle",
             "styles": [mono, f"Foreground={xaml(c['text'])}"]},
        ],
    }


def reg_file(settings: dict, mod: str = "windows-11-taskbar-styler") -> str:
    key = rf"HKEY_LOCAL_MACHINE\SOFTWARE\Windhawk\Engine\Mods\{mod}\Settings"
    esc = lambda v: v.replace("\\", "\\\\").replace('"', '\\"')
    lines = ["Windows Registry Editor Version 5.00", "",
             # Delete first so styles from a previous theme don't linger.
             f"[-{key}]", "", f"[{key}]"]
    lines += [f'"{esc(k)}"="{esc(v)}"' for k, v in flatten(settings).items()]
    return "\r\n".join(lines) + "\r\n"


def main() -> None:
    themes = {}
    for path in sorted(THEMES.glob("*.css")):
        themes[path.stem] = load(path)

    assets = OUT / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    for name, colors in themes.items():
        logo = assets / f"{name}-start.png"
        logo.write_bytes(logo_png.render(colors["accent"], colors["accent-glow"]))
        logo_hover = assets / f"{name}-start-hover.png"
        logo_hover.write_bytes(logo_png.render(colors["accent"], colors["accent-glow"], boost=4.5))
        settings = styler(colors, logo.as_uri(), logo_hover.as_uri())
        (OUT / f"{name}.json").write_text(json.dumps(settings, indent=2) + "\n", encoding="utf-8")
        # Windhawk's own flat format; regedit wants UTF-16 with a BOM.
        (OUT / f"{name}.reg").write_text(reg_file(settings), encoding="utf-16", newline="")

        for folder, mod, build in (
            ("start-menu-styler", "windows-11-start-menu-styler", start_menu),
            ("notification-center-styler", "windows-11-notification-center-styler", notification_center),
            ("file-explorer-styler", "windows-11-file-explorer-styler", file_explorer),
            ("settings-styler", "windows-11-settings-styler", settings_app),
        ):
            out = HERE / folder
            out.mkdir(exist_ok=True)
            settings = build(colors)
            # Start and notifications get the shared palette on top of their own rules.
            settings.setdefault("themeResourceVariables", resources(colors))
            (out / f"{name}.reg").write_text(reg_file(settings, mod), encoding="utf-16", newline="")

    rows = []
    for name, c in themes.items():
        fields = ", ".join(
            f"0x{c[k]:08X}"
            for k in ["text", "text-dim", "text-active", "accent", "accent-muted", "accent-glow", "surface-hover",
                      "surface", "border"]
        )
        rows.append(f'    {{L"{name}", {fields}}},')

    source = MOD.read_text(encoding="utf-8")
    start, end = "// GENERATED PALETTES BEGIN", "// GENERATED PALETTES END"
    a, b = source.index(start) + len(start), source.index(end)
    MOD.write_text(source[:a] + "\n" + "\n".join(rows) + "\n" + source[b:], encoding="utf-8")

    print(f"{len(themes)} themes -> {OUT.relative_to(HERE.parent)} and {MOD.name}")


if __name__ == "__main__":
    main()
