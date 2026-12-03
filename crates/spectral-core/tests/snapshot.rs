//! Freeze snapshots: held layers that sustain over the live effect.
mod common;
use common::*;
use spectral_core::{SpectralProcessor, Uniforms};
use std::f32::consts::TAU;

const FS: f32 = 48_000.0;
const FFT: usize = 2048;

fn sine(hz: f32, secs: f32) -> Vec<f32> {
    (0..(secs * FS) as usize).map(|i| 0.5 * (TAU * hz * i as f32 / FS).sin()).collect()
}

/// A short loop decay, so the effect's own tail dies quickly and only snapshots remain.
fn base() -> Uniforms {
    Uniforms { rt60: 0.2, damping: 0.0, ..Uniforms::default() }
}

/// Process `signal` and return the energy of the last output column and the column itself.
fn run(p: &mut SpectralProcessor, u: &Uniforms, signal: &[f32]) -> (f32, Vec<f32>) {
    let mut buf = signal.to_vec();
    let mut last = Vec::new();
    p.process_block(&mut buf, u, &mut |_, o| {
        last.clear();
        last.extend_from_slice(&o.mag);
    });
    (last.iter().map(|m| m * m).sum(), last)
}

fn silence(secs: f32) -> Vec<f32> {
    vec![0.0; (secs * FS) as usize]
}

fn bin(hz: f32) -> usize {
    (hz * FFT as f32 / FS).round() as usize
}

#[test]
fn snapshot_sustains_after_input_and_loop_die() {
    for diffusion in [0.0, 1.0] {
        let u = Uniforms { diffusion, ..base() };
        let mut p = SpectralProcessor::new(FFT, FS);
        let (e_sine, _) = run(&mut p, &u, &sine(440.0, 0.5));
        p.request_snapshot();
        let (e1, _) = run(&mut p, &u, &silence(0.4));
        let (e2, _) = run(&mut p, &u, &silence(5.0));
        assert_eq!(p.snapshot_count(), 1);
        let held_db = 10.0 * (e2 / e1).log10();
        assert!(held_db.abs() < 1.0, "diffusion {diffusion}: level drifted {held_db} dB");
        // the snapshot layer sits at about Level (-3 dB) relative to the captured image
        let level_db = 10.0 * (e1 / e_sine).log10();
        assert!((level_db + 3.0).abs() < 1.5, "diffusion {diffusion}: level {level_db} dB");
    }
}

#[test]
fn live_input_still_comes_through_over_a_snapshot() {
    let u = base();
    let mut p = SpectralProcessor::new(FFT, FS);
    run(&mut p, &u, &sine(440.0, 0.5));
    p.request_snapshot();
    let (_, col) = run(&mut p, &u, &sine(1000.0, 0.5));
    let peak = col.iter().cloned().fold(0.0, f32::max);
    let around = |k: usize| col[k - 2..=k + 2].iter().cloned().fold(0.0, f32::max);
    assert!(around(bin(440.0)) > 0.2 * peak, "snapshot missing");
    assert!(around(bin(1000.0)) > 0.2 * peak, "live input missing");
}

#[test]
fn max_limits_concurrent_snapshots_and_replaces_the_oldest() {
    let u = Uniforms { snapshot_max: 3.0, snapshot_release: 0.2, ..base() };
    let mut p = SpectralProcessor::new(FFT, FS);
    for hz in [200.0, 400.0, 800.0, 1600.0, 3200.0] {
        run(&mut p, &u, &sine(hz, 0.3));
        p.request_snapshot();
    }
    let (_, col) = run(&mut p, &u, &silence(1.0));
    assert_eq!(p.snapshot_count(), 3);
    let peak = col.iter().cloned().fold(0.0, f32::max);
    let around = |k: usize| col[k - 2..=k + 2].iter().cloned().fold(0.0, f32::max);
    // the two oldest (200 Hz, 400 Hz) were replaced, and the three newest remain.
    // Tones are an octave apart so window leakage can't blur the result.
    assert!(around(bin(200.0)) < 0.01 * peak && around(bin(400.0)) < 0.01 * peak);
    for hz in [800.0, 1600.0, 3200.0] {
        assert!(around(bin(hz)) > 0.2 * peak, "{hz} missing");
    }

    // lowering Max fades the oldest extras out
    let one = Uniforms { snapshot_max: 1.0, ..u };
    let (_, col) = run(&mut p, &one, &silence(0.5));
    assert_eq!(p.snapshot_count(), 1);
    let peak = col.iter().cloned().fold(0.0, f32::max);
    assert!(around_in(&col, bin(3200.0)) > 0.5 * peak);
    assert!(around_in(&col, bin(800.0)) < 0.01 * peak);
}

fn around_in(col: &[f32], k: usize) -> f32 {
    col[k - 2..=k + 2].iter().cloned().fold(0.0, f32::max)
}

#[test]
fn clear_fades_out_over_the_release_time() {
    let u = Uniforms { snapshot_release: 2.0, ..base() };
    let mut p = SpectralProcessor::new(FFT, FS);
    run(&mut p, &u, &sine(440.0, 0.5));
    p.request_snapshot();
    let (e_held, _) = run(&mut p, &u, &silence(1.0));
    p.request_clear();
    // no sudden cut: after 50 ms it is still almost as loud
    let (e_50ms, _) = run(&mut p, &u, &silence(0.05));
    assert_eq!(p.snapshot_count(), 0, "released snapshots no longer count as held");
    let db = |e: f32| 10.0 * (e / e_held).log10();
    assert!(db(e_50ms) > -3.0, "dropped {} dB in 50 ms", db(e_50ms));
    // halfway through the release it is about 30 dB down (an exponential fade)
    let (e_1s, _) = run(&mut p, &u, &silence(0.95));
    assert!((db(e_1s) + 30.0).abs() < 4.0, "{} dB at 1 s", db(e_1s));
    // gone after the release
    let (e_end, _) = run(&mut p, &u, &silence(1.2));
    assert!(e_end < 1e-7 * e_held);
    assert!(p.snapshots().slots().all(|s| s.gain == 0.0));
}

#[test]
fn eight_loud_snapshots_with_everything_on_stay_bounded() {
    let u = Uniforms {
        rt60: 10.0,
        snapshot_max: 8.0,
        snapshot_level_db: 6.0,
        glow: 1.0,
        shimmer: 0.5,
        smear: 0.5,
        ..Uniforms::default()
    };
    let mut p = SpectralProcessor::new(FFT, FS);
    let mut n = Noise::new(3);
    let mut peak = 0.0f32;
    for _ in 0..12 {
        let mut buf: Vec<f32> = (0..9600).map(|_| 0.5 * n.next()).collect();
        p.request_snapshot();
        p.process_block(&mut buf, &u, &mut |_, _| {});
        for &s in &buf {
            assert!(s.is_finite());
            peak = peak.max(s.abs());
        }
    }
    assert_eq!(p.snapshot_count(), 8);
    assert!(peak < 100.0, "peak {peak}");
}

#[test]
fn snapshot_survives_a_window_switch() {
    let u = base();
    let mut p = SpectralProcessor::new(FFT, FS);
    p.set_delay_now(FFT); // classic
    run(&mut p, &u, &sine(440.0, 0.5));
    p.request_snapshot();
    // the level is what you hear: the audio's energy over the second half of each second
    let heard = |p: &mut SpectralProcessor| {
        let mut buf = silence(1.0);
        let mut last = Vec::new();
        p.process_block(&mut buf, &u, &mut |_, o| {
            last.clear();
            last.extend_from_slice(&o.mag);
        });
        (buf[buf.len() / 2..].iter().map(|x| x * x).sum::<f32>(), last)
    };
    let (e1, c1) = heard(&mut p);
    p.set_delay(128); // switch to low-delay
    let (e2, c2) = heard(&mut p);
    let peak = |c: &[f32]| c.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
    assert_eq!(peak(&c1), peak(&c2), "pitch moved");
    let db = 10.0 * (e2 / e1).log10();
    assert!(db.abs() < 1.5, "level changed {db} dB");
}

/// Capture ages of the held snapshots, oldest first.
fn held_ages(p: &SpectralProcessor) -> Vec<u64> {
    let mut a: Vec<u64> = p.snapshots().slots().filter(|s| s.active).map(|s| s.age).collect();
    a.sort();
    a
}

/// Two snapshots an octave apart (440 Hz, then 880 Hz).
fn two_tones() -> (SpectralProcessor, Uniforms) {
    let u = base();
    let mut p = SpectralProcessor::new(FFT, FS);
    run(&mut p, &u, &sine(440.0, 0.5));
    p.request_snapshot();
    run(&mut p, &u, &sine(880.0, 0.5));
    p.request_snapshot();
    run(&mut p, &u, &silence(1.0));
    (p, u)
}

#[test]
fn releasing_one_snapshot_leaves_the_others() {
    let (mut p, u) = two_tones();
    let (_, before) = run(&mut p, &u, &silence(0.2));
    let ages = held_ages(&p);
    assert_eq!(ages.len(), 2);
    assert!(p.release_snapshot(ages[0]));
    assert!(!p.release_snapshot(ages[0]), "already released");
    let (_, after) = run(&mut p, &u, &silence(4.0));
    assert_eq!(p.snapshot_count(), 1);
    let (lo, hi) = (bin(440.0), bin(880.0));
    let drop_lo = 20.0 * (around_in(&after, lo) / around_in(&before, lo)).log10();
    let drop_hi = 20.0 * (around_in(&after, hi) / around_in(&before, hi)).log10();
    assert!(drop_lo < -40.0, "released tone only fell {drop_lo} dB");
    assert!(drop_hi.abs() < 1.5, "kept tone moved {drop_hi} dB");
}

#[test]
fn muting_silences_but_keeps_the_slot_and_unmuting_restores_pitch_and_level() {
    let (mut p, u) = two_tones();
    let (_, before) = run(&mut p, &u, &silence(0.2));
    let ages = held_ages(&p);
    let hi = bin(880.0);
    assert!(p.set_snapshot_muted(ages[1], true));
    let (_, muted) = run(&mut p, &u, &silence(0.15));
    assert_eq!(p.snapshot_count(), 2, "a muted snapshot still counts");
    assert!(p.snapshots().slots().any(|s| s.muted && s.age == ages[1]));
    let fell = 20.0 * (around_in(&muted, hi) / around_in(&before, hi)).log10();
    assert!(fell < -40.0, "muted tone only fell {fell} dB");
    // a long mute, then unmute: same level, and the energy is still at the same bin
    run(&mut p, &u, &silence(2.0));
    assert!(p.set_snapshot_muted(ages[1], false));
    let (_, back) = run(&mut p, &u, &silence(0.3));
    let diff = 20.0 * (around_in(&back, hi) / around_in(&before, hi)).log10();
    assert!(diff.abs() < 1.5, "unmuted level moved {diff} dB");
    // a stale age does nothing
    assert!(!p.set_snapshot_muted(9999, true));
}
