// What a window is made of: its panels, lists and toolbars, so that one of them can be captured on its own.
#pragma once
#include "snipt.h"

struct Part
{
    HWND window;          // the window it is in
    RECT r;
    bool panel = false;   // what people mean by "that panel". Anything else takes a turn of the mouse wheel to reach
    bool scrolls = false; // there is more of it below what can be seen
};

// The windows inside a window. The answer is immediate, but newer programs draw everything into one.
std::vector<Part> ChildWindows(HWND window);

// Asks the program itself about the rest, the way a screen reader does. That happens on a thread of its own, because a busy
// program can take its time to answer. It reads where things are and what kind they are, never what they say.
class PartFinder
{
public:
    explicit PartFinder(HWND tell); // gets a WM_PARTS when there is something new to collect
    ~PartFinder();
    void Look(HWND window, RECT bounds, POINT p); // all in screen coordinates
    std::vector<Part> Collect();

    struct State;

private:
    std::shared_ptr<State> state;
};
