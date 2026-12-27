//! The updater. The task made at installing starts it, as Windows itself, every five minutes and when someone signs in; the
//! program may start that task too when the person presses "Look for updates".
//!
//! It has the rights to change Program Files, so it is strict about what it puts there: only an installer from the
//! releases of our own project, whose address is built into this file and cannot be given from outside; only over
//! https; only a version newer than the one here; and only when the file has the SHA-256 the release names. That
//! installer then does what it always does, without a window and without closing the running program.
use crate::{about, name, steps};
use std::os::windows::process::CommandExt;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::*;
use windows::core::*;

pub const LATEST: i32 = 0;
pub const UPDATED: i32 = 10;
pub const UNREACHABLE: i32 = 2;
pub const REFUSED: i32 = 3;
pub const BLOCKED: i32 = 4;

/// 1.4.0-test.2 comes after 1.4.0-test.1 and before 1.4.0.
pub fn newer(candidate: &str, current: &str) -> bool {
    let parts = |v: &str| {
        let (main, test) = v.split_once("-test.").map_or((v, u32::MAX), |(m, t)| (m, t.parse().unwrap_or(0)));
        let mut n: Vec<u32> = main.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        n.resize(3, 0);
        if v.is_empty() { (vec![0; 3], 0) } else { (n, test) }
    };
    parts(candidate) > parts(current)
}

struct Net(*mut std::ffi::c_void);
impl Net {
    fn of(raw: *mut std::ffi::c_void) -> Option<Net> {
        (!raw.is_null()).then_some(Net(raw))
    }
}
impl Drop for Net {
    fn drop(&mut self) {
        unsafe { _ = WinHttpCloseHandle(self.0) }
    }
}

fn fetch(url: &str, limit: usize) -> Option<Vec<u8>> {
    let h = |t: &str| HSTRING::from(t);
    unsafe {
        let (secure, rest) = url.strip_prefix("https://").map(|r| (true, r)).or_else(|| url.strip_prefix("http://").map(|r| (false, r)))?;
        let (host, path) = rest.split_at(rest.find('/')?);
        let (host, port) = host.split_once(':').map_or((host, if secure { 443 } else { 80 }), |(h, p)| (h, p.parse().unwrap_or(80)));
        // Without https only this PC itself is asked, which is what the tests do.
        if !secure && host != "127.0.0.1" {
            return None;
        }
        let session = Net::of(WinHttpOpen(&h(&format!("{}-Setup/{}", name(), crate::VERSION)), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        _ = WinHttpSetTimeouts(session.0, 10000, 10000, 15000, 30000);
        let connection = Net::of(WinHttpConnect(session.0, &h(host), port, 0))?;
        let flags = WINHTTP_FLAG_REFRESH | if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let request = Net::of(WinHttpOpenRequest(connection.0, w!("GET"), &h(path), None, None, std::ptr::null(), flags))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut status as *mut _ as *mut _), &mut size, std::ptr::null_mut()).ok()?;
        if status != 200 {
            return None;
        }
        let mut body = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut got = 0;
            WinHttpReadData(request.0, chunk.as_mut_ptr() as *mut _, chunk.len() as u32, &mut got).ok()?;
            if got == 0 {
                return Some(body);
            }
            if body.len() + got as usize > limit {
                return None;
            }
            body.extend_from_slice(&chunk[..got as usize]);
        }
    }
}

fn sha256(data: &[u8]) -> String {
    let mut hash = [0u8; 32];
    if unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.is_err() {
        return String::new();
    }
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Enough for {"version":"1.0.0","sha256":"..."}
fn value(json: &str, key: &str) -> String {
    let start = format!("\"{key}\":\"");
    json.find(&start).and_then(|at| json[at + start.len()..].split('"').next()).unwrap_or("").into()
}

pub fn run() -> i32 {
    steps::sweep(false);
    // SETUP_RELEASES is for the tests. Whoever can set it for a run with these rights is an administrator already.
    let releases = std::env::var("SETUP_RELEASES").unwrap_or(about("releases").to_string());
    let mut places = vec![if releases.contains("github.com") { format!("{releases}/latest/download") } else { releases.clone() }];
    // Test versions for those who asked for them, and for a copy that is one itself.
    if releases.contains("github.com") && (crate::VERSION.contains("-test.") || steps::shared().join("test-versions").exists()) {
        places.push(format!("{releases}/download/test"));
    }
    // The task comes round every five minutes. A copy that follows test versions asks each time, so that a new test
    // arrives within minutes. Every other copy asks once an hour, or at once when the program left the file
    // "look-now" beside "test-versions" because the person pressed "Look for updates".
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let pressed = std::fs::remove_file(steps::shared().join("look-now")).is_ok();
    if places.len() == 1 && !pressed && std::env::var_os("SETUP_RELEASES").is_none() && now.saturating_sub(steps::asked(None)) < 55 * 60 {
        return LATEST;
    }
    let (list, file) = (format!("{}-setup.json", name().to_lowercase()), format!("{}-Setup.exe", name()));
    let (mut version, mut found, mut answered) = (crate::VERSION.to_string(), None, false);
    for place in &places {
        let Some(told) = fetch(&format!("{place}/{list}"), 4096) else { continue };
        answered = true;
        let told = String::from_utf8_lossy(&told);
        let v = value(&told, "version");
        if newer(&v, &version) {
            version = v;
            found = Some((place, value(&told, "sha256")));
        }
    }
    if answered {
        steps::asked(Some(now));
    }
    let Some((place, hash)) = found else { return if answered { LATEST } else { UNREACHABLE } };
    let Some(installer) = fetch(&format!("{place}/{file}"), 512 << 20) else { return UNREACHABLE };
    if hash.len() != 64 || sha256(&installer) != hash {
        return REFUSED;
    }
    // Into the program's own folder, where only an administrator can change it between the check and the start.
    let fresh = steps::home().join("Setup.new.exe");
    if std::fs::write(&fresh, &installer).is_err() {
        return BLOCKED;
    }
    let done = std::process::Command::new(&fresh).args(["/machine", "/quiet", "/keep"]).creation_flags(0x0800_0000).status();
    _ = std::fs::remove_file(&fresh);
    if done.is_ok_and(|s| s.success()) { UPDATED } else { BLOCKED }
}
