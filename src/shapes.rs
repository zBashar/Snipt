//! Markup: arrows, boxes, labels, steps and blur. The same code draws on screen and into the final image.
use crate::base::*;
use crate::surface::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tool {
    #[default]
    Select,
    Arrow,
    Line,
    Rectangle,
    Ellipse,
    Pen,
    Highlighter,
    Text,
    Number,
    Blur,
}
pub const TOOLS: [Tool; 10] = [Tool::Select, Tool::Arrow, Tool::Line, Tool::Rectangle, Tool::Ellipse, Tool::Pen, Tool::Highlighter, Tool::Text, Tool::Number, Tool::Blur];

#[derive(Clone, PartialEq, Debug)]
pub struct Shape {
    pub kind: Tool,
    pub colour: Argb,
    pub size: f32,
    pub number: i32,
    pub points: Vec<Pt>,
    /// As Windows keeps text, so the caret can count in it.
    pub text: Vec<u16>,
    /// Text wraps here: how far it may run from where it was clicked.
    pub room_right: f32,
    pub room_left: f32,
    /// And how far the box may reach over and under that point.
    pub room_up: f32,
    pub room_down: f32,
}
impl Default for Shape {
    fn default() -> Shape {
        Shape { kind: Tool::Select, colour: ORANGE_INK, size: 1.0, number: 0, points: Vec::new(), text: Vec::new(), room_right: 0.0, room_left: 0.0, room_up: 0.0, room_down: 0.0 }
    }
}

fn around(points: &[Pt], pad: f32) -> Rect {
    let (mut l, mut t, mut r, mut b) = (1e9f32, 1e9f32, -1e9f32, -1e9f32);
    for p in points {
        l = l.min(p.x);
        t = t.min(p.y);
        r = r.max(p.x);
        b = b.max(p.y);
    }
    rect((l - pad).floor() as i32, (t - pad).floor() as i32, (r + pad).ceil() as i32, (b + pad).ceil() as i32)
}

fn two_point(kind: Tool) -> bool {
    matches!(kind, Tool::Arrow | Tool::Line | Tool::Rectangle | Tool::Ellipse | Tool::Blur)
}

pub fn ink_on(fill: Argb) -> Argb {
    if luminance(fill) > 0.2 { INK } else { 0xFFFFFFFF }
}

// ---------------------------------------------------------------- text labels

pub fn label_layout(s: &Shape) -> Option<IDWriteTextLayout> {
    let layout = layout_wide(if s.text.is_empty() { &[b' ' as u16] } else { &s.text }, s.size, Face::Ui, 10000.0, false)?;
    let m = metrics(&layout);
    let mut wanted = m.widthIncludingTrailingWhitespace.ceil() + 1.0;
    let room = (if reads_right_to_left_wide(&s.text) { s.room_left } else { s.room_right }) - 2.0 * (s.size * 0.4).round();
    unsafe {
        if s.room_right > 0.0 && wanted > room.max(s.size * 6.0) {
            wanted = room.max(s.size * 6.0);
            _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
        }
        _ = layout.SetMaxWidth(wanted);
    }
    Some(layout)
}

/// The point the user clicked is where the text starts: its left edge, or its right edge for Arabic. A box that would reach out
/// of the picture is moved into it.
pub fn label_box(s: &Shape) -> Rect {
    let m = label_layout(s).map(|l| metrics(&l)).unwrap_or_default();
    let (pad_x, pad_y) = ((s.size * 0.4).round(), (s.size * 0.12).round());
    let (width, height) = (m.layoutWidth + 2.0 * pad_x, m.height + 2.0 * pad_y);
    let at = s.points[0];
    let mut left = if reads_right_to_left_wide(&s.text) { at.x - width } else { at.x };
    let mut top = at.y - s.size * 0.7 - pad_y;
    if s.room_right > 0.0 {
        left = left.min(at.x + s.room_right - width).max(at.x - s.room_left);
        top = top.min(at.y + s.room_down - height).max(at.y - s.room_up);
    }
    rect(left.round() as i32, top.round() as i32, (left + width).round() as i32, (top + height).round() as i32)
}

pub fn label_origin(s: &Shape) -> Pt {
    let b = label_box(s);
    pt(b.left as f32 + (s.size * 0.4).round(), b.top as f32 + (s.size * 0.12).round())
}

/// The lines of a text as it is written: where each starts and ends, and its middle, from the top.
fn label_lines(layout: &IDWriteTextLayout) -> Vec<(usize, usize, f32)> {
    let mut count = 0;
    unsafe { _ = layout.GetLineMetrics(None, &mut count) };
    let mut lines = vec![DWRITE_LINE_METRICS::default(); count as usize];
    if unsafe { layout.GetLineMetrics(Some(&mut lines), &mut count) }.is_err() {
        return Vec::new();
    }
    let (mut at, mut top) = (0, 0.0);
    lines
        .iter()
        .map(|line| {
            let start = at;
            at += line.length as usize;
            top += line.height;
            // where the text wraps by itself, the end is before the space, or the caret would stand on the next line
            let end = at - if line.newlineLength > 0 { line.newlineLength } else if at < lines.iter().map(|l| l.length as usize).sum() { line.trailingWhitespaceLength } else { 0 } as usize;
            (start, end.max(start), top - line.height / 2.0)
        })
        .collect()
}

/// Where the caret stands after Home, End (`lines` 0) or Up and Down.
pub fn caret_to(s: &Shape, caret: usize, lines: i32, to_end: bool) -> usize {
    if s.text.is_empty() {
        return 0;
    }
    let Some(layout) = label_layout(s) else { return caret };
    let all = label_lines(&layout);
    let Some(now) = all.iter().rposition(|line| line.0 <= caret) else { return caret };
    if lines == 0 {
        return if to_end { all[now].1 } else { all[now].0 };
    }
    let Some(line) = usize::try_from(now as i32 + lines).ok().and_then(|to| all.get(to)) else {
        return if lines < 0 { 0 } else { s.text.len() };
    };
    let (mut x, mut y) = (0f32, 0f32);
    let mut m = DWRITE_HIT_TEST_METRICS::default();
    let (mut after, mut inside) = Default::default();
    unsafe {
        _ = layout.HitTestTextPosition(caret as u32, false, &mut x, &mut y, &mut m);
        if layout.HitTestPoint(x, line.2, &mut after, &mut inside, &mut m).is_err() {
            return caret;
        }
    }
    (m.textPosition as usize + if after.as_bool() { m.length as usize } else { 0 }).clamp(line.0, line.1)
}

// ---------------------------------------------------------------- drawing

fn v(p: Pt) -> Vector2 {
    v2(p.x, p.y)
}

/// Runs a smooth curve through the midpoints of what the hand drew.
fn freehand(p: &[Pt]) -> Option<ID2D1PathGeometry> {
    unsafe {
        let path = d2d().CreatePathGeometry().ok()?;
        let sink = path.Open().ok()?;
        sink.BeginFigure(v(p[0]), D2D1_FIGURE_BEGIN_HOLLOW);
        for i in 1..p.len().saturating_sub(1) {
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(p[i]), point2: v2((p[i].x + p[i + 1].x) / 2.0, (p[i].y + p[i + 1].y) / 2.0) });
        }
        sink.AddLine(v(p[p.len() - 1]));
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close().ok()?;
        Some(path)
    }
}

fn draw_arrow(rt: &ID2D1RenderTarget, s: &Shape, brush: &ID2D1SolidColorBrush) {
    let (a, b) = (s.points[0], s.points[1]);
    let (mut dx, mut dy) = (b.x - a.x, b.y - a.y);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1.0 {
        return;
    }
    dx /= length;
    dy /= length;
    let head = (s.size * 4.6).min(length * 0.6);
    let wing = head * 0.52;
    let neck = (s.size * 0.62).min(wing);
    let tail = neck * 0.45;
    let at = |along: f32, side: f32| v2(a.x + dx * along - dy * side, a.y + dy * along + dx * side);
    let outline = [at(length - head * 0.86, neck), at(length - head, wing), at(length, 0.0), at(length - head, -wing), at(length - head * 0.86, -neck), at(0.0, -tail)];
    unsafe {
        let Ok(path) = d2d().CreatePathGeometry() else { return };
        let Ok(sink) = path.Open() else { return };
        sink.BeginFigure(at(0.0, tail), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&outline);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        _ = sink.Close();
        rt.FillGeometry(&path, brush, None);
    }
}

fn bitmap(rt: &ID2D1RenderTarget, pixels: &[Argb], w: i32, h: i32) -> Option<ID2D1Bitmap> {
    let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
    unsafe { rt.CreateBitmap(D2D_SIZE_U { width: w as u32, height: h as u32 }, Some(pixels.as_ptr() as *const _), w as u32 * 4, &props).ok() }
}

/// Ink soaks into paper: the highlighter multiplies with what is underneath, so black text stays black.
fn draw_highlighter(rt: &ID2D1RenderTarget, s: &Shape, source: &Image) {
    let area = shape_bounds(s).clip(&bx(0, 0, source.w, source.h));
    if area.empty() {
        return;
    }
    let soften = |c: u32| 255 - (255 - c) * 3 / 5; // softened, like a real marker
    let (r, g, b) = (soften((s.colour >> 16) & 255), soften((s.colour >> 8) & 255), soften(s.colour & 255));
    let mut tinted = Vec::with_capacity(area.w() as usize * area.h() as usize);
    for y in 0..area.h() {
        for &p in &source.row(area.top + y)[area.left as usize..area.right as usize] {
            tinted.push(0xFF000000 | (((p >> 16) & 255) * r / 255) << 16 | (((p >> 8) & 255) * g / 255) << 8 | ((p & 255) * b / 255));
        }
    }
    unsafe {
        let Some(bitmap) = bitmap(rt, &tinted, area.w(), area.h()) else { return };
        let Ok(brush) = rt.CreateBitmapBrush(&bitmap, None, None) else { return };
        brush.SetTransform(&translation(area.left as f32, area.top as f32));
        if let Some(path) = freehand(&s.points) {
            rt.DrawGeometry(&path, &brush, s.size, &round_stroke());
        }
    }
}

/// Averages big blocks, then nudges each one by a random amount. Plain pixelation can be undone by matching the
/// averages against candidate text; the noise takes away the exact values that attack needs.
fn draw_blur(rt: &ID2D1RenderTarget, s: &Shape, source: &Image) {
    let area = shape_bounds(s).clip(&bx(0, 0, source.w, source.h));
    if area.empty() {
        return;
    }
    let block = 4.max(s.size as i32);
    let (columns, rows) = ((area.w() + block - 1) / block, (area.h() + block - 1) / block);
    let mut mosaic = Vec::with_capacity(columns as usize * rows as usize);
    for row in 0..rows {
        for column in 0..columns {
            let cell = bx(area.left + column * block, area.top + row * block, block, block).clip(&area);
            let (mut r, mut g, mut b) = (0i32, 0i32, 0i32);
            let n = cell.w() * cell.h();
            for y in cell.top..cell.bottom {
                for &p in &source.row(y)[cell.left as usize..cell.right as usize] {
                    r += ((p >> 16) & 255) as i32;
                    g += ((p >> 8) & 255) as i32;
                    b += (p & 255) as i32;
                }
            }
            let mut seed = (cell.left.wrapping_mul(73856093) ^ cell.top.wrapping_mul(19349663) ^ s.number) as u32;
            seed = (seed ^ (seed >> 13)).wrapping_mul(1274126177);
            let nudge = ((seed >> 16) % 37) as i32 - 18;
            let level = |sum: i32| (sum / n.max(1) + nudge).clamp(0, 255) as Argb;
            mosaic.push(0xFF000000 | level(r) << 16 | level(g) << 8 | level(b));
        }
    }
    unsafe {
        let Some(bitmap) = bitmap(rt, &mosaic, columns, rows) else { return };
        rt.PushAxisAlignedClip(&rect_f(&area), D2D1_ANTIALIAS_MODE_ALIASED);
        let to = D2D_RECT_F { left: area.left as f32, top: area.top as f32, right: (area.left + columns * block) as f32, bottom: (area.top + rows * block) as f32 };
        rt.DrawBitmap(&bitmap, Some(&to), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None);
        rt.PopAxisAlignedClip();
    }
}

pub fn draw_shape(rt: &ID2D1RenderTarget, s: &Shape, source: &Image) {
    if s.points.is_empty() || (two_point(s.kind) && s.points.len() < 2) {
        return;
    }
    if s.kind == Tool::Highlighter {
        return draw_highlighter(rt, s, source);
    }
    if s.kind == Tool::Blur {
        return draw_blur(rt, s, source);
    }
    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&to_d2d(s.colour), None) else { return };
        let (a, b) = (s.points[0], s.points[s.points.len() - 1]);
        match s.kind {
            Tool::Arrow => draw_arrow(rt, s, &brush),
            Tool::Line => rt.DrawLine(v(a), v(b), &brush, s.size, &round_stroke()),
            Tool::Rectangle => rt.DrawRectangle(&D2D_RECT_F { left: a.x.min(b.x), top: a.y.min(b.y), right: a.x.max(b.x), bottom: a.y.max(b.y) }, &brush, s.size, None),
            Tool::Ellipse => rt.DrawEllipse(&D2D1_ELLIPSE { point: v2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), radiusX: (a.x - b.x).abs() / 2.0, radiusY: (a.y - b.y).abs() / 2.0 }, &brush, s.size, None),
            Tool::Pen => {
                if let Some(path) = freehand(&s.points) {
                    rt.DrawGeometry(&path, &brush, s.size, &round_stroke());
                }
            }
            Tool::Text => {
                rt.FillRectangle(&rect_f(&label_box(s)), &brush);
                let origin = label_origin(s);
                brush.SetColor(&to_d2d(ink_on(s.colour)));
                if let Some(layout) = label_layout(s) {
                    rt.DrawTextLayout(v(origin), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                }
            }
            Tool::Number => {
                let b = shape_bounds(s);
                rt.FillRectangle(&rect_f(&b), &brush);
                brush.SetColor(&to_d2d(ink_on(s.colour)));
                if let Some(layout) = layout(&s.number.to_string(), s.size * 1.05, Face::Ui, b.w() as f32, false) {
                    _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let m = metrics(&layout);
                    rt.DrawTextLayout(v2(b.left as f32, b.top as f32 + (b.h() as f32 - m.height) / 2.0), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- picking and moving

pub fn shape_bounds(s: &Shape) -> Rect {
    if s.points.is_empty() {
        return Rect::default();
    }
    match s.kind {
        Tool::Text => label_box(s),
        Tool::Number => {
            let half = (s.size * 0.9).round() as i32;
            let wide = if s.number > 99 { (half as f32 * 1.4) as i32 } else { half }; // room for a third digit
            bx(s.points[0].x.round() as i32 - wide, s.points[0].y.round() as i32 - half, wide * 2, half * 2)
        }
        Tool::Blur => around(&s.points, 0.0),
        Tool::Arrow => around(&s.points, s.size * 2.6 + 2.0),
        _ => around(&s.points, s.size / 2.0 + 2.0),
    }
}

fn distance_to_segment(p: Pt, a: Pt, b: Pt) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 { (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    let (ex, ey) = (p.x - a.x - t * dx, p.y - a.y - t * dy);
    (ex * ex + ey * ey).sqrt()
}

pub fn shape_hit(s: &Shape, p: Pt, slack: f32) -> bool {
    if !shape_bounds(s).grow(slack as i32).has(point(p.x as i32, p.y as i32)) {
        return false;
    }
    let reach = s.size / 2.0 + slack;
    match s.kind {
        Tool::Text | Tool::Number | Tool::Blur => true,
        Tool::Rectangle => {
            let (a, b) = (s.points[0], s.points[1]);
            let (c, d) = (pt(b.x, a.y), pt(a.x, b.y));
            distance_to_segment(p, a, c) <= reach || distance_to_segment(p, c, b) <= reach || distance_to_segment(p, b, d) <= reach || distance_to_segment(p, d, a) <= reach
        }
        Tool::Ellipse => {
            let (a, b) = (s.points[0], s.points[1]);
            let (rx, ry) = (1f32.max((a.x - b.x).abs() / 2.0), 1f32.max((a.y - b.y).abs() / 2.0));
            let (ux, uy) = ((p.x - (a.x + b.x) / 2.0) / rx, (p.y - (a.y + b.y) / 2.0) / ry);
            ((ux * ux + uy * uy).sqrt() - 1.0).abs() * rx.min(ry) <= reach
        }
        _ => s.points.windows(2).any(|w| distance_to_segment(p, w[0], w[1]) <= reach),
    }
}

pub fn shape_handles(s: &Shape) -> Vec<Pt> {
    if !two_point(s.kind) || s.points.len() < 2 {
        return Vec::new();
    }
    if s.kind == Tool::Arrow || s.kind == Tool::Line {
        return s.points.clone();
    }
    (0..4).map(|i| pt(s.points[i & 1].x, s.points[i >> 1].y)).collect()
}

pub fn move_handle(s: &mut Shape, handle: usize, to: Pt) {
    if s.kind == Tool::Arrow || s.kind == Tool::Line {
        s.points[handle] = to;
        return;
    }
    s.points[handle & 1].x = to.x;
    s.points[handle >> 1].y = to.y;
}

// ---------------------------------------------------------------- final image

pub fn flatten(source: &Image, area: Rect, shapes: &[Shape], corner_radius: f32, corners: i32) -> Option<Image> {
    let mut image = crop(source, area)?;
    if !shapes.is_empty() {
        let mut surface = Surface::default();
        if !surface.create(image.w, image.h) {
            return None;
        }
        surface.put(&image);
        surface.begin(None);
        unsafe { surface.target().SetTransform(&translation(-area.left as f32, -area.top as f32)) };
        for s in shapes {
            draw_shape(surface.target(), s, source);
        }
        surface.end();
        image = surface.to_image();
    }
    if corner_radius > 0.0 {
        round_corners(&mut image, corner_radius, corners);
    }
    Some(image)
}
