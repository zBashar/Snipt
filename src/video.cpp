// Screen to MP4. Windows hands over a picture whenever the screen changes, which can be 240 times a second or not at all.
// Video needs exactly 60 a second. So time is cut into slots of 1/60 s, each new picture is filed under the slot it was
// shown in, and a separate loop writes one frame per slot, repeating the last picture when nothing changed. Sorting by the
// time a picture was shown, not the time it arrived, is what keeps motion even on 99 Hz or 240 Hz screens.
// Everything stays on the graphics card, from the screen to the encoder.
#include "video.h"
#include <codecapi.h>
#include <d3d11_4.h>
#include <dxgi1_2.h>
#include <mfapi.h>
#include <mferror.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <mutex>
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

static const int64_t kSecond = 10000000; // Windows counts time in tenths of a microsecond

static int64_t Now()
{
    LARGE_INTEGER count, rate;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&rate);
    return (count.QuadPart / rate.QuadPart) * kSecond + (count.QuadPart % rate.QuadPart) * kSecond / rate.QuadPart;
}

static int64_t SlotTime(int64_t slot) { return slot * kSecond / kFramesPerSecond; }

// ---------------------------------------------------------------- size

RECT VideoArea(RECT wanted, const std::vector<Screen>& screens)
{
    RECT screen = screens[0].bounds;
    int64_t most = -1;
    for (const Screen& s : screens)
    {
        RECT part = Clip(wanted, s.bounds);
        int64_t size = Empty(part) ? 0 : (int64_t)W(part) * H(part);
        if (size > most) { most = size; screen = s.bounds; }
    }
    RECT r = Clip(wanted, screen);
    if (Empty(r)) r = screen;
    // Encoders refuse very small pictures and odd sides. Grow around the middle, then nudge back on screen.
    int w = std::min(std::max(W(r), 160), W(screen)) & ~1, h = std::min(std::max(H(r), 128), H(screen)) & ~1;
    int x = std::clamp<int>(r.left + (W(r) - w) / 2, screen.left, screen.right - w), y = std::clamp<int>(r.top + (H(r) - h) / 2, screen.top, screen.bottom - h);
    return Box(x, y, w, h);
}

// "1080p" means the file really is 1080 lines, whatever was selected: an area of a big screen is scaled down to it, a small
// one is scaled up. Portrait areas get 1080 across instead. H.264 ends at 4096 pixels a side, so very wide ones stop there.
SIZE VideoSize(int width, int height, int lines)
{
    const double limit = 4096.0 / std::max(width, height), scale = std::min((double)lines / std::min(width, height), limit);
    return SIZE{ std::max(2L, lround(width * scale / 2) * 2), std::max(2L, lround(height * scale / 2) * 2) };
}

int VideoLines(const Screen& screen)
{
    if (settings.videoLines == 1080 || settings.videoLines == 1440 || settings.videoLines == 2160) return settings.videoLines;
    const int own = std::min(W(screen.bounds), H(screen.bounds));
    return own >= 2160 ? 2160 : own >= 1440 ? 1440 : 1080;
}

// Bits per pixel, so every size looks equally good. This is a ceiling: a still screen takes a fraction of it.
int VideoBitrate(SIZE picture)
{
    return (int)std::clamp((double)picture.cx * picture.cy * kFramesPerSecond * 0.14, 2e6, 120e6);
}

// ---------------------------------------------------------------- the screen

class ScreenFeed
{
public:
    void Open(ID3D11Device* device, ID3D11DeviceContext* context, HMONITOR monitor, RECT area) // area is relative to the monitor
    {
        gpu = context;
        part = { (UINT)area.left, (UINT)area.top, 0, (UINT)area.right, (UINT)area.bottom, 1 };
        D3D11_TEXTURE2D_DESC desc = {};
        desc.Width = W(area);
        desc.Height = H(area);
        desc.MipLevels = desc.ArraySize = 1;
        desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
        desc.SampleDesc.Count = 1;
        desc.BindFlags = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
        for (Kept& k : kept) check_hresult(device->CreateTexture2D(&desc, nullptr, &k.picture));
        check_hresult(device->CreateTexture2D(&desc, nullptr, &current));

        ComPtr<IDXGIDevice> dxgi;
        check_hresult(device->QueryInterface(IID_PPV_ARGS(&dxgi)));
        winrt::com_ptr<IInspectable> wrapped;
        check_hresult(CreateDirect3D11DeviceFromDXGIDevice(dxgi.Get(), wrapped.put()));
        auto interop = winrt::get_activation_factory<cap::GraphicsCaptureItem, IGraphicsCaptureItemInterop>();
        check_hresult(interop->CreateForMonitor(monitor, winrt::guid_of<cap::GraphicsCaptureItem>(), winrt::put_abi(item)));

        pool = cap::Direct3D11CaptureFramePool::CreateFreeThreaded(wrapped.as<d3d::IDirect3DDevice>(),
            winrt::Windows::Graphics::DirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized, 4, item.Size());
        arrived = pool.FrameArrived(winrt::auto_revoke, [this](auto& sender, auto&) { Take(sender); });
        session = pool.CreateCaptureSession(item);
        using winrt::Windows::Foundation::Metadata::ApiInformation;
        const wchar_t* type = L"Windows.Graphics.Capture.GraphicsCaptureSession";
        try
        {
            if (ApiInformation::IsPropertyPresent(type, L"IsBorderRequired")) { session.IsBorderRequired(false); bordered = session.IsBorderRequired(); }
            if (ApiInformation::IsPropertyPresent(type, L"MinUpdateInterval")) session.MinUpdateInterval(std::chrono::milliseconds(1));
        }
        catch (const winrt::hresult_error&) {} // nice to have, not needed
        session.StartCapture();
    }

    void Close()
    {
        arrived.revoke();
        if (session) session.Close();
        if (pool) pool.Close();
        std::lock_guard<std::mutex> hold(lock);
        gpu = nullptr;
    }

    bool bordered = true;
    bool HasPicture() { std::lock_guard<std::mutex> hold(lock); return first; }
    void BeginAt(int64_t time) { std::lock_guard<std::mutex> hold(lock); start = time; }

    // The picture to show in this slot. fresh is false when the screen did not change.
    ID3D11Texture2D* PictureFor(int64_t slot, bool& fresh)
    {
        std::lock_guard<std::mutex> hold(lock);
        Kept& k = kept[slot % Count];
        fresh = k.slot == slot;
        if (fresh) gpu->CopyResource(current.Get(), k.picture.Get());
        return current.Get();
    }

private:
    static const int Count = 8;
    struct Kept { ComPtr<ID3D11Texture2D> picture; int64_t slot = -1; };
    Kept kept[Count];
    ComPtr<ID3D11Texture2D> current;
    ID3D11DeviceContext* gpu = nullptr;
    D3D11_BOX part = {};
    std::mutex lock;
    bool first = false;
    int64_t start = 0;
    cap::GraphicsCaptureItem item{ nullptr };
    cap::Direct3D11CaptureFramePool pool{ nullptr };
    cap::GraphicsCaptureSession session{ nullptr };
    cap::Direct3D11CaptureFramePool::FrameArrived_revoker arrived;

    void Take(const cap::Direct3D11CaptureFramePool& from)
    {
        try
        {
            cap::Direct3D11CaptureFrame frame = from.TryGetNextFrame();
            if (!frame) return;
            ComPtr<ID3D11Texture2D> screen;
            auto access = frame.Surface().as<::Windows::Graphics::DirectX::Direct3D11::IDirect3DDxgiInterfaceAccess>();
            if (FAILED(access->GetInterface(IID_PPV_ARGS(&screen)))) return;
            std::lock_guard<std::mutex> hold(lock);
            if (!gpu) return;
            if (!start) // before recording begins, only the latest picture matters
            {
                gpu->CopySubresourceRegion(current.Get(), 0, 0, 0, 0, screen.Get(), 0, &part);
                first = true;
                return;
            }
            int64_t shown = frame.SystemRelativeTime().count() - start;
            int64_t slot = shown <= 0 ? 0 : (shown * kFramesPerSecond + kSecond / 2) / kSecond; // the nearest one
            Kept& k = kept[slot % Count];
            gpu->CopySubresourceRegion(k.picture.Get(), 0, 0, 0, 0, screen.Get(), 0, &part);
            k.slot = slot;
        }
        catch (const winrt::hresult_error&) {} // the screen went away; the last picture simply stays
    }
};

// ---------------------------------------------------------------- the file

class VideoWriter
{
public:
    void Open(ID3D11Device* gpu, ID3D11DeviceContext* context, const wstring& path, int w, int h, int lines, bool sound = false)
    {
        const SIZE picture = VideoSize(w, h, lines);
        const int outW = picture.cx, outH = picture.cy;

        UINT token = 0;
        check_hresult(MFCreateDXGIDeviceManager(&token, &manager));
        check_hresult(manager->ResetDevice(gpu, token));
        ComPtr<IMFAttributes> how;
        check_hresult(MFCreateAttributes(&how, 4));
        how->SetUINT32(MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, TRUE);
        how->SetUINT32(MF_SINK_WRITER_DISABLE_THROTTLING, TRUE);
        how->SetUnknown(MF_SINK_WRITER_D3D_MANAGER, manager.Get());
        check_hresult(MFCreateSinkWriterFromURL(path.c_str(), nullptr, how.Get(), &writer));

        ComPtr<IMFMediaType> file, raw;
        check_hresult(MFCreateMediaType(&file));
        check_hresult(MFCreateMediaType(&raw));
        for (IMFMediaType* type : { file.Get(), raw.Get() })
        {
            type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
            type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
            MFSetAttributeSize(type, MF_MT_FRAME_SIZE, outW, outH);
            MFSetAttributeRatio(type, MF_MT_FRAME_RATE, kFramesPerSecond, 1);
            MFSetAttributeRatio(type, MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
            type->SetUINT32(MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709); // said out loud, so players show the right colours
            type->SetUINT32(MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709);
            type->SetUINT32(MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709);
            type->SetUINT32(MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235);
        }
        const UINT32 rate = VideoBitrate(picture);
        file->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_H264);
        file->SetUINT32(MF_MT_AVG_BITRATE, rate);
        file->SetUINT32(MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High);
        raw->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_NV12);
        check_hresult(writer->AddStream(file.Get(), &stream));

        ComPtr<IMFAttributes> encoder;
        check_hresult(MFCreateAttributes(&encoder, 4));
        encoder->SetUINT32(CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_UnconstrainedVBR); // a still screen costs almost nothing
        encoder->SetUINT32(CODECAPI_AVEncCommonMeanBitRate, rate);
        encoder->SetUINT32(CODECAPI_AVEncMPVGOPSize, kFramesPerSecond * 2); // a key frame every 2 s keeps scrubbing quick
        if (FAILED(writer->SetInputMediaType(stream, raw.Get(), encoder.Get())))
            check_hresult(writer->SetInputMediaType(stream, raw.Get(), nullptr));

        if (sound)
        {
            ComPtr<IMFMediaType> packed, plain;
            check_hresult(MFCreateMediaType(&packed));
            check_hresult(MFCreateMediaType(&plain));
            for (IMFMediaType* type : { packed.Get(), plain.Get() })
            {
                type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Audio);
                type->SetUINT32(MF_MT_AUDIO_SAMPLES_PER_SECOND, kSampleRate);
                type->SetUINT32(MF_MT_AUDIO_NUM_CHANNELS, 2);
                type->SetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
            }
            packed->SetGUID(MF_MT_SUBTYPE, MFAudioFormat_AAC);
            packed->SetUINT32(MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24000); // 192 kbps, the most Windows' encoder offers
            plain->SetGUID(MF_MT_SUBTYPE, MFAudioFormat_PCM);
            plain->SetUINT32(MF_MT_AUDIO_BLOCK_ALIGNMENT, 4);
            plain->SetUINT32(MF_MT_AUDIO_AVG_BYTES_PER_SECOND, kSampleRate * 4);
            check_hresult(writer->AddStream(packed.Get(), &soundStream));
            check_hresult(writer->SetInputMediaType(soundStream, plain.Get(), nullptr));
        }

        // A small set of pictures that go round: the encoder is still reading one while the next is drawn.
        ComPtr<IMFAttributes> use;
        check_hresult(MFCreateAttributes(&use, 2));
        use->SetUINT32(MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET | D3D11_BIND_VIDEO_ENCODER);
        check_hresult(MFCreateVideoSampleAllocatorEx(IID_PPV_ARGS(&pictures)));
        check_hresult(pictures->SetDirectXManager(manager.Get()));
        if (FAILED(pictures->InitializeSampleAllocatorEx(6, 16, use.Get(), raw.Get())))
        {
            use->SetUINT32(MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET);
            check_hresult(pictures->InitializeSampleAllocatorEx(6, 16, use.Get(), raw.Get()));
        }

        // Screen colours to video colours, on the graphics card
        check_hresult(gpu->QueryInterface(IID_PPV_ARGS(&videoDevice)));
        check_hresult(context->QueryInterface(IID_PPV_ARGS(&video)));
        D3D11_VIDEO_PROCESSOR_CONTENT_DESC desc = {};
        desc.InputFrameFormat = D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE;
        desc.InputFrameRate = desc.OutputFrameRate = { (UINT)kFramesPerSecond, 1 };
        desc.InputWidth = w;
        desc.InputHeight = h;
        desc.OutputWidth = outW;
        desc.OutputHeight = outH;
        desc.Usage = D3D11_VIDEO_USAGE_OPTIMAL_QUALITY;
        check_hresult(videoDevice->CreateVideoProcessorEnumerator(&desc, &kinds));
        check_hresult(videoDevice->CreateVideoProcessor(kinds.Get(), 0, &converter));
        D3D11_VIDEO_PROCESSOR_COLOR_SPACE in = {}, out = {};
        in.Nominal_Range = D3D11_VIDEO_PROCESSOR_NOMINAL_RANGE_0_255;
        out.YCbCr_Matrix = 1; // BT.709
        out.Nominal_Range = D3D11_VIDEO_PROCESSOR_NOMINAL_RANGE_16_235;
        video->VideoProcessorSetStreamColorSpace(converter.Get(), 0, &in);
        video->VideoProcessorSetOutputColorSpace(converter.Get(), &out);
        video->VideoProcessorSetStreamAutoProcessingMode(converter.Get(), 0, FALSE); // no "enhancing" of the picture
        video->VideoProcessorSetStreamFrameFormat(converter.Get(), 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
        check_hresult(writer->BeginWriting());
    }

    // False when the encoder has fallen behind and has no picture free.
    bool Write(ID3D11Texture2D* picture, int64_t slot)
    {
        ComPtr<IMFSample> sample;
        HRESULT result = E_FAIL;
        for (int i = 0; i < 12; i++, Sleep(1))
            if ((result = pictures->AllocateSample(&sample)) != MF_E_SAMPLEALLOCATOR_EMPTY) break;
        if (result == MF_E_SAMPLEALLOCATOR_EMPTY) return false;
        check_hresult(result);

        ComPtr<IMFMediaBuffer> buffer;
        ComPtr<IMFDXGIBuffer> dxgi;
        ComPtr<ID3D11Texture2D> target;
        UINT index = 0;
        check_hresult(sample->GetBufferByIndex(0, &buffer));
        check_hresult(buffer.As(&dxgi));
        check_hresult(dxgi->GetResource(IID_PPV_ARGS(&target)));
        check_hresult(dxgi->GetSubresourceIndex(&index));

        if (source.Get() != picture)
        {
            D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC view = {};
            view.ViewDimension = D3D11_VPIV_DIMENSION_TEXTURE2D;
            input.Reset();
            check_hresult(videoDevice->CreateVideoProcessorInputView(picture, kinds.Get(), &view, &input));
            source = picture;
        }
        D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC view = {};
        D3D11_TEXTURE2D_DESC desc;
        target->GetDesc(&desc);
        if (desc.ArraySize > 1)
        {
            view.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2DARRAY;
            view.Texture2DArray.FirstArraySlice = index;
            view.Texture2DArray.ArraySize = 1;
        }
        else view.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2D;
        ComPtr<ID3D11VideoProcessorOutputView> output;
        check_hresult(videoDevice->CreateVideoProcessorOutputView(target.Get(), kinds.Get(), &view, &output));
        D3D11_VIDEO_PROCESSOR_STREAM layer = {};
        layer.Enable = TRUE;
        layer.pInputSurface = input.Get();
        check_hresult(video->VideoProcessorBlt(converter.Get(), output.Get(), 0, 1, &layer));

        DWORD size = 0;
        buffer->GetMaxLength(&size);
        buffer->SetCurrentLength(size);
        sample->SetSampleTime(SlotTime(slot));
        sample->SetSampleDuration(SlotTime(slot + 1) - SlotTime(slot));
        check_hresult(writer->WriteSample(stream, sample.Get()));
        return true;
    }

    void WriteSound(const std::vector<int16_t>& pcm, int64_t from) // from: frames since the start
    {
        ComPtr<IMFMediaBuffer> buffer;
        ComPtr<IMFSample> sample;
        const DWORD size = (DWORD)(pcm.size() * sizeof(int16_t));
        BYTE* data = nullptr;
        check_hresult(MFCreateMemoryBuffer(size, &buffer));
        check_hresult(buffer->Lock(&data, nullptr, nullptr));
        memcpy(data, pcm.data(), size);
        buffer->Unlock();
        buffer->SetCurrentLength(size);
        check_hresult(MFCreateSample(&sample));
        sample->AddBuffer(buffer.Get());
        sample->SetSampleTime(from * kSecond / kSampleRate);
        sample->SetSampleDuration((int64_t)pcm.size() / 2 * kSecond / kSampleRate);
        check_hresult(writer->WriteSample(soundStream, sample.Get()));
    }

    void Close() { check_hresult(writer->Finalize()); }

private:
    ComPtr<IMFDXGIDeviceManager> manager;
    ComPtr<IMFSinkWriter> writer;
    ComPtr<IMFVideoSampleAllocatorEx> pictures;
    ComPtr<ID3D11VideoDevice> videoDevice;
    ComPtr<ID3D11VideoContext> video;
    ComPtr<ID3D11VideoProcessorEnumerator> kinds;
    ComPtr<ID3D11VideoProcessor> converter;
    ComPtr<ID3D11VideoProcessorInputView> input;
    ComPtr<ID3D11Texture2D> source;
    DWORD stream = 0, soundStream = 0;
};

// ---------------------------------------------------------------- putting them together

// The graphics card the screen is plugged into, so pictures never have to cross between two cards.
static ComPtr<ID3D11Device> DeviceFor(HMONITOR monitor, int card = -1) // card: a particular one, for tests
{
    ComPtr<IDXGIFactory1> factory;
    ComPtr<IDXGIAdapter1> adapter, chosen;
    check_hresult(CreateDXGIFactory1(IID_PPV_ARGS(&factory)));
    for (UINT a = 0; !chosen && factory->EnumAdapters1(a, &adapter) == S_OK; a++)
    {
        ComPtr<IDXGIOutput> output;
        for (UINT o = 0; adapter->EnumOutputs(o, &output) == S_OK; o++)
        {
            DXGI_OUTPUT_DESC desc;
            output->GetDesc(&desc);
            if (card < 0 && desc.Monitor == monitor) chosen = adapter;
            output.Reset();
        }
        if (card == (int)a) chosen = adapter;
        adapter.Reset();
    }
    ComPtr<ID3D11Device> device;
    check_hresult(D3D11CreateDevice(chosen.Get(), chosen ? D3D_DRIVER_TYPE_UNKNOWN : D3D_DRIVER_TYPE_HARDWARE, nullptr,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, nullptr));
    ComPtr<ID3D11Multithread> safe; // capture, conversion and encoding each use it from their own thread
    if (SUCCEEDED(device.As(&safe))) safe->SetMultithreadProtected(TRUE);
    return device;
}

void Recorder::Start(RECT area, int lines, bool pcSound, bool microphone, const wstring& path)
{
    Stop();
    problem = None;
    counts = Counts();
    written = 0;
    stop = false;
    running = true;
    thread = std::thread([=, this] { Work(area, lines, pcSound, microphone, path); running = false; });
}

void Recorder::Stop()
{
    stop = true;
    if (thread.joinable()) thread.join();
}

void Recorder::Work(RECT area, int lines, bool pcSound, bool microphone, wstring path)
{
    problem = NoGraphics;
    // Some editions of Windows ship without media support. These libraries load only here, never in the tray app.
    if (!LoadLibraryW(L"mfplat.dll") || !LoadLibraryW(L"mfreadwrite.dll") || !LoadLibraryW(L"d3d11.dll")) return;
    winrt::init_apartment();
    MFStartup(MF_VERSION);
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED); // no screen saver in the video
    HANDLE timer = CreateWaitableTimerExW(nullptr, nullptr, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
    if (!timer) timer = CreateWaitableTimerW(nullptr, FALSE, nullptr);
    {
        ScreenFeed feed;
        VideoWriter file;
        bool opened = false;
        // Sound starts first, so that none is missed at the beginning. If nothing chosen can be heard, the file gets no sound at all.
        const bool chosen[] = { pcSound, microphone };
        SoundSource* const sources[] = { &pc, &mic };
        for (int i = 0; i < 2; i++) { sources[i]->Want(chosen[i]); if (pcSound || microphone) sources[i]->Start(); }
        bool sound = false;
        for (int i = 0; i < 2; i++) if (chosen[i] && sources[i]->Ready(700)) sound = true;
        try
        {
            HMONITOR monitor = MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST);
            MONITORINFO info = { sizeof info };
            GetMonitorInfoW(monitor, &info);
            ComPtr<ID3D11Device> device = DeviceFor(monitor);
            ComPtr<ID3D11DeviceContext> context;
            device->GetImmediateContext(&context);
            feed.Open(device.Get(), context.Get(), monitor, Shift(area, -info.rcMonitor.left, -info.rcMonitor.top));
            bordered = feed.bordered;
            problem = NoEncoder;
            file.Open(device.Get(), context.Get(), path, W(area), H(area), lines, sound);
            opened = true;
            for (int i = 0; i < 400 && !feed.HasPicture() && !stop; i++) Sleep(5);

            problem = None;
            const int64_t start = Now(), settle = kSecond / 25; // work 40 ms behind, so a slot's picture has always arrived
            feed.BeginAt(start);
            for (SoundSource* s : sources) s->BeginAt(start);
            // Each picture has 800 frames of sound. They are written nine pictures later, when every packet has surely arrived.
            const int each = kSampleRate / kFramesPerSecond, lag = 9;
            auto hear = [&](int64_t slot)
            {
                std::vector<float> mixed(each * 2);
                std::vector<int16_t> pcm(each * 2);
                for (SoundSource* s : sources) s->track.MixInto(mixed.data(), each);
                for (int i = 0; i < each * 2; i++) pcm[i] = ToPcm(mixed[i]);
                file.WriteSound(pcm, slot * each);
            };
            int64_t end = INT64_MAX;
            for (int64_t slot = 0; slot < end; slot++)
            {
                int64_t due = start + SlotTime(slot) + settle, late = Now() - due;
                if (late < 0)
                {
                    LARGE_INTEGER wait;
                    wait.QuadPart = late;
                    SetWaitableTimer(timer, &wait, 0, nullptr, nullptr, FALSE);
                    WaitForSingleObject(timer, 200);
                }
                if (stop && end == INT64_MAX) end = std::max<int64_t>(slot + 1, (Now() - start) * kFramesPerSecond / kSecond);
                bool fresh;
                ID3D11Texture2D* picture = feed.PictureFor(slot, fresh);
                // Never let the clock slide. A computer too slow for this size loses single frames, not the timing.
                if (late > 6 * SlotTime(1) || !file.Write(picture, slot)) counts.skipped++;
                else
                {
                    counts.frames++;
                    if (!fresh) counts.repeated++;
                }
                if (sound && slot >= lag) hear(slot - lag);
                written = (int)slot + 1;
            }
            if (sound) // the last of it, so sound and picture end together
            {
                while (Now() < start + SlotTime(end + lag)) Sleep(5);
                for (int64_t slot = std::max<int64_t>(0, end - lag); slot < end; slot++) hear(slot);
            }
        }
        catch (const winrt::hresult_error& error)
        {
            if (problem == None) problem = WriteFailed;
            OutputDebugStringW(error.message().c_str());
        }
        feed.Close();
        soundMissing = false;
        for (int i = 0; i < 2; i++) { sources[i]->Stop(); soundMissing |= chosen[i] && sources[i]->Lost(); }
        try { if (opened) file.Close(); }
        catch (const winrt::hresult_error&) { if (problem == None) problem = WriteFailed; }
    }
    CloseHandle(timer);
    SetThreadExecutionState(ES_CONTINUOUS);
    MFShutdown();
    winrt::uninit_apartment();
}

#ifdef SNIPT_TESTS
// Pushes made-up scrolling pictures through the encoder in real time, to see what a graphics card can keep up with.
int EncodeTest(POINT onScreen, int w, int h, int lines, int seconds, const wchar_t* path)
{
    winrt::init_apartment();
    MFStartup(MF_VERSION);
    int skipped = 0, frames = 0;
    int64_t slowest = 0, begun = 0;
    try
    {
        HMONITOR monitor = MonitorFromPoint(onScreen, MONITOR_DEFAULTTONEAREST);
        ComPtr<ID3D11Device> device = DeviceFor(monitor, onScreen.x < 0 ? -onScreen.x - 1 : -1); // x = -1, -2...: card 0, 1...
        ComPtr<ID3D11DeviceContext> context;
        device->GetImmediateContext(&context);
        ComPtr<IDXGIDevice> dxgi;
        ComPtr<IDXGIAdapter> adapter;
        DXGI_ADAPTER_DESC card = {};
        device.As(&dxgi);
        dxgi->GetAdapter(&adapter);
        adapter->GetDesc(&card);

        // Something like a page of text over a gradient, twice as tall as the frame so it can scroll
        std::vector<Argb> page((size_t)w * h * 2);
        uint32_t seed = 9;
        for (int y = 0; y < h * 2; y++)
            for (int x = 0; x < w; x++)
            {
                seed = seed * 1664525u + 1013904223u;
                bool ink = y % 24 > 6 && y % 24 < 18 && (seed >> 28) < 6 && (x / 90 + y / 24) % 5;
                page[(size_t)y * w + x] = ink ? 0xFF202020 : 0xFF000000 | (200 + x * 50 / w) << 16 | (200 + y * 25 / h) << 8 | 230;
            }
        D3D11_TEXTURE2D_DESC desc = { (UINT)w, (UINT)h * 2, 1, 1, DXGI_FORMAT_B8G8R8A8_UNORM, { 1, 0 }, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE };
        D3D11_SUBRESOURCE_DATA data = { page.data(), (UINT)w * 4 };
        ComPtr<ID3D11Texture2D> tall, picture;
        check_hresult(device->CreateTexture2D(&desc, &data, &tall));
        desc.Height = h;
        desc.BindFlags = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
        check_hresult(device->CreateTexture2D(&desc, nullptr, &picture));
        VideoWriter file;
        file.Open(device.Get(), context.Get(), path, w, h, lines);
        begun = Now();
        for (int64_t slot = 0; slot < seconds * kFramesPerSecond; slot++)
        {
            while (Now() < begun + SlotTime(slot)) Sleep(0);
            int64_t t = Now();
            UINT top = (UINT)(slot * 8 % h);
            D3D11_BOX part = { 0, top, 0, (UINT)w, top + h, 1 };
            context->CopySubresourceRegion(picture.Get(), 0, 0, 0, 0, tall.Get(), 0, &part);
            if (t > begun + SlotTime(slot + 6) || !file.Write(picture.Get(), slot)) skipped++;
            else frames++;
            slowest = std::max(slowest, Now() - t);
        }
        file.Close();
        wprintf(L"%s %dx%d as %dp: %d frames, %d skipped, slowest frame %.1f ms, target %.0f Mbps\n", card.Description, w, h, lines,
            frames, skipped, slowest / 10000.0, VideoBitrate(VideoSize(w, h, lines)) / 1e6);
    }
    catch (const winrt::hresult_error& e) { wprintf(L"%dx%d failed: %08X %s\n", w, h, (unsigned)e.code(), e.message().c_str()); return 1; }
    MFShutdown();
    return skipped ? 1 : 0;
}
#endif
