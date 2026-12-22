// Sound for recordings: what the PC is playing, the microphone, or both mixed together.
#pragma once
#include <atomic>
#include <cstdint>
#include <mutex>
#include <thread>
#include <vector>

const int kSampleRate = 48000; // stereo throughout

enum class Source { Pc, Mic };
enum class SoundProblem { None, Missing, Blocked };

SoundProblem ProbeSound(Source source); // could it be recorded? Opens the device but does not listen to it

// One source laid out on the recording's own clock. Sound arrives in packets that say when they were heard. Nothing at all
// arrives while a PC is silent, and every device's clock runs slightly fast or slow, so packets are placed by their time,
// never simply joined up. No Windows calls, so it can be tested alone.
class SoundTrack
{
public:
    void Reset();
    // at: frames since the recording began. missing: frames the device seems to have lost just before these. Null samples are silence.
    void Add(const float* samples, int frames, int64_t at, int missing = 0);
    int64_t Expected(); // where the next packet would go if it simply followed on
    void MixInto(float* out, int frames);                   // adds the next stretch and moves on

private:
    static const int Capacity = kSampleRate * 4;
    std::vector<float> ring = std::vector<float>(Capacity * 2);
    std::mutex lock;
    int64_t read = 0, next = 0; // first frame not yet taken, first frame not yet filled
    int early = 0;    // packets in a row that seemed to be here already
    double drift = 0; // how far the time stamps are from where the sound sits, averaged
    bool fresh = true;
};

// Finds lost packets. A device numbers its frames, but at its own rate: a Bluetooth headset may count 160 where Windows hands
// over 480. The typical step is learned as it goes; a much bigger one is a hole. Single odd steps do happen and mean nothing.
class HoleFinder
{
public:
    void Reset() { *this = HoleFinder(); }
    int Before(uint64_t position, int frames); // how many frames are missing just before this packet

private:
    static const int Memory = 15;
    double steps[Memory] = {}; // the device's frames per frame of ours, lately
    int seen = 0;
    uint64_t previous = 0;
    int previousFrames = 0;
};

int16_t ToPcm(float sample); // rounds off peaks instead of cutting them, for when both sources are loud at once

// Listens to one source on a thread of its own, and follows it when the user plugs in headphones.
class SoundSource
{
public:
    explicit SoundSource(Source source) : source(source) {}
    ~SoundSource() { Stop(); }
    void Start();
    void Stop();
    bool Ready(int milliseconds); // waits for the device to open
    void BeginAt(int64_t time) { begin = time; } // what came before is thrown away
    void Want(bool on) { wanted = on; }
    bool Lost() const { return lost; } // it was wanted, but at some point could not be heard

    SoundTrack track;

private:
    void Work();
    const Source source;
    std::thread thread;
    std::atomic<bool> stop{ false }, wanted{ true }, opened{ false }, lost{ false };
    std::atomic<int64_t> begin{ 0 };
};
