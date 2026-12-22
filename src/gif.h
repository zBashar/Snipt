// Turns a short recording into a GIF that repeats.
#pragma once
#include "snipt.h"
#include <atomic>

const int kGifSeconds = 60, kGifLongest = 960, kGifStep = 5; // at most a minute, 960 pixels, and a picture every 5 hundredths of a second

// Only what changes is stored, each time with the colours that part needs. That keeps files small and colours close.
class GifWriter
{
public:
    ~GifWriter() { Close(); }
    bool Open(const wstring& path, int width, int height);
    bool Add(const Argb* picture, int hundredths); // how long it stays
    bool Close();                                  // false if any of it could not be written
    int64_t Bytes() const { return bytes; }

private:
    HANDLE file = INVALID_HANDLE_VALUE;
    int w = 0, h = 0, wait = 0;
    int64_t bytes = 0;
    bool fine = false, first = true;
    std::vector<Argb> drawn;         // what the last pictures added up to
    std::vector<uint8_t> out, held;  // held: the latest picture, kept back until it is known how long it stays
    size_t heldWait = 0;             // where in it that goes
    void Flush(bool all);
    void Release();
    void Encode(const Argb* picture, RECT area, const std::vector<uint8_t>& changed);
};

bool HasMedia(); // some editions of Windows come without the parts that read and write video
SIZE GifSize(SIZE video, SIZE most);
enum class GifResult { Done, Stopped, TooLong, Unreadable, Unwritable };
GifResult MakeGif(const wstring& video, const wstring& gif, SIZE most, std::atomic<int>& percent, std::atomic<bool>& stop, int64_t* bytes = nullptr);
