//! The replay buffer.
//!
//! One ffmpeg process captures the monitor (Desktop Duplication),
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
    /// Number of files in the segment ring.
    pub wrap: u32,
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
    /// Makes sure the process is gone, keeping the session.
    fn reap(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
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

/// Output size for a source of `w`Ă—`h` with the "resolution" setting applied.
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
        let source = screen_source(encoder, &monitor, out_w, out_h);
        let has_audio = s.record_system_audio || s.record_mic;

        let mut child = spawn_pipeline(s, encoder, &source, out_w, out_h, &dir, epoch_us, has_audio, Some(self.log.clone()), None)?;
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
                wrap: wrap_segments(s),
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
        let source = Source::Wgc(format!("hwnd={}", w.hwnd));
        let has_audio = self.audio.is_some();
        let mut child = spawn_pipeline(&s, &encoder, &source, out_w, out_h, &dir, epoch_us, has_audio, None, None)?;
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
                wrap: wrap_segments(&s),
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

    /// Restarts a screen capture that died, in place: same clock, same folder
    /// and segment ring, same audio mix, so the replay buffer keeps everything
    /// recorded before. Desktop Duplication loses access every time a game
    /// enters or leaves exclusive fullscreen (start, alt-tab), and ffmpeg's
    /// ddagrab exits then. Fails if the display size changed meanwhile; the
    /// caller then starts over.
    pub fn resume(&mut self) -> Result<(), String> {
        let (s, encoder) = match &self.cfg {
            Some(c) => (c.settings.clone(), c.encoder.clone()),
            None => return Err("not recording".into()),
        };
        let Some(mut old) = self.main.take() else { return Err("not recording".into()) };
        old.reap();
        let session = old.session;
        let monitor = win::monitors().into_iter().find(|m| m.handle == session.monitor.handle).ok_or("display gone")?;
        if (monitor.rect.w, monitor.rect.h) != (session.monitor.rect.w, session.monitor.rect.h) {
            return Err("display size changed".into());
        }
        let source = screen_source(&encoder, &monitor, session.out_w, session.out_h);
        let list = read_list(&session.dir);
        keep_list(&session.dir, &list);
        let segment = list.last().map(|l| segment_index(&l.file) + 1).unwrap_or(0);
        // Join the mix a moment ahead, so not a single sample is missed or doubled.
        let audio_sample = self.audio.as_ref().map(|a| a.sample_at(now_us() + 150_000)).unwrap_or(0);
        let resume = Resume { segment, audio_sample };
        let (w, h, dir, epoch) = (session.out_w, session.out_h, session.dir.clone(), session.epoch_us);
        let mut child = spawn_pipeline(&s, &encoder, &source, w, h, &dir, epoch, self.audio.is_some(), Some(self.log.clone()), Some(&resume))?;
        if s.high_priority {
            win::set_high_priority(&child);
        }
        if let (Some(a), Some(stdin)) = (&self.audio, child.stdin.take()) {
            a.set_main(stdin, audio_sample);
        }
        self.main = Some(Pipe { child, session });
        self.status.state = "recording".into();
        self.status.error = None;
        Ok(())
    }
}

/// Where a resumed capture continues.
pub struct Resume {
    /// Number of the first new segment file.
    segment: u32,
    /// First audio sample of the mix the new process gets.
    audio_sample: u64,
}

fn segment_index(file: &str) -> u32 {
    file.trim_start_matches('s').trim_end_matches(".ts").parse().unwrap_or(0)
}

/// Before a capture resumes into the same folder: the new ffmpeg rewrites
/// list.csv with only its own segments, so remember the earlier ones.
fn keep_list(dir: &Path, list: &[Segment]) {
    let text: String = list.iter().map(|s| format!("{},{:.6},{:.6}\n", s.file, s.start, s.end)).collect();
    let tmp = dir.join("prev.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(tmp, dir.join("prev.csv"));
    }
}

/// Where the frames come from.
pub enum Source {
    /// DXGI Desktop Duplication (ffmpeg ddagrab), output index on the default
    /// adapter. Used for the screen: unlike Windows Graphics Capture it leaves
    /// the real mouse cursor alone (WGC display capture makes the cursor vanish
    /// in fullscreen games) and is what Discord/OBS's DXGI capture coexist with.
    Dda(u32),
    /// Windows Graphics Capture (ffmpeg gfxcapture): "hmonitor=â€¦" or "hwnd=â€¦".
    Wgc(String),
}

/// Desktop Duplication for the screen when it can be used as-is: native size
/// (d3d11 scaling of its frames fails) and an encoder whose colour handling
/// was checked (NVENC converts its BGRA input as BT.601 limited range; the
/// software path converts on the CPU). Otherwise Windows Graphics Capture.
fn screen_source(encoder: &str, monitor: &win::MonitorInfo, out_w: u32, out_h: u32) -> Source {
    let native = out_w == monitor.rect.w as u32 && out_h == monitor.rect.h as u32;
    let checked = encoder.ends_with("_nvenc") || encoder == "libx264";
    if native && checked {
        if let Some(i) = win::dda_output_index(monitor.handle) {
            return Source::Dda(i);
        }
    }
    Source::Wgc(format!("hmonitor={}", monitor.handle))
}

/// ddagrab tags its frames as full-range RGB ("pc, gbr"), and NVENC copies
/// those tags into the stream even though it converts to limited-range
/// BT.601 YUV, so players would show wrong colours. Rewrite the stream tags.
fn dda_color_fix(encoder: &str) -> Option<&'static str> {
    if !encoder.ends_with("_nvenc") {
        return None;
    }
    Some(if encoder.starts_with("hevc") {
        "hevc_metadata=video_full_range_flag=0:matrix_coefficients=6"
    } else if encoder.starts_with("av1") {
        "av1_metadata=color_range=0:matrix_coefficients=6"
    } else {
        "h264_metadata=video_full_range_flag=0:matrix_coefficients=6"
    })
}

#[allow(clippy::too_many_arguments)]
fn spawn_pipeline(
    s: &Settings,
    encoder: &str,
    source: &Source,
    out_w: u32,
    out_h: u32,
    dir: &Path,
    epoch_us: i64,
    has_audio: bool,
    log: Option<Arc<Mutex<VecDeque<String>>>>,
    resume: Option<&Resume>,
) -> Result<Child, String> {
    if resume.is_none() {
        let _ = std::fs::remove_dir_all(dir);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create buffer folder: {e}"))?;
    let fps = s.fps;
    let wrap = wrap_segments(s);

    let mut cmd = win::ffmpeg();
    // Keep our timestamps as they are (time since epoch_us). Without this a
    // resumed capture, which starts minutes into the clock, would get the gap
    // filled with minutes of copies of its first frame.
    cmd.args(["-loglevel", "error", "-copyts"]);
    if has_audio {
        // Raw float PCM from our mixer. Sample 0 == epoch_us, exactly like the
        // video's setpts below, so audio and video line up by construction.
        cmd.args(["-f", "f32le", "-ar", "48000", "-ac", "4", "-i", "pipe:0"]);
    }
    // Let Windows deliver every refresh (a 60 fps cap on a 144 Hz screen yields
    // only every 3rd refresh = 48 fps, which then stutters). Frames keep their
    // own capture timestamps; the first frame anchors them to the wall clock so
    // they line up with the audio, and `fps` picks evenly spaced frames.
    let cap = (fps * 2).max(240);
    let head = match source {
        Source::Dda(idx) => format!("ddagrab=output_idx={idx}:framerate={fps}:draw_mouse={}", s.capture_cursor as u8),
        Source::Wgc(target) => format!(
            "gfxcapture={target}:max_framerate={cap}:capture_cursor={}:display_border=0:width={out_w}:height={out_h}:resize_mode=scale_aspect",
            s.capture_cursor as u8
        ),
    };
    let mut graph = format!("{head},setpts='if(eq(N,0),st(0,RTCTIME-PTS*TB*1000000));(ld(0)+PTS*TB*1000000-{epoch_us})/(TB*1000000)'");
    if s.constant_fps {
        graph.push_str(&format!(",fps={fps}"));
    }
    graph.push_str(encoder::capture_filter_suffix(encoder));
    graph.push_str("[v]");
    cmd.args(["-filter_complex", &graph]);
    let mut maps = vec!["-map".to_string(), "[v]".to_string()];
    if has_audio {
        // The audio gets a filter graph of its own. In one shared graph ffmpeg
        // only runs the graph when audio arrives, so the screen capture was
        // polled ~15 times a second and the rest of the 60 fps were repeats
        // (measured: 14 new images/s shared vs 59/s split).
        // A resumed capture joins the mix later: its sample 0 is a later one.
        // (-itsoffset does not work here: with -copyts the piped audio would
        // still start at 0 and ffmpeg waits for it to catch up with the video.)
        let shift = resume.map(|r| format!("asetpts=PTS+{:.6}/TB,", r.audio_sample as f64 / 48000.0)).unwrap_or_default();
        let audio = if s.separate_tracks {
            for t in ["[a0]", "[a1]", "[a2]"] {
                maps.extend(["-map".to_string(), t.to_string()]);
            }
            format!("[0:a]{shift}asplit=3[x][y][z];[x]pan=stereo|c0=c0+c2|c1=c1+c3[a0];[y]pan=stereo|c0=c0|c1=c1[a1];[z]pan=stereo|c0=c2|c1=c3[a2]")
        } else {
            maps.extend(["-map".to_string(), "[a0]".to_string()]);
            format!("[0:a]{shift}pan=stereo|c0=c0+c2|c1=c1+c3[a0]")
        };
        cmd.args(["-filter_complex", &audio]);
    }
    cmd.args(&maps);
    cmd.args(encoder::video_args(&VideoParams {
        encoder,
        fps,
        bitrate_kbps: s.bitrate_mbps * 1000,
        vbr: s.rate_control == "vbr",
        preset: &s.quality_preset,
    }));
    // A keyframe every SEG seconds, counted from the first frame (which is not
    // at 0 for a resumed capture).
    cmd.args(["-force_key_frames", &format!("expr:if(isnan(prev_forced_t),1,gte(t-prev_forced_t,{}))", SEG - 0.001)]);
    if let (Source::Dda(_), Some(bsf)) = (source, dda_color_fix(encoder)) {
        cmd.args(["-bsf:v", bsf]);
    }
    if has_audio {
        cmd.args(["-c:a", "aac", "-b:a", &format!("{}k", s.audio_bitrate_kbps)]);
        if s.separate_tracks {
            cmd.args(["-metadata:s:a:0", "title=Mix", "-metadata:s:a:1", "title=System", "-metadata:s:a:2", "title=Microphone"]);
        }
    }
    cmd.args(["-f", "segment", "-segment_time", &SEG.to_string(), "-segment_format", "mpegts", "-reset_timestamps", "0"]);
    cmd.args(["-segment_wrap", &wrap.to_string()]);
    if let Some(r) = resume {
        cmd.args(["-segment_start_number", &(r.segment % wrap.max(1)).to_string()]);
    }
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

pub(crate) struct Segment {
    pub file: String,
    pub start: f64,
    pub end: f64,
}

/// The finished segments of a recording, oldest first. After the capture was
/// resumed (see `Recorder::resume`) this includes the earlier run's segments
/// that the new run has not overwritten yet.
pub(crate) fn read_list(dir: &Path) -> Vec<Segment> {
    let cur = parse_list(&dir.join("list.csv"));
    let prev_path = dir.join("prev.csv");
    let Some(cutoff) = std::fs::metadata(&prev_path).and_then(|m| m.modified()).ok() else { return cur };
    let first = cur.first().map(|s| s.start).unwrap_or(f64::MAX);
    // A file written after prev.csv belongs to the new run (reused ring slot).
    let untouched = |f: &str| std::fs::metadata(dir.join(f)).and_then(|m| m.modified()).map(|m| m <= cutoff).unwrap_or(false);
    let mut out: Vec<Segment> = parse_list(&prev_path)
        .into_iter()
        .filter(|s| s.start < first - 0.01 && !cur.iter().any(|c| c.file == s.file) && untouched(&s.file))
        .collect();
    out.extend(cur);
    out
}

fn parse_list(path: &Path) -> Vec<Segment> {
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    text.lines()
        .filter_map(|l| {
            let mut p = l.rsplitn(3, ',');
            let end: f64 = p.next()?.trim().parse().ok()?;
            let start: f64 = p.next()?.trim().parse().ok()?;
            let file = p.next()?.trim().trim_matches('"').to_string();
            // ffmpeg lists the first segment as starting at 0, which for a
            // resumed capture is minutes too early. Segments are SEG long.
            let start = if start == 0.0 { (end - SEG).max(0.0) } else { start };
            Some(Segment { file, start, end })
        })
        .collect()
}

/// The segment(s) still being written after the last finished one.
pub(crate) fn in_progress(session: &Session, list: &[Segment]) -> Vec<String> {
    let Some(last) = list.last() else { return vec![] };
    let idx: u32 = last.file.trim_start_matches('s').trim_end_matches(".ts").parse().unwrap_or(0);
    let mtime = |f: &str| std::fs::metadata(session.dir.join(f)).and_then(|m| m.modified()).ok();
    let Some(last_m) = mtime(&last.file) else { return vec![] };
    let mut out = Vec::new();
    for k in 1..=2 {
        let f = format!("s{:05}.ts", (idx + k) % session.wrap.max(1));
        // A file left over from the previous lap of the ring is older.
        match mtime(&f) {
            Some(m) if m >= last_m => out.push(f),
            _ => break,
        }
    }
    out
}

/// What a clip is made of: buffer segments (file, start time) and its length.
pub struct ClipPlan {
    pub files: Vec<(String, f64)>,
    pub start: f64,
    pub duration: f64,
}

/// Picks the files for a clip of `seconds` that ends exactly at the key press.
/// The clip starts on the last keyframe at/before `press - seconds` (so it is
/// never shorter than asked, and at most SEG longer).
pub fn plan_clip(session: &Session, press_us: i64, seconds: f64) -> Result<ClipPlan, String> {
    let t_press = (press_us - session.epoch_us) as f64 / 1e6;
    let from = t_press - seconds;
    // Give the encoder and muxer a moment to flush the frames up to the press.
    let settle = Duration::from_millis(280);
    let since = Duration::from_micros((now_us() - press_us).max(0) as u64);
    if since < settle {
        std::thread::sleep(settle - since);
    }
    let list = read_list(&session.dir);
    let Some(last) = list.last() else {
        return Err("The replay buffer is still empty â€“ try again in a moment.".into());
    };
    if last.end < t_press - 3.0 {
        return Err("stale".into()); // this recording stopped producing frames
    }
    let first = list.iter().rposition(|s| s.start <= from + 0.02).unwrap_or(0);
    let start = list[first].start;
    let mut files: Vec<(String, f64)> = list[first..].iter().filter(|s| s.start < t_press).map(|s| (s.file.clone(), s.start)).collect();
    if last.end < t_press {
        let mut t = last.end;
        for f in in_progress(session, &list) {
            files.push((f, t));
            t += SEG;
        }
    }
    if files.is_empty() {
        return Err("Nothing recorded for that moment yet.".into());
    }
    Ok(ClipPlan { files, start, duration: (t_press - start).max(0.1) })
}

/// A thumbnail for the clip, taken straight from the buffer (no need to wait
/// for the clip file), at the same spot the library would pick.
pub fn clip_thumb(session: &Session, plan: &ClipPlan, dst: &Path) -> bool {
    if let Some(d) = dst.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let at = plan.start + if plan.duration > 2.0 { (plan.duration * 0.35).min(8.0) } else { 0.0 };
    let (file, seg_start) = plan.files.iter().rev().find(|(_, s)| *s <= at).unwrap_or(&plan.files[0]);
    win::ffmpeg()
        .args(["-loglevel", "error", "-y", "-ss", &format!("{:.2}", (at - seg_start).max(0.0)), "-i"])
        .arg(session.dir.join(file))
        .args(["-frames:v", "1", "-vf", "scale=480:-2:flags=bilinear", "-q:v", "4"])
        .arg(dst)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Stitch the buffered segments before `press_us` into an MP4.
pub fn save_clip(session: &Session, press_us: i64, seconds: u32, crop: Option<Rect>, out: &Path) -> Result<f64, String> {
    let plan = plan_clip(session, press_us, seconds as f64)?;
    write_clip(session, &plan, crop, out)?;
    Ok(plan.duration)
}

/// Writes a planned clip. Without a crop nothing is re-encoded: the segments
/// are copied into the MP4 as they are, so the time it takes is just the time
/// to write the file.
pub fn write_clip(session: &Session, plan: &ClipPlan, crop: Option<Rect>, out: &Path) -> Result<(), String> {
    let duration = plan.duration;
    // MPEG-TS is made to be concatenated byte-for-byte and the segments share
    // one continuous clock, so ffmpeg reads them back to back with the concat
    // protocol, straight from disk. (Feeding them through a pipe instead is
    // ~20x slower on Windows: a 5 minute clip took over a minute.)
    let names: Vec<&str> = plan.files.iter().map(|(f, _)| f.as_str()).collect();
    let joined = names.join("|");
    let direct = joined.len() < 24_000; // stay well inside the command-line limit
    let mut cmd = win::ffmpeg();
    cmd.current_dir(&session.dir);
    cmd.args(["-loglevel", "error", "-y"]);
    if direct {
        cmd.args(["-i", &format!("concat:{joined}")]);
    } else {
        cmd.args(["-f", "mpegts", "-i", "pipe:0"]);
    }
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
    // No +faststart: it rewrites the whole file a second time.
    cmd.args(encoder::mp4_tag_args(&session.encoder));
    cmd.arg(out);
    cmd.stdin(if direct { Stdio::null() } else { Stdio::piped() }).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    win::attach_to_job(&child);
    let feeder = if direct {
        None
    } else {
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let files: Vec<PathBuf> = names.iter().map(|f| session.dir.join(f)).collect();
        Some(std::thread::spawn(move || {
            for f in files {
                if let Ok(mut file) = std::fs::File::open(&f) {
                    if std::io::copy(&mut file, &mut stdin).is_err() {
                        break; // ffmpeg stopped reading (reached -t)
                    }
                }
            }
        }))
    };
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if let Some(f) = feeder {
        let _ = f.join();
    }
    if !output.status.success() {
        let _ = std::fs::remove_file(out);
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Saving failed: {}", err.lines().last().unwrap_or("unknown error")));
    }
    Ok(())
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
