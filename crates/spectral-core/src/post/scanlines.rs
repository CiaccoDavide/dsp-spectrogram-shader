//! Scanlines: stripes across the frequency axis, evenly spaced on a log scale
//! (`scan_lines` per octave), that can scroll up or down. A gain mask, so it can
//! only remove energy: a comb filter that sweeps like a phaser when it scrolls.

use crate::kernel::{FrameCtx, PostKernel};
use crate::SpectralFrame;
use std::f32::consts::PI;

/// Lowest frequency of the stripe pattern; bins below it use the pattern's value here.
const F_LOW: f32 = 20.0;
/// Width of each soft stripe edge, as a fraction of the stripe period.
const SOFT: f32 = 0.12;

#[derive(Default)]
pub struct Scanlines {
    /// Scroll position, in stripe periods (0..1).
    t: f32,
}

/// Stripe mask at position `frac` (0..1 within a period) for duty `width`:
/// 1 inside the stripe, 0 outside, with raised-cosine edges.
pub fn stripe(frac: f32, width: f32) -> f32 {
    let half = 0.5 * width.clamp(0.0, 1.0);
    let d = (frac - 0.5).abs();
    let (lo, hi) = (half - 0.5 * SOFT, half + 0.5 * SOFT);
    if d <= lo {
        1.0
    } else if d >= hi {
        0.0
    } else {
        0.5 + 0.5 * (PI * (d - lo) / SOFT).cos()
    }
}

impl PostKernel for Scanlines {
    fn reset(&mut self, _bins: usize) {
        self.t = 0.0;
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        self.t = (self.t + u.scan_rate * ctx.frame_seconds()).rem_euclid(1.0);
        let depth = u.scan.clamp(0.0, 1.0);
        if depth <= 0.0 {
            return;
        }
        let lines = u.scan_lines.max(0.1);
        for (k, m) in frame.mag.iter_mut().enumerate() {
            let f = ctx.bin_hz(k).max(F_LOW);
            // positive rate moves the stripes up
            let pos = lines * (f / F_LOW).log2() - self.t;
            let g = stripe(pos.rem_euclid(1.0), u.scan_width);
            *m *= 1.0 - depth * (1.0 - g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripe_is_lit_in_the_middle_and_dark_at_the_edges() {
        assert_eq!(stripe(0.5, 0.5), 1.0);
        assert_eq!(stripe(0.0, 0.5), 0.0);
        assert_eq!(stripe(0.99, 0.5), 0.0);
        let edge = stripe(0.25, 0.5);
        assert!(edge > 0.4 && edge < 0.6, "soft edge: {edge}");
        assert_eq!(stripe(0.0, 0.0), 0.0);
    }
}
