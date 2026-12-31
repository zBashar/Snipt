//! Long pages: scroll the window under the selection, copy each step, and join the steps into one image.
use crate::rules;
use crate::anim::{self, Motion, Step, WM_FRAME};
use crate::base::*;
use crate::capture::*;
use crate::popups::Outline;
use crate::settings::settings;
use crate::stitch::{LOST, STILL, Stitcher};
use crate::surface::*;
use crate::words::*;
use crate::{WM_SCROLL_DONE, main_window};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::Relaxed};
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static STOP: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);
static REACHED: AtomicI32 = AtomicI32::new(0);
const STOP_KEY: i32 = 50;

/// In the tests: scroll this window directly and leave the pointer to whoever is using the PC.
pub static WHEEL_TO: AtomicIsize = AtomicIsize::new(0);

fn wheel_to() -> Option<HWND> {
    let to = WHEEL_TO.load(Relaxed);
    (to != 0).then_some(HWND(to as _))
}

/// Why the scrolling ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum PageEnd {
    Whole,
    Stopped,
    MouseMoved,
    PageChanged,
    TooLong,
}
impl PageEnd {
    pub fn from(n: usize) -> PageEnd {
        [PageEnd::Whole, PageEnd::Stopped, PageEnd::MouseMoved, PageEnd::PageChanged, PageEnd::TooLong][n.min(4)]
    }
}

#[derive(Default)]
struct Progress {
    hwnd: HWND,
    back: Surface,
    scale: f32,
    motion: Motion,
}

impl Progress {
    fn render(&mut self) {
        let all = bx(0, 0, self.back.w, self.back.h);
        let mut inside = all.grow(-((12.0 * self.scale) as i32));
        inside.top = 0;
        inside.bottom = all.bottom;
        let arabic = settings().arabic;
        let (start, end) = if arabic { (Align::Right, Align::Left) } else { (Align::Left, Align::Right) };
        self.back.begin(None);
        self.back.fill(&all, INK);
        self.back.say(&format!("{}  {}", l(S::Scrolling), REACHED.load(Relaxed)), &inside, rules::BODY * self.scale, accent(), start);
        self.back.say(l(S::StopScrolling), &inside, rules::BODY * self.scale, PAPER, end);
        self.back.end();
        dirty(self.hwnd, None);
    }
}

impl Window for Progress {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }
    fn set_hwnd(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
    }
    fn on(&mut self, message: u32, w: WPARAM, lp: LPARAM) -> LRESULT {
        match message {
            WM_TIMER => self.render(),
            WM_HOTKEY => STOP.store(true, Relaxed),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => paint(self.hwnd, &self.back),
            WM_FRAME => {
                anim::frame_taken(self.hwnd);
                match self.motion.step(self.hwnd) {
                    Step::Moving => {}
                    Step::Arrived => anim::no_more_frames(self.hwnd),
                    Step::Left => {
                        anim::no_more_frames(self.hwnd);
                        destroy(self.hwnd);
                    }
                }
            }
            WM_CLOSE => {
                unsafe { _ = UnregisterHotKey(Some(self.hwnd), STOP_KEY) };
                stop_timer(self.hwnd, 1);
                if self.motion.leave(self.hwnd, (0, -((6.0 * self.scale) as i32))) {
                    destroy(self.hwnd);
                }
            }
            _ => {
                if message == WM_NCDESTROY {
                    anim::no_more_frames(self.hwnd);
                }
                return default_on(self, message, w, lp);
            }
        }
        LRESULT(0)
    }
}

static OUTLINE: Ui<Option<Box<Outline>>> = Ui::new(None);
static PROGRESS: Ui<Option<Box<Progress>>> = Ui::new(None);

/// With Ctrl down the wheel zooms, with Shift it goes sideways, and Ctrl+L, which starts this, is often still held.
fn wait_for_keys() {
    let held = || key_down(VK_CONTROL) || key_down(VK_SHIFT) || key_down(VK_MENU);
    while !STOP.load(Relaxed) && held() {
        sleep(Duration::from_millis(15));
    }
}

fn scroll(notches: i32) {
    wait_for_keys();
    if let Some(to) = wheel_to() {
        let r = window_rect(to);
        let w = ((-notches * WHEEL_DELTA as i32) as i16 as u16 as usize) << 16;
        let l = ((((r.top + r.bottom) / 2) as i16 as u16 as isize) << 16) | ((r.left + r.right) / 2) as i16 as u16 as isize;
        post(to, WM_MOUSEWHEEL, w, l);
        return;
    }
    let mut wheel = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    wheel.Anonymous.mi.dwFlags = MOUSEEVENTF_WHEEL;
    wheel.Anonymous.mi.mouseData = (-notches * WHEEL_DELTA as i32) as u32;
    unsafe { SendInput(&[wheel], size_of::<INPUT>() as i32) };
}

/// Pages animate their scrolling. Wait until two looks in a row are the same.
fn settled(area: Rect) -> Option<ImageRef> {
    let mut before = grab_screen(area)?;
    for i in 0..24 {
        sleep(Duration::from_millis(30));
        let now = grab_screen(area)?;
        if i > 1 && before.px == now.px {
            return Some(now);
        }
        before = now;
    }
    Some(before) // something on the page never stops moving; the stitcher copes with that
}

/// The wheel goes to whatever is under the pointer, so once the user takes the mouse back there is no going on.
fn mouse_taken(centre: Point) -> bool {
    if wheel_to().is_some() {
        return false;
    }
    let now = cursor();
    (now.x - centre.x).abs() > 40 || (now.y - centre.y).abs() > 40
}

/// "Whole page" means from its beginning, wherever the user happens to have scrolled to.
fn to_top(area: Rect, centre: Point) {
    let Some(mut before) = settled(area) else { return };
    let end = ticks() + 12000;
    while !STOP.load(Relaxed) && !mouse_taken(centre) && ticks() < end {
        scroll(-25);
        let Some(now) = settled(area) else { return };
        if Stitcher::new(&before.px, before.w, before.h).add(&now.px, 0) == STILL {
            return;
        }
        before = now;
    }
}

fn scan(area: Rect) -> (Option<Image>, PageEnd) {
    let mut why = PageEnd::Whole;
    let home = cursor();
    let mut centre = point((area.left + area.right) / 2, (area.top + area.bottom) / 2);
    if wheel_to().is_some() {
        centre = home;
    }
    unsafe { _ = SetCursorPos(centre.x, centre.y) };
    sleep(Duration::from_millis(120));
    let begun = settled(area); // where the user had it
    to_top(area, centre);
    let Some(mut frame) = settled(area) else { return (None, why) };
    let height = frame.h;
    let mut page = Stitcher::new(&frame.px, frame.w, frame.h);
    let (mut notches, mut step, mut still) = (1, 0, 0);
    let mut full = 0; // what one turn of the wheel moves; the last one of a page moves less
    let tallest = 60000.min((400_000_000i64 / 4 / frame.w as i64) as i32); // about 400 MB of pixels
    'page: while !STOP.load(Relaxed) && page.height() < tallest {
        if mouse_taken(centre) {
            why = PageEnd::MouseMoved;
            break;
        }
        scroll(notches);
        match settled(area) {
            Some(now) => frame = now,
            None => break,
        }
        let mut gained = page.add(&frame.px, step * notches);
        for _ in 0..2 {
            if gained != LOST {
                break;
            }
            // caught in the middle of something? look again
            sleep(Duration::from_millis(250));
            match settled(area) {
                Some(now) => frame = now,
                None => break 'page,
            }
            gained = page.add(&frame.px, step * notches);
        }
        if gained == LOST {
            why = PageEnd::PageChanged; // keep what is certain
            break;
        }
        if gained == STILL {
            still += 1;
            if still == 2 {
                break; // the end; the second try gives late content a chance to load
            }
            sleep(Duration::from_millis(250));
            continue;
        }
        still = 0;
        step = 1.max(gained / notches);
        full = full.max(step);
        notches = ((height as f32 * 0.6 / step as f32) as i32).clamp(1, 8);
        REACHED.store(page.height(), Relaxed);
    }
    if STOP.load(Relaxed) {
        why = PageEnd::Stopped;
    } else if why == PageEnd::Whole && page.height() >= tallest {
        why = PageEnd::TooLong;
    }
    // back to where the page was before
    if why != PageEnd::MouseMoved
        && full > 0
        && !mouse_taken(centre)
        && let Some(at) = begun.and_then(|begun| page.find(&begun.px))
    {
        let up = page.height() - height - at;
        let turns = (up as f32 / full as f32).round() as i32;
        let mut left = if at == 0 && turns > 0 { turns + 10 } else { turns };
        if left > 0 {
            STOP.store(false, Relaxed); // or it would not wait for the keys
            while left > 0 {
                scroll(-left.min(25));
                left -= 25;
                sleep(Duration::from_millis(15));
            }
            sleep(Duration::from_millis(150)); // the wheel goes to what is under the pointer, so it stays there until then
        }
    }
    if wheel_to().is_some() {
        if why == PageEnd::MouseMoved {
            why = PageEnd::Whole;
        }
    } else if why != PageEnd::MouseMoved {
        unsafe { _ = SetCursorPos(home.x, home.y) };
    }
    ((page.height() > height).then(|| page.to_image()), why)
}

/// Answers the main window with WM_SCROLL_DONE, wParam: PageEnd, lParam: Option<ImageRef>.
pub fn start_long_page(area: Rect) {
    if RUNNING.swap(true, Relaxed) {
        return;
    }
    STOP.store(false, Relaxed);
    REACHED.store(area.h(), Relaxed);
    let screen = screen_at(&screens(), point((area.left + area.right) / 2, (area.top + area.bottom) / 2));
    let area = area.clip(&screen.bounds);
    if let Some(old) = OUTLINE.get().take() {
        destroy(old.hwnd);
        retire(old);
    }
    if let Some(old) = PROGRESS.get().take() {
        destroy(old.hwnd);
        retire(old);
    }
    let mut outline = Box::new(Outline::default());
    outline.around(area, screen.scale);
    let outer = area.grow(2);

    let mut progress = Box::new(Progress { scale: screen.scale, ..Default::default() });
    let (w, h) = ((470.0 * screen.scale) as i32, (32.0 * screen.scale) as i32);
    let mut y = outer.top - h - 4;
    if y < screen.bounds.top {
        y = if outer.bottom + 4 + h <= screen.bounds.bottom { outer.bottom + 4 } else { area.top + 8 };
    }
    let x = outer.left.min(screen.bounds.right - w).max(screen.bounds.left);
    progress.back.create(w, h);
    let this: *mut Progress = &mut *progress;
    let place = bx(x, y, w, h);
    open_window(this, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED, WS_POPUP, place, "Snipt progress");
    let (bar, frame) = (Win::of(progress.hwnd), Win::of(outline.hwnd));
    unsafe {
        _ = SetWindowDisplayAffinity(progress.hwnd, WDA_EXCLUDEFROMCAPTURE);
        progress.render();
        progress.motion.arrive(progress.hwnd, place, (0, -((6.0 * screen.scale) as i32)));
        _ = ShowWindow(progress.hwnd, SW_SHOWNOACTIVATE);
        say_as_title(progress.hwnd, &format!("{}. {}", l(S::Scrolling), l(S::StopScrolling)), true);
        timer(progress.hwnd, 1, 120);
        _ = RegisterHotKey(Some(progress.hwnd), STOP_KEY, HOT_KEY_MODIFIERS(0), VK_ESCAPE.0 as u32); // so Esc stops the scrolling and not the page
    }
    *OUTLINE.get() = Some(outline);
    *PROGRESS.get() = Some(progress);

    let tell = Win::of(main_window());
    std::thread::spawn(move || {
        let (page, why) = scan(area);
        post(bar.hwnd(), WM_CLOSE, 0, 0);
        post(frame.hwnd(), WM_CLOSE, 0, 0);
        tell.send(WM_SCROLL_DONE, why as usize, page.map(ImageRef::new));
        RUNNING.store(false, Relaxed);
    });
}
