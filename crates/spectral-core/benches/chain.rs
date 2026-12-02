use criterion::{black_box, criterion_group, criterion_main, Criterion};
use spectral_core::{SpectralProcessor, Uniforms};

fn bench(c: &mut Criterion) {
    let u = Uniforms { smear: 0.5, glide: 3.0, shimmer: 0.5, diffusion: 0.7, ..Uniforms::default() };
    for fft in [1024, 2048, 4096] {
        let mut p = SpectralProcessor::new(fft, 48_000.0);
        let mut buf = vec![0.1f32; 512];
        c.bench_function(&format!("chain_fft{fft}_512_samples_mono"), |b| {
            b.iter(|| {
                p.process_block(black_box(&mut buf), &u, &mut |_, _| {});
            })
        });
    }
    // low-delay windows: hop M, so 4096/M times as many frames as classic hop N/4 would be at N = 4M
    for (fft, m) in [(2048, 32), (2048, 64), (4096, 32), (4096, 64)] {
        let mut p = SpectralProcessor::new(fft, 48_000.0);
        p.set_delay_now(2 * m);
        let mut buf = vec![0.1f32; 512];
        c.bench_function(&format!("chain_fft{fft}_lowdelay_m{m}_512_samples_mono"), |b| {
            b.iter(|| {
                p.process_block(black_box(&mut buf), &u, &mut |_, _| {});
            })
        });
    }
}

criterion_group!(benches, bench);
criterion_main!(benches);
