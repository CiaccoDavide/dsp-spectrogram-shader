//! Stutter: a horizontal duplicator, like a beat-repeat. A free-running cycle of
//! `Length·(Repeats+1)`: the first slice passes live and is recorded, then it is
//! replayed `Repeats` times, each repeat `step` semitones above the last.
//!
//! The slice is kept frame by frame, magnitudes and phases as they were. A frame
//! replayed a whole number of hops later resynthesizes exactly the same grain,
//! so an unpitched repeat is a sample-exact copy of the slice: drums keep their
//! attacks. Pitched repeats move each partial with [`PeakShift`]. The gate keeps
//! the first `gate` of each repeat, with short fades.
//!
//! The memory holds [`BUDGET`] values, so a slice can last at most
//! `BUDGET / (2·bins)` frames; with the smallest hops that can be shorter than
//! `Length`, and then the slice is that long.

use super::{bin_advance, to_polar, PeakShift};
use crate::frame::wrap_phase;
use crate::kernel::{FrameCtx, PostKernel};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

/// Longest slice, in seconds.
pub const MAX_SECONDS: f32 = 0.5;
/// Values kept for the slice (magnitudes and phases).
pub const BUDGET: usize = 1 << 20;
/// Fade at each edge of a repeat, in seconds.
const FADE_SECONDS: f32 = 0.005;

#[derive(Default)]
pub struct Stutter {
    bins: usize,
    /// Frames the memory can hold.
    cap: usize,
    mag: Vec<f32>,
    phase: Vec<f32>,
    /// Frame index into the cycle.
    idx: usize,
    shift: PeakShift,
    adv: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}

/// Level of a repeat at time `tau` into it: open for `gate` of the slice, closing
/// with a short fade. A repeat needs no fade in: replayed frames crossfade with
/// what came before through the overlap-add. At `gate` 1 it is always open, so
/// inside the feedback loop it never silences the tail.
pub fn gate_level(tau: f32, len: f32, gate: f32) -> f32 {
    if gate >= 1.0 {
        return 1.0;
    }
    let open = len * gate.clamp(0.05, 1.0);
    let fade = FADE_SECONDS.min(open * 0.5);
    ((open - tau) / fade).clamp(0.0, 1.0)
}

impl PostKernel for Stutter {
    fn reset(&mut self, bins: usize) {
        self.bins = bins;
        self.cap = (BUDGET / (2 * bins.max(1))).max(2);
        // no need to clear: a slice is always recorded before it is replayed
        self.mag.resize(self.cap * bins, 0.0);
        self.phase.resize(self.cap * bins, 0.0);
        self.shift.reset(bins);
        for v in [&mut self.adv, &mut self.re, &mut self.im] {
            resize_zeroed(v, bins);
        }
        self.idx = 0;
    }

    /// The hop changed: the frames kept no longer fit the new hop, so start a new cycle.
    fn reconfigure(&mut self, _hop_ratio: f32, _gain_ratio: f32) {
        self.idx = 0;
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let n = frame.bins();
        if n != self.bins {
            return;
        }
        let repeats = u.stut_repeats.round().max(0.0) as usize;
        if repeats == 0 {
            self.idx = 0;
            return;
        }
        let fs = ctx.frame_seconds();
        let len = (u.stut_len_ms / 1000.0).clamp(0.02, MAX_SECONDS);
        let slice = ((len / fs).round() as usize).clamp(2, self.cap);
        let cycle = slice * (repeats + 1);
        self.idx %= cycle;
        let (q, i) = (self.idx / slice, self.idx % slice);
        self.idx += 1;

        let at = i * n;
        if q == 0 {
            self.mag[at..at + n].copy_from_slice(&frame.mag);
            self.phase[at..at + n].copy_from_slice(&frame.phase);
            return;
        }
        let g = gate_level((i as f32 + 0.5) * fs, slice as f32 * fs, u.stut_gate);
        let ratio = 2f32.powf(q as f32 * u.stut_step / 12.0);
        let (mag, phase) = (&self.mag[at..at + n], &self.phase[at..at + n]);
        if (ratio - 1.0).abs() < 1e-4 {
            for k in 0..n {
                frame.mag[k] = mag[k] * g;
                frame.phase[k] = phase[k];
            }
            return;
        }
        // each bin's advance from this frame to the next of the slice (or from the one before)
        let bin_adv = bin_advance(ctx);
        let (a, b) = if i + 1 < slice { (at, at + n) } else { (at - n, at) };
        for k in 0..n {
            let expected = bin_adv * k as f32;
            self.adv[k] = expected + wrap_phase(self.phase[b + k] - self.phase[a + k] - expected);
        }
        self.re.fill(0.0);
        self.im.fill(0.0);
        let top = n as f32;
        self.shift.analyse(mag, &self.adv, bin_adv);
        self.shift.place(mag, phase, &self.adv, g, |f| Some(f * ratio).filter(|&t| t < top), &mut self.re, &mut self.im);
        self.shift.finish();
        to_polar(&self.re, &self.im, &mut frame.mag, &mut frame.phase);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_closes_with_a_fade() {
        assert_eq!(gate_level(0.0, 0.1, 0.5), 1.0);
        assert_eq!(gate_level(0.02, 0.1, 0.5), 1.0);
        assert!(gate_level(0.0475, 0.1, 0.5) > 0.4 && gate_level(0.0475, 0.1, 0.5) < 0.6, "closing");
        assert_eq!(gate_level(0.07, 0.1, 0.5), 0.0);
        assert_eq!(gate_level(0.1, 0.1, 1.0), 1.0);
    }
}
