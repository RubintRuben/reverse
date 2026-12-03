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
    Shot { press_us: i64, frame: Frame, monitor: MonitorInfo },
}

pub struct Pending {
    kind: PendingKind,
    /// The window in the foreground when the key was pressed.
    window: WindowInfo,
    /// The game recorded in the background (may not be in the foreground).
    game: Option<Session>,
    id: u64,
}

impl Pending {
    /// The window "Game window" refers to: like Medal, the game being
    /// recorded in the background (the last game you had open, even when it
    /// is behind other windows), otherwise the foreground app if it is a
    /// game. A browser or any other ordinary app is never "the game".
    fn game_window(&self) -> Option<WindowInfo> {
        if let Some(w) = self.game.as_ref().and_then(|g| g.window.clone()) {
            return Some(w);
        }
        win::looks_like_game(&self.window).then(|| self.window.clone())
    }
}

fn play(app: &AppHandle, cue: Cue) {
    let s = state(app).settings.read().clone();
    if s.sound_enabled {
        sound::play(cue, s.sound_volume);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Game,
    Screen,
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

pub(crate) fn notify(app: &AppHandle, monitor: Rect, payload: serde_json::Value, cue: Option<Cue>) {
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
        "game": pending.game_window().map(|w| w.display_name()).unwrap_or_default(),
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
    let (session, game) = {
        let r = st.recorder.lock();
        (r.session(), r.game_session())
    };
    let s = st.settings.read().clone();
    let Some(mut session) = session else {
        let m = win::find_monitor(&s.monitor).map(|m| m.rect).unwrap_or_default();
        error(app, m, if s.buffer_enabled { "Recording is starting…" } else { "Recording is turned off" });
        return;
    };
    // Instant feedback, like Medal: the moment is already safe in the buffer.
    play(app, Cue::Clip);
    // The display may have changed resolution since recording started.
    if let Some(m) = win::monitors().into_iter().find(|m| m.handle == session.monitor.handle) {
        session.monitor = m;
    }
    let mon = session.monitor.rect;
    let pending = Pending { kind: PendingKind::Clip { press_us, session }, window, game, id: next_id(app) };
    dispatch(app, pending, mon, &s.capture_target);
}

fn dispatch(app: &AppHandle, pending: Pending, mon: Rect, target: &str) {
    let has_game = pending.game_window().is_some();
    match target {
        "ask" if has_game => ask(app, pending, mon),
        "game" if has_game => finish(app.clone(), pending, Target::Game),
        _ => finish(app.clone(), pending, Target::Screen),
    }
}

pub fn shot_hotkey(app: &AppHandle) {
    if cycle_picker(app, false) {
        return;
    }
    let press_us = now_us();
    let window = win::foreground_window();
    let st = state(app);
    let s = st.settings.read().clone();
    let game = st.recorder.lock().game_session();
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
        play(&app2, Cue::Shot);
        let mon = monitor.rect;
        let pending = Pending { kind: PendingKind::Shot { press_us, frame, monitor }, window, game, id: next_id(&app2) };
        dispatch(&app2, pending, mon, &s.capture_target);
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
        let game_window = pending.game_window();
        let r = match pending.kind {
            PendingKind::Clip { press_us, session } => {
                finish_clip(&app, press_us, &session, pending.game.as_ref(), &pending.window, game_window.as_ref(), target)
            }
            PendingKind::Shot { press_us, frame, monitor } => {
                finish_shot(&app, press_us, frame, &monitor, pending.game.as_ref(), &pending.window, game_window.as_ref(), target)
            }
        };
        if let Err((mon, e)) = r {
            error(&app, mon, e);
        }
    });
}

fn finish_clip(
    app: &AppHandle,
    press_us: i64,
    session: &Session,
    game: Option<&Session>,
    fg: &WindowInfo,
    game_window: Option<&WindowInfo>,
    target: Target,
) -> Result<(), (Rect, String)> {
    let mon = session.monitor.rect;
    let st = state(app);
    let s = st.settings.read().clone();
    let root = st.library.root();
    let dir = library::clips_dir(&root);
    std::fs::create_dir_all(&dir).map_err(|e| (mon, e.to_string()))?;
    let name = match (target, game_window) {
        (Target::Game, Some(w)) => w.display_name(),
        _ if fg.is_desktop || fg.is_self => game_window.map(|w| w.display_name()).unwrap_or_else(|| "Desktop".into()),
        _ => fg.display_name(),
    };
    let stem = library::sanitize_file_name(&format!("{name} {}", timestamp()));
    let out = library::unique_path(&dir, &stem, "mp4");

    // 1) The game's own window recording: correct even when the game is
    //    behind other windows. 2) Otherwise the screen recording, cropped to
    //    the window when the game is a non-fullscreen window in the foreground.
    let mut plans: Vec<(&Session, recorder::ClipPlan, Option<Rect>)> = Vec::new();
    if target == Target::Game {
        if let Some(g) = game {
            match recorder::plan_clip(g, press_us, s.clip_seconds as f64) {
                Ok(p) => plans.push((g, p, None)),
                Err(e) => eprintln!("game clip: {e}"),
            }
        }
    }
    let crop = match (target, game_window) {
        (Target::Game, Some(w)) if plans.is_empty() => recorder::crop_for_window(session, &win::window_info(w.hwnd).client),
        _ => None,
    };
    match recorder::plan_clip(session, press_us, s.clip_seconds as f64) {
        Ok(p) => plans.push((session, p, crop)),
        Err(e) if plans.is_empty() => return Err((mon, e)),
        Err(_) => {}
    }

    // Like Medal: the clip is there the moment you press the key. The toast
    // (with a thumbnail taken straight from the buffer) shows right away and
    // the file is written behind it, which only takes as long as the disk
    // needs to write it (nothing is re-encoded).
    let (id, thumb) = st.library.id_and_thumb(&out).ok_or((mon, "Library error".to_string()))?;
    let (first_session, first_plan, _) = &plans[0];
    let has_thumb = recorder::clip_thumb(first_session, first_plan, &thumb);
    notify(
        app,
        mon,
        json!({ "type": "toast", "variant": "clip", "title": "clipSaved", "seconds": first_plan.duration.round(), "thumb": has_thumb.then(|| thumb.to_string_lossy().to_string()), "id": id }),
        None,
    );

    let mut saved: Option<(f64, u32, u32)> = None;
    let mut last_err = String::new();
    for (sess, plan, crop) in &plans {
        match recorder::write_clip(sess, plan, *crop, &out) {
            Ok(()) => {
                let (w, h) = crop.map(|r| (r.w as u32, r.h as u32)).unwrap_or((sess.out_w, sess.out_h));
                saved = Some((plan.duration, w, h));
                break;
            }
            Err(e) => last_err = e,
        }
    }
    let Some((duration, w, h)) = saved else {
        let _ = std::fs::remove_file(&thumb);
        return Err((mon, last_err));
    };
    let item = st
        .library
        .add(&out, Meta { title: stem.clone(), game: name, favorite: false, created: chrono::Local::now().timestamp_millis(), duration, width: w, height: h })
        .ok_or((mon, "Library error".to_string()))?;
    let removed = st.library.enforce_limit(s.storage_limit_gb);
    if s.clip_clipboard {
        // Ready to paste into Discord & co.
        let _ = copy_files(&[out.clone()]);
    }
    let _ = app.emit("library-changed", json!({ "added": item, "removed": removed }));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn finish_shot(
    app: &AppHandle,
    press_us: i64,
    frame: Frame,
    monitor: &MonitorInfo,
    game: Option<&Session>,
    fg: &WindowInfo,
    game_window: Option<&WindowInfo>,
    target: Target,
) -> Result<(), (Rect, String)> {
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
    let window = match (target, game_window) {
        (Target::Game, Some(w)) => w.clone(),
        _ => fg.clone(),
    };
    // The game is behind other windows: take the picture from its own recording.
    let from_game = target == Target::Game && game.is_some() && fg.hwnd != window.hwnd;
    let mut cropped = false;
    if from_game {
        match recorder::frame_at(game.unwrap(), press_us) {
            Ok(i) => {
                img = i;
                cropped = true;
            }
            Err(e) => eprintln!("game frame: {e}"),
        }
    }
    if target == Target::Game && !cropped {
        let fresh = win::window_info(window.hwnd);
        let client = if fresh.client.w > 0 { fresh.client } else { window.client };
        if let Some(r) = client.intersect(&mon) {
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
    let game = if target == Target::Screen && (fg.is_desktop || fg.is_self) { "Desktop".to_string() } else { window.display_name() };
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
    let copied = s.screenshot_clipboard && {
        let png = if ext == "png" { std::fs::read(&out).ok() } else { None };
        match copy_image(&img, png) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("clipboard: {e}");
                false
            }
        }
    };
    let item = st
        .library
        .add(&out, Meta { title: stem, game, favorite: false, created: chrono::Local::now().timestamp_millis(), duration: 0.0, width: w, height: h })
        .ok_or((mon, "Library error".to_string()))?;
    notify(
        app,
        mon,
        json!({ "type": "toast", "variant": "shot", "title": "shotSaved", "copied": copied, "thumb": item.thumb, "id": item.id }),
        None,
    );
    let _ = app.emit("library-changed", json!({ "added": item, "removed": 0 }));
    Ok(())
}

/// Puts the picture on the clipboard as CF_DIB (Paint, Office, games…) plus
/// "PNG" (Discord, browsers, chat apps), so pasting works everywhere.
pub fn copy_image(img: &image::RgbaImage, png: Option<Vec<u8>>) -> Result<(), String> {
    let (w, h) = img.dimensions();
    let mut dib = Vec::with_capacity(40 + (w * h * 4) as usize);
    for v in [40u32, w] {
        dib.extend_from_slice(&v.to_le_bytes());
    }
    dib.extend_from_slice(&(h as i32).to_le_bytes()); // bottom-up rows
    dib.extend_from_slice(&1u16.to_le_bytes()); // planes
    dib.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&(w * h * 4).to_le_bytes());
    dib.extend_from_slice(&[0u8; 16]); // resolution + palette fields
    let raw = img.as_raw();
    let stride = (w * 4) as usize;
    for row in (0..h as usize).rev() {
        for px in raw[row * stride..(row + 1) * stride].chunks_exact(4) {
            dib.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    let png = match png {
        Some(p) => p,
        None => {
            use image::ImageEncoder;
            let mut out = Vec::new();
            image::codecs::png::PngEncoder::new_with_quality(&mut out, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Sub)
                .write_image(raw, w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
            out
        }
    };
    let _clip = clipboard_win::Clipboard::new_attempts(20).map_err(|e| e.to_string())?;
    // `set` empties the clipboard first, which also makes us its owner.
    clipboard_win::raw::set(8 /* CF_DIB */, &dib).map_err(|e| e.to_string())?;
    if let Some(fmt) = clipboard_win::raw::register_format("PNG") {
        let _ = clipboard_win::raw::set_without_clear(fmt.get(), &png);
    }
    Ok(())
}

pub fn copy_files(paths: &[PathBuf]) -> Result<(), String> {
    let list: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_string()).collect();
    let _clip = clipboard_win::Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
    clipboard_win::raw::set_file_list(&list).map_err(|e| e.to_string())
}
