//! Phase of the tail: what decides whether the blurred spectrogram sounds like
//! a ringing filter bank or like a reverb.
//!
//! * Bins where the input is louder than the decayed feedback keep the input phase,
//!   so attacks stay intact.
//! * Tail bins continue at the frequency last measured for that bin (phase-vocoder
//!   style): `φ = φ_prev + Δφ_inst[k]`. With `diffusion = 0` this is a bank of
//!   sinusoids that ring forever, i.e. a spectral freeze, metallic.
//! * `diffusion` up to [`DRIFT_KNEE`] lets each tail bin's pitch wander slowly
//!   (a few Hz, over a quarter second): notes keep ringing at their pitch, but
//!   chorused and alive, like the dense modes of a hall. Above the knee a white
//!   random offset of up to ±π fades in; at 1 the tail is decaying noise shaped
//!   by the input spectrum, a wash.

use super::resize_zeroed;
use crate::frame::wrap_phase;
use crate::kernel::{FrameCtx, Kernel, KernelIo};
use std::f32::consts::{PI, TAU};

/// Where Diffusion stops being slow drift only and white phase noise starts fading in.
pub const DRIFT_KNEE: f32 = 0.7;
/// Spread (standard deviation) of each bin's pitch drift at the knee, in Hz.
pub const DRIFT_HZ: f32 = 4.0;
/// How quickly a bin's drift wanders (its correlation time), in seconds.
pub const DRIFT_SECONDS: f32 = 0.25;

/// How much of `diffusion` is white phase noise (0 up to [`DRIFT_KNEE`], 1 at 1).
pub fn white_part(diffusion: f32) -> f32 {
    ((diffusion.clamp(0.0, 1.0) - DRIFT_KNEE) / (1.0 - DRIFT_KNEE)).clamp(0.0, 1.0)
}

/// How incoherent a diffused tail is, 0..1, for level matching across window modes.
/// Drifting bins lose their phase relation to their neighbours within a fraction of a
/// second, so a little drift already sums like noise.
pub fn incoherence(diffusion: f32) -> f32 {
    (diffusion.clamp(0.0, 1.0) / 0.2).min(1.0)
}

/// What Diffusion does to a held or decaying bin's phase, for one frame: a slowly
/// wandering frequency offset (an Ornstein-Uhlenbeck walk, the same spread for any
/// hop size) plus, above [`DRIFT_KNEE`], white phase noise.
#[derive(Clone, Copy, Debug)]
pub struct Diffuse {
    rho: f32,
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
        let sigma = slow * DRIFT_HZ * TAU * frame_seconds;
        // a uniform draw in [-1, 1) has variance 1/3
        let kick = sigma * (3.0 * (1.0 - rho * rho)).sqrt();
        Self { rho, kick, white }
    }

    /// Nothing to add: the tail rings exactly.
    pub fn is_off(&self) -> bool {
        self.kick == 0.0 && self.white == 0.0
    }

    /// Whether [`step`](Self::step) uses its drift draw `r1`. Callers draw only the
    /// numbers that are used, so Diffusion 1 keeps the exact random sequence of a pure wash.
    pub fn drifts(&self) -> bool {
        self.kick > 0.0
    }

    /// Whether [`step`](Self::step) uses its white-noise draw `r2`.
    pub fn washes(&self) -> bool {
        self.white > 0.0
    }

    /// Advance a bin's `drift` (radians per frame) with the random draws `r1`, `r2`
    /// (each in [-1, 1)) and return the phase offset to add this frame.
    #[inline]
    pub fn step(&self, drift: &mut f32, r1: f32, r2: f32) -> f32 {
        *drift = *drift * self.rho + self.kick * r1;
        *drift + self.white * PI * r2
    }
}

pub struct Phase {
    last_in_phase: Vec<f32>,
    advance: Vec<f32>,
    drift: Vec<f32>,
    rng: u32,
}

impl Default for Phase {
    fn default() -> Self {
        Self {
            last_in_phase: Vec::new(),
            advance: Vec::new(),
            drift: Vec::new(),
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
        for k in 0..ctx.bins() {
            let expected = bin_advance * k as f32;
            let in_phase = io.input.phase[k];
            let in_mag = io.input.mag[k];
            let input_wins = in_mag >= io.feedback.mag[k] && in_mag > 0.0;
            if input_wins {
                // measure this bin's true frequency from the input, as a phase vocoder does
                let dev = wrap_phase(in_phase - self.last_in_phase[k] - expected);
                self.advance[k] = expected + dev;
                // a new note starts in tune and only blooms as it fades
                self.drift[k] = 0.0;
                io.out.phase[k] = in_phase;
            } else {
                if self.advance[k] == 0.0 {
                    self.advance[k] = expected;
                }
                let jitter = if diffuse.is_off() {
                    0.0
                } else {
                    let r1 = if diffuse.drifts() { self.rand_bipolar() } else { 0.0 };
                    let r2 = if diffuse.washes() { self.rand_bipolar() } else { 0.0 };
                    diffuse.step(&mut self.drift[k], r1, r2)
                };
                io.out.phase[k] = wrap_phase(io.feedback.phase[k] + self.advance[k] + jitter);
            }
            self.last_in_phase[k] = in_phase;
        }
    }
}
