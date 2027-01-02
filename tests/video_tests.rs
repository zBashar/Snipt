//! snipt-tests.exe record x y width height seconds lines out.mp4
//! Puts a small window on screen that changes on every refresh of the monitor and films only that window. Each picture
//! carries its own number as a row of black and white blocks, so the file itself shows which picture landed in each frame.
use crate::*;
use snipt::video::*;
use std::sync::atomic::AtomicBool;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::core::w;

static ANIMATING: AtomicBool = AtomicBool::new(false);
static PAINTED: AtomicI32 = AtomicI32::new(0);

fn number(a: &[String], i: usize) -> i32 {
    a.get(i).and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn sleep(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

unsafe fn still_window(r: Rect) -> HWND {
    unsafe {
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("STATIC"), w!(""), WS_POPUP, r.left, r.top, r.w(), r.h(), None, None, None, None).unwrap_or_default();
        _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        hwnd
    }
}

fn animate(r: Rect) {
    unsafe {
        let hwnd = still_window(r);
        let window = GetDC(Some(hwnd));
        let memory = CreateCompatibleDC(Some(window));
        let bitmap = CreateCompatibleBitmap(window, r.w(), r.h());
        SelectObject(memory, bitmap.into());
        let orange = CreateSolidBrush(COLORREF(0x001C4AFF));
        let stock = |which| HBRUSH(GetStockObject(which).0);
        while ANIMATING.load(Relaxed) {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            let n = PAINTED.load(Relaxed);
            FillRect(memory, &bx(0, 0, r.w(), r.h()).win(), stock(GRAY_BRUSH));
            let size = r.w() / 18;
            for bit in 0..16 {
                FillRect(memory, &bx(size * (bit + 1), 0, size, r.h() / 2).win(), stock(if (n >> bit) & 1 != 0 { WHITE_BRUSH } else { BLACK_BRUSH }));
            }
            FillRect(memory, &bx(n * 3 % (r.w() - 40).max(1), r.h() * 5 / 8, 40, r.h() / 4).win(), orange);
            _ = BitBlt(window, 0, 0, r.w(), r.h(), Some(memory), 0, 0, SRCCOPY);
            _ = GdiFlush();
            _ = DwmFlush();
            PAINTED.fetch_add(1, Relaxed);
        }
        _ = DeleteObject(orange.into());
        _ = DeleteDC(memory);
        _ = DeleteObject(bitmap.into());
        ReleaseDC(Some(hwnd), window);
        _ = DestroyWindow(hwnd);
    }
}

/// snipt-tests.exe animate x y width height seconds: just the moving window, for filming with the app itself
pub fn animate_test(a: &[String]) -> i32 {
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let area = bx(number(a, 0), number(a, 1), number(a, 2), number(a, 3));
    ANIMATING.store(true, Relaxed);
    let window = std::thread::spawn(move || animate(area));
    sleep(number(a, 4) as u64 * 1000);
    ANIMATING.store(false, Relaxed);
    _ = window.join();
    0
}

pub fn record_test(a: &[String]) -> i32 {
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let area = video_area(bx(number(a, 0), number(a, 1), number(a, 2), number(a, 3)), &screens());
    let (seconds, lines) = (number(a, 4), number(a, 5));
    ANIMATING.store(true, Relaxed);
    let window = std::thread::spawn(move || animate(area));
    // Green, sitting on the picture, and excluded from capture like the recording bar. It must not be in the file.
    let bar = unsafe {
        let bar = still_window(bx(area.left + area.w() / 4, area.bottom - area.h() / 10, area.w() / 2, area.h() / 12));
        _ = SetWindowDisplayAffinity(bar, WDA_EXCLUDEFROMCAPTURE);
        _ = SetWindowPos(bar, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let paint = GetDC(Some(bar));
        let green = CreateSolidBrush(COLORREF(0x0000FF00));
        FillRect(paint, &bx(0, 0, area.w(), area.h()).win(), green);
        _ = DeleteObject(green.into());
        ReleaseDC(Some(bar), paint);
        bar
    };
    sleep(400);
    let mut recorder = Recorder::default();
    let before = PAINTED.load(Relaxed);
    let start = ticks();
    recorder.start(area, lines, a.get(7).is_some_and(|v| v == "sound"), false, &a[6]);
    while recorder.running() && recorder.seconds() < 0.02 {
        sleep(5);
    }
    let ready = ticks() - start;
    sleep(seconds as u64 * 1000);
    // Windows' yellow frame would sit on the outermost pixels of the monitor. Count them there; nothing is kept.
    let screen = screen_at(&screens(), point(area.left, area.top));
    let yellow = grab_screen(bx(screen.bounds.left, screen.bounds.top + 200, 4, 800)).map_or(0, |edge| edge.px.iter().filter(|p| ((*p >> 16) & 255) > 200 && ((*p >> 8) & 255) > 140 && (*p & 255) < 90).count());
    println!("border asked for by Windows: {}, yellow pixels on the screen edge: {yellow}", if recorder.bordered() { "yes" } else { "no" });
    let pictures = PAINTED.load(Relaxed) - before;
    let stopping = ticks();
    recorder.stop();
    let stopping = ticks() - stopping;
    ANIMATING.store(false, Relaxed);
    unsafe { _ = DestroyWindow(bar) };
    _ = window.join();
    let (problem, counts) = (recorder.problem(), recorder.counts());
    println!(
        "{}x{} as {lines}p: problem {}, {} frames written, {} repeated, {} skipped, started in {ready} ms, finished in {stopping} ms, {pictures} pictures shown",
        area.w(), area.h(), problem as i32, counts.frames, counts.repeated, counts.skipped
    );
    (problem != Problem::None || counts.skipped != 0) as i32
}

/// snipt-tests.exe unseen x y: does a screenshot leave out a window that asks to be left out? Shows a small green square briefly.
pub fn unseen_test(x: i32, y: i32) -> i32 {
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (mut seen, mut listed) = ([0usize; 2], [0usize; 2]);
    for hidden in 0..2 {
        unsafe {
            let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP, x, y, 60, 60, None, None, None, None).unwrap_or_default();
            if hidden == 1 {
                _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            }
            _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let dc = GetDC(Some(hwnd));
            let green = CreateSolidBrush(COLORREF(0x0003FE01));
            FillRect(dc, &bx(0, 0, 60, 60).win(), green);
            _ = DeleteObject(green.into());
            ReleaseDC(Some(hwnd), dc);
            _ = GdiFlush();
            for _ in 0..8 {
                _ = DwmFlush();
            }
            if let Some(shot) = grab_screen(bx(x, y, 60, 60)) {
                seen[hidden] = shot.px.iter().filter(|p| **p & 0xFFFFFF == 0x01FE03).count();
            }
            listed[hidden] = visible_windows().iter().filter(|w| w.bounds.left == x && w.bounds.top == y && w.bounds.w() == 60).count();
            _ = DestroyWindow(hwnd);
        }
    }
    println!("green pixels in the screenshot: ordinary window {}, excluded window {}; offered as a window to click: {} and {}", seen[0], seen[1], listed[0], listed[1]);
    (seen[0] != 3600 || seen[1] != 0) as i32
}

/// snipt-tests.exe capture: do the ways screens with HDR on are read give the same picture as the ordinary way, on an ordinary screen?
pub fn capture_test() -> i32 {
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let screen = screen_at(&screens(), point(0, 0));
    let monitor = unsafe { MonitorFromPoint(point(screen.bounds.left, screen.bounds.top).win(), MONITOR_DEFAULTTONEAREST) };
    let mut wrong = 0;
    for (way, name) in ["full range of light", "straight from the graphics card", "colours by Windows"].into_iter().enumerate() {
        let start = ticks();
        let Some(usual) = grab_screen(screen.bounds) else {
            println!("capture: no screen to read here");
            return 0;
        };
        let between = ticks();
        let other = snipt::hdr::grab_by_capture(monitor, 1.0, way); // white is 1 where HDR is off
        let end = ticks();
        let Some(other) = other else {
            println!("capture, {name}: this Windows cannot read the screen that way");
            continue;
        };
        let near = |a: Argb, b: Argb| [0, 8, 16].iter().all(|shift| ((a >> shift & 255) as i32 - (b >> shift & 255) as i32).abs() < 3);
        let same = if other.w == usual.w && other.h == usual.h { usual.px.iter().zip(other.px.iter()).filter(|(a, b)| near(**a, **b)).count() } else { 0 };
        let count = usual.px.len();
        println!("capture, {name}: {} x {} against {} x {}, {:.2}% of the pixels the same, {} ms the usual way, {} ms this way", usual.w, usual.h, other.w, other.h, same as f64 * 100.0 / count as f64, between - start, end - between);
        if other.px.len() == count {
            // where they differ and how, to tell a moved window from a wrong colour
            let off: Vec<usize> = (0..count).filter(|i| !near(usual.px[*i], other.px[*i])).collect();
            for i in off.iter().step_by((off.len() / 8).max(1)) {
                println!("  at {}, {}: {:06X} came out as {:06X}", i % usual.w as usize, i / usual.w as usize, usual.px[*i] & 0xFFFFFF, other.px[*i] & 0xFFFFFF);
            }
        }
        wrong |= (same < count * 98 / 100) as i32;
    }
    wrong
}

/// Screens with HDR on hand over light, not colours. Every colour a program draws must come back as it was, however bright
/// Windows shows white there.
pub fn test_hdr() {
    fn half(v: f32) -> u16 {
        if v < 1.0 / 16384.0 {
            return (v * 16_777_216.0).round() as u16;
        }
        let power = v.log2().floor() as i32;
        ((power + 15) as u16) * 1024 + ((v / 2f32.powi(power) - 1.0) * 1024.0).round() as u16
    }
    fn light(c: u32) -> f32 {
        let v = c as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    }
    for white in [1.0, 2.5, 3.0, 6.0] {
        let dimmer = snipt::hdr::Dimmer::new(white); // 80, 200, 240 and 480 nits
        let ours = |r: u32, g: u32, b: u32| dimmer.colour([r, g, b].map(|c| half(light(c) * white)));
        check!((0..256).all(|c| ours(c, c, c) == 0xFF000000 | c << 16 | c << 8 | c));
        check!(ours(217, 119, 87) == 0xFFD97757 && ours(250, 251, 252) == 0xFFFAFBFC);
        check!(dimmer.colour([half(white * 4.0); 3]) == 0xFFFFFFFF); // an HDR film's brightest white
        let orange = dimmer.colour([half(white * 4.0), half(white * 2.0), half(white * 0.4)]); // keeps its colour
        check!(orange >> 16 & 255 == 255 && (180..196).contains(&(orange >> 8 & 255)) && (orange & 255) < 100);
        check!(dimmer.colour([half(0.2 * white) | 0x8000, 0, 0]) == 0xFF000000); // light below nothing: a colour outside the ordinary ones
    }
}
