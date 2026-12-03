//! The post units run in the order `Uniforms.chain` sets, can be switched off,
//! and (experimental) can run inside the feedback loop without running away.
mod common;
use common::*;
use spectral_core::order::{GEOMETRY, GLOW, PIXELATE, POSTERIZE};
use spectral_core::{ChainOrder, SpectralProcessor, Uniforms};
use std::f32::consts::TAU;

const FS: f32 = 48_000.0;
const FFT: usize = 2048;

/// Run `signal` through the default chain; return the audio and every output column.
fn run(u: &Uniforms, signal: &[f32]) -> (Vec<f32>, Vec<Vec<f32>>) {
    let mut p = SpectralProcessor::new(FFT, FS);
    let mut buf = signal.to_vec();
    let mut cols = Vec::new();
    p.process_block(&mut buf, u, &mut |_, o| cols.push(o.mag.clone()));
    (buf, cols)
}

fn sine(hz: f32, secs: f32) -> Vec<f32> {
    (0..(secs * FS) as usize).map(|i| 0.5 * (TAU * hz * i as f32 / FS).sin()).collect()
}

/// A burst followed by silence.
fn burst(hz: f32, on: f32, total: f32) -> Vec<f32> {
    let mut s = sine(hz, on);
    s.resize((total * FS) as usize, 0.0);
    s
}

fn order(ids: [u8; 6]) -> ChainOrder {
    ChainOrder::with_rack(&ids)
}

fn diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
}

fn peak_bin(m: &[f32]) -> usize {
    m.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

#[test]
fn with_every_unit_idle_the_order_and_placement_do_not_matter() {
    let s = sine(440.0, 0.5);
    let (reference, _) = run(&Uniforms::default(), &s);
    let mut c = order([5, 3, 1, 4, 0, 2]);
    c.set_in_loop(GLOW, true);
    c.set_in_loop(POSTERIZE, true);
    let (other, _) = run(&Uniforms { chain: c, ..Uniforms::default() }, &s);
    assert_eq!(reference, other);
}

#[test]
fn order_matters() {
    let s = sine(1000.0, 0.5);
    let fx = Uniforms { glow: 1.0, glow_threshold_db: -50.0, glow_size: 0.4, pixel_freq: 24.0, ..Uniforms::default() };
    let (_, glow_last) = run(&fx, &s); // default: pixelate, then glow
    let (_, glow_first) = run(&Uniforms { chain: order([5, 0, 1, 2, 3, 4]), ..fx }, &s);
    let (a, b) = (glow_last.last().unwrap(), glow_first.last().unwrap());
    let peak = a.iter().cloned().fold(0.0, f32::max);
    assert!(diff(a, b) > 0.05 * peak, "pixelate→glow and glow→pixelate should differ");
    // glow first, then pixelate: the halo is quantized into blocks, so equal runs appear
    let runs = |m: &[f32]| m.windows(2).filter(|w| w[0] > 0.0 && (w[0] - w[1]).abs() < 1e-9).count();
    assert!(runs(b) > runs(a));
}

#[test]
fn a_unit_that_is_off_is_the_identity() {
    let s = sine(1000.0, 0.5);
    let (plain, _) = run(&Uniforms::default(), &s);
    let mut c = ChainOrder::default();
    c.set_off(GLOW, true);
    let (off, _) = run(&Uniforms { glow: 1.0, glow_threshold_db: -60.0, chain: c, ..Uniforms::default() }, &s);
    assert_eq!(plain, off);
}

/// Level in dB of each whole second of `x`.
fn per_second_db(x: &[f32]) -> Vec<f32> {
    x.chunks(FS as usize).map(|c| db(rms(c))).collect()
}

#[test]
fn glow_in_the_loop_cannot_run_away() {
    let s = burst(800.0, 0.3, 6.0);
    let mut c = ChainOrder::default();
    let u = Uniforms { rt60: 20.0, damping: 0.0, glow: 1.0, glow_threshold_db: -70.0, glow_size: 1.0, ..Uniforms::default() };
    let (after, _) = run(&u, &s);
    c.set_in_loop(GLOW, true);
    let (looped, _) = run(&Uniforms { chain: c, ..u }, &s);
    assert!(looped.iter().all(|x| x.is_finite()));
    let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak(&looped) <= peak(&after), "in the loop, glow is never louder than after it");
    let levels = per_second_db(&looped);
    assert!(levels.windows(2).all(|w| w[1] < w[0]), "the tail keeps decaying: {levels:?}");
}

#[test]
fn energy_adding_units_in_the_loop_keep_the_decay_rate() {
    let s = burst(800.0, 0.3, 4.0);
    let base = Uniforms { rt60: 2.0, damping: 0.0, glow: 1.0, glow_threshold_db: -70.0, sharpen: 1.0, contrast: 0.8, edges: 0.5, ..Uniforms::default() };
    let (plain, _) = run(&Uniforms { glow: 0.0, sharpen: 0.0, contrast: 0.0, edges: 0.0, ..base }, &s);
    let mut c = ChainOrder::default();
    for id in 0..6 {
        c.set_in_loop(id, true);
    }
    let (looped, _) = run(&Uniforms { chain: c, ..base }, &s);
    let (p, l) = (per_second_db(&plain), per_second_db(&looped));
    // the RT60 (60 dB in 2 s) still governs: seconds 1 -> 3 lose about 60 dB with or without the units
    assert!((p[1] - p[3] - 60.0).abs() < 2.0, "plain {p:?}");
    assert!(l[1] - l[3] >= 58.0, "plain {p:?}, looped {l:?}");
}

#[test]
fn warp_in_the_loop_spirals_upward() {
    let s = burst(2000.0, 0.2, 1.2);
    let mut c = ChainOrder::default();
    c.set_in_loop(GEOMETRY, true);
    let u = Uniforms { rt60: 4.0, damping: 0.0, diffusion: 0.0, warp: 0.01, chain: c, ..Uniforms::default() };
    let (_, cols) = run(&u, &s);
    let (_, plain) = run(&Uniforms { chain: ChainOrder::default(), ..u }, &s);
    let frames_per_s = cols.len() as f32 / 1.2;
    let at = |t: f32| (t * frames_per_s) as usize;
    let (a, b) = (peak_bin(&cols[at(0.35)]), peak_bin(&cols[at(0.6)]));
    assert!(b > a + 3, "the tail should keep climbing: bin {a} -> {b}");
    // after the loop, warp is a fixed map: the tail stays where it is
    assert!(peak_bin(&plain[at(0.6)]).abs_diff(peak_bin(&plain[at(0.35)])) <= 1);
}

#[test]
fn reordering_mid_stream_does_not_click() {
    let s = sine(700.0, 2.0);
    let fx = Uniforms { glow: 0.6, glow_threshold_db: -40.0, pixel_freq: 8.0, posterize: 0.4, ..Uniforms::default() };
    let orders = [order([0, 1, 2, 3, 4, 5]), order([5, 3, 2, 1, 0, 4]), order([2, 5, 0, 1, 3, 4])];
    let step = |x: &[f32]| x.windows(2).skip(FFT * 2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let (steady, _) = run(&fx, &s);
    let mut p = SpectralProcessor::new(FFT, FS);
    let mut out = s.clone();
    for (i, block) in out.chunks_mut(2400).enumerate() {
        let mut c = orders[i % orders.len()];
        c.set_in_loop(PIXELATE, i % 4 == 3);
        p.process_block(block, &Uniforms { chain: c, ..fx }, &mut |_, _| {});
    }
    assert!(out.iter().all(|x| x.is_finite()));
    assert!(step(&out) < 2.0 * step(&steady) + 0.02, "steady {} vs reordering {}", step(&steady), step(&out));
}

