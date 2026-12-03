//! Deterministic test instruments for demos, screenshots and listening tests:
//! a plucked guitar (Karplus-Strong), detuned-saw synth stabs, a drum loop and a
//! metronome click track.
//! All synthesized, so the repository ships no third-party audio.

use std::f32::consts::TAU;

/// The demo sources by name.
pub const SOURCES: [&str; 4] = ["guitar", "synth", "drums", "clicks"];

/// `seconds` of the named source at `sr`, played then followed by silence so
/// tails are audible. `None` for an unknown name.
pub fn source(name: &str, sr: f32, seconds: f32) -> Option<Vec<f32>> {
    let len = (seconds * sr) as usize;
    let mut v = match name {
        "guitar" => guitar(sr),
        "synth" => synth(sr),
        "drums" => drums(sr),
        "clicks" => clicks(sr),
        _ => return None,
    };
    v.resize(len, 0.0);
    Some(v)
}

/// A tiny xorshift, so the noise is the same on every run.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

fn midi_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

/// Add `src` into `dst` at `at`, growing `dst` as needed.
fn mix_in(dst: &mut Vec<f32>, at: usize, src: &[f32]) {
    if dst.len() < at + src.len() {
        dst.resize(at + src.len(), 0.0);
    }
    for (d, s) in dst[at..].iter_mut().zip(src) {
        *d += s;
    }
}

/// One Karplus-Strong pluck.
fn pluck(sr: f32, hz: f32, secs: f32, rng: &mut Rng) -> Vec<f32> {
    let period = (sr / hz).round().max(2.0) as usize;
    let mut line: Vec<f32> = (0..period).map(|_| rng.next()).collect();
    // soften the attack a little, like a pick rather than a hammer
    for i in 1..period {
        line[i] = 0.5 * (line[i] + line[i - 1]);
    }
    let n = (secs * sr) as usize;
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    for _ in 0..n {
        let a = line[i];
        let b = line[(i + 1) % period];
        line[i] = 0.996 * 0.5 * (a + b);
        out.push(a);
        i = (i + 1) % period;
    }
    // let the string ring out instead of stopping dead
    let fade = (0.6 * sr) as usize;
    for (k, x) in out.iter_mut().rev().take(fade).enumerate() {
        *x *= k as f32 / fade as f32;
    }
    out
}

/// A fingerpicked Am – F – C – G arpeggio, then a final strummed chord.
pub fn guitar(sr: f32) -> Vec<f32> {
    let mut rng = Rng(0x1234_5678);
    let chords: [[f32; 4]; 4] = [[57.0, 64.0, 69.0, 72.0], [53.0, 60.0, 65.0, 69.0], [48.0, 55.0, 64.0, 67.0], [55.0, 62.0, 67.0, 71.0]];
    let step = 0.19;
    let mut out = Vec::new();
    let mut t = 0.0;
    for chord in chords {
        for k in [0, 1, 2, 3, 2, 1] {
            let note = pluck(sr, midi_hz(chord[k]), 2.5, &mut rng);
            let g = 0.32 - 0.03 * k as f32;
            mix_in(&mut out, (t * sr) as usize, &note.iter().map(|x| x * g).collect::<Vec<_>>());
            t += step;
        }
    }
    // a strum: strings a few ms apart
    for (k, &n) in [45.0f32, 52.0, 57.0, 60.0, 64.0, 69.0].iter().enumerate() {
        let note = pluck(sr, midi_hz(n), 3.0, &mut rng);
        mix_in(&mut out, ((t + 0.012 * k as f32) * sr) as usize, &note.iter().map(|x| x * 0.22).collect::<Vec<_>>());
    }
    out
}

/// Two short stabs of a detuned-saw chord through a closing low-pass.
pub fn synth(sr: f32) -> Vec<f32> {
    let mut out = Vec::new();
    for (start, chord, len) in [(0.0, [57.0, 60.0, 64.0, 67.0], 0.9), (1.2, [53.0, 57.0, 60.0, 64.0], 0.9), (2.4, [55.0, 59.0, 62.0, 66.0], 1.6)] {
        let n = (len * sr) as usize;
        let mut voice = vec![0.0f32; n];
        for &note in &chord {
            for detune in [-0.08f32, 0.0, 0.08] {
                let hz = midi_hz(note + detune);
                let mut ph = (note * 0.37 + detune).fract();
                for x in voice.iter_mut() {
                    *x += 2.0 * ph - 1.0;
                    ph = (ph + hz / sr).fract();
                }
            }
        }
        // one-pole low-pass sweeping down, and a soft attack / release
        let mut lp = 0.0f32;
        for (i, x) in voice.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let cutoff = 300.0 + 5000.0 * (-t * 3.0).exp();
            let a = 1.0 - (-TAU * cutoff / sr).exp();
            lp += a * (*x - lp);
            let env = (t / 0.01).min(1.0) * ((len - t) / 0.08).clamp(0.0, 1.0);
            *x = lp * env * 0.045;
        }
        mix_in(&mut out, (start * sr) as usize, &voice);
    }
    out
}

/// Two bars of kick, snare and hats at 100 BPM.
pub fn drums(sr: f32) -> Vec<f32> {
    let mut rng = Rng(0x0BAD_5EED);
    let beat = 60.0 / 100.0;
    let mut out = Vec::new();
    let kick: Vec<f32> = (0..(0.35 * sr) as usize)
        .scan(0.0f32, |ph, i| {
            let t = i as f32 / sr;
            let hz = 45.0 + 120.0 * (-t * 30.0).exp();
            *ph += TAU * hz / sr;
            Some(ph.sin() * (-t * 9.0).exp() * 0.6)
        })
        .collect();
    let snare: Vec<f32> = (0..(0.25 * sr) as usize)
        .map(|i| {
            let t = i as f32 / sr;
            (0.6 * rng.next() + 0.4 * (TAU * 190.0 * t).sin()) * (-t * 18.0).exp() * 0.45
        })
        .collect();
    let mut hat_rng = Rng(0x00C0_FFEE);
    let mut hp = 0.0f32;
    let hat: Vec<f32> = (0..(0.06 * sr) as usize)
        .map(|i| {
            let t = i as f32 / sr;
            let x = hat_rng.next();
            let y = x - hp;
            hp = x;
            y * (-t * 70.0).exp() * 0.18
        })
        .collect();
    for bar in 0..2 {
        let b0 = bar as f32 * 4.0 * beat;
        for k in [0.0, 2.5] {
            mix_in(&mut out, ((b0 + k * beat) * sr) as usize, &kick);
        }
        for k in [1.0, 3.0] {
            mix_in(&mut out, ((b0 + k * beat) * sr) as usize, &snare);
        }
        for k in 0..8 {
            mix_in(&mut out, ((b0 + k as f32 * 0.5 * beat) * sr) as usize, &hat);
        }
    }
    out
}

/// A metronome: 8 beats at 120 BPM, starting at 0.25 s. Each beat is a short impulse (a vertical line
/// in the spectrogram) plus a decaying ping at 1 kHz, 1.5 kHz on the accented
/// first beat of each bar (a horizontal dash), so both time and pitch effects show.
pub fn clicks(sr: f32) -> Vec<f32> {
    let beat = (0.5 * sr) as usize;
    let ping_len = (0.08 * sr) as usize;
    let start = beat / 2;
    let mut out = vec![0.0f32; start + 8 * beat];
    for b in 0..8 {
        let at = start + b * beat;
        let hz = if b % 4 == 0 { 1500.0 } else { 1000.0 };
        out[at] += 0.8;
        out[at + 1] += 0.8;
        for i in 0..ping_len {
            let t = i as f32 / sr;
            out[at + i] += 0.4 * (-t / 0.015).exp() * (TAU * hz * t).sin();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_deterministic_bounded_and_end_in_silence() {
        for name in SOURCES {
            let a = source(name, 48_000.0, 10.0).unwrap();
            let b = source(name, 48_000.0, 10.0).unwrap();
            assert_eq!(a, b, "{name}");
            assert_eq!(a.len(), 480_000);
            let peak = a.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.1 && peak < 1.0, "{name}: peak {peak}");
            assert!(a[a.len() - 1000..].iter().all(|&x| x.abs() < 1e-3), "{name} ends silent");
        }
        assert!(source("kazoo", 48_000.0, 1.0).is_none());
    }
}
