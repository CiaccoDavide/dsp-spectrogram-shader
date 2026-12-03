//! Freeze snapshots: frozen copies of the spectrogram column that sustain forever,
//! layered over the live effect.
//!
//! A snapshot stores the loop output's magnitudes and the true phase advance of
//! every bin, measured phase-vocoder style from consecutive frames. On every frame
//! after that it re-synthesizes the column, advancing each bin's phase at its
//! measured frequency, so the sound keeps ringing at the right pitch. Diffusion
//! adds random phase jitter, from a tonal drone (0) to a smooth pad (1).
//!
//! Snapshots are added after the blur loop and before the post pass, so glow, warp
//! and the rest apply to them, but they never enter the feedback texture.

use crate::frame::{wrap_phase, SpectralFrame};
use crate::kernel::FrameCtx;
use crate::kernels::phase::{lock_regions, Diffuse, LOCK_RADIUS};
use crate::kernels::resize_zeroed;
use realfft::num_complex::Complex32;
use std::f32::consts::TAU;

/// Physical slots. `Uniforms::snapshot_max` limits how many sound at once.
pub const MAX_SNAPSHOTS: usize = 8;
/// Fade-in (and mute / unmute) time in seconds. The release time is `Uniforms::snapshot_release`.
pub const FADE_IN_SECONDS: f32 = 0.08;
/// A fading snapshot is dropped once it reaches this gain (−60 dB).
const SILENT: f32 = 0.001;

/// What the UI needs to draw one slot.
pub struct SlotView<'a> {
    /// Held (not released). A muted snapshot is still held.
    pub active: bool,
    /// Held but silenced; it keeps its place and its phase.
    pub muted: bool,
    /// Current fade gain, 0..1.
    pub gain: f32,
    /// Capture order, unique per capture.
    pub age: u64,
    pub mag: &'a [f32],
}

#[derive(Default)]
struct Slot {
    mag: Vec<f32>,
    advance: Vec<f32>,
    phase: Vec<f32>,
    /// Each partial's slow pitch drift (Diffusion), radians per frame, kept at its peak bin.
    drift: Vec<f32>,
    /// The peak each bin follows, so a partial's bins stay one sine (phase locking).
    peak_of: Vec<u32>,
    gain: f32,
    /// Held: true from capture until released.
    held: bool,
    /// Silenced without being released.
    muted: bool,
    /// Capture order, used to find the oldest snapshot.
    age: u64,
}

impl Slot {
    fn active(&self) -> bool {
        self.held
    }
    /// Still needs processing: held (even muted, so its phase keeps running) or fading out.
    fn sounding(&self) -> bool {
        self.held || self.gain > 0.0
    }
}

pub struct SnapshotBank {
    slots: Vec<Slot>,
    prev_phase: Vec<f32>,
    advance: Vec<f32>,
    pending_snapshots: u32,
    pending_clear: bool,
    next_age: u64,
    rng: u32,
}

impl Default for SnapshotBank {
    fn default() -> Self {
        Self {
            slots: (0..MAX_SNAPSHOTS).map(|_| Slot::default()).collect(),
            prev_phase: Vec::new(),
            advance: Vec::new(),
            pending_snapshots: 0,
            pending_clear: false,
            next_age: 0,
            rng: 0x2545_F491,
        }
    }
}

impl SnapshotBank {
    /// Drop every snapshot. Allocates only the first time for a given size.
    pub fn reset(&mut self, bins: usize) {
        for s in &mut self.slots {
            resize_zeroed(&mut s.mag, bins);
            resize_zeroed(&mut s.advance, bins);
            resize_zeroed(&mut s.phase, bins);
            resize_zeroed(&mut s.drift, bins);
            s.peak_of.resize(bins, 0);
            s.gain = 0.0;
            s.held = false;
            s.muted = false;
        }
        resize_zeroed(&mut self.prev_phase, bins);
        resize_zeroed(&mut self.advance, bins);
        self.pending_snapshots = 0;
        self.pending_clear = false;
    }

    /// The STFT changed window mode: rescale phase advances and magnitudes so
    /// held snapshots keep their pitch and level. Must not allocate.
    /// `turn` is the phase per bin that moves a frame to the new windows' centre.
    pub fn reconfigure(&mut self, hop_ratio: f32, gain_ratio: f32, turn: f32) {
        for s in &mut self.slots {
            for (k, ph) in s.phase.iter_mut().enumerate() {
                *ph = wrap_phase(*ph + turn * k as f32);
            }
            s.advance.iter_mut().chain(s.drift.iter_mut()).for_each(|a| *a *= hop_ratio);
            s.mag.iter_mut().for_each(|m| *m *= gain_ratio);
        }
        self.advance.iter_mut().for_each(|a| *a *= hop_ratio);
    }

    /// Capture a snapshot at the next frame.
    pub fn request_snapshot(&mut self) {
        self.pending_snapshots = self.pending_snapshots.saturating_add(1);
    }

    /// Fade out and remove every snapshot at the next frame.
    pub fn request_clear(&mut self) {
        self.pending_clear = true;
        self.pending_snapshots = 0;
    }

    /// Snapshots currently held, not counting ones fading out.
    pub fn count(&self) -> usize {
        self.slots.iter().filter(|s| s.active()).count()
    }

    /// Every physical slot, in slot order. Silent slots have gain 0.
    pub fn slots(&self) -> impl Iterator<Item = SlotView<'_>> {
        self.slots
            .iter()
            .map(|s| SlotView { active: s.active(), muted: s.held && s.muted, gain: s.gain, age: s.age, mag: &s.mag })
    }

    /// Release the held snapshot captured as `age`: it fades out over the release time.
    /// Returns false if no held snapshot has that age (it was already released or replaced).
    pub fn release(&mut self, age: u64) -> bool {
        match self.slots.iter_mut().find(|s| s.held && s.age == age) {
            Some(s) => {
                s.held = false;
                s.muted = false;
                true
            }
            None => false,
        }
    }

    /// Mute or unmute the held snapshot captured as `age` (an 80 ms fade). It stays held.
    pub fn set_muted(&mut self, age: u64, muted: bool) -> bool {
        match self.slots.iter_mut().find(|s| s.held && s.age == age) {
            Some(s) => {
                s.muted = muted;
                true
            }
            None => false,
        }
    }

    #[inline]
    fn rand_bipolar(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    /// Release the oldest active snapshot (it fades out).
    fn release_oldest(&mut self) {
        if let Some(s) = self.slots.iter_mut().filter(|s| s.active()).min_by_key(|s| s.age) {
            s.held = false;
            s.muted = false;
        }
    }

    fn capture(&mut self, frame: &SpectralFrame, max: usize) {
        while self.count() >= max {
            self.release_oldest();
        }
        // prefer a silent slot. Otherwise take the quietest one that is fading out
        let idx = self
            .slots
            .iter()
            .position(|s| !s.sounding())
            .or_else(|| {
                self.slots
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !s.active())
                    .min_by(|a, b| a.1.gain.total_cmp(&b.1.gain))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        let age = self.next_age;
        self.next_age += 1;
        let s = &mut self.slots[idx];
        s.mag.copy_from_slice(&frame.mag);
        // every bin of a partial turns at its peak's frequency, so the held partial
        // stays one clean sine instead of beating against itself
        lock_regions(&frame.mag, &mut s.peak_of);
        for (k, (a, p)) in s.advance.iter_mut().zip(s.peak_of.iter_mut()).enumerate() {
            if k.abs_diff(*p as usize) <= LOCK_RADIUS {
                *a = self.advance[*p as usize];
            } else {
                // too far from the peak to be its lobe: it keeps its own frequency and drift
                *a = self.advance[k];
                *p = k as u32;
            }
        }
        s.phase.copy_from_slice(&frame.phase);
        s.drift.fill(0.0);
        s.gain = 0.0;
        s.held = true;
        s.muted = false;
        s.age = age;
    }

    /// Track phase advances from `loop_out`, apply pending commands, and add every
    /// sounding snapshot to `frame`. Must not allocate.
    pub fn process(&mut self, ctx: &FrameCtx, loop_out: &SpectralFrame, frame: &mut SpectralFrame) {
        let u = ctx.uniforms;
        let bin_advance = TAU * ctx.hop as f32 / ctx.fft_size as f32;
        for k in 0..loop_out.bins() {
            let expected = bin_advance * k as f32;
            self.advance[k] = expected + wrap_phase(loop_out.phase[k] - self.prev_phase[k] - expected);
            self.prev_phase[k] = loop_out.phase[k];
        }

        let max = (u.snapshot_max.round() as usize).clamp(1, MAX_SNAPSHOTS);
        if self.pending_clear {
            self.pending_clear = false;
            for s in &mut self.slots {
                s.held = false;
                s.muted = false;
            }
        }
        if self.pending_snapshots > 0 {
            self.pending_snapshots -= 1;
            self.capture(loop_out, max);
        }
        while self.count() > max {
            self.release_oldest();
        }

        let level = 10f32.powf(u.snapshot_level_db / 20.0);
        let step = ctx.frame_seconds() / FADE_IN_SECONDS;
        // release: an exponential fade, 60 dB over `snapshot_release` seconds, which sounds
        // like a natural decay rather than a cut
        let release = 10f32.powf(-3.0 * ctx.frame_seconds() / u.snapshot_release.max(0.01));
        let diffuse = Diffuse::new(u.diffusion, ctx.frame_seconds());
        for i in 0..self.slots.len() {
            if !self.slots[i].sounding() {
                continue;
            }
            {
                let s = &mut self.slots[i];
                s.gain = match (s.held, s.muted) {
                    (true, false) => (s.gain + step).min(1.0),
                    (true, true) => (s.gain - step).max(0.0),
                    (false, _) => {
                        let g = s.gain * release;
                        if g < SILENT { 0.0 } else { g }
                    }
                };
                if !s.sounding() {
                    continue;
                }
                if s.gain == 0.0 {
                    // muted: keep the phases running so it comes back in tune, but add nothing
                    for (ph, a) in s.phase.iter_mut().zip(&s.advance) {
                        *ph = wrap_phase(*ph + a);
                    }
                    continue;
                }
            }
            let g = level * self.slots[i].gain * ctx.noise_gain;
            if diffuse.drifts() {
                for k in 0..frame.bins() {
                    if self.slots[i].peak_of[k] as usize == k {
                        let r = self.rand_bipolar();
                        let hz = ctx.bin_hz(k);
                        diffuse.drift(&mut self.slots[i].drift[k], hz, r);
                    }
                }
            }
            for k in 0..frame.bins() {
                let wash = if diffuse.washes() { diffuse.wash(self.rand_bipolar()) } else { 0.0 };
                let s = &mut self.slots[i];
                let drift = s.drift[s.peak_of[k] as usize];
                s.phase[k] = wrap_phase(s.phase[k] + s.advance[k] + drift + wash);
                let c = Complex32::from_polar(frame.mag[k], frame.phase[k])
                    + Complex32::from_polar(g * s.mag[k], s.phase[k]);
                frame.mag[k] = c.norm();
                frame.phase[k] = c.arg();
            }
        }
    }
}
