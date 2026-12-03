//! Partials: split the column into its strongest partials and the noise between
//! them. The `Count` loudest peaks (found as in phase locking, [`lock_regions`])
//! and their main lobes are the tonal part; everything else is the noise.
//!
//! `balance` −1 keeps only the noise (breath, scrape, room), 0 keeps both (no
//! change), +1 keeps only the partials, so the sound turns into a few pure sines.
//! `smooth` holds a chosen partial for a while after it drops out of the top
//! `Count`, so the set doesn't flicker. Phase is untouched.

use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::phase::lock_regions;
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

/// Most partials kept.
pub const MAX_COUNT: usize = 64;
/// Bins on each side of a peak that belong to its main lobe.
pub const LOBE: usize = 3;
/// Longest hold, in seconds (at `smooth` = 1).
const HOLD_SECONDS: f32 = 0.5;

#[derive(Default)]
pub struct Partials {
    peak_of: Vec<u32>,
    peaks: Vec<(f32, u32)>,
    target: Vec<f32>,
    mask: Vec<f32>,
}

/// Shares of the tonal and the noise part for a balance in −1..1.
pub fn shares(balance: f32) -> (f32, f32) {
    let b = balance.clamp(-1.0, 1.0);
    ((1.0 + b).min(1.0), (1.0 - b).min(1.0))
}

impl PostKernel for Partials {
    fn reset(&mut self, bins: usize) {
        self.peak_of.clear();
        self.peak_of.resize(bins, 0);
        self.peaks.clear();
        self.peaks.reserve(bins);
        resize_zeroed(&mut self.target, bins);
        resize_zeroed(&mut self.mask, bins);
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let n = frame.bins();
        if n != self.mask.len() {
            return;
        }
        let count = (u.part_count.round().max(0.0) as usize).min(MAX_COUNT);
        let (tonal, noise) = shares(u.part_balance);
        if count == 0 || (tonal >= 1.0 && noise >= 1.0) {
            self.mask.fill(0.0);
            return;
        }
        lock_regions(&frame.mag, &mut self.peak_of);
        self.peaks.clear();
        for k in 1..n {
            if self.peak_of[k] as usize == k && frame.mag[k] > 0.0 {
                self.peaks.push((frame.mag[k], k as u32));
            }
        }
        if self.peaks.len() > count {
            self.peaks.select_nth_unstable_by(count - 1, |a, b| b.0.total_cmp(&a.0));
            self.peaks.truncate(count);
        }
        self.target.fill(0.0);
        for &(_, p) in &self.peaks {
            let p = p as usize;
            self.target[p.saturating_sub(LOBE)..(p + LOBE + 1).min(n)].fill(1.0);
        }
        let hold = u.part_smooth.clamp(0.0, 1.0) * HOLD_SECONDS;
        let a = if hold > 0.0 { 1.0 - (-ctx.frame_seconds() / hold).exp() } else { 1.0 };
        for k in 0..n {
            let t = self.target[k];
            let m = &mut self.mask[k];
            *m = if t >= *m { t } else { *m + (t - *m) * a };
            frame.mag[k] *= tonal * *m + noise * (1.0 - *m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_zero_keeps_both() {
        assert_eq!(shares(0.0), (1.0, 1.0));
        assert_eq!(shares(1.0), (1.0, 0.0));
        assert_eq!(shares(-1.0), (0.0, 1.0));
    }
}
