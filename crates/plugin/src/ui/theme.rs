//! Colours, the egui style and text helpers.

use crate::specs::Group;
use nih_plug_egui::egui::{
    self, text::LayoutJob, Color32, CornerRadius, FontFamily, FontId, Stroke, TextFormat, Visuals,
};

pub const BG: Color32 = Color32::from_rgb(0x0b, 0x0a, 0x12);
pub const PANEL: Color32 = Color32::from_rgb(0x10, 0x0e, 0x19);
pub const CARD: Color32 = Color32::from_rgb(0x16, 0x13, 0x23);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x26, 0x21, 0x37);
pub const KNOB_BODY: Color32 = Color32::from_rgb(0x1f, 0x1b, 0x30);
pub const KNOB_RIM: Color32 = Color32::from_rgb(0x33, 0x2d, 0x4b);
pub const TRACK: Color32 = Color32::from_rgb(0x2a, 0x25, 0x3f);
pub const TEXT: Color32 = Color32::from_rgb(0xe7, 0xe2, 0xf6);
pub const MUTED: Color32 = Color32::from_rgb(0x8c, 0x85, 0xa8);
pub const DIM: Color32 = Color32::from_rgb(0x5a, 0x54, 0x75);

pub const VIOLET: Color32 = Color32::from_rgb(0xa7, 0x8b, 0xfa);
pub const CYAN: Color32 = Color32::from_rgb(0x5e, 0xea, 0xd4);
pub const AMBER: Color32 = Color32::from_rgb(0xfb, 0xbf, 0x24);
pub const ROSE: Color32 = Color32::from_rgb(0xf4, 0x72, 0xb6);
pub const LIME: Color32 = Color32::from_rgb(0xa3, 0xe6, 0x35);
pub const SKY: Color32 = Color32::from_rgb(0x7d, 0xd3, 0xfc);
pub const ICE: Color32 = Color32::from_rgb(0xc4, 0xf1, 0xff);
pub const WHITE: Color32 = Color32::from_rgb(0xf4, 0xf1, 0xff);
/// The granular spider's glow.
pub const SPIDER: Color32 = Color32::from_rgb(0x3d, 0xe8, 0xf5);
/// Auto Freeze's glow.
pub const FREEZER: Color32 = ICE;

pub fn accent(group: Group) -> Color32 {
    match group {
        Group::Blur | Group::Phase => VIOLET,
        Group::Image => CYAN,
        Group::Glow => AMBER,
        Group::Shape => ROSE,
        Group::Pixel => LIME,
        Group::Geometry => SKY,
        Group::Freeze => ICE,
        Group::Output => WHITE,
        Group::Displace => SKY,
        Group::Fold => AMBER,
        Group::Dither => LIME,
        Group::Scanlines => ROSE,
        Group::Spider => SPIDER,
        Group::Freezer => FREEZER,
        Group::Scale => VIOLET,
        Group::Stack => CYAN,
        Group::Stutter => SKY,
        Group::Partials => ICE,
        Group::Kaleido => VIOLET,
    }
}

/// `c` with its alpha multiplied by `a` (0..1).
pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn apply(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(0x07, 0x06, 0x0c);
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = alpha(VIOLET, 0.35);
    v.selection.stroke = Stroke::new(1.0_f32, VIOLET);
    v.hyperlink_color = VIOLET;
    let r = CornerRadius::same(6);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, CARD_BORDER);
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, CARD_BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, MUTED);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x20, 0x1c, 0x33);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, alpha(VIOLET, 0.6));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x2a, 0x24, 0x44);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        // labels are part of the instrument, not text to copy
        s.interaction.selectable_labels = false;
    });
}

/// Small-caps style label: upper case with wide letter spacing.
pub fn spaced(text: &str, size: f32, color: Color32, spacing: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        TextFormat {
            font_id: FontId::new(size, FontFamily::Proportional),
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    job
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
