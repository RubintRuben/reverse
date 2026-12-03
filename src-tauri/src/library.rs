//! The media library: clips and screenshots on disk plus a small JSON index
//! (title, game, favourite…) stored next to them in `.reverse/`.

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{channel, Sender};
use std::time::UNIX_EPOCH;

pub const VIDEO_EXT: &[&str] = &["mp4", "mkv", "mov", "webm"];
pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Meta {
    pub title: String,
    pub game: String,
    pub favorite: bool,
    pub created: i64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub kind: String, // clip | screenshot
    pub path: String,
    pub title: String,
    pub game: String,
    pub created: i64,
    pub size: u64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub favorite: bool,
    pub thumb: Option<String>,
}

struct Inner {
    root: PathBuf,
    index: HashMap<String, Meta>,
    items: Vec<MediaItem>,
}

pub struct Library {
    inner: Mutex<Inner>,
    thumb_tx: Mutex<Option<Sender<(String, PathBuf, PathBuf, bool)>>>,
}

pub fn clips_dir(root: &Path) -> PathBuf {
    root.join("Clips")
}
pub fn shots_dir(root: &Path) -> PathBuf {
    root.join("Screenshots")
}
fn meta_dir(root: &Path) -> PathBuf {
    root.join(".reverse")
}
pub fn thumbs_dir(root: &Path) -> PathBuf {
    meta_dir(root).join("thumbs")
}

fn hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn sanitize_file_name(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { ' ' } else { c })
        .collect();
    let t = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(80).collect();
    let t = t.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    if t.is_empty() {
        "Clip".into()
    } else {
        t
    }
}

pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut i = 2;
    while p.exists() {
        p = dir.join(format!("{stem} ({i}).{ext}"));
        i += 1;
    }
    p
}

/// Read duration and size of a video with a single quick ffmpeg call.
pub fn probe_video(path: &Path) -> (f64, u32, u32) {
    let out = crate::win::ffmpeg().arg("-i").arg(path).stdout(Stdio::null()).stderr(Stdio::piped()).output();
    let Ok(out) = out else { return (0.0, 0, 0) };
    let text = String::from_utf8_lossy(&out.stderr);
    let mut dur = 0.0;
    let (mut w, mut h) = (0, 0);
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Duration: ") {
            let t = rest.split(',').next().unwrap_or("");
            let p: Vec<f64> = t.split(':').filter_map(|x| x.trim().parse().ok()).collect();
            if p.len() == 3 {
                dur = p[0] * 3600.0 + p[1] * 60.0 + p[2];
            }
        }
        if w == 0 && l.contains("Video:") {
            for tok in l.split(|c: char| c == ',' || c == ' ') {
                if let Some((a, b)) = tok.split_once('x') {
                    if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) {
                        if a >= 16 && b >= 16 {
                            w = a;
                            h = b;
                            break;
                        }
                    }
                }
            }
        }
    }
    (dur, w, h)
}

fn make_thumb(src: &Path, dst: &Path, video: bool, duration_hint: f64) -> bool {
    if let Some(d) = dst.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if video {
        let at = if duration_hint > 2.0 { (duration_hint * 0.35).min(8.0) } else { 0.0 };
        crate::win::ffmpeg()
            .args(["-loglevel", "error", "-ss", &format!("{at:.2}"), "-i"])
            .arg(src)
            .args(["-frames:v", "1", "-vf", "scale=480:-2:flags=bilinear", "-q:v", "4"])
            .arg(dst)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        match image::open(src) {
            Ok(img) => {
                let t = img.thumbnail(480, 480).to_rgb8();
                t.save_with_format(dst, image::ImageFormat::Jpeg).is_ok()
            }
            Err(_) => false,
        }
    }
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self {
            inner: Mutex::new(Inner { root, index: HashMap::new(), items: vec![] }),
            thumb_tx: Mutex::new(None),
        }
    }

    /// Start the background thumbnail worker; `on_ready(id, thumb)` is called per item.
    pub fn start_worker(&self, on_ready: impl Fn(String, String) + Send + 'static) {
        let (tx, rx) = channel::<(String, PathBuf, PathBuf, bool)>();
        *self.thumb_tx.lock() = Some(tx);
        std::thread::Builder::new()
            .name("thumbs".into())
            .spawn(move || {
                for (id, src, dst, video) in rx {
                    if dst.exists() || make_thumb(&src, &dst, video, 0.0) {
                        on_ready(id, dst.to_string_lossy().to_string());
                    }
                }
            })
            .ok();
    }

    pub fn root(&self) -> PathBuf {
        self.inner.lock().root.clone()
    }

    pub fn set_root(&self, root: PathBuf) {
        let mut g = self.inner.lock();
        if g.root != root {
            g.root = root;
            g.index.clear();
            g.items.clear();
        }
    }

    fn load_index(root: &Path) -> HashMap<String, Meta> {
        std::fs::read_to_string(meta_dir(root).join("index.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save_index(g: &Inner) {
        let dir = meta_dir(&g.root);
        if std::fs::create_dir_all(&dir).is_ok() {
            hide(&dir);
            let tmp = dir.join("index.json.tmp");
            if std::fs::write(&tmp, serde_json::to_vec(&g.index).unwrap_or_default()).is_ok() {
                let _ = std::fs::rename(tmp, dir.join("index.json"));
            }
        }
    }

    fn build_item(root: &Path, rel: &str, meta: &Meta, size: u64) -> MediaItem {
        let path = root.join(rel);
        let video = rel.starts_with("Clips");
        let thumb = thumbs_dir(root).join(format!("{}.jpg", hash(rel)));
        MediaItem {
            id: rel.to_string(),
            kind: if video { "clip" } else { "screenshot" }.into(),
            path: path.to_string_lossy().to_string(),
            title: meta.title.clone(),
            game: meta.game.clone(),
            created: meta.created,
            size,
            duration: meta.duration,
            width: meta.width,
            height: meta.height,
            favorite: meta.favorite,
            thumb: thumb.exists().then(|| thumb.to_string_lossy().to_string()),
        }
    }

    /// Rescan the folders. Fast: only stats files; probing / thumbnails of
    /// unknown files happen lazily in the background.
    pub fn scan(&self) -> Vec<MediaItem> {
        let mut g = self.inner.lock();
        let root = g.root.clone();
        let mut index = Self::load_index(&root);
        let mut items = Vec::new();
        let mut changed = false;
        let mut need_thumbs = Vec::new();
        for (sub, exts) in [("Clips", VIDEO_EXT), ("Screenshots", IMAGE_EXT)] {
            let Ok(rd) = std::fs::read_dir(root.join(sub)) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                if !exts.contains(&ext.as_str()) {
                    continue;
                }
                let Ok(md) = e.metadata() else { continue };
                if !md.is_file() {
                    continue;
                }
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                let rel = format!("{sub}/{name}");
                let meta = index.entry(rel.clone()).or_insert_with(|| {
                    changed = true;
                    let created = md
                        .created()
                        .or_else(|_| md.modified())
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0);
                    let mut m = Meta {
                        title: p.file_stem().unwrap().to_string_lossy().to_string(),
                        created,
                        ..Default::default()
                    };
                    if sub == "Clips" {
                        let (d, w, h) = probe_video(&p);
                        m.duration = d;
                        m.width = w;
                        m.height = h;
                    } else if let Ok((w, h)) = image::image_dimensions(&p) {
                        m.width = w;
                        m.height = h;
                    }
                    m
                });
                let item = Self::build_item(&root, &rel, meta, md.len());
                if item.thumb.is_none() {
                    need_thumbs.push((rel.clone(), p.clone(), sub == "Clips"));
                }
                items.push(item);
            }
        }
        // Forget entries whose files are gone.
        let before = index.len();
        let present: std::collections::HashSet<_> = items.iter().map(|i| i.id.clone()).collect();
        index.retain(|k, _| present.contains(k));
        changed |= before != index.len();
        items.sort_by(|a, b| b.created.cmp(&a.created));
        g.index = index;
        g.items = items.clone();
        if changed {
            Self::save_index(&g);
        }
        drop(g);
        for (rel, p, video) in need_thumbs {
            self.queue_thumb(&rel, &p, video);
        }
        items
    }

    fn queue_thumb(&self, rel: &str, src: &Path, video: bool) {
        let root = self.root();
        let dst = thumbs_dir(&root).join(format!("{}.jpg", hash(rel)));
        if let Some(tx) = self.thumb_tx.lock().as_ref() {
            let _ = tx.send((rel.to_string(), src.to_path_buf(), dst, video));
        }
    }

    pub fn items(&self) -> Vec<MediaItem> {
        self.inner.lock().items.clone()
    }

    pub fn get(&self, id: &str) -> Option<MediaItem> {
        self.inner.lock().items.iter().find(|i| i.id == id).cloned()
    }

    /// Register a freshly saved file. Generates its thumbnail synchronously so
    /// the toast / library can show it immediately.
    /// The id and thumbnail path a file will have once it is added.
    pub fn id_and_thumb(&self, path: &Path) -> Option<(String, PathBuf)> {
        let root = self.root();
        let rel = path.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/");
        let thumb = thumbs_dir(&root).join(format!("{}.jpg", hash(&rel)));
        Some((rel, thumb))
    }

    pub fn add(&self, path: &Path, meta: Meta) -> Option<MediaItem> {
        let root = self.root();
        let rel = path.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/");
        let video = rel.starts_with("Clips");
        let thumb = thumbs_dir(&root).join(format!("{}.jpg", hash(&rel)));
        if !thumb.exists() {
            make_thumb(path, &thumb, video, meta.duration);
        }
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let mut g = self.inner.lock();
        if g.index.is_empty() {
            g.index = Self::load_index(&root);
        }
        g.index.insert(rel.clone(), meta.clone());
        let item = Self::build_item(&root, &rel, &meta, size);
        g.items.retain(|i| i.id != rel);
        g.items.insert(0, item.clone());
        Self::save_index(&g);
        Some(item)
    }

    pub fn update_meta(&self, id: &str, f: impl FnOnce(&mut Meta)) -> Option<MediaItem> {
        let mut g = self.inner.lock();
        let root = g.root.clone();
        let meta = g.index.get_mut(id)?;
        f(meta);
        let meta = meta.clone();
        let size = std::fs::metadata(root.join(id)).map(|m| m.len()).unwrap_or(0);
        let item = Self::build_item(&root, id, &meta, size);
        if let Some(slot) = g.items.iter_mut().find(|i| i.id == id) {
            *slot = item.clone();
        }
        Self::save_index(&g);
        Some(item)
    }

    /// Rename the file on disk (and its title). Returns the updated item.
    pub fn rename(&self, id: &str, title: &str) -> Result<MediaItem, String> {
        let mut g = self.inner.lock();
        let root = g.root.clone();
        let old = root.join(id);
        let ext = old.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        let dir = old.parent().ok_or("bad path")?.to_path_buf();
        let stem = sanitize_file_name(title);
        let new = if old.file_stem().map(|s| s.to_string_lossy() == stem).unwrap_or(false) {
            old.clone()
        } else {
            unique_path(&dir, &stem, &ext)
        };
        if new != old {
            std::fs::rename(&old, &new).map_err(|e| e.to_string())?;
        }
        let new_rel = new.strip_prefix(&root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        let mut meta = g.index.remove(id).unwrap_or_default();
        meta.title = title.trim().to_string();
        let old_thumb = thumbs_dir(&root).join(format!("{}.jpg", hash(id)));
        let new_thumb = thumbs_dir(&root).join(format!("{}.jpg", hash(&new_rel)));
        let _ = std::fs::rename(old_thumb, new_thumb);
        let _ = std::fs::remove_file(thumbs_dir(&root).join(format!("{}_strip.jpg", hash(id))));
        g.index.insert(new_rel.clone(), meta.clone());
        let size = std::fs::metadata(&new).map(|m| m.len()).unwrap_or(0);
        let item = Self::build_item(&root, &new_rel, &meta, size);
        if let Some(slot) = g.items.iter_mut().find(|i| i.id == id) {
            *slot = item.clone();
        }
        Self::save_index(&g);
        Ok(item)
    }

    /// Move files to the Recycle Bin (or delete permanently).
    pub fn delete(&self, ids: &[String], permanent: bool) -> Result<(), String> {
        let mut g = self.inner.lock();
        let root = g.root.clone();
        let paths: Vec<PathBuf> = ids.iter().map(|id| root.join(id)).filter(|p| p.exists()).collect();
        if permanent {
            for p in &paths {
                let _ = std::fs::remove_file(p);
            }
        } else if !paths.is_empty() {
            trash::delete_all(&paths).map_err(|e| e.to_string())?;
        }
        for id in ids {
            g.index.remove(id);
            let _ = std::fs::remove_file(thumbs_dir(&root).join(format!("{}.jpg", hash(id))));
            let _ = std::fs::remove_file(thumbs_dir(&root).join(format!("{}_strip.jpg", hash(id))));
        }
        g.items.retain(|i| !ids.contains(&i.id));
        Self::save_index(&g);
        Ok(())
    }

    /// Delete the oldest non-favourite clips until the library fits the limit.
    pub fn enforce_limit(&self, limit_gb: u32) -> usize {
        if limit_gb == 0 {
            return 0;
        }
        let limit = limit_gb as u64 * 1024 * 1024 * 1024;
        let items = self.items();
        let mut total: u64 = items.iter().map(|i| i.size).sum();
        let mut victims = Vec::new();
        for it in items.iter().rev() {
            if total <= limit {
                break;
            }
            if it.favorite {
                continue;
            }
            total = total.saturating_sub(it.size);
            victims.push(it.id.clone());
        }
        let n = victims.len();
        if n > 0 {
            let _ = self.delete(&victims, true);
        }
        n
    }

    pub fn strip_path(&self, id: &str) -> PathBuf {
        thumbs_dir(&self.root()).join(format!("{}_strip.jpg", hash(id)))
    }
}

fn hide(p: &Path) {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let _ = windows::Win32::Storage::FileSystem::SetFileAttributesW(
            windows::core::PCWSTR(w.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN,
        );
    }
}
