//! What everything else is built from: rectangles, pictures, text for Windows, and the window every Snipt window is.
use std::cell::UnsafeCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

/// 0xAARRGGBB, which is also the byte order of a 32-bit Windows bitmap.
pub type Argb = u32;

/// True in the tests: never the user's own settings, screen or network rules.
pub static TESTING: AtomicBool = AtomicBool::new(false);
pub fn testing() -> bool {
    TESTING.load(Ordering::Relaxed)
}

/// Something only the thread with the windows ever touches.
pub struct Ui<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Ui<T> {}
impl<T> Ui<T> {
    pub const fn new(value: T) -> Self {
        Ui(UnsafeCell::new(value))
    }
    #[allow(clippy::mut_from_ref)]
    pub fn get(&self) -> &mut T {
        unsafe { &mut *self.0.get() }
    }
}

// ---------------------------------------------------------------- geometry

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}
pub const fn pt(x: f32, y: f32) -> Pt {
    Pt { x, y }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
pub const fn point(x: i32, y: i32) -> Point {
    Point { x, y }
}
impl Point {
    pub fn f(self) -> Pt {
        pt(self.x as f32, self.y as f32)
    }
    pub fn win(self) -> POINT {
        POINT { x: self.x, y: self.y }
    }
    pub fn of(p: POINT) -> Point {
        point(p.x, p.y)
    }
    /// From the lParam of a mouse message.
    pub fn from_l(l: LPARAM) -> Point {
        point((l.0 & 0xFFFF) as i16 as i32, ((l.0 >> 16) & 0xFFFF) as i16 as i32)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Hash)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
pub const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect { left, top, right, bottom }
}
pub const fn bx(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { left: x, top: y, right: x + w, bottom: y + h }
}
impl Rect {
    pub const fn w(&self) -> i32 {
        self.right - self.left
    }
    pub const fn h(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn grow(&self, n: i32) -> Rect {
        rect(self.left - n, self.top - n, self.right + n, self.bottom + n)
    }
    pub fn has(&self, p: Point) -> bool {
        p.x >= self.left && p.x < self.right && p.y >= self.top && p.y < self.bottom
    }
    pub fn empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }
    /// The smallest rectangle around both. An empty one adds nothing, as with Windows' UnionRect.
    pub fn join(&self, o: &Rect) -> Rect {
        if self.empty() {
            return if o.empty() { Rect::default() } else { *o };
        }
        if o.empty() {
            return *self;
        }
        rect(self.left.min(o.left), self.top.min(o.top), self.right.max(o.right), self.bottom.max(o.bottom))
    }
    /// What both cover, or nothing at all.
    pub fn clip(&self, o: &Rect) -> Rect {
        let r = rect(self.left.max(o.left), self.top.max(o.top), self.right.min(o.right), self.bottom.min(o.bottom));
        if r.empty() { Rect::default() } else { r }
    }
    pub fn shift(&self, x: i32, y: i32) -> Rect {
        rect(self.left + x, self.top + y, self.right + x, self.bottom + y)
    }
    pub fn win(&self) -> RECT {
        RECT { left: self.left, top: self.top, right: self.right, bottom: self.bottom }
    }
    pub fn of(r: RECT) -> Rect {
        rect(r.left, r.top, r.right, r.bottom)
    }
    pub fn pixels(&self) -> i64 {
        self.w() as i64 * self.h() as i64
    }
}

// ---------------------------------------------------------------- pixels

#[derive(Clone)]
pub struct Image {
    pub w: i32,
    pub h: i32,
    /// True only for window grabs with rounded corners.
    pub alpha: bool,
    pub px: Vec<Argb>,
}
pub type ImageRef = Arc<Image>;

impl Image {
    pub fn new(w: i32, h: i32) -> Image {
        Image { w, h, alpha: false, px: vec![0; (w.max(0) as usize) * (h.max(0) as usize)] }
    }
    pub fn filled(w: i32, h: i32, colour: Argb) -> Image {
        Image { w, h, alpha: false, px: vec![colour; (w.max(0) as usize) * (h.max(0) as usize)] }
    }
    pub fn row(&self, y: i32) -> &[Argb] {
        let at = y as usize * self.w as usize;
        &self.px[at..at + self.w as usize]
    }
    pub fn row_mut(&mut self, y: i32) -> &mut [Argb] {
        let at = y as usize * self.w as usize;
        &mut self.px[at..at + self.w as usize]
    }
    pub fn at(&self, x: i32, y: i32) -> Argb {
        self.px[y as usize * self.w as usize + x as usize]
    }
    pub fn set(&mut self, x: i32, y: i32, colour: Argb) {
        self.px[y as usize * self.w as usize + x as usize] = colour;
    }
    pub fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.px.as_ptr() as *const u8, self.px.len() * 4) }
    }
}

pub fn crop(source: &Image, area: Rect) -> Option<Image> {
    let area = area.clip(&bx(0, 0, source.w, source.h));
    if area.empty() {
        return None;
    }
    let mut image = Image::new(area.w(), area.h());
    image.alpha = source.alpha;
    for y in 0..image.h {
        let from = &source.row(area.top + y)[area.left as usize..area.right as usize];
        image.row_mut(y).copy_from_slice(from);
    }
    Some(image)
}

pub const TOP_LEFT: i32 = 1;
pub const TOP_RIGHT: i32 = 2;
pub const BOTTOM_LEFT: i32 = 4;
pub const BOTTOM_RIGHT: i32 = 8;
pub const ALL_CORNERS: i32 = 15;

pub fn round_corners(image: &mut Image, radius: f32, corners: i32) {
    let n = radius.ceil() as i32;
    if n < 1 || corners == 0 || image.w < 2 * n || image.h < 2 * n {
        return;
    }
    image.alpha = true;
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (radius - x as f32 - 0.5, radius - y as f32 - 0.5);
            let cover = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let alpha = ((cover * 255.0 + 0.5) as u32) << 24;
            let (right, bottom) = (image.w - 1 - x, image.h - 1 - y);
            let mut fade = |corner: i32, x: i32, y: i32| {
                if corners & corner != 0 {
                    let p = image.at(x, y);
                    image.set(x, y, (p & 0xFFFFFF) | alpha);
                }
            };
            fade(TOP_LEFT, x, y);
            fade(TOP_RIGHT, right, y);
            fade(BOTTOM_LEFT, x, bottom);
            fade(BOTTOM_RIGHT, right, bottom);
        }
    }
}

// ---------------------------------------------------------------- text for Windows

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Text up to the first zero.
pub fn text(units: &[u16]) -> String {
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

pub fn ticks() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}

pub fn exe_path() -> String {
    let mut path = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(None, &mut path) } as usize;
    String::from_utf16_lossy(&path[..n])
}

/// The folder a file is in, without the last backslash.
pub fn folder_of(path: &str) -> &str {
    path.rfind('\\').map_or("", |cut| &path[..cut])
}

pub fn leaf(path: &str) -> &str {
    path.rfind('\\').map_or(path, |cut| &path[cut + 1..])
}

pub fn exists(path: &str) -> bool {
    unsafe { windows::Win32::Storage::FileSystem::GetFileAttributesW(PCWSTR(wide(path).as_ptr())) != u32::MAX }
}

pub fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000 != 0 }
}

pub fn cursor() -> Point {
    let mut p = POINT::default();
    unsafe { _ = GetCursorPos(&mut p) };
    Point::of(p)
}

pub fn class_of(window: HWND) -> String {
    let mut kind = [0u16; 128];
    let n = unsafe { GetClassNameW(window, &mut kind) }.max(0) as usize;
    String::from_utf16_lossy(&kind[..n])
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).map(|m| HINSTANCE(m.0)).unwrap_or_default() }
}

// ---------------------------------------------------------------- windows

/// Every window Snipt shows is one of these. Whoever owns it keeps it in a Box that does not move while the window is open.
pub trait Window {
    fn hwnd(&self) -> HWND;
    fn set_hwnd(&mut self, hwnd: HWND);
    fn on(&mut self, message: u32, w: WPARAM, l: LPARAM) -> LRESULT;
}

/// What a window does with a message it has no use for.
pub fn default_on(window: &mut dyn Window, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let handle = window.hwnd();
    if message == WM_NCDESTROY {
        unsafe {
            let held = SetWindowLongPtrW(handle, GWLP_USERDATA, 0) as *mut *mut dyn Window;
            if !held.is_null() {
                drop(Box::from_raw(held));
            }
        }
        window.set_hwnd(HWND::default());
    }
    unsafe { DefWindowProcW(handle, message, w, l) }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let mut held = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut *mut dyn Window;
        if message == WM_NCCREATE {
            held = (*(l.0 as *const CREATESTRUCTW)).lpCreateParams as *mut *mut dyn Window;
            (**held).set_hwnd(hwnd);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, held as isize);
        }
        if held.is_null() {
            return DefWindowProcW(hwnd, message, w, l);
        }
        // Whoever comes to the front gets the keyboard too. Without this, Esc never reaches a window that was left and returned to.
        if message == WM_ACTIVATE && (w.0 & 0xFFFF) as u32 != WA_INACTIVE && (w.0 >> 16) & 0xFFFF == 0 {
            _ = SetFocus(Some(hwnd));
        }
        (**held).on(message, w, l)
    }
}

/// What a window without buttons says, as its title: screen readers read that. `aloud`: at once, as Windows' own notes.
pub fn say_as_title(hwnd: HWND, words: &str, aloud: bool) {
    use windows::Win32::UI::Accessibility::NotifyWinEvent;
    unsafe {
        _ = SetWindowTextW(hwnd, PCWSTR(wide(words).as_ptr()));
        if aloud {
            NotifyWinEvent(EVENT_SYSTEM_ALERT, hwnd, OBJID_WINDOW.0, 0);
        }
    }
}

/// Opens the window of `this`, which must stay where it is until the window is destroyed.
pub fn open_window(this: *mut dyn Window, ex_style: WINDOW_EX_STYLE, style: WINDOW_STYLE, r: Rect, title: &str) -> bool {
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    unsafe {
        if !REGISTERED.swap(true, Ordering::Relaxed) {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(window_proc),
                hInstance: instance(),
                hIcon: LoadIconW(Some(instance()), w!("SNIPT")).unwrap_or_default(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("SniptWindow"),
                ..Default::default()
            };
            RegisterClassExW(&class);
        }
        let held = Box::into_raw(Box::new(this));
        let title = wide(title);
        let made = CreateWindowExW(ex_style, w!("SniptWindow"), PCWSTR(title.as_ptr()), style, r.left, r.top, r.w(), r.h(), None, None, Some(instance()), Some(held as *const _));
        let hwnd = (*this).hwnd();
        if made.is_err() || hwnd.is_invalid() {
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0 && made.is_err() {
                // it never got as far as keeping the pointer, or has let go of it again
            }
            return false;
        }
        let off = BOOL(1); // no fade or zoom from the window manager: Snipt moves its own windows
        _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as *const _, 4);
        let corners = 1i32; // square, on Windows 11 too
        _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corners as *const _ as *const _, 4);
        true
    }
}

pub fn destroy(hwnd: HWND) {
    if !hwnd.is_invalid() {
        unsafe { _ = DestroyWindow(hwnd) };
    }
}

pub fn dirty(hwnd: HWND, r: Option<Rect>) {
    if hwnd.is_invalid() {
        return;
    }
    unsafe {
        match r {
            Some(r) if r.empty() => {}
            Some(r) => _ = InvalidateRect(Some(hwnd), Some(&r.win()), false),
            None => _ = InvalidateRect(Some(hwnd), None, false),
        }
    }
}

/// Round corners, where Windows has them for windows (11 and later), in the styles that are round: small ones for
/// small corners. The square styles stay square. Windows' own thin border goes, since Snipt draws its own line.
pub fn round_window(hwnd: HWND, round: bool) {
    let radius = if round { crate::style::look().panel_radius } else { 0.0 };
    // larger corners than Windows makes are cut by `glass::outline`
    let corners: u32 = if radius <= 0.0 || radius > 8.0 { 1 } else { 2 };
    let no_border: u32 = 0xFFFFFFFE;
    unsafe {
        _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(33), &corners as *const _ as *const _, 4);
        _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(34), &no_border as *const _ as *const _, 4);
    }
}

pub fn cloak(hwnd: HWND) {
    let on = BOOL(1);
    unsafe { _ = DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &on as *const _ as *const _, 4) };
}

/// Shows a window only once its first frame is painted, so it never flashes.
pub fn uncloak(hwnd: HWND) {
    let off = BOOL(0);
    unsafe { _ = DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &off as *const _ as *const _, 4) };
}

pub fn window_rect(hwnd: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe { _ = GetWindowRect(hwnd, &mut r) };
    Rect::of(r)
}

pub fn timer(hwnd: HWND, id: usize, ms: u32) {
    if !hwnd.is_invalid() {
        unsafe { SetTimer(Some(hwnd), id, ms, None) };
    }
}

pub fn stop_timer(hwnd: HWND, id: usize) {
    if !hwnd.is_invalid() {
        unsafe { _ = KillTimer(Some(hwnd), id) };
    }
}

pub fn post(hwnd: HWND, message: u32, w: usize, l: isize) {
    unsafe { _ = PostMessageW(Some(hwnd), message, WPARAM(w), LPARAM(l)) };
}

/// A window handle that another thread may post to.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Win(pub isize);
impl Win {
    pub fn of(h: HWND) -> Win {
        Win(h.0 as isize)
    }
    pub fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }
    /// Hands `data` to the window. It belongs to whoever handles the message, see `take`.
    pub fn send<T>(self, message: u32, which: usize, data: T) {
        let raw = Box::into_raw(Box::new(data));
        unsafe {
            if PostMessageW(Some(self.hwnd()), message, WPARAM(which), LPARAM(raw as isize)).is_err() {
                drop(Box::from_raw(raw));
            }
        }
    }
}

/// # Safety
/// Only for a message that was sent with `Win::send` and the same type.
pub unsafe fn take<T>(l: LPARAM) -> Box<T> {
    unsafe { Box::from_raw(l.0 as *mut T) }
}

// ---------------------------------------------------------------- windows that were replaced

static RETIRED: Ui<Vec<Box<dyn std::any::Any>>> = Ui::new(Vec::new());

/// Keeps what a closed window was made of until nothing can be in the middle of using it: the main loop lets go of it.
pub fn retire<T: 'static>(old: Box<T>) {
    RETIRED.get().push(old);
}

pub fn sweep_retired() {
    if !RETIRED.get().is_empty() {
        RETIRED.get().clear();
    }
}
