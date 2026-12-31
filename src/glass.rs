//! Glass: Snipt's windows show what lies behind them, far out of focus and under a tint, instead of a flat colour.
//!
//! Windows has no such thing for windows as small and short-lived as these, so Snipt makes it itself: it takes the
//! piece of screen behind the window, shrinks it, blurs it and lays the tint over it. That takes a few thousandths of
//! a second, and nothing runs while no window is open. Snipt's own windows never show up in pictures of the screen
//! (they ask Windows for that), which is what lets one be drawn over a picture of what it covers.
//! Only ever a ground for buttons and words: never part of what is captured.

use crate::base::*;
use crate::capture::{PRETEND_SCREEN, grab_plain};
use crate::lens::Behind;
use crate::settings::settings;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, GetWindowRgnBox, RGN_OR, SetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongW, IsIconic, IsWindowVisible, WS_EX_TRANSPARENT};
use windows::core::BOOL;

/// Set when Windows refused to keep a window out of pictures of the screen (before Windows 10 of 2020). Glass would
/// then show the window inside itself, so it stays off.
static REFUSED: AtomicBool = AtomicBool::new(false);

pub fn refused() {
    REFUSED.store(true, Relaxed);
}

/// May windows be seen through at all? Windows says so, and whether Snipt can keep itself out of its own pictures.
pub fn allowed() -> bool {
    settings().glass && !REFUSED.load(Relaxed)
}

/// Is glass in use: it may be, and the chosen style is one of glass.
pub fn on() -> bool {
    allowed() && crate::style::look().glass
}

/// Is it the style of liquid glass: one sheet that bends what is behind it at its edge (`lens.rs`).
pub fn liquid() -> bool {
    allowed() && crate::style::look().back == 8
}

/// The corners of a sheet that is a window of its own.
pub fn round(scale: f32) -> f32 {
    crate::style::look().panel_radius * scale
}

/// What a window lies over, kept to draw its glass from.
pub enum Ground {
    /// Blurred and tinted, ready to be laid under everything.
    Frost(Image),
    /// Liquid glass follows the outline of the window, so it is drawn for every size: the last one is kept.
    Liquid(Box<(Behind, Option<(Rect, bool, Image)>)>),
}

impl Ground {
    /// `covered`: another window lies there, not only the desktop.
    pub fn new(seen: &Image, scale: f32, covered: bool) -> Ground {
        if covered && crate::style::look().back == 5 {
            return Ground::Frost(veiled(seen));
        }
        if liquid() { Ground::Liquid(Box::new((Behind::new(seen.px.clone(), seen.w.max(0) as usize, seen.h.max(0) as usize, scale), None))) } else { Ground::Frost(frost(seen, scale)) }
    }

    /// Lays the glass under a window of `size` that begins at `from` in the picture.
    pub fn lay(&mut self, back: &crate::surface::Surface, from: Point, size: Size, scale: f32) {
        match self {
            Ground::Frost(image) => back.draw_image(image, &bx(-from.x, -from.y, image.w, image.h)),
            Ground::Liquid(kept) => {
                let (at, dark) = (bx(from.x, from.y, size.w, size.h), settings().dark);
                if kept.1.as_ref().is_none_or(|k| k.0 != at || k.1 != dark) {
                    kept.1 = Some((at, dark, sheet(&kept.0, at, round(scale), true)));
                }
                if let Some((_, _, image)) = &kept.1 {
                    back.draw_image(image, &bx(0, 0, image.w, image.h));
                }
            }
        }
    }

    /// Was it made for the style in use? A window may still be open when the style changes.
    pub fn fits(&self) -> bool {
        matches!(self, Ground::Liquid(_)) == liquid()
    }

    pub fn covers(&self, size: Size) -> bool {
        if !self.fits() {
            return false;
        }
        let (w, h) = match self {
            Ground::Frost(image) => (image.w, image.h),
            Ground::Liquid(kept) => (kept.0.w as i32, kept.0.h as i32),
        };
        w >= size.w && h >= size.h
    }
}

/// One sheet over the part `at` of what is behind.
fn sheet(behind: &Behind, at: Rect, round: f32, solid: bool) -> Image {
    let mut image = Image::new(at.w(), at.h());
    image.px = behind.sheet((at.left, at.top), (at.w().max(0) as usize, at.h().max(0) as usize), round, &crate::style::look(), solid);
    image
}

/// The sheets under groups of buttons that lie in the picture `shot`, with nothing outside their corners.
pub fn sheets(shot: &Image, groups: &[Rect], round: f32, scale: f32) -> Vec<Option<Image>> {
    let near = (crate::lens::BEND * scale).ceil() as i32 + 1;
    groups
        .iter()
        .map(|g| {
            let around = g.grow(near).clip(&bx(0, 0, shot.w, shot.h));
            let cut = crop(shot, around)?;
            let behind = Behind::new(cut.px.clone(), cut.w as usize, cut.h as usize, scale);
            Some(sheet(&behind, g.shift(-around.left, -around.top), round, false))
        })
        .collect()
}

/// The corners the windows were cut with last, so that another style cuts them anew.
fn same_corners(hwnd: HWND) -> bool {
    static LAST: Ui<Vec<(isize, u32)>> = Ui::new(Vec::new());
    let now = round(1.0).to_bits();
    let had = LAST.get().iter().position(|l| l.0 == hwnd.0 as isize);
    let was = had.map_or(0, |i| LAST.get().remove(i).1);
    LAST.get().push((hwnd.0 as isize, now));
    if LAST.get().len() > 16 {
        LAST.get().remove(0);
    }
    was == now
}

/// Gives the window the outline of the style, or takes it away again. Windows rounds small corners itself.
pub fn outline(hwnd: HWND, size: Size, scale: f32) {
    if hwnd.is_invalid() {
        return;
    }
    unsafe {
        let mut had = RECT::default();
        let cut_out = GetWindowRgnBox(hwnd, &mut had).0 != 0;
        if crate::style::look().panel_radius <= 8.0 {
            if cut_out {
                SetWindowRgn(hwnd, None, true);
            }
            return;
        }
        if cut_out && (had.right, had.bottom) == (size.w, size.h) && same_corners(hwnd) {
            return;
        }
        let all = CreateRectRgn(0, 0, 0, 0);
        let r = round(scale);
        let cut: Vec<usize> = if liquid() {
            crate::lens::cut(size.w.max(0) as usize, size.h.max(0) as usize, r)
        } else {
            let from_edge = |y: i32| (y.min(size.h - 1 - y) as f32 + 0.5).min(r);
            (0..size.h.max(0)).map(|y| (r - (r * r - (r - from_edge(y)).powi(2)).max(0.0).sqrt()).round() as usize).collect()
        };
        let mut y = 0;
        while y < cut.len() {
            // rows that are cut in as far as each other are one piece
            let many = cut[y..].iter().take_while(|c| **c == cut[y]).count();
            let piece = CreateRectRgn(cut[y] as i32, y as i32, size.w - cut[y] as i32, (y + many) as i32);
            CombineRgn(Some(all), Some(all), Some(piece), RGN_OR);
            _ = DeleteObject(piece.into());
            y += many;
        }
        SetWindowRgn(hwnd, Some(all), true); // the window owns it from here on
    }
}

/// How much smaller the picture is while it is blurred. Blurring is what costs time, and a blurred picture has no
/// detail to lose.
const SHRINK: i32 = 4;

/// What is on the screen in `area` right now, without Snipt's own windows.
pub fn seen(area: Rect) -> Option<ImageRef> {
    if area.empty() {
        return None;
    }
    if PRETEND_SCREEN.load(Relaxed) || testing() {
        return Some(ImageRef::new(pretend(area)));
    }
    grab_plain(area).map(ImageRef::new)
}

/// Does anything lie between this part of the screen and the desktop? Windows, and also cards that lie on the desktop:
/// whatever has words of its own. What no press ever meets (shadows, veils) does not count. Only Clear asks. As in Typt.
pub fn covered(part: &Rect) -> bool {
    struct Look {
        part: Rect,
        found: bool,
    }
    unsafe extern "system" fn each(window: HWND, to: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(to.0 as *mut Look);
            let mut class = [0u16; 32];
            let length = GetClassNameW(window, &mut class) as usize;
            let class = String::from_utf16_lossy(&class[..length]);
            if class == "Progman" {
                return false.into(); // the desktop itself: nothing is under it
            }
            if class == "WorkerW" || !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
                return true.into();
            }
            let mut cloaked = 0u32;
            _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            if cloaked != 0 || crate::widget::own_window(window) {
                return true.into();
            }
            let mut r = window_rect(window);
            // cut to a shape: only that is there
            let mut cut = RECT::default();
            if GetWindowRgnBox(window, &mut cut).0 != 0 {
                r = rect(r.left + cut.left, r.top + cut.top, r.left + cut.right, r.top + cut.bottom);
            }
            let both = r.clip(&look.part);
            look.found = both.w() > 10 && both.h() > 10; // a few pixels are the border that cannot be seen
            (!look.found).into()
        }
    }
    if crate::style::look().back != 5 {
        return false;
    }
    if PRETEND_SCREEN.load(Relaxed) || testing() {
        return matches!(PRETEND.load(Relaxed), 1 | 2 | 4); // the pages with words
    }
    let mut look = Look { part: *part, found: false };
    unsafe { _ = EnumWindows(Some(each), LPARAM(&mut look as *mut _ as isize)) }
    look.found
}

/// Clear over another window: a ground of its own, or the words behind would stand between and in its lines.
fn veiled(seen: &Image) -> Image {
    let ground = crate::style::look().under();
    let mut image = seen.clone();
    for p in &mut image.px {
        let part = |shift: u32| ((*p >> shift & 255) * 15 + (ground >> shift & 255) * 241) >> 8 << shift; // 94 of a hundred
        *p = 0xFF000000 | part(16) | part(8) | part(0);
    }
    image
}

/// The ground of a bar that lies on what was captured: there are words in it more often than not.
pub fn on_picture(seen: &Image, scale: f32) -> Image {
    if crate::style::look().back == 5 { veiled(seen) } else { frost(seen, scale) }
}

/// A number that changes when the picture does: enough to tell whether the glass has to be made again.
pub fn mark(seen: &Image, covered: bool) -> u64 {
    let look = crate::style::look();
    let mut sum = 0xcbf29ce484222325u64 ^ settings().dark as u64 ^ (covered as u64) << 1 ^ (look.back as u64) << 4 ^ (look.pane.rgb as u64) << 8 ^ (look.pane.a.to_bits() as u64) << 32 ^ (look.blur as u64) << 24 ^ (crate::style::shape().grain.to_bits() as u64) << 16;
    for p in seen.px.iter().step_by(7) {
        sum = (sum ^ *p as u64).wrapping_mul(0x100000001b3);
    }
    sum
}

/// The ground for a window that covers `area` of the screen.
pub fn behind(area: Rect, scale: f32) -> Option<Ground> {
    seen(area).map(|seen| Ground::new(&seen, scale, covered(&area)))
}

/// Which desktop the tests pretend to have: 0 soft patches of colour, 1 a dark page, 2 a white page, 3 a crowd of
/// bright tiles, 4 half white and half black.
pub static PRETEND: AtomicU32 = AtomicU32::new(0);

/// A page or tiles, to see what glass does to words and edges behind it.
fn pretend_page(kind: u32, x: i32, y: i32) -> u32 {
    if kind == 3 {
        let (column, row) = (x.div_euclid(62), y.div_euclid(62));
        let inside = x.rem_euclid(62) > 9 && y.rem_euclid(62) > 9;
        const TILES: [u32; 7] = [0xE5484D, 0xF5D90A, 0x30A46C, 0x0091FF, 0x8E4EC6, 0xFFFFFF, 0x11181C];
        return if inside { TILES[(column * 3 + row * 5).rem_euclid(7) as usize] } else { 0xFF802B };
    }
    let (paper, ink) = match kind {
        1 => (0x15171C, 0x9AA3B5),
        2 => (0xFFFFFF, 0x222222),
        _ => (if x < 1400 { 0xFFFFFF } else { 0 }, 0x888888),
    };
    // lines of something like words: upright strokes with gaps
    let (line, tall) = (y.div_euclid(22), y.rem_euclid(22));
    let stroke = x.div_euclid(2);
    let word = (stroke.div_euclid(3) * 7 + line * 13).rem_euclid(17);
    let on = (6..16).contains(&tall) && word > 2 && (stroke.rem_euclid(3) == 0 || (tall == 6 + word % 3 * 4) || tall == 15 && word % 2 == 0);
    if on { ink } else { paper }
}

/// A desktop for the tests, which have no screen to look at: soft patches of colour, the same every time.
fn pretend(area: Rect) -> Image {
    let kind = PRETEND.load(Relaxed);
    let mut image = Image::new(area.w(), area.h());
    for y in 0..area.h() {
        let fy = (area.top + y) as f32 / 900.0;
        for (x, p) in image.row_mut(y).iter_mut().enumerate() {
            if kind > 0 {
                *p = 0xFF000000 | pretend_page(kind, area.left + x as i32, area.top + y);
                continue;
            }
            let fx = (area.left + x as i32) as f32 / 1400.0;
            let wave = |a: f32, b: f32, c: f32| (((fx * a + fy * b + c).sin() * 0.5 + 0.5) * 200.0 + 30.0) as u32;
            *p = 0xFF000000 | wave(5.1, 2.3, 0.4) << 16 | wave(2.2, 4.7, 2.0) << 8 | wave(3.4, 1.9, 4.1);
        }
    }
    image
}

/// One pass of a blur along rows: every pixel becomes the average of those within `reach` of it.
fn blur_rows(from: &[[u16; 3]], to: &mut [[u16; 3]], w: usize, h: usize, reach: usize) {
    for y in 0..h {
        let row = &from[y * w..(y + 1) * w];
        let out = &mut to[y * w..(y + 1) * w];
        let mut sum = [0u32; 3];
        let at = |i: isize| row[i.clamp(0, w as isize - 1) as usize];
        for i in -(reach as isize)..=reach as isize {
            let p = at(i);
            for c in 0..3 {
                sum[c] += p[c] as u32;
            }
        }
        let span = (2 * reach + 1) as u32;
        for x in 0..w {
            out[x] = [(sum[0] / span) as u16, (sum[1] / span) as u16, (sum[2] / span) as u16];
            let (leaving, coming) = (at(x as isize - reach as isize), at(x as isize + reach as isize + 1));
            for c in 0..3 {
                sum[c] = sum[c] + coming[c] as u32 - leaving[c] as u32;
            }
        }
    }
}

fn turned(from: &[[u16; 3]], w: usize, h: usize) -> Vec<[u16; 3]> {
    let mut to = vec![[0u16; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            to[x * h + y] = from[y * w + x];
        }
    }
    to
}

/// Blurs a picture until only soft patches of colour are left, and lays the theme's tint over it.
pub fn frost(seen: &Image, scale: f32) -> Image {
    let look = crate::style::look();
    if look.back == 5 {
        return seen.clone(); // Clear: what is behind, as sharp as it is; the film lies under each row
    }
    let (w, h) = (seen.w.max(1) as usize, seen.h.max(1) as usize);
    let (sw, sh) = (w.div_ceil(SHRINK as usize).max(1), h.div_ceil(SHRINK as usize).max(1));
    // smaller: each small pixel is the average of a square of the picture
    let mut small = vec![[0u16; 3]; sw * sh];
    for sy in 0..sh {
        for sx in 0..sw {
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for y in (sy * SHRINK as usize..((sy + 1) * SHRINK as usize).min(h)).step_by(2) {
                let row = seen.row(y as i32);
                for x in (sx * SHRINK as usize..((sx + 1) * SHRINK as usize).min(w)).step_by(2) {
                    let p = row[x];
                    sum[0] += (p >> 16) & 255;
                    sum[1] += (p >> 8) & 255;
                    sum[2] += p & 255;
                    n += 1;
                }
            }
            let n = n.max(1);
            small[sy * sw + sx] = [(sum[0] / n) as u16, (sum[1] / n) as u16, (sum[2] / n) as u16];
        }
    }
    // three passes each way come close to the soft blur of a lens; about 48 pixels of the screen in all
    let reach = (look.blur.max(0) as usize).div_ceil(7);
    let mut other = vec![[0u16; 3]; sw * sh];
    for _ in 0..3 {
        blur_rows(&small, &mut other, sw, sh, reach.min(sw));
        std::mem::swap(&mut small, &mut other);
    }
    let mut side = turned(&small, sw, sh);
    let mut other = vec![[0u16; 3]; sw * sh];
    for _ in 0..3 {
        blur_rows(&side, &mut other, sh, sw, reach.min(sh));
        std::mem::swap(&mut side, &mut other);
    }
    let small = turned(&side, sh, sw);
    // the pane of the style: its colour, thin where the words read anyway and thicker where they would not
    let pane = [look.pane.rgb >> 16 & 255, look.pane.rgb >> 8 & 255, look.pane.rgb & 255];
    // the same question for every shade of grey behind, asked once
    let mut veils = [0u32; 17];
    for (i, veil) in veils.iter_mut().enumerate() {
        let grey = (i as u32 * 16).min(255);
        *veil = (look.veil(grey << 16 | grey << 8 | grey) * 256.0).round() as u32;
    }
    let tinted: Vec<[u32; 3]> = small
        .iter()
        .map(|p| {
            // a little more colour first, since the pane takes some away
            let grey = (p[0] as i32 * 77 + p[1] as i32 * 150 + p[2] as i32 * 29) >> 8;
            let (at, part) = ((grey / 16) as usize, (grey % 16) as u32);
            let strength = ((veils[at] * (16 - part) + veils[(at + 1).min(16)] * part) / 16).min(256);
            let mut out = [0u32; 3];
            for c in 0..3 {
                let vivid = (grey + (p[c] as i32 - grey) * 27 / 20).clamp(0, 255) as u32;
                out[c] = (vivid * (256 - strength) + pane[c] * strength) >> 8;
            }
            out
        })
        .collect();
    // and back to full size, smoothly
    let mut image = Image::new(w as i32, h as i32);
    let step = SHRINK as usize;
    let much = crate::style::shape().grain;
    let speck = scale.round().max(1.0) as u32;
    for y in 0..h {
        // the middle of a small pixel stands for the middle of its square
        let fy = ((y * 256 + 128) / step).saturating_sub(128);
        let (y0, ty) = ((fy >> 8).min(sh - 1), (fy & 255) as u32);
        let y1 = (y0 + 1).min(sh - 1);
        let out = image.row_mut(y as i32);
        for (x, o) in out.iter_mut().enumerate() {
            let fx = ((x * 256 + 128) / step).saturating_sub(128);
            let (x0, tx) = ((fx >> 8).min(sw - 1), (fx & 255) as u32);
            let x1 = (x0 + 1).min(sw - 1);
            let (a, b, c, d) = (tinted[y0 * sw + x0], tinted[y0 * sw + x1], tinted[y1 * sw + x0], tinted[y1 * sw + x1]);
            let mut p = 0xFF000000u32;
            let grain = if much > 0.0 { crate::kit::grain(x as u32 / speck, y as u32 / speck, much) } else { 0 };
            for ch in 0..3 {
                let top = a[ch] * (256 - tx) + b[ch] * tx;
                let bottom = c[ch] * (256 - tx) + d[ch] * tx;
                let v = (top * (256 - ty) + bottom * ty) >> 16;
                p |= ((v as i32 + grain).clamp(0, 255) as u32) << (16 - 8 * ch as u32);
            }
            *o = p;
        }
    }
    image
}
