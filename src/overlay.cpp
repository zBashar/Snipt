#include "overlay.h"
#include <imm.h>
#if defined(_M_X64) || defined(_M_IX86)
#include <emmintrin.h>
#endif

static const Argb swatches[] = { kOrangeInk, 0xFF2F6FED, 0xFF2E9E5B, 0xFFFFD400, 0xFF0D0D0D, 0xFFFFFFFF };
static const int swatchCount = ARRAYSIZE(swatches);

// ---------------------------------------------------------------- opening

void Overlay::Load(ImageRef image, const std::vector<Screen>& allScreens, const std::vector<GrabbableWindow>& allWindows, POINT cursor)
{
    shot = image;
    area = VirtualBounds(allScreens);
    screens = allScreens;
    windows = allWindows;
    for (Screen& s : screens) { s.bounds = Shift(s.bounds, -area.left, -area.top); s.work = Shift(s.work, -area.left, -area.top); }
    for (GrabbableWindow& g : windows) g.bounds = Clip(Shift(g.bounds, -area.left, -area.top), Box(0, 0, image->w, image->h));
    back.Create(image->w, image->h);
    limit = Box(0, 0, image->w, image->h);
    look = { settings.backdrop, settings.backdropRoom, settings.backdropShadow, settings.backdropRound };
    mouse = { cursor.x - area.left, cursor.y - area.top };
    Ask(mouse);
    HoverAt(mouse);
}

void Overlay::LoadPicture(ImageRef behind, const std::vector<Screen>& allScreens, RECT where, int itsCorners, POINT cursor)
{
    Load(behind, allScreens, {}, cursor);
    picture = true;
    selection = limit = Shift(where, -area.left, -area.top);
    corners = limitCorners = itsCorners;
    stage = Stage::Ready;
    copiedPrint = Fingerprint(); // it is in the history already; only a change is worth copying
    LayoutBar();
}

void Overlay::Show()
{
    Open(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, WS_POPUP, area, L"Snipt capture");
    Cloak(hwnd);
    ShowWindow(hwnd, SW_SHOWNA);
    UpdateWindow(hwnd);
    Uncloak(hwnd);
    TakeForeground(hwnd);
    if (picture) return;
    finder.reset(new PartFinder(hwnd));
    Ask(mouse);
}

const Screen& Overlay::ScreenOf(POINT p) const
{
    const Screen* best = &screens[0];
    LONG nearest = LONG_MAX;
    for (const Screen& s : screens)
    {
        LONG dx = std::max({ s.bounds.left - p.x, 0L, p.x - s.bounds.right + 1 }), dy = std::max({ s.bounds.top - p.y, 0L, p.y - s.bounds.bottom + 1 });
        if (dx + dy < nearest) { nearest = dx + dy; best = &s; }
    }
    return *best;
}

int Overlay::WindowAt(POINT p) const
{
    for (size_t i = 0; i < windows.size(); i++)
        if (Has(windows[i].bounds, p)) return (int)i;
    return -1;
}

void Overlay::Ask(POINT p)
{
    const int at = WindowAt(p);
    if (at < 0 || !windows[at].hwnd || mode == Mode::PickColour) return;
    const HWND window = windows[at].hwnd;
    if (std::find(asked.begin(), asked.end(), window) == asked.end())
    {
        asked.push_back(window);
        Learn(ChildWindows(window), { area.left, area.top });
    }
    LookForFrames(p);
    if (finder) finder->Look(window, Shift(windows[at].bounds, area.left, area.top), { p.x + area.left, p.y + area.top });
}

// Design programs keep their canvas in a panel, and video programs their preview. Looks inside the one under the pointer, once.
bool Overlay::LookForFrames(POINT p)
{
    const int at = WindowAt(p);
    if (at < 0 || windows[at].canvas == Canvas::None) return false;
    const bool video = windows[at].canvas == Canvas::Preview;
    auto pixels = [](const RECT& r) { return (int64_t)W(r) * H(r); };
    RECT pane = windows[at].bounds;
    bool panels = false;
    for (const Part& part : known)
    {
        if (part.window != windows[at].hwnd || !part.panel || W(part.r) < Px(200) || H(part.r) < Px(150)) continue;
        panels = true;
        if (Has(part.r, p) && pixels(part.r) < pixels(pane)) pane = part.r;
    }
    const RECT whole = windows[at].bounds;
    if (panels)
    {
        // Some programs take a moment to say what their panels are. What was found without knowing them was a guess.
        if (auto early = std::find_if(searched.begin(), searched.end(), [&](const RECT& r) { return EqualRect(&r, &whole); }); early != searched.end())
        {
            searched.erase(early);
            for (Part& part : known) if (part.window == windows[at].hwnd && part.panel) part.frame = false;
            known.erase(std::remove_if(known.begin(), known.end(), [&](const Part& part) { return part.window == windows[at].hwnd && part.frame; }), known.end());
        }
        if (EqualRect(&pane, &whole)) return false; // between the panels
    }
    if (video ? pixels(pane) * 25 < pixels(windows[at].bounds) : W(pane) * 3 < W(windows[at].bounds)) return false; // a panel at the side, with swatches or thumbnails
    if (std::any_of(searched.begin(), searched.end(), [&](const RECT& r) { return EqualRect(&r, &pane); })) return false;
    searched.push_back(pane);
    std::vector<Part> found;
    for (const RECT& r : Frames(*shot, pane))
        if (!video || (pixels(r) * 8 >= pixels(pane) && W(r) <= 3 * H(r) && H(r) <= 3 * W(r))) // not the clips on a timeline
            found.push_back({ windows[at].hwnd, r, false, false, true });
    return Learn(found);
}

bool Overlay::Learn(std::vector<Part> parts, POINT origin)
{
    bool news = false;
    for (Part& part : parts)
    {
        part.r = Shift(part.r, -origin.x, -origin.y);
        for (const GrabbableWindow& g : windows) if (g.hwnd == part.window) part.r = Clip(part.r, g.bounds);
        if (Empty(part.r)) continue;
        auto same = std::find_if(known.begin(), known.end(), [&](const Part& k) { return k.window == part.window && EqualRect(&k.r, &part.r); });
        if (same == known.end()) { known.push_back(part); news = true; continue; }
        news |= (part.panel && !same->panel) || (part.scrolls && !same->scrolls) || (part.frame && !same->frame);
        same->panel |= part.panel;
        same->scrolls |= part.scrolls;
        same->frame |= part.frame;
    }
    return news;
}

static bool Near(const RECT& a, const RECT& b, int slack)
{
    return abs(a.left - b.left) <= slack && abs(a.top - b.top) <= slack && abs(a.right - b.right) <= slack && abs(a.bottom - b.bottom) <= slack;
}

// Points at the panel under the pointer, or at the whole window when that is its title bar. The wheel reaches everything else.
void Overlay::HoverAt(POINT p)
{
    scale = ScreenOf(p).scale;
    hovered = {};
    hoveredCorners = 0;
    levels.clear();
    if (picture) { hovered = limit; hoveredCorners = limitCorners; return; }
    if (mode == Mode::PickColour) return;
    levels.push_back(ScreenOf(p).bounds);
    const int at = WindowAt(p);
    RECT best = levels[0];
    if (at >= 0)
    {
        const GrabbableWindow& g = windows[at];
        const bool titleBar = p.y < g.bounds.top + g.caption;
        levels.push_back(best = g.bounds);
        std::vector<Part> here;
        for (const Part& part : known) if (g.hwnd && part.window == g.hwnd && Has(part.r, p)) here.push_back(part);
        auto pixels = [](const Part& part) { return (int64_t)W(part.r) * H(part.r); };
        std::stable_sort(here.begin(), here.end(), [&](const Part& a, const Part& b) { return pixels(a) > pixels(b); });
        bool framed = false; // the artboard rather than a picture on it
        for (const Part& part : here)
        {
            if (!Near(part.r, levels.back(), levels.size() == 2 ? Px(8) : 3)) levels.push_back(part.r); // else it is the same thing again
            if (titleBar) continue;
            // Web pages do not say what is a panel. A column from top to bottom along one side is one.
            const bool side = H(part.r) * 10 >= H(best) * 9 && W(part.r) >= Px(160) && (abs(part.r.left - best.left) <= 3 || abs(part.r.right - best.right) <= 3);
            if (part.frame && !part.panel && mode != Mode::LongPage)
            {
                if (!framed) best = levels.back();
                framed = true;
                continue;
            }
            framed = framed && !part.panel;
            if (mode == Mode::LongPage ? part.scrolls : side || (part.panel && W(part.r) >= Px(120) && H(part.r) >= Px(40))) best = levels.back();
        }
    }
    if (heldIn != at || !Has(held, p)) held = {};
    hovered = Empty(held) ? best : held;
    if (at < 0 || !windows[at].rounded) return;
    const RECT& w = windows[at].bounds;
    auto meets = [](LONG a, LONG b) { return abs(a - b) <= 2; }; // some windows have a line around them
    const bool left = meets(hovered.left, w.left), right = meets(hovered.right, w.right), top = meets(hovered.top, w.top), bottom = meets(hovered.bottom, w.bottom);
    hoveredCorners = (left && top ? TopLeft : 0) | (right && top ? TopRight : 0) | (left && bottom ? BottomLeft : 0) | (right && bottom ? BottomRight : 0);
}

// ---------------------------------------------------------------- repainting only what changed

void Overlay::Change(const std::function<void()>& change)
{
    RECT before = Lit();
    const bool waited = stage == Stage::Hover;
    Touch();
    change();
    LayoutBar();
    Touch();
    RECT after = Lit();
    if (waited != (stage == Stage::Hover) && onWaiting) onWaiting(!waited);
    if (stage == Stage::Ready && Fingerprint() != copiedPrint)
    {
        if (copied) { DirtyArea(BadgeBox()); copied = false; }
        if (hwnd) SetTimer(hwnd, 3, copiedPrint ? 300 : 20, nullptr); // at once the first time, then whenever a change has settled
    }
    if (hwnd && !EqualRect(&before, &after))
    {
        HRGN a = CreateRectRgnIndirect(&before), b = CreateRectRgnIndirect(&after);
        CombineRgn(a, a, b, RGN_XOR);
        InvalidateRgn(hwnd, a, FALSE);
        DeleteObject(a);
        DeleteObject(b);
    }
}

void Overlay::Touch()
{
    if (!hwnd) return;
    RECT lit = Framed();
    int out = Px(16), in = Px(8);
    if (!Empty(lit))
    {
        RECT outer = Grow(lit, out);
        DirtyArea({ outer.left, outer.top, outer.right, lit.top + in });
        DirtyArea({ outer.left, lit.bottom - in, outer.right, outer.bottom });
        DirtyArea({ outer.left, outer.top, lit.left + in, outer.bottom });
        DirtyArea({ lit.right - in, outer.top, outer.right, outer.bottom });
        DirtyArea(BadgeBox());
    }
    if (stage == Stage::Hover)
    {
        DirtyArea(Box(0, mouse.y, back.w, 1));
        DirtyArea(Box(mouse.x, 0, 1, back.h));
    }
    if (LoupeShown()) DirtyArea(LoupeBox());
    if (hint) DirtyArea(HintBox());
    for (const RECT& g : groups) DirtyArea(g);
    if (tip >= 0) DirtyArea(TipBox());
    if (selected >= 0) DirtyArea(Grow(ShapeBounds(shapes[selected]), Px(8)));
    if (editing >= 0) DirtyArea(Grow(ShapeBounds(shapes[editing]), Px(4)));
    if (grab == DrawNew && !shapes.empty()) DirtyArea(Grow(ShapeBounds(shapes.back()), Px(4)));
}

// ---------------------------------------------------------------- pointer

int Overlay::ItemAt(POINT p) const
{
    for (size_t i = 0; i < items.size(); i++)
        if (Has(items[i].r, p)) return (int)i;
    return -1;
}

int Overlay::EdgesAt(POINT p) const
{
    int reach = Px(7);
    if (stage != Stage::Ready || framing || !Has(Grow(selection, reach), p)) return 0;
    int e = 0;
    if (abs(p.x - selection.left) <= reach) e |= 1;
    else if (abs(p.x - selection.right) <= reach) e |= 4;
    if (abs(p.y - selection.top) <= reach) e |= 2;
    else if (abs(p.y - selection.bottom) <= reach) e |= 8;
    return e;
}

void Overlay::Down(POINT p)
{
    int item = ItemAt(p);
    if (item >= 0)
    {
        Change([&] { grab = Press; pressed = item; });
        return;
    }
    if (editing >= 0) // a click elsewhere finishes the text and does nothing more
    {
        Change([&] { EndText(); });
        return;
    }
    if (framing) return; // the finished picture is only to look at
    from = p;
    moved = saved = false;
    if (stage == Stage::Hover) { grab = NewArea; return; }

    if (int e = EdgesAt(p))
    {
        Change([&] { grab = Edge; edges = e; fromSelection = selection; mouse = p; });
        return;
    }
    Pt at = { (float)p.x, (float)p.y };
    if (tool == Tool::Select)
    {
        if (selected >= 0)
        {
            auto handles = ShapeHandles(shapes[selected]);
            for (size_t i = 0; i < handles.size(); i++)
                if (fabsf(handles[i].x - at.x) <= Px(8) && fabsf(handles[i].y - at.y) <= Px(8))
                {
                    grab = Handle;
                    handle = (int)i;
                    fromShape = shapes[selected];
                    return;
                }
        }
        for (int i = (int)shapes.size() - 1; i >= 0; i--)
            if (ShapeHit(shapes[i], at, 5 * scale))
            {
                Change([&] { selected = i; });
                grab = MoveShape;
                fromShape = shapes[i];
                return;
            }
        Change([&] { selected = -1; });
        if (Has(selection, p)) { grab = MoveArea; fromSelection = selection; }
        else if (shapes.empty() && Has(limit, p)) grab = NewArea; // drawing is never thrown away by a stray click
        return;
    }
    if (!Has(selection, p)) return;
    if (tool == Tool::Text)
    {
        for (int i = (int)shapes.size() - 1; i >= 0; i--)
            if (shapes[i].kind == Tool::Text && ShapeHit(shapes[i], at, 0)) { Change([&] { EditText(i); }); return; }
        Change([&] { StartText(p); });
        return;
    }
    Checkpoint();
    Change([&]
    {
        Shape s;
        s.kind = tool;
        s.colour = swatches[ColourIndex()];
        s.size = SizeOf(tool);
        s.points.push_back(at);
        if (tool == Tool::Number)
        {
            s.number = 1;
            for (const Shape& other : shapes) if (other.kind == Tool::Number) s.number = std::max(s.number, other.number + 1);
        }
        else s.points.push_back(at);
        if (tool == Tool::Blur) s.number = (int)GetTickCount();
        shapes.push_back(s);
        grab = DrawNew;
    });
}

static RECT Normal(POINT a, POINT b)
{
    return RECT{ std::min(a.x, b.x), std::min(a.y, b.y), std::max(a.x, b.x), std::max(a.y, b.y) };
}

void Overlay::Drag(POINT p, bool shift)
{
    RECT all = Box(0, 0, shot->w, shot->h);
    p.x = std::clamp(p.x, all.left, all.right);
    p.y = std::clamp(p.y, all.top, all.bottom);
    if (abs(p.x - from.x) > 3 || abs(p.y - from.y) > 3) moved = true;
    Pt at = { (float)p.x, (float)p.y };

    switch (grab)
    {
    case None:
    case Press:
    {
        if (stage == Stage::Hover) { Ask(p); Change([&] { mouse = p; HoverAt(p); }); return; }
        int item = stage == Stage::Ready ? ItemAt(p) : -1;
        mouse = p;
        if (item == hot) return;
        bool instant = tip >= 0 || GetTickCount64() - tipHidden < 300; // moving along the bar shows each name at once
        Change([&]
        {
            if (tip >= 0) tipHidden = GetTickCount64();
            hot = item;
            tip = instant && item >= 0 ? item : -1;
        });
        if (hwnd && item >= 0 && !instant) SetTimer(hwnd, 1, 400, nullptr);
        return;
    }
    case NewArea:
        if (!moved) return;
        Change([&]
        {
            stage = Stage::Drag;
            if (hwnd && (GetAsyncKeyState(VK_SPACE) & 0x8000)) // holding Space slides the whole area
            {
                from.x += p.x - mouse.x;
                from.y += p.y - mouse.y;
            }
            POINT to = p;
            if (shift)
            {
                LONG side = std::max(abs(p.x - from.x), abs(p.y - from.y));
                to = { from.x + (p.x < from.x ? -side : side), from.y + (p.y < from.y ? -side : side) };
            }
            mouse = p;
            selection = Clip(Normal(from, to), limit);
            corners = 0;
        });
        return;
    case MoveArea:
        if (!moved) return;
        Change([&]
        {
            int dx = std::clamp(p.x - from.x, limit.left - fromSelection.left, limit.right - fromSelection.right);
            int dy = std::clamp(p.y - from.y, limit.top - fromSelection.top, limit.bottom - fromSelection.bottom);
            selection = Shift(fromSelection, dx, dy);
            corners = 0;
            mouse = p;
        });
        return;
    case Edge:
        Change([&]
        {
            RECT r = fromSelection;
            int dx = p.x - from.x, dy = p.y - from.y;
            if (edges & 1) r.left += dx;
            if (edges & 4) r.right += dx;
            if (edges & 2) r.top += dy;
            if (edges & 8) r.bottom += dy;
            r = Clip(Normal({ r.left, r.top }, { r.right, r.bottom }), limit);
            if (W(r) > 0 && H(r) > 0) selection = r;
            corners = 0;
            mouse = p;
        });
        return;
    case DrawNew:
        Change([&]
        {
            Shape& s = shapes.back();
            if (s.kind == Tool::Number) s.points[0] = at;
            else if (s.kind == Tool::Pen || s.kind == Tool::Highlighter)
            {
                if (s.kind == Tool::Highlighter && shift) { s.points.resize(1); at.y = s.points[0].y; }
                Pt last = s.points.back();
                if (fabsf(last.x - at.x) + fabsf(last.y - at.y) >= 2) s.points.push_back(at);
            }
            else
            {
                Pt a = s.points[0];
                if (shift && (s.kind == Tool::Arrow || s.kind == Tool::Line)) // snap to 45 degrees
                {
                    float angle = roundf(atan2f(at.y - a.y, at.x - a.x) / 0.785398f) * 0.785398f;
                    float length = hypotf(at.x - a.x, at.y - a.y);
                    at = { a.x + cosf(angle) * length, a.y + sinf(angle) * length };
                }
                else if (shift)
                {
                    float side = std::max(fabsf(at.x - a.x), fabsf(at.y - a.y));
                    at = { a.x + (at.x < a.x ? -side : side), a.y + (at.y < a.y ? -side : side) };
                }
                s.points[1] = at;
            }
        });
        return;
    case MoveShape:
    case Handle:
        if (!moved) return;
        if (!saved) { Checkpoint(); saved = true; }
        Change([&]
        {
            Shape s = fromShape;
            if (grab == Handle) MoveHandle(s, handle, at);
            else for (Pt& point : s.points) { point.x += p.x - from.x; point.y += p.y - from.y; }
            shapes[selected] = s;
        });
        return;
    }
}

void Overlay::Up(POINT p, bool ctrl)
{
    Grab was = grab;
    grab = None;
    if (was == Press)
    {
        int item = pressed;
        Change([&] { pressed = -1; });
        if (item >= 0 && ItemAt(p) == item) Choose(items[item].id);
        return;
    }
    if (mode == Mode::PickColour && was == NewArea) { mouse = p; Complete(Finish::Colour); return; }
    if (was == NewArea)
    {
        if (!moved || W(selection) < 2 || H(selection) < 2) // a click takes the window under the pointer
        {
            if (stage == Stage::Ready) return;
            mouse = p;
            TakeHovered();
        }
        Selected(ctrl);
        return;
    }
    if (was == DrawNew)
    {
        const Shape& s = shapes.back();
        RECT extent = {};
        if (s.points.size() > 1) extent = Normal({ (LONG)s.points[0].x, (LONG)s.points[0].y }, { (LONG)s.points.back().x, (LONG)s.points.back().y });
        bool tooSmall = s.kind != Tool::Number && s.points.size() <= 2 && W(extent) < 3 && H(extent) < 3;
        Change([&] { if (tooSmall) { shapes.pop_back(); past.pop_back(); } });
        return;
    }
    if (was == Edge || was == MoveArea) Change([] {});
}

uint64_t Overlay::Fingerprint() const
{
    uint64_t hash = 1469598103934665603ull;
    auto add = [&](uint64_t v) { hash = (hash ^ v) * 1099511628211ull; };
    auto real = [&](float v) { uint32_t bits; memcpy(&bits, &v, 4); add(bits); };
    for (LONG v : { selection.left, selection.top, selection.right, selection.bottom }) add((uint64_t)v);
    if (mounted) for (int v : { look.style, look.room, (int)look.shadow, (int)look.round }) add((uint64_t)v + 7);
    for (const Shape& s : shapes)
    {
        add((uint64_t)s.kind); add(s.colour); add((uint64_t)s.number); real(s.size);
        for (Pt p : s.points) { real(p.x); real(p.y); }
        for (wchar_t c : s.text) add(c);
    }
    return hash;
}

ImageRef Overlay::Result() const
{
    const float zoom = ScreenOf({ selection.left, selection.top }).scale; // not the toolbar's, which shrinks to fit
    const ImageRef image = Flatten(*shot, selection, shapes, corners ? 8 * zoom : 0, corners);
    if (!image || !mounted) return image;
    const ImageRef plain = look.style == kBackdrops && !shapes.empty() ? Crop(*shot, selection) : nullptr;
    return Mount(*image, look, zoom, plain.get());
}

// Whatever is selected is on the clipboard without anyone asking. Markup and resizing update it, a moment after they stop.
void Overlay::Autocopy()
{
    if (hwnd) KillTimer(hwnd, 3);
    if (stage != Stage::Ready || finished || !onCopy || copied) return;
    if (grab != None || editing >= 0) { if (hwnd) SetTimer(hwnd, 3, 300, nullptr); return; } // still busy
    const uint64_t print = Fingerprint();
    if (!onCopy(Result())) return;
    copiedPrint = print;
    Change([&] { copied = true; });
}

void Overlay::TakeHovered()
{
    Change([&] { if (!Has(hovered, mouse)) HoverAt(mouse); selection = hovered; corners = hoveredCorners; stage = Stage::Drag; });
}

void Overlay::SetMode(Mode next)
{
    Change([&] { mode = next; hint = true; held = {}; Ask(mouse); HoverAt(mouse); });
    if (hwnd) InvalidateRect(hwnd, nullptr, FALSE); // picking a colour lifts the dimming everywhere
}

void Overlay::TakeScreen()
{
    if (mode == Mode::PickColour) mode = Mode::Area;
    Change([&] { selection = ScreenOf(mouse).bounds; corners = 0; stage = Stage::Drag; });
    Selected(false);
}

void Overlay::Selected(bool ctrl)
{
    if (mode == Mode::CopyText) return Complete(Finish::Text);
    if (mode == Mode::LongPage) return Complete(Finish::LongPage);
    if (mode == Mode::Video) return Complete(Finish::Video);
    if (picture) return Change([&] { stage = Stage::Ready; });
    if (settings.copyRightAway != (ctrl || flipped)) return Complete(Finish::Copy); // Ctrl does the opposite of the setting
    Change([&] { stage = Stage::Ready; hint = false; });
}

// A tap is enough, before or during the drag, so nobody has to hold a key and the mouse button at the same time.
void Overlay::FlipTools()
{
    if (stage != Stage::Ready && (mode == Mode::Area)) Change([&] { flipped = !flipped; });
}

wstring Overlay::BadgeWord() const
{
    if (stage == Stage::Ready) return looking ? wstring(L(S::LookingForPrivate)) : !said.empty() ? said : copied ? L(S::Copied) : L"";
    return flipped && mode == Mode::Area ? L(settings.copyRightAway ? S::WithTools : S::CopyNow) : L"";
}

void Overlay::DoubleClick(POINT p)
{
    if (stage != Stage::Ready || ItemAt(p) >= 0) return Down(p);
    if (tool == Tool::Select || tool == Tool::Text)
        for (int i = (int)shapes.size() - 1; i >= 0; i--)
            if (shapes[i].kind == Tool::Text && ShapeHit(shapes[i], { (float)p.x, (float)p.y }, 0)) { Change([&] { EditText(i); }); return; }
    if (tool == Tool::Select && Has(Framed(), p)) Complete(Finish::Copy);
    else Down(p);
}

void Overlay::RightClick()
{
    if (grab != None) return;
    if (editing >= 0) { Change([&] { EndText(); }); return; }
    if (stage == Stage::Hover) return Complete(Finish::Cancel);
    if (framing) return ToggleBackdrop();
    if (tool != Tool::Select) return PickTool(Tool::Select);
    if (shapes.empty() && picture) return Complete(Finish::Cancel);
    if (shapes.empty()) Change([&] { stage = Stage::Hover; selected = -1; hot = tip = -1; HoverAt(mouse); });
}

void Overlay::Wheel(int notches)
{
    if (framing) return SetLook([&] { look.room = std::clamp(look.room + (notches > 0 ? 1 : -1), 0, 2); });
    if (stage == Stage::Ready && OptionsShown()) SetSize(std::clamp(size + (notches > 0 ? 1 : -1), 0, 2));
    if (!Waiting() || levels.size() < 2) return;
    int at = 0;
    for (size_t i = 0; i < levels.size(); i++) if (Near(levels[i], hovered, 3)) at = (int)i;
    at = std::clamp(at - notches, 0, (int)levels.size() - 1); // up for bigger
    Change([&] { held = levels[at]; heldIn = WindowAt(mouse); HoverAt(mouse); });
}

// ---------------------------------------------------------------- keyboard

bool Overlay::KeyDown(UINT vk, bool ctrl, bool shift)
{
    if (editing >= 0)
    {
        wstring& text = shapes[editing].text;
        bool command = ctrl && (vk == 'C' || vk == 'S' || vk == 'P');
        if (vk == VK_ESCAPE || command) Change([&] { EndText(); });
        else if (vk == VK_LEFT || vk == VK_RIGHT)
        {
            bool forward = (vk == VK_RIGHT) != ReadsRightToLeft(text);
            Change([&] { if (forward) caret = std::min(caret + 1, text.size()); else if (caret) caret--; caretOn = true; });
        }
        else if (vk == VK_HOME) Change([&] { caret = 0; });
        else if (vk == VK_END) Change([&] { caret = text.size(); });
        else if (vk == VK_DELETE && caret < text.size()) Change([&] { text.erase(caret, 1); });
        if (!command) return true;
    }
    if (vk == VK_ESCAPE) { Complete(Finish::Cancel); return true; }

    int step = shift ? 10 : 1, dx = vk == VK_RIGHT ? step : vk == VK_LEFT ? -step : 0, dy = vk == VK_DOWN ? step : vk == VK_UP ? -step : 0;
    if (stage != Stage::Ready)
    {
        if (dx || dy) SetCursorPos(area.left + mouse.x + dx, area.top + mouse.y + dy);
        else if (vk >= '1' && vk <= '8' && Waiting() && onKey) // the same order as in the menu
        {
            const Command order[] = { Command::Area, Command::FullScreen, Command::LongPage, Command::CopyText, Command::PickColour, Command::SameArea, Command::Video, Command::History };
            onKey(order[vk - '1']);
        }
        else if (vk == 'C' || (vk == VK_RETURN && mode == Mode::PickColour)) Complete(Finish::Colour);
        else if (vk == VK_RETURN)
        {
            TakeHovered();
            Selected(false);
        }
        return true;
    }
    if ((dx || dy) && framing) return true;
    if (dx || dy)
    {
        const RECT all = limit;
        if (selected >= 0)
        {
            Checkpoint();
            Change([&] { for (Pt& p : shapes[selected].points) { p.x += dx; p.y += dy; } });
        }
        else Change([&]
        {
            RECT r = selection;
            if (ctrl) { r.right = std::clamp(r.right + dx, r.left + 1, all.right); r.bottom = std::clamp(r.bottom + dy, r.top + 1, all.bottom); }
            else r = Shift(r, std::clamp((LONG)dx, all.left - r.left, all.right - r.right), std::clamp((LONG)dy, all.top - r.top, all.bottom - r.bottom));
            selection = r;
            corners = 0;
        });
        return true;
    }
    if (ctrl)
    {
        switch (vk)
        {
        case 'C': Choose(ActCopy); break;
        case 'S': Choose(ActSave); break;
        case 'P': Choose(ActPin); break;
        case 'T': Choose(ActText); break;
        case 'L': if (!picture) Choose(ActLongPage); break;
        case 'Z': Choose(shift ? ActRedo : ActUndo); break;
        case 'Y': Choose(ActRedo); break;
        case 'A':
            if (framing) break;
            if (picture) Change([&] { selection = limit; corners = limitCorners; });
            else Change([&] { selection = ScreenOf({ (selection.left + selection.right) / 2, (selection.top + selection.bottom) / 2 }).bounds; corners = 0; }); break;
        default: return false;
        }
        return true;
    }
    switch (vk)
    {
    case VK_RETURN: Choose(ActCopy); return true;
    case VK_DELETE:
    case VK_BACK:
        if (selected >= 0)
        {
            Checkpoint();
            Change([&] { int gone = selected; selected = -1; DirtyArea(Grow(ShapeBounds(shapes[gone]), Px(8))); shapes.erase(shapes.begin() + gone); });
        }
        return true;
    case 'V': PickTool(Tool::Select); return true;
    case 'A': PickTool(Tool::Arrow); return true;
    case 'L': PickTool(Tool::Line); return true;
    case 'R': PickTool(Tool::Rectangle); return true;
    case 'O': PickTool(Tool::Ellipse); return true;
    case 'P': PickTool(Tool::Pen); return true;
    case 'H': PickTool(Tool::Highlighter); return true;
    case 'T': PickTool(Tool::Text); return true;
    case 'N': PickTool(Tool::Number); return true;
    case 'B': PickTool(Tool::Blur); return true;
    case 'F': ToggleBackdrop(); return true;
    case 'X': AskHide(); return true;
    case VK_OEM_4: if (framing) Wheel(-1); else SetSize(std::max(0, size - 1)); return true;
    case VK_OEM_6: if (framing) Wheel(1); else SetSize(std::min(2, size + 1)); return true;
    }
    if (framing)
    {
        if (vk == 'S') Choose(ActShadow);
        else if (vk == 'C') Choose(ActRounded);
        else if (vk >= '1' && vk < '1' + (UINT)kBackdrops) Choose(StyleFirst + vk - '1');
        else return false;
        return true;
    }
    if (vk >= '1' && vk < '1' + (UINT)swatchCount) { SetColour(vk - '1'); return true; }
    return false;
}

void Overlay::Type(wchar_t c)
{
    if (editing < 0) return;
    wstring& text = shapes[editing].text;
    wstring insert;
    if (c == 8)
    {
        Change([&]
        {
            if (!caret) return;
            size_t n = caret > 1 && IS_LOW_SURROGATE(text[caret - 1]) ? 2 : 1;
            text.erase(caret - n, n);
            caret -= n;
        });
        return;
    }
    if (c == 22 && OpenClipboard(hwnd))
    {
        if (HANDLE data = GetClipboardData(CF_UNICODETEXT))
        {
            if (const wchar_t* pasted = (const wchar_t*)GlobalLock(data)) insert = pasted;
            GlobalUnlock(data);
        }
        CloseClipboard();
        insert.erase(std::remove(insert.begin(), insert.end(), L'\r'), insert.end());
        if (insert.size() > 2000) insert.resize(2000);
    }
    else if (c == 13) insert = L"\n";
    else if (c >= 32 && c != 127) insert = c;
    if (insert.empty()) return;
    Change([&] { text.insert(caret, insert); caret += insert.size(); caretOn = true; });
}

// ---------------------------------------------------------------- tools

float Overlay::SizeOf(Tool kind) const
{
    static const float strokes[] = { 2, 4, 7 }, arrows[] = { 3, 5, 8 }, markers[] = { 14, 22, 34 }, texts[] = { 16, 22, 34 }, numbers[] = { 12, 16, 24 }, blocks[] = { 8, 12, 20 };
    const float* set = kind == Tool::Arrow ? arrows : kind == Tool::Highlighter ? markers : kind == Tool::Text ? texts
        : kind == Tool::Number ? numbers : kind == Tool::Blur ? blocks : strokes;
    return roundf(set[size] * scale);
}

void Overlay::PickTool(Tool t)
{
    const bool was = framing;
    Change([&] { if (editing >= 0) EndText(); selected = -1; tool = tool == t ? Tool::Select : t; framing = false; preview = nullptr; });
    if (was && hwnd) InvalidateRect(hwnd, nullptr, FALSE);
}

void Overlay::SetColour(int index)
{
    if (selected >= 0) Checkpoint();
    Change([&]
    {
        ColourIndex() = index;
        if (selected >= 0) shapes[selected].colour = swatches[index];
        if (editing >= 0) shapes[editing].colour = swatches[index];
    });
}

void Overlay::SetSize(int index)
{
    if (index == size && selected < 0) return;
    if (selected >= 0) Checkpoint();
    Change([&]
    {
        size = index;
        int target = selected >= 0 ? selected : editing;
        if (target < 0) return;
        DirtyArea(Grow(ShapeBounds(shapes[target]), Px(8)));
        shapes[target].size = SizeOf(shapes[target].kind);
    });
}

// ---------------------------------------------------------------- the background

// The finished picture, as large as fits next to the tools. Shown where the selection is when there is room around it.
void Overlay::Compose()
{
    const ImageRef whole = Result();
    if (!whole) { framing = mounted = false; return; }
    finalSize = { whole->w, whole->h };
    const Screen& screen = ScreenOf({ (selection.left + selection.right) / 2, (selection.top + selection.bottom) / 2 });
    auto px = [&](float v) { return (int)roundf(v * screen.scale); };
    const RECT room = { screen.bounds.left + px(24), screen.bounds.top + px(56), screen.bounds.right - px(24), screen.bounds.bottom - px(146) };
    const double k = std::min({ 1.0, (double)W(room) / whole->w, (double)H(room) / whole->h });
    preview = k < 1 ? ShrinkTo(*whole, (int)(whole->w * k), (int)(whole->h * k)) : whole;
    const int x = (selection.left + selection.right - preview->w) / 2, y = (selection.top + selection.bottom - preview->h) / 2;
    shown = Box(std::clamp<int>(x, room.left, std::max<int>(room.left, room.right - preview->w)),
        std::clamp<int>(y, room.top, std::max<int>(room.top, room.bottom - preview->h)), preview->w, preview->h);
}

void Overlay::SetLook(const std::function<void()>& change)
{
    Change([&] { change(); if (framing) Compose(); else preview = nullptr; });
    if (hwnd) InvalidateRect(hwnd, nullptr, FALSE);
    if (onLook && mounted) onLook(look);
}

void Overlay::ToggleBackdrop()
{
    SetLook([&]
    {
        if (editing >= 0) EndText();
        selected = -1;
        tool = Tool::Select;
        framing = mounted = !framing; // coming back from another tool shows it again; once more takes it off
        chips[kBackdrops - 1] = nullptr; // the one that takes its colour from what is selected
    });
}

// ---------------------------------------------------------------- hiding what should not be shared

void Overlay::Say(const wstring& word)
{
    Change([&] { said = word; });
    if (hwnd) SetTimer(hwnd, 4, 2500, nullptr);
}

void Overlay::AskHide()
{
    if (!onHide || looking) return;
    Change([&]
    {
        if (editing >= 0) EndText();
        looking = true;
        said.clear();
        lookingFrom = { selection.left, selection.top };
    });
    onHide(Crop(*shot, selection), ++ticket);
}

void Overlay::Hide(const PrivateAreas& found)
{
    if (finished || found.ticket != ticket) return;
    if (found.missing) { Change([&] { looking = false; }); return Say(L(S::OcrMissing)); }
    std::vector<RECT> fresh;
    for (const RECT& area_ : found.areas)
    {
        const RECT r = Clip(Shift(area_, lookingFrom.x, lookingFrom.y), limit);
        const bool covered = std::any_of(shapes.begin(), shapes.end(), [&](const Shape& s) { const RECT both = Clip(ShapeBounds(s), r); return s.kind == Tool::Blur && EqualRect(&both, &r); });
        if (!Empty(r) && !covered) fresh.push_back(r);
    }
    if (!fresh.empty()) Checkpoint();
    Change([&]
    {
        looking = false;
        if (!fresh.empty()) selected = -1;
        for (const RECT& r : fresh)
        {
            Shape s;
            s.kind = Tool::Blur;
            s.number = (int)GetTickCount();
            s.size = std::max(SizeOf(Tool::Blur), H(r) * 0.75f); // blocks nearly as tall as the letters leave nothing of their shapes
            s.points = { { (float)r.left, (float)r.top }, { (float)r.right, (float)r.bottom } };
            shapes.push_back(s);
            DirtyArea(r);
        }
        if (framing) Compose();
    });
    if (framing && hwnd) InvalidateRect(hwnd, nullptr, FALSE);
    Say(found.areas.empty() ? wstring(L(S::NothingPrivate)) : ::Fill(S::HiddenCount, std::to_wstring(found.areas.size())));
}

void Overlay::Choose(int id)
{
    if (id >= StyleFirst && id < StyleFirst + kBackdrops) return SetLook([&] { look.style = id - StyleFirst + 1; });
    if (id >= RoomFirst && id < RoomFirst + 3) return SetLook([&] { look.room = id - RoomFirst; });
    if (id == ActShadow) return SetLook([&] { look.shadow = !look.shadow; });
    if (id == ActRounded) return SetLook([&] { look.round = !look.round; });
    if (id >= SizeFirst) return SetSize(id - SizeFirst);
    if (id >= ColourFirst && id < SizeFirst) return SetColour(id - ColourFirst);
    if (id < ActUndo) return PickTool((Tool)(id - ToolFirst));
    switch (id)
    {
    case ActUndo: Travel(past, future); break;
    case ActRedo: Travel(future, past); break;
    case ActLongPage: Complete(Finish::LongPage); break;
    case ActText: Complete(Finish::Text); break;
    case ActPin: Complete(Finish::Pin); break;
    case ActSave: Complete(Finish::Save); break;
    case ActCopy: Complete(Finish::Copy); break;
    case ActClose: Complete(Finish::Cancel); break;
    case ActBackdrop: ToggleBackdrop(); break;
    case ActHide: AskHide(); break;
    }
}

void Overlay::Checkpoint()
{
    past.push_back(shapes);
    if (past.size() > 100) past.erase(past.begin());
    future.clear();
}

void Overlay::Travel(std::vector<std::vector<Shape>>& source, std::vector<std::vector<Shape>>& target)
{
    if (source.empty()) return;
    Change([&]
    {
        selected = editing = -1;
        target.push_back(shapes);
        shapes = source.back();
        source.pop_back();
        DirtyArea(selection);
        if (framing) Compose();
    });
    if (framing && hwnd) InvalidateRect(hwnd, nullptr, FALSE);
}

void Overlay::StartText(POINT p)
{
    Checkpoint();
    Shape s;
    s.kind = Tool::Text;
    s.colour = swatches[colour];
    s.size = SizeOf(Tool::Text);
    s.points.push_back({ (float)p.x, (float)p.y });
    s.roomRight = (float)(selection.right - p.x - Px(8));
    s.roomLeft = (float)(p.x - selection.left - Px(8));
    shapes.push_back(s);
    EditText((int)shapes.size() - 1);
    wasEmptyEdit = true;
}

void Overlay::EditText(int index)
{
    selected = -1;
    editing = index;
    wasEmptyEdit = false;
    caret = shapes[index].text.size();
    caretOn = true;
    if (!shapes[index].text.empty()) Checkpoint();
    if (hwnd) SetTimer(hwnd, 2, GetCaretBlinkTime() == INFINITE ? 100000 : GetCaretBlinkTime(), nullptr);
}

void Overlay::EndText()
{
    if (editing < 0) return;
    int index = editing;
    editing = -1;
    if (hwnd) KillTimer(hwnd, 2);
    DirtyArea(Grow(ShapeBounds(shapes[index]), Px(6)));
    bool blank = shapes[index].text.find_first_not_of(L" \n") == wstring::npos;
    if (blank)
    {
        shapes.erase(shapes.begin() + index);
        if (wasEmptyEdit && !past.empty()) past.pop_back();
    }
}

void Overlay::Complete(Finish finish)
{
    if (finished) return;
    if (editing >= 0) EndText();
    finished = true;
    if (hwnd) { ReleaseCapture(); ShowWindow(hwnd, SW_HIDE); }
    ImageRef image;
    Argb picked = 0;
    if (finish == Finish::LongPage && corners & (BottomLeft | BottomRight)) // a window's rounded corners would leave a mark at every join
    {
        InflateRect(&selection, -1, 0);
        selection.bottom -= Px(8);
    }
    if (finish == Finish::Copy || finish == Finish::Save || finish == Finish::Pin)
        image = Result();
    else if (finish == Finish::Text) image = Crop(*shot, selection);
    else if (finish == Finish::Colour)
        picked = shot->Row(std::clamp<int>(mouse.y, 0, shot->h - 1))[std::clamp<int>(mouse.x, 0, shot->w - 1)];
    done(finish, image, Shift(selection, area.left, area.top), picked);
}

// ---------------------------------------------------------------- layout

bool Overlay::OptionsShown() const
{
    return framing || tool != Tool::Select || selected >= 0;
}

void Overlay::LayoutBar()
{
    items.clear();
    groups.clear();
    if (stage != Stage::Ready || (grab != None && grab != Press && grab != DrawNew)) return;
    const RECT around = Framed();
    const Screen& screen = ScreenOf({ around.right - 1, around.bottom - 1 });
    const RECT& b = screen.bounds;
    scale = screen.scale;
    int cell, gap, margin, copyWidth, total;
    for (int attempt = 0; attempt < 3; attempt++) // a portrait monitor can be narrower than the toolbar, so shrink to fit
    {
        cell = Px(36); gap = Px(6); margin = Px(8);
        copyWidth = Measure(L(S::Copy), 13 * scale).cx + Px(16 + 8 + 28);
        total = (cell - 1) * (picture ? 18 : 19) + 3 + gap * 3 + copyWidth;
        if (total <= W(b) - 2 * margin) break;
        scale *= (W(b) - 2.f * margin) / total * 0.99f;
    }

    int x = std::clamp<int>(around.right - total, b.left + margin, std::max<int>(b.left + margin, b.right - total - margin));
    int below = around.bottom + Px(12), above = around.top - Px(16) - Px(30) - cell, y, optionsY;
    if (below + 2 * cell + gap + Px(34) <= b.bottom) { y = below; optionsY = y + cell + gap; }
    else if (above - cell - gap >= b.top + margin) { y = above; optionsY = y - cell - gap; }
    else { y = std::min(around.bottom, b.bottom) - Px(12) - cell; optionsY = y - cell - gap; }

    int at = x;
    auto group = [&](int top, const std::vector<Item>& list, int width)
    {
        int start = at;
        for (Item item : list)
        {
            item.r = Box(at, top, width, cell);
            items.push_back(item);
            at += width - 1; // neighbours share a one-pixel line, like the site's grids
        }
        at += 1;
        groups.push_back({ start, top, at, top + cell });
        at += gap;
    };
    group(y, {
        { {}, ToolFirst + (int)Tool::Select, Icon::Pointer, S::Select, L"V" }, { {}, ToolFirst + (int)Tool::Arrow, Icon::Arrow, S::Arrow, L"A" },
        { {}, ToolFirst + (int)Tool::Line, Icon::Line, S::Line, L"L" }, { {}, ToolFirst + (int)Tool::Rectangle, Icon::Rectangle, S::Rectangle, L"R" },
        { {}, ToolFirst + (int)Tool::Ellipse, Icon::Ellipse, S::Ellipse, L"O" }, { {}, ToolFirst + (int)Tool::Pen, Icon::Pen, S::Pen, L"P" },
        { {}, ToolFirst + (int)Tool::Highlighter, Icon::Highlighter, S::Highlighter, L"H" }, { {}, ToolFirst + (int)Tool::Text, Icon::Text, S::Text, L"T" },
        { {}, ToolFirst + (int)Tool::Number, Icon::Number, S::Number, L"N" }, { {}, ToolFirst + (int)Tool::Blur, Icon::Blur, S::Blur, L"B" } }, cell);
    group(y, { { {}, ActUndo, Icon::Undo, S::Undo, L"Ctrl+Z" }, { {}, ActRedo, Icon::Redo, S::Redo, L"Ctrl+Y" } }, cell);
    std::vector<Item> acts = { { {}, ActBackdrop, Icon::Backdrop, S::Backdrop, L"F" }, { {}, ActHide, Icon::Hide, S::HidePrivate, L"X" } };
    if (!picture) acts.push_back({ {}, ActLongPage, Icon::LongPage, S::LongPage, L"Ctrl+L" }); // an earlier snip does not scroll any more
    acts.insert(acts.end(), { { {}, ActText, Icon::ScanText, S::CopyText, L"Ctrl+T" }, { {}, ActPin, Icon::Pin, S::Pin, L"Ctrl+P" },
        { {}, ActSave, Icon::Save, S::Save, L"Ctrl+S" }, { {}, ActClose, Icon::Close, S::Close, L"Esc" } });
    group(y, acts, cell);
    group(y, { { {}, ActCopy, Icon::Copy, S::Copy, L"Enter" } }, copyWidth);

    if (framing)
    {
        at = x;
        static const wchar_t* const keys[kBackdrops] = { L"1", L"2", L"3", L"4", L"5", L"6" };
        std::vector<Item> styles;
        for (int i = 0; i < kBackdrops; i++) styles.push_back({ {}, StyleFirst + i, Icon::Check, S::Backdrop, keys[i] });
        group(optionsY, styles, cell);
        group(optionsY, { { {}, RoomFirst, Icon::Check, S::Room, L"[" }, { {}, RoomFirst + 1, Icon::Check, S::Room, L"[ ]" }, { {}, RoomFirst + 2, Icon::Check, S::Room, L"]" } }, cell);
        group(optionsY, { { {}, ActShadow, Icon::Shadow, S::Shadow, L"S" }, { {}, ActRounded, Icon::Rounded, S::Rounded, L"C" } }, cell);
    }
    else if (OptionsShown())
    {
        at = x;
        if (ActiveKind() != Tool::Blur)
            group(optionsY, { { {}, ColourFirst, Icon::Check, S::Colour, L"1" }, { {}, ColourFirst + 1, Icon::Check, S::Colour, L"2" }, { {}, ColourFirst + 2, Icon::Check, S::Colour, L"3" },
                { {}, ColourFirst + 3, Icon::Check, S::Colour, L"4" }, { {}, ColourFirst + 4, Icon::Check, S::Colour, L"5" }, { {}, ColourFirst + 5, Icon::Check, S::Colour, L"6" } }, cell);
        group(optionsY, { { {}, SizeFirst, Icon::Check, S::Size, L"[" }, { {}, SizeFirst + 1, Icon::Check, S::Size, L"[ ]" }, { {}, SizeFirst + 2, Icon::Check, S::Size, L"]" } }, cell);
    }
    if (settings.arabic)
    {
        auto mirror = [&](RECT& r) { r = Box(x + x + total - r.right, r.top, W(r), H(r)); };
        for (Item& i : items) mirror(i.r);
        for (RECT& g : groups) mirror(g);
    }
    if (hot >= (int)items.size()) hot = -1;
    if (tip >= (int)items.size()) tip = -1;
}

RECT Overlay::BadgeBox() const
{
    RECT lit = Framed();
    const SIZE measured = framing ? finalSize : SIZE{ W(lit), H(lit) };
    int width = Px(20) + (int)ceilf((std::to_wstring(measured.cx).size() + std::to_wstring(measured.cy).size() + 3) * 13 * 0.55f * scale), height = Px(24);
    if (const wstring word = BadgeWord(); !word.empty()) width += Measure(word, 12 * scale).cx + Px(10);
    const RECT& b = ScreenOf({ lit.left, lit.top }).bounds;
    int x = std::clamp<int>(lit.left, b.left, b.right - width), y = lit.top - Px(16) - height;
    return Box(x, y < b.top ? lit.top + Px(8) : y, width, height);
}

bool Overlay::LoupeShown() const
{
    return stage != Stage::Ready || grab == Edge;
}

RECT Overlay::LoupeBox() const
{
    int side = Px(8) * 17 + 2, height = side + Px(27), off = Px(20);
    const RECT& b = ScreenOf(mouse).bounds;
    int x = mouse.x + off + side > b.right ? mouse.x - off - side : mouse.x + off;
    int y = mouse.y + off + height > b.bottom ? mouse.y - off - height : mouse.y + off;
    return Box(x, y, side, height);
}

RECT Overlay::TipBox() const
{
    const Item& i = items[tip];
    int width = Measure(L(i.name), 12 * scale).cx + Measure(i.key, 12 * scale, Face::Mono).cx + Px(30), height = Px(26);
    const RECT& b = ScreenOf({ i.r.left, i.r.top }).bounds;
    int x = std::clamp<int>((i.r.left + i.r.right - width) / 2, b.left + Px(4), b.right - width - Px(4));
    const RECT around = Framed();
    bool up = i.r.top < around.top || (i.id < ColourFirst && OptionsShown() && i.r.bottom <= around.bottom);
    int y = up ? i.r.top - height - Px(6) : i.r.bottom + Px(6);
    if (y + height > b.bottom) y = i.r.top - height - Px(6);
    return Box(x, y, width, height);
}

wstring Overlay::HintText() const
{
    switch (mode)
    {
    case Mode::CopyText: return L(S::HintText);
    case Mode::LongPage: return L(S::HintLongPage);
    case Mode::PickColour: return L(S::HintPickColour);
    case Mode::Video: return L(S::HintVideo);
    default: return L(S::HintDrag);
    }
}

wstring Overlay::HintMore() const
{
    if (mode == Mode::LongPage) return L(S::HintLongPageMore);
    return mode == Mode::Area ? wstring(L(S::HintScroll)) + L" " + L(settings.copyRightAway ? S::CtrlTools : S::CtrlCopies) : L"";
}

RECT Overlay::HintBox() const
{
    const RECT& b = ScreenOf(mouse).bounds;
    const wstring more = HintMore();
    int width = std::max(Measure(HintText(), 14 * scale).cx, more.empty() ? 0L : Measure(more, 12 * scale).cx) + Px(36);
    return Box((b.left + b.right - width) / 2, b.bottom - Px(150), width, Px(more.empty() ? 42.f : 62.f));
}

// ---------------------------------------------------------------- drawing

// Mixes towards ink. Out of 256, this much of the picture stays.
static const int kRest = 154, kPointed = 220, kBehind = 84; // behind a finished picture, or an earlier one, the screen steps further back

static void Dim(Argb* to, const Argb* from, int n, int stays)
{
    int i = 0;
#if defined(_M_X64) || defined(_M_IX86)
    const __m128i zero = _mm_setzero_si128(), keep = _mm_set1_epi16((short)stays), ink = _mm_set1_epi16((short)(13 * (256 - stays))), solid = _mm_set1_epi32((int)0xFF000000);
    for (; i + 4 <= n; i += 4)
    {
        __m128i p = _mm_loadu_si128((const __m128i*)(from + i));
        __m128i lo = _mm_srli_epi16(_mm_add_epi16(_mm_mullo_epi16(_mm_unpacklo_epi8(p, zero), keep), ink), 8);
        __m128i hi = _mm_srli_epi16(_mm_add_epi16(_mm_mullo_epi16(_mm_unpackhi_epi8(p, zero), keep), ink), 8);
        _mm_storeu_si128((__m128i*)(to + i), _mm_or_si128(_mm_packus_epi16(lo, hi), solid));
    }
#endif
    for (; i < n; i++)
    {
        Argb p = from[i], out = 0xFF000000;
        for (int shift = 0; shift < 24; shift += 8) out |= ((((p >> shift) & 255) * stays + 13 * (256 - stays)) >> 8) << shift;
        to[i] = out;
    }
}

void Overlay::Render(const RECT& wanted)
{
    RECT r = Clip(wanted, Box(0, 0, back.w, back.h));
    if (Empty(r)) return;
    RECT lit = mode == Mode::PickColour ? Box(0, 0, back.w, back.h) : Lit();
    const int rest = framing || picture ? kBehind : kRest;
    back.Pixels([&](Argb* px, int stride)
    {
        for (int y = r.top; y < r.bottom; y++)
        {
            Argb* to = px + (size_t)y * stride;
            const Argb* source = shot->Row(y);
            int a = r.left, b = r.left;
            if (y >= lit.top && y < lit.bottom) { a = std::clamp<int>(lit.left, r.left, r.right); b = std::clamp<int>(lit.right, a, r.right); }
            Dim(to + r.left, source + r.left, a - r.left, rest);
            if (stage == Stage::Hover && mode != Mode::PickColour) Dim(to + a, source + a, b - a, kPointed);
            else memcpy(to + a, source + a, (size_t)(b - a) * 4);
            Dim(to + b, source + b, r.right - b, rest);
            if (!framing || !preview || y < shown.top || y >= shown.bottom) continue;
            const Argb* ready = preview->Row(y - shown.top);
            for (int x = std::max(r.left, shown.left); x < std::min(r.right, shown.right); x++) to[x] = ready[x - shown.left] | 0xFF000000;
        }
    });

    back.Begin(&r);
    auto shows = [&](const RECT& box) { RECT hit; return IntersectRect(&hit, &r, &box) != 0; };
    if (!shapes.empty() && !framing && shows(selection))
    {
        back.rt->PushAxisAlignedClip(D2D1::RectF((float)selection.left, (float)selection.top, (float)selection.right, (float)selection.bottom), D2D1_ANTIALIAS_MODE_ALIASED);
        for (const Shape& s : shapes) if (shows(ShapeBounds(s))) DrawShape(back.rt.Get(), s, *shot);
        back.rt->PopAxisAlignedClip();
    }
    if (selected >= 0) DrawHandles();
    if (editing >= 0) DrawCaret();
    const RECT framed = Framed();
    if (!Empty(framed) && mode != Mode::PickColour)
    {
        if (!framing) DrawFrame(framed);
        RECT badge = BadgeBox();
        if (shows(badge))
        {
            back.Fill(badge, kInk);
            const wstring dimensions = std::to_wstring(framing ? finalSize.cx : W(framed)) + L" \u00D7 " + std::to_wstring(framing ? finalSize.cy : H(framed));
            if (const wstring word = BadgeWord(); !word.empty())
            {
                RECT inside = Grow(badge, 0);
                inside.left += Px(10);
                inside.right -= Px(10);
                back.Write(dimensions, inside, 13 * scale, Accent(), Align::Left, Face::Mono);
                back.Write(word, inside, 12 * scale, kPaper, Align::Right);
            }
            else back.Write(dimensions, badge, 13 * scale, Accent(), Align::Centre, Face::Mono);
        }
    }
    if (stage == Stage::Hover)
    {
        back.Fill(Box(r.left, mouse.y, W(r), 1), Accent());
        back.Fill(Box(mouse.x, r.top, 1, H(r)), Accent());
    }
    if (hint && stage == Stage::Hover)
    {
        RECT box = HintBox();
        if (shows(box))
        {
            back.Fill(box, Colours().panel);
            back.Frame(box, kInk);
            const wstring more = HintMore();
            back.Write(HintText(), { box.left, box.top, box.right, more.empty() ? box.bottom : box.top + Px(37) }, 14 * scale, Colours().ink, Align::Centre);
            if (!more.empty()) back.Write(more, { box.left, box.top + Px(31), box.right, box.bottom - Px(4) }, 12 * scale, Colours().muted, Align::Centre);
        }
    }
    if (LoupeShown() && shows(LoupeBox())) DrawLoupe();
    if (!items.empty()) DrawBar(r);
    back.End();
}

// The edge of the selection is a ruler: a tick every 10 pixels, longer at 50, longest at 100.
void Overlay::DrawFrame(const RECT& s)
{
    int t = std::max(1, Px(1));
    if (stage != Stage::Hover)
    {
        for (int i = 0; i <= W(s); i += 10) back.Fill(Box(s.left + i, s.top - 2 * t - Px(i % 100 == 0 ? 10.f : i % 50 == 0 ? 7.f : 4.f), t, Px(i % 100 == 0 ? 10.f : i % 50 == 0 ? 7.f : 4.f)), kPaper);
        for (int i = 0; i <= H(s); i += 10) back.Fill(Box(s.left - 2 * t - Px(i % 100 == 0 ? 10.f : i % 50 == 0 ? 7.f : 4.f), s.top + i, Px(i % 100 == 0 ? 10.f : i % 50 == 0 ? 7.f : 4.f), t), kPaper);
    }
    back.Frame(Grow(s, 2 * t), kInk, t);
    back.Frame(Grow(s, t), Accent(), t);
    if (stage != Stage::Ready || grab == MoveArea) return;
    int half = Px(4);
    int xs[] = { s.left, (s.left + s.right) / 2, s.right }, ys[] = { s.top, (s.top + s.bottom) / 2, s.bottom };
    for (int i = 0; i < 9; i++)
    {
        if (i == 4 || (i % 3 == 1 && W(s) < Px(48)) || (i / 3 == 1 && H(s) < Px(48))) continue;
        RECT box = Box(xs[i % 3] - half, ys[i / 3] - half, 2 * half + 1, 2 * half + 1);
        back.Fill(box, kInk);
        back.Fill(Grow(box, -t), Accent());
    }
}

void Overlay::DrawHandles()
{
    const Shape& s = shapes[selected];
    auto handles = ShapeHandles(s);
    if (handles.empty()) back.Frame(Grow(ShapeBounds(s), Px(3)), kInk, std::max(1, Px(1)));
    for (Pt p : handles)
    {
        RECT box = Box((int)p.x - Px(4), (int)p.y - Px(4), Px(8) + 1, Px(8) + 1);
        back.Fill(box, kInk);
        back.Fill(Grow(box, -std::max(1, Px(1))), 0xFFFFFFFF);
    }
}

void Overlay::DrawCaret()
{
    const Shape& s = shapes[editing];
    back.Frame(Grow(LabelBox(s), Px(2)), kInk, std::max(1, Px(1)));
    auto layout = LabelLayout(s);
    if (!caretOn || !layout) return;
    Pt origin = LabelOrigin(s);
    DWRITE_HIT_TEST_METRICS m = {};
    float x = 0, y = 0;
    layout->HitTestTextPosition((UINT32)caret, FALSE, &x, &y, &m);
    back.Fill(Box((int)(origin.x + x), (int)(origin.y + y + s.size * 0.2f), std::max(1, Px(2)), (int)(s.size * 1.05f)), InkOn(s.colour));
}

void Overlay::DrawLoupe()
{
    const Palette& c = Colours();
    RECT box = LoupeBox();
    int cell = Px(8);
    back.Fill(box, kInk);
    for (int row = 0; row < 17; row++)
        for (int column = 0; column < 17; column++)
        {
            int x = mouse.x + column - 8, y = mouse.y + row - 8;
            Argb pixel = x >= 0 && y >= 0 && x < shot->w && y < shot->h ? shot->Row(y)[x] : 0xFF000000;
            back.Fill(Box(box.left + 1 + column * cell, box.top + 1 + row * cell, cell, cell), pixel);
        }
    RECT centre = Box(box.left + 1 + 8 * cell, box.top + 1 + 8 * cell, cell, cell);
    back.Frame(Grow(centre, 2), kInk);
    back.Frame(Grow(centre, 1), Accent());

    RECT strip = { box.left + 1, box.bottom - Px(26), box.right - 1, box.bottom - 1 };
    back.Fill(strip, c.panel);
    Argb pixel = shot->Row(std::clamp<int>(mouse.y, 0, shot->h - 1))[std::clamp<int>(mouse.x, 0, shot->w - 1)];
    RECT chip = Box(strip.left + Px(7), strip.top + (H(strip) - Px(12)) / 2, Px(12), Px(12));
    back.Fill(chip, c.ink);
    back.Fill(Grow(chip, -1), pixel);
    wchar_t hex[16];
    swprintf_s(hex, L"#%06X", pixel & 0xFFFFFF);
    back.Write(hex, { chip.right + Px(6), strip.top, strip.right, strip.bottom }, 12 * scale, c.ink, Align::Left, Face::Mono);
    if (stage != Stage::Hover) return;
    RECT key = Box(strip.right - Px(23), strip.top + (H(strip) - Px(17)) / 2, Px(17), Px(17)); // press C to copy it
    back.Draw(Icon::Copy, Box(key.left - Px(19), strip.top, Px(16), H(strip)), 12 * scale, c.muted, 2);
    back.Frame(key, c.muted);
    back.Write(L"C", key, 11 * scale, c.ink, Align::Centre, Face::Mono);
}

// What a background looks like, small. The last one takes its colour from the selection itself.
static ImageRef Sample(int style, int w, int h, ImageRef from)
{
    Backdrop look = { style, 2, false, false };
    auto grey = std::make_shared<Image>(1, 1);
    grey->px[0] = 0xFF808080;
    const ImageRef whole = Mount(from ? *ShrinkTo(*from, std::min(from->w, 64), std::min(from->h, 64)) : *grey, look, 1);
    return style == 4 || style == 5 ? ShrinkTo(*whole, w, h) : Crop(*whole, Box(0, 0, w, h));
}

void Overlay::DrawBar(const RECT& r)
{
    const Palette& c = Colours();
    for (const RECT& g : groups) back.Fill(g, c.ink);
    for (size_t i = 0; i < items.size(); i++)
    {
        const Item& item = items[i];
        RECT hit;
        if (!IntersectRect(&hit, &r, &item.r)) continue;
        RECT inner = Grow(item.r, -1);
        bool over = (int)i == hot, down = (int)i == pressed && over;
        bool on = (item.id < ActUndo && tool == (Tool)item.id && !framing) || (item.id == ActBackdrop && framing) || (item.id == ActHide && looking)
            || (item.id == ActShadow && look.shadow) || (item.id == ActRounded && look.round);
        bool off = (item.id == ActUndo && past.empty()) || (item.id == ActRedo && future.empty());
        if (item.id >= ColourFirst && item.id < SizeFirst)
        {
            int index = item.id - ColourFirst;
            back.Fill(inner, over ? c.raise : c.panel);
            RECT chip = Grow(inner, -Px(9));
            back.Fill(Grow(chip, 1), c.ink);
            back.Fill(chip, swatches[index]);
            if (index == ColourIndex()) back.Frame(Grow(chip, Px(4)), c.ink, std::max(1, Px(2)));
            continue;
        }
        if (item.id >= StyleFirst && item.id < RoomFirst)
        {
            const int style = item.id - StyleFirst + 1;
            back.Fill(inner, over ? c.raise : c.panel);
            const RECT chip = Grow(inner, -Px(8));
            back.Fill(Grow(chip, 1), c.ink);
            ImageRef& sample = chips[style - 1];
            if (!sample || sample->w != W(chip)) sample = Sample(style, W(chip), H(chip), style == kBackdrops ? Crop(*shot, selection) : nullptr);
            back.DrawImage(*sample, chip);
            if (style == look.style) back.Frame(Grow(chip, Px(4)), c.ink, std::max(1, Px(2)));
            continue;
        }
        if (item.id >= RoomFirst && item.id < ActShadow) // a small picture with little, some or much around it
        {
            const int index = item.id - RoomFirst, side = Px(18), in = Px(index == 0 ? 2.f : index == 1 ? 4.f : 6.f);
            const bool chosen = index == look.room;
            back.Fill(inner, chosen ? c.accent : over ? c.raise : c.panel);
            const RECT outer = Box((inner.left + inner.right - side) / 2, (inner.top + inner.bottom - side) / 2, side, side);
            back.Frame(outer, chosen ? c.accentInk : c.ink, std::max(1, Px(1)));
            back.Fill(Grow(outer, -in), chosen ? c.accentInk : c.ink);
            continue;
        }
        if (item.id >= SizeFirst && item.id < StyleFirst)
        {
            int index = item.id - SizeFirst, dot = Px(index == 0 ? 5.f : index == 1 ? 9.f : 14.f);
            bool chosen = index == size;
            back.Fill(inner, chosen ? c.accent : over ? c.raise : c.panel);
            back.Fill(Box((inner.left + inner.right - dot) / 2, (inner.top + inner.bottom - dot) / 2, dot, dot), chosen ? c.accentInk : c.ink);
            continue;
        }
        bool primary = item.id == ActCopy;
        Argb fill = on || (primary && over) || down ? c.accent : primary ? c.ink : over && !off ? c.raise : c.panel;
        Argb ink = fill == c.accent ? c.accentInk : primary ? c.bg : off ? c.muted : c.ink;
        back.Fill(inner, fill);
        if (!primary)
        {
            back.Draw(item.icon, item.r, 18 * scale, off ? (ink & 0xFFFFFF) | 0x73000000 : ink);
            if (item.id == ActBackdrop && mounted && !framing) back.Fill(Box(inner.left, inner.bottom - Px(3), W(inner), Px(3)), c.accent); // still on
            continue;
        }
        int width = Measure(L(S::Copy), 13 * scale).cx, start = (item.r.left + item.r.right - width - Px(24)) / 2;
        RECT glyph = Box(start, item.r.top, Px(16), H(item.r)), word = Box(start + Px(24), item.r.top, width + 2, H(item.r));
        if (settings.arabic) { word = Box(start, item.r.top, width + 2, H(item.r)); glyph = Box(start + width + Px(8), item.r.top, Px(16), H(item.r)); }
        back.Draw(item.icon, glyph, 16 * scale, ink);
        back.Write(L(S::Copy), word, 13 * scale, ink);
    }
    if (tip >= 0)
    {
        RECT box = TipBox();
        const Item& item = items[tip];
        back.Fill(box, kInk);
        RECT inside = { box.left + Px(10), box.top, box.right - Px(10), box.bottom };
        back.Write(L(item.name), inside, 12 * scale, kPaper, settings.arabic ? Align::Right : Align::Left);
        back.Write(item.key, inside, 12 * scale, Accent(), settings.arabic ? Align::Left : Align::Right, Face::Mono);
    }
}

// ---------------------------------------------------------------- window messages

HCURSOR Overlay::Cursor() const
{
    LPCWSTR id = IDC_CROSS;
    if (stage == Stage::Ready)
    {
        int e = grab == Edge ? edges : EdgesAt(mouse);
        if (ItemAt(mouse) >= 0) id = IDC_HAND;
        else if (e) id = e == 1 || e == 4 ? IDC_SIZEWE : e == 2 || e == 8 ? IDC_SIZENS : e == 3 || e == 12 ? IDC_SIZENWSE : IDC_SIZENESW;
        else if (framing || !Has(selection, mouse)) id = IDC_ARROW;
        else if (tool == Tool::Select) id = IDC_SIZEALL;
        else if (tool == Tool::Text) id = IDC_IBEAM;
    }
    return LoadCursorW(nullptr, id);
}

LRESULT Overlay::On(UINT message, WPARAM w, LPARAM l)
{
    POINT p = { GET_X_LPARAM(l), GET_Y_LPARAM(l) };
    bool shift = GetKeyState(VK_SHIFT) < 0, ctrl = GetKeyState(VK_CONTROL) < 0;
    switch (message)
    {
    case WM_LBUTTONDOWN: SetCapture(hwnd); Down(p); return 0;
    case WM_LBUTTONDBLCLK: SetCapture(hwnd); DoubleClick(p); return 0;
    case WM_MOUSEMOVE: Drag(p, shift); return 0;
    case WM_LBUTTONUP: ReleaseCapture(); Up(p, ctrl); return 0;
    case WM_RBUTTONUP: RightClick(); return 0;
    case WM_MOUSEWHEEL: // touchpads send many small turns
        turned += GET_WHEEL_DELTA_WPARAM(w);
        if (const int notches = turned / WHEEL_DELTA) { turned -= notches * WHEEL_DELTA; Wheel(notches); }
        return 0;
    case WM_PARTS:
        // Always collected, or it would not say so again. What is outlined only changes while nothing has been chosen.
        if (finder && Learn(finder->Collect(), { area.left, area.top }) && Waiting())
        {
            LookForFrames(mouse); // it may have turned out to be in a smaller panel
            Change([&] { HoverAt(mouse); });
        }
        return 0;
    case WM_PRIVATE:
        Hide(*std::unique_ptr<PrivateAreas>((PrivateAreas*)l));
        return 0;
    case WM_KEYDOWN:
        if (w == VK_CONTROL && !(l & 1 << 30)) FlipTools(); // bit 30: it is only repeating
        if (KeyDown((UINT)w, ctrl, shift)) return 0; break;
    case WM_CHAR: Type((wchar_t)w); return 0;
    case WM_IME_STARTCOMPOSITION: // keep the candidate window next to the text being typed
        if (editing >= 0)
            if (HIMC context = ImmGetContext(hwnd))
            {
                RECT box = LabelBox(shapes[editing]);
                COMPOSITIONFORM form = { CFS_POINT, { box.right, box.top } };
                ImmSetCompositionWindow(context, &form);
                ImmReleaseContext(hwnd, context);
            }
        break;
    case WM_TIMER:
        if (w == 1) { KillTimer(hwnd, 1); if (hot >= 0 && tip != hot) { Change([&] { tip = hot; }); } }
        else if (w == 2 && editing >= 0) Change([&] { caretOn = !caretOn; });
        else if (w == 3) Autocopy();
        else if (w == 4) { KillTimer(hwnd, 4); Change([&] { said.clear(); }); }
        return 0;
    case WM_SETCURSOR: SetCursor(Cursor()); return TRUE;
    case WM_ERASEBKGND: return 1;
    case WM_ACTIVATE:
        if (LOWORD(w) == WA_INACTIVE && GetForegroundWindow() == hwnd) return 0; // only for a moment, while the Start menu went away
        if (LOWORD(w) == WA_INACTIVE && !finished && stage == Stage::Hover && !OwnWindow((HWND)l)) PostMessageW(hwnd, WM_CLOSE, 0, 0);
        return 0;
    case WM_CLOSE: Complete(Finish::Cancel); return 0;
    case WM_DISPLAYCHANGE: Complete(Finish::Cancel); return 0;
    case WM_PAINT:
    {
        HRGN region = CreateRectRgn(0, 0, 0, 0);
        GetUpdateRgn(hwnd, region, FALSE);
        DWORD bytes = GetRegionData(region, 0, nullptr);
        std::vector<BYTE> data(bytes);
        GetRegionData(region, bytes, (RGNDATA*)data.data());
        DeleteObject(region);
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        const RGNDATA* rects = (const RGNDATA*)data.data();
        for (DWORD i = 0; bytes && i < rects->rdh.nCount; i++)
        {
            const RECT& r = ((const RECT*)rects->Buffer)[i];
            Render(r);
            back.Present(dc, r);
        }
        EndPaint(hwnd, &paint);
        return 0;
    }
    }
    return Window::On(message, w, l);
}
