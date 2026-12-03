//! The later image effects: Band displace, Gradient fold, Dither, Scanlines,
//! Stack, Stutter, Partials and Kaleidoscope. They are off at their defaults, run
//! only when in the rack, and are safe inside the feedback loop.
mod common;
use common::*;
use spectral_core::order::{DISPLACE, DITHER, FOLD, KALEIDO, PARTIALS, SCANLINES, STACK, STUTTER};
use spectral_core::{ChainOrder, SpectralProcessor, Uniforms};
use std::f32::consts::TAU;

const FS: f32 = 48_000.0;
const FFT: usize = 2048;

/// Run `signal`; return the audio and every output column.
fn run(u: &Uniforms, signal: &[f32]) -> (Vec<f32>, Vec<Vec<f32>>) {
    let mut p = SpectralProcessor::new(FFT, FS);
    let mut buf = signal.to_vec();
    let mut cols = Vec::new();
    p.process_block(&mut buf, u, &mut |_, o| cols.push(o.mag.clone()));
    (buf, cols)
}

/// The default rack plus `id`.
fn with(id: u8) -> ChainOrder {
    let mut c = ChainOrder::default();
    c.add(id);
    c
}

fn sine(hz: f32, secs: f32) -> Vec<f32> {
    (0..(secs * FS) as usize).map(|i| 0.5 * (TAU * hz * i as f32 / FS).sin()).collect()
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

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

#[test]
fn every_new_effect_is_off_at_its_defaults() {
    let s = noise(0.5);
    let (reference, _) = run(&Uniforms::default(), &s);
    for id in [DISPLACE, FOLD, DITHER, SCANLINES, STACK, STUTTER, PARTIALS, KALEIDO] {
        let (out, _) = run(&Uniforms { chain: with(id), ..Uniforms::default() }, &s);
        assert_eq!(out, reference, "unit {id} at its defaults must be the identity");
    }
}

#[test]
fn effects_outside_the_rack_do_nothing() {
    let s = noise(0.4);
    let (reference, _) = run(&Uniforms::default(), &s);
    let loud = Uniforms {
        disp_time: 400.0,
        fold: 4.0,
        dither: 1.0,
        scan: 1.0,
        stack_copies: 3.0,
        stut_repeats: 3.0,
        part_count: 4.0,
        kal_mix: 1.0,
        ..Uniforms::default()
    };
    let (out, _) = run(&loud, &s);
    assert_eq!(out, reference);
}

/// Time (s) when bin `k` first reaches within 12 dB of its maximum.
fn onset(cols: &[Vec<f32>], k: usize, fps: f32) -> f32 {
    let peak = cols.iter().map(|c| c[k]).fold(0.0, f32::max);
    cols.iter().position(|c| c[k] > peak * 0.25).unwrap() as f32 / fps
}

#[test]
fn displace_delays_each_band_by_its_shape() {
    let mut s = sine(1000.0, 0.15);
    s.resize((1.0 * FS) as usize, 0.0);
    let base = Uniforms { rt60: 0.1, chain: with(DISPLACE), ..Uniforms::default() };
    let (_, plain) = run(&base, &s);
    let fps = plain.len() as f32 / 1.0;
    let k = (1000.0 * FFT as f32 / FS).round() as usize;
    let t0 = onset(&plain, k, fps);
    // 1 kHz is band 4 of 8 on the log axis from 30 Hz to 24 kHz
    let up = 4.0 / 7.0;
    for (shape, frac) in [(1.0, up), (-1.0, 1.0 - up)] {
        let u = Uniforms { disp_time: 300.0, disp_bands: 8.0, disp_shape: shape, ..base };
        let (_, cols) = run(&u, &s);
        let delay = onset(&cols, k, fps) - t0;
        let want = 0.3 * frac;
        assert!((delay - want).abs() < 0.02, "shape {shape}: delay {delay:.3} s, want {want:.3} s");
    }
}

#[test]
fn fold_turns_a_loud_partial_down() {
    let s = sine(1000.0, 0.5);
    let k = (1000.0 * FFT as f32 / FS).round() as usize;
    let (_, plain) = run(&Uniforms { chain: with(FOLD), ..Uniforms::default() }, &s);
    let (_, folded) = run(&Uniforms { fold: 2.0, chain: with(FOLD), ..Uniforms::default() }, &s);
    let (a, b) = (plain.last().unwrap()[k], folded.last().unwrap()[k]);
    assert!(db(b / a) < -20.0, "a −6 dBFS partial folds far down: {:.1} dB", db(b / a));
}

#[test]
fn dither_quantizes_to_few_levels_and_keeps_the_level() {
    let s = noise(0.6);
    let u = Uniforms { rt60: 0.3, chain: with(DITHER), ..Uniforms::default() };
    let (plain, _) = run(&u, &s);
    let (out, cols) = run(&Uniforms { dither: 1.0, dither_levels: 2.0, ..u }, &s);
    for c in cols.iter().skip(10) {
        let mut levels: Vec<f32> = c.iter().copied().filter(|&m| m > 0.0).collect();
        levels.sort_by(f32::total_cmp);
        levels.dedup_by(|a, b| (*a - *b).abs() <= 1e-6 * b.abs());
        assert!(levels.len() <= 2, "{} levels", levels.len());
    }
    let skip = FFT * 2;
    let diff = db(rms(&out[skip..]) / rms(&plain[skip..]));
    assert!(diff.abs() < 1.5, "level changed by {diff:.2} dB");
}

#[test]
fn scanlines_notch_between_the_lines_and_scroll() {
    let s = noise(0.8);
    let base = Uniforms { scan_lines: 1.0, scan_width: 0.5, chain: with(SCANLINES), ..Uniforms::default() };
    let (_, plain) = run(&base, &s);
    let (_, lined) = run(&Uniforms { scan: 1.0, ..base }, &s);
    // 1289 Hz (bin 55) sits between lines, 1805 Hz (bin 77) on one, with one line per octave from 20 Hz
    let c = 20;
    assert!(lined[c][55] < 0.01 * plain[c][55]);
    assert!(lined[c][77] > 0.99 * plain[c][77]);
    let (_, moving) = run(&Uniforms { scan: 1.0, scan_rate: 2.0, ..base }, &s);
    let min = (5..moving.len()).map(|i| moving[i][77] / plain[i][77].max(1e-12)).fold(1.0, f32::min);
    assert!(min < 0.1, "scrolling lines sweep over bin 77 (min gain {min:.3})");
}

/// Level in dB of each half second of `x`.
fn per_half_second_db(x: &[f32]) -> Vec<f32> {
    x.chunks((FS / 2.0) as usize).map(|c| db(rms(c))).collect()
}

#[test]
fn the_new_effects_are_safe_in_the_loop() {
    let mut s = sine(800.0, 0.3);
    s.extend(noise(0.1));
    s.resize((3.0 * FS) as usize, 0.0);
    let fx = Uniforms {
        rt60: 1.5,
        damping: 0.0,
        disp_time: 250.0,
        disp_rate: 2.0,
        fold: 3.0,
        dither: 0.8,
        scan: 0.6,
        scan_rate: 1.0,
        stack_copies: 2.0,
        stack_interval: 7.0,
        stut_repeats: 2.0,
        stut_step: 3.0,
        part_count: 8.0,
        part_balance: 0.5,
        kal_mix: 0.5,
        kal_center_hz: 800.0,
        ..Uniforms::default()
    };
    let all = [DISPLACE, FOLD, DITHER, SCANLINES, STACK, STUTTER, PARTIALS, KALEIDO];
    let mut c = ChainOrder::with_rack(&all);
    let (plain, _) = run(&Uniforms { chain: c, ..fx }, &s);
    for id in all {
        c.set_in_loop(id, true);
    }
    let (looped, _) = run(&Uniforms { chain: c, ..fx }, &s);
    assert!(looped.iter().all(|x| x.is_finite()));
    let (p, l) = (per_half_second_db(&plain), per_half_second_db(&looped));
    // the tail still decays at least as fast as RT60 allows (60 dB in 1.5 s → 20 dB per half second)
    assert!(l[2] - l[5] >= 50.0, "plain {p:?}, looped {l:?}");
}

/// Energy of `x` within ±3% of `hz`.
fn band(x: &[f32], hz: f32) -> f32 {
    let s = power_spectrum(x);
    let bin = FS / x.len() as f32;
    s.iter().enumerate().filter(|(k, _)| (*k as f32 * bin - hz).abs() <= hz * 0.03).map(|(_, v)| v).sum()
}

fn steady(x: &[f32]) -> &[f32] {
    &x[(0.4 * FS) as usize..(0.9 * FS) as usize]
}

#[test]
fn stack_copies_sound_at_their_interval_and_level() {
    let s = sine(440.0, 1.0);
    let u = Uniforms { chain: with(STACK), stack_copies: 2.0, stack_interval: 12.0, stack_falloff_db: -6.0, ..Uniforms::default() };
    let (out, _) = run(&u, &s);
    let x = steady(&out);
    let (a, b, c) = (band(x, 440.0), band(x, 880.0), band(x, 1760.0));
    let (d1, d2) = (10.0 * (b / a).log10(), 10.0 * (c / a).log10());
    eprintln!("stack: copy 1 {d1:.2} dB, copy 2 {d2:.2} dB, clean {:.3}", share_at(x, FS, &[440.0, 880.0, 1760.0]));
    assert!((d1 + 6.0).abs() < 1.5, "copy 1 at {d1} dB");
    assert!((d2 + 12.0).abs() < 1.5, "copy 2 at {d2} dB");
    assert!(share_at(x, FS, &[440.0, 880.0, 1760.0]) > 0.95);
    // and an octave down
    let down = Uniforms { stack_copies: 1.0, stack_interval: -12.0, stack_falloff_db: 0.0, ..u };
    let (out, _) = run(&down, &sine(880.0, 1.0));
    let x = steady(&out);
    let d = 10.0 * (band(x, 440.0) / band(x, 880.0)).log10();
    eprintln!("stack down: {d:.2} dB, clean {:.3}", share_at(x, FS, &[440.0, 880.0]));
    assert!(d.abs() < 1.5, "the sub-octave copy at {d} dB");
    assert!(share_at(x, FS, &[440.0, 880.0]) > 0.95);
}

/// Level in dB of each 5 ms window of `x`.
fn env_db(x: &[f32]) -> Vec<f32> {
    x.chunks(240).map(|c| db(rms(c))).collect()
}

#[test]
fn stutter_repeats_a_slice() {
    // a burst inside the first (live) slice of the cycle; nothing after it
    let mut s = vec![0.0; (0.02 * FS) as usize];
    s.extend(sine(1000.0, 0.05));
    s.resize((1.0 * FS) as usize, 0.0);
    let u = Uniforms { chain: with(STUTTER), rt60: 0.05, stut_len_ms: 125.0, stut_repeats: 3.0, ..Uniforms::default() };
    let (out, _) = run(&u, &s);
    let runs = sounding(&out);
    let starts: Vec<f32> = runs.iter().map(|r| r.0 as f32 / FS).collect();
    eprintln!("stutter runs at {:?}", runs.iter().map(|r| (r.0 as f32 / FS, r.1 as f32 / FS)).collect::<Vec<_>>());
    assert_eq!(runs.len(), 4, "the burst and three repeats: {starts:?}");
    for w in starts.windows(2) {
        assert!((w[1] - w[0] - 0.125).abs() < 0.012, "repeats 125 ms apart: {starts:?}");
    }
    // pitched: the first repeat is an octave up
    let up = Uniforms { stut_step: 12.0, ..u };
    let (out, _) = run(&up, &s);
    let r = sounding(&out);
    assert!(r.len() >= 2, "{r:?}");
    let first = &out[r[1].0..r[1].1];
    let share = share_at(first, FS, &[2000.0]);
    eprintln!("stutter +12: share at 2 kHz {share:.3}");
    assert!(share > 0.8);
}

#[test]
fn the_stutter_gate_silences_the_rest_of_each_repeat() {
    let s = sine(700.0, 1.6);
    let quiet = |gate: f32| {
        let u = Uniforms { chain: with(STUTTER), rt60: 0.05, stut_len_ms: 200.0, stut_repeats: 1.0, stut_gate: gate, ..Uniforms::default() };
        let (out, _) = run(&u, &s);
        let e = env_db(&out[(0.4 * FS) as usize..(1.4 * FS) as usize]);
        let top = e.iter().cloned().fold(f32::MIN, f32::max);
        e.iter().filter(|&&v| v < top - 40.0).count() as f32 / e.len() as f32
    };
    let (open, half) = (quiet(1.0), quiet(0.5));
    eprintln!("stutter gate: {open:.2} of the time silent at Gate 100%, {half:.2} at 50%");
    // half of every other slice (a quarter of the time), less the window's overlap at each edge
    assert!(open < 0.02, "{open}");
    assert!((0.12..0.3).contains(&half), "{half}");
}

#[test]
fn partials_split_the_tone_from_the_noise() {
    let tone = sine(1000.0, 1.0);
    let s: Vec<f32> = tone.iter().zip(noise(1.0)).map(|(a, b)| a + 0.3 * b).collect();
    let base = Uniforms { chain: with(PARTIALS), part_count: 1.0, ..Uniforms::default() };
    let (dry, _) = run(&Uniforms { chain: with(PARTIALS), ..Uniforms::default() }, &s);
    let (tonal, _) = run(&Uniforms { part_balance: 1.0, ..base }, &s);
    let (noisy, _) = run(&Uniforms { part_balance: -1.0, ..base }, &s);
    let (d, t, n) = (steady(&dry), steady(&tonal), steady(&noisy));
    let share = share_at(t, FS, &[1000.0]);
    let removed = 10.0 * (band(d, 1000.0) / band(n, 1000.0)).log10();
    let rest = |x: &[f32]| power_spectrum(x).iter().sum::<f32>() - band(x, 1000.0);
    let noise_change = 10.0 * (rest(n) / rest(d)).log10();
    eprintln!("partials: tonal share {share:.3}, tone removed {removed:.1} dB, noise {noise_change:+.2} dB");
    assert!(share > 0.95);
    assert!(removed > 30.0);
    assert!(noise_change.abs() < 2.0);
    // a chord with Count 1 keeps the loudest note
    let chord: Vec<f32> = sine(500.0, 1.0)
        .iter()
        .zip(sine(700.0, 1.0))
        .zip(sine(1100.0, 1.0))
        .map(|((a, b), c)| a + 0.5 * b + 0.3 * c)
        .collect();
    let (one, _) = run(&Uniforms { part_balance: 1.0, ..base }, &chord);
    let share = share_at(steady(&one), FS, &[500.0]);
    eprintln!("partials: chord, Count 1 keeps {share:.3} at the loudest note");
    assert!(share > 0.9);
}

#[test]
fn kaleidoscope_tiles_a_band_up_and_down() {
    let s = sine(500.0, 1.0);
    let u = Uniforms { chain: with(KALEIDO), kal_mix: 1.0, kal_center_hz: 500.0, kal_width: 1.0, ..Uniforms::default() };
    let (out, _) = run(&u, &s);
    let x = steady(&out);
    let at = |hz| 10.0 * (band(x, hz) / band(x, 500.0)).log10();
    let tiles = [125.0, 250.0, 1000.0, 2000.0, 4000.0];
    let share = share_at(x, FS, &[31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]);
    eprintln!("kaleidoscope: {:?} dB, share {share:.3}", tiles.map(at));
    for hz in tiles {
        assert!(at(hz) > -12.0, "a tile at {hz} Hz: {} dB", at(hz));
    }
    assert!(share > 0.95);
}
