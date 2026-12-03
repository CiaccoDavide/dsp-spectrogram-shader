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
use crate::history::History;
use crate::kernel::{FrameCtx, PostKernel, REF_FRAME_SECONDS};
use crate::kernels::resize_zeroed;
use crate::SpectralFrame;

/// Longest delay, in seconds.
pub const MAX_SECONDS: f32 = 1.0;
pub const MAX_BANDS: usize = 32;
/// Lowest band edge, in Hz.
const F_LOW: f32 = 30.0;
/// Time for a band's delay to glide to a new value, in seconds.
const GLIDE_SECONDS: f32 = 0.08;

pub struct Displace {
    bins: usize,
    /// Past columns on the reference grid.
    history: History,
    acc: Vec<f32>,
    /// Current delay per band, in seconds.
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
            history: History::default(),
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
}

impl PostKernel for Displace {
    fn reset(&mut self, bins: usize) {
        self.bins = bins;
        self.history.reset(bins, MAX_SECONDS);
        resize_zeroed(&mut self.acc, bins);
        self.primed = false;
        self.reroll_t = 0.0;
    }

    fn reconfigure(&mut self, _hop_ratio: f32, gain_ratio: f32) {
        self.history.reconfigure(gain_ratio);
    }

    fn process(&mut self, ctx: &FrameCtx, _dry: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let n = frame.bins();
        if n != self.bins {
            return;
        }
        // measure each bin's true phase advance and record on the fixed time grid
        self.history.push(ctx, &frame.mag, &frame.phase);
        let hop_ratio = ctx.frame_ratio();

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
            let (m, adv) = self.history.read(k, (d - self.history.since()).max(0.0) / REF_FRAME_SECONDS);
            frame.mag[k] = m;
            self.acc[k] = wrap_phase(self.acc[k] + adv * hop_ratio);
            frame.phase[k] = self.acc[k];
        }
    }
}
