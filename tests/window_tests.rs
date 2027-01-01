//! Opens and closes the real windows, on a desktop of their own that nobody sees.
use crate::*;
use snipt::app::*;
use snipt::popups::{Toast, toast_is_open};
use snipt::update::UpdateResult;
use snipt::widget::{Widget, close_widget, widget_is_open, widget_rect};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetActiveWindow, SetKeyboardState, VK_TAB};
use windows::Win32::UI::Accessibility::*;
use windows::core::{PCWSTR, w};

fn send(to: HWND, message: u32, w: usize, l: isize) {
    unsafe { SendMessageW(to, message, Some(WPARAM(w)), Some(LPARAM(l))) };
}

fn spot(x: i32, y: i32) -> isize {
    ((y as u16 as u32) << 16 | x as u16 as u32) as isize
}

/// These windows ask which keys are held, and would see the ones whoever uses this PC is pressing right now.
fn letting_go() {
    let mut keys = [0u8; 256];
    if std::env::var_os("SNIPT_HOLD_CTRL").is_some() {
        keys[0x11] = 0x80;
    }
    unsafe { _ = SetKeyboardState(&keys) };
}

fn mouse(to: HWND, message: u32, x: i32, y: i32) {
    letting_go();
    send(to, message, if message == WM_LBUTTONUP { 0 } else { 1 }, spot(x, y));
}

fn click(to: HWND, x: i32, y: i32) {
    mouse(to, WM_MOUSEMOVE, x, y);
    mouse(to, WM_LBUTTONDOWN, x, y);
    mouse(to, WM_LBUTTONUP, x, y);
}

/// The names of a window's parts as another program is told them, and whether the keyboard is on each. `press`: one of them is pressed.
fn heard(window: HWND, press: Option<&'static str>) -> Vec<(String, bool)> {
    let window = window.0 as isize;
    let asking = std::thread::spawn(move || -> windows::core::Result<Vec<(String, bool)>> {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let windows: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let all = windows.ElementFromHandle(HWND(window as *mut _))?.FindAll(TreeScope_Children, &windows.CreateTrueCondition()?)?;
            let mut names = Vec::new();
            for i in 0..all.Length()? {
                let one = all.GetElement(i)?;
                let name = String::from_utf16_lossy(&one.CurrentName()?);
                if press == Some(name.as_str()) {
                    match one.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
                        Ok(switch) => switch.Toggle()?,
                        // one of several choices is taken, anything else is pressed
                        Err(_) => match one.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
                            Ok(choice) => choice.Select()?,
                            Err(_) => one.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke()?,
                        },
                    }
                }
                names.push((name, one.CurrentHasKeyboardFocus()?.as_bool()));
            }
            Ok(names)
        }
    });
    check!(until(|| asking.is_finished()));
    match asking.join() {
        Ok(Ok(names)) => names,
        other => {
            println!("  nobody answered: {other:?}");
            Vec::new()
        }
    }
}

fn menu() -> HWND {
    unsafe { FindWindowW(w!("SniptWindow"), w!("Snipt")).unwrap_or_default() }
}

fn capture_screen() -> HWND {
    unsafe { FindWindowW(w!("SniptWindow"), w!("Snipt capture")).unwrap_or_default() }
}

/// The menu must lie on top of the dimmed screen, not just count as visible behind it
fn on_top() -> bool {
    unsafe {
        let mut h = GetWindow(capture_screen(), GW_HWNDPREV).unwrap_or_default();
        while !h.is_invalid() {
            if h == menu() && IsWindowVisible(h).as_bool() {
                return true;
            }
            h = GetWindow(h, GW_HWNDPREV).unwrap_or_default();
        }
        false
    }
}

fn bottom_right(r: Rect) -> bool {
    let screen = screen_at(&screens(), point((r.left + r.right) / 2, (r.top + r.bottom) / 2)); // it opens on whichever screen the pointer is on
    r.right == screen.work.right - (16.0 * screen.scale) as i32 && r.bottom == screen.work.bottom - (16.0 * screen.scale) as i32
}

pub fn swap_test() {
    let before = snipt::main_window();
    unsafe {
        let name = wide(&format!("snipt-tests-{}", std::process::id()));
        let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), 0x10000000, None);
        if !desk.as_ref().is_ok_and(|d| SetThreadDesktop(*d).is_ok()) {
            println!("  window test skipped: no private desktop");
            return;
        }
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let class = WNDCLASSW { lpfnWndProc: Some(main_proc), lpszClassName: w!("SniptTestMain"), ..Default::default() };
        RegisterClassW(&class);
        snipt::set_main_window(CreateWindowExW(WINDOW_EX_STYLE(0), class.lpszClassName, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap_or_default());
    }
    let main = snipt::main_window();
    PRETEND_SCREEN.store(true, Relaxed);
    NEVER_SAVE.store(true, Relaxed);
    settings().copy_right_away = false;
    let mut screen = screens()[0];
    // Measured in the menu's own points, because it shrinks on a small screen
    let pt = |v: f32, screen: &Screen| {
        let m = if menu().is_invalid() { Rect::default() } else { window_rect(menu()) };
        (v * if m.w() > 0 { m.w() as f32 / 360.0 } else { screen.scale }) as i32
    };
    check!(widget_rect().empty()); // hidden until it is needed
    run(Command::Widget, 0); // from the tray, the Start menu or Ctrl+PrtSc: on its own
    check!(widget_is_open() && !overlay_is_open());
    click(menu(), pt(60.0, &screen), pt(52.0 + 25.0, &screen)); // its Area tile starts a capture, and the menu comes along
    check!(until(|| overlay_is_open() && widget_is_open() && !capture_screen().is_invalid()));
    cancel_capture();
    check!(!overlay_is_open() && !widget_is_open());
    settle(50);
    run(Command::Widget, 0);
    send(menu(), WM_KEYDOWN, '5' as usize, 0); // the same by keyboard
    check!(until(|| overlay_is_open() && widget_is_open()));
    cancel_capture();
    settle(50);
    run(Command::Widget, 0);
    check!(widget_is_open());
    // A screen reader hears what is in the menu, which part the keyboard is on, and can press it
    let first = heard(menu(), None);
    println!("  the menu says: {first:?}");
    check!(first.len() >= 17 && first.iter().all(|p| !p.0.is_empty()));
    let settings_are = |all: &[(String, bool)]| all.iter().any(|p| p.0 == "Settings");
    check!(settings_are(&first) && !first.iter().any(|p| p.1));
    letting_go();
    send(menu(), WM_KEYDOWN, VK_TAB.0 as usize, 0);
    let second = heard(menu(), None);
    check!(second.iter().filter(|p| p.1).map(|p| p.0.as_str()).collect::<Vec<_>>() == ["Area"]);
    heard(menu(), Some("Settings"));
    settle(600);
    let open = heard(menu(), None);
    println!("  the settings say: {open:?}");
    check!(open.len() > first.len() + 15 && open.iter().all(|p| !p.0.is_empty()));
    let place = |name: &str| open.iter().position(|p| p.0 == name);
    check!(place("Dark") < place("Close") && place("Close") < place("Area") && place("Settings backup: Save") < place("Settings backup: Reset"));
    heard(menu(), Some("Settings"));
    settle(600);
    check!(heard(menu(), None).len() == first.len());
    run(Command::Widget, 0);
    check!(!widget_is_open());

    // Win+Shift+S: the screen dims and the menu is there, bottom right
    run(Command::Area, 0);
    let mut capture = capture_screen();
    check!(overlay_is_open() && widget_is_open() && !capture.is_invalid());
    let r = widget_rect();
    screen = screen_at(&screens(), point((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    check!(bottom_right(r));
    check!(on_top());

    // It leaves as soon as a selection starts, and comes back if that is given up
    mouse(capture, WM_LBUTTONDOWN, 100, 100);
    check!(!widget_rect().empty());
    mouse(capture, WM_MOUSEMOVE, 160, 150);
    check!(widget_rect().empty() && widget_is_open());
    mouse(capture, WM_LBUTTONUP, 400, 300);
    check!(overlay_is_open() && widget_rect().empty()); // the tools are showing now
    unsafe { _ = SetWindowPos(capture, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }; // as a click on it does
    check!(!on_top());
    send(capture, WM_RBUTTONUP, 0, spot(10, 10));
    check!(overlay_is_open() && on_top());

    // Moving it: the capture stays, the keyboard goes back to it, and the menu remembers its new place
    unsafe { _ = SetActiveWindow(menu()) };
    check!(overlay_is_open()); // going from one of Snipt's windows to the other is not leaving
    let (x, y) = (screen.work.left + pt(50.0, &screen), screen.work.top + pt(60.0, &screen));
    unsafe { _ = SetWindowPos(menu(), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    send(menu(), WM_EXITSIZEMOVE, 0, 0);
    let r = widget_rect();
    check!(overlay_is_open() && on_top() && r.left == x && r.top == y);
    let gear = |screen: &Screen| click(menu(), pt(331.0 - 38.0, screen), pt(26.0, screen));
    gear(&screen); // unfolding the settings does not send it back
    let r = widget_rect();
    check!(r.left == x && r.top == y.min(screen.work.bottom - r.h()) && r.h() > pt(600.0, &screen)); // only up, and only to fit
    gear(&screen);
    cancel_capture();
    settle(50);
    run(Command::Area, 0); // but the next time it is in the bottom right again
    capture = capture_screen();
    let r = widget_rect();
    screen = screen_at(&screens(), point((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    check!(bottom_right(r));

    // Setting a shortcut from here: it listens, then everything is as it was
    gear(&screen); // unfold the settings
    let r = widget_rect();
    check!(r.h() > pt(600.0, &screen) && overlay_is_open());
    let row = r.h() - pt(42.0, &screen) - pt(494.0, &screen) - pt(22.0, &screen); // Menu shortcut, counted up from the bottom
    click(menu(), pt(300.0, &screen), row);
    send(menu(), WM_KEYDOWN, 0x1B, 0); // never mind
    check!(overlay_is_open() && widget_is_open() && on_top());
    gear(&screen);

    // Its tiles change what this capture does, without starting over
    click(menu(), pt(60.0, &screen), pt(52.0 + 75.0, &screen)); // Copy text
    check!(overlay_is_open() && widget_is_open() && unsafe { GetForegroundWindow() } != menu());
    click(menu(), pt(180.0, &screen), pt(52.0 + 75.0, &screen)); // Pick colour
    check!(overlay_is_open() && widget_is_open());
    click(menu(), pt(60.0, &screen), pt(52.0 + 25.0, &screen)); // and back to Area
    click(menu(), pt(180.0, &screen), pt(52.0 + 25.0, &screen)); // Full screen
    check!(overlay_is_open() && widget_rect().empty());
    send(capture, WM_KEYDOWN, 0x1B, 0);
    check!(!overlay_is_open() && !widget_is_open()); // all of it goes together
    settle(50);

    // A bar of another make that puts itself back on top, as a taskbar does: the capture screen steps in front of it
    // again, with the menu still above, so what is on the bar can be selected
    unsafe {
        unsafe extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(window, message, w, l) }
        }
        let class = WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: w!("SniptTestBar"), ..Default::default() };
        RegisterClassW(&class);
        let bar = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.lpszClassName, w!("a bar"), WS_POPUP, 0, 0, 600, 40, None, None, None, None).unwrap_or_default();
        _ = ShowWindow(bar, SW_SHOWNOACTIVATE);
        settle(50);
        run(Command::Area, 0);
        capture = capture_screen();
        let in_front_of_capture = |window: HWND| {
            let mut next = GetWindow(capture, GW_HWNDPREV);
            while let Ok(above) = next {
                if above == window {
                    return true;
                }
                next = GetWindow(above, GW_HWNDPREV);
            }
            false
        };
        check!(overlay_is_open() && !in_front_of_capture(bar));
        _ = SetWindowPos(bar, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        check!(in_front_of_capture(bar));
        check!(until(|| !in_front_of_capture(bar)));
        check!(overlay_is_open() && widget_is_open() && on_top());
        cancel_capture();
        settle(50);
        _ = DestroyWindow(bar);
    }

    // Copying at once is what people get. A tap of Ctrl on the way brings the tools, a key that merely repeats does not
    settings().copy_right_away = true;
    for way in 0..3 {
        run(Command::Area, 0);
        capture = capture_screen();
        mouse(capture, WM_LBUTTONDOWN, 100, 100);
        mouse(capture, WM_MOUSEMOVE, 160, 150);
        if way != 0 {
            send(capture, WM_KEYDOWN, 0x11, if way == 1 { 1 } else { 1 | 1 << 30 });
            send(capture, WM_KEYUP, 0x11, 1 | 3 << 30);
        }
        mouse(capture, WM_LBUTTONUP, 400, 300);
        check!(overlay_is_open() == (way == 1));
        cancel_capture();
        settle(50);
    }
    settings().copy_right_away = false;

    // Closing just the menu leaves the capture screen alone, and the shortcut a second time puts everything away
    run(Command::Video, 0);
    check!(overlay_is_open() && widget_is_open());
    click(menu(), pt(360.0 - 29.0, &screen), pt(26.0, &screen));
    check!(overlay_is_open() && !widget_is_open());
    run(Command::Area, 0);
    check!(!overlay_is_open() && !widget_is_open());
    settle(50);

    // Esc closes it although another program has the keyboard: first the label being typed, then all of it
    run(Command::Area, 0);
    capture = capture_screen();
    mouse(capture, WM_LBUTTONDOWN, 100, 100);
    mouse(capture, WM_MOUSEMOVE, 400, 300);
    mouse(capture, WM_LBUTTONUP, 400, 300);
    // a screen reader hears the tools, each by a name of its own, and can take one
    let tools = heard(capture, Some("Arrow, A"));
    println!("  the tools say: {tools:?}");
    let named: std::collections::HashSet<&str> = tools.iter().map(|p| p.0.as_str()).collect();
    check!(tools.len() >= 20 && named.len() == tools.len() && named.contains("Copy, Enter") && named.contains("Undo, Ctrl+Z"));
    settle(100);
    check!(heard(capture, None).iter().any(|p| p.0 == "Colour, 2")); // the arrow comes with its colours
    send(capture, WM_KEYDOWN, 'T' as usize, 0);
    click(capture, 200, 200);
    send(capture, WM_CHAR, 'a' as usize, 0);
    const ESCAPE: usize = 5; // KEY_ESCAPE in app.rs
    send(main, WM_HOTKEY, ESCAPE, 0);
    check!(overlay_is_open());
    std::thread::sleep(std::time::Duration::from_millis(750)); // a second one right away is not meant for the capture
    send(main, WM_HOTKEY, ESCAPE, 0);
    check!(!overlay_is_open() && !widget_is_open());
    send(main, WM_HOTKEY, ESCAPE, 0); // one too many does nothing
    check!(!overlay_is_open() && !widget_is_open());
    settle(50);

    // Left and returned to, it has the keyboard again
    run(Command::Area, 0);
    capture = capture_screen();
    unsafe {
        _ = SetActiveWindow(menu());
        check!(GetFocus() == menu());
        _ = SetActiveWindow(capture);
        check!(overlay_is_open() && GetFocus() == capture);
    }
    cancel_capture();
    settle(50);

    // A delay chosen on the capture screen: step aside, count down, come back
    run(Command::Area, 0);
    let seconds3 = (360 - 14 - 20 - 38) as f32;
    click(menu(), pt(seconds3, &screen), pt(52.0 + 100.0 + 50.0 + 40.0 + 24.0, &screen));
    check!(!overlay_is_open() && !widget_is_open() && toast_is_open());
    let counting = ticks();
    check!(until(|| overlay_is_open() && widget_is_open()));
    check!(ticks() - counting > 2500); // and not before its time
    cancel_capture();
    check!(!overlay_is_open() && !widget_is_open());
    settle(50);
    close_widget();

    // A pin opened at the edge comes wholly onto the screen, and the small turns of a touchpad zoom it
    snipt::popups::pin_near(ImageRef::new(Image::filled(200, 100, 0xFF2266AA)), point(screen.bounds.right - 20, screen.bounds.top - 50));
    let pin = snipt::popups::pins().last().map(|p| p.hwnd).unwrap_or_default();
    let place = window_rect(pin);
    println!("  the pin lies at {place:?}");
    check!(place.w() == 202 && place.right <= screen.bounds.right && place.top >= screen.bounds.top);
    letting_go();
    for _ in 0..2 {
        send(pin, WM_MOUSEWHEEL, 40 << 16, spot(place.left + 10, place.top + 10));
    }
    check!(window_rect(pin).w() == 202); // not yet a whole turn
    send(pin, WM_MOUSEWHEEL, 40 << 16, spot(place.left + 10, place.top + 10));
    check!(until(|| window_rect(pin).w() == 222));
    send(pin, WM_CLOSE, 0, 0);
    settle(50);

    // An update that has arrived: the menu says so and offers to restart, in both languages
    check!(!update_is_ready() && update_note() == format!("Version {}", snipt::update::version()));
    // while the installer's task fetches it, the line in the settings says so and takes no second press
    let coming = wide("1.24.9");
    let news = COPYDATASTRUCT { dwData: UpdateResult::Coming as usize, cbData: (coming.len() * 2) as u32, lpData: coming.as_ptr() as *mut _ };
    send(main, WM_COPYDATA, 0, &news as *const _ as isize);
    check!(snipt::app::update_is_coming() && update_note() == "Downloading version 1.24.9");
    for arabic in [false, true] {
        settings().arabic = arabic;
        let mut looking = Widget::new(screen);
        looking.open = true;
        looking.render();
        check!(looking.zones.iter().all(|z| z.1 != snipt::widget::CHECK_UPDATE));
        shot(&looking.back, if arabic { "widget-9-looking-arabic" } else { "widget-8-looking" });
    }
    settings().arabic = false;
    let arrived = wide("1.24.10");
    let news = COPYDATASTRUCT { dwData: UpdateResult::Ready as usize, cbData: (arrived.len() * 2) as u32, lpData: arrived.as_ptr() as *mut _ };
    send(main, WM_COPYDATA, 0, &news as *const _ as isize);
    check!(update_is_ready() && update_note() == "Version 1.24.10 is ready" && toast_is_open());
    for arabic in [false, true] {
        settings().arabic = arabic;
        let mut ready = Widget::new(screen);
        ready.open = true;
        ready.render();
        shot(&ready.back, if arabic { "widget-7-update-arabic" } else { "widget-6-update" });
        let mut note = Toast::default();
        note.scale = 1.0;
        note.note.title = fill(S::IsReady, "1.24.10");
        note.note.text = l(S::IsReadyNote).to_string();
        note.note.restart = true;
        note.render();
        shot(&note.back, if arabic { "toast-8-update-arabic" } else { "toast-7-update" });
    }
    settings().arabic = false;
    settle(50);
    stop_timer(main, 2);
    snipt::popups::close_toast();
    PRETEND_SCREEN.store(false, Relaxed);
    NEVER_SAVE.store(false, Relaxed);
    snipt::set_main_window(before);
}
