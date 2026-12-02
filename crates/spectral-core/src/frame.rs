//! One column of the spectrogram "image", in polar form.

use realfft::num_complex::Complex32;

#[derive(Clone, Debug)]
pub struct SpectralFrame {
    pub mag: Vec<f32>,
    pub phase: Vec<f32>,
}

impl SpectralFrame {
    pub fn new(bins: usize) -> Self {
        Self {
            mag: vec![0.0; bins],
            phase: vec![0.0; bins],
        }
    }

    pub fn bins(&self) -> usize {
        self.mag.len()
    }

    pub fn clear(&mut self) {
        self.mag.fill(0.0);
        self.phase.fill(0.0);
    }

    pub fn copy_from(&mut self, other: &SpectralFrame) {
        self.mag.copy_from_slice(&other.mag);
        self.phase.copy_from_slice(&other.phase);
    }

    pub fn load(&mut self, spectrum: &[Complex32]) {
        for ((m, p), c) in self.mag.iter_mut().zip(self.phase.iter_mut()).zip(spectrum) {
            *m = c.norm();
            *p = c.arg();
        }
    }

    pub fn store(&self, spectrum: &mut [Complex32]) {
        for ((m, p), c) in self.mag.iter().zip(&self.phase).zip(spectrum.iter_mut()) {
            *c = Complex32::from_polar(*m, *p);
        }
    }
}

/// Reduce an angle to `[-π, π)`.
#[inline]
pub fn wrap_phase(x: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    x - TAU * ((x + PI) / TAU).floor()
}
