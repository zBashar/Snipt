// Joins the frames of a scrolling page into one tall image. Pure arithmetic, no Windows calls, so it can be tested alone.
//
// Each frame is cut into eight vertical bands and every row of every band gets a hash. The scroll distance is the shift
// that lines up the most hashes between two frames. Voting by band means a moving scrollbar, a video or a blinking caret
// spoils one band instead of the whole match, and blank rows never vote because they match anything.
#include "snipt.h"

Stitcher::Stitcher(const Argb* frame, int width, int height) : w(width), h(height)
{
    page.assign(frame, frame + (size_t)w * h);
    last = Scan(frame);
}

std::vector<Stitcher::Mark> Stitcher::Scan(const Argb* frame) const
{
    std::vector<Mark> marks((size_t)h * Bands);
    for (int y = 0; y < h; y++)
        for (int band = 0; band < Bands; band++)
        {
            const Argb* row = frame + (size_t)y * w;
            int from = w * band / Bands, to = w * (band + 1) / Bands;
            uint64_t hash = 1469598103934665603ull;
            bool blank = true;
            for (int x = from; x < to; x++)
            {
                Argb p = row[x] & 0xFFFFFF;
                hash = (hash ^ p) * 1099511628211ull;
                blank = blank && p == (row[from] & 0xFFFFFF);
            }
            marks[(size_t)y * Bands + band] = { hash, blank };
        }
    return marks;
}

int Stitcher::Add(const Argb* frame, int expected)
{
    std::vector<Mark> now = Scan(frame);
    auto same = [&](int before, int after, int band) { return last[(size_t)before * Bands + band].hash == now[(size_t)after * Bands + band].hash; };

    // Rows that did not move: sticky headers and footers, or the whole frame when the page has ended.
    std::vector<bool> fixed(h);
    int changed = 0;
    for (int y = 0; y < h; y++)
    {
        int alike = 0;
        for (int band = 0; band < Bands; band++) alike += same(y, y, band);
        changed += Bands - alike;
        fixed[y] = alike >= Bands - 1;
    }
    if (changed <= h * Bands / 200) return Still;
    int header = 0, footer = 0;
    while (header < h && fixed[header]) header++;
    while (footer < h - header && fixed[h - 1 - footer]) footer++;

    int best = 0;
    double bestScore = 0;
    int bottom = h - footer, room = bottom - header, needed = std::max(12, room / 20);
    for (int shift = 1; shift < room - 8; shift++)
    {
        int votes = 0, matches = 0;
        for (int y = header; y + shift < bottom; y++)
            for (int band = 0; band < Bands; band++)
            {
                if (now[(size_t)y * Bands + band].blank) continue;
                votes++;
                matches += same(y + shift, y, band);
            }
        if (votes < needed) continue;
        double score = (double)matches / votes;
        // Repeating content such as a list can line up in several places. The usual step settles a near tie.
        if (expected > 0) score -= 0.04 * std::min(1.0, fabs(shift - expected) / (double)expected);
        if (score > bestScore + 1e-9) { bestScore = score; best = shift; }
    }
    if (bestScore < 0.5)
    {
        // Nothing lines up. If nearly everything is where it was, it did not move: a scrollbar redrew itself, or a title bar
        // changed colour because its window gained or lost the keyboard.
        const int moved = h - (int)std::count(fixed.begin(), fixed.end(), true);
        return moved <= h / 8 ? Still : Lost;
    }

    // Drop the old footer, then append the new rows with the footer back under them.
    page.resize(page.size() - (size_t)footer * w);
    page.insert(page.end(), frame + (size_t)(bottom - best) * w, frame + (size_t)h * w);
    last = std::move(now);
    return best;
}

ImageRef Stitcher::ToImage() const
{
    auto image = std::make_shared<Image>(w, Height());
    for (size_t i = 0; i < page.size(); i++) image->px[i] = page[i] | 0xFF000000;
    return image;
}
