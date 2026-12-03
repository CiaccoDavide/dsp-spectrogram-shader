//! State shared between the UI and the audio threads, using only atomics (lock-free).

use spectral_core::{BlendMode, ChainOrder, Uniforms};
use spectromorph::presets::Preset;
use spectromorph::specs::{self, P, SPECS};
use spectromorph::{InputMode, Settings, Triggers};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

pub struct AtomicF32(AtomicU32);
impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed)
    }
}

pub struct Shared {
    /// Same order as `SPECS`.
    pub values: Vec<AtomicF32>,
    pub blend_sum: AtomicBool,
    /// Snapshot and clear commands for the audio thread.
    pub triggers: Arc<Triggers>,
    pub fft_index: AtomicUsize,
    /// `InputMode` as an index.
    pub input_mode: AtomicUsize,
    /// The image-effect order, packed ([`ChainOrder::pack`]).
    pub chain: AtomicU64,
    pub ui_open: AtomicBool,
    /// Target fill of the elastic buffer, set from the UI.
    pub buffer_ms: AtomicF32,
    /// Device latencies reported by cpal timestamps (capture → callback, callback → playback).
    pub input_latency_ms: AtomicF32,
    pub output_latency_ms: AtomicF32,
    // stats written by the audio threads
    pub fill_samples: AtomicUsize,
    pub target_samples: AtomicUsize,
    pub underruns: AtomicU64,
    pub drift_skips: AtomicU64,
    pub input_overflows: AtomicU64,
    pub callback_frames: AtomicUsize,
    pub dsp_load: AtomicF32,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            values: SPECS.iter().map(|s| AtomicF32::new(s.default)).collect(),
            blend_sum: AtomicBool::new(false),
            triggers: Arc::new(Triggers::default()),
            fft_index: AtomicUsize::new(1),
            input_mode: AtomicUsize::new(0),
            chain: AtomicU64::new(ChainOrder::default().pack()),
            ui_open: AtomicBool::new(true),
            buffer_ms: AtomicF32::new(20.0),
            input_latency_ms: AtomicF32::new(0.0),
            output_latency_ms: AtomicF32::new(0.0),
            fill_samples: AtomicUsize::new(0),
            target_samples: AtomicUsize::new(0),
            underruns: AtomicU64::new(0),
            drift_skips: AtomicU64::new(0),
            input_overflows: AtomicU64::new(0),
            callback_frames: AtomicUsize::new(0),
            dsp_load: AtomicF32::new(0.0),
        }
    }
}

impl Shared {
    pub fn get(&self, p: P) -> f32 {
        self.values[specs::index(p)].get()
    }

    /// Zero the audio stats (after switching devices).
    pub fn reset_stats(&self) {
        self.fill_samples.store(0, Relaxed);
        self.target_samples.store(0, Relaxed);
        self.underruns.store(0, Relaxed);
        self.drift_skips.store(0, Relaxed);
        self.input_overflows.store(0, Relaxed);
        self.callback_frames.store(0, Relaxed);
        self.dsp_load.set(0.0);
        self.input_latency_ms.set(0.0);
        self.output_latency_ms.set(0.0);
    }

    /// Load a whole sound (used to restore the last session).
    pub fn load(&self, p: &Preset) {
        for (v, &x) in self.values.iter().zip(&p.values) {
            v.set(x);
        }
        self.blend_sum.store(p.blend_sum, Relaxed);
        self.fft_index.store(p.fft_index, Relaxed);
        self.chain.store(p.chain.pack(), Relaxed);
    }

    pub fn chain(&self) -> ChainOrder {
        ChainOrder::unpack(self.chain.load(Relaxed))
    }

    /// The current sound.
    pub fn capture(&self) -> Preset {
        let mut p = Preset::init("Last session");
        for (i, v) in self.values.iter().enumerate() {
            p.values[i] = v.get();
        }
        p.blend_sum = self.blend_sum.load(Relaxed);
        p.fft_index = self.fft_index.load(Relaxed);
        p.chain = self.chain();
        p
    }

    pub fn settings(&self) -> Settings {
        let blend = if self.blend_sum.load(Relaxed) { BlendMode::Sum } else { BlendMode::Max };
        Settings {
            uniforms: Uniforms { chain: self.chain(), ..specs::uniforms(|p| self.get(p), blend) },
            fft_index: self.fft_index.load(Relaxed),
            mix: self.get(P::Mix),
            gain_db: self.get(P::Gain),
            predelay_ms: self.get(P::PreDelay),
            input_mode: InputMode::from_index(self.input_mode.load(Relaxed)),
            bypass: false,
        }
    }
}
