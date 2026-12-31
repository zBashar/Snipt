//! The part that stays running: tray icon, shortcuts, and handing each capture to the right place.
use crate::base::*;
use crate::capture::*;
use crate::flyouts::*;
use crate::history::*;
use crate::longpage::{PageEnd, start_long_page};
use crate::ocr::{Read, find_private_async, read_text_async};
use crate::output::*;
use crate::overlay::Overlay;
use crate::popups::*;
use crate::recordbar::recorder_window;
use crate::settings::*;
use crate::update::{self, UpdateResult};
use crate::widget::*;
use crate::words::*;
use crate::*;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Memory::{GetProcessHeap, HEAP_FLAGS, HeapCompact};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, PWSTR, w};

const WM_CLEANUP: u32 = WM_APP + 9;
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

// ---------------------------------------------------------------- windows

/// Windows only lets the program that saw the last input come to the front. Tapping an unassigned key satisfies that,
/// and also stops the Start menu from opening when Win is released after Win+Shift+S.
fn tap_unassigned_key() {
    let keys = [key_input(VIRTUAL_KEY(0xE8), KEYBD_EVENT_FLAGS(0)), key_input(VIRTUAL_KEY(0xE8), KEYEVENTF_KEYUP)];
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
}

pub fn take_foreground(hwnd: HWND) {
    unsafe {
        let taken = || SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd;
        let insist = || {
            tap_unassigned_key();
            taken()
        };
        if !taken() && !insist() {
            if let Some(flyout) = flyout_in_front() {
                catch_escape(false); // Task View is about to be sent one
                put_away(flyout);
                // Windows then brings back the program that was in front before, sometimes a moment later. Wait until it has settled.
                let (mut i, mut calm) = (0, 0);
                while i < 40 && calm < 6 {
                    if GetForegroundWindow() == hwnd {
                        calm += 1;
                    } else {
                        calm = 0;
                        if !taken() {
                            insist();
                        }
                    }
                    i += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
        _ = SetFocus(Some(hwnd));
    }
}

// ---------------------------------------------------------------- shortcuts

const KEY_AREA: i32 = 1;
const KEY_WIDGET: i32 = 2;
const KEY_AGAIN: i32 = 3;
const KEY_PRINT_SCREEN: i32 = 4;
const KEY_ESCAPE: i32 = 5;

struct Keys {
    failed: Vec<u32>,
    hook_thread: Option<std::thread::JoinHandle<()>>,
    hook_thread_id: u32,
    escape_caught: bool,
}
static KEYS: Ui<Keys> = Ui::new(Keys { failed: Vec::new(), hook_thread: None, hook_thread_id: 0, escape_caught: false });
static HOOK: AtomicIsize = AtomicIsize::new(0);
static HELD: AtomicU32 = AtomicU32::new(0);
/// When the held key was last heard of, in ticks. A key that is really held repeats many times a second.
static HELD_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[link(name = "wtsapi32")]
unsafe extern "system" {
    fn WTSRegisterSessionNotification(window: HWND, flags: u32) -> i32;
}
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;

/// After the lock screen, sleep, another person's turn or a question from Windows, the letting go of a key may never
/// have been heard, and Windows may have dropped the hook. So nothing counts as held any more and the keys are set
/// anew: the first press afterwards works.
pub fn keys_anew() {
    HELD.store(0, Relaxed);
    if !main_window().is_invalid() && !testing() {
        apply_hotkeys();
    }
}

/// Print Screen, Win+Shift+S and Win+Shift+R belong to Snipping Tool, and Windows gives no other way to take them over
/// without editing the registry. This looks at those three shortcuts and passes every other key straight on. Nothing is stored or logged.
/// It only runs while "Replace Snipping Tool" is on, and quitting Snipt gives them all back.
pub unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let hook = Some(HHOOK(HOOK.load(Relaxed) as _));
        let vk = (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode;
        if code != HC_ACTION as i32 || (vk != VK_SNAPSHOT.0 as u32 && vk != 'S' as u32 && vk != 'R' as u32) {
            return CallNextHookEx(hook, code, w, l);
        }
        let message = w.0 as u32;
        let (now, down) = (ticks(), message == WM_KEYDOWN || message == WM_SYSKEYDOWN);
        if HELD.load(Relaxed) == vk && down && now.saturating_sub(HELD_AT.load(Relaxed)) > 1000 {
            // Silence for a second and then a press: the key was let go where Snipt could not hear it, as behind the
            // lock screen or a question from Windows. This is a new press.
            HELD.store(0, Relaxed);
        }
        if HELD.load(Relaxed) == vk {
            HELD_AT.store(now, Relaxed);
            if message == WM_KEYUP || message == WM_SYSKEYUP {
                HELD.store(0, Relaxed);
            }
            return LRESULT(1);
        }
        if message == WM_KEYDOWN || message == WM_SYSKEYDOWN {
            let (win, shift, other) = (key_down(VK_LWIN) || key_down(VK_RWIN), key_down(VK_SHIFT), key_down(VK_CONTROL) || key_down(VK_MENU));
            if !other && (if vk == VK_SNAPSHOT.0 as u32 { !win && !shift } else { win && shift }) {
                HELD.store(vk, Relaxed);
                HELD_AT.store(now, Relaxed);
                tap_unassigned_key();
                post(main_window(), WM_SNIPT, if vk == 'R' as u32 { Command::Video } else { Command::Area } as usize, 0);
                return LRESULT(1);
            }
        }
        CallNextHookEx(hook, code, w, l)
    }
}

pub fn suspend_hotkeys() {
    unsafe {
        for id in [KEY_AREA, KEY_WIDGET, KEY_AGAIN, KEY_PRINT_SCREEN] {
            _ = UnregisterHotKey(Some(main_window()), id);
        }
        let keys = KEYS.get();
        if let Some(thread) = keys.hook_thread.take() {
            use std::os::windows::io::AsRawHandle;
            // Asked again until it has heard: one that is only just starting cannot be told yet. A second at most, so
            // a thread that does not answer never holds up the whole program.
            let handle = HANDLE(thread.as_raw_handle() as _);
            for _ in 0..20 {
                _ = PostThreadMessageW(keys.hook_thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
                if WaitForSingleObject(handle, 50) == WAIT_OBJECT_0 {
                    break;
                }
            }
        }
    }
}

pub fn apply_hotkeys() {
    suspend_hotkeys();
    let keys = KEYS.get();
    keys.failed.clear();
    let s = settings();
    unsafe {
        for (id, key) in [(KEY_AREA, s.area_key), (KEY_WIDGET, s.widget_key), (KEY_AGAIN, s.again_key)] {
            if key != 0 && RegisterHotKey(Some(main_window()), id, HOT_KEY_MODIFIERS(key >> 16) | MOD_NOREPEAT, key & 0xFFFF).is_err() {
                keys.failed.push(key);
            }
        }
        if !s.replace_snipping_tool {
            return;
        }
        // Hooks do not see keys typed into programs running as administrator. A normal hotkey does, when it is free.
        _ = RegisterHotKey(Some(main_window()), KEY_PRINT_SCREEN, MOD_NOREPEAT, VK_SNAPSHOT.0 as u32);
        // The hook gets its own thread, so typing never waits for Snipt to finish drawing.
        let (ready, is_ready) = std::sync::mpsc::channel::<u32>();
        let thread = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
            let mut msg = MSG::default();
            _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(instance()), 0).unwrap_or_default();
            HOOK.store(hook.0 as isize, Relaxed);
            _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            _ = ready.send(GetCurrentThreadId());
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
            if !hook.is_invalid() {
                _ = UnhookWindowsHookEx(hook);
            }
            _ = HOOK.compare_exchange(hook.0 as isize, 0, Relaxed, Relaxed); // only its own: a newer hook may be in place by now
        });
        if let Ok(thread) = thread {
            use std::os::windows::io::AsRawHandle;
            _ = is_ready.recv_timeout(std::time::Duration::from_secs(1));
            keys.hook_thread_id = windows::Win32::System::Threading::GetThreadId(HANDLE(thread.as_raw_handle() as _)); // known even if it is slow to start
            keys.hook_thread = Some(thread);
        }
    }
}

/// The capture screen covers everything, so Esc has to close it even when another program took the keyboard. Only then does Snipt
/// ask Windows for that key, and it gives it back as soon as it has the keyboard again or the capture is over.
fn catch_escape(on: bool) {
    let keys = KEYS.get();
    if on == keys.escape_caught {
        return;
    }
    unsafe {
        if on {
            keys.escape_caught = RegisterHotKey(Some(main_window()), KEY_ESCAPE, MOD_NOREPEAT, VK_ESCAPE.0 as u32).is_ok();
        } else {
            _ = UnregisterHotKey(Some(main_window()), KEY_ESCAPE);
            keys.escape_caught = false;
        }
    }
}

fn watch_escape() {
    let front = unsafe { GetForegroundWindow() };
    let ours = !front.is_invalid() && front != main_window() && own_window(front);
    catch_escape(overlay_is_open() && !ours && flyout_in_front().is_none()); // the Start menu closes on its own Esc, and the next one is for Snipt
}

/// Three quick presses of Esc, for when other programs should go on getting that key: counting down, or about to record.
pub struct EscapeTaps {
    /// Held since before does not count.
    down: bool,
    taps: i32,
    last: u64,
}
impl Default for EscapeTaps {
    fn default() -> Self {
        EscapeTaps { down: true, taps: 0, last: 0 }
    }
}
impl EscapeTaps {
    /// Ask often. True once, at the third press.
    pub fn enough(&mut self, held: bool, now: u64) -> bool {
        let pressed = held && !self.down;
        self.down = held;
        if !pressed {
            return false;
        }
        self.taps = if now.wrapping_sub(self.last) < 600 { self.taps + 1 } else { 1 };
        self.last = now;
        self.taps == 3
    }
}

pub fn hotkey_failed(key: u32) -> bool {
    KEYS.get().failed.contains(&key)
}

// ---------------------------------------------------------------- captures

struct Capture {
    overlay: Option<Box<Overlay>>,
    last_area: Rect,
    /// When the capture on screen was started.
    time: SYSTEMTIME,
    /// What is on screen is an earlier snip, not a new one.
    editing: bool,
    waiting: Command,
    seconds_left: i32,
    /// While counting down.
    giving_up: EscapeTaps,
    tray_was_open: bool,
}
static CAPTURE: Ui<Option<Capture>> = Ui::new(None);

fn capture() -> &'static mut Capture {
    CAPTURE.get().get_or_insert_with(|| Capture { overlay: None, last_area: Rect::default(), time: SYSTEMTIME::default(), editing: false, waiting: Command::None, seconds_left: 0, giving_up: EscapeTaps::default(), tray_was_open: false })
}

fn dimensions(image: &Image) -> String {
    format!("{} \u{00D7} {}", image.w, image.h)
}

fn deliver(image: Option<ImageRef>, save: bool, when: Option<&SYSTEMTIME>) {
    let Some(image) = image else { return };
    let mut note = Note { image: Some(image.clone()), ..Default::default() };
    if save {
        note.file = save_image(&image);
        if note.file.is_empty() {
            // the work on it is not lost with it: it stays in Recent, and with no room there either, on the clipboard
            let kept = when.is_some() && remember(&image, when);
            let copied = when.is_some() && !kept && copy_image(&image, when).0;
            return show_toast_of(ToastKind::Problem, l(S::SaveFailed), l(if kept { S::SaveFailedKept } else if copied { S::Copied } else { S::SaveFailedNote }));
        }
        note.title = l(S::Saved).to_string();
        note.text = leaf(&note.file).to_string();
        show_toast(note);
        if when.is_some() {
            remember(&image, when);
        }
        return;
    }
    let (copied, copy) = copy_image(&image, when);
    if !copied {
        return show_toast_of(ToastKind::Problem, l(S::ClipboardBusy), l(if copy.is_empty() { S::ClipboardNote } else { S::ClipboardKept }));
    }
    note.copy = copy;
    note.title = l(S::Copied).to_string();
    note.text = dimensions(&image);
    show_toast(note);
}

pub fn deliver_image(image: ImageRef, save: bool) {
    deliver(Some(image), save, None);
}

/// Recording and updating run as short processes of their own, so whatever they load is gone again afterwards.
pub fn start_self(arguments: &str) -> bool {
    unsafe {
        let exe = exe_path();
        let mut line = wide(&format!("\"{exe}\" {arguments}"));
        let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut process = PROCESS_INFORMATION::default();
        if CreateProcessW(PCWSTR(wide(&exe).as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, None, &start, &mut process).is_err() {
            return false;
        }
        _ = CloseHandle(process.hThread);
        _ = CloseHandle(process.hProcess);
        true
    }
}

fn start_recorder(area: Rect) {
    if !start_self(&format!("record {} {} {} {}", area.left, area.top, area.right, area.bottom)) {
        show_toast_of(ToastKind::Problem, l(S::VideoFailed), l(S::VideoFailedNote));
    }
}

// ---------------------------------------------------------------- updates

struct Updates {
    /// Downloaded and in place, waiting for a restart.
    ready_version: String,
    /// The last UpdateResult, or none when it has not looked yet.
    state: Option<UpdateResult>,
    checking_since: u64,
    started: u64,
    /// What this copy's own file looked like when it started. The installer's task changes it under a running copy.
    own_file: u64,
    /// Until when to look often for that change, after asking for it.
    coming_until: u64,
    coming_version: String,
}
static UPDATES: Ui<Updates> = Ui::new(Updates { ready_version: String::new(), state: None, checking_since: 0, started: 0, own_file: 0, coming_until: 0, coming_version: String::new() });

pub fn update_is_ready() -> bool {
    !UPDATES.get().ready_version.is_empty()
}

/// Is it looking for a newer version, or fetching one?
pub fn update_is_coming() -> bool {
    let u = UPDATES.get();
    !update_is_ready() && (u.checking_since != 0 || u.coming_until != 0)
}

pub fn update_note() -> String {
    let u = UPDATES.get();
    if update_is_ready() {
        return fill(S::IsReady, &u.ready_version);
    }
    if u.coming_until != 0 {
        return fill(S::Fetching, &u.coming_version);
    }
    if update_is_coming() {
        return l(S::Checking).to_string();
    }
    match u.state {
        Some(UpdateResult::Latest) => fill(S::IsLatest, &update::version()),
        Some(UpdateResult::Unreachable) => l(S::CannotCheck).to_string(),
        Some(UpdateResult::Refused) => l(S::CannotTrust).to_string(),
        Some(UpdateResult::Blocked) => l(S::CannotReplace).to_string(),
        _ => fill(S::VersionIs, &update::version()),
    }
}

fn hours_now() -> i32 {
    let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    ((((now.dwHighDateTime as u64) << 32) | now.dwLowDateTime as u64) / 36_000_000_000) as i32
}

fn check_for_update() {
    let u = UPDATES.get();
    if u.checking_since != 0 || update_is_ready() {
        return;
    }
    let s = settings();
    s.load();
    s.last_check = hours_now();
    s.save();
    if start_self(&format!("update {}", main_window().0 as usize)) {
        u.checking_since = ticks();
    } else {
        u.state = Some(UpdateResult::Blocked);
    }
    refresh_widget();
}

fn offer_restart(version: &str) {
    UPDATES.get().ready_version = version.to_string();
    show_toast(Note { title: fill(S::IsReady, version), text: l(S::IsReadyNote).to_string(), restart: true, ..Default::default() });
}

fn update_arrived(data: &COPYDATASTRUCT) {
    let u = UPDATES.get();
    u.checking_since = 0;
    let result = UpdateResult::from(data.dwData);
    u.state = Some(result);
    let version = if data.cbData >= 2 && !data.lpData.is_null() { text(unsafe { std::slice::from_raw_parts(data.lpData as *const u16, data.cbData as usize / 2) }) } else { String::new() };
    if result == UpdateResult::Ready && !version.is_empty() {
        offer_restart(&version);
    } else if result == UpdateResult::Coming {
        // the installer's task is putting it in place: look for it every little while
        u.coming_until = ticks() + 180_000;
        u.coming_version = version;
        timer(main_window(), 6, 2000);
    }
    refresh_widget();
}

/// Has the installer's task put a newer file where this copy runs from?
fn watch_own_file() {
    let u = UPDATES.get();
    if update_is_ready() || u.own_file == 0 {
        return;
    }
    let exe = exe_path();
    let now = update::file_mark(&exe);
    if now != 0 && now != u.own_file {
        let version = crate::late::version_text(&exe, "ProductVersion");
        if !version.is_empty() && version != update::version() {
            u.coming_until = 0;
            stop_timer(main_window(), 6);
            offer_restart(&version);
            refresh_widget();
            return;
        }
    }
    if u.coming_until != 0 && ticks() > u.coming_until {
        u.coming_until = 0;
        u.state = Some(UpdateResult::Unreachable);
        stop_timer(main_window(), 6);
        refresh_widget();
    }
}

fn watch_updates() {
    let u = UPDATES.get();
    if u.checking_since != 0 && ticks() - u.checking_since > 180_000 {
        u.checking_since = 0;
        u.state = Some(UpdateResult::Unreachable);
        refresh_widget();
    }
    if update::installed() {
        return watch_own_file(); // the installer's task looks by itself, once a day
    }
    // A minute after starting, so signing in to Windows stays quick, and then once a day, or once an hour for test versions.
    let s = settings();
    if s.auto_update && u.checking_since == 0 && ticks() - u.started > 60_000 && (hours_now() - s.last_check).abs() >= if s.test_versions { 1 } else { 24 } {
        check_for_update();
    }
}

fn on_finish(finish: Finish, image: Option<ImageRef>, area: Rect, colour: Argb) {
    let c = capture();
    stop_timer(main_window(), 4);
    catch_escape(false);
    close_widget(); // it was only there to help choose
    post(main_window(), WM_CLEANUP, 0, 0);
    if finish == Finish::Cancel {
        return;
    }
    if finish != Finish::Colour && !c.editing {
        c.last_area = area;
    }
    let s = settings();
    if s.captures < 5 {
        s.load();
        s.captures += 1;
        s.save();
    }
    let time = c.time;
    match finish {
        Finish::Copy => deliver(image, false, Some(&time)),
        Finish::Save => deliver(image, true, Some(&time)),
        Finish::Pin => {
            if let Some(image) = image {
                remember(&image, Some(&time));
                // larger than the area when it has a background
                let at = point((area.left + area.right - image.w) / 2, (area.top + area.bottom - image.h) / 2);
                open_pin(image, at);
            }
        }
        Finish::Text => {
            if let Some(image) = image {
                read_text_async(image);
            }
        }
        Finish::LongPage => start_long_page(area),
        Finish::Video => start_recorder(area),
        Finish::Colour => {
            let hex = format!("#{:06X}", colour & 0xFFFFFF);
            if copy_text(&hex) {
                show_toast_of(ToastKind::Done, l(S::ColourCopied), &hex);
            } else {
                show_toast_of(ToastKind::Problem, l(S::ClipboardBusy), l(S::ClipboardNote));
            }
        }
        Finish::Cancel => {}
    }
}

pub fn overlay_is_open() -> bool {
    capture().overlay.as_ref().is_some_and(|o| !o.hwnd.is_invalid() && unsafe { IsWindowVisible(o.hwnd) }.as_bool())
}

fn command_of(mode: Mode) -> Command {
    match mode {
        Mode::LongPage => Command::LongPage,
        Mode::CopyText => Command::CopyText,
        Mode::PickColour => Command::PickColour,
        Mode::Video => Command::Video,
        Mode::Area => Command::Area,
    }
}

fn connect(o: &mut Overlay) {
    o.on_copy = Some(Box::new(|image| {
        let time = capture().time;
        copy_image(&image, Some(&time)).0
    }));
    o.on_hide = Some(Box::new(|image, ticket| {
        if let Some(overlay) = &capture().overlay {
            find_private_async(overlay.hwnd, image, ticket);
        }
    }));
    o.on_look = Some(Box::new(|look| {
        let s = settings();
        s.load();
        s.backdrop = look.style;
        s.backdrop_room = look.room;
        s.backdrop_shadow = look.shadow;
        s.backdrop_round = look.round;
        s.save();
    }));
}

/// Puts a new capture screen in the place of the last one.
fn new_overlay(mode: Mode) -> &'static mut Overlay {
    let c = capture();
    if let Some(old) = c.overlay.take() {
        destroy(old.hwnd);
        retire(old);
    }
    let overlay = c.overlay.insert(Box::new(Overlay::new(mode, Box::new(on_finish))));
    connect(overlay);
    overlay
}

pub fn open_overlay(mode: Mode) {
    if overlay_is_open() {
        return;
    }
    let cursor = cursor();
    let screens = screens();
    let all = virtual_bounds(&screens);
    let flyout = flyout_in_front();
    let Some(shot) = grab_screen(all) else { return };
    let c = capture();
    c.time = local_time();
    c.editing = false;
    let overlay = new_overlay(mode);
    overlay.hint = mode != Mode::Area || settings().captures < 5;
    let mut windows = visible_windows();
    let mut open: Vec<Rect> = Vec::new(); // the menus in the picture, for Snipt's own to stay clear of
    for window in &windows {
        let kind = class_of(window.hwnd);
        // the last: hidden tray icons
        if ["#32768", "Xaml_WindowedPopupClass", "TopLevelWindowForOverflowXamlIsland"].contains(&kind.as_str()) {
            open.push(window.bounds);
        }
    }
    if let Some(flyout) = flyout {
        // the Start menu and the like are not among those, and are in front of them
        let r = window_rect(flyout);
        if !r.empty() {
            let pieces = flyout_panels(&shot, r.shift(-all.left, -all.top), unsafe { GetDpiForWindow(flyout) } as f32 / 96.0);
            if pieces.is_empty() {
                windows.insert(0, GrabbableWindow { bounds: r, rounded: false, ..Default::default() });
            }
            for piece in pieces {
                let piece = piece.shift(all.left, all.top);
                open.push(piece);
                windows.insert(0, GrabbableWindow { bounds: piece, rounded: true, ..Default::default() });
            }
        }
    }
    overlay.load(shot, &screens, &windows, cursor);
    // The menu comes along, in its corner of the screen the pointer is on. The picture was already taken without it, and it
    // leaves the moment a selection starts, so it is never in the way of what is being selected either.
    overlay.on_waiting = Some(Box::new(show_widget_beside));
    overlay.on_key = Some(Box::new(|wanted| {
        if !capture_with(wanted) {
            post(main_window(), WM_SNIPT, wanted as usize, 0);
        }
    }));
    overlay.show();
    open_widget_beside(&screen_at(&screens, cursor), command_of(mode), &open);
    timer(main_window(), 4, 100);
    watch_escape();
}

pub fn fits_a_screen(image: &Image) -> bool {
    let screen = screen_at(&screens(), cursor()).bounds;
    image.w <= screen.w() && image.h <= screen.h()
}

/// The snip goes back on the frozen screen, in the middle, with all the same tools around it.
pub fn edit_image(image: ImageRef) {
    if overlay_is_open() || !fits_a_screen(&image) {
        return;
    }
    close_widget();
    close_history();
    unsafe {
        _ = DwmFlush();
        _ = DwmFlush();
    }
    let cursor = cursor();
    let screens = screens();
    let screen = screen_at(&screens, cursor);
    let all = virtual_bounds(&screens);
    let Some(shot) = grab_screen(all) else { return };
    let mut shot = std::sync::Arc::try_unwrap(shot).unwrap_or_else(|shared| (*shared).clone());
    let (above, below) = ((48.0 * screen.scale) as i32, (120.0 * screen.scale) as i32); // room for its size, and for the tools
    let mut room = rect(screen.work.left, screen.work.top + above, screen.work.right, screen.work.bottom - below);
    if room.h() < image.h || room.w() < image.w {
        room = screen.bounds;
    }
    let place = bx((room.left + room.right - image.w) / 2, (room.top + room.bottom - image.h) / 2, image.w, image.h);
    for y in 0..image.h {
        let from = image.row(y);
        let to = &mut shot.row_mut(place.top - all.top + y)[(place.left - all.left) as usize..];
        for x in 0..image.w as usize {
            to[x] = from[x] | 0xFF000000; // the colour under a see-through corner is still there
        }
    }
    let open = |x: i32, y: i32| image.alpha && image.at(x, y) >> 24 < 128;
    let (right, bottom) = (image.w - 1, image.h - 1);
    let corners = if open(0, 0) { TOP_LEFT } else { 0 } | if open(right, 0) { TOP_RIGHT } else { 0 } | if open(0, bottom) { BOTTOM_LEFT } else { 0 } | if open(right, bottom) { BOTTOM_RIGHT } else { 0 };
    let c = capture();
    c.time = local_time(); // a changed copy joins the history, and the original stays
    c.editing = true;
    let overlay = new_overlay(Mode::Area);
    overlay.load_picture(ImageRef::new(shot), &screens, place, corners, cursor);
    overlay.show();
    timer(main_window(), 4, 100);
    watch_escape();
}

pub fn is_link(text: &str) -> bool {
    let starts = |with: &str| text.get(..with.len()).is_some_and(|start| start.eq_ignore_ascii_case(with));
    if !(starts("https://") || starts("http://")) || text.encode_utf16().count() > 2000 {
        return false; // never a program or a file, whatever a QR code asks for
    }
    !text.chars().any(|c| c <= ' ' || c == '"')
}

pub fn open_link(link: &str) -> bool {
    is_link(link) && unsafe { ShellExecuteW(None, w!("open"), PCWSTR(wide(link).as_ptr()), None, None, SW_SHOWNORMAL) }.0 as isize > 32
}

pub fn cancel_capture() {
    if overlay_is_open() {
        if let Some(overlay) = capture().overlay.as_mut() {
            overlay.complete(Finish::Cancel);
        }
    }
}

pub fn capture_with(wanted: Command) -> bool {
    if !overlay_is_open() {
        return false;
    }
    let overlay = capture().overlay.as_mut().unwrap();
    let mode = match wanted {
        Command::None => {
            take_foreground(overlay.hwnd);
            show_widget_beside(true);
            return true;
        }
        Command::FullScreen => {
            show_widget_beside(false);
            overlay.take_screen();
            return true;
        }
        // captures of their own
        Command::SameArea | Command::History => {
            cancel_capture();
            return false;
        }
        Command::LongPage => Mode::LongPage,
        Command::CopyText => Mode::CopyText,
        Command::PickColour => Mode::PickColour,
        Command::Video => Mode::Video,
        _ => Mode::Area,
    };
    overlay.set_mode(mode);
    choose_beside(command_of(mode));
    true
}

// ---------------------------------------------------------------- commands

fn name_of(c: Command) -> S {
    match c {
        Command::Video => S::RecordVideo,
        Command::FullScreen => S::FullScreen,
        Command::LongPage => S::LongPage,
        Command::CopyText => S::CopyText,
        Command::PickColour => S::PickColour,
        Command::SameArea => S::SameArea,
        _ => S::Area,
    }
}

pub fn run(command: Command, delay: i32) {
    let main = main_window();
    let spoken = settings().hear();
    if spoken {
        settings().save();
    }
    if crate::style::follow() || spoken {
        look_changed(); // another program changed the style they share
    }
    if command == Command::None {
        return sweep_pins();
    }
    if command == Command::ReplaceOn || command == Command::ReplaceOff {
        // the installer's choice, for a copy that is running: it follows at once
        let s = settings();
        s.replace_snipping_tool = command == Command::ReplaceOn;
        s.save();
        apply_hotkeys();
        return refresh_widget();
    }
    timer(main, 2, 30000); // some time after, give back whatever this used
    if command == Command::CheckUpdate {
        return check_for_update(); // also from the settings next to a capture
    }
    let c = capture();
    if overlay_is_open() {
        if command == Command::Area && c.overlay.as_ref().is_some_and(|o| o.waiting()) {
            cancel_capture(); // the same shortcut again puts it all away
        }
        return;
    }
    if command == Command::Widget {
        dismiss_history();
        if widget_is_open() {
            dismiss_widget();
        } else if !widget_just_left() {
            open_widget(); // clicking the tray icon while it is open closes it, and leaves it closed
        }
        return;
    }
    if command == Command::Video {
        let recorder = recorder_window();
        if !recorder.is_invalid() {
            // the same button and shortcut stop it again
            dismiss_widget();
            post(recorder, WM_SNIPT, 1, 0);
            return;
        }
    }
    if command == Command::History {
        let open = history_is_open();
        dismiss_widget();
        if open {
            dismiss_history();
        } else {
            open_history();
        }
        return;
    }
    if widget().is_some_and(|w| !w.hwnd.is_invalid()) || history().is_some_and(|h| !h.hwnd.is_invalid()) {
        close_widget();
        close_history();
        unsafe {
            _ = DwmFlush(); // let the widget leave the screen before copying it
            _ = DwmFlush();
        }
    }
    if delay > 0 {
        c.waiting = command;
        c.seconds_left = delay;
        timer(main, 1, 1000);
        c.giving_up = EscapeTaps::default();
        timer(main, 5, 20);
        show_toast_of(ToastKind::Wait, l(name_of(command)), &c.seconds_left.to_string());
        return;
    }
    stop_timer(main, 1);
    stop_timer(main, 5);
    c.waiting = Command::None;
    match command {
        Command::Area => open_overlay(Mode::Area),
        Command::LongPage => open_overlay(Mode::LongPage),
        Command::CopyText => open_overlay(Mode::CopyText),
        Command::PickColour => open_overlay(Mode::PickColour),
        Command::Video => open_overlay(Mode::Video),
        Command::FullScreen => {
            c.last_area = screen_at(&screens(), cursor()).bounds;
            deliver(grab_screen(c.last_area), false, None);
        }
        Command::SameArea => {
            if c.last_area.empty() {
                open_overlay(Mode::Area);
            } else {
                deliver(grab_screen(c.last_area), false, None);
            }
        }
        Command::Folder => reveal(""),
        Command::Restart => {
            if start_self("restarted") {
                destroy(main);
            }
        }
        Command::Quit => destroy(main),
        _ => {}
    }
}

// ---------------------------------------------------------------- tray

fn tray(action: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: main_window(), uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
        let icon = LoadImageW(Some(instance()), w!("SNIPT"), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED);
        data.hIcon = HICON(icon.map_or(std::ptr::null_mut(), |i| i.0));
        for (to, from) in data.szTip.iter_mut().zip("Snipt".encode_utf16()) {
            *to = from;
        }
        _ = Shell_NotifyIconW(action, &data);
    }
}

fn tray_menu() {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let add = |command: Command, name: S| _ = AppendMenuW(menu, MF_STRING, command as usize, PCWSTR(wide(l(name)).as_ptr()));
        let line = || _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(Command::Area, S::Area);
        add(Command::FullScreen, S::FullScreen);
        add(Command::Video, if recorder_window().is_invalid() { S::RecordVideo } else { S::StopRecording });
        line();
        add(Command::Widget, S::OpenSnipt);
        add(Command::History, S::RecentSnips);
        add(Command::Folder, S::OpenFolder);
        line();
        add(Command::Quit, S::Quit);
        _ = SetMenuDefaultItem(menu, Command::Widget as u32, 0);
        let p = cursor();
        _ = SetForegroundWindow(main_window());
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | if settings().arabic { TPM_LAYOUTRTL } else { TRACK_POPUP_MENU_FLAGS(0) };
        let chosen = TrackPopupMenu(menu, flags, p.x, p.y, None, main_window(), None).0;
        _ = DestroyMenu(menu);
        if chosen != 0 {
            post(main_window(), WM_SNIPT, chosen as usize, 0);
        }
    }
}

pub unsafe extern "system" fn main_proc(hwnd: HWND, message: u32, w: WPARAM, lp: LPARAM) -> LRESULT {
    let created = TASKBAR_CREATED.load(Relaxed);
    if message == created && created != 0 {
        tray(NIM_ADD); // Explorer restarted
        return LRESULT(0);
    }
    let c = capture();
    match message {
        WM_SNIPT => run(Command::from(w.0), lp.0 as i32),
        WM_HOTKEY => match w.0 as i32 {
            KEY_AREA | KEY_PRINT_SCREEN => run(Command::Area, 0),
            KEY_WIDGET => run(Command::Widget, 0),
            KEY_AGAIN => run(Command::SameArea, 0),
            KEY_ESCAPE => {
                if overlay_is_open() {
                    if let Some(overlay) = c.overlay.as_mut() {
                        overlay.key_down(VK_ESCAPE.0 as u32, false, false);
                    }
                }
            }
            _ => return unsafe { DefWindowProcW(hwnd, message, w, lp) }, // Esc, while a long page is scrolling
        },
        WM_TRAY => match lp.0 as u32 & 0xFFFF {
            WM_LBUTTONDOWN => c.tray_was_open = widget_is_open() || widget_just_left(),
            WM_LBUTTONUP if !c.tray_was_open => run(Command::Widget, 0),
            WM_RBUTTONUP => tray_menu(),
            _ => {}
        },
        WM_TIMER => match w.0 {
            1 => {
                c.seconds_left -= 1;
                if c.seconds_left > 0 {
                    show_toast_of(ToastKind::Wait, l(name_of(c.waiting)), &c.seconds_left.to_string());
                } else {
                    run(c.waiting, 0);
                }
            }
            3 => watch_updates(),
            4 => watch_escape(),
            5 => {
                if c.giving_up.enough(key_down(VK_ESCAPE), ticks()) {
                    stop_timer(hwnd, 1);
                    stop_timer(hwnd, 5);
                    c.waiting = Command::None;
                    close_toast();
                }
            }
            6 => watch_own_file(),
            2 => unsafe {
                stop_timer(hwnd, 2);
                if let Ok(heap) = GetProcessHeap() {
                    HeapCompact(heap, HEAP_FLAGS(0));
                }
                if !overlay_is_open() && !widget_is_open() && !history_is_open() {
                    _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
                }
            },
            _ => {}
        },
        WM_CLEANUP => {
            if let Some(old) = c.overlay.take() {
                destroy(old.hwnd);
                retire(old);
            }
            timer(hwnd, 2, 5000);
        }
        WM_TEXT_READY => {
            let said: Box<String> = unsafe { take(lp) };
            let code = w.0 == Read::Code as usize;
            if w.0 == Read::NoLanguage as usize {
                show_toast_of(ToastKind::Problem, l(S::OcrMissing), l(S::OcrMissingNote));
            } else if said.is_empty() {
                show_toast_of(ToastKind::Problem, l(S::NoText), l(S::NoTextNote));
            } else if copy_text(&said) {
                let mut note = Note { title: l(if code { S::CodeCopied } else { S::TextCopied }).to_string(), ..Default::default() };
                note.text = said.split(['\r', '\n']).next().unwrap_or("").to_string();
                if code && is_link(&said) {
                    note.link = *said;
                }
                show_toast(note);
            } else {
                show_toast_of(ToastKind::Problem, l(S::ClipboardBusy), l(S::ClipboardNote));
            }
        }
        WM_SCROLL_DONE => {
            let page: Box<Option<ImageRef>> = unsafe { take(lp) };
            let why = PageEnd::from(w.0); // say plainly whether that was all of it, and if not, why
            if let Some(page) = *page {
                let whole = why == PageEnd::Whole;
                let (copied, copy) = copy_image(&page, None);
                let mut note = Note { copy, ..Default::default() };
                note.title = l(if !copied { S::ClipboardBusy } else if whole { S::PageCopied } else { S::PartCopied }).to_string();
                note.text = if !copied {
                    l(S::ClipboardNote).to_string()
                } else {
                    match why {
                        PageEnd::MouseMoved => l(S::MouseMoved).to_string(),
                        PageEnd::PageChanged => l(S::PageChanged).to_string(),
                        PageEnd::TooLong => l(S::PageTooLong).to_string(),
                        _ => dimensions(&page),
                    }
                };
                note.image = Some(page);
                show_toast(note); // even when it could not be copied, it can still be saved from here
            } else if why == PageEnd::MouseMoved {
                show_toast_of(ToastKind::Problem, l(S::LongPage), l(S::MouseMoved));
            } else if why != PageEnd::Stopped {
                show_toast_of(ToastKind::Problem, l(S::ScrollNothing), l(S::ScrollNothingNote));
            }
            timer(hwnd, 2, 5000);
        }
        WM_COPYDATA => {
            update_arrived(unsafe { &*(lp.0 as *const COPYDATASTRUCT) });
            return LRESULT(1);
        }
        WM_QUERYENDSESSION => return LRESULT(1),
        // unlocked (8), signed in (5), back at this screen (1, 3); awake again (7, 18)
        WM_WTSSESSION_CHANGE if matches!(w.0, 1 | 3 | 5 | 8) => keys_anew(),
        WM_POWERBROADCAST if matches!(w.0, 7 | 18) => {
            keys_anew();
            return LRESULT(1);
        }
        WM_DESTROY => {
            tray(NIM_DELETE);
            let recorder = recorder_window();
            if !recorder.is_invalid() {
                post(recorder, WM_SNIPT, 0, 0); // it saves, then closes
            }
            suspend_hotkeys();
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, w, lp) },
    }
    LRESULT(0)
}

fn parse_command(word: &str) -> Command {
    match word.to_ascii_lowercase().as_str() {
        "area" => Command::Area,
        "screen" => Command::FullScreen,
        "longpage" | "page" => Command::LongPage,
        "text" => Command::CopyText,
        "colour" | "color" => Command::PickColour,
        "again" => Command::SameArea,
        "folder" => Command::Folder,
        "video" => Command::Video,
        "recent" | "history" => Command::History,
        "quit" => Command::Quit,
        "restart" => Command::Restart,
        "tray" | "restarted" | "--signin" => Command::None,
        _ => Command::Widget,
    }
}

/// The sign-in is so early that Windows may not have its desktop yet. Until its taskbar shows there is nowhere to put
/// a sign or a bar, so this waits for it, and never longer than a slow PC needs.
fn await_desktop() {
    let since = std::time::Instant::now();
    loop {
        let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) };
        let waited = since.elapsed().as_secs();
        // There but not to be seen: something else has put it away, and that is no reason to wait on.
        if taskbar.is_ok_and(|t| unsafe { IsWindowVisible(t) }.as_bool() || waited >= 3) || waited >= 30 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Everything Snipt does starts here. args: what followed the program's name.
pub fn app_main(args: &[String]) -> i32 {
    let number = |i: usize| args[i].trim().parse::<i32>().unwrap_or(0);
    if args.len() == 5 && args[0] == "record" {
        return crate::recordbar::record_main(rect(number(1), number(2), number(3), number(4)));
    }
    if args.len() == 4 && args[0] == "gif" {
        return crate::gif::gif_main(&args[1], Size { w: number(2), h: number(3) });
    }
    if args.len() == 2 && args[0] == "update" {
        return update::update_main(HWND(args[1].trim().parse::<usize>().unwrap_or(0) as _));
    }
    // The task at the sign-in, long before Windows gets to what stands under "Run".
    let early = args.first().is_some_and(|a| a == "--signin");
    if early && !crate::settings::wanted_at_sign_in() {
        return 0;
    }
    let replace = args.first().is_some_and(|a| a == "replace");
    let command = if replace {
        if args.get(1).is_some_and(|a| a == "off") { Command::ReplaceOff } else { Command::ReplaceOn }
    } else {
        parse_command(args.first().map_or("", |a| a.as_str()))
    };
    let restarted = args.first().is_some_and(|a| a == "restarted");
    unsafe {
        let only = CreateMutexW(None, true, w!("Snipt.OneInstance"));
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        if taken && restarted {
            if let Ok(only) = only {
                WaitForSingleObject(only, 10000); // the old version is on its way out
            }
        } else if taken {
            // hand the request to the copy that is already running
            for _ in 0..20 {
                if let Ok(running) = FindWindowW(w!("SniptMain"), None) {
                    let mut process = 0u32;
                    GetWindowThreadProcessId(running, Some(&mut process));
                    _ = AllowSetForegroundWindow(process);
                    post(running, WM_SNIPT, command as usize, 0);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            return 0;
        }
        if command == Command::Quit || command == Command::Restart {
            return 0; // nothing is running to do that to
        }
        if replace {
            // Nothing is running: the choice is written down for the next start, and no window is shown.
            let s = settings();
            s.load();
            s.replace_snipping_tool = command == Command::ReplaceOn;
            s.save();
            return 0;
        }
        _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        settings().load();
        if settings().ran != update::version() {
            // Windows remembers the pictures of programs: once per version it is told to look again
            settings().ran = update::version();
            settings().save();
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let class = WNDCLASSW { lpfnWndProc: Some(main_proc), hInstance: instance(), lpszClassName: w!("SniptMain"), ..Default::default() };
        RegisterClassW(&class);
        let Ok(main) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("SniptMain"), w!("Snipt"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance()), None) else { return 1 };
        set_main_window(main);
        if early {
            await_desktop();
        }
        tray(NIM_ADD);
        WTSRegisterSessionNotification(main, 0); // this person's session only
        apply_hotkeys();
        prepare_shortcuts();
        update::sweep_old_versions();
        sweep_copies();
        let u = UPDATES.get();
        u.started = ticks();
        if update::installed() {
            u.own_file = update::file_mark(&exe_path());
            update::test_versions_changed();
        }
        if restarted {
            show_toast_of(ToastKind::Done, &fill(S::Updated, &update::version()), "");
        }
        SetCoalescableTimer(Some(main), 3, 60000, None, 10000);
        if command != Command::None {
            post(main, WM_SNIPT, command as usize, 0);
        } else {
            timer(main, 2, 3000);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            sweep_retired();
        }
    }
    0
}

/// The theme or the glass was switched in the menu: what is on screen now is drawn again in the new look.
pub fn look_changed() {
    if let Some(overlay) = capture().overlay.as_mut().filter(|o| !o.hwnd.is_invalid()) {
        overlay.look_changed();
    }
    // a note or the list of recent snips that is up takes the new look too
    if let Some(t) = crate::popups::toast().filter(|t| !t.hwnd.is_invalid()) {
        t.glass = None;
        round_window(t.hwnd, true);
        t.render();
        dirty(t.hwnd, None);
    }
    if let Some(h) = crate::history::history().filter(|h| !h.hwnd.is_invalid()) {
        h.glass = None;
        round_window(h.hwnd, true);
        h.render();
        dirty(h.hwnd, None);
    }
}
