//! The one window: the icon, a few words, a box or two to tick and one button. Light or dark as Windows is, with the accent
//! colour of Windows, in English or Arabic as Windows is.
use crate::{about, name, steps};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub enum Job {
    Install(Vec<(String, Vec<u8>)>),
    Remove,
}

#[derive(PartialEq, Clone, Copy)]
enum Stage {
    Asking,
    Working,
    Done,
    Failed,
}

struct State {
    job: Job,
    stage: Stage,
    /// Start with Windows, or: the settings go too.
    ticked: bool,
    /// The second box, only when installing a program that can stand in for a part of Windows: whether it does.
    in_place: bool,
    /// The program was here already, so this is an update.
    again: bool,
    arabic: bool,
    dark: bool,
    accent: u32,
    error: String,
    /// 1 the button, 2 the box, 3 the second box.
    under_mouse: u8,
    /// Everything that moves, each from 0 to 1: the window coming in, the words of a stage coming in, the mouse on the
    /// button and on the box, the tick. They glide to where they should be, a step every frame.
    opened: f32,
    arrived: f32,
    on_button: f32,
    on_box: f32,
    tick: f32,
    on_second: f32,
    second_tick: f32,
    /// The button is held down, and how far it has gone in.
    held: bool,
    press: f32,
    /// Windows' "Animation effects" are on. Off: things fade and change colour, nothing moves or changes size.
    moves: bool,
    /// When the work began, for the line that runs while it lasts.
    began: std::time::Instant,
}

const FRAME: usize = 1;

impl State {
    /// One frame further. False: everything has come to rest.
    fn step(&mut self) -> bool {
        let mut moving = self.stage == Stage::Working;
        let mut glide = |value: &mut f32, to: f32, speed: f32| {
            *value += (to - *value) * speed;
            if (to - *value).abs() < 0.004 {
                *value = to;
            } else {
                moving = true;
            }
        };
        glide(&mut self.opened, 1.0, rule::ARRIVE);
        glide(&mut self.arrived, 1.0, rule::ARRIVE);
        glide(&mut self.on_button, (self.under_mouse == 1) as u8 as f32, rule::HOVER);
        glide(&mut self.on_box, (self.under_mouse == 2) as u8 as f32, rule::HOVER);
        glide(&mut self.tick, self.ticked as u8 as f32, rule::ARRIVE);
        glide(&mut self.on_second, (self.under_mouse == 3) as u8 as f32, rule::HOVER);
        glide(&mut self.second_tick, self.in_place as u8 as f32, rule::ARRIVE);
        glide(&mut self.press, self.held as u8 as f32, rule::PRESS);
        moving
    }
}

/// Starts the frames. They stop by themselves when nothing moves any more.
fn animate(hwnd: HWND) {
    unsafe { SetTimer(Some(hwnd), FRAME, 15, None) };
}

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }
const WM_DONE: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Every measure of the window, in one place, in units of a screen at 100%. Gaps come only from the steps of
/// Microsoft's Fluent 2 (2, 4, 6, 8, 10, 12, 16, 20, 24, 28, 32, 40, 48), corners and text sizes from the same pages.
mod rule {
    pub const WIDE: i32 = 460;
    /// From the window's edge to what is in it.
    pub const EDGE: i32 = 32;
    pub const ICON: i32 = 56;
    /// Between the icon and the name beside it.
    pub const BESIDE: i32 = 16;
    /// The name sits this far below the icon's top, so that name and version stand in the icon's middle.
    pub const NAME_DOWN: i32 = 4;
    pub const NAME_TO_VERSION: i32 = 4;
    /// Between the head and the words, and between the last box and the button.
    pub const PART: i32 = 24;
    /// Between the words and the first box.
    pub const WORDS_TO_BOX: i32 = 16;
    pub const BOX_ROW: i32 = 28;
    pub const BETWEEN_ROWS: i32 = 4;
    pub const BOX: i32 = 20;
    pub const BOX_TO_LABEL: i32 = 8;
    pub const BUTTON: (i32, i32) = (160, 40);
    pub const TRACK: i32 = 4;
    /// Corners: buttons and boxes 4, the thin line 2.
    pub const CORNER: i32 = 4;
    pub const CORNER_SMALL: i32 = 2;
    /// Text as size and the height of its line: the name, the words and labels, the small print.
    pub const TITLE: (i32, i32) = (20, 26);
    pub const BODY: (i32, i32) = (14, 20);
    pub const SMALL: (i32, i32) = (12, 16);
    pub const REGULAR: i32 = 400;
    pub const SEMIBOLD: i32 = 600;
    /// The words take two lines, three when something failed and has to be told.
    pub const LINES: i32 = 2;
    /// Motion. A frame is 15 ms and every moving thing goes this share of its remaining way per frame, so it is
    /// quick first and soft at the end: 0.3 arrives in about 230 ms, 0.4 in about 160 ms.
    pub const ARRIVE: f32 = 0.3;
    pub const HOVER: f32 = 0.4;
    pub const PRESS: f32 = 0.45;
    /// A stage arrives from this size, and a pressed button goes down to this one.
    pub const FROM: f32 = 0.95;
    pub const PRESSED: f32 = 0.97;
    /// The piece on the line while it works: once across in this many milliseconds, at an even pace.
    pub const ACROSS: u128 = 1200;
}
use rule::WIDE;

/// Where the parts stand, from the top down.
fn head_bottom() -> i32 {
    rule::EDGE + rule::ICON
}
fn words_top() -> i32 {
    head_bottom() + rule::PART
}
fn row_top(row: i32) -> i32 {
    words_top() + rule::LINES * rule::BODY.1 + rule::WORDS_TO_BOX + row * (rule::BOX_ROW + rule::BETWEEN_ROWS)
}
/// A program with a second box gets the room for it.
fn high() -> i32 {
    let rows = if about("default").is_empty() { 1 } else { 2 };
    row_top(rows) - rule::BETWEEN_ROWS + rule::PART + rule::BUTTON.1 + rule::EDGE
}

fn number(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let (mut out, mut size) = (0u32, 4u32);
    let got = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, Some(&mut out as *mut _ as *mut _), Some(&mut size)) };
    (got == ERROR_SUCCESS).then_some(out)
}

fn words(s: &State, english: &str, arabic: &str) -> String {
    (if s.arabic { arabic } else { english }).replace("{}", name())
}

fn button_text(s: &State) -> String {
    match (&s.job, s.stage) {
        (Job::Install(_), Stage::Done) => words(s, "Open {}", "فتح {}"),
        (_, Stage::Done | Stage::Failed) => words(s, "Close", "إغلاق"),
        (Job::Install(_), _) if s.again => words(s, "Update", "تحديث"),
        (Job::Install(_), _) => words(s, "Install", "تثبيت"),
        (Job::Remove, _) => words(s, "Remove", "إزالة"),
    }
}

fn body_text(s: &State) -> String {
    match (&s.job, s.stage) {
        (_, Stage::Failed) => format!("{} {}", words(s, "It did not work:", "تعذّر ذلك:"), s.error),
        (Job::Install(_), Stage::Working) => words(s, "Installing…", "جارٍ التثبيت…"),
        (Job::Install(_), Stage::Done) => words(s, "{} is installed. You will find it in the Start menu, and it keeps itself up to date.", "تم تثبيت {}. تجده في قائمة ابدأ، وهو يحدّث نفسه تلقائيًا."),
        (Job::Install(_), _) => words(s, "Installs into Program Files, like any program. Windows asks for your yes once. Your settings stay as they are.", "يُثبَّت في Program Files كأي برنامج. يطلب Windows موافقتك مرة واحدة. تبقى إعداداتك كما هي."),
        (Job::Remove, Stage::Working) => words(s, "Removing…", "جارٍ الإزالة…"),
        (Job::Remove, Stage::Done) => format!("{} {}", words(s, "{} is removed.", "تمت إزالة {}."), if s.arabic { about("removed ar") } else { about("removed") }),
        (Job::Remove, _) => words(s, "Remove {} from this PC?", "هل تريد إزالة {} من هذا الحاسوب؟"),
    }
}

fn box_text(s: &State) -> String {
    match s.job {
        Job::Install(_) => words(s, "Start with Windows", "التشغيل مع بدء Windows"),
        Job::Remove => words(s, "Also remove my settings", "إزالة إعداداتي أيضًا"),
    }
}

/// A place in the window, given in 96 dpi units from the left, turned for Arabic and scaled.
fn place(hwnd: HWND, s: &State, x: i32, y: i32, w: i32, h: i32) -> RECT {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
    let x = if s.arabic { WIDE - x - w } else { x };
    let to = |v: i32| v * dpi / 96;
    RECT { left: to(x), top: to(y), right: to(x + w), bottom: to(y + h) }
}

fn button_place(hwnd: HWND, s: &State) -> RECT {
    place(hwnd, s, WIDE - rule::EDGE - rule::BUTTON.0, high() - rule::EDGE - rule::BUTTON.1, rule::BUTTON.0, rule::BUTTON.1)
}

fn box_place(hwnd: HWND, s: &State) -> RECT {
    place(hwnd, s, rule::EDGE, row_top(0), WIDE - 2 * rule::EDGE, rule::BOX_ROW)
}

/// The second box sits a row lower.
fn second_place(hwnd: HWND, s: &State) -> RECT {
    place(hwnd, s, rule::EDGE, row_top(1), WIDE - 2 * rule::EDGE, rule::BOX_ROW)
}

/// Only at a first installing: later the program's own settings hold this choice, and an update leaves it alone.
fn has_second(s: &State) -> bool {
    s.stage == Stage::Asking && matches!(s.job, Job::Install(_)) && !s.again && !about("default").is_empty()
}

fn second_text(s: &State) -> String {
    let arabic = about("default ar");
    (if s.arabic && !arabic.is_empty() { arabic } else { about("default") }).to_string()
}

fn has_box(s: &State) -> bool {
    s.stage == Stage::Asking && (matches!(s.job, Job::Remove) || !about("run").is_empty())
}

fn colour(rgb: u32) -> COLORREF {
    COLORREF((rgb >> 16 & 255) | (rgb & 0xff00) | (rgb & 255) << 16)
}

fn paint(hwnd: HWND, s: &State) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(hwnd, &mut ps);
        let mut all = RECT::default();
        _ = GetClientRect(hwnd, &mut all);
        // Drawn aside first and shown in one go, so nothing flickers.
        let dc = CreateCompatibleDC(Some(screen));
        let picture = CreateCompatibleBitmap(screen, all.right, all.bottom);
        let before = SelectObject(dc, picture.into());
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        // Words stand at least 4.5 to 1 against the window, the red of a failure too.
        let (back, ink, quiet, line, failed) = if s.dark { (0x1f1f1f, 0xf3f3f3, 0xa6a6a6, 0x7a7a7a, 0xff8f80) } else { (0xf6f6f6, 0x1b1b1b, 0x5f5f5f, 0x8a8a8a, 0xb3261e) };
        // The words of a stage come in from a little below, out of the colour of the window.
        let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
        let come = |rgb: u32| mix(back, rgb, part(s.arrived));
        let fill = |r: &RECT, rgb: u32, edge: u32, round: i32| {
            let (brush, pen) = (CreateSolidBrush(colour(rgb)), CreatePen(PS_SOLID, dpi / 96, colour(edge)));
            let (b, p) = (SelectObject(dc, brush.into()), SelectObject(dc, pen.into()));
            // Windows wants the width of the corner's whole curve, which is twice its radius.
            _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, 2 * round * dpi / 96, 2 * round * dpi / 96);
            SelectObject(dc, b);
            SelectObject(dc, p);
            _ = DeleteObject(brush.into());
            _ = DeleteObject(pen.into());
        };
        let write = |text: &str, r: RECT, size: (i32, i32), weight: i32, rgb: u32, how: DRAW_TEXT_FORMAT| {
            let font = CreateFontW(-size.0 * dpi / 96, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let old = SelectObject(dc, font.into());
            SetTextColor(dc, colour(rgb));
            SetBkMode(dc, TRANSPARENT);
            let mut units: Vec<u16> = text.encode_utf16().collect();
            let mut r = r;
            let side = if how.contains(DT_CENTER) { DT_CENTER } else if s.arabic { DT_RIGHT | DT_RTLREADING } else { DT_LEFT };
            DrawTextW(dc, &mut units, &mut r, how | side | DT_NOPREFIX);
            SelectObject(dc, old);
            _ = DeleteObject(font.into());
        };
        fill(&RECT { left: -2, top: -2, right: all.right + 2, bottom: all.bottom + 2 }, back, back, 0);
        let icon = place(hwnd, s, rule::EDGE, rule::EDGE, rule::ICON, rule::ICON);
        let module = GetModuleHandleW(None).unwrap_or_default();
        if let Ok(image) = LoadImageW(Some(module.into()), PCWSTR(1 as _), IMAGE_ICON, icon.right - icon.left, icon.bottom - icon.top, LR_DEFAULTCOLOR) {
            _ = DrawIconEx(dc, icon.left, icon.top, HICON(image.0), icon.right - icon.left, icon.bottom - icon.top, 0, None, DI_NORMAL);
            _ = DestroyIcon(HICON(image.0));
        }
        let beside = rule::EDGE + rule::ICON + rule::BESIDE;
        let name_top = rule::EDGE + rule::NAME_DOWN;
        write(name(), place(hwnd, s, beside, name_top, WIDE - beside - rule::EDGE, rule::TITLE.1), rule::TITLE, rule::SEMIBOLD, ink, DT_SINGLELINE | DT_VCENTER);
        let version = format!("{} \u{202a}{}\u{202c}", words(s, "Version", "الإصدار"), crate::VERSION);
        write(&version, place(hwnd, s, beside, name_top + rule::TITLE.1 + rule::NAME_TO_VERSION, WIDE - beside - rule::EDGE, rule::SMALL.1), rule::SMALL, rule::REGULAR, quiet, DT_SINGLELINE | DT_VCENTER);
        let lines = if s.stage == Stage::Failed { rule::LINES + 1 } else { rule::LINES };
        write(&body_text(s), place(hwnd, s, rule::EDGE, words_top(), WIDE - 2 * rule::EDGE, lines * rule::BODY.1), rule::BODY, rule::REGULAR, come(if s.stage == Stage::Failed { failed } else { ink }), DT_WORDBREAK);
        // A box with its words: the edge darkens under the mouse, and the tick draws itself.
        let tick_box = |row: RECT, y: i32, text: &str, over: f32, tick: f32| {
            let square = place(hwnd, s, rule::EDGE, y + (rule::BOX_ROW - rule::BOX) / 2, rule::BOX, rule::BOX);
            let edge = mix(mix(line, ink, part(over)), s.accent, part(tick));
            fill(&square, come(mix(back, s.accent, part(tick))), come(edge), rule::CORNER);
            if tick > 0.02 {
                // The tick is drawn as far as it has come: first the short stroke down, then the long one up.
                let pen = CreatePen(PS_SOLID, 2 * dpi / 96, colour(on(s.accent)));
                let old = SelectObject(dc, pen.into());
                let (w, h) = ((square.right - square.left) as f32, (square.bottom - square.top) as f32);
                let at = |x: f32, y: f32| (square.left + (w * x / 20.0) as i32, square.top + (h * y / 20.0) as i32);
                let (first, second) = ((tick * 2.5).min(1.0), ((tick - 0.4) / 0.6).clamp(0.0, 1.0));
                let (a, b) = (at(5.0, 10.0), at(5.0 + 4.0 * first, 10.0 + 4.0 * first));
                _ = MoveToEx(dc, a.0, a.1, None);
                _ = LineTo(dc, b.0, b.1);
                if second > 0.0 {
                    let c = at(9.0 + 6.0 * second, 14.0 - 8.0 * second);
                    _ = LineTo(dc, c.0, c.1);
                }
                SelectObject(dc, old);
                _ = DeleteObject(pen.into());
            }
            let from = rule::EDGE + rule::BOX + rule::BOX_TO_LABEL;
            let label = place(hwnd, s, from, y, WIDE - from - rule::EDGE, rule::BOX_ROW);
            write(text, RECT { top: row.top, bottom: row.bottom, ..label }, rule::BODY, rule::REGULAR, come(ink), DT_SINGLELINE | DT_VCENTER);
        };
        if has_box(s) {
            tick_box(box_place(hwnd, s), row_top(0), &box_text(s), s.on_box, s.tick);
        }
        if has_second(s) {
            tick_box(second_place(hwnd, s), row_top(1), &second_text(s), s.on_second, s.second_tick);
        }
        if s.stage != Stage::Working {
            // The button changes its shade under the mouse and goes in a little while it is held.
            let mut button = button_place(hwnd, s);
            if s.moves {
                let (w, h) = ((button.right - button.left) as f32, (button.bottom - button.top) as f32);
                let (dx, dy) = ((w * (1.0 - rule::PRESSED) * s.press / 2.0).round() as i32, (h * (1.0 - rule::PRESSED) * s.press / 2.0).round() as i32);
                button = RECT { left: button.left + dx, top: button.top + dy, right: button.right - dx, bottom: button.bottom - dy };
            }
            let shade = come(mix(s.accent, if s.dark { 0xffffff } else { 0x000000 }, (s.on_button * 30.0 + s.press * 20.0) as u32));
            fill(&button, shade, shade, rule::CORNER);
            write(&button_text(s), button, rule::BODY, rule::SEMIBOLD, mix(shade, on(s.accent), part(s.arrived)), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        } else {
            // While it works, a piece of the accent colour runs along a line at an even pace.
            let track = place(hwnd, s, rule::EDGE, high() - rule::EDGE - (rule::BUTTON.1 + rule::TRACK) / 2, WIDE - 2 * rule::EDGE, rule::TRACK);
            fill(&track, come(mix(back, line, 90)), come(mix(back, line, 90)), rule::CORNER_SMALL);
            let t = (s.began.elapsed().as_millis() % rule::ACROSS) as f32 / rule::ACROSS as f32;
            let (whole, piece) = ((track.right - track.left) as f32, (track.right - track.left) as f32 * 0.3);
            let from = -piece + (whole + piece) * t;
            let (l, r) = ((track.left as f32 + from).max(track.left as f32) as i32, (track.left as f32 + from + piece).min(track.right as f32) as i32);
            if r > l {
                fill(&RECT { left: l, right: r, ..track }, come(s.accent), come(s.accent), rule::CORNER_SMALL);
            }
        }
        // A stage arrives from a little smaller, out of the colour of the window: what is below the head is drawn
        // at full size and shown shrunk around its middle until it has come.
        let size = rule::FROM + (1.0 - rule::FROM) * s.arrived;
        if s.moves && size < 0.999 {
            let top = place(hwnd, s, 0, head_bottom() + rule::PART / 2, WIDE, 1).top;
            let (w, h) = (all.right, all.bottom - top);
            let (sw, sh) = ((w as f32 * size) as i32, (h as f32 * size) as i32);
            _ = BitBlt(screen, 0, 0, all.right, top, Some(dc), 0, 0, SRCCOPY);
            let brush = CreateSolidBrush(colour(back));
            FillRect(screen, &RECT { left: 0, top, right: all.right, bottom: all.bottom }, brush);
            _ = DeleteObject(brush.into());
            SetStretchBltMode(screen, HALFTONE);
            _ = StretchBlt(screen, (w - sw) / 2, top + (h - sh) / 2, sw, sh, Some(dc), 0, top, w, h, SRCCOPY);
        } else {
            _ = BitBlt(screen, 0, 0, all.right, all.bottom, Some(dc), 0, 0, SRCCOPY);
        }
        SelectObject(dc, before);
        _ = DeleteObject(picture.into());
        _ = DeleteDC(dc);
        _ = EndPaint(hwnd, &ps);
    }
}

fn mix(a: u32, b: u32, of_b: u32) -> u32 {
    let part = |shift: u32| ((a >> shift & 255) * (255 - of_b) + (b >> shift & 255) * of_b) / 255 << shift;
    part(16) | part(8) | part(0)
}

/// Black or white, whichever reads better on this colour.
fn on(rgb: u32) -> u32 {
    let light = (rgb >> 16 & 255) * 299 + (rgb >> 8 & 255) * 587 + (rgb & 255) * 114;
    if light > 150_000 { 0x101010 } else { 0xffffff }
}

fn inside(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// The button was pressed, with the mouse or with Enter.
fn go(hwnd: HWND) {
    // What to do is decided first and done afterwards: closing the window sends messages that read the state again.
    let (mut close, mut open) = (false, false);
    let work = STATE.with_borrow_mut(|state| {
        let s = state.as_mut()?;
        match s.stage {
            Stage::Asking => {
                let has_second_now = has_second(s);
                s.stage = Stage::Working;
                (s.arrived, s.began) = (0.0, std::time::Instant::now());
                Some(match &s.job {
                    Job::Install(files) => (Some(files.clone()), s.ticked, has_second_now.then_some(s.in_place)),
                    Job::Remove => (None, s.ticked, None),
                })
            }
            Stage::Working => None,
            Stage::Done | Stage::Failed => {
                open = s.stage == Stage::Done && matches!(s.job, Job::Install(_));
                close = true;
                None
            }
        }
    });
    if open {
        steps::open_program(false);
    }
    if close {
        unsafe { _ = DestroyWindow(hwnd) }
    }
    let Some((files, ticked, in_place)) = work else { return };
    animate(hwnd);
    let window = hwnd.0 as isize;
    std::thread::spawn(move || {
        let done = match files {
            Some(files) => steps::install(&files, Some(ticked)).map(|_| in_place.map_or((), steps::stand_in)),
            None => steps::remove(ticked),
        };
        let error = Box::into_raw(Box::new(done.err().unwrap_or_default()));
        unsafe { _ = PostMessageW(Some(HWND(window as _)), WM_DONE, WPARAM(0), LPARAM(error as isize)) }
    });
}

extern "system" fn handle(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let (x, y) = ((lparam.0 & 0xffff) as i16 as i32, (lparam.0 >> 16 & 0xffff) as i16 as i32);
    let redraw = || animate(hwnd);
    match message {
        WM_PAINT => STATE.with_borrow(|s| s.as_ref().map(|s| paint(hwnd, s))).unwrap_or(()),
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER if wparam.0 == FRAME => unsafe {
            let (moving, opened) = STATE.with_borrow_mut(|s| s.as_mut().map_or((false, 1.0), |s| (s.step(), s.opened)));
            _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), (opened * 255.0) as u8, LWA_ALPHA);
            if !moving {
                _ = KillTimer(Some(hwnd), FRAME);
            }
            _ = InvalidateRect(Some(hwnd), None, false);
        },
        WM_MOUSELEAVE => {
            STATE.with_borrow_mut(|s| s.as_mut().map(|s| (s.under_mouse, s.held) = (0, false)));
            redraw();
        }
        WM_MOUSEMOVE => {
            let changed = STATE.with_borrow_mut(|s| {
                let s = s.as_mut()?;
                let now = if s.stage != Stage::Working && inside(&button_place(hwnd, s), x, y) { 1 } else if has_box(s) && inside(&box_place(hwnd, s), x, y) { 2 } else if has_second(s) && inside(&second_place(hwnd, s), x, y) { 3 } else { 0 };
                (now != std::mem::replace(&mut s.under_mouse, now)).then_some(())
            });
            let mut leaving = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            unsafe { _ = TrackMouseEvent(&mut leaving) };
            if changed.is_some() {
                redraw();
            }
        }
        WM_LBUTTONDOWN => {
            STATE.with_borrow_mut(|s| {
                if let Some(s) = s.as_mut() {
                    s.held = s.stage != Stage::Working && inside(&button_place(hwnd, s), x, y);
                }
            });
            redraw();
        }
        WM_LBUTTONUP => {
            let hit = STATE.with_borrow_mut(|s| {
                let s = s.as_mut()?;
                s.held = false;
                if s.stage != Stage::Working && inside(&button_place(hwnd, s), x, y) {
                    return Some(1);
                }
                if has_box(s) && inside(&box_place(hwnd, s), x, y) {
                    s.ticked = !s.ticked;
                    return Some(2);
                }
                if has_second(s) && inside(&second_place(hwnd, s), x, y) {
                    s.in_place = !s.in_place;
                    return Some(3);
                }
                None
            });
            match hit {
                Some(1) => go(hwnd),
                Some(_) => redraw(),
                None => {}
            }
        }
        WM_KEYDOWN => match VIRTUAL_KEY(wparam.0 as u16) {
            VK_RETURN => go(hwnd),
            VK_ESCAPE => {
                if STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.stage != Stage::Working)) {
                    unsafe { _ = DestroyWindow(hwnd) }
                }
            }
            VK_SPACE => {
                STATE.with_borrow_mut(|s| {
                    if let Some(s) = s.as_mut().filter(|s| has_box(s)) {
                        s.ticked = !s.ticked;
                    }
                });
                redraw();
            }
            _ => {}
        },
        WM_DONE => {
            let error = unsafe { Box::from_raw(lparam.0 as *mut String) };
            if error.is_empty() && steps::was_running() && STATE.with_borrow(|s| s.as_ref().is_some_and(|s| matches!(s.job, Job::Install(_)))) {
                steps::open_program(true);
            }
            STATE.with_borrow_mut(|s| {
                if let Some(s) = s.as_mut() {
                    s.stage = if error.is_empty() { Stage::Done } else { Stage::Failed };
                    s.arrived = 0.0;
                    s.error = *error;
                }
            });
            redraw();
        }
        WM_CLOSE => {
            // Not in the middle of the work.
            if STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.stage != Stage::Working)) {
                unsafe { _ = DestroyWindow(hwnd) }
            }
        }
        WM_DPICHANGED => unsafe {
            let r = &*(lparam.0 as *const RECT);
            _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        },
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

pub fn run(job: Job) {
    unsafe {
        if matches!(&job, Job::Install(files) if files.is_empty()) {
            MessageBoxW(None, w!("There is nothing to install in this file."), &HSTRING::from(name()), MB_OK);
            return;
        }
        let personal = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let dark = number(personal, w!("AppsUseLightTheme")) == Some(0);
        // Windows keeps its accent colour as blue, green, red.
        let accent = number(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).map_or(0x0067c0, |c| (c & 255) << 16 | (c & 0xff00) | (c >> 16 & 255));
        let again = steps::installed();
        let ticked = match job {
            Job::Install(_) => steps::starts_with_windows().unwrap_or(about("start") == "yes"),
            Job::Remove => false,
        };
        let arabic = crate::arabic();
        let in_place = about("default ticked") != "no";
        let mut moves = BOOL(1);
        _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut moves as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let moves = moves.as_bool();
        STATE.set(Some(State { job, stage: Stage::Asking, ticked, in_place, on_second: 0.0, second_tick: in_place as u8 as f32, held: false, press: 0.0, moves, again, arabic, dark, accent, error: String::new(), under_mouse: 0, opened: 0.0, arrived: 0.0, on_button: 0.0, on_box: 0.0, tick: ticked as u8 as f32, began: std::time::Instant::now() }));

        let module = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(handle),
            hInstance: module.into(),
            lpszClassName: w!("KitSetup"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(module.into()), PCWSTR(1 as _)).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED, w!("KitSetup"), &HSTRING::from(name()), style, 0, 0, 100, 100, None, None, Some(module.into()), None) else { return };
        let on: i32 = dark as i32;
        _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as *const _, 4);
        // The size the inside needs at this screen's zoom, in the middle of the screen the window is on.
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let mut frame = RECT { left: 0, top: 0, right: WIDE * dpi / 96, bottom: high() * dpi / 96 };
        _ = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut frame, style, false, WS_EX_LAYERED, dpi as u32);
        let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), &mut screen);
        let area = screen.rcWork;
        _ = SetWindowPos(hwnd, None, area.left + (area.right - area.left - w) / 2, area.top + (area.bottom - area.top - h) / 2, w, h, SWP_NOZORDER);
        // It comes in out of nothing, and its words with it.
        _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
        _ = ShowWindow(hwnd, SW_SHOW);
        animate(hwnd);
        _ = SetForegroundWindow(hwnd);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
