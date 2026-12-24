#include "recordbar.h"
#include "gif.h"
#include <shlobj.h>

static const wchar_t* const barTitle = L"Snipt recorder";
static const float kHeight = 40;
static const int allLines[] = { 1080, 1440, 2160 };

static wstring NameOf(int lines) { return std::to_wstring(lines) + L"p"; }

HWND RecorderWindow()
{
    return FindWindowW(L"SniptWindow", barTitle);
}

wstring RecordBar::Note() const
{
    wstring text = L(S::PerMinute);
    const SIZE picture = VideoSize(W(area), H(area), lines); // the true size, which is not always what the name suggests
    int megabytes = (int)ceil(VideoBitrate(picture) * 60.0 / 8 / 1e6 + (on[0] || on[1] ? 1.5 : 0));
    text.replace(text.find(L'#'), 1, std::to_wstring(megabytes));
    // The two marks keep width before height inside an Arabic sentence as well.
    return L"\u2066" + std::to_wstring(picture.cx) + L" \u00D7 " + std::to_wstring(picture.cy) + L"\u2069" + (settings.arabic ? L"، " : L", ") + text;
}

SIZE RecordBar::Size() const
{
    int go = Measure(L(stage == Ready ? S::Record : S::Stop), 13 * scale).cx + Px(50);
    if (stage != Ready) return SIZE{ go + Px(84) + (sound ? 2 * (Px(kHeight) - 1) : 0), Px(kHeight) };
    int choices = 0;
    for (S name : { S::PcSound, S::Microphone }) choices += Measure(L(name), 12.5f * scale).cx + Px(46) - 1;
    for (int each : allLines) choices += Measure(NameOf(each), 12.5f * scale).cx + Px(22) - 1;
    return SIZE{ go - 1 + choices + (roomy ? Measure(Note(), 12 * scale).cx + Px(28) : 0) + Px(kHeight), Px(kHeight) };
}

void RecordBar::FitTo(int width, float screenScale)
{
    scale = screenScale;
    roomy = true;
    if (Size().cx > width) roomy = false;
    if (Size().cx > width) scale *= (float)width / Size().cx * 0.99f;
}

static Icon SoundIcon(int which, bool on)
{
    return which ? (on ? Icon::Mic : Icon::MicOff) : (on ? Icon::Speaker : Icon::SpeakerOff);
}

void RecordBar::Render()
{
    const Palette& c = Colours();
    SIZE size = Size();
    if (!back.Create(size.cx, size.cy)) return;
    zones.clear();
    auto flip = [&](RECT r) { return settings.arabic ? RECT{ size.cx - r.right, r.top, size.cx - r.left, r.bottom } : r; };
    back.Begin();
    back.Fill(Box(0, 0, size.cx, size.cy), c.ink);
    int x = 0;
    auto cell = [&](int width, int id, Argb fill) // cells share one-pixel lines
    {
        RECT r = flip(Box(x, 0, width, size.cy));
        back.Fill(Grow(r, -1), fill);
        if (id) zones.push_back({ r, id });
        x += width - 1;
        return r;
    };

    // Two dark buttons side by side would read as one, so a fine line keeps them apart.
    auto divide = [&](int line) { if (on[0] && on[1] && stage != Saving) back.Fill(flip(Box(line, Px(10), 1, size.cy - 2 * Px(10))), c.muted); };

    int word = Measure(L(stage == Ready ? S::Record : S::Stop), 13 * scale).cx;
    RECT go = Box(0, 0, word + Px(50), size.cy);
    cell(W(go), stage == Ready || stage == Recording ? Go : None, stage == Saving ? c.panel : hot == Go ? c.ink : c.accent);
    Argb ink = stage == Saving ? c.muted : hot == Go ? c.bg : c.accentInk;
    back.Draw(stage == Ready ? Icon::RecordDot : Icon::StopSquare, flip(Box(Px(14), 0, Px(16), size.cy)), 16 * scale, ink);
    back.Write(L(stage == Ready ? S::Record : S::Stop), flip(Box(Px(37), 0, word + 2, size.cy)), 13 * scale, ink);

    if (stage == Ready)
    {
        for (int i = 0; i < 2; i++) // two switches: colour and icon both say whether that sound will be in the video
        {
            const S name = i ? S::Microphone : S::PcSound;
            int start = x, text = Measure(L(name), 12.5f * scale).cx;
            cell(text + Px(46), PcSound + i, on[i] ? c.ink : hot == PcSound + i ? c.raise : c.panel);
            Argb colour = on[i] ? c.bg : c.muted;
            back.Draw(SoundIcon(i, on[i]), flip(Box(start + Px(12), 0, Px(16), size.cy)), 16 * scale, colour);
            back.Write(L(name), flip(Box(start + Px(34), 0, text + 2, size.cy)), 12.5f * scale, colour);
            if (i) divide(start);
        }
        for (int i = 0; i < 3; i++)
        {
            bool chosen = lines == allLines[i];
            RECT r = cell(Measure(NameOf(allLines[i]), 12.5f * scale).cx + Px(22), Lines1080 + i, chosen ? c.ink : hot == Lines1080 + i ? c.raise : c.panel); // ink, so only Record is orange
            back.Write(NameOf(allLines[i]), r, 12.5f * scale, chosen ? c.bg : c.ink, Align::Centre);
        }
        if (roomy) back.Write(Note(), cell(size.cx - x - Px(kHeight) + 1, None, c.panel), 12 * scale, c.muted, Align::Centre);
        RECT close = cell(size.cx - x, Close, hot == Close ? c.raise : c.panel);
        back.Draw(Icon::Close, close, 16 * scale, c.ink);
    }
    else
    {
        RECT time = cell(Px(84) + 1, None, c.panel);
        wchar_t text[32];
        if (seconds < 3600) swprintf_s(text, L"%d:%02d", seconds / 60, seconds % 60);
        else swprintf_s(text, L"%d:%02d:%02d", seconds / 3600, seconds / 60 % 60, seconds % 60);
        if (stage == Saving) back.Write(L(S::Saving), time, 12 * scale, c.muted, Align::Centre);
        else back.Write(text, time, 15 * scale, c.ink, Align::Centre, Face::Mono);
        for (int i = 0; sound && i < 2; i++)
        {
            int id = stage == Recording ? PcSound + i : None, start = x;
            RECT r = cell(i ? size.cx - x : Px(kHeight), id, stage == Saving ? c.panel : on[i] ? c.ink : hot == PcSound + i ? c.raise : c.panel);
            back.Draw(SoundIcon(i, on[i]), r, 16 * scale, stage == Saving ? c.muted : on[i] ? c.bg : c.muted);
            if (i) divide(start);
        }
    }
    back.End();
}

// Under the area when there is room, otherwise inside its lower edge. It can be dragged anywhere.
void RecordBar::Show()
{
    Screen screen = ScreenAt(Screens(), { (area.left + area.right) / 2, (area.top + area.bottom) / 2 });
    lines = VideoLines(screen);
    on[0] = settings.videoPcSound;
    on[1] = settings.videoMic;
    FitTo(W(screen.work) - (int)(16 * screen.scale), screen.scale);
    SIZE size = Size();
    int x = std::clamp<int>((area.left + area.right - size.cx) / 2, screen.work.left + Px(8), std::max<int>(screen.work.left + Px(8), screen.work.right - size.cx - Px(8)));
    int y = area.bottom + Px(12);
    if (y + size.cy > screen.work.bottom) y = std::min<int>(area.bottom, screen.work.bottom) - size.cy - Px(16);
    outline.Around(area, screen.scale);
    // Taking no focus means the program being filmed keeps it.
    Open(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP, Box(x, y, size.cx, size.cy), barTitle);
    SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
    Render();
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    UpdateWindow(hwnd);
    SetTimer(hwnd, 2, 20, nullptr);
}

void RecordBar::Refit() // keeps the start side where it is, so Stop appears under the pointer that pressed Record
{
    RECT r;
    GetWindowRect(hwnd, &r);
    SIZE size = Size();
    Render();
    SetWindowPos(hwnd, nullptr, settings.arabic ? r.right - size.cx : r.left, r.top, size.cx, size.cy, SWP_NOZORDER | SWP_NOACTIVATE);
    Dirty();
    UpdateWindow(hwnd);
}

int RecordBar::ZoneAt(POINT p) const
{
    for (auto& z : zones) if (Has(z.first, p)) return z.second;
    return None;
}

bool RecordBar::Available(Source source)
{
    SoundProblem problem = ProbeSound(source);
    if (problem == SoundProblem::None) return true;
    if (source == Source::Pc) ShowToast(ToastKind::Problem, L(S::NoPcSound), L(S::NoPcSoundNote));
    else if (problem == SoundProblem::Blocked) ShowToast(ToastKind::Problem, L(S::MicBlocked), L(S::MicBlockedNote));
    else ShowToast(ToastKind::Problem, L(S::NoMic), L(S::NoMicNote));
    return false;
}

// Before recording this is a choice to remember. During it, a way to mute for a moment.
void RecordBar::SwitchSound(int which)
{
    if (!on[which] && !Available((Source)which)) return;
    on[which] = !on[which];
    if (stage == Recording) { recorder.Hear((Source)which, on[which]); Refresh(); return; }
    settings.Load();
    settings.videoPcSound = on[0];
    settings.videoMic = on[1];
    settings.Save();
    Refit();
}

void RecordBar::Toggle()
{
    if (stage == Recording) return Save();
    if (stage != Ready) return;
    // Better to hear about a missing microphone now than after an hour of talking.
    for (int i = 0; i < 2; i++)
        if (on[i] && !Available((Source)i)) { on[i] = false; Refit(); return; }
    sound = on[0] || on[1];
    SHCreateDirectoryExW(nullptr, settings.folder.c_str(), nullptr);
    SYSTEMTIME now;
    GetLocalTime(&now);
    wchar_t name[80];
    swprintf_s(name, L"\\Snipt %04d-%02d-%02d at %02d.%02d.%02d.mp4", now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond);
    path = settings.folder + name;
    seconds = 0;
    stage = Recording;
    KillTimer(hwnd, 2);
    Refit();
    recorder.Start(area, lines, on[0], on[1], path);
    SetTimer(hwnd, 1, 100, nullptr);
}

void RecordBar::Save()
{
    KillTimer(hwnd, 1);
    stage = Saving;
    Refit();
    recorder.Stop();
    stage = Finished;
    outline.Destroy();
    Destroy(); // gone, not hidden: while this window exists, Snipt counts as recording
    if (recorder.problem == Recorder::None && recorder.counts.frames > 0)
    {
        ::Note note;
        note.title = L(CopyFilePath(path) ? S::SavedAndCopied : S::Saved);
        note.text = recorder.soundMissing ? L(S::SoundMissing) : path.substr(path.find_last_of(L'\\') + 1);
        note.file = path;
        if (recorder.Seconds() <= kGifSeconds) note.gif = { W(area), H(area) }; // the file may hold it enlarged; a GIF need not
        ShowToast(note);
    }
    else
    {
        bool disk = recorder.problem == Recorder::WriteFailed || recorder.problem == Recorder::None;
        if (!disk || !recorder.counts.frames) DeleteFileW(path.c_str()); // nothing usable in it
        ShowToast(ToastKind::Problem, L(S::VideoFailed), L(disk ? S::SaveFailedNote : S::VideoFailedNote));
    }
}

void RecordBar::End()
{
    if (stage == Recording) return Save();
    if (stage != Ready) return;
    stage = Finished;
    outline.Destroy();
    Destroy();
}

LRESULT RecordBar::On(UINT message, WPARAM w, LPARAM l)
{
    POINT p = { GET_X_LPARAM(l), GET_Y_LPARAM(l) };
    switch (message)
    {
    case WM_PAINT:
    {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        back.Present(dc, paint.rcPaint);
        EndPaint(hwnd, &paint);
        return 0;
    }
    case WM_ERASEBKGND: return 1;
    case WM_MOUSEACTIVATE: return MA_NOACTIVATE;
    case WM_SNIPT: w ? Toggle() : End(); return 0; // from the tray app
    case WM_TIMER:
        if (w == 2 && stage == Ready && givingUp.Enough((GetAsyncKeyState(VK_ESCAPE) & 0x8000) != 0, GetTickCount64())) { End(); return 0; }
        if (w != 1 || stage != Recording) return 0;
        if (!recorder.Running()) { Save(); return 0; } // it stopped by itself, so say why
        if ((int)recorder.Seconds() != seconds) { seconds = (int)recorder.Seconds(); Refresh(); }
        return 0;
    case WM_MOUSEMOVE:
    {
        TRACKMOUSEEVENT track = { sizeof track, TME_LEAVE, hwnd, 0 };
        TrackMouseEvent(&track);
        int id = ZoneAt(p);
        if (id != hot) { hot = id; Refresh(); }
        return 0;
    }
    case WM_MOUSELEAVE: hot = None; Refresh(); return 0;
    case WM_LBUTTONDOWN:
        pressed = ZoneAt(p);
        if (pressed) { SetCapture(hwnd); return 0; }
        ReleaseCapture();
        SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0); // the rest of the strip drags it
        return 0;
    case WM_LBUTTONUP:
    {
        ReleaseCapture();
        int id = pressed;
        pressed = None;
        if (!id || ZoneAt(p) != id) return 0;
        if (id == Go) Toggle();
        else if (id == Close) End();
        else if (id == PcSound || id == Microphone) SwitchSound(id - PcSound);
        else
        {
            settings.Load(); // the tray app may have saved something since this process started
            settings.videoLines = lines = allLines[id - Lines1080];
            settings.Save();
            Refit();
        }
        return 0;
    }
    case WM_SETCURSOR: SetCursor(LoadCursorW(nullptr, hot ? IDC_HAND : IDC_ARROW)); return TRUE;
    case WM_QUERYENDSESSION: recorder.Stop(); return TRUE; // finish the file before Windows shuts down
    }
    return Window::On(message, w, l);
}

int RecordMain(RECT wanted)
{
    if (RecorderWindow()) return 0;
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    settings.Load();
    mainWindow = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, nullptr, nullptr); // the clipboard needs an owner
    RecordBar bar;
    bar.area = VideoArea(wanted, Screens());
    bar.Show();
    MSG msg;
    while (GetMessageW(&msg, nullptr, 0, 0) > 0)
    {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
        if (bar.stage == RecordBar::Finished && !ToastIsOpen()) break; // the note closing is itself a message, so this is always reached
    }
    return 0;
}
