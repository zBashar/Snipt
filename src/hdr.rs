//! Screens with HDR on. The old way of reading the screen (capture.rs) hands back burnt, washed-out pictures there: bright
//! areas turn to plain white. Windows' newer way, the one videos are made with, gives the colours as they look. It takes
//! a moment longer to start, so only screens with HDR on are read this way.
use crate::base::*;
use windows::Foundation::Metadata::ApiInformation;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{BOOL, HSTRING, Interface, Result, w};

/// screen: Windows' name for it, like \\.\DISPLAY1
fn hdr_on(screen: &[u16]) -> bool {
    unsafe {
        let (mut path_count, mut mode_count) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) != ERROR_SUCCESS {
            return false;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut path_count, paths.as_mut_ptr(), &mut mode_count, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
            return false;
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
                return true; // bit 1: advancedColorEnabled
            }
        }
        false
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

fn read(monitor: HMONITOR) -> Result<Option<Image>> {
    let Some((device, context)) = graphics_device(&[D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP]) else { return Ok(None) }; // the second one works without a graphics card
    let item = item_for_monitor(monitor)?;
    // Asking for ordinary eight-bit colour is what makes Windows hand the picture over the way it looks
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&wrapped(&device)?, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, item.Size()?)?;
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
                let screen = texture_of(&frame)?;
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                screen.GetDesc(&mut desc);
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.MiscFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut readable = None;
                device.CreateTexture2D(&desc, None, Some(&mut readable))?;
                let readable = readable.unwrap();
                context.CopyResource(&readable, &screen);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                context.Map(&readable, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                let mut made = Image::new(desc.Width as i32, desc.Height as i32);
                for y in 0..made.h {
                    let from = std::slice::from_raw_parts((mapped.pData as *const u8).add(y as usize * mapped.RowPitch as usize) as *const Argb, made.w as usize);
                    for (to, from) in made.row_mut(y).iter_mut().zip(from) {
                        *to = from | 0xFF000000;
                    }
                }
                context.Unmap(&readable, 0);
                image = Some(made);
            }
        }
        _ = pool.RemoveFrameArrived(told);
        _ = session.Close();
        _ = pool.Close();
        _ = CloseHandle(arrived);
    }
    Ok(image)
}

/// The whole of one screen. Nothing when this Windows cannot do it; the caller then keeps what it has.
pub fn grab_by_capture(monitor: HMONITOR) -> Option<Image> {
    let monitor = monitor.0 as isize;
    // a thread of its own, because the caller's is set up for other things
    std::thread::spawn(move || unsafe {
        LoadLibraryW(w!("d3d11.dll")).ok()?; // some editions of Windows ship without it
        RoInitialize(RO_INIT_MULTITHREADED).ok()?;
        let image = read(HMONITOR(monitor as *mut _)).ok().flatten();
        RoUninitialize();
        image
    })
    .join()
    .ok()
    .flatten()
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
            if !GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() || !hdr_on(&info.szDevice) {
                return BOOL(1);
            }
            let Some(screen) = grab_by_capture(monitor) else { return BOOL(1) };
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
