//! Drawing: Direct2D and DirectWrite on a plain memory bitmap. No graphics driver gets loaded, which is most of why Snipt
//! stays small in memory.
use crate::base::*;
pub use crate::icons::*;
use crate::settings::settings;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{Interface, PCWSTR, w};
use windows_numerics::{Matrix3x2, Vector2};

struct Factories {
    d2d: Option<ID2D1Factory>,
    dwrite: Option<IDWriteFactory5>,
    wic: Option<IWICImagingFactory>,
    fonts: Option<IDWriteFontCollection1>,
    ui_family: Vec<u16>,
    /// The heavier cut, and its name.
    heavy: Option<(IDWriteFontCollection1, Vec<u16>)>,
    round: Option<ID2D1StrokeStyle>,
    icons: [Option<ID2D1PathGeometry>; ICON_COUNT],
    wordmark: Option<(ID2D1PathGeometry, ID2D1PathGeometry, ID2D1PathGeometry, ID2D1StrokeStyle)>,
}
static FACTORIES: Ui<Factories> = Ui::new(Factories { d2d: None, dwrite: None, wic: None, fonts: None, ui_family: Vec::new(), heavy: None, round: None, icons: [const { None }; ICON_COUNT], wordmark: None });

/// Readex Pro is stored inside the exe, so nothing has to be installed for it to show.
static READEX: &[u8] = include_bytes!("../res/ReadexPro-Medium-subset.ttf");
/// A step heavier, for words that stand on liquid glass.
static READEX_HEAVY: &[u8] = include_bytes!("../res/ReadexPro-SemiBold-subset.ttf");

pub fn d2d() -> ID2D1Factory {
    let f = FACTORIES.get();
    if f.d2d.is_none() {
        f.d2d = unsafe { D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok() };
    }
    f.d2d.clone().expect("Direct2D")
}

pub fn wic() -> IWICImagingFactory {
    let f = FACTORIES.get();
    if f.wic.is_none() {
        f.wic = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() };
    }
    f.wic.clone().expect("the imaging part of Windows")
}

/// A second one for another thread: the first belongs to the thread with the windows.
pub fn new_wic() -> Option<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() }
}

fn load_font(dwrite: &IDWriteFactory5, bytes: &'static [u8]) -> Option<(IDWriteFontCollection1, Vec<u16>)> {
    unsafe {
        let loader = dwrite.CreateInMemoryFontFileLoader().ok()?;
        dwrite.RegisterFontFileLoader(&loader).ok()?;
        let file = loader.CreateInMemoryFontFileReference(dwrite, bytes.as_ptr() as *const _, bytes.len() as u32, None).ok()?;
        let builder = dwrite.CreateFontSetBuilder().ok()?;
        builder.AddFontFile(&file).ok()?;
        let set = builder.CreateFontSet().ok()?;
        let fonts = dwrite.CreateFontCollectionFromFontSet(&set).ok()?;
        let family = fonts.cast::<IDWriteFontCollection>().ok()?.GetFontFamily(0).ok()?;
        let names = family.GetFamilyNames().ok()?;
        let mut name = [0u16; 128];
        names.GetString(0, &mut name).ok()?;
        let end = name.iter().position(|&c| c == 0).unwrap_or(0);
        Some((fonts, name[..=end].to_vec()))
    }
}

pub fn dwrite() -> IDWriteFactory5 {
    let f = FACTORIES.get();
    if f.dwrite.is_none() {
        let made = unsafe { DWriteCreateFactory::<IDWriteFactory5>(DWRITE_FACTORY_TYPE_SHARED).ok() };
        f.ui_family = wide("Segoe UI Semibold");
        if let Some((fonts, name)) = made.as_ref().and_then(|d| load_font(d, READEX)) {
            f.fonts = Some(fonts);
            f.ui_family = name;
        }
        f.heavy = made.as_ref().and_then(|d| load_font(d, READEX_HEAVY));
        f.dwrite = made;
    }
    f.dwrite.clone().expect("DirectWrite")
}

pub fn to_d2d(c: Argb) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: ((c >> 16) & 255) as f32 / 255.0, g: ((c >> 8) & 255) as f32 / 255.0, b: (c & 255) as f32 / 255.0, a: (c >> 24) as f32 / 255.0 }
}

pub fn rect_f(r: &Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 }
}

pub fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

pub fn luminance(c: Argb) -> f32 {
    let linear = |shift: u32| (((c >> shift) & 255) as f32 / 255.0).powf(2.2);
    0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
}

pub fn reads_right_to_left_wide(text: &[u16]) -> bool {
    for c in char::decode_utf16(text.iter().copied()).flatten() {
        let u = c as u32;
        if (0x0590..=0x08FF).contains(&u) || (0xFB1D..=0xFEFC).contains(&u) {
            return true;
        }
        if c.is_alphabetic() {
            return false;
        }
    }
    false
}

pub fn reads_right_to_left(text: &str) -> bool {
    for c in text.chars() {
        let u = c as u32;
        if (0x0590..=0x08FF).contains(&u) || (0xFB1D..=0xFEFC).contains(&u) {
            return true;
        }
        if c.is_alphabetic() {
            return false;
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Ui,
    Mono,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

pub fn layout_wide(text: &[u16], size: f32, face: Face, max_width: f32, wrap: bool) -> Option<IDWriteTextLayout> {
    let factory = dwrite();
    let f = FACTORIES.get();
    // Linux writes everything in the letters of a terminal, a little smaller since they are wider; Arabic keeps its own
    let style = crate::style::shape();
    let terminal = face == Face::Ui && style.mono && !text.iter().any(|c| (0x600..0x700).contains(c));
    let (face, size) = if terminal { (Face::Mono, size * 0.92) } else { (face, size) };
    let ui = face == Face::Ui;
    // a step heavier where the style asks for it, so that the words hold over whatever shows through
    let heavy = if ui && style.weights[0] >= 600 { f.heavy.as_ref() } else { None };
    let (fonts, family) = heavy.map_or((f.fonts.as_ref(), &f.ui_family), |h| (Some(&h.0), &h.1));
    unsafe {
        let format = factory
            .CreateTextFormat(
                if ui { PCWSTR(family.as_ptr()) } else { w!("Consolas") },
                if ui { fonts.and_then(|c| c.cast::<IDWriteFontCollection>().ok()) } else { None }.as_ref(),
                if heavy.is_some() { DWRITE_FONT_WEIGHT_SEMI_BOLD } else if ui { DWRITE_FONT_WEIGHT_MEDIUM } else { DWRITE_FONT_WEIGHT_NORMAL },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )
            .ok()?;
        _ = format.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
        // Fixed line metrics keep Latin and Arabic lines the same height, with capitals optically centred.
        if ui {
            _ = format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * 1.4, size * 1.05);
        }
        let layout = factory.CreateTextLayout(text, &format, max_width, 10000.0).ok()?;
        if reads_right_to_left_wide(text) {
            _ = layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
        }
        Some(layout)
    }
}

pub fn layout(text: &str, size: f32, face: Face, max_width: f32, wrap: bool) -> Option<IDWriteTextLayout> {
    let units: Vec<u16> = text.encode_utf16().collect();
    layout_wide(&units, size, face, max_width, wrap)
}

pub fn metrics(layout: &IDWriteTextLayout) -> DWRITE_TEXT_METRICS {
    let mut m = DWRITE_TEXT_METRICS::default();
    unsafe { _ = layout.GetMetrics(&mut m) };
    m
}

pub fn measure(text: &str, size: f32, face: Face) -> Size {
    let m = layout(text, size, face, 10000.0, false).map(|l| metrics(&l)).unwrap_or_default();
    Size { w: m.widthIncludingTrailingWhitespace.ceil() as i32, h: m.height.ceil() as i32 }
}

// ---------------------------------------------------------------- surface

/// A software-rendered bitmap.
#[derive(Default)]
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub rt: Option<ID2D1RenderTarget>,
    bitmap: Option<IWICBitmap>,
    brush: Option<ID2D1SolidColorBrush>,
    clipped: bool,
}

impl Surface {
    pub fn create(&mut self, width: i32, height: i32) -> bool {
        if self.rt.is_some() && width == self.w && height == self.h {
            return true;
        }
        self.free();
        unsafe {
            let Ok(bitmap) = wic().CreateBitmap(width.max(1) as u32, height.max(1) as u32, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand) else { return false };
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let Ok(rt) = d2d().CreateWicBitmapRenderTarget(&bitmap, &props) else { return false };
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.brush = rt.CreateSolidColorBrush(&to_d2d(0xFF000000), None).ok();
            self.rt = Some(rt);
            self.bitmap = Some(bitmap);
        }
        self.w = width;
        self.h = height;
        self.brush.is_some()
    }

    pub fn free(&mut self) {
        self.brush = None;
        self.rt = None;
        self.bitmap = None;
        self.w = 0;
        self.h = 0;
    }

    pub fn target(&self) -> &ID2D1RenderTarget {
        self.rt.as_ref().expect("a surface that was created")
    }

    /// Never between begin and end. The slice is `stride` pixels a row.
    pub fn pixels<R: Default>(&self, edit: impl FnOnce(&mut [Argb], usize) -> R) -> R {
        let Some(bitmap) = &self.bitmap else { return R::default() };
        unsafe {
            let all = WICRect { X: 0, Y: 0, Width: self.w, Height: self.h };
            let Ok(lock) = bitmap.Lock(&all, (WICBitmapLockRead.0 | WICBitmapLockWrite.0) as u32) else { return R::default() };
            let stride = lock.GetStride().unwrap_or(0) as usize / 4;
            let (mut size, mut data) = (0u32, std::ptr::null_mut());
            if lock.GetDataPointer(&mut size, &mut data).is_err() || data.is_null() || stride == 0 {
                return R::default();
            }
            edit(std::slice::from_raw_parts_mut(data as *mut Argb, size as usize / 4), stride)
        }
    }

    pub fn begin(&mut self, clip: Option<&Rect>) {
        unsafe {
            self.target().BeginDraw();
            self.clipped = clip.is_some();
            if let Some(clip) = clip {
                self.target().PushAxisAlignedClip(&rect_f(clip), D2D1_ANTIALIAS_MODE_ALIASED);
            }
        }
    }

    pub fn end(&mut self) {
        unsafe {
            if self.clipped {
                self.target().PopAxisAlignedClip();
            }
            _ = self.target().EndDraw(None, None);
        }
    }

    pub fn present(&self, dc: HDC, area: &Rect) {
        let r = area.clip(&bx(0, 0, self.w, self.h));
        if r.empty() {
            return;
        }
        self.pixels(|px, stride| unsafe {
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: stride as i32, biHeight: -r.h(), biPlanes: 1, biBitCount: 32, ..Default::default() };
            SetDIBitsToDevice(dc, r.left, r.top, r.w() as u32, r.h() as u32, r.left, 0, 0, r.h() as u32, px.as_ptr().add(r.top as usize * stride) as *const _, &info, DIB_RGB_COLORS);
        });
    }

    /// The pixels as they are, premultiplied and with their alpha, for windows that are partly see-through.
    pub fn raw(&self) -> Image {
        let mut image = Image::new(self.w, self.h);
        let w = self.w as usize;
        self.pixels(|px, stride| {
            for y in 0..self.h as usize {
                image.px[y * w..(y + 1) * w].copy_from_slice(&px[y * stride..y * stride + w]);
            }
        });
        image
    }

    pub fn to_image(&self) -> Image {
        let mut image = self.raw();
        for p in &mut image.px {
            *p |= 0xFF000000;
        }
        image
    }

    /// Puts a picture in as it is, top left.
    pub fn put(&self, image: &Image) {
        let w = image.w.min(self.w) as usize;
        self.pixels(|px, stride| {
            for y in 0..image.h.min(self.h) as usize {
                px[y * stride..y * stride + w].copy_from_slice(&image.row(y as i32)[..w]);
            }
        });
    }

    pub fn brush(&self, colour: Argb) -> &ID2D1SolidColorBrush {
        let brush = self.brush.as_ref().expect("a surface that was created");
        unsafe { brush.SetColor(&to_d2d(colour)) };
        brush
    }

    pub fn fill(&self, r: &Rect, colour: Argb) {
        unsafe { self.target().FillRectangle(&rect_f(r), self.brush(colour)) };
    }

    pub fn fill_f(&self, r: &D2D_RECT_F, colour: Argb) {
        unsafe { self.target().FillRectangle(r, self.brush(colour)) };
    }

    /// A button, a field or a tile: its edge in the line colour, and `inside` within it. The two never lie over each
    /// other, so see-through colours come out as they are.
    pub fn cell(&self, r: &Rect, inside: Argb) {
        let c = colours();
        // filled with the style's colour it gets the line that belongs to that colour
        let line = if inside == c.accent { c.accent_edge } else { c.line };
        let round = crate::style::corner(r.h());
        if round <= 0.0 {
            if line >> 24 > 0 {
                self.frame(r, line, 1);
            }
            return self.fill(&r.grow(-1), inside);
        }
        // Round, in the styles that are: the inside first, then the line on the half pixel so that it stays one pixel thin.
        let edge = D2D_RECT_F { left: r.left as f32 + 0.5, top: r.top as f32 + 0.5, right: r.right as f32 - 0.5, bottom: r.bottom as f32 - 0.5 };
        let shape = D2D1_ROUNDED_RECT { rect: edge, radiusX: round, radiusY: round };
        unsafe {
            self.target().FillRoundedRectangle(&shape, self.brush(inside));
            if inside >> 24 > 0x40 {
                self.shine(&r.grow(-1));
            }
            if line >> 24 > 0 {
                self.target().DrawRoundedRectangle(&shape, self.brush(line), 1.0, None);
            }
        }
    }

    /// Aero: the light on the upper half of everything that stands out, and the thin bright line within its edge.
    pub fn shine(&self, r: &Rect) {
        let t = crate::style::look();
        if t.gloss <= 0.0 {
            return;
        }
        self.gloss(&r.grow(-1), if t.dark { (0.34, 0.12) } else { (0.62, 0.22) });
        self.frame(r, if t.dark { 0x50FFFFFF } else { 0xA0FFFFFF }, 1);
    }

    /// White light on the upper half of `r`, from the first strength to the second, ending in a hard edge as on glass,
    /// and a faint glow coming back at the bottom.
    pub fn gloss(&self, r: &Rect, (from, to): (f32, f32)) {
        let half = r.h() / 2;
        for i in 0..half {
            let a = from + (to - from) * i as f32 / half.max(1) as f32;
            self.fill(&bx(r.left, r.top + i, r.w(), 1), ((a * 255.0) as u32) << 24 | 0xFFFFFF);
        }
        let low = r.h() / 4;
        for i in 0..low {
            let a = to * 0.8 * (i + 1) as f32 / low as f32;
            self.fill(&bx(r.left, r.bottom - low + i, r.w(), 1), ((a * 255.0) as u32) << 24 | 0xFFFFFF);
        }
    }

    /// The film of Clear under a row or a group, a little inside `r`, so that what is behind shows between them.
    pub fn film(&self, r: &Rect, inset: i32) {
        let c = colours();
        if c.film >> 24 > 0 {
            let r = r.grow(-inset);
            self.block_round(&r, c.film, crate::style::corner(r.h()));
        }
    }

    /// The line around a whole window, with its corners.
    pub fn edge(&self, scale: f32) {
        let (t, all) = (crate::style::look(), bx(0, 0, self.w, self.h));
        let shape = crate::style::shape();
        if t.panel_line.a <= 0.0 || crate::glass::liquid() {
            return; // Frosted has none, and liquid glass brings its own light
        }
        let colour = ((t.panel_line.a * 255.0).round() as u32) << 24 | t.panel_line.rgb;
        let thick = (shape.edge * scale).max(1.0).round();
        let round = t.panel_radius * scale;
        if round <= 0.0 {
            return self.frame(&all, colour, thick as i32);
        }
        let ring = |inset: f32, colour: Argb| unsafe {
            let at = D2D_RECT_F { left: inset, top: inset, right: self.w as f32 - inset, bottom: self.h as f32 - inset };
            let round = (round - inset).max(0.0);
            self.target().DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: at, radiusX: round, radiusY: round }, self.brush(colour), thick, None);
        };
        ring(thick / 2.0, colour);
        if t.gloss > 0.0 {
            ring(thick * 1.5, if t.dark { 0x90FFFFFF } else { 0xE0FFFFFF });
        }
    }

    /// A filled piece with the corners of the style: the block of a switch, a mark on what is chosen.
    pub fn block(&self, r: &Rect, colour: Argb) {
        let round = crate::style::corner(r.h());
        if round <= 0.0 {
            return self.fill(r, colour);
        }
        self.block_round(r, colour, round);
    }

    /// The same with corners of a given radius.
    pub fn block_round(&self, r: &Rect, colour: Argb, round: f32) {
        let shape = D2D1_ROUNDED_RECT { rect: rect_f(r), radiusX: round, radiusY: round };
        unsafe { self.target().FillRoundedRectangle(&shape, self.brush(colour)) };
    }

    /// Aero: the light on the upper half of a small window that is all glass.
    pub fn sheen(&self) {
        let t = crate::style::look();
        if t.gloss > 0.0 {
            self.gloss(&bx(0, 0, self.w, self.h), if t.dark { (0.24, 0.07) } else { (0.6, 0.2) });
        }
    }

    /// A thin line just inside `r`, with corners of a given radius.
    pub fn ring_round(&self, r: &Rect, colour: Argb, round: f32) {
        let edge = D2D_RECT_F { left: r.left as f32 + 0.5, top: r.top as f32 + 0.5, right: r.right as f32 - 0.5, bottom: r.bottom as f32 - 0.5 };
        unsafe { self.target().DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: edge, radiusX: round, radiusY: round }, self.brush(colour), 1.0, None) };
    }

    /// The ground of a whole window: the glass, or the flat colour where there is none.
    pub fn ground(&self, glass: Option<&mut crate::glass::Ground>, flat: Argb, scale: f32) {
        let size = Size { w: self.w, h: self.h };
        match glass.filter(|_| crate::glass::on()) {
            Some(glass) if glass.covers(size) => glass.lay(self, point(0, 0), size, scale),
            // without the picture the see-through colours need something under them all the same
            _ if crate::glass::on() => self.fill(&bx(0, 0, self.w, self.h), 0xFF000000 | crate::style::look().ground),
            _ => self.fill(&bx(0, 0, self.w, self.h), flat),
        }
    }

    /// The ground again, in one part of the window: for a band that is drawn over what scrolls beneath it.
    pub fn ground_in(&self, glass: Option<&mut crate::glass::Ground>, flat: Argb, scale: f32, part: &Rect) {
        unsafe {
            self.target().PushAxisAlignedClip(&rect_f(part), D2D1_ANTIALIAS_MODE_ALIASED);
            self.ground(glass, flat, scale);
            self.target().PopAxisAlignedClip();
        }
    }

    /// What lights up under the mouse or shows what is chosen: the whole of `r`, and in the round
    /// styles a round piece a little inside it.
    pub fn wash(&self, r: &Rect, colour: Argb, inset: i32) {
        if colour >> 24 == 0 {
            return;
        }
        if crate::style::loose() { self.block(&r.grow(-inset), colour) } else { self.fill(r, colour) }
    }

    /// A picture with round corners.
    pub fn draw_image_round(&self, image: &Image, at: &Rect, round: f32) {
        let Some(pixels) = self.bitmap_of(image, D2D1_ALPHA_MODE_IGNORE) else { return };
        unsafe {
            let Ok(brush) = self.target().CreateBitmapBrush(&pixels, None, None) else { return };
            let (x, y) = (at.w() as f32 / image.w.max(1) as f32, at.h() as f32 / image.h.max(1) as f32);
            brush.SetTransform(&Matrix3x2 { m11: x, m12: 0.0, m21: 0.0, m22: y, m31: at.left as f32, m32: at.top as f32 });
            self.target().FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect_f(at), radiusX: round, radiusY: round }, &brush);
        }
    }

    /// A sheet of glass with nothing outside its corners.
    pub fn draw_sheet(&self, sheet: &Image, at: &Rect) {
        if let Some(pixels) = self.bitmap_of(sheet, D2D1_ALPHA_MODE_PREMULTIPLIED) {
            unsafe { self.target().DrawBitmap(&pixels, Some(&rect_f(at)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
        }
    }

    /// A line around `r` with the corners of the style: what the keyboard is on, or what is chosen.
    pub fn ring(&self, r: &Rect, colour: Argb, t: i32) {
        let round = crate::style::corner(r.h());
        if round <= 0.0 {
            return self.frame(r, colour, t);
        }
        let half = t as f32 / 2.0;
        let at = D2D_RECT_F { left: r.left as f32 + half, top: r.top as f32 + half, right: r.right as f32 - half, bottom: r.bottom as f32 - half };
        unsafe { self.target().DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: at, radiusX: round, radiusY: round }, self.brush(colour), t as f32, None) };
    }

    pub fn frame(&self, r: &Rect, colour: Argb, t: i32) {
        self.fill(&rect(r.left, r.top, r.right, r.top + t), colour);
        self.fill(&rect(r.left, r.bottom - t, r.right, r.bottom), colour);
        self.fill(&rect(r.left, r.top + t, r.left + t, r.bottom - t), colour);
        self.fill(&rect(r.right - t, r.top + t, r.right, r.bottom - t), colour);
    }

    pub fn write(&self, text: &str, b: &Rect, size: f32, colour: Argb, align: Align, face: Face, wrap: bool) {
        let Some(layout) = layout(text, size, face, 1.max(b.w()) as f32, wrap) else { return };
        let flipped = reads_right_to_left(text);
        unsafe {
            _ = layout.SetTextAlignment(if align == Align::Centre {
                DWRITE_TEXT_ALIGNMENT_CENTER
            } else if (align == Align::Left) != flipped {
                DWRITE_TEXT_ALIGNMENT_LEADING
            } else {
                DWRITE_TEXT_ALIGNMENT_TRAILING
            });
            if !wrap {
                let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                if let Ok(dots) = dwrite().CreateEllipsisTrimmingSign(&layout) {
                    _ = layout.SetTrimming(&trimming, &dots);
                }
            }
            let m = metrics(&layout);
            let y = (b.top as f32 + (b.h() as f32 - m.height) / 2.0).round();
            if colours().film >> 24 > 0 {
                // Clear: a soft shadow holds the words where the picture behind is lively
                let shade = opposite(colour) & 0xFFFFFF | 0x38000000;
                for (x, down) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (0.0, 2.0)] {
                    self.target().DrawTextLayout(v2(b.left as f32 + x, y + down), &layout, self.brush(shade), D2D1_DRAW_TEXT_OPTIONS_NONE);
                }
            }
            self.target().DrawTextLayout(v2(b.left as f32, y), &layout, self.brush(colour), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }

    /// Short for the usual: one line, the interface's typeface.
    pub fn say(&self, text: &str, b: &Rect, size: f32, colour: Argb, align: Align) {
        self.write(text, b, size, colour, align, Face::Ui, false);
    }

    pub fn bitmap_of(&self, image: &Image, alpha: D2D1_ALPHA_MODE) -> Option<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: alpha }, dpiX: 96.0, dpiY: 96.0 };
        unsafe { self.target().CreateBitmap(D2D_SIZE_U { width: image.w as u32, height: image.h as u32 }, Some(image.px.as_ptr() as *const _), image.w as u32 * 4, &props).ok() }
    }

    /// Opaque, fitted exactly.
    pub fn draw_image(&self, image: &Image, at: &Rect) {
        self.draw_image_faded(image, at, 1.0);
    }

    pub fn draw_image_faded(&self, image: &Image, at: &Rect, opacity: f32) {
        if let Some(pixels) = self.bitmap_of(image, D2D1_ALPHA_MODE_IGNORE) {
            unsafe { self.target().DrawBitmap(&pixels, Some(&rect_f(at)), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
        }
    }

    /// The top of a window: grid paper in the house style, a bar in Mac's, a shine on Aero's glass.
    pub fn paper(&self, r: &Rect, scale: f32) {
        let (c, t) = (colours(), crate::style::look());
        match t.shape {
            crate::kit::Shape::Kashkool => {
                self.fill(r, c.bg);
                let step = (16.0 * scale).round() as i32;
                let mut x = r.left + step;
                while x < r.right {
                    self.fill(&bx(x, r.top, 1, r.h()), c.soft);
                    x += step;
                }
                let mut y = r.top + step;
                while y < r.bottom {
                    self.fill(&bx(r.left, y, r.w(), 1), c.soft);
                    y += step;
                }
            }
            crate::kit::Shape::Mac => {
                // lighter towards the top, in four quiet steps
                for i in 0..4 {
                    let lift = crate::kit::Tint { rgb: 0xFFFFFF, a: (3 - i) as f32 * if t.dark { 0.015 } else { 0.12 } };
                    self.fill(&rect(r.left, r.top + r.h() * i / 4, r.right, r.top + r.h() * (i + 1) / 4), 0xFF000000 | lift.over(t.title.rgb));
                }
            }
            crate::kit::Shape::Aero => {
                // the glass bar of Windows 7: light on its upper half, and two slanted streaks across it
                self.gloss(r, if t.dark { (0.36, 0.1) } else { (0.66, 0.2) });
                let slant = r.h() / 2;
                for (x, wide) in [(r.w() * 5 / 12, r.w() / 9), (r.w() * 7 / 12, r.w() / 28)] {
                    for i in 0..r.h() {
                        let at = r.left + x + slant - slant * i / r.h().max(1);
                        self.fill(&bx(at, r.top + i, wide, 1), if t.dark { 0x18FFFFFF } else { 0x38FFFFFF });
                    }
                }
            }
            _ => {}
        }
    }

    /// The part of a window that is read, below its top: a solid page where the style has one.
    pub fn page(&self, r: &Rect, scale: f32) {
        let c = colours();
        if c.page == 0 {
            return;
        }
        if crate::style::look().gloss > 0.0 {
            // set into the frame of glass
            let rim = (6.0 * scale).round() as i32;
            let at = rect(r.left + rim, r.top, r.right - rim, r.bottom - rim);
            self.frame(&at.grow(2), if crate::style::look().dark { 0x58FFFFFF } else { 0xB0FFFFFF }, 1); // the cut edge of the glass
            self.frame(&at.grow(1), 0xFF000000 | crate::style::look().panel_line.rgb, 1);
            self.fill(&at, c.page);
        } else {
            self.fill(r, c.page);
        }
    }

    /// Everything drawn from here to `unmask` keeps to `r` with round corners.
    pub fn mask(&self, r: &Rect, round: f32) {
        unsafe {
            let shape = D2D1_ROUNDED_RECT { rect: rect_f(r), radiusX: round, radiusY: round };
            let mask = d2d().CreateRoundedRectangleGeometry(&shape).ok().and_then(|g| windows::core::Interface::cast(&g).ok());
            let mut layer = D2D1_LAYER_PARAMETERS {
                contentBounds: rect_f(r),
                geometricMask: std::mem::ManuallyDrop::new(mask),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows_numerics::Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.target().PushLayer(&layer, None);
            std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
        }
    }

    pub fn unmask(&self) {
        unsafe { self.target().PopLayer() };
    }

    /// A picture on what the mouse is on: a little larger, as far as it is lit.
    pub fn draw_lit(&self, icon: Icon, b: &Rect, size: f32, colour: Argb, lit: f32) {
        self.draw(icon, b, if crate::anim::sliding() { size * (1.0 + 0.12 * lit) } else { size }, colour);
    }

    pub fn draw(&self, icon: Icon, b: &Rect, size: f32, colour: Argb) {
        self.draw_stroked(icon, b, size, colour, match crate::style::shape().icons { crate::kit::Icons::Line(quarters) => quarters as f32 / 4.0, crate::kit::Icons::Words => 1.5, _ => 1.75 });
    }

    pub fn draw_stroked(&self, icon: Icon, b: &Rect, size: f32, colour: Argb, stroke: f32) {
        let f = FACTORIES.get();
        let filled = matches!(icon, Icon::Blur | Icon::RecordDot | Icon::StopSquare);
        if f.icons[icon as usize].is_none() {
            f.icons[icon as usize] = parse_path(ICON_PATHS[icon as usize], filled);
        }
        let Some(path) = &f.icons[icon as usize] else { return };
        let rt = self.target();
        unsafe {
            let old = place(rt, size / 24.0, (b.left as f32 + (b.w() as f32 - size) / 2.0).round(), (b.top as f32 + (b.h() as f32 - size) / 2.0).round());
            if filled {
                rt.FillGeometry(path, self.brush(colour), None);
            } else {
                rt.DrawGeometry(path, self.brush(colour), stroke, &round_stroke());
            }
            rt.SetTransform(&old);
        }
    }

    /// An icon turned by so many degrees about its middle.
    pub fn draw_turned(&self, icon: Icon, b: &Rect, size: f32, colour: Argb, degrees: f32) {
        let (x, y) = ((b.left + b.right) as f32 / 2.0, (b.top + b.bottom) as f32 / 2.0);
        let (sin, cos) = degrees.to_radians().sin_cos();
        let turn = Matrix3x2 { m11: cos, m12: sin, m21: -sin, m22: cos, m31: x - x * cos + y * sin, m32: y - x * sin - y * cos };
        unsafe {
            let mut old = Matrix3x2::default();
            self.target().GetTransform(&mut old);
            self.target().SetTransform(&(turn * old));
            self.draw(icon, b, size, colour);
            self.target().SetTransform(&old);
        }
    }

    /// SNIPT in heavy wide strokes to sit beside KASHKOOL. The I is a cut line, the way the site plays with its O.
    /// The name, with the cut line in Snipt's own colour: the pink of its icon, in every style.
    pub fn wordmark(&self, x: f32, y: f32, height: f32, ink: Argb) {
        let f = FACTORIES.get();
        if f.wordmark.is_none() {
            let letters = parse_path("M28 5H10.5A5.5 5.5 0 0 0 10.5 16H20.5A5.5 5.5 0 0 1 20.5 27H3M39 32V0M64 32V0M94 32V5H110A6.5 6.5 0 0 1 110 18H94M124 5H152M138 5V32", false);
            let slope = parse_path("M34 0H46.5L69 32H56.5Z", true); // of the N, from corner to corner
            let cut = parse_path("M79 0V32", false);
            let props = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_FLAT, endCap: D2D1_CAP_STYLE_FLAT, dashCap: D2D1_CAP_STYLE_FLAT, lineJoin: D2D1_LINE_JOIN_MITER, miterLimit: 10.0, dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: 0.0 };
            let dashes = unsafe { d2d().CreateStrokeStyle(&props, Some(&[0.7, 0.55])).ok() };
            if let (Some(letters), Some(slope), Some(cut), Some(dashes)) = (letters, slope, cut, dashes) {
                f.wordmark = Some((letters, slope, cut, dashes));
            }
        }
        let Some((letters, slope, cut, dashes)) = &f.wordmark else { return };
        let rt = self.target();
        unsafe {
            let old = place(rt, height / 32.0, x, y);
            rt.DrawGeometry(letters, self.brush(ink), 10.0, None);
            rt.FillGeometry(slope, self.brush(ink), None);
            rt.DrawGeometry(cut, self.brush(OWN), 10.0, dashes);
            rt.SetTransform(&old);
        }
    }
}

/// Reads the part of SVG path syntax the icons use: M L H V A Z, absolute and relative.
fn parse_path(text: &str, filled: bool) -> Option<ID2D1PathGeometry> {
    let s = text.as_bytes();
    let mut i = 0;
    unsafe {
        let path = d2d().CreatePathGeometry().ok()?;
        let sink = path.Open().ok()?;
        let (mut x, mut y, mut sx, mut sy) = (0f32, 0f32, 0f32, 0f32);
        let mut open = false;
        let mut command = 0u8;
        fn number(s: &[u8], i: &mut usize) -> f32 {
            while *i < s.len() && (s[*i] == b' ' || s[*i] == b',') {
                *i += 1;
            }
            let start = *i;
            if *i < s.len() && (s[*i] == b'-' || s[*i] == b'+') {
                *i += 1;
            }
            let mut dot = false;
            while *i < s.len() && (s[*i].is_ascii_digit() || (s[*i] == b'.' && !dot)) {
                dot |= s[*i] == b'.';
                *i += 1;
            }
            std::str::from_utf8(&s[start..*i]).ok().and_then(|t| t.parse().ok()).unwrap_or(0.0)
        }
        while i < s.len() {
            while i < s.len() && (s[i] == b' ' || s[i] == b',') {
                i += 1;
            }
            if i >= s.len() {
                break;
            }
            if s[i].is_ascii_alphabetic() {
                command = s[i];
                i += 1;
            }
            let relative = command.is_ascii_lowercase();
            let (ox, oy) = if relative { (x, y) } else { (0.0, 0.0) };
            match command.to_ascii_uppercase() {
                b'M' => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    x = ox + number(s, &mut i);
                    y = oy + number(s, &mut i);
                    sx = x;
                    sy = y;
                    sink.BeginFigure(v2(x, y), if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                    open = true;
                    command = if relative { b'l' } else { b'L' };
                }
                b'L' => {
                    x = ox + number(s, &mut i);
                    y = oy + number(s, &mut i);
                    sink.AddLine(v2(x, y));
                }
                b'H' => {
                    x = ox + number(s, &mut i);
                    sink.AddLine(v2(x, y));
                }
                b'V' => {
                    y = oy + number(s, &mut i);
                    sink.AddLine(v2(x, y));
                }
                b'A' => {
                    let (rx, ry, turn) = (number(s, &mut i), number(s, &mut i), number(s, &mut i));
                    let (large, sweep) = (number(s, &mut i) != 0.0, number(s, &mut i) != 0.0);
                    x = ox + number(s, &mut i);
                    y = oy + number(s, &mut i);
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: v2(x, y),
                        size: D2D_SIZE_F { width: rx, height: ry },
                        rotationAngle: turn,
                        sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                        arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                    });
                }
                b'Z' => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    }
                    open = false;
                    x = sx;
                    y = sy;
                }
                _ => i += 1,
            }
        }
        if open {
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        sink.Close().ok()?;
        Some(path)
    }
}

pub fn round_stroke() -> ID2D1StrokeStyle {
    let f = FACTORIES.get();
    if f.round.is_none() {
        let props = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 };
        f.round = unsafe { d2d().CreateStrokeStyle(&props, None).ok() };
    }
    f.round.clone().expect("a stroke style")
}

/// Scales and moves what is drawn next, on top of how things are placed already. Hands back how that was.
unsafe fn place(rt: &ID2D1RenderTarget, scale: f32, x: f32, y: f32) -> Matrix3x2 {
    unsafe {
        let mut old = Matrix3x2::default();
        rt.GetTransform(&mut old);
        let m = Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y };
        rt.SetTransform(&(m * old));
        old
    }
}

/// Everything drawn `scale` times its size, with the point x, y staying where it is.
pub fn scaling_about(scale: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x * (1.0 - scale), m32: y * (1.0 - scale) }
}

pub fn translation(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: x, m32: y }
}

// ---------------------------------------------------------------- palette, copied from the site's stylesheet

pub struct Palette {
    /// A window's own solid colour, where there is no glass.
    pub ground: Argb,
    /// The part of a window that is read, where it has a colour of its own; and the film under a row (Clear). 0: none.
    pub page: Argb,
    pub film: Argb,
    /// A band of the house style. 0 in the others.
    pub bg: Argb,
    /// A button or tile that is not lit.
    pub panel: Argb,
    pub raise: Argb,
    pub soft: Argb,
    pub ink: Argb,
    pub muted: Argb,
    pub accent: Argb,
    pub accent_ink: Argb,
    /// The thin line that keeps a filled button from vanishing, and the colour as words and icons wear it.
    pub accent_edge: Argb,
    pub accent_text: Argb,
    /// The line around a button, and the one between bands. 0: this style has none.
    pub line: Argb,
    pub rule: Argb,
    /// What a row or a tile fades from as the pointer comes over it: nothing, on glass.
    pub clear: Argb,
    /// A band that stands out, such as "Quit", and the words on it.
    pub strong: Argb,
    pub on_strong: Argb,
}

#[derive(Clone, Copy)]
pub struct Tint {
    line: Argb,
    fill: Argb,
    dark_line: Argb,
    dark_fill: Argb,
}
impl Tint {
    /// The strong colour, the same in light and dark: a ground for white signs.
    pub fn full(&self) -> Argb {
        self.line
    }
    pub fn line(&self) -> Argb {
        if settings().dark { self.dark_line } else { self.line }
    }
    pub fn fill(&self) -> Argb {
        if settings().dark { self.dark_fill } else { self.fill }
    }
}
const fn tint(line: Argb, fill: Argb, dark_line: Argb, dark_fill: Argb) -> Tint {
    Tint { line, fill, dark_line, dark_fill }
}
pub const BLUE: Tint = tint(0xFF2F6FED, 0xFFDCE8FF, 0xFF86ABF5, 0xFF223251);
pub const VIOLET: Tint = tint(0xFF7C4DDB, 0xFFE9DFFB, 0xFFB398EA, 0xFF36294C);
pub const PINK: Tint = tint(0xFFD92D5A, 0xFFFBDDE5, 0xFFE9859F, 0xFF4F202B);
pub const TEAL: Tint = tint(0xFF0E9384, 0xFFD5F2EE, 0xFF73C0B8, 0xFF1A3B36);
pub const AMBER: Tint = tint(0xFFC46A06, 0xFFFCEBCF, 0xFFDDA96F, 0xFF493015);
pub const CYAN: Tint = tint(0xFF0B87A8, 0xFFD6EFF6, 0xFF71B9CD, 0xFF19383F);
pub const GREEN: Tint = tint(0xFF2E9E5B, 0xFFDDF3E4, 0xFF86C7A0, 0xFF223E2B);
pub const SLATE: Tint = tint(0xFF5B6472, 0xFFE9ECF1, 0xFFA0A5AD, 0xFF2E2F31);
pub const ORANGE: Tint = tint(0xFFD9532B, 0xFFFBE3D9, 0xFFE99B84, 0xFF4F2A1E);

pub const INK: Argb = 0xFF0D0D0D;
pub const PAPER: Argb = 0xFFE6E6E1;
/// For drawing, the same in both themes.
pub const ORANGE_INK: Argb = 0xFFD97757;

/// The colours of the style that is chosen (`style.rs`), under the names Snipt draws with.
fn palette(glass: bool) -> &'static Palette {
    static MADE: crate::base::Ui<Vec<((String, Option<u32>, bool, bool), &'static Palette)>> = crate::base::Ui::new(Vec::new());
    let t = crate::style::look();
    let glass = glass && t.glass;
    let key = (crate::style::own().look.clone(), crate::style::own().colour, t.dark, glass);
    if let Some((_, made)) = MADE.get().iter().find(|m| m.0 == key) {
        return made;
    }
    use crate::kit::{Shape, Tint};
    let solid = |c: u32| 0xFF000000 | c;
    // On glass the colours stay see-through, laid over what shows; without it each is one flat colour.
    let on = |c: Tint| if glass { ((c.a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | c.rgb } else { solid(c.over(t.under())) };
    let ink = |dark: f32, light: f32| Tint { rgb: if t.dark { 0xFFFFFF } else { 0 }, a: if t.dark { dark } else { light } };
    const NOTHING: Argb = 0;
    let raise = on(match t.shape {
        Shape::Windows => ink(0.12, 0.08),
        Shape::Mac => ink(0.18, 0.12),
        Shape::Liquid | Shape::Frosted => t.selected,
        Shape::Clear => t.press,
        Shape::Aero | Shape::Linux | Shape::Kashkool => t.hover,
    });
    let boxed = matches!(t.shape, Shape::Windows | Shape::Aero | Shape::Linux | Shape::Kashkool);
    let made = Palette {
        ground: solid(t.sheet),
        page: if t.page.a > 0.0 && t.shape != Shape::Kashkool { ((t.page.a * 255.0).round() as u32) << 24 | t.page.rgb } else { NOTHING },
        film: if t.film.a > 0.0 { on(t.film) } else { NOTHING },
        bg: if t.shape == Shape::Kashkool { solid(t.base) } else { NOTHING },
        panel: if t.card.a > 0.0 { on(t.card) } else { NOTHING },
        raise,
        soft: match t.shape {
            Shape::Kashkool => on(t.grid),
            Shape::Clear => NOTHING,
            _ => on(t.line),
        },
        ink: on(t.text),
        muted: on(t.dim),
        accent: solid(t.accent),
        accent_ink: solid(t.on_accent),
        accent_edge: solid(t.accent_edge),
        accent_text: solid(t.accent_text),
        line: if boxed { on(t.field_line) } else { NOTHING },
        rule: match t.shape {
            Shape::Kashkool | Shape::Linux | Shape::Windows | Shape::Mac => on(t.line),
            _ => NOTHING,
        },
        clear: raise & 0xFFFFFF,
        strong: if t.shape == Shape::Kashkool { on(t.text) } else if t.card.a > 0.0 { on(t.card) } else { NOTHING },
        on_strong: if t.shape == Shape::Kashkool { solid(t.base) } else { on(t.text) },
    };
    let made: &'static Palette = Box::leak(Box::new(made));
    if MADE.get().len() > 24 {
        MADE.get().remove(0); // a colour is being pulled over the wheel: the old ones are not asked for again
    }
    MADE.get().push((key, made));
    made
}

pub fn colours() -> &'static Palette {
    palette(true)
}

/// The colours without glass, for what must not be seen through: the bar that sits on a screen being filmed.
pub fn solid_colours() -> &'static Palette {
    palette(false)
}

/// A flat colour to write on, where glass would be too little: the style's ground.
pub fn plate() -> Argb {
    solid_colours().ground
}

/// Dark for a light colour and light for a dark one: what words on it should be written in.
pub fn opposite(c: Argb) -> Argb {
    if luminance(c) > 0.5 { 0xFF070707 } else { 0xFFF2F2EE }
}

/// Snipt's own colour, as in its icon.
pub const OWN: Argb = 0xFFEE4F97;

/// The colour of the style.
pub fn accent() -> Argb {
    colours().accent
}

/// The same on near-black, where Snipt writes sizes and key names: some styles have a dark colour that would not show there.
pub fn accent_on_ink() -> Argb {
    if crate::kit::contrast(accent() & 0xFFFFFF, INK & 0xFFFFFF) >= 4.5 { accent() } else { PAPER }
}

/// Paints a window from its surface, the way every Snipt window answers WM_PAINT.
pub fn paint(hwnd: HWND, back: &Surface) {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut paint);
        back.present(dc, &Rect::of(paint.rcPaint));
        _ = EndPaint(hwnd, &paint);
    }
}
