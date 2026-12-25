//! Screen to MP4. Windows hands over a picture whenever the screen changes, which can be 240 times a second or not at all.
//! Video needs exactly 60 a second. So time is cut into slots of 1/60 s, each new picture is filed under the slot it was
//! shown in, and a separate loop writes one frame per slot, repeating the last picture when nothing changed. Sorting by the
//! time a picture was shown, not the time it arrived, is what keeps motion even on 99 Hz or 240 Hz screens.
//! Everything stays on the graphics card, from the screen to the encoder.
use crate::base::*;
use crate::capture::Screen;
use crate::gif::has_media;
use crate::hdr::{item_for_monitor, texture_of, wrapped};
use crate::late;
use crate::settings::settings;
use crate::sound::*;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;
use windows::Foundation::Metadata::ApiInformation;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Power::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{BOOL, HSTRING, Interface, Result};

pub const FRAMES_PER_SECOND: i32 = 60;
/// Windows counts time in tenths of a microsecond.
const SECOND: i64 = 10_000_000;

fn now() -> i64 {
    let (mut count, mut rate) = (0i64, 0i64);
    unsafe {
        _ = QueryPerformanceCounter(&mut count);
        _ = QueryPerformanceFrequency(&mut rate);
    }
    let rate = rate.max(1);
    (count / rate) * SECOND + (count % rate) * SECOND / rate
}

fn slot_time(slot: i64) -> i64 {
    slot * SECOND / FRAMES_PER_SECOND as i64
}

// ---------------------------------------------------------------- size

/// One screen, even sides, not too small.
pub fn video_area(wanted: Rect, screens: &[Screen]) -> Rect {
    let mut screen = screens[0].bounds;
    let mut most = -1i64;
    for s in screens {
        let part = wanted.clip(&s.bounds);
        let size = if part.empty() { 0 } else { part.w() as i64 * part.h() as i64 };
        if size > most {
            most = size;
            screen = s.bounds;
        }
    }
    let mut r = wanted.clip(&screen);
    if r.empty() {
        r = screen;
    }
    // Encoders refuse very small pictures and odd sides. Grow around the middle, then nudge back on screen.
    let (w, h) = (r.w().max(160).min(screen.w()) & !1, r.h().max(128).min(screen.h()) & !1);
    let x = (r.left + (r.w() - w) / 2).min(screen.right - w).max(screen.left);
    let y = (r.top + (r.h() - h) / 2).min(screen.bottom - h).max(screen.top);
    bx(x, y, w, h)
}

/// The picture in the file. "1080p" means the file really is 1080 lines, whatever was selected: an area of a big screen is
/// scaled down to it, a small one is scaled up. Portrait areas get 1080 across instead. H.264 ends at 4096 pixels a side, so
/// very wide ones stop there.
pub fn video_size(width: i32, height: i32, lines: i32) -> Size {
    let limit = 4096.0 / width.max(height) as f64;
    let scale = (lines as f64 / width.min(height) as f64).min(limit);
    Size { w: 2.max((width as f64 * scale / 2.0).round() as i32 * 2), h: 2.max((height as f64 * scale / 2.0).round() as i32 * 2) }
}

/// What the user chose, or the closest to this screen.
pub fn video_lines(screen: &Screen) -> i32 {
    let chosen = settings().video_lines;
    if chosen == 1080 || chosen == 1440 || chosen == 2160 {
        return chosen;
    }
    let own = screen.bounds.w().min(screen.bounds.h());
    if own >= 2160 { 2160 } else if own >= 1440 { 1440 } else { 1080 }
}

/// Bits per pixel, so every size looks equally good. This is a ceiling: a still screen takes a fraction of it.
pub fn video_bitrate(picture: Size) -> i32 {
    (picture.w as f64 * picture.h as f64 * FRAMES_PER_SECOND as f64 * 0.14).clamp(2e6, 120e6) as i32
}

// ---------------------------------------------------------------- the screen

const KEPT: usize = 8;

struct FeedState {
    kept: Vec<(ID3D11Texture2D, i64)>,
    current: ID3D11Texture2D,
    gpu: Option<ID3D11DeviceContext>,
    part: D3D11_BOX,
    first: bool,
    start: i64,
}
unsafe impl Send for FeedState {}

struct ScreenFeed {
    state: Arc<Mutex<FeedState>>,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    arrived: i64,
    bordered: bool,
    /// What is being filmed. Kept for as long as the filming lasts.
    _item: GraphicsCaptureItem,
}

fn take(from: &Direct3D11CaptureFramePool, state: &Mutex<FeedState>) -> Result<()> {
    let frame = from.TryGetNextFrame()?;
    let screen = texture_of(&frame)?;
    let mut s = state.lock().unwrap();
    let Some(gpu) = s.gpu.clone() else { return Ok(()) };
    unsafe {
        if s.start == 0 {
            // before recording begins, only the latest picture matters
            gpu.CopySubresourceRegion(&s.current, 0, 0, 0, 0, &screen, 0, Some(&s.part));
            s.first = true;
            return Ok(());
        }
        let shown = frame.SystemRelativeTime()?.duration - s.start;
        let slot = if shown <= 0 { 0 } else { (shown * FRAMES_PER_SECOND as i64 + SECOND / 2) / SECOND }; // the nearest one
        let k = slot as usize % KEPT;
        gpu.CopySubresourceRegion(&s.kept[k].0, 0, 0, 0, 0, &screen, 0, Some(&s.part));
        s.kept[k].1 = slot;
    }
    Ok(())
}

impl ScreenFeed {
    /// area is relative to the monitor.
    fn open(device: &ID3D11Device, context: &ID3D11DeviceContext, monitor: HMONITOR, area: Rect) -> Result<ScreenFeed> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: area.w() as u32,
                Height: area.h() as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            };
            let texture = || -> Result<ID3D11Texture2D> {
                let mut made = None;
                device.CreateTexture2D(&desc, None, Some(&mut made))?;
                made.ok_or(E_FAIL.into())
            };
            let mut kept = Vec::new();
            for _ in 0..KEPT {
                kept.push((texture()?, -1));
            }
            let part = D3D11_BOX { left: area.left as u32, top: area.top as u32, front: 0, right: area.right as u32, bottom: area.bottom as u32, back: 1 };
            let state = Arc::new(Mutex::new(FeedState { kept, current: texture()?, gpu: Some(context.clone()), part, first: false, start: 0 }));

            let item = item_for_monitor(monitor)?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&wrapped(device)?, DirectXPixelFormat::B8G8R8A8UIntNormalized, 4, item.Size()?)?;
            let theirs = state.clone();
            let arrived = pool.FrameArrived(&TypedEventHandler::new(move |sender: windows::core::Ref<Direct3D11CaptureFramePool>, _| {
                if let Some(from) = sender.as_ref() {
                    _ = take(from, &theirs); // the screen went away? the last picture simply stays
                }
                Ok(())
            }))?;
            let session = pool.CreateCaptureSession(&item)?;
            let kind = HSTRING::from("Windows.Graphics.Capture.GraphicsCaptureSession");
            let mut bordered = true;
            // nice to have, not needed
            if ApiInformation::IsPropertyPresent(&kind, &HSTRING::from("IsBorderRequired")).unwrap_or(false) {
                _ = session.SetIsBorderRequired(false);
                bordered = session.IsBorderRequired().unwrap_or(true);
            }
            if ApiInformation::IsPropertyPresent(&kind, &HSTRING::from("MinUpdateInterval")).unwrap_or(false) {
                _ = session.SetMinUpdateInterval(TimeSpan { duration: 10_000 });
            }
            session.StartCapture()?;
            Ok(ScreenFeed { state, pool, session, arrived, bordered, _item: item })
        }
    }

    fn close(&self) {
        _ = self.pool.RemoveFrameArrived(self.arrived);
        _ = self.session.Close();
        _ = self.pool.Close();
        self.state.lock().unwrap().gpu = None;
    }

    fn has_picture(&self) -> bool {
        self.state.lock().unwrap().first
    }
    fn begin_at(&self, time: i64) {
        self.state.lock().unwrap().start = time;
    }

    /// The picture to show in this slot, and whether the screen changed.
    fn picture_for(&self, slot: i64) -> (ID3D11Texture2D, bool) {
        let s = self.state.lock().unwrap();
        let k = &s.kept[slot as usize % KEPT];
        let fresh = k.1 == slot;
        if let (true, Some(gpu)) = (fresh, &s.gpu) {
            unsafe { gpu.CopyResource(&s.current, &k.0) };
        }
        (s.current.clone(), fresh)
    }
}

// ---------------------------------------------------------------- the file

pub struct VideoWriter {
    writer: IMFSinkWriter,
    pictures: IMFVideoSampleAllocatorEx,
    video_device: ID3D11VideoDevice,
    video: ID3D11VideoContext,
    kinds: ID3D11VideoProcessorEnumerator,
    converter: ID3D11VideoProcessor,
    input: Option<ID3D11VideoProcessorInputView>,
    source: Option<ID3D11Texture2D>,
    stream: u32,
    sound_stream: u32,
    _manager: IMFDXGIDeviceManager,
}

impl VideoWriter {
    pub fn open(gpu: &ID3D11Device, context: &ID3D11DeviceContext, path: &str, w: i32, h: i32, lines: i32, sound: bool) -> Result<VideoWriter> {
        unsafe {
            let picture = video_size(w, h, lines);
            let (out_w, out_h) = (picture.w as u32, picture.h as u32);
            let rate = FRAMES_PER_SECOND as u32;

            let (token, manager) = late::mf_device_manager()?;
            manager.ResetDevice(gpu, token)?;
            let how = late::mf_attributes(4)?;
            how.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            how.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            how.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
            let writer = late::mf_sink_writer(path, &how)?;

            let (file, raw) = (late::mf_media_type()?, late::mf_media_type()?);
            for kind in [&file, &raw] {
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                late::pair(kind, &MF_MT_FRAME_SIZE, out_w, out_h);
                late::pair(kind, &MF_MT_FRAME_RATE, rate, 1);
                late::pair(kind, &MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
                kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?; // said out loud, so players show the right colours
                kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            }
            let bits = video_bitrate(picture) as u32;
            file.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            file.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
            file.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            raw.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            let stream = writer.AddStream(&file)?;

            let encoder = late::mf_attributes(4)?;
            encoder.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32)?; // a still screen costs almost nothing
            encoder.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, bits)?;
            encoder.SetUINT32(&CODECAPI_AVEncMPVGOPSize, rate * 2)?; // a key frame every 2 s keeps scrubbing quick
            if writer.SetInputMediaType(stream, &raw, &encoder).is_err() {
                writer.SetInputMediaType(stream, &raw, None)?;
            }

            let mut sound_stream = 0;
            if sound {
                let (packed, plain) = (late::mf_media_type()?, late::mf_media_type()?);
                for kind in [&packed, &plain] {
                    kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                    kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE as u32)?;
                    kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                    kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                }
                packed.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
                packed.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24000)?; // 192 kbps, the most Windows' encoder offers
                plain.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
                plain.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                plain.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SAMPLE_RATE as u32 * 4)?;
                sound_stream = writer.AddStream(&packed)?;
                writer.SetInputMediaType(sound_stream, &plain, None)?;
            }

            // A small set of pictures that go round: the encoder is still reading one while the next is drawn.
            let using = late::mf_attributes(2)?;
            using.SetUINT32(&MF_SA_D3D11_BINDFLAGS, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32)?;
            let pictures = late::mf_sample_allocator()?;
            pictures.SetDirectXManager(&manager)?;
            if pictures.InitializeSampleAllocatorEx(6, 16, &using, &raw).is_err() {
                using.SetUINT32(&MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET.0 as u32)?;
                pictures.InitializeSampleAllocatorEx(6, 16, &using, &raw)?;
            }

            // Screen colours to video colours, on the graphics card
            let video_device: ID3D11VideoDevice = gpu.cast()?;
            let video: ID3D11VideoContext = context.cast()?;
            let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: DXGI_RATIONAL { Numerator: rate, Denominator: 1 },
                OutputFrameRate: DXGI_RATIONAL { Numerator: rate, Denominator: 1 },
                InputWidth: w as u32,
                InputHeight: h as u32,
                OutputWidth: out_w,
                OutputHeight: out_h,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
            };
            let kinds = video_device.CreateVideoProcessorEnumerator(&desc)?;
            let converter = video_device.CreateVideoProcessor(&kinds, 0)?;
            // bit 0: usage, 1: RGB_Range, 2: YCbCr_Matrix, 3: xvYCC, 4-5: Nominal_Range
            let from = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 2 << 4 }; // all of 0 to 255
            let to = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 << 2 | 1 << 4 }; // BT.709, 16 to 235
            video.VideoProcessorSetStreamColorSpace(&converter, 0, &from);
            video.VideoProcessorSetOutputColorSpace(&converter, &to);
            video.VideoProcessorSetStreamAutoProcessingMode(&converter, 0, false); // no "enhancing" of the picture
            video.VideoProcessorSetStreamFrameFormat(&converter, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            writer.BeginWriting()?;
            Ok(VideoWriter { writer, pictures, video_device, video, kinds, converter, input: None, source: None, stream, sound_stream, _manager: manager })
        }
    }

    /// False when the encoder has fallen behind and has no picture free.
    pub fn write(&mut self, picture: &ID3D11Texture2D, slot: i64) -> Result<bool> {
        unsafe {
            let mut sample = self.pictures.AllocateSample();
            for _ in 0..12 {
                if !matches!(&sample, Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY) {
                    break;
                }
                sleep(Duration::from_millis(1));
                sample = self.pictures.AllocateSample();
            }
            let sample = match sample {
                Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(false),
                other => other?,
            };
            let buffer = sample.GetBufferByIndex(0)?;
            let dxgi: IMFDXGIBuffer = buffer.cast()?;
            let mut target: Option<ID3D11Texture2D> = None;
            dxgi.GetResource(&ID3D11Texture2D::IID, &mut target as *mut _ as *mut _)?;
            let target = target.ok_or(windows::core::Error::from(E_FAIL))?;
            let index = dxgi.GetSubresourceIndex()?;

            if self.source.as_ref() != Some(picture) {
                let view = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
                self.input = None;
                self.video_device.CreateVideoProcessorInputView(picture, &self.kinds, &view, Some(&mut self.input))?;
                self.source = Some(picture.clone());
            }
            let mut view = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC::default();
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            target.GetDesc(&mut desc);
            if desc.ArraySize > 1 {
                view.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2DARRAY;
                view.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: index, ArraySize: 1 };
            } else {
                view.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2D;
            }
            let mut output = None;
            self.video_device.CreateVideoProcessorOutputView(&target, &self.kinds, &view, Some(&mut output))?;
            let mut layer = D3D11_VIDEO_PROCESSOR_STREAM { Enable: BOOL(1), pInputSurface: ManuallyDrop::new(self.input.clone()), ..Default::default() };
            let drawn = self.video.VideoProcessorBlt(&self.converter, output.as_ref(), 0, &[std::ptr::read(&layer)]);
            ManuallyDrop::drop(&mut layer.pInputSurface);
            drawn?;

            // some drivers refuse these two, and the picture is written all the same
            if let Ok(size) = buffer.GetMaxLength() {
                _ = buffer.SetCurrentLength(size);
            }
            sample.SetSampleTime(slot_time(slot))?;
            sample.SetSampleDuration(slot_time(slot + 1) - slot_time(slot))?;
            self.writer.WriteSample(self.stream, &sample)?;
            Ok(true)
        }
    }

    /// from: frames since the start.
    pub fn write_sound(&self, pcm: &[i16], from: i64) -> Result<()> {
        unsafe {
            let size = (pcm.len() * 2) as u32;
            let buffer = late::mf_memory_buffer(size)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            std::ptr::copy_nonoverlapping(pcm.as_ptr() as *const u8, data, size as usize);
            _ = buffer.Unlock();
            _ = buffer.SetCurrentLength(size);
            let sample = late::mf_sample()?;
            _ = sample.AddBuffer(&buffer);
            _ = sample.SetSampleTime(from * SECOND / SAMPLE_RATE as i64);
            _ = sample.SetSampleDuration(pcm.len() as i64 / 2 * SECOND / SAMPLE_RATE as i64);
            self.writer.WriteSample(self.sound_stream, &sample)
        }
    }

    pub fn close(&self) -> Result<()> {
        unsafe { self.writer.Finalize() }
    }
}

// ---------------------------------------------------------------- putting them together

/// The graphics card the screen is plugged into, so pictures never have to cross between two cards.
/// card: a particular one, for tests.
pub fn device_for(monitor: HMONITOR, card: i32) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    unsafe {
        let factory = late::dxgi_factory()?;
        let mut chosen: Option<IDXGIAdapter1> = None;
        let mut a = 0;
        while chosen.is_none() {
            let Ok(adapter) = factory.EnumAdapters1(a) else { break };
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                if card < 0 && output.GetDesc().is_ok_and(|desc| desc.Monitor == monitor) {
                    chosen = Some(adapter.clone());
                }
                o += 1;
            }
            if card == a as i32 {
                chosen = Some(adapter.clone());
            }
            a += 1;
        }
        let adapter: Option<IDXGIAdapter> = chosen.and_then(|c| c.cast().ok());
        let kind = if adapter.is_some() { D3D_DRIVER_TYPE_UNKNOWN } else { D3D_DRIVER_TYPE_HARDWARE };
        let (device, context) = late::d3d11_create_device(adapter.as_ref(), kind, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT)?;
        // capture, conversion and encoding each use it from their own thread
        if let Ok(safe) = device.cast::<ID3D11Multithread>() {
            _ = safe.SetMultithreadProtected(true);
        }
        Ok((device, context))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Problem {
    None,
    NoGraphics,
    NoEncoder,
    WriteFailed,
}

/// Skipped slots are the only ones that cost smoothness.
#[derive(Clone, Copy, Default, Debug)]
pub struct Counts {
    pub frames: i32,
    pub repeated: i32,
    pub skipped: i32,
}

struct Shared {
    pc: SoundSource,
    mic: SoundSource,
    running: AtomicBool,
    stop: AtomicBool,
    written: AtomicI32,
    problem: AtomicI32,
    frames: AtomicI32,
    repeated: AtomicI32,
    skipped: AtomicI32,
    sound_missing: AtomicBool,
    bordered: AtomicBool,
}

/// Records part of a screen to an MP4 at exactly 60 frames a second.
pub struct Recorder {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Default for Recorder {
    fn default() -> Self {
        let shared = Shared {
            pc: SoundSource::new(Source::Pc),
            mic: SoundSource::new(Source::Mic),
            running: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            written: AtomicI32::new(0),
            problem: AtomicI32::new(0),
            frames: AtomicI32::new(0),
            repeated: AtomicI32::new(0),
            skipped: AtomicI32::new(0),
            sound_missing: AtomicBool::new(false),
            bordered: AtomicBool::new(true),
        };
        Recorder { shared: Arc::new(shared), thread: None }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Recorder {
    /// The area must come from `video_area`.
    pub fn start(&mut self, area: Rect, lines: i32, pc_sound: bool, microphone: bool, path: &str) {
        self.stop();
        let s = &self.shared;
        s.problem.store(0, Relaxed);
        for count in [&s.frames, &s.repeated, &s.skipped, &s.written] {
            count.store(0, Relaxed);
        }
        s.stop.store(false, Relaxed);
        s.running.store(true, Relaxed);
        let (shared, path) = (self.shared.clone(), path.to_string());
        self.thread = Some(std::thread::spawn(move || {
            work(&shared, area, lines, pc_sound, microphone, &path);
            shared.running.store(false, Relaxed);
        }));
    }

    /// While recording with sound.
    pub fn hear(&self, source: Source, on: bool) {
        if source == Source::Pc { &self.shared.pc } else { &self.shared.mic }.want(on);
    }

    /// Returns once the file is complete.
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }

    /// Turns false by itself if something goes wrong.
    pub fn running(&self) -> bool {
        self.shared.running.load(Relaxed)
    }
    pub fn seconds(&self) -> f64 {
        self.shared.written.load(Relaxed) as f64 / FRAMES_PER_SECOND as f64
    }
    /// Read after `stop`.
    pub fn problem(&self) -> Problem {
        [Problem::None, Problem::NoGraphics, Problem::NoEncoder, Problem::WriteFailed][self.shared.problem.load(Relaxed).clamp(0, 3) as usize]
    }
    pub fn counts(&self) -> Counts {
        let s = &self.shared;
        Counts { frames: s.frames.load(Relaxed), repeated: s.repeated.load(Relaxed), skipped: s.skipped.load(Relaxed) }
    }
    /// A chosen source could not be heard, at least for a while.
    pub fn sound_missing(&self) -> bool {
        self.shared.sound_missing.load(Relaxed)
    }
    /// Windows is drawing its yellow frame round the screen, because this version will not leave it out.
    pub fn bordered(&self) -> bool {
        self.shared.bordered.load(Relaxed)
    }
}

fn work(my: &Shared, area: Rect, lines: i32, pc_sound: bool, microphone: bool, path: &str) {
    let problem = |p: Problem| my.problem.store(p as i32, Relaxed);
    problem(Problem::NoGraphics);
    // Some editions of Windows ship without media support. These libraries load only here, never in the tray app.
    if !has_media() || !late::has("d3d11.dll") {
        return;
    }
    unsafe {
        _ = RoInitialize(RO_INIT_MULTITHREADED);
        _ = late::mf_startup(false);
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED); // no screen saver in the video
        let timer = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).or_else(|_| CreateWaitableTimerW(None, false, None)).unwrap_or_default();
        {
            let mut feed: Option<ScreenFeed> = None;
            let mut file: Option<VideoWriter> = None;
            // Sound starts first, so that none is missed at the beginning. If nothing chosen can be heard, the file gets no sound at all.
            let chosen = [pc_sound, microphone];
            let sources = [&my.pc, &my.mic];
            for i in 0..2 {
                sources[i].want(chosen[i]);
                if pc_sound || microphone {
                    sources[i].start();
                }
            }
            let mut sound = false;
            for i in 0..2 {
                if chosen[i] && sources[i].ready(700) {
                    sound = true;
                }
            }
            let mut record = || -> Result<()> {
                let monitor = MonitorFromRect(&area.win(), MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                _ = GetMonitorInfoW(monitor, &mut info);
                let (device, context) = device_for(monitor, -1)?;
                let feed = feed.insert(ScreenFeed::open(&device, &context, monitor, area.shift(-info.rcMonitor.left, -info.rcMonitor.top))?);
                my.bordered.store(feed.bordered, Relaxed);
                problem(Problem::NoEncoder);
                let file = file.insert(VideoWriter::open(&device, &context, path, area.w(), area.h(), lines, sound)?);
                let mut i = 0;
                while i < 400 && !feed.has_picture() && !my.stop.load(Relaxed) {
                    sleep(Duration::from_millis(5));
                    i += 1;
                }

                problem(Problem::None);
                let start = now();
                let settle = SECOND / 25; // work 40 ms behind, so a slot's picture has always arrived
                feed.begin_at(start);
                for s in sources {
                    s.begin_at(start);
                }
                // Each picture has 800 frames of sound. They are written nine pictures later, when every packet has surely arrived.
                let each = (SAMPLE_RATE / FRAMES_PER_SECOND) as usize;
                let lag = 9i64;
                let hear = |file: &VideoWriter, slot: i64| -> Result<()> {
                    let mut mixed = vec![0f32; each * 2];
                    for s in sources {
                        s.track().mix_into(&mut mixed, each as i32);
                    }
                    let pcm: Vec<i16> = mixed.iter().map(|&m| to_pcm(m)).collect();
                    file.write_sound(&pcm, slot * each as i64)
                };
                let mut end = i64::MAX;
                let mut slot = 0i64;
                while slot < end {
                    let due = start + slot_time(slot) + settle;
                    let late_by = now() - due;
                    if late_by < 0 {
                        _ = SetWaitableTimer(timer, &late_by, 0, None, None, false);
                        WaitForSingleObject(timer, 200);
                    }
                    if my.stop.load(Relaxed) && end == i64::MAX {
                        end = (slot + 1).max((now() - start) * FRAMES_PER_SECOND as i64 / SECOND);
                    }
                    let (picture, fresh) = feed.picture_for(slot);
                    // Never let the clock slide. A computer too slow for this size loses single frames, not the timing.
                    if late_by > 6 * slot_time(1) || !file.write(&picture, slot)? {
                        my.skipped.fetch_add(1, Relaxed);
                    } else {
                        my.frames.fetch_add(1, Relaxed);
                        if !fresh {
                            my.repeated.fetch_add(1, Relaxed);
                        }
                    }
                    if sound && slot >= lag {
                        hear(file, slot - lag)?;
                    }
                    my.written.store(slot as i32 + 1, Relaxed);
                    slot += 1;
                }
                if sound {
                    // the last of it, so sound and picture end together
                    while now() < start + slot_time(end + lag) {
                        sleep(Duration::from_millis(5));
                    }
                    for slot in (end - lag).max(0)..end {
                        hear(file, slot)?;
                    }
                }
                Ok(())
            };
            if record().is_err() && my.problem.load(Relaxed) == 0 {
                problem(Problem::WriteFailed);
            }
            if let Some(feed) = &feed {
                feed.close();
            }
            let mut missing = false;
            for i in 0..2 {
                sources[i].stop();
                missing |= chosen[i] && sources[i].lost();
            }
            my.sound_missing.store(missing, Relaxed);
            if file.as_ref().is_some_and(|f| f.close().is_err()) && my.problem.load(Relaxed) == 0 {
                problem(Problem::WriteFailed);
            }
        }
        if !timer.is_invalid() {
            _ = CloseHandle(timer);
        }
        SetThreadExecutionState(ES_CONTINUOUS);
        late::mf_shutdown();
        RoUninitialize();
    }
}

/// Pushes made-up scrolling pictures through the encoder in real time, to see what a graphics card can keep up with.
pub fn encode_test(on_screen: Point, w: i32, h: i32, lines: i32, seconds: i32, path: &str) -> i32 {
    unsafe {
        _ = RoInitialize(RO_INIT_MULTITHREADED);
        _ = late::mf_startup(false);
        let (mut skipped, mut frames, mut slowest) = (0, 0, 0i64);
        let mut run = || -> Result<String> {
            let monitor = MonitorFromPoint(on_screen.win(), MONITOR_DEFAULTTONEAREST);
            let (device, context) = device_for(monitor, if on_screen.x < 0 { -on_screen.x - 1 } else { -1 })?; // x = -1, -2...: card 0, 1...
            let card = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()?;

            // Something like a page of text over a gradient, twice as tall as the frame so it can scroll
            let mut page = vec![0u32; (w * h * 2) as usize];
            let mut seed = 9u32;
            for y in 0..h * 2 {
                for x in 0..w {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let ink = y % 24 > 6 && y % 24 < 18 && (seed >> 28) < 6 && (x / 90 + y / 24) % 5 != 0;
                    page[(y * w + x) as usize] = if ink { 0xFF202020 } else { 0xFF000000 | ((200 + x * 50 / w) as u32) << 16 | ((200 + y * 25 / h) as u32) << 8 | 230 };
                }
            }
            let mut desc = D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32 * 2, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
            let data = D3D11_SUBRESOURCE_DATA { pSysMem: page.as_ptr() as *const _, SysMemPitch: w as u32 * 4, SysMemSlicePitch: 0 };
            let (mut tall, mut picture) = (None, None);
            device.CreateTexture2D(&desc, Some(&data), Some(&mut tall))?;
            desc.Height = h as u32;
            desc.BindFlags = (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
            device.CreateTexture2D(&desc, None, Some(&mut picture))?;
            let (tall, picture) = (tall.unwrap(), picture.unwrap());
            let mut file = VideoWriter::open(&device, &context, path, w, h, lines, false)?;
            let begun = now();
            for slot in 0..(seconds * FRAMES_PER_SECOND) as i64 {
                while now() < begun + slot_time(slot) {
                    sleep(Duration::ZERO);
                }
                let t = now();
                let top = (slot * 8 % h as i64) as u32;
                let part = D3D11_BOX { left: 0, top, front: 0, right: w as u32, bottom: top + h as u32, back: 1 };
                context.CopySubresourceRegion(&picture, 0, 0, 0, 0, &tall, 0, Some(&part));
                if t > begun + slot_time(slot + 6) || !file.write(&picture, slot)? {
                    skipped += 1;
                } else {
                    frames += 1;
                }
                slowest = slowest.max(now() - t);
            }
            file.close()?;
            Ok(text(&card.Description))
        };
        match run() {
            Ok(card) => {
                println!("{card} {w}x{h} as {lines}p: {frames} frames, {skipped} skipped, slowest frame {:.1} ms, target {:.0} Mbps", slowest as f64 / 10000.0, video_bitrate(video_size(w, h, lines)) as f64 / 1e6);
            }
            Err(e) => {
                println!("{w}x{h} failed: {:08X} {}", e.code().0, e.message());
                return 1;
            }
        }
        late::mf_shutdown();
        if skipped > 0 { 1 } else { 0 }
    }
}
