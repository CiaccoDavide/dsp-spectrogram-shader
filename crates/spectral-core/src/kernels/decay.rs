//! Time-axis blur: the "fade-out" / motion blur of the spectrogram.
//!
//! Each frame the feedback column is multiplied by a per-bin gain
//! `g[k] = 10^(-3·hop / (RT60[k]·fs))`, so a bin left alone decays by 60 dB in
//! `RT60[k]` seconds, which is the definition of a reverb's decay time. The
//! input is then merged in with the selected [`BlendMode`].
//!
//! After this kernel, `feedback.mag` holds the *decayed* feedback, which the
//! phase kernel uses to tell input-dominated bins from tail bins.

use crate::kernel::{BlendMode, FrameCtx, Kernel, KernelIo};

/// Feedback gains are clamped to this value, so the loop can never blow up.
pub const MAX_GAIN: f32 = 0.99999;
const DENORMAL: f32 = 1e-15;

/// Frequency where damping starts, in Hz.
const DAMP_START_HZ: f32 = 500.0;
/// Octaves above `DAMP_START_HZ` where the full damping ratio is reached (500 Hz -> 8 kHz).
const DAMP_OCTAVES: f32 = 4.0;
/// Shortest decay allowed for any bin, in seconds.
const MIN_RT60: f32 = 0.02;

#[derive(Default)]
pub struct Decay;

/// The RT60 of a given frequency after damping.
pub fn rt60_at(rt60: f32, damping: f32, hz: f32) -> f32 {
    let ratio = 1.0 - 0.95 * damping.clamp(0.0, 1.0);
    let octaves = (hz.max(1.0) / DAMP_START_HZ).log2().max(0.0) / DAMP_OCTAVES;
    (rt60 * ratio.powf(octaves)).max(MIN_RT60)
}

/// Per-frame amplitude gain that gives the requested RT60.
pub fn gain_for_rt60(rt60: f32, frame_seconds: f32) -> f32 {
    10f32.powf(-3.0 * frame_seconds / rt60).min(MAX_GAIN)
}

impl Kernel for Decay {
    fn process(&mut self, ctx: &FrameCtx, io: KernelIo) {
        let u = ctx.uniforms;
        let fs = ctx.frame_seconds();
        for k in 0..ctx.bins() {
            let g = gain_for_rt60(rt60_at(u.rt60, u.damping, ctx.bin_hz(k)), fs);
            let fb = io.feedback.mag[k] * g;
            let fb = if fb < DENORMAL { 0.0 } else { fb };
            io.feedback.mag[k] = fb;
            let x = io.input.mag[k];
            io.out.mag[k] = match u.blend {
                BlendMode::Max => x.max(fb),
                BlendMode::Sum => ((1.0 - g * g) * x * x + fb * fb).sqrt(),
            };
        }
    }
}
