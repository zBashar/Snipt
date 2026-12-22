// Records part of a screen to an MP4 at exactly 60 frames a second.
#pragma once
#include "snipt.h"
#include "sound.h"
#include <atomic>
#include <thread>

const int kFramesPerSecond = 60;

RECT VideoArea(RECT wanted, const std::vector<Screen>& screens); // one screen, even sides, not too small
SIZE VideoSize(int width, int height, int lines);                // the picture in the file: its shorter side is exactly this many lines
int VideoLines(const Screen& screen);                            // what the user chose, or the closest to this screen
int VideoBitrate(SIZE picture);

class Recorder
{
public:
    enum Problem { None, NoGraphics, NoEncoder, WriteFailed };
    struct Counts { int frames = 0, repeated = 0, skipped = 0; }; // skipped slots are the only ones that cost smoothness

    ~Recorder() { Stop(); }
    void Start(RECT area, int lines, bool pcSound, bool microphone, const wstring& path); // the area must come from VideoArea
    void Hear(Source source, bool on) { (source == Source::Pc ? pc : mic).Want(on); }       // while recording with sound
    void Stop();                                             // returns once the file is complete
    bool Running() const { return running; }                 // turns false by itself if something goes wrong
    double Seconds() const { return written / (double)kFramesPerSecond; }

    Problem problem = None; // read after Stop
    Counts counts;
    bool soundMissing = false; // a chosen source could not be heard, at least for a while
    bool bordered = true; // Windows is drawing its yellow frame round the screen, because this version will not leave it out

private:
    void Work(RECT area, int lines, bool pcSound, bool microphone, wstring path);
    SoundSource pc{ Source::Pc }, mic{ Source::Mic };
    std::thread thread;
    std::atomic<bool> running{ false }, stop{ false };
    std::atomic<int> written{ 0 };
};
