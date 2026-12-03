//! The spiders' controls: two small stacked cards at the end of the effects
//! chain (the granular spider and Auto Freeze) that sum up their settings,
//! and the modal that edits each.
//!
//! Each fragment setting is a min/max pair. "Fixed" keeps max equal to min (one
//! knob writes both); "Random" shows both knobs and each grab draws a value
//! between them. The key (root and scale) is shared by both spiders.

use super::chain::{frame, power_icon};
use super::knob::Knob;
use super::layout::{knob, opacity_slider, small_chip_tip, title_row, ParamAccess};
use super::theme::{self, alpha};
use super::Gui;
use crate::specs::{self, Scale, P, SPECS, SPIDER_BLENDS};
use nih_plug_egui::egui::{self, pos2, vec2, Align, Color32, CornerRadius, Id, Layout, Margin, Rect, Sense, Stroke};
use spectral_core::scale;

/// One spider's controls.
pub struct SpiderUi {
    /// The card's title.
    pub title: &'static str,
    /// The modal's name in [`Gui::card_rects`](super::Gui::card_rects), for screenshots.
    pub modal_title: &'static str,
    heading: &'static str,
    blurb: &'static str,
    hover: &'static str,
    pub accent: Color32,
    on: P,
    blend: P,
    /// The first row of knobs.
    knobs: &'static [P],
    blur: &'static [P],
    blur_hint: &'static str,
    ranges: &'static [(&'static str, P, P, &'static str)],
    tune: P,
    snap: Option<P>,
    /// Every parameter it edits, except the shared key.
    pub params: &'static [P],
}

pub const GRANULAR: SpiderUi = SpiderUi {
    title: "Granular",
    modal_title: "Granular settings",
    heading: "Granular spider",
    blurb: "Grabs fragments of the wet image near loud areas and places copies of them later in time.",
    hover: "Granular spider: copies fragments of the image into its future · click to edit",
    accent: theme::SPIDER,
    on: P::GrOn,
    blend: P::GrBlend,
    knobs: &[P::GrLevel, P::GrRate, P::GrRoam, P::GrFeedback],
    blur: &[P::GrBlurT, P::GrBlurF],
    blur_hint: "Blur 0 = placed as is (abrupt, glitchy)",
    ranges: &[
        ("Arms", P::GrArmsMin, P::GrArmsMax, "How many fragments each grab takes"),
        ("Width", P::GrWidthMin, P::GrWidthMax, "How long each fragment is"),
        ("Height", P::GrHeightMin, P::GrHeightMax, "How tall each fragment is, in semitones"),
        ("Repeats", P::GrRepeatsMin, P::GrRepeatsMax, "How many times each fragment is placed again"),
        ("Distance", P::GrDistMin, P::GrDistMax, "Time between one placement and the next"),
        ("Reach", P::GrReachMin, P::GrReachMax, "How far back in the picture a fragment is taken from: 0 is what just played, up to 4 s ago"),
        ("Offset", P::GrOffsetMin, P::GrOffsetMax, "Pitch shift added at each repeat, in semitones"),
    ],
    tune: P::GrTune,
    snap: Some(P::GrSnap),
    params: &[
        P::GrOn, P::GrLevel, P::GrRate, P::GrRoam, P::GrFeedback, P::GrBlend, P::GrArmsMin, P::GrArmsMax, P::GrWidthMin,
        P::GrWidthMax, P::GrHeightMin, P::GrHeightMax, P::GrRepeatsMin, P::GrRepeatsMax, P::GrDistMin, P::GrDistMax,
        P::GrReachMin, P::GrReachMax, P::GrOffsetMin, P::GrOffsetMax, P::GrBlurT, P::GrBlurF, P::GrSnap, P::GrTune,
    ],
};

pub const FREEZE: SpiderUi = SpiderUi {
    title: "Auto Freeze",
    modal_title: "Auto Freeze settings",
    heading: "Auto Freeze",
    blurb: "Grabs bands of the wet image near loud areas and holds them where they were, ringing and fading over Decay.",
    hover: "Auto Freeze: freezes bands of the image in place · click to edit",
    accent: theme::FREEZER,
    on: P::FzOn,
    blend: P::FzBlend,
    knobs: &[P::FzLevel, P::FzRate, P::FzRoam, P::FzDecay],
    blur: &[P::FzBlurF],
    blur_hint: "Blur freq feathers the band's edges",
    ranges: &[
        ("Arms", P::FzArmsMin, P::FzArmsMax, "How many bands each grab freezes"),
        ("Width", P::FzWidthMin, P::FzWidthMax, "How much time each band averages: short is a snapshot, long is smooth"),
        ("Height", P::FzHeightMin, P::FzHeightMax, "How tall each band is, in semitones"),
    ],
    tune: P::FzTune,
    snap: None,
    params: &[
        P::FzOn, P::FzLevel, P::FzRate, P::FzRoam, P::FzBlend, P::FzArmsMin, P::FzArmsMax, P::FzWidthMin, P::FzWidthMax,
        P::FzHeightMin, P::FzHeightMax, P::FzDecay, P::FzBlurF, P::FzTune,
    ],
};

/// Both spiders, in chain order.
pub const SPIDERS: [&SpiderUi; 2] = [&GRANULAR, &FREEZE];

/// The key, shared by both spiders and edited in either modal.
pub const KEY_PARAMS: &[P] = &[P::ScRoot, P::ScScale];

/// Width of the stacked cards' contents.
pub(super) const CONTAINER_W: f32 = 132.0;

/// Gap between the two stacked cards.
pub(super) const STACK_GAP: f32 = 6.0;

/// A stacked card's frame: inner margin top + bottom, plus the stroke.
const HALF_CHROME_H: f32 = 12.0;

/// Id of a spider's modal.
pub fn spider_modal(which: usize) -> Id {
    Id::new(("spider-modal", which))
}

fn value(acc: &impl ParamAccess, p: P) -> f32 {
    let i = specs::index(p);
    specs::from_norm(&SPECS[i], acc.norm(i))
}

fn set(acc: &impl ParamAccess, p: P, v: f32) {
    let i = specs::index(p);
    acc.begin(i);
    acc.set_norm(i, specs::to_norm(&SPECS[i], v));
    acc.end(i);
}

/// Put every setting of spider `s` back to its default. Its power stays as it is,
/// and so does the key, which the other spider shares.
pub fn reset(acc: &impl ParamAccess, s: &SpiderUi) {
    for &p in s.params.iter().filter(|&&p| p != s.on) {
        let i = specs::index(p);
        acc.begin(i);
        acc.set_norm(i, acc.default_norm(i));
        acc.end(i);
    }
}

/// A pair is fixed when its max equals its min.
pub fn is_fixed(v: &impl Fn(P) -> f32, min: P, max: P) -> bool {
    (v(min) - v(max)).abs() < 1e-4
}

/// Make the pair fixed at its min.
pub fn set_fixed(acc: &impl ParamAccess, min: P, max: P) {
    set(acc, max, value(acc, min));
}

/// Make the pair random: keep the value as one end and spread the other.
pub fn set_random(acc: &impl ParamAccess, min: P, max: P) {
    let s = specs::spec(min);
    let v = value(acc, min);
    let spread = match s.scale {
        Scale::Log => v,
        Scale::Int | Scale::Choice(_) => 1.0,
        Scale::Linear => (0.25 * (s.max - s.min)).round(),
    };
    if v + spread <= s.max {
        set(acc, max, v + spread);
    } else {
        set(acc, min, (v - spread).max(s.min));
        set(acc, max, v);
    }
}

fn num(p: P, v: f32) -> String {
    let s = specs::spec(p);
    if s.min < 0.0 {
        format!("{v:+.0}")
    } else if s.scale.stepped() || v >= 10.0 || (v - v.round()).abs() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// `a` when fixed, `a–b` when random.
fn range(v: &impl Fn(P) -> f32, min: P, max: P) -> String {
    let (a, b) = (v(min).min(v(max)), v(min).max(v(max)));
    if is_fixed(v, min, max) {
        num(min, a)
    } else {
        format!("{}–{}", num(min, a), num(min, b))
    }
}

fn arms(v: &impl Fn(P) -> f32, min: P, max: P) -> String {
    let plural = if is_fixed(v, min, max) && v(min) == 1.0 { "arm" } else { "arms" };
    format!("{} {plural}", range(v, min, max))
}

/// The two summary lines on a spider's card.
pub fn summary(ui: &SpiderUi, v: impl Fn(P) -> f32) -> [String; 2] {
    let tune = v(ui.tune);
    let key = || format!("{} {}", specs::choice_name(&scale::ROOTS, v(P::ScRoot)), specs::choice_name(&scale::NAMES, v(P::ScScale)));
    if ui.snap.is_some() {
        let mut second = format!("×{} every {}ms · {}st", range(&v, P::GrRepeatsMin, P::GrRepeatsMax), range(&v, P::GrDistMin, P::GrDistMax), range(&v, P::GrOffsetMin, P::GrOffsetMax));
        if tune > 0.0 || v(P::GrSnap) >= 0.5 {
            second = format!("×{} · {}st · {}", range(&v, P::GrRepeatsMin, P::GrRepeatsMax), range(&v, P::GrOffsetMin, P::GrOffsetMax), key());
        }
        let mut first = format!("{} · {}ms × {}st", arms(&v, P::GrArmsMin, P::GrArmsMax), range(&v, P::GrWidthMin, P::GrWidthMax), range(&v, P::GrHeightMin, P::GrHeightMax));
        let (r0, r1) = (v(P::GrReachMin).min(v(P::GrReachMax)), v(P::GrReachMin).max(v(P::GrReachMax)));
        if r1 > 0.0 {
            let s = |ms: f32| if ms == 0.0 { "0".to_string() } else { format!("{}", (ms / 100.0).round() / 10.0) };
            let back = if (r1 - r0).abs() < 1.0 { s(r1) } else { format!("{}–{}", s(r0), s(r1)) };
            first = format!("{first} · {back}s back");
        }
        [first, second]
    } else {
        let blend = specs::choice_name(SPIDER_BLENDS, v(P::FzBlend));
        let second = if tune > 0.0 { format!("{} {:.0}%", key(), tune * 100.0) } else { format!("{blend} · {}ms", range(&v, P::FzWidthMin, P::FzWidthMax)) };
        [format!("{} · {}st · {}s", arms(&v, P::FzArmsMin, P::FzArmsMax), range(&v, P::FzHeightMin, P::FzHeightMax), num(P::FzDecay, v(P::FzDecay))), second]
    }
}

/// The two stacked spider cards at the end of the chain, `inner_h` tall in all
/// (matching the other cards). Returns each card's rect.
pub(super) fn containers(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui, inner_h: f32) -> [Rect; 2] {
    // the two outer heights and the gap add up to one normal card's
    let each = (inner_h + super::chain::CARD_CHROME_H - STACK_GAP) / 2.0 - HALF_CHROME_H;
    let mut rects = [Rect::NOTHING; 2];
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = STACK_GAP;
        for (i, s) in SPIDERS.iter().enumerate() {
            rects[i] = container(ui, acc, gui, i, s, each);
        }
    });
    rects
}

/// One spider's card: title, power, two summary lines. Click it to open the modal.
fn container(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui, which: usize, s: &SpiderUi, inner_h: f32) -> Rect {
    let accent = s.accent;
    let on = value(acc, s.on) >= 0.5;
    frame()
        .inner_margin(Margin { left: 10, right: 10, top: 5, bottom: 5 })
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(CONTAINER_W);
                ui.set_height(inner_h);
                let top = ui.max_rect();
                // the whole card opens the modal; the power icon sits on top
                let card = ui.interact(top.expand(6.0), Id::new(("spider-card", which)), Sense::click());
                let (r, _) = ui.allocate_exact_size(vec2(CONTAINER_W, 14.0), Sense::hover());
                title_row(ui.painter(), r, s.title, accent);
                let power_rect = Rect::from_center_size(pos2(r.right() - 6.0, r.center().y), vec2(14.0, 14.0));
                let power = ui.interact(power_rect, Id::new(("spider-power", which)), Sense::click());
                power_icon(ui.painter(), power_rect.center(), if on { accent } else { theme::DIM }, power.hovered());
                if power.on_hover_text(if on { "Click to switch the spider off" } else { "Switched off: click to switch on" }).clicked() {
                    set(acc, s.on, if on { 0.0 } else { 1.0 });
                }
                ui.add_space(1.0);
                ui.scope(|ui| {
                    if !on {
                        ui.multiply_opacity(0.45);
                    }
                    mini_orb(ui.painter(), pos2(r.right() - 7.0, top.top() + inner_h - 6.0), accent, ui.input(|i| i.time) as f32 + which as f32 * 0.5, on, which == 1);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    // one line each, cut short before the icon: random ranges can be long
                    for line in summary(s, |p| value(acc, p)) {
                        let text = egui::RichText::new(line.clone()).monospace().size(8.0).color(theme::MUTED);
                        ui.allocate_ui(vec2(CONTAINER_W - 20.0, 10.0), |ui| ui.add(egui::Label::new(text).truncate())).inner.on_hover_text(line);
                    }
                });
                if card.on_hover_text(s.hover).clicked() {
                    gui.spider_open = Some(which);
                }
            });
        })
        .response
        .rect
}

/// The card's icon: an orb tied by one line to a box it found (solid for the
/// granular spider, a dotted held band for Auto Freeze). The orb pings now and then.
fn mini_orb(p: &egui::Painter, c: egui::Pos2, color: egui::Color32, t: f32, on: bool, freeze: bool) {
    let r = Rect::from_center_size(c + vec2(-11.0, -3.0), vec2(7.0, 5.0));
    let line = Stroke::new(1.0_f32, alpha(color, 0.7));
    if freeze {
        let band = Rect::from_min_max(pos2(r.left(), r.top()), pos2(c.x + 7.0, r.bottom()));
        let path = [band.left_top(), band.right_top(), band.right_bottom(), band.left_bottom(), band.left_top()];
        p.extend(egui::Shape::dashed_line(&path, line, 1.5, 1.5));
        p.line_segment([c, pos2(c.x, band.bottom())], line);
    } else {
        p.rect_stroke(r, CornerRadius::ZERO, line, egui::StrokeKind::Middle);
        p.line_segment([c, r.right_center()], line);
    }
    p.circle_filled(c, 1.8, color);
    p.circle_stroke(c, 3.6, Stroke::new(1.0_f32, alpha(color, 0.85)));
    if on {
        let ping = (t * 0.7).fract();
        p.circle_stroke(c, 4.0 + 6.0 * ping, Stroke::new(1.0_f32, alpha(color, 0.6 * (1.0 - ping))));
    }
}

/// The open spider's settings modal, if any.
pub(super) fn modal(ctx: &egui::Context, acc: &impl ParamAccess, gui: &mut Gui) {
    let Some(which) = gui.spider_open else { return };
    let s = SPIDERS[which.min(SPIDERS.len() - 1)];
    let accent = s.accent;
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0_f32, alpha(accent, 0.5)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(18));
    let resp = egui::Modal::new(spider_modal(which)).frame(frame).show(ctx, |ui| {
        ui.set_width(560.0);
        let mut done = false;
        // header: title, power, blend
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(170.0, 18.0), Sense::hover());
            title_row(ui.painter(), r, s.heading, accent);
            let on = value(acc, s.on) >= 0.5;
            if small_chip_tip(ui, if on { "On" } else { "Off" }, on, accent, "Switch the spider on or off") {
                set(acc, s.on, if on { 0.0 } else { 1.0 });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let blend = value(acc, s.blend).round() as usize;
                let tips = ["Add as complex values: they mix and can phase", "Keep the louder of the image and the spider's", "Replace what is under it: abrupt edges"];
                for i in (0..SPIDER_BLENDS.len()).rev() {
                    if small_chip_tip(ui, SPIDER_BLENDS[i], blend == i, accent, tips[SPIDER_BLENDS.len() - 1 - i]) {
                        set(acc, s.blend, i as f32);
                    }
                }
                ui.label(theme::spaced("BLEND", 9.0, theme::DIM, 1.5));
            });
        });
        ui.label(egui::RichText::new(s.blurb).size(10.5).color(theme::MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for &p in s.knobs {
                knob(ui, acc, p, accent, 64.0);
            }
            ui.add_space(24.0);
            ui.vertical(|ui| {
                section(ui, "BLUR");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for &p in s.blur {
                        knob(ui, acc, p, accent, 64.0);
                    }
                });
            });
        });
        ui.label(egui::RichText::new(s.blur_hint).size(9.5).color(theme::DIM));
        ui.add_space(10.0);
        section(ui, "FRAGMENTS");
        ui.add_space(2.0);
        for pair in s.ranges.chunks(2) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                for &(label, min, max, tip) in pair {
                    range_cell(ui, acc, label, min, max, tip, accent);
                }
            });
            ui.add_space(4.0);
        }
        ui.add_space(8.0);
        scale_section(ui, acc, s);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            // how the spiders are drawn on the spectrogram (shared by both, also in its header)
            section(ui, "OVERLAY");
            ui.add_space(6.0);
            opacity_slider(ui, &mut gui.view.overlay);
            ui.label(egui::RichText::new(format!("{:.0}%", gui.view.overlay * 100.0)).font(theme::mono(9.5)).color(theme::MUTED));
            ui.add_space(8.0);
            if small_chip_tip(ui, "Tags", gui.view.tags, accent, "Tag the boxes: which grab and arm (12b), the notes an area spans, and each copy's repeat, pitch offset and delay") {
                gui.view.tags = !gui.view.tags;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_chip_tip(ui, "Done", true, accent, "Close (Esc)") {
                    done = true;
                }
                let tip = format!("Put every {} setting back to its default (it stays on or off, and the key is kept)", s.title);
                if small_chip_tip(ui, "Reset", false, accent, &tip) {
                    reset(acc, s);
                }
            });
        });
        done
    });
    gui.chain_ui.fixed.push((s.modal_title, resp.response.rect));
    if resp.inner || resp.should_close() {
        gui.spider_open = None;
    }
}

/// The key pickers (shared by both spiders), Tune, and for the granular spider Snap offsets.
fn scale_section(ui: &mut egui::Ui, acc: &impl ParamAccess, s: &SpiderUi) {
    let accent = s.accent;
    ui.horizontal(|ui| {
        section(ui, "SCALE");
        ui.label(egui::RichText::new("· shared by both spiders").size(9.5).color(theme::DIM));
    });
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(430.0);
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            let root = value(acc, P::ScRoot).round() as usize;
            ui.horizontal(|ui| {
                for (i, name) in scale::ROOTS.iter().enumerate() {
                    if small_chip_tip(ui, name, root == i, accent, "The key's root note") {
                        set(acc, P::ScRoot, i as f32);
                    }
                }
            });
            let sc = value(acc, P::ScScale).round() as usize;
            for row in scale::NAMES.chunks(6).enumerate() {
                ui.horizontal(|ui| {
                    for (j, name) in row.1.iter().enumerate() {
                        let i = row.0 * 6 + j;
                        if small_chip_tip(ui, name, sc == i, accent, "The scale the spiders tune and snap to") {
                            set(acc, P::ScScale, i as f32);
                        }
                    }
                });
            }
            if let Some(snap) = s.snap {
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    let on = value(acc, snap) >= 0.5;
                    if small_chip_tip(ui, "Snap offsets", on, accent, "Round each repeat's pitch offset to an interval of the scale") {
                        set(acc, snap, if on { 0.0 } else { 1.0 });
                    }
                    ui.label(egui::RichText::new("+5 st × 3 in C major: +5, +9, +14").size(9.5).color(theme::DIM));
                });
            }
        });
        ui.spacing_mut().item_spacing.x = 0.0;
        knob(ui, acc, s.tune, accent, 64.0);
    });
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(theme::spaced(text, 9.0, theme::DIM, 1.5));
}

/// One fragment setting: its name, Fixed | Random, and one or two knobs.
fn range_cell(ui: &mut egui::Ui, acc: &impl ParamAccess, label: &str, min: P, max: P, tip: &str, accent: Color32) {
    let fixed = is_fixed(&|p| value(acc, p), min, max);
    ui.horizontal_top(|ui| {
        ui.set_min_width(262.0);
        ui.vertical(|ui| {
            ui.set_width(92.0);
            ui.label(egui::RichText::new(label).size(11.0).strong().color(theme::TEXT)).on_hover_text(tip);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if small_chip_tip(ui, "Fixed", fixed, accent, "One value every time") && !fixed {
                    set_fixed(acc, min, max);
                }
                if small_chip_tip(ui, "Rand", !fixed, accent, "A random value between Min and Max, drawn for each fragment") && fixed {
                    set_random(acc, min, max);
                }
            });
            range_bar(ui, acc, min, max, accent);
        });
        ui.spacing_mut().item_spacing.x = 0.0;
        if fixed {
            pair_knob(ui, acc, min, Some(max), "Value", accent);
        } else {
            pair_knob(ui, acc, min, None, "Min", accent);
            pair_knob(ui, acc, max, None, "Max", accent);
        }
    });
}

/// A knob for `p`; with `also`, it writes both ends of the pair.
fn pair_knob(ui: &mut egui::Ui, acc: &impl ParamAccess, p: P, also: Option<P>, label: &str, accent: Color32) {
    let i = specs::index(p);
    let spec = &SPECS[i];
    let center = (spec.min < 0.0 && spec.max > 0.0).then(|| specs::to_norm(spec, 0.0));
    let text = acc.display(i);
    let ev = Knob { norm: acc.norm(i), default: acc.default_norm(i), center, label, value_text: &text, accent, diameter: 34.0, cell_width: 56.0 }.show(ui);
    let j = also.map(specs::index);
    if ev.started {
        acc.begin(i);
        if let Some(j) = j {
            acc.begin(j);
        }
    }
    if let Some(v) = ev.value {
        acc.set_norm(i, v);
        if let Some(j) = j {
            acc.set_norm(j, v);
        }
    }
    if ev.stopped {
        acc.end(i);
        if let Some(j) = j {
            acc.end(j);
        }
    }
}

/// Where the range sits within the parameter's span.
fn range_bar(ui: &mut egui::Ui, acc: &impl ParamAccess, min: P, max: P, accent: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(84.0, 6.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(3), theme::TRACK);
    let (a, b) = (acc.norm(specs::index(min)), acc.norm(specs::index(max)));
    let (a, b) = (a.min(b), a.max(b));
    let x0 = r.left() + a * r.width();
    let x1 = (r.left() + b * r.width()).max(x0 + 3.0);
    p.rect_filled(Rect::from_min_max(pos2(x0 - 1.5, r.top()), pos2(x1 + 1.5, r.bottom())), CornerRadius::same(3), accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_summaries_read_the_defaults() {
        let s = summary(&GRANULAR, |p| specs::spec(p).default);
        assert_eq!(s, ["2–4 arms · 60ms × 6st", "×3 every 250ms · +0st"]);
        let f = summary(&FREEZE, |p| specs::spec(p).default);
        assert_eq!(f, ["1–3 arms · 4st · 6s", "Max · 120ms"]);
    }

    #[test]
    fn the_summaries_show_ranges_and_the_key() {
        let v = |p| match p {
            P::GrArmsMin | P::GrArmsMax | P::FzArmsMin | P::FzArmsMax => 1.0,
            P::GrDistMin => 40.0,
            P::GrDistMax => 400.0,
            P::GrOffsetMin | P::GrOffsetMax => 5.0,
            P::FzTune => 0.5,
            P::FzDecay => 0.5,
            P::FzBlend => 0.0,
            P::ScRoot => 9.0,
            P::ScScale => 2.0,
            p => specs::spec(p).default,
        };
        assert_eq!(summary(&GRANULAR, v), ["1 arm · 60ms × 6st", "×3 every 40–400ms · +5st"]);
        assert_eq!(summary(&FREEZE, v), ["1 arm · 4st · 0.5s", "A Minor 50%"]);
        let reach = |p| match p {
            P::GrReachMin => 1000.0,
            P::GrReachMax => 2500.0,
            p => specs::spec(p).default,
        };
        assert_eq!(summary(&GRANULAR, reach)[0], "2–4 arms · 60ms × 6st · 1–2.5s back");
        let snapped = |p| if p == P::GrSnap { 1.0 } else { v(p) };
        assert_eq!(summary(&GRANULAR, snapped)[1], "×3 · +5st · A Minor");
    }

    #[test]
    fn every_spider_param_is_in_its_list_once() {
        for s in SPIDERS {
            let mut listed: Vec<P> = s.knobs.iter().chain(s.blur).copied().chain([s.on, s.blend, s.tune]).chain(s.snap).collect();
            listed.extend(s.ranges.iter().flat_map(|r| [r.1, r.2]));
            listed.sort_by_key(|&p| specs::index(p));
            let mut params = s.params.to_vec();
            params.sort_by_key(|&p| specs::index(p));
            assert_eq!(listed, params, "{}", s.title);
        }
    }

    #[test]
    fn reset_restores_the_defaults_but_keeps_power_and_key() {
        for s in SPIDERS {
            let acc = Store::new();
            for &p in s.params.iter().chain(KEY_PARAMS) {
                let i = specs::index(p);
                acc.set_norm(i, if acc.norm(i) > 0.5 { 0.0 } else { 1.0 });
            }
            let (on, key) = (acc.get(s.on), KEY_PARAMS.iter().map(|&p| acc.get(p)).collect::<Vec<_>>());
            reset(&acc, s);
            assert_eq!(acc.get(s.on), on, "{}: power kept", s.title);
            assert_eq!(KEY_PARAMS.iter().map(|&p| acc.get(p)).collect::<Vec<_>>(), key, "{}: key kept", s.title);
            for &p in s.params.iter().filter(|&&p| p != s.on) {
                assert_eq!(acc.get(p), specs::spec(p).default, "{}: {p:?}", s.title);
            }
        }
    }

    /// Plain parameter storage.
    struct Store(RefCell<Vec<f32>>);
    impl Store {
        fn new() -> Self {
            Self(RefCell::new(SPECS.iter().map(|s| specs::to_norm(s, s.default)).collect()))
        }
        fn get(&self, p: P) -> f32 {
            value(self, p)
        }
    }
    #[rustfmt::skip]
    impl ParamAccess for Store {
        fn norm(&self, i: usize) -> f32 { self.0.borrow()[i] }
        fn default_norm(&self, i: usize) -> f32 { specs::to_norm(&SPECS[i], SPECS[i].default) }
        fn display(&self, _: usize) -> String { String::new() }
        fn begin(&self, _: usize) {}
        fn set_norm(&self, i: usize, v: f32) { self.0.borrow_mut()[i] = v }
        fn end(&self, _: usize) {}
        fn fft_index(&self) -> usize { 1 }
        fn set_fft_index(&self, _: usize) {}
        fn blend_sum(&self) -> bool { false }
        fn set_blend_sum(&self, _: bool) {}
        fn triggers(&self) -> &crate::engine::Triggers { unimplemented!() }
        fn input_mode(&self) -> crate::engine::InputMode { Default::default() }
        fn set_input_mode(&self, _: crate::engine::InputMode) {}
        fn chain(&self) -> spectral_core::ChainOrder { Default::default() }
        fn set_chain(&self, _: spectral_core::ChainOrder) {}
    }

    #[test]
    fn fixed_and_random_write_min_and_max() {
        let s = Store::new();
        // width: fixed 60 → random 60–120 → fixed 60
        set_random(&s, P::GrWidthMin, P::GrWidthMax);
        assert!((s.get(P::GrWidthMin) - 60.0).abs() < 0.01 && (s.get(P::GrWidthMax) - 120.0).abs() < 0.01);
        set_fixed(&s, P::GrWidthMin, P::GrWidthMax);
        assert!((s.get(P::GrWidthMax) - 60.0).abs() < 0.01);
        // arms at the top of the range spread downwards
        set(&s, P::GrArmsMin, 8.0);
        set_fixed(&s, P::GrArmsMin, P::GrArmsMax);
        set_random(&s, P::GrArmsMin, P::GrArmsMax);
        assert_eq!((s.get(P::GrArmsMin), s.get(P::GrArmsMax)), (7.0, 8.0));
        // offset spreads by a quarter of its span
        set_random(&s, P::GrOffsetMin, P::GrOffsetMax);
        assert_eq!((s.get(P::GrOffsetMin), s.get(P::GrOffsetMax)), (0.0, 12.0));
        assert!(!is_fixed(&|p| s.get(p), P::GrOffsetMin, P::GrOffsetMax));
    }
}
