#pragma once
#include "snipt.h"
#include <atomic>
#include <mutex>

struct History : Window
{
    enum Id { None, Close, Clear, SnipFirst = 100 };                              // from there on, eight for every snip
    enum What { DoCopy, DoEdit, DoPin, DoSave, DoPlay, DoGif, DoShow };
    struct Action { Icon icon; S name; int what; };
    struct Tray { std::mutex lock; std::vector<std::pair<int, ImageRef>> ready; std::atomic<bool> stop{ false }; }; // from the thread that makes small pictures

    Surface back;
    float scale = 1;
    Screen screen = {};
    std::vector<Snip> snips;
    std::vector<ImageRef> thumbs;
    std::vector<bool> asked;
    std::shared_ptr<Tray> tray;
    int first = 0; // the row at the top
    int hot = None, pressed = None, focus = None, turned = 0;
    bool dragging = false;
    POINT from = {};
    std::vector<std::pair<RECT, int>> zones;

    static int IdOf(int index, int what) { return SnipFirst + index * 8 + what; }
    static int IndexOf(int id) { return (id - SnipFirst) / 8; }
    static int PartOf(int id) { return (id - SnipFirst) % 8; }

    SIZE Size() const;
    int ShownRows() const;
    void Load(std::vector<Snip> list);
    void Render();
    void Show();
    void Choose(int id);
    void KeyDown(UINT vk);
    void ScrollTo(int row);
    LRESULT On(UINT message, WPARAM w, LPARAM l) override;

private:
    int Px(float v) const { return (int)roundf(v * scale); }
    int Rows() const;
    RECT Flip(RECT r) const;
    int ZoneAt(POINT p) const;
    std::vector<Action> Actions(const Snip& snip) const;
    void FetchThumbs();
    void Refresh() { if (hwnd) { Render(); Dirty(); } }
};
