// The part that stays running: tray icon, shortcuts, and handing each capture to the right place.
#include "overlay.h"
#include "popups.h"
#include "update.h"
#include <dwmapi.h>
#include <psapi.h>
#include <shellapi.h>
#include <thread>

HWND mainWindow = nullptr;
static const UINT WM_CLEANUP = WM_APP + 9;
static const wchar_t* const mainClass = L"SniptMain";
static UINT taskbarCreated = 0;

// ---------------------------------------------------------------- windows

static LRESULT CALLBACK WindowProc(HWND hwnd, UINT message, WPARAM w, LPARAM l)
{
    Window* self = (Window*)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if (message == WM_NCCREATE)
    {
        self = (Window*)((CREATESTRUCTW*)l)->lpCreateParams;
        self->hwnd = hwnd;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)self);
    }
    // Whoever comes to the front gets the keyboard too. Without this, Esc never reaches a window that was left and returned to.
    if (self && message == WM_ACTIVATE && LOWORD(w) != WA_INACTIVE && !HIWORD(w)) SetFocus(hwnd);
    return self ? self->On(message, w, l) : DefWindowProcW(hwnd, message, w, l);
}

LRESULT Window::On(UINT message, WPARAM w, LPARAM l)
{
    HWND handle = hwnd;
    if (message == WM_NCDESTROY)
    {
        SetWindowLongPtrW(handle, GWLP_USERDATA, 0);
        hwnd = nullptr;
    }
    return DefWindowProcW(handle, message, w, l);
}

bool Window::Open(DWORD exStyle, DWORD style, const RECT& r, const wchar_t* title)
{
    static const ATOM atom = []
    {
        WNDCLASSEXW c = { sizeof c };
        c.style = CS_DBLCLKS;
        c.lpfnWndProc = WindowProc;
        c.hInstance = GetModuleHandleW(nullptr);
        c.hIcon = LoadIconW(c.hInstance, L"SNIPT");
        c.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        c.lpszClassName = L"SniptWindow";
        return RegisterClassExW(&c);
    }();
    CreateWindowExW(exStyle, MAKEINTATOM(atom), title, style, r.left, r.top, W(r), H(r), nullptr, nullptr, GetModuleHandleW(nullptr), this);
    if (!hwnd) return false;
    BOOL off = TRUE; // no fade or zoom from the window manager
    DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off, sizeof off);
    int corners = 1; // square, on Windows 11 too
    DwmSetWindowAttribute(hwnd, 33 /* DWMWA_WINDOW_CORNER_PREFERENCE */, &corners, sizeof corners);
    return true;
}

void Window::Destroy()
{
    if (hwnd) DestroyWindow(hwnd);
}

void Cloak(HWND hwnd)
{
    BOOL on = TRUE;
    DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &on, sizeof on);
}

void Uncloak(HWND hwnd)
{
    BOOL off = FALSE;
    DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &off, sizeof off);
}

// Windows only lets the program that saw the last input come to the front. Tapping an unassigned key satisfies that,
// and also stops the Start menu from opening when Win is released after Win+Shift+S.
static void TapUnassignedKey()
{
    INPUT keys[2] = {};
    keys[0].type = keys[1].type = INPUT_KEYBOARD;
    keys[0].ki.wVk = keys[1].ki.wVk = 0xE8;
    keys[1].ki.dwFlags = KEYEVENTF_KEYUP;
    SendInput(2, keys, sizeof(INPUT));
}

static void CatchEscape(bool on);

void TakeForeground(HWND hwnd)
{
    auto taken = [hwnd] { return SetForegroundWindow(hwnd) && GetForegroundWindow() == hwnd; };
    auto insist = [&] { TapUnassignedKey(); return taken(); };
    if (!taken() && !insist())
        if (const HWND flyout = FlyoutInFront())
        {
            CatchEscape(false); // Task View is about to be sent one
            PutAway(flyout);
            // Windows then brings back the program that was in front before, sometimes a moment later. Wait until it has settled.
            for (int i = 0, calm = 0; i < 40 && calm < 6; i++, Sleep(10))
            {
                if (GetForegroundWindow() == hwnd) { calm++; continue; }
                calm = 0;
                if (!taken()) insist();
            }
        }
    SetFocus(hwnd);
}

// ---------------------------------------------------------------- shortcuts

enum { KeyArea = 1, KeyWidget, KeyAgain, KeyPrintScreen, KeyEscape };
static std::vector<UINT> failedKeys;
static HANDLE hookThread = nullptr;
static DWORD hookThreadId = 0;
static HHOOK hook = nullptr;

// Print Screen, Win+Shift+S and Win+Shift+R belong to Snipping Tool, and Windows gives no other way to take them over
// without editing the registry. This looks at those three shortcuts and passes every other key straight on. Nothing is stored or logged.
// It only runs while "Replace Snipping Tool" is on, and quitting Snipt gives them all back.
LRESULT CALLBACK OnKey(int code, WPARAM w, LPARAM l)
{
    static DWORD held = 0;
    const DWORD vk = ((KBDLLHOOKSTRUCT*)l)->vkCode;
    if (code != HC_ACTION || (vk != VK_SNAPSHOT && vk != 'S' && vk != 'R')) return CallNextHookEx(hook, code, w, l);
    if (held == vk)
    {
        if (w == WM_KEYUP || w == WM_SYSKEYUP) held = 0;
        return 1;
    }
    if (w == WM_KEYDOWN || w == WM_SYSKEYDOWN)
    {
        auto down = [](int key) { return (GetAsyncKeyState(key) & 0x8000) != 0; };
        bool win = down(VK_LWIN) || down(VK_RWIN), shift = down(VK_SHIFT), other = down(VK_CONTROL) || down(VK_MENU);
        if (!other && (vk == VK_SNAPSHOT ? !win && !shift : win && shift))
        {
            held = vk;
            TapUnassignedKey();
            PostMessageW(mainWindow, WM_SNIPT, (WPARAM)(vk == 'R' ? Command::Video : Command::Area), 0);
            return 1;
        }
    }
    return CallNextHookEx(hook, code, w, l);
}

// The hook gets its own thread, so typing never waits for Snipt to finish drawing.
static DWORD WINAPI HookLoop(void* ready)
{
    MSG msg;
    PeekMessageW(&msg, nullptr, 0, 0, PM_NOREMOVE);
    hook = SetWindowsHookExW(WH_KEYBOARD_LL, OnKey, GetModuleHandleW(nullptr), 0);
    SetEvent((HANDLE)ready);
    while (GetMessageW(&msg, nullptr, 0, 0) > 0) {}
    if (hook) UnhookWindowsHookEx(hook);
    hook = nullptr;
    return 0;
}

void SuspendHotkeys()
{
    for (int id : { KeyArea, KeyWidget, KeyAgain, KeyPrintScreen }) UnregisterHotKey(mainWindow, id);
    if (hookThread)
    {
        PostThreadMessageW(hookThreadId, WM_QUIT, 0, 0);
        WaitForSingleObject(hookThread, 1000);
        CloseHandle(hookThread);
        hookThread = nullptr;
    }
}

void ApplyHotkeys()
{
    SuspendHotkeys();
    failedKeys.clear();
    auto add = [](int id, UINT key)
    {
        if (key && !RegisterHotKey(mainWindow, id, HIWORD(key) | MOD_NOREPEAT, LOWORD(key))) failedKeys.push_back(key);
    };
    add(KeyArea, settings.areaKey);
    add(KeyWidget, settings.widgetKey);
    add(KeyAgain, settings.againKey);
    if (!settings.replaceSnippingTool) return;
    // Hooks do not see keys typed into programs running as administrator. A normal hotkey does, when it is free.
    RegisterHotKey(mainWindow, KeyPrintScreen, MOD_NOREPEAT, VK_SNAPSHOT);
    HANDLE ready = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    hookThread = CreateThread(nullptr, 64 * 1024, HookLoop, ready, STACK_SIZE_PARAM_IS_A_RESERVATION, &hookThreadId);
    if (hookThread)
    {
        SetThreadPriority(hookThread, THREAD_PRIORITY_HIGHEST);
        WaitForSingleObject(ready, 1000);
    }
    CloseHandle(ready);
}

// The capture screen covers everything, so Esc has to close it even when another program took the keyboard. Only then does Snipt
// ask Windows for that key, and it gives it back as soon as it has the keyboard again or the capture is over.
static void CatchEscape(bool on)
{
    static bool caught = false;
    if (on == caught) return;
    if (on) caught = RegisterHotKey(mainWindow, KeyEscape, MOD_NOREPEAT, VK_ESCAPE) != 0;
    else { UnregisterHotKey(mainWindow, KeyEscape); caught = false; }
}

static void WatchEscape()
{
    const HWND front = GetForegroundWindow();
    const bool ours = front && front != mainWindow && OwnWindow(front);
    CatchEscape(OverlayIsOpen() && !ours && !FlyoutInFront()); // the Start menu closes on its own Esc, and the next one is for Snipt
}

bool EscapeTaps::Enough(bool held, ULONGLONG now)
{
    const bool pressed = held && !down;
    down = held;
    if (!pressed) return false;
    taps = now - last < 600 ? taps + 1 : 1;
    last = now;
    return taps == 3;
}

bool HotkeyFailed(UINT key)
{
    return std::find(failedKeys.begin(), failedKeys.end(), key) != failedKeys.end();
}

// ---------------------------------------------------------------- captures

static std::unique_ptr<Overlay> overlay;
static RECT lastArea = {};
static SYSTEMTIME captureTime = {}; // when the capture on screen was started

static wstring Dimensions(const Image& image)
{
    return std::to_wstring(image.w) + L" \u00D7 " + std::to_wstring(image.h);
}

static void Deliver(ImageRef image, bool save, const SYSTEMTIME* when)
{
    if (!image) return;
    Note note;
    note.image = image;
    if (save)
    {
        note.file = SaveImage(*image);
        if (note.file.empty()) return ShowToast(ToastKind::Problem, L(S::SaveFailed), L(S::SaveFailedNote));
        note.title = L(S::Saved);
        note.text = note.file.substr(note.file.find_last_of(L'\\') + 1);
        ShowToast(note);
        if (when) Remember(*image, when);
        return;
    }
    if (!CopyImage(*image, when, &note.copy)) return ShowToast(ToastKind::Problem, L(S::ClipboardBusy), L(S::ClipboardNote));
    note.title = L(S::Copied);
    note.text = Dimensions(*image);
    ShowToast(note);
}

void DeliverImage(ImageRef image, bool save) { Deliver(image, save, nullptr); }

// Recording and updating run as short processes of their own, so whatever they load is gone again afterwards.
bool StartSelf(const wstring& arguments)
{
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    wstring line = L"\"" + wstring(exe) + L"\" " + arguments;
    STARTUPINFOW start = { sizeof start };
    PROCESS_INFORMATION process = {};
    if (!CreateProcessW(exe, &line[0], nullptr, nullptr, FALSE, 0, nullptr, nullptr, &start, &process)) return false;
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
    return true;
}

static void StartRecorder(RECT area)
{
    if (!StartSelf(L"record " + std::to_wstring(area.left) + L" " + std::to_wstring(area.top) + L" " + std::to_wstring(area.right) + L" " + std::to_wstring(area.bottom)))
        ShowToast(ToastKind::Problem, L(S::VideoFailed), L(S::VideoFailedNote));
}

// ---------------------------------------------------------------- updates

static wstring readyVersion;                // downloaded and in place, waiting for a restart
static int updateState = -1;                // the last UpdateResult, or -1 when it has not looked yet
static ULONGLONG checkingSince = 0;

bool UpdateIsReady() { return !readyVersion.empty(); }

wstring UpdateNote()
{
    if (UpdateIsReady()) return Fill(S::IsReady, readyVersion);
    if (checkingSince) return L(S::Checking);
    switch (updateState)
    {
    case (int)UpdateResult::Latest: return Fill(S::IsLatest, L"" SNIPT_VERSION);
    case (int)UpdateResult::Unreachable: return L(S::CannotCheck);
    case (int)UpdateResult::Refused: return L(S::CannotTrust);
    case (int)UpdateResult::Blocked: return L(S::CannotReplace);
    }
    return Fill(S::VersionIs, L"" SNIPT_VERSION);
}

static int HoursNow()
{
    FILETIME now;
    GetSystemTimeAsFileTime(&now);
    return (int)(((ULONGLONG)now.dwHighDateTime << 32 | now.dwLowDateTime) / 36000000000ull);
}

static void CheckForUpdate()
{
    if (checkingSince || UpdateIsReady()) return;
    settings.Load();
    settings.lastCheck = HoursNow();
    settings.Save();
    if (StartSelf(L"update " + std::to_wstring((ULONG_PTR)mainWindow))) checkingSince = GetTickCount64();
    else updateState = (int)UpdateResult::Blocked;
    RefreshWidget();
}

static void UpdateArrived(const COPYDATASTRUCT& data)
{
    checkingSince = 0;
    updateState = (int)data.dwData;
    if (updateState == (int)UpdateResult::Ready && data.cbData >= sizeof(wchar_t))
    {
        readyVersion.assign((const wchar_t*)data.lpData, data.cbData / sizeof(wchar_t) - 1);
        Note note;
        note.title = Fill(S::IsReady, readyVersion);
        note.text = L(S::IsReadyNote);
        note.restart = true;
        ShowToast(note);
    }
    RefreshWidget();
}

static void WatchUpdates()
{
    static const ULONGLONG started = GetTickCount64();
    if (checkingSince && GetTickCount64() - checkingSince > 180000) { checkingSince = 0; updateState = (int)UpdateResult::Unreachable; RefreshWidget(); }
    // A minute after starting, so signing in to Windows stays quick, and then once a day, or once an hour for test versions.
    if (settings.autoUpdate && !checkingSince && GetTickCount64() - started > 60000 && abs(HoursNow() - settings.lastCheck) >= (settings.testVersions ? 1 : 24)) CheckForUpdate();
}

static bool editing = false; // what is on screen is an earlier snip, not a new one

static void OnFinish(Finish finish, ImageRef image, RECT area, Argb colour)
{
    KillTimer(mainWindow, 4);
    CatchEscape(false);
    CloseWidget(); // it was only there to help choose
    PostMessageW(mainWindow, WM_CLEANUP, 0, 0);
    if (finish == Finish::Cancel) return;
    if (finish != Finish::Colour && !editing) lastArea = area;
    if (settings.captures < 5) { settings.Load(); settings.captures++; settings.Save(); }
    switch (finish)
    {
    case Finish::Copy: Deliver(image, false, &captureTime); break;
    case Finish::Save: Deliver(image, true, &captureTime); break;
    case Finish::Pin:
        OpenPin(image, { (area.left + area.right - image->w) / 2, (area.top + area.bottom - image->h) / 2 }); // larger than the area when it has a background
        Remember(*image, &captureTime);
        break;
    case Finish::Text: ReadTextAsync(image); break;
    case Finish::LongPage: StartLongPage(area); break;
    case Finish::Video: StartRecorder(area); break;
    case Finish::Colour:
    {
        wchar_t hex[16];
        swprintf_s(hex, L"#%06X", colour & 0xFFFFFF);
        if (CopyText(hex)) ShowToast(ToastKind::Done, L(S::ColourCopied), hex);
        else ShowToast(ToastKind::Problem, L(S::ClipboardBusy), L(S::ClipboardNote));
        break;
    }
    default: break;
    }
}

bool OverlayIsOpen() { return overlay && overlay->hwnd && IsWindowVisible(overlay->hwnd); }

static Command CommandOf(Mode mode)
{
    return mode == Mode::LongPage ? Command::LongPage : mode == Mode::CopyText ? Command::CopyText : mode == Mode::PickColour ? Command::PickColour
        : mode == Mode::Video ? Command::Video : Command::Area;
}

static void Connect(Overlay& o)
{
    o.onCopy = [](ImageRef image) { return image && CopyImage(*image, &captureTime); };
    o.onHide = [](ImageRef image, int ticket) { FindPrivateAsync(overlay->hwnd, image, ticket); };
    o.onLook = [](const Backdrop& look)
    {
        settings.Load();
        settings.backdrop = look.style;
        settings.backdropRoom = look.room;
        settings.backdropShadow = look.shadow;
        settings.backdropRound = look.round;
        settings.Save();
    };
}

void OpenOverlay(Mode mode)
{
    if (OverlayIsOpen()) return;
    POINT cursor;
    GetCursorPos(&cursor);
    std::vector<Screen> screens = Screens();
    const RECT all = VirtualBounds(screens);
    const HWND flyout = FlyoutInFront();
    ImageRef shot = GrabScreen(all);
    if (!shot) return;
    GetLocalTime(&captureTime);
    editing = false;
    overlay.reset(new Overlay(mode, OnFinish));
    Connect(*overlay);
    overlay->hint = mode != Mode::Area || settings.captures < 5;
    std::vector<GrabbableWindow> windows = VisibleWindows();
    std::vector<RECT> open; // the menus in the picture, for Snipt's own to stay clear of
    for (const GrabbableWindow& window : windows)
    {
        wchar_t kind[64] = L"";
        GetClassNameW(window.hwnd, kind, 64);
        for (const wchar_t* menu : { L"#32768", L"Xaml_WindowedPopupClass", L"TopLevelWindowForOverflowXamlIsland" }) // the last: hidden tray icons
            if (!wcscmp(kind, menu)) open.push_back(window.bounds);
    }
    if (RECT r; flyout && GetWindowRect(flyout, &r)) // the Start menu and the like are not among those, and are in front of them
    {
        const std::vector<RECT> pieces = FlyoutPanels(*shot, Shift(r, -all.left, -all.top), GetDpiForWindow(flyout) / 96.f);
        if (pieces.empty()) windows.insert(windows.begin(), { r, false });
        for (const RECT& piece : pieces)
        {
            open.push_back(Shift(piece, all.left, all.top));
            windows.insert(windows.begin(), { open.back(), true });
        }
    }
    overlay->Load(shot, screens, windows, cursor);
    // The menu comes along, in its corner of the screen the pointer is on. The picture was already taken without it, and it
    // leaves the moment a selection starts, so it is never in the way of what is being selected either.
    overlay->onWaiting = [](bool waiting) { ShowWidgetBeside(waiting); };
    overlay->onKey = [](Command wanted) { if (!CaptureWith(wanted)) PostMessageW(mainWindow, WM_SNIPT, (WPARAM)wanted, 0); };
    overlay->Show();
    OpenWidgetBeside(ScreenAt(screens, cursor), CommandOf(mode), open);
    SetTimer(mainWindow, 4, 100, nullptr);
    WatchEscape();
}

static Screen ScreenWithPointer()
{
    POINT cursor;
    GetCursorPos(&cursor);
    return ScreenAt(Screens(), cursor);
}

bool FitsAScreen(const Image& image)
{
    const RECT screen = ScreenWithPointer().bounds;
    return image.w <= W(screen) && image.h <= H(screen);
}

// The snip goes back on the frozen screen, in the middle, with all the same tools around it.
void EditImage(ImageRef image)
{
    if (!image || OverlayIsOpen() || !FitsAScreen(*image)) return;
    CloseWidget();
    CloseHistory();
    DwmFlush();
    DwmFlush();
    POINT cursor;
    GetCursorPos(&cursor);
    const std::vector<Screen> screens = Screens();
    const Screen screen = ScreenAt(screens, cursor);
    const RECT all = VirtualBounds(screens);
    ImageRef shot = GrabScreen(all);
    if (!shot) return;
    const int above = (int)(48 * screen.scale), below = (int)(120 * screen.scale); // room for its size, and for the tools
    RECT room = { screen.work.left, screen.work.top + above, screen.work.right, screen.work.bottom - below };
    if (H(room) < image->h || W(room) < image->w) room = screen.bounds;
    const RECT where = Box((room.left + room.right - image->w) / 2, (room.top + room.bottom - image->h) / 2, image->w, image->h);
    for (int y = 0; y < image->h; y++)
    {
        const Argb* from = image->Row(y);
        Argb* to = shot->Row(where.top - all.top + y) + where.left - all.left;
        for (int x = 0; x < image->w; x++) to[x] = from[x] | 0xFF000000; // the colour under a see-through corner is still there
    }
    auto open = [&](int x, int y) { return image->alpha && image->Row(y)[x] >> 24 < 128; };
    const int right = image->w - 1, bottom = image->h - 1;
    const int corners = (open(0, 0) ? TopLeft : 0) | (open(right, 0) ? TopRight : 0) | (open(0, bottom) ? BottomLeft : 0) | (open(right, bottom) ? BottomRight : 0);
    GetLocalTime(&captureTime); // a changed copy joins the history, and the original stays
    editing = true;
    overlay.reset(new Overlay(Mode::Area, OnFinish));
    Connect(*overlay);
    overlay->LoadPicture(shot, screens, where, corners, cursor);
    overlay->Show();
    SetTimer(mainWindow, 4, 100, nullptr);
    WatchEscape();
}

bool IsLink(const wstring& text)
{
    const bool web = !_wcsnicmp(text.c_str(), L"https://", 8) || !_wcsnicmp(text.c_str(), L"http://", 7);
    if (!web || text.size() > 2000) return false; // never a program or a file, whatever a QR code asks for
    return std::none_of(text.begin(), text.end(), [](wchar_t c) { return c <= L' ' || c == L'"'; });
}

bool OpenLink(const wstring& link)
{
    return IsLink(link) && (INT_PTR)ShellExecuteW(nullptr, L"open", link.c_str(), nullptr, nullptr, SW_SHOWNORMAL) > 32;
}

void CancelCapture()
{
    if (OverlayIsOpen()) overlay->Complete(Finish::Cancel);
}

bool CaptureWith(Command wanted)
{
    if (!OverlayIsOpen()) return false;
    Mode mode = Mode::Area;
    switch (wanted)
    {
    case Command::None: TakeForeground(overlay->hwnd); ShowWidgetBeside(true); return true;
    case Command::FullScreen: ShowWidgetBeside(false); overlay->TakeScreen(); return true;
    case Command::SameArea: CancelCapture(); return false; // a capture of its own
    case Command::History: CancelCapture(); return false;
    case Command::LongPage: mode = Mode::LongPage; break;
    case Command::CopyText: mode = Mode::CopyText; break;
    case Command::PickColour: mode = Mode::PickColour; break;
    case Command::Video: mode = Mode::Video; break;
    default: break;
    }
    overlay->SetMode(mode);
    ChooseBeside(CommandOf(mode));
    return true;
}

// ---------------------------------------------------------------- commands

static Command waiting = Command::None;
static int secondsLeft = 0;
static EscapeTaps givingUp; // while counting down

static S NameOf(Command c)
{
    return c == Command::Video ? S::RecordVideo : c == Command::FullScreen ? S::FullScreen : c == Command::LongPage ? S::LongPage : c == Command::CopyText ? S::CopyText
        : c == Command::PickColour ? S::PickColour : c == Command::SameArea ? S::SameArea : S::Area;
}

void Run(Command command, int delay)
{
    if (command == Command::None) { SweepPins(); return; }
    SetTimer(mainWindow, 2, 30000, nullptr); // some time after, give back whatever this used
    if (command == Command::CheckUpdate) return CheckForUpdate(); // also from the settings next to a capture
    if (OverlayIsOpen())
    {
        if (command == Command::Area && overlay->Waiting()) CancelCapture(); // the same shortcut again puts it all away
        return;
    }
    if (command == Command::Widget)
    {
        CloseHistory();
        if (WidgetIsOpen()) CloseWidget();
        else if (!WidgetJustLeft()) OpenWidget(); // clicking the tray icon while it is open closes it, and leaves it closed
        return;
    }
    if (command == Command::Video)
        if (HWND recorder = RecorderWindow()) // the same button and shortcut stop it again
        {
            CloseWidget();
            PostMessageW(recorder, WM_SNIPT, 1, 0);
            return;
        }
    if (command == Command::History)
    {
        const bool open = HistoryIsOpen();
        CloseWidget();
        if (open) CloseHistory();
        else OpenHistory();
        return;
    }
    if (WidgetIsOpen() || HistoryIsOpen())
    {
        CloseWidget();
        CloseHistory();
        DwmFlush(); // let the widget leave the screen before copying it
        DwmFlush();
    }
    if (delay > 0)
    {
        waiting = command;
        secondsLeft = delay;
        SetTimer(mainWindow, 1, 1000, nullptr);
        givingUp = {};
        SetTimer(mainWindow, 5, 20, nullptr);
        ShowToast(ToastKind::Wait, L(NameOf(command)), std::to_wstring(secondsLeft));
        return;
    }
    KillTimer(mainWindow, 1);
    KillTimer(mainWindow, 5);
    waiting = Command::None;
    switch (command)
    {
    case Command::Area: OpenOverlay(Mode::Area); break;
    case Command::LongPage: OpenOverlay(Mode::LongPage); break;
    case Command::CopyText: OpenOverlay(Mode::CopyText); break;
    case Command::PickColour: OpenOverlay(Mode::PickColour); break;
    case Command::Video: OpenOverlay(Mode::Video); break;
    case Command::FullScreen:
    {
        POINT cursor;
        GetCursorPos(&cursor);
        lastArea = ScreenAt(Screens(), cursor).bounds;
        DeliverImage(GrabScreen(lastArea), false);
        break;
    }
    case Command::SameArea:
        if (Empty(lastArea)) OpenOverlay(Mode::Area);
        else DeliverImage(GrabScreen(lastArea), false);
        break;
    case Command::Folder: Reveal(L""); break;
    case Command::Restart: if (StartSelf(L"restarted")) DestroyWindow(mainWindow); break;
    case Command::Quit: DestroyWindow(mainWindow); break;
    default: break;
    }
}

// ---------------------------------------------------------------- tray

static void Tray(DWORD action)
{
    NOTIFYICONDATAW data = { sizeof data };
    data.hWnd = mainWindow;
    data.uID = 1;
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = (HICON)LoadImageW(GetModuleHandleW(nullptr), L"SNIPT", IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED);
    wcscpy_s(data.szTip, L"Snipt");
    Shell_NotifyIconW(action, &data);
}

static void TrayMenu()
{
    HMENU menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, (UINT_PTR)Command::Area, L(S::Area));
    AppendMenuW(menu, MF_STRING, (UINT_PTR)Command::FullScreen, L(S::FullScreen));
    AppendMenuW(menu, MF_STRING, (UINT_PTR)Command::Video, L(RecorderWindow() ? S::StopRecording : S::RecordVideo));
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING, (UINT_PTR)Command::Widget, L(S::OpenSnipt));
    AppendMenuW(menu, MF_STRING, (UINT_PTR)Command::History, L(S::RecentSnips));
    AppendMenuW(menu, MF_STRING, (UINT_PTR)Command::Folder, L(S::OpenFolder));
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING, (UINT_PTR)Command::Quit, L(S::Quit));
    SetMenuDefaultItem(menu, (UINT)Command::Widget, FALSE);
    POINT p;
    GetCursorPos(&p);
    SetForegroundWindow(mainWindow);
    int chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | (settings.arabic ? TPM_LAYOUTRTL : 0), p.x, p.y, 0, mainWindow, nullptr);
    DestroyMenu(menu);
    if (chosen) PostMessageW(mainWindow, WM_SNIPT, chosen, 0);
}

LRESULT CALLBACK MainProc(HWND hwnd, UINT message, WPARAM w, LPARAM l)
{
    if (message == taskbarCreated && taskbarCreated) { Tray(NIM_ADD); return 0; } // Explorer restarted
    switch (message)
    {
    case WM_SNIPT: Run((Command)w, (int)l); return 0;
    case WM_HOTKEY:
        if (w == KeyArea || w == KeyPrintScreen) Run(Command::Area);
        else if (w == KeyWidget) Run(Command::Widget);
        else if (w == KeyAgain) Run(Command::SameArea);
        else if (w == KeyEscape) { if (OverlayIsOpen()) overlay->KeyDown(VK_ESCAPE, false, false); }
        else break; // Esc, while a long page is scrolling
        return 0;
    case WM_TRAY:
    {
        static bool wasOpen = false;
        if (LOWORD(l) == WM_LBUTTONDOWN) wasOpen = WidgetIsOpen() || WidgetJustLeft();
        if (LOWORD(l) == WM_LBUTTONUP && !wasOpen) Run(Command::Widget);
        if (LOWORD(l) == WM_RBUTTONUP) TrayMenu();
        return 0;
    }
    case WM_TIMER:
        if (w == 1)
        {
            if (--secondsLeft > 0) ShowToast(ToastKind::Wait, L(NameOf(waiting)), std::to_wstring(secondsLeft));
            else Run(waiting);
        }
        else if (w == 3) WatchUpdates();
        else if (w == 4) WatchEscape();
        else if (w == 5 && givingUp.Enough((GetAsyncKeyState(VK_ESCAPE) & 0x8000) != 0, GetTickCount64()))
        {
            KillTimer(hwnd, 1);
            KillTimer(hwnd, 5);
            waiting = Command::None;
            CloseToast();
        }
        else if (w == 2)
        {
            KillTimer(hwnd, 2);
            HeapCompact(GetProcessHeap(), 0);
            if (!OverlayIsOpen() && !WidgetIsOpen() && !HistoryIsOpen()) SetProcessWorkingSetSize(GetCurrentProcess(), (SIZE_T)-1, (SIZE_T)-1);
        }
        return 0;
    case WM_CLEANUP:
        if (overlay) overlay->Destroy();
        overlay.reset();
        SetTimer(hwnd, 2, 5000, nullptr);
        return 0;
    case WM_TEXT_READY:
    {
        std::unique_ptr<wstring> text((wstring*)l);
        if (w == (WPARAM)Read::NoLanguage) ShowToast(ToastKind::Problem, L(S::OcrMissing), L(S::OcrMissingNote));
        else if (text->empty()) ShowToast(ToastKind::Problem, L(S::NoText), L(S::NoTextNote));
        else if (CopyText(*text))
        {
            Note note;
            note.title = L(w == (WPARAM)Read::Code ? S::CodeCopied : S::TextCopied);
            note.text = text->substr(0, text->find_first_of(L"\r\n"));
            if (w == (WPARAM)Read::Code && IsLink(*text)) note.link = *text;
            ShowToast(note);
        }
        else ShowToast(ToastKind::Problem, L(S::ClipboardBusy), L(S::ClipboardNote));
        return 0;
    }
    case WM_SCROLL_DONE:
    {
        std::unique_ptr<ImageRef> page((ImageRef*)l);
        if (*page)
        {
            const PageEnd why = (PageEnd)w; // say plainly whether that was all of it, and if not, why
            const bool whole = why == PageEnd::Whole;
            Note note;
            note.image = *page;
            const bool copied = CopyImage(**page, nullptr, &note.copy);
            note.title = L(!copied ? S::ClipboardBusy : whole ? S::PageCopied : S::PartCopied);
            note.text = !copied ? L(S::ClipboardNote) : why == PageEnd::MouseMoved ? L(S::MouseMoved) : why == PageEnd::PageChanged ? L(S::PageChanged) : Dimensions(**page);
            ShowToast(note); // even when it could not be copied, it can still be saved from here
        }
        else if ((PageEnd)w == PageEnd::MouseMoved) ShowToast(ToastKind::Problem, L(S::LongPage), L(S::MouseMoved));
        else if ((PageEnd)w != PageEnd::Stopped) ShowToast(ToastKind::Problem, L(S::ScrollNothing), L(S::ScrollNothingNote));
        SetTimer(hwnd, 2, 5000, nullptr);
        return 0;
    }
    case WM_COPYDATA: UpdateArrived(*(const COPYDATASTRUCT*)l); return TRUE;
    case WM_QUERYENDSESSION: return TRUE;
    case WM_DESTROY:
        Tray(NIM_DELETE);
        if (HWND recorder = RecorderWindow()) PostMessageW(recorder, WM_SNIPT, 0, 0); // it saves, then closes
        SuspendHotkeys();
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, message, w, l);
}

static Command ParseCommand()
{
    const wchar_t* line = __argc > 1 ? __wargv[1] : L"";
    static const struct { const wchar_t* name; Command command; } names[] =
    {
        { L"area", Command::Area }, { L"screen", Command::FullScreen }, { L"longpage", Command::LongPage }, { L"page", Command::LongPage }, { L"text", Command::CopyText },
        { L"colour", Command::PickColour }, { L"color", Command::PickColour }, { L"again", Command::SameArea }, { L"folder", Command::Folder },
        { L"video", Command::Video }, { L"recent", Command::History }, { L"history", Command::History },
        { L"quit", Command::Quit }, { L"restart", Command::Restart }, { L"tray", Command::None }, { L"restarted", Command::None },
    };
    for (auto& n : names) if (!_wcsicmp(line, n.name)) return n.command;
    return Command::Widget;
}

#ifndef SNIPT_TESTS
int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR, int)
{
    if (__argc == 6 && !wcscmp(__wargv[1], L"record")) return RecordMain({ _wtoi(__wargv[2]), _wtoi(__wargv[3]), _wtoi(__wargv[4]), _wtoi(__wargv[5]) });
    if (__argc == 5 && !wcscmp(__wargv[1], L"gif")) return GifMain(__wargv[2], { _wtoi(__wargv[3]), _wtoi(__wargv[4]) });
    if (__argc == 3 && !wcscmp(__wargv[1], L"update")) return UpdateMain((HWND)(ULONG_PTR)_wcstoui64(__wargv[2], nullptr, 10));
    Command command = ParseCommand();
    const bool restarted = __argc > 1 && !wcscmp(__wargv[1], L"restarted");
    HANDLE only = CreateMutexW(nullptr, TRUE, L"Snipt.OneInstance");
    const bool taken = GetLastError() == ERROR_ALREADY_EXISTS;
    if (taken && restarted) WaitForSingleObject(only, 10000); // the old version is on its way out
    else if (taken) // hand the request to the copy that is already running
    {
        for (int i = 0; i < 20; i++, Sleep(50))
            if (HWND running = FindWindowW(mainClass, nullptr))
            {
                DWORD process;
                GetWindowThreadProcessId(running, &process);
                AllowSetForegroundWindow(process);
                PostMessageW(running, WM_SNIPT, (WPARAM)command, 0);
                break;
            }
        return 0;
    }
    if (command == Command::Quit || command == Command::Restart) return 0; // nothing is running to do that to
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    settings.Load();
    taskbarCreated = RegisterWindowMessageW(L"TaskbarCreated");
    WNDCLASSW c = {};
    c.lpfnWndProc = MainProc;
    c.hInstance = instance;
    c.lpszClassName = mainClass;
    RegisterClassW(&c);
    mainWindow = CreateWindowExW(WS_EX_TOOLWINDOW, mainClass, L"Snipt", WS_POPUP, 0, 0, 0, 0, nullptr, nullptr, instance, nullptr);
    if (!mainWindow) return 1;
    Tray(NIM_ADD);
    ApplyHotkeys();
    PrepareShortcuts();
    SweepOldVersions();
    SweepCopies();
    if (restarted) ShowToast(ToastKind::Done, Fill(S::Updated, L"" SNIPT_VERSION), L"");
    SetCoalescableTimer(mainWindow, 3, 60000, nullptr, 10000);
    if (command != Command::None) PostMessageW(mainWindow, WM_SNIPT, (WPARAM)command, 0);
    else SetTimer(mainWindow, 2, 3000, nullptr);

    MSG msg;
    while (GetMessageW(&msg, nullptr, 0, 0) > 0)
    {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    return 0;
}
#endif
