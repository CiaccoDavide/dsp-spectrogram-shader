//! Geometric warps of the frequency axis: Warp (stretch), Wobble (a moving
//! displacement map) and Mirror (reflection).
//!
//! Moving energy from bin `j` to bin `k` only sounds right if the phase then
//! advances at bin `k`'s rate. So, as in a phase vocoder, we measure each
//! source bin's true phase advance, scale it by `k/j`, and accumulate it per
//! output bin.
//!
//! * Warp: `f_out = f_ref·(f_in/f_ref)^s` with `s = 2^warp` and `f_ref = 1 kHz`.
//!   Harmonics are no longer integer multiples, which sounds bell-like or metallic.
//! * Wobble: a sinusoidal displacement map that slides over time, a watery, underwater sound.
//! * Mirror: log-frequency reflection around `mirror_hz` (`f_out = f_p²/f_in`).
//!   Intervals are inverted ("negative harmony"), and the mirror is blended in by `mirror`.

use super::{advance, Advance};
use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::{lerp_at, resize_zeroed};
use crate::SpectralFrame;
use realfft::num_complex::Complex32;
use std::f32::consts::TAU;

const WOBBLE_MAX_BINS: f32 = 24.0;
const WOBBLE_PERIOD_BINS: f32 = 64.0;

#[derive(Default)]
pub struct Warp {
    track: Advance,
    acc: Vec<f32>,
    acc_mirror: Vec<f32>,
    mag: Vec<f32>,
    mirror_mag: Vec<f32>,
    wobble_t: f32,
}

impl PostKernel for Warp {
    fn reset(&mut self, bins: usize) {
        self.track.reset(bins);
        for v in [
            &mut self.acc,
            &mut self.acc_mirror,
            &mut self.mag,
            &mut self.mirror_mag,
        ] {
            resize_zeroed(v, bins);
        }
        self.wobble_t = 0.0;
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let n = frame.bins();
        self.track.measure(ctx, &frame.phase);

        let warp = u.warp.clamp(-1.0, 1.0);
        let wobble = u.wobble.clamp(0.0, 1.0);
        let mirror = u.mirror.clamp(0.0, 1.0);
        self.wobble_t = (self.wobble_t + u.wobble_hz * ctx.frame_seconds()).fract();

        // mirror reads from the unwarped frame
        if mirror > 0.0 {
            let kp = (u.mirror_hz * ctx.fft_size as f32 / ctx.sample_rate).max(1.0);
            for k in 0..n {
                let src = if k == 0 { f32::INFINITY } else { kp * kp / k as f32 };
                self.mirror_mag[k] = if src.is_finite() { lerp_at(&frame.mag, src) } else { 0.0 };
                if src.is_finite() && src < n as f32 {
                    advance(&mut self.acc_mirror[k], &self.track.adv, k, src);
                }
            }
        }

        if warp.abs() > 1e-3 || wobble > 0.0 {
            let k_ref = 1000.0 * ctx.fft_size as f32 / ctx.sample_rate;
            let inv_s = 2f32.powf(-warp);
            for k in 0..n {
                let mut src = if k == 0 { 0.0 } else { k_ref * (k as f32 / k_ref).powf(inv_s) };
                if wobble > 0.0 {
                    let ph = TAU * (k as f32 / WOBBLE_PERIOD_BINS + self.wobble_t);
                    src += wobble * WOBBLE_MAX_BINS * ph.sin();
                }
                self.mag[k] = lerp_at(&frame.mag, src);
                advance(&mut self.acc[k], &self.track.adv, k, src.max(0.0));
            }
            frame.mag.copy_from_slice(&self.mag);
            frame.phase.copy_from_slice(&self.acc);
        } else {
            // keep the accumulators in step so switching warp on doesn't click
            self.acc.copy_from_slice(&frame.phase);
        }

        if mirror > 0.0 {
            for k in 0..n {
                let a = Complex32::from_polar((1.0 - mirror) * frame.mag[k], frame.phase[k]);
                let b = Complex32::from_polar(mirror * self.mirror_mag[k], self.acc_mirror[k]);
                let c = a + b;
                frame.mag[k] = c.norm();
                frame.phase[k] = c.arg();
            }
        } else {
            self.acc_mirror.copy_from_slice(&frame.phase);
        }
    }
}
