// Dragging a snip out of Snipt into another program, exactly as if its file were dragged out of a folder.
#include "snipt.h"
#include <shlobj.h>

static HGLOBAL Memory(const void* data, size_t size)
{
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, size);
    if (!memory) return nullptr;
    memcpy(GlobalLock(memory), data, size);
    GlobalUnlock(memory);
    return memory;
}

static bool Offer(IDataObject* object, UINT format, HGLOBAL memory)
{
    FORMATETC kind = { (CLIPFORMAT)format, nullptr, DVASPECT_CONTENT, -1, TYMED_HGLOBAL };
    STGMEDIUM medium = { TYMED_HGLOBAL };
    medium.hGlobal = memory;
    if (!memory) return false;
    if (SUCCEEDED(object->SetData(&kind, &medium, TRUE))) return true;
    GlobalFree(memory);
    return false;
}

ComPtr<IDataObject> FileToDrag(const wstring& file)
{
    ComPtr<IDataObject> object;
    if (GetFileAttributesW(file.c_str()) == INVALID_FILE_ATTRIBUTES) return nullptr;
    // The shell's own object for this very file, the same one a drag out of a folder uses
    PIDLIST_ABSOLUTE item = ILCreateFromPathW(file.c_str());
    if (!item) return nullptr;
    ComPtr<IShellFolder> folder;
    PCUITEMID_CHILD child = nullptr;
    if (SUCCEEDED(SHBindToParent(item, IID_PPV_ARGS(&folder), &child))) folder->GetUIObjectOf(nullptr, 1, &child, IID_IDataObject, nullptr, (void**)object.GetAddressOf());
    ILFree(item);
    if (!object) return nullptr;
    const DWORD copy = DROPEFFECT_COPY; // never a shortcut to a file that will be gone in a week
    Offer(object.Get(), RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT), Memory(&copy, sizeof copy));
    return object;
}

// A small copy of the picture travels with the pointer.
static void ShowWhileDragging(IDataObject* object, const Image& picture)
{
    ComPtr<IDragSourceHelper> helper;
    if (FAILED(CoCreateInstance(CLSID_DragDropHelper, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&helper)))) return;
    const double k = std::min(1.0, std::min(160.0 / picture.w, 120.0 / picture.h));
    const ImageRef little = ShrinkTo(picture, (int)(picture.w * k), (int)(picture.h * k));
    BITMAPINFO info = {};
    info.bmiHeader = { sizeof(BITMAPINFOHEADER), little->w, -little->h, 1, 32, BI_RGB };
    void* bits = nullptr;
    SHDRAGIMAGE drag = {};
    drag.hbmpDragImage = CreateDIBSection(nullptr, &info, DIB_RGB_COLORS, &bits, nullptr, 0);
    if (!drag.hbmpDragImage) return;
    for (int i = 0, n = little->w * little->h; i < n; i++) // colours scaled by how solid they are, as Windows wants them
    {
        const Argb p = little->px[i], a = p >> 24;
        ((Argb*)bits)[i] = a << 24 | ((p >> 16 & 255) * a / 255) << 16 | ((p >> 8 & 255) * a / 255) << 8 | (p & 255) * a / 255;
    }
    drag.sizeDragImage = { little->w, little->h };
    drag.ptOffset = { little->w / 2, little->h / 2 };
    drag.crColorKey = CLR_NONE;
    if (FAILED(helper->InitializeFromBitmap(&drag, object))) DeleteObject(drag.hbmpDragImage);
}

bool DragOut(HWND from, const wstring& file, const Image* picture)
{
    if (FAILED(OleInitialize(nullptr))) return false;
    DWORD effect = DROPEFFECT_NONE;
    HRESULT how = E_FAIL;
    if (ComPtr<IDataObject> object = FileToDrag(file))
    {
        if (picture) ShowWhileDragging(object.Get(), *picture);
        ReleaseCapture();
        how = SHDoDragDrop(from, object.Get(), nullptr, DROPEFFECT_COPY, &effect);
    }
    OleUninitialize();
    return how == DRAGDROP_S_DROP && effect != DROPEFFECT_NONE;
}
