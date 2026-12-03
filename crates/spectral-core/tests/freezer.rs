//! Auto Freeze: off is the identity, a grabbed band keeps ringing at its
//! pitch and falls 60 dB over Decay, tuning moves it onto the scale, and a busy
//! freezer never holds more than its pool.
mod common;
use common::{loudest, share_at};
use spectral_core::scale::Key;
use spectral_core::spider::SLOTS;
use spectral_core::{SpectralProcessor, SpiderParams, SpiderTrace, Uniforms};
use std::f32::consts::TAU;

const FS: f32 = 48_000.0;

fn run(fft: usize, u: &Uniforms, signal: &[f32]) -> (Vec<f32>, Vec<Vec<f32>>, Vec<SpiderTrace>) {
    let mut p = SpectralProcessor::new(fft, FS);
    let mut buf = signal.to_vec();
    let mut cols = Vec::new();
    let mut traces = Vec::new();
    for chunk in buf.chunks_mut(256) {
        p.process_block(chunk, u, &mut |_, o| cols.push(o.mag.clone()));
        traces.push(p.freezer_trace());
    }
    (buf, cols, traces)
}

fn sine(hz: f32, from: f32, to: f32, secs: f32) -> Vec<f32> {
    (0..(secs * FS) as usize)
        .map(|i| {
            let t = i as f32 / FS;
            if (from..to).contains(&t) {
                0.5 * (TAU * hz * t).sin()
            } else {
                0.0
            }
        })
        .collect()
}

fn noise(secs: f32) -> Vec<f32> {
    let mut x = 0x1234_5678u32;
    (0..(secs * FS) as usize)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x as f32 / u32::MAX as f32 - 0.5) * 0.5
        })
        .collect()
}

fn bin(hz: f32, fft: usize) -> usize {
    (hz * fft as f32 / FS).round() as usize
}

/// One still arm over 1 kHz, grabbing 150 ms, 4 semitones tall, once a second.
fn hold(decay: f32) -> SpiderParams {
    SpiderParams { on: true, level: 1.0, rate: 1.0, roam: 0.0, arms: (1.0, 1.0), width_ms: (150.0, 150.0), height_st: (4.0, 4.0), decay, ..SpiderParams::default() }
}

/// A tonal hold: no diffusion, a short reverb.
fn base(freezer: SpiderParams) -> Uniforms {
    Uniforms { rt60: 0.1, diffusion: 0.0, freezer, ..Uniforms::default() }
}

/// Frequency of `audio` between `a` and `b` seconds, from its zero crossings.
fn pitch(audio: &[f32], a: f32, b: f32) -> f32 {
    let s = &audio[(a * FS) as usize..(b * FS) as usize];
    let crossings = s.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    crossings as f32 / 2.0 / (b - a)
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

#[test]
fn off_is_the_identity() {
    let s = noise(1.5);
    let (reference, _, traces) = run(2048, &Uniforms::default(), &s);
    assert!(traces.iter().all(|t| !t.on && t.held_count == 0));
    let loud = SpiderParams { rate: 8.0, arms: (8.0, 8.0), tune: 1.0, ..hold(10.0) };
    for p in [SpiderParams { on: false, ..loud }, SpiderParams { level: 0.0, ..loud }] {
        let (out, _, _) = run(2048, &Uniforms { freezer: p, ..Uniforms::default() }, &s);
        assert_eq!(out, reference);
    }
}

#[test]
fn a_held_band_rings_at_its_pitch_and_decays_over_decay() {
    let secs = 2.0;
    let decay = 2.0;
    let s = sine(1000.0, 0.5, 1.05, secs);
    for fft in [1024, 4096] {
        let (out, cols, traces) = run(fft, &base(hold(decay)), &s);
        let (dry_out, dry, _) = run(fft, &base(SpiderParams::default()), &s);
        let fps = cols.len() as f32 / secs;
        let at = |t: f32| (t * fps) as usize;
        let k = bin(1000.0, fft);
        // after the burst and its reverb are gone, the band is still there
        let late = &cols[at(1.4)..at(1.9)];
        assert!(dry[at(1.4)][k] < 1e-3 * dry[at(0.9)][k], "fft {fft}: the dry tail should be gone");
        assert!(late[0][k] > 0.1 * dry[at(0.9)][k], "fft {fft}: held level {} vs dry {}", late[0][k], dry[at(0.9)][k]);
        for c in late {
            let peak = (0..c.len()).max_by(|&a, &b| c[a].total_cmp(&c[b])).unwrap();
            assert!(peak.abs_diff(k) <= 1, "fft {fft}: peak bin {peak}, want {k}");
            // nothing outside the 4-semitone band (2 kHz and 500 Hz stay as dry as they were)
            for f in [500.0, 2000.0] {
                assert!(c[bin(f, fft)] < 1e-3 * c[k], "fft {fft}: energy at {f} Hz");
            }
        }
        let hz = pitch(&out, 1.4, 1.9);
        assert!((hz - 1000.0).abs() < 4.0, "fft {fft}: the hold sounds at {hz} Hz");
        assert!(pitch(&dry_out, 1.4, 1.9) < 1.0 || dry_out[(1.4 * FS) as usize..].iter().all(|x| x.abs() < 1e-3));
        // 60 dB over `decay`: measure the slope between two points after the fade-in
        let (t0, t1) = (1.3, 1.9);
        let slope = (db(cols[at(t1)][k]) - db(cols[at(t0)][k])) / (t1 - t0);
        let rt60 = -60.0 / slope;
        assert!((rt60 - decay).abs() < 0.15 * decay, "fft {fft}: RT60 {rt60:.2} s, want {decay} s");
        assert!(traces.iter().any(|t| t.held_count == 1 && (t.held[0].hz_lo..t.held[0].hz_hi).contains(&1000.0)));
    }
}

#[test]
fn tuning_moves_the_hold_onto_the_scale() {
    let secs = 2.0;
    let s = sine(1030.0, 0.5, 1.05, secs);
    let c_major = Key { root: 0, scale: 1 };
    let hz = |tune: f32| {
        let u = Uniforms { scale: c_major, ..base(SpiderParams { tune, ..hold(6.0) }) };
        let (out, _, _) = run(2048, &u, &s);
        pitch(&out, 1.3, 1.9)
    };
    let (raw, tuned) = (hz(0.0), hz(1.0));
    assert!((raw - 1030.0).abs() < 4.0, "untuned at {raw} Hz");
    assert!((tuned - 1046.5).abs() < 4.0, "tuned to C6 at {tuned} Hz");
}

#[test]
fn a_busy_freezer_stays_within_its_pool_and_bounded() {
    let secs = 20.0;
    let p = SpiderParams { rate: 8.0, roam: 1.0, arms: (8.0, 8.0), width_ms: (10.0, 500.0), height_st: (12.0, 24.0), decay: 30.0, blur_freq: 1.0, tune: 0.5, ..hold(30.0) };
    for blend in [spectral_core::SpiderBlend::Add, spectral_core::SpiderBlend::Replace] {
        let (out, _, traces) = run(2048, &Uniforms { freezer: SpiderParams { blend, ..p }, ..Uniforms::default() }, &noise(secs));
        assert!(out.iter().all(|x| x.is_finite()));
        assert!(traces.iter().all(|t| t.held_count as usize <= SLOTS));
        assert!(traces.iter().any(|t| t.held_count as usize == SLOTS), "the pool fills");
        let rms = |a: f32, b: f32| {
            let s = &out[(a * FS) as usize..(b * FS) as usize];
            (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
        };
        let (early, late) = (rms(3.0, 6.0), rms(16.0, 20.0));
        assert!(late < 2.0 * early, "{blend:?}: the level keeps growing: {early} → {late}");
    }
}

#[test]
fn a_hold_sounds_as_loud_and_as_pitched_as_it_looks() {
    // a held band, against the source it was taken from: in the picture and in the audio
    for parts in [&[1000.0f32][..], &[1000.0, 1070.0, 1150.0][..]] {
        for diffusion in [0.0, 0.35] {
            let fft = 4096;
            let secs = 2.4;
            let s: Vec<f32> = (0..(secs * FS) as usize)
                .map(|i| {
                    let t = i as f32 / FS;
                    if (0.5..1.05).contains(&t) {
                        parts.iter().map(|h| (TAU * h * t).sin()).sum::<f32>() * 0.5 / parts.len() as f32
                    } else {
                        0.0
                    }
                })
                .collect();
            let u = Uniforms { diffusion, ..base(SpiderParams { height_st: (6.0, 6.0), ..hold(20.0) }) };
            let mut p = SpectralProcessor::new(fft, FS);
            p.set_delay_now(fft);
            let mut out = s.clone();
            let mut cols = Vec::new();
            for chunk in out.chunks_mut(256) {
                p.process_block(chunk, &u, &mut |_, o| cols.push(o.mag.clone()));
            }
            let fps = cols.len() as f32 / secs;
            let lead = fft as f32 / FS;
            let level = |t: f32| cols[((t - lead) * fps) as usize].iter().map(|m| m * m).sum::<f32>().sqrt();
            let drawn = db(level(2.0)) - db(level(0.9));
            let (src, held) = (&out[(0.85 * FS) as usize..(0.95 * FS) as usize], &out[(1.9 * FS) as usize..(2.1 * FS) as usize]);
            let heard = db(loudest(held)) - db(loudest(src));
            let clean = share_at(held, FS, parts);
            let what = format!("{} partial(s), diffusion {diffusion}", parts.len());
            assert!((heard - drawn).abs() < 1.0, "{what}: heard {heard:+.1} dB, drawn {drawn:+.1} dB");
            assert!(clean > 0.95, "{what}: only {clean:.2} of the hold is at its pitch");
        }
    }
}
