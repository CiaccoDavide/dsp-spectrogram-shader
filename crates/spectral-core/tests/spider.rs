//! The granular spider: off is the identity, copies land where and when the
//! settings say, blur spreads them, and feedback can't run away.
mod common;
use common::{loudest, share_at, sounding};
use spectral_core::scale::Key;
use spectral_core::{SpectralProcessor, SpiderBlend, SpiderParams, SpiderTrace, Uniforms};
use std::f32::consts::TAU;

const FS: f32 = 48_000.0;

/// Run `signal` in hop-sized blocks; return the audio, every output column, and
/// the spider trace after each block.
fn run(fft: usize, u: &Uniforms, signal: &[f32]) -> (Vec<f32>, Vec<Vec<f32>>, Vec<SpiderTrace>) {
    let mut p = SpectralProcessor::new(fft, FS);
    let mut buf = signal.to_vec();
    let mut cols = Vec::new();
    let mut traces = Vec::new();
    for chunk in buf.chunks_mut(256) {
        p.process_block(chunk, u, &mut |_, o| cols.push(o.mag.clone()));
        traces.push(p.spider_trace());
    }
    (buf, cols, traces)
}

fn sine(hz: f32, from: f32, to: f32, secs: f32) -> Vec<f32> {
    (0..(secs * FS) as usize)
        .map(|i| {
            let t = i as f32 / FS;
            if (from..to).contains(&t) {
                0.5 * (TAU * hz * t).sin()
            } else {
                0.0
            }
        })
        .collect()
}

fn noise(secs: f32) -> Vec<f32> {
    let mut x = 0x1234_5678u32;
    (0..(secs * FS) as usize)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x as f32 / u32::MAX as f32 - 0.5) * 0.5
        })
        .collect()
}

fn bin(hz: f32, fft: usize) -> usize {
    (hz * fft as f32 / FS).round() as usize
}

/// One arm, still, grabbing 150 ms around 1 kHz once a second, placed 3 times 200 ms apart.
fn echoes() -> SpiderParams {
    SpiderParams {
        on: true,
        level: 1.0,
        rate: 1.0,
        roam: 0.0,
        arms: (1.0, 1.0),
        width_ms: (150.0, 150.0),
        height_st: (4.0, 4.0),
        repeats: (3.0, 3.0),
        dist_ms: (200.0, 200.0),
        ..SpiderParams::default()
    }
}

fn base(spider: SpiderParams) -> Uniforms {
    Uniforms { rt60: 0.1, spider, ..Uniforms::default() }
}

/// Times (s) where bin `k` rises above `thresh` after being below it, from `after`.
fn rises(cols: &[Vec<f32>], k: usize, fps: f32, thresh: f32, after: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut above = true;
    for (i, c) in cols.iter().enumerate() {
        let t = i as f32 / fps;
        let now = c[k] > thresh;
        if t >= after && now && !above {
            out.push(t);
        }
        above = now;
    }
    out
}

fn peak(cols: &[Vec<f32>], k: usize) -> f32 {
    cols.iter().map(|c| c[k]).fold(0.0, f32::max)
}

#[test]
fn off_is_the_identity() {
    let s = noise(1.5);
    let (reference, _, traces) = run(2048, &Uniforms::default(), &s);
    assert!(traces.iter().all(|t| !t.on));
    let loud = SpiderParams { feedback: 0.5, blur_time: 1.0, blend: SpiderBlend::Add, ..echoes() };
    for p in [SpiderParams { on: false, ..loud }, SpiderParams { level: 0.0, ..loud }] {
        let (out, _, _) = run(2048, &Uniforms { spider: p, ..Uniforms::default() }, &s);
        assert_eq!(out, reference);
    }
}

/// When the copies of a 1 kHz burst at 0.9 s first appear, relative to the burst.
fn echo_times(fft: usize, p: SpiderParams, hz: f32) -> Vec<f32> {
    let secs = 1.9;
    let s = sine(1000.0, 0.88, 0.98, secs);
    let (_, cols, _) = run(fft, &base(p), &s);
    let fps = cols.len() as f32 / secs;
    let (_, dry, _) = run(fft, &base(SpiderParams::default()), &s);
    let k0 = bin(1000.0, fft);
    let onset = rises(&dry, k0, fps, peak(&dry, k0) * 0.25, 0.0)[0];
    let k = bin(hz, fft);
    rises(&cols, k, fps, peak(&dry, k0) * 0.1, 1.0).iter().map(|t| t - onset).collect()
}

#[test]
fn copies_land_at_each_repeat_of_the_distance() {
    let got = echo_times(2048, echoes(), 1000.0);
    assert_eq!(got.len(), 3, "three copies, got {got:?}");
    for (i, t) in got.iter().enumerate() {
        let want = 0.2 * (i + 1) as f32;
        assert!((t - want).abs() < 0.025, "copy {i} at {t:.3} s, want {want:.3} s ({got:?})");
    }
}

#[test]
fn timing_is_the_same_at_every_fft_size() {
    let small = echo_times(1024, echoes(), 1000.0);
    let large = echo_times(4096, echoes(), 1000.0);
    assert_eq!(small.len(), 3, "{small:?}");
    assert_eq!(large.len(), 3, "{large:?}");
    for (a, b) in small.iter().zip(&large) {
        assert!((a - b).abs() < 0.03, "{small:?} vs {large:?}");
    }
}

#[test]
fn an_octave_offset_moves_the_copy_up_an_octave() {
    let p = SpiderParams { repeats: (1.0, 1.0), offset_st: (12.0, 12.0), ..echoes() };
    let up = echo_times(2048, p, 2000.0);
    assert_eq!(up.len(), 1, "{up:?}");
    assert!((up[0] - 0.2).abs() < 0.025, "{up:?}");
    assert!(echo_times(2048, p, 1000.0).is_empty(), "nothing is placed at the source pitch");
}

#[test]
fn replace_writes_the_fragment_over_what_is_there() {
    // a tone that starts at 0.9 s; the grab at ~1 s takes 200 ms, half of it silence,
    // and places it 200 ms later over the still-sounding tone
    let secs = 1.4;
    let s = sine(1000.0, 0.9, secs, secs);
    let p = SpiderParams { width_ms: (200.0, 200.0), repeats: (1.0, 1.0), ..echoes() };
    let k = bin(1000.0, 2048);
    let level = |blend| {
        let (_, cols, _) = run(2048, &base(SpiderParams { blend, ..p }), &s);
        let fps = cols.len() as f32 / secs;
        let range = (1.025 * fps) as usize..(1.06 * fps) as usize;
        cols[range].iter().map(|c| c[k]).fold(0.0, f32::max)
    };
    let (replace, max) = (level(SpiderBlend::Replace), level(SpiderBlend::Max));
    assert!(replace < 0.05 * max, "replace {replace} vs max {max}: the silent part should cut the tone");
}

#[test]
fn blur_spreads_the_copy_past_its_edges() {
    let secs = 1.4;
    let s = sine(1000.0, 0.88, 0.98, secs);
    let p = SpiderParams { height_st: (2.0, 2.0), repeats: (1.0, 1.0), ..echoes() };
    // 1.7 semitones up: outside the 2-semitone rectangle
    let k = bin(1000.0 * (1.7f32 / 12.0).exp2(), 2048);
    let (_, off, _) = run(2048, &base(SpiderParams::default()), &s);
    let (_, sharp, _) = run(2048, &base(p), &s);
    let (_, blurred, _) = run(2048, &base(SpiderParams { blur_freq: 1.0, ..p }), &s);
    let extra = |cols: &[Vec<f32>]| cols.iter().zip(&off).map(|(c, o)| (c[k] - o[k]).abs()).sum::<f32>();
    assert_eq!(extra(&sharp), 0.0, "as is: nothing outside the rectangle");
    assert!(extra(&blurred) > 1e-3, "blurred: energy past the edge ({})", extra(&blurred));
}

#[test]
fn random_ranges_stay_in_bounds() {
    let p = SpiderParams { rate: 8.0, roam: 1.0, arms: (2.0, 5.0), ..echoes() };
    let (_, _, traces) = run(2048, &base(p), &noise(4.0));
    let counts: std::collections::BTreeSet<u8> = traces.iter().filter(|t| t.arm_count > 0).map(|t| t.arm_count).collect();
    assert_eq!(counts.into_iter().collect::<Vec<_>>(), vec![2, 3, 4, 5]);
    for t in &traces {
        assert!(t.bot_hz >= 30.0 && t.bot_hz <= 24_000.0, "bot at {} Hz", t.bot_hz);
        for a in &t.arms[..t.arm_count as usize] {
            // the aimed width, or once captured, whole history columns of it
            assert!((a.width_s - 0.15).abs() < 0.006, "{}", a.width_s);
            let st = 12.0 * (a.hz_hi / a.hz_lo).log2();
            assert!((st - 4.0).abs() < 1e-3, "fixed height {st}");
        }
    }
}

#[test]
fn feedback_does_not_run_away() {
    let secs = 30.0;
    let p = SpiderParams {
        rate: 8.0,
        roam: 0.7,
        feedback: 0.99,
        blend: SpiderBlend::Add,
        arms: (8.0, 8.0),
        repeats: (8.0, 8.0),
        dist_ms: (20.0, 120.0),
        width_ms: (100.0, 500.0),
        height_st: (12.0, 24.0),
        ..echoes()
    };
    let (out, _, _) = run(2048, &Uniforms { spider: p, ..Uniforms::default() }, &noise(secs));
    assert!(out.iter().all(|x| x.is_finite()));
    let rms = |a: f32, b: f32| {
        let s = &out[(a * FS) as usize..(b * FS) as usize];
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    };
    let (early, late) = (rms(5.0, 10.0), rms(25.0, 30.0));
    assert!(late < 1.5 * early, "the level keeps growing: {early} → {late}");
}

/// The pitch of each of the three copies of a 1 kHz burst, in semitones above 1 kHz.
fn copy_pitches(p: SpiderParams) -> Vec<f32> {
    let (secs, fft) = (1.9, 4096);
    let s = sine(1000.0, 0.88, 0.98, secs);
    let (_, cols, _) = run(fft, &base(p), &s);
    let (_, dry, _) = run(fft, &base(SpiderParams::default()), &s);
    let fps = cols.len() as f32 / secs;
    let k0 = bin(1000.0, fft);
    let onset = rises(&dry, k0, fps, peak(&dry, k0) * 0.25, 0.0)[0];
    (1..=3)
        .map(|i| {
            let t = onset + 0.2 * i as f32;
            let c = &cols[((t + 0.03) * fps) as usize..((t + 0.09) * fps) as usize];
            let k = (k0 + 1..c[0].len()).max_by(|&a, &b| c.iter().map(|x| x[a]).sum::<f32>().total_cmp(&c.iter().map(|x| x[b]).sum())).unwrap();
            (12.0 * (k as f32 * FS / fft as f32 / 1000.0).log2()).round()
        })
        .collect()
}

#[test]
fn snapped_offsets_climb_the_scale() {
    // +5 st per repeat in C major: +5, +10 → +9, +15 → +14 (ties go toward the source)
    let p = SpiderParams { offset_st: (5.0, 5.0), height_st: (2.0, 2.0), ..echoes() };
    assert_eq!(copy_pitches(SpiderParams { snap: true, ..p }), vec![5.0, 9.0, 14.0]);
    assert_eq!(copy_pitches(p), vec![5.0, 10.0, 15.0]);
}

#[test]
fn tuning_moves_copies_onto_the_scale() {
    // 1080 Hz is nearest C6 (1046.5 Hz) in C major
    let secs = 1.9;
    let fft = 4096;
    let s = sine(1080.0, 0.88, 0.98, secs);
    let peak_bin = |tune: f32| {
        let u = Uniforms { scale: Key { root: 0, scale: 1 }, ..base(SpiderParams { tune, repeats: (1.0, 1.0), ..echoes() }) };
        let (_, cols, _) = run(fft, &u, &s);
        let fps = cols.len() as f32 / secs;
        let c = &cols[(1.12 * fps) as usize..(1.2 * fps) as usize];
        let sum: Vec<f32> = (0..c[0].len()).map(|k| c.iter().map(|col| col[k]).sum()).collect();
        (0..sum.len()).max_by(|&a, &b| sum[a].total_cmp(&sum[b])).unwrap()
    };
    assert!(peak_bin(0.0).abs_diff(bin(1080.0, fft)) <= 1, "untuned peak {}", peak_bin(0.0));
    assert!(peak_bin(1.0).abs_diff(bin(1046.5, fft)) <= 1, "tuned peak {}", peak_bin(1.0));
}

#[test]
fn traces_give_the_exact_areas_and_link_copies_to_their_source() {
    // one still arm at 1 kHz, 4 st tall, 150 ms wide; 3 copies +5 st apart
    let p = SpiderParams { offset_st: (5.0, 5.0), blur_time: 0.5, blur_freq: 0.5, ..echoes() };
    let (_, _, traces) = run(2048, &base(p), &noise(2.0));
    let arm = traces.iter().flat_map(|t| t.arms[..t.arm_count as usize].iter().copied()).find(|a| a.captured).expect("a capture");
    assert!(arm.active);
    // 16 rows (4 st × 4) centred on 1 kHz, edges half a row out
    let st = 12.0 * (arm.hz_hi / arm.hz_lo).log2();
    assert!((st - 4.0).abs() < 1e-3, "{st} st tall");
    let centre = (arm.hz_lo * arm.hz_hi).sqrt();
    assert!((12.0 * (centre / 1000.0).log2()).abs() < 0.15, "centred at {centre} Hz");
    assert!((arm.width_s - 0.15).abs() < 0.006, "{} s wide", arm.width_s);
    // the trace is read every 256 samples and the hop is 512, so the copies show up twice
    let mut copies: Vec<_> = traces.iter().flat_map(|t| t.placed[..t.placed_count as usize].iter().copied()).filter(|c| c.id == arm.id).collect();
    let mut seen = std::collections::HashSet::new();
    copies.retain(|c| seen.insert(c.rep));
    assert_eq!(copies.iter().map(|c| c.rep).collect::<Vec<_>>(), vec![1, 2, 3]);
    for c in &copies {
        // the core area (no blur margins), moved by the offset
        assert!((c.shift_st - 5.0 * c.rep as f32).abs() < 1e-4);
        assert!((12.0 * (c.hz_lo / arm.hz_lo).log2() - c.shift_st).abs() < 1e-3);
        assert!((12.0 * (c.hz_hi / arm.hz_hi).log2() - c.shift_st).abs() < 1e-3);
        assert!((c.width_s - arm.width_s).abs() < 1e-6);
        assert!(c.lead_s > 0.0, "announced ahead of time");
    }
    // all announced together, each 200 ms later than the one before
    for w in copies.windows(2) {
        assert!((w[1].lead_s - w[0].lead_s - 0.2).abs() < 1e-3, "{} then {}", w[0].lead_s, w[1].lead_s);
    }
}

/// A copy sounds as it is drawn: a 150 ms tone copied once into silence, `off` semitones
/// away. Returns the copy's loudness against the source's and against its own picture
/// (both in dB), and the share of its audio at the target pitches.
fn copy_as_heard(fft: usize, parts: &[f32], off: f32) -> (f32, f32, f32) {
    let p = SpiderParams {
        height_st: (6.0, 6.0),
        repeats: (1.0, 1.0),
        dist_ms: (500.0, 500.0),
        offset_st: (off, off),
        ..echoes()
    };
    let u = Uniforms { diffusion: 0.0, ..base(p) };
    let secs = 2.2;
    let s: Vec<f32> = (0..(secs * FS) as usize)
        .map(|i| {
            let t = i as f32 / FS;
            if (0.88..1.03).contains(&t) {
                parts.iter().map(|h| (TAU * h * t).sin()).sum::<f32>() * 0.5 / parts.len() as f32
            } else {
                0.0
            }
        })
        .collect();
    let mut p = SpectralProcessor::new(fft, FS);
    p.set_delay_now(fft);
    let mut out = s.clone();
    let mut cols = Vec::new();
    for chunk in out.chunks_mut(256) {
        p.process_block(chunk, &u, &mut |_, o| cols.push(o.mag.clone()));
    }
    let runs = sounding(&out);
    assert_eq!(runs.len(), 2, "fft {fft}, offset {off}: the source and one copy, got {runs:?}");
    let (src, copy) = (runs[0], runs[1]);
    // the strongest column while each one plays (columns lead the audio by the window)
    let fps = cols.len() as f32 / secs;
    let col_level = |(a, b): (usize, usize)| {
        let at = |n: usize| ((((n as f32 - fft as f32) / FS) * fps).max(0.0) as usize).min(cols.len() - 1);
        cols[at(a)..=at(b)].iter().map(|c| c.iter().map(|m| m * m).sum::<f32>()).fold(0.0, f32::max).sqrt()
    };
    let db = |x: f32| 20.0 * x.max(1e-12).log10();
    let heard = db(loudest(&out[copy.0..copy.1])) - db(loudest(&out[src.0..src.1]));
    let drawn = db(col_level(copy)) - db(col_level(src));
    let ratio = 2f32.powf(off / 12.0);
    let targets: Vec<f32> = parts.iter().map(|h| h * ratio).collect();
    (heard, heard - drawn, share_at(&out[copy.0 + 960..copy.1 - 960], FS, &targets))
}

#[test]
fn a_copy_sounds_as_loud_and_as_pitched_as_it_looks() {
    for fft in [1024, 4096] {
        for off in [-12.0, 0.0, 12.0, 24.0] {
            let (heard, vs_drawn, clean) = copy_as_heard(fft, &[1000.0], off);
            assert!(heard.abs() < 2.0, "fft {fft}, offset {off}: the copy is {heard:+.1} dB against its source");
            assert!(vs_drawn.abs() < 1.5, "fft {fft}, offset {off}: heard {vs_drawn:+.1} dB against how it is drawn");
            assert!(clean > 0.95, "fft {fft}, offset {off}: only {clean:.2} of the copy is at its pitch");
        }
    }
    // three partials 70-80 Hz apart: resolved at 4096, so each comes back clean
    for off in [-12.0, 12.0, 24.0] {
        let (heard, vs_drawn, clean) = copy_as_heard(4096, &[1000.0, 1070.0, 1150.0], off);
        assert!(heard.abs() < 2.0 && vs_drawn.abs() < 1.5 && clean > 0.95, "chord, offset {off}: {heard:+.1} dB, {vs_drawn:+.1} dB vs drawn, clean {clean:.2}");
    }
}

/// Reach: a grab two seconds after a note can still take it, from where it is in the
/// picture, and play it back now at its level and pitch. Without reach it finds silence.
#[test]
fn reach_takes_a_fragment_from_seconds_ago() {
    let run = |reach: f32| {
        let p = SpiderParams {
            width_ms: (150.0, 150.0),
            height_st: (6.0, 6.0),
            repeats: (1.0, 1.0),
            dist_ms: (300.0, 300.0),
            reach_ms: (reach, reach),
            ..echoes()
        };
        let u = Uniforms { diffusion: 0.0, ..base(p) };
        // a 150 ms tone from 0.2 s; the spider grabs once a second, at 1 s and 2 s
        let s: Vec<f32> = (0..(2.8 * FS) as usize)
            .map(|i| {
                let t = i as f32 / FS;
                if (0.2..0.35).contains(&t) { 0.25 * (TAU * 1000.0 * t).sin() } else { 0.0 }
            })
            .collect();
        let mut p = SpectralProcessor::new(4096, FS);
        p.set_delay_now(4096);
        let mut out = s.clone();
        for chunk in out.chunks_mut(256) {
            p.process_block(chunk, &u, &mut |_, _| {});
        }
        out
    };
    // the grab at 2 s reaching 1.65 s back ends its 150 ms fragment where the tone ends
    let out = run(1650.0);
    let runs = sounding(&out);
    assert_eq!(runs.len(), 2, "the tone and one copy from 1.65 s back: {runs:?}");
    let (src, copy) = (runs[0], runs[1]);
    let at = copy.0 as f32 / FS;
    assert!((2.0..2.4).contains(&at), "the copy lands Dist after the grab, not after the source: {at} s");
    let db = |x: f32| 20.0 * x.max(1e-12).log10();
    let heard = db(loudest(&out[copy.0..copy.1])) - db(loudest(&out[src.0..src.1]));
    let clean = share_at(&out[copy.0 + 960..copy.1 - 960], FS, &[1000.0]);
    eprintln!("reach: copy at {at:.2} s, {heard:+.1} dB against the tone, clean {clean:.3}");
    assert!(heard.abs() < 2.0, "{heard:+.1} dB");
    assert!(clean > 0.95, "{clean}");
    // without reach the same grabs only find silence
    assert_eq!(sounding(&run(0.0)).len(), 1, "no copy without reach");
}
