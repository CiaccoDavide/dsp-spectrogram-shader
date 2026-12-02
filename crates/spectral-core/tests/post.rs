//! Post-processing kernels: each visual effect does what it says, and none can blow up.
mod common;
use common::*;
use spectral_core::{SpectralProcessor, Uniforms};
use std::f32::consts::TAU;

const FS: f32 = 48_000.0;
const FFT: usize = 2048;

/// Run a signal through the default chain and return (audio out, last output column).
fn run(u: &Uniforms, signal: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let mut p = SpectralProcessor::new(FFT, FS);
    let mut buf = signal.to_vec();
    let mut last = Vec::new();
    p.process_block(&mut buf, u, &mut |_, o| {
        last.clear();
        last.extend_from_slice(&o.mag);
    });
    (buf, last)
}

fn sine(hz: f32, secs: f32) -> Vec<f32> {
    (0..(secs * FS) as usize).map(|i| 0.5 * (TAU * hz * i as f32 / FS).sin()).collect()
}

fn hz_to_bin(hz: f32) -> f32 {
    hz * FFT as f32 / FS
}

fn peak_bin(m: &[f32]) -> usize {
    m.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0
}

/// A dry-only chain (very short decay), so only the post effect is measured.
fn dry() -> Uniforms {
    Uniforms { rt60: 0.02, damping: 0.0, ..Uniforms::default() }
}

fn bins_above(m: &[f32], frac: f32) -> usize {
    let pk = m.iter().cloned().fold(0.0, f32::max);
    m.iter().filter(|&&x| x > pk * frac).count()
}

#[test]
fn glow_spreads_a_halo_around_loud_peaks() {
    let s = sine(1000.0, 0.5);
    let (_, plain) = run(&dry(), &s);
    let (_, glow) = run(&Uniforms { glow: 1.0, glow_threshold_db: -40.0, glow_size: 0.5, ..dry() }, &s);
    assert!(bins_above(&glow, 0.01) > 4 * bins_above(&plain, 0.01));
}

#[test]
fn glow_ignores_signal_below_threshold() {
    let quiet: Vec<f32> = sine(1000.0, 0.5).iter().map(|x| x * 0.001).collect(); // about -66 dBFS
    let (_, plain) = run(&dry(), &quiet);
    let (_, glow) = run(&Uniforms { glow: 1.0, glow_threshold_db: -30.0, ..dry() }, &quiet);
    for (a, b) in plain.iter().zip(&glow) {
        assert!((a - b).abs() <= 1e-6 * a.max(1.0));
    }
}

#[test]
fn contrast_and_sharpen_raise_peak_to_mean() {
    let mut n = Noise::new(5);
    let sig: Vec<f32> = sine(800.0, 0.5).iter().map(|x| x * 0.3 + 0.2 * n.next()).collect();
    let ratio = |m: &[f32]| {
        let pk = m.iter().cloned().fold(0.0, f32::max);
        pk / (m.iter().sum::<f32>() / m.len() as f32)
    };
    let (_, plain) = run(&dry(), &sig);
    let (_, con) = run(&Uniforms { contrast: 0.7, ..dry() }, &sig);
    let (_, sharp) = run(&Uniforms { sharpen: 1.0, ..dry() }, &sig);
    let (_, flat) = run(&Uniforms { contrast: -0.7, ..dry() }, &sig);
    assert!(ratio(&con) > 2.0 * ratio(&plain));
    assert!(ratio(&sharp) > ratio(&plain));
    assert!(ratio(&flat) < 0.5 * ratio(&plain));
}

#[test]
fn pixelate_freq_makes_flat_blocks() {
    let mut n = Noise::new(9);
    let sig: Vec<f32> = (0..24_000).map(|_| n.next() * 0.3).collect();
    let (_, px) = run(&Uniforms { pixel_freq: 16.0, ..dry() }, &sig);
    for block in px.chunks(16) {
        assert!(block.iter().all(|&x| (x - block[0]).abs() <= 1e-4 * block[0].max(1e-9)));
    }
}

#[test]
fn pixelate_time_holds_columns_for_the_same_milliseconds_in_any_mode() {
    // hold for 4 classic frames (hop 512 at 48 kHz = 42.7 ms), and in low-delay mode
    // (hop 64) the same time is 32 frames
    let ms = 4.0 * 512.0 / 48.0;
    for (delay, hop) in [(FFT, 512usize), (128, 64)] {
        let mut p = SpectralProcessor::new(FFT, FS);
        p.set_delay_now(delay);
        let mut n = Noise::new(2);
        let mut buf: Vec<f32> = (0..48_000).map(|_| n.next() * 0.3).collect();
        let mut cols: Vec<Vec<f32>> = Vec::new();
        p.process_block(&mut buf, &Uniforms { pixel_time: ms, ..dry() }, &mut |_, o| cols.push(o.mag.clone()));
        let frames_per_hold = (ms / (1000.0 * hop as f32 / FS)).round() as usize;
        let identical = cols.windows(2).filter(|w| w[0] == w[1]).count();
        let expected = cols.len() * (frames_per_hold - 1) / frames_per_hold;
        assert!((identical as i64 - expected as i64).abs() <= 2, "hop {hop}: {identical} vs {expected}");
    }
}

#[test]
fn posterize_limits_distinct_levels() {
    let mut n = Noise::new(4);
    let sig: Vec<f32> = (0..24_000).map(|_| n.next() * 0.3).collect();
    let (_, post) = run(&Uniforms { posterize: 1.0, ..dry() }, &sig);
    let mut levels: Vec<i32> = post.iter().filter(|&&m| m > 0.0).map(|m| (m.log2() * 100.0).round() as i32).collect();
    levels.sort();
    levels.dedup();
    assert!(levels.len() <= 3, "{} levels", levels.len());
}

#[test]
fn edges_remove_sustain_keep_attacks() {
    let s = sine(600.0, 1.0);
    let (out, _) = run(&Uniforms { edges: 1.0, ..dry() }, &s);
    let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    let attack = rms(&out[FFT..FFT + 4096]);
    let sustain = rms(&out[30_000..40_000]);
    assert!(attack > 10.0 * sustain, "attack {attack}, sustain {sustain}");
}

#[test]
fn mirror_reflects_around_pivot() {
    // 500 Hz mirrored (log) around 1 kHz -> 2 kHz
    let s = sine(500.0, 0.5);
    let (_, m) = run(&Uniforms { mirror: 1.0, mirror_hz: 1000.0, ..dry() }, &s);
    let k = peak_bin(&m) as f32;
    assert!((k - hz_to_bin(2000.0)).abs() <= 2.0, "peak at bin {k}");
}

#[test]
fn warp_stretches_partials_and_keeps_1khz() {
    let s1 = sine(1000.0, 0.5);
    let (_, w1) = run(&Uniforms { warp: 1.0, ..dry() }, &s1);
    assert!((peak_bin(&w1) as f32 - hz_to_bin(1000.0)).abs() <= 1.5);
    // warp = 1 -> exponent 2: 2 kHz -> 4 kHz
    let s2 = sine(2000.0, 0.5);
    let (out, w2) = run(&Uniforms { warp: 1.0, ..dry() }, &s2);
    assert!((peak_bin(&w2) as f32 - hz_to_bin(4000.0)).abs() <= 3.0, "peak {}", peak_bin(&w2));
    // the warped sine is a sine at the new frequency, not noise: check zero crossings
    let tail = &out[12_000..24_000];
    let crossings = tail.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32;
    let hz = crossings / (tail.len() as f32 / FS);
    assert!((hz - 4000.0).abs() < 60.0, "{hz} Hz");
}

#[test]
fn everything_on_stays_bounded() {
    let u = Uniforms {
        rt60: 30.0,
        smear: 0.5,
        shimmer: 1.0,
        glide: 6.0,
        glow: 1.0,
        glow_threshold_db: -60.0,
        glow_size: 1.0,
        sharpen: 1.0,
        contrast: -1.0,
        pixel_freq: 8.0,
        pixel_time: 3.0,
        posterize: 0.5,
        edges: 0.5,
        mirror: 0.5,
        warp: -0.5,
        wobble: 1.0,
        wobble_hz: 4.0,
        ..Uniforms::default()
    };
    let mut p = SpectralProcessor::new(FFT, FS);
    let mut n = Noise::new(8);
    let mut buf = vec![0.0f32; 4800];
    let mut peak = 0.0f32;
    for _ in 0..200 {
        buf.iter_mut().for_each(|s| *s = n.next() * 0.5);
        p.process_block(&mut buf, &u, &mut |_, _| {});
        for &s in &buf {
            assert!(s.is_finite());
            peak = peak.max(s.abs());
        }
    }
    // post effects can add gain (bloom), but the loop itself can't run away
    assert!(peak < 50.0, "peak {peak}");
}
