//! The one style of the kit: Dockt, Kept, Typt and Snipt all carry this same file, unchanged.
//!
//! It holds the list of styles with their names, the colours, and the small file through which the programs
//! tell each other which style is chosen. Dockt's list is the standard: a style is added here, and every
//! program gets it. Nothing in here needs anything but Rust's own library and `colour.rs`, so it
//! builds the same everywhere.
//!
//! How the programs agree:
//! - `%LOCALAPPDATA%\Kashkool Kit\style.txt` holds the shared style. Dockt writes it whenever its style changes.
//! - A program follows it as long as nobody chose a style in that program itself (`Own::follow`).
//! - "Make it universal" in any program writes that program's style with a new `stamp`. A new stamp is taken
//!   by every program, also by one that had a style of its own, and that one follows again from then on.
//! - Without the file (Dockt is not there, nothing was made universal) a program keeps its own style, which
//!   starts as the same one Dockt starts with.
//! - A style someone made (`Made`) travels as one of the eight, its base, and beside it only what is different.
//!   A program that knows nothing of made styles reads the base and its colour, and wears that.
#![allow(dead_code)]

use crate::colour;
use std::path::PathBuf;

/// The shapes a style is drawn in: every style has its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// A solid sheet, small corners, one thin line, everything lined up along the bottom.
    Windows,
    /// The Mac before liquid glass: solid, round, centred titles, three lights, striped rows.
    Mac,
    /// One sheet of glass that bends what is behind it at its rim (`lens.rs`).
    Liquid,
    /// Windows 7: a glossy frame of glass around a solid page.
    Aero,
    /// No pane at all: one thin line around, a strip of thin film under every row, and what is behind stays sharp.
    Clear,
    /// Tiled edge to edge: square, monospace, words where the others have icons.
    Linux,
    /// The house style of Kashkool: grid paper, thick outlines, a hard shadow set off to one side.
    Kashkool,
    /// Milky, very round, soft, with a little grain and no line.
    Frosted,
}

/// How the icons of a style are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icons {
    /// Lines this many quarters of a unit thick, on a grid of 24.
    Line(u8),
    /// Filled shapes in the style's colour.
    Solid,
    /// Lines with a faint filling.
    Soft,
    /// Lines in a square box of their own.
    Boxed,
    /// None: a short word or a sign from the keyboard.
    Words,
}

/// How things appear and move. All of it runs on springs or curves that start at once and end softly.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Motion {
    /// Thousandths of a second to open and to close.
    pub open: u16,
    pub close: u16,
    /// How big a panel is as it starts to open (1: its own size), and from how far away it comes, in units.
    pub from: f32,
    pub slide: f32,
    /// How a spring settles: 1 without overshoot, less with a little.
    pub damping: f32,
    /// What a button shrinks to while it is held down; Kashkool moves into its shadow instead.
    pub press: f32,
}

/// The shadow under a panel, in units: how far down and to the side, how soft, and how dark.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub a: f32,
}

/// One style: its name, its shape, and what its grounds are made of: 1 solid, 3 the glass of Windows 7,
/// 4 frosted glass, 5 clear, 8 liquid glass (`lens.rs`).
#[derive(Clone, Copy)]
pub struct Style {
    pub name: &'static str,
    pub shape: Shape,
    pub back: usize,
    /// The corners of a panel, of a row or button, and of a big button or tile, in units.
    pub corners: [f32; 3],
    /// How thick the line around a panel is, in units. 0: none.
    pub edge: f32,
    pub shadow: Shadow,
    /// The letters: monospace everywhere, titles in capitals, and the weights of running words and of titles.
    pub mono: bool,
    pub capitals: bool,
    pub weights: [u16; 2],
    pub icons: Icons,
    /// Is a panel's title in the middle?
    pub centred: bool,
    /// The space between two rows, in units.
    pub gap: f32,
    /// How much grain lies on the pane, 0 to 1: `grain`.
    pub grain: f32,
    pub motion: Motion,
}

const fn motion(open: u16, close: u16, from: f32, slide: f32, damping: f32, press: f32) -> Motion {
    Motion { open, close, from, slide, damping, press }
}
const fn shadow(x: f32, y: f32, blur: f32, a: f32) -> Shadow {
    Shadow { x, y, blur, a }
}

/// The styles, in the order they are offered. A name is what is written to the files, so none is ever renamed
/// without a line in `BEFORE`.
#[rustfmt::skip]
pub const STYLES: [Style; 8] = [
    Style { name: "Windows", shape: Shape::Windows, back: 1, corners: [8., 4., 4.], edge: 1., shadow: shadow(0., 8., 18., 0.4),
        mono: false, capitals: false, weights: [400, 600], icons: Icons::Line(6), centred: false, gap: 2., grain: 0.,
        motion: motion(220, 140, 1., 24., 1., 0.98) },
    Style { name: "Mac", shape: Shape::Mac, back: 1, corners: [12., 6., 12.], edge: 0.5, shadow: shadow(0., 28., 60., 0.6),
        mono: false, capitals: false, weights: [400, 700], icons: Icons::Solid, centred: true, gap: 0., grain: 0.,
        motion: motion(280, 180, 0.94, 0., 0.86, 0.97) },
    Style { name: "Liquid Glass", shape: Shape::Liquid, back: 8, corners: [22., 14., 18.], edge: 1., shadow: shadow(0., 14., 40., 0.32),
        mono: false, capitals: false, weights: [600, 600], icons: Icons::Line(8), centred: false, gap: 2., grain: 0.,
        motion: motion(420, 240, 0.9, 0., 0.8, 0.97) },
    Style { name: "Aero", shape: Shape::Aero, back: 3, corners: [8., 3., 4.], edge: 1., shadow: shadow(0., 0., 16., 0.66),
        mono: false, capitals: false, weights: [400, 400], icons: Icons::Solid, centred: false, gap: 2., grain: 0.,
        motion: motion(260, 180, 0.97, 0., 1., 1.) },
    Style { name: "Clear", shape: Shape::Clear, back: 5, corners: [18., 12., 12.], edge: 1., shadow: shadow(0., 0., 0., 0.),
        mono: false, capitals: false, weights: [500, 600], icons: Icons::Line(7), centred: false, gap: 6., grain: 0.,
        motion: motion(240, 160, 1., 8., 1., 0.98) },
    Style { name: "Linux", shape: Shape::Linux, back: 1, corners: [0., 0., 0.], edge: 2., shadow: shadow(0., 0., 0., 0.),
        mono: true, capitals: false, weights: [400, 700], icons: Icons::Words, centred: false, gap: 0., grain: 0.,
        motion: motion(160, 110, 1., 40., 1., 1.) },
    Style { name: "Kashkool", shape: Shape::Kashkool, back: 1, corners: [0., 0., 0.], edge: 2., shadow: shadow(8., 8., 0., 1.),
        mono: false, capitals: true, weights: [500, 800], icons: Icons::Boxed, centred: false, gap: 0., grain: 0.,
        motion: motion(240, 150, 1., 12., 0.9, 1.) },
    Style { name: "Frosted", shape: Shape::Frosted, back: 4, corners: [30., 18., 20.], edge: 0., shadow: shadow(0., 20., 50., 0.26),
        mono: false, capitals: false, weights: [500, 600], icons: Icons::Soft, centred: false, gap: 2., grain: 0.5,
        motion: motion(360, 220, 0.98, 10., 1., 0.97) },
];

/// The notch floats in every style: this far below the top edge of the screen, in units. Nothing joins it to the edge.
/// The strip kept free for it is `NOTCH_GAP` above it, the notch, and as much below.
pub const NOTCH_GAP: f32 = 7.;
/// How tall it is while it is small.
pub const NOTCH_HIGH: f32 = 32.;
/// How round the notch is at most once it has grown into a board.
pub const NOTCH_ROUND: f32 = 30.;

impl Style {
    /// Do Linux and Kashkool keep their square corners? They do, also on the notch.
    pub fn square(&self) -> bool {
        self.corners[0] <= 0.
    }

    /// The corner of a notch that is `high` units tall: a full pill while it is small, square in the square styles.
    pub fn notch(&self, high: f32) -> f32 {
        if self.square() { 0. } else { (high / 2.).clamp(0., NOTCH_ROUND) }
    }
}

/// The style every program starts with.
pub const START: &str = "Windows";

/// Names that are no longer offered: the style that stands in, and the colour (0 for none) it brings along.
pub const BEFORE: [(&str, &str, u32); 61] = [
    ("Island", "Liquid Glass", 0), ("Liquid", "Liquid Glass", 0), ("Midnight", "Windows", 0), ("Pure black", "Windows", 0),
    ("Pure white", "Windows", 0), ("Wallpaper", "Windows", 0), ("Terminal", "Linux", 0), ("GNOME", "Linux", 0),
    ("Plasma", "Linux", 0), ("Tiling", "Linux", 0), ("Vista", "Aero", 0x5FD8CC), ("Sand", "Windows", 0xE0A66A),
    ("Rose", "Windows", 0xF58CA8), ("Forest", "Windows", 0x7CCB98), ("Ocean", "Windows", 0x6CC4E8), ("Lavender", "Windows", 0xB5A0F5),
    ("Graphite", "Windows", 0xA9B1BD), ("Black", "Windows", 0), ("Sunset", "Windows", 0xFF9E6B), ("Mint", "Windows", 0x6FE3B8),
    ("Coffee", "Windows", 0xD6A66E), ("Neon", "Windows", 0xFF5CD0), ("Glass", "Liquid Glass", 0), ("Wall glass", "Liquid Glass", 0),
    ("Black glass", "Windows", 0), ("Charcoal", "Windows", 0), ("Black ice", "Windows", 0x4CC2FF), ("Black gold", "Windows", 0xE8C36A),
    ("Black rose", "Windows", 0xFF7AA8), ("Black mint", "Windows", 0x5EEAD4), ("Black lines", "Linux", 0), ("White glass", "Windows", 0),
    ("Milk", "Windows", 0), ("Paper", "Windows", 0xE39A78), ("Snow", "Windows", 0x79A8FF), ("Frost", "Windows", 0x79A8FF),
    ("White lines", "Kashkool", 0), ("Sequoia", "Mac", 0x0A84FF), ("KDE", "Linux", 0), ("Ubuntu", "Linux", 0xE95420),
    ("Nord", "Linux", 0x88C0D0), ("Dracula", "Linux", 0xBD93F9), ("Catppuccin", "Linux", 0xCBA6F7), ("Gruvbox", "Linux", 0xFE8019),
    ("Tokyo Night", "Linux", 0x7AA2F7), ("Solarized", "Windows", 0x2AA198), ("Rose Pine", "Linux", 0xEBBCBA), ("Smoke", "Clear", 0),
    ("Clear smoke", "Clear", 0), ("Milk glass", "Frosted", 0), ("Clear milk", "Clear", 0), ("Wall frost", "Frosted", 0),
    ("Ocean glass", "Frosted", 0x6CC4E8), ("Rose glass", "Frosted", 0xF58CA8), ("Forest glass", "Frosted", 0x7CCB98), ("Lavender glass", "Frosted", 0xB5A0F5),
    ("Sunset glass", "Frosted", 0xFF9E6B), ("Mint glass", "Frosted", 0x6FE3B8), ("Midnight glass", "Frosted", 0x86A3FF), ("Neon glass", "Frosted", 0xFF5CD0),
    ("Gold glass", "Frosted", 0xE8C36A),
];

/// The old ones that were dark whatever Windows was set to: people who had them stay dark.
const DARK_BEFORE: [&str; 6] = ["Island", "Liquid", "Midnight", "Pure black", "Terminal", "Tiling"];
fn was_dark(name: &str) -> Option<bool> {
    DARK_BEFORE.iter().any(|d| d.eq_ignore_ascii_case(name.trim())).then_some(true)
}

/// What the numbers of colours meant before the wheel, for settings that were written then.
const TONES_BEFORE: [u32; 36] = [
    0, 0xA9B1BD, 0xE0A66A, 0xF58CA8, 0x7CCB98, 0x6CC4E8, 0xB5A0F5, 0x86A3FF, 0xE6E6E6, 0x6EE81C, 0x7FBDF7, 0x5FD8CC, 0xFF9E6B, 0x6FE3B8, 0xD6A66E,
    0xFF5CD0, 0xFFFFFF, 0x4CC2FF, 0xE8C36A, 0xFF7AA8, 0x5EEAD4, 0xFFFFFF, 0xE39A78, 0x79A8FF, 0x0A84FF, 0x78AEED, 0x3DAEE9, 0xE95420, 0x88C0D0, 0xBD93F9,
    0xCBA6F7, 0xFE8019, 0x7AA2F7, 0x2AA198, 0xEBBCBA, 0x1A84FF,
];

/// Corners of Liquid Glass and of things that are not part of a style, in units that Windows scales with the screen.
pub const PANEL: f32 = 22.;
pub const CARD: f32 = 12.;
pub const ROW: f32 = 8.;
pub const CHIP: f32 = 4.;

/// Where a name stands in `STYLES`. An old name gives the style that stands in for it, and its colour.
pub fn find(name: &str) -> Option<(usize, u32)> {
    let name = name.trim();
    if let Some(i) = STYLES.iter().position(|s| s.name.eq_ignore_ascii_case(name)) {
        return Some((i, 0));
    }
    let (_, now, tone) = BEFORE.iter().find(|b| b.0.eq_ignore_ascii_case(name))?;
    Some((STYLES.iter().position(|s| s.name == *now)?, *tone))
}

fn hex(value: &str) -> Option<u32> {
    u32::from_str_radix(value, 16).ok().filter(|c| value.len() == 6 && *c <= 0xFFFFFF)
}
fn written_hex(colour: Option<u32>) -> String {
    colour.map(|c| format!("{c:06X}")).unwrap_or_default()
}
/// The colour that a number stood for before the wheel. 0 was the style's own.
fn before(value: &str) -> Option<u32> {
    TONES_BEFORE.get(value.parse::<usize>().ok()?).copied().filter(|c| *c > 0)
}

/// A style someone made: one of the eight as its base, which says how things are drawn, and what is different from it.
/// None: as the base has it. Sizes and places of a dock or a notch are not part of a style.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Made {
    pub name: String,
    /// A name in `STYLES`.
    pub base: String,
    /// What is chosen with the style: `Own::colour` and `Own::dark`.
    pub colour: Option<u32>,
    pub dark: Option<bool>,
    /// The colour of the panels. The words turn black or white by themselves. Where light or dark is chosen the other
    /// way, the same hue is taken in its light or its dark.
    pub ground: Option<u32>,
    /// The colour of the words, made lighter or darker as far as it takes to read them.
    pub text: Option<u32>,
    pub line_colour: Option<u32>,
    /// A second colour beside the accent, for a running dot or the end of a gradient.
    pub second: Option<u32>,
    /// The words keep the chosen colour also where it does not read.
    pub free_text: Option<bool>,
    /// How much is seen through the panels, 0 (solid) to 1. The words get more ground under them where they need it.
    pub clear: Option<f32>,
    /// How far what is behind is blurred, in pixels of the screen each way (Aero and frosted glass).
    pub blur: Option<f32>,
    pub grain: Option<f32>,
    /// The shine on bars and buttons, 0 to 1.
    pub shine: Option<f32>,
    /// The corners of a panel, in units. Rows and tiles follow in proportion.
    pub round: Option<f32>,
    /// How thick the line around a panel is, in units.
    pub line: Option<f32>,
    /// How strong the shadow is, and how fast everything moves: 1 is as the base has it.
    pub shadow: Option<f32>,
    pub speed: Option<f32>,
    /// Light around a panel in the accent colour, 0 to 1.
    pub glow: Option<f32>,
    pub mono: Option<bool>,
    pub capitals: Option<bool>,
    pub bold: Option<bool>,
}

/// The least and the most of every number, in the order of `Made::numbers`.
pub const LIMITS: [(&str, f32, f32); 9] = [("clear", 0., 1.), ("blur", 0., 60.), ("grain", 0., 1.), ("shine", 0., 1.), ("round", 0., 40.), ("line", 0., 4.), ("shadow", 0., 2.), ("speed", 0.5, 2.), ("glow", 0., 1.)];

impl Made {
    fn numbers(&mut self) -> [&mut Option<f32>; 9] {
        [&mut self.clear, &mut self.blur, &mut self.grain, &mut self.shine, &mut self.round, &mut self.line, &mut self.shadow, &mut self.speed, &mut self.glow]
    }
    fn colours(&mut self) -> [(&'static str, &mut Option<u32>); 5] {
        [("colour", &mut self.colour), ("ground", &mut self.ground), ("text", &mut self.text), ("line_colour", &mut self.line_colour), ("second", &mut self.second)]
    }
    fn switches(&mut self) -> [(&'static str, &mut Option<bool>); 5] {
        [("dark", &mut self.dark), ("mono", &mut self.mono), ("capitals", &mut self.capitals), ("bold", &mut self.bold), ("free_text", &mut self.free_text)]
    }

    /// One line of plain letters: `name=Night sea;base=Frosted;ground=0B2A3C;clear=0.35`. What is not one of Rust's
    /// plain letters or digits in the name is written as its number, so that every settings file keeps it.
    pub fn line(&self) -> String {
        let mut m = self.clone();
        let name: String = m.name.trim().chars().take(40).map(|c| if c.is_ascii_alphanumeric() || " -_".contains(c) { c.to_string() } else { format!("~{:X}.", c as u32) }).collect();
        let mut out = format!("name={name};base={}", m.base);
        for (key, c) in m.colours() {
            if let Some(c) = c {
                out += &format!(";{key}={c:06X}");
            }
        }
        for (key, on) in m.switches() {
            if let Some(on) = on {
                out += &format!(";{key}={}", *on as u8);
            }
        }
        for (n, (key, ..)) in m.numbers().into_iter().zip(LIMITS) {
            if let Some(n) = n {
                out += &format!(";{key}={}", (*n * 100.).round() / 100.);
            }
        }
        out
    }

    /// The way back. None where there is no base this program knows. What it does not know is left out.
    pub fn read(line: &str) -> Option<Made> {
        let mut m = Made::default();
        for part in line.trim().split(';') {
            let Some((key, value)) = part.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            match key {
                "name" => {
                    let mut rest = value;
                    while let Some((plain, after)) = rest.split_once('~') {
                        m.name += plain;
                        let (number, after) = after.split_once('.')?;
                        m.name.extend(u32::from_str_radix(number, 16).ok().and_then(char::from_u32).filter(|c| !c.is_control()));
                        rest = after;
                    }
                    m.name += rest;
                }
                "base" => m.base = STYLES[find(value)?.0].name.into(),
                _ => {}
            }
            for (name, c) in m.colours() {
                if name == key {
                    *c = hex(value);
                }
            }
            for (name, on) in m.switches() {
                if name == key {
                    *on = match value { "1" => Some(true), "0" => Some(false), _ => None };
                }
            }
            for (n, (name, least, most)) in m.numbers().into_iter().zip(LIMITS) {
                if name == key {
                    *n = value.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(least, most));
                }
            }
        }
        (!m.base.is_empty()).then_some(m)
    }

    /// Everything about the base that is another here: corners, line, shadow, letters, motion, and what it is made of.
    fn style(&self) -> Style {
        let mut s = STYLES[find(&self.base).map_or(0, |f| f.0)];
        if let Some(clear) = self.clear {
            s.back = if clear <= 0. { 1 } else if s.back == 1 { 4 } else { s.back };
        }
        if let Some(round) = self.round {
            let [panel, row, tile] = s.corners;
            let by = if panel > 0. { round / panel } else { 0. };
            s.corners = if panel > 0. { [round, row * by, tile * by] } else { [round, round / 2., round / 2.] };
        }
        s.edge = self.line.unwrap_or(s.edge);
        if let Some(much) = self.shadow {
            if s.shadow.a <= 0. {
                s.shadow = shadow(0., 12., 32., 0.3);
            }
            s.shadow.a = (s.shadow.a * much).min(1.);
        }
        s.mono = self.mono.unwrap_or(s.mono);
        s.capitals = self.capitals.unwrap_or(s.capitals);
        s.weights = match self.bold { None => s.weights, Some(true) => [600, 800], Some(false) => [400, 600] };
        s.grain = self.grain.unwrap_or(s.grain);
        if let Some(speed) = self.speed {
            s.motion.open = (s.motion.open as f32 / speed) as u16;
            s.motion.close = (s.motion.close as f32 / speed) as u16;
        }
        s
    }

    /// The same as something that stays for as long as the program runs, as the eight do. Each is made once.
    fn kept(&self) -> &'static Style {
        static ALL: std::sync::Mutex<Vec<(String, &'static Style)>> = std::sync::Mutex::new(Vec::new());
        let line = self.line();
        let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, had)) = all.iter().rev().find(|a| a.0 == line) {
            return had;
        }
        let name: &'static str = Box::leak(self.name.clone().into_boxed_str());
        let made: &'static Style = Box::leak(Box::new(Style { name, ..self.style() }));
        if all.len() > 200 {
            all.drain(..100);
        }
        all.push((line, made));
        made
    }
}

/// The styles someone made and saved, one line each, for every program to offer: `own.txt` beside the shared style.
pub fn own_file() -> Option<PathBuf> {
    Some(folder()?.join("own.txt"))
}
pub fn saved() -> Vec<Made> {
    let text = own_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    text.lines().filter_map(Made::read).filter(|m| !m.name.is_empty()).collect()
}
/// Keeps it under its name, in the place of one that has the same name.
pub fn save(made: &Made) -> bool {
    let mut all = saved();
    match all.iter_mut().find(|m| m.name == made.name) {
        Some(had) => *had = made.clone(),
        None => all.push(made.clone()),
    }
    write_saved(&all)
}
pub fn forget(name: &str) -> bool {
    let all: Vec<Made> = saved().into_iter().filter(|m| m.name != name).collect();
    write_saved(&all)
}
fn write_saved(all: &[Made]) -> bool {
    let Some(file) = own_file() else { return false };
    put(&file, &all.iter().map(|m| m.line() + "\r\n").collect::<String>())
}

/// What one program has chosen, and whether it goes with the others.
#[derive(Clone, PartialEq, Debug)]
pub struct Own {
    /// A name in `STYLES`.
    pub look: String,
    /// The colour chosen on the wheel, 0xRRGGBB; None: the style's own.
    pub colour: Option<u32>,
    /// None: as Windows is set.
    pub dark: Option<bool>,
    /// Goes with the shared style. Off once a style was chosen in this program itself.
    pub follow: bool,
    /// The last stamp of the shared style this program took.
    pub seen: u64,
    /// The style someone made that is worn, where `look` is its base.
    pub made: Option<Made>,
}

impl Default for Own {
    fn default() -> Self {
        Own { look: START.into(), colour: None, dark: None, follow: true, seen: 0, made: None }
    }
}

impl Own {
    /// From the lines of a settings file: `kit_style=`, `kit_style_colour=`, `kit_style_dark=`, `kit_style_follow=`, `kit_style_seen=`, `kit_style_made=`.
    /// Returns whether the line was one of them.
    pub fn line(&mut self, key: &str, value: &str) -> bool {
        let value = value.trim();
        match key.trim() {
            "kit_style" => {
                if let Some((i, tone)) = find(value) {
                    self.look = STYLES[i].name.into();
                    self.dark = was_dark(value);
                    if tone > 0 {
                        self.colour = Some(tone);
                    }
                }
            }
            "kit_style_colour" => self.colour = hex(value),
            "kit_style_tone" => self.colour = before(value).or(self.colour),
            "kit_style_dark" => self.dark = match value { "1" => Some(true), "0" => Some(false), _ => self.dark },
            "kit_style_follow" => self.follow = value != "0",
            "kit_style_made" => self.made = Made::read(value),
            "kit_style_seen" => self.seen = value.parse().unwrap_or(0),
            _ => return false,
        }
        true
    }

    /// The same lines, to save.
    pub fn lines(&self) -> String {
        let dark = match self.dark { Some(true) => "1", Some(false) => "0", None => "" };
        format!("kit_style={}\r\nkit_style_colour={}\r\nkit_style_dark={dark}\r\nkit_style_follow={}\r\nkit_style_seen={}\r\nkit_style_made={}\r\n", self.look, written_hex(self.colour), self.follow as u8, self.seen, self.worn().map_or(String::new(), |m| m.line()))
    }

    /// The style someone made, where it belongs to the base that is worn.
    pub fn worn(&self) -> Option<&Made> {
        self.made.as_ref().filter(|m| m.base == self.look)
    }

    /// The style with its corners, letters and motion, also where someone made it. Its name is then the made one's.
    pub fn style(&self) -> &'static Style {
        if let Some(made) = self.worn() {
            return made.kept();
        }
        &STYLES[find(&self.look).map_or(0, |f| f.0)]
    }

    /// Someone chose a style in this program itself: it keeps it, whatever the others do, until one of them is
    /// made universal. Dockt is the standard, so its choice is also told to the others (`dockt`).
    pub fn chose(&mut self, look: &str, colour: Option<u32>, dark: Option<bool>, dockt: bool) {
        self.wear(look, colour, dark, None, dockt);
    }

    /// The same for a style someone made.
    pub fn chose_made(&mut self, made: &Made, dockt: bool) {
        self.wear(&made.base, made.colour, made.dark, Some(made.clone()), dockt);
    }

    /// Another colour, or light or dark, for the style that is worn: one that someone made stays.
    pub fn tuned(&mut self, colour: Option<u32>, dark: Option<bool>, dockt: bool) {
        self.wear(&self.look.clone(), colour, dark, self.worn().cloned(), dockt);
    }

    fn wear(&mut self, look: &str, colour: Option<u32>, dark: Option<bool>, made: Option<Made>, dockt: bool) {
        (self.look, self.colour, self.dark, self.made) = (STYLES[find(look).map_or(0, |f| f.0)].name.into(), colour, dark, made);
        if dockt {
            let stamp = Shared::read().map_or(0, |s| s.stamp);
            Shared { look: self.look.clone(), colour, dark, stamp, by: "Dockt".into(), made: self.made.clone() }.write();
            self.seen = stamp;
        } else {
            self.follow = false;
        }
    }

    /// Takes the shared style where this program goes with it. True: the style is another one now; save and
    /// draw again.
    pub fn take(&mut self) -> bool {
        let Some(shared) = Shared::read() else { return false };
        if !self.follow && shared.stamp == self.seen {
            return false;
        }
        let before = self.clone();
        self.follow = true;
        self.seen = shared.stamp;
        if let Some((i, tone)) = find(&shared.look) {
            self.look = STYLES[i].name.into();
            self.colour = shared.colour.or(Some(tone).filter(|t| *t > 0));
            self.dark = shared.dark.or(was_dark(&shared.look));
            self.made = shared.made.filter(|m| m.base == self.look);
        }
        *self != before
    }

    /// "Make it universal": every program takes this one's style, also those that had their own.
    pub fn universal(&mut self, by: &str) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let stamp = now.max(Shared::read().map_or(0, |s| s.stamp) + 1).max(self.seen + 1);
        Shared { look: self.look.clone(), colour: self.colour, dark: self.dark, stamp, by: by.into(), made: self.worn().cloned() }.write();
        self.follow = true;
        self.seen = stamp;
    }
}

/// The style the programs share, as it stands in the file.
#[derive(Clone, PartialEq, Debug)]
pub struct Shared {
    pub look: String,
    pub colour: Option<u32>,
    pub dark: Option<bool>,
    /// Changes only when a style is made universal.
    pub stamp: u64,
    /// The program that wrote it.
    pub by: String,
    pub made: Option<Made>,
}

/// The folder all the programs know. Only tests set `KASHKOOL_STYLE`, so that they never touch someone's own.
pub fn folder() -> Option<PathBuf> {
    if let Some(set) = std::env::var_os("KASHKOOL_STYLE") {
        return Some(PathBuf::from(set));
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Kashkool Kit"))
}

/// The file itself: to read, and to watch for changes.
pub fn file() -> Option<PathBuf> {
    Some(folder()?.join("style.txt"))
}

/// When the file was last written, as a number that is another one after every change. 0: there is none.
pub fn written() -> u64 {
    let changed = file().and_then(|f| std::fs::metadata(f).ok()).and_then(|m| m.modified().ok());
    changed.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64 | 1)
}

impl Shared {
    pub fn read() -> Option<Shared> {
        let text = std::fs::read_to_string(file()?).ok()?;
        let mut s = Shared { look: String::new(), colour: None, dark: None, stamp: 0, by: String::new(), made: None };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "look" => s.look = value.into(),
                "colour" => s.colour = hex(value),
                "tone" => s.colour = s.colour.or(before(value)),
                "dark" => s.dark = match value { "1" => Some(true), "0" => Some(false), _ => None },
                "stamp" => s.stamp = value.parse().unwrap_or(0),
                "by" => s.by = value.into(),
                "made" => s.made = Made::read(value),
                _ => {}
            }
        }
        find(&s.look)?;
        Some(s)
    }

    pub fn write(&self) -> bool {
        let Some(file) = file() else { return false };
        let dark = match self.dark { Some(true) => "1", Some(false) => "0", None => "" };
        let made = self.made.as_ref().map_or(String::new(), |m| format!("made={}\r\n", m.line()));
        put(&file, &format!("look={}\r\ncolour={}\r\ndark={dark}\r\nstamp={}\r\nby={}\r\n{made}", self.look, written_hex(self.colour), self.stamp, self.by))
    }
}

/// Written beside and then put in place, so that nobody reads half a file.
fn put(file: &std::path::Path, text: &str) -> bool {
    if let Some(folder) = file.parent() {
        _ = std::fs::create_dir_all(folder);
    }
    let beside = file.with_extension(format!("{}.tmp", std::process::id()));
    let done = std::fs::write(&beside, text).is_ok() && std::fs::rename(&beside, file).is_ok();
    if !done {
        _ = std::fs::remove_file(&beside);
    }
    done
}

/// A colour and how much of it: red, green, blue as 0xRRGGBB, and 0 to 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tint {
    pub rgb: u32,
    pub a: f32,
}
const fn tint(rgb: u32, a: f32) -> Tint {
    Tint { rgb, a }
}
impl Tint {
    /// This colour lying on `under`, as one solid colour.
    pub fn over(self, under: u32) -> u32 {
        let part = |shift: u32| {
            let (top, low) = ((self.rgb >> shift & 255) as f32, (under >> shift & 255) as f32);
            ((top * self.a + low * (1. - self.a)).round() as u32).min(255) << shift
        };
        part(16) | part(8) | part(0)
    }
}

/// Every colour and size of a style, the same numbers in every program. Corners, shadow, letters, icons and motion
/// are in `STYLES`.
#[derive(Clone, Copy, Debug)]
pub struct Tints {
    pub dark: bool,
    pub shape: Shape,
    /// What the grounds are made of, as in `Style::back`.
    pub back: usize,
    /// The grounds show what is behind them.
    pub glass: bool,
    /// How far what is behind the glass is blurred, in pixels of the screen each way. Liquid Glass has its own (`lens.rs`).
    pub blur: i32,
    /// The colour beside the accent (the accent itself where none was chosen), and the light around a panel, 0 to 1.
    pub second: u32,
    pub glow: f32,
    /// Someone wants the words in a colour that may not read: nothing is done about it.
    pub free: bool,
    /// How strong the shine on bars and buttons is. 0: none.
    pub gloss: f32,
    /// The solid colour of a window, and of a panel on it.
    pub base: u32,
    pub sheet: u32,
    /// The pane of glass: the colour laid over what is behind it, at its thinnest. On Clear there is none.
    pub pane: Tint,
    /// A solid ground for where glass cannot be: always the opposite of the words.
    pub ground: u32,
    /// The part of a window that is read, where it has a ground of its own (Windows, Aero). Nothing elsewhere.
    pub page: Tint,
    /// Clear: the strip of thin film under every row, group and title. Nothing elsewhere.
    pub film: Tint,
    /// The bar with the title, and the words on it. Nothing where it is not set apart.
    pub title: Tint,
    pub on_title: u32,
    /// Every second row of a list (Mac), and the lines of the grid paper, 16 units apart (Kashkool).
    pub stripe: Tint,
    pub grid: Tint,
    pub panel_line: Tint,
    pub text: Tint,
    pub dim: Tint,
    pub faint: Tint,
    pub hover: Tint,
    pub press: Tint,
    /// What is chosen, and the words on it. `mark`: a short upright line in the style's colour stands beside it.
    pub selected: Tint,
    pub selected_hover: Tint,
    pub on_selected: u32,
    pub mark: bool,
    /// The style's colour for buttons and switches, exactly as chosen, the words on it, and the thin line around it
    /// that keeps it from vanishing (the same colour where none is needed).
    pub accent: u32,
    pub on_accent: u32,
    pub accent_edge: u32,
    /// The style's colour for words and thin icons.
    pub accent_text: u32,
    pub field: Tint,
    pub field_line: Tint,
    pub line: Tint,
    pub scrim: Tint,
    /// A button, tile or piece that is not switched on.
    pub card: Tint,
    pub danger: u32,
    pub warn: u32,
    /// Do words lie on a soft shadow (dark) or glow (light)?
    pub halo: bool,
    /// Corners of a row or button, and of a panel.
    pub radius: f32,
    pub panel_radius: f32,
}

/// How far what is behind frosted glass is blurred, in pixels of the screen each way, and how much its colours are
/// raised. Aero blurs less (`blur`).
pub const BLUR: i32 = 28;
pub const VIVID: f32 = 1.35;

/// The blur of a style's glass. Clear has none.
pub fn blur(back: usize) -> i32 {
    match back {
        3 => 8,
        4 => BLUR,
        _ => 0,
    }
}

impl Tints {
    /// How much of the pane's colour lies over a piece of the picture that has the colour `behind`: the thinnest the
    /// style allows, and just as much more as the words need (dark glass over a white page, light glass over a black
    /// one). The same rule in every program.
    pub fn veil(&self, behind: u32) -> f32 {
        let reads = |much: f32| {
            let under = tint(self.pane.rgb, much).over(behind);
            // the words also stand on what is lit under the mouse, and on a page that lets some of it through
            let good = |on: u32| [on, self.hover.over(on)].iter().all(|on| contrast(self.dim.over(*on), *on) >= 4.6);
            good(under) && (self.page.a <= 0. || self.page.a >= 1. || good(self.page.over(under)))
        };
        if self.free || self.back == 5 || reads(self.pane.a) {
            return self.pane.a;
        }
        let (mut low, mut high) = (self.pane.a, 1.);
        for _ in 0..10 {
            let half = (low + high) / 2.;
            if reads(half) { high = half } else { low = half }
        }
        high
    }

    /// The solid colour a row is read on, for drawing without anything behind.
    pub fn under(&self) -> u32 {
        if self.page.a > 0. { self.page.over(self.sheet) } else { self.ground }
    }
}

/// The grain of frosted glass at a pixel of the screen: how much lighter or darker it is there, in steps of 255.
/// The same speck stays where it is, so nothing flickers. `much` is `Style::grain`.
pub fn grain(x: u32, y: u32, much: f32) -> i32 {
    let mut h = (x & 255) << 8 | (y & 255);
    h = h.wrapping_mul(0x9E37_79B1) ^ 0x5BD1_E995;
    h = (h ^ h >> 15).wrapping_mul(0x85EB_CA77);
    h ^= h >> 13;
    // two throws added: mostly little, seldom much
    let throw = (h & 255) as i32 + (h >> 8 & 255) as i32 - 255;
    (throw as f32 * much * 0.11).round() as i32
}

/// The colours of `own`. `windows_dark`: Windows is set to dark. `windows_accent`: Windows' accent for light and
/// for dark. `see_through`: Windows' "Transparency effects" is on and no contrast theme is.
pub fn tints(own: &Own, windows_dark: bool, windows_accent: (u32, u32), see_through: bool) -> Tints {
    let style = own.style();
    let dark = own.dark.unwrap_or(windows_dark);
    let glass = see_through && style.back != 1;
    let of = |d: u32, l: u32| if dark { d } else { l };
    let much = |d: f32, l: f32| if dark { d } else { l };
    let ink = of(0xFFFFFF, 0);
    let i = |d: f32, l: f32| tint(ink, much(d, l));
    let white = |d: f32, l: f32| tint(0xFFFFFF, much(d, l));
    let solid = |d: u32, l: u32| tint(of(d, l), 1.);
    let none = tint(0, 0.);
    // the colour a style has when none was chosen
    let accent = own.colour.unwrap_or(match style.shape {
        Shape::Windows => of(windows_accent.1, windows_accent.0),
        // the blue Macs use behind chosen things: deep enough for white words, as they are there
        Shape::Mac => of(0x1068E6, 0x0063E1),
        Shape::Aero => of(0x4FB3F0, 0x7CC6F5),
        Shape::Linux => of(0x7DCFFF, 0x2E5FA8),
        Shape::Kashkool => of(0xFF8A3D, 0xD97757),
        Shape::Liquid | Shape::Clear => of(0xF2F2F2, 0x0F0F0F),
        Shape::Frosted => of(0xEEF1F5, 0x2A313B),
    });
    let (base, sheet) = match style.shape {
        Shape::Windows => (of(0x202020, 0xF3F3F3), of(0x242424, 0xF3F3F3)),
        Shape::Mac => (of(0x1E1E20, 0xECECEE), of(0x2B2B2E, 0xFFFFFF)),
        Shape::Liquid => (of(0x17181B, 0xECEDF0), of(0x1E1F23, 0xF3F3F6)),
        Shape::Aero => (of(0x13212F, 0xD6E6F5), of(0x1F3A55, 0xDCEBF7)),
        Shape::Clear => (of(0x000000, 0xFFFFFF), of(0x0C0C0D, 0xFFFFFF)),
        Shape::Linux => (of(0x0B0D14, 0xD9DBE5), of(0x10131C, 0xE6E7ED)),
        Shape::Kashkool => (of(0x070707, 0xD8D8D3), of(0x0A0A0A, 0xE6E6E1)),
        Shape::Frosted => (of(0x343B46, 0xDDE2E8), of(0x3E4652, 0xEEF1F5)),
    };
    let mut t = Tints {
        dark,
        shape: style.shape,
        back: style.back,
        glass,
        blur: if glass { blur(style.back) } else { 0 },
        second: accent,
        glow: 0.,
        free: false,
        gloss: 0.,
        base,
        sheet,
        pane: tint(sheet, 1.),
        ground: sheet,
        page: none,
        film: none,
        title: none,
        on_title: ink,
        stripe: none,
        grid: none,
        panel_line: i(0.16, 0.2),
        text: i(1., 0.9),
        dim: i(0.8, 0.68),
        faint: i(0.54, 0.5),
        hover: i(0.07, 0.05),
        press: i(0.12, 0.09),
        selected: i(0.12, 0.08),
        selected_hover: i(0.16, 0.11),
        on_selected: ink,
        mark: false,
        accent,
        on_accent: 0,
        accent_edge: 0,
        accent_text: 0,
        field: white(0.07, 1.),
        field_line: i(0.16, 0.2),
        line: i(0.1, 0.1),
        scrim: tint(0, much(0.55, 0.35)),
        card: white(0.07, 1.),
        danger: of(0xFF99A4, 0xB3261E),
        warn: of(0xFCE100, 0x7F4A00),
        halo: false,
        radius: style.corners[1],
        panel_radius: style.corners[0],
    };
    match style.shape {
        Shape::Windows => {
            t.page = solid(0x2C2C2C, 0xFFFFFF);
            t.mark = true;
        }
        Shape::Mac => {
            t.title = solid(0x3F3F42, 0xE4E4E4);
            t.stripe = i(0.05, 0.045);
            t.card = i(0.1, 0.06);
            t.selected = tint(accent, 1.);
            t.selected_hover = t.selected;
            t.on_selected = colour::on(accent);
        }
        Shape::Liquid => {
            // One sheet of glass (`lens.rs`) and nothing of glass upon it: what holds things together on it is a shade
            // cut into the sheet, what is pointed at or chosen a light laid on it.
            t.text = i(0.96, 0.92);
            t.dim = i(0.8, 0.72);
            t.card = if dark { tint(0, 0.22) } else { tint(0xFFFFFF, 0.3) };
            t.field = if dark { tint(0, 0.36) } else { tint(0xFFFFFF, 0.5) };
            t.hover = white(0.1, 0.4);
            t.press = white(0.18, 0.6);
            t.selected = white(0.2, 0.65);
            t.selected_hover = white(0.21, 0.75);
            t.line = i(0.09, 0.08);
            t.field_line = i(0.12, 0.12);
            // for where the edge is not drawn by `lens.rs`
            t.panel_line = white(0.18, 0.8);
            if glass {
                t.pane = if dark { tint(0x0E0F12, 0.46) } else { tint(0xF6F7F9, 0.6) };
            }
        }
        Shape::Aero => {
            // The glass takes the chosen colour, as it did in Windows 7.
            let (_, c, h) = colour::parts(accent);
            let frame = colour::colour(much(0.36, 0.9), (c * 0.6).min(much(0.09, 0.05)), h);
            (t.sheet, t.ground) = (frame, frame);
            t.gloss = much(0.3, 0.6);
            // the page is glass too, denser than the frame around it and with some of its colour, so that light is not plain white
            let page = tint(frame, much(0.35, 0.7)).over(of(0x16202B, 0xFFFFFF));
            t.page = tint(page, if glass { much(0.84, 0.82) } else { 1. });
            t.pane = tint(frame, if glass { much(0.42, 0.5) } else { 1. });
            t.panel_line = tint(of(0x0B1C2C, 0x5A7FA0), 0.9);
            t.card = solid(0x2C4A64, 0xF3F8FC);
            t.selected = tint(accent, much(0.23, 0.36));
            t.selected_hover = tint(accent, much(0.24, 0.42));
            t.hover = tint(accent, much(0.14, 0.2));
            t.press = tint(accent, much(0.26, 0.3));
            t.halo = true;
        }
        Shape::Clear => {
            t.dim = i(0.92, 0.86);
            t.panel_line = i(0.75, 0.85);
            t.line = i(0.3, 0.25);
            t.card = if dark { tint(0, 0.74) } else { tint(0xFFFFFF, 0.82) };
            (t.film, t.field) = (t.card, t.card);
            t.field_line = i(0.4, 0.4);
            // under the mouse the film grows denser, so the words only gain
            t.hover = if dark { tint(0, 0.3) } else { tint(0xFFFFFF, 0.4) };
            t.press = if dark { tint(0, 0.45) } else { tint(0xFFFFFF, 0.6) };
            t.selected = tint(accent, 1.);
            t.selected_hover = t.selected;
            t.on_selected = colour::on(accent);
            t.pane = if glass { none } else { t.pane };
            t.halo = true;
        }
        Shape::Linux => {
            t.text = solid(0xC8D3F5, 0x2B3150);
            t.dim = solid(0x9AA5CE, 0x4A5178);
            t.faint = solid(0x7A88B8, 0x6A7196);
            t.on_title = of(0xC8D3F5, 0x2B3150);
            t.line = solid(0x3B4261, 0x9AA0B8);
            t.card = none;
            t.field = none;
            t.field_line = t.line;
            t.hover = i(0.08, 0.07);
            t.selected = tint(accent, 1.);
            t.selected_hover = t.selected;
            t.on_selected = colour::on(accent);
        }
        Shape::Kashkool => {
            // One strong line around everything, and what is chosen turned inside out.
            let (ink, paper) = (of(0xF0F0EA, 0x0A0A0A), of(0x0A0A0A, 0xF4F4EF));
            t.text = tint(ink, 1.);
            t.dim = tint(ink, much(0.8, 0.76));
            t.title = tint(accent, 1.);
            t.on_title = colour::on(accent);
            t.page = tint(paper, 1.);
            t.card = t.page;
            t.field = t.page;
            t.grid = i(0.08, 0.06);
            (t.line, t.panel_line, t.field_line) = (tint(ink, 1.), tint(ink, 1.), tint(ink, 1.));
            t.hover = tint(accent, 0.22);
            t.press = tint(accent, 0.34);
            t.selected = tint(ink, 1.);
            t.selected_hover = t.selected;
            t.on_selected = paper;
        }
        Shape::Frosted => {
            t.dim = i(0.84, 0.74);
            t.hover = white(0.08, 0.35);
            t.press = white(0.14, 0.5);
            t.selected = white(0.17, 0.69);
            t.selected_hover = white(0.18, 0.8);
            t.card = white(0.1, 0.55);
            t.field = if dark { tint(0, 0.2) } else { tint(0xFFFFFF, 0.6) };
            t.panel_line = none;
            if glass {
                t.pane = tint(of(0x3E4652, 0xF1F4F8), much(0.62, 0.66));
            }
        }
    }
    if let Some(made) = own.worn() {
        wear(&mut t, made, glass);
    }
    let grounds = [t.ground, t.under()];
    let smart = colour::smart(accent, &grounds);
    (t.on_accent, t.accent_edge, t.accent_text) = (smart.on, smart.edge, smart.text);
    if t.shape == Shape::Linux && own.worn().is_none_or(|m| m.line_colour.is_none()) {
        t.panel_line = tint(smart.edge, 1.);
    }
    if own.worn().is_some() {
        (t.danger, t.warn) = (colour::against(t.danger, &grounds, 4.5), colour::against(t.warn, &grounds, 4.5));
    }
    t
}

/// The same hue as light or as dark as a panel of the other kind is.
fn turned(ground: u32, dark: bool) -> u32 {
    let (l, c, h) = colour::parts(ground);
    colour::colour(if dark { (1. - l).clamp(0.14, 0.34) } else { (1. - l).clamp(0.88, 0.98) }, c * 0.6, h)
}

/// Puts what someone made of a style into its colours, and then sees to it that every word can still be read.
fn wear(t: &mut Tints, m: &Made, glass: bool) {
    let dark = t.dark;
    let white = |a: f32| tint(0xFFFFFF, a);
    if let Some(chosen) = m.ground {
        let g = if (colour::on(chosen) == 0xFFFFFF) == dark { chosen } else { turned(chosen, dark) };
        let lifted = white(if dark { 0.05 } else { 0.55 }).over(g);
        t.base = tint(0, if dark { 0.2 } else { 0.06 }).over(g);
        (t.sheet, t.ground, t.pane.rgb) = (g, g, g);
        if t.page.a > 0. {
            t.page.rgb = if t.shape == Shape::Kashkool { g } else { lifted };
        }
        match t.shape {
            Shape::Mac => {
                t.title = tint(white(if dark { 0.1 } else { 0.3 }).over(g), 1.);
                t.on_title = colour::on(t.title.rgb);
            }
            Shape::Clear => (t.film.rgb, t.field.rgb, t.card.rgb) = (g, g, g),
            Shape::Kashkool => (t.card, t.field, t.on_selected) = (t.page, t.page, g),
            Shape::Aero => t.card = tint(lifted, 1.),
            Shape::Linux => {
                let ink = if dark { 0xFFFFFF } else { 0 };
                (t.text, t.dim, t.faint, t.line) = (tint(ink, 0.92), tint(ink, 0.8), tint(ink, 0.6), tint(ink, 0.25));
                (t.on_title, t.field_line) = (ink, t.line);
            }
            _ => {}
        }
    }
    if let (Some(clear), true) = (m.clear, glass) {
        if t.back == 5 {
            let a = 1. - clear;
            (t.film.a, t.card.a, t.field.a) = (a, a, a);
        } else {
            t.pane.a = 1. - clear;
            if t.page.a > 0. {
                t.page.a = 1. - 0.6 * clear;
            }
        }
    }
    if let (Some(far), true, false) = (m.blur, glass, t.back == 5 || t.back == 8) {
        t.blur = far.round() as i32;
    }
    t.gloss = m.shine.unwrap_or(t.gloss);
    (t.second, t.glow, t.free) = (m.second.unwrap_or(t.second), m.glow.unwrap_or(0.), m.free_text == Some(true));
    if let Some(c) = m.line_colour {
        (t.panel_line, t.line, t.field_line) = (tint(c, 1.), tint(c, 0.5), tint(c, 0.7));
    } else if m.line.is_some_and(|l| l > 0.) && t.panel_line.a <= 0. {
        t.panel_line = if dark { white(0.16) } else { tint(0, 0.2) };
    }
    if m.line == Some(0.) {
        t.panel_line = tint(0, 0.);
    }
    if m.ground.is_none() && m.text.is_none() && m.clear.is_none() {
        return;
    }

    // From here on nothing is a matter of taste: words that would not read are made to.
    let grounds = [t.ground, t.under()];
    if let Some(c) = m.text {
        let c = if t.free { c } else { colour::against(c, &grounds, 5.) };
        t.text = tint(c, 1.);
        t.dim = tint(c, 0.84);
        t.faint = tint(c, 0.6);
        if t.title.a <= 0. {
            t.on_title = c;
        }
    }
    if t.free {
        return;
    }
    let worst = |words: Tint, over: Tint| grounds.iter().map(|g| { let on = over.over(*g); contrast(words.over(on), on) }).fold(f32::MAX, f32::min);
    let bare = tint(0, 0.);
    for words in [&mut t.text, &mut t.dim] {
        while words.a < 1. && worst(*words, bare) < 4.9 {
            words.a = (words.a + 0.02).min(1.);
        }
    }
    // What is laid on the ground to light it up goes the other way where it would take the words' contrast.
    let other = if contrast(t.text.rgb, 0) > contrast(t.text.rgb, 0xFFFFFF) { 0 } else { 0xFFFFFF };
    let dim = t.dim;
    for light in [&mut t.hover, &mut t.press, &mut t.stripe, &mut t.card, &mut t.field] {
        if light.a > 0. && light.a < 1. && worst(dim, *light) < 4.7 {
            *light = tint(other, (light.a * 1.6).min(0.5));
        }
    }
    if glass && t.back == 5 {
        // the words lie on the film alone, over whatever is there
        let reads = |a: f32| {
            [0, 0xFFFFFF, t.film.rgb].iter().all(|b| {
                let on = tint(t.film.rgb, a).over(*b);
                [bare, t.hover, t.stripe].iter().all(|l| contrast(t.dim.over(l.over(on)), l.over(on)) >= 4.55)
            })
        };
        let least = (0..=50).map(|n| n as f32 / 50.).find(|a| reads(*a)).unwrap_or(1.);
        let a = t.film.a.max(least);
        (t.film.a, t.card.a, t.field.a) = (a, a, a);
    }
    if t.selected.a < 1. {
        // on glass there is no colour to spare: white or black
        t.on_selected = if glass { 0xFFFFFF - other } else { t.text.rgb };
        let words = tint(t.on_selected, 1.);
        for light in [&mut t.selected, &mut t.selected_hover] {
            if worst(words, *light) < 5.8 {
                *light = tint(other, (light.a * 1.6).min(0.6));
            }
        }
    }
}

/// How well `text` reads on `ground`, as the rule for the web counts it (4.5 to 1 or more for running text).
pub fn contrast(text: u32, ground: u32) -> f32 {
    fn light(c: u32) -> f32 {
        let part = |shift: u32| {
            let v = (c >> shift & 255) as f32 / 255.;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
    }
    let (x, y) = (light(text), light(ground));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_old_names_are_found() {
        for (i, s) in STYLES.iter().enumerate() {
            assert_eq!(find(s.name), Some((i, 0)));
        }
        for (old, now, _) in &BEFORE {
            assert!(STYLES.iter().any(|s| s.name == *now), "{now}");
            assert!(!STYLES.iter().any(|s| s.name == *old), "{old}");
        }
        assert_eq!(find("Island"), Some((2, 0)));
        assert_eq!(find("sequoia"), Some((1, 0x0A84FF)));
        assert!(find("Nothing").is_none());
        assert_eq!(STYLES[0].name, START);
    }

    #[test]
    fn the_notch_floats_as_a_pill_or_square() {
        assert!(NOTCH_GAP > 0.);
        for s in &STYLES {
            let square = matches!(s.shape, Shape::Linux | Shape::Kashkool);
            assert_eq!(s.square(), square);
            assert_eq!(s.notch(NOTCH_HIGH), if square { 0. } else { 16. });
            assert_eq!(s.notch(300.), if square { 0. } else { NOTCH_ROUND });
        }
    }

    #[test]
    fn words_read_on_every_style() {
        let some = [None, Some(0xFFE600), Some(0x101B66), Some(0xE5262F), Some(0x6EE81C), Some(0xF7D7E6), Some(0x7A3CFF), Some(0x808080), Some(0), Some(0xFFFFFF)];
        for s in &STYLES {
            for colour in some {
                for (dark, see) in [(false, false), (false, true), (true, false), (true, true)] {
                    let own = Own { look: s.name.into(), colour, dark: Some(dark), ..Own::default() };
                    let t = tints(&own, dark, (0x005FB8, 0x60CDFF), see);
                    let what = format!("{} {colour:06X?} dark {dark} see through {see}", s.name);
                    let reads = |words: u32, ground: u32, least: f32, name: &str| {
                        let is = contrast(words, ground);
                        assert!(is >= least, "{what}: {name} {words:06X} on {ground:06X} is {is:.2}");
                    };
                    let mut lie = vec![t.ground, t.under()];
                    if t.glass {
                        for behind in [0u32, 0xFFFFFF, 0x808080, 0xFF0000, 0x00FF00, 0x2244FF, 0xFFFF00] {
                            // on Clear every word has a strip of film
                            let film = if t.back == 5 { t.film } else { tint(t.pane.rgb, t.veil(behind)) };
                            let seen = film.over(behind);
                            lie.push(seen);
                            if t.page.a > 0. {
                                lie.push(t.page.over(seen));
                            }
                        }
                    }
                    for ground in lie {
                        for under in [ground, t.hover.over(ground), t.stripe.over(ground)] {
                            reads(t.text.over(under), under, 4.5, "text");
                            reads(t.dim.over(under), under, 4.5, "dim");
                        }
                        let chosen = t.selected.over(ground);
                        reads(t.on_selected, chosen, 4.5, "chosen");
                    }
                    for under in [t.ground, t.under()] {
                        reads(t.accent_text, under, 4.5, "coloured words");
                        reads(t.accent_edge, under, 3., "edge");
                        reads(t.danger, under, 4.5, "danger");
                        reads(t.warn, under, 4.5, "warning");
                    }
                    reads(t.on_accent, t.accent, 4.5, "words on the colour");
                    if t.title.a > 0. {
                        reads(t.on_title, t.title.over(t.sheet), 4.5, "title");
                    }
                }
            }
        }
    }

    fn some_made() -> Vec<Made> {
        let grounds = [None, Some(0x0B2A3C), Some(0xF7E7D0), Some(0x808080), Some(0x6EE81C), Some(0x7A3CFF), Some(0), Some(0xFFFFFF), Some(0xC04040)];
        let mut all = vec![];
        for s in &STYLES {
            for ground in grounds {
                for text in [None, Some(0x808080), Some(0xFFD000), Some(0x102080)] {
                    for clear in [None, Some(0.), Some(0.4), Some(1.)] {
                        all.push(Made { name: "One".into(), base: s.name.into(), ground, text, clear, ..Made::default() });
                    }
                }
            }
        }
        all
    }

    #[test]
    fn words_read_on_every_style_someone_makes() {
        for made in some_made() {
            for (dark, see) in [(false, false), (false, true), (true, false), (true, true)] {
                let mut own = Own::default();
                own.chose_made(&Made { dark: Some(dark), ..made.clone() }, false);
                let t = tints(&own, !dark, (0x005FB8, 0x60CDFF), see);
                assert_eq!(t.dark, dark);
                let what = format!("{} dark {dark} see through {see}", made.line());
                let mut lie = vec![t.ground, t.under()];
                if t.glass {
                    for behind in [0u32, 0xFFFFFF, 0x808080, 0xFF0000, 0x2244FF, 0xFFFF00] {
                        let film = if t.back == 5 { t.film } else { tint(t.pane.rgb, t.veil(behind)) };
                        let seen = film.over(behind);
                        lie.push(seen);
                        lie.push(t.page.over(seen));
                    }
                }
                for ground in lie {
                    for (name, over) in [("plain", tint(0, 0.)), ("hover", t.hover), ("stripe", t.stripe)] {
                        let under = over.over(ground);
                        for words in [t.text, t.dim] {
                            let is = contrast(words.over(under), under);
                            assert!(is >= 4.45, "{what}: {name} {words:?} on {under:06X} is {is:.2}");
                        }
                    }
                    let chosen = t.selected.over(ground);
                    let is = contrast(t.on_selected, chosen);
                    assert!(is >= 4.45, "{what}: chosen {:06X} on {chosen:06X} is {is:.2}", t.on_selected);
                }
                assert!(contrast(t.accent_text, t.under()) >= 4.4 && contrast(t.danger, t.under()) >= 4.4, "{what}");
                if t.title.a > 0. {
                    assert!(contrast(t.on_title, t.title.over(t.sheet)) >= 4.5, "{what}: title");
                }
            }
        }
    }

    #[test]
    fn a_made_style_comes_back_as_it_went() {
        let made = Made {
            name: "\u{644}\u{64A}\u{644}; 1=2~.".into(),
            base: "Frosted".into(),
            colour: Some(0x12AB34),
            dark: Some(true),
            ground: Some(0x0B2A3C),
            clear: Some(0.35),
            blur: Some(40.),
            round: Some(12.),
            speed: Some(1.5),
            mono: Some(false),
            ..Made::default()
        };
        assert!(made.line().is_ascii() && made.line().len() < 400);
        assert_eq!(Made::read(&made.line()), Some(made.clone()));
        assert_eq!(Made::read("name=x;base=Nothing"), None);
        assert_eq!(Made::read("name=x;base=Mac;round=900;clear=NaN;later=7").map(|m| (m.round, m.clear)), Some((Some(40.), None)));
        let mut own = Own::default();
        own.chose_made(&made, false);
        let s = own.style();
        assert_eq!((s.name, s.shape, s.corners, s.motion.open), (made.name.as_str(), Shape::Frosted, [12., 12. / 30. * 18., 8.], 240));
        assert!(std::ptr::eq(s, own.style()));
        own.tuned(Some(1), None, false);
        assert_eq!(own.style().corners[0], 12.);
        let odd = Made { base: "Mac".into(), ground: Some(0x202020), text: Some(0x303030), free_text: Some(true), second: Some(7), glow: Some(0.5), dark: Some(true), ..Made::default() };
        own.chose_made(&odd, false);
        let t = tints(&own, false, (0, 0), true);
        assert_eq!((t.text.rgb, t.second, t.glow, t.sheet), (0x303030, 7, 0.5, 0x202020));
        own.chose("Mac", None, None, false);
        assert!(own.style().name == "Mac" && own.made.is_none());
        // glass where the base is solid, and solid where the base is glass
        let of = |base: &str, clear: f32| Made { base: base.into(), clear: Some(clear), ..Made::default() }.style().back;
        assert_eq!([of("Mac", 0.5), of("Frosted", 0.), of("Liquid Glass", 0.5), of("Mac", 0.)], [4, 1, 8, 1]);
    }

    #[test]
    fn grain_is_fine_and_even() {
        let all: Vec<i32> = (0..65536u32).map(|i| grain(i >> 8, i & 255, 0.5)).collect();
        let mean = all.iter().sum::<i32>() as f32 / all.len() as f32;
        assert!(mean.abs() < 0.2 && all.iter().all(|g| g.abs() <= 15) && all.iter().any(|g| *g > 9), "{mean}");
    }

    #[test]
    fn programs_agree() {
        let folder = std::env::temp_dir().join(format!("kit-test-{}", std::process::id()));
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var("KASHKOOL_STYLE", &folder);
        }
        _ = std::fs::remove_dir_all(&folder);
        let (mut dockt, mut kept, mut snipt) = (Own::default(), Own::default(), Own::default());
        // Nothing shared yet: everyone keeps the starting style.
        assert!(!kept.take());
        // Dockt's choice is followed.
        dockt.chose("Mac", Some(0x12AB34), Some(false), true);
        assert!(kept.take() && snipt.take());
        assert_eq!((kept.look.as_str(), kept.colour, kept.dark), ("Mac", Some(0x12AB34), Some(false)));
        assert!(!kept.take());
        // Kept chooses its own and keeps it while Dockt goes on.
        kept.chose("Kashkool", None, None, false);
        dockt.chose("Aero", None, None, true);
        assert!(!kept.take() && snipt.take());
        assert_eq!((kept.look.as_str(), snipt.look.as_str(), snipt.colour), ("Kashkool", "Aero", None));
        // Kept is made universal: all take it, Dockt too.
        kept.universal("Kept");
        assert!(dockt.take() && snipt.take() && !kept.take());
        assert_eq!((dockt.look.as_str(), snipt.look.as_str()), ("Kashkool", "Kashkool"));
        assert!(kept.follow);
        // Snipt on its own, then Dockt made universal brings it back.
        snipt.chose("Windows", None, Some(true), false);
        dockt.chose("Liquid Glass", Some(0), None, true);
        assert!(!snipt.take());
        dockt.universal("Dockt");
        assert!(snipt.take() && kept.take());
        assert_eq!((snipt.look.as_str(), snipt.colour), ("Liquid Glass", Some(0)));
        // The lines of a settings file come back as they went.
        let mut again = Own { look: String::new(), colour: None, dark: Some(true), follow: false, seen: 1, made: None };
        for line in snipt.lines().lines() {
            let (k, v) = line.split_once('=').unwrap();
            assert!(again.line(k, v));
        }
        assert_eq!(again, snipt);
        // A style someone made goes to all, and a program that does not know such styles reads its base.
        let made = Made { name: "Night sea".into(), base: "Frosted".into(), ground: Some(0x0B2A3C), ..Made::default() };
        assert!(save(&made) && save(&Made { round: Some(3.), ..made.clone() }) && save(&Made { name: "Two".into(), ..made.clone() }));
        assert_eq!(saved().iter().map(|m| (m.name.as_str(), m.round)).collect::<Vec<_>>(), [("Night sea", Some(3.)), ("Two", None)]);
        assert!(forget("Two") && saved().len() == 1);
        dockt.chose_made(&made, true);
        dockt.universal("Dockt");
        assert!(kept.take() && snipt.take() && !kept.take());
        assert_eq!((kept.worn(), snipt.style().name), (Some(&made), "Night sea"));
        assert!(std::fs::read_to_string(file().unwrap()).unwrap().starts_with("look=Frosted\r\n"));
        for line in snipt.lines().lines() {
            let (k, v) = line.split_once('=').unwrap();
            assert!(again.line(k, v));
        }
        assert_eq!(again, snipt);
        dockt.chose("Mac", None, None, true);
        assert!(kept.take() && kept.made.is_none() && kept.look == "Mac");
        // Old names and old numbers of colours move to what stands in for them.
        again.line("kit_style", "Ocean glass");
        assert_eq!((again.look.as_str(), again.colour), ("Frosted", Some(0x6CC4E8)));
        again.line("kit_style_tone", "3");
        assert_eq!(again.colour, Some(0xF58CA8));
        std::fs::write(file().unwrap(), "look=Island\r\ntone=5\r\ndark=\r\naccent=\r\nstamp=7\r\nby=Dockt\r\n").unwrap();
        let old = Shared::read().unwrap();
        assert_eq!((old.colour, old.dark, old.stamp), (Some(0x6CC4E8), None, 7));
        assert!(kept.take() && kept.look == "Liquid Glass" && kept.dark == Some(true));
        _ = std::fs::remove_dir_all(&folder);
    }
}
