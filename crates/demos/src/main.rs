//! Renders the README's sound samples and spectrogram images.
//!
//! ```text
//! cargo run --release -p spectromorph_demos -- [OUT_DIR]     # default: docs/media
//! cargo run --release -p spectromorph_demos -- --manual [OUT_DIR]   # default: docs/manual/fx
//! ```
//!
//! `--manual` draws the click track dry and through each module's showcase
//! (`spectromorph::showcase`), for the manual's before/after pictures.
//!
//! Every sample is one of the synthesized demo sources (`spectromorph::demo`)
//! played through the real engine with a factory preset, exactly as the plugin
//! would process it. Needs `lame` (or `ffmpeg`) on PATH for the MP3s; without either it writes WAVs.

use realfft::RealFftPlanner;
use spectromorph::presets::{factory, Preset};
use spectromorph::ui::Palette;
use spectromorph::{demo, showcase, Engine, Triggers};
use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SR: f32 = 48_000.0;
const SECONDS: f32 = 10.0;
const BLOCK: usize = 512;
const IMG_W: usize = 960;
const IMG_H: usize = 220;
/// The manual's before/after pictures: 6 s of the click track.
const MANUAL_W: usize = 640;
const MANUAL_H: usize = 200;
const MANUAL_SECONDS: f32 = 6.0;
const MIN_HZ: f32 = 30.0;
const MAX_HZ: f32 = 18_000.0;
/// Lower than the app's -96 dB would show window leakage as texture; -75 reads cleaner in print.
const DB_FLOOR: f32 = -75.0;

struct Sample {
    stem: &'static str,
    source: &'static str,
    /// `None`: the dry source.
    preset: Option<&'static str>,
    /// Seconds at which a snapshot is taken.
    snapshots: &'static [f32],
}

const SAMPLES: &[Sample] = &[
    Sample { stem: "guitar-dry", source: "guitar", preset: None, snapshots: &[] },
    Sample { stem: "synth-dry", source: "synth", preset: None, snapshots: &[] },
    Sample { stem: "drums-dry", source: "drums", preset: None, snapshots: &[] },
    Sample { stem: "guitar-init", source: "guitar", preset: Some("Init"), snapshots: &[] },
    Sample { stem: "guitar-small-room", source: "guitar", preset: Some("Small Room"), snapshots: &[] },
    Sample { stem: "drums-plate-tail", source: "drums", preset: Some("Plate Tail"), snapshots: &[] },
    Sample { stem: "guitar-hall", source: "guitar", preset: Some("Guitar Hall"), snapshots: &[] },
    Sample { stem: "guitar-cathedral", source: "guitar", preset: Some("Cathedral"), snapshots: &[] },
    Sample { stem: "synth-endless-pad", source: "synth", preset: Some("Endless Pad"), snapshots: &[] },
    Sample { stem: "drums-tape-slap", source: "drums", preset: Some("Tape Slap"), snapshots: &[] },
    Sample { stem: "guitar-tight-halo", source: "guitar", preset: Some("Tight Halo"), snapshots: &[] },
    Sample { stem: "guitar-shimmer", source: "guitar", preset: Some("Shimmer Heaven"), snapshots: &[] },
    Sample { stem: "synth-rising-smoke", source: "synth", preset: Some("Rising Smoke"), snapshots: &[] },
    Sample { stem: "synth-falling-ghosts", source: "synth", preset: Some("Falling Ghosts"), snapshots: &[] },
    Sample { stem: "synth-bloom", source: "synth", preset: Some("Bloom"), snapshots: &[] },
    Sample { stem: "drums-crystal-edges", source: "drums", preset: Some("Crystal Edges"), snapshots: &[] },
    Sample { stem: "drums-8bit-ghost", source: "drums", preset: Some("8-bit Ghost"), snapshots: &[] },
    Sample { stem: "drums-mirror-world", source: "drums", preset: Some("Mirror World"), snapshots: &[] },
    Sample { stem: "guitar-seasick", source: "guitar", preset: Some("Seasick"), snapshots: &[] },
    Sample { stem: "synth-crystallizing-tail", source: "synth", preset: Some("Crystallizing Tail"), snapshots: &[] },
    Sample { stem: "guitar-escher-stairs", source: "guitar", preset: Some("Escher Stairs"), snapshots: &[] },
    Sample { stem: "drums-neon-outline", source: "drums", preset: Some("Neon Outline"), snapshots: &[] },
    Sample { stem: "drums-shattered-mirror", source: "drums", preset: Some("Shattered Mirror"), snapshots: &[] },
    Sample { stem: "synth-lens-flare", source: "synth", preset: Some("Lens Flare"), snapshots: &[] },
    Sample { stem: "guitar-hall-of-mirrors", source: "guitar", preset: Some("Hall of Mirrors"), snapshots: &[] },
    Sample { stem: "synth-halo-choir", source: "synth", preset: Some("Halo Choir"), snapshots: &[] },
    Sample { stem: "guitar-underwater-bells", source: "guitar", preset: Some("Underwater Bells"), snapshots: &[] },
    Sample { stem: "drums-scattered-echoes", source: "drums", preset: Some("Scattered Echoes"), snapshots: &[] },
    Sample { stem: "drums-spectral-chirp", source: "drums", preset: Some("Spectral Chirp"), snapshots: &[] },
    Sample { stem: "synth-wavefolder", source: "synth", preset: Some("Wavefolder"), snapshots: &[] },
    Sample { stem: "guitar-neon-rings", source: "guitar", preset: Some("Neon Rings"), snapshots: &[] },
    Sample { stem: "drums-glitter", source: "drums", preset: Some("Glitter"), snapshots: &[] },
    Sample { stem: "synth-barber-pole", source: "synth", preset: Some("Barber Pole"), snapshots: &[] },
    Sample { stem: "guitar-dissolve", source: "guitar", preset: Some("Dissolve"), snapshots: &[] },
    Sample { stem: "guitar-frozen", source: "guitar", preset: Some("Frozen Drone"), snapshots: &[0.45, 1.6, 2.75] },
    Sample { stem: "drums-spider-echoes", source: "drums", preset: Some("Spider Echoes"), snapshots: &[] },
    Sample { stem: "drums-glitch-spider", source: "drums", preset: Some("Glitch Spider"), snapshots: &[] },
    Sample { stem: "guitar-rising-swarm", source: "guitar", preset: Some("Rising Swarm"), snapshots: &[] },
    Sample { stem: "guitar-frozen-web", source: "guitar", preset: Some("Frozen Web"), snapshots: &[] },
    Sample { stem: "synth-crystal-choir", source: "synth", preset: Some("Crystal Choir"), snapshots: &[] },
    Sample { stem: "drums-scale-runner", source: "drums", preset: Some("Scale Runner"), snapshots: &[] },
];

/// Run `input` (mono) through the engine with `preset`, firing snapshots at the given times.
fn process(input: &[f32], preset: &Preset, snapshots: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let triggers = Arc::new(Triggers::default());
    let mut engine = Engine::new(2, SR, BLOCK, None, triggers.clone());
    let settings = preset.settings();
    let (mut l, mut r) = (input.to_vec(), input.to_vec());
    let mut next = 0;
    for start in (0..input.len()).step_by(BLOCK) {
        let end = (start + BLOCK).min(input.len());
        while next < snapshots.len() && (snapshots[next] * SR) as usize <= end {
            triggers.snapshot();
            next += 1;
        }
        engine.process(&mut [&mut l[start..end], &mut r[start..end]], &settings, false);
    }
    (l, r)
}

/// Peak-normalize both channels to -1 dBFS, and fade out the last 0.4 s.
fn finish(l: &mut [f32], r: &mut [f32]) {
    let peak = l.iter().chain(r.iter()).fold(1e-9f32, |m, x| m.max(x.abs()));
    let g = 10f32.powf(-1.0 / 20.0) / peak;
    let fade = (0.4 * SR) as usize;
    let n = l.len();
    for i in 0..n {
        let f = ((n - i) as f32 / fade as f32).min(1.0);
        l[i] *= g * f;
        r[i] *= g * f;
    }
}

fn write_wav(path: &Path, l: &[f32], r: &[f32]) {
    let spec = hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).expect("create wav");
    for (a, b) in l.iter().zip(r) {
        w.write_sample((a.clamp(-1.0, 1.0) * 32767.0) as i16).unwrap();
        w.write_sample((b.clamp(-1.0, 1.0) * 32767.0) as i16).unwrap();
    }
    w.finalize().unwrap();
}

fn to_mp3(wav: &Path, mp3: &Path) -> bool {
    let quiet = || std::process::Stdio::null();
    let lame = std::process::Command::new("lame")
        .args(["--silent", "-b", "160"])
        .arg(wav)
        .arg(mp3)
        .stderr(quiet())
        .status();
    if lame.map(|s| s.success()).unwrap_or(false) {
        return true;
    }
    std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(wav)
        .args(["-codec:a", "libmp3lame", "-b:a", "160k"])
        .arg(mp3)
        .stderr(quiet())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// A log-frequency spectrogram of `x` in the app's Magma palette.
fn spectrogram_png(path: &Path, x: &[f32], img_w: usize, img_h: usize) {
    let n = 2048;
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let window: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos()).collect();
    let gain = window.iter().sum::<f32>() / 2.0;
    let mut buf = fft.make_input_vec();
    let mut spec = fft.make_output_vec();
    let lut = Palette::Magma.lut();
    let hop = x.len().saturating_sub(n) as f32 / (img_w - 1) as f32;
    let hz_to_bin = n as f32 / SR;
    let mut img = vec![0u8; img_w * img_h * 3];
    for col in 0..img_w {
        let start = (col as f32 * hop) as usize;
        for (i, b) in buf.iter_mut().enumerate() {
            *b = x.get(start + i).copied().unwrap_or(0.0) * window[i];
        }
        fft.process(&mut buf, &mut spec).unwrap();
        for row in 0..img_h {
            // each row covers a log-spaced band; take its loudest bin (at least one)
            let f0 = MIN_HZ * (MAX_HZ / MIN_HZ).powf(row as f32 / img_h as f32);
            let f1 = MIN_HZ * (MAX_HZ / MIN_HZ).powf((row + 1) as f32 / img_h as f32);
            let (b0, b1) = ((f0 * hz_to_bin) as usize, ((f1 * hz_to_bin) as usize).max((f0 * hz_to_bin) as usize + 1));
            let m = spec[b0..b1.min(spec.len())].iter().map(|c| c.norm()).fold(0.0f32, f32::max);
            let db = 20.0 * (m / gain).max(1e-9).log10();
            let idx = (((db - DB_FLOOR) / -DB_FLOOR).clamp(0.0, 1.0) * 255.0) as usize;
            let c = lut[idx];
            let at = ((img_h - 1 - row) * img_w + col) * 3;
            img[at..at + 3].copy_from_slice(&[c.r(), c.g(), c.b()]);
        }
    }
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img_w as u32, img_h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&img).unwrap();
}

/// Every factory preset has at least one sample, so the README can list them all.
fn check_coverage(presets: &[Preset]) {
    for p in presets {
        assert!(SAMPLES.iter().any(|s| s.preset == Some(p.name.as_str())), "no demo sample for preset {}", p.name);
    }
}

/// The click track dry and through every showcase, not normalized, so level changes show.
fn manual(out: &Path) {
    std::fs::create_dir_all(out).expect("create output dir");
    let input = demo::source(showcase::SOURCE, SR, MANUAL_SECONDS).expect("known source");
    let path = out.join("clicks-dry.png");
    spectrogram_png(&path, &input, MANUAL_W, MANUAL_H);
    // the settings captions, for scripts/manual_modules.py
    let json: Vec<String> = showcase::all()
        .iter()
        .map(|s| format!("  {{\"name\": \"{}\", \"card\": \"{}\", \"after\": \"{}\", \"dry_before\": {}}}", s.name, s.card, s.caption, s.before().is_none()))
        .collect();
    std::fs::write(out.join("showcases.json"), format!("[\n{}\n]\n", json.join(",\n"))).expect("write showcases.json");
    for s in showcase::all() {
        let (l, r) = process(&input, &s.sound, s.snapshots);
        let mono: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
        spectrogram_png(&out.join(format!("{}-after.png", s.name)), &mono, MANUAL_W, MANUAL_H);
        let before = match s.before() {
            Some(p) => {
                let (l, r) = process(&input, &p, &[]);
                l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect()
            }
            None => input.clone(),
        };
        spectrogram_png(&out.join(format!("{}-before.png", s.name)), &before, MANUAL_W, MANUAL_H);
        // one "name:card title" line per showcase, read by scripts/build-manual-media.sh
        println!("{}:{}", s.name, s.card);
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--manual") {
        args.remove(0);
        manual(&args.first().map(PathBuf::from).unwrap_or_else(|| "docs/manual/fx".into()));
        return;
    }
    let out: PathBuf = args.first().map(PathBuf::from).unwrap_or_else(|| "docs/media".into());
    std::fs::create_dir_all(&out).expect("create output dir");
    let tmp = std::env::temp_dir().join("spectromorph-demos");
    std::fs::create_dir_all(&tmp).unwrap();
    let presets = factory();
    check_coverage(&presets);
    for s in SAMPLES {
        let input = demo::source(s.source, SR, SECONDS).expect("known source");
        let (mut l, mut r) = match s.preset {
            None => (input.clone(), input.clone()),
            Some(name) => {
                let p = presets.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no preset {name}"));
                process(&input, p, s.snapshots)
            }
        };
        finish(&mut l, &mut r);
        let mono: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
        spectrogram_png(&out.join(format!("{}.png", s.stem)), &mono, IMG_W, IMG_H);
        let wav = tmp.join(format!("{}.wav", s.stem));
        write_wav(&wav, &l, &r);
        let mp3 = out.join(format!("{}.mp3", s.stem));
        if to_mp3(&wav, &mp3) {
            println!("{}", mp3.display());
        } else {
            let keep = out.join(format!("{}.wav", s.stem));
            std::fs::copy(&wav, &keep).unwrap();
            println!("{} (no MP3 encoder found, kept WAV)", keep.display());
        }
    }
}
