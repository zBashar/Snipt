//! The style: Snipt wears the same styles as Dockt, Kept and Typt, under the same names (`kit.rs`, the same file
//! in all of them), and goes with the one they share until someone chooses a style in Snipt itself.

use crate::base::*;
use crate::kit::{self, Made, Own, Shape, Tints};
use crate::settings::settings;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::{PCWSTR, w};

/// What Windows itself is set to: dark, its accent colour for light and for dark, and whether things may be seen through.
#[derive(Clone, Copy, PartialEq)]
struct Windows {
    dark: bool,
    accent: (u32, u32),
    see_through: bool,
}

static WINDOWS: Ui<Option<Windows>> = Ui::new(None);
/// When the shared file was last looked at.
static WRITTEN: Ui<u64> = Ui::new(0);

/// What was chosen before, newest last, for the way back.
static BEFORE: Ui<Vec<Own>> = Ui::new(Vec::new());
/// A colour is being pulled over the wheel: one step back for all of it.
static PULLING: Ui<bool> = Ui::new(false);

fn number(key: PCWSTR, name: PCWSTR, otherwise: u32) -> u32 {
    let (mut value, mut size) = (0u32, 4u32);
    let got = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut _ as *mut _), Some(&mut size)) };
    if got == ERROR_SUCCESS { value } else { otherwise }
}

fn windows() -> Windows {
    if let Some(known) = *WINDOWS.get() {
        return known;
    }
    let themes = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    // Windows keeps the accent colour in eight shades. Its own apps use a darker one on light and a lighter one on dark.
    let mut shades = [0u8; 32];
    let mut size = 32u32;
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");
    let got = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("AccentPalette"), RRF_RT_REG_BINARY, None, Some(shades.as_mut_ptr() as *mut _), Some(&mut size)) };
    let shade = |at: usize| (shades[at] as u32) << 16 | (shades[at + 1] as u32) << 8 | shades[at + 2] as u32;
    let accent = if got == ERROR_SUCCESS && size == 32 { (shade(16), shade(4)) } else { (0x005FB8, 0x60CDFF) };
    let known = if testing() {
        // the same on every machine
        Windows { dark: false, accent: (0x005FB8, 0x60CDFF), see_through: true }
    } else {
        Windows { dark: number(themes, w!("AppsUseLightTheme"), 1) == 0, accent, see_through: number(themes, w!("EnableTransparency"), 1) != 0 }
    };
    *WINDOWS.get() = Some(known);
    known
}

/// Snipt's own choice. The tests start with a style that is light or dark as they ask.
pub fn own() -> &'static mut Own {
    settings().kit.get_or_insert_with(|| Own { look: if testing() { "Frosted".into() } else { kit::START.into() }, ..Own::default() })
}

/// The style was chosen, read or shared anew: dark or light and glass or not follow from it.
pub fn restyle() {
    *WINDOWS.get() = None;
    let w = windows();
    let t = kit::tints(own(), w.dark, w.accent, w.see_through);
    let s = settings();
    // `glass` now only says whether Windows lets things be seen through; the style decides the rest
    (s.dark, s.glass) = (t.dark, w.see_through);
}

/// Every colour and size of the style as it is drawn now.
pub fn look() -> Tints {
    static LAST: Ui<Option<((String, Option<u32>, bool, bool, Option<Made>), Tints)>> = Ui::new(None);
    let s = settings();
    let key = (own().look.clone(), own().colour, s.dark, crate::glass::allowed(), own().made.clone());
    if let Some((had, tints)) = LAST.get() {
        if *had == key {
            return *tints;
        }
    }
    let w = windows();
    let chosen = Own { dark: Some(s.dark), ..own().clone() };
    let tints = kit::tints(&chosen, w.dark, w.accent, crate::glass::allowed());
    *LAST.get() = Some((key, tints));
    tints
}

/// One of the eight as it would be here, for choosing: with the same colour, light or dark.
pub fn one_of(name: &str) -> Own {
    Own { look: name.into(), dark: Some(settings().dark), made: None, ..own().clone() }
}

/// The colours of another style, for a small picture of it.
pub fn look_of(own: &Own) -> Tints {
    let w = windows();
    kit::tints(own, w.dark, w.accent, true)
}

/// The styles someone made, as many as the page has room for; the one that is worn is always among them.
pub fn made() -> &'static [Made] {
    static ALL: Ui<(u64, Option<Made>, Vec<Made>)> = Ui::new((0, None, Vec::new()));
    let changed = kit::own_file().and_then(|f| std::fs::metadata(f).ok()).and_then(|m| m.modified().ok());
    let stamp = changed.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(1, |d| d.as_nanos() as u64 | 2);
    let worn = own().worn();
    let all = ALL.get();
    if all.0 != stamp || all.1.as_ref() != worn {
        let mut list = kit::saved();
        if let Some(worn) = worn.filter(|w| !list.iter().any(|m| m.name == w.name)) {
            list.push(worn.clone());
        }
        let at = worn.and_then(|w| list.iter().position(|m| m.name == w.name)).unwrap_or(0);
        if at >= MADE {
            list.swap(at, MADE - 1);
        }
        list.truncate(MADE);
        *all = (stamp, worn.cloned(), list);
    }
    &all.2
}
/// So many styles of one's own the page shows.
pub const MADE: usize = 8;

/// The style itself: its corners, letters and motion.
pub fn shape() -> &'static kit::Style {
    own().style()
}

/// Do rows and tiles light up as round pieces of their own, with no lines between them? The square styles rule lines.
pub fn loose() -> bool {
    !matches!(shape().shape, Shape::Kashkool | Shape::Linux)
}

/// Do buttons that belong together lie on one piece?
pub fn grouped() -> bool {
    matches!(shape().shape, Shape::Mac | Shape::Liquid | Shape::Clear | Shape::Frosted)
}

/// The corner of a button or a field that is `tall`, in pixels: the style's, growing with the size of things.
pub fn corner(tall: i32) -> f32 {
    let t = look();
    if t.radius <= 0.0 {
        return 0.0;
    }
    (t.radius * (tall as f32 / 28.0).clamp(1.0, 2.0)).min(tall as f32 / 2.0)
}

/// Goes with the style the programs share, if it is another one now. True: Snipt looks different from here on.
pub fn follow() -> bool {
    let written = kit::written();
    if written == *WRITTEN.get() {
        return false;
    }
    *WRITTEN.get() = written;
    if !own().take() {
        return false;
    }
    restyle();
    settings().save();
    true
}

fn remember(was: Own) {
    let all = BEFORE.get();
    all.push(was);
    if all.len() > 20 {
        all.remove(0);
    }
}

/// A style chosen in Snipt itself.
pub fn choose(look: &str, colour: Option<u32>, dark: Option<bool>) {
    change(|own| own.chose(look, colour, dark, false));
}

/// One that someone made.
pub fn choose_made(made: &Made) {
    change(|own| own.chose_made(made, false));
}

/// Another colour, or light or dark, for the style that is worn.
pub fn tune(colour: Option<u32>, dark: Option<bool>) {
    change(|own| own.tuned(colour, dark, false));
}

fn change(how: impl FnOnce(&mut Own)) {
    *PULLING.get() = false;
    let was = own().clone();
    how(own());
    let now = own();
    if (&was.look, was.colour, was.dark, &was.made) != (&now.look, now.colour, now.dark, &now.made) {
        remember(was);
    }
    restyle();
}

/// The colour while it is pulled over the wheel.
pub fn pull(colour: u32) {
    if !std::mem::replace(PULLING.get(), true) {
        remember(own().clone());
    }
    let dark = own().dark;
    own().tuned(Some(colour), dark, false);
    restyle();
}

/// The style the last choice replaced, if there was one.
pub fn before() -> Option<&'static Own> {
    BEFORE.get().last()
}

/// Takes the last choice back: the style, its colour, light or dark, and whether Snipt went with the others.
pub fn undo() {
    *PULLING.get() = false;
    if let Some(was) = BEFORE.get().pop() {
        *own() = was;
        restyle();
    }
}

/// "Make it universal": Dockt, Kept and Typt take Snipt's style.
pub fn universal() {
    own().universal("Snipt");
    *WRITTEN.get() = kit::written();
}
