//! Dither: quantize each column to a few levels with Floyd–Steinberg error
//! diffusion, as in a 1-bit image. The spectrum turns into sparse, sparkling
//! partials that flicker in time as well as frequency.
//!
//! Levels are spread over the 60 dB below the column's peak. The error goes
//! 7/16 to the next bin and 3/16, 5/16, 1/16 to the neighbouring bins of the
//! next column. The result is scaled to the column's input power, then blended
//! with the original by `dither`.

use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

/// The quantization range below the column's peak, in dB.
const RANGE_DB: f32 = 60.0;

#[derive(Default)]
pub struct Dither {
    /// Error carried into this column, per bin.
    err_in: Vec<f32>,
    /// Error being collected for the next column.
    err_out: Vec<f32>,
    out: Vec<f32>,
}

impl PostKernel for Dither {
    fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.err_in, bins);
        resize_zeroed(&mut self.err_out, bins);
        resize_zeroed(&mut self.out, bins);
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let amount = u.dither.clamp(0.0, 1.0);
        if amount <= 0.0 {
            return;
        }
        let n = frame.bins();
        let peak = frame.mag.iter().fold(0.0f32, |a, &m| a.max(m));
        if peak <= 0.0 {
            self.err_in.fill(0.0);
            return;
        }
        let steps = (u.dither_levels.round().clamp(2.0, 16.0) - 1.0).max(1.0);
        self.err_out.fill(0.0);
        let mut carry = 0.0;
        for k in 0..n {
            let m = frame.mag[k];
            let v = if m > 0.0 { (1.0 + 20.0 * (m / peak).log10() / RANGE_DB).max(0.0) } else { 0.0 };
            let want = v + carry + self.err_in[k];
            let q = (want * steps).round().clamp(0.0, steps) / steps;
            let e = (want - q).clamp(-1.0, 1.0);
            carry = e * 7.0 / 16.0;
            if k > 0 {
                self.err_out[k - 1] += e * 3.0 / 16.0;
            }
            self.err_out[k] += e * 5.0 / 16.0;
            if k + 1 < n {
                self.err_out[k + 1] += e / 16.0;
            }
            self.out[k] = if q > 0.0 { peak * 10f32.powf((q - 1.0) * RANGE_DB / 20.0) } else { 0.0 };
        }
        std::mem::swap(&mut self.err_in, &mut self.err_out);

        // keep the column's power
        let p_in: f32 = frame.mag.iter().map(|m| m * m).sum();
        let p_out: f32 = self.out.iter().map(|m| m * m).sum();
        let g = if p_out > 0.0 { (p_in / p_out).sqrt() } else { 0.0 };
        for (m, o) in frame.mag.iter_mut().zip(&self.out) {
            *m += amount * (o * g - *m);
        }
    }
}
