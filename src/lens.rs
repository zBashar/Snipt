//! Liquid glass: the numbers and formulas of the style "Liquid", the same file in Dockt, Kept, Snipt and Typt.
//! Only Rust's own library and `kit.rs`, no Windows calls: `Behind::sheet` draws a sheet of glass into plain pixels, and a
//! program that draws with something else takes the numbers and `edge`, `bend`, `light`, `feather` from here.
//!
//! What it goes by: one sheet of glass and nothing of glass upon it; the edge does the work (what is behind bends
//! there, and a fine light runs along it) while the middle stays clear; a smoked tint, like sunglasses, so that
//! the same light words read over white and over black; corners that begin softly instead of a quarter of a circle.
//! All lengths are in pixels at 100 %: multiply them by the scale of the screen.
#![allow(dead_code)]

use crate::kit::{Tint, Tints, contrast};

/// How far in from the edge the glass bends what is behind it, and how far it moves it at the very edge.
/// `BEND` stays below `RIM` / 2: at that much one line of what is behind would be stretched over several pixels,
/// and words behind would show as bars along the edge.
pub const RIM: f32 = 20.;
pub const BEND: f32 = 7.;
/// How far the middle is blurred, each way: enough that words behind do not mix with ours, little enough that one
/// still sees what is there. `kit::BLUR` stays for the frosted styles.
pub const SOFT: f32 = 18.;
/// How far the bent edge is blurred: only so much that it reads as thick glass and not as letters.
pub const EDGE: f32 = 3.;
/// How much of that clearer picture the very edge shows; it goes over into the soft middle across the rim.
pub const CRISP: f32 = 0.9;
/// How much the colours behind are raised.
pub const VIVID: f32 = 1.0;
/// The fine light along the edge, one pixel wide: towards the light (from above, a little left), on the sides, and
/// the glint on the far side. For dark glass and for light.
pub const LIGHT: [[f32; 3]; 2] = [[0.80, 0.34, 0.52], [1.0, 0.62, 0.90]];
/// The glow just inside it, fading out over half the rim.
pub const GLOW: [f32; 2] = [0.12, 0.28];
/// Light glass on a white page would have no edge: a shade this strong on the outermost pixel.
pub const RING: [f32; 2] = [0., 0.16];
/// The smoke is a little thicker at the top and thins out downwards: how much more, and how much of the height it
/// takes. A bar that hangs from a black screen edge starts at 1 instead (`feather`).
pub const SMOKE: f32 = 0.14;
pub const FALL: f32 = 0.62;
pub const STEEP: f32 = 1.65;
/// Corners of something that lies `inset` within the panel: always concentric with it.
pub fn inner(outer: f32, inset: f32) -> f32 {
    (outer - inset).max(0.)
}

/// Words on glass: a step heavier than elsewhere, and thicker strokes for icons.
pub const WEIGHT: u16 = 600;
pub const STROKE: f32 = 2.;

/// Motion. A press shows at once, before it is let go: the piece lights up by `PRESS_LIGHT` and gives way.
pub const PRESS: (f32, f32) = (0.97, 0.09);
pub const PRESS_ICON: (f32, f32) = (0.96, 0.08);
pub const PRESS_LIGHT: f32 = 0.18;
pub const HOVER: f32 = 0.14;
/// A knob that is dragged grows longer by up to this much of its width; the value itself stops at once.
pub const STRETCH: f32 = 0.25;
/// Springs: how long one swing takes, in seconds, and how soon it calms down (1: no swing back).
pub const SETTLE: (f32, f32) = (0.28, 0.84);
/// One panel that turns into the next: the content goes, the glass changes shape, the new content comes.
pub const MORPH: (f32, f32) = (0.54, 0.80);
pub const MORPH_AWAY: f32 = 0.10;
pub const MORPH_START: f32 = 0.06;
pub const MORPH_BACK: f32 = 0.44;

/// Where a spring that starts at 0 and wants to be at 1 is after `t` seconds.
pub fn spring(t: f32, (swing, calm): (f32, f32)) -> f32 {
    if t <= 0. {
        return 0.;
    }
    let (w, z) = (std::f32::consts::TAU / swing, calm.min(0.999));
    let d = w * (1. - z * z).sqrt();
    1. - (-z * w * t).exp() * ((d * t).cos() + z * w / d * (d * t).sin())
}

/// How far a point is outside the shape (inside: less than 0), and which way is out there. The shape is `w` by `h`
/// around 0, and its corners look like ones of radius `r`, but begin early and softly: |x|^n + |y|^n = 1 with
/// n = 4. Where there is no room for that, n goes down as far as 2, and a pill ends in half circles.
pub fn edge(x: f32, y: f32, w: f32, h: f32, r: f32) -> (f32, f32, f32) {
    let (hw, hh) = (w / 2., h / 2.);
    let half = hw.min(hh);
    let r = r.clamp(0., half);
    let (sx, sy) = (if x < 0. { -1. } else { 1. }, if y < 0. { -1. } else { 1. });
    // the corner's box, as large as keeps the middle of the corner where the round one has it
    let deep = r * 0.292_893_2;
    let c = (deep / 0.159_103_6).min(half);
    let (qx, qy) = (x.abs() - hw + c, y.abs() - hh + c);
    if c < 0.01 || qx <= 0. || qy <= 0. {
        return if qx > qy { (qx - c, sx, 0.) } else { (qy - c, 0., sy) };
    }
    let n = if c < half { 4. } else { (-1. / (1. - deep / c).log2()).clamp(2., 4.) };
    let far = (qx.powf(n) + qy.powf(n)).powf(1. / n);
    let (gx, gy) = ((qx / far).powf(n - 1.), (qy / far).powf(n - 1.));
    let steep = (gx * gx + gy * gy).sqrt();
    ((far - c) / steep, sx * gx / steep, sy * gy / steep)
}

/// How far the picture behind is moved towards the middle at `deep` pixels in from the edge.
pub fn bend(deep: f32, scale: f32) -> f32 {
    let t = (1. - deep / (RIM * scale)).clamp(0., 1.);
    BEND * scale * t * t
}

/// How strong the light on the edge is where (`nx`, `ny`) points out of the shape.
pub fn light(nx: f32, ny: f32, dark: bool) -> f32 {
    let [near, side, far] = LIGHT[if dark { 0 } else { 1 }];
    let facing = -(0.42 * nx + 0.91 * ny);
    side + if facing > 0. { (near - side) * facing.powf(1.5) } else { (far - side) * (-facing).powf(3.) }
}

/// From `start` at the top down to `floor`: held for `hold` of the height, then falling over `fall` of it.
pub fn feather(at: f32, start: f32, floor: f32, hold: f32, fall: f32, steep: f32) -> f32 {
    let t = ((at - hold) / fall.max(0.001)).clamp(0., 1.);
    floor + (start - floor) * (1. - t * t * (3. - 2. * t)).powf(steep)
}

fn parts(p: u32) -> [f32; 3] {
    [(p >> 16 & 255) as f32, (p >> 8 & 255) as f32, (p & 255) as f32]
}

/// How much smoke lies over each brightness from 0 to 255, for the small words to read on it: the rule of
/// `Tints::veil`, but exact instead of in steps of 4 %, because steps show as rings around anything bright.
pub fn veils(t: &Tints) -> Vec<f32> {
    let reads = |behind: u32, much: f32| {
        let under = t.hover.over(Tint { rgb: t.pane.rgb, a: much }.over(behind));
        contrast(t.dim.over(under), under) >= 4.65
    };
    let exact = |v: u32| {
        let (behind, mut low, mut high) = (v * 0x010101, t.pane.a, 1.);
        if t.free || reads(behind, low) {
            return low;
        }
        for _ in 0..12 {
            let half = (low + high) / 2.;
            if reads(behind, half) { high = half } else { low = half }
        }
        high
    };
    let all: Vec<f32> = (0..=255).map(exact).collect();
    // colours come in whole steps, which leaves a little unevenness
    let near = |i: i32, reach: i32| (i - reach..=i + reach).map(|n| all[n.clamp(0, 255) as usize]).sum::<f32>() / (2 * reach + 1) as f32;
    (0..=256).map(|i: i32| near(i.min(255), 6).max(t.pane.a)).collect()
}

/// Blurs each way over `reach` pixels, twice, so that no edges of a box are left.
pub fn soften(px: &[u32], w: usize, h: usize, reach: usize) -> Vec<u32> {
    fn along(from: &[u32], to: &mut [u32], len: usize, lines: usize, reach: usize) {
        // turned on its side while it is blurred, so that both directions run along the memory
        let much = (2 * reach + 1) as u32;
        for line in 0..lines {
            let row = &from[line * len..(line + 1) * len];
            let part = |p: u32| [p >> 16 & 255, p >> 8 & 255, p & 255];
            let mut sum = [0u32; 3];
            for i in 0..=2 * reach {
                let p = part(row[i.saturating_sub(reach).min(len - 1)]);
                (0..3).for_each(|c| sum[c] += p[c]);
            }
            for i in 0..len {
                to[i * lines + line] = (sum[0] / much) << 16 | (sum[1] / much) << 8 | sum[2] / much;
                let (new, old) = (part(row[(i + reach + 1).min(len - 1)]), part(row[i.saturating_sub(reach)]));
                (0..3).for_each(|c| sum[c] = sum[c] + new[c] - old[c]);
            }
        }
    }
    let (mut a, mut b) = (px.to_vec(), vec![0; px.len()]);
    if reach > 0 && w > 0 && h > 0 {
        for _ in 0..2 {
            along(&a, &mut b, w, h, reach);
            along(&b, &mut a, h, w, reach);
        }
    }
    a
}

/// What lies behind the glass: the picture as it is, a little blurred for the edge and more for the middle, kept so that the glass can change its
/// shape or move over the same picture without blurring it again.
pub struct Behind {
    pub px: Vec<u32>,
    soft: Vec<u32>,
    edge: Vec<u32>,
    pub w: usize,
    pub h: usize,
    scale: f32,
}

impl Behind {
    /// `px` is `w` by `h` pixels of 0xRRGGBB.
    pub fn new(mut px: Vec<u32>, w: usize, h: usize, scale: f32) -> Behind {
        px.resize(w * h, 0);
        let soft = soften(&px, w, h, (SOFT * scale).round() as usize);
        let edge = soften(&px, w, h, (EDGE * scale).round() as usize);
        Behind { px, soft, edge, w, h, scale }
    }

    /// A sheet of glass over the part of the picture that begins at `left`, `top` and is `w` by `h` large. The
    /// corners look like radius `round`. `solid`: outside the shape comes the picture itself, so that the edge is
    /// smooth even in a window that can only be cut out in whole pixels; otherwise nothing, and the colours are
    /// multiplied with how much of the pixel the glass covers, as Windows wants them.
    pub fn sheet(&self, (left, top): (i32, i32), (w, h): (usize, usize), round: f32, t: &Tints, solid: bool) -> Vec<u32> {
        let mut out = vec![0; w * h];
        if out.is_empty() || self.px.is_empty() {
            return out;
        }
        let veils = veils(t);
        // large sheets are shared between a few cores: a window that unfolds draws one for every frame
        let hands = if w * h < 40_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(4) };
        let rows = h.div_ceil(hands);
        std::thread::scope(|all| {
            for (part, out) in out.chunks_mut(rows * w).enumerate() {
                let veils = &veils;
                let mut work = move || {
                    for (y, out) in out.chunks_mut(w).enumerate() {
                        self.row(out, (left, top), part * rows + y, h, round, t, veils, solid);
                    }
                };
                if hands == 1 { work() } else { _ = all.spawn(work) }
            }
        });
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&self, out: &mut [u32], (left, top): (i32, i32), y: usize, h: usize, round: f32, t: &Tints, veils: &[f32], solid: bool) {
        let (w, scale) = (out.len(), self.scale);
        let (fw, fh) = (w as f32, h as f32);
        let smoke = parts(t.pane.rgb);
        let rim = RIM * scale;
        let glow = GLOW[if t.dark { 0 } else { 1 }];
        let ring = RING[if t.dark { 0 } else { 1 }];
        let line = scale.max(1.);
        let (most_x, most_y) = (self.w as i32 - 1, self.h as i32 - 1);
        let py = y as f32 + 0.5 - fh / 2.;
        let row = (top + y as i32).clamp(0, most_y) as usize * self.w;
        let more = feather(y as f32 / fh, SMOKE, 0., 0., FALL, STEEP);
        let clear = rim.max(round * 1.85);
        let upright = y.min(h - 1 - y) as f32;
        for (x, out) in out.iter_mut().enumerate() {
            let at = row + (left + x as i32).clamp(0, most_x) as usize;
            let mut c = parts(self.soft[at]);
            let bright = (c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722).clamp(0., 255.);
            let low = veils[bright as usize];
            let mut veil = low + (veils[bright as usize + 1] - low) * bright.fract();
            // most of a sheet is its clear middle: nothing to work out there
            let inside = (x.min(w - 1 - x) as f32).min(upright);
            let (mut shine, mut lit, mut shade, mut cover) = (0., 0., 0., 1.);
            if inside <= clear {
                let (d, nx, ny) = edge(x as f32 + 0.5 - fw / 2., py, fw, fh, round);
                if d >= 0.5 {
                    *out = if solid { 0xFF000000 | self.px[at] } else { 0 };
                    continue;
                }
                cover = (0.5 - d).clamp(0., 1.);
                let deep = (-d).max(0.);
                if deep < rim {
                    let much = bend(deep, scale);
                    let near = 1. - deep / rim;
                    let (sx, sy) = ((left as f32 + x as f32 - nx * much).clamp(0., most_x as f32), (top as f32 + y as f32 - ny * much).clamp(0., most_y as f32));
                    let (bent, under) = (self.between(sx, sy), parts(self.soft[sy as usize * self.w + sx as usize]));
                    let crisp = CRISP * near * near * (3. - 2. * near);
                    c = [0, 1, 2].map(|i| under[i] + (bent[i] - under[i]) * crisp);
                    // no words stand on the bent edge: dark glass may be clearer there. Light glass over something dark
                    // would only get a darker band
                    if t.dark {
                        veil *= 1. - 0.3 * near;
                    }
                    // the fine line itself, soft on its inner side, and the glow within
                    if deep < rim * 0.5 {
                        shine = glow * (1. - deep / (rim * 0.5)).powi(2);
                    }
                    if deep < line + 1. {
                        lit = light(nx, ny, t.dark) * (line + 0.5 - deep).clamp(0., 1.);
                        shade = ring * (line - deep).clamp(0., 1.);
                    }
                }
            }
            let grey = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
            let veil = (veil + more).min(0.94);
            let was = if solid && cover < 1. { parts(self.px[at]) } else { [0.; 3] };
            let mut p = if solid { 0xFF } else { (cover * 255.).round() as u32 };
            for i in 0..3 {
                let v = (grey + (c[i] - grey) * VIVID).clamp(0., 255.);
                let v = v + (smoke[i] - v) * veil;
                let v = v + (255. - v) * shine;
                let v = (v + (255. - v) * lit) * (1. - shade);
                p = p << 8 | (was[i] + (v - was[i]) * cover + 0.5) as u32;
            }
            *out = p;
        }
    }

    /// The colour between four pixels of the picture for the edge.
    fn between(&self, x: f32, y: f32) -> [f32; 3] {
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (u, v) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| parts(self.edge[y * self.w + x]);
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        [0, 1, 2].map(|i| (a[i] * (1. - u) + b[i] * u) * (1. - v) + (c[i] * (1. - u) + d[i] * u) * v)
    }
}

/// One sheet over exactly the picture `behind`, solid outside its corners.
pub fn pane(behind: &[u32], w: usize, h: usize, round: f32, scale: f32, t: &Tints) -> Vec<u32> {
    Behind::new(behind.to_vec(), w, h, scale).sheet((0, 0), (w, h), round, t, true)
}

/// The rows of the shape for cutting a window out in whole pixels, a little larger than the glass so that its
/// smooth edge stays: how far each row is cut in from the left and from the right.
pub fn cut(w: usize, h: usize, round: f32) -> Vec<usize> {
    (0..h).map(|y| (0..w / 2).find(|&x| edge(x as f32 + 0.5 - w as f32 / 2., y as f32 + 0.5 - h as f32 / 2., w as f32, h as f32, round).0 < 0.5).unwrap_or(0)).collect()
}

/// The colour of a pane where only one flat colour can be laid over a blur Windows makes itself.
pub fn flat(t: &Tints) -> Tint {
    Tint { rgb: t.pane.rgb, a: t.veil(if t.dark { 0xFFFFFF } else { 0 }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::{Own, tints};

    fn liquid(dark: bool) -> Tints {
        tints(&Own { look: "Liquid Glass".into(), dark: Some(dark), ..Own::default() }, dark, (0x005FB8, 0x60CDFF), true)
    }

    #[test]
    fn corners_begin_softly_and_pills_stay_pills() {
        // straight edges are where they were, and the middle of a corner is where the round one has it
        assert!((edge(0., -50., 300., 100., 22.).0).abs() < 0.01);
        let round = 22. * (1. - std::f32::consts::FRAC_1_SQRT_2);
        assert!(edge(150. - round, 50. - round, 300., 100., 22.).0.abs() < 0.05);
        for a in 0..16 {
            let (s, c) = (a as f32 / 16. * std::f32::consts::FRAC_PI_2).sin_cos();
            assert!(edge(130. + 20. * c, 20. * s, 300., 40., 20.).0.abs() < 0.05);
        }
        let cut = cut(300, 100, 22.);
        assert!(cut[0] > 10 && cut[50] == 0 && cut[0] == cut[99]);
    }

    #[test]
    fn words_read_over_white_black_and_both() {
        for dark in [true, false] {
            let t = liquid(dark);
            let (w, h) = (360usize, 240usize);
            let grounds: [fn(usize, usize) -> u32; 4] = [|_, _| 0xFFFFFF, |_, _| 0, |x, _| if x < 180 { 0xFFFFFF } else { 0 }, |x, y| if (x / 8 + y / 8) % 2 == 0 { 0xFFFFFF } else { 0x1040C0 }];
            for (which, ground) in grounds.iter().enumerate() {
                let behind: Vec<u32> = (0..w * h).map(|i| ground(i % w, i / w)).collect();
                let out = pane(&behind, w, h, 22., 1., &t);
                for y in (20..h - 20).step_by(5) {
                    for x in (20..w - 20).step_by(5) {
                        let under = out[y * w + x] & 0xFFFFFF;
                        for ground in [under, t.card.over(under), t.hover.over(under)] {
                            let (text, dim) = (contrast(t.text.over(ground), ground), contrast(t.dim.over(ground), ground));
                            assert!(text >= 5.5 && dim >= 4.5, "dark {dark} ground {which} at {x},{y} on {ground:06X}: {text:.2} {dim:.2}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn smoke_leaves_no_rings() {
        // brighter behind never comes out darker by more than one could see
        for dark in [true, false] {
            let (t, mut most) = (liquid(dark), 0f32);
            let (smoke, veils) = (parts(t.pane.rgb)[1], veils(&t));
            for v in 0..=255 {
                let out = v as f32 + (smoke - v as f32) * veils[v];
                assert!(out >= most - 1., "dark {dark} at {v}: {out:.1} after {most:.1}");
                most = most.max(out);
            }
        }
    }

    #[test]
    fn the_edge_never_stretches_much() {
        for scale in [1., 1.5, 2.] {
            for i in 0..(RIM * scale) as i32 {
                let at = |deep: f32| deep + bend(deep, scale);
                assert!(at(i as f32 + 1.) - at(i as f32) >= 0.25);
            }
        }
    }

    #[test]
    fn springs_arrive() {
        for s in [SETTLE, MORPH] {
            assert!(spring(0., s) == 0. && (spring(s.0 * 2., s) - 1.).abs() < 0.01);
        }
    }
}
