//! The replay buffer.
//!
//! One ffmpeg process captures the monitor with Windows.Graphics.Capture,
//! encodes on the GPU and writes 1-second MPEG-TS segments into a ring of files
//! on disk. Saving a clip just stitches the last N segments together without
//! re-encoding, which takes a fraction of a second and costs no quality.

use crate::audio::{AudioPipeline, Volumes};
use crate::encoder::{self, VideoParams};
use crate::settings::Settings;
use crate::win::{self, MonitorInfo, Rect};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
}

/// Everything needed to cut a clip out of a running session.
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
}

pub struct Recorder {
    child: Option<Child>,
    audio: Option<AudioPipeline>,
    session: Option<Session>,
    pub status: RecorderStatus,
    log: Arc<Mutex<VecDeque<String>>>,
    pub volumes: Arc<Volumes>,
    next_id: u64,
    pub failures: u32,
}

pub fn now_us() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0)
}

fn even(v: f64) -> u32 {
    ((v / 2.0).floor() as u32 * 2).max(2)
}

impl Recorder {
    pub fn new(volumes: Arc<Volumes>) -> Self {
        Self {
            child: None,
            audio: None,
            session: None,
            status: RecorderStatus { state: "off".into(), ..Default::default() },
            log: Arc::new(Mutex::new(VecDeque::new())),
            volumes,
            next_id: 1,
            failures: 0,
        }
    }

    pub fn session(&self) -> Option<Session> {
        self.session.clone()
    }

    pub fn is_running(&self) -> bool {
        self.child.is_some()
    }

    /// True when the ffmpeg process died unexpectedly.
    pub fn has_crashed(&mut self) -> bool {
        match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) | Some(Err(_)) => true,
            _ => false,
        }
    }

    pub fn last_log(&self) -> String {
        self.log.lock().iter().rev().take(3).cloned().collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(a) = self.audio.take() {
            a.stop();
        }
        self.session = None;
        self.status.state = "off".into();
    }

    pub fn start(&mut self, s: &Settings, encoder: &str, buffer_root: &Path) -> Result<(), String> {
        self.stop();
        self.status = RecorderStatus { state: "starting".into(), ..Default::default() };

        let monitor = win::find_monitor(&s.monitor).ok_or("No display found")?;
        let (mw, mh) = (monitor.rect.w as f64, monitor.rect.h as f64);
        let target_h: f64 = s.resolution.parse().unwrap_or(0.0);
        let (out_w, out_h) = if target_h > 0.0 && target_h < mh {
            (even(mw * target_h / mh), even(target_h))
        } else {
            (even(mw), even(mh))
        };

        let dir = buffer_root.join("session");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create buffer folder: {e}"))?;

        let fps = s.fps;
        let bitrate = s.bitrate_mbps * 1000;
        let wrap = s.clip_seconds + (s.clip_seconds / 4).max(30);
        let epoch_us = now_us();

        let has_audio = s.record_system_audio || s.record_mic;
        let mut cmd = win::ffmpeg();
        cmd.args(["-loglevel", "error"]);
        if has_audio {
            // Raw float PCM from our mixer. Timestamps come from the sample count,
            // and sample 0 == epoch_us, exactly like the video's setpts below.
            cmd.args(["-f", "f32le", "-ar", "48000", "-ac", "4", "-i", "pipe:0"]);
        }

        let mut graph = format!(
            "gfxcapture=hmonitor={}:max_framerate={fps}:capture_cursor={}:display_border=0:width={out_w}:height={out_h}:resize_mode=scale_aspect,setpts=(RTCTIME-{epoch_us})/(TB*1000000)",
            monitor.handle,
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
            bitrate_kbps: bitrate,
            vbr: s.rate_control == "vbr",
            preset: &s.quality_preset,
        }));
        cmd.args(["-force_key_frames", "expr:gte(t,n_forced*1)"]);
        if has_audio {
            cmd.args(["-c:a", "aac", "-b:a", &format!("{}k", s.audio_bitrate_kbps)]);
            if s.separate_tracks {
                cmd.args(["-metadata:s:a:0", "title=Mix", "-metadata:s:a:1", "title=System", "-metadata:s:a:2", "title=Microphone"]);
            }
        }
        cmd.args(["-f", "segment", "-segment_time", "1", "-segment_format", "mpegts", "-reset_timestamps", "0"]);
        cmd.args(["-segment_wrap", &wrap.to_string()]);
        cmd.args(["-segment_list", &dir.join("list.csv").to_string_lossy()]);
        cmd.args(["-segment_list_type", "csv", "-segment_list_size", &(wrap - 5).to_string()]);
        cmd.arg(dir.join("s%05d.ts"));

        cmd.stdin(if has_audio { Stdio::piped() } else { Stdio::null() });
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| format!("Could not start ffmpeg: {e}"))?;
        win::attach_to_job(&child);
        if s.high_priority {
            win::set_high_priority(&child);
        }

        // Keep the last few error lines for the UI.
        if let Some(err) = child.stderr.take() {
            let log = self.log.clone();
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

        if has_audio {
            let stdin = child.stdin.take().ok_or("no stdin")?;
            self.volumes.set(s.system_volume, s.mic_volume);
            self.audio = Some(AudioPipeline::start(
                s.record_system_audio.then(|| s.system_device.clone()),
                s.record_mic.then(|| s.mic_device.clone()),
                self.volumes.clone(),
                stdin,
            ));
        }

        let id = self.next_id;
        self.next_id += 1;
        self.session = Some(Session {
            dir,
            epoch_us,
            monitor: monitor.clone(),
            out_w,
            out_h,
            encoder: encoder.to_string(),
            bitrate_kbps: bitrate,
            fps,
            started: Instant::now(),
            id,
        });
        self.child = Some(child);
        self.status = RecorderStatus {
            state: "recording".into(),
            error: None,
            encoder: encoder.to_string(),
            width: out_w,
            height: out_h,
            fps,
            seconds: s.clip_seconds,
            monitor: monitor.label.clone(),
            audio: has_audio,
        };
        Ok(())
    }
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

/// Stitch the buffered segments around `press_us` into an MP4.
/// Waits (max ~3 s) for the segment containing the key press to be finished.
pub fn save_clip(
    session: &Session,
    press_us: i64,
    seconds: u32,
    crop: Option<Rect>,
    out: &Path,
) -> Result<f64, String> {
    let t_press = (press_us - session.epoch_us) as f64 / 1e6;
    let deadline = Instant::now() + Duration::from_millis(3500);
    let segs = loop {
        let list = read_list(&session.dir);
        if list.last().map(|s| s.end >= t_press).unwrap_or(false) {
            break list;
        }
        if Instant::now() > deadline {
            if list.is_empty() {
                return Err("The replay buffer is still empty – try again in a moment.".into());
            }
            break list;
        }
        std::thread::sleep(Duration::from_millis(60));
    };
    let from = t_press - seconds as f64;
    let chosen: Vec<&Segment> = segs.iter().filter(|s| s.end > from && s.start <= t_press + 0.05).collect();
    if chosen.is_empty() {
        return Err("Nothing recorded for that moment yet.".into());
    }
    let duration = chosen.last().unwrap().end - chosen.first().unwrap().start;

    let list_path = out.with_extension("concat.txt");
    let mut body = String::new();
    for s in &chosen {
        let p = session.dir.join(&s.file);
        body.push_str(&format!("file '{}'\n", p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''")));
    }
    std::fs::write(&list_path, body).map_err(|e| e.to_string())?;

    let mut cmd = win::ffmpeg();
    cmd.args(["-loglevel", "error", "-f", "concat", "-safe", "0", "-i"]).arg(&list_path);
    cmd.args(["-map", "0"]);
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
    let output = cmd.stdout(Stdio::null()).stderr(Stdio::piped()).output().map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&list_path);
    if !output.status.success() {
        let _ = std::fs::remove_file(out);
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Saving failed: {}", err.lines().last().unwrap_or("unknown error")));
    }
    Ok(duration)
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
