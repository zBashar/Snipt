#include "sound.h"
#include "snipt.h"
#include <audioclient.h>
#include <mmdeviceapi.h>

// ---------------------------------------------------------------- placing sound in time

void SoundTrack::Reset()
{
    std::lock_guard<std::mutex> hold(lock);
    std::fill(ring.begin(), ring.end(), 0.f);
    read = next = 0;
    early = 0;
    drift = 0;
    fresh = true;
}

void SoundTrack::Add(const float* samples, int frames, int64_t at, int missing)
{
    const int64_t jump = kSampleRate / 20; // 50 ms
    const double slack = kSampleRate / 250.0; // 4 ms
    std::lock_guard<std::mutex> hold(lock);
    // A hole is left as it is, silent, so what follows stays in place. The time stamps, good to 10 ms, must tell the same story.
    if (!fresh && missing > 0 && llabs(at - next - missing) <= kSampleRate / 100) next += missing;
    int64_t off = at - next;
    int from = 0, adjust = 0;
    if (fresh || off > jump) { next = at; drift = 0; } // the PC was silent before this
    else if (off < -jump)
    {
        // Already have this part. But if that keeps happening, the mistake is here and not in the packets: believe them again.
        if (++early > 10) next = at;
        else from = (int)std::min<int64_t>(frames, -off);
        drift = 0;
    }
    else
    {
        // Time stamps wobble by several milliseconds from packet to packet. Only their average says anything. When the device's
        // clock runs slow or fast, one frame more or less per packet makes up for it, which nobody can hear.
        drift += (off - drift) / 32;
        adjust = drift > slack ? 1 : drift < -slack ? -1 : 0;
    }
    if (next < read) { from = (int)std::min<int64_t>(frames, std::max<int64_t>(from, read - next)); next = read; } // too late to use
    if (off >= -jump || early > 10) early = 0;
    fresh = false;
    auto put = [&](int i)
    {
        if (next - read < Capacity)
        {
            float* to = &ring[(size_t)(next % Capacity) * 2];
            to[0] = samples ? samples[i * 2] : 0;
            to[1] = samples ? samples[i * 2 + 1] : 0;
        }
        next++;
    };
    if (from < frames && adjust > 0) put(from);
    if (adjust < 0) from++;
    for (int i = from; i < frames; i++) put(i);
}

int64_t SoundTrack::Expected()
{
    std::lock_guard<std::mutex> hold(lock);
    return next;
}

void SoundTrack::MixInto(float* out, int frames)
{
    std::lock_guard<std::mutex> hold(lock);
    for (int i = 0; i < frames; i++, read++)
    {
        float* from = &ring[(size_t)(read % Capacity) * 2];
        out[i * 2] += from[0];
        out[i * 2 + 1] += from[1];
        from[0] = from[1] = 0; // whatever is not filled again stays silent
    }
}

int HoleFinder::Before(uint64_t position, int frames)
{
    int missing = 0;
    if (previousFrames > 0 && position > previous)
    {
        const double now = (double)(position - previous) / previousFrames;
        const int known = std::min(seen, Memory);
        if (known >= 3)
        {
            double sorted[Memory];
            std::copy(steps, steps + known, sorted);
            std::nth_element(sorted, sorted + known / 2, sorted + known);
            const double lost = (position - previous) / sorted[known / 2] - previousFrames;
            if (lost > previousFrames / 2.0 && lost < kSampleRate) missing = (int)lround(lost);
        }
        steps[seen++ % Memory] = now;
    }
    previous = position;
    previousFrames = frames;
    return missing;
}

int16_t ToPcm(float s)
{
    float size = fabsf(s);
    if (size > 0.8f) s = copysignf(0.8f + 0.2f * tanhf((size - 0.8f) / 0.2f), s);
    return (int16_t)lrintf(s * 32767);
}

// ---------------------------------------------------------------- devices

#ifdef SNIPT_TESTS
bool pretendMic = false; // the microphone channel hears the PC instead, so tests never listen to a room
#endif

struct Device
{
    ComPtr<IMMDeviceEnumerator> all;
    ComPtr<IAudioClient> client;
    ComPtr<IAudioCaptureClient> packets;
    wstring id;

    static wstring IdOf(IMMDevice* device)
    {
        PWSTR text = nullptr;
        wstring id;
        if (device && SUCCEEDED(device->GetId(&text)) && text) id = text;
        CoTaskMemFree(text);
        return id;
    }

    // The console role, not the communications one: that would make Windows turn other programs down.
    ComPtr<IMMDevice> Default(Source source)
    {
        ComPtr<IMMDevice> device;
#ifdef SNIPT_TESTS
        if (pretendMic) source = Source::Pc;
#endif
        if (!all) CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_ALL, IID_PPV_ARGS(&all));
        if (all) all->GetDefaultAudioEndpoint(source == Source::Pc ? eRender : eCapture, eConsole, &device);
        return device;
    }

    HRESULT Open(Source source, bool listen)
    {
        Close();
#ifdef SNIPT_TESTS
        if (pretendMic) source = Source::Pc;
#endif
        ComPtr<IMMDevice> device = Default(source);
        if (!device) return E_NOTFOUND;
        HRESULT result = device->Activate(__uuidof(IAudioClient), CLSCTX_ALL, nullptr, (void**)client.ReleaseAndGetAddressOf());
        if (FAILED(result)) return result;
        // Windows converts every device to this one format, so a mono microphone or a surround system needs no special care.
        WAVEFORMATEX format = {};
        format.wFormatTag = WAVE_FORMAT_IEEE_FLOAT;
        format.nChannels = 2;
        format.nSamplesPerSec = kSampleRate;
        format.wBitsPerSample = 32;
        format.nBlockAlign = 8;
        format.nAvgBytesPerSec = kSampleRate * 8;
        DWORD flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if (source == Source::Pc) flags |= AUDCLNT_STREAMFLAGS_LOOPBACK; // hear what is being played
        result = client->Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2000000 /* 200 ms */, 0, &format, nullptr);
        if (SUCCEEDED(result)) result = client->GetService(IID_PPV_ARGS(&packets));
        if (SUCCEEDED(result) && listen) result = client->Start();
        if (FAILED(result)) { Close(); return result; }
        id = IdOf(device.Get());
        return S_OK;
    }

    void Close()
    {
        if (client) client->Stop();
        packets.Reset();
        client.Reset();
        id.clear();
    }
};

SoundProblem ProbeSound(Source source)
{
    HRESULT started = CoInitializeEx(nullptr, COINIT_MULTITHREADED), result;
    {
        Device device;
        result = device.Open(source, false);
        device.Close();
    }
    if (SUCCEEDED(started)) CoUninitialize();
    return SUCCEEDED(result) ? SoundProblem::None : result == E_ACCESSDENIED ? SoundProblem::Blocked : SoundProblem::Missing;
}

void SoundSource::Start()
{
    Stop();
    stop = opened = lost = false;
    begin = 0;
    track.Reset();
    thread = std::thread([this] { Work(); });
}

void SoundSource::Stop()
{
    stop = true;
    if (thread.joinable()) thread.join();
}

bool SoundSource::Ready(int milliseconds)
{
    for (; milliseconds > 0 && !opened; milliseconds -= 5) Sleep(5);
    return opened;
}

void SoundSource::Work()
{
    CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    {
        Device device;
        ULONGLONG tryAt = 0, lookAt = 0;
        HoleFinder holes;
        for (; !stop; Sleep(5))
        {
            if (!wanted) { if (device.client) device.Close(); opened = false; continue; }
            ULONGLONG now = GetTickCount64();
            if (!device.client)
            {
                if (now < tryAt) continue;
                tryAt = now + 500;
                lookAt = now + 1000;
                opened = SUCCEEDED(device.Open(source, true));
                holes.Reset();
                if (!opened) { lost = true; continue; }
            }
            UINT32 waiting = 0;
            HRESULT result = S_OK;
            while (SUCCEEDED(result = device.packets->GetNextPacketSize(&waiting)) && waiting)
            {
                BYTE* data = nullptr;
                UINT32 frames = 0;
                DWORD flags = 0;
                UINT64 position = 0, heard = 0; // heard: the moment of the first frame, on the same clock as the pictures
                if (FAILED(result = device.packets->GetBuffer(&data, &frames, &flags, &position, &heard))) break;
                const int missing = holes.Before(position, (int)frames);
                if (const int64_t zero = begin)
                {
                    const bool timed = heard && !(flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR);
                    const int64_t at = timed ? ((int64_t)heard - zero) * kSampleRate / 10000000 : track.Expected();
                    track.Add(flags & AUDCLNT_BUFFERFLAGS_SILENT ? nullptr : (const float*)data, (int)frames, at, missing);
                }
                device.packets->ReleaseBuffer(frames);
            }
            // Unplugged, or the user picked another output: carry on with whatever is the default now.
            if (FAILED(result)) { device.Close(); opened = false; tryAt = 0; }
            else if (now >= lookAt)
            {
                lookAt = now + 1000;
                wstring current = Device::IdOf(device.Default(source).Get());
                if (!current.empty() && current != device.id) { device.Close(); opened = false; tryAt = 0; }
            }
        }
        device.Close();
    }
    CoUninitialize();
}
