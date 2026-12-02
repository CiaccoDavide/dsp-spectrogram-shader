//! Sharpen and contrast: the opposite of blur.
//!
//! * Sharpen is an unsharp mask across frequency: `m + a·(m − blur(m))`. Peaks
//!   stand out from their surroundings, so the sound gets more tonal and resonant.
//! * Contrast is a gamma on the magnitudes relative to the column's peak. Above 0,
//!   quiet bins sink (spectral denoise, focus). Below 0, everything flattens
//!   toward the peak (whitening, noise-like).

use super::box_blur;
use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

const SHARPEN_RADIUS: usize = 4;

#[derive(Default)]
pub struct Contrast {
    blurred: Vec<f32>,
    prefix: Vec<f32>,
}

impl PostKernel for Contrast {
    fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.blurred, bins);
        resize_zeroed(&mut self.prefix, bins + 1);
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let sharpen = u.sharpen.clamp(0.0, 1.0);
        if sharpen > 0.0 {
            box_blur(&frame.mag, &mut self.blurred, &mut self.prefix, SHARPEN_RADIUS);
            for (m, &b) in frame.mag.iter_mut().zip(&self.blurred) {
                *m = (*m + 3.0 * sharpen * (*m - b)).max(0.0);
            }
        }
        let c = u.contrast.clamp(-1.0, 1.0);
        if c.abs() > 1e-3 {
            let peak = frame.mag.iter().cloned().fold(0.0f32, f32::max);
            if peak > 0.0 {
                let gamma = 4f32.powf(c); // 0.25 ..= 4
                for m in frame.mag.iter_mut() {
                    *m = peak * (*m / peak).powf(gamma);
                }
            }
        }
    }
}
