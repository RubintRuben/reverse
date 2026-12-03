//! Wallpaper Engine support for animated app backgrounds.
//!
//! Nothing from Wallpaper Engine is bundled: wallpapers are read from the
//! user's own Steam Workshop folder and Wallpaper Engine install. A small
//! `wp://` protocol serves their files to the UI:
//!
//!   http://wp.localhost/ws/<workshop id>/<path>   a Workshop item
//!   http://wp.localhost/t/<theme id>/<path>       a user-added theme
//!   http://wp.localhost/we/<path>                 Wallpaper Engine's assets
//!
//! Files are looked up in the project folder, then inside its scene.pkg, then
//! in Wallpaper Engine's assets (like the engine itself does). `.tex` textures
//! are decoded here (LZ4, DXT1/3/5, RG88, R8, embedded JPEG/PNG…) and sent as
//! raw RGBA or as the embedded image file, with their metadata in a header.

use crate::AppState;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tauri::http::{Request, Response, StatusCode};
use tauri::{AppHandle, Manager};

pub struct Dirs {
    pub workshop: Option<PathBuf>,
    pub assets: Option<PathBuf>,
}

static DIRS: OnceLock<Dirs> = OnceLock::new();

/// Steam library folders (from libraryfolders.vdf), main install first.
fn steam_libraries() -> Vec<PathBuf> {
    let Some(steam) = crate::achievements::steam_dir() else { return vec![] };
    let mut libs = vec![steam.clone()];
    if let Ok(vdf) = std::fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
        for line in vdf.lines() {
            let l = line.trim();
            if let Some(rest) = l.strip_prefix("\"path\"") {
                let p = rest.trim().trim_matches('"').replace("\\\\", "\\");
                let p = PathBuf::from(p);
                if !libs.contains(&p) {
                    libs.push(p);
                }
            }
        }
    }
    libs
}

pub fn dirs() -> &'static Dirs {
    DIRS.get_or_init(|| {
        let libs = steam_libraries();
        let workshop = libs.iter().map(|l| l.join("steamapps/workshop/content/431960")).find(|p| p.is_dir());
        let assets = libs.iter().map(|l| l.join("steamapps/common/wallpaper_engine/assets")).find(|p| p.is_dir());
        Dirs { workshop, assets }
    })
}

// ---------------------------------------------------------------- scene.pkg

struct Pkg {
    data: Vec<u8>,
    entries: HashMap<String, (usize, usize)>,
}

impl Pkg {
    fn open(path: &Path) -> Option<Pkg> {
        let data = std::fs::read(path).ok()?;
        let mut pos = 0usize;
        let u32_at = |pos: &mut usize| -> Option<u32> {
            let v = u32::from_le_bytes(data.get(*pos..*pos + 4)?.try_into().ok()?);
            *pos += 4;
            Some(v)
        };
        let text = |pos: &mut usize| -> Option<String> {
            let n = u32_at(pos)? as usize;
            let s = String::from_utf8_lossy(data.get(*pos..*pos + n)?).into_owned();
            *pos += n;
            Some(s)
        };
        let _version = text(&mut pos)?;
        let count = u32_at(&mut pos)?;
        let mut list = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let name = text(&mut pos)?;
            let off = u32_at(&mut pos)? as usize;
            let len = u32_at(&mut pos)? as usize;
            list.push((name, off, len));
        }
        let base = pos;
        let entries = list.into_iter().map(|(n, o, l)| (n.replace('\\', "/").to_lowercase(), (base + o, l))).collect();
        Some(Pkg { data, entries })
    }
    fn get(&self, name: &str) -> Option<&[u8]> {
        let (o, l) = *self.entries.get(&name.to_lowercase())?;
        self.data.get(o..o + l)
    }
}

static PKGS: Mutex<Vec<(PathBuf, Arc<Pkg>)>> = Mutex::new(Vec::new());

fn pkg_for(dir: &Path) -> Option<Arc<Pkg>> {
    let path = dir.join("scene.pkg");
    let mut cache = PKGS.lock();
    if let Some((_, p)) = cache.iter().find(|(p, _)| p == &path) {
        return Some(p.clone());
    }
    let pkg = Arc::new(Pkg::open(&path)?);
    cache.push((path, pkg.clone()));
    if cache.len() > 3 {
        cache.remove(0);
    }
    Some(pkg)
}

// ---------------------------------------------------------------- .tex

fn lz4_block(src: &[u8], size: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(size);
    let mut i = 0;
    while i < src.len() {
        let token = src[i];
        i += 1;
        let mut lit = (token >> 4) as usize;
        if lit == 15 {
            while i < src.len() {
                let b = src[i] as usize;
                i += 1;
                lit += b;
                if b != 255 {
                    break;
                }
            }
        }
        let end = (i + lit).min(src.len());
        out.extend_from_slice(&src[i..end]);
        i = end;
        if i + 2 > src.len() {
            break;
        }
        let off = src[i] as usize | (src[i + 1] as usize) << 8;
        i += 2;
        let mut m = (token & 15) as usize;
        if m == 15 {
            while i < src.len() {
                let b = src[i] as usize;
                i += 1;
                m += b;
                if b != 255 {
                    break;
                }
            }
        }
        m += 4;
        if off == 0 || off > out.len() {
            break;
        }
        let start = out.len() - off;
        for k in 0..m {
            let b = out[start + k];
            out.push(b);
        }
    }
    out.truncate(size);
    out
}

fn rgb565(c: u16) -> [u8; 3] {
    let r = ((c >> 11) & 31) as u32;
    let g = ((c >> 5) & 63) as u32;
    let b = (c & 31) as u32;
    [((r * 527 + 23) >> 6) as u8, ((g * 259 + 33) >> 6) as u8, ((b * 527 + 23) >> 6) as u8]
}

/// Decodes BC1 (DXT1), BC2 (DXT3) and BC3 (DXT5) into RGBA8.
fn decode_bc(data: &[u8], w: usize, h: usize, kind: u8) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let bw = w.div_ceil(4);
    let bh = h.div_ceil(4);
    let block = if kind == 1 { 8 } else { 16 };
    for by in 0..bh {
        for bx in 0..bw {
            let o = (by * bw + bx) * block;
            let Some(b) = data.get(o..o + block) else { return out };
            let (alpha, color) = if kind == 1 { (None, b) } else { (Some(&b[..8]), &b[8..]) };
            let c0 = u16::from_le_bytes([color[0], color[1]]);
            let c1 = u16::from_le_bytes([color[2], color[3]]);
            let (p0, p1) = (rgb565(c0), rgb565(c1));
            let mut pal = [[0u8; 4]; 4];
            pal[0] = [p0[0], p0[1], p0[2], 255];
            pal[1] = [p1[0], p1[1], p1[2], 255];
            if c0 > c1 || kind != 1 {
                for k in 0..3 {
                    pal[2][k] = ((2 * p0[k] as u32 + p1[k] as u32) / 3) as u8;
                    pal[3][k] = ((p0[k] as u32 + 2 * p1[k] as u32) / 3) as u8;
                }
                pal[2][3] = 255;
                pal[3][3] = 255;
            } else {
                for k in 0..3 {
                    pal[2][k] = ((p0[k] as u32 + p1[k] as u32) / 2) as u8;
                }
                pal[2][3] = 255;
                pal[3] = [0, 0, 0, 0];
            }
            let idx = u32::from_le_bytes([color[4], color[5], color[6], color[7]]);
            // Alpha
            let mut a = [255u8; 16];
            if let Some(ab) = alpha {
                if kind == 2 {
                    for p in 0..16 {
                        let v = (ab[p / 2] >> ((p % 2) * 4)) & 15;
                        a[p] = v * 17;
                    }
                } else {
                    let (a0, a1) = (ab[0] as u32, ab[1] as u32);
                    let mut ap = [0u8; 8];
                    ap[0] = a0 as u8;
                    ap[1] = a1 as u8;
                    if a0 > a1 {
                        for k in 1..7 {
                            ap[k + 1] = (((7 - k) as u32 * a0 + k as u32 * a1) / 7) as u8;
                        }
                    } else {
                        for k in 1..5 {
                            ap[k + 1] = (((5 - k) as u32 * a0 + k as u32 * a1) / 5) as u8;
                        }
                        ap[6] = 0;
                        ap[7] = 255;
                    }
                    let mut bits: u64 = 0;
                    for k in 0..6 {
                        bits |= (ab[2 + k] as u64) << (8 * k);
                    }
                    for p in 0..16 {
                        a[p] = ap[((bits >> (3 * p)) & 7) as usize];
                    }
                }
            }
            for p in 0..16 {
                let (x, y) = (bx * 4 + p % 4, by * 4 + p / 4);
                if x >= w || y >= h {
                    continue;
                }
                let c = pal[((idx >> (2 * p)) & 3) as usize];
                let d = (y * w + x) * 4;
                out[d..d + 3].copy_from_slice(&c[..3]);
                out[d + 3] = if alpha.is_some() { a[p] } else { c[3] };
            }
        }
    }
    out
}

#[derive(Serialize, Default)]
struct TexInfo {
    tw: u32,
    th: u32,
    iw: u32,
    ih: u32,
    flags: u32,
    format: i32,
    /// Sprite sheet frames: [frametime, x, y, w, h] in texture pixels.
    frames: Vec<[f32; 5]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mime: Option<String>,
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}
impl<'a> Reader<'a> {
    fn i32(&mut self) -> Option<i32> {
        let v = i32::from_le_bytes(self.b.get(self.p..self.p + 4)?.try_into().ok()?);
        self.p += 4;
        Some(v)
    }
    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_le_bytes(self.b.get(self.p..self.p + 4)?.try_into().ok()?);
        self.p += 4;
        Some(v)
    }
    fn tag(&mut self) -> Option<String> {
        let s = String::from_utf8_lossy(self.b.get(self.p..self.p + 8)?).into_owned();
        self.p += 9; // 8 chars + NUL
        Some(s)
    }
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let v = self.b.get(self.p..self.p + n)?;
        self.p += n;
        Some(v)
    }
}

/// .tex → (metadata, body). The body is RGBA8 pixels (tw×th), or an image file.
fn decode_tex(blob: &[u8]) -> Option<(TexInfo, Vec<u8>)> {
    let mut r = Reader { b: blob, p: 0 };
    if r.tag()? != "TEXV0005" || r.tag()? != "TEXI0001" {
        return None;
    }
    let mut info = TexInfo { format: r.i32()?, flags: r.i32()? as u32, ..Default::default() };
    info.tw = r.i32()? as u32;
    info.th = r.i32()? as u32;
    info.iw = r.i32()? as u32;
    info.ih = r.i32()? as u32;
    r.i32()?;
    let container = r.tag()?;
    let images = r.i32()?;
    let mut free_image = -1;
    match container.as_str() {
        "TEXB0003" => free_image = r.i32()?,
        "TEXB0004" => {
            free_image = r.i32()?;
            let _mp4 = r.i32()?;
        }
        _ => {}
    }
    let mut first: Option<(u32, u32, Vec<u8>)> = None;
    for img in 0..images.max(0) {
        let mips = r.i32()?;
        for mip in 0..mips.max(0) {
            let w = r.i32()? as u32;
            let h = r.i32()? as u32;
            let (compressed, raw) = if container != "TEXB0001" { (r.i32()?, r.i32()? as usize) } else { (0, 0) };
            let n = r.i32()? as usize;
            let bytes = r.bytes(n)?;
            if img == 0 && mip == 0 {
                let data = if compressed != 0 { lz4_block(bytes, raw) } else { bytes.to_vec() };
                first = Some((w, h, data));
            }
        }
    }
    // Sprite sheet (animated particle textures).
    if info.flags & 4 != 0 {
        if let Some(tag) = r.tag() {
            if let Some(count) = r.i32() {
                if tag == "TEXS0003" {
                    r.i32();
                    r.i32();
                }
                for _ in 0..count.clamp(0, 4096) {
                    let (Some(_id), Some(t), Some(x), Some(y), Some(w), Some(_wy), Some(_hx), Some(h)) =
                        (r.i32(), r.f32(), r.f32(), r.f32(), r.f32(), r.f32(), r.f32(), r.f32())
                    else {
                        break;
                    };
                    info.frames.push([t, x, y, w, h]);
                }
            }
        }
    }
    let (w, h, data) = first?;
    if free_image >= 0 {
        info.mime = Some(
            match free_image {
                0 => "image/bmp",
                2 => "image/jpeg",
                13 => "image/png",
                25 => "image/gif",
                35 => "image/webp",
                _ => "application/octet-stream",
            }
            .into(),
        );
        return Some((info, data));
    }
    let (w, h) = (w as usize, h as usize);
    let px = w * h;
    let rgba = match info.format {
        0 => data,
        4 => decode_bc(&data, w, h, 3),
        6 => decode_bc(&data, w, h, 2),
        7 => decode_bc(&data, w, h, 1),
        8 => {
            let mut o = vec![0u8; px * 4];
            for i in 0..px.min(data.len() / 2) {
                o[i * 4] = data[i * 2];
                o[i * 4 + 1] = data[i * 2 + 1];
                o[i * 4 + 3] = 255;
            }
            o
        }
        9 => {
            let mut o = vec![0u8; px * 4];
            for i in 0..px.min(data.len()) {
                let v = data[i];
                o[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, 255]);
            }
            o
        }
        _ => return None,
    };
    info.tw = w as u32;
    info.th = h as u32;
    Some((info, rgba))
}

// ---------------------------------------------------------------- protocol

fn clean(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    if p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(p.to_path_buf())
}

/// Reads `rel` from a project: its folder, its scene.pkg, then WE's assets.
fn project_file(dir: Option<&Path>, rel: &str) -> Option<Vec<u8>> {
    let relp = clean(rel)?;
    if let Some(d) = dir {
        if let Ok(b) = std::fs::read(d.join(&relp)) {
            return Some(b);
        }
        if let Some(pkg) = pkg_for(d) {
            if let Some(b) = pkg.get(rel) {
                return Some(b.to_vec());
            }
        }
    }
    let assets = dirs().assets.as_ref()?;
    std::fs::read(assets.join(&relp)).ok()
}

fn mime_for(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "frag" | "vert" | "h" | "glsl" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn respond(status: StatusCode, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Access-Control-Allow-Origin", "*")
        .header("Access-Control-Expose-Headers", "*")
        .header("Cache-Control", "no-cache")
        .body(body)
        .unwrap_or_default()
}

/// Serves a file from disk with HTTP Range support (needed by <video>).
fn serve_disk_file(path: &Path, range: Option<&str>) -> Response<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return respond(StatusCode::NOT_FOUND, "text/plain", vec![]) };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mime = mime_for(&path.to_string_lossy());
    if let Some(r) = range.and_then(|r| r.strip_prefix("bytes=")) {
        let (a, b) = r.split_once('-').unwrap_or((r, ""));
        let start: u64 = a.trim().parse().unwrap_or(0).min(len.saturating_sub(1));
        let end: u64 = b.trim().parse().unwrap_or(len.saturating_sub(1)).min(len.saturating_sub(1));
        // Answer big open-ended ranges in 4 MB pieces.
        let end = end.min(start + 4 * 1024 * 1024 - 1).max(start);
        let mut buf = vec![0u8; (end - start + 1) as usize];
        if f.seek(SeekFrom::Start(start)).is_err() || f.read_exact(&mut buf).is_err() {
            return respond(StatusCode::RANGE_NOT_SATISFIABLE, "text/plain", vec![]);
        }
        return Response::builder()
            .status(StatusCode::PARTIAL_CONTENT)
            .header("Content-Type", mime)
            .header("Accept-Ranges", "bytes")
            .header("Content-Range", format!("bytes {start}-{end}/{len}"))
            .header("Access-Control-Allow-Origin", "*")
            .body(buf)
            .unwrap_or_default();
    }
    let mut buf = Vec::with_capacity(len as usize);
    let _ = f.read_to_end(&mut buf);
    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Access-Control-Allow-Origin", "*")
        .body(buf)
        .unwrap_or_default()
}

pub fn handle(app: &AppHandle, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = percent_decode(req.uri().path());
    let path = path.trim_start_matches('/');
    let range = req.headers().get("range").and_then(|v| v.to_str().ok());
    let (root, rel): (Option<PathBuf>, String) = if let Some(rest) = path.strip_prefix("ws/") {
        let (id, rel) = rest.split_once('/').unwrap_or((rest, ""));
        if !id.chars().all(|c| c.is_ascii_digit()) {
            return respond(StatusCode::BAD_REQUEST, "text/plain", vec![]);
        }
        (dirs().workshop.as_ref().map(|w| w.join(id)), rel.to_string())
    } else if let Some(rest) = path.strip_prefix("t/") {
        let (id, rel) = rest.split_once('/').unwrap_or((rest, ""));
        let st = app.state::<AppState>();
        let source = st.settings.read().custom_themes.iter().find(|t| t.id == id).map(|t| PathBuf::from(&t.source));
        let Some(source) = source else { return respond(StatusCode::NOT_FOUND, "text/plain", vec![]) };
        if source.is_file() {
            // A plain image/video theme: the file itself.
            return serve_disk_file(&source, range);
        }
        (Some(source), rel.to_string())
    } else if let Some(rest) = path.strip_prefix("mc/") {
        // Minecraft theme assets from the user's own Minecraft install.
        let body = if let Some(name) = rest.strip_prefix("sound/") {
            crate::minecraft::sound(name)
        } else {
            crate::minecraft::jar_file(rest)
        };
        return match body {
            Some(b) => respond(StatusCode::OK, mime_for(rest), b),
            None => respond(StatusCode::NOT_FOUND, "text/plain", vec![]),
        };
    } else if let Some(rest) = path.strip_prefix("we/") {
        (None, rest.to_string())
    } else {
        return respond(StatusCode::NOT_FOUND, "text/plain", vec![]);
    };

    // Big media straight from disk, with Range support.
    if let (Some(dir), Some(relp)) = (&root, clean(&rel)) {
        let disk = dir.join(&relp);
        let lower = rel.to_ascii_lowercase();
        if disk.is_file() && [".mp4", ".webm", ".m4v", ".mp3", ".ogg", ".wav"].iter().any(|e| lower.ends_with(e)) {
            return serve_disk_file(&disk, range);
        }
    }
    let Some(bytes) = project_file(root.as_deref(), &rel) else {
        return respond(StatusCode::NOT_FOUND, "text/plain", vec![]);
    };
    if rel.to_ascii_lowercase().ends_with(".tex") {
        return match decode_tex(&bytes) {
            Some((info, body)) => {
                let mime = info.mime.clone().unwrap_or_else(|| "application/x-rgba".into());
                Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", mime)
                    .header("X-Tex", serde_json::to_string(&info).unwrap_or_default())
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Access-Control-Expose-Headers", "*")
                    .body(body)
                    .unwrap_or_default()
            }
            None => respond(StatusCode::UNSUPPORTED_MEDIA_TYPE, "text/plain", vec![]),
        };
    }
    if root.is_some() && mime_for(&rel).starts_with("text/html") {
        return respond(StatusCode::OK, "text/html; charset=utf-8", inject_web_shim(bytes));
    }
    respond(StatusCode::OK, mime_for(&rel), bytes)
}

/// Web wallpapers expect Wallpaper Engine's JS API: their settings arrive
/// through `wallpaperPropertyListener.applyUserProperties`, and the mouse
/// reaches them even though the app UI sits on top. This shim feeds them the
/// defaults from project.json and replays the pointer the app forwards.
const WEB_SHIM: &str = r#"<script>(function(){
var W=window;W.wallpaperRegisterAudioListener=W.wallpaperRegisterAudioListener||function(){};
W.wallpaperRegisterMediaStatusListener=W.wallpaperRegisterMediaStatusListener||function(){};
W.wallpaperRegisterMediaPropertiesListener=W.wallpaperRegisterMediaPropertiesListener||function(){};
W.wallpaperRegisterMediaThumbnailListener=W.wallpaperRegisterMediaThumbnailListener||function(){};
W.wallpaperRegisterMediaPlaybackListener=W.wallpaperRegisterMediaPlaybackListener||function(){};
W.wallpaperRegisterMediaTimelineListener=W.wallpaperRegisterMediaTimelineListener||function(){};
W.wallpaperRequestRandomFileForProperty=W.wallpaperRequestRandomFileForProperty||function(){};
function apply(){fetch('project.json').then(function(r){return r.json()}).then(function(p){
var src=(p.general&&p.general.properties)||{},o={};for(var k in src){o[k]={value:src[k].value,type:src[k].type}}
var l=W.wallpaperPropertyListener;if(l&&l.applyUserProperties)l.applyUserProperties(o);
if(l&&l.applyGeneralProperties)l.applyGeneralProperties({fps:60});
if(l&&l.setPaused)l.setPaused(false);}).catch(function(){});}
if(document.readyState==='complete')setTimeout(apply,50);else W.addEventListener('load',function(){setTimeout(apply,50)});
var last=null;W.addEventListener('message',function(e){var d=e.data;if(!d||d.type!=='wp-pointer')return;
var x=d.x*innerWidth,y=d.y*innerHeight,t=document.elementFromPoint(x,y)||document.body;
var init={clientX:x,clientY:y,screenX:x,screenY:y,pageX:x,pageY:y,bubbles:true,cancelable:true,view:W,button:0,buttons:d.down?1:0,pointerId:1,pointerType:'mouse',isPrimary:true};
var kinds=d.kind==='down'?['pointerdown','mousedown']:d.kind==='up'?['pointerup','mouseup','click']:['pointermove','mousemove'];
kinds.forEach(function(k){try{t.dispatchEvent(k.indexOf('pointer')===0&&W.PointerEvent?new PointerEvent(k,init):new MouseEvent(k,init))}catch(_){}});
if(d.kind==='move'&&last!==t){last=t}
if(d.kind==='pause'){var l=W.wallpaperPropertyListener;if(l&&l.setPaused)l.setPaused(!!d.paused)}});
})();</script>"#;

fn inject_web_shim(bytes: Vec<u8>) -> Vec<u8> {
    let html = String::from_utf8_lossy(&bytes).into_owned();
    let lower = html.to_ascii_lowercase();
    // Before the wallpaper's own scripts, so its listener can be read later.
    let at = lower
        .find("<head>")
        .map(|i| i + 6)
        .or_else(|| lower.find("<html").and_then(|i| lower[i..].find('>').map(|j| i + j + 1)))
        .unwrap_or(0);
    let mut out = String::with_capacity(html.len() + WEB_SHIM.len());
    out.push_str(&html[..at]);
    out.push_str(WEB_SHIM);
    out.push_str(&html[at..]);
    out.into_bytes()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------- commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkshopItem {
    id: String,
    title: String,
    kind: String,
    file: String,
    preview: String,
    path: String,
}

fn read_project(dir: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(dir.join("project.json")).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn describe(dir: &Path, id: &str) -> Option<WorkshopItem> {
    let p = read_project(dir)?;
    let s = |k: &str| p.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    Some(WorkshopItem {
        id: id.to_string(),
        title: s("title"),
        kind: s("type").to_lowercase(),
        file: s("file"),
        preview: s("preview"),
        path: dir.to_string_lossy().into_owned(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperEnv {
    workshop: Option<String>,
    assets: Option<String>,
    items: Vec<WorkshopItem>,
}

#[tauri::command]
pub async fn wallpaper_env() -> WallpaperEnv {
    tauri::async_runtime::spawn_blocking(|| {
        let d = dirs();
        let mut items = Vec::new();
        if let Some(ws) = &d.workshop {
            if let Ok(rd) = std::fs::read_dir(ws) {
                for e in rd.flatten() {
                    let id = e.file_name().to_string_lossy().into_owned();
                    if let Some(it) = describe(&e.path(), &id) {
                        if matches!(it.kind.as_str(), "scene" | "video" | "web") {
                            items.push(it);
                        }
                    }
                }
            }
        }
        items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        WallpaperEnv {
            workshop: d.workshop.as_ref().map(|p| p.to_string_lossy().into_owned()),
            assets: d.assets.as_ref().map(|p| p.to_string_lossy().into_owned()),
            items,
        }
    })
    .await
    .unwrap_or(WallpaperEnv { workshop: None, assets: None, items: vec![] })
}

/// Describes a Wallpaper Engine project folder the user picked.
#[tauri::command]
pub fn wallpaper_inspect(path: String) -> Result<WorkshopItem, String> {
    let mut p = PathBuf::from(&path);
    if p.is_file() {
        p = p.parent().map(Path::to_path_buf).unwrap_or(p);
    }
    describe(&p, "").ok_or_else(|| "This folder is not a Wallpaper Engine wallpaper (project.json is missing).".into())
}

/// Opens a workshop item's page in Steam (to subscribe to a missing wallpaper).
#[tauri::command]
pub fn wallpaper_open_workshop(id: String) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err("bad id".into());
    }
    std::process::Command::new("explorer")
        .arg(format!("steam://url/CommunityFilePage/{id}"))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
