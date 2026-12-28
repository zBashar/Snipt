//! The small window the shortcut opens: six capture buttons, video, a delay, and the settings folded underneath.
use crate::rules;
use crate::anim::{self, Level, Motion, Step, WM_FRAME};
use crate::app;
use crate::base::*;
use crate::capture::{Screen, screen_at, screens};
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
/// The style before and the one after, in the order every program offers them.
pub const STYLE_BEFORE: i32 = 47;
pub const STYLE_NEXT: i32 = 48;
pub const UNIVERSAL: i32 = 49;
/// The colours beside the styles, as many as `kit::TONES`.
pub const TONE_FIRST: i32 = 50;
const IDS: usize = 61;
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
const ROWS: i32 = 15;
pub const DONATE_LINK: &str = "https://github.com/sponsors/zBashar";
const CLOSED: f32 = HEADER + 2.0 * TILE + VIDEO_ROW + HELP + DELAY;

pub struct Widget {
    pub hwnd: HWND,
    pub back: Surface,
    pub scale: f32,
    /// Is the settings menu unfolded?
    pub open: bool,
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

static WIDGET: Ui<Option<Box<Widget>>> = Ui::new(None);
static LEFT_AT: Ui<u64> = Ui::new(0); // when the user last clicked away from it

impl Widget {
    pub fn new(screen: Screen) -> Widget {
        Widget {
            hwnd: HWND::default(),
            back: Surface::default(),
            scale: 1.0,
            open: false,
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
        Size { w: self.px(WIDTH), h: self.px(CLOSED + if self.open { ROWS as f32 * ROW + FOOTER } else { 0.0 }) }
    }

    /// What is drawn: the settings too while they are still folding away.
    fn drawn(&self) -> Size {
        Size { w: self.px(WIDTH), h: self.px(CLOSED + if self.open || self.unfold.now > 0.0 { ROWS as f32 * ROW + FOOTER } else { 0.0 }) }
    }

    /// The size of the window at this very moment.
    fn shown(&self) -> Size {
        let closed = self.px(CLOSED);
        let open = self.px(CLOSED + ROWS as f32 * ROW + FOOTER);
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
            self.back.frame(&self.flip(r).grow(self.px(2.0)), colours().accent, 1.max(self.px(2.0)));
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

    /// Liquid glass gives way as soon as it is pressed, not only when it is let go: to 97 % of its size.
    fn given(&self, at: Rect, held: bool) -> Rect {
        if !(held && crate::glass::liquid() && anim::sliding()) {
            return at;
        }
        at.grow(-1.max((at.w().min(self.px(80.0)) as f32 * (1.0 - crate::lens::PRESS.0) / 2.0).round() as i32))
    }

    /// Buttons that belong together share one piece on liquid glass: it is drawn first, and they lie on it bare.
    fn track(&mut self, area: Rect) {
        if crate::glass::liquid() {
            self.back.cell(&self.flip(area), colours().panel);
            self.tracked = true;
        }
    }

    fn icon_button(&mut self, r: Rect, icon: Icon, id: i32, active: bool) {
        let c = colours();
        let at = self.flip(r);
        let held = self.hot == id && self.pressed == id;
        let on = self.towards(id, active).max(if held { 1.0 } else { 0.0 });
        self.back.cell(&self.given(at, held), anim::blend(anim::blend(c.panel, c.raise, self.lit(id)), c.accent, on));
        // held down, it gives a little under the finger
        self.back.draw(icon, &at.shift(0, if held { self.px(1.0) } else { 0 }), 16.0 * self.scale, anim::blend(c.ink, c.accent_ink, on));
        self.ring(r, id);
        self.zones.push((at, id));
    }

    fn button(&mut self, r: Rect, text: &str, id: i32, active: bool, face: Face) {
        let c = colours();
        let at = self.flip(r);
        let held = self.hot == id && self.pressed == id;
        let on = self.towards(id, active).max(if held { 1.0 } else { 0.0 });
        let ground = if self.tracked { c.clear } else { c.panel };
        self.back.cell(&self.given(at, held), anim::blend(anim::blend(ground, c.raise, self.lit(id)), c.accent, on));
        self.back.write(text, &at.grow(-self.px(4.0)).shift(0, if held { self.px(1.0) } else { 0 }), (if face == Face::Mono { 12.0 } else { 12.5 }) * self.scale, anim::blend(c.ink, c.accent_ink, on), Align::Centre, face, false);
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
        self.back.cell(&at, anim::blend(anim::blend(if crate::glass::liquid() { c.panel } else { c.bg }, c.raise, self.lit(id)), c.accent, t));
        let knob = self.px(16.0);
        let inset = (track.h() - knob) / 2;
        let stretch = (self.px(4.0) as f32 * (1.0 - (2.0 * across - 1.0).abs())).round() as i32;
        let left = anim::mix((track.left + inset) as f32, (track.right - inset - knob) as f32, across).round() as i32 - stretch / 2;
        self.back.block(&self.flip(bx(left, track.top + inset, knob + stretch, knob)), anim::blend(c.muted, c.accent_ink, t));
        self.ring(track, id);
    }

    /// One line of the settings. Gives back where its control goes.
    fn row(&mut self, y: &mut i32, label: S, note: Option<&str>, id: i32, control_width: i32) -> Rect {
        let c = colours();
        let row = bx(0, *y, self.px(WIDTH), self.px(ROW));
        if id != NONE {
            let lit = self.lit(id);
            if lit > 0.0 {
                self.back.wash(&bx(1, *y, row.w() - 2, row.h()), anim::blend(c.clear, c.raise, lit), self.px(4.0) - 1);
            }
        }
        self.back.fill(&bx(self.px(rules::EDGE), *y, row.w() - self.px(2.0 * rules::EDGE), 1), c.soft);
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
        let control = rect(self.px(rules::EDGE), *y + self.px(8.0), row.right - self.px(rules::EDGE), row.bottom - self.px(8.0));
        *y += self.px(ROW);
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
        self.back.ground(None, c.panel, scale); // under it all, wherever the glass does not reach
        // the glass is as large as what shows of the menu now, though the rest of it is drawn already
        let shown = if self.hwnd.is_invalid() { size } else { self.shown() };
        let origin = place_at_home(&self.home, shown, &self.screen);
        if let Some(glass) = self.glass.as_mut().filter(|_| crate::glass::on()) {
            glass.lay(&self.back, point(origin.left - self.glass_area.left, origin.top - self.glass_area.top), shown, scale);
        }
        crate::glass::outline(self.hwnd, shown, scale);
        let liquid = crate::glass::liquid();
        let inset = self.px(4.0);

        // Header, on graph paper
        let header = self.px(HEADER);
        self.back.paper(&bx(0, 0, size.w, header), scale);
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
        self.back.fill(&bx(0, header - 1, size.w, 1), c.line);

        // Six tiles
        let tile_width = size.w / 3;
        let tile_height = self.px(TILE);
        let start = if arabic { Align::Right } else { Align::Left };
        for (i, tile) in TILES.iter().enumerate() {
            let column = i as i32 % 3;
            // no words on the bent edge of liquid glass: the columns stand a little closer
            let left = column * (tile_width - if liquid { self.px(4.0) } else { 0 });
            let y = header + i as i32 / 3 * tile_height;
            let cell = rect(left, y, if column == 2 { size.w } else { left + tile_width }, y + tile_height);
            let at = self.flip(cell);
            let id = TILE_FIRST + i as i32;
            let lit = self.beside && self.mode == tile.command;
            let over = if lit { 0.0 } else { self.lit(id).max(if self.focus == id { 1.0 } else { 0.0 }) };
            if lit {
                self.back.wash(&at, c.accent, inset);
            } else if over > 0.0 {
                self.back.wash(&at, anim::blend(c.clear, c.raise, over), inset);
            }
            let icon = self.flip(bx(cell.left + self.px(10.0), y + (tile_height - self.px(28.0)) / 2, self.px(28.0), self.px(28.0)));
            if !liquid {
                self.back.fill(&icon, anim::blend(c.ink, c.accent, over));
            }
            self.back.wash(&icon.grow(if liquid { 0 } else { -1 }), anim::blend(tile.tint.fill(), c.accent, over), 0);
            self.back.draw(tile.icon, &icon, 16.0 * scale, anim::blend(tile.tint.line(), c.accent_ink, over));
            self.back.write(l(tile.name), &self.flip(rect(cell.left + self.px(44.0), y, cell.right - self.px(4.0), y + tile_height)), rules::LABEL * scale, if lit { c.accent_ink } else { c.ink }, start, Face::Ui, true);
            if column != 0 {
                self.back.fill(&self.flip(bx(left, y, 1, tile_height)), c.line);
            }
            self.back.fill(&bx(0, y + tile_height - 1, size.w, 1), c.line);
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
            self.zones.push((row, VIDEO));
            let icon = self.flip(bx(self.px(10.0), y + (video_height - self.px(28.0)) / 2, self.px(28.0), self.px(28.0)));
            let lit = if chosen { 0.0 } else if rolling { 1.0 } else { over };
            if !liquid {
                self.back.fill(&icon, anim::blend(c.ink, c.accent, lit));
            }
            self.back.wash(&icon.grow(if liquid { 0 } else { -1 }), anim::blend(ORANGE.fill(), c.accent, lit), 0);
            self.back.draw(if rolling { Icon::StopSquare } else { Icon::Video }, &icon, 16.0 * scale, anim::blend(ORANGE.line(), c.accent_ink, lit));
            const LINES: [i32; 3] = [1080, 1440, 2160];
            let using = crate::video::video_lines(&self.screen);
            let names = LINES.map(|n| format!("{n}p"));
            let widths = [0, 1, 2].map(|i| measure(&names[i], rules::LABEL * scale, Face::Ui).w + self.px(16.0));
            let total = widths.iter().sum::<i32>() - 2;
            let height = self.px(26.0);
            let mut left = size.w - self.px(rules::EDGE) - total;
            self.back.say(l(if rolling { S::StopRecording } else { S::RecordVideo }), &self.flip(rect(self.px(46.0), y + self.px(6.0), left - self.px(6.0), y + self.px(27.0))), rules::LABEL * scale, if chosen { c.accent_ink } else { c.ink }, start);
            self.back.say(if settings().replace_snipping_tool { "Win+Shift+R" } else { "MP4, 60 fps" }, &self.flip(rect(self.px(46.0), y + self.px(25.0), left - self.px(6.0), y + self.px(43.0))), rules::LABEL * scale, if chosen { c.accent_ink } else { c.muted }, start);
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
            self.back.fill(&bx(0, y - 1, size.w, 1), c.line);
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
            self.back.write(l(help), &rect(self.px(rules::EDGE), y, size.w - self.px(rules::EDGE), y + help_height - 1), rules::LABEL * scale, c.ink, start, Face::Ui, true);
            y += help_height;
            self.back.fill(&bx(0, y - 1, size.w, 1), c.line);
        }

        // Delay
        let delay_height = self.px(DELAY);
        let up = if liquid { self.px(4.0) } else { 0 };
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

        if size.h > self.px(CLOSED) {
            self.back.fill(&bx(0, y - 1, size.w, 1), c.line);
            let s = settings().clone();
            // first of all: which version this is, and a newer one, all in this line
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
            // two separate switches: each is lit while its shortcut exists
            let a = self.row(&mut y, S::AddShortcut, None, NONE, 0);
            let one = measure(l(S::StartMenu), rules::LABEL * scale, Face::Ui).w + self.px(20.0);
            let two = measure(l(S::Desktop), rules::LABEL * scale, Face::Ui).w + self.px(20.0);
            self.track(bx(a.right - one - two + 1, a.top, one + two - 1, a.h()));
            self.button(bx(a.right - one - two + 1, a.top, one, a.h()), l(S::StartMenu), START_LINK, has_shortcut(Place::StartMenu), Face::Ui);
            self.button(bx(a.right - two, a.top, two, a.h()), l(S::Desktop), DESKTOP_LINK, has_shortcut(Place::Desktop), Face::Ui);
            self.tracked = false;
            let a = self.row(&mut y, S::AutoUpdate, None, AUTO_UPDATE, 0);
            self.toggle(a, s.auto_update, AUTO_UPDATE);
            let a = self.row(&mut y, S::TestVersions, Some(l(S::TestVersionsNote)), TEST_VERSIONS, 0);
            self.toggle(a, s.test_versions, TEST_VERSIONS);
            let a = self.row(&mut y, S::StartWithWindows, None, START_UP, 0);
            self.toggle(a, starts_with_windows(), START_UP);
            // The style: the same list, under the same names, as in Dockt, Kept and Typt
            let own = crate::style::own().clone();
            let a = self.row(&mut y, S::Style, Some(l(if own.follow { S::StyleShared } else { S::StyleOwn })), NONE, self.px(160.0));
            let step = a.h();
            // the arrows point the way the eye reads
            let (before, next) = if arabic { ("\u{203A}", "\u{2039}") } else { ("\u{2039}", "\u{203A}") };
            self.track(bx(a.right - self.px(160.0), a.top, self.px(160.0), a.h()));
            self.button(bx(a.right - self.px(160.0), a.top, step, a.h()), before, STYLE_BEFORE, false, Face::Ui);
            self.button(bx(a.right - step, a.top, step, a.h()), next, STYLE_NEXT, false, Face::Ui);
            let name = bx(a.right - self.px(160.0) + step - 1, a.top, self.px(160.0) - 2 * step + 2, a.h());
            if !self.tracked {
                self.back.cell(&self.flip(name), c.panel);
            }
            self.tracked = false;
            self.back.write(own.style().name, &self.flip(name), rules::LABEL * scale, c.ink, Align::Centre, Face::Ui, false);
            // its colours, in one line: the style's own first
            {
                let row = bx(0, y, self.px(WIDTH), self.px(ROW));
                self.back.fill(&bx(self.px(rules::EDGE), y, row.w() - self.px(2.0 * rules::EDGE), 1), c.soft);
                let count = crate::kit::TONES.len() as i32;
                let side = self.px(22.0);
                let room = row.w() - self.px(2.0 * rules::EDGE);
                let gap = (room - count * side) / (count - 1);
                let look = crate::style::look();
                for (i, tone) in crate::kit::TONES.into_iter().enumerate() {
                    let id = TONE_FIRST + i as i32;
                    let at = bx(self.px(rules::EDGE) + i as i32 * (side + gap), y + (row.h() - side) / 2, side, side);
                    let colour = if tone == 0 { c.muted } else { 0xFF000000 | crate::kit::PALETTES[tone].1[if look.dark { 5 } else { 4 }] };
                    let chosen = own.tone == tone;
                    let lit = self.lit(id).max(if chosen { 1.0 } else { 0.0 });
                    let flipped = self.flip(at);
                    if lit > 0.0 {
                        self.back.cell(&flipped.grow(self.px(3.0)), anim::blend(c.clear, c.raise, lit));
                    }
                    self.back.block(&flipped, colour);
                    if tone == 0 {
                        // the style's own colours: the accent inside
                        self.back.block(&flipped.grow(-self.px(6.0)), c.accent);
                    }
                    self.ring(at, id);
                    self.zones.push((flipped.grow(self.px(3.0)), id));
                }
                y += self.px(ROW);
            }
            let all = measure(l(S::MakeUniversal), rules::LABEL * scale, Face::Ui).w + self.px(24.0);
            let a = self.row(&mut y, S::AllApps, Some(l(S::AllAppsNote)), NONE, all);
            self.button(bx(a.right - all, a.top, all, a.h()), l(S::MakeUniversal), UNIVERSAL, false, Face::Ui);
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
        self.back.frame(&bx(0, 0, size.w, size.h), c.line, 1);
        self.back.end();
        if !self.hwnd.is_invalid() && self.slid.iter().any(|l| !l.resting()) {
            anim::want_frames(self.hwnd);
        }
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
        let tallest = CLOSED + ROWS as f32 * ROW + FOOTER + 16.0;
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
        let open = Size { w: self.px(WIDTH), h: self.px(CLOSED + ROWS as f32 * ROW + FOOTER) };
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
        let mark = crate::glass::mark(&seen);
        if self.glass.as_ref().is_some_and(|g| g.fits()) && area == self.glass_area && mark == self.glass_mark {
            return false; // the same as before: nothing to make again
        }
        (self.glass, self.glass_area, self.glass_mark) = (Some(crate::glass::Ground::new(&seen, self.scale)), area, mark);
        true
    }

    fn slide(&self) -> (i32, i32) {
        (0, if self.home.bottom { self.px(16.0) } else { -self.px(16.0) })
    }

    pub fn show(&mut self) {
        crate::style::follow(); // the style the programs share may be another one by now
        round_window(self.hwnd, true);
        self.glass = None; // looked at afresh every time it comes
        self.place();
        self.motion.arrive(self.hwnd, self.motion.home, self.slide());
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
        match id {
            CLOSE => return dismiss_widget(),
            LINES_FIRST => s.video_lines = 1080,
            17..=19 => s.video_lines = if id == LINES_FIRST + 1 { 1440 } else { 2160 },
            START_LINK => set_shortcut(Place::StartMenu, !has_shortcut(Place::StartMenu)),
            DESKTOP_LINK => set_shortcut(Place::Desktop, !has_shortcut(Place::Desktop)),
            THEME => {
                let own = crate::style::own().clone();
                crate::style::choose(&own.look, own.tone, Some(!s.dark));
            }
            LANGUAGE => s.arabic = !s.arabic,
            GEAR => {
                self.open = !self.open;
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
            STYLE_BEFORE | STYLE_NEXT => {
                let own = crate::style::own().clone();
                let count = crate::kit::STYLES.len();
                let now = crate::kit::find(&own.look).map_or(0, |f| f.0);
                let next = if id == STYLE_NEXT { (now + 1) % count } else { (now + count - 1) % count };
                // light or dark is the style's own again: some are always one of them
                crate::style::choose(crate::kit::STYLES[next].name, own.tone, None);
            }
            TONE_FIRST..=60 => {
                let own = crate::style::own().clone();
                crate::style::choose(&own.look, crate::kit::TONES[(id - TONE_FIRST) as usize], own.dark);
            }
            UNIVERSAL => {
                crate::style::universal();
                settings().save();
                crate::popups::show_toast_of(crate::popups::ToastKind::Done, l(S::MadeUniversal), l(S::MadeUniversalNote));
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
        if id == THEME || id == STYLE_BEFORE || id == STYLE_NEXT || (TONE_FIRST..=60).contains(&id) {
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
                        if count > 0 {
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
            WM_NCDESTROY => anim::no_more_frames(hwnd),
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
