mod achievements;
mod apps;
mod audio;
mod capture;
mod commands;
mod encoder;
mod export;
mod library;
mod minecraft;
mod overlay;
mod recorder;
mod screenrec;
mod settings;
mod sound;
mod wallpaper;
mod win;

use parking_lot::{Mutex, RwLock};
use recorder::Recorder;
use settings::Settings;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub struct AppState {
    pub settings: RwLock<Settings>,
    pub settings_path: PathBuf,
    pub recorder: Mutex<Recorder>,
    pub library: library::Library,
    pub encoders: RwLock<Option<Vec<encoder::EncoderInfo>>>,
    pub pending: Mutex<Option<capture::Pending>>,
    pub pending_seq: AtomicU64,
    pub quitting: AtomicBool,
    pub hotkey_errors: Mutex<Vec<String>>,
    pub hotkeys_suspended: AtomicBool,
    pub default_buffer_dir: PathBuf,
    /// Serialises recorder restarts.
    pub restart_lock: Mutex<()>,
    /// The running screen recording (F9).
    pub screen_rec: Mutex<Option<screenrec::ScreenRec>>,
    /// True from the start of a screen recording until it is saved.
    pub recording: AtomicBool,
    /// A game is the foreground window (the UI pauses its live wallpaper).
    pub game_in_front: AtomicBool,
}

impl AppState {
    /// The capture pipeline runs while the replay buffer is on, and also
    /// while a screen recording is in progress.
    pub fn capture_wanted(&self) -> bool {
        self.settings.read().buffer_enabled || self.recording.load(Ordering::SeqCst)
    }

    pub fn buffer_root(&self) -> PathBuf {
        let s = self.settings.read();
        if s.buffer_dir.trim().is_empty() {
            self.default_buffer_dir.clone()
        } else {
            PathBuf::from(s.buffer_dir.trim())
        }
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // The main window is created on demand and destroyed when closed to the
    // tray, so an idle Reverse uses only a few MB of RAM.
    if let Some(cfg) = app.config().app.windows.iter().find(|w| w.label == "main") {
        if let Ok(builder) = WebviewWindowBuilder::from_config(app, cfg) {
            if let Ok(w) = builder.build() {
                let _ = w.set_focus();
            }
        }
    }
}

pub fn emit_status(app: &AppHandle) {
    let st = app.state::<AppState>();
    let status = commands::build_status(&st);
    let _ = app.emit("status", status);
    update_tray(app);
}

fn update_tray(app: &AppHandle) {
    let st = app.state::<AppState>();
    let on = st.recorder.lock().is_running();
    if let Some(t) = app.tray_by_id("main") {
        let _ = t.set_tooltip(Some(if on { "Reverse · recording" } else { "Reverse · paused" }));
    }
    if let Some(item) = app.try_state::<TrayItems>() {
        let _ = item.toggle.set_text(if on { "Pause recording" } else { "Resume recording" });
    }
}

struct TrayItems {
    toggle: MenuItem<tauri::Wry>,
}

/// (Re)start or stop the capture pipeline according to the settings.
pub fn apply_recorder(app: &AppHandle) {
    let st = app.state::<AppState>();
    let _guard = st.restart_lock.lock();
    let s = st.settings.read().clone();
    if !st.capture_wanted() {
        st.recorder.lock().stop();
        emit_status(app);
        return;
    }
    // Wait for the encoder probe (runs once at start-up, < 1 s).
    let deadline = Instant::now() + Duration::from_secs(15);
    let encoders = loop {
        if let Some(e) = st.encoders.read().clone() {
            break e;
        }
        if Instant::now() > deadline {
            break vec![];
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let enc = encoder::resolve(&s.encoder, &encoders);
    let root = st.buffer_root();
    let r = st.recorder.lock().start(&s, &enc, &root);
    if let Err(e) = r {
        let mut rec = st.recorder.lock();
        rec.status.state = "error".into();
        rec.status.error = Some(e);
    }
    emit_status(app);
}

pub fn apply_hotkeys(app: &AppHandle) {
    let st = app.state::<AppState>();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = Vec::new();
    if !st.hotkeys_suspended.load(Ordering::Relaxed) {
        let s = st.settings.read().clone();
        let binds: [(&str, String, fn(&AppHandle)); 3] = [
            ("clip", s.hotkey_clip.clone(), capture::clip_hotkey),
            ("screenshot", s.hotkey_screenshot.clone(), capture::shot_hotkey),
            ("record", s.hotkey_record.clone(), screenrec::toggle),
        ];
        for (name, key, f) in binds {
            if key.trim().is_empty() {
                continue;
            }
            let r = gs.on_shortcut(key.as_str(), move |app, _sc, ev| {
                if ev.state == ShortcutState::Pressed {
                    f(app);
                }
            });
            if r.is_err() {
                errors.push(name.to_string());
            }
        }
    }
    *st.hotkey_errors.lock() = errors;
}

pub fn apply_overlay(app: &AppHandle) {
    let s = app.state::<AppState>().settings.read().clone();
    if s.overlay_notifications || s.capture_target == "ask" {
        overlay::ensure(app);
    } else {
        overlay::destroy(app);
    }
}

pub fn apply_autostart(app: &AppHandle) {
    // Never register a development build to run at login.
    if cfg!(debug_assertions) {
        return;
    }
    let enabled = app.state::<AppState>().settings.read().autostart;
    let al = app.autolaunch();
    let cur = al.is_enabled().unwrap_or(false);
    if enabled && !cur {
        let _ = al.enable();
    } else if !enabled && cur {
        let _ = al.disable();
    }
}

/// Watches the capture process: restarts it after crashes (with back-off),
/// after the PC wakes from sleep, and when the display setup changes.
/// Keeps a background recording of the current game's own window, so "clip
/// the game" works even after alt-tabbing. Returns true when anything changed.
fn track_game(st: &AppState) -> bool {
    let want = st.settings.read().capture_target != "screen";
    // Look at the windows before taking the recorder lock: window queries
    // may need the UI thread, which may be waiting for that lock.
    let fg = win::foreground_window();
    let fg_game = win::looks_like_game(&fg);
    let mut changed = st.game_in_front.swap(fg_game, Ordering::Relaxed) != fg_game;
    let mut r = st.recorder.lock();
    if !want {
        if r.game_session().is_some() {
            r.stop_game();
            changed = true;
        }
        return changed;
    }
    if r.game_crashed() {
        r.stop_game();
        r.game_retry_at = Some(Instant::now() + Duration::from_secs(5));
        changed = true;
    }
    let candidate = if fg_game {
        Some(fg)
    } else {
        r.last_game.clone().filter(|g| win::window_alive(g.hwnd, g.pid))
    };
    match candidate {
        Some(g) if covers_recorded_screen(&r, &g) => {
            // Fullscreen on the recorded screen: the screen recording already
            // is the game. A second (window) capture would only double the
            // GPU work, which also makes Discord's stream stutter.
            if r.game_session().is_some() {
                r.stop_game();
                changed = true;
            }
            let name = g.display_name();
            if r.status.game.as_deref() != Some(name.as_str()) {
                r.status.game = Some(name);
                changed = true;
            }
            r.last_game = Some(g);
        }
        Some(g) => {
            let current = r.game_session().and_then(|s| s.window).map(|w| w.hwnd);
            let can_retry = r.game_retry_at.map(|t| Instant::now() >= t).unwrap_or(true);
            if current != Some(g.hwnd) && can_retry {
                if r.start_game(&g).is_err() {
                    r.game_retry_at = Some(Instant::now() + Duration::from_secs(5));
                }
                changed = true;
            }
        }
        None => {
            if r.game_session().is_some() || r.last_game.is_some() {
                r.stop_game();
                r.last_game = None;
                changed = true;
            }
        }
    }
    changed
}

/// The game fills the monitor that the screen recording captures.
fn covers_recorded_screen(r: &recorder::Recorder, g: &win::WindowInfo) -> bool {
    let Some(s) = r.session() else { return false };
    win::covers_monitor(g) && win::monitor_for_rect(&g.client).map(|m| m.handle) == Some(s.monitor.handle)
}

fn spawn_watchdog(app: AppHandle) {
    std::thread::Builder::new()
        .name("watchdog".into())
        .spawn(move || {
            let mut last_asleep = win::asleep_ms();
            let mut backoff_until = Instant::now();
            let mut monitors_sig = String::new();
            let mut resumes: std::collections::VecDeque<Instant> = Default::default();
            let mut tick = 0u32;
            loop {
                // Check often: a capture that died (a game switching in or out
                // of exclusive fullscreen) should be back within a moment.
                std::thread::sleep(Duration::from_millis(250));
                tick = tick.wrapping_add(1);
                let st = app.state::<AppState>();
                if st.quitting.load(Ordering::Relaxed) {
                    break;
                }
                // Woke from sleep: captures may be stale. (Not just a long gap
                // between ticks: a game going fullscreen can stall the PC for
                // many seconds, and starting over would throw the buffer away.)
                let asleep = win::asleep_ms();
                let slept = asleep > last_asleep + 2000;
                last_asleep = asleep;

                // Only react to displays being added/removed: resolution changes
                // (e.g. a game going fullscreen) are handled by the capture itself.
                // Everything but the crash check runs once a second.
                let slow = tick % 4 == 0;
                let mut display_changed = false;
                if slow {
                    let sig: String = win::monitors().iter().map(|m| m.id.clone()).collect::<Vec<_>>().join("|");
                    display_changed = !monitors_sig.is_empty() && sig != monitors_sig;
                    monitors_sig = sig;
                }

                let enabled = st.capture_wanted();
                if !enabled {
                    continue;
                }
                let (crashed, running, age, log) = {
                    let mut r = st.recorder.lock();
                    let crashed = r.has_crashed();
                    let age = r.session().map(|s| s.started.elapsed()).unwrap_or_default();
                    (crashed, r.is_running(), age, r.last_log())
                };
                if crashed {
                    // First pick it up where it stopped, keeping the buffer.
                    // Only a capture that keeps dying is restarted from scratch.
                    resumes.retain(|t| t.elapsed() < Duration::from_secs(30));
                    if resumes.len() < 8 {
                        resumes.push_back(Instant::now());
                        let ok = st.recorder.lock().resume().is_ok();
                        if ok {
                            continue;
                        }
                    }
                    let mut r = st.recorder.lock();
                    r.failures += 1;
                    let n = r.failures.min(5);
                    r.stop();
                    r.status.state = "error".into();
                    r.status.error = Some(if log.is_empty() { "The capture process stopped unexpectedly.".into() } else { log });
                    backoff_until = Instant::now() + Duration::from_secs(1 << n);
                    drop(r);
                    emit_status(&app);
                    continue;
                }
                if running && age > Duration::from_secs(60) {
                    st.recorder.lock().failures = 0;
                }
                if !slow {
                    continue;
                }
                if running && track_game(&st) {
                    emit_status(&app);
                }
                let stale = age > Duration::from_secs(20 * 3600);
                if slept || display_changed || stale || (!running && Instant::now() >= backoff_until) {
                    apply_recorder(&app);
                    if !st.recorder.lock().is_running() {
                        backoff_until = Instant::now() + Duration::from_secs(10);
                    }
                }
            }
        })
        .ok();
}

/// Saves a running screen recording before Reverse exits.
pub fn finish_recording(app: &AppHandle) {
    let rec = app.state::<AppState>().screen_rec.lock().take();
    if let Some(rec) = rec {
        overlay::hide_indicator(app);
        if let Ok(r) = rec.finish() {
            screenrec::add_to_library(&app.state::<AppState>(), &r);
        }
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Reverse", true, None::<&str>)?;
    let clip = MenuItem::with_id(app, "clip", "Save clip", true, None::<&str>)?;
    let shot = MenuItem::with_id(app, "shot", "Take screenshot", true, None::<&str>)?;
    let rec = MenuItem::with_id(app, "rec", "Start / stop screen recording", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Pause recording", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &sep, &clip, &shot, &rec, &toggle, &sep2, &quit])?;
    app.manage(TrayItems { toggle });
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().unwrap())
        .tooltip("Reverse")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show_main(app),
            "clip" => capture::clip_hotkey(app),
            "shot" => capture::shot_hotkey(app),
            "rec" => screenrec::toggle(app),
            "toggle" => {
                let st = app.state::<AppState>();
                {
                    let mut s = st.settings.write();
                    s.buffer_enabled = !s.buffer_enabled;
                    let _ = s.save(&st.settings_path);
                }
                let _ = app.emit("settings-changed", st.settings.read().clone());
                let app = app.clone();
                std::thread::spawn(move || apply_recorder(&app));
            }
            "quit" => {
                finish_recording(app);
                app.state::<AppState>().quitting.store(true, Ordering::Relaxed);
                app.state::<AppState>().recorder.lock().stop();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let minimized_arg = std::env::args().any(|a| a == "--minimized");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("wp", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || responder.respond(wallpaper::handle(&app, &req)));
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let cfg_dir = app.path().app_config_dir()?;
            let settings_path = cfg_dir.join("settings.json");
            let mut s = Settings::load(&settings_path);
            if s.library_dir.trim().is_empty() {
                let videos = app.path().video_dir().unwrap_or_else(|_| app.path().home_dir().unwrap_or_default());
                s.library_dir = videos.join("Reverse").to_string_lossy().to_string();
            }
            if s.language == "auto" {
                // resolved by the UI; keep "auto"
            }
            let _ = s.save(&settings_path);
            let lib_root = s.library_path();
            let _ = std::fs::create_dir_all(library::clips_dir(&lib_root));
            let _ = std::fs::create_dir_all(library::shots_dir(&lib_root));
            let _ = app.asset_protocol_scope().allow_directory(&lib_root, true);

            let default_buffer_dir = app.path().app_local_data_dir()?.join("buffer");
            let start_hidden = minimized_arg && s.start_minimized;
            let volumes = audio::Volumes::new(s.system_volume, s.mic_volume);

            app.manage(AppState {
                settings: RwLock::new(s.clone()),
                settings_path,
                recorder: Mutex::new(Recorder::new(volumes)),
                library: library::Library::new(lib_root),
                encoders: RwLock::new(None),
                pending: Mutex::new(None),
                pending_seq: AtomicU64::new(0),
                quitting: AtomicBool::new(false),
                hotkey_errors: Mutex::new(vec![]),
                hotkeys_suspended: AtomicBool::new(false),
                default_buffer_dir,
                restart_lock: Mutex::new(()),
                screen_rec: Mutex::new(None),
                recording: AtomicBool::new(false),
                game_in_front: AtomicBool::new(false),
            });

            {
                let h = handle.clone();
                app.state::<AppState>().library.start_worker(move |id, thumb| {
                    let _ = h.emit("thumb", serde_json::json!({ "id": id, "thumb": thumb }));
                });
            }

            build_tray(&handle)?;
            apply_hotkeys(&handle);
            apply_overlay(&handle);
            apply_autostart(&handle);

            // Probe encoders, then start the replay buffer – off the UI thread.
            let h = handle.clone();
            std::thread::spawn(move || {
                let list = encoder::probe();
                *h.state::<AppState>().encoders.write() = Some(list);
                apply_recorder(&h);
                spawn_watchdog(h.clone());
                achievements::spawn_watcher(h.clone());
            });

            if !start_hidden || !s.onboarded {
                show_main(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { .. } = event {
                    let app = window.app_handle();
                    let st = app.state::<AppState>();
                    if !st.settings.read().close_to_tray {
                        finish_recording(app);
                        st.quitting.store(true, Ordering::Relaxed);
                        st.recorder.lock().stop();
                        app.exit(0);
                    }
                    // Otherwise the window is destroyed and Reverse keeps running in the tray.
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::set_settings,
            commands::get_status,
            commands::list_monitors,
            commands::list_audio_devices,
            commands::list_encoders,
            commands::library_list,
            commands::library_rename,
            commands::library_favorite,
            commands::library_delete,
            commands::library_reveal,
            commands::library_copy,
            commands::open_library_folder,
            commands::get_filmstrip,
            commands::export_clip,
            commands::save_clip_now,
            commands::take_screenshot_now,
            commands::overlay_choose,
            commands::overlay_idle,
            commands::suspend_hotkeys,
            commands::prepare_update,
            commands::storage_info,
            commands::quit_app,
            commands::app_release,
            commands::app_download,
            commands::app_open,
            commands::app_reveal,
            commands::toggle_recording,
            wallpaper::wallpaper_env,
            wallpaper::wallpaper_inspect,
            wallpaper::wallpaper_open_workshop,
            minecraft::minecraft_available,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Reverse");

    app.run(|app, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            let st = app.state::<AppState>();
            if code.is_none() && !st.quitting.load(Ordering::Relaxed) {
                // Last window closed – keep running in the tray.
                api.prevent_exit();
            } else {
                st.recorder.lock().stop();
            }
        }
    });
}
