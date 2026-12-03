//! Automatic clips of Steam achievements.
//!
//! Steam keeps a per-game cache of your stats in
//! `Steam/appcache/stats/UserGameStats_<account>_<appid>.bin` and rewrites it
//! within a second of an achievement unlocking. We watch those files (a cheap
//! metadata check every second, no Steam API, nothing injected into games),
//! diff the unlock times and save a clip that ends a few seconds after the
//! unlock.

use crate::library::{self, Meta};
use crate::recorder::{self, now_us};
use crate::sound::{self, Cue};
use crate::{capture, AppState};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

/// Binary KeyValues (the format of Steam's appcache files).
#[derive(Debug)]
enum Kv {
    Map(Vec<(String, Kv)>),
    Str(String),
    Int(i64),
    Float,
}

impl Kv {
    fn get(&self, key: &str) -> Option<&Kv> {
        match self {
            Kv::Map(v) => v.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    fn entries(&self) -> &[(String, Kv)] {
        match self {
            Kv::Map(v) => v,
            _ => &[],
        }
    }
    fn str(&self) -> Option<&str> {
        match self {
            Kv::Str(s) => Some(s),
            _ => None,
        }
    }
    fn int(&self) -> Option<i64> {
        match self {
            Kv::Int(i) => Some(*i),
            _ => None,
        }
    }
}

fn parse_map(b: &[u8], i: &mut usize, depth: u32) -> Option<Kv> {
    if depth > 32 {
        return None;
    }
    let mut out = Vec::new();
    let cstr = |b: &[u8], i: &mut usize| -> Option<String> {
        let end = b[*i..].iter().position(|&c| c == 0)? + *i;
        let s = String::from_utf8_lossy(&b[*i..end]).into_owned();
        *i = end + 1;
        Some(s)
    };
    while *i < b.len() {
        let t = b[*i];
        *i += 1;
        if t == 8 || t == 11 {
            return Some(Kv::Map(out));
        }
        let key = cstr(b, i)?;
        let v = match t {
            0 => parse_map(b, i, depth + 1)?,
            1 => Kv::Str(cstr(b, i)?),
            2 | 4 | 6 => {
                let v = i32::from_le_bytes(b.get(*i..*i + 4)?.try_into().ok()?);
                *i += 4;
                Kv::Int(v as i64)
            }
            3 => {
                *i += 4;
                Kv::Float
            }
            7 | 10 => {
                let v = i64::from_le_bytes(b.get(*i..*i + 8)?.try_into().ok()?);
                *i += 8;
                Kv::Int(v)
            }
            _ => return None,
        };
        out.push((key, v));
    }
    Some(Kv::Map(out))
}

fn parse(b: &[u8]) -> Option<Kv> {
    let mut i = 0;
    parse_map(b, &mut i, 0)
}

/// Steam's install folder, from the registry (falls back to the default path).
pub fn steam_dir() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
        .creation_flags(0x0800_0000)
        .output()
        .ok();
    let from_reg = out.and_then(|o| {
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        text.lines().find(|l| l.contains("SteamPath")).and_then(|l| l.split("REG_SZ").nth(1)).map(|p| PathBuf::from(p.trim()))
    });
    [from_reg, Some(PathBuf::from(r"C:\Program Files (x86)\Steam"))].into_iter().flatten().find(|p| p.join("appcache").is_dir())
}

/// (stat id, bit) -> unlock time (unix seconds)
fn unlocked(path: &Path) -> Option<HashMap<(String, String), i64>> {
    let root = parse(&std::fs::read(path).ok()?)?;
    let cache = root.get("cache")?;
    let mut out = HashMap::new();
    for (stat, v) in cache.entries() {
        if let Some(times) = v.get("AchievementTimes") {
            for (bit, t) in times.entries() {
                if let Some(t) = t.int() {
                    out.insert((stat.clone(), bit.clone()), t);
                }
            }
        }
    }
    Some(out)
}

/// Game and achievement display names from the stats schema.
fn names(stats_dir: &Path, appid: &str, stat: &str, bit: &str, lang: &str) -> (Option<String>, Option<String>) {
    let Some(root) = std::fs::read(stats_dir.join(format!("UserGameStatsSchema_{appid}.bin"))).ok().and_then(|b| parse(&b)) else {
        return (None, None);
    };
    let Some(app) = root.get(appid) else { return (None, None) };
    let game = app.get("gamename").and_then(|g| g.str()).map(String::from);
    let name = app
        .get("stats")
        .and_then(|s| s.get(stat))
        .and_then(|s| s.get("bits"))
        .and_then(|b| b.get(bit))
        .and_then(|b| b.get("display"))
        .and_then(|d| d.get("name"))
        .and_then(|n| {
            let pick = if lang == "hu" { n.get("hungarian").or_else(|| n.get("english")) } else { n.get("english") };
            pick.or_else(|| n.entries().first().map(|(_, v)| v)).and_then(|v| v.str()).map(String::from)
        });
    (game, name)
}

fn file_appid(name: &str) -> Option<String> {
    let rest = name.strip_prefix("UserGameStats_")?.strip_suffix(".bin")?;
    let (_account, appid) = rest.rsplit_once('_')?;
    Some(appid.to_string())
}

/// "hu" or "en", following the app language setting (or Windows' locale).
fn ui_lang(st: &AppState) -> String {
    let l = st.settings.read().language.clone();
    if l != "auto" {
        return l;
    }
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKCU\Control Panel\International", "/v", "LocaleName"])
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase())
        .unwrap_or_default();
    if out.contains("hu-") { "hu".into() } else { "en".into() }
}

pub fn spawn_watcher(app: AppHandle) {
    std::thread::Builder::new()
        .name("achievements".into())
        .spawn(move || {
            let Some(steam) = steam_dir() else { return };
            let stats = steam.join("appcache").join("stats");
            let mut mtimes: HashMap<PathBuf, SystemTime> = HashMap::new();
            let mut known: HashMap<PathBuf, HashSet<(String, String)>> = HashMap::new();
            let mut first = true;
            loop {
                std::thread::sleep(Duration::from_millis(if first { 0 } else { 1000 }));
                let st = app.state::<AppState>();
                if st.quitting.load(Ordering::Relaxed) {
                    break;
                }
                let enabled = st.settings.read().achievement_clips;
                let Ok(rd) = std::fs::read_dir(&stats) else { continue };
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let Some(appid) = file_appid(&name) else { continue };
                    let Ok(m) = e.metadata().and_then(|m| m.modified()) else { continue };
                    let path = e.path();
                    if mtimes.get(&path) == Some(&m) {
                        continue;
                    }
                    mtimes.insert(path.clone(), m);
                    let Some(now) = unlocked(&path) else { continue };
                    let before = known.insert(path.clone(), now.keys().cloned().collect());
                    if first || !enabled {
                        continue;
                    }
                    let before = before.unwrap_or_default();
                    let wall = now_us() / 1_000_000;
                    for ((stat, bit), t) in now {
                        // Only fresh unlocks (not a cache refresh of old ones).
                        if before.contains(&(stat.clone(), bit.clone())) || (wall - t).abs() > 120 {
                            continue;
                        }
                        let lang = ui_lang(&st);
                        let (game, ach) = names(&stats, &appid, &stat, &bit, &lang);
                        let unlock_us = if (wall - t).abs() <= 10 { t * 1_000_000 + 500_000 } else { now_us() };
                        let app2 = app.clone();
                        std::thread::spawn(move || clip_achievement(&app2, unlock_us, game, ach));
                    }
                }
                first = false;
            }
        })
        .ok();
}

fn clip_achievement(app: &AppHandle, unlock_us: i64, game: Option<String>, achievement: Option<String>) {
    let st = app.state::<AppState>();
    let s = st.settings.read().clone();
    // Keep recording a little after the unlock (the popup, the celebration…).
    let end_us = unlock_us + s.achievement_after_seconds as i64 * 1_000_000;
    let wait = end_us - now_us();
    if wait > 0 {
        std::thread::sleep(Duration::from_micros(wait as u64));
    }
    let (session, game_session) = {
        let r = st.recorder.lock();
        (r.session(), r.game_session())
    };
    let Some(session) = session else { return };
    let mon = session.monitor.rect;
    let game_name = game.or_else(|| game_session.as_ref().and_then(|g| g.window.as_ref()).map(|w| w.display_name())).unwrap_or_else(|| "Steam".into());
    let dir = library::clips_dir(&st.library.root());
    let _ = std::fs::create_dir_all(&dir);
    let label = achievement.clone().unwrap_or_else(|| "Achievement".into());
    let stem = library::sanitize_file_name(&format!("{game_name} – {label} {}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
    let out = library::unique_path(&dir, &stem, "mp4");
    // Prefer the game's own window recording; fall back to the screen.
    let mut saved = None;
    if let Some(g) = &game_session {
        if let Ok(d) = recorder::save_clip(g, end_us, s.achievement_seconds, None, &out) {
            saved = Some((d, g.out_w, g.out_h));
        }
    }
    if saved.is_none() {
        match recorder::save_clip(&session, end_us, s.achievement_seconds, None, &out) {
            Ok(d) => saved = Some((d, session.out_w, session.out_h)),
            Err(e) => {
                eprintln!("achievement clip: {e}");
                return;
            }
        }
    }
    let (duration, w, h) = saved.unwrap();
    let Some(item) = st.library.add(
        &out,
        Meta { title: stem, game: game_name, favorite: false, created: chrono::Local::now().timestamp_millis(), duration, width: w, height: h },
    ) else {
        return;
    };
    let removed = st.library.enforce_limit(s.storage_limit_gb);
    if s.sound_enabled {
        sound::play(Cue::Clip, s.sound_volume);
    }
    capture::notify(
        app,
        mon,
        json!({ "type": "toast", "variant": "clip", "title": "achievementClip", "achievement": achievement, "seconds": duration.round(), "thumb": item.thumb, "id": item.id }),
        None,
    );
    let _ = app.emit("library-changed", json!({ "added": item, "removed": removed }));
}
