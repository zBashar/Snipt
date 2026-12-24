//! Finds e-mail addresses and phone numbers in a line of text, so they can be covered before a picture is shared.
//! When in doubt it says yes: covering too much is one click to undo, showing too much is not.
//! The text is in Windows' own units, as the recogniser hands it over.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub from: usize,
    pub to: usize,
}

const fn c(ch: char) -> u16 {
    ch as u16
}

fn ascii(ch: u16) -> bool {
    (c('a')..=c('z')).contains(&ch) || (c('A')..=c('Z')).contains(&ch) || (c('0')..=c('9')).contains(&ch)
}

/// 0 to 9 in Western or either kind of Arabic digits, or -1.
fn digit(ch: u16) -> i32 {
    match ch {
        0x30..=0x39 => ch as i32 - 0x30,
        0x0660..=0x0669 => ch as i32 - 0x0660,
        0x06F0..=0x06F9 => ch as i32 - 0x06F0,
        _ => -1,
    }
}

fn dash(ch: u16) -> bool {
    ch == c('-') || (0x2010..=0x2015).contains(&ch) || ch == 0x2212
}

/// Digits side by side.
#[derive(Clone, Copy)]
struct Digits {
    from: usize,
    to: usize,
    value: i32,
}
impl Digits {
    fn len(&self) -> usize {
        self.to - self.from
    }
}

fn looks_like_date(r: &[Digits]) -> bool {
    let year = |x: &Digits| (x.len() == 4 && x.value >= 1300 && x.value <= 2199) || x.len() == 2; // Hijri years as well
    let part = |x: &Digits, most: i32| x.len() <= 2 && x.value >= 1 && x.value <= most;
    (r[0].len() == 4 && year(&r[0]) && part(&r[1], 12) && part(&r[2], 31)) || (year(&r[2]) && ((part(&r[0], 31) && part(&r[1], 12)) || (part(&r[0], 12) && part(&r[1], 31))))
}

fn find_emails(t: &[u16], found: &mut Vec<Span>) {
    let name = |ch: u16| ascii(ch) || ch == c('.') || ch == c('_') || ch == c('%') || ch == c('+') || ch == c('-') || ch == c('\'') || ch > 0x00BF;
    for i in 0..t.len() {
        if t[i] != c('@') && t[i] != 0x00A9 && t[i] != 0xFF20 {
            continue; // small @ signs are sometimes read as ©
        }
        let (mut a, mut b) = (i, i + 1);
        if a > 1 && t[a - 1] == c(' ') && name(t[a - 2]) && t[i] == c('@') && b < t.len() {
            a -= 1; // "someone @ example.com"
        }
        let left = a;
        while a > 0 && name(t[a - 1]) {
            a -= 1;
        }
        if b + 1 < t.len() && t[b] == c(' ') && t[i] == c('@') && a < left {
            b += 1;
        }
        let right = b;
        while b < t.len() && name(t[b]) {
            b += 1;
        }
        if a == left || b - right < 3 {
            continue;
        }
        let whole = t[right + 1..b].contains(&c('.'));
        if !whole && (left != i || right != i + 1 || t[i] != c('@')) {
            continue; // spaced out or misread, and no dot either
        }
        found.push(Span { from: a, to: b });
    }
}

fn find_phones(t: &[u16], found: &mut Vec<Span>) {
    let mut runs: Vec<Digits> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if digit(t[i]) < 0 {
            i += 1;
            continue;
        }
        let mut r = Digits { from: i, to: i, value: 0 };
        while r.to < t.len() && digit(t[r.to]) >= 0 {
            if r.to - r.from < 9 {
                r.value = r.value * 10 + digit(t[r.to]);
            }
            r.to += 1;
        }
        runs.push(r);
        i = r.to;
    }
    // What stands between two groups of digits: at most a few of these, and nothing else
    let joined = |a: &Digits, b: &Digits| b.from - a.to <= 3 && t[a.to..b.from].iter().all(|&ch| ch == c(' ') || ch == c('.') || ch == c('(') || ch == c(')') || ch == c('/') || ch == 0x00A0 || dash(ch));
    let separator = |a: &Digits, b: &Digits, ch: char| b.from - a.to == 1 && (t[a.to] == c(ch) || (ch == '-' && dash(t[a.to])));

    let n = runs.len();
    let mut taken = vec![false; n]; // dates and network addresses are not phone numbers
    for i in 0..n.saturating_sub(2) {
        for ch in ['-', '/', '.'] {
            if separator(&runs[i], &runs[i + 1], ch) && separator(&runs[i + 1], &runs[i + 2], ch) && looks_like_date(&runs[i..]) && (i == 0 || !separator(&runs[i - 1], &runs[i], ch)) && (i + 3 >= n || !separator(&runs[i + 2], &runs[i + 3], ch)) {
                taken[i] = true;
                taken[i + 1] = true;
                taken[i + 2] = true;
            }
        }
        if i + 3 >= n {
            continue;
        }
        let mut address = i + 4 >= n || !separator(&runs[i + 3], &runs[i + 4], '.');
        address &= i == 0 || !separator(&runs[i - 1], &runs[i], '.');
        for k in i..i + 4 {
            address &= runs[k].len() <= 3 && runs[k].value < 256 && (k == i + 3 || separator(&runs[k], &runs[k + 1], '.'));
        }
        if address {
            taken[i..i + 4].fill(true);
        }
    }

    let plus = |r: &Digits| (r.from > 0 && t[r.from - 1] == c('+')) || (r.from > 1 && t[r.from - 1] == c('(') && t[r.from - 2] == c('+'));
    let mut i = 0;
    while i < n {
        if taken[i] {
            i += 1;
            continue;
        }
        let mut last = i;
        while last + 1 < n && !taken[last + 1] && joined(&runs[last], &runs[last + 1]) && !plus(&runs[last + 1]) {
            last += 1;
        }
        let mut digits: i32 = runs[i..=last].iter().map(|r| r.len() as i32).sum();
        if digits > 15 {
            // two numbers next to each other: end the first one at the first space that can be its end
            let mut sum = 0;
            let mut k = i;
            while k < last {
                sum += runs[k].len() as i32;
                if !(sum < 8 || sum > 15 || !t[runs[k].to..runs[k + 1].from].contains(&c(' '))) {
                    last = k;
                    digits = sum;
                }
                k += 1;
            }
        }
        let (first, end) = (runs[i], runs[last]);
        let international = plus(&first) || (first.len() >= 10 && digit(t[first.from]) == 0 && digit(t[first.from + 1]) == 0);
        let alone = i == last;
        let mut phone = (8..=15).contains(&digits);
        if international {
            phone = (7..=15).contains(&digits);
        }
        if alone && !international && digits == 8 {
            // may be a date without separators
            let (year, month, day) = (first.value / 10000, first.value / 100 % 100, first.value % 100);
            if (1900..2100).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day) {
                phone = false;
            }
        }
        if !alone && !international {
            // 555-0199, and otherwise not a list of small numbers: "12 40 7 183 20 61"
            if digits == 7 && last == i + 1 && first.len() == 3 && separator(&first, &end, '-') {
                phone = true;
            }
            let longest = runs[i..=last].iter().map(|r| r.len()).max().unwrap_or(0);
            let pairs = digits == 10 && last - i == 4 && digit(t[first.from]) == 0; // 01 23 45 67 89
            if longest < 3 && !pairs {
                phone = false;
            }
            if runs[i + 1..=last].iter().any(|r| r.len() == 1) {
                phone = false;
            }
        }
        // Part of something longer: a word, a price, a decimal, a web address
        let (mut from, to) = (first.from, end.to);
        if from > 0 && (ascii(t[from - 1]) || t[from - 1] == c('_') || t[from - 1] == c('#') || t[from - 1] == c('$') || t[from - 1] == 0x20AC || t[from - 1] == 0x00A3) {
            phone = false;
        }
        if to < t.len() && (ascii(t[to]) || t[to] == c('_') || t[to] == c('%')) {
            phone = false;
        }
        if to + 1 < t.len() && (t[to] == c(',') || t[to] == c(':')) && digit(t[to + 1]) >= 0 {
            phone = false;
        }
        if from > 1 && (t[from - 1] == c(',') || t[from - 1] == c(':')) && digit(t[from - 2]) >= 0 {
            phone = false;
        }
        if phone {
            while from > 0 && (t[from - 1] == c('+') || t[from - 1] == c('(')) {
                from -= 1;
            }
            found.push(Span { from, to });
        }
        i = last + 1;
    }
}

/// Where its e-mail addresses and phone numbers are.
pub fn private_spans(text: &[u16]) -> Vec<Span> {
    let mut found = Vec::new();
    find_emails(text, &mut found);
    let mut phones = Vec::new();
    find_phones(text, &mut phones);
    for p in phones {
        if !found.iter().any(|e| p.from < e.to && e.from < p.to) {
            found.push(p);
        }
    }
    found.sort_by_key(|s| s.from);
    found
}
