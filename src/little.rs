//! The little picture of a style, on the page where one is chosen: the same in Snipt, Typt, Kept and Dockt. Change it
//! in one place only and copy it, as with `kit.rs`.
//!
//! `picture` says what is on it, as plain boxes from the back to the front. A program draws them with what it has, or
//! takes `paint`, which draws them into pixels. The frame around the picture, the name under it and the sign that it
//! is the chosen one belong to the program.
use crate::kit::{Own, Shape, Tint, Tints};

/// The size it is drawn for, in units. Any other size works: what is on it grows and shrinks with the smaller side.
pub const WIDE: f32 = 164.;
pub const HIGH: f32 = 100.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Piece {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
    pub round: f32,
    /// The colour at its top left and at its bottom right. The same twice for nearly all of them.
    pub from: Tint,
    pub to: Tint,
    /// A line along the inside of its edge, and how thick that is. 0: none.
    pub line: Tint,
    pub thick: f32,
}

/// The letters "Aa": where their line begins, how large they are, and how they look.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Letters {
    pub x: f32,
    /// The line the letters stand on.
    pub y: f32,
    pub size: f32,
    pub mono: bool,
    pub ink: u32,
}

/// The desktop behind every one of them, so that glass can be told from paper.
const DESK: [u32; 2] = [0x8CC4FF, 0x1277F2];

/// `t`: `kit::tints` of the same style, with glass.
pub fn picture(own: &Own, t: &Tints, wide: f32, high: f32) -> (Vec<Piece>, Letters) {
    let u = (wide / WIDE).min(high / HIGH);
    let style = own.style();
    let square = style.square();
    let mut all = Vec::new();
    let none = Tint { rgb: 0, a: 0. };
    let mut lined = |l: f32, t: f32, r: f32, b: f32, round: f32, from: Tint, to: Tint, line: Tint, thick: f32| {
        if r > l && b > t {
            all.push(Piece { l, t, r, b, round: if square { 0. } else { round.min((r - l) / 2.).min((b - t) / 2.) }, from, to, line, thick });
        }
    };
    let solid = |rgb: u32| Tint { rgb, a: 1. };
    let white = |a: f32| Tint { rgb: 0xFFFFFF, a };
    lined(0., 0., wide, high, 0., solid(DESK[0]), solid(DESK[1]), none, 0.);

    // the notch, and the panel under it
    let ground = if t.back == 5 { t.film } else if t.glass { t.pane } else { solid(t.sheet) };
    let round = if square { 0. } else { style.corners[0].clamp(6., 16.) * u };
    let thick = if t.panel_line.a <= 0. { 0. } else { style.edge.clamp(0.75, 2.) * u.max(0.6) };
    let middle = wide / 2.;
    let notch = [middle - 26. * u, 7. * u, middle + 26. * u, 21. * u, 7. * u];
    let panel = [18. * u, 28. * u, wide - 18. * u, high - 8. * u, round];
    for [l, top, r, b, round] in [notch, panel] {
        if t.shape == Shape::Kashkool {
            let by = 4. * u; // its hard shadow
            lined(l + by, top + by, r + by, b + by, 0., t.panel_line, t.panel_line, none, 0.);
        }
        lined(l, top, r, b, round, ground, ground, t.panel_line, thick);
        if t.gloss > 0. {
            lined(l + thick, top + thick, r - thick, (top + b) / 2., (round - thick).max(0.), white(t.gloss * 0.7), white(t.gloss * 0.45), none, 0.);
        }
    }
    let dot = 2.2 * u;
    let at = (notch[2] - 9. * u, (notch[1] + notch[3]) / 2.);
    lined(at.0 - dot, at.1 - dot, at.0 + dot, at.1 + dot, dot, solid(t.second), solid(t.second), none, 0.);

    // a button in the style's colour, and a row that is chosen
    let small = if square { 0. } else { style.corners[1].min(6.) * u };
    let [l, top, r, b, _] = panel;
    let line = 0.75 * u.max(0.7);
    if t.accent_edge != t.accent {
        lined(r - 40. * u - line, top + 12. * u - line, r - 16. * u + line, top + 26. * u + line, small + line, solid(t.accent_edge), solid(t.accent_edge), none, 0.);
    }
    lined(r - 40. * u, top + 12. * u, r - 16. * u, top + 26. * u, small, solid(t.accent), solid(t.accent), none, 0.);
    let row = [l + 10. * u, b - 28. * u, r - 10. * u, b - 12. * u];
    lined(row[0], row[1], row[2], row[3], small, t.selected, t.selected, none, 0.);
    if t.mark {
        lined(row[0], row[1] + 4. * u, row[0] + 2.5 * u, row[3] - 4. * u, 1.25 * u, solid(t.accent), solid(t.accent), none, 0.);
    }
    lined(row[0] + 8. * u, row[1] + 6. * u, row[0] + 49. * u, row[1] + 10. * u, 2. * u, solid(t.on_selected), solid(t.on_selected), none, 0.);
    let letters = Letters { x: l + 12. * u, y: top + 25. * u, size: 14. * u, mono: style.mono, ink: t.text.over(t.under()) };
    (all, letters)
}

/// The boxes as pixels, `scale` of them to a unit: 0xAARRGGBB, all of them solid. Without the letters.
pub fn paint(all: &[Piece], wide: f32, high: f32, scale: f32) -> (usize, usize, Vec<u32>) {
    let (w, h) = ((wide * scale).round().max(1.) as usize, (high * scale).round().max(1.) as usize);
    let mut out = vec![0xFF000000u32; w * h];
    for p in all {
        let [l, t, r, b, round] = [p.l, p.t, p.r, p.b, p.round].map(|v| v * scale);
        let whole = p.l <= 0. && p.t <= 0. && p.r >= wide && p.b >= high;
        for y in (t - 1.).max(0.) as usize..((b + 1.).max(0.) as usize).min(h) {
            for x in (l - 1.).max(0.) as usize..((r + 1.).max(0.) as usize).min(w) {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                // how far outside the box with round corners, in pixels
                let (dx, dy) = ((l + round - cx).max(cx - r + round), (t + round - cy).max(cy - b + round));
                let off = dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - round;
                let cover = if whole { 1. } else { (0.5 - off).clamp(0., 1.) };
                let ring = if p.thick > 0. { cover - (0.5 - off - p.thick * scale).clamp(0., 1.) } else { 0. };
                if cover <= 0. {
                    continue;
                }
                let along = (((cx - l) / (r - l).max(1.) + (cy - t) / (b - t).max(1.)) / 2.).clamp(0., 1.);
                let mix = |shift: u32| {
                    let of = |c: u32| (c >> shift & 255) as f32;
                    of(p.from.rgb) + (of(p.to.rgb) - of(p.from.rgb)) * along
                };
                let (a, line) = ((p.from.a + (p.to.a - p.from.a) * along) * cover, p.line.a * ring);
                let under = out[y * w + x];
                let part = |shift: u32| {
                    let ground = mix(shift) * a + (under >> shift & 255) as f32 * (1. - a);
                    ((((p.line.rgb >> shift & 255) as f32 * line + ground * (1. - line)).round()) as u32).min(255) << shift
                };
                out[y * w + x] = 0xFF000000 | part(16) | part(8) | part(0);
            }
        }
    }
    (w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::{STYLES, tints};

    #[test]
    fn every_style_has_a_picture_of_its_own() {
        for dark in [false, true] {
            let mut seen: Vec<Vec<u32>> = Vec::new();
            for s in &STYLES {
                let own = Own { look: s.name.into(), dark: Some(dark), ..Own::default() };
                let t = tints(&own, dark, (0x005FB8, 0x60CDFF), true);
                for (wide, high) in [(WIDE, HIGH), (89., 52.), (148., 72.)] {
                    let (all, letters) = picture(&own, &t, wide, high);
                    assert!(all.iter().all(|p| p.l >= 0. && p.t >= 0. && p.r <= wide && p.b <= high), "{} {wide}", s.name);
                    assert!(letters.x < wide / 2. && letters.y < high, "{}", s.name);
                    let (w, h, pixels) = paint(&all, wide, high, 1.);
                    assert_eq!(pixels.len(), w * h);
                    if wide == WIDE {
                        assert!(!seen.contains(&pixels), "{} looks like another one", s.name);
                        seen.push(pixels);
                    }
                }
            }
        }
    }
}
