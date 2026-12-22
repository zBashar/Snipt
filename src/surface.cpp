// Drawing: Direct2D and DirectWrite on a plain memory bitmap.
#include "snipt.h"

static ComPtr<ID2D1Factory> d2d;
static ComPtr<IDWriteFactory5> dwrite;
static ComPtr<IWICImagingFactory> wic;
static ComPtr<IDWriteFontCollection1> fonts;
static ComPtr<IDWriteInMemoryFontFileLoader> fontLoader;
static wstring uiFamily = L"Segoe UI Semibold";

ID2D1Factory* D2D()
{
    if (!d2d) D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, IID_PPV_ARGS(&d2d));
    return d2d.Get();
}

IWICImagingFactory* Wic()
{
    if (!wic) CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&wic));
    return wic.Get();
}

// Readex Pro is stored inside the exe, so nothing has to be installed for it to show.
static void LoadFont()
{
    HRSRC found = FindResourceW(nullptr, L"READEX", RT_RCDATA);
    if (!found) return;
    void* data = LockResource(LoadResource(nullptr, found));
    ComPtr<IDWriteFontFile> file;
    ComPtr<IDWriteFontSetBuilder1> builder;
    ComPtr<IDWriteFontSet> set;
    ComPtr<IDWriteFontFamily> family;
    ComPtr<IDWriteLocalizedStrings> names;
    if (FAILED(dwrite->CreateInMemoryFontFileLoader(&fontLoader))) return;
    dwrite->RegisterFontFileLoader(fontLoader.Get());
    if (FAILED(fontLoader->CreateInMemoryFontFileReference(dwrite.Get(), data, SizeofResource(nullptr, found), nullptr, &file))) return;
    if (FAILED(dwrite->CreateFontSetBuilder(&builder))) return;
    builder->AddFontFile(file.Get());
    if (FAILED(builder->CreateFontSet(&set)) || FAILED(dwrite->CreateFontCollectionFromFontSet(set.Get(), &fonts))) return;
    if (FAILED(fonts->GetFontFamily(0, (IDWriteFontFamily**)family.GetAddressOf())) || FAILED(family->GetFamilyNames(&names)))
    {
        fonts.Reset();
        return;
    }
    wchar_t name[128] = L"";
    names->GetString(0, name, 128);
    uiFamily = name;
}

IDWriteFactory5* DWrite()
{
    if (!dwrite)
    {
        DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory5), (IUnknown**)dwrite.GetAddressOf());
        LoadFont();
    }
    return dwrite.Get();
}

D2D1_COLOR_F ToD2D(Argb c)
{
    return D2D1::ColorF(((c >> 16) & 255) / 255.f, ((c >> 8) & 255) / 255.f, (c & 255) / 255.f, (c >> 24) / 255.f);
}

float Luminance(Argb c)
{
    auto linear = [c](int shift) { return powf(((c >> shift) & 255) / 255.f, 2.2f); };
    return 0.2126f * linear(16) + 0.7152f * linear(8) + 0.0722f * linear(0);
}

bool ReadsRightToLeft(const wstring& text)
{
    for (wchar_t c : text)
    {
        if ((c >= 0x0590 && c <= 0x08FF) || (c >= 0xFB1D && c <= 0xFEFC)) return true;
        if (iswalpha(c)) return false;
    }
    return false;
}

ComPtr<IDWriteTextLayout> Layout(const wstring& text, float size, Face face, float maxWidth, bool wrap)
{
    ComPtr<IDWriteTextFormat> format;
    ComPtr<IDWriteTextLayout> layout;
    IDWriteFactory5* factory = DWrite();
    bool ui = face == Face::Ui;
    factory->CreateTextFormat(ui ? uiFamily.c_str() : L"Consolas", ui ? fonts.Get() : nullptr,
        ui ? DWRITE_FONT_WEIGHT_MEDIUM : DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, L"", &format);
    if (!format) return layout;
    format->SetWordWrapping(wrap ? DWRITE_WORD_WRAPPING_WRAP : DWRITE_WORD_WRAPPING_NO_WRAP);
    // Fixed line metrics keep Latin and Arabic lines the same height, with capitals optically centred.
    if (ui) format->SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * 1.4f, size * 1.05f);
    factory->CreateTextLayout(text.c_str(), (UINT32)text.size(), format.Get(), maxWidth, 10000, &layout);
    if (layout && ReadsRightToLeft(text)) layout->SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
    return layout;
}

SIZE Measure(const wstring& text, float size, Face face)
{
    auto layout = Layout(text, size, face, 10000, false);
    DWRITE_TEXT_METRICS m = {};
    if (layout) layout->GetMetrics(&m);
    return SIZE{ (LONG)ceilf(m.widthIncludingTrailingWhitespace), (LONG)ceilf(m.height) };
}

// ---------------------------------------------------------------- surface

bool Surface::Create(int width, int height)
{
    if (rt && width == w && height == h) return true;
    Free();
    if (FAILED(Wic()->CreateBitmap(width, height, GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand, &bitmap))) return false;
    auto props = D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED), 96, 96);
    if (FAILED(D2D()->CreateWicBitmapRenderTarget(bitmap.Get(), props, &rt))) return false;
    rt->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    w = width;
    h = height;
    return true;
}

void Surface::Free()
{
    brush.Reset();
    rt.Reset();
    bitmap.Reset();
    w = h = 0;
}

void Surface::Pixels(const std::function<void(Argb*, int)>& edit)
{
    ComPtr<IWICBitmapLock> lock;
    WICRect all = { 0, 0, w, h };
    if (!bitmap || FAILED(bitmap->Lock(&all, WICBitmapLockRead | WICBitmapLockWrite, &lock))) return;
    UINT stride = 0, size = 0;
    BYTE* data = nullptr;
    lock->GetStride(&stride);
    lock->GetDataPointer(&size, &data);
    if (data) edit((Argb*)data, (int)stride / 4);
}

void Surface::Begin(const RECT* clip)
{
    rt->BeginDraw();
    clipped = clip != nullptr;
    if (clip)
        rt->PushAxisAlignedClip(D2D1::RectF((float)clip->left, (float)clip->top, (float)clip->right, (float)clip->bottom), D2D1_ANTIALIAS_MODE_ALIASED);
}

void Surface::End()
{
    if (clipped) rt->PopAxisAlignedClip();
    rt->EndDraw();
}

void Surface::Present(HDC dc, const RECT& area)
{
    RECT r = Clip(area, Box(0, 0, w, h));
    if (Empty(r)) return;
    Pixels([&](Argb* px, int stride)
    {
        BITMAPINFO info = {};
        info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
        info.bmiHeader.biWidth = stride;
        info.bmiHeader.biHeight = -H(r);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        SetDIBitsToDevice(dc, r.left, r.top, W(r), H(r), r.left, 0, 0, H(r), px + (size_t)r.top * stride, &info, DIB_RGB_COLORS);
    });
}

ImageRef Surface::ToImage()
{
    auto image = std::make_shared<Image>(w, h);
    Pixels([&](Argb* px, int stride)
    {
        for (int y = 0; y < h; y++)
        {
            const Argb* from = px + (size_t)y * stride;
            Argb* to = image->Row(y);
            for (int x = 0; x < w; x++) to[x] = from[x] | 0xFF000000;
        }
    });
    return image;
}

ID2D1SolidColorBrush* Surface::Brush(Argb colour)
{
    if (!brush) rt->CreateSolidColorBrush(ToD2D(colour), &brush);
    else brush->SetColor(ToD2D(colour));
    return brush.Get();
}

void Surface::Fill(const RECT& r, Argb colour)
{
    rt->FillRectangle(D2D1::RectF((float)r.left, (float)r.top, (float)r.right, (float)r.bottom), Brush(colour));
}

void Surface::Frame(const RECT& r, Argb colour, int t)
{
    Fill(RECT{ r.left, r.top, r.right, r.top + t }, colour);
    Fill(RECT{ r.left, r.bottom - t, r.right, r.bottom }, colour);
    Fill(RECT{ r.left, r.top + t, r.left + t, r.bottom - t }, colour);
    Fill(RECT{ r.right - t, r.top + t, r.right, r.bottom - t }, colour);
}

void Surface::Write(const wstring& text, const RECT& box, float size, Argb colour, Align align, Face face, bool wrap)
{
    auto layout = Layout(text, size, face, (float)std::max(1, W(box)), wrap);
    if (!layout) return;
    bool flipped = ReadsRightToLeft(text);
    layout->SetTextAlignment(align == Align::Centre ? DWRITE_TEXT_ALIGNMENT_CENTER
        : (align == Align::Left) != flipped ? DWRITE_TEXT_ALIGNMENT_LEADING : DWRITE_TEXT_ALIGNMENT_TRAILING);
    if (!wrap)
    {
        DWRITE_TRIMMING trimming = { DWRITE_TRIMMING_GRANULARITY_CHARACTER };
        ComPtr<IDWriteInlineObject> dots;
        DWrite()->CreateEllipsisTrimmingSign(layout.Get(), &dots);
        layout->SetTrimming(&trimming, dots.Get());
    }
    DWRITE_TEXT_METRICS m = {};
    layout->GetMetrics(&m);
    float y = roundf(box.top + (H(box) - m.height) / 2);
    rt->DrawTextLayout(D2D1::Point2F((float)box.left, y), layout.Get(), Brush(colour), D2D1_DRAW_TEXT_OPTIONS_NONE);
}

void Surface::DrawImage(const Image& image, const RECT& at)
{
    ComPtr<ID2D1Bitmap> pixels;
    if (FAILED(rt->CreateBitmap(D2D1::SizeU(image.w, image.h), image.px.get(), image.w * 4,
        D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_IGNORE)), &pixels))) return;
    rt->DrawBitmap(pixels.Get(), D2D1::RectF((float)at.left, (float)at.top, (float)at.right, (float)at.bottom));
}

void Surface::Paper(const RECT& r, float scale)
{
    const Palette& c = Colours();
    Fill(r, c.bg);
    int step = (int)roundf(16 * scale);
    for (int x = r.left + step; x < r.right; x += step) Fill(Box(x, r.top, 1, H(r)), c.soft);
    for (int y = r.top + step; y < r.bottom; y += step) Fill(Box(r.left, y, W(r), 1), c.soft);
}

// ---------------------------------------------------------------- icons (Lucide, ISC licence, the set the site uses)

static const wchar_t* const iconPaths[(int)Icon::Count] =
{
    L"M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2",
    L"M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM8 21h8M12 17v4",
    L"M5 3h14M12 8v13M6 15l6 6l6-6",
    L"M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2M7 8h8M7 12h10M7 16h6",
    L"M2 22l1-1h3l9-9M3 21v-3l9-9M15 6l3.4-3.4a2.1 2.1 0 1 1 3 3L18 9l.4 .4a2.1 2.1 0 1 1-3 3l-3.8-3.8a2.1 2.1 0 1 1 3-3l.4 .4z",
    L"M3 12a9 9 0 1 0 9-9a9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5",
    L"M20 7h-9M14 17H5M20 17a3 3 0 1 1-6 0a3 3 0 1 1 6 0zM10 7a3 3 0 1 1-6 0a3 3 0 1 1 6 0z",
    L"M12 3a6 6 0 0 0 9 9a9 9 0 1 1-9-9z",
    L"M16 12a4 4 0 1 1-8 0a4 4 0 1 1 8 0zM12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41",
    L"M18 6L6 18M6 6l12 12",
    L"M4 4l7.07 17l2.51-7.39L21 11.07z",
    L"M7 7h10v10M7 17L17 7",
    L"M5 19L19 5",
    L"M3 4h18v16H3z",
    L"M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0z",
    L"M21.17 6.81a1 1 0 0 0-3.99-3.99L3.84 16.17a2 2 0 0 0-.5 .83l-1.32 4.35a.5 .5 0 0 0 .62 .62l4.35-1.32a2 2 0 0 0 .83-.5zM15 5l4 4",
    L"M9 11l-6 6v3h9l3-3M22 12l-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4",
    L"M4 7V4h16v3M9 20h6M12 4v16",
    L"M3 3h18v18H3zM10 9l2.5-1.75V16.75",
    L"M4 4h5.33v5.33H4zM14.67 4H20v5.33h-5.33zM9.33 9.33h5.34v5.34H9.33zM4 14.67h5.33V20H4zM14.67 14.67H20V20h-5.33z",
    L"M9 14L4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11",
    L"M15 14l5-5l-5-5M20 9H9.5A5.5 5.5 0 0 0 4 14.5A5.5 5.5 0 0 0 9.5 20H13",
    L"M9 4h6l-1 6l3 3H7l3-3zM12 13v7",
    L"M12 15V3M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5l5-5",
    L"M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2zM4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2",
    L"M20 6L9 17l-5-5",
    L"M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z",
    L"M12 2v10M18.4 6.6a9 9 0 1 1-12.77 .04",
    L"M12 7v6M12 17v.01M3 3h18v18H3z",
    L"M16 13l5.22 3.48a.5 .5 0 0 0 .78-.42V7.87a.5 .5 0 0 0-.75-.43L16 10.5M4 6h10a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
    L"M19 12a7 7 0 1 1-14 0a7 7 0 1 1 14 0z",
    L"M6 6h12v12H6z",
    L"M7 4l13 8l-13 8z",
    L"M11 4.7a.7 .7 0 0 0-1.2-.5L6.41 7.59A1.4 1.4 0 0 1 5.42 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.42a1.4 1.4 0 0 1 1 .41l3.38 3.39A.7 .7 0 0 0 11 19.3zM16 9a5 5 0 0 1 0 6M19.36 18.36a9 9 0 0 0 0-12.73",
    L"M11 4.7a.7 .7 0 0 0-1.2-.5L6.41 7.59A1.4 1.4 0 0 1 5.42 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.42a1.4 1.4 0 0 1 1 .41l3.38 3.39A.7 .7 0 0 0 11 19.3zM22 9l-6 6M16 9l6 6",
    L"M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3zM19 10v2a7 7 0 0 1-14 0v-2M12 19v3",
    L"M2 2l20 20M18.89 13.23A7.12 7.12 0 0 0 19 12v-2M5 10v2a7 7 0 0 0 12 5M15 9.34V5a3 3 0 0 0-5.68-1.33M9 9v3a3 3 0 0 0 5.12 2.12M12 19v3",
    L"M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0zM12 7v5l3.5 2",
    L"M2 2h20v20H2zM7 7h10v10H7z",
    L"M10.73 5.08A10.74 10.74 0 0 1 21.94 11.65a1 1 0 0 1 0 .7A10.75 10.75 0 0 1 20.49 14.84M14.08 14.16a3 3 0 0 1-4.24-4.24M17.48 17.5A10.75 10.75 0 0 1 2.06 12.35a1 1 0 0 1 0-.7A10.75 10.75 0 0 1 6.51 6.51M2 2l20 20",
    L"M3 3h14v14H3zM21 8v13H8",
    L"M21 21V11a8 8 0 0 0-8-8H3",
    L"M9 9.5A3 3 0 0 0 3.5 11v2A3 3 0 0 0 9 14.5V12H7M12.5 8v8M16.5 16V8h4M16.5 12h3",
    L"M15 3h6v6M10 14L21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
};

// Reads the part of SVG path syntax the icons use: M L H V A Z, absolute and relative.
static ComPtr<ID2D1PathGeometry> ParsePath(const wchar_t* s, bool filled)
{
    ComPtr<ID2D1PathGeometry> path;
    ComPtr<ID2D1GeometrySink> sink;
    D2D()->CreatePathGeometry(&path);
    path->Open(&sink);
    float x = 0, y = 0, sx = 0, sy = 0;
    bool open = false;
    wchar_t command = 0;
    auto number = [&]() -> float
    {
        while (*s == L' ' || *s == L',') s++;
        wchar_t* end;
        float v = wcstof(s, &end);
        s = end;
        return v;
    };
    while (*s)
    {
        while (*s == L' ' || *s == L',') s++;
        if (!*s) break;
        if (iswalpha(*s)) command = *s++;
        bool relative = iswlower(command) != 0;
        float ox = relative ? x : 0, oy = relative ? y : 0;
        switch (towupper(command))
        {
        case L'M':
            if (open) sink->EndFigure(D2D1_FIGURE_END_OPEN);
            x = ox + number(); y = oy + number();
            sx = x; sy = y;
            sink->BeginFigure(D2D1::Point2F(x, y), filled ? D2D1_FIGURE_BEGIN_FILLED : D2D1_FIGURE_BEGIN_HOLLOW);
            open = true;
            command = relative ? L'l' : L'L';
            break;
        case L'L': x = ox + number(); y = oy + number(); sink->AddLine(D2D1::Point2F(x, y)); break;
        case L'H': x = ox + number(); sink->AddLine(D2D1::Point2F(x, y)); break;
        case L'V': y = oy + number(); sink->AddLine(D2D1::Point2F(x, y)); break;
        case L'A':
        {
            D2D1_ARC_SEGMENT arc;
            arc.size.width = number();
            arc.size.height = number();
            arc.rotationAngle = number();
            arc.arcSize = number() != 0 ? D2D1_ARC_SIZE_LARGE : D2D1_ARC_SIZE_SMALL;
            arc.sweepDirection = number() != 0 ? D2D1_SWEEP_DIRECTION_CLOCKWISE : D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE;
            x = ox + number(); y = oy + number();
            arc.point = D2D1::Point2F(x, y);
            sink->AddArc(arc);
            break;
        }
        case L'Z':
            if (open) sink->EndFigure(D2D1_FIGURE_END_CLOSED);
            open = false;
            x = sx; y = sy;
            break;
        default: s++; break;
        }
    }
    if (open) sink->EndFigure(D2D1_FIGURE_END_OPEN);
    sink->Close();
    return path;
}

static ID2D1StrokeStyle* RoundStroke()
{
    static ComPtr<ID2D1StrokeStyle> style;
    if (!style)
        D2D()->CreateStrokeStyle(D2D1::StrokeStyleProperties(D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND,
            D2D1_LINE_JOIN_ROUND), nullptr, 0, &style);
    return style.Get();
}

static D2D1::Matrix3x2F Place(ID2D1RenderTarget* rt, float scale, float x, float y, D2D1_MATRIX_3X2_F* old)
{
    rt->GetTransform(old);
    return D2D1::Matrix3x2F::Scale(scale, scale) * D2D1::Matrix3x2F::Translation(x, y) * *D2D1::Matrix3x2F::ReinterpretBaseType(old);
}

void Surface::Draw(Icon icon, const RECT& box, float size, Argb colour, float stroke)
{
    static ComPtr<ID2D1PathGeometry> cache[(int)Icon::Count];
    auto& path = cache[(int)icon];
    bool filled = icon == Icon::Blur || icon == Icon::RecordDot || icon == Icon::StopSquare;
    if (!path) path = ParsePath(iconPaths[(int)icon], filled);
    D2D1_MATRIX_3X2_F old;
    rt->SetTransform(Place(rt.Get(), size / 24, roundf(box.left + (W(box) - size) / 2), roundf(box.top + (H(box) - size) / 2), &old));
    if (filled) rt->FillGeometry(path.Get(), Brush(colour));
    else rt->DrawGeometry(path.Get(), Brush(colour), stroke, RoundStroke());
    rt->SetTransform(old);
}

// SNIPT in heavy wide strokes to sit beside KASHKOOL. The I is a cut line, the way the site plays with its O.
void Surface::Wordmark(float x, float y, float height, Argb ink)
{
    static ComPtr<ID2D1PathGeometry> letters, slope, cut;
    static ComPtr<ID2D1StrokeStyle> dashes;
    if (!letters)
    {
        letters = ParsePath(L"M28 5H10.5A5.5 5.5 0 0 0 10.5 16H20.5A5.5 5.5 0 0 1 20.5 27H3"
                            L"M39 32V0M64 32V0"
                            L"M94 32V5H110A6.5 6.5 0 0 1 110 18H94M124 5H152M138 5V32", false);
        slope = ParsePath(L"M34 0H46.5L69 32H56.5Z", true); // of the N, from corner to corner
        cut = ParsePath(L"M79 0V32", false);
        float pattern[] = { 0.7f, 0.55f };
        D2D()->CreateStrokeStyle(D2D1::StrokeStyleProperties(D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
            D2D1_LINE_JOIN_MITER, 10, D2D1_DASH_STYLE_CUSTOM, 0), pattern, 2, &dashes);
    }
    D2D1_MATRIX_3X2_F old;
    rt->SetTransform(Place(rt.Get(), height / 32, x, y, &old));
    rt->DrawGeometry(letters.Get(), Brush(ink), 10);
    rt->FillGeometry(slope.Get(), Brush(ink));
    rt->DrawGeometry(cut.Get(), Brush(Accent()), 10, dashes.Get());
    rt->SetTransform(old);
}

// ---------------------------------------------------------------- palette, copied from the site's stylesheet

const Tint kBlue = { 0xFF2F6FED, 0xFFDCE8FF, 0xFF86ABF5, 0xFF223251 }, kViolet = { 0xFF7C4DDB, 0xFFE9DFFB, 0xFFB398EA, 0xFF36294C },
           kPink = { 0xFFD92D5A, 0xFFFBDDE5, 0xFFE9859F, 0xFF4F202B }, kTeal = { 0xFF0E9384, 0xFFD5F2EE, 0xFF73C0B8, 0xFF1A3B36 },
           kAmber = { 0xFFC46A06, 0xFFFCEBCF, 0xFFDDA96F, 0xFF493015 }, kCyan = { 0xFF0B87A8, 0xFFD6EFF6, 0xFF71B9CD, 0xFF19383F },
           kGreen = { 0xFF2E9E5B, 0xFFDDF3E4, 0xFF86C7A0, 0xFF223E2B }, kSlate = { 0xFF5B6472, 0xFFE9ECF1, 0xFFA0A5AD, 0xFF2E2F31 },
           kOrange = { 0xFFD9532B, 0xFFFBE3D9, 0xFFE99B84, 0xFF4F2A1E };
Argb Tint::Line() const { return settings.dark ? darkLine : line; }
Argb Tint::Fill() const { return settings.dark ? darkFill : fill; }

const Palette& Colours()
{
    static const Palette light = { 0xFFD8D8D3, 0xFFE6E6E1, 0xFFCBCBC5, 0xFFCBCBC6, 0xFF0D0D0D, 0xFF55554F, 0xFFD97757, 0xFF0D0D0D };
    static const Palette dark = { 0xFF070707, 0xFF141414, 0xFF242424, 0xFF1D1D1B, 0xFFE8E8E2, 0xFF9A9A93, 0xFF6EE81C, 0xFF070707 };
    return settings.dark ? dark : light;
}
