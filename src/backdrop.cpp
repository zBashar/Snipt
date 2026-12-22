// Sets a picture on a ground with room around it. Every pixel is worked out here: no graphics driver, no picture files.
#include "snipt.h"

ImageRef ShrinkTo(const Image& in, int w, int h)
{
    w = std::max(1, w);
    h = std::max(1, h);
    auto out = std::make_shared<Image>(w, h);
    out->alpha = in.alpha;
    std::vector<uint32_t> sums((size_t)w * 4);
    // How much of each source column falls into which target column, in 256ths, worked out once
    struct Piece { int from, to; std::vector<uint32_t> weight; };
    auto pieces = [](int source, int target)
    {
        std::vector<Piece> all(target);
        for (int i = 0; i < target; i++)
        {
            const double a = (double)i * source / target, b = (double)(i + 1) * source / target;
            Piece& p = all[i];
            p.from = (int)a;
            p.to = std::min(source, std::max(p.from + 1, (int)ceil(b - 1e-9)));
            for (int k = p.from; k < p.to; k++) p.weight.push_back(std::max(1u, (uint32_t)((std::min<double>(b, k + 1) - std::max<double>(a, k)) * 256 + 0.5)));
        }
        return all;
    };
    const std::vector<Piece> across = pieces(in.w, w), down = pieces(in.h, h);
    std::vector<uint64_t> total((size_t)w * 4);
    std::vector<uint32_t> widths(w);
    for (int x = 0; x < w; x++) for (uint32_t v : across[x].weight) widths[x] += v;
    for (int y = 0; y < h; y++)
    {
        std::fill(total.begin(), total.end(), 0);
        uint32_t height = 0;
        for (int v = down[y].from; v < down[y].to; v++)
        {
            const uint32_t much = down[y].weight[v - down[y].from];
            height += much;
            const Argb* row = in.Row(v);
            for (int x = 0; x < w; x++)
            {
                uint32_t part[4] = {};
                const Piece& piece = across[x];
                for (int u = piece.from; u < piece.to; u++)
                {
                    const Argb p = row[u];
                    const uint32_t k = piece.weight[u - piece.from];
                    part[0] += (p & 255) * k; part[1] += ((p >> 8) & 255) * k; part[2] += ((p >> 16) & 255) * k; part[3] += (p >> 24) * k;
                }
                for (int c = 0; c < 4; c++) total[(size_t)x * 4 + c] += (uint64_t)part[c] * much;
            }
        }
        Argb* to = out->Row(y);
        for (int x = 0; x < w; x++)
        {
            const uint64_t all = (uint64_t)widths[x] * height;
            Argb p = 0;
            for (int c = 0; c < 4; c++) p |= (Argb)std::min<uint64_t>(255, (total[(size_t)x * 4 + c] + all / 2) / all) << (8 * c);
            to[x] = p;
        }
    }
    return out;
}

int BackdropMargin(int w, int h, const Backdrop& look, float scale)
{
    static const float share[] = { 0.055f, 0.1f, 0.17f }, least[] = { 20, 36, 60 };
    const int room = std::clamp(look.room, 0, 2);
    return (int)roundf(std::max(least[room] * scale, share[room] * sqrtf((float)w * h)));
}

struct Colour { float r, g, b; };
static Colour Of(Argb c) { return { (float)((c >> 16) & 255), (float)((c >> 8) & 255), (float)(c & 255) }; }
static Colour Between(Colour a, Colour b, float t) { return { a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t }; }
static float Smooth(float t) { t = std::clamp(t, 0.f, 1.f); return t * t * (3 - 2 * t); }

// The picture's own strongest colour, calmed down enough to stand behind it. Greys count little, or every web page would come out white.
static Colour FromPicture(const Image& picture)
{
    float weight[24] = {}, r[24] = {}, g[24] = {}, b[24] = {}, all = 0, light = 0;
    const int step = std::max(1, (int)sqrtf((float)picture.w * picture.h / 40000));
    int count = 0;
    for (int y = 0; y < picture.h; y += step)
        for (int x = 0; x < picture.w; x += step, count++)
        {
            const Colour c = Of(picture.Row(y)[x]);
            const float most = std::max({ c.r, c.g, c.b }), least = std::min({ c.r, c.g, c.b }), spread = most - least;
            light += (c.r * 0.3f + c.g * 0.59f + c.b * 0.11f) / 255;
            if (spread < 24) continue;
            float hue = most == c.r ? (c.g - c.b) / spread : most == c.g ? 2 + (c.b - c.r) / spread : 4 + (c.r - c.g) / spread;
            if (hue < 0) hue += 6;
            const int slot = std::min(23, (int)(hue * 4));
            const float strength = spread / 255 * spread / 255;
            weight[slot] += strength; all += strength;
            r[slot] += c.r * strength; g[slot] += c.g * strength; b[slot] += c.b * strength;
        }
    light /= std::max(1, count);
    const int best = (int)(std::max_element(weight, weight + 24) - weight);
    if (all < count * 0.0004f) return light > 0.5f ? Of(0xFFC9CDD4) : Of(0xFF2A2D33); // black and white
    const Colour own = { r[best] / weight[best], g[best] / weight[best], b[best] / weight[best] };
    return light > 0.5f ? Between(own, { 255, 255, 255 }, 0.45f) : Between(own, { 13, 13, 13 }, 0.35f);
}

ImageRef Mount(const Image& picture, const Backdrop& look, float scale, const Image* plain)
{
    const int margin = BackdropMargin(picture.w, picture.h, look, scale), w = picture.w + 2 * margin, h = picture.h + 2 * margin;
    if (look.style < 1 || look.style > kBackdrops || (int64_t)w * h > 200000000) return Crop(picture, Box(0, 0, picture.w, picture.h));
    auto out = std::make_shared<Image>(w, h);
    const ImageRef copy = Crop(picture, Box(0, 0, picture.w, picture.h));
    if (!copy) return nullptr;
    Image& top = *copy;
    const float radius = roundf(std::clamp(sqrtf((float)picture.w * picture.h) * 0.014f, 8 * scale, 16 * scale));
    if (look.round) RoundCorners(top, radius);

    // The ground
    const Colour own = look.style == 6 ? FromPicture(plain ? *plain : picture) : Colour{};
    const int grid = std::max(8, (int)roundf(16 * scale));
    static const Argb dawn[] = { 0xFFD97757, 0xFFEDAE95, 0xFFF0CDD6, 0xFFCBC6F0 }, sea[] = { 0xFF0E7C86, 0xFF2F9FC4, 0xFF7FC4EE, 0xFFD3EAF7 };
    // Below what the eye can tell apart, but it keeps a slow change of colour from showing as stripes
    auto grain = [](int x, int y) { uint32_t n = (uint32_t)x * 374761393u + (uint32_t)y * 668265263u; n = (n ^ (n >> 13)) * 1274126177u; return ((n ^ (n >> 16)) & 255) / 255.f - 0.5f; };

    // A soft shadow is the same as a blurred rectangle, and that is one curve across times one curve down.
    struct Shade { float soft, down, strength; std::vector<float> x, y; };
    const float unit = std::min(margin * 0.32f, 26 * scale);
    Shade shades[2] = { { unit, unit * 0.75f, 0.34f }, { std::max(1.5f, 2.5f * scale), std::max(1.f, 1.5f * scale), 0.22f } };
    for (Shade& s : shades)
    {
        auto curve = [&](int n, float from, float to)
        {
            std::vector<float> v(n);
            for (int i = 0; i < n; i++) v[i] = 0.5f * (erff((i + 0.5f - from) / (s.soft * 1.41421f)) - erff((i + 0.5f - to) / (s.soft * 1.41421f)));
            return v;
        };
        s.x = curve(w, (float)margin, (float)margin + picture.w);
        s.y = curve(h, margin + s.down, margin + s.down + picture.h);
    }

    for (int y = 0; y < h; y++)
    {
        Argb* to = out->Row(y);
        const bool insideY = y >= margin && y < margin + picture.h;
        const Argb* from = insideY ? top.Row(y - margin) : nullptr;
        for (int x = 0; x < w; x++)
        {
            const Argb over = insideY && x >= margin && x < margin + picture.w ? from[x - margin] : 0;
            const uint32_t alpha = over >> 24;
            if (alpha == 255) { to[x] = over; continue; }
            Colour c;
            const bool line = (x - margin % grid + grid) % grid == 0 || (y - margin % grid + grid) % grid == 0;
            switch (look.style)
            {
            case 1: c = Of(line ? 0xFFCBCBC6 : 0xFFD8D8D3); break; // the site's graph paper
            case 2: c = Of(line ? 0xFF1D1D1B : 0xFF070707); break;
            case 3: c = Of(line ? 0xFFCF6E4F : 0xFFD97757); break;
            case 4:
            case 5:
            {
                const Argb* stops = look.style == 4 ? dawn : sea;
                float t = ((float)x / w * 0.55f + (float)y / h * 0.45f) * 3;
                const int i = std::min(2, (int)t);
                c = Between(Of(stops[i]), Of(stops[i + 1]), Smooth(t - i) * 0.5f + (t - i) * 0.5f);
                break;
            }
            default: c = Between(own, { 255, 255, 255 }, 0.10f * (1 - (float)y / h)); break;
            }
            if (look.shadow)
            {
                float keep = 1;
                for (const Shade& s : shades) keep *= 1 - s.strength * s.x[x] * s.y[y];
                c = { c.r * keep, c.g * keep, c.b * keep };
            }
            if (look.style > 3 || look.shadow) { const float n = grain(x, y); c = { c.r + n, c.g + n, c.b + n }; }
            auto level = [&](float ground, int shift) { return (Argb)std::clamp((int)(((over >> shift & 255) * alpha + ground * (255 - alpha)) / 255 + 0.5f), 0, 255) << shift; };
            to[x] = 0xFF000000 | level(c.r, 16) | level(c.g, 8) | level(c.b, 0);
        }
    }
    return out;
}
