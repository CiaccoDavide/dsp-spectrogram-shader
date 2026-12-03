//! The look of Spectromorph, shared by the plugin editor and the live host:
//! a dark "darkroom / light table" theme, custom knobs, cards, presets, and
//! the spectrogram as the centrepiece.

pub mod chain;
pub mod knob;
pub mod layout;
pub mod preset_bar;
pub mod spider;
pub mod theme;
pub mod view;

pub use chain::add_effect_menu;
pub use spider::spider_modal;
pub use layout::{draw, ParamAccess};
pub use view::{Palette, SpectrogramView};

use crate::presets::PresetBank;

/// Everything the UI remembers between frames.
#[derive(Default)]
pub struct Gui {
    pub view: SpectrogramView,
    pub presets: PresetBank,
    /// The experimental "Loop FX" zone is shown (effects can be dropped into the feedback loop).
    pub loop_fx: bool,
    /// The spider whose settings modal is open (0 = granular, 1 = freeze).
    pub spider_open: Option<usize>,
    chain_ui: chain::ChainUi,
    naming: Option<preset_bar::Naming>,
    /// User preset whose Delete was clicked once and awaits confirmation.
    confirm_delete: Option<usize>,
}

impl Gui {
    /// Every card drawn in the last frame, by title, in points.
    pub fn card_rects(&self) -> Vec<(&'static str, nih_plug_egui::egui::Rect)> {
        self.chain_ui.card_rects().collect()
    }
}
