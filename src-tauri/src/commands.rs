//! Commands invoked from the UI.

use crate::export::{self, ExportOptions};
use crate::library::{self, MediaItem, Meta};
use crate::recorder::RecorderStatus;
use crate::settings::Settings;
use crate::{audio, capture, encoder, overlay, win, AppState};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    #[serde(flatten)]
    pub recorder: RecorderStatus,
    pub enabled: bool,
    pub hotkey_errors: Vec<String>,
    /// Start of the running screen recording (ms since the Unix epoch).
    pub recording_since: Option<i64>,
    /// A finished screen recording is being written to disk.
    pub recording_saving: bool,
    /// A game is in the foreground right now.
    pub game_in_front: bool,
}

pub fn build_status(st: &AppState) -> Status {
    // One lock at a time: guards created inside a struct literal live until
    // the end of the statement, so locking screen_rec twice here would deadlock.
    let recorder = st.recorder.lock().status.clone();
    let recording_since = st.screen_rec.lock().as_ref().map(|r| r.started_ms);
    let recording_saving = st.recording.load(Ordering::SeqCst) && recording_since.is_none();
    Status {
        recorder,
        enabled: st.settings.read().buffer_enabled,
        hotkey_errors: st.hotkey_errors.lock().clone(),
        recording_since,
        recording_saving,
        game_in_front: st.game_in_front.load(Ordering::Relaxed),
    }
}

#[tauri::command]
pub fn get_settings(st: State<AppState>) -> Settings {
    st.settings.read().clone()
}

#[tauri::command]
pub fn set_settings(app: AppHandle, st: State<AppState>, mut settings: Settings) -> Result<Settings, String> {
    settings.sanitize();
    let old = st.settings.read().clone();
    if settings == old {
        return Ok(settings);
    }
    if settings.library_dir.trim().is_empty() {
        settings.library_dir = old.library_dir.clone();
    }
    settings.save(&st.settings_path).map_err(|e| e.to_string())?;
    *st.settings.write() = settings.clone();

    if settings.library_dir != old.library_dir {
        let root = settings.library_path();
        let _ = std::fs::create_dir_all(library::clips_dir(&root));
        let _ = std::fs::create_dir_all(library::shots_dir(&root));
        let _ = app.asset_protocol_scope().allow_directory(&root, true);
        st.library.set_root(root);
        let _ = app.emit("library-changed", serde_json::json!({ "reload": true }));
    }
    if settings.system_volume != old.system_volume || settings.mic_volume != old.mic_volume {
        st.recorder.lock().volumes.set(settings.system_volume, settings.mic_volume);
    }
    if settings.hotkey_clip != old.hotkey_clip || settings.hotkey_screenshot != old.hotkey_screenshot || settings.hotkey_record != old.hotkey_record {
        crate::apply_hotkeys(&app);
    }
    if settings.autostart != old.autostart {
        crate::apply_autostart(&app);
    }
    if settings.overlay_notifications != old.overlay_notifications || settings.capture_target != old.capture_target {
        // Creating a webview inside a synchronous command can deadlock on Windows.
        let app2 = app.clone();
        std::thread::spawn(move || crate::apply_overlay(&app2));
    }
    if settings.recorder_key() != old.recorder_key() {
        let app2 = app.clone();
        std::thread::spawn(move || crate::apply_recorder(&app2));
    }
    let _ = app.emit("settings-changed", settings.clone());
    crate::emit_status(&app);
    Ok(settings)
}

#[tauri::command]
pub fn get_status(st: State<AppState>) -> Status {
    build_status(&st)
}

#[tauri::command]
pub fn list_monitors() -> Vec<win::MonitorInfo> {
    win::monitors()
}

#[derive(Serialize)]
pub struct AudioDevices {
    outputs: Vec<audio::AudioDevice>,
    inputs: Vec<audio::AudioDevice>,
}

#[tauri::command]
pub async fn list_audio_devices() -> AudioDevices {
    tauri::async_runtime::spawn_blocking(|| AudioDevices { outputs: audio::list_devices(false), inputs: audio::list_devices(true) })
        .await
        .unwrap_or(AudioDevices { outputs: vec![], inputs: vec![] })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Encoders {
    list: Vec<encoder::EncoderInfo>,
    active: String,
}

#[tauri::command]
pub fn list_encoders(st: State<AppState>) -> Encoders {
    let list = st.encoders.read().clone().unwrap_or_default();
    let active = encoder::resolve(&st.settings.read().encoder, &list);
    Encoders { list, active }
}

#[tauri::command]
pub async fn library_list(app: AppHandle) -> Vec<MediaItem> {
    tauri::async_runtime::spawn_blocking(move || app.state::<AppState>().library.scan()).await.unwrap_or_default()
}

#[tauri::command]
pub fn library_rename(st: State<AppState>, id: String, title: String) -> Result<MediaItem, String> {
    st.library.rename(&id, &title)
}

#[tauri::command]
pub fn library_favorite(st: State<AppState>, id: String, favorite: bool) -> Option<MediaItem> {
    st.library.update_meta(&id, |m| m.favorite = favorite)
}

#[tauri::command]
pub fn library_delete(st: State<AppState>, ids: Vec<String>) -> Result<(), String> {
    st.library.delete(&ids, false)
}

#[tauri::command]
pub fn library_reveal(st: State<AppState>, id: String) {
    win::reveal_in_explorer(&st.library.root().join(&id));
}

#[tauri::command]
pub fn library_copy(st: State<AppState>, ids: Vec<String>) -> Result<(), String> {
    let root = st.library.root();
    let paths: Vec<PathBuf> = ids.iter().map(|i| root.join(i)).collect();
    capture::copy_files(&paths)
}

#[tauri::command]
pub fn open_library_folder(st: State<AppState>, kind: String) {
    let root = st.library.root();
    let p = match kind.as_str() {
        "clips" => library::clips_dir(&root),
        "screenshots" => library::shots_dir(&root),
        _ => root,
    };
    let _ = std::fs::create_dir_all(&p);
    let _ = std::process::Command::new("explorer").arg(p).spawn();
}

#[tauri::command]
pub async fn get_filmstrip(app: AppHandle, id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let item = st.library.get(&id).ok_or("not found")?;
        let dst = st.library.strip_path(&id);
        if !dst.exists() {
            export::filmstrip(&PathBuf::from(&item.path), &dst, item.duration.max(0.5), 16)?;
        }
        Ok(dst.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_clip(app: AppHandle, id: String, options: ExportOptions) -> Result<MediaItem, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let item = st.library.get(&id).ok_or("Clip not found")?;
        let src = PathBuf::from(&item.path);
        let s = st.settings.read().clone();
        let enc_list = st.encoders.read().clone().unwrap_or_default();
        // Prefer H.264 for exports: it previews everywhere (Discord, phones…).
        let enc = encoder::resolve("auto", &enc_list);
        let dir = src.parent().ok_or("bad path")?.to_path_buf();
        let title = options.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| format!("{} (edit)", item.title));
        let dst = if options.replace {
            dir.join(format!(".reverse-export-{}.mp4", std::process::id()))
        } else {
            library::unique_path(&dir, &library::sanitize_file_name(&title), "mp4")
        };
        let app2 = app.clone();
        let id2 = id.clone();
        export::export(&src, &dst, &options, &enc, s.bitrate_mbps * 1000, move |p| {
            let _ = app2.emit("export-progress", serde_json::json!({ "id": id2, "progress": p }));
        })?;
        let (duration, w, h) = library::probe_video(&dst);
        let meta = Meta {
            title: if options.replace { item.title.clone() } else { title },
            game: item.game.clone(),
            favorite: if options.replace { item.favorite } else { false },
            created: if options.replace { item.created } else { chrono::Local::now().timestamp_millis() },
            duration,
            width: w,
            height: h,
        };
        let new_item = if options.replace {
            let final_path = src.with_extension("mp4");
            st.library.delete(&[id.clone()], false)?;
            std::fs::rename(&dst, &final_path).map_err(|e| e.to_string())?;
            st.library.add(&final_path, meta)
        } else {
            st.library.add(&dst, meta)
        }
        .ok_or("Library error")?;
        let _ = app.emit("library-changed", serde_json::json!({ "added": new_item, "removed": 0 }));
        Ok(new_item)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn save_clip_now(app: AppHandle) {
    capture::clip_hotkey(&app);
}

#[tauri::command]
pub fn take_screenshot_now(app: AppHandle) {
    capture::shot_hotkey(&app);
}

#[tauri::command]
pub fn overlay_choose(app: AppHandle, id: u64, choice: String) {
    capture::choose(&app, id, &choice);
}

#[tauri::command]
pub fn overlay_idle(app: AppHandle) {
    overlay::hide(&app);
}

#[tauri::command]
pub fn suspend_hotkeys(app: AppHandle, st: State<AppState>, suspended: bool) {
    st.hotkeys_suspended.store(suspended, Ordering::Relaxed);
    crate::apply_hotkeys(&app);
}

/// Stop ffmpeg before the installer replaces files.
#[tauri::command]
pub fn prepare_update(st: State<AppState>) {
    st.quitting.store(true, Ordering::Relaxed);
    st.recorder.lock().stop();
}

#[tauri::command]
pub fn quit_app(app: AppHandle, st: State<AppState>) {
    crate::finish_recording(&app);
    st.quitting.store(true, Ordering::Relaxed);
    st.recorder.lock().stop();
    app.exit(0);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    library_bytes: u64,
    clips: usize,
    screenshots: usize,
    buffer_estimate_bytes: u64,
    free_bytes: u64,
    buffer_free_bytes: u64,
    library_dir: String,
    buffer_dir: String,
}

fn free_space(p: &std::path::Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    let mut probe = p.to_path_buf();
    while !probe.exists() {
        if !probe.pop() {
            return 0;
        }
    }
    let w: Vec<u16> = probe.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    unsafe {
        let _ = windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(windows::core::PCWSTR(w.as_ptr()), Some(&mut free), None, None);
    }
    free
}

#[tauri::command]
pub fn storage_info(st: State<AppState>) -> StorageInfo {
    let items = st.library.items();
    let s = st.settings.read().clone();
    let root = st.library.root();
    let buf = st.buffer_root();
    let wrap = s.clip_seconds + (s.clip_seconds / 4).max(30);
    let kbps = s.bitrate_mbps as u64 * 1000 + if s.record_system_audio || s.record_mic { s.audio_bitrate_kbps as u64 } else { 0 };
    StorageInfo {
        library_bytes: items.iter().map(|i| i.size).sum(),
        clips: items.iter().filter(|i| i.kind == "clip").count(),
        screenshots: items.iter().filter(|i| i.kind == "screenshot").count(),
        buffer_estimate_bytes: kbps * 1000 / 8 * wrap as u64,
        free_bytes: free_space(&root),
        buffer_free_bytes: free_space(&buf),
        library_dir: root.to_string_lossy().to_string(),
        buffer_dir: buf.to_string_lossy().to_string(),
    }
}

#[tauri::command]
pub fn toggle_recording(app: AppHandle) {
    std::thread::spawn(move || crate::screenrec::toggle(&app));
}

// Other apps (Settings → About).

#[tauri::command]
pub async fn app_release(repo: String) -> Result<crate::apps::Release, String> {
    crate::apps::latest(&repo).await
}

#[tauri::command]
pub async fn app_download(app: AppHandle, repo: String) -> Result<String, String> {
    crate::apps::download(&app, &repo).await.map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn app_open(app: AppHandle, path: String) -> Result<(), String> {
    crate::apps::open(&app, std::path::Path::new(&path))
}

#[tauri::command]
pub fn app_reveal(path: String) {
    win::reveal_in_explorer(std::path::Path::new(&path));
}
