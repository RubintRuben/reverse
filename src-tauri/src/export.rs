//! Clip editor back-end: trimming, compressing, resizing and the filmstrip.

use crate::encoder::{self, VideoParams};
use serde::Deserialize;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Stdio;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub start: f64,
    pub end: f64,
    /// "fast" = stream copy (instant, cuts on the nearest keyframe),
    /// "precise" = re-encode with the GPU encoder (frame accurate).
    pub mode: String,
    /// Output height, 0 = original.
    pub height: u32,
    /// Target size in MB (e.g. 10 for Discord), 0 = use quality setting.
    pub target_mb: f64,
    /// "all" | "none" | "mix" (first track only)
    pub audio: String,
    /// Output fps, 0 = original.
    pub fps: u32,
    /// Replace the original file instead of saving a copy.
    pub replace: bool,
    pub title: Option<String>,
}

pub fn export(
    src: &Path,
    dst: &Path,
    o: &ExportOptions,
    encoder: &str,
    default_kbps: u32,
    on_progress: impl Fn(f64),
) -> Result<(), String> {
    let dur = (o.end - o.start).max(0.1);
    let reencode = o.mode != "fast" || o.height > 0 || o.target_mb > 0.0 || o.fps > 0;

    let mut cmd = crate::win::ffmpeg();
    cmd.args(["-loglevel", "error", "-progress", "pipe:1", "-nostats"]);
    // Input seeking is fast; with re-encoding it is also frame accurate.
    cmd.args(["-ss", &format!("{:.3}", o.start), "-t", &format!("{:.3}", dur), "-i"]).arg(src);
    cmd.args(["-map", "0:v:0"]);
    match o.audio.as_str() {
        "none" => {}
        "mix" => {
            cmd.args(["-map", "0:a:0?"]);
        }
        _ => {
            cmd.args(["-map", "0:a?"]);
        }
    }
    if reencode {
        let audio_kbps = if o.audio == "none" { 0 } else { 160 };
        let mut kbps = default_kbps;
        if o.target_mb > 0.0 {
            // Leave 4% headroom for container overhead.
            let total = o.target_mb * 8.0 * 1024.0 * 0.96 / dur;
            kbps = ((total - audio_kbps as f64).max(150.0)) as u32;
        }
        let mut vf = Vec::new();
        if o.height > 0 {
            vf.push(format!("scale=-2:{}:flags=lanczos", o.height));
        }
        if o.fps > 0 {
            vf.push(format!("fps={}", o.fps));
        }
        vf.push(format!("format={}", encoder::sw_pix_fmt(encoder)));
        cmd.args(["-vf", &vf.join(",")]);
        cmd.args(encoder::video_args(&VideoParams {
            encoder,
            fps: if o.fps > 0 { o.fps } else { 60 },
            bitrate_kbps: kbps,
            vbr: o.target_mb <= 0.0,
            preset: "quality",
        }));
        if o.target_mb > 0.0 && encoder.ends_with("_nvenc") {
            cmd.args(["-multipass", "fullres"]);
        }
        if o.audio != "none" {
            cmd.args(["-c:a", "aac", "-b:a", &format!("{audio_kbps}k")]);
        }
    } else {
        cmd.args(["-c", "copy", "-avoid_negative_ts", "make_zero"]);
    }
    cmd.args(encoder::mp4_args(encoder));
    cmd.arg(dst);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    crate::win::attach_to_job(&child);
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(v) = line.strip_prefix("out_time_us=") {
                if let Ok(us) = v.trim().parse::<f64>() {
                    on_progress((us / 1e6 / dur).clamp(0.0, 1.0));
                }
            }
        }
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let _ = std::fs::remove_file(dst);
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(err.lines().last().unwrap_or("Export failed").to_string());
    }
    on_progress(1.0);
    Ok(())
}

/// A horizontal strip of `count` frames for the editor timeline. Uses one fast
/// keyframe seek per frame, so it is quick even for 30 minute clips.
pub fn filmstrip(src: &Path, dst: &Path, duration: f64, count: usize) -> Result<(), String> {
    if let Some(d) = dst.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let count = count.clamp(2, 24);
    let mut cmd = crate::win::ffmpeg();
    cmd.args(["-loglevel", "error"]);
    let mut graph = String::new();
    for i in 0..count {
        let t = duration * (i as f64 + 0.5) / count as f64;
        cmd.args(["-skip_frame", "nokey", "-ss", &format!("{t:.2}"), "-i"]).arg(src);
        graph.push_str(&format!("[{i}:v]trim=end_frame=1,scale=-2:96:flags=fast_bilinear,setsar=1[f{i}];"));
    }
    for i in 0..count {
        graph.push_str(&format!("[f{i}]"));
    }
    graph.push_str(&format!("hstack=inputs={count}[out]"));
    let st = cmd
        .args(["-filter_complex", &graph, "-map", "[out]", "-frames:v", "1", "-q:v", "5"])
        .arg(dst)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if st.success() {
        Ok(())
    } else {
        Err("Could not build the filmstrip".into())
    }
}
