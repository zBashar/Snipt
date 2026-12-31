//! Snipt: a tiny screenshot tool for Windows. The README says what each file does.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::missing_safety_doc)]

pub mod anim;
pub mod app;
pub mod backdrop;
pub mod backup;
pub mod base;
pub mod capture;
pub mod drag;
pub mod flyouts;
pub mod frames;
pub mod gif;
pub mod glass;
pub mod hdr;
pub mod history;
pub mod icons;
pub mod colour;
pub mod kit;
pub mod lens;
pub mod late;
pub mod little;
pub mod longpage;
pub mod ocr;
pub mod output;
pub mod overlay;
pub mod parts;
pub mod popups;
pub mod private;
pub mod qr;
pub mod recordbar;
pub mod rules;
pub mod settings;
pub mod shapes;
pub mod sound;
pub mod speak;
pub mod stitch;
pub mod style;
pub mod surface;
pub mod tongue;
pub mod update;
pub mod video;
pub mod widget;
pub mod words;

use windows::Win32::UI::WindowsAndMessaging::WM_APP;

/// wParam: Command, lParam: delay in seconds.
pub const WM_SNIPT: u32 = WM_APP + 1;
pub const WM_TRAY: u32 = WM_APP + 2;
pub const WM_TEXT_READY: u32 = WM_APP + 3;
pub const WM_SCROLL_DONE: u32 = WM_APP + 4;
pub const WM_PARTS: u32 = WM_APP + 5;
pub const WM_THUMBS: u32 = WM_APP + 6;
pub const WM_PRIVATE: u32 = WM_APP + 7;
/// A screen reader presses something. wParam: its number in the window.
pub const WM_PRESS: u32 = WM_APP + 10;

static MAIN_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// The hidden window that owns the tray icon and hears the shortcuts.
pub fn main_window() -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(MAIN_WINDOW.load(std::sync::atomic::Ordering::Relaxed) as _)
}
pub fn set_main_window(w: windows::Win32::Foundation::HWND) {
    MAIN_WINDOW.store(w.0 as isize, std::sync::atomic::Ordering::Relaxed);
}

/// What Snipt can be asked to do, by a shortcut, the tray, or another copy of itself. The order is part of how copies talk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Command {
    None,
    Widget,
    Area,
    FullScreen,
    LongPage,
    CopyText,
    PickColour,
    SameArea,
    Folder,
    Quit,
    Video,
    CheckUpdate,
    Restart,
    History,
    /// From the installer's box "Use Snipt in place of the Snipping Tool": `snipt.exe replace on` and `replace off`.
    ReplaceOn,
    ReplaceOff,
}
impl Command {
    pub fn from(n: usize) -> Command {
        use Command::*;
        *[None, Widget, Area, FullScreen, LongPage, CopyText, PickColour, SameArea, Folder, Quit, Video, CheckUpdate, Restart, History, ReplaceOn, ReplaceOff].get(n).unwrap_or(&None)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Area,
    LongPage,
    CopyText,
    PickColour,
    Video,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    Cancel,
    Copy,
    Save,
    Pin,
    Text,
    LongPage,
    Colour,
    Video,
}
