//! The "shader" abstraction.
//!
//! The spectrogram is an image: x = time (one column per STFT hop), y = frequency
//! bin. A [`Kernel`] works like a fragment shader that runs once per column. It
//! can read the dry input column and the *feedback texture* (the previous output
//! column, which earlier feedback kernels may already have transformed), and it
//! writes the output column. Parameters arrive as [`Uniforms`], set once per
//! audio block.

use crate::frame::SpectralFrame;
use crate::order::ChainOrder;

/// Global per-block parameters, the shader "uniforms".
#[derive(Clone, Copy, Debug)]
pub struct Uniforms {
    /// Time to decay by 60 dB, in seconds (time-axis blur length).
    pub rt60: f32,
    /// 0 = every frequency decays the same, 1 = highs decay about 20x faster than lows.
    pub damping: f32,
    /// 0 = phase-coherent tail (ringing); up to 0.7 each partial drifts slowly in pitch
    /// (a sustained, chorused hall); towards 1 random phase takes over (a noise wash).
    pub diffusion: f32,
    /// Vertical blur amount per frame (0..1).
    pub smear: f32,
    /// Diagonal blur: how the feedback drifts in pitch, in semitones per second.
    pub glide: f32,
    /// Share of the feedback replaced by an octave-up copy each frame (0..1).
    pub shimmer: f32,
    /// How the input is merged into the feedback.
    pub blend: BlendMode,
    /// How many freeze snapshots can sound at once (1..8).
    pub snapshot_max: f32,
    /// Level of the snapshot layer, in dB.
    pub snapshot_level_db: f32,
    /// Fade-out time (−60 dB) when snapshots are cleared or replaced, in seconds.
    pub snapshot_release: f32,

    // ---- post-processing pass (after the loop by default; see `chain`) ----
    /// Bloom amount (0..1): bright peaks bleed a blurred halo into neighbouring bins and frames.
    pub glow: f32,
    /// Bloom threshold in dBFS: only energy above it glows.
    pub glow_threshold_db: f32,
    /// Halo size (0..1) -> blur radius in bins.
    pub glow_size: f32,
    /// Unsharp mask across frequency (0..1).
    pub sharpen: f32,
    /// Magnitude gamma (-1..1): > 0 makes peaks stand out (focus), < 0 flattens (whiten).
    pub contrast: f32,
    /// Frequency pixelation: block size in bins (1 = off).
    pub pixel_freq: f32,
    /// Time pixelation: hold each column for this many milliseconds (0 = off).
    pub pixel_time: f32,
    /// Posterize (0..1): reduce magnitude levels (0 = off, 1 = 2 levels).
    pub posterize: f32,
    /// Edge detection over time (0..1): keep only rising energy (attacks).
    pub edges: f32,
    /// Mirror amount (0..1): blend in the spectrum reflected (log-frequency) around `mirror_hz`.
    pub mirror: f32,
    pub mirror_hz: f32,
    /// Frequency warp (-1..1): stretch or compress the spectrum around 1 kHz (inharmonic).
    pub warp: f32,
    /// Wobbly displacement map depth (0..1).
    pub wobble: f32,
    /// Wobble speed in Hz.
    pub wobble_hz: f32,
    /// Band displace: longest band delay in ms (0 = off).
    pub disp_time: f32,
    /// Band displace: number of bands (log-spaced).
    pub disp_bands: f32,
    /// Band displace: −1 lows late, 0 random, +1 highs late.
    pub disp_shape: f32,
    /// Band displace: how often the random pattern re-rolls, in Hz (0 = fixed).
    pub disp_rate: f32,
    /// Gradient fold: how many times the level gradient repeats (1 = off).
    pub fold: f32,
    /// Gradient fold: 0 = smooth triangle fold, 1 = hard saw wrap.
    pub fold_shape: f32,
    /// Gradient fold: levels this far below the column's loudest bin (dB) and lower are left alone.
    pub fold_floor_db: f32,
    /// Dither amount (0..1, 0 = off).
    pub dither: f32,
    /// Dither: number of levels (2..16).
    pub dither_levels: f32,
    /// Scanlines depth (0..1, 0 = off).
    pub scan: f32,
    /// Scanlines per octave.
    pub scan_lines: f32,
    /// Scanline duty cycle (0..1).
    pub scan_width: f32,
    /// Scanline scroll speed in stripes per second (+ = up).
    pub scan_rate: f32,
    /// Stack: number of pitched copies (0 = off, up to 4).
    pub stack_copies: f32,
    /// Stack: interval between copies, in semitones (negative = below).
    pub stack_interval: f32,
    /// Stack: level change per copy, in dB.
    pub stack_falloff_db: f32,
    /// Stack: detune of each copy, alternating ±, in cents.
    pub stack_detune: f32,
    /// Stutter: slice length in ms.
    pub stut_len_ms: f32,
    /// Stutter: repeats after each live slice (0 = off).
    pub stut_repeats: f32,
    /// Stutter: pitch step per repeat, in semitones.
    pub stut_step: f32,
    /// Stutter: fraction of each repeat that sounds (0.1..1).
    pub stut_gate: f32,
    /// Partials: how many of the loudest peaks count as tonal (0 = off).
    pub part_count: f32,
    /// Partials: −1 noise only, 0 both (unchanged), +1 partials only.
    pub part_balance: f32,
    /// Partials: how long a chosen partial is held (0..1).
    pub part_smooth: f32,
    /// Kaleidoscope: how much of the tiled image is blended in (0 = off).
    pub kal_mix: f32,
    /// Kaleidoscope: the centre of the tiled band, in Hz.
    pub kal_center_hz: f32,
    /// Kaleidoscope: tile width, in octaves.
    pub kal_width: f32,
    /// Kaleidoscope: 1 = every other tile mirrored.
    pub kal_mirror: f32,
    /// The post-unit rack: which units run, their order, which are off, and which run inside the loop.
    pub chain: ChainOrder,
    /// The granular spider (see [`crate::spider`]).
    pub spider: SpiderParams,
    /// Auto Freeze: holds its grabs in place (see [`crate::spider`]).
    pub freezer: SpiderParams,
    /// The key both spiders snap and tune to.
    pub scale: crate::scale::Key,
}

/// How a placed fragment combines with what is already there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SpiderBlend {
    /// Overwrite the rectangle (the "replacer": abrupt, glitchy).
    Replace,
    /// Keep the louder of fragment and destination.
    #[default]
    Max,
    /// Add the fragment (complex sum).
    Add,
}

/// Settings of the granular spider. Each `(min, max)` pair is drawn uniformly
/// for every grab; `min == max` means fixed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiderParams {
    pub on: bool,
    /// Level of the placed fragments (0..1).
    pub level: f32,
    /// Grabs per second.
    pub rate: f32,
    /// How restless the bot is (0 = stays put, 1 = chases loud areas fast).
    pub roam: f32,
    /// How much of the placed fragments can be grabbed again (0..1).
    pub feedback: f32,
    pub blend: SpiderBlend,
    /// Arms per grab.
    pub arms: (f32, f32),
    /// Fragment width, ms.
    pub width_ms: (f32, f32),
    /// Fragment height, semitones.
    pub height_st: (f32, f32),
    /// Placements per fragment.
    pub repeats: (f32, f32),
    /// Time between placements, ms.
    pub dist_ms: (f32, f32),
    /// Pitch offset added per placement, semitones.
    pub offset_st: (f32, f32),
    /// How far before the grab a fragment is taken from, ms (granular only; 0 = what just played).
    pub reach_ms: (f32, f32),
    /// Blur of the placed fragment along time and frequency (0 = placed as is).
    pub blur_time: f32,
    pub blur_freq: f32,
    /// Auto Freeze: time for a held band to fall 60 dB, in seconds.
    pub decay: f32,
    /// How far fragments move onto the notes of [`Uniforms::scale`] (0..1).
    pub tune: f32,
    /// Snap the per-placement offsets to intervals of [`Uniforms::scale`].
    pub snap: bool,
}

impl SpiderParams {
    /// Auto Freeze's defaults: fewer, longer, narrower grabs, less often.
    pub fn freezer() -> Self {
        Self { rate: 0.5, arms: (1.0, 3.0), width_ms: (120.0, 120.0), height_st: (4.0, 4.0), ..Self::default() }
    }
}

impl Default for SpiderParams {
    fn default() -> Self {
        Self {
            on: false,
            level: 0.7,
            rate: 1.0,
            roam: 0.5,
            feedback: 0.0,
            blend: SpiderBlend::Max,
            arms: (2.0, 4.0),
            width_ms: (60.0, 60.0),
            height_st: (6.0, 6.0),
            repeats: (3.0, 3.0),
            reach_ms: (0.0, 0.0),
            dist_ms: (250.0, 250.0),
            offset_st: (0.0, 0.0),
            blur_time: 0.0,
            blur_freq: 0.0,
            decay: 6.0,
            tune: 0.0,
            snap: false,
        }
    }
}

impl Default for Uniforms {
    fn default() -> Self {
        Self {
            rt60: 3.0,
            damping: 0.3,
            diffusion: 0.35,
            smear: 0.0,
            glide: 0.0,
            shimmer: 0.0,
            blend: BlendMode::Sum,
            snapshot_max: 4.0,
            snapshot_level_db: -3.0,
            snapshot_release: 3.0,
            glow: 0.0,
            glow_threshold_db: -30.0,
            glow_size: 0.3,
            sharpen: 0.0,
            contrast: 0.0,
            pixel_freq: 1.0,
            pixel_time: 0.0,
            posterize: 0.0,
            edges: 0.0,
            mirror: 0.0,
            mirror_hz: 1000.0,
            warp: 0.0,
            wobble: 0.0,
            wobble_hz: 0.5,
            disp_time: 0.0,
            disp_bands: 8.0,
            disp_shape: 0.0,
            disp_rate: 0.0,
            fold: 1.0,
            fold_shape: 0.0,
            fold_floor_db: -72.0,
            dither: 0.0,
            dither_levels: 2.0,
            scan: 0.0,
            scan_lines: 6.0,
            scan_width: 0.5,
            scan_rate: 0.0,
            stack_copies: 0.0,
            stack_interval: 12.0,
            stack_falloff_db: -6.0,
            stack_detune: 0.0,
            stut_len_ms: 125.0,
            stut_repeats: 0.0,
            stut_step: 0.0,
            stut_gate: 1.0,
            part_count: 0.0,
            part_balance: 1.0,
            part_smooth: 0.3,
            kal_mix: 0.0,
            kal_center_hz: 500.0,
            kal_width: 1.0,
            kal_mirror: 1.0,
            chain: ChainOrder::default(),
            spider: SpiderParams::default(),
            freezer: SpiderParams::freezer(),
            scale: crate::scale::Key { root: 0, scale: 1 },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    /// `max(in, g·fb)`: phosphor or motion-blur persistence. Never louder than the input.
    Max,
    /// `sqrt((1-g²)·in² + (g·fb)²)`: energy accumulation, normalized so a steady input keeps its level.
    Sum,
}

/// Kernels that used to act "per frame" are scaled so that they act at this
/// rate instead: 256 samples at 48 kHz. Then the sound doesn't change with the hop.
pub const REF_FRAME_SECONDS: f32 = 256.0 / 48_000.0;

/// Per-frame constants passed to every kernel.
#[derive(Clone, Copy, Debug)]
pub struct FrameCtx<'a> {
    pub sample_rate: f32,
    pub fft_size: usize,
    pub hop: usize,
    /// Magnitude of a full-scale sine's peak bin for the current analysis window.
    pub window_gain: f32,
    /// How much this window mode scales random-phase content relative to classic
    /// (see `Stft::incoherent_scale`), already raised to the power of `diffusion`.
    /// Apply it to output-side random-phase magnitudes only, never to loop state.
    pub noise_gain: f32,
    /// Where in the frame the windows centre the sound, in samples (see
    /// `WindowMode::centre`). A sine's bins differ in phase by `TAU·centre/fft_size`
    /// per bin across its main lobe.
    pub window_centre: usize,
    pub frame_index: u64,
    pub uniforms: &'a Uniforms,
}

impl FrameCtx<'_> {
    pub fn bins(&self) -> usize {
        self.fft_size / 2 + 1
    }

    pub fn bin_hz(&self, k: usize) -> f32 {
        k as f32 * self.sample_rate / self.fft_size as f32
    }

    /// Scale factor that maps a raw FFT magnitude to dBFS-like units (a full-scale sine reads 1).
    pub fn mag_to_unit(&self) -> f32 {
        1.0 / self.window_gain
    }

    /// This frame's duration relative to the reference frame.
    pub fn frame_ratio(&self) -> f32 {
        self.frame_seconds() / REF_FRAME_SECONDS
    }

    /// Duration of one hop (one image column) in seconds.
    pub fn frame_seconds(&self) -> f32 {
        self.hop as f32 / self.sample_rate
    }
}

pub struct KernelIo<'a> {
    /// The dry input column, read-only.
    pub input: &'a SpectralFrame,
    /// The feedback texture: the previous output column, possibly transformed by earlier kernels.
    pub feedback: &'a mut SpectralFrame,
    /// The output column.
    pub out: &'a mut SpectralFrame,
}

/// A post-processing pass, like bloom or sharpening in a game renderer. It
/// changes what you hear, but its result is never fed back into the
/// blur loop, so it can't run away.
pub trait PostKernel: Send {
    /// May allocate.
    fn reset(&mut self, _bins: usize) {}
    /// The STFT changed window mode: the hop was scaled by `hop_ratio` and magnitudes
    /// by `gain_ratio`. Rescale stored state to match. Must not allocate.
    fn reconfigure(&mut self, _hop_ratio: f32, _gain_ratio: f32) {}
    /// `dry` is the input column. `frame` is the loop output, modified in place. Must not allocate.
    fn process(&mut self, ctx: &FrameCtx, dry: &SpectralFrame, frame: &mut SpectralFrame);
}

pub trait Kernel: Send {
    /// Called when the plugin starts or resets, before any `process` call. May allocate.
    fn reset(&mut self, _bins: usize) {}
    /// The STFT changed window mode: the hop was scaled by `hop_ratio` and magnitudes
    /// by `gain_ratio`. Rescale stored state to match. Must not allocate.
    fn reconfigure(&mut self, _hop_ratio: f32, _gain_ratio: f32) {}
    /// Called once per STFT hop. Must not allocate.
    fn process(&mut self, ctx: &FrameCtx, io: KernelIo);
}
