// snipt-tests.exe record x y width height seconds lines out.mp4
// Puts a small window on screen that changes on every refresh of the monitor and films only that window. Each picture
// carries its own number as a row of black and white blocks, so the file itself shows which picture landed in each frame.
#include "../src/video.h"
#include <cstdio>
#include <audioclient.h>
#include <dwmapi.h>
#include <mmdeviceapi.h>

static std::atomic<bool> animating;
static std::atomic<int> painted;

static DWORD WINAPI Animate(void* where)
{
    RECT r = *(RECT*)where;
    HWND hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, L"STATIC", L"", WS_POPUP,
        r.left, r.top, W(r), H(r), nullptr, nullptr, nullptr, nullptr);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    HDC window = GetDC(hwnd), memory = CreateCompatibleDC(window);
    HBITMAP bitmap = CreateCompatibleBitmap(window, W(r), H(r));
    SelectObject(memory, bitmap);
    HBRUSH orange = CreateSolidBrush(RGB(0xFF, 0x4A, 0x1C));
    while (animating)
    {
        MSG msg;
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&msg);
        int n = painted;
        RECT all = Box(0, 0, W(r), H(r));
        FillRect(memory, &all, (HBRUSH)GetStockObject(GRAY_BRUSH));
        int size = W(r) / 18;
        for (int bit = 0; bit < 16; bit++)
        {
            RECT block = Box(size * (bit + 1), 0, size, H(r) / 2);
            FillRect(memory, &block, (HBRUSH)GetStockObject((n >> bit) & 1 ? WHITE_BRUSH : BLACK_BRUSH));
        }
        RECT ball = Box(n * 3 % std::max(1, W(r) - 40), H(r) * 5 / 8, 40, H(r) / 4);
        FillRect(memory, &ball, orange);
        BitBlt(window, 0, 0, W(r), H(r), memory, 0, 0, SRCCOPY);
        GdiFlush();
        DwmFlush();
        painted++;
    }
    DeleteObject(orange);
    DeleteDC(memory);
    DeleteObject(bitmap);
    ReleaseDC(hwnd, window);
    DestroyWindow(hwnd);
    return 0;
}

// snipt-tests.exe animate x y width height seconds: just the moving window, for filming with the app itself
int AnimateTest(wchar_t** a)
{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    RECT area = Box(_wtoi(a[0]), _wtoi(a[1]), _wtoi(a[2]), _wtoi(a[3]));
    animating = true;
    HANDLE window = CreateThread(nullptr, 0, Animate, &area, 0, nullptr);
    Sleep(_wtoi(a[4]) * 1000);
    animating = false;
    WaitForSingleObject(window, 2000);
    return 0;
}

int RecordTest(wchar_t** a)
{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    RECT area = VideoArea(Box(_wtoi(a[0]), _wtoi(a[1]), _wtoi(a[2]), _wtoi(a[3])), Screens());
    const int seconds = _wtoi(a[4]), lines = _wtoi(a[5]);
    animating = true;
    HANDLE window = CreateThread(nullptr, 0, Animate, &area, 0, nullptr);
    // Green, sitting on the picture, and excluded from capture like the recording bar. It must not be in the file.
    HWND bar = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, L"STATIC", L"", WS_POPUP,
        area.left + W(area) / 4, area.bottom - H(area) / 10, W(area) / 2, H(area) / 12, nullptr, nullptr, nullptr, nullptr);
    SetWindowDisplayAffinity(bar, WDA_EXCLUDEFROMCAPTURE);
    ShowWindow(bar, SW_SHOWNOACTIVATE);
    SetWindowPos(bar, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    HDC paint = GetDC(bar);
    RECT all = Box(0, 0, W(area), H(area));
    HBRUSH green = CreateSolidBrush(RGB(0, 255, 0));
    FillRect(paint, &all, green);
    DeleteObject(green);
    ReleaseDC(bar, paint);
    Sleep(400);
    Recorder recorder;
    int before = painted;
    ULONGLONG start = GetTickCount64();
    recorder.Start(area, lines, a[7] && !wcscmp(a[7], L"sound"), false, a[6]);
    while (recorder.Running() && recorder.Seconds() < 0.02) Sleep(5);
    ULONGLONG ready = GetTickCount64() - start;
    Sleep(seconds * 1000);
    // Windows' yellow frame would sit on the outermost pixels of the monitor. Count them there; nothing is kept.
    Screen screen = ScreenAt(Screens(), { area.left, area.top });
    int yellow = 0;
    if (ImageRef edge = GrabScreen(Box(screen.bounds.left, screen.bounds.top + 200, 4, 800)))
        for (int i = 0; i < edge->w * edge->h; i++)
        {
            Argb p = edge->px[i];
            yellow += ((p >> 16) & 255) > 200 && ((p >> 8) & 255) > 140 && (p & 255) < 90;
        }
    printf("border asked for by Windows: %s, yellow pixels on the screen edge: %d\n", recorder.bordered ? "yes" : "no", yellow);
    int pictures = painted - before;
    ULONGLONG stopping = GetTickCount64();
    recorder.Stop();
    stopping = GetTickCount64() - stopping;
    animating = false;
    DestroyWindow(bar);
    WaitForSingleObject(window, 2000);
    printf("%dx%d as %dp: problem %d, %d frames written, %d repeated, %d skipped, started in %llu ms, finished in %llu ms, %d pictures shown\n",
        W(area), H(area), lines, recorder.problem, recorder.counts.frames, recorder.counts.repeated, recorder.counts.skipped, ready, stopping, pictures);
    return recorder.problem || recorder.counts.skipped ? 1 : 0;
}

// ---------------------------------------------------------------- does the sound line up with the picture?

static std::atomic<int64_t> flashAt;
static std::atomic<bool> playing;

static int64_t Clock()
{
    LARGE_INTEGER count, rate;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&rate);
    return (int64_t)((double)count.QuadPart * 1e7 / rate.QuadPart);
}

// A window that turns from black to white at the moment the tone is heard.
static DWORD WINAPI Flash(void* where)
{
    RECT r = *(RECT*)where;
    HWND hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, L"STATIC", L"", WS_POPUP,
        r.left, r.top, W(r), H(r), nullptr, nullptr, nullptr, nullptr);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    HDC dc = GetDC(hwnd);
    RECT all = Box(0, 0, W(r), H(r));
    while (animating)
    {
        int64_t since = Clock() - flashAt;
        FillRect(dc, &all, (HBRUSH)GetStockObject(flashAt && since >= 0 && since < 1500000 ? WHITE_BRUSH : BLACK_BRUSH));
        GdiFlush();
        DwmFlush();
    }
    ReleaseDC(hwnd, dc);
    DestroyWindow(hwnd);
    return 0;
}

// Once a second, 150 ms of 15 kHz at one percent of full volume: next to inaudible, but easy to find in the file.
static DWORD WINAPI Beep(void*)
{
    CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    ComPtr<IMMDeviceEnumerator> all;
    ComPtr<IMMDevice> device;
    ComPtr<IAudioClient> client;
    ComPtr<IAudioRenderClient> out;
    ComPtr<IAudioClock> clock;
    WAVEFORMATEX format = { WAVE_FORMAT_IEEE_FLOAT, 2, 48000, 48000 * 8, 8, 32, 0 };
    CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_ALL, IID_PPV_ARGS(&all));
    if (!all || FAILED(all->GetDefaultAudioEndpoint(eRender, eConsole, &device))) return 1;
    device->Activate(__uuidof(IAudioClient), CLSCTX_ALL, nullptr, (void**)client.GetAddressOf());
    if (FAILED(client->Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 1000000, 0, &format, nullptr))) return 1;
    client->GetService(IID_PPV_ARGS(&out));
    client->GetService(IID_PPV_ARGS(&clock));
    UINT32 size = 0, padding = 0;
    client->GetBufferSize(&size);
    client->Start();
    int64_t sent = 0, burst = 48000;
    for (; playing; Sleep(5))
    {
        client->GetCurrentPadding(&padding);
        UINT32 room = size - padding;
        BYTE* data = nullptr;
        if (!room || FAILED(out->GetBuffer(room, &data))) continue;
        for (UINT32 i = 0; i < room; i++, sent++)
        {
            if (sent > burst + 7200) burst += 48000;
            float v = sent >= burst && sent < burst + 7200 ? 0.01f * sinf((float)((sent % 48000) * 2 * 3.14159265358979 * 15000 / 48000)) : 0;
            ((float*)data)[i * 2] = ((float*)data)[i * 2 + 1] = v;
        }
        out->ReleaseBuffer(room, 0);
        UINT64 position = 0, when = 0, rate = 1;
        clock->GetFrequency(&rate);
        if (SUCCEEDED(clock->GetPosition(&position, &when)) && position) // when the start of the next burst will be heard
        {
            double now = (double)position / rate, next = burst / 48000.0;
            if (next > now) flashAt = (int64_t)when + (int64_t)((next - now) * 1e7);
        }
    }
    client->Stop();
    CoUninitialize();
    return 0;
}

// snipt-tests.exe sync x y width height seconds out.mp4 [nosound]
int SyncTest(wchar_t** a)
{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    RECT area = VideoArea(Box(_wtoi(a[0]), _wtoi(a[1]), _wtoi(a[2]), _wtoi(a[3])), Screens());
    animating = playing = true;
    HANDLE threads[] = { CreateThread(nullptr, 0, Flash, &area, 0, nullptr), CreateThread(nullptr, 0, Beep, nullptr, 0, nullptr) };
    Sleep(300);
    Recorder recorder;
    recorder.Start(area, 1080, !a[6], false, a[5]);
    Sleep(_wtoi(a[4]) * 1000);
    recorder.Stop();
    animating = playing = false;
    WaitForMultipleObjects(2, threads, TRUE, 3000);
    printf("problem %d, %d frames, %d skipped, sound missing: %s\n", recorder.problem, recorder.counts.frames, recorder.counts.skipped, recorder.soundMissing ? "yes" : "no");
    return recorder.problem || recorder.counts.skipped ? 1 : 0;
}

// snipt-tests.exe packets seconds: what the loopback device really hands over, and when. Nothing is kept.
int PacketTest(int seconds)
{
    playing = true;
    HANDLE beep = CreateThread(nullptr, 0, Beep, nullptr, 0, nullptr);
    CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    ComPtr<IMMDeviceEnumerator> all;
    ComPtr<IMMDevice> device;
    ComPtr<IAudioClient> client;
    ComPtr<IAudioCaptureClient> in;
    WAVEFORMATEX format = { WAVE_FORMAT_IEEE_FLOAT, 2, 48000, 48000 * 8, 8, 32, 0 }, *mix = nullptr;
    CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_ALL, IID_PPV_ARGS(&all));
    all->GetDefaultAudioEndpoint(eRender, eConsole, &device);
    device->Activate(__uuidof(IAudioClient), CLSCTX_ALL, nullptr, (void**)client.GetAddressOf());
    client->GetMixFormat(&mix);
    client->Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 2000000, 0, &format, nullptr);
    client->GetService(IID_PPV_ARGS(&in));
    REFERENCE_TIME latency = 0, period = 0, least = 0;
    client->GetStreamLatency(&latency);
    client->GetDevicePeriod(&period, &least);
    printf("mix format %u Hz, %u channels; stream latency %.1f ms, period %.1f ms\n", mix->nSamplesPerSec, mix->nChannels, latency / 1e4, period / 1e4);
    client->Start();
    int64_t first = 0, total = 0;
    int packets = 0;
    HoleFinder holes;
    double low = 1e9, high = -1e9;
    wstring notes; // printed at the end, because printing can itself hold things up
    wchar_t line[200];
    for (int64_t end = Clock() + seconds * 10000000ll; Clock() < end; Sleep(5))
    {
        UINT32 waiting = 0;
        while (SUCCEEDED(in->GetNextPacketSize(&waiting)) && waiting)
        {
            BYTE* data; UINT32 frames; DWORD flags; UINT64 position, qpc;
            if (FAILED(in->GetBuffer(&data, &frames, &flags, &position, &qpc))) break;
            if (!first) first = qpc;
            int missing = holes.Before(position, (int)frames);
            if (packets && (flags & ~AUDCLNT_BUFFERFLAGS_SILENT || missing))
            {
                swprintf_s(line, L"  at %.0f ms: flags %lu, %d frames missing by the device's count, stamps are %.1f ms on\n", ((int64_t)qpc - first) / 1e4, flags, missing, ((int64_t)qpc - first) / 1e4 - total / 48.0);
                notes += line;
                total += missing;
            }
            double wobble = ((int64_t)qpc - first) / 1e4 - total / 48.0;
            low = std::min(low, wobble); high = std::max(high, wobble);
            total += frames; packets++;
            in->ReleaseBuffer(frames);
        }
    }
    wprintf(L"%s", notes.c_str());
    printf("%d packets; time stamps wobble %.2f to %.2f ms around the frame numbers\n", packets, low, high);
    playing = false;
    WaitForSingleObject(beep, 1000);
    CoTaskMemFree(mix);
    return 0;
}

// snipt-tests.exe beep seconds: only the quiet tone, for the app itself to record
int BeepTest(int seconds)
{
    playing = true;
    HANDLE beep = CreateThread(nullptr, 0, Beep, nullptr, 0, nullptr);
    Sleep(seconds * 1000);
    playing = false;
    WaitForSingleObject(beep, 1000);
    return 0;
}

// snipt-tests.exe sources x y width height folder: both channels, with the tone standing in for a voice
extern bool pretendMic; // sound.cpp
int SourcesTest(wchar_t** a)
{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    RECT area = VideoArea(Box(_wtoi(a[0]), _wtoi(a[1]), _wtoi(a[2]), _wtoi(a[3])), Screens());
    pretendMic = animating = playing = true;
    HANDLE threads[] = { CreateThread(nullptr, 0, Animate, &area, 0, nullptr), CreateThread(nullptr, 0, Beep, nullptr, 0, nullptr) };
    Sleep(300);
    struct { const wchar_t* name; bool pc, mic; int later; } runs[] = { { L"mic", false, true, 0 }, { L"both", true, true, 0 }, { L"mic-joins-later", true, false, 2500 } };
    int bad = 0;
    for (auto& run : runs)
    {
        Recorder recorder;
        recorder.Start(area, 1080, run.pc, run.mic, wstring(a[4]) + L"\\src-" + run.name + L".mp4");
        Sleep(run.later ? run.later : 3500);
        if (run.later) { recorder.Hear(Source::Mic, true); Sleep(3000); }
        recorder.Stop();
        wprintf(L"%s: problem %d, %d frames, %d skipped, sound missing: %s\n", run.name, recorder.problem, recorder.counts.frames, recorder.counts.skipped, recorder.soundMissing ? L"yes" : L"no");
        bad += recorder.problem || recorder.counts.skipped || recorder.soundMissing;
    }
    animating = playing = false;
    WaitForMultipleObjects(2, threads, TRUE, 3000);
    return bad;
}

// snipt-tests.exe unseen x y: does a screenshot leave out a window that asks to be left out? Shows a small green square briefly.
int UnseenTest(int x, int y)
{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    int seen[2] = {}, listed[2] = {};
    for (int hidden = 0; hidden < 2; hidden++)
    {
        HWND hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, L"STATIC", L"", WS_POPUP, x, y, 60, 60, nullptr, nullptr, nullptr, nullptr);
        if (hidden) SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        HDC dc = GetDC(hwnd);
        RECT all = Box(0, 0, 60, 60);
        HBRUSH green = CreateSolidBrush(RGB(1, 254, 3));
        FillRect(dc, &all, green);
        DeleteObject(green);
        ReleaseDC(hwnd, dc);
        GdiFlush();
        for (int i = 0; i < 8; i++) DwmFlush();
        if (ImageRef shot = GrabScreen(Box(x, y, 60, 60)))
            for (int i = 0; i < 3600; i++) seen[hidden] += (shot->px[i] & 0xFFFFFF) == 0x01FE03;
        for (auto& w : VisibleWindows()) listed[hidden] += w.bounds.left == x && w.bounds.top == y && W(w.bounds) == 60;
        DestroyWindow(hwnd);
    }
    printf("green pixels in the screenshot: ordinary window %d, excluded window %d; offered as a window to click: %d and %d\n", seen[0], seen[1], listed[0], listed[1]);
    return seen[0] == 3600 && seen[1] == 0 ? 0 : 1;
}

// snipt-tests.exe capture: does the way screens with HDR on are read give the same picture as the ordinary way, on an ordinary screen?
int CaptureTest()
{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    const Screen screen = ScreenAt(Screens(), { 0, 0 });
    ULONGLONG start = GetTickCount64();
    ImageRef usual = GrabScreen(screen.bounds);
    ULONGLONG between = GetTickCount64();
    ImageRef other = GrabByCapture(MonitorFromPoint({ screen.bounds.left, screen.bounds.top }, MONITOR_DEFAULTTONEAREST));
    ULONGLONG end = GetTickCount64();
    if (!usual) { printf("capture: no screen to read here\n"); return 0; }
    if (!other) { printf("capture: this Windows cannot read the screen that way; screenshots stay as they were\n"); return 0; }
    size_t same = 0, count = (size_t)usual->w * usual->h;
    if (other->w == usual->w && other->h == usual->h)
        for (size_t i = 0; i < count; i++)
        {
            Argb a = usual->px[i], b = other->px[i];
            same += abs((int)(a >> 16 & 255) - (int)(b >> 16 & 255)) < 3 && abs((int)(a >> 8 & 255) - (int)(b >> 8 & 255)) < 3 && abs((int)(a & 255) - (int)(b & 255)) < 3;
        }
    printf("capture: %d x %d against %d x %d, %.2f%% of the pixels the same, %llu ms the usual way, %llu ms this way\n",
        usual->w, usual->h, other->w, other->h, same * 100.0 / count, between - start, end - between);
    return same >= count * 98 / 100 ? 0 : 1;
}
