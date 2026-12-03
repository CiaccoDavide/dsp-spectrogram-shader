//! The window layout: a header with the wordmark, the preset bar and global
//! switches; the Spectrogram and Frozen cards; and two rows of module cards.

use super::knob::Knob;
use super::chain;
use super::preset_bar;
use super::theme::{self, alpha};
use super::view::Palette;
use super::Gui;
use crate::engine::{InputMode, SlotCommand, Triggers};
use crate::specs::{self, P, SPECS};
use nih_plug_egui::egui::{self, pos2, vec2, Color32, CornerRadius, Margin, Rect, Sense, Stroke, StrokeKind, UiBuilder};
use spectral_core::{ChainOrder, FFT_SIZES};

/// How the UI reads and writes parameters. `i` indexes `specs::SPECS`.
/// The plugin implements this with nih-plug's `ParamSetter`, the live host with atomics.
pub trait ParamAccess {
    fn norm(&self, i: usize) -> f32;
    fn default_norm(&self, i: usize) -> f32;
    fn display(&self, i: usize) -> String;
    fn begin(&self, i: usize);
    fn set_norm(&self, i: usize, v: f32);
    fn end(&self, i: usize);
    fn fft_index(&self) -> usize;
    fn set_fft_index(&self, i: usize);
    fn blend_sum(&self) -> bool;
    fn set_blend_sum(&self, v: bool);
    /// Snapshot commands, the held count, the frozen pictures and the wet delay.
    fn triggers(&self) -> &Triggers;
    fn input_mode(&self) -> InputMode;
    fn set_input_mode(&self, m: InputMode);
    /// Order of the image effects, which are off, and which run in the loop.
    fn chain(&self) -> ChainOrder;
    fn set_chain(&self, c: ChainOrder);
}

const KNOB: f32 = 42.0;
/// Card chrome shared by every card: corner radius, padding, title row.
pub const CARD_RADIUS: u8 = 10;
const CARD_PAD: f32 = 10.0;
const TITLE_H: f32 = 16.0;
/// Width of the Frozen card.
const FROZEN_W: f32 = 196.0;
/// Width of the frequency labels left of the hero.
const GUTTER: f32 = 28.0;
const GAP: f32 = 10.0;

/// Draw the whole UI. `footer` lets a host add its own bottom bar (the live
/// host's device pickers and audio stats).
pub fn draw(ctx: &egui::Context, acc: &impl ParamAccess, gui: &mut Gui, footer: Option<&mut dyn FnMut(&mut egui::Ui)>) {
    egui::TopBottomPanel::top("header")
        .exact_height(58.0)
        .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin::symmetric(18, 10)))
        .show(ctx, |ui| header(ui, acc, gui));

    if let Some(footer) = footer {
        egui::TopBottomPanel::bottom("footer")
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin::symmetric(18, 6)))
            .show(ctx, |ui| footer(ui));
    }

    egui::TopBottomPanel::bottom("modules")
        .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin { left: 18, right: 18, top: 2, bottom: 12 }))
        .show(ctx, |ui| chain::modules(ui, acc, gui));

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin { left: 18, right: 18, top: 14, bottom: 10 }))
        .show(ctx, |ui| {
            let full = ui.available_rect_before_wrap();
            ui.allocate_rect(full, Sense::hover());
            let spec = Rect::from_min_max(full.min, pos2(full.right() - FROZEN_W - GAP, full.bottom()));
            let frozen = Rect::from_min_max(pos2(spec.right() + GAP, full.top()), full.max);
            // both cards share one grid: hero and tiles on top, input strip and buttons below
            let body_top = full.top() + CARD_PAD + TITLE_H + 8.0;
            let body_bottom = full.bottom() - CARD_PAD;
            let strip_h = ((body_bottom - body_top) * 0.24).clamp(64.0, 130.0);
            let split = body_bottom - strip_h - 8.0;
            spectrogram_card(ui, acc, gui, spec, body_top, split, body_bottom);
            frozen_card(ui, acc, gui, frozen, body_top, split, body_bottom);
        });

    preset_bar::naming_dialog(ctx, acc, gui);
    super::spider::modal(ctx, acc, gui);
}

/// The frame and title row every card shares. Returns the title row.
fn card_chrome(p: &egui::Painter, rect: Rect, title: &str, accent: Color32) -> Rect {
    p.rect_filled(rect, CornerRadius::same(CARD_RADIUS), theme::CARD);
    p.rect_stroke(rect, CornerRadius::same(CARD_RADIUS), Stroke::new(1.0_f32, theme::CARD_BORDER), StrokeKind::Inside);
    let row = Rect::from_min_size(rect.min + vec2(CARD_PAD, CARD_PAD - 2.0), vec2(rect.width() - 2.0 * CARD_PAD, TITLE_H));
    title_row(p, row, title, accent);
    row
}

pub(super) fn title_row(p: &egui::Painter, r: Rect, title: &str, accent: Color32) {
    p.circle_filled(pos2(r.left() + 4.0, r.center().y), 6.0, alpha(accent, 0.2));
    p.circle_filled(pos2(r.left() + 4.0, r.center().y), 3.0, accent);
    let t = p.layout_job(theme::spaced(title, 10.0, theme::TEXT, 2.5));
    p.galley(pos2(r.left() + 14.0, r.center().y - t.size().y / 2.0), t, theme::TEXT);
}

fn spectrogram_card(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui, rect: Rect, top: f32, split: f32, bottom: f32) {
    let title = card_chrome(ui.painter(), rect, "Spectrogram", gui.view.accent());
    let left = rect.left() + CARD_PAD + GUTTER;
    let right = rect.right() - CARD_PAD;
    let hero = Rect::from_min_max(pos2(left, top), pos2(right, split));
    let strip = Rect::from_min_max(pos2(left, split + 8.0), pos2(right, bottom));
    gui.view.set_wet_delay(acc.triggers().wet_delay_ms());
    gui.view.paint_hero(ui, hero, left - 6.0);
    gui.view.paint_input(ui, strip);
    // how the input channels are used, right on the input image
    let modes = Rect::from_min_size(strip.min + vec2(super::view::SpectrogramView::INPUT_LABEL_W, 4.0), vec2(220.0, 18.0));
    ui.scope_builder(UiBuilder::new().max_rect(modes).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let current = acc.input_mode();
        for m in InputMode::ALL {
            let tip = match m {
                InputMode::Stereo => "Use both channels as they are",
                InputMode::MonoLeft => "Mono: the left channel only",
                InputMode::MonoRight => "Mono: the right channel only",
                InputMode::MonoSum => "Force mono: left + right summed",
            };
            if small_chip_tip(ui, m.label(), current == m, theme::VIOLET, tip) && current != m {
                acc.set_input_mode(m);
            }
        }
    });

    // title row, right side: wet delay, dB legend, palettes
    ui.scope_builder(UiBuilder::new().max_rect(title).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for pal in Palette::ALL.iter().rev() {
            if small_chip(ui, pal.name(), gui.view.palette() == *pal, gui.view.accent()) {
                gui.view.set_palette(*pal);
            }
        }
        ui.add_space(10.0);
        let (r, _) = ui.allocate_exact_size(vec2(118.0, TITLE_H), Sense::hover());
        let p = ui.painter();
        p.text(pos2(r.right(), r.center().y), egui::Align2::RIGHT_CENTER, "0", theme::mono(8.5), theme::DIM);
        gui.view.paint_legend(p, Rect::from_min_max(pos2(r.left() + 24.0, r.center().y - 3.0), pos2(r.right() - 10.0, r.center().y + 3.0)));
        p.text(pos2(r.left() + 20.0, r.center().y), egui::Align2::RIGHT_CENTER, "-96", theme::mono(8.5), theme::DIM);
        ui.add_space(12.0);
        let wet = acc.triggers().wet_delay_ms();
        ui.label(egui::RichText::new(format!("wet +{wet:.1} ms")).font(theme::mono(9.5)).color(theme::MUTED))
            .on_hover_text("Delay of the wet signal (Pre-delay, or the shortest the FFT size allows)");
        // the spiders' drawing: how visible, and whether the boxes are tagged
        ui.add_space(16.0);
        if small_chip_tip(ui, "Tags", gui.view.tags, theme::SPIDER, "Tag the spiders' boxes: which grab and arm (12b), the notes an area spans, and each copy's repeat, pitch offset and delay") {
            gui.view.tags = !gui.view.tags;
        }
        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("{:>3.0}%", gui.view.overlay * 100.0)).font(theme::mono(9.5)).color(theme::MUTED));
        opacity_slider(ui, &mut gui.view.overlay);
        ui.label(egui::RichText::new("overlay").font(theme::mono(9.5)).color(theme::MUTED))
            .on_hover_text("Opacity of the spiders' orbs, boxes and lines");
    });
}

/// A small horizontal slider for the spiders' drawing opacity (0 hides it). Double-click resets it.
pub(super) fn opacity_slider(ui: &mut egui::Ui, v: &mut f32) {
    let (r, resp) = ui.allocate_exact_size(vec2(80.0, TITLE_H), Sense::click_and_drag());
    let track = Rect::from_center_size(r.center(), vec2(r.width(), 4.0));
    if resp.double_clicked() {
        *v = 1.0;
    } else if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
        *v = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
    }
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(2), theme::TRACK);
    let x = track.left() + *v * track.width();
    p.rect_filled(Rect::from_min_max(track.min, pos2(x, track.bottom())), CornerRadius::same(2), theme::alpha(theme::SPIDER, 0.8));
    p.circle_filled(pos2(x, track.center().y), if resp.hovered() || resp.dragged() { 4.5 } else { 3.5 }, theme::SPIDER);
    resp.on_hover_text(format!("Opacity of the spiders' orbs, boxes and lines: {:.0}% (double-click: 100%)", *v * 100.0));
}

fn frozen_card(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui, rect: Rect, top: f32, split: f32, bottom: f32) {
    let title = card_chrome(ui.painter(), rect, "Frozen", theme::ICE);
    let max = specs::from_norm(specs::spec(P::SnapMax), acc.norm(specs::index(P::SnapMax))) as usize;
    let t = acc.triggers();
    let count = t.active();
    let frozen = t.frozen();
    let muted = frozen.iter().filter(|f| f.muted).count();
    let mut counter = format!("{count} / {max}");
    if muted > 0 {
        counter += &format!(" · {muted} muted");
    }
    ui.painter().text(
        pos2(title.right(), title.center().y),
        egui::Align2::RIGHT_CENTER,
        counter,
        theme::mono(9.5),
        if count > 0 { theme::ICE } else { theme::DIM },
    );

    let tiles = max.max(frozen.len());
    let area = Rect::from_min_max(pos2(rect.left() + CARD_PAD, top), pos2(rect.right() - CARD_PAD, split));
    let rects = gui.view.paint_tiles(ui, area, &frozen, tiles);
    for (i, &tile) in rects.iter().enumerate() {
        let Some(f) = frozen.get(i) else {
            ui.interact(tile, egui::Id::new(("tile-empty", i)), Sense::hover())
                .on_hover_text("Empty slot: press Snapshot to freeze the sound");
            continue;
        };
        // this slot's index in the audio thread's table, for addressing commands
        let slot = t.slot_index(f.age).unwrap_or(i);
        let resp = ui.interact(tile, egui::Id::new(("tile", f.age)), Sense::click());
        if !f.active {
            resp.on_hover_text(format!("Fading out ({:.0}%)", f.gain * 100.0));
            continue;
        }
        let tip = if f.muted { "Muted: click to unmute · ✕ releases it" } else { "Held: click to mute · ✕ releases it" };
        let toggle = if f.muted { SlotCommand::Unmute } else { SlotCommand::Mute };
        let hovered = resp.hovered() || resp.context_menu_opened();
        if resp.clicked() {
            t.command(slot, f.age, toggle);
        }
        resp.on_hover_text(tip).context_menu(|ui| {
            if ui.button(if f.muted { "Unmute" } else { "Mute" }).clicked() {
                t.command(slot, f.age, toggle);
                ui.close_menu();
            }
            if ui.button("Release").clicked() {
                t.command(slot, f.age, SlotCommand::Release);
                ui.close_menu();
            }
        });
        // a small release button at the top of the hovered tile
        let x_center = pos2(tile.center().x, tile.top() + 10.0);
        let x_rect = Rect::from_center_size(x_center, vec2(16.0, 16.0));
        let x_resp = ui.interact(x_rect, egui::Id::new(("tile-x", f.age)), Sense::click());
        if hovered || x_resp.hovered() {
            let p = ui.painter();
            let hot = x_resp.hovered();
            p.circle_filled(x_center, 7.0, if hot { theme::ROSE } else { alpha(theme::BG, 0.85) });
            p.circle_stroke(x_center, 7.0, Stroke::new(1.0_f32, alpha(if hot { theme::ROSE } else { theme::ICE }, 0.8)));
            let c = if hot { theme::BG } else { theme::ICE };
            let d = 2.6;
            p.line_segment([x_center + vec2(-d, -d), x_center + vec2(d, d)], Stroke::new(1.4_f32, c));
            p.line_segment([x_center + vec2(-d, d), x_center + vec2(d, -d)], Stroke::new(1.4_f32, c));
        }
        if x_resp.on_hover_text("Release this snapshot (fades over Release)").clicked() {
            t.command(slot, f.age, SlotCommand::Release);
        }
    }

    // buttons, level with the input strip
    let controls = Rect::from_min_max(pos2(rect.left() + CARD_PAD, split + 8.0), pos2(rect.right() - CARD_PAD, bottom));
    let snap = Rect::from_min_size(controls.min, vec2(controls.width(), 30.0));
    if snapshot_button(ui, snap, count, max) {
        t.snapshot();
    }
    let clear = Rect::from_min_size(pos2(controls.left(), snap.bottom() + 6.0), vec2(controls.width(), 22.0));
    let resp = ui.put(
        clear,
        egui::Button::new(egui::RichText::new("Clear all").size(10.5).color(if count > 0 { theme::MUTED } else { theme::DIM }))
            .corner_radius(CornerRadius::same(8))
            .fill(theme::CARD)
            .stroke(Stroke::new(1.0_f32, theme::CARD_BORDER)),
    );
    if resp.on_hover_text("Fade out every snapshot over the Release time").clicked() && count > 0 {
        t.clear();
    }
}

/// The big ice-blue Snapshot button. It glows brighter the more snapshots are held.
fn snapshot_button(ui: &mut egui::Ui, rect: Rect, count: usize, max: usize) -> bool {
    let resp = ui.interact(rect, egui::Id::new("snapshot-button"), Sense::click());
    let p = ui.painter();
    let r = CornerRadius::same(8);
    let lit = if resp.is_pointer_button_down_on() { 1.0 } else { 0.3 + 0.7 * (count as f32 / max.max(1) as f32) };
    for (e, a) in [(5.0, 0.05), (2.5, 0.10)] {
        p.rect_filled(rect.expand(e), CornerRadius::same(8 + e as u8), alpha(theme::ICE, a * lit));
    }
    p.rect_filled(rect, r, alpha(theme::ICE, if resp.hovered() { 0.95 } else { 0.82 }));
    let t = p.layout_job(theme::spaced("Snapshot", 10.5, theme::BG, 2.0));
    let flake = 7.0;
    let x0 = rect.center().x - (t.size().x + 2.0 * flake + 8.0) / 2.0;
    snowflake(p, pos2(x0 + flake, rect.center().y), flake * 0.85, theme::BG);
    p.galley(pos2(x0 + 2.0 * flake + 8.0, rect.center().y - t.size().y / 2.0), t, theme::BG);
    resp.on_hover_text("Freeze the current sound into a new layer").clicked()
}

/// Six spokes with little barbs.
fn snowflake(p: &egui::Painter, c: egui::Pos2, r: f32, color: Color32) {
    let s = Stroke::new(1.3_f32, color);
    for k in 0..6 {
        let a = k as f32 * std::f32::consts::PI / 3.0 + std::f32::consts::FRAC_PI_2;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c, c + d * r], s);
        let m = c + d * r * 0.6;
        for side in [-1.0f32, 1.0] {
            let b = a + side * 0.7;
            p.line_segment([m, m + vec2(b.cos(), b.sin()) * r * 0.35], s);
        }
    }
}

fn header(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui) {
    ui.horizontal_centered(|ui| {
        // wordmark
        let word = ui.painter().layout_job(theme::spaced("Spectromorph", 20.0, theme::TEXT, 5.0));
        let (r, _) = ui.allocate_exact_size(word.size() + vec2(0.0, 14.0), Sense::hover());
        let p = ui.painter();
        p.galley(r.min + vec2(1.5, 1.5), word.clone(), alpha(theme::VIOLET, 0.35));
        p.galley(r.min, word, theme::TEXT);
        let tag = p.layout_job(theme::spaced("spectrogram shader", 8.5, theme::VIOLET, 3.0));
        p.galley(pos2(r.left() + 2.0, r.bottom() - 9.0), tag, theme::VIOLET);

        ui.add_space(22.0);
        preset_bar::show(ui, acc, gui);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if chip(ui, "Sum", acc.blend_sum(), theme::VIOLET) {
                acc.set_blend_sum(true);
            }
            if chip(ui, "Max", !acc.blend_sum(), theme::VIOLET) {
                acc.set_blend_sum(false);
            }
            label(ui, "blend");
            ui.add_space(12.0);
            for (i, n) in FFT_SIZES.iter().enumerate().rev() {
                if chip(ui, &n.to_string(), acc.fft_index() == i, theme::WHITE) {
                    acc.set_fft_index(i);
                }
            }
            label(ui, "fft");
        });
    });
}

pub(super) fn label(ui: &mut egui::Ui, text: &str) {
    ui.label(theme::spaced(text, 9.0, theme::DIM, 1.5));
}

/// A small pill toggle. Returns true when clicked.
pub(super) fn chip(ui: &mut egui::Ui, text: &str, selected: bool, accent: Color32) -> bool {
    chip_sized(ui, text, selected, accent, 22.0, 11.0).clicked()
}

fn small_chip(ui: &mut egui::Ui, text: &str, selected: bool, accent: Color32) -> bool {
    chip_sized(ui, text, selected, accent, 17.0, 9.5).clicked()
}

pub(super) fn small_chip_tip(ui: &mut egui::Ui, text: &str, selected: bool, accent: Color32, tip: &str) -> bool {
    chip_sized(ui, text, selected, accent, 17.0, 9.5).on_hover_text(tip).clicked()
}

fn chip_sized(ui: &mut egui::Ui, text: &str, selected: bool, accent: Color32, h: f32, size: f32) -> egui::Response {
    let rt = egui::RichText::new(text).size(size).color(if selected { theme::BG } else { theme::MUTED });
    let mut b = egui::Button::new(rt).corner_radius(CornerRadius::same((h / 2.0) as u8)).min_size(vec2(0.0, h));
    b = if selected {
        b.fill(accent).stroke(Stroke::new(1.0_f32, accent))
    } else {
        b.fill(theme::CARD).stroke(Stroke::new(1.0_f32, theme::CARD_BORDER))
    };
    ui.scope(|ui| {
        if h < 20.0 {
            ui.spacing_mut().button_padding = vec2(7.0, 1.0);
        }
        ui.add(b)
    })
    .inner
}

pub(super) fn knob(ui: &mut egui::Ui, acc: &impl ParamAccess, p: P, accent: Color32, cell: f32) {
    let i = specs::index(p);
    let spec = &SPECS[i];
    let center = (spec.min < 0.0 && spec.max > 0.0).then(|| specs::to_norm(spec, 0.0));
    let value = acc.display(i);
    let ev = Knob {
        norm: acc.norm(i),
        default: acc.default_norm(i),
        center,
        label: short_name(spec.name),
        value_text: &value,
        accent,
        diameter: KNOB,
        cell_width: cell,
    }
    .show(ui);
    if ev.started {
        acc.begin(i);
    }
    if let Some(v) = ev.value {
        acc.set_norm(i, v);
    }
    if ev.stopped {
        acc.end(i);
    }
}

/// Knob labels have to be short.
fn short_name(name: &str) -> &str {
    match name {
        "Decay (RT60)" => "Decay",
        "Threshold" => "Thresh",
        "Pixel freq" => "Px freq",
        "Pixel time" => "Px time",
        "Mirror pivot" => "Pivot",
        "Wobble rate" => "Rate",
        n => n,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::chain::{FEEDBACK, FREEZE, OUTPUT, TIME_BLUR, UNIT_CARDS};

    #[test]
    fn every_param_is_on_exactly_one_card() {
        let cards: Vec<_> = [&FEEDBACK, &TIME_BLUR, &FREEZE, &OUTPUT].into_iter().chain(UNIT_CARDS.iter()).collect();
        for s in SPECS.iter() {
            // the spiders' settings live in their modals; the key is shared by both
            let spiders = crate::ui::spider::SPIDERS.iter().filter(|sp| sp.params.contains(&s.p)).count() + crate::ui::spider::KEY_PARAMS.contains(&s.p) as usize;
            let n = cards.iter().filter(|c| c.params.contains(&s.p)).count() + spiders;
            assert_eq!(n, 1, "{:?}", s.p);
        }
    }

    #[test]
    fn the_post_chain_fits_the_default_width() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // the default rack (the first six units), its arrows and the + slot
                let n = spectral_core::order::DEFAULT_RACK;
                let cards: f32 = UNIT_CARDS[..n].iter().map(|c| super::chain::card_width(ui, c)).sum();
                let width = cards + (n + 1) as f32 * 16.0 + 6.0 + 36.0 + 44.0;
                assert!(width <= crate::EDITOR_SIZE.0 as f32, "post row {width}");
                let row1: f32 = [&FEEDBACK, &TIME_BLUR, &FREEZE, &OUTPUT].iter().map(|c| super::chain::card_width(ui, c)).sum();
                // with Loop FX on, the loop zone gets what is left: room for at least one 2-knob card
                // (row 1 also holds the spider's container and its arrow)
                let spare = crate::EDITOR_SIZE.0 as f32 - 36.0 - row1 - super::chain::spider_width() - 7.0 * 16.0 - 26.0;
                assert!(spare >= super::chain::card_width(ui, &UNIT_CARDS[1]), "loop zone {spare}");
            });
        });
    }
}
