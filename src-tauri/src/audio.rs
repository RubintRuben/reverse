//! Audio capture: WASAPI loopback (what you hear) + microphone.
//!
//! Each source runs on its own lightweight thread and lets Windows convert to
//! 48 kHz float stereo for us (AUTOCONVERTPCM), so there is no resampling code
//! here. A mixer thread paced by the system clock emits a continuous 4 channel
//! stream (system L/R + mic L/R) into ffmpeg's stdin – silence is generated
//! when nothing is playing, which keeps audio and video perfectly aligned.

use parking_lot::Mutex;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub const RATE: u32 = 48_000;
const PRIME_FRAMES: usize = (RATE as usize * 30) / 1000; // 30 ms
const MAX_FRAMES: usize = (RATE as usize * 250) / 1000; // 250 ms
const KEEP_FRAMES: usize = (RATE as usize * 60) / 1000; // 60 ms

const LOOPBACK: u32 = 0x0002_0000;
const AUTOCONVERTPCM: u32 = 0x8000_0000;
const SRC_DEFAULT_QUALITY: u32 = 0x0800_0000;
const BUFFERFLAGS_SILENT: u32 = 0x2;
const IEEE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

#[derive(Debug, Clone, Serialize)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
}

pub struct Volumes {
    system: AtomicU32,
    mic: AtomicU32,
}

impl Volumes {
    pub fn new(system: f32, mic: f32) -> Arc<Self> {
        Arc::new(Self { system: AtomicU32::new(system.to_bits()), mic: AtomicU32::new(mic.to_bits()) })
    }
    pub fn set(&self, system: f32, mic: f32) {
        self.system.store(system.to_bits(), Ordering::Relaxed);
        self.mic.store(mic.to_bits(), Ordering::Relaxed);
    }
    fn get(&self, idx: usize) -> f32 {
        f32::from_bits(if idx == 0 { &self.system } else { &self.mic }.load(Ordering::Relaxed))
    }
}

struct Source {
    buf: Mutex<VecDeque<f32>>,
}

/// A second consumer of the mixed audio (the game-window recording). It is fed
/// through a bounded queue so a stalled consumer can never block the main one.
struct Secondary {
    start_sample: u64,
    tx: std::sync::mpsc::SyncSender<Vec<u8>>,
}

/// The main consumer (the screen recording). Replaceable, so a restarted
/// ffmpeg picks the mix up again where the old one stopped.
struct Main {
    start_sample: u64,
    sink: Box<dyn Write + Send>,
}

pub struct AudioPipeline {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    epoch_us: i64,
    secondary: Arc<Mutex<Option<Secondary>>>,
    main: Arc<Mutex<Option<Main>>>,
}

impl AudioPipeline {
    /// `system` / `mic`: None = disabled, Some("") = default device, Some(id) = specific device.
    pub fn start(
        system: Option<String>,
        mic: Option<String>,
        volumes: Arc<Volumes>,
        sink: impl Write + Send + 'static,
        epoch_us: i64,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let secondary: Arc<Mutex<Option<Secondary>>> = Arc::new(Mutex::new(None));
        let secondary_m = secondary.clone();
        let main = Arc::new(Mutex::new(Some(Main { start_sample: 0, sink: Box::new(sink) })));
        let main_m = main.clone();
        let mut threads = Vec::new();
        let mut sources: Vec<(usize, Arc<Source>)> = Vec::new();

        for (idx, dev) in [(0usize, system), (1usize, mic)] {
            let Some(dev) = dev else { continue };
            let src = Arc::new(Source { buf: Mutex::new(VecDeque::with_capacity(MAX_FRAMES * 2)) });
            sources.push((idx, src.clone()));
            let stop = stop.clone();
            threads.push(
                std::thread::Builder::new()
                    .name(format!("audio-src-{idx}"))
                    .spawn(move || capture_thread(idx == 0, dev, src, stop))
                    .expect("spawn audio thread"),
            );
        }

        let stop_m = stop.clone();
        threads.push(
            std::thread::Builder::new()
                .name("audio-mix".into())
                .spawn(move || {
                    // Sample n of the stream is the instant epoch_us + n / RATE, which is
                    // exactly the clock the video timestamps use.
                    let t0 = Instant::now();
                    let u0 = crate::recorder::now_us();
                    let mut produced: u64 = 0;
                    let mut primed = [false; 2];
                    let mut out: Vec<f32> = Vec::new();
                    while !stop_m.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(10));
                        let now = u0 + t0.elapsed().as_micros() as i64;
                        let target = ((now - epoch_us).max(0) as f64 * RATE as f64 / 1e6) as u64;
                        if target <= produced {
                            continue;
                        }
                        let n = (target - produced) as usize;
                        let chunk_start = produced;
                        produced = target;
                        out.clear();
                        out.resize(n * 4, 0.0);
                        for (idx, src) in &sources {
                            let vol = volumes.get(*idx);
                            let mut q = src.buf.lock();
                            let avail = q.len() / 2;
                            if avail > MAX_FRAMES {
                                // Device clock drifted ahead – drop the oldest audio.
                                let drop = (avail - KEEP_FRAMES) * 2;
                                q.drain(..drop);
                            }
                            let avail = q.len() / 2;
                            if !primed[*idx] {
                                if avail >= PRIME_FRAMES {
                                    primed[*idx] = true;
                                } else {
                                    continue;
                                }
                            }
                            let take = avail.min(n);
                            let ch = idx * 2;
                            for (i, s) in q.drain(..take * 2).enumerate() {
                                out[(i / 2) * 4 + ch + (i % 2)] = s * vol;
                            }
                            if take < n {
                                primed[*idx] = false; // underrun: re-buffer before continuing
                            }
                        }
                        let bytes = unsafe { std::slice::from_raw_parts(out.as_ptr() as *const u8, out.len() * 4) };
                        {
                            let mut sec = secondary_m.lock();
                            let mut drop_it = false;
                            if let Some(x) = sec.as_mut() {
                                if target > x.start_sample {
                                    let skip = x.start_sample.saturating_sub(chunk_start) as usize;
                                    let part = bytes[skip * 16..].to_vec();
                                    x.start_sample = target;
                                    drop_it = x.tx.try_send(part).is_err();
                                }
                            }
                            if drop_it {
                                *sec = None;
                            }
                        }
                        let mut m = main_m.lock();
                        if let Some(x) = m.as_mut() {
                            if target > x.start_sample {
                                let skip = x.start_sample.saturating_sub(chunk_start) as usize;
                                x.start_sample = target;
                                if x.sink.write_all(&bytes[skip * 16..]).is_err() {
                                    // ffmpeg went away; the watchdog restarts it and
                                    // hands us its new input (set_main).
                                    *m = None;
                                }
                            }
                        }
                    }
                })
                .expect("spawn mixer"),
        );

        Self { stop, threads, epoch_us, secondary, main }
    }

    /// The first whole sample at/after the wall-clock time `us`.
    pub fn sample_at(&self, us: i64) -> u64 {
        ((us - self.epoch_us).max(0) as f64 * RATE as f64 / 1e6).ceil() as u64
    }

    /// Feeds the mix to a new main consumer, starting with sample `start_sample`
    /// (its sample 0 must be timestamped as `start_sample / RATE`).
    pub fn set_main(&self, sink: impl Write + Send + 'static, start_sample: u64) {
        *self.main.lock() = Some(Main { start_sample, sink: Box::new(sink) });
    }

    /// Starts feeding a copy of the mix to `sink`, beginning with the sample
    /// that corresponds to the wall-clock time `start_us`.
    pub fn attach(&self, mut sink: impl Write + Send + 'static, start_us: i64) {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(300); // ~3 s
        std::thread::Builder::new()
            .name("audio-sink-2".into())
            .spawn(move || {
                for buf in rx {
                    if sink.write_all(&buf).is_err() {
                        break;
                    }
                }
            })
            .ok();
        let start_sample = ((start_us - self.epoch_us).max(0) as f64 * RATE as f64 / 1e6).ceil() as u64;
        *self.secondary.lock() = Some(Secondary { start_sample, tx });
    }

    pub fn detach(&self) {
        *self.secondary.lock() = None;
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads {
            let _ = t.join();
        }
    }
}

fn capture_thread(loopback: bool, device_id: String, src: Arc<Source>, stop: Arc<AtomicBool>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    while !stop.load(Ordering::Relaxed) {
        // Returns when the device disappears or (for "default") the default changes.
        let _ = unsafe { run_capture(loopback, &device_id, &src, &stop) };
        src.buf.lock().clear();
        for _ in 0..10 {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    unsafe { CoUninitialize() };
}

unsafe fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
}

unsafe fn device_id(d: &IMMDevice) -> String {
    d.GetId().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }).unwrap_or_default()
}

unsafe fn run_capture(loopback: bool, id: &str, src: &Source, stop: &AtomicBool) -> windows::core::Result<()> {
    let en = enumerator()?;
    let flow = if loopback { eRender } else { eCapture };
    let device = if id.is_empty() {
        en.GetDefaultAudioEndpoint(flow, eConsole)?
    } else {
        en.GetDevice(&windows::core::HSTRING::from(id))?
    };
    let current_id = device_id(&device);
    // "What you hear" minus Reverse itself: our own sound effects must never
    // end up in a clip (not even in the next one). Needs Windows 10 2004+;
    // older systems fall back to the plain device loopback.
    let excluded = if loopback && id.is_empty() { process_loopback_excluding_self().ok() } else { None };
    let is_process_loopback = excluded.is_some();
    let client: IAudioClient = match excluded {
        Some(c) => c,
        None => device.Activate(CLSCTX_ALL, None)?,
    };

    let fmt = WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xFFFE, // WAVE_FORMAT_EXTENSIBLE
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
        dwChannelMask: 0x3,
        SubFormat: IEEE_FLOAT,
    };
    let mut flags = AUTOCONVERTPCM | SRC_DEFAULT_QUALITY;
    if loopback {
        flags |= LOOPBACK;
    }
    if is_process_loopback {
        // The virtual process-loopback device converts to any format itself.
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, LOOPBACK, 2_000_000, 0, &fmt.Format, None)?;
    } else {
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &fmt.Format, None)?;
    }
    let capture: IAudioCaptureClient = client.GetService()?;
    client.Start()?;

    let mut last_default_check = Instant::now();
    let result = (|| -> windows::core::Result<()> {
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
            loop {
                let n = capture.GetNextPacketSize()?;
                if n == 0 {
                    break;
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut bflags = 0u32;
                capture.GetBuffer(&mut data, &mut frames, &mut bflags, None, None)?;
                {
                    let mut q = src.buf.lock();
                    if bflags & BUFFERFLAGS_SILENT != 0 || data.is_null() {
                        q.extend(std::iter::repeat(0.0f32).take(frames as usize * 2));
                    } else {
                        let s = std::slice::from_raw_parts(data as *const f32, frames as usize * 2);
                        q.extend(s.iter().copied());
                    }
                    let cap = MAX_FRAMES * 4;
                    if q.len() > cap {
                        let d = q.len() - cap;
                        q.drain(..d);
                    }
                }
                capture.ReleaseBuffer(frames)?;
            }
            // Follow the Windows default device like Medal does.
            if id.is_empty() && last_default_check.elapsed() > Duration::from_secs(2) {
                last_default_check = Instant::now();
                if let Ok(d) = en.GetDefaultAudioEndpoint(flow, eConsole) {
                    if device_id(&d) != current_id {
                        return Ok(());
                    }
                }
            }
        }
        Ok(())
    })();
    let _ = client.Stop();
    result
}

pub fn list_devices(capture: bool) -> Vec<AudioDevice> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = (|| -> windows::core::Result<Vec<AudioDevice>> {
            let en = enumerator()?;
            let col = en.EnumAudioEndpoints(if capture { eCapture } else { eRender }, DEVICE_STATE_ACTIVE)?;
            let mut out = Vec::new();
            for i in 0..col.GetCount()? {
                let d = col.Item(i)?;
                let id = device_id(&d);
                let name = d
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|ps| ps.GetValue(&PKEY_Device_FriendlyName))
                    .map(|v| v.to_string())
                    .unwrap_or_else(|_| id.clone());
                out.push(AudioDevice { id, name });
            }
            Ok(out)
        })();
        r.unwrap_or_default()
    }
}

#[windows::core::implement(IActivateAudioInterfaceCompletionHandler)]
struct ActivationDone(std::sync::mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationDone_Impl {
    fn ActivateCompleted(&self, _op: windows::core::Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// PROPVARIANT holding a VT_BLOB (layout of the Win32 struct on x64).
#[repr(C)]
struct BlobVariant {
    vt: u16,
    r1: u16,
    r2: u16,
    r3: u16,
    size: u32,
    ptr: *const u8,
}

/// An audio client that captures everything played on the PC except the
/// sounds of Reverse's own process tree.
unsafe fn process_loopback_excluding_self() -> windows::core::Result<IAudioClient> {
    use windows::core::Interface;
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: std::process::id(),
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let blob = BlobVariant {
        vt: 65, // VT_BLOB
        r1: 0,
        r2: 0,
        r3: 0,
        size: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
        ptr: &params as *const _ as *const u8,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = ActivationDone(tx).into();
    let op = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some(&blob as *const BlobVariant as *const windows::Win32::System::Com::StructuredStorage::PROPVARIANT),
        &handler,
    )?;
    rx.recv_timeout(Duration::from_secs(5)).map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    let mut hr = windows::core::HRESULT(0);
    let mut unk: Option<windows::core::IUnknown> = None;
    op.GetActivateResult(&mut hr, &mut unk)?;
    hr.ok()?;
    unk.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?.cast()
}
