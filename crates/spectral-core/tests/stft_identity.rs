mod common;
use common::*;
use spectral_core::{SpectralProcessor, Uniforms, FFT_SIZES};

#[test]
fn empty_chain_is_a_pure_delay_of_n() {
    for &n in &FFT_SIZES {
        let mut p = SpectralProcessor::with_kernels(n, 48_000.0, vec![]);
        assert_eq!(p.latency(), n);
        let mut noise = Noise::new(7);
        let input: Vec<f32> = (0..48_000).map(|_| noise.next()).collect();
        let mut buf = input.clone();
        p.process_block(&mut buf, &Uniforms::default(), &mut |_, _| {});
        let mut err = 0.0f32;
        for i in n..buf.len() {
            err = err.max((buf[i] - input[i - n]).abs());
        }
        assert!(buf[..n].iter().all(|&x| x.abs() < 1e-6));
        assert!(db(err) < -90.0, "fft {n}: reconstruction error {} dB", db(err));
    }
}

#[test]
fn polar_roundtrip_is_transparent() {
    // a chain that only converts to mag/phase and back (default kernels, with the
    // input always winning) must also be transparent
    let mut p = SpectralProcessor::new(1024, 48_000.0);
    let u = Uniforms { rt60: 0.02, damping: 0.0, ..Uniforms::default() };
    let mut noise = Noise::new(3);
    let input: Vec<f32> = (0..24_000).map(|_| noise.next()).collect();
    let mut buf = input.clone();
    p.process_block(&mut buf, &u, &mut |_, _| {});
    // max(in, g·fb) with a tiny g lets the input win almost everywhere
    let mut err = 0.0f32;
    for i in 4096..buf.len() {
        err = err.max((buf[i] - input[i - 1024]).abs());
    }
    assert!(db(err) < -30.0, "error {} dB", db(err));
}

#[test]
fn low_delay_windows_reconstruct_with_2m_latency() {
    use spectral_core::{Stft, WindowMode, MIN_M};
    for &n in &FFT_SIZES {
        let mut m = MIN_M;
        while m <= n / 4 {
            let mut stft = Stft::new(n);
            stft.configure(WindowMode::LowDelay { m });
            assert_eq!(stft.latency(), 2 * m);
            let mut noise = Noise::new(9);
            let input: Vec<f32> = (0..20_000).map(|_| noise.next()).collect();
            let out: Vec<f32> = input.iter().map(|&x| stft.process_sample(x, &mut |_| {})).collect();
            let d = 2 * m;
            // skip the first window while the analysis history fills
            let err = (n..out.len()).map(|i| (out[i] - input[i - d]).abs()).fold(0.0f32, f32::max);
            assert!(db(err) < -90.0, "N {n} M {m}: {} dB", db(err));
            m *= 2;
        }
    }
}
