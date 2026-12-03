use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Every user-facing option. Missing keys in an older settings file fall back
/// to the defaults below, so new options never break existing installs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    // General
    pub language: String, // auto | hu | en
    pub autostart: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub check_updates: bool,
    pub onboarded: bool,

    // Appearance
    pub theme: String, // system | dark | light | aurora | ember | sakura
    pub accent: String, // empty = theme default
    pub animations: bool,
    pub hover_preview: bool,
    pub compact_cards: bool,

    // Recording (replay buffer)
    pub buffer_enabled: bool,
    pub clip_seconds: u32,
    pub monitor: String, // "primary" or a device name like \\.\DISPLAY2
    pub capture_target: String, // ask | game | screen
    pub ask_timeout_ms: u32,
    pub fps: u32,
    pub resolution: String, // native | 2160 | 1440 | 1080 | 900 | 720
    pub encoder: String,    // auto | h264_nvenc | ...
    pub rate_control: String, // cbr | vbr
    pub bitrate_mbps: u32,
    pub quality_preset: String, // performance | balanced | quality
    pub capture_cursor: bool,
    pub constant_fps: bool,

    // Audio
    pub record_system_audio: bool,
    pub system_device: String, // empty = default output
    pub system_volume: f32,
    pub record_mic: bool,
    pub mic_device: String, // empty = default input
    pub mic_volume: f32,
    pub separate_tracks: bool,
    pub audio_bitrate_kbps: u32,

    // Hotkeys
    pub hotkey_clip: String,
    pub hotkey_screenshot: String,
    pub hotkey_record: String,

    // Screen recorder
    pub record_indicator: bool,
    pub record_indicator_position: String, // top-left | top-right | bottom-left | bottom-right

    // Steam achievements
    pub achievement_clips: bool,
    pub achievement_seconds: u32,       // clip length
    pub achievement_after_seconds: u32, // keep recording this long after the unlock

    // Custom / animated themes
    pub custom_themes: Vec<CustomTheme>,
    pub background_volume: f32,
    pub background_muted: bool,
    pub background_dim: f32,
    pub background_fx: bool, // UI reacts to the wallpaper (light, click effects)

    // Screenshots
    pub screenshot_format: String, // png | jpg | webp
    pub screenshot_quality: u8,
    pub screenshot_clipboard: bool,
    pub clip_clipboard: bool, // copy each new clip (as a file) to the clipboard

    // Storage
    pub library_dir: String,
    pub buffer_dir: String,
    pub storage_limit_gb: u32, // 0 = unlimited

    // Notifications
    pub overlay_notifications: bool,
    pub overlay_position: String, // top-right | top-left | top-center | bottom-right | bottom-left
    pub sound_enabled: bool,
    pub sound_volume: f32,

    // Advanced
    pub high_priority: bool,
}

/// A user theme: an image, a video (optionally with sound) or a Wallpaper
/// Engine wallpaper as the app background, plus the UI palette on top of it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub kind: String,   // image | video | web | scene
    pub source: String, // file path, or a Wallpaper Engine project folder
    pub base: String,   // dark | light: the UI palette
    pub accent: String,
    pub workshop_id: String,
    pub file: String,    // entry file inside a Wallpaper Engine folder (web / video)
    pub preview: String, // preview image path, for the theme card
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            autostart: true,
            start_minimized: true,
            close_to_tray: true,
            check_updates: true,
            onboarded: false,

            theme: "system".into(),
            accent: String::new(),
            animations: true,
            hover_preview: true,
            compact_cards: false,

            buffer_enabled: true,
            clip_seconds: 30,
            monitor: "primary".into(),
            capture_target: "ask".into(),
            ask_timeout_ms: 3000,
            fps: 60,
            resolution: "native".into(),
            encoder: "auto".into(),
            rate_control: "cbr".into(),
            bitrate_mbps: 30,
            quality_preset: "balanced".into(),
            capture_cursor: false,
            constant_fps: true,

            record_system_audio: true,
            system_device: String::new(),
            system_volume: 1.0,
            record_mic: false,
            mic_device: String::new(),
            mic_volume: 1.0,
            separate_tracks: false,
            audio_bitrate_kbps: 192,

            hotkey_clip: "F8".into(),
            hotkey_screenshot: "F7".into(),
            hotkey_record: "F9".into(),

            record_indicator: true,
            record_indicator_position: "top-left".into(),

            achievement_clips: true,
            achievement_seconds: 20,
            achievement_after_seconds: 3,

            custom_themes: Vec::new(),
            background_volume: 0.4,
            background_muted: true,
            background_dim: 0.35,
            background_fx: true,

            screenshot_format: "png".into(),
            screenshot_quality: 92,
            screenshot_clipboard: true,
            clip_clipboard: false,

            library_dir: String::new(),
            buffer_dir: String::new(),
            storage_limit_gb: 0,

            overlay_notifications: true,
            overlay_position: "top-right".into(),
            sound_enabled: true,
            sound_volume: 0.6,

            high_priority: true,
        }
    }
}

impl Settings {
    /// Loads the settings, keeping every value that is still valid. A value
    /// of the wrong type (e.g. after an option changed shape in an update) only
    /// resets that one option, never the whole file.
    pub fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).or_else(|_| std::fs::read_to_string(path.with_extension("json.bak")));
        let mut s = match text.ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
            Some(serde_json::Value::Object(file)) => {
                let mut merged = serde_json::to_value(Settings::default()).unwrap_or_default();
                for (k, v) in file {
                    if let Some(obj) = merged.as_object_mut() {
                        let old = obj.insert(k.clone(), v);
                        if serde_json::from_value::<Settings>(serde_json::Value::Object(obj.clone())).is_err() {
                            match old {
                                Some(o) => obj.insert(k, o),
                                None => obj.remove(&k),
                            };
                        }
                    }
                }
                serde_json::from_value(merged).unwrap_or_default()
            }
            _ => Settings::default(),
        };
        s.sanitize();
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Write to a temp file and rename so a crash never leaves a half-written file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap_or_default())?;
        // Keep the previous version as a backup.
        if path.exists() {
            let _ = std::fs::copy(path, path.with_extension("json.bak"));
        }
        std::fs::rename(tmp, path)
    }

    pub fn sanitize(&mut self) {
        self.clip_seconds = self.clip_seconds.clamp(5, 1800);
        self.fps = self.fps.clamp(15, 240);
        self.bitrate_mbps = self.bitrate_mbps.clamp(2, 200);
        self.audio_bitrate_kbps = self.audio_bitrate_kbps.clamp(64, 320);
        self.ask_timeout_ms = self.ask_timeout_ms.clamp(1000, 10000);
        self.screenshot_quality = self.screenshot_quality.clamp(10, 100);
        self.system_volume = self.system_volume.clamp(0.0, 2.0);
        self.mic_volume = self.mic_volume.clamp(0.0, 3.0);
        self.sound_volume = self.sound_volume.clamp(0.0, 1.0);
        self.achievement_seconds = self.achievement_seconds.clamp(5, 300);
        self.achievement_after_seconds = self.achievement_after_seconds.clamp(0, 15);
        self.background_volume = self.background_volume.clamp(0.0, 1.0);
        self.background_dim = self.background_dim.clamp(0.0, 0.9);
        for t in &mut self.custom_themes {
            // Long names would stretch the theme cards (the UI caps input at 40 too).
            if t.name.chars().count() > 40 {
                t.name = t.name.chars().take(40).collect::<String>().trim_end().to_string();
            }
        }
    }

    pub fn library_path(&self) -> PathBuf {
        PathBuf::from(&self.library_dir)
    }

    /// Fields that require the capture pipeline to restart when they change.
    pub fn recorder_key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.buffer_enabled,
            self.clip_seconds,
            self.monitor,
            self.fps,
            self.resolution,
            self.encoder,
            self.rate_control,
            self.bitrate_mbps,
            self.quality_preset,
            self.capture_cursor,
            self.constant_fps,
            self.record_system_audio,
            self.system_device,
            self.record_mic,
            self.mic_device,
            self.separate_tracks,
            self.audio_bitrate_kbps,
            self.buffer_dir,
            self.high_priority,
            0
        )
    }
}
