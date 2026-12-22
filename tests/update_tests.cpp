// snipt-tests.exe update folder port: runs the real updater against a pretend GitHub on this PC (see tests/update_test.py).
#include "../src/update.h"
#include <cstdio>
#include <string>
#include <thread>

int UpdateTest(const wchar_t* folder, const wchar_t* port)
{
    int bad = 0;
    std::thread([&] // on a fresh thread, the way the updater runs
    {
        CoInitializeEx(nullptr, COINIT_MULTITHREADED);
        const wstring host = wstring(L"http://127.0.0.1:") + port, downloads = host + L"/download/", exe = wstring(folder) + L"\\snipt.exe";
        struct { std::vector<const wchar_t*> pages; const wchar_t* current; UpdateResult expect; } cases[] =
        {
            { { L"/none" }, L"1.0.0", UpdateResult::Latest },          // nothing published yet
            { { L"/same" }, L"9.9.9", UpdateResult::Latest },          // already on it
            { { L"/older" }, L"9.9.9", UpdateResult::Latest },         // never backwards
            { { L"/broken" }, L"1.0.0", UpdateResult::Refused },       // not a release description at all
            { { L"/elsewhere" }, L"1.0.0", UpdateResult::Refused },    // a download from another address
            { { L"/nodigest" }, L"1.0.0", UpdateResult::Refused },     // no fingerprint to check it by
            { { L"/tampered" }, L"1.0.0", UpdateResult::Refused },     // the file is not what the fingerprint says
            { { L"/notsnipt" }, L"1.0.0", UpdateResult::Refused },     // the right fingerprint, but not Snipt
            { { L"/wrongversion" }, L"1.0.0", UpdateResult::Refused }, // Snipt, but not the version it claims
            { { L"/cutoff" }, L"1.0.0", UpdateResult::Unreachable },   // the line drops half way
            { { L"/good" }, L"1.0.0", UpdateResult::Ready },
            { { L"/capitals" }, L"1.0.0", UpdateResult::Ready },       // the project's name in other capitals is still the project
            { { L"/none", L"/test" }, L"1.0.0", UpdateResult::Ready },         // "Test versions" is on, and there is one
            { { L"/older", L"/test" }, L"1.0.0", UpdateResult::Ready },
            { { L"/good", L"/oldtest" }, L"1.0.0", UpdateResult::Ready },      // the full release is the newer one
            { { L"/none", L"/oldtest" }, L"9.9.9", UpdateResult::Latest },
            { { L"/good", L"/none" }, L"1.0.0", UpdateResult::Ready },         // no test version right now
            { { L"/none", L"/tampered" }, L"1.0.0", UpdateResult::Refused },   // checked just as strictly
        };
        for (auto& c : cases)
        {
            wstring version;
            std::vector<wstring> pages;
            wstring names;
            for (const wchar_t* page : c.pages) { pages.push_back(host + page); names += page; }
            UpdateResult got = Update(pages, downloads, exe, c.current, version);
            bool ok = got == c.expect;
            bad += !ok;
            wprintf(L"%s %-14s %d\n", ok ? L"ok    " : L"FAILED", names.c_str(), (int)got);
        }
        wstring version;
        UpdateResult dead = Update({ L"http://127.0.0.1:1/x" }, downloads, exe, L"1.0.0", version); // no internet
        bad += dead != UpdateResult::Unreachable;
        wprintf(L"%s offline        %d\n", dead == UpdateResult::Unreachable ? L"ok    " : L"FAILED", (int)dead);
        CoUninitialize();
    }).join();
    return bad;
}

// snipt-tests.exe github: the same code against the real GitHub. Reads one public release, checks one tiny file of it against
// its published fingerprint, and asks about Snipt's own releases. Nothing is saved.
int GitHubTest()
{
    int bad = 0;
    std::thread([&]
    {
        CoInitializeEx(nullptr, COINIT_MULTITHREADED);
        std::vector<BYTE> body;
        int status = Fetch(L"https://api.github.com/repos/BurntSushi/ripgrep/releases/latest", body, 4 << 20);
        std::string text(body.begin(), body.end());
        printf("release page: HTTP %d, %zu bytes\n", status, body.size());
        // the smallest file there is a .sha256 of about a hundred bytes
        size_t name = text.find("windows-msvc.zip.sha256\""), start = text.rfind("{\"url\"", name), digest = text.find("\"digest\":\"sha256:", start), link = text.find("\"browser_download_url\":\"", start);
        bool found = name != std::string::npos && digest != std::string::npos && link != std::string::npos;
        if (found)
        {
            std::string print = text.substr(digest + 17, 64), url = text.substr(link + 24, text.find('"', link + 24) - link - 24);
            status = Fetch(wstring(url.begin(), url.end()), body, 1 << 20); // github.com sends this on to another server
            bool same = Sha256(body) == wstring(print.begin(), print.end());
            printf("download: HTTP %d, %zu bytes, fingerprint %s\n", status, body.size(), same ? "matches" : "DIFFERS");
            bad += status != 200 || !same;
        }
        else { printf("could not find the file to check\n"); bad++; }
        printf("https://github.com/%s releases: HTTP %d (404 means none yet)\n", SNIPT_REPO, Fetch(L"https://api.github.com/repos/" SNIPT_REPO L"/releases/latest", body, 4 << 20));
        CoUninitialize();
    }).join();
    return bad;
}
