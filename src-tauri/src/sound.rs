//! Small synthesized feedback sounds played with PlaySound (no audio files,
//! no extra dependencies, no web view needed).
//!
//! - Clip: a bright rising bell arpeggio over a soft "rewind" whoosh.
//! - Screenshot: a two-blade camera shutter with a tiny sparkle.
//! - Error: a soft, low two-note "bonk".

use parking_lot::Mutex;
use std::f32::consts::PI;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

static BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
const RATE: f32 = 44_100.0;

#[derive(Clone, Copy)]
pub enum Cue {
    Clip,
    Shot,
    Error,
    RecStart,
    RecStop,
}

/// Stereo 16-bit PCM WAV.
fn wav(l: &[f32], r: &[f32]) -> Vec<u8> {
    let rate = RATE as u32;
    let data_len = (l.len() * 4) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&2u16.to_le_bytes()); // stereo
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for (a, b) in l.iter().zip(r) {
        v.extend_from_slice(&((a.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        v.extend_from_slice(&((b.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    v
}

struct Mix {
    l: Vec<f32>,
    r: Vec<f32>,
}

impl Mix {
    fn new(seconds: f32) -> Self {
        let n = (seconds * RATE) as usize;
        Mix { l: vec![0.0; n], r: vec![0.0; n] }
    }
    /// Adds a mono signal at `start` seconds, panned (-1 left … 1 right).
    fn add(&mut self, start: f32, pan: f32, sig: &[f32]) {
        let s0 = (start * RATE) as usize;
        let (gl, gr) = (((1.0 - pan) * 0.5).sqrt(), ((1.0 + pan) * 0.5).sqrt());
        for (i, x) in sig.iter().enumerate() {
            if let (Some(a), Some(b)) = (self.l.get_mut(s0 + i), self.r.get_mut(s0 + i)) {
                *a += x * gl;
                *b += x * gr;
            }
        }
    }
}

/// FM bell: bright attack that mellows out, like a small glockenspiel.
fn bell(freq: f32, len: f32, vol: f32) -> Vec<f32> {
    let n = (len * RATE) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE;
            let env = (t / 0.003).min(1.0) * (-t * 7.5).exp();
            let index = 1.6 * (-t * 14.0).exp();
            let carrier = (2.0 * PI * freq * t + index * (2.0 * PI * freq * 2.0 * t).sin()).sin();
            let shimmer = 0.18 * (2.0 * PI * freq * 3.01 * t).sin() * (-t * 18.0).exp();
            (carrier + shimmer) * env * vol
        })
        .collect()
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Band-limited noise burst (a mechanical click / whoosh building block).
fn noise(len: f32, seed: u32, lp_hz: impl Fn(f32) -> f32, hp_hz: f32, env: impl Fn(f32) -> f32) -> Vec<f32> {
    let n = (len * RATE) as usize;
    let mut rng = Noise(seed);
    let (mut lp, mut lp2) = (0.0f32, 0.0f32);
    let a_hp = (-2.0 * PI * hp_hz / RATE).exp();
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE;
            let a = 1.0 - (-2.0 * PI * lp_hz(t) / RATE).exp();
            lp += a * (rng.next() - lp);
            // Simple high-pass: subtract a slow low-pass.
            lp2 = a_hp * lp2 + (1.0 - a_hp) * lp;
            (lp - lp2) * env(t)
        })
        .collect()
}

/// A light stereo room so the cues sound polished instead of "beepy".
fn reverb(m: &mut Mix, wet: f32) {
    fn comb(x: &[f32], d: usize, fb: f32) -> Vec<f32> {
        let mut y = vec![0.0; x.len()];
        for i in 0..x.len() {
            let back = if i >= d { y[i - d] } else { 0.0 };
            y[i] = x[i] + back * fb;
        }
        y
    }
    fn allpass(x: &[f32], d: usize, g: f32) -> Vec<f32> {
        let mut y = vec![0.0; x.len()];
        for i in 0..x.len() {
            let xd = if i >= d { x[i - d] } else { 0.0 };
            let yd = if i >= d { y[i - d] } else { 0.0 };
            y[i] = -g * x[i] + xd + g * yd;
        }
        y
    }
    let ms = |v: f32| (v * RATE / 1000.0) as usize;
    for (ch, offs) in [(&mut m.l, 0.0f32), (&mut m.r, 1.3)] {
        let dry = ch.clone();
        let mut acc = vec![0.0; dry.len()];
        for d in [29.7, 37.1, 41.1, 43.7] {
            for (a, b) in acc.iter_mut().zip(comb(&dry, ms(d + offs), 0.72)) {
                *a += b * 0.25;
            }
        }
        let acc = allpass(&allpass(&acc, ms(5.0), 0.7), ms(1.7), 0.7);
        for (c, w) in ch.iter_mut().zip(acc) {
            *c += w * wet;
        }
    }
}

fn normalize(m: &mut Mix, peak: f32) {
    let max = m.l.iter().chain(m.r.iter()).fold(0.0f32, |a, b| a.max(b.abs()));
    if max > 0.0 {
        let g = peak / max;
        m.l.iter_mut().chain(m.r.iter_mut()).for_each(|x| *x *= g);
    }
}

fn render(cue: Cue) -> Mix {
    match cue {
        Cue::Clip => {
            let mut m = Mix::new(0.95);
            // Soft rising "rewind" whoosh underneath.
            let whoosh = noise(0.22, 0x9E37_79B9, |t| 600.0 + 5000.0 * (t / 0.22), 300.0, |t| {
                let x = t / 0.22;
                (x * x) * (1.0 - x).max(0.0) * 3.2
            });
            m.add(0.0, -0.2, &whoosh);
            // E major arpeggio, gently fanned across the stereo field.
            for (i, (f, pan)) in [(659.25, -0.35), (830.61, -0.1), (987.77, 0.15), (1318.51, 0.35)].iter().enumerate() {
                let vol = [0.55, 0.5, 0.48, 0.6][i];
                m.add(0.11 + i as f32 * 0.052, *pan, &bell(*f, 0.7, vol));
            }
            reverb(&mut m, 0.22);
            normalize(&mut m, 0.9);
            m
        }
        Cue::Shot => {
            let mut m = Mix::new(0.45);
            // Two shutter blades: a sharp opening click and a duller closing one.
            let open = noise(0.03, 0x1234_5678, |_| 7000.0, 1400.0, |t| (-t * 260.0).exp() * 1.4);
            let close = noise(0.04, 0x0BAD_CAFE, |_| 4200.0, 700.0, |t| (-t * 190.0).exp() * 1.2);
            let thump: Vec<f32> = (0..(0.03 * RATE) as usize)
                .map(|i| {
                    let t = i as f32 / RATE;
                    (2.0 * PI * (180.0 - 1500.0 * t) * t).sin() * (-t * 120.0).exp() * 0.5
                })
                .collect();
            m.add(0.0, -0.1, &open);
            m.add(0.0, 0.0, &thump);
            m.add(0.062, 0.1, &close);
            m.add(0.062, 0.0, &thump);
            reverb(&mut m, 0.12);
            normalize(&mut m, 0.85);
            m
        }
        Cue::RecStart | Cue::RecStop => {
            // Two quick soft "pings": rising = recording, falling = stopped.
            let mut m = Mix::new(0.42);
            let (a, b) = if matches!(cue, Cue::RecStart) { (880.0, 1318.51) } else { (1318.51, 880.0) };
            m.add(0.0, -0.15, &bell(a, 0.3, 0.5));
            m.add(0.075, 0.15, &bell(b, 0.3, 0.55));
            reverb(&mut m, 0.12);
            normalize(&mut m, 0.8);
            m
        }
        Cue::Error => {
            let mut m = Mix::new(0.6);
            let soft = |f: f32, len: f32| -> Vec<f32> {
                (0..(len * RATE) as usize)
                    .map(|i| {
                        let t = i as f32 / RATE;
                        let env = (t / 0.008).min(1.0) * (-t * 9.0).exp();
                        ((2.0 * PI * f * t).sin() + 0.3 * (2.0 * PI * f * 2.0 * t).sin()) * env
                    })
                    .collect()
            };
            m.add(0.0, 0.0, &soft(392.0, 0.3));
            m.add(0.12, 0.0, &soft(293.66, 0.4));
            reverb(&mut m, 0.15);
            normalize(&mut m, 0.75);
            m
        }
    }
}

pub fn play(cue: Cue, volume: f32) {
    if volume <= 0.0 {
        return;
    }
    let mut m = render(cue);
    let g = 0.55 * volume.min(1.0);
    m.l.iter_mut().chain(m.r.iter_mut()).for_each(|x| *x *= g);
    let mut buf = BUF.lock();
    // Stop anything still playing before replacing the buffer it reads from.
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_ASYNC);
    }
    *buf = wav(&m.l, &m.r);
    unsafe {
        let _ = PlaySoundW(PCWSTR(buf.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// Renders a cue to a WAV file (used to audition sounds during development).
#[allow(dead_code)]
pub fn render_wav(cue: Cue) -> Vec<u8> {
    let m = render(cue);
    wav(&m.l, &m.r)
}
