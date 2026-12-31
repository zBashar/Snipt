//! Small windows: the note that confirms a capture, captures pinned on top of everything, and the frame around an area.
use crate::rules;
use crate::anim::{self, Level, Motion, Step, WM_FRAME};
use crate::backdrop::shrink_to;
use crate::base::*;
use crate::capture::{screen_at, screens};
use crate::settings::settings;
use crate::surface::*;
use crate::words::{S, l};
use crate::{Command, WM_SNIPT};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

// ---------------------------------------------------------------- toast

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ToastKind {
    #[default]
    Done,
    Problem,
    /// Shows its note as a countdown.
    Wait,
}

#[derive(Clone, Default)]
pub struct Note {
    pub kind: ToastKind,
    pub title: String,
    pub text: String,
    pub image: Option<ImageRef>,
    /// Saved here.
    pub file: String,
    /// Or only here, for pasting and dragging.
    pub copy: String,
    /// What a QR code leads to.
    pub link: String,
    /// A Wait note with one stays until it is replaced or clicked away.
    pub hint: String,
    /// Offers to restart into a new version.
    pub restart: bool,
    /// Offers to turn the recording into a GIF, no larger than this.
    pub gif: (i32, i32),
}

pub const NONE: i32 = 0;
pub const DO_PIN: i32 = 1;
pub const DO_SHOW: i32 = 2;
pub const DO_SAVE: i32 = 3;
pub const DO_PLAY: i32 = 4;
pub const DO_RESTART: i32 = 5;
pub const DO_OPEN: i32 = 6;
pub const DO_EDIT: i32 = 7;
pub const DO_GIF: i32 = 8;

pub struct Action {
    pub icon: Icon,
    pub name: S,
    pub id: i32,
}

#[derive(Default)]
pub struct Toast {
    pub hwnd: HWND,
    pub back: Surface,
    pub scale: f32,
    pub note: Note,
    /// Shown instead of a tick when a colour was copied.
    pub swatch: Argb,
    pub hot: i32,
    /// The pointer is on it.
    pub over: bool,
    pub pressed: Option<Point>,
    pub zones: Vec<(Rect, i32)>,
    /// How lit each button is.
    glow: [Level; 9],
    motion: Motion,
    /// What is behind it, blurred.
    pub(crate) glass: Option<crate::glass::Ground>,
}

static TOAST: Ui<Option<Box<Toast>>> = Ui::new(None);
static TOAST_NUMBER: Ui<i32> = Ui::new(0); // tells one note from the next

impl Toast {
    pub fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    /// What it says, in one line.
    pub fn words(&self) -> String {
        [&self.note.title, &self.note.text].into_iter().filter(|t| !t.is_empty()).map(|t| t.trim_end_matches('.')).collect::<Vec<_>>().join(". ")
    }

    /// In the order they are read.
    pub fn actions(&self) -> Vec<Action> {
        let mut all = Vec::new();
        let note = &self.note;
        if note.kind != ToastKind::Done {
            return all;
        }
        let mut add = |icon, name, id| all.push(Action { icon, name, id });
        if note.restart {
            add(Icon::Again, S::Restart, DO_RESTART);
        }
        if !note.link.is_empty() {
            add(Icon::Link, S::OpenLink, DO_OPEN);
        }
        if note.image.as_ref().is_some_and(|i| crate::app::fits_a_screen(i)) {
            add(Icon::Pen, S::Edit, DO_EDIT);
        }
        if note.image.is_some() {
            add(Icon::Pin, S::Pin, DO_PIN);
        } else if !note.file.is_empty() {
            add(Icon::Play, S::Play, DO_PLAY);
        }
        if note.gif.0 > 0 {
            add(Icon::Gif, S::MakeGif, DO_GIF);
        }
        if !note.file.is_empty() {
            add(Icon::Folder, S::OpenFolder, DO_SHOW);
        } else if note.image.is_some() {
            add(Icon::Save, S::Save, DO_SAVE);
        }
        all
    }

    /// The file behind it, if there is one.
    pub fn draggable(&self) -> &str {
        if self.note.file.is_empty() { &self.note.copy } else { &self.note.file }
    }

    pub fn size(&self) -> Size {
        let actions = self.actions();
        let note = &self.note;
        let mut text = measure(&note.title, rules::BODY * self.scale, Face::Ui).w.max(self.px(260.0).min(measure(if note.kind == ToastKind::Wait { &note.hint } else { &note.text }, rules::LABEL * self.scale, Face::Ui).w));
        for a in &actions {
            text = text.max(measure(l(a.name), rules::LABEL * self.scale, Face::Ui).w); // room for what pointing at it says
        }
        if !self.draggable().is_empty() {
            text = text.max(measure(l(S::DragOut), rules::LABEL * self.scale, Face::Ui).w);
        }
        Size { w: self.px(12.0 + 44.0 + 12.0) + text + self.px(16.0) + actions.len() as i32 * self.px(40.0), h: self.px(68.0) }
    }

    pub fn render(&mut self) {
        let c = colours();
        let size = self.size();
        if !self.back.create(size.w, size.h) {
            return;
        }
        self.zones.clear();
        if crate::glass::on() && self.glass.as_ref().is_none_or(|g| !g.covers(size)) {
            // not shown by show_toast, or grown since: look again
            let at = if self.hwnd.is_invalid() { bx(0, 0, size.w, size.h) } else { let r = window_rect(self.hwnd); bx(r.left, r.top, size.w, size.h) };
            self.glass = crate::glass::behind(at, self.scale);
        }
        let arabic = settings().arabic;
        let flip = |r: Rect| if arabic { rect(size.w - r.right, r.top, size.w - r.left, r.bottom) } else { r };
        let px = |v: f32| (v * self.scale).round() as i32;
        let scale = self.scale;
        let actions = self.actions();
        let note = &self.note;
        self.back.begin(None);
        let back = &mut self.back;
        back.ground(self.glass.as_mut(), c.ground, scale);
        back.sheen();
        crate::glass::outline(self.hwnd, size, scale);
        let loose = crate::style::loose();
        back.film(&bx(0, 0, size.w, size.h), px(4.0));
        let tile = flip(bx(px(12.0), px(12.0), px(44.0), px(44.0)));
        let wait = note.kind == ToastKind::Wait;
        if !loose {
            back.fill(&tile, c.ink);
        }
        if let Some(image) = &note.image {
            // A square cut from the middle of the capture, scaled down.
            let side = tile.w() - 2;
            let take = image.w.min(image.h);
            let middle = bx((image.w - take) / 2, if image.h > image.w * 2 { 0 } else { (image.h - take) / 2 }, take, take);
            if let Some(square) = crop(image, middle) {
                let small = shrink_to(&square, side, side);
                // concentric with the sheet it lies on
                if loose { back.draw_image_round(&small, &tile, crate::lens::inner(crate::glass::round(scale), px(12.0) as f32).max(crate::kit::CHIP * scale)) } else { back.draw_image(&small, &tile.grow(-1)) }
            }
        } else {
            let (bad, video, link) = (note.kind == ToastKind::Problem, !note.file.is_empty(), !note.link.is_empty());
            let swatch = self.swatch;
            back.wash(&tile.grow(if loose { 0 } else { -1 }), if swatch != 0 { swatch } else if wait { c.accent } else if bad { PINK.fill() } else if video { ORANGE.fill() } else if link { CYAN.fill() } else { GREEN.fill() }, 0);
            if wait {
                back.write(&note.text, &tile, (if note.text.chars().count() > 2 { 14.0 } else { 22.0 }) * scale, c.accent_ink, Align::Centre, Face::Ui, false);
            } else if swatch == 0 {
                back.draw_stroked(
                    if bad { Icon::Alert } else if video { Icon::Video } else if link { Icon::Link } else { Icon::Check },
                    &tile,
                    22.0 * scale,
                    if bad { PINK.line() } else if video { ORANGE.line() } else if link { CYAN.line() } else { GREEN.line() },
                    2.0,
                );
            }
        }
        let text_right = size.w - px(12.0) - actions.len() as i32 * px(40.0);
        let side = if arabic { Align::Right } else { Align::Left };
        let mut below: &str = if wait { &note.hint } else { &note.text };
        if self.over && !wait {
            // says what a click or a drag would do
            for a in &actions {
                if a.id == self.hot {
                    below = l(a.name);
                }
            }
            if self.hot == NONE && !(if note.file.is_empty() { &note.copy } else { &note.file }).is_empty() {
                below = l(S::DragOut);
            }
        }
        if below.is_empty() {
            back.say(&note.title, &flip(rect(px(68.0), 0, text_right, size.h)), rules::BODY * scale, c.ink, side);
        } else {
            back.say(&note.title, &flip(rect(px(68.0), px(13.0), text_right, px(35.0))), rules::BODY * scale, c.ink, side);
            back.say(below, &flip(rect(px(68.0), px(34.0), text_right, px(54.0))), rules::LABEL * scale, c.muted, side);
        }
        let mut x = text_right + px(6.0);
        for a in &actions {
            let r = flip(bx(x, px(17.0), px(34.0), px(34.0)));
            let lit = self.glow[a.id as usize].now;
            back.cell(&r, anim::blend(c.panel, c.accent, lit));
            back.draw_lit(a.icon, &r, 17.0 * scale, anim::blend(c.ink, c.accent_ink, lit), lit);
            self.zones.push((r, a.id));
            x += px(40.0);
        }
        back.edge(scale);
        back.end();
    }

    pub fn leave_after(&self, ms: u32) {
        if self.note.kind != ToastKind::Wait || self.note.hint.is_empty() {
            timer(self.hwnd, 1, ms);
        }
    }

    /// Lights what is pointed at, a little at a time.
    fn point_at(&mut self, id: i32, over: bool) {
        self.hot = id;
        self.over = over;
        for (i, glow) in self.glow.iter_mut().enumerate() {
            glow.set(if i as i32 == id && id != NONE { 1.0 } else { 0.0 });
        }
        self.render();
        dirty(self.hwnd, None);
        if self.glow.iter().any(|g| !g.resting()) {
            anim::want_frames(self.hwnd);
        }
    }

    fn close_now(&mut self) {
        anim::no_more_frames(self.hwnd);
        destroy(self.hwnd);
        self.note = Note::default();
        self.back.free();
    }

    /// Slides away, then closes.
    fn go(&mut self) {
        stop_timer(self.hwnd, 1);
        if self.motion.leave(self.hwnd, (0, self.px(10.0))) {
            self.close_now();
        }
    }
}

impl Window for Toast {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }
    fn set_hwnd(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
    }
    fn on(&mut self, message: u32, w: WPARAM, lp: LPARAM) -> LRESULT {
        let hwnd = self.hwnd;
        let p = Point::from_l(lp);
        let at = |zones: &[(Rect, i32)], p: Point| zones.iter().find(|z| z.0.has(p)).map_or(NONE, |z| z.1);
        match message {
            WM_PAINT => {
                paint(hwnd, &self.back);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_FRAME => {
                anim::frame_taken(hwnd);
                let step = self.motion.step(hwnd);
                if step == Step::Left {
                    self.close_now();
                    return LRESULT(0);
                }
                let mut lit = false;
                for glow in &mut self.glow {
                    lit |= glow.step(crate::rules::FADE);
                }
                if lit {
                    self.render();
                    dirty(hwnd, None);
                } else if step != Step::Moving {
                    anim::no_more_frames(hwnd);
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                if !self.motion.leaving {
                    self.pressed = Some(p);
                    unsafe { SetCapture(hwnd) };
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if self.motion.leaving {
                    return LRESULT(0);
                }
                unsafe {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    _ = TrackMouseEvent(&mut track);
                }
                stop_timer(hwnd, 1); // stays while the pointer is on it
                if let Some(pressed) = self.pressed.filter(|_| w.0 & 1 != 0) {
                    let (far_x, far_y) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
                    if (p.x - pressed.x).abs() > far_x || (p.y - pressed.y).abs() > far_y {
                        let body = !self.zones.iter().any(|z| z.0.has(pressed));
                        self.pressed = None;
                        if !body || self.draggable().is_empty() {
                            return LRESULT(0);
                        }
                        let number = *TOAST_NUMBER.get();
                        let mine = self.note.clone(); // a new capture may replace this window before the drag is over
                        let file = self.draggable().to_string();
                        let taken = crate::drag::drag_out(hwnd, &file, mine.image.as_deref());
                        if number != *TOAST_NUMBER.get() || !toast_is_open() {
                            return LRESULT(0);
                        }
                        if taken {
                            self.go();
                        } else {
                            self.leave_after(3200);
                        }
                        return LRESULT(0);
                    }
                }
                let id = at(&self.zones, p);
                if id != self.hot || !self.over {
                    self.point_at(id, true);
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                if !self.motion.leaving {
                    self.point_at(NONE, false);
                    self.leave_after(1200);
                }
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                unsafe { SetCursor(LoadCursorW(None, if self.hot != NONE || !self.draggable().is_empty() { IDC_HAND } else { IDC_ARROW }).ok()) };
                return LRESULT(1);
            }
            WM_LBUTTONUP => {
                unsafe { _ = ReleaseCapture() };
                if self.pressed.take().is_none() {
                    return LRESULT(0); // the end of a drag, or the button went down somewhere else
                }
                let id = at(&self.zones, p);
                let mine = self.note.clone();
                self.go();
                let cursor = cursor();
                match id {
                    // whatever follows may replace this note, so nothing may come after it
                    DO_PIN => {
                        if let Some(image) = mine.image {
                            let at = point(cursor.x - image.w, cursor.y - image.h);
                            pin_near(image, at);
                        }
                    }
                    DO_SHOW => crate::output::reveal(&mine.file),
                    DO_RESTART => post(crate::main_window(), WM_SNIPT, Command::Restart as usize, 0),
                    DO_PLAY => unsafe {
                        ShellExecuteW(None, w!("open"), PCWSTR(wide(&mine.file).as_ptr()), None, None, SW_SHOWNORMAL);
                    },
                    DO_OPEN => _ = crate::app::open_link(&mine.link),
                    DO_EDIT => {
                        if let Some(image) = mine.image {
                            crate::app::edit_image(image);
                        }
                    }
                    DO_GIF => _ = crate::app::start_self(&format!("gif \"{}\" {} {}", mine.file, mine.gif.0, mine.gif.1)),
                    DO_SAVE => {
                        if let Some(image) = mine.image {
                            crate::app::deliver_image(image, true);
                        }
                    }
                    _ => {}
                }
                unsafe { _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0)) }; // a process that only waits for this note can go now
                return LRESULT(0);
            }
            WM_TIMER => {
                self.go();
                return LRESULT(0);
            }
            WM_NCDESTROY => anim::no_more_frames(hwnd),
            _ => {}
        }
        default_on(self, message, w, lp)
    }
}

pub fn show_toast_of(kind: ToastKind, title: &str, text: &str) {
    show_toast(Note { kind, title: title.to_string(), text: text.to_string(), ..Default::default() });
}

pub fn show_toast(note: Note) {
    let mut replaces = false;
    if let Some(mut old) = TOAST.get().take() {
        replaces = !old.hwnd.is_invalid() && !old.motion.leaving;
        old.close_now();
        retire(old);
    }
    *TOAST_NUMBER.get() += 1;
    let mut toast = Box::new(Toast { scale: 1.0, ..Default::default() });
    if note.kind == ToastKind::Done && note.text.len() == 7 && note.text.starts_with('#') {
        toast.swatch = 0xFF000000 | u32::from_str_radix(&note.text[1..], 16).unwrap_or(0);
    }
    let restart = note.restart;
    let long = note.gif.0 > 0 || !note.link.is_empty();
    let (problem, picture) = (note.kind == ToastKind::Problem, note.image.is_some());
    toast.note = note;
    let screen = screen_at(&screens(), cursor());
    toast.scale = screen.scale;
    let size = toast.size();
    let margin = toast.px(16.0);
    let mut place = bx(screen.work.right - size.w - margin, screen.work.bottom - size.h - margin, size.w, size.h);
    let corner = crate::widget::widget_rect();
    if !corner.empty() && !place.clip(&corner.grow(margin / 2)).empty() {
        // above the menu, or beside it when there is no room above
        place = place.shift(0, corner.top - margin / 2 - place.bottom);
        if place.top < screen.work.top {
            place = place.shift(corner.left - margin / 2 - place.right, screen.work.bottom - margin - place.bottom);
        }
    }
    let this: *mut Toast = &mut *toast;
    *TOAST.get() = Some(toast);
    let toast = unsafe { &mut *this };
    open_window(this, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, WS_POPUP, place, "Snipt note");
    crate::widget::hide_from_captures(toast.hwnd); // so it never shows up in the next capture
    round_window(toast.hwnd, true);
    toast.glass = if crate::glass::on() { crate::glass::behind(place, toast.scale) } else { None };
    toast.render();
    if replaces {
        toast.motion.stay(toast.hwnd, place);
    } else {
        toast.motion.arrive(toast.hwnd, place, (0, toast.px(14.0)));
    }
    unsafe {
        _ = ShowWindow(toast.hwnd, SW_SHOWNOACTIVATE);
        _ = UpdateWindow(toast.hwnd);
    }
    say_as_title(toast.hwnd, &toast.words(), true);
    toast.leave_after(if restart { 12000 } else if long { 8000 } else if problem { 5000 } else if picture { 4000 } else { 3200 });
}

/// Changes what is on screen now. False when it has been closed.
pub fn update_toast(text: &str) -> bool {
    if !toast_is_open() {
        return false;
    }
    let toast = TOAST.get().as_mut().unwrap();
    toast.note.text = text.to_string();
    toast.render();
    dirty(toast.hwnd, None);
    say_as_title(toast.hwnd, &toast.words(), false);
    true
}

pub fn toast() -> Option<&'static mut Toast> {
    TOAST.get().as_deref_mut()
}

pub fn toast_is_open() -> bool {
    TOAST.get().as_ref().is_some_and(|t| !t.hwnd.is_invalid() && !t.motion.leaving)
}

pub fn close_toast() {
    if let Some(toast) = TOAST.get().as_mut().filter(|t| !t.hwnd.is_invalid()) {
        toast.close_now();
    }
}

// ---------------------------------------------------------------- outline

/// An orange frame just outside an area. It is hollow, so whatever is inside still gets the mouse, and never appears in captures.
#[derive(Default)]
pub struct Outline {
    pub hwnd: HWND,
    motion: Motion,
}

impl Outline {
    pub fn around(&mut self, area: Rect, scale: f32) {
        let t = 2.max((2.0 * scale) as i32);
        let outer = area.grow(t);
        open_window(self as *mut Outline, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED, WS_POPUP, outer, "Snipt frame");
        unsafe {
            let ring = CreateRectRgn(0, 0, outer.w(), outer.h());
            let hole = CreateRectRgn(t, t, outer.w() - t, outer.h() - t);
            CombineRgn(Some(ring), Some(ring), Some(hole), RGN_DIFF);
            _ = DeleteObject(hole.into());
            SetWindowRgn(self.hwnd, Some(ring), false);
            _ = SetWindowDisplayAffinity(self.hwnd, WDA_EXCLUDEFROMCAPTURE);
            self.motion.arrive(self.hwnd, outer, (0, 0));
            _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }
}

impl Window for Outline {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }
    fn set_hwnd(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
    }
    fn on(&mut self, message: u32, w: WPARAM, lp: LPARAM) -> LRESULT {
        match message {
            WM_FRAME => {
                anim::frame_taken(self.hwnd);
                if self.motion.step(self.hwnd) != Step::Moving {
                    anim::no_more_frames(self.hwnd);
                }
                LRESULT(0)
            }
            WM_PAINT => unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(self.hwnd, &mut paint);
                let accent = accent();
                let brush = CreateSolidBrush(COLORREF((accent >> 16 & 255) | (accent & 0xFF00) | (accent & 255) << 16));
                FillRect(dc, &paint.rcPaint, brush);
                _ = DeleteObject(brush.into());
                _ = EndPaint(self.hwnd, &paint);
                LRESULT(0)
            },
            _ => {
                if message == WM_NCDESTROY {
                    anim::no_more_frames(self.hwnd);
                }
                default_on(self, message, w, lp)
            }
        }
    }
}

// ---------------------------------------------------------------- pins

pub struct Pin {
    pub hwnd: HWND,
    pub image: ImageRef,
    pub zoom: f32,
    pub opacity: i32,
    /// Where the zoom is heading, and the spot that stays under the pointer meanwhile.
    zooming: Level,
    anchor: Point,
    hold: (f32, f32),
    fading: Level,
    /// What a touchpad has turned so far: it sends many small turns.
    turned: i32,
    motion: Motion,
}

static PINS: Ui<Vec<Box<Pin>>> = Ui::new(Vec::new());

const MENU_COPY: i32 = 1;
const MENU_SAVE: i32 = 2;
const MENU_CLOSE: i32 = 3;
const MENU_FADE: i32 = 100;

impl Pin {
    /// Zoom around the pointer, so the spot under it stays put.
    pub fn place(&mut self, anchor: Point, next: f32) {
        let r = window_rect(self.hwnd);
        self.anchor = anchor;
        self.hold = ((anchor.x - r.left) as f32 / r.w() as f32, (anchor.y - r.top) as f32 / r.h() as f32);
        self.zooming.set(next);
        if self.zooming.resting() {
            self.zoom_to(next);
        } else {
            anim::want_frames(self.hwnd);
        }
    }

    fn zoom_to(&mut self, zoom: f32) {
        self.zoom = zoom;
        let w = 24.max((self.image.w as f32 * zoom).round() as i32) + 2;
        let h = 24.max((self.image.h as f32 * zoom).round() as i32) + 2;
        unsafe { _ = SetWindowPos(self.hwnd, None, (self.anchor.x as f32 - self.hold.0 * w as f32) as i32, (self.anchor.y as f32 - self.hold.1 * h as f32) as i32, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
        dirty(self.hwnd, None);
    }

    pub fn fade(&mut self, percent: i32) {
        self.opacity = percent.clamp(20, 100);
        self.fading.set(self.opacity as f32);
        if self.fading.resting() {
            self.show_faded();
        } else {
            anim::want_frames(self.hwnd);
        }
    }

    fn show_faded(&mut self) {
        self.motion.solid = (self.fading.now * 255.0 / 100.0) as u8;
        if !self.motion.active {
            unsafe { _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), self.motion.solid, LWA_ALPHA) };
        }
    }

    fn close(&mut self) {
        self.motion.home = window_rect(self.hwnd); // it leaves from where it was dragged to
        if self.motion.leave(self.hwnd, (0, 0)) {
            destroy(self.hwnd);
        }
    }

    fn act(&mut self, id: i32) {
        match id {
            MENU_COPY => crate::app::deliver_image(self.image.clone(), false),
            MENU_SAVE => crate::app::deliver_image(self.image.clone(), true),
            MENU_CLOSE => self.close(),
            _ if id >= MENU_FADE => self.fade(id - MENU_FADE),
            _ => {}
        }
    }
}

impl Window for Pin {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }
    fn set_hwnd(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
    }
    fn on(&mut self, message: u32, w: WPARAM, lp: LPARAM) -> LRESULT {
        let hwnd = self.hwnd;
        let control = || unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 };
        match message {
            WM_FRAME => {
                anim::frame_taken(hwnd);
                let step = self.motion.step(hwnd);
                if step == Step::Left {
                    anim::no_more_frames(hwnd);
                    destroy(hwnd);
                    return LRESULT(0);
                }
                let mut busy = step == Step::Moving;
                if self.zooming.step(crate::rules::ZOOM) {
                    self.zoom_to(self.zooming.now);
                    busy = true;
                }
                if self.fading.step(crate::rules::SCROLL) {
                    self.show_faded();
                    busy = true;
                }
                if !busy {
                    anim::no_more_frames(hwnd);
                }
                return LRESULT(0);
            }
            WM_PAINT => unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let mut r = RECT::default();
                _ = GetClientRect(hwnd, &mut r);
                let image = &self.image;
                let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: image.w, biHeight: -image.h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
                SetStretchBltMode(dc, if self.zoom < 1.0 { HALFTONE } else { COLORONCOLOR });
                _ = SetBrushOrgEx(dc, 0, 0, None);
                StretchDIBits(dc, 1, 1, r.right - 2, r.bottom - 2, 0, 0, image.w, image.h, Some(image.px.as_ptr() as *const _), &info, DIB_RGB_COLORS, SRCCOPY);
                FrameRect(dc, &r, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                _ = EndPaint(hwnd, &paint);
                return LRESULT(0);
            },
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCHITTEST => return LRESULT(HTCAPTION as isize), // drag it by any part
            WM_NCLBUTTONDBLCLK => {
                self.close();
                return LRESULT(0);
            }
            WM_NCRBUTTONUP => unsafe {
                let (Ok(menu), Ok(fade)) = (CreatePopupMenu(), CreatePopupMenu()) else { return LRESULT(0) };
                let add = |menu: HMENU, flags: MENU_ITEM_FLAGS, id: usize, text: &str| _ = AppendMenuW(menu, flags, id, PCWSTR(wide(text).as_ptr()));
                for percent in [100, 75, 50, 25] {
                    add(fade, MF_STRING | if percent == self.opacity { MF_CHECKED } else { MENU_ITEM_FLAGS(0) }, (MENU_FADE + percent) as usize, &format!("{percent}%"));
                }
                add(menu, MF_STRING, MENU_COPY as usize, &format!("{}\tCtrl+C", l(S::Copy)));
                add(menu, MF_STRING, MENU_SAVE as usize, &format!("{}\tCtrl+S", l(S::Save)));
                add(menu, MF_POPUP, fade.0 as usize, l(S::Opacity));
                _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                add(menu, MF_STRING, MENU_CLOSE as usize, &format!("{}\tEsc", l(S::Close)));
                _ = SetForegroundWindow(hwnd);
                let p = Point::from_l(lp);
                let id = TrackPopupMenu(menu, TPM_RETURNCMD | if settings().arabic { TPM_LAYOUTRTL } else { TRACK_POPUP_MENU_FLAGS(0) }, p.x, p.y, None, hwnd, None);
                _ = DestroyMenu(menu);
                self.act(id.0);
                return LRESULT(0);
            },
            WM_MOUSEWHEEL => {
                self.turned += (w.0 >> 16) as i16 as i32;
                let notches = self.turned / 120;
                self.turned -= notches * 120;
                if notches == 0 {
                    return LRESULT(0);
                }
                if control() {
                    self.fade(self.opacity + notches * 10);
                } else {
                    self.place(Point::from_l(lp), (self.zooming.goal * 1.1f32.powi(notches)).clamp(0.1, 8.0));
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                if w.0 == VK_ESCAPE.0 as usize {
                    self.act(MENU_CLOSE);
                } else if control() && w.0 == 'C' as usize {
                    self.act(MENU_COPY);
                } else if control() && w.0 == 'S' as usize {
                    self.act(MENU_SAVE);
                }
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                anim::no_more_frames(hwnd);
                let result = default_on(self, message, w, lp);
                post(crate::main_window(), WM_SNIPT, Command::None as usize, 0); // wakes the main loop to forget closed pins
                return result;
            }
            _ => {}
        }
        default_on(self, message, w, lp)
    }
}

pub fn pins() -> &'static mut Vec<Box<Pin>> {
    PINS.get()
}

pub fn sweep_pins() {
    PINS.get().retain(|p| !p.hwnd.is_invalid());
}

/// Beside the pointer, but never partly outside the screen when it fits on it.
pub fn pin_near(image: ImageRef, at: Point) {
    let work = screen_at(&screens(), cursor()).work;
    let x = at.x.clamp(work.left + 1, (work.right - image.w - 1).max(work.left + 1));
    let y = at.y.clamp(work.top + 1, (work.bottom - image.h - 1).max(work.top + 1));
    open_pin(image, point(x, y));
}

pub fn open_pin(mut image: ImageRef, at: Point) {
    if image.alpha {
        // a pin is an opaque rectangle, so rounded corners become white
        let mut solid = Image::new(image.w, image.h);
        for (to, &p) in solid.px.iter_mut().zip(&image.px) {
            let a = p >> 24;
            let mix = |shift: u32| ((((p >> shift) & 255) * a + 255 * (255 - a)) / 255) << shift;
            *to = 0xFF000000 | mix(16) | mix(8) | mix(0);
        }
        image = std::sync::Arc::new(solid);
    }
    let mut pin = Box::new(Pin { hwnd: HWND::default(), image: image.clone(), zoom: 1.0, opacity: 100, zooming: Level::at(1.0), anchor: point(0, 0), hold: (0.0, 0.0), fading: Level::at(100.0), turned: 0, motion: Motion::default() });
    let mut r = bx(at.x - 1, at.y - 1, image.w + 2, image.h + 2);
    let screen = screen_at(&screens(), point((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    if r.h() > screen.work.h() || r.w() > screen.work.w() {
        // a long page, or a picture of two screens, starts zoomed to fit
        pin.zoom = ((screen.work.h() as f32 - 40.0) / image.h as f32).min((screen.work.w() as f32 - 40.0) / image.w as f32);
        pin.zooming.jump(pin.zoom);
        r = bx(screen.work.left + 20, screen.work.top + 20, (image.w as f32 * pin.zoom) as i32 + 2, (image.h as f32 * pin.zoom) as i32 + 2);
    }
    let this: *mut Pin = &mut *pin;
    PINS.get().push(pin);
    let pin = unsafe { &mut *this };
    open_window(this, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, WS_POPUP, r, "Snipt pin");
    pin.motion.arrive(pin.hwnd, r, (0, 0));
    unsafe { _ = ShowWindow(pin.hwnd, SW_SHOWNOACTIVATE) };
}
