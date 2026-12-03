//! A long, compact memory of past columns for the spiders, on their own
//! log-frequency grid (48 rows per octave from [`F_LOW`]) instead of per bin.
//!
//! Each recorded column reduces the bins to rows once, the way a capture reads
//! them: a row wider than a bin keeps its loudest bin, a narrower one is
//! interpolated at its centre. So a capture reads rows directly, and four seconds
//! of the past fit in a fraction of what per-bin storage would need, whatever the
//! FFT size. Columns are recorded on the reference time grid ([`REF_FRAME_SECONDS`]),
//! as in [`History`](crate::history::History).
//!
//! A cell is 4 bytes: the level as a 16-bit log2 (steps of 0.006 dB), and the phase
//! advance per reference frame as a 16-bit offset from the row's centre frequency
//! (±[`DEV_RANGE`] rad, steps of 0.02 Hz).

use crate::frame::wrap_phase;
use crate::kernel::{FrameCtx, REF_FRAME_SECONDS};
use crate::kernels::resize_zeroed;
use std::f32::consts::{PI, TAU};

/// Lowest row centre, in Hz.
pub const F_LOW: f32 = 30.0;
pub const ROWS_PER_OCT: f32 = 48.0;
/// Enough rows to reach Nyquist at 192 kHz.
pub const MAX_ROWS: usize = 560;
/// Phase advance offsets kept, in radians per reference frame, either side of the row centre.
pub const DEV_RANGE: f32 = 16.0 * PI;
const LOG_MIN: f32 = -40.0;
const LOG_MAX: f32 = 24.0;

/// Centre of row `r`, in Hz.
#[inline]
pub fn row_hz(r: f32) -> f32 {
    F_LOW * (r / ROWS_PER_OCT).exp2()
}

/// Phase advance per reference frame of a partial at a row's centre.
#[inline]
fn nominal(r: usize) -> f32 {
    TAU * row_hz(r as f32) * REF_FRAME_SECONDS
}

#[inline]
fn enc_mag(m: f32) -> u16 {
    if m <= 0.0 {
        return 0;
    }
    let x = ((m.log2() - LOG_MIN) / (LOG_MAX - LOG_MIN)).clamp(0.0, 1.0);
    (x * 65534.0).round() as u16 + 1
}

#[inline]
fn dec_mag(v: u16) -> f32 {
    if v == 0 {
        return 0.0;
    }
    (LOG_MIN + (v - 1) as f32 / 65534.0 * (LOG_MAX - LOG_MIN)).exp2()
}

#[inline]
fn enc_dev(d: f32) -> i16 {
    (d.clamp(-DEV_RANGE, DEV_RANGE) / DEV_RANGE * 32767.0).round() as i16
}

#[inline]
fn dec_dev(v: i16) -> f32 {
    v as f32 / 32767.0 * DEV_RANGE
}

#[derive(Default)]
pub struct RowHistory {
    bins: usize,
    cols: usize,
    mag: Vec<u16>,
    dev: Vec<i16>,
    head: usize,
    filled: usize,
    since: f32,
    prev_phase: Vec<f32>,
    cur_adv: Vec<f32>,
    /// This frame's rows: level and advance per reference frame.
    row_m: Vec<f32>,
    row_a: Vec<f32>,
}

impl RowHistory {
    /// Room for `seconds` of columns for `bins` bins. May allocate.
    pub fn reset(&mut self, bins: usize, seconds: f32) {
        self.bins = bins;
        self.cols = (seconds / REF_FRAME_SECONDS).ceil() as usize + 3;
        let cells = self.cols * MAX_ROWS;
        if self.mag.len() != cells {
            self.mag = vec![0; cells];
            self.dev = vec![0; cells];
        } else {
            self.mag.fill(0);
            self.dev.fill(0);
        }
        resize_zeroed(&mut self.prev_phase, bins);
        resize_zeroed(&mut self.cur_adv, bins);
        resize_zeroed(&mut self.row_m, MAX_ROWS);
        resize_zeroed(&mut self.row_a, MAX_ROWS);
        self.head = 0;
        self.filled = 0;
        self.since = 0.0;
    }

    /// Seconds of the past it holds.
    pub fn seconds(&self) -> f32 {
        self.cols.saturating_sub(3) as f32 * REF_FRAME_SECONDS
    }

    /// The window mode changed: advances are per reference frame, so only the levels change.
    pub fn reconfigure(&mut self, gain_ratio: f32) {
        if gain_ratio <= 0.0 || (gain_ratio - 1.0).abs() < 1e-6 {
            return;
        }
        let step = gain_ratio.log2() / (LOG_MAX - LOG_MIN) * 65534.0;
        for v in self.mag.iter_mut().filter(|v| **v > 0) {
            *v = (*v as f32 + step).round().clamp(1.0, 65535.0) as u16;
        }
    }

    /// Time since the newest column was recorded, in seconds.
    pub fn since(&self) -> f32 {
        self.since
    }

    /// Measure each bin's phase advance from `phase`, then record `mag` on the time grid.
    pub fn push(&mut self, ctx: &FrameCtx, mag: &[f32], phase: &[f32]) {
        let n = self.bins;
        let bin_advance = TAU * ctx.hop as f32 / ctx.fft_size as f32;
        for (j, ((adv, prev), &ph)) in self.cur_adv.iter_mut().zip(self.prev_phase.iter_mut()).zip(&phase[..n]).enumerate() {
            let expected = bin_advance * j as f32;
            *adv = expected + wrap_phase(ph - *prev - expected);
            *prev = ph;
        }
        let first = self.filled == 0;
        let due = if first { 1 } else {
            self.since += ctx.frame_seconds();
            let k = (self.since / REF_FRAME_SECONDS).floor().max(0.0) as usize;
            self.since -= k as f32 * REF_FRAME_SECONDS;
            k
        };
        if due == 0 {
            return;
        }
        self.reduce(ctx, &mag[..n]);
        for _ in 0..due {
            self.record();
        }
        if first {
            self.since = 0.0;
        }
    }

    /// Reduce this frame's bins to rows, as a capture reads them.
    fn reduce(&mut self, ctx: &FrameCtx, mag: &[f32]) {
        let n = self.bins;
        let bin_hz = ctx.sample_rate / ctx.fft_size as f32;
        let hop_ratio = ctx.frame_ratio();
        let half = 0.5 / ROWS_PER_OCT;
        for r in 0..MAX_ROWS {
            let oct = r as f32 / ROWS_PER_OCT;
            let f_lo = F_LOW * (oct - half).exp2() / bin_hz;
            let f_hi = F_LOW * (oct + half).exp2() / bin_hz;
            if f_hi < 1.0 || f_lo >= (n - 1) as f32 {
                self.row_m[r] = 0.0;
                self.row_a[r] = nominal(r);
                continue;
            }
            let (m, a) = if f_hi - f_lo < 1.0 {
                // narrower than a bin: interpolate at the row centre
                let kf = (0.5 * (f_lo + f_hi)).clamp(0.0, (n - 1) as f32);
                let k0 = kf.floor() as usize;
                let k1 = (k0 + 1).min(n - 1);
                let t = kf - k0 as f32;
                (mag[k0] + (mag[k1] - mag[k0]) * t, if t < 0.5 { self.cur_adv[k0] } else { self.cur_adv[k1] })
            } else {
                // wider: the loudest bin
                let (ka, kb) = (f_lo.ceil() as usize, (f_hi.floor() as usize).min(n - 1));
                let (mut m, mut a) = (0.0f32, 0.0f32);
                for (&mk, &ak) in mag[ka..=kb].iter().zip(&self.cur_adv[ka..=kb]) {
                    if mk > m {
                        m = mk;
                        a = ak;
                    }
                }
                (m, a)
            };
            self.row_m[r] = m;
            self.row_a[r] = a / hop_ratio;
        }
    }

    fn record(&mut self) {
        self.head = (self.head + 1) % self.cols;
        let o = self.head * MAX_ROWS;
        for r in 0..MAX_ROWS {
            self.mag[o + r] = enc_mag(self.row_m[r]);
            self.dev[o + r] = enc_dev(self.row_a[r] - nominal(r));
        }
        self.filled = (self.filled + 1).min(self.cols);
    }

    /// Level and phase advance (per reference frame) of row `r`, `cols_back` reference
    /// columns ago (fractional: interpolated). Clamped to what was recorded.
    pub fn read(&self, r: usize, cols_back: f32) -> (f32, f32) {
        if r >= MAX_ROWS || self.filled == 0 {
            return (0.0, 0.0);
        }
        let cols = self.cols;
        let last = self.filled - 1;
        let back = cols_back.clamp(0.0, last as f32);
        let i = back.floor() as usize;
        let t = back - i as f32;
        let slot = |n: usize| ((self.head + cols - (n % cols)) % cols) * MAX_ROWS + r;
        let (a, b) = (slot(i), slot((i + 1).min(last)));
        let (ma, mb) = (dec_mag(self.mag[a]), dec_mag(self.mag[b]));
        let (da, db) = (dec_dev(self.dev[a]), dec_dev(self.dev[b]));
        (ma + (mb - ma) * t, nominal(r) + da + (db - da) * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_round_trip() {
        for m in [1e-6f32, 0.003, 0.5, 1.0, 37.0, 4000.0] {
            let back = dec_mag(enc_mag(m));
            assert!((20.0 * (back / m).log10()).abs() < 0.01, "{m} → {back}");
        }
        assert_eq!(dec_mag(enc_mag(0.0)), 0.0);
        for d in [-40.0f32, -3.0, 0.0, 0.123, 9.9] {
            assert!((dec_dev(enc_dev(d)) - d).abs() < 1e-3, "{d}");
        }
    }

    #[test]
    fn rows_cover_the_audio_range() {
        assert!(row_hz((MAX_ROWS - 1) as f32) > 96_000.0);
        assert!((row_hz(ROWS_PER_OCT) - 60.0).abs() < 1e-3);
    }
}
