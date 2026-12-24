//! Sound for recordings: what the PC is playing, the microphone, or both mixed together.
use crate::base::*;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::core::Result;

/// Stereo throughout.
pub const SAMPLE_RATE: i32 = 48000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Pc,
    Mic,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundProblem {
    None,
    Missing,
    Blocked,
}

// ---------------------------------------------------------------- placing sound in time

const CAPACITY: i64 = SAMPLE_RATE as i64 * 4;

struct Placed {
    ring: Vec<f32>,
    /// First frame not yet taken, first frame not yet filled.
    read: i64,
    next: i64,
    /// Packets in a row that seemed to be here already.
    early: i32,
    /// How far the time stamps are from where the sound sits, averaged.
    drift: f64,
    fresh: bool,
}

/// One source laid out on the recording's own clock. Sound arrives in packets that say when they were heard. Nothing at all
/// arrives while a PC is silent, and every device's clock runs slightly fast or slow, so packets are placed by their time,
/// never simply joined up. No Windows calls, so it can be tested alone.
pub struct SoundTrack(Mutex<Placed>);

impl Default for SoundTrack {
    fn default() -> Self {
        SoundTrack(Mutex::new(Placed { ring: vec![0.0; CAPACITY as usize * 2], read: 0, next: 0, early: 0, drift: 0.0, fresh: true }))
    }
}

impl SoundTrack {
    pub fn reset(&self) {
        let mut t = self.0.lock().unwrap();
        t.ring.fill(0.0);
        (t.read, t.next, t.early, t.drift, t.fresh) = (0, 0, 0, 0.0, true);
    }

    /// at: frames since the recording began. missing: frames the device seems to have lost just before these. No samples are silence.
    pub fn add(&self, samples: Option<&[f32]>, frames: i32, at: i64, missing: i32) {
        let jump = SAMPLE_RATE as i64 / 20; // 50 ms
        let slack = SAMPLE_RATE as f64 / 250.0; // 4 ms
        let mut guard = self.0.lock().unwrap();
        let t = &mut *guard;
        // A hole is left as it is, silent, so what follows stays in place. The time stamps, good to 10 ms, must tell the same story.
        if !t.fresh && missing > 0 && (at - t.next - missing as i64).abs() <= SAMPLE_RATE as i64 / 100 {
            t.next += missing as i64;
        }
        let off = at - t.next;
        let (mut from, mut adjust) = (0i32, 0);
        if t.fresh || off > jump {
            // the PC was silent before this
            t.next = at;
            t.drift = 0.0;
        } else if off < -jump {
            // Already have this part. But if that keeps happening, the mistake is here and not in the packets: believe them again.
            t.early += 1;
            if t.early > 10 {
                t.next = at;
            } else {
                from = (frames as i64).min(-off) as i32;
            }
            t.drift = 0.0;
        } else {
            // Time stamps wobble by several milliseconds from packet to packet. Only their average says anything. When the device's
            // clock runs slow or fast, one frame more or less per packet makes up for it, which nobody can hear.
            t.drift += (off as f64 - t.drift) / 32.0;
            adjust = if t.drift > slack { 1 } else if t.drift < -slack { -1 } else { 0 };
        }
        if t.next < t.read {
            // too late to use
            from = (frames as i64).min((from as i64).max(t.read - t.next)) as i32;
            t.next = t.read;
        }
        if off >= -jump || t.early > 10 {
            t.early = 0;
        }
        t.fresh = false;
        let mut put = |i: i32| {
            if t.next - t.read < CAPACITY {
                let to = (t.next.rem_euclid(CAPACITY) * 2) as usize;
                t.ring[to] = samples.map_or(0.0, |s| s[i as usize * 2]);
                t.ring[to + 1] = samples.map_or(0.0, |s| s[i as usize * 2 + 1]);
            }
            t.next += 1;
        };
        if from < frames && adjust > 0 {
            put(from);
        }
        if adjust < 0 {
            from += 1;
        }
        for i in from..frames {
            put(i);
        }
    }

    /// Where the next packet would go if it simply followed on.
    pub fn expected(&self) -> i64 {
        self.0.lock().unwrap().next
    }

    /// Adds the next stretch and moves on.
    pub fn mix_into(&self, out: &mut [f32], frames: i32) {
        let mut t = self.0.lock().unwrap();
        for i in 0..frames as usize {
            let from = (t.read.rem_euclid(CAPACITY) * 2) as usize;
            out[i * 2] += t.ring[from];
            out[i * 2 + 1] += t.ring[from + 1];
            t.ring[from] = 0.0; // whatever is not filled again stays silent
            t.ring[from + 1] = 0.0;
            t.read += 1;
        }
    }
}

const MEMORY: usize = 15;

/// Finds lost packets. A device numbers its frames, but at its own rate: a Bluetooth headset may count 160 where Windows hands
/// over 480. The typical step is learned as it goes; a much bigger one is a hole. Single odd steps do happen and mean nothing.
#[derive(Default)]
pub struct HoleFinder {
    /// The device's frames per frame of ours, lately.
    steps: [f64; MEMORY],
    seen: usize,
    previous: u64,
    previous_frames: i32,
}

impl HoleFinder {
    pub fn reset(&mut self) {
        *self = HoleFinder::default();
    }

    /// How many frames are missing just before this packet.
    pub fn before(&mut self, position: u64, frames: i32) -> i32 {
        let mut missing = 0;
        if self.previous_frames > 0 && position > self.previous {
            let now = (position - self.previous) as f64 / self.previous_frames as f64;
            let known = self.seen.min(MEMORY);
            if known >= 3 {
                let mut sorted = self.steps[..known].to_vec();
                sorted.sort_by(|a, b| a.total_cmp(b));
                let lost = (position - self.previous) as f64 / sorted[known / 2] - self.previous_frames as f64;
                if lost > self.previous_frames as f64 / 2.0 && lost < SAMPLE_RATE as f64 {
                    missing = lost.round() as i32;
                }
            }
            self.steps[self.seen % MEMORY] = now;
            self.seen += 1;
        }
        self.previous = position;
        self.previous_frames = frames;
        missing
    }
}

/// Rounds off peaks instead of cutting them, for when both sources are loud at once.
pub fn to_pcm(mut s: f32) -> i16 {
    let size = s.abs();
    if size > 0.8 {
        s = (0.8 + 0.2 * ((size - 0.8) / 0.2).tanh()).copysign(s);
    }
    (s * 32767.0).round_ties_even() as i16
}

// ---------------------------------------------------------------- devices

/// In the tests the microphone channel hears the PC instead, so they never listen to a room.
pub static PRETEND_MIC: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Device {
    all: Option<IMMDeviceEnumerator>,
    client: Option<IAudioClient>,
    packets: Option<IAudioCaptureClient>,
    id: String,
}

impl Device {
    fn id_of(device: Option<&IMMDevice>) -> String {
        unsafe {
            let Some(Ok(id)) = device.map(|d| d.GetId()) else { return String::new() };
            let said = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as *const _));
            said
        }
    }

    /// The console role, not the communications one: that would make Windows turn other programs down.
    fn default_of(&mut self, mut source: Source) -> Option<IMMDevice> {
        if PRETEND_MIC.load(Relaxed) {
            source = Source::Pc;
        }
        unsafe {
            if self.all.is_none() {
                self.all = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
            }
            self.all.as_ref()?.GetDefaultAudioEndpoint(if source == Source::Pc { eRender } else { eCapture }, eConsole).ok()
        }
    }

    fn open(&mut self, mut source: Source, listen: bool) -> Result<()> {
        self.close();
        if PRETEND_MIC.load(Relaxed) {
            source = Source::Pc;
        }
        let device = self.default_of(source).ok_or(windows::core::Error::from(ERROR_NOT_FOUND.to_hresult()))?;
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            // Windows converts every device to this one format, so a mono microphone or a surround system needs no special care.
            let format = WAVEFORMATEX {
                wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
                nChannels: 2,
                nSamplesPerSec: SAMPLE_RATE as u32,
                wBitsPerSample: 32,
                nBlockAlign: 8,
                nAvgBytesPerSec: SAMPLE_RATE as u32 * 8,
                cbSize: 0,
            };
            let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            if source == Source::Pc {
                flags |= AUDCLNT_STREAMFLAGS_LOOPBACK; // hear what is being played
            }
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000 /* 200 ms */, 0, &format, None)?;
            let packets: IAudioCaptureClient = client.GetService()?;
            if listen {
                client.Start()?;
            }
            self.id = Device::id_of(Some(&device));
            self.client = Some(client);
            self.packets = Some(packets);
        }
        Ok(())
    }

    fn close(&mut self) {
        if let Some(client) = self.client.take() {
            unsafe { _ = client.Stop() };
        }
        self.packets = None;
        self.id.clear();
    }
}

/// Could it be recorded? Opens the device but does not listen to it.
pub fn probe_sound(source: Source) -> SoundProblem {
    unsafe {
        let started = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = {
            let mut device = Device::default();
            let result = device.open(source, false);
            device.close();
            result
        };
        if started.is_ok() {
            CoUninitialize();
        }
        match result {
            Ok(()) => SoundProblem::None,
            Err(e) if e.code() == E_ACCESSDENIED => SoundProblem::Blocked,
            Err(_) => SoundProblem::Missing,
        }
    }
}

struct Shared {
    source: Source,
    track: SoundTrack,
    stop: AtomicBool,
    wanted: AtomicBool,
    opened: AtomicBool,
    lost: AtomicBool,
    begin: AtomicI64,
}

/// Listens to one source on a thread of its own, and follows it when the user plugs in headphones.
pub struct SoundSource {
    shared: Arc<Shared>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl SoundSource {
    pub fn new(source: Source) -> SoundSource {
        let shared = Shared { source, track: SoundTrack::default(), stop: AtomicBool::new(false), wanted: AtomicBool::new(true), opened: AtomicBool::new(false), lost: AtomicBool::new(false), begin: AtomicI64::new(0) };
        SoundSource { shared: Arc::new(shared), thread: Mutex::new(None) }
    }

    pub fn start(&self) {
        self.stop();
        let s = &self.shared;
        s.stop.store(false, Relaxed);
        s.opened.store(false, Relaxed);
        s.lost.store(false, Relaxed);
        s.begin.store(0, Relaxed);
        s.track.reset();
        let shared = self.shared.clone();
        *self.thread.lock().unwrap() = Some(std::thread::spawn(move || work(&shared)));
    }

    pub fn stop(&self) {
        self.shared.stop.store(true, Relaxed);
        let running = self.thread.lock().unwrap().take();
        if let Some(thread) = running {
            _ = thread.join();
        }
    }

    /// Waits for the device to open.
    pub fn ready(&self, mut milliseconds: i32) -> bool {
        while milliseconds > 0 && !self.shared.opened.load(Relaxed) {
            sleep(Duration::from_millis(5));
            milliseconds -= 5;
        }
        self.shared.opened.load(Relaxed)
    }

    /// What came before is thrown away.
    pub fn begin_at(&self, time: i64) {
        self.shared.begin.store(time, Relaxed);
    }
    pub fn want(&self, on: bool) {
        self.shared.wanted.store(on, Relaxed);
    }
    /// It was wanted, but at some point could not be heard.
    pub fn lost(&self) -> bool {
        self.shared.lost.load(Relaxed)
    }
    pub fn track(&self) -> &SoundTrack {
        &self.shared.track
    }
}

impl Drop for SoundSource {
    fn drop(&mut self) {
        self.stop();
    }
}

fn work(my: &Shared) {
    unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        {
            let mut device = Device::default();
            let (mut try_at, mut look_at) = (0u64, 0u64);
            let mut holes = HoleFinder::default();
            let mut first = true;
            while !my.stop.load(Relaxed) {
                if !first {
                    sleep(Duration::from_millis(5));
                }
                first = false;
                if !my.wanted.load(Relaxed) {
                    if device.client.is_some() {
                        device.close();
                    }
                    my.opened.store(false, Relaxed);
                    continue;
                }
                let now = ticks();
                if device.client.is_none() {
                    if now < try_at {
                        continue;
                    }
                    try_at = now + 500;
                    look_at = now + 1000;
                    let opened = device.open(my.source, true).is_ok();
                    my.opened.store(opened, Relaxed);
                    holes.reset();
                    if !opened {
                        my.lost.store(true, Relaxed);
                        continue;
                    }
                }
                let packets = device.packets.clone().unwrap();
                let mut failed = false;
                loop {
                    match packets.GetNextPacketSize() {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(_) => {
                            failed = true;
                            break;
                        }
                    }
                    let mut data = std::ptr::null_mut();
                    let (mut frames, mut flags) = (0u32, 0u32);
                    let (mut position, mut heard) = (0u64, 0u64); // heard: the moment of the first frame, on the same clock as the pictures
                    if packets.GetBuffer(&mut data, &mut frames, &mut flags, Some(&mut position), Some(&mut heard)).is_err() {
                        failed = true;
                        break;
                    }
                    let missing = holes.before(position, frames as i32);
                    let zero = my.begin.load(Relaxed);
                    if zero != 0 {
                        let timed = heard != 0 && flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0;
                        let at = if timed { (heard as i64 - zero) * SAMPLE_RATE as i64 / 10_000_000 } else { my.track.expected() };
                        let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                        let samples = (!silent).then(|| std::slice::from_raw_parts(data as *const f32, frames as usize * 2));
                        my.track.add(samples, frames as i32, at, missing);
                    }
                    _ = packets.ReleaseBuffer(frames);
                }
                // Unplugged, or the user picked another output: carry on with whatever is the default now.
                if failed {
                    device.close();
                    my.opened.store(false, Relaxed);
                    try_at = 0;
                } else if now >= look_at {
                    look_at = now + 1000;
                    let current = Device::id_of(device.default_of(my.source).as_ref());
                    if !current.is_empty() && current != device.id {
                        device.close();
                        my.opened.store(false, Relaxed);
                        try_at = 0;
                    }
                }
            }
            device.close();
        }
        CoUninitialize();
    }
}
