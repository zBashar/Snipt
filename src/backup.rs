//! The settings kept in a file of their own in Documents, brought back from there, or as they were in the beginning.
use crate::base::*;
use crate::settings::{NEVER_SAVE, ini_file, known_folder, settings};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use windows::Win32::System::WindowsProgramming::WritePrivateProfileStringW;
use windows::Win32::UI::Shell::{FOLDERID_Documents, FOLDERID_Downloads};
use windows::core::PCWSTR;

const NAME: &str = "Snipt backup ";

/// What belongs to this PC and this copy of Snipt, and does not travel with the settings.
const OWN: [&str; 6] = ["exe", "ran", "lastCheck", "historyFrom", "tips", "languageSeen"];
/// What a reset leaves alone: the language, and which versions are offered.
const STAYS: [&str; 2] = ["arabic", "testVersions"];

/// The lines of an ini file, whichever way it was written; none when it is not one of Snipt's.
fn lines_of(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if !lines.next()?.trim_start_matches('\u{FEFF}').eq_ignore_ascii_case("[snipt]") {
        return None;
    }
    Some(lines.take_while(|l| !l.starts_with('[')).filter_map(|l| l.split_once('=')).map(|(name, value)| (name.trim().to_string(), value.trim().to_string())).collect())
}

/// The new file: `lines`, and of the settings that are here now those named in `stays`.
fn mixed(lines: &[(String, String)], now: &[(String, String)], stays: &[&str]) -> String {
    let named = |name: &str| stays.iter().any(|s| s.eq_ignore_ascii_case(name));
    let mut out = String::from("[snipt]\r\n");
    for (name, value) in lines.iter().filter(|l| !named(&l.0)).chain(now.iter().filter(|l| named(&l.0))) {
        out += &format!("{name}={value}\r\n");
    }
    out
}

fn now() -> Vec<(String, String)> {
    settings().save();
    // Windows keeps the file in its memory for a while
    unsafe { _ = WritePrivateProfileStringW(PCWSTR::null(), PCWSTR::null(), PCWSTR::null(), PCWSTR(wide(&ini_file()).as_ptr())) };
    std::fs::read(ini_file()).ok().and_then(|b| lines_of(&b)).unwrap_or_default()
}

fn write(path: &Path, text: &str) -> bool {
    let bytes: Vec<u8> = std::iter::once(0xFEFF).chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    std::fs::write(path, bytes).is_ok()
}

/// Puts these lines in place of the settings. From then on this Snipt writes nothing more: the next one reads them.
fn replace(text: &str) -> bool {
    if !write(Path::new(&ini_file()), text) {
        return false;
    }
    unsafe { _ = WritePrivateProfileStringW(PCWSTR::null(), PCWSTR::null(), PCWSTR::null(), PCWSTR(wide(&ini_file()).as_ptr())) };
    NEVER_SAVE.store(true, Ordering::Relaxed);
    true
}

/// Keeps the settings in Documents. True: they are there.
pub fn save() -> bool {
    let Some(folder) = known_folder(&FOLDERID_Documents) else { return false };
    let t = crate::output::local_time();
    let name = format!("{NAME}{:04}-{:02}-{:02} {:02}.{:02}.{:02}.ini", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    let lines = now();
    !lines.is_empty() && write(&Path::new(&folder).join(name), &mixed(&lines, &[], &OWN))
}

/// The newest backup in Documents or Downloads.
pub fn newest() -> Option<PathBuf> {
    [&FOLDERID_Documents, &FOLDERID_Downloads]
        .into_iter()
        .filter_map(known_folder)
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|all| all.flatten())
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(NAME) && n.ends_with(".ini")))
        .max_by_key(|p| p.file_name().map(|n| n.to_owned()))
}

/// Brings a backup back. True: Snipt has to start again.
pub fn bring(from: &Path) -> bool {
    let Some(mut lines) = std::fs::read(from).ok().and_then(|b| lines_of(&b)) else { return false };
    // A folder on a drive this PC does not have would lose every capture.
    lines.retain(|(name, value)| name != "folder" || Path::new(value).ancestors().last().is_some_and(Path::exists));
    replace(&mixed(&lines, &now(), &OWN))
}

/// Everything as it was in the beginning, after a backup. True: Snipt has to start again.
pub fn reset() -> bool {
    let stays: Vec<&str> = OWN.into_iter().chain(STAYS).collect();
    save() && replace(&mixed(&[], &now(), &stays))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_leaves_out_what_belongs_to_this_pc() {
        let line = |a: &str, b: &str| (a.to_string(), b.to_string());
        let file: Vec<u8> = "\u{FEFF}[snipt]\r\njpg=1\r\nexe=C:\\old.exe\r\nfolder=C:\\صور\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let lines = lines_of(&file).unwrap();
        assert_eq!(lines, [line("jpg", "1"), line("exe", "C:\\old.exe"), line("folder", "C:\\صور")]);
        assert_eq!(mixed(&lines, &[line("exe", "C:\\new.exe"), line("jpg", "0")], &OWN), "[snipt]\r\njpg=1\r\nfolder=C:\\صور\r\nexe=C:\\new.exe\r\n");
        assert_eq!(mixed(&[], &lines, &["exe"]), "[snipt]\r\nexe=C:\\old.exe\r\n");
        assert!(lines_of(b"[other]\r\njpg=1").is_none() && lines_of(b"").is_none());
    }
}
