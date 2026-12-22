// Reads QR codes in a picture, on this PC, with nothing but the picture. All sizes and correction levels, any angle,
// light on dark as well as dark on light, and several codes at once.
#include "snipt.h"
#include <bit>

namespace
{
struct Bits // the picture in black and white
{
    int w, h;
    std::vector<uint8_t> dark;
    bool At(int x, int y) const { return x >= 0 && y >= 0 && x < w && y < h && dark[(size_t)y * w + x]; }
};

struct Finder { float x, y, module; int hits; }; // one of the three big squares

// ---------------------------------------------------------------- the standard's tables

const int8_t checkPerBlock[4][40] = // L M Q H
{
    { 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30 },
    { 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28 },
    { 13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30 },
    { 17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30 },
};
const int8_t blockCount[4][40] =
{
    { 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25 },
    { 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49 },
    { 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68 },
    { 1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81 },
};

int Codewords(int version) // data and correction together
{
    int modules = (16 * version + 128) * version + 64;
    if (version >= 2)
    {
        const int n = version / 7 + 2;
        modules -= (25 * n - 10) * n - 55;
        if (version >= 7) modules -= 36;
    }
    return modules / 8;
}

std::vector<int> AlignmentCentres(int version)
{
    if (version < 2) return {};
    const int n = version / 7 + 2, step = version == 32 ? 26 : (version * 4 + n * 2 + 1) / (n * 2 - 2) * 2;
    std::vector<int> at(n, 6);
    for (int i = n - 1, p = version * 4 + 10; i >= 1; i--, p -= step) at[i] = p;
    return at;
}

// ---------------------------------------------------------------- error correction, over GF(256)

struct Field
{
    uint8_t power[512], logarithm[256] = {};
    Field()
    {
        int x = 1;
        for (int i = 0; i < 255; i++) { power[i] = power[i + 255] = (uint8_t)x; logarithm[x] = (uint8_t)i; x <<= 1; if (x & 256) x ^= 0x11D; }
        power[510] = power[511] = 1;
    }
    uint8_t Times(uint8_t a, uint8_t b) const { return a && b ? power[logarithm[a] + logarithm[b]] : 0; }
    uint8_t Over(uint8_t a, uint8_t b) const { return a ? power[logarithm[a] + 255 - logarithm[b]] : 0; }
};

// Repairs one block where it stands. False when too much of it is wrong.
bool Repair(std::vector<uint8_t>& block, int check)
{
    static const Field f;
    const int n = (int)block.size();
    auto syndromes = [&](std::vector<uint8_t>& s)
    {
        bool clean = true;
        for (int i = 0; i < check; i++)
        {
            uint8_t sum = 0;
            for (uint8_t b : block) sum = f.Times(sum, f.power[i]) ^ b;
            s[i] = sum;
            clean &= sum == 0;
        }
        return clean;
    };
    std::vector<uint8_t> s(check);
    if (syndromes(s)) return true;

    // Berlekamp-Massey: the shortest polynomial that explains the syndromes has its roots where the errors are
    std::vector<uint8_t> found(check + 1), before(check + 1), was;
    found[0] = before[0] = 1;
    int errors = 0, gap = 1;
    uint8_t scale = 1;
    for (int i = 0; i < check; i++)
    {
        uint8_t off = s[i];
        for (int j = 1; j <= errors; j++) off ^= f.Times(found[j], s[i - j]);
        if (!off) { gap++; continue; }
        was = found;
        const uint8_t factor = f.Over(off, scale);
        for (int j = gap; j <= check; j++) found[j] ^= f.Times(factor, before[j - gap]);
        if (2 * errors > i) { gap++; continue; }
        errors = i + 1 - errors;
        before = was;
        scale = off;
        gap = 1;
    }
    if (errors * 2 > check) return false;
    std::vector<uint8_t> value(check); // syndromes times locator
    for (int i = 0; i < check; i++) for (int j = 0; j <= i && j <= errors; j++) value[i] ^= f.Times(found[j], s[i - j]);
    int fixed = 0;
    for (int place = 0; place < n; place++) // counted from the end of the block
    {
        const uint8_t back = f.power[(255 - place % 255) % 255];
        uint8_t sum = 0, slope = 0, top = 0, x = 1;
        for (int j = 0; j <= errors; j++, x = f.Times(x, back))
        {
            sum ^= f.Times(found[j], x);
            if (j & 1) slope ^= f.Times(found[j], x);
        }
        if (sum) continue;
        x = 1;
        for (int j = 0; j < check; j++, x = f.Times(x, back)) top ^= f.Times(value[j], x);
        if (!slope) return false;
        block[n - 1 - place] ^= f.Over(top, slope);
        fixed++;
    }
    return fixed == errors && syndromes(s);
}

// ---------------------------------------------------------------- from modules to words

struct Grid
{
    int size;
    std::vector<uint8_t> dark;
    bool At(int x, int y) const { return dark[(size_t)y * size + x] != 0; }
};

wstring FromBytes(const std::string& bytes, UINT page)
{
    if (bytes.empty()) return L"";
    const DWORD strict = page == CP_UTF8 ? MB_ERR_INVALID_CHARS : 0;
    int n = MultiByteToWideChar(page, strict, bytes.data(), (int)bytes.size(), nullptr, 0);
    if (!n && page == CP_UTF8) return FromBytes(bytes, 1252);
    wstring text(n, 0);
    MultiByteToWideChar(page, strict, bytes.data(), (int)bytes.size(), &text[0], n);
    return text;
}

bool Words(const std::vector<uint8_t>& data, int version, wstring& text)
{
    size_t at = 0;
    const size_t all = data.size() * 8;
    bool ok = true;
    auto take = [&](int n)
    {
        int v = 0;
        for (; n-- > 0; at++) { if (at >= all) { ok = false; return 0; } v = v << 1 | (data[at / 8] >> (7 - at % 8) & 1); }
        return v;
    };
    const int wide = version < 10 ? 0 : version < 27 ? 1 : 2;
    std::string bytes; // kept together: one character may be split between two segments
    UINT page = CP_UTF8;
    auto flush = [&] { text += FromBytes(bytes, page); bytes.clear(); };
    while (ok && all - at >= 4)
    {
        const int kind = take(4);
        if (kind == 0) break;
        if (kind == 1) // digits, three to every ten bits
        {
            static const int counts[] = { 10, 12, 14 };
            flush();
            for (int n = take(counts[wide]); n > 0 && ok; n -= 3)
            {
                const int digits = std::min(n, 3), v = take(digits == 3 ? 10 : digits == 2 ? 7 : 4);
                wchar_t part[8];
                swprintf_s(part, L"%0*d", digits, v);
                text += part;
            }
        }
        else if (kind == 2)
        {
            static const int counts[] = { 9, 11, 13 };
            static const wchar_t letters[] = L"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
            flush();
            for (int n = take(counts[wide]); n > 0 && ok; n -= 2)
            {
                const int v = take(n > 1 ? 11 : 6);
                if (v >= (n > 1 ? 45 * 45 : 45)) return false;
                if (n > 1) text += letters[v / 45];
                text += letters[v % 45];
            }
        }
        else if (kind == 4) for (int n = take(wide ? 16 : 8); n > 0 && ok; n--) bytes += (char)take(8);
        else if (kind == 8)
        {
            static const int counts[] = { 8, 10, 12 };
            flush();
            std::string pairs;
            for (int n = take(counts[wide]); n > 0 && ok; n--)
            {
                const int v = take(13), joined = v / 0xC0 << 8 | v % 0xC0, code = joined + (joined < 0x1F00 ? 0x8140 : 0xC140);
                pairs += (char)(code >> 8);
                pairs += (char)code;
            }
            text += FromBytes(pairs, 932);
        }
        else if (kind == 7) // which alphabet the bytes that follow are in
        {
            flush();
            int v = take(8);
            if (v & 0x80) v = (v & 0x40) ? (v & 0x1F) << 16 | take(16) : (v & 0x3F) << 8 | take(8);
            page = v == 20 ? 932 : v == 8 ? 28596 : v == 24 ? 1256 : v == 1 || v == 3 ? 1252 : CP_UTF8;
        }
        else if (kind == 3) take(16); // one of several codes that belong together
        else if (kind == 9) take(8);
        else if (kind != 5) return false;
    }
    flush();
    return ok && !text.empty();
}

bool Decode(const Grid& g, wstring& text)
{
    const int size = g.size, version = (size - 17) / 4;
    // The level and mask, written twice and well protected
    static const POINT first[15] = { { 8, 0 }, { 8, 1 }, { 8, 2 }, { 8, 3 }, { 8, 4 }, { 8, 5 }, { 8, 7 }, { 8, 8 }, { 7, 8 }, { 5, 8 }, { 4, 8 }, { 3, 8 }, { 2, 8 }, { 1, 8 }, { 0, 8 } };
    int one = 0, two = 0, best = 99, format = 0;
    for (int i = 0; i < 15; i++)
    {
        one |= g.At(first[i].x, first[i].y) << i;
        two |= (i < 8 ? g.At(size - 1 - i, 8) : g.At(8, size - 15 + i)) << i;
    }
    for (int candidate = 0; candidate < 32; candidate++)
    {
        int rest = candidate;
        for (int i = 0; i < 10; i++) rest = rest << 1 ^ (rest >> 9) * 0x537;
        const int code = (candidate << 10 | rest) ^ 0x5412;
        for (int read : { one, two })
        {
            const int wrong = std::popcount((unsigned)(read ^ code));
            if (wrong < best) { best = wrong; format = candidate; }
        }
    }
    if (best > 3) return false;
    static const int levels[] = { 1, 0, 3, 2 };
    const int level = levels[format >> 3], mask = format & 7;

    std::vector<uint8_t> fixed((size_t)size * size); // the parts that never carry data
    auto mark = [&](int x, int y, int w, int h) { for (int v = y; v < y + h; v++) for (int u = x; u < x + w; u++) fixed[(size_t)v * size + u] = 1; };
    mark(0, 0, 9, 9);
    mark(size - 8, 0, 8, 9);
    mark(0, size - 8, 9, 8);
    mark(6, 0, 1, size);
    mark(0, 6, size, 1);
    if (version >= 7) { mark(size - 11, 0, 3, 6); mark(0, size - 11, 6, 3); }
    const std::vector<int> centres = AlignmentCentres(version);
    for (int a : centres) for (int b : centres)
        if (!((a == 6 && b == 6) || (a == 6 && b == size - 7) || (a == size - 7 && b == 6))) mark(a - 2, b - 2, 5, 5);

    std::vector<uint8_t> raw(Codewords(version));
    size_t bit = 0;
    for (int right = size - 1; right >= 1; right -= 2) // two columns at a time, up and down in turn
    {
        if (right == 6) right = 5;
        for (int i = 0; i < size; i++)
            for (int j = 0; j < 2; j++)
            {
                const int x = right - j, y = (right + 1) & 2 ? i : size - 1 - i;
                if (fixed[(size_t)y * size + x] || bit >= raw.size() * 8) continue;
                bool flip = false;
                switch (mask)
                {
                case 0: flip = (x + y) % 2 == 0; break;
                case 1: flip = y % 2 == 0; break;
                case 2: flip = x % 3 == 0; break;
                case 3: flip = (x + y) % 3 == 0; break;
                case 4: flip = (x / 3 + y / 2) % 2 == 0; break;
                case 5: flip = x * y % 2 + x * y % 3 == 0; break;
                case 6: flip = (x * y % 2 + x * y % 3) % 2 == 0; break;
                case 7: flip = ((x + y) % 2 + x * y % 3) % 2 == 0; break;
                }
                if (g.At(x, y) != flip) raw[bit / 8] |= 0x80 >> bit % 8;
                bit++;
            }
    }

    const int blocks = blockCount[level][version - 1], check = checkPerBlock[level][version - 1], total = (int)raw.size();
    const int shortOnes = blocks - total % blocks, shortData = total / blocks - check;
    std::vector<std::vector<uint8_t>> parts(blocks);
    size_t at = 0;
    for (int i = 0; i <= shortData; i++) for (int b = 0; b < blocks; b++) if (i < shortData || b >= shortOnes) parts[b].push_back(raw[at++]);
    for (int i = 0; i < check; i++) for (int b = 0; b < blocks; b++) parts[b].push_back(raw[at++]);
    std::vector<uint8_t> data;
    for (auto& part : parts)
    {
        if (!Repair(part, check)) return false;
        data.insert(data.end(), part.begin(), part.end() - check);
    }
    return Words(data, version, text);
}

// ---------------------------------------------------------------- finding them

Bits Threshold(const std::vector<uint8_t>& grey, int w, int h, int way) // 0: one level for everything, 1: whatever is around decides
{
    Bits out{ w, h, std::vector<uint8_t>((size_t)w * h) };
    if (way == 0)
    {
        int64_t counts[256] = {}, all = (int64_t)w * h, sum = 0, below = 0, darker = 0;
        for (uint8_t v : grey) counts[v]++;
        for (int i = 0; i < 256; i++) sum += i * counts[i];
        double best = -1;
        int level = 127;
        for (int i = 0; i < 255; i++) // Otsu: the split that leaves the two sides furthest apart
        {
            below += counts[i];
            darker += i * counts[i];
            if (!below || below == all) continue;
            const double gap = (double)darker / below - (double)(sum - darker) / (all - below), score = gap * gap * below * (all - below);
            if (score > best) { best = score; level = i; }
        }
        for (size_t i = 0; i < grey.size(); i++) out.dark[i] = grey[i] <= level;
        return out;
    }
    const int reach = std::max(12, std::min(w, h) / 12);
    std::vector<uint32_t> sums((size_t)(w + 1) * (h + 1));
    for (int y = 0; y < h; y++)
    {
        uint32_t row = 0;
        for (int x = 0; x < w; x++) { row += grey[(size_t)y * w + x]; sums[(size_t)(y + 1) * (w + 1) + x + 1] = sums[(size_t)y * (w + 1) + x + 1] + row; }
    }
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
        {
            const int x0 = std::max(0, x - reach), x1 = std::min(w, x + reach + 1), y0 = std::max(0, y - reach), y1 = std::min(h, y + reach + 1);
            const uint32_t sum = sums[(size_t)y1 * (w + 1) + x1] - sums[(size_t)y0 * (w + 1) + x1] - sums[(size_t)y1 * (w + 1) + x0] + sums[(size_t)y0 * (w + 1) + x0];
            out.dark[(size_t)y * w + x] = (uint64_t)grey[(size_t)y * w + x] * (x1 - x0) * (y1 - y0) * 100 < (uint64_t)sum * 92;
        }
    return out;
}

bool Proportions(const int* run, float& module) // dark, light, three dark, light, dark
{
    int all = 0;
    for (int i = 0; i < 5; i++) { if (!run[i]) return false; all += run[i]; }
    if (all < 7) return false;
    module = all / 7.f;
    const float slack = module * 0.6f + 0.35f;
    for (int i : { 0, 1, 3, 4 }) if (fabsf(run[i] - module) > slack) return false;
    return fabsf(run[2] - 3 * module) <= 2 * slack;
}

// Walks from the middle of a square along one direction, both ways. Gives back how far off centre it was.
bool Across(const Bits& b, float x, float y, int dx, int dy, float expected, float& shift, float& module)
{
    int run[5] = {};
    const int cx = (int)x, cy = (int)y, most = (int)(expected * 6) + 3;
    int back = 0, forth = 1;
    if (!b.At(cx, cy)) return false;
    for (; back < most && b.At(cx - back * dx, cy - back * dy); back++) run[2]++;
    const int start = back;
    for (; back < 2 * most && !b.At(cx - back * dx, cy - back * dy) && run[1] < most; back++) run[1]++;
    for (; back < 2 * most && b.At(cx - back * dx, cy - back * dy) && run[0] < most; back++) run[0]++;
    for (; forth < most && b.At(cx + forth * dx, cy + forth * dy); forth++) run[2]++;
    const int end = forth;
    for (; forth < 2 * most && !b.At(cx + forth * dx, cy + forth * dy) && run[3] < most; forth++) run[3]++;
    for (; forth < 2 * most && b.At(cx + forth * dx, cy + forth * dy) && run[4] < most; forth++) run[4]++;
    if (!Proportions(run, module)) return false;
    shift = (end - start) / 2.f + 0.5f - (dx ? x - cx : y - cy); // to the middle of the run
    if (dx && dy) shift = 0;
    return module > expected * 0.4f && module < expected * 2.4f; // turned by 45 degrees, one direction measures half of the other
}

std::vector<Finder> Finders(const Bits& b)
{
    std::vector<Finder> found;
    const int step = b.h > 1500 ? 2 : 1;
    for (int y = 0; y < b.h; y += step)
    {
        int run[5] = {}, at = 0;
        const uint8_t* row = b.dark.data() + (size_t)y * b.w;
        auto check = [&](int end)
        {
            float module, shift = 0, down = 0, other;
            if (!Proportions(run, module)) return;
            float x = end - run[4] - run[3] - run[2] / 2.f, yy = y + 0.5f;
            if (!Across(b, x, yy, 0, 1, module, down, other)) return;
            yy += down;
            const float tall = other;
            if (!Across(b, x, yy, 1, 0, module, shift, other)) return;
            x += shift;
            module = (other + tall) / 2;
            float ignore;
            // Squares inside squares keep these proportions along any line through the middle, which ordinary dots rarely do
            if (!Across(b, x, yy, 1, 1, module, ignore, other) || !Across(b, x, yy, 1, -1, module, ignore, other)) return;
            for (Finder& f : found)
                if (fabsf(f.x - x) < 2 * module && fabsf(f.y - yy) < 2 * module)
                {
                    f.x = (f.x * f.hits + x) / (f.hits + 1);
                    f.y = (f.y * f.hits + yy) / (f.hits + 1);
                    f.module = (f.module * f.hits + module) / (f.hits + 1);
                    f.hits++;
                    return;
                }
            found.push_back({ x, yy, module, 1 });
        };
        // run holds the last five stretches; it is only looked at when the newest one is dark
        for (int x = 0; x <= b.w; x++)
        {
            const bool dark = x < b.w && row[x];
            if (dark == ((at & 1) == 0) && x < b.w) { run[4]++; continue; }
            if ((at & 1) == 0) check(x);
            memmove(run, run + 1, 4 * sizeof(int));
            run[4] = 1;
            at++;
        }
    }
    found.erase(std::remove_if(found.begin(), found.end(), [&](const Finder& f) { return f.hits * step < std::max(2.f, f.module * 0.8f); }), found.end());
    std::sort(found.begin(), found.end(), [](const Finder& a, const Finder& c) { return a.hits > c.hits; });
    if (found.size() > 48) found.resize(48);
    return found;
}

struct Lens // from modules to pixels, seen at an angle if need be
{
    double m[8];
    // The four corners of any quadrilateral determine it.
    bool From(const Pt (&grid)[4], const Pt (&seen)[4])
    {
        double a[8][9] = {};
        for (int i = 0; i < 4; i++)
        {
            const double x = grid[i].x, y = grid[i].y, u = seen[i].x, v = seen[i].y;
            const double rows[2][9] = { { x, y, 1, 0, 0, 0, -u * x, -u * y, u }, { 0, 0, 0, x, y, 1, -v * x, -v * y, v } };
            memcpy(a[2 * i], rows, sizeof rows);
        }
        for (int c = 0; c < 8; c++)
        {
            int pivot = c;
            for (int r = c + 1; r < 8; r++) if (fabs(a[r][c]) > fabs(a[pivot][c])) pivot = r;
            if (fabs(a[pivot][c]) < 1e-9) return false;
            for (int i = 0; i < 9; i++) std::swap(a[c][i], a[pivot][i]);
            for (int r = 0; r < 8; r++)
            {
                if (r == c) continue;
                const double k = a[r][c] / a[c][c];
                for (int i = c; i < 9; i++) a[r][i] -= k * a[c][i];
            }
        }
        for (int i = 0; i < 8; i++) m[i] = a[i][8] / a[i][i];
        return true;
    }
    Pt At(double x, double y) const
    {
        const double k = m[6] * x + m[7] * y + 1;
        return { (float)((m[0] * x + m[1] * y + m[2]) / k), (float)((m[3] * x + m[4] * y + m[5]) / k) };
    }
};

// The little square near the fourth corner. Its middle dot has light all around it and dark around that.
bool FindSmall(const Bits& b, Pt guess, float module, Pt& centre)
{
    const int reach = (int)(module * 5) + 2;
    float best = 1e9f;
    for (int y = (int)guess.y - reach; y <= (int)guess.y + reach; y++)
        for (int x = (int)guess.x - reach; x <= (int)guess.x + reach; x++)
        {
            if (!b.At(x, y) || (b.At(x - 1, y) && b.At(x, y - 1) && x > (int)guess.x - reach && y > (int)guess.y - reach)) continue; // start at edges only
            int sumX = 0, sumY = 0, count = 0, left = x, right = x, top = y, bottom = y;
            const int most = (int)(module * module * 3) + 6;
            std::vector<POINT> todo = { { x, y } };
            std::vector<POINT> seen = todo;
            while (!todo.empty() && count <= most) // the whole dark patch this belongs to
            {
                const POINT p = todo.back();
                todo.pop_back();
                sumX += p.x; sumY += p.y; count++;
                left = std::min<int>(left, p.x); right = std::max<int>(right, p.x); top = std::min<int>(top, p.y); bottom = std::max<int>(bottom, p.y);
                for (POINT n : { POINT{ p.x - 1, p.y }, POINT{ p.x + 1, p.y }, POINT{ p.x, p.y - 1 }, POINT{ p.x, p.y + 1 } })
                    if (b.At(n.x, n.y) && std::none_of(seen.begin(), seen.end(), [&](POINT s) { return s.x == n.x && s.y == n.y; })) { seen.push_back(n); todo.push_back(n); }
            }
            if (count > most || count < module * module * 0.3f || right - left + 1 > module * 2.2f + 1 || bottom - top + 1 > module * 2.2f + 1) continue;
            const Pt c = { sumX / (float)count + 0.5f, sumY / (float)count + 0.5f };
            int ring = 0;
            for (int i = 0; i < 8; i++)
            {
                const float angle = i * 0.785398f, dx = cosf(angle), dy = sinf(angle), reachOut = i & 1 ? 1.414f : 1;
                if (!b.At((int)(c.x + dx * module * reachOut), (int)(c.y + dy * module * reachOut))) ring++;
                if (b.At((int)(c.x + dx * module * 2 * reachOut), (int)(c.y + dy * module * 2 * reachOut))) ring++;
            }
            const float away = hypotf(c.x - guess.x, c.y - guess.y) + (16 - ring) * module;
            if (ring >= 13 && away < best) { best = away; centre = c; }
        }
    return best < 1e8f;
}

bool Try(const Bits& b, const Finder& corner, const Finder& across, const Finder& down, wstring& text, ULONGLONG until)
{
    const float width = hypotf(across.x - corner.x, across.y - corner.y), height = hypotf(down.x - corner.x, down.y - corner.y);
    // A square seen along the rows of the picture looks wider the more it is turned
    const float c = fabsf(across.x - corner.x) / width, s = fabsf(across.y - corner.y) / width, turned = std::max(c, s);
    const float module = (corner.module + across.module + down.module) / 3 * turned;
    const int about = (int)roundf(((width + height) / 2 / module + 7 - 17) / 4);
    for (int off : { 0, 1, -1, 2, -2, 3, -3 })
    {
        const int version = about + off;
        if (version < 1 || version > 40 || abs(off) > 1 + about / 8) continue;
        const int size = version * 4 + 17;
        const float cell = (width + height) / 2 / (size - 7);
        const Pt fourth = { across.x + down.x - corner.x, across.y + down.y - corner.y };
        std::vector<Lens> lenses;
        const Pt squares[3] = { { corner.x, corner.y }, { across.x, across.y }, { down.x, down.y } };
        auto lens = [&](float at, Pt seen)
        {
            Lens l;
            if (l.From({ { 3.5f, 3.5f }, { size - 3.5f, 3.5f }, { 3.5f, size - 3.5f }, { at, at } }, { squares[0], squares[1], squares[2], seen })) lenses.push_back(l);
        };
        // Seen from the side, what is further away is smaller. The three known squares tell how much, and so where the fourth corner is.
        const float near0 = 1 / corner.module, near1 = 1 / across.module, near2 = 1 / down.module, near3 = std::max(near1 + near2 - near0, near0 * 0.3f);
        const Pt leaning = { (near1 * across.x + near2 * down.x - near0 * corner.x) / near3, (near1 * across.y + near2 * down.y - near0 * corner.y) / near3 };
        const bool leans = hypotf(leaning.x - fourth.x, leaning.y - fourth.y) > cell;
        for (int guessing = 0; guessing < (leans ? 2 : 1); guessing++)
        {
            const Pt end = guessing ? leaning : fourth;
            const float in = 3.f / (size - 7);
            const Pt guess = { end.x - (across.x - corner.x) * in - (down.x - corner.x) * in, end.y - (across.y - corner.y) * in - (down.y - corner.y) * in };
            Pt spot;
            if (version >= 2 && FindSmall(b, guess, cell, spot)) lens(size - 6.5f, spot);
        }
        if (leans) lens(size - 3.5f, leaning);
        lens(size - 3.5f, fourth);
        // Small codes have little to go by when seen at an angle, so the fourth corner is looked for around where it should be
        if (version <= 6)
            for (float ring = 0.8f; ring < 4; ring += 0.8f)
                for (int i = 0; i < 12; i++) lens(size - 3.5f, { fourth.x + ring * cell * cosf(i * 0.5236f), fourth.y + ring * cell * sinf(i * 0.5236f) });
        for (const Lens& l : lenses)
        {
            if (GetTickCount64() > until) return false;
            Grid g{ size, std::vector<uint8_t>((size_t)size * size) };
            int regular = 0;
            for (int y = 0; y < size; y++)
                for (int x = 0; x < size; x++)
                {
                    int dark = 0;
                    static const float spots[5][2] = { { 0.5f, 0.5f }, { 0.3f, 0.5f }, { 0.7f, 0.5f }, { 0.5f, 0.3f }, { 0.5f, 0.7f } };
                    for (auto& spot : spots) { const Pt p = l.At(x + spot[0], y + spot[1]); dark += b.At((int)floorf(p.x), (int)floorf(p.y)); }
                    g.dark[(size_t)y * size + x] = dark >= 3;
                }
            for (int i = 8; i < size - 8; i++) regular += (g.At(i, 6) == (i % 2 == 0)) + (g.At(6, i) == (i % 2 == 0)); // the dotted lines
            if (regular * 4 < (size - 16) * 2 * 3) continue;
            if (Decode(g, text)) return true;
            text.clear();
            Grid mirrored = g; // seen from behind, or in a mirror
            for (int y = 0; y < size; y++) for (int x = 0; x < size; x++) mirrored.dark[(size_t)y * size + x] = g.dark[(size_t)x * size + y];
            if (Decode(mirrored, text)) return true;
            text.clear();
        }
    }
    return false;
}

std::vector<wstring> Look(const Bits& b, ULONGLONG until)
{
    struct Three { int corner, across, down; float score; };
    const std::vector<Finder> found = Finders(b);
    std::vector<Three> sets;
    const int n = (int)found.size();
    for (int i = 0; i < n; i++)
        for (int j = 0; j < n; j++)
            for (int k = j + 1; k < n; k++)
            {
                if (i == j || i == k) continue;
                const Finder &a = found[i], &p = found[j], &q = found[k];
                const float little = std::min({ a.module, p.module, q.module }), large = std::max({ a.module, p.module, q.module });
                if (large > little * 1.7f) continue;
                const float ux = p.x - a.x, uy = p.y - a.y, vx = q.x - a.x, vy = q.y - a.y, u = hypotf(ux, uy), v = hypotf(vx, vy);
                if (std::min(u, v) < 8 * little || // 14 dots apart at least, and a dot measures 1.4 times its size when turned by 45 degrees
                     std::max(u, v) > std::min(u, v) * 1.7f) continue;
                const float square = fabsf(ux * vx + uy * vy) / (u * v);
                if (square > 0.45f) continue;
                const float score = square + (std::max(u, v) / std::min(u, v) - 1) + (large / little - 1) + (u + v) / 4 / large / 170;
                if (ux * vy - uy * vx > 0) sets.push_back({ i, j, k, score });
                else sets.push_back({ i, k, j, score });
            }
    std::sort(sets.begin(), sets.end(), [](const Three& a, const Three& c) { return a.score < c.score; });
    if (sets.size() > 400) sets.resize(400);
    std::vector<std::pair<Pt, wstring>> codes;
    std::vector<bool> used(n);
    for (const Three& s : sets)
    {
        wstring text;
        if (used[s.corner] || used[s.across] || used[s.down] || !Try(b, found[s.corner], found[s.across], found[s.down], text, until)) continue;
        used[s.corner] = used[s.across] = used[s.down] = true;
        codes.push_back({ { found[s.corner].x, found[s.corner].y }, text });
    }
    std::sort(codes.begin(), codes.end(), [](auto& a, auto& c) { return fabsf(a.first.y - c.first.y) > 40 ? a.first.y < c.first.y : a.first.x < c.first.x; }); // top to bottom
    std::vector<wstring> texts;
    for (auto& code : codes) if (std::find(texts.begin(), texts.end(), code.second) == texts.end()) texts.push_back(code.second);
    return texts;
}
}

std::vector<wstring> ReadCodes(const Image& image)
{
    if (image.w < 21 || image.h < 21) return {};
    // Tiny codes get room: a dot that is one or two pixels wide is too coarse to measure.
    const int times = (int64_t)image.w * image.h < 1500000 ? 2 : 1, w = image.w * times, h = image.h * times;
    std::vector<uint8_t> grey((size_t)w * h);
    for (int y = 0; y < h; y++)
    {
        const Argb* from = image.Row(y / times);
        uint8_t* to = grey.data() + (size_t)y * w;
        for (int x = 0; x < w; x++) { const Argb p = from[x / times]; to[x] = (uint8_t)((((p >> 16) & 255) * 77 + ((p >> 8) & 255) * 150 + (p & 255) * 29) >> 8); }
    }
    const ULONGLONG until = GetTickCount64() + 2500; // someone is waiting for text that may be all there is
    for (int way = 0; way < 2; way++)
    {
        Bits bits = Threshold(grey, w, h, way);
        for (int turn = 0; turn < 2; turn++)
        {
            if (turn) for (uint8_t& d : bits.dark) d = !d; // light on dark
            std::vector<wstring> texts = Look(bits, until);
            if (!texts.empty()) return texts;
        }
    }
    return {};
}
