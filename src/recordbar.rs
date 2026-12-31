//! The strip shown while recording: start, sound, resolution, time, stop. It never appears in the video.
use crate::rules;
use crate::anim::{self, Level, Motion, Step, WM_FRAME};
use crate::app::EscapeTaps;
use crate::base::*;
use crate::capture::*;
use crate::gif::{GIF_SECONDS, toast_on_screen};
use crate::output::{copy_file_path, local_time, make_folder};
use crate::popups::*;
use crate::settings::settings;
use crate::sound::*;
use crate::speak::{self, Kind, Part};
use crate::surface::*;
use crate::video::*;
use crate::words::*;
use crate::{WM_SNIPT, set_main_window};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::DeleteFileW;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const BAR_TITLE: &str = "Snipt recorder";
const HEIGHT: f32 = 40.0;
const ALL_LINES: [i32; 3] = [1080, 1440, 2160];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Ready,
    Recording,
    Saving,
    Finished,
}

pub const NONE: i32 = 0;
pub const GO: i32 = 1;
pub const LINES_1080: i32 = 2;
pub const PC_SOUND: i32 = 5;
pub const MICROPHONE: i32 = 6;
pub const CLOSE: i32 = 7;

fn name_of(lines: i32) -> String {
    format!("{lines}p")
}

/// The bar of a recording that is going on or about to, in whichever process.
pub fn recorder_window() -> HWND {
    unsafe { FindWindowW(w!("SniptWindow"), PCWSTR(wide(BAR_TITLE).as_ptr())).unwrap_or_default() }
}

fn sound_icon(which: usize, on: bool) -> Icon {
    match (which, on) {
        (0, true) => Icon::Speaker,
        (0, false) => Icon::SpeakerOff,
        (_, true) => Icon::Mic,
        (_, false) => Icon::MicOff,
    }
}

pub struct RecordBar {
    pub hwnd: HWND,
    pub back: Surface,
    pub scale: f32,
    pub area: Rect,
    pub stage: Stage,
    /// 1080, 1440 or 2160.
    pub lines: i32,
    /// PC sound, microphone.
    pub on: [bool; 2],
    /// Does this recording have sound at all?
    pub sound: bool,
    /// Is there space for the size note?
    pub roomy: bool,
    pub seconds: i32,
    pub hot: i32,
    pub pressed: i32,
    pub zones: Vec<(Rect, i32)>,
    recorder: Recorder,
    outline: Box<Outline>,
    /// Before recording. During it, Esc belongs to the program being filmed.
    giving_up: EscapeTaps,
    path: String,
    motion: Motion,
    /// How lit each button is.
    glow: [Level; 8],
}

impl Default for RecordBar {
    fn default() -> Self {
        RecordBar {
            hwnd: HWND::default(),
            back: Surface::default(),
            scale: 1.0,
            area: Rect::default(),
            stage: Stage::Ready,
            lines: 1080,
            on: [true, false],
            sound: true,
            roomy: true,
            seconds: 0,
            hot: NONE,
            pressed: NONE,
            zones: Vec::new(),
            recorder: Recorder::default(),
            outline: Box::default(),
            giving_up: EscapeTaps::default(),
            path: String::new(),
            motion: Motion::default(),
            glow: [Level::at(0.0); 8],
        }
    }
}

impl RecordBar {
    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    pub fn note(&self) -> String {
        let picture = video_size(self.area.w(), self.area.h(), self.lines); // the true size, which is not always what the name suggests
        let megabytes = (video_bitrate(picture) as f64 * 60.0 / 8.0 / 1e6 + if self.on[0] || self.on[1] { 1.5 } else { 0.0 }).ceil() as i32;
        let text = l(S::PerMinute).replacen('#', &megabytes.to_string(), 1);
        // The two marks keep width before height inside an Arabic sentence as well. (Windows' text engine passes over the
        // newer pair, 2066 and 2069.) The mark before the comma keeps the next number out of it.
        format!("\u{202A}{} \u{00D7} {}\u{202C}{}{}", picture.w, picture.h, if settings().arabic { "\u{200F}، " } else { ", " }, text)
    }

    pub fn size(&self) -> Size {
        let scale = self.scale;
        let go = measure(l(if self.stage == Stage::Ready { S::Record } else { S::Stop }), rules::BODY * scale, Face::Ui).w + self.px(50.0);
        if self.stage != Stage::Ready {
            return Size { w: go + self.px(84.0) + if self.sound { 2 * (self.px(HEIGHT) - 1) } else { 0 }, h: self.px(HEIGHT) };
        }
        let mut choices = 0;
        for name in [S::PcSound, S::Microphone] {
            choices += measure(l(name), rules::LABEL * scale, Face::Ui).w + self.px(46.0) - 1;
        }
        for each in ALL_LINES {
            choices += measure(&name_of(each), rules::LABEL * scale, Face::Ui).w + self.px(22.0) - 1;
        }
        let note = if self.roomy { measure(&self.note(), rules::LABEL * scale, Face::Ui).w + self.px(28.0) } else { 0 };
        Size { w: go - 1 + choices + note + self.px(HEIGHT), h: self.px(HEIGHT) }
    }

    /// A narrow screen loses the note first, then size.
    pub fn fit_to(&mut self, width: i32, screen_scale: f32) {
        self.scale = screen_scale;
        self.roomy = true;
        if self.size().w > width {
            self.roomy = false;
        }
        if self.size().w > width {
            self.scale *= width as f32 / self.size().w as f32 * 0.99;
        }
    }

    pub fn render(&mut self) {
        let c = solid_colours();
        let size = self.size();
        if !self.back.create(size.w, size.h) {
            return;
        }
        let (scale, stage, on, arabic) = (self.scale, self.stage, self.on, settings().arabic);
        let px = |v: f32| (v * scale).round() as i32;
        let lit = |id: i32| self.glow[id as usize].now;
        let mut zones = Vec::new();
        let flip = |r: Rect| if arabic { rect(size.w - r.right, r.top, size.w - r.left, r.bottom) } else { r };
        self.back.begin(None);
        let back = &self.back;
        // the house style has strong lines between its pieces, the others a quiet one
        let (panel, paper) = (if c.panel >> 24 == 0 { c.ground } else { c.panel }, opposite(c.ink));
        // The styles that rule lines have cells, the others round pieces on one sheet.
        let loose = crate::style::loose();
        let line = if crate::style::shape().shape == crate::kit::Shape::Kashkool { c.ink } else { anim::blend(c.ground, c.ink, 0.25) };
        back.fill(&bx(0, 0, size.w, size.h), if loose { panel } else { line });
        back.sheen();
        let mut x = 0;
        // cells share one-pixel lines
        let mut cell = |x: &mut i32, width: i32, id: i32, fill: Argb| {
            let r = flip(bx(*x, 0, width, size.h));
            if !loose {
                back.fill(&r.grow(-1), fill);
            } else if fill != panel {
                back.block(&r.grow(-px(4.0)), fill);
            }
            if id != NONE {
                zones.push((r, id));
            }
            *x += width - 1;
            r
        };
        // Two dark buttons side by side would read as one, so a fine line keeps them apart.
        let divide = |line: i32| {
            if !loose && on[0] && on[1] && stage != Stage::Saving {
                back.fill(&flip(bx(line, px(10.0), 1, size.h - 2 * px(10.0))), c.muted);
            }
        };

        let label = l(if stage == Stage::Ready { S::Record } else { S::Stop });
        let word = measure(label, rules::BODY * scale, Face::Ui).w;
        let go_id = if stage == Stage::Ready || stage == Stage::Recording { GO } else { NONE };
        cell(&mut x, word + px(50.0), go_id, if stage == Stage::Saving { panel } else { anim::blend(c.accent, c.ink, lit(GO)) });
        let ink = if stage == Stage::Saving { c.muted } else { anim::blend(c.accent_ink, paper, lit(GO)) };
        back.draw_lit(if stage == Stage::Ready { Icon::RecordDot } else { Icon::StopSquare }, &flip(bx(px(rules::EDGE), 0, px(16.0), size.h)), 16.0 * scale, ink, lit(GO));
        back.say(label, &flip(bx(px(37.0), 0, word + 2, size.h)), rules::BODY * scale, ink, Align::Left);

        if stage == Stage::Ready {
            for i in 0..2usize {
                // two switches: colour and icon both say whether that sound will be in the video
                let name = l(if i == 1 { S::Microphone } else { S::PcSound });
                let (start, text) = (x, measure(name, rules::LABEL * scale, Face::Ui).w);
                let id = PC_SOUND + i as i32;
                cell(&mut x, text + px(46.0), id, if on[i] { c.ink } else { anim::blend(panel, c.raise, lit(id)) });
                let colour = if on[i] { paper } else { c.muted };
                back.draw_lit(sound_icon(i, on[i]), &flip(bx(start + px(12.0), 0, px(16.0), size.h)), 16.0 * scale, colour, lit(id));
                back.say(name, &flip(bx(start + px(34.0), 0, text + 2, size.h)), rules::LABEL * scale, colour, Align::Left);
                if i == 1 {
                    divide(start);
                }
            }
            for (i, each) in ALL_LINES.iter().enumerate() {
                let chosen = self.lines == *each;
                let id = LINES_1080 + i as i32;
                // ink, so only Record is orange
                let r = cell(&mut x, measure(&name_of(*each), rules::LABEL * scale, Face::Ui).w + px(22.0), id, if chosen { c.ink } else { anim::blend(panel, c.raise, lit(id)) });
                back.say(&name_of(*each), &r, rules::LABEL * scale, if chosen { paper } else { c.ink }, Align::Centre);
            }
            if self.roomy {
                let rest = size.w - x - px(HEIGHT) + 1;
                let r = cell(&mut x, rest, NONE, panel);
                back.say(&self.note(), &r, rules::LABEL * scale, c.muted, Align::Centre);
            }
            let rest = size.w - x;
            let close = cell(&mut x, rest, CLOSE, anim::blend(panel, c.raise, lit(CLOSE)));
            back.draw_lit(Icon::Close, &close, 16.0 * scale, c.ink, lit(CLOSE));
        } else {
            let time = cell(&mut x, px(84.0) + 1, NONE, panel);
            let s = self.seconds;
            let text = if s < 3600 { format!("{}:{:02}", s / 60, s % 60) } else { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) };
            if stage == Stage::Saving {
                back.say(l(S::Saving), &time, rules::LABEL * scale, c.muted, Align::Centre);
            } else {
                back.write(&text, &time, rules::BODY * scale, c.ink, Align::Centre, Face::Mono, false);
            }
            for i in 0..2usize {
                if !self.sound {
                    break;
                }
                let id = PC_SOUND + i as i32;
                let start = x;
                let fill = if stage == Stage::Saving { panel } else if on[i] { c.ink } else { anim::blend(panel, c.raise, lit(id)) };
                let width = if i == 1 { size.w - x } else { px(HEIGHT) };
                let r = cell(&mut x, width, if stage == Stage::Recording { id } else { NONE }, fill);
                back.draw_lit(sound_icon(i, on[i]), &r, 16.0 * scale, if stage != Stage::Saving && on[i] { paper } else { c.muted }, lit(id));
                if i == 1 {
                    divide(start);
                }
            }
        }
        self.back.edge(scale);
        self.back.end();
        crate::glass::outline(self.hwnd, size, scale);
        self.zones = zones;
        if speak::asked() && !self.hwnd.is_invalid() {
            speak::note(self.hwnd, self.parts());
        }
    }

    /// The same for whoever cannot see it: what can be pressed, and how it is called.
    pub fn parts(&self) -> Vec<Part> {
        let part = |&(place, id): &(Rect, i32)| {
            let (kind, name, on) = match id {
                GO => (Kind::Button, l(if self.stage == Stage::Ready { S::Record } else { S::Stop }).to_string(), false),
                PC_SOUND => (Kind::Switch, l(S::PcSound).to_string(), self.on[0]),
                MICROPHONE => (Kind::Switch, l(S::Microphone).to_string(), self.on[1]),
                CLOSE => (Kind::Button, l(S::Close).to_string(), false),
                _ => {
                    let lines = ALL_LINES[(id - LINES_1080) as usize];
                    (Kind::Choice, name_of(lines), self.lines == lines)
                }
            };
            Part { kind, name, on, place, id, ..Default::default() }
        };
        self.zones.iter().map(part).collect()
    }

    fn choose(&mut self, id: i32) {
        match id {
            GO => self.toggle(),
            CLOSE => self.end(),
            PC_SOUND | MICROPHONE => self.switch_sound((id - PC_SOUND) as usize),
            _ => {
                let s = settings();
                s.load(); // the tray app may have saved something since this process started
                self.lines = ALL_LINES[(id - LINES_1080) as usize];
                s.video_lines = self.lines;
                s.save();
                self.refit();
            }
        }
    }

    /// Under the area when there is room, otherwise inside its lower edge. It can be dragged anywhere.
    pub fn show(&mut self) {
        let area = self.area;
        let screen = screen_at(&screens(), point((area.left + area.right) / 2, (area.top + area.bottom) / 2));
        self.lines = video_lines(&screen);
        self.on = [settings().video_pc_sound, settings().video_mic];
        self.fit_to(screen.work.w() - (16.0 * screen.scale) as i32, screen.scale);
        let size = self.size();
        let left = screen.work.left + self.px(8.0);
        let x = ((area.left + area.right - size.w) / 2).min(left.max(screen.work.right - size.w - self.px(8.0))).max(left);
        let mut y = area.bottom + self.px(12.0);
        if y + size.h > screen.work.bottom {
            y = area.bottom.min(screen.work.bottom) - size.h - self.px(16.0);
        }
        self.outline.around(area, screen.scale);
        // Taking no focus means the program being filmed keeps it.
        let place = bx(x, y, size.w, size.h);
        open_window(self as *mut RecordBar, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, WS_POPUP, place, BAR_TITLE);
        round_window(self.hwnd, true);
        unsafe {
            _ = SetWindowDisplayAffinity(self.hwnd, WDA_EXCLUDEFROMCAPTURE);
            self.render();
            self.motion.arrive(self.hwnd, place, (0, self.px(10.0)));
            _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            _ = windows::Win32::Graphics::Gdi::UpdateWindow(self.hwnd);
        }
        timer(self.hwnd, 2, 20);
    }

    fn refresh(&mut self) {
        self.render();
        dirty(self.hwnd, None);
    }

    /// Keeps the start side where it is, so Stop appears under the pointer that pressed Record.
    fn refit(&mut self) {
        self.motion.settle(self.hwnd);
        let r = window_rect(self.hwnd);
        let size = self.size();
        self.render();
        unsafe {
            _ = SetWindowPos(self.hwnd, None, if settings().arabic { r.right - size.w } else { r.left }, r.top, size.w, size.h, SWP_NOZORDER | SWP_NOACTIVATE);
            dirty(self.hwnd, None);
            _ = windows::Win32::Graphics::Gdi::UpdateWindow(self.hwnd);
        }
    }

    fn zone_at(&self, p: Point) -> i32 {
        self.zones.iter().find(|z| z.0.has(p)).map_or(NONE, |z| z.1)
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

    /// Says what is wrong when it is not.
    fn available(&self, source: Source) -> bool {
        let problem = probe_sound(source);
        if problem == SoundProblem::None {
            return true;
        }
        if source == Source::Pc {
            show_toast_of(ToastKind::Problem, l(S::NoPcSound), l(S::NoPcSoundNote));
        } else if problem == SoundProblem::Blocked {
            show_toast_of(ToastKind::Problem, l(S::MicBlocked), l(S::MicBlockedNote));
        } else {
            show_toast_of(ToastKind::Problem, l(S::NoMic), l(S::NoMicNote));
        }
        false
    }

    /// Before recording this is a choice to remember. During it, a way to mute for a moment.
    fn switch_sound(&mut self, which: usize) {
        let source = if which == 0 { Source::Pc } else { Source::Mic };
        if !self.on[which] && !self.available(source) {
            return;
        }
        self.on[which] = !self.on[which];
        if self.stage == Stage::Recording {
            self.recorder.hear(source, self.on[which]);
            return self.refresh();
        }
        let s = settings();
        s.load();
        s.video_pc_sound = self.on[0];
        s.video_mic = self.on[1];
        s.save();
        self.refit();
    }

    /// Start, or stop and save.
    pub fn toggle(&mut self) {
        if self.stage == Stage::Recording {
            return self.save();
        }
        if self.stage != Stage::Ready {
            return;
        }
        // Better to hear about a missing microphone now than after an hour of talking.
        for i in 0..2 {
            if self.on[i] && !self.available(if i == 0 { Source::Pc } else { Source::Mic }) {
                self.on[i] = false;
                return self.refit();
            }
        }
        self.sound = self.on[0] || self.on[1];
        make_folder(&settings().folder);
        let now = local_time();
        self.path = format!("{}\\Snipt {:04}-{:02}-{:02} at {:02}.{:02}.{:02}.mp4", settings().folder, now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond);
        self.seconds = 0;
        self.stage = Stage::Recording;
        stop_timer(self.hwnd, 2);
        self.refit();
        self.recorder.start(self.area, self.lines, self.on[0], self.on[1], &self.path);
        timer(self.hwnd, 1, 100);
    }

    fn close_windows(&mut self) {
        anim::no_more_frames(self.hwnd);
        destroy(self.outline.hwnd);
        destroy(self.hwnd); // gone, not hidden: while this window exists, Snipt counts as recording
    }

    fn save(&mut self) {
        stop_timer(self.hwnd, 1);
        self.stage = Stage::Saving;
        self.refit();
        self.recorder.stop();
        self.stage = Stage::Finished;
        self.close_windows();
        let (problem, frames) = (self.recorder.problem(), self.recorder.counts().frames);
        if problem == Problem::None && frames > 0 {
            let mut note = Note { title: l(if copy_file_path(&self.path) { S::SavedAndCopied } else { S::Saved }).to_string(), file: self.path.clone(), ..Default::default() };
            note.text = if self.recorder.sound_missing() { l(S::SoundMissing).to_string() } else { leaf(&self.path).to_string() };
            if self.recorder.seconds() <= GIF_SECONDS as f64 {
                note.gif = (self.area.w(), self.area.h()); // the file may hold it enlarged; a GIF need not
            }
            show_toast(note);
        } else {
            let disk = problem == Problem::WriteFailed || problem == Problem::None;
            if !disk || frames == 0 {
                unsafe { _ = DeleteFileW(PCWSTR(wide(&self.path).as_ptr())) }; // nothing usable in it
            }
            show_toast_of(ToastKind::Problem, l(S::VideoFailed), l(if disk { S::SaveFailedNote } else { S::VideoFailedNote }));
        }
    }

    /// Put it away; anything recorded is saved.
    pub fn end(&mut self) {
        if self.stage == Stage::Recording {
            return self.save();
        }
        if self.stage != Stage::Ready {
            return;
        }
        self.stage = Stage::Finished;
        stop_timer(self.hwnd, 2);
        destroy(self.outline.hwnd);
        if self.motion.leave(self.hwnd, (0, self.px(8.0))) {
            self.close_windows();
        }
    }
}

impl Window for RecordBar {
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
            WM_PAINT => paint(hwnd, &self.back),
            WM_ERASEBKGND => return LRESULT(1),
            WM_GETOBJECT => return speak::answer(hwnd, w, lp, || self.parts()).unwrap_or_else(|| default_on(self, message, w, lp)),
            crate::WM_PRESS => {
                if self.stage != Stage::Finished && self.zones.iter().any(|z| z.1 == w.0 as i32) {
                    self.choose(w.0 as i32);
                }
            }
            WM_NCDESTROY => {
                speak::forget(hwnd);
                return default_on(self, message, w, lp);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            // from the tray app
            WM_SNIPT => {
                if w.0 != 0 {
                    self.toggle()
                } else {
                    self.end()
                }
            }
            WM_FRAME => {
                anim::frame_taken(hwnd);
                let step = self.motion.step(hwnd);
                if step == Step::Left {
                    self.close_windows();
                    return LRESULT(0);
                }
                let mut lit = false;
                for glow in &mut self.glow {
                    lit |= glow.step(crate::rules::FADE);
                }
                if lit {
                    self.refresh();
                } else if step != Step::Moving {
                    anim::no_more_frames(hwnd);
                }
            }
            WM_TIMER => {
                if w.0 == 2 && self.stage == Stage::Ready && self.giving_up.enough(key_down(VK_ESCAPE), ticks()) {
                    self.end();
                } else if w.0 == 1 && self.stage == Stage::Recording {
                    if !self.recorder.running() {
                        self.save(); // it stopped by itself, so say why
                    } else if self.recorder.seconds() as i32 != self.seconds {
                        self.seconds = self.recorder.seconds() as i32;
                        self.refresh();
                    }
                }
            }
            WM_MOUSEMOVE => unsafe {
                let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                _ = TrackMouseEvent(&mut track);
                let id = self.zone_at(p);
                if id != self.hot {
                    self.point_at(id);
                }
            },
            0x02A3 /* WM_MOUSELEAVE */ => self.point_at(NONE),
            WM_LBUTTONDOWN => unsafe {
                if self.stage == Stage::Finished {
                    return LRESULT(0);
                }
                self.pressed = self.zone_at(p);
                if self.pressed != NONE {
                    SetCapture(hwnd);
                } else {
                    self.motion.settle(hwnd);
                    _ = ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))); // the rest of the strip drags it
                }
            },
            WM_LBUTTONUP => {
                unsafe { _ = ReleaseCapture() };
                let id = std::mem::replace(&mut self.pressed, NONE);
                if id == NONE || self.zone_at(p) != id {
                    return LRESULT(0);
                }
                self.choose(id);
            }
            WM_SETCURSOR => unsafe {
                SetCursor(LoadCursorW(None, if self.hot != NONE { IDC_HAND } else { IDC_ARROW }).ok());
                return LRESULT(1);
            },
            WM_QUERYENDSESSION => {
                self.recorder.stop(); // finish the file before Windows shuts down
                return LRESULT(1);
            }
            _ => return default_on(self, message, w, lp),
        }
        LRESULT(0)
    }
}

/// The short process that records one video.
pub fn record_main(wanted: Rect) -> i32 {
    if !recorder_window().is_invalid() {
        return 0;
    }
    unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        settings().load();
        // the clipboard needs an owner
        set_main_window(CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap_or_default());
        let mut bar = Box::new(RecordBar { area: video_area(wanted, &screens()), ..Default::default() });
        bar.show();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            sweep_retired();
            // the note closing is itself a message, so this is always reached
            if bar.stage == Stage::Finished && bar.hwnd.is_invalid() && !toast_on_screen() {
                break;
            }
        }
    }
    0
}
