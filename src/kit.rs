//! The one style of the kit: Dockt, Kept, Typt and Snipt all carry this same file, unchanged.
//!
//! It holds the list of styles with their names, the colours, and the small file through which the programs
//! tell each other which style is chosen. Dockt's list is the standard: a style is added here, and every
//! program gets it. Nothing in here needs anything but Rust's own library, so it builds the same everywhere.
//!
//! How the programs agree:
//! - `%LOCALAPPDATA%\Kashkool Kit\style.txt` holds the shared style. Dockt writes it whenever its style changes.
//! - A program follows it as long as nobody chose a style in that program itself (`Own::follow`).
//! - "Make it universal" in any program writes that program's style with a new `stamp`. A new stamp is taken
//!   by every program, also by one that had a style of its own, and that one follows again from then on.
//! - Without the file (Dockt is not there, nothing was made universal) a program keeps its own style, which
//!   starts as the same one Dockt starts with.
#![allow(dead_code)]

use std::path::PathBuf;

/// The shapes a style is drawn in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Windows,
    Mac,
    /// The house style of Kashkool: square corners and plain lines.
    Kashkool,
    /// Glass and a shine on the bars, as Windows 7 and Vista had.
    Aero,
}

/// One style: its name, its shapes, its place in `PALETTES`, dark or light when it is always one of them, and
/// what its grounds are made of: 0 as the colours say, 1 plain, 2 Mica, 3 glass, 4 frosted glass with one thin
/// line, 6 dark glass capsules, 7 glass with pieces on it (Mac), 8 liquid glass (`lens.rs`).
pub struct Style {
    pub name: &'static str,
    pub shape: Shape,
    pub palette: usize,
    pub dark: Option<bool>,
    pub back: usize,
}

const fn style(name: &'static str, shape: Shape, palette: usize, dark: Option<bool>, back: usize) -> Style {
    Style { name, shape, palette, dark, back }
}

/// The styles, in the order they are offered. New ones go at the end, before nothing is renamed: the name is
/// what is written to the files.
pub const STYLES: [Style; 15] = [
    style("Island", Shape::Mac, 35, Some(true), 6),
    style("Windows", Shape::Windows, 0, None, 0),
    style("Mac", Shape::Mac, 0, Some(true), 7),
    style("Liquid", Shape::Windows, 7, Some(true), 8),
    style("Frosted", Shape::Mac, 35, None, 4),
    style("Aero", Shape::Aero, 10, None, 3),
    style("Midnight", Shape::Mac, 7, Some(true), 2),
    style("Pure black", Shape::Windows, 16, Some(true), 1),
    style("Pure white", Shape::Windows, 21, Some(false), 1),
    style("Wallpaper", Shape::Mac, 0, None, 1),
    style("Terminal", Shape::Kashkool, 8, Some(true), 1),
    style("Kashkool", Shape::Kashkool, 9, None, 1),
    // In the way of the desktops of Linux.
    style("GNOME", Shape::Mac, 25, None, 1),
    style("Plasma", Shape::Windows, 26, None, 1),
    style("Tiling", Shape::Windows, 32, Some(true), 1),
];

/// The style every program starts with.
pub const START: &str = "Island";

/// Names that are no longer offered: the style that stands in, and the colour
/// (a place in `PALETTES`, 0 for none) it brings along.
pub const BEFORE: [(&str, &str, usize); 52] = [
    ("Vista", "Aero", 11), ("Sand", "Windows", 2), ("Rose", "Windows", 3), ("Forest", "Windows", 4),
    ("Ocean", "Windows", 5), ("Lavender", "Windows", 6), ("Graphite", "Windows", 1), ("Black", "Pure black", 8),
    ("Sunset", "Windows", 12), ("Mint", "Windows", 13), ("Coffee", "Midnight", 14), ("Neon", "Midnight", 15),
    ("Glass", "Liquid", 0), ("Wall glass", "Liquid", 0), ("Black glass", "Pure black", 0), ("Charcoal", "Pure black", 0),
    ("Black ice", "Pure black", 17), ("Black gold", "Pure black", 18), ("Black rose", "Pure black", 19), ("Black mint", "Pure black", 20),
    ("Black lines", "Terminal", 16), ("White glass", "Pure white", 0), ("Milk", "Pure white", 0), ("Paper", "Pure white", 22),
    ("Snow", "Pure white", 23), ("Frost", "Pure white", 23), ("White lines", "Kashkool", 21), ("Sequoia", "Mac", 24),
    ("KDE", "Plasma", 0), ("Ubuntu", "Midnight", 27), ("Nord", "Midnight", 28),
    ("Dracula", "Midnight", 29), ("Catppuccin", "Midnight", 30), ("Gruvbox", "Midnight", 31), ("Tokyo Night", "Midnight", 32),
    ("Solarized", "Windows", 33), ("Rose Pine", "Midnight", 34), ("Clear", "Frosted", 0), ("Smoke", "Frosted", 0),
    ("Clear smoke", "Frosted", 0), ("Milk glass", "Frosted", 0), ("Clear milk", "Frosted", 0), ("Wall frost", "Frosted", 0),
    ("Ocean glass", "Frosted", 5), ("Rose glass", "Frosted", 3), ("Forest glass", "Frosted", 4), ("Lavender glass", "Frosted", 6),
    ("Sunset glass", "Frosted", 12), ("Mint glass", "Frosted", 13), ("Midnight glass", "Frosted", 7), ("Neon glass", "Frosted", 15),
    ("Gold glass", "Frosted", 18),
];

/// Name, then the window and the panel in light, then in dark, then the accent in light and dark.
pub const PALETTES: [(&str, [u32; 6]); 36] = [
    ("Windows", [0xF3F3F3, 0xFBFBFB, 0x202020, 0x272727, 0, 0]),
    ("Graphite", [0xE9EAEC, 0xF6F7F8, 0x1A1B1E, 0x222327, 0x4B5563, 0xA9B1BD]),
    ("Sand", [0xF1EADF, 0xFAF6EF, 0x25201A, 0x2E2820, 0xA8672A, 0xE0A66A]),
    ("Rose", [0xF7E9EC, 0xFDF6F7, 0x27191D, 0x312025, 0xBE3A5F, 0xF58CA8]),
    ("Forest", [0xE6EEE7, 0xF5F9F5, 0x16201A, 0x1D2A22, 0x2E7D4F, 0x7CCB98]),
    ("Ocean", [0xE3EDF3, 0xF4F9FC, 0x121E27, 0x182833, 0x0E6E96, 0x6CC4E8]),
    ("Lavender", [0xECE9F6, 0xF8F6FD, 0x1E1A2B, 0x272238, 0x6B4FC8, 0xB5A0F5]),
    ("Midnight", [0xDFE4F0, 0xF2F5FB, 0x0B0F1C, 0x121829, 0x3457D5, 0x86A3FF]),
    ("Black", [0xFFFFFF, 0xFFFFFF, 0x000000, 0x0B0B0B, 0x1F1F1F, 0xE6E6E6]),
    ("Kashkool", [0xD8D8D3, 0xE6E6E1, 0x070707, 0x141414, 0xD97757, 0x6EE81C]),
    ("Aero", [0xD6E6F5, 0xF4F9FE, 0x13212F, 0x1B2C3D, 0x1F74D1, 0x7FBDF7]),
    ("Vista", [0xD3DEE2, 0xF2F6F7, 0x0C1316, 0x152024, 0x12898A, 0x5FD8CC]),
    ("Sunset", [0xF8E7DC, 0xFFF6F0, 0x2A1820, 0x36202A, 0xD9542B, 0xFF9E6B]),
    ("Mint", [0xDFF3EA, 0xF4FCF8, 0x0F211B, 0x152C24, 0x0E8F66, 0x6FE3B8]),
    ("Coffee", [0xEBE1D6, 0xF8F2EA, 0x1E1712, 0x2A2019, 0x7A4B24, 0xD6A66E]),
    ("Neon", [0xECE4F7, 0xF8F3FE, 0x120A1F, 0x1B102E, 0xB31F8E, 0xFF5CD0]),
    ("Pure black", [0xFFFFFF, 0xFFFFFF, 0x000000, 0x000000, 0x111111, 0xFFFFFF]),
    ("Black ice", [0xF4F8FB, 0xFFFFFF, 0x000000, 0x000000, 0x0067C0, 0x4CC2FF]),
    ("Black gold", [0xFBF8F0, 0xFFFFFF, 0x000000, 0x000000, 0x9A6B00, 0xE8C36A]),
    ("Black rose", [0xFCF5F7, 0xFFFFFF, 0x000000, 0x000000, 0xC2255C, 0xFF7AA8]),
    ("Black mint", [0xF2FAF8, 0xFFFFFF, 0x000000, 0x000000, 0x0F766E, 0x5EEAD4]),
    ("Pure white", [0xFFFFFF, 0xFFFFFF, 0x000000, 0x000000, 0x111111, 0xFFFFFF]),
    ("Paper", [0xF7F3EA, 0xFFFDF7, 0x1B1916, 0x23201C, 0xB4552D, 0xE39A78]),
    ("Snow", [0xF5F8FC, 0xFFFFFF, 0x0D1117, 0x161B22, 0x2F6FED, 0x79A8FF]),
    ("Sequoia", [0xECECEC, 0xF6F6F6, 0x1E1E1E, 0x2A2A2A, 0x007AFF, 0x0A84FF]),
    ("Adwaita", [0xFAFAFA, 0xFFFFFF, 0x242424, 0x303030, 0x3584E4, 0x78AEED]),
    ("Breeze", [0xEFF0F1, 0xFCFCFC, 0x1B1E20, 0x2A2E32, 0x3DAEE9, 0x3DAEE9]),
    ("Yaru", [0xF7F7F7, 0xFFFFFF, 0x2C2C2C, 0x3B3B3B, 0xE95420, 0xE95420]),
    ("Nord", [0xECEFF4, 0xF8F9FB, 0x2E3440, 0x3B4252, 0x5E81AC, 0x88C0D0]),
    ("Dracula", [0xF8F8F2, 0xFFFFFF, 0x282A36, 0x343746, 0x7C3AED, 0xBD93F9]),
    ("Catppuccin", [0xEFF1F5, 0xFFFFFF, 0x1E1E2E, 0x313244, 0x8839EF, 0xCBA6F7]),
    ("Gruvbox", [0xFBF1C7, 0xF9F5D7, 0x282828, 0x3C3836, 0xD65D0E, 0xFE8019]),
    ("Tokyo Night", [0xE1E2E7, 0xF0F1F5, 0x1A1B26, 0x24283B, 0x2E7DE9, 0x7AA2F7]),
    ("Solarized", [0xFDF6E3, 0xFFFBEF, 0x002B36, 0x073642, 0x268BD2, 0x2AA198]),
    ("Rose Pine", [0xFAF4ED, 0xFFFAF3, 0x191724, 0x26233A, 0xD7827E, 0xEBBCBA]),
    ("Smoke", [0xF1F2F4, 0xFFFFFF, 0x111214, 0x17181B, 0x0A6CFF, 0x1A84FF]),
];

/// The colours offered beside the styles: places in `PALETTES`. 0 is the style's own.
pub const TONES: [usize; 11] = [0, 5, 3, 4, 6, 12, 13, 2, 14, 15, 18];

/// Corners, one family, in units that Windows scales with the screen.
pub const PANEL: f32 = 22.;
pub const CARD: f32 = 12.;
pub const ROW: f32 = 8.;
pub const CHIP: f32 = 4.;

/// Where a name stands in `STYLES`. An old name gives the style that stands in for it, and its colour.
pub fn find(name: &str) -> Option<(usize, usize)> {
    let name = name.trim();
    if let Some(i) = STYLES.iter().position(|s| s.name.eq_ignore_ascii_case(name)) {
        return Some((i, 0));
    }
    let (_, now, tone) = BEFORE.iter().find(|b| b.0.eq_ignore_ascii_case(name))?;
    Some((STYLES.iter().position(|s| s.name == *now)?, *tone))
}

/// What one program has chosen, and whether it goes with the others.
#[derive(Clone, PartialEq, Debug)]
pub struct Own {
    /// A name in `STYLES`.
    pub look: String,
    /// A place in `PALETTES`; 0: the style's own colours.
    pub tone: usize,
    /// None: as Windows is set.
    pub dark: Option<bool>,
    /// Goes with the shared style. Off once a style was chosen in this program itself.
    pub follow: bool,
    /// The last stamp of the shared style this program took.
    pub seen: u64,
}

impl Default for Own {
    fn default() -> Self {
        Own { look: START.into(), tone: 0, dark: None, follow: true, seen: 0 }
    }
}

impl Own {
    /// From the lines of a settings file: `kit_style=`, `kit_style_tone=`, `kit_style_dark=`, `kit_style_follow=`, `kit_style_seen=`.
    /// Returns whether the line was one of them.
    pub fn line(&mut self, key: &str, value: &str) -> bool {
        let value = value.trim();
        match key.trim() {
            "kit_style" => {
                if let Some((i, tone)) = find(value) {
                    self.look = STYLES[i].name.into();
                    if tone > 0 {
                        self.tone = tone;
                    }
                }
            }
            "kit_style_tone" => self.tone = value.parse().ok().filter(|t| *t < PALETTES.len()).unwrap_or(0),
            "kit_style_dark" => self.dark = match value { "1" => Some(true), "0" => Some(false), _ => None },
            "kit_style_follow" => self.follow = value != "0",
            "kit_style_seen" => self.seen = value.parse().unwrap_or(0),
            _ => return false,
        }
        true
    }

    /// The same lines, to save.
    pub fn lines(&self) -> String {
        let dark = match self.dark { Some(true) => "1", Some(false) => "0", None => "" };
        format!("kit_style={}\r\nkit_style_tone={}\r\nkit_style_dark={dark}\r\nkit_style_follow={}\r\nkit_style_seen={}\r\n", self.look, self.tone, self.follow as u8, self.seen)
    }

    pub fn style(&self) -> &'static Style {
        &STYLES[find(&self.look).map_or(0, |f| f.0)]
    }

    /// Someone chose a style in this program itself: it keeps it, whatever the others do, until one of them is
    /// made universal. Dockt is the standard, so its choice is also told to the others (`dockt`).
    pub fn chose(&mut self, look: &str, tone: usize, dark: Option<bool>, dockt: bool) {
        (self.look, self.tone, self.dark) = (STYLES[find(look).map_or(0, |f| f.0)].name.into(), tone, dark);
        if dockt {
            let stamp = Shared::read().map_or(0, |s| s.stamp);
            Shared { look: self.look.clone(), tone, dark, stamp, by: "Dockt".into(), accent: None }.write();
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
            self.tone = if shared.tone > 0 { shared.tone } else { tone };
            self.dark = shared.dark;
        }
        *self != before
    }

    /// "Make it universal": every program takes this one's style, also those that had their own.
    pub fn universal(&mut self, by: &str, accent: Option<u32>) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let stamp = now.max(Shared::read().map_or(0, |s| s.stamp) + 1).max(self.seen + 1);
        Shared { look: self.look.clone(), tone: self.tone, dark: self.dark, stamp, by: by.into(), accent }.write();
        self.follow = true;
        self.seen = stamp;
    }
}

/// The style the programs share, as it stands in the file.
#[derive(Clone, PartialEq, Debug)]
pub struct Shared {
    pub look: String,
    pub tone: usize,
    pub dark: Option<bool>,
    /// Changes only when a style is made universal.
    pub stamp: u64,
    /// The program that wrote it.
    pub by: String,
    /// The colour taken from the desktop picture, for the style "Wallpaper", when the writer knows it.
    pub accent: Option<u32>,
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
        let mut s = Shared { look: String::new(), tone: 0, dark: None, stamp: 0, by: String::new(), accent: None };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "look" => s.look = value.into(),
                "tone" => s.tone = value.parse().ok().filter(|t| *t < PALETTES.len()).unwrap_or(0),
                "dark" => s.dark = match value { "1" => Some(true), "0" => Some(false), _ => None },
                "stamp" => s.stamp = value.parse().unwrap_or(0),
                "by" => s.by = value.into(),
                "accent" => s.accent = u32::from_str_radix(value, 16).ok().map(|c| c & 0xFFFFFF),
                _ => {}
            }
        }
        find(&s.look)?;
        Some(s)
    }

    /// Written beside and then put in place, so that nobody reads half a file.
    pub fn write(&self) -> bool {
        let (Some(folder), Some(file)) = (folder(), file()) else { return false };
        _ = std::fs::create_dir_all(&folder);
        let dark = match self.dark { Some(true) => "1", Some(false) => "0", None => "" };
        let accent = self.accent.map(|c| format!("{c:06X}")).unwrap_or_default();
        let text = format!("look={}\r\ntone={}\r\ndark={dark}\r\naccent={accent}\r\nstamp={}\r\nby={}\r\n", self.look, self.tone, self.stamp, self.by);
        let beside = folder.join(format!("style-{}.tmp", std::process::id()));
        if std::fs::write(&beside, text).is_err() {
            return false;
        }
        let done = std::fs::rename(&beside, &file).is_ok();
        if !done {
            _ = std::fs::remove_file(&beside);
        }
        done
    }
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

/// Every colour and size of a style, the same numbers in every program.
#[derive(Clone, Copy, Debug)]
pub struct Tints {
    pub dark: bool,
    pub shape: Shape,
    /// What the grounds are made of, as in `Style::back`.
    pub back: usize,
    /// The grounds show what is behind them, blurred.
    pub glass: bool,
    /// How strong the shine on the bars is. 0: none.
    pub gloss: f32,
    /// The solid colour of a window, and of a panel on it.
    pub base: u32,
    pub sheet: u32,
    /// The pane of glass: the colour laid over what is blurred behind it, at its thinnest.
    pub pane: Tint,
    /// A solid ground for where glass cannot be: always the opposite of the words.
    pub ground: u32,
    pub panel_line: Tint,
    pub text: Tint,
    pub dim: Tint,
    pub faint: Tint,
    pub hover: Tint,
    pub press: Tint,
    pub selected: Tint,
    pub selected_hover: Tint,
    pub accent: u32,
    pub on_accent: u32,
    pub field: Tint,
    pub field_line: Tint,
    pub line: Tint,
    pub scrim: Tint,
    pub card: Tint,
    pub danger: u32,
    pub warn: u32,
    /// Corners of a row or button, and of a panel.
    pub radius: f32,
    pub panel_radius: f32,
}

/// How far what is behind glass is blurred, in pixels of the screen each way, and how much its colours are raised.
pub const BLUR: i32 = 28;
pub const VIVID: f32 = 1.35;

impl Tints {
    /// How much of the pane's colour lies over a piece of the blurred picture that has the colour `behind`: the
    /// thinnest the style allows, and more where the words would not read otherwise (dark glass over a white
    /// page, light glass over a black one). The same rule in every program.
    pub fn veil(&self, behind: u32) -> f32 {
        let mut much = self.pane.a;
        while much < 0.94 {
            let under = tint(self.pane.rgb, much).over(behind);
            // on liquid glass the words also stand on what is lit under the mouse
            let under = if self.back == 8 { self.hover.over(under) } else { under };
            if contrast(self.dim.over(under), under) >= 4.5 {
                break;
            }
            much += 0.04;
        }
        much.min(0.94)
    }
}

fn mixed(a: u32, b: u32, much: f32) -> u32 {
    tint(b, much).over(a)
}

/// The colours of `own`. `windows_dark`: Windows is set to dark. `windows_accent`: Windows' accent for light and
/// for dark. `see_through`: Windows' "Transparency effects" is on and no contrast theme is. `wallpaper`: the
/// colour of the desktop picture, where the program knows it.
pub fn tints(own: &Own, windows_dark: bool, windows_accent: (u32, u32), see_through: bool, wallpaper: Option<u32>) -> Tints {
    let style = own.style();
    let palette = if own.tone > 0 { own.tone.min(PALETTES.len() - 1) } else { style.palette };
    let back = style.back;
    // Dark glass is dark, whatever was chosen for the other styles.
    let dark = back == 6 || own.dark.or(style.dark).unwrap_or(windows_dark);
    let glass = see_through && match back { 0 => palette == 0, 1 => false, _ => true };
    let near = glass && back == 3;
    let (kashkool, aero, mac) = (style.shape == Shape::Kashkool, style.shape == Shape::Aero, style.shape == Shape::Mac);
    let p = PALETTES[palette].1;
    let picture = if style.name == "Wallpaper" { wallpaper } else { None };
    let accent = match (picture, palette) {
        (Some(c), _) => c,
        (None, 0) => if dark { windows_accent.1 } else { windows_accent.0 },
        _ => p[if dark { 5 } else { 4 }],
    };
    let bright = ((accent >> 16 & 255) as f32 * 0.299 + (accent >> 8 & 255) as f32 * 0.587 + (accent & 255) as f32 * 0.114) / 255.;
    let ink = if dark { 0xFFFFFF } else { 0x000000 };
    let i = |a: f32| tint(ink, a);
    let (base, sheet) = if dark { (p[2], p[3]) } else { (p[0], p[1]) };
    let mut t = Tints {
        dark,
        shape: style.shape,
        back,
        glass,
        gloss: if !aero { 0. } else if dark { 0.07 } else { 0.5 },
        base,
        sheet,
        pane: match (glass, dark) {
            (false, _) => tint(sheet, 1.),
            (true, _) if palette != 0 && back < 4 => tint(sheet, if near { 0.22 } else { 0.42 }),
            (true, true) if near => tint(0xFFFFFF, 0.06),
            (true, false) if near => tint(0xFFFFFF, 0.28),
            (true, true) => tint(0x3A3A3A, 0.3),
            (true, false) => tint(0xFFFFFF, 0.5),
        },
        ground: 0,
        panel_line: tint(0, if dark { 0.1 } else { 0.058 }),
        text: i(if dark { 1. } else { 0.894 }),
        dim: i(if dark { 0.786 } else { 0.606 }),
        faint: i(if dark { 0.5 } else { 0.446 }),
        hover: i(if dark { 0.06 } else { 0.04 }),
        press: i(if dark { 0.035 } else { 0.025 }),
        line: i(if dark { 0.084 } else { 0.08 }),
        field: tint(0xFFFFFF, if dark { 0.06 } else { 0.7 }),
        field_line: i(if dark { 0.09 } else { 0.08 }),
        scrim: tint(0, if dark { 0.55 } else { 0.35 }),
        card: if dark && p[3] == 0 { tint(0, 1.) } else if dark { tint(mixed(sheet, 0xFFFFFF, 0.03), 1.) } else { tint(0xFFFFFF, 1.) },
        danger: if dark { 0xFF99A4 } else { 0xC42B1C },
        warn: if dark { 0xFCE100 } else { 0x9D5D00 },
        accent,
        on_accent: if bright > 0.55 { 0 } else { 0xFFFFFF },
        selected: tint(accent, if dark { 0.2 } else { 0.14 }),
        selected_hover: tint(accent, if dark { 0.28 } else { 0.2 }),
        radius: if kashkool { 0. } else if mac { 7. } else if aero { 5. } else { 4. },
        panel_radius: if kashkool { 0. } else if mac { 12. } else { 8. },
    };
    if kashkool {
        // One strong line around everything, and the accent where the mouse is.
        t.line = i(0.55);
        t.panel_line = i(0.85);
        t.field_line = i(0.85);
        t.hover = tint(accent, 0.22);
        t.press = tint(accent, 0.34);
        t.selected = tint(accent, if dark { 0.3 } else { 0.4 });
        t.selected_hover = tint(accent, if dark { 0.4 } else { 0.5 });
    }
    if near && !kashkool {
        t.field = tint(0xFFFFFF, if dark { 0.07 } else { 0.4 });
        t.panel_line = tint(0xFFFFFF, if dark { 0.2 } else { 0.75 });
        t.radius = t.radius.max(9.);
        t.panel_radius = t.panel_radius.max(18.);
        t.gloss = t.gloss.max(if dark { 0.05 } else { 0.3 });
    }
    if back >= 4 {
        // Frosted glass: everything on it is a faint lighter fill, and one thin bright line holds it together.
        t.hover = tint(ink, if dark { 0.09 } else { 0.06 });
        t.press = tint(ink, if dark { 0.06 } else { 0.04 });
        t.field = tint(0xFFFFFF, if dark { 0.08 } else { 0.5 });
        t.panel_line = tint(0xFFFFFF, if dark { 0.14 } else { 0.7 });
        // What is chosen is a bright pane, not a coloured one.
        t.selected = tint(ink, if dark { 0.2 } else { 0.1 });
        t.selected_hover = tint(ink, if dark { 0.26 } else { 0.14 });
        t.radius = t.radius.max(8.);
        t.panel_radius = t.panel_radius.max(14.);
        if glass {
            // The pane takes the colour of the palette: nearly black or nearly white, or the chosen colour.
            t.pane = tint(base, if dark { 0.44 } else { 0.48 });
        }
    }
    if back == 7 {
        // Mac: each control is a lighter piece of its own, and what is chosen is solid and bright.
        t.card = tint(0xFFFFFF, if dark { 0.1 } else { 0.3 });
        t.hover = tint(0xFFFFFF, if dark { 0.14 } else { 0.4 });
        t.selected = tint(0xFFFFFF, if dark { 0.24 } else { 0.55 });
        t.selected_hover = tint(0xFFFFFF, if dark { 0.3 } else { 0.65 });
        t.panel_line = tint(0xFFFFFF, if dark { 0.22 } else { 0.8 });
        t.radius = t.radius.max(12.);
        t.panel_radius = PANEL;
        t.gloss = 0.;
        if glass {
            t.pane = if dark { tint(0x2B2D33, 0.56) } else { tint(0xFAFAFC, 0.74) };
        }
    }
    if back == 8 {
        // One sheet of glass (`lens.rs`) and nothing of glass upon it: what holds things together on it is a shade
        // cut into the sheet, what is pointed at or chosen a light laid on it. The smoke is thin, and `veil`
        // thickens it over what is bright, so the same light words read over a white window and a black one.
        let w = |a: f32| tint(0xFFFFFF, a);
        t.text = i(if dark { 0.96 } else { 0.92 });
        t.dim = i(if dark { 0.8 } else { 0.72 });
        t.card = if dark { tint(0, 0.22) } else { w(0.3) };
        t.field = if dark { tint(0, 0.36) } else { w(0.5) };
        t.hover = if dark { w(0.1) } else { w(0.4) };
        t.press = if dark { w(0.18) } else { w(0.6) };
        t.selected = if dark { w(0.22) } else { w(0.65) };
        t.selected_hover = if dark { w(0.28) } else { w(0.75) };
        t.line = i(if dark { 0.09 } else { 0.08 });
        t.field_line = i(if dark { 0.12 } else { 0.12 });
        // for where the edge is not drawn by `lens.rs`
        t.panel_line = w(if dark { 0.24 } else { 0.8 });
        t.radius = CARD;
        t.panel_radius = PANEL;
        t.gloss = 0.;
        if glass {
            t.pane = if dark { tint(0x0E0F12, 0.46) } else { tint(0xF6F7F9, 0.6) };
        }
    }
    if back == 6 {
        t.panel_line = tint(0xFFFFFF, 0.1);
        t.selected = tint(0xFFFFFF, 0.16);
        t.selected_hover = tint(0xFFFFFF, 0.22);
        t.radius = ROW;
        t.panel_radius = PANEL;
        if glass {
            t.pane = tint(0, 0.6);
        }
    }
    if aero {
        t.panel_line = tint(accent, 0.35);
        t.selected = tint(accent, if dark { 0.3 } else { 0.22 });
        t.selected_hover = tint(accent, if dark { 0.38 } else { 0.3 });
    }
    t.ground = if back == 7 || back == 8 || t.card.a < 0.9 { if dark { 0x1E1F23 } else { 0xF3F3F6 } } else { t.card.rgb };
    t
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
        for s in &STYLES {
            assert!(find(s.name).is_some());
            assert!(s.palette < PALETTES.len());
        }
        for b in &BEFORE {
            assert!(STYLES.iter().any(|s| s.name == b.1), "{}", b.1);
            assert!(!STYLES.iter().any(|s| s.name == b.0), "{}", b.0);
            assert!(b.2 < PALETTES.len());
        }
        assert_eq!(find("Sequoia"), Some((2, 24)));
        assert!(find("Nothing").is_none());
        assert_eq!(STYLES[0].name, START);
    }

    #[test]
    fn words_read_on_every_style() {
        for s in &STYLES {
            for tone in TONES {
                for dark in [false, true] {
                    for see in [false, true] {
                        let own = Own { look: s.name.into(), tone, dark: Some(dark), ..Own::default() };
                        let t = tints(&own, dark, (0x005FB8, 0x60CDFF), see, None);
                        if t.glass {
                            for behind in [0u32, 0xFFFFFF, 0x808080, 0xFF0000, 0x00FF00, 0x2244FF] {
                                let under = tint(t.pane.rgb, t.veil(behind)).over(behind);
                                let dim = contrast(t.dim.over(under), under);
                                assert!(dim >= 4.5, "{} tone {tone} dark {dark} glass over {behind:06X}: {dim:.2}", s.name);
                            }
                        }
                        for under in [t.ground, t.hover.over(t.ground)] {
                            let (text, dim) = (contrast(t.text.over(under), under), contrast(t.dim.over(under), under));
                            assert!(text >= 4.5 && dim >= 4.5, "{} tone {tone} dark {dark}: {text:.2} {dim:.2}", s.name);
                        }
                    }
                }
            }
        }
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
        dockt.chose("Mac", 5, Some(false), true);
        assert!(kept.take() && snipt.take());
        assert_eq!((kept.look.as_str(), kept.tone, kept.dark), ("Mac", 5, Some(false)));
        assert!(!kept.take());
        // Kept chooses its own and keeps it while Dockt goes on.
        kept.chose("Kashkool", 0, None, false);
        dockt.chose("Aero", 0, None, true);
        assert!(!kept.take() && snipt.take());
        assert_eq!((kept.look.as_str(), snipt.look.as_str()), ("Kashkool", "Aero"));
        // Kept is made universal: all take it, Dockt too.
        kept.universal("Kept", None);
        assert!(dockt.take() && snipt.take() && !kept.take());
        assert_eq!((dockt.look.as_str(), snipt.look.as_str()), ("Kashkool", "Kashkool"));
        assert!(kept.follow);
        // Snipt on its own, then Dockt made universal brings it back.
        snipt.chose("Windows", 0, Some(true), false);
        dockt.chose("Liquid", 0, None, true);
        assert!(!snipt.take());
        dockt.universal("Dockt", None);
        assert!(snipt.take() && kept.take());
        assert_eq!(snipt.look, "Liquid");
        // The lines of a settings file come back as they went, and an old name moves to its stand-in.
        let mut again = Own { look: String::new(), tone: 9, dark: Some(true), follow: false, seen: 1 };
        for line in snipt.lines().lines() {
            let (k, v) = line.split_once('=').unwrap();
            assert!(again.line(k, v));
        }
        assert_eq!(again, snipt);
        again.line("kit_style", "Ocean glass");
        assert_eq!((again.look.as_str(), again.tone), ("Frosted", 5));
        _ = std::fs::remove_dir_all(&folder);
    }
}
