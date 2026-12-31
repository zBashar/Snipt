//! What installing and removing do, without any window.
//!
//! There are two halves. The half for the whole PC needs an administrator: the files in Program Files, the line in
//! Settings > Apps, the shortcut in the Start menu and the task that keeps the program up to date. The half for the
//! person needs none: closing the running program, the value that starts it with Windows, moving over from a copy that
//! lay somewhere else, the settings. The person's half runs as the person; for the other half this same program is
//! started once more with "/machine", and Windows asks for the administrator there.
use crate::{about, name};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const NO_WINDOW: u32 = 0x0800_0000;
type Done = std::result::Result<(), String>;

fn listed() -> String {
    format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}", name())
}

pub fn task() -> String {
    format!("{} update", name())
}

/// The task that opens the program at the sign-in.
fn early_task() -> String {
    format!("{} start", name())
}

fn length(all: &[u8]) -> Option<usize> {
    all.len().checked_sub(16).filter(|&e| &all[e + 8..] == b"KITSETUP")
}

/// The files that come behind the installer. pack.py says how they lie there. None: this is the uninstaller.
pub fn payload() -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let Some(all) = std::env::current_exe().ok().and_then(|p| std::fs::read(p).ok()) else { return files };
    let Some(end) = length(&all) else { return files };
    let mut at = u64::from_le_bytes(all[end..end + 8].try_into().unwrap()) as usize;
    while at + 10 <= end {
        let n = u16::from_le_bytes(all[at..at + 2].try_into().unwrap()) as usize;
        let Some(file) = all.get(at + 2..at + 2 + n) else { break };
        let Some(size) = all.get(at + 2 + n..at + 10 + n) else { break };
        let size = u64::from_le_bytes(size.try_into().unwrap()) as usize;
        let Some(data) = all.get(at + 10 + n..at + 10 + n + size).filter(|_| at + 10 + n + size <= end) else { break };
        // Only a plain name: nothing may be written outside the program's own folder.
        let file = String::from_utf8_lossy(file).into_owned();
        if !file.is_empty() && !file.contains(['\\', '/', ':']) && file != ".." {
            files.push((file, data.to_vec()));
        }
        at += 10 + n + size;
    }
    files
}

/// The installer without the files behind it. That is the uninstaller, and the updater.
fn alone() -> Option<Vec<u8>> {
    let mut all = std::fs::read(std::env::current_exe().ok()?).ok()?;
    if let Some(end) = length(&all) {
        let stub = u64::from_le_bytes(all[end..end + 8].try_into().unwrap()) as usize;
        all.truncate(stub.min(end));
    }
    Some(all)
}

fn folder(variable: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(variable).unwrap_or_default())
}

/// Where the program lives: Program Files, like any program. SETUP_FOLDER moves it, for the tests.
pub fn home() -> PathBuf {
    let programs = if std::env::var_os("ProgramW6432").is_some() { "ProgramW6432" } else { "ProgramFiles" };
    std::env::var_os("SETUP_FOLDER").map(PathBuf::from).unwrap_or_else(|| folder(programs).join(name()))
}

/// A folder of the program that every person on the PC may write to. The program leaves a file "test-versions" there
/// when the person wants those too.
pub fn shared() -> PathBuf {
    folder("ProgramData").join(name())
}

fn shortcut(variable: &str) -> PathBuf {
    folder(variable).join("Microsoft\\Windows\\Start Menu\\Programs").join(format!("{}.lnk", name()))
}

fn settings() -> Option<PathBuf> {
    let written = about("settings");
    let path = PathBuf::from(written.replace("%LOCALAPPDATA%", &folder("LOCALAPPDATA").to_string_lossy()).replace("%APPDATA%", &folder("APPDATA").to_string_lossy()));
    // Never a folder that could hold anything but this program's own things.
    let inside = path.parent().is_some_and(|p| p == folder("LOCALAPPDATA") || p == folder("APPDATA"));
    (!written.is_empty() && inside && path.file_name().is_some()).then_some(path)
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

pub fn elevated() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

// ---------------------------------------------------------------- the registry

fn h(text: &str) -> HSTRING {
    HSTRING::from(text)
}

fn reg_text(root: HKEY, key: &str, value: &str) -> Option<String> {
    let mut out = [0u16; 1024];
    let mut size = 2048u32;
    let got = unsafe { RegGetValueW(root, &h(key), &h(value), RRF_RT_REG_SZ, None, Some(out.as_mut_ptr() as *mut _), Some(&mut size)) };
    (got == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&out[..out.iter().position(|&c| c == 0).unwrap_or(0)]))
}

fn reg_write(root: HKEY, key: &str, value: &str, text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(root, &h(key), &h(value), REG_SZ.0, Some(units.as_ptr() as *const _), units.len() as u32 * 2) == ERROR_SUCCESS }
}

fn reg_number(root: HKEY, key: &str, value: &str, number: u32) {
    unsafe { _ = RegSetKeyValueW(root, &h(key), &h(value), REG_DWORD.0, Some(&number as *const _ as *const _), 4) }
}

fn reg_remove(root: HKEY, key: &str) {
    unsafe {
        _ = RegDeleteTreeW(root, &h(key));
        _ = RegDeleteKeyW(root, &h(key));
    }
}

/// Whether the program is on this PC already, here or as a copy the person keeps somewhere.
pub fn installed() -> bool {
    home().join(about("exe")).exists() || started_from().is_some_and(|p| p.exists())
}

/// The file that starts with Windows, as the value under "Run" names it.
fn started_from() -> Option<PathBuf> {
    // A program that looks after its own values under "Run" names one of them in app.txt as "found by".
    let named = if about("run").is_empty() { about("found by") } else { about("run") };
    if named.is_empty() {
        return None;
    }
    let value = reg_text(HKEY_CURRENT_USER, RUN, named)?;
    let path = match value.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?.to_string(),
        None => value.split(' ').next()?.to_string(),
    };
    Some(PathBuf::from(path))
}

pub fn starts_with_windows() -> Option<bool> {
    if about("run").is_empty() {
        return None;
    }
    if reg_text(HKEY_CURRENT_USER, RUN, about("run")).is_some() {
        return Some(true);
    }
    home().join(about("exe")).exists().then_some(false)
}

// ---------------------------------------------------------------- the running program

fn image(process: HANDLE) -> Option<PathBuf> {
    let mut path = [0u16; 2048];
    let mut size = path.len() as u32;
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut size) }.ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(&path[..size as usize])))
}

fn windows_of_program() -> Vec<(HWND, u32)> {
    let mut found = Vec::new();
    // app.txt may name several, with commas between them. They are asked to close in that order.
    for class in about("class").split(',').map(str::trim).filter(|c| !c.is_empty()) {
        unsafe {
            let mut last = None;
            while let Ok(window) = FindWindowExW(None, last, &h(class), None) {
                let mut id = 0;
                GetWindowThreadProcessId(window, Some(&mut id));
                found.push((window, id));
                last = Some(window);
            }
        }
    }
    found
}

/// Every running copy of the program: what runs from the program's folder, what has the program's window, and what
/// runs from the same file as one of those or as one of `also` (a program may have a helper). Never this one. What cannot be opened
/// belongs to someone else on the PC.
fn running(also: &[PathBuf]) -> Vec<(HANDLE, PathBuf)> {
    let (home, windows) = (home(), windows_of_program());
    let mut all: Vec<(HANDLE, PathBuf, u32)> = Vec::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Vec::new() };
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut one).is_ok();
        while more {
            if one.th32ProcessID != GetCurrentProcessId() {
                if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, one.th32ProcessID) {
                    match image(process) {
                        Some(path) => all.push((process, path, one.th32ProcessID)),
                        None => _ = CloseHandle(process),
                    }
                }
            }
            more = Process32NextW(list, &mut one).is_ok();
        }
        _ = CloseHandle(list);
    }
    let mut with_window: Vec<PathBuf> = all.iter().filter(|p| windows.iter().any(|w| w.1 == p.2)).map(|p| p.1.clone()).collect();
    with_window.extend(also.iter().cloned());
    let mut found = Vec::new();
    for (process, path, _) in all {
        if path.parent().is_some_and(|p| same(p, &home)) || with_window.iter().any(|w| same(w, &path)) {
            found.push((process, path));
        } else {
            unsafe { _ = CloseHandle(process) }
        }
    }
    found
}

/// Asks the program to close, wherever it runs from, and waits until it has. What does not leave is ended.
/// Says where the copies that ran had their files.
fn close_program() -> Vec<PathBuf> {
    let waiting = running(&[]);
    unsafe {
        for (window, _) in windows_of_program() {
            _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        // Together they get eight seconds: a program may have a helper that ends a moment after it.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
        for (process, _) in &waiting {
            let left = until.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
            if WaitForSingleObject(*process, left) != WAIT_OBJECT_0 {
                _ = TerminateProcess(*process, 1);
                WaitForSingleObject(*process, 3000);
            }
            _ = CloseHandle(*process);
        }
    }
    let known: Vec<PathBuf> = waiting.iter().map(|w| w.1.clone()).collect();
    // A program may start a helper again while it closes. Whatever is there now is ended without being asked.
    for _ in 0..3 {
        let late = running(&known);
        if late.is_empty() {
            break;
        }
        for (process, _) in late {
            unsafe {
                _ = TerminateProcess(process, 1);
                WaitForSingleObject(process, 3000);
                _ = CloseHandle(process);
            }
        }
    }
    known
}

/// Opens the program as the person, never as an administrator: that is why Explorer is asked to do it when this
/// runs with an administrator's rights. SETUP_DIRECT opens it straight, for the tests.
/// `again`: it is opened because it was there before, not because the person pressed the button. Then it gets what
/// app.txt names as "again with", for a program that can start without showing a window.
pub fn open_program(again: bool) {
    let file = home().join(about("exe"));
    let with = if again { about("again with") } else { "" };
    // Explorer takes a file to open and nothing after it, so what comes after the name goes the straight way.
    if elevated() && std::env::var_os("SETUP_DIRECT").is_none() && with.is_empty() {
        _ = std::process::Command::new(folder("SystemRoot").join("explorer.exe")).arg(&file).spawn();
        return;
    }
    let (file, folder, with) = (h(&file.to_string_lossy()), h(&home().to_string_lossy()), h(with));
    unsafe { ShellExecuteW(None, w!("open"), &file, &with, &folder, SW_SHOWNORMAL) };
}

/// Tells the program whether it stands in for the part of Windows it can replace, with the words app.txt gives for
/// yes ("default on") and for no ("default off"). The program does the switching itself, as the person, and is waited
/// for, so that it is done before the program is opened.
pub fn stand_in(yes: bool) {
    let with = about(if yes { "default on" } else { "default off" });
    if with.is_empty() {
        return;
    }
    let mut command = std::process::Command::new(home().join(about("exe")));
    command.args(with.split_whitespace()).current_dir(home()).creation_flags(0x0800_0000);
    let Ok(mut child) = command.spawn() else { return };
    for _ in 0..80 {
        if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// When the releases were last asked, in seconds since 1970, kept with the program's line in Settings > Apps.
pub fn asked(now: Option<u64>) -> u64 {
    match now {
        Some(now) => {
            reg_write(HKEY_LOCAL_MACHINE, &listed(), "Asked", &now.to_string());
            now
        }
        None => reg_text(HKEY_LOCAL_MACHINE, &listed(), "Asked").and_then(|t| t.parse().ok()).unwrap_or(0),
    }
}

/// Starts this same program with an administrator's rights and waits for it. Windows asks the person first.
fn as_administrator(arguments: &str) -> Done {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let (file, arguments) = (h(&own.to_string_lossy()), h(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        // The question of Windows comes through its shell, which wants this on the thread that asks.
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if ShellExecuteExW(&mut info).is_err() || info.hProcess.is_invalid() {
            return Err(crate::said("Windows did not get your yes, so nothing was changed.", "لم يحصل Windows على موافقتك، فلم يتغيّر شيء.").into());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        _ = GetExitCodeProcess(info.hProcess, &mut code);
        _ = CloseHandle(info.hProcess);
        if code == 0 { Ok(()) } else { Err(format!("{} ({code})", crate::said("the part that needs an administrator failed", "فشل الجزء الذي يحتاج إلى المسؤول"))) }
    }
}

// ---------------------------------------------------------------- installing, the half for the whole PC

fn make_shortcut(target: &Path, at: &Path) -> Result<()> {
    unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&h(&target.to_string_lossy()))?;
        link.SetWorkingDirectory(&h(&home().to_string_lossy()))?;
        link.SetDescription(&h(name()))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&h(&at.to_string_lossy()), true)
    }
}

/// Puts `data` at `path`. A file that is in use cannot be written over, but it can step aside under another name.
/// `patient`: the program has just been closed, and Windows may hold its file a moment longer. Then it is tried for a
/// few seconds first, so that no old file is left lying without need.
fn put(path: &Path, data: &[u8], patient: bool) -> std::io::Result<()> {
    for attempt in 0..if patient { 16 } else { 1 } {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if std::fs::write(path, data).is_ok() {
            return Ok(());
        }
    }
    let ticks = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    std::fs::rename(path, format!("{}.old{ticks}", path.to_string_lossy()))?;
    std::fs::write(path, data)
}

/// Files that stepped aside for a newer one. Those still in use stay until the next time. `patient`: the program has
/// just been closed, so they are tried for a few seconds.
pub fn sweep(patient: bool) {
    for attempt in 0..if patient { 16 } else { 1 } {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        let mut left = false;
        for entry in std::fs::read_dir(home()).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().to_lowercase();
            if file.contains(".exe.old") || file.ends_with(".new.exe") {
                left |= std::fs::remove_file(entry.path()).is_err();
            }
        }
        if !left {
            break;
        }
    }
}

/// The task that comes round every five minutes and when someone signs in to look for a newer version. It runs as Windows itself, because
/// only that may write to Program Files without asking. Everyone may start it, nobody but an administrator change it.
fn make_task(remover: &Path) -> bool {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Keeps {name} up to date, from {about}</Description><SecurityDescriptor>D:(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;AU)</SecurityDescriptor></RegistrationInfo>
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled><Delay>PT3M</Delay></LogonTrigger>
    <TimeTrigger><StartBoundary>2026-01-01T00:{minute:02}:00</StartBoundary><Enabled>true</Enabled><Repetition><Interval>PT5M</Interval></Repetition></TimeTrigger>
  </Triggers>
  <Principals><Principal id="Author"><UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable><ExecutionTimeLimit>PT15M</ExecutionTimeLimit><Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{remover}"</Command><Arguments>/update</Arguments></Exec></Actions>
</Task>"#,
        name = name(),
        about = about("about"),
        // It comes round every five minutes; update.rs decides how often it really asks. Not all our programs in the
        // same minute.
        minute = name().bytes().map(|b| b as u32).sum::<u32>() % 60,
        remover = remover.to_string_lossy()
    );
    write_task(&task(), &xml)
}

fn write_task(called: &str, xml: &str) -> bool {
    let file = home().join("task.xml");
    let units: Vec<u8> = std::iter::once(0xfeffu16).chain(xml.encode_utf16()).flat_map(|u| u.to_le_bytes()).collect();
    if std::fs::write(&file, units).is_err() {
        return false;
    }
    let made = std::process::Command::new("schtasks.exe").args(["/create", "/tn", called, "/xml"]).arg(&file).arg("/f").creation_flags(NO_WINDOW).status();
    _ = std::fs::remove_file(file);
    made.is_ok_and(|s| s.success())
}

fn drop_task(called: &str) {
    _ = std::process::Command::new("schtasks.exe").args(["/delete", "/tn", called, "/f"]).creation_flags(NO_WINDOW).status();
}

/// What stands under "Run" Windows opens late: seconds after the desktop, sometimes more than a minute. This task
/// opens the program in the moment someone signs in, as that person and without any rights of its own. "early" in
/// app.txt is what the program is run with then. The program looks whether this person wants it to start with
/// Windows (the value under "Run", which stays the switch, and stays the way in should the task be missing), and
/// leaves at once if not.
fn make_early_task(program: &Path) -> bool {
    write_task(
        &early_task(),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Opens {name} at the sign-in, for those who let it start with Windows</Description><SecurityDescriptor>D:(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;AU)</SecurityDescriptor></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><GroupId>S-1-5-32-545</GroupId><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority><Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{program}"</Command><Arguments>{early}</Arguments></Exec></Actions>
</Task>"#,
            name = name(),
            program = program.to_string_lossy(),
            early = about("early"),
        ),
    )
}

/// `keep`: the program is not closed. That is for an update, which runs where it cannot see the person's windows: the
/// running file steps aside, and the program takes the new one at its next start.
pub fn machine_install(files: &[(String, Vec<u8>)], keep: bool) -> Done {
    let home = home();
    let told = |what: &str, e: &dyn std::fmt::Display| format!("{what}: {e}");
    if !keep {
        close_program();
    }
    std::fs::create_dir_all(&home).map_err(|e| told(&home.to_string_lossy(), &e))?;
    for (file, data) in files {
        put(&home.join(file), data, !keep).map_err(|e| told(file, &e))?;
    }
    let (program, remover) = (home.join(about("exe")), home.join("Uninstall.exe"));
    put(&remover, &alone().ok_or("the installer cannot read itself")?, !keep).map_err(|e| told("Uninstall.exe", &e))?;
    sweep(!keep);
    // The shared folder holds nothing but a note of what the person wants, so everyone who uses the PC may write there.
    _ = std::fs::create_dir_all(shared());
    _ = std::process::Command::new("icacls.exe").arg(shared()).args(["/grant", "*S-1-5-32-545:(OI)(CI)M"]).creation_flags(NO_WINDOW).status();
    // From here on little is worth failing for: the program is there and works.
    _ = make_shortcut(&program, &shortcut("ProgramData"));
    let (key, at, remover_text) = (listed(), program.to_string_lossy().into_owned(), remover.to_string_lossy().into_owned());
    let root = HKEY_LOCAL_MACHINE;
    reg_write(root, &key, "DisplayName", name());
    reg_write(root, &key, "DisplayVersion", crate::VERSION);
    reg_write(root, &key, "Publisher", about("publisher"));
    reg_write(root, &key, "DisplayIcon", &at);
    reg_write(root, &key, "InstallLocation", &home.to_string_lossy());
    reg_write(root, &key, "URLInfoAbout", about("about"));
    reg_write(root, &key, "UninstallString", &format!("\"{remover_text}\""));
    reg_write(root, &key, "QuietUninstallString", &format!("\"{remover_text}\" /quiet"));
    reg_number(root, &key, "NoModify", 1);
    reg_number(root, &key, "NoRepair", 1);
    reg_number(root, &key, "EstimatedSize", (files.iter().map(|f| f.1.len()).sum::<usize>() / 1024) as u32);
    if !make_task(&remover) {
        return Err("the task that keeps it up to date could not be made".into());
    }
    // Without this one the program still starts with Windows, only later.
    if !about("early").is_empty() {
        _ = make_early_task(&program);
    }
    fresh_icons();
    Ok(())
}

/// Windows remembers the pictures of programs. After new files it is told to look again, or the Start menu and the
/// taskbar keep showing an icon the program no longer has. From the task, which runs where no desktop is, this may
/// not reach the person's Explorer: the program says the same once itself when it first runs as a new version.
pub fn fresh_icons() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

// ---------------------------------------------------------------- installing, the half for the person

/// Whether the person had the program already when installing began, running or set to start with Windows. Then it
/// is opened again without being asked: the person was using it, and a program that has changed Windows for itself
/// has to see where it lives now.
static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn was_running() -> bool {
    RAN.load(std::sync::atomic::Ordering::Relaxed)
}

/// `start`: whether it starts with Windows. None keeps what was chosen before, or what app.txt says for a first time.
pub fn install(files: &[(String, Vec<u8>)], start: Option<bool>) -> Done {
    let start = start.or_else(starts_with_windows).unwrap_or(about("start") == "yes");
    // Where the person had the program until now: the copy that starts with Windows, and the copies that run.
    let mut before: Vec<PathBuf> = started_from().into_iter().collect();
    let ran = close_program();
    before.extend(ran);
    before.retain(|b| b.exists());
    RAN.store(!before.is_empty(), std::sync::atomic::Ordering::Relaxed);
    if elevated() { machine_install(files, false) } else { as_administrator("/machine /quiet") }?;
    let program = home().join(about("exe"));

    if !about("run").is_empty() {
        if start {
            // What the program wants after its name when it starts with Windows comes from app.txt.
            let after = if about("run with").is_empty() { String::new() } else { format!(" {}", about("run with")) };
            reg_write(HKEY_CURRENT_USER, RUN, about("run"), &format!("\"{}\"{after}", program.to_string_lossy()));
        } else {
            unsafe { _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &h(RUN), &h(about("run"))) }
        }
    }
    // The copies from before go, so that there is one program on the PC and not two. Only files with the program's
    // name, and what its own updates left beside them. The settings are somewhere else and stay.
    for old in before {
        let Some(folder) = old.parent().filter(|p| !same(p, &home())) else { continue };
        if !old.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(about("exe"))) {
            continue;
        }
        _ = std::fs::remove_file(&old);
        let start = format!("{}.", about("exe").to_lowercase());
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().to_lowercase();
            if file.starts_with(&start) && (file.contains(".old") || file.ends_with(".new")) {
                _ = std::fs::remove_file(entry.path());
            }
        }
        // An earlier installer of ours put it in a folder of the person's own, with an uninstaller beside it.
        if same(folder, &self::folder("LOCALAPPDATA").join("Programs").join(name())) {
            _ = std::fs::remove_file(folder.join("Uninstall.exe"));
            _ = std::fs::remove_dir(folder);
        }
    }
    reg_remove(HKEY_CURRENT_USER, &listed());
    // The Start menu of the whole PC has it now. One of the person's own with the same name would show it twice.
    _ = std::fs::remove_file(shortcut("APPDATA"));
    fresh_icons();
    Ok(())
}

// ---------------------------------------------------------------- removing

fn in_place() -> std::result::Result<PathBuf, String> {
    let (home, own) = (home(), std::env::current_exe().map_err(|e| e.to_string())?);
    // Only ever from inside the folder that is taken away: a stray copy of this file must not remove anything.
    if own.parent().is_some_and(|p| same(p, &home)) { Ok(own) } else { Err(format!("{} is not in {}", own.to_string_lossy(), home.to_string_lossy())) }
}

/// Does this shortcut lead into that folder? Its path stands in the file in old letters, in new ones, or in both.
fn leads_to(link: &Path, folder: &Path) -> bool {
    let Ok(file) = std::fs::read(link) else { return false };
    let file = file.to_ascii_lowercase();
    let path = folder.to_string_lossy().to_lowercase() + "\\";
    let wide: Vec<u8> = path.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [path.as_bytes(), &wide].iter().any(|p| file.windows(p.len()).any(|w| w == *p))
}

/// The person's half first, then the half for the whole PC.
pub fn remove(all: bool) -> Done {
    in_place()?;
    let home = home();
    close_program();
    // What the program has changed in Windows it takes back itself: app.txt says how. The line starts with the file
    // to run, which is the program itself when it starts with "--".
    let mut words = about("before removal").split(' ').filter(|w| !w.is_empty()).peekable();
    let program = match words.peek() {
        Some(first) if !first.starts_with("--") => PathBuf::from(words.next().unwrap().replace("%LOCALAPPDATA%", &folder("LOCALAPPDATA").to_string_lossy())),
        _ => home.join(about("exe")),
    };
    if !about("before removal").is_empty() && program.exists() {
        if let Ok(mut run) = std::process::Command::new(&program).args(words).spawn() {
            // It gets ten seconds, then removal goes on without it.
            for _ in 0..100 {
                if !matches!(run.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            _ = run.kill();
        }
    }
    // The value that starts it with Windows, unless it starts another copy, one that is not being removed.
    if started_from().is_some_and(|s| s.parent().is_some_and(|p| same(p, &home))) {
        unsafe { _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &h(RUN), &h(about("run"))) }
    }
    // Other values of the program under "Run", which have no switch in the installer.
    for value in about("also run").split(',').map(str::trim).filter(|v| !v.is_empty()) {
        unsafe { _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &h(RUN), &h(value)) }
    }
    if all {
        if let Some(settings) = settings() {
            // What the program started may live a moment longer than the program and hold files there.
            for _ in 0..40 {
                if std::fs::remove_dir_all(&settings).is_ok() || !settings.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    // Shortcuts the program made for this person and not the installer: they would lead nowhere from here on.
    let desktop = unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok().and_then(|p| { let said = p.to_string().ok(); CoTaskMemFree(Some(p.0 as *const _)); said }) };
    for link in [Some(shortcut("APPDATA")), desktop.map(|d| PathBuf::from(d).join(format!("{}.lnk", name())))].into_iter().flatten() {
        if leads_to(&link, &home) {
            _ = std::fs::remove_file(&link);
        }
    }
    if elevated() { machine_remove() } else { as_administrator("/machine /remove /quiet") }
}

pub fn machine_remove() -> Done {
    let own = in_place()?;
    let home = home();
    close_program();
    drop_task(&task());
    if !about("early").is_empty() {
        drop_task(&early_task());
    }
    reg_remove(HKEY_LOCAL_MACHINE, &listed());
    _ = std::fs::remove_file(shortcut("ProgramData"));
    _ = std::fs::remove_dir_all(shared());
    // A helper the program started a moment ago may still hold a file, or start the program once more. So the files
    // get several tries over some seconds, and whatever of the program runs by then is closed again in between.
    let mut left = true;
    for round in 0..20 {
        left = false;
        for entry in std::fs::read_dir(&home).into_iter().flatten().flatten() {
            let path = entry.path();
            if !same(&path, &own) {
                let gone = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
                left |= gone.is_err();
            }
        }
        if !left {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        if round % 4 == 3 {
            close_program();
        }
    }
    // A running program cannot delete its own file, and the window that asked may stay open for a while. So the
    // command line of Windows tries every two seconds, for ten minutes, until the file is gone, and then takes the
    // folder, which goes only when it is empty.
    let (own, home) = (own.to_string_lossy(), home.to_string_lossy());
    let orders = format!("/d /s /c \"for /l %i in (1,1,300) do @(ping -n 3 127.0.0.1 >nul & del /f /q \"{own}\" 2>nul & if not exist \"{own}\" (rmdir \"{home}\" & exit))\"");
    _ = std::process::Command::new("cmd.exe").raw_arg(orders).current_dir(folder("SystemRoot")).creation_flags(NO_WINDOW).spawn();
    if left { Err("some files are still in use".into()) } else { Ok(()) }
}
