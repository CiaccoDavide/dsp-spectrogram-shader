//! Pre-delay: the wet delay is exactly what was asked for, using the best window that fits.
mod common;
use common::*;
use spectral_core::{mode_for, SpectralProcessor, Uniforms, WindowMode, MIN_M};

const FS: f32 = 48_000.0;

fn delayed_null(n: usize, delay: usize) -> (usize, f32) {
    let mut p = SpectralProcessor::with_kernels(n, FS, vec![]);
    p.set_delay_now(delay);
    let mut noise = Noise::new(4);
    let input: Vec<f32> = (0..40_000).map(|_| noise.next()).collect();
    let mut buf = input.clone();
    p.process_block(&mut buf, &Uniforms::default(), &mut |_, _| {});
    let d = p.effective_delay();
    let start = n.max(d) + 10;
    let err = (start..buf.len()).map(|i| (buf[i] - input[i - d]).abs()).fold(0.0f32, f32::max);
    (d, err)
}

#[test]
fn wet_delay_is_exact_on_both_sides_of_n() {
    let n = 2048;
    for delay in [64, 100, 333, 1024, 2047, 2048, 5000, 20_000] {
        let (d, err) = delayed_null(n, delay);
        assert_eq!(d, delay);
        assert!(db(err) < -80.0, "delay {delay}: {} dB", db(err));
    }
}

#[test]
fn shortest_delay_is_two_min_hops() {
    let (d, err) = delayed_null(1024, 0);
    assert_eq!(d, 2 * MIN_M);
    assert!(db(err) < -80.0);
    assert_eq!(mode_for(0, 1024), WindowMode::LowDelay { m: MIN_M });
}

#[test]
fn gliding_the_pad_never_jumps() {
    // a slow sine through a pre-delay that sweeps 5 -> 300 -> 20 ms has no steps
    let mut p = SpectralProcessor::with_kernels(1024, FS, vec![]);
    p.set_delay_now(1200);
    let mut t = 0usize;
    let mut prev = 0.0f32;
    let mut worst = 0.0f32;
    for &ms in &[25.0f32, 300.0, 120.0, 260.0, 30.0] {
        p.set_delay((ms * FS / 1000.0) as usize);
        let mut buf: Vec<f32> = (0..24_000)
            .map(|i| (std::f32::consts::TAU * 220.0 * (t + i) as f32 / FS).sin() * 0.5)
            .collect();
        t += buf.len();
        p.process_block(&mut buf, &Uniforms::default(), &mut |_, _| {});
        for &y in &buf {
            assert!(y.is_finite());
            worst = worst.max((y - prev).abs());
            prev = y;
        }
    }
    // a 220 Hz sine at 0.5 changes by at most ~0.015 per sample; allow for glide and ducks
    assert!(worst < 0.05, "largest step {worst}");
}

#[test]
fn window_switch_keeps_the_tail() {
    let u = Uniforms { rt60: 8.0, damping: 0.0, ..Uniforms::default() };
    let mut p = SpectralProcessor::new(2048, FS);
    p.set_delay_now(4000); // classic
    let mut sine: Vec<f32> = (0..24_000).map(|i| 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / FS).sin()).collect();
    p.process_block(&mut sine, &u, &mut |_, _| {});
    let energy = |p: &mut SpectralProcessor| {
        let mut buf = vec![0.0f32; 9600];
        p.process_block(&mut buf, &u, &mut |_, _| {});
        buf[4800..].iter().map(|x| x * x).sum::<f32>()
    };
    let before = energy(&mut p);
    p.set_delay(128); // low-delay, M = 64
    let after = energy(&mut p);
    assert_eq!(p.mode(), WindowMode::LowDelay { m: 64 });
    let change = 10.0 * (after / before).log10();
    // 0.1 s apart with RT60 8 s is about -0.75 dB of natural decay
    assert!(change.abs() < 3.0, "tail changed by {change} dB across the switch");
}
