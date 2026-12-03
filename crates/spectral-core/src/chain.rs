//! Runs an ordered list of kernels once per STFT hop and keeps the feedback texture.

use crate::frame::{wrap_phase, SpectralFrame};
use crate::kernel::{FrameCtx, Kernel, KernelIo, PostKernel, Uniforms};
use crate::kernels::{decay::Decay, phase::Phase, shift::Shift, smear::Smear};
use crate::post::{
    contrast::Contrast, displace::Displace, dither::Dither, edges::Edges, fold::Fold, glow::Glow, kaleido::Kaleido,
    partials::Partials, pixelate::Pixelate, posterize::Posterize, scanlines::Scanlines, stack::Stack, stutter::Stutter,
    warp::Warp,
};
use crate::snapshot::SnapshotBank;
use crate::spider::{Spider, SpiderMode, SpiderTrace};
use crate::delay::DelayLine;
use crate::stft::{mode_for, Stft, WindowMode};
use realfft::num_complex::Complex32;

pub struct SpectralChain {
    kernels: Vec<Box<dyn Kernel>>,
    post: Vec<Box<dyn PostKernel>>,
    snapshots: SnapshotBank,
    /// The granular spider, at the very end of the wet chain.
    spider: Spider,
    /// Auto Freeze, right after it.
    freezer: Spider,
    input: SpectralFrame,
    /// What you hear: the loop output after the post-processing pass.
    post_frame: SpectralFrame,
    feedback: SpectralFrame,
    out: SpectralFrame,
    sample_rate: f32,
    fft_size: usize,
    hop: usize,
    window_gain: f32,
    incoherent_scale: f32,
    /// Where the current windows centre the sound in the frame, in samples.
    window_centre: usize,
    frame_index: u64,
    /// The loop placement and rack used on the previous frame, to reset units that
    /// move or join the rack.
    last_in_loop: u16,
    last_rack: u16,
}

/// The default chain: feedback image operations first, then decay and phase.
pub fn default_kernels() -> Vec<Box<dyn Kernel>> {
    default_kernels_seeded(0x9E37_79B9)
}

/// The default post-processing pass, indexed by the unit ids in [`crate::order`]:
/// Edges, Shape (sharpen + contrast), Pixelate, Posterize, Geometry (mirror, warp,
/// wobble), Glow, then the units outside the default rack: Displace, Fold, Dither,
/// Scanlines, Stack, Stutter, Partials, Kaleidoscope. [`ChainOrder`](crate::ChainOrder) sets which run and in what order; by
/// default bloom comes last, as in a renderer.
pub fn default_post() -> Vec<Box<dyn PostKernel>> {
    vec![
        Box::new(Edges::default()),
        Box::new(Contrast::default()),
        Box::new(Pixelate::default()),
        Box::new(Posterize),
        Box::new(Warp::default()),
        Box::new(Glow::default()),
        Box::new(Displace::default()),
        Box::new(Fold),
        Box::new(Dither::default()),
        Box::new(Scanlines::default()),
        Box::new(Stack::default()),
        Box::new(Stutter::default()),
        Box::new(Partials::default()),
        Box::new(Kaleido::default()),
    ]
}

/// The default chain with a specific random seed for the phase kernel.
pub fn default_kernels_seeded(seed: u32) -> Vec<Box<dyn Kernel>> {
    vec![
        Box::new(Shift::default()),
        Box::new(Smear::default()),
        Box::new(Decay),
        Box::new(Phase::with_seed(seed)),
    ]
}

impl SpectralChain {
    pub fn new(
        fft_size: usize,
        hop: usize,
        window_gain: f32,
        sample_rate: f32,
        kernels: Vec<Box<dyn Kernel>>,
        post: Vec<Box<dyn PostKernel>>,
    ) -> Self {
        let bins = fft_size / 2 + 1;
        let mut s = Self {
            kernels,
            post,
            snapshots: SnapshotBank::default(),
            spider: Spider::new(SpiderMode::Copy),
            freezer: Spider::new(SpiderMode::Freeze),
            input: SpectralFrame::new(bins),
            post_frame: SpectralFrame::new(bins),
            feedback: SpectralFrame::new(bins),
            out: SpectralFrame::new(bins),
            sample_rate,
            fft_size,
            hop,
            window_gain,
            incoherent_scale: 1.0,
            window_centre: fft_size / 2,
            frame_index: 0,
            last_in_loop: 0,
            last_rack: 0,
        };
        s.reset();
        s
    }

    /// Clear the feedback texture and all kernel state. Allocates only the first time.
    pub fn reset(&mut self) {
        let bins = self.fft_size / 2 + 1;
        for k in &mut self.kernels {
            k.reset(bins);
        }
        for p in &mut self.post {
            p.reset(bins);
        }
        self.snapshots.reset(bins);
        self.spider.reset(bins);
        self.freezer.reset(bins);
        self.input.clear();
        self.post_frame.clear();
        self.feedback.clear();
        self.out.clear();
        self.frame_index = 0;
    }

    /// The STFT switched window mode. Rescale the stored image, the kernels and
    /// the snapshots, so the tail keeps its level and the snapshots their pitch.
    /// `window_centre` is where the new windows centre the sound (see
    /// [`WindowMode::centre`]): the stored phases are turned by the shift, so a
    /// phase-locked partial lands where the new synthesis window plays it.
    pub fn reconfigure(&mut self, hop: usize, window_gain: f32, incoherent_scale: f32, window_centre: usize) {
        let centre_shift = window_centre as f32 - self.window_centre as f32;
        self.window_centre = window_centre;
        self.incoherent_scale = incoherent_scale;
        let hop_ratio = hop as f32 / self.hop as f32;
        let gain_ratio = window_gain / self.window_gain;
        self.hop = hop;
        self.window_gain = window_gain;
        let turn = -std::f32::consts::TAU * centre_shift / self.fft_size as f32;
        for f in [&mut self.out, &mut self.feedback, &mut self.post_frame] {
            f.mag.iter_mut().for_each(|m| *m *= gain_ratio);
            for (k, ph) in f.phase.iter_mut().enumerate() {
                *ph = wrap_phase(*ph + turn * k as f32);
            }
        }
        for k in &mut self.kernels {
            k.reconfigure(hop_ratio, gain_ratio);
        }
        for p in &mut self.post {
            p.reconfigure(hop_ratio, gain_ratio);
        }
        self.snapshots.reconfigure(hop_ratio, gain_ratio, turn);
        self.spider.reconfigure(gain_ratio);
        self.freezer.reconfigure(gain_ratio);
    }

    pub fn input(&self) -> &SpectralFrame {
        &self.input
    }

    /// Capture a freeze snapshot at the next frame.
    pub fn request_snapshot(&mut self) {
        self.snapshots.request_snapshot();
    }

    /// Fade out every snapshot, starting at the next frame.
    pub fn request_clear(&mut self) {
        self.snapshots.request_clear();
    }

    pub fn snapshot_count(&self) -> usize {
        self.snapshots.count()
    }

    /// Release one snapshot by capture age (see [`SnapshotBank::release`]).
    pub fn release_snapshot(&mut self, age: u64) -> bool {
        self.snapshots.release(age)
    }

    /// Mute or unmute one snapshot by capture age (see [`SnapshotBank::set_muted`]).
    pub fn set_snapshot_muted(&mut self, age: u64, muted: bool) -> bool {
        self.snapshots.set_muted(age, muted)
    }

    pub fn snapshots(&self) -> &SnapshotBank {
        &self.snapshots
    }

    /// Where the spider is and what it grabbed and placed, for the display.
    pub fn spider_trace(&self) -> SpiderTrace {
        self.spider.trace()
    }

    /// Auto Freeze's trace.
    pub fn freezer_trace(&self) -> SpiderTrace {
        self.freezer.trace()
    }

    /// The column you hear: the loop output after post-processing.
    pub fn output(&self) -> &SpectralFrame {
        &self.post_frame
    }

    /// Run every kernel on one column. `spectrum` holds the input and receives the output.
    pub fn process_spectrum(&mut self, spectrum: &mut [Complex32], uniforms: &Uniforms) {
        self.input.load(spectrum);
        // the previous output becomes the feedback texture
        self.feedback.copy_from(&self.out);
        // pass-through by default: an empty chain is the identity
        self.out.copy_from(&self.input);
        let ctx = FrameCtx {
            sample_rate: self.sample_rate,
            fft_size: self.fft_size,
            hop: self.hop,
            window_gain: self.window_gain,
            window_centre: self.window_centre,
            noise_gain: self.incoherent_scale.powf(crate::kernels::phase::incoherence(uniforms.diffusion)),
            frame_index: self.frame_index,
            uniforms,
        };
        for k in &mut self.kernels {
            k.process(
                &ctx,
                KernelIo {
                    input: &self.input,
                    feedback: &mut self.feedback,
                    out: &mut self.out,
                },
            );
        }
        let chain = uniforms.chain;
        let bins = self.fft_size / 2 + 1;
        // a unit that changes sides, or joins the rack, starts clean instead of
        // carrying old history
        let rack = chain.rack_mask();
        let moved = (chain.in_loop ^ self.last_in_loop) | (rack & !self.last_rack);
        self.last_in_loop = chain.in_loop;
        self.last_rack = rack;
        if moved != 0 {
            for (id, p) in self.post.iter_mut().enumerate().take(16) {
                if moved & (1 << id) != 0 {
                    p.reset(bins);
                }
            }
        }
        // experimental: post units placed inside the loop act on what is fed back
        if chain.uses_loop() {
            let before: f32 = self.out.mag.iter().map(|m| m * m).sum();
            let mut ran = false;
            for id in chain.iter() {
                if chain.is_in_loop(id) && !chain.is_off(id) {
                    if let Some(p) = self.post.get_mut(id as usize) {
                        p.process(&ctx, &self.input, &mut self.out);
                        ran = true;
                    }
                }
            }
            // energy guard: in-loop units may move energy but not add it, so the
            // decay kernel's RT60 still bounds the tail and nothing runs away
            if ran {
                let after: f32 = self.out.mag.iter().map(|m| m * m).sum();
                if after > before && after > 0.0 {
                    let g = (before / after).sqrt();
                    self.out.mag.iter_mut().for_each(|m| *m *= g);
                }
            }
        }
        // snapshots and the post pass are never written back into the feedback texture
        self.post_frame.copy_from(&self.out);
        if ctx.noise_gain != 1.0 {
            // tail bins (where the loop output beat the input, i.e. the decayed feedback
            // won) are random-phase: keep their level the same in every window mode
            for k in 0..self.post_frame.bins() {
                if self.out.mag[k] > self.input.mag[k] {
                    self.post_frame.mag[k] *= ctx.noise_gain;
                }
            }
        }
        self.snapshots.process(&ctx, &self.out, &mut self.post_frame);
        for id in chain.iter() {
            if !chain.is_in_loop(id) && !chain.is_off(id) {
                if let Some(p) = self.post.get_mut(id as usize) {
                    p.process(&ctx, &self.input, &mut self.post_frame);
                }
            }
        }
        self.spider.process(&ctx, &mut self.post_frame);
        self.freezer.process(&ctx, &mut self.post_frame);
        self.post_frame.store(spectrum);
        self.frame_index += 1;
    }
}

/// Fade time for muting the wet signal around a window switch, in seconds.
const SWITCH_FADE_SECONDS: f32 = 0.01;

/// One audio channel: STFT, kernel chain, ISTFT, then the pad delay.
///
/// The wet delay is set with [`set_delay`](Self::set_delay). The processor picks
/// the best window that fits inside it (see [`mode_for`]) and pads the rest
/// exactly. A window switch mutes the wet signal for ~10 ms on each side, and
/// the tail and snapshots carry over.
pub struct SpectralProcessor {
    stft: Stft,
    chain: SpectralChain,
    pad: DelayLine,
    /// Requested total wet delay in samples, if one was set.
    target_delay: Option<usize>,
    pending: Option<WindowMode>,
    duck: f32,
    duck_step: f32,
}

impl SpectralProcessor {
    /// The full default chain: blur loop plus post-processing. Classic windows,
    /// with a wet delay of `fft_size`, until [`set_delay`](Self::set_delay) is called.
    pub fn new(fft_size: usize, sample_rate: f32) -> Self {
        Self::with_chain(fft_size, sample_rate, default_kernels(), default_post())
    }

    /// Only the given loop kernels, with no post-processing.
    pub fn with_kernels(fft_size: usize, sample_rate: f32, kernels: Vec<Box<dyn Kernel>>) -> Self {
        Self::with_chain(fft_size, sample_rate, kernels, Vec::new())
    }

    pub fn with_chain(
        fft_size: usize,
        sample_rate: f32,
        kernels: Vec<Box<dyn Kernel>>,
        post: Vec<Box<dyn PostKernel>>,
    ) -> Self {
        let stft = Stft::new(fft_size);
        let chain = SpectralChain::new(fft_size, stft.hop(), stft.window_gain(), sample_rate, kernels, post);
        Self {
            stft,
            chain,
            pad: DelayLine::new(sample_rate),
            target_delay: None,
            pending: None,
            duck: 1.0,
            duck_step: 1.0 / (SWITCH_FADE_SECONDS * sample_rate),
        }
    }

    pub fn fft_size(&self) -> usize {
        self.stft.fft_size()
    }

    /// Latency of the STFT alone (not counting the pad), in samples.
    pub fn latency(&self) -> usize {
        self.stft.latency()
    }

    pub fn mode(&self) -> WindowMode {
        self.stft.mode()
    }

    /// The wet delay this processor is heading for: the requested delay, or the
    /// shortest possible one if less was requested.
    pub fn effective_delay(&self) -> usize {
        let n = self.stft.fft_size();
        match self.target_delay {
            Some(d) => d.max(mode_for(d, n).latency(n)),
            None => self.stft.latency(),
        }
    }

    pub fn window_gain(&self) -> f32 {
        self.stft.window_gain()
    }

    pub fn hop(&self) -> usize {
        self.stft.hop()
    }

    /// Set the total wet delay in samples. A new window mode is applied with a
    /// short mute. Pad changes glide.
    pub fn set_delay(&mut self, samples: usize) {
        if self.target_delay == Some(samples) {
            return;
        }
        self.target_delay = Some(samples);
        let n = self.stft.fft_size();
        let mode = mode_for(samples, n);
        if mode != self.stft.mode() {
            self.pending = Some(mode);
        } else {
            self.pending = None;
            self.pad.set_target(samples.saturating_sub(mode.latency(n)) as f32);
        }
    }

    /// Like [`set_delay`](Self::set_delay), but applied at once with no mute. Use it
    /// while silent, e.g. right after a reset.
    pub fn set_delay_now(&mut self, samples: usize) {
        self.target_delay = Some(samples);
        let n = self.stft.fft_size();
        let mode = mode_for(samples, n);
        self.apply_mode(mode);
        self.pad.jump(samples.saturating_sub(mode.latency(n)) as f32);
        self.pending = None;
        self.duck = 1.0;
    }

    fn apply_mode(&mut self, mode: WindowMode) {
        let old = self.stft.mode();
        if mode != old {
            self.stft.configure(mode);
            let centre = mode.centre(self.stft.fft_size());
            self.chain.reconfigure(self.stft.hop(), self.stft.window_gain(), self.stft.incoherent_scale(), centre);
        }
    }

    pub fn reset(&mut self) {
        self.stft.reset();
        self.chain.reset();
        self.pad.reset();
    }

    pub fn request_snapshot(&mut self) {
        self.chain.request_snapshot();
    }

    pub fn request_clear(&mut self) {
        self.chain.request_clear();
    }

    pub fn snapshot_count(&self) -> usize {
        self.chain.snapshot_count()
    }

    pub fn release_snapshot(&mut self, age: u64) -> bool {
        self.chain.release_snapshot(age)
    }

    pub fn set_snapshot_muted(&mut self, age: u64, muted: bool) -> bool {
        self.chain.set_snapshot_muted(age, muted)
    }

    pub fn snapshots(&self) -> &crate::snapshot::SnapshotBank {
        self.chain.snapshots()
    }

    pub fn spider_trace(&self) -> SpiderTrace {
        self.chain.spider_trace()
    }

    pub fn freezer_trace(&self) -> SpiderTrace {
        self.chain.freezer_trace()
    }

    /// Process `buf` in place, writing the wet signal (delayed by `effective_delay()`).
    /// `on_frame(input, output)` is called after each processed column, e.g. to feed a visualizer.
    pub fn process_block(
        &mut self,
        buf: &mut [f32],
        uniforms: &Uniforms,
        on_frame: &mut impl FnMut(&SpectralFrame, &SpectralFrame),
    ) {
        self.process_block_traced(buf, uniforms, &mut |i, o, _| on_frame(i, o));
    }

    /// [`process_block`](Self::process_block), also passing the traces of the granular
    /// spider and Auto Freeze (in that order) for each column.
    pub fn process_block_traced(
        &mut self,
        buf: &mut [f32],
        uniforms: &Uniforms,
        on_frame: &mut impl FnMut(&SpectralFrame, &SpectralFrame, &[SpiderTrace; 2]),
    ) {
        for s in buf.iter_mut() {
            let mut frame_done = false;
            let chain = &mut self.chain;
            let y = self.stft.process_sample(*s, &mut |spec| {
                chain.process_spectrum(spec, uniforms);
                frame_done = true;
            });
            if frame_done {
                on_frame(chain.input(), chain.output(), &[chain.spider_trace(), chain.freezer_trace()]);
            }
            *s = self.pad.process(y) * self.duck;

            // mute, switch window, unmute
            if let Some(mode) = self.pending {
                self.duck -= self.duck_step;
                if self.duck <= 0.0 {
                    self.duck = 0.0;
                    self.apply_mode(mode);
                    let n = self.stft.fft_size();
                    let d = self.target_delay.unwrap_or(n);
                    self.pad.jump(d.saturating_sub(mode.latency(n)) as f32);
                    self.pending = None;
                }
            } else if self.duck < 1.0 {
                self.duck = (self.duck + self.duck_step).min(1.0);
            }
        }
    }
}
