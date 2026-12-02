//! The built-in kernels, listed in the order the default chain runs them.
//!
//! Feedback-path kernels (image operations on the previous output column):
//! * [`shift::Shift`]: diagonal blur (pitch glide) and octave shimmer
//! * [`smear::Smear`]: vertical blur (across frequency)
//!
//! Output kernels:
//! * [`decay::Decay`]: time-axis blur (fade-out) that merges the input with the decayed feedback
//! * [`phase::Phase`]: decides the phase of the tail (coherent ringing vs diffuse)

pub mod decay;
pub mod phase;
pub mod shift;
pub mod smear;

/// Set `v` to `len` zeros. Doesn't allocate when the length is unchanged.
pub fn resize_zeroed(v: &mut Vec<f32>, len: usize) {
    v.resize(len, 0.0);
    v.fill(0.0);
}

/// Linear interpolation into `src` at fractional index `x`. Returns 0 outside the range.
#[inline]
pub fn lerp_at(src: &[f32], x: f32) -> f32 {
    if x < 0.0 {
        return 0.0;
    }
    let i = x as usize;
    if i + 1 >= src.len() {
        return if i < src.len() { src[i] } else { 0.0 };
    }
    let t = x - i as f32;
    src[i] + (src[i + 1] - src[i]) * t
}
