//! The snips of the last week, newest first. Pictures come from the files already kept for pasting, so nothing extra stays in memory.
use crate::rules;
use crate::anim::{self, Level, Motion, Step, WM_FRAME};
use crate::app;
use crate::backdrop::shrink_to;
use crate::base::*;
use crate::capture::{Screen, screen_at, screens};
use crate::output::*;
use crate::popups::{Note, ToastKind, open_pin, pin_near, show_toast, show_toast_of};
use crate::speak::{self, Kind, Part};
use crate::settings::{Home, key_name, settings};
use crate::surface::*;
use crate::widget::{hide_from_captures, place_at_home};
use crate::words::{S, fill, l};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx, GetUserDefaultLocaleName, LOCALE_ITIME, LOCALE_RETURN_NUMBER, TIME_NOSECONDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub const NONE: i32 = 0;
pub const CLOSE: i32 = 1;
pub const CLEAR: i32 = 2;
/// From there on, eight for every snip.
pub const SNIP_FIRST: i32 = 100;
pub const DO_COPY: i32 = 0;
pub const DO_EDIT: i32 = 1;
pub const DO_PIN: i32 = 2;
pub const DO_SAVE: i32 = 3;
pub const DO_PLAY: i32 = 4;
pub const DO_GIF: i32 = 5;
pub const DO_SHOW: i32 = 6;

pub fn id_of(index: i32, what: i32) -> i32 {
    SNIP_FIRST + index * 8 + what
}
pub fn index_of(id: i32) -> i32 {
    (id - SNIP_FIRST) / 8
}
pub fn part_of(id: i32) -> i32 {
    (id - SNIP_FIRST) % 8
}

const WIDE: f32 = 360.0;
const HEAD: f32 = 52.0;
const THUMB: f32 = 78.0;
const CAPTION: f32 = 22.0;
const FOOT: f32 = 34.0;
const EMPTY: f32 = 120.0;
const COLUMNS: i32 = 3;
const MOST_ROWS: i32 = 4;

/// From the thread that makes small pictures.
#[derive(Default)]
struct Tray {
    ready: Mutex<Vec<(usize, ImageRef)>>,
    stop: AtomicBool,
}

pub struct History {
    pub hwnd: HWND,
    pub back: Surface,
    pub scale: f32,
    pub screen: Screen,
    pub snips: Vec<Snip>,
    pub thumbs: Vec<Option<ImageRef>>,
    asked: Vec<bool>,
    tray: Arc<Tray>,
    /// The row at the top.
    pub first: i32,
    pub hot: i32,
    /// How far each thing the mouse is on, or just left, is lit.
    warm: Vec<(i32, Level)>,
    pub pressed: i32,
    pub focus: i32,
    turned: i32,
    dragging: bool,
    from: Point,
    pub zones: Vec<(Rect, i32)>,
    /// Where the list is on its way to `first`.
    scroll: Level,
    motion: Motion,
    /// What is behind the window, blurred.
    pub glass: Option<crate::glass::Ground>,
}

static HISTORY: Ui<Option<Box<History>>> = Ui::new(None);

fn moving(snip: &Snip) -> bool {
    snip.saved
}
fn convertible(snip: &Snip) -> bool {
    snip.saved && ends_with(&snip.name, ".mp4")
}

fn actions(snip: &Snip) -> Vec<(Icon, S, i32)> {
    if !moving(snip) {
        return vec![(Icon::Pen, S::Edit, DO_EDIT), (Icon::Pin, S::Pin, DO_PIN), (Icon::Save, S::Save, DO_SAVE)];
    }
    let mut all = vec![(Icon::Play, S::Play, DO_PLAY)];
    if convertible(snip) {
        all.push((Icon::Gif, S::MakeGif, DO_GIF));
    }
    all.push((Icon::Folder, S::OpenFolder, DO_SHOW));
    all
}

/// The day and the time in the language Snipt speaks, which is not always the one of Windows.
fn when_was(t: &SYSTEMTIME) -> String {
    let now = local_time();
    let mut own = [0u16; 85];
    let mut clock = [0u16; 64];
    let mut day = [0u16; 64];
    let mut hours = 0u32;
    unsafe {
        GetUserDefaultLocaleName(&mut own);
        let (wanted, other) = if settings().arabic { ("ar", w!("ar-SA")) } else { ("en", w!("en-US")) };
        let name = if text(&own).starts_with(wanted) { PCWSTR::null() } else { other };
        // 12 or 24 hours stays as it is in Windows
        let room = std::slice::from_raw_parts_mut(&mut hours as *mut u32 as *mut u16, 2);
        GetLocaleInfoEx(PCWSTR::null(), LOCALE_ITIME | LOCALE_RETURN_NUMBER, Some(room));
        let form = if name.is_null() { PCWSTR::null() } else if hours == 1 { w!("HH:mm") } else { w!("h:mm tt") };
        GetTimeFormatEx(name, TIME_NOSECONDS, Some(t), form, Some(&mut clock));
        if t.wYear == now.wYear && t.wMonth == now.wMonth && t.wDay == now.wDay {
            return text(&clock);
        }
        GetDateFormatEx(name, Default::default(), Some(t), w!("ddd"), Some(&mut day), PCWSTR::null());
    }
    format!("{} {}", text(&day), text(&clock))
}

impl History {
    pub fn new(screen: Screen) -> History {
        History {
            hwnd: HWND::default(),
            back: Surface::default(),
            scale: screen.scale,
            screen,
            snips: Vec::new(),
            thumbs: Vec::new(),
            asked: Vec::new(),
            tray: Arc::default(),
            first: 0,
            hot: NONE,
            warm: Vec::new(),
            pressed: NONE,
            focus: NONE,
            turned: 0,
            dragging: false,
            from: point(0, 0),
            zones: Vec::new(),
            scroll: Level::at(0.0),
            motion: Motion::default(),
            glass: None,
        }
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    fn rows(&self) -> i32 {
        (self.snips.len() as i32 + COLUMNS - 1) / COLUMNS
    }

    pub fn shown_rows(&self) -> i32 {
        let room = self.screen.work.h() - self.px(32.0) - self.px(HEAD) - self.px(FOOT);
        self.rows().min(room / self.px(THUMB + CAPTION)).clamp(1, MOST_ROWS)
    }

    pub fn size(&self) -> Size {
        Size { w: self.px(WIDE), h: self.px(HEAD) + self.px(FOOT) + if self.snips.is_empty() { self.px(EMPTY) } else { self.shown_rows() * self.px(THUMB + CAPTION) } }
    }

    fn flip(&self, r: Rect) -> Rect {
        if !settings().arabic {
            return r;
        }
        let w = self.px(WIDE);
        rect(w - r.right, r.top, w - r.left, r.bottom)
    }

    // ---------------------------------------------------------------- drawing

    fn lit(&self, id: i32) -> f32 {
        self.warm.iter().find(|w| w.0 == id).map_or(0.0, |w| w.1.now)
    }

    /// What the mouse is on lights up, what it left fades: a picture with its buttons, and the button itself.
    fn warm_up(&mut self) {
        let cell = if self.hot >= SNIP_FIRST { id_of(index_of(self.hot), 0) } else { NONE };
        let still = self.hwnd.is_invalid();
        for id in [cell, self.hot] {
            if id != NONE && !self.warm.iter().any(|w| w.0 == id) {
                self.warm.push((id, Level::at(0.0)));
            }
        }
        for (id, level) in &mut self.warm {
            level.set(if *id == cell || *id == self.hot { 1.0 } else { 0.0 });
            if still {
                level.jump(level.goal);
            }
        }
        self.warm.retain(|w| !w.1.resting() || w.1.now > 0.0);
        if self.warm.iter().any(|w| !w.1.resting()) {
            anim::want_frames(self.hwnd);
        }
    }

    fn button(&mut self, r: Rect, id: i32, icon: Option<Icon>, words: &str) {
        let c = colours();
        let at = self.flip(r);
        let over = self.hot == id;
        let down = over && self.pressed == id;
        let at = if down && crate::style::shape().motion.press < 1.0 { at.grow(-1) } else { at };
        self.back.cell(&at, if down { c.accent } else { anim::blend(c.panel, c.raise, self.lit(id)) });
        let ink = if down { c.accent_ink } else { c.ink };
        match icon {
            Some(icon) => self.back.draw_lit(icon, &at, 16.0 * self.scale, ink, self.lit(id)),
            None => self.back.say(words, &at, rules::LABEL * self.scale, ink, Align::Centre),
        }
        if self.focus == id {
            self.back.ring(&at.grow(self.px(2.0)), c.accent_edge, 1.max(self.px(2.0)));
        }
        self.zones.push((at, id));
    }

    pub fn render(&mut self) {
        self.warm_up();
        let c = colours();
        let size = self.size();
        if !self.back.create(size.w, size.h) {
            return;
        }
        self.zones.clear();
        let scale = self.scale;
        let start = if settings().arabic { Align::Right } else { Align::Left };
        self.back.begin(None);
        if crate::glass::on() && self.glass.as_ref().is_none_or(|g| !g.covers(size)) {
            self.glass = crate::glass::behind(if self.hwnd.is_invalid() { bx(0, 0, size.w, size.h) } else { window_rect(self.hwnd) }, scale);
        }
        self.back.ground(self.glass.as_mut(), c.ground, scale);
        crate::glass::outline(self.hwnd, size, scale);
        let loose = crate::style::loose();
        let head = self.px(HEAD);
        let foot = rect(0, size.h - self.px(FOOT), size.w, size.h);

        self.back.page(&rect(0, head, size.w, size.h), scale);

        // The list first: while it scrolls, a row may reach under the head and the foot, which are drawn over it
        let mut about = l(S::HistoryNote).to_string();
        // in the round styles the first and the last picture end where the title and the buttons do
        let side = if loose { self.px(rules::EDGE - 6.0) } else { 0 };
        let wide = (size.w - 2 * side) / COLUMNS;
        let thumb = self.px(THUMB);
        let words = self.px(if loose { 6.0 } else { 8.0 });
        let high = self.px(THUMB + CAPTION);
        let rows = self.shown_rows();
        let top_row = self.scroll.now.floor().max(0.0) as i32;
        let offset = ((self.scroll.now - top_row as f32) * high as f32).round() as i32;
        let mut cells: Vec<(Rect, i32)> = Vec::new();
        for i in top_row * COLUMNS..(self.snips.len() as i32).min((top_row + rows + 1) * COLUMNS) {
            let snip = &self.snips[i as usize];
            let column = i % COLUMNS;
            let row = i / COLUMNS - top_row;
            let y = head + row * high - offset;
            let left = side + column * wide;
            let cell = bx(left, y, if column == COLUMNS - 1 { size.w - side - left } else { wide }, high);
            let at = self.flip(cell);
            // in the round styles each picture lies on the sheet by itself, with room around it instead of lines
            let picture = rect(at.left, at.top, at.right, at.top + thumb).grow(if loose { -self.px(6.0) } else { 0 });
            let over = self.hot >= id_of(i, 0) && self.hot < id_of(i + 1, 0);
            let warm = self.lit(id_of(i, 0));
            let picture = if anim::sliding() && loose { picture.grow((warm * self.px(2.0) as f32).round() as i32) } else { picture };
            let lit = anim::blend(c.clear, c.raise, warm);
            // its corners go round those of the picture in it
            if loose { self.back.block_round(&at.grow(-self.px(2.0)), lit, (crate::kit::ROW + 4.0) * scale) } else { self.back.fill(&at, lit) }
            self.back.film(&at, self.px(2.0));
            let has_thumb = self.thumbs[i as usize].is_some();
            if let Some(image) = &self.thumbs[i as usize] {
                if loose { self.back.draw_image_round(image, &picture, crate::kit::ROW * scale) } else { self.back.draw_image(image, &picture) }
            } else {
                let tile = if moving(snip) { ORANGE.fill() } else { c.soft };
                if loose { self.back.block_round(&picture, tile, crate::kit::ROW * scale) } else { self.back.fill(&picture, tile) }
                if moving(snip) {
                    self.back.draw_stroked(Icon::Video, &picture, 24.0 * scale, ORANGE.line(), 2.0);
                }
            }
            if moving(snip) && has_thumb {
                // a still from a recording needs to say what it is
                let mark = self.flip(bx(cell.left + self.px(6.0), y + self.px(6.0), self.px(22.0), self.px(22.0)));
                self.back.fill(&mark, INK);
                self.back.draw(Icon::Play, &mark, 12.0 * scale, PAPER);
            }
            self.back.say(&when_was(&snip.taken), &rect(at.left + words, at.top + thumb, at.right - words, at.bottom - 1), rules::LABEL * scale, anim::blend(c.muted, c.ink, warm), start);
            cells.push((at, id_of(i, 0)));
            if over {
                about = l(S::Copy).to_string();
                let all = actions(snip);
                let mut ax = cell.right - self.px(4.0) - all.len() as i32 * self.px(27.0);
                for (icon, name, what) in all {
                    let r = self.flip(bx(ax, y + thumb - self.px(30.0), self.px(26.0), self.px(26.0)));
                    let lit = self.hot == id_of(i, what);
                    // over a picture, so never see-through
                    let near = self.lit(id_of(i, what));
                    self.back.cell(&r, anim::blend(plate(), c.accent, near));
                    self.back.draw_lit(icon, &r, 14.0 * scale, anim::blend(solid_colours().ink, c.accent_ink, near), near);
                    cells.push((r, id_of(i, what)));
                    if lit {
                        about = l(name).to_string();
                    }
                    ax += self.px(27.0);
                }
            }
            if self.focus == id_of(i, 0) {
                // as round as the ground behind the picture, or it runs through the words beneath
                self.back.ring_at(&at, c.accent_edge, 1.max(self.px(if loose { 2.0 } else { 3.0 })), if loose { (crate::kit::ROW + 5.0) * scale } else { 0.0 });
            }
            if column != 0 && !loose {
                self.back.fill(&self.flip(bx(left, y, 1, high)), c.rule);
            }
            self.back.fill(&bx(0, y + high - 1, size.w, 1), if loose { 0 } else { c.rule });
        }
        // Where the list is, when there is more of it than fits
        if self.rows() > rows {
            let all = rows * high;
            let length = self.px(20.0).max(all * rows / self.rows());
            let down = ((all - length) as f32 * self.scroll.now / 1.max(self.rows() - rows) as f32).round() as i32;
            self.back.fill(&self.flip(bx(size.w - self.px(4.0), head + down, self.px(4.0), length)), c.accent);
        }

        // The head, on graph paper
        let side = self.px(30.0);
        let top = (head - side) / 2;
        self.back.ground_in(self.glass.as_mut(), c.ground, scale, &bx(0, 0, size.w, head));
        self.back.paper(&bx(0, 0, size.w, head), scale);
        self.back.film(&bx(0, 0, size.w, head), self.px(4.0));
        self.back.say(l(S::History), &self.flip(rect(self.px(rules::EDGE), 0, self.px(200.0), head)), rules::HEADING * scale, c.ink, start);
        let mut x = size.w - self.px(rules::EDGE) - side;
        self.button(bx(x, top, side, side), CLOSE, Some(Icon::Close), "");
        if !self.snips.is_empty() {
            let wide = measure(l(S::Clear), rules::LABEL * scale, Face::Ui).w + self.px(20.0);
            x -= wide + self.px(6.0);
            self.button(bx(x, top, wide, side), CLEAR, None, l(S::Clear));
        }
        self.back.fill(&bx(0, head - 1, size.w, 1), c.rule);
        let list = rect(0, head, size.w, foot.top);
        for (r, id) in cells {
            let seen = r.clip(&list);
            if !seen.empty() {
                self.zones.push((seen, id));
            }
        }

        if self.snips.is_empty() {
            self.back.say(l(S::HistoryEmpty), &bx(self.px(rules::EDGE), head + self.px(32.0), size.w - self.px(2.0 * rules::EDGE), self.px(2.0 * rules::EDGE)), rules::BODY * scale, c.ink, Align::Centre);
            let s = settings();
            let key = if s.replace_snipping_tool { "Win+Shift+S".to_string() } else if s.area_key != 0 { key_name(s.area_key) } else { key_name(s.widget_key) };
            self.back.say(&fill(S::HistoryEmptyNote, &key), &bx(self.px(rules::EDGE), head + self.px(60.0), size.w - self.px(2.0 * rules::EDGE), self.px(24.0)), rules::LABEL * scale, c.muted, Align::Centre);
        }
        self.back.ground_in(self.glass.as_mut(), c.ground, scale, &foot);
        self.back.fill(&foot, c.bg);
        self.back.film(&foot, self.px(4.0));
        self.back.fill(&bx(0, foot.top - 1, size.w, 1), c.rule);
        self.back.say(&about, &rect(self.px(rules::EDGE), foot.top, size.w - self.px(rules::EDGE), foot.bottom), rules::LABEL * scale, c.ink, start);
        self.back.edge(scale);
        self.back.end();
        if speak::asked() && !self.hwnd.is_invalid() {
            speak::note(self.hwnd, self.parts());
        }
        self.fetch_thumbs();
    }

    /// The same for whoever cannot see it: what can be pressed, and how it is called.
    pub fn parts(&self) -> Vec<Part> {
        self.zones
            .iter()
            .map(|&(place, id)| {
                let snip = self.snips.get(index_of(id).max(0) as usize).filter(|_| id >= SNIP_FIRST);
                let (kind, name) = match (id, snip) {
                    (CLOSE, _) => (Kind::Button, l(S::Close).to_string()),
                    (CLEAR, _) => (Kind::Button, l(S::Clear).to_string()),
                    (_, Some(snip)) if part_of(id) == DO_COPY => (Kind::Row, fill(if moving(snip) { S::VideoOf } else { S::PictureOf }, &when_was(&snip.taken))),
                    (_, Some(snip)) => (Kind::Button, actions(snip).into_iter().find(|a| a.2 == part_of(id)).map_or(String::new(), |a| l(a.1).to_string())),
                    _ => (Kind::Button, String::new()),
                };
                Part { kind, name, focus: self.focus == id, place, id, ..Default::default() }
            })
            .collect()
    }

    // ---------------------------------------------------------------- small pictures, made on another thread and only for what is on show

    fn fetch_thumbs(&mut self) {
        let mut jobs: Vec<(usize, String, bool)> = Vec::new();
        for i in (self.first * COLUMNS) as usize..self.snips.len().min(((self.first + self.shown_rows()) * COLUMNS) as usize) {
            if !self.asked[i] {
                jobs.push((i, self.snips[i].path.clone(), moving(&self.snips[i])));
            }
        }
        if jobs.is_empty() || self.hwnd.is_invalid() {
            return;
        }
        for job in &jobs {
            self.asked[job.0] = true;
        }
        let size = (self.px(WIDE) / COLUMNS, self.px(THUMB));
        let tray = self.tray.clone();
        let to = Win::of(self.hwnd);
        std::thread::spawn(move || unsafe {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            for (index, path, moving) in jobs {
                if tray.stop.load(Ordering::Relaxed) {
                    break;
                }
                let whole = if moving { still_of(&path, size) } else { load_image_file(&path, Some(size)) };
                let Some(mut image) = whole.and_then(|i| cover(&i, size)) else { continue };
                for p in &mut image.px {
                    *p |= 0xFF000000;
                }
                tray.ready.lock().unwrap().push((index, Arc::new(image)));
                post(to.hwnd(), crate::WM_THUMBS, 0, 0);
            }
            CoUninitialize();
        });
    }

    // ---------------------------------------------------------------- behaviour

    pub fn load(&mut self, mut list: Vec<Snip>) {
        list.truncate(300);
        self.snips = list;
        self.thumbs = vec![None; self.snips.len()];
        self.asked = vec![false; self.snips.len()];
        self.tray.stop.store(true, Ordering::Relaxed);
        self.tray = Arc::default();
        self.first = 0;
        self.scroll.jump(0.0);
        self.hot = NONE;
        self.pressed = NONE;
        if self.snips.is_empty() {
            self.focus = NONE;
        }
    }

    pub fn show(&mut self) {
        let r = place_at_home(&Home::default(), self.size(), &self.screen);
        open_window(self as *mut History, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, WS_POPUP, r, "Snipt recent");
        round_window(self.hwnd, true);
        hide_from_captures(self.hwnd);
        self.glass = if crate::glass::on() { crate::glass::behind(r, self.scale) } else { None };
        self.render();
        self.motion.arrive(self.hwnd, r, (0, self.px(16.0)));
        cloak(self.hwnd);
        unsafe {
            _ = ShowWindow(self.hwnd, SW_SHOW);
            _ = UpdateWindow(self.hwnd);
        }
        uncloak(self.hwnd);
        app::take_foreground(self.hwnd);
    }

    fn zone_at(&self, p: Point) -> i32 {
        self.zones.iter().rev().find(|z| z.0.has(p)).map_or(NONE, |z| z.1)
    }

    fn refresh(&mut self) {
        if !self.hwnd.is_invalid() {
            self.render();
            dirty(self.hwnd, None);
        }
    }

    fn under_pointer(&self) -> i32 {
        let mut p = cursor().win();
        unsafe { _ = ScreenToClient(self.hwnd, &mut p) };
        self.zone_at(Point::of(p))
    }

    pub fn scroll_to(&mut self, row: i32) {
        let row = row.clamp(0, 0.max(self.rows() - self.shown_rows()));
        if row == self.first {
            return;
        }
        self.first = row;
        self.scroll.set(row as f32);
        self.hot = NONE;
        if !self.hwnd.is_invalid() {
            if self.scroll.resting() {
                self.render();
                self.hot = self.under_pointer();
            } else {
                anim::want_frames(self.hwnd);
            }
        }
        self.refresh();
    }

    pub fn choose(&mut self, id: i32) {
        if id == CLOSE {
            return dismiss_history();
        }
        if id == CLEAR {
            forget_snips();
            self.load(recent_snips());
            let r = place_at_home(&Home::default(), self.size(), &self.screen);
            self.motion.home = r;
            if !self.hwnd.is_invalid() {
                unsafe { _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.w(), r.h(), SWP_NOZORDER | SWP_NOACTIVATE) };
            }
            return self.refresh();
        }
        if id < id_of(0, 0) {
            return;
        }
        let snip = self.snips[index_of(id) as usize].clone(); // a copy: closing forgets the list
        let what = part_of(id);
        let image = if moving(&snip) { None } else { load_image_file(&snip.path, None) };
        close_history();
        if !exists(&snip.path) || (!moving(&snip) && image.is_none()) {
            return show_toast_of(ToastKind::Problem, l(S::FileGone), l(S::FileGoneNote));
        }
        let cursor = cursor();
        match (what, &image) {
            (DO_EDIT, Some(image)) => {
                if app::fits_a_screen(image) {
                    return app::edit_image(image.clone());
                }
                return open_pin(image.clone(), cursor); // a whole page is taller than any screen, and a pin can be zoomed
            }
            (DO_PIN, Some(image)) => return pin_near(image.clone(), point(cursor.x - image.w / 2, cursor.y - image.h / 2)),
            (DO_SAVE, Some(image)) => return app::deliver_image(image.clone(), true),
            (DO_PLAY, _) => {
                unsafe { ShellExecuteW(None, w!("open"), PCWSTR(wide(&snip.path).as_ptr()), None, None, SW_SHOWNORMAL) };
                return;
            }
            (DO_SHOW, _) => return reveal(&snip.path),
            (DO_GIF, _) => {
                app::start_self(&format!("gif \"{}\" 0 0", snip.path));
                return;
            }
            _ => {}
        }
        if !copy_snip(&snip, image.as_deref()) {
            return show_toast_of(ToastKind::Problem, l(S::ClipboardBusy), l(S::ClipboardNote));
        }
        let mut note = Note { title: l(S::Copied).to_string(), ..Default::default() };
        match &image {
            Some(image) => {
                note.text = format!("{} \u{D7} {}", image.w, image.h);
                note.copy = snip.path.clone();
            }
            None => {
                note.text = snip.name.clone();
                note.file = snip.path.clone();
            }
        }
        note.image = image;
        show_toast(note);
    }

    pub fn key_down(&mut self, vk: VIRTUAL_KEY) {
        if vk == VK_ESCAPE {
            return dismiss_history();
        }
        let count = self.snips.len() as i32;
        if vk == VK_TAB {
            // the pictures, then Clear and Close, and round again
            let mut stops: Vec<i32> = (0..count).map(|i| id_of(i, 0)).collect();
            if count > 0 {
                stops.push(CLEAR);
            }
            stops.push(CLOSE);
            let all = stops.len();
            let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            let next = match stops.iter().position(|id| *id == self.focus) {
                Some(at) => (at + if back { all - 1 } else { 1 }) % all,
                None => if back { all - 1 } else { 0 },
            };
            return self.focus_on(stops[next]);
        }
        if (vk == VK_RETURN || vk == VK_SPACE) && (self.focus == CLEAR || self.focus == CLOSE) {
            return self.choose(self.focus);
        }
        if count == 0 {
            return;
        }
        let at = if self.focus >= id_of(0, 0) { index_of(self.focus) } else { -1 };
        let arabic = settings().arabic;
        let still = at >= 0 && !moving(&self.snips[at as usize]);
        let mut next = match vk {
            VK_RIGHT => if arabic { at - 1 } else { at + 1 },
            VK_LEFT => if arabic { at + 1 } else { at - 1 },
            VK_DOWN => if at < 0 { 0 } else { at + COLUMNS },
            VK_UP => at - COLUMNS,
            VK_NEXT => at + COLUMNS * self.shown_rows(),
            VK_PRIOR => at - COLUMNS * self.shown_rows(),
            VK_HOME => 0,
            VK_END => count - 1,
            VK_RETURN | VK_SPACE => {
                if at >= 0 {
                    self.choose(id_of(at, 0));
                }
                return;
            }
            _ => {
                let what = match vk.0 as u8 {
                    b'E' => DO_EDIT,
                    b'P' => DO_PIN,
                    b'S' => DO_SAVE,
                    _ => return,
                };
                if still && vk.0 < 256 {
                    self.choose(id_of(at, what));
                }
                return;
            }
        };
        next = next.clamp(0, count - 1);
        self.focus_on(id_of(next, 0));
    }

    /// The keyboard goes to `id`; a picture is brought into sight.
    fn focus_on(&mut self, id: i32) {
        self.focus = id;
        if id >= SNIP_FIRST {
            let row = index_of(id) / COLUMNS;
            if row < self.first {
                self.scroll_to(row);
            } else if row >= self.first + self.shown_rows() {
                self.scroll_to(row - self.shown_rows() + 1);
            }
        }
        self.refresh();
    }

    fn close_now(&mut self) {
        self.tray.stop.store(true, Ordering::Relaxed);
        anim::no_more_frames(self.hwnd);
        destroy(self.hwnd);
        self.back.free();
        self.thumbs = vec![None; self.snips.len()];
    }
}

/// Windows keeps one for every video it has seen.
fn still_of(path: &str, size: (i32, i32)) -> Option<ImageRef> {
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: size.0 * 2, cy: size.1 * 2 }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let mut info = BITMAP::default();
        let mut image = None;
        if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _)) != 0 && info.bmWidth > 0 && info.bmHeight > 0 {
            let mut made = Image::new(info.bmWidth, info.bmHeight);
            let mut want = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: made.w, biHeight: -made.h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let dc = GetDC(None);
            if GetDIBits(dc, bitmap, 0, made.h as u32, Some(made.px.as_mut_ptr() as *mut _), &mut want, DIB_RGB_COLORS) != 0 {
                image = Some(Arc::new(made));
            }
            ReleaseDC(None, dc);
        }
        _ = DeleteObject(bitmap.into());
        image
    }
}

/// Cut and shrunk so that it fills a size exactly.
fn cover(image: &Image, size: (i32, i32)) -> Option<Image> {
    let k = (size.0 as f64 / image.w as f64).max(size.1 as f64 / image.h as f64);
    let w = ((size.0 as f64 / k).round() as i32).clamp(1, image.w);
    let h = ((size.1 as f64 / k).round() as i32).clamp(1, image.h);
    let cut = crop(image, bx((image.w - w) / 2, if image.h > image.w * 2 { 0 } else { (image.h - h) / 2 }, w, h))?; // of a whole page, the top
    if cut.w > size.0 || cut.h > size.1 {
        return Some(shrink_to(&cut, size.0, size.1));
    }
    Some(cut)
}

impl Window for History {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }
    fn set_hwnd(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
    }
    fn on(&mut self, message: u32, w: WPARAM, lp: LPARAM) -> LRESULT {
        let hwnd = self.hwnd;
        let p = Point::from_l(lp);
        match message {
            WM_PAINT => {
                paint(hwnd, &self.back);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_GETOBJECT => {
                if let Some(answer) = speak::answer(hwnd, w, lp, || self.parts()) {
                    return answer;
                }
            }
            crate::WM_PRESS => {
                if self.zones.iter().any(|z| z.1 == w.0 as i32) {
                    self.choose(w.0 as i32);
                }
                return LRESULT(0);
            }
            WM_FRAME => {
                anim::frame_taken(hwnd);
                let step = self.motion.step(hwnd);
                if step == Step::Left {
                    self.close_now();
                    return LRESULT(0);
                }
                let rolling = self.scroll.step(crate::rules::SCROLL);
                if rolling {
                    if self.scroll.resting() {
                        self.render();
                        self.hot = self.under_pointer();
                    }
                    self.refresh();
                }
                let mut warming = false;
                for (_, level) in &mut self.warm {
                    warming |= level.step(crate::rules::FADE);
                }
                if warming {
                    self.refresh();
                }
                if !rolling && !warming && step != Step::Moving {
                    anim::no_more_frames(hwnd);
                }
                return LRESULT(0);
            }
            crate::WM_THUMBS => {
                let ready: Vec<_> = self.tray.ready.lock().unwrap().drain(..).collect();
                for (index, image) in ready {
                    if index < self.thumbs.len() {
                        self.thumbs[index] = Some(image);
                    }
                }
                self.refresh();
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                unsafe {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    _ = TrackMouseEvent(&mut track);
                }
                let far = unsafe { (p.x - self.from.x).abs() > GetSystemMetrics(SM_CXDRAG) || (p.y - self.from.y).abs() > GetSystemMetrics(SM_CYDRAG) };
                if w.0 & 1 != 0 && self.pressed >= id_of(0, 0) && part_of(self.pressed) == 0 && far {
                    let i = index_of(self.pressed) as usize;
                    let path = self.snips[i].path.clone();
                    let little = self.thumbs[i].clone();
                    self.pressed = NONE;
                    self.dragging = true; // the program it is dropped on may come to the front, which would close this
                    let taken = crate::drag::drag_out(hwnd, &path, little.as_deref());
                    self.dragging = false;
                    if taken || unsafe { GetForegroundWindow() } != hwnd {
                        post(hwnd, WM_CLOSE, 0, 0);
                    }
                    return LRESULT(0);
                }
                let id = self.zone_at(p);
                if id != self.hot {
                    self.hot = id;
                    self.refresh();
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                self.hot = NONE;
                self.refresh();
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                self.focus = NONE;
                self.pressed = self.zone_at(p);
                self.from = p;
                unsafe { SetCapture(hwnd) };
                self.refresh();
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                unsafe { _ = ReleaseCapture() };
                let id = self.pressed;
                self.pressed = NONE;
                self.refresh();
                if id != NONE && self.zone_at(p) == id {
                    self.choose(id);
                }
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                self.turned += (w.0 >> 16) as i16 as i32;
                let notches = self.turned / 120;
                if notches != 0 {
                    self.turned -= notches * 120;
                    self.scroll_to(self.first - notches);
                }
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                if (lp.0 & 0xFFFF) as u32 == HTCLIENT {
                    unsafe { SetCursor(LoadCursorW(None, if self.hot != NONE { IDC_HAND } else { IDC_ARROW }).ok()) };
                    return LRESULT(1);
                }
            }
            WM_KEYDOWN => {
                self.key_down(VIRTUAL_KEY(w.0 as u16));
                return LRESULT(0);
            }
            WM_ACTIVATE => {
                if (w.0 & 0xFFFF) as u32 == WA_INACTIVE && !self.dragging {
                    post(hwnd, WM_CLOSE, 0, 0);
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                if !self.dragging {
                    dismiss_history();
                }
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                speak::forget(hwnd);
                anim::no_more_frames(hwnd);
            }
            _ => {}
        }
        default_on(self, message, w, lp)
    }
}

// ---------------------------------------------------------------- one at a time

pub fn history() -> Option<&'static mut History> {
    HISTORY.get().as_deref_mut()
}

pub fn history_is_open() -> bool {
    HISTORY.get().as_ref().is_some_and(|h| !h.hwnd.is_invalid() && !h.motion.leaving)
}

pub fn open_history() {
    if let Some(history) = history().filter(|_| history_is_open()) {
        return app::take_foreground(history.hwnd);
    }
    close_history();
    settings().load(); // recordings may have been saved somewhere else by now
    let mut history = Box::new(History::new(screen_at(&screens(), cursor())));
    history.load(recent_snips());
    let this: *mut History = &mut *history;
    *HISTORY.get() = Some(history);
    unsafe { (*this).show() };
}

/// Gone at once.
pub fn close_history() {
    if let Some(mut history) = HISTORY.get().take() {
        if !history.hwnd.is_invalid() {
            history.close_now();
        }
        retire(history);
    }
}

/// Slides away, as when the user closes it.
pub fn dismiss_history() {
    let Some(history) = history().filter(|_| history_is_open()) else { return };
    history.tray.stop.store(true, Ordering::Relaxed);
    if history.motion.leave(history.hwnd, (0, history.px(16.0))) {
        history.close_now();
    }
}
