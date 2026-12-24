// Snipt: a tiny screenshot tool for Windows. Everything shared between the source files lives here.
#pragma once
#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <windowsx.h>
#include <d2d1.h>
#include <d2d1helper.h>
#include <dwrite_3.h>
#include <wincodec.h>
#include <wrl/client.h>
#include <algorithm>
#include <climits>
#include <cmath>
#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <vector>

using Microsoft::WRL::ComPtr;
using std::wstring;
typedef uint32_t Argb; // 0xAARRGGBB, which is also the byte order of a 32-bit Windows bitmap

// ---------------------------------------------------------------- geometry
struct Pt { float x, y; };
inline int W(const RECT& r) { return r.right - r.left; }
inline int H(const RECT& r) { return r.bottom - r.top; }
inline RECT Box(int x, int y, int w, int h) { return RECT{ x, y, x + w, y + h }; }
inline RECT Grow(const RECT& r, int n) { return RECT{ r.left - n, r.top - n, r.right + n, r.bottom + n }; }
inline bool Has(const RECT& r, POINT p) { return PtInRect(&r, p) != 0; }
inline RECT Join(const RECT& a, const RECT& b) { RECT r; UnionRect(&r, &a, &b); return r; }
inline RECT Clip(const RECT& a, const RECT& b) { RECT r; IntersectRect(&r, &a, &b); return r; }
inline bool Empty(const RECT& r) { return r.right <= r.left || r.bottom <= r.top; }
inline RECT Shift(const RECT& r, int x, int y) { return RECT{ r.left + x, r.top + y, r.right + x, r.bottom + y }; }

// ---------------------------------------------------------------- pixels
struct Image
{
    int w = 0, h = 0;
    bool alpha = false; // true only for window grabs with rounded corners
    std::unique_ptr<Argb[]> px;
    Image(int width, int height) : w(width), h(height), px(new Argb[(size_t)width * height]) {}
    Argb* Row(int y) { return px.get() + (size_t)y * w; }
    const Argb* Row(int y) const { return px.get() + (size_t)y * w; }
};
typedef std::shared_ptr<Image> ImageRef;

ImageRef Crop(const Image& source, RECT area);
enum { TopLeft = 1, TopRight = 2, BottomLeft = 4, BottomRight = 8, AllCorners = 15 };
void RoundCorners(Image& image, float radius, int corners = AllCorners);

// ---------------------------------------------------------------- screens
struct Screen { RECT bounds, work; float scale; bool primary; };
enum class Canvas { None, Artboards, Preview }; // what a design or a video program has inside it
struct GrabbableWindow
{
    RECT bounds;
    bool rounded;
    HWND hwnd = nullptr;
    int caption = 0; // how far down its title bar goes
    Canvas canvas = Canvas::None;
};
std::vector<Screen> Screens();
Screen ScreenAt(const std::vector<Screen>& screens, POINT p);
RECT VirtualBounds(const std::vector<Screen>& screens);
ImageRef GrabScreen(RECT area);
ImageRef GrabByCapture(HMONITOR monitor); // hdr.cpp: one whole screen, read the way videos are
void RedoHdrScreens(Image& picture, RECT area);
std::vector<GrabbableWindow> VisibleWindows();
wstring ProgramOf(HWND window); // the name of its exe file
HWND FlyoutInFront(); // the Start menu, search, quick settings, notifications or Task View, when one is open
void PutAway(HWND flyout);
std::vector<RECT> FlyoutPanels(const Image& shot, RECT window, float scale); // what can be seen of it, in the picture's own coordinates

// ---------------------------------------------------------------- settings
// A place that means the same on every screen: so far in from two of its edges, at 100% zoom.
struct Home { int x = 16, y = 16; bool right = true, bottom = true; };

struct Settings
{
    bool replaceSnippingTool = true;
    bool copyRightAway = true; // or show the tools first. Ctrl does the other one
    bool jpg = false;
    bool dark = false;
    bool arabic = false;
    int videoLines = 0; // 1080, 1440 or 2160; 0 until chosen, which means whatever suits the screen
    bool videoPcSound = true, videoMic = false;
    bool startMenu = false; // the Start menu shortcut has been made once; deleting it is respected
    wstring exe;            // where Snipt last ran from, so its shortcuts can follow it
    int captures = 0; // retires the on-screen tips after a few captures
    bool autoUpdate = true;                   // look for a new version once a day
    bool testVersions = false;                // get them before everyone else, and look every hour
    int lastCheck = 0;                        // when it last looked, in hours
    int historyFrom = 0;                      // recordings older than this are not listed: when the list was last cleared
    int backdrop = 1, backdropRoom = 1;       // the look a snip was last given
    bool backdropShadow = true, backdropRound = true;
    UINT areaKey = 0; // low word: virtual key, high word: MOD_ flags, 0: not set
    UINT widgetKey = MAKELONG(VK_SNAPSHOT, MOD_CONTROL);
    UINT againKey = MAKELONG(VK_SNAPSHOT, MOD_SHIFT);
    wstring folder;
    void Load();
    void Save() const;
};
extern Settings settings;
wstring KeyName(UINT key);
bool StartsWithWindows();
void SetStartsWithWindows(bool on);
enum class Place { StartMenu, Desktop };
bool HasShortcut(Place place);
void SetShortcut(Place place, bool on);
bool WriteShortcut(const wstring& link);
void PrepareShortcuts(); // at startup: makes the Start menu one the first time, mends both if the exe moved

// ---------------------------------------------------------------- words
enum class S
{
    Area, FullScreen, LongPage, CopyText, PickColour, SameArea,
    HelpArea, HelpFull, HelpPage, HelpText, HelpColour, HelpSame, HelpVideo, HelpNone,
    Delay, Now, Settings, Replace, ReplaceNote, CaptureKey, WidgetKey, AfterSelecting, ShowTools, CopyNow,
    SaveAs, Folder, Change, StartWithWindows, Quit, NotSet, PressKeys, KeyTaken,
    Select, Arrow, Line, Rectangle, Ellipse, Pen, Highlighter, Text, Number, Blur, Undo, Redo, Pin, Save, Copy, Close,
    Copied, Saved, TextCopied, NoText, NoTextNote, ColourCopied, SaveFailed, SaveFailedNote, ClipboardBusy, ClipboardNote, OpenFolder,
    HintDrag, HintScroll, HintColour, HintPickColour, HintText, HintLongPage, HintLongPageMore,
    PageCopied, PartCopied, MouseMoved, PageChanged,
    Scrolling, StopScrolling, ScrollNothing, ScrollNothingNote, Theme, Language, Opacity, OcrMissing, OcrMissingNote,
    Colour, Size, OpenSnipt,
    RecordVideo, StopRecording, Record, Stop, PerMinute, Saving, HintVideo, VideoFailed, VideoFailedNote,
    DelayNote, CtrlTools, CtrlCopies, WithTools, SaveAsNote, SavedAndCopied, AddShortcut, StartMenu, Desktop,
    AutoUpdate, TestVersions, TestVersionsNote, CheckNow, Restart, VersionIs, Checking, IsLatest, IsReady, IsReadyNote, CannotCheck, CannotTrust, CannotReplace, Updated,
    PcSound, Microphone, NoMic, NoMicNote, MicBlocked, MicBlockedNote, NoPcSound, NoPcSoundNote, SoundMissing,
    History, HistoryNote, HistoryEmpty, HistoryEmptyNote, Clear, Edit, DragOut, Backdrop, Room, Shadow, Rounded,
    HidePrivate, LookingForPrivate, HiddenCount, NothingPrivate, CodeCopied, OpenLink,
    MakeGif, MakingGif, MakingGifNote, GifFailed, GifFailedNote, GifTooLong, GifTooLongNote, FileGone, FileGoneNote, Play, RecentSnips, HelpHistory,
    Count
};
const wchar_t* L(S id);
wstring Fill(S id, const wstring& value); // the words with # replaced

// ---------------------------------------------------------------- look: Kashkool's tokens
struct Palette { Argb bg, panel, raise, soft, ink, muted, accent, accentInk; };
const Palette& Colours();
struct Tint { Argb line, fill, darkLine, darkFill; Argb Line() const; Argb Fill() const; };
extern const Tint kBlue, kViolet, kPink, kTeal, kAmber, kCyan, kGreen, kSlate, kOrange;
const Argb kInk = 0xFF0D0D0D, kPaper = 0xFFE6E6E1, kOrangeInk = 0xFFD97757; // the last one for drawing, the same in both themes
inline Argb Accent() { return Colours().accent; } // orange in light, green in dark

enum class Icon
{
    Area, Monitor, LongPage, ScanText, Pipette, Again, Sliders, Moon, Sun, Close, Pointer, Arrow, Line, Rectangle,
    Ellipse, Pen, Highlighter, Text, Number, Blur, Undo, Redo, Pin, Save, Copy, Check, Folder, Quit, Alert, Video, RecordDot, StopSquare, Play, Speaker, SpeakerOff, Mic, MicOff,
    History, Backdrop, Hide, Shadow, Rounded, Gif, Link, Count
};
enum class Face { Ui, Mono };
enum class Align { Left, Centre, Right };

// A software-rendered bitmap. No graphics driver gets loaded, which is most of why Snipt stays small in memory.
class Surface
{
public:
    int w = 0, h = 0;
    ComPtr<ID2D1RenderTarget> rt;

    bool Create(int width, int height);
    void Free();
    void Pixels(const std::function<void(Argb* px, int stride)>& edit); // never between Begin and End
    void Begin(const RECT* clip = nullptr);
    void End();
    void Present(HDC dc, const RECT& area);
    ImageRef ToImage();

    void Fill(const RECT& r, Argb colour);
    void Frame(const RECT& r, Argb colour, int thickness = 1);
    void Draw(Icon icon, const RECT& box, float size, Argb colour, float stroke = 1.75f);
    void Write(const wstring& text, const RECT& box, float size, Argb colour, Align align = Align::Left, Face face = Face::Ui, bool wrap = false);
    void DrawImage(const Image& image, const RECT& at); // opaque, fitted exactly
    void Paper(const RECT& r, float scale); // the site's graph paper
    void Wordmark(float x, float y, float height, Argb ink);
    ID2D1SolidColorBrush* Brush(Argb colour);

private:
    ComPtr<IWICBitmap> bitmap;
    ComPtr<ID2D1SolidColorBrush> brush;
    bool clipped = false;
};

ID2D1Factory* D2D();
IDWriteFactory5* DWrite();
IWICImagingFactory* Wic();
ComPtr<IDWriteTextLayout> Layout(const wstring& text, float size, Face face, float maxWidth, bool wrap);
SIZE Measure(const wstring& text, float size, Face face = Face::Ui);
bool ReadsRightToLeft(const wstring& text);
D2D1_COLOR_F ToD2D(Argb c);
float Luminance(Argb c);

// ---------------------------------------------------------------- markup
enum class Tool { Select, Arrow, Line, Rectangle, Ellipse, Pen, Highlighter, Text, Number, Blur };
struct Shape
{
    Tool kind = Tool::Select;
    Argb colour = kOrangeInk;
    float size = 1;
    int number = 0;
    std::vector<Pt> points;
    wstring text;
    float roomRight = 0, roomLeft = 0; // text wraps here: how far it may run from where it was clicked
};
void DrawShape(ID2D1RenderTarget* rt, const Shape& shape, const Image& source);
RECT ShapeBounds(const Shape& shape);
bool ShapeHit(const Shape& shape, Pt p, float slack);
std::vector<Pt> ShapeHandles(const Shape& shape);
void MoveHandle(Shape& shape, int handle, Pt to);
ComPtr<IDWriteTextLayout> LabelLayout(const Shape& shape);
RECT LabelBox(const Shape& shape);
Pt LabelOrigin(const Shape& shape);
Argb InkOn(Argb fill);
// A picture set on a larger ground, with a shadow and rounded corners, ready to be shown to someone.
struct Backdrop
{
    int style = 0;  // 1 to kBackdrops, 0: none
    int room = 1;   // 0 to 2: how much of the ground shows around it
    bool shadow = true, round = true;
};
const int kBackdrops = 6;
int BackdropMargin(int w, int h, const Backdrop& look, float scale);
ImageRef Mount(const Image& picture, const Backdrop& look, float scale, const Image* plain = nullptr); // plain: without markup, for the look that takes its colour from the picture
ImageRef ShrinkTo(const Image& image, int w, int h); // averages, so thin lines and small text survive

ImageRef Flatten(const Image& source, RECT area, const std::vector<Shape>& shapes, float cornerRadius, int corners = AllCorners);

// ---------------------------------------------------------------- windows
struct Window
{
    HWND hwnd = nullptr;
    virtual ~Window() {}
    bool Open(DWORD exStyle, DWORD style, const RECT& r, const wchar_t* title);
    void Destroy();
    void Dirty(const RECT* r = nullptr) { if (hwnd) InvalidateRect(hwnd, r, FALSE); }
    virtual LRESULT On(UINT message, WPARAM w, LPARAM l);
};
void Cloak(HWND hwnd);
void Uncloak(HWND hwnd); // shows a window only once its first frame is painted, so it never flashes
void TakeForeground(HWND hwnd);

// ---------------------------------------------------------------- commands
enum class Command { None, Widget, Area, FullScreen, LongPage, CopyText, PickColour, SameArea, Folder, Quit, Video, CheckUpdate, Restart, History };
enum class Mode { Area, LongPage, CopyText, PickColour, Video };
enum class Finish { Cancel, Copy, Save, Pin, Text, LongPage, Colour, Video };
const UINT WM_SNIPT = WM_APP + 1; // wParam: Command, lParam: delay in seconds
const UINT WM_TRAY = WM_APP + 2, WM_TEXT_READY = WM_APP + 3, WM_SCROLL_DONE = WM_APP + 4, WM_PARTS = WM_APP + 5, WM_THUMBS = WM_APP + 6, WM_PRIVATE = WM_APP + 7;
extern HWND mainWindow;
void Run(Command command, int delay = 0);
void ApplyHotkeys();
void SuspendHotkeys();
bool HotkeyFailed(UINT key);
// Three quick presses of Esc, for when other programs should go on getting that key: counting down, or about to record.
struct EscapeTaps
{
    bool Enough(bool held, ULONGLONG now); // ask often. True once, at the third press

private:
    bool down = true; // held since before does not count
    int taps = 0;
    ULONGLONG last = 0;
};

void OpenOverlay(Mode mode);
bool OverlayIsOpen();
void OpenWidget();
void CloseWidget();
bool WidgetIsOpen();
bool WidgetJustLeft(); // it closed a moment ago because the user clicked its own icon in the tray
// The menu next to the capture screen: there while nothing is selected yet, gone as soon as something is.
void OpenWidgetBeside(const Screen& screen, Command mode, const std::vector<RECT>& clear); // clear: what it should not cover
void ShowWidgetBeside(bool visible);
void ChooseBeside(Command mode); // lights the tile of the mode in use
void RefreshWidget();
RECT WidgetRect();               // where the menu is right now, or empty
RECT PlaceAtHome(const Home& home, SIZE size, const Screen& screen);
Home HomeOf(const RECT& r, const Screen& screen);
bool HideFromCaptures(HWND hwnd);
bool OwnWindow(HWND hwnd);
bool CaptureWith(Command mode); // changes what the open capture screen does. False when there is none
void CancelCapture();
wstring UpdateNote();            // what the menu says about updates right now
bool UpdateIsReady();
void OpenPin(ImageRef image, POINT at);
enum class ToastKind { Done, Problem, Wait }; // Wait shows its note as a countdown
struct Note
{
    ToastKind kind = ToastKind::Done;
    wstring title, text;
    ImageRef image;
    wstring file;          // saved here
    wstring copy;          // or only here, for pasting and dragging
    wstring link;          // what a QR code leads to
    wstring hint;          // a Wait note with one stays until it is replaced or clicked away
    bool restart = false;  // offers to restart into a new version
    SIZE gif = {};         // offers to turn the recording into a GIF, no larger than this
};
void ShowToast(const Note& note);
void ShowToast(ToastKind kind, const wstring& title, const wstring& note);
bool UpdateToast(const wstring& text); // changes what is on screen now. False when it has been closed
enum class PageEnd { Whole, Stopped, MouseMoved, PageChanged };
void StartLongPage(RECT area); // answers with WM_SCROLL_DONE, wParam: PageEnd, lParam: new ImageRef
HWND RecorderWindow(); // null when nothing is being recorded
int RecordMain(RECT area); // recording runs as its own process, so its memory goes back to Windows afterwards
struct SeenWord { float x; wstring text; };
wstring ReadingOrder(std::vector<SeenWord> line); // words as seen on screen in, a sentence in the right order out
enum class Read { Text, NoLanguage, Code };
void ReadTextAsync(ImageRef image); // text, or what a QR code says. Answers with WM_TEXT_READY, lParam: new wstring, wParam: Read
std::vector<wstring> ReadCodes(const Image& image);  // every QR code in it, from top to bottom
struct Span { size_t from, to; };
std::vector<Span> PrivateSpans(const wstring& line); // where its e-mail addresses and phone numbers are
struct PrivateAreas { bool missing = false; int ticket = 0; std::vector<RECT> areas; };
void FindPrivateAsync(HWND who, ImageRef image, int ticket); // answers with WM_PRIVATE, lParam: new PrivateAreas

bool CopyImage(const Image& image, const SYSTEMTIME* taken = nullptr, wstring* file = nullptr); // copying one capture again replaces its file
void Remember(const Image& image, const SYSTEMTIME* taken); // keeps it for the history without copying it
struct Snip { wstring path, name; SYSTEMTIME taken; bool saved; }; // saved: it is the user's own file, not one kept for a week
std::vector<Snip> RecentSnips(); // the newest first
bool CopySnip(const Snip& snip, ImageRef image); // the same picture or recording again
void ForgetSnips();
ImageRef LoadImageFile(const wstring& path, SIZE cover = {}); // with a size: shrunk, but still large enough to cover it
void SweepCopies(); // forgets the files of old copies
bool CopyText(const wstring& text);
bool CopyFilePath(const wstring& path); // so the file itself can be pasted
std::vector<BYTE> Encode(const Image& image, bool jpg);
wstring SaveImage(const Image& image); // returns the path, or empty on failure
void Reveal(const wstring& file);
void DeliverImage(ImageRef image, bool save);
bool DragOut(HWND from, const wstring& file, const Image* picture); // until it is dropped. True if someone took it
bool StartSelf(const wstring& arguments);
void EditImage(ImageRef image); // back into the tools
bool FitsAScreen(const Image& image);
void OpenHistory();
void CloseHistory();
bool HistoryIsOpen();
int GifMain(const wstring& video, SIZE most); // its own process as well
bool IsLink(const wstring& text); // a web address and nothing else
bool OpenLink(const wstring& link);

// ---------------------------------------------------------------- long pages
class Stitcher
{
public:
    enum { Lost = -1, Still = 0 };
    Stitcher(const Argb* frame, int width, int height);
    int Add(const Argb* frame, int expected = 0); // rows gained, Still or Lost
    int Height() const { return (int)(page.size() / w); }
    ImageRef ToImage() const;

private:
    static const int Bands = 8;
    struct Mark { uint64_t hash; bool blank; };
    int w, h;
    std::vector<Argb> page;
    std::vector<Mark> last;
    std::vector<Mark> Scan(const Argb* frame) const;
};
