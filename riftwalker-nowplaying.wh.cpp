// ==WindhawkMod==
// @id              riftwalker-nowplaying
// @name            Riftwalker Now Playing
// @description     The song playing now on its own taskbar island left of the tray: cover, title, artist, controls and progress, themed like Riftwalker
// @version         0.1.0
// @author          dezamagire
// @include         explorer.exe
// @architecture    x86-64
// @compilerOptions -lole32 -loleaut32 -lgdiplus -lgdi32 -luser32 -ladvapi32 -lruntimeobject -lshcore
// ==/WindhawkMod==

// ==WindhawkModReadme==
/*
# Riftwalker Now Playing

Riftwalker's now-playing chip for the stock Windows 11 taskbar: an island just
left of the tray with the cover, title and artist, previous / play-pause / next,
and a thin progress line.

It reads Windows' media session, so it works with any player that shows up in
the volume flyout's media controls (Spotify, browsers, Media Player, ...).

- Click the cover or title to bring the player forward.
- The island hides when nothing is playing.

## Light on resources

Everything is driven by Windows' media events: nothing polls the player. While
a song plays, the progress line redraws only when it moves by a pixel. The only
steady timer is a cheap check (twice a second) that keeps the island beside the
tray when the tray changes width.

Islands take their height and corners from the theme's palette.
*/
// ==/WindhawkModReadme==

// ==WindhawkModSettings==
/*
- theme: void
  $name: Theme
  $description: A Riftwalker theme, or windows to follow the Windows accent and light/dark mode.
  $options:
  - void: void
  - nord: nord
  - catppuccin: catppuccin
  - rosepine: rosepine
  - gruvbox: gruvbox
  - jade: jade
  - tokyonight: tokyonight
  - everforest: everforest
  - kanagawa: kanagawa
  - dracula: dracula
  - oneui: oneui
  - lotus: lotus
  - windows: windows
- accent: ""
  $name: Accent color
  $description: Hex like #7aa2f7, overriding the theme's accent. Blank keeps the theme's.
- art: true
  $name: Show cover art
- controls: true
  $name: Show previous / play / next
- progress: true
  $name: Show progress line
- hidePaused: false
  $name: Hide when paused
- gap: 6
  $name: Gap to the tray island (px at 100% scale)
*/
// ==/WindhawkModSettings==

#include <windows.h>
#include <gdiplus.h>
#include <shcore.h>

#include <winrt/base.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Media.Control.h>
#include <winrt/Windows.Storage.Streams.h>

#include <algorithm>
#include <limits>
#include <atomic>
#include <cmath>
#include <memory>
#include <mutex>
#include <string>

using namespace winrt::Windows::Media::Control;
using Manager = GlobalSystemMediaTransportControlsSessionManager;
using Session = GlobalSystemMediaTransportControlsSession;

/* ---------- Settings ---------- */

struct Settings {
    std::wstring theme = L"void";
    bool hasAccent = false;
    COLORREF accent = 0;
    bool art = true;
    bool controls = true;
    bool progress = true;
    bool hidePaused = false;
    int gap = 6;
};

static Settings* LoadSettings() {
    auto* s = new Settings();

    PCWSTR theme = Wh_GetStringSetting(L"theme");
    if (theme && *theme) s->theme = theme;
    Wh_FreeStringSetting(theme);

    PCWSTR accent = Wh_GetStringSetting(L"accent");
    if (accent) {
        const wchar_t* hex = accent[0] == L'#' ? accent + 1 : accent;
        if (wcslen(hex) == 6) {
            wchar_t* end = nullptr;
            unsigned long rgb = wcstoul(hex, &end, 16);
            if (end && *end == 0) {
                s->hasAccent = true;
                s->accent = RGB((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
            }
        }
    }
    Wh_FreeStringSetting(accent);

    s->art = Wh_GetIntSetting(L"art") != 0;
    s->controls = Wh_GetIntSetting(L"controls") != 0;
    s->progress = Wh_GetIntSetting(L"progress") != 0;
    s->hidePaused = Wh_GetIntSetting(L"hidePaused") != 0;
    s->gap = std::clamp(Wh_GetIntSetting(L"gap"), 0, 64);
    return s;
}

/* ---------- Globals ---------- */

#define WM_APP_SETTINGS (WM_APP + 1)
#define WM_APP_MEDIA (WM_APP + 2)

static const wchar_t CLASS_NAME[] = L"RiftwalkerNowPlaying";
static const UINT TIMER_TRACK = 1;     // keeps the island beside the tray
static const UINT TIMER_PROGRESS = 2;  // only while playing
static const UINT TRACK_MS = 500;

static HANDLE g_thread = nullptr;
static DWORD g_threadId = 0;
static HWND g_hwnd = nullptr;
static HWND g_taskbar = nullptr;
static Settings* g_settings = nullptr;  // owned by the window thread after init
static ULONG_PTR g_gdiplusToken = 0;

static bool g_visible = false;
static bool g_topmost = false;
static RECT g_lastTb = {}, g_lastTray = {};
static bool g_light = false;
static COLORREF g_systemAccent = RGB(0, 120, 212);

/* ---------- Media state ---------- */

// What the island shows. Built on WinRT's event threads, handed to the window
// thread whole.
struct State {
    bool has = false;
    std::wstring app, title, artist, album;
    bool playing = false;
    bool canPrev = false, canNext = false, canToggle = false;
    double position = 0, duration = 0;  // seconds
    winrt::clock::time_point updated{};  // when `position` was sampled
    double rate = 1;
    std::shared_ptr<Gdiplus::Bitmap> cover;

    bool SameAs(const State& o) const {
        return has == o.has && app == o.app && title == o.title && artist == o.artist && album == o.album &&
               playing == o.playing && canPrev == o.canPrev && canNext == o.canNext &&
               canToggle == o.canToggle && position == o.position && duration == o.duration &&
               updated == o.updated && rate == o.rate && cover == o.cover;
    }
};

static std::mutex g_mediaLock;  // the session, its event tokens and g_latest
static Manager g_manager{nullptr};
static Session g_session{nullptr};
static winrt::event_token g_tokSession{}, g_tokProps{}, g_tokPlayback{}, g_tokTimeline{};
static State g_latest;  // last state built by the media side

static std::atomic<bool> g_stopping{false};
static std::atomic<int> g_inflight{0};

static State g_state;  // window thread's copy

// Cover art is decoded once per song at this size; drawing scales it down.
static const int COVER_PX = 96;

static std::shared_ptr<Gdiplus::Bitmap> DecodeCover(const GlobalSystemMediaTransportControlsSessionMediaProperties& props) {
    auto ref = props.Thumbnail();
    if (!ref) return nullptr;
    auto stream = ref.OpenReadAsync().get();
    if (!stream || stream.Size() == 0 || stream.Size() > 4 * 1024 * 1024) return nullptr;

    IStream* istream = nullptr;
    if (FAILED(CreateStreamOverRandomAccessStream(winrt::get_unknown(stream), IID_PPV_ARGS(&istream))) || !istream)
        return nullptr;

    std::shared_ptr<Gdiplus::Bitmap> out;
    {
        Gdiplus::Bitmap src(istream);
        if (src.GetLastStatus() == Gdiplus::Ok && src.GetWidth() > 0 && src.GetHeight() > 0) {
            out = std::make_shared<Gdiplus::Bitmap>(COVER_PX, COVER_PX, PixelFormat32bppPARGB);
            Gdiplus::Graphics g(out.get());
            g.SetInterpolationMode(Gdiplus::InterpolationModeHighQualityBicubic);
            g.SetPixelOffsetMode(Gdiplus::PixelOffsetModeHalf);
            // Center-crop to a square, like object-fit: cover.
            UINT w = src.GetWidth(), h = src.GetHeight(), side = std::min(w, h);
            g.DrawImage(&src, Gdiplus::Rect(0, 0, COVER_PX, COVER_PX), (INT)(w - side) / 2, (INT)(h - side) / 2,
                        (INT)side, (INT)side, Gdiplus::UnitPixel);
        }
    }
    istream->Release();
    return out;
}

/// Reads the current session into g_latest and tells the window. Caller holds g_mediaLock.
static void FetchLocked() {
    State next;
    if (g_session) {
        try {
            next.has = true;
            next.app = g_session.SourceAppUserModelId().c_str();

            auto props = g_session.TryGetMediaPropertiesAsync().get();
            if (props) {
                next.title = props.Title().c_str();
                next.artist = props.Artist().c_str();
                next.album = props.AlbumTitle().c_str();
            }

            auto info = g_session.GetPlaybackInfo();
            if (info) {
                next.playing = info.PlaybackStatus() == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
                auto controls = info.Controls();
                next.canPrev = controls.IsPreviousEnabled();
                next.canNext = controls.IsNextEnabled();
                next.canToggle = controls.IsPlayPauseToggleEnabled() || controls.IsPlayEnabled() ||
                                 controls.IsPauseEnabled();
                if (auto rate = info.PlaybackRate()) next.rate = rate.Value();
            }

            auto timeline = g_session.GetTimelineProperties();
            if (timeline) {
                using seconds = std::chrono::duration<double>;
                next.position = std::chrono::duration_cast<seconds>(timeline.Position() - timeline.StartTime()).count();
                next.duration = std::chrono::duration_cast<seconds>(timeline.EndTime() - timeline.StartTime()).count();
                next.updated = timeline.LastUpdatedTime();
            }

            // Keep the decoded cover while the song is the same.
            bool sameSong = g_latest.has && next.app == g_latest.app && next.title == g_latest.title &&
                            next.artist == g_latest.artist && next.album == g_latest.album;
            if (sameSong && g_latest.cover) {
                next.cover = g_latest.cover;
            } else if (props) {
                try {
                    next.cover = DecodeCover(props);
                } catch (...) {
                }
            }
        } catch (...) {
            // The player went away mid-read; keep what we have.
            next.has = false;
        }
    }

    if (next.has && next.title.empty() && next.artist.empty()) next.has = false;
    if (next.SameAs(g_latest)) return;
    g_latest = next;
    if (g_hwnd) PostMessageW(g_hwnd, WM_APP_MEDIA, 0, 0);
}

static void OnMediaEvent();

/// Moves the event subscriptions to the manager's current session. Caller holds g_mediaLock.
static void AttachLocked() {
    Session current{nullptr};
    try {
        current = g_manager ? g_manager.GetCurrentSession() : nullptr;
    } catch (...) {
    }
    if (current == g_session) return;

    if (g_session) {
        try {
            g_session.MediaPropertiesChanged(g_tokProps);
            g_session.PlaybackInfoChanged(g_tokPlayback);
            g_session.TimelinePropertiesChanged(g_tokTimeline);
        } catch (...) {
        }
    }
    g_session = current;
    if (!g_session) return;

    try {
        g_tokProps = g_session.MediaPropertiesChanged([](auto&&, auto&&) { OnMediaEvent(); });
        g_tokPlayback = g_session.PlaybackInfoChanged([](auto&&, auto&&) { OnMediaEvent(); });
        g_tokTimeline = g_session.TimelinePropertiesChanged([](auto&&, auto&&) { OnMediaEvent(); });
    } catch (...) {
    }
}

/// Every media event lands here, on a WinRT worker thread.
static void OnMediaEvent() {
    if (g_stopping) return;
    g_inflight++;
    {
        std::lock_guard lock(g_mediaLock);
        if (!g_stopping) {
            AttachLocked();
            FetchLocked();
        }
    }
    g_inflight--;
}

static void StartMedia() {
    try {
        Manager manager = Manager::RequestAsync().get();
        std::lock_guard lock(g_mediaLock);
        g_manager = manager;
        g_tokSession = g_manager.CurrentSessionChanged([](auto&&, auto&&) { OnMediaEvent(); });
        AttachLocked();
        FetchLocked();
    } catch (...) {
        Wh_Log(L"Media session manager unavailable");
    }
}

static void StopMedia() {
    g_stopping = true;
    {
        std::lock_guard lock(g_mediaLock);
        try {
            if (g_session) {
                g_session.MediaPropertiesChanged(g_tokProps);
                g_session.PlaybackInfoChanged(g_tokPlayback);
                g_session.TimelinePropertiesChanged(g_tokTimeline);
            }
            if (g_manager) g_manager.CurrentSessionChanged(g_tokSession);
        } catch (...) {
        }
        g_session = nullptr;
        g_manager = nullptr;
        g_latest = State();
    }
    // Let handlers that started before the flag finish.
    for (int i = 0; i < 200 && g_inflight > 0; i++) Sleep(10);
}

static Session CurrentSession() {
    std::lock_guard lock(g_mediaLock);
    return g_session;
}

/* ---------- Theme ---------- */

static DWORD ReadDword(HKEY root, const wchar_t* path, const wchar_t* name, DWORD fallback) {
    DWORD value = 0, size = sizeof(value);
    if (RegGetValueW(root, path, name, RRF_RT_REG_DWORD, nullptr, &value, &size) == ERROR_SUCCESS) return value;
    return fallback;
}

static void ReadTheme() {
    g_light = ReadDword(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                        L"SystemUsesLightTheme", 0) != 0;
    DWORD abgr = ReadDword(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\DWM", L"AccentColor", 0xFFD47800);
    g_systemAccent = abgr & 0x00FFFFFF;
}

// Colors as 0xAARRGGBB, one row per theme.
struct Palette {
    const wchar_t* name;
    UINT32 text, textDim, textActive, accent, accentMuted, accentGlow, surfaceHover, surface, border;
    // Shape: light top edge faking glass (0 = flat border), corner radii,
    // sans font instead of mono, and dots instead of the star.
    UINT32 glass;
    int islandRadius, controlRadius, sans, grid;
    // Island height in DIPs; Lotus-style dot workspaces; compact now playing
    // (accent play/pause glyph and title only).
    int islandHeight, dots, compact;
};

// Both mods carry the same table: edit a row here and in the other mod.
static const Palette PALETTES[] = {
// PALETTES BEGIN
    {L"catppuccin", 0xFFCDD6F4, 0xFF7F849C, 0xFFFFFFFF, 0xFFAF87F9, 0x3BCBA6F7, 0x33CBA6F7, 0x12CDD6F4, 0xF01E1E2E, 0x3DCBA6F7, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"dracula", 0xFFF8F8F2, 0xFF6272A4, 0xFFFFFFFF, 0xFFBD93F9, 0x38BD93F9, 0x33BD93F9, 0x12F8F8F2, 0xF0282A36, 0x42BD93F9, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"everforest", 0xFFD3C6AA, 0xFF7A8478, 0xFFF2EFDF, 0xFFA7C080, 0x38A7C080, 0x33A7C080, 0x12D3C6AA, 0xF0272E33, 0x42A7C080, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"gruvbox", 0xFFEBDBB2, 0xFF928374, 0xFFFBF1C7, 0xFFFE8019, 0x38FE8019, 0x33FE8019, 0x12EBDBB2, 0xF0282828, 0x40FE8019, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"jade", 0xFFD1FAE5, 0xFF66877B, 0xFFECFDF5, 0xFF34D399, 0x3834D399, 0x3334D399, 0x126EE7B7, 0xF0091410, 0x4034D399, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"kanagawa", 0xFFDCD7BA, 0xFF727169, 0xFFFFFDF0, 0xFF7E9CD8, 0x387E9CD8, 0x337E9CD8, 0x12DCD7BA, 0xF01F1F28, 0x427E9CD8, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"nord", 0xFFECEFF4, 0xFF7B8799, 0xFFFFFFFF, 0xFF88C0D0, 0x3888C0D0, 0x3388C0D0, 0x14D8DEE9, 0xF02E3440, 0x4788C0D0, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"oneui", 0xFFF2F2F4, 0xFF86868D, 0xFFFFFFFF, 0xFF3E91FF, 0x4C3E91FF, 0x383E91FF, 0x14FFFFFF, 0xBD1E1E22, 0x1AFFFFFF, 0x3DFFFFFF, 20, 14, 1, 1, 40, 0, 0},
    {L"rosepine", 0xFFE0DEF4, 0xFF6E6A86, 0xFFFFFFFF, 0xFFEE97D4, 0x3BC4A7E7, 0x33C4A7E7, 0x12E0DEF4, 0xF01F1D2E, 0x3DC4A7E7, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"tokyonight", 0xFFC0CAF5, 0xFF565F89, 0xFFFFFFFF, 0xFF7AA2F7, 0x387AA2F7, 0x337AA2F7, 0x12A9B1D6, 0xF01A1B26, 0x427AA2F7, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"void", 0xFFDDD9E8, 0xFF777286, 0xFFFFFFFF, 0xFFA889FF, 0x47805CFF, 0x38805CFF, 0x0FFFFFFF, 0xE6090A13, 0x3D8768FF, 0x00000000, 10, 6, 0, 0, 40, 0, 0},
    {L"lotus", 0xFFFAFAFA, 0xFF78787D, 0xFFFFFFFF, 0xFF30D158, 0x4C30D158, 0x3830D158, 0x1AFFFFFF, 0xDB0F0F11, 0x0AFFFFFF, 0x00000000, 14, 14, 1, 1, 28, 1, 1},
// PALETTES END
};

static UINT32 Argb(BYTE a, COLORREF c) {
    return ((UINT32)a << 24) | ((UINT32)GetRValue(c) << 16) | ((UINT32)GetGValue(c) << 8) | GetBValue(c);
}

static UINT32 Rgb(UINT32 argb) { return argb & 0x00FFFFFF; }

static UINT32 WithAlpha(UINT32 argb, BYTE a) { return ((UINT32)a << 24) | Rgb(argb); }

static bool IsWindowsTheme() { return !g_settings || g_settings->theme == L"windows"; }

static Palette CurrentPalette() {
    Palette p = {};
    bool found = false;
    if (!IsWindowsTheme()) {
        for (const Palette& candidate : PALETTES) {
            if (g_settings->theme == candidate.name) {
                p = candidate;
                found = true;
                break;
            }
        }
    }
    if (!found) {
        COLORREF fg = g_light ? RGB(0x1A, 0x1A, 0x1A) : RGB(0xFF, 0xFF, 0xFF);
        p = {L"windows", Argb(210, fg), Argb(120, fg), Argb(255, fg), Argb(255, g_systemAccent),
             Argb(g_light ? 70 : 90, g_systemAccent), Argb(40, g_systemAccent), Argb(22, fg),
             g_light ? 0xE6F3F3F3u : 0xE6202020u, Argb(40, fg), 0, 10, 6, 1, 0, 40, 0, 0};
    }
    if (g_settings && g_settings->hasAccent) {
        COLORREF a = g_settings->accent;
        p.accent = Argb(255, a);
        p.accentMuted = (p.accentMuted & 0xFF000000) | Rgb(Argb(0, a));
        p.accentGlow = (p.accentGlow & 0xFF000000) | Rgb(Argb(0, a));
    }
    return p;
}

static const wchar_t* FirstAvailable(const wchar_t* const* names, const wchar_t* fallback) {
    for (; *names; names++) {
        Gdiplus::FontFamily family(*names);
        if (family.IsAvailable()) return *names;
    }
    return fallback;
}

/// Riftwalker's monospace font, or Segoe for the windows theme and sans themes (One UI).
static const wchar_t* FontName() {
    static const wchar_t* mono = nullptr;
    static const wchar_t* ui = nullptr;
    if (!mono) {
        static const wchar_t* const monoNames[] = {L"JetBrains Mono", L"Cascadia Mono", nullptr};
        static const wchar_t* const uiNames[] = {L"Segoe UI Variable Text", nullptr};
        mono = FirstAvailable(monoNames, L"Consolas");
        ui = FirstAvailable(uiNames, L"Segoe UI");
    }
    return IsWindowsTheme() || CurrentPalette().sans ? ui : mono;
}

/* ---------- Layout ---------- */

// Metrics in DIPs; the island's height and corners come from the palette.
static const float PAD_L = 8, PAD_R = 4;
// Compact (Lotus): an accent play/pause glyph, then "title - artist".
static const wchar_t* const COMPACT_SEP = L" - ";
static const float COMPACT_PAD = 12, COMPACT_GLYPH = 10, COMPACT_GAP = 9, COMPACT_SIZE = 13;
// The cover is its own island: a squircle as tall as the islands, left of
// the main one.
static const float ART_GAP = 6, SQUIRCLE_N = 5;
// One row: title, a small Riftwalker star, artist.
static const float TITLE_SIZE = 12, ARTIST_SIZE = 12, STAR = 8, STAR_GAP = 7;
static const float BTN_W = 26, BTN_H = 28, ICON = 10, CONTROLS_GAP = 4;
static const float PROGRESS_INSET = 12, PROGRESS_H = 2, PROGRESS_BOTTOM = 3;

enum Part { PART_NONE = -1, PART_INFO = 0, PART_PREV, PART_TOGGLE, PART_NEXT };

struct Layout {
    float scale = 1;
    int width = 0, height = 0;
    RECT screen = {};
    float islandY = 0, islandH = 0;
    float artX = 0, artSize = 0, mainX = 0, textX = 0, textW = 0;
    float titleW = 0, artistW = 0;  // measured
    float titleDrawW = 0, starX = 0, artistX = 0, artistDrawW = 0;  // laid out
    float buttonsX = 0;  // first button's x
    bool showArt = false, showControls = false;
    bool compact = false;
    float glyphX = 0;  // compact: the play/pause glyph's left edge
    float sepW = 0;    // compact: width of the " - " between title and artist
};

static Layout g_layout;
static int g_hover = PART_NONE;
static int g_pressed = PART_NONE;
static bool g_tracking = false;

static bool ShouldShow() {
    if (!g_state.has) return false;
    if (g_settings && g_settings->hidePaused && !g_state.playing) return false;
    return g_taskbar && IsWindowVisible(g_taskbar);
}

static bool ComputeLayout(Layout& out) {
    RECT tb, tray;
    if (!g_taskbar || !GetWindowRect(g_taskbar, &tb)) return false;
    HWND notify = FindWindowExW(g_taskbar, nullptr, L"TrayNotifyWnd", nullptr);
    if (!notify || !GetWindowRect(notify, &tray) || tray.right <= tray.left) return false;

    float s = out.scale = GetDpiForWindow(g_taskbar) / 96.0f;
    Palette pal = CurrentPalette();
    out.compact = pal.compact != 0;
    out.showArt = !out.compact && (!g_settings || g_settings->art);
    out.showControls = !out.compact && (!g_settings || g_settings->controls);

    // No width limit: the island fits the whole "title - artist".
    float maxText = std::numeric_limits<float>::max();
    HDC screen = GetDC(nullptr);
    {
        Gdiplus::Graphics g(screen);
        Gdiplus::Font titleFont(FontName(), (out.compact ? COMPACT_SIZE : TITLE_SIZE) * s,
                                out.compact ? Gdiplus::FontStyleRegular : Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
        Gdiplus::Font artistFont(FontName(), (out.compact ? COMPACT_SIZE : ARTIST_SIZE) * s,
                                 Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
        Gdiplus::RectF b;
        if (out.compact) {
            // Count the trailing space too, or the artist sits right against the dash.
            Gdiplus::StringFormat sepFormat(Gdiplus::StringFormat::GenericTypographic());
            sepFormat.SetFormatFlags(sepFormat.GetFormatFlags() | Gdiplus::StringFormatFlagsMeasureTrailingSpaces);
            g.MeasureString(COMPACT_SEP, -1, &artistFont, Gdiplus::PointF(0, 0), &sepFormat, &b);
            out.sepW = std::ceil(b.Width);
        }
        const std::wstring& title = g_state.title.empty() ? g_state.app : g_state.title;
        g.MeasureString(title.c_str(), -1, &titleFont, Gdiplus::PointF(0, 0),
                        Gdiplus::StringFormat::GenericTypographic(), &b);
        out.titleW = std::ceil(b.Width);
        out.artistW = 0;
        if (!g_state.artist.empty()) {
            g.MeasureString(g_state.artist.c_str(), -1, &artistFont, Gdiplus::PointF(0, 0),
                            Gdiplus::StringFormat::GenericTypographic(), &b);
            out.artistW = std::ceil(b.Width);
        }
    }
    ReleaseDC(nullptr, screen);

    out.islandH = std::round(pal.islandHeight * s);
    out.artX = 0;
    out.artSize = out.showArt ? out.islandH : 0;
    out.mainX = out.showArt ? out.artSize + std::round(ART_GAP * s) : 0;
    float x = out.mainX + PAD_L * s;
    if (out.compact) {
        out.glyphX = COMPACT_PAD * s;
        x = out.glyphX + (COMPACT_GLYPH + COMPACT_GAP) * s;
    }
    out.textX = x;
    // Fit title + star + artist into the text width. The title keeps the
    // larger share; the artist gets what's left, but at least 40%.
    float sep = out.compact ? out.sepW : (STAR + STAR_GAP * 2) * s;
    if (out.artistW <= 0) {
        out.titleDrawW = std::min(out.titleW, maxText);
        out.artistDrawW = 0;
        out.textW = out.titleDrawW;
    } else {
        float avail = std::max(maxText - sep, 0.0f);
        if (out.titleW + out.artistW <= avail) {
            out.titleDrawW = out.titleW;
            out.artistDrawW = out.artistW;
        } else {
            out.artistDrawW = std::min(out.artistW, std::max(avail * 0.4f, avail - out.titleW));
            out.titleDrawW = std::min(out.titleW, avail - out.artistDrawW);
        }
        out.textW = out.titleDrawW + sep + out.artistDrawW;
    }
    out.starX = x + out.titleDrawW + (out.compact ? 0 : STAR_GAP * s);
    out.artistX = x + out.titleDrawW + sep;
    x += out.textW;
    if (out.showControls) {
        x += CONTROLS_GAP * s;
        out.buttonsX = x;
        x += BTN_W * 3 * s + PAD_R * s;
    } else {
        x += (out.compact ? COMPACT_PAD : PAD_L) * s;
    }

    out.width = (int)std::ceil(x);
    out.height = tb.bottom - tb.top;
    out.islandY = std::floor((out.height - out.islandH) / 2);

    int right = tray.left - (int)std::lround((g_settings ? g_settings->gap : 6) * s);
    out.screen = {right - out.width, tb.top, right, tb.bottom};
    return true;
}

/* ---------- Progress ---------- */

static double PositionNow() {
    double pos = g_state.position;
    if (g_state.playing && g_state.updated != winrt::clock::time_point{}) {
        double elapsed = std::chrono::duration<double>(winrt::clock::now() - g_state.updated).count();
        if (elapsed > 0) pos += elapsed * g_state.rate;
    }
    return std::clamp(pos, 0.0, std::max(g_state.duration, 0.0));
}

static bool ShowProgress() {
    return (!g_settings || g_settings->progress) && g_state.duration > 0 && !CurrentPalette().compact;
}

/// Redraw only as often as the progress line moves by a pixel, and never
/// faster than once a second.
static void ScheduleProgress() {
    if (!g_visible || !g_state.playing || !ShowProgress()) {
        KillTimer(g_hwnd, TIMER_PROGRESS);
        return;
    }
    float track = g_layout.width - g_layout.mainX - PROGRESS_INSET * 2 * g_layout.scale;
    double perPixel = track > 1 ? g_state.duration * 1000.0 / track / std::max(g_state.rate, 0.1) : 1000;
    UINT ms = (UINT)std::clamp(perPixel, 1000.0, 60000.0);
    SetTimer(g_hwnd, TIMER_PROGRESS, ms, nullptr);
}

/* ---------- Drawing ---------- */

static void AddRoundRect(Gdiplus::GraphicsPath& path, float x, float y, float w, float h, float r) {
    float d = std::min({r * 2, w, h});
    path.AddArc(x, y, d, d, 180, 90);
    path.AddArc(x + w - d, y, d, d, 270, 90);
    path.AddArc(x + w - d, y + h - d, d, d, 0, 90);
    path.AddArc(x, y + h - d, d, d, 90, 90);
    path.CloseFigure();
}

/// An island's 1px border: flat, or for glass themes a light top edge fading
/// into the border color over the island's height.
static void StrokeIsland(Gdiplus::Graphics& g, Gdiplus::GraphicsPath& path, const Palette& pal, float y, float h) {
    if (!pal.glass) {
        Gdiplus::Pen pen(Gdiplus::Color(pal.border), 1.0f);
        g.DrawPath(&pen, &path);
        return;
    }
    Gdiplus::LinearGradientBrush brush(Gdiplus::PointF(0, y - 1), Gdiplus::PointF(0, y + h * 0.6f),
                                       Gdiplus::Color(pal.glass), Gdiplus::Color(pal.border));
    brush.SetWrapMode(Gdiplus::WrapModeTileFlipXY);
    Gdiplus::Pen pen(&brush, 1.0f);
    g.DrawPath(&pen, &path);
}

/// A superellipse |x|^n + |y|^n = 1 filling a size x size box: a squircle.
static void AddSquircle(Gdiplus::GraphicsPath& path, float x, float y, float size, float n) {
    const int STEPS = 96;
    Gdiplus::PointF pts[STEPS];
    float r = size / 2, cx = x + r, cy = y + r;
    for (int i = 0; i < STEPS; i++) {
        double t = 2 * 3.14159265358979 * i / STEPS;
        double c = std::cos(t), sn = std::sin(t);
        double px = std::copysign(std::pow(std::fabs(c), 2.0 / n), c);
        double py = std::copysign(std::pow(std::fabs(sn), 2.0 / n), sn);
        pts[i] = Gdiplus::PointF(cx + (float)(px * r), cy + (float)(py * r));
    }
    path.AddPolygon(pts, STEPS);
}

/// Riftwalker's filled prev / play / pause / next glyphs, centered on (cx, cy).
static void DrawGlyph(Gdiplus::Graphics& g, int part, bool playing, float cx, float cy, float size, UINT32 color) {
    Gdiplus::SolidBrush brush{Gdiplus::Color(color)};
    float h = size, half = h / 2;
    auto triangle = [&](float x0, float x1) {
        Gdiplus::PointF pts[] = {{x0, cy - half}, {x1, cy}, {x0, cy + half}};
        g.FillPolygon(&brush, pts, 3);
    };
    float bar = std::max(1.5f, size * 0.2f);
    switch (part) {
        case PART_TOGGLE:
            if (playing) {
                g.FillRectangle(&brush, cx - size * 0.38f, cy - half, size * 0.27f, h);
                g.FillRectangle(&brush, cx + size * 0.11f, cy - half, size * 0.27f, h);
            } else {
                triangle(cx - size * 0.4f, cx + size * 0.5f);
            }
            break;
        case PART_PREV:
            g.FillRectangle(&brush, cx - half, cy - half, bar, h);
            {
                Gdiplus::PointF pts[] = {{cx + half, cy - half}, {cx - half + bar, cy}, {cx + half, cy + half}};
                g.FillPolygon(&brush, pts, 3);
            }
            break;
        case PART_NEXT:
            g.FillRectangle(&brush, cx + half - bar, cy - half, bar, h);
            triangle(cx - half, cx + half - bar);
            break;
    }
}

/// Riftwalker's four-point star (Logo.tsx), fitted into a size x size box.
static void DrawStar(Gdiplus::Graphics& g, float x, float y, float size, UINT32 color) {
    // The logo's path spans 1.5..22.5 of a 24 box.
    float k = size / 21, ox = x - 1.5f * k, oy = y - 1.5f * k;
    auto P = [&](float px, float py) { return Gdiplus::PointF(ox + px * k, oy + py * k); };
    Gdiplus::GraphicsPath path;
    path.AddBezier(P(12, 1.5f), P(12.7f, 7.1f), P(16.9f, 11.3f), P(22.5f, 12));
    path.AddBezier(P(22.5f, 12), P(16.9f, 12.7f), P(12.7f, 16.9f), P(12, 22.5f));
    path.AddBezier(P(12, 22.5f), P(11.3f, 16.9f), P(7.1f, 12.7f), P(1.5f, 12));
    path.AddBezier(P(1.5f, 12), P(7.1f, 11.3f), P(11.3f, 7.1f), P(12, 1.5f));
    path.CloseFigure();
    Gdiplus::SolidBrush brush{Gdiplus::Color(color)};
    g.FillPath(&brush, &path);
}

/// The ♪ badge shown when the player gives no cover.
static void DrawNote(Gdiplus::Graphics& g, float x, float y, float size, UINT32 color) {
    Gdiplus::SolidBrush brush{Gdiplus::Color(color)};
    float u = size / 10;
    g.FillEllipse(&brush, x + 2.2f * u, y + 6.2f * u, 3.2f * u, 2.6f * u);
    g.FillRectangle(&brush, x + 4.6f * u, y + 1.6f * u, 0.9f * u, 6.2f * u);
    Gdiplus::PointF flag[] = {{x + 4.6f * u, y + 1.6f * u}, {x + 7.8f * u, y + 2.6f * u},
                              {x + 7.8f * u, y + 4.0f * u}, {x + 5.5f * u, y + 3.2f * u}};
    g.FillPolygon(&brush, flag, 4);
}

static void Render() {
    const Layout& L = g_layout;
    if (L.width <= 0 || L.height <= 0) return;
    float s = L.scale;
    Palette pal = CurrentPalette();

    BITMAPINFO bi = {};
    bi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth = L.width;
    bi.bmiHeader.biHeight = -L.height;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;

    HDC screen = GetDC(nullptr);
    HDC mem = CreateCompatibleDC(screen);
    void* bits = nullptr;
    HBITMAP dib = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &bits, nullptr, 0);
    if (!dib) {
        DeleteDC(mem);
        ReleaseDC(nullptr, screen);
        return;
    }
    HGDIOBJ old = SelectObject(mem, dib);

    {
        Gdiplus::Bitmap bmp(L.width, L.height, L.width * 4, PixelFormat32bppPARGB, (BYTE*)bits);
        Gdiplus::Graphics g(&bmp);
        g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
        g.SetTextRenderingHint(Gdiplus::TextRenderingHintAntiAliasGridFit);
        g.SetPixelOffsetMode(Gdiplus::PixelOffsetModeHalf);

        // The island: .bar surface and 1px border.
        float iy = L.islandY + 0.5f, ih = L.islandH - 1.0f;
        {
            Gdiplus::GraphicsPath island;
            AddRoundRect(island, L.mainX + 0.5f, iy, L.width - L.mainX - 1.0f, ih, pal.islandRadius * s);
            Gdiplus::SolidBrush fill{Gdiplus::Color(pal.surface)};
            g.FillPath(&fill, &island);
            StrokeIsland(g, island, pal, iy, ih);
        }
        float cy = L.islandY + L.islandH / 2;

        // Hover surface on the info chip or a button.
        if (g_hover != PART_NONE) {
            float hx, hw;
            if (g_hover == PART_INFO) {
                hx = L.compact ? L.mainX + 3 * s : L.textX - 6 * s;
                hw = L.compact ? L.width - L.mainX - 6 * s : L.textW + 12 * s;
            } else {
                hx = L.buttonsX + (g_hover - PART_PREV) * BTN_W * s;
                hw = BTN_W * s;
            }
            Gdiplus::GraphicsPath path;
            AddRoundRect(path, hx, cy - BTN_H * s / 2, hw, BTN_H * s, std::min<float>(pal.controlRadius, BTN_H / 2) * s);
            Gdiplus::SolidBrush brush{Gdiplus::Color(pal.surfaceHover)};
            g.FillPath(&brush, &path);
        }

        // Cover island: a squircle filled by the cover, bordered like the
        // other islands, the border turning accent while playing.
        if (L.showArt) {
            float a = L.artSize - 1.0f, ax = L.artX + 0.5f, ay = iy;
            Gdiplus::GraphicsPath shape;
            AddSquircle(shape, ax, ay, a, SQUIRCLE_N);
            if (g_state.cover) {
                g.SetClip(&shape);
                g.SetInterpolationMode(Gdiplus::InterpolationModeHighQualityBicubic);
                g.DrawImage(g_state.cover.get(), Gdiplus::RectF(ax, ay, a, a));
                g.ResetClip();
            } else {
                Gdiplus::SolidBrush fill{Gdiplus::Color(pal.surface)};
                g.FillPath(&fill, &shape);
                float n = a * 0.45f;
                DrawNote(g, ax + (a - n) / 2, ay + (a - n) / 2, n, pal.textDim);
            }
            if (g_state.playing) {
                Gdiplus::Pen ring(Gdiplus::Color(pal.accentMuted), 1.0f);
                g.DrawPath(&ring, &shape);
            } else {
                StrokeIsland(g, shape, pal, ay, a);
            }
        }

        // Title, star, artist on one row, each cut with an ellipsis.
        {
            Gdiplus::StringFormat format(Gdiplus::StringFormat::GenericTypographic());
            format.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);
            format.SetTrimming(Gdiplus::StringTrimmingEllipsisCharacter);
            format.SetLineAlignment(Gdiplus::StringAlignmentCenter);

            Gdiplus::Font titleFont(FontName(), (L.compact ? COMPACT_SIZE : TITLE_SIZE) * s,
                                    L.compact ? Gdiplus::FontStyleRegular : Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
            Gdiplus::Font artistFont(FontName(), (L.compact ? COMPACT_SIZE : ARTIST_SIZE) * s,
                                     Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
            if (L.compact)
                DrawGlyph(g, PART_TOGGLE, g_state.playing, L.glyphX + COMPACT_GLYPH * s / 2, cy, COMPACT_GLYPH * s,
                          pal.accent);
            const std::wstring& title = g_state.title.empty() ? g_state.app : g_state.title;
            Gdiplus::SolidBrush titleBrush{Gdiplus::Color(g_hover == PART_INFO ? pal.textActive : pal.text)};
            Gdiplus::SolidBrush artistBrush{Gdiplus::Color(pal.textDim)};

            float rowH = std::ceil(std::max({TITLE_SIZE, ARTIST_SIZE, COMPACT_SIZE}) * s * 1.4f);
            float top = cy - rowH / 2;
            g.DrawString(title.c_str(), -1, &titleFont, Gdiplus::RectF(L.textX, top, L.titleDrawW + 1, rowH), &format,
                         &titleBrush);
            if (!g_state.artist.empty()) {
                if (L.compact) {
                    g.DrawString(COMPACT_SEP, -1, &artistFont, Gdiplus::RectF(L.starX, top, L.sepW + 1, rowH), &format,
                                 &artistBrush);
                } else if (pal.grid) {
                    // Sans themes: a plain dot instead of Riftwalker's star.
                    float d = 4 * s;
                    Gdiplus::SolidBrush dot{Gdiplus::Color(pal.textDim)};
                    g.FillEllipse(&dot, L.starX + (STAR * s - d) / 2, cy - d / 2, d, d);
                } else {
                    DrawStar(g, L.starX, cy - STAR * s / 2, STAR * s, pal.accent);
                }
                g.DrawString(g_state.artist.c_str(), -1, &artistFont,
                             Gdiplus::RectF(L.artistX, top, L.artistDrawW + 1, rowH), &format, &artistBrush);
            }
        }

        // Controls.
        if (L.showControls) {
            const int parts[] = {PART_PREV, PART_TOGGLE, PART_NEXT};
            for (int i = 0; i < 3; i++) {
                int part = parts[i];
                bool enabled = part == PART_PREV ? g_state.canPrev : part == PART_NEXT ? g_state.canNext : g_state.canToggle;
                UINT32 color = !enabled ? WithAlpha(pal.textDim, (pal.textDim >> 24) / 2)
                               : g_hover == part ? pal.textActive
                               : part == PART_TOGGLE ? pal.text
                                                     : pal.textDim;
                float bx = L.buttonsX + i * BTN_W * s;
                DrawGlyph(g, part, g_state.playing, bx + BTN_W * s / 2, cy, ICON * s, color);
            }
        }

        // Progress: Riftwalker's .ln, a 2px track along the island's bottom.
        if (ShowProgress()) {
            float x0 = L.mainX + PROGRESS_INSET * s, w = L.width - L.mainX - PROGRESS_INSET * s * 2;
            float y = L.islandY + L.islandH - (PROGRESS_BOTTOM + PROGRESS_H) * s;
            float h = PROGRESS_H * s;
            Gdiplus::SolidBrush track{Gdiplus::Color(pal.surfaceHover)};
            g.FillRectangle(&track, x0, y, w, h);
            float done = (float)(PositionNow() / g_state.duration) * w;
            if (done > 0) {
                Gdiplus::SolidBrush fill{Gdiplus::Color(pal.accent)};
                g.FillRectangle(&fill, x0, y, std::min(done, w), h);
            }
        }
    }

    POINT dst = {L.screen.left, L.screen.top};
    SIZE size = {L.width, L.height};
    POINT src = {0, 0};
    BLENDFUNCTION blend = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
    UpdateLayeredWindow(g_hwnd, screen, &dst, &size, mem, &src, 0, &blend, ULW_ALPHA);

    SelectObject(mem, old);
    DeleteObject(dib);
    DeleteDC(mem);
    ReleaseDC(nullptr, screen);
}

/* ---------- Refresh ---------- */

static void Refresh(bool force) {
    Layout next;
    if (!ShouldShow() || !ComputeLayout(next)) {
        if (g_visible) ShowWindow(g_hwnd, SW_HIDE);
        g_visible = false;
        ScheduleProgress();
        return;
    }
    g_layout = next;

    // Follow the taskbar's topmost state so fullscreen apps cover us too.
    bool tbTopmost = (GetWindowLongW(g_taskbar, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0;
    if (tbTopmost != g_topmost || force) {
        g_topmost = tbTopmost;
        SetWindowPos(g_hwnd, tbTopmost ? HWND_TOPMOST : HWND_NOTOPMOST, 0, 0, 0, 0,
                     SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }

    Render();
    if (!g_visible) {
        ShowWindow(g_hwnd, SW_SHOWNOACTIVATE);
        g_visible = true;
    }
    ScheduleProgress();
}

/// The cheap steady check: taskbar and tray rects, visibility and topmost state.
static void Track() {
    HWND taskbar = FindWindowW(L"Shell_TrayWnd", nullptr);
    if (taskbar != g_taskbar) {
        g_taskbar = taskbar;
        // Owned by the taskbar: stays above it and out of Alt+Tab.
        SetWindowLongPtrW(g_hwnd, GWLP_HWNDPARENT, (LONG_PTR)taskbar);
    }
    if (!g_state.has) return;  // nothing to place

    RECT tb = {}, tray = {};
    if (g_taskbar) {
        GetWindowRect(g_taskbar, &tb);
        if (HWND notify = FindWindowExW(g_taskbar, nullptr, L"TrayNotifyWnd", nullptr)) GetWindowRect(notify, &tray);
    }
    bool moved = !EqualRect(&tb, &g_lastTb) || !EqualRect(&tray, &g_lastTray);
    g_lastTb = tb;
    g_lastTray = tray;
    bool shown = ShouldShow();
    bool topmost = g_taskbar && (GetWindowLongW(g_taskbar, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0;
    if (moved || shown != g_visible || (g_visible && topmost != g_topmost)) Refresh(false);
}

/* ---------- Input ---------- */

static int PartAt(int x, int y) {
    const Layout& L = g_layout;
    float s = L.scale;
    float cy = L.islandY + L.islandH / 2;
    if (y < cy - BTN_H * s / 2 || y > cy + BTN_H * s / 2) return PART_NONE;
    if (L.showControls && x >= L.buttonsX && x < L.buttonsX + BTN_W * 3 * s)
        return PART_PREV + (int)((x - L.buttonsX) / (BTN_W * s));
    if (L.showArt && x >= L.artX && x < L.artX + L.artSize) return PART_INFO;
    if (x >= L.textX - 6 * s && x < L.textX + L.textW + 6 * s) return PART_INFO;
    return PART_NONE;
}

static std::wstring Lower(std::wstring s) {
    for (auto& c : s) c = towlower(c);
    return s;
}

/// Brings the player's window forward. The session only names the app (an
/// exe name like Spotify.exe, or a packaged app id), so match it against
/// each window's process.
static void FocusPlayer() {
    std::wstring id = Lower(g_state.app);
    if (size_t bang = id.rfind(L'!'); bang != std::wstring::npos) id = id.substr(bang + 1);
    if (id.size() > 4 && id.compare(id.size() - 4, 4, L".exe") == 0) id.resize(id.size() - 4);
    if (id.empty()) return;

    struct Search {
        std::wstring id;
        HWND found;
    } search{id, nullptr};

    EnumWindows(
        [](HWND hwnd, LPARAM lp) -> BOOL {
            auto* search = (Search*)lp;
            if (!IsWindowVisible(hwnd) || GetWindow(hwnd, GW_OWNER) ||
                (GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW) || GetWindowTextLengthW(hwnd) == 0)
                return TRUE;
            DWORD pid = 0;
            GetWindowThreadProcessId(hwnd, &pid);
            HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
            if (!process) return TRUE;
            wchar_t path[MAX_PATH];
            DWORD len = MAX_PATH;
            bool match = false;
            if (QueryFullProcessImageNameW(process, 0, path, &len)) {
                std::wstring name = Lower(path);
                if (size_t slash = name.rfind(L'\\'); slash != std::wstring::npos) name = name.substr(slash + 1);
                if (name.size() > 4) name.resize(name.size() - 4);
                match = name == search->id;
            }
            CloseHandle(process);
            if (match) {
                search->found = hwnd;
                return FALSE;
            }
            return TRUE;
        },
        (LPARAM)&search);

    if (search.found) {
        if (IsIconic(search.found)) ShowWindow(search.found, SW_RESTORE);
        SetForegroundWindow(search.found);
    }
}

static void Command(int part) {
    Session session = CurrentSession();
    if (!session) return;
    try {
        // Fire and forget: the session's events bring the new state.
        if (part == PART_PREV) session.TrySkipPreviousAsync();
        else if (part == PART_NEXT) session.TrySkipNextAsync();
        else if (part == PART_TOGGLE) session.TryTogglePlayPauseAsync();
    } catch (...) {
    }
}

static LRESULT CALLBACK WndProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
    switch (msg) {
        case WM_TIMER:
            if (wParam == TIMER_TRACK) Track();
            else if (wParam == TIMER_PROGRESS && g_visible) Render();
            return 0;

        case WM_APP_MEDIA: {
            {
                std::lock_guard lock(g_mediaLock);
                g_state = g_latest;
            }
            Refresh(false);
            return 0;
        }

        case WM_MOUSEACTIVATE:
            return MA_NOACTIVATE;

        case WM_MOUSEMOVE: {
            if (!g_tracking) {
                TRACKMOUSEEVENT tme = {sizeof(tme), TME_LEAVE, hwnd, 0};
                g_tracking = TrackMouseEvent(&tme);
            }
            int part = PartAt((short)LOWORD(lParam), (short)HIWORD(lParam));
            if (part != g_hover) {
                g_hover = part;
                Render();
            }
            return 0;
        }

        case WM_MOUSELEAVE:
            g_tracking = false;
            g_pressed = PART_NONE;
            if (g_hover != PART_NONE) {
                g_hover = PART_NONE;
                Render();
            }
            return 0;

        case WM_LBUTTONDOWN:
            g_pressed = PartAt((short)LOWORD(lParam), (short)HIWORD(lParam));
            return 0;

        case WM_LBUTTONUP: {
            int part = PartAt((short)LOWORD(lParam), (short)HIWORD(lParam));
            if (part != PART_NONE && part == g_pressed) {
                if (part == PART_INFO) FocusPlayer();
                else Command(part);
            }
            g_pressed = PART_NONE;
            return 0;
        }

        case WM_SETTINGCHANGE:
        case WM_DWMCOLORIZATIONCOLORCHANGED:
        case WM_DISPLAYCHANGE:
            ReadTheme();
            if (g_visible) Refresh(true);
            return 0;

        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
    }
    return DefWindowProcW(hwnd, msg, wParam, lParam);
}

/* ---------- Thread ---------- */

static DWORD WINAPI ThreadProc(LPVOID) {
    winrt::init_apartment(winrt::apartment_type::multi_threaded);

    Gdiplus::GdiplusStartupInput gdiInput;
    Gdiplus::GdiplusStartup(&g_gdiplusToken, &gdiInput, nullptr);

    WNDCLASSW wc = {};
    wc.lpfnWndProc = WndProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = CLASS_NAME;
    wc.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));
    RegisterClassW(&wc);

    g_hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, CLASS_NAME, L"",
                             WS_POPUP, 0, 0, 1, 1, nullptr, nullptr, wc.hInstance, nullptr);
    if (!g_hwnd) {
        Wh_Log(L"CreateWindowEx failed: %u", GetLastError());
    } else {
        ReadTheme();
        Track();
        SetTimer(g_hwnd, TIMER_TRACK, TRACK_MS, nullptr);
        StartMedia();

        MSG msg;
        while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
            if (!msg.hwnd && msg.message == WM_APP_SETTINGS) {
                delete g_settings;
                g_settings = (Settings*)msg.lParam;
                Refresh(true);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        StopMedia();
        if (IsWindow(g_hwnd)) DestroyWindow(g_hwnd);
        g_hwnd = nullptr;
    }

    // Drain a settings message that raced with shutdown.
    MSG msg;
    while (PeekMessageW(&msg, nullptr, WM_APP_SETTINGS, WM_APP_SETTINGS, PM_REMOVE)) delete (Settings*)msg.lParam;

    g_state = State();  // drop the cover before GDI+ goes
    UnregisterClassW(CLASS_NAME, wc.hInstance);
    Gdiplus::GdiplusShutdown(g_gdiplusToken);
    winrt::uninit_apartment();
    return 0;
}

/* ---------- Windhawk entry points ---------- */

BOOL Wh_ModInit() {
    Wh_Log(L"Init");
    g_settings = LoadSettings();
    g_stopping = false;
    g_thread = CreateThread(nullptr, 0, ThreadProc, nullptr, 0, &g_threadId);
    return g_thread != nullptr;
}

void Wh_ModUninit() {
    Wh_Log(L"Uninit");
    if (!g_thread) return;

    // The thread may not have a message queue yet, so keep asking.
    for (int i = 0; i < 100; i++) {
        PostThreadMessageW(g_threadId, WM_QUIT, 0, 0);
        if (WaitForSingleObject(g_thread, 50) != WAIT_TIMEOUT) break;
    }
    CloseHandle(g_thread);
    g_thread = nullptr;

    delete g_settings;
    g_settings = nullptr;
}

void Wh_ModSettingsChanged() {
    Settings* next = LoadSettings();
    if (!g_thread || !PostThreadMessageW(g_threadId, WM_APP_SETTINGS, 0, (LPARAM)next)) delete next;
}
