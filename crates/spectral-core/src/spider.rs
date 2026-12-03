//! The granular spider: a bot that walks over the wet spectrogram, grabs
//! rectangular fragments of it with its arms, and places copies of them later
//! in time, like a granular delay drawn on the image.
//!
//! Every [`SpiderParams::rate`] seconds⁻¹ it picks a number of arms. Each arm
//! copies the last `width` seconds of a band `height` semitones tall near the
//! bot, then places that fragment `repeats` times, `dist` apart, each repeat
//! shifted `offset` semitones further. Fragments are stored on a log-frequency
//! grid, so the shift is a true pitch shift, with each row's phase advance, so
//! placed partials keep their pitch. Blur (time and frequency) is applied once
//! at capture; at 0 the fragment is placed as is, with hard edges.
//!
//! The bot glides toward the loud part of the spectrum around it; `roam` sets how
//! fast and how restlessly. With `feedback`, placed fragments can be grabbed again.
//!
//! In [`SpiderMode::Freeze`] (Auto Freeze) each arm instead freezes its
//! band where it found it: the band's spectrum, averaged over `width`, keeps
//! ringing at its own pitch as a held layer, fading in over 20 ms and falling
//! 60 dB over [`SpiderParams::decay`]. Diffusion jitters its phases, as for Freeze.
//!
//! Both modes can tune what they grab onto the notes of [`Uniforms::scale`]
//! ([`SpiderParams::tune`]); the copy spider can also snap its offsets to the
//! scale's intervals ([`SpiderParams::snap`]).
//!
//! Runs at the very end of the wet chain. Everything is allocated in [`Spider::reset`].
//!
//! [`Uniforms::scale`]: crate::Uniforms::scale

use crate::frame::wrap_phase;
use crate::row_history::{self, RowHistory};
use crate::kernel::{FrameCtx, SpiderBlend, SpiderParams, REF_FRAME_SECONDS};
use crate::kernels::phase::{lock_regions, Diffuse, LOCK_RADIUS};
use crate::kernels::resize_zeroed;
use crate::scale::{self, Key};
use crate::SpectralFrame;
use std::f32::consts::TAU;

/// What the spider does with what it grabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpiderMode {
    /// Place copies later in time (the granular spider, [`Uniforms::spider`](crate::Uniforms::spider)).
    #[default]
    Copy,
    /// Hold the band in place, decaying (Auto Freeze, [`Uniforms::freezer`](crate::Uniforms::freezer)).
    Freeze,
}

/// A measured frequency within 2 semitones of its row is trusted for tuning.
/// Frequency ratio between neighbouring fragment rows.
const ROW_RATIO: f32 = 1.014_545_3; // 2^(1/48)
/// A row whose advance changes less than this between two columns (about 2 Hz) holds a
/// steady partial rather than noise.
const STEADY_ADV: f32 = 0.067;
/// The fewest rows on each side of a partial's peak row that can belong to its lobe.
const LOBE_ROWS: usize = 3;
/// A partial's leakage is looked for this many bins either side of its peak…
const SKIRT_BINS: f32 = 6.0;
/// …in rows at least 20 dB below it.
const SKIRT_LEVEL: f32 = 0.1;

/// Main lobe of the analysis window's spectrum (a sine window), 1 at the centre, 0
/// from 1.5 bins away.
fn main_lobe(d: f32) -> f32 {
    let x = d.abs();
    if x >= 1.5 {
        0.0
    } else if (x - 0.5).abs() < 1e-4 {
        std::f32::consts::FRAC_PI_4
    } else {
        (std::f32::consts::PI * x).cos() / (1.0 - 4.0 * x * x)
    }
}

const NEAR_LO: f32 = 0.890_899; // 2^(-2/12)
const NEAR_HI: f32 = 1.122_462; // 2^(2/12)
/// Fade-in of a held layer, in seconds.
const HOLD_FADE_IN: f32 = 0.02;
/// A held layer retired early to make room falls 60 dB in this many seconds.
const RETIRE_SECONDS: f32 = 0.05;
/// −60 dB: a held layer this quiet is dropped.
const SILENT: f32 = 1e-3;

/// Lowest frequency the bot and its fragments reach, in Hz.
pub const F_LOW: f32 = 30.0;
pub const MAX_ARMS: usize = 8;
/// Fragments held at once.
pub const SLOTS: usize = 16;
/// Pending placements.
pub const MAX_PLACE: usize = 64;
/// Placements reported to the UI per frame.
pub const TRACE_PLACED: usize = 8;
/// Fragment rows per semitone (48 per octave).
const ROWS_PER_ST: f32 = 4.0;
const ROWS_PER_OCT: f32 = 12.0 * ROWS_PER_ST;
/// Longest fragment, in seconds.
pub const MAX_WIDTH_S: f32 = 0.5;
const MAX_HEIGHT_ST: f32 = 24.0;
/// Extra rows / columns around a blurred fragment, at full blur.
const MAX_MARGIN: usize = 8;
const MAX_C: usize = 112;
const MAX_R: usize = 112;
const PLANE: usize = SLOTS * MAX_C * MAX_R;

#[derive(Clone, Copy, Default)]
struct Frag {
    /// Octaves above `F_LOW` of row 0.
    oct0: f32,
    rows: usize,
    cols: usize,
    /// Placements still using this slot.
    refs: u16,
    /// The captured core (no blur margins), for the display: its frequency edges
    /// in octaves above `F_LOW`, and its columns.
    core_lo: f32,
    core_hi: f32,
    cc: u16,
    /// Columns of history it was taken from (`cc`, or the averaged span in freeze mode).
    span: u16,
}

#[derive(Clone, Copy, Default)]
struct Place {
    slot: u8,
    /// Time of the fragment's first column, in seconds.
    start: f64,
    /// Shift in octaves.
    shift: f32,
    /// Held layers: the gain this frame, and the early-retirement fade (1 = none).
    gain: f32,
    fade: f32,
    /// The source arm's id.
    id: u32,
}

/// An arm drawn at a grab, waiting for its capture (one per frame, so a grab never spikes the CPU).
#[derive(Clone, Copy, Default)]
struct Pending {
    arm: u8,
    id: u32,
    yc: f32,
    w: f32,
    h: f32,
    reps: u8,
    dist: f64,
    /// Offset per placement, semitones.
    off: f32,
    /// When the grab happened.
    at: f64,
    /// How far before the grab the fragment ends, in seconds.
    reach: f32,
}

/// Least time between two captures, in seconds.
const CAPTURE_GAP: f64 = 0.001;
/// How late a capture can run after its grab, plus the longest fragment: the history length.
const HISTORY_SECONDS: f32 = MAX_WIDTH_S + 0.25;
/// How far back the granular spider can reach for a fragment, in seconds (about the visible spectrogram).
pub const MAX_REACH_S: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ArmTrace {
    /// False when there was no free fragment slot for this arm.
    pub active: bool,
    /// True once its fragment was taken: from then on the rectangle is exactly
    /// the captured area (before, it is where the arm is aiming).
    pub captured: bool,
    /// Unique per arm and grab (grab number × 8 + arm).
    pub id: u32,
    pub hz_lo: f32,
    pub hz_hi: f32,
    /// The source rectangle ends `age_s + reach_s` seconds ago and is `width_s` wide:
    /// `age_s` is the time since the grab, `reach_s` how far before the grab it reached.
    pub age_s: f32,
    pub width_s: f32,
    pub reach_s: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaceTrace {
    pub hz_lo: f32,
    pub hz_hi: f32,
    pub width_s: f32,
    /// The copied area (without its blur margins) starts this long from now. Copies are
    /// reported once, when they are scheduled, so most start in the future; a copy that
    /// overlaps its own source can start slightly in the past.
    pub lead_s: f32,
    /// The source arm's [`ArmTrace::id`], and which repeat this is (1 = first).
    pub id: u32,
    pub rep: u8,
    /// Its pitch offset from the source, semitones.
    pub shift_st: f32,
}

/// A band Auto Freeze is holding.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldTrace {
    /// The source arm's [`ArmTrace::id`].
    pub id: u32,
    pub hz_lo: f32,
    pub hz_hi: f32,
    /// Seconds since it was frozen.
    pub age_s: f32,
    /// Its gain now (0..1).
    pub gain: f32,
}

/// What the UI draws: the bot, its arms' last grab, and the placements that
/// started this frame. `Copy` and allocation-free.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpiderTrace {
    pub on: bool,
    pub bot_hz: f32,
    pub arms: [ArmTrace; MAX_ARMS],
    pub arm_count: u8,
    pub placed: [PlaceTrace; TRACE_PLACED],
    pub placed_count: u8,
    /// Auto Freeze: the bands it holds.
    pub held: [HeldTrace; SLOTS],
    pub held_count: u8,
}

pub struct Spider {
    mode: SpiderMode,
    bins: usize,
    history: RowHistory,
    mag: Vec<f32>,
    adv: Vec<f32>,
    alpha: Vec<f32>,
    frags: [Frag; SLOTS],
    places: [Place; MAX_PLACE],
    n_places: usize,
    pending: [Pending; MAX_ARMS],
    n_pending: usize,
    last_capture: f64,
    /// The wet frame before placements, then the grab source.
    src: Vec<f32>,
    pre_phase: Vec<f32>,
    /// Synthesized phase per bin, for bins the fragments write.
    acc: Vec<f32>,
    /// 1 where a placement advanced `acc` this frame.
    touched: Vec<f32>,
    /// Auto Freeze: each bin's slow pitch drift (Diffusion), radians per frame.
    drift: Vec<f32>,
    /// Summed level of the Add placements on each bin this frame.
    add_m: Vec<f32>,
    /// The copy layer this frame: loudest level, opacity and advance per bin.
    lay_m: Vec<f32>,
    lay_a: Vec<f32>,
    lay_v: Vec<f32>,
    /// The layer peak each bin follows (phase locking).
    peak_of: Vec<u32>,
    /// One fragment's worth of room for the time blur.
    scratch: Vec<f32>,
    /// Octaves above `F_LOW` of each bin, for `bin_oct_hz` Hz per bin.
    bin_oct: Vec<f32>,
    bin_oct_hz: f32,
    /// Recent peak energy of the wet column before placements (held, decaying over
    /// a second): the feedback source never exceeds it, so cascades can't run away.
    peak: f32,
    now: f64,
    grab_t: f32,
    /// Bot position, in octaves above `F_LOW`.
    y: f32,
    rng: u32,
    was_on: bool,
    arms: [ArmTrace; MAX_ARMS],
    arm_count: u8,
    grabbed_at: f64,
    /// Grabs so far, for the arms' ids.
    grabs: u32,
    placed: [PlaceTrace; TRACE_PLACED],
    placed_count: u8,
}

impl Default for Spider {
    fn default() -> Self {
        Self {
            mode: SpiderMode::Copy,
            bins: 0,
            history: RowHistory::default(),
            mag: Vec::new(),
            adv: Vec::new(),
            alpha: Vec::new(),
            frags: [Frag::default(); SLOTS],
            places: [Place::default(); MAX_PLACE],
            n_places: 0,
            pending: [Pending::default(); MAX_ARMS],
            n_pending: 0,
            last_capture: f64::NEG_INFINITY,
            src: Vec::new(),
            pre_phase: Vec::new(),
            acc: Vec::new(),
            touched: Vec::new(),
            drift: Vec::new(),
            add_m: Vec::new(),
            lay_m: Vec::new(),
            lay_a: Vec::new(),
            lay_v: Vec::new(),
            peak_of: Vec::new(),
            scratch: Vec::new(),
            bin_oct: Vec::new(),
            bin_oct_hz: 0.0,
            peak: 0.0,
            now: 0.0,
            grab_t: 0.0,
            y: START_OCT,
            rng: SEED,
            was_on: false,
            arms: [ArmTrace::default(); MAX_ARMS],
            arm_count: 0,
            grabbed_at: 0.0,
            grabs: 0,
            placed: [PlaceTrace::default(); TRACE_PLACED],
            placed_count: 0,
        }
    }
}

const SEED: u32 = 0x05EE_DB07;
/// The bot starts at 1 kHz.
const START_OCT: f32 = 5.058_894; // log2(1000 / 30)

fn idx(slot: usize, c: usize, r: usize) -> usize {
    (slot * MAX_C + c) * MAX_R + r
}

fn oct_hz(oct: f32) -> f32 {
    F_LOW * oct.exp2()
}

/// Draw from `(a, b)` with `u` in 0..1 (the order of a and b doesn't matter).
pub fn draw(range: (f32, f32), u: f32) -> f32 {
    let (lo, hi) = if range.0 <= range.1 { range } else { (range.1, range.0) };
    lo + (hi - lo) * u
}

/// A whole number from `(a, b)`, each equally likely.
pub fn draw_int(range: (f32, f32), u: f32) -> usize {
    let (lo, hi) = if range.0 <= range.1 { range } else { (range.1, range.0) };
    let (lo, hi) = (lo.round().max(0.0), hi.round().max(0.0));
    (lo + ((hi - lo + 1.0) * u).floor().min(hi - lo)) as usize
}

impl Spider {
    /// A spider in `mode`; call [`reset`](Self::reset) before use.
    pub fn new(mode: SpiderMode) -> Self {
        Self { mode, ..Self::default() }
    }

    pub fn mode(&self) -> SpiderMode {
        self.mode
    }

    /// The past it keeps: the granular spider can reach back [`MAX_REACH_S`].
    fn history_seconds(&self) -> f32 {
        match self.mode {
            SpiderMode::Copy => HISTORY_SECONDS + MAX_REACH_S,
            SpiderMode::Freeze => HISTORY_SECONDS,
        }
    }

    /// This spider's settings.
    fn params(&self, u: &crate::Uniforms) -> SpiderParams {
        match self.mode {
            SpiderMode::Copy => u.spider,
            SpiderMode::Freeze => u.freezer,
        }
    }

    /// Allocate for `bins` and clear. May allocate; call off the audio thread.
    pub fn reset(&mut self, bins: usize) {
        self.bins = bins;
        self.history.reset(bins, self.history_seconds());
        resize_zeroed(&mut self.mag, PLANE);
        resize_zeroed(&mut self.adv, PLANE);
        resize_zeroed(&mut self.alpha, PLANE);
        resize_zeroed(&mut self.src, bins);
        resize_zeroed(&mut self.pre_phase, bins);
        resize_zeroed(&mut self.acc, bins);
        resize_zeroed(&mut self.touched, bins);
        resize_zeroed(&mut self.drift, bins);
        resize_zeroed(&mut self.add_m, bins);
        resize_zeroed(&mut self.lay_m, bins);
        resize_zeroed(&mut self.lay_a, bins);
        resize_zeroed(&mut self.lay_v, bins);
        self.peak_of.resize(bins, 0);
        resize_zeroed(&mut self.scratch, MAX_C * MAX_R);
        resize_zeroed(&mut self.bin_oct, bins);
        self.bin_oct_hz = 0.0;
        self.clear();
    }

    /// Forget every fragment and placement, without allocating.
    fn clear(&mut self) {
        self.history.reset(self.bins, self.history_seconds());
        self.frags = [Frag::default(); SLOTS];
        self.n_places = 0;
        self.n_pending = 0;
        self.last_capture = f64::NEG_INFINITY;
        self.peak = 0.0;
        self.now = 0.0;
        self.grab_t = 0.0;
        self.y = START_OCT;
        self.rng = SEED;
        self.arm_count = 0;
        self.placed_count = 0;
        self.acc.fill(0.0);
        self.touched.fill(0.0);
        self.drift.fill(0.0);
        self.add_m.fill(0.0);
        self.lay_m.fill(0.0);
        self.lay_a.fill(0.0);
    }

    /// The window mode changed: rescale stored levels (advances are per reference frame).
    pub fn reconfigure(&mut self, gain_ratio: f32) {
        self.history.reconfigure(gain_ratio);
        self.mag.iter_mut().for_each(|m| *m *= gain_ratio);
        self.peak *= gain_ratio * gain_ratio;
        // drift is per frame of the old hop: let it start again
        self.drift.fill(0.0);
    }

    /// What to draw. `on` is false while the spider is switched off.
    pub fn trace(&self) -> SpiderTrace {
        let age = (self.now - self.grabbed_at) as f32;
        let mut arms = self.arms;
        for a in arms.iter_mut() {
            a.age_s = age;
        }
        let mut held = [HeldTrace::default(); SLOTS];
        let mut held_count = 0;
        if self.mode == SpiderMode::Freeze && self.was_on {
            for pl in &self.places[..self.n_places] {
                let f = self.frags[pl.slot as usize];
                let age_s = (self.now - pl.start) as f32;
                if age_s < 0.0 || held_count >= SLOTS {
                    continue;
                }
                held[held_count] = HeldTrace { id: pl.id, hz_lo: oct_hz(f.core_lo), hz_hi: oct_hz(f.core_hi), age_s, gain: pl.gain * pl.fade };
                held_count += 1;
            }
        }
        SpiderTrace {
            on: self.was_on,
            bot_hz: oct_hz(self.y),
            arms,
            arm_count: self.arm_count,
            placed: self.placed,
            placed_count: self.placed_count,
            held,
            held_count: held_count as u8,
        }
    }

    fn rand01(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    fn rand_bipolar(&mut self) -> f32 {
        self.rand01() * 2.0 - 1.0
    }

    /// Apply the placements, record the grab source, move, and grab. `frame` is the wet column.
    pub fn process(&mut self, ctx: &FrameCtx, frame: &mut SpectralFrame) {
        let p = self.params(ctx.uniforms);
        self.placed_count = 0;
        if !p.on || p.level <= 0.0 || frame.bins() != self.bins {
            self.was_on = false;
            return;
        }
        if !self.was_on {
            self.clear();
            self.was_on = true;
        }
        let dt = ctx.frame_seconds();
        self.src.copy_from_slice(&frame.mag);
        self.pre_phase.copy_from_slice(&frame.phase);

        self.apply(ctx, &p, frame, dt);

        // the grab source: the wet image, plus `feedback` of what was placed
        let energy: f32 = self.src.iter().map(|m| m * m).sum();
        self.peak = energy.max(self.peak * (-dt).exp());
        // a freezer re-freezing its own layers would only stack them
        let fb = if self.mode == SpiderMode::Copy { p.feedback.clamp(0.0, 0.99) } else { 0.0 };
        if fb > 0.0 {
            for (s, &m) in self.src.iter_mut().zip(&frame.mag) {
                *s += fb * (m - *s);
            }
            // energy guard: what feeds back may move but not add energy
            let fed: f32 = self.src.iter().map(|m| m * m).sum();
            if fed > self.peak && fed > 0.0 {
                let g = (self.peak / fed).sqrt();
                self.src.iter_mut().for_each(|m| *m *= g);
            }
        }
        self.history.push(ctx, &self.src, &self.pre_phase);

        self.walk(ctx, &p, dt);
        self.grab_t += p.rate.max(0.0) * dt;
        if self.grab_t >= 1.0 {
            self.grab_t = (self.grab_t - 1.0).min(1.0);
            self.grab(&p);
        }
        if self.n_pending > 0 && self.now - self.last_capture >= CAPTURE_GAP {
            self.capture_next(ctx, &p);
        }
        self.now += dt as f64;
    }

    /// Write every placement that covers this frame into `frame`, and retire finished ones.
    fn apply(&mut self, ctx: &FrameCtx, p: &SpiderParams, frame: &mut SpectralFrame, dt: f32) {
        let bin_hz = ctx.sample_rate / ctx.fft_size as f32;
        if bin_hz != self.bin_oct_hz {
            self.bin_oct_hz = bin_hz;
            for (k, o) in self.bin_oct.iter_mut().enumerate() {
                *o = (k.max(1) as f32 * bin_hz / F_LOW).log2();
            }
        }
        let hop_ratio = ctx.frame_ratio();
        let level = p.level.clamp(0.0, 1.0);
        let freeze = self.mode == SpiderMode::Freeze;
        let diffuse = if freeze { Some(Diffuse::new(ctx.uniforms.diffusion, dt)).filter(|d| !d.is_off()) } else { None };
        let decay = -6.907_755 / p.decay.max(0.05);
        let retire = (-6.907_755 * dt / RETIRE_SECONDS).exp();
        let mut i = 0;
        while i < self.n_places {
            let pl = self.places[i];
            let f = self.frags[pl.slot as usize];
            let t = ((self.now - pl.start) / REF_FRAME_SECONDS as f64) as f32;
            let mut gain = 1.0;
            if freeze {
                let age = (self.now - pl.start) as f32;
                let fade = if pl.fade < 1.0 { pl.fade * retire } else { 1.0 };
                gain = (age / HOLD_FADE_IN).clamp(0.0, 1.0) * (decay * age.max(0.0)).exp();
                self.places[i].gain = gain;
                self.places[i].fade = fade;
                gain *= fade;
            }
            let done = if freeze { t > 0.0 && gain < SILENT } else { t > (f.cols - 1) as f32 };
            if done {
                // finished: release the fragment and drop the placement
                self.frags[pl.slot as usize].refs = f.refs.saturating_sub(1);
                self.n_places -= 1;
                self.places[i] = self.places[self.n_places];
                continue;
            }
            i += 1;
            if t < 0.0 {
                continue;
            }
            let t = t.min((f.cols - 1) as f32);
            let d0 = f.oct0 + pl.shift;
            let (lo_hz, hi_hz) = (oct_hz(d0), oct_hz(d0 + (f.rows - 1) as f32 / ROWS_PER_OCT));
            let ratio = pl.shift.exp2();
            let c0 = t.floor() as usize;
            let c1 = (c0 + 1).min(f.cols - 1);
            let tc = t - c0 as f32;
            // this moment of the fragment: one column, interpolated between its neighbours
            let (s, rows) = (pl.slot as usize, f.rows);
            let (mut cm, mut ca, mut cv) = ([0.0f32; LINE], [0.0f32; LINE], [0.0f32; LINE]);
            for (plane, out) in [(&self.mag, &mut cm), (&self.alpha, &mut ca), (&self.adv, &mut cv)] {
                let (a, b) = (&plane[idx(s, c0, 0)..idx(s, c0, rows)], &plane[idx(s, c1, 0)..idx(s, c1, rows)]);
                for ((o, &x), &y) in out[..rows].iter_mut().zip(a).zip(b) {
                    *o = x + (y - x) * tc;
                }
            }
            // steady partials are drawn as a sine's main lobe at their measured pitch, the
            // same width in bins at any shift, not stretched or squeezed with the rows: `lobe[r]` is that pitch
            // in (fractional) bins for a partial's peak row, and `owner[r]` the peak row
            // whose partial row `r` belongs to (its lobe's neighbouring rows), or -1
            let mut lobe = [-1.0f32; LINE];
            let mut owner = [-1i16; LINE];
            let mut skirt = [false; LINE];
            let to_bin = ratio / (TAU * REF_FRAME_SECONDS * bin_hz);
            let half_bin_adv = 0.5 * TAU * REF_FRAME_SECONDS * bin_hz;
            for r in 0..rows {
                let m = cm[r];
                let peak = m > 0.0 && (r == 0 || cm[r - 1] <= m) && (r + 1 >= rows || cm[r + 1] < m);
                let steady = (self.adv[idx(s, c0, r)] - self.adv[idx(s, c1, r)]).abs() < STEADY_ADV;
                let kappa = cv[r] * to_bin;
                if !(peak && kappa > 1.0) {
                    continue;
                }
                // the rows on the lobe's flanks: falling away and measuring about the same
                // pitch, as far as the source lobe reaches (1.5 bins either side)
                let row_bins = cv[r] / (TAU * REF_FRAME_SECONDS * bin_hz) * (ROW_RATIO - 1.0);
                let reach = ((1.5 / row_bins.max(1e-3)).ceil() as usize).clamp(LOBE_ROWS, rows);
                let mut flanks = 0;
                for dir in [-1i32, 1] {
                    let mut prev = r;
                    for step in 1..=reach as i32 {
                        let q = r as i32 + dir * step;
                        if q < 0 || q >= rows as i32 {
                            break;
                        }
                        let q = q as usize;
                        // a flank bin reads a pitch pulled toward the partial's (within about
                        // half a bin); an unrelated row reads about its own centre, a whole
                        // row spacing per step away
                        let spacing = cv[r] * (ROW_RATIO - 1.0) * step as f32;
                        let near = (0.7 * spacing).max(half_bin_adv);
                        if cm[q] > cm[prev] || (cv[q] - cv[r]).abs() > near || owner[q] >= 0 {
                            break;
                        }
                        owner[q] = r as i16;
                        prev = q;
                        flanks += 1;
                    }
                }
                // a steady pitch, or flanks that agree on it, mark a partial rather than noise
                if steady || flanks >= 2 {
                    lobe[r] = kappa;
                    owner[r] = r as i16;
                    // past the flanks, rows that keep falling and stay well below the peak are
                    // its leakage (their pitch reads pulled toward their own bins): the drawn
                    // lobe already carries that energy, so they aren't drawn again as plateaus,
                    // which a shift up would spread over more bins, off pitch
                    let skirt_reach = ((SKIRT_BINS / row_bins.max(1e-3)).ceil() as usize).clamp(LOBE_ROWS, rows);
                    for dir in [-1i32, 1] {
                        let mut prev = m;
                        for step in 1..=skirt_reach as i32 {
                            let q = r as i32 + dir * step;
                            if q < 0 || q >= rows as i32 {
                                break;
                            }
                            let q = q as usize;
                            if owner[q] >= 0 {
                                prev = cm[q];
                                continue;
                            }
                            if cm[q] > prev || cm[q] > SKIRT_LEVEL * m {
                                break;
                            }
                            skirt[q] = true;
                            prev = cm[q];
                        }
                    }
                } else {
                    for o in owner[..rows].iter_mut() {
                        if *o == r as i16 {
                            *o = -1;
                        }
                    }
                }
            }
            let k_lo = (lo_hz / bin_hz).ceil().max(1.0) as usize;
            let k_hi = ((hi_hz / bin_hz).floor() as usize).min(self.bins - 1);
            for k in k_lo..=k_hi {
                let row = (self.bin_oct[k] - d0) * ROWS_PER_OCT;
                if row < 0.0 || row > (rows - 1) as f32 {
                    continue;
                }
                let r0 = row.floor() as usize;
                let r1 = (r0 + 1).min(rows - 1);
                let tr = row - r0 as f32;
                let lerp = |v: &[f32; LINE]| v[r0] + (v[r1] - v[r0]) * tr;
                let (mut m, a) = (lerp(&cm), lerp(&ca));
                let mut adv = lerp(&cv);
                // a partial's own leakage, drawn by its lobe
                let free = |r: usize| if owner[r] >= 0 || skirt[r] { 0.0 } else { cm[r] };
                if skirt[r0] || skirt[r1] {
                    m = free(r0) + (free(r1) - free(r0)) * tr;
                }
                if owner[r0] >= 0 || owner[r1] >= 0 {
                    // the partials' lobes, over whatever unowned row is next to them
                    let floor = free(r0) + (free(r1) - free(r0)) * tr;
                    let (mut l, mut l_adv) = (0.0f32, adv);
                    for o in [owner[r0], owner[r1]] {
                        if o >= 0 {
                            let pr = o as usize;
                            let v = cm[pr] * main_lobe(k as f32 - lobe[pr]);
                            if v > l {
                                (l, l_adv) = (v, cv[pr]);
                            }
                        }
                    }
                    m = l.max(floor);
                    if l >= floor {
                        adv = l_adv;
                    }
                }
                let m = m * level * gain;
                if a <= 0.0 && m <= 0.0 {
                    continue;
                }
                let adv = adv * ratio * hop_ratio;
                // the copy layer: the loudest placement on a bin sets its pitch
                if self.touched[k] == 0.0 || m > self.lay_m[k] {
                    self.lay_v[k] = adv;
                }
                self.touched[k] = 1.0;
                self.lay_m[k] = self.lay_m[k].max(m);
                let a = if freeze { a * gain } else { a };
                self.lay_a[k] = self.lay_a[k].max(a);
                if p.blend == SpiderBlend::Add {
                    self.add_m[k] += m;
                }
            }
        }
        self.render_layer(ctx, p, frame, diffuse, dt);
    }

    /// Give the copy layer its phases and blend it into `frame`. Like the Time Blur tail,
    /// the layer is phase-locked: each spectral peak advances at its own frequency and the
    /// bins of its main lobe keep the phase pattern a real sine has, so a copied partial
    /// comes out as one clean sine at the level it is drawn, instead of several bins
    /// drifting apart and cancelling in the overlap-add.
    fn render_layer(&mut self, ctx: &FrameCtx, p: &SpiderParams, frame: &mut SpectralFrame, diffuse: Option<Diffuse>, dt: f32) {
        // the layer's own peaks, so a quiet copy over a loud frame still locks to itself
        lock_regions(&self.lay_m, &mut self.peak_of);
        // across a sine's main lobe the phase steps by TAU·centre/N per bin
        let step = TAU * ctx.window_centre as f32 / ctx.fft_size as f32;
        let advance = |s: &mut Self, k: usize| {
            let mut adv = s.lay_v[k];
            if let Some(d) = diffuse {
                if d.drifts() {
                    // the drift is in cents, so it scales with this partial's frequency
                    let r = s.rand_bipolar();
                    adv += d.drift(&mut s.drift[k], adv / (TAU * dt), r);
                }
            }
            s.acc[k] = wrap_phase(s.acc[k] + adv);
        };
        for k in 0..self.bins {
            if self.touched[k] != 0.0 && self.peak_of[k] as usize == k {
                advance(self, k);
            }
        }
        for k in 0..self.bins {
            if self.touched[k] == 0.0 {
                continue;
            }
            let pk = self.peak_of[k] as usize;
            if pk != k {
                if k.abs_diff(pk) <= LOCK_RADIUS && self.touched[pk] != 0.0 {
                    self.acc[k] = wrap_phase(self.acc[pk] - step * (k as f32 - pk as f32));
                } else {
                    advance(self, k);
                }
            }
            let mut ph = self.acc[k];
            if let Some(d) = diffuse {
                if d.washes() {
                    ph = wrap_phase(ph + d.wash(self.rand_bipolar()));
                }
            }
            let (m, a) = (self.lay_m[k], self.lay_a[k]);
            match p.blend {
                SpiderBlend::Replace => {
                    // a fading held layer hands its band back as it goes
                    frame.mag[k] = frame.mag[k] * (1.0 - a.min(1.0)) + m;
                    if a >= 0.5 {
                        frame.phase[k] = ph;
                    }
                }
                SpiderBlend::Max => {
                    if m > frame.mag[k] {
                        frame.mag[k] = m;
                        frame.phase[k] = ph;
                    }
                }
                SpiderBlend::Add => {
                    let m = self.add_m[k];
                    let ((s0, c0), (s1, c1)) = (frame.phase[k].sin_cos(), ph.sin_cos());
                    let (re, im) = (frame.mag[k] * c0 + m * c1, frame.mag[k] * s0 + m * s1);
                    frame.mag[k] = (re * re + im * im).sqrt();
                    frame.phase[k] = im.atan2(re);
                }
            }
        }
        // untouched bins follow the frame, so a fragment that lands later starts in phase
        for k in 0..self.bins {
            if self.touched[k] == 0.0 {
                self.acc[k] = frame.phase[k];
            }
            self.touched[k] = 0.0;
            self.lay_m[k] = 0.0;
            self.lay_a[k] = 0.0;
            self.add_m[k] = 0.0;
        }
    }

    /// Glide toward the loudness centroid within an octave, with some restlessness.
    fn walk(&mut self, ctx: &FrameCtx, p: &SpiderParams, dt: f32) {
        let roam = p.roam.clamp(0.0, 1.0);
        if roam <= 0.0 {
            return;
        }
        let bin_hz = ctx.sample_rate / ctx.fft_size as f32;
        let span = (ctx.sample_rate * 0.5 / F_LOW).log2();
        let k_lo = ((oct_hz(self.y - 1.0) / bin_hz).ceil().max(1.0)) as usize;
        let k_hi = ((oct_hz(self.y + 1.0) / bin_hz).floor() as usize).min(self.bins - 1);
        let (mut sw, mut so) = (0.0f32, 0.0f32);
        for k in k_lo..=k_hi {
            let w = self.src[k] * self.src[k];
            sw += w;
            so += w * (k as f32 * bin_hz / F_LOW).log2();
        }
        if sw > 1e-12 {
            let tau = 3.0 * (1.0 - roam) + 0.12;
            self.y += (so / sw - self.y) * (1.0 - (-dt / tau).exp());
        }
        self.y += (self.rand01() - 0.5) * roam * 1.5 * dt.sqrt();
        self.y = self.y.clamp(0.5, span - 0.3);
    }

    /// Draw this grab's arms; they are captured one per frame by [`capture_next`](Self::capture_next).
    fn grab(&mut self, p: &SpiderParams) {
        let n = draw_int(p.arms, self.rand01()).clamp(1, MAX_ARMS);
        self.arm_count = n as u8;
        self.grabbed_at = self.now;
        self.grabs = self.grabs.wrapping_add(1);
        self.n_pending = 0;
        for a in 0..n {
            let spread = if n > 1 { (a as f32 / (n - 1) as f32) * 2.0 - 1.0 + (self.rand01() - 0.5) * 0.3 } else { 0.0 };
            let yc = self.y + spread;
            let w = (draw(p.width_ms, self.rand01()) / 1000.0).clamp(0.01, MAX_WIDTH_S);
            let h = draw(p.height_st, self.rand01()).clamp(1.0, MAX_HEIGHT_ST);
            let reps = draw_int(p.repeats, self.rand01()).clamp(1, 8) as u8;
            let dist = (draw(p.dist_ms, self.rand01()) / 1000.0).clamp(0.02, 2.0) as f64;
            let off = draw(p.offset_st, self.rand01()).clamp(-24.0, 24.0);
            let reach = if self.mode == SpiderMode::Copy { (draw(p.reach_ms, self.rand01()) / 1000.0).clamp(0.0, MAX_REACH_S) } else { 0.0 };
            let half = h / 24.0;
            let id = self.grabs.wrapping_mul(MAX_ARMS as u32) + a as u32;
            self.arms[a] = ArmTrace { active: true, captured: false, id, hz_lo: oct_hz(yc - half), hz_hi: oct_hz(yc + half), age_s: 0.0, width_s: w, reach_s: reach };
            self.pending[a] = Pending { arm: a as u8, id, yc, w, h, reps, dist, off, at: self.now, reach };
            self.n_pending += 1;
        }
    }

    /// Capture the oldest pending arm and queue its placements.
    fn capture_next(&mut self, ctx: &FrameCtx, p: &SpiderParams) {
        let pa = self.pending[0];
        let free = self.frags.iter().position(|f| f.refs == 0);
        let freeze = self.mode == SpiderMode::Freeze;
        if freeze && free.is_none() && (self.now - pa.at) < (HISTORY_SECONDS - MAX_WIDTH_S) as f64 {
            // full: retire the quietest layer (unless one is already going) and try again next frame
            if self.places[..self.n_places].iter().all(|pl| pl.fade >= 1.0) {
                let quietest = (0..self.n_places).min_by(|&a, &b| self.places[a].gain.total_cmp(&self.places[b].gain));
                if let Some(q) = quietest {
                    self.places[q].fade = 0.999;
                }
            }
            return;
        }
        self.pending.copy_within(1..self.n_pending, 0);
        self.n_pending -= 1;
        self.last_capture = self.now;
        let (Some(slot), true) = (free, self.n_places < MAX_PLACE) else {
            // no room: the arm is shown as lost where it aimed
            let a = &mut self.arms[pa.arm as usize];
            if a.id == pa.id {
                a.active = false;
                a.captured = true;
            }
            return;
        };
        let late = ((self.now - pa.at) as f32 + pa.reach).max(0.0) / REF_FRAME_SECONDS;
        let key = ctx.uniforms.scale;
        let (cc, mc) = self.capture(p, key, slot, pa.yc, pa.w, pa.h, late);
        // the display: the arm's rectangle becomes exactly what was taken (unless a newer grab replaced it)
        let f = self.frags[slot];
        let a = &mut self.arms[pa.arm as usize];
        if a.id == pa.id {
            *a = ArmTrace { active: true, captured: true, id: pa.id, hz_lo: oct_hz(f.core_lo), hz_hi: oct_hz(f.core_hi), age_s: 0.0, width_s: f.span as f32 * REF_FRAME_SECONDS, reach_s: pa.reach };
        }
        if freeze {
            // held where it was found, from now on
            self.places[self.n_places] = Place { slot: slot as u8, start: self.now, shift: 0.0, gain: 0.0, fade: 1.0, id: pa.id };
            self.n_places += 1;
            self.frags[slot].refs = 1;
            return;
        }
        let first = pa.at - (cc - 1 + mc) as f64 * REF_FRAME_SECONDS as f64;
        for i in 1..=pa.reps as usize {
            if self.n_places >= MAX_PLACE {
                break;
            }
            let st = pa.off * i as f32;
            let st = if p.snap { key.snap_interval(st) } else { st };
            let start = first + i as f64 * pa.dist;
            self.places[self.n_places] = Place { slot: slot as u8, start, shift: st / 12.0, gain: 1.0, fade: 1.0, id: pa.id };
            self.n_places += 1;
            self.frags[slot].refs += 1;
            // the display: where this copy will land, announced now so it can be drawn ahead
            if (self.placed_count as usize) < TRACE_PLACED {
                let shift = st / 12.0;
                self.placed[self.placed_count as usize] = PlaceTrace {
                    hz_lo: oct_hz(f.core_lo + shift),
                    hz_hi: oct_hz(f.core_hi + shift),
                    width_s: f.cc as f32 * REF_FRAME_SECONDS,
                    lead_s: (start + (mc as f32 * REF_FRAME_SECONDS) as f64 - self.now) as f32,
                    id: pa.id,
                    rep: i as u8,
                    shift_st: st,
                };
                self.placed_count += 1;
            }
        }
    }

    /// Copy `w` seconds of `h` semitones around `yc`, ending `late` reference columns
    /// ago, into `slot`, tune and blur it, and return its core and margin column counts.
    /// In freeze mode the fragment is one column: the band's power mean over `w`.
    #[allow(clippy::too_many_arguments)]
    fn capture(&mut self, p: &SpiderParams, key: Key, slot: usize, yc: f32, w: f32, h: f32, late: f32) -> (usize, usize) {
        let freeze = self.mode == SpiderMode::Freeze;
        let span = ((w / REF_FRAME_SECONDS).round() as usize).clamp(1, MAX_C - 2 * MAX_MARGIN);
        let cc = if freeze { 1 } else { span };
        let rc = ((h * ROWS_PER_ST).round() as usize).clamp(1, MAX_R - 2 * MAX_MARGIN);
        let bt = if freeze { 0.0 } else { p.blur_time.clamp(0.0, 1.0) };
        let bf = p.blur_freq.clamp(0.0, 1.0);
        let mc = (bt * MAX_MARGIN as f32).round() as usize;
        let mr = (bf * MAX_MARGIN as f32).round() as usize;
        let (cols, rows) = (cc + 2 * mc, rc + 2 * mr);
        // on the history's row grid
        let g0 = ((yc - (rc - 1) as f32 / 2.0 / ROWS_PER_OCT) * ROWS_PER_OCT).round() as isize;
        let oct_c0 = g0 as f32 / ROWS_PER_OCT;
        let half_row = 0.5 / ROWS_PER_OCT;
        self.frags[slot] = Frag {
            oct0: oct_c0 - mr as f32 / ROWS_PER_OCT,
            rows,
            cols,
            refs: 0,
            core_lo: oct_c0 - half_row,
            core_hi: oct_c0 + (rc - 1) as f32 / ROWS_PER_OCT + half_row,
            cc: cc as u16,
            span: span as u16,
        };
        for c in 0..cols {
            for r in 0..rows {
                let i = idx(slot, c, r);
                self.mag[i] = 0.0;
                self.adv[i] = 0.0;
                self.alpha[i] = 0.0;
            }
        }
        let since = self.history.since() / REF_FRAME_SECONDS + late;
        for r in 0..rc {
            let g = g0 + r as isize;
            if g < 0 || g as usize >= row_history::MAX_ROWS {
                for j in 0..cc {
                    self.alpha[idx(slot, j + mc, r + mr)] = 1.0;
                }
                continue;
            }
            // freeze: power sum and the loudest column's advance
            let (mut pow, mut loud, mut loud_a) = (0.0f32, -1.0f32, 0.0f32);
            for j in 0..span {
                let back = (span - 1 - j) as f32 + since;
                let (m, a) = self.history.read(g as usize, back);
                if freeze {
                    pow += m * m;
                    if m > loud {
                        loud = m;
                        loud_a = a;
                    }
                    continue;
                }
                let i = idx(slot, j + mc, r + mr);
                self.mag[i] = m;
                self.adv[i] = a;
                self.alpha[i] = 1.0;
            }
            if freeze {
                let i = idx(slot, 0, r + mr);
                self.mag[i] = (pow / span as f32).sqrt();
                self.adv[i] = loud_a;
                self.alpha[i] = 1.0;
            }
        }
        let amount = p.tune.clamp(0.0, 1.0);
        if amount > 0.0 {
            for c in mc..mc + cc {
                self.tune_column(slot, c, mr, rc, oct_c0, key, amount);
            }
        }
        // margins take the advance of the nearest core cell, so blurred edges keep their pitch
        for c in 0..cols {
            let cj = c.clamp(mc, mc + cc - 1);
            for r in 0..rows {
                let rj = r.clamp(mr, mr + rc - 1);
                if (c, r) != (cj, rj) {
                    self.adv[idx(slot, c, r)] = self.adv[idx(slot, cj, rj)];
                }
            }
        }
        // blur the levels along frequency (rows are contiguous), then along time
        let (rf, rt) = (if mr > 0 { box_radius(bf) } else { 0 }, if mc > 0 { box_radius(bt) } else { 0 });
        let mut tmp = [0.0f32; LINE];
        if rf > 0 {
            for c in 0..cols {
                let o = idx(slot, c, 0);
                box3(&mut self.mag[o..o + rows], rf, &mut tmp);
            }
        }
        if rt > 0 {
            let o = idx(slot, 0, 0);
            box3_columns(&mut self.mag[o..o + MAX_C * MAX_R], &mut self.scratch, cols, rows, rt);
        }
        // coverage is the blurred core rectangle, which is separable
        let (mut pc, mut pr) = ([0.0f32; LINE], [0.0f32; LINE]);
        pc[mc..mc + cc].fill(1.0);
        pr[mr..mr + rc].fill(1.0);
        if rt > 0 {
            box3(&mut pc[..cols], rt, &mut tmp);
        }
        if rf > 0 {
            box3(&mut pr[..rows], rf, &mut tmp);
        }
        for (c, &wc) in pc[..cols].iter().enumerate() {
            let o = idx(slot, c, 0);
            for (a, &wr) in self.alpha[o..o + rows].iter_mut().zip(&pr[..rows]) {
                *a = wc * wr;
            }
        }
        (cc, mc)
    }


    /// Move the core rows `mr..mr + rc` of column `c` toward the nearest notes of `key`
    /// by `amount`, scaling each row's advance by its frequency ratio so its partials
    /// really land on the notes. Rows that meet keep the louder content.
    #[allow(clippy::too_many_arguments)]
    fn tune_column(&mut self, slot: usize, c: usize, mr: usize, rc: usize, oct_c0: f32, key: Key, amount: f32) {
        let to_hz = 1.0 / (TAU * REF_FRAME_SECONDS);
        let (mut tm, mut ta) = ([0.0f32; LINE], [0.0f32; LINE]);
        for r in 0..rc {
            let i = idx(slot, c, r + mr);
            let (m, a) = (self.mag[i], self.adv[i]);
            let row_hz = oct_hz(oct_c0 + r as f32 / ROWS_PER_OCT);
            if m <= 0.0 {
                continue;
            }
            // the partial's true frequency, from its advance; the row's own if that is far off
            let measured = a * to_hz;
            let hz = if (row_hz * NEAR_LO..row_hz * NEAR_HI).contains(&measured) { measured } else { row_hz };
            let midi = scale::hz_to_midi(hz);
            let st = (key.nearest_note(midi) - midi) * amount;
            let dst = (r as f32 + st * ROWS_PER_ST).round().clamp(0.0, (rc - 1) as f32) as usize;
            if m > tm[dst] {
                tm[dst] = m;
                ta[dst] = a * (st / 12.0).exp2();
            }
        }
        for r in 0..rc {
            let i = idx(slot, c, r + mr);
            self.mag[i] = tm[r];
            // emptied rows keep their own pitch, so bins between them interpolate sensibly
            self.adv[i] = if tm[r] > 0.0 { ta[r] } else { TAU * REF_FRAME_SECONDS * oct_hz(oct_c0 + r as f32 / ROWS_PER_OCT) };
        }
    }
}

/// Three box passes of radius `r` over `v` (close to a Gaussian), with zeros outside.
fn box3(v: &mut [f32], r: usize, tmp: &mut [f32; LINE]) {
    let n = v.len();
    let norm = 1.0 / (2 * r + 1) as f32;
    for _ in 0..3 {
        tmp[..n].copy_from_slice(v);
        // running sum over [i - r, i + r]
        let mut sum: f32 = tmp[..r.min(n)].iter().sum();
        for i in 0..n {
            if i + r < n {
                sum += tmp[i + r];
            }
            v[i] = sum * norm;
            if i >= r {
                sum -= tmp[i - r];
            }
        }
    }
}

/// [`box3`] along time: over the `cols` columns (each `MAX_R` apart) of one fragment,
/// all `rows` at once.
fn box3_columns(plane: &mut [f32], scratch: &mut [f32], cols: usize, rows: usize, r: usize) {
    let norm = 1.0 / (2 * r + 1) as f32;
    let col = |c: usize| c * MAX_R..c * MAX_R + rows;
    for _ in 0..3 {
        scratch[..cols * MAX_R].copy_from_slice(&plane[..cols * MAX_R]);
        let mut sum = [0.0f32; LINE];
        for c in 0..r.min(cols) {
            sum[..rows].iter_mut().zip(&scratch[col(c)]).for_each(|(s, &x)| *s += x);
        }
        for c in 0..cols {
            if c + r < cols {
                sum[..rows].iter_mut().zip(&scratch[col(c + r)]).for_each(|(s, &x)| *s += x);
            }
            plane[col(c)].iter_mut().zip(&sum[..rows]).for_each(|(o, &s)| *o = s * norm);
            if c >= r {
                sum[..rows].iter_mut().zip(&scratch[col(c - r)]).for_each(|(s, &x)| *s -= x);
            }
        }
    }
}

/// Fragment lines are at most this long.
const LINE: usize = if MAX_C > MAX_R { MAX_C } else { MAX_R };

/// Box radius for blur amount `b` (0..1): three passes approximate a Gaussian of σ = 3b cells.
fn box_radius(b: f32) -> usize {
    let sigma = 3.0 * b;
    let width = (4.0 * sigma * sigma + 1.0).sqrt();
    ((width - 1.0) / 2.0).round() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_stay_in_range_and_fixed_ranges_never_vary() {
        let mut s = Spider::default();
        for _ in 0..1000 {
            let u = s.rand01();
            let v = draw((40.0, 400.0), u);
            assert!((40.0..=400.0).contains(&v));
            assert!((1..=4).contains(&draw_int((1.0, 4.0), u)));
            assert_eq!(draw((60.0, 60.0), u), 60.0);
            assert_eq!(draw_int((3.0, 3.0), u), 3);
            assert!((40.0..=400.0).contains(&draw((400.0, 40.0), u)), "min > max is swapped");
        }
        let hits: std::collections::BTreeSet<usize> = (0..1000).map(|_| draw_int((1.0, 4.0), s.rand01())).collect();
        assert_eq!(hits.into_iter().collect::<Vec<_>>(), vec![1, 2, 3, 4], "every whole number in the range is drawn");
    }
}
