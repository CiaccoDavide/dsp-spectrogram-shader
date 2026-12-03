use criterion::{black_box, criterion_group, criterion_main, Criterion};
use spectral_core::{SpectralProcessor, SpiderBlend, SpiderParams, Uniforms};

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
    // the granular spider at its busiest: 8 arms, 8 repeats, blur, feedback
    let spider = Uniforms {
        spider: SpiderParams {
            on: true,
            level: 1.0,
            rate: 8.0,
            roam: 1.0,
            feedback: 0.5,
            blend: SpiderBlend::Add,
            arms: (8.0, 8.0),
            width_ms: (500.0, 500.0),
            height_st: (24.0, 24.0),
            repeats: (8.0, 8.0),
            dist_ms: (20.0, 300.0),
            blur_time: 1.0,
            blur_freq: 1.0,
            ..SpiderParams::default()
        },
        ..u
    };
    let variants = [
        ("max", spider),
        ("maxblend", Uniforms { spider: SpiderParams { blend: SpiderBlend::Max, ..spider.spider }, ..spider }),
        ("freezer", Uniforms { spider: SpiderParams::default(), freezer: SpiderParams { on: true, rate: 8.0, roam: 1.0, blend: SpiderBlend::Add, arms: (8.0, 8.0), width_ms: (500.0, 500.0), height_st: (24.0, 24.0), decay: 30.0, blur_freq: 1.0, tune: 1.0, ..SpiderParams::default() }, ..u }),
        ("both", Uniforms { freezer: SpiderParams { on: true, rate: 8.0, roam: 1.0, blend: SpiderBlend::Add, arms: (8.0, 8.0), width_ms: (500.0, 500.0), height_st: (24.0, 24.0), decay: 30.0, blur_freq: 1.0, tune: 1.0, ..SpiderParams::default() }, spider: SpiderParams { tune: 1.0, snap: true, ..spider.spider }, ..spider }),
        ("preset", Uniforms { spider: SpiderParams { on: true, rate: 2.0, arms: (2.0, 3.0), width_ms: (90.0, 90.0), height_st: (10.0, 10.0), blur_time: 0.3, blur_freq: 0.3, ..SpiderParams::default() }, ..u }),
    ];
    for (name, su) in variants {
        let mut p = SpectralProcessor::new(2048, 48_000.0);
        // fresh input every block: feeding the output back in would loop the spider's copies
        let src: Vec<f32> = (0..512).map(|i| ((i * 7919) % 200) as f32 / 1000.0 - 0.1).collect();
        let mut buf = src.clone();
        // fill the queue first
        for _ in 0..400 {
            buf.copy_from_slice(&src);
            p.process_block(&mut buf, &su, &mut |_, _| {});
        }
        c.bench_function(&format!("chain_fft2048_spider_{name}_512_samples_mono"), |b| {
            b.iter(|| {
                buf.copy_from_slice(&src);
                p.process_block(black_box(&mut buf), &su, &mut |_, _| {});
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
