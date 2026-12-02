//! Pixelate: lower the image's resolution.
//!
//! * Frequency: each block of `pixel_freq` bins takes the block's RMS
//!   magnitude, which sounds robotic, like a channel vocoder.
//! * Time: hold each column for `pixel_time` milliseconds (sample-and-hold of
//!   the spectrum), which gives a stuttering, steppy sound.

use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

#[derive(Default)]
pub struct Pixelate {
    held: Vec<f32>,
    counter: usize,
}

impl PostKernel for Pixelate {
    fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.held, bins);
        self.counter = 0;
    }

    fn reconfigure(&mut self, _hop_ratio: f32, gain_ratio: f32) {
        self.held.iter_mut().for_each(|m| *m *= gain_ratio);
        self.counter = 0;
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let frame_ms = 1000.0 * ctx.frame_seconds();
        let hold = if u.pixel_time <= 0.0 { 1 } else { (u.pixel_time / frame_ms).round().max(1.0) as usize };
        if hold > 1 {
            if self.counter == 0 {
                self.held.copy_from_slice(&frame.mag);
            } else {
                frame.mag.copy_from_slice(&self.held);
            }
            self.counter = (self.counter + 1) % hold;
        } else {
            self.counter = 0;
        }

        let block = u.pixel_freq.round().max(1.0) as usize;
        if block > 1 {
            for chunk in frame.mag.chunks_mut(block) {
                let rms = (chunk.iter().map(|m| m * m).sum::<f32>() / chunk.len() as f32).sqrt();
                chunk.fill(rms);
            }
        }
    }
}
