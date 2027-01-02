//! snipt-tests.exe: everything Snipt does, tried on made-up screens. With a folder as its argument it also saves pictures there.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::needless_range_loop)]

use snipt::app;
use snipt::base::*;
use snipt::capture::*;
use snipt::overlay::*;
use snipt::settings::*;
use snipt::shapes::*;
use snipt::sound::*;
use snipt::stitch::*;
use snipt::surface::*;
use snipt::words::*;
use snipt::{Command, Finish, Mode};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

mod frames_tests;
mod sharing_tests;
mod update_tests;
mod video_tests;
mod window_tests;

pub static FAILURES: AtomicI32 = AtomicI32::new(0);
pub static CHECKS: AtomicI32 = AtomicI32::new(0);

pub fn failed(file: &str, line: u32, what: &str) {
    FAILURES.fetch_add(1, Relaxed);
    let name = file.rsplit(['\\', '/']).next().unwrap_or(file);
    println!("FAILED {name} line {line}: {what}");
    // On GitHub this puts the failure on the page of the run, where it can be read without the log.
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        println!("::error file=tests/{name},line={line}::line {line}: {what}");
    }
}

#[macro_export]
macro_rules! check {
    ($x:expr) => {{
        $crate::CHECKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if !($x) {
            $crate::failed(file!(), line!(), stringify!($x));
        }
    }};
}

static SHOTS: Ui<String> = Ui::new(String::new());

pub fn shot(surface: &Surface, name: &str) {
    if SHOTS.get().is_empty() {
        return;
    }
    _ = std::fs::write(format!("{}\\{name}.png", SHOTS.get()), snipt::output::encode(&surface.to_image(), false));
}

/// Stands for the first window on the pretend desktop.
pub const FOLDER: HWND = HWND(0x7FFFFFF1usize as *mut _);

#[derive(Default)]
pub struct Got {
    pub finish: Option<Finish>,
    pub result: Option<ImageRef>,
    pub place: Rect,
    pub colour: Argb,
    pub count: i32,
}

/// A pretend desktop with a capture screen on it.
pub struct Rig {
    pub overlay: Box<Overlay>,
    pub got: Rc<RefCell<Got>>,
    pub desktop: ImageRef,
}

impl Rig {
    pub fn new(mode: Mode) -> Rig {
        Rig::sized(mode, 1.0, 1600, 900)
    }
    pub fn sized(mode: Mode, scale: f32, w: i32, h: i32) -> Rig {
        let got = Rc::new(RefCell::new(Got::default()));
        let theirs = got.clone();
        let mut overlay = Box::new(Overlay::new(
            mode,
            Box::new(move |f, i, r, c| {
                let mut got = theirs.borrow_mut();
                (got.finish, got.result, got.place, got.colour) = (Some(f), i, r, c);
                got.count += 1;
            }),
        ));
        let desktop = desktop(w, h, scale);
        let screens = [Screen { bounds: bx(0, 0, w, h), work: bx(0, 0, w, h - (48.0 * scale) as i32), scale, primary: true }];
        let px = |v: f32| (v * scale) as i32;
        let windows = [
            GrabbableWindow { bounds: bx(px(140.0), px(90.0), px(860.0), px(520.0)), rounded: true, hwnd: FOLDER, caption: px(32.0), ..Default::default() },
            GrabbableWindow { bounds: bx(px(1060.0), px(260.0), px(380.0), px(380.0)), rounded: true, ..Default::default() },
        ];
        overlay.load(desktop.clone(), &screens, &windows, point(px(300.0), px(200.0)));
        Rig { overlay, got, desktop }
    }
    pub fn finish(&self) -> Finish {
        self.got.borrow().finish.unwrap_or(Finish::Cancel)
    }
    pub fn result(&self) -> Option<ImageRef> {
        self.got.borrow().result.clone()
    }
    pub fn place(&self) -> Rect {
        self.got.borrow().place
    }
    pub fn colour(&self) -> Argb {
        self.got.borrow().colour
    }
    pub fn count(&self) -> i32 {
        self.got.borrow().count
    }
    pub fn drag_from(&mut self, a: Point, b: Point) {
        self.drag_with(a, b, false);
    }
    pub fn drag_with(&mut self, a: Point, b: Point, shift: bool) {
        self.overlay.drag(a, shift);
        self.overlay.down(a);
        self.overlay.drag(point((a.x + b.x) / 2, (a.y + b.y) / 2), shift);
        self.overlay.drag(b, shift);
        self.overlay.up(b, false);
    }
    pub fn press(&mut self, id: i32) {
        let Some(r) = self.overlay.items.iter().find(|item| item.id == id).map(|item| item.r) else {
            check!(false); // button not found
            println!("  no button {id}");
            return;
        };
        let p = point((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        self.overlay.drag(p, false);
        self.overlay.down(p);
        self.overlay.up(p, false);
    }
    pub fn picture(&mut self, name: &str) {
        let all = bx(0, 0, self.overlay.back.w, self.overlay.back.h);
        self.overlay.render(&all);
        shot(&self.overlay.back, name);
    }
}

// ---------------------------------------------------------------- long pages

struct Page {
    w: i32,
    h: i32,
    px: Vec<Argb>,
}

pub fn next(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    *seed
}

/// Rows of word-like blocks with blank gaps, so there is plenty that looks alike.
fn article(w: i32, h: i32, mut seed: u32, list: bool) -> Page {
    let mut page = Page { w, h, px: vec![0xFFFFFFFF; (w * h) as usize] };
    let mut line = 0;
    while line * 24 + 24 <= h {
        let mut x = 20;
        while x < w - 60 {
            let length = 10 + (next(&mut seed) % 60) as i32;
            let colour = 0xFF000000 | (next(&mut seed) & 0x3F3F3F);
            for y in 6..18 {
                let mut i = 0;
                while i < length && x + i < w - 40 {
                    if (i * 7 + y * 3).wrapping_add(colour as i32) % 5 != 0 {
                        page.px[((line * 24 + y) * w + x + i) as usize] = colour;
                    }
                    i += 1;
                }
            }
            x += length + 8;
        }
        if list {
            // the same bullet and rule on every row
            for y in 8..16 {
                for x in 4..12 {
                    page.px[((line * 24 + y) * w + x) as usize] = 0xFF2F6FED;
                }
            }
            for x in 0..w - 40 {
                page.px[((line * 24 + 23) * w + x) as usize] = 0xFFCBCBC5;
            }
        }
        line += 1;
    }
    page
}

fn view(page: &Page, top: i32, h: i32, header: i32, footer: i32, scrollbar: bool) -> Vec<Argb> {
    let mut view = page.px[(top * page.w) as usize..((top + h) * page.w) as usize].to_vec();
    for y in 0..h {
        for x in 0..page.w {
            let p = &mut view[(y * page.w + x) as usize];
            if y < header {
                *p = 0xFF0D0D0D + (x / 9 % 7) as u32 * 0x101010;
            }
            if y >= h - footer {
                *p = 0xFFFF4A1C - (x / 11 % 5) as u32 * 0x000808;
            }
            if scrollbar && x >= page.w - 12 {
                let thumb = top * h / page.h;
                *p = if y >= thumb && y < thumb + 60 { 0xFF888888 } else { 0xFFEEEEEE };
            }
        }
    }
    view
}

fn test_stitching() {
    let cases = [("plain", 0, 0, false, false), ("scrollbar", 0, 0, true, false), ("sticky header", 60, 0, true, false), ("header and footer", 60, 48, true, false), ("list", 0, 0, false, true), ("list with header", 60, 0, true, true)];
    for (name, header, footer, scrollbar, list) in cases {
        let (w, h, total) = (640, 480, 3000);
        let page = article(w, total, 7, list);
        let mut top = 0;
        let first = view(&page, 0, h, header, footer, scrollbar);
        let mut stitcher = Stitcher::new(&first, w, h);
        for step in [100, 300, 300, 290, 300, 300, 300, 300, 300] {
            let next = (top + step).min(total - h);
            let gained = stitcher.add(&view(&page, next, h, header, footer, scrollbar), step);
            if gained != next - top {
                println!("  {name}: moved {}, got {gained}", next - top);
            }
            check!(gained == next - top);
            top = next;
        }
        check!(stitcher.add(&view(&page, top, h, header, footer, scrollbar), 300) == STILL);
        check!(stitcher.height() == top + h);
        // any view is found again in the whole page, to go back to it
        for place in [0, 137, 1000, top] {
            check!(stitcher.find(&view(&page, place, h, header, footer, scrollbar)) == Some(place));
        }
        check!(stitcher.find(&article(w, h, 99, list).px).is_none());
        // Everything between header and footer must be the page itself, pixel for pixel.
        let out = stitcher.to_image();
        let mut wrong = 0;
        for y in header..out.h - footer {
            for x in 0..w - 40 {
                wrong += (out.at(x, y) != page.px[(y * w + x) as usize]) as i32;
            }
        }
        if wrong != 0 {
            println!("  {name}: {wrong} wrong pixels");
        }
        check!(wrong == 0);
    }
    {
        // The end of a page, where only the scrollbar still redraws itself
        let page = article(640, 480, 5, false);
        let mut ending = Stitcher::new(&page.px, 640, 480);
        let mut again = page.px.clone();
        for y in 60..420 {
            for x in 628..640 {
                again[y * 640 + x] = 0xFF777777 + y as u32;
            }
        }
        check!(ending.add(&again, 300) == STILL && ending.height() == 480);
    }
    {
        // The window's title bar changes colour half way, because it lost the keyboard
        let page = article(640, 2000, 5, false);
        let mut first = view(&page, 0, 480, 0, 0, false);
        let mut same = first.clone();
        let mut next = view(&page, 200, 480, 0, 0, false);
        for i in 0..30 * 640 {
            first[i] = 0xFF101010 + (i % 640) as u32;
            same[i] = 0xFF303030 + (i % 640) as u32;
            next[i] = same[i];
        }
        let mut window = Stitcher::new(&first, 640, 480);
        check!(window.add(&same, 200) == STILL);
        check!(window.add(&next, 200) == 200 && window.height() == 680);
    }
    let (a, b) = (article(640, 480, 1, false), article(640, 480, 99, false));
    let mut unrelated = Stitcher::new(&a.px, 640, 480);
    check!(unrelated.add(&b.px, 0) == LOST);
    check!(unrelated.height() == 480);
}

// ---------------------------------------------------------------- sound

/// Every frame of the fake sound carries the time it belongs to, so any frame in the wrong place shows itself.
fn tone_at(frame: i64) -> f32 {
    if frame < 0 { 0.0 } else { ((frame % 4800) + 1) as f32 / 4801.0 }
}

fn feed(track: &SoundTrack, true_frame: i64, frames: i32, at: i64, missing: i32) {
    let mut packet = vec![0f32; frames as usize * 2];
    for i in 0..frames as usize {
        packet[i * 2] = tone_at(true_frame + i as i64);
        packet[i * 2 + 1] = packet[i * 2];
    }
    track.add(Some(&packet), frames, at, missing);
}

fn test_sound() {
    let take = |track: &SoundTrack, frames: i32| {
        let mut out = vec![0f32; frames as usize * 2];
        track.mix_into(&mut out, frames);
        out
    };
    {
        // Packets with jittery times join without a seam
        let track = SoundTrack::default();
        let mut seed = 3u32;
        for i in 0..100i64 {
            feed(&track, i * 480, 480, i * 480 + (next(&mut seed) % 60) as i64 - 30, 0);
        }
        let out = take(&track, 48000);
        let (mut wrong, mut offset) = (0, 0);
        for d in 0..40 {
            if out[(1000 + d) * 2] == tone_at(1000) {
                offset = d;
            }
        }
        for i in 100..47000 {
            wrong += (out[(i + offset) * 2] != tone_at(i as i64)) as i32;
        }
        check!(wrong == 0 && offset <= 30);
    }
    {
        // A PC that falls silent sends nothing. What plays afterwards must still land at its own time
        let track = SoundTrack::default();
        feed(&track, 0, 4800, 0, 0);
        feed(&track, 96000, 4800, 96000, 0);
        track.add(None, 4800, 100800, 0);
        feed(&track, 105600, 4800, 105600, 0);
        let out = take(&track, 110400);
        check!(out[4799 * 2] == tone_at(4799) && out[4800 * 2] == 0.0 && out[95999 * 2] == 0.0 && out[96000 * 2] == tone_at(96000));
        check!(out[101000 * 2] == 0.0 && out[105600 * 2] == tone_at(105600) && out[110399 * 2 + 1] == tone_at(110399));
    }
    {
        // Stamps that wobble by 5 ms, and a packet lost half way: nothing may shift, the hole stays a hole
        let track = SoundTrack::default();
        let wobble = [0, -190, 50, 240, -160, 100];
        for i in 0..300i64 {
            if i != 150 {
                feed(&track, i * 480, 480, i * 480 + wobble[i as usize % 6], if i == 151 { 480 } else { 0 });
            }
        }
        let out = take(&track, 300 * 480);
        let mut wrong = 0;
        for i in 0..300 * 480usize {
            wrong += (out[i * 2] != if i / 480 == 150 { 0.0 } else { tone_at(i as i64) }) as i32;
        }
        check!(wrong == 0);
    }
    for rate in [16000i64, 44100, 48000, 96000] {
        // lost packets are found whatever rate the device counts in
        let mut holes = HoleFinder::default();
        let (mut found, mut wrong) = (0, 0);
        for i in 0..400i64 {
            if i == 200 || i == 201 || i == 300 {
                continue;
            }
            let missing = holes.before((i * 480 * rate / 48000) as u64, 480);
            if i == 202 {
                found += ((missing - 960).abs() < 5) as i32;
            } else if i == 301 {
                found += ((missing - 480).abs() < 5) as i32;
            } else {
                wrong += (missing != 0) as i32;
            }
        }
        check!(found == 2 && wrong == 0);
    }
    {
        // One odd small step, as real devices report now and then, must not turn every later packet into a hole
        let mut holes = HoleFinder::default();
        let mut position = 0u64;
        let mut wrong = 0;
        for step in [212, 160, 160, 160, 160, 20, 300, 160, 160, 160, 1, 319, 160, 160, 160, 160, 160, 160, 160, 160] {
            position += step;
            wrong += (holes.before(position, 480) > 480) as i32;
        }
        for _ in 0..50 {
            position += 160;
            wrong += (holes.before(position, 480) != 0) as i32;
        }
        check!(wrong == 0);
    }
    {
        // Whatever nonsense a device reports, the sound comes back within a moment and in the right place
        let track = SoundTrack::default();
        for i in 0..400i64 {
            let mut at = i * 480;
            let missing = if (100..110).contains(&i) { 1440 } else { 0 }; // holes that never were
            if i == 200 {
                at += 90000; // a stamp two seconds in the future
            }
            feed(&track, i * 480, 480, at, missing);
        }
        let out = take(&track, 400 * 480);
        let (mut lost, mut misplaced) = (0, 0);
        for i in 0..400 * 480usize {
            lost += (out[i * 2] == 0.0) as i32;
            misplaced += (out[i * 2] != 0.0 && (out[i * 2] - tone_at(i as i64)).abs() > 0.001) as i32;
        }
        if lost > 6240 || misplaced > 480 {
            println!("  {lost} frames lost, {misplaced} misplaced");
        }
        check!(lost <= 13 * 480 && misplaced <= 480);
    }
    for ppm in [100i64, -100, 300] {
        // a microphone whose clock is a little off, for ten minutes
        let track = SoundTrack::default();
        let (mut worst, mut sent) = (0i64, 0i64);
        for packet in 0..60000i64 {
            let real = sent + sent * ppm / 1000000; // where this sound truly belongs
            feed(&track, real, 480, real, 0);
            sent += 480;
            if packet < 20 {
                continue;
            }
            let got = take(&track, 480)[0];
            let due = (packet - 20) * 480;
            let off = ((got * 4801.0).round() as i64 - 1 - due % 4800).abs();
            worst = worst.max(off.min(4800 - off));
        }
        if worst > 500 {
            println!("  {ppm} ppm: {worst} frames off");
        }
        check!(worst <= 500); // about 10 ms, however long it runs
    }
    {
        // The same moment twice, sound from before the start, and sound that comes too late
        let track = SoundTrack::default();
        feed(&track, -480, 960, -480, 0);
        feed(&track, 480, 9600, 480, 0);
        feed(&track, 4800, 4800, 4800, 0);
        feed(&track, 10080, 480, 10080, 0);
        let out = take(&track, 10560);
        let mut wrong = 0;
        for i in 0..10560usize {
            wrong += (out[i * 2] != tone_at(i as i64)) as i32;
        }
        check!(wrong == 0);
        feed(&track, 5000, 480, 5000, 0); // over 50 ms late
        check!(take(&track, 480)[0] == 0.0);
    }
    {
        // Both sources at full volume stay inside the range and in order
        let (a, b) = (SoundTrack::default(), SoundTrack::default());
        let loud = vec![1f32; 960];
        let mut out = vec![0f32; 960];
        a.add(Some(&loud), 480, 0, 0);
        b.add(Some(&loud), 480, 0, 0);
        a.mix_into(&mut out, 480);
        b.mix_into(&mut out, 480);
        check!(out[0] == 2.0 && to_pcm(out[0]) > 32000 && to_pcm(-out[0]) < -32000);
        check!(to_pcm(0.0) == 0 && to_pcm(0.5) == 16384 && to_pcm(0.9) > to_pcm(0.8) && to_pcm(1.5) >= to_pcm(1.0) && to_pcm(100.0) >= to_pcm(1.5));
    }
    let said = |source| if probe_sound(source) == SoundProblem::None { "ready" } else { "unavailable" };
    println!("  PC sound {}, microphone {} (opened, not listened to)", said(Source::Pc), said(Source::Mic));
}

// ---------------------------------------------------------------- a made-up desktop to capture

pub fn desktop(w: i32, h: i32, scale: f32) -> ImageRef {
    let mut s = Surface::default();
    s.create(w, h);
    let px = |v: f32| (v * scale) as i32;
    s.begin(None);
    s.fill(&bx(0, 0, w, h), 0xFF1F5E7A);
    for i in 0..9 {
        s.fill(&bx(px(120.0 * i as f32), px(40.0 * i as f32), px(420.0), px(260.0)), 0xFF1F5E7A + i * 0x050603);
    }
    let window = |r: Rect, title: &str, body: Argb| {
        s.fill(&r, 0xFFFFFFFF);
        s.fill(&rect(r.left, r.top, r.right, r.top + px(36.0)), 0xFFF0F0EE);
        s.say(title, &rect(r.left + px(14.0), r.top, r.right, r.top + px(36.0)), 13.0 * scale, 0xFF222222, Align::Left);
        s.fill(&rect(r.left, r.top + px(36.0), r.right, r.bottom), body);
        s.frame(&r, 0xFF9A9A93, 1);
    };
    let (a, b) = (bx(px(140.0), px(90.0), px(860.0), px(520.0)), bx(px(1060.0), px(260.0), px(380.0), px(380.0)));
    window(a, "Quarterly report", 0xFFFFFFFF);
    s.say("Revenue grew in every region", &bx(a.left + px(32.0), a.top + px(56.0), px(700.0), px(44.0)), 26.0 * scale, 0xFF1A1A1A, Align::Left);
    let lines = ["North sold 1,204 units, up from 988 in spring.", "Send invoices to billing@example.com before Friday.", "Card on file: 4242 4242 4242 4242", "المبيعات ارتفعت في كل منطقة"];
    for (i, line) in lines.iter().enumerate() {
        s.say(line, &bx(a.left + px(32.0), a.top + px(110.0 + 34.0 * i as f32), px(560.0), px(30.0)), 15.0 * scale, 0xFF444444, Align::Left);
    }
    let bars = [90, 130, 110, 170, 150, 200];
    for (i, bar) in bars.iter().enumerate() {
        s.fill(&bx(a.left + px(32.0 + 74.0 * i as f32), a.bottom - px(24.0 + *bar as f32), px(52.0), px(*bar as f32)), if i == 5 { 0xFF2E9E5B } else { 0xFFB9D8C4 });
    }
    window(b, "Notes", 0xFFFFF7D6);
    s.say("Ask design for the new cover", &bx(b.left + px(20.0), b.top + px(56.0), px(340.0), px(30.0)), 14.0 * scale, 0xFF554A10, Align::Left);
    s.end();
    ImageRef::new(s.to_image())
}

pub fn same_pixels(a: &Image, b: &Image, from: Rect) -> bool {
    if a.w != from.w() || a.h != from.h() {
        return false;
    }
    (0..a.h).all(|y| a.row(y) == &b.row(from.top + y)[from.left as usize..(from.left + a.w) as usize])
}

fn part(window: HWND, r: Rect, panel: bool, scrolls: bool) -> snipt::parts::Part {
    snipt::parts::Part { window: window.0 as isize, r, panel, scrolls, frame: false }
}

fn tap(o: &mut Overlay, k: char) {
    o.key_down(k as u32, false, false);
}

const ESC: u32 = 0x1B;

fn test_autocopy() {
    let mut rig = Rig::new(Mode::Area);
    let copies: Rc<RefCell<Vec<ImageRef>>> = Rc::default();
    let theirs = copies.clone();
    rig.overlay.on_copy = Some(Box::new(move |image| {
        theirs.borrow_mut().push(image);
        true
    }));
    let count = || copies.borrow().len();
    let plain = |i: usize, desktop: &Image| same_pixels(&copies.borrow()[i], desktop, rect(160, 130, 700, 420));
    rig.overlay.autocopy();
    check!(count() == 0); // nothing chosen yet
    rig.drag_from(point(160, 130), point(700, 420));
    check!(rig.overlay.stage == Stage::Ready && !rig.overlay.copied);
    rig.overlay.autocopy(); // what the window does by itself a moment later
    check!(count() == 1 && plain(0, &rig.desktop) && rig.overlay.copied);
    rig.picture("overlay-9-copied");
    rig.overlay.drag(point(300, 300), false); // merely pointing changes nothing
    tap(&mut rig.overlay, 'A'); // nor does picking up a tool
    check!(rig.overlay.copied);
    rig.drag_from(point(300, 300), point(500, 350));
    check!(!rig.overlay.copied); // but an arrow does
    rig.overlay.autocopy();
    check!(count() == 2 && rig.overlay.copied && !plain(1, &rig.desktop));
    rig.overlay.key_down('Z' as u32, true, false);
    check!(!rig.overlay.copied);
    rig.overlay.autocopy();
    check!(count() == 3 && plain(2, &rig.desktop)); // undone, so plain again
    tap(&mut rig.overlay, 'V');
    tap(&mut rig.overlay, 'V');
    rig.drag_from(point(700, 420), point(720, 440));
    check!(!rig.overlay.copied);
    rig.overlay.autocopy();
    check!(count() == 4 && copies.borrow()[3].w == 560 && copies.borrow()[3].h == 310);
    tap(&mut rig.overlay, 'T');
    rig.overlay.down(point(300, 300));
    rig.overlay.up(point(300, 300), false);
    rig.overlay.type_char('a' as u16);
    rig.overlay.autocopy();
    check!(count() == 4); // not in the middle of typing
    rig.overlay.key_down(ESC, false, false);
    rig.overlay.autocopy();
    check!(count() == 5);
    rig.overlay.key_down(ESC, false, false);
    check!(rig.count() == 0); // pressed twice in a hurry: what was written stays
    std::thread::sleep(std::time::Duration::from_millis(750));
    rig.overlay.key_down(ESC, false, false);
    check!(rig.finish() == Finish::Cancel && rig.count() == 1); // closing leaves the last copy where it is
}

fn at(o: &mut Overlay, x: i32, y: i32) -> Rect {
    o.drag(point(x, y), false);
    o.pointed()
}

fn click(o: &mut Overlay, x: i32, y: i32) {
    o.down(point(x, y));
    o.up(point(x, y), false);
}

/// A window laid out like File Explorer: strip, tree, list with groups and rows, status line
fn test_parts() {
    let (window, strip, tree, list) = (bx(140, 90, 860, 520), bx(140, 90, 860, 110), bx(140, 200, 200, 380), bx(340, 200, 660, 380));
    let (group, row, status, screen) = (bx(340, 230, 660, 100), bx(350, 235, 400, 24), bx(140, 580, 860, 30), bx(0, 0, 1600, 900));
    let other = HWND(0x7FFFFFF2usize as *mut _);
    let parts = vec![
        part(FOLDER, bx(142, 92, 856, 516), true, false),
        part(FOLDER, strip, true, false),
        part(FOLDER, tree, true, true),
        part(FOLDER, list, true, false),
        part(FOLDER, bx(341, 201, 658, 378), false, true),
        part(FOLDER, group, false, false),
        part(FOLDER, row, false, false),
        part(FOLDER, status, true, false),
        part(FOLDER, bx(340, 560, 900, 900), true, false),
        part(other, bx(150, 210, 150, 150), true, false),
    ];
    let zero = point(0, 0);
    {
        let mut rig = Rig::new(Mode::Area);
        let o = &mut rig.overlay;
        check!(at(o, 200, 400) == window); // nothing known yet, so the window
        check!(o.learn(parts.clone(), zero) && !o.learn(parts.clone(), zero));
        check!(at(o, 960, 100) == window); // by the close button
        check!(at(o, 900, 150) == strip);
        check!(at(o, 200, 400) == tree);
        rig.picture("overlay-10-panel");
        let o = &mut rig.overlay;
        check!(at(o, 500, 400) == list);
        check!(at(o, 500, 245) == list); // a row is one turn of the wheel or two away, not in the way
        check!(at(o, 200, 600) == window); // a thin status line is not a panel
        check!(at(o, 1300, 800) == screen);
        // The wheel: down for smaller, up for bigger, all the way to the screen
        at(o, 500, 245);
        o.wheel(-1);
        check!(o.pointed() == group);
        o.wheel(-1);
        check!(o.pointed() == row);
        o.wheel(-3);
        check!(o.pointed() == row);
        check!(at(o, 700, 250) == row); // kept while the pointer is in it
        check!(at(o, 700, 400) == list); // and forgotten after
        o.wheel(1);
        check!(o.pointed() == window);
        check!(at(o, 200, 400) == window);
        o.wheel(9);
        check!(o.pointed() == screen);
        check!(at(o, 1200, 400) == bx(1060, 260, 380, 380)); // another window starts afresh
        // A click takes what is outlined, with only the corners that are the window's own rounded
        at(o, 900, 150);
        click(o, 900, 150);
        check!(o.selection == strip);
        o.complete(Finish::Copy);
        let result = rig.result();
        check!(result.as_ref().is_some_and(|r| r.w == 860 && r.h == 110 && r.alpha));
        if let Some(r) = result {
            check!(r.at(0, 0) >> 24 < 64 && r.at(859, 0) >> 24 < 64 && r.at(0, 109) >> 24 == 255 && r.at(859, 109) >> 24 == 255);
        }
    }
    {
        // An app built on a web page: the side bar and the rest count as panels, a centred column of text or a card does not
        let mut rig = Rig::new(Mode::Area);
        let o = &mut rig.overlay;
        let (page, bar, rest, text, card) = (bx(140, 130, 860, 480), bx(140, 130, 220, 480), bx(360, 130, 640, 480), bx(420, 130, 500, 480), bx(420, 200, 500, 120));
        o.learn(vec![part(FOLDER, page, true, false), part(FOLDER, bar, false, false), part(FOLDER, rest, false, false), part(FOLDER, text, false, false), part(FOLDER, card, false, false)], zero);
        check!(at(o, 200, 400) == bar && at(o, 600, 250) == rest && at(o, 380, 500) == rest);
        at(o, 600, 250);
        o.wheel(-1);
        check!(o.pointed() == text);
        o.wheel(-1);
        check!(o.pointed() == card);
    }
    {
        // What is outlined is what is taken, even if more has been found out between the press and the release
        let mut rig = Rig::new(Mode::Area);
        let o = &mut rig.overlay;
        o.learn(vec![part(FOLDER, list, true, false)], zero);
        at(o, 500, 245);
        o.down(point(500, 245));
        o.learn(vec![part(FOLDER, group, true, false)], zero);
        o.up(point(501, 246), false);
        check!(o.selection == list);
        o.right_click(); // never mind
        check!(at(o, 502, 246) == group);
    }
    {
        // Screens to the left of the main one have negative positions
        let two = [Screen { bounds: bx(-1600, 0, 1600, 900), work: bx(-1600, 0, 1600, 852), scale: 1.0, primary: false }, Screen { bounds: bx(0, 0, 800, 600), work: bx(0, 0, 800, 552), scale: 1.0, primary: true }];
        let mut o = Box::new(Overlay::new(Mode::Area, Box::new(|_, _, _, _| {})));
        o.load(desktop(2400, 900, 1.0), &two, &[GrabbableWindow { bounds: bx(-1400, 100, 800, 500), rounded: true, hwnd: FOLDER, caption: 32, ..Default::default() }], point(-1000, 300));
        o.learn(vec![part(FOLDER, bx(-1400, 200, 200, 400), true, false)], point(-1600, 0));
        check!(at(&mut o, 300, 400) == bx(200, 200, 200, 400) && at(&mut o, 700, 400) == bx(200, 100, 800, 500) && at(&mut o, 2000, 300) == bx(1600, 0, 800, 600));
    }
    {
        // Tight and turned round: Arabic, dark, 150%, a narrow upright screen, a panel in its corner
        let s = settings();
        (s.arabic, s.dark, s.copy_right_away) = (true, true, true);
        let mut rig = Rig::sized(Mode::Area, 1.5, 1080, 1920);
        rig.overlay.hint = true;
        rig.overlay.learn(vec![part(FOLDER, bx(210, 183, 300, 400), true, false)], zero);
        rig.overlay.flip_tools();
        check!(at(&mut rig.overlay, 220, 200) == bx(210, 183, 300, 400));
        rig.picture("worst-10-panel-portrait");
        (s.arabic, s.dark, s.copy_right_away) = (false, false, false);
    }
    {
        // A whole page starts from what scrolls, however small the thing under the pointer
        let mut rig = Rig::new(Mode::LongPage);
        let o = &mut rig.overlay;
        o.learn(parts.clone(), zero);
        check!(at(o, 500, 245) == list && at(o, 200, 400) == tree && at(o, 900, 150) == window);
        let mut web = Rig::new(Mode::LongPage); // the bottom of a page is cut by the window's rounded corners, which would show at every join
        web.overlay.learn(vec![part(FOLDER, bx(141, 130, 858, 479), true, true)], zero);
        at(&mut web.overlay, 500, 400);
        click(&mut web.overlay, 500, 400);
        check!(web.finish() == Finish::LongPage && web.place() == bx(142, 130, 856, 471));
        let mut colour = Rig::new(Mode::PickColour);
        colour.overlay.learn(parts.clone(), zero);
        colour.overlay.wheel(-1);
        check!(at(&mut colour.overlay, 500, 245).empty());
    }
}

fn paste(onto: &Surface, picture: &Image, x: i32, y: i32) {
    onto.pixels(|px, stride| {
        for row in 0..picture.h {
            let to = (y + row) as usize * stride + x as usize;
            px[to..to + picture.w as usize].copy_from_slice(picture.row(row));
        }
    });
}

fn test_modes() {
    let all = bx(0, 0, 1600, 900);
    {
        // What the menu's tiles do to a capture screen that is already open
        let mut page = Rig::new(Mode::Area);
        page.overlay.set_mode(Mode::LongPage);
        page.drag_from(point(200, 200), point(700, 500));
        check!(page.finish() == Finish::LongPage);
        let mut full = Rig::new(Mode::Area);
        full.overlay.take_screen();
        check!(full.overlay.stage == Stage::Ready && full.overlay.selection.w() == 1600 && full.overlay.selection.h() == 900);
        let mut film = Rig::new(Mode::Area);
        film.overlay.set_mode(Mode::Video);
        film.overlay.take_screen(); // the whole screen, as a video
        check!(film.finish() == Finish::Video && film.place().w() == 1600);
        let mut colour = Rig::new(Mode::Area);
        colour.overlay.set_mode(Mode::PickColour);
        colour.overlay.render(&all);
        let seen = colour.overlay.back.to_image();
        check!(seen.at(700, 500) == colour.desktop.at(700, 500)); // true colours while picking one
        let asked = Rc::new(RefCell::new(Command::None));
        let theirs = asked.clone();
        let mut keys = Rig::new(Mode::Area);
        keys.overlay.on_key = Some(Box::new(move |c| *theirs.borrow_mut() = c));
        tap(&mut keys.overlay, '4');
        check!(*asked.borrow() == Command::CopyText);
        tap(&mut keys.overlay, '7');
        check!(*asked.borrow() == Command::Video);
    }
    {
        // The whole picture: dimmed screen, menu bottom right with the tile in use lit
        settings().copy_right_away = true; // as it comes
        let mut rig = Rig::new(Mode::Area);
        rig.overlay.hint = true;
        rig.overlay.learn(vec![part(FOLDER, bx(156, 370, 454, 232), true, false)], point(0, 0)); // the chart
        rig.overlay.drag(point(520, 410), false);
        rig.overlay.render(&all);
        let screen = Screen { bounds: all, work: bx(0, 0, 1600, 852), scale: 1.0, primary: true };
        for (mode, name) in [(Command::Area, "screen-1"), (Command::Video, "screen-2-video"), (Command::LongPage, "screen-3-page")] {
            rig.overlay.set_mode(if mode == Command::LongPage { Mode::LongPage } else { Mode::Area });
            rig.overlay.render(&all);
            let mut menu = snipt::widget::Widget::new(screen);
            menu.beside = true;
            menu.mode = mode;
            menu.render();
            let place = snipt::widget::place_at_home(&Home::default(), menu.size(), &screen);
            paste(&rig.overlay.back, &menu.back.to_image(), place.left, place.top);
            shot(&rig.overlay.back, name);
        }
        settings().arabic = true;
        rig.overlay.set_mode(Mode::Area);
        rig.overlay.flip_tools();
        rig.overlay.render(&all);
        let mut menu = snipt::widget::Widget::new(screen);
        menu.beside = true;
        menu.render();
        paste(&rig.overlay.back, &menu.back.to_image(), 1224, 540);
        shot(&rig.overlay.back, "screen-4-arabic");
        settings().arabic = false;
    }
}

// ---------------------------------------------------------------- the rest

fn pid() -> u32 {
    std::process::id()
}

/// An empty snipt.ini beside the exe makes it portable, and must hold any folder name.
fn test_settings() {
    let ini = format!("{}\\snipt-test-{}.ini", folder_of(&exe_path()), pid());
    if std::fs::OpenOptions::new().write(true).create_new(true).open(&ini).is_err() {
        check!(false); // could not make a settings file
        return;
    }
    let s = settings();
    let before = s.clone();
    s.load();
    check!(s.replace_snipping_tool && s.copy_right_away && s.widget_key == key(0x2C, 2));
    check!(s.folder.len() > 6 && s.folder.ends_with("\\Snipt"));
    s.folder = "D:\\صور\\Zrzuty łódź".to_string();
    (s.arabic, s.jpg) = (true, true);
    s.area_key = key('4' as u16, 2 | 4);
    snipt::style::own().chose("Aero", Some(0x2EC4B6), Some(true), false);
    s.save();
    *s = before.clone();
    s.load();
    check!(snipt::style::own().look == "Aero" && snipt::style::own().colour == Some(0x2EC4B6)); // a colour of one's own is kept
    check!(s.folder == "D:\\صور\\Zrzuty łódź");
    check!(s.arabic && s.jpg && s.area_key == key('4' as u16, 2 | 4));
    *s = before;
    _ = std::fs::remove_file(&ini);
}

fn one_screen(w: i32, h: i32, scale: f32) -> Screen {
    Screen { bounds: bx(0, 0, w, h), work: bx(0, 0, w, h - 48), scale, primary: true }
}

fn new_menu() -> snipt::widget::Widget {
    snipt::widget::Widget::new(one_screen(1600, 900, 1.0))
}

fn test_pieces() {
    use snipt::update::{newer, sha256};
    use snipt::video::*;
    use snipt::widget::{home_of, place_at_home};
    check!(key_name(key(0x2C, 2)) == "Ctrl+PrtSc");
    check!(key_name(key('S' as u16, 8 | 4)) == "Win+Shift+S");
    check!(reads_right_to_left("12 مرحبا") && !reads_right_to_left("Hello مرحبا") && !reads_right_to_left("123"));
    check!(all_words().len() == S::PageTooLong as usize + 1 && all_words().iter().all(|pair| !pair[0].is_empty() && !pair[1].is_empty()));

    // Versions and fingerprints
    check!(newer("1.0.1", "1.0.0") && newer("v1.10.0", "1.9.9") && newer("2.0", "1.99.99") && !newer("1.0.0", "1.0.0") && !newer("0.9.9", "1.0.0"));
    check!(newer("1.4.0-test.1", "1.3.9") && newer("1.4.0-test.10", "1.4.0-test.9") && newer("1.4.0", "1.4.0-test.10") && !newer("1.4.0-test.10", "1.4.0"));
    check!(!newer("", "1.0.0") && !newer("latest", "1.0.0"));
    check!(sha256(b"abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");

    // Where the menu shows up
    let left = Screen { bounds: bx(0, 0, 2560, 1440), work: bx(0, 0, 2560, 1392), scale: 1.0, primary: true };
    let right = Screen { bounds: bx(2560, 0, 1920, 1080), work: bx(2620, 0, 1860, 1080), scale: 1.5, primary: false };
    let (folded, unfolded) = (Size { w: 360, h: 250 }, Size { w: 360, h: 700 });
    let (a1, a2) = (place_at_home(&Home::default(), folded, &left), place_at_home(&Home::default(), folded, &right));
    check!(a1.right == 2544 && a1.bottom == 1376 && a2.right == 4480 - 24 && a2.bottom == 1080 - 24); // bottom right of either screen
    for (x, y) in [(30, 40), (2100, 60), (100, 1100), (2200, 1140)] {
        let dropped = bx(x, y, 360, 250);
        let (back, open) = (place_at_home(&home_of(&dropped, &left), folded, &left), place_at_home(&home_of(&dropped, &left), unfolded, &left));
        check!(back == dropped); // it comes back exactly where it was let go
        check!(open.left >= 0 && open.right <= 2560 && open.top >= 0 && open.bottom <= 1392 && (open.top == dropped.top || open.bottom == dropped.bottom));
        let there = place_at_home(&home_of(&dropped, &left), folded, &right); // and in the same corner of the other screen
        check!(there.left >= 2620 && there.right <= 4480 && there.top >= 0 && there.bottom <= 1080);
    }

    // Video areas: even sides, one screen, big enough for an encoder, never off the edge
    let bare = |r: Rect, scale: f32, primary: bool| Screen { bounds: r, work: Rect::default(), scale, primary };
    let two = [bare(bx(0, 0, 2560, 1440), 1.0, true), bare(bx(2560, 0, 1920, 1080), 1.5, false)];
    let areas = [(bx(10, 10, 641, 361), 640, 360), (bx(5, 5, 3, 3), 160, 128), (bx(2000, 100, 1000, 500), 560, 500), (bx(2559, 1439, 1, 1), 160, 128), (bx(0, 0, 4480, 1440), 2560, 1440), (bx(2560, 0, 1920, 1080), 1920, 1080), (bx(-900, -900, 10, 10), 2560, 1440)];
    for (ask, w, h) in areas {
        let r = video_area(ask, &two);
        if r.w() != w || r.h() != h {
            println!("  asked {}x{}, got {}x{}", ask.w(), ask.h(), r.w(), r.h());
        }
        check!(r.w() == w && r.h() == h);
        check!((r.left >= 0 && r.right <= 2560 && r.bottom <= 1440) || (r.left >= 2560 && r.right <= 4480 && r.bottom <= 1080));
    }
    // The number on the button is the number of lines in the file
    let sizes = [
        (2560, 1440, 1080, 1920, 1080), (2560, 1440, 1440, 2560, 1440), (2560, 1440, 2160, 3840, 2160), (1920, 1080, 2160, 3840, 2160), (3840, 2160, 1080, 1920, 1080),
        (400, 300, 1080, 1440, 1080), (860, 520, 1440, 2382, 1440), (1080, 1920, 1080, 1080, 1920), (1440, 2560, 2160, 2160, 3840),
        (3440, 1440, 2160, 4096, 1714), (2560, 128, 1080, 4096, 204), (160, 128, 2160, 2700, 2160), // past 4096 a side there is no H.264
    ];
    for (w, h, lines, out_w, out_h) in sizes {
        let got = video_size(w, h, lines);
        if got.w != out_w || got.h != out_h {
            println!("  {w}x{h} at {lines}: got {}x{}", got.w, got.h);
        }
        check!(got.w == out_w && got.h == out_h && got.w % 2 == 0 && got.h % 2 == 0);
    }
    settings().video_lines = 0;
    check!(video_lines(&bare(bx(0, 0, 2560, 1440), 1.0, true)) == 1440 && video_lines(&bare(bx(0, 0, 1366, 768), 1.0, true)) == 1080 && video_lines(&bare(bx(0, 0, 2160, 3840), 1.0, true)) == 2160);
    settings().video_lines = 1080;
    check!(video_lines(&bare(bx(0, 0, 3840, 2160), 1.0, true)) == 1080);
    settings().video_lines = 0;

    // A shortcut that leads back to this exe
    unsafe {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        use windows::core::{Interface, PCWSTR};
        let full = format!("{}\\test-{}.lnk", folder_of(&exe_path()), pid());
        check!(write_shortcut(&full));
        let mut target = [0u16; 260];
        let loaded = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(PCWSTR(wide(&full).as_ptr()), STGM_READ)?;
            link.GetPath(&mut target, std::ptr::null_mut(), 0)
        })();
        check!(loaded.is_ok() && text(&target).eq_ignore_ascii_case(&exe_path()));
        _ = std::fs::remove_file(&full);
    }

    // What the recogniser sees, left to right, becomes what a person reads
    let seen = |words: &[&str]| {
        let mut x = 0.0;
        snipt::ocr::reading_order(words.iter().map(|w| {
            x += 10.0;
            snipt::ocr::SeenWord { x, text: w.to_string() }
        }).collect())
    };
    check!(seen(&["Send", "it", "by", "9", "am"]) == "Send it by 9 am");
    check!(seen(&["منطقة", "كل", "في", "المبيعات"]) == "المبيعات في كل منطقة");
    check!(seen(&["جديد", "Windows", "11", "تحديث"]) == "تحديث Windows 11 جديد");
    check!(seen(&["2026", "ديسمبر", "21"]) == "21 ديسمبر 2026");
    check!(seen(&["The", "word", "بكم", "مرحبا", "means", "welcome"]) == "The word مرحبا بكم means welcome");
    check!(seen(&[]).is_empty());

    // PNG keeps every pixel
    let mut image = Image::new(37, 23);
    let mut seed = 5u32;
    for p in image.px.iter_mut() {
        *p = 0xFF000000 | next(&mut seed) >> 8;
    }
    let file = format!("{}\\snipt-test-{}.png", std::env::temp_dir().display().to_string().trim_end_matches('\\'), pid());
    check!(std::fs::write(&file, snipt::output::encode(&image, false)).is_ok());
    let back = snipt::output::load_image_file(&file, None);
    check!(back.is_some_and(|b| b.w == 37 && b.h == 23 && b.px == image.px));
    _ = std::fs::remove_file(&file);
    check!(snipt::output::encode(&image, true).len() > 100);
}

fn show_note(name: &str, kind: snipt::popups::ToastKind, title: &str, note: &str, image: Option<ImageRef>, file: &str, swatch: Argb) -> i32 {
    let mut t = snipt::popups::Toast::default();
    (t.scale, t.swatch) = (1.0, swatch);
    t.note = snipt::popups::Note { kind, title: title.to_string(), text: note.to_string(), image, file: file.to_string(), ..Default::default() };
    t.render();
    shot(&t.back, name);
    t.back.w
}

fn test_looks() {
    use snipt::popups::ToastKind;
    use snipt::recordbar::{RecordBar, Stage as BarStage};
    use snipt::widget;
    settings().copy_right_away = true; // as it comes
    let looks = [("widget-1", false, false, false, 1.0), ("widget-2-settings", false, false, true, 1.0), ("widget-3-dark", true, false, true, 1.0), ("widget-4-arabic", false, true, true, 1.0), ("widget-5-150", false, false, true, 1.5)];
    settings().folder = "C:\\Users\\Someone\\Pictures\\Snipt".to_string();
    for (name, dark, arabic, open, scale) in looks {
        (settings().dark, settings().arabic) = (dark, arabic);
        let mut menu = new_menu();
        menu.scale = scale;
        menu.open = open;
        menu.hot = if open { widget::NONE } else { widget::TILE_FIRST };
        menu.render();
        shot(&menu.back, name);
        for zone in &menu.zones {
            check!(zone.0.left >= 0 && zone.0.right <= menu.back.w && zone.0.bottom <= menu.back.h);
        }
    }
    // Without glass the menu is flat again, and nothing of it is see-through either way
    for (name, dark, glass) in [("widget-6-flat", false, false), ("widget-7-flat-dark", true, false), ("widget-8-glass-dark-closed", true, true)] {
        (settings().dark, settings().arabic, settings().glass) = (dark, false, glass);
        let mut menu = new_menu();
        menu.open = glass == false;
        menu.render();
        shot(&menu.back, name);
        let raw = menu.back.raw();
        check!(raw.px.iter().all(|p| p >> 24 == 255));
    }
    {
        // The settings in Arabic and with a folder whose name is far too long; every answer about updates fits its line
        let folder = std::mem::replace(&mut settings().folder, "D:\\Clients\\Northwind Industries Holdings International\\Quarterly campaign material\\Screenshots".to_string());
        for (name, arabic, scale) in [("settings-long", false, 1.0), ("settings-long-arabic", true, 1.5)] {
            settings().arabic = arabic;
            let mut menu = snipt::widget::Widget::new(one_screen(1600, 900, scale));
            menu.open = true;
            menu.render();
            shot(&menu.back, name);
            for words in [S::CannotCheck, S::CannotTrust, S::CannotReplace, S::IsLatest, S::IsReady, S::Fetching, S::Checking] {
                check!(measure(&fill(words, "2.10.10"), snipt::rules::LABEL, Face::Ui).w <= 214);
            }
        }
        (settings().folder, settings().arabic) = (folder, false);
    }
    settings().glass = true;
    {
        // Every style of the kit, light and dark: the menu is drawn whole, solid, and its words read on it
        use snipt::surface::{colours, luminance};
        let before = snipt::style::own().clone();
        for style in &snipt::kit::STYLES {
            for dark in [false, true] {
                (snipt::style::own().look, snipt::style::own().colour, settings().dark) = (style.name.to_string(), None, dark);
                let mut menu = new_menu();
                menu.open = true;
                menu.take_glass();
                menu.render();
                shot(&menu.back, &format!("style-{}-{}", style.name.to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" }));
                let raw = menu.back.raw();
                check!(raw.px.iter().all(|p| p >> 24 == 255));
                for zone in &menu.zones {
                    check!(zone.0.left >= 0 && zone.0.right <= menu.back.w && zone.0.bottom <= menu.back.h);
                }
                // the words against the ground they stand on, taken from the picture itself: a quiet spot of the help line
                let ground = raw.at(menu.back.w - 12, menu.back.h / 2);
                let (ink, under) = (luminance(colours().ink), luminance(ground));
                check!((ink.max(under) + 0.05) / (ink.min(under) + 0.05) >= 4.5);
            }
        }
        // The page to choose a style and a colour on, in every style; in Arabic too
        for (i, style) in snipt::kit::STYLES.iter().enumerate() {
            (snipt::style::own().look, snipt::style::own().colour, settings().dark, settings().arabic) = (style.name.to_string(), None, i % 2 == 0, i == 1 || i == 4);
            let mut menu = new_menu();
            (menu.open, menu.styles) = (true, true);
            menu.take_glass();
            menu.render();
            shot(&menu.back, &format!("choose-{}", style.name.to_lowercase().replace(' ', "-")));
            for id in (snipt::widget::STYLE_BACK..=snipt::widget::SHADE_FIRST + 2).filter(|id| ![snipt::widget::STYLE_PAGE, snipt::widget::OWN_COLOUR].contains(id)) {
                check!(menu.zones.iter().any(|z| z.1 == id && z.0.left >= 0 && z.0.right <= menu.back.w && z.0.bottom <= menu.back.h));
            }
        }
        settings().arabic = false;
        {
            // A colour from the wheel is worn at once and exactly, also a pale one on white
            (snipt::style::own().look, snipt::style::own().colour, settings().dark) = ("Windows".to_string(), Some(0xF7D7E6), false);
            let mut menu = new_menu();
            (menu.open, menu.styles) = (true, true);
            menu.render();
            shot(&menu.back, "choose-pale");
            check!(menu.zones.iter().any(|z| z.1 == snipt::widget::OWN_COLOUR)); // "Reset colour" is there with a colour of one's own, and not without
            snipt::style::own().colour = None;
            menu.render();
            check!(!menu.zones.iter().any(|z| z.1 == snipt::widget::OWN_COLOUR));
            snipt::style::own().colour = Some(0x401028);
            menu.render();
            shot(&menu.back, "choose-deep"); // the wheel stays clear beside a dark colour
            snipt::style::own().colour = Some(0xF7D7E6);
            menu.render();
            check!(colours().accent == 0xFFF7D7E6 && luminance(colours().accent_edge) < luminance(colours().accent));
        }
        {
            // Resting on a style's card changes nothing, a click takes it, and every choice can be taken back
            use snipt::style;
            (style::own().look, style::own().colour, style::own().dark, style::own().follow) = ("Windows".to_string(), None, Some(false), true);
            let start = style::own().clone();
            style::choose("Kashkool", None, Some(false));
            for colour in [0x112233, 0x445566, 0x778899] {
                style::pull(colour); // one way over the wheel is one step
            }
            check!(style::own().colour == Some(0x778899) && style::before().unwrap().look == "Kashkool");
            style::undo();
            check!(style::own().look == "Kashkool" && style::own().colour.is_none());
            style::undo();
            check!(*style::own() == start);
        }
        {
            // Styles someone made: worn as a whole, offered beside the eight, kept when only the colour changes
            use snipt::{kit::{self, Made}, style};
            let folder = std::env::temp_dir().join(format!("snipt-own-{}", std::process::id()));
            unsafe { std::env::set_var("KASHKOOL_STYLE", &folder) };
            let made = [
                Made { name: "Night sea".into(), base: "Frosted".into(), colour: Some(0x2EC4B6), dark: Some(true), ground: Some(0x0B2A3C), clear: Some(0.5), round: Some(14.), line: Some(1.), ..Made::default() },
                Made { name: "Rose paper".into(), base: "Kashkool".into(), colour: Some(0xC2476A), dark: Some(false), ground: Some(0xFBE9E7), round: Some(10.), mono: Some(true), ..Made::default() },
                Made { name: "\u{644}\u{64A}\u{644}".into(), base: "Windows".into(), colour: Some(0xF2B134), dark: Some(true), ground: Some(0x241A35), clear: Some(0.6), text: Some(0xF4E9FF), ..Made::default() },
            ];
            check!(made.iter().all(kit::save));
            for (i, one) in made.iter().enumerate() {
                style::choose_made(one);
                let mut menu = new_menu();
                (menu.open, menu.styles) = (true, true);
                menu.take_glass();
                menu.render();
                shot(&menu.back, &format!("own-{i}"));
                for id in snipt::widget::MADE_FIRST..snipt::widget::MADE_FIRST + 3 {
                    check!(menu.zones.iter().any(|z| z.1 == id && z.0.left >= 0 && z.0.right <= menu.back.w && z.0.bottom <= menu.back.h));
                }
                check!(style::shape().name == one.name && style::look().accent == one.colour.unwrap());
                style::tune(Some(0x3366FF), one.dark);
                check!(style::own().worn().is_some() && style::look().accent == 0x3366FF);
                style::undo();
                check!(style::look().accent == one.colour.unwrap());
                (menu.open, menu.styles) = (true, false);
                menu.render();
                shot(&menu.back, &format!("own-menu-{i}"));
            }
            style::choose("Mac", None, Some(false));
            check!(style::own().worn().is_none() && style::made().len() == 3);
            style::undo();
            check!(style::own().worn().is_some());
            _ = std::fs::remove_dir_all(&folder);
            unsafe { std::env::remove_var("KASHKOOL_STYLE") };
            *style::own() = kit::Own { look: "Windows".into(), dark: Some(false), ..kit::Own::default() };
        }
        // Liquid glass over a dark page, a white one, a crowd of tiles, and half white, half black
        for (kind, name) in [(1, "dark"), (2, "bright"), (3, "busy"), (4, "half")] {
            snipt::glass::PRETEND.store(kind, std::sync::atomic::Ordering::Relaxed);
            for dark in [true, false] {
                (snipt::style::own().look, snipt::style::own().colour, settings().dark) = ("Liquid Glass".to_string(), None, dark);
                let mut menu = new_menu();
                menu.take_glass();
                menu.render();
                shot(&menu.back, &format!("liquid-{}-over-{name}", if dark { "dark" } else { "light" }));
            }
        }
        snipt::glass::PRETEND.store(0, std::sync::atomic::Ordering::Relaxed);
        // Clear over a page of words, a white one and a dark one: only its own words are read
        for (kind, name) in [(2, "bright"), (1, "dark")] {
            snipt::glass::PRETEND.store(kind, std::sync::atomic::Ordering::Relaxed);
            for dark in [true, false] {
                (snipt::style::own().look, snipt::style::own().colour, settings().dark) = ("Clear".to_string(), None, dark);
                let of = |what: &str| format!("clear-{}-over-{name}-{what}", if dark { "dark" } else { "light" });
                for (open, what) in [(false, "menu"), (true, "settings")] {
                    let mut menu = new_menu();
                    menu.open = open;
                    menu.take_glass();
                    menu.render();
                    shot(&menu.back, &of(what));
                }
                show_note(&of("note"), ToastKind::Done, l(S::Copied), "860 \u{00D7} 520", None, "", 0);
                // next to nothing of the page is left in the ground, and over the desktop all of it is
                let spread = |ground: Option<snipt::glass::Ground>| match ground {
                    Some(snipt::glass::Ground::Frost(image)) => {
                        let green = image.px.iter().map(|p| p >> 8 & 255);
                        green.clone().max().unwrap_or(0) - green.min().unwrap_or(0)
                    }
                    _ => 255,
                };
                let area = bx(1000, 300, 360, 400);
                let over_words = spread(snipt::glass::behind(area, 1.0));
                snipt::glass::PRETEND.store(3, std::sync::atomic::Ordering::Relaxed); // bright, but no window
                let over_desktop = spread(snipt::glass::behind(area, 1.0));
                snipt::glass::PRETEND.store(kind, std::sync::atomic::Ordering::Relaxed);
                check!(over_words <= 16 && over_desktop > 150);
            }
        }
        snipt::glass::PRETEND.store(0, std::sync::atomic::Ordering::Relaxed);
        // a colour beside the style changes the accent and nothing else
        (snipt::style::own().look, snipt::style::own().colour, settings().dark) = ("Windows".to_string(), Some(0x123456), true);
        check!(colours().accent == 0xFF123456 && colours().accent_text != 0xFF123456);
        *snipt::style::own() = before;
        settings().dark = false;
    }
    {
        // Glass: the same size as what it was made from, no detail left, and dark or light with the theme
        let mut busy = Image::new(301, 203);
        for (i, p) in busy.px.iter_mut().enumerate() {
            *p = if (i / 7 + i / 301 / 5) % 2 == 0 { 0xFFFFFFFF } else { 0xFF2040C0 };
        }
        for dark in [false, true] {
            settings().dark = dark;
            let glass = snipt::glass::frost(&busy, 1.0);
            check!(glass.w == busy.w && glass.h == busy.h);
            let light = |p: Argb| ((p >> 16 & 255) * 77 + (p >> 8 & 255) * 150 + (p & 255) * 29) >> 8;
            let (a, b) = (light(glass.at(150, 100)), light(glass.at(153, 100)));
            check!(a.abs_diff(b) <= 6); // neighbours that were black and white are now alike
            check!(if dark { a < 110 } else { a > 150 });
            check!(glass.px.iter().all(|p| p >> 24 == 255));
        }
    }
    settings().dark = false;
    for i in 0..4 {
        // the longest sentences there are, in both languages
        settings().arabic = i % 2 != 0;
        let mut menu = new_menu();
        menu.beside = true;
        menu.mode = if i < 2 { Command::LongPage } else { Command::Video };
        menu.render();
        shot(&menu.back, &format!("help-{}", i + 1));
        for help in [S::HelpArea, S::HelpFull, S::HelpPage, S::HelpText, S::HelpColour, S::HelpSame, S::HelpVideo, S::HelpNone] {
            let m = layout(l(help), 11.5, Face::Ui, 332.0, true).map(|t| metrics(&t)).unwrap_or_default();
            check!(m.lineCount <= 2 && m.height <= 39.0);
        }
    }
    (settings().dark, settings().arabic) = (false, false);

    let bars = [
        ("bar-1-ready", false, false, 1.0, BarStage::Ready, 0, 1900, true, false), ("bar-2-recording", false, false, 1.0, BarStage::Recording, 72, 1900, true, true),
        ("bar-3-hour", true, false, 1.0, BarStage::Recording, 4521, 1900, true, false), ("bar-4-arabic", false, true, 1.0, BarStage::Ready, 0, 1900, true, true),
        ("bar-5-arabic-recording", true, true, 1.5, BarStage::Recording, 9, 1900, false, true), ("bar-6-saving", false, false, 1.0, BarStage::Saving, 72, 1900, true, true),
        ("bar-7-silent", false, false, 1.0, BarStage::Recording, 5, 1900, false, false), ("bar-8-dark", true, false, 1.0, BarStage::Ready, 0, 1900, false, false),
        ("bar-9-small-screen", false, true, 1.5, BarStage::Ready, 0, 1264, true, true), ("bar-10-portrait", false, false, 1.5, BarStage::Ready, 0, 700, true, true),
    ];
    // inside an Arabic sentence the width still stands left of the height
    settings().arabic = true;
    let mut bar = RecordBar::default();
    (bar.area, bar.lines) = (bx(0, 0, 2560, 1440), 1440);
    let said = bar.note();
    if let Some(line) = layout(&said, 11.5, Face::Ui, 2000.0, false) {
        let at = |what: &str| {
            let (mut x, mut y, mut m) = (0.0, 0.0, Default::default());
            let place = said[..said.find(what).unwrap()].encode_utf16().count() as u32;
            _ = unsafe { line.HitTestTextPosition(place, false, &mut x, &mut y, &mut m) };
            x
        };
        check!(at("2560") < at("1440") && at("،") <= at("2560") + 0.5 && at(" إطار") < at("،"));
    }
    for (name, dark, arabic, scale, stage, seconds, width, pc, mic) in bars {
        (settings().dark, settings().arabic) = (dark, arabic);
        let mut bar = RecordBar::default();
        bar.area = bx(0, 0, 2560, 1440);
        bar.lines = if seconds != 0 { 1080 } else if dark { 2160 } else { 1440 };
        bar.stage = stage;
        bar.on = [pc, mic];
        bar.sound = pc || mic;
        bar.fit_to(width, scale);
        check!(bar.size().w <= width);
        bar.seconds = seconds;
        bar.render();
        shot(&bar.back, name);
        for zone in &bar.zones {
            check!(zone.0.left >= 0 && zone.0.right <= bar.back.w);
        }
        check!(bar.parts().len() == bar.zones.len() && bar.parts().iter().all(|p| !p.name.is_empty()));
    }
    (settings().dark, settings().arabic) = (false, false);

    let rig = Rig::new(Mode::Area);
    let picture = crop(&rig.desktop, bx(140, 90, 860, 520)).map(ImageRef::new);
    let before = (snipt::style::own().look.clone(), settings().dark);
    for (style, dark) in snipt::kit::STYLES.iter().flat_map(|s| [(s, true), (s, false)]) {
        (snipt::style::own().look, settings().dark) = (style.name.to_string(), dark);
        let mut bar = RecordBar::default();
        bar.area = bx(0, 0, 2560, 1440);
        (bar.lines, bar.stage, bar.on, bar.sound) = (1440, BarStage::Ready, [true, true], true);
        bar.fit_to(1900, 1.0);
        bar.render();
        shot(&bar.back, &format!("each-{}-{}-bar", style.name.to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" }));
        show_note(&format!("each-{}-{}-note", style.name.to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" }), ToastKind::Done, l(S::Copied), "860 \u{00D7} 520", picture.clone(), "", 0);
    }
    (snipt::style::own().look, settings().dark) = before;
    show_note("toast-1-copied", ToastKind::Done, l(S::Copied), "860 \u{00D7} 520", picture.clone(), "", 0);
    show_note("toast-2-saved", ToastKind::Done, l(S::Saved), "Snipt 2026-12-21 at 16.29.05.png", picture, "x", 0);
    show_note("toast-6-video", ToastKind::Done, l(S::Saved), "Snipt 2026-12-21 at 16.29.05.mp4", None, "x", 0);
    show_note("toast-3-colour", ToastKind::Done, l(S::ColourCopied), "#FFF7D6", None, "", 0xFFFFF7D6);
    show_note("toast-4-problem", ToastKind::Problem, l(S::NoText), l(S::NoTextNote), None, "", 0);
    show_note("toast-5-wait", ToastKind::Wait, l(S::Area), "3", None, "", 0);
}

// ---------------------------------------------------------------- unkind but real situations

fn test_worst_cases() {
    use snipt::popups::ToastKind;
    use snipt::widget;
    // Widget: longest shortcuts, awkward folders, small screens at high zoom
    let homes = [
        ("worst-1-widget-long", "\\\\studio-nas-01\\Shared drives\\Client work 2026\\Northwind Industries Holdings rebrand screenshots final (2)"),
        ("worst-2-widget-arabic-folder", "D:\\صور\\لقطات الشاشة لمشروع الهوية البصرية الجديدة"),
        ("worst-3-widget-drive", "D:\\"),
    ];
    let widget_key = settings().widget_key;
    settings().widget_key = key(0x22, 8 | 2 | 1 | 4);
    for (name, folder) in homes {
        settings().folder = folder.to_string();
        let mut menu = new_menu();
        menu.open = true;
        menu.recording = widget::AREA_KEY;
        menu.focus = widget::FOLDER;
        menu.render();
        shot(&menu.back, name);
    }
    settings().widget_key = widget_key;
    for (w, h, scale) in [(1280, 672, 1.5), (1366, 720, 1.25), (1024, 552, 1.0), (3840, 2088, 2.0)] {
        let mut menu = new_menu();
        menu.open = true;
        menu.fit_to(&Screen { bounds: bx(0, 0, w, h + 48), work: bx(0, 0, w, h), scale, primary: true });
        check!(menu.size().h <= h && menu.size().w <= w);
    }

    {
        // A portrait 1080p monitor at 150%, sitting to the left of the main one
        let mut overlay = Box::new(Overlay::new(Mode::Area, Box::new(|_, _, r, _| check!(r.left == -980 && r.top == -300))));
        let screens = [one_screen(1600, 900, 1.0), Screen { bounds: bx(-1080, -400, 1080, 1920), work: bx(-1080, -400, 1080, 1848), scale: 1.5, primary: false }];
        overlay.load(desktop(2680, 1920, 1.0), &screens, &[], point(-500, 300));
        overlay.down(point(100, 100));
        overlay.drag(point(700, 600), false);
        overlay.up(point(700, 600), false);
        tap(&mut overlay, 'N');
        for item in &overlay.items {
            check!(item.r.left >= 0 && item.r.right <= 1080);
        }
        click(&mut overlay, 300, 300);
        if let Some(last) = overlay.shapes.last_mut() {
            last.number = 128;
        }
        overlay.render(&bx(0, 0, 2680, 1920));
        shot(&overlay.back, "worst-4-portrait-monitor");
        overlay.key_down(0x0D, false, false);
    }
    {
        // One pixel, and a label far longer than the picture
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(300, 300), point(900, 500));
        tap(&mut rig.overlay, 'T');
        click(&mut rig.overlay, 320, 330);
        for c in "Aleksandra Wiśniewska-Kowalczyk asked for the Northwind Industries Holdings cover to be moved before the board meeting\rsecond line 😀 done".encode_utf16() {
            rig.overlay.type_char(c);
        }
        rig.picture("worst-5-long-label");
        check!(rig.overlay.shapes.last().is_some_and(|s| label_box(s).right <= rig.overlay.selection.right));
        rig.overlay.key_down(ESC, false, false);
        rig.overlay.key_down('P' as u32, true, false);
        check!(rig.finish() == Finish::Pin && rig.result().is_some_and(|r| r.w == 600 && r.h == 200));
        let dot = flatten(&rig.desktop, bx(5, 5, 1, 1), &[], 8.0, 15);
        check!(dot.is_some_and(|d| d.w == 1 && !snipt::output::encode(&d, false).is_empty() && !snipt::output::encode(&d, true).is_empty()));
    }
    let toast = |name: &str, title: &str, note: &str, image: Option<Image>| check!(show_note(name, ToastKind::Done, title, note, image.map(ImageRef::new), "", 0) <= 560);
    toast("worst-6-toast-long", l(S::TextCopied), "Send the signed agreement to bartholomew.fitzgerald@northwind-industries-holdings.example.com", None);
    toast("worst-7-toast-dot", l(S::Copied), "1 × 1", Some(Image::new(1, 1)));
    toast("worst-8-toast-wide", l(S::Copied), "15360 × 2160", crop(&desktop(4000, 200, 1.0), bx(0, 0, 4000, 200)));
    settings().arabic = true;
    toast("worst-9-toast-arabic", l(S::TextCopied), "أرسل الاتفاقية الموقعة إلى فريق التصميم قبل نهاية يوم الخميس القادم من فضلك", None);
    settings().arabic = false;
}

/// The clipboard belongs to the window station, so a private one lets this run without touching what the user has copied.
fn clipboard_test() {
    use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::System::StationsAndDesktops::*;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    use windows::core::{PCWSTR, w};
    unsafe {
        let station = CreateWindowStationW(PCWSTR::null(), 0, 0x37F, None);
        if !station.as_ref().is_ok_and(|s| SetProcessWindowStation(*s).is_ok()) {
            println!("  clipboard test skipped: no private window station");
            return;
        }
        let desk = CreateDesktopW(w!("clip"), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), 0x10000000, None);
        if !desk.as_ref().is_ok_and(|d| SetThreadDesktop(*d).is_ok()) {
            println!("  clipboard test skipped: no private desktop");
            return;
        }
        snipt::output::MAY_USE_CLIPBOARD.store(true, Relaxed);
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, None, None, None, None).unwrap_or_default();
        snipt::set_main_window(window);
        let format = |name: PCWSTR| GetClipboardData(RegisterClipboardFormatW(name)).is_ok_and(|h| !h.is_invalid());
        let plain = |id: u32| GetClipboardData(id).ok().filter(|h| !h.is_invalid());
        let mut image = Image::new(5, 3);
        for i in 0..15 {
            image.px[i] = 0xFF000000 | (i as u32 * 0x111111);
        }
        check!(snipt::output::copy_image(&image, None).0);
        check!(OpenClipboard(Some(window)).is_ok());
        let dib = plain(8);
        check!(dib.is_some() && format(w!("PNG")) && plain(2).is_some()); // the last one Windows makes from the first
        if let Some(dib) = dib {
            let memory = windows::Win32::Foundation::HGLOBAL(dib.0);
            let data = GlobalLock(memory) as *const u8;
            let header = &*(data as *const BITMAPINFOHEADER);
            check!(header.biWidth == 5 && header.biHeight == 3 && header.biBitCount == 24);
            let last_row = std::slice::from_raw_parts(data.add(size_of::<BITMAPINFOHEADER>()), 48); // bottom row first, padded to 16 bytes
            check!(last_row[0] == 0xAA && last_row[3] == 0xBB && last_row[16] == 0x55 && last_row[32] == 0x00);
            _ = GlobalUnlock(memory);
        }
        _ = CloseClipboard();
        // The same picture as a file, in the chosen format, for whatever cannot take a picture
        let file = || {
            let mut path = [0u16; 260];
            check!(OpenClipboard(Some(window)).is_ok());
            let drop = plain(15).map(|h| HDROP(h.0));
            check!(drop.is_some_and(|d| DragQueryFileW(d, 0xFFFFFFFF, None) == 1 && DragQueryFileW(d, 0, Some(&mut path)) != 0));
            _ = CloseClipboard();
            text(&path)
        };
        let pixels = |path: &str, magic: &[u8]| std::fs::read(path).is_ok_and(|bytes| bytes.starts_with(magic)) && snipt::output::load_image_file(path, None).is_some_and(|i| i.w == 5 && i.h == 3);
        let first = file();
        check!(!first.contains('~') && first.ends_with(".png") && pixels(&first, b"\x89PNG"));
        settings().jpg = true;
        let taken = SYSTEMTIME { wYear: 2026, wMonth: 12, wDayOfWeek: 1, wDay: 21, wHour: 9, wMinute: 8, wSecond: 7, wMilliseconds: 0 };
        check!(snipt::output::copy_image(&image, Some(&taken)).0);
        let second = file();
        check!(second.contains("\\Snipt 2026-12-21 at 09.08.07.jpg") && pixels(&second, b"\xFF\xD8"));
        check!(snipt::output::copy_image(&image, Some(&taken)).0 && file() == second); // marking up a capture does not pile up files
        check!(OpenClipboard(Some(window)).is_ok());
        check!(format(w!("JFIF")) && !format(w!("PNG")) && plain(8).is_some());
        _ = CloseClipboard();
        settings().jpg = false;
        // eight days go by
        let aged = CreateFileW(PCWSTR(wide(&second).as_ptr()), FILE_WRITE_ATTRIBUTES.0, FILE_SHARE_MODE(0), None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None);
        let now = windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime();
        let ticks = ((now.dwHighDateTime as u64) << 32 | now.dwLowDateTime as u64) - 8 * 864000000000;
        let then = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        check!(aged.as_ref().is_ok_and(|a| SetFileTime(*a, None, None, Some(&then)).is_ok()));
        if let Ok(aged) = aged {
            _ = CloseHandle(aged);
        }
        snipt::output::sweep_copies();
        check!(!exists(&second) && exists(&first));
        check!(snipt::output::copy_text("مرحبا hello"));
        check!(OpenClipboard(Some(window)).is_ok());
        let said = plain(13).map(|h| {
            let memory = windows::Win32::Foundation::HGLOBAL(h.0);
            let words = PCWSTR(GlobalLock(memory) as *const u16).to_string().unwrap_or_default();
            _ = GlobalUnlock(memory);
            words
        });
        check!(said.as_deref() == Some("مرحبا hello"));
        _ = CloseClipboard();
        check!(snipt::output::copy_file_path("C:\\Windows\\صور\\clip.mp4")); // a finished video, ready to paste into a folder or a chat
        check!(file() == "C:\\Windows\\صور\\clip.mp4");
        _ = DestroyWindow(window);
        snipt::set_main_window(HWND::default());
    }
}

/// The files that copies leave for pasting, which in a test go to a folder of this run's own
fn forget_copies() {
    let folder = std::env::temp_dir().join(format!("Snipt-test-{}", pid()));
    let Ok(files) = std::fs::read_dir(&folder) else { return };
    for file in files.flatten() {
        if file.file_name().to_string_lossy().starts_with("Snipt ") {
            _ = std::fs::remove_file(file.path());
        }
    }
    check!(std::fs::remove_dir(&folder).is_ok());
}

pub fn settle(milliseconds: u64) {
    let end = ticks() + milliseconds;
    let mut msg = MSG::default();
    unsafe {
        while ticks() < end {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            sweep_retired();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// Waits for something to happen, for as long as a busy PC may need.
pub fn until(done: impl Fn() -> bool) -> bool {
    let end = ticks() + 15000;
    while ticks() < end {
        if done() {
            return true;
        }
        settle(10);
    }
    done()
}

/// Waits for one message to this thread, and gives back what came with it.
pub fn wait_for(wanted: u32, timeout: u64) -> Option<(usize, isize)> {
    let end = ticks() + timeout;
    let mut msg = MSG::default();
    unsafe {
        while ticks() < end {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == wanted {
                    return Some((msg.wParam.0, msg.lParam.0));
                }
                _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    None
}

pub fn open_mailbox() {
    if snipt::main_window().is_invalid() {
        let window = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), windows::core::w!("STATIC"), windows::core::w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) };
        snipt::set_main_window(window.unwrap_or_default());
    }
}

/// Calls the takeover code the way Windows would. Nothing is pressed for real.
fn test_takeover() {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    open_mailbox();
    // The code looks at which keys are really held down, so wait for a moment when whoever uses this PC holds none.
    let held = || [0x10, 0x11, 0x12, 0x5B, 0x5C].iter().any(|k| unsafe { GetAsyncKeyState(*k) } as u16 & 0x8000 != 0);
    for _ in 0..500 {
        if !held() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let key = |vk: u32, down: bool| {
        let k = KBDLLHOOKSTRUCT { vkCode: vk, ..Default::default() };
        unsafe { app::on_key(0, WPARAM(if down { WM_KEYDOWN } else { WM_KEYUP } as usize), LPARAM(&k as *const _ as isize)).0 }
    };
    check!(key(0x2C, true) == 1); // swallowed, so Snipping Tool never hears of it
    check!(wait_for(snipt::WM_SNIPT, 200).is_some_and(|(command, _)| command == Command::Area as usize));
    check!(key(0x2C, true) == 1); // holding the key down does not start a second capture
    check!(wait_for(snipt::WM_SNIPT, 60).is_none());
    check!(key(0x2C, false) == 1);
    check!(key('S' as u32, true) == 0 && key('S' as u32, false) == 0); // typing an S still types an S
    check!(key('R' as u32, true) == 0 && key('R' as u32, false) == 0);
    check!(key('A' as u32, true) == 0 && key(0x5B, true) == 0);
    check!(wait_for(snipt::WM_SNIPT, 60).is_none());
    // Print Screen goes down and the lock screen hides its letting go. After the unlock the first press works
    check!(key(0x2C, true) == 1 && wait_for(snipt::WM_SNIPT, 200).is_some());
    app::keys_anew();
    check!(key(0x2C, true) == 1 && wait_for(snipt::WM_SNIPT, 200).is_some_and(|(command, _)| command == Command::Area as usize));
    // The same with nothing to tell Snipt, as after a question from Windows: a press after a second of silence is a new one
    std::thread::sleep(std::time::Duration::from_millis(1100));
    check!(key(0x2C, true) == 1 && wait_for(snipt::WM_SNIPT, 200).is_some());
    check!(key(0x2C, false) == 1);
}

fn test_escape_taps() {
    let tap = |taps: &mut app::EscapeTaps, at: u64| {
        let (first, again, up) = (taps.enough(true, at), taps.enough(true, at + 20), taps.enough(false, at + 60));
        first && !again && !up
    };
    let mut quick = app::EscapeTaps::default();
    check!(!quick.enough(true, 900) && !quick.enough(false, 950)); // held since before
    check!(!tap(&mut quick, 1000) && !tap(&mut quick, 1200) && tap(&mut quick, 1400));
    check!(!tap(&mut quick, 1600)); // only once
    let mut slow = app::EscapeTaps::default();
    slow.enough(false, 0);
    check!(!tap(&mut slow, 1000) && !tap(&mut slow, 2000) && !tap(&mut slow, 3000) && !tap(&mut slow, 3200) && tap(&mut slow, 3400));
}

fn test_reading() {
    open_mailbox();
    let mut s = Surface::default();
    s.create(640, 150);
    s.begin(None);
    s.fill(&bx(0, 0, 640, 150), 0xFFFFFFFF);
    s.say("Revenue grew in every region", &bx(20, 10, 600, 40), 20.0, 0xFF222222, Align::Left);
    s.say("Invoice 10482 is due on Friday", &bx(20, 55, 600, 30), 14.0, 0xFF444444, Align::Left);
    s.say("المبيعات ارتفعت في كل منطقة", &bx(20, 95, 600, 40), 20.0, 0xFF222222, Align::Left);
    s.end();
    let start = ticks();
    snipt::ocr::read_text_async(ImageRef::new(s.to_image()));
    let got = wait_for(snipt::WM_TEXT_READY, 15000);
    check!(got.is_some());
    let Some((what, said)) = got else { return };
    let said: Box<String> = unsafe { take(LPARAM(said)) };
    if what == snipt::ocr::Read::NoLanguage as usize {
        println!("  reading test skipped: no recognition language installed");
        return;
    }
    println!("  read {} characters in {} ms", said.chars().count(), ticks() - start);
    check!(said.contains("Revenue grew in every region"));
    check!(said.contains("10482"));
    if said.contains("المبيعات") {
        check!(said.contains("المبيعات ارتفعت في كل منطقة")); // only where Arabic is installed
    }
    if !SHOTS.get().is_empty() {
        _ = std::fs::write(format!("{}\\read.txt", SHOTS.get()), said.as_bytes());
    }
}

fn inside(items: &[Item], w: i32, h: i32) {
    for item in items {
        check!(item.r.left >= 0 && item.r.right <= w && item.r.top >= 0 && item.r.bottom <= h);
    }
}

fn test_overlay() {
    {
        // Hover, then a plain click takes the whole window, with see-through rounded corners
        let mut rig = Rig::new(Mode::Area);
        rig.overlay.hint = true;
        rig.overlay.drag(point(420, 330), false);
        rig.picture("overlay-1-hover");
        // Everything is dimmed until something is selected, what the pointer is on a little less
        let plain = rig.desktop.at(700, 500);
        let seen = rig.overlay.back.to_image();
        check!(plain == 0xFFFFFFFF && (seen.at(700, 500) & 255) > 200 && (seen.at(700, 500) & 255) < 235 && (seen.at(1300, 400) & 255) < (rig.desktop.at(1300, 400) & 255) * 7 / 10);
        click(&mut rig.overlay, 420, 330);
        check!(rig.overlay.stage == Stage::Ready);
        check!(rig.overlay.selection.w() == 860 && rig.overlay.selection.h() == 520);
        rig.overlay.key_down(0x0D, false, false);
        check!(rig.finish() == Finish::Copy && rig.result().is_some_and(|r| r.alpha && r.at(0, 0) >> 24 == 0 && r.at(100, 100) >> 24 == 255));
    }
    {
        // A dragged area comes back exactly as it was on screen
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(160, 130), point(700, 420));
        check!(rig.overlay.stage == Stage::Ready);
        rig.picture("overlay-2-selected");
        rig.overlay.key_down('C' as u32, true, false);
        check!(rig.finish() == Finish::Copy && rig.result().is_some_and(|r| !r.alpha && same_pixels(&r, &rig.desktop, rect(160, 130, 700, 420))));
        check!(rig.place().left == 160 && rig.place().bottom == 420);
        rig.overlay.key_down(ESC, false, false);
        check!(rig.count() == 1); // finishing happens once
    }
    {
        // Nudging, resizing and moving
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(200, 200), point(500, 400));
        rig.overlay.key_down(0x27, false, false);
        rig.overlay.key_down(0x28, false, true);
        check!(rig.overlay.selection.left == 201 && rig.overlay.selection.top == 210);
        rig.overlay.key_down(0x27, true, true);
        check!(rig.overlay.selection.w() == 310);
        rig.drag_from(point(511, 410), point(561, 460));
        check!(rig.overlay.selection.w() == 360 && rig.overlay.selection.h() == 250);
        rig.drag_from(point(300, 300), point(310, 320));
        check!(rig.overlay.selection.left == 211 && rig.overlay.selection.top == 230);
        rig.drag_from(point(300, 300), point(-4000, -4000)); // never leaves the screen
        check!(rig.overlay.selection.left == 0 && rig.overlay.selection.top == 0 && rig.overlay.selection.w() == 360);
    }
    {
        // Every tool, undo, redo, text in two directions
        let mut rig = Rig::new(Mode::Area);
        click(&mut rig.overlay, 420, 330);
        tap(&mut rig.overlay, 'B');
        rig.drag_from(point(168, 270), point(470, 298));
        tap(&mut rig.overlay, 'H');
        rig.drag_with(point(176, 215), point(400, 215), true);
        tap(&mut rig.overlay, 'R');
        rig.drag_from(point(530, 380), point(612, 600));
        tap(&mut rig.overlay, 'A');
        rig.drag_from(point(760, 330), point(630, 400));
        tap(&mut rig.overlay, 'N');
        rig.drag_from(point(150, 166), point(152, 168));
        rig.drag_from(point(150, 216), point(152, 218));
        check!(rig.overlay.shapes.len() == 6 && rig.overlay.shapes.last().is_some_and(|s| s.number == 2));
        tap(&mut rig.overlay, 'T');
        tap(&mut rig.overlay, '2');
        click(&mut rig.overlay, 700, 300);
        for c in "Best month yes".encode_utf16() {
            rig.overlay.type_char(c);
        }
        rig.overlay.type_char(8);
        rig.overlay.type_char('t' as u16);
        rig.overlay.key_down(ESC, false, false);
        check!(rig.count() == 0); // Esc ends the typing first
        check!(rig.overlay.shapes.last().is_some_and(|s| text(&s.text) == "Best month yet"));
        click(&mut rig.overlay, 930, 500);
        for c in "أفضل شهر".encode_utf16() {
            rig.overlay.type_char(c);
        }
        rig.overlay.key_down(ESC, false, false);
        check!(rig.overlay.shapes.last().is_some_and(|s| label_box(s).right == 930)); // Arabic grows leftwards from the click
        rig.picture("overlay-3-markup");
        // Clear's bars over words that were captured
        {
            let before = (snipt::style::own().look.clone(), settings().dark);
            for dark in [true, false] {
                (snipt::style::own().look, settings().dark) = ("Clear".to_string(), dark);
                let mut rig = Rig::new(Mode::Area);
                rig.drag_from(point(150, 96), point(990, 196));
                rig.picture(&format!("clear-{}-over-bright-toolbar", if dark { "dark" } else { "light" }));
            }
            (snipt::style::own().look, settings().dark) = before;
        }
        // the same in every style
        let before = (snipt::style::own().look.clone(), settings().dark);
        for (style, dark) in snipt::kit::STYLES.iter().flat_map(|s| [(s, true), (s, false)]) {
            (snipt::style::own().look, settings().dark) = (style.name.to_string(), dark);
            rig.overlay.look_changed();
            rig.picture(&format!("each-{}-{}-toolbar", style.name.to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" }));
        }
        (snipt::style::own().look, settings().dark) = before;
        rig.overlay.look_changed();
        let total = rig.overlay.shapes.len();
        rig.overlay.key_down('Z' as u32, true, false);
        check!(rig.overlay.shapes.len() == total - 1);
        rig.overlay.key_down('Y' as u32, true, false);
        check!(rig.overlay.shapes.len() == total);
        tap(&mut rig.overlay, 'V');
        rig.overlay.down(point(612, 500)); // pick up the rectangle by its edge
        rig.overlay.drag(point(632, 510), false);
        rig.overlay.up(point(632, 510), false);
        check!(rig.overlay.shapes[2].points[1].x == 632.0 && rig.overlay.shapes[2].points[1].y == 610.0);
        rig.picture("overlay-4-moving");
        rig.overlay.key_down('Z' as u32, true, false);
        check!(rig.overlay.shapes[2].points[1].x == 612.0);
        rig.overlay.key_down('S' as u32, true, false);
        check!(rig.finish() == Finish::Save && rig.result().is_some());
        // The card number is gone from the final picture
        if let Some(result) = rig.result() {
            check!((40..280).any(|x| result.at(x, 195) != rig.desktop.at(x + 140, 285)));
        }
    }
    {
        // An empty label leaves nothing behind
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(200, 200), point(900, 500));
        tap(&mut rig.overlay, 'T');
        click(&mut rig.overlay, 400, 300);
        click(&mut rig.overlay, 500, 350);
        check!(rig.overlay.shapes.is_empty());
        rig.overlay.key_down('Z' as u32, true, false);
        check!(rig.overlay.shapes.is_empty());
    }
    {
        // Colour, text and long page hand back straight away
        let mut rig = Rig::new(Mode::PickColour);
        rig.overlay.hint = true;
        rig.overlay.drag(point(1200, 500), false);
        rig.picture("overlay-5-colour");
        click(&mut rig.overlay, 1200, 500);
        check!(rig.finish() == Finish::Colour && (rig.colour() & 0xFFFFFF) == 0xFFF7D6);
        let mut words = Rig::new(Mode::CopyText);
        words.drag_from(point(160, 180), point(700, 320));
        check!(words.finish() == Finish::Text && words.result().is_some_and(|r| r.w == 540));
        let mut page = Rig::new(Mode::LongPage);
        page.drag_from(point(160, 180), point(700, 320));
        check!(page.finish() == Finish::LongPage && page.place().h() == 140);
        let mut clicked = Rig::new(Mode::LongPage); // a clicked window is taken without its rounded corners
        clicked.overlay.drag(point(420, 330), false);
        click(&mut clicked.overlay, 420, 330);
        check!(clicked.finish() == Finish::LongPage && clicked.place().w() == 858 && clicked.place().h() == 512);
        let mut film = Rig::new(Mode::Video);
        film.overlay.hint = true;
        film.overlay.drag(point(420, 330), false);
        check!(film.overlay.waiting());
        film.picture("overlay-8-video");
        film.overlay.down(point(420, 330));
        check!(!film.overlay.waiting()); // a press in progress is not thrown away by the shortcut
        film.overlay.up(point(420, 330), false);
        check!(film.finish() == Finish::Video && film.place().w() == 860 && film.result().is_none());
    }
    {
        // "Just copy" skips the tools, unless Ctrl asks for them: held while letting go, or tapped at any time before
        settings().copy_right_away = true;
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(160, 130), point(700, 420));
        check!(rig.finish() == Finish::Copy && rig.result().is_some());
        let (mut holding, mut tapped, mut changed_mind, mut words) = (Rig::new(Mode::Area), Rig::new(Mode::Area), Rig::new(Mode::Area), Rig::new(Mode::CopyText));
        holding.overlay.drag(point(160, 130), false);
        holding.overlay.down(point(160, 130));
        holding.overlay.drag(point(700, 420), false);
        holding.overlay.up(point(700, 420), true);
        check!(holding.count() == 0 && holding.overlay.stage == Stage::Ready && !holding.overlay.items.is_empty());
        tapped.overlay.flip_tools();
        tapped.picture("overlay-9-ctrl");
        tapped.drag_from(point(160, 130), point(700, 420));
        check!(tapped.count() == 0 && tapped.overlay.stage == Stage::Ready);
        changed_mind.overlay.flip_tools();
        changed_mind.overlay.flip_tools();
        changed_mind.drag_from(point(160, 130), point(700, 420));
        check!(changed_mind.finish() == Finish::Copy && changed_mind.count() == 1);
        words.overlay.flip_tools(); // has no tools to show
        words.drag_from(point(160, 180), point(700, 320));
        check!(words.finish() == Finish::Text);
        settings().copy_right_away = false;
        let mut direct = Rig::new(Mode::Area);
        direct.overlay.flip_tools();
        direct.drag_from(point(160, 130), point(700, 420));
        check!(direct.finish() == Finish::Copy);
    }
    {
        // Toolbar buttons, on a selection with no room under or over it, at 150% and in Arabic
        (settings().arabic, settings().dark) = (true, true);
        let mut rig = Rig::sized(Mode::Area, 1.5, 2400, 1350);
        rig.drag_from(point(4, 4), point(2396, 1346));
        inside(&rig.overlay.items, 2400, 1350);
        rig.press(Tool::Arrow as i32);
        check!(rig.overlay.tool == Tool::Arrow);
        rig.drag_from(point(700, 700), point(1000, 500));
        check!(rig.overlay.shapes.len() == 1);
        rig.picture("overlay-6-arabic-dark-150");
        (settings().arabic, settings().dark) = (false, false);
    }
    {
        // The pointer stops on the last pixel of the screen, and that pixel belongs to the area, from either side
        for (a, b) in [(point(900, 500), point(1599, 899)), (point(1599, 899), point(900, 500))] {
            let mut rig = Rig::new(Mode::Area);
            rig.drag_from(a, b);
            check!(rig.overlay.selection == bx(900, 500, 700, 400));
        }
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(900, 500), point(1200, 700));
        rig.drag_from(point(1200, 700), point(1599, 899));
        check!(rig.overlay.selection == bx(900, 500, 700, 400));
    }
    {
        // Writing: the box stays in the picture, and the keys do what they do in any text
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(200, 200), point(1000, 600));
        let write = |o: &mut Overlay, words: &str| words.encode_utf16().for_each(|c| o.type_char(c));
        let key = |o: &mut Overlay, key: VIRTUAL_KEY, ctrl: bool| _ = o.key_down(key.0 as u32, ctrl, false);
        tap(&mut rig.overlay, 'T');
        for (x, y, words) in [(260, 300, "اتصل بـ DUNE الساعة 5:30 غداً"), (985, 590, "Call DUNE at half past five"), (214, 214, "Corner"), (986, 214, "Corner")] {
            click(&mut rig.overlay, x, y);
            write(&mut rig.overlay, words);
            key(&mut rig.overlay, VK_ESCAPE, false);
            let (b, all) = (label_box(rig.overlay.shapes.last().unwrap()), rig.overlay.selection);
            check!(b.left >= all.left && b.top >= all.top && b.right <= all.right && b.bottom <= all.bottom);
        }
        rig.picture("overlay-10-text-at-edges");
        click(&mut rig.overlay, 600, 400);
        write(&mut rig.overlay, "one two\rthree\rfour");
        let now = |o: &Overlay| text(&o.shapes.last().unwrap().text);
        let o = &mut rig.overlay;
        key(o, VK_HOME, false);
        write(o, "a");
        check!(now(o) == "one two\nthree\nafour");
        key(o, VK_UP, false);
        key(o, VK_END, false);
        write(o, "b");
        check!(now(o) == "one two\nthreeb\nafour");
        key(o, VK_HOME, false);
        key(o, VK_UP, false);
        write(o, "c");
        check!(now(o) == "cone two\nthreeb\nafour");
        key(o, VK_DOWN, false);
        key(o, VK_DOWN, false);
        key(o, VK_DOWN, false);
        write(o, "d");
        check!(now(o) == "cone two\nthreeb\nafourd");
        key(o, VK_HOME, true);
        write(o, "e");
        check!(now(o) == "econe two\nthreeb\nafourd");
        key(o, VK_Z, true);
        key(o, VK_Z, true);
        check!(now(o) == "cone two\nthreeb\nafour");
        key(o, VK_Y, true);
        check!(now(o) == "cone two\nthreeb\nafourd");
        for _ in 0..20 {
            key(o, VK_Z, true);
        }
        check!(now(o).is_empty());
        write(o, "red green blue");
        key(o, VK_Z, true);
        check!(now(o) == "red green ");
        o.type_char(127);
        check!(now(o) == "red ");
    }
    {
        // A tiny selection in the corner still gets a full toolbar on screen
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(1580, 880), point(1598, 898));
        inside(&rig.overlay.items, 1600, 900);
        rig.picture("overlay-7-tiny-corner");
    }
}

/// Runs it on a thread of its own, and says whether it came back in time.
pub fn finishes_in(milliseconds: u64, work: fn()) -> bool {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        work();
        _ = done.send(());
    });
    wait.recv_timeout(std::time::Duration::from_millis(milliseconds)).is_ok()
}

// ---------------------------------------------------------------- by hand

/// snipt-tests.exe longpage x y width height out.png [window title]: scrolls whatever is really there, with the app's own code.
/// With a title it scrolls that window without touching the mouse.
fn long_page(a: &[String]) -> i32 {
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    open_mailbox();
    let n = |i: usize| a[i].parse::<i32>().unwrap_or(0);
    if let Some(title) = a.get(5) {
        let window = unsafe { FindWindowW(windows::core::PCWSTR::null(), windows::core::PCWSTR(wide(title).as_ptr())).unwrap_or_default() };
        snipt::longpage::WHEEL_TO.store(window.0 as isize, Relaxed);
    }
    let start = ticks();
    snipt::longpage::start_long_page(bx(n(0), n(1), n(2), n(3)));
    let got = wait_for(snipt::WM_SCROLL_DONE, 60000);
    let why = got.map_or(9, |(why, _)| why);
    print!("{}: ", ["reached the end", "stopped with Esc", "the mouse moved", "the page changed", "too long"].get(why).unwrap_or(&"?"));
    let page: Option<ImageRef> = got.and_then(|(_, l)| *unsafe { take::<Option<ImageRef>>(LPARAM(l)) });
    let Some(page) = page else {
        println!("nothing captured");
        return 1;
    };
    println!("{} x {} in {} ms", page.w, page.h, ticks() - start);
    _ = std::fs::write(&a[4], snipt::output::encode(&page, false));
    0
}

/// snipt-tests.exe bench: how long the pause between shortcut and capture screen is on this PC. Reads the screen, keeps nothing.
fn bench() -> i32 {
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    for round in 0..3 {
        println!("{}", if round != 0 { "again" } else { "first capture" });
        let mut from = std::time::Instant::now();
        let mut lap = |name: &str| {
            println!("  {name:<28} {:6.1} ms", from.elapsed().as_secs_f64() * 1000.0);
            from = std::time::Instant::now();
        };
        let all_screens = screens();
        let Some(shot) = grab_screen(virtual_bounds(&all_screens)) else { return 1 };
        lap("copy the screen");
        let windows = visible_windows();
        lap("list windows");
        let mut overlay = Box::new(Overlay::new(Mode::Area, Box::new(|_, _, _, _| {})));
        overlay.load(shot.clone(), &all_screens, &windows, point(500, 500));
        overlay.render(&bx(0, 0, shot.w, shot.h));
        lap("draw the capture screen");
        overlay.render(&bx(400, 400, 300, 300));
        lap("one pointer move");
        overlay.down(point(100, 100));
        overlay.drag(point(1400, 900), false);
        overlay.up(point(1400, 900), false);
        lap("select");
        let out = flatten(&shot, overlay.selection, &[], 0.0, 0);
        lap("cut out 1300 x 800");
        let bytes = out.map_or(0, |out| snipt::output::encode(&out, false).len());
        lap("encode PNG");
        println!("  {} x {} desktop, PNG {} KB", shot.w, shot.h, bytes / 1024);
    }
    0
}

/// parts window-handle x y [x y ...]: what Snipt finds at these points of a real window, and how fast. Sizes only, never contents.
fn parts_at(a: &[String]) -> i32 {
    use snipt::parts::*;
    let window = HWND(a[0].parse::<usize>().unwrap_or(0) as *mut _);
    open_mailbox();
    let mut bounds = Rect::default();
    let mut caption = 0;
    for g in visible_windows() {
        if g.hwnd == window {
            (bounds, caption) = (g.bounds, g.caption);
        }
    }
    println!("window {},{} {}x{}, title bar {caption}", bounds.left, bounds.top, bounds.w(), bounds.h());
    let mut start = std::time::Instant::now();
    let mut old = child_windows(window);
    println!("{} child windows in {:.1} ms", old.len(), start.elapsed().as_secs_f64() * 1000.0);
    let finder = PartFinder::new(snipt::main_window());
    for pair in a[1..].chunks_exact(2) {
        let (x, y) = (pair[0].parse::<i32>().unwrap_or(0), pair[1].parse::<i32>().unwrap_or(0));
        let p = point(bounds.left + x, bounds.top + y);
        println!("at {x},{y}");
        for part in old.iter().filter(|part| part.r.has(p)) {
            println!("     window  {},{} {}x{}", part.r.left - bounds.left, part.r.top - bounds.top, part.r.w(), part.r.h());
        }
        start = std::time::Instant::now();
        finder.look(window, bounds, p);
        while start.elapsed().as_millis() < 2500 {
            let left = 2500 - start.elapsed().as_millis() as u64;
            if wait_for(snipt::WM_PARTS, left).is_none() {
                break;
            }
            println!("   after {:.0} ms", start.elapsed().as_secs_f64() * 1000.0);
            for part in finder.collect() {
                if old.iter().any(|k| k.r == part.r && k.scrolls >= part.scrolls) {
                    continue;
                }
                old.push(part);
                println!("     {:<7} {},{} {}x{}{}", if part.panel { "panel" } else { "piece" }, part.r.left - bounds.left, part.r.top - bounds.top, part.r.w(), part.r.h(), if part.scrolls { " scrolls" } else { "" });
            }
        }
    }
    0
}

fn copy_for_real(kind: &str) -> i32 {
    settings().jpg = kind == "jpg";
    snipt::output::MAY_USE_CLIPBOARD.store(true, Relaxed);
    println!("{}", if snipt::output::copy_image(&desktop(640, 400, 1.0), None).0 { "copied" } else { "could not copy" });
    0
}

fn main() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    TESTING.store(true, Relaxed);
    unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let all: Vec<String> = std::env::args().collect();
    let a = &all[1.min(all.len())..];
    let word = a.first().map_or("", |w| w.as_str());
    let number = |i: usize| a.get(i).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    let on_a_thread = |work: Box<dyn FnOnce() -> i32 + Send>| std::thread::spawn(work).join().unwrap_or(1);
    let code = match (word, a.len()) {
        ("copy", 2..) => copy_for_real(&a[1]),
        ("parts", 4..) => parts_at(&a[1..]),
        ("frames", 6..) => frames_tests::frames_in(&a[1..]),
        ("bench", _) => bench(),
        ("codes", 2..) => sharing_tests::read_codes_in(&a[1]),
        ("gif", 5..) => sharing_tests::gif_test(&a[1..]),
        ("mounts", 2..) => sharing_tests::mounts(&a[1]),
        ("pictures", 2..) => sharing_tests::pictures(&a[1]),
        ("private", 2..) => sharing_tests::private_in(&a[1]),
        ("longpage", 6..) => long_page(&a[1..]),
        ("github", _) => update_tests::github_test(),
        ("update", 3..) => update_tests::update_test(&a[1], &a[2]),
        ("unseen", 3..) => video_tests::unseen_test(number(1), number(2)),
        ("capture", _) => video_tests::capture_test(),
        ("animate", 6..) => video_tests::animate_test(&a[1..]),
        ("record", 8..) => video_tests::record_test(&a[1..]),
        ("encode", 7..) => {
            // encode x width height lines seconds out.mp4, on a fresh thread, the way the recorder runs
            let (x, w, h, lines, seconds, path) = (number(1), number(2), number(3), number(4), number(5), a[6].clone());
            on_a_thread(Box::new(move || snipt::video::encode_test(point(x, 100), w, h, lines, seconds, &path)))
        }
        ("clipboard", _) => {
            finishes_in(10000, clipboard_test);
            forget_copies();
            println!("clipboard: {} checks, {} failed", CHECKS.load(Relaxed), FAILURES.load(Relaxed));
            (FAILURES.load(Relaxed) != 0) as i32
        }
        _ => {
            if !word.is_empty() {
                *SHOTS.get() = word.to_string();
                _ = std::fs::create_dir_all(word);
            }
            test_settings();
            settings().copy_right_away = false; // most of what follows is about the tools
            test_stitching();
            test_sound();
            video_tests::test_hdr();
            test_pieces();
            test_overlay();
            test_modes();
            settings().copy_right_away = false;
            test_parts();
            frames_tests::test_frames();
            test_autocopy();
            test_looks();
            settings().copy_right_away = false;
            test_worst_cases();
            check!(finishes_in(40000, window_tests::swap_test));
            test_takeover();
            test_escape_taps();
            test_reading();
            sharing_tests::test_sharing();
            forget_copies();
            println!("{} checks, {} failed", CHECKS.load(Relaxed), FAILURES.load(Relaxed));
            (FAILURES.load(Relaxed) != 0) as i32
        }
    };
    std::process::exit(code);
}
