// Finding the artboards on a canvas, and the picture in a preview. Design and video programs draw them themselves and tell nobody
// where they are, but they all put them on a plain ground. So this looks for straight-sided areas with one colour around them,
// in the frozen picture of the screen. Nothing is asked of the program.
#include "parts.h"
#include <map>

namespace
{
    struct Piece { int line, from, to; }; // a straight piece of an edge: on this row or column, from here to there
    struct Edges { std::vector<Piece> top, bottom, left, right; }; // right and bottom: just past the last pixel, as in a RECT

    const int kShortest = 24; // shorter pieces are letters and details
    const int kSmallest = 40; // an artboard zoomed out further than this is not worth a click
    const size_t kMost = 1500; // of each kind, the longest ones. Only a page full of details has more

    bool Alike(Argb a, Argb b, int slack)
    {
        for (int shift : { 0, 8, 16 }) if (abs((int)(a >> shift & 255) - (int)(b >> shift & 255)) > slack) return false;
        return true;
    }

    // The colours there is most of. The ground is one of them, though a white artboard up close can easily cover more.
    std::vector<Argb> Grounds(const Image& shot, const RECT& pane)
    {
        std::vector<Argb> seen;
        const int step = std::max(1, (int)sqrt((double)W(pane) * H(pane) / 20000));
        for (int y = pane.top + step / 2; y < pane.bottom; y += step)
            for (int x = pane.left + step / 2; x < pane.right; x += step) seen.push_back(shot.Row(y)[x] & 0xFFFFFF);
        std::sort(seen.begin(), seen.end());
        std::vector<std::pair<size_t, Argb>> counted;
        for (size_t i = 0, next; i < seen.size(); i = next)
        {
            for (next = i; next < seen.size() && seen[next] == seen[i];) next++;
            if ((next - i) * 50 >= seen.size()) counted.push_back({ next - i, seen[i] });
        }
        std::sort(counted.rbegin(), counted.rend());
        std::vector<Argb> grounds;
        for (auto& [count, colour] : counted) if (grounds.size() < 3) grounds.push_back(colour);
        return grounds;
    }

    // Every straight edge between the ground and something else. What lies outside the pane counts as ground, so that an
    // artboard that runs out of sight still has four sides.
    Edges EdgesOn(const Image& shot, const RECT& pane, Argb ground)
    {
        Edges edges;
        const int w = W(pane), h = H(pane);
        std::vector<uint8_t> above(w + 2, 1), here(w + 2, 1);
        std::vector<int> left(w + 1, -1), right(w + 1, -1); // where the piece in each column began
        for (int y = 0; y <= h; y++)
        {
            if (y < h)
            {
                const Argb* row = shot.Row(pane.top + y) + pane.left;
                Argb last = ground;
                uint8_t same = 1;
                for (int x = 0; x < w; x++)
                {
                    const Argb c = row[x] & 0xFFFFFF;
                    if (c != last) { last = c; same = Alike(c, ground, 2); }
                    here[x + 1] = same;
                }
            }
            else std::fill(here.begin(), here.end(), (uint8_t)1);
            int top = -1, bottom = -1;
            for (int x = 0; x <= w; x++)
            {
                const bool a = above[x + 1] != 0, b = here[x + 1] != 0, before = here[x] != 0;
                const bool t = x < w && a && !b, u = x < w && !a && b;
                if (t && top < 0) top = x;
                if (!t && top >= 0) { if (x - top >= kShortest) edges.top.push_back({ y, top, x }); top = -1; }
                if (u && bottom < 0) bottom = x;
                if (!u && bottom >= 0) { if (x - bottom >= kShortest) edges.bottom.push_back({ y, bottom, x }); bottom = -1; }
                const bool l = before && !b, r = !before && b;
                if (l && left[x] < 0) left[x] = y;
                if (!l && left[x] >= 0) { if (y - left[x] >= kShortest) edges.left.push_back({ x, left[x], y }); left[x] = -1; }
                if (r && right[x] < 0) right[x] = y;
                if (!r && right[x] >= 0) { if (y - right[x] >= kShortest) edges.right.push_back({ x, right[x], y }); right[x] = -1; }
            }
            above.swap(here);
        }
        for (auto* kind : { &edges.top, &edges.bottom, &edges.left, &edges.right })
            if (kind->size() > kMost)
            {
                std::nth_element(kind->begin(), kind->begin() + kMost, kind->end(), [](const Piece& a, const Piece& b) { return a.to - a.from > b.to - b.from; });
                kind->resize(kMost);
            }
        return edges;
    }

    // The pieces of each line, so that a side with something lying across it can be added up.
    struct Lines
    {
        std::map<int, std::vector<std::pair<int, int>>> on;
        explicit Lines(const std::vector<Piece>& runs) { for (const Piece& r : runs) on[r.line].push_back({ r.from, r.to }); }
        double Covered(int line, int from, int to) const
        {
            std::vector<std::pair<int, int>> pieces; // a blended edge can fall on either of two lines
            for (auto it = on.lower_bound(line - 1); it != on.end() && it->first <= line + 1; ++it)
                for (auto [a, b] : it->second) if (a < to && b > from) pieces.push_back({ std::max(a, from), std::min(b, to) });
            std::sort(pieces.begin(), pieces.end());
            int sum = 0, upTo = from;
            for (auto [a, b] : pieces) { sum += std::max(0, b - std::max(a, upTo)); upTo = std::max(upTo, b); }
            return (double)sum / std::max(1, to - from);
        }
    };

    bool Reaches(const Piece& run, int at) { return at >= run.from - 3 && at <= run.to + 3; }

    // A pixel on one of the four sides of a rectangle, so far along it and so far in.
    Argb On(const Image& shot, const RECT& r, int side, int along, int in)
    {
        switch (side)
        {
        case 0: return shot.Row(r.top + in)[r.left + along] & 0xFFFFFF;
        case 1: return shot.Row(r.bottom - 1 - in)[r.left + along] & 0xFFFFFF;
        case 2: return shot.Row(r.top + along)[r.left + in] & 0xFFFFFF;
        default: return shot.Row(r.top + along)[r.right - 1 - in] & 0xFFFFFF;
        }
    }

    // Is there something behind all four sides? A thin line around nothing is a selection, not a picture.
    bool Filled(const Image& shot, const RECT& r, Argb ground)
    {
        for (int side = 0; side < 4; side++)
        {
            const int length = side < 2 ? W(r) : H(r);
            int solid = 0;
            for (int i = 0; i < 64; i++) solid += !Alike(On(shot, r, side, (2 * i + 1) * length / 128, 5), ground, 2);
            if (solid < 48) return false;
        }
        return true;
    }

    // Is there a strip of ground through it, at least half of the way? Then it is several artboards next to each other, perhaps
    // with something lying across the gap. Dark artwork can have a strip of the same colour, but that one stops at the outline.
    bool Split(const Image& shot, const RECT& r, Argb ground)
    {
        for (const bool across : { false, true })
        {
            const int lines = across ? H(r) : W(r), length = across ? W(r) : H(r);
            auto plain = [&](int line, int samples, int allowed) // stops at the first few that are not
            {
                for (int i = 0; i < samples; i++)
                {
                    const int along = (int)((2 * i + 1) * (int64_t)length / (2 * samples));
                    const Argb c = across ? shot.Row(r.top + line)[r.left + along] : shot.Row(r.top + along)[r.left + line];
                    if (!Alike(c, ground, 2) && allowed-- == 0) return false;
                }
                return true;
            };
            auto open = [&](int line, int along) { return Alike(across ? shot.Row(r.top + line)[r.left + along] : shot.Row(r.top + along)[r.left + line], ground, 2); };
            for (int line = 1; line < lines - 1; line++)
                if ((open(line, 0) || open(line, length - 1)) && plain(line, 24, 11) && plain(line, length, length / 2)) return true;
        }
        return false;
    }

    // Takes off the thin line that the program draws around an artboard. A line is one colour for most of its length, whatever
    // lies across it, and plainly different from what is behind it.
    RECT WithoutOutline(const Image& shot, const RECT& r)
    {
        struct Count { int same = 0, apart = 0; }; // of 112
        auto count = [&](int side, int in, Argb colour)
        {
            const int length = side < 2 ? W(r) : H(r);
            Count c;
            for (int i = 8; i < 120; i++)
            {
                const int along = (2 * i + 1) * length / 256;
                if (!Alike(On(shot, r, side, along, in), colour, 10)) continue;
                c.same++;
                c.apart += !Alike(On(shot, r, side, along, in + 1), colour, 8);
            }
            return c;
        };
        int thick[4] = {}, sides = 0, most = 0;
        Argb line = 0;
        for (int side = 0; side < 4; side++)
            for (int in = 3; in >= 0 && !thick[side]; in--)
                for (int part = 1; part <= 5 && !thick[side]; part++)
                {
                    const Argb colour = On(shot, r, side, part * (side < 2 ? W(r) : H(r)) / 6, in);
                    const Count c = count(side, in, colour);
                    if (c.same < 67 || c.apart * 10 < c.same * 7) continue;
                    thick[side] = in + 1;
                    line = colour;
                    most = std::max(most, in + 1);
                    sides++;
                }
        if (sides >= 2) // then the others have it too, though most of it may be hidden
            for (int side = 0; side < 4; side++)
                for (int in = most - 1; in >= 0 && !thick[side]; in--)
                    if (const Count c = count(side, in, line); c.same >= 16 && c.apart * 10 >= c.same * 7) thick[side] = in + 1;
        return { r.left + thick[2], r.top + thick[0], r.right - thick[3], r.bottom - thick[1] };
    }

    bool Close(const RECT& a, const RECT& b, int slack)
    {
        return abs(a.left - b.left) <= slack && abs(a.top - b.top) <= slack && abs(a.right - b.right) <= slack && abs(a.bottom - b.bottom) <= slack;
    }
}

std::vector<RECT> Frames(const Image& shot, RECT pane)
{
    pane = Clip(pane, Box(0, 0, shot.w, shot.h));
    std::vector<RECT> frames;
    if (W(pane) < 2 * kSmallest || H(pane) < 2 * kSmallest) return frames;
    for (const Argb ground : Grounds(shot, pane))
    {
        const Edges edges = EdgesOn(shot, pane, ground);
        const Lines top(edges.top), bottom(edges.bottom), left(edges.left), right(edges.right);
        // Two opposite corners make a rectangle, whichever two. Artwork that runs over the edge can hide the others.
        std::vector<POINT> corners[4]; // top left, bottom right, top right, bottom left
        for (const Piece& t : edges.top)
        {
            for (const Piece& l : edges.left) if (abs(t.from - l.line) <= 3 && Reaches(l, t.line)) corners[0].push_back({ l.line, t.line });
            for (const Piece& r : edges.right) if (abs(t.to - r.line) <= 3 && Reaches(r, t.line)) corners[2].push_back({ r.line, t.line });
        }
        for (const Piece& b : edges.bottom)
        {
            for (const Piece& r : edges.right) if (abs(b.to - r.line) <= 3 && Reaches(r, b.line)) corners[1].push_back({ r.line, b.line });
            for (const Piece& l : edges.left) if (abs(b.from - l.line) <= 3 && Reaches(l, b.line)) corners[3].push_back({ l.line, b.line });
        }
        for (auto& kind : corners) if (kind.size() > kMost) kind.resize(kMost);

        struct Found { RECT r; double sides; };
        std::vector<Found> found;
        auto consider = [&](RECT r)
        {
            if (W(r) < kSmallest || H(r) < kSmallest) return;
            const double t = top.Covered(r.top, r.left, r.right), b = bottom.Covered(r.bottom, r.left, r.right);
            const double l = left.Covered(r.left, r.top, r.bottom), e = right.Covered(r.right, r.top, r.bottom);
            // Where it runs out of sight there is nothing to see. Of the rest, something may hide a part.
            double seen = 0;
            int sides = 0;
            for (auto [covered, cut] : { std::pair(t, r.top == 0), std::pair(b, r.bottom == H(pane)), std::pair(l, r.left == 0), std::pair(e, r.right == W(pane)) })
                if (!cut) { seen += covered; sides++; }
            if (seen < sides * (sides > 2 ? 0.625 : 0.8)) return;
            r = Shift(r, pane.left, pane.top);
            if (Close(r, pane, 6) || !Filled(shot, r, ground)) return;
            for (Found& f : found)
                if (Close(f.r, r, 4)) { if (t + b + l + e > f.sides) f = { r, t + b + l + e }; return; }
            if (Split(shot, r, ground)) return;
            found.push_back({ r, t + b + l + e });
        };
        for (POINT a : corners[0]) for (POINT b : corners[1]) consider({ a.x, a.y, b.x, b.y });
        for (POINT a : corners[2]) for (POINT b : corners[3]) consider({ b.x, a.y, a.x, b.y });
        for (const Found& f : found)
        {
            const RECT r = WithoutOutline(shot, f.r);
            if (std::none_of(frames.begin(), frames.end(), [&](const RECT& other) { return Close(other, r, 4); })) frames.push_back(r);
        }
    }
    std::sort(frames.begin(), frames.end(), [](const RECT& a, const RECT& b) { return (int64_t)W(a) * H(a) > (int64_t)W(b) * H(b); });
    return frames;
}

Canvas CanvasOf(HWND window)
{
    static const struct { const wchar_t* name; Canvas canvas; } programs[] =
    {
        { L"Illustrator.exe", Canvas::Artboards }, { L"Photoshop.exe", Canvas::Artboards }, { L"InDesign.exe", Canvas::Artboards },
        { L"Adobe Premiere Pro.exe", Canvas::Preview }, { L"AfterFX.exe", Canvas::Preview }, { L"Adobe Media Encoder.exe", Canvas::Preview },
        { L"Resolve.exe", Canvas::Preview }, { L"CapCut.exe", Canvas::Preview },
    };
    DWORD id = 0, length = 1024;
    wchar_t path[1024];
    GetWindowThreadProcessId(window, &id);
    HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, id);
    if (!process) return Canvas::None;
    const bool told = QueryFullProcessImageNameW(process, 0, path, &length) != 0;
    CloseHandle(process);
    if (told)
        for (const auto& program : programs)
            if (const wchar_t* name = wcsrchr(path, L'\\'); name && !_wcsicmp(name + 1, program.name)) return program.canvas;
    return Canvas::None;
}
