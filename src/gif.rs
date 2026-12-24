//! Turns a short recording into a GIF that repeats.
use crate::backdrop::shrink_to;
use crate::base::*;
use crate::late;
use crate::output::copy_file_path;
use crate::popups::*;
use crate::settings::settings;
use crate::words::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, w};

/// At most a minute, 960 pixels, and a picture every 5 hundredths of a second.
pub const GIF_SECONDS: i64 = 60;
pub const GIF_LONGEST: i32 = 960;
pub const GIF_STEP: i64 = 5;

// ---------------------------------------------------------------- the file

fn word(out: &mut Vec<u8>, v: i32) {
    out.push(v as u8);
    out.push((v >> 8) as u8);
}

#[derive(Clone, Copy, Default)]
struct Bin {
    count: u32,
    r: u32,
    g: u32,
    b: u32,
}
#[derive(Clone, Copy)]
struct Colour {
    at: usize,
    c: [u8; 3],
    count: u32,
}
#[derive(Clone, Copy)]
struct Group {
    from: usize,
    to: usize,
    axis: usize,
    worth: f64,
}

fn bin(p: Argb) -> usize {
    ((p >> 9 & 0x7C00) | (p >> 6 & 0x3E0) | (p >> 3 & 0x1F)) as usize
}

/// Only what changes is stored, each time with the colours that part needs. That keeps files small and colours close.
pub struct GifWriter {
    file: HANDLE,
    w: i32,
    h: i32,
    wait: i32,
    bytes: i64,
    fine: bool,
    first: bool,
    /// What the last pictures added up to.
    drawn: Vec<Argb>,
    out: Vec<u8>,
    /// The latest picture, kept back until it is known how long it stays, and where in it that goes.
    held: Vec<u8>,
    held_wait: usize,
    bins: Vec<Bin>,
    index: Vec<u8>,
    keys: Vec<i32>,
    codes: Vec<i32>,
}

impl Default for GifWriter {
    fn default() -> Self {
        GifWriter { file: INVALID_HANDLE_VALUE, w: 0, h: 0, wait: 0, bytes: 0, fine: false, first: true, drawn: Vec::new(), out: Vec::new(), held: Vec::new(), held_wait: 0, bins: Vec::new(), index: Vec::new(), keys: Vec::new(), codes: Vec::new() }
    }
}

impl Drop for GifWriter {
    fn drop(&mut self) {
        self.close();
    }
}

impl GifWriter {
    pub fn open(&mut self, path: &str, width: i32, height: i32) -> bool {
        let Ok(file) = (unsafe { CreateFileW(PCWSTR(wide(path).as_ptr()), GENERIC_WRITE.0, FILE_SHARE_MODE(0), None, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, None) }) else { return false };
        self.file = file;
        self.w = width;
        self.h = height;
        self.fine = true;
        self.drawn = vec![0; (width * height) as usize];
        self.out.extend_from_slice(b"GIF89a");
        word(&mut self.out, width);
        word(&mut self.out, height);
        self.out.extend_from_slice(&[0x70, 0, 0]);
        self.out.extend_from_slice(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01"); // repeats for ever
        self.out.extend_from_slice(&[0, 0, 0]);
        true
    }

    pub fn bytes(&self) -> i64 {
        self.bytes
    }

    fn flush(&mut self, all: bool) {
        if !all && self.out.len() < (1 << 20) {
            return;
        }
        let mut written = 0u32;
        self.fine = self.fine && (self.out.is_empty() || (unsafe { WriteFile(self.file, Some(&self.out), Some(&mut written), None) }.is_ok() && written as usize == self.out.len()));
        self.bytes += self.out.len() as i64;
        self.out.clear();
    }

    fn release(&mut self) {
        if self.held.is_empty() {
            return;
        }
        self.held[self.held_wait] = self.wait as u8;
        self.held[self.held_wait + 1] = (self.wait >> 8) as u8;
        self.out.append(&mut self.held);
        self.flush(false);
    }

    /// False if any of it could not be written.
    pub fn close(&mut self) -> bool {
        if self.file == INVALID_HANDLE_VALUE {
            return self.fine;
        }
        self.release();
        self.out.push(0x3B);
        self.flush(true);
        unsafe { _ = CloseHandle(self.file) };
        self.file = INVALID_HANDLE_VALUE;
        self.fine
    }

    /// hundredths: how long it stays.
    pub fn add(&mut self, picture: &[Argb], hundredths: i32) -> bool {
        if self.file == INVALID_HANDLE_VALUE {
            return false;
        }
        // Video leaves a faint shimmer on a still screen. Differences nobody can see are left out, measured from what is
        // really showing, so they cannot add up.
        const SLACK: i32 = 7;
        let (w, h) = (self.w as usize, self.h as usize);
        let mut changed = vec![0u8; w * h];
        let mut area = rect(self.w, self.h, 0, 0);
        let near = |a: Argb, b: Argb, shift: u32| ((a >> shift & 255) as i32 - (b >> shift & 255) as i32).abs() <= SLACK;
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let (a, b) = (picture[i], self.drawn[i]);
                if !self.first && near(a, b, 16) && near(a, b, 8) && near(a, b, 0) {
                    continue;
                }
                changed[i] = 1;
                self.drawn[i] = a;
                area = rect(area.left.min(x as i32), area.top.min(y as i32), area.right.max(x as i32 + 1), area.bottom.max(y as i32 + 1));
            }
        }
        if area.empty() {
            self.wait += hundredths;
            return self.fine;
        }
        self.release();
        self.wait = hundredths;
        self.first = false;
        self.encode(picture, area, &changed);
        self.fine
    }

    fn encode(&mut self, picture: &[Argb], area: Rect, changed: &[u8]) {
        let w = self.w as usize;
        // Colours are counted in 32 steps of red, green and blue, then split into 255 groups where they differ most.
        let bins = &mut self.bins;
        bins.clear();
        bins.resize(32768, Bin::default());
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                let i = y as usize * w + x as usize;
                if changed[i] == 0 {
                    continue;
                }
                let p = picture[i];
                let b = &mut bins[bin(p)];
                b.count += 1;
                b.r += p >> 16 & 255;
                b.g += p >> 8 & 255;
                b.b += p & 255;
            }
        }
        let mut colours: Vec<Colour> = Vec::new();
        for (i, b) in bins.iter().enumerate() {
            if b.count > 0 {
                colours.push(Colour { at: i, c: [(b.r / b.count) as u8, (b.g / b.count) as u8, (b.b / b.count) as u8], count: b.count });
            }
        }
        let measure = |colours: &[Colour], from: usize, to: usize| {
            let mut g = Group { from, to, axis: 0, worth: 0.0 };
            for axis in 0..3 {
                let (mut n, mut sum, mut squares) = (0f64, 0f64, 0f64);
                for c in &colours[from..to] {
                    let (v, k) = (c.c[axis] as f64, c.count as f64);
                    n += k;
                    sum += v * k;
                    squares += v * v * k;
                }
                let worth = (squares - sum * sum / n) * [1.1, 1.4, 0.7][axis];
                if worth > g.worth {
                    g.worth = worth;
                    g.axis = axis;
                }
            }
            // Small areas in a colour of their own, a red dot or a link, must not drown in large ones
            let all: f64 = colours[from..to].iter().map(|c| c.count as f64).sum();
            g.worth /= all.sqrt();
            g
        };
        let mut groups = vec![measure(&colours, 0, colours.len())];
        while groups.len() < 255 {
            let mut widest = 0;
            for (i, g) in groups.iter().enumerate() {
                if g.worth > groups[widest].worth {
                    widest = i;
                }
            }
            let g = groups[widest];
            if g.to - g.from < 2 || g.worth.is_nan() || g.worth <= 0.0 {
                break;
            }
            colours[g.from..g.to].sort_by_key(|c| c.c[g.axis]);
            let (mut n, mut sum) = (0f64, 0f64);
            for c in &colours[g.from..g.to] {
                n += c.count as f64;
                sum += c.c[g.axis] as f64 * c.count as f64;
            }
            let mut middle = g.from + 1;
            while middle < g.to - 1 && colours[middle].c[g.axis] as f64 <= sum / n {
                middle += 1;
            }
            groups[widest] = measure(&colours, g.from, middle);
            groups.push(measure(&colours, middle, g.to));
        }
        let index = &mut self.index;
        index.clear();
        index.resize(32768, 0);
        let count = groups.len();
        let clear = count; // clear: leave what was there
        let mut depth = 2;
        while (1 << depth) < count + 1 {
            depth += 1;
        }
        let mut table = vec![0u8; 3 << depth];
        for (k, group) in groups.iter().enumerate() {
            let (mut n, mut sum) = (0u64, [0u64; 3]);
            for c in &colours[group.from..group.to] {
                let b = &bins[c.at];
                n += b.count as u64;
                sum[0] += b.r as u64;
                sum[1] += b.g as u64;
                sum[2] += b.b as u64;
                index[c.at] = k as u8;
            }
            for c in 0..3 {
                table[k * 3 + c] = ((sum[c] + n / 2) / n.max(1)) as u8;
            }
        }

        let held = &mut self.held;
        held.clear();
        held.extend_from_slice(&[0x21, 0xF9, 4, 0x05]); // stays in place, and one index is see-through
        self.held_wait = held.len();
        word(held, 0);
        held.extend_from_slice(&[clear as u8, 0, 0x2C]);
        word(held, area.left);
        word(held, area.top);
        word(held, area.w());
        word(held, area.h());
        held.push(0x80 | (depth as u8 - 1));
        held.extend_from_slice(&table);

        // LZW: repeats become single codes, and the codes grow a bit longer as more of them are known
        held.push(depth as u8);
        let restart = 1i32 << depth;
        let end = restart + 1;
        let (keys, codes) = (&mut self.keys, &mut self.codes);
        keys.clear();
        keys.resize(16384, -1);
        codes.resize(16384, 0);
        struct Bits<'a> {
            held: &'a mut Vec<u8>,
            block: usize,
            buffer: u32,
            filled: i32,
        }
        impl Bits<'_> {
            fn byte(&mut self, v: u8) {
                if self.held.len() - self.block == 256 {
                    self.held[self.block] = 255;
                    self.block = self.held.len();
                    self.held.push(0);
                }
                self.held.push(v);
            }
            fn put(&mut self, code: i32, bits: i32) {
                self.buffer |= (code as u32) << self.filled;
                self.filled += bits;
                while self.filled >= 8 {
                    self.byte(self.buffer as u8);
                    self.filled -= 8;
                    self.buffer >>= 8;
                }
            }
        }
        let block = held.len();
        held.push(0);
        let mut to = Bits { held, block, buffer: 0, filled: 0 };
        let (mut bits, mut next) = (depth as i32 + 1, end + 1);
        to.put(restart, bits);
        let mut prefix = -1i32;
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                let i = y as usize * w + x as usize;
                let v = if changed[i] != 0 { index[bin(picture[i])] as i32 } else { clear as i32 };
                if prefix < 0 {
                    prefix = v;
                    continue;
                }
                let key = prefix << 8 | v;
                let mut slot = ((key as u32).wrapping_mul(2654435761) >> 18) as usize;
                while keys[slot] != -1 && keys[slot] != key {
                    slot = (slot + 1) & 16383;
                }
                if keys[slot] == key {
                    prefix = codes[slot];
                    continue;
                }
                to.put(prefix, bits);
                prefix = v;
                if next < 4096 {
                    if next == (1 << bits) {
                        bits += 1;
                    }
                    keys[slot] = key;
                    codes[slot] = next;
                    next += 1;
                } else {
                    to.put(restart, bits);
                    keys.fill(-1);
                    bits = depth as i32 + 1;
                    next = end + 1;
                }
            }
        }
        to.put(prefix, bits);
        if next == (1 << bits) && bits < 12 {
            bits += 1;
        }
        to.put(end, bits);
        if to.filled > 0 {
            to.byte(to.buffer as u8);
        }
        let block = to.block;
        held[block] = (held.len() - block - 1) as u8;
        if held[block] != 0 {
            held.push(0);
        }
    }
}

// ---------------------------------------------------------------- from a recording

/// For the tests.
pub static PRETEND_NO_MEDIA: AtomicBool = AtomicBool::new(false);

pub fn has_media() -> bool {
    !PRETEND_NO_MEDIA.load(Relaxed) && late::has_media()
}

pub fn gif_size(video: Size, most: Size) -> Size {
    let mut k = 1f64;
    if most.w > 0 && most.h > 0 {
        k = k.min(most.w as f64 / video.w as f64).min(most.h as f64 / video.h as f64);
    }
    k = k.min(GIF_LONGEST as f64 / video.w.max(video.h) as f64);
    Size { w: 1.max((video.w as f64 * k).round() as i32), h: 1.max((video.h as f64 * k).round() as i32) }
}

/// How the decoder lays a picture out in memory. It rounds sizes up to whole blocks, and says so only once it has started.
#[derive(Default)]
struct PictureLayout {
    /// Of the memory.
    w: u32,
    h: u32,
    /// The part of it that is the picture.
    seen: Rect,
    /// Negative: from the bottom up.
    stride: i32,
}

impl PictureLayout {
    fn from(&mut self, kind: &IMFMediaType) -> bool {
        unsafe {
            let size = kind.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
            (self.w, self.h) = ((size >> 32) as u32, size as u32);
            self.stride = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(self.w * 4) as i32;
            self.seen = bx(0, 0, self.w as i32, self.h as i32);
            let mut area = MFVideoArea::default();
            let blob = std::slice::from_raw_parts_mut(&mut area as *mut _ as *mut u8, size_of::<MFVideoArea>());
            if kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, blob, None).is_ok() && area.Area.cx > 0 && area.Area.cy > 0 {
                self.seen = self.seen.clip(&bx(area.OffsetX.value as i32, area.OffsetY.value as i32, area.Area.cx, area.Area.cy));
            }
        }
        self.w > 0 && self.h > 0 && !self.seen.empty()
    }
}

/// Copies the picture out of a sample, however wide its rows are.
fn copy_out(sample: &IMFSample, layout: &PictureLayout, to: &mut Image) -> bool {
    unsafe {
        let Ok(buffer) = sample.ConvertToContiguousBuffer() else { return false };
        let mut data = std::ptr::null_mut::<u8>();
        let mut pitch = 0i32;
        let flat = buffer.cast::<IMF2DBuffer>().ok();
        let two = flat.as_ref().is_some_and(|f| f.Lock2D(&mut data, &mut pitch).is_ok()); // data is the top row, whichever way it runs
        if !two {
            let mut have = 0u32;
            if buffer.Lock(&mut data, None, Some(&mut have)).is_err() {
                return false;
            }
            let step = layout.stride.unsigned_abs() as u64;
            if step * layout.h as u64 > have as u64 {
                _ = buffer.Unlock();
                return false;
            }
            pitch = layout.stride;
            if pitch < 0 {
                data = data.add(step as usize * (layout.h as usize - 1));
            }
        }
        for y in 0..to.h {
            let from = data.offset(pitch as isize * (layout.seen.top + y) as isize + layout.seen.left as isize * 4);
            std::ptr::copy_nonoverlapping(from, to.row_mut(y).as_mut_ptr() as *mut u8, to.w as usize * 4);
        }
        match flat {
            Some(flat) if two => _ = flat.Unlock2D(),
            _ => _ = buffer.Unlock(),
        }
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GifResult {
    Done,
    Stopped,
    TooLong,
    Unreadable,
    Unwritable,
}

pub fn make_gif(video: &str, gif: &str, most: Size, percent: &AtomicI32, stop: &AtomicBool, bytes: Option<&AtomicI64>) -> GifResult {
    if !has_media() || late::mf_startup(true).is_err() {
        return GifResult::Unreadable;
    }
    let result = convert(video, gif, most, percent, stop, bytes);
    late::mf_shutdown();
    result
}

fn convert(video: &str, gif: &str, most: Size, percent: &AtomicI32, stop: &AtomicBool, bytes: Option<&AtomicI64>) -> GifResult {
    unsafe {
        let picture = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let Ok(how) = late::mf_attributes(1) else { return GifResult::Unreadable };
        _ = how.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
        let Ok(reader) = late::mf_source_reader(video, &how) else { return GifResult::Unreadable };
        let duration = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok().map_or(0, |length| {
            let inner = &length.Anonymous.Anonymous;
            if inner.vt.0 == 21 { inner.Anonymous.uhVal as i64 } else { 0 } // VT_UI8
        });
        let step = GIF_STEP * 100_000;
        if duration > (GIF_SECONDS + 1) * 10_000_000 {
            return GifResult::TooLong;
        }
        _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
        _ = reader.SetStreamSelection(picture, true);
        let Ok(want) = late::mf_media_type() else { return GifResult::Unreadable };
        _ = want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
        _ = want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32);
        if reader.SetCurrentMediaType(picture, None, &want).is_err() {
            return GifResult::Unreadable;
        }
        let Ok(got) = reader.GetCurrentMediaType(picture) else { return GifResult::Unreadable };
        let mut layout = PictureLayout::default();
        if !layout.from(&got) {
            return GifResult::Unreadable;
        }
        let whole = Size { w: layout.seen.w(), h: layout.seen.h() }; // what the file says it shows
        let size = gif_size(whole, most);
        let mut writer = GifWriter::default();
        if !writer.open(gif, size.w, size.h) {
            return GifResult::Unwritable;
        }
        let mut result = GifResult::Done;
        let mut frame = Image::new(whole.w, whole.h);
        let mut waiting: Option<Image> = None; // shown from its own slot until the next one
        let (mut slot, mut next) = (0i64, 0i64);
        loop {
            if stop.load(Relaxed) {
                result = GifResult::Stopped;
                break;
            }
            let (mut flags, mut at) = (0u32, 0i64);
            let mut sample: Option<IMFSample> = None;
            if reader.ReadSample(picture, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).is_err() || flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                result = GifResult::Unreadable;
                break;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                let fits = reader.GetCurrentMediaType(picture).is_ok_and(|got| layout.from(&got)) && layout.seen.w() >= whole.w && layout.seen.h() >= whole.h;
                if !fits {
                    result = GifResult::Unreadable;
                    break;
                }
            }
            let Some(sample) = sample else { continue };
            let now = (at + 80000) / step; // half a frame early is close enough
            if now < next {
                continue;
            }
            if !copy_out(&sample, &layout, &mut frame) {
                result = GifResult::Unreadable;
                break;
            }
            if let Some(shown) = &waiting {
                if !writer.add(&shown.px, ((now - slot) * GIF_STEP) as i32) {
                    result = GifResult::Unwritable;
                    break;
                }
            }
            slot = if waiting.is_some() { now } else { 0 };
            next = now + 1;
            waiting = Some(shrink_to(&frame, size.w, size.h));
            if duration > 0 {
                percent.store(99.min(at * 100 / duration) as i32, Relaxed);
            }
        }
        if result == GifResult::Done {
            match &waiting {
                None => result = GifResult::Unreadable,
                Some(shown) => {
                    if !writer.add(&shown.px, (1.max((duration + step / 2) / step - slot) * GIF_STEP) as i32) || !writer.close() {
                        result = GifResult::Unwritable;
                    }
                }
            }
        }
        writer.close();
        if let Some(bytes) = bytes {
            bytes.store(writer.bytes(), Relaxed);
        }
        if result != GifResult::Done {
            _ = DeleteFileW(PCWSTR(wide(gif).as_ptr()));
        }
        percent.store(100, Relaxed);
        result
    }
}

/// Is a note still on the screen, on its way out included?
pub fn toast_on_screen() -> bool {
    toast().is_some_and(|t| !t.hwnd.is_invalid())
}

/// The short process that makes one GIF and says how it went.
pub fn gif_main(video: &str, most: Size) -> i32 {
    unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        settings().load();
        // the clipboard needs an owner
        crate::set_main_window(CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap_or_default());
        let plain = video.rfind('.').map_or(video, |dot| &video[..dot]).to_string();
        let mut gif = format!("{plain}.gif");
        let mut copy = 2;
        while copy < 100 && exists(&gif) {
            gif = format!("{plain} ({copy}).gif");
            copy += 1;
        }
        let percent = Arc::new(AtomicI32::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let bytes = Arc::new(AtomicI64::new(0));
        show_toast_of(ToastKind::Wait, l(S::MakingGif), "0%");
        let worker = {
            let (video, gif, percent, stop, bytes) = (video.to_string(), gif.clone(), percent.clone(), stop.clone(), bytes.clone());
            std::thread::spawn(move || {
                _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let result = make_gif(&video, &gif, most, &percent, &stop, Some(&bytes));
                CoUninitialize();
                result
            })
        };
        let mut msg = MSG::default();
        let mut said = 0;
        while !worker.is_finished() {
            MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            sweep_retired();
            if !toast_is_open() {
                stop.store(true, Relaxed); // a click on it means: never mind
            } else if percent.load(Relaxed) != said {
                said = percent.load(Relaxed);
                update_toast(&format!("{said}%"));
            }
        }
        let result = worker.join().unwrap_or(GifResult::Unreadable);
        match result {
            GifResult::Stopped => {}
            GifResult::Done => {
                let copied = copy_file_path(&gif);
                let size = format!("{:.1} MB", (bytes.load(Relaxed) as f64 / 1048576.0).max(0.1));
                show_toast(Note { kind: ToastKind::Done, title: l(if copied { S::SavedAndCopied } else { S::Saved }).to_string(), text: format!("GIF, \u{2066}{size}\u{2069}"), file: gif, ..Default::default() });
            }
            GifResult::TooLong => show_toast_of(ToastKind::Problem, l(S::GifTooLong), l(S::GifTooLongNote)),
            _ => show_toast_of(ToastKind::Problem, l(S::GifFailed), l(if result == GifResult::Unwritable { S::SaveFailedNote } else { S::GifFailedNote })),
        }
        while toast_on_screen() && GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            sweep_retired();
        }
        0
    }
}
