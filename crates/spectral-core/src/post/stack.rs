//! Stack: a vertical duplicator. Copies of the whole column are stacked at a
//! pitch interval, like a harmonizer or an organ's octave stops.
//!
//! Copy `c` (1..=Copies) sits `c·interval` semitones away, detuned by ±`detune`
//! cents (alternating, for a chorus-like thickness), and `c·falloff` dB quieter.
//! Copies are made by [`PeakShift`]: every partial moves with its whole main lobe
//! and keeps its own phase track, so the copies are as clean and as loud as the
//! original. Copies are added to the column as a complex sum; what lands above
//! Nyquist is dropped.

use super::{bin_advance, to_complex, to_polar, Advance, PeakShift};
use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

/// Most copies.
pub const MAX_COPIES: usize = 4;

#[derive(Default)]
pub struct Stack {
    track: Advance,
    /// One per copy, so each copy keeps its own phase track even where copies overlap.
    copies: [PeakShift; MAX_COPIES],
    re: Vec<f32>,
    im: Vec<f32>,
}

/// Pitch ratio of copy `c` (1-based).
pub fn copy_ratio(c: usize, interval: f32, detune_cents: f32) -> f32 {
    let sign = if c % 2 == 1 { 1.0 } else { -1.0 };
    2f32.powf((c as f32 * interval + sign * detune_cents / 100.0) / 12.0)
}

impl PostKernel for Stack {
    fn reset(&mut self, bins: usize) {
        self.track.reset(bins);
        for c in &mut self.copies {
            c.reset(bins);
        }
        resize_zeroed(&mut self.re, bins);
        resize_zeroed(&mut self.im, bins);
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let n = frame.bins();
        if n != self.re.len() {
            return;
        }
        self.track.measure(ctx, &frame.phase);
        let copies = (u.stack_copies.round().max(0.0) as usize).min(MAX_COPIES);
        if copies == 0 || (u.stack_interval.abs() < 1e-3 && u.stack_detune.abs() < 1e-3) {
            return;
        }
        to_complex(&frame.mag, &frame.phase, &mut self.re, &mut self.im);
        let top = n as f32;
        for (i, shift) in self.copies.iter_mut().enumerate().take(copies) {
            let c = i + 1;
            let ratio = copy_ratio(c, u.stack_interval, u.stack_detune);
            let gain = 10f32.powf(u.stack_falloff_db.min(0.0) * c as f32 / 20.0);
            let map = |f: f32| Some(f * ratio).filter(|&t| t < top);
            shift.analyse(&frame.mag, &self.track.adv, bin_advance(ctx));
            shift.place(&frame.mag, &frame.phase, &self.track.adv, gain, map, &mut self.re, &mut self.im);
            shift.finish();
        }
        to_polar(&self.re, &self.im, &mut frame.mag, &mut frame.phase);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_alternate_their_detune() {
        assert!((copy_ratio(1, 12.0, 0.0) - 2.0).abs() < 1e-5);
        assert!((copy_ratio(2, 12.0, 0.0) - 4.0).abs() < 1e-4);
        assert!((copy_ratio(1, -12.0, 0.0) - 0.5).abs() < 1e-6);
        assert!(copy_ratio(1, 0.0, 10.0) > 1.0 && copy_ratio(2, 0.0, 10.0) < 1.0);
    }
}
