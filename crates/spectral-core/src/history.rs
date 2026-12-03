//! A short memory of past spectrogram columns, recorded on a fixed time grid
//! ([`REF_FRAME_SECONDS`]) so its length and read times don't depend on the hop.
//!
//! Each column keeps its magnitudes and each bin's true phase advance (per
//! reference frame), so a reader can resynthesize a delayed or moved partial at
//! its own pitch, as in a phase vocoder. Used by Band displace and the spider.

use crate::frame::wrap_phase;
use crate::kernel::{FrameCtx, REF_FRAME_SECONDS};
use crate::kernels::resize_zeroed;
use std::f32::consts::TAU;

#[derive(Default)]
pub struct History {
    bins: usize,
    cols: usize,
    /// `cols × bins` magnitudes and phase advances (per reference frame), ring-ordered.
    mag: Vec<f32>,
    adv: Vec<f32>,
    /// Ring slot of the newest column.
    head: usize,
    /// Columns recorded so far (saturates at the ring size).
    filled: usize,
    /// Time since the newest column was recorded, in seconds.
    since: f32,
    prev_phase: Vec<f32>,
    /// This frame's measured phase advance per bin (per hop, not per reference frame).
    cur_adv: Vec<f32>,
}

impl History {
    /// Room for `seconds` of columns, plus a little for interpolation. May allocate.
    pub fn reset(&mut self, bins: usize, seconds: f32) {
        self.bins = bins;
        self.cols = (seconds / REF_FRAME_SECONDS).ceil() as usize + 3;
        resize_zeroed(&mut self.mag, self.cols * bins);
        resize_zeroed(&mut self.adv, self.cols * bins);
        resize_zeroed(&mut self.prev_phase, bins);
        resize_zeroed(&mut self.cur_adv, bins);
        self.head = 0;
        self.filled = 0;
        self.since = 0.0;
    }

    pub fn bins(&self) -> usize {
        self.bins
    }

    /// The window mode changed: advances are stored per reference frame, so only the levels change.
    pub fn reconfigure(&mut self, gain_ratio: f32) {
        self.mag.iter_mut().for_each(|m| *m *= gain_ratio);
    }

    /// Time since the newest column was recorded, in seconds.
    pub fn since(&self) -> f32 {
        self.since
    }

    /// This frame's measured phase advance of each bin, per hop (valid after [`push`](Self::push)).
    pub fn cur_adv(&self) -> &[f32] {
        &self.cur_adv
    }

    /// Keep the phase tracking in step without recording a column, so recording can
    /// pause (Stutter's replays) and resume without a bad advance.
    pub fn skip(&mut self, phase: &[f32]) {
        self.prev_phase.copy_from_slice(&phase[..self.bins]);
    }

    /// Measure each bin's phase advance from `phase`, then record `mag` on the time grid.
    pub fn push(&mut self, ctx: &FrameCtx, mag: &[f32], phase: &[f32]) {
        let bin_advance = TAU * ctx.hop as f32 / ctx.fft_size as f32;
        for (j, ((adv, prev), &ph)) in self.cur_adv.iter_mut().zip(self.prev_phase.iter_mut()).zip(&phase[..self.bins]).enumerate() {
            let expected = bin_advance * j as f32;
            *adv = expected + wrap_phase(ph - *prev - expected);
            *prev = ph;
        }
        let hop_ratio = ctx.frame_ratio();
        if self.filled == 0 {
            self.record(mag, hop_ratio);
            self.since = 0.0;
        } else {
            self.since += ctx.frame_seconds();
            while self.since >= REF_FRAME_SECONDS {
                self.record(mag, hop_ratio);
                self.since -= REF_FRAME_SECONDS;
            }
        }
    }

    fn record(&mut self, mag: &[f32], hop_ratio: f32) {
        self.head = (self.head + 1) % self.cols;
        let o = self.head * self.bins;
        self.mag[o..o + self.bins].copy_from_slice(mag);
        // the advance per reference frame, so reads at any hop scale it back
        for (d, a) in self.adv[o..o + self.bins].iter_mut().zip(&self.cur_adv) {
            *d = a / hop_ratio;
        }
        self.filled = (self.filled + 1).min(self.cols);
    }

    /// Magnitude and phase advance (per reference frame) of bin `k`, `cols_back`
    /// reference columns ago (fractional: interpolated). Clamped to what was recorded.
    pub fn read(&self, k: usize, cols_back: f32) -> (f32, f32) {
        let cols = self.cols;
        let last = self.filled.max(1) - 1;
        let back = cols_back.clamp(0.0, last as f32);
        let i = back.floor() as usize;
        let t = back - i as f32;
        let slot = |n: usize| ((self.head + cols - (n % cols)) % cols) * self.bins + k;
        let (a, b) = (slot(i), slot((i + 1).min(last)));
        (self.mag[a] + (self.mag[b] - self.mag[a]) * t, self.adv[a] + (self.adv[b] - self.adv[a]) * t)
    }
}
