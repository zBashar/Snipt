// Updates, straight from the project's GitHub releases. This file holds the only code in Snipt that goes online.
//
// It runs as its own short process: ask GitHub for the latest release, and if it is newer, download snipt.exe, check it
// against the SHA-256 GitHub publishes for it, and put it in the place of the old one. Windows does not let a running program
// be overwritten, but it does let it be renamed, so the old file steps aside and is deleted on the next start.
#include "update.h"
#include <bcrypt.h>
#include <winhttp.h>
#undef GetCurrentTime
#include <winrt/Windows.Data.Json.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>

static const wchar_t* const releasePage = L"https://api.github.com/repos/" SNIPT_REPO L"/releases/latest";
static const wchar_t* const testPage = L"https://api.github.com/repos/" SNIPT_REPO L"/releases/tags/test"; // only with "Test versions" on
static const wchar_t* const downloadsFrom = L"https://github.com/" SNIPT_REPO L"/releases/download/";

// ---------------------------------------------------------------- pieces

// 1.4.0-test.2 comes after 1.4.0-test.1 and before 1.4.0.
bool Newer(const wstring& candidate, const wstring& current)
{
    auto parts = [](const wstring& text)
    {
        std::array<int, 4> n = { 0, 0, 0, INT_MAX };
        swscanf_s(text.c_str() + (!text.empty() && (text[0] == L'v' || text[0] == L'V')), L"%d.%d.%d-test.%d", &n[0], &n[1], &n[2], &n[3]);
        return n;
    };
    return parts(candidate) > parts(current);
}

struct Handle // closes WinHTTP handles by itself
{
    HINTERNET h;
    ~Handle() { if (h) WinHttpCloseHandle(h); }
};

// Returns the HTTP status, or 0 when nothing answered.
int Fetch(const wstring& url, std::vector<BYTE>& body, size_t limit)
{
    URL_COMPONENTS parts = { sizeof parts };
    wchar_t host[256], path[2048];
    parts.lpszHostName = host;
    parts.dwHostNameLength = 256;
    parts.lpszUrlPath = path;
    parts.dwUrlPathLength = 2048;
    if (!WinHttpCrackUrl(url.c_str(), 0, 0, &parts)) return 0;
    const bool secure = parts.nScheme == INTERNET_SCHEME_HTTPS;
#ifndef SNIPT_TESTS
    if (!secure) return 0;
#endif
    Handle session = { WinHttpOpen(L"Snipt/" SNIPT_VERSION, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, nullptr, nullptr, 0) };
    if (!session.h) return 0;
    WinHttpSetTimeouts(session.h, 10000, 10000, 15000, 30000);
    Handle connection = { WinHttpConnect(session.h, host, parts.nPort, 0) };
    if (!connection.h) return 0;
    Handle request = { WinHttpOpenRequest(connection.h, L"GET", path, nullptr, nullptr, nullptr, secure ? WINHTTP_FLAG_SECURE : 0) };
    if (!request.h || !WinHttpSendRequest(request.h, L"Accept: application/vnd.github+json, application/octet-stream", (DWORD)-1, nullptr, 0, 0, 0)
        || !WinHttpReceiveResponse(request.h, nullptr)) return 0;
    DWORD status = 0, size = sizeof status, got = 0;
    WinHttpQueryHeaders(request.h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, nullptr, &status, &size, nullptr);
    DWORD promised = 0;
    size = sizeof promised;
    const bool counted = WinHttpQueryHeaders(request.h, WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER, nullptr, &promised, &size, nullptr) != 0;
    body.clear();
    std::vector<BYTE> chunk(64 * 1024);
    for (;;)
    {
        if (!WinHttpReadData(request.h, chunk.data(), (DWORD)chunk.size(), &got)) return 0;
        if (!got) return counted && body.size() != promised ? 0 : (int)status; // cut off half way counts as no answer
        if (body.size() + got > limit) return 0;
        body.insert(body.end(), chunk.begin(), chunk.begin() + got);
    }
}

wstring Sha256(const std::vector<BYTE>& data)
{
    BYTE hash[32] = {};
    if (BCryptHash(BCRYPT_SHA256_ALG_HANDLE, nullptr, 0, (BYTE*)data.data(), (ULONG)data.size(), hash, sizeof hash) != 0) return L"";
    wstring text;
    wchar_t two[3];
    for (BYTE b : hash) { swprintf_s(two, L"%02x", b); text += two; }
    return text;
}

// Does this file say it is Snipt, in the version the release promised?
static bool IsSnipt(const wstring& file, const wstring& version)
{
    DWORD unused, size = GetFileVersionInfoSizeW(file.c_str(), &unused);
    std::vector<BYTE> info(size);
    if (!size || !GetFileVersionInfoW(file.c_str(), 0, size, info.data())) return false;
    auto field = [&](const wchar_t* name)
    {
        wchar_t* text = nullptr;
        UINT length = 0;
        return VerQueryValueW(info.data(), (wstring(L"\\StringFileInfo\\040904b0\\") + name).c_str(), (void**)&text, &length) && text ? wstring(text) : wstring();
    };
    return field(L"ProductName") == L"Snipt" && field(L"ProductVersion") == version;
}

static wstring Beside(const wstring& exe, const wstring& suffix)
{
    return exe.substr(0, exe.find_last_of(L'.')) + suffix + L".exe";
}

static bool WriteWhole(const wstring& path, const std::vector<BYTE>& data)
{
    HANDLE file = CreateFileW(path.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) return false;
    DWORD written = 0;
    bool ok = WriteFile(file, data.data(), (DWORD)data.size(), &written, nullptr) && written == data.size() && FlushFileBuffers(file);
    CloseHandle(file);
    return ok;
}

// ---------------------------------------------------------------- the update

struct Offer { wstring version, url, digest; double size = 0; };

// Ready: this page has something newer.
static UpdateResult Look(const wstring& page, const wstring& downloads, const wstring& current, Offer& offer)
{
    std::vector<BYTE> body;
    int status = Fetch(page, body, 4 << 20);
    if (status == 404) return UpdateResult::Latest; // nothing has been published yet
    if (status != 200) return UpdateResult::Unreachable;

    try
    {
        using namespace winrt::Windows::Data::Json;
        JsonObject release = JsonObject::Parse(winrt::to_hstring(std::string_view((const char*)body.data(), body.size())));
        wstring& version = offer.version;
        version = release.GetNamedString(L"tag_name");
        if (version == L"test") // there is only ever one of these, so the version is at the end of its title
        {
            version = release.GetNamedString(L"name");
            version.erase(0, version.find_last_of(L' ') + 1);
        }
        if (!version.empty() && (version[0] == L'v' || version[0] == L'V')) version.erase(0, 1);
        if (!Newer(version, current)) return UpdateResult::Latest;
        for (const IJsonValue& value : release.GetNamedArray(L"assets"))
        {
            JsonObject asset = value.GetObject();
            if (asset.GetNamedString(L"name") != L"snipt.exe") continue;
            offer.url = asset.GetNamedString(L"browser_download_url");
            offer.digest = asset.GetNamedString(L"digest", L"");
            offer.size = asset.GetNamedNumber(L"size");
        }
    }
    catch (const winrt::hresult_error&) { return UpdateResult::Refused; }
    // Only ever from this project's own releases, and only with a fingerprint to check it by. Capitals do not matter: GitHub
    // ignores them in names, but spells its links the way the project is spelled that day.
    if (_wcsnicmp(offer.url.c_str(), downloads.c_str(), downloads.size()) != 0 || offer.digest.rfind(L"sha256:", 0) != 0) return UpdateResult::Refused;
    return UpdateResult::Ready;
}

UpdateResult Update(const std::vector<wstring>& pages, const wstring& downloads, const wstring& exe, const wstring& current, wstring& version)
{
    Offer best;
    UpdateResult result = UpdateResult::Latest;
    for (const wstring& page : pages)
    {
        Offer offer;
        const UpdateResult found = Look(page, downloads, current, offer);
        if (found != UpdateResult::Ready) { if (result == UpdateResult::Latest) result = found; }
        else if (best.version.empty() || Newer(offer.version, best.version)) best = offer;
    }
    version = best.version;
    if (version.empty()) return result;

    std::vector<BYTE> body;
    if (Fetch(best.url, body, 64 << 20) != 200) return UpdateResult::Unreachable;
    if (body.size() != (size_t)best.size || best.digest != L"sha256:" + Sha256(body)) return UpdateResult::Refused;
    const wstring fresh = Beside(exe, L"-new");
    if (!WriteWhole(fresh, body)) return UpdateResult::Blocked;
    if (!IsSnipt(fresh, version)) { DeleteFileW(fresh.c_str()); return UpdateResult::Refused; }

    // Swap. If the last step fails, the old file goes straight back.
    for (const wchar_t* suffix : { L"-old", L"-old2", L"-old3" })
    {
        const wstring aside = Beside(exe, suffix);
        DeleteFileW(aside.c_str());
        if (!MoveFileExW(exe.c_str(), aside.c_str(), 0)) continue;
        if (MoveFileExW(fresh.c_str(), exe.c_str(), 0)) return UpdateResult::Ready;
        MoveFileExW(aside.c_str(), exe.c_str(), 0);
        break;
    }
    DeleteFileW(fresh.c_str());
    return UpdateResult::Blocked;
}

void SweepOldVersions()
{
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    for (const wchar_t* suffix : { L"-old", L"-old2", L"-old3", L"-new" }) DeleteFileW(Beside(exe, suffix).c_str());
}

int UpdateMain(HWND tell)
{
    winrt::init_apartment();
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    wstring version;
    settings.Load();
    std::vector<wstring> pages = { releasePage };
    if (settings.testVersions) pages.push_back(testPage);
    UpdateResult result = Update(pages, downloadsFrom, exe, L"" SNIPT_VERSION, version);
    COPYDATASTRUCT data = { (ULONG_PTR)result, (DWORD)(version.size() + 1) * sizeof(wchar_t), (void*)version.c_str() };
    SendMessageTimeoutW(tell, WM_COPYDATA, 0, (LPARAM)&data, SMTO_ABORTIFHUNG, 5000, nullptr);
    return 0;
}
