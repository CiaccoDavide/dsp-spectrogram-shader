#![cfg(debug_assertions)] // assert_no_alloc only checks in debug builds

//! The real-time path (process_block, and reset at an already-allocated size) must never allocate.
use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use spectral_core::{BlendMode, ChainOrder, SpectralProcessor, Uniforms, FFT_SIZES};

#[global_allocator]
static A: AllocDisabler = AllocDisabler;

#[test]
fn process_and_reset_do_not_allocate() {
    let u = Uniforms {
        smear: 0.5,
        glide: 5.0,
        shimmer: 0.5,
        diffusion: 0.5,
        blend: BlendMode::Sum,
        glow: 0.5,
        sharpen: 0.5,
        contrast: 0.3,
        pixel_freq: 4.0,
        pixel_time: 2.0,
        posterize: 0.5,
        edges: 0.3,
        mirror: 0.5,
        warp: 0.3,
        wobble: 0.5,
        disp_time: 300.0,
        disp_rate: 3.0,
        fold: 3.0,
        dither: 0.7,
        scan: 0.6,
        scan_rate: 1.0,
        ..Uniforms::default()
    };
    for &n in &FFT_SIZES {
        let mut p = SpectralProcessor::new(n, 48_000.0);
        let mut buf: Vec<f32> = (0..4096).map(|i| ((i * 7919) % 200) as f32 / 100.0 - 1.0).collect();
        assert_no_alloc(|| {
            p.process_block(&mut buf, &u, &mut |_, _| {});
            for _ in 0..10 {
                p.request_snapshot();
            }
            p.process_block(&mut buf, &Uniforms { snapshot_max: 8.0, ..u }, &mut |_, _| {});
            for age in 0..4 {
                p.set_snapshot_muted(age, true);
            }
            p.process_block(&mut buf, &u, &mut |_, _| {});
            p.set_snapshot_muted(1, false);
            p.release_snapshot(2);
            p.release_snapshot(77);
            p.process_block(&mut buf, &u, &mut |_, _| {});
            p.request_clear();
            p.process_block(&mut buf, &u, &mut |_, _| {});
            p.reset();
            p.process_block(&mut buf, &u, &mut |_, _| {});
            for d in [64, 200, 700, 3000, 9000, 100, 64] {
                p.set_delay(d);
                p.process_block(&mut buf, &u, &mut |_, _| {});
            }
            p.set_delay_now(150);
            p.process_block(&mut buf, &u, &mut |_, _| {});
            // reorder, switch off, and move units into and out of the loop
            for step in 0..6u8 {
                let mut c = ChainOrder::default();
                c.move_to(step, 0);
                c.set_off((step + 1) % 6, true);
                c.set_in_loop(step, step % 2 == 0);
                c.set_in_loop((step + 3) % 6, true);
                p.process_block(&mut buf, &Uniforms { chain: c, ..u }, &mut |_, _| {});
            }
            // add and remove rack units, the new ones in and out of the loop
            for step in 0..10u8 {
                let mut c = ChainOrder::with_rack(&[9, 8, 7, 6, 5, 4, 3, 2, 1, 0]);
                c.remove(step);
                c.set_in_loop(6 + step % 4, true);
                c.set_in_loop(step / 2, step % 3 == 0);
                p.process_block(&mut buf, &Uniforms { chain: c, ..u }, &mut |_, _| {});
                c.add(step);
                p.process_block(&mut buf, &Uniforms { chain: c, ..u }, &mut |_, _| {});
            }
        });
    }
}
