//! The installer and the uninstaller of one program, in one small file that is the same for all our programs.
//!
//!   Name-Setup.exe             shows a window with one button and installs
//!   Name-Setup.exe /quiet      installs without a window. /nostart: does not open the program afterwards
//!                              /default or /nodefault: the program stands in for its part of Windows, or does
//!                              not. Without either, that is left as it is
//!   Uninstall.exe              asks, then removes. /quiet: without asking. /all: the settings go too
//!
//!   Uninstall.exe /update     looks for a newer version and installs it. A task of Windows comes round for that every five minutes
//!
//! The program goes where programs go: its files in Program Files, a shortcut in the Start menu, a line in
//! Settings > Apps. Windows asks for an administrator once, at installing. After that a task keeps the program up to
//! date without asking, see update.rs. Removal takes all of that back and leaves the settings, unless asked otherwise.
//! What differs between programs is in app.txt.
#![windows_subsystem = "windows"]

mod steps;
mod update;
mod window;

/// One line of app.txt, or nothing.
pub fn about(name: &str) -> &'static str {
    let start = format!("{name} = ");
    include_str!("../app.txt").lines().find_map(|l| l.strip_prefix(start.as_str())).unwrap_or("").trim()
}

pub fn name() -> &'static str {
    about("name")
}

pub const VERSION: &str = env!("SETUP_VERSION");

/// Arabic when Windows is in Arabic. SETUP_LANGUAGE=ar or en says otherwise, for the tests.
pub fn arabic() -> bool {
    std::env::var("SETUP_LANGUAGE").map_or(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 1, |l| l == "ar")
}

pub fn said(english: &'static str, arabic: &'static str) -> &'static str {
    if self::arabic() { arabic } else { english }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).map(|a| a.to_lowercase().replace('-', "/")).collect();
    let has = |a: &str| arguments.iter().any(|b| b == a);
    if has("/update") {
        std::process::exit(update::run());
    }
    let files = steps::payload();
    let own = std::env::current_exe().unwrap_or_default();
    let removing = files.is_empty() && (has("/remove") || own.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("uninstall")));
    if has("/quiet") {
        let done = match (removing, has("/machine")) {
            (_, true) if !steps::elevated() => Err("needs an administrator".into()),
            (true, true) => steps::machine_remove(),
            (true, false) => steps::remove(has("/all")),
            (false, _) if files.is_empty() => Err("nothing to install".into()),
            (false, true) => steps::machine_install(&files, has("/keep")),
            (false, false) => steps::install(&files, None).map(|_| {
                if has("/default") || has("/nodefault") {
                    steps::stand_in(has("/default"));
                }
                if !has("/nostart") {
                    steps::open_program(false)
                }
            }),
        };
        std::process::exit(if done.is_ok() { 0 } else { 1 });
    }
    window::run(if removing { window::Job::Remove } else { window::Job::Install(files) });
}
