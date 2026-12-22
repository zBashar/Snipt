// What the tests share: counting, screenshots, and a pretend desktop with a capture screen on it.
#pragma once
#include "../src/overlay.h"
#include <cstdio>

extern int failures, checks;
void Failed(const char* file, int line, const char* what);
#define CHECK(x) do { checks++; if (!(x)) Failed(__FILE__, __LINE__, #x); } while (0)

void Shot(Surface& surface, const wchar_t* name);
ImageRef Desktop(int w, int h, float scale);

static const HWND kFolder = (HWND)(ULONG_PTR)0x7FFFFFF1; // stands for the first window on the pretend desktop

struct Rig
{
    Overlay overlay;
    Finish finish = Finish::Cancel;
    ImageRef result;
    RECT where = {};
    Argb colour = 0;
    ImageRef desktop;
    int count = 0;

    Rig(Mode mode, float scale = 1, int w = 1600, int h = 900)
        : overlay(mode, [this](Finish f, ImageRef i, RECT r, Argb c) { finish = f; result = i; where = r; colour = c; count++; })
    {
        desktop = Desktop(w, h, scale);
        std::vector<Screen> screens = { { Box(0, 0, w, h), Box(0, 0, w, h - (int)(48 * scale)), scale, true } };
        auto px = [&](float v) { return (int)(v * scale); };
        std::vector<GrabbableWindow> windows = { { Box(px(140), px(90), px(860), px(520)), true, kFolder, px(32) }, { Box(px(1060), px(260), px(380), px(380)), true } };
        overlay.Load(desktop, screens, windows, { px(300), px(200) });
    }
    void DragFrom(POINT a, POINT b, bool shift = false)
    {
        overlay.Drag(a, shift);
        overlay.Down(a);
        overlay.Drag({ (a.x + b.x) / 2, (a.y + b.y) / 2 }, shift);
        overlay.Drag(b, shift);
        overlay.Up(b, false);
    }
    void Press(int id)
    {
        for (auto& item : overlay.items)
            if (item.id == id)
            {
                POINT p = { (item.r.left + item.r.right) / 2, (item.r.top + item.r.bottom) / 2 };
                overlay.Drag(p, false);
                overlay.Down(p);
                overlay.Up(p, false);
                return;
            }
        CHECK(!"button not found");
    }
    void Picture(const wchar_t* name)
    {
        overlay.Render(Box(0, 0, overlay.back.w, overlay.back.h));
        Shot(overlay.back, name);
    }
};
