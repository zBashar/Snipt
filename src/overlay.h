// The frozen screen the user selects and marks up on.
#pragma once
#include "parts.h"

class Overlay : public Window
{
public:
    enum class Stage { Hover, Drag, Ready };
    typedef std::function<void(Finish finish, ImageRef image, RECT onScreen, Argb colour)> Done;

    Overlay(Mode mode, Done done) : mode(mode), done(std::move(done)) {}

    void Load(ImageRef image, const std::vector<Screen>& allScreens, const std::vector<GrabbableWindow>& allWindows, POINT cursor);
    void LoadPicture(ImageRef behind, const std::vector<Screen>& allScreens, RECT where, int itsCorners, POINT cursor); // an earlier snip, back to be marked up
    void Show();

    // Input, in pixels of the frozen image. Kept apart from window messages so tests can drive it.
    void Down(POINT p);
    void Drag(POINT p, bool shift);
    void Up(POINT p, bool ctrl);
    void DoubleClick(POINT p);
    void RightClick();
    void Wheel(int notches);
    bool KeyDown(UINT vk, bool ctrl, bool shift);
    void Type(wchar_t c);
    void Render(const RECT& r);
    void SetMode(Mode next);
    void TakeScreen(); // all of the screen the pointer is on
    void FlipTools();  // Ctrl: show the tools after selecting, or don't, whichever is not the setting
    bool Learn(std::vector<Part> parts, POINT origin = {}); // what a window turned out to be made of. True if any of it is news
    RECT Pointed() const { return hovered; } // what a click would take
    void Complete(Finish finish);
    void Hide(const PrivateAreas& found); // covers what was found, in one step that can be undone
    ImageRef Result() const;              // what would be copied now

    LRESULT On(UINT message, WPARAM w, LPARAM l) override;

    Surface back;
    Stage stage = Stage::Hover;
    Tool tool = Tool::Select;
    RECT selection = {};
    std::vector<Shape> shapes;
    bool hint = false;
    std::function<void(bool waiting)> onWaiting;    // told when a selection starts, and when it is given up again
    std::function<bool(ImageRef)> onCopy;           // puts the selection on the clipboard
    bool copied = false;                            // is what is on screen also on the clipboard?
    void Autocopy();
    std::function<void(Command)> onKey;             // 1 to 8, for whoever owns the menu
    std::function<void(ImageRef, int ticket)> onHide; // looks for e-mail addresses and phone numbers, and answers with Hide
    std::function<void(const Backdrop&)> onLook;    // told when another background is chosen, to remember it
    Backdrop look;                                  // the background to use when there is one
    bool mounted = false;                           // is there one?
    bool Waiting() const { return stage == Stage::Hover && grab == None && !finished; } // nothing chosen yet

    struct Item { RECT r; int id; Icon icon; S name; const wchar_t* key; };
    std::vector<Item> items; // the toolbar, as last laid out

private:
    enum Id { ToolFirst = 0, ActUndo = 100, ActRedo, ActLongPage, ActText, ActPin, ActSave, ActClose, ActCopy, ActBackdrop, ActHide,
        ColourFirst = 200, SizeFirst = 300, StyleFirst = 400, RoomFirst = 500, ActShadow = 600, ActRounded };
    enum Grab { None, NewArea, MoveArea, Edge, Press, DrawNew, MoveShape, Handle };

    Mode mode;
    Done done;
    ImageRef shot;
    RECT area = {}; // the whole desktop, in screen coordinates
    std::vector<Screen> screens;
    std::vector<GrabbableWindow> windows;
    POINT mouse = {};
    RECT hovered = {};
    int hoveredCorners = 0, corners = 0; // the ones that are a window's rounded corners
    bool finished = false, flipped = false;

    bool picture = false;   // marking up an earlier snip, not the screen
    RECT limit = {};        // the selection stays inside this: the whole desktop, or that snip
    int limitCorners = 0;
    bool framing = false;   // choosing the background, with the finished picture on show
    ImageRef preview;       // that picture, at the size it is shown
    RECT shown = {};        // and where
    SIZE finalSize = {};
    ImageRef chips[kBackdrops]; // a small sample of each background
    wstring said;           // a word next to the size, for a moment
    int ticket = 0;         // of the latest search for private things
    bool looking = false;
    POINT lookingFrom = {};

    std::unique_ptr<PartFinder> finder;
    std::vector<HWND> asked;
    std::vector<Part> known;  // every part found so far
    std::vector<RECT> searched; // where artboards and pictures have been looked for
    std::vector<RECT> levels; // what is under the pointer, from the whole screen down to the smallest part
    RECT held = {};           // chosen with the wheel, and kept until the pointer leaves it
    int heldIn = -1, turned = 0;

    Grab grab = None;
    POINT from = {};
    RECT fromSelection = {};
    int edges = 0;
    Shape fromShape;
    bool moved = false, saved = false;
    int handle = 0;

    int selected = -1, editing = -1;
    size_t caret = 0;
    bool caretOn = true, wasEmptyEdit = false;
    int colour = 0, markerColour = 3, size = 1;
    std::vector<std::vector<Shape>> past, future;

    std::vector<RECT> groups;
    int hot = -1, pressed = -1, tip = -1;
    ULONGLONG tipHidden = 0;
    float scale = 1;
    uint64_t copiedPrint = 0;

    // state
    void Change(const std::function<void()>& change);
    void Touch();
    void DirtyArea(const RECT& r) { if (hwnd && !Empty(r)) InvalidateRect(hwnd, &r, FALSE); }
    RECT Lit() const { return framing ? RECT{} : stage == Stage::Hover ? hovered : selection; } // brighter than the rest: fully once it is selected
    RECT Framed() const { return framing ? shown : stage == Stage::Hover ? hovered : selection; } // outlined, with its size
    void Compose();         // works out the preview
    void ToggleBackdrop();
    void SetLook(const std::function<void()>& change);
    void AskHide();
    void Say(const wstring& word);
    int WindowAt(POINT p) const;
    void Ask(POINT p);
    bool LookForFrames(POINT p);
    void HoverAt(POINT p);
    void Selected(bool ctrl);
    wstring BadgeWord() const;
    void Checkpoint();
    void Travel(std::vector<std::vector<Shape>>& back, std::vector<std::vector<Shape>>& forth);
    void Choose(int id);
    void TakeHovered();
    uint64_t Fingerprint() const; // changes when the picture that would be copied does
    void PickTool(Tool t);
    void SetColour(int index);
    void SetSize(int index);
    int& ColourIndex() { return ActiveKind() == Tool::Highlighter ? markerColour : colour; }
    Tool ActiveKind() const { return selected >= 0 ? shapes[selected].kind : tool; }
    float SizeOf(Tool kind) const;
    void StartText(POINT p);
    void EditText(int index);
    void EndText();
    int ItemAt(POINT p) const;
    int EdgesAt(POINT p) const;
    bool OptionsShown() const;

    // layout and drawing
    void LayoutBar();
    const Screen& ScreenOf(POINT p) const;
    RECT BadgeBox() const;
    RECT LoupeBox() const;
    RECT TipBox() const;
    RECT HintBox() const;
    wstring HintText() const;
    wstring HintMore() const; // a second line, where one is not enough
    bool LoupeShown() const;
    void DrawFrame(const RECT& r);
    void DrawBar(const RECT& r);
    void DrawLoupe();
    void DrawHandles();
    void DrawCaret();
    int Px(float v) const { return (int)roundf(v * scale); }
    HCURSOR Cursor() const;
};
