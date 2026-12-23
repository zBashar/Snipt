// The small window the shortcut opens: six capture buttons, a delay, and the settings menu folded underneath.
#pragma once
#include "snipt.h"

class Widget : public Window
{
public:
    enum Id
    {
        None, Theme, Language, Gear, Close,
        TileFirst = 10, // six tiles, in the order of Command::Area onwards
        Video = 16, LinesFirst, // 1080, 1440, 2160
        DelayFirst = 20, // 0, 3 and 5 seconds
        Recent = 25,
        Replace = 30, AreaKey, WidgetKey, AfterTools, AfterCopy, Png, Jpg, Folder, StartLink, DesktopLink, AutoUpdate, TestVersions, CheckUpdate, StartUp, Donate, Quit
    };
    struct Zone { RECT r; int id; };

    Surface back;
    float scale = 1;
    bool open = false; // is the settings menu unfolded?
    bool beside = false; // is it next to the capture screen, or open on its own?
    Command mode = Command::None; // what the capture screen is doing
    Screen screen = {};
    Home home;                    // always the bottom right to begin with. Dragging it lasts until it closes
    int delay = 0, hot = None, pressed = None, focus = None, recording = None;
    std::vector<Zone> zones;

    SIZE Size() const;
    void Render();
    void FitTo(const Screen& on); // on a small screen at a high zoom level, shrink rather than run off the edge
    void Show();
    void Place(); // into its corner, at whatever size it is now
    void Choose(int id);
    LRESULT On(UINT message, WPARAM w, LPARAM l) override;

private:
    int Px(float v) const { return (int)roundf(v * scale); }
    int ZoneAt(POINT p) const;
    void Refresh() { Render(); Dirty(); }
    void Row(int& y, S label, const wchar_t* note, const std::function<void(RECT)>& control, int id = None, int controlWidth = 0);
    void Toggle(RECT area, bool on, int id);
    void Pair(RECT area, const wchar_t* first, const wchar_t* second, bool secondOn, int firstId, int secondId);
    void Button(RECT r, const wstring& text, int id, bool active = false, Face face = Face::Ui);
    void IconButton(RECT r, Icon icon, int id, bool active = false);
    void Ring(RECT r, int id);
    RECT Flip(RECT r) const;
    void StopRecording();
    void ChooseFolder();
};
