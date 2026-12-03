//! Kaleidoscope: one band of the spectrum tiled up and down the whole range.
//!
//! On a log-frequency axis the band is `width` octaves around `center`. Tile `t`
//! is the band moved `t·width` octaves; with `mirror` on, every other tile is
//! flipped, so a partial at `x` octaves above the centre lands `x` below the
//! tile's centre. Each partial of the band moves rigidly with [`PeakShift`], so
//! every tile is as clean as the band itself. The tiles replace the column,
//! blended in by `mix` as a complex sum.

use super::{bin_advance, to_complex, to_polar, Advance, PeakShift};
use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

/// Below this the tiles stop.
const F_LOW: f32 = 30.0;

#[derive(Default)]
pub struct Kaleido {
    track: Advance,
    shift: PeakShift,
    re: Vec<f32>,
    im: Vec<f32>,
    dry_re: Vec<f32>,
    dry_im: Vec<f32>,
}

/// Where a partial at `f` lands in tile `t` (None if `f` is outside the band).
pub fn tile_hz(f: f32, t: i32, center: f32, width: f32, mirror: bool) -> Option<f32> {
    let x = (f / center).log2() / width;
    if !(-0.5..0.5).contains(&x) {
        return None;
    }
    let y = if mirror && t.rem_euclid(2) == 1 { -x } else { x };
    Some(center * ((t as f32 + y) * width).exp2())
}

impl PostKernel for Kaleido {
    fn reset(&mut self, bins: usize) {
        self.track.reset(bins);
        self.shift.reset(bins);
        for v in [&mut self.re, &mut self.im, &mut self.dry_re, &mut self.dry_im] {
            resize_zeroed(v, bins);
        }
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let n = frame.bins();
        if n != self.re.len() {
            return;
        }
        self.track.measure(ctx, &frame.phase);
        let mix = u.kal_mix.clamp(0.0, 1.0);
        if mix <= 0.0 {
            return;
        }
        let nyquist = ctx.sample_rate * 0.5;
        let center = u.kal_center_hz.clamp(F_LOW, nyquist * 0.5);
        let width = u.kal_width.clamp(0.1, 4.0);
        let mirror = u.kal_mirror >= 0.5;
        let hz = ctx.sample_rate / ctx.fft_size as f32;
        let lo = ((F_LOW / center).log2() / width).floor() as i32;
        let hi = ((nyquist / center).log2() / width).ceil() as i32;

        to_complex(&frame.mag, &frame.phase, &mut self.dry_re, &mut self.dry_im);
        self.re.fill(0.0);
        self.im.fill(0.0);
        self.shift.analyse(&frame.mag, &self.track.adv, bin_advance(ctx));
        for t in lo..=hi {
            let map = |f: f32| {
                tile_hz(f * hz, t, center, width, mirror).map(|o| o / hz).filter(|&o| o * hz >= F_LOW && o < n as f32)
            };
            self.shift.place(&frame.mag, &frame.phase, &self.track.adv, 1.0, map, &mut self.re, &mut self.im);
        }
        self.shift.finish();
        for k in 0..n {
            self.re[k] = (1.0 - mix) * self.dry_re[k] + mix * self.re[k];
            self.im[k] = (1.0 - mix) * self.dry_im[k] + mix * self.im[k];
        }
        to_polar(&self.re, &self.im, &mut frame.mag, &mut frame.phase);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_repeat_and_mirror() {
        assert_eq!(tile_hz(500.0, 0, 500.0, 1.0, true), Some(500.0));
        assert!((tile_hz(500.0, 1, 500.0, 1.0, true).unwrap() - 1000.0).abs() < 1e-2);
        assert!((tile_hz(500.0, -1, 500.0, 1.0, true).unwrap() - 250.0).abs() < 1e-2);
        // a partial above the centre lands below the centre of an odd, mirrored tile
        assert!(tile_hz(600.0, 1, 500.0, 1.0, true).unwrap() < 1000.0);
        assert!(tile_hz(600.0, 1, 500.0, 1.0, false).unwrap() > 1000.0);
        assert_eq!(tile_hz(800.0, 1, 500.0, 1.0, true), None, "outside the band");
    }
}
