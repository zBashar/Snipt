#include "gif.h"
#include "popups.h"
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <thread>

// ---------------------------------------------------------------- the file

static void Word(std::vector<uint8_t>& out, int v) { out.push_back((uint8_t)v); out.push_back((uint8_t)(v >> 8)); }

bool GifWriter::Open(const wstring& path, int width, int height)
{
    file = CreateFileW(path.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) return false;
    w = width;
    h = height;
    fine = true;
    drawn.assign((size_t)w * h, 0);
    const char head[] = "GIF89a", again[] = "\x21\xFF\x0BNETSCAPE2.0\x03\x01"; // repeats for ever
    out.insert(out.end(), head, head + 6);
    Word(out, w);
    Word(out, h);
    out.insert(out.end(), { 0x70, 0, 0 });
    out.insert(out.end(), again, again + 16);
    out.insert(out.end(), { 0, 0, 0 });
    return true;
}

void GifWriter::Flush(bool all)
{
    if (!all && out.size() < (1 << 20)) return;
    DWORD written = 0;
    fine = fine && (out.empty() || (WriteFile(file, out.data(), (DWORD)out.size(), &written, nullptr) && written == out.size()));
    bytes += out.size();
    out.clear();
}

void GifWriter::Release()
{
    if (held.empty()) return;
    held[heldWait] = (uint8_t)wait;
    held[heldWait + 1] = (uint8_t)(wait >> 8);
    out.insert(out.end(), held.begin(), held.end());
    held.clear();
    Flush(false);
}

bool GifWriter::Close()
{
    if (file == INVALID_HANDLE_VALUE) return fine;
    Release();
    out.push_back(0x3B);
    Flush(true);
    CloseHandle(file);
    file = INVALID_HANDLE_VALUE;
    return fine;
}

bool GifWriter::Add(const Argb* picture, int hundredths)
{
    if (file == INVALID_HANDLE_VALUE) return false;
    // Video leaves a faint shimmer on a still screen. Differences nobody can see are left out, measured from what is
    // really showing, so they cannot add up.
    const int slack = 7;
    std::vector<uint8_t> changed((size_t)w * h);
    RECT area = { w, h, 0, 0 };
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
        {
            const size_t i = (size_t)y * w + x;
            const Argb a = picture[i], b = drawn[i];
            if (!first && abs((int)(a >> 16 & 255) - (int)(b >> 16 & 255)) <= slack && abs((int)(a >> 8 & 255) - (int)(b >> 8 & 255)) <= slack && abs((int)(a & 255) - (int)(b & 255)) <= slack) continue;
            changed[i] = 1;
            drawn[i] = a;
            area = { std::min<LONG>(area.left, x), std::min<LONG>(area.top, y), std::max<LONG>(area.right, x + 1), std::max<LONG>(area.bottom, y + 1) };
        }
    if (Empty(area)) { wait += hundredths; return fine; }
    Release();
    wait = hundredths;
    first = false;
    Encode(picture, area, changed);
    return fine;
}

void GifWriter::Encode(const Argb* picture, RECT area, const std::vector<uint8_t>& changed)
{
    // Colours are counted in 32 steps of red, green and blue, then split into 255 groups where they differ most.
    struct Bin { uint32_t count, r, g, b; };
    static thread_local std::vector<Bin> bins;
    bins.assign(32768, {});
    auto bin = [](Argb p) { return (int)((p >> 9 & 0x7C00) | (p >> 6 & 0x3E0) | (p >> 3 & 0x1F)); };
    for (int y = area.top; y < area.bottom; y++)
        for (int x = area.left; x < area.right; x++)
        {
            const size_t i = (size_t)y * w + x;
            if (!changed[i]) continue;
            const Argb p = picture[i];
            Bin& b = bins[bin(p)];
            b.count++; b.r += p >> 16 & 255; b.g += p >> 8 & 255; b.b += p & 255;
        }
    struct Colour { int at; uint8_t c[3]; uint32_t count; };
    std::vector<Colour> colours;
    for (int i = 0; i < 32768; i++)
        if (const Bin& b = bins[i]; b.count) colours.push_back({ i, { (uint8_t)(b.r / b.count), (uint8_t)(b.g / b.count), (uint8_t)(b.b / b.count) }, b.count });
    struct Group { int from, to, axis; double worth; };
    auto measure = [&](int from, int to)
    {
        Group g = { from, to, 0, 0 };
        for (int axis = 0; axis < 3; axis++)
        {
            double n = 0, sum = 0, squares = 0;
            for (int i = from; i < to; i++) { const double v = colours[i].c[axis], k = colours[i].count; n += k; sum += v * k; squares += v * v * k; }
            const double worth = (squares - sum * sum / n) * (axis == 1 ? 1.4 : axis == 0 ? 1.1 : 0.7);
            if (worth > g.worth) { g.worth = worth; g.axis = axis; }
        }
        // Small areas in a colour of their own, a red dot or a link, must not drown in large ones
        double all = 0;
        for (int i = from; i < to; i++) all += colours[i].count;
        g.worth /= sqrt(all);
        return g;
    };
    std::vector<Group> groups = { measure(0, (int)colours.size()) };
    while (groups.size() < 255)
    {
        auto widest = std::max_element(groups.begin(), groups.end(), [](const Group& a, const Group& b) { return a.worth < b.worth; });
        if (widest->to - widest->from < 2 || widest->worth <= 0) break;
        const Group g = *widest;
        std::sort(colours.begin() + g.from, colours.begin() + g.to, [&](const Colour& a, const Colour& b) { return a.c[g.axis] < b.c[g.axis]; });
        double n = 0, sum = 0;
        for (int i = g.from; i < g.to; i++) { n += colours[i].count; sum += (double)colours[i].c[g.axis] * colours[i].count; }
        int middle = g.from + 1;
        while (middle < g.to - 1 && colours[middle].c[g.axis] <= sum / n) middle++;
        *widest = measure(g.from, middle);
        groups.push_back(measure(middle, g.to));
    }
    static thread_local std::vector<uint8_t> index;
    index.assign(32768, 0);
    const int count = (int)groups.size(), clear = count; // clear: leave what was there
    int depth = 2;
    while ((1 << depth) < count + 1) depth++;
    std::vector<uint8_t> table((size_t)3 << depth);
    for (int k = 0; k < count; k++)
    {
        uint64_t n = 0, sum[3] = {};
        for (int i = groups[k].from; i < groups[k].to; i++)
        {
            const Bin& b = bins[colours[i].at];
            n += b.count; sum[0] += b.r; sum[1] += b.g; sum[2] += b.b;
            index[colours[i].at] = (uint8_t)k;
        }
        for (int c = 0; c < 3; c++) table[(size_t)k * 3 + c] = (uint8_t)((sum[c] + n / 2) / n);
    }

    held.clear();
    held.insert(held.end(), { 0x21, 0xF9, 4, 0x05 }); // stays in place, and one index is see-through
    heldWait = held.size();
    Word(held, 0);
    held.insert(held.end(), { (uint8_t)clear, 0, 0x2C });
    Word(held, area.left);
    Word(held, area.top);
    Word(held, W(area));
    Word(held, H(area));
    held.push_back((uint8_t)(0x80 | (depth - 1)));
    held.insert(held.end(), table.begin(), table.end());

    // LZW: repeats become single codes, and the codes grow a bit longer as more of them are known
    held.push_back((uint8_t)depth);
    const int restart = 1 << depth, end = restart + 1;
    static thread_local std::vector<int> keys, codes;
    keys.assign(16384, -1);
    codes.resize(16384);
    uint32_t buffer = 0;
    int filled = 0, bits = depth + 1, next = end + 1;
    size_t block = held.size();
    held.push_back(0);
    auto byte = [&](uint8_t v)
    {
        if (held.size() - block == 256) { held[block] = 255; block = held.size(); held.push_back(0); }
        held.push_back(v);
    };
    auto put = [&](int code)
    {
        buffer |= (uint32_t)code << filled;
        filled += bits;
        for (; filled >= 8; filled -= 8, buffer >>= 8) byte((uint8_t)buffer);
    };
    put(restart);
    int prefix = -1;
    for (int y = area.top; y < area.bottom; y++)
        for (int x = area.left; x < area.right; x++)
        {
            const size_t i = (size_t)y * w + x;
            const int v = changed[i] ? index[bin(picture[i])] : clear;
            if (prefix < 0) { prefix = v; continue; }
            const int key = prefix << 8 | v;
            uint32_t slot = (uint32_t)key * 2654435761u >> 18;
            while (keys[slot] != -1 && keys[slot] != key) slot = (slot + 1) & 16383;
            if (keys[slot] == key) { prefix = codes[slot]; continue; }
            put(prefix);
            prefix = v;
            if (next < 4096)
            {
                if (next == (1 << bits)) bits++;
                keys[slot] = key;
                codes[slot] = next++;
            }
            else
            {
                put(restart);
                keys.assign(16384, -1);
                bits = depth + 1;
                next = end + 1;
            }
        }
    put(prefix);
    if (next == (1 << bits) && bits < 12) bits++;
    put(end);
    if (filled) byte((uint8_t)buffer);
    held[block] = (uint8_t)(held.size() - block - 1);
    if (held[block]) held.push_back(0);
}

// ---------------------------------------------------------------- from a recording

#ifdef SNIPT_TESTS
bool pretendNoMedia = false;
#endif

bool HasMedia()
{
#ifdef SNIPT_TESTS
    if (pretendNoMedia) return false;
#endif
    return LoadLibraryW(L"mfplat.dll") && LoadLibraryW(L"mfreadwrite.dll");
}

SIZE GifSize(SIZE video, SIZE most)
{
    double k = 1;
    if (most.cx > 0 && most.cy > 0) k = std::min({ k, (double)most.cx / video.cx, (double)most.cy / video.cy });
    k = std::min(k, (double)kGifLongest / std::max(video.cx, video.cy));
    return { std::max(1L, lround(video.cx * k)), std::max(1L, lround(video.cy * k)) };
}

// How the decoder lays a picture out in memory. It rounds sizes up to whole blocks, and says so only once it has started.
struct PictureLayout
{
    UINT32 w = 0, h = 0; // of the memory
    RECT seen = {};      // the part of it that is the picture
    INT32 stride = 0;    // negative: from the bottom up
    bool From(IMFMediaType* type)
    {
        w = h = 0;
        MFGetAttributeSize(type, MF_MT_FRAME_SIZE, &w, &h);
        stride = (INT32)MFGetAttributeUINT32(type, MF_MT_DEFAULT_STRIDE, w * 4);
        seen = Box(0, 0, w, h);
        MFVideoArea area = {};
        if (SUCCEEDED(type->GetBlob(MF_MT_MINIMUM_DISPLAY_APERTURE, (UINT8*)&area, sizeof area, nullptr)) && area.Area.cx > 0 && area.Area.cy > 0)
            seen = Clip(seen, Box(area.OffsetX.value, area.OffsetY.value, area.Area.cx, area.Area.cy));
        return w && h && !Empty(seen);
    }
};

// Copies the picture out of a sample, however wide its rows are.
static bool CopyOut(IMFSample* sample, const PictureLayout& layout, Image& to)
{
    ComPtr<IMFMediaBuffer> buffer;
    ComPtr<IMF2DBuffer> flat;
    if (FAILED(sample->ConvertToContiguousBuffer(&buffer))) return false;
    BYTE* data = nullptr;
    LONG pitch = 0;
    DWORD have = 0;
    const bool two = SUCCEEDED(buffer.As(&flat)) && SUCCEEDED(flat->Lock2D(&data, &pitch)); // data is the top row, whichever way it runs
    if (!two)
    {
        if (FAILED(buffer->Lock(&data, nullptr, &have))) return false;
        const LONG step = abs(layout.stride);
        if ((uint64_t)step * layout.h > have) { buffer->Unlock(); return false; }
        pitch = layout.stride;
        if (pitch < 0) data += (size_t)step * (layout.h - 1);
    }
    for (int y = 0; y < to.h; y++) memcpy(to.Row(y), data + (ptrdiff_t)pitch * (layout.seen.top + y) + (size_t)layout.seen.left * 4, (size_t)to.w * 4);
    if (two) flat->Unlock2D();
    else buffer->Unlock();
    return true;
}

GifResult MakeGif(const wstring& video, const wstring& gif, SIZE most, std::atomic<int>& percent, std::atomic<bool>& stop, int64_t* bytes)
{
    if (!HasMedia() || FAILED(MFStartup(MF_VERSION, MFSTARTUP_LITE))) return GifResult::Unreadable;
    struct Done { ~Done() { MFShutdown(); } } done;
    ComPtr<IMFAttributes> how;
    ComPtr<IMFSourceReader> reader;
    ComPtr<IMFMediaType> want, got;
    const DWORD picture = (DWORD)MF_SOURCE_READER_FIRST_VIDEO_STREAM;
    MFCreateAttributes(&how, 1);
    how->SetUINT32(MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, TRUE);
    if (FAILED(MFCreateSourceReaderFromURL(video.c_str(), how.Get(), &reader))) return GifResult::Unreadable;
    PROPVARIANT length;
    PropVariantInit(&length);
    reader->GetPresentationAttribute((DWORD)MF_SOURCE_READER_MEDIASOURCE, MF_PD_DURATION, &length);
    const int64_t duration = length.vt == VT_UI8 ? (int64_t)length.uhVal.QuadPart : 0, step = kGifStep * 100000ll;
    PropVariantClear(&length);
    if (duration > (kGifSeconds + 1) * 10000000ll) return GifResult::TooLong;
    reader->SetStreamSelection((DWORD)MF_SOURCE_READER_ALL_STREAMS, FALSE);
    reader->SetStreamSelection(picture, TRUE);
    MFCreateMediaType(&want);
    want->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
    want->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_RGB32);
    if (FAILED(reader->SetCurrentMediaType(picture, nullptr, want.Get())) || FAILED(reader->GetCurrentMediaType(picture, &got))) return GifResult::Unreadable;
    PictureLayout layout;
    if (!layout.From(got.Get())) return GifResult::Unreadable;
    const SIZE whole = { W(layout.seen), H(layout.seen) }, size = GifSize(whole, most); // what the file says it shows
    GifWriter writer;
    if (!writer.Open(gif, size.cx, size.cy)) return GifResult::Unwritable;
    GifResult result = GifResult::Done;
    Image frame(whole.cx, whole.cy);
    ImageRef waiting; // shown from its own slot until the next one
    int64_t slot = 0, next = 0;
    while (true)
    {
        if (stop) { result = GifResult::Stopped; break; }
        DWORD flags = 0;
        LONGLONG at = 0;
        ComPtr<IMFSample> sample;
        if (FAILED(reader->ReadSample(picture, 0, nullptr, &flags, &at, &sample)) || flags & MF_SOURCE_READERF_ERROR) { result = GifResult::Unreadable; break; }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM) break;
        if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED)
        {
            got.Reset();
            if (FAILED(reader->GetCurrentMediaType(picture, &got)) || !layout.From(got.Get())) { result = GifResult::Unreadable; break; }
            if (W(layout.seen) < whole.cx || H(layout.seen) < whole.cy) { result = GifResult::Unreadable; break; }
        }
        if (!sample) continue;
        const int64_t now = (at + 80000) / step; // half a frame early is close enough
        if (now < next) continue;
        if (!CopyOut(sample.Get(), layout, frame)) { result = GifResult::Unreadable; break; }
        if (waiting && !writer.Add(waiting->px.get(), (int)(now - slot) * kGifStep)) { result = GifResult::Unwritable; break; }
        slot = waiting ? now : 0;
        next = now + 1;
        waiting = ShrinkTo(frame, size.cx, size.cy);
        if (duration) percent = (int)std::min<int64_t>(99, at * 100 / duration);
    }
    if (result == GifResult::Done)
    {
        if (!waiting) result = GifResult::Unreadable;
        else if (!writer.Add(waiting->px.get(), (int)std::max<int64_t>(1, (duration + step / 2) / step - slot) * kGifStep) || !writer.Close()) result = GifResult::Unwritable;
    }
    writer.Close();
    if (bytes) *bytes = writer.Bytes();
    if (result != GifResult::Done) DeleteFileW(gif.c_str());
    percent = 100;
    return result;
}

int GifMain(const wstring& video, SIZE most)
{
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    settings.Load();
    mainWindow = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, nullptr, nullptr); // the clipboard needs an owner
    const wstring plain = video.substr(0, video.find_last_of(L'.'));
    wstring gif = plain + L".gif";
    for (int copy = 2; copy < 100 && GetFileAttributesW(gif.c_str()) != INVALID_FILE_ATTRIBUTES; copy++) gif = plain + L" (" + std::to_wstring(copy) + L").gif";
    std::atomic<int> percent{ 0 };
    std::atomic<bool> stop{ false }, finished{ false };
    GifResult result = GifResult::Unreadable;
    int64_t bytes = 0;
    ShowToast({ ToastKind::Wait, L(S::MakingGif), L"0%" });
    std::thread worker([&]
    {
        CoInitializeEx(nullptr, COINIT_MULTITHREADED);
        result = MakeGif(video, gif, most, percent, stop, &bytes);
        CoUninitialize();
        finished = true;
    });
    MSG msg;
    for (int said = 0; !finished;)
    {
        MsgWaitForMultipleObjects(0, nullptr, FALSE, 50, QS_ALLINPUT);
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) { TranslateMessage(&msg); DispatchMessageW(&msg); }
        if (!ToastIsOpen()) stop = true; // a click on it means: never mind
        else if (percent != said) { said = percent; UpdateToast(std::to_wstring(said) + L"%"); }
    }
    worker.join();
    if (result == GifResult::Stopped) return 0;
    if (result == GifResult::Done)
    {
        const bool copied = CopyFilePath(gif);
        wchar_t size[32];
        swprintf_s(size, L"%.1f MB", std::max(0.1, bytes / 1048576.0));
        Note note = { ToastKind::Done, L(copied ? S::SavedAndCopied : S::Saved), wstring(L"GIF, \u2066") + size + L"\u2069" };
        note.file = gif;
        ShowToast(note);
    }
    else if (result == GifResult::TooLong) ShowToast(ToastKind::Problem, L(S::GifTooLong), L(S::GifTooLongNote));
    else ShowToast(ToastKind::Problem, L(S::GifFailed), L(result == GifResult::Unwritable ? S::SaveFailedNote : S::GifFailedNote));
    while (ToastIsOpen() && GetMessageW(&msg, nullptr, 0, 0) > 0) { TranslateMessage(&msg); DispatchMessageW(&msg); }
    return 0;
}
