// Reading the screen, and knowing what is on it.
#include "parts.h"
#include <dwmapi.h>
#include <shellscalingapi.h>

std::vector<Screen> Screens()
{
#ifdef SNIPT_TESTS
    // SNIPT_SMALL_SCREEN=1 stands in for the machines that build this on GitHub, whose only screen is this small
    if (GetEnvironmentVariableW(L"SNIPT_SMALL_SCREEN", nullptr, 0)) return { { Box(0, 0, 1024, 768), Box(0, 0, 1024, 720), 1, true } };
#endif
    std::vector<Screen> list;
    EnumDisplayMonitors(nullptr, nullptr, [](HMONITOR monitor, HDC, LPRECT, LPARAM out) -> BOOL
    {
        MONITORINFO info = { sizeof info };
        GetMonitorInfoW(monitor, &info);
        UINT x = 96, y = 96;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &x, &y);
        ((std::vector<Screen>*)out)->push_back({ info.rcMonitor, info.rcWork, x / 96.f, (info.dwFlags & MONITORINFOF_PRIMARY) != 0 });
        return TRUE;
    }, (LPARAM)&list);
    if (list.empty()) list.push_back({ Box(0, 0, 1024, 768), Box(0, 0, 1024, 768), 1, true });
    return list;
}

Screen ScreenAt(const std::vector<Screen>& screens, POINT p)
{
    Screen best = screens[0];
    double nearest = 1e18;
    for (const Screen& s : screens)
    {
        double dx = std::max({ s.bounds.left - p.x, 0L, p.x - s.bounds.right + 1 });
        double dy = std::max({ s.bounds.top - p.y, 0L, p.y - s.bounds.bottom + 1 });
        double distance = dx * dx + dy * dy;
        if (distance < nearest) { nearest = distance; best = s; }
    }
    return best;
}

RECT VirtualBounds(const std::vector<Screen>& screens)
{
    RECT all = screens[0].bounds;
    for (const Screen& s : screens) all = Join(all, s.bounds);
    return all;
}

#ifdef SNIPT_TESTS
bool pretendScreen = false; // a hidden desktop has no pixels to copy
#endif

ImageRef GrabScreen(RECT area)
{
    int w = W(area), h = H(area);
    if (w <= 0 || h <= 0) return nullptr;
#ifdef SNIPT_TESTS
    if (pretendScreen)
    {
        auto grey = std::make_shared<Image>(w, h);
        std::fill_n(grey->px.get(), (size_t)w * h, 0xFF808080);
        return grey;
    }
#endif
    HDC screen = GetDC(nullptr), memory = CreateCompatibleDC(screen);
    BITMAPINFO info = {};
    info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    void* bits = nullptr;
    HBITMAP dib = CreateDIBSection(memory, &info, DIB_RGB_COLORS, &bits, nullptr, 0);
    ImageRef image;
    if (dib)
    {
        HGDIOBJ previous = SelectObject(memory, dib);
        if (BitBlt(memory, 0, 0, w, h, screen, area.left, area.top, SRCCOPY | CAPTUREBLT))
        {
            GdiFlush();
            image = std::make_shared<Image>(w, h);
            const Argb* from = (const Argb*)bits;
            Argb* to = image->px.get();
            for (size_t i = 0, n = (size_t)w * h; i < n; i++) to[i] = from[i] | 0xFF000000;
        }
        SelectObject(memory, previous);
        DeleteObject(dib);
    }
    DeleteDC(memory);
    ReleaseDC(nullptr, screen);
    if (image) RedoHdrScreens(*image, area); // this way of reading burns the bright parts of a screen with HDR on
    return image;
}

static bool IsWindows11()
{
    typedef LONG(WINAPI* Fn)(OSVERSIONINFOW*);
    OSVERSIONINFOW v = { sizeof v };
    auto fn = (Fn)(void*)GetProcAddress(GetModuleHandleW(L"ntdll"), "RtlGetVersion");
    return fn && fn(&v) == 0 && v.dwBuildNumber >= 22000;
}

wstring ProgramOf(HWND window)
{
    DWORD id = 0, length = 1024;
    wchar_t path[1024];
    GetWindowThreadProcessId(window, &id);
    HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, id);
    if (!process) return L"";
    const bool told = QueryFullProcessImageNameW(process, 0, path, &length) != 0;
    CloseHandle(process);
    const wchar_t* name = told ? wcsrchr(path, L'\\') : nullptr;
    return name ? name + 1 : L"";
}

// Front to back, so the first one under the pointer is the one the user sees.
std::vector<GrabbableWindow> VisibleWindows()
{
    std::vector<GrabbableWindow> list;
    EnumWindows([](HWND hwnd, LPARAM out) -> BOOL
    {
        if (!IsWindowVisible(hwnd) || IsIconic(hwnd)) return TRUE;
        int cloaked = 0;
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &cloaked, sizeof cloaked);
        if (cloaked || (GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TRANSPARENT)) return TRUE;
        DWORD affinity = 0; // windows that stay out of captures, Snipt's own among them, cannot be picked either
        if (GetWindowDisplayAffinity(hwnd, &affinity) && affinity == WDA_EXCLUDEFROMCAPTURE) return TRUE;
        wchar_t cls[64] = L"";
        GetClassNameW(hwnd, cls, 64);
        if (!wcscmp(cls, L"Progman") || !wcscmp(cls, L"WorkerW")) return TRUE;
        RECT r;
        if (FAILED(DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &r, sizeof r)) && !GetWindowRect(hwnd, &r)) return TRUE;
        if (W(r) < 8 || H(r) < 8) return TRUE;
        // Windows 11 rounds ordinary windows. A caption tells those apart from bars and custom popups.
        static const bool eleven = IsWindows11();
        bool caption = (GetWindowLongW(hwnd, GWL_STYLE) & WS_CAPTION) == WS_CAPTION;
        int titleBar = 0; // many programs draw their own, so this goes by where the close button is
        if (GetWindowLongW(hwnd, GWL_STYLE) & (WS_SYSMENU | WS_THICKFRAME))
        {
            RECT buttons = {}, whole = {};
            const int dpi = GetDpiForWindow(hwnd);
            GetWindowRect(hwnd, &whole);
            if (SUCCEEDED(DwmGetWindowAttribute(hwnd, DWMWA_CAPTION_BUTTON_BOUNDS, &buttons, sizeof buttons))) titleBar = whole.top + buttons.bottom - r.top;
            titleBar = std::clamp(titleBar, MulDiv(32, dpi, 96), MulDiv(48, dpi, 96));
        }
        ((std::vector<GrabbableWindow>*)out)->push_back({ r, eleven && caption && !IsZoomed(hwnd), hwnd, titleBar, CanvasOf(hwnd) });
        return TRUE;
    }, (LPARAM)&list);
    return list;
}

ImageRef Crop(const Image& source, RECT area)
{
    area = Clip(area, Box(0, 0, source.w, source.h));
    if (Empty(area)) return nullptr;
    auto image = std::make_shared<Image>(W(area), H(area));
    image->alpha = source.alpha;
    for (int y = 0; y < image->h; y++) memcpy(image->Row(y), source.Row(area.top + y) + area.left, (size_t)image->w * 4);
    return image;
}

void RoundCorners(Image& image, float radius, int corners)
{
    int n = (int)ceilf(radius);
    if (n < 1 || !corners || image.w < 2 * n || image.h < 2 * n) return;
    image.alpha = true;
    for (int y = 0; y < n; y++)
        for (int x = 0; x < n; x++)
        {
            float dx = radius - x - 0.5f, dy = radius - y - 0.5f;
            float cover = std::clamp(radius - sqrtf(dx * dx + dy * dy) + 0.5f, 0.f, 1.f);
            Argb alpha = (Argb)(cover * 255 + 0.5f) << 24;
            int right = image.w - 1 - x, bottom = image.h - 1 - y;
            auto fade = [&](int corner, Argb* p) { if (corners & corner) *p = (*p & 0xFFFFFF) | alpha; };
            fade(TopLeft, image.Row(y) + x);
            fade(TopRight, image.Row(y) + right);
            fade(BottomLeft, image.Row(bottom) + x);
            fade(BottomRight, image.Row(bottom) + right);
        }
}
