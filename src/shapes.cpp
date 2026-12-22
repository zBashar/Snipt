// Markup: arrows, boxes, labels, steps and blur. The same code draws on screen and into the final image.
#include "snipt.h"

static RECT Around(const std::vector<Pt>& points, float pad)
{
    float l = 1e9f, t = 1e9f, r = -1e9f, b = -1e9f;
    for (Pt p : points)
    {
        l = std::min(l, p.x); t = std::min(t, p.y);
        r = std::max(r, p.x); b = std::max(b, p.y);
    }
    return RECT{ (LONG)floorf(l - pad), (LONG)floorf(t - pad), (LONG)ceilf(r + pad), (LONG)ceilf(b + pad) };
}

static bool TwoPoint(Tool kind)
{
    return kind == Tool::Arrow || kind == Tool::Line || kind == Tool::Rectangle || kind == Tool::Ellipse || kind == Tool::Blur;
}

Argb InkOn(Argb fill)
{
    return Luminance(fill) > 0.2f ? kInk : 0xFFFFFFFF;
}

// ---------------------------------------------------------------- text labels

ComPtr<IDWriteTextLayout> LabelLayout(const Shape& s)
{
    auto layout = Layout(s.text.empty() ? L" " : s.text, s.size, Face::Ui, 10000, false);
    DWRITE_TEXT_METRICS m = {};
    if (layout)
    {
        layout->GetMetrics(&m);
        float wanted = ceilf(m.widthIncludingTrailingWhitespace) + 1;
        float room = (ReadsRightToLeft(s.text) ? s.roomLeft : s.roomRight) - 2 * roundf(s.size * 0.4f);
        if (s.roomRight > 0 && wanted > std::max(room, s.size * 6))
        {
            wanted = std::max(room, s.size * 6);
            layout->SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
        }
        layout->SetMaxWidth(wanted);
    }
    return layout;
}

// The point the user clicked is where the text starts: its left edge, or its right edge for Arabic.
RECT LabelBox(const Shape& s)
{
    DWRITE_TEXT_METRICS m = {};
    auto layout = LabelLayout(s);
    if (layout) layout->GetMetrics(&m);
    float padX = roundf(s.size * 0.4f), padY = roundf(s.size * 0.12f);
    float width = m.layoutWidth + 2 * padX, height = m.height + 2 * padY;
    float left = ReadsRightToLeft(s.text) ? s.points[0].x - width : s.points[0].x;
    float top = s.points[0].y - s.size * 0.7f - padY;
    return RECT{ (LONG)roundf(left), (LONG)roundf(top), (LONG)roundf(left + width), (LONG)roundf(top + height) };
}

Pt LabelOrigin(const Shape& s)
{
    RECT box = LabelBox(s);
    return Pt{ box.left + roundf(s.size * 0.4f), box.top + roundf(s.size * 0.12f) };
}

// ---------------------------------------------------------------- drawing

static ID2D1StrokeStyle* PenStroke()
{
    static ComPtr<ID2D1StrokeStyle> style;
    if (!style)
        D2D()->CreateStrokeStyle(D2D1::StrokeStyleProperties(D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND,
            D2D1_LINE_JOIN_ROUND), nullptr, 0, &style);
    return style.Get();
}

// Runs a smooth curve through the midpoints of what the hand drew.
static ComPtr<ID2D1PathGeometry> Freehand(const std::vector<Pt>& p)
{
    ComPtr<ID2D1PathGeometry> path;
    ComPtr<ID2D1GeometrySink> sink;
    D2D()->CreatePathGeometry(&path);
    path->Open(&sink);
    sink->BeginFigure(D2D1::Point2F(p[0].x, p[0].y), D2D1_FIGURE_BEGIN_HOLLOW);
    for (size_t i = 1; i + 1 < p.size(); i++)
        sink->AddQuadraticBezier(D2D1::QuadraticBezierSegment(D2D1::Point2F(p[i].x, p[i].y),
            D2D1::Point2F((p[i].x + p[i + 1].x) / 2, (p[i].y + p[i + 1].y) / 2)));
    sink->AddLine(D2D1::Point2F(p.back().x, p.back().y));
    sink->EndFigure(D2D1_FIGURE_END_OPEN);
    sink->Close();
    return path;
}

static void DrawArrow(ID2D1RenderTarget* rt, const Shape& s, ID2D1Brush* brush)
{
    Pt a = s.points[0], b = s.points[1];
    float dx = b.x - a.x, dy = b.y - a.y, length = sqrtf(dx * dx + dy * dy);
    if (length < 1) return;
    dx /= length; dy /= length;
    float head = std::min(s.size * 4.6f, length * 0.6f), wing = head * 0.52f, neck = std::min(s.size * 0.62f, wing), tail = neck * 0.45f;
    auto at = [&](float along, float side) { return D2D1::Point2F(a.x + dx * along - dy * side, a.y + dy * along + dx * side); };
    D2D1_POINT_2F outline[] = { at(length - head * 0.86f, neck), at(length - head, wing), at(length, 0), at(length - head, -wing), at(length - head * 0.86f, -neck), at(0, -tail) };
    ComPtr<ID2D1PathGeometry> path;
    ComPtr<ID2D1GeometrySink> sink;
    D2D()->CreatePathGeometry(&path);
    path->Open(&sink);
    sink->BeginFigure(at(0, tail), D2D1_FIGURE_BEGIN_FILLED);
    sink->AddLines(outline, ARRAYSIZE(outline));
    sink->EndFigure(D2D1_FIGURE_END_CLOSED);
    sink->Close();
    rt->FillGeometry(path.Get(), brush);
}

// Ink soaks into paper: the highlighter multiplies with what is underneath, so black text stays black.
static void DrawHighlighter(ID2D1RenderTarget* rt, const Shape& s, const Image& source)
{
    RECT area = Clip(ShapeBounds(s), Box(0, 0, source.w, source.h));
    if (Empty(area)) return;
    std::vector<Argb> tinted((size_t)W(area) * H(area));
    int r = (s.colour >> 16) & 255, g = (s.colour >> 8) & 255, b = s.colour & 255;
    r = 255 - (255 - r) * 3 / 5; g = 255 - (255 - g) * 3 / 5; b = 255 - (255 - b) * 3 / 5; // softened, like a real marker
    for (int y = 0; y < H(area); y++)
    {
        const Argb* from = source.Row(area.top + y) + area.left;
        Argb* to = &tinted[(size_t)y * W(area)];
        for (int x = 0; x < W(area); x++)
        {
            Argb p = from[x];
            to[x] = 0xFF000000 | (((p >> 16) & 255) * r / 255) << 16 | (((p >> 8) & 255) * g / 255) << 8 | ((p & 255) * b / 255);
        }
    }
    ComPtr<ID2D1Bitmap> bitmap;
    ComPtr<ID2D1BitmapBrush> brush;
    auto format = D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED));
    if (FAILED(rt->CreateBitmap(D2D1::SizeU(W(area), H(area)), tinted.data(), W(area) * 4, format, &bitmap))) return;
    rt->CreateBitmapBrush(bitmap.Get(), &brush);
    if (!brush) return;
    brush->SetTransform(D2D1::Matrix3x2F::Translation((float)area.left, (float)area.top));
    rt->DrawGeometry(Freehand(s.points).Get(), brush.Get(), s.size, PenStroke());
}

// Averages big blocks, then nudges each one by a random amount. Plain pixelation can be undone by matching the
// averages against candidate text; the noise takes away the exact values that attack needs.
static void DrawBlur(ID2D1RenderTarget* rt, const Shape& s, const Image& source)
{
    RECT area = Clip(ShapeBounds(s), Box(0, 0, source.w, source.h));
    if (Empty(area)) return;
    int block = std::max(4, (int)s.size), columns = (W(area) + block - 1) / block, rows = (H(area) + block - 1) / block;
    std::vector<Argb> mosaic((size_t)columns * rows);
    for (int row = 0; row < rows; row++)
        for (int column = 0; column < columns; column++)
        {
            RECT cell = Clip(Box(area.left + column * block, area.top + row * block, block, block), area);
            int r = 0, g = 0, b = 0, n = W(cell) * H(cell);
            for (int y = cell.top; y < cell.bottom; y++)
                for (int x = cell.left; x < cell.right; x++)
                {
                    Argb p = source.Row(y)[x];
                    r += (p >> 16) & 255; g += (p >> 8) & 255; b += p & 255;
                }
            uint32_t seed = (uint32_t)((cell.left * 73856093) ^ (cell.top * 19349663) ^ s.number);
            seed = (seed ^ (seed >> 13)) * 1274126177u;
            int nudge = (int)((seed >> 16) % 37) - 18;
            auto level = [&](int sum) { return (Argb)std::clamp(sum / n + nudge, 0, 255); };
            mosaic[(size_t)row * columns + column] = 0xFF000000 | level(r) << 16 | level(g) << 8 | level(b);
        }
    ComPtr<ID2D1Bitmap> bitmap;
    auto format = D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED));
    if (FAILED(rt->CreateBitmap(D2D1::SizeU(columns, rows), mosaic.data(), columns * 4, format, &bitmap))) return;
    rt->PushAxisAlignedClip(D2D1::RectF((float)area.left, (float)area.top, (float)area.right, (float)area.bottom), D2D1_ANTIALIAS_MODE_ALIASED);
    rt->DrawBitmap(bitmap.Get(), D2D1::RectF((float)area.left, (float)area.top, (float)area.left + columns * block, (float)area.top + rows * block),
        1, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR);
    rt->PopAxisAlignedClip();
}

void DrawShape(ID2D1RenderTarget* rt, const Shape& s, const Image& source)
{
    if (s.points.empty() || (TwoPoint(s.kind) && s.points.size() < 2)) return;
    if (s.kind == Tool::Highlighter) return DrawHighlighter(rt, s, source);
    if (s.kind == Tool::Blur) return DrawBlur(rt, s, source);

    ComPtr<ID2D1SolidColorBrush> brush;
    rt->CreateSolidColorBrush(ToD2D(s.colour), &brush);
    if (!brush) return;
    Pt a = s.points[0], b = s.points.back();
    switch (s.kind)
    {
    case Tool::Arrow: DrawArrow(rt, s, brush.Get()); break;
    case Tool::Line: rt->DrawLine(D2D1::Point2F(a.x, a.y), D2D1::Point2F(b.x, b.y), brush.Get(), s.size, PenStroke()); break;
    case Tool::Rectangle:
        rt->DrawRectangle(D2D1::RectF(std::min(a.x, b.x), std::min(a.y, b.y), std::max(a.x, b.x), std::max(a.y, b.y)), brush.Get(), s.size);
        break;
    case Tool::Ellipse:
        rt->DrawEllipse(D2D1::Ellipse(D2D1::Point2F((a.x + b.x) / 2, (a.y + b.y) / 2), fabsf(a.x - b.x) / 2, fabsf(a.y - b.y) / 2), brush.Get(), s.size);
        break;
    case Tool::Pen: rt->DrawGeometry(Freehand(s.points).Get(), brush.Get(), s.size, PenStroke()); break;
    case Tool::Text:
    {
        RECT box = LabelBox(s);
        rt->FillRectangle(D2D1::RectF((float)box.left, (float)box.top, (float)box.right, (float)box.bottom), brush.Get());
        Pt origin = LabelOrigin(s);
        brush->SetColor(ToD2D(InkOn(s.colour)));
        if (auto layout = LabelLayout(s)) rt->DrawTextLayout(D2D1::Point2F(origin.x, origin.y), layout.Get(), brush.Get());
        break;
    }
    case Tool::Number:
    {
        RECT box = ShapeBounds(s);
        D2D1_RECT_F square = D2D1::RectF((float)box.left, (float)box.top, (float)box.right, (float)box.bottom);
        rt->FillRectangle(square, brush.Get());
        brush->SetColor(ToD2D(InkOn(s.colour)));
        auto layout = Layout(std::to_wstring(s.number), s.size * 1.05f, Face::Ui, (float)W(box), false);
        if (!layout) break;
        layout->SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        DWRITE_TEXT_METRICS m = {};
        layout->GetMetrics(&m);
        rt->DrawTextLayout(D2D1::Point2F((float)box.left, box.top + (H(box) - m.height) / 2), layout.Get(), brush.Get());
        break;
    }
    default: break;
    }
}

// ---------------------------------------------------------------- picking and moving

RECT ShapeBounds(const Shape& s)
{
    if (s.points.empty()) return RECT{};
    switch (s.kind)
    {
    case Tool::Text: return LabelBox(s);
    case Tool::Number:
    {
        int half = (int)roundf(s.size * 0.9f), wide = s.number > 99 ? (int)(half * 1.4f) : half; // room for a third digit
        return Box((int)roundf(s.points[0].x) - wide, (int)roundf(s.points[0].y) - half, wide * 2, half * 2);
    }
    case Tool::Blur: return Around(s.points, 0);
    case Tool::Arrow: return Around(s.points, s.size * 2.6f + 2);
    default: return Around(s.points, s.size / 2 + 2);
    }
}

static float DistanceToSegment(Pt p, Pt a, Pt b)
{
    float dx = b.x - a.x, dy = b.y - a.y, length = dx * dx + dy * dy;
    float t = length > 0 ? std::clamp(((p.x - a.x) * dx + (p.y - a.y) * dy) / length, 0.f, 1.f) : 0;
    float ex = p.x - a.x - t * dx, ey = p.y - a.y - t * dy;
    return sqrtf(ex * ex + ey * ey);
}

bool ShapeHit(const Shape& s, Pt p, float slack)
{
    RECT box = ShapeBounds(s);
    POINT at = { (LONG)p.x, (LONG)p.y };
    if (!Has(Grow(box, (int)slack), at)) return false;
    float reach = s.size / 2 + slack;
    switch (s.kind)
    {
    case Tool::Text: case Tool::Number: case Tool::Blur: return true;
    case Tool::Rectangle:
    {
        Pt a = s.points[0], b = s.points[1], c = { b.x, a.y }, d = { a.x, b.y };
        return DistanceToSegment(p, a, c) <= reach || DistanceToSegment(p, c, b) <= reach || DistanceToSegment(p, b, d) <= reach || DistanceToSegment(p, d, a) <= reach;
    }
    case Tool::Ellipse:
    {
        Pt a = s.points[0], b = s.points[1];
        float rx = std::max(1.f, fabsf(a.x - b.x) / 2), ry = std::max(1.f, fabsf(a.y - b.y) / 2);
        float ux = (p.x - (a.x + b.x) / 2) / rx, uy = (p.y - (a.y + b.y) / 2) / ry;
        return fabsf(sqrtf(ux * ux + uy * uy) - 1) * std::min(rx, ry) <= reach;
    }
    default:
        for (size_t i = 1; i < s.points.size(); i++)
            if (DistanceToSegment(p, s.points[i - 1], s.points[i]) <= reach) return true;
        return false;
    }
}

std::vector<Pt> ShapeHandles(const Shape& s)
{
    if (!TwoPoint(s.kind) || s.points.size() < 2) return {};
    if (s.kind == Tool::Arrow || s.kind == Tool::Line) return s.points;
    std::vector<Pt> corners;
    for (int i = 0; i < 4; i++) corners.push_back({ s.points[i & 1].x, s.points[i >> 1].y });
    return corners;
}

void MoveHandle(Shape& s, int handle, Pt to)
{
    if (s.kind == Tool::Arrow || s.kind == Tool::Line) { s.points[handle] = to; return; }
    s.points[handle & 1].x = to.x;
    s.points[handle >> 1].y = to.y;
}

// ---------------------------------------------------------------- final image

ImageRef Flatten(const Image& source, RECT area, const std::vector<Shape>& shapes, float cornerRadius, int corners)
{
    ImageRef image = Crop(source, area);
    if (!image) return nullptr;
    if (!shapes.empty())
    {
        Surface surface;
        if (!surface.Create(image->w, image->h)) return nullptr;
        surface.Pixels([&](Argb* px, int stride)
        {
            for (int y = 0; y < image->h; y++) memcpy(px + (size_t)y * stride, image->Row(y), (size_t)image->w * 4);
        });
        surface.Begin();
        surface.rt->SetTransform(D2D1::Matrix3x2F::Translation(-(float)area.left, -(float)area.top));
        for (const Shape& s : shapes) DrawShape(surface.rt.Get(), s, source);
        surface.End();
        image = surface.ToImage();
    }
    if (cornerRadius > 0) RoundCorners(*image, cornerRadius, corners);
    return image;
}
