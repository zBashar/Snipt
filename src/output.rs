//! Where captures go: the clipboard, the save folder and the history. Nothing here talks to a network.
use crate::base::*;
use crate::settings::settings;
use crate::surface::wic;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream, PROPBAG2};
use windows::Win32::System::Com::{STATFLAG_NONAME, STATSTG};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime};
use windows::Win32::System::Variant::{VARIANT, VT_R4};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, PWSTR, w};

/// Only the clipboard test, which has a clipboard of its own, may use it in the tests.
pub static MAY_USE_CLIPBOARD: AtomicBool = AtomicBool::new(false);

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

fn open_clipboard_patiently() -> bool {
    if testing() && !MAY_USE_CLIPBOARD.load(Ordering::Relaxed) {
        return false;
    }
    for _ in 0..12 {
        // another program may be holding it for a moment
        if unsafe { OpenClipboard(Some(crate::main_window())) }.is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    false
}

pub fn memory_of(data: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len()).ok()?;
        let to = GlobalLock(memory) as *mut u8;
        if to.is_null() {
            _ = GlobalFree(Some(memory));
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
        _ = GlobalUnlock(memory);
        Some(memory)
    }
}

fn put(format: u32, data: &[u8]) -> bool {
    let Some(memory) = memory_of(data) else { return false };
    unsafe {
        if SetClipboardData(format, Some(HANDLE(memory.0))).is_ok() {
            return true;
        }
        _ = GlobalFree(Some(memory));
    }
    false
}

fn bytes_of_wide(text: &[u16]) -> Vec<u8> {
    text.iter().flat_map(|c| c.to_le_bytes()).collect()
}

fn put_file(path: &str) -> bool {
    // DROPFILES: where the names start, a point, two flags. The list ends with an empty name.
    let mut data = vec![0u8; 20];
    data[0] = 20;
    data[16] = 1; // wide
    let mut name = wide(path);
    name.push(0);
    data.extend(bytes_of_wide(&name));
    put(CF_HDROP, &data)
}

pub fn local_time() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}

fn file_name(t: &SYSTEMTIME) -> String {
    format!("\\Snipt {:04}-{:02}-{:02} at {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// The error is Windows' own number for why the file could not be made.
fn write_to(path: &str, bytes: &[u8], replace: bool) -> Result<(), u32> {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    let mut how = std::fs::OpenOptions::new();
    how.write(true).share_mode(0);
    if replace {
        how.create(true).truncate(true);
    } else {
        how.create_new(true);
    }
    let mut file = how.open(path).map_err(|e| e.raw_os_error().unwrap_or(0) as u32)?;
    if file.write_all(bytes).is_err() {
        drop(file);
        _ = std::fs::remove_file(path);
        return Err(ERROR_WRITE_FAULT.0);
    }
    Ok(())
}

/// Folders, e-mails and many chats take files, not pictures, so a copy is also a file for as long as someone may still want it.
pub fn copies_folder() -> String {
    let mut temporary = [0u16; 262];
    unsafe {
        if GetTempPathW(Some(&mut temporary)) == 0 {
            return String::new();
        }
        let mut spelled = [0u16; 1024]; // Windows may answer with C:\Users\SOMEON~1
        let n = GetLongPathNameW(PCWSTR(temporary.as_ptr()), Some(&mut spelled));
        let folder = if n > 0 && n <= 260 { text(&spelled) } else { text(&temporary) };
        if testing() { format!("{folder}Snipt-test-{}", std::process::id()) } else { format!("{folder}Snipt") }
    }
}

fn file_ticks(t: &FILETIME) -> i64 {
    ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as i64
}
const SINCE_2020: i64 = 132223104000000000;
const WEEK: i64 = 7 * 864000000000;

fn now() -> i64 {
    file_ticks(&unsafe { GetSystemTimeAsFileTime() })
}

struct Found {
    name: String,
    written: i64,
    folder: bool,
}

/// The files Snipt named, in one folder.
fn snipt_files(folder: &str) -> Vec<Found> {
    let mut all = Vec::new();
    unsafe {
        let mut found = WIN32_FIND_DATAW::default();
        let Ok(search) = FindFirstFileW(PCWSTR(wide(&format!("{folder}\\Snipt ????-??-?? at *")).as_ptr()), &mut found) else { return all };
        loop {
            all.push(Found { name: text(&found.cFileName), written: file_ticks(&found.ftLastWriteTime), folder: found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 });
            if FindNextFileW(search, &mut found).is_err() {
                break;
            }
        }
        _ = FindClose(search);
    }
    all
}

/// Forgets the files of old copies.
pub fn sweep_copies() {
    let folder = copies_folder();
    if folder.is_empty() {
        return;
    }
    for file in snipt_files(&folder) {
        if now() - file.written > WEEK {
            _ = std::fs::remove_file(format!("{folder}\\{}", file.name)); // a week
        }
    }
}

/// JPG where it is wanted, but a JPG cannot be longer than 65535 pixels, and a long page can.
fn as_jpg(image: &Image) -> bool {
    settings().jpg && image.w.max(image.h) <= 65500
}

fn ending(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xFF, 0xD8]) { ".jpg" } else { ".png" }
}

fn file_for_pasting(bytes: &[u8], taken: Option<&SYSTEMTIME>) -> String {
    let folder = copies_folder();
    if folder.is_empty() || bytes.is_empty() {
        return String::new();
    }
    _ = std::fs::create_dir(&folder);
    sweep_copies();
    let start = folder + &file_name(taken.unwrap_or(&local_time()));
    let end = ending(bytes);
    for copy in 1..10 {
        // marking up a capture rewrites its file, unless another program is reading it
        let path = if copy > 1 { format!("{start} ({copy}){end}") } else { format!("{start}{end}") };
        match write_to(&path, bytes, taken.is_some()) {
            Ok(()) => return path,
            Err(error) if error == ERROR_FILE_EXISTS.0 || error == ERROR_SHARING_VIOLATION.0 => {}
            Err(_) => return String::new(),
        }
    }
    String::new()
}

fn over_white(p: Argb) -> [u8; 3] {
    let a = p >> 24;
    [(((p & 255) * a + 255 * (255 - a)) / 255) as u8, ((((p >> 8) & 255) * a + 255 * (255 - a)) / 255) as u8, ((((p >> 16) & 255) * a + 255 * (255 - a)) / 255) as u8]
}

/// Three ways to take it, and the program it is pasted into picks: a plain bitmap everything understands, the same as PNG, which
/// keeps rounded corners see-through, or JPG, and a file of that kind.
fn put_image(image: &Image, bytes: &[u8], jpg: bool, file: &str) -> bool {
    let stride = ((image.w * 3 + 3) & !3) as usize;
    let header_size = size_of::<BITMAPINFOHEADER>();
    let mut dib = vec![0u8; header_size + stride * image.h as usize];
    let header = BITMAPINFOHEADER { biSize: header_size as u32, biWidth: image.w, biHeight: image.h, biPlanes: 1, biBitCount: 24, biCompression: BI_RGB.0, biSizeImage: (stride * image.h as usize) as u32, ..Default::default() };
    unsafe { std::ptr::copy_nonoverlapping(&header as *const _ as *const u8, dib.as_mut_ptr(), header_size) };
    for y in 0..image.h {
        let from = image.row(image.h - 1 - y);
        let to = &mut dib[header_size + y as usize * stride..];
        for (x, &p) in from.iter().enumerate() {
            to[x * 3..x * 3 + 3].copy_from_slice(&over_white(p));
        }
    }
    if !open_clipboard_patiently() {
        return false;
    }
    unsafe {
        _ = EmptyClipboard();
        let ok = put(CF_DIB, &dib);
        if !bytes.is_empty() {
            put(RegisterClipboardFormatW(if jpg { w!("JFIF") } else { w!("PNG") }), bytes);
        }
        if !file.is_empty() {
            put_file(file);
        }
        _ = CloseClipboard();
        ok
    }
}

/// Copying one capture again replaces its file. Gives back whether it worked, and the file kept for pasting.
pub fn copy_image(image: &Image, taken: Option<&SYSTEMTIME>) -> (bool, String) {
    let bytes = encode(image, as_jpg(image));
    let file = file_for_pasting(&bytes, taken);
    (put_image(image, &bytes, as_jpg(image), &file), file)
}

// ---------------------------------------------------------------- history: the files kept for pasting, and the recordings

/// Keeps it for the history without copying it. False: there was no room for it there either.
pub fn remember(image: &Image, taken: Option<&SYSTEMTIME>) -> bool {
    !file_for_pasting(&encode(image, as_jpg(image)), taken).is_empty()
}

pub fn ends_with(text: &str, end: &str) -> bool {
    text.len() >= end.len() && text.is_char_boundary(text.len() - end.len()) && text[text.len() - end.len()..].eq_ignore_ascii_case(end)
}

/// saved: it is the user's own file, not one kept for a week.
#[derive(Clone, Default)]
pub struct Snip {
    pub path: String,
    pub name: String,
    pub taken: SYSTEMTIME,
    pub saved: bool,
}

/// "Snipt 2026-01-02 at 03.04.05…" gives the six numbers.
fn time_in_name(name: &str) -> Option<SYSTEMTIME> {
    let b = name.as_bytes();
    let mut at = 0usize;
    let mut number = |before: &[u8], most: usize| -> Option<u16> {
        if !b[at.min(b.len())..].starts_with(before) {
            return None;
        }
        at += before.len();
        let start = at;
        while at < b.len() && at - start < most && b[at].is_ascii_digit() {
            at += 1;
        }
        std::str::from_utf8(&b[start..at]).ok()?.parse().ok()
    };
    let year = number(b"Snipt ", 4)?;
    let month = number(b"-", 2)?;
    let day = number(b"-", 2)?;
    let hour = number(b" at ", 2)?;
    let minute = number(b".", 2)?;
    let second = number(b".", 2)?;
    Some(SYSTEMTIME { wYear: year, wMonth: month, wDay: day, wHour: hour, wMinute: minute, wSecond: second, ..Default::default() })
}

/// Newest first.
pub fn recent_snips() -> Vec<Snip> {
    let mut all: Vec<Snip> = Vec::new();
    let mut list = |folder: &str, saved: bool| {
        if folder.is_empty() {
            return;
        }
        for file in snipt_files(folder) {
            let moving = ends_with(&file.name, ".mp4") || ends_with(&file.name, ".gif");
            let still = ends_with(&file.name, ".png") || ends_with(&file.name, ".jpg");
            if file.folder || !(if saved { moving } else { still }) {
                continue; // a saved picture is in the first folder too
            }
            if saved && (now() - file.written > WEEK || (file.written - SINCE_2020) / 10000000 < settings().history_from as i64) {
                continue;
            }
            let Some(taken) = time_in_name(&file.name) else { continue };
            all.push(Snip { path: format!("{folder}\\{}", file.name), name: file.name, taken, saved });
        }
    };
    list(&copies_folder(), false);
    list(&settings().folder.clone(), true);
    all.sort_by(|a, b| b.name.encode_utf16().cmp(a.name.encode_utf16())); // their names begin with the time
    all
}

pub fn forget_snips() {
    for snip in recent_snips() {
        if !snip.saved {
            _ = std::fs::remove_file(&snip.path); // recordings are the user's own files, and only leave the list
        }
    }
    settings().load();
    settings().history_from = ((now() - SINCE_2020) / 10000000) as i32 + 1;
    settings().save();
}

/// The same picture or recording again.
pub fn copy_snip(snip: &Snip, image: Option<&Image>) -> bool {
    let Some(image) = image.filter(|_| !snip.saved) else { return copy_file_path(&snip.path) };
    unsafe {
        let Ok(file) = CreateFileW(PCWSTR(wide(&snip.path).as_ptr()), (GENERIC_READ | GENERIC_WRITE_ATTRIBUTES).0, FILE_SHARE_READ, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) else {
            return copy_image(image, None).0; // it was swept away in the meantime
        };
        let mut bytes = vec![0u8; GetFileSize(file, None) as usize];
        let mut read = 0u32;
        if ReadFile(file, Some(&mut bytes), Some(&mut read), None).is_err() {
            read = 0;
        }
        bytes.truncate(read as usize);
        let now = GetSystemTimeAsFileTime();
        _ = SetFileTime(file, None, None, Some(&now)); // someone may paste it for another week
        _ = CloseHandle(file);
        put_image(image, &bytes, ends_with(&snip.name, ".jpg"), &snip.path)
    }
}
const GENERIC_WRITE_ATTRIBUTES: GENERIC_ACCESS_RIGHTS = GENERIC_ACCESS_RIGHTS(0x100);

/// With a size: shrunk, but still large enough to cover it.
pub fn load_image_file(path: &str, cover: Option<(i32, i32)>) -> Option<ImageRef> {
    unsafe {
        let decoder = wic().CreateDecoderFromFilename(PCWSTR(wide(path).as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w as u64 * h as u64 > 400000000 {
            return None;
        }
        let mut source: IWICBitmapSource = frame.clone().into();
        if let Some((cx, cy)) = cover.filter(|c| c.0 > 0) {
            let k = (cx as f64 / w as f64).max(cy as f64 / h as f64);
            if k < 1.0 {
                let scaler = wic().CreateBitmapScaler().ok()?;
                let (sw, sh) = (1.max((w as f64 * k).ceil() as u32), 1.max((h as f64 * k).ceil() as u32));
                scaler.Initialize(&frame, sw, sh, WICBitmapInterpolationModeFant).ok()?;
                source = scaler.into();
                w = sw;
                h = sh;
            }
        }
        let format = frame.GetPixelFormat().unwrap_or_default();
        let pixels = wic().CreateFormatConverter().ok()?;
        pixels.Initialize(&source, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut image = Image::new(w as i32, h as i32);
        let bytes = std::slice::from_raw_parts_mut(image.px.as_mut_ptr() as *mut u8, w as usize * h as usize * 4);
        pixels.CopyPixels(std::ptr::null(), w * 4, bytes).ok()?;
        image.alpha = format == GUID_WICPixelFormat32bppBGRA; // the corners of a window
        Some(std::sync::Arc::new(image))
    }
}

pub fn copy_text(text: &str) -> bool {
    if !open_clipboard_patiently() {
        return false;
    }
    unsafe {
        _ = EmptyClipboard();
        let ok = put(CF_UNICODETEXT, &bytes_of_wide(&wide(text)));
        _ = CloseClipboard();
        ok
    }
}

/// So the file itself can be pasted.
pub fn copy_file_path(path: &str) -> bool {
    if !open_clipboard_patiently() {
        return false;
    }
    unsafe {
        _ = EmptyClipboard();
        let ok = put_file(path);
        _ = CloseClipboard();
        ok
    }
}

/// As a PNG or JPG file in memory. Empty when it failed.
pub fn encode(image: &Image, jpg: bool) -> Vec<u8> {
    encoded(image, jpg).unwrap_or_default()
}

fn encoded(image: &Image, jpg: bool) -> Option<Vec<u8>> {
    unsafe {
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let encoder = wic().CreateEncoder(if jpg { &GUID_ContainerFormatJpeg } else { &GUID_ContainerFormatPng }, std::ptr::null()).ok()?;
        _ = encoder.Initialize(&stream, WICBitmapEncoderNoCache);
        let mut frame = None;
        let mut options = None;
        encoder.CreateNewFrame(&mut frame, &mut options).ok()?;
        let frame = frame?;
        if let (true, Some(options)) = (jpg, &options) {
            let mut quality: Vec<u16> = wide("ImageQuality");
            let name = PROPBAG2 { pstrName: PWSTR(quality.as_mut_ptr()), ..Default::default() };
            let mut value = VARIANT::default();
            (*value.Anonymous.Anonymous).vt = VT_R4;
            (*value.Anonymous.Anonymous).Anonymous.fltVal = 0.92;
            _ = options.Write(1, &name, &value);
        }
        _ = frame.Initialize(options.as_ref());
        _ = frame.SetSize(image.w as u32, image.h as u32);
        let alpha = image.alpha && !jpg;
        let mut format = if alpha { GUID_WICPixelFormat32bppBGRA } else { GUID_WICPixelFormat24bppBGR };
        _ = frame.SetPixelFormat(&mut format);

        const BATCH: i32 = 64;
        let stride = image.w as usize * if alpha { 4 } else { 3 };
        let mut rows = vec![0u8; stride * BATCH as usize];
        let mut top = 0;
        while top < image.h {
            let count = BATCH.min(image.h - top);
            for y in 0..count {
                let from = image.row(top + y);
                let to = &mut rows[y as usize * stride..(y as usize + 1) * stride];
                if alpha {
                    to.copy_from_slice(std::slice::from_raw_parts(from.as_ptr() as *const u8, stride));
                    continue;
                }
                for (x, &p) in from.iter().enumerate() {
                    // JPG has no transparency, so rounded corners go white
                    let c = if p >> 24 != 255 { over_white(p) } else { [p as u8, (p >> 8) as u8, (p >> 16) as u8] };
                    to[x * 3..x * 3 + 3].copy_from_slice(&c);
                }
            }
            frame.WritePixels(count as u32, stride as u32, &rows[..stride * count as usize]).ok()?;
            top += BATCH;
        }
        frame.Commit().ok()?;
        encoder.Commit().ok()?;

        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME).ok()?;
        let memory = GetHGlobalFromStream(&stream).ok()?;
        let data = GlobalLock(memory) as *const u8;
        if data.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(data, stat.cbSize as usize).to_vec();
        _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

pub fn make_folder(folder: &str) {
    unsafe { SHCreateDirectoryExW(None, PCWSTR(wide(folder).as_ptr()), None) };
}

/// Returns the path, or nothing when it could not be saved.
pub fn save_image(image: &Image) -> String {
    let bytes = encode(image, as_jpg(image));
    if bytes.is_empty() {
        return String::new();
    }
    let s = settings();
    make_folder(&s.folder);
    let name = file_name(&local_time());
    let end = ending(&bytes);
    for copy in 1..100 {
        let path = if copy > 1 { format!("{}{name} ({copy}){end}", s.folder) } else { format!("{}{name}{end}", s.folder) };
        match write_to(&path, &bytes, false) {
            Ok(()) => return path,
            Err(error) if error == ERROR_FILE_EXISTS.0 => {}
            Err(_) => return String::new(),
        }
    }
    String::new()
}

/// Shows a file in its folder, or with no file the folder snips are saved in.
pub fn reveal(file: &str) {
    unsafe {
        if file.is_empty() {
            let folder = wide(&settings().folder);
            make_folder(&settings().folder);
            ShellExecuteW(None, w!("open"), PCWSTR(folder.as_ptr()), None, None, SW_SHOWNORMAL);
            return;
        }
        let item = ILCreateFromPathW(PCWSTR(wide(file).as_ptr()));
        if item.is_null() {
            return;
        }
        _ = SHOpenFolderAndSelectItems(item, None, 0);
        ILFree(Some(item));
    }
}
