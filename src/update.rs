//! Updates, straight from the project's GitHub releases. This file holds the only code in Snipt that goes online.
//!
//! It runs as its own short process: ask GitHub for the latest release, and if it is newer, download snipt.exe, check it
//! against the SHA-256 GitHub publishes for it, and put it in the place of the old one. Windows does not let a running program
//! be overwritten, but it does let it be renamed, so the old file steps aside and is deleted on the next start.
//!
//! A copy put in Program Files by the installer cannot replace itself: there the installer's own task does the replacing,
//! and Snipt only asks it to look, and notices when its file has changed.
use crate::base::*;
use crate::late::{self, http};
use crate::settings::settings;
use windows::Data::Json::JsonObject;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// The project on GitHub that updates come from. Copies in use check this spelling, so it stays exactly as it is.
pub const REPO: &str = "zBashar/Snipt";

const V: &str = env!("CARGO_PKG_VERSION");
/// Kept the way Windows writes text, so it reads the same here as in the file's own details.
static VERSION_W: [u16; V.len()] = {
    let mut units = [0u16; V.len()];
    let mut i = 0;
    while i < V.len() {
        units[i] = V.as_bytes()[i] as u16;
        i += 1;
    }
    units
};

/// The version of this copy.
pub fn version() -> String {
    let units: Vec<u16> = (0..VERSION_W.len()).map(|i| unsafe { std::ptr::read_volatile(&VERSION_W[i]) }).collect();
    String::from_utf16_lossy(&units)
}

/// Refused: the download was not what the release promised. Coming: there is a newer one, and the installer's task is fetching it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum UpdateResult {
    Latest,
    Ready,
    Unreachable,
    Refused,
    Blocked,
    Coming,
}
impl UpdateResult {
    pub fn from(n: usize) -> UpdateResult {
        use UpdateResult::*;
        *[Latest, Ready, Unreachable, Refused, Blocked, Coming].get(n).unwrap_or(&Unreachable)
    }
}

// ---------------------------------------------------------------- pieces

fn parts(text: &str) -> [i32; 4] {
    let mut n = [0, 0, 0, i32::MAX];
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let (numbers, test) = match text.split_once("-test.") {
        Some((numbers, test)) => (numbers, Some(test)),
        None => (text, None),
    };
    let leading = |t: &str| t.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<i32>().ok();
    for (i, piece) in numbers.split('.').take(3).enumerate() {
        match leading(piece) {
            Some(value) => n[i] = value,
            None => return n,
        }
        if piece.chars().any(|c| !c.is_ascii_digit()) {
            return n; // something else follows the number: that is where reading stops
        }
    }
    if let (Some(test), 3) = (test, numbers.split('.').count()) {
        if let Some(value) = leading(test) {
            n[3] = value;
        }
    }
    n
}

/// 1.4.0-test.2 comes after 1.4.0-test.1 and before 1.4.0.
pub fn newer(candidate: &str, current: &str) -> bool {
    parts(candidate) > parts(current)
}

/// Closes WinHTTP handles by itself.
struct Handle(*mut std::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        http::close(self.0);
    }
}

/// The HTTP status, or 0 when nothing answered, and what came.
pub fn fetch(url: &str, limit: usize) -> (u32, Vec<u8>) {
    use windows::Win32::Networking::WinHttp::*;
    let nothing = (0, Vec::new());
    let (mut host, mut path) = ([0u16; 256], [0u16; 2048]);
    let mut parts = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, lpszHostName: PWSTR(host.as_mut_ptr()), dwHostNameLength: 256, lpszUrlPath: PWSTR(path.as_mut_ptr()), dwUrlPathLength: 2048, ..Default::default() };
    if !http::crack_url(&wide(url), &mut parts) {
        return nothing;
    }
    let secure = parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
    if !secure && !testing() {
        return nothing;
    }
    let session = Handle(http::open(&wide(&format!("Snipt/{}", version())), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY.0));
    if session.0.is_null() {
        return nothing;
    }
    http::set_timeouts(session.0, 10000, 10000, 15000, 30000);
    let connection = Handle(http::connect(session.0, &host, parts.nPort));
    if connection.0.is_null() {
        return nothing;
    }
    let request = Handle(http::open_request(connection.0, &wide("GET"), &path, if secure { WINHTTP_FLAG_SECURE.0 } else { 0 }));
    if request.0.is_null() || !http::send_request(request.0, &wide("Accept: application/vnd.github+json, application/octet-stream")) || !http::receive_response(request.0) {
        return nothing;
    }
    let status = http::header_number(request.0, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
    let promised = http::header_number(request.0, WINHTTP_QUERY_CONTENT_LENGTH);
    let mut body = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let Some(got) = http::read_data(request.0, &mut chunk) else { return nothing };
        if got == 0 {
            // cut off half way counts as no answer
            return if promised.is_some_and(|p| p as usize != body.len()) { nothing } else { (status, body) };
        }
        if body.len() + got > limit {
            return nothing;
        }
        body.extend_from_slice(&chunk[..got]);
    }
}

/// The fingerprint GitHub publishes for every file of a release, as text.
pub fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut tail = data[data.len() / 64 * 64..].to_vec();
    tail.push(0x80);
    while tail.len() % 64 != 56 {
        tail.push(0);
    }
    tail.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in data[..data.len() / 64 * 64].chunks_exact(64).chain(tail.chunks_exact(64)) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|part| format!("{part:08x}")).collect()
}

/// Does this file say it is Snipt, in the version the release promised?
fn is_snipt(file: &str, version: &str) -> bool {
    late::version_text(file, "ProductName") == "Snipt" && late::version_text(file, "ProductVersion") == version
}

fn beside(exe: &str, suffix: &str) -> String {
    format!("{}{suffix}.exe", exe.rfind('.').map_or(exe, |dot| &exe[..dot]))
}

fn write_whole(path: &str, data: &[u8]) -> bool {
    unsafe {
        let Ok(file) = CreateFileW(PCWSTR(wide(path).as_ptr()), GENERIC_WRITE.0, FILE_SHARE_MODE(0), None, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, None) else { return false };
        let mut written = 0u32;
        let ok = WriteFile(file, Some(data), Some(&mut written), None).is_ok() && written as usize == data.len() && FlushFileBuffers(file).is_ok();
        _ = CloseHandle(file);
        ok
    }
}

fn delete(path: &str) {
    unsafe { _ = DeleteFileW(PCWSTR(wide(path).as_ptr())) };
}

fn rename(from: &str, to: &str) -> bool {
    unsafe { MoveFileExW(PCWSTR(wide(from).as_ptr()), PCWSTR(wide(to).as_ptr()), MOVE_FILE_FLAGS(0)).is_ok() }
}

// ---------------------------------------------------------------- the update

#[derive(Default, Clone)]
struct Offer {
    version: String,
    url: String,
    digest: String,
    size: f64,
}

fn read(body: &[u8], current: &str, offer: &mut Offer) -> windows::core::Result<bool> {
    let h = |text: &str| HSTRING::from(text);
    let release = JsonObject::Parse(&h(&String::from_utf8_lossy(body)))?;
    let mut version = release.GetNamedString(&h("tag_name"))?.to_string_lossy();
    if version == "test" {
        // there is only ever one of these, so the version is at the end of its title
        version = release.GetNamedString(&h("name"))?.to_string_lossy();
        version = version.rsplit(' ').next().unwrap_or("").to_string();
    }
    if let Some(bare) = version.strip_prefix(['v', 'V']) {
        version = bare.to_string();
    }
    offer.version = version;
    if !newer(&offer.version, current) {
        return Ok(false);
    }
    let assets = release.GetNamedArray(&h("assets"))?;
    for i in 0..assets.Size()? {
        let asset = assets.GetObjectAt(i)?;
        if asset.GetNamedString(&h("name"))?.to_string_lossy() != "snipt.exe" {
            continue;
        }
        offer.url = asset.GetNamedString(&h("browser_download_url"))?.to_string_lossy();
        offer.digest = asset.GetNamedStringOrDefault(&h("digest"), &h(""))?.to_string_lossy();
        offer.size = asset.GetNamedNumber(&h("size"))?;
    }
    Ok(true)
}

/// Ready: this page has something newer.
fn look(page: &str, downloads: &str, current: &str, offer: &mut Offer) -> UpdateResult {
    let (status, body) = fetch(page, 4 << 20);
    if status == 404 {
        return UpdateResult::Latest; // nothing has been published yet
    }
    if status != 200 {
        return UpdateResult::Unreachable;
    }
    match read(&body, current, offer) {
        Ok(false) => return UpdateResult::Latest,
        Ok(true) => {}
        Err(_) => return UpdateResult::Refused,
    }
    // Only ever from this project's own releases, and only with a fingerprint to check it by. Capitals do not matter: GitHub
    // ignores them in names, but spells its links the way the project is spelled that day.
    let ours = offer.url.get(..downloads.len()).is_some_and(|start| start.eq_ignore_ascii_case(downloads));
    if !ours || !offer.digest.starts_with("sha256:") {
        return UpdateResult::Refused;
    }
    UpdateResult::Ready
}

/// The newest thing these pages offer, if it is newer than this.
fn best_of(pages: &[String], downloads: &str, current: &str) -> (UpdateResult, Offer) {
    let mut best = Offer::default();
    let mut result = UpdateResult::Latest;
    for page in pages {
        let mut offer = Offer::default();
        let found = look(page, downloads, current, &mut offer);
        if found != UpdateResult::Ready {
            if result == UpdateResult::Latest {
                result = found;
            }
        } else if best.version.is_empty() || newer(&offer.version, &best.version) {
            best = offer;
        }
    }
    if best.version.is_empty() { (result, best) } else { (UpdateResult::Ready, best) }
}

/// pages: GitHub's descriptions of the releases to choose the newest from. downloads: what every download address must
/// start with. exe: what to replace. Answers with what happened and the version it was about.
pub fn update(pages: &[String], downloads: &str, exe: &str, current: &str) -> (UpdateResult, String) {
    let (result, best) = best_of(pages, downloads, current);
    let version = best.version.clone();
    if version.is_empty() {
        return (result, version);
    }
    let (status, body) = fetch(&best.url, 64 << 20);
    if status != 200 {
        return (UpdateResult::Unreachable, version);
    }
    if body.len() != best.size as usize || best.digest != format!("sha256:{}", sha256(&body)) {
        return (UpdateResult::Refused, version);
    }
    let fresh = beside(exe, "-new");
    if !write_whole(&fresh, &body) {
        return (UpdateResult::Blocked, version);
    }
    if !is_snipt(&fresh, &version) {
        delete(&fresh);
        return (UpdateResult::Refused, version);
    }
    // Swap. If the last step fails, the old file goes straight back.
    for suffix in ["-old", "-old2", "-old3"] {
        let aside = beside(exe, suffix);
        delete(&aside);
        if !rename(exe, &aside) {
            continue;
        }
        if rename(&fresh, exe) {
            return (UpdateResult::Ready, version);
        }
        rename(&aside, exe);
        break;
    }
    delete(&fresh);
    (UpdateResult::Blocked, version)
}

pub fn sweep_old_versions() {
    let exe = exe_path();
    for suffix in ["-old", "-old2", "-old3", "-new"] {
        delete(&beside(&exe, suffix)); // only ever Snipt's own; whatever else is in the folder stays
    }
}

// ---------------------------------------------------------------- installed by the installer

/// True for a copy that cannot write beside itself, like one in Program Files. The installer's task updates those.
pub fn installed() -> bool {
    static KNOWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KNOWN.get_or_init(|| unsafe {
        // Where its installer puts it, whoever runs it: with every right on the PC a folder in Program Files can be written to.
        let home = std::env::var("ProgramFiles").unwrap_or_default() + "\\Snipt";
        if folder_of(&exe_path()).eq_ignore_ascii_case(&home) && exists(&format!("{home}\\Uninstall.exe")) {
            return true;
        }
        let probe = format!("{}\\snipt-{}.tmp", folder_of(&exe_path()), GetCurrentProcessId());
        match CreateFileW(PCWSTR(wide(&probe).as_ptr()), GENERIC_WRITE.0, FILE_SHARE_MODE(0), None, CREATE_NEW, FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE, None) {
            Ok(file) => {
                _ = CloseHandle(file);
                false
            }
            Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
        }
    })
}

/// Asks the installer's task to look for a new version now. It works on its own, without Snipt.
pub fn run_installed_update() -> bool {
    // The task asks GitHub only once an hour, unless it finds this: then it asks now, and takes the file away.
    if let Some(data) = std::env::var_os("ProgramData").and_then(|d| d.into_string().ok()) {
        if exists(&format!("{data}\\Snipt")) {
            write_whole(&format!("{data}\\Snipt\\look-now"), b"");
        }
    }
    unsafe {
        let mut system = [0u16; 300];
        let n = windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut system)) as usize;
        let tool = format!("{}\\schtasks.exe", String::from_utf16_lossy(&system[..n]));
        let mut line = wide(&format!("\"{tool}\" /run /tn \"Snipt update\""));
        let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut process = PROCESS_INFORMATION::default();
        if CreateProcessW(PCWSTR(wide(&tool).as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &start, &mut process).is_err() {
            return false;
        }
        WaitForSingleObject(process.hProcess, 15000);
        let mut code = 1u32;
        _ = GetExitCodeProcess(process.hProcess, &mut code);
        _ = CloseHandle(process.hThread);
        _ = CloseHandle(process.hProcess);
        code == 0
    }
}

/// Something that changes whenever the file at this path is another one.
pub fn file_mark(path: &str) -> u64 {
    unsafe {
        let mut info = WIN32_FILE_ATTRIBUTE_DATA::default();
        if GetFileAttributesExW(PCWSTR(wide(path).as_ptr()), GetFileExInfoStandard, &mut info as *mut _ as *mut _).is_err() {
            return 0;
        }
        ((info.ftLastWriteTime.dwHighDateTime as u64) << 32 | info.ftLastWriteTime.dwLowDateTime as u64) ^ ((info.nFileSizeLow as u64) << 40)
    }
}

/// The installer's task reads this to know whether this PC wants test versions.
pub fn test_versions_changed() {
    let Some(data) = std::env::var_os("ProgramData").and_then(|d| d.into_string().ok()) else { return };
    let folder = format!("{data}\\Snipt");
    if !exists(&folder) {
        return; // not an installed copy
    }
    let mark = format!("{folder}\\test-versions");
    if settings().test_versions {
        write_whole(&mark, b"");
    } else {
        delete(&mark);
    }
}

/// The short process. Reports to the tray app with WM_COPYDATA.
pub fn update_main(tell: HWND) -> i32 {
    unsafe { _ = RoInitialize(RO_INIT_MULTITHREADED) };
    let exe = exe_path();
    settings().load();
    let mut pages = vec![format!("https://api.github.com/repos/{REPO}/releases/latest")];
    if settings().test_versions {
        pages.push(format!("https://api.github.com/repos/{REPO}/releases/tags/test")); // only with "Test versions" on
    }
    let downloads = format!("https://github.com/{REPO}/releases/download/");
    let (result, version) = if installed() {
        match best_of(&pages, &downloads, &version()) {
            (UpdateResult::Ready, offer) => (if run_installed_update() { UpdateResult::Coming } else { UpdateResult::Blocked }, offer.version),
            (other, offer) => (other, offer.version),
        }
    } else {
        update(&pages, &downloads, &exe, &version())
    };
    let text = wide(&version);
    let data = COPYDATASTRUCT { dwData: result as usize, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as *mut _ };
    unsafe { SendMessageTimeoutW(tell, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, 5000, None) };
    0
}
