//! Gradient fold: the level image is pushed through a multiplied, repeating
//! gradient. Levels reach the top `fold` times faster and loop back, so loud
//! partials cycle down to quiet and up again, like a spectral wavefolder.
//!
//! Levels are measured from the column's loudest bin, so the effect is the same
//! at any input level and never rises above the input's peak. Each bin's level
//! in dB below the peak is mapped to `v = (dB − floor) / −floor` (0 at the floor,
//! 1 at the peak), then `v' = mix(tri(v·N), saw(v·N), shape)`: a smooth triangle
//! fold, or a hard saw wrap that loops N times. Bins below the floor are left
//! alone, so the noise floor is never lifted. Phase is untouched.

use crate::kernel::{FrameCtx, PostKernel};
use crate::SpectralFrame;

#[derive(Default)]
pub struct Fold;

/// Triangle fold: 0 → 0, 1 → 1, 2 → 0, 3 → 1, …
#[inline]
pub fn tri(x: f32) -> f32 {
    1.0 - ((x % 2.0) - 1.0).abs()
}

/// Saw wrap that maps whole numbers to 1 (so `saw(v) == v` for `v` in (0, 1]).
#[inline]
pub fn saw(x: f32) -> f32 {
    if x <= 0.0 {
        0.0
    } else {
        x - (x.ceil() - 1.0)
    }
}

/// The folded position of a normalized level `v` in 0..1.
pub fn fold_level(v: f32, n: f32, shape: f32) -> f32 {
    let x = v.clamp(0.0, 1.0) * n;
    let s = shape.clamp(0.0, 1.0);
    tri(x) * (1.0 - s) + saw(x) * s
}

impl PostKernel for Fold {
    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let n = u.fold;
        if n <= 1.0 + 1e-4 {
            return;
        }
        let floor = u.fold_floor_db.min(-1.0);
        let peak = frame.mag.iter().copied().fold(0.0f32, f32::max);
        if peak <= 0.0 {
            return;
        }
        let unit = 1.0 / peak;
        for m in frame.mag.iter_mut() {
            if *m <= 0.0 {
                continue;
            }
            let db = 20.0 * (*m * unit).log10();
            if db <= floor {
                continue;
            }
            let v = (db - floor) / -floor;
            let db2 = floor - floor * fold_level(v, n, u.fold_shape);
            *m = 10f32.powf(db2 / 20.0) / unit;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_fold_is_the_identity_and_two_folds_turn_back() {
        for v in [0.1, 0.5, 0.9, 1.0] {
            assert!((fold_level(v, 1.0, 0.0) - v).abs() < 1e-6);
            assert!((fold_level(v, 1.0, 1.0) - v).abs() < 1e-6);
        }
        assert!((fold_level(0.75, 2.0, 0.0) - 0.5).abs() < 1e-6, "triangle: 1.5 folds back to 0.5");
        assert!((fold_level(0.75, 2.0, 1.0) - 0.5).abs() < 1e-6, "saw: 1.5 wraps to 0.5");
        assert!((fold_level(0.5, 2.0, 0.0) - 1.0).abs() < 1e-6);
        assert!((fold_level(1.0, 2.0, 0.0)).abs() < 1e-6, "the loudest folds all the way down");
        assert!((fold_level(1.0, 2.0, 1.0) - 1.0).abs() < 1e-6, "…but the saw keeps it at the top");
    }
}
