// Screens with HDR on. The old way of reading the screen (capture.cpp) hands back burnt, washed-out pictures there: bright
// areas turn to plain white. Windows' newer way, the one videos are made with, gives the colours as they look. It takes
// a moment longer to start, so only screens with HDR on are read this way.
#include "snipt.h"
#include <d3d11.h>
#include <thread>
#include <windows.graphics.capture.interop.h>
#include <windows.graphics.directx.direct3d11.interop.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Metadata.h>
#include <winrt/Windows.Graphics.Capture.h>
#include <winrt/Windows.Graphics.DirectX.h>
#include <winrt/Windows.Graphics.DirectX.Direct3D11.h>

namespace cap = winrt::Windows::Graphics::Capture;
namespace d3d = winrt::Windows::Graphics::DirectX::Direct3D11;
using winrt::check_hresult;

// screen: Windows' name for it, like \\.\DISPLAY1
static bool HdrOn(const wchar_t* screen)
{
    UINT32 pathCount = 0, modeCount = 0;
    if (GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &pathCount, &modeCount) != ERROR_SUCCESS) return false;
    std::vector<DISPLAYCONFIG_PATH_INFO> paths(pathCount);
    std::vector<DISPLAYCONFIG_MODE_INFO> modes(modeCount);
    if (QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &pathCount, paths.data(), &modeCount, modes.data(), nullptr) != ERROR_SUCCESS) return false;
    for (UINT32 i = 0; i < pathCount && i < paths.size(); i++)
    {
        DISPLAYCONFIG_SOURCE_DEVICE_NAME source = {};
        source.header = { DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, sizeof source, paths[i].sourceInfo.adapterId, paths[i].sourceInfo.id };
        if (DisplayConfigGetDeviceInfo(&source.header) != ERROR_SUCCESS || wcscmp(source.viewGdiDeviceName, screen)) continue;
        DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO colour = {};
        colour.header = { DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, sizeof colour, paths[i].targetInfo.adapterId, paths[i].targetInfo.id };
        if (DisplayConfigGetDeviceInfo(&colour.header) == ERROR_SUCCESS && colour.advancedColorEnabled) return true;
    }
    return false;
}

static ImageRef Read(HMONITOR monitor)
{
    ImageRef image;
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    for (D3D_DRIVER_TYPE kind : { D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP }) // the second one works without a graphics card
        if (SUCCEEDED(D3D11CreateDevice(nullptr, kind, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, &context))) break;
    if (!device) return nullptr;
    ComPtr<IDXGIDevice> dxgi;
    check_hresult(device.As(&dxgi));
    winrt::com_ptr<IInspectable> wrapped;
    check_hresult(CreateDirect3D11DeviceFromDXGIDevice(dxgi.Get(), wrapped.put()));
    cap::GraphicsCaptureItem item{ nullptr };
    auto interop = winrt::get_activation_factory<cap::GraphicsCaptureItem, IGraphicsCaptureItemInterop>();
    check_hresult(interop->CreateForMonitor(monitor, winrt::guid_of<cap::GraphicsCaptureItem>(), winrt::put_abi(item)));

    // Asking for ordinary eight-bit colour is what makes Windows hand the picture over the way it looks
    auto pool = cap::Direct3D11CaptureFramePool::CreateFreeThreaded(wrapped.as<d3d::IDirect3DDevice>(),
        winrt::Windows::Graphics::DirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, item.Size());
    HANDLE arrived = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    auto told = pool.FrameArrived(winrt::auto_revoke, [arrived](auto&, auto&) { SetEvent(arrived); });
    auto session = pool.CreateCaptureSession(item);
    using winrt::Windows::Foundation::Metadata::ApiInformation;
    const wchar_t* type = L"Windows.Graphics.Capture.GraphicsCaptureSession";
    try
    {
        if (ApiInformation::IsPropertyPresent(type, L"IsCursorCaptureEnabled")) session.IsCursorCaptureEnabled(false);
        if (ApiInformation::IsPropertyPresent(type, L"IsBorderRequired")) session.IsBorderRequired(false);
    }
    catch (const winrt::hresult_error&) {} // nice to have, not needed
    session.StartCapture();
    if (WaitForSingleObject(arrived, 1000) == WAIT_OBJECT_0)
        if (cap::Direct3D11CaptureFrame frame = pool.TryGetNextFrame())
        {
            ComPtr<ID3D11Texture2D> screen, readable;
            auto access = frame.Surface().as<::Windows::Graphics::DirectX::Direct3D11::IDirect3DDxgiInterfaceAccess>();
            check_hresult(access->GetInterface(IID_PPV_ARGS(&screen)));
            D3D11_TEXTURE2D_DESC desc;
            screen->GetDesc(&desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
            check_hresult(device->CreateTexture2D(&desc, nullptr, &readable));
            context->CopyResource(readable.Get(), screen.Get());
            D3D11_MAPPED_SUBRESOURCE mapped;
            check_hresult(context->Map(readable.Get(), 0, D3D11_MAP_READ, 0, &mapped));
            image = std::make_shared<Image>((int)desc.Width, (int)desc.Height);
            for (int y = 0; y < image->h; y++)
            {
                const Argb* from = (const Argb*)((const BYTE*)mapped.pData + (size_t)y * mapped.RowPitch);
                Argb* to = image->Row(y);
                for (int x = 0; x < image->w; x++) to[x] = from[x] | 0xFF000000;
            }
            context->Unmap(readable.Get(), 0);
        }
    told.revoke();
    session.Close();
    pool.Close();
    CloseHandle(arrived);
    return image;
}

// The whole of one screen. Empty when this Windows cannot do it; the caller then keeps what it has.
ImageRef GrabByCapture(HMONITOR monitor)
{
    ImageRef image;
    std::thread([&] // a thread of its own, because the caller's is set up for other things
    {
        if (!LoadLibraryW(L"d3d11.dll")) return; // some editions of Windows ship without it
        try
        {
            winrt::init_apartment();
            try { image = Read(monitor); }
            catch (const winrt::hresult_error&) { image = nullptr; }
            winrt::uninit_apartment();
        }
        catch (const winrt::hresult_error&) {}
    }).join();
    return image;
}

// Replaces, in a picture of area, the parts that lie on screens with HDR on.
void RedoHdrScreens(Image& picture, RECT area)
{
    struct Job { Image* picture; RECT area; } job = { &picture, area };
    EnumDisplayMonitors(nullptr, &area, [](HMONITOR monitor, HDC, LPRECT, LPARAM p) -> BOOL
    {
        Job& job = *(Job*)p;
        MONITORINFOEXW info = {};
        info.cbSize = sizeof info;
        if (!GetMonitorInfoW(monitor, &info) || !HdrOn(info.szDevice)) return TRUE;
        ImageRef screen = GrabByCapture(monitor);
        if (!screen) return TRUE;
        const RECT part = Clip(Clip(job.area, info.rcMonitor), Box(info.rcMonitor.left, info.rcMonitor.top, screen->w, screen->h));
        if (Empty(part)) return TRUE;
        for (int y = part.top; y < part.bottom; y++)
            memcpy(job.picture->Row(y - job.area.top) + (part.left - job.area.left),
                screen->Row(y - info.rcMonitor.top) + (part.left - info.rcMonitor.left), (size_t)W(part) * 4);
        return TRUE;
    }, (LPARAM)&job);
}
