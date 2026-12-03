//! Streaming STFT -> spectral callback -> ISTFT using weighted overlap-add (WOLA).
//!
//! Two window modes, both reconstructing the input perfectly:
//!
//! * **Classic**: `sqrt(hann)` analysis and synthesis windows at hop N/4.
//!   Smooth and symmetric, with a latency of N samples.
//! * **Low-delay** (asymmetric windows, after Mauler & Martin): a long
//!   analysis window that rises over most of the frame and falls over the last
//!   M samples, paired with a short synthesis window that only covers the last
//!   2M samples. Their product is a `hann(2M)` that overlap-adds to 1 at hop M,
//!   so the latency drops to **2M samples** while the analysis still has all
//!   N samples of frequency resolution.
//!
//! All buffers are allocated in [`Stft::new`]. [`Stft::configure`] switches
//! mode in place, and `process_sample` never allocates.

use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::f32::consts::PI;
use std::sync::Arc;

/// Overlap factor of the classic mode: its hop is `fft_size / OVERLAP`.
pub const OVERLAP: usize = 4;
/// Smallest low-delay hop. It bounds the frame rate, and so the CPU cost.
pub const MIN_M: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowMode {
    /// Symmetric `sqrt(hann)` windows, hop N/4, latency N.
    Classic,
    /// Asymmetric windows, hop `m`, latency `2m`. Requires `MIN_M ≤ m ≤ N/4`.
    LowDelay { m: usize },
}

impl WindowMode {
    pub fn latency(self, n: usize) -> usize {
        match self {
            WindowMode::Classic => n,
            WindowMode::LowDelay { m } => 2 * m,
        }
    }

    /// Where in the frame the windows put the sound, in samples: the middle for the
    /// symmetric classic windows, the middle of the last `2m` samples for low-delay.
    pub fn centre(self, n: usize) -> usize {
        match self {
            WindowMode::Classic => n / 2,
            WindowMode::LowDelay { m } => n - m,
        }
    }

    pub fn hop(self, n: usize) -> usize {
        match self {
            WindowMode::Classic => n / OVERLAP,
            WindowMode::LowDelay { m } => m,
        }
    }
}

/// The best-sounding mode whose latency fits in `delay` samples: classic when the
/// delay allows a whole window, otherwise the largest low-delay hop with
/// `2m ≤ delay`. Below the minimum it clamps to `MIN_M`, the fastest mode.
pub fn mode_for(delay: usize, n: usize) -> WindowMode {
    if delay >= n {
        return WindowMode::Classic;
    }
    let mut m = n / OVERLAP;
    while m > MIN_M && 2 * m > delay {
        m /= 2;
    }
    WindowMode::LowDelay { m }
}

/// Periodic hann of length `len`, at index `i`.
fn hann(i: usize, len: usize) -> f32 {
    0.5 - 0.5 * (2.0 * PI * i as f32 / len as f32).cos()
}

pub struct Stft {
    n: usize,
    mode: WindowMode,
    hop: usize,
    latency: usize,
    analysis: Vec<f32>,
    synthesis: Vec<f32>,
    window_gain: f32,
    incoherent_scale: f32,
    in_buf: Vec<f32>,
    out_buf: Vec<f32>,
    pos: usize,
    time: Vec<f32>,
    spectrum: Vec<Complex32>,
    scratch_fwd: Vec<Complex32>,
    scratch_inv: Vec<Complex32>,
    r2c: Arc<dyn RealToComplex<f32>>,
    c2r: Arc<dyn ComplexToReal<f32>>,
}

impl Stft {
    /// A classic-mode STFT.
    pub fn new(fft_size: usize) -> Self {
        assert!(fft_size.is_power_of_two() && fft_size >= 4 * MIN_M);
        let n = fft_size;
        let mut planner = RealFftPlanner::<f32>::new();
        let r2c = planner.plan_fft_forward(n);
        let c2r = planner.plan_fft_inverse(n);
        let mut s = Self {
            n,
            mode: WindowMode::Classic,
            hop: n / OVERLAP,
            latency: n,
            analysis: vec![0.0; n],
            synthesis: vec![0.0; n],
            window_gain: 1.0,
            incoherent_scale: 1.0,
            in_buf: vec![0.0; n],
            out_buf: vec![0.0; n],
            pos: 0,
            time: r2c.make_input_vec(),
            spectrum: r2c.make_output_vec(),
            scratch_fwd: r2c.make_scratch_vec(),
            scratch_inv: c2r.make_scratch_vec(),
            r2c,
            c2r,
        };
        s.compute_windows();
        s
    }

    fn compute_windows(&mut self) {
        let n = self.n;
        match self.mode {
            WindowMode::Classic => {
                // periodic hann summed at hop N/4 gives 2.0, so w = sqrt(hann / 2)
                let ola_gain = OVERLAP as f32 / 2.0;
                for i in 0..n {
                    let w = (hann(i, n) / ola_gain).sqrt();
                    self.analysis[i] = w;
                    self.synthesis[i] = w;
                }
            }
            WindowMode::LowDelay { m } => {
                let long = 2 * (n - m);
                let short = 2 * m;
                for i in 0..n {
                    // analysis: rising half of a long hann, then the falling half of a short one
                    self.analysis[i] = if i < n - m { hann(i, long).sqrt() } else { hann(i - (n - short), short).sqrt() };
                }
                for i in 0..n {
                    self.synthesis[i] = if i < n - short {
                        0.0
                    } else if i < n - m {
                        hann(i - (n - short), short) / self.analysis[i]
                    } else {
                        hann(i - (n - short), short).sqrt()
                    };
                }
            }
        }
        self.window_gain = self.analysis.iter().sum::<f32>() / 2.0;
        // Random-phase content overlap-adds like noise, so its output power is
        // proportional to G²·Σws²/hop (G = window gain) rather than reconstructing
        // exactly. Keep it at the classic mode's level so tails don't jump between modes.
        let noise_power = |g: f32, sum_ws2: f32, hop: usize| g * g * sum_ws2 / hop as f32;
        let classic = {
            let g: f32 = (0..n).map(|i| (hann(i, n) / 2.0).sqrt()).sum::<f32>() / 2.0;
            noise_power(g, n as f32 / 4.0, n / OVERLAP)
        };
        let sum_ws2: f32 = self.synthesis.iter().map(|w| w * w).sum();
        let this = noise_power(self.window_gain, sum_ws2, self.mode.hop(n));
        self.incoherent_scale = (classic / this).sqrt();
    }

    /// Switch window mode without allocating. The input history is kept and
    /// realigned to the new hop. Pending output is dropped, so callers should
    /// mute the output around a switch.
    pub fn configure(&mut self, mode: WindowMode) {
        if mode == self.mode {
            return;
        }
        let n = self.n;
        let new_hop = mode.hop(n);
        // keep the newest samples, which end at `valid_end`, so they end where the new hop expects
        let valid_end = n - self.hop + self.pos;
        let target_end = n - new_hop;
        let keep = valid_end.min(target_end);
        self.in_buf.copy_within(valid_end - keep..valid_end, target_end - keep);
        self.in_buf[..target_end - keep].fill(0.0);
        self.out_buf.fill(0.0);
        self.pos = 0;
        self.mode = mode;
        self.hop = new_hop;
        self.latency = mode.latency(n);
        self.compute_windows();
    }

    pub fn mode(&self) -> WindowMode {
        self.mode
    }

    pub fn fft_size(&self) -> usize {
        self.n
    }

    pub fn hop(&self) -> usize {
        self.hop
    }

    pub fn bins(&self) -> usize {
        self.n / 2 + 1
    }

    /// Latency of the wet path in samples.
    pub fn latency(&self) -> usize {
        self.latency
    }

    /// Magnitude of a full-scale sine's peak bin: `sum(analysis) / 2`.
    pub fn window_gain(&self) -> f32 {
        self.window_gain
    }

    /// Magnitude factor that keeps random-phase (noise-like) output at the classic
    /// mode's level. 1 in classic mode.
    pub fn incoherent_scale(&self) -> f32 {
        self.incoherent_scale
    }

    pub fn reset(&mut self) {
        self.in_buf.fill(0.0);
        self.out_buf.fill(0.0);
        self.pos = 0;
    }

    /// Feed one sample, get one (delayed) sample back. Every `hop` samples, `f`
    /// is called with the complex spectrum of the newest windowed frame, which
    /// it may modify in place.
    #[inline]
    pub fn process_sample(&mut self, x: f32, f: &mut impl FnMut(&mut [Complex32])) -> f32 {
        let n = self.n;
        let hop = self.hop;
        self.in_buf[n - hop + self.pos] = x;
        // out_buf[j] holds the output for input sample (frame start + j); reading at
        // (N − latency) gives exactly `latency` samples of delay
        let y = self.out_buf[n - self.latency + self.pos];
        self.pos += 1;
        if self.pos == hop {
            self.pos = 0;
            self.process_frame(f);
        }
        y
    }

    fn process_frame(&mut self, f: &mut impl FnMut(&mut [Complex32])) {
        let n = self.n;
        let hop = self.hop;
        for ((t, x), w) in self.time.iter_mut().zip(&self.in_buf).zip(&self.analysis) {
            *t = x * w;
        }
        // errors here only signal wrong buffer lengths, which are fixed at construction
        let _ = self
            .r2c
            .process_with_scratch(&mut self.time, &mut self.spectrum, &mut self.scratch_fwd);

        f(&mut self.spectrum);

        // a real signal's DC and Nyquist bins must have zero imaginary parts
        self.spectrum[0].im = 0.0;
        self.spectrum[n / 2].im = 0.0;
        let _ = self
            .c2r
            .process_with_scratch(&mut self.spectrum, &mut self.time, &mut self.scratch_inv);

        self.out_buf.copy_within(hop.., 0);
        self.out_buf[n - hop..].fill(0.0);
        let scale = 1.0 / n as f32;
        // the synthesis window is zero before N − 2M in low-delay mode, so skip that part
        let start = n - self.latency.min(n);
        for i in start..n {
            self.out_buf[i] += self.time[i] * self.synthesis[i] * scale;
        }
        self.in_buf.copy_within(hop.., 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_selection() {
        let n = 2048;
        assert_eq!(mode_for(2048, n), WindowMode::Classic);
        assert_eq!(mode_for(5000, n), WindowMode::Classic);
        assert_eq!(mode_for(2047, n), WindowMode::LowDelay { m: 512 });
        assert_eq!(mode_for(1024, n), WindowMode::LowDelay { m: 512 });
        assert_eq!(mode_for(1023, n), WindowMode::LowDelay { m: 256 });
        assert_eq!(mode_for(130, n), WindowMode::LowDelay { m: 64 });
        assert_eq!(mode_for(0, n), WindowMode::LowDelay { m: MIN_M });
        for d in [0, 64, 100, 777, 2047] {
            let m = mode_for(d, n);
            assert!(m.latency(n) <= d.max(2 * MIN_M), "{d}: {m:?}");
        }
    }

    #[test]
    fn classic_window_gain_matches_the_old_constant() {
        let s = Stft::new(1024);
        assert!((s.window_gain() / (0.225 * 1024.0) - 1.0).abs() < 0.01);
    }
}
