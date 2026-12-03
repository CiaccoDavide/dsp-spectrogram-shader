//! Band displace: split the spectrum into bands (even on a log-frequency axis)
//! and delay each one by its own time, like displaced scanlines in a glitched
//! image. A spectral delay: highs can echo after lows, or the bands can scatter.
//!
//! Past columns are recorded on a fixed time grid ([`REF_FRAME_SECONDS`]), so
//! the memory and the delay times don't depend on the hop. Each output bin
//! takes the delayed magnitude and accumulates the delayed bin's true phase
//! advance, as in a phase vocoder, so delayed partials keep their pitch.
//!
//! * `disp_time`: the longest delay, in ms (0 = off).
//! * `disp_bands`: number of bands.
//! * `disp_shape`: −1 lows late, 0 random per band, +1 highs late (in between: a mix).
//! * `disp_rate`: how often the random pattern re-rolls, in Hz (0 = fixed).

use crate::frame::wrap_phase;
use crate::kernel::{FrameCtx, PostKernel, REF_FRAME_SECONDS};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;
use std::f32::consts::TAU;

/// Longest delay, in seconds.
pub const MAX_SECONDS: f32 = 1.0;
pub const MAX_BANDS: usize = 32;
/// Lowest band edge, in Hz.
const F_LOW: f32 = 30.0;
/// Time for a band's delay to glide to a new value, in seconds.
const GLIDE_SECONDS: f32 = 0.08;

/// History length in columns: the longest delay plus room for interpolation.
fn columns() -> usize {
    (MAX_SECONDS / REF_FRAME_SECONDS).ceil() as usize + 3
}

pub struct Displace {
    bins: usize,
    /// `columns() × bins` magnitudes and phase advances (per reference frame), ring-ordered.
    mag: Vec<f32>,
    adv: Vec<f32>,
    /// Ring slot of the newest column.
    head: usize,
    /// Columns recorded so far (saturates at the ring size).
    filled: usize,
    /// Time since the newest column was recorded, in seconds.
    since: f32,
    prev_phase: Vec<f32>,
    cur_adv: Vec<f32>,
    acc: Vec<f32>,
    /// Current and target delay per band, in seconds.
    delay: [f32; MAX_BANDS],
    random: [f32; MAX_BANDS],
    primed: bool,
    reroll_t: f32,
    rng: u32,
}

impl Default for Displace {
    fn default() -> Self {
        Self {
            bins: 0,
            mag: Vec::new(),
            adv: Vec::new(),
            head: 0,
            filled: 0,
            since: 0.0,
            prev_phase: Vec::new(),
            cur_adv: Vec::new(),
            acc: Vec::new(),
            delay: [0.0; MAX_BANDS],
            random: [0.0; MAX_BANDS],
            primed: false,
            reroll_t: 0.0,
            rng: 0x2545_F491,
        }
    }
}

impl Displace {
    fn rand01(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    fn reroll(&mut self) {
        for b in 0..MAX_BANDS {
            self.random[b] = self.rand01();
        }
    }

    /// Delay of band `b` of `n` for the shape, as a fraction of the longest delay.
    fn pattern(&self, b: usize, n: usize, shape: f32) -> f32 {
        let up = if n > 1 { b as f32 / (n - 1) as f32 } else { 0.0 };
        let r = self.random[b];
        if shape >= 0.0 {
            r + (up - r) * shape.min(1.0)
        } else {
            r + ((1.0 - up) - r) * (-shape).min(1.0)
        }
    }

    /// Record the current column (`self.cur_adv` holds its phase advances).
    fn record(&mut self, mag: &[f32], hop_ratio: f32) {
        let cols = columns();
        self.head = (self.head + 1) % cols;
        let o = self.head * self.bins;
        self.mag[o..o + self.bins].copy_from_slice(mag);
        // store the advance per reference frame, so reads at any hop scale it back
        for (d, a) in self.adv[o..o + self.bins].iter_mut().zip(&self.cur_adv) {
            *d = a / hop_ratio;
        }
        self.filled = (self.filled + 1).min(cols);
    }

    /// Magnitude and phase advance (per reference frame) of bin `k`, `cols_back` columns ago.
    fn read(&self, k: usize, cols_back: f32) -> (f32, f32) {
        let cols = columns();
        let back = cols_back.clamp(0.0, (self.filled.max(1) - 1) as f32);
        let i = back.floor() as usize;
        let t = back - i as f32;
        let slot = |n: usize| ((self.head + cols - (n % cols)) % cols) * self.bins + k;
        let (a, b) = (slot(i), slot((i + 1).min(self.filled.max(1) - 1)));
        (self.mag[a] + (self.mag[b] - self.mag[a]) * t, self.adv[a] + (self.adv[b] - self.adv[a]) * t)
    }
}

impl PostKernel for Displace {
    fn reset(&mut self, bins: usize) {
        self.bins = bins;
        resize_zeroed(&mut self.mag, columns() * bins);
        resize_zeroed(&mut self.adv, columns() * bins);
        resize_zeroed(&mut self.prev_phase, bins);
        resize_zeroed(&mut self.cur_adv, bins);
        resize_zeroed(&mut self.acc, bins);
        self.head = 0;
        self.filled = 0;
        self.since = 0.0;
        self.primed = false;
        self.reroll_t = 0.0;
    }

    fn reconfigure(&mut self, _hop_ratio: f32, gain_ratio: f32) {
        // advances are stored per reference frame, so only the levels change
        self.mag.iter_mut().for_each(|m| *m *= gain_ratio);
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let n = frame.bins();
        if n != self.bins {
            return;
        }
        // measure each bin's true phase advance over this hop
        let bin_advance = TAU * ctx.hop as f32 / ctx.fft_size as f32;
        for j in 0..n {
            let expected = bin_advance * j as f32;
            self.cur_adv[j] = expected + wrap_phase(frame.phase[j] - self.prev_phase[j] - expected);
            self.prev_phase[j] = frame.phase[j];
        }
        // record on the fixed time grid
        let hop_ratio = ctx.frame_ratio();
        if self.filled == 0 {
            self.record(&frame.mag, hop_ratio);
            self.since = 0.0;
        } else {
            self.since += ctx.frame_seconds();
            while self.since >= REF_FRAME_SECONDS {
                self.record(&frame.mag, hop_ratio);
                self.since -= REF_FRAME_SECONDS;
            }
        }

        let time = (u.disp_time / 1000.0).clamp(0.0, MAX_SECONDS);
        let bands = (u.disp_bands.round() as usize).clamp(1, MAX_BANDS);
        if !self.primed {
            self.reroll();
        }
        if u.disp_rate > 0.0 {
            self.reroll_t += u.disp_rate * ctx.frame_seconds();
            if self.reroll_t >= 1.0 {
                self.reroll_t = self.reroll_t.fract();
                self.reroll();
            }
        }
        let k_glide = if self.primed { 1.0 - (-ctx.frame_seconds() / GLIDE_SECONDS).exp() } else { 1.0 };
        for b in 0..MAX_BANDS {
            let target = if b < bands { time * self.pattern(b, bands, u.disp_shape) } else { 0.0 };
            self.delay[b] += (target - self.delay[b]) * k_glide;
        }
        self.primed = true;

        if time <= 0.0 && self.delay.iter().all(|&d| d < 1e-4) {
            // off: keep the phase accumulators in step so switching on doesn't click
            self.acc.copy_from_slice(&frame.phase);
            return;
        }
        let span = ((ctx.sample_rate * 0.5) / F_LOW).ln();
        for k in 0..n {
            let f = ctx.bin_hz(k).max(F_LOW);
            let b = (((f / F_LOW).ln() / span) * bands as f32).floor().clamp(0.0, (bands - 1) as f32) as usize;
            let d = self.delay[b];
            if d < 1e-4 {
                self.acc[k] = frame.phase[k];
                continue;
            }
            let (m, adv) = self.read(k, (d - self.since).max(0.0) / REF_FRAME_SECONDS);
            frame.mag[k] = m;
            self.acc[k] = wrap_phase(self.acc[k] + adv * hop_ratio);
            frame.phase[k] = self.acc[k];
        }
    }
}
