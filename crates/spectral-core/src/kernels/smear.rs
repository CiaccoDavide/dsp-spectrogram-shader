//! Vertical blur: a 3-tap blur across frequency applied to the feedback
//! column every frame, scaled so it spreads at the same rate per second for any hop. Repeating it each frame makes the tail spread out in
//! frequency over time, like heat diffusion, so it widens as it fades.

use super::resize_zeroed;
use crate::kernel::{FrameCtx, Kernel, KernelIo};

#[derive(Default)]
pub struct Smear {
    tmp: Vec<f32>,
}

impl Kernel for Smear {
    fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.tmp, bins);
    }

    fn process(&mut self, ctx: &FrameCtx, io: KernelIo) {
        let s = ctx.uniforms.smear.clamp(0.0, 1.0);
        if s <= 0.0 {
            return;
        }
        // a [s/2, 1−s, s/2] pass adds a variance of s bins². To spread at the same rate
        // per second for any hop, spread `s·frame_ratio` per frame over whole passes.
        let total = s * ctx.frame_ratio();
        let passes = total.ceil().max(1.0) as usize;
        let s = total / passes as f32;
        let m = &mut io.feedback.mag;
        let n = m.len();
        for _ in 0..passes {
            self.tmp.copy_from_slice(m);
            let t = &self.tmp;
            for k in 0..n {
                let l = if k > 0 { t[k - 1] } else { t[k] };
                let r = if k + 1 < n { t[k + 1] } else { t[k] };
                m[k] = (1.0 - s) * t[k] + 0.5 * s * (l + r);
            }
        }
    }
}
