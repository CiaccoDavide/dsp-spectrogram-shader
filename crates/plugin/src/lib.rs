//! Spectromorph: motion-blur (and glow, sharpen, pixelate, warp…) the spectrogram
//! of whatever you play through it.
//!
//! The dry signal goes straight to the output with zero latency. The wet signal
//! goes through STFT -> spectral kernels -> ISTFT and is delayed by the Pre-delay
//! knob (down to about 1.3 ms, using low-delay windows). The plugin therefore
//! reports zero latency.
//!
//! The crate is also a library: [`engine`], [`specs`] and [`ui`] are reused by
//! the `spectromorph_live` host.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use spectral_core::{BlendMode, ChainOrder, Uniforms};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

mod editor;
pub mod demo;
pub mod engine;
pub mod presets;
pub mod showcase;
pub mod specs;
pub mod ui;

pub use engine::{Column, Engine, InputMode, Settings, SlotCommand, Tail, Triggers, ROWS};
use specs::{Scale, Spec, P, SPECS};

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum FftSize {
    #[name = "512"]
    S512,
    #[name = "1024"]
    S1024,
    #[name = "2048"]
    S2048,
    #[name = "4096"]
    S4096,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum InputParam {
    #[name = "Stereo"]
    Stereo,
    #[name = "Mono (left)"]
    MonoLeft,
    #[name = "Mono (right)"]
    MonoRight,
    #[name = "Mono (sum)"]
    MonoSum,
}

/// UI state saved with the host project, next to the parameters.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UiPersist {
    /// Name of the selected preset.
    pub preset: Option<String>,
    pub palette: String,
    /// The experimental "Loop FX" zone is shown.
    #[serde(default)]
    pub loop_fx: bool,
    /// Opacity of the spiders' drawing on the spectrogram.
    #[serde(default = "full")]
    pub overlay: f32,
    /// The spiders' boxes are tagged.
    #[serde(default)]
    pub tags: bool,
}

fn full() -> f32 {
    1.0
}

impl Default for UiPersist {
    fn default() -> Self {
        Self { preset: None, palette: String::new(), loop_fx: false, overlay: 1.0, tags: false }
    }
}

/// The persisted UI state, plus a counter bumped whenever the host restores it,
/// so an open editor knows to pick it up.
pub struct PersistCell {
    pub state: Mutex<UiPersist>,
    pub restored: std::sync::atomic::AtomicU32,
    /// The image-effect order, packed ([`ChainOrder::pack`]), so the audio thread reads it lock-free.
    pub chain: AtomicU64,
}

impl Default for PersistCell {
    fn default() -> Self {
        Self { state: Mutex::default(), restored: Default::default(), chain: AtomicU64::new(ChainOrder::default().pack()) }
    }
}

impl PersistCell {
    pub fn chain(&self) -> ChainOrder {
        ChainOrder::unpack(self.chain.load(Ordering::Relaxed))
    }

    pub fn set_chain(&self, c: ChainOrder) {
        self.chain.store(c.pack(), Ordering::Relaxed);
    }
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum Blend {
    #[name = "Max (persistence)"]
    Max,
    #[name = "Sum (energy)"]
    Sum,
}

/// Editor window size (logical pixels).
pub const EDITOR_SIZE: (u32, u32) = (1200, 760);

pub struct BlurParams {
    pub editor_state: Arc<EguiState>,
    /// One per entry in [`SPECS`], in the same order.
    pub floats: Vec<FloatParam>,
    pub blend: EnumParam<Blend>,
    pub fft_size: EnumParam<FftSize>,
    pub input: EnumParam<InputParam>,
    pub bypass: BoolParam,
    /// Automatable freeze: switching on takes a snapshot.
    pub snapshot: BoolParam,
    /// Automatable freeze: switching on releases every snapshot.
    pub clear: BoolParam,
    pub persist: Arc<PersistCell>,
}

fn float_param(s: &Spec) -> FloatParam {
    let range = match s.scale {
        Scale::Log => FloatRange::Skewed { min: s.min, max: s.max, factor: FloatRange::skew_factor(-2.0) },
        Scale::Linear | Scale::Int | Scale::Choice(_) => FloatRange::Linear { min: s.min, max: s.max },
    };
    let p = FloatParam::new(s.name, s.default, range);
    if let Scale::Choice(names) = s.scale {
        p.with_step_size(1.0)
            .with_value_to_string(Arc::new(move |v| specs::choice_name(names, v).to_string()))
            .with_string_to_value(Arc::new(move |t| {
                names.iter().position(|n| n.eq_ignore_ascii_case(t.trim())).map(|i| i as f32).or_else(|| t.trim().parse().ok())
            }))
    } else if s.percent {
        p.with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage())
    } else if s.scale == Scale::Int {
        p.with_step_size(1.0).with_unit(s.unit).with_value_to_string(formatters::v2s_f32_rounded(0))
    } else {
        p.with_unit(s.unit).with_value_to_string(formatters::v2s_f32_rounded(2))
    }
}

impl Default for BlurParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(EDITOR_SIZE.0, EDITOR_SIZE.1),
            floats: SPECS.iter().map(float_param).collect(),
            blend: EnumParam::new("Blend", Blend::Max),
            fft_size: EnumParam::new("FFT size", FftSize::S1024),
            input: EnumParam::new("Input", InputParam::Stereo),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            snapshot: BoolParam::new("Snapshot", false),
            clear: BoolParam::new("Clear snapshots", false),
            persist: Arc::new(PersistCell::default()),
        }
    }
}

impl BlurParams {
    pub fn get(&self, p: P) -> &FloatParam {
        &self.floats[specs::index(p)]
    }

    pub fn settings(&self) -> Settings {
        let blend = match self.blend.value() {
            Blend::Max => BlendMode::Max,
            Blend::Sum => BlendMode::Sum,
        };
        Settings {
            uniforms: Uniforms { chain: self.persist.chain(), ..specs::uniforms(|p| self.get(p).value(), blend) },
            fft_index: self.fft_size.value() as usize,
            mix: self.get(P::Mix).value(),
            gain_db: self.get(P::Gain).value(),
            predelay_ms: self.get(P::PreDelay).value(),
            input_mode: InputMode::from_index(self.input.value() as usize),
            bypass: self.bypass.value(),
        }
    }
}

// SAFETY: every ParamPtr points into `self`, which the host keeps alive inside an `Arc`
// for as long as the plugin lives, and none of the fields is ever moved or replaced.
unsafe impl Params for BlurParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        let mut map: Vec<(String, ParamPtr, String)> = SPECS
            .iter()
            .zip(&self.floats)
            .map(|(s, p)| (s.id.to_string(), p.as_ptr(), s.group.title().to_string()))
            .collect();
        map.push(("blend".into(), self.blend.as_ptr(), specs::Group::Blur.title().into()));
        map.push(("fft".into(), self.fft_size.as_ptr(), specs::Group::Output.title().into()));
        map.push(("input".into(), self.input.as_ptr(), specs::Group::Output.title().into()));
        map.push(("bypass".into(), self.bypass.as_ptr(), String::new()));
        map.push(("snapshot".into(), self.snapshot.as_ptr(), specs::Group::Freeze.title().into()));
        map.push(("clear".into(), self.clear.as_ptr(), specs::Group::Freeze.title().into()));
        map
    }

    fn serialize_fields(&self) -> std::collections::BTreeMap<String, String> {
        let mut m = std::collections::BTreeMap::new();
        if let Ok(s) = self.persist.state.lock() {
            if let Ok(json) = serde_json::to_string(&*s) {
                m.insert("ui".to_string(), json);
            }
        }
        if let Ok(json) = serde_json::to_string(&presets::ChainJson::from_order(&self.persist.chain())) {
            m.insert("chain".to_string(), json);
        }
        m
    }

    fn deserialize_fields(&self, serialized: &std::collections::BTreeMap<String, String>) {
        let chain = serialized.get("chain").and_then(|j| serde_json::from_str::<presets::ChainJson>(j).ok());
        self.persist.set_chain(chain.map(|c| c.to_order()).unwrap_or_default());
        let Some(ui) = serialized.get("ui").and_then(|j| serde_json::from_str::<UiPersist>(j).ok()) else { return };
        if let Ok(mut s) = self.persist.state.lock() {
            *s = ui;
        }
        self.persist.restored.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub struct Spectromorph {
    params: Arc<BlurParams>,
    engine: Option<Engine>,
    triggers: Arc<Triggers>,
    columns_tx: Option<rtrb::Producer<Column>>,
    columns_rx: Arc<Mutex<Option<rtrb::Consumer<Column>>>>,
    /// Last values of the Snapshot / Clear parameters, to find rising edges.
    snapshot_was: bool,
    clear_was: bool,
}

impl Default for Spectromorph {
    fn default() -> Self {
        let (tx, rx) = rtrb::RingBuffer::new(1024);
        Self {
            params: Arc::new(BlurParams::default()),
            engine: None,
            triggers: Arc::new(Triggers::default()),
            columns_tx: Some(tx),
            columns_rx: Arc::new(Mutex::new(Some(rx))),
            snapshot_was: false,
            clear_was: false,
        }
    }
}

impl Plugin for Spectromorph {
    const NAME: &'static str = "Spectromorph";
    const VENDOR: &'static str = "CiaccoDavide";
    const URL: &'static str = "https://github.com/CiaccoDavide/dsp-spectrogram-shader";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    /// Note-on takes a snapshot; note 0 (C-2) clears them all.
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.columns_rx.clone(), self.triggers.clone())
    }

    fn initialize(
        &mut self,
        layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        let out_ch = layout.main_output_channels.map_or(0, |c| c.get()) as usize;
        // the producer moves into the first engine. A re-initialized engine gets a fresh
        // ring, and the editor keeps reading from the one it already has.
        let tx = self.columns_tx.take().or_else(|| {
            let (tx, rx) = rtrb::RingBuffer::new(1024);
            if let Ok(mut slot) = self.columns_rx.lock() {
                *slot = Some(rx);
            }
            Some(tx)
        });
        self.engine = Some(Engine::new(
            out_ch,
            buffer_config.sample_rate,
            buffer_config.max_buffer_size as usize,
            tx,
            self.triggers.clone(),
        ));
        true
    }

    fn reset(&mut self) {
        if let Some(e) = &mut self.engine {
            e.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        while let Some(event) = context.next_event() {
            if let NoteEvent::NoteOn { note, .. } = event {
                if note == 0 {
                    self.triggers.clear();
                } else {
                    self.triggers.snapshot();
                }
            }
        }
        if rising(&mut self.snapshot_was, self.params.snapshot.value()) {
            self.triggers.snapshot();
        }
        if rising(&mut self.clear_was, self.params.clear.value()) {
            self.triggers.clear();
        }

        let Some(engine) = &mut self.engine else { return ProcessStatus::Normal };
        let settings = self.params.settings();
        let channels = buffer.as_slice();
        engine.process(channels, &settings, self.params.editor_state.is_open());
        match engine.tail(&settings) {
            engine::Tail::Forever => ProcessStatus::KeepAlive,
            engine::Tail::Samples(n) => ProcessStatus::Tail(n),
        }
    }
}

/// True when `now` switches on (false → true). Remembers `now` in `was`.
fn rising(was: &mut bool, now: bool) -> bool {
    let edge = now && !*was;
    *was = now;
    edge
}

impl ClapPlugin for Spectromorph {
    const CLAP_ID: &'static str = "com.ciaccodavide.spectromorph";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Spectrogram motion-blur: a spectral reverb and image-FX processor");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Reverb,
        ClapFeature::Stereo,
        ClapFeature::Mono,
    ];
}

impl Vst3Plugin for Spectromorph {
    const VST3_CLASS_ID: [u8; 16] = *b"SpectromorphCDav";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}

nih_export_clap!(Spectromorph);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automation_fires_once_per_switch_on() {
        let mut was = false;
        let fired: Vec<bool> = [false, true, true, true, false, true].iter().map(|&v| rising(&mut was, v)).collect();
        assert_eq!(fired, [false, true, false, false, false, true]);
    }

    #[test]
    fn ui_state_survives_a_project_save_and_load() {
        let a = BlurParams::default();
        *a.persist.state.lock().unwrap() = UiPersist { preset: Some("Cathedral".into()), palette: "Aurora".into(), loop_fx: true, overlay: 0.4, tags: true };
        let mut chain = ChainOrder::default();
        chain.move_to(spectral_core::order::GLOW, 1);
        chain.set_in_loop(spectral_core::order::PIXELATE, true);
        a.persist.set_chain(chain);
        let saved = a.serialize_fields();
        let b = BlurParams::default();
        b.deserialize_fields(&saved);
        assert_eq!(*b.persist.state.lock().unwrap(), *a.persist.state.lock().unwrap());
        assert_eq!(b.persist.restored.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(b.persist.chain(), chain);
        assert_eq!(b.settings().uniforms.chain, chain, "the engine sees the restored order");
    }

    #[test]
    fn param_ids_are_unique() {
        let p = BlurParams::default();
        let mut ids: Vec<String> = p.param_map().into_iter().map(|(id, _, _)| id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}
nih_export_vst3!(Spectromorph);
