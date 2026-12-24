// Two small windows: the note that confirms a capture, and captures pinned on top of everything.
#include "popups.h"
#include <list>
#include <shellapi.h>

// ---------------------------------------------------------------- toast

static std::unique_ptr<Toast> toast;
static int toastNumber = 0; // tells one note from the next, even when it lands on the same address

int Toast::Px(float v) const { return (int)roundf(v * scale); }

std::vector<Toast::Action> Toast::Actions() const // in the order they are read
{
    std::vector<Action> all;
    if (note.kind != ToastKind::Done) return all;
    if (note.restart) all.push_back({ Icon::Again, S::Restart, DoRestart });
    if (!note.link.empty()) all.push_back({ Icon::Link, S::OpenLink, DoOpen });
    if (note.image && FitsAScreen(*note.image)) all.push_back({ Icon::Pen, S::Edit, DoEdit });
    if (note.image) all.push_back({ Icon::Pin, S::Pin, DoPin });
    else if (!note.file.empty()) all.push_back({ Icon::Play, S::Play, DoPlay });
    if (note.gif.cx > 0) all.push_back({ Icon::Gif, S::MakeGif, DoGif });
    if (!note.file.empty()) all.push_back({ Icon::Folder, S::OpenFolder, DoShow });
    else if (note.image) all.push_back({ Icon::Save, S::Save, DoSave });
    return all;
}

SIZE Toast::Size() const
{
    const auto actions = Actions();
    int text = std::max(Measure(note.title, 14 * scale).cx, std::min<LONG>(Px(260), Measure(note.kind == ToastKind::Wait ? note.hint : note.text, 12 * scale).cx));
    for (const Action& a : actions) text = std::max<int>(text, Measure(L(a.name), 12 * scale).cx); // room for what pointing at it says
    if (!Draggable().empty()) text = std::max<int>(text, Measure(L(S::DragOut), 12 * scale).cx);
    return SIZE{ Px(12 + 44 + 12) + text + Px(16) + (int)actions.size() * Px(40), Px(68) };
}

void Toast::Render()
{
    const Palette& c = Colours();
    SIZE size = Size();
    if (!back.Create(size.cx, size.cy)) return;
    zones.clear();
    auto flip = [&](RECT r) { return settings.arabic ? RECT{ size.cx - r.right, r.top, size.cx - r.left, r.bottom } : r; };
    back.Begin();
    back.Fill(Box(0, 0, size.cx, size.cy), c.panel);
    RECT tile = flip(Box(Px(12), Px(12), Px(44), Px(44)));
    const bool wait = note.kind == ToastKind::Wait;
    back.Fill(tile, c.ink);
    if (note.image)
    {
        // A square cut from the middle of the capture, scaled down.
        const Image& image = *note.image;
        const int side = W(tile) - 2, take = std::min(image.w, image.h);
        const RECT middle = Box((image.w - take) / 2, image.h > image.w * 2 ? 0 : (image.h - take) / 2, take, take);
        const ImageRef square = Crop(image, middle), thumb = square ? ShrinkTo(*square, side, side) : nullptr;
        if (thumb) back.DrawImage(*thumb, Grow(tile, -1));
    }
    else
    {
        const bool bad = note.kind == ToastKind::Problem, video = !note.file.empty(), link = !note.link.empty();
        back.Fill(Grow(tile, -1), swatch ? swatch : wait ? c.accent : bad ? kPink.Fill() : video ? kOrange.Fill() : link ? kCyan.Fill() : kGreen.Fill());
        if (wait) back.Write(note.text, tile, (note.text.size() > 2 ? 14 : 22) * scale, kInk, Align::Centre);
        else if (!swatch) back.Draw(bad ? Icon::Alert : video ? Icon::Video : link ? Icon::Link : Icon::Check, tile, 22 * scale, bad ? kPink.Line() : video ? kOrange.Line() : link ? kCyan.Line() : kGreen.Line(), 2);
    }
    const auto actions = Actions();
    const int textRight = size.cx - Px(12) - (int)actions.size() * Px(40);
    const Align side = settings.arabic ? Align::Right : Align::Left;
    wstring below = wait ? note.hint : note.text;
    if (over && !wait) // says what a click or a drag would do
    {
        for (const Action& a : actions) if (a.id == hot) below = L(a.name);
        if (!hot && !Draggable().empty()) below = L(S::DragOut);
    }
    if (below.empty()) back.Write(note.title, flip({ Px(68), 0, textRight, size.cy }), 14 * scale, c.ink, side);
    else
    {
        back.Write(note.title, flip({ Px(68), Px(13), textRight, Px(35) }), 14 * scale, c.ink, side);
        back.Write(below, flip({ Px(68), Px(34), textRight, Px(54) }), 12 * scale, c.muted, side);
    }
    int x = textRight + Px(6);
    for (const Action& a : actions)
    {
        RECT r = flip(Box(x, Px(17), Px(34), Px(34)));
        back.Fill(r, c.ink);
        back.Fill(Grow(r, -1), hot == a.id ? c.accent : c.panel);
        back.Draw(a.icon, r, 17 * scale, hot == a.id ? c.accentInk : c.ink);
        zones.push_back({ r, a.id });
        x += Px(40);
    }
    back.Frame(Box(0, 0, size.cx, size.cy), c.ink);
    back.End();
}

void Toast::LeaveAfter(int ms)
{
    if (note.kind != ToastKind::Wait || note.hint.empty()) SetTimer(hwnd, 1, ms, nullptr);
}

LRESULT Toast::On(UINT message, WPARAM w, LPARAM l)
{
    POINT p = { GET_X_LPARAM(l), GET_Y_LPARAM(l) };
    auto at = [&] { for (auto& z : zones) if (Has(z.first, p)) return z.second; return (int)None; };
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
    case WM_MOUSEACTIVATE: return MA_NOACTIVATE;
    case WM_LBUTTONDOWN:
        pressed = p;
        SetCapture(hwnd);
        return 0;
    case WM_MOUSEMOVE:
    {
        TRACKMOUSEEVENT track = { sizeof track, TME_LEAVE, hwnd, 0 };
        TrackMouseEvent(&track);
        KillTimer(hwnd, 1); // stays while the pointer is on it
        if (w & MK_LBUTTON && pressed.x != INT_MIN && (abs(p.x - pressed.x) > GetSystemMetrics(SM_CXDRAG) || abs(p.y - pressed.y) > GetSystemMetrics(SM_CYDRAG)))
        {
            const bool body = std::none_of(zones.begin(), zones.end(), [&](auto& z) { return Has(z.first, pressed); });
            pressed.x = INT_MIN;
            if (!body || Draggable().empty()) return 0;
            const int number = toastNumber;
            const Note mine = note; // a new capture may replace this window before the drag is over
            const bool taken = DragOut(hwnd, Draggable(), mine.image.get());
            if (number != toastNumber || !toast || !toast->hwnd) return 0;
            if (taken) Destroy();
            else LeaveAfter(3200);
            return 0;
        }
        int id = at();
        if (id != hot || !over) { hot = id; over = true; Render(); Dirty(); }
        return 0;
    }
    case WM_MOUSELEAVE: hot = None; over = false; Render(); Dirty(); LeaveAfter(1200); return 0;
    case WM_SETCURSOR: SetCursor(LoadCursorW(nullptr, hot || !Draggable().empty() ? IDC_HAND : IDC_ARROW)); return TRUE;
    case WM_LBUTTONUP:
    {
        ReleaseCapture();
        if (pressed.x == INT_MIN) return 0; // the end of a drag, or the button went down somewhere else
        const int id = at();
        const Note mine = note;
        Destroy();
        POINT cursor;
        GetCursorPos(&cursor);
        switch (id) // whatever follows may replace this note, so nothing may come after it
        {
        case DoPin: OpenPin(mine.image, { cursor.x - mine.image->w, cursor.y - mine.image->h }); break;
        case DoShow: Reveal(mine.file); break;
        case DoRestart: PostMessageW(mainWindow, WM_SNIPT, (WPARAM)Command::Restart, 0); break;
        case DoPlay: ShellExecuteW(nullptr, L"open", mine.file.c_str(), nullptr, nullptr, SW_SHOWNORMAL); break;
        case DoOpen: OpenLink(mine.link); break;
        case DoEdit: EditImage(mine.image); break;
        case DoGif: StartSelf(L"gif \"" + mine.file + L"\" " + std::to_wstring(mine.gif.cx) + L" " + std::to_wstring(mine.gif.cy)); break;
        case DoSave: DeliverImage(mine.image, true); break;
        }
        PostThreadMessageW(GetCurrentThreadId(), WM_NULL, 0, 0); // a process that only waits for this note can go now
        return 0;
    }
    case WM_TIMER: Destroy(); note = {}; back.Free(); return 0;
    }
    return Window::On(message, w, l);
}

void ShowToast(ToastKind kind, const wstring& title, const wstring& text)
{
    Note note;
    note.kind = kind;
    note.title = title;
    note.text = text;
    ShowToast(note);
}

void ShowToast(const Note& note)
{
    if (toast) toast->Destroy();
    toast.reset(new Toast());
    toastNumber++;
    toast->note = note;
    if (note.kind == ToastKind::Done && note.text.size() == 7 && note.text[0] == L'#') toast->swatch = 0xFF000000 | wcstoul(note.text.c_str() + 1, nullptr, 16);
    POINT cursor;
    GetCursorPos(&cursor);
    Screen screen = ScreenAt(Screens(), cursor);
    toast->scale = screen.scale;
    SIZE size = toast->Size();
    int margin = toast->Px(16);
    RECT place = Box(screen.work.right - size.cx - margin, screen.work.bottom - size.cy - margin, size.cx, size.cy), corner = WidgetRect();
    if (!Empty(corner) && !Empty(Clip(place, Grow(corner, margin / 2)))) // above the menu, or beside it when there is no room above
    {
        place = Shift(place, 0, corner.top - margin / 2 - place.bottom);
        if (place.top < screen.work.top) place = Shift(place, corner.left - margin / 2 - place.right, screen.work.bottom - margin - place.bottom);
    }
    toast->Open(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP,
        place, L"Snipt note");
    SetWindowDisplayAffinity(toast->hwnd, WDA_EXCLUDEFROMCAPTURE); // so it never shows up in the next capture
    toast->Render();
    ShowWindow(toast->hwnd, SW_SHOWNOACTIVATE);
    UpdateWindow(toast->hwnd);
    toast->LeaveAfter(note.restart ? 12000 : note.gif.cx > 0 || !note.link.empty() ? 8000 : note.kind == ToastKind::Problem ? 5000 : note.image ? 4000 : 3200);
}

bool UpdateToast(const wstring& text)
{
    if (!ToastIsOpen()) return false;
    toast->note.text = text;
    toast->Render();
    toast->Dirty();
    return true;
}

bool ToastIsOpen() { return toast && toast->hwnd; }
void CloseToast() { if (ToastIsOpen()) toast->Destroy(); }

// ---------------------------------------------------------------- outline

void Outline::Around(RECT area, float scale)
{
    int t = std::max(2, (int)(2 * scale));
    RECT outer = Grow(area, t);
    Open(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, WS_POPUP, outer, L"Snipt frame");
    HRGN ring = CreateRectRgn(0, 0, W(outer), H(outer)), hole = CreateRectRgn(t, t, W(outer) - t, H(outer) - t);
    CombineRgn(ring, ring, hole, RGN_DIFF);
    DeleteObject(hole);
    SetWindowRgn(hwnd, ring, FALSE);
    SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}

LRESULT Outline::On(UINT message, WPARAM w, LPARAM l)
{
    if (message != WM_PAINT) return Window::On(message, w, l);
    PAINTSTRUCT paint;
    HDC dc = BeginPaint(hwnd, &paint);
    const Argb accent = Accent();
    HBRUSH brush = CreateSolidBrush(RGB(accent >> 16 & 255, accent >> 8 & 255, accent & 255));
    FillRect(dc, &paint.rcPaint, brush);
    DeleteObject(brush);
    EndPaint(hwnd, &paint);
    return 0;
}

// ---------------------------------------------------------------- pins

static std::list<std::unique_ptr<Pin>> pins;

void Pin::Place(POINT anchor, float next)
{
    // Zoom around the pointer, so the spot under it stays put.
    RECT r;
    GetWindowRect(hwnd, &r);
    float fx = (anchor.x - r.left) / (float)W(r), fy = (anchor.y - r.top) / (float)H(r);
    zoom = next;
    int w = std::max(24, (int)roundf(image->w * zoom)) + 2, h = std::max(24, (int)roundf(image->h * zoom)) + 2;
    SetWindowPos(hwnd, nullptr, (int)(anchor.x - fx * w), (int)(anchor.y - fy * h), w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    Dirty();
}

void Pin::Fade(int percent)
{
    opacity = std::clamp(percent, 20, 100);
    SetLayeredWindowAttributes(hwnd, 0, (BYTE)(opacity * 255 / 100), LWA_ALPHA);
}

LRESULT Pin::On(UINT message, WPARAM w, LPARAM l)
{
    enum { MenuCopy = 1, MenuSave, MenuClose, MenuFade = 100 };
    auto act = [&](int id)
    {
        if (id == MenuCopy) DeliverImage(image, false);
        if (id == MenuSave) DeliverImage(image, true);
        if (id == MenuClose) DestroyWindow(hwnd);
        if (id >= MenuFade) Fade(id - MenuFade);
    };
    switch (message)
    {
    case WM_PAINT:
    {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        RECT r;
        GetClientRect(hwnd, &r);
        BITMAPINFO info = {};
        info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
        info.bmiHeader.biWidth = image->w;
        info.bmiHeader.biHeight = -image->h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        SetStretchBltMode(dc, zoom < 1 ? HALFTONE : COLORONCOLOR);
        SetBrushOrgEx(dc, 0, 0, nullptr);
        StretchDIBits(dc, 1, 1, W(r) - 2, H(r) - 2, 0, 0, image->w, image->h, image->px.get(), &info, DIB_RGB_COLORS, SRCCOPY);
        FrameRect(dc, &r, (HBRUSH)GetStockObject(BLACK_BRUSH));
        EndPaint(hwnd, &paint);
        return 0;
    }
    case WM_ERASEBKGND: return 1;
    case WM_NCHITTEST: return HTCAPTION; // drag it by any part
    case WM_NCLBUTTONDBLCLK: DestroyWindow(hwnd); return 0;
    case WM_NCRBUTTONUP:
    {
        HMENU menu = CreatePopupMenu(), fade = CreatePopupMenu();
        for (int percent : { 100, 75, 50, 25 })
            AppendMenuW(fade, MF_STRING | (percent == opacity ? MF_CHECKED : 0), MenuFade + percent, (std::to_wstring(percent) + L"%").c_str());
        AppendMenuW(menu, MF_STRING, MenuCopy, (wstring(L(S::Copy)) + L"\tCtrl+C").c_str());
        AppendMenuW(menu, MF_STRING, MenuSave, (wstring(L(S::Save)) + L"\tCtrl+S").c_str());
        AppendMenuW(menu, MF_POPUP, (UINT_PTR)fade, L(S::Opacity));
        AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
        AppendMenuW(menu, MF_STRING, MenuClose, (wstring(L(S::Close)) + L"\tEsc").c_str());
        SetForegroundWindow(hwnd);
        int id = TrackPopupMenu(menu, TPM_RETURNCMD | (settings.arabic ? TPM_LAYOUTRTL : 0), GET_X_LPARAM(l), GET_Y_LPARAM(l), 0, hwnd, nullptr);
        DestroyMenu(menu);
        act(id);
        return 0;
    }
    case WM_MOUSEWHEEL:
    {
        int notches = GET_WHEEL_DELTA_WPARAM(w) / WHEEL_DELTA;
        if (GetKeyState(VK_CONTROL) < 0) Fade(opacity + notches * 10);
        else Place({ GET_X_LPARAM(l), GET_Y_LPARAM(l) }, std::clamp(zoom * powf(1.1f, (float)notches), 0.1f, 8.f));
        return 0;
    }
    case WM_KEYDOWN:
        if (w == VK_ESCAPE) act(MenuClose);
        else if (GetKeyState(VK_CONTROL) < 0 && w == 'C') act(MenuCopy);
        else if (GetKeyState(VK_CONTROL) < 0 && w == 'S') act(MenuSave);
        return 0;
    case WM_NCDESTROY:
    {
        LRESULT result = Window::On(message, w, l);
        hwnd = nullptr;
        PostMessageW(mainWindow, WM_SNIPT, (WPARAM)Command::None, 0); // wakes the main loop to forget closed pins
        return result;
    }
    }
    return Window::On(message, w, l);
}

void SweepPins()
{
    pins.remove_if([](const std::unique_ptr<Pin>& p) { return !p->hwnd; });
}

void OpenPin(ImageRef image, POINT at)
{
    if (!image) return;
    if (image->alpha) // a pin is an opaque rectangle, so rounded corners become white
    {
        auto solid = std::make_shared<Image>(image->w, image->h);
        for (size_t i = 0, n = (size_t)image->w * image->h; i < n; i++)
        {
            Argb p = image->px[i], a = p >> 24;
            auto mix = [&](int shift) { return ((((p >> shift) & 255) * a + 255 * (255 - a)) / 255) << shift; };
            solid->px[i] = 0xFF000000 | mix(16) | mix(8) | mix(0);
        }
        image = solid;
    }
    pins.emplace_back(new Pin());
    Pin& pin = *pins.back();
    pin.image = image;
    RECT r = Box(at.x - 1, at.y - 1, image->w + 2, image->h + 2);
    Screen screen = ScreenAt(Screens(), { (r.left + r.right) / 2, (r.top + r.bottom) / 2 });
    if (H(r) > H(screen.work)) // a long page starts zoomed to fit
    {
        pin.zoom = (H(screen.work) - 40.f) / image->h;
        r = Box(screen.work.left + 20, screen.work.top + 20, (int)(image->w * pin.zoom) + 2, (int)(image->h * pin.zoom) + 2);
    }
    pin.Open(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, WS_POPUP, r, L"Snipt pin");
    pin.Fade(100);
    ShowWindow(pin.hwnd, SW_SHOWNOACTIVATE);
}
