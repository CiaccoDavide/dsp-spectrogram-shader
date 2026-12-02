//! Diagonal blur: the feedback column is resampled along the frequency axis
//! before it is faded and merged again.
//!
//! * `glide` (semitones/s) moves the whole tail continuously up or down in
//!   pitch: on the image the motion-blur streaks are tilted.
//! * `shimmer` blends in an octave-up copy of the feedback, so every
//!   generation of the tail is partly an octave higher: the classic shimmer reverb.
//!
//! Both operations are convex combinations of existing values, so they never
//! raise the peak magnitude and the loop stays bounded.

use super::{lerp_at, resize_zeroed};
use crate::kernel::{FrameCtx, Kernel, KernelIo};

#[derive(Default)]
pub struct Shift {
    mag: Vec<f32>,
    phase: Vec<f32>,
}

impl Kernel for Shift {
    fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.mag, bins);
        resize_zeroed(&mut self.phase, bins);
    }

    fn process(&mut self, ctx: &FrameCtx, io: KernelIo) {
        let u = ctx.uniforms;
        let fs = ctx.frame_seconds();
        let glide_ratio = 2f32.powf(u.glide * fs / 12.0);
        // shimmer: blend weight per frame, with a time constant of 1/(4·shimmer) seconds
        let sh = 1.0 - (-u.shimmer.clamp(0.0, 1.0) * 4.0 * fs).exp();
        let do_glide = (glide_ratio - 1.0).abs() > 1e-6;
        if !do_glide && sh <= 0.0 {
            return;
        }
        let fb = &mut *io.feedback;
        self.mag.copy_from_slice(&fb.mag);
        self.phase.copy_from_slice(&fb.phase);
        let n = fb.mag.len();
        for k in 0..n {
            let mut m = if do_glide {
                let src = k as f32 / glide_ratio;
                let p = (src.round() as usize).min(n - 1);
                fb.phase[k] = self.phase[p];
                lerp_at(&self.mag, src)
            } else {
                self.mag[k]
            };
            if sh > 0.0 {
                m = (1.0 - sh) * m + sh * lerp_at(&self.mag, k as f32 * 0.5);
            }
            fb.mag[k] = m;
        }
    }
}
