// ==WindhawkMod==
// @id              riftwalker-workspaces
// @name            Riftwalker Workspaces
// @description     Virtual desktop pips on the Windows 11 taskbar: click or scroll to switch, and each desktop gets its last window focused again
// @version         0.6.2
// @author          dezamagire
// @include         explorer.exe
// @architecture    x86-64
// @compilerOptions -lole32 -loleaut32 -lgdiplus -lgdi32 -luser32 -ladvapi32 -lmsimg32
// ==/WindhawkMod==

// ==WindhawkModReadme==
/*
# Riftwalker Workspaces

The workspace switcher from Riftwalker, running inside the stock Windows 11
taskbar.

- One pip per virtual desktop; the current one is highlighted by a sliding
  accent block.
- A dot under a pip means that desktop has windows on it.
- Click a pip to switch; scroll over the pips to step through desktops.
- Win+1 to Win+9 switch to desktops 1 to 9 (replacing Windows' "open
  pinned app N" shortcut while enabled). Win+Shift+1 to 9 move the focused
  window to that desktop and keep you where you are.
- When you return to a desktop (by any means: pips, hotkeys, Win+Ctrl+Arrow,
  Task View), the window you last used there gets focus back.
- Colors and font come from Riftwalker's themes (void, nord, catppuccin...),
  or "windows" to follow the Windows accent and light/dark mode.

The pips sit in a small window drawn over the taskbar, so they follow the
taskbar's position and auto-hide.

With the default centered position, set Settings > Personalization >
Taskbar > Taskbar behaviors > Taskbar alignment to Left so app icons don't sit
under the pips, the way Riftwalker keeps its window list on the left.

## Limits

- Uses the undocumented virtual desktop COM interfaces for Windows 11 24H2
  (build 26100). Other builds will show nothing; check the mod log.
- Primary taskbar only.
- The Riftwalker font is JetBrains Mono; install it for Windows, or the pips
  fall back to Cascadia Mono, then Consolas.
*/
// ==/WindhawkModReadme==

// ==WindhawkModSettings==
/*
- anchor: center
  $name: Position
  $options:
  - center: Center of the taskbar
  - left: Left edge of the taskbar
  - right: Left of the system tray
- offset: 0
  $name: Offset (px at 100% scale)
  $description: Distance from the edge for left/right; shift to the right (negative is left) for center.
- hotkeys: true
  $name: Win+1-9 switch desktops, Win+Shift+1-9 move the window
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
- names: ""
  $name: Desktop names
  $description: Comma-separated labels by position, e.g. "web,code,chat". Blank uses numbers.
- wheel: true
  $name: Scroll to switch
- wrap: true
  $name: Wrap around when scrolling
- refocus: true
  $name: Refocus the last window on each desktop
- animate: true
  $name: Animate desktop switches
  $description: Play Windows' own slide when switching from the pips or hotkeys, like Ctrl+Win+Arrow.
- island: true
  $name: Island
  $description: Draw the pips on their own rounded, bordered island, matching islands restyled with the Taskbar Styler mod.
- accent: ""
  $name: Accent color
  $description: Hex like #7aa2f7, overriding the theme's accent. Blank keeps the theme's.
*/
// ==/WindhawkModSettings==

#include <windows.h>
#include <objbase.h>
#include <objectarray.h>
#include <servprov.h>
#include <shobjidl.h>
#include <gdiplus.h>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <string>
#include <vector>

/* ---------- Undocumented virtual desktop interfaces (24H2) ---------- */

static const CLSID CLSID_ImmersiveShell_ = {
    0xC2F03A33, 0x21F5, 0x47FA, {0xB4, 0xBB, 0x15, 0x63, 0x62, 0xA2, 0xF2, 0x39}};
static const GUID SID_VDManagerInternal = {
    0xC5E0CDCA, 0x7B6E, 0x41B2, {0x9F, 0xC4, 0xD9, 0x39, 0x75, 0xCC, 0x46, 0x7B}};
static const IID IID_VDManagerInternal = {
    0x53F5CA0B, 0x158F, 0x4124, {0x90, 0x0C, 0x05, 0x71, 0x58, 0x06, 0x0B, 0x27}};
static const IID IID_VDesktop = {
    0x3F07F4BE, 0xB107, 0x441A, {0xAF, 0x0F, 0x39, 0xD8, 0x25, 0x29, 0x07, 0x2C}};

// Documented, but declared here so we don't depend on uuid.lib exports.
static const CLSID CLSID_VDManager = {
    0xAA509086, 0x5CA9, 0x4C25, {0x8F, 0x95, 0x58, 0x9D, 0x3C, 0x07, 0xB4, 0x8A}};
static const IID IID_VDManager = {
    0xA5CD92FF, 0x29BE, 0x454C, {0x8D, 0x04, 0xD8, 0x28, 0x79, 0xFB, 0x3F, 0x1B}};
static const IID IID_ServiceProvider = {
    0x6D5140C1, 0x7436, 0x11CE, {0x80, 0x34, 0x00, 0xAA, 0x00, 0x60, 0x09, 0xFA}};
static const GUID ZERO_GUID = {};

struct IVDesktop : IUnknown {
    virtual BOOL STDMETHODCALLTYPE IsViewVisible(IUnknown* view) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetId(GUID* id) = 0;
};

// Slot order for the 24H2 interface (IID 53F5CA0B); later builds may differ.
static const IID IID_AppViewCollection = {
    0x1841C6D7, 0x4F9D, 0x42C0, {0xAF, 0x41, 0x87, 0x47, 0x53, 0x8F, 0x10, 0xE5}};

// Only the methods up to GetViewForHwnd are used.
struct IAppViewCollection : IUnknown {
    virtual HRESULT STDMETHODCALLTYPE GetViews(IObjectArray** views) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetViewsByZOrder(IObjectArray** views) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetViewsByAppUserModelId(PCWSTR appId, IObjectArray** views) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetViewForHwnd(HWND hwnd, IUnknown** view) = 0;
};

struct IVDManagerInternal : IUnknown {
    virtual HRESULT STDMETHODCALLTYPE GetCount(UINT* count) = 0;
    virtual HRESULT STDMETHODCALLTYPE MoveViewToDesktop(IUnknown* view, IVDesktop* desktop) = 0;
    virtual BOOL STDMETHODCALLTYPE CanViewMoveDesktops(IUnknown* view) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetCurrentDesktop(IVDesktop** desktop) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetDesktops(IObjectArray** desktops) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetAdjacentDesktop(IVDesktop* from, int direction, IVDesktop** desktop) = 0;
    virtual HRESULT STDMETHODCALLTYPE SwitchDesktop(IVDesktop* desktop) = 0;
    // Placeholders keep the slots below at their real positions; never called.
    virtual HRESULT STDMETHODCALLTYPE SwitchDesktopAndMoveForegroundView(IVDesktop* desktop) = 0;
    virtual HRESULT STDMETHODCALLTYPE CreateDesktop(IVDesktop** desktop) = 0;
    virtual HRESULT STDMETHODCALLTYPE MoveDesktop(IVDesktop* desktop, int index) = 0;
    virtual HRESULT STDMETHODCALLTYPE RemoveDesktop(IVDesktop* desktop, IVDesktop* fallback) = 0;
    virtual HRESULT STDMETHODCALLTYPE FindDesktop(const GUID* id, IVDesktop** desktop) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetDesktopSwitchIncludeExcludeViews(IVDesktop* desktop, IObjectArray** a,
                                                                          IObjectArray** b) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetDesktopName(IVDesktop* desktop, void* name) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetDesktopWallpaper(IVDesktop* desktop, void* path) = 0;
    virtual HRESULT STDMETHODCALLTYPE UpdateWallpaperPathForAllDesktops(void* path) = 0;
    virtual HRESULT STDMETHODCALLTYPE CopyDesktopState(IUnknown* view0, IUnknown* view1) = 0;
    virtual HRESULT STDMETHODCALLTYPE CreateRemoteDesktop(void* path, IVDesktop** desktop) = 0;
    virtual HRESULT STDMETHODCALLTYPE SwitchRemoteDesktop(IVDesktop* desktop, void* switchType) = 0;
    // The slide Windows plays for Ctrl+Win+Arrow; plain SwitchDesktop cuts instantly.
    virtual HRESULT STDMETHODCALLTYPE SwitchDesktopWithAnimation(IVDesktop* desktop) = 0;
};

/* ---------- Settings ---------- */

struct Settings {
    int anchor = 0;  // 0 center, 1 left, 2 right
    int offset = 0;
    bool hotkeys = true;
    std::wstring theme = L"void";
    std::vector<std::wstring> names;
    bool wheel = true;
    bool wrap = true;
    bool refocus = true;
    bool island = true;
    bool animate = true;
    bool hasAccent = false;
    COLORREF accent = 0;
};

static std::wstring Trim(const std::wstring& s) {
    size_t a = s.find_first_not_of(L" \t");
    if (a == std::wstring::npos) return L"";
    size_t b = s.find_last_not_of(L" \t");
    return s.substr(a, b - a + 1);
}

static Settings* LoadSettings() {
    auto* s = new Settings();

    PCWSTR anchor = Wh_GetStringSetting(L"anchor");
    s->anchor = !anchor ? 0 : !wcscmp(anchor, L"left") ? 1 : !wcscmp(anchor, L"right") ? 2 : 0;
    Wh_FreeStringSetting(anchor);

    PCWSTR theme = Wh_GetStringSetting(L"theme");
    if (theme && *theme) s->theme = theme;
    Wh_FreeStringSetting(theme);

    s->hotkeys = Wh_GetIntSetting(L"hotkeys") != 0;

    s->offset = Wh_GetIntSetting(L"offset");
    s->wheel = Wh_GetIntSetting(L"wheel") != 0;
    s->wrap = Wh_GetIntSetting(L"wrap") != 0;
    s->refocus = Wh_GetIntSetting(L"refocus") != 0;
    s->island = Wh_GetIntSetting(L"island") != 0;
    s->animate = Wh_GetIntSetting(L"animate") != 0;

    PCWSTR names = Wh_GetStringSetting(L"names");
    if (names) {
        std::wstring all = names, part;
        for (wchar_t c : all) {
            if (c == L',') {
                s->names.push_back(Trim(part));
                part.clear();
            } else {
                part += c;
            }
        }
        if (!all.empty()) s->names.push_back(Trim(part));
    }
    Wh_FreeStringSetting(names);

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

    return s;
}

/* ---------- Globals (owned by the worker thread unless noted) ---------- */

#define WM_APP_SETTINGS (WM_APP + 1)
#define WM_APP_HOTKEY (WM_APP + 2)
#define WM_APP_MOVE (WM_APP + 3)

static const UINT TIMER_POLL = 1;
static const UINT TIMER_ANIM = 2;
static const UINT POLL_MS = 150;
static const ULONGLONG WINDOW_SCAN_MS = 1000;
static const ULONGLONG RECONNECT_MS = 5000;
static const ULONGLONG WHEEL_COOLDOWN_MS = 200;
// Refocus: let Windows finish the switch first, then ignore its own pick.
static const ULONGLONG SETTLE_MS = 150;
static const ULONGLONG QUIET_MS = 700;
static const double SLIDE_MS = 320.0;

static HANDLE g_thread = nullptr;            // set by init/uninit only
static DWORD g_threadId = 0;                 // set by init/uninit only
static Settings* g_settings = nullptr;

static HWND g_hwnd = nullptr;
static HWND g_taskbar = nullptr;
static ULONG_PTR g_gdiplusToken = 0;

static IVDManagerInternal* g_internal = nullptr;
static IVirtualDesktopManager* g_manager = nullptr;
static ULONGLONG g_lastConnect = 0;

static std::vector<GUID> g_ids;
static int g_current = -1;
static std::vector<bool> g_occupied;
static ULONGLONG g_lastScan = 0;
static ULONGLONG g_lastWheel = 0;

static bool g_light = false;
static COLORREF g_systemAccent = RGB(0x00, 0x78, 0xD4);
static int g_hover = -1;
static bool g_tracking = false;

struct Pip {
    float x, w;
    std::wstring label;
};

struct Layout {
    std::vector<Pip> pips;
    float scale = 1.0f;
    int width = 0, height = 0;
    RECT screen = {};
};

static Layout g_layout;
static bool g_visible = false;
static bool g_topmost = true;
static RECT g_lastTb = {}, g_lastTray = {};

// Sliding indicator (x/w in client px), animated with Riftwalker's overshoot curve.
static float g_slideFromX = 0, g_slideFromW = 0;
static float g_slideX = 0, g_slideW = 0;
static float g_slideToX = 0, g_slideToW = 0;
static ULONGLONG g_slideStart = 0;
// Dot workspaces (Lotus): the active slot and pill grow out of the old one
// over DOT_MS with OutCubic, as Lotus's Bar.qml does.
static const double DOT_MS = 260.0;
static int g_dotFrom = -1, g_dotTo = -1;
static ULONGLONG g_dotStart = 0;
static bool g_dotAnim = false;
static float g_dotE = 1;  // eased progress, 0..1
static bool g_sliding = false;
static bool g_slideInit = false;

// Refocus state.
struct LastFocus {
    GUID desktop;
    HWND hwnd;
};
static std::vector<LastFocus> g_lastFocus;
static GUID g_refocusDesktop = {};
static bool g_refocusKnown = false;
static ULONGLONG g_switchedAt = 0;
static bool g_refocusPending = false;

/* ---------- Virtual desktop access ---------- */

static void Disconnect() {
    if (g_internal) g_internal->Release();
    if (g_manager) g_manager->Release();
    g_internal = nullptr;
    g_manager = nullptr;
}

static bool Connect() {
    IServiceProvider* shell = nullptr;
    HRESULT hr = CoCreateInstance(CLSID_ImmersiveShell_, nullptr, CLSCTX_ALL,
                                  IID_ServiceProvider, (void**)&shell);
    if (FAILED(hr) || !shell) {
        Wh_Log(L"ImmersiveShell failed: 0x%08X", hr);
        return false;
    }

    hr = shell->QueryService(SID_VDManagerInternal, IID_VDManagerInternal, (void**)&g_internal);
    shell->Release();
    if (FAILED(hr) || !g_internal) {
        Wh_Log(L"IVirtualDesktopManagerInternal failed: 0x%08X (unsupported Windows build?)", hr);
        g_internal = nullptr;
        return false;
    }

    hr = CoCreateInstance(CLSID_VDManager, nullptr, CLSCTX_ALL, IID_VDManager, (void**)&g_manager);
    if (FAILED(hr) || !g_manager) {
        Wh_Log(L"IVirtualDesktopManager failed: 0x%08X", hr);
        Disconnect();
        return false;
    }

    return true;
}

static bool DesktopAt(IObjectArray* desktops, UINT index, IVDesktop** out) {
    *out = nullptr;
    return SUCCEEDED(desktops->GetAt(index, IID_VDesktop, (void**)out)) && *out;
}

/// Desktop IDs in Task View order, plus the current desktop's index.
static bool QueryDesktops(std::vector<GUID>& ids, int& current) {
    IVDesktop* cur = nullptr;
    if (FAILED(g_internal->GetCurrentDesktop(&cur)) || !cur) return false;
    GUID curId;
    HRESULT hr = cur->GetId(&curId);
    cur->Release();
    if (FAILED(hr)) return false;

    IObjectArray* desktops = nullptr;
    if (FAILED(g_internal->GetDesktops(&desktops)) || !desktops) return false;

    UINT count = 0;
    desktops->GetCount(&count);
    ids.clear();
    current = 0;
    bool ok = true;

    for (UINT i = 0; i < count; i++) {
        IVDesktop* desktop;
        GUID id;
        if (!DesktopAt(desktops, i, &desktop)) {
            ok = false;
            break;
        }
        hr = desktop->GetId(&id);
        desktop->Release();
        if (FAILED(hr)) {
            ok = false;
            break;
        }
        if (IsEqualGUID(id, curId)) current = (int)i;
        ids.push_back(id);
    }

    desktops->Release();
    return ok;
}

static void SwitchTo(int index) {
    if (!g_internal) return;

    IObjectArray* desktops = nullptr;
    if (FAILED(g_internal->GetDesktops(&desktops)) || !desktops) return;

    IVDesktop* desktop;
    if (DesktopAt(desktops, (UINT)index, &desktop)) {
        HRESULT hr = E_FAIL;
        if (!g_settings || g_settings->animate) hr = g_internal->SwitchDesktopWithAnimation(desktop);
        if (FAILED(hr)) hr = g_internal->SwitchDesktop(desktop);
        if (FAILED(hr)) Wh_Log(L"SwitchDesktop failed: 0x%08X", hr);
        desktop->Release();
    }
    desktops->Release();
}

/// Moves any app's top-level window to the desktop at `index` (port of
/// desktops.rs move_window). The public IVirtualDesktopManager only moves
/// windows the caller owns, so this goes through the shell's view collection.
static void MoveWindowTo(HWND hwnd, int index) {
    if (!g_internal || !IsWindow(hwnd)) return;

    IServiceProvider* shell = nullptr;
    if (FAILED(CoCreateInstance(CLSID_ImmersiveShell_, nullptr, CLSCTX_ALL, IID_ServiceProvider,
                                (void**)&shell)) || !shell)
        return;

    IAppViewCollection* views = nullptr;
    HRESULT hr = shell->QueryService(IID_AppViewCollection, IID_AppViewCollection, (void**)&views);
    shell->Release();
    if (FAILED(hr) || !views) {
        Wh_Log(L"IApplicationViewCollection failed: 0x%08X", hr);
        return;
    }

    IUnknown* view = nullptr;
    hr = views->GetViewForHwnd(hwnd, &view);
    views->Release();
    if (FAILED(hr) || !view) {
        Wh_Log(L"GetViewForHwnd failed: 0x%08X", hr);
        return;
    }

    IObjectArray* desktops = nullptr;
    if (SUCCEEDED(g_internal->GetDesktops(&desktops)) && desktops) {
        IVDesktop* desktop;
        if (DesktopAt(desktops, (UINT)index, &desktop)) {
            hr = g_internal->MoveViewToDesktop(view, desktop);
            if (FAILED(hr)) Wh_Log(L"MoveViewToDesktop failed: 0x%08X", hr);
            desktop->Release();
        }
        desktops->Release();
    }
    view->Release();
}

/// Desktop a window lives on; false for windows on all desktops or without one.
static bool DesktopOf(HWND hwnd, GUID* id) {
    if (!g_manager || FAILED(g_manager->GetWindowDesktopId(hwnd, id))) return false;
    return !IsEqualGUID(*id, ZERO_GUID);
}

/* ---------- Window scanning (occupied pips) ---------- */

static bool IsShellWindow(HWND hwnd) {
    wchar_t cls[64];
    if (!GetClassNameW(hwnd, cls, 64)) return true;
    return !wcscmp(cls, L"Shell_TrayWnd") || !wcscmp(cls, L"Shell_SecondaryTrayWnd") ||
           !wcscmp(cls, L"Progman") || !wcscmp(cls, L"WorkerW");
}

/// Windows a user would call an app window: visible, unowned, not a tool window, titled.
static bool IsAppWindow(HWND hwnd) {
    if (hwnd == g_hwnd || !IsWindowVisible(hwnd)) return false;
    LONG ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
    if ((ex & WS_EX_TOOLWINDOW) && !(ex & WS_EX_APPWINDOW)) return false;
    if (GetWindow(hwnd, GW_OWNER) && !(ex & WS_EX_APPWINDOW)) return false;
    if (GetWindowTextLengthW(hwnd) == 0) return false;
    return !IsShellWindow(hwnd);
}

static BOOL CALLBACK ScanWindow(HWND hwnd, LPARAM param) {
    auto* occupied = (std::vector<bool>*)param;
    GUID id;
    if (!IsAppWindow(hwnd) || !DesktopOf(hwnd, &id)) return TRUE;
    for (size_t i = 0; i < g_ids.size(); i++) {
        if (IsEqualGUID(g_ids[i], id)) {
            (*occupied)[i] = true;
            break;
        }
    }
    return TRUE;
}

static std::vector<bool> ScanOccupied() {
    std::vector<bool> occupied(g_ids.size(), false);
    EnumWindows(ScanWindow, (LPARAM)&occupied);
    return occupied;
}

/* ---------- Refocus (port of refocus.rs) ---------- */

/// SetForegroundWindow only works for the process that received the last
/// input event, so send a harmless unassigned key first.
static void ForceFocus(HWND hwnd) {
    INPUT keys[2] = {};
    keys[0].type = keys[1].type = INPUT_KEYBOARD;
    keys[0].ki.wVk = keys[1].ki.wVk = 0xE8;
    keys[1].ki.dwFlags = KEYEVENTF_KEYUP;
    SendInput(2, keys, sizeof(INPUT));
    SetForegroundWindow(hwnd);
}

static void RefocusTick(const GUID& current) {
    ULONGLONG now = GetTickCount64();

    if (!g_refocusKnown || !IsEqualGUID(g_refocusDesktop, current)) {
        // The first poll only learns where we are; later changes are switches.
        g_refocusPending = g_refocusKnown;
        g_refocusKnown = true;
        g_refocusDesktop = current;
        g_switchedAt = now;
    }

    ULONGLONG since = now - g_switchedAt;

    if (g_refocusPending) {
        if (since < SETTLE_MS) return;
        g_refocusPending = false;

        for (auto& entry : g_lastFocus) {
            if (!IsEqualGUID(entry.desktop, current)) continue;
            HWND hwnd = entry.hwnd;
            GUID where;
            if (IsWindow(hwnd) && IsWindowVisible(hwnd) && !IsIconic(hwnd) &&
                GetForegroundWindow() != hwnd && DesktopOf(hwnd, &where) &&
                IsEqualGUID(where, current)) {
                ForceFocus(hwnd);
            }
            break;
        }
        return;
    }

    if (since < QUIET_MS) return;

    HWND foreground = GetForegroundWindow();
    if (!foreground || !IsWindowVisible(foreground) || foreground == g_hwnd) return;
    if ((GetWindowLongW(foreground, GWL_EXSTYLE) & WS_EX_TOOLWINDOW) || IsShellWindow(foreground)) return;

    GUID where;
    if (!DesktopOf(foreground, &where) || !IsEqualGUID(where, current)) return;

    for (auto& entry : g_lastFocus) {
        if (IsEqualGUID(entry.desktop, current)) {
            entry.hwnd = foreground;
            return;
        }
    }
    g_lastFocus.push_back({current, foreground});
}

/* ---------- Win+1-9 (port of hotkeys.rs) ---------- */

// The hook lives on its own thread that does nothing else. Windows skips a
// low-level hook that doesn't answer within ~300ms (passing the key to its own
// shortcuts, e.g. Win+Shift+N "new window of pinned app N") and silently
// removes it after repeated timeouts, so it must never wait on COM or drawing.
static HANDLE g_hookThread = nullptr;
static DWORD g_hookThreadId = 0;
static std::atomic<bool> g_hotkeysEnabled{true};

static bool KeyDown(int vk) { return (GetAsyncKeyState(vk) & 0x8000) != 0; }

/// Runs on this mod's thread (low-level hooks call back on the installing
/// thread), so it can read g_settings directly. Keep it fast: it only posts.
static LRESULT CALLBACK KeyboardProc(int code, WPARAM wParam, LPARAM lParam) {
    if (code == HC_ACTION && (wParam == WM_KEYDOWN || wParam == WM_SYSKEYDOWN) && g_hotkeysEnabled) {
        auto* key = (KBDLLHOOKSTRUCT*)lParam;
        bool injected = (key->flags & LLKHF_INJECTED) != 0;
        bool win = KeyDown(VK_LWIN) || KeyDown(VK_RWIN);

        if (!injected && win && key->vkCode >= '1' && key->vkCode <= '9' && !KeyDown(VK_CONTROL) &&
            !KeyDown(VK_MENU)) {
            bool move = KeyDown(VK_SHIFT);
            // An unassigned key between Win down and up keeps Start from
            // opening when Win is released.
            INPUT mask[2] = {};
            mask[0].type = mask[1].type = INPUT_KEYBOARD;
            mask[0].ki.wVk = mask[1].ki.wVk = 0xE8;
            mask[1].ki.dwFlags = KEYEVENTF_KEYUP;
            SendInput(2, mask, sizeof(INPUT));

            // Win+Shift+N moves the focused window there (captured now, before
            // anything else can take focus); Win+N switches.
            if (move)
                PostMessageW(g_hwnd, WM_APP_MOVE, key->vkCode - '1', (LPARAM)GetForegroundWindow());
            else
                PostMessageW(g_hwnd, WM_APP_HOTKEY, key->vkCode - '1', 0);
            return 1;
        }
    }
    return CallNextHookEx(nullptr, code, wParam, lParam);
}

static DWORD WINAPI HookThreadProc(LPVOID) {
    HHOOK hook = SetWindowsHookExW(WH_KEYBOARD_LL, KeyboardProc, GetModuleHandleW(nullptr), 0);
    if (!hook) {
        Wh_Log(L"Keyboard hook failed: %u", GetLastError());
        return 1;
    }
    MSG msg;
    while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
    }
    UnhookWindowsHookEx(hook);
    return 0;
}

static void StopHookThread() {
    if (!g_hookThread) return;
    for (int i = 0; i < 100; i++) {
        PostThreadMessageW(g_hookThreadId, WM_QUIT, 0, 0);
        if (WaitForSingleObject(g_hookThread, 20) != WAIT_TIMEOUT) break;
    }
    CloseHandle(g_hookThread);
    g_hookThread = nullptr;
}

/* ---------- Theme ---------- */

static DWORD ReadDword(HKEY root, const wchar_t* path, const wchar_t* name, DWORD fallback) {
    DWORD value = 0, size = sizeof(value);
    if (RegGetValueW(root, path, name, RRF_RT_REG_DWORD, nullptr, &value, &size) == ERROR_SUCCESS)
        return value;
    return fallback;
}

static void ReadTheme() {
    g_light = ReadDword(HKEY_CURRENT_USER,
                        L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                        L"SystemUsesLightTheme", 0) != 0;
    // AccentColor is stored as 0xAABBGGRR, which is a COLORREF plus alpha.
    DWORD abgr = ReadDword(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\DWM", L"AccentColor",
                           0xFFD47800);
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
static UINT32 LerpColor(UINT32 a, UINT32 b, float t) {
    UINT32 out = 0;
    for (int shift = 0; shift < 32; shift += 8) {
        float ca = (a >> shift) & 0xFF, cb = (b >> shift) & 0xFF;
        out |= (UINT32)std::lround(ca + (cb - ca) * t) << shift;
    }
    return out;
}

static bool IsWindowsTheme() {
    return !g_settings || g_settings->theme == L"windows";
}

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

/* ---------- Layout and drawing ---------- */

// Riftwalker's pip metrics, in DIPs.
static const float PIP = 28, GAP = 4, TEXT_PAD = 9, FONT_SIZE = 12;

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

static const float ISLAND_PAD = 6;
// Dot workspaces (Lotus): slot widths, dot and active-pill sizes, island padding.
static const float DOT_SLOT = 18, DOT_SLOT_ACTIVE = 34, DOT = 8, DOT_ACTIVE_W = 22, DOT_PAD = 8;

static bool Island() { return !g_settings || g_settings->island; }

static std::wstring LabelFor(int index) {
    if (g_settings && index < (int)g_settings->names.size() && !g_settings->names[index].empty())
        return g_settings->names[index];
    return std::to_wstring(index + 1);
}

static bool ComputeLayout(Layout& out) {
    if (!g_taskbar || g_ids.empty()) return false;

    RECT tb;
    if (!GetWindowRect(g_taskbar, &tb)) return false;

    out.scale = GetDpiForWindow(g_taskbar) / 96.0f;
    float s = out.scale;
    out.pips.clear();

    HDC screen = GetDC(nullptr);
    {
        Gdiplus::Graphics g(screen);
        Gdiplus::Font font(FontName(), FONT_SIZE * s, Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
        bool dots = CurrentPalette().dots;
        float pad = Island() ? (dots ? DOT_PAD : ISLAND_PAD) * s : 0;
        float gap = dots ? 0 : GAP * s;
        float x = pad;
        for (size_t i = 0; i < g_ids.size(); i++) {
            Pip pip;
            pip.label = LabelFor((int)i);
            if (dots) {
                // No labels: an 18px slot per dot, wider for the active pill.
                pip.w = std::round(((int)i == g_current ? DOT_SLOT_ACTIVE : DOT_SLOT) * s);
                pip.x = x;
                x += pip.w;
                out.pips.push_back(pip);
                continue;
            }
            Gdiplus::RectF bounds;
            g.MeasureString(pip.label.c_str(), -1, &font, Gdiplus::PointF(0, 0),
                            Gdiplus::StringFormat::GenericTypographic(), &bounds);
            pip.w = bounds.Width + TEXT_PAD * 2 * s;
            if (pip.w < PIP * s) pip.w = PIP * s;
            pip.w = std::ceil(pip.w);
            pip.x = x;
            x += pip.w + gap;
            out.pips.push_back(pip);
        }
        out.width = (int)std::ceil(x - gap + pad);
    }
    ReleaseDC(nullptr, screen);

    out.height = tb.bottom - tb.top;
    int anchor = g_settings ? g_settings->anchor : 0;
    int offset = (int)std::lround((g_settings ? g_settings->offset : 0) * s);
    int left = tb.left + (tb.right - tb.left - out.width) / 2 + offset;

    if (anchor == 1) {
        left = tb.left + offset;
    } else if (anchor == 2) {
        left = tb.right - offset - out.width;
        HWND tray = FindWindowExW(g_taskbar, nullptr, L"TrayNotifyWnd", nullptr);
        RECT tr;
        if (tray && GetWindowRect(tray, &tr) && tr.right > tr.left)
            left = tr.left - offset - out.width;
    }

    out.screen = {left, tb.top, left + out.width, tb.bottom};
    return true;
}

static void AddRoundRect(Gdiplus::GraphicsPath& path, float x, float y, float w, float h, float r) {
    float d = r * 2;
    if (d > w) d = w;
    if (d > h) d = h;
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
        // Nearly transparent instead of empty so the whole strip takes clicks.
        g.Clear(Gdiplus::Color(1, 0, 0, 0));

        float pipH = PIP * s;
        float top = std::floor((L.height - pipH) / 2);
        // Pip corners follow the theme, up to a full pill.
        float radius = std::min<float>(pal.controlRadius, PIP / 2) * s;

        // The island: the theme's surface and 1px border, its height and
        // corners from the palette.
        if (Island()) {
            float h = pal.islandHeight * s;
            float y = std::floor((L.height - h) / 2) + 0.5f;
            Gdiplus::GraphicsPath island;
            AddRoundRect(island, 0.5f, y, L.width - 1.0f, h - 1.0f, pal.islandRadius * s);
            Gdiplus::SolidBrush fill{Gdiplus::Color(pal.surface)};
            g.FillPath(&fill, &island);
            StrokeIsland(g, island, pal, y, h);
        }

        // Dot workspaces: 8px dots in the text color, dimmer when empty and
        // brighter on hover; the active one an accent pill. No slide.
        if (pal.dots) {
            float x = L.pips.empty() ? 0 : L.pips[0].x;
            for (size_t i = 0; i < L.pips.size(); i++) {
                // How active this dot is right now: 1 = fully, mid-animation between.
                float t = ((int)i == g_dotTo ? g_dotE : 0) + ((int)i == g_dotFrom && g_dotFrom != g_dotTo ? 1 - g_dotE : 0);
                bool occupied = i < g_occupied.size() && g_occupied[i];
                bool hover = (int)i == g_hover;
                float slot = std::round((DOT_SLOT + (DOT_SLOT_ACTIVE - DOT_SLOT) * t) * s);
                float w = (DOT + (DOT_ACTIVE_W - DOT) * t) * s, d = DOT * s;
                float dx = x + (slot - w) / 2, dy = std::floor((L.height - d) / 2);
                x += slot;
                UINT32 idle = WithAlpha(pal.text, (BYTE)(255 * (occupied ? (hover ? 0.95f : 0.75f)
                                                                         : (hover ? 0.65f : 0.4f))));
                UINT32 color = LerpColor(idle, pal.accent, t);
                Gdiplus::GraphicsPath path;
                AddRoundRect(path, dx, dy, w, d, d / 2);
                Gdiplus::SolidBrush brush{Gdiplus::Color(color)};
                g.FillPath(&brush, &path);
            }
        }

        // Hover surface.
        if (!pal.dots && g_hover >= 0 && g_hover < (int)L.pips.size() && g_hover != g_current) {
            const Pip& p = L.pips[g_hover];
            Gdiplus::GraphicsPath path;
            AddRoundRect(path, p.x, top, p.w, pipH, radius);
            Gdiplus::SolidBrush brush(Gdiplus::Color(pal.surfaceHover));
            g.FillPath(&brush, &path);
        }

        // Sliding accent block with a soft glow.
        if (!pal.dots && g_current >= 0 && g_slideW > 0) {
            for (int i = 3; i >= 1; i--) {
                float grow = i * 1.5f * s;
                Gdiplus::GraphicsPath glow;
                AddRoundRect(glow, g_slideX - grow, top - grow, g_slideW + grow * 2, pipH + grow * 2,
                             radius + grow);
                // Spread the theme's glow alpha over three rings.
                Gdiplus::SolidBrush brush(Gdiplus::Color((pal.accentGlow >> 24) / 3 << 24 | Rgb(pal.accentGlow)));
                g.FillPath(&brush, &glow);
            }
            Gdiplus::GraphicsPath path;
            AddRoundRect(path, g_slideX, top, g_slideW, pipH, radius);
            Gdiplus::SolidBrush brush(Gdiplus::Color(pal.accentMuted));
            g.FillPath(&brush, &path);
        }

        Gdiplus::StringFormat format;
        format.SetAlignment(Gdiplus::StringAlignmentCenter);
        format.SetLineAlignment(Gdiplus::StringAlignmentCenter);
        format.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);

        Gdiplus::Font regular(FontName(), FONT_SIZE * s, Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
        Gdiplus::Font bold(FontName(), FONT_SIZE * s, Gdiplus::FontStyleBold, Gdiplus::UnitPixel);

        for (size_t i = 0; !pal.dots && i < L.pips.size(); i++) {
            const Pip& p = L.pips[i];
            bool active = (int)i == g_current;
            bool occupied = i < g_occupied.size() && g_occupied[i];
            bool hover = (int)i == g_hover;

            UINT32 color = active ? pal.textActive : (hover || occupied) ? pal.text : pal.textDim;
            Gdiplus::SolidBrush text{Gdiplus::Color(color)};
            Gdiplus::RectF box(p.x, top - 1 * s, p.w, pipH);
            g.DrawString(p.label.c_str(), -1, active ? &bold : &regular, box, &format, &text);

            float cx = p.x + p.w / 2;
            float bottom = top + pipH - 3 * s;
            if (active) {
                // Accent underline, 14x3.
                Gdiplus::GraphicsPath bar;
                AddRoundRect(bar, cx - 7 * s, bottom - 3 * s, 14 * s, 3 * s, 1.5f * s);
                Gdiplus::SolidBrush brush(Gdiplus::Color(pal.accent));
                g.FillPath(&brush, &bar);
            } else if (occupied) {
                Gdiplus::SolidBrush dot(Gdiplus::Color(pal.textDim));
                g.FillEllipse(&dot, cx - 2 * s, bottom - 4 * s, 4 * s, 4 * s);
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

/* ---------- Slide animation: cubic-bezier(0.34, 1.4, 0.64, 1) ---------- */

static double Bezier(double t, double a, double b) {
    // One axis of a cubic bezier with endpoints 0 and 1.
    double u = 1 - t;
    return 3 * u * u * t * a + 3 * u * t * t * b + t * t * t;
}

static double Ease(double x) {
    const double x1 = 0.34, y1 = 1.4, x2 = 0.64, y2 = 1.0;
    double lo = 0, hi = 1, t = x;
    for (int i = 0; i < 24; i++) {
        t = (lo + hi) / 2;
        if (Bezier(t, x1, x2) < x) lo = t;
        else hi = t;
    }
    return Bezier(t, y1, y2);
}

static void SlideTo(float x, float w, bool snap) {
    if (snap || !g_slideInit) {
        g_slideX = g_slideToX = x;
        g_slideW = g_slideToW = w;
        g_slideInit = true;
        g_sliding = false;
        return;
    }
    if (x == g_slideToX && w == g_slideToW) return;
    g_slideFromX = g_slideX;
    g_slideFromW = g_slideW;
    g_slideToX = x;
    g_slideToW = w;
    g_slideStart = GetTickCount64();
    if (!g_sliding) {
        g_sliding = true;
        if (!g_dotAnim) SetTimer(g_hwnd, TIMER_ANIM, 15, nullptr);
    }
}

static void DotTo(int index, bool snap) {
    if (index == g_dotTo && !snap) return;
    if (snap || g_dotTo < 0) {
        g_dotFrom = g_dotTo = index;
        g_dotE = 1;
        g_dotAnim = false;
        return;
    }
    g_dotFrom = g_dotTo;
    g_dotTo = index;
    g_dotStart = GetTickCount64();
    g_dotE = 0;
    if (!g_dotAnim && !g_sliding) SetTimer(g_hwnd, TIMER_ANIM, 15, nullptr);
    g_dotAnim = true;
}

static void AnimFrame() {
    if (g_sliding) {
        double p = (GetTickCount64() - g_slideStart) / SLIDE_MS;
        if (p >= 1) {
            p = 1;
            g_sliding = false;
        }
        double e = Ease(p);
        g_slideX = (float)(g_slideFromX + (g_slideToX - g_slideFromX) * e);
        g_slideW = (float)(g_slideFromW + (g_slideToW - g_slideFromW) * e);
    }
    if (g_dotAnim) {
        double p = (GetTickCount64() - g_dotStart) / DOT_MS;
        if (p >= 1) {
            p = 1;
            g_dotAnim = false;
        }
        g_dotE = (float)(1 - std::pow(1 - p, 3));  // OutCubic
    }
    if (!g_sliding && !g_dotAnim) KillTimer(g_hwnd, TIMER_ANIM);
    Render();
}

/* ---------- Staying out of the desktop slide (port of shell.rs) ---------- */

static const CLSID CLSID_TaskbarList_ = {
    0x56FDF344, 0xFD6D, 0x11D0, {0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90}};
static const IID IID_TaskbarList_ = {
    0x56FDF342, 0xFD6D, 0x11D0, {0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90}};

static bool g_detached = false;

/// A window with a virtual-desktop view gets drawn into each desktop's slide,
/// so the pips look like a separate copy on every desktop. Re-showing it as a
/// tool window without a taskbar tab makes Windows drop that view: the pips
/// are then on every desktop and stay put during the slide. Same fix as
/// Riftwalker's detach_from_desktops.
static void DetachFromDesktops() {
    if (g_detached) return;
    g_detached = true;

    ShowWindow(g_hwnd, SW_HIDE);

    LONG ex = GetWindowLongW(g_hwnd, GWL_EXSTYLE);
    LONG wanted = (ex & ~WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW;
    if (wanted != ex) {
        SetWindowLongW(g_hwnd, GWL_EXSTYLE, wanted);
        SetWindowPos(g_hwnd, nullptr, 0, 0, 0, 0,
                     SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }

    ITaskbarList* list = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TaskbarList_, nullptr, CLSCTX_ALL, IID_TaskbarList_, (void**)&list)) &&
        list) {
        if (SUCCEEDED(list->HrInit())) list->DeleteTab(g_hwnd);
        list->Release();
    }

    ShowWindow(g_hwnd, SW_SHOWNOACTIVATE);

    GUID id;
    bool hasView = g_manager && SUCCEEDED(g_manager->GetWindowDesktopId(g_hwnd, &id)) &&
                   !IsEqualGUID(id, ZERO_GUID);
    Wh_Log(L"Pips window %s a virtual desktop view", hasView ? L"still has" : L"has no");
}

/* ---------- Refresh: state -> layout -> window ---------- */

static void Refresh(bool force) {
    Layout next;
    bool show = ComputeLayout(next) && IsWindowVisible(g_taskbar);

    if (!show) {
        if (g_visible) ShowWindow(g_hwnd, SW_HIDE);
        g_visible = false;
        return;
    }

    bool scaleChanged = next.scale != g_layout.scale;
    g_layout = next;

    if (g_current >= 0 && g_current < (int)g_layout.pips.size()) {
        const Pip& p = g_layout.pips[g_current];
        bool dots = CurrentPalette().dots;
        SlideTo(p.x, p.w, scaleChanged || !g_visible || dots);
        DotTo(g_current, scaleChanged || !g_visible || !dots);
    }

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
        DetachFromDesktops();
    }
}

static void Poll() {
    ULONGLONG now = GetTickCount64();


    HWND taskbar = FindWindowW(L"Shell_TrayWnd", nullptr);
    if (taskbar != g_taskbar) {
        g_taskbar = taskbar;
        // Owned by the taskbar: stays above it and out of Alt+Tab.
        SetWindowLongPtrW(g_hwnd, GWLP_HWNDPARENT, (LONG_PTR)taskbar);
    }

    if (!g_internal && now - g_lastConnect >= RECONNECT_MS) {
        g_lastConnect = now;
        Connect();
    }

    bool changed = false;

    if (g_internal) {
        std::vector<GUID> ids;
        int current = 0;
        if (QueryDesktops(ids, current)) {
            if (ids.size() != g_ids.size() ||
                !std::equal(ids.begin(), ids.end(), g_ids.begin(),
                            [](const GUID& a, const GUID& b) { return IsEqualGUID(a, b) != 0; })) {
                g_ids = ids;
                g_occupied.assign(ids.size(), false);
                g_lastScan = 0;
                changed = true;
            }
            if (current != g_current) {
                g_current = current;
                changed = true;
            }

            if (g_settings && g_settings->refocus) RefocusTick(g_ids[current]);

            if (now - g_lastScan >= WINDOW_SCAN_MS) {
                g_lastScan = now;
                auto occupied = ScanOccupied();
                if (occupied != g_occupied) {
                    g_occupied = occupied;
                    changed = true;
                }
                // Forget windows that closed.
                for (size_t i = 0; i < g_lastFocus.size();) {
                    if (!IsWindow(g_lastFocus[i].hwnd)) g_lastFocus.erase(g_lastFocus.begin() + i);
                    else i++;
                }
            }
        } else {
            // Explorer's desktop service went away; reconnect later.
            Wh_Log(L"Virtual desktop query failed; reconnecting");
            Disconnect();
            g_ids.clear();
            g_current = -1;
            changed = true;
        }
    }

    // The taskbar moves (auto-hide, resolution, DPI), so check the rect every tick.
    // The tray rect matters too: it shifts as the clock and icons change width.
    RECT tb = {}, tray = {};
    if (g_taskbar) {
        GetWindowRect(g_taskbar, &tb);
        HWND notify = FindWindowExW(g_taskbar, nullptr, L"TrayNotifyWnd", nullptr);
        if (notify) GetWindowRect(notify, &tray);
    }
    bool tbVisible = g_taskbar && IsWindowVisible(g_taskbar);
    bool moved = !EqualRect(&tb, &g_lastTb) || !EqualRect(&tray, &g_lastTray);
    g_lastTb = tb;
    g_lastTray = tray;
    bool topmost = g_taskbar && (GetWindowLongW(g_taskbar, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0;

    if (changed || moved || tbVisible != g_visible || topmost != g_topmost) Refresh(false);
}

/* ---------- Window ---------- */

static int PipAt(int x) {
    for (size_t i = 0; i < g_layout.pips.size(); i++) {
        const Pip& p = g_layout.pips[i];
        if (x >= p.x - GAP * g_layout.scale / 2 && x < p.x + p.w + GAP * g_layout.scale / 2) return (int)i;
    }
    return -1;
}

static LRESULT CALLBACK WndProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
    switch (msg) {
        case WM_TIMER:
            if (wParam == TIMER_POLL) Poll();
            else if (wParam == TIMER_ANIM) AnimFrame();
            return 0;

        case WM_MOUSEACTIVATE:
            return MA_NOACTIVATE;

        case WM_MOUSEMOVE: {
            if (!g_tracking) {
                TRACKMOUSEEVENT tme = {sizeof(tme), TME_LEAVE, hwnd, 0};
                g_tracking = TrackMouseEvent(&tme);
            }
            int hover = PipAt((short)LOWORD(lParam));
            if (hover != g_hover) {
                g_hover = hover;
                Render();
            }
            return 0;
        }

        case WM_MOUSELEAVE:
            g_tracking = false;
            if (g_hover != -1) {
                g_hover = -1;
                Render();
            }
            return 0;

        case WM_LBUTTONUP: {
            int index = PipAt((short)LOWORD(lParam));
            if (index >= 0 && index != g_current) {
                SwitchTo(index);
                Poll();
            }
            return 0;
        }

        case WM_MOUSEWHEEL: {
            int count = (int)g_ids.size();
            short delta = GET_WHEEL_DELTA_WPARAM(wParam);
            if (!g_settings || !g_settings->wheel || delta == 0 || count < 2 || g_current < 0) return 0;

            ULONGLONG now = GetTickCount64();
            if (now - g_lastWheel < WHEEL_COOLDOWN_MS) return 0;
            g_lastWheel = now;

            // Wheel down (negative delta) moves right, like Riftwalker.
            int next = g_current + (delta < 0 ? 1 : -1);
            if (g_settings->wrap) next = (next + count) % count;
            if (next >= 0 && next < count && next != g_current) {
                SwitchTo(next);
                Poll();
            }
            return 0;
        }

        case WM_APP_MOVE: {
            // Stay on the current desktop, like Riftwalker.
            HWND target = (HWND)lParam;
            if ((int)wParam < (int)g_ids.size() && target && target != g_hwnd && !IsShellWindow(target)) {
                MoveWindowTo(target, (int)wParam);
                g_lastScan = 0;  // refresh the occupied dots now
                Poll();
            }
            return 0;
        }

        case WM_APP_HOTKEY:
            if ((int)wParam < (int)g_ids.size() && (int)wParam != g_current) {
                SwitchTo((int)wParam);
                Poll();
            }
            return 0;

        case WM_SETTINGCHANGE:
        case WM_DWMCOLORIZATIONCOLORCHANGED:
        case WM_DISPLAYCHANGE:
            ReadTheme();
            Refresh(true);
            return 0;

        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
    }
    return DefWindowProcW(hwnd, msg, wParam, lParam);
}

static const wchar_t* CLASS_NAME = L"RiftwalkerWorkspaces";

static DWORD WINAPI ThreadProc(LPVOID) {
    if (FAILED(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED))) {
        Wh_Log(L"CoInitializeEx failed");
        return 1;
    }

    Gdiplus::GdiplusStartupInput gdiInput;
    Gdiplus::GdiplusStartup(&g_gdiplusToken, &gdiInput, nullptr);

    WNDCLASSW wc = {};
    wc.lpfnWndProc = WndProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = CLASS_NAME;
    wc.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));
    RegisterClassW(&wc);

    g_hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                             CLASS_NAME, L"", WS_POPUP, 0, 0, 1, 1,
                             nullptr, nullptr, wc.hInstance, nullptr);
    if (!g_hwnd) {
        Wh_Log(L"CreateWindowEx failed: %u", GetLastError());
    } else {
        ReadTheme();
        Poll();
        SetTimer(g_hwnd, TIMER_POLL, POLL_MS, nullptr);

        // Always installed; KeyboardProc checks the flag so it can be toggled live.
        g_hotkeysEnabled = g_settings && g_settings->hotkeys;
        g_hookThread = CreateThread(nullptr, 0, HookThreadProc, nullptr, 0, &g_hookThreadId);

        MSG msg;
        while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
            if (!msg.hwnd && msg.message == WM_APP_SETTINGS) {
                delete g_settings;
                g_settings = (Settings*)msg.lParam;
                g_hotkeysEnabled = g_settings->hotkeys;
                Refresh(true);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        StopHookThread();
        if (IsWindow(g_hwnd)) DestroyWindow(g_hwnd);
        g_hwnd = nullptr;
    }

    // Drain a settings message that raced with shutdown.
    MSG msg;
    while (PeekMessageW(&msg, nullptr, WM_APP_SETTINGS, WM_APP_SETTINGS, PM_REMOVE))
        delete (Settings*)msg.lParam;

    Disconnect();
    UnregisterClassW(CLASS_NAME, wc.hInstance);
    Gdiplus::GdiplusShutdown(g_gdiplusToken);
    CoUninitialize();
    return 0;
}

/* ---------- Windhawk entry points ---------- */

BOOL Wh_ModInit() {
    Wh_Log(L"Init");
    g_settings = LoadSettings();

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
