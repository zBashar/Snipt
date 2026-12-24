// Runs without touching the real screen, mouse, clipboard or settings file.
// Usage: snipt-tests.exe [folder for screenshots of the interface]
#include "check.h"
#include "../src/popups.h"
#include "../src/recordbar.h"
#include "../src/update.h"
#include "../src/widget.h"
#include <cstdio>
#include <psapi.h>
#include <shellapi.h>
#include <shlobj.h>
#include <thread>

int RecordTest(wchar_t** arguments); // video_tests.cpp
int AnimateTest(wchar_t** arguments);
int SyncTest(wchar_t** arguments);
int PacketTest(int seconds);
int BeepTest(int seconds);
int SourcesTest(wchar_t** arguments);
int UnseenTest(int x, int y);
int CaptureTest();
void TestSharing(); // sharing_tests.cpp
int ReadCodesIn(const wchar_t* list);
int FramesIn(wchar_t** arguments); // frames_tests.cpp
void TestFrames();
int GifTest(wchar_t** arguments);
int Mounts(const wchar_t* folder);
int PrivateIn(const wchar_t* picture);
int Pictures(const wchar_t* folder);
int UpdateTest(const wchar_t* folder, const wchar_t* port); // update_tests.cpp
int GitHubTest();
int EncodeTest(POINT onScreen, int w, int h, int lines, int seconds, const wchar_t* path); // video.cpp

int failures = 0, checks = 0;

void Failed(const char* file, int line, const char* what)
{
    failures++;
    const char* name = strrchr(file, '\\');
    name = name ? name + 1 : file;
    printf("FAILED %s line %d: %s\n", name, line, what);
    // On GitHub this puts the failure on the page of the run, where it can be read without the log.
    if (GetEnvironmentVariableW(L"GITHUB_ACTIONS", nullptr, 0)) printf("::error file=tests/%s,line=%d::line %d: %s\n", name, line, line, what);
    fflush(stdout);
}

static wstring shots;

void Shot(Surface& surface, const wchar_t* name)
{
    if (shots.empty()) return;
    std::vector<BYTE> bytes = Encode(*surface.ToImage(), false);
    FILE* file = nullptr;
    if (_wfopen_s(&file, (shots + L"\\" + name + L".png").c_str(), L"wb") || !file) return;
    fwrite(bytes.data(), 1, bytes.size(), file);
    fclose(file);
}

// ---------------------------------------------------------------- long pages

struct Page
{
    int w, h;
    std::vector<Argb> px;
    Page(int width, int height) : w(width), h(height), px((size_t)width * height, 0xFFFFFFFF) {}
};

static uint32_t Next(uint32_t& seed) { return seed = seed * 1664525u + 1013904223u; }

// Rows of word-like blocks with blank gaps, so there is plenty that looks alike.
static Page Article(int w, int h, uint32_t seed, bool list)
{
    Page page(w, h);
    for (int line = 0; line * 24 + 24 <= h; line++)
    {
        for (int x = 20; x < w - 60;)
        {
            int length = 10 + Next(seed) % 60;
            Argb colour = 0xFF000000 | (Next(seed) & 0x3F3F3F);
            for (int y = 6; y < 18; y++)
                for (int i = 0; i < length && x + i < w - 40; i++)
                    if ((i * 7 + y * 3 + (int)colour) % 5) page.px[(size_t)(line * 24 + y) * w + x + i] = colour;
            x += length + 8;
        }
        if (list) // the same bullet and rule on every row
        {
            for (int y = 8; y < 16; y++) for (int x = 4; x < 12; x++) page.px[(size_t)(line * 24 + y) * w + x] = 0xFF2F6FED;
            for (int x = 0; x < w - 40; x++) page.px[(size_t)(line * 24 + 23) * w + x] = 0xFFCBCBC5;
        }
    }
    return page;
}

static std::vector<Argb> View(const Page& page, int top, int h, int header, int footer, bool scrollbar)
{
    std::vector<Argb> view(page.px.begin() + (size_t)top * page.w, page.px.begin() + (size_t)(top + h) * page.w);
    for (int y = 0; y < h; y++)
        for (int x = 0; x < page.w; x++)
        {
            Argb& p = view[(size_t)y * page.w + x];
            if (y < header) p = 0xFF0D0D0D + (x / 9 % 7) * 0x101010;
            if (y >= h - footer) p = 0xFFFF4A1C - (x / 11 % 5) * 0x000808;
            if (scrollbar && x >= page.w - 12) { int thumb = top * h / page.h; p = y >= thumb && y < thumb + 60 ? 0xFF888888 : 0xFFEEEEEE; }
        }
    return view;
}

static void TestStitching()
{
    struct Case { const char* name; int header, footer; bool scrollbar, list; } cases[] =
    {
        { "plain", 0, 0, false, false }, { "scrollbar", 0, 0, true, false }, { "sticky header", 60, 0, true, false },
        { "header and footer", 60, 48, true, false }, { "list", 0, 0, false, true }, { "list with header", 60, 0, true, true },
    };
    for (auto& c : cases)
    {
        const int w = 640, h = 480, total = 3000;
        Page page = Article(w, total, 7, c.list);
        int steps[] = { 100, 300, 300, 290, 300, 300, 300, 300, 300 }, top = 0;
        auto first = View(page, 0, h, c.header, c.footer, c.scrollbar);
        Stitcher stitcher(first.data(), w, h);
        for (int step : steps)
        {
            int next = std::min(top + step, total - h);
            auto view = View(page, next, h, c.header, c.footer, c.scrollbar);
            int gained = stitcher.Add(view.data(), step);
            if (gained != next - top) printf("  %s: moved %d, got %d\n", c.name, next - top, gained);
            CHECK(gained == next - top);
            top = next;
        }
        auto end = View(page, top, h, c.header, c.footer, c.scrollbar);
        CHECK(stitcher.Add(end.data(), 300) == Stitcher::Still);
        CHECK(stitcher.Height() == top + h);
        // Everything between header and footer must be the page itself, pixel for pixel.
        ImageRef out = stitcher.ToImage();
        int wrong = 0;
        for (int y = c.header; y < out->h - c.footer; y++)
            for (int x = 0; x < w - 40; x++) wrong += out->Row(y)[x] != page.px[(size_t)y * w + x];
        if (wrong) printf("  %s: %d wrong pixels\n", c.name, wrong);
        CHECK(wrong == 0);
    }
    {   // The end of a page, where only the scrollbar still redraws itself
        Page page = Article(640, 480, 5, false);
        Stitcher ending(page.px.data(), 640, 480);
        std::vector<Argb> again = page.px;
        for (int y = 60; y < 420; y++) for (int x = 628; x < 640; x++) again[(size_t)y * 640 + x] = 0xFF777777 + y;
        CHECK(ending.Add(again.data(), 300) == Stitcher::Still && ending.Height() == 480);
    }
    {   // The window's title bar changes colour half way, because it lost the keyboard
        Page page = Article(640, 2000, 5, false);
        auto first = View(page, 0, 480, 0, 0, false), same = first, next = View(page, 200, 480, 0, 0, false);
        for (int i = 0; i < 30 * 640; i++) { first[i] = 0xFF101010 + i % 640; same[i] = next[i] = 0xFF303030 + i % 640; }
        Stitcher window(first.data(), 640, 480);
        CHECK(window.Add(same.data(), 200) == Stitcher::Still);
        CHECK(window.Add(next.data(), 200) == 200 && window.Height() == 680);
    }
    Page a = Article(640, 480, 1, false), b = Article(640, 480, 99, false);
    Stitcher unrelated(a.px.data(), 640, 480);
    CHECK(unrelated.Add(b.px.data()) == Stitcher::Lost);
    CHECK(unrelated.Height() == 480);
}

// ---------------------------------------------------------------- sound

// Every frame of the fake sound carries the time it belongs to, so any frame in the wrong place shows itself.
static float ToneAt(int64_t frame) { return frame < 0 ? 0 : (float)((frame % 4800) + 1) / 4801.f; }

static void Feed(SoundTrack& track, int64_t trueFrame, int frames, int64_t at, int missing = 0)
{
    std::vector<float> packet(frames * 2);
    for (int i = 0; i < frames; i++) packet[i * 2] = packet[i * 2 + 1] = ToneAt(trueFrame + i);
    track.Add(packet.data(), frames, at, missing);
}

static void TestSound()
{
    auto take = [](SoundTrack& track, int frames) { std::vector<float> out(frames * 2); track.MixInto(out.data(), frames); return out; };
    {   // Packets with jittery times join without a seam
        SoundTrack track;
        uint32_t seed = 3;
        for (int i = 0; i < 100; i++) Feed(track, i * 480, 480, i * 480 + (int)(Next(seed) % 60) - 30);
        auto out = take(track, 48000);
        int wrong = 0, offset = 0;
        for (int d = 0; d < 40; d++) if (out[(1000 + d) * 2] == ToneAt(1000)) offset = d;
        for (int i = 100; i < 47000; i++) wrong += out[(i + offset) * 2] != ToneAt(i);
        CHECK(wrong == 0 && offset <= 30);
    }
    {   // A PC that falls silent sends nothing. What plays afterwards must still land at its own time
        SoundTrack track;
        Feed(track, 0, 4800, 0);
        Feed(track, 96000, 4800, 96000);
        track.Add(nullptr, 4800, 100800);
        Feed(track, 105600, 4800, 105600);
        auto out = take(track, 110400);
        CHECK(out[4799 * 2] == ToneAt(4799) && out[4800 * 2] == 0 && out[95999 * 2] == 0 && out[96000 * 2] == ToneAt(96000));
        CHECK(out[101000 * 2] == 0 && out[105600 * 2] == ToneAt(105600) && out[110399 * 2 + 1] == ToneAt(110399));
    }
    {   // Stamps that wobble by 5 ms, and a packet lost half way: nothing may shift, the hole stays a hole
        SoundTrack track;
        const int wobble[] = { 0, -190, 50, 240, -160, 100 };
        for (int i = 0; i < 300; i++)
            if (i != 150) Feed(track, i * 480, 480, i * 480 + wobble[i % 6], i == 151 ? 480 : 0);
        auto out = take(track, 300 * 480);
        int wrong = 0;
        for (int i = 0; i < 300 * 480; i++) wrong += out[i * 2] != (i / 480 == 150 ? 0 : ToneAt(i));
        CHECK(wrong == 0);
    }
    for (int rate : { 16000, 44100, 48000, 96000 }) // lost packets are found whatever rate the device counts in
    {
        HoleFinder holes;
        int found = 0, wrong = 0;
        for (int i = 0; i < 400; i++)
        {
            if (i == 200 || i == 201 || i == 300) continue;
            int missing = holes.Before((uint64_t)((int64_t)i * 480 * rate / 48000), 480);
            if (i == 202) found += abs(missing - 960) < 5;
            else if (i == 301) found += abs(missing - 480) < 5;
            else wrong += missing != 0;
        }
        CHECK(found == 2 && wrong == 0);
    }
    {   // One odd small step, as real devices report now and then, must not turn every later packet into a hole
        HoleFinder holes;
        uint64_t position = 0;
        int wrong = 0;
        const int steps[] = { 212, 160, 160, 160, 160, 20, 300, 160, 160, 160, 1, 319, 160, 160, 160, 160, 160, 160, 160, 160 };
        for (int step : steps) wrong += holes.Before(position += step, 480) > 480;
        for (int i = 0; i < 50; i++) wrong += holes.Before(position += 160, 480) != 0;
        CHECK(wrong == 0);
    }
    {   // Whatever nonsense a device reports, the sound comes back within a moment and in the right place
        SoundTrack track;
        for (int i = 0; i < 400; i++)
        {
            int64_t at = i * 480;
            int missing = i >= 100 && i < 110 ? 1440 : 0; // holes that never were
            if (i == 200) at += 90000;                    // a stamp two seconds in the future
            Feed(track, i * 480, 480, at, missing);
        }
        auto out = take(track, 400 * 480);
        int lost = 0, misplaced = 0;
        for (int i = 0; i < 400 * 480; i++) { lost += out[i * 2] == 0; misplaced += out[i * 2] != 0 && fabsf(out[i * 2] - ToneAt(i)) > 0.001f; }
        if (lost > 6240 || misplaced > 480) printf("  %d frames lost, %d misplaced\n", lost, misplaced);
        CHECK(lost <= 13 * 480 && misplaced <= 480);
    }
    for (int ppm : { 100, -100, 300 }) // a microphone whose clock is a little off, for ten minutes
    {
        SoundTrack track;
        int64_t worst = 0, sent = 0;
        for (int packet = 0; packet < 60000; packet++, sent += 480)
        {
            int64_t real = sent + sent * ppm / 1000000; // where this sound truly belongs
            Feed(track, real, 480, real);
            if (packet < 20) continue;
            float got = take(track, 480)[0];
            int64_t due = (int64_t)(packet - 20) * 480, off = llabs((int64_t)lroundf(got * 4801) - 1 - due % 4800);
            worst = std::max(worst, std::min(off, 4800 - off));
        }
        if (worst > 500) printf("  %d ppm: %lld frames off\n", ppm, worst);
        CHECK(worst <= 500); // about 10 ms, however long it runs
    }
    {   // The same moment twice, sound from before the start, and sound that comes too late
        SoundTrack track;
        Feed(track, -480, 960, -480);
        Feed(track, 480, 9600, 480);
        Feed(track, 4800, 4800, 4800);
        Feed(track, 10080, 480, 10080);
        auto out = take(track, 10560);
        int wrong = 0;
        for (int i = 0; i < 10560; i++) wrong += out[i * 2] != ToneAt(i);
        CHECK(wrong == 0);
        Feed(track, 5000, 480, 5000); // over 50 ms late
        CHECK(take(track, 480)[0] == 0);
    }
    {   // Both sources at full volume stay inside the range and in order
        SoundTrack a, b;
        std::vector<float> loud(960, 1.f), out(960);
        a.Add(loud.data(), 480, 0);
        b.Add(loud.data(), 480, 0);
        a.MixInto(out.data(), 480);
        b.MixInto(out.data(), 480);
        CHECK(out[0] == 2.f && ToPcm(out[0]) > 32000 && ToPcm(-out[0]) < -32000);
        CHECK(ToPcm(0) == 0 && ToPcm(0.5f) == 16384 && ToPcm(0.9f) > ToPcm(0.8f) && ToPcm(1.5f) >= ToPcm(1.f) && ToPcm(100) <= 32767);
    }
    printf("  PC sound %s, microphone %s (opened, not listened to)\n", ProbeSound(Source::Pc) == SoundProblem::None ? "ready" : "unavailable",
        ProbeSound(Source::Mic) == SoundProblem::None ? "ready" : "unavailable");
}

// ---------------------------------------------------------------- a made-up desktop to capture

ImageRef Desktop(int w, int h, float scale)
{
    Surface s;
    s.Create(w, h);
    auto px = [&](float v) { return (int)(v * scale); };
    s.Begin();
    s.Fill(Box(0, 0, w, h), 0xFF1F5E7A);
    for (int i = 0; i < 9; i++) s.Fill(Box(px(120.f * i), px(40.f * i), px(420), px(260)), 0xFF1F5E7A + i * 0x050603);
    auto window = [&](RECT r, const wchar_t* title, Argb body)
    {
        s.Fill(r, 0xFFFFFFFF);
        s.Fill({ r.left, r.top, r.right, r.top + px(36) }, 0xFFF0F0EE);
        s.Write(title, { r.left + px(14), r.top, r.right, r.top + px(36) }, 13 * scale, 0xFF222222);
        s.Fill({ r.left, r.top + px(36), r.right, r.bottom }, body);
        s.Frame(r, 0xFF9A9A93);
    };
    RECT a = Box(px(140), px(90), px(860), px(520)), b = Box(px(1060), px(260), px(380), px(380));
    window(a, L"Quarterly report", 0xFFFFFFFF);
    s.Write(L"Revenue grew in every region", Box(a.left + px(32), a.top + px(56), px(700), px(44)), 26 * scale, 0xFF1A1A1A);
    const wchar_t* lines[] = { L"North sold 1,204 units, up from 988 in spring.", L"Send invoices to billing@example.com before Friday.", L"Card on file: 4242 4242 4242 4242",
        L"\u0627\u0644\u0645\u0628\u064A\u0639\u0627\u062A \u0627\u0631\u062A\u0641\u0639\u062A \u0641\u064A \u0643\u0644 \u0645\u0646\u0637\u0642\u0629" };
    for (int i = 0; i < 4; i++) s.Write(lines[i], Box(a.left + px(32), a.top + px(110.f + 34 * i), px(560), px(30)), 15 * scale, 0xFF444444);
    int bars[] = { 90, 130, 110, 170, 150, 200 };
    for (int i = 0; i < 6; i++) s.Fill(Box(a.left + px(32.f + 74 * i), a.bottom - px(24.f + bars[i]), px(52), px((float)bars[i])), i == 5 ? 0xFF2E9E5B : 0xFFB9D8C4);
    window(b, L"Notes", 0xFFFFF7D6);
    s.Write(L"Ask design for the new cover", Box(b.left + px(20), b.top + px(56), px(340), px(30)), 14 * scale, 0xFF554A10);
    s.End();
    return s.ToImage();
}

static bool SamePixels(const Image& a, const Image& b, RECT from)
{
    if (a.w != W(from) || a.h != H(from)) return false;
    for (int y = 0; y < a.h; y++) if (memcmp(a.Row(y), b.Row(from.top + y) + from.left, (size_t)a.w * 4)) return false;
    return true;
}

static void TestAutocopy()
{
    Rig rig(Mode::Area);
    std::vector<ImageRef> copies;
    rig.overlay.onCopy = [&](ImageRef image) { copies.push_back(image); return true; };
    rig.overlay.Autocopy();
    CHECK(copies.empty()); // nothing chosen yet
    rig.DragFrom({ 160, 130 }, { 700, 420 });
    CHECK(rig.overlay.stage == Overlay::Stage::Ready && !rig.overlay.copied);
    rig.overlay.Autocopy(); // what the window does by itself a moment later
    CHECK(copies.size() == 1 && SamePixels(*copies[0], *rig.desktop, { 160, 130, 700, 420 }) && rig.overlay.copied);
    rig.Picture(L"overlay-9-copied");
    rig.overlay.Drag({ 300, 300 }, false); // merely pointing changes nothing
    rig.overlay.KeyDown('A', false, false); // nor does picking up a tool
    CHECK(rig.overlay.copied);
    rig.DragFrom({ 300, 300 }, { 500, 350 });
    CHECK(!rig.overlay.copied); // but an arrow does
    rig.overlay.Autocopy();
    CHECK(copies.size() == 2 && rig.overlay.copied && !SamePixels(*copies[1], *rig.desktop, { 160, 130, 700, 420 }));
    rig.overlay.KeyDown('Z', true, false);
    CHECK(!rig.overlay.copied);
    rig.overlay.Autocopy();
    CHECK(copies.size() == 3 && SamePixels(*copies[2], *rig.desktop, { 160, 130, 700, 420 })); // undone, so plain again
    rig.overlay.KeyDown('V', false, false);
    rig.overlay.KeyDown('V', false, false);
    rig.DragFrom({ 700, 420 }, { 720, 440 });
    CHECK(!rig.overlay.copied);
    rig.overlay.Autocopy();
    CHECK(copies.size() == 4 && copies[3]->w == 560 && copies[3]->h == 310);
    rig.overlay.KeyDown('T', false, false);
    rig.overlay.Down({ 300, 300 });
    rig.overlay.Up({ 300, 300 }, false);
    rig.overlay.Type(L'a');
    rig.overlay.Autocopy();
    CHECK(copies.size() == 4); // not in the middle of typing
    rig.overlay.KeyDown(VK_ESCAPE, false, false);
    rig.overlay.Autocopy();
    CHECK(copies.size() == 5);
    rig.overlay.KeyDown(VK_ESCAPE, false, false);
    CHECK(rig.finish == Finish::Cancel && rig.count == 1); // closing leaves the last copy where it is
}

// A window laid out like File Explorer: strip, tree, list with groups and rows, status line
static void TestParts()
{
    auto same = [](RECT a, RECT b) { return EqualRect(&a, &b) != 0; };
    const RECT window = Box(140, 90, 860, 520), strip = Box(140, 90, 860, 110), tree = Box(140, 200, 200, 380), list = Box(340, 200, 660, 380),
        group = Box(340, 230, 660, 100), row = Box(350, 235, 400, 24), status = Box(140, 580, 860, 30), screen = Box(0, 0, 1600, 900);
    std::vector<Part> parts = { { kFolder, Box(142, 92, 856, 516), true }, { kFolder, strip, true }, { kFolder, tree, true, true }, { kFolder, list, true }, { kFolder, Box(341, 201, 658, 378), false, true },
        { kFolder, group }, { kFolder, row }, { kFolder, status, true }, { kFolder, Box(340, 560, 900, 900), true }, { (HWND)(ULONG_PTR)0x7FFFFFF2, Box(150, 210, 150, 150), true } };
    auto at = [&](Overlay& o, int x, int y) { o.Drag({ x, y }, false); return o.Pointed(); };
    {
        Rig rig(Mode::Area);
        CHECK(same(at(rig.overlay, 200, 400), window)); // nothing known yet, so the window
        CHECK(rig.overlay.Learn(parts) && !rig.overlay.Learn(parts));
        CHECK(same(at(rig.overlay, 960, 100), window)); // by the close button
        CHECK(same(at(rig.overlay, 900, 150), strip));
        CHECK(same(at(rig.overlay, 200, 400), tree));
        rig.Picture(L"overlay-10-panel");
        CHECK(same(at(rig.overlay, 500, 400), list));
        CHECK(same(at(rig.overlay, 500, 245), list)); // a row is one turn of the wheel or two away, not in the way
        CHECK(same(at(rig.overlay, 200, 600), window)); // a thin status line is not a panel
        CHECK(same(at(rig.overlay, 1300, 800), screen));
        // The wheel: down for smaller, up for bigger, all the way to the screen
        at(rig.overlay, 500, 245);
        rig.overlay.Wheel(-1);
        CHECK(same(rig.overlay.Pointed(), group));
        rig.overlay.Wheel(-1);
        CHECK(same(rig.overlay.Pointed(), row));
        rig.overlay.Wheel(-3);
        CHECK(same(rig.overlay.Pointed(), row));
        CHECK(same(at(rig.overlay, 700, 250), row));  // kept while the pointer is in it
        CHECK(same(at(rig.overlay, 700, 400), list)); // and forgotten after
        rig.overlay.Wheel(1);
        CHECK(same(rig.overlay.Pointed(), window));
        CHECK(same(at(rig.overlay, 200, 400), window));
        rig.overlay.Wheel(9);
        CHECK(same(rig.overlay.Pointed(), screen));
        CHECK(same(at(rig.overlay, 1200, 400), Box(1060, 260, 380, 380))); // another window starts afresh
        // A click takes what is outlined, with only the corners that are the window's own rounded
        at(rig.overlay, 900, 150);
        rig.overlay.Down({ 900, 150 });
        rig.overlay.Up({ 900, 150 }, false);
        CHECK(same(rig.overlay.selection, strip));
        rig.overlay.Complete(Finish::Copy);
        CHECK(rig.result && rig.result->w == 860 && rig.result->h == 110 && rig.result->alpha);
        if (rig.result) CHECK(rig.result->Row(0)[0] >> 24 < 64 && rig.result->Row(0)[859] >> 24 < 64 && rig.result->Row(109)[0] >> 24 == 255 && rig.result->Row(109)[859] >> 24 == 255);
    }
    {   // An app built on a web page: the side bar and the rest count as panels, a centred column of text or a card does not
        Rig rig(Mode::Area);
        const RECT page = Box(140, 130, 860, 480), bar = Box(140, 130, 220, 480), rest = Box(360, 130, 640, 480), text = Box(420, 130, 500, 480), card = Box(420, 200, 500, 120);
        rig.overlay.Learn({ { kFolder, page, true }, { kFolder, bar }, { kFolder, rest }, { kFolder, text }, { kFolder, card } });
        CHECK(same(at(rig.overlay, 200, 400), bar) && same(at(rig.overlay, 600, 250), rest) && same(at(rig.overlay, 380, 500), rest));
        at(rig.overlay, 600, 250);
        rig.overlay.Wheel(-1);
        CHECK(same(rig.overlay.Pointed(), text));
        rig.overlay.Wheel(-1);
        CHECK(same(rig.overlay.Pointed(), card));
    }
    {   // What is outlined is what is taken, even if more has been found out between the press and the release
        Rig rig(Mode::Area);
        rig.overlay.Learn({ { kFolder, list, true } });
        at(rig.overlay, 500, 245);
        rig.overlay.Down({ 500, 245 });
        rig.overlay.Learn({ { kFolder, group, true } });
        rig.overlay.Up({ 501, 246 }, false);
        CHECK(same(rig.overlay.selection, list));
        rig.overlay.RightClick(); // never mind
        CHECK(same(at(rig.overlay, 502, 246), group));
    }
    {   // Screens to the left of the main one have negative positions
        std::vector<Screen> two = { { Box(-1600, 0, 1600, 900), Box(-1600, 0, 1600, 852), 1, false }, { Box(0, 0, 800, 600), Box(0, 0, 800, 552), 1, true } };
        Overlay o(Mode::Area, [](Finish, ImageRef, RECT, Argb) {});
        o.Load(Desktop(2400, 900, 1), two, { { Box(-1400, 100, 800, 500), true, kFolder, 32 } }, { -1000, 300 });
        o.Learn({ { kFolder, Box(-1400, 200, 200, 400), true } }, { -1600, 0 });
        CHECK(same(at(o, 300, 400), Box(200, 200, 200, 400)) && same(at(o, 700, 400), Box(200, 100, 800, 500)) && same(at(o, 2000, 300), Box(1600, 0, 800, 600)));
    }
    {   // Tight and turned round: Arabic, dark, 150%, a narrow upright screen, a panel in its corner
        settings.arabic = settings.dark = settings.copyRightAway = true;
        Rig rig(Mode::Area, 1.5f, 1080, 1920);
        rig.overlay.hint = true;
        rig.overlay.Learn({ { kFolder, Box(210, 183, 300, 400), true } });
        rig.overlay.FlipTools();
        CHECK(same(at(rig.overlay, 220, 200), Box(210, 183, 300, 400)));
        rig.Picture(L"worst-10-panel-portrait");
        settings.arabic = settings.dark = settings.copyRightAway = false;
    }
    {   // A whole page starts from what scrolls, however small the thing under the pointer
        Rig rig(Mode::LongPage);
        rig.overlay.Learn(parts);
        CHECK(same(at(rig.overlay, 500, 245), list) && same(at(rig.overlay, 200, 400), tree) && same(at(rig.overlay, 900, 150), window));
        Rig web(Mode::LongPage); // the bottom of a page is cut by the window's rounded corners, which would show at every join
        web.overlay.Learn({ { kFolder, Box(141, 130, 858, 479), true, true } });
        at(web.overlay, 500, 400);
        web.overlay.Down({ 500, 400 });
        web.overlay.Up({ 500, 400 }, false);
        CHECK(web.finish == Finish::LongPage && same(web.where, Box(142, 130, 856, 471)));
        Rig colour(Mode::PickColour);
        colour.overlay.Learn(parts);
        colour.overlay.Wheel(-1);
        CHECK(Empty(at(colour.overlay, 500, 245)));
    }
}

static void TestModes()
{
    {   // What the menu's tiles do to a capture screen that is already open
        Rig page(Mode::Area);
        page.overlay.SetMode(Mode::LongPage);
        page.DragFrom({ 200, 200 }, { 700, 500 });
        CHECK(page.finish == Finish::LongPage);
        Rig full(Mode::Area);
        full.overlay.TakeScreen();
        CHECK(full.overlay.stage == Overlay::Stage::Ready && W(full.overlay.selection) == 1600 && H(full.overlay.selection) == 900);
        Rig film(Mode::Area);
        film.overlay.SetMode(Mode::Video);
        film.overlay.TakeScreen(); // the whole screen, as a video
        CHECK(film.finish == Finish::Video && W(film.where) == 1600);
        Rig colour(Mode::Area);
        colour.overlay.SetMode(Mode::PickColour);
        colour.overlay.Render(Box(0, 0, 1600, 900));
        ImageRef seen = colour.overlay.back.ToImage();
        CHECK(seen->Row(500)[700] == colour.desktop->Row(500)[700]); // true colours while picking one
        Command asked = Command::None;
        Rig keys(Mode::Area);
        keys.overlay.onKey = [&](Command c) { asked = c; };
        keys.overlay.KeyDown('4', false, false);
        CHECK(asked == Command::CopyText);
        keys.overlay.KeyDown('7', false, false);
        CHECK(asked == Command::Video);
    }
    {   // The whole picture: dimmed screen, menu bottom right with the tile in use lit
        settings.copyRightAway = true; // as it comes
        Rig rig(Mode::Area);
        rig.overlay.hint = true;
        rig.overlay.Learn({ { kFolder, Box(156, 370, 454, 232), true } }); // the chart
        rig.overlay.Drag({ 520, 410 }, false);
        rig.overlay.Render(Box(0, 0, 1600, 900));
        for (auto& look : { std::pair<Command, const wchar_t*>{ Command::Area, L"screen-1" }, { Command::Video, L"screen-2-video" }, { Command::LongPage, L"screen-3-page" } })
        {
            rig.overlay.SetMode(look.first == Command::LongPage ? Mode::LongPage : Mode::Area);
            rig.overlay.Render(Box(0, 0, 1600, 900));
            Widget menu;
            menu.beside = true;
            menu.mode = look.first;
            menu.Render();
            ImageRef picture = menu.back.ToImage();
            RECT at = PlaceAtHome(Home(), menu.Size(), { Box(0, 0, 1600, 900), Box(0, 0, 1600, 852), 1, true });
            rig.overlay.back.Pixels([&](Argb* px, int stride) { for (int y = 0; y < picture->h; y++) memcpy(px + (size_t)(at.top + y) * stride + at.left, picture->Row(y), (size_t)picture->w * 4); });
            Shot(rig.overlay.back, look.second);
        }
        settings.arabic = true;
        rig.overlay.SetMode(Mode::Area);
        rig.overlay.FlipTools();
        rig.overlay.Render(Box(0, 0, 1600, 900));
        Widget menu;
        menu.beside = true;
        menu.Render();
        ImageRef picture = menu.back.ToImage();
        rig.overlay.back.Pixels([&](Argb* px, int stride) { for (int y = 0; y < picture->h; y++) memcpy(px + (size_t)(540 + y) * stride + 1224, picture->Row(y), (size_t)picture->w * 4); });
        Shot(rig.overlay.back, L"screen-4-arabic");
        settings.arabic = false;
    }
}

static void TestOverlay()
{
    {   // Hover, then a plain click takes the whole window, with see-through rounded corners
        Rig rig(Mode::Area);
        rig.overlay.hint = true;
        rig.overlay.Drag({ 420, 330 }, false);
        rig.Picture(L"overlay-1-hover");
        // Everything is dimmed until something is selected, what the pointer is on a little less
        const Argb plain = rig.desktop->Row(500)[700];
        ImageRef seen = rig.overlay.back.ToImage();
        CHECK(plain == 0xFFFFFFFF && (seen->Row(500)[700] & 255) > 200 && (seen->Row(500)[700] & 255) < 235 && (seen->Row(400)[1300] & 255) < (rig.desktop->Row(400)[1300] & 255) * 7 / 10);
        rig.overlay.Down({ 420, 330 });
        rig.overlay.Up({ 420, 330 }, false);
        CHECK(rig.overlay.stage == Overlay::Stage::Ready);
        CHECK(W(rig.overlay.selection) == 860 && H(rig.overlay.selection) == 520);
        rig.overlay.KeyDown(VK_RETURN, false, false);
        CHECK(rig.finish == Finish::Copy && rig.result && rig.result->alpha);
        CHECK((rig.result->Row(0)[0] >> 24) == 0 && (rig.result->Row(100)[100] >> 24) == 255);
    }
    {   // A dragged area comes back exactly as it was on screen
        Rig rig(Mode::Area);
        rig.DragFrom({ 160, 130 }, { 700, 420 });
        CHECK(rig.overlay.stage == Overlay::Stage::Ready);
        rig.Picture(L"overlay-2-selected");
        rig.overlay.KeyDown('C', true, false);
        CHECK(rig.finish == Finish::Copy && !rig.result->alpha);
        CHECK(SamePixels(*rig.result, *rig.desktop, { 160, 130, 700, 420 }));
        CHECK(rig.where.left == 160 && rig.where.bottom == 420);
        rig.overlay.KeyDown(VK_ESCAPE, false, false);
        CHECK(rig.count == 1); // finishing happens once
    }
    {   // Nudging, resizing and moving
        Rig rig(Mode::Area);
        rig.DragFrom({ 200, 200 }, { 500, 400 });
        rig.overlay.KeyDown(VK_RIGHT, false, false);
        rig.overlay.KeyDown(VK_DOWN, false, true);
        CHECK(rig.overlay.selection.left == 201 && rig.overlay.selection.top == 210);
        rig.overlay.KeyDown(VK_RIGHT, true, true);
        CHECK(W(rig.overlay.selection) == 310);
        rig.DragFrom({ 511, 410 }, { 561, 460 });
        CHECK(W(rig.overlay.selection) == 360 && H(rig.overlay.selection) == 250);
        rig.DragFrom({ 300, 300 }, { 310, 320 });
        CHECK(rig.overlay.selection.left == 211 && rig.overlay.selection.top == 230);
        rig.DragFrom({ 300, 300 }, { -4000, -4000 }); // never leaves the screen
        CHECK(rig.overlay.selection.left == 0 && rig.overlay.selection.top == 0 && W(rig.overlay.selection) == 360);
    }
    {   // Every tool, undo, redo, text in two directions
        Rig rig(Mode::Area);
        rig.overlay.Down({ 420, 330 });
        rig.overlay.Up({ 420, 330 }, false);
        rig.overlay.KeyDown('B', false, false);
        rig.DragFrom({ 168, 270 }, { 470, 298 });
        rig.overlay.KeyDown('H', false, false);
        rig.DragFrom({ 176, 215 }, { 400, 215 }, true);
        rig.overlay.KeyDown('R', false, false);
        rig.DragFrom({ 530, 380 }, { 612, 600 });
        rig.overlay.KeyDown('A', false, false);
        rig.DragFrom({ 760, 330 }, { 630, 400 });
        rig.overlay.KeyDown('N', false, false);
        rig.DragFrom({ 150, 166 }, { 152, 168 });
        rig.DragFrom({ 150, 216 }, { 152, 218 });
        CHECK(rig.overlay.shapes.size() == 6 && rig.overlay.shapes.back().number == 2);
        rig.overlay.KeyDown('T', false, false);
        rig.overlay.KeyDown('2', false, false);
        rig.overlay.Down({ 700, 300 });
        rig.overlay.Up({ 700, 300 }, false);
        for (wchar_t c : wstring(L"Best month yes")) rig.overlay.Type(c);
        rig.overlay.Type(8);
        rig.overlay.Type(L't');
        rig.overlay.KeyDown(VK_ESCAPE, false, false);
        CHECK(rig.count == 0); // Esc ends the typing first
        CHECK(rig.overlay.shapes.back().text == L"Best month yet");
        rig.overlay.Down({ 930, 500 });
        rig.overlay.Up({ 930, 500 }, false);
        for (wchar_t c : wstring(L"\u0623\u0641\u0636\u0644 \u0634\u0647\u0631")) rig.overlay.Type(c);
        rig.overlay.KeyDown(VK_ESCAPE, false, false);
        CHECK(LabelBox(rig.overlay.shapes.back()).right == 930); // Arabic grows leftwards from the click
        rig.Picture(L"overlay-3-markup");
        size_t total = rig.overlay.shapes.size();
        rig.overlay.KeyDown('Z', true, false);
        CHECK(rig.overlay.shapes.size() == total - 1);
        rig.overlay.KeyDown('Y', true, false);
        CHECK(rig.overlay.shapes.size() == total);
        rig.overlay.KeyDown('V', false, false);
        rig.overlay.Down({ 612, 500 }); // pick up the rectangle by its edge
        rig.overlay.Drag({ 632, 510 }, false);
        rig.overlay.Up({ 632, 510 }, false);
        CHECK(rig.overlay.shapes[2].points[1].x == 632 && rig.overlay.shapes[2].points[1].y == 610);
        rig.Picture(L"overlay-4-moving");
        rig.overlay.KeyDown('Z', true, false);
        CHECK(rig.overlay.shapes[2].points[1].x == 612);
        rig.overlay.KeyDown('S', true, false);
        CHECK(rig.finish == Finish::Save && rig.result);
        // The card number is gone from the final picture
        bool hidden = false;
        for (int x = 40; x < 280 && !hidden; x++) hidden = rig.result->Row(195)[x] != rig.desktop->Row(285)[x + 140];
        CHECK(hidden);
    }
    {   // An empty label leaves nothing behind
        Rig rig(Mode::Area);
        rig.DragFrom({ 200, 200 }, { 900, 500 });
        rig.overlay.KeyDown('T', false, false);
        rig.overlay.Down({ 400, 300 });
        rig.overlay.Up({ 400, 300 }, false);
        rig.overlay.Down({ 500, 350 });
        rig.overlay.Up({ 500, 350 }, false);
        CHECK(rig.overlay.shapes.empty());
        rig.overlay.KeyDown('Z', true, false);
        CHECK(rig.overlay.shapes.empty());
    }
    {   // Colour, text and long page hand back straight away
        Rig rig(Mode::PickColour);
        rig.overlay.hint = true;
        rig.overlay.Drag({ 1200, 500 }, false);
        rig.Picture(L"overlay-5-colour");
        rig.overlay.Down({ 1200, 500 });
        rig.overlay.Up({ 1200, 500 }, false);
        CHECK(rig.finish == Finish::Colour && (rig.colour & 0xFFFFFF) == 0xFFF7D6);
        Rig text(Mode::CopyText);
        text.DragFrom({ 160, 180 }, { 700, 320 });
        CHECK(text.finish == Finish::Text && text.result && text.result->w == 540);
        Rig page(Mode::LongPage);
        page.DragFrom({ 160, 180 }, { 700, 320 });
        CHECK(page.finish == Finish::LongPage && H(page.where) == 140);
        Rig clicked(Mode::LongPage); // a clicked window is taken without its rounded corners
        clicked.overlay.Drag({ 420, 330 }, false);
        clicked.overlay.Down({ 420, 330 });
        clicked.overlay.Up({ 420, 330 }, false);
        CHECK(clicked.finish == Finish::LongPage && W(clicked.where) == 858 && H(clicked.where) == 512);
        Rig film(Mode::Video);
        film.overlay.hint = true;
        film.overlay.Drag({ 420, 330 }, false);
        CHECK(film.overlay.Waiting());
        film.Picture(L"overlay-8-video");
        film.overlay.Down({ 420, 330 });
        CHECK(!film.overlay.Waiting()); // a press in progress is not thrown away by the shortcut
        film.overlay.Up({ 420, 330 }, false);
        CHECK(film.finish == Finish::Video && W(film.where) == 860 && !film.result);
    }
    {   // "Just copy" skips the tools, unless Ctrl asks for them: held while letting go, or tapped at any time before
        settings.copyRightAway = true;
        Rig rig(Mode::Area);
        rig.DragFrom({ 160, 130 }, { 700, 420 });
        CHECK(rig.finish == Finish::Copy && rig.result);
        Rig holding(Mode::Area), tapped(Mode::Area), changedMind(Mode::Area), text(Mode::CopyText);
        holding.overlay.Drag({ 160, 130 }, false);
        holding.overlay.Down({ 160, 130 });
        holding.overlay.Drag({ 700, 420 }, false);
        holding.overlay.Up({ 700, 420 }, true);
        CHECK(!holding.count && holding.overlay.stage == Overlay::Stage::Ready && !holding.overlay.items.empty());
        tapped.overlay.FlipTools();
        tapped.Picture(L"overlay-9-ctrl");
        tapped.DragFrom({ 160, 130 }, { 700, 420 });
        CHECK(!tapped.count && tapped.overlay.stage == Overlay::Stage::Ready);
        changedMind.overlay.FlipTools();
        changedMind.overlay.FlipTools();
        changedMind.DragFrom({ 160, 130 }, { 700, 420 });
        CHECK(changedMind.finish == Finish::Copy && changedMind.count == 1);
        text.overlay.FlipTools(); // has no tools to show
        text.DragFrom({ 160, 180 }, { 700, 320 });
        CHECK(text.finish == Finish::Text);
        settings.copyRightAway = false;
        Rig direct(Mode::Area);
        direct.overlay.FlipTools();
        direct.DragFrom({ 160, 130 }, { 700, 420 });
        CHECK(direct.finish == Finish::Copy);
    }
    {   // Toolbar buttons, on a selection with no room under or over it, at 150% and in Arabic
        settings.arabic = settings.dark = true;
        Rig rig(Mode::Area, 1.5f, 2400, 1350);
        rig.DragFrom({ 4, 4 }, { 2396, 1346 });
        for (auto& item : rig.overlay.items) CHECK(item.r.left >= 0 && item.r.right <= 2400 && item.r.top >= 0 && item.r.bottom <= 1350);
        rig.Press((int)Tool::Arrow);
        CHECK(rig.overlay.tool == Tool::Arrow);
        rig.DragFrom({ 700, 700 }, { 1000, 500 });
        CHECK(rig.overlay.shapes.size() == 1);
        rig.Picture(L"overlay-6-arabic-dark-150");
        settings.arabic = settings.dark = false;
    }
    {   // A tiny selection in the corner still gets a full toolbar on screen
        Rig rig(Mode::Area);
        rig.DragFrom({ 1580, 880 }, { 1598, 898 });
        for (auto& item : rig.overlay.items) CHECK(item.r.left >= 0 && item.r.right <= 1600 && item.r.top >= 0 && item.r.bottom <= 900);
        rig.Picture(L"overlay-7-tiny-corner");
    }
}

// ---------------------------------------------------------------- the rest

// An empty snipt.ini beside the exe makes it portable, and must hold any folder name.
static void TestSettings()
{
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    wstring ini(exe);
    ini = ini.substr(0, ini.find_last_of(L'\\')) + L"\\snipt-test-" + std::to_wstring(GetCurrentProcessId()) + L".ini";
    HANDLE file = CreateFileW(ini.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) { CHECK(!"could not make a settings file"); return; }
    CloseHandle(file);
    const Settings before = settings;
    settings.Load();
    CHECK(settings.replaceSnippingTool && settings.copyRightAway && settings.widgetKey == MAKELONG(VK_SNAPSHOT, MOD_CONTROL));
    CHECK(settings.folder.size() > 6 && settings.folder.substr(settings.folder.size() - 6) == L"\\Snipt");
    settings.folder = L"D:\\صور\\Zrzuty łódź";
    settings.arabic = settings.jpg = true;
    settings.areaKey = MAKELONG('4', MOD_CONTROL | MOD_SHIFT);
    settings.Save();
    settings = Settings();
    settings.Load();
    CHECK(settings.folder == L"D:\\صور\\Zrzuty łódź");
    CHECK(settings.arabic && settings.jpg && settings.areaKey == MAKELONG('4', MOD_CONTROL | MOD_SHIFT));
    settings = before;
    DeleteFileW(ini.c_str());
}

static void TestPieces()
{
    CHECK(KeyName(MAKELONG(VK_SNAPSHOT, MOD_CONTROL)) == L"Ctrl+PrtSc");
    CHECK(KeyName(MAKELONG('S', MOD_WIN | MOD_SHIFT)) == L"Win+Shift+S");
    CHECK(ReadsRightToLeft(L"12 \u0645\u0631\u062D\u0628\u0627") && !ReadsRightToLeft(L"Hello \u0645\u0631\u062D\u0628\u0627") && !ReadsRightToLeft(L"123"));
    for (int i = 0; i < (int)S::Count; i++)
        for (bool arabic : { false, true }) { settings.arabic = arabic; const wchar_t* text = L((S)i); CHECK(text && *text); }
    settings.arabic = false;

    // Versions and fingerprints
    CHECK(Newer(L"1.0.1", L"1.0.0") && Newer(L"v1.10.0", L"1.9.9") && Newer(L"2.0", L"1.99.99") && !Newer(L"1.0.0", L"1.0.0") && !Newer(L"0.9.9", L"1.0.0"));
    CHECK(Newer(L"1.4.0-test.1", L"1.3.9") && Newer(L"1.4.0-test.10", L"1.4.0-test.9") && Newer(L"1.4.0", L"1.4.0-test.10") && !Newer(L"1.4.0-test.10", L"1.4.0"));
    CHECK(!Newer(L"", L"1.0.0") && !Newer(L"latest", L"1.0.0"));
    CHECK(Sha256({ 'a', 'b', 'c' }) == L"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");

    // Where the menu shows up
    const Screen left = { Box(0, 0, 2560, 1440), Box(0, 0, 2560, 1392), 1, true }, right = { Box(2560, 0, 1920, 1080), Box(2620, 0, 1860, 1080), 1.5f, false };
    const SIZE folded = { 360, 250 }, unfolded = { 360, 700 };
    RECT a1 = PlaceAtHome(Home(), folded, left), a2 = PlaceAtHome(Home(), folded, right);
    CHECK(a1.right == 2544 && a1.bottom == 1376 && a2.right == 4480 - 24 && a2.bottom == 1080 - 24); // bottom right of either screen
    for (POINT drop : { POINT{ 30, 40 }, POINT{ 2100, 60 }, POINT{ 100, 1100 }, POINT{ 2200, 1140 } })
    {
        RECT dropped = Box(drop.x, drop.y, 360, 250), back = PlaceAtHome(HomeOf(dropped, left), folded, left), open = PlaceAtHome(HomeOf(dropped, left), unfolded, left);
        CHECK(EqualRect(&back, &dropped)); // it comes back exactly where it was let go
        CHECK(open.left >= 0 && open.right <= 2560 && open.top >= 0 && open.bottom <= 1392 && (open.top == dropped.top || open.bottom == dropped.bottom));
        RECT there = PlaceAtHome(HomeOf(dropped, left), folded, right); // and in the same corner of the other screen
        CHECK(there.left >= 2620 && there.right <= 4480 && there.top >= 0 && there.bottom <= 1080);
    }

    // Video areas: even sides, one screen, big enough for an encoder, never off the edge
    std::vector<Screen> two = { { Box(0, 0, 2560, 1440), {}, 1, true }, { Box(2560, 0, 1920, 1080), {}, 1.5f, false } };
    struct { RECT ask; int w, h; } areas[] = { { Box(10, 10, 641, 361), 640, 360 }, { Box(5, 5, 3, 3), 160, 128 }, { Box(2000, 100, 1000, 500), 560, 500 },
        { Box(2559, 1439, 1, 1), 160, 128 }, { Box(0, 0, 4480, 1440), 2560, 1440 }, { Box(2560, 0, 1920, 1080), 1920, 1080 }, { Box(-900, -900, 10, 10), 2560, 1440 } };
    for (auto& a : areas)
    {
        RECT r = VideoArea(a.ask, two);
        if (W(r) != a.w || H(r) != a.h) printf("  asked %ldx%ld, got %dx%d\n", a.ask.right - a.ask.left, a.ask.bottom - a.ask.top, W(r), H(r));
        CHECK(W(r) == a.w && H(r) == a.h);
        CHECK((r.left >= 0 && r.right <= 2560 && r.bottom <= 1440) || (r.left >= 2560 && r.right <= 4480 && r.bottom <= 1080));
    }
    // The number on the button is the number of lines in the file
    struct { int w, h, lines, outW, outH; } sizes[] =
    {
        { 2560, 1440, 1080, 1920, 1080 }, { 2560, 1440, 1440, 2560, 1440 }, { 2560, 1440, 2160, 3840, 2160 }, { 1920, 1080, 2160, 3840, 2160 }, { 3840, 2160, 1080, 1920, 1080 },
        { 400, 300, 1080, 1440, 1080 }, { 860, 520, 1440, 2382, 1440 }, { 1080, 1920, 1080, 1080, 1920 }, { 1440, 2560, 2160, 2160, 3840 },
        { 3440, 1440, 2160, 4096, 1714 }, { 2560, 128, 1080, 4096, 204 }, { 160, 128, 2160, 2700, 2160 }, // past 4096 a side there is no H.264
    };
    for (auto& z : sizes)
    {
        SIZE got = VideoSize(z.w, z.h, z.lines);
        if (got.cx != z.outW || got.cy != z.outH) printf("  %dx%d at %d: got %ldx%ld\n", z.w, z.h, z.lines, got.cx, got.cy);
        CHECK(got.cx == z.outW && got.cy == z.outH && got.cx % 2 == 0 && got.cy % 2 == 0);
    }
    settings.videoLines = 0;
    CHECK(VideoLines({ Box(0, 0, 2560, 1440), {}, 1, true }) == 1440 && VideoLines({ Box(0, 0, 1366, 768), {}, 1, true }) == 1080 && VideoLines({ Box(0, 0, 2160, 3840), {}, 1, true }) == 2160);
    settings.videoLines = 1080;
    CHECK(VideoLines({ Box(0, 0, 3840, 2160), {}, 1, true }) == 1080);
    settings.videoLines = 0;

    // A shortcut that leads back to this exe
    wchar_t full[MAX_PATH], target[MAX_PATH] = L"", self[MAX_PATH];
    GetFullPathNameW((L"build\\test-" + std::to_wstring(GetCurrentProcessId()) + L".lnk").c_str(), MAX_PATH, full, nullptr);
    CHECK(WriteShortcut(full));
    GetModuleFileNameW(nullptr, self, MAX_PATH);
    ComPtr<IShellLinkW> link;
    ComPtr<IPersistFile> saved;
    CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&link));
    link.As(&saved);
    CHECK(SUCCEEDED(saved->Load(full, STGM_READ)) && SUCCEEDED(link->GetPath(target, MAX_PATH, nullptr, 0)) && !_wcsicmp(target, self));
    saved.Reset();
    DeleteFileW(full);

    // What the recogniser sees, left to right, becomes what a person reads
    auto seen = [](std::initializer_list<const wchar_t*> words) { std::vector<SeenWord> line; float x = 0; for (auto w : words) line.push_back({ x += 10, w }); return ReadingOrder(line); };
    CHECK(seen({ L"Send", L"it", L"by", L"9", L"am" }) == L"Send it by 9 am");
    CHECK(seen({ L"منطقة", L"كل", L"في", L"المبيعات" }) == L"المبيعات في كل منطقة");
    CHECK(seen({ L"جديد", L"Windows", L"11", L"تحديث" }) == L"تحديث Windows 11 جديد");
    CHECK(seen({ L"2026", L"ديسمبر", L"21" }) == L"21 ديسمبر 2026");
    CHECK(seen({ L"The", L"word", L"بكم", L"مرحبا", L"means", L"welcome" }) == L"The word مرحبا بكم means welcome");
    CHECK(seen({}) == L"");

    // PNG keeps every pixel
    Image image(37, 23);
    uint32_t seed = 5;
    for (int i = 0; i < 37 * 23; i++) image.px[i] = 0xFF000000 | Next(seed) >> 8;
    std::vector<BYTE> png = Encode(image, false);
    ComPtr<IWICStream> stream;
    ComPtr<IWICBitmapDecoder> decoder;
    ComPtr<IWICBitmapFrameDecode> frame;
    ComPtr<IWICBitmapSource> pixels;
    Wic()->CreateStream(&stream);
    stream->InitializeFromMemory(png.data(), (DWORD)png.size());
    CHECK(SUCCEEDED(Wic()->CreateDecoderFromStream(stream.Get(), nullptr, WICDecodeMetadataCacheOnDemand, &decoder)));
    if (decoder)
    {
        decoder->GetFrame(0, &frame);
        WICConvertBitmapSource(GUID_WICPixelFormat32bppBGRA, frame.Get(), &pixels);
        std::vector<Argb> back(37 * 23);
        pixels->CopyPixels(nullptr, 37 * 4, (UINT)back.size() * 4, (BYTE*)back.data());
        CHECK(!memcmp(back.data(), image.px.get(), back.size() * 4));
    }
    CHECK(Encode(image, true).size() > 100);
}

static void TestLooks()
{
    settings.copyRightAway = true; // as it comes
    struct Look { const wchar_t* name; bool dark, arabic, open; float scale; } looks[] =
    {
        { L"widget-1", false, false, false, 1 }, { L"widget-2-settings", false, false, true, 1 }, { L"widget-3-dark", true, false, true, 1 },
        { L"widget-4-arabic", false, true, true, 1 }, { L"widget-5-150", false, false, true, 1.5f },
    };
    settings.folder = L"C:\\Users\\Someone\\Pictures\\Snipt";
    for (auto& look : looks)
    {
        settings.dark = look.dark;
        settings.arabic = look.arabic;
        Widget widget;
        widget.scale = look.scale;
        widget.open = look.open;
        widget.hot = look.open ? Widget::None : Widget::TileFirst;
        widget.Render();
        Shot(widget.back, look.name);
        for (auto& zone : widget.zones) CHECK(zone.r.left >= 0 && zone.r.right <= widget.back.w && zone.r.bottom <= widget.back.h);
    }
    settings.dark = false;
    for (int i = 0; i < 4; i++) // the longest sentences there are, in both languages
    {
        settings.arabic = i % 2 != 0;
        Widget menu;
        menu.beside = true;
        menu.mode = i < 2 ? Command::LongPage : Command::Video;
        menu.Render();
        Shot(menu.back, (L"help-" + std::to_wstring(i + 1)).c_str());
        for (S help : { S::HelpArea, S::HelpFull, S::HelpPage, S::HelpText, S::HelpColour, S::HelpSame, S::HelpVideo, S::HelpNone })
        {
            DWRITE_TEXT_METRICS m = {};
            Layout(L(help), 11.5f, Face::Ui, 332, true)->GetMetrics(&m);
            CHECK(m.lineCount <= 2 && m.height <= 39);
        }
    }
settings.dark = settings.arabic = false;

    struct { const wchar_t* name; bool dark, arabic; float scale; RecordBar::Stage stage; int seconds, width; bool pc, mic; } bars[] =
    {
        { L"bar-1-ready", false, false, 1, RecordBar::Ready, 0, 1900, true, false }, { L"bar-2-recording", false, false, 1, RecordBar::Recording, 72, 1900, true, true },
        { L"bar-3-hour", true, false, 1, RecordBar::Recording, 4521, 1900, true, false }, { L"bar-4-arabic", false, true, 1, RecordBar::Ready, 0, 1900, true, true },
        { L"bar-5-arabic-recording", true, true, 1.5f, RecordBar::Recording, 9, 1900, false, true }, { L"bar-6-saving", false, false, 1, RecordBar::Saving, 72, 1900, true, true },
        { L"bar-7-silent", false, false, 1, RecordBar::Recording, 5, 1900, false, false }, { L"bar-8-dark", true, false, 1, RecordBar::Ready, 0, 1900, false, false },
        { L"bar-9-small-screen", false, true, 1.5f, RecordBar::Ready, 0, 1264, true, true }, { L"bar-10-portrait", false, false, 1.5f, RecordBar::Ready, 0, 700, true, true },
    };
    for (auto& b : bars)
    {
        settings.dark = b.dark;
        settings.arabic = b.arabic;
        RecordBar bar;
        bar.area = Box(0, 0, 2560, 1440);
        bar.lines = b.seconds ? 1080 : b.dark ? 2160 : 1440;
        bar.stage = b.stage;
        bar.on[0] = b.pc;
        bar.on[1] = b.mic;
        bar.sound = b.pc || b.mic;
        bar.FitTo(b.width, b.scale);
        CHECK(bar.Size().cx <= b.width);
        bar.seconds = b.seconds;
        bar.Render();
        Shot(bar.back, b.name);
        for (auto& zone : bar.zones) CHECK(zone.first.left >= 0 && zone.first.right <= bar.back.w);
    }
    settings.dark = settings.arabic = false;

    Rig rig(Mode::Area);
    ImageRef picture = Crop(*rig.desktop, Box(140, 90, 860, 520));
    auto toast = [&](const wchar_t* name, ToastKind kind, const wstring& title, const wstring& note, ImageRef image, const wstring& file, Argb swatch = 0)
    {
        Toast t;
        t.note.kind = kind; t.note.title = title; t.note.text = note; t.note.image = image; t.note.file = file; t.swatch = swatch;
        t.Render();
        Shot(t.back, name);
    };
    toast(L"toast-1-copied", ToastKind::Done, L(S::Copied), L"860 \u00D7 520", picture, L"");
    toast(L"toast-2-saved", ToastKind::Done, L(S::Saved), L"Snipt 2026-12-21 at 16.29.05.png", picture, L"x");
    toast(L"toast-6-video", ToastKind::Done, L(S::Saved), L"Snipt 2026-12-21 at 16.29.05.mp4", nullptr, L"x");
    toast(L"toast-3-colour", ToastKind::Done, L(S::ColourCopied), L"#FFF7D6", nullptr, L"", 0xFFFFF7D6);
    toast(L"toast-4-problem", ToastKind::Problem, L(S::NoText), L(S::NoTextNote), nullptr, L"");
    toast(L"toast-5-wait", ToastKind::Wait, L(S::Area), L"3", nullptr, L"");
}

// ---------------------------------------------------------------- unkind but real situations

static void TestWorstCases()
{
    // Widget: longest shortcuts, awkward folders, small screens at high zoom
    struct Home { const wchar_t* name; const wchar_t* folder; } homes[] =
    {
        { L"worst-1-widget-long", L"\\\\studio-nas-01\\Shared drives\\Client work 2026\\Northwind Industries Holdings rebrand screenshots final (2)" },
        { L"worst-2-widget-arabic-folder", L"D:\\صور\\لقطات الشاشة لمشروع الهوية البصرية الجديدة" }, { L"worst-3-widget-drive", L"D:\\" },
    };
    UINT widgetKey = settings.widgetKey;
    settings.widgetKey = MAKELONG(VK_NEXT, MOD_WIN | MOD_CONTROL | MOD_ALT | MOD_SHIFT);
    for (auto& home : homes)
    {
        settings.folder = home.folder;
        Widget widget;
        widget.open = true;
        widget.recording = Widget::AreaKey;
        widget.focus = Widget::Folder;
        widget.Render();
        Shot(widget.back, home.name);
    }
    settings.widgetKey = widgetKey;
    struct { int w, h; float scale; } tight[] = { { 1280, 672, 1.5f }, { 1366, 720, 1.25f }, { 1024, 552, 1 }, { 3840, 2088, 2 } };
    for (auto& s : tight)
    {
        Widget widget;
        widget.open = true;
        widget.FitTo({ Box(0, 0, s.w, s.h + 48), Box(0, 0, s.w, s.h), s.scale, true });
        CHECK(widget.Size().cy <= s.h && widget.Size().cx <= s.w);
    }

    {   // A portrait 1080p monitor at 150%, sitting to the left of the main one
        Overlay overlay(Mode::Area, [](Finish, ImageRef, RECT r, Argb) { CHECK(r.left == -980 && r.top == -300); });
        std::vector<Screen> screens = { { Box(0, 0, 1600, 900), Box(0, 0, 1600, 852), 1, true }, { Box(-1080, -400, 1080, 1920), Box(-1080, -400, 1080, 1848), 1.5f, false } };
        ImageRef desktop = Desktop(2680, 1920, 1);
        overlay.Load(desktop, screens, {}, { -500, 300 });
        overlay.Down({ 100, 100 });
        overlay.Drag({ 700, 600 }, false);
        overlay.Up({ 700, 600 }, false);
        overlay.KeyDown('N', false, false);
        for (auto& item : overlay.items) CHECK(item.r.left >= 0 && item.r.right <= 1080);
        overlay.Down({ 300, 300 });
        overlay.Up({ 300, 300 }, false);
        overlay.shapes.back().number = 128;
        overlay.Render(Box(0, 0, 2680, 1920));
        Shot(overlay.back, L"worst-4-portrait-monitor");
        overlay.KeyDown(VK_RETURN, false, false);
    }
    {   // One pixel, and a label far longer than the picture
        Rig rig(Mode::Area);
        rig.DragFrom({ 300, 300 }, { 900, 500 });
        rig.overlay.KeyDown('T', false, false);
        rig.overlay.Down({ 320, 330 });
        rig.overlay.Up({ 320, 330 }, false);
        for (wchar_t c : wstring(L"Aleksandra Wiśniewska-Kowalczyk asked for the Northwind Industries Holdings cover to be moved before the board meeting\rsecond line 😀 done")) rig.overlay.Type(c);
        rig.Picture(L"worst-5-long-label");
        CHECK(LabelBox(rig.overlay.shapes.back()).right <= rig.overlay.selection.right);
        rig.overlay.KeyDown(VK_ESCAPE, false, false);
        rig.overlay.KeyDown('P', true, false);
        CHECK(rig.finish == Finish::Pin && rig.result->w == 600 && rig.result->h == 200);
        std::vector<Shape> none;
        ImageRef dot = Flatten(*rig.desktop, Box(5, 5, 1, 1), none, 8);
        CHECK(dot && dot->w == 1 && !Encode(*dot, false).empty() && !Encode(*dot, true).empty());
    }
    auto toast = [&](const wchar_t* name, const wstring& title, const wstring& note, ImageRef image)
    {
        Toast t;
        t.note.title = title; t.note.text = note; t.note.image = image;
        t.Render();
        CHECK(t.back.w <= 560);
        Shot(t.back, name);
    };
    toast(L"worst-6-toast-long", L(S::TextCopied), L"Send the signed agreement to bartholomew.fitzgerald@northwind-industries-holdings.example.com", nullptr);
    toast(L"worst-7-toast-dot", L(S::Copied), L"1 × 1", std::make_shared<Image>(1, 1));
    toast(L"worst-8-toast-wide", L(S::Copied), L"15360 × 2160", Crop(*Desktop(4000, 200, 1), Box(0, 0, 4000, 200)));
    settings.arabic = true;
    toast(L"worst-9-toast-arabic", L(S::TextCopied), L"أرسل الاتفاقية الموقعة إلى فريق التصميم قبل نهاية يوم الخميس القادم من فضلك", nullptr);
    settings.arabic = false;
}

// The clipboard belongs to the window station, so a private one lets this run without touching what the user has copied.
extern bool mayUseClipboard; // output.cpp
static DWORD WINAPI ClipboardTest(void*)
{
    HWINSTA station = CreateWindowStationW(nullptr, 0, WINSTA_ALL_ACCESS, nullptr);
    if (!station || !SetProcessWindowStation(station)) { printf("  clipboard test skipped: no private window station\n"); return 0; }
    HDESK desk = CreateDesktopW(L"clip", nullptr, nullptr, 0, GENERIC_ALL, nullptr);
    if (!desk || !SetThreadDesktop(desk)) { printf("  clipboard test skipped: no private desktop\n"); return 0; }
    mayUseClipboard = true;
    CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    mainWindow = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, nullptr, nullptr, nullptr, nullptr);
    Image image(5, 3);
    for (int i = 0; i < 15; i++) image.px[i] = 0xFF000000 | (i * 0x111111);
    CHECK(CopyImage(image));
    CHECK(OpenClipboard(mainWindow));
    HANDLE dib = GetClipboardData(CF_DIB), png = GetClipboardData(RegisterClipboardFormatW(L"PNG"));
    CHECK(dib && png && GetClipboardData(CF_BITMAP)); // the last one Windows makes from the first
    if (dib)
    {
        const BYTE* data = (const BYTE*)GlobalLock(dib);
        const BITMAPINFOHEADER* header = (const BITMAPINFOHEADER*)data;
        CHECK(header->biWidth == 5 && header->biHeight == 3 && header->biBitCount == 24);
        const BYTE* lastRow = data + sizeof *header; // bottom row first, padded to 16 bytes
        CHECK(lastRow[0] == 0xAA && lastRow[3] == 0xBB && lastRow[16] == 0x55 && lastRow[32] == 0x00);
        GlobalUnlock(dib);
    }
    CloseClipboard();
    // The same picture as a file, in the chosen format, for whatever cannot take a picture
    auto file = []
    {
        wchar_t path[MAX_PATH] = L"";
        CHECK(OpenClipboard(mainWindow));
        HANDLE drop = GetClipboardData(CF_HDROP);
        CHECK(drop && DragQueryFileW((HDROP)drop, 0xFFFFFFFF, nullptr, 0) == 1 && DragQueryFileW((HDROP)drop, 0, path, MAX_PATH));
        CloseClipboard();
        return wstring(path);
    };
    auto pixels = [](const wstring& path, const GUID& kind)
    {
        ComPtr<IWICBitmapDecoder> decoder;
        ComPtr<IWICBitmapFrameDecode> frame;
        GUID is = {};
        UINT w = 0, h = 0;
        if (FAILED(Wic()->CreateDecoderFromFilename(path.c_str(), nullptr, GENERIC_READ, WICDecodeMetadataCacheOnDemand, &decoder)) || FAILED(decoder->GetFrame(0, &frame))) return false;
        decoder->GetContainerFormat(&is);
        frame->GetSize(&w, &h);
        return w == 5 && h == 3 && is == kind;
    };
    const wstring first = file();
    CHECK(first.find(L'~') == wstring::npos && first.size() > 4 && first.substr(first.size() - 4) == L".png" && pixels(first, GUID_ContainerFormatPng));
    settings.jpg = true;
    SYSTEMTIME taken = { 2026, 12, 1, 21, 9, 8, 7 };
    CHECK(CopyImage(image, &taken));
    const wstring second = file();
    CHECK(second.find(L"\\Snipt 2026-12-21 at 09.08.07.jpg") != wstring::npos && pixels(second, GUID_ContainerFormatJpeg));
    CHECK(CopyImage(image, &taken) && file() == second); // marking up a capture does not pile up files
    CHECK(OpenClipboard(mainWindow));
    CHECK(GetClipboardData(RegisterClipboardFormatW(L"JFIF")) && !GetClipboardData(RegisterClipboardFormatW(L"PNG")) && GetClipboardData(CF_DIB));
    CloseClipboard();
    settings.jpg = false;
    HANDLE aged = CreateFileW(second.c_str(), FILE_WRITE_ATTRIBUTES, 0, nullptr, OPEN_EXISTING, 0, nullptr); // eight days go by
    FILETIME then;
    GetSystemTimeAsFileTime(&then);
    ULONGLONG ticks = ((ULONGLONG)then.dwHighDateTime << 32 | then.dwLowDateTime) - 8 * 864000000000ull;
    then = { (DWORD)ticks, (DWORD)(ticks >> 32) };
    CHECK(aged != INVALID_HANDLE_VALUE && SetFileTime(aged, nullptr, nullptr, &then));
    CloseHandle(aged);
    SweepCopies();
    CHECK(GetFileAttributesW(second.c_str()) == INVALID_FILE_ATTRIBUTES && GetFileAttributesW(first.c_str()) != INVALID_FILE_ATTRIBUTES);
    CHECK(CopyText(L"\u0645\u0631\u062D\u0628\u0627 hello"));
    CHECK(OpenClipboard(mainWindow));
    HANDLE text = GetClipboardData(CF_UNICODETEXT);
    CHECK(text && !wcscmp((const wchar_t*)GlobalLock(text), L"\u0645\u0631\u062D\u0628\u0627 hello"));
    CloseClipboard();
    CHECK(CopyFilePath(L"C:\\Windows\\صور\\clip.mp4")); // a finished video, ready to paste into a folder or a chat
    CHECK(OpenClipboard(mainWindow));
    wchar_t pasted[MAX_PATH] = L"";
    HANDLE drop = GetClipboardData(CF_HDROP);
    CHECK(drop && DragQueryFileW((HDROP)drop, 0xFFFFFFFF, nullptr, 0) == 1 && DragQueryFileW((HDROP)drop, 0, pasted, MAX_PATH) && !wcscmp(pasted, L"C:\\Windows\\صور\\clip.mp4"));
    CloseClipboard();
    DestroyWindow(mainWindow);
    mainWindow = nullptr;
    return 0;
}

// The files that copies leave for pasting, which in a test go to a folder of this run's own
static void ForgetCopies()
{
    wchar_t temporary[MAX_PATH + 1];
    GetTempPathW(MAX_PATH + 1, temporary);
    const wstring folder = temporary + (L"Snipt-test-" + std::to_wstring(GetCurrentProcessId()));
    WIN32_FIND_DATAW found;
    HANDLE search = FindFirstFileW((folder + L"\\Snipt *").c_str(), &found);
    if (search == INVALID_HANDLE_VALUE) return;
    do DeleteFileW((folder + L"\\" + found.cFileName).c_str()); while (FindNextFileW(search, &found));
    FindClose(search);
    CHECK(RemoveDirectoryW(folder.c_str()));
}

LRESULT CALLBACK MainProc(HWND hwnd, UINT message, WPARAM w, LPARAM l);
extern bool pretendScreen; // capture.cpp
extern bool neverSave;     // settings.cpp

static void Settle(DWORD milliseconds)
{
    MSG msg;
    for (ULONGLONG end = GetTickCount64() + milliseconds; GetTickCount64() < end; Sleep(5))
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) { TranslateMessage(&msg); DispatchMessageW(&msg); }
}

// Waits for something to happen, for as long as a busy PC may need.
static bool Until(const std::function<bool()>& done, DWORD timeout = 15000)
{
    for (ULONGLONG end = GetTickCount64() + timeout; GetTickCount64() < end;) { if (done()) return true; Settle(10); }
    return done();
}

// Opens and closes the real windows, on a desktop of their own that nobody sees.
static DWORD WINAPI SwapTest(void*)
{
    HDESK desk = CreateDesktopW((L"snipt-tests-" + std::to_wstring(GetCurrentProcessId())).c_str(), nullptr, nullptr, 0, GENERIC_ALL, nullptr);
    if (!desk || !SetThreadDesktop(desk)) { printf("  window test skipped: no private desktop\n"); return 0; }
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    WNDCLASSW c = {};
    c.lpfnWndProc = MainProc;
    c.lpszClassName = L"SniptTestMain";
    RegisterClassW(&c);
    HWND before = mainWindow;
    mainWindow = CreateWindowExW(0, c.lpszClassName, L"", WS_POPUP, 0, 0, 0, 0, nullptr, nullptr, nullptr, nullptr);
    pretendScreen = true;
    neverSave = true;
    settings.copyRightAway = false;
    Screen screen = Screens()[0];
    // These windows ask which keys are held, and would see the ones whoever uses this PC is pressing right now.
    auto lettingGo = [] { BYTE keys[256] = {}; if (GetEnvironmentVariableW(L"SNIPT_HOLD_CTRL", nullptr, 0)) keys[VK_CONTROL] = 0x80; SetKeyboardState(keys); };
    auto mouse = [&](HWND to, UINT message, int x, int y) { lettingGo(); SendMessageW(to, message, message == WM_LBUTTONUP ? 0 : MK_LBUTTON, MAKELPARAM(x, y)); };
    auto click = [&](HWND to, int x, int y) { mouse(to, WM_MOUSEMOVE, x, y); mouse(to, WM_LBUTTONDOWN, x, y); mouse(to, WM_LBUTTONUP, x, y); };
    auto menu = [] { return FindWindowW(L"SniptWindow", L"Snipt"); };
    // Measured in the menu's own points, because it shrinks on a small screen
    auto pt = [&](float v) { RECT m; const float k = menu() && GetWindowRect(menu(), &m) && W(m) > 0 ? W(m) / 360.f : screen.scale; return (int)(v * k); };
    RECT r = WidgetRect();
    CHECK(Empty(r)); // hidden until it is needed
    Run(Command::Widget); // from the tray, the Start menu or Ctrl+PrtSc: on its own
    CHECK(WidgetIsOpen() && !OverlayIsOpen());
    click(menu(), pt(60), pt(52 + 25)); // its Area tile starts a capture, and the menu comes along
    CHECK(Until([] { return OverlayIsOpen() && WidgetIsOpen() && FindWindowW(L"SniptWindow", L"Snipt capture"); }));
    CancelCapture();
    CHECK(!OverlayIsOpen() && !WidgetIsOpen());
    Settle(50);
    Run(Command::Widget);
    SendMessageW(menu(), WM_KEYDOWN, '5', 0); // the same by keyboard
    CHECK(Until([] { return OverlayIsOpen() && WidgetIsOpen(); }));
    CancelCapture();
    Settle(50);
    Run(Command::Widget);
    CHECK(WidgetIsOpen());
    Run(Command::Widget);
    CHECK(!WidgetIsOpen());

    // Win+Shift+S: the screen dims and the menu is there, bottom right
    Run(Command::Area);
    HWND capture = FindWindowW(L"SniptWindow", L"Snipt capture");
    CHECK(OverlayIsOpen() && WidgetIsOpen() && capture);
    r = WidgetRect();
    screen = ScreenAt(Screens(), { (r.left + r.right) / 2, (r.top + r.bottom) / 2 }); // it opens on whichever screen the pointer is on
    CHECK(r.right == screen.work.right - (int)(16 * screen.scale) && r.bottom == screen.work.bottom - (int)(16 * screen.scale));

    auto onTop = [&] // the menu must lie on top of the dimmed screen, not just count as visible behind it
    {
        HWND screen_ = FindWindowW(L"SniptWindow", L"Snipt capture");
        for (HWND h = GetWindow(screen_, GW_HWNDPREV); h; h = GetWindow(h, GW_HWNDPREV)) if (h == menu() && IsWindowVisible(h)) return true;
        return false;
    };
    CHECK(onTop());

    // It leaves as soon as a selection starts, and comes back if that is given up
    mouse(capture, WM_LBUTTONDOWN, 100, 100);
    r = WidgetRect();
    CHECK(!Empty(r));
    mouse(capture, WM_MOUSEMOVE, 160, 150);
    r = WidgetRect();
    CHECK(Empty(r) && WidgetIsOpen());
    mouse(capture, WM_LBUTTONUP, 400, 300);
    r = WidgetRect();
    CHECK(OverlayIsOpen() && Empty(r)); // the tools are showing now
    SetWindowPos(capture, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); // as a click on it does
    CHECK(!onTop());
    SendMessageW(capture, WM_RBUTTONUP, 0, MAKELPARAM(10, 10));
    CHECK(OverlayIsOpen() && onTop());

    // Moving it: the capture stays, the keyboard goes back to it, and the menu remembers its new place
    SetActiveWindow(menu());
    CHECK(OverlayIsOpen()); // going from one of Snipt's windows to the other is not leaving
    SetWindowPos(menu(), nullptr, screen.work.left + pt(50), screen.work.top + pt(60), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    SendMessageW(menu(), WM_EXITSIZEMOVE, 0, 0);
    r = WidgetRect();
    CHECK(OverlayIsOpen() && onTop() && r.left == screen.work.left + pt(50) && r.top == screen.work.top + pt(60));
    click(menu(), pt(331 - 38), pt(26)); // unfolding the settings does not send it back
    r = WidgetRect();
    CHECK(r.left == screen.work.left + pt(50) && r.top == std::min<LONG>(screen.work.top + pt(60), screen.work.bottom - H(r)) && H(r) > pt(600)); // only up, and only to fit
    click(menu(), pt(331 - 38), pt(26));
    CancelCapture();
    Settle(50);
    Run(Command::Area); // but the next time it is in the bottom right again
    capture = FindWindowW(L"SniptWindow", L"Snipt capture");
    r = WidgetRect();
    screen = ScreenAt(Screens(), { (r.left + r.right) / 2, (r.top + r.bottom) / 2 });
    CHECK(r.right == screen.work.right - (int)(16 * screen.scale) && r.bottom == screen.work.bottom - (int)(16 * screen.scale));

    // Setting a shortcut from here: it listens, then everything is as it was
    click(menu(), pt(331 - 38), pt(26)); // unfold the settings
    r = WidgetRect();
    CHECK(H(r) > pt(600) && OverlayIsOpen());
    const int row = H(r) - pt(42) - pt(46) * 7 - pt(23); // Menu shortcut, counted up from the bottom
    click(menu(), pt(300), row);
    SendMessageW(menu(), WM_KEYDOWN, VK_ESCAPE, 0); // never mind
    CHECK(OverlayIsOpen() && WidgetIsOpen() && onTop());
    click(menu(), pt(331 - 38), pt(26));

    // Its tiles change what this capture does, without starting over
    click(menu(), pt(60), pt(52 + 75)); // Copy text
    CHECK(OverlayIsOpen() && WidgetIsOpen() && GetForegroundWindow() != menu());
    click(menu(), pt(180), pt(52 + 75)); // Pick colour
    CHECK(OverlayIsOpen() && WidgetIsOpen());
    click(menu(), pt(60), pt(52 + 25)); // and back to Area
    click(menu(), pt(180), pt(52 + 25)); // Full screen
    r = WidgetRect();
    CHECK(OverlayIsOpen() && Empty(r));
    SendMessageW(capture, WM_KEYDOWN, VK_ESCAPE, 0);
    CHECK(!OverlayIsOpen() && !WidgetIsOpen()); // all of it goes together
    Settle(50);

    // Copying at once is what people get. A tap of Ctrl on the way brings the tools, a key that merely repeats does not
    settings.copyRightAway = true;
    for (int way = 0; way < 3; way++)
    {
        Run(Command::Area);
        capture = FindWindowW(L"SniptWindow", L"Snipt capture");
        mouse(capture, WM_LBUTTONDOWN, 100, 100);
        mouse(capture, WM_MOUSEMOVE, 160, 150);
        if (way) SendMessageW(capture, WM_KEYDOWN, VK_CONTROL, way == 1 ? 1 : 1 | 1 << 30);
        if (way) SendMessageW(capture, WM_KEYUP, VK_CONTROL, 1 | 3 << 30);
        mouse(capture, WM_LBUTTONUP, 400, 300);
        CHECK(OverlayIsOpen() == (way == 1));
        CancelCapture();
        Settle(50);
    }
    settings.copyRightAway = false;

    // Closing just the menu leaves the capture screen alone, and the shortcut a second time puts everything away
    Run(Command::Video);
    CHECK(OverlayIsOpen() && WidgetIsOpen());
    click(menu(), pt(360 - 29), pt(26));
    CHECK(OverlayIsOpen() && !WidgetIsOpen());
    Run(Command::Area);
    CHECK(!OverlayIsOpen() && !WidgetIsOpen());
    Settle(50);

    // Esc closes it although another program has the keyboard: first the label being typed, then all of it
    Run(Command::Area);
    capture = FindWindowW(L"SniptWindow", L"Snipt capture");
    mouse(capture, WM_LBUTTONDOWN, 100, 100);
    mouse(capture, WM_MOUSEMOVE, 400, 300);
    mouse(capture, WM_LBUTTONUP, 400, 300);
    SendMessageW(capture, WM_KEYDOWN, 'T', 0);
    click(capture, 200, 200);
    SendMessageW(capture, WM_CHAR, L'a', 0);
    const WPARAM escape = 5; // KeyEscape in app.cpp
    SendMessageW(mainWindow, WM_HOTKEY, escape, 0);
    CHECK(OverlayIsOpen());
    SendMessageW(mainWindow, WM_HOTKEY, escape, 0);
    CHECK(!OverlayIsOpen() && !WidgetIsOpen());
    SendMessageW(mainWindow, WM_HOTKEY, escape, 0); // one too many does nothing
    CHECK(!OverlayIsOpen() && !WidgetIsOpen());
    Settle(50);

    // Left and returned to, it has the keyboard again
    Run(Command::Area);
    capture = FindWindowW(L"SniptWindow", L"Snipt capture");
    SetActiveWindow(menu());
    CHECK(GetFocus() == menu());
    SetActiveWindow(capture);
    CHECK(OverlayIsOpen() && GetFocus() == capture);
    CancelCapture();
    Settle(50);

    // A delay chosen on the capture screen: step aside, count down, come back
    Run(Command::Area);
    int seconds3 = 360 - 14 - 20 - 38;
    click(menu(), pt((float)seconds3), pt(52 + 100 + 50 + 40 + 24));
    CHECK(!OverlayIsOpen() && !WidgetIsOpen() && ToastIsOpen());
    ULONGLONG counting = GetTickCount64();
    CHECK(Until([] { return OverlayIsOpen() && WidgetIsOpen(); }));
    CHECK(GetTickCount64() - counting > 2500); // and not before its time
    CancelCapture();
    CHECK(!OverlayIsOpen() && !WidgetIsOpen());
    Settle(50);
    CloseWidget();
    // An update that has arrived: the menu says so and offers to restart, in both languages
    CHECK(!UpdateIsReady() && UpdateNote() == L"Version " SNIPT_VERSION);
    const wchar_t arrived[] = L"1.24.10";
    COPYDATASTRUCT news = { (ULONG_PTR)UpdateResult::Ready, sizeof arrived, (void*)arrived };
    SendMessageW(mainWindow, WM_COPYDATA, 0, (LPARAM)&news);
    CHECK(UpdateIsReady() && UpdateNote() == L"Version 1.24.10 is ready" && ToastIsOpen());
    for (bool arabic : { false, true })
    {
        settings.arabic = arabic;
        Widget ready;
        ready.open = true;
        ready.Render();
        Shot(ready.back, arabic ? L"widget-7-update-arabic" : L"widget-6-update");
        Toast note;
        note.note.title = Fill(S::IsReady, arrived);
        note.note.text = L(S::IsReadyNote);
        note.note.restart = true;
        note.Render();
        Shot(note.back, arabic ? L"toast-8-update-arabic" : L"toast-7-update");
    }
    settings.arabic = false;
    Settle(50);
    KillTimer(mainWindow, 2);
    mainWindow = before;
    pretendScreen = neverSave = false;
    return 0;
}

static LPARAM WaitFor(UINT wanted, DWORD timeout, WPARAM* w = nullptr)
{
    MSG msg;
    for (ULONGLONG end = GetTickCount64() + timeout; GetTickCount64() < end; Sleep(5))
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE))
        {
            if (msg.message == wanted) { if (w) *w = msg.wParam; return msg.lParam; }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    return 0;
}

LRESULT CALLBACK OnKey(int code, WPARAM w, LPARAM l);
static void OpenMailbox();

// Calls the takeover code the way Windows would. Nothing is pressed for real.
static void TestTakeover()
{
    OpenMailbox();
    // The code looks at which keys are really held down, so wait for a moment when whoever uses this PC holds none.
    auto held = [] { for (int k : { VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN }) if (GetAsyncKeyState(k) & 0x8000) return true; return false; };
    for (int i = 0; i < 500 && held(); i++) Sleep(20);
    auto key = [](DWORD vk, bool down) { KBDLLHOOKSTRUCT k = {}; k.vkCode = vk; return OnKey(HC_ACTION, down ? WM_KEYDOWN : WM_KEYUP, (LPARAM)&k); };
    WPARAM command = 0;
    CHECK(key(VK_SNAPSHOT, true) == 1); // swallowed, so Snipping Tool never hears of it
    WaitFor(WM_SNIPT, 200, &command);
    CHECK((Command)command == Command::Area);
    command = 0;
    CHECK(key(VK_SNAPSHOT, true) == 1); // holding the key down does not start a second capture
    WaitFor(WM_SNIPT, 60, &command);
    CHECK(command == 0);
    CHECK(key(VK_SNAPSHOT, false) == 1);
    CHECK(key('S', true) == 0 && key('S', false) == 0); // typing an S still types an S
    CHECK(key('R', true) == 0 && key('R', false) == 0);
    CHECK(key('A', true) == 0 && key(VK_LWIN, true) == 0);
    WaitFor(WM_SNIPT, 60, &command);
    CHECK(command == 0);
}

static void TestEscapeTaps()
{
    auto tap = [](EscapeTaps& taps, ULONGLONG at) { const bool first = taps.Enough(true, at), again = taps.Enough(true, at + 20), up = taps.Enough(false, at + 60); return first && !again && !up; };
    EscapeTaps quick;
    CHECK(!quick.Enough(true, 900) && !quick.Enough(false, 950)); // held since before
    CHECK(!tap(quick, 1000) && !tap(quick, 1200) && tap(quick, 1400));
    CHECK(!tap(quick, 1600)); // only once
    EscapeTaps slow;
    slow.Enough(false, 0);
    CHECK(!tap(slow, 1000) && !tap(slow, 2000) && !tap(slow, 3000) && !tap(slow, 3200) && tap(slow, 3400));
}

static void OpenMailbox()
{
    if (!mainWindow) mainWindow = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, nullptr, nullptr);
}

static void TestReading()
{
    OpenMailbox();
    Surface s;
    s.Create(640, 150);
    s.Begin();
    s.Fill(Box(0, 0, 640, 150), 0xFFFFFFFF);
    s.Write(L"Revenue grew in every region", Box(20, 10, 600, 40), 20, 0xFF222222);
    s.Write(L"Invoice 10482 is due on Friday", Box(20, 55, 600, 30), 14, 0xFF444444);
    s.Write(L"\u0627\u0644\u0645\u0628\u064A\u0639\u0627\u062A \u0627\u0631\u062A\u0641\u0639\u062A \u0641\u064A \u0643\u0644 \u0645\u0646\u0637\u0642\u0629", Box(20, 95, 600, 40), 20, 0xFF222222);
    s.End();
    WPARAM missing = 0;
    ULONGLONG start = GetTickCount64();
    ReadTextAsync(s.ToImage());
    std::unique_ptr<wstring> text((wstring*)WaitFor(WM_TEXT_READY, 15000, &missing));
    CHECK(text != nullptr);
    if (missing) { printf("  reading test skipped: no recognition language installed\n"); return; }
    if (!text) return;
    printf("  read %zu characters in %llu ms\n", text->size(), GetTickCount64() - start);
    CHECK(text->find(L"Revenue grew in every region") != wstring::npos);
    CHECK(text->find(L"10482") != wstring::npos);
    if (text->find(L"المبيعات") != wstring::npos) CHECK(text->find(L"المبيعات ارتفعت في كل منطقة") != wstring::npos); // only where Arabic is installed
    if (!shots.empty())
    {
        FILE* file = nullptr;
        _wfopen_s(&file, (shots + L"\\read.txt").c_str(), L"w, ccs=UTF-8");
        if (file) { fputws(text->c_str(), file); fclose(file); }
    }
}

// snipt-tests.exe longpage x y width height out.png [window title]: scrolls whatever is really there, with the app's own code.
// With a title it scrolls that window without touching the mouse.
extern HWND wheelTo; // longpage.cpp
static int LongPage(wchar_t** a)
{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    OpenMailbox();
    if (a[5]) wheelTo = FindWindowW(nullptr, a[5]);
    ULONGLONG start = GetTickCount64();
    StartLongPage(Box(_wtoi(a[0]), _wtoi(a[1]), _wtoi(a[2]), _wtoi(a[3])));
    WPARAM why = 0;
    std::unique_ptr<ImageRef> page((ImageRef*)WaitFor(WM_SCROLL_DONE, 60000, &why));
    static const char* const ends[] = { "reached the end", "stopped with Esc", "the mouse moved", "the page changed" };
    printf("%s: ", why < 4 ? ends[why] : "?");
    if (!page || !*page) { printf("nothing captured\n"); return 1; }
    printf("%d x %d in %llu ms\n", (*page)->w, (*page)->h, GetTickCount64() - start);
    std::vector<BYTE> bytes = Encode(**page, false);
    FILE* file = nullptr;
    if (!_wfopen_s(&file, a[4], L"wb") && file) { fwrite(bytes.data(), 1, bytes.size(), file); fclose(file); }
    return 0;
}

// snipt-tests.exe bench: how long the pause between shortcut and capture screen is on this PC. Reads the screen, keeps nothing.
static int Bench()
{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    LARGE_INTEGER hz, a, b;
    QueryPerformanceFrequency(&hz);
    auto lap = [&](const char* name) { QueryPerformanceCounter(&b); printf("  %-28s %6.1f ms\n", name, (b.QuadPart - a.QuadPart) * 1000.0 / hz.QuadPart); QueryPerformanceCounter(&a); };
    for (int round = 0; round < 3; round++)
    {
        printf(round ? "again\n" : "first capture\n");
        QueryPerformanceCounter(&a);
        std::vector<Screen> screens = Screens();
        RECT all = VirtualBounds(screens);
        ImageRef shot = GrabScreen(all);
        lap("copy the screen");
        auto windows = VisibleWindows();
        lap("list windows");
        Overlay overlay(Mode::Area, [](Finish, ImageRef, RECT, Argb) {});
        overlay.Load(shot, screens, windows, { 500, 500 });
        overlay.Render(Box(0, 0, shot->w, shot->h));
        lap("draw the capture screen");
        overlay.Render(Box(400, 400, 300, 300));
        lap("one pointer move");
        overlay.Down({ 100, 100 });
        overlay.Drag({ 1400, 900 }, false);
        overlay.Up({ 1400, 900 }, false);
        lap("select");
        ImageRef out = Flatten(*shot, overlay.selection, {}, 0);
        lap("cut out 1300 x 800");
        size_t bytes = Encode(*out, false).size();
        lap("encode PNG");
        printf("  %d x %d desktop, PNG %zu KB\n", shot->w, shot->h, bytes / 1024);
    }
    return 0;
}

// parts window-handle x y [x y ...]: what Snipt finds at these points of a real window, and how fast. Sizes only, never contents.
static int PartsAt(int argc, wchar_t** argv)
{
    HWND window = (HWND)(ULONG_PTR)_wcstoui64(argv[0], nullptr, 10), tell = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, nullptr, nullptr);
    RECT bounds = {};
    int caption = 0;
    for (const GrabbableWindow& g : VisibleWindows()) if (g.hwnd == window) { bounds = g.bounds; caption = g.caption; }
    printf("window %ld,%ld %dx%d, title bar %d\n", bounds.left, bounds.top, W(bounds), H(bounds), caption);
    LARGE_INTEGER unit, start, now;
    QueryPerformanceFrequency(&unit);
    QueryPerformanceCounter(&start);
    auto ms = [&] { QueryPerformanceCounter(&now); return 1000.0 * (now.QuadPart - start.QuadPart) / unit.QuadPart; };
    std::vector<Part> old = ChildWindows(window);
    printf("%zu child windows in %.1f ms\n", old.size(), ms());
    PartFinder finder(tell);
    for (int i = 1; i + 1 < argc; i += 2)
    {
        const POINT p = { bounds.left + _wtoi(argv[i]), bounds.top + _wtoi(argv[i + 1]) };
        printf("at %d,%d\n", _wtoi(argv[i]), _wtoi(argv[i + 1]));
        for (const Part& part : old) if (Has(part.r, p)) printf("     window  %ld,%ld %dx%d\n", part.r.left - bounds.left, part.r.top - bounds.top, W(part.r), H(part.r));
        QueryPerformanceCounter(&start);
        finder.Look(window, bounds, p);
        while (ms() < 2500)
        {
            MSG msg;
            if (!PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) { Sleep(1); continue; }
            if (msg.message != WM_PARTS) continue;
            printf("   after %.0f ms\n", ms());
            for (const Part& part : finder.Collect())
                if (std::none_of(old.begin(), old.end(), [&](const Part& k) { return EqualRect(&k.r, &part.r) && k.scrolls >= part.scrolls; }) && (old.push_back(part), true))
                printf("     %-7s %ld,%ld %dx%d%s\n", part.panel ? "panel" : "piece", part.r.left - bounds.left, part.r.top - bounds.top, W(part.r), H(part.r), part.scrolls ? " scrolls" : "");
        }
    }
    return 0;
}

// pick window-handle folder x y wheel [x y wheel ...]: the real capture screen over the real screen, clicking these points of one window.
// Only that window is ever written to a file.
static int Pick(int argc, wchar_t** argv)
{
    const HWND window = (HWND)(ULONG_PTR)_wcstoui64(argv[0], nullptr, 10);
    settings.copyRightAway = true;
    auto memory = [](const wchar_t* when)
    {
        Settle(1500);
        HeapCompact(GetProcessHeap(), 0);
        PROCESS_MEMORY_COUNTERS_EX use = {};
        GetProcessMemoryInfo(GetCurrentProcess(), (PROCESS_MEMORY_COUNTERS*)&use, sizeof use);
        printf("%ls: %.1f MB\n", when, use.PrivateUsage / 1048576.0);
    };
    const bool plain = GetEnvironmentVariableW(L"SNIPT_PLAIN", nullptr, 0) != 0; // windows only, to see what looking inside them costs
    memory(L"before");
    for (int i = 2; i + 2 < argc; i += 3)
    {
        std::vector<Screen> screens = Screens();
        const RECT all = VirtualBounds(screens);
        RECT bounds = {};
        for (const GrabbableWindow& g : VisibleWindows()) if (g.hwnd == window) bounds = g.bounds;
        const POINT p = { bounds.left - all.left + _wtoi(argv[i]), bounds.top - all.top + _wtoi(argv[i + 1]) };
        bool finished = false;
        Overlay overlay(Mode::Area, [&](Finish finish, ImageRef image, RECT, Argb)
        {
            finished = true;
            printf("  took %d x %d\n", image ? image->w : 0, image ? image->h : 0);
            if (finish != Finish::Copy || !image) return;
            std::vector<BYTE> png = Encode(*image, false);
            FILE* file = nullptr;
            if (!_wfopen_s(&file, (wstring(argv[1]) + L"\\taken-" + std::to_wstring(i / 3) + L".png").c_str(), L"wb") && file) { fwrite(png.data(), 1, png.size(), file); fclose(file); }
        });
        std::vector<GrabbableWindow> windows = VisibleWindows();
        if (plain) for (GrabbableWindow& g : windows) g.hwnd = nullptr;
        overlay.Load(GrabScreen(all), screens, windows, { p.x + all.left, p.y + all.top });
        LARGE_INTEGER unit, start, now;
        QueryPerformanceFrequency(&unit);
        QueryPerformanceCounter(&start);
        overlay.Show();
        QueryPerformanceCounter(&now);
        printf("at %d,%d, shown in %.0f ms\n", _wtoi(argv[i]), _wtoi(argv[i + 1]), 1000.0 * (now.QuadPart - start.QuadPart) / unit.QuadPart);
        if (GetEnvironmentVariableW(L"SNIPT_CHANGE_MIND", nullptr, 0)) // select something at once, look at it, then give it up again
        {
            settings.copyRightAway = false;
            const int y = p.y + 200;
            SendMessageW(overlay.hwnd, WM_MOUSEMOVE, 0, MAKELPARAM(p.x + 300, y));
            SendMessageW(overlay.hwnd, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(p.x + 300, y));
            SendMessageW(overlay.hwnd, WM_LBUTTONUP, 0, MAKELPARAM(p.x + 300, y));
            Settle(600);
            SendMessageW(overlay.hwnd, WM_RBUTTONUP, 0, MAKELPARAM(p.x + 300, y));
            settings.copyRightAway = true;
        }
        Settle(150); // the real pointer is heard first
        SendMessageW(overlay.hwnd, WM_MOUSEMOVE, 0, MAKELPARAM(p.x, p.y));
        Settle(700);
        for (int turn = _wtoi(argv[i + 2]); turn; turn -= turn > 0 ? 1 : -1) SendMessageW(overlay.hwnd, WM_MOUSEWHEEL, MAKEWPARAM(0, turn > 0 ? 120 : -120), 0);
        overlay.Render(Box(0, 0, overlay.back.w, overlay.back.h));
        ImageRef look = overlay.back.ToImage();
        shots = argv[1];
        std::vector<BYTE> png = Encode(*Crop(*look, Grow(Shift(bounds, -all.left, -all.top), 2)), false);
        FILE* file = nullptr;
        if (!_wfopen_s(&file, (shots + L"\\look-" + std::to_wstring(i / 3) + L".png").c_str(), L"wb") && file) { fwrite(png.data(), 1, png.size(), file); fclose(file); }
        SendMessageW(overlay.hwnd, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(p.x, p.y));
        SendMessageW(overlay.hwnd, WM_LBUTTONUP, 0, MAKELPARAM(p.x, p.y));
        if (!finished) printf("  nothing was taken\n");
        overlay.Destroy();
        Settle(150);
    }
    memory(L"after");
    return 0;
}

// copy png|jpg: puts a small drawing on the real clipboard, for pasting into real programs
static int CopyForReal(const wchar_t* kind)
{
    settings.jpg = !wcscmp(kind, L"jpg");
    mayUseClipboard = true;
    ImageRef picture = Crop(*Desktop(640, 400, 1), Box(0, 0, 640, 400));
    printf(CopyImage(*picture) ? "copied\n" : "could not copy\n");
    return 0;
}

int wmain(int argc, wchar_t** argv)
{
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    if (argc > 6 && !wcscmp(argv[1], L"pick")) return Pick(argc - 2, argv + 2);
    if (argc > 2 && !wcscmp(argv[1], L"copy")) return CopyForReal(argv[2]);
    if (argc > 4 && !wcscmp(argv[1], L"parts")) return PartsAt(argc - 2, argv + 2);
    if (argc > 6 && !wcscmp(argv[1], L"frames")) return FramesIn(argv + 2);
    if (argc > 1 && !wcscmp(argv[1], L"bench")) return Bench();
    if (argc > 2 && !wcscmp(argv[1], L"codes")) return ReadCodesIn(argv[2]);
    if (argc > 5 && !wcscmp(argv[1], L"gif")) return GifTest(argv + 2);
    if (argc > 2 && !wcscmp(argv[1], L"mounts")) return Mounts(argv[2]);
    if (argc > 2 && !wcscmp(argv[1], L"pictures")) return Pictures(argv[2]);
    if (argc > 2 && !wcscmp(argv[1], L"private")) return PrivateIn(argv[2]);
    if (argc > 6 && !wcscmp(argv[1], L"longpage")) return LongPage(argv + 2);
    if (argc > 1 && !wcscmp(argv[1], L"github")) return GitHubTest();
    if (argc > 3 && !wcscmp(argv[1], L"update")) return UpdateTest(argv[2], argv[3]);
    if (argc > 3 && !wcscmp(argv[1], L"unseen")) return UnseenTest(_wtoi(argv[2]), _wtoi(argv[3]));
    if (argc > 1 && !wcscmp(argv[1], L"capture")) return CaptureTest();
    if (argc > 6 && !wcscmp(argv[1], L"sources")) return SourcesTest(argv + 2);
    if (argc > 2 && !wcscmp(argv[1], L"beep")) return BeepTest(_wtoi(argv[2]));
    if (argc > 2 && !wcscmp(argv[1], L"packets"))
    {
        int result = 1;
        std::thread([&] { result = PacketTest(_wtoi(argv[2])); }).join();
        return result;
    }
    if (argc > 7 && !wcscmp(argv[1], L"sync")) return SyncTest(argv + 2);
    if (argc > 6 && !wcscmp(argv[1], L"animate")) return AnimateTest(argv + 2);
    if (argc > 8 && !wcscmp(argv[1], L"record")) return RecordTest(argv + 2);
    if (argc > 7 && !wcscmp(argv[1], L"encode")) // encode x width height lines seconds out.mp4
    {
        int result = 1; // on a fresh thread, the way the recorder runs
        std::thread([&] { result = EncodeTest({ _wtoi(argv[2]), 100 }, _wtoi(argv[3]), _wtoi(argv[4]), _wtoi(argv[5]), _wtoi(argv[6]), argv[7]); }).join();
        return result;
    }
    if (argc > 1 && !wcscmp(argv[1], L"clipboard"))
    {
        WaitForSingleObject(CreateThread(nullptr, 0, ClipboardTest, nullptr, 0, nullptr), 10000);
        ForgetCopies();
        printf("clipboard: %d checks, %d failed\n", checks, failures);
        return failures ? 1 : 0;
    }
    if (argc > 1) { shots = argv[1]; CreateDirectoryW(shots.c_str(), nullptr); }
    TestSettings();
    settings.copyRightAway = false; // most of what follows is about the tools
    TestStitching();
    TestSound();
    TestPieces();
    TestOverlay();
    TestModes();
    settings.copyRightAway = false;
    TestParts();
    TestFrames();
    TestAutocopy();
    TestLooks();
    settings.copyRightAway = false;
    TestWorstCases();
    WaitForSingleObject(CreateThread(nullptr, 0, SwapTest, nullptr, 0, nullptr), 20000);
    TestTakeover();
    TestEscapeTaps();
    TestReading();
    TestSharing();
    ForgetCopies();
    printf("%d checks, %d failed\n", checks, failures);
    return failures ? 1 : 0;
}
