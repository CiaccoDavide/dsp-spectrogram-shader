//! Posterize: quantize each bin's level (in dB) to a few steps, a "spectral
//! bitcrush". With few levels, quiet detail disappears or jumps up to the
//! next step, which gives a grainy, gated texture.

use crate::kernel::{FrameCtx, PostKernel};
use crate::SpectralFrame;

const FLOOR_DB: f32 = -96.0;

#[derive(Default)]
pub struct Posterize;

/// Number of levels for a 0..1 posterize amount: 0 means off, 1 means 2 levels.
pub fn levels(amount: f32) -> Option<f32> {
    (amount > 0.0).then(|| (32.0 - 30.0 * amount.clamp(0.0, 1.0)).round())
}

impl PostKernel for Posterize {
    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let Some(levels) = levels(ctx.uniforms.posterize) else { return };
        let step = -FLOOR_DB / levels;
        let unit = ctx.mag_to_unit();
        for m in frame.mag.iter_mut() {
            let db = 20.0 * (*m * unit).max(1e-12).log10();
            *m = if db < FLOOR_DB {
                0.0
            } else {
                let q = (db / step).round() * step;
                10f32.powf(q / 20.0) / unit
            };
        }
    }
}
