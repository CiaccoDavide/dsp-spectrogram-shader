//! The module cards, laid out as the signal chain they control:
//!
//! ```text
//!  ┌ feedback loop ──────────────────────────────┐
//!  │ Feedback ▸ Time blur ▸ [loop FX, optional] ↺ │ ▸ Freeze ⤵   Granular ▸ Output
//!  └──────────────────────────────────────────────┘
//!  ┌ image fx · drag to reorder ────────────────────────────────────────┐
//!  │ ⤷ Edges ▸ Shape ▸ Pixelate ▸ Posterize ▸ Geometry ▸ Glow ▸ [ + ]  │
//!  └─────────────────────────────────────────────────────────────────────┘
//! ```
//!
//! The image-effect cards are the rack, drawn in [`ChainOrder`] order. The **+**
//! slot adds an effect that isn't in the rack. Drag a card by its title to move
//! it, click its power icon to bypass it, or right-click the title for a menu
//! (which can also remove it from the rack). With "Loop FX" on (experimental), cards can be dropped inside the
//! feedback loop, where they act on every repeat of the tail.

use super::spider;
use super::layout::{knob, small_chip_tip, title_row, ParamAccess, CARD_RADIUS};
use super::theme::{self, alpha};
use super::Gui;
use crate::specs::{Group, P};
use nih_plug_egui::egui::{self, pos2, vec2, Align, Color32, CornerRadius, Id, Layout, Margin, Pos2, Rect, Sense, Shape, Stroke, StrokeKind};
use spectral_core::order::UNITS;
use spectral_core::ChainOrder;

pub(super) struct Card {
    pub title: &'static str,
    pub accent: Group,
    pub params: &'static [P],
}

pub(super) const FEEDBACK: Card = Card { title: "Feedback", accent: Group::Image, params: &[P::Smear, P::Glide, P::Shimmer] };
pub(super) const TIME_BLUR: Card = Card { title: "Time blur", accent: Group::Blur, params: &[P::Decay, P::Damping, P::Diffusion] };
pub(super) const FREEZE: Card = Card { title: "Freeze", accent: Group::Freeze, params: &[P::SnapMax, P::SnapLevel, P::SnapRelease] };
pub(super) const OUTPUT: Card = Card { title: "Output", accent: Group::Output, params: &[P::Mix, P::Gain, P::PreDelay] };

/// One card per reorderable unit, indexed by unit id (see `spectral_core::order`).
pub(super) const UNIT_CARDS: [Card; UNITS] = [
    Card { title: "Edges", accent: Group::Shape, params: &[P::Edges] },
    Card { title: "Shape", accent: Group::Shape, params: &[P::Sharpen, P::Contrast] },
    Card { title: "Pixelate", accent: Group::Pixel, params: &[P::PixelFreq, P::PixelTime] },
    Card { title: "Posterize", accent: Group::Pixel, params: &[P::Posterize] },
    Card { title: "Geometry", accent: Group::Geometry, params: &[P::Mirror, P::MirrorHz, P::Warp, P::Wobble, P::WobbleHz] },
    Card { title: "Glow", accent: Group::Glow, params: &[P::Glow, P::GlowThreshold, P::GlowSize] },
    Card { title: "Displace", accent: Group::Displace, params: &[P::DispTime, P::DispBands, P::DispShape, P::DispRate] },
    Card { title: "Fold", accent: Group::Fold, params: &[P::Fold, P::FoldShape, P::FoldFloor] },
    Card { title: "Dither", accent: Group::Dither, params: &[P::Dither, P::DitherLevels] },
    Card { title: "Scanlines", accent: Group::Scanlines, params: &[P::Scan, P::ScanLines, P::ScanWidth, P::ScanRate] },
    Card { title: "Stack", accent: Group::Stack, params: &[P::StackCopies, P::StackInterval, P::StackFalloff, P::StackDetune] },
    Card { title: "Stutter", accent: Group::Stutter, params: &[P::StutLen, P::StutRepeats, P::StutStep, P::StutGate] },
    Card { title: "Partials", accent: Group::Partials, params: &[P::PartCount, P::PartBalance, P::PartSmooth] },
    Card { title: "Kaleidoscope", accent: Group::Kaleido, params: &[P::KalMix, P::KalCenter, P::KalWidth, P::KalMirror] },
];

/// One line per unit for the add menu, indexed by unit id.
pub(super) const UNIT_BLURBS: [&str; UNITS] = [
    "Keep only the attacks",
    "Sharpen and contrast",
    "Blocks in frequency and time",
    "Fewer levels: a spectral bitcrusher",
    "Mirror, warp and wobble the frequency axis",
    "Bloom around loud partials",
    "Delay each band by its own time",
    "Levels loop N times: a spectral wavefolder",
    "Sparse, sparkling partials",
    "Moving stripes: a sweeping comb",
    "Copies stacked at a pitch interval: a harmonizer",
    "Repeat a slice: a spectral beat-repeat",
    "Keep only the strongest partials, or only the noise",
    "One band tiled up and down the spectrum",
];

pub(super) const CELL: f32 = 54.0;
/// Popup id of the rack's "+" menu (the live app's demo mode can hold it open).
pub fn add_effect_menu() -> Id {
    Id::new("add-effect-menu")
}
const ARROW_W: f32 = 16.0;
/// Space above each row for its legend.
const LEGEND_H: f32 = 18.0;
/// Card frame: inner margin left + right, plus the stroke.
const FRAME_W: f32 = 22.0;
/// Room in a title row beside the text: the dot and the power icon.
const TITLE_EXTRA: f32 = 36.0;

/// Drag state and the card rects laid out this frame (to find the drop spot).
#[derive(Default)]
pub struct ChainUi {
    dragging: Option<u8>,
    units: Vec<(u8, Rect, bool)>,
    loop_zone: Option<Rect>,
    post_zone: Option<Rect>,
    /// The "+" slot, when shown.
    add_slot: Option<Rect>,
    /// The fixed cards drawn this frame, by title (and the spider's modal, when open).
    pub(super) fixed: Vec<(&'static str, Rect)>,
}

impl ChainUi {
    /// Every card drawn this frame, by title (fixed cards and image effects).
    pub fn card_rects(&self) -> impl Iterator<Item = (&'static str, Rect)> + '_ {
        self.fixed.iter().copied().chain(self.units.iter().map(|&(id, r, _)| (UNIT_CARDS[id as usize].title, r)))
    }
}

/// The knobs on the card titled `title`.
pub fn card_params(title: &str) -> &'static [P] {
    if let Some(s) = spider::SPIDERS.iter().find(|s| s.title == title) {
        return s.params;
    }
    [&FEEDBACK, &TIME_BLUR, &FREEZE, &OUTPUT].into_iter().chain(UNIT_CARDS.iter()).find(|c| c.title == title).map_or(&[], |c| c.params)
}

/// Every card title: fixed cards, image effects, then the spiders' cards.
pub fn card_titles() -> Vec<&'static str> {
    [FEEDBACK.title, TIME_BLUR.title, FREEZE.title, OUTPUT.title].into_iter().chain(UNIT_CARDS.iter().map(|c| c.title)).chain(spider::SPIDERS.iter().map(|s| s.title)).collect()
}

/// Put `id` at index `k` among the units on the same side (loop or post), not counting itself.
pub fn place(c: ChainOrder, id: u8, in_loop: bool, k: usize) -> ChainOrder {
    let mut c = c;
    c.set_in_loop(id, in_loop);
    let side: Vec<u8> = c.iter().filter(|&u| u != id && c.is_in_loop(u) == in_loop).collect();
    let mut rest: Vec<u8> = c.iter().filter(|&u| u != id).collect();
    let at = if let Some(&before) = side.get(k) {
        rest.iter().position(|&u| u == before).unwrap_or(rest.len())
    } else if let Some(&last) = side.last() {
        rest.iter().position(|&u| u == last).map_or(rest.len(), |p| p + 1)
    } else {
        rest.len()
    };
    rest.insert(at, id);
    for (o, u) in c.order.iter_mut().zip(rest) {
        *o = u;
    }
    c
}

/// The units on one side, in processing order.
fn side(c: &ChainOrder, in_loop: bool) -> Vec<u8> {
    c.iter().filter(|&u| c.is_in_loop(u) == in_loop).collect()
}

/// Width of a card's contents: its knobs, or its title if that is wider.
fn inner_width(ui: &egui::Ui, card: &Card) -> f32 {
    let title = ui.painter().layout_job(theme::spaced(card.title, 10.0, theme::TEXT, 2.5)).size().x;
    (card.params.len() as f32 * CELL).max(title + TITLE_EXTRA)
}

/// Outer width of the spiders' stacked cards.
pub(super) fn spider_width() -> f32 {
    spider::CONTAINER_W + FRAME_W
}

/// Card frame: inner margin top + bottom, plus the stroke.
pub(super) const CARD_CHROME_H: f32 = 16.0;

/// Outer width of a card.
pub(super) fn card_width(ui: &egui::Ui, card: &Card) -> f32 {
    inner_width(ui, card) + FRAME_W
}

pub(super) fn frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0_f32, theme::CARD_BORDER))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(Margin { left: 10, right: 10, top: 8, bottom: 6 })
}

fn knobs(ui: &mut egui::Ui, acc: &impl ParamAccess, card: &Card, accent: Color32) {
    let w = inner_width(ui, card);
    ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::left_to_right(Align::Min), |ui| {
        ui.set_max_width(w);
        ui.spacing_mut().item_spacing.x = 0.0;
        let pad = (w - card.params.len() as f32 * CELL) / 2.0;
        ui.add_space(pad);
        for &p in card.params {
            knob(ui, acc, p, accent, CELL);
        }
    });
}

/// A card that always stays in place.
fn fixed_card(ui: &mut egui::Ui, acc: &impl ParamAccess, card: &Card) -> Rect {
    let accent = theme::accent(card.accent);
    frame()
        .show(ui, |ui| {
            ui.vertical(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(inner_width(ui, card), 16.0), Sense::hover());
                title_row(ui.painter(), r, card.title, accent);
                knobs(ui, acc, card, accent);
            });
        })
        .response
        .rect
}

/// A reorderable image-effect card: drag the title, click the power icon, right-click for a menu.
fn unit_card(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui, id: u8, in_loop: bool) -> Rect {
    let card = &UNIT_CARDS[id as usize];
    let accent = theme::accent(card.accent);
    let chain = acc.chain();
    let off = chain.is_off(id);
    let dragged = gui.chain_ui.dragging == Some(id);
    let rect = ui
        .scope(|ui| {
            if dragged {
                ui.multiply_opacity(0.3);
            } else if off {
                ui.multiply_opacity(0.4);
            }
            frame()
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        let w = inner_width(ui, card);
                        let (r, _) = ui.allocate_exact_size(vec2(w, 16.0), Sense::hover());
                        let grab = ui.interact(r, Id::new(("unit-title", id)), Sense::click_and_drag());
                        let power_rect = Rect::from_center_size(pos2(r.right() - 6.0, r.center().y), vec2(14.0, 14.0));
                        let power = ui.interact(power_rect, Id::new(("unit-power", id)), Sense::click());
                        title_row(ui.painter(), r, card.title, accent);
                        if grab.hovered() || dragged {
                            grip(ui.painter(), pos2(r.left() + 4.0, r.center().y), theme::TEXT);
                            ui.ctx().set_cursor_icon(if dragged { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                        }
                        power_icon(ui.painter(), power_rect.center(), if off { theme::DIM } else { accent }, power.hovered());
                        if power.on_hover_text(if off { "Switched off: click to switch on" } else { "Click to switch off (bypass)" }).clicked() {
                            let mut c = chain;
                            c.set_off(id, !off);
                            acc.set_chain(c);
                        }
                        if grab.drag_started() {
                            gui.chain_ui.dragging = Some(id);
                        }
                        let grab = grab.on_hover_text("Drag to reorder · right-click for more");
                        grab.context_menu(|ui| unit_menu(ui, acc, gui.loop_fx, id, in_loop));
                        knobs(ui, acc, card, accent);
                    });
                })
                .response
                .rect
        })
        .inner;
    gui.chain_ui.units.push((id, rect, in_loop));
    rect
}

fn unit_menu(ui: &mut egui::Ui, acc: &impl ParamAccess, loop_fx: bool, id: u8, in_loop: bool) {
    let c = acc.chain();
    let list = side(&c, in_loop);
    let i = list.iter().position(|&u| u == id).unwrap_or(0);
    let mut pick: Option<ChainOrder> = None;
    if ui.add_enabled(i > 0, egui::Button::new("Move left")).clicked() {
        pick = Some(place(c, id, in_loop, i - 1));
    }
    if ui.add_enabled(i + 1 < list.len(), egui::Button::new("Move right")).clicked() {
        pick = Some(place(c, id, in_loop, i + 1));
    }
    if loop_fx || in_loop {
        let (text, to) = if in_loop { ("Move after the loop", false) } else { ("Move into the loop (experimental)", true) };
        if ui.button(text).clicked() {
            pick = Some(place(c, id, to, usize::MAX));
        }
    }
    let off = c.is_off(id);
    if ui.button(if off { "Switch on" } else { "Switch off" }).clicked() {
        let mut c = c;
        c.set_off(id, !off);
        pick = Some(c);
    }
    if ui.button("Remove from rack").on_hover_text("The knobs keep their values: add it back with +").clicked() {
        let mut c = c;
        c.remove(id);
        pick = Some(c);
    }
    ui.separator();
    if ui.button("Reset effect order").clicked() {
        pick = Some(ChainOrder::default());
    }
    if let Some(c) = pick {
        acc.set_chain(c);
        ui.close_menu();
    }
}

/// Draw the module cards as the signal chain.
pub fn modules(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui) {
    let mut chain = acc.chain();
    if chain.uses_loop() {
        gui.loop_fx = true;
    }
    gui.chain_ui.units.clear();
    gui.chain_ui.loop_zone = None;
    gui.chain_ui.post_zone = None;
    gui.chain_ui.add_slot = None;
    gui.chain_ui.fixed.clear();
    let bracket_loop = ui.painter().add(Shape::Noop);
    let bracket_post = ui.painter().add(Shape::Noop);

    // ---- row 1: the loop, freeze, output ----
    let (legend1, _) = ui.allocate_exact_size(vec2(ui.available_width(), LEGEND_H), Sense::hover());
    let row1 = ui
        .with_layout(Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let first = fixed_card(ui, acc, &FEEDBACK);
            gui.chain_ui.fixed.push((FEEDBACK.title, first));
            arrow(ui, first.height());
            let blur = fixed_card(ui, acc, &TIME_BLUR);
            gui.chain_ui.fixed.push((TIME_BLUR.title, blur));
            let mut loop_right = blur.right();
            if gui.loop_fx {
                arrow(ui, blur.height());
                let units = side(&chain, true);
                let start = ui.cursor().left();
                if units.is_empty() {
                    drop_hint(ui, blur.height(), "drop effects here");
                }
                for (n, &id) in units.iter().enumerate() {
                    if n > 0 {
                        arrow(ui, blur.height());
                    }
                    unit_card(ui, acc, gui, id, true);
                }
                let zone = Rect::from_min_max(pos2(start, blur.top()), pos2(ui.cursor().left(), blur.bottom()));
                gui.chain_ui.loop_zone = Some(Rect::from_min_max(pos2(blur.center().x, blur.top()), pos2(zone.right() + 24.0, blur.bottom())));
                loop_right = zone.right();
            }
            let back = return_arrow(ui, blur.height());
            loop_right = loop_right.max(back.right());
            let bracket = Rect::from_min_max(first.min - vec2(6.0, 6.0), pos2(loop_right + 4.0, first.bottom() + 6.0));
            arrow(ui, first.height());
            let freeze = fixed_card(ui, acc, &FREEZE);
            gui.chain_ui.fixed.push((FREEZE.title, freeze));
            down_arrow(ui, first.height());
            // the end of the chain: the two spiders, stacked, then the output
            let room = ui.available_width() - card_width(ui, &OUTPUT) - spider_width() - ARROW_W;
            ui.add_space(room.max(ARROW_W));
            let cards = spider::containers(ui, acc, gui, first.height() - CARD_CHROME_H);
            for (s, r) in spider::SPIDERS.iter().zip(cards) {
                gui.chain_ui.fixed.push((s.title, r));
            }
            arrow(ui, first.height());
            let output = fixed_card(ui, acc, &OUTPUT);
            gui.chain_ui.fixed.push((OUTPUT.title, output));
            bracket
        })
        .inner;
    paint_bracket(ui, bracket_loop, row1, legend1, "feedback loop", theme::VIOLET);
    // header chips, right-aligned on the legend line
    let chips = Rect::from_min_max(pos2(legend1.right() - 260.0, legend1.top() - 2.0), legend1.max);
    {
        // a child that does not move the parent's cursor (it sits on the legend line above row 1)
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(chips).layout(Layout::right_to_left(Align::Center)));
        ui.spacing_mut().item_spacing.x = 6.0;
        if small_chip_tip(ui, "Loop FX", gui.loop_fx, theme::VIOLET, "Experimental: drag image effects into the feedback loop, so they act on every repeat of the tail") {
            gui.loop_fx = !gui.loop_fx;
            if !gui.loop_fx && chain.uses_loop() {
                chain.in_loop = 0;
                acc.set_chain(chain);
            }
        }
        if chain != ChainOrder::default() && small_chip_tip(ui, "Reset order", false, theme::VIOLET, "The default rack and order, everything on, nothing in the loop") {
            acc.set_chain(ChainOrder::default());
        }
    }
    ui.add_space(6.0);

    // ---- row 2: the image effects after the loop ----
    let (legend2, _) = ui.allocate_exact_size(vec2(ui.available_width(), LEGEND_H), Sense::hover());
    let row2 = egui::ScrollArea::horizontal()
        .id_salt("post-fx")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let h = 16.0 + 42.0 + 32.0 + 18.0;
                let start = hook_arrow(ui, h);
                let units = side(&chain, false);
                if units.is_empty() {
                    drop_hint(ui, h, "drop effects here");
                }
                let mut end = start;
                for &id in &units {
                    let r = unit_card(ui, acc, gui, id, false);
                    end = arrow(ui, r.height());
                }
                if chain.absent().next().is_some() {
                    end = add_slot(ui, acc, h);
                    gui.chain_ui.add_slot = Some(end);
                }
                Rect::from_min_max(pos2(start.left(), start.top()), pos2(end.right(), start.bottom()))
            })
            .inner
        })
        .inner;
    let post_bracket = row2.expand2(vec2(6.0, 6.0));
    gui.chain_ui.post_zone = Some(post_bracket.expand2(vec2(0.0, 10.0)));
    paint_bracket(ui, bracket_post, post_bracket, legend2, "image fx · drag to reorder", theme::MUTED);

    drag_and_drop(ui, acc, gui);
}

/// While a card is dragged: a floating label, an insertion bar, and the drop on release.
fn drag_and_drop(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui) {
    let Some(id) = gui.chain_ui.dragging else { return };
    let ctx = ui.ctx().clone();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        gui.chain_ui.dragging = None;
        return;
    }
    let pointer = ctx.pointer_latest_pos();
    let target = pointer.and_then(|p| drop_target(&gui.chain_ui, gui.loop_fx, id, p));
    let fg = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("chain-drag")));
    let card = &UNIT_CARDS[id as usize];
    let accent = theme::accent(card.accent);
    if let Some((_, _, bar)) = target {
        fg.rect_filled(bar, CornerRadius::same(2), accent);
    }
    if let Some(p) = pointer {
        let text = fg.layout_job(theme::spaced(card.title, 10.0, theme::TEXT, 2.5));
        let r = Rect::from_min_size(p + vec2(12.0, 6.0), text.size() + vec2(28.0, 12.0));
        fg.rect_filled(r, CornerRadius::same(8), theme::CARD);
        fg.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0_f32, accent), StrokeKind::Inside);
        fg.circle_filled(pos2(r.left() + 10.0, r.center().y), 3.0, accent);
        fg.galley(pos2(r.left() + 20.0, r.center().y - text.size().y / 2.0), text, theme::TEXT);
    }
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    if !ctx.input(|i| i.pointer.any_down()) {
        if let Some((in_loop, k, _)) = target {
            acc.set_chain(place(acc.chain(), id, in_loop, k));
        }
        gui.chain_ui.dragging = None;
    }
}

/// Where a card dropped at `p` would go: (into the loop?, index on that side, insertion bar).
fn drop_target(st: &ChainUi, loop_fx: bool, id: u8, p: Pos2) -> Option<(bool, usize, Rect)> {
    let in_loop = if loop_fx && st.loop_zone.is_some_and(|z| z.contains(p)) {
        true
    } else if st.post_zone.is_some_and(|z| z.contains(p)) {
        false
    } else {
        return None;
    };
    let zone = if in_loop { st.loop_zone? } else { st.post_zone? };
    let others: Vec<Rect> = st.units.iter().filter(|(u, _, l)| *u != id && *l == in_loop).map(|(_, r, _)| *r).collect();
    let k = others.iter().filter(|r| r.center().x < p.x).count();
    let x = match (others.get(k.wrapping_sub(1)), others.get(k)) {
        (_, Some(next)) if k == 0 => next.left() - ARROW_W / 2.0,
        (Some(prev), Some(next)) => (prev.right() + next.left()) / 2.0,
        (Some(prev), None) => prev.right() + ARROW_W / 2.0,
        _ => zone.left() + 24.0,
    };
    let (top, bottom) = others.first().map_or((zone.top() + 14.0, zone.bottom() - 14.0), |r| (r.top(), r.bottom()));
    Some((in_loop, k, Rect::from_min_max(pos2(x - 1.5, top), pos2(x + 1.5, bottom))))
}

fn paint_bracket(ui: &egui::Ui, idx: egui::layers::ShapeIdx, r: Rect, legend: Rect, text: &str, color: Color32) {
    let p = ui.painter();
    let r = Rect::from_min_max(pos2(r.left(), legend.center().y + 2.0), r.max);
    p.set(
        idx,
        Shape::Vec(vec![
            Shape::rect_filled(r, CornerRadius::same(CARD_RADIUS + 4), alpha(color, 0.035)),
            Shape::rect_stroke(r, CornerRadius::same(CARD_RADIUS + 4), Stroke::new(1.0_f32, alpha(color, 0.22)), StrokeKind::Inside),
        ]),
    );
    let t = p.layout_job(theme::spaced(text, 8.5, alpha(color, 0.9), 2.0));
    let at = pos2(r.left() + 14.0, legend.center().y + 2.0 - t.size().y / 2.0);
    p.rect_filled(Rect::from_min_size(at - vec2(5.0, 0.0), t.size() + vec2(10.0, 0.0)), CornerRadius::ZERO, theme::BG);
    p.galley(at, t, color);
}

fn arrow(ui: &mut egui::Ui, h: f32) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(ARROW_W, h), Sense::hover());
    let c = r.center();
    let s = Stroke::new(1.5_f32, theme::DIM);
    ui.painter().line_segment([c - vec2(5.0, 0.0), c + vec2(3.0, 0.0)], s);
    ui.painter().add(Shape::convex_polygon(vec![c + vec2(6.0, 0.0), c + vec2(1.5, -3.5), c + vec2(1.5, 3.5)], theme::DIM, Stroke::NONE));
    r
}

/// "↺": the loop output goes back to the start.
fn return_arrow(ui: &mut egui::Ui, h: f32) -> Rect {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, h), Sense::hover());
    resp.on_hover_text("Back into the feedback loop: everything before this point acts again on every repeat of the tail");
    let c = r.center();
    let pts: Vec<Pos2> = (0..=20).map(|i| {
        let a = -0.4 + i as f32 / 20.0 * 5.2;
        c + vec2(a.cos(), a.sin()) * 7.0
    }).collect();
    let end = *pts.last().unwrap();
    ui.painter().add(Shape::line(pts, Stroke::new(1.5_f32, theme::VIOLET)));
    ui.painter().add(Shape::convex_polygon(vec![end + vec2(4.0, 1.0), end + vec2(-2.0, -3.0), end + vec2(-1.0, 4.0)], theme::VIOLET, Stroke::NONE));
    r
}

/// "⤵" at the end of row 1: the chain continues on the next row.
fn down_arrow(ui: &mut egui::Ui, h: f32) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(ARROW_W + 4.0, h), Sense::hover());
    let c = r.center();
    let s = Stroke::new(1.5_f32, theme::DIM);
    ui.painter().line_segment([c - vec2(6.0, 0.0), c + vec2(2.0, 0.0)], s);
    ui.painter().line_segment([c + vec2(2.0, 0.0), c + vec2(2.0, 10.0)], s);
    ui.painter().add(Shape::convex_polygon(vec![c + vec2(2.0, 14.0), c + vec2(-1.5, 9.0), c + vec2(5.5, 9.0)], theme::DIM, Stroke::NONE));
    r
}

/// "⤷" at the start of row 2.
fn hook_arrow(ui: &mut egui::Ui, h: f32) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(ARROW_W + 6.0, h), Sense::hover());
    let c = r.center();
    let s = Stroke::new(1.5_f32, theme::DIM);
    ui.painter().line_segment([c + vec2(-5.0, -12.0), c + vec2(-5.0, 0.0)], s);
    ui.painter().line_segment([c + vec2(-5.0, 0.0), c + vec2(4.0, 0.0)], s);
    ui.painter().add(Shape::convex_polygon(vec![c + vec2(8.0, 0.0), c + vec2(3.5, -3.5), c + vec2(3.5, 3.5)], theme::DIM, Stroke::NONE));
    r
}

/// The "+" slot at the end of the rack: a menu of the effects not in it.
fn add_slot(ui: &mut egui::Ui, acc: &impl ParamAccess, h: f32) -> Rect {
    let (r, resp) = ui.allocate_exact_size(vec2(44.0, h), Sense::click());
    let box_r = r.shrink2(vec2(4.0, 10.0));
    let hovered = resp.hovered();
    let p = ui.painter();
    let c = alpha(theme::VIOLET, if hovered { 0.8 } else { 0.4 });
    if hovered {
        p.rect_filled(box_r, CornerRadius::same(CARD_RADIUS), alpha(theme::VIOLET, 0.08));
    }
    for (a, b) in [(box_r.left_top(), box_r.right_top()), (box_r.right_top(), box_r.right_bottom()), (box_r.right_bottom(), box_r.left_bottom()), (box_r.left_bottom(), box_r.left_top())] {
        p.extend(Shape::dashed_line(&[a, b], Stroke::new(1.0_f32, c), 4.0, 3.0));
    }
    let m = box_r.center();
    let s = Stroke::new(1.8_f32, if hovered { theme::TEXT } else { theme::MUTED });
    p.line_segment([m - vec2(7.0, 0.0), m + vec2(7.0, 0.0)], s);
    p.line_segment([m - vec2(0.0, 7.0), m + vec2(0.0, 7.0)], s);
    let popup = add_effect_menu();
    let resp = resp.on_hover_text("Add an effect to the rack");
    if resp.clicked() {
        ui.memory_mut(|mem| mem.toggle_popup(popup));
    }
    #[allow(deprecated)]
    egui::popup::popup_above_or_below_widget(ui, popup, &resp, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_min_width(250.0);
        let mut c = acc.chain();
        let mut picked = false;
        for id in c.absent().collect::<Vec<_>>() {
            let card = &UNIT_CARDS[id as usize];
            let text = egui::RichText::new(format!("{}   ", card.title)).strong().color(theme::accent(card.accent));
            let r = ui.horizontal(|ui| {
                let b = ui.add(egui::Button::new(text).frame(false));
                ui.label(egui::RichText::new(UNIT_BLURBS[id as usize]).color(theme::MUTED).size(11.0));
                b
            });
            if r.inner.clicked() || r.response.interact(Sense::click()).clicked() {
                c.add(id);
                picked = true;
            }
        }
        if picked {
            acc.set_chain(c);
            ui.memory_mut(|mem| mem.close_popup());
        }
    });
    r
}

fn drop_hint(ui: &mut egui::Ui, h: f32, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(120.0, h), Sense::hover());
    let r = r.shrink2(vec2(4.0, 10.0));
    let p = ui.painter();
    let c = alpha(theme::VIOLET, 0.4);
    for (a, b) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
        p.extend(Shape::dashed_line(&[a, b], Stroke::new(1.0_f32, c), 4.0, 3.0));
    }
    p.text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(10.0), theme::MUTED);
}

/// Six dots: "drag me".
fn grip(p: &egui::Painter, c: Pos2, color: Color32) {
    p.rect_filled(Rect::from_center_size(c, vec2(10.0, 14.0)), CornerRadius::same(3), theme::CARD);
    for dx in [-2.0, 2.0] {
        for dy in [-4.0, 0.0, 4.0] {
            p.circle_filled(c + vec2(dx, dy), 1.1, color);
        }
    }
}

/// A power symbol: an open ring with a bar.
pub(super) fn power_icon(p: &egui::Painter, c: Pos2, color: Color32, hovered: bool) {
    if hovered {
        p.circle_filled(c, 8.0, alpha(color, 0.18));
    }
    let s = Stroke::new(1.4_f32, color);
    // a ring open at the top, with the bar through the gap
    let gap = 0.75;
    let pts: Vec<Pos2> = (0..=18)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + gap + i as f32 / 18.0 * (std::f32::consts::TAU - 2.0 * gap);
            c + vec2(a.cos(), a.sin()) * 4.5
        })
        .collect();
    p.add(Shape::line(pts, s));
    p.line_segment([c - vec2(0.0, 6.0), c - vec2(0.0, 1.0)], s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use spectral_core::order::{EDGES, GLOW, PIXELATE, POSTERIZE, SHAPE};

    #[test]
    fn place_moves_within_a_side() {
        let c = ChainOrder::default();
        // glow to the front
        assert_eq!(place(c, GLOW, false, 0).iter().collect::<Vec<_>>(), [5, 0, 1, 2, 3, 4]);
        // edges to the end
        assert_eq!(place(c, EDGES, false, usize::MAX).iter().collect::<Vec<_>>(), [1, 2, 3, 4, 5, 0]);
        // shape one to the right (after pixelate)
        assert_eq!(place(c, SHAPE, false, 2).iter().collect::<Vec<_>>(), [0, 2, 1, 3, 4, 5]);
    }

    #[test]
    fn place_moves_between_loop_and_post() {
        let c = place(ChainOrder::default(), PIXELATE, true, 0);
        assert!(c.is_in_loop(PIXELATE));
        assert_eq!(side(&c, true), [PIXELATE]);
        let c = place(c, POSTERIZE, true, 0);
        assert_eq!(side(&c, true), [POSTERIZE, PIXELATE], "posterize lands before pixelate in the loop");
        assert_eq!(side(&c, false), [0, 1, 4, 5]);
        let c = place(c, PIXELATE, false, 1);
        assert_eq!(side(&c, false), [0, PIXELATE, 1, 4, 5]);
        assert_eq!(c, c.sanitized(), "always a valid permutation");
    }

    /// A ParamAccess backed by plain cells, for driving the UI in tests.
    #[derive(Default)]
    struct Fake {
        chain: std::cell::Cell<ChainOrder>,
        triggers: crate::engine::Triggers,
    }

    impl ParamAccess for Fake {
        fn norm(&self, _: usize) -> f32 { 0.5 }
        fn default_norm(&self, _: usize) -> f32 { 0.5 }
        fn display(&self, _: usize) -> String { String::new() }
        fn begin(&self, _: usize) {}
        fn set_norm(&self, _: usize, _: f32) {}
        fn end(&self, _: usize) {}
        fn fft_index(&self) -> usize { 1 }
        fn set_fft_index(&self, _: usize) {}
        fn blend_sum(&self) -> bool { false }
        fn set_blend_sum(&self, _: bool) {}
        fn triggers(&self) -> &crate::engine::Triggers { &self.triggers }
        fn input_mode(&self) -> crate::engine::InputMode { Default::default() }
        fn set_input_mode(&self, _: crate::engine::InputMode) {}
        fn chain(&self) -> ChainOrder { self.chain.get() }
        fn set_chain(&self, c: ChainOrder) { self.chain.set(c) }
    }

    /// Run one frame of the module panel with the given input events.
    fn frame(ctx: &egui::Context, acc: &Fake, gui: &mut Gui, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| modules(ui, acc, gui));
        });
    }

    fn title_of(gui: &Gui, id: u8) -> Pos2 {
        let r = gui.chain_ui.units.iter().find(|u| u.0 == id).expect("card drawn").1;
        pos2(r.center().x, r.top() + 16.0)
    }

    fn drag(ctx: &egui::Context, acc: &Fake, gui: &mut Gui, from: Pos2, to: Pos2) {
        use egui::{Event, PointerButton};
        let press = |p, pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, acc, gui, vec![Event::PointerMoved(from), press(from, true)]);
        for i in 1..=6 {
            let p = from + (to - from) * (i as f32 / 6.0);
            frame(ctx, acc, gui, vec![Event::PointerMoved(p)]);
        }
        frame(ctx, acc, gui, vec![press(to, false)]);
        frame(ctx, acc, gui, vec![]);
    }

    #[test]
    fn dragging_a_card_title_reorders_the_chain() {
        let ctx = egui::Context::default();
        let acc = Fake::default();
        acc.chain.set(ChainOrder::default());
        let mut gui = Gui::default();
        frame(&ctx, &acc, &mut gui, vec![]);
        frame(&ctx, &acc, &mut gui, vec![]);
        // glow (last) dropped just left of edges (first)
        let edges = gui.chain_ui.units.iter().find(|u| u.0 == EDGES).unwrap().1;
        let from = title_of(&gui, GLOW);
        drag(&ctx, &acc, &mut gui, from, pos2(edges.left() + 4.0, edges.center().y));
        assert_eq!(acc.chain().iter().collect::<Vec<_>>(), [GLOW, 0, 1, 2, 3, 4]);
        assert_eq!(gui.chain_ui.dragging, None);
    }

    #[test]
    fn dragging_into_the_loop_zone_needs_loop_fx() {
        let ctx = egui::Context::default();
        let acc = Fake::default();
        let mut gui = Gui::default();
        frame(&ctx, &acc, &mut gui, vec![]);
        frame(&ctx, &acc, &mut gui, vec![]);
        // without Loop FX there is no loop zone: dropping on row 1 does nothing
        let to = pos2(700.0, gui.chain_ui.units[0].1.top() - 80.0);
        let from = title_of(&gui, PIXELATE);
        drag(&ctx, &acc, &mut gui, from, to);
        assert_eq!(acc.chain(), ChainOrder::default());
        gui.loop_fx = true;
        frame(&ctx, &acc, &mut gui, vec![]);
        frame(&ctx, &acc, &mut gui, vec![]);
        let zone = gui.chain_ui.loop_zone.expect("loop zone shown");
        let from = title_of(&gui, PIXELATE);
        drag(&ctx, &acc, &mut gui, from, zone.center());
        assert!(acc.chain().is_in_loop(PIXELATE));
    }

    fn click(ctx: &egui::Context, acc: &Fake, gui: &mut Gui, at: Pos2) {
        use egui::{Event, PointerButton};
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, acc, gui, vec![Event::PointerMoved(at), press(true)]);
        frame(ctx, acc, gui, vec![press(false)]);
        frame(ctx, acc, gui, vec![]);
    }

    #[test]
    fn every_visible_card_records_its_rect() {
        let ctx = egui::Context::default();
        let acc = Fake::default();
        let mut gui = Gui::default();
        frame(&ctx, &acc, &mut gui, vec![]);
        frame(&ctx, &acc, &mut gui, vec![]);
        let rects = gui.card_rects();
        let titles: Vec<_> = rects.iter().map(|r| r.0).collect();
        for t in ["Feedback", "Time blur", "Freeze", "Output", "Edges", "Shape", "Pixelate", "Posterize", "Geometry", "Glow"] {
            assert!(titles.contains(&t), "{t} missing");
        }
        assert!(rects.iter().all(|r| r.1.width() > 40.0 && r.1.height() > 40.0));
    }

    #[test]
    fn the_add_slot_opens_a_menu_and_new_cards_join_the_rack() {
        use spectral_core::order::{DITHER, KALEIDO};
        let ctx = egui::Context::default();
        let acc = Fake::default();
        let mut gui = Gui::default();
        frame(&ctx, &acc, &mut gui, vec![]);
        frame(&ctx, &acc, &mut gui, vec![]);
        let slot = gui.chain_ui.add_slot.expect("+ slot shown while units are outside the rack");
        click(&ctx, &acc, &mut gui, slot.center());
        assert!(ctx.memory(|m| m.is_popup_open(add_effect_menu())), "clicking + opens the menu");
        // a new unit in the rack gets a card, and can be dragged to the front
        let mut c = ChainOrder::default();
        c.add(DITHER);
        acc.chain.set(c);
        frame(&ctx, &acc, &mut gui, vec![]);
        frame(&ctx, &acc, &mut gui, vec![]);
        assert_eq!(gui.chain_ui.units.len(), 7);
        let edges = gui.chain_ui.units.iter().find(|u| u.0 == EDGES).unwrap().1;
        let from = title_of(&gui, DITHER);
        drag(&ctx, &acc, &mut gui, from, pos2(edges.left() + 4.0, edges.center().y));
        assert_eq!(acc.chain().iter().next(), Some(DITHER));
        // a full rack has no + slot (it scrolls instead)
        acc.chain.set(ChainOrder::with_rack(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, KALEIDO]));
        frame(&ctx, &acc, &mut gui, vec![]);
        assert!(gui.chain_ui.add_slot.is_none());
        assert_eq!(gui.chain_ui.units.len(), 14);
    }

}
