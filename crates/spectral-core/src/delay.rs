//! The pad delay after the STFT that tops the wet latency up to the requested
//! pre-delay. When the target changes, the read head glides toward it like a
//! tape machine (a brief pitch bend), so turning the knob never clicks.

/// Longest pad, in seconds.
pub const MAX_SECONDS: f32 = 0.6;
/// Glide time constant, in seconds.
const GLIDE_SECONDS: f32 = 0.08;
/// Fastest change of the delay per sample (0.25 = at most a 25% pitch bend while gliding).
const MAX_SLEW: f32 = 0.25;

pub struct DelayLine {
    buf: Vec<f32>,
    write: usize,
    current: f32,
    target: f32,
    coef: f32,
}

impl DelayLine {
    pub fn new(sample_rate: f32) -> Self {
        let len = (MAX_SECONDS * sample_rate) as usize + 4;
        Self {
            buf: vec![0.0; len],
            write: 0,
            current: 0.0,
            target: 0.0,
            coef: 1.0 - (-1.0 / (GLIDE_SECONDS * sample_rate)).exp(),
        }
    }

    pub fn max_delay(&self) -> usize {
        self.buf.len() - 4
    }

    /// Glide to a new delay.
    pub fn set_target(&mut self, samples: f32) {
        self.target = samples.clamp(0.0, self.max_delay() as f32);
    }

    /// Jump to a new delay immediately. Use this only while the output is muted.
    pub fn jump(&mut self, samples: f32) {
        self.set_target(samples);
        self.current = self.target;
    }

    pub fn current(&self) -> f32 {
        self.current
    }

    pub fn reset(&mut self) {
        self.buf.fill(0.0);
        self.current = self.target;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let len = self.buf.len();
        self.buf[self.write] = x;
        if self.current != self.target {
            let step = ((self.target - self.current) * self.coef).clamp(-MAX_SLEW, MAX_SLEW);
            self.current = if (self.target - self.current).abs() < 1e-3 { self.target } else { self.current + step };
        }
        let y = if self.current == 0.0 {
            x
        } else {
            let pos = self.write as f32 - self.current;
            let pos = if pos < 0.0 { pos + len as f32 } else { pos };
            let i = pos as usize % len;
            let frac = pos - pos.floor();
            let a = self.buf[i];
            let b = self.buf[(i + 1) % len];
            a + (b - a) * frac
        };
        self.write = (self.write + 1) % len;
        y
    }
}
