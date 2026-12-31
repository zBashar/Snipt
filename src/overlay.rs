//! The frozen screen the user selects and marks up on.
use crate::rules;
use crate::anim::{self, Level, Motion, Step, WM_FRAME};
use crate::backdrop::{Backdrop, mount, shrink_to};
use crate::base::*;
use crate::capture::{Canvas, GrabbableWindow, Screen, virtual_bounds};
use crate::frames::frames;
use crate::ocr::PrivateAreas;
use crate::parts::{Part, PartFinder, child_windows};
use crate::speak::{self, Kind, Part as Named};
use crate::settings::{BACKDROPS, settings};
use crate::shapes::*;
use crate::surface::*;
use crate::widget::own_window;
use crate::words::{S, fill, l};
use crate::{Command, Finish, Mode, WM_PARTS, WM_PRIVATE};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COMPOSITE_MODE_SOURCE_OVER;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::Ime::{CFS_POINT, COMPOSITIONFORM, ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

pub const SWATCHES: [Argb; 6] = [ORANGE_INK, 0xFF2F6FED, 0xFF2E9E5B, 0xFFFFD400, 0xFF0D0D0D, 0xFFFFFFFF];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Hover,
    Drag,
    Ready,
}

pub const TOOL_FIRST: i32 = 0;
pub const ACT_UNDO: i32 = 100;
pub const ACT_REDO: i32 = 101;
pub const ACT_LONG_PAGE: i32 = 102;
pub const ACT_TEXT: i32 = 103;
pub const ACT_PIN: i32 = 104;
pub const ACT_SAVE: i32 = 105;
pub const ACT_CLOSE: i32 = 106;
pub const ACT_COPY: i32 = 107;
pub const ACT_BACKDROP: i32 = 108;
pub const ACT_HIDE: i32 = 109;
pub const COLOUR_FIRST: i32 = 200;
pub const SIZE_FIRST: i32 = 300;
pub const STYLE_FIRST: i32 = 400;
pub const ROOM_FIRST: i32 = 500;
pub const ACT_SHADOW: i32 = 600;
pub const ACT_ROUNDED: i32 = 601;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grab {
    None,
    NewArea,
    MoveArea,
    Edge,
    Press,
    DrawNew,
    MoveShape,
    Handle,
}

#[derive(Clone, Copy)]
pub struct Item {
    pub r: Rect,
    pub id: i32,
    pub icon: Icon,
    pub name: S,
    pub key: &'static str,
}
const fn item(id: i32, icon: Icon, name: S, key: &'static str) -> Item {
    Item { r: rect(0, 0, 0, 0), id, icon, name, key }
}

pub type Done = Box<dyn FnOnce(Finish, Option<ImageRef>, Rect, Argb)>;

pub struct Overlay {
    pub hwnd: HWND,
    pub back: Surface,
    pub stage: Stage,
    pub tool: Tool,
    pub selection: Rect,
    pub shapes: Vec<Shape>,
    pub hint: bool,
    /// Told when a selection starts, and when it is given up again.
    pub on_waiting: Option<Box<dyn Fn(bool)>>,
    /// Puts the selection on the clipboard.
    pub on_copy: Option<Box<dyn Fn(ImageRef) -> bool>>,
    /// Is what is on screen also on the clipboard?
    pub copied: bool,
    /// 1 to 8, for whoever owns the menu.
    pub on_key: Option<Box<dyn Fn(Command)>>,
    /// Looks for e-mail addresses and phone numbers, and answers with `hide`.
    pub on_hide: Option<Box<dyn Fn(ImageRef, i32)>>,
    /// Told when another background is chosen, to remember it.
    pub on_look: Option<Box<dyn Fn(&Backdrop)>>,
    /// The background to use when there is one.
    pub look: Backdrop,
    /// Is there one?
    pub mounted: bool,
    /// The toolbar, as last laid out.
    pub items: Vec<Item>,

    mode: Mode,
    done: Option<Done>,
    shot: ImageRef,
    /// The whole desktop, in screen coordinates.
    area: Rect,
    screens: Vec<Screen>,
    windows: Vec<GrabbableWindow>,
    mouse: Point,
    hovered: Rect,
    /// The ones that are a window's rounded corners.
    hovered_corners: i32,
    corners: i32,
    finished: bool,
    flipped: bool,

    /// Marking up an earlier snip, not the screen.
    picture: bool,
    /// The selection stays inside this: the whole desktop, or that snip.
    limit: Rect,
    limit_corners: i32,
    /// Choosing the background, with the finished picture on show.
    framing: bool,
    /// That picture, at the size it is shown, and where.
    preview: Option<ImageRef>,
    shown: Rect,
    final_size: Size,
    /// A small sample of each background.
    chips: [Option<Image>; BACKDROPS as usize],
    /// A word next to the size, for a moment.
    said: String,
    /// Of the latest search for private things.
    ticket: i32,
    looking: bool,
    looking_from: Point,

    finder: Option<PartFinder>,
    asked: Vec<isize>,
    /// Every part found so far.
    known: Vec<Part>,
    /// Where artboards and pictures have been looked for.
    searched: Vec<Rect>,
    /// What is under the pointer, from the whole screen down to the smallest part.
    levels: Vec<Rect>,
    /// Chosen with the wheel, and kept until the pointer leaves it.
    held: Rect,
    held_in: i32,
    turned: i32,

    grab: Grab,
    from: Point,
    from_selection: Rect,
    edges: i32,
    from_shape: Shape,
    moved: bool,
    saved: bool,
    handle: usize,

    selected: i32,
    editing: i32,
    caret: usize,
    caret_on: bool,
    /// What the text was before, while it is being written, and what was taken back. The sign says what the last step was.
    written: Vec<(Vec<u16>, usize)>,
    unwritten: Vec<(Vec<u16>, usize)>,
    last_sign: u16,
    /// When Escape last ended the writing: a second one right after it does not throw the capture away.
    written_at: u64,
    was_empty_edit: bool,
    colour: usize,
    marker_colour: usize,
    size: usize,
    past: Vec<Vec<Shape>>,
    future: Vec<Vec<Shape>>,

    groups: Vec<Rect>,
    /// The glass under each group, for the theme it was made in.
    frosts: Vec<(Rect, bool, Option<Image>)>,
    /// Windows that stayed in front even after this one was put there: Windows' own, which nothing can cover.
    unbeaten: Vec<isize>,
    hot: i32,
    pressed: i32,
    tip: i32,
    tip_hidden: u64,
    scale: f32,
    copied_print: u64,

    // motion
    /// The outline while nothing is chosen yet glides from one thing to the next: where it is now, and its way.
    gliding: Rect,
    glide_from: Rect,
    glide: Level,
    /// The toolbar arrives rather than appears, and its buttons light up gradually.
    bar_in: Level,
    glow: Vec<Level>,
    motion: Motion,
}

fn normal(a: Point, b: Point) -> Rect {
    rect(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y))
}

fn near(a: &Rect, b: &Rect, slack: i32) -> bool {
    (a.left - b.left).abs() <= slack && (a.top - b.top).abs() <= slack && (a.right - b.right).abs() <= slack && (a.bottom - b.bottom).abs() <= slack
}

fn pixels(r: &Rect) -> i64 {
    r.w() as i64 * r.h() as i64
}

/// The next place for the caret in a text: never into the middle of a sign that Windows writes as two halves, as an emoji is,
/// and past what belongs to the sign before it (skin colours, the joiner between people of a family).
pub fn step_over(text: &[u16], from: usize, forward: bool) -> usize {
    let from = from.min(text.len());
    // Can the caret stand before this place?
    let stands = |at: usize| {
        if at == 0 || at >= text.len() {
            return true;
        }
        let (before, here) = (text[at - 1], text[at]);
        let half = (0xDC00..0xE000).contains(&here) && (0xD800..0xDC00).contains(&before);
        let skin = here == 0xD83C && text.get(at + 1).is_some_and(|c| (0xDFFB..=0xDFFF).contains(c));
        !(half || skin || here == 0xFE0F || here == 0x200D || (before == 0x200D && here >= 0x2000))
    };
    let mut at = from;
    loop {
        if if forward { at >= text.len() } else { at == 0 } {
            return at;
        }
        at = if forward { at + 1 } else { at - 1 };
        if stands(at) {
            return at;
        }
    }
}

impl Overlay {
    pub fn new(mode: Mode, done: Done) -> Overlay {
        Overlay {
            hwnd: HWND::default(),
            back: Surface::default(),
            stage: Stage::Hover,
            tool: Tool::Select,
            selection: Rect::default(),
            shapes: Vec::new(),
            hint: false,
            on_waiting: None,
            on_copy: None,
            copied: false,
            on_key: None,
            on_hide: None,
            on_look: None,
            look: Backdrop::default(),
            mounted: false,
            items: Vec::new(),
            mode,
            done: Some(done),
            shot: std::sync::Arc::new(Image::new(1, 1)),
            area: Rect::default(),
            screens: Vec::new(),
            windows: Vec::new(),
            mouse: point(0, 0),
            hovered: Rect::default(),
            hovered_corners: 0,
            corners: 0,
            finished: false,
            flipped: false,
            picture: false,
            limit: Rect::default(),
            limit_corners: 0,
            framing: false,
            preview: None,
            shown: Rect::default(),
            final_size: Size::default(),
            chips: Default::default(),
            said: String::new(),
            ticket: 0,
            looking: false,
            looking_from: point(0, 0),
            finder: None,
            asked: Vec::new(),
            known: Vec::new(),
            searched: Vec::new(),
            levels: Vec::new(),
            held: Rect::default(),
            held_in: -1,
            turned: 0,
            grab: Grab::None,
            from: point(0, 0),
            from_selection: Rect::default(),
            edges: 0,
            from_shape: Shape::default(),
            moved: false,
            saved: false,
            handle: 0,
            selected: -1,
            editing: -1,
            caret: 0,
            caret_on: true,
            written: Vec::new(),
            unwritten: Vec::new(),
            last_sign: 0,
            written_at: 0,
            was_empty_edit: false,
            colour: 0,
            marker_colour: 3,
            size: 1,
            past: Vec::new(),
            future: Vec::new(),
            groups: Vec::new(),
            frosts: Vec::new(),
            unbeaten: Vec::new(),
            hot: -1,
            pressed: -1,
            tip: -1,
            tip_hidden: 0,
            scale: 1.0,
            copied_print: 0,
            gliding: Rect::default(),
            glide_from: Rect::default(),
            glide: Level::at(1.0),
            bar_in: Level::at(1.0),
            glow: Vec::new(),
            motion: Motion::default(),
        }
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    // ---------------------------------------------------------------- opening

    pub fn load(&mut self, image: ImageRef, all_screens: &[Screen], all_windows: &[GrabbableWindow], cursor: Point) {
        self.area = virtual_bounds(all_screens);
        self.screens = all_screens.to_vec();
        self.windows = all_windows.to_vec();
        let area = self.area;
        for s in &mut self.screens {
            s.bounds = s.bounds.shift(-area.left, -area.top);
            s.work = s.work.shift(-area.left, -area.top);
        }
        for g in &mut self.windows {
            g.bounds = g.bounds.shift(-area.left, -area.top).clip(&bx(0, 0, image.w, image.h));
        }
        self.back.create(image.w, image.h);
        self.limit = bx(0, 0, image.w, image.h);
        self.shot = image;
        self.frosts.clear();
        let s = settings();
        self.look = Backdrop { style: s.backdrop, room: s.backdrop_room, shadow: s.backdrop_shadow, round: s.backdrop_round };
        self.mouse = point(cursor.x - area.left, cursor.y - area.top);
        self.ask(self.mouse);
        self.hover_at(self.mouse);
    }

    /// An earlier snip, back to be marked up.
    pub fn load_picture(&mut self, behind: ImageRef, all_screens: &[Screen], place: Rect, its_corners: i32, cursor: Point) {
        self.load(behind, all_screens, &[], cursor);
        self.picture = true;
        self.limit = place.shift(-self.area.left, -self.area.top);
        self.selection = self.limit;
        self.corners = its_corners;
        self.limit_corners = its_corners;
        self.stage = Stage::Ready;
        self.copied_print = self.fingerprint(); // it is in the history already; only a change is worth copying
        self.layout_bar();
    }

    pub fn show(&mut self) {
        open_window(self as *mut Overlay, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, WS_POPUP, self.area, "Snipt capture");
        self.motion.stay(self.hwnd, self.area); // opened by a key many times a day: there at once, no way in
        cloak(self.hwnd);
        unsafe {
            _ = ShowWindow(self.hwnd, SW_SHOWNA);
            _ = UpdateWindow(self.hwnd);
        }
        uncloak(self.hwnd);
        crate::app::take_foreground(self.hwnd);
        timer(self.hwnd, 5, 200); // see stay_in_front
        if self.picture {
            return;
        }
        self.finder = Some(PartFinder::new(self.hwnd));
        self.ask(self.mouse);
    }

    /// A bar that keeps itself above everything, like a taskbar of another make, can come back on top of the capture
    /// screen: then the pointer lands on the bar and nothing under it can be selected. So every now and then this looks
    /// whether another program's window lies in front, and steps in front of it again. Snipt's own menu and notes are
    /// put back above. What stays in front all the same is left alone from then on: Start, search and their like live
    /// on a level of their own.
    pub fn stay_in_front(&mut self) {
        if self.hwnd.is_invalid() || self.finished || !unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
            return;
        }
        let above = |unbeaten: &[isize]| {
            let (mut theirs, mut ours) = (Vec::new(), Vec::new());
            let mut next = unsafe { GetWindow(self.hwnd, GW_HWNDPREV) };
            let mut steps = 0;
            while let Ok(window) = next {
                steps += 1;
                if window.is_invalid() || steps > 500 {
                    break;
                }
                next = unsafe { GetWindow(window, GW_HWNDPREV) };
                if !unsafe { IsWindowVisible(window) }.as_bool() {
                    continue;
                }
                // Only what was already on screen when the capture began is stepped in front of: it is in the picture,
                // and selecting it there is the point. What opens later, such as the box of an input method, stays.
                if !self.windows.iter().any(|w| w.hwnd == window) {
                    if own_window(window) {
                        ours.push(window);
                    }
                    continue;
                }
                let style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
                let r = window_rect(window);
                if style & WS_EX_TRANSPARENT.0 != 0 || r.clip(&self.area).pixels() < 64 || unbeaten.contains(&(window.0 as isize)) {
                    continue; // lets clicks through, or covers nothing, or cannot be covered
                }
                let mut cloaked = 0i32;
                unsafe { _ = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(window, windows::Win32::Graphics::Dwm::DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4) };
                if cloaked == 0 {
                    theirs.push(window);
                }
            }
            (theirs, ours)
        };
        let (theirs, ours) = above(&self.unbeaten);
        if theirs.is_empty() {
            return;
        }
        unsafe {
            _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            // nearest first in the list, so the last one raised here is the one that was in front of all
            for own in &ours {
                _ = SetWindowPos(*own, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        let (still, _) = above(&self.unbeaten);
        self.unbeaten.extend(still.iter().map(|w| w.0 as isize));
    }

    fn screen_of(&self, p: Point) -> &Screen {
        let mut best = &self.screens[0];
        let mut nearest = i32::MAX;
        for s in &self.screens {
            let dx = (s.bounds.left - p.x).max(0).max(p.x - s.bounds.right + 1);
            let dy = (s.bounds.top - p.y).max(0).max(p.y - s.bounds.bottom + 1);
            if dx + dy < nearest {
                nearest = dx + dy;
                best = s;
            }
        }
        best
    }

    fn window_at(&self, p: Point) -> i32 {
        self.windows.iter().position(|g| g.bounds.has(p)).map_or(-1, |i| i as i32)
    }

    fn ask(&mut self, p: Point) {
        let at = self.window_at(p);
        if at < 0 || self.windows[at as usize].hwnd.is_invalid() || self.mode == Mode::PickColour {
            return;
        }
        let g = self.windows[at as usize];
        let window = g.hwnd.0 as isize;
        if !self.asked.contains(&window) {
            self.asked.push(window);
            self.learn(child_windows(g.hwnd), point(self.area.left, self.area.top));
        }
        self.look_for_frames(p);
        if let Some(finder) = &self.finder {
            finder.look(g.hwnd, g.bounds.shift(self.area.left, self.area.top), point(p.x + self.area.left, p.y + self.area.top));
        }
    }

    /// Design programs keep their canvas in a panel, and video programs their preview. Looks inside the one under the pointer, once.
    fn look_for_frames(&mut self, p: Point) -> bool {
        let at = self.window_at(p);
        if at < 0 || self.windows[at as usize].canvas == Canvas::None {
            return false;
        }
        let g = self.windows[at as usize];
        let window = g.hwnd.0 as isize;
        let video = g.canvas == Canvas::Preview;
        let mut pane = g.bounds;
        let mut panels = false;
        for part in &self.known {
            if part.window != window || !part.panel || part.r.w() < self.px(200.0) || part.r.h() < self.px(150.0) {
                continue;
            }
            panels = true;
            if part.r.has(p) && pixels(&part.r) < pixels(&pane) {
                pane = part.r;
            }
        }
        let whole = g.bounds;
        if panels {
            // Some programs take a moment to say what their panels are. What was found without knowing them was a guess.
            if let Some(early) = self.searched.iter().position(|r| *r == whole) {
                self.searched.remove(early);
                for part in &mut self.known {
                    if part.window == window && part.panel {
                        part.frame = false;
                    }
                }
                self.known.retain(|part| !(part.window == window && part.frame));
            }
            if pane == whole {
                return false; // between the panels
            }
        }
        if if video { pixels(&pane) * 25 < pixels(&g.bounds) } else { pane.w() * 3 < g.bounds.w() } {
            return false; // a panel at the side, with swatches or thumbnails
        }
        if self.searched.contains(&pane) {
            return false;
        }
        self.searched.push(pane);
        let mut found = Vec::new();
        for r in frames(&self.shot, pane) {
            // not the clips on a timeline
            if !video || (pixels(&r) * 8 >= pixels(&pane) && r.w() <= 3 * r.h() && r.h() <= 3 * r.w()) {
                found.push(Part { window, r, panel: false, scrolls: false, frame: true });
            }
        }
        self.learn(found, point(0, 0))
    }

    /// What a window turned out to be made of. True if any of it is news.
    pub fn learn(&mut self, parts: Vec<Part>, origin: Point) -> bool {
        let mut news = false;
        for mut part in parts {
            part.r = part.r.shift(-origin.x, -origin.y);
            for g in &self.windows {
                if g.hwnd.0 as isize == part.window {
                    part.r = part.r.clip(&g.bounds);
                }
            }
            if part.r.empty() {
                continue;
            }
            let Some(same) = self.known.iter_mut().find(|k| k.window == part.window && k.r == part.r) else {
                self.known.push(part);
                news = true;
                continue;
            };
            news |= (part.panel && !same.panel) || (part.scrolls && !same.scrolls) || (part.frame && !same.frame);
            same.panel |= part.panel;
            same.scrolls |= part.scrolls;
            same.frame |= part.frame;
        }
        news
    }

    /// What a click would take.
    pub fn pointed(&self) -> Rect {
        self.hovered
    }

    /// Nothing chosen yet.
    pub fn waiting(&self) -> bool {
        self.stage == Stage::Hover && self.grab == Grab::None && !self.finished
    }

    /// Points at the panel under the pointer, or at the whole window when that is its title bar. The wheel reaches everything else.
    fn hover_at(&mut self, p: Point) {
        self.find_hovered(p);
        // The outline travels to what is pointed at now
        if self.hovered == self.gliding || self.gliding.empty() || self.hovered.empty() || self.picture || !anim::sliding() || self.hwnd.is_invalid() {
            self.gliding = self.hovered;
            self.glide.jump(1.0);
        } else {
            self.glide_from = self.gliding;
            self.glide.jump(0.0);
            self.glide.set(1.0);
            anim::want_frames(self.hwnd);
        }
    }

    fn find_hovered(&mut self, p: Point) {
        self.scale = self.screen_of(p).scale;
        self.hovered = Rect::default();
        self.hovered_corners = 0;
        self.levels.clear();
        if self.picture {
            self.hovered = self.limit;
            self.hovered_corners = self.limit_corners;
            return;
        }
        if self.mode == Mode::PickColour {
            return;
        }
        self.levels.push(self.screen_of(p).bounds);
        let at = self.window_at(p);
        let mut best = self.levels[0];
        if at >= 0 {
            let g = self.windows[at as usize];
            let title_bar = p.y < g.bounds.top + g.caption;
            best = g.bounds;
            self.levels.push(best);
            let mut here: Vec<Part> = self.known.iter().filter(|part| !g.hwnd.is_invalid() && part.window == g.hwnd.0 as isize && part.r.has(p)).copied().collect();
            here.sort_by_key(|part| -pixels(&part.r));
            let mut framed = false; // the artboard rather than a picture on it
            for part in &here {
                let last = *self.levels.last().unwrap();
                if !near(&part.r, &last, if self.levels.len() == 2 { self.px(8.0) } else { 3 }) {
                    self.levels.push(part.r); // else it is the same thing again
                }
                if title_bar {
                    continue;
                }
                let last = *self.levels.last().unwrap();
                // Web pages do not say what is a panel. A column from top to bottom along one side is one.
                let side = part.r.h() * 10 >= best.h() * 9 && part.r.w() >= self.px(160.0) && ((part.r.left - best.left).abs() <= 3 || (part.r.right - best.right).abs() <= 3);
                if part.frame && !part.panel && self.mode != Mode::LongPage {
                    if !framed {
                        best = last;
                    }
                    framed = true;
                    continue;
                }
                framed = framed && !part.panel;
                if if self.mode == Mode::LongPage { part.scrolls } else { side || (part.panel && part.r.w() >= self.px(120.0) && part.r.h() >= self.px(40.0)) } {
                    best = last;
                }
            }
        }
        if self.held_in != at || !self.held.has(p) {
            self.held = Rect::default();
        }
        self.hovered = if self.held.empty() { best } else { self.held };
        if at < 0 || !self.windows[at as usize].rounded {
            return;
        }
        let w = self.windows[at as usize].bounds;
        let meets = |a: i32, b: i32| (a - b).abs() <= 2; // some windows have a line around them
        let h = self.hovered;
        let (left, right, top, bottom) = (meets(h.left, w.left), meets(h.right, w.right), meets(h.top, w.top), meets(h.bottom, w.bottom));
        self.hovered_corners = (if left && top { TOP_LEFT } else { 0 }) | (if right && top { TOP_RIGHT } else { 0 }) | (if left && bottom { BOTTOM_LEFT } else { 0 }) | (if right && bottom { BOTTOM_RIGHT } else { 0 });
    }

    // ---------------------------------------------------------------- repainting only what changed

    fn dirty_area(&self, r: Rect) {
        dirty(self.hwnd, Some(r));
    }

    /// Brighter than the rest: fully once it is selected.
    fn lit(&self) -> Rect {
        if self.framing {
            Rect::default()
        } else if self.stage == Stage::Hover {
            self.gliding
        } else {
            self.selection
        }
    }

    /// Outlined, with its size.
    fn framed(&self) -> Rect {
        if self.framing { self.shown } else { self.lit() }
    }

    fn change(&mut self, change: impl FnOnce(&mut Overlay)) {
        let before = self.lit();
        let waited = self.stage == Stage::Hover;
        let had_bar = !self.items.is_empty();
        self.touch();
        change(self);
        self.layout_bar();
        if !had_bar && !self.items.is_empty() && anim::moving() && !self.hwnd.is_invalid() {
            self.bar_in.jump(0.0);
            self.bar_in.set(1.0);
            anim::want_frames(self.hwnd);
        }
        self.glow.resize(self.items.len(), Level::at(0.0));
        for (i, glow) in self.glow.iter_mut().enumerate() {
            glow.set(if i as i32 == self.hot { 1.0 } else { 0.0 });
            if !glow.resting() && !self.hwnd.is_invalid() {
                anim::want_frames(self.hwnd);
            } else if !glow.resting() {
                glow.jump(glow.goal);
            }
        }
        self.touch();
        let after = self.lit();
        if waited != (self.stage == Stage::Hover) {
            if let Some(tell) = &self.on_waiting {
                tell(!waited);
            }
        }
        if self.stage == Stage::Ready && self.fingerprint() != self.copied_print {
            if self.copied {
                self.dirty_area(self.badge_box());
                self.copied = false;
            }
            timer(self.hwnd, 3, if self.copied_print != 0 { 300 } else { 20 }); // at once the first time, then whenever a change has settled
        }
        if !self.hwnd.is_invalid() && before != after {
            unsafe {
                let a = CreateRectRgnIndirect(&before.win());
                let b = CreateRectRgnIndirect(&after.win());
                CombineRgn(Some(a), Some(a), Some(b), RGN_XOR);
                _ = InvalidateRgn(self.hwnd, Some(a), false);
                _ = DeleteObject(a.into());
                _ = DeleteObject(b.into());
            }
        }
    }

    fn touch(&self) {
        if self.hwnd.is_invalid() {
            return;
        }
        let lit = self.framed();
        let (out, inside) = (self.px(16.0), self.px(8.0));
        if !lit.empty() {
            let outer = lit.grow(out);
            self.dirty_area(rect(outer.left, outer.top, outer.right, lit.top + inside));
            self.dirty_area(rect(outer.left, lit.bottom - inside, outer.right, outer.bottom));
            self.dirty_area(rect(outer.left, outer.top, lit.left + inside, outer.bottom));
            self.dirty_area(rect(lit.right - inside, outer.top, outer.right, outer.bottom));
            self.dirty_area(self.badge_box());
        }
        if self.stage == Stage::Hover {
            self.dirty_area(bx(0, self.mouse.y, self.back.w, 1));
            self.dirty_area(bx(self.mouse.x, 0, 1, self.back.h));
        }
        if self.loupe_shown() {
            self.dirty_area(self.loupe_box());
        }
        if self.hint {
            self.dirty_area(self.hint_box());
        }
        for g in &self.groups {
            self.dirty_area(*g); // it grows inside its own place, so nothing more needs redrawing
        }
        if self.tip >= 0 && (self.tip as usize) < self.items.len() {
            self.dirty_area(self.tip_box());
        }
        if self.selected >= 0 {
            self.dirty_area(shape_bounds(&self.shapes[self.selected as usize]).grow(self.px(8.0)));
        }
        if self.editing >= 0 {
            self.dirty_area(shape_bounds(&self.shapes[self.editing as usize]).grow(self.px(4.0)));
        }
        if self.grab == Grab::DrawNew {
            if let Some(last) = self.shapes.last() {
                self.dirty_area(shape_bounds(last).grow(self.px(4.0)));
            }
        }
    }

    // ---------------------------------------------------------------- pointer

    fn item_at(&self, p: Point) -> i32 {
        self.items.iter().position(|i| i.r.has(p)).map_or(-1, |i| i as i32)
    }

    fn edges_at(&self, p: Point) -> i32 {
        let reach = self.px(7.0);
        let s = self.selection;
        if self.stage != Stage::Ready || self.framing || !s.grow(reach).has(p) {
            return 0;
        }
        let mut e = 0;
        if (p.x - s.left).abs() <= reach {
            e |= 1;
        } else if (p.x - s.right).abs() <= reach {
            e |= 4;
        }
        if (p.y - s.top).abs() <= reach {
            e |= 2;
        } else if (p.y - s.bottom).abs() <= reach {
            e |= 8;
        }
        e
    }

    pub fn down(&mut self, p: Point) {
        let item = self.item_at(p);
        if item >= 0 {
            return self.change(|o| {
                o.grab = Grab::Press;
                o.pressed = item;
            });
        }
        if self.editing >= 0 {
            // a click elsewhere finishes the text and does nothing more
            return self.change(|o| o.end_text());
        }
        if self.framing {
            return; // the finished picture is only to look at
        }
        self.from = p;
        self.moved = false;
        self.saved = false;
        if self.stage == Stage::Hover {
            self.grab = Grab::NewArea;
            self.from = self.edged(p);
            return;
        }
        let e = self.edges_at(p);
        if e != 0 {
            return self.change(|o| {
                o.grab = Grab::Edge;
                o.edges = e;
                o.from_selection = o.selection;
                o.mouse = p;
            });
        }
        let at = pt(p.x as f32, p.y as f32);
        if self.tool == Tool::Select {
            if self.selected >= 0 {
                let handles = shape_handles(&self.shapes[self.selected as usize]);
                for (i, h) in handles.iter().enumerate() {
                    if (h.x - at.x).abs() <= self.px(8.0) as f32 && (h.y - at.y).abs() <= self.px(8.0) as f32 {
                        self.grab = Grab::Handle;
                        self.handle = i;
                        self.from_shape = self.shapes[self.selected as usize].clone();
                        return;
                    }
                }
            }
            for i in (0..self.shapes.len()).rev() {
                if shape_hit(&self.shapes[i], at, 5.0 * self.scale) {
                    self.change(|o| o.selected = i as i32);
                    self.grab = Grab::MoveShape;
                    self.from_shape = self.shapes[i].clone();
                    return;
                }
            }
            self.change(|o| o.selected = -1);
            if self.selection.has(p) {
                self.grab = Grab::MoveArea;
                self.from_selection = self.selection;
            } else if self.shapes.is_empty() && self.limit.has(p) {
                self.from = self.edged(p);
                self.grab = Grab::NewArea; // drawing is never thrown away by a stray click
            }
            return;
        }
        if !self.selection.has(p) {
            return;
        }
        if self.tool == Tool::Text {
            for i in (0..self.shapes.len()).rev() {
                if self.shapes[i].kind == Tool::Text && shape_hit(&self.shapes[i], at, 0.0) {
                    return self.change(|o| o.edit_text(i as i32));
                }
            }
            return self.change(|o| o.start_text(p));
        }
        self.checkpoint();
        self.change(|o| {
            let mut s = Shape { kind: o.tool, colour: SWATCHES[o.colour_index()], size: o.size_of(o.tool), ..Default::default() };
            s.points.push(at);
            if o.tool == Tool::Number {
                s.number = 1;
                for other in &o.shapes {
                    if other.kind == Tool::Number {
                        s.number = s.number.max(other.number + 1);
                    }
                }
            } else {
                s.points.push(at);
            }
            if o.tool == Tool::Blur {
                s.number = unsafe { GetTickCount() } as i32;
            }
            o.shapes.push(s);
            o.grab = Grab::DrawNew;
        });
    }

    /// The pointer stops one short of the end of a screen, so on its last row or column it means the very edge.
    fn edged(&self, p: Point) -> Point {
        let screen = self.screens.iter().find(|s| s.bounds.has(p)).map_or(self.limit, |s| s.bounds);
        point(if p.x == screen.right - 1 { screen.right } else { p.x }, if p.y == screen.bottom - 1 { screen.bottom } else { p.y })
    }

    pub fn drag(&mut self, mut p: Point, shift: bool) {
        let all = bx(0, 0, self.shot.w, self.shot.h);
        p.x = p.x.clamp(all.left, all.right);
        p.y = p.y.clamp(all.top, all.bottom);
        if (p.x - self.from.x).abs() > 3 || (p.y - self.from.y).abs() > 3 {
            self.moved = true;
        }
        let edge = self.edged(p);
        let mut at = pt(edge.x as f32, edge.y as f32);

        match self.grab {
            Grab::None | Grab::Press => {
                if self.stage == Stage::Hover {
                    self.ask(p);
                    return self.change(|o| {
                        o.mouse = p;
                        o.hover_at(p);
                    });
                }
                let item = if self.stage == Stage::Ready { self.item_at(p) } else { -1 };
                self.mouse = p;
                if item == self.hot {
                    return;
                }
                let instant = self.tip >= 0 || ticks() - self.tip_hidden < 300; // moving along the bar shows each name at once
                self.change(|o| {
                    if o.tip >= 0 {
                        o.tip_hidden = ticks();
                    }
                    o.hot = item;
                    o.tip = if instant && item >= 0 { item } else { -1 };
                });
                if item >= 0 && !instant {
                    timer(self.hwnd, 1, 400);
                }
            }
            Grab::NewArea => {
                if !self.moved {
                    return;
                }
                self.change(|o| {
                    o.stage = Stage::Drag;
                    if !o.hwnd.is_invalid() && key_down(VK_SPACE) {
                        // holding Space slides the whole area
                        o.from.x += p.x - o.mouse.x;
                        o.from.y += p.y - o.mouse.y;
                    }
                    let mut to = edge;
                    if shift {
                        let side = (p.x - o.from.x).abs().max((p.y - o.from.y).abs());
                        to = point(o.from.x + if p.x < o.from.x { -side } else { side }, o.from.y + if p.y < o.from.y { -side } else { side });
                    }
                    o.mouse = p;
                    o.selection = normal(o.from, to).clip(&o.limit);
                    o.corners = 0;
                });
            }
            Grab::MoveArea => {
                if !self.moved {
                    return;
                }
                self.change(|o| {
                    // a selection larger than its limit has nowhere to go, and must not be asked to
                    let (lx, hx) = (o.limit.left - o.from_selection.left, o.limit.right - o.from_selection.right);
                    let (ly, hy) = (o.limit.top - o.from_selection.top, o.limit.bottom - o.from_selection.bottom);
                    let dx = (p.x - o.from.x).clamp(lx.min(hx), hx);
                    let dy = (p.y - o.from.y).clamp(ly.min(hy), hy);
                    o.selection = o.from_selection.shift(dx, dy);
                    o.corners = 0;
                    o.mouse = p;
                });
            }
            Grab::Edge => self.change(|o| {
                let mut r = o.from_selection;
                let (dx, dy) = (p.x - o.from.x, p.y - o.from.y);
                if o.edges & 1 != 0 {
                    r.left += dx;
                }
                if o.edges & 4 != 0 {
                    r.right += dx;
                }
                if o.edges & 2 != 0 {
                    r.top += dy;
                }
                if o.edges & 8 != 0 {
                    r.bottom += dy;
                }
                // pulled to the end of the screen it ends there, wherever on the line it was taken
                if edge.x != p.x && o.edges & 5 != 0 {
                    if o.edges & 1 != 0 { r.left = edge.x } else { r.right = edge.x }
                }
                if edge.y != p.y && o.edges & 10 != 0 {
                    if o.edges & 2 != 0 { r.top = edge.y } else { r.bottom = edge.y }
                }
                r = normal(point(r.left, r.top), point(r.right, r.bottom)).clip(&o.limit);
                if r.w() > 0 && r.h() > 0 {
                    o.selection = r;
                }
                o.corners = 0;
                o.mouse = p;
            }),
            Grab::DrawNew => self.change(|o| {
                let Some(s) = o.shapes.last_mut() else { return };
                if s.kind == Tool::Number {
                    s.points[0] = at;
                } else if s.kind == Tool::Pen || s.kind == Tool::Highlighter {
                    if s.kind == Tool::Highlighter && shift {
                        s.points.truncate(1);
                        at.y = s.points[0].y;
                    }
                    let last = *s.points.last().unwrap();
                    if (last.x - at.x).abs() + (last.y - at.y).abs() >= 2.0 {
                        s.points.push(at);
                    }
                } else {
                    let a = s.points[0];
                    if shift && (s.kind == Tool::Arrow || s.kind == Tool::Line) {
                        // snap to 45 degrees
                        let angle = ((at.y - a.y).atan2(at.x - a.x) / 0.785398).round() * 0.785398;
                        let length = (at.x - a.x).hypot(at.y - a.y);
                        at = pt(a.x + angle.cos() * length, a.y + angle.sin() * length);
                    } else if shift {
                        let side = (at.x - a.x).abs().max((at.y - a.y).abs());
                        at = pt(a.x + if at.x < a.x { -side } else { side }, a.y + if at.y < a.y { -side } else { side });
                    }
                    if s.points.len() > 1 {
                        s.points[1] = at;
                    }
                }
            }),
            Grab::MoveShape | Grab::Handle => {
                if self.selected < 0 || self.selected as usize >= self.shapes.len() {
                    self.grab = Grab::None; // deleted with a key while it was being dragged
                    return;
                }
                if !self.moved {
                    return;
                }
                if !self.saved {
                    self.checkpoint();
                    self.saved = true;
                }
                self.change(|o| {
                    let mut s = o.from_shape.clone();
                    if o.grab == Grab::Handle {
                        move_handle(&mut s, o.handle, at);
                    } else {
                        for q in &mut s.points {
                            q.x += (p.x - o.from.x) as f32;
                            q.y += (p.y - o.from.y) as f32;
                        }
                    }
                    o.shapes[o.selected as usize] = s;
                });
            }
        }
    }

    pub fn up(&mut self, p: Point, ctrl: bool) {
        let was = self.grab;
        self.grab = Grab::None;
        if was == Grab::Press {
            let item = self.pressed;
            self.change(|o| o.pressed = -1);
            if item >= 0 && self.item_at(p) == item {
                self.choose(self.items[item as usize].id);
            }
            return;
        }
        if self.mode == Mode::PickColour && was == Grab::NewArea {
            self.mouse = p;
            return self.complete(Finish::Colour);
        }
        if was == Grab::NewArea {
            if !self.moved || self.selection.w() < 2 || self.selection.h() < 2 {
                // a click takes the window under the pointer
                if self.stage == Stage::Ready {
                    return;
                }
                self.mouse = p;
                self.take_hovered();
            }
            return self.was_selected(ctrl);
        }
        if was == Grab::DrawNew {
            let Some(s) = self.shapes.last() else { return };
            let mut extent = Rect::default();
            if s.points.len() > 1 {
                let (a, b) = (s.points[0], *s.points.last().unwrap());
                extent = normal(point(a.x as i32, a.y as i32), point(b.x as i32, b.y as i32));
            }
            let too_small = s.kind != Tool::Number && s.points.len() <= 2 && extent.w() < 3 && extent.h() < 3;
            return self.change(|o| {
                if too_small {
                    o.shapes.pop();
                    o.past.pop();
                }
            });
        }
        if was == Grab::Edge || was == Grab::MoveArea {
            self.change(|_| {});
        }
    }

    /// Changes when the picture that would be copied does.
    fn fingerprint(&self) -> u64 {
        let mut hash = 1469598103934665603u64;
        let mut add = |v: u64| hash = (hash ^ v).wrapping_mul(1099511628211);
        let s = self.selection;
        for v in [s.left, s.top, s.right, s.bottom] {
            add(v as i64 as u64);
        }
        if self.mounted {
            for v in [self.look.style, self.look.room, self.look.shadow as i32, self.look.round as i32] {
                add((v as i64 as u64).wrapping_add(7));
            }
        }
        for s in &self.shapes {
            add(s.kind as u64);
            add(s.colour as u64);
            add(s.number as i64 as u64);
            add(s.size.to_bits() as u64);
            for p in &s.points {
                add(p.x.to_bits() as u64);
                add(p.y.to_bits() as u64);
            }
            for &c in &s.text {
                add(c as u64);
            }
        }
        hash
    }

    /// What would be copied now.
    pub fn result(&self) -> Option<ImageRef> {
        let zoom = self.screen_of(point(self.selection.left, self.selection.top)).scale; // not the toolbar's, which shrinks to fit
        let image = flatten(&self.shot, self.selection, &self.shapes, if self.corners != 0 { 8.0 * zoom } else { 0.0 }, self.corners)?;
        if !self.mounted {
            return Some(std::sync::Arc::new(image));
        }
        let plain = if self.look.style == BACKDROPS && !self.shapes.is_empty() { crop(&self.shot, self.selection) } else { None };
        mount(&image, &self.look, zoom, plain.as_ref()).map(std::sync::Arc::new)
    }

    /// Whatever is selected is on the clipboard without anyone asking. Markup and resizing update it, a moment after they stop.
    pub fn autocopy(&mut self) {
        stop_timer(self.hwnd, 3);
        if self.stage != Stage::Ready || self.finished || self.on_copy.is_none() || self.copied {
            return;
        }
        if self.grab != Grab::None || self.editing >= 0 {
            return timer(self.hwnd, 3, 300); // still busy
        }
        let print = self.fingerprint();
        let Some(image) = self.result() else { return };
        if !self.on_copy.as_ref().is_some_and(|copy| copy(image)) {
            return;
        }
        self.copied_print = print;
        self.change(|o| o.copied = true);
    }

    fn take_hovered(&mut self) {
        self.change(|o| {
            if !o.hovered.has(o.mouse) {
                o.hover_at(o.mouse);
            }
            o.selection = o.hovered;
            o.corners = o.hovered_corners;
            o.stage = Stage::Drag;
        });
    }

    pub fn set_mode(&mut self, next: Mode) {
        self.change(|o| {
            o.mode = next;
            o.hint = true;
            o.held = Rect::default();
            o.ask(o.mouse);
            o.hover_at(o.mouse);
        });
        dirty(self.hwnd, None); // picking a colour lifts the dimming everywhere
    }

    /// All of the screen the pointer is on.
    pub fn take_screen(&mut self) {
        if self.mode == Mode::PickColour {
            self.mode = Mode::Area;
        }
        self.change(|o| {
            // of a snip being marked up, "everything" is the snip
            o.selection = if o.picture { o.limit } else { o.screen_of(o.mouse).bounds };
            o.corners = if o.picture { o.limit_corners } else { 0 };
            o.stage = Stage::Drag;
        });
        self.was_selected(false);
    }

    fn was_selected(&mut self, ctrl: bool) {
        match self.mode {
            Mode::CopyText => return self.complete(Finish::Text),
            Mode::LongPage => return self.complete(Finish::LongPage),
            Mode::Video => return self.complete(Finish::Video),
            _ => {}
        }
        if self.picture {
            return self.change(|o| o.stage = Stage::Ready);
        }
        if settings().copy_right_away != (ctrl || self.flipped) {
            return self.complete(Finish::Copy); // Ctrl does the opposite of the setting
        }
        self.change(|o| {
            o.stage = Stage::Ready;
            o.hint = false;
        });
    }

    /// Ctrl: show the tools after selecting, or don't, whichever is not the setting. A tap is enough, before or during the
    /// drag, so nobody has to hold a key and the mouse button at the same time.
    pub fn flip_tools(&mut self) {
        if self.stage != Stage::Ready && self.mode == Mode::Area {
            self.change(|o| o.flipped = !o.flipped);
        }
    }

    fn badge_word(&self) -> String {
        if self.stage == Stage::Ready {
            return if self.looking { l(S::LookingForPrivate).to_string() } else if !self.said.is_empty() { self.said.clone() } else if self.copied { l(S::Copied).to_string() } else { String::new() };
        }
        if self.flipped && self.mode == Mode::Area { l(if settings().copy_right_away { S::WithTools } else { S::CopyNow }).to_string() } else { String::new() }
    }

    pub fn double_click(&mut self, p: Point) {
        if self.stage != Stage::Ready || self.item_at(p) >= 0 {
            return self.down(p);
        }
        if self.tool == Tool::Select || self.tool == Tool::Text {
            for i in (0..self.shapes.len()).rev() {
                if self.shapes[i].kind == Tool::Text && shape_hit(&self.shapes[i], pt(p.x as f32, p.y as f32), 0.0) {
                    return self.change(|o| o.edit_text(i as i32));
                }
            }
        }
        if self.tool == Tool::Select && self.framed().has(p) {
            self.complete(Finish::Copy);
        } else {
            self.down(p);
        }
    }

    pub fn right_click(&mut self) {
        if self.grab != Grab::None {
            return;
        }
        if self.editing >= 0 {
            return self.change(|o| o.end_text());
        }
        if self.stage == Stage::Hover {
            return self.complete(Finish::Cancel);
        }
        if self.framing {
            return self.toggle_backdrop();
        }
        if self.tool != Tool::Select {
            return self.pick_tool(Tool::Select);
        }
        if self.shapes.is_empty() && self.picture {
            return self.complete(Finish::Cancel);
        }
        if self.shapes.is_empty() {
            self.change(|o| {
                o.stage = Stage::Hover;
                o.selected = -1;
                o.hot = -1;
                o.tip = -1;
                o.gliding = o.selection; // the outline opens up again from what was selected
                o.hover_at(o.mouse);
            });
        }
    }

    pub fn wheel(&mut self, notches: i32) {
        if self.framing {
            return self.set_look(|o| o.look.room = (o.look.room + if notches > 0 { 1 } else { -1 }).clamp(0, 2));
        }
        if self.stage == Stage::Ready && self.options_shown() {
            self.set_size((self.size as i32 + if notches > 0 { 1 } else { -1 }).clamp(0, 2) as usize);
        }
        if !self.waiting() || self.levels.len() < 2 {
            return;
        }
        let mut at = 0i32;
        for (i, level) in self.levels.iter().enumerate() {
            if near(level, &self.hovered, 3) {
                at = i as i32;
            }
        }
        at = (at - notches).clamp(0, self.levels.len() as i32 - 1); // up for bigger
        self.change(|o| {
            o.held = o.levels[at as usize];
            o.held_in = o.window_at(o.mouse);
            o.hover_at(o.mouse);
        });
    }

    // ---------------------------------------------------------------- keyboard

    pub fn key_down(&mut self, vk: u32, ctrl: bool, shift: bool) -> bool {
        const ESCAPE: u32 = VK_ESCAPE.0 as u32;
        const LEFT: u32 = VK_LEFT.0 as u32;
        const RIGHT: u32 = VK_RIGHT.0 as u32;
        const UP: u32 = VK_UP.0 as u32;
        const DOWN: u32 = VK_DOWN.0 as u32;
        const RETURN: u32 = VK_RETURN.0 as u32;
        const DELETE: u32 = VK_DELETE.0 as u32;
        let letter = |c: char| c as u32;
        if self.editing >= 0 {
            let e = self.editing as usize;
            let length = self.shapes[e].text.len();
            let back = ctrl && !shift && vk == letter('Z');
            let again = ctrl && (vk == letter('Y') || (shift && vk == letter('Z')));
            let command = ctrl && (vk == letter('C') || vk == letter('S') || vk == letter('P'));
            if vk == ESCAPE || command {
                self.change(|o| o.end_text());
                self.written_at = ticks();
            } else if vk == LEFT || vk == RIGHT {
                let forward = (vk == RIGHT) != reads_right_to_left_wide(&self.shapes[e].text);
                self.change(|o| {
                    o.caret = step_over(&o.shapes[e].text, o.caret, forward);
                    o.caret_on = true;
                    o.last_sign = 0;
                });
            } else if vk == VK_HOME.0 as u32 || vk == VK_END.0 as u32 || vk == UP || vk == DOWN {
                let end = vk == VK_END.0 as u32;
                let lines = (vk == DOWN) as i32 - (vk == UP) as i32;
                self.change(|o| {
                    o.caret = if ctrl && lines == 0 { if end { length } else { 0 } } else { caret_to(&o.shapes[e], o.caret, lines, end) };
                    o.caret_on = true;
                    o.last_sign = 0;
                });
            } else if back || again {
                let from = if back { self.written.pop() } else { self.unwritten.pop() };
                if let Some((text, caret)) = from {
                    self.change(|o| {
                        let was = (std::mem::replace(&mut o.shapes[e].text, text), o.caret);
                        if back { o.unwritten.push(was) } else { o.written.push(was) }
                        o.caret = caret;
                        o.caret_on = true;
                        o.last_sign = 0;
                    });
                }
            } else if vk == DELETE && self.caret < length {
                self.remember_text(127);
                self.change(|o| {
                    let end = step_over(&o.shapes[e].text, o.caret, true);
                    o.shapes[e].text.drain(o.caret..end);
                });
            }
            if !command {
                return true;
            }
        }
        if vk == ESCAPE {
            if ticks() - self.written_at < 700 {
                return true;
            }
            self.complete(Finish::Cancel);
            return true;
        }

        let step = if shift { 10 } else { 1 };
        let dx = if vk == RIGHT { step } else if vk == LEFT { -step } else { 0 };
        let dy = if vk == DOWN { step } else if vk == UP { -step } else { 0 };
        if self.stage != Stage::Ready {
            if dx != 0 || dy != 0 {
                unsafe { _ = SetCursorPos(self.area.left + self.mouse.x + dx, self.area.top + self.mouse.y + dy) };
            } else if (letter('1')..=letter('8')).contains(&vk) && self.waiting() && self.on_key.is_some() {
                // the same order as in the menu
                const ORDER: [Command; 8] = [Command::Area, Command::FullScreen, Command::LongPage, Command::CopyText, Command::PickColour, Command::SameArea, Command::Video, Command::History];
                if let Some(key) = &self.on_key {
                    key(ORDER[(vk - letter('1')) as usize]);
                }
            } else if vk == letter('C') || (vk == RETURN && self.mode == Mode::PickColour) {
                self.complete(Finish::Colour);
            } else if vk == RETURN {
                self.take_hovered();
                self.was_selected(false);
            }
            return true;
        }
        if (dx != 0 || dy != 0) && self.framing {
            return true;
        }
        if dx != 0 || dy != 0 {
            let all = self.limit;
            if self.selected >= 0 {
                self.checkpoint();
                self.change(|o| {
                    for p in &mut o.shapes[o.selected as usize].points {
                        p.x += dx as f32;
                        p.y += dy as f32;
                    }
                });
            } else {
                self.change(|o| {
                    let mut r = o.selection;
                    if ctrl {
                        r.right = (r.right + dx).clamp(r.left + 1, all.right.max(r.left + 1));
                        r.bottom = (r.bottom + dy).clamp(r.top + 1, all.bottom.max(r.top + 1));
                    } else {
                        r = r.shift(dx.clamp((all.left - r.left).min(all.right - r.right), all.right - r.right), dy.clamp((all.top - r.top).min(all.bottom - r.bottom), all.bottom - r.bottom));
                    }
                    o.selection = r;
                    o.corners = 0;
                });
            }
            return true;
        }
        if ctrl {
            match char::from_u32(vk).unwrap_or(' ') {
                'C' => self.choose(ACT_COPY),
                'S' => self.choose(ACT_SAVE),
                'P' => self.choose(ACT_PIN),
                'T' => self.choose(ACT_TEXT),
                'L' => {
                    if !self.picture {
                        self.choose(ACT_LONG_PAGE);
                    }
                }
                'Z' => self.choose(if shift { ACT_REDO } else { ACT_UNDO }),
                'Y' => self.choose(ACT_REDO),
                'A' => {
                    if !self.framing {
                        self.change(|o| {
                            if o.picture {
                                o.selection = o.limit;
                                o.corners = o.limit_corners;
                            } else {
                                o.selection = o.screen_of(point((o.selection.left + o.selection.right) / 2, (o.selection.top + o.selection.bottom) / 2)).bounds;
                                o.corners = 0;
                            }
                        });
                    }
                }
                _ => return false,
            }
            return true;
        }
        if vk == RETURN {
            self.choose(ACT_COPY);
            return true;
        }
        if vk == DELETE || vk == VK_BACK.0 as u32 {
            if self.selected >= 0 {
                self.checkpoint();
                self.change(|o| {
                    let gone = o.selected as usize;
                    o.selected = -1;
                    o.dirty_area(shape_bounds(&o.shapes[gone]).grow(o.px(8.0)));
                    o.shapes.remove(gone);
                });
            }
            return true;
        }
        if vk == VK_OEM_4.0 as u32 {
            if self.framing {
                self.wheel(-1);
            } else {
                self.set_size(self.size.saturating_sub(1));
            }
            return true;
        }
        if vk == VK_OEM_6.0 as u32 {
            if self.framing {
                self.wheel(1);
            } else {
                self.set_size((self.size + 1).min(2));
            }
            return true;
        }
        let tool = match char::from_u32(vk).unwrap_or(' ') {
            'V' => Some(Tool::Select),
            'A' => Some(Tool::Arrow),
            'L' => Some(Tool::Line),
            'R' => Some(Tool::Rectangle),
            'O' => Some(Tool::Ellipse),
            'P' => Some(Tool::Pen),
            'H' => Some(Tool::Highlighter),
            'T' => Some(Tool::Text),
            'N' => Some(Tool::Number),
            'B' => Some(Tool::Blur),
            _ => None,
        };
        if let Some(tool) = tool {
            self.pick_tool(tool);
            return true;
        }
        if vk == letter('F') {
            self.toggle_backdrop();
            return true;
        }
        if vk == letter('X') {
            self.ask_hide();
            return true;
        }
        if self.framing {
            if vk == letter('S') {
                self.choose(ACT_SHADOW);
            } else if vk == letter('C') {
                self.choose(ACT_ROUNDED);
            } else if vk >= letter('1') && vk < letter('1') + BACKDROPS as u32 {
                self.choose(STYLE_FIRST + (vk - letter('1')) as i32);
            } else {
                return false;
            }
            return true;
        }
        if vk >= letter('1') && vk < letter('1') + SWATCHES.len() as u32 {
            self.set_colour((vk - letter('1')) as usize);
            return true;
        }
        false
    }

    /// Ctrl+Z while writing takes back a word, a run of deleting, or a paste.
    fn remember_text(&mut self, sign: u16) {
        const GAPS: [u16; 3] = [10, 13, 32];
        let last = std::mem::replace(&mut self.last_sign, sign);
        let word = sign >= 32 && sign != 127 && last >= 32 && last != 127 && !(GAPS.contains(&last) && !GAPS.contains(&sign));
        if !(word || (sign == last && (sign == 8 || sign == 127))) {
            self.written.push((self.shapes[self.editing as usize].text.clone(), self.caret));
            if self.written.len() > 200 {
                self.written.remove(0);
            }
        }
        self.unwritten.clear();
    }

    pub fn type_char(&mut self, c: u16) {
        if self.editing < 0 {
            return;
        }
        let e = self.editing as usize;
        let mut insert: Vec<u16> = Vec::new();
        if c == 8 || c == 127 {
            if self.caret == 0 {
                return;
            }
            self.remember_text(if c == 8 { 8 } else { 1 });
            return self.change(|o| {
                let text = &o.shapes[e].text;
                let mut start = step_over(text, o.caret, false);
                if c == 127 {
                    // Ctrl+Backspace takes the whole word
                    let gap = |at: usize| text[at] == 32 || text[at] == 10;
                    start = o.caret;
                    while start > 0 && gap(start - 1) {
                        start -= 1;
                    }
                    while start > 0 && !gap(start - 1) {
                        start -= 1;
                    }
                }
                o.shapes[e].text.drain(start..o.caret);
                o.caret = start;
            });
        }
        if c == 22 && unsafe { OpenClipboard(Some(self.hwnd)) }.is_ok() {
            unsafe {
                if let Ok(data) = GetClipboardData(13) {
                    let pasted = GlobalLock(HGLOBAL(data.0)) as *const u16;
                    if !pasted.is_null() {
                        let mut n = 0;
                        while *pasted.add(n) != 0 && insert.len() < 2000 {
                            if *pasted.add(n) != 13 {
                                insert.push(*pasted.add(n));
                            }
                            n += 1;
                        }
                    }
                    _ = GlobalUnlock(HGLOBAL(data.0));
                }
                _ = CloseClipboard();
            }
        } else if c == 13 {
            insert.push(10);
        } else if c >= 32 && c != 127 {
            insert.push(c);
        }
        if insert.is_empty() {
            return;
        }
        self.remember_text(if c == 22 { 1 } else { c });
        self.change(|o| {
            let n = insert.len();
            let at = o.caret.min(o.shapes[e].text.len());
            o.shapes[e].text.splice(at..at, insert);
            o.caret = at + n;
            o.caret_on = true;
        });
    }

    // ---------------------------------------------------------------- tools

    fn colour_index(&self) -> usize {
        if self.active_kind() == Tool::Highlighter { self.marker_colour } else { self.colour }
    }

    fn active_kind(&self) -> Tool {
        if self.selected >= 0 { self.shapes[self.selected as usize].kind } else { self.tool }
    }

    fn size_of(&self, kind: Tool) -> f32 {
        let set: [f32; 3] = match kind {
            Tool::Arrow => [3.0, 5.0, 8.0],
            Tool::Highlighter => [14.0, 22.0, 34.0],
            Tool::Text => [16.0, 22.0, 34.0],
            Tool::Number => [12.0, 16.0, 24.0],
            Tool::Blur => [8.0, 12.0, 20.0],
            _ => [2.0, 4.0, 7.0],
        };
        (set[self.size] * self.scale).round()
    }

    fn pick_tool(&mut self, t: Tool) {
        let was = self.framing;
        self.change(|o| {
            if o.editing >= 0 {
                o.end_text();
            }
            o.selected = -1;
            o.tool = if o.tool == t { Tool::Select } else { t };
            o.framing = false;
            o.preview = None;
        });
        if was {
            dirty(self.hwnd, None);
        }
    }

    fn set_colour(&mut self, index: usize) {
        if self.selected >= 0 && self.shapes[self.selected as usize].colour != SWATCHES[index] {
            self.checkpoint();
        }
        self.change(|o| {
            if o.active_kind() == Tool::Highlighter {
                o.marker_colour = index;
            } else {
                o.colour = index;
            }
            if o.selected >= 0 {
                o.shapes[o.selected as usize].colour = SWATCHES[index];
            }
            if o.editing >= 0 {
                o.shapes[o.editing as usize].colour = SWATCHES[index];
            }
        });
    }

    fn set_size(&mut self, index: usize) {
        // nothing to change is nothing to undo either
        if index == self.size && self.shapes.get(self.selected as usize).is_none_or(|s| s.size == self.size_of(s.kind)) {
            return;
        }
        if self.selected >= 0 {
            self.checkpoint();
        }
        self.change(|o| {
            o.size = index;
            let target = if o.selected >= 0 { o.selected } else { o.editing };
            if target < 0 {
                return;
            }
            let target = target as usize;
            o.dirty_area(shape_bounds(&o.shapes[target]).grow(o.px(8.0)));
            o.shapes[target].size = o.size_of(o.shapes[target].kind);
        });
    }

    // ---------------------------------------------------------------- the background

    /// The finished picture, as large as fits next to the tools. Shown where the selection is when there is room around it.
    fn compose(&mut self) {
        let Some(whole) = self.result() else {
            self.framing = false;
            self.mounted = false;
            return;
        };
        self.final_size = Size { w: whole.w, h: whole.h };
        let s = self.selection;
        let screen = *self.screen_of(point((s.left + s.right) / 2, (s.top + s.bottom) / 2));
        let px = |v: f32| (v * screen.scale).round() as i32;
        let room = rect(screen.bounds.left + px(24.0), screen.bounds.top + px(56.0), screen.bounds.right - px(24.0), screen.bounds.bottom - px(146.0));
        let k = 1f64.min(room.w() as f64 / whole.w as f64).min(room.h() as f64 / whole.h as f64);
        let preview = if k < 1.0 { std::sync::Arc::new(shrink_to(&whole, (whole.w as f64 * k) as i32, (whole.h as f64 * k) as i32)) } else { whole };
        let (x, y) = ((s.left + s.right - preview.w) / 2, (s.top + s.bottom - preview.h) / 2);
        self.shown = bx(x.clamp(room.left, room.left.max(room.right - preview.w)), y.clamp(room.top, room.top.max(room.bottom - preview.h)), preview.w, preview.h);
        self.preview = Some(preview);
    }

    fn set_look(&mut self, change: impl FnOnce(&mut Overlay)) {
        self.change(|o| {
            change(o);
            if o.framing {
                o.compose();
            } else {
                o.preview = None;
            }
        });
        dirty(self.hwnd, None);
        if let (Some(tell), true) = (&self.on_look, self.mounted) {
            tell(&self.look);
        }
    }

    fn toggle_backdrop(&mut self) {
        self.set_look(|o| {
            if o.editing >= 0 {
                o.end_text();
            }
            o.selected = -1;
            o.tool = Tool::Select;
            o.framing = !o.framing; // coming back from another tool shows it again; once more takes it off
            o.mounted = o.framing;
            o.chips[BACKDROPS as usize - 1] = None; // the one that takes its colour from what is selected
        });
    }

    // ---------------------------------------------------------------- hiding what should not be shared

    fn say(&mut self, word: String) {
        self.change(|o| o.said = word);
        timer(self.hwnd, 4, 2500);
    }

    fn ask_hide(&mut self) {
        if self.on_hide.is_none() || self.looking {
            return;
        }
        self.change(|o| {
            if o.editing >= 0 {
                o.end_text();
            }
            o.looking = true;
            o.said.clear();
            o.looking_from = point(o.selection.left, o.selection.top);
        });
        self.ticket += 1;
        if let (Some(hide), Some(cut)) = (&self.on_hide, crop(&self.shot, self.selection)) {
            hide(std::sync::Arc::new(cut), self.ticket);
        } else {
            self.looking = false;
        }
    }

    /// Covers what was found, in one step that can be undone.
    pub fn hide(&mut self, found: &PrivateAreas) {
        if self.finished || found.ticket != self.ticket {
            return;
        }
        if found.missing {
            self.change(|o| o.looking = false);
            return self.say(l(S::OcrMissing).to_string());
        }
        let mut fresh = Vec::new();
        for area in &found.areas {
            let r = area.shift(self.looking_from.x, self.looking_from.y).clip(&self.limit);
            let covered = self.shapes.iter().any(|s| s.kind == Tool::Blur && shape_bounds(s).clip(&r) == r);
            if !r.empty() && !covered {
                fresh.push(r);
            }
        }
        // Drawing went on while Snipt was looking: the shape under the pointer stays the last one, and the covers go below it.
        let drawing = (self.grab == Grab::DrawNew).then(|| self.shapes.pop()).flatten();
        if !fresh.is_empty() {
            self.checkpoint();
        }
        self.change(|o| {
            o.looking = false;
            if !fresh.is_empty() {
                o.selected = -1;
            }
            for r in &fresh {
                let s = Shape {
                    kind: Tool::Blur,
                    number: unsafe { GetTickCount() } as i32,
                    size: o.size_of(Tool::Blur).max(r.h() as f32 * 0.75), // blocks nearly as tall as the letters leave nothing of their shapes
                    points: vec![pt(r.left as f32, r.top as f32), pt(r.right as f32, r.bottom as f32)],
                    ..Default::default()
                };
                o.shapes.push(s);
                o.dirty_area(*r);
            }
            o.shapes.extend(drawing);
            if o.framing {
                o.compose();
            }
        });
        if self.framing {
            dirty(self.hwnd, None);
        }
        self.say(if found.areas.is_empty() { l(S::NothingPrivate).to_string() } else { fill(S::HiddenCount, &found.areas.len().to_string()) });
    }

    fn choose(&mut self, id: i32) {
        if (STYLE_FIRST..STYLE_FIRST + BACKDROPS).contains(&id) {
            return self.set_look(|o| o.look.style = id - STYLE_FIRST + 1);
        }
        if (ROOM_FIRST..ROOM_FIRST + 3).contains(&id) {
            return self.set_look(|o| o.look.room = id - ROOM_FIRST);
        }
        if id == ACT_SHADOW {
            return self.set_look(|o| o.look.shadow = !o.look.shadow);
        }
        if id == ACT_ROUNDED {
            return self.set_look(|o| o.look.round = !o.look.round);
        }
        if id >= SIZE_FIRST {
            return self.set_size((id - SIZE_FIRST) as usize);
        }
        if (COLOUR_FIRST..SIZE_FIRST).contains(&id) {
            return self.set_colour((id - COLOUR_FIRST) as usize);
        }
        if id < ACT_UNDO {
            return self.pick_tool(TOOLS[(id - TOOL_FIRST) as usize]);
        }
        match id {
            ACT_UNDO => self.travel(true),
            ACT_REDO => self.travel(false),
            ACT_LONG_PAGE => self.complete(Finish::LongPage),
            ACT_TEXT => self.complete(Finish::Text),
            ACT_PIN => self.complete(Finish::Pin),
            ACT_SAVE => self.complete(Finish::Save),
            ACT_COPY => self.complete(Finish::Copy),
            ACT_CLOSE => self.complete(Finish::Cancel),
            ACT_BACKDROP => self.toggle_backdrop(),
            ACT_HIDE => self.ask_hide(),
            _ => {}
        }
    }

    fn checkpoint(&mut self) {
        self.past.push(self.shapes.clone());
        if self.past.len() > 100 {
            self.past.remove(0);
        }
        self.future.clear();
    }

    fn travel(&mut self, back: bool) {
        // while something is being drawn the last shape is the one under the pointer: it must stay that one
        if self.grab == Grab::DrawNew || (if back { &self.past } else { &self.future }).is_empty() {
            return;
        }
        self.change(|o| {
            o.selected = -1;
            o.editing = -1;
            let now = std::mem::take(&mut o.shapes);
            if back {
                o.future.push(now);
                o.shapes = o.past.pop().unwrap();
            } else {
                o.past.push(now);
                o.shapes = o.future.pop().unwrap();
            }
            o.dirty_area(o.selection);
            if o.framing {
                o.compose();
            }
        });
        if self.framing {
            dirty(self.hwnd, None);
        }
    }

    fn start_text(&mut self, p: Point) {
        self.checkpoint();
        let s = Shape {
            kind: Tool::Text,
            colour: SWATCHES[self.colour],
            size: self.size_of(Tool::Text),
            points: vec![pt(p.x as f32, p.y as f32)],
            // close to the edge the text may reach up to it
            room_right: (self.selection.right - p.x - self.px(8.0)).max(1) as f32,
            room_left: (p.x - self.selection.left - self.px(8.0)).max(0) as f32,
            room_up: (p.y - self.selection.top - self.px(8.0)).max(0) as f32,
            room_down: (self.selection.bottom - p.y - self.px(8.0)).max(0) as f32,
            ..Default::default()
        };
        self.shapes.push(s);
        self.edit_text(self.shapes.len() as i32 - 1);
        self.was_empty_edit = true;
    }

    fn edit_text(&mut self, index: i32) {
        self.selected = -1;
        self.editing = index;
        self.was_empty_edit = false;
        self.caret = self.shapes[index as usize].text.len();
        self.caret_on = true;
        self.written.clear();
        self.unwritten.clear();
        self.last_sign = 0;
        if !self.shapes[index as usize].text.is_empty() {
            self.checkpoint();
        }
        let blink = unsafe { GetCaretBlinkTime() };
        timer(self.hwnd, 2, if blink == u32::MAX { 100000 } else { blink });
    }

    fn end_text(&mut self) {
        if self.editing < 0 {
            return;
        }
        let index = self.editing as usize;
        self.editing = -1;
        stop_timer(self.hwnd, 2);
        self.dirty_area(shape_bounds(&self.shapes[index]).grow(self.px(6.0)));
        let blank = self.shapes[index].text.iter().all(|&c| c == 32 || c == 10);
        if blank {
            self.shapes.remove(index);
            if self.was_empty_edit {
                self.past.pop();
            }
        }
    }

    pub fn complete(&mut self, finish: Finish) {
        if self.finished {
            return;
        }
        if self.editing >= 0 {
            self.end_text();
        }
        self.finished = true;
        if !self.hwnd.is_invalid() {
            anim::no_more_frames(self.hwnd);
            unsafe {
                _ = ReleaseCapture();
                _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        let mut image = None;
        let mut picked = 0;
        if finish == Finish::LongPage && self.corners & (BOTTOM_LEFT | BOTTOM_RIGHT) != 0 {
            // a window's rounded corners would leave a mark at every join
            self.selection.left += 1;
            self.selection.right -= 1;
            self.selection.bottom -= self.px(8.0);
        }
        if matches!(finish, Finish::Copy | Finish::Save | Finish::Pin) {
            image = self.result();
        } else if finish == Finish::Text {
            image = crop(&self.shot, self.selection).map(std::sync::Arc::new);
        } else if finish == Finish::Colour {
            picked = self.shot.at(self.mouse.x.clamp(0, self.shot.w - 1), self.mouse.y.clamp(0, self.shot.h - 1));
        }
        let on_screen = self.selection.shift(self.area.left, self.area.top);
        if let Some(done) = self.done.take() {
            done(finish, image, on_screen, picked);
        }
    }

    // ---------------------------------------------------------------- layout

    fn options_shown(&self) -> bool {
        self.framing || self.tool != Tool::Select || self.selected >= 0
    }

    fn layout_bar(&mut self) {
        self.items.clear();
        self.groups.clear();
        if self.stage != Stage::Ready || !matches!(self.grab, Grab::None | Grab::Press | Grab::DrawNew) {
            self.tip = -1; // the button it was about is gone
            return;
        }
        let around = self.framed();
        let screen = *self.screen_of(point(around.right - 1, around.bottom - 1));
        let b = screen.bounds;
        self.scale = screen.scale;
        let (mut cell, mut gap, mut margin, mut copy_width, mut total) = (0, 0, 0, 0, 0);
        for _ in 0..3 {
            // a portrait monitor can be narrower than the toolbar, so shrink to fit
            cell = self.px(36.0);
            gap = self.px(6.0);
            margin = self.px(8.0);
            copy_width = measure(l(S::Copy), rules::BODY * self.scale, Face::Ui).w + self.px(16.0 + 8.0 + 28.0);
            total = (cell - 1) * (if self.picture { 18 } else { 19 }) + 3 + gap * 3 + copy_width;
            if total <= b.w() - 2 * margin {
                break;
            }
            self.scale *= (b.w() as f32 - 2.0 * margin as f32) / total as f32 * 0.99;
        }

        let x = (around.right - total).clamp(b.left + margin, (b.left + margin).max(b.right - total - margin));
        let below = around.bottom + self.px(12.0);
        let above = around.top - self.px(16.0) - self.px(30.0) - cell;
        let (y, options_y);
        if below + 2 * cell + gap + self.px(34.0) <= b.bottom {
            y = below;
            options_y = y + cell + gap;
        } else if above - cell - gap >= b.top + margin {
            y = above;
            options_y = y - cell - gap;
        } else {
            y = around.bottom.min(b.bottom) - self.px(12.0) - cell;
            options_y = y - cell - gap;
        }

        let mut at = x;
        let mut items: Vec<Item> = Vec::new();
        let mut groups: Vec<Rect> = Vec::new();
        let mut group = |at: &mut i32, top: i32, list: &[Item], width: i32| {
            let start = *at;
            for item in list {
                items.push(Item { r: bx(*at, top, width, cell), ..*item });
                *at += width - 1; // neighbours share a one-pixel line, like the site's grids
            }
            *at += 1;
            groups.push(rect(start, top, *at, top + cell));
            *at += gap;
        };
        group(
            &mut at,
            y,
            &[
                item(TOOL_FIRST + Tool::Select as i32, Icon::Pointer, S::Select, "V"),
                item(TOOL_FIRST + Tool::Arrow as i32, Icon::Arrow, S::Arrow, "A"),
                item(TOOL_FIRST + Tool::Line as i32, Icon::Line, S::Line, "L"),
                item(TOOL_FIRST + Tool::Rectangle as i32, Icon::Rectangle, S::Rectangle, "R"),
                item(TOOL_FIRST + Tool::Ellipse as i32, Icon::Ellipse, S::Ellipse, "O"),
                item(TOOL_FIRST + Tool::Pen as i32, Icon::Pen, S::Pen, "P"),
                item(TOOL_FIRST + Tool::Highlighter as i32, Icon::Highlighter, S::Highlighter, "H"),
                item(TOOL_FIRST + Tool::Text as i32, Icon::Text, S::Text, "T"),
                item(TOOL_FIRST + Tool::Number as i32, Icon::Number, S::Number, "N"),
                item(TOOL_FIRST + Tool::Blur as i32, Icon::Blur, S::Blur, "B"),
            ],
            cell,
        );
        group(&mut at, y, &[item(ACT_UNDO, Icon::Undo, S::Undo, "Ctrl+Z"), item(ACT_REDO, Icon::Redo, S::Redo, "Ctrl+Y")], cell);
        let mut acts = vec![item(ACT_BACKDROP, Icon::Backdrop, S::Backdrop, "F"), item(ACT_HIDE, Icon::Hide, S::HidePrivate, "X")];
        if !self.picture {
            acts.push(item(ACT_LONG_PAGE, Icon::LongPage, S::LongPage, "Ctrl+L")); // an earlier snip does not scroll any more
        }
        acts.extend([item(ACT_TEXT, Icon::ScanText, S::CopyText, "Ctrl+T"), item(ACT_PIN, Icon::Pin, S::Pin, "Ctrl+P"), item(ACT_SAVE, Icon::Save, S::Save, "Ctrl+S"), item(ACT_CLOSE, Icon::Close, S::Close, "Esc")]);
        group(&mut at, y, &acts, cell);
        group(&mut at, y, &[item(ACT_COPY, Icon::Copy, S::Copy, "Enter")], copy_width);

        const KEYS: [&str; 6] = ["1", "2", "3", "4", "5", "6"];
        if self.framing {
            at = x;
            let styles: Vec<Item> = (0..BACKDROPS).map(|i| item(STYLE_FIRST + i, Icon::Check, S::Backdrop, KEYS[i as usize])).collect();
            group(&mut at, options_y, &styles, cell);
            group(&mut at, options_y, &[item(ROOM_FIRST, Icon::Check, S::Room, "["), item(ROOM_FIRST + 1, Icon::Check, S::Room, "[ ]"), item(ROOM_FIRST + 2, Icon::Check, S::Room, "]")], cell);
            group(&mut at, options_y, &[item(ACT_SHADOW, Icon::Shadow, S::Shadow, "S"), item(ACT_ROUNDED, Icon::Rounded, S::Rounded, "C")], cell);
        } else if self.options_shown() {
            at = x;
            if self.active_kind() != Tool::Blur {
                let colours: Vec<Item> = (0..6).map(|i| item(COLOUR_FIRST + i, Icon::Check, S::Colour, KEYS[i as usize])).collect();
                group(&mut at, options_y, &colours, cell);
            }
            group(&mut at, options_y, &[item(SIZE_FIRST, Icon::Check, S::Size, "["), item(SIZE_FIRST + 1, Icon::Check, S::Size, "[ ]"), item(SIZE_FIRST + 2, Icon::Check, S::Size, "]")], cell);
        }
        if settings().arabic {
            let mirror = |r: &mut Rect| *r = bx(x + x + total - r.right, r.top, r.w(), r.h());
            items.iter_mut().for_each(|i| mirror(&mut i.r));
            groups.iter_mut().for_each(mirror);
        }
        self.items = items;
        self.groups = groups;
        if self.hot >= self.items.len() as i32 {
            self.hot = -1;
        }
        if self.tip >= self.items.len() as i32 {
            self.tip = -1;
        }
    }

    fn badge_box(&self) -> Rect {
        let lit = self.framed();
        let measured = if self.framing { self.final_size } else { Size { w: lit.w(), h: lit.h() } };
        let digits = measured.w.to_string().len() + measured.h.to_string().len() + 3;
        let mut width = self.px(20.0) + (digits as f32 * 13.0 * 0.55 * self.scale).ceil() as i32;
        let height = self.px(24.0);
        let word = self.badge_word();
        if !word.is_empty() {
            width += measure(&word, rules::LABEL * self.scale, Face::Ui).w + self.px(10.0);
        }
        let b = self.screen_of(point(lit.left, lit.top)).bounds;
        let x = lit.left.clamp(b.left, b.left.max(b.right - width));
        let y = lit.top - self.px(16.0) - height;
        bx(x, if y < b.top { lit.top + self.px(8.0) } else { y }, width, height)
    }

    fn loupe_shown(&self) -> bool {
        self.stage != Stage::Ready || self.grab == Grab::Edge
    }

    fn loupe_box(&self) -> Rect {
        let side = self.px(8.0) * 17 + 2;
        let height = side + self.px(27.0);
        let off = self.px(20.0);
        let b = self.screen_of(self.mouse).bounds;
        let m = self.mouse;
        let x = if m.x + off + side > b.right { m.x - off - side } else { m.x + off };
        let y = if m.y + off + height > b.bottom { m.y - off - height } else { m.y + off };
        bx(x, y, side, height)
    }

    fn tip_box(&self) -> Rect {
        let i = &self.items[self.tip as usize];
        let width = measure(l(i.name), rules::LABEL * self.scale, Face::Ui).w + measure(i.key, rules::LABEL * self.scale, Face::Mono).w + self.px(30.0);
        let height = self.px(26.0);
        let b = self.screen_of(point(i.r.left, i.r.top)).bounds;
        let x = ((i.r.left + i.r.right - width) / 2).clamp(b.left + self.px(4.0), (b.left + self.px(4.0)).max(b.right - width - self.px(4.0)));
        let around = self.framed();
        let up = i.r.top < around.top || (i.id < COLOUR_FIRST && self.options_shown() && i.r.bottom <= around.bottom);
        let mut y = if up { i.r.top - height - self.px(6.0) } else { i.r.bottom + self.px(6.0) };
        if y + height > b.bottom {
            y = i.r.top - height - self.px(6.0);
        }
        bx(x, y, width, height)
    }

    fn hint_text(&self) -> &'static str {
        l(match self.mode {
            Mode::CopyText => S::HintText,
            Mode::LongPage => S::HintLongPage,
            Mode::PickColour => S::HintPickColour,
            Mode::Video => S::HintVideo,
            Mode::Area => S::HintDrag,
        })
    }

    /// A second line, where one is not enough.
    fn hint_more(&self) -> String {
        match self.mode {
            Mode::LongPage => l(S::HintLongPageMore).to_string(),
            Mode::Area => format!("{} {}", l(S::HintScroll), l(if settings().copy_right_away { S::CtrlTools } else { S::CtrlCopies })),
            _ => String::new(),
        }
    }

    fn hint_box(&self) -> Rect {
        let b = self.screen_of(self.mouse).bounds;
        let more = self.hint_more();
        let width = measure(self.hint_text(), rules::BODY * self.scale, Face::Ui).w.max(if more.is_empty() { 0 } else { measure(&more, rules::LABEL * self.scale, Face::Ui).w }) + self.px(36.0);
        bx((b.left + b.right - width) / 2, b.bottom - self.px(150.0), width, self.px(if more.is_empty() { 42.0 } else { 62.0 }))
    }

    // ---------------------------------------------------------------- drawing

    pub fn render(&mut self, wanted: &Rect) {
        let r = wanted.clip(&bx(0, 0, self.back.w, self.back.h));
        if r.empty() {
            return;
        }
        let lit = if self.mode == Mode::PickColour { bx(0, 0, self.back.w, self.back.h) } else { self.lit() };
        let rest = if self.framing || self.picture { BEHIND } else { REST };
        let pointed = self.stage == Stage::Hover && self.mode != Mode::PickColour;
        let shot = &self.shot;
        let preview = if self.framing { self.preview.as_ref() } else { None };
        let shown = self.shown;
        self.back.pixels(|px, stride| {
            for y in r.top..r.bottom {
                let to = &mut px[y as usize * stride..y as usize * stride + shot.w as usize];
                let source = shot.row(y);
                let (mut a, mut b) = (r.left as usize, r.left as usize);
                if y >= lit.top && y < lit.bottom {
                    a = lit.left.clamp(r.left, r.right) as usize;
                    b = lit.right.clamp(a as i32, r.right) as usize;
                }
                let (left, right) = (r.left as usize, r.right as usize);
                dim(&mut to[left..a], &source[left..a], rest);
                if pointed {
                    dim(&mut to[a..b], &source[a..b], POINTED);
                } else {
                    to[a..b].copy_from_slice(&source[a..b]);
                }
                dim(&mut to[b..right], &source[b..right], rest);
                let Some(preview) = preview.filter(|_| y >= shown.top && y < shown.bottom) else { continue };
                let ready = preview.row(y - shown.top);
                for x in r.left.max(shown.left)..r.right.min(shown.right) {
                    to[x as usize] = ready[(x - shown.left) as usize] | 0xFF000000;
                }
            }
        });

        self.back.begin(Some(&r));
        let shows = |b: &Rect| !r.clip(b).empty();
        if !self.shapes.is_empty() && !self.framing && shows(&self.selection) {
            unsafe {
                let rt = self.back.target();
                rt.PushAxisAlignedClip(&rect_f(&self.selection), D2D1_ANTIALIAS_MODE_ALIASED);
                for s in &self.shapes {
                    if shows(&shape_bounds(s)) {
                        draw_shape(rt, s, &self.shot);
                    }
                }
                rt.PopAxisAlignedClip();
            }
        }
        if self.selected >= 0 {
            self.draw_handles();
        }
        if self.editing >= 0 {
            self.draw_caret();
        }
        let framed = self.framed();
        if !framed.empty() && self.mode != Mode::PickColour {
            if !self.framing {
                self.draw_frame(&framed);
            }
            let badge = self.badge_box();
            if shows(&badge) {
                self.back.block(&badge, INK);
                let (w, h) = if self.framing { (self.final_size.w, self.final_size.h) } else { (framed.w(), framed.h()) };
                let dimensions = format!("{w} \u{D7} {h}");
                let word = self.badge_word();
                if !word.is_empty() {
                    let inside = rect(badge.left + self.px(10.0), badge.top, badge.right - self.px(10.0), badge.bottom);
                    self.back.write(&dimensions, &inside, rules::BODY * self.scale, accent_on_ink(), Align::Left, Face::Mono, false);
                    self.back.say(&word, &inside, rules::LABEL * self.scale, PAPER, Align::Right);
                } else {
                    self.back.write(&dimensions, &badge, rules::BODY * self.scale, accent_on_ink(), Align::Centre, Face::Mono, false);
                }
            }
        }
        if self.stage == Stage::Hover {
            self.back.fill(&bx(r.left, self.mouse.y, r.w(), 1), accent_on_ink());
            self.back.fill(&bx(self.mouse.x, r.top, 1, r.h()), accent_on_ink());
        }
        if self.hint && self.stage == Stage::Hover {
            let b = self.hint_box();
            if shows(&b) {
                let c = colours();
                self.back.block(&b, plate());
                self.back.ring(&b, if crate::style::loose() { 0x40000000 } else { INK }, 1);
                let more = self.hint_more();
                self.back.say(self.hint_text(), &rect(b.left, b.top, b.right, if more.is_empty() { b.bottom } else { b.top + self.px(37.0) }), rules::BODY * self.scale, c.ink, Align::Centre);
                if !more.is_empty() {
                    self.back.say(&more, &rect(b.left, b.top + self.px(31.0), b.right, b.bottom - self.px(4.0)), rules::LABEL * self.scale, c.muted, Align::Centre);
                }
            }
        }
        if self.loupe_shown() && shows(&self.loupe_box()) {
            self.draw_loupe();
        }
        if !self.items.is_empty() {
            self.draw_bar(&r);
        }
        self.back.end();
        if speak::asked() && !self.hwnd.is_invalid() {
            speak::note(self.hwnd, self.parts());
        }
    }

    /// The tools for whoever cannot see them: how each is called, with its key, and whether it is the chosen one.
    pub fn parts(&self) -> Vec<Named> {
        let part = |item: &Item| {
            let id = item.id;
            let (kind, on) = if id < ACT_UNDO {
                (Kind::Choice, self.tool as i32 == id && !self.framing)
            } else if (COLOUR_FIRST..SIZE_FIRST).contains(&id) {
                (Kind::Choice, (id - COLOUR_FIRST) as usize == self.colour_index())
            } else if (SIZE_FIRST..STYLE_FIRST).contains(&id) {
                (Kind::Choice, (id - SIZE_FIRST) as usize == self.size)
            } else if (STYLE_FIRST..ROOM_FIRST).contains(&id) {
                (Kind::Choice, id - STYLE_FIRST + 1 == self.look.style)
            } else if (ROOM_FIRST..ACT_SHADOW).contains(&id) {
                (Kind::Choice, id - ROOM_FIRST == self.look.room)
            } else {
                match id {
                    ACT_SHADOW => (Kind::Switch, self.look.shadow),
                    ACT_ROUNDED => (Kind::Switch, self.look.round),
                    ACT_BACKDROP => (Kind::Switch, self.framing),
                    _ => (Kind::Button, false),
                }
            };
            let name = format!("{}{}{}", l(item.name), if settings().arabic { "\u{060C} " } else { ", " }, item.key);
            Named { kind, name, on, place: item.r, id, ..Default::default() }
        };
        self.items.iter().map(part).collect()
    }

    /// The edge of the selection is a ruler: a tick every 10 pixels, longer at 50, longest at 100.
    fn draw_frame(&self, s: &Rect) {
        let t = 1.max(self.px(1.0));
        let long = |i: i32| self.px(if i % 100 == 0 { 10.0 } else if i % 50 == 0 { 7.0 } else { 4.0 });
        if self.stage != Stage::Hover {
            for i in (0..=s.w()).step_by(10) {
                self.back.fill(&bx(s.left + i, s.top - 2 * t - long(i), t, long(i)), PAPER);
            }
            for i in (0..=s.h()).step_by(10) {
                self.back.fill(&bx(s.left - 2 * t - long(i), s.top + i, long(i), t), PAPER);
            }
        }
        self.back.frame(&s.grow(2 * t), INK, t);
        self.back.frame(&s.grow(t), accent_on_ink(), t);
        if self.stage != Stage::Ready || self.grab == Grab::MoveArea {
            return;
        }
        let half = self.px(4.0);
        let xs = [s.left, (s.left + s.right) / 2, s.right];
        let ys = [s.top, (s.top + s.bottom) / 2, s.bottom];
        for i in 0..9 {
            if i == 4 || (i % 3 == 1 && s.w() < self.px(48.0)) || (i / 3 == 1 && s.h() < self.px(48.0)) {
                continue;
            }
            let b = bx(xs[i % 3] - half, ys[i / 3] - half, 2 * half + 1, 2 * half + 1);
            self.back.fill(&b, INK);
            self.back.fill(&b.grow(-t), accent_on_ink());
        }
    }

    fn draw_handles(&self) {
        let s = &self.shapes[self.selected as usize];
        let handles = shape_handles(s);
        if handles.is_empty() {
            self.back.frame(&shape_bounds(s).grow(self.px(3.0)), INK, 1.max(self.px(1.0)));
        }
        for p in handles {
            let b = bx(p.x as i32 - self.px(4.0), p.y as i32 - self.px(4.0), self.px(8.0) + 1, self.px(8.0) + 1);
            self.back.fill(&b, INK);
            self.back.fill(&b.grow(-1.max(self.px(1.0))), 0xFFFFFFFF);
        }
    }

    fn draw_caret(&self) {
        let s = &self.shapes[self.editing as usize];
        self.back.frame(&label_box(s).grow(self.px(2.0)), INK, 1.max(self.px(1.0)));
        let Some(layout) = label_layout(s).filter(|_| self.caret_on) else { return };
        let origin = label_origin(s);
        let (mut x, mut y) = (0f32, 0f32);
        let mut m = Default::default();
        unsafe { _ = layout.HitTestTextPosition(self.caret as u32, false, &mut x, &mut y, &mut m) };
        self.back.fill(&bx((origin.x + x) as i32, (origin.y + y + s.size * 0.2) as i32, 1.max(self.px(2.0)), (s.size * 1.05) as i32), ink_on(s.colour));
    }

    fn draw_loupe(&self) {
        let c = colours();
        let b = self.loupe_box();
        let cell = self.px(8.0);
        let shot = &self.shot;
        let m = self.mouse;
        // in the round styles the glass is round too: everything in it keeps to that shape
        let style = crate::style::shape();
        let round = if style.square() { 0.0 } else { style.corners[0].clamp(8.0, 16.0) * self.scale };
        if round > 0.0 {
            self.back.mask(&b, round);
        }
        self.back.fill(&b, INK);
        for row in 0..17 {
            for column in 0..17 {
                let (x, y) = (m.x + column - 8, m.y + row - 8);
                let pixel = if x >= 0 && y >= 0 && x < shot.w && y < shot.h { shot.at(x, y) } else { 0xFF000000 };
                self.back.fill(&bx(b.left + 1 + column * cell, b.top + 1 + row * cell, cell, cell), pixel);
            }
        }
        let centre = bx(b.left + 1 + 8 * cell, b.top + 1 + 8 * cell, cell, cell);
        self.back.frame(&centre.grow(2), INK, 1);
        self.back.frame(&centre.grow(1), accent_on_ink(), 1);

        let strip = rect(b.left + 1, b.bottom - self.px(26.0), b.right - 1, b.bottom - 1);
        self.back.fill(&strip, plate());
        let pixel = shot.at(m.x.clamp(0, shot.w - 1), m.y.clamp(0, shot.h - 1));
        let chip = bx(strip.left + self.px(7.0), strip.top + (strip.h() - self.px(12.0)) / 2, self.px(12.0), self.px(12.0));
        self.back.fill(&chip, c.ink);
        self.back.fill(&chip.grow(-1), pixel);
        self.back.write(&format!("#{:06X}", pixel & 0xFFFFFF), &rect(chip.right + self.px(6.0), strip.top, strip.right, strip.bottom), rules::LABEL * self.scale, c.ink, Align::Left, Face::Mono, false);
        if self.stage == Stage::Hover {
            self.loupe_key(&strip);
        }
        if round > 0.0 {
            self.back.unmask();
            self.back.ring_round(&b, INK, round);
        }
    }

    /// Press C to copy the colour.
    fn loupe_key(&self, strip: &Rect) {
        let c = colours();
        let key = bx(strip.right - self.px(23.0), strip.top + (strip.h() - self.px(17.0)) / 2, self.px(17.0), self.px(17.0));
        self.back.draw_stroked(Icon::Copy, &bx(key.left - self.px(19.0), strip.top, self.px(16.0), strip.h()), 12.0 * self.scale, c.muted, 2.0);
        self.back.frame(&key, c.muted, 1);
        self.back.write("C", &key, rules::LABEL * self.scale, c.ink, Align::Centre, Face::Mono, false);
    }

    /// The theme or the glass changed while this is open.
    pub fn look_changed(&mut self) {
        self.frosts.clear();
        dirty(self.hwnd, None);
    }

    fn draw_bar(&mut self, r: &Rect) {
        let c = colours();
        // On its way in, the whole bar grows from 95% of its size, out of the edge that faces the selection, and fades in
        let arriving = self.bar_in.now < 1.0;
        if arriving {
            unsafe {
                let rt = self.back.target();
                let layer = D2D1_LAYER_PARAMETERS {
                    contentBounds: windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F { left: -1e9, top: -1e9, right: 1e9, bottom: 1e9 },
                    geometricMask: std::mem::ManuallyDrop::new(None),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_ALIASED,
                    maskTransform: translation(0.0, 0.0),
                    opacity: self.bar_in.now,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                };
                rt.PushLayer(&layer, None);
                if anim::sliding() && !self.groups.is_empty() {
                    let all = self.groups.iter().fold(self.groups[0], |a, g| rect(a.left.min(g.left), a.top.min(g.top), a.right.max(g.right), a.bottom.max(g.bottom)));
                    let middle = (self.selection.top + self.selection.bottom) / 2;
                    let (x, y) = ((all.left + all.right) as f32 / 2.0, if (all.top + all.bottom) / 2 > middle { all.top } else { all.bottom } as f32);
                    let s = anim::mix(crate::rules::FROM, 1.0, self.bar_in.now);
                    rt.SetTransform(&scaling_about(s, x, y));
                }
            }
        }
        let liquid = crate::glass::liquid();
        let round = crate::style::shape().corners[1].min(crate::kit::CARD) * self.scale + 1.0;
        let square = !crate::style::loose();
        if crate::glass::on() {
            // each group of buttons is a pane of glass over the picture
            let dark = settings().dark;
            if self.frosts.len() != self.groups.len() || self.frosts.iter().zip(&self.groups).any(|(f, g)| f.0 != *g || f.1 != dark) {
                self.frosts = if liquid {
                    crate::glass::sheets(&self.shot, &self.groups, round, self.scale).into_iter().zip(&self.groups).map(|(sheet, g)| (*g, dark, sheet)).collect()
                } else {
                    self.groups.iter().map(|g| (*g, dark, crop(&self.shot, *g).filter(|cut| cut.w == g.w() && cut.h == g.h()).map(|cut| crate::glass::on_picture(&cut, self.scale)))).collect()
                };
            }
            for (g, _, glass) in &self.frosts {
                match glass {
                    Some(glass) if liquid => self.back.draw_sheet(glass, g),
                    Some(glass) => self.back.draw_image_round(glass, g, round),
                    None => self.back.block_round(g, plate(), round),
                }
                if c.film >> 24 > 0 {
                    self.back.block_round(g, c.film, round);
                }
                self.back.shine(g); // Aero
            }
        } else {
            for g in &self.groups {
                if square {
                    self.back.fill(g, c.ink);
                } else {
                    self.back.block_round(g, c.muted, round); // a thin edge
                    self.back.block_round(&g.grow(-1), plate(), round - 1.0);
                }
            }
        }
        for i in 0..self.items.len() {
            let item = self.items[i];
            if r.clip(&item.r.grow(self.px(8.0))).empty() {
                continue;
            }
            let over = i as i32 == self.hot;
            let down = i as i32 == self.pressed && over;
            // a pressed button answers by getting a little smaller: 97% of its size, never less than a pixel a side
            let give = if down && anim::sliding() { 1.max((item.r.w() as f32 * (1.0 - crate::rules::PRESSED) / 2.0).round() as i32) } else { 0 };
            let inner = item.r.grow(-1 - give);
            let lit = self.glow.get(i).map_or(if over { 1.0 } else { 0.0 }, |g| g.now);
            // a group of buttons is one piece of liquid glass, and they lie on it bare until they are lit
            let bare = if !square { c.clear } else if c.panel >> 24 == 0 { c.ground } else { c.panel };
            let raised = anim::blend(bare, c.raise, lit);
            let tool_on = item.id < ACT_UNDO && self.tool as i32 == item.id && !self.framing;
            let on = tool_on || (item.id == ACT_BACKDROP && self.framing) || (item.id == ACT_HIDE && self.looking) || (item.id == ACT_SHADOW && self.look.shadow) || (item.id == ACT_ROUNDED && self.look.round);
            let off = (item.id == ACT_UNDO && self.past.is_empty()) || (item.id == ACT_REDO && self.future.is_empty());
            if (COLOUR_FIRST..SIZE_FIRST).contains(&item.id) {
                let index = (item.id - COLOUR_FIRST) as usize;
                self.back.wash(&inner, raised, 0);
                let chip = inner.grow(-self.px(9.0));
                self.back.block(&chip.grow(1), c.ink);
                self.back.block(&chip, SWATCHES[index]);
                if index == self.colour_index() {
                    self.back.ring(&chip.grow(self.px(4.0)), c.ink, 1.max(self.px(2.0)));
                }
                continue;
            }
            if (STYLE_FIRST..ROOM_FIRST).contains(&item.id) {
                let style = item.id - STYLE_FIRST + 1;
                self.back.wash(&inner, raised, 0);
                let chip = inner.grow(-self.px(8.0));
                self.back.fill(&chip.grow(1), c.ink);
                let slot = (style - 1) as usize;
                if self.chips[slot].as_ref().is_none_or(|s| s.w != chip.w()) {
                    let from = if style == BACKDROPS { crop(&self.shot, self.selection) } else { None };
                    self.chips[slot] = sample(style, chip.w(), chip.h(), from.as_ref());
                }
                if let Some(sample) = &self.chips[slot] {
                    self.back.draw_image(sample, &chip);
                }
                if style == self.look.style {
                    self.back.frame(&chip.grow(self.px(4.0)), c.ink, 1.max(self.px(2.0)));
                }
                continue;
            }
            if (ROOM_FIRST..ACT_SHADOW).contains(&item.id) {
                // a small picture with little, some or much around it
                let index = item.id - ROOM_FIRST;
                let side = self.px(18.0);
                let inset = self.px(if index == 0 { 2.0 } else if index == 1 { 4.0 } else { 6.0 });
                let chosen = index == self.look.room;
                self.back.wash(&inner, if chosen { c.accent } else { raised }, 0);
                let outer = bx((inner.left + inner.right - side) / 2, (inner.top + inner.bottom - side) / 2, side, side);
                self.back.frame(&outer, if chosen { c.accent_ink } else { c.ink }, 1.max(self.px(1.0)));
                self.back.fill(&outer.grow(-inset), if chosen { c.accent_ink } else { c.ink });
                continue;
            }
            if (SIZE_FIRST..STYLE_FIRST).contains(&item.id) {
                let index = (item.id - SIZE_FIRST) as usize;
                let dot = self.px(if index == 0 { 5.0 } else if index == 1 { 9.0 } else { 14.0 });
                let chosen = index == self.size;
                self.back.wash(&inner, if chosen { c.accent } else { raised }, 0);
                self.back.fill(&bx((inner.left + inner.right - dot) / 2, (inner.top + inner.bottom - dot) / 2, dot, dot), if chosen { c.accent_ink } else { c.ink });
                continue;
            }
            let primary = item.id == ACT_COPY;
            let (fill, ink) = if on || down {
                (c.accent, c.accent_ink)
            } else if primary {
                (anim::blend(c.ink, c.accent, lit), anim::blend(opposite(c.ink), c.accent_ink, lit))
            } else if off {
                (bare, c.muted)
            } else {
                (raised, c.ink)
            };
            self.back.wash(&inner, fill, 0);
            if !primary {
                self.back.draw_lit(item.icon, &item.r, 18.0 * self.scale, if off { (ink & 0xFFFFFF) | 0x73000000 } else { ink }, if off { 0.0 } else { lit });
                if item.id == ACT_BACKDROP && self.mounted && !self.framing {
                    self.back.fill(&bx(inner.left, inner.bottom - self.px(3.0), inner.w(), self.px(3.0)), c.accent); // still on
                }
                continue;
            }
            let width = measure(l(S::Copy), rules::BODY * self.scale, Face::Ui).w;
            let start = (item.r.left + item.r.right - width - self.px(24.0)) / 2;
            let mut glyph = bx(start, item.r.top, self.px(16.0), item.r.h());
            let mut word = bx(start + self.px(24.0), item.r.top, width + 2, item.r.h());
            if settings().arabic {
                word = bx(start, item.r.top, width + 2, item.r.h());
                glyph = bx(start + width + self.px(8.0), item.r.top, self.px(16.0), item.r.h());
            }
            self.back.draw_lit(item.icon, &glyph, 16.0 * self.scale, ink, lit);
            self.back.say(l(S::Copy), &word, rules::BODY * self.scale, ink, Align::Left);
        }
        if arriving {
            unsafe {
                let rt = self.back.target();
                rt.SetTransform(&translation(0.0, 0.0));
                rt.PopLayer();
            }
        }
        if self.tip >= 0 {
            let b = self.tip_box();
            let item = self.items[self.tip as usize];
            let arabic = settings().arabic;
            self.back.block(&b, INK);
            let inside = rect(b.left + self.px(10.0), b.top, b.right - self.px(10.0), b.bottom);
            self.back.say(l(item.name), &inside, rules::LABEL * self.scale, PAPER, if arabic { Align::Right } else { Align::Left });
            self.back.write(item.key, &inside, rules::LABEL * self.scale, accent_on_ink(), if arabic { Align::Left } else { Align::Right }, Face::Mono, false);
        }
    }

    // ---------------------------------------------------------------- window messages

    fn cursor(&self) -> HCURSOR {
        let mut id = IDC_CROSS;
        if self.stage == Stage::Ready {
            let e = if self.grab == Grab::Edge { self.edges } else { self.edges_at(self.mouse) };
            if self.item_at(self.mouse) >= 0 {
                id = IDC_HAND;
            } else if e != 0 {
                id = match e {
                    1 | 4 => IDC_SIZEWE,
                    2 | 8 => IDC_SIZENS,
                    3 | 12 => IDC_SIZENWSE,
                    _ => IDC_SIZENESW,
                };
            } else if self.framing || !self.selection.has(self.mouse) {
                id = IDC_ARROW;
            } else if self.tool == Tool::Select {
                id = IDC_SIZEALL;
            } else if self.tool == Tool::Text {
                id = IDC_IBEAM;
            }
        }
        unsafe { LoadCursorW(None, id).unwrap_or_default() }
    }

    fn frame(&mut self) {
        let hwnd = self.hwnd;
        anim::frame_taken(hwnd);
        let mut busy = self.motion.step(hwnd) == Step::Moving;
        if !self.glide.resting() {
            busy = true;
            self.change(|o| {
                o.glide.step(crate::rules::GLIDE);
                let t = o.glide.now;
                let (a, b) = (o.glide_from, o.hovered);
                let part = |from: i32, to: i32| (from as f32 + (to - from) as f32 * t).round() as i32;
                o.gliding = if o.glide.resting() { b } else { rect(part(a.left, b.left), part(a.top, b.top), part(a.right, b.right), part(a.bottom, b.bottom)) };
            });
        }
        if self.bar_in.step(crate::rules::GROW) {
            busy = true;
            let rise = self.px(8.0);
            for g in &self.groups {
                self.dirty_area(rect(g.left, g.top, g.right, g.bottom + rise));
            }
        }
        for i in 0..self.glow.len() {
            if self.glow[i].step(crate::rules::FADE) {
                busy = true;
                if let Some(item) = self.items.get(i) {
                    self.dirty_area(item.r);
                }
            }
        }
        if !busy {
            anim::no_more_frames(hwnd);
        }
    }
}

/// Mixes towards ink. Out of 256, this much of the picture stays.
const REST: u32 = 154;
const POINTED: u32 = 220;
/// Behind a finished picture, or an earlier one, the screen steps further back.
const BEHIND: u32 = 84;

fn dim(to: &mut [Argb], from: &[Argb], stays: u32) {
    let n = to.len().min(from.len());
    let mut i = 0;
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use std::arch::x86_64::*;
        let zero = _mm_setzero_si128();
        let keep = _mm_set1_epi16(stays as i16);
        let ink = _mm_set1_epi16((13 * (256 - stays)) as i16);
        let solid = _mm_set1_epi32(0xFF000000u32 as i32);
        while i + 4 <= n {
            let p = _mm_loadu_si128(from.as_ptr().add(i) as *const __m128i);
            let lo = _mm_srli_epi16(_mm_add_epi16(_mm_mullo_epi16(_mm_unpacklo_epi8(p, zero), keep), ink), 8);
            let hi = _mm_srli_epi16(_mm_add_epi16(_mm_mullo_epi16(_mm_unpackhi_epi8(p, zero), keep), ink), 8);
            _mm_storeu_si128(to.as_mut_ptr().add(i) as *mut __m128i, _mm_or_si128(_mm_packus_epi16(lo, hi), solid));
            i += 4;
        }
    }
    while i < n {
        let p = from[i];
        let mut out = 0xFF000000;
        for shift in [0, 8, 16] {
            out |= ((((p >> shift) & 255) * stays + 13 * (256 - stays)) >> 8) << shift;
        }
        to[i] = out;
        i += 1;
    }
}

/// What a background looks like, small. The last one takes its colour from the selection itself.
fn sample(style: i32, w: i32, h: i32, from: Option<&Image>) -> Option<Image> {
    let look = Backdrop { style, room: 2, shadow: false, round: false };
    let grey = Image::filled(1, 1, 0xFF808080);
    let small = from.map(|f| shrink_to(f, f.w.min(64), f.h.min(64)));
    let whole = mount(small.as_ref().unwrap_or(&grey), &look, 1.0, None)?;
    if style == 4 || style == 5 { Some(shrink_to(&whole, w, h)) } else { crop(&whole, bx(0, 0, w, h)) }
}

impl Window for Overlay {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }
    fn set_hwnd(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
    }
    fn on(&mut self, message: u32, w: WPARAM, lp: LPARAM) -> LRESULT {
        let hwnd = self.hwnd;
        let p = Point::from_l(lp);
        let (shift, ctrl) = unsafe { (GetKeyState(VK_SHIFT.0 as i32) < 0, GetKeyState(VK_CONTROL.0 as i32) < 0 && GetKeyState(VK_MENU.0 as i32) >= 0) }; // AltGr counts as Ctrl and Alt, and writes signs such as ć
        match message {
            WM_FRAME => {
                self.frame();
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(hwnd) };
                self.down(p);
                return LRESULT(0);
            }
            WM_LBUTTONDBLCLK => {
                unsafe { SetCapture(hwnd) };
                self.double_click(p);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                self.drag(p, shift);
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                unsafe { _ = ReleaseCapture() };
                self.up(p, ctrl);
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                self.right_click();
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                // touchpads send many small turns
                self.turned += (w.0 >> 16) as i16 as i32;
                let notches = self.turned / 120;
                if notches != 0 {
                    self.turned -= notches * 120;
                    self.wheel(notches);
                }
                return LRESULT(0);
            }
            WM_PARTS => {
                // Always collected, or it would not say so again. What is outlined only changes while nothing has been chosen.
                let found = self.finder.as_ref().map(|f| f.collect());
                if let Some(found) = found {
                    if self.learn(found, point(self.area.left, self.area.top)) && self.waiting() {
                        self.look_for_frames(self.mouse); // it may have turned out to be in a smaller panel
                        self.change(|o| o.hover_at(o.mouse));
                    }
                }
                return LRESULT(0);
            }
            WM_PRIVATE => {
                let found = unsafe { take::<PrivateAreas>(lp) };
                self.hide(&found);
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                if w.0 == VK_CONTROL.0 as usize && lp.0 & (1 << 30) == 0 {
                    self.flip_tools(); // bit 30: it is only repeating
                }
                if self.key_down(w.0 as u32, ctrl, shift) {
                    return LRESULT(0);
                }
            }
            WM_CHAR => {
                self.type_char(w.0 as u16);
                return LRESULT(0);
            }
            WM_IME_STARTCOMPOSITION => {
                // keep the candidate window next to the text being typed
                if self.editing >= 0 {
                    unsafe {
                        let context = ImmGetContext(hwnd);
                        if !context.is_invalid() {
                            let b = label_box(&self.shapes[self.editing as usize]);
                            let form = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x: b.right, y: b.top }, rcArea: RECT::default() };
                            _ = ImmSetCompositionWindow(context, &form);
                            _ = ImmReleaseContext(hwnd, context);
                        }
                    }
                }
            }
            WM_TIMER => {
                match w.0 {
                    1 => {
                        stop_timer(hwnd, 1);
                        if self.hot >= 0 && self.tip != self.hot {
                            self.change(|o| o.tip = o.hot);
                        }
                    }
                    2 if self.editing >= 0 => self.change(|o| o.caret_on = !o.caret_on),
                    3 => self.autocopy(),
                    4 => {
                        stop_timer(hwnd, 4);
                        self.change(|o| o.said.clear());
                    }
                    5 => self.stay_in_front(),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                unsafe { SetCursor(Some(self.cursor())) };
                return LRESULT(1);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_ACTIVATE => {
                let inactive = (w.0 & 0xFFFF) as u32 == WA_INACTIVE;
                if inactive && unsafe { GetForegroundWindow() } == hwnd {
                    return LRESULT(0); // only for a moment, while the Start menu went away
                }
                if inactive && !self.finished && self.stage == Stage::Hover && !own_window(HWND(lp.0 as *mut _)) {
                    post(hwnd, WM_CLOSE, 0, 0);
                }
                return LRESULT(0);
            }
            WM_CLOSE | WM_DISPLAYCHANGE => {
                self.complete(Finish::Cancel);
                return LRESULT(0);
            }
            WM_PAINT => unsafe {
                let region = CreateRectRgn(0, 0, 0, 0);
                GetUpdateRgn(hwnd, region, false);
                let bytes = GetRegionData(region, 0, None);
                let mut data = vec![0u64; bytes as usize / 8 + 1]; // well aligned for what is read from it
                GetRegionData(region, bytes, Some(data.as_mut_ptr() as *mut RGNDATA));
                _ = DeleteObject(region.into());
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                if bytes > 0 {
                    let head = &*(data.as_ptr() as *const RGNDATAHEADER);
                    let rects = std::slice::from_raw_parts((data.as_ptr() as *const u8).add(size_of::<RGNDATAHEADER>()) as *const RECT, head.nCount as usize);
                    for r in rects {
                        let r = Rect::of(*r);
                        self.render(&r);
                        self.back.present(dc, &r);
                    }
                }
                _ = EndPaint(hwnd, &paint);
                return LRESULT(0);
            },
            WM_GETOBJECT => {
                if let Some(answer) = speak::answer(hwnd, w, lp, || self.parts()) {
                    return answer;
                }
            }
            crate::WM_PRESS => {
                if self.items.iter().any(|i| i.id == w.0 as i32) {
                    self.choose(w.0 as i32);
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

const _: PCWSTR = PCWSTR::null();
const _: D2D1_LAYER_OPTIONS = D2D1_LAYER_OPTIONS_NONE;
const _: windows::Win32::Graphics::Direct2D::Common::D2D1_COMPOSITE_MODE = D2D1_COMPOSITE_MODE_SOURCE_OVER;
