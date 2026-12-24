//! Reads QR codes in a picture, on this PC, with nothing but the picture. All sizes and correction levels, any angle,
//! light on dark as well as dark on light, and several codes at once.
use crate::base::*;
use std::sync::OnceLock;
use windows::Win32::Globalization::{CP_UTF8, MB_ERR_INVALID_CHARS, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};

/// The picture in black and white.
struct Bits {
    w: i32,
    h: i32,
    dark: Vec<u8>,
}
impl Bits {
    fn at(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h && self.dark[y as usize * self.w as usize + x as usize] != 0
    }
}

/// One of the three big squares.
#[derive(Clone, Copy)]
struct Finder {
    x: f32,
    y: f32,
    module: f32,
    hits: i32,
}

// ---------------------------------------------------------------- the standard's tables

// L M Q H
const CHECK_PER_BLOCK: [[i8; 40]; 4] = [
    [7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28],
    [13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
];
const BLOCK_COUNT: [[i8; 40]; 4] = [
    [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    [1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49],
    [1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68],
    [1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81],
];

/// Data and correction together.
fn codewords(version: i32) -> i32 {
    let mut modules = (16 * version + 128) * version + 64;
    if version >= 2 {
        let n = version / 7 + 2;
        modules -= (25 * n - 10) * n - 55;
        if version >= 7 {
            modules -= 36;
        }
    }
    modules / 8
}

fn alignment_centres(version: i32) -> Vec<i32> {
    if version < 2 {
        return Vec::new();
    }
    let n = version / 7 + 2;
    let step = if version == 32 { 26 } else { (version * 4 + n * 2 + 1) / (n * 2 - 2) * 2 };
    let mut at = vec![6; n as usize];
    let mut p = version * 4 + 10;
    for i in (1..n as usize).rev() {
        at[i] = p;
        p -= step;
    }
    at
}

// ---------------------------------------------------------------- error correction, over GF(256)

struct Field {
    power: [u8; 512],
    logarithm: [u8; 256],
}
impl Field {
    fn new() -> Field {
        let mut f = Field { power: [0; 512], logarithm: [0; 256] };
        let mut x = 1usize;
        for i in 0..255 {
            f.power[i] = x as u8;
            f.power[i + 255] = x as u8;
            f.logarithm[x] = i as u8;
            x <<= 1;
            if x & 256 != 0 {
                x ^= 0x11D;
            }
        }
        f.power[510] = 1;
        f.power[511] = 1;
        f
    }
    fn times(&self, a: u8, b: u8) -> u8 {
        if a != 0 && b != 0 { self.power[self.logarithm[a as usize] as usize + self.logarithm[b as usize] as usize] } else { 0 }
    }
    fn over(&self, a: u8, b: u8) -> u8 {
        if a != 0 { self.power[self.logarithm[a as usize] as usize + 255 - self.logarithm[b as usize] as usize] } else { 0 }
    }
}

/// Repairs one block where it stands. False when too much of it is wrong.
fn repair(block: &mut [u8], check: usize) -> bool {
    static FIELD: OnceLock<Field> = OnceLock::new();
    let f = FIELD.get_or_init(Field::new);
    let n = block.len();
    let syndromes = |block: &[u8], s: &mut [u8]| {
        let mut clean = true;
        for i in 0..check {
            let mut sum = 0u8;
            for &b in block {
                sum = f.times(sum, f.power[i]) ^ b;
            }
            s[i] = sum;
            clean &= sum == 0;
        }
        clean
    };
    let mut s = vec![0u8; check];
    if syndromes(block, &mut s) {
        return true;
    }

    // Berlekamp-Massey: the shortest polynomial that explains the syndromes has its roots where the errors are
    let mut found = vec![0u8; check + 1];
    let mut before = vec![0u8; check + 1];
    found[0] = 1;
    before[0] = 1;
    let (mut errors, mut gap) = (0usize, 1usize);
    let mut scale = 1u8;
    for i in 0..check {
        let mut off = s[i];
        for j in 1..=errors {
            off ^= f.times(found[j], s[i - j]);
        }
        if off == 0 {
            gap += 1;
            continue;
        }
        let was = found.clone();
        let factor = f.over(off, scale);
        for j in gap..=check {
            found[j] ^= f.times(factor, before[j - gap]);
        }
        if 2 * errors > i {
            gap += 1;
            continue;
        }
        errors = i + 1 - errors;
        before = was;
        scale = off;
        gap = 1;
    }
    if errors * 2 > check {
        return false;
    }
    let mut value = vec![0u8; check]; // syndromes times locator
    for i in 0..check {
        for j in 0..=i.min(errors) {
            value[i] ^= f.times(found[j], s[i - j]);
        }
    }
    let mut fixed = 0;
    for place in 0..n {
        // counted from the end of the block
        let back = f.power[(255 - place % 255) % 255];
        let (mut sum, mut slope, mut top, mut x) = (0u8, 0u8, 0u8, 1u8);
        for j in 0..=errors {
            sum ^= f.times(found[j], x);
            if j & 1 != 0 {
                slope ^= f.times(found[j], x);
            }
            x = f.times(x, back);
        }
        if sum != 0 {
            continue;
        }
        x = 1;
        for v in value.iter() {
            top ^= f.times(*v, x);
            x = f.times(x, back);
        }
        if slope == 0 {
            return false;
        }
        // The locator's slope is in powers one lower than its place, which the division by x puts right
        block[n - 1 - place] ^= f.over(top, slope);
        fixed += 1;
    }
    fixed == errors && syndromes(block, &mut s)
}

// ---------------------------------------------------------------- from modules to words

#[derive(Clone)]
struct Grid {
    size: i32,
    dark: Vec<u8>,
}
impl Grid {
    fn at(&self, x: i32, y: i32) -> bool {
        self.dark[y as usize * self.size as usize + x as usize] != 0
    }
}

fn from_bytes(bytes: &[u8], page: u32) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let strict = if page == CP_UTF8 { MB_ERR_INVALID_CHARS } else { MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0) };
    unsafe {
        let n = MultiByteToWideChar(page, strict, bytes, None);
        if n <= 0 {
            return if page == CP_UTF8 { from_bytes(bytes, 1252) } else { String::new() };
        }
        let mut text = vec![0u16; n as usize];
        MultiByteToWideChar(page, strict, bytes, Some(&mut text));
        String::from_utf16_lossy(&text)
    }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    ok: bool,
}
impl Reader<'_> {
    fn take(&mut self, n: i32) -> i32 {
        let mut v = 0;
        for _ in 0..n {
            if self.at >= self.data.len() * 8 {
                self.ok = false;
                return 0;
            }
            v = v << 1 | (self.data[self.at / 8] >> (7 - self.at % 8) & 1) as i32;
            self.at += 1;
        }
        v
    }
}

fn words(data: &[u8], version: i32) -> Option<String> {
    let mut r = Reader { data, at: 0, ok: true };
    let all = data.len() * 8;
    let wide = if version < 10 { 0 } else if version < 27 { 1 } else { 2 };
    let mut text = String::new();
    let mut bytes: Vec<u8> = Vec::new(); // kept together: one character may be split between two segments
    let mut page = CP_UTF8;
    macro_rules! flush {
        () => {
            text += &from_bytes(&bytes, page);
            bytes.clear();
        };
    }
    while r.ok && all - r.at >= 4 {
        let kind = r.take(4);
        match kind {
            0 => break,
            1 => {
                // digits, three to every ten bits
                flush!();
                let mut n = r.take([10, 12, 14][wide]);
                while n > 0 && r.ok {
                    let digits = n.min(3);
                    let v = r.take(if digits == 3 { 10 } else if digits == 2 { 7 } else { 4 });
                    text += &format!("{:0width$}", v, width = digits as usize);
                    n -= 3;
                }
            }
            2 => {
                const LETTERS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
                flush!();
                let mut n = r.take([9, 11, 13][wide]);
                while n > 0 && r.ok {
                    let v = r.take(if n > 1 { 11 } else { 6 });
                    if v >= (if n > 1 { 45 * 45 } else { 45 }) {
                        return None;
                    }
                    if n > 1 {
                        text.push(LETTERS[(v / 45) as usize] as char);
                    }
                    text.push(LETTERS[(v % 45) as usize] as char);
                    n -= 2;
                }
            }
            4 => {
                let mut n = r.take(if wide > 0 { 16 } else { 8 });
                while n > 0 && r.ok {
                    bytes.push(r.take(8) as u8);
                    n -= 1;
                }
            }
            8 => {
                flush!();
                let mut pairs = Vec::new();
                let mut n = r.take([8, 10, 12][wide]);
                while n > 0 && r.ok {
                    let v = r.take(13);
                    let joined = v / 0xC0 << 8 | v % 0xC0;
                    let code = joined + if joined < 0x1F00 { 0x8140 } else { 0xC140 };
                    pairs.push((code >> 8) as u8);
                    pairs.push(code as u8);
                    n -= 1;
                }
                text += &from_bytes(&pairs, 932);
            }
            7 => {
                // which alphabet the bytes that follow are in
                flush!();
                let mut v = r.take(8);
                if v & 0x80 != 0 {
                    v = if v & 0x40 != 0 { (v & 0x1F) << 16 | r.take(16) } else { (v & 0x3F) << 8 | r.take(8) };
                }
                page = match v {
                    20 => 932,
                    8 => 28596,
                    24 => 1256,
                    1 | 3 => 1252,
                    _ => CP_UTF8,
                };
            }
            3 => _ = r.take(16), // one of several codes that belong together
            9 => _ = r.take(8),
            5 => {}
            _ => return None,
        }
    }
    flush!();
    (r.ok && !text.is_empty()).then_some(text)
}

fn decode(g: &Grid) -> Option<String> {
    let size = g.size;
    let version = (size - 17) / 4;
    // The level and mask, written twice and well protected
    const FIRST: [(i32, i32); 15] = [(8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8), (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8)];
    let (mut one, mut two, mut best, mut format) = (0u32, 0u32, 99, 0u32);
    for i in 0..15 {
        one |= (g.at(FIRST[i].0, FIRST[i].1) as u32) << i;
        two |= ((if i < 8 { g.at(size - 1 - i as i32, 8) } else { g.at(8, size - 15 + i as i32) }) as u32) << i;
    }
    for candidate in 0..32u32 {
        let mut rest = candidate;
        for _ in 0..10 {
            rest = rest << 1 ^ (rest >> 9) * 0x537;
        }
        let code = (candidate << 10 | rest) ^ 0x5412;
        for read in [one, two] {
            let wrong = (read ^ code).count_ones();
            if wrong < best {
                best = wrong;
                format = candidate;
            }
        }
    }
    if best > 3 {
        return None;
    }
    let level = [1, 0, 3, 2][(format >> 3) as usize];
    let mask = format & 7;

    let n = size as usize;
    let mut fixed = vec![0u8; n * n]; // the parts that never carry data
    let mut mark = |x: i32, y: i32, w: i32, h: i32| {
        for v in y..y + h {
            for u in x..x + w {
                fixed[v as usize * n + u as usize] = 1;
            }
        }
    };
    mark(0, 0, 9, 9);
    mark(size - 8, 0, 8, 9);
    mark(0, size - 8, 9, 8);
    mark(6, 0, 1, size);
    mark(0, 6, size, 1);
    if version >= 7 {
        mark(size - 11, 0, 3, 6);
        mark(0, size - 11, 6, 3);
    }
    let centres = alignment_centres(version);
    for &a in &centres {
        for &b in &centres {
            if !((a == 6 && b == 6) || (a == 6 && b == size - 7) || (a == size - 7 && b == 6)) {
                mark(a - 2, b - 2, 5, 5);
            }
        }
    }

    let mut raw = vec![0u8; codewords(version) as usize];
    let mut bit = 0usize;
    let mut right = size - 1;
    while right >= 1 {
        // two columns at a time, up and down in turn
        if right == 6 {
            right = 5;
        }
        for i in 0..size {
            for j in 0..2 {
                let x = right - j;
                let y = if (right + 1) & 2 != 0 { i } else { size - 1 - i };
                if fixed[y as usize * n + x as usize] != 0 || bit >= raw.len() * 8 {
                    continue;
                }
                let flip = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                if g.at(x, y) != flip {
                    raw[bit / 8] |= 0x80 >> (bit % 8);
                }
                bit += 1;
            }
        }
        right -= 2;
    }

    let blocks = BLOCK_COUNT[level][version as usize - 1] as usize;
    let check = CHECK_PER_BLOCK[level][version as usize - 1] as usize;
    let total = raw.len();
    let short_ones = blocks - total % blocks;
    let short_data = total / blocks - check;
    let mut parts: Vec<Vec<u8>> = vec![Vec::new(); blocks];
    let mut at = 0;
    for i in 0..=short_data {
        for (b, part) in parts.iter_mut().enumerate() {
            if i < short_data || b >= short_ones {
                part.push(raw[at]);
                at += 1;
            }
        }
    }
    for _ in 0..check {
        for part in parts.iter_mut() {
            part.push(raw[at]);
            at += 1;
        }
    }
    let mut data = Vec::new();
    for part in &mut parts {
        if !repair(part, check) {
            return None;
        }
        data.extend_from_slice(&part[..part.len() - check]);
    }
    words(&data, version)
}

// ---------------------------------------------------------------- finding them

/// way 0: one level for everything, 1: whatever is around decides.
fn threshold(grey: &[u8], w: i32, h: i32, way: i32) -> Bits {
    let (wu, hu) = (w as usize, h as usize);
    let mut out = Bits { w, h, dark: vec![0u8; wu * hu] };
    if way == 0 {
        let mut counts = [0i64; 256];
        let all = wu as i64 * hu as i64;
        let (mut sum, mut below, mut darker) = (0i64, 0i64, 0i64);
        for &v in grey {
            counts[v as usize] += 1;
        }
        for (i, c) in counts.iter().enumerate() {
            sum += i as i64 * c;
        }
        let mut best = -1.0f64;
        let mut level = 127;
        for i in 0..255 {
            // Otsu: the split that leaves the two sides furthest apart
            below += counts[i];
            darker += i as i64 * counts[i];
            if below == 0 || below == all {
                continue;
            }
            let gap = darker as f64 / below as f64 - (sum - darker) as f64 / (all - below) as f64;
            let score = gap * gap * below as f64 * (all - below) as f64;
            if score > best {
                best = score;
                level = i;
            }
        }
        for (d, &v) in out.dark.iter_mut().zip(grey) {
            *d = (v as usize <= level) as u8;
        }
        return out;
    }
    let reach = 12.max(w.min(h) / 12);
    let mut sums = vec![0u32; (wu + 1) * (hu + 1)];
    for y in 0..hu {
        let mut row = 0u32;
        for x in 0..wu {
            row = row.wrapping_add(grey[y * wu + x] as u32);
            sums[(y + 1) * (wu + 1) + x + 1] = sums[y * (wu + 1) + x + 1].wrapping_add(row);
        }
    }
    for y in 0..h {
        for x in 0..w {
            let (x0, x1, y0, y1) = (0.max(x - reach) as usize, w.min(x + reach + 1) as usize, 0.max(y - reach) as usize, h.min(y + reach + 1) as usize);
            let sum = sums[y1 * (wu + 1) + x1].wrapping_sub(sums[y0 * (wu + 1) + x1]).wrapping_sub(sums[y1 * (wu + 1) + x0]).wrapping_add(sums[y0 * (wu + 1) + x0]);
            out.dark[y as usize * wu + x as usize] = ((grey[y as usize * wu + x as usize] as u64 * (x1 - x0) as u64 * (y1 - y0) as u64 * 100) < sum as u64 * 92) as u8;
        }
    }
    out
}

/// Dark, light, three dark, light, dark. Answers the size of one dot.
fn proportions(run: &[i32; 5]) -> Option<f32> {
    if run.iter().any(|&r| r == 0) {
        return None;
    }
    let all: i32 = run.iter().sum();
    if all < 7 {
        return None;
    }
    let module = all as f32 / 7.0;
    let slack = module * 0.6 + 0.35;
    if [0, 1, 3, 4].iter().any(|&i| (run[i] as f32 - module).abs() > slack) {
        return None;
    }
    ((run[2] as f32 - 3.0 * module).abs() <= 2.0 * slack).then_some(module)
}

/// Walks from the middle of a square along one direction, both ways. Gives back how far off centre it was, and the size of a dot.
fn across(b: &Bits, x: f32, y: f32, dx: i32, dy: i32, expected: f32) -> Option<(f32, f32)> {
    let mut run = [0i32; 5];
    let (cx, cy) = (x as i32, y as i32);
    let most = (expected * 6.0) as i32 + 3;
    let (mut back, mut forth) = (0, 1);
    if !b.at(cx, cy) {
        return None;
    }
    while back < most && b.at(cx - back * dx, cy - back * dy) {
        run[2] += 1;
        back += 1;
    }
    let start = back;
    while back < 2 * most && !b.at(cx - back * dx, cy - back * dy) && run[1] < most {
        run[1] += 1;
        back += 1;
    }
    while back < 2 * most && b.at(cx - back * dx, cy - back * dy) && run[0] < most {
        run[0] += 1;
        back += 1;
    }
    while forth < most && b.at(cx + forth * dx, cy + forth * dy) {
        run[2] += 1;
        forth += 1;
    }
    let end = forth;
    while forth < 2 * most && !b.at(cx + forth * dx, cy + forth * dy) && run[3] < most {
        run[3] += 1;
        forth += 1;
    }
    while forth < 2 * most && b.at(cx + forth * dx, cy + forth * dy) && run[4] < most {
        run[4] += 1;
        forth += 1;
    }
    let module = proportions(&run)?;
    let mut shift = (end - start) as f32 / 2.0 + 0.5 - (if dx != 0 { x - cx as f32 } else { y - cy as f32 }); // to the middle of the run
    if dx != 0 && dy != 0 {
        shift = 0.0;
    }
    // turned by 45 degrees, one direction measures half of the other
    (module > expected * 0.4 && module < expected * 2.4).then_some((shift, module))
}

fn finders(b: &Bits) -> Vec<Finder> {
    let mut found: Vec<Finder> = Vec::new();
    let step = if b.h > 1500 { 2 } else { 1 };
    let mut y = 0;
    while y < b.h {
        let mut run = [0i32; 5];
        let mut at = 0;
        let row = &b.dark[y as usize * b.w as usize..(y as usize + 1) * b.w as usize];
        let mut check = |run: &[i32; 5], end: i32| {
            let Some(module) = proportions(run) else { return };
            let mut x = end as f32 - run[4] as f32 - run[3] as f32 - run[2] as f32 / 2.0;
            let mut yy = y as f32 + 0.5;
            let Some((down, tall)) = across(b, x, yy, 0, 1, module) else { return };
            yy += down;
            let Some((shift, other)) = across(b, x, yy, 1, 0, module) else { return };
            x += shift;
            let module = (other + tall) / 2.0;
            // Squares inside squares keep these proportions along any line through the middle, which ordinary dots rarely do
            if across(b, x, yy, 1, 1, module).is_none() || across(b, x, yy, 1, -1, module).is_none() {
                return;
            }
            for f in found.iter_mut() {
                if (f.x - x).abs() < 2.0 * module && (f.y - yy).abs() < 2.0 * module {
                    let hits = f.hits as f32;
                    f.x = (f.x * hits + x) / (hits + 1.0);
                    f.y = (f.y * hits + yy) / (hits + 1.0);
                    f.module = (f.module * hits + module) / (hits + 1.0);
                    f.hits += 1;
                    return;
                }
            }
            found.push(Finder { x, y: yy, module, hits: 1 });
        };
        // run holds the last five stretches; it is only looked at when the newest one is dark
        for x in 0..=b.w {
            let dark = x < b.w && row[x as usize] != 0;
            if dark == ((at & 1) == 0) && x < b.w {
                run[4] += 1;
                continue;
            }
            if (at & 1) == 0 {
                check(&run, x);
            }
            run.copy_within(1..5, 0);
            run[4] = 1;
            at += 1;
        }
        y += step;
    }
    found.retain(|f| (f.hits * step) as f32 >= 2f32.max(f.module * 0.8));
    found.sort_by_key(|f| -f.hits);
    found.truncate(48);
    found
}

/// From modules to pixels, seen at an angle if need be.
struct Lens {
    m: [f64; 8],
}
impl Lens {
    /// The four corners of any quadrilateral determine it.
    fn from(grid: &[Pt; 4], seen: &[Pt; 4]) -> Option<Lens> {
        let mut a = [[0f64; 9]; 8];
        for i in 0..4 {
            let (x, y, u, v) = (grid[i].x as f64, grid[i].y as f64, seen[i].x as f64, seen[i].y as f64);
            a[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
            a[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
        }
        for c in 0..8 {
            let mut pivot = c;
            for r in c + 1..8 {
                if a[r][c].abs() > a[pivot][c].abs() {
                    pivot = r;
                }
            }
            if a[pivot][c].abs() < 1e-9 {
                return None;
            }
            a.swap(c, pivot);
            for r in 0..8 {
                if r == c {
                    continue;
                }
                let k = a[r][c] / a[c][c];
                for i in c..9 {
                    a[r][i] -= k * a[c][i];
                }
            }
        }
        let mut m = [0f64; 8];
        for i in 0..8 {
            m[i] = a[i][8] / a[i][i];
        }
        Some(Lens { m })
    }
    fn at(&self, x: f64, y: f64) -> Pt {
        let m = &self.m;
        let k = m[6] * x + m[7] * y + 1.0;
        pt(((m[0] * x + m[1] * y + m[2]) / k) as f32, ((m[3] * x + m[4] * y + m[5]) / k) as f32)
    }
}

/// The little square near the fourth corner. Its middle dot has light all around it and dark around that.
fn find_small(b: &Bits, guess: Pt, module: f32) -> Option<Pt> {
    let reach = (module * 5.0) as i32 + 2;
    let mut best = 1e9f32;
    let mut centre = None;
    let (gx, gy) = (guess.x as i32, guess.y as i32);
    for y in gy - reach..=gy + reach {
        for x in gx - reach..=gx + reach {
            if !b.at(x, y) || (b.at(x - 1, y) && b.at(x, y - 1) && x > gx - reach && y > gy - reach) {
                continue; // start at edges only
            }
            let (mut sum_x, mut sum_y, mut count) = (0i32, 0i32, 0i32);
            let (mut left, mut right, mut top, mut bottom) = (x, x, y, y);
            let most = (module * module * 3.0) as i32 + 6;
            let mut todo = vec![(x, y)];
            let mut seen = todo.clone();
            while count <= most {
                // the whole dark patch this belongs to
                let Some(p) = todo.pop() else { break };
                sum_x += p.0;
                sum_y += p.1;
                count += 1;
                left = left.min(p.0);
                right = right.max(p.0);
                top = top.min(p.1);
                bottom = bottom.max(p.1);
                for n in [(p.0 - 1, p.1), (p.0 + 1, p.1), (p.0, p.1 - 1), (p.0, p.1 + 1)] {
                    if b.at(n.0, n.1) && !seen.contains(&n) {
                        seen.push(n);
                        todo.push(n);
                    }
                }
            }
            if count > most || (count as f32) < module * module * 0.3 || (right - left + 1) as f32 > module * 2.2 + 1.0 || (bottom - top + 1) as f32 > module * 2.2 + 1.0 {
                continue;
            }
            let c = pt(sum_x as f32 / count as f32 + 0.5, sum_y as f32 / count as f32 + 0.5);
            let mut ring = 0;
            for i in 0..8 {
                let angle = i as f32 * 0.785398;
                let (dx, dy) = (angle.cos(), angle.sin());
                let reach_out = if i & 1 != 0 { 1.414 } else { 1.0 };
                if !b.at((c.x + dx * module * reach_out) as i32, (c.y + dy * module * reach_out) as i32) {
                    ring += 1;
                }
                if b.at((c.x + dx * module * 2.0 * reach_out) as i32, (c.y + dy * module * 2.0 * reach_out) as i32) {
                    ring += 1;
                }
            }
            let away = (c.x - guess.x).hypot(c.y - guess.y) + (16 - ring) as f32 * module;
            if ring >= 13 && away < best {
                best = away;
                centre = Some(c);
            }
        }
    }
    centre
}

fn attempt(b: &Bits, corner: &Finder, over: &Finder, down: &Finder, until: u64) -> Option<String> {
    let width = (over.x - corner.x).hypot(over.y - corner.y);
    let height = (down.x - corner.x).hypot(down.y - corner.y);
    // A square seen along the rows of the picture looks wider the more it is turned
    let (c, s) = ((over.x - corner.x).abs() / width, (over.y - corner.y).abs() / width);
    let turned = c.max(s);
    let module = (corner.module + over.module + down.module) / 3.0 * turned;
    let about = (((width + height) / 2.0 / module + 7.0 - 17.0) / 4.0).round() as i32;
    for off in [0i32, 1, -1, 2, -2, 3, -3] {
        let version = about + off;
        if !(1..=40).contains(&version) || off.abs() > 1 + about / 8 {
            continue;
        }
        let size = version * 4 + 17;
        let sz = size as f32;
        let cell = (width + height) / 2.0 / (sz - 7.0);
        let fourth = pt(over.x + down.x - corner.x, over.y + down.y - corner.y);
        let mut lenses: Vec<Lens> = Vec::new();
        let squares = [pt(corner.x, corner.y), pt(over.x, over.y), pt(down.x, down.y)];
        let mut lens = |at: f32, seen: Pt| {
            if let Some(l) = Lens::from(&[pt(3.5, 3.5), pt(sz - 3.5, 3.5), pt(3.5, sz - 3.5), pt(at, at)], &[squares[0], squares[1], squares[2], seen]) {
                lenses.push(l);
            }
        };
        // Seen from the side, what is further away is smaller. The three known squares tell how much, and so where the fourth corner is.
        let (near0, near1, near2) = (1.0 / corner.module, 1.0 / over.module, 1.0 / down.module);
        let near3 = (near1 + near2 - near0).max(near0 * 0.3);
        let leaning = pt((near1 * over.x + near2 * down.x - near0 * corner.x) / near3, (near1 * over.y + near2 * down.y - near0 * corner.y) / near3);
        let leans = (leaning.x - fourth.x).hypot(leaning.y - fourth.y) > cell;
        for guessing in 0..(if leans { 2 } else { 1 }) {
            let end = if guessing != 0 { leaning } else { fourth };
            let inward = 3.0 / (sz - 7.0);
            let guess = pt(end.x - (over.x - corner.x) * inward - (down.x - corner.x) * inward, end.y - (over.y - corner.y) * inward - (down.y - corner.y) * inward);
            if version >= 2 {
                if let Some(spot) = find_small(b, guess, cell) {
                    lens(sz - 6.5, spot);
                }
            }
        }
        if leans {
            lens(sz - 3.5, leaning);
        }
        lens(sz - 3.5, fourth);
        // Small codes have little to go by when seen at an angle, so the fourth corner is looked for around where it should be
        if version <= 6 {
            let mut ring = 0.8f32;
            while ring < 4.0 {
                for i in 0..12 {
                    lens(sz - 3.5, pt(fourth.x + ring * cell * (i as f32 * 0.5236).cos(), fourth.y + ring * cell * (i as f32 * 0.5236).sin()));
                }
                ring += 0.8;
            }
        }
        let n = size as usize;
        for l in &lenses {
            if ticks() > until {
                return None;
            }
            let mut g = Grid { size, dark: vec![0u8; n * n] };
            for y in 0..size {
                for x in 0..size {
                    const SPOTS: [(f64, f64); 5] = [(0.5, 0.5), (0.3, 0.5), (0.7, 0.5), (0.5, 0.3), (0.5, 0.7)];
                    let mut dark = 0;
                    for spot in SPOTS {
                        // the same single-precision sums as the first Snipt made
                        let p = l.at((x as f32 + spot.0 as f32) as f64, (y as f32 + spot.1 as f32) as f64);
                        dark += b.at(p.x.floor() as i32, p.y.floor() as i32) as i32;
                    }
                    g.dark[y as usize * n + x as usize] = (dark >= 3) as u8;
                }
            }
            let mut regular = 0;
            for i in 8..size - 8 {
                regular += (g.at(i, 6) == (i % 2 == 0)) as i32 + (g.at(6, i) == (i % 2 == 0)) as i32; // the dotted lines
            }
            if regular * 4 < (size - 16) * 2 * 3 {
                continue;
            }
            if let Some(text) = decode(&g) {
                return Some(text);
            }
            let mut mirrored = g.clone(); // seen from behind, or in a mirror
            for y in 0..n {
                for x in 0..n {
                    mirrored.dark[y * n + x] = g.dark[x * n + y];
                }
            }
            if let Some(text) = decode(&mirrored) {
                return Some(text);
            }
        }
    }
    None
}

fn look(b: &Bits, until: u64) -> Vec<String> {
    struct Three {
        corner: usize,
        across: usize,
        down: usize,
        score: f32,
    }
    let found = finders(b);
    let mut sets: Vec<Three> = Vec::new();
    let n = found.len();
    for i in 0..n {
        for j in 0..n {
            for k in j + 1..n {
                if i == j || i == k {
                    continue;
                }
                let (a, p, q) = (&found[i], &found[j], &found[k]);
                let little = a.module.min(p.module).min(q.module);
                let large = a.module.max(p.module).max(q.module);
                if large > little * 1.7 {
                    continue;
                }
                let (ux, uy, vx, vy) = (p.x - a.x, p.y - a.y, q.x - a.x, q.y - a.y);
                let (u, v) = (ux.hypot(uy), vx.hypot(vy));
                // 14 dots apart at least, and a dot measures 1.4 times its size when turned by 45 degrees
                if u.min(v) < 8.0 * little || u.max(v) > u.min(v) * 1.7 {
                    continue;
                }
                let square = (ux * vx + uy * vy).abs() / (u * v);
                if square > 0.45 {
                    continue;
                }
                let score = square + (u.max(v) / u.min(v) - 1.0) + (large / little - 1.0) + (u + v) / 4.0 / large / 170.0;
                if ux * vy - uy * vx > 0.0 {
                    sets.push(Three { corner: i, across: j, down: k, score });
                } else {
                    sets.push(Three { corner: i, across: k, down: j, score });
                }
            }
        }
    }
    sets.sort_by(|a, c| a.score.partial_cmp(&c.score).unwrap_or(std::cmp::Ordering::Equal));
    sets.truncate(400);
    let mut codes: Vec<(Pt, String)> = Vec::new();
    let mut used = vec![false; n];
    for s in &sets {
        if used[s.corner] || used[s.across] || used[s.down] {
            continue;
        }
        let Some(text) = attempt(b, &found[s.corner], &found[s.across], &found[s.down], until) else { continue };
        used[s.corner] = true;
        used[s.across] = true;
        used[s.down] = true;
        codes.push((pt(found[s.corner].x, found[s.corner].y), text));
    }
    // top to bottom
    codes.sort_by(|a, c| if (a.0.y - c.0.y).abs() > 40.0 { a.0.y.partial_cmp(&c.0.y) } else { a.0.x.partial_cmp(&c.0.x) }.unwrap_or(std::cmp::Ordering::Equal));
    let mut texts: Vec<String> = Vec::new();
    for code in codes {
        if !texts.contains(&code.1) {
            texts.push(code.1);
        }
    }
    texts
}

/// Every QR code in it, from top to bottom.
pub fn read_codes(image: &Image) -> Vec<String> {
    if image.w < 21 || image.h < 21 {
        return Vec::new();
    }
    // Tiny codes get room: a dot that is one or two pixels wide is too coarse to measure.
    let times = if (image.w as i64 * image.h as i64) < 1500000 { 2 } else { 1 };
    let (w, h) = (image.w * times, image.h * times);
    let mut grey = vec![0u8; w as usize * h as usize];
    for y in 0..h {
        let from = image.row(y / times);
        let to = &mut grey[y as usize * w as usize..(y as usize + 1) * w as usize];
        for x in 0..w as usize {
            let p = from[x / times as usize];
            to[x] = ((((p >> 16) & 255) * 77 + ((p >> 8) & 255) * 150 + (p & 255) * 29) >> 8) as u8;
        }
    }
    let until = ticks() + 2500; // someone is waiting for text that may be all there is
    for way in 0..2 {
        let mut bits = threshold(&grey, w, h, way);
        for turn in 0..2 {
            if turn != 0 {
                for d in &mut bits.dark {
                    *d = (*d == 0) as u8; // light on dark
                }
            }
            let texts = look(&bits, until);
            if !texts.is_empty() {
                return texts;
            }
        }
    }
    Vec::new()
}
