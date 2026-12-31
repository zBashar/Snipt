//! Settings live in one small ini file, the same one since the first Snipt.
use crate::base::*;
use crate::words::{S, l};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::System::WindowsProgramming::{GetPrivateProfileStringW, WritePrivateProfileStringW};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::core::{GUID, Interface, PCWSTR, w};

/// A place that means the same on every screen: so far in from two of its edges, at 100% zoom.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Home {
    pub x: i32,
    pub y: i32,
    pub right: bool,
    pub bottom: bool,
}
impl Default for Home {
    fn default() -> Home {
        Home { x: 16, y: 16, right: true, bottom: true }
    }
}

pub const fn key(vk: u16, mods: u32) -> u32 {
    vk as u32 | mods << 16
}

pub const BACKDROPS: i32 = 6;

#[derive(Clone)]
pub struct Settings {
    pub replace_snipping_tool: bool,
    /// Or show the tools first. Ctrl does the other one.
    pub copy_right_away: bool,
    pub jpg: bool,
    pub dark: bool,
    /// Windows show what is behind them, blurred, instead of a flat colour.
    pub glass: bool,
    /// The style, shared with Dockt, Kept and Typt. `dark` and `glass` follow from it. See `style.rs`.
    pub kit: Option<crate::kit::Own>,
    pub arabic: bool,
    /// The last choice of a language taken over from Dockt, Kept or Typt. See `tongue.rs`.
    pub language_seen: u64,
    /// 1080, 1440 or 2160; 0 until chosen, which means whatever suits the screen.
    pub video_lines: i32,
    pub video_pc_sound: bool,
    pub video_mic: bool,
    /// The Start menu shortcut has been made once; deleting it is respected.
    pub start_menu: bool,
    /// Where Snipt last ran from, so its shortcuts can follow it.
    pub exe: String,
    /// The version that ran last.
    pub ran: String,
    /// Retires the on-screen tips after a few captures.
    pub captures: i32,
    /// Look for a new version once a day.
    pub auto_update: bool,
    /// Get them before everyone else, and look every hour.
    pub test_versions: bool,
    /// When it last looked, in hours.
    pub last_check: i32,
    /// Recordings older than this are not listed: when the list was last cleared.
    pub history_from: i32,
    /// The look a snip was last given.
    pub backdrop: i32,
    pub backdrop_room: i32,
    pub backdrop_shadow: bool,
    pub backdrop_round: bool,
    /// Low word: virtual key, high word: MOD_ flags, 0: not set.
    pub area_key: u32,
    pub widget_key: u32,
    pub again_key: u32,
    pub folder: String,
}

static SETTINGS: Ui<Settings> = Ui::new(Settings {
    replace_snipping_tool: true,
    copy_right_away: true,
    jpg: false,
    dark: false,
    glass: true,
    kit: None,
    arabic: false,
    language_seen: 0,
    video_lines: 0,
    video_pc_sound: true,
    video_mic: false,
    start_menu: false,
    exe: String::new(),
    ran: String::new(),
    captures: 0,
    auto_update: true,
    test_versions: false,
    last_check: 0,
    history_from: 0,
    backdrop: 1,
    backdrop_room: 1,
    backdrop_shadow: true,
    backdrop_round: true,
    area_key: 0,
    widget_key: key(VK_SNAPSHOT.0, MOD_CONTROL.0),
    again_key: key(VK_SNAPSHOT.0, MOD_SHIFT.0),
    folder: String::new(),
});

pub fn settings() -> &'static mut Settings {
    SETTINGS.get()
}

/// For the tests: nor load. What a test sets stays set.
pub static NEVER_SAVE: AtomicBool = AtomicBool::new(false);
static PORTABLE: AtomicBool = AtomicBool::new(false);
static INI: Ui<Vec<u16>> = Ui::new(Vec::new());

pub fn known_folder(id: &GUID) -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// A snipt.ini beside the exe makes Snipt portable. Otherwise it goes in the user's AppData folder.
fn ini_path() -> PCWSTR {
    let path = INI.get();
    if path.is_empty() {
        let exe = exe_path();
        let beside = format!("{}\\snipt.ini", folder_of(&exe));
        let chosen = if testing() {
            // never the user's own settings, and a file per run
            PORTABLE.store(true, Ordering::Relaxed);
            format!("{}-test-{}.ini", &beside[..beside.rfind('.').unwrap_or(beside.len())], unsafe { GetCurrentProcessId() })
        } else if exists(&beside) {
            PORTABLE.store(true, Ordering::Relaxed);
            beside
        } else {
            let folder = format!("{}\\Snipt", known_folder(&FOLDERID_RoamingAppData).unwrap_or_else(|| ".".into()));
            unsafe { _ = CreateDirectoryW(PCWSTR(wide(&folder).as_ptr()), None) };
            folder + "\\snipt.ini"
        };
        *path = wide(&chosen);
    }
    PCWSTR(path.as_ptr())
}

pub fn ini_file() -> String {
    ini_path();
    text(INI.get())
}

fn read_text(name: &str) -> String {
    let mut value = [0u16; 1024];
    let n = unsafe { GetPrivateProfileStringW(w!("snipt"), PCWSTR(wide(name).as_ptr()), w!(""), Some(&mut value), ini_path()) };
    String::from_utf16_lossy(&value[..n as usize])
}

fn read_int(name: &str, fallback: i32) -> i32 {
    let value = read_text(name);
    let value = value.trim();
    if value.is_empty() {
        return fallback;
    }
    // as far as the digits go, the way the first Snipt read them
    let end = value.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+')))).map_or(value.len(), |(i, _)| i);
    value[..end].parse::<i64>().map(|v| v as i32).unwrap_or(0)
}

impl Settings {
    pub fn load(&mut self) {
        if NEVER_SAVE.load(Ordering::Relaxed) {
            return;
        }
        let on = |name: &str, fallback: bool| read_int(name, fallback as i32) != 0;
        self.arabic = on("arabic", unsafe { GetUserDefaultUILanguage() } & 0x3FF == 0x01); // LANG_ARABIC
        self.language_seen = read_text("languageSeen").trim().parse().unwrap_or(0);
        self.hear();
        let own = crate::style::own();
        for name in ["kit_style", "kit_style_tone", "kit_style_colour", "kit_style_dark", "kit_style_follow", "kit_style_seen", "kit_style_made"] {
            let value = read_text(name);
            if !matches!(name, "kit_style" | "kit_style_colour") || !value.trim().is_empty() {
                own.line(name, &value);
            }
        }
        crate::style::follow();
        crate::style::restyle();
        self.replace_snipping_tool = on("replaceSnippingTool", true);
        self.copy_right_away = on("copyAtOnce", true);
        self.jpg = on("jpg", false);
        self.captures = read_int("tips", 0);
        self.video_lines = read_int("videoLines", 0);
        self.video_pc_sound = on("videoPcSound", true);
        self.video_mic = on("videoMic", false);
        self.start_menu = on("startMenu", false);
        self.auto_update = on("autoUpdate", true);
        self.test_versions = on("testVersions", false);
        self.last_check = read_int("lastCheck", 0);
        self.history_from = read_int("historyFrom", 0);
        self.backdrop = read_int("backdrop", 1).clamp(1, BACKDROPS);
        self.backdrop_room = read_int("backdropRoom", 1).clamp(0, 2);
        self.backdrop_shadow = on("backdropShadow", true);
        self.backdrop_round = on("backdropRound", true);
        self.area_key = read_int("areaKey", self.area_key as i32) as u32;
        self.widget_key = read_int("widgetKey", self.widget_key as i32) as u32;
        self.again_key = read_int("againKey", self.again_key as i32) as u32;
        self.folder = read_text("folder");
        self.exe = read_text("exe");
        self.ran = read_text("ran");
        if self.folder.is_empty() {
            self.folder = format!("{}\\Snipt", known_folder(&FOLDERID_Pictures).unwrap_or_else(|| "C:".into()));
        }
    }

    /// Takes over the language someone chose in Dockt, Kept or Typt since Snipt looked last. True: Snipt speaks another one now.
    pub fn hear(&mut self) -> bool {
        let Some(language) = crate::tongue::news(&mut self.language_seen) else { return false };
        let was = self.arabic;
        self.arabic = match language {
            "" => (unsafe { GetUserDefaultUILanguage() }) & 0x3FF == 0x01,
            other => other == "ar",
        };
        self.arabic != was
    }

    pub fn save(&self) {
        if NEVER_SAVE.load(Ordering::Relaxed) {
            return;
        }
        let file = ini_path();
        unsafe {
            // Windows writes the ini in the old 8-bit encoding unless it already starts with a Unicode mark.
            if let Ok(created) = CreateFileW(file, GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, None) {
                if GetFileSize(created, None) == 0 {
                    let start: Vec<u8> = "\u{FEFF}[snipt]\r\n".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
                    _ = WriteFile(created, Some(&start), None, None);
                }
                _ = CloseHandle(created);
            }
            let put_text = |name: &str, value: &str| _ = WritePrivateProfileStringW(w!("snipt"), PCWSTR(wide(name).as_ptr()), PCWSTR(wide(value).as_ptr()), file);
            let put = |name: &str, value: i32| put_text(name, &value.to_string());
            put("arabic", self.arabic as i32);
            put_text("languageSeen", &self.language_seen.to_string());
            if self.kit.is_some() {
                let own = crate::style::own();
                for line in own.lines().lines() {
                    if let Some((name, value)) = line.split_once('=') {
                        put_text(name, value);
                    }
                }
            }
            put("replaceSnippingTool", self.replace_snipping_tool as i32);
            put("copyAtOnce", self.copy_right_away as i32);
            put("jpg", self.jpg as i32);
            put("tips", self.captures);
            put("videoLines", self.video_lines);
            put("videoPcSound", self.video_pc_sound as i32);
            put("videoMic", self.video_mic as i32);
            put("startMenu", self.start_menu as i32);
            put("autoUpdate", self.auto_update as i32);
            put("testVersions", self.test_versions as i32);
            put("lastCheck", self.last_check);
            put("historyFrom", self.history_from);
            put("backdrop", self.backdrop);
            put("backdropRoom", self.backdrop_room);
            put("backdropShadow", self.backdrop_shadow as i32);
            put("backdropRound", self.backdrop_round as i32);
            put("areaKey", self.area_key as i32);
            put("widgetKey", self.widget_key as i32);
            put("againKey", self.again_key as i32);
            put_text("folder", &self.folder);
            put_text("exe", &self.exe);
            put_text("ran", &self.ran);
        }
    }
}

pub fn key_name(key: u32) -> String {
    if key == 0 {
        return l(S::NotSet).into();
    }
    let (vk, mods) = (key & 0xFFFF, key >> 16);
    let mut name = String::new();
    for (flag, word) in [(MOD_WIN.0, "Win+"), (MOD_CONTROL.0, "Ctrl+"), (MOD_ALT.0, "Alt+"), (MOD_SHIFT.0, "Shift+")] {
        if mods & flag != 0 {
            name += word;
        }
    }
    if vk == VK_SNAPSHOT.0 as u32 {
        return name + "PrtSc";
    }
    if (VK_F1.0 as u32..=VK_F24.0 as u32).contains(&vk) {
        return format!("{name}F{}", vk - VK_F1.0 as u32 + 1);
    }
    if (b'A' as u32..=b'Z' as u32).contains(&vk) || (b'0' as u32..=b'9' as u32).contains(&vk) {
        name.push(vk as u8 as char);
        return name;
    }
    unsafe {
        let mut scan = (MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) << 16) as i32;
        if (VK_PRIOR.0 as u32..=VK_DOWN.0 as u32).contains(&vk) || vk == VK_INSERT.0 as u32 || vk == VK_DELETE.0 as u32 {
            scan |= 1 << 24;
        }
        let mut text = [0u16; 64];
        let n = GetKeyNameTextW(scan, &mut text);
        name + &if n > 0 { String::from_utf16_lossy(&text[..n as usize]) } else { "?".into() }
    }
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

fn run_command_line() -> String {
    format!("\"{}\" tray", exe_path())
}

pub fn starts_with_windows() -> bool {
    let mut value = [0u16; 1100];
    let mut size = (value.len() * 2) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Snipt"), RRF_RT_REG_SZ, None, Some(value.as_mut_ptr() as *mut _), Some(&mut size)) == ERROR_SUCCESS && run_command_line() == text(&value) }
}

pub fn set_starts_with_windows(on: bool) {
    unsafe {
        if !on {
            _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Snipt"));
            return;
        }
        let command = wide(&run_command_line());
        _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Snipt"), REG_SZ.0, Some(command.as_ptr() as *const _), (command.len() * 2) as u32);
    }
}

/// Asked by the task at the sign-in, which is long before Windows gets to what stands under "Run": whether this copy
/// is to start for this person at all. The value under "Run" stays the switch, and so does the list of Windows itself
/// (Settings > Apps > Startup, Task Manager), whose no is an odd first number.
pub fn wanted_at_sign_in() -> bool {
    let mut mark = [0u8; 64];
    let mut size = mark.len() as u32;
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
    let said = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("Snipt"), RRF_RT_REG_BINARY, None, Some(mark.as_mut_ptr() as *mut _), Some(&mut size)) } == ERROR_SUCCESS;
    starts_with_windows() && !(said && size > 0 && mark[0] & 1 == 1)
}

// ---------------------------------------------------------------- shortcuts, so Snipt opens like any other program

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    StartMenu,
    Desktop,
}

fn link_path(place: Place) -> String {
    known_folder(if place == Place::Desktop { &FOLDERID_Desktop } else { &FOLDERID_Programs }).map_or(String::new(), |folder| folder + "\\Snipt.lnk")
}

pub fn has_shortcut(place: Place) -> bool {
    exists(&link_path(place))
}

pub fn write_shortcut(link: &str) -> bool {
    unsafe {
        let Ok(shortcut) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return false };
        let exe = exe_path();
        _ = shortcut.SetPath(PCWSTR(wide(&exe).as_ptr()));
        _ = shortcut.SetWorkingDirectory(PCWSTR(wide(folder_of(&exe)).as_ptr()));
        _ = shortcut.SetDescription(w!("Screenshots and screen video"));
        shortcut.cast::<IPersistFile>().is_ok_and(|file| file.Save(PCWSTR(wide(link).as_ptr()), true).is_ok())
    }
}

pub fn set_shortcut(place: Place, on: bool) {
    let link = link_path(place);
    if on {
        write_shortcut(&link);
    } else {
        unsafe { _ = DeleteFileW(PCWSTR(wide(&link).as_ptr())) };
    }
}

/// At startup: makes the Start menu one the first time, mends both if the exe moved.
pub fn prepare_shortcuts() {
    let exe = exe_path();
    let s = settings();
    ini_path();
    if PORTABLE.load(Ordering::Relaxed) || (s.start_menu && s.exe == exe) {
        return;
    }
    // An installed copy is in the Start menu already, for everyone on the PC: the installer put it there and takes it
    // away again. A shortcut of this person's own from before would show Snipt twice, and stay behind after removal.
    let installed = crate::update::installed();
    if installed {
        set_shortcut(Place::StartMenu, false);
    }
    for place in [Place::StartMenu, Place::Desktop] {
        if installed && place == Place::StartMenu {
            continue;
        }
        if has_shortcut(place) || (place == Place::StartMenu && !s.start_menu) {
            set_shortcut(place, true);
        }
    }
    s.start_menu = true;
    s.exe = exe;
    s.save();
}
