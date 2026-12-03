mod common;
use common::*;
use spectral_core::kernels::decay::{gain_for_rt60, rt60_at};
use spectral_core::{BlendMode, SpectralProcessor, Uniforms};

const FS: f32 = 48_000.0;

fn impulse_response(u: &Uniforms, fft: usize, seconds: f32) -> Vec<f32> {
    impulse_response_with_delay(u, fft, seconds, fft)
}

fn impulse_response_with_delay(u: &Uniforms, fft: usize, seconds: f32, delay: usize) -> Vec<f32> {
    let mut p = SpectralProcessor::new(fft, FS);
    p.set_delay_now(delay);
    let mut buf = vec![0.0f32; (FS * seconds) as usize];
    buf[0] = 1.0;
    p.process_block(&mut buf, u, &mut |_, _| {});
    buf
}

#[test]
fn rt60_formula() {
    let g = gain_for_rt60(2.0, 256.0 / FS);
    let frames = 2.0 * FS / 256.0;
    assert!((db(g.powf(frames)) + 60.0).abs() < 0.1);
    // damping only shortens the highs
    assert_eq!(rt60_at(3.0, 1.0, 200.0), 3.0);
    assert!(rt60_at(3.0, 1.0, 8000.0) < 0.2);
    assert_eq!(rt60_at(3.0, 0.0, 8000.0), 3.0);
}

#[test]
fn measured_rt60_matches_parameter() {
    for &(rt60, blend) in &[(0.5, BlendMode::Max), (1.5, BlendMode::Max), (1.5, BlendMode::Sum)] {
        let u = Uniforms { rt60, damping: 0.0, diffusion: 1.0, blend, ..Uniforms::default() };
        let ir = impulse_response(&u, 1024, rt60 * 1.5);
        let measured = rt60_schroeder(&ir, FS);
        let err = (measured - rt60).abs() / rt60;
        assert!(err < 0.10, "{blend:?} rt60 {rt60}: measured {measured} ({:.1}% off)", err * 100.0);
    }
}

#[test]
fn measured_rt60_matches_in_low_delay_mode_too() {
    for rt60 in [0.5, 1.5] {
        let u = Uniforms { rt60, damping: 0.0, diffusion: 1.0, ..Uniforms::default() };
        let ir = impulse_response_with_delay(&u, 2048, rt60 * 1.5, 128);
        let measured = rt60_schroeder(&ir, FS);
        let err = (measured - rt60).abs() / rt60;
        assert!(err < 0.10, "low-delay rt60 {rt60}: measured {measured}");
    }
}

#[test]
fn stays_bounded_under_sustained_noise_with_everything_on() {
    for blend in [BlendMode::Max, BlendMode::Sum] {
        let u = Uniforms {
            rt60: 30.0,
            damping: 0.0,
            diffusion: 0.5,
            smear: 1.0,
            glide: 24.0,
            shimmer: 1.0,
            blend,
            ..Uniforms::default()
        };
        let mut p = SpectralProcessor::new(2048, FS);
        let mut noise = Noise::new(11);
        let mut peak = 0.0f32;
        let mut buf = vec![0.0f32; 4800];
        for _ in 0..600 {
            // 60 s of input
            buf.iter_mut().for_each(|s| *s = noise.next());
            p.process_block(&mut buf, &u, &mut |_, _| {});
            for &s in &buf {
                assert!(s.is_finite());
                peak = peak.max(s.abs());
            }
        }
        assert!(peak < 8.0, "{blend:?}: peak {peak}");
    }
}

/// Fraction of energy above `hz` in a mag frame.
fn energy_above(mag: &[f32], hz: f32, fft: usize) -> f32 {
    let k0 = (hz * fft as f32 / FS) as usize;
    let tot: f32 = mag.iter().map(|m| m * m).sum();
    let hi: f32 = mag[k0..].iter().map(|m| m * m).sum();
    hi / tot.max(1e-30)
}

/// Feed `secs` of a sine, then silence, and return the output column `tail_secs` after the input stopped.
fn tail_frame_after_sine(u: &Uniforms, hz: f32, secs: f32, tail_secs: f32) -> Vec<f32> {
    tail_frame_after_sine_with_delay(u, hz, secs, tail_secs, 2048)
}

fn tail_frame_after_sine_with_delay(u: &Uniforms, hz: f32, secs: f32, tail_secs: f32, delay: usize) -> Vec<f32> {
    let fft = 2048;
    let mut p = SpectralProcessor::new(fft, FS);
    p.set_delay_now(delay);
    let n_on = (secs * FS) as usize;
    let n = n_on + (tail_secs * FS) as usize;
    let mut buf: Vec<f32> = (0..n)
        .map(|i| if i < n_on { (std::f32::consts::TAU * hz * i as f32 / FS).sin() * 0.5 } else { 0.0 })
        .collect();
    let mut last = Vec::new();
    p.process_block(&mut buf, u, &mut |_, o| {
        last.clear();
        last.extend_from_slice(&o.mag);
    });
    last
}

fn peak_bin(m: &[f32]) -> usize {
    m.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0
}

#[test]
fn glide_moves_the_tail_up_in_pitch() {
    let base = Uniforms { rt60: 10.0, damping: 0.0, ..Uniforms::default() };
    let still = tail_frame_after_sine(&base, 440.0, 0.3, 0.5);
    let up = tail_frame_after_sine(&Uniforms { glide: 12.0, ..base }, 440.0, 0.3, 0.5);
    let k_still = peak_bin(&still) as f32;
    let k_up = peak_bin(&up) as f32;
    // +12 st/s for ~0.5 s ≈ +6 semitones ≈ x1.41
    let ratio = k_up / k_still;
    assert!(ratio > 1.25 && ratio < 1.6, "ratio {ratio}");
    // same glide rate with the low-delay window
    let up_ld = tail_frame_after_sine_with_delay(&Uniforms { glide: 12.0, ..base }, 440.0, 0.3, 0.5, 128);
    let ratio_ld = peak_bin(&up_ld) as f32 / k_still;
    assert!(ratio_ld > 1.25 && ratio_ld < 1.6, "low-delay ratio {ratio_ld}");
}

#[test]
fn shimmer_adds_an_octave_up() {
    let base = Uniforms { rt60: 10.0, damping: 0.0, ..Uniforms::default() };
    let dry = tail_frame_after_sine(&base, 440.0, 0.3, 0.5);
    let sh = tail_frame_after_sine(&Uniforms { shimmer: 1.0, ..base }, 440.0, 0.3, 0.5);
    assert!(energy_above(&sh, 800.0, 2048) > 10.0 * energy_above(&dry, 800.0, 2048).max(1e-4));
}

#[test]
fn smear_spreads_the_tail_across_frequency() {
    let base = Uniforms { rt60: 10.0, damping: 0.0, ..Uniforms::default() };
    let width = |m: &[f32]| {
        let pk = m.iter().cloned().fold(0.0, f32::max);
        m.iter().filter(|&&x| x > pk * 0.1).count()
    };
    let dry = tail_frame_after_sine(&base, 1000.0, 0.3, 0.5);
    let sm = tail_frame_after_sine(&Uniforms { smear: 1.0, ..base }, 1000.0, 0.3, 0.5);
    assert!(width(&sm) > 2 * width(&dry), "{} vs {}", width(&sm), width(&dry));
}

#[test]
fn coherent_tail_keeps_the_pitch() {
    // diffusion 0: the tail is a sinusoid at the input frequency (with no
    // random phase), so its zero-crossing rate matches the input
    let u = Uniforms { rt60: 5.0, damping: 0.0, diffusion: 0.0, ..Uniforms::default() };
    let hz = 330.0;
    let mut p = SpectralProcessor::new(2048, FS);
    let n_on = (0.5 * FS) as usize;
    let n = n_on + FS as usize;
    let mut buf: Vec<f32> = (0..n)
        .map(|i| if i < n_on { (std::f32::consts::TAU * hz * i as f32 / FS).sin() * 0.5 } else { 0.0 })
        .collect();
    p.process_block(&mut buf, &u, &mut |_, _| {});
    // analyse 0.5 s of tail, well after the input has passed through
    let tail = &buf[n_on + 2048 + 4800..n_on + 2048 + 4800 + 24_000];
    let crossings = tail.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32;
    let est = crossings / 0.5;
    assert!((est - hz).abs() < 5.0, "estimated {est} Hz");
}

/// Share of a sine's tail energy within ±`band` Hz of its pitch, one second after it stops.
fn tail_pitch_share(diffusion: f32, band: f32) -> f32 {
    use realfft::RealFftPlanner;
    let u = Uniforms { rt60: 3.0, damping: 0.0, diffusion, ..Uniforms::default() };
    let hz = 440.0;
    let mut p = SpectralProcessor::new(2048, FS);
    let n_on = (0.5 * FS) as usize;
    let n = n_on + (2.0 * FS) as usize;
    let mut buf: Vec<f32> = (0..n)
        .map(|i| if i < n_on { (std::f32::consts::TAU * hz * i as f32 / FS).sin() * 0.5 } else { 0.0 })
        .collect();
    p.process_block(&mut buf, &u, &mut |_, _| {});
    let len = 16_384;
    let start = n_on + 2048 + FS as usize;
    let mut x: Vec<f32> = (0..len)
        .map(|i| buf[start + i] * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos()))
        .collect();
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(len);
    let mut spec = fft.make_output_vec();
    fft.process(&mut x, &mut spec).unwrap();
    let bin_hz = FS / len as f32;
    let total: f32 = spec.iter().map(|c| c.norm_sqr()).sum();
    let near: f32 = spec.iter().enumerate().filter(|(k, _)| (*k as f32 * bin_hz - hz).abs() <= band).map(|(_, c)| c.norm_sqr()).sum();
    near / total.max(1e-30)
}

#[test]
fn moderate_diffusion_sustains_the_note_and_full_diffusion_washes_it() {
    let ring = tail_pitch_share(0.0, 6.0);
    let hall = tail_pitch_share(0.35, 6.0);
    let wash = tail_pitch_share(1.0, 6.0);
    assert!(ring > 0.6, "ring {ring}");
    assert!(hall > 0.7, "a hall tail keeps the note within 6 Hz: {hall}");
    assert!(wash < 0.2, "a wash spreads it: {wash}");
}

#[test]
fn drift_keeps_the_decay_time() {
    // the level still falls 60 dB over rt60 when the tail drifts
    let u = Uniforms { rt60: 1.0, damping: 0.0, diffusion: 0.35, ..Uniforms::default() };
    let hz = 440.0;
    let mut p = SpectralProcessor::new(2048, FS);
    let n_on = (0.3 * FS) as usize;
    let n = n_on + (1.5 * FS) as usize;
    let mut buf: Vec<f32> = (0..n)
        .map(|i| if i < n_on { (std::f32::consts::TAU * hz * i as f32 / FS).sin() * 0.5 } else { 0.0 })
        .collect();
    p.process_block(&mut buf, &u, &mut |_, _| {});
    let rms = |at: f32| {
        let s = n_on + 2048 + (at * FS) as usize;
        let w = &buf[s..s + 2400];
        (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt()
    };
    let drop = db(rms(0.8)) - db(rms(0.3));
    assert!((drop + 30.0).abs() < 4.0, "0.5 s of a 1 s RT60 should fall 30 dB, fell {drop}");
}
