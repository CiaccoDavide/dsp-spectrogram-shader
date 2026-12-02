//! Edge detection along time: keep only energy that is *rising* (positive
//! spectral flux). Sustained notes and reverb tails vanish and attacks and
//! note changes remain, a ghostly, percussive outline of the sound.

use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

#[derive(Default)]
pub struct Edges {
    prev: Vec<f32>,
}

impl PostKernel for Edges {
    fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.prev, bins);
    }

    fn reconfigure(&mut self, _hop_ratio: f32, gain_ratio: f32) {
        self.prev.iter_mut().for_each(|m| *m *= gain_ratio);
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let e = ctx.uniforms.edges.clamp(0.0, 1.0);
        // compare against the image about one reference frame ago, whatever the hop
        let a = ctx.frame_ratio().min(1.0);
        for (m, p) in frame.mag.iter_mut().zip(self.prev.iter_mut()) {
            let cur = *m;
            if e > 0.0 {
                let flux = (cur - *p).max(0.0);
                *m = (1.0 - e) * cur + e * 2.0 * flux;
            }
            *p += a * (cur - *p);
        }
    }
}
