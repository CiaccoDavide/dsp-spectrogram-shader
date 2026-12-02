//! Post-processing kernels: image effects that run *after* the blur loop, like
//! bloom or sharpening in a game renderer. They shape what you hear but are
//! never written back into the feedback texture, so none of them can make the
//! loop run away.
//!
//! The default order is edges → contrast → pixelate → posterize → warp (mirror/wobble) → glow,
//! with bloom last, as in a renderer.

pub mod contrast;
pub mod edges;
pub mod glow;
pub mod pixelate;
pub mod posterize;
pub mod warp;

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
