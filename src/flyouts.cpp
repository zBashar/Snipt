// The Start menu, search, quick settings, notifications and Task View. Windows keeps these above every other window, Snipt's
// too, leaves them out of its list of windows, and lets nothing come to the front while one is open. So a capture takes its
// picture first and only then puts them away, and finds out from that picture where they were.
#include "snipt.h"

static const wchar_t* const kTaskView = L"XamlExplorerHostIslandWindow";

HWND FlyoutInFront()
{
    const HWND front = GetForegroundWindow();
    if (!front) return nullptr;
    wchar_t kind[64] = L"";
    GetClassNameW(front, kind, 64);
    if (!wcscmp(kind, kTaskView)) return front;
    const wstring name = ProgramOf(front);
    for (const wchar_t* one : { L"StartMenuExperienceHost.exe", L"SearchHost.exe", L"SearchApp.exe", L"ShellExperienceHost.exe", L"ShellHost.exe" })
        if (!_wcsicmp(name.c_str(), one)) return front;
    return nullptr;
}

void PutAway(HWND flyout)
{
    wchar_t kind[64] = L"";
    GetClassNameW(flyout, kind, 64);
    if (!wcscmp(kind, kTaskView)) // only listens to Esc, and not while the keys of a shortcut are still held down
    {
        std::vector<INPUT> keys;
        auto add = [&](int key, DWORD flags)
        {
            INPUT input = {};
            input.type = INPUT_KEYBOARD;
            input.ki.wVk = (WORD)key;
            input.ki.dwFlags = flags;
            keys.push_back(input);
        };
        for (int key : { VK_LWIN, VK_RWIN }) if (GetAsyncKeyState(key) & 0x8000) add(key, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY);
        for (int key : { VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_LMENU }) if (GetAsyncKeyState(key) & 0x8000) add(key, KEYEVENTF_KEYUP);
        add(VK_ESCAPE, 0);
        add(VK_ESCAPE, KEYEVENTF_KEYUP);
        SendInput((UINT)keys.size(), keys.data(), sizeof(INPUT));
    }
    else PostMessageW(flyout, WM_CLOSE, 0, 0); // it only hides, as when you click next to it
    for (int i = 0; i < 100 && GetForegroundWindow() == flyout; i++) Sleep(5);
}

// The window is larger than what can be seen of it: there is room for a shadow all around, and sometimes a lot more. What can be
// seen is in the middle, has a thin line around it, and can be in several pieces, like the notifications above the calendar.
std::vector<RECT> FlyoutPanels(const Image& shot, RECT window, float scale)
{
    const RECT all = Box(0, 0, shot.w, shot.h), seen = Clip(window, all);
    const int line = std::max(1, (int)ceilf(scale)), corner = (int)(10 * scale); // how thick that line can be, and how far the round corners reach
    if (W(seen) < 8 * corner || H(seen) < 4 * corner) return {};
    auto differ = [](Argb a, Argb b)
    {
        for (int shift : { 0, 8, 16 }) if (abs((int)(a >> shift & 255) - (int)(b >> shift & 255)) >= 4) return true;
        return false;
    };
    auto upright = [&](int x, int y) { return x > 0 && x < shot.w && differ(shot.Row(y)[x - 1], shot.Row(y)[x]); };

    // Its two sides are equally far in, and nothing else is.
    std::vector<int> both(W(window) * 9 / 20 + line + 1);
    for (int y = seen.top; y < seen.bottom; y++)
        for (int in = 0; in < (int)both.size(); in++) both[in] += upright(window.left + in, y) && upright(window.right - in, y);
    int inset = 0, most = 0;
    for (int in = 0; in + line < (int)both.size(); in++)
        if (const int sum = both[in] + *std::max_element(&both[in + 1], &both[in + 1] + line); sum > most) { most = sum; inset = in; }
    const int left = window.left + inset, right = window.right - inset;
    if (left < 0 || right > shot.w || right - left < 8 * corner) return {};

    auto sided = [&](int from, int to) // are both sides there, all the way?
    {
        int good = 0;
        for (int y = from; y < to; y++)
        {
            bool l = false, r = false;
            for (int i = 0; i <= line; i++) { l |= upright(left + i, y); r |= upright(right - i, y); }
            good += l && r;
        }
        return to > from && good * 20 >= (to - from) * 19;
    };

    struct Level { int from, to; double best; int count; }; // the line along a top or a bottom has two edges of its own
    std::vector<Level> levels;
    for (int y = std::max(1L, seen.top); y <= std::min((LONG)shot.h - 1, seen.bottom); y++)
    {
        int differs = 0;
        for (int x = left + corner; x < right - corner; x++) differs += differ(shot.Row(y - 1)[x], shot.Row(y)[x]);
        const double part = (double)differs / (right - left - 2 * corner);
        if (part < 0.93) continue;
        if (!levels.empty() && y - levels.back().to <= line) { Level& l = levels.back(); l.to = y; l.best = std::max(l.best, part); l.count++; }
        else levels.push_back({ y, y, part, 1 });
    }
    levels.erase(std::remove_if(levels.begin(), levels.end(), [](const Level& l) { return l.count < 2 || l.best < 0.97; }), levels.end());

    std::vector<RECT> panels;
    for (size_t i = 1; i < levels.size(); i++)
    {
        const Level& above = levels[i - 1];
        const Level& below = levels[i];
        const bool tall = below.from - above.to > 3 * corner;
        if (!(tall ? sided(above.to + corner, below.from - corner) : sided(above.to, below.from))) continue;
        if (!panels.empty() && panels.back().bottom == above.to) panels.back().bottom = below.to; // that was a line across it
        else panels.push_back({ left, above.from, right, below.to });
    }
    return panels;
}
