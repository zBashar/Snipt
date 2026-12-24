#pragma once
#include "snipt.h"

struct Toast : Window
{
    enum Id { None, DoPin, DoShow, DoSave, DoPlay, DoRestart, DoOpen, DoEdit, DoGif };
    struct Action { Icon icon; S name; int id; };

    Surface back;
    float scale = 1;
    Note note;
    Argb swatch = 0; // shown instead of a tick when a colour was copied
    int hot = None;
    bool over = false; // the pointer is on it
    POINT pressed = { INT_MIN, 0 };
    std::vector<std::pair<RECT, int>> zones;

    int Px(float v) const;
    SIZE Size() const;
    std::vector<Action> Actions() const;
    const wstring& Draggable() const { return note.file.empty() ? note.copy : note.file; } // the file behind it, if there is one
    void Render();
    void LeaveAfter(int ms);
    LRESULT On(UINT message, WPARAM w, LPARAM l) override;
};

struct Pin : Window
{
    ImageRef image;
    float zoom = 1;
    int opacity = 100;

    void Place(POINT anchor, float next);
    void Fade(int percent);
    LRESULT On(UINT message, WPARAM w, LPARAM l) override;
};

// An orange frame just outside an area. It is hollow, so whatever is inside still gets the mouse, and never appears in captures.
struct Outline : Window
{
    void Around(RECT area, float scale);
    LRESULT On(UINT message, WPARAM w, LPARAM l) override;
};

void SweepPins();
bool ToastIsOpen();
void CloseToast();
