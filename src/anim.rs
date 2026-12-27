//! Motion. Windows arrive and leave by sliding and fading, and what is pointed at lights up gradually, all in step with
//! the screen: one frame for every refresh, at whatever rate the monitor runs. Windows itself moves and fades the finished
//! picture of a window, so nothing is redrawn for it and Snipt stays as light as it was.
use crate::base::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Arrives at a window once for every refresh of the screen, for as long as it asked for frames.
pub const WM_FRAME: u32 = WM_APP + 8;

/// Seconds, finely measured.
pub fn now() -> f64 {
    static PER_SECOND: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    let per_second = *PER_SECOND.get_or_init(|| {
        let mut f = 0i64;
        unsafe { _ = QueryPerformanceFrequency(&mut f) };
        f.max(1) as f64
    });
    let mut t = 0i64;
    unsafe { _ = QueryPerformanceCounter(&mut t) };
    t as f64 / per_second
}

/// False in the tests, which look at where things end up. Fading goes on even when Windows was told to show no
/// animations: only what travels or grows stops then (see sliding).
pub fn moving() -> bool {
    !testing()
}

/// May things travel and grow? Not in the tests, and not when Windows' "Animation effects" are off: then they only fade.
pub fn sliding() -> bool {
    if testing() {
        return false;
    }
    let mut on = BOOL(1);
    unsafe { _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on.as_bool()
}
use windows::core::BOOL;

// ---------------------------------------------------------------- the clock

static WANT: Mutex<Vec<(isize, bool)>> = Mutex::new(Vec::new()); // window, and whether a frame is still on its way to it
static RUNNING: AtomicBool = AtomicBool::new(false);

fn ticker() {
    let mut last = 0.0;
    loop {
        // Returns when Windows has put the next picture on the screen
        if unsafe { DwmFlush() }.is_err() || now() - last < 0.002 {
            std::thread::sleep(std::time::Duration::from_millis(6));
        }
        last = now();
        let mut want = WANT.lock().unwrap();
        want.retain_mut(|(window, waiting)| {
            if *waiting {
                return true; // it is busy: one frame at a time, never a queue of them
            }
            *waiting = true;
            unsafe { PostMessageW(Some(HWND(*window as _)), WM_FRAME, WPARAM(0), LPARAM(0)) }.is_ok()
        });
        if want.is_empty() {
            RUNNING.store(false, Ordering::Relaxed);
            return; // nothing moves: no thread, no work
        }
    }
}

/// Starts WM_FRAME coming to this window.
pub fn want_frames(hwnd: HWND) {
    let mut want = WANT.lock().unwrap();
    if !want.iter().any(|w| w.0 == hwnd.0 as isize) {
        want.push((hwnd.0 as isize, false));
    }
    if !RUNNING.swap(true, Ordering::Relaxed) {
        std::thread::spawn(ticker);
    }
}

pub fn no_more_frames(hwnd: HWND) {
    WANT.lock().unwrap().retain(|w| w.0 != hwnd.0 as isize);
}

/// Every WM_FRAME is answered with this, so the next one can come.
pub fn frame_taken(hwnd: HWND) {
    for w in WANT.lock().unwrap().iter_mut() {
        if w.0 == hwnd.0 as isize {
            w.1 = false;
        }
    }
}

// ---------------------------------------------------------------- curves

/// Fast at first, then settling: how something that arrives should move.
pub fn settle(t: f32) -> f32 {
    let t = 1.0 - t.clamp(0.0, 1.0);
    1.0 - t * t * t * t
}

/// Slow at first, then fast: how something that leaves should move.
pub fn hurry(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t
}

pub fn mix(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// One colour on its way to another.
pub fn blend(from: Argb, to: Argb, t: f32) -> Argb {
    let t = (t.clamp(0.0, 1.0) * 256.0) as u32;
    let part = |shift: u32| ((((from >> shift) & 255) * (256 - t) + ((to >> shift) & 255) * t) >> 8) << shift;
    part(24) | part(16) | part(8) | part(0)
}

/// A value that follows where it should be, quickly but never in one jump: how lit a button is, how far a list has scrolled.
#[derive(Clone, Copy, Default)]
pub struct Level {
    pub now: f32,
    pub goal: f32,
    seen: f64,
}
impl Level {
    pub const fn at(value: f32) -> Level {
        Level { now: value, goal: value, seen: 0.0 }
    }
    pub fn set(&mut self, goal: f32) {
        if self.resting() {
            self.seen = now();
        }
        self.goal = goal;
        if !moving() {
            self.now = goal;
        }
    }
    pub fn jump(&mut self, value: f32) {
        self.now = value;
        self.goal = value;
    }
    pub fn resting(&self) -> bool {
        self.now == self.goal
    }
    /// Moves on by the time that has passed. `speed` is how much of the way it goes in a second, roughly: 18 is quick, 10 gentle.
    pub fn step(&mut self, speed: f32) -> bool {
        if self.resting() {
            return false;
        }
        let t = now();
        let passed = ((t - self.seen) as f32).clamp(0.0, 0.05);
        self.seen = t;
        self.now += (self.goal - self.now) * (1.0 - (-passed * speed).exp());
        if (self.goal - self.now).abs() < 0.004 {
            self.now = self.goal;
        }
        true
    }
}

// ---------------------------------------------------------------- whole windows

#[derive(PartialEq, Clone, Copy)]
pub enum Step {
    Moving,
    Arrived,
    Left,
}

/// A window on its way in or out. The window has to be a layered one (WS_EX_LAYERED).
pub struct Motion {
    start: f64,
    length: f64,
    slide: (i32, i32),
    /// Where the window rests.
    pub home: Rect,
    /// How solid it is at rest, 0 to 255.
    pub solid: u8,
    pub leaving: bool,
    pub active: bool,
}
impl Default for Motion {
    fn default() -> Self {
        Motion { start: 0.0, length: 0.0, slide: (0, 0), home: Rect::default(), solid: 255, leaving: false, active: false }
    }
}
impl Motion {
    fn show(&self, hwnd: HWND, t: f32) {
        // t: 0 away and unseen, 1 at home
        unsafe {
            _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), (self.solid as f32 * t.clamp(0.0, 1.0)).round() as u8, LWA_ALPHA);
            let (x, y) = ((self.slide.0 as f32 * (1.0 - t)).round() as i32, (self.slide.1 as f32 * (1.0 - t)).round() as i32);
            _ = SetWindowPos(hwnd, None, self.home.left + x, self.home.top + y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING);
        }
    }

    /// Slides in from `slide` pixels away while it fades in. Call it before the window is shown.
    pub fn arrive(&mut self, hwnd: HWND, home: Rect, slide: (i32, i32)) {
        let slide = if sliding() { slide } else { (0, 0) };
        *self = Motion { start: now(), length: crate::rules::ARRIVE, slide, home, solid: self.solid, leaving: false, active: moving() };
        self.show(hwnd, if self.active { 0.0 } else { 1.0 });
        if self.active {
            want_frames(hwnd);
        }
    }

    /// The same, in a time of its own choosing.
    pub fn arrive_in(&mut self, hwnd: HWND, home: Rect, slide: (i32, i32), seconds: f64) {
        self.arrive(hwnd, home, slide);
        self.length = seconds;
    }

    /// There at once, with no way in: for a window that takes the place of another.
    pub fn stay(&mut self, hwnd: HWND, home: Rect) {
        *self = Motion { home, solid: self.solid, ..Default::default() };
        self.show(hwnd, 1.0);
    }

    /// Fades out while it slides away. True when it left at once, and the window can be closed now.
    pub fn leave(&mut self, hwnd: HWND, slide: (i32, i32)) -> bool {
        if !moving() {
            return true;
        }
        if !self.leaving {
            let slide = if sliding() { slide } else { (0, 0) };
            *self = Motion { start: now(), length: crate::rules::LEAVE, slide, home: if self.home.empty() { window_rect(hwnd) } else { self.home }, solid: self.solid, leaving: true, active: true };
            want_frames(hwnd);
        }
        false
    }

    /// Stays where it is at once, fully there.
    pub fn settle(&mut self, hwnd: HWND) {
        if self.active && !self.leaving {
            self.active = false;
            self.show(hwnd, 1.0);
        }
    }

    /// For every WM_FRAME. On Left the window is to be closed.
    pub fn step(&mut self, hwnd: HWND) -> Step {
        if !self.active {
            return if self.leaving { Step::Left } else { Step::Arrived };
        }
        let t = ((now() - self.start) / self.length) as f32;
        if self.leaving {
            self.show(hwnd, 1.0 - hurry(t));
        } else {
            self.show(hwnd, settle(t));
        }
        if t < 1.0 {
            return Step::Moving;
        }
        self.active = false;
        if self.leaving { Step::Left } else { Step::Arrived }
    }
}
