//! The Start menu, search, quick settings, notifications and Task View. Windows keeps these above every other window, Snipt's
//! too, leaves them out of its list of windows, and lets nothing come to the front while one is open. So a capture takes its
//! picture first and only then puts them away, and finds out from that picture where they were.
use crate::base::*;
use crate::capture::program_of;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::Sleep;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TASK_VIEW: &str = "XamlExplorerHostIslandWindow";

pub fn flyout_in_front() -> Option<HWND> {
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() {
        return None;
    }
    if class_of(front) == TASK_VIEW {
        return Some(front);
    }
    let name = program_of(front);
    ["StartMenuExperienceHost.exe", "SearchHost.exe", "SearchApp.exe", "ShellExperienceHost.exe", "ShellHost.exe"].iter().any(|one| name.eq_ignore_ascii_case(one)).then_some(front)
}

pub fn key_input(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let mut input = INPUT { r#type: INPUT_KEYBOARD, ..Default::default() };
    input.Anonymous.ki = KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() };
    input
}

pub fn put_away(flyout: HWND) {
    unsafe {
        if class_of(flyout) == TASK_VIEW {
            // only listens to Esc, and not while the keys of a shortcut are still held down
            let mut keys = Vec::new();
            for key in [VK_LWIN, VK_RWIN] {
                if key_down(key) {
                    keys.push(key_input(key, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY));
                }
            }
            for key in [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_LMENU] {
                if key_down(key) {
                    keys.push(key_input(key, KEYEVENTF_KEYUP));
                }
            }
            keys.push(key_input(VK_ESCAPE, KEYBD_EVENT_FLAGS(0)));
            keys.push(key_input(VK_ESCAPE, KEYEVENTF_KEYUP));
            SendInput(&keys, size_of::<INPUT>() as i32);
        } else {
            post(flyout, WM_CLOSE, 0, 0); // it only hides, as when you click next to it
        }
        for _ in 0..100 {
            if GetForegroundWindow() != flyout {
                break;
            }
            Sleep(5);
        }
    }
}

/// The window is larger than what can be seen of it: there is room for a shadow all around, and sometimes a lot more. What can be
/// seen is in the middle, has a thin line around it, and can be in several pieces, like the notifications above the calendar.
/// Answers in the picture's own coordinates.
pub fn flyout_panels(shot: &Image, window: Rect, scale: f32) -> Vec<Rect> {
    let all = bx(0, 0, shot.w, shot.h);
    let seen = window.clip(&all);
    let line = 1.max(scale.ceil() as i32); // how thick that line can be
    let corner = (10.0 * scale) as i32; // and how far the round corners reach
    if seen.w() < 8 * corner || seen.h() < 4 * corner {
        return Vec::new();
    }
    let differ = |a: Argb, b: Argb| [0, 8, 16].iter().any(|&shift| ((a >> shift & 255) as i32 - (b >> shift & 255) as i32).abs() >= 4);
    let upright = |x: i32, y: i32| x > 0 && x < shot.w && differ(shot.at(x - 1, y), shot.at(x, y));

    // Its two sides are equally far in, and nothing else is.
    let mut both = vec![0i32; (window.w() * 9 / 20 + line + 1) as usize];
    for y in seen.top..seen.bottom {
        for (inward, count) in both.iter_mut().enumerate() {
            *count += (upright(window.left + inward as i32, y) && upright(window.right - inward as i32, y)) as i32;
        }
    }
    let (mut inset, mut most) = (0, 0);
    let mut inward = 0;
    while inward + (line as usize) < both.len() {
        let sum = both[inward] + both[inward + 1..inward + 1 + line as usize].iter().max().copied().unwrap_or(0);
        if sum > most {
            most = sum;
            inset = inward as i32;
        }
        inward += 1;
    }
    let (left, right) = (window.left + inset, window.right - inset);
    if left < 0 || right > shot.w || right - left < 8 * corner {
        return Vec::new();
    }

    // are both sides there, all the way?
    let sided = |from: i32, to: i32| {
        let mut good = 0;
        for y in from..to {
            let (mut l, mut r) = (false, false);
            for i in 0..=line {
                l |= upright(left + i, y);
                r |= upright(right - i, y);
            }
            good += (l && r) as i32;
        }
        to > from && good * 20 >= (to - from) * 19
    };

    struct Level {
        from: i32,
        to: i32,
        best: f64,
        count: i32,
    } // the line along a top or a bottom has two edges of its own
    let mut levels: Vec<Level> = Vec::new();
    for y in seen.top.max(1)..=seen.bottom.min(shot.h - 1) {
        let differs = (left + corner..right - corner).filter(|&x| differ(shot.at(x, y - 1), shot.at(x, y))).count();
        let part = differs as f64 / (right - left - 2 * corner) as f64;
        if part < 0.93 {
            continue;
        }
        match levels.last_mut() {
            Some(l) if y - l.to <= line => {
                l.to = y;
                l.best = l.best.max(part);
                l.count += 1;
            }
            _ => levels.push(Level { from: y, to: y, best: part, count: 1 }),
        }
    }
    levels.retain(|l| l.count >= 2 && l.best >= 0.97);

    let mut panels: Vec<Rect> = Vec::new();
    for pair in levels.windows(2) {
        let (above, below) = (&pair[0], &pair[1]);
        let tall = below.from - above.to > 3 * corner;
        if !(if tall { sided(above.to + corner, below.from - corner) } else { sided(above.to, below.from) }) {
            continue;
        }
        match panels.last_mut() {
            Some(last) if last.bottom == above.to => last.bottom = below.to, // that was a line across it
            _ => panels.push(rect(left, above.from, right, below.to)),
        }
    }
    panels
}
