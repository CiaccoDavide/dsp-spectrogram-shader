//! Glow / bloom: the bright parts of the spectrogram bleed a soft halo into
//! neighbouring frequencies (a blur) and into the next frames (a short afterglow).
//! Strong partials grow an airy cloud while quiet detail stays dry.

use super::box_blur;
use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::decay::gain_for_rt60;
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

pub const MAX_RADIUS: f32 = 48.0;

#[derive(Default)]
pub struct Glow {
    bright: Vec<f32>,
    tmp: Vec<f32>,
    prefix: Vec<f32>,
    halo: Vec<f32>,
}

impl PostKernel for Glow {
    fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.bright, bins);
        resize_zeroed(&mut self.tmp, bins);
        resize_zeroed(&mut self.prefix, bins + 1);
        resize_zeroed(&mut self.halo, bins);
    }

    fn reconfigure(&mut self, _hop_ratio: f32, gain_ratio: f32) {
        self.halo.iter_mut().for_each(|m| *m *= gain_ratio);
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let amount = u.glow.clamp(0.0, 1.0);
        if amount <= 0.0 {
            self.halo.fill(0.0);
            return;
        }
        let size = u.glow_size.clamp(0.0, 1.0);
        let threshold = 10f32.powf(u.glow_threshold_db / 20.0) / ctx.mag_to_unit();
        for (b, &m) in self.bright.iter_mut().zip(&frame.mag) {
            *b = (m - threshold).max(0.0);
        }
        let radius = (1.0 + size * (MAX_RADIUS - 1.0)) as usize;
        // two box passes give a triangular, softer kernel
        box_blur(&self.bright, &mut self.tmp, &mut self.prefix, radius);
        box_blur(&self.tmp, &mut self.bright, &mut self.prefix, radius);
        // afterglow: the halo lingers 0.15–1.5 s, growing with size
        let g = gain_for_rt60(0.15 + 1.35 * size, ctx.frame_seconds());
        // blurring spreads energy over ~2r+1 bins, so make up some of the level lost
        let makeup = 1.5 * (2.0 * radius as f32 + 1.0).sqrt();
        for k in 0..frame.mag.len() {
            self.halo[k] = self.bright[k].max(self.halo[k] * g);
            frame.mag[k] += amount * makeup * self.halo[k];
        }
    }
}
