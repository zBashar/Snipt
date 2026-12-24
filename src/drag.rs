//! Dragging a snip out of Snipt into another program, exactly as if its file were dragged out of a folder.
use crate::backdrop::shrink_to;
use crate::base::*;
use crate::output::memory_of;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Ole::{DROPEFFECT_COPY, OleInitialize, OleUninitialize};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::core::{HRESULT, Interface, PCWSTR, w};

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHDoDragDrop(window: HWND, data: *mut c_void, source: *mut c_void, effect: u32, done: *mut u32) -> HRESULT;
}
const DRAGDROP_S_DROP: HRESULT = HRESULT(0x00040100);

fn offer(object: &IDataObject, format: u32, memory: Option<HGLOBAL>) -> bool {
    let Some(memory) = memory else { return false };
    let kind = FORMATETC { cfFormat: format as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: memory }, pUnkForRelease: ManuallyDrop::new(None) };
    unsafe {
        if object.SetData(&kind, &medium, true).is_ok() {
            return true;
        }
        _ = GlobalFree(Some(memory));
    }
    false
}

pub fn file_to_drag(file: &str) -> Option<IDataObject> {
    if !exists(file) {
        return None;
    }
    unsafe {
        // The shell's own object for this very file, the same one a drag out of a folder uses
        let item = ILCreateFromPathW(PCWSTR(wide(file).as_ptr()));
        if item.is_null() {
            return None;
        }
        let mut child: *mut ITEMIDLIST = std::ptr::null_mut();
        let object: Option<IDataObject> = SHBindToParent::<IShellFolder>(item, Some(&mut child)).ok().and_then(|folder| folder.GetUIObjectOf::<IDataObject>(HWND::default(), &[child as *const _], None).ok());
        ILFree(Some(item));
        let object = object?;
        let copy = DROPEFFECT_COPY.0; // never a shortcut to a file that will be gone in a week
        offer(&object, RegisterClipboardFormatW(w!("Preferred DropEffect")), memory_of(&copy.to_le_bytes()));
        Some(object)
    }
}

/// A small copy of the picture travels with the pointer.
fn show_while_dragging(object: &IDataObject, picture: &Image) {
    unsafe {
        let Ok(helper) = CoCreateInstance::<_, IDragSourceHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) else { return };
        let k = 1f64.min((160.0 / picture.w as f64).min(120.0 / picture.h as f64));
        let little = shrink_to(picture, (picture.w as f64 * k) as i32, (picture.h as f64 * k) as i32);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: little.w, biHeight: -little.h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
        let to = std::slice::from_raw_parts_mut(bits as *mut Argb, little.px.len());
        for (to, &p) in to.iter_mut().zip(&little.px) {
            // colours scaled by how solid they are, as Windows wants them
            let a = p >> 24;
            *to = a << 24 | ((p >> 16 & 255) * a / 255) << 16 | ((p >> 8 & 255) * a / 255) << 8 | (p & 255) * a / 255;
        }
        let drag = SHDRAGIMAGE { sizeDragImage: SIZE { cx: little.w, cy: little.h }, ptOffset: POINT { x: little.w / 2, y: little.h / 2 }, hbmpDragImage: bitmap, crColorKey: COLORREF(0xFFFFFFFF) };
        if helper.InitializeFromBitmap(&drag, object).is_err() {
            _ = DeleteObject(bitmap.into());
        }
    }
}

/// Until it is dropped. True if someone took it.
pub fn drag_out(from: HWND, file: &str, picture: Option<&Image>) -> bool {
    unsafe {
        if OleInitialize(None).is_err() {
            return false;
        }
        let mut effect = 0u32;
        let mut how = E_FAIL;
        if let Some(object) = file_to_drag(file) {
            if let Some(picture) = picture {
                show_while_dragging(&object, picture);
            }
            _ = ReleaseCapture();
            how = SHDoDragDrop(from, object.as_raw(), std::ptr::null_mut(), DROPEFFECT_COPY.0, &mut effect);
        }
        OleUninitialize();
        how == DRAGDROP_S_DROP && effect != 0
    }
}
