//! Tiny synthesized feedback sounds played with PlaySound (no audio files,
//! no extra dependencies, no web view needed).

use parking_lot::Mutex;
use std::f32::consts::PI;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

static BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
pub enum Cue {
    Clip,
    Shot,
    Error,
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let rate = 44_100u32;
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    v
}

fn tone(out: &mut Vec<f32>, start: f32, freq: f32, len: f32, vol: f32) {
    let rate = 44_100.0;
    let s0 = (start * rate) as usize;
    let n = (len * rate) as usize;
    if out.len() < s0 + n {
        out.resize(s0 + n, 0.0);
    }
    for i in 0..n {
        let t = i as f32 / rate;
        let attack = (t / 0.006).min(1.0);
        let decay = (-t * 9.0 / len).exp();
        let s = (2.0 * PI * freq * t).sin() + 0.25 * (4.0 * PI * freq * t).sin();
        out[s0 + i] += s * attack * decay * vol;
    }
}

pub fn play(cue: Cue, volume: f32) {
    if volume <= 0.0 {
        return;
    }
    let v = 0.35 * volume;
    let mut s = Vec::new();
    match cue {
        Cue::Clip => {
            tone(&mut s, 0.0, 880.0, 0.16, v);
            tone(&mut s, 0.07, 1318.5, 0.28, v);
        }
        Cue::Shot => {
            tone(&mut s, 0.0, 1567.98, 0.09, v * 0.8);
            tone(&mut s, 0.045, 2093.0, 0.16, v * 0.7);
        }
        Cue::Error => {
            tone(&mut s, 0.0, 330.0, 0.18, v);
            tone(&mut s, 0.12, 247.0, 0.26, v);
        }
    }
    let mut buf = BUF.lock();
    // Stop anything still playing before replacing the buffer it reads from.
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_ASYNC);
    }
    *buf = wav(&s);
    unsafe {
        let _ = PlaySoundW(PCWSTR(buf.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}
