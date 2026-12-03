//! Minecraft look for the Minecraft theme, taken from the user's own
//! Minecraft install (nothing of Minecraft is bundled with Reverse):
//! GUI sprites and the font from the newest client jar, and UI sounds from
//! the launcher's asset store.

use parking_lot::Mutex;
use std::io::Read;
use std::path::PathBuf;
use std::sync::OnceLock;

fn mc_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDATA")?).join(".minecraft");
    dir.is_dir().then_some(dir)
}

/// The newest vanilla client jar that has the modern GUI sprites.
fn client_jar() -> Option<PathBuf> {
    static JAR: OnceLock<Option<PathBuf>> = OnceLock::new();
    JAR.get_or_init(|| {
        let versions = mc_dir()?.join("versions");
        let mut jars: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(versions)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let jar = e.path().join(format!("{name}.jar"));
                let m = std::fs::metadata(&jar).ok()?;
                // Mod-loader jars are tiny stubs without assets.
                (m.len() > 5_000_000).then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), jar))
            })
            .collect();
        jars.sort_by(|a, b| b.0.cmp(&a.0));
        jars.into_iter().map(|(_, j)| j).find(|j| {
            std::fs::File::open(j)
                .ok()
                .and_then(|f| zip::ZipArchive::new(f).ok())
                .map(|mut z| z.by_name("assets/minecraft/textures/gui/sprites/widget/button.png").is_ok())
                .unwrap_or(false)
        })
    })
    .clone()
}

static ARCHIVE: Mutex<Option<zip::ZipArchive<std::fs::File>>> = Mutex::new(None);

/// A file from the client jar, e.g. "assets/minecraft/textures/font/ascii.png".
pub fn jar_file(path: &str) -> Option<Vec<u8>> {
    if !path.starts_with("assets/minecraft/") || path.contains("..") {
        return None;
    }
    let mut guard = ARCHIVE.lock();
    if guard.is_none() {
        let f = std::fs::File::open(client_jar()?).ok()?;
        *guard = zip::ZipArchive::new(f).ok();
    }
    let z = guard.as_mut()?;
    let mut entry = z.by_name(path).ok()?;
    let mut out = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut out).ok()?;
    Some(out)
}

/// A sound by its resource name, e.g. "minecraft/sounds/random/click.ogg".
pub fn sound(name: &str) -> Option<Vec<u8>> {
    let assets = mc_dir()?.join("assets");
    let mut indexes: Vec<_> = std::fs::read_dir(assets.join("indexes")).ok()?.flatten().collect();
    indexes.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    for idx in indexes {
        let Ok(text) = std::fs::read_to_string(idx.path()) else { continue };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        if let Some(hash) = json.get("objects").and_then(|o| o.get(name)).and_then(|o| o.get("hash")).and_then(|h| h.as_str()) {
            if hash.len() > 2 {
                if let Ok(b) = std::fs::read(assets.join("objects").join(&hash[..2]).join(hash)) {
                    return Some(b);
                }
            }
        }
    }
    None
}

#[tauri::command]
pub fn minecraft_available() -> bool {
    client_jar().is_some()
}
