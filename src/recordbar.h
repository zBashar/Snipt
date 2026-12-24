// The strip shown while recording: start, sound, resolution, time, stop. It never appears in the video.
#pragma once
#include "popups.h"
#include "video.h"

struct RecordBar : Window
{
    enum Stage { Ready, Recording, Saving, Finished };
    enum Id { None, Go, Lines1080, Lines1440, Lines2160, PcSound, Microphone, Close };

    Surface back;
    float scale = 1;
    RECT area = {};
    Stage stage = Ready;
    int lines = 1080; // 1080, 1440 or 2160
    bool on[2] = { true, false }; // PC sound, microphone
    bool sound = true;            // does this recording have sound at all?
    bool roomy = true;            // is there space for the size note?
    int seconds = 0, hot = None, pressed = None;
    std::vector<std::pair<RECT, int>> zones;

    SIZE Size() const;
    void Render();
    void FitTo(int width, float screenScale); // a narrow screen loses the note first, then size
    void Show();
    void Toggle(); // start, or stop and save
    void End();    // put it away; anything recorded is saved
    LRESULT On(UINT message, WPARAM w, LPARAM l) override;

private:
    Recorder recorder;
    Outline outline;
    EscapeTaps givingUp; // before recording. During it, Esc belongs to the program being filmed
    wstring path;
    int Px(float v) const { return (int)roundf(v * scale); }
    int ZoneAt(POINT p) const;
    wstring Note() const;
    void Refresh() { Render(); Dirty(); }
    void Refit();
    void Save();
    bool Available(Source source); // says what is wrong when it is not
    void SwitchSound(int which);
};
