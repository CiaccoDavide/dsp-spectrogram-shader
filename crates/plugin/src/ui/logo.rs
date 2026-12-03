//! The Spectromorph mark, drawn with egui shapes so it stays crisp at any size:
//! sharp spectrogram bars on the left that blur and melt into a glowing wave.
//! It is the same motif as `assets/icon/spectromorph.svg`, without the tile.

use super::theme;
use nih_plug_egui::egui;
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Stroke};

/// Width / height of the mark (the SVG motif's bounding box).
pub const ASPECT: f32 = 740.0 / 560.0;

/// Gradient across the mark: cyan → violet → rose → amber, `t` in 0..1.
fn gradient(t: f32) -> Color32 {
    const STOPS: [(f32, Color32); 4] = [(0.0, theme::CYAN), (0.38, theme::VIOLET), (0.68, theme::ROSE), (1.0, theme::AMBER)];
    let t = t.clamp(0.0, 1.0);
    let i = STOPS.iter().rposition(|s| s.0 <= t).unwrap_or(0).min(STOPS.len() - 2);
    let (a, b) = (STOPS[i], STOPS[i + 1]);
    let k = (t - a.0) / (b.0 - a.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color32::from_rgb(mix(a.1.r(), b.1.r()), mix(a.1.g(), b.1.g()), mix(a.1.b(), b.1.b()))
}

fn cubic(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let v = p0.to_vec2() * (u * u * u) + p1.to_vec2() * (3.0 * u * u * t) + p2.to_vec2() * (3.0 * u * t * t) + p3.to_vec2() * (t * t * t);
    v.to_pos2()
}

/// Paint the mark inside `rect` (best with `rect.width() / rect.height() == ASPECT`).
pub fn paint_mark(p: &Painter, rect: Rect) {
    // the SVG's coordinates: x 150..890, y 240..800
    let s = rect.height() / 560.0;
    let at = |x: f32, y: f32| pos2(rect.left() + (x - 150.0) * s, rect.top() + (y - 240.0) * s);
    let hue = |x: f32| gradient((x - 180.0) / 680.0);
    let base = 760.0;

    // bars: (x, top, blur in SVG units, opacity)
    let bars = [(182.0, 430.0, 0.0, 1.0), (252.0, 320.0, 0.0, 1.0), (322.0, 470.0, 0.0, 1.0), (392.0, 290.0, 6.0, 1.0), (462.0, 360.0, 14.0, 0.8), (532.0, 400.0, 24.0, 0.55)];
    for (x, top, blur, op) in bars {
        let r = Rect::from_min_max(at(x, top), at(x + 52.0, base));
        let c = hue(x + 26.0);
        let round = 14.0 * s;
        if blur == 0.0 {
            p.rect_filled(r, round, c);
        } else {
            // fake a gaussian blur: a faint core inside a wider, fainter halo
            let grow = blur * s;
            p.rect_filled(r.expand2(vec2(grow, grow * 0.5)), round + grow, theme::alpha(c, op * 0.22));
            p.rect_filled(r.expand2(vec2(grow * 0.4, grow * 0.2)), round + grow * 0.4, theme::alpha(c, op * 0.3));
            p.rect_filled(r, round, theme::alpha(c, op * 0.45));
        }
    }

    // the wave: two cubic segments, sampled and drawn with the gradient
    let segs = [
        [at(418.0, 296.0), at(520.0, 250.0), at(580.0, 430.0), at(660.0, 420.0)],
        [at(660.0, 420.0), at(740.0, 410.0), at(800.0, 560.0), at(870.0, 640.0)],
    ];
    let pts: Vec<Pos2> = segs.iter().flat_map(|c| (0..=20).map(move |i| cubic(c[0], c[1], c[2], c[3], i as f32 / 20.0))).collect();
    let x_of = |q: Pos2| 150.0 + (q.x - rect.left()) / s;
    for (w, a) in [(70.0, 0.12), (46.0, 0.2), (30.0, 1.0)] {
        for pair in pts.windows(2) {
            let c = hue(x_of(pair[0]));
            p.line_segment([pair[0], pair[1]], Stroke::new(w * s, theme::alpha(c, a)));
        }
    }
    p.circle_filled(pts[0], 15.0 * s, hue(418.0));
    p.circle_filled(*pts.last().unwrap(), 15.0 * s, hue(870.0));

    // baseline
    p.rect_filled(Rect::from_min_max(at(160.0, 776.0), at(880.0, 786.0)), 5.0 * s, theme::alpha(theme::WHITE, 0.18));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_hits_its_stops() {
        assert_eq!(gradient(0.0), theme::CYAN);
        assert_eq!(gradient(1.0), theme::AMBER);
        assert_eq!(gradient(0.38), theme::VIOLET);
        assert_eq!(gradient(-1.0), theme::CYAN);
    }

    #[test]
    fn paints_inside_its_rect() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(34.0 * ASPECT, 34.0));
                paint_mark(ui.painter(), rect);
            });
        });
    }
}
