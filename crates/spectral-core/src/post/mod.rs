//! Post-processing kernels: image effects that run *after* the blur loop, like
//! bloom or sharpening in a game renderer. They shape what you hear but are not
//! written back into the feedback texture, unless [`ChainOrder`](crate::ChainOrder)
//! places them inside the loop (experimental, behind an energy guard).
//!
//! The default order is edges → contrast → pixelate → posterize → warp (mirror/wobble) → glow,
//! with bloom last, as in a renderer; [`ChainOrder`](crate::ChainOrder) can change it.

pub mod contrast;
pub mod displace;
pub mod dither;
pub mod edges;
pub mod fold;
pub mod glow;
pub mod kaleido;
pub mod partials;
pub mod pixelate;
pub mod posterize;
pub mod scanlines;
pub mod stack;
pub mod stutter;
pub mod warp;

use crate::frame::wrap_phase;
use crate::kernel::FrameCtx;
use crate::kernels::phase::lock_regions;
use crate::kernels::resize_zeroed;
use std::f32::consts::TAU;

/// Each bin's true phase advance per hop, measured from frame to frame, as in a phase vocoder.
#[derive(Default)]
pub(crate) struct Advance {
    prev_phase: Vec<f32>,
    pub adv: Vec<f32>,
}

impl Advance {
    pub fn reset(&mut self, bins: usize) {
        resize_zeroed(&mut self.prev_phase, bins);
        resize_zeroed(&mut self.adv, bins);
    }

    pub fn measure(&mut self, ctx: &FrameCtx, phase: &[f32]) {
        let bin_advance = bin_advance(ctx);
        for (j, ((adv, prev), &ph)) in self.adv.iter_mut().zip(self.prev_phase.iter_mut()).zip(phase).enumerate() {
            let expected = bin_advance * j as f32;
            *adv = expected + wrap_phase(ph - *prev - expected);
            *prev = ph;
        }
    }
}

/// Accumulate the vocoder phase for output bin `k` reading from fractional source `src`.
#[inline]
pub(crate) fn advance(acc: &mut f32, adv: &[f32], k: usize, src: f32) {
    let j = (src.round() as usize).min(adv.len() - 1);
    let ratio = if j == 0 { 1.0 } else { k as f32 / src.max(0.5) };
    *acc = wrap_phase(*acc + adv[j] * ratio);
}

/// Move partials rigidly to new frequencies, main lobe and all (Laroche &
/// Dolson's peak shifting). [`analyse`](Self::analyse) finds each partial (a region
/// of [`lock_regions`]) and its true frequency; each [`place`](Self::place) maps
/// those frequencies somewhere new and moves every region by the whole number of
/// bins nearest to its peak's move, so its lobe keeps its shape. The peak's phase
/// advances at the new frequency, and the region's other bins keep their phase
/// offset to it. So copies keep the level and the cleanness of the original at any
/// ratio. Several places per frame can share one instance when they land on
/// different bins; [`finish`](Self::finish) ends the frame. Real-time safe.
#[derive(Default)]
pub(crate) struct PeakShift {
    peak_of: Vec<u32>,
    /// True frequency of each peak, in bins (0 for bins that aren't peaks).
    freq: Vec<f32>,
    /// Output phase of each placed peak, and its shift in bins, this place.
    peak_phase: Vec<f32>,
    shift: Vec<i32>,
    /// Output phase of every bin, last frame and this frame.
    prev_out: Vec<f32>,
    next_out: Vec<f32>,
}

impl PeakShift {
    pub fn reset(&mut self, bins: usize) {
        self.peak_of.clear();
        self.peak_of.resize(bins, 0);
        self.shift.clear();
        self.shift.resize(bins, 0);
        for v in [&mut self.freq, &mut self.peak_phase, &mut self.prev_out, &mut self.next_out] {
            resize_zeroed(v, bins);
        }
    }

    /// Find this frame's partials. `adv` is each bin's phase advance per hop and
    /// `bin_adv` the advance of a whole bin, `TAU·hop/N`.
    #[allow(clippy::needless_range_loop)]
    pub fn analyse(&mut self, mag: &[f32], adv: &[f32], bin_adv: f32) {
        let n = mag.len().min(self.peak_of.len());
        lock_regions(&mag[..n], &mut self.peak_of[..n]);
        for k in 0..n {
            self.freq[k] = if self.peak_of[k] as usize == k && k > 0 { (adv[k] / bin_adv).max(0.0) } else { 0.0 };
        }
    }

    /// Add `gain ×` the column, each partial moved to `map(freq in bins)` (or left
    /// out where it returns `None`), into `out_re`/`out_im` as a complex sum.
    #[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
    pub fn place(
        &mut self,
        mag: &[f32],
        phase: &[f32],
        adv: &[f32],
        gain: f32,
        map: impl Fn(f32) -> Option<f32>,
        out_re: &mut [f32],
        out_im: &mut [f32],
    ) {
        let n = mag.len().min(self.peak_of.len());
        for p in 0..n {
            let f = self.freq[p];
            self.shift[p] = i32::MIN;
            if f <= 0.0 {
                continue;
            }
            let Some(to) = map(f) else { continue };
            let s = (to - f).round() as i32;
            let at = p as i64 + s as i64;
            if at < 1 || at >= n as i64 {
                continue;
            }
            self.shift[p] = s;
            self.peak_phase[p] = wrap_phase(self.prev_out[at as usize] + adv[p] * (to / f));
        }
        for j in 0..n {
            let p = self.peak_of[j] as usize;
            let s = self.shift[p];
            if s == i32::MIN || mag[j] <= 0.0 {
                continue;
            }
            let to = j as i64 + s as i64;
            if to < 1 || to >= n as i64 {
                continue;
            }
            let to = to as usize;
            let ph = self.peak_phase[p] + (phase[j] - phase[p]);
            let m = mag[j] * gain;
            out_re[to] += m * ph.cos();
            out_im[to] += m * ph.sin();
            if j == p || self.next_out[to] == 0.0 {
                self.next_out[to] = wrap_phase(ph);
            }
        }
    }

    /// End the frame: this frame's output phases become the reference for the next.
    pub fn finish(&mut self) {
        std::mem::swap(&mut self.prev_out, &mut self.next_out);
        self.next_out.fill(0.0);
    }
}

/// Write a complex column back as magnitude and phase.
pub(crate) fn to_polar(re: &[f32], im: &[f32], mag: &mut [f32], phase: &mut [f32]) {
    for k in 0..mag.len() {
        mag[k] = re[k].hypot(im[k]);
        phase[k] = im[k].atan2(re[k]);
    }
}

/// Write magnitude and phase as a complex column.
pub(crate) fn to_complex(mag: &[f32], phase: &[f32], re: &mut [f32], im: &mut [f32]) {
    for k in 0..mag.len() {
        let (s, c) = phase[k].sin_cos();
        re[k] = mag[k] * c;
        im[k] = mag[k] * s;
    }
}

/// The phase advance of a whole bin per hop.
pub(crate) fn bin_advance(ctx: &FrameCtx) -> f32 {
    TAU * ctx.hop as f32 / ctx.fft_size as f32
}

/// Box blur of `src` with the given radius into `dst`, using prefix sums.
/// `prefix` must have `src.len() + 1` elements. Edges are clamped. O(n) for any radius.
pub(crate) fn box_blur(src: &[f32], dst: &mut [f32], prefix: &mut [f32], radius: usize) {
    let n = src.len();
    prefix[0] = 0.0;
    for i in 0..n {
        prefix[i + 1] = prefix[i] + src[i];
    }
    for (k, d) in dst.iter_mut().enumerate() {
        let lo = k.saturating_sub(radius);
        let hi = (k + radius + 1).min(n);
        *d = (prefix[hi] - prefix[lo]) / (hi - lo) as f32;
    }
}
