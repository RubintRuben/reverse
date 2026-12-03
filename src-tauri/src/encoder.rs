//! Hardware encoder discovery and ffmpeg argument building.

use serde::Serialize;
use std::process::Stdio;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderInfo {
    pub id: String,
    pub label: String,
    pub available: bool,
    pub hardware: bool,
}

pub const CANDIDATES: &[(&str, &str)] = &[
    ("h264_nvenc", "NVIDIA NVENC · H.264"),
    ("hevc_nvenc", "NVIDIA NVENC · HEVC"),
    ("av1_nvenc", "NVIDIA NVENC · AV1"),
    ("h264_amf", "AMD AMF · H.264"),
    ("hevc_amf", "AMD AMF · HEVC"),
    ("av1_amf", "AMD AMF · AV1"),
    ("h264_qsv", "Intel Quick Sync · H.264"),
    ("hevc_qsv", "Intel Quick Sync · HEVC"),
    ("av1_qsv", "Intel Quick Sync · AV1"),
    ("libx264", "CPU · x264 (software)"),
];

/// Try every encoder with a tiny test encode (in parallel, ~0.5 s total).
pub fn probe() -> Vec<EncoderInfo> {
    let handles: Vec<_> = CANDIDATES
        .iter()
        .map(|(id, label)| {
            let id = id.to_string();
            let label = label.to_string();
            std::thread::spawn(move || {
                let ok = crate::win::ffmpeg()
                    .args(["-loglevel", "quiet", "-f", "lavfi", "-i", "color=c=black:s=640x360:r=30", "-frames:v", "5"])
                    .args(["-pix_fmt", if id.contains("qsv") { "nv12" } else { "yuv420p" }])
                    .args(["-c:v", &id, "-f", "null", "-"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                EncoderInfo { hardware: id != "libx264", id, label, available: ok }
            })
        })
        .collect();
    handles.into_iter().filter_map(|h| h.join().ok()).collect()
}

/// Pick the encoder to use: the requested one when available, otherwise the
/// best H.264 hardware encoder (H.264 previews everywhere, incl. Discord).
pub fn resolve(requested: &str, list: &[EncoderInfo]) -> String {
    let avail = |id: &str| list.iter().any(|e| e.id == id && e.available);
    if requested != "auto" && avail(requested) {
        return requested.to_string();
    }
    for id in ["h264_nvenc", "h264_amf", "h264_qsv", "hevc_nvenc", "hevc_amf", "hevc_qsv"] {
        if avail(id) {
            return id.to_string();
        }
    }
    "libx264".to_string()
}

pub struct VideoParams<'a> {
    pub encoder: &'a str,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub vbr: bool,
    pub preset: &'a str, // performance | balanced | quality
}

/// Filter suffix needed to feed frames from gfxcapture (D3D11 textures) to the encoder.
pub fn capture_filter_suffix(encoder: &str) -> &'static str {
    if encoder.ends_with("_nvenc") || encoder.ends_with("_amf") {
        "" // zero-copy: the encoder reads the D3D11 texture directly
    } else if encoder.ends_with("_qsv") {
        ",hwmap=derive_device=qsv,format=qsv"
    } else {
        ",hwdownload,format=bgra,format=yuv420p"
    }
}

/// Pixel format for encoders fed from system memory (exports, crops).
pub fn sw_pix_fmt(encoder: &str) -> &'static str {
    if encoder.ends_with("_qsv") || encoder.ends_with("_amf") {
        "nv12"
    } else {
        "yuv420p"
    }
}

pub fn video_args(p: &VideoParams) -> Vec<String> {
    let e = p.encoder;
    let b = p.bitrate_kbps;
    let gop = p.fps.max(1).to_string();
    let mut a: Vec<String> = vec!["-c:v".into(), e.into()];
    let push = |a: &mut Vec<String>, k: &str, v: String| {
        a.push(k.into());
        a.push(v);
    };
    if e.ends_with("_nvenc") {
        let preset = match p.preset { "performance" => "p2", "quality" => "p6", _ => "p4" };
        push(&mut a, "-preset", preset.into());
        push(&mut a, "-tune", "hq".into());
        push(&mut a, "-rc", if p.vbr { "vbr" } else { "cbr" }.into());
        push(&mut a, "-forced-idr", "1".into());
        if p.preset == "quality" {
            push(&mut a, "-spatial-aq", "1".into());
        }
    } else if e.ends_with("_amf") {
        let q = match p.preset { "performance" => "speed", "quality" => "quality", _ => "balanced" };
        push(&mut a, "-quality", q.into());
        push(&mut a, "-rc", if p.vbr { "vbr_peak" } else { "cbr" }.into());
    } else if e.ends_with("_qsv") {
        let q = match p.preset { "performance" => "veryfast", "quality" => "slower", _ => "medium" };
        push(&mut a, "-preset", q.into());
    } else {
        let q = match p.preset { "performance" => "superfast", "quality" => "faster", _ => "veryfast" };
        push(&mut a, "-preset", q.into());
        push(&mut a, "-pix_fmt", "yuv420p".into());
    }
    push(&mut a, "-b:v", format!("{b}k"));
    push(&mut a, "-maxrate", format!("{}k", if p.vbr { b * 3 / 2 } else { b }));
    push(&mut a, "-bufsize", format!("{}k", b * 2));
    push(&mut a, "-g", gop);
    a
}

/// MP4 options without +faststart (for clips and recordings, which must be
/// written as fast as possible).
pub fn mp4_tag_args(encoder: &str) -> Vec<String> {
    if encoder.starts_with("hevc") {
        vec!["-tag:v".to_string(), "hvc1".to_string()]
    } else {
        vec![]
    }
}

/// Extra muxer args for writing MP4 files that play nicely everywhere.
pub fn mp4_args(encoder: &str) -> Vec<String> {
    let mut a = vec!["-movflags".to_string(), "+faststart".to_string()];
    if encoder.starts_with("hevc") {
        a.extend(["-tag:v".to_string(), "hvc1".to_string()]);
    }
    a
}
