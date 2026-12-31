//! One language for all programs of the kit: the same file in Snipt, Typt, Kept and Dockt. Change it in one place only
//! and copy it, as with `kit.rs`.
//!
//! The language someone chooses in one program is taken over by the other three. It stands in `language.txt` beside the
//! file with the shared style, so programs from before this read nothing new. As long as nobody has chosen one since
//! then there is no such file, and every program keeps the language it had.
//!
//! What a program does: it keeps `seen` (a number, 0 at first) in its settings. When it starts, and whenever it looks
//! whether the shared style changed, it asks `news(&mut seen)`. When someone chooses a language in it, it calls
//! `chose`, and saves `seen` both times.
use std::path::PathBuf;

/// The language as it is written: "en", "ar", or nothing for the one Windows speaks.
pub const ALL: [&str; 3] = ["", "en", "ar"];

pub fn file() -> Option<PathBuf> {
    Some(crate::kit::folder()?.join("language.txt"))
}

/// What stands in the file: the language, and a number that is a higher one after every choice.
pub fn read() -> Option<(&'static str, u64)> {
    let text = std::fs::read_to_string(file()?).ok()?;
    let of = |key: &str| text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim());
    let (language, stamp) = (of("language")?, of("stamp")?.parse().ok()?);
    Some((ALL.into_iter().find(|a| *a == language)?, stamp))
}

/// The language someone has chosen in another program since this one looked last. Nothing: all stays as it is.
pub fn news(seen: &mut u64) -> Option<&'static str> {
    let (language, stamp) = read()?;
    if stamp == *seen {
        return None;
    }
    *seen = stamp;
    Some(language)
}

/// A language was chosen in the program `by`: the others take it over. False: it could not be written down.
pub fn chose(language: &str, by: &str, seen: &mut u64) -> bool {
    let Some(file) = file() else { return false };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let stamp = now.max(read().map_or(0, |r| r.1) + 1).max(*seen + 1);
    if let Some(folder) = file.parent() {
        _ = std::fs::create_dir_all(folder);
    }
    // written beside and then put in place, so that nobody reads half a file
    let beside = file.with_extension(format!("{}.tmp", std::process::id()));
    let done = std::fs::write(&beside, format!("language={language}\r\nstamp={stamp}\r\nby={by}\r\n")).is_ok() && std::fs::rename(&beside, &file).is_ok();
    if done {
        *seen = stamp;
    } else {
        _ = std::fs::remove_file(&beside);
    }
    done
}

/// The name of one of the eight styles as Arabic pages show it. Every other name stays as it is.
pub fn arabic(style: &str) -> &str {
    match style {
        "Mac" => "ماك",
        "Liquid Glass" => "زجاج سائل",
        "Aero" => "إيرو",
        "Clear" => "شفاف",
        "Linux" => "لينكس",
        "Kashkool" => "كشكول",
        "Frosted" => "مصنفر",
        other => other,
    }
}
