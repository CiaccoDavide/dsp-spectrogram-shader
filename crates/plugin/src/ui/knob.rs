//! A rotary knob painted from scratch: a 270° track, a glowing value arc in
//! the module's accent colour, and a pointer.
//!
//! Interaction: drag vertically to turn (Shift for fine control), double-click
//! to reset, scroll to nudge.

use super::theme::{self, alpha};
use nih_plug_egui::egui::{self, pos2, vec2, Color32, Pos2, Sense, Shape, Stroke};
use std::f32::consts::PI;

/// Where the arc starts (down-left) and how far it sweeps (270°).
pub const START: f32 = 0.75 * PI;
pub const SWEEP: f32 = 1.5 * PI;
/// Pixels of vertical drag for a full turn (×5 with Shift).
pub const DRAG_PIXELS: f32 = 180.0;

#[derive(Default, Debug, Clone, Copy)]
pub struct KnobEvent {
    /// Begin an edit gesture (for host automation).
    pub started: bool,
    /// The new normalized value, if it changed.
    pub value: Option<f32>,
    /// End the edit gesture.
    pub stopped: bool,
}

pub struct Knob<'a> {
    pub norm: f32,
    pub default: f32,
    /// Normalized position of zero for bipolar parameters, where the arc starts.
    pub center: Option<f32>,
    pub label: &'a str,
    pub value_text: &'a str,
    pub accent: Color32,
    pub diameter: f32,
    pub cell_width: f32,
}

/// Angle on screen for a normalized value.
pub fn angle(norm: f32) -> f32 {
    START + norm.clamp(0.0, 1.0) * SWEEP
}

/// New normalized value after a vertical drag of `dy` pixels (negative = up = more).
pub fn drag_to(norm: f32, dy: f32, fine: bool) -> f32 {
    let scale = if fine { DRAG_PIXELS * 5.0 } else { DRAG_PIXELS };
    (norm - dy / scale).clamp(0.0, 1.0)
}

fn arc_points(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let (a0, a1) = if a0 <= a1 { (a0, a1) } else { (a1, a0) };
    let steps = (((a1 - a0) / SWEEP) * 64.0).ceil().max(2.0) as usize;
    (0..=steps)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / steps as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect()
}

impl Knob<'_> {
    pub fn show(self, ui: &mut egui::Ui) -> KnobEvent {
        let height = self.diameter + 32.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(self.cell_width, height), Sense::click_and_drag());
        let mut ev = KnobEvent::default();
        let fine = ui.input(|i| i.modifiers.shift);

        if resp.double_clicked() {
            ev = KnobEvent { started: true, value: Some(self.default), stopped: true };
        } else {
            if resp.drag_started() {
                ev.started = true;
            }
            if resp.dragged() {
                let v = drag_to(self.norm, resp.drag_delta().y, fine);
                if v != self.norm {
                    ev.value = Some(v);
                }
            }
            if resp.drag_stopped() {
                ev.stopped = true;
            }
            if resp.hovered() && !resp.dragged() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0 {
                    let step = if fine { 0.0004 } else { 0.002 };
                    ev = KnobEvent {
                        started: true,
                        value: Some((self.norm + scroll * step).clamp(0.0, 1.0)),
                        stopped: true,
                    };
                }
            }
        }
        let active = resp.hovered() || resp.dragged();
        let shown = ev.value.unwrap_or(self.norm);

        let painter = ui.painter_at(rect.expand(6.0));
        let c = pos2(rect.center().x, rect.top() + self.diameter / 2.0 + 2.0);
        let r = self.diameter / 2.0;

        // body: a soft drop shadow, a rim and a slightly lit face
        painter.circle_filled(c + vec2(0.0, 2.0), r * 0.80, alpha(Color32::BLACK, 0.5));
        painter.circle_filled(c, r * 0.78, theme::KNOB_RIM);
        painter.circle_filled(c, r * 0.72, theme::KNOB_BODY);
        painter.circle_filled(c - vec2(0.0, r * 0.12), r * 0.52, alpha(Color32::WHITE, 0.025));

        // track
        painter.add(Shape::line(arc_points(c, r, START, START + SWEEP), Stroke::new(3.0_f32, theme::TRACK)));

        // value arc, drawn over a soft wide glow
        let from = angle(self.center.unwrap_or(0.0));
        let to = angle(shown);
        if (to - from).abs() > 1e-3 {
            let glow = if active { 0.28 } else { 0.16 };
            painter.add(Shape::line(arc_points(c, r, from, to), Stroke::new(9.0_f32, alpha(self.accent, glow * 0.5))));
            painter.add(Shape::line(arc_points(c, r, from, to), Stroke::new(5.0_f32, alpha(self.accent, glow))));
            painter.add(Shape::line(arc_points(c, r, from, to), Stroke::new(2.5_f32, self.accent)));
        }
        let tip = c + vec2(to.cos(), to.sin()) * r;
        painter.circle_filled(tip, 3.2, self.accent);
        painter.circle_filled(tip, 6.0, alpha(self.accent, 0.18));

        // pointer
        let dir = vec2(to.cos(), to.sin());
        painter.line_segment([c + dir * r * 0.22, c + dir * r * 0.62], Stroke::new(2.0_f32, theme::TEXT));

        // label, then value
        let label = painter.layout_job(theme::spaced(self.label, 9.5, theme::MUTED, 0.8));
        let ly = rect.top() + self.diameter + 6.0;
        painter.galley(pos2(rect.center().x - label.size().x / 2.0, ly), label, theme::MUTED);
        let vcol = if active { self.accent } else { theme::DIM };
        painter.text(
            pos2(rect.center().x, ly + 14.0),
            egui::Align2::CENTER_TOP,
            self.value_text,
            theme::mono(10.0),
            vcol,
        );

        if active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        ev
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_span_270_degrees_clockwise_from_down_left() {
        assert!((angle(0.0) - 0.75 * PI).abs() < 1e-6);
        assert!((angle(1.0) - 2.25 * PI).abs() < 1e-6);
        assert!((angle(0.5) - 1.5 * PI).abs() < 1e-6); // straight up
        assert_eq!(angle(2.0), angle(1.0));
    }

    #[test]
    fn dragging_up_increases_and_clamps() {
        assert!((drag_to(0.5, -DRAG_PIXELS / 2.0, false) - 1.0).abs() < 1e-6);
        assert_eq!(drag_to(0.9, -1000.0, false), 1.0);
        assert_eq!(drag_to(0.1, 1000.0, false), 0.0);
        // shift is 5x finer
        let coarse = drag_to(0.5, -10.0, false) - 0.5;
        let fine = drag_to(0.5, -10.0, true) - 0.5;
        assert!((coarse / fine - 5.0).abs() < 1e-3);
    }
}
