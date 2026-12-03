//! The second set of image effects: Band displace, Gradient fold, Dither and
//! Scanlines. They are off at their defaults, run only when in the rack, and are
//! safe inside the feedback loop.
mod common;
use common::*;
use spectral_core::order::{DISPLACE, DITHER, FOLD, SCANLINES};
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
    for id in [DISPLACE, FOLD, DITHER, SCANLINES] {
        let (out, _) = run(&Uniforms { chain: with(id), ..Uniforms::default() }, &s);
        assert_eq!(out, reference, "unit {id} at its defaults must be the identity");
    }
}

#[test]
fn effects_outside_the_rack_do_nothing() {
    let s = noise(0.4);
    let (reference, _) = run(&Uniforms::default(), &s);
    let loud = Uniforms { disp_time: 400.0, fold: 4.0, dither: 1.0, scan: 1.0, ..Uniforms::default() };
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
        ..Uniforms::default()
    };
    let mut c = ChainOrder::with_rack(&[DISPLACE, FOLD, DITHER, SCANLINES]);
    let (plain, _) = run(&Uniforms { chain: c, ..fx }, &s);
    for id in [DISPLACE, FOLD, DITHER, SCANLINES] {
        c.set_in_loop(id, true);
    }
    let (looped, _) = run(&Uniforms { chain: c, ..fx }, &s);
    assert!(looped.iter().all(|x| x.is_finite()));
    let (p, l) = (per_half_second_db(&plain), per_half_second_db(&looped));
    // the tail still decays at least as fast as RT60 allows (60 dB in 1.5 s → 20 dB per half second)
    assert!(l[2] - l[5] >= 50.0, "plain {p:?}, looped {l:?}");
}
