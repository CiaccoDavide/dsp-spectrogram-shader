#![cfg(debug_assertions)] // assert_no_alloc only checks in debug builds

//! The real-time path (process_block, and reset at an already-allocated size) must never allocate.
use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use spectral_core::{BlendMode, ChainOrder, SpectralProcessor, SpiderBlend, SpiderParams, Uniforms, FFT_SIZES};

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
        stack_copies: 4.0,
        stack_interval: 7.0,
        stack_detune: 12.0,
        stut_repeats: 3.0,
        stut_len_ms: 60.0,
        stut_step: 5.0,
        stut_gate: 0.6,
        part_count: 12.0,
        part_balance: -0.5,
        kal_mix: 0.7,
        kal_width: 0.5,
        spider: SpiderParams {
            on: true,
            level: 1.0,
            rate: 8.0,
            roam: 1.0,
            feedback: 0.9,
            blend: SpiderBlend::Add,
            arms: (8.0, 8.0),
            width_ms: (500.0, 500.0),
            height_st: (24.0, 24.0),
            repeats: (8.0, 8.0),
            dist_ms: (20.0, 2000.0),
            offset_st: (-24.0, 24.0),
            reach_ms: (0.0, 4000.0),
            blur_time: 1.0,
            blur_freq: 1.0,
            tune: 1.0,
            snap: true,
            ..SpiderParams::default()
        },
        freezer: SpiderParams {
            on: true,
            level: 1.0,
            rate: 8.0,
            roam: 1.0,
            blend: SpiderBlend::Add,
            arms: (8.0, 8.0),
            width_ms: (500.0, 500.0),
            height_st: (24.0, 24.0),
            decay: 30.0,
            blur_freq: 1.0,
            tune: 1.0,
            ..SpiderParams::default()
        },
        scale: spectral_core::scale::Key { root: 9, scale: 10 },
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
            // the spider off and on again, and every blend
            p.process_block(&mut buf, &Uniforms { spider: SpiderParams { on: false, ..u.spider }, ..u }, &mut |_, _| {});
            for blend in [SpiderBlend::Replace, SpiderBlend::Max, SpiderBlend::Add] {
                p.process_block(&mut buf, &Uniforms { spider: SpiderParams { blend, ..u.spider }, ..u }, &mut |_, _| {});
            }
            let _ = p.spider_trace();
            let _ = p.freezer_trace();
            p.process_block(&mut buf, &Uniforms { freezer: SpiderParams { on: false, ..u.freezer }, ..u }, &mut |_, _| {});
            for blend in [SpiderBlend::Replace, SpiderBlend::Max] {
                p.process_block(&mut buf, &Uniforms { freezer: SpiderParams { blend, ..u.freezer }, ..u }, &mut |_, _| {});
            }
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
            for step in 0..14u8 {
                let mut c = ChainOrder::with_rack(&[13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0]);
                c.remove(step);
                c.set_in_loop(6 + step % 8, true);
                c.set_in_loop(step / 2, step % 3 == 0);
                p.process_block(&mut buf, &Uniforms { chain: c, ..u }, &mut |_, _| {});
                c.add(step);
                p.process_block(&mut buf, &Uniforms { chain: c, ..u }, &mut |_, _| {});
            }
        });
    }
}
