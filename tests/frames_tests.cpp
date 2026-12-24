// Artboards and previews: drawn canvases to find them on, and a way to try a picture of a real program.
#include "check.h"
#include "../src/parts.h"

// snipt-tests.exe frames picture x y width height: the artboards in that part of a picture of the screen, and how long it took.
int FramesIn(wchar_t** argv)
{
    const ImageRef image = LoadImageFile(argv[0]);
    if (!image) return 1;
    LARGE_INTEGER unit, start, now;
    QueryPerformanceFrequency(&unit);
    QueryPerformanceCounter(&start);
    const std::vector<RECT> frames = Frames(*image, Box(_wtoi(argv[1]), _wtoi(argv[2]), _wtoi(argv[3]), _wtoi(argv[4])));
    QueryPerformanceCounter(&now);
    printf("%zu frames in %.1f ms\n", frames.size(), 1000.0 * (now.QuadPart - start.QuadPart) / unit.QuadPart);
    for (const RECT& r : frames) printf("%ld %ld %d %d\n", r.left, r.top, W(r), H(r));
    return 0;
}

static const HWND kStudio = (HWND)(ULONG_PTR)0x7FFFFFF3; // stands for a design or video program
static bool Same(const RECT& a, const RECT& b) { return EqualRect(&a, &b) != 0; }

// The one a click would take: the largest with this point in it.
static RECT At(const std::vector<RECT>& frames, POINT p)
{
    for (const RECT& r : frames) if (Has(r, p)) return r;
    return {};
}

// Artwork that fills a rectangle: a colour that changes from top to bottom, and a few things on it.
static void Artwork(Surface& s, const RECT& r, Argb colour)
{
    for (int y = 0; y < H(r); y++) s.Fill(Box(r.left, r.top + y, W(r), 1), colour + 0x010101 * (y * 40 / H(r)));
    s.Fill(Box(r.left + W(r) / 5, r.top + H(r) / 4, W(r) / 2, H(r) / 6), 0xFFF2D94A);
    s.Fill(Box(r.left + W(r) / 3, r.top + H(r) / 2, W(r) / 2, H(r) / 5), 0xFFFFFFFF);
}

static const RECT kCanvas = { 60, 80, 1260, 860 }, kLayers = { 1340, 80, 1600, 860 };
static const RECT kBoards[] = { { 120, 160, 360, 460 }, { 400, 160, 640, 580 }, { 680, 160, 920, 580 }, { 960, 160, 1200, 460 }, { 120, 640, 420, 860 }, { 960, 640, 1200, 760 } };

// A design program: toolbar, canvas with artboards on it, panels at the side.
static ImageRef Studio()
{
    Surface s;
    s.Create(1600, 900);
    s.Begin();
    s.Fill(Box(0, 0, 1600, 900), 0xFF323232);
    s.Fill(kCanvas, 0xFF383838);
    s.Fill(kLayers, 0xFF424242);
    for (int i = 0; i < 9; i++) s.Fill(Box(1360, 110 + 60 * i, 44, 44), 0xFF2F6FED); // thumbnails
    for (int i = 0; i < 6; i++)
    {
        const RECT& r = kBoards[i];
        s.Write(L"0" + std::to_wstring(i + 1) + L" - Story", Box(r.left, r.top - 24, 200, 20), 11, 0xFFDDDDDD);
        s.Fill(Clip(Grow(r, 1), kCanvas), i == 1 ? 0xFF000000 : 0xFF919191); // the outline, black around the one in use
        if (i == 0) s.Fill(r, 0xFFFFFFFF);
        else Artwork(s, r, i == 3 ? 0xFF1A1A1A : 0xFF4C8C72 + i * 0x1A0408);
    }
    s.Fill(Box(300, 380, 180, 60), 0xFFE0483A);    // lies across the gap between the first two
    s.Fill(Box(1130, 130, 110, 90), 0xFF7A3DB8);   // and over a corner of the fourth
    s.Frame(Box(670, 150, 260, 440), 0xFF4F80FF);  // a selection around the third
    s.Fill(Box(990, 740, 180, 44), 0xFF262626);    // a toolbar over the bottom of the last
    s.Fill(Box(60, 520, 1200, 1), 0xFF4AFFFF);     // a guide
    s.End();
    Shot(s, L"frames-1-studio");
    return s.ToImage();
}

static const RECT kMonitor = { 820, 40, 1580, 540 }, kTimeline = { 420, 550, 1580, 890 }, kPicture = { 880, 90, 1520, 450 };

// A video program: a preview with its controls, and a timeline.
static ImageRef Suite(Argb around, bool upright)
{
    Surface s;
    s.Create(1600, 900);
    s.Begin();
    s.Fill(Box(0, 0, 1600, 900), 0xFF0E0E0E);
    s.Fill(kMonitor, around);
    s.Fill(kTimeline, 0xFF1D1D1D);
    s.Write(L"Program: Reel 01", Box(836, 46, 300, 24), 12, 0xFFCCCCCC);
    const RECT r = upright ? Box(1100, 90, 200, 360) : kPicture;
    Artwork(s, r, 0xFF203040);
    if (!upright) { s.Fill(Box(r.left, r.top, W(r), 40), 0xFF000000); s.Fill(Box(r.left, r.bottom - 40, W(r), 40), 0xFF000000); } // a wide film
    for (int i = 0; i < 9; i++) s.Fill(Box(1040 + 36 * i, 490, 20, 20), 0xFFB0B0B0);
    for (int i = 0; i < 4; i++) s.Fill(Box(480 + 250 * i, 640 + 70 * (i % 2), 240, 60), 0xFF5A4FCF); // clips
    s.End();
    Shot(s, upright ? L"frames-3-suite-upright" : L"frames-2-suite");
    return s.ToImage();
}

// The Start menu and the like: a panel with a thin line around it and round corners, in the middle of a window with room to spare.
static void Flyout(Surface& s, const RECT& r, Argb colour, Argb border)
{
    for (int y = 0; y < H(r); y++)
    {
        const int from = std::min(y, H(r) - 1 - y), in = from < 8 ? 8 - (int)sqrt(64.0 - (8 - from) * (8 - from)) : 0;
        s.Fill(Box(r.left + in, r.top + y, W(r) - 2 * in, 1), border);
        if (from > 0) s.Fill(Box(r.left + in + 1, r.top + y, W(r) - 2 * in - 2, 1), colour);
    }
}

static void TestFlyouts()
{
    for (const bool dark : { false, true })
        for (const bool busy : { false, true })
        {
            Surface s;
            s.Create(1024, 768);
            s.Begin();
            s.Fill(Box(0, 0, 1024, 768), 0xFF3A6EA5);
            if (busy) for (int i = 0; i < 6000; i++) s.Fill(Box(i * 7919 % 1024, i * 104729 % 768, 3 + i % 11, 2 + i % 5), 0xFF000000 | i * 2654435761u >> 8);
            s.Fill(Box(100, 60, 800, 500), 0xFFFFFFFF); // a program behind it
            const Argb colour = dark ? 0xFF202020 : 0xFFF0F0F0, border = dark ? 0xFF454545 : 0xFFB8B8B8;
            const RECT start = Box(191, 38, 642, 670), notes = Box(676, 364, 336, 232), calendar = Box(676, 608, 336, 100);
            auto found = [&](RECT window) { s.End(); auto list = FlyoutPanels(*s.ToImage(), window, 1); s.Begin(); return list; };
            CHECK(found({ 112, 26, 912, 720 }).empty()); // nothing there yet
            Flyout(s, notes, colour, border);
            Flyout(s, calendar, colour, border);
            const auto two = found({ 664, 0, 1024, 720 });
            CHECK(two.size() == 2 && Same(two[0], notes) && Same(two[1], calendar));
            Flyout(s, start, colour, border);
            s.Fill(Box(192, 640, 640, 1), border); // the line above your name
            s.Fill(Box(224, 71, 576, 32), dark ? 0xFF303030 : 0xFFFFFFFF); // the search box
            const auto one = found({ 112, 26, 912, 720 });
            CHECK(one.size() == 1 && Same(one[0], start));
            CHECK(found({ 5000, 0, 6000, 720 }).empty() && found({ 0, 0, 30, 30 }).empty());
            s.End();
        }
}

void TestFrames()
{
    TestFlyouts();
    {
        const ImageRef studio = Studio();
        const std::vector<RECT> frames = Frames(*studio, kCanvas);
        for (const RECT& board : kBoards)
            CHECK(Same(At(frames, { (board.left + board.right) / 2, board.top + 20 }), board) && Same(At(frames, { board.left + 4, board.bottom - 50 }), board));
        CHECK(Empty(At(frames, { 380, 300 })) && Empty(At(frames, { 1230, 700 }))); // the gaps
        CHECK(Frames(*studio, { 0, 0, 20, 20 }).empty() && Frames(*studio, { 5000, 0, 6000, 900 }).empty() && Frames(*studio, Box(1262, 84, 70, 700)).empty());

        // The whole way: pointing, the wheel and a click
        std::vector<GrabbableWindow> windows = { { Box(0, 0, 1600, 900), false, kStudio, 32, Canvas::Artboards } };
        const std::vector<Screen> screens = { { Box(0, 0, 1600, 900), Box(0, 0, 1600, 852), 1, true } };
        const std::vector<Part> panels = { { kStudio, kCanvas, true }, { kStudio, kLayers, true } };
        RECT taken = {};
        ImageRef result;
        auto open = [&](Overlay& o) { o.Load(studio, screens, windows, { 1300, 400 }); o.Learn(panels); };
        auto at = [](Overlay& o, int x, int y) { o.Drag({ x, y }, false); return o.Pointed(); };
        {
            Overlay o(Mode::Area, [&](Finish, ImageRef image, RECT r, Argb) { taken = r; result = image; });
            open(o);
            CHECK(Same(at(o, 520, 300), kBoards[1]));
            o.Render(Box(0, 0, 1600, 900));
            Shot(o.back, L"overlay-11-artboard");
            CHECK(Same(at(o, 380, 300), kCanvas) && Same(at(o, 1382, 130), kLayers)); // between them all of the canvas, and a panel stays a panel
            at(o, 160, 200);
            o.Wheel(1);
            CHECK(Same(o.Pointed(), kCanvas));
            o.Wheel(-1);
            CHECK(Same(o.Pointed(), kBoards[0]));
            o.Down({ 160, 200 });
            o.Up({ 160, 200 }, false);
            o.Complete(Finish::Copy);
            CHECK(result && result->w == 240 && result->h == 300 && Same(taken, kBoards[0]));
            if (result) CHECK(result->Row(0)[0] == 0xFFFFFFFF && result->Row(299)[239] == 0xFFFFFFFF); // no outline, no canvas
        }
        {
            Overlay o(Mode::LongPage, [](Finish, ImageRef, RECT, Argb) {}); // an artboard does not scroll
            open(o);
            CHECK(!Same(at(o, 520, 300), kBoards[1]));
        }
        windows[0].canvas = Canvas::None; // any other program is left as it was
        Overlay o(Mode::Area, [](Finish, ImageRef, RECT, Argb) {});
        open(o);
        CHECK(Same(at(o, 520, 300), kCanvas));
    }
    for (const Argb around : { 0xFF1D1D1D, 0xFF262626, 0xFF535353 })
        for (const bool upright : { false, true })
        {
            Overlay o(Mode::Video, [](Finish, ImageRef, RECT, Argb) {});
            const RECT picture = upright ? Box(1100, 90, 200, 360) : kPicture;
            o.Load(Suite(around, upright), { { Box(0, 0, 1600, 900), Box(0, 0, 1600, 852), 1, true } }, { { Box(0, 0, 1600, 900), false, kStudio, 32, Canvas::Preview } }, { 10, 400 });
            o.Learn({ { kStudio, kMonitor, true }, { kStudio, kTimeline, true } });
            auto at = [&](int x, int y) { o.Drag({ x, y }, false); return o.Pointed(); };
            CHECK(Same(at(1200, 270), picture) && Same(at(1200, 100), picture)); // the black bars belong to it
            CHECK(Same(at(840, 300), kMonitor) && Same(at(1060, 500), kMonitor));
            CHECK(Same(at(600, 670), kTimeline)); // a clip is not a preview
            if (around == 0xFF1D1D1D && !upright) { at(1200, 270); o.Render(Box(0, 0, 1600, 900)); Shot(o.back, L"overlay-12-preview"); }
        }
    {   // Up close: nothing but part of one artboard, or its edge
        Surface s;
        s.Create(1200, 800);
        s.Begin();
        s.Fill(Box(0, 0, 1200, 800), 0xFFFFFFFF);
        s.End();
        CHECK(Frames(*s.ToImage(), Box(0, 0, 1200, 800)).empty());
        s.Begin();
        s.Fill(Box(0, 0, 150, 800), 0xFF383838);
        s.Fill(Box(150, 0, 1, 800), 0xFF919191);
        s.End();
        CHECK(Same(At(Frames(*s.ToImage(), Box(0, 0, 1200, 800)), { 600, 400 }), Box(151, 0, 1049, 800)));
    }
}
