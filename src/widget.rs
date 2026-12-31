//! The small window the shortcut opens: six capture buttons, video, a delay, and the settings folded underneath.
use crate::rules;
use crate::anim::{self, Level, Motion, Step, WM_FRAME};
use crate::app;
use crate::base::*;
use crate::capture::{Screen, screen_at, screens};
use crate::speak::{self, Kind, Part};
use crate::settings::{Home, Place, has_shortcut, key_name, set_shortcut, set_starts_with_windows, settings, starts_with_windows};
use crate::surface::*;
use crate::words::{S, l};
use crate::{Command, WM_SNIPT};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const NONE: i32 = 0;
pub const THEME: i32 = 1;
pub const LANGUAGE: i32 = 2;
pub const GEAR: i32 = 3;
pub const CLOSE: i32 = 4;
/// Six tiles, in the order of Command::Area onwards.
pub const TILE_FIRST: i32 = 10;
pub const VIDEO: i32 = 16;
/// 1080, 1440, 2160.
pub const LINES_FIRST: i32 = 17;
/// 0, 3 and 5 seconds.
pub const DELAY_FIRST: i32 = 20;
pub const RECENT: i32 = 25;
pub const REPLACE: i32 = 30;
pub const AREA_KEY: i32 = 31;
pub const WIDGET_KEY: i32 = 32;
pub const AFTER_TOOLS: i32 = 33;
pub const AFTER_COPY: i32 = 34;
pub const PNG: i32 = 35;
pub const JPG: i32 = 36;
pub const FOLDER: i32 = 37;
pub const START_LINK: i32 = 38;
pub const DESKTOP_LINK: i32 = 39;
pub const AUTO_UPDATE: i32 = 40;
pub const TEST_VERSIONS: i32 = 41;
pub const CHECK_UPDATE: i32 = 42;
pub const START_UP: i32 = 43;
pub const QUIT: i32 = 44;
pub const GLASS: i32 = 45;
pub const DONATE: i32 = 46;
/// To the page of the styles, and back from it.
pub const STYLE_PAGE: i32 = 47;
pub const STYLE_BACK: i32 = 48;
pub const UNIVERSAL: i32 = 49;
/// The styles, in the order every program offers them.
pub const STYLE_FIRST: i32 = 50;
/// The wheel of colours, how light they are on it, and back to the style's own colour.
pub const WHEEL: i32 = 58;
pub const LIGHTNESS: i32 = 59;
pub const OWN_COLOUR: i32 = 60;
/// As Windows, light, dark.
pub const SHADE_FIRST: i32 = 61;
/// The style from before the last choice.
pub const UNDO: i32 = 64;
/// The settings: kept in a file, brought back, or as in the beginning. The last two want a second press.
pub const BACKUP_SAVE: i32 = 65;
pub const BACKUP_BRING: i32 = 66;
pub const BACKUP_RESET: i32 = 67;
/// The styles someone made.
pub const MADE_FIRST: i32 = 68;
const IDS: usize = 68 + crate::style::MADE;
/// The timer that looks behind the menu again.
const GLASS_TIMER: usize = 7;

struct Tile {
    icon: Icon,
    name: S,
    tint: &'static Tint,
    command: Command,
    help: S,
}
static TILES: [Tile; 6] = [
    Tile { icon: Icon::Area, name: S::Area, tint: &BLUE, command: Command::Area, help: S::HelpArea },
    Tile { icon: Icon::Monitor, name: S::FullScreen, tint: &VIOLET, command: Command::FullScreen, help: S::HelpFull },
    Tile { icon: Icon::LongPage, name: S::LongPage, tint: &PINK, command: Command::LongPage, help: S::HelpPage },
    Tile { icon: Icon::ScanText, name: S::CopyText, tint: &CYAN, command: Command::CopyText, help: S::HelpText },
    Tile { icon: Icon::Pipette, name: S::PickColour, tint: &AMBER, command: Command::PickColour, help: S::HelpColour },
    Tile { icon: Icon::Again, name: S::SameArea, tint: &SLATE, command: Command::SameArea, help: S::HelpSame },
];

const WIDTH: f32 = 360.0;
const HEADER: f32 = 52.0;
const TILE: f32 = 50.0;
const VIDEO_ROW: f32 = 50.0;
const HELP: f32 = 40.0;
const DELAY: f32 = 48.0;
const ROW: f32 = 44.0;
const FOOTER: f32 = 42.0;
/// A line of one word and a switch, and the room between two groups of lines.
const SHORT: f32 = 38.0;
const APART: f32 = 7.0;
/// All lines of the settings: eleven of them, three short ones, five groups.
const SETTINGS: f32 = 11.0 * ROW + 3.0 * SHORT + 4.0 * APART;
const DISC: f32 = 124.0;
pub const DONATE_LINK: &str = "https://github.com/sponsors/zBashar";
const CLOSED: f32 = HEADER + 2.0 * TILE + VIDEO_ROW + HELP + DELAY;

pub struct Widget {
    pub hwnd: HWND,
    pub back: Surface,
    pub scale: f32,
    /// Is the settings menu unfolded?
    pub open: bool,
    /// The settings show the page of the styles.
    pub styles: bool,
    /// Which button waits for its second press.
    sure: i32,
    /// The wheel as it was drawn last: its size, how light it is, the picture.
    disc: Option<(i32, Image)>,
    /// Where on the wheel the colour was taken: a black one alone no longer says which colour it came from.
    spot: (f32, f32, f32),
    /// Is it next to the capture screen, or open on its own?
    pub beside: bool,
    /// What the capture screen is doing.
    pub mode: Command,
    pub screen: Screen,
    /// Always the bottom right to begin with. Dragging it lasts until it closes.
    pub home: Home,
    pub delay: i32,
    pub hot: i32,
    pub pressed: i32,
    pub focus: i32,
    pub recording: i32,
    pub zones: Vec<(Rect, i32)>,
    /// How lit each button is, and how far the settings have unfolded.
    glow: [Level; IDS],
    /// How far each switch has slid to "on", and how chosen each button is. Below zero: not drawn yet, so it starts where it belongs.
    slid: [Level; IDS],
    unfold: Level,
    motion: Motion,
    /// Leaving only until it is shown again, not for good.
    hiding: bool,
    /// What is behind the menu, blurred, and which part of the screen that is: enough for it folded and unfolded.
    glass: Option<crate::glass::Ground>,
    glass_area: Rect,
    /// The buttons drawn now lie on a piece they share.
    tracked: bool,
    /// Tells whether the screen behind has changed since.
    glass_mark: u64,
    /// Being carried by its header right now.
    dragged: bool,
    /// When the glass was last looked at while being carried.
    glass_at: f64,
}

/// The wheel of colours as a picture, always in its clearest colours, with nothing outside it. Drawn at half size: it has no edges but its own.
fn wheel_picture(side: i32) -> Image {
    let mut picture = Image::new(side, side);
    let half = side as f32 / 2.0;
    let small = (side / 2).max(1);
    let colours: Vec<u32> = (0..small * small)
        .map(|i| {
            let (x, y) = (((i % small) as f32 + 0.5) / small as f32 * 2.0 - 1.0, ((i / small) as f32 + 0.5) / small as f32 * 2.0 - 1.0);
            crate::colour::wheel(y.atan2(x) / std::f32::consts::TAU, x.hypot(y), 1.0)
        })
        .collect();
    for y in 0..side {
        for x in 0..side {
            let far = (x as f32 + 0.5 - half).hypot(y as f32 + 0.5 - half);
            let a = (half - far).clamp(0.0, 1.0);
            let c = colours[((y / 2).min(small - 1) * small + (x / 2).min(small - 1)) as usize];
            let part = |shift: u32| (((c >> shift & 255) as f32 * a) as u32) << shift;
            picture.px[(y * side + x) as usize] = ((a * 255.0) as u32) << 24 | part(16) | part(8) | part(0);
        }
    }
    picture
}

static WIDGET: Ui<Option<Box<Widget>>> = Ui::new(None);
static LEFT_AT: Ui<u64> = Ui::new(0); // when the user last clicked away from it

/// The name of a style. One that Dockt handed over before it was saved there has none yet.
fn called(name: &str) -> &str {
    if name.trim().is_empty() {
        l(S::Unnamed)
    } else if settings().arabic {
        crate::tongue::arabic(name)
    } else {
        name
    }
}

impl Widget {
    pub fn new(screen: Screen) -> Widget {
        Widget {
            hwnd: HWND::default(),
            back: Surface::default(),
            scale: 1.0,
            open: false,
            styles: false,
            sure: NONE,
            disc: None,
            spot: (0.0, 0.0, 1.0),
            beside: false,
            mode: Command::None,
            screen,
            home: Home::default(),
            delay: 0,
            hot: NONE,
            pressed: NONE,
            focus: NONE,
            recording: NONE,
            zones: Vec::new(),
            glow: [Level::at(0.0); IDS],
            slid: [Level::at(-1.0); IDS],
            unfold: Level::at(0.0),
            motion: Motion::default(),
            hiding: false,
            glass: None,
            glass_area: Rect::default(),
            tracked: false,
            glass_mark: 0,
            dragged: false,
            glass_at: 0.0,
        }
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    /// The size it has, or is on its way to.
    pub fn size(&self) -> Size {
        Size { w: self.px(WIDTH), h: self.px(CLOSED + if self.open { SETTINGS + FOOTER } else { 0.0 }) }
    }

    /// What is drawn: the settings too while they are still folding away.
    fn drawn(&self) -> Size {
        Size { w: self.px(WIDTH), h: self.px(CLOSED + if self.open || self.unfold.now > 0.0 { SETTINGS + FOOTER } else { 0.0 }) }
    }

    /// The size of the window at this very moment.
    fn shown(&self) -> Size {
        let closed = self.px(CLOSED);
        let open = self.px(CLOSED + SETTINGS + FOOTER);
        Size { w: self.px(WIDTH), h: closed + ((open - closed) as f32 * self.unfold.now).round() as i32 }
    }

    /// Everything is laid out left to right and flipped once here for Arabic.
    fn flip(&self, r: Rect) -> Rect {
        if !settings().arabic {
            return r;
        }
        let w = self.px(WIDTH);
        rect(w - r.right, r.top, w - r.left, r.bottom)
    }

    fn lit(&self, id: i32) -> f32 {
        self.glow.get(id as usize).map_or(0.0, |g| g.now)
    }

    // ---------------------------------------------------------------- controls

    fn ring(&self, r: Rect, id: i32) {
        if self.focus == id {
            self.back.ring(&self.flip(r).grow(self.px(2.0)), colours().accent_edge, 1.max(self.px(2.0)));
        }
    }

    /// 0 to 1: how far the switch or button `id` has come towards being on. It moves there over a few frames.
    fn towards(&mut self, id: i32, on: bool) -> f32 {
        let goal = if on { 1.0 } else { 0.0 };
        let Some(level) = self.slid.get_mut(id as usize) else { return goal };
        if level.now < 0.0 {
            level.jump(goal);
        } else if level.goal != goal {
            level.set(goal);
        }
        level.now
    }

    /// Most styles give way as soon as they are pressed, not only when they are let go.
    fn given(&self, at: Rect, held: bool) -> Rect {
        let press = crate::style::shape().motion.press;
        if !(held && press < 1.0 && anim::sliding()) {
            return at;
        }
        at.grow(-1.max((at.w().min(self.px(80.0)) as f32 * (1.0 - press) / 2.0).round() as i32))
    }

    /// Buttons that belong together share one piece in some styles: it is drawn first, and they lie on it bare.
    fn track(&mut self, area: Rect) {
        if crate::style::grouped() {
            self.back.cell(&self.flip(area), colours().panel);
            self.tracked = true;
        }
    }

    /// The picture of a tool, each style in its own way: in an inked box, on a coloured piece, or the lines alone.
    fn sign(&self, at: &Rect, icon: Icon, tint: &Tint, over: f32, chosen: bool) {
        use crate::kit::Shape;
        let c = colours();
        let size = 16.0 * self.scale * if anim::sliding() { 1.0 + 0.12 * over } else { 1.0 };
        match crate::style::shape().shape {
            Shape::Kashkool => {
                self.back.fill(at, anim::blend(c.ink, c.accent, over));
                self.back.fill(&at.grow(-1), anim::blend(tint.fill(), c.accent, over));
                self.back.draw(icon, at, size, anim::blend(tint.line(), c.accent_ink, over));
            }
            // white on a full colour, as Mac's settings have them
            Shape::Mac => {
                self.back.block_round(&at.grow(-self.px(1.0)), tint.full(), self.px(6.0) as f32);
                self.back.draw(icon, at, size, 0xFFFFFFFF);
            }
            Shape::Liquid | Shape::Aero => {
                self.back.cell(at, tint.fill());
                self.back.draw(icon, at, size, tint.line());
            }
            Shape::Frosted => {
                self.back.block_round(at, c.panel, at.h() as f32 / 2.0);
                self.back.draw(icon, at, size, if chosen { c.accent_ink } else { c.ink });
            }
            Shape::Windows => self.back.draw(icon, at, size * 1.15, if chosen { c.accent_ink } else { tint.line() }),
            Shape::Linux => self.back.draw(icon, at, size, if chosen { c.accent_ink } else { c.accent_text }),
            Shape::Clear => self.back.draw(icon, at, size * 1.15, if chosen { c.accent_ink } else { c.ink }),
        }
    }

    /// Where the first picture of a tool begins: what is seen of it stands at the edge everything else begins at.
    fn first_sign(&self) -> i32 {
        use crate::kit::Shape;
        let bare = match crate::style::shape().shape {
            Shape::Windows | Shape::Clear => 5.0,
            Shape::Linux => 6.0,
            _ => 0.0,
        };
        self.px(rules::EDGE - bare)
    }

    fn icon_button(&mut self, r: Rect, icon: Icon, id: i32, active: bool) {
        let c = colours();
        let at = self.flip(r);
        let held = self.hot == id && self.pressed == id;
        let on = self.towards(id, active).max(if held { 1.0 } else { 0.0 });
        self.back.cell(&self.given(at, held), anim::blend(anim::blend(c.panel, c.raise, self.lit(id)), c.accent, on));
        // held down, it gives a little under the finger
        self.back.draw_lit(icon, &at.shift(0, if held { self.px(1.0) } else { 0 }), 16.0 * self.scale, anim::blend(c.ink, c.accent_ink, on), self.lit(id));
        self.ring(r, id);
        self.zones.push((at, id));
    }

    fn button(&mut self, r: Rect, text: &str, id: i32, active: bool, face: Face) {
        let c = colours();
        let at = self.flip(r);
        let held = self.hot == id && self.pressed == id;
        let on = self.towards(id, active).max(if held { 1.0 } else { 0.0 });
        let ground = if self.tracked { c.clear } else { c.panel };
        self.back.cell(&self.given(at, held), anim::blend(anim::blend(ground, c.raise, self.lit(id)), anim::blend(c.accent, c.accent_ink, 0.1 * self.lit(id)), on));
        let up = if anim::sliding() && !held { -(self.lit(id) * self.px(1.0) as f32).round() as i32 } else { 0 };
        self.back.write(text, &at.grow(-self.px(4.0)).shift(0, if held { self.px(1.0) } else { up }), (if face == Face::Mono { 12.0 } else { 12.5 }) * self.scale, anim::blend(c.ink, c.accent_ink, on), Align::Centre, face, false);
        self.ring(r, id);
        self.zones.push((at, id));
    }

    /// A button with a picture before its word.
    fn picture_button(&mut self, r: Rect, icon: Icon, text: &str, id: i32) {
        self.button(r, "", id, false, Face::Ui);
        let ink = anim::blend(colours().ink, colours().accent_ink, if self.hot == id && self.pressed == id { 1.0 } else { 0.0 });
        let down = if self.hot == id && self.pressed == id { self.px(1.0) } else { 0 };
        let side = self.px(12.0);
        let picture = self.flip(bx(r.left + side, r.top, self.px(16.0), r.h()));
        self.back.draw(icon, &picture.shift(0, down), 16.0 * self.scale, ink);
        let from = r.left + side + self.px(16.0 + 6.0);
        let words = self.flip(bx(from, r.top, r.right - side + self.px(4.0) - from, r.h()));
        self.back.write(text, &words.shift(0, down), 12.5 * self.scale, ink, Align::Centre, Face::Ui, false);
    }

    /// Buttons that each do something of their own: apart from one another, unlike the ones to choose between, which are joined.
    fn apart(&mut self, area: Rect, all: &[(&str, i32, bool)]) {
        // drawn in the order they are read: the Tab key goes the same way
        let mut left = area.right - all.iter().map(|b| self.apart_width(&[b.0]) + self.px(6.0)).sum::<i32>() + self.px(6.0);
        for &(word, id, on) in all {
            let wide = self.apart_width(&[word]);
            self.button(bx(left, area.top, wide, area.h()), word, id, on, Face::Ui);
            left += wide + self.px(6.0);
        }
    }

    fn apart_width(&self, words: &[&str]) -> i32 {
        words.iter().map(|w| measure(w, rules::LABEL * self.scale, Face::Ui).w + self.px(16.0)).sum::<i32>() + self.px(6.0) * (words.len() as i32 - 1)
    }

    fn pair(&mut self, area: Rect, first: &str, second: &str, second_on: bool, first_id: i32, second_id: i32) {
        let a = measure(first, rules::LABEL * self.scale, Face::Ui).w + self.px(20.0);
        let b = measure(second, rules::LABEL * self.scale, Face::Ui).w + self.px(20.0);
        self.track(bx(area.right - a - b + 1, area.top, a + b - 1, area.h()));
        self.button(bx(area.right - a - b + 1, area.top, a, area.h()), first, first_id, !second_on, Face::Ui);
        self.button(bx(area.right - b, area.top, b, area.h()), second, second_id, second_on, Face::Ui);
        self.tracked = false;
    }

    /// Square, like everything on the site: an ink track with a block that turns orange when it is on.
    fn toggle(&mut self, area: Rect, on: bool, id: i32) {
        let c = colours();
        let track = bx(area.right - self.px(44.0), area.top + (area.h() - self.px(24.0)) / 2, self.px(44.0), self.px(24.0));
        let at = self.flip(track);
        // The block slides across, a little wider on the way, and the colour comes with it
        let t = self.towards(id, on);
        let across = if anim::sliding() { t } else if on { 1.0 } else { 0.0 }; // the colour may fade; the block travels only if Windows lets things move
        self.back.cell(&at, anim::blend(anim::blend(if c.bg == 0 { c.panel } else { c.bg }, c.raise, self.lit(id)), c.accent, t));
        if c.line >> 24 < 0x60 {
            // a switch that is off is still seen as a switch, also in the styles without lines
            self.back.ring(&at, anim::blend(c.muted & 0xFFFFFF | 0x90000000, c.accent & 0xFFFFFF, t), 1.max(self.px(1.0)));
        }
        let knob = self.px(16.0);
        let inset = (track.h() - knob) / 2;
        let stretch = (self.px(4.0) as f32 * (1.0 - (2.0 * across - 1.0).abs())).round() as i32;
        let left = anim::mix((track.left + inset) as f32, (track.right - inset - knob) as f32, across).round() as i32 - stretch / 2;
        self.back.block(&self.flip(bx(left, track.top + inset, knob + stretch, knob)), anim::blend(c.muted, c.accent_ink, t));
        self.ring(track, id);
    }

    /// The next group of lines begins: a little room, with a line in it. Within a group there is none.
    fn group(&mut self, y: &mut i32) {
        self.back.fill(&bx(self.px(rules::EDGE), *y + self.px(APART / 2.0), self.px(WIDTH - 2.0 * rules::EDGE), 1), colours().soft);
        *y += self.px(APART);
    }

    /// One line of the settings. Gives back where its control goes.
    fn row(&mut self, y: &mut i32, label: S, note: Option<&str>, id: i32, control_width: i32) -> Rect {
        self.line(y, ROW, label, note, id, control_width)
    }

    fn line(&mut self, y: &mut i32, high: f32, label: S, note: Option<&str>, id: i32, control_width: i32) -> Rect {
        let c = colours();
        let row = bx(0, *y, self.px(WIDTH), self.px(high));
        self.back.film(&row, self.px(3.0));
        if id != NONE {
            let lit = self.lit(id);
            if lit > 0.0 {
                self.back.wash(&bx(1, *y, row.w() - 2, row.h()), anim::blend(c.clear, c.raise, lit), self.px(4.0) - 1);
            }
        }
        let text = self.flip(rect(self.px(rules::EDGE), *y, row.right - self.px(24.0) - if control_width != 0 { control_width } else { self.px(44.0) }, row.bottom));
        let side = if settings().arabic { Align::Right } else { Align::Left };
        if let Some(note) = note {
            self.back.say(l(label), &rect(text.left, *y + self.px(4.0), text.right, *y + self.px(24.0)), rules::BODY * self.scale, c.ink, side);
            self.back.say(note, &rect(text.left, *y + self.px(22.0), text.right, *y + self.px(40.0)), rules::LABEL * self.scale, c.muted, side);
        } else {
            self.back.say(l(label), &text, rules::BODY * self.scale, c.ink, side);
        }
        if id != NONE {
            self.zones.push((row, id)); // the whole row works, not just the switch
        }
        let around = self.px((high - 28.0) / 2.0);
        let control = rect(self.px(rules::EDGE), *y + around, row.right - self.px(rules::EDGE), row.bottom - around);
        *y += self.px(high);
        control
    }

    // ---------------------------------------------------------------- drawing

    pub fn render(&mut self) {
        let c = colours();
        let size = self.drawn();
        if !self.back.create(size.w, size.h) {
            return;
        }
        self.zones.clear();
        let scale = self.scale;
        let arabic = settings().arabic;
        self.back.begin(None);
        if crate::glass::on() && self.glass.is_none() {
            self.take_glass();
        }
        self.back.ground(None, c.ground, scale); // under it all, wherever the glass does not reach
        // the glass is as large as what shows of the menu now, though the rest of it is drawn already
        let shown = if self.hwnd.is_invalid() { size } else { self.shown() };
        let origin = place_at_home(&self.home, shown, &self.screen);
        if let Some(glass) = self.glass.as_mut().filter(|_| crate::glass::on()) {
            glass.lay(&self.back, point(origin.left - self.glass_area.left, origin.top - self.glass_area.top), shown, scale);
        }
        crate::glass::outline(self.hwnd, shown, scale);
        let liquid = crate::glass::liquid();
        let loose = crate::style::loose();
        let inset = self.px(if crate::style::look().gloss > 0.0 { 8.0 } else { 4.0 });

        // Header, on graph paper
        let header = self.px(HEADER);
        self.back.paper(&bx(0, 0, size.w, header), scale);
        self.back.page(&rect(0, header, size.w, shown.h.max(self.px(CLOSED))), scale);
        self.back.film(&bx(0, 0, size.w, header), self.px(4.0));
        let mark_height = (17.0 * scale).round();
        let mark_width = 152.0 * mark_height / 32.0;
        self.back.wordmark(if arabic { size.w as f32 - rules::EDGE * scale - mark_width } else { rules::EDGE * scale }, ((header as f32 - mark_height) / 2.0).round(), mark_height, c.ink);
        let side = self.px(30.0);
        let top = (header - side) / 2;
        let gap = self.px(6.0);
        let mut x = size.w - self.px(rules::EDGE) - side;
        self.icon_button(bx(x, top, side, side), Icon::Close, CLOSE, false);
        x -= side + gap;
        self.icon_button(bx(x, top, side, side), Icon::Sliders, GEAR, self.open);
        x -= side + gap;
        self.icon_button(bx(x, top, side, side), Icon::History, RECENT, false);
        let wide = self.px(if arabic { 30.0 } else { 40.0 });
        x -= wide + gap;
        self.button(bx(x, top, wide, side), if arabic { "EN" } else { "عربي" }, LANGUAGE, false, Face::Ui);
        x -= side + gap;
        self.icon_button(bx(x, top, side, side), if settings().dark { Icon::Sun } else { Icon::Moon }, THEME, false);
        self.zones.reverse(); // laid out from the end; the Tab key goes as one reads
        self.back.fill(&bx(0, header - 1, size.w, 1), c.rule);

        // Six tiles
        // each column is as wide as its words ask, with the same room between them; the first picture and the last word end
        // where the name above and the switches below do
        let (sign, space, first) = (self.px(28.0), self.px(6.0), self.first_sign());
        let mut columns = [0; 3];
        for (i, tile) in TILES.iter().enumerate() {
            columns[i % 3] = columns[i % 3].max(sign + space + measure(l(tile.name), rules::LABEL * scale, Face::Ui).w);
        }
        let between = (size.w - first - self.px(rules::EDGE) - columns.iter().sum::<i32>()) / 2;
        let begins = [first, first + columns[0] + between, first + columns[0] + columns[1] + 2 * between];
        let ends = [begins[1] - between / 2, begins[2] - between / 2, size.w];
        let tile_height = self.px(TILE);
        let start = if arabic { Align::Right } else { Align::Left };
        for (i, tile) in TILES.iter().enumerate() {
            let column = i as i32 % 3;
            let left = if column == 0 { 0 } else { ends[column as usize - 1] };
            let y = header + i as i32 / 3 * tile_height;
            let cell = rect(left, y, ends[column as usize], y + tile_height);
            let at = self.flip(cell);
            let id = TILE_FIRST + i as i32;
            let lit = self.beside && self.mode == tile.command;
            let over = if lit { 0.0 } else { self.lit(id).max(if self.focus == id { 1.0 } else { 0.0 }) };
            if lit {
                self.back.wash(&at, c.accent, inset);
            } else if over > 0.0 {
                self.back.wash(&at, anim::blend(c.clear, c.raise, over), inset);
            }
            if !lit {
                self.back.film(&at, self.px(3.0));
            }
            let icon = self.flip(bx(begins[column as usize], y + (tile_height - sign) / 2, sign, sign));
            self.sign(&icon, tile.icon, tile.tint, over, lit);
            let lean = if anim::sliding() { (over * self.px(2.0) as f32).round() as i32 } else { 0 };
            self.back.write(l(tile.name), &self.flip(rect(begins[column as usize] + sign + space + lean, y, cell.right - self.px(4.0), y + tile_height)), rules::LABEL * scale, if lit { c.accent_ink } else { c.ink }, start, Face::Ui, true);
            if column != 0 && !loose {
                self.back.fill(&self.flip(bx(left, y, 1, tile_height)), c.rule);
            }
            if !loose || i > 2 {
                self.back.fill(&bx(0, y + tile_height - 1, size.w, 1), c.rule);
            }
            self.zones.push((at, id));
        }

        // Video, with its resolution right beside it
        let mut y = header + 2 * tile_height;
        let video_height = self.px(VIDEO_ROW);
        {
            let row = bx(0, y, size.w, video_height);
            let rolling = !crate::recordbar::recorder_window().is_invalid();
            let chosen = self.beside && self.mode == Command::Video;
            let over = if chosen { 0.0 } else { self.lit(VIDEO).max(if self.focus == VIDEO { 1.0 } else { 0.0 }) };
            if chosen {
                self.back.wash(&rect(1, row.top, row.right - 1, row.bottom - 1), c.accent, inset - 1);
            } else if over > 0.0 {
                self.back.wash(&rect(1, row.top, row.right - 1, row.bottom - 1), anim::blend(c.clear, c.raise, over), inset - 1);
            }
            if !chosen {
                self.back.film(&row, inset - 1);
            }
            self.zones.push((row, VIDEO));
            let icon = self.flip(bx(first, y + (video_height - self.px(28.0)) / 2, self.px(28.0), self.px(28.0)));
            let lit = if chosen { 0.0 } else if rolling { 1.0 } else { over };
            self.sign(&icon, if rolling { Icon::StopSquare } else { Icon::Video }, &ORANGE, lit, chosen);
            const LINES: [i32; 3] = [1080, 1440, 2160];
            let using = crate::video::video_lines(&self.screen);
            let names = LINES.map(|n| format!("{n}p"));
            let widths = [0, 1, 2].map(|i| measure(&names[i], rules::LABEL * scale, Face::Ui).w + self.px(16.0));
            let total = widths.iter().sum::<i32>() - 2;
            let height = self.px(26.0);
            let mut left = size.w - self.px(rules::EDGE) - total;
            self.back.say(l(if rolling { S::StopRecording } else { S::RecordVideo }), &self.flip(rect(first + sign + space, y + self.px(6.0), left - self.px(6.0), y + self.px(27.0))), rules::LABEL * scale, if chosen { c.accent_ink } else { c.ink }, start);
            self.back.say(if settings().replace_snipping_tool { "Win+Shift+R" } else { "MP4, 60 fps" }, &self.flip(rect(first + sign + space, y + self.px(25.0), left - self.px(6.0), y + self.px(43.0))), rules::LABEL * scale, if chosen { c.accent_ink } else { c.muted }, start);
            if chosen {
                // on the filled row the choices get a ground of their own, to be read on
                self.back.block(&self.flip(bx(left, y + (video_height - height) / 2, total, height)), plate());
            }
            self.track(bx(left, y + (video_height - height) / 2, total, height));
            for i in 0..3 {
                let cell = bx(left, y + (video_height - height) / 2, widths[i], height);
                self.button(cell, &names[i], LINES_FIRST + i as i32, using == LINES[i], Face::Ui);
                if chosen && using == LINES[i] {
                    self.back.wash(&self.flip(cell), c.ink, 0); // orange on orange would not show
                    self.back.say(&names[i], &self.flip(cell).grow(-self.px(4.0)), rules::LABEL * scale, if luminance(c.ink) > 0.5 { 0xFF070707 } else { 0xFFF2F2EE }, Align::Centre);
                }
                left += widths[i] - 1;
            }
            self.tracked = false;
            y += video_height;
            self.back.fill(&bx(0, y - 1, size.w, 1), c.rule);
        }

        // One plain sentence about the button under the pointer, or about what the capture screen is doing now
        {
            let mut help = S::HelpNone;
            for tile in &TILES {
                if self.beside && self.mode == tile.command {
                    help = tile.help;
                }
            }
            if self.beside && self.mode == Command::Video {
                help = S::HelpVideo;
            }
            let about = if self.hot != NONE { self.hot } else { self.focus };
            if (TILE_FIRST..TILE_FIRST + 6).contains(&about) {
                help = TILES[(about - TILE_FIRST) as usize].help;
            }
            if about == RECENT {
                help = S::HelpHistory;
            }
            if about == VIDEO || (LINES_FIRST..LINES_FIRST + 3).contains(&about) {
                help = S::HelpVideo;
            }
            let help_height = self.px(HELP);
            self.back.fill(&bx(1, y, size.w - 2, help_height - 1), c.bg);
            self.back.film(&bx(0, y, size.w, help_height), self.px(3.0));
            self.back.write(l(help), &rect(self.px(rules::EDGE), y, size.w - self.px(rules::EDGE), y + help_height - 1), rules::LABEL * scale, c.ink, start, Face::Ui, true);
            y += help_height;
            self.back.fill(&bx(0, y - 1, size.w, 1), c.rule);
        }

        // Delay
        let delay_height = self.px(DELAY);
        let up = if liquid { self.px(4.0) } else { 0 };
        self.back.film(&bx(0, y, size.w, delay_height), self.px(3.0));
        self.back.say(l(S::Delay), &self.flip(rect(self.px(rules::EDGE), y + self.px(5.0) - up, self.px(140.0), y + self.px(26.0) - up)), rules::BODY * scale, c.ink, start);
        self.back.say(l(S::DelayNote), &self.flip(rect(self.px(rules::EDGE), y + self.px(24.0) - up, size.w - self.px(150.0), y + self.px(42.0) - up)), rules::LABEL * scale, c.muted, start);
        let none = measure(l(S::Now), rules::LABEL * scale, Face::Ui).w + self.px(20.0);
        let each = self.px(40.0);
        let h = self.px(26.0);
        let left = size.w - self.px(rules::EDGE) - none - 2 * each + 2;
        let by = y + (delay_height - h) / 2 - up;
        self.track(bx(left, by, none + 2 * each - 2, h));
        self.button(bx(left, by, none, h), l(S::Now), DELAY_FIRST, self.delay == 0, Face::Ui);
        self.button(bx(left + none - 1, by, each, h), if arabic { "3 ث" } else { "3 s" }, DELAY_FIRST + 1, self.delay == 3, Face::Ui);
        self.button(bx(left + none + each - 2, by, each, h), if arabic { "5 ث" } else { "5 s" }, DELAY_FIRST + 2, self.delay == 5, Face::Ui);
        self.tracked = false;
        y += delay_height;

        if size.h > self.px(CLOSED) && self.styles {
            self.back.fill(&bx(0, y - 1, size.w, 1), c.rule);
            self.style_page(y);
        } else if size.h > self.px(CLOSED) {
            self.back.fill(&bx(0, y - 1, size.w, 1), c.rule);
            let s = settings().clone();
            // what taking a snip does; where it goes; how Snipt looks and starts; its versions; the rest
            let trouble = |value: u32| app::hotkey_failed(value).then(|| l(S::KeyTaken));
            let a = self.row(&mut y, S::Replace, Some(l(S::ReplaceNote)), REPLACE, 0);
            self.toggle(a, s.replace_snipping_tool, REPLACE);
            for (label, value, id) in [(S::CaptureKey, s.area_key, AREA_KEY), (S::WidgetKey, s.widget_key, WIDGET_KEY)] {
                let a = self.row(&mut y, label, trouble(value), NONE, 0);
                let now = self.recording == id;
                let text = if now { l(S::PressKeys).to_string() } else { key_name(value) };
                let width = self.px(96.0).max(measure(&text, rules::LABEL * scale, Face::Ui).w + self.px(20.0));
                self.button(bx(a.right - width, a.top, width, a.h()), &text, id, now, if !now && value != 0 { Face::Mono } else { Face::Ui });
            }
            let a = self.row(&mut y, S::AfterSelecting, Some(l(if s.copy_right_away { S::CtrlTools } else { S::CtrlCopies })), NONE, 0);
            self.pair(a, l(S::CopyNow), l(S::ShowTools), !s.copy_right_away, AFTER_COPY, AFTER_TOOLS);
            self.group(&mut y);
            let a = self.row(&mut y, S::SaveAs, Some(l(S::SaveAsNote)), NONE, 0);
            self.pair(a, "PNG", "JPG", s.jpg, PNG, JPG);
            let change = measure(l(S::Change), rules::LABEL * scale, Face::Ui).w + self.px(24.0);
            let mut name: &str = &s.folder; // drop leading folders until it fits: the end of a path says the most
            while measure(name, rules::LABEL * scale, Face::Ui).w > size.w - change - self.px(38.0) {
                let begins = name.find(|ch| ch != '\\').unwrap_or(name.len());
                let Some(slash) = name[begins..].find('\\') else { break };
                name = &name[begins + slash + 1..];
            }
            let a = self.row(&mut y, S::Folder, Some(name), NONE, change);
            self.button(bx(a.right - change, a.top, change, a.h()), l(S::Change), FOLDER, false, Face::Ui);
            self.group(&mut y);
            // The style has a page of its own
            let own = crate::style::own().clone();
            let name = format!("{}  {}", called(own.style().name), if arabic { "\u{2039}" } else { "\u{203A}" });
            let wide = self.px(96.0).max(measure(&name, rules::LABEL * scale, Face::Ui).w + self.px(24.0));
            let a = self.row(&mut y, S::Style, Some(l(if own.follow { S::StyleShared } else { S::StyleOwn })), NONE, wide);
            self.button(bx(a.right - wide, a.top, wide, a.h()), &name, STYLE_PAGE, false, Face::Ui);
            let a = self.line(&mut y, SHORT, S::StartWithWindows, None, START_UP, 0);
            self.toggle(a, starts_with_windows(), START_UP);
            // two separate switches: each is lit while its shortcut exists
            let (one, two) = (l(S::StartMenu), l(S::Desktop));
            let all = self.apart_width(&[one, two]);
            let a = self.line(&mut y, SHORT, S::AddShortcut, None, NONE, all);
            self.apart(a, &[(one, START_LINK, has_shortcut(Place::StartMenu)), (two, DESKTOP_LINK, has_shortcut(Place::Desktop))]);
            self.group(&mut y);
            // which version this is, and a newer one, all in this line
            let (ready, looking) = (app::update_is_ready(), app::update_is_coming());
            let act = l(if ready { S::Restart } else { S::CheckNow });
            let act_width = self.px(96.0).max(measure(act, rules::LABEL * scale, Face::Ui).w + self.px(20.0));
            let a = self.row(&mut y, S::CheckUpdates, Some(&app::update_note()), NONE, act_width);
            let at = bx(a.right - act_width, a.top, act_width, a.h());
            if looking {
                self.back.cell(&self.flip(at), c.panel);
                self.back.draw_turned(Icon::Again, &self.flip(at), 16.0 * scale, c.ink, if anim::sliding() { (ticks() % 1000) as f32 * -0.36 } else { 0.0 });
                if !self.hwnd.is_invalid() && anim::moving() {
                    anim::want_frames(self.hwnd);
                }
            } else {
                self.button(at, act, CHECK_UPDATE, ready, Face::Ui);
            }
            let a = self.line(&mut y, SHORT, S::AutoUpdate, None, AUTO_UPDATE, 0);
            self.toggle(a, s.auto_update, AUTO_UPDATE);
            let a = self.row(&mut y, S::TestVersions, Some(l(S::TestVersionsNote)), TEST_VERSIONS, 0);
            self.toggle(a, s.test_versions, TEST_VERSIONS);
            self.group(&mut y);
            let note = match self.sure { BACKUP_BRING => S::AgainBring, BACKUP_RESET => S::AgainReset, _ => S::BackupNote };
            let words = [S::BackupSave, S::BackupBring, S::BackupReset].map(l);
            let all = self.apart_width(&words);
            let a = self.row(&mut y, S::Backup, Some(l(note)), NONE, all);
            self.apart(a, &[(words[0], BACKUP_SAVE, false), (words[1], BACKUP_BRING, self.sure == BACKUP_BRING), (words[2], BACKUP_RESET, self.sure == BACKUP_RESET)]);
            // quiet: one row at the very end, nothing that pops up or reminds
            let donate = measure(l(S::Donate), 12.5 * scale, Face::Ui).w + self.px(12.0 + 16.0 + 6.0 + 12.0);
            let a = self.row(&mut y, S::Support, Some(l(S::SupportNote)), NONE, donate);
            self.picture_button(bx(a.right - donate, a.top, donate, a.h()), Icon::Tea, l(S::Donate), DONATE);
            // Quit
            let quit = bx(0, y, size.w, size.h - y);
            let over = self.lit(QUIT).max(if self.focus == QUIT { 1.0 } else { 0.0 });
            self.back.wash(&quit, anim::blend(c.strong, c.accent, over), self.px(8.0));
            self.back.say(l(S::Quit), &quit, rules::BODY * scale, anim::blend(c.on_strong, c.accent_ink, over), Align::Centre);
            self.zones.push((quit, QUIT));
        }
        self.back.edge(scale);
        self.back.end();
        if speak::asked() && !self.hwnd.is_invalid() {
            speak::note(self.hwnd, self.parts());
        }
        if !self.hwnd.is_invalid() && self.slid.iter().any(|l| !l.resting()) {
            anim::want_frames(self.hwnd);
        }
    }

    /// The styles, each drawn small in its own way, then the colour, light or dark, and all apps at once.
    fn style_page(&mut self, mut y: i32) {
        let scale = self.scale;
        let arabic = settings().arabic;
        let start = if arabic { Align::Right } else { Align::Left };
        let own = crate::style::own().clone();
        let (edge, gap) = (self.px(rules::EDGE), self.px(8.0));
        let wide = self.px(WIDTH);
        // back, and what this page is
        let top = bx(0, y, wide, self.px(ROW));
        self.back.film(&top, self.px(3.0));
        let side = self.px(28.0);
        self.button(bx(edge, y + (top.h() - side) / 2, side, side), if arabic { "\u{203A}" } else { "\u{2039}" }, STYLE_BACK, false, Face::Ui);
        self.back.say(l(S::Style), &self.flip(rect(edge + side + self.px(10.0), y, wide - edge, y + top.h())), rules::TITLE * scale, colours().ink, start);
        if crate::style::before().is_some() {
            let word = l(S::Undo);
            let all = measure(word, rules::LABEL * scale, Face::Ui).w + self.px(24.0);
            self.button(bx(wide - edge - all, y + (top.h() - side) / 2, all, side), word, UNDO, false, Face::Ui);
        }
        y += top.h() + self.px(4.0);

        let (card, high) = ((wide - 2 * edge - 3 * gap) / 4, self.px(70.0));
        for i in 0..crate::kit::STYLES.len() as i32 {
            let r = bx(edge + i % 4 * (card + gap), y + i / 4 * (high + gap), card, high);
            let name = crate::kit::STYLES[i as usize].name;
            self.style_card(r, STYLE_FIRST + i, &crate::style::one_of(name), own.worn().is_none() && own.look == name);
        }
        y += 2 * (high + gap) + self.px(4.0);

        // and the ones someone made, in Dockt or taken from another program
        let made = crate::style::made();
        if !made.is_empty() {
            let line = bx(0, y, wide, self.px(26.0));
            self.back.film(&line, self.px(3.0));
            self.back.say(l(S::YourStyles), &self.flip(bx(edge, y, wide - 2 * edge, self.px(22.0))), rules::LABEL * scale, colours().muted, start);
            y += self.px(26.0);
            for (i, one) in made.iter().enumerate() {
                let i = i as i32;
                let mut its = crate::kit::Own::default();
                its.chose_made(one, false);
                let chosen = own.worn().is_some_and(|w| w.name == one.name);
                self.style_card(bx(edge + i % 4 * (card + gap), y + i / 4 * (high + gap), card, high), MADE_FIRST + i, &its, chosen);
            }
            y += (made.len() as i32 + 3) / 4 * (high + gap) + self.px(4.0);
        }

        // the wheel, and beside it what goes with it
        let c = colours();
        let disc = self.px(DISC);
        self.back.film(&bx(0, y - self.px(4.0), wide, disc + self.px(8.0)), self.px(3.0));
        let (turn, out, light) = self.spot();
        if self.disc.as_ref().is_none_or(|d| d.0 != disc) {
            self.disc = Some((disc, wheel_picture(disc)));
        }
        let at = self.flip(bx(edge, y, disc, disc));
        if let Some((_, picture)) = &self.disc {
            self.back.draw_sheet(picture, &at);
        }
        let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
        let reach = disc as f32 / 2.0 - self.px(9.0) as f32;
        let (kx, ky) = ((at.left + disc / 2) as f32 + cos * out * reach, (at.top + disc / 2) as f32 + sin * out * reach);
        self.knob(kx as i32, ky as i32, 0xFF000000 | crate::style::look().accent);
        self.ring(bx(edge, y, disc, disc), WHEEL);
        self.zones.push((at, WHEEL));

        let left = edge + disc + self.px(16.0);
        let room = wide - edge - left;
        self.back.say(l(S::TheColour), &self.flip(bx(left, y, room, self.px(20.0))), rules::BODY * scale, c.ink, start);
        self.back.write(l(S::ColourNote), &self.flip(bx(left, y + self.px(20.0), room, self.px(36.0))), rules::LABEL * scale, c.muted, start, Face::Ui, true);
        // from dark to light, in the colour itself
        let bar = bx(left, y + self.px(66.0), room, self.px(12.0));
        let steps = 24;
        for i in 0..steps {
            let piece = rect(bar.left + bar.w() * i / steps, bar.top, bar.left + bar.w() * (i + 1) / steps, bar.bottom);
            self.back.fill(&self.flip(piece), 0xFF000000 | crate::colour::wheel(turn, out, (i as f32 + 0.5) / steps as f32));
        }
        let grip = self.flip(bx(bar.left + (bar.w() as f32 * light) as i32, bar.top, 1, bar.h()));
        self.knob(grip.left, (bar.top + bar.bottom) / 2, 0xFF000000 | crate::style::look().accent);
        self.ring(bar, LIGHTNESS);
        self.zones.push((self.flip(bar.grow(self.px(8.0))), LIGHTNESS));
        if own.colour.is_some() {
            let word = l(S::OwnColour);
            let button = (measure(word, rules::LABEL * scale, Face::Ui).w + self.px(24.0)).min(room);
            self.button(bx(left, y + disc - self.px(28.0), button, self.px(28.0)), word, OWN_COLOUR, false, Face::Ui);
        }
        y += disc + self.px(8.0);

        // light or dark
        let words = [S::AsWindows, S::Light, S::Dark].map(l);
        let widths = words.map(|w| measure(w, rules::LABEL * scale, Face::Ui).w + self.px(20.0));
        let total = widths.iter().sum::<i32>() - 2;
        let a = self.row(&mut y, S::Shade, None, NONE, total);
        let mut x = a.right - total;
        self.track(bx(x, a.top, total, a.h()));
        for (i, word) in words.into_iter().enumerate() {
            self.button(bx(x, a.top, widths[i], a.h()), word, SHADE_FIRST + i as i32, own.dark == [None, Some(false), Some(true)][i], Face::Ui);
            x += widths[i] - 1;
        }
        self.tracked = false;
        let all = measure(l(S::MakeUniversal), rules::LABEL * scale, Face::Ui).w + self.px(24.0);
        let a = self.row(&mut y, S::AllApps, Some(l(S::AllAppsNote)), NONE, all);
        self.button(bx(a.right - all, a.top, all, a.h()), l(S::MakeUniversal), UNIVERSAL, false, Face::Ui);
    }

    /// The round grip on the wheel and on the bar beside it.
    fn knob(&self, x: i32, y: i32, colour: Argb) {
        for (reach, colour) in [(9.0, 0xFF1A1A1A), (8.0, 0xFFFFFFFF), (6.0, colour)] {
            let r = self.px(reach);
            self.back.block_round(&bx(x - r, y - r, 2 * r, 2 * r), colour, r as f32);
        }
    }

    /// One style, small: its ground, corners, line, letters and colour.
    fn style_card(&mut self, r: Rect, id: i32, own: &crate::kit::Own, chosen: bool) {
        let (at, scale) = (self.flip(r), self.scale);
        let name = r.bottom - self.px(20.0);
        let tile = rect(at.left, at.top, at.right, name);
        let look = crate::style::look_of(own);
        let (wide, high) = (tile.w() as f32 / scale, tile.h() as f32 / scale);
        let (all, letters) = crate::little::picture(own, &look, wide, high);
        let (w, h, px) = crate::little::paint(&all, wide, high, scale);
        let mut picture = Image::new(w as i32, h as i32);
        picture.px = px;
        let c = colours();
        let lit = self.lit(id);
        // the line around it: thick around the one that is worn and the one the keyboard is on
        let (line, thick) = if chosen { (c.accent_edge, 2.0) } else if self.focus == id { (c.ink, 2.0) } else { (anim::blend(c.line, c.ink, lit), 1.0) };
        let t = self.px(thick).max(1);
        self.back.fill(&tile.grow(t), line);
        self.back.draw_image(&picture, &tile);
        let aa = rect(tile.left + (letters.x * scale) as i32, tile.top + ((letters.y - letters.size * 1.2) * scale) as i32, tile.right, tile.top + ((letters.y + letters.size * 0.4) * scale) as i32);
        self.back.write("Aa", &aa, letters.size * scale, 0xFF000000 | letters.ink, Align::Left, if letters.mono { Face::Mono } else { Face::Ui }, false);
        let words = called(if own.worn().is_some() { own.style().name } else { &own.look }).to_string() + if chosen { " \u{2713}" } else { "" };
        self.back.write(&words, &rect(at.left - self.px(3.0), name, at.right + self.px(3.0), at.bottom), 12.0 * scale, if chosen || lit > 0.5 { c.ink } else { c.muted }, Align::Centre, Face::Ui, false);
        self.zones.push((at, id));
    }

    /// Where the colour lies on the wheel and on the bar beside it. The bar starts full while the style has its own colour.
    fn spot(&self) -> (f32, f32, f32) {
        let accent = crate::style::look().accent & 0xFFFFFF;
        let (turn, out, light) = self.spot;
        if crate::style::own().colour.is_none() {
            let (turn, out, _) = crate::colour::place(accent);
            (turn, out, 1.0)
        } else if crate::colour::wheel(turn, out, light) == accent {
            self.spot
        } else {
            crate::colour::place(accent)
        }
    }

    /// The colour under the pointer, on the wheel or on the bar beside it, taken while it is pulled.
    fn pick(&mut self, p: Point) {
        let Some((zone, _)) = self.zones.iter().find(|z| z.1 == self.pressed).copied() else { return };
        let (turn, out, light) = self.spot();
        let next = if self.pressed == WHEEL {
            let reach = zone.w() as f32 / 2.0;
            let (x, y) = ((p.x - zone.left) as f32 - reach, (p.y - zone.top) as f32 - reach);
            // the clear colour, if the last one was nearly black
            (y.atan2(x) / std::f32::consts::TAU, x.hypot(y) / (reach - self.px(9.0) as f32), if light < 0.15 { 1.0 } else { light })
        } else {
            let bar = zone.grow(-self.px(8.0));
            let along = (p.x - bar.left) as f32 / bar.w().max(1) as f32;
            (turn, out, if settings().arabic { 1.0 - along } else { along })
        };
        self.wear(next);
    }

    fn wear(&mut self, (turn, out, light): (f32, f32, f32)) {
        self.spot = (turn.rem_euclid(1.0), out.clamp(0.0, 1.0), light.clamp(0.0, 1.0));
        let colour = crate::colour::wheel(turn, out, light);
        let own = crate::style::own().clone();
        if own.colour != Some(colour) {
            crate::style::pull(colour);
            self.refresh();
        }
    }

    /// The same from the keyboard: around and outwards on the wheel, along on the bar.
    fn nudge(&mut self, vk: VIRTUAL_KEY) {
        let (turn, out, light) = self.spot();
        let along = if vk == VK_RIGHT || vk == VK_UP { 1.0 } else { -1.0 };
        let colour = if self.focus == LIGHTNESS {
            (turn, out, light + along * 0.05)
        } else if vk == VK_UP || vk == VK_DOWN {
            (turn, out + along * 0.08, light)
        } else {
            (turn + along / 36.0, out.max(0.3), light)
        };
        self.wear(colour);
        settings().save();
        app::look_changed();
    }

    /// The same for whoever cannot see it: what can be pressed, how it is called, and whether it is on.
    pub fn parts(&self) -> Vec<Part> {
        let s = settings();
        let own = crate::style::own();
        let comma = if s.arabic { "،" } else { "," };
        let of = |label: S, word: &str| format!("{}: {word}", l(label));
        let key = |label: S, value: u32, id: i32| of(label, &if self.recording == id { l(S::PressKeys).to_string() } else { key_name(value) });
        let again = |word: S, id: i32, more: S| if self.sure == id { of(word, l(more)) } else { of(S::Backup, l(word)) };
        let (button, choice, switch) = (Kind::Button, Kind::Choice, Kind::Switch);
        let percent = |v: f32| format!("{} %", (v * 100.0).round() as i32);
        self.zones
            .iter()
            .map(|&(place, id)| {
                let mut says = String::new();
                let (kind, name, on) = match id {
                    THEME => (switch, l(S::Dark).into(), s.dark),
                    LANGUAGE => (button, if s.arabic { "English" } else { "العربية" }.into(), false),
                    GEAR => (switch, l(S::Settings).into(), self.open),
                    CLOSE => (button, l(S::Close).into(), false),
                    RECENT => (button, l(S::RecentSnips).into(), false),
                    VIDEO => (button, l(if crate::recordbar::recorder_window().is_invalid() { S::RecordVideo } else { S::StopRecording }).into(), self.beside && self.mode == Command::Video),
                    REPLACE => (switch, l(S::Replace).into(), s.replace_snipping_tool),
                    AREA_KEY => (button, key(S::CaptureKey, s.area_key, id), false),
                    WIDGET_KEY => (button, key(S::WidgetKey, s.widget_key, id), false),
                    AFTER_COPY => (choice, of(S::AfterSelecting, l(S::CopyNow)), s.copy_right_away),
                    AFTER_TOOLS => (choice, of(S::AfterSelecting, l(S::ShowTools)), !s.copy_right_away),
                    PNG => (choice, of(S::SaveAs, "PNG"), !s.jpg),
                    JPG => (choice, of(S::SaveAs, "JPG"), s.jpg),
                    FOLDER => (button, format!("{}{comma} {}", of(S::Folder, &s.folder), l(S::Change)), false),
                    STYLE_PAGE => (button, of(S::Style, called(own.style().name)), false),
                    START_UP => (switch, l(S::StartWithWindows).into(), starts_with_windows()),
                    START_LINK => (switch, of(S::AddShortcut, l(S::StartMenu)), has_shortcut(Place::StartMenu)),
                    DESKTOP_LINK => (switch, of(S::AddShortcut, l(S::Desktop)), has_shortcut(Place::Desktop)),
                    CHECK_UPDATE => (button, format!("{}{comma} {}", l(if app::update_is_ready() { S::Restart } else { S::CheckNow }), app::update_note()), false),
                    AUTO_UPDATE => (switch, l(S::AutoUpdate).into(), s.auto_update),
                    TEST_VERSIONS => (switch, l(S::TestVersions).into(), s.test_versions),
                    BACKUP_SAVE => (button, of(S::Backup, l(S::BackupSave)), false),
                    BACKUP_BRING => (button, again(S::BackupBring, id, S::AgainBring), false),
                    BACKUP_RESET => (button, again(S::BackupReset, id, S::AgainReset), false),
                    DONATE => (button, l(S::Donate).into(), false),
                    QUIT => (button, l(S::Quit).into(), false),
                    STYLE_BACK => (button, l(S::Back).into(), false),
                    UNDO => (button, l(S::Undo).into(), false),
                    WHEEL | LIGHTNESS => {
                        let (turn, out, light) = self.spot();
                        says = if id == WHEEL { format!("{}°, {}", (turn.rem_euclid(1.0) * 360.0).round() as i32, percent(out)) } else { percent(light) };
                        (Kind::Slider, l(if id == WHEEL { S::TheColour } else { S::Brightness }).into(), false)
                    }
                    OWN_COLOUR => (button, l(S::OwnColour).into(), false),
                    UNIVERSAL => (button, l(S::MakeUniversal).into(), false),
                    _ if (TILE_FIRST..VIDEO).contains(&id) => {
                        let tile = &TILES[(id - TILE_FIRST) as usize];
                        (button, l(tile.name).into(), self.beside && self.mode == tile.command)
                    }
                    _ if (LINES_FIRST..DELAY_FIRST).contains(&id) => {
                        let lines = [1080, 1440, 2160][(id - LINES_FIRST) as usize];
                        (choice, of(S::RecordVideo, &format!("{lines}p")), crate::video::video_lines(&self.screen) == lines)
                    }
                    _ if (DELAY_FIRST..DELAY_FIRST + 3).contains(&id) => {
                        let seconds = [0, 3, 5][(id - DELAY_FIRST) as usize];
                        let word = if seconds == 0 { l(S::Now).to_string() } else { format!("{seconds} {}", if s.arabic { "ثوانٍ" } else { "seconds" }) };
                        (choice, of(S::Delay, &word), self.delay == seconds)
                    }
                    _ if (SHADE_FIRST..SHADE_FIRST + 3).contains(&id) => {
                        let i = (id - SHADE_FIRST) as usize;
                        (choice, of(S::Shade, l([S::AsWindows, S::Light, S::Dark][i])), own.dark == [None, Some(false), Some(true)][i])
                    }
                    _ if (STYLE_FIRST..WHEEL).contains(&id) => {
                        let name = crate::kit::STYLES[(id - STYLE_FIRST) as usize].name;
                        (choice, called(name).into(), own.worn().is_none() && own.look == name)
                    }
                    _ => match crate::style::made().get((id - MADE_FIRST).max(0) as usize) {
                        Some(one) => (choice, called(&one.name).into(), own.worn().is_some_and(|w| w.name == one.name)),
                        None => (button, String::new(), false),
                    },
                };
                Part { kind, name, says, on, focus: self.focus == id, place, id }
            })
            .collect()
    }

    // ---------------------------------------------------------------- behaviour

    fn zone_at(&self, p: Point) -> i32 {
        // later zones sit on top
        self.zones.iter().rev().find(|z| z.0.has(p)).map_or(NONE, |z| z.1)
    }

    fn refresh(&mut self) {
        self.render();
        dirty(self.hwnd, None);
    }

    fn point_at(&mut self, id: i32) {
        self.hot = id;
        for (i, glow) in self.glow.iter_mut().enumerate() {
            glow.set(if i as i32 == id && id != NONE { 1.0 } else { 0.0 });
        }
        self.refresh();
        if self.glow.iter().any(|g| !g.resting()) {
            anim::want_frames(self.hwnd);
        }
    }

    /// On a small screen at a high zoom level, shrink rather than run off the edge.
    pub fn fit_to(&mut self, on: &Screen) {
        let tallest = CLOSED + SETTINGS + FOOTER + 16.0;
        self.scale = on.scale.min(on.work.h() as f32 / tallest);
    }

    /// Into its corner, at whatever size it is now.
    pub fn place(&mut self) {
        let screen = self.screen;
        self.fit_to(&screen);
        let r = place_at_home(&self.home, self.shown(), &self.screen);
        if self.glass.is_none() || self.glass_room() != self.glass_area {
            self.take_glass();
        }
        self.render();
        self.motion.home = r;
        if !self.hwnd.is_invalid() {
            unsafe { _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.w(), r.h(), SWP_NOZORDER | SWP_NOACTIVATE) };
        } else {
            open_window(self as *mut Widget, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, WS_POPUP, r, "Snipt");
            round_window(self.hwnd, true);
            if !hide_from_captures(self.hwnd) {
                self.render(); // no glass then: the menu would see itself
            }
        }
        dirty(self.hwnd, None);
    }

    /// The part of the screen the menu can cover from where it is: folded, unfolded and everything between.
    fn glass_room(&self) -> Rect {
        let closed = Size { w: self.px(WIDTH), h: self.px(CLOSED) };
        let open = Size { w: self.px(WIDTH), h: self.px(CLOSED + SETTINGS + FOOTER) };
        place_at_home(&self.home, closed, &self.screen).join(&place_at_home(&self.home, open, &self.screen))
    }

    /// Looks at what is behind the menu now. Its own window is never in that picture. True when the glass changed.
    pub fn take_glass(&mut self) -> bool {
        let area = self.glass_room();
        if !crate::glass::on() {
            self.glass_area = area;
            return self.glass.take().is_some();
        }
        let Some(seen) = crate::glass::seen(area) else { return false };
        let covered = crate::glass::covered(&area);
        let mark = crate::glass::mark(&seen, covered);
        if self.glass.as_ref().is_some_and(|g| g.fits()) && area == self.glass_area && mark == self.glass_mark {
            return false; // the same as before: nothing to make again
        }
        (self.glass, self.glass_area, self.glass_mark) = (Some(crate::glass::Ground::new(&seen, self.scale, covered)), area, mark);
        true
    }

    fn slide(&self) -> (i32, i32) {
        // from the edge it is at, as far as the style has it
        let far = self.px(crate::style::shape().motion.slide.max(6.0));
        (0, if self.home.bottom { far } else { -far })
    }

    pub fn show(&mut self) {
        crate::style::follow(); // the style the programs share may be another one by now
        if settings().hear() {
            settings().save();
        }
        round_window(self.hwnd, true);
        self.glass = None; // looked at afresh every time it comes
        self.place();
        self.motion.arrive_in(self.hwnd, self.motion.home, self.slide(), crate::style::shape().motion.open as f64 / 1000.0);
        cloak(self.hwnd);
        unsafe {
            _ = ShowWindow(self.hwnd, if self.beside { SW_SHOWNOACTIVATE } else { SW_SHOW });
            _ = UpdateWindow(self.hwnd);
        }
        uncloak(self.hwnd);
        if !self.beside {
            app::take_foreground(self.hwnd);
            timer(self.hwnd, GLASS_TIMER, 200); // what is behind may move; beside the capture screen it stands still
        }
    }

    fn stop_recording(&mut self) {
        if self.recording == NONE {
            return;
        }
        self.recording = NONE;
        app::apply_hotkeys();
        if self.beside {
            app::capture_with(Command::None); // hands the keyboard back to the capture screen
        }
    }

    pub fn choose(&mut self, id: i32) {
        if self.recording != NONE && id != self.recording {
            self.stop_recording();
        }
        let main = crate::main_window();
        if (TILE_FIRST..TILE_FIRST + 6).contains(&id) {
            let wanted = TILES[(id - TILE_FIRST) as usize].command;
            // Posted, not called: starting a capture replaces this very menu, which must have finished with the click by then.
            if !self.beside || !app::capture_with(wanted) {
                post(main, WM_SNIPT, wanted as usize, self.delay as isize);
            }
            return;
        }
        if id == VIDEO {
            if !self.beside || !app::capture_with(Command::Video) {
                post(main, WM_SNIPT, Command::Video as usize, self.delay as isize);
            }
            return;
        }
        if id == RECENT {
            if !self.beside || !app::capture_with(Command::History) {
                post(main, WM_SNIPT, Command::History as usize, 0);
            }
            return;
        }
        if self.beside && id > DELAY_FIRST && id <= DELAY_FIRST + 2 {
            // time to open a menu: step aside, count down, come back
            let again = self.mode;
            app::cancel_capture();
            app::run(again, if id == DELAY_FIRST + 1 { 3 } else { 5 });
            return;
        }
        let s = settings();
        let sure = std::mem::replace(&mut self.sure, NONE) == id;
        match id {
            CLOSE => return dismiss_widget(),
            LINES_FIRST => s.video_lines = 1080,
            17..=19 => s.video_lines = if id == LINES_FIRST + 1 { 1440 } else { 2160 },
            START_LINK => set_shortcut(Place::StartMenu, !has_shortcut(Place::StartMenu)),
            DESKTOP_LINK => set_shortcut(Place::Desktop, !has_shortcut(Place::Desktop)),
            THEME => {
                let own = crate::style::own();
                crate::style::tune(own.colour, Some(!s.dark));
            }
            LANGUAGE => {
                s.arabic = !s.arabic;
                crate::tongue::chose(if s.arabic { "ar" } else { "en" }, "Snipt", &mut s.language_seen);
            }
            GEAR => {
                self.open = !self.open;
                self.styles = false;
                self.unfold.set(if self.open { 1.0 } else { 0.0 });
                if !anim::sliding() {
                    self.unfold.jump(self.unfold.goal);
                }
                if self.unfold.resting() {
                    self.place();
                } else {
                    self.refresh(); // the settings are drawn at once, and the window grows over them
                    anim::want_frames(self.hwnd);
                }
                return;
            }
            DELAY_FIRST..=22 => {
                self.delay = [0, 3, 5][(id - DELAY_FIRST) as usize];
                return self.refresh();
            }
            REPLACE => {
                s.replace_snipping_tool = !s.replace_snipping_tool;
                app::apply_hotkeys();
            }
            AREA_KEY | WIDGET_KEY => {
                if self.recording == id {
                    self.stop_recording();
                } else {
                    self.recording = id;
                    app::suspend_hotkeys();
                    if self.beside {
                        app::take_foreground(self.hwnd); // to hear the keys
                    }
                }
                return self.refresh();
            }
            AFTER_TOOLS => s.copy_right_away = false,
            AFTER_COPY => s.copy_right_away = true,
            PNG => s.jpg = false,
            JPG => s.jpg = true,
            FOLDER => self.choose_folder(),
            AUTO_UPDATE => s.auto_update = !s.auto_update,
            TEST_VERSIONS => {
                s.test_versions = !s.test_versions;
                s.save();
                crate::update::test_versions_changed();
                if s.test_versions {
                    app::run(Command::CheckUpdate, 0); // there may be one already
                }
                return self.refresh();
            }
            CHECK_UPDATE => {
                if app::update_is_ready() {
                    app::cancel_capture();
                }
                return app::run(if app::update_is_ready() { Command::Restart } else { Command::CheckUpdate }, 0);
            }
            START_UP => set_starts_with_windows(!starts_with_windows()),
            STYLE_PAGE | STYLE_BACK => {
                self.styles = id == STYLE_PAGE;
                self.focus = NONE;
                self.point_at(NONE);
                return self.refresh();
            }
            STYLE_FIRST..WHEEL => {
                let own = crate::style::own().clone();
                crate::style::choose(crate::kit::STYLES[(id - STYLE_FIRST) as usize].name, own.colour, own.dark);
            }
            OWN_COLOUR => {
                let own = crate::style::own().clone();
                crate::style::tune(None, own.dark);
            }
            SHADE_FIRST..=63 => {
                let own = crate::style::own();
                crate::style::tune(own.colour, [None, Some(false), Some(true)][(id - SHADE_FIRST) as usize]);
            }
            MADE_FIRST.. => {
                let Some(made) = crate::style::made().get((id - MADE_FIRST) as usize).cloned() else { return };
                crate::style::choose_made(&made);
            }
            UNDO => {
                if crate::style::before().is_none() {
                    return;
                }
                crate::style::undo();
            }
            UNIVERSAL => {
                crate::style::universal();
                settings().save();
                crate::popups::show_toast_of(crate::popups::ToastKind::Done, l(S::MadeUniversal), l(S::MadeUniversalNote));
                return self.refresh();
            }
            BACKUP_SAVE => {
                let (kind, title, text) = if crate::backup::save() { (crate::popups::ToastKind::Done, S::BackupSaved, S::BackupSavedNote) } else { (crate::popups::ToastKind::Problem, S::BackupFailed, S::BackupFailedNote) };
                crate::popups::show_toast_of(kind, l(title), l(text));
                return self.refresh();
            }
            BACKUP_BRING | BACKUP_RESET => {
                let from = crate::backup::newest();
                if id == BACKUP_BRING && from.is_none() {
                    crate::popups::show_toast_of(crate::popups::ToastKind::Problem, l(S::BackupNone), l(S::BackupNoneNote));
                    return self.refresh();
                }
                if !sure {
                    self.sure = id;
                    return self.refresh();
                }
                if if id == BACKUP_RESET { crate::backup::reset() } else { from.is_some_and(|f| crate::backup::bring(&f)) } {
                    app::cancel_capture();
                    return app::run(Command::Restart, 0);
                }
                crate::popups::show_toast_of(crate::popups::ToastKind::Problem, l(S::BackupFailed), l(S::BackupFailedNote));
                return self.refresh();
            }
            DONATE => {
                app::cancel_capture(); // out of the way of the browser
                close_widget();
                app::open_link(DONATE_LINK);
                return;
            }
            QUIT => {
                app::cancel_capture();
                return app::run(Command::Quit, 0);
            }
            _ => return,
        }
        settings().save();
        if id == THEME || (STYLE_FIRST..IDS as i32).contains(&id) {
            self.take_glass(); // another tint, or none
            round_window(self.hwnd, true);
            app::look_changed();
        }
        self.refresh();
    }

    fn choose_folder(&mut self) {
        unsafe {
            let Ok(dialog) = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) else { return };
            let options = dialog.GetOptions().unwrap_or_default();
            _ = dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
            if dialog.Show(Some(self.hwnd)).is_err() {
                return;
            }
            let Ok(item) = dialog.GetResult() else { return };
            if let Ok(path) = item.GetDisplayName(SIGDN_FILESYSPATH) {
                if !path.is_null() {
                    settings().folder = path.to_string().unwrap_or_default();
                }
                CoTaskMemFree(Some(path.0 as *const _));
            }
        }
    }

    fn close_now(&mut self) {
        if self.recording != NONE {
            self.recording = NONE;
            app::apply_hotkeys();
        }
        anim::no_more_frames(self.hwnd);
        destroy(self.hwnd);
        self.back.free();
    }
}

impl Window for Widget {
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
            WM_PAINT => unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                self.back.present(dc, &Rect::of(paint.rcPaint));
                let shown = self.shown();
                if shown.h < self.back.h && !crate::glass::liquid() {
                    // still unfolding: the frame closes at the bottom of what is there so far
                    let ink = if crate::glass::on() { 0xFF808080 } else { colours().ink };
                    let brush = CreateSolidBrush(COLORREF((ink >> 16 & 255) | (ink & 0xFF00) | (ink & 255) << 16));
                    FillRect(dc, &bx(0, shown.h - 1, shown.w, 1).win(), brush);
                    _ = DeleteObject(brush.into());
                }
                _ = EndPaint(hwnd, &paint);
                return LRESULT(0);
            },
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
            WM_TIMER if w.0 == GLASS_TIMER => {
                if crate::glass::on() && unsafe { IsWindowVisible(hwnd) }.as_bool() && self.take_glass() {
                    self.refresh();
                }
                return LRESULT(0);
            }
            WM_FRAME => {
                anim::frame_taken(hwnd);
                let step = self.motion.step(hwnd);
                if step == Step::Left {
                    if self.hiding {
                        self.hiding = false;
                        self.motion.leaving = false;
                        anim::no_more_frames(hwnd);
                        unsafe { _ = ShowWindow(hwnd, SW_HIDE) };
                    } else {
                        self.close_now();
                    }
                    return LRESULT(0);
                }
                let mut busy = step == Step::Moving;
                if self.unfold.step(crate::rules::UNFOLD) {
                    busy = true;
                    let r = place_at_home(&self.home, self.shown(), &self.screen);
                    self.motion.home = r;
                    if self.unfold.resting() || crate::glass::on() {
                        self.render(); // folded away: the small picture again. On glass every step: the ground stays where the screen is
                    }
                    unsafe { _ = SetWindowPos(hwnd, None, r.left, r.top, r.w(), r.h(), SWP_NOZORDER | SWP_NOACTIVATE) };
                    dirty(hwnd, None);
                }
                let mut lit = false;
                for glow in &mut self.glow {
                    lit |= glow.step(crate::rules::FADE);
                }
                for slid in &mut self.slid {
                    lit |= slid.step(crate::rules::SWITCH);
                }
                // the arrow of the update line goes round while it looks
                lit |= self.open && anim::sliding() && app::update_is_coming();
                if lit {
                    self.refresh();
                }
                if !busy && !lit {
                    anim::no_more_frames(hwnd);
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                unsafe {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    _ = TrackMouseEvent(&mut track);
                }
                if self.pressed == WHEEL || self.pressed == LIGHTNESS {
                    self.pick(p);
                    return LRESULT(0);
                }
                let id = self.zone_at(p);
                if id != self.hot {
                    self.point_at(id);
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                self.point_at(NONE);
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                self.focus = NONE;
                self.pressed = self.zone_at(p);
                if self.pressed == NONE && p.y < self.px(HEADER) {
                    // the header drags the widget
                    self.motion.settle(hwnd);
                    unsafe {
                        _ = ReleaseCapture();
                        SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
                    }
                    return LRESULT(0);
                }
                unsafe { SetCapture(hwnd) };
                if self.pressed == WHEEL || self.pressed == LIGHTNESS {
                    self.pick(p);
                }
                self.refresh();
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                unsafe { _ = ReleaseCapture() };
                let id = self.pressed;
                self.pressed = NONE;
                if id == WHEEL || id == LIGHTNESS {
                    settings().save();
                    app::look_changed();
                }
                self.refresh();
                if id != NONE && self.zone_at(p) == id {
                    self.choose(id);
                }
                return LRESULT(0);
            }
            WM_MOVE if self.dragged => {
                // carried about: the glass shows what it is over now
                let r = window_rect(hwnd);
                self.screen = screen_at(&screens(), point((r.left + r.right) / 2, (r.top + r.bottom) / 2));
                self.home = home_of(&r, &self.screen);
                let t = anim::now();
                if crate::glass::on() && t - self.glass_at >= 0.04 {
                    // not for every step of the mouse: twenty-five times a second is plenty
                    self.glass_at = t;
                    if self.take_glass() {
                        self.refresh();
                    }
                }
                return LRESULT(0);
            }
            WM_ENTERSIZEMOVE => {
                self.dragged = true;
                return LRESULT(0);
            }
            WM_EXITSIZEMOVE => {
                self.dragged = false;
                // it stays where it was dropped, until it is closed
                let r = window_rect(hwnd);
                self.screen = screen_at(&screens(), point((r.left + r.right) / 2, (r.top + r.bottom) / 2));
                self.home = home_of(&r, &self.screen);
                self.place();
                if self.beside {
                    app::capture_with(Command::None); // moving it took the keyboard; the capture screen gets it back
                }
                return LRESULT(0);
            }
            WM_DPICHANGED => return LRESULT(0), // dropping it on the other screen fits it to that one
            WM_SETCURSOR => {
                if (lp.0 & 0xFFFF) as u32 == HTCLIENT {
                    unsafe { SetCursor(LoadCursorW(None, if self.hot != NONE { IDC_HAND } else { IDC_ARROW }).ok()) };
                    return LRESULT(1);
                }
            }
            WM_SYSKEYDOWN | WM_KEYUP | WM_KEYDOWN => {
                let vk = VIRTUAL_KEY(w.0 as u16);
                let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) < 0 };
                if message == WM_KEYUP && !(self.recording != NONE && vk == VK_SNAPSHOT) {
                    return LRESULT(0); // PrtSc only ever sends key-up
                }
                if self.recording != NONE {
                    if [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].contains(&vk) {
                        return LRESULT(0);
                    }
                    let s = settings();
                    let target = if self.recording == AREA_KEY { &mut s.area_key } else { &mut s.widget_key };
                    if vk == VK_BACK || vk == VK_DELETE {
                        *target = 0;
                    } else if vk != VK_ESCAPE {
                        let mods = (if held(VK_CONTROL) { MOD_CONTROL.0 } else { 0 }) | (if held(VK_SHIFT) { MOD_SHIFT.0 } else { 0 }) | (if held(VK_MENU) { MOD_ALT.0 } else { 0 }) | (if held(VK_LWIN) || held(VK_RWIN) { MOD_WIN.0 } else { 0 });
                        let alone = vk == VK_SNAPSHOT || (vk.0 >= VK_F1.0 && vk.0 <= VK_F24.0);
                        if mods == 0 && !alone {
                            return LRESULT(0); // a bare letter would stop that letter from being typed anywhere
                        }
                        *target = crate::settings::key(vk.0, mods);
                    }
                    self.stop_recording();
                    settings().save();
                    self.refresh();
                    return LRESULT(0);
                }
                if message != WM_SYSKEYDOWN {
                    if self.open && self.styles && (vk == VK_ESCAPE || vk == VK_BACK) {
                        self.choose(STYLE_BACK); // back to the settings, with the style that was on
                        return LRESULT(0);
                    }
                    if self.open && self.styles && vk.0 == b'Z' as u16 && held(VK_CONTROL) {
                        self.choose(UNDO);
                        return LRESULT(0);
                    }
                    if vk == VK_ESCAPE {
                        if self.beside {
                            app::cancel_capture();
                        } else {
                            dismiss_widget();
                        }
                        return LRESULT(0);
                    }
                    if (b'1'..=b'7').contains(&(vk.0 as u8)) && vk.0 < 256 {
                        self.choose(TILE_FIRST + vk.0 as i32 - '1' as i32); // 7 is video
                        return LRESULT(0);
                    }
                    if vk.0 == '8' as u16 {
                        self.choose(RECENT);
                        return LRESULT(0);
                    }
                    if (self.focus == WHEEL || self.focus == LIGHTNESS) && [VK_RIGHT, VK_LEFT, VK_DOWN, VK_UP].contains(&vk) {
                        self.nudge(vk);
                        return LRESULT(0);
                    }
                    if [VK_TAB, VK_RIGHT, VK_LEFT, VK_DOWN, VK_UP].contains(&vk) {
                        let backwards = if vk == VK_TAB { held(VK_SHIFT) } else { vk == VK_UP || vk == if settings().arabic { VK_RIGHT } else { VK_LEFT } };
                        let count = self.zones.len() as i32;
                        let mut at = -1;
                        for (i, z) in self.zones.iter().enumerate() {
                            if z.1 == self.focus {
                                at = i as i32;
                            }
                        }
                        if at < 0 {
                            for (i, z) in self.zones.iter().enumerate() {
                                if z.1 == TILE_FIRST {
                                    at = if backwards { i as i32 + 1 } else { i as i32 - 1 };
                                }
                            }
                        }
                        // the tiles of the styles stand in rows of four
                        let below = self.focus + if vk == VK_UP { -4 } else { 4 };
                        if (vk == VK_UP || vk == VK_DOWN) && (STYLE_FIRST..WHEEL).contains(&self.focus) && (STYLE_FIRST..WHEEL).contains(&below) {
                            self.focus = below;
                        } else if count > 0 {
                            self.focus = self.zones[((at + if backwards { -1 } else { 1 } + count) % count) as usize].1;
                        }
                        self.refresh();
                        return LRESULT(0);
                    }
                    if (vk == VK_RETURN || vk == VK_SPACE) && self.focus != NONE {
                        self.choose(self.focus);
                    }
                    return LRESULT(0);
                }
            }
            WM_MOUSEACTIVATE => {
                if self.beside && self.recording == NONE {
                    return LRESULT(MA_NOACTIVATE as isize); // the capture screen keeps the keyboard, so Esc still works
                }
            }
            WM_ACTIVATE => {
                if (w.0 & 0xFFFF) as u32 != WA_INACTIVE || !unsafe { IsWindowEnabled(hwnd) }.as_bool() || own_window(HWND(lp.0 as *mut _)) {
                    return LRESULT(0);
                }
                if self.beside {
                    app::cancel_capture(); // the user went elsewhere
                } else {
                    *LEFT_AT.get() = ticks();
                    post(hwnd, WM_CLOSE, 0, 0); // like any flyout
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                dismiss_widget();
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

// ---------------------------------------------------------------- where it goes

pub fn place_at_home(home: &Home, size: Size, screen: &Screen) -> Rect {
    let work = &screen.work;
    let mut x = (home.x as f32 * screen.scale).round() as i32;
    let mut y = (home.y as f32 * screen.scale).round() as i32;
    x = if home.right { work.right - x - size.w } else { work.left + x };
    y = if home.bottom { work.bottom - y - size.h } else { work.top + y };
    x = work.left.max(x.min(work.right - size.w));
    y = work.top.max(y.min(work.bottom - size.h));
    bx(x, y, size.w, size.h)
}

/// Measured from the nearest edges, so unfolding the settings grows it towards the middle of the screen.
pub fn home_of(r: &Rect, screen: &Screen) -> Home {
    let work = &screen.work;
    let right = r.left + r.right > work.left + work.right;
    let bottom = r.top + r.bottom > work.top + work.bottom;
    Home {
        right,
        bottom,
        x: 0.max(((if right { work.right - r.right } else { r.left - work.left }) as f32 / screen.scale).round() as i32),
        y: 0.max(((if bottom { work.bottom - r.bottom } else { r.top - work.top }) as f32 / screen.scale).round() as i32),
    }
}

pub fn hide_from_captures(hwnd: HWND) -> bool {
    let hidden = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok() };
    if !hidden && !testing() {
        crate::glass::refused(); // a window would see itself in its own glass
    }
    hidden
}

pub fn own_window(hwnd: HWND) -> bool {
    let mut process = 0u32;
    !hwnd.is_invalid() && unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) != 0 && process == GetCurrentProcessId() }
}

// ---------------------------------------------------------------- one at a time

pub fn widget() -> Option<&'static mut Widget> {
    WIDGET.get().as_deref_mut()
}

pub fn widget_is_open() -> bool {
    WIDGET.get().as_ref().is_some_and(|w| !w.hwnd.is_invalid() && !(w.motion.leaving && !w.hiding))
}

/// It closed a moment ago because the user clicked its own icon in the tray.
pub fn widget_just_left() -> bool {
    ticks() - *LEFT_AT.get() < 400
}

fn open(screen: Screen, beside: bool, mode: Command, clear: &[Rect]) {
    close_widget();
    settings().load(); // the recorder saves its choices from another process
    let mut widget = Box::new(Widget::new(screen));
    widget.beside = beside;
    widget.mode = mode;
    widget.fit_to(&screen);
    let covers = |widget: &Widget| {
        let r = place_at_home(&widget.home, widget.size(), &screen);
        clear.iter().any(|c| !c.clip(&r).empty())
    };
    if covers(&widget) {
        // quick settings and notifications open in the same corner
        widget.home.right = false;
        if covers(&widget) {
            widget.home.right = true;
        }
    }
    let this: *mut Widget = &mut *widget;
    *WIDGET.get() = Some(widget);
    unsafe { (*this).show() };
}

pub fn open_widget() {
    if let Some(widget) = widget().filter(|_| widget_is_open()) {
        return app::take_foreground(widget.hwnd);
    }
    open(screen_at(&screens(), cursor()), false, Command::None, &[]);
}

/// The menu next to the capture screen: there while nothing is selected yet, gone as soon as something is.
/// clear: what it should not cover.
pub fn open_widget_beside(screen: &Screen, mode: Command, clear: &[Rect]) {
    open(*screen, true, mode, clear);
}

pub fn show_widget_beside(visible: bool) {
    let Some(widget) = widget().filter(|w| widget_is_open() && w.beside) else { return };
    let hwnd = widget.hwnd;
    let seen = unsafe { IsWindowVisible(hwnd) }.as_bool() && !widget.hiding;
    if visible {
        // Shown again on top: of two windows that both stay in front, the one touched last covers the other.
        if !seen {
            widget.hiding = false;
            widget.motion.arrive(hwnd, widget.motion.home, (0, 0));
        }
        unsafe { _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    } else if !seen {
        // gone already, or on its way
    } else if widget.motion.leave(hwnd, (0, 0)) {
        unsafe { _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_HIDEWINDOW) };
    } else {
        widget.hiding = true;
    }
}

/// Lights the tile of the mode in use.
pub fn choose_beside(mode: Command) {
    if let Some(widget) = widget().filter(|_| widget_is_open()) {
        widget.mode = mode;
        refresh_widget();
    }
}

/// Gone at once.
pub fn close_widget() {
    if let Some(mut widget) = WIDGET.get().take() {
        if !widget.hwnd.is_invalid() {
            widget.close_now();
        }
        retire(widget);
    }
}

/// Slides away, as when the user closes it.
pub fn dismiss_widget() {
    let Some(widget) = widget().filter(|_| widget_is_open()) else { return };
    if widget.recording != NONE {
        widget.recording = NONE;
        app::apply_hotkeys();
    }
    widget.hiding = false;
    let slide = widget.slide();
    if widget.motion.leave(widget.hwnd, slide) {
        widget.close_now();
    }
}

pub fn refresh_widget() {
    if let Some(widget) = widget().filter(|w| widget_is_open() && w.recording == NONE) {
        widget.refresh();
    }
}

/// Where the menu is right now, or empty.
pub fn widget_rect() -> Rect {
    match widget() {
        Some(widget) if widget_is_open() && !widget.hiding && unsafe { IsWindowVisible(widget.hwnd) }.as_bool() => window_rect(widget.hwnd),
        _ => Rect::default(),
    }
}
