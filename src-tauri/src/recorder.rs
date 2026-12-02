//! The replay buffer.
//!
//! One ffmpeg process captures the monitor with Windows.Graphics.Capture,
//! encodes on the GPU and writes half-second MPEG-TS segments into a ring of
//! files on disk. While a game is running a second, identical pipeline records
//! just the game's window, so "clip the game" works even when you have
//! alt-tabbed away from it. Saving a clip stitches segments together without
//! re-encoding, which takes a fraction of a second and costs no quality.

use crate::audio::{AudioPipeline, Volumes};
use crate::encoder::{self, VideoParams};
use crate::settings::Settings;
use crate::win::{self, MonitorInfo, Rect, WindowInfo};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Segment length = keyframe interval. Clips start on a segment boundary, so
/// this is also the precision of a clip's start.
pub const SEG: f64 = 0.5;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecorderStatus {
    pub state: String, // off | starting | recording | error
    pub error: Option<String>,
    pub encoder: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub seconds: u32,
    pub monitor: String,
    pub audio: bool,
    /// The game whose window is being recorded in the background, if any.
    pub game: Option<String>,
}

/// Everything needed to cut a clip out of a running recording.
#[derive(Clone)]
pub struct Session {
    pub dir: PathBuf,
    pub epoch_us: i64,
    pub monitor: MonitorInfo,
    pub out_w: u32,
    pub out_h: u32,
    pub encoder: String,
    pub bitrate_kbps: u32,
    pub fps: u32,
    pub started: Instant,
    pub id: u64,
    /// Set for a game-window recording.
    pub window: Option<WindowInfo>,
}

struct Pipe {
    child: Child,
    session: Session,
}

impl Pipe {
    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    fn dead(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
}

struct Config {
    settings: Settings,
    encoder: String,
    root: PathBuf,
}

pub struct Recorder {
    main: Option<Pipe>,
    game: Option<Pipe>,
    audio: Option<AudioPipeline>,
    cfg: Option<Config>,
    /// Game we last recorded; its window recording is resumed after restarts.
    pub last_game: Option<WindowInfo>,
    pub status: RecorderStatus,
    log: Arc<Mutex<VecDeque<String>>>,
    pub volumes: Arc<Volumes>,
    next_id: u64,
    pub failures: u32,
    pub game_retry_at: Option<Instant>,
}

pub fn now_us() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0)
}

fn even(v: f64) -> u32 {
    ((v / 2.0).floor() as u32 * 2).max(2)
}

/// Output size for a source of `w`×`h` with the "resolution" setting applied.
fn fit(w: f64, h: f64, setting: &str) -> (u32, u32) {
    let target_h: f64 = setting.parse().unwrap_or(0.0);
    if target_h > 0.0 && target_h < h {
        (even(w * target_h / h), even(target_h))
    } else {
        (even(w), even(h))
    }
}

fn wrap_segments(s: &Settings) -> u32 {
    let secs = s.clip_seconds + (s.clip_seconds / 4).max(30);
    (secs as f64 / SEG).ceil() as u32
}

impl Recorder {
    pub fn new(volumes: Arc<Volumes>) -> Self {
        Self {
            main: None,
            game: None,
            audio: None,
            cfg: None,
            last_game: None,
            status: RecorderStatus { state: "off".into(), ..Default::default() },
            log: Arc::new(Mutex::new(VecDeque::new())),
            volumes,
            next_id: 1,
            failures: 0,
            game_retry_at: None,
        }
    }

    pub fn session(&self) -> Option<Session> {
        self.main.as_ref().map(|p| p.session.clone())
    }

    pub fn game_session(&self) -> Option<Session> {
        self.game.as_ref().map(|p| p.session.clone())
    }

    pub fn is_running(&self) -> bool {
        self.main.is_some()
    }

    /// True when the main ffmpeg process died unexpectedly.
    pub fn has_crashed(&mut self) -> bool {
        self.main.as_mut().map(|p| p.dead()).unwrap_or(false)
    }

    pub fn last_log(&self) -> String {
        self.log.lock().iter().rev().take(3).cloned().collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")
    }

    pub fn stop(&mut self) {
        self.stop_game();
        if let Some(p) = self.main.take() {
            p.kill();
        }
        if let Some(a) = self.audio.take() {
            a.stop();
        }
        self.cfg = None;
        self.status.state = "off".into();
        self.status.game = None;
    }

    pub fn stop_game(&mut self) {
        if let Some(a) = &self.audio {
            a.detach();
        }
        if let Some(p) = self.game.take() {
            p.kill();
        }
        self.status.game = None;
    }

    fn next_session_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn start(&mut self, s: &Settings, encoder: &str, buffer_root: &Path) -> Result<(), String> {
        self.stop();
        self.status = RecorderStatus { state: "starting".into(), ..Default::default() };

        let monitor = win::find_monitor(&s.monitor).ok_or("No display found")?;
        let (out_w, out_h) = fit(monitor.rect.w as f64, monitor.rect.h as f64, &s.resolution);
        let dir = buffer_root.join("session");
        let epoch_us = now_us();
        let source = format!("gfxcapture=hmonitor={}", monitor.handle);
        let has_audio = s.record_system_audio || s.record_mic;

        let mut child = spawn_pipeline(s, encoder, &source, out_w, out_h, &dir, epoch_us, has_audio, Some(self.log.clone()))?;
        if s.high_priority {
            win::set_high_priority(&child);
        }
        if has_audio {
            let stdin = child.stdin.take().ok_or("no stdin")?;
            self.volumes.set(s.system_volume, s.mic_volume);
            self.audio = Some(AudioPipeline::start(
                s.record_system_audio.then(|| s.system_device.clone()),
                s.record_mic.then(|| s.mic_device.clone()),
                self.volumes.clone(),
                stdin,
                epoch_us,
            ));
        }

        let id = self.next_session_id();
        self.main = Some(Pipe {
            child,
            session: Session {
                dir,
                epoch_us,
                monitor: monitor.clone(),
                out_w,
                out_h,
                encoder: encoder.to_string(),
                bitrate_kbps: s.bitrate_mbps * 1000,
                fps: s.fps,
                started: Instant::now(),
                id,
                window: None,
            },
        });
        self.cfg = Some(Config { settings: s.clone(), encoder: encoder.to_string(), root: buffer_root.to_path_buf() });
        self.status = RecorderStatus {
            state: "recording".into(),
            error: None,
            encoder: encoder.to_string(),
            width: out_w,
            height: out_h,
            fps: s.fps,
            seconds: s.clip_seconds,
            monitor: monitor.label.clone(),
            audio: has_audio,
            game: None,
        };
        Ok(())
    }

    /// Starts (or keeps) the background recording of a game's window.
    pub fn start_game(&mut self, w: &WindowInfo) -> Result<(), String> {
        if let Some(g) = &mut self.game {
            if g.session.window.as_ref().map(|x| x.hwnd) == Some(w.hwnd) && !g.dead() {
                return Ok(());
            }
        }
        self.stop_game();
        let Some(cfg) = &self.cfg else { return Err("not recording".into()) };
        let s = cfg.settings.clone();
        let encoder = cfg.encoder.clone();
        let dir = cfg.root.join("game");
        let (cw, ch) = (w.client.w.max(2) as f64, w.client.h.max(2) as f64);
        let (out_w, out_h) = fit(cw, ch, &s.resolution);
        let monitor = win::monitor_for_rect(&w.client).or_else(|| self.session().map(|x| x.monitor)).ok_or("no monitor")?;
        let epoch_us = now_us();
        let source = format!("gfxcapture=hwnd={}", w.hwnd);
        let has_audio = self.audio.is_some();
        let mut child = spawn_pipeline(&s, &encoder, &source, out_w, out_h, &dir, epoch_us, has_audio, None)?;
        if let (Some(a), Some(stdin)) = (&self.audio, child.stdin.take()) {
            a.attach(stdin, epoch_us);
        }
        let id = self.next_session_id();
        self.game = Some(Pipe {
            child,
            session: Session {
                dir,
                epoch_us,
                monitor,
                out_w,
                out_h,
                encoder,
                bitrate_kbps: s.bitrate_mbps * 1000,
                fps: s.fps,
                started: Instant::now(),
                id,
                window: Some(w.clone()),
            },
        });
        self.last_game = Some(w.clone());
        self.status.game = Some(w.display_name());
        Ok(())
    }

    /// True when the game recording died (e.g. the game closed).
    pub fn game_crashed(&mut self) -> bool {
        self.game.as_mut().map(|p| p.dead()).unwrap_or(false)
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_pipeline(
    s: &Settings,
    encoder: &str,
    source: &str,
    out_w: u32,
    out_h: u32,
    dir: &Path,
    epoch_us: i64,
    has_audio: bool,
    log: Option<Arc<Mutex<VecDeque<String>>>>,
) -> Result<Child, String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create buffer folder: {e}"))?;
    let fps = s.fps;
    let wrap = wrap_segments(s);

    let mut cmd = win::ffmpeg();
    cmd.args(["-loglevel", "error"]);
    if has_audio {
        // Raw float PCM from our mixer. Sample 0 == epoch_us, exactly like the
        // video's setpts below, so audio and video line up by construction.
        cmd.args(["-f", "f32le", "-ar", "48000", "-ac", "4", "-i", "pipe:0"]);
    }
    let mut graph = format!(
        "{source}:max_framerate={fps}:capture_cursor={}:display_border=0:width={out_w}:height={out_h}:resize_mode=scale_aspect,setpts=(RTCTIME-{epoch_us})/(TB*1000000)",
        s.capture_cursor as u8,
    );
    if s.constant_fps {
        graph.push_str(&format!(",fps={fps}"));
    }
    graph.push_str(encoder::capture_filter_suffix(encoder));
    graph.push_str("[v]");
    let mut maps = vec!["-map".to_string(), "[v]".to_string()];
    if has_audio {
        if s.separate_tracks {
            graph.push_str(";[0:a]asplit=3[x][y][z];[x]pan=stereo|c0=c0+c2|c1=c1+c3[a0];[y]pan=stereo|c0=c0|c1=c1[a1];[z]pan=stereo|c0=c2|c1=c3[a2]");
            for t in ["[a0]", "[a1]", "[a2]"] {
                maps.extend(["-map".to_string(), t.to_string()]);
            }
        } else {
            graph.push_str(";[0:a]pan=stereo|c0=c0+c2|c1=c1+c3[a0]");
            maps.extend(["-map".to_string(), "[a0]".to_string()]);
        }
    }
    cmd.args(["-filter_complex", &graph]);
    cmd.args(&maps);
    cmd.args(encoder::video_args(&VideoParams {
        encoder,
        fps,
        bitrate_kbps: s.bitrate_mbps * 1000,
        vbr: s.rate_control == "vbr",
        preset: &s.quality_preset,
    }));
    cmd.args(["-force_key_frames", &format!("expr:gte(t,n_forced*{SEG})")]);
    if has_audio {
        cmd.args(["-c:a", "aac", "-b:a", &format!("{}k", s.audio_bitrate_kbps)]);
        if s.separate_tracks {
            cmd.args(["-metadata:s:a:0", "title=Mix", "-metadata:s:a:1", "title=System", "-metadata:s:a:2", "title=Microphone"]);
        }
    }
    cmd.args(["-f", "segment", "-segment_time", &SEG.to_string(), "-segment_format", "mpegts", "-reset_timestamps", "0"]);
    cmd.args(["-segment_wrap", &wrap.to_string()]);
    cmd.args(["-segment_list", &dir.join("list.csv").to_string_lossy()]);
    cmd.args(["-segment_list_type", "csv", "-segment_list_size", &(wrap - 5).to_string()]);
    cmd.arg(dir.join("s%05d.ts"));

    cmd.stdin(if has_audio { Stdio::piped() } else { Stdio::null() });
    cmd.stdout(Stdio::null());
    cmd.stderr(if log.is_some() { Stdio::piped() } else { Stdio::null() });

    let mut child = cmd.spawn().map_err(|e| format!("Could not start ffmpeg: {e}"))?;
    win::attach_to_job(&child);

    // Keep the last few error lines for the UI.
    if let (Some(err), Some(log)) = (child.stderr.take(), log) {
        log.lock().clear();
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                let mut l = log.lock();
                l.push_back(line);
                if l.len() > 30 {
                    l.pop_front();
                }
            }
        });
    }
    Ok(child)
}

struct Segment {
    file: String,
    start: f64,
    end: f64,
}

fn read_list(dir: &Path) -> Vec<Segment> {
    let Ok(text) = std::fs::read_to_string(dir.join("list.csv")) else { return vec![] };
    text.lines()
        .filter_map(|l| {
            let mut p = l.rsplitn(3, ',');
            let end = p.next()?.trim().parse().ok()?;
            let start = p.next()?.trim().parse().ok()?;
            let file = p.next()?.trim().trim_matches('"').to_string();
            Some(Segment { file, start, end })
        })
        .collect()
}

/// Picks the segments for a clip of `seconds` ending at the key press.
/// The clip starts on the first keyframe at/after `press - seconds` and is
/// cut to exactly `seconds`, so it ends at most SEG after the press.
/// Waits (briefly) until that much has been recorded.
fn pick(session: &Session, press_us: i64, seconds: f64, max_wait: Duration) -> Result<(Vec<Segment>, f64), String> {
    let t_press = (press_us - session.epoch_us) as f64 / 1e6;
    let from = t_press - seconds;
    let deadline = Instant::now() + max_wait;
    loop {
        let list = read_list(&session.dir);
        let timed_out = Instant::now() > deadline;
        if let Some(last) = list.last() {
            let first = list.iter().position(|s| s.start >= from - 0.02).unwrap_or(list.len().saturating_sub(1));
            let start = list[first].start;
            let want_end = (start + seconds).min(t_press + SEG + 0.02).max(start + 0.1);
            if last.end >= want_end - 0.02 || timed_out {
                if last.end < t_press - 2.0 {
                    return Err("stale".into()); // this recording stopped producing frames
                }
                let segs: Vec<Segment> = list.into_iter().skip(first).filter(|s| s.start < want_end).collect();
                let end = want_end.min(segs.last().map(|s| s.end).unwrap_or(want_end));
                return Ok((segs, (end - start).max(0.1)));
            }
        } else if timed_out {
            return Err("The replay buffer is still empty – try again in a moment.".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Stitch the buffered segments before `press_us` into an MP4.
pub fn save_clip(session: &Session, press_us: i64, seconds: u32, crop: Option<Rect>, out: &Path) -> Result<f64, String> {
    let (chosen, duration) = pick(session, press_us, seconds as f64, Duration::from_millis(2500))?;
    if chosen.is_empty() {
        return Err("Nothing recorded for that moment yet.".into());
    }
    // MPEG-TS is made to be concatenated byte-for-byte, and the segments share
    // one continuous clock, so we simply stream the files into ffmpeg. This is
    // ~8x faster than the concat demuxer and never drops boundary frames.
    let files: Vec<PathBuf> = chosen.iter().map(|s| session.dir.join(&s.file)).collect();
    let mut cmd = win::ffmpeg();
    cmd.args(["-loglevel", "error", "-f", "mpegts", "-i", "pipe:0"]);
    cmd.args(["-map", "0", "-t", &format!("{duration:.3}")]);
    match crop {
        Some(r) => {
            let enc = session.encoder.as_str();
            cmd.args(["-vf", &format!("crop={}:{}:{}:{},format={}", r.w, r.h, r.x, r.y, encoder::sw_pix_fmt(enc))]);
            cmd.args(encoder::video_args(&VideoParams {
                encoder: enc,
                fps: session.fps,
                bitrate_kbps: session.bitrate_kbps,
                vbr: true,
                preset: "balanced",
            }));
            cmd.args(["-c:a", "copy"]);
        }
        None => {
            cmd.args(["-c", "copy"]);
        }
    }
    cmd.args(encoder::mp4_args(&session.encoder));
    cmd.arg(out);
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    win::attach_to_job(&child);
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let feeder = std::thread::spawn(move || {
        for f in files {
            if let Ok(mut file) = std::fs::File::open(&f) {
                if std::io::copy(&mut file, &mut stdin).is_err() {
                    break; // ffmpeg stopped reading (reached -t)
                }
            }
        }
    });
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let _ = feeder.join();
    if !output.status.success() {
        let _ = std::fs::remove_file(out);
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Saving failed: {}", err.lines().last().unwrap_or("unknown error")));
    }
    Ok(duration)
}

/// The frame shown at `press_us` in a recording (used for screenshots of a
/// game that is not in the foreground).
pub fn frame_at(session: &Session, press_us: i64) -> Result<image::RgbaImage, String> {
    let t = (press_us - session.epoch_us) as f64 / 1e6;
    let deadline = Instant::now() + Duration::from_millis(1500);
    let seg = loop {
        let list = read_list(&session.dir);
        if let Some(s) = list.iter().find(|s| s.start <= t && s.end > t) {
            break (session.dir.join(&s.file), (t - s.start).max(0.0));
        }
        if Instant::now() > deadline {
            let s = list.last().ok_or("Nothing recorded yet")?;
            if s.end < t - 2.0 {
                return Err("stale".into());
            }
            break (session.dir.join(&s.file), (s.end - s.start - 0.05).max(0.0));
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let mut cmd = win::ffmpeg();
    cmd.args(["-loglevel", "error", "-i"]).arg(&seg.0);
    cmd.args(["-ss", &format!("{:.3}", seg.1), "-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-compression_level", "1", "pipe:1"]);
    let out = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).output().map_err(|e| e.to_string())?;
    image::load_from_memory(&out.stdout).map(|i| i.to_rgba8()).map_err(|e| format!("Could not read frame: {e}"))
}

/// Translate a window's screen rectangle into a crop rectangle of the encoded
/// frame. Returns None when the window (nearly) fills the frame anyway.
pub fn crop_for_window(session: &Session, window: &Rect) -> Option<Rect> {
    let m = &session.monitor.rect;
    let vis = window.intersect(m)?;
    if vis.area() as f64 >= m.area() as f64 * 0.97 {
        return None;
    }
    let sx = session.out_w as f64 / m.w as f64;
    let sy = session.out_h as f64 / m.h as f64;
    let x = (((vis.x - m.x) as f64 * sx) as i32) & !1;
    let y = (((vis.y - m.y) as f64 * sy) as i32) & !1;
    let w = ((vis.w as f64 * sx) as i32 & !1).min(session.out_w as i32 - x);
    let h = ((vis.h as f64 * sy) as i32 & !1).min(session.out_h as i32 - y);
    (w >= 64 && h >= 64).then_some(Rect { x, y, w, h })
}
