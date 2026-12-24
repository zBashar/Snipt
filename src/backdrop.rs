//! Sets a picture on a ground with room around it. Every pixel is worked out here: no graphics driver, no picture files.
use crate::base::*;
use crate::settings::BACKDROPS;

/// A picture set on a larger ground, with a shadow and rounded corners, ready to be shown to someone.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Backdrop {
    /// 1 to BACKDROPS, 0: none.
    pub style: i32,
    /// 0 to 2: how much of the ground shows around it.
    pub room: i32,
    pub shadow: bool,
    pub round: bool,
}
impl Default for Backdrop {
    fn default() -> Backdrop {
        Backdrop { style: 0, room: 1, shadow: true, round: true }
    }
}

struct Piece {
    from: usize,
    to: usize,
    weight: Vec<u32>,
}

/// How much of each source column falls into which target column, in 256ths, worked out once.
fn pieces(source: i32, target: i32) -> Vec<Piece> {
    (0..target)
        .map(|i| {
            let (a, b) = (i as f64 * source as f64 / target as f64, (i + 1) as f64 * source as f64 / target as f64);
            let from = a as i32;
            let to = source.min((from + 1).max((b - 1e-9).ceil() as i32));
            let weight = (from..to).map(|k| 1.max(((b.min(k as f64 + 1.0) - a.max(k as f64)) * 256.0 + 0.5) as u32)).collect();
            Piece { from: from as usize, to: to as usize, weight }
        })
        .collect()
}

/// Averages, so thin lines and small text survive.
pub fn shrink_to(input: &Image, w: i32, h: i32) -> Image {
    let (w, h) = (w.max(1), h.max(1));
    let mut out = Image::new(w, h);
    out.alpha = input.alpha;
    let (across, down) = (pieces(input.w, w), pieces(input.h, h));
    let mut total = vec![0u64; w as usize * 4];
    let widths: Vec<u32> = across.iter().map(|p| p.weight.iter().sum()).collect();
    for y in 0..h as usize {
        total.fill(0);
        let mut height = 0u32;
        for v in down[y].from..down[y].to {
            let much = down[y].weight[v - down[y].from];
            height += much;
            let row = input.row(v as i32);
            for (x, piece) in across.iter().enumerate() {
                let mut part = [0u32; 4];
                for u in piece.from..piece.to {
                    let p = row[u];
                    let k = piece.weight[u - piece.from];
                    part[0] += (p & 255) * k;
                    part[1] += ((p >> 8) & 255) * k;
                    part[2] += ((p >> 16) & 255) * k;
                    part[3] += (p >> 24) * k;
                }
                for c in 0..4 {
                    total[x * 4 + c] += part[c] as u64 * much as u64;
                }
            }
        }
        let to = out.row_mut(y as i32);
        for x in 0..w as usize {
            let all = widths[x] as u64 * height as u64;
            let mut p = 0;
            for c in 0..4 {
                p |= (255.min((total[x * 4 + c] + all / 2) / all.max(1)) as Argb) << (8 * c);
            }
            to[x] = p;
        }
    }
    out
}

pub fn backdrop_margin(w: i32, h: i32, look: &Backdrop, scale: f32) -> i32 {
    const SHARE: [f32; 3] = [0.055, 0.1, 0.17];
    const LEAST: [f32; 3] = [20.0, 36.0, 60.0];
    let room = look.room.clamp(0, 2) as usize;
    (LEAST[room] * scale).max(SHARE[room] * (w as f32 * h as f32).sqrt()).round() as i32
}

#[derive(Clone, Copy, Default)]
struct Colour {
    r: f32,
    g: f32,
    b: f32,
}
fn of(c: Argb) -> Colour {
    Colour { r: ((c >> 16) & 255) as f32, g: ((c >> 8) & 255) as f32, b: (c & 255) as f32 }
}
fn between(a: Colour, b: Colour, t: f32) -> Colour {
    Colour { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t }
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The error function, to seven places: Rust has none of its own.
pub fn erf(x: f32) -> f32 {
    let x = x as f64;
    let t = 1.0 / (1.0 + 0.5 * x.abs());
    let y = 1.0
        - t * (-x * x - 1.26551223
            + t * (1.00002368 + t * (0.37409196 + t * (0.09678418 + t * (-0.18628806 + t * (0.27886807 + t * (-1.13520398 + t * (1.48851587 + t * (-0.82215223 + t * 0.17087277)))))))))
        .exp();
    (if x >= 0.0 { y } else { -y }) as f32
}

/// The picture's own strongest colour, calmed down enough to stand behind it. Greys count little, or every web page would come out white.
fn from_picture(picture: &Image) -> Colour {
    let (mut weight, mut r, mut g, mut b) = ([0f32; 24], [0f32; 24], [0f32; 24], [0f32; 24]);
    let (mut all, mut light) = (0f32, 0f32);
    let step = 1.max((picture.w as f32 * picture.h as f32 / 40000.0).sqrt() as i32) as usize;
    let mut count = 0;
    for y in (0..picture.h).step_by(step) {
        for x in (0..picture.w).step_by(step) {
            count += 1;
            let c = of(picture.at(x, y));
            let (most, least) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
            let spread = most - least;
            light += (c.r * 0.3 + c.g * 0.59 + c.b * 0.11) / 255.0;
            if spread < 24.0 {
                continue;
            }
            let mut hue = if most == c.r { (c.g - c.b) / spread } else if most == c.g { 2.0 + (c.b - c.r) / spread } else { 4.0 + (c.r - c.g) / spread };
            if hue < 0.0 {
                hue += 6.0;
            }
            let slot = 23.min((hue * 4.0) as usize);
            let strength = spread / 255.0 * spread / 255.0;
            weight[slot] += strength;
            all += strength;
            r[slot] += c.r * strength;
            g[slot] += c.g * strength;
            b[slot] += c.b * strength;
        }
    }
    light /= 1.max(count) as f32;
    let mut best = 0;
    for i in 1..24 {
        if weight[i] > weight[best] {
            best = i;
        }
    }
    if all < count as f32 * 0.0004 {
        return if light > 0.5 { of(0xFFC9CDD4) } else { of(0xFF2A2D33) }; // black and white
    }
    let own = Colour { r: r[best] / weight[best], g: g[best] / weight[best], b: b[best] / weight[best] };
    if light > 0.5 { between(own, Colour { r: 255.0, g: 255.0, b: 255.0 }, 0.45) } else { between(own, Colour { r: 13.0, g: 13.0, b: 13.0 }, 0.35) }
}

struct Shade {
    soft: f32,
    down: f32,
    strength: f32,
    x: Vec<f32>,
    y: Vec<f32>,
}

/// plain: without markup, for the look that takes its colour from the picture.
pub fn mount(picture: &Image, look: &Backdrop, scale: f32, plain: Option<&Image>) -> Option<Image> {
    let margin = backdrop_margin(picture.w, picture.h, look, scale);
    let (w, h) = (picture.w + 2 * margin, picture.h + 2 * margin);
    let mut top = crop(picture, bx(0, 0, picture.w, picture.h))?;
    if look.style < 1 || look.style > BACKDROPS || w as i64 * h as i64 > 200000000 {
        return Some(top);
    }
    let mut out = Image::new(w, h);
    let radius = ((picture.w as f32 * picture.h as f32).sqrt() * 0.014).clamp(8.0 * scale, 16.0 * scale).round();
    if look.round {
        round_corners(&mut top, radius, ALL_CORNERS);
    }

    // The ground
    let own = if look.style == 6 { from_picture(plain.unwrap_or(picture)) } else { Colour::default() };
    let grid = 8.max((16.0 * scale).round() as i32);
    const DAWN: [Argb; 4] = [0xFFD97757, 0xFFEDAE95, 0xFFF0CDD6, 0xFFCBC6F0];
    const SEA: [Argb; 4] = [0xFF0E7C86, 0xFF2F9FC4, 0xFF7FC4EE, 0xFFD3EAF7];
    // Below what the eye can tell apart, but it keeps a slow change of colour from showing as stripes
    let grain = |x: i32, y: i32| {
        let mut n = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263));
        n = (n ^ (n >> 13)).wrapping_mul(1274126177);
        ((n ^ (n >> 16)) & 255) as f32 / 255.0 - 0.5
    };

    // A soft shadow is the same as a blurred rectangle, and that is one curve across times one curve down.
    let unit = (margin as f32 * 0.32).min(26.0 * scale);
    let mut shades = [Shade { soft: unit, down: unit * 0.75, strength: 0.34, x: Vec::new(), y: Vec::new() }, Shade { soft: 1.5f32.max(2.5 * scale), down: 1f32.max(1.5 * scale), strength: 0.22, x: Vec::new(), y: Vec::new() }];
    for s in &mut shades {
        let soft = s.soft;
        let curve = |n: i32, from: f32, to: f32| -> Vec<f32> { (0..n).map(|i| 0.5 * (erf((i as f32 + 0.5 - from) / (soft * 1.41421)) - erf((i as f32 + 0.5 - to) / (soft * 1.41421)))).collect() };
        s.x = curve(w, margin as f32, margin as f32 + picture.w as f32);
        s.y = curve(h, margin as f32 + s.down, margin as f32 + s.down + picture.h as f32);
    }

    for y in 0..h {
        let inside_y = y >= margin && y < margin + picture.h;
        for x in 0..w {
            let over = if inside_y && x >= margin && x < margin + picture.w { top.at(x - margin, y - margin) } else { 0 };
            let alpha = over >> 24;
            if alpha == 255 {
                out.set(x, y, over);
                continue;
            }
            let line = (x - margin % grid + grid) % grid == 0 || (y - margin % grid + grid) % grid == 0;
            let mut c = match look.style {
                1 => of(if line { 0xFFCBCBC6 } else { 0xFFD8D8D3 }), // the site's graph paper
                2 => of(if line { 0xFF1D1D1B } else { 0xFF070707 }),
                3 => of(if line { 0xFFCF6E4F } else { 0xFFD97757 }),
                4 | 5 => {
                    let stops = if look.style == 4 { &DAWN } else { &SEA };
                    let t = (x as f32 / w as f32 * 0.55 + y as f32 / h as f32 * 0.45) * 3.0;
                    let i = 2.min(t as usize);
                    between(of(stops[i]), of(stops[i + 1]), smooth(t - i as f32) * 0.5 + (t - i as f32) * 0.5)
                }
                _ => between(own, Colour { r: 255.0, g: 255.0, b: 255.0 }, 0.10 * (1.0 - y as f32 / h as f32)),
            };
            if look.shadow {
                let mut keep = 1.0;
                for s in &shades {
                    keep *= 1.0 - s.strength * s.x[x as usize] * s.y[y as usize];
                }
                c = Colour { r: c.r * keep, g: c.g * keep, b: c.b * keep };
            }
            if look.style > 3 || look.shadow {
                let n = grain(x, y);
                c = Colour { r: c.r + n, g: c.g + n, b: c.b + n };
            }
            let level = |ground: f32, shift: u32| ((((over >> shift & 255) * alpha) as f32 + ground * (255 - alpha) as f32) / 255.0 + 0.5).clamp(0.0, 255.0) as Argb;
            out.set(x, y, 0xFF000000 | level(c.r, 16) << 16 | level(c.g, 8) << 8 | level(c.b, 0));
        }
    }
    Some(out)
}
