//! Screens with HDR on. The old way of reading the screen (capture.rs) hands back burnt, washed-out pictures there: white is
//! brighter on such a screen than the brightest thing eight-bit colour can say, so bright areas all turn to plain white.
//! Here the screen is read with its full range of light, and that is brought back to ordinary colours by how bright Windows
//! shows white on that screen ("SDR content brightness" in its settings). It takes a moment longer, so only screens with
//! HDR on are read this way.
use crate::base::*;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows::Foundation::Metadata::ApiInformation;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{BOOL, HSTRING, Interface, Result, w};

/// Nothing for a screen with HDR off. Otherwise how bright white is there, in the unit the screen is read in (1 is 80 nits),
/// or 0 if this Windows does not tell. screen: Windows' name for it, like \\.\DISPLAY1
fn hdr_white(screen: &[u16]) -> Option<f32> {
    unsafe {
        let (mut path_count, mut mode_count) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut path_count, paths.as_mut_ptr(), &mut mode_count, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
            return None;
        }
        for path in paths.iter().take(path_count as usize) {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32, adapterId: path.sourceInfo.adapterId, id: path.sourceInfo.id };
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || text(&source.viewGdiDeviceName) != text(screen) {
                continue;
            }
            let mut colour = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
            colour.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, size: size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32, adapterId: path.targetInfo.adapterId, id: path.targetInfo.id };
            if DisplayConfigGetDeviceInfo(&mut colour.header) == 0 && colour.Anonymous.value & 2 != 0 {
                // bit 1: advancedColorEnabled
                let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
                white.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32, adapterId: path.targetInfo.adapterId, id: path.targetInfo.id };
                return Some(if DisplayConfigGetDeviceInfo(&mut white.header) == 0 { white.SDRWhiteLevel as f32 / 1000.0 } else { 0.0 });
            }
        }
        None
    }
}

/// A graphics card to read the screen with, or Windows' own stand-in for one.
pub fn graphics_device(kinds: &[D3D_DRIVER_TYPE]) -> Option<(ID3D11Device, ID3D11DeviceContext)> {
    for &kind in kinds {
        if let Ok(made) = crate::late::d3d11_create_device(None, kind, D3D11_CREATE_DEVICE_BGRA_SUPPORT) {
            return Some(made);
        }
    }
    None
}

/// The same device, as the newer parts of Windows want to be handed it.
pub fn wrapped(device: &ID3D11Device) -> Result<IDirect3DDevice> {
    let dxgi: IDXGIDevice = device.cast()?;
    crate::late::direct3d_device(&dxgi)?.cast()
}

pub fn item_for_monitor(monitor: HMONITOR) -> Result<GraphicsCaptureItem> {
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    unsafe { interop.CreateForMonitor(monitor) }
}

/// No pointer and no yellow frame, where this Windows lets a program ask for that.
pub fn quiet(session: &GraphicsCaptureSession) {
    let kind = HSTRING::from("Windows.Graphics.Capture.GraphicsCaptureSession");
    if ApiInformation::IsPropertyPresent(&kind, &HSTRING::from("IsCursorCaptureEnabled")).unwrap_or(false) {
        _ = session.SetIsCursorCaptureEnabled(false);
    }
    if ApiInformation::IsPropertyPresent(&kind, &HSTRING::from("IsBorderRequired")).unwrap_or(false) {
        _ = session.SetIsBorderRequired(false); // nice to have, not needed
    }
}

pub fn texture_of(frame: &Direct3D11CaptureFrame) -> Result<ID3D11Texture2D> {
    let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
    unsafe { access.GetInterface() }
}

/// A number as the graphics card keeps it in two bytes.
fn half(bits: u16) -> f32 {
    let (sign, power, rest) = (if bits >> 15 == 1 { -1.0 } else { 1.0 }, (bits >> 10 & 31) as i32, (bits & 1023) as f32);
    match power {
        0 => sign * rest / 16_777_216.0,
        31 if rest == 0.0 => sign * 65504.0,
        31 => 0.0, // not a number
        _ => sign * (1.0 + rest / 1024.0) * 2f32.powi(power - 15),
    }
}

/// From an amount of light, 0 to 1, to the eight-bit colour that stands for it.
fn shade(light: f32) -> u32 {
    let v = if light <= 0.0031308 { light.max(0.0) * 12.92 } else { 1.055 * light.min(1.0).powf(1.0 / 2.4) - 0.055 };
    (v * 255.0 + 0.5) as u32
}

/// Turns light into ordinary colours. What is as bright as white on that screen becomes exactly white, so everything that is
/// not HDR itself comes out as it was drawn. What is brighter still keeps its colour instead of burning to white.
pub struct Dimmer {
    white: f32,
    shades: Vec<u8>,
}

impl Dimmer {
    pub fn new(white: f32) -> Dimmer {
        Dimmer { white, shades: (0..=u16::MAX).map(|bits| shade(half(bits) / white) as u8).collect() }
    }

    /// light: red, green and blue, as the screen hands them over.
    pub fn colour(&self, light: [u16; 3]) -> Argb {
        let [r, g, b] = light.map(|bits| half(bits) / self.white);
        let most = r.max(g).max(b);
        if most <= 1.01 {
            let [r, g, b] = light.map(|bits| self.shades[bits as usize] as u32);
            return 0xFF000000 | r << 16 | g << 8 | b;
        }
        0xFF000000 | shade(r / most) << 16 | shade(g / most) << 8 | shade(b / most)
    }
}

/// Brings a picture over from the graphics card. white: see hdr_white; only looked at for pictures with the full range of light.
unsafe fn fetched(device: &ID3D11Device, context: &ID3D11DeviceContext, screen: &ID3D11Texture2D, white: f32) -> Result<Image> {
    unsafe {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        screen.GetDesc(&mut desc);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.MiscFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut readable = None;
        device.CreateTexture2D(&desc, None, Some(&mut readable))?;
        let readable = readable.unwrap();
        context.CopyResource(&readable, screen);
        let light = desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
        if !light && desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
            return Err(E_NOTIMPL.into());
        }
        let dimmer = light.then(|| Dimmer::new(white));
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&readable, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let mut made = Image::new(desc.Width as i32, desc.Height as i32);
        for y in 0..made.h {
            let from = (mapped.pData as *const u8).add(y as usize * mapped.RowPitch as usize);
            let w = made.w as usize;
            let row = made.row_mut(y).iter_mut();
            if let Some(dimmer) = &dimmer {
                let (mut last, mut colour) = ([0u16; 3], 0xFF000000); // neighbours are mostly the same
                for (to, from) in row.zip(std::slice::from_raw_parts(from as *const [u16; 4], w)) {
                    let now = [from[0], from[1], from[2]];
                    if now != last {
                        (last, colour) = (now, dimmer.colour(now));
                    }
                    *to = colour;
                }
            } else {
                for (to, from) in row.zip(std::slice::from_raw_parts(from as *const Argb, w)) {
                    *to = from | 0xFF000000;
                }
            }
        }
        context.Unmap(&readable, 0);
        Ok(made)
    }
}

/// The way videos are made. white: 0 leaves the colours to Windows.
fn read(monitor: HMONITOR, white: f32) -> Result<Option<Image>> {
    let Some((device, context)) = graphics_device(&[D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP]) else { return Ok(None) }; // the second one works without a graphics card
    let item = item_for_monitor(monitor)?;
    let kind = if white > 0.0 { DirectXPixelFormat::R16G16B16A16Float } else { DirectXPixelFormat::B8G8R8A8UIntNormalized };
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&wrapped(&device)?, kind, 1, item.Size()?)?;
    let arrived = unsafe { CreateEventW(None, true, false, None)? };
    let signal = arrived.0 as isize;
    let told = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
        unsafe { _ = SetEvent(HANDLE(signal as *mut _)) };
        Ok(())
    }))?;
    let session = pool.CreateCaptureSession(&item)?;
    quiet(&session);
    session.StartCapture()?;
    let mut image = None;
    unsafe {
        if WaitForSingleObject(arrived, 1000) == WAIT_OBJECT_0 {
            if let Ok(frame) = pool.TryGetNextFrame() {
                image = texture_of(&frame).and_then(|screen| fetched(&device, &context, &screen, white)).ok();
            }
        }
        _ = pool.RemoveFrameArrived(told);
        _ = session.Close();
        _ = pool.Close();
        _ = CloseHandle(arrived);
    }
    Ok(image)
}

/// Another way to the same picture, straight from the graphics card the screen hangs on.
fn read_duplicate(monitor: HMONITOR, white: f32) -> Result<Option<Image>> {
    let factory = crate::late::dxgi_factory()?;
    unsafe {
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            a += 1;
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                o += 1;
                let desc = output.GetDesc()?;
                if desc.Monitor != monitor {
                    continue;
                }
                if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED {
                    return Ok(None); // it would come lying on its side
                }
                let (device, context) = crate::late::d3d11_create_device(Some(&adapter.cast()?), D3D_DRIVER_TYPE_UNKNOWN, D3D11_CREATE_DEVICE_BGRA_SUPPORT)?;
                let screen = output.cast::<IDXGIOutput5>()?.DuplicateOutput1(&device, 0, &[DXGI_FORMAT_R16G16B16A16_FLOAT])?;
                for _ in 0..5 {
                    let (mut info, mut frame) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                    if screen.AcquireNextFrame(200, &mut info, &mut frame).is_err() {
                        continue;
                    }
                    if let (Some(frame), true) = (frame, info.LastPresentTime != 0) {
                        return fetched(&device, &context, &frame.cast()?, white).map(Some);
                    }
                    _ = screen.ReleaseFrame(); // only the pointer moved: there is no picture in this one
                }
                return Ok(None);
            }
        }
    }
    Ok(None)
}

/// The ways to read a screen with HDR on.
const WAYS: [&str; 3] = ["capture", "duplicate", "windows"];

/// The whole of one screen, white as in hdr_white. Nothing when this Windows cannot do it; the caller then keeps what it has.
pub fn grab_by_capture(monitor: HMONITOR, white: f32, way: usize) -> Option<Image> {
    let monitor = monitor.0 as isize;
    // a thread of its own, because the caller's is set up for other things
    std::thread::spawn(move || unsafe {
        LoadLibraryW(w!("d3d11.dll")).ok()?; // some editions of Windows ship without it
        RoInitialize(RO_INIT_MULTITHREADED).ok()?;
        let monitor = HMONITOR(monitor as *mut _);
        let image = match way {
            0 => read(monitor, white),
            1 => read_duplicate(monitor, white),
            _ => read(monitor, 0.0),
        };
        RoUninitialize();
        image.ok().flatten()
    })
    .join()
    .ok()
    .flatten()
}

/// One way after the other, from the one that worked last time on.
fn grab_hdr(monitor: HMONITOR, white: f32) -> Option<Image> {
    static WORKED: AtomicUsize = AtomicUsize::new(1); // as exact as the other, and several times quicker
    let first = WORKED.load(Relaxed);
    for way in [first, 1 - first, 2] {
        if way < 2 && white <= 0.0 {
            continue;
        }
        if let Some(image) = grab_by_capture(monitor, white, way) {
            if way < 2 {
                WORKED.store(way, Relaxed); // the last one is a makeshift: the better ones are tried again next time
            }
            note(WAYS[way], white);
            return Some(image);
        }
    }
    note("none", white);
    None
}

/// Beside the settings: how the last HDR screen was read, to find out from when the colours are wrong.
fn note(way: &str, white: f32) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let now = format!("read={way}\r\nwhite={white}\r\nversion={}\r\n", env!("CARGO_PKG_VERSION"));
    if let Ok(mut last) = LAST.lock() {
        if *last != now {
            _ = std::fs::write(format!("{}\\hdr.txt", folder_of(&crate::settings::ini_file())), &now);
            *last = now;
        }
    }
}

/// Replaces, in a picture of area, the parts that lie on screens with HDR on.
pub fn redo_hdr_screens(picture: &mut Image, area: Rect) {
    struct Job<'a> {
        picture: &'a mut Image,
        area: Rect,
    }
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL {
        unsafe {
            let job = &mut *(p.0 as *mut Job);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if !GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() {
                return BOOL(1);
            }
            let Some(white) = hdr_white(&info.szDevice) else { return BOOL(1) };
            let Some(screen) = grab_hdr(monitor, white) else { return BOOL(1) };
            let on = Rect::of(info.monitorInfo.rcMonitor);
            let part = job.area.clip(&on).clip(&bx(on.left, on.top, screen.w, screen.h));
            if part.empty() {
                return BOOL(1);
            }
            for y in part.top..part.bottom {
                let from = &screen.row(y - on.top)[(part.left - on.left) as usize..(part.right - on.left) as usize];
                job.picture.row_mut(y - job.area.top)[(part.left - job.area.left) as usize..(part.right - job.area.left) as usize].copy_from_slice(from);
            }
            BOOL(1)
        }
    }
    let mut job = Job { picture, area };
    unsafe { _ = EnumDisplayMonitors(None, Some(&area.win()), Some(each), LPARAM(&mut job as *mut _ as isize)) };
}
