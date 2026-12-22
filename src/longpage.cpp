// Long pages: scroll the window under the selection, copy each step, and join the steps into one image.
#include "popups.h"
#include <atomic>
#include <dwmapi.h>
#include <thread>

static std::atomic<bool> stop, running;
static std::atomic<int> reached;
static const int stopKey = 50;

struct Progress : Window
{
    Surface back;
    float scale = 1;

    void Render()
    {
        RECT all = Box(0, 0, back.w, back.h), inside = Grow(all, -(int)(12 * scale));
        inside.top = 0;
        inside.bottom = all.bottom;
        Align start = settings.arabic ? Align::Right : Align::Left, end = settings.arabic ? Align::Left : Align::Right;
        back.Begin();
        back.Fill(all, kInk);
        back.Write(wstring(L(S::Scrolling)) + L"  " + std::to_wstring(reached.load()), inside, 13 * scale, Accent(), start);
        back.Write(L(S::StopScrolling), inside, 13 * scale, kPaper, end);
        back.End();
        Dirty();
    }

    LRESULT On(UINT message, WPARAM w, LPARAM l) override
    {
        if (message == WM_TIMER) { Render(); return 0; }
        if (message == WM_HOTKEY) { stop = true; return 0; }
        if (message == WM_ERASEBKGND) return 1;
        if (message == WM_PAINT)
        {
            PAINTSTRUCT paint;
            HDC dc = BeginPaint(hwnd, &paint);
            back.Present(dc, paint.rcPaint);
            EndPaint(hwnd, &paint);
            return 0;
        }
        if (message == WM_CLOSE) { UnregisterHotKey(hwnd, stopKey); Destroy(); return 0; }
        return Window::On(message, w, l);
    }
};

static Outline outline;
static Progress progress;

#ifdef SNIPT_TESTS
HWND wheelTo = nullptr; // scroll this window directly and leave the pointer to whoever is using the PC
#endif

// With Ctrl down the wheel zooms, with Shift it goes sideways, and Ctrl+L, which starts this, is often still held.
static void WaitForKeys()
{
    auto held = [] { return ((GetAsyncKeyState(VK_CONTROL) | GetAsyncKeyState(VK_SHIFT) | GetAsyncKeyState(VK_MENU)) & 0x8000) != 0; };
    while (!stop && held()) Sleep(15);
}

static void Scroll(int notches)
{
    WaitForKeys();
#ifdef SNIPT_TESTS
    if (wheelTo)
    {
        RECT r;
        GetWindowRect(wheelTo, &r);
        PostMessageW(wheelTo, WM_MOUSEWHEEL, MAKEWPARAM(0, -notches * WHEEL_DELTA), MAKELPARAM((r.left + r.right) / 2, (r.top + r.bottom) / 2));
        return;
    }
#endif
    INPUT wheel = {};
    wheel.type = INPUT_MOUSE;
    wheel.mi.dwFlags = MOUSEEVENTF_WHEEL;
    wheel.mi.mouseData = (DWORD)(-notches * WHEEL_DELTA);
    SendInput(1, &wheel, sizeof wheel);
}

// Pages animate their scrolling. Wait until two looks in a row are the same.
static ImageRef Settled(RECT area)
{
    ImageRef before = GrabScreen(area);
    for (int i = 0; i < 24; i++)
    {
        Sleep(30);
        ImageRef now = GrabScreen(area);
        if (!now || !before) return nullptr;
        if (i > 1 && !memcmp(before->px.get(), now->px.get(), (size_t)now->w * now->h * 4)) return now;
        before = now;
    }
    return before; // something on the page never stops moving; the stitcher copes with that
}

// The wheel goes to whatever is under the pointer, so once the user takes the mouse back there is no going on.
static bool MouseTaken(POINT centre)
{
#ifdef SNIPT_TESTS
    if (wheelTo) return false;
#endif
    POINT now;
    GetCursorPos(&now);
    return abs(now.x - centre.x) > 40 || abs(now.y - centre.y) > 40;
}

// "Whole page" means from its beginning, wherever the user happens to have scrolled to.
static void ToTop(RECT area, POINT centre)
{
    ImageRef before = Settled(area);
    for (ULONGLONG end = GetTickCount64() + 12000; before && !stop && !MouseTaken(centre) && GetTickCount64() < end;)
    {
        Scroll(-25);
        ImageRef now = Settled(area);
        if (!now || Stitcher(before->px.get(), before->w, before->h).Add(now->px.get()) == Stitcher::Still) return;
        before = now;
    }
}

static ImageRef Scan(RECT area, PageEnd& why)
{
    why = PageEnd::Whole;
    POINT home, centre = { (area.left + area.right) / 2, (area.top + area.bottom) / 2 };
    GetCursorPos(&home);
#ifdef SNIPT_TESTS
    if (wheelTo) centre = home;
#endif
    SetCursorPos(centre.x, centre.y);
    Sleep(120);
    ToTop(area, centre);
    ImageRef frame = Settled(area);
    if (!frame) return nullptr;
    const int height = frame->h;
    Stitcher page(frame->px.get(), frame->w, frame->h);
    int notches = 1, step = 0, still = 0;
    const int tallest = std::min(60000, (int)(400000000ll / 4 / frame->w)); // about 400 MB of pixels
    while (!stop && page.Height() < tallest)
    {
        if (MouseTaken(centre)) { why = PageEnd::MouseMoved; break; }
        Scroll(notches);
        frame = Settled(area);
        if (!frame) break;
        int gained = page.Add(frame->px.get(), step * notches);
        for (int look = 0; look < 2 && gained == Stitcher::Lost; look++) // caught in the middle of something? look again
        {
            Sleep(250);
            frame = Settled(area);
            if (!frame) break;
            gained = page.Add(frame->px.get(), step * notches);
        }
        if (!frame) break;
        if (gained == Stitcher::Lost) { why = PageEnd::PageChanged; break; } // keep what is certain
        if (gained == Stitcher::Still)
        {
            if (++still == 2) break; // the end; the second try gives late content a chance to load
            Sleep(250);
            continue;
        }
        still = 0;
        step = std::max(1, gained / notches);
        notches = std::clamp((int)(height * 0.6f / step), 1, 8);
        reached = page.Height();
    }
    if (stop) why = PageEnd::Stopped;
#ifdef SNIPT_TESTS
    if (wheelTo) why = why == PageEnd::MouseMoved ? PageEnd::Whole : why;
    else
#endif
    if (why != PageEnd::MouseMoved) SetCursorPos(home.x, home.y);
    return page.Height() > height ? page.ToImage() : nullptr;
}

void StartLongPage(RECT area)
{
    if (running.exchange(true)) return;
    stop = false;
    reached = H(area);
    Screen screen = ScreenAt(Screens(), { (area.left + area.right) / 2, (area.top + area.bottom) / 2 });
    area = Clip(area, screen.bounds);
    outline.Around(area, screen.scale);
    RECT outer = Grow(area, 2);

    progress.scale = screen.scale;
    int w = (int)(470 * screen.scale), h = (int)(32 * screen.scale), y = outer.top - h - 4;
    if (y < screen.bounds.top) y = outer.bottom + 4 + h <= screen.bounds.bottom ? outer.bottom + 4 : area.top + 8;
    int x = std::clamp<int>(outer.left, screen.bounds.left, screen.bounds.right - w);
    progress.back.Create(w, h);
    progress.Open(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, WS_POPUP, Box(x, y, w, h), L"Snipt progress");
    SetWindowDisplayAffinity(progress.hwnd, WDA_EXCLUDEFROMCAPTURE);
    progress.Render();
    ShowWindow(progress.hwnd, SW_SHOWNOACTIVATE);
    SetTimer(progress.hwnd, 1, 120, nullptr);
    RegisterHotKey(progress.hwnd, stopKey, 0, VK_ESCAPE); // so Esc stops the scrolling and not the page

    std::thread([area]
    {
        PageEnd why;
        ImageRef page = Scan(area, why);
        PostMessageW(progress.hwnd, WM_CLOSE, 0, 0);
        PostMessageW(outline.hwnd, WM_CLOSE, 0, 0);
        PostMessageW(mainWindow, WM_SCROLL_DONE, (WPARAM)why, (LPARAM)new ImageRef(page));
        running = false;
    }).detach();
}
