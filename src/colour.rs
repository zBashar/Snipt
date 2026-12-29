//! One colour, chosen on a wheel, that always reads: the same file in Dockt, Kept, Snipt and Typt.
//! Only Rust's own library. A button is filled with exactly the colour someone chose. Where that would vanish on
//! its ground, a thin edge of the same hue holds it; only words and thin icons in the colour are made darker or lighter,
//! just as far as it takes. Words on the colour are black or white, whichever reads better.
#![allow(dead_code)]

use crate::kit::contrast;

/// What a chosen colour becomes on one ground.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Smart {
    /// For buttons, switches and marks: the colour as it was chosen.
    pub fill: u32,
    /// One thin line around the fill: at least 3 to 1 against the ground. The same as `fill` where none is needed.
    pub edge: u32,
    /// Words and icons on that fill: at least 4.5 to 1.
    pub on: u32,
    /// The colour for words and icons that lie on the ground itself: at least 4.5 to 1.
    pub text: u32,
}

/// Lightness 0 to 1, colourfulness, and hue in turns from 0 to 1, evenly as the eye sees them (OKLCH).
pub fn parts(rgb: u32) -> (f32, f32, f32) {
    let line = |shift: u32| {
        let v = (rgb >> shift & 255) as f32 / 255.;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (line(16), line(8), line(0));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let (x, y) = (1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s);
    (0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, x.hypot(y), (y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.))
}

fn lines(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (y, x) = (h * std::f32::consts::TAU).sin_cos();
    let (a, b) = (c * x, c * y);
    let p = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let q = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let r = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [4.076_741_7 * p - 3.307_711_6 * q + 0.230_969_94 * r, -1.268_438 * p + 2.609_757_4 * q - 0.341_319_38 * r, -0.004_196_086_3 * p - 0.703_418_6 * q + 1.707_614_7 * r]
}

/// Back to 0xRRGGBB. A colour no screen can show gives up colourfulness, never its hue or lightness.
pub fn colour(l: f32, c: f32, h: f32) -> u32 {
    let l = l.clamp(0., 1.);
    let shows = |c: f32| lines(l, c, h).iter().all(|v| (-0.001..=1.001).contains(v));
    let (mut low, mut high) = (0., c.max(0.));
    if !shows(high) {
        for _ in 0..14 {
            let half = (low + high) / 2.;
            if shows(half) { low = half } else { high = half }
        }
        high = low;
    }
    lines(l, high, h).iter().fold(0, |rgb, v| {
        let v = v.clamp(0., 1.);
        let v = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 };
        rgb << 8 | (v * 255.).round() as u32
    })
}

/// The same hue, as near to `rgb` as it can be while it stands out from every one of `grounds` by `least`.
pub fn against(rgb: u32, grounds: &[u32], least: f32) -> u32 {
    let worst = |c: u32| grounds.iter().map(|g| contrast(c, *g)).fold(f32::MAX, f32::min);
    if worst(rgb) >= least {
        return rgb;
    }
    let (l, c, h) = parts(rgb);
    let mut best = (worst(rgb), rgb);
    for step in 1..=200 {
        let by = step as f32 / 200.;
        // the way with the smaller move comes first, up and down in turn
        for next in [l + by, l - by] {
            if !(0.0..=1.0).contains(&next) {
                continue;
            }
            let tried = colour(next, c, h);
            let reads = worst(tried);
            if reads >= least {
                return tried;
            }
            if reads > best.0 {
                best = (reads, tried);
            }
        }
    }
    best.1
}

/// Black or white, whichever reads better on `fill`. One of them always reaches 4.5 to 1.
pub fn on(fill: u32) -> u32 {
    if contrast(0xFFFFFF, fill) >= 4.5 {
        0xFFFFFF
    } else if contrast(0x0B0B0B, fill) >= 4.5 {
        0x0B0B0B
    } else {
        0x000000
    }
}

/// What `rgb` becomes on `grounds`: the solid colours it can lie on in this style, at least one.
pub fn smart(rgb: u32, grounds: &[u32]) -> Smart {
    Smart { fill: rgb, edge: against(rgb, grounds, 3.), on: on(rgb), text: against(rgb, grounds, 4.5) }
}

/// The colour at a place on the wheel: `turn` around it from 0 to 1, `out` from the white middle (0) to the full
/// colour at the rim (1). `light` is the slider beside it: 1 gives the clear colours, 0 is black. The wheel itself is
/// always drawn with `light` 1, so that it shows full colours whatever is chosen.
pub fn wheel(turn: f32, out: f32, light: f32) -> u32 {
    let (turn, out, light) = (turn.rem_euclid(1.) * 6., out.clamp(0., 1.), light.clamp(0., 1.));
    let part = |n: f32| {
        let k = (n + turn) % 6.;
        ((light - light * out * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u32
    };
    part(5.) << 16 | part(3.) << 8 | part(1.)
}

/// Where a colour lies on the wheel: the way back from `wheel`.
pub fn place(rgb: u32) -> (f32, f32, f32) {
    let [r, g, b] = [16, 8, 0].map(|s| (rgb >> s & 255) as f32 / 255.);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let far = high - low;
    let turn = if far <= 0. {
        0.
    } else if high == r {
        ((g - b) / far).rem_euclid(6.)
    } else if high == g {
        (b - r) / far + 2.
    } else {
        (r - g) / far + 4.
    };
    (turn / 6., if high > 0. { far / high } else { 0. }, high)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_back_as_they_went() {
        for rgb in [0xFF0000, 0x00FF00, 0x0000FF, 0x6EE81C, 0x4CC2FF, 0x101010, 0xFFFFFF, 0xD97757] {
            let (l, c, h) = parts(rgb);
            let back = colour(l, c, h);
            assert!((0..3).all(|i| ((rgb >> (8 * i) & 255) as i32 - (back >> (8 * i) & 255) as i32).abs() <= 2), "{rgb:06X} {back:06X}");
        }
    }

    #[test]
    fn the_wheel_is_clear_and_leads_back() {
        assert_eq!([wheel(0., 1., 1.), wheel(1. / 3., 1., 1.), wheel(2. / 3., 1., 1.), wheel(0.4, 0., 1.), wheel(0.4, 1., 0.)], [0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF, 0]);
        for rgb in [0xFF0000, 0x6EE81C, 0x4CC2FF, 0x101010, 0xFFFFFF, 0xD97757, 0x8040C0] {
            let (turn, out, light) = place(rgb);
            let back = wheel(turn, out, light);
            assert!((0..3).all(|i| ((rgb >> (8 * i) & 255) as i32 - (back >> (8 * i) & 255) as i32).abs() <= 1), "{rgb:06X} {back:06X}");
        }
    }

    #[test]
    fn every_colour_reads_everywhere() {
        // the grounds of all the styles, light and dark
        for ground in [0x000000, 0x0A0A0A, 0x10131C, 0x242424, 0x2C2C2C, 0x3A3F48, 0xF3F3F3, 0xFFFFFF, 0xE6E6E1, 0xD6E6F5] {
            for turn in 0..36 {
                for out in [0., 0.3, 0.7, 1.] {
                    for light in [0., 0.25, 0.5, 0.75, 1.] {
                        let c = wheel(turn as f32 / 36., out, light);
                        let s = smart(c, &[ground]);
                        assert!(s.fill == c && contrast(s.edge, ground) >= 3. && contrast(s.text, ground) >= 4.5 && contrast(s.on, s.fill) >= 4.5, "{c:06X} on {ground:06X}: {s:06X?}");
                        // the hue stays
                        let (was, is) = (parts(c), parts(s.text));
                        let turned = (was.2 - is.2).abs();
                        assert!(is.1 < 0.03 || was.1 < 0.03 || turned.min(1. - turned) < 0.03, "{c:06X} became {:06X}", s.text);
                    }
                }
            }
        }
    }
}
