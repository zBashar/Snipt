// Where captures go: the clipboard, the save folder and the history. Nothing here talks to a network.
#include "snipt.h"
#include <shellapi.h>
#include <shlobj.h>

#ifdef SNIPT_TESTS
bool mayUseClipboard = false; // only the clipboard test, which has a clipboard of its own
#endif

static bool OpenClipboardPatiently()
{
#ifdef SNIPT_TESTS
    if (!mayUseClipboard) return false;
#endif
    for (int i = 0; i < 12; i++) // another program may be holding it for a moment
    {
        if (OpenClipboard(mainWindow)) return true;
        Sleep(15);
    }
    return false;
}

static bool Put(UINT format, const void* data, size_t size)
{
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, size);
    if (!memory) return false;
    memcpy(GlobalLock(memory), data, size);
    GlobalUnlock(memory);
    if (SetClipboardData(format, memory)) return true;
    GlobalFree(memory);
    return false;
}

static bool PutFile(const wstring& path)
{
    std::vector<BYTE> data(sizeof(DROPFILES) + (path.size() + 2) * sizeof(wchar_t)); // the list ends with an empty name
    DROPFILES* files = (DROPFILES*)data.data();
    files->pFiles = sizeof(DROPFILES);
    files->fWide = TRUE;
    memcpy(data.data() + sizeof(DROPFILES), path.c_str(), path.size() * sizeof(wchar_t));
    return Put(CF_HDROP, data.data(), data.size());
}

static wstring FileName(const SYSTEMTIME& t)
{
    wchar_t name[80];
    swprintf_s(name, L"\\Snipt %04d-%02d-%02d at %02d.%02d.%02d", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    return name;
}

// Leaves GetLastError as it was when the file could not be made.
static bool WriteTo(const wstring& path, const std::vector<BYTE>& bytes, DWORD how)
{
    HANDLE file = CreateFileW(path.c_str(), GENERIC_WRITE, 0, nullptr, how, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) return false;
    DWORD written = 0;
    const bool ok = WriteFile(file, bytes.data(), (DWORD)bytes.size(), &written, nullptr) && written == bytes.size();
    CloseHandle(file);
    if (!ok) { DeleteFileW(path.c_str()); SetLastError(ERROR_WRITE_FAULT); }
    return ok;
}

// Folders, e-mails and many chats take files, not pictures, so a copy is also a file for as long as someone may still want it.
static wstring CopiesFolder()
{
    wchar_t temporary[MAX_PATH + 1];
    if (!GetTempPathW(MAX_PATH + 1, temporary)) return L"";
    wchar_t spelled[1024]; // Windows may answer with C:\Users\SOMEON~1
    if (const DWORD n = GetLongPathNameW(temporary, spelled, 1024); n && n <= MAX_PATH) wcscpy_s(temporary, spelled);
#ifdef SNIPT_TESTS
    return temporary + (L"Snipt-test-" + std::to_wstring(GetCurrentProcessId()));
#else
    return temporary + wstring(L"Snipt");
#endif
}

static LONGLONG Ticks(const FILETIME& t) { return (LONGLONG)((ULONGLONG)t.dwHighDateTime << 32 | t.dwLowDateTime); }
static const LONGLONG kSince2020 = 132223104000000000ll, kWeek = 7 * 864000000000ll;

static LONGLONG Now()
{
    FILETIME now;
    GetSystemTimeAsFileTime(&now);
    return Ticks(now);
}

void SweepCopies()
{
    const wstring folder = CopiesFolder();
    if (folder.empty()) return;
    WIN32_FIND_DATAW found;
    HANDLE search = FindFirstFileW((folder + L"\\Snipt ????-??-?? at *").c_str(), &found);
    if (search == INVALID_HANDLE_VALUE) return;
    do
    {
        if (Now() - Ticks(found.ftLastWriteTime) > kWeek) DeleteFileW((folder + L"\\" + found.cFileName).c_str()); // a week
    }
    while (FindNextFileW(search, &found));
    FindClose(search);
}

static wstring FileForPasting(const std::vector<BYTE>& bytes, const SYSTEMTIME* taken)
{
    const wstring folder = CopiesFolder();
    if (folder.empty() || bytes.empty()) return L"";
    CreateDirectoryW(folder.c_str(), nullptr);
    SweepCopies();
    SYSTEMTIME now;
    GetLocalTime(&now);
    const wstring start = folder + FileName(taken ? *taken : now), end = settings.jpg ? L".jpg" : L".png";
    for (int copy = 1; copy < 10; copy++) // marking up a capture rewrites its file, unless another program is reading it
    {
        const wstring path = start + (copy > 1 ? L" (" + std::to_wstring(copy) + L")" : L"") + end;
        if (WriteTo(path, bytes, taken ? CREATE_ALWAYS : CREATE_NEW)) return path;
        const DWORD error = GetLastError();
        if (error != ERROR_FILE_EXISTS && error != ERROR_SHARING_VIOLATION) return L"";
    }
    return L"";
}

// Three ways to take it, and the program it is pasted into picks: a plain bitmap everything understands, the same as PNG, which keeps
// rounded corners see-through, or JPG, and a file of that kind.
static bool PutImage(const Image& image, const std::vector<BYTE>& bytes, bool jpg, const wstring& file)
{
    int stride = (image.w * 3 + 3) & ~3;
    std::vector<BYTE> dib(sizeof(BITMAPINFOHEADER) + (size_t)stride * image.h);
    BITMAPINFOHEADER header = { sizeof(BITMAPINFOHEADER), image.w, image.h, 1, 24, BI_RGB, (DWORD)(stride * image.h) };
    memcpy(dib.data(), &header, sizeof header);
    for (int y = 0; y < image.h; y++)
    {
        const Argb* from = image.Row(image.h - 1 - y);
        BYTE* to = dib.data() + sizeof header + (size_t)y * stride;
        for (int x = 0; x < image.w; x++, to += 3)
        {
            Argb p = from[x], a = p >> 24;
            to[0] = (BYTE)(((p & 255) * a + 255 * (255 - a)) / 255);
            to[1] = (BYTE)((((p >> 8) & 255) * a + 255 * (255 - a)) / 255);
            to[2] = (BYTE)((((p >> 16) & 255) * a + 255 * (255 - a)) / 255);
        }
    }
    if (!OpenClipboardPatiently()) return false;
    EmptyClipboard();
    bool ok = Put(CF_DIB, dib.data(), dib.size());
    if (!bytes.empty()) Put(RegisterClipboardFormatW(jpg ? L"JFIF" : L"PNG"), bytes.data(), bytes.size());
    if (!file.empty()) PutFile(file);
    CloseClipboard();
    return ok;
}

bool CopyImage(const Image& image, const SYSTEMTIME* taken, wstring* path)
{
    const std::vector<BYTE> bytes = Encode(image, settings.jpg);
    const wstring file = FileForPasting(bytes, taken);
    if (path) *path = file;
    return PutImage(image, bytes, settings.jpg, file);
}

// ---------------------------------------------------------------- history: the files kept for pasting, and the recordings

void Remember(const Image& image, const SYSTEMTIME* taken)
{
    FileForPasting(Encode(image, settings.jpg), taken);
}

static bool EndsWith(const wstring& text, const wchar_t* end)
{
    const size_t n = wcslen(end);
    return text.size() >= n && !_wcsicmp(text.c_str() + text.size() - n, end);
}

std::vector<Snip> RecentSnips()
{
    std::vector<Snip> all;
    auto list = [&](const wstring& folder, bool saved)
    {
        if (folder.empty()) return;
        WIN32_FIND_DATAW found;
        HANDLE search = FindFirstFileW((folder + L"\\Snipt ????-??-?? at *").c_str(), &found);
        if (search == INVALID_HANDLE_VALUE) return;
        do
        {
            Snip snip = { folder + L"\\" + found.cFileName, found.cFileName, {}, saved };
            const bool moving = EndsWith(snip.name, L".mp4") || EndsWith(snip.name, L".gif"), still = EndsWith(snip.name, L".png") || EndsWith(snip.name, L".jpg");
            if (found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY || !(saved ? moving : still)) continue; // a saved picture is in the first folder too
            const LONGLONG written = Ticks(found.ftLastWriteTime);
            if (saved && (Now() - written > kWeek || (written - kSince2020) / 10000000 < settings.historyFrom)) continue;
            int part[6] = {};
            if (swscanf_s(found.cFileName, L"Snipt %4d-%2d-%2d at %2d.%2d.%2d", &part[0], &part[1], &part[2], &part[3], &part[4], &part[5]) != 6) continue;
            snip.taken = { (WORD)part[0], (WORD)part[1], 0, (WORD)part[2], (WORD)part[3], (WORD)part[4], (WORD)part[5], 0 };
            all.push_back(snip);
        }
        while (FindNextFileW(search, &found));
        FindClose(search);
    };
    list(CopiesFolder(), false);
    list(settings.folder, true);
    std::sort(all.begin(), all.end(), [](const Snip& a, const Snip& b) { return a.name > b.name; }); // their names begin with the time
    return all;
}

void ForgetSnips()
{
    for (const Snip& snip : RecentSnips()) if (!snip.saved) DeleteFileW(snip.path.c_str()); // recordings are the user's own files, and only leave the list
    settings.Load();
    settings.historyFrom = (int)((Now() - kSince2020) / 10000000) + 1;
    settings.Save();
}

bool CopySnip(const Snip& snip, ImageRef image)
{
    if (!image || snip.saved) return CopyFilePath(snip.path);
    HANDLE file = CreateFileW(snip.path.c_str(), GENERIC_READ | FILE_WRITE_ATTRIBUTES, FILE_SHARE_READ, nullptr, OPEN_EXISTING, 0, nullptr);
    if (file == INVALID_HANDLE_VALUE) return CopyImage(*image); // it was swept away in the meantime
    std::vector<BYTE> bytes(GetFileSize(file, nullptr));
    DWORD read = 0;
    if (!ReadFile(file, bytes.data(), (DWORD)bytes.size(), &read, nullptr)) read = 0;
    bytes.resize(read);
    FILETIME now;
    GetSystemTimeAsFileTime(&now);
    SetFileTime(file, nullptr, nullptr, &now); // someone may paste it for another week
    CloseHandle(file);
    return PutImage(*image, bytes, EndsWith(snip.name, L".jpg"), snip.path);
}

ImageRef LoadImageFile(const wstring& path, SIZE cover)
{
    ComPtr<IWICBitmapDecoder> decoder;
    ComPtr<IWICBitmapFrameDecode> frame;
    ComPtr<IWICFormatConverter> pixels;
    ComPtr<IWICBitmapSource> source;
    UINT w = 0, h = 0;
    if (FAILED(Wic()->CreateDecoderFromFilename(path.c_str(), nullptr, GENERIC_READ, WICDecodeMetadataCacheOnDemand, &decoder))) return nullptr;
    if (FAILED(decoder->GetFrame(0, &frame)) || FAILED(frame->GetSize(&w, &h)) || !w || !h || (uint64_t)w * h > 400000000) return nullptr;
    source = frame;
    if (cover.cx > 0)
    {
        const double k = std::max((double)cover.cx / w, (double)cover.cy / h);
        if (k < 1)
        {
            ComPtr<IWICBitmapScaler> scaler;
            const UINT sw = std::max(1u, (UINT)ceil(w * k)), sh = std::max(1u, (UINT)ceil(h * k));
            if (FAILED(Wic()->CreateBitmapScaler(&scaler)) || FAILED(scaler->Initialize(frame.Get(), sw, sh, WICBitmapInterpolationModeFant))) return nullptr;
            source = scaler;
            w = sw;
            h = sh;
        }
    }
    WICPixelFormatGUID format = {};
    frame->GetPixelFormat(&format);
    if (FAILED(Wic()->CreateFormatConverter(&pixels)) || FAILED(pixels->Initialize(source.Get(), GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, nullptr, 0, WICBitmapPaletteTypeCustom))) return nullptr;
    auto image = std::make_shared<Image>((int)w, (int)h);
    if (FAILED(pixels->CopyPixels(nullptr, w * 4, w * h * 4, (BYTE*)image->px.get()))) return nullptr;
    image->alpha = format == GUID_WICPixelFormat32bppBGRA; // the corners of a window
    return image;
}

bool CopyText(const wstring& text)
{
    if (!OpenClipboardPatiently()) return false;
    EmptyClipboard();
    bool ok = Put(CF_UNICODETEXT, text.c_str(), (text.size() + 1) * sizeof(wchar_t));
    CloseClipboard();
    return ok;
}

bool CopyFilePath(const wstring& path)
{
    if (!OpenClipboardPatiently()) return false;
    EmptyClipboard();
    bool ok = PutFile(path);
    CloseClipboard();
    return ok;
}

std::vector<BYTE> Encode(const Image& image, bool jpg)
{
    std::vector<BYTE> bytes;
    ComPtr<IStream> stream;
    ComPtr<IWICBitmapEncoder> encoder;
    ComPtr<IWICBitmapFrameEncode> frame;
    ComPtr<IPropertyBag2> options;
    if (FAILED(CreateStreamOnHGlobal(nullptr, TRUE, &stream))) return bytes;
    if (FAILED(Wic()->CreateEncoder(jpg ? GUID_ContainerFormatJpeg : GUID_ContainerFormatPng, nullptr, &encoder))) return bytes;
    encoder->Initialize(stream.Get(), WICBitmapEncoderNoCache);
    if (FAILED(encoder->CreateNewFrame(&frame, &options))) return bytes;
    if (jpg)
    {
        PROPBAG2 name = {};
        name.pstrName = (LPOLESTR)L"ImageQuality";
        VARIANT value;
        VariantInit(&value);
        value.vt = VT_R4;
        value.fltVal = 0.92f;
        options->Write(1, &name, &value);
    }
    frame->Initialize(options.Get());
    frame->SetSize(image.w, image.h);
    bool alpha = image.alpha && !jpg;
    WICPixelFormatGUID format = alpha ? GUID_WICPixelFormat32bppBGRA : GUID_WICPixelFormat24bppBGR;
    frame->SetPixelFormat(&format);

    const int batch = 64;
    UINT stride = image.w * (alpha ? 4 : 3);
    std::vector<BYTE> rows((size_t)stride * batch);
    for (int top = 0; top < image.h; top += batch)
    {
        int count = std::min(batch, image.h - top);
        for (int y = 0; y < count; y++)
        {
            const Argb* from = image.Row(top + y);
            BYTE* to = rows.data() + (size_t)y * stride;
            if (alpha) { memcpy(to, from, stride); continue; }
            for (int x = 0; x < image.w; x++, to += 3)
            {
                Argb p = from[x], a = p >> 24;
                if (a != 255) // JPG has no transparency, so rounded corners go white
                    p = ((p & 255) * a + 255 * (255 - a)) / 255 | (((p >> 8) & 255) * a + 255 * (255 - a)) / 255 << 8 | (((p >> 16) & 255) * a + 255 * (255 - a)) / 255 << 16;
                to[0] = (BYTE)p; to[1] = (BYTE)(p >> 8); to[2] = (BYTE)(p >> 16);
            }
        }
        if (FAILED(frame->WritePixels(count, stride, stride * count, rows.data()))) return bytes;
    }
    if (FAILED(frame->Commit()) || FAILED(encoder->Commit())) return bytes;

    STATSTG stat = {};
    HGLOBAL memory = nullptr;
    stream->Stat(&stat, STATFLAG_NONAME);
    GetHGlobalFromStream(stream.Get(), &memory);
    BYTE* data = (BYTE*)GlobalLock(memory);
    bytes.assign(data, data + (size_t)stat.cbSize.QuadPart);
    GlobalUnlock(memory);
    return bytes;
}

wstring SaveImage(const Image& image)
{
    std::vector<BYTE> bytes = Encode(image, settings.jpg);
    if (bytes.empty()) return L"";
    SHCreateDirectoryExW(nullptr, settings.folder.c_str(), nullptr);
    SYSTEMTIME now;
    GetLocalTime(&now);
    const wstring name = FileName(now);
    for (int copy = 1; copy < 100; copy++)
    {
        wstring path = settings.folder + name + (copy > 1 ? L" (" + std::to_wstring(copy) + L")" : L"") + (settings.jpg ? L".jpg" : L".png");
        if (WriteTo(path, bytes, CREATE_NEW)) return path;
        if (GetLastError() != ERROR_FILE_EXISTS) return L"";
    }
    return L"";
}

void Reveal(const wstring& file)
{
    if (file.empty())
    {
        SHCreateDirectoryExW(nullptr, settings.folder.c_str(), nullptr);
        ShellExecuteW(nullptr, L"open", settings.folder.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
        return;
    }
    PIDLIST_ABSOLUTE item = ILCreateFromPathW(file.c_str());
    if (!item) return;
    SHOpenFolderAndSelectItems(item, 0, nullptr, 0);
    ILFree(item);
}
