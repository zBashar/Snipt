//! Reading the screen, and knowing what is on it.
use crate::base::*;
use crate::frames::canvas_of;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR, s, w};

#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub bounds: Rect,
    pub work: Rect,
    pub scale: f32,
    pub primary: bool,
}

/// What a design or a video program has inside it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Canvas {
    #[default]
    None,
    Artboards,
    Preview,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GrabbableWindow {
    pub bounds: Rect,
    pub rounded: bool,
    pub hwnd: HWND,
    /// How far down its title bar goes.
    pub caption: i32,
    pub canvas: Canvas,
}

pub fn screens() -> Vec<Screen> {
    // SNIPT_SMALL_SCREEN=1 stands in for the machines that build this on GitHub, whose only screen is this small
    if testing() && std::env::var_os("SNIPT_SMALL_SCREEN").is_some() {
        return vec![Screen { bounds: bx(0, 0, 1024, 768), work: bx(0, 0, 1024, 720), scale: 1.0, primary: true }];
    }
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            _ = GetMonitorInfoW(monitor, &mut info);
            let (mut x, mut y) = (96u32, 96u32);
            _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            (*(out.0 as *mut Vec<Screen>)).push(Screen { bounds: Rect::of(info.rcMonitor), work: Rect::of(info.rcWork), scale: x as f32 / 96.0, primary: info.dwFlags & MONITORINFOF_PRIMARY != 0 });
            BOOL(1)
        }
    }
    let mut list: Vec<Screen> = Vec::new();
    unsafe { _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize)) };
    if list.is_empty() {
        list.push(Screen { bounds: bx(0, 0, 1024, 768), work: bx(0, 0, 1024, 768), scale: 1.0, primary: true });
    }
    list
}

pub fn screen_at(screens: &[Screen], p: Point) -> Screen {
    let mut best = screens[0];
    let mut nearest = 1e18f64;
    for s in screens {
        let dx = (s.bounds.left - p.x).max(0).max(p.x - s.bounds.right + 1) as f64;
        let dy = (s.bounds.top - p.y).max(0).max(p.y - s.bounds.bottom + 1) as f64;
        let distance = dx * dx + dy * dy;
        if distance < nearest {
            nearest = distance;
            best = *s;
        }
    }
    best
}

pub fn virtual_bounds(screens: &[Screen]) -> Rect {
    screens.iter().fold(screens[0].bounds, |all, s| all.join(&s.bounds))
}

/// For the tests: a hidden desktop has no pixels to copy.
pub static PRETEND_SCREEN: AtomicBool = AtomicBool::new(false);

pub fn grab_screen(area: Rect) -> Option<ImageRef> {
    if PRETEND_SCREEN.load(Ordering::Relaxed) {
        return (area.w() > 0 && area.h() > 0).then(|| ImageRef::new(Image::filled(area.w(), area.h(), 0xFF808080)));
    }
    let mut image = grab_plain(area)?;
    crate::hdr::redo_hdr_screens(&mut image, area); // this way of reading burns the bright parts of a screen with HDR on
    Some(ImageRef::new(image))
}

/// The quick way only, burnt whites on an HDR screen and all: enough for what is only seen blurred.
pub fn grab_plain(area: Rect) -> Option<Image> {
    let (w, h) = (area.w(), area.h());
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut image = None;
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        if let Ok(dib) = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let previous = SelectObject(memory, dib.into());
            if BitBlt(memory, 0, 0, w, h, Some(screen), area.left, area.top, SRCCOPY | CAPTUREBLT).is_ok() {
                _ = GdiFlush();
                let from = std::slice::from_raw_parts(bits as *const Argb, w as usize * h as usize);
                let mut made = Image::new(w, h);
                for (to, from) in made.px.iter_mut().zip(from) {
                    *to = from | 0xFF000000;
                }
                image = Some(made);
            }
            SelectObject(memory, previous);
            _ = DeleteObject(dib.into());
        }
        _ = DeleteDC(memory);
        ReleaseDC(None, screen);
    }
    image
}

fn is_windows_11() -> bool {
    unsafe {
        let Ok(ntdll) = GetModuleHandleW(w!("ntdll")) else { return false };
        let Some(found) = GetProcAddress(ntdll, s!("RtlGetVersion")) else { return false };
        let version: unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32 = std::mem::transmute(found);
        let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
        version(&mut v) == 0 && v.dwBuildNumber >= 22000
    }
}

/// The name of its exe file.
pub fn program_of(window: HWND) -> String {
    unsafe {
        let mut id = 0u32;
        GetWindowThreadProcessId(window, Some(&mut id));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return String::new() };
        let mut path = [0u16; 1024];
        let mut length = 1024u32;
        let told = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).is_ok();
        _ = CloseHandle(process);
        if !told {
            return String::new();
        }
        let path = String::from_utf16_lossy(&path[..length as usize]);
        path.rfind('\\').map_or(String::new(), |cut| path[cut + 1..].to_string())
    }
}

/// Front to back, so the first one under the pointer is the one the user sees.
pub fn visible_windows() -> Vec<GrabbableWindow> {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        unsafe {
            let go_on = BOOL(1);
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return go_on;
            }
            let mut cloaked = 0i32;
            _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            if cloaked != 0 || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
                return go_on;
            }
            let mut affinity = 0u32; // windows that stay out of captures, Snipt's own among them, cannot be picked either
            if GetWindowDisplayAffinity(hwnd, &mut affinity).is_ok() && affinity == WDA_EXCLUDEFROMCAPTURE.0 {
                return go_on;
            }
            let class = class_of(hwnd);
            if class == "Progman" || class == "WorkerW" {
                return go_on;
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, 16).is_err() && GetWindowRect(hwnd, &mut r).is_err() {
                return go_on;
            }
            let r = Rect::of(r);
            if r.w() < 8 || r.h() < 8 {
                return go_on;
            }
            // Windows 11 rounds ordinary windows. A caption tells those apart from bars and custom popups.
            static ELEVEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let eleven = *ELEVEN.get_or_init(is_windows_11);
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let caption = style & WS_CAPTION.0 == WS_CAPTION.0;
            let mut title_bar = 0; // many programs draw their own, so this goes by where the close button is
            if style & (WS_SYSMENU.0 | WS_THICKFRAME.0) != 0 {
                let mut buttons = RECT::default();
                let dpi = GetDpiForWindow(hwnd) as i32;
                let whole = window_rect(hwnd);
                if DwmGetWindowAttribute(hwnd, DWMWA_CAPTION_BUTTON_BOUNDS, &mut buttons as *mut _ as *mut _, 16).is_ok() {
                    title_bar = whole.top + buttons.bottom - r.top;
                }
                title_bar = title_bar.clamp(32 * dpi / 96, 48 * dpi / 96);
            }
            (*(out.0 as *mut Vec<GrabbableWindow>)).push(GrabbableWindow { bounds: r, rounded: eleven && caption && !IsZoomed(hwnd).as_bool(), hwnd, caption: title_bar, canvas: canvas_of(hwnd) });
            go_on
        }
    }
    let mut list: Vec<GrabbableWindow> = Vec::new();
    unsafe { _ = EnumWindows(Some(each), LPARAM(&mut list as *mut _ as isize)) };
    list
}
