//! Deterministic test instruments for demos, screenshots and listening tests:
//! a plucked guitar (Karplus-Strong), detuned-saw synth stabs, a drum loop, a
//! metronome click track, and for the sample gallery a piano, a string pad, FM
//! bells, a bass line, a sung vowel line and a square-wave arpeggio.
//! All synthesized, so the repository ships no third-party audio.

use std::f32::consts::TAU;

/// The demo sources by name.
pub const SOURCES: [&str; 10] = ["guitar", "synth", "drums", "clicks", "piano", "pad", "bells", "bass", "voice", "arp"];

/// `seconds` of the named source at `sr`, played then followed by silence so
/// tails are audible. `None` for an unknown name.
pub fn source(name: &str, sr: f32, seconds: f32) -> Option<Vec<f32>> {
    let len = (seconds * sr) as usize;
    let mut v = match name {
        "guitar" => guitar(sr),
        "synth" => synth(sr),
        "drums" => drums(sr),
        "clicks" => clicks(sr),
        "piano" => piano(sr),
        "pad" => pad(sr),
        "bells" => bells(sr),
        "bass" => bass(sr),
        "voice" => voice(sr),
        "arp" => arp(sr),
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

/// One piano-like note: slightly stretched partials, the higher ones dying faster, a soft hammer.
fn piano_note(sr: f32, note: f32, secs: f32, vel: f32) -> Vec<f32> {
    let f0 = midi_hz(note);
    let n = (secs * sr) as usize;
    let mut out = vec![0.0f32; n];
    for k in 1..=12usize {
        let kf = k as f32;
        let hz = f0 * kf * (1.0 + 0.0004 * kf * kf).sqrt();
        if hz > 0.45 * sr {
            break;
        }
        let amp = vel / kf.powf(1.1);
        let decay = 0.6 + 0.35 * kf * (f0 / 260.0).sqrt();
        let w = TAU * hz / sr;
        for (i, x) in out.iter_mut().enumerate() {
            let t = i as f32 / sr;
            *x += amp * (w * i as f32).sin() * (-t * decay).exp();
        }
    }
    let fade = (0.15 * sr) as usize;
    for (i, x) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        *x *= (t / 0.004).min(1.0) * ((n - i).min(fade) as f32 / fade as f32);
    }
    out
}

/// A slow piano phrase: a C – Am – F – G progression, left-hand chords under a melody.
pub fn piano(sr: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let chords: [[f32; 3]; 4] = [[48.0, 55.0, 64.0], [45.0, 52.0, 60.0], [41.0, 48.0, 57.0], [43.0, 50.0, 59.0]];
    let melody = [76.0f32, 74.0, 72.0, 74.0, 76.0, 76.0, 77.0, 79.0];
    for (c, chord) in chords.iter().enumerate() {
        let t0 = c as f32 * 1.2;
        for &n in chord {
            mix_in(&mut out, (t0 * sr) as usize, &piano_note(sr, n, 2.2, 0.07));
        }
        for m in 0..2 {
            let t = t0 + m as f32 * 0.6;
            mix_in(&mut out, (t * sr) as usize, &piano_note(sr, melody[c * 2 + m], 1.4, 0.11));
        }
    }
    out
}

/// A string pad: two slow-swelling detuned-saw chords through a gentle low-pass.
pub fn pad(sr: f32) -> Vec<f32> {
    let mut out = Vec::new();
    for (start, chord, len) in [(0.0, [50.0, 57.0, 62.0, 65.0, 69.0], 2.6), (2.4, [46.0, 53.0, 58.0, 62.0, 65.0], 2.8)] {
        let n = (len * sr) as usize;
        let mut voice = vec![0.0f32; n];
        for (j, &note) in chord.iter().enumerate() {
            for detune in [-0.12f32, -0.04, 0.05, 0.11] {
                let hz = midi_hz(note + detune);
                let mut ph = (j as f32 * 0.29 + detune * 3.0).fract().abs();
                for (i, x) in voice.iter_mut().enumerate() {
                    // a slow vibrato, out of step between voices
                    let vib = 1.0 + 0.002 * (TAU * (4.8 + detune) * i as f32 / sr).sin();
                    *x += 2.0 * ph - 1.0;
                    ph = (ph + hz * vib / sr).fract();
                }
            }
        }
        let (mut lp1, mut lp2) = (0.0f32, 0.0f32);
        let a = 1.0 - (-TAU * 1800.0 / sr).exp();
        for (i, x) in voice.iter_mut().enumerate() {
            let t = i as f32 / sr;
            lp1 += a * (*x - lp1);
            lp2 += a * (lp1 - lp2);
            let env = (t / 0.7).min(1.0) * ((len - t) / 0.6).clamp(0.0, 1.0);
            *x = lp2 * env * 0.018;
        }
        mix_in(&mut out, (start * sr) as usize, &voice);
    }
    out
}

/// FM bells: a pentatonic tune, carrier to modulator 1 : 3.5, the brightness dying with the ring.
pub fn bells(sr: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let tune = [(0.0f32, 79.0f32), (0.4, 84.0), (0.8, 81.0), (1.2, 76.0), (1.8, 79.0), (2.2, 74.0), (2.6, 72.0), (3.2, 84.0)];
    for &(t0, note) in &tune {
        let f = midi_hz(note);
        let len = 2.2;
        let n = (len * sr) as usize;
        let tone: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let index = 4.0 * (-t * 2.5).exp();
                let m = (TAU * 3.5 * f * t).sin() * index;
                let fade = ((len - t) / 0.2).clamp(0.0, 1.0);
                (TAU * f * t + m).sin() * (-t * 2.2).exp() * (t / 0.002).min(1.0) * fade * 0.16
            })
            .collect();
        mix_in(&mut out, (t0 * sr) as usize, &tone);
    }
    out
}

/// A bass line in eighths at 110 BPM: a saw through a low-pass that snaps shut on every note.
pub fn bass(sr: f32) -> Vec<f32> {
    let line = [33.0f32, 33.0, 45.0, 33.0, 36.0, 36.0, 48.0, 38.0, 29.0, 29.0, 41.0, 29.0, 31.0, 31.0, 43.0, 35.0];
    let eighth = 60.0 / 110.0 / 2.0;
    let mut out = Vec::new();
    for (k, &note) in line.iter().enumerate() {
        let hz = midi_hz(note);
        let len = eighth * 0.9;
        let n = (len * sr) as usize;
        let (mut ph, mut lp1, mut lp2) = (0.0f32, 0.0f32, 0.0f32);
        let tone: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let cutoff = 180.0 + 2200.0 * (-t * 14.0).exp();
                let a = 1.0 - (-TAU * cutoff / sr).exp();
                let x = 2.0 * ph - 1.0;
                ph = (ph + hz / sr).fract();
                lp1 += a * (x - lp1);
                lp2 += a * (lp1 - lp2);
                lp2 * (t / 0.003).min(1.0) * ((len - t) / 0.02).clamp(0.0, 1.0) * 0.4
            })
            .collect();
        mix_in(&mut out, (k as f32 * eighth * sr) as usize, &tone);
    }
    out
}

/// A sung line: a glottal pulse with vibrato through three formants that glide between vowels.
pub fn voice(sr: f32) -> Vec<f32> {
    // (start, length, note, vowel)
    let notes = [(0.0f32, 0.9f32, 57.0f32, 0usize), (0.9, 0.6, 60.0, 1), (1.5, 0.6, 62.0, 2), (2.1, 1.2, 64.0, 3), (3.4, 1.4, 60.0, 0)];
    // formant frequencies of "a", "e", "i", "o"
    const VOWELS: [[f32; 3]; 4] = [[800.0, 1150.0, 2900.0], [400.0, 1700.0, 2600.0], [300.0, 2300.0, 3000.0], [450.0, 800.0, 2830.0]];
    let mut out = Vec::new();
    let mut rng = Rng(0x5EED_0F0A);
    for &(t0, len, note, vowel) in &notes {
        let n = (len * sr) as usize;
        let from = VOWELS[vowel];
        let to = VOWELS[(vowel + 1) % 4];
        let mut ph = 0.0f32;
        // three two-pole resonators
        let mut st = [[0.0f32; 2]; 3];
        let tone: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let vib = 1.0 + 0.012 * (TAU * 5.5 * t).sin() * (t / 0.3).min(1.0);
                let hz = midi_hz(note) * vib;
                ph += hz / sr;
                let pulse = if ph >= 1.0 {
                    ph -= 1.0;
                    1.0
                } else {
                    0.0
                };
                let src = pulse + 0.02 * rng.next();
                let glide = (t / len).min(1.0) * 0.4;
                let mut y = 0.0;
                for (f, s) in st.iter_mut().enumerate() {
                    let fc = from[f] + (to[f] - from[f]) * glide;
                    let r = (-std::f32::consts::PI * (60.0 + 20.0 * f as f32) / sr).exp();
                    let c = 2.0 * r * (TAU * fc / sr).cos();
                    let out = src + c * s[0] - r * r * s[1];
                    s[1] = s[0];
                    s[0] = out;
                    y += out * [1.0, 0.6, 0.25][f] * (1.0 - r);
                }
                y * (t / 0.05).min(1.0) * ((len - t) / 0.08).clamp(0.0, 1.0) * 0.9
            })
            .collect();
        mix_in(&mut out, (t0 * sr) as usize, &tone);
    }
    out
}

/// A square-wave arpeggio in sixteenths at 120 BPM, plucky and a little bright.
pub fn arp(sr: f32) -> Vec<f32> {
    let chords: [[f32; 4]; 4] = [[57.0, 60.0, 64.0, 69.0], [53.0, 57.0, 60.0, 65.0], [55.0, 59.0, 62.0, 67.0], [52.0, 56.0, 59.0, 64.0]];
    let six = 60.0 / 120.0 / 4.0;
    let mut out = Vec::new();
    let mut k = 0;
    for chord in chords {
        for step in [0usize, 1, 2, 3, 2, 1, 2, 3] {
            let hz = midi_hz(chord[step] + 12.0);
            let len = six * 1.6;
            let n = (len * sr) as usize;
            let mut ph = 0.0f32;
            let tone: Vec<f32> = (0..n)
                .map(|i| {
                    let t = i as f32 / sr;
                    let x = if ph < 0.5 { 1.0 } else { -1.0 };
                    ph = (ph + hz / sr).fract();
                    x * (-t * 9.0).exp() * (t / 0.002).min(1.0) * ((len - t) / 0.01).clamp(0.0, 1.0) * 0.12
                })
                .collect();
            mix_in(&mut out, (k as f32 * six * sr) as usize, &tone);
            k += 1;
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
