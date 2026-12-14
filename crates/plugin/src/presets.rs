//! Presets: a set of factory sounds built into the binary, plus user presets
//! saved as small JSON files that anyone can read, edit or share.
//!
//! A preset stores every parameter by its stable id (`specs::Spec::id`), so
//! adding a parameter later keeps old files loading. A missing value falls back
//! to the default, and unknown ids are ignored.

use crate::specs::{self, P, SPECS};
use serde::{Deserialize, Serialize};
use spectral_core::{ChainOrder, FFT_SIZES};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    /// Plain values in `SPECS` order.
    pub values: Vec<f32>,
    pub blend_sum: bool,
    /// Index into `FFT_SIZES`.
    pub fft_index: usize,
    /// Order of the image effects, which are off, and which run in the loop.
    pub chain: ChainOrder,
}

/// The on-disk format.
#[derive(Serialize, Deserialize)]
struct PresetFile {
    name: String,
    #[serde(default)]
    blend: String,
    #[serde(default)]
    fft: usize,
    #[serde(default)]
    params: BTreeMap<String, f32>,
    #[serde(default)]
    chain: Option<ChainJson>,
}

/// A [`ChainOrder`] as readable JSON: unit names in order, plus the names that
/// are switched off and the names placed inside the loop. Unknown names are
/// skipped and missing units keep their default place.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ChainJson {
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
    #[serde(default, rename = "loop", skip_serializing_if = "Vec::is_empty")]
    pub in_loop: Vec<String>,
}

impl ChainJson {
    pub fn from_order(c: &ChainOrder) -> Self {
        let names = |mask: u16| c.iter().filter(|id| mask & (1 << id) != 0).map(|id| ChainOrder::name(id).to_string()).collect();
        Self { order: c.iter().map(|id| ChainOrder::name(id).to_string()).collect(), off: names(c.off), in_loop: names(c.in_loop) }
    }

    /// `order` lists the rack, in order; units not listed are not in the rack.
    pub fn to_order(&self) -> ChainOrder {
        let ids = |v: &[String]| v.iter().filter_map(|n| ChainOrder::from_name(n.trim())).collect::<Vec<u8>>();
        let mut c = ChainOrder::with_rack(&ids(&self.order));
        for id in ids(&self.off) {
            if c.in_rack(id) {
                c.set_off(id, true);
            }
        }
        for id in ids(&self.in_loop) {
            if c.in_rack(id) {
                c.set_in_loop(id, true);
            }
        }
        c
    }
}

impl Preset {
    /// Every parameter at its default (the "Init" sound): a hall-like tail with FFT
    /// 4096 for pitch accuracy, Sum blend so held notes (not clicks) build the tail,
    /// and the pre-delay at its default, long enough for the classic window.
    pub fn init(name: &str) -> Self {
        Self { name: name.into(), values: SPECS.iter().map(|s| s.default).collect(), blend_sum: true, fft_index: 3, chain: ChainOrder::default() }
    }

    /// The crisp, low-latency base most factory sounds are built on: FFT 1024, Max blend
    /// and 3 ms pre-delay, so the image effects follow every hit closely.
    pub(crate) fn tight(name: &str) -> Self {
        Self { blend_sum: false, ..Self::init(name) }.fft(1024).with(P::PreDelay, 3.0)
    }

    pub(crate) fn with(mut self, p: P, v: f32) -> Self {
        let i = specs::index(p);
        self.values[i] = v.clamp(SPECS[i].min, SPECS[i].max);
        self
    }

    pub(crate) fn fft(mut self, size: usize) -> Self {
        self.fft_index = FFT_SIZES.iter().position(|&n| n == size).unwrap_or(1);
        self
    }

    fn sum(mut self) -> Self {
        self.blend_sum = true;
        self
    }

    /// Set the image-effect order by unit name (see [`spectral_core::order::NAMES`]).
    pub(crate) fn order(mut self, names: &[&str]) -> Self {
        self.chain = ChainJson { order: names.iter().map(|n| n.to_string()).collect(), ..Default::default() }.to_order();
        self
    }

    /// Add these units to the end of the rack.
    fn add(mut self, names: &[&str]) -> Self {
        for n in names {
            if let Some(id) = ChainOrder::from_name(n) {
                self.chain.add(id);
            }
        }
        self
    }

    /// Place these units inside the feedback loop (experimental), adding them to the rack if needed.
    fn in_loop(mut self, names: &[&str]) -> Self {
        for n in names {
            if let Some(id) = ChainOrder::from_name(n) {
                self.chain.add(id);
                self.chain.set_in_loop(id, true);
            }
        }
        self
    }

    pub fn get(&self, p: P) -> f32 {
        self.values[specs::index(p)]
    }

    /// Engine settings for this sound (stereo input, not bypassed).
    pub fn settings(&self) -> crate::engine::Settings {
        let blend = if self.blend_sum { spectral_core::BlendMode::Sum } else { spectral_core::BlendMode::Max };
        crate::engine::Settings {
            uniforms: spectral_core::Uniforms { chain: self.chain, ..specs::uniforms(|p| self.get(p), blend) },
            fft_index: self.fft_index,
            mix: self.get(P::Mix),
            gain_db: self.get(P::Gain),
            predelay_ms: self.get(P::PreDelay),
            ..Default::default()
        }
    }

    pub fn to_json(&self) -> String {
        let file = PresetFile {
            name: self.name.clone(),
            blend: if self.blend_sum { "sum" } else { "max" }.into(),
            fft: FFT_SIZES[self.fft_index.min(FFT_SIZES.len() - 1)],
            params: SPECS.iter().zip(&self.values).map(|(s, &v)| (s.id.to_string(), v)).collect(),
            chain: Some(ChainJson::from_order(&self.chain)),
        };
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let f: PresetFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut p = Preset::init(f.name.trim());
        for (i, s) in SPECS.iter().enumerate() {
            if let Some(&v) = f.params.get(s.id) {
                if v.is_finite() {
                    p.values[i] = v.clamp(s.min, s.max);
                }
            }
        }
        p.blend_sum = f.blend.eq_ignore_ascii_case("sum");
        p = p.fft(if f.fft == 0 { 1024 } else { f.fft });
        p.chain = f.chain.map(|c| c.to_order()).unwrap_or_default();
        if p.name.is_empty() {
            return Err("preset has no name".into());
        }
        Ok(p)
    }

    /// Whether two presets sound the same (names aside).
    pub fn same_sound(&self, other: &Preset) -> bool {
        self.blend_sum == other.blend_sum
            && self.fft_index == other.fft_index
            && self.chain == other.chain
            && SPECS.iter().zip(self.values.iter().zip(&other.values)).all(|(s, (a, b))| {
                // knobs move in tiny steps, so allow 0.1 % of the range
                (a - b).abs() <= (s.max - s.min) * 1e-3
            })
    }
}

/// The built-in sounds, from plain reverbs to the stranger image effects.
pub fn factory() -> Vec<Preset> {
    use P::*;
    vec![
        Preset::init("Init"),
        Preset::tight("Small Room").with(Decay, 0.8).with(Damping, 0.55).with(Mix, 0.35).with(PreDelay, 3.0),
        Preset::tight("Plate Tail").with(Decay, 2.5).with(Damping, 0.2).with(Mix, 0.4).with(PreDelay, 12.0),
        // notes ring on at their pitch, slowly chorused, and fade over the decay
        Preset::init("Guitar Hall").with(Decay, 3.5).with(Damping, 0.45).with(Mix, 0.35),
        Preset::tight("Cathedral")
            .with(Decay, 12.0)
            .with(Damping, 0.45)
            .with(Smear, 0.3)
            .with(Mix, 0.55)
            .with(PreDelay, 45.0)
            .fft(2048),
        Preset::tight("Endless Pad")
            .with(Decay, 30.0)
            .with(Damping, 0.25)
            .with(Smear, 0.65)
            .with(Mix, 0.7)
            .with(PreDelay, 80.0)
            .fft(4096),
        Preset::tight("Tape Slap").with(Decay, 0.35).with(Damping, 0.65).with(Mix, 0.45).with(PreDelay, 120.0),
        Preset::tight("Tight Halo")
            .with(Decay, 1.5)
            .with(Glow, 0.35)
            .with(GlowThreshold, -36.0)
            .with(Mix, 0.4)
            .with(PreDelay, 1.5)
            .fft(2048),
        Preset::tight("Shimmer Heaven")
            .with(Decay, 8.0)
            .with(Damping, 0.15)
            .with(Shimmer, 0.55)
            .with(Glow, 0.3)
            .with(Mix, 0.5)
            .with(PreDelay, 30.0)
            .fft(2048),
        Preset::tight("Rising Smoke").with(Decay, 6.0).with(Glide, 5.0).with(Smear, 0.3).with(Mix, 0.5),
        Preset::tight("Falling Ghosts").with(Decay, 6.0).with(Glide, -8.0).with(Diffusion, 0.6).with(Mix, 0.5),
        Preset::tight("Bloom")
            .with(Decay, 4.0)
            .with(Glow, 0.75)
            .with(GlowThreshold, -42.0)
            .with(GlowSize, 0.6)
            .with(Mix, 0.5)
            .sum(),
        Preset::tight("Crystal Edges")
            .with(Decay, 2.0)
            .with(Edges, 0.7)
            .with(Sharpen, 0.6)
            .with(Contrast, 0.4)
            .with(Mix, 0.5),
        // glow before the pixels, so the bloom is quantized too
        Preset::tight("8-bit Ghost")
            .with(Decay, 2.0)
            .with(Glow, 0.4)
            .with(GlowThreshold, -40.0)
            .with(PixelFreq, 12.0)
            .with(PixelTime, 60.0)
            .with(Posterize, 0.6)
            .with(Mix, 0.6)
            .order(&["glow", "pixelate", "posterize", "edges", "shape", "geometry"]),
        Preset::tight("Mirror World").with(Decay, 4.0).with(Mirror, 0.6).with(MirrorHz, 1200.0).with(Mix, 0.5),
        Preset::tight("Seasick")
            .with(Decay, 5.0)
            .with(Wobble, 0.6)
            .with(WobbleHz, 0.3)
            .with(Warp, 0.2)
            .with(Mix, 0.55),
        // experimental: pixels inside the loop, so every repeat of the tail is re-quantized
        Preset::tight("Crystallizing Tail")
            .with(Decay, 6.0)
            .with(Damping, 0.2)
            .with(Diffusion, 0.4)
            .with(PixelFreq, 10.0)
            .with(PixelTime, 80.0)
            .with(Posterize, 0.5)
            .with(Mix, 0.55)
            .fft(2048)
            .in_loop(&["pixelate", "posterize"]),
        // experimental: warp inside the loop, so each repeat is stretched again (fans out from 1 kHz)
        Preset::tight("Escher Stairs")
            .with(Decay, 2.5)
            .with(Damping, 0.3)
            .with(Diffusion, 0.3)
            .with(Warp, 0.006)
            .with(Mix, 0.5)
            .fft(2048)
            .in_loop(&["geometry"]),
        // ---- the chain, reordered ----
        // edges first, then a wide glow: only the attacks light up, like neon tubes
        Preset::tight("Neon Outline")
            .with(Decay, 1.8)
            .with(Edges, 0.75)
            .with(Glow, 0.7)
            .with(GlowThreshold, -48.0)
            .with(GlowSize, 0.55)
            .with(Mix, 0.5)
            .order(&["edges", "glow", "shape", "pixelate", "posterize", "geometry"]),
        // mirror first, then pixelate: the flipped spectrum shatters into blocks
        Preset::tight("Shattered Mirror")
            .with(Decay, 3.0)
            .with(Mirror, 0.7)
            .with(MirrorHz, 900.0)
            .with(PixelFreq, 8.0)
            .with(PixelTime, 30.0)
            .with(Mix, 0.5)
            .order(&["geometry", "pixelate", "edges", "shape", "posterize", "glow"]),
        // glow, then contrast: the halo is pulled back into hard, bright points
        Preset::tight("Lens Flare")
            .with(Decay, 4.0)
            .with(Damping, 0.2)
            .with(Glow, 0.8)
            .with(GlowThreshold, -45.0)
            .with(GlowSize, 0.8)
            .with(Contrast, 0.6)
            .with(Sharpen, 0.4)
            .with(Mix, 0.5)
            .fft(2048)
            .order(&["glow", "shape", "edges", "pixelate", "posterize", "geometry"]),
        // ---- Loop FX (experimental) ----
        // mirror on every repeat: the tail keeps folding around 1.5 kHz, filling in mirror-image partials
        Preset::tight("Hall of Mirrors")
            .with(Decay, 6.0)
            .with(Damping, 0.2)
            .with(Diffusion, 0.3)
            .with(Mirror, 0.35)
            .with(MirrorHz, 1500.0)
            .with(Mix, 0.55)
            .fft(2048)
            .in_loop(&["geometry"]),
        // glow on every repeat: partials keep blooming into their neighbours, a breathy choir
        Preset::tight("Halo Choir")
            .with(Decay, 9.0)
            .with(Damping, 0.3)
            .with(Shimmer, 0.2)
            .with(Glow, 0.6)
            .with(GlowThreshold, -55.0)
            .with(GlowSize, 0.25)
            .with(Mix, 0.6)
            .fft(2048)
            .in_loop(&["glow"]),
        // wobble on every repeat: the tail drifts further each time, like bells under water
        Preset::tight("Underwater Bells")
            .with(Decay, 5.0)
            .with(Damping, 0.35)
            .with(Diffusion, 0.25)
            .with(Wobble, 0.12)
            .with(WobbleHz, 0.4)
            .with(Glow, 0.3)
            .with(GlowThreshold, -40.0)
            .with(Mix, 0.55)
            .fft(2048)
            .in_loop(&["geometry"]),
        // ---- image effects II ----
        // each band of the tail arrives at its own random time, re-rolled twice a second
        Preset::tight("Scattered Echoes")
            .with(Decay, 1.2)
            .with(Damping, 0.3)
            .with(DispTime, 350.0)
            .with(DispBands, 12.0)
            .with(DispRate, 0.5)
            .with(Mix, 0.5)
            .add(&["displace"]),
        // the highs arrive later than the lows: every hit becomes a rising sweep
        Preset::tight("Spectral Chirp")
            .with(Decay, 0.8)
            .with(DispTime, 400.0)
            .with(DispBands, 16.0)
            .with(DispShape, 1.0)
            .with(Mix, 0.55)
            .add(&["displace"]),
        // the loudest partials fold back down, the middle levels light up: a hollow, inside-out tail
        Preset::tight("Wavefolder")
            .with(Decay, 3.0)
            .with(Damping, 0.3)
            .with(Fold, 2.0)
            .with(FoldFloor, -48.0)
            .with(Mix, 0.5)
            .add(&["fold"]),
        // hard saw wraps, then glow: the levels loop into bright contour rings
        Preset::tight("Neon Rings")
            .with(Decay, 3.5)
            .with(Fold, 3.0)
            .with(FoldShape, 1.0)
            .with(FoldFloor, -48.0)
            .with(Glow, 0.5)
            .with(GlowThreshold, -45.0)
            .with(Mix, 0.5)
            .order(&["edges", "shape", "pixelate", "posterize", "geometry", "fold", "glow"]),
        // 1-bit error diffusion: the tail breaks into sparkling points
        Preset::tight("Glitter")
            .with(Decay, 1.0)
            .with(Damping, 0.2)
            .with(Dither, 1.0)
            .with(DitherLevels, 2.0)
            .with(Mix, 0.5)
            .add(&["dither"]),
        // stripes that scroll up the spectrum forever over a long tail
        Preset::tight("Barber Pole")
            .with(Decay, 10.0)
            .with(Damping, 0.25)
            .with(Scan, 1.0)
            .with(ScanLines, 2.0)
            .with(ScanWidth, 0.35)
            .with(ScanRate, 0.4)
            .with(Mix, 0.6)
            .fft(2048)
            .add(&["scanlines"]),
        // experimental: dither on every repeat, so the tail dissolves into sparks as it fades
        Preset::tight("Dissolve")
            .with(Decay, 6.0)
            .with(Damping, 0.25)
            .with(Dither, 0.35)
            .with(DitherLevels, 4.0)
            .with(Mix, 0.55)
            .fft(2048)
            .in_loop(&["dither"]),
        // octave stops: every note doubled one and two octaves up, quieter each time
        Preset::tight("Octave Organ")
            .with(Decay, 2.5)
            .with(Damping, 0.3)
            .with(StackCopies, 2.0)
            .with(StackInterval, 12.0)
            .with(StackFalloff, -7.0)
            .with(StackDetune, 6.0)
            .with(Mix, 0.5)
            .fft(2048)
            .add(&["stack"]),
        // a beat-repeat that climbs: each 1/16-ish slice comes back a fourth higher, gated short
        Preset::tight("Glitch Repeat")
            .with(Decay, 0.3)
            .with(StutLen, 110.0)
            .with(StutRepeats, 3.0)
            .with(StutStep, 5.0)
            .with(StutGate, 0.6)
            .with(Mix, 0.6)
            .add(&["stutter"]),
        // only the eight strongest partials ring on: any sound becomes a glassy sine chord
        Preset::init("Pure Partials")
            .with(Decay, 6.0)
            .with(Damping, 0.2)
            .with(PartCount, 8.0)
            .with(PartBalance, 1.0)
            .with(PartSmooth, 0.6)
            .with(Mix, 0.5)
            .add(&["partials"]),
        // one octave of the sound tiled across the spectrum, mirrored, with a bloom on top
        Preset::tight("Kaleido Bells")
            .with(Decay, 4.0)
            .with(Damping, 0.35)
            .with(KalMix, 0.85)
            .with(KalCenter, 700.0)
            .with(KalWidth, 0.75)
            .with(Glow, 0.4)
            .with(GlowThreshold, -45.0)
            .with(Mix, 0.5)
            .fft(2048)
            .order(&["edges", "shape", "pixelate", "posterize", "geometry", "kaleidoscope", "glow"]),
        Preset::tight("Frozen Drone")
            .with(Decay, 5.0)
            .with(Diffusion, 0.3)
            .with(SnapMax, 6.0)
            .with(SnapLevel, 0.0)
            .with(SnapRelease, 8.0)
            .with(Mix, 0.6)
            .fft(4096),
        // the granular spider: soft copies of each hit, a beat apart
        Preset::tight("Spider Echoes")
            .with(Decay, 1.2)
            .with(Damping, 0.35)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.8)
            .with(GrRate, 2.0)
            .with(GrRoam, 0.5)
            .with(GrArmsMin, 2.0)
            .with(GrArmsMax, 3.0)
            .with(GrWidthMin, 90.0)
            .with(GrWidthMax, 90.0)
            .with(GrHeightMin, 10.0)
            .with(GrHeightMax, 10.0)
            .with(GrRepeatsMin, 3.0)
            .with(GrRepeatsMax, 3.0)
            .with(GrDistMin, 250.0)
            .with(GrDistMax, 250.0)
            .with(GrBlurT, 0.3)
            .with(GrBlurF, 0.3)
            .with(Mix, 0.5),
        // fragments pasted as is, at random sizes and distances: stutters and cut-ups
        Preset::tight("Glitch Spider")
            .with(Decay, 0.5)
            .with(Damping, 0.3)
            .with(GrOn, 1.0)
            .with(GrLevel, 1.0)
            .with(GrRate, 4.0)
            .with(GrRoam, 0.8)
            .with(GrBlend, 0.0)
            .with(GrArmsMin, 1.0)
            .with(GrArmsMax, 4.0)
            .with(GrWidthMin, 40.0)
            .with(GrWidthMax, 140.0)
            .with(GrHeightMin, 6.0)
            .with(GrHeightMax, 18.0)
            .with(GrRepeatsMin, 1.0)
            .with(GrRepeatsMax, 4.0)
            .with(GrDistMin, 40.0)
            .with(GrDistMax, 400.0)
            .with(GrOffsetMin, -7.0)
            .with(GrOffsetMax, 7.0)
            .with(Mix, 0.6),
        // each copy a fourth higher than the last, and the copies are copied again
        Preset::tight("Rising Swarm")
            .with(Decay, 2.5)
            .with(Damping, 0.3)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.7)
            .with(GrRate, 2.0)
            .with(GrRoam, 0.4)
            .with(GrBlend, 2.0)
            .with(GrArmsMin, 3.0)
            .with(GrArmsMax, 3.0)
            .with(GrWidthMin, 120.0)
            .with(GrWidthMax, 120.0)
            .with(GrHeightMin, 5.0)
            .with(GrHeightMax, 5.0)
            .with(GrRepeatsMin, 4.0)
            .with(GrRepeatsMax, 4.0)
            .with(GrDistMin, 180.0)
            .with(GrDistMax, 180.0)
            .with(GrOffsetMin, 5.0)
            .with(GrOffsetMax, 5.0)
            .with(GrFeedback, 0.4)
            .with(GrBlurF, 0.2)
            .with(Mix, 0.55)
            .fft(2048),
        // Auto Freeze: bands of the guitar caught mid-note and left hanging
        Preset::tight("Frozen Web")
            .with(Decay, 2.0)
            .with(Damping, 0.3)
            .with(Diffusion, 0.9)
            .with(FzOn, 1.0)
            .with(FzLevel, 0.7)
            .with(FzRate, 1.0)
            .with(FzRoam, 0.6)
            .with(FzArmsMin, 2.0)
            .with(FzArmsMax, 4.0)
            .with(FzWidthMin, 150.0)
            .with(FzWidthMax, 150.0)
            .with(FzHeightMin, 3.0)
            .with(FzHeightMax, 6.0)
            .with(FzDecay, 8.0)
            .with(FzBlurF, 0.3)
            .with(Mix, 0.55)
            .fft(4096),
        // held bands tuned onto C major pentatonic: the synth turns into a chord pad
        Preset::tight("Crystal Choir")
            .with(Decay, 3.0)
            .with(Damping, 0.4)
            .with(Diffusion, 0.1)
            .with(FzOn, 1.0)
            .with(FzLevel, 0.8)
            .with(FzRate, 0.7)
            .with(FzRoam, 0.5)
            .with(FzArmsMin, 2.0)
            .with(FzArmsMax, 3.0)
            .with(FzWidthMin, 200.0)
            .with(FzWidthMax, 200.0)
            .with(FzHeightMin, 6.0)
            .with(FzHeightMax, 6.0)
            .with(FzDecay, 10.0)
            .with(FzBlurF, 0.4)
            .with(FzTune, 1.0)
            .with(ScRoot, 0.0)
            .with(ScScale, 8.0)
            .with(Mix, 0.6)
            .fft(4096),
        // copies of each hit climbing A minor, tuned onto its notes
        Preset::tight("Scale Runner")
            .with(Decay, 0.8)
            .with(Damping, 0.3)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.8)
            .with(GrRate, 2.0)
            .with(GrRoam, 0.5)
            .with(GrArmsMin, 2.0)
            .with(GrArmsMax, 2.0)
            .with(GrWidthMin, 80.0)
            .with(GrWidthMax, 80.0)
            .with(GrHeightMin, 12.0)
            .with(GrHeightMax, 12.0)
            .with(GrRepeatsMin, 4.0)
            .with(GrRepeatsMax, 4.0)
            .with(GrDistMin, 150.0)
            .with(GrDistMax, 150.0)
            .with(GrOffsetMin, 2.0)
            .with(GrOffsetMax, 2.0)
            .with(GrBlurT, 0.2)
            .with(GrSnap, 1.0)
            .with(GrTune, 0.7)
            .with(ScRoot, 9.0)
            .with(ScScale, 2.0)
            .with(Mix, 0.55)
            .fft(2048),
        // Granular with Reach: blurred fragments of the last few seconds drift back under the playing
        Preset::tight("Memory Lane")
            .with(Decay, 1.5)
            .with(Damping, 0.4)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.6)
            .with(GrRate, 1.0)
            .with(GrRoam, 0.7)
            .with(GrArmsMin, 2.0)
            .with(GrArmsMax, 3.0)
            .with(GrWidthMin, 150.0)
            .with(GrWidthMax, 300.0)
            .with(GrHeightMin, 8.0)
            .with(GrHeightMax, 14.0)
            .with(GrRepeatsMin, 2.0)
            .with(GrRepeatsMax, 3.0)
            .with(GrDistMin, 200.0)
            .with(GrDistMax, 400.0)
            .with(GrReachMin, 1000.0)
            .with(GrReachMax, 3000.0)
            .with(GrBlurT, 0.5)
            .with(GrBlurF, 0.2)
            .with(Mix, 0.55)
            .fft(2048),
        // earlier phrases cut back in over the present, in place of what is playing
        Preset::tight("Déjà Vu")
            .with(Decay, 0.6)
            .with(Damping, 0.3)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.85)
            .with(GrRate, 0.7)
            .with(GrRoam, 0.3)
            .with(GrBlend, 0.0)
            .with(GrArmsMin, 1.0)
            .with(GrArmsMax, 1.0)
            .with(GrWidthMin, 300.0)
            .with(GrWidthMax, 500.0)
            .with(GrHeightMin, 18.0)
            .with(GrHeightMax, 24.0)
            .with(GrRepeatsMin, 2.0)
            .with(GrRepeatsMax, 2.0)
            .with(GrDistMin, 500.0)
            .with(GrDistMax, 500.0)
            .with(GrReachMin, 2000.0)
            .with(GrReachMax, 4000.0)
            .with(Mix, 0.6)
            .fft(2048),
        // every hit climbs in octave echoes
        Preset::tight("Octave Ladder")
            .with(Decay, 0.5)
            .with(Damping, 0.3)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.9)
            .with(GrRate, 4.0)
            .with(GrRoam, 0.5)
            .with(GrArmsMin, 1.0)
            .with(GrArmsMax, 3.0)
            .with(GrWidthMin, 100.0)
            .with(GrWidthMax, 150.0)
            .with(GrHeightMin, 10.0)
            .with(GrHeightMax, 14.0)
            .with(GrRepeatsMin, 3.0)
            .with(GrRepeatsMax, 3.0)
            .with(GrDistMin, 125.0)
            .with(GrDistMax, 125.0)
            .with(GrOffsetMin, 12.0)
            .with(GrOffsetMax, 12.0)
            .with(GrSnap, 1.0)
            .with(Mix, 0.55)
            .fft(2048),
        // copies sprinkle downward, a minor third at a time
        Preset::tight("Falling Leaves")
            .with(Decay, 2.0)
            .with(Damping, 0.5)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.65)
            .with(GrRate, 1.5)
            .with(GrRoam, 0.8)
            .with(GrArmsMin, 2.0)
            .with(GrArmsMax, 4.0)
            .with(GrWidthMin, 50.0)
            .with(GrWidthMax, 100.0)
            .with(GrHeightMin, 4.0)
            .with(GrHeightMax, 8.0)
            .with(GrRepeatsMin, 5.0)
            .with(GrRepeatsMax, 6.0)
            .with(GrDistMin, 110.0)
            .with(GrDistMax, 160.0)
            .with(GrOffsetMin, -3.0)
            .with(GrOffsetMax, -3.0)
            .with(GrBlurT, 0.3)
            .with(GrBlurF, 0.3)
            .with(Mix, 0.55)
            .fft(2048),
        // many tiny fragments scattered in pitch and time: a granular cloud
        Preset::tight("Grain Cloud")
            .with(Decay, 3.0)
            .with(Damping, 0.4)
            .with(Diffusion, 0.4)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.6)
            .with(GrRate, 8.0)
            .with(GrRoam, 1.0)
            .with(GrArmsMin, 6.0)
            .with(GrArmsMax, 8.0)
            .with(GrWidthMin, 20.0)
            .with(GrWidthMax, 40.0)
            .with(GrHeightMin, 3.0)
            .with(GrHeightMax, 8.0)
            .with(GrRepeatsMin, 2.0)
            .with(GrRepeatsMax, 4.0)
            .with(GrDistMin, 40.0)
            .with(GrDistMax, 300.0)
            .with(GrOffsetMin, -12.0)
            .with(GrOffsetMax, 12.0)
            .with(GrReachMin, 0.0)
            .with(GrReachMax, 1500.0)
            .with(GrBlurT, 0.4)
            .with(GrBlurF, 0.4)
            .with(Mix, 0.6)
            .fft(2048),
        // short slices fired back in rapid bursts, over what is playing
        Preset::tight("Stutter Gun")
            .with(Decay, 0.3)
            .with(Damping, 0.2)
            .with(GrOn, 1.0)
            .with(GrLevel, 0.9)
            .with(GrRate, 0.8)
            .with(GrRoam, 0.2)
            .with(GrBlend, 0.0)
            .with(GrArmsMin, 1.0)
            .with(GrArmsMax, 1.0)
            .with(GrWidthMin, 50.0)
            .with(GrWidthMax, 80.0)
            .with(GrHeightMin, 24.0)
            .with(GrHeightMax, 24.0)
            .with(GrRepeatsMin, 8.0)
            .with(GrRepeatsMax, 8.0)
            .with(GrDistMin, 60.0)
            .with(GrDistMax, 60.0)
            .with(Mix, 0.65)
            .fft(1024),
        // Auto Freeze: every note keeps ringing, slowly piling into a pad
        Preset::tight("Endless Sustain")
            .with(Decay, 2.0)
            .with(Damping, 0.4)
            .with(Diffusion, 0.3)
            .with(FzOn, 1.0)
            .with(FzLevel, 0.7)
            .with(FzRate, 0.5)
            .with(FzRoam, 0.5)
            .with(FzArmsMin, 2.0)
            .with(FzArmsMax, 3.0)
            .with(FzWidthMin, 200.0)
            .with(FzWidthMax, 300.0)
            .with(FzHeightMin, 12.0)
            .with(FzHeightMax, 18.0)
            .with(FzDecay, 20.0)
            .with(FzBlurF, 0.4)
            .with(Mix, 0.55)
            .fft(4096),
        // thin slivers held for a moment and let go: twinkling partials
        Preset::tight("Glass Shards")
            .with(Decay, 1.0)
            .with(Damping, 0.2)
            .with(FzOn, 1.0)
            .with(FzLevel, 0.8)
            .with(FzRate, 3.0)
            .with(FzRoam, 0.9)
            .with(FzArmsMin, 4.0)
            .with(FzArmsMax, 6.0)
            .with(FzWidthMin, 60.0)
            .with(FzWidthMax, 100.0)
            .with(FzHeightMin, 1.0)
            .with(FzHeightMax, 2.0)
            .with(FzDecay, 2.0)
            .with(Mix, 0.55)
            .fft(4096),
        // a slow, quiet drone of held bands under the dry sound
        Preset::tight("Ghost Drone")
            .with(Decay, 4.0)
            .with(Damping, 0.6)
            .with(Diffusion, 0.5)
            .with(FzOn, 1.0)
            .with(FzLevel, 0.45)
            .with(FzRate, 0.25)
            .with(FzRoam, 0.3)
            .with(FzArmsMin, 2.0)
            .with(FzArmsMax, 2.0)
            .with(FzWidthMin, 300.0)
            .with(FzWidthMax, 500.0)
            .with(FzHeightMin, 18.0)
            .with(FzHeightMax, 24.0)
            .with(FzDecay, 30.0)
            .with(FzBlurF, 0.6)
            .with(Mix, 0.5)
            .fft(4096),
        // stepped holds four times a second, in place of the sound
        Preset::tight("Sample & Hold")
            .with(Decay, 0.3)
            .with(Damping, 0.2)
            .with(FzOn, 1.0)
            .with(FzLevel, 0.9)
            .with(FzRate, 3.0)
            .with(FzRoam, 0.7)
            .with(FzBlend, 0.0)
            .with(FzArmsMin, 2.0)
            .with(FzArmsMax, 3.0)
            .with(FzWidthMin, 60.0)
            .with(FzWidthMax, 120.0)
            .with(FzHeightMin, 12.0)
            .with(FzHeightMax, 24.0)
            .with(FzDecay, 0.35)
            .with(Mix, 0.7)
            .fft(2048),
        // held bands tuned onto A minor: a haze that stays in key
        Preset::tight("Minor Haze")
            .with(Decay, 3.0)
            .with(Damping, 0.4)
            .with(Diffusion, 0.3)
            .with(FzOn, 1.0)
            .with(FzLevel, 0.7)
            .with(FzRate, 1.0)
            .with(FzRoam, 0.6)
            .with(FzArmsMin, 2.0)
            .with(FzArmsMax, 4.0)
            .with(FzWidthMin, 150.0)
            .with(FzWidthMax, 250.0)
            .with(FzHeightMin, 4.0)
            .with(FzHeightMax, 8.0)
            .with(FzDecay, 8.0)
            .with(FzBlurF, 0.5)
            .with(FzTune, 1.0)
            .with(ScRoot, 9.0)
            .with(ScScale, 2.0)
            .with(Mix, 0.6)
            .fft(4096),
        // tiny grabs held for an instant, six times a second: glitchy frozen stutters
        Preset::tight("Frozen Stutter")
            .with(Decay, 0.3)
            .with(Damping, 0.2)
            .with(FzOn, 1.0)
            .with(FzLevel, 1.0)
            .with(FzRate, 6.0)
            .with(FzRoam, 0.8)
            .with(FzBlend, 0.0)
            .with(FzArmsMin, 2.0)
            .with(FzArmsMax, 3.0)
            .with(FzWidthMin, 30.0)
            .with(FzWidthMax, 60.0)
            .with(FzHeightMin, 12.0)
            .with(FzHeightMax, 24.0)
            .with(FzDecay, 0.5)
            .with(Mix, 0.65)
            .fft(1024),
        // ---- voice: fully wet (Mix 100%), short decay and 3 ms pre-delay, for talking through the live app ----
        // only the noise between the partials: the voice turns into breath
        Preset::tight("Voice Whisper")
            .with(Decay, 0.1)
            .with(Damping, 0.5)
            .with(PartCount, 24.0)
            .with(PartBalance, -1.0)
            .with(PartSmooth, 0.2)
            .with(Mix, 1.0)
            .add(&["partials"]),
        // a handful of held partials: the voice keeps its rhythm but sings a sine-wave drone
        Preset::tight("Voice Robot")
            .with(Decay, 0.1)
            .with(Damping, 0.4)
            .with(PartCount, 6.0)
            .with(PartBalance, 1.0)
            .with(PartSmooth, 0.7)
            .with(Mix, 1.0)
            .fft(2048)
            .add(&["partials"]),
        // the voice with two copies an octave and a fifth-and-octave below: a big, dark layer
        Preset::tight("Voice Demon")
            .with(Decay, 0.1)
            .with(Damping, 0.4)
            .with(StackCopies, 2.0)
            .with(StackInterval, -7.0)
            .with(StackFalloff, -3.0)
            .with(StackDetune, 8.0)
            .with(Mix, 1.0)
            .fft(2048)
            .add(&["stack"]),
        // a bright copy a fifth and an octave above: a cartoon chorus
        Preset::tight("Voice Pixie")
            .with(Decay, 0.1)
            .with(Damping, 0.4)
            .with(StackCopies, 2.0)
            .with(StackInterval, 7.0)
            .with(StackFalloff, -4.0)
            .with(StackDetune, 10.0)
            .with(Mix, 1.0)
            .fft(2048)
            .add(&["stack"]),
        // the spectrum flipped around 1.5 kHz, with a slow wobble: not from around here
        Preset::tight("Voice Alien")
            .with(Decay, 0.15)
            .with(Damping, 0.4)
            .with(Mirror, 0.7)
            .with(MirrorHz, 1500.0)
            .with(Wobble, 0.35)
            .with(WobbleHz, 0.4)
            .with(Mix, 1.0),
        // the voice cut into slices that come back once, a step higher, gated short
        Preset::tight("Voice Glitch")
            .with(Decay, 0.1)
            .with(StutLen, 90.0)
            .with(StutRepeats, 1.0)
            .with(StutStep, 3.0)
            .with(StutGate, 0.7)
            .with(Mix, 1.0)
            .add(&["stutter"]),
    ]
}

/// Where user presets live, per platform. The first call moves the folder of
/// the app's old name ("Spectro Blur") over, if there is one. Never call this on
/// the audio thread: it can touch the file system.
pub fn user_dir() -> Option<PathBuf> {
    static MIGRATED: std::sync::Once = std::sync::Once::new();
    let (new, old) = (app_dir("Spectromorph", "spectromorph")?, app_dir("Spectro Blur", "spectro-blur")?);
    MIGRATED.call_once(|| {
        if let Err(e) = migrate(&old, &new) {
            eprintln!("could not move {} to {}: {e}", old.display(), new.display());
        }
    });
    Some(new.join(if cfg!(any(target_os = "macos", target_os = "windows")) { "Presets" } else { "presets" }))
}

/// The per-user folder for an app name, per platform.
fn app_dir(name: &str, unix_name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library/Application Support").join(name))
    } else if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(name))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home.map(|h| h.join(".config"))).map(|c| c.join(unix_name))
    }
}

/// Move `old` to `new` when only `old` exists. An existing `new` is never touched.
fn migrate(old: &Path, new: &Path) -> std::io::Result<()> {
    if new.exists() || !old.is_dir() {
        return Ok(());
    }
    if let Some(parent) = new.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::rename(old, new).is_ok() {
        return Ok(());
    }
    copy_dir(old, new)?;
    std::fs::remove_dir_all(old)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// A file name for a preset name: letters, digits, spaces, `-` and `_` only.
pub fn file_stem(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if s.is_empty() {
        "preset".into()
    } else {
        s
    }
}

/// Which preset is selected.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Factory(usize),
    User(usize),
}

/// The factory list, the user folder, and the current selection.
pub struct PresetBank {
    pub factory: Vec<Preset>,
    pub user: Vec<Preset>,
    dir: Option<PathBuf>,
    pub current: Option<Slot>,
    /// The last error, shown in the preset menu.
    pub error: Option<String>,
}

impl Default for PresetBank {
    fn default() -> Self {
        Self::with_dir(user_dir())
    }
}

impl PresetBank {
    /// A bank whose user presets live in `dir` (`None`: no user presets).
    pub fn with_dir(dir: Option<PathBuf>) -> Self {
        let mut b = Self { factory: factory(), user: Vec::new(), dir, current: None, error: None };
        b.rescan();
        b
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Reload the user folder, keeping the selection by name.
    pub fn rescan(&mut self) {
        let selected = self.selected().map(|p| p.name.clone());
        let was_user = matches!(self.current, Some(Slot::User(_)));
        self.user.clear();
        if let Some(dir) = &self.dir {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let path = e.path();
                    if path.extension().is_some_and(|x| x == "json") {
                        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Preset::from_json(&t)) {
                            Ok(p) => self.user.push(p),
                            Err(err) => self.error = Some(format!("{}: {err}", path.display())),
                        }
                    }
                }
            }
        }
        self.user.sort_by_key(|p| p.name.to_lowercase());
        if was_user {
            self.current = selected.and_then(|n| self.user.iter().position(|p| p.name == n)).map(Slot::User);
        }
    }

    pub fn get(&self, s: Slot) -> Option<&Preset> {
        match s {
            Slot::Factory(i) => self.factory.get(i),
            Slot::User(i) => self.user.get(i),
        }
    }

    pub fn selected(&self) -> Option<&Preset> {
        self.current.and_then(|s| self.get(s))
    }

    /// Every preset in menu order: factory first, then user.
    pub fn all(&self) -> Vec<Slot> {
        (0..self.factory.len()).map(Slot::Factory).chain((0..self.user.len()).map(Slot::User)).collect()
    }

    /// The preset `step` places after (or before) the current one, wrapping around.
    pub fn neighbour(&self, step: isize) -> Slot {
        let all = self.all();
        let at = self.current.and_then(|c| all.iter().position(|&s| s == c));
        let len = all.len() as isize;
        let i = match at {
            Some(i) => (i as isize + step).rem_euclid(len),
            None if step >= 0 => 0,
            None => len - 1,
        };
        all[i as usize]
    }

    /// The first preset that sounds like `sound`, preferring user presets.
    pub fn find_match(&self, sound: &Preset) -> Option<Slot> {
        let user = self.user.iter().position(|p| p.same_sound(sound)).map(Slot::User);
        user.or_else(|| self.factory.iter().position(|p| p.same_sound(sound)).map(Slot::Factory))
    }

    /// A preset by exact name, preferring user presets.
    pub fn find_by_name(&self, name: &str) -> Option<Slot> {
        let user = self.user.iter().position(|p| p.name == name).map(Slot::User);
        user.or_else(|| self.factory.iter().position(|p| p.name == name).map(Slot::Factory))
    }

    pub fn name_taken(&self, name: &str) -> bool {
        let stem = file_stem(name).to_lowercase();
        self.user.iter().any(|p| file_stem(&p.name).to_lowercase() == stem)
    }

    fn path_for(&self, name: &str) -> Result<PathBuf, String> {
        let dir = self.dir.as_ref().ok_or("no preset folder on this system")?;
        Ok(dir.join(format!("{}.json", file_stem(name))))
    }

    /// Save `sound` as a user preset called `name`, replacing one with the same name.
    /// Selects it.
    pub fn save(&mut self, name: &str, sound: &Preset) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("give the preset a name".into());
        }
        let path = self.path_for(name)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let p = Preset { name: name.to_string(), ..sound.clone() };
        std::fs::write(&path, p.to_json()).map_err(|e| e.to_string())?;
        self.rescan();
        self.current = self.user.iter().position(|u| u.name == name).map(Slot::User);
        self.error = None;
        Ok(())
    }

    pub fn delete(&mut self, i: usize) -> Result<(), String> {
        let name = self.user.get(i).ok_or("no such preset")?.name.clone();
        std::fs::remove_file(self.path_for(&name)?).map_err(|e| e.to_string())?;
        if self.current == Some(Slot::User(i)) {
            self.current = None;
        }
        self.rescan();
        Ok(())
    }

    pub fn rename(&mut self, i: usize, new_name: &str) -> Result<(), String> {
        let old = self.user.get(i).ok_or("no such preset")?.clone();
        if file_stem(&old.name).to_lowercase() != file_stem(new_name).to_lowercase() && self.name_taken(new_name) {
            return Err(format!("'{}' already exists", new_name.trim()));
        }
        let was_current = self.current == Some(Slot::User(i));
        let old_path = self.path_for(&old.name)?;
        self.save(new_name, &old)?;
        if self.path_for(new_name)? != old_path {
            let _ = std::fs::remove_file(old_path);
        }
        self.rescan();
        if was_current || self.current.is_some() {
            self.current = self.user.iter().position(|u| u.name == new_name.trim()).map(Slot::User);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("spectromorph-presets-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn factory_presets_are_valid_and_distinct() {
        let f = factory();
        assert!(f.len() >= 12);
        for (i, a) in f.iter().enumerate() {
            for (s, &v) in SPECS.iter().zip(&a.values) {
                assert!(v >= s.min && v <= s.max, "{}: {}", a.name, s.id);
            }
            for b in &f[i + 1..] {
                assert_ne!(a.name, b.name);
                assert!(!a.same_sound(b), "{} sounds like {}", a.name, b.name);
            }
        }
        assert!(f[0].same_sound(&Preset::init("x")));
    }

    #[test]
    fn json_roundtrip_and_tolerance() {
        let p = factory()[3].clone();
        let back = Preset::from_json(&p.to_json()).unwrap();
        assert_eq!(back, p);
        // unknown ids are ignored, missing ones fall back to defaults, values are clamped
        let q = Preset::from_json(r#"{"name":"Old","fft":4096,"params":{"decay":999,"bogus":1}}"#).unwrap();
        assert_eq!(q.get(P::Decay), 30.0);
        assert_eq!(q.get(P::Mix), specs::spec(P::Mix).default);
        assert_eq!(FFT_SIZES[q.fft_index], 4096);
        assert!(Preset::from_json(r#"{"name":"  "}"#).is_err());
        assert!(Preset::from_json("not json").is_err());
        assert_eq!(q.chain, ChainOrder::default(), "no chain: the default order");
    }

    #[test]
    fn chain_order_is_saved_and_loaded_tolerantly() {
        let p = factory().into_iter().find(|p| p.name == "Crystallizing Tail").unwrap();
        assert!(p.chain.uses_loop());
        let back = Preset::from_json(&p.to_json()).unwrap();
        assert_eq!(back.chain, p.chain);
        let ghost = factory().into_iter().find(|p| p.name == "8-bit Ghost").unwrap();
        assert_eq!(Preset::from_json(&ghost.to_json()).unwrap().chain.order[0], spectral_core::order::GLOW);
        // the listed names are the rack; unknown and repeated names are skipped
        let q = Preset::from_json(r#"{"name":"X","chain":{"order":["glow","kazoo","glow","edges"],"off":["edges","dither"],"loop":["nope"]}}"#).unwrap();
        assert_eq!(q.chain.iter().collect::<Vec<_>>(), [5, 0]);
        assert!(q.chain.is_off(spectral_core::order::EDGES));
        assert!(!q.chain.is_off(spectral_core::order::DITHER), "switches of units outside the rack are dropped");
        assert!(!q.chain.uses_loop());
        // a file from before the rack lists the six original units: exactly the default
        let old = r#"{"name":"Old","chain":{"order":["edges","shape","pixelate","posterize","geometry","glow"]}}"#;
        assert_eq!(Preset::from_json(old).unwrap().chain, ChainOrder::default());
        // the new units round-trip
        let mut c = ChainOrder::default();
        c.add(spectral_core::order::SCANLINES);
        c.set_in_loop(spectral_core::order::SCANLINES, true);
        let r = Preset { chain: c, ..Preset::init("R") };
        assert_eq!(Preset::from_json(&r.to_json()).unwrap().chain, c);
        // a different order is a different sound
        assert!(!ghost.same_sound(&Preset { chain: ChainOrder::default(), ..ghost.clone() }));
    }

    #[test]
    fn save_rename_delete_on_disk() {
        let dir = temp_dir("crud");
        let mut b = PresetBank::with_dir(Some(dir.clone()));
        assert!(b.user.is_empty());
        let sound = factory()[5].clone();
        b.save("My Verb", &sound).unwrap();
        assert_eq!(b.current, Some(Slot::User(0)));
        assert!(b.selected().unwrap().same_sound(&sound));
        assert!(b.name_taken("my verb"));
        // saving the same name again replaces it
        b.save("My Verb", &Preset::init("x")).unwrap();
        assert_eq!(b.user.len(), 1);
        b.save("Another / one", &sound).unwrap();
        assert_eq!(b.user.len(), 2);
        let idx = |b: &PresetBank, n: &str| b.user.iter().position(|p| p.name == n).unwrap();
        assert_eq!(b.find_match(&sound), Some(Slot::User(idx(&b, "Another / one"))));
        let i = idx(&b, "Another / one");
        b.rename(i, "Renamed").unwrap();
        assert_eq!(b.current, Some(Slot::User(idx(&b, "Renamed"))));
        assert!(b.rename(idx(&b, "Renamed"), "my verb").is_err(), "name clash");
        let i = b.user.iter().position(|p| p.name == "My Verb").unwrap();
        b.delete(i).unwrap();
        assert_eq!(b.user.len(), 1);
        // a fresh bank sees the same files
        let fresh = PresetBank::with_dir(Some(dir.clone()));
        assert_eq!(fresh.user.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stepping_wraps_through_factory_then_user() {
        let mut b = PresetBank::with_dir(None);
        assert_eq!(b.neighbour(1), Slot::Factory(0));
        b.current = Some(Slot::Factory(0));
        assert_eq!(b.neighbour(-1), Slot::Factory(b.factory.len() - 1));
        assert_eq!(b.neighbour(1), Slot::Factory(1));
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_stem("a/b:c"), "a_b_c");
        assert_eq!(file_stem("   "), "preset");
        assert_eq!(file_stem("Café Hall"), "Café Hall");
    }
    #[test]
    fn the_old_folder_moves_to_the_new_name_once() {
        let root = std::env::temp_dir().join(format!("spectromorph-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old, new) = (root.join("Spectro Blur"), root.join("Spectromorph"));
        // nothing to move: no-op
        migrate(&old, &new).unwrap();
        assert!(!new.exists());
        std::fs::create_dir_all(old.join("Presets")).unwrap();
        std::fs::write(old.join("live-session.json"), "{}").unwrap();
        std::fs::write(old.join("Presets/Mine.json"), "{}").unwrap();
        migrate(&old, &new).unwrap();
        assert!(!old.exists());
        assert!(new.join("live-session.json").exists() && new.join("Presets/Mine.json").exists());
        // an existing new folder is never overwritten
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("live-session.json"), "old").unwrap();
        migrate(&old, &new).unwrap();
        assert_eq!(std::fs::read_to_string(new.join("live-session.json")).unwrap(), "{}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
