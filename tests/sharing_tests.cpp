// Backgrounds, history, dragging out, GIFs, QR codes, and hiding what should not be shared.
#include "check.h"
#include "../src/gif.h"
#include "../src/history.h"
#include "../src/popups.h"
#include "../src/recordbar.h"
#include "../src/widget.h"
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shobjidl.h>

ComPtr<IDataObject> FileToDrag(const wstring& file); // drag.cpp
extern bool pretendNoMedia; // gif.cpp

static std::string Utf8(const wstring& text)
{
    std::string out(WideCharToMultiByte(CP_UTF8, 0, text.c_str(), (int)text.size(), nullptr, 0, nullptr, nullptr), 0);
    WideCharToMultiByte(CP_UTF8, 0, text.c_str(), (int)text.size(), &out[0], (int)out.size(), nullptr, nullptr);
    return out;
}

static wstring TestFolder()
{
    wchar_t temporary[MAX_PATH + 1], spelled[1024];
    GetTempPathW(MAX_PATH + 1, temporary);
    GetLongPathNameW(temporary, spelled, 1024);
    return spelled + (L"Snipt-test-" + std::to_wstring(GetCurrentProcessId()));
}

static void WriteFileTo(const wstring& path, const std::vector<BYTE>& bytes)
{
    FILE* file = nullptr;
    if (_wfopen_s(&file, path.c_str(), L"wb") || !file) return;
    fwrite(bytes.data(), 1, bytes.size(), file);
    fclose(file);
}

// ---------------------------------------------------------------- QR codes, made by another program

static const struct { int size; const wchar_t* text; const char* modules; } kCodes[] =
{
    { 21, L"https:",
        "fe03fc10506e88bb74c5dba9aec11d07faafe01c0033ae83ac0bd0d6f6f100a0ffcc806c03fb32104dbdba06bdd698aea64904131fe06e0" },
    { 45, L"https://example.com/7Q?q=IeGooegCI6MSKOeC-ciOs-GwyO02e66WlCceM8k6g",
        "fed12c6a8bfc15301a2a906e92f4db14bb74a93d1ab5dba011ffebaec12c144ae107faaaaaaaafe0012910470043dd1fe44c1a8edb49fbf51d99f148dd947aaa1e9710fea9242cfb048ce2"
        "6829c664de7c23766acd3df2eab2cddf53db21743b8953bfa86e73db5d59917251506d27d39bfd73fd62fa7c7e2c5dd44d2a17ab58ea8f1abd10171e4fed3fc6bf9fc420af7cbb42a80f1a"
        "6c3c027a5967f26f6915e1625966e50569a2a7ff23c1a628320c3555143ebf979345219cac001cb13c42da6f72ce7cf0b80044cbe9ad54facdfe80699c4bbc57fa1cea236b504b27145b1d"
        "ba086f872f85d20342940d2e8aa9a6b3ab05f3850aa84fe4c9a093670" },
    { 33, L"السلام عليكم https://kashkool.example/ar",
        "fe09843fc172e7106e86662bb742aa65dbac4452ec10822d07faaaaafe00f95200aa373e8906d44b2cee893497692a22b75c6f01ce67e64a872e0cb82bd96802c6926ab861dc00966d87e1"
        "b9ae55f6b8fcaad6626b5230854f4722fb468854e019a7b196594af8807a4a44ff88b42ab04672d15bafa1fff5d2a86776eaf0860b04de9362fe8451818" },
};

// Drawn with a dot this many pixels wide, turned, seen at an angle, in any two colours
static ImageRef DrawCode(int which, float dot, float degrees, float lean, Argb dark, Argb light)
{
    const auto& code = kCodes[which];
    const int size = code.size;
    auto at = [&](int x, int y)
    {
        if (x < 0 || y < 0 || x >= size || y >= size) return false;
        const int bit = y * size + x;
        const char c = code.modules[bit / 4];
        return ((c <= '9' ? c - '0' : c - 'a' + 10) >> (3 - bit % 4) & 1) != 0;
    };
    const float whole = size * dot, reach = whole * 0.75f + 4 * dot;
    auto image = std::make_shared<Image>((int)(2 * reach), (int)(2 * reach));
    const float turn = degrees * 3.14159265f / 180, c = cosf(turn), s = sinf(turn);
    for (int y = 0; y < image->h; y++)
        for (int x = 0; x < image->w; x++)
        {
            int covered = 0;
            for (int k = 0; k < 9; k++) // smooth edges, like anything a browser scales
            {
                float u = x + (k % 3 + 0.5f) / 3 - reach, v = y + (k / 3 + 0.5f) / 3 - reach;
                const float depth = 1 + lean * v / whole;
                u *= depth; v *= depth;
                const float a = (u * c + v * s) / dot + size / 2.f, b = (-u * s + v * c) / dot + size / 2.f;
                covered += at((int)floorf(a), (int)floorf(b));
            }
            Argb p = 0xFF000000;
            for (int shift = 0; shift < 24; shift += 8) p |= (((dark >> shift & 255) * covered + (light >> shift & 255) * (9 - covered)) / 9) << shift;
            image->Row(y)[x] = p;
        }
    return image;
}

static void TestCodes()
{
    auto reads = [](ImageRef image, int which)
    {
        const auto found = ReadCodes(*image);
        const bool right = found.size() == 1 && found[0] == kCodes[which].text;
        if (!right) printf("  code %d: %zu found\n", which, found.size());
        return right;
    };
    for (int which = 0; which < 3; which++)
    {
        for (float dot : { 2.f, 3.f, 4.5f, 8.f }) CHECK(reads(DrawCode(which, dot, 0, 0, 0xFF000000, 0xFFFFFFFF), which));
        for (float degrees : { 7.f, 45.f, 90.f, 163.f, 270.f }) CHECK(reads(DrawCode(which, 5, degrees, 0, 0xFF000000, 0xFFFFFFFF), which));
        CHECK(reads(DrawCode(which, 5, 0, 0, 0xFFE8E8E2, 0xFF171716), which)); // light on dark
        CHECK(reads(DrawCode(which, 5, 0, 0, 0xFFD97757, 0xFFE6E6E1), which)); // in the brand's colours
        CHECK(reads(DrawCode(which, 6, 12, 0.25f, 0xFF202020, 0xFFF0F0F0), which)); // a photo of one, from below
    }
    // Two next to each other on a busy page, in reading order
    ImageRef page = Desktop(1600, 900, 1);
    int left = 180;
    for (int which : { 2, 0 })
    {
        const ImageRef code = DrawCode(which, 4, 0, 0, 0xFF000000, 0xFFFFFFFF);
        for (int y = 0; y < code->h; y++) memcpy(page->Row(200 + y) + left, code->Row(y), (size_t)code->w * 4);
        left += 330;
    }
    const auto both = ReadCodes(*page);
    CHECK(both.size() == 2 && both[0] == kCodes[2].text && both[1] == kCodes[0].text);
    CHECK(ReadCodes(*Desktop(1600, 900, 1)).empty()); // and nothing where there is none
    // A quarter of it scribbled over is still readable at the highest level, and too much is not made up
    ImageRef hurt = DrawCode(0, 8, 0, 0, 0xFF000000, 0xFFFFFFFF);
    const int middle = hurt->w / 2;
    for (int y = middle + 8; y < middle + 32; y++) for (int x = middle + 8; x < middle + 32; x++) hurt->Row(y)[x] = 0xFF000000;
    CHECK(reads(hurt, 0));
    for (int y = middle - 40; y < middle + 84; y++) for (int x = middle - 16; x < middle + 84; x++) hurt->Row(y)[x] = (x ^ y) & 8 ? 0xFF000000 : 0xFFFFFFFF;
    CHECK(ReadCodes(*hurt).empty());
    CHECK(IsLink(L"https://example.com/a?b=c") && IsLink(L"HTTP://example.com") && !IsLink(L"file:///C:/Windows/system32/calc.exe") && !IsLink(L"calc.exe")
        && !IsLink(L"javascript:alert(1)") && !IsLink(L"https://example.com\" & calc") && !IsLink(L"see https://example.com") && !IsLink(L"ms-settings:about"));
}

// ---------------------------------------------------------------- e-mail addresses and phone numbers

static void TestPrivate()
{
    struct { const wchar_t* line; std::vector<wstring> found; } lines[] =
    {
        { L"Send invoices to billing@example.com before Friday.", { L"billing@example.com" } },
        { L"bartholomew.o'neil+work@mail.northwind-holdings.co.uk", { L"bartholomew.o'neil+work@mail.northwind-holdings.co.uk" } },
        { L"Email:jo@x.io, or sam@y.org", { L"jo@x.io", L"sam@y.org" } },
        { L"someone @ example.com", { L"someone @ example.com" } },
        { L"billing\u00A9example.com", { L"billing\u00A9example.com" } },
        { L"follow @studio and meet at 5 @ the cafe", {} },
        { L"\u00A9 2026 Northwind", {} },
        { L"Call +1 (415) 555-0132 today", { L"+1 (415) 555-0132" } },
        { L"(415) 555-0132", { L"(415) 555-0132" } },
        { L"Mobile +965 9912 3456", { L"+965 9912 3456" } },
        { L"0555123456", { L"0555123456" } },
        { L"00966 55 512 3456", { L"00966 55 512 3456" } },
        { L"99123456", { L"99123456" } },
        { L"99123456 98765432", { L"99123456", L"98765432" } },
        { L"01 23 45 67 89", { L"01 23 45 67 89" } },
        { L"+44 20 7946 0958 or 555-0199", { L"+44 20 7946 0958", L"555-0199" } },
        { L"\u0647\u0627\u062A\u0641 \u0660\u0665\u0665\u0665\u0661\u0662\u0663\u0664\u0665\u0666", { L"\u0660\u0665\u0665\u0665\u0661\u0662\u0663\u0664\u0665\u0666" } },
        { L"North sold 1,204 units, up from 988 in spring.", {} },
        { L"Total 12,345,678.90 and $4821.50", {} },
        { L"2026-12-22 at 14.30.05", {} },
        { L"22/12/2026 to 05/01/2027", {} },
        { L"20261222", {} },
        { L"Server 192.168.1.100 is up", {} },
        { L"Version 1.2.0, build 26300", {} },
        { L"1280 \u00D7 720", {} },
        { L"12 40 7 183 20", {} },
        { L"Invoice #10482345", {} },
        { L"1204    9881    1532", {} }, // columns of a table, kept apart by where they stand
        { L"", {} },
    };
    for (auto& l : lines)
    {
        const wstring text = l.line;
        std::vector<wstring> got;
        for (const Span& s : PrivateSpans(text)) got.push_back(text.substr(s.from, s.to - s.from));
        if (got != l.found) { printf("  \"%s\" gave", Utf8(text).c_str()); for (auto& g : got) printf(" [%s]", Utf8(g).c_str()); printf("\n"); }
        CHECK(got == l.found);
    }
}

static void TestHiding()
{
    Rig rig(Mode::Area);
    int asked = 0, number = 0;
    ImageRef given;
    rig.overlay.onHide = [&](ImageRef image, int ticket) { asked++; number = ticket; given = image; };
    rig.DragFrom({ 160, 130 }, { 760, 420 });
    rig.overlay.KeyDown('X', false, false);
    rig.overlay.KeyDown('X', false, false); // once is enough
    CHECK(asked == 1 && given && given->w == 600 && given->h == 290);
    rig.Picture(L"hide-1-looking");
    PrivateAreas found;
    found.ticket = number - 1;
    found.areas = { Box(0, 0, 50, 20) };
    rig.overlay.Hide(found); // the answer to an older question
    CHECK(rig.overlay.shapes.empty());
    found.ticket = number;
    found.areas = { Box(12, 100, 300, 24), Box(12, 140, 200, 24) };
    rig.overlay.KeyDown(VK_RIGHT, false, false); // moved a little while it was looking: still the right places
    rig.overlay.Hide(found);
    CHECK(rig.overlay.shapes.size() == 2 && rig.overlay.shapes[0].kind == Tool::Blur && rig.overlay.shapes[0].points[0].x == 172 && rig.overlay.shapes[0].points[0].y == 230);
    rig.Picture(L"hide-2-hidden");
    rig.overlay.KeyDown('X', false, false);
    found.ticket = number;
    found.areas = { Box(11, 100, 300, 24) };
    rig.overlay.Hide(found); // covered already
    CHECK(asked == 2 && rig.overlay.shapes.size() == 2);
    rig.overlay.KeyDown('Z', true, false);
    CHECK(rig.overlay.shapes.empty()); // one step back for all of it
    rig.overlay.KeyDown('X', false, false);
    found.ticket = number;
    found.missing = true;
    rig.overlay.Hide(found);
    rig.overlay.KeyDown('X', false, false);
    CHECK(asked == 4); // it can be asked again

    // The real thing: words on a picture, found by the reader in Windows
    struct Box_ : Window { LRESULT On(UINT m, WPARAM w, LPARAM l) override { if (m == WM_PRIVATE) got.reset((PrivateAreas*)l); return Window::On(m, w, l); } std::unique_ptr<PrivateAreas> got; } box;
    box.Open(0, WS_POPUP, Box(0, 0, 1, 1), L"answers");
    const ImageRef page = Crop(*Desktop(1600, 900, 1), Box(140, 90, 860, 520));
    const ULONGLONG start = GetTickCount64();
    FindPrivateAsync(box.hwnd, page, 7);
    MSG msg;
    while (!box.got && GetTickCount64() - start < 15000)
    {
        MsgWaitForMultipleObjects(0, nullptr, FALSE, 50, QS_ALLINPUT);
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&msg);
    }
    CHECK(box.got && box.got->ticket == 7);
    if (box.got && !box.got->missing)
    {
        printf("  found %zu private places in %llu ms\n", box.got->areas.size(), GetTickCount64() - start);
        const RECT line = Box(32, 140, 560, 38); // "Send invoices to billing@example.com before Friday."
        bool email = false;
        for (const RECT& r : box.got->areas) email |= !Empty(Clip(r, line)) && W(r) > 90 && W(r) < 220 && H(r) < 40 && r.left > 100;
        CHECK(email);
    }
    box.Destroy();
}

// ---------------------------------------------------------------- backgrounds

static void TestBackdrop()
{
    const ImageRef picture = Crop(*Desktop(1600, 900, 1), Box(140, 90, 860, 520));
    for (int style = 1; style <= kBackdrops; style++)
        for (int room = 0; room < 3; room++)
        {
            const Backdrop look = { style, room, true, false };
            const int margin = BackdropMargin(picture->w, picture->h, look, 1);
            const ImageRef whole = Mount(*picture, look, 1);
            CHECK(whole->w == picture->w + 2 * margin && whole->h == picture->h + 2 * margin && !whole->alpha);
            const ImageRef inside = Crop(*whole, Box(margin, margin, picture->w, picture->h));
            CHECK(!memcmp(inside->px.get(), picture->px.get(), (size_t)picture->w * picture->h * 4)); // not a pixel of the snip is changed
        }
    {   // Without a shadow the paper is exactly the site's colours, and the same on both sides
        const ImageRef plain = Mount(*picture, { 1, 1, false, false }, 1);
        CHECK(plain->Row(1)[1] == 0xFFD8D8D3 || plain->Row(1)[1] == 0xFFCBCBC6);
        const int margin = (plain->w - picture->w) / 2;
        CHECK(plain->Row(margin)[3] == 0xFFCBCBC6); // a line meets the edge of the picture
        const ImageRef shaded = Mount(*picture, { 1, 1, true, true }, 1);
        const Argb under = shaded->Row(margin + picture->h + 6)[shaded->w / 2], corner = shaded->Row(2)[2], through = shaded->Row(margin)[margin];
        CHECK((under & 255) + 25 < (corner & 255)); // darker right below it than in the far corner
        CHECK(through != picture->Row(0)[0]);       // rounded, so the ground shows there
    }
    CHECK(Mount(*Crop(*picture, Box(0, 0, 1, 1)), { 4, 2, true, true }, 1)->w > 100); // a single dot is still fine
    {   // Shrinking keeps the average
        Image lines(64, 64);
        for (int i = 0; i < 64 * 64; i++) lines.px[i] = i % 2 ? 0xFFFFFFFF : 0xFF000000;
        const ImageRef small_ = ShrinkTo(lines, 7, 5);
        bool even = true;
        for (int i = 0; i < 35; i++) even &= abs((int)(small_->px[i] & 255) - 128) < 16 && small_->px[i] >> 24 == 255;
        CHECK(even);
    }

    // On the capture screen
    settings.backdrop = 3;
    settings.backdropRoom = 1;
    settings.backdropShadow = settings.backdropRound = true;
    Rig rig(Mode::Area);
    std::vector<ImageRef> copies;
    int told = 0;
    rig.overlay.onCopy = [&](ImageRef image) { copies.push_back(image); return true; };
    rig.overlay.onLook = [&](const Backdrop&) { told++; };
    rig.DragFrom({ 160, 130 }, { 660, 430 });
    rig.overlay.Autocopy();
    CHECK(copies.size() == 1 && copies[0]->w == 500);
    rig.overlay.KeyDown('F', false, false);
    CHECK(rig.overlay.mounted && !rig.overlay.copied && told == 1);
    rig.overlay.Autocopy();
    const int margin = BackdropMargin(500, 300, rig.overlay.look, 1);
    CHECK(copies.size() == 2 && copies[1]->w == 500 + 2 * margin && copies[1]->h == 300 + 2 * margin);
    rig.Picture(L"backdrop-1-orange");
    rig.overlay.KeyDown('1', false, false);
    rig.overlay.Wheel(1);
    CHECK(rig.overlay.look.style == 1 && rig.overlay.look.room == 2 && told == 3);
    rig.Picture(L"backdrop-2-paper");
    rig.DragFrom({ 300, 250 }, { 420, 300 }); // nothing to drag or draw while it is on show
    CHECK(rig.overlay.selection.left == 160 && rig.overlay.selection.right == 660 && rig.overlay.shapes.empty());
    rig.overlay.KeyDown('A', false, false); // back to marking up, and it stays on
    CHECK(rig.overlay.mounted);
    rig.DragFrom({ 300, 250 }, { 420, 300 });
    CHECK(rig.overlay.shapes.size() == 1);
    rig.Picture(L"backdrop-3-still-on");
    rig.overlay.KeyDown('F', false, false);
    rig.overlay.KeyDown('4', false, false);
    rig.Picture(L"backdrop-4-dawn");
    rig.overlay.KeyDown('5', false, false);
    rig.Picture(L"backdrop-5-sea");
    rig.overlay.KeyDown('6', false, false);
    rig.Picture(L"backdrop-6-own");
    rig.overlay.KeyDown('2', false, false);
    rig.overlay.KeyDown('S', false, false);
    rig.overlay.KeyDown('C', false, false);
    CHECK(!rig.overlay.look.shadow && !rig.overlay.look.round && rig.finish == Finish::Cancel && rig.count == 0); // S and C are not Save and Copy
    rig.Picture(L"backdrop-7-ink");
    rig.overlay.KeyDown('F', false, false);
    CHECK(!rig.overlay.mounted);
    rig.overlay.KeyDown('F', false, false);
    rig.overlay.KeyDown(VK_RETURN, false, false);
    CHECK(rig.finish == Finish::Copy && rig.result && rig.result->w == 500 + 2 * BackdropMargin(500, 300, rig.overlay.look, 1));

    {   // The whole screen: there is no room around it, so it is shown smaller, and copied in full
        settings.backdrop = 5;
        Rig full(Mode::Area);
        full.overlay.TakeScreen();
        full.overlay.KeyDown('F', false, false);
        full.Picture(L"backdrop-8-full-screen");
        for (auto& item : full.overlay.items) CHECK(item.r.left >= 0 && item.r.top >= 0 && item.r.right <= 1600 && item.r.bottom <= 900);
        full.overlay.KeyDown('C', true, false);
        CHECK(full.result && full.result->w == 1600 + 2 * BackdropMargin(1600, 900, full.overlay.look, 1));
    }
    for (bool arabic : { false, true }) // narrow, upright, 150%, dark
    {
        settings.arabic = arabic;
        settings.dark = true;
        Rig narrow(Mode::Area, 1.5f, 1080, 1920);
        narrow.DragFrom({ 100, 700 }, { 900, 1100 });
        narrow.overlay.KeyDown('F', false, false);
        narrow.Picture(arabic ? L"backdrop-10-narrow-arabic" : L"backdrop-9-narrow");
        for (auto& item : narrow.overlay.items) CHECK(item.r.left >= 0 && item.r.right <= 1080 && item.r.bottom <= 1920);
    }
    settings.arabic = settings.dark = false;
}

// ---------------------------------------------------------------- an earlier snip, back in the tools

static void TestEditing()
{
    Finish finish = Finish::Cancel;
    ImageRef result;
    int count = 0;
    auto open = [&]
    {
        auto overlay = std::make_unique<Overlay>(Mode::Area, [&](Finish f, ImageRef i, RECT, Argb) { finish = f; result = i; count++; });
        overlay->LoadPicture(Desktop(1600, 900, 1), { { Box(-1600, 0, 1600, 900), Box(-1600, 0, 1600, 852), 1, true } }, Box(-1300, 200, 600, 300), AllCorners, { -1000, 300 });
        return overlay;
    };
    auto drag = [](Overlay& o, POINT a, POINT b) { o.Drag(a, false); o.Down(a); o.Drag({ (a.x + b.x) / 2, (a.y + b.y) / 2 }, false); o.Drag(b, false); o.Up(b, false); };
    const RECT where = Box(300, 200, 600, 300);
    {
        auto o = open();
        int copies = 0;
        o->onCopy = [&](ImageRef) { copies++; return true; };
        CHECK(o->stage == Overlay::Stage::Ready && EqualRect(&o->selection, &where));
        o->Drag({ 400, 300 }, false);
        CHECK(std::none_of(o->items.begin(), o->items.end(), [](auto& i) { return i.name == S::LongPage; }));
        o->Render(Box(0, 0, 1600, 900));
        Shot(o->back, L"edit-1");
        drag(*o, { 300, 350 }, { 100, 350 }); // it cannot grow past its own edge
        CHECK(EqualRect(&o->selection, &where));
        drag(*o, { 900, 500 }, { 800, 400 });
        const RECT smaller = Box(300, 200, 500, 200);
        CHECK(EqualRect(&o->selection, &smaller));
        o->KeyDown(VK_LEFT, false, true);
        CHECK(EqualRect(&o->selection, &smaller));
        o->KeyDown('A', true, false);
        CHECK(EqualRect(&o->selection, &where));
        o->Complete(Finish::Copy);
        CHECK(finish == Finish::Copy && result && result->w == 600 && result->h == 300 && result->alpha && result->Row(0)[0] >> 24 < 64);
    }
    {
        auto o = open();
        drag(*o, { 100, 100 }, { 200, 150 }); // beside it: nothing
        CHECK(EqualRect(&o->selection, &where) && o->stage == Overlay::Stage::Ready);
        o->KeyDown('R', false, false);
        drag(*o, { 400, 300 }, { 500, 400 });
        CHECK(o->shapes.size() == 1);
        o->KeyDown('L', true, false); // no whole page from a picture
        CHECK(count == 1);
        o->RightClick();
        o->KeyDown('Z', true, false);
        o->RightClick(); // like Esc
        CHECK(count == 2 && finish == Finish::Cancel);
    }
}

// ---------------------------------------------------------------- history

static void TestHistory()
{
    settings.folder = TestFolder() + L"\\mine";
    settings.historyFrom = 0;
    const int before = (int)RecentSnips().size();
    SYSTEMTIME taken = { 2026, 12, 2, 22, 9, 5, 7, 0 };
    const ImageRef picture = Crop(*Desktop(1600, 900, 1), Box(140, 90, 860, 520));
    RoundCorners(*picture, 8);
    for (int i = 0; i < 14; i++)
    {
        taken.wMinute = (WORD)i;
        settings.jpg = i % 5 == 4;
        Remember(*(i % 3 ? picture : Crop(*picture, Box(20 * i, 0, i == 9 ? 90 : 300, 400))), &taken);
    }
    settings.jpg = false;
    Remember(*picture, &taken); // the same capture again is not another snip
    CreateDirectoryW(settings.folder.c_str(), nullptr);
    WriteFileTo(settings.folder + L"\\Snipt 2026-12-22 at 09.05.30.mp4", { 1, 2, 3 });
    WriteFileTo(settings.folder + L"\\Snipt 2026-12-22 at 09.06.30.png", { 1, 2, 3 }); // saved pictures are listed from the other folder
    WriteFileTo(settings.folder + L"\\Holiday.mp4", { 1, 2, 3 });
    std::vector<Snip> list = RecentSnips();
    CHECK((int)list.size() == before + 15);
    if (list.size() < 15) return;
    CHECK(std::is_sorted(list.begin(), list.end(), [](auto& a, auto& b) { return a.name > b.name; }));
    const int first = (int)(std::find_if(list.begin(), list.end(), [](auto& s) { return s.name.find(L"2026-12-22 at 09.13") != wstring::npos; }) - list.begin());
    CHECK(first + 14 < (int)list.size() && list[first].taken.wHour == 9 && list[first].taken.wMinute == 13);
    CHECK(std::count_if(list.begin(), list.end(), [](auto& s) { return s.saved; }) == 1);
    const ImageRef back = LoadImageFile(list[first].path);
    CHECK(back && back->w == picture->w && back->h == picture->h && back->alpha);
    if (back) CHECK(!memcmp(back->px.get(), picture->px.get(), (size_t)picture->w * picture->h * 4)); // exactly as it was, see-through corners included
    const ImageRef little = LoadImageFile(list[first].path, { 120, 78 });
    CHECK(little && little->w >= 120 && little->h >= 78 && little->w < 140);
    CHECK(!LoadImageFile(settings.folder + L"\\Holiday.mp4") && !LoadImageFile(L"C:\\nowhere\\at all.png"));

    for (int look = 0; look < 4; look++)
    {
        settings.arabic = look == 1;
        settings.dark = look == 2;
        History h;
        h.scale = look == 2 ? 1.5f : 1;
        h.screen = { Box(0, 0, 1920, 1080), Box(0, 0, 1920, look == 3 ? 380 : 1032), 1, true };
        h.Load(std::vector<Snip>(list.begin() + first, list.end()));
        for (size_t i = 0; i < h.snips.size(); i++) if (!h.snips[i].saved) h.thumbs[i] = LoadImageFile(h.snips[i].path, { 180, 117 });
        for (auto& t : h.thumbs) // what the other thread does
            if (t) { const double k = 120.0 / 78; const int w = std::min(t->w, (int)(t->h * k)); t = Crop(*t, Box((t->w - w) / 2, 0, w, std::min(t->h, (int)(w / k)))); for (int i = 0; i < t->w * t->h; i++) t->px[i] |= 0xFF000000; }
        h.hot = look == 3 ? History::IdOf(2, 0) : History::IdOf(4, History::DoEdit);
        h.focus = look == 1 ? History::IdOf(1, 0) : History::None;
        h.Render();
        Shot(h.back, look == 0 ? L"history-1" : look == 1 ? L"history-2-arabic" : look == 2 ? L"history-3-dark-150" : L"history-4-low-screen");
        for (auto& z : h.zones) CHECK(z.first.left >= 0 && z.first.right <= h.back.w && z.first.bottom <= h.back.h);
        CHECK(h.back.h <= H(h.screen.work));
        h.KeyDown(VK_END);
        CHECK(h.focus == History::IdOf((int)h.snips.size() - 1, 0) && h.first == ((int)h.snips.size() + 2) / 3 - h.ShownRows());
        h.KeyDown(VK_HOME);
        CHECK(h.focus == History::IdOf(0, 0) && h.first == 0);
        h.KeyDown(VK_DOWN);
        CHECK(h.focus == History::IdOf(3, 0));
    }
    settings.arabic = settings.dark = false;
    {
        History h;
        h.screen = { Box(0, 0, 1920, 1080), Box(0, 0, 1920, 1032), 1, true };
        h.Load({});
        h.Render();
        Shot(h.back, L"history-5-empty");
        h.KeyDown(VK_DOWN);
        h.KeyDown(VK_RETURN);
    }
    ForgetSnips();
    CHECK(RecentSnips().empty());
    CHECK(GetFileAttributesW((settings.folder + L"\\Snipt 2026-12-22 at 09.05.30.mp4").c_str()) != INVALID_FILE_ATTRIBUTES); // the user's own files are never deleted
    WriteFileTo(settings.folder + L"\\Snipt 2026-12-22 at 09.07.30.gif", { 1 });
    Sleep(1100);
    WriteFileTo(settings.folder + L"\\Snipt 2026-12-22 at 09.08.30.mp4", { 1 });
    CHECK(!RecentSnips().empty()); // and what comes after is listed again
}

// ---------------------------------------------------------------- dragging out

static void TestDragging()
{
    SYSTEMTIME taken = { 2026, 12, 2, 22, 11, 0, 0, 0 };
    Remember(*Desktop(320, 200, 1), &taken);
    const wstring name = L"Snipt 2026-12-22 at 11.00.00.png", file = TestFolder() + L"\\" + name, target = TestFolder() + L"\\dropped here";
    CHECK(!FileToDrag(L"C:\\nowhere\\at all.png"));
    OleInitialize(nullptr);
    ComPtr<IDataObject> object = FileToDrag(file);
    CHECK(object != nullptr);
    if (object)
    {
        FORMATETC files = { CF_HDROP, nullptr, DVASPECT_CONTENT, -1, TYMED_HGLOBAL };
        STGMEDIUM medium = {};
        CHECK(SUCCEEDED(object->GetData(&files, &medium)));
        if (medium.hGlobal)
        {
            wchar_t path[MAX_PATH] = L"";
            CHECK(DragQueryFileW((HDROP)medium.hGlobal, 0xFFFFFFFF, nullptr, 0) == 1 && DragQueryFileW((HDROP)medium.hGlobal, 0, path, MAX_PATH) && file == path);
            ReleaseStgMedium(&medium);
        }
        // Dropped on a real folder, the way File Explorer takes it
        CreateDirectoryW(target.c_str(), nullptr);
        ComPtr<IShellItem> folder;
        ComPtr<IDropTarget> drop;
        CHECK(SUCCEEDED(SHCreateItemFromParsingName(target.c_str(), nullptr, IID_PPV_ARGS(&folder))) && SUCCEEDED(folder->BindToHandler(nullptr, BHID_SFUIObject, IID_PPV_ARGS(&drop))));
        if (drop)
        {
            DWORD effect = DROPEFFECT_COPY; // all that is on offer, so the original stays
            CHECK(SUCCEEDED(drop->DragEnter(object.Get(), MK_LBUTTON, { 0, 0 }, &effect)) && effect == DROPEFFECT_COPY);
            effect = DROPEFFECT_COPY;
            CHECK(SUCCEEDED(drop->Drop(object.Get(), 0, { 0, 0 }, &effect)));
            MSG msg;
            for (int i = 0; i < 60 && GetFileAttributesW((target + L"\\" + name).c_str()) == INVALID_FILE_ATTRIBUTES; i++)
            {
                MsgWaitForMultipleObjects(0, nullptr, FALSE, 50, QS_ALLINPUT);
                while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&msg);
            }
            const ImageRef there = LoadImageFile(target + L"\\" + name);
            CHECK(there && there->w == 320);
            CHECK(GetFileAttributesW(file.c_str()) != INVALID_FILE_ATTRIBUTES);
        }
    }
    OleUninitialize();
}

// The whole gesture, from pressing the button on the note to letting go over another program. It happens on a desktop of its
// own that is never shown, so neither the real pointer nor any real window is involved.
struct Catcher : IDropTarget
{
    int entered = 0, dropped = 0;
    wstring got;
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id, void** out) override
    {
        if (id != IID_IUnknown && id != IID_IDropTarget) { *out = nullptr; return E_NOINTERFACE; }
        *out = this;
        return S_OK;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return 2; }
    ULONG STDMETHODCALLTYPE Release() override { return 1; }
    HRESULT STDMETHODCALLTYPE DragEnter(IDataObject*, DWORD, POINTL, DWORD* effect) override { entered++; *effect &= DROPEFFECT_COPY; return S_OK; }
    HRESULT STDMETHODCALLTYPE DragOver(DWORD, POINTL, DWORD* effect) override { *effect &= DROPEFFECT_COPY; return S_OK; }
    HRESULT STDMETHODCALLTYPE DragLeave() override { return S_OK; }
    HRESULT STDMETHODCALLTYPE Drop(IDataObject* object, DWORD, POINTL, DWORD* effect) override
    {
        dropped++;
        FORMATETC files = { CF_HDROP, nullptr, DVASPECT_CONTENT, -1, TYMED_HGLOBAL };
        STGMEDIUM medium = {};
        wchar_t path[MAX_PATH] = L"";
        if (SUCCEEDED(object->GetData(&files, &medium))) { DragQueryFileW((HDROP)medium.hGlobal, 0, path, MAX_PATH); ReleaseStgMedium(&medium); }
        got = path;
        *effect &= DROPEFFECT_COPY;
        return S_OK;
    }
};

static DWORD WINAPI WholeDrag(void*)
{
    HDESK desk = CreateDesktopW((L"snipt-drag-" + std::to_wstring(GetCurrentProcessId())).c_str(), nullptr, nullptr, 0, GENERIC_ALL, nullptr);
    if (!desk || !SetThreadDesktop(desk)) { printf("  drag test skipped: no private desktop\n"); return 0; }
    OleInitialize(nullptr);
    const wstring file = TestFolder() + L"\\Snipt 2026-12-22 at 11.00.00.png";
    Catcher catcher;
    Window wall; // everywhere, so it is under the pointer wherever that is
    wall.Open(WS_EX_NOACTIVATE, WS_POPUP, Box(-16000, -16000, 32000, 32000), L"other program");
    ShowWindow(wall.hwnd, SW_SHOWNOACTIVATE);
    CHECK(SUCCEEDED(RegisterDragDrop(wall.hwnd, &catcher)));
    Note note;
    note.title = L"Copied";
    note.image = LoadImageFile(file);
    note.copy = file;
    for (bool grabbed : { true, false }) // by the picture, then by a button, which is not a handle
    {
        ShowToast(note);
        const HWND toast = FindWindowW(L"SniptWindow", L"Snipt note");
        CHECK(toast != nullptr);
        if (!toast) break;
        RECT r;
        GetClientRect(toast, &r);
        const int x = grabbed ? r.right / 8 : r.right - r.bottom / 2, y = r.bottom / 2;
        BYTE keys[256] = {};
        keys[VK_LBUTTON] = 0x80;
        SetKeyboardState(keys);
        SendMessageW(toast, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(x, y));
        const DWORD me = GetCurrentThreadId();
        std::thread release([me, desk] // lets go a moment later, by telling the window that listens to the mouse during a drag
        {
            SetThreadDesktop(desk);
            for (int i = 0; i < 10; i++)
            {
                Sleep(100);
                const UINT what = i < 3 ? WM_MOUSEMOVE : WM_LBUTTONUP;
                const WPARAM held = i < 3 ? MK_LBUTTON : 0;
                for (HWND w = nullptr; (w = FindWindowExW(HWND_MESSAGE, w, L"CLIPBRDWNDCLASS", nullptr)) != nullptr;)
                    if (GetWindowThreadProcessId(w, nullptr) == me) PostMessageW(w, what, held, MAKELPARAM(5, 5));
                EnumThreadWindows(me, [](HWND w, LPARAM l) -> BOOL { wchar_t name[64] = L""; GetClassNameW(w, name, 64); if (!wcscmp(name, L"CLIPBRDWNDCLASS")) PostMessageW(w, (UINT)l, l == WM_MOUSEMOVE ? MK_LBUTTON : 0, MAKELPARAM(5, 5)); return TRUE; }, what);
            }
        });
        const int before = catcher.dropped;
        SendMessageW(toast, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(x - 30, y));
        const bool gone = !ToastIsOpen();
        release.join();
        keys[VK_LBUTTON] = 0;
        SetKeyboardState(keys);
        CHECK(catcher.dropped - before == (grabbed ? 1 : 0));
        if (grabbed) CHECK(gone && catcher.entered == 1 && catcher.got == file); // taken, so the note has done its job
    }
    MSG msg;
    while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&msg);
    if (HWND toast = FindWindowW(L"SniptWindow", L"Snipt note")) DestroyWindow(toast);
    RevokeDragDrop(wall.hwnd);
    wall.Destroy();
    OleUninitialize();
    return 0;
}

// ---------------------------------------------------------------- GIFs

struct Played { std::vector<ImageRef> pictures; std::vector<int> delays; };

static Played Play(const wstring& path) // the way any viewer puts it together
{
    Played out;
    ComPtr<IWICBitmapDecoder> decoder;
    if (FAILED(Wic()->CreateDecoderFromFilename(path.c_str(), nullptr, GENERIC_READ, WICDecodeMetadataCacheOnDemand, &decoder))) return out;
    UINT count = 0;
    decoder->GetFrameCount(&count);
    ImageRef canvas;
    for (UINT i = 0; i < count; i++)
    {
        ComPtr<IWICBitmapFrameDecode> frame;
        ComPtr<IWICMetadataQueryReader> about;
        ComPtr<IWICFormatConverter> pixels;
        UINT w = 0, h = 0;
        if (FAILED(decoder->GetFrame(i, &frame)) || FAILED(frame->GetSize(&w, &h)) || FAILED(frame->GetMetadataQueryReader(&about))) return out;
        auto number = [&](const wchar_t* name) { PROPVARIANT v; PropVariantInit(&v); about->GetMetadataByName(name, &v); const int n = v.vt == VT_UI2 ? v.uiVal : -1; PropVariantClear(&v); return n; };
        const int left = number(L"/imgdesc/Left"), top = number(L"/imgdesc/Top");
        Wic()->CreateFormatConverter(&pixels);
        pixels->Initialize(frame.Get(), GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, nullptr, 0, WICBitmapPaletteTypeCustom);
        Image part((int)w, (int)h);
        if (FAILED(pixels->CopyPixels(nullptr, w * 4, w * h * 4, (BYTE*)part.px.get()))) return out;
        if (!canvas) canvas = std::make_shared<Image>((int)w, (int)h);
        auto next = Crop(*canvas, Box(0, 0, canvas->w, canvas->h));
        for (UINT y = 0; y < h; y++) for (UINT x = 0; x < w; x++) if (part.Row(y)[x] >> 24) next->Row(top + y)[left + x] = part.Row(y)[x];
        canvas = next;
        out.pictures.push_back(next);
        out.delays.push_back(number(L"/grctlext/Delay"));
    }
    return out;
}

static double Difference(const Image& a, const Image& b, int& worst)
{
    double sum = 0;
    worst = 0;
    for (int i = 0; i < a.w * a.h; i++)
        for (int shift = 0; shift < 24; shift += 8) { const int d = abs((int)(a.px[i] >> shift & 255) - (int)(b.px[i] >> shift & 255)); sum += d; worst = std::max(worst, d); }
    return sum / (a.w * a.h * 3.0);
}

// A short video of the same pictures, made without a graphics card
static bool WriteVideo(const wstring& path, const std::vector<ImageRef>& pictures, int perPicture)
{
    const int w = pictures[0]->w, h = pictures[0]->h;
    if (!HasMedia() || FAILED(MFStartup(MF_VERSION))) return false;
    bool ok = true;
    {
        ComPtr<IMFSinkWriter> writer;
        ComPtr<IMFMediaType> file, raw;
        DWORD stream = 0;
        MFCreateMediaType(&file);
        MFCreateMediaType(&raw);
        for (IMFMediaType* type : { file.Get(), raw.Get() })
        {
            type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
            type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
            MFSetAttributeSize(type, MF_MT_FRAME_SIZE, w, h);
            MFSetAttributeRatio(type, MF_MT_FRAME_RATE, 60, 1);
            MFSetAttributeRatio(type, MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
        }
        file->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_H264);
        file->SetUINT32(MF_MT_AVG_BITRATE, 20000000);
        raw->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_RGB32);
        raw->SetUINT32(MF_MT_DEFAULT_STRIDE, w * 4);
        ok = SUCCEEDED(MFCreateSinkWriterFromURL(path.c_str(), nullptr, nullptr, &writer)) && SUCCEEDED(writer->AddStream(file.Get(), &stream))
            && SUCCEEDED(writer->SetInputMediaType(stream, raw.Get(), nullptr)) && SUCCEEDED(writer->BeginWriting());
        for (int i = 0; ok && i < (int)pictures.size() * perPicture; i++)
        {
            ComPtr<IMFSample> sample;
            ComPtr<IMFMediaBuffer> buffer;
            BYTE* data = nullptr;
            MFCreateMemoryBuffer(w * h * 4, &buffer);
            buffer->Lock(&data, nullptr, nullptr);
            memcpy(data, pictures[i / perPicture]->px.get(), (size_t)w * h * 4);
            buffer->Unlock();
            buffer->SetCurrentLength(w * h * 4);
            MFCreateSample(&sample);
            sample->AddBuffer(buffer.Get());
            sample->SetSampleTime(i * 10000000ll / 60);
            sample->SetSampleDuration(10000000ll / 60);
            ok = SUCCEEDED(writer->WriteSample(stream, sample.Get()));
        }
        ok = ok && SUCCEEDED(writer->Finalize());
    }
    MFShutdown();
    return ok;
}

static void TestGif()
{
    CreateDirectoryW(TestFolder().c_str(), nullptr);
    const wstring path = TestFolder() + L"\\Snipt moving.gif";
    std::vector<ImageRef> frames;
    for (int i = 0; i < 8; i++) // a window that scrolls, with a pause in the middle
    {
        ImageRef f = Crop(*Desktop(1600, 900, 1), Box(140 + std::min(i, 4) * 30 + (i > 5 ? i * 11 : 0), 90, 480, 300));
        frames.push_back(f);
    }
    GifWriter writer;
    CHECK(writer.Open(path, 480, 300));
    for (auto& f : frames) CHECK(writer.Add(f->px.get(), 5));
    CHECK(writer.Close());
    const Played played = Play(path);
    CHECK(played.pictures.size() == 7); // the two that are the same became one that stays longer
    if (played.pictures.size() == 7)
    {
        CHECK(played.delays[3] == 5 && played.delays[4] == 10 && played.delays[5] == 5);
        int shown = 0;
        for (int i = 0; i < 8; i++)
        {
            int worst;
            const double average = Difference(*frames[i], *played.pictures[shown], worst);
            CHECK(average < 1.5 && worst < 60);
            if (i != 4) shown++;
        }
    }
    DeleteFileW(path.c_str());
    {   // A photograph has more colours than a GIF holds, and noise is the worst there is
        Image photo(300, 200);
        for (int y = 0; y < 200; y++) for (int x = 0; x < 300; x++) photo.Row(y)[x] = 0xFF000000 | (x * 255 / 300) << 16 | (y * 255 / 200) << 8 | ((x + y) * 255 / 500);
        GifWriter w;
        CHECK(w.Open(path, 300, 200));
        w.Add(photo.px.get(), 5);
        uint32_t seed = 5;
        Image noise(300, 200);
        for (int i = 0; i < 60000; i++) { seed = seed * 1664525u + 1013904223u; noise.px[i] = 0xFF000000 | seed >> 8; }
        w.Add(noise.px.get(), 5);
        w.Add(photo.px.get(), 5);
        CHECK(w.Close());
        const Played p = Play(path);
        CHECK(p.pictures.size() == 3);
        if (p.pictures.size() == 3)
        {
            int worst;
            CHECK(Difference(photo, *p.pictures[0], worst) < 8 && worst < 48);
            CHECK(Difference(photo, *p.pictures[2], worst) < 10);
        }
        DeleteFileW(path.c_str());
    }
    for (int w : { 1, 2, 3 }) // tiny ones, and one colour
    {
        Image dot(w, 1);
        for (int i = 0; i < w; i++) dot.px[i] = 0xFFFF4A1C;
        GifWriter g;
        CHECK(g.Open(path, w, 1) && g.Add(dot.px.get(), 5) && g.Close());
        const Played p = Play(path);
        CHECK(p.pictures.size() == 1 && p.pictures[0]->px[w - 1] == 0xFFFF4A1C);
        DeleteFileW(path.c_str());
    }
    // From a video. Its pictures lie in memory in whole blocks of 16, which an odd size does not fill.
    for (SIZE size : { SIZE{ 326, 218 }, SIZE{ 480, 272 }, SIZE{ 250, 402 } })
    {
        const wstring video = TestFolder() + L"\\Snipt video.mp4";
        std::vector<ImageRef> pictures;
        for (int i = 0; i < 4; i++) pictures.push_back(Crop(*Desktop(1600, 900, 1), Box(150 + 40 * i, 130, size.cx, size.cy)));
        if (!WriteVideo(video, pictures, 12)) { printf("  video to GIF skipped: no video encoder here\n"); DeleteFileW(video.c_str()); break; }
        std::atomic<int> percent{ 0 };
        std::atomic<bool> stop{ false };
        CHECK(MakeGif(video, path, {}, percent, stop) == GifResult::Done && percent == 100);
        const Played p = Play(path);
        CHECK(p.pictures.size() >= 4);
        int time = 0;
        for (size_t i = 0; i < p.pictures.size(); i++)
        {
            int worst;
            const double off = Difference(*pictures[std::min(3, time / 20)], *p.pictures[i], worst); // each stays for a fifth of a second
            if (off > 4) printf("  %ldx%ld picture %zu is %.1f off\n", size.cx, size.cy, i, off);
            CHECK(p.pictures[i]->w == size.cx && p.pictures[i]->h == size.cy && off < 4);
            time += p.delays[i];
        }
        CHECK(time == 80);
        DeleteFileW(path.c_str());
        stop = true;
        CHECK(MakeGif(video, path, {}, percent, stop) == GifResult::Stopped && GetFileAttributesW(path.c_str()) == INVALID_FILE_ATTRIBUTES); // nothing half done is left
        pretendNoMedia = true; // a Windows without video says so, instead of crashing
        stop = false;
        CHECK(MakeGif(video, path, {}, percent, stop) == GifResult::Unreadable);
        pretendNoMedia = false;
        DeleteFileW(video.c_str());
    }
    const SIZE a = GifSize({ 1920, 1080 }, { 640, 360 }), b = GifSize({ 2560, 1440 }, { 2560, 1440 }), c = GifSize({ 1080, 1080 }, {});
    CHECK(a.cx == 640 && a.cy == 360 && b.cx == 960 && b.cy == 540 && c.cx == 960);
    std::atomic<int> percent{ 0 };
    std::atomic<bool> stop{ false };
    WriteFileTo(TestFolder() + L"\\Snipt broken.mp4", { 1, 2, 3 });
    CHECK(MakeGif(TestFolder() + L"\\Snipt broken.mp4", path, {}, percent, stop) == GifResult::Unreadable && GetFileAttributesW(path.c_str()) == INVALID_FILE_ATTRIBUTES);
    DeleteFileW((TestFolder() + L"\\Snipt broken.mp4").c_str());
}

// ---------------------------------------------------------------- the note

static void TestNotes()
{
    const ImageRef picture = Crop(*Desktop(1600, 900, 1), Box(140, 90, 860, 520));
    struct { const wchar_t* name; bool arabic; int hot; int kind; } looks[] = { { L"note-1-drag", false, 0, 0 }, { L"note-2-edit", false, Toast::DoEdit, 0 }, { L"note-3-video", false, Toast::DoGif, 1 },
        { L"note-4-code", false, 0, 2 }, { L"note-5-making", false, 0, 3 }, { L"note-6-video-arabic", true, Toast::DoGif, 1 }, { L"note-7-making-arabic", true, 0, 3 } };
    for (auto& look : looks)
    {
        settings.arabic = look.arabic;
        Toast t;
        t.note.title = L(look.kind == 1 ? S::SavedAndCopied : look.kind == 2 ? S::CodeCopied : look.kind == 3 ? S::MakingGif : S::Copied);
        t.note.text = look.kind == 1 ? L"Snipt 2026-12-22 at 09.05.30.mp4" : look.kind == 2 ? L"https://example.com/menu" : look.kind == 3 ? L"42%" : L"860 \u00D7 520";
        if (look.kind == 0) { t.note.image = picture; t.note.copy = L"x"; }
        if (look.kind == 1) { t.note.file = L"x"; t.note.gif = { 640, 360 }; }
        if (look.kind == 2) t.note.link = t.note.text;
        if (look.kind == 3) { t.note.kind = ToastKind::Wait; t.note.hint = L(S::MakingGifNote); }
        t.hot = look.hot;
        t.over = look.kind < 2;
        t.Render();
        Shot(t.back, look.name);
        CHECK((int)t.zones.size() == (look.kind == 0 || look.kind == 1 ? 3 : look.kind == 2 ? 1 : 0));
        for (auto& z : t.zones) CHECK(z.first.left >= 0 && z.first.right <= t.back.w);
    }
    settings.arabic = false;
}

static void EmptyFolder(const wstring& folder) // only ever inside this run's own
{
    WIN32_FIND_DATAW found;
    HANDLE search = FindFirstFileW((folder + L"\\*").c_str(), &found);
    if (search == INVALID_HANDLE_VALUE) return;
    do if (!(found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) DeleteFileW((folder + L"\\" + found.cFileName).c_str()); while (FindNextFileW(search, &found));
    FindClose(search);
    RemoveDirectoryW(folder.c_str());
}

extern bool neverSave; // settings.cpp

void TestSharing()
{
    const Settings before = settings;
    neverSave = true;
    TestCodes();
    TestPrivate();
    TestHiding();
    TestBackdrop();
    TestEditing();
    TestHistory();
    TestDragging();
    CHECK(WaitForSingleObject(CreateThread(nullptr, 0, WholeDrag, nullptr, 0, nullptr), 20000) == WAIT_OBJECT_0);
    TestGif();
    TestNotes();
    EmptyFolder(TestFolder() + L"\\mine");
    EmptyFolder(TestFolder() + L"\\dropped here");
    settings = before;
    neverSave = false;
}

// ---------------------------------------------------------------- by hand

int ReadCodesIn(const wchar_t* list) // a text file with one picture on every line
{
    FILE* file = nullptr;
    if (_wfopen_s(&file, list, L"rt") || !file) return 1;
    wchar_t line[1024];
    while (fgetws(line, 1024, file))
    {
        wstring path = line;
        while (!path.empty() && path.back() <= L' ') path.pop_back();
        const ImageRef image = LoadImageFile(path);
        const ULONGLONG start = GetTickCount64();
        wstring all;
        if (image) for (const wstring& text : ReadCodes(*image)) all += (all.empty() ? L"" : L"\x1F") + text;
        printf("%s\t%llu\t%s\n", Utf8(path).c_str(), GetTickCount64() - start, Utf8(all).c_str());
    }
    fclose(file);
    return 0;
}

int GifTest(wchar_t** a) // gif in.mp4 out.gif width height
{
    std::atomic<int> percent{ 0 };
    std::atomic<bool> stop{ false };
    int64_t bytes = 0;
    const ULONGLONG start = GetTickCount64();
    const GifResult result = MakeGif(a[0], a[1], { _wtoi(a[2]), _wtoi(a[3]) }, percent, stop, &bytes);
    printf("result %d, %lld bytes, %llu ms\n", (int)result, bytes, GetTickCount64() - start);
    return (int)result;
}

int Mounts(const wchar_t* folder)
{
    const ImageRef picture = Crop(*Desktop(1600, 900, 1), Box(140, 90, 860, 520));
    for (int style = 1; style <= kBackdrops; style++)
        WriteFileTo(wstring(folder) + L"\\mount-" + std::to_wstring(style) + L".png", Encode(*Mount(*picture, { style, 1, true, true }, 1), false));
    return 0;
}

int PrivateIn(const wchar_t* path)
{
    struct Answers : Window { LRESULT On(UINT m, WPARAM w, LPARAM l) override { if (m == WM_PRIVATE) got.reset((PrivateAreas*)l); return Window::On(m, w, l); } std::unique_ptr<PrivateAreas> got; } box;
    box.Open(0, WS_POPUP, Box(0, 0, 1, 1), L"answers");
    FindPrivateAsync(box.hwnd, LoadImageFile(path), 1);
    MSG msg;
    while (!box.got && GetMessageW(&msg, nullptr, 0, 0) > 0) DispatchMessageW(&msg);
    for (const RECT& r : box.got->areas) printf("%ld %ld %ld %ld\n", r.left, r.top, r.right, r.bottom);
    return 0;
}

// ---------------------------------------------------------------- the pictures in the read-me, drawn by Snipt itself

static ImageRef Frozen(Overlay& o, RECT part)
{
    o.Render(Box(0, 0, o.back.w, o.back.h));
    return Crop(*o.back.ToImage(), part);
}

static void Put(Surface& s, const Image& image, int x, int y) { s.DrawImage(image, Box(x, y, image.w, image.h)); }

static PrivateAreas FoundIn(ImageRef image)
{
    struct Answers : Window { LRESULT On(UINT m, WPARAM w, LPARAM l) override { if (m == WM_PRIVATE) got.reset((PrivateAreas*)l); return Window::On(m, w, l); } std::unique_ptr<PrivateAreas> got; } box;
    box.Open(0, WS_POPUP, Box(0, 0, 1, 1), L"answers");
    FindPrivateAsync(box.hwnd, image, 1);
    MSG msg;
    while (!box.got && GetMessageW(&msg, nullptr, 0, 0) > 0) DispatchMessageW(&msg);
    PrivateAreas found = *box.got;
    box.Destroy();
    return found;
}

int Pictures(const wchar_t* folder)
{
    neverSave = true;
    settings = Settings();
    settings.arabic = settings.dark = false;
    settings.folder = TestFolder() + L"\\mine";
    settings.backdrop = 3;
    const RECT tile = Box(0, 0, 1120, 700), window = Box(140, 90, 860, 520), tree = Box(140, 126, 230, 484);
    auto save = [&](const Image& image, const wchar_t* name) { WriteFileTo(wstring(folder) + L"\\" + name + L".png", Encode(image, false)); };
    auto paper = [](Surface& s, int w, int h, float grid) { s.Create(w, h); s.Begin(); s.Paper(Box(0, 0, w, h), grid); };
    auto done = [&](Surface& s, const wchar_t* name) { s.End(); save(*s.ToImage(), name); };
    ImageRef marked;

    {   // Point and click
        Rig rig(Mode::Area);
        rig.overlay.Learn({ { kFolder, Box(172, 330, 470, 256), true } });
        rig.overlay.Drag({ 560, 430 }, false);
        save(*Frozen(rig.overlay, tile), L"point");
    }
    settings.copyRightAway = false;
    {   // Marking up
        Rig rig(Mode::Area);
        rig.DragFrom({ window.left, window.top }, { window.right, window.bottom });
        rig.overlay.KeyDown('H', false, false);
        rig.DragFrom({ 176, 215 }, { 520, 215 }, true);
        rig.overlay.KeyDown('R', false, false);
        rig.DragFrom({ 530, 378 }, { 616, 598 });
        rig.overlay.KeyDown('A', false, false);
        rig.DragFrom({ 760, 330 }, { 634, 400 });
        rig.overlay.KeyDown('N', false, false);
        rig.DragFrom({ 576, 168 }, { 576, 168 });
        rig.overlay.KeyDown('T', false, false);
        rig.overlay.KeyDown('2', false, false);
        rig.overlay.Down({ 770, 290 });
        rig.overlay.Up({ 770, 290 }, false);
        for (wchar_t c : wstring(L"Best month yet")) rig.overlay.Type(c);
        rig.overlay.KeyDown(VK_ESCAPE, false, false);
        marked = Frozen(rig.overlay, tile);
        save(*marked, L"markup");
    }
    {   // On a background
        Rig rig(Mode::Area);
        rig.DragFrom({ 160, 130 }, { 760, 450 });
        rig.overlay.KeyDown('F', false, false);
        save(*Frozen(rig.overlay, tile), L"background");
    }
    {   // Covered by the real search, not by hand
        Rig rig(Mode::Area);
        rig.overlay.onHide = [&](ImageRef image, int ticket) { PrivateAreas found = FoundIn(image); found.ticket = ticket; rig.overlay.Hide(found); };
        rig.DragFrom({ window.left, window.top }, { window.right, window.bottom });
        rig.overlay.KeyDown('X', false, false);
        save(*Frozen(rig.overlay, tile), L"hide");
    }
    {   // After a snip: the notes, and the week
        const ImageRef desktop = Desktop(1600, 900, 1);
        const RECT cuts[] = { window, Box(1060, 260, 380, 380), Box(160, 320, 500, 280), Box(160, 130, 600, 200), Box(500, 160, 900, 520), Box(172, 135, 420, 70) };
        std::vector<Snip> snips;
        std::vector<ImageRef> pictures;
        SYSTEMTIME now;
        GetLocalTime(&now);
        for (int i = 0; i < 12; i++)
        {
            SYSTEMTIME t = now;
            t.wHour = (WORD)(16 - i);
            t.wMinute = (WORD)((i * 17 + 5) % 60);
            const bool film = i == 3;
            snips.push_back({ L"", film ? L"a.mp4" : L"a.png", t, film });
            ImageRef p = Crop(*desktop, cuts[(i * 5) % 6]);
            if (i % 4 == 1) p = Mount(*p, { 1 + i % 6, 1, true, true }, 1);
            const double k = 120.0 / 78;
            const int w = std::min(p->w, (int)(p->h * k)), h = std::min(p->h, (int)(p->w / k));
            pictures.push_back(film ? nullptr : ShrinkTo(*Crop(*p, Box((p->w - w) / 2, (p->h - h) / 2, w, h)), 156, 102));
        }
        History h;
        h.scale = 1.3f;
        h.screen = { Box(0, 0, 1920, 1080), Box(0, 0, 1920, 1032), 1, true };
        h.Load(snips);
        for (size_t i = 0; i < pictures.size(); i++) if (h.thumbs[i] = pictures[i]; h.thumbs[i]) for (int k = 0; k < h.thumbs[i]->w * h.thumbs[i]->h; k++) h.thumbs[i]->px[k] |= 0xFF000000;
        h.hot = History::IdOf(4, History::DoEdit);
        h.Render();
        Surface s;
        paper(s, W(tile), H(tile), 1.5f);
        Put(s, *h.back.ToImage(), 596, (H(tile) - h.back.h) / 2);
        int y = 176;
        for (int kind = 0; kind < 3; kind++)
        {
            Toast t;
            t.scale = 1.3f;
            t.note.title = L(kind == 0 ? S::Copied : kind == 1 ? S::SavedAndCopied : S::CodeCopied);
            t.note.text = kind == 0 ? L"860 \u00D7 520" : kind == 1 ? L"Screen recording.mp4" : L"https://example.com/menu";
            if (kind == 0) { t.note.image = Crop(*desktop, window); t.note.copy = L"x"; t.over = true; }
            if (kind == 1) { t.note.file = L"x"; t.note.gif = { 640, 360 }; t.over = true; t.hot = Toast::DoGif; }
            if (kind == 2) t.note.link = t.note.text;
            t.Render();
            Put(s, *t.back.ToImage(), 48, y);
            y += t.back.h + 34;
        }
        done(s, L"recent");
    }
    {   // Recording
        RecordBar bar;
        bar.area = window;
        bar.lines = 1080;
        bar.stage = RecordBar::Ready;
        bar.Render();
        Surface s;
        s.Create(1600, 900);
        s.Begin();
        Put(s, *Desktop(1600, 900, 1), 0, 0);
        s.Frame(Grow(window, 2), Accent(), 2);
        Put(s, *bar.back.ToImage(), (window.left + window.right - bar.back.w) / 2, window.bottom + 12);
        s.End();
        save(*Crop(*s.ToImage(), tile), L"record");
    }
    for (bool night : { false, true }) // the menu: English by day, Arabic by night
    {
        settings.copyRightAway = true;
        settings.arabic = settings.dark = night;
        settings.folder = L"C:\\Users\\Someone\\Pictures\\Snipt";
        Widget menu;
        menu.open = true;
        menu.Render();
        save(*menu.back.ToImage(), night ? L"widget-arabic" : L"widget");
        settings.arabic = settings.dark = false;
    }
    {   // The logo alone, in the size GitHub shows when someone shares the link
        Surface s;
        paper(s, 1280, 640, 2.5f);
        const float high = 188, wide = 152 * high / 32;
        s.Wordmark(roundf((1280 - wide) / 2), roundf((640 - high) / 2), high, kInk);
        done(s, L"logo");
    }
    {   // The banner
        settings.copyRightAway = true;
        Widget menu;
        menu.scale = 1.25f;
        menu.hot = Widget::TileFirst;
        menu.Render();
        Surface s;
        paper(s, 1600, 760, 2);
        s.Wordmark(96, 96, 84, kInk);
        s.Write(L"Screenshots and screen video for Windows,", Box(96, 218, 620, 46), 27, kInk);
        s.Write(L"in one small file.", Box(96, 256, 620, 46), 27, kInk);
        const ImageRef shot = Crop(*marked, Box(100, 40, 940, 621));
        s.Fill(Grow(Box(740, 65, shot->w, shot->h), 1), kInk);
        Put(s, *shot, 740, 65);
        const RECT at = Box(96, 760 - 48 - menu.back.h, menu.back.w, menu.back.h);
        Put(s, *menu.back.ToImage(), at.left, at.top);
        done(s, L"banner");
    }
    return 0;
}
