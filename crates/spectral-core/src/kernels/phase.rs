//! Phase of the tail: what decides whether the blurred spectrogram sounds like
//! a ringing filter bank or like a reverb.
//!
//! * Bins where the input is louder than the decayed feedback keep the input phase,
//!   so attacks stay intact.
//! * Tail bins continue at the frequency last measured for that bin (phase-vocoder
//!   style): `φ = φ_prev + Δφ_inst[k]`. With `diffusion = 0` this is a bank of
//!   sinusoids that ring forever, i.e. a spectral freeze, metallic.
//! * `diffusion` adds a uniform random offset of up to ±π·diffusion. At 1 the
//!   tail is exponentially decaying noise shaped by the input spectrum, which is
//!   what a dense late reverb tail is.

use super::resize_zeroed;
use crate::frame::wrap_phase;
use crate::kernel::{FrameCtx, Kernel, KernelIo};
use std::f32::consts::{PI, TAU};

pub struct Phase {
    last_in_phase: Vec<f32>,
    advance: Vec<f32>,
    rng: u32,
}

impl Default for Phase {
    fn default() -> Self {
        Self {
            last_in_phase: Vec::new(),
            advance: Vec::new(),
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
    }

    fn reconfigure(&mut self, hop_ratio: f32, _gain_ratio: f32) {
        // advances are stored unwrapped (expected + deviation), so scaling them is exact
        for a in self.advance.iter_mut() {
            *a *= hop_ratio;
        }
    }

    fn process(&mut self, ctx: &FrameCtx, io: KernelIo) {
        let u = ctx.uniforms;
        let diffusion = u.diffusion.clamp(0.0, 1.0);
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
                io.out.phase[k] = in_phase;
            } else {
                if self.advance[k] == 0.0 {
                    self.advance[k] = expected;
                }
                let jitter = diffusion * PI * self.rand_bipolar();
                io.out.phase[k] = wrap_phase(io.feedback.phase[k] + self.advance[k] + jitter);
            }
            self.last_in_phase[k] = in_phase;
        }
    }
}
