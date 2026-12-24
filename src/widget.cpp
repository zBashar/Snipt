#include "widget.h"
#include "video.h"
#include <shobjidl.h>

static std::unique_ptr<Widget> widget;
static const wchar_t* const widgetTitle = L"Snipt";
static ULONGLONG leftAt = 0; // when the user last clicked away from it

static const struct { Icon icon; S name; const Tint* tint; Command command; S help; } tiles[] =
{
    { Icon::Area, S::Area, &kBlue, Command::Area, S::HelpArea },
    { Icon::Monitor, S::FullScreen, &kViolet, Command::FullScreen, S::HelpFull },
    { Icon::LongPage, S::LongPage, &kPink, Command::LongPage, S::HelpPage },
    { Icon::ScanText, S::CopyText, &kCyan, Command::CopyText, S::HelpText },
    { Icon::Pipette, S::PickColour, &kAmber, Command::PickColour, S::HelpColour },
    { Icon::Again, S::SameArea, &kSlate, Command::SameArea, S::HelpSame },
};

const float kWidth = 360, kHeader = 52, kTile = 50, kVideo = 50, kHelp = 40, kDelay = 48, kRow = 46, kFooter = 42;
const int kRows = 10;

SIZE Widget::Size() const
{
    float height = kHeader + 2 * kTile + kVideo + kHelp + kDelay + (open ? kRows * kRow + kFooter : 0);
    return SIZE{ Px(kWidth), Px(height) };
}

// Everything is laid out left to right and flipped once here for Arabic.
RECT Widget::Flip(RECT r) const
{
    if (!settings.arabic) return r;
    int w = Size().cx;
    return RECT{ w - r.right, r.top, w - r.left, r.bottom };
}

// ---------------------------------------------------------------- controls

void Widget::Ring(RECT r, int id)
{
    if (focus == id) back.Frame(Grow(Flip(r), Px(2)), Colours().accent, std::max(1, Px(2)));
}

void Widget::IconButton(RECT r, Icon icon, int id, bool active)
{
    const Palette& c = Colours();
    RECT at = Flip(r);
    bool over = hot == id;
    back.Fill(at, c.ink);
    back.Fill(Grow(at, -1), active || (over && pressed == id) ? c.accent : over ? c.raise : c.panel);
    back.Draw(icon, at, 16 * scale, active || (over && pressed == id) ? c.accentInk : c.ink);
    Ring(r, id);
    zones.push_back({ at, id });
}

void Widget::Button(RECT r, const wstring& text, int id, bool active, Face face)
{
    const Palette& c = Colours();
    RECT at = Flip(r);
    bool over = hot == id, lit = active || (over && pressed == id);
    back.Fill(at, c.ink);
    back.Fill(Grow(at, -1), lit ? c.accent : over ? c.raise : c.panel);
    back.Write(text, Grow(at, -Px(4)), (face == Face::Mono ? 12 : 12.5f) * scale, lit ? c.accentInk : c.ink, Align::Centre, face);
    Ring(r, id);
    zones.push_back({ at, id });
}

void Widget::Pair(RECT area, const wchar_t* first, const wchar_t* second, bool secondOn, int firstId, int secondId)
{
    int a = Measure(first, 12.5f * scale).cx + Px(20), b = Measure(second, 12.5f * scale).cx + Px(20);
    Button(Box(area.right - a - b + 1, area.top, a, H(area)), first, firstId, !secondOn);
    Button(Box(area.right - b, area.top, b, H(area)), second, secondId, secondOn);
}

// Square, like everything on the site: an ink track with a block that turns orange when it is on.
void Widget::Toggle(RECT area, bool on, int id)
{
    const Palette& c = Colours();
    RECT track = Box(area.right - Px(44), area.top + (H(area) - Px(24)) / 2, Px(44), Px(24));
    RECT at = Flip(track);
    back.Fill(at, c.ink);
    back.Fill(Grow(at, -1), on ? c.accent : hot == id ? c.raise : c.bg);
    int knob = Px(16), inset = (H(track) - knob) / 2;
    back.Fill(Flip(Box(on ? track.right - inset - knob : track.left + inset, track.top + inset, knob, knob)), on ? c.accentInk : c.muted);
    Ring(track, id);
}

void Widget::Row(int& y, S label, const wchar_t* note, const std::function<void(RECT)>& control, int id, int controlWidth)
{
    const Palette& c = Colours();
    RECT row = Box(0, y, Px(kWidth), Px(kRow));
    if (id && hot == id) back.Fill(Box(1, y, W(row) - 2, H(row)), c.raise);
    back.Fill(Box(Px(14), y, W(row) - Px(28), 1), c.soft);
    RECT text = Flip({ Px(14), y, row.right - Px(24) - (controlWidth ? controlWidth : Px(44)), row.bottom });
    Align side = settings.arabic ? Align::Right : Align::Left;
    if (note)
    {
        back.Write(L(label), { text.left, y + Px(5), text.right, y + Px(25) }, 13 * scale, c.ink, side);
        back.Write(note, { text.left, y + Px(23), text.right, y + Px(41) }, 11 * scale, c.muted, side);
    }
    else back.Write(L(label), text, 13 * scale, c.ink, side);
    if (id) zones.push_back({ row, id }); // the whole row works, not just the switch
    control({ Px(14), y + Px(8), row.right - Px(14), row.bottom - Px(8) });
    y += Px(kRow);
}

// ---------------------------------------------------------------- drawing

void Widget::Render()
{
    const Palette& c = Colours();
    SIZE size = Size();
    if (!back.Create(size.cx, size.cy)) return;
    zones.clear();
    back.Begin();
    back.Fill(Box(0, 0, size.cx, size.cy), c.panel);

    // Header, on graph paper
    int header = Px(kHeader);
    back.Paper(Box(0, 0, size.cx, header), scale);
    float markHeight = roundf(17 * scale), markWidth = 152 * markHeight / 32;
    back.Wordmark(settings.arabic ? size.cx - 14 * scale - markWidth : 14 * scale, roundf((header - markHeight) / 2), markHeight, c.ink);
    int side = Px(30), top = (header - side) / 2, x = size.cx - Px(14) - side;
    IconButton(Box(x, top, side, side), Icon::Close, Close);
    IconButton(Box(x -= side + Px(6), top, side, side), Icon::Sliders, Gear, open);
    IconButton(Box(x -= side + Px(6), top, side, side), Icon::History, Recent);
    int wide = Px(settings.arabic ? 30.f : 40.f);
    Button(Box(x -= wide + Px(6), top, wide, side), settings.arabic ? L"EN" : L"عربي", Language);
    IconButton(Box(x -= side + Px(6), top, side, side), settings.dark ? Icon::Sun : Icon::Moon, Theme);
    back.Fill(Box(0, header - 1, size.cx, 1), c.ink);

    // Six tiles
    int tileWidth = size.cx / 3, tileHeight = Px(kTile);
    for (int i = 0; i < 6; i++)
    {
        int column = i % 3, left = column * tileWidth, y = header + i / 3 * tileHeight;
        RECT cell = { left, y, column == 2 ? size.cx : left + tileWidth, y + tileHeight };
        RECT at = Flip(cell);
        int id = TileFirst + i;
        bool lit = beside && mode == tiles[i].command, over = hot == id || focus == id || lit;
        if (over) back.Fill(at, lit ? c.accent : c.raise);
        RECT icon = Flip(Box(cell.left + Px(10), y + (tileHeight - Px(28)) / 2, Px(28), Px(28)));
        back.Fill(icon, over && !lit ? c.accent : c.ink);
        back.Fill(Grow(icon, -1), over && !lit ? c.accent : tiles[i].tint->Fill());
        back.Draw(tiles[i].icon, icon, 16 * scale, over && !lit ? c.accentInk : tiles[i].tint->Line());
        back.Write(L(tiles[i].name), Flip({ cell.left + Px(44), y, cell.right - Px(4), y + tileHeight }), 12 * scale, lit ? c.accentInk : c.ink,
            settings.arabic ? Align::Right : Align::Left, Face::Ui, true);
        if (column) back.Fill(Flip(Box(left, y, 1, tileHeight)), c.ink);
        back.Fill(Box(0, y + tileHeight - 1, size.cx, 1), c.ink);
        zones.push_back({ at, id });
    }

    // Video, with its resolution right beside it
    Align start = settings.arabic ? Align::Right : Align::Left;
    int y = header + 2 * tileHeight, videoHeight = Px(kVideo);
    {
        RECT row = Box(0, y, size.cx, videoHeight);
        bool rolling = RecorderWindow() != nullptr, chosen = beside && mode == Command::Video, over = hot == Video || focus == Video;
        if (over || chosen) back.Fill({ 1, row.top, row.right - 1, row.bottom - 1 }, chosen ? c.accent : c.raise);
        zones.push_back({ row, Video });
        RECT icon = Flip(Box(Px(10), y + (videoHeight - Px(28)) / 2, Px(28), Px(28)));
        bool lit = (over || rolling) && !chosen;
        back.Fill(icon, lit ? c.accent : c.ink);
        back.Fill(Grow(icon, -1), lit ? c.accent : kOrange.Fill());
        back.Draw(rolling ? Icon::StopSquare : Icon::Video, icon, 16 * scale, lit ? c.accentInk : kOrange.Line());
        const int lines[] = { 1080, 1440, 2160 }, using_ = VideoLines(screen);
        auto name = [&](int i) { return std::to_wstring(lines[i]) + L"p"; };
        int widths[3], total = -2, height = Px(26);
        for (int i = 0; i < 3; i++) total += widths[i] = Measure(name(i), 12.5f * scale).cx + Px(16);
        int left = size.cx - Px(14) - total;
        back.Write(L(rolling ? S::StopRecording : S::RecordVideo), Flip({ Px(46), y + Px(6), left - Px(6), y + Px(27) }), 12.5f * scale, chosen ? c.accentInk : c.ink, start);
        back.Write(settings.replaceSnippingTool ? L"Win+Shift+R" : L"MP4, 60 fps", Flip({ Px(46), y + Px(25), left - Px(6), y + Px(43) }), 11 * scale, chosen ? c.accentInk : c.muted, start);
        for (int i = 0; i < 3; left += widths[i++] - 1)
        {
            RECT cell = Box(left, y + (videoHeight - height) / 2, widths[i], height);
            Button(cell, name(i), LinesFirst + i, using_ == lines[i]);
            if (!chosen || using_ != lines[i]) continue;
            back.Fill(Flip(cell), c.ink); // orange on orange would not show
            back.Write(name(i), Grow(Flip(cell), -Px(4)), 12.5f * scale, c.bg, Align::Centre);
        }
        y += videoHeight;
        back.Fill(Box(0, y - 1, size.cx, 1), c.ink);
    }

    // One plain sentence about the button under the pointer, or about what the capture screen is doing now
    {
        S help = S::HelpNone;
        for (int i = 0; i < 6; i++) if (beside && mode == tiles[i].command) help = tiles[i].help;
        if (beside && mode == Command::Video) help = S::HelpVideo;
        const int about = hot ? hot : focus;
        if (about >= TileFirst && about < TileFirst + 6) help = tiles[about - TileFirst].help;
        if (about == Recent) help = S::HelpHistory;
        if (about == Video || (about >= LinesFirst && about < LinesFirst + 3)) help = S::HelpVideo;
        const int helpHeight = Px(kHelp);
        back.Fill(Box(1, y, size.cx - 2, helpHeight - 1), c.bg);
        back.Write(L(help), { Px(14), y, size.cx - Px(14), y + helpHeight - 1 }, 11.5f * scale, c.ink, start, Face::Ui, true);
        y += helpHeight;
        back.Fill(Box(0, y - 1, size.cx, 1), c.ink);
    }

    // Delay
    int delayHeight = Px(kDelay);
    back.Write(L(S::Delay), Flip({ Px(14), y + Px(5), Px(140), y + Px(26) }), 13 * scale, c.ink, start);
    back.Write(L(S::DelayNote), Flip({ Px(14), y + Px(24), size.cx - Px(150), y + Px(42) }), 11 * scale, c.muted, start);
    int none = Measure(L(S::Now), 12.5f * scale).cx + Px(20), each = Px(40), h = Px(26), bx = size.cx - Px(14) - none - 2 * each + 2;
    int by = y + (delayHeight - h) / 2;
    Button(Box(bx, by, none, h), L(S::Now), DelayFirst, delay == 0);
    Button(Box(bx + none - 1, by, each, h), settings.arabic ? L"3 ث" : L"3 s", DelayFirst + 1, delay == 3);
    Button(Box(bx + none + each - 2, by, each, h), settings.arabic ? L"5 ث" : L"5 s", DelayFirst + 2, delay == 5);
    y += delayHeight;

    if (open)
    {
        back.Fill(Box(0, y - 1, size.cx, 1), c.ink);
        auto key = [&](RECT area, UINT value, int id)
        {
            bool now = recording == id;
            wstring text = now ? L(S::PressKeys) : KeyName(value);
            int width = std::max(Px(96), (int)Measure(text, 12.5f * scale).cx + Px(20));
            bool mono = !now && value;
            Button(Box(area.right - width, area.top, width, H(area)), text, id, now, mono ? Face::Mono : Face::Ui);
        };
        auto trouble = [&](UINT value) { return HotkeyFailed(value) ? L(S::KeyTaken) : nullptr; };
        Row(y, S::Replace, L(S::ReplaceNote), [&](RECT a) { Toggle(a, settings.replaceSnippingTool, Replace); }, Replace);
        Row(y, S::CaptureKey, trouble(settings.areaKey), [&](RECT a) { key(a, settings.areaKey, AreaKey); });
        Row(y, S::WidgetKey, trouble(settings.widgetKey), [&](RECT a) { key(a, settings.widgetKey, WidgetKey); });
        Row(y, S::AfterSelecting, L(settings.copyRightAway ? S::CtrlTools : S::CtrlCopies), [&](RECT a) { Pair(a, L(S::CopyNow), L(S::ShowTools), !settings.copyRightAway, AfterCopy, AfterTools); });
        Row(y, S::SaveAs, L(S::SaveAsNote), [&](RECT a) { Pair(a, L"PNG", L"JPG", settings.jpg, Png, Jpg); });
        int change = Measure(L(S::Change), 12.5f * scale).cx + Px(24);
        wstring name = settings.folder; // drop leading folders until it fits: the end of a path says the most
        for (size_t slash; Measure(name, 11 * scale).cx > size.cx - change - Px(38) && (slash = name.find(L'\\', name.find_first_not_of(L'\\'))) != wstring::npos;)
            name = name.substr(slash + 1);
        Row(y, S::Folder, name.c_str(), [&](RECT a) { Button(Box(a.right - change, a.top, change, H(a)), L(S::Change), Folder); }, None, change);
        Row(y, S::AddShortcut, nullptr, [&](RECT a) // two separate switches: each is lit while its shortcut exists
        {
            int one = Measure(L(S::StartMenu), 12.5f * scale).cx + Px(20), two = Measure(L(S::Desktop), 12.5f * scale).cx + Px(20);
            Button(Box(a.right - one - two + 1, a.top, one, H(a)), L(S::StartMenu), StartLink, HasShortcut(Place::StartMenu));
            Button(Box(a.right - two, a.top, two, H(a)), L(S::Desktop), DesktopLink, HasShortcut(Place::Desktop));
        });
        const bool ready = UpdateIsReady();
        const wstring news = UpdateNote(), act = L(ready ? S::Restart : S::CheckNow);
        const int actWidth = Measure(act, 12.5f * scale).cx + Px(20);
        Row(y, S::AutoUpdate, news.c_str(), [&](RECT a)
        {
            Toggle(a, settings.autoUpdate, AutoUpdate);
            Button(Box(a.right - Px(44) - Px(8) - actWidth, a.top, actWidth, H(a)), act, CheckUpdate, ready);
        }, AutoUpdate, Px(52) + actWidth);
        Row(y, S::TestVersions, L(S::TestVersionsNote), [&](RECT a) { Toggle(a, settings.testVersions, TestVersions); }, TestVersions);
        Row(y, S::StartWithWindows, nullptr, [&](RECT a) { Toggle(a, StartsWithWindows(), StartUp); }, StartUp);
        // Quit
        RECT quit = Box(0, y, size.cx, size.cy - y);
        bool over = hot == Quit || focus == Quit;
        back.Fill(quit, over ? c.accent : c.ink);
        back.Write(L(S::Quit), quit, 13 * scale, over ? c.accentInk : c.bg, Align::Centre);
        zones.push_back({ quit, Quit });
    }
    back.Frame(Box(0, 0, size.cx, size.cy), c.ink);
    back.End();
}

// ---------------------------------------------------------------- behaviour

int Widget::ZoneAt(POINT p) const
{
    for (size_t i = zones.size(); i-- > 0;) // later zones sit on top
        if (Has(zones[i].r, p)) return zones[i].id;
    return None;
}

void Widget::FitTo(const Screen& on)
{
    float tallest = kHeader + 2 * kTile + kVideo + kHelp + kDelay + kRows * kRow + kFooter + 16;
    scale = std::min(on.scale, H(on.work) / tallest);
}

// ---------------------------------------------------------------- where it goes

RECT PlaceAtHome(const Home& home, SIZE size, const Screen& screen)
{
    const RECT& work = screen.work;
    int x = (int)roundf(home.x * screen.scale), y = (int)roundf(home.y * screen.scale);
    x = home.right ? work.right - x - size.cx : work.left + x;
    y = home.bottom ? work.bottom - y - size.cy : work.top + y;
    x = std::max<int>(work.left, std::min<int>(x, work.right - size.cx));
    y = std::max<int>(work.top, std::min<int>(y, work.bottom - size.cy));
    return Box(x, y, size.cx, size.cy);
}

// Measured from the nearest edges, so unfolding the settings grows it towards the middle of the screen.
Home HomeOf(const RECT& r, const Screen& screen)
{
    const RECT& work = screen.work;
    Home home;
    home.right = r.left + r.right > work.left + work.right;
    home.bottom = r.top + r.bottom > work.top + work.bottom;
    home.x = std::max(0, (int)roundf((home.right ? work.right - r.right : r.left - work.left) / screen.scale));
    home.y = std::max(0, (int)roundf((home.bottom ? work.bottom - r.bottom : r.top - work.top) / screen.scale));
    return home;
}

bool HideFromCaptures(HWND hwnd)
{
    return SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) != 0;
}

bool OwnWindow(HWND hwnd)
{
    DWORD process = 0;
    return hwnd && GetWindowThreadProcessId(hwnd, &process) && process == GetCurrentProcessId();
}

void Widget::Place()
{
    FitTo(screen);
    RECT r = PlaceAtHome(home, Size(), screen);
    Render();
    if (hwnd) SetWindowPos(hwnd, nullptr, r.left, r.top, W(r), H(r), SWP_NOZORDER | SWP_NOACTIVATE);
    else
    {
        Open(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, WS_POPUP, r, widgetTitle);
        HideFromCaptures(hwnd);
    }
    Dirty();
}

void Widget::Show()
{
    Place();
    Cloak(hwnd);
    ShowWindow(hwnd, beside ? SW_SHOWNOACTIVATE : SW_SHOW);
    UpdateWindow(hwnd);
    Uncloak(hwnd);
    if (!beside) TakeForeground(hwnd);
}

void Widget::StopRecording()
{
    if (recording == None) return;
    recording = None;
    ApplyHotkeys();
    if (beside) CaptureWith(Command::None); // hands the keyboard back to the capture screen
}

void Widget::Choose(int id)
{
    if (recording != None && id != recording) StopRecording();
    if (id >= TileFirst && id < TileFirst + 6)
    {
        const Command wanted = tiles[id - TileFirst].command;
        // Posted, not called: starting a capture replaces this very menu, which must have finished with the click by then.
        if (!beside || !CaptureWith(wanted)) PostMessageW(mainWindow, WM_SNIPT, (WPARAM)wanted, delay);
        return;
    }
    if (id == Video)
    {
        if (!beside || !CaptureWith(Command::Video)) PostMessageW(mainWindow, WM_SNIPT, (WPARAM)Command::Video, delay);
        return;
    }
    if (id == Recent)
    {
        if (!beside || !CaptureWith(Command::History)) PostMessageW(mainWindow, WM_SNIPT, (WPARAM)Command::History, 0);
        return;
    }
    if (beside && id > DelayFirst && id <= DelayFirst + 2) // time to open a menu: step aside, count down, come back
    {
        const Command again = mode;
        CancelCapture();
        Run(again, id == DelayFirst + 1 ? 3 : 5);
        return;
    }
    switch (id)
    {
    case Close: CloseWidget(); return;
    case LinesFirst: settings.videoLines = 1080; break;
    case LinesFirst + 1: settings.videoLines = 1440; break;
    case LinesFirst + 2: settings.videoLines = 2160; break;
    case StartLink: SetShortcut(Place::StartMenu, !HasShortcut(Place::StartMenu)); break;
    case DesktopLink: SetShortcut(Place::Desktop, !HasShortcut(Place::Desktop)); break;
    case Theme: settings.dark = !settings.dark; break;
    case Language: settings.arabic = !settings.arabic; break;
    case Gear: open = !open; Place(); return;
    case DelayFirst: delay = 0; Refresh(); return;
    case DelayFirst + 1: delay = 3; Refresh(); return;
    case DelayFirst + 2: delay = 5; Refresh(); return;
    case Replace: settings.replaceSnippingTool = !settings.replaceSnippingTool; ApplyHotkeys(); break;
    case AreaKey:
    case WidgetKey:
        if (recording == id) StopRecording();
        else
        {
            recording = id;
            SuspendHotkeys();
            if (beside) TakeForeground(hwnd); // to hear the keys
        }
        Refresh();
        return;
    case AfterTools: settings.copyRightAway = false; break;
    case AfterCopy: settings.copyRightAway = true; break;
    case Png: settings.jpg = false; break;
    case Jpg: settings.jpg = true; break;
    case Folder: ChooseFolder(); break;
    case AutoUpdate: settings.autoUpdate = !settings.autoUpdate; break;
    case TestVersions:
        settings.testVersions = !settings.testVersions;
        settings.Save();
        if (settings.testVersions) Run(Command::CheckUpdate); // there may be one already
        Refresh();
        return;
    case CheckUpdate: if (UpdateIsReady()) CancelCapture(); Run(UpdateIsReady() ? Command::Restart : Command::CheckUpdate); return;
    case StartUp: SetStartsWithWindows(!StartsWithWindows()); break;
    case Quit: CancelCapture(); Run(Command::Quit); return;
    default: return;
    }
    settings.Save();
    Refresh();
}

void Widget::ChooseFolder()
{
    ComPtr<IFileOpenDialog> dialog;
    if (FAILED(CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&dialog)))) return;
    DWORD options = 0;
    dialog->GetOptions(&options);
    dialog->SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
    ComPtr<IShellItem> item;
    if (FAILED(dialog->Show(hwnd)) || FAILED(dialog->GetResult(&item))) return;
    PWSTR path = nullptr;
    if (SUCCEEDED(item->GetDisplayName(SIGDN_FILESYSPATH, &path)) && path) settings.folder = path;
    CoTaskMemFree(path);
}

LRESULT Widget::On(UINT message, WPARAM w, LPARAM l)
{
    POINT p = { GET_X_LPARAM(l), GET_Y_LPARAM(l) };
    switch (message)
    {
    case WM_PAINT:
    {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        back.Present(dc, paint.rcPaint);
        EndPaint(hwnd, &paint);
        return 0;
    }
    case WM_ERASEBKGND: return 1;
    case WM_MOUSEMOVE:
    {
        TRACKMOUSEEVENT track = { sizeof track, TME_LEAVE, hwnd, 0 };
        TrackMouseEvent(&track);
        int id = ZoneAt(p);
        if (id != hot) { hot = id; Refresh(); }
        return 0;
    }
    case WM_MOUSELEAVE: hot = None; Refresh(); return 0;
    case WM_LBUTTONDOWN:
        focus = None;
        pressed = ZoneAt(p);
        if (!pressed && p.y < Px(kHeader)) // the header drags the widget
        {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
            return 0;
        }
        SetCapture(hwnd);
        Refresh();
        return 0;
    case WM_LBUTTONUP:
    {
        ReleaseCapture();
        int id = pressed;
        pressed = None;
        Refresh();
        if (id && ZoneAt(p) == id) Choose(id);
        return 0;
    }
    case WM_EXITSIZEMOVE: // it stays where it was dropped, until it is closed
    {
        RECT r;
        GetWindowRect(hwnd, &r);
        screen = ScreenAt(Screens(), { (r.left + r.right) / 2, (r.top + r.bottom) / 2 });
        home = HomeOf(r, screen);
        Place();
        if (beside) CaptureWith(Command::None); // moving it took the keyboard; the capture screen gets it back
        return 0;
    }
    case WM_DPICHANGED: return 0; // dropping it on the other screen fits it to that one
    case WM_SETCURSOR:
        if (LOWORD(l) == HTCLIENT) { SetCursor(LoadCursorW(nullptr, hot ? IDC_HAND : IDC_ARROW)); return TRUE; }
        break;
    case WM_SYSKEYDOWN:
    case WM_KEYUP:
    case WM_KEYDOWN:
    {
        UINT vk = (UINT)w;
        if (message == WM_KEYUP && !(recording != None && vk == VK_SNAPSHOT)) return 0; // PrtSc only ever sends key-up
        if (recording != None)
        {
            if (vk == VK_SHIFT || vk == VK_CONTROL || vk == VK_MENU || vk == VK_LWIN || vk == VK_RWIN) return 0;
            UINT& target = recording == AreaKey ? settings.areaKey : settings.widgetKey;
            if (vk == VK_BACK || vk == VK_DELETE) target = 0;
            else if (vk != VK_ESCAPE)
            {
                UINT mods = (GetKeyState(VK_CONTROL) < 0 ? MOD_CONTROL : 0) | (GetKeyState(VK_SHIFT) < 0 ? MOD_SHIFT : 0) | (GetKeyState(VK_MENU) < 0 ? MOD_ALT : 0)
                    | (GetKeyState(VK_LWIN) < 0 || GetKeyState(VK_RWIN) < 0 ? MOD_WIN : 0);
                bool alone = vk == VK_SNAPSHOT || (vk >= VK_F1 && vk <= VK_F24);
                if (!mods && !alone) return 0; // a bare letter would stop that letter from being typed anywhere
                target = MAKELONG(vk, mods);
            }
            StopRecording();
            settings.Save();
            Refresh();
            return 0;
        }
        if (message == WM_SYSKEYDOWN) break;
        if (vk == VK_ESCAPE) { if (beside) CancelCapture(); else CloseWidget(); return 0; }
        if (vk >= '1' && vk <= '7') { Choose(TileFirst + vk - '1'); return 0; } // 7 is video
        if (vk == '8') { Choose(Recent); return 0; }
        if (vk == VK_TAB || vk == VK_RIGHT || vk == VK_LEFT || vk == VK_DOWN || vk == VK_UP)
        {
            bool backwards = vk == VK_TAB ? GetKeyState(VK_SHIFT) < 0 : vk == VK_UP || vk == (UINT)(settings.arabic ? VK_RIGHT : VK_LEFT);
            int at = -1, count = (int)zones.size();
            for (int i = 0; i < count; i++) if (zones[i].id == focus) at = i;
            if (at < 0) for (int i = 0; i < count; i++) if (zones[i].id == TileFirst) at = backwards ? i + 1 : i - 1;
            focus = zones[(at + (backwards ? -1 : 1) + count) % count].id;
            Refresh();
            return 0;
        }
        if ((vk == VK_RETURN || vk == VK_SPACE) && focus) { Choose(focus); return 0; }
        return 0;
    }
    case WM_MOUSEACTIVATE:
        if (beside && recording == None) return MA_NOACTIVATE; // the capture screen keeps the keyboard, so Esc still works
        break;
    case WM_ACTIVATE:
        if (LOWORD(w) != WA_INACTIVE || !IsWindowEnabled(hwnd) || OwnWindow((HWND)l)) return 0;
        if (beside) CancelCapture(); // the user went elsewhere
        else { leftAt = GetTickCount64(); PostMessageW(hwnd, WM_CLOSE, 0, 0); } // like any flyout
        return 0;
    case WM_CLOSE: CloseWidget(); return 0;
    }
    return Window::On(message, w, l);
}

// ---------------------------------------------------------------- one at a time

bool WidgetIsOpen() { return widget && widget->hwnd; }
bool WidgetJustLeft() { return GetTickCount64() - leftAt < 400; }

static void Open(const Screen& screen, bool beside, Command mode, const std::vector<RECT>& clear = {})
{
    CloseWidget();
    settings.Load(); // the recorder saves its choices from another process
    widget.reset(new Widget());
    widget->screen = screen;
    widget->beside = beside;
    widget->mode = mode;
    widget->FitTo(screen);
    auto covers = [&]
    {
        const RECT r = PlaceAtHome(widget->home, widget->Size(), screen);
        return std::any_of(clear.begin(), clear.end(), [&](const RECT& c) { return !Empty(Clip(c, r)); });
    };
    if (covers()) // quick settings and notifications open in the same corner
    {
        widget->home.right = false;
        if (covers()) widget->home.right = true;
    }
    widget->Show();
}

void OpenWidget()
{
    if (WidgetIsOpen()) return TakeForeground(widget->hwnd);
    POINT cursor;
    GetCursorPos(&cursor);
    Open(ScreenAt(Screens(), cursor), false, Command::None);
}

void OpenWidgetBeside(const Screen& screen, Command mode, const std::vector<RECT>& clear)
{
    Open(screen, true, mode, clear);
}

void ShowWidgetBeside(bool visible)
{
    if (!WidgetIsOpen() || !widget->beside) return;
    // Shown again on top: of two windows that both stay in front, the one touched last covers the other.
    SetWindowPos(widget->hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | (visible ? SWP_SHOWWINDOW : SWP_HIDEWINDOW));
}

void ChooseBeside(Command mode)
{
    if (!WidgetIsOpen()) return;
    widget->mode = mode;
    RefreshWidget();
}

void CloseWidget()
{
    if (!WidgetIsOpen()) return;
    if (widget->recording != Widget::None) { widget->recording = Widget::None; ApplyHotkeys(); }
    widget->Destroy();
    widget->back.Free();
}

void RefreshWidget()
{
    if (WidgetIsOpen() && widget->recording == Widget::None) { widget->Render(); widget->Dirty(); }
}

RECT WidgetRect()
{
    RECT r = {};
    if (WidgetIsOpen() && IsWindowVisible(widget->hwnd)) GetWindowRect(widget->hwnd, &r);
    return r;
}
