//! Finding the artboards on a canvas, and the picture in a preview. Design and video programs draw them themselves and tell nobody
//! where they are, but they all put them on a plain ground. So this looks for straight-sided areas with one colour around them,
//! in the frozen picture of the screen. Nothing is asked of the program.
use crate::base::*;
use crate::capture::{Canvas, program_of};
use std::collections::BTreeMap;
use windows::Win32::Foundation::HWND;

/// A straight piece of an edge: on this row or column, from here to there.
#[derive(Clone, Copy)]
struct Piece {
    line: i32,
    from: i32,
    to: i32,
}
/// Right and bottom: just past the last pixel, as in a rectangle.
#[derive(Default)]
struct Edges {
    top: Vec<Piece>,
    bottom: Vec<Piece>,
    left: Vec<Piece>,
    right: Vec<Piece>,
}

const SHORTEST: i32 = 24; // shorter pieces are letters and details
const SMALLEST: i32 = 40; // an artboard zoomed out further than this is not worth a click
const NEAR: i32 = 8; // how far a side may stop short of a corner: its shadow starts a few pixels down
const BARS: i32 = 48; // rulers and scroll bars are no thicker
const MOST: usize = 1500; // of each kind, the longest ones. Only a page full of details has more

fn alike(a: Argb, b: Argb, slack: i32) -> bool {
    [0, 8, 16].iter().all(|&shift| ((a >> shift & 255) as i32 - (b >> shift & 255) as i32).abs() <= slack)
}

/// The colours there is most of. The ground is one of them, though a white artboard up close can easily cover more.
fn grounds(shot: &Image, pane: &Rect) -> Vec<Argb> {
    let mut seen = Vec::new();
    let step = 1.max((pane.w() as f64 * pane.h() as f64 / 20000.0).sqrt() as i32);
    let mut y = pane.top + step / 2;
    while y < pane.bottom {
        let mut x = pane.left + step / 2;
        while x < pane.right {
            seen.push(shot.at(x, y) & 0xFFFFFF);
            x += step;
        }
        y += step;
    }
    seen.sort_unstable();
    let mut counted: Vec<(usize, Argb)> = Vec::new();
    let mut i = 0;
    while i < seen.len() {
        let mut next = i;
        while next < seen.len() && seen[next] == seen[i] {
            next += 1;
        }
        if (next - i) * 50 >= seen.len() {
            counted.push((next - i, seen[i]));
        }
        i = next;
    }
    counted.sort_unstable_by(|a, b| b.cmp(a));
    let mut colours: Vec<Argb> = counted.iter().take(3).map(|c| c.1).collect();
    // Up close there can be very little of it left, but then that is at the edge.
    let mut rim: Vec<Argb> = (pane.left..pane.right).step_by(4).flat_map(|x| [shot.at(x, pane.top + 2), shot.at(x, pane.bottom - 3)]).collect();
    rim.extend((pane.top..pane.bottom).step_by(4).flat_map(|y| [shot.at(pane.left + 2, y), shot.at(pane.right - 3, y)]));
    rim.iter_mut().for_each(|c| *c &= 0xFFFFFF);
    rim.sort_unstable();
    if let Some(most) = rim.chunk_by(|a, b| a == b).max_by_key(|same| same.len()) {
        if !colours.contains(&most[0]) {
            colours.push(most[0]);
        }
    }
    colours
}

/// How far the largest connected area of the ground reaches. The panel of a canvas often has rulers and scroll bars in it too,
/// and an artboard that runs out of sight does so there, not at the edge of the panel.
fn reach(shot: &Image, pane: &Rect, ground: Argb) -> Rect {
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut up: Vec<usize> = Vec::new(); // which stretch each one belongs with
    let mut areas: Vec<(i64, Rect)> = Vec::new();
    let (mut above, mut here): (Vec<(i32, i32, usize)>, Vec<(i32, i32, usize)>) = Default::default();
    for y in pane.top..pane.bottom {
        here.clear();
        let row = shot.row(y);
        let (mut x, mut first) = (pane.left, 0);
        while x < pane.right {
            if !alike(row[x as usize], ground, 2) {
                x += 1;
                continue;
            }
            let from = x;
            while x < pane.right && alike(row[x as usize], ground, 2) {
                x += 1;
            }
            if x - from < 4 {
                continue; // the gaps in letters and patterns
            }
            let me = up.len();
            up.push(me);
            areas.push(((x - from) as i64, rect(from, y, x, y + 1)));
            while first < above.len() && above[first].1 <= from {
                first += 1;
            }
            for a in above[first..].iter().take_while(|a| a.0 < x) {
                let (a, b) = (root(&mut up, a.2), root(&mut up, me));
                if a != b {
                    up[b] = a;
                    areas[a] = (areas[a].0 + areas[b].0, areas[a].1.join(&areas[b].1));
                }
            }
            here.push((from, x, me));
        }
        std::mem::swap(&mut above, &mut here);
    }
    (0..up.len()).filter(|&i| up[i] == i).max_by_key(|&i| areas[i].0).map_or(Rect::default(), |i| areas[i].1)
}

/// Every straight edge between the ground and something else. What lies outside the pane counts as ground, so that an
/// artboard that runs out of sight still has four sides.
fn edges_on(shot: &Image, pane: &Rect, ground: Argb) -> Edges {
    let mut edges = Edges::default();
    let (w, h) = (pane.w() as usize, pane.h());
    let mut above = vec![1u8; w + 2];
    let mut here = vec![1u8; w + 2];
    let mut left = vec![-1i32; w + 1]; // where the piece in each column began
    let mut right = vec![-1i32; w + 1];
    for y in 0..=h {
        if y < h {
            let row = &shot.row(pane.top + y)[pane.left as usize..];
            let mut last = ground;
            let mut same = 1u8;
            for x in 0..w {
                let c = row[x] & 0xFFFFFF;
                if c != last {
                    last = c;
                    same = alike(c, ground, 2) as u8;
                }
                here[x + 1] = same;
            }
        } else {
            here.fill(1);
        }
        let (mut top, mut bottom) = (-1i32, -1i32);
        for x in 0..=w {
            let (a, b, before) = (above[x + 1] != 0, here[x + 1] != 0, here[x] != 0);
            let xi = x as i32;
            let (t, u) = (x < w && a && !b, x < w && !a && b);
            if t && top < 0 {
                top = xi;
            }
            if !t && top >= 0 {
                if xi - top >= SHORTEST {
                    edges.top.push(Piece { line: y, from: top, to: xi });
                }
                top = -1;
            }
            if u && bottom < 0 {
                bottom = xi;
            }
            if !u && bottom >= 0 {
                if xi - bottom >= SHORTEST {
                    edges.bottom.push(Piece { line: y, from: bottom, to: xi });
                }
                bottom = -1;
            }
            let (l, r) = (before && !b, !before && b);
            if l && left[x] < 0 {
                left[x] = y;
            }
            if !l && left[x] >= 0 {
                if y - left[x] >= SHORTEST {
                    edges.left.push(Piece { line: xi, from: left[x], to: y });
                }
                left[x] = -1;
            }
            if r && right[x] < 0 {
                right[x] = y;
            }
            if !r && right[x] >= 0 {
                if y - right[x] >= SHORTEST {
                    edges.right.push(Piece { line: xi, from: right[x], to: y });
                }
                right[x] = -1;
            }
        }
        std::mem::swap(&mut above, &mut here);
    }
    for kind in [&mut edges.top, &mut edges.bottom, &mut edges.left, &mut edges.right] {
        if kind.len() > MOST {
            kind.sort_by_key(|p| p.from - p.to);
            kind.truncate(MOST);
        }
    }
    edges
}

/// The pieces of each line, so that a side with something lying across it can be added up.
struct Lines {
    on: BTreeMap<i32, Vec<(i32, i32)>>,
}
impl Lines {
    fn new(runs: &[Piece]) -> Lines {
        let mut on: BTreeMap<i32, Vec<(i32, i32)>> = BTreeMap::new();
        for r in runs {
            on.entry(r.line).or_default().push((r.from, r.to));
        }
        Lines { on }
    }
    fn covered(&self, line: i32, from: i32, to: i32) -> f64 {
        let mut pieces = Vec::new(); // a blended edge can fall on either of two lines
        for (_, list) in self.on.range(line - 1..=line + 1) {
            for &(a, b) in list {
                if a < to && b > from {
                    pieces.push((a.max(from), b.min(to)));
                }
            }
        }
        pieces.sort_unstable();
        let (mut sum, mut up_to) = (0, from);
        for (a, b) in pieces {
            sum += 0.max(b - a.max(up_to));
            up_to = up_to.max(b);
        }
        sum as f64 / 1.max(to - from) as f64
    }
}

fn reaches(run: &Piece, at: i32) -> bool {
    at >= run.from - NEAR && at <= run.to + NEAR
}

/// A pixel on one of the four sides of a rectangle, so far along it and so far in.
fn on(shot: &Image, r: &Rect, side: i32, along: i32, inward: i32) -> Argb {
    0xFFFFFF
        & match side {
            0 => shot.at(r.left + along, r.top + inward),
            1 => shot.at(r.left + along, r.bottom - 1 - inward),
            2 => shot.at(r.left + inward, r.top + along),
            _ => shot.at(r.right - 1 - inward, r.top + along),
        }
}

/// Is there something behind all four sides? A thin line around nothing is a selection, not a picture.
fn filled(shot: &Image, r: &Rect, ground: Argb) -> bool {
    for side in 0..4 {
        let length = if side < 2 { r.w() } else { r.h() };
        let solid = (0..64).filter(|i| !alike(on(shot, r, side, (2 * i + 1) * length / 128, 5), ground, 2)).count();
        if solid < 48 {
            return false;
        }
    }
    true
}

/// Is there a strip of ground through it, at least half of the way? Then it is several artboards next to each other, perhaps
/// with something lying across the gap. Dark artwork can have a strip of the same colour, but that one stops at the outline.
fn split(shot: &Image, r: &Rect, ground: Argb) -> bool {
    for across in [false, true] {
        let (lines, length) = if across { (r.h(), r.w()) } else { (r.w(), r.h()) };
        let at = |line: i32, along: i32| if across { shot.at(r.left + along, r.top + line) } else { shot.at(r.left + line, r.top + along) };
        let plain = |line: i32, samples: i32, mut allowed: i32| {
            // stops at the first few that are not
            for i in 0..samples {
                let along = ((2 * i as i64 + 1) * length as i64 / (2 * samples as i64)) as i32;
                if !alike(at(line, along), ground, 2) {
                    if allowed == 0 {
                        return false;
                    }
                    allowed -= 1;
                }
            }
            true
        };
        let open = |line: i32, along: i32| alike(at(line, along), ground, 2);
        for line in 1..lines - 1 {
            if (open(line, 0) || open(line, length - 1)) && plain(line, 24, 11) && plain(line, length, length / 2) {
                return true;
            }
        }
    }
    false
}

/// Takes off the thin line that the program draws around an artboard. A line is one colour for most of its length, whatever
/// lies across it, and plainly different from what is behind it.
fn without_outline(shot: &Image, r: &Rect) -> Rect {
    // (same, apart) of 112
    let count = |side: i32, inward: i32, colour: Argb| {
        let length = if side < 2 { r.w() } else { r.h() };
        let (mut same, mut apart) = (0, 0);
        for i in 8..120 {
            let along = (2 * i + 1) * length / 256;
            if !alike(on(shot, r, side, along, inward), colour, 10) {
                continue;
            }
            same += 1;
            apart += !alike(on(shot, r, side, along, inward + 1), colour, 8) as i32;
        }
        (same, apart)
    };
    let mut thick = [0i32; 4];
    let (mut sides, mut most) = (0, 0);
    let mut line = 0;
    for side in 0..4 {
        for inward in (0..=3).rev() {
            for part in 1..=5 {
                if thick[side as usize] != 0 {
                    break;
                }
                let colour = on(shot, r, side, part * (if side < 2 { r.w() } else { r.h() }) / 6, inward);
                let (same, apart) = count(side, inward, colour);
                if same < 67 || apart * 10 < same * 7 {
                    continue;
                }
                thick[side as usize] = inward + 1;
                line = colour;
                most = most.max(inward + 1);
                sides += 1;
            }
        }
    }
    if sides >= 2 {
        // then the others have it too, though most of it may be hidden
        for side in 0..4 {
            for inward in (0..most).rev() {
                if thick[side as usize] != 0 {
                    break;
                }
                let (same, apart) = count(side, inward, line);
                if same >= 16 && apart * 10 >= same * 7 {
                    thick[side as usize] = inward + 1;
                }
            }
        }
    }
    rect(r.left + thick[2], r.top + thick[0], r.right - thick[3], r.bottom - thick[1])
}

pub fn close(a: &Rect, b: &Rect, slack: i32) -> bool {
    (a.left - b.left).abs() <= slack && (a.top - b.top).abs() <= slack && (a.right - b.right).abs() <= slack && (a.bottom - b.bottom).abs() <= slack
}

/// The artboards and pictures in part of the frozen screen, the largest first. For programs that have such things.
pub fn frames(shot: &Image, pane: Rect) -> Vec<Rect> {
    let pane = pane.clip(&bx(0, 0, shot.w, shot.h));
    let mut frames: Vec<Rect> = Vec::new();
    if pane.w() < 2 * SMALLEST || pane.h() < 2 * SMALLEST {
        return frames;
    }
    let mut looks = Vec::new();
    for ground in grounds(shot, &pane) {
        let inner = reach(shot, &pane, ground);
        looks.push((if inner.pixels() * 2 >= pane.pixels() { inner } else { pane }, ground));
    }
    let whole = pane;
    let mut canvases: Vec<Rect> = Vec::new();
    for (pane, ground) in looks {
        let before = frames.len();
        let edges = edges_on(shot, &pane, ground);
        let (top, bottom, left, right) = (Lines::new(&edges.top), Lines::new(&edges.bottom), Lines::new(&edges.left), Lines::new(&edges.right));
        // Two opposite corners make a rectangle, whichever two. Artwork that runs over the edge can hide the others.
        let mut corners: [Vec<Point>; 4] = Default::default(); // top left, bottom right, top right, bottom left
        for t in &edges.top {
            for l in &edges.left {
                if (t.from - l.line).abs() <= NEAR && reaches(l, t.line) {
                    corners[0].push(point(l.line, t.line));
                }
            }
            for r in &edges.right {
                if (t.to - r.line).abs() <= NEAR && reaches(r, t.line) {
                    corners[2].push(point(r.line, t.line));
                }
            }
        }
        for b in &edges.bottom {
            for r in &edges.right {
                if (b.to - r.line).abs() <= NEAR && reaches(r, b.line) {
                    corners[1].push(point(r.line, b.line));
                }
            }
            for l in &edges.left {
                if (b.from - l.line).abs() <= NEAR && reaches(l, b.line) {
                    corners[3].push(point(l.line, b.line));
                }
            }
        }
        for kind in &mut corners {
            kind.truncate(MOST);
        }

        let mut found: Vec<(Rect, f64)> = Vec::new();
        let mut consider = |r: Rect, sure: bool| {
            if r.w() < SMALLEST || r.h() < SMALLEST {
                return;
            }
            let (t, b) = (top.covered(r.top, r.left, r.right), bottom.covered(r.bottom, r.left, r.right));
            let (l, e) = (left.covered(r.left, r.top, r.bottom), right.covered(r.right, r.top, r.bottom));
            // Where it runs out of sight there is nothing to see. Of the rest, something may hide a part.
            let (mut seen, mut sides) = (0.0, 0);
            for (covered, cut) in [(t, r.top == 0), (b, r.bottom == pane.h()), (l, r.left == 0), (e, r.right == pane.w())] {
                if !cut {
                    seen += covered;
                    sides += 1;
                }
            }
            if seen < sides as f64 * (match sides {
                    0 | 1 => 0.95, // little to go by, so it has to be plain
                    2 => 0.8,
                    _ => 0.625,
                }) {
                return;
            }
            let r = r.shift(pane.left, pane.top);
            if close(&r, &pane, 6) || !filled(shot, &r, ground) {
                return;
            }
            // A guess at the last side is no use where the corners have told already: that was a toolbar lying over it.
            let shared = |f: &Rect| [f.left - r.left, f.top - r.top, f.right - r.right, f.bottom - r.bottom].iter().filter(|d| d.abs() <= 2).count();
            if !sure && found.iter().any(|f| shared(&f.0) >= 3) {
                return;
            }
            for f in found.iter_mut() {
                if close(&f.0, &r, 4) {
                    if t + b + l + e > f.1 {
                        *f = (r, t + b + l + e);
                    }
                    return;
                }
            }
            if split(shot, &r, ground) {
                return;
            }
            found.push((r, t + b + l + e));
        };
        for a in &corners[0] {
            for b in &corners[1] {
                consider(rect(a.x, a.y, b.x, b.y), true);
            }
        }
        for a in &corners[2] {
            for b in &corners[3] {
                consider(rect(b.x, a.y, a.x, b.y), true);
            }
        }
        // With both corners of one end hidden, say by the names of the next row, the other end and any line across will do.
        let lines = |kind: &[Piece]| {
            let mut all: Vec<i32> = kind.iter().map(|p| p.line).collect();
            all.sort_unstable();
            all.dedup();
            all
        };
        let (tops, bottoms, lefts, rights) = (lines(&edges.top), lines(&edges.bottom), lines(&edges.left), lines(&edges.right));
        let half = |side: &Lines, line: i32, from: i32, to: i32| to - from >= SMALLEST && side.covered(line, from, to) >= 0.5;
        for a in &corners[0] {
            for b in corners[2].iter().filter(|b| (a.y - b.y).abs() <= 1 && b.x - a.x >= SMALLEST) {
                for &y in bottoms.iter().filter(|&&y| y - a.y >= SMALLEST && half(&bottom, y, a.x, b.x)) {
                    consider(rect(a.x, a.y, b.x, y), false);
                }
            }
            for b in corners[3].iter().filter(|b| (a.x - b.x).abs() <= 1 && b.y - a.y >= SMALLEST) {
                for &x in rights.iter().filter(|&&x| x - a.x >= SMALLEST && half(&right, x, a.y, b.y)) {
                    consider(rect(a.x, a.y, x, b.y), false);
                }
            }
        }
        for a in &corners[1] {
            for b in corners[3].iter().filter(|b| (a.y - b.y).abs() <= 1 && a.x - b.x >= SMALLEST) {
                for &y in tops.iter().filter(|&&y| a.y - y >= SMALLEST && half(&top, y, b.x, a.x)) {
                    consider(rect(b.x, y, a.x, a.y), false);
                }
            }
            for b in corners[2].iter().filter(|b| (a.x - b.x).abs() <= 1 && a.y - b.y >= SMALLEST) {
                for &x in lefts.iter().filter(|&&x| a.x - x >= SMALLEST && half(&left, x, b.y, a.y)) {
                    consider(rect(x, b.y, a.x, a.y), false);
                }
            }
        }
        for f in &found {
            let r = without_outline(shot, &f.0);
            if !frames.iter().any(|other| close(other, &r, 4)) {
                frames.push(r);
            }
        }
        // Seen from the bars around it, the canvas itself looks like one big picture. It is one if it has the grey of a canvas,
        // and either fills the panel or holds several artboards.
        let grey = alike(ground, (ground & 0xFF) * 0x010101, 0) && ground != 0 && ground != 0xFFFFFF;
        let held = frames[before..].iter().filter(|r| r.pixels() * 100 >= pane.pixels()).count();
        if grey && pane != whole && (held >= 3 || (held > 0 && close(&pane, &whole, BARS))) {
            canvases.push(pane);
        }
    }
    frames.retain(|r| !canvases.iter().any(|c| r.clip(c).pixels() * 10 >= c.pixels() * 9));
    frames.sort_by_key(|r| -r.pixels());
    frames
}

pub fn canvas_of(window: HWND) -> Canvas {
    const PROGRAMS: [(&str, Canvas); 8] = [
        ("Illustrator.exe", Canvas::Artboards),
        ("Photoshop.exe", Canvas::Artboards),
        ("InDesign.exe", Canvas::Artboards),
        ("Adobe Premiere Pro.exe", Canvas::Preview),
        ("AfterFX.exe", Canvas::Preview),
        ("Adobe Media Encoder.exe", Canvas::Preview),
        ("Resolve.exe", Canvas::Preview),
        ("CapCut.exe", Canvas::Preview),
    ];
    let name = program_of(window);
    PROGRAMS.iter().find(|p| name.eq_ignore_ascii_case(p.0)).map_or(Canvas::None, |p| p.1)
}
