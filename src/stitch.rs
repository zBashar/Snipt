//! Joins the frames of a scrolling page into one tall image. Pure arithmetic, no Windows calls, so it can be tested alone.
//!
//! Each frame is cut into eight vertical bands and every row of every band gets a hash. The scroll distance is the shift
//! that lines up the most hashes between two frames. Voting by band means a moving scrollbar, a video or a blinking caret
//! spoils one band instead of the whole match, and blank rows never vote because they match anything.
use crate::base::*;

const BANDS: usize = 8;
pub const LOST: i32 = -1;
pub const STILL: i32 = 0;

#[derive(Clone, Copy)]
struct Mark {
    hash: u64,
    blank: bool,
}

pub struct Stitcher {
    w: usize,
    h: usize,
    page: Vec<Argb>,
    last: Vec<Mark>,
}

impl Stitcher {
    pub fn new(frame: &[Argb], width: i32, height: i32) -> Stitcher {
        let mut s = Stitcher { w: width as usize, h: height as usize, page: frame[..width as usize * height as usize].to_vec(), last: Vec::new() };
        s.last = s.scan(frame);
        s
    }

    fn scan(&self, frame: &[Argb]) -> Vec<Mark> {
        let mut marks = Vec::with_capacity(self.h * BANDS);
        for y in 0..self.h {
            let row = &frame[y * self.w..(y + 1) * self.w];
            for band in 0..BANDS {
                let (from, to) = (self.w * band / BANDS, self.w * (band + 1) / BANDS);
                let mut hash = 1469598103934665603u64;
                let mut blank = true;
                for x in from..to {
                    let p = row[x] & 0xFFFFFF;
                    hash = (hash ^ p as u64).wrapping_mul(1099511628211);
                    blank = blank && p == (row[from] & 0xFFFFFF);
                }
                marks.push(Mark { hash, blank });
            }
        }
        marks
    }

    /// Rows gained, STILL or LOST.
    pub fn add(&mut self, frame: &[Argb], expected: i32) -> i32 {
        let now = self.scan(frame);
        let h = self.h as i32;
        let same = |before: i32, after: i32, band: usize| self.last[before as usize * BANDS + band].hash == now[after as usize * BANDS + band].hash;

        // Rows that did not move: sticky headers and footers, or the whole frame when the page has ended.
        let mut fixed = vec![false; self.h];
        let mut changed = 0;
        for y in 0..h {
            let alike = (0..BANDS).filter(|&band| same(y, y, band)).count();
            changed += BANDS - alike;
            fixed[y as usize] = alike >= BANDS - 1;
        }
        if changed <= self.h * BANDS / 200 {
            return STILL;
        }
        let (mut header, mut footer) = (0i32, 0i32);
        while header < h && fixed[header as usize] {
            header += 1;
        }
        while footer < h - header && fixed[(h - 1 - footer) as usize] {
            footer += 1;
        }

        let mut best = 0;
        let mut best_score = 0.0f64;
        let bottom = h - footer;
        let room = bottom - header;
        let needed = 12.max(room / 20);
        for shift in 1..room - 8 {
            let (mut votes, mut matches) = (0, 0);
            let mut y = header;
            while y + shift < bottom {
                for band in 0..BANDS {
                    if now[y as usize * BANDS + band].blank {
                        continue;
                    }
                    votes += 1;
                    matches += same(y + shift, y, band) as i32;
                }
                y += 1;
            }
            if votes < needed {
                continue;
            }
            let mut score = matches as f64 / votes as f64;
            // Repeating content such as a list can line up in several places. The usual step settles a near tie.
            if expected > 0 {
                score -= 0.04 * 1.0f64.min((shift - expected).abs() as f64 / expected as f64);
            }
            if score > best_score + 1e-9 {
                best_score = score;
                best = shift;
            }
        }
        if best_score < 0.5 {
            // Nothing lines up. If nearly everything is where it was, it did not move: a scrollbar redrew itself, or a title bar
            // changed colour because its window gained or lost the keyboard.
            let moved = h - fixed.iter().filter(|&&f| f).count() as i32;
            return if moved <= h / 8 { STILL } else { LOST };
        }

        // Drop the old footer, then append the new rows with the footer back under them.
        self.page.truncate(self.page.len() - footer as usize * self.w);
        self.page.extend_from_slice(&frame[(bottom - best) as usize * self.w..self.h * self.w]);
        self.last = now;
        best
    }

    /// Where in the page this frame was: its first row. Nothing when it is not in it. Rows that stay in place while the page
    /// scrolls differ, so half of the rest is enough.
    pub fn find(&self, frame: &[Argb]) -> Option<i32> {
        let marks = |rows: &[Argb]| -> Vec<Option<u64>> {
            rows.chunks_exact(self.w)
                .map(|row| {
                    // without the right end, where a scroll bar moves
                    let row = &row[..self.w * 7 / 8];
                    let plain = row.iter().all(|p| p & 0xFFFFFF == row[0] & 0xFFFFFF);
                    (!plain).then(|| row.iter().fold(1469598103934665603u64, |hash, p| (hash ^ (p & 0xFFFFFF) as u64).wrapping_mul(1099511628211)))
                })
                .collect()
        };
        let (page, frame) = (marks(&self.page), marks(frame));
        let telling = frame.iter().flatten().count();
        if telling < 8 || page.len() < frame.len() {
            return None;
        }
        let (count, at) = (0..=page.len() - frame.len()).map(|at| (frame.iter().enumerate().filter(|(y, m)| m.is_some() && page[at + y] == **m).count(), at)).max_by_key(|&(count, at)| (count, std::cmp::Reverse(at)))?;
        (count * 2 > telling).then_some(at as i32)
    }

    pub fn height(&self) -> i32 {
        (self.page.len() / self.w) as i32
    }

    pub fn to_image(&self) -> Image {
        let mut image = Image::new(self.w as i32, self.height());
        for (to, from) in image.px.iter_mut().zip(&self.page) {
            *to = from | 0xFF000000;
        }
        image
    }
}
