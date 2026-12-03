//! Phase of the tail: what decides whether the blurred spectrogram sounds like
//! a ringing filter bank, a hall, or a wash.
//!
//! * Bins where the input is louder than the decayed feedback keep the input phase,
//!   so attacks stay intact.
//! * Tail bins continue at the frequency last measured (phase-vocoder style), with
//!   **identity phase locking** (Laroche & Dolson): the column is split into regions
//!   around its spectral peaks, the peak advances at its own frequency, and the bins
//!   of its main lobe turn by the same angle as the peak. A partial's 3–4
//!   bins therefore stay one clean sine instead of drifting apart and beating, which
//!   is what made an unlocked tail sound phasey and noisy.
//! * `diffusion` up to [`DRIFT_KNEE`] lets each partial's pitch wander slowly, by a
//!   few cents over a quarter second: notes keep ringing at their pitch, chorused
//!   like the dense modes of a hall. Above the knee a white random offset of up to
//!   ±π per bin fades in; at 1 the tail is decaying noise shaped by the input
//!   spectrum, a wash.

use super::resize_zeroed;
use crate::frame::wrap_phase;
use crate::kernel::{FrameCtx, Kernel, KernelIo};
use std::f32::consts::{PI, TAU};

/// Where Diffusion stops being slow drift only and white phase noise starts fading in.
pub const DRIFT_KNEE: f32 = 0.7;
/// Spread (standard deviation) of each partial's pitch drift at the knee, in cents.
pub const DRIFT_CENTS: f32 = 10.0;
/// How quickly a partial's drift wanders (its correlation time), in seconds.
pub const DRIFT_SECONDS: f32 = 0.25;
/// How far from its peak a bin is locked, in bins: the main lobe of the analysis
/// window, where the bins really are one sinusoid. Bins further out (a smeared or
/// glowing halo, or a partial too close to resolve as a peak) keep their own frequency,
/// so they don't add up coherently into a louder sine.
pub const LOCK_RADIUS: usize = 2;
/// How long the measured frequency of a bin is averaged over, in seconds. Frames are
/// weighted by their energy, so the quiet frames at the end of a note, where the window
/// is cut short and the reading is off, hardly count.
pub const MEASURE_SECONDS: f32 = 0.03;

/// How much of `diffusion` is white phase noise (0 up to [`DRIFT_KNEE`], 1 at 1).
pub fn white_part(diffusion: f32) -> f32 {
    ((diffusion.clamp(0.0, 1.0) - DRIFT_KNEE) / (1.0 - DRIFT_KNEE)).clamp(0.0, 1.0)
}

/// How incoherent a diffused tail is, 0..1, for level matching across window modes.
/// A drifting partial stays phase-locked, one coherent sine, so only the white part
/// counts; ±π/2 or more of white noise already scatters a bin's phase like noise.
pub fn incoherence(diffusion: f32) -> f32 {
    (2.0 * white_part(diffusion)).min(1.0)
}

/// Split a magnitude column into regions of influence around its peaks: `peak_of[k]`
/// is the peak bin that bin `k` follows. A peak is at least as loud as the two bins
/// below it and louder than the two above; a region ends at the quietest bin between
/// two peaks. With no peak at all every bin follows itself. Real-time safe.
pub fn lock_regions(mag: &[f32], peak_of: &mut [u32]) {
    let n = mag.len().min(peak_of.len());
    let is_peak = |k: usize| {
        let m = mag[k];
        m > 0.0
            && (k < 1 || m >= mag[k - 1])
            && (k < 2 || m >= mag[k - 2])
            && (k + 1 >= n || m > mag[k + 1])
            && (k + 2 >= n || m > mag[k + 2])
    };
    let mut prev: Option<usize> = None;
    let mut start = 0;
    for k in 0..n {
        if !is_peak(k) {
            continue;
        }
        if let Some(p) = prev {
            let mut trough = p;
            for j in p..=k {
                if mag[j] < mag[trough] {
                    trough = j;
                }
            }
            peak_of[start..=trough].fill(p as u32);
            start = trough + 1;
        }
        prev = Some(k);
    }
    match prev {
        Some(p) => peak_of[start..n].fill(p as u32),
        None => {
            for (k, o) in peak_of[..n].iter_mut().enumerate() {
                *o = k as u32;
            }
        }
    }
}

/// What Diffusion does to a held or decaying partial's phase, for one frame: a slowly
/// wandering frequency offset (an Ornstein-Uhlenbeck walk with the same spread in
/// cents for any pitch and hop size) plus, above [`DRIFT_KNEE`], white phase noise.
#[derive(Clone, Copy, Debug)]
pub struct Diffuse {
    rho: f32,
    /// Drift kick per Hz of the partial's frequency.
    kick: f32,
    /// Amount of white phase noise, 0..1 (1 = up to ±π every frame).
    pub white: f32,
}

impl Diffuse {
    pub fn new(diffusion: f32, frame_seconds: f32) -> Self {
        let d = diffusion.clamp(0.0, 1.0);
        let white = white_part(d);
        // the drift hands over to the white noise above the knee, so 1 is a pure wash
        let slow = (d / DRIFT_KNEE).min(1.0) * (1.0 - white);
        let rho = (-frame_seconds / DRIFT_SECONDS).exp();
        // a pitch ratio of 2^(c/1200) is a frequency offset of about c·ln2/1200 per Hz
        let sigma = slow * DRIFT_CENTS * std::f32::consts::LN_2 / 1200.0 * TAU * frame_seconds;
        // a uniform draw in [-1, 1) has variance 1/3
        let kick = sigma * (3.0 * (1.0 - rho * rho)).sqrt();
        Self { rho, kick, white }
    }

    /// Nothing to add: the tail rings exactly.
    pub fn is_off(&self) -> bool {
        self.kick == 0.0 && self.white == 0.0
    }

    /// Whether [`drift`](Self::drift) uses its random draw.
    pub fn drifts(&self) -> bool {
        self.kick > 0.0
    }

    /// Whether [`wash`](Self::wash) uses its random draw.
    pub fn washes(&self) -> bool {
        self.white > 0.0
    }

    /// Advance a partial's `drift` (radians per frame) for a partial at `hz` with the
    /// random draw `r` in [-1, 1), and return it.
    #[inline]
    pub fn drift(&self, drift: &mut f32, hz: f32, r: f32) -> f32 {
        *drift = *drift * self.rho + self.kick * hz.abs() * r;
        *drift
    }

    /// The white phase offset for the draw `r` in [-1, 1).
    #[inline]
    pub fn wash(&self, r: f32) -> f32 {
        self.white * PI * r
    }
}

pub struct Phase {
    last_in_phase: Vec<f32>,
    advance: Vec<f32>,
    drift: Vec<f32>,
    /// Energy behind each bin's frequency reading (decays over [`MEASURE_SECONDS`]).
    weight: Vec<f32>,
    /// Scratch: whether the input won each bin this frame.
    wins: Vec<bool>,
    /// Scratch: the peak each bin follows.
    peak_of: Vec<u32>,
    /// Scratch: how far each peak turned this frame.
    rot: Vec<f32>,
    rng: u32,
}

impl Default for Phase {
    fn default() -> Self {
        Self {
            last_in_phase: Vec::new(),
            advance: Vec::new(),
            drift: Vec::new(),
            weight: Vec::new(),
            wins: Vec::new(),
            peak_of: Vec::new(),
            rot: Vec::new(),
            rng: 0x9E37_79B9,
        }
    }
}

impl Phase {
    /// Use a different seed per channel so stereo tails are decorrelated (wide).
    pub fn with_seed(seed: u32) -> Self {
        Self {
            rng: seed.max(1),
            ..Self::default()
        }
    }

    /// xorshift32 mapped to [-1, 1). Real-time safe.
    #[inline]
    fn rand_bipolar(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

impl Kernel for Phase {
    fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.last_in_phase, bins);
        resize_zeroed(&mut self.advance, bins);
        resize_zeroed(&mut self.drift, bins);
        resize_zeroed(&mut self.rot, bins);
        resize_zeroed(&mut self.weight, bins);
        self.wins.resize(bins, false);
        self.peak_of.resize(bins, 0);
    }

    fn reconfigure(&mut self, hop_ratio: f32, _gain_ratio: f32) {
        // advances are stored unwrapped (expected + deviation), so scaling them is exact
        for a in self.advance.iter_mut().chain(self.drift.iter_mut()) {
            *a *= hop_ratio;
        }
    }

    fn process(&mut self, ctx: &FrameCtx, io: KernelIo) {
        let u = ctx.uniforms;
        let diffuse = Diffuse::new(u.diffusion, ctx.frame_seconds());
        let bin_advance = TAU * ctx.hop as f32 / ctx.fft_size as f32;
        let n = ctx.bins();
        let keep = (-ctx.frame_seconds() / MEASURE_SECONDS).exp();
        // 1. bins the input wins keep its phase; measure their true frequency there
        for k in 0..n {
            let expected = bin_advance * k as f32;
            let in_phase = io.input.phase[k];
            let in_mag = io.input.mag[k];
            let wins = in_mag >= io.feedback.mag[k] && in_mag > 0.0;
            self.wins[k] = wins;
            let w = self.weight[k] * keep;
            self.weight[k] = w;
            if wins {
                let dev = wrap_phase(in_phase - self.last_in_phase[k] - expected);
                // energy-weighted running average of the reading
                let e = in_mag * in_mag;
                let old = if w > 0.0 { wrap_phase(self.advance[k] - expected) } else { 0.0 };
                self.advance[k] = expected + (old * w + dev * e) / (w + e);
                self.weight[k] = w + e;
                // a new note starts in tune and only blooms as it fades
                self.drift[k] = 0.0;
                io.out.phase[k] = in_phase;
            } else if self.advance[k] == 0.0 {
                self.advance[k] = expected;
            }
            self.last_in_phase[k] = in_phase;
        }
        // 2. peaks of the merged column advance at their own frequency (plus drift)
        lock_regions(&io.out.mag, &mut self.peak_of);
        for k in 0..n {
            if self.peak_of[k] as usize != k {
                continue;
            }
            if !self.wins[k] {
                let drift = if diffuse.drifts() {
                    let r = self.rand_bipolar();
                    diffuse.drift(&mut self.drift[k], ctx.bin_hz(k), r)
                } else {
                    0.0
                };
                io.out.phase[k] = io.feedback.phase[k] + self.advance[k] + drift;
            }
            self.rot[k] = io.out.phase[k] - io.feedback.phase[k];
        }
        // 3. every other tail bin turns with its peak, so a partial stays one sine
        for k in 0..n {
            if self.wins[k] {
                continue;
            }
            let p = self.peak_of[k] as usize;
            let mut ph = if k.abs_diff(p) <= LOCK_RADIUS {
                io.feedback.phase[k] + self.rot[p]
            } else {
                let drift = if diffuse.drifts() {
                    let r = self.rand_bipolar();
                    diffuse.drift(&mut self.drift[k], ctx.bin_hz(k), r)
                } else {
                    0.0
                };
                io.feedback.phase[k] + self.advance[k] + drift
            };
            if diffuse.washes() {
                ph += diffuse.wash(self.rand_bipolar());
            }
            io.out.phase[k] = wrap_phase(ph);
        }
    }
}
