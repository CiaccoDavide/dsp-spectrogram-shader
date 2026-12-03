//! Plugin editor: the shared Spectromorph UI, with parameters read and written through nih-plug.

use crate::specs::{self, SPECS};
use crate::ui::{self, Gui, Palette, ParamAccess};
use crate::{Blend, BlurParams, Column, FftSize, InputMode, InputParam, Triggers, UiPersist};
use nih_plug::prelude::*;
use spectral_core::ChainOrder;
use nih_plug_egui::create_egui_editor;
use std::sync::{Arc, Mutex};

struct UiState {
    rx: Arc<Mutex<Option<rtrb::Consumer<Column>>>>,
    gui: Gui,
    /// The host-restore counter last applied (`None`: never, so apply on the first frame).
    restored: Option<u32>,
}

struct PluginAccess<'a> {
    params: &'a BlurParams,
    setter: &'a ParamSetter<'a>,
    triggers: &'a Triggers,
}

impl ParamAccess for PluginAccess<'_> {
    fn norm(&self, i: usize) -> f32 {
        self.params.floats[i].unmodulated_normalized_value()
    }
    fn default_norm(&self, i: usize) -> f32 {
        self.params.floats[i].default_normalized_value()
    }
    fn display(&self, i: usize) -> String {
        specs::format(&SPECS[i], self.params.floats[i].unmodulated_plain_value())
    }
    fn begin(&self, i: usize) {
        self.setter.begin_set_parameter(&self.params.floats[i]);
    }
    fn set_norm(&self, i: usize, v: f32) {
        self.setter.set_parameter_normalized(&self.params.floats[i], v);
    }
    fn end(&self, i: usize) {
        self.setter.end_set_parameter(&self.params.floats[i]);
    }
    fn fft_index(&self) -> usize {
        self.params.fft_size.value() as usize
    }
    fn set_fft_index(&self, i: usize) {
        let p = &self.params.fft_size;
        self.setter.begin_set_parameter(p);
        self.setter.set_parameter(p, FftSize::from_index(i));
        self.setter.end_set_parameter(p);
    }
    fn blend_sum(&self) -> bool {
        self.params.blend.value() == Blend::Sum
    }
    fn set_blend_sum(&self, v: bool) {
        let p = &self.params.blend;
        self.setter.begin_set_parameter(p);
        self.setter.set_parameter(p, if v { Blend::Sum } else { Blend::Max });
        self.setter.end_set_parameter(p);
    }
    fn triggers(&self) -> &Triggers {
        self.triggers
    }
    fn input_mode(&self) -> InputMode {
        InputMode::from_index(self.params.input.value() as usize)
    }
    fn set_input_mode(&self, m: InputMode) {
        let p = &self.params.input;
        self.setter.begin_set_parameter(p);
        self.setter.set_parameter(p, InputParam::from_index(m.index()));
        self.setter.end_set_parameter(p);
    }
    fn chain(&self) -> ChainOrder {
        self.params.persist.chain()
    }
    fn set_chain(&self, c: ChainOrder) {
        self.params.persist.set_chain(c);
    }
}

/// Bring the UI in line with state the host restored (preset name, palette).
fn restore(gui: &mut Gui, ui: &UiPersist) {
    if let Some(pal) = Palette::ALL.into_iter().find(|p| p.name() == ui.palette) {
        gui.view.set_palette(pal);
    }
    gui.presets.current = ui.preset.as_deref().and_then(|n| gui.presets.find_by_name(n));
    gui.loop_fx = ui.loop_fx;
    gui.view.overlay = ui.overlay.clamp(0.0, 1.0);
    gui.view.tags = ui.tags;
}

/// What the UI wants saved with the project.
fn persisted(gui: &Gui) -> UiPersist {
    UiPersist { preset: gui.presets.selected().map(|p| p.name.clone()), palette: gui.view.palette().name().to_string(), loop_fx: gui.loop_fx, overlay: gui.view.overlay, tags: gui.view.tags }
}

pub fn create(
    params: Arc<BlurParams>,
    rx: Arc<Mutex<Option<rtrb::Consumer<Column>>>>,
    triggers: Arc<Triggers>,
) -> Option<Box<dyn Editor>> {
    let state = UiState { rx, gui: Gui::default(), restored: None };
    create_egui_editor(
        params.editor_state.clone(),
        state,
        |ctx, _| ui::theme::apply(ctx),
        move |ctx, setter, st| {
            if let Ok(mut guard) = st.rx.lock() {
                if let Some(rx) = guard.as_mut() {
                    while let Ok(col) = rx.pop() {
                        st.gui.view.push(&col);
                    }
                }
            }
            let persist = &params.persist;
            let generation = persist.restored.load(std::sync::atomic::Ordering::Relaxed);
            if st.restored != Some(generation) {
                if let Ok(saved) = persist.state.lock() {
                    restore(&mut st.gui, &saved);
                }
                st.restored = Some(generation);
            }
            let acc = PluginAccess { params: &params, setter, triggers: &triggers };
            ui::draw(ctx, &acc, &mut st.gui, None);
            let now = persisted(&st.gui);
            if let Ok(mut saved) = persist.state.lock() {
                if *saved != now {
                    *saved = now;
                }
            }
            ctx.request_repaint();
        },
    )
}
