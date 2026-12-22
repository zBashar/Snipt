// The snips of the last week, newest first. Pictures come from the files already kept for pasting, so nothing extra stays in memory.
#include "history.h"
#include <shellapi.h>
#include <shlobj.h>
#include <thread>

static std::unique_ptr<History> history;
static const float kWide = 360, kHead = 52, kThumb = 78, kCaption = 22, kFoot = 34, kEmpty = 120;
static const int kColumns = 3, kMostRows = 4;

int History::Rows() const { return ((int)snips.size() + kColumns - 1) / kColumns; }

int History::ShownRows() const
{
    const int room = H(screen.work) - Px(32) - Px(kHead) - Px(kFoot);
    return std::clamp(std::min(Rows(), room / Px(kThumb + kCaption)), 1, kMostRows);
}

SIZE History::Size() const
{
    return { Px(kWide), Px(kHead) + Px(kFoot) + (snips.empty() ? Px(kEmpty) : ShownRows() * Px(kThumb + kCaption)) };
}

RECT History::Flip(RECT r) const
{
    if (!settings.arabic) return r;
    const int w = Size().cx;
    return { w - r.right, r.top, w - r.left, r.bottom };
}

static bool Moving(const Snip& snip) { return snip.saved; }
static bool Convertible(const Snip& snip) { return snip.saved && snip.name.size() > 4 && !_wcsicmp(snip.name.c_str() + snip.name.size() - 4, L".mp4"); }

std::vector<History::Action> History::Actions(const Snip& snip) const
{
    if (!Moving(snip)) return { { Icon::Pen, S::Edit, DoEdit }, { Icon::Pin, S::Pin, DoPin }, { Icon::Save, S::Save, DoSave } };
    std::vector<Action> all = { { Icon::Play, S::Play, DoPlay } };
    if (Convertible(snip)) all.push_back({ Icon::Gif, S::MakeGif, DoGif });
    all.push_back({ Icon::Folder, S::OpenFolder, DoShow });
    return all;
}

static wstring WhenWas(const SYSTEMTIME& t)
{
    SYSTEMTIME now;
    GetLocalTime(&now);
    wchar_t clock[64] = L"", day[64] = L"";
    GetTimeFormatEx(LOCALE_NAME_USER_DEFAULT, TIME_NOSECONDS, &t, nullptr, clock, 64);
    if (t.wYear == now.wYear && t.wMonth == now.wMonth && t.wDay == now.wDay) return clock;
    GetDateFormatEx(LOCALE_NAME_USER_DEFAULT, 0, &t, L"ddd", day, 64, nullptr);
    return wstring(day) + L" " + clock;
}

// ---------------------------------------------------------------- drawing

void History::Render()
{
    const Palette& c = Colours();
    const SIZE size = Size();
    if (!back.Create(size.cx, size.cy)) return;
    zones.clear();
    const Align start = settings.arabic ? Align::Right : Align::Left;
    back.Begin();
    back.Fill(Box(0, 0, size.cx, size.cy), c.panel);

    const int head = Px(kHead), side = Px(30), top = (head - side) / 2;
    back.Paper(Box(0, 0, size.cx, head), scale);
    back.Write(L(S::History), Flip({ Px(14), 0, Px(200), head }), 18 * scale, c.ink, start);
    auto button = [&](RECT r, int id, const std::function<void(RECT, Argb)>& inside)
    {
        const RECT at = Flip(r);
        const bool over = hot == id, down = over && pressed == id;
        back.Fill(at, c.ink);
        back.Fill(Grow(at, -1), down ? c.accent : over ? c.raise : c.panel);
        inside(at, down ? c.accentInk : c.ink);
        if (focus == id) back.Frame(Grow(at, Px(2)), c.accent, std::max(1, Px(2)));
        zones.push_back({ at, id });
    };
    int x = size.cx - Px(14) - side;
    button(Box(x, top, side, side), Close, [&](RECT r, Argb ink) { back.Draw(Icon::Close, r, 16 * scale, ink); });
    if (!snips.empty())
    {
        const int wide = Measure(L(S::Clear), 12.5f * scale).cx + Px(20);
        x -= wide + Px(6);
        button(Box(x, top, wide, side), Clear, [&](RECT r, Argb ink) { back.Write(L(S::Clear), r, 12.5f * scale, ink, Align::Centre); });
    }
    back.Fill(Box(0, head - 1, size.cx, 1), c.ink);

    wstring about = L(S::HistoryNote);
    if (snips.empty())
    {
        back.Write(L(S::HistoryEmpty), Box(Px(14), head + Px(32), size.cx - Px(28), Px(28)), 15 * scale, c.ink, Align::Centre);
        const wstring key = settings.replaceSnippingTool ? L"Win+Shift+S" : settings.areaKey ? KeyName(settings.areaKey) : KeyName(settings.widgetKey);
        back.Write(::Fill(S::HistoryEmptyNote, key), Box(Px(14), head + Px(60), size.cx - Px(28), Px(24)), 12.5f * scale, c.muted, Align::Centre);
    }
    const int wide = size.cx / kColumns, thumb = Px(kThumb), high = Px(kThumb + kCaption), rows = ShownRows();
    for (int i = first * kColumns; i < std::min<int>((int)snips.size(), (first + rows) * kColumns); i++)
    {
        const Snip& snip = snips[i];
        const int column = i % kColumns, row = i / kColumns - first, y = head + row * high, left = column * wide;
        const RECT cell = Box(left, y, column == kColumns - 1 ? size.cx - left : wide, high), at = Flip(cell);
        const RECT picture = { at.left, at.top, at.right, at.top + thumb };
        const bool over = hot >= IdOf(i, 0) && hot < IdOf(i + 1, 0);
        back.Fill(at, over ? c.raise : c.panel);
        if (const ImageRef& image = thumbs[i]) back.DrawImage(*image, picture);
        else
        {
            back.Fill(picture, Moving(snip) ? kOrange.Fill() : c.soft);
            if (Moving(snip)) back.Draw(Icon::Video, picture, 24 * scale, kOrange.Line(), 2);
        }
        if (Moving(snip) && thumbs[i]) // a still from a recording needs to say what it is
        {
            const RECT mark = Flip(Box(cell.left + Px(6), y + Px(6), Px(22), Px(22)));
            back.Fill(mark, kInk);
            back.Draw(Icon::Play, mark, 12 * scale, kPaper);
        }
        back.Write(WhenWas(snip.taken), { at.left + Px(8), at.top + thumb, at.right - Px(8), at.bottom - 1 }, 11 * scale, over ? c.ink : c.muted, start);
        zones.push_back({ at, IdOf(i, 0) });
        if (over)
        {
            about = L(S::Copy);
            const auto actions = Actions(snip);
            int ax = cell.right - Px(4) - (int)actions.size() * Px(27);
            for (const Action& a : actions)
            {
                const RECT r = Flip(Box(ax, y + thumb - Px(30), Px(26), Px(26)));
                const bool lit = hot == IdOf(i, a.what);
                back.Fill(r, c.ink);
                back.Fill(Grow(r, -1), lit ? c.accent : c.panel);
                back.Draw(a.icon, r, 14 * scale, lit ? c.accentInk : c.ink);
                zones.push_back({ r, IdOf(i, a.what) });
                if (lit) about = L(a.name);
                ax += Px(27);
            }
        }
        if (focus == IdOf(i, 0)) back.Frame(at, c.accent, std::max(1, Px(3)));
        if (column) back.Fill(Flip(Box(left, y, 1, high)), c.ink);
        back.Fill(Box(0, y + high - 1, size.cx, 1), c.ink);
    }
    // Where the list is, when there is more of it than fits
    if (Rows() > rows)
    {
        const int all = rows * high, length = std::max(Px(20), all * rows / Rows()), down = (all - length) * first / std::max(1, Rows() - rows);
        back.Fill(Flip(Box(size.cx - Px(4), head + down, Px(4), length)), c.accent);
    }
    const RECT foot = { 0, size.cy - Px(kFoot), size.cx, size.cy };
    back.Fill(foot, c.bg);
    back.Fill(Box(0, foot.top - 1, size.cx, 1), c.ink);
    back.Write(about, { Px(14), foot.top, size.cx - Px(14), foot.bottom }, 11.5f * scale, c.ink, start);
    back.Frame(Box(0, 0, size.cx, size.cy), c.ink);
    back.End();
    FetchThumbs();
}

// ---------------------------------------------------------------- small pictures, made on another thread and only for what is on show

static ImageRef StillOf(const wstring& path, SIZE size) // Windows keeps one for every video it has seen
{
    ComPtr<IShellItemImageFactory> factory;
    HBITMAP bitmap = nullptr;
    if (FAILED(SHCreateItemFromParsingName(path.c_str(), nullptr, IID_PPV_ARGS(&factory)))) return nullptr;
    if (FAILED(factory->GetImage({ size.cx * 2, size.cy * 2 }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK, &bitmap))) return nullptr;
    BITMAP info = {};
    ImageRef image;
    if (GetObjectW(bitmap, sizeof info, &info) && info.bmWidth > 0 && info.bmHeight > 0)
    {
        image = std::make_shared<Image>(info.bmWidth, info.bmHeight);
        BITMAPINFO want = {};
        want.bmiHeader = { sizeof(BITMAPINFOHEADER), image->w, -image->h, 1, 32, BI_RGB };
        HDC dc = GetDC(nullptr);
        if (!GetDIBits(dc, bitmap, 0, image->h, image->px.get(), &want, DIB_RGB_COLORS)) image.reset();
        ReleaseDC(nullptr, dc);
    }
    DeleteObject(bitmap);
    return image;
}

static ImageRef Cover(ImageRef image, SIZE size)
{
    if (!image) return nullptr;
    const double k = std::max((double)size.cx / image->w, (double)size.cy / image->h);
    const int w = std::clamp((int)lround(size.cx / k), 1, image->w), h = std::clamp((int)lround(size.cy / k), 1, image->h);
    image = Crop(*image, Box((image->w - w) / 2, image->h > image->w * 2 ? 0 : (image->h - h) / 2, w, h)); // of a whole page, the top
    if (image && (image->w > size.cx || image->h > size.cy)) image = ShrinkTo(*image, size.cx, size.cy);
    return image;
}

void History::FetchThumbs()
{
    struct Job { int index; wstring path; bool moving; };
    std::vector<Job> jobs;
    for (int i = first * kColumns; i < std::min<int>((int)snips.size(), (first + ShownRows()) * kColumns); i++)
    {
        if (asked[i]) continue;
        asked[i] = true;
        jobs.push_back({ i, snips[i].path, Moving(snips[i]) });
    }
    if (jobs.empty() || !hwnd) { for (const Job& job : jobs) asked[job.index] = false; return; }
    const SIZE size = { Px(kWide) / kColumns, Px(kThumb) };
    std::thread([jobs, size, tray = tray, to = hwnd]
    {
        CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
        for (const Job& job : jobs)
        {
            if (tray->stop) break;
            ImageRef image = Cover(job.moving ? StillOf(job.path, size) : LoadImageFile(job.path, size), size);
            if (!image) continue;
            for (int i = 0; i < image->w * image->h; i++) image->px[i] |= 0xFF000000;
            {
                std::lock_guard<std::mutex> hold(tray->lock);
                tray->ready.push_back({ job.index, image });
            }
            PostMessageW(to, WM_THUMBS, 0, 0);
        }
        CoUninitialize();
    }).detach();
}

// ---------------------------------------------------------------- behaviour

void History::Load(std::vector<Snip> list)
{
    snips = std::move(list);
    if (snips.size() > 300) snips.resize(300);
    thumbs.assign(snips.size(), nullptr);
    asked.assign(snips.size(), false);
    if (tray) tray->stop = true;
    tray = std::make_shared<Tray>();
    first = 0;
    hot = pressed = None;
    focus = snips.empty() ? None : focus;
}

void History::Show()
{
    const RECT r = PlaceAtHome(Home(), Size(), screen);
    Open(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, WS_POPUP, r, L"Snipt recent");
    HideFromCaptures(hwnd);
    Render();
    Cloak(hwnd);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    Uncloak(hwnd);
    TakeForeground(hwnd);
}

int History::ZoneAt(POINT p) const
{
    for (size_t i = zones.size(); i-- > 0;) if (Has(zones[i].first, p)) return zones[i].second;
    return None;
}

void History::ScrollTo(int row)
{
    row = std::clamp(row, 0, std::max(0, Rows() - ShownRows()));
    if (row == first) return;
    first = row;
    hot = None;
    if (hwnd)
    {
        POINT p;
        GetCursorPos(&p);
        ScreenToClient(hwnd, &p);
        Render();
        hot = ZoneAt(p);
    }
    Refresh();
}

void History::Choose(int id)
{
    if (id == Close) return CloseHistory();
    if (id == Clear)
    {
        ForgetSnips();
        Load(RecentSnips());
        const RECT r = PlaceAtHome(Home(), Size(), screen);
        if (hwnd) SetWindowPos(hwnd, nullptr, r.left, r.top, W(r), H(r), SWP_NOZORDER | SWP_NOACTIVATE);
        return Refresh();
    }
    if (id < IdOf(0, 0)) return;
    const Snip snip = snips[IndexOf(id)]; // a copy: closing forgets the list
    const int what = PartOf(id);
    const ImageRef image = Moving(snip) ? nullptr : LoadImageFile(snip.path);
    CloseHistory();
    if (GetFileAttributesW(snip.path.c_str()) == INVALID_FILE_ATTRIBUTES || (!Moving(snip) && !image)) return ShowToast(ToastKind::Problem, L(S::FileGone), L(S::FileGoneNote));
    POINT cursor;
    GetCursorPos(&cursor);
    switch (what)
    {
    case DoEdit:
        if (FitsAScreen(*image)) return EditImage(image);
        OpenPin(image, cursor); // a whole page is taller than any screen, and a pin can be zoomed
        return;
    case DoPin: return OpenPin(image, { cursor.x - image->w / 2, cursor.y - image->h / 2 });
    case DoSave: return DeliverImage(image, true);
    case DoPlay: ShellExecuteW(nullptr, L"open", snip.path.c_str(), nullptr, nullptr, SW_SHOWNORMAL); return;
    case DoShow: return Reveal(snip.path);
    case DoGif: StartSelf(L"gif \"" + snip.path + L"\" 0 0"); return;
    }
    if (!CopySnip(snip, image)) return ShowToast(ToastKind::Problem, L(S::ClipboardBusy), L(S::ClipboardNote));
    Note note;
    note.title = L(S::Copied);
    note.text = image ? std::to_wstring(image->w) + L" \u00D7 " + std::to_wstring(image->h) : snip.name;
    note.image = image;
    (image ? note.copy : note.file) = snip.path;
    ShowToast(note);
}

LRESULT History::On(UINT message, WPARAM w, LPARAM l)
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
    case WM_THUMBS:
    {
        std::lock_guard<std::mutex> hold(tray->lock);
        for (auto& made : tray->ready) if (made.first < (int)thumbs.size()) thumbs[made.first] = made.second;
        tray->ready.clear();
        Refresh();
        return 0;
    }
    case WM_MOUSEMOVE:
    {
        TRACKMOUSEEVENT track = { sizeof track, TME_LEAVE, hwnd, 0 };
        TrackMouseEvent(&track);
        if (w & MK_LBUTTON && pressed >= IdOf(0, 0) && PartOf(pressed) == 0 && (abs(p.x - from.x) > GetSystemMetrics(SM_CXDRAG) || abs(p.y - from.y) > GetSystemMetrics(SM_CYDRAG)))
        {
            const int i = IndexOf(pressed);
            const wstring path = snips[i].path;
            const ImageRef little = thumbs[i];
            pressed = None;
            dragging = true; // the program it is dropped on may come to the front, which would close this
            const bool taken = DragOut(hwnd, path, little.get());
            dragging = false;
            if (taken || GetForegroundWindow() != hwnd) PostMessageW(hwnd, WM_CLOSE, 0, 0);
            return 0;
        }
        const int id = ZoneAt(p);
        if (id != hot) { hot = id; Refresh(); }
        return 0;
    }
    case WM_MOUSELEAVE: hot = None; Refresh(); return 0;
    case WM_LBUTTONDOWN:
        focus = None;
        pressed = ZoneAt(p);
        from = p;
        SetCapture(hwnd);
        Refresh();
        return 0;
    case WM_LBUTTONUP:
    {
        ReleaseCapture();
        const int id = pressed;
        pressed = None;
        Refresh();
        if (id && ZoneAt(p) == id) Choose(id);
        return 0;
    }
    case WM_MOUSEWHEEL:
        turned += GET_WHEEL_DELTA_WPARAM(w);
        if (const int notches = turned / WHEEL_DELTA) { turned -= notches * WHEEL_DELTA; ScrollTo(first - notches); }
        return 0;
    case WM_SETCURSOR:
        if (LOWORD(l) == HTCLIENT) { SetCursor(LoadCursorW(nullptr, hot ? IDC_HAND : IDC_ARROW)); return TRUE; }
        break;
    case WM_KEYDOWN: KeyDown((UINT)w); return 0;
    case WM_ACTIVATE:
        if (LOWORD(w) == WA_INACTIVE && !dragging) PostMessageW(hwnd, WM_CLOSE, 0, 0);
        return 0;
    case WM_CLOSE: if (!dragging) CloseHistory(); return 0;
    }
    return Window::On(message, w, l);
}

void History::KeyDown(UINT vk)
{
    if (vk == VK_ESCAPE) return CloseHistory();
    const int count = (int)snips.size();
    if (!count) return;
    const int at = focus >= IdOf(0, 0) ? IndexOf(focus) : -1;
    int next = at;
    switch (vk)
    {
    case VK_RIGHT: next = settings.arabic ? at - 1 : at + 1; break;
    case VK_LEFT: next = settings.arabic ? at + 1 : at - 1; break;
    case VK_TAB: next = GetKeyState(VK_SHIFT) < 0 ? at - 1 : at + 1; break;
    case VK_DOWN: next = at < 0 ? 0 : at + kColumns; break;
    case VK_UP: next = at - kColumns; break;
    case VK_NEXT: next = at + kColumns * ShownRows(); break;
    case VK_PRIOR: next = at - kColumns * ShownRows(); break;
    case VK_HOME: next = 0; break;
    case VK_END: next = count - 1; break;
    case VK_RETURN:
    case VK_SPACE: if (at >= 0) Choose(IdOf(at, 0)); return;
    case 'E': if (at >= 0 && !Moving(snips[at])) Choose(IdOf(at, DoEdit)); return;
    case 'P': if (at >= 0 && !Moving(snips[at])) Choose(IdOf(at, DoPin)); return;
    case 'S': if (at >= 0 && !Moving(snips[at])) Choose(IdOf(at, DoSave)); return;
    default: return;
    }
    next = std::clamp(next, 0, count - 1);
    focus = IdOf(next, 0);
    const int row = next / kColumns;
    if (row < first) ScrollTo(row);
    else if (row >= first + ShownRows()) ScrollTo(row - ShownRows() + 1);
    Refresh();
}

// ---------------------------------------------------------------- one at a time

bool HistoryIsOpen() { return history && history->hwnd; }

void OpenHistory()
{
    if (HistoryIsOpen()) return TakeForeground(history->hwnd);
    POINT cursor;
    GetCursorPos(&cursor);
    settings.Load(); // recordings may have been saved somewhere else by now
    history.reset(new History());
    history->screen = ScreenAt(Screens(), cursor);
    history->scale = history->screen.scale;
    history->Load(RecentSnips());
    history->Show();
}

void CloseHistory()
{
    if (!HistoryIsOpen()) return;
    history->tray->stop = true;
    history->Destroy();
    history->back.Free();
    history->thumbs.assign(history->snips.size(), nullptr);
}
