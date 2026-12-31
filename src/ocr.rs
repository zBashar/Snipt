//! Reading text with the recogniser built into Windows. It runs on this PC; the picture is never sent anywhere, and nothing read is kept.
use crate::base::*;
use crate::private::private_spans;
use crate::surface::reads_right_to_left;
use crate::{WM_PRIVATE, WM_TEXT_READY, main_window};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::System::UserProfile::GlobalizationPreferences;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{HSTRING, Result};

/// Screen text is small. Doubling it makes the recogniser noticeably more accurate.
fn double(input: &Image) -> Image {
    let mut out = Image::new(input.w * 2, input.h * 2);
    for y in 0..out.h {
        let y0 = 0.max((y - 1) / 2);
        let y1 = (input.h - 1).min(y0 + 1);
        let fy = if y == 0 { 0 } else if y & 1 != 0 { 1 } else { 3 };
        let (a, b) = (input.row(y0), input.row(y1));
        let w = out.w;
        let to = out.row_mut(y);
        for x in 0..w {
            let x0 = 0.max((x - 1) / 2);
            let x1 = (input.w - 1).min(x0 + 1);
            let fx = if x == 0 { 0 } else if x & 1 != 0 { 1 } else { 3 };
            let mut result = 0xFF000000;
            for shift in [0, 8, 16] {
                let part = |p: Argb| ((p >> shift) & 255) as i32;
                let top = part(a[x0 as usize]) * (4 - fx) + part(a[x1 as usize]) * fx;
                let bottom = part(b[x0 as usize]) * (4 - fx) + part(b[x1 as usize]) * fx;
                result |= (((top * (4 - fy) + bottom * fy) / 16) as Argb) << shift;
            }
            to[x as usize] = result;
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct SeenWord {
    pub x: f32,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Neither,
    Left,
    Right,
}

/// The recogniser lists words from left to right as they appear, which is backwards for Arabic. This puts them in the
/// order they are read, keeping an English name or a "Windows 11" inside an Arabic sentence the right way round.
pub fn reading_order(mut line: Vec<SeenWord>) -> String {
    let kind = |text: &str| {
        if reads_right_to_left(text) {
            Kind::Right
        } else if text.chars().any(|c| c.is_alphabetic()) {
            Kind::Left
        } else {
            Kind::Neither
        }
    };
    line.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    let mut balance = 0;
    for w in &line {
        let size = w.text.encode_utf16().count() as i32;
        balance += match kind(&w.text) {
            Kind::Right => size,
            Kind::Left => -size,
            Kind::Neither => 0,
        };
    }
    let arabic = balance > 0;

    // Group the words that run against the sentence, flip each group, then flip the whole line if it is Arabic.
    let mut groups: Vec<Vec<String>> = Vec::new();
    let mut previous = Kind::Neither;
    for w in &line {
        let k = kind(&w.text);
        let joins = !groups.is_empty() && (if arabic { previous == Kind::Left && k != Kind::Right } else { previous == Kind::Right && k == Kind::Right });
        if joins {
            groups.last_mut().unwrap().push(w.text.clone());
        } else {
            groups.push(vec![w.text.clone()]);
        }
        if !joins || k != Kind::Neither {
            previous = k;
        }
    }
    if arabic {
        groups.reverse();
    } else {
        for g in &mut groups {
            g.reverse();
        }
    }

    let mut text = String::new();
    let ideograph = |c: char| ('\u{3040}'..='\u{30FF}').contains(&c) || ('\u{3400}'..='\u{9FFF}').contains(&c);
    for word in groups.iter().flatten() {
        let Some(first) = word.chars().next() else { continue };
        if let Some(last) = text.chars().last() {
            if !(ideograph(last) && ideograph(first)) {
                text.push(' '); // Chinese and Japanese do not space words
            }
        }
        text += word;
    }
    text
}

fn recognise(bitmap: &SoftwareBitmap, engine: &OcrEngine) -> Result<(String, i32)> {
    let mut text = String::new();
    let mut score = 0;
    for line in engine.RecognizeAsync(bitmap)?.join()?.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let said = word.Text()?.to_string_lossy();
            let letters = said.chars().filter(|c| c.is_alphanumeric()).count() as i32;
            if letters > 1 {
                score += letters; // the wrong language tends to give scattered single letters
            }
            words.push(SeenWord { x: word.BoundingRect()?.X, text: said });
        }
        if !text.is_empty() {
            text += "\r\n";
        }
        text += &reading_order(words);
    }
    Ok((text, score))
}

/// The recogniser takes pictures up to `limit` a side. A larger one, like a long page, is read in pieces, cut where the
/// picture is quietest, so that no line of text is cut in two.
pub fn pieces(image: &Image, limit: i32) -> Vec<Rect> {
    let cuts = |length: i32, busy: &dyn Fn(i32) -> u32| {
        let mut at = vec![0];
        let mut from = 0;
        while length - from > limit {
            let best = (from + limit * 3 / 4..=from + limit).min_by_key(|&i| (busy(i), -i)).unwrap_or(from + limit);
            at.push(best);
            from = best;
        }
        at.push(length);
        at
    };
    let changes = |a: Argb, b: Argb| (((a >> 8) & 255) as i32 - ((b >> 8) & 255) as i32).abs() > 24;
    let rows = cuts(image.h, &|y| image.row(y).windows(2).filter(|p| changes(p[0], p[1])).count() as u32);
    let columns = cuts(image.w, &|x| (1..image.h).filter(|&y| changes(image.row(y - 1)[x as usize], image.row(y)[x as usize])).count() as u32);
    rows.windows(2).flat_map(|r| columns.windows(2).map(|c| rect(c[0], r[0], c[1], r[1])).collect::<Vec<_>>()).collect()
}

/// One piece of the picture, ready for the recogniser.
struct Piece<'a> {
    bitmap: &'a SoftwareBitmap,
    /// Which one, how much larger than the picture it is, and where in the picture it lies.
    number: usize,
    zoom: f32,
    at: Rect,
}

/// Hands the picture to each of the user's own languages in turn, so English and Arabic both work without a menu.
/// Answers how many languages could read at all.
fn for_each_language(image: &Image, mut read: impl FnMut(&Piece, &OcrEngine) -> Result<()>) -> Result<i32> {
    let mut engines = Vec::new();
    for tag in GlobalizationPreferences::Languages()? {
        if let Ok(engine) = Language::CreateLanguage(&tag).and_then(|language| OcrEngine::TryCreateFromLanguage(&language)) {
            engines.push(engine);
        }
    }
    if engines.is_empty() {
        for language in OcrEngine::AvailableRecognizerLanguages()? {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
                engines.push(engine);
            }
        }
    }
    engines.truncate(4);
    if engines.is_empty() {
        return Ok(0);
    }

    let limit = OcrEngine::MaxImageDimension()? as i32;
    let list = pieces(image, limit);
    for (number, &at) in list.iter().enumerate() {
        let cut = if list.len() > 1 { crop(image, at) } else { None };
        let mut part = cut.as_ref().unwrap_or(image);
        let doubled;
        let mut zoom = 1.0;
        if part.w * 2 <= limit && part.h * 2 <= limit && (part.w as i64 * part.h as i64) < 4000000 {
            doubled = double(part);
            part = &doubled;
            zoom = 2.0;
        }
        let writer = DataWriter::new()?;
        writer.WriteBytes(part.bytes())?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, part.w, part.h, BitmapAlphaMode::Premultiplied)?;
        for engine in &engines {
            read(&Piece { bitmap: &bitmap, number, zoom, at }, engine)?;
        }
    }
    Ok(engines.len() as i32)
}

/// Keeps the best reading of each piece. Nothing when no language of this Windows can read.
pub fn read_text(image: &Image) -> Result<Option<String>> {
    let mut best: Vec<(String, i32)> = Vec::new();
    let tried = for_each_language(image, |piece, engine| {
        let read = recognise(piece.bitmap, engine)?;
        match best.get_mut(piece.number) {
            None => best.push(read),
            Some(known) if read.1 > known.1 => *known = read,
            _ => {}
        }
        Ok(())
    })?;
    let read: Vec<String> = best.into_iter().map(|b| b.0).filter(|t| !t.is_empty()).collect();
    Ok((tried > 0).then(|| read.join("\r\n")))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Read {
    Text,
    NoLanguage,
    Code,
}

/// Text, or what a QR code says. Answers with WM_TEXT_READY, lParam: a String, wParam: Read.
pub fn read_text_async(image: ImageRef) {
    let tell = Win::of(main_window());
    std::thread::spawn(move || {
        let mut text = crate::qr::read_codes(&image).join("\r\n");
        let mut what = Read::Code;
        if text.is_empty() {
            what = Read::Text;
            unsafe {
                _ = RoInitialize(RO_INIT_MULTITHREADED);
                match read_text(&image) {
                    Ok(Some(read)) => text = read,
                    _ => what = Read::NoLanguage,
                }
                RoUninitialize();
            }
        }
        tell.send(WM_TEXT_READY, what as usize, text);
    });
}

// ---------------------------------------------------------------- what should not be shared

#[derive(Default, Debug)]
pub struct PrivateAreas {
    pub missing: bool,
    pub ticket: i32,
    pub areas: Vec<Rect>,
}

/// Every language is asked and everything any of them finds counts, because missing one is worse than covering too much.
fn find_private(image: &Image, result: &mut PrivateAreas) -> Result<()> {
    let (w, h) = (image.w, image.h);
    let tried = for_each_language(image, |piece, engine| {
        let zoom = piece.zoom;
        for line in engine.RecognizeAsync(piece.bitmap)?.join()?.Lines()? {
            let mut words: Vec<(usize, usize, windows::Foundation::Rect)> = Vec::new();
            let mut text: Vec<u16> = Vec::new();
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                // Columns of a table are not one number, so a wide gap counts as several spaces
                if let Some(last) = words.last() {
                    let gap = r.X - (last.2.X + last.2.Width) > r.Height * 0.9;
                    text.extend(std::iter::repeat_n(b' ' as u16, if gap { 4 } else { 1 }));
                }
                let said: HSTRING = word.Text()?;
                words.push((text.len(), text.len() + said.len(), r));
                text.extend_from_slice(&said);
            }
            for s in private_spans(&text) {
                let (mut left, mut top, mut right, mut bottom) = (1e9f32, 1e9f32, 0f32, 0f32);
                for (from, to, r) in &words {
                    if *to <= s.from || *from >= s.to {
                        continue;
                    }
                    left = left.min(r.X);
                    top = top.min(r.Y);
                    right = right.max(r.X + r.Width);
                    bottom = bottom.max(r.Y + r.Height);
                }
                if right <= left {
                    continue;
                }
                let slack = (bottom - top) * 0.25; // letters like g and @ reach outside the box they are given
                let r = rect(((left - slack) / zoom).floor() as i32, ((top - slack) / zoom).floor() as i32, ((right + slack) / zoom).ceil() as i32, ((bottom + slack) / zoom).ceil() as i32).shift(piece.at.left, piece.at.top).clip(&bx(0, 0, w, h));
                // found in another language already
                let same = result.areas.iter_mut().find(|known| {
                    let both = known.clip(&r);
                    !both.empty() && both.pixels() * 2 > known.pixels().min(r.pixels())
                });
                match same {
                    Some(known) => *known = known.join(&r),
                    None => result.areas.push(r),
                }
            }
        }
        Ok(())
    })?;
    result.missing = tried == 0;
    Ok(())
}

/// Answers with WM_PRIVATE, lParam: PrivateAreas.
pub fn find_private_async(who: HWND, image: ImageRef, ticket: i32) {
    let who = Win::of(who);
    std::thread::spawn(move || {
        let mut result = PrivateAreas { ticket, ..Default::default() };
        unsafe {
            _ = RoInitialize(RO_INIT_MULTITHREADED);
            if find_private(&image, &mut result).is_err() {
                result.missing = true;
            }
            RoUninitialize();
        }
        who.send(WM_PRIVATE, 0, result);
    });
}
