//! The audio engine shared by the plugin and the live host: dry/wet routing,
//! one spectral processor per channel and FFT size, and the spectrogram tap for the UI.

use spectral_core::snapshot::MAX_SNAPSHOTS;
use spectral_core::spider::TRACE_PLACED;
use spectral_core::{default_kernels_seeded, default_post, SpectralFrame, SpectralProcessor, SpiderTrace, Uniforms, FFT_SIZES};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

/// One-shot commands from the UI to the audio thread, plus the snapshot count
/// sent back. The UI bumps a counter and the audio thread acts on each new value,
/// so presses are never lost and nothing blocks.
#[derive(Default)]
pub struct Triggers {
    snapshot: AtomicU32,
    clear: AtomicU32,
    active: AtomicUsize,
    /// The wet path's actual delay in microseconds, as last reported by the audio thread.
    wet_delay_us: AtomicU32,
    /// What each snapshot slot looks like, for the UI's frozen shelf.
    slots: [SlotDisplay; MAX_SNAPSHOTS],
    /// One pending command per slot: `age * 4 + op` (see `SlotCommand`), 0 = none.
    commands: [AtomicU64; MAX_SNAPSHOTS],
}

/// A command for one snapshot, addressed by its capture age.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotCommand {
    Release = 1,
    Mute = 2,
    Unmute = 3,
}

/// How the input channels feed the effect.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum InputMode {
    /// Left and right as they come.
    #[default]
    Stereo,
    /// The left channel only, on both sides.
    MonoLeft,
    /// The right channel only, on both sides.
    MonoRight,
    /// Left and right summed to mono (at -6 dB each).
    MonoSum,
}

impl InputMode {
    pub const ALL: [InputMode; 4] = [InputMode::Stereo, InputMode::MonoLeft, InputMode::MonoRight, InputMode::MonoSum];

    pub fn label(self) -> &'static str {
        match self {
            InputMode::Stereo => "Stereo",
            InputMode::MonoLeft => "L",
            InputMode::MonoRight => "R",
            InputMode::MonoSum => "Sum",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i.min(3)]
    }

    #[inline]
    pub fn route(self, l: f32, r: f32) -> (f32, f32) {
        match self {
            InputMode::Stereo => (l, r),
            InputMode::MonoLeft => (l, l),
            InputMode::MonoRight => (r, r),
            InputMode::MonoSum => {
                let m = 0.5 * (l + r);
                (m, m)
            }
        }
    }
}

/// How long the effect rings after the input stops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tail {
    /// Held snapshots sustain until released.
    Forever,
    Samples(u32),
}

/// One snapshot slot as the UI sees it. The audio thread writes these with
/// plain atomic stores: the picture only on capture, and the gain every block.
pub struct SlotDisplay {
    active: AtomicBool,
    muted: AtomicBool,
    gain: AtomicU32,
    age: AtomicU64,
    rows: [AtomicU32; ROWS],
}

impl Default for SlotDisplay {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            gain: AtomicU32::new(0),
            age: AtomicU64::new(u64::MAX),
            rows: std::array::from_fn(|_| AtomicU32::new(f32::to_bits(-120.0))),
        }
    }
}

/// A copy of one sounding snapshot slot, for drawing.
#[derive(Clone)]
pub struct FrozenSlot {
    pub active: bool,
    pub muted: bool,
    pub gain: f32,
    pub age: u64,
    /// The captured image as dB rows (same layout as [`Column`]).
    pub rows: [f32; ROWS],
}

impl Triggers {
    pub fn snapshot(&self) {
        self.snapshot.fetch_add(1, Relaxed);
    }
    pub fn clear(&self) {
        self.clear.fetch_add(1, Relaxed);
    }
    /// Ask the audio thread to apply `cmd` to the snapshot captured as `age`.
    /// `slot` is where the UI saw it; a stale age is ignored.
    pub fn command(&self, slot: usize, age: u64, cmd: SlotCommand) {
        if let Some(c) = self.commands.get(slot) {
            c.store(age.wrapping_mul(4) | cmd as u64, Relaxed);
        }
    }

    /// Which slot holds the snapshot captured as `age`, if it is still shown.
    pub fn slot_index(&self, age: u64) -> Option<usize> {
        self.slots.iter().position(|d| d.age.load(Relaxed) == age)
    }

    /// Number of snapshots held, as last reported by the audio thread.
    pub fn active(&self) -> usize {
        self.active.load(Relaxed)
    }

    /// The wet path's actual delay in ms: the Pre-delay setting, or the shortest
    /// delay the current FFT size allows if that is longer.
    pub fn wet_delay_ms(&self) -> f32 {
        self.wet_delay_us.load(Relaxed) as f32 / 1000.0
    }

    /// Every sounding snapshot (held or fading out), oldest first.
    pub fn frozen(&self) -> Vec<FrozenSlot> {
        let mut v: Vec<FrozenSlot> = self
            .slots
            .iter()
            .filter(|d| f32::from_bits(d.gain.load(Relaxed)) > 0.0 || d.active.load(Relaxed))
            .map(|d| FrozenSlot {
                active: d.active.load(Relaxed),
                muted: d.muted.load(Relaxed),
                gain: f32::from_bits(d.gain.load(Relaxed)),
                age: d.age.load(Relaxed),
                rows: std::array::from_fn(|r| f32::from_bits(d.rows[r].load(Relaxed))),
            })
            .collect();
        v.sort_by_key(|f| f.age);
        v
    }
}

/// The audio-thread side: remembers the counter values it has already handled.
#[derive(Default)]
pub struct TriggerReader {
    snapshot: u32,
    clear: u32,
}

impl TriggerReader {
    /// Returns (new snapshot presses, clear pressed) since the last poll.
    pub fn poll(&mut self, t: &Triggers) -> (u32, bool) {
        let s = t.snapshot.load(Relaxed);
        let c = t.clear.load(Relaxed);
        let snaps = s.wrapping_sub(self.snapshot);
        let clear = c != self.clear;
        self.snapshot = s;
        self.clear = c;
        (snaps, clear)
    }
}

/// Number of rows (log-spaced frequencies) in the spectrogram view.
pub const ROWS: usize = 160;
pub const VIEW_MIN_HZ: f32 = 30.0;
pub const VIEW_MAX_HZ: f32 = 18_000.0;

/// Time per spectrogram column. Columns go out at this fixed rate whatever the
/// STFT hop, so the view scrolls at the same speed for every FFT size and
/// Pre-delay (480 columns = 4.8 s of history).
pub const COLUMN_SECONDS: f32 = 0.01;

/// One spectrogram column sent to the UI, in dBFS-ish units.
#[derive(Clone, Copy)]
pub struct Column {
    pub input: [f32; ROWS],
    pub output: [f32; ROWS],
    /// The granular spider at this column, with every placement that started in it.
    pub spider: SpiderTrace,
    /// Auto Freeze, likewise.
    pub freezer: SpiderTrace,
}

impl Column {
    /// A silent column.
    pub fn silent(db: f32) -> Self {
        Self { input: [db; ROWS], output: [db; ROWS], spider: SpiderTrace::default(), freezer: SpiderTrace::default() }
    }

    /// Take the spiders' latest state, and add this frame's placements to the column's.
    fn merge_spiders(&mut self, t: &[SpiderTrace; 2]) {
        merge(&mut self.spider, &t[0]);
        merge(&mut self.freezer, &t[1]);
    }
}

fn merge(dst: &mut SpiderTrace, t: &SpiderTrace) {
    let placed = *dst;
    *dst = *t;
    dst.placed = placed.placed;
    dst.placed_count = placed.placed_count;
    for p in &t.placed[..t.placed_count as usize] {
        let n = dst.placed_count as usize;
        if n < TRACE_PLACED {
            dst.placed[n] = *p;
            dst.placed_count += 1;
        }
    }
}

/// Everything the engine needs for one block.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub uniforms: Uniforms,
    /// Index into `FFT_SIZES`.
    pub fft_index: usize,
    /// 0 = dry only, 0.5 = both at full level, 1 = wet only.
    pub mix: f32,
    pub gain_db: f32,
    /// Delay of the wet signal in ms. Short delays use low-delay STFT windows.
    pub predelay_ms: f32,
    pub input_mode: InputMode,
    /// Output the untouched input (the effect keeps running underneath).
    pub bypass: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            uniforms: Uniforms::default(),
            fft_index: 1,
            mix: 0.5,
            gain_db: 0.0,
            predelay_ms: 3.0,
            input_mode: InputMode::Stereo,
            bypass: false,
        }
    }
}

/// Crossfade time for input-mode and bypass changes.
const SWITCH_SECONDS: f32 = 0.01;

pub struct Engine {
    /// `[channel][fft size index]`. Everything is preallocated, so switching FFT size never allocates.
    procs: Vec<Vec<SpectralProcessor>>,
    active: usize,
    sample_rate: f32,
    max_block: usize,
    dry: Vec<Vec<f32>>,
    /// The input before routing, for Bypass.
    orig: Vec<Vec<f32>>,
    mode: InputMode,
    mode_from: InputMode,
    /// 0 → 1 crossfade from `mode_from` to `mode`.
    mode_fade: f32,
    /// 0 = effect, 1 = bypassed.
    bypass: f32,
    mix: f32,
    gain: f32,
    columns: Option<rtrb::Producer<Column>>,
    /// The loudest rows of the frames since the last column was sent.
    column_acc: Column,
    /// Seconds of frames accumulated towards the next column.
    column_time: f32,
    triggers: Arc<Triggers>,
    reader: TriggerReader,
}

impl Engine {
    /// Allocates everything. Call this off the audio thread.
    pub fn new(
        channels: usize,
        sample_rate: f32,
        max_block: usize,
        columns: Option<rtrb::Producer<Column>>,
        triggers: Arc<Triggers>,
    ) -> Self {
        let max_block = max_block.max(64);
        let procs = (0..channels)
            .map(|ch| {
                FFT_SIZES
                    .iter()
                    .map(|&n| {
                        // a different random seed per channel decorrelates L/R, for a wide stereo tail
                        let seed = 0x1234_5678 ^ (ch as u32 + 1).wrapping_mul(0x9E37_79B9);
                        SpectralProcessor::with_chain(n, sample_rate, default_kernels_seeded(seed), default_post())
                    })
                    .collect()
            })
            .collect();
        Self {
            procs,
            active: usize::MAX,
            sample_rate,
            max_block,
            dry: vec![vec![0.0; max_block]; channels],
            orig: vec![vec![0.0; max_block]; channels],
            mode: InputMode::Stereo,
            mode_from: InputMode::Stereo,
            mode_fade: 1.0,
            bypass: 0.0,
            mix: f32::NAN,
            gain: f32::NAN,
            columns,
            column_acc: Column::silent(f32::NEG_INFINITY),
            column_time: 0.0,
            reader: TriggerReader { snapshot: triggers.snapshot.load(Relaxed), clear: triggers.clear.load(Relaxed) },
            triggers,
        }
    }

    pub fn reset(&mut self) {
        for ch in &mut self.procs {
            for p in ch {
                p.reset();
            }
        }
    }

    /// Process every channel in place. Real-time safe.
    pub fn process(&mut self, channels: &mut [&mut [f32]], s: &Settings, send_columns: bool) {
        let fft_index = s.fft_index.min(FFT_SIZES.len() - 1);
        let delay = (s.predelay_ms.max(0.0) * 0.001 * self.sample_rate).round() as usize;
        if fft_index != self.active {
            // a snapshot belongs to one FFT size, so switching drops them
            for ch in &mut self.procs {
                ch[fft_index].reset();
                ch[fft_index].set_delay_now(delay);
            }
            self.active = fft_index;
        }
        if s.input_mode != self.mode {
            self.mode_from = self.mode;
            self.mode = s.input_mode;
            self.mode_fade = 0.0;
        }
        let (snaps, clear) = self.reader.poll(&self.triggers);
        for c in &self.triggers.commands {
            let cmd = c.swap(0, Relaxed);
            if cmd == 0 {
                continue;
            }
            let age = cmd >> 2;
            for ch in &mut self.procs {
                let p = &mut ch[fft_index];
                match cmd & 3 {
                    1 => p.release_snapshot(age),
                    2 => p.set_snapshot_muted(age, true),
                    _ => p.set_snapshot_muted(age, false),
                };
            }
        }
        for ch in &mut self.procs {
            // glides (or ducks across a window switch) towards the new delay
            ch[fft_index].set_delay(delay);
            if clear {
                ch[fft_index].request_clear();
            }
            for _ in 0..snaps.min(8) {
                ch[fft_index].request_snapshot();
            }
        }
        let len = channels.first().map_or(0, |c| c.len());
        let mut start = 0;
        while start < len {
            let end = (start + self.max_block).min(len);
            self.process_chunk(channels, start, end, s, send_columns);
            start = end;
        }
        self.publish_snapshots(fft_index);
        if let Some(ch) = self.procs.first() {
            let us = ch[fft_index].effective_delay() as f32 * 1e6 / self.sample_rate;
            self.triggers.wet_delay_us.store(us as u32, Relaxed);
        }
    }

    /// Send the snapshot slots (channel 0) to the UI: the picture when a new one
    /// was captured, and the fade gain every block. Real-time safe.
    fn publish_snapshots(&mut self, fft_index: usize) {
        let Some(ch) = self.procs.first() else { return };
        let p = &ch[fft_index];
        self.triggers.active.store(p.snapshot_count(), Relaxed);
        let fft_size = FFT_SIZES[fft_index];
        let gain = p.window_gain();
        for (slot, d) in p.snapshots().slots().zip(&self.triggers.slots) {
            let sounding = slot.active || slot.gain > 0.0;
            if sounding && d.age.load(Relaxed) != slot.age {
                let mut rows = [0.0; ROWS];
                mag_to_rows(slot.mag, fft_size, self.sample_rate, gain, &mut rows);
                for (a, v) in d.rows.iter().zip(rows) {
                    a.store(v.to_bits(), Relaxed);
                }
                d.age.store(slot.age, Relaxed);
            }
            d.active.store(slot.active, Relaxed);
            d.muted.store(slot.muted, Relaxed);
            d.gain.store(slot.gain.to_bits(), Relaxed);
        }
    }

    /// How long the output keeps ringing once the input stops, for the host.
    pub fn tail(&self, s: &Settings) -> Tail {
        let Some(ch) = self.procs.first() else { return Tail::Samples(0) };
        let index = if self.active < FFT_SIZES.len() { self.active } else { s.fft_index.min(FFT_SIZES.len() - 1) };
        let mut fading = false;
        for slot in ch[index].snapshots().slots() {
            if slot.active {
                return Tail::Forever;
            }
            fading |= slot.gain > 0.0;
        }
        let u = &s.uniforms;
        let secs = s.predelay_ms * 0.001
            + FFT_SIZES[index] as f32 / self.sample_rate
            + 1.2 * u.rt60
            + if fading { u.snapshot_release } else { 0.0 };
        Tail::Samples((secs.min(60.0) * self.sample_rate) as u32)
    }

    fn process_chunk(&mut self, channels: &mut [&mut [f32]], start: usize, end: usize, s: &Settings, send: bool) {
        let n = end - start;
        let switch_step = 1.0 / (SWITCH_SECONDS * self.sample_rate);
        // keep the untouched input for Bypass, then route the input channels
        for (ch, samples) in channels.iter().enumerate().take(self.orig.len()) {
            self.orig[ch][..n].copy_from_slice(&samples[start..end]);
        }
        if channels.len() >= 2 && self.orig.len() >= 2 && !(self.mode == InputMode::Stereo && self.mode_fade >= 1.0) {
            let (left, rest) = channels.split_at_mut(1);
            for i in 0..n {
                self.mode_fade = (self.mode_fade + switch_step).min(1.0);
                let (l, r) = (self.orig[0][i], self.orig[1][i]);
                let (al, ar) = self.mode_from.route(l, r);
                let (bl, br) = self.mode.route(l, r);
                let f = self.mode_fade;
                left[0][start + i] = al + (bl - al) * f;
                rest[0][start + i] = ar + (br - ar) * f;
            }
        }
        let bypass0 = self.bypass;
        let bypass_target = if s.bypass { 1.0 } else { 0.0 };
        let bypass_at = |i: usize| {
            let moved = switch_step * (i + 1) as f32;
            bypass0 + (bypass_target - bypass0).clamp(-moved, moved)
        };
        let target_mix = s.mix.clamp(0.0, 1.0);
        let target_gain = 10f32.powf(s.gain_db / 20.0);
        if self.mix.is_nan() {
            self.mix = target_mix;
            self.gain = target_gain;
        }
        let (mix0, gain0) = (self.mix, self.gain);
        let fft_size = FFT_SIZES[self.active];
        let sr = self.sample_rate;
        // a window switch inside this chunk changes the gain, which only skews one column
        let gain = self.procs.first().map_or(1.0, |c| c[self.active].window_gain());

        for (ch, samples) in channels.iter_mut().enumerate().take(self.procs.len()) {
            let samples = &mut samples[start..end];
            self.dry[ch][..n].copy_from_slice(samples);
            let tx = &mut self.columns;
            let acc = &mut self.column_acc;
            let acc_time = &mut self.column_time;
            let frame_seconds = self.procs[ch][self.active].hop() as f32 / sr;
            self.procs[ch][self.active].process_block_traced(samples, &s.uniforms, &mut |inp, out, spider| {
                if ch != 0 || !send {
                    return;
                }
                let Some(tx) = tx.as_mut() else { return };
                let mut rows = [0.0; ROWS];
                frame_to_rows(inp, fft_size, sr, gain, &mut rows);
                acc.input.iter_mut().zip(&rows).for_each(|(a, &r)| *a = a.max(r));
                frame_to_rows(out, fft_size, sr, gain, &mut rows);
                acc.output.iter_mut().zip(&rows).for_each(|(a, &r)| *a = a.max(r));
                acc.merge_spiders(spider);
                *acc_time += frame_seconds;
                if *acc_time < COLUMN_SECONDS {
                    return;
                }
                // long hops cover several columns: repeat the frame so time stays to scale
                while *acc_time >= COLUMN_SECONDS {
                    *acc_time -= COLUMN_SECONDS;
                    if tx.slots() > 0 {
                        let _ = tx.push(*acc);
                    }
                    // a placement flashes once, in the first column it lands in
                    acc.spider.placed_count = 0;
                    acc.freezer.placed_count = 0;
                }
                acc.input.fill(f32::NEG_INFINITY);
                acc.output.fill(f32::NEG_INFINITY);
            });
            // linear ramps for mix and gain over the chunk, so they never click
            for (i, x) in samples.iter_mut().enumerate() {
                let t = (i + 1) as f32 / n as f32;
                let m = mix0 + (target_mix - mix0) * t;
                let g = gain0 + (target_gain - gain0) * t;
                let dry_g = (2.0 * (1.0 - m)).min(1.0);
                let wet_g = (2.0 * m).min(1.0);
                let y = (self.dry[ch][i] * dry_g + *x * wet_g) * g;
                let b = bypass_at(i);
                *x = y + (self.orig[ch][i] - y) * b;
            }
        }
        if n > 0 {
            self.bypass = bypass_at(n - 1);
        }
        self.mix = target_mix;
        self.gain = target_gain;
    }
}

/// Reduce a spectral frame to `ROWS` log-spaced dB values (the loudest bin per row).
/// `window_gain` is the magnitude of a full-scale sine (`SpectralProcessor::window_gain`).
pub fn frame_to_rows(frame: &SpectralFrame, fft_size: usize, sample_rate: f32, window_gain: f32, out: &mut [f32; ROWS]) {
    mag_to_rows(&frame.mag, fft_size, sample_rate, window_gain, out)
}

/// Same as [`frame_to_rows`], for a bare magnitude slice.
pub fn mag_to_rows(mag: &[f32], fft_size: usize, sample_rate: f32, window_gain: f32, out: &mut [f32; ROWS]) {
    let bins = mag.len();
    if bins == 0 {
        out.fill(-180.0);
        return;
    }
    let hz_to_bin = fft_size as f32 / sample_rate;
    let norm = 1.0 / window_gain.max(1e-9);
    let ratio = VIEW_MAX_HZ / VIEW_MIN_HZ;
    let top = (bins - 1) as f32;
    let edge = |r: usize| VIEW_MIN_HZ * ratio.powf(r as f32 / ROWS as f32) * hz_to_bin;
    for (r, o) in out.iter_mut().enumerate() {
        // the row's frequency span, in bins
        let (a, b) = (edge(r).min(top), edge(r + 1).min(top));
        let (k0, k1) = (a.ceil() as usize, b.floor() as usize);
        let m = if k0 <= k1 {
            // the loudest bin inside the row
            mag[k0..=k1].iter().cloned().fold(0.0f32, f32::max)
        } else {
            // narrower than a bin: interpolate at the row's centre, so the image keeps its frequency scale
            let c = 0.5 * (a + b);
            let i = c.floor() as usize;
            let j = (i + 1).min(bins - 1);
            let t = c - i as f32;
            mag[i] + (mag[j] - mag[i]) * t
        };
        *o = 20.0 * (m * norm).max(1e-9).log10();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_press_is_seen_exactly_once() {
        let t = Triggers::default();
        let mut r = TriggerReader::default();
        assert_eq!(r.poll(&t), (0, false));
        t.snapshot();
        t.snapshot();
        assert_eq!(r.poll(&t), (2, false));
        assert_eq!(r.poll(&t), (0, false));
        t.clear();
        assert_eq!(r.poll(&t), (0, true));
        assert_eq!(r.poll(&t), (0, false));
    }

    #[test]
    fn engine_takes_snapshots_and_reports_the_count() {
        let t = Arc::new(Triggers::default());
        let mut e = Engine::new(2, 48_000.0, 512, None, t.clone());
        let s = Settings { predelay_ms: 30.0, ..Settings::default() };
        let mut l = vec![0.1f32; 512];
        let mut r = vec![0.1f32; 512];
        e.process(&mut [&mut l, &mut r], &s, false);
        t.snapshot();
        t.snapshot();
        e.process(&mut [&mut l, &mut r], &s, false);
        assert_eq!(t.active(), 2);
        // the UI sees both snapshots, oldest first, with their pictures
        let frozen = t.frozen();
        assert_eq!(frozen.len(), 2);
        assert!(frozen[0].age < frozen[1].age && frozen.iter().all(|f| f.active));
        assert!(frozen[0].rows.iter().any(|&db| db > -100.0));
        t.clear();
        e.process(&mut [&mut l, &mut r], &s, false);
        assert_eq!(t.active(), 0);
        // released snapshots stay visible while they fade out
        let fading = t.frozen();
        assert_eq!(fading.len(), 2);
        assert!(fading.iter().all(|f| !f.active && f.gain > 0.0));
    }

    #[test]
    fn reports_the_wet_delay_and_clamps_it_to_the_minimum() {
        let t = Arc::new(Triggers::default());
        let mut e = Engine::new(1, 48_000.0, 512, None, t.clone());
        let mut s = Settings { mix: 1.0, predelay_ms: 30.0, ..Settings::default() };
        let mut x = vec![0.0f32; 512];
        e.process(&mut [&mut x], &s, false);
        assert!((t.wet_delay_ms() - 30.0).abs() < 0.05, "{}", t.wet_delay_ms());
        // 0.5 ms is below two of the smallest hops (64 samples = 1.33 ms)
        s.predelay_ms = 0.5;
        for _ in 0..20 {
            e.process(&mut [&mut x], &s, false);
        }
        assert!((t.wet_delay_ms() - 64.0 / 48.0).abs() < 0.05, "{}", t.wet_delay_ms());
    }

    #[test]
    fn a_full_scale_sine_reads_zero_db_in_every_window_mode() {
        for delay in [4096, 200] {
            let mut p = SpectralProcessor::with_chain(1024, 48_000.0, Vec::new(), Vec::new());
            p.set_delay_now(delay);
            let sr = 48_000.0;
            // exactly on bin 21, so window scalloping doesn't blur the comparison
            let hz = 21.0 * sr / 1024.0;
            let mut x: Vec<f32> = (0..8192).map(|i| (std::f32::consts::TAU * hz * i as f32 / sr).sin()).collect();
            let mut peak = -200.0f32;
            let gain = p.window_gain();
            p.process_block(&mut x, &Uniforms::default(), &mut |inp, _| {
                let mut rows = [0.0; ROWS];
                frame_to_rows(inp, 1024, sr, gain, &mut rows);
                peak = rows.iter().cloned().fold(peak, f32::max);
            });
            assert!(peak.abs() < 1.0, "delay {delay}: {peak} dB");
        }
    }

    /// Process `blocks` 512-sample blocks of constant (l, r) and return the last output pair.
    fn run_const(e: &mut Engine, s: &Settings, l: f32, r: f32, blocks: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut a, mut b) = (vec![l; 512], vec![r; 512]);
        for _ in 0..blocks {
            a.fill(l);
            b.fill(r);
            e.process(&mut [&mut a, &mut b], s, false);
        }
        (a, b)
    }

    #[test]
    fn input_modes_route_left_and_right() {
        // dry only, so the output is the routed input
        for (mode, want) in [
            (InputMode::Stereo, (0.5, -0.25)),
            (InputMode::MonoLeft, (0.5, 0.5)),
            (InputMode::MonoRight, (-0.25, -0.25)),
            (InputMode::MonoSum, (0.125, 0.125)),
        ] {
            let t = Arc::new(Triggers::default());
            let mut e = Engine::new(2, 48_000.0, 512, None, t);
            let s = Settings { mix: 0.0, input_mode: mode, ..Settings::default() };
            let (l, r) = run_const(&mut e, &s, 0.5, -0.25, 4);
            assert!((l[511] - want.0).abs() < 1e-5 && (r[511] - want.1).abs() < 1e-5, "{mode:?}: {} {}", l[511], r[511]);
        }
    }

    #[test]
    fn switching_input_mode_and_bypass_never_clicks() {
        let t = Arc::new(Triggers::default());
        let mut e = Engine::new(2, 48_000.0, 64, None, t);
        let mut s = Settings { mix: 0.0, ..Settings::default() };
        let mut prev = 0.5;
        let mut max_step = 0.0f32;
        // small blocks, as some hosts use, and a full swing from 0.5 to -0.25 on the left
        for block in 0..200 {
            if block == 20 {
                s.input_mode = InputMode::MonoRight;
            }
            if block == 100 {
                s.bypass = true;
            }
            let (mut a, mut b) = (vec![0.5f32; 32], vec![-0.25f32; 32]);
            e.process(&mut [&mut a, &mut b], &s, false);
            for &x in &a {
                max_step = max_step.max((x - prev).abs());
                prev = x;
            }
        }
        // 0.75 spread over 10 ms (480 samples) is about 0.0016 per sample
        assert!(max_step < 0.003, "{max_step}");
        assert!((prev - 0.5).abs() < 1e-5, "bypass outputs the untouched left input, got {prev}");
    }

    #[test]
    fn slot_commands_reach_both_channels_and_stale_ones_are_ignored() {
        let t = Arc::new(Triggers::default());
        let mut e = Engine::new(2, 48_000.0, 512, None, t.clone());
        let s = Settings::default();
        let tone = |i: usize| (i as f32 * 0.07).sin() * 0.3;
        let mut l: Vec<f32> = (0..512).map(tone).collect();
        let mut r = l.clone();
        e.process(&mut [&mut l, &mut r], &s, false);
        t.snapshot();
        t.snapshot();
        e.process(&mut [&mut l, &mut r], &s, false);
        let f = t.frozen();
        assert_eq!(f.len(), 2);
        let slot_of = |age: u64| e.procs[0][1].snapshots().slots().position(|v| v.age == age && v.active).unwrap();
        let i0 = slot_of(f[0].age);
        t.command(i0, f[0].age, SlotCommand::Mute);
        t.command(slot_of(f[1].age), 9999, SlotCommand::Release); // stale
        e.process(&mut [&mut l, &mut r], &s, false);
        for ch in &e.procs {
            let views: Vec<_> = ch[1].snapshots().slots().filter(|v| v.active).collect();
            assert_eq!(views.len(), 2, "stale release ignored");
            assert!(views.iter().any(|v| v.muted && v.age == f[0].age));
        }
        assert!(t.frozen().iter().any(|x| x.muted));
        t.command(i0, f[0].age, SlotCommand::Release);
        e.process(&mut [&mut l, &mut r], &s, false);
        for ch in &e.procs {
            assert_eq!(ch[1].snapshot_count(), 1);
        }
    }

    #[test]
    fn tail_covers_the_decay_and_snapshots_keep_the_host_running() {
        let t = Arc::new(Triggers::default());
        let mut e = Engine::new(2, 48_000.0, 512, None, t.clone());
        let s = Settings { uniforms: Uniforms { rt60: 4.0, ..Uniforms::default() }, ..Settings::default() };
        run_const(&mut e, &s, 0.1, 0.1, 2);
        match e.tail(&s) {
            Tail::Samples(n) => assert!(n as f32 >= 4.0 * 48_000.0, "{n}"),
            Tail::Forever => panic!("no snapshots yet"),
        }
        t.snapshot();
        run_const(&mut e, &s, 0.1, 0.1, 2);
        assert_eq!(e.tail(&s), Tail::Forever);
        t.clear();
        run_const(&mut e, &s, 0.0, 0.0, 1);
        match e.tail(&s) {
            Tail::Samples(n) => assert!(n as f32 >= (4.0 + s.uniforms.snapshot_release) * 48_000.0, "{n}"),
            Tail::Forever => panic!("released"),
        }
    }

    #[test]
    fn columns_scroll_at_a_fixed_rate_for_every_fft_size_and_delay() {
        for (fft_index, predelay_ms) in [(0, 3.0), (1, 3.0), (3, 1.0), (3, 200.0), (2, 30.0)] {
            let (tx, mut rx) = rtrb::RingBuffer::new(4096);
            let mut e = Engine::new(1, 48_000.0, 512, Some(tx), Arc::new(Triggers::default()));
            let s = Settings { fft_index, predelay_ms, ..Settings::default() };
            let mut x = vec![0.1f32; 480];
            // 2 s of audio
            for _ in 0..200 {
                e.process(&mut [&mut x], &s, true);
            }
            let mut n = 0;
            while rx.pop().is_ok() {
                n += 1;
            }
            assert!((n as i32 - 200).abs() <= 3, "fft {fft_index}, {predelay_ms} ms: {n} columns in 2 s");
        }
    }
}
