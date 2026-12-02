//! What happens when you press the clip / screenshot hotkey.

use crate::library::{self, Meta};
use crate::recorder::{self, now_us, Session};
use crate::sound::{self, Cue};
use crate::win::{self, Frame, MonitorInfo, Rect, WindowInfo};
use crate::{overlay, AppState};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

pub enum PendingKind {
    Clip { press_us: i64, session: Session },
    Shot { frame: Frame, monitor: MonitorInfo },
}

pub struct Pending {
    kind: PendingKind,
    window: WindowInfo,
    id: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Game,
    Screen,
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

fn notify(app: &AppHandle, monitor: Rect, payload: serde_json::Value, cue: Option<Cue>) {
    let st = state(app);
    let s = st.settings.read().clone();
    if let Some(c) = cue {
        if s.sound_enabled {
            sound::play(c, s.sound_volume);
        }
    }
    if s.overlay_notifications {
        overlay::show(app, monitor, &s.overlay_position, false, payload.clone());
    }
    let _ = app.emit_to("main", "notify", payload);
}

fn error(app: &AppHandle, monitor: Rect, msg: impl Into<String>) {
    notify(app, monitor, json!({ "type": "toast", "variant": "error", "title": msg.into() }), Some(Cue::Error));
}

fn timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string()
}

/// Returns true when a picker was open and the key press was consumed by it.
fn cycle_picker(app: &AppHandle, clip: bool) -> bool {
    let st = state(app);
    let p = st.pending.lock();
    if let Some(p) = p.as_ref() {
        let is_clip = matches!(p.kind, PendingKind::Clip { .. });
        if is_clip == clip {
            overlay::send(app, json!({ "type": "cycle" }));
        }
        return true;
    }
    false
}

fn ask(app: &AppHandle, pending: Pending, monitor: Rect) {
    let st = state(app);
    let s = st.settings.read().clone();
    let clip = matches!(pending.kind, PendingKind::Clip { .. });
    let payload = json!({
        "type": "picker",
        "kind": if clip { "clip" } else { "shot" },
        "game": pending.window.display_name(),
        "seconds": s.clip_seconds,
        "timeout": s.ask_timeout_ms,
        "id": pending.id,
    });
    let id = pending.id;
    *st.pending.lock() = Some(pending);
    overlay::show(app, monitor, &s.overlay_position, true, payload);
    // Safety net: if the overlay never answers, fall back to the game window.
    let app2 = app.clone();
    let wait = s.ask_timeout_ms as u64 + 2500;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        choose(&app2, id, "game");
    });
}

fn next_id(app: &AppHandle) -> u64 {
    state(app).pending_seq.fetch_add(1, Ordering::Relaxed) + 1
}

pub fn clip_hotkey(app: &AppHandle) {
    if cycle_picker(app, true) {
        return;
    }
    let press_us = now_us();
    let window = win::foreground_window();
    let st = state(app);
    let session = st.recorder.lock().session();
    let s = st.settings.read().clone();
    let Some(mut session) = session else {
        let m = win::find_monitor(&s.monitor).map(|m| m.rect).unwrap_or_default();
        error(app, m, if s.buffer_enabled { "Recording is starting…" } else { "Recording is turned off" });
        return;
    };
    // The display may have changed resolution since recording started.
    if let Some(m) = win::monitors().into_iter().find(|m| m.handle == session.monitor.handle) {
        session.monitor = m;
    }
    let mon = session.monitor.rect;
    let pending = Pending { kind: PendingKind::Clip { press_us, session }, window, id: next_id(app) };
    let no_game = pending.window.is_desktop || pending.window.is_self;
    match s.capture_target.as_str() {
        "ask" if !no_game => ask(app, pending, mon),
        "game" if !no_game => finish(app.clone(), pending, Target::Game),
        _ => finish(app.clone(), pending, Target::Screen),
    }
}

pub fn shot_hotkey(app: &AppHandle) {
    if cycle_picker(app, false) {
        return;
    }
    let window = win::foreground_window();
    let st = state(app);
    let s = st.settings.read().clone();
    let monitor = if window.is_desktop || window.is_self {
        win::find_monitor(&s.monitor)
    } else {
        win::monitor_for_rect(&window.client)
    };
    let Some(monitor) = monitor else { return };
    let app2 = app.clone();
    // Grab immediately (a few ms) so the picture is of the exact moment.
    std::thread::spawn(move || {
        let frame = match win::grab_monitor(&monitor) {
            Ok(f) => f,
            Err(e) => return error(&app2, monitor.rect, e),
        };
        let mon = monitor.rect;
        let pending = Pending { kind: PendingKind::Shot { frame, monitor }, window, id: next_id(&app2) };
        let no_game = pending.window.is_desktop || pending.window.is_self;
        match s.capture_target.as_str() {
            "ask" if !no_game => ask(&app2, pending, mon),
            "game" if !no_game => finish(app2.clone(), pending, Target::Game),
            _ => finish(app2.clone(), pending, Target::Screen),
        }
    });
}

/// Called by the overlay picker.
pub fn choose(app: &AppHandle, id: u64, choice: &str) {
    let st = state(app);
    let pending = {
        let mut p = st.pending.lock();
        match p.as_ref() {
            Some(x) if x.id == id => p.take(),
            _ => None,
        }
    };
    let Some(pending) = pending else { return };
    overlay::set_interactive(app, false);
    match choice {
        "game" => finish(app.clone(), pending, Target::Game),
        "screen" => finish(app.clone(), pending, Target::Screen),
        _ => {} // cancelled
    }
}

fn finish(app: AppHandle, pending: Pending, target: Target) {
    std::thread::spawn(move || {
        let r = match pending.kind {
            PendingKind::Clip { press_us, session } => finish_clip(&app, press_us, &session, &pending.window, target),
            PendingKind::Shot { frame, monitor } => finish_shot(&app, frame, &monitor, &pending.window, target),
        };
        if let Err((mon, e)) = r {
            error(&app, mon, e);
        }
    });
}

fn finish_clip(app: &AppHandle, press_us: i64, session: &Session, window: &WindowInfo, target: Target) -> Result<(), (Rect, String)> {
    let mon = session.monitor.rect;
    let st = state(app);
    let s = st.settings.read().clone();
    let root = st.library.root();
    let dir = library::clips_dir(&root);
    std::fs::create_dir_all(&dir).map_err(|e| (mon, e.to_string()))?;
    let game = if target == Target::Game { window.display_name() } else if window.is_desktop || window.is_self { "Desktop".to_string() } else { window.display_name() };
    let stem = library::sanitize_file_name(&format!("{game} {}", timestamp()));
    let out = library::unique_path(&dir, &stem, "mp4");
    let crop = if target == Target::Game { recorder::crop_for_window(session, &window.client) } else { None };

    if crop.is_some() {
        notify(app, mon, json!({ "type": "toast", "variant": "saving", "title": "saving" }), None);
    }
    let duration = recorder::save_clip(session, press_us, s.clip_seconds, crop, &out).map_err(|e| (mon, e))?;
    let (w, h) = crop.map(|r| (r.w as u32, r.h as u32)).unwrap_or((session.out_w, session.out_h));
    let item = st
        .library
        .add(&out, Meta { title: stem.clone(), game, favorite: false, created: chrono::Local::now().timestamp_millis(), duration, width: w, height: h })
        .ok_or((mon, "Library error".to_string()))?;
    let removed = st.library.enforce_limit(s.storage_limit_gb);
    notify(
        app,
        mon,
        json!({ "type": "toast", "variant": "clip", "title": "clipSaved", "seconds": duration.round(), "thumb": item.thumb, "id": item.id }),
        Some(Cue::Clip),
    );
    let _ = app.emit("library-changed", json!({ "added": item, "removed": removed }));
    Ok(())
}

fn finish_shot(app: &AppHandle, frame: Frame, monitor: &MonitorInfo, window: &WindowInfo, target: Target) -> Result<(), (Rect, String)> {
    let mon = monitor.rect;
    let st = state(app);
    let s = st.settings.read().clone();
    let (fw, fh) = (frame.width, frame.height);
    let mut rgba = frame.bgra;
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
    let mut img = image::RgbaImage::from_raw(fw, fh, rgba).ok_or((mon, "Bad frame".to_string()))?;
    if target == Target::Game {
        if let Some(r) = window.client.intersect(&mon) {
            let sx = fw as f64 / mon.w as f64;
            let sy = fh as f64 / mon.h as f64;
            let x = ((r.x - mon.x) as f64 * sx) as u32;
            let y = ((r.y - mon.y) as f64 * sy) as u32;
            let w = ((r.w as f64 * sx) as u32).min(fw - x);
            let h = ((r.h as f64 * sy) as u32).min(fh - y);
            if w >= 16 && h >= 16 && (w < fw || h < fh) {
                img = image::imageops::crop_imm(&img, x, y, w, h).to_image();
            }
        }
    }
    let root = st.library.root();
    let dir = library::shots_dir(&root);
    std::fs::create_dir_all(&dir).map_err(|e| (mon, e.to_string()))?;
    let game = window.display_name();
    let stem = library::sanitize_file_name(&format!("{game} {}", timestamp()));
    let ext = match s.screenshot_format.as_str() { "jpg" => "jpg", "webp" => "webp", _ => "png" };
    let out = library::unique_path(&dir, &stem, ext);

    let (w, h) = img.dimensions();
    let write = || -> Result<(), String> {
        let f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        let mut bw = std::io::BufWriter::new(f);
        match ext {
            "jpg" => {
                let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bw, s.screenshot_quality)
                    .encode_image(&rgb)
                    .map_err(|e| e.to_string())
            }
            "webp" => image::codecs::webp::WebPEncoder::new_lossless(&mut bw)
                .encode(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string()),
            _ => {
                use image::ImageEncoder;
                image::codecs::png::PngEncoder::new_with_quality(&mut bw, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Adaptive)
                    .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
                    .map_err(|e| e.to_string())
            }
        }
    };
    write().map_err(|e| (mon, e))?;
    if s.screenshot_clipboard {
        copy_image(&img);
    }
    let item = st
        .library
        .add(&out, Meta { title: stem, game, favorite: false, created: chrono::Local::now().timestamp_millis(), duration: 0.0, width: w, height: h })
        .ok_or((mon, "Library error".to_string()))?;
    notify(
        app,
        mon,
        json!({ "type": "toast", "variant": "shot", "title": "shotSaved", "copied": s.screenshot_clipboard, "thumb": item.thumb, "id": item.id }),
        Some(Cue::Shot),
    );
    let _ = app.emit("library-changed", json!({ "added": item, "removed": 0 }));
    Ok(())
}

pub fn copy_image(img: &image::RgbaImage) {
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    let mut bmp = Vec::new();
    if image::codecs::bmp::BmpEncoder::new(&mut bmp)
        .encode(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
        .is_ok()
    {
        if let Ok(_clip) = clipboard_win::Clipboard::new_attempts(10) {
            let _ = clipboard_win::raw::set_bitmap(&bmp);
        }
    }
}

pub fn copy_files(paths: &[PathBuf]) -> Result<(), String> {
    let list: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_string()).collect();
    let _clip = clipboard_win::Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
    clipboard_win::raw::set_file_list(&list).map_err(|e| e.to_string())
}
