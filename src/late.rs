//! Parts of Windows that are only loaded when they are needed: video, the graphics card, the internet. The tray app never
//! touches them, so it stays small, and Snipt still starts on editions of Windows that come without media support.
use crate::base::wide;
use std::ffi::c_void;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{BOOL, Error, GUID, HRESULT, IInspectable, IUnknown, Interface, PCSTR, PCWSTR, Result};

/// A function of a library, by name. F must be the function's real type.
unsafe fn find<F: Copy>(library: &str, name: &str) -> Result<F> {
    // Looked up once and remembered: a recording asks for some of these many times a second.
    static FOUND: std::sync::Mutex<Vec<(String, usize)>> = std::sync::Mutex::new(Vec::new());
    let key = format!("{library}!{name}");
    unsafe {
        if let Ok(known) = FOUND.lock() {
            if let Some((_, at)) = known.iter().find(|k| k.0 == key) {
                return Ok(std::mem::transmute_copy(at));
            }
        }
        let module = LoadLibraryW(PCWSTR(wide(library).as_ptr()))?;
        let name = format!("{name}\0");
        let found = GetProcAddress(module, PCSTR(name.as_ptr())).ok_or(Error::from(E_NOTIMPL))? as usize;
        if let Ok(mut known) = FOUND.lock() {
            known.push((key, found));
        }
        Ok(std::mem::transmute_copy(&found))
    }
}

pub fn has(library: &str) -> bool {
    unsafe { LoadLibraryW(PCWSTR(wide(library).as_ptr())).is_ok() }
}

type Raw = *mut c_void;

// ---------------------------------------------------------------- the graphics card

pub fn d3d11_create_device(adapter: Option<&IDXGIAdapter>, kind: D3D_DRIVER_TYPE, flags: D3D11_CREATE_DEVICE_FLAG) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    type F = unsafe extern "system" fn(Raw, D3D_DRIVER_TYPE, HMODULE, D3D11_CREATE_DEVICE_FLAG, *const D3D_FEATURE_LEVEL, u32, u32, *mut Raw, *mut D3D_FEATURE_LEVEL, *mut Raw) -> HRESULT;
    unsafe {
        let f: F = find("d3d11.dll", "D3D11CreateDevice")?;
        let (mut device, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
        f(adapter.map_or(std::ptr::null_mut(), |a| a.as_raw()), kind, HMODULE::default(), flags, std::ptr::null(), 0, D3D11_SDK_VERSION, &mut device, std::ptr::null_mut(), &mut context).ok()?;
        Ok((ID3D11Device::from_raw(device), ID3D11DeviceContext::from_raw(context)))
    }
}

pub fn direct3d_device(dxgi: &IDXGIDevice) -> Result<IInspectable> {
    type F = unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT;
    unsafe {
        let f: F = find("d3d11.dll", "CreateDirect3D11DeviceFromDXGIDevice")?;
        let mut made = std::ptr::null_mut();
        f(dxgi.as_raw(), &mut made).ok()?;
        Ok(IInspectable::from_raw(made))
    }
}

pub fn dxgi_factory() -> Result<IDXGIFactory1> {
    type F = unsafe extern "system" fn(*const GUID, *mut Raw) -> HRESULT;
    unsafe {
        let f: F = find("dxgi.dll", "CreateDXGIFactory1")?;
        let mut made = std::ptr::null_mut();
        f(&IDXGIFactory1::IID, &mut made).ok()?;
        Ok(IDXGIFactory1::from_raw(made))
    }
}

// ---------------------------------------------------------------- video

/// Some editions of Windows come without the parts that read and write video.
pub fn has_media() -> bool {
    has("mfplat.dll") && has("mfreadwrite.dll")
}

pub fn mf_startup(lite: bool) -> Result<()> {
    type F = unsafe extern "system" fn(u32, u32) -> HRESULT;
    unsafe { find::<F>("mfplat.dll", "MFStartup")?(MF_VERSION, if lite { MFSTARTUP_LITE } else { 0 }).ok() }
}

pub fn mf_shutdown() {
    type F = unsafe extern "system" fn() -> HRESULT;
    unsafe {
        if let Ok(f) = find::<F>("mfplat.dll", "MFShutdown") {
            _ = f();
        }
    }
}

/// For the functions that make one thing and take nothing.
unsafe fn made<T: Interface>(library: &str, name: &str) -> Result<T> {
    type F = unsafe extern "system" fn(*mut Raw) -> HRESULT;
    unsafe {
        let mut made = std::ptr::null_mut();
        find::<F>(library, name)?(&mut made).ok()?;
        Ok(T::from_raw(made))
    }
}

pub fn mf_attributes(room: u32) -> Result<IMFAttributes> {
    type F = unsafe extern "system" fn(*mut Raw, u32) -> HRESULT;
    unsafe {
        let mut made = std::ptr::null_mut();
        find::<F>("mfplat.dll", "MFCreateAttributes")?(&mut made, room).ok()?;
        Ok(IMFAttributes::from_raw(made))
    }
}

pub fn mf_media_type() -> Result<IMFMediaType> {
    unsafe { made("mfplat.dll", "MFCreateMediaType") }
}

pub fn mf_sample() -> Result<IMFSample> {
    unsafe { made("mfplat.dll", "MFCreateSample") }
}

pub fn mf_memory_buffer(size: u32) -> Result<IMFMediaBuffer> {
    type F = unsafe extern "system" fn(u32, *mut Raw) -> HRESULT;
    unsafe {
        let mut made = std::ptr::null_mut();
        find::<F>("mfplat.dll", "MFCreateMemoryBuffer")?(size, &mut made).ok()?;
        Ok(IMFMediaBuffer::from_raw(made))
    }
}

pub fn mf_device_manager() -> Result<(u32, IMFDXGIDeviceManager)> {
    type F = unsafe extern "system" fn(*mut u32, *mut Raw) -> HRESULT;
    unsafe {
        let (mut token, mut made) = (0, std::ptr::null_mut());
        find::<F>("mfplat.dll", "MFCreateDXGIDeviceManager")?(&mut token, &mut made).ok()?;
        Ok((token, IMFDXGIDeviceManager::from_raw(made)))
    }
}

pub fn mf_sample_allocator() -> Result<IMFVideoSampleAllocatorEx> {
    type F = unsafe extern "system" fn(*const GUID, *mut Raw) -> HRESULT;
    unsafe {
        let mut made = std::ptr::null_mut();
        find::<F>("mfplat.dll", "MFCreateVideoSampleAllocatorEx")?(&IMFVideoSampleAllocatorEx::IID, &mut made).ok()?;
        Ok(IMFVideoSampleAllocatorEx::from_raw(made))
    }
}

pub fn mf_sink_writer(path: &str, how: &IMFAttributes) -> Result<IMFSinkWriter> {
    type F = unsafe extern "system" fn(PCWSTR, Raw, Raw, *mut Raw) -> HRESULT;
    unsafe {
        let mut made = std::ptr::null_mut();
        find::<F>("mfreadwrite.dll", "MFCreateSinkWriterFromURL")?(PCWSTR(wide(path).as_ptr()), std::ptr::null_mut(), how.as_raw(), &mut made).ok()?;
        Ok(IMFSinkWriter::from_raw(made))
    }
}

pub fn mf_source_reader(path: &str, how: &IMFAttributes) -> Result<IMFSourceReader> {
    type F = unsafe extern "system" fn(PCWSTR, Raw, *mut Raw) -> HRESULT;
    unsafe {
        let mut made = std::ptr::null_mut();
        find::<F>("mfreadwrite.dll", "MFCreateSourceReaderFromURL")?(PCWSTR(wide(path).as_ptr()), how.as_raw(), &mut made).ok()?;
        Ok(IMFSourceReader::from_raw(made))
    }
}

/// Two numbers in one value, the way video sizes and rates are kept.
pub fn pair(of: &IMFMediaType, key: &GUID, a: u32, b: u32) {
    unsafe { _ = of.SetUINT64(key, (a as u64) << 32 | b as u64) };
}

pub fn unknown<T: Interface>(of: &T) -> IUnknown {
    of.cast().unwrap()
}

// ---------------------------------------------------------------- the internet

pub mod http {
    use super::*;
    use windows::Win32::Networking::WinHttp::URL_COMPONENTS;
    const DLL: &str = "winhttp.dll";

    pub fn crack_url(url: &[u16], parts: &mut URL_COMPONENTS) -> bool {
        type F = unsafe extern "system" fn(PCWSTR, u32, u32, *mut URL_COMPONENTS) -> BOOL;
        unsafe { find::<F>(DLL, "WinHttpCrackUrl").is_ok_and(|f| f(PCWSTR(url.as_ptr()), 0, 0, parts).as_bool()) }
    }
    pub fn open(agent: &[u16], access: u32) -> Raw {
        type F = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, u32) -> Raw;
        unsafe { find::<F>(DLL, "WinHttpOpen").map_or(std::ptr::null_mut(), |f| f(PCWSTR(agent.as_ptr()), access, PCWSTR::null(), PCWSTR::null(), 0)) }
    }
    pub fn set_timeouts(session: Raw, resolve: i32, connect: i32, send: i32, receive: i32) {
        type F = unsafe extern "system" fn(Raw, i32, i32, i32, i32) -> BOOL;
        unsafe {
            if let Ok(f) = find::<F>(DLL, "WinHttpSetTimeouts") {
                _ = f(session, resolve, connect, send, receive);
            }
        }
    }
    pub fn connect(session: Raw, host: &[u16], port: u16) -> Raw {
        type F = unsafe extern "system" fn(Raw, PCWSTR, u16, u32) -> Raw;
        unsafe { find::<F>(DLL, "WinHttpConnect").map_or(std::ptr::null_mut(), |f| f(session, PCWSTR(host.as_ptr()), port, 0)) }
    }
    pub fn open_request(connection: Raw, verb: &[u16], path: &[u16], flags: u32) -> Raw {
        type F = unsafe extern "system" fn(Raw, PCWSTR, PCWSTR, PCWSTR, PCWSTR, *const PCWSTR, u32) -> Raw;
        unsafe { find::<F>(DLL, "WinHttpOpenRequest").map_or(std::ptr::null_mut(), |f| f(connection, PCWSTR(verb.as_ptr()), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags)) }
    }
    pub fn send_request(request: Raw, headers: &[u16]) -> bool {
        type F = unsafe extern "system" fn(Raw, PCWSTR, u32, *const c_void, u32, u32, usize) -> BOOL;
        unsafe { find::<F>(DLL, "WinHttpSendRequest").is_ok_and(|f| f(request, PCWSTR(headers.as_ptr()), u32::MAX, std::ptr::null(), 0, 0, 0).as_bool()) }
    }
    pub fn receive_response(request: Raw) -> bool {
        type F = unsafe extern "system" fn(Raw, *mut c_void) -> BOOL;
        unsafe { find::<F>(DLL, "WinHttpReceiveResponse").is_ok_and(|f| f(request, std::ptr::null_mut()).as_bool()) }
    }
    /// A number from the answer's headers.
    pub fn header_number(request: Raw, which: u32) -> Option<u32> {
        type F = unsafe extern "system" fn(Raw, u32, PCWSTR, *mut c_void, *mut u32, *mut u32) -> BOOL;
        unsafe {
            let (mut value, mut size) = (0u32, 4u32);
            let f = find::<F>(DLL, "WinHttpQueryHeaders").ok()?;
            f(request, which | 0x2000_0000 /* as a number */, PCWSTR::null(), &mut value as *mut _ as *mut _, &mut size, std::ptr::null_mut()).as_bool().then_some(value)
        }
    }
    pub fn read_data(request: Raw, buffer: &mut [u8]) -> Option<usize> {
        type F = unsafe extern "system" fn(Raw, *mut c_void, u32, *mut u32) -> BOOL;
        unsafe {
            let mut got = 0u32;
            let f = find::<F>(DLL, "WinHttpReadData").ok()?;
            f(request, buffer.as_mut_ptr() as *mut _, buffer.len() as u32, &mut got).as_bool().then_some(got as usize)
        }
    }
    pub fn close(handle: Raw) {
        type F = unsafe extern "system" fn(Raw) -> BOOL;
        unsafe {
            if let (false, Ok(f)) = (handle.is_null(), find::<F>(DLL, "WinHttpCloseHandle")) {
                _ = f(handle);
            }
        }
    }
}

// ---------------------------------------------------------------- what a file says it is

/// A text from a program file's version details, like ProductName.
pub fn version_text(file: &str, name: &str) -> String {
    type Size = unsafe extern "system" fn(PCWSTR, *mut u32) -> u32;
    type Info = unsafe extern "system" fn(PCWSTR, u32, u32, *mut c_void) -> BOOL;
    type Query = unsafe extern "system" fn(*const c_void, PCWSTR, *mut *mut c_void, *mut u32) -> BOOL;
    unsafe {
        let (Ok(size_of), Ok(info_of), Ok(query)) = (find::<Size>("version.dll", "GetFileVersionInfoSizeW"), find::<Info>("version.dll", "GetFileVersionInfoW"), find::<Query>("version.dll", "VerQueryValueW")) else {
            return String::new();
        };
        let file = wide(file);
        let mut unused = 0;
        let size = size_of(PCWSTR(file.as_ptr()), &mut unused);
        let mut info = vec![0u8; size as usize];
        if size == 0 || !info_of(PCWSTR(file.as_ptr()), 0, size, info.as_mut_ptr() as *mut _).as_bool() {
            return String::new();
        }
        let key = wide(&format!("\\StringFileInfo\\040904b0\\{name}"));
        let (mut text, mut length) = (std::ptr::null_mut::<c_void>(), 0u32);
        if !query(info.as_ptr() as *const _, PCWSTR(key.as_ptr()), &mut text, &mut length).as_bool() || text.is_null() {
            return String::new();
        }
        let units = std::slice::from_raw_parts(text as *const u16, length as usize);
        crate::base::text(units)
    }
}
