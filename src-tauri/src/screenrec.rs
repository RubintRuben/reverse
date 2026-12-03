//! The screen recorder: records until you stop it (F9 by default).
//!
//! It does not run a second encoder. The replay buffer is already encoding
//! the screen into half-second segments, so recording simply means "keep a
//! copy of every segment from now on". That makes starting/stopping instant,
//! costs no extra GPU time, and the result is exactly as smooth as clips.

use crate::library::{self, Meta};
use crate::recorder::{self, now_us, Session};
use crate::sound::{self, Cue};
use crate::{capture, encoder, overlay, win, AppState};
use serde_json::json;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub struct ScreenRec {
    /// Wall-clock start, in ms since the Unix epoch (for the UI timer).
    pub started_ms: i64,
    pub name: String,
    stop_us: Arc<std::sync::atomic::AtomicI64>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<Recorded, String>>>,
}

pub struct Recorded {
    pub path: PathBuf,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub name: String,
}

/// One continuous piece of the recording (a new one starts if the capture
/// pipeline restarts, e.g. after a settings change).
struct Part {
    session: Session,
    file: File,
    path: PathBuf,
    first: f64, // session time of the first copied segment
    cursor: f64, // end of the last copied segment
}

impl ScreenRec {
    pub fn start(app: &AppHandle) -> ScreenRec {
        let st = app.state::<AppState>();
        // Begin just after the start "ping", so the recording never contains it.
        let start_us = now_us() + 250_000;
        let fg = win::foreground_window();
        let name = if win::looks_like_game(&fg) { fg.display_name() } else { "Desktop".to_string() };
        let tmp = st.buffer_root().join("recording");
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(&tmp);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_us = Arc::new(std::sync::atomic::AtomicI64::new(0));
        let worker = {
            let (app, stop, stop_us, name) = (app.clone(), stop.clone(), stop_us.clone(), name.clone());
            std::thread::Builder::new()
                .name("screenrec".into())
                .spawn(move || run(&app, start_us, &tmp, &stop, &stop_us, name))
                .ok()
        };
        ScreenRec { started_ms: start_us / 1000, name, stop_us, stop, worker }
    }

    /// Stops at "now" and blocks until the file is written.
    pub fn finish(mut self) -> Result<Recorded, String> {
        self.stop_us.store(now_us(), Ordering::SeqCst);
        self.stop.store(true, Ordering::SeqCst);
        match self.worker.take() {
            Some(h) => h.join().map_err(|_| "Recorder thread crashed".to_string())?,
            None => Err("Recorder thread failed to start".into()),
        }
    }
}

fn append(part: &mut Part, file: &str) {
    if let Ok(mut f) = File::open(part.session.dir.join(file)) {
        let _ = std::io::copy(&mut f, &mut part.file);
    }
}

/// Copies every finished segment after `part.cursor` (and before `until`).
fn copy_new(part: &mut Part, until: f64) {
    let list = recorder::read_list(&part.session.dir);
    let from = part.cursor - 0.01;
    for seg in list.iter().filter(|s| s.start >= from && s.start < until) {
        append(part, &seg.file);
        part.cursor = seg.end;
    }
}

fn run(app: &AppHandle, start_us: i64, tmp: &Path, stop: &AtomicBool, stop_us: &std::sync::atomic::AtomicI64, name: String) -> Result<Recorded, String> {
    let st = app.state::<AppState>();
    let mut parts: Vec<(PathBuf, Option<f64>, Session)> = Vec::new(); // (file, duration limit, session)
    let mut cur: Option<Part> = None;
    loop {
        let stopping = stop.load(Ordering::SeqCst);
        let session = st.recorder.lock().session();
        // The capture restarted: close the current piece and begin a new one.
        if let (Some(p), Some(s)) = (&cur, &session) {
            if p.session.id != s.id {
                let mut p = cur.take().unwrap();
                copy_new(&mut p, f64::MAX);
                let _ = p.file.flush();
                parts.push((p.path, None, p.session));
            }
        }
        if cur.is_none() {
            if let Some(s) = &session {
                let list = recorder::read_list(&s.dir);
                if !list.is_empty() {
                    let t_start = (start_us - s.epoch_us) as f64 / 1e6;
                    // Start on the first keyframe after the key press.
                    let first = if parts.is_empty() { list.iter().position(|x| x.start >= t_start - 0.02) } else { Some(0) };
                    let Some(first) = first else {
                        if !stop.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(100));
                            continue;
                        }
                        break;
                    };
                    let path = tmp.join(format!("part{}.ts", parts.len()));
                    let file = File::create(&path).map_err(|e| e.to_string())?;
                    let start = list[first].start;
                    cur = Some(Part { session: s.clone(), file, path, first: start, cursor: start });
                }
            }
        }
        if stopping {
            break;
        }
        if let Some(p) = &mut cur {
            copy_new(p, f64::MAX);
        }
        std::thread::sleep(Duration::from_millis(200));
    }

    // Final piece: everything up to the moment of the stop key press.
    let stop_at = stop_us.load(Ordering::SeqCst);
    if let Some(mut p) = cur.take() {
        let settle = Duration::from_millis(300);
        let since = Duration::from_micros((now_us() - stop_at).max(0) as u64);
        if since < settle {
            std::thread::sleep(settle - since);
        }
        let t_stop = (stop_at - p.session.epoch_us) as f64 / 1e6;
        copy_new(&mut p, t_stop);
        let list = recorder::read_list(&p.session.dir);
        if list.last().map(|l| l.end < t_stop).unwrap_or(false) {
            for f in recorder::in_progress(&p.session, &list) {
                append(&mut p, &f);
            }
        }
        let _ = p.file.flush();
        let limit = (t_stop - p.first).max(0.1);
        parts.push((p.path, Some(limit), p.session));
    }
    if parts.is_empty() {
        return Err("Nothing was recorded – is recording turned on?".into());
    }

    let lib = st.library.root();
    let dir = library::clips_dir(&lib);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = library::sanitize_file_name(&format!("{name} {} (recording)", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
    let out = library::unique_path(&dir, &stem, "mp4");
    let (enc, w, h) = {
        let s = &parts.last().unwrap().2;
        (s.encoder.clone(), s.out_w, s.out_h)
    };
    let remux = |src: &Path, limit: Option<f64>, dst: &Path| -> Result<(), String> {
        let mut cmd = win::ffmpeg();
        cmd.args(["-loglevel", "error", "-y", "-f", "mpegts", "-i"]).arg(src);
        cmd.args(["-map", "0", "-c", "copy"]);
        if let Some(t) = limit {
            cmd.args(["-t", &format!("{t:.3}")]);
        }
        cmd.args(encoder::mp4_tag_args(&enc));
        cmd.arg(dst);
        let o = cmd.output().map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(())
        } else {
            Err(format!("Saving failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("unknown error")))
        }
    };
    if parts.len() == 1 {
        remux(&parts[0].0, parts[0].1, &out)?;
    } else {
        // Several pieces: remux each, then join them without re-encoding.
        let mut list = String::new();
        for (i, (src, limit, _)) in parts.iter().enumerate() {
            let mp4 = tmp.join(format!("part{i}.mp4"));
            remux(src, *limit, &mp4)?;
            list.push_str(&format!("file '{}'\n", mp4.to_string_lossy().replace('\\', "/").replace('\'', "'\\''")));
        }
        let lf = tmp.join("parts.txt");
        std::fs::write(&lf, list).map_err(|e| e.to_string())?;
        let mut cmd = win::ffmpeg();
        cmd.args(["-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&lf);
        cmd.args(["-c", "copy"]).args(encoder::mp4_tag_args(&enc)).arg(&out);
        let o = cmd.output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err("Joining the recording failed".into());
        }
    }
    let _ = std::fs::remove_dir_all(tmp);
    let (probed, pw, ph) = library::probe_video(&out);
    let duration = if probed > 0.0 { probed } else { parts.iter().filter_map(|p| p.1).sum() };
    let (w, h) = if pw > 0 { (pw, ph) } else { (w, h) };
    Ok(Recorded { path: out, duration, width: w, height: h, name })
}

/// Adds a finished recording to the library.
pub fn add_to_library(st: &AppState, r: &Recorded) -> Option<library::MediaItem> {
    let title = r.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    st.library.add(
        &r.path,
        Meta {
            title,
            game: r.name.clone(),
            favorite: false,
            created: chrono::Local::now().timestamp_millis(),
            duration: r.duration,
            width: r.width,
            height: r.height,
        },
    )
}

/// The record hotkey / button: starts or stops the screen recording.
pub fn toggle(app: &AppHandle) {
    let st = app.state::<AppState>();
    let running = st.screen_rec.lock().take();
    match running {
        None => {
            if st.recording.swap(true, Ordering::SeqCst) {
                return; // the previous recording is still being saved
            }
            let s = st.settings.read().clone();
            if s.sound_enabled {
                sound::play(Cue::RecStart, s.sound_volume);
            }
            let rec = ScreenRec::start(app);
            let since = rec.started_ms;
            *st.screen_rec.lock() = Some(rec);
            if !st.recorder.lock().is_running() {
                let app = app.clone();
                std::thread::spawn(move || crate::apply_recorder(&app));
            }
            show_indicator(app, since);
            crate::emit_status(app);
        }
        Some(rec) => {
            overlay::hide_indicator(app);
            crate::emit_status(app);
            let s = st.settings.read().clone();
            let app = app.clone();
            std::thread::spawn(move || {
                let result = rec.finish();
                let st = app.state::<AppState>();
                st.recording.store(false, Ordering::SeqCst);
                if s.sound_enabled {
                    sound::play(if result.is_ok() { Cue::RecStop } else { Cue::Error }, s.sound_volume);
                }
                let mon = win::find_monitor(&s.monitor).map(|m| m.rect).unwrap_or_default();
                match result {
                    Ok(r) => match add_to_library(&st, &r) {
                        Some(item) => {
                            capture::notify(
                                &app,
                                mon,
                                json!({ "type": "toast", "variant": "clip", "title": "recSaved", "seconds": r.duration.round(), "thumb": item.thumb, "id": item.id }),
                                None,
                            );
                            let _ = app.emit("library-changed", json!({ "added": item, "removed": 0 }));
                        }
                        None => capture::notify(&app, mon, json!({ "type": "toast", "variant": "error", "title": "Library error" }), None),
                    },
                    Err(e) => capture::notify(&app, mon, json!({ "type": "toast", "variant": "error", "title": e }), None),
                }
                if !st.settings.read().buffer_enabled {
                    crate::apply_recorder(&app);
                }
                crate::emit_status(&app);
            });
        }
    }
}

/// Shows the red dot + timer (if enabled) on the recorded monitor.
pub fn show_indicator(app: &AppHandle, since_ms: i64) {
    let s = app.state::<AppState>().settings.read().clone();
    if !s.record_indicator {
        return;
    }
    let mon = win::find_monitor(&s.monitor).map(|m| m.rect).unwrap_or_default();
    let app = app.clone();
    // Creating a webview must not happen on the hotkey/IPC thread.
    std::thread::spawn(move || overlay::show_indicator(&app, mon, &s.record_indicator_position, since_ms));
}
