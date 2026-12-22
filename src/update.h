#pragma once
#include "snipt.h"
#include "version.h"
#include <array>

enum class UpdateResult { Latest, Ready, Unreachable, Refused, Blocked }; // Refused: the download was not what the release promised

bool Newer(const wstring& candidate, const wstring& current);
int Fetch(const wstring& url, std::vector<BYTE>& body, size_t limit); // the HTTP status, or 0 when nothing answered
wstring Sha256(const std::vector<BYTE>& data);
// pages: GitHub's descriptions of the releases to choose the newest from. downloads: what every download address must start with. exe: what to replace.
UpdateResult Update(const std::vector<wstring>& pages, const wstring& downloads, const wstring& exe, const wstring& current, wstring& version);
void SweepOldVersions();
int UpdateMain(HWND tell); // the short process. Reports to the tray app with WM_COPYDATA
