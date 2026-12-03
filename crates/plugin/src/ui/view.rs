//! The spectrogram is the artwork: a large wet "hero" image and a smaller input strip.
//!
//! History is kept as dB values, not pixels, so switching palette recolours the
//! whole image straight away.

use super::theme::{self, alpha};
use crate::engine::{Column, FrozenSlot, COLUMN_SECONDS, ROWS, VIEW_MAX_HZ, VIEW_MIN_HZ};
use spectral_core::SpiderTrace;
use nih_plug_egui::egui::{
    self, epaint::RectShape, pos2, Color32, ColorImage, CornerRadius, Rect, Stroke, StrokeKind, TextureHandle,
    TextureOptions,
};

pub const HISTORY: usize = 480;
/// Detections a spider keeps on screen at most.
const MAX_DETS: usize = 128;
/// Lines from the orb, at most, per spider (newest first).
const MAX_LINES: usize = 48;
/// A line fades out over this long, in seconds (its box stays until it scrolls off).
const LINE_SECONDS: f32 = 2.5;
/// A new box draws brighter for this long, in seconds: the detector "locking on".
const LOCK_SECONDS: f32 = 0.15;
/// The orb's ping ring after each grab, in seconds.
const PING_SECONDS: f32 = 0.6;
pub const DB_FLOOR: f32 = -96.0;
/// Gap between snapshot tiles.
const TILE_GAP: f32 = 5.0;
/// Widest a snapshot tile gets when there are only a few.
const TILE_MAX_W: f32 = 34.0;

/// Frequencies labelled in the gutter. The bold ones also get a grid line.
const FREQ_LABELS: [(f32, &str, bool); 8] = [
    (50.0, "50", false),
    (100.0, "100", true),
    (200.0, "200", false),
    (500.0, "500", false),
    (1000.0, "1k", true),
    (2000.0, "2k", false),
    (5000.0, "5k", false),
    (10_000.0, "10k", true),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Palette {
    Magma,
    Aurora,
    Ember,
}

impl Palette {
    pub const ALL: [Palette; 3] = [Palette::Magma, Palette::Aurora, Palette::Ember];

    pub fn name(self) -> &'static str {
        match self {
            Palette::Magma => "Magma",
            Palette::Aurora => "Aurora",
            Palette::Ember => "Ember",
        }
    }

    fn stops(self) -> &'static [(f32, [f32; 3])] {
        match self {
            Palette::Magma => &[
                (0.00, [0.02, 0.01, 0.05]),
                (0.35, [0.23, 0.06, 0.44]),
                (0.60, [0.71, 0.21, 0.48]),
                (0.82, [0.98, 0.53, 0.38]),
                (1.00, [0.99, 0.99, 0.75]),
            ],
            Palette::Aurora => &[
                (0.00, [0.02, 0.02, 0.06]),
                (0.30, [0.10, 0.10, 0.35]),
                (0.55, [0.20, 0.45, 0.75]),
                (0.78, [0.30, 0.90, 0.75]),
                (1.00, [0.92, 1.00, 0.90]),
            ],
            Palette::Ember => &[
                (0.00, [0.03, 0.01, 0.01]),
                (0.35, [0.35, 0.04, 0.05]),
                (0.62, [0.85, 0.30, 0.05]),
                (0.85, [1.00, 0.72, 0.25]),
                (1.00, [1.00, 0.97, 0.85]),
            ],
        }
    }

    /// 256-entry lookup table.
    pub fn lut(self) -> [Color32; 256] {
        let stops = self.stops();
        let mut lut = [Color32::BLACK; 256];
        for (i, c) in lut.iter_mut().enumerate() {
            let t = i as f32 / 255.0;
            let j = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len() - 1).max(1);
            let (t0, c0) = stops[j - 1];
            let (t1, c1) = stops[j];
            let f = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            let ch = |k: usize| ((c0[k] + (c1[k] - c0[k]) * f) * 255.0).round() as u8;
            *c = Color32::from_rgb(ch(0), ch(1), ch(2));
        }
        lut
    }
}

pub fn db_to_index(db: f32) -> usize {
    (((db - DB_FLOOR) / -DB_FLOOR).clamp(0.0, 1.0) * 255.0) as usize
}

/// Vertical position (0 = bottom, 1 = top) of a frequency on the log axis.
pub fn freq_to_y(hz: f32) -> f32 {
    (hz / VIEW_MIN_HZ).ln() / (VIEW_MAX_HZ / VIEW_MIN_HZ).ln()
}

struct Layer {
    hist: Vec<f32>,
    img: ColorImage,
    tex: Option<TextureHandle>,
}

impl Layer {
    fn new() -> Self {
        Self {
            hist: vec![DB_FLOOR; HISTORY * ROWS],
            img: ColorImage::new([HISTORY, ROWS], Color32::BLACK),
            tex: None,
        }
    }

    fn render(&mut self, head: usize, lut: &[Color32; 256], ctx: &egui::Context, name: &str) -> egui::TextureId {
        for x in 0..HISTORY {
            let src = &self.hist[((head + x) % HISTORY) * ROWS..][..ROWS];
            for (r, &db) in src.iter().enumerate() {
                self.img.pixels[(ROWS - 1 - r) * HISTORY + x] = lut[db_to_index(db)];
            }
        }
        match &mut self.tex {
            Some(t) => t.set(self.img.clone(), TextureOptions::LINEAR),
            None => self.tex = Some(ctx.load_texture(name, self.img.clone(), TextureOptions::LINEAR)),
        }
        self.tex.as_ref().unwrap().id()
    }
}

pub struct SpectrogramView {
    input: Layer,
    output: Layer,
    /// Next column to write. The oldest column is at `head`.
    head: usize,
    palette: Palette,
    lut: [Color32; 256],
    /// One small texture per frozen snapshot, keyed by capture age and palette.
    tiles: Vec<(u64, Palette, TextureHandle)>,
    /// Where the pointer is over the hero, as a 0..1 height (0 = bottom), so the
    /// frozen tiles can show the same frequency.
    hover_y: Option<f32>,
    /// The latest trace of the granular spider and of Auto Freeze.
    spiders: [SpiderTrace; 2],
    /// What each spider took and placed that is still on screen.
    dets: [Vec<Det>; 2],
    /// Columns pushed so far: the right edge of the newest column, in column units.
    col_no: u64,
    /// Opacity of the spiders' drawing (0 hides it).
    pub overlay: f32,
    /// Tag the spiders' boxes (notes, offsets, delays).
    pub tags: bool,
    /// How many columns the wet picture waits so it scrolls with what you hear: a column
    /// is computed one wet delay (the Pre-delay) before its sound comes out.
    lag: f32,
}

impl Default for SpectrogramView {
    fn default() -> Self {
        Self {
            input: Layer::new(),
            output: Layer::new(),
            head: 0,
            palette: Palette::Magma,
            lut: Palette::Magma.lut(),
            tiles: Vec::new(),
            hover_y: None,
            spiders: [SpiderTrace::default(); 2],
            dets: [Vec::with_capacity(MAX_DETS), Vec::with_capacity(MAX_DETS)],
            col_no: 0,
            overlay: 1.0,
            tags: false,
            lag: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DetKind {
    /// An area a spider took (solid).
    Source,
    /// A copy the granular spider placed (dotted).
    Replica,
}

/// One box on the hero, in image columns and Hz.
#[derive(Clone, Copy, Debug)]
struct Det {
    kind: DetKind,
    id: u32,
    rep: u8,
    /// Right edge, in column units (the newest column's right edge is `col_no`).
    end: f64,
    cols: f32,
    hz_lo: f32,
    hz_hi: f32,
    shift_st: f32,
    /// The column it was first seen in.
    born: u64,
    /// The arm found no free fragment slot.
    lost: bool,
}

impl Det {
    /// What the box is: which grab and arm took it (`12b` = grab 12, arm b) and, for
    /// an area taken, the notes it spans; for a copy, which repeat it is, its pitch
    /// offset and how long after its source it lands.
    fn tag(&self, dets: &[Det]) -> String {
        let who = arm_name(self.id);
        match (self.kind, self.lost) {
            (DetKind::Source, true) => format!("{who}  lost"),
            (DetKind::Source, false) => format!("{who}  {}–{}", note_name(self.hz_lo), note_name(self.hz_hi)),
            (DetKind::Replica, _) => {
                let mut t = format!("{who}·{}", self.rep);
                if self.shift_st.abs() >= 0.05 {
                    t += &format!("  {:+.0}st", self.shift_st);
                }
                if let Some(src) = dets.iter().find(|d| d.kind == DetKind::Source && d.id == self.id) {
                    let ms = ((self.end - self.cols as f64) - (src.end - src.cols as f64)) * COLUMN_SECONDS as f64 * 1000.0;
                    t += &format!("  +{:.0}ms", ms.max(0.0));
                }
                t
            }
        }
    }
}

/// `12b`: the grab number and the arm's letter.
fn arm_name(id: u32) -> String {
    let arm = (id % spectral_core::spider::MAX_ARMS as u32) as u8;
    format!("{}{}", id / spectral_core::spider::MAX_ARMS as u32 % 1000, (b'a' + arm) as char)
}

/// The nearest note to `hz`: "E5", "G#3".
fn note_name(hz: f32) -> String {
    let n = spectral_core::scale::hz_to_midi(hz.max(1.0)).round() as i32;
    format!("{}{}", spectral_core::scale::ROOTS[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}

/// Where spider `which`'s orb hovers at `time`: drifting on its own, slowly and without
/// repeating, through the top-right part of the image.
fn hover(rect: Rect, which: usize, time: f32) -> egui::Pos2 {
    let (a, b) = if which == 0 { (0.0, 1.7) } else { (2.9, 4.3) };
    let wave = |t: f32, f1: f32, f2: f32, ph: f32| 0.5 + 0.3 * (t * f1 + ph).sin() + 0.2 * (t * f2 + ph * 1.7).sin();
    let u = wave(time, 0.131, 0.317, a);
    let v = wave(time, 0.173, 0.241, b);
    let area = Rect::from_min_max(pos2(rect.right() - 0.3 * rect.width(), rect.top() + 14.0), pos2(rect.right() - 14.0, rect.top() + 0.4 * rect.height()));
    pos2(area.left() + u * area.width(), area.top() + v * area.height())
}

/// Record what spider trace `t` took and placed in the column ending at `col_no`, and drop
/// boxes that have scrolled off the image.
fn track(dets: &mut Vec<Det>, t: &SpiderTrace, col_no: u64, freeze: bool) {
    if !t.on {
        dets.clear();
        return;
    }
    dets.retain(|d| (col_no as f64 - d.end) < HISTORY as f64 + 1.0);
    fn add(dets: &mut Vec<Det>, d: Det) {
        if dets.len() >= MAX_DETS {
            dets.remove(0);
        }
        dets.push(d);
    }
    let col = COLUMN_SECONDS as f64;
    for a in &t.arms[..t.arm_count as usize] {
        if a.captured && !dets.iter().any(|d| d.kind == DetKind::Source && d.id == a.id) {
            // the area ends `reach_s` before the grab, which was `age_s` before this column's end
            let end = col_no as f64 - (a.age_s + a.reach_s) as f64 / col;
            if col_no as f64 - end >= HISTORY as f64 {
                // already off screen (the arm stays in the trace until the next grab)
                continue;
            }
            add(dets, Det { kind: DetKind::Source, id: a.id, rep: 0, end, cols: a.width_s / COLUMN_SECONDS, hz_lo: a.hz_lo, hz_hi: a.hz_hi, shift_st: 0.0, born: col_no, lost: !a.active });
        }
    }
    if freeze {
        // held bands are drawn from the latest trace
        return;
    }
    for pl in &t.placed[..t.placed_count as usize] {
        if !dets.iter().any(|d| d.kind == DetKind::Replica && d.id == pl.id && d.rep == pl.rep) {
            // announced when scheduled: its copied area starts `lead_s` from this column,
            // usually still off the right edge, and scrolls in with the sound
            let start = (col_no - 1) as f64 + pl.lead_s as f64 / col;
            let cols = pl.width_s / COLUMN_SECONDS;
            add(dets, Det { kind: DetKind::Replica, id: pl.id, rep: pl.rep, end: start + cols as f64, cols, hz_lo: pl.hz_lo, hz_hi: pl.hz_hi, shift_st: pl.shift_st, born: col_no, lost: false });
        }
    }
}

/// Bright L-shaped brackets on a box's four corners.
fn corner_ticks(p: &egui::Painter, r: Rect, stroke: Stroke) {
    let l = 5.0f32.min(r.width() / 2.0).min(r.height() / 2.0);
    for (corner, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
        p.line_segment([corner, corner + egui::vec2(dx * l, 0.0)], stroke);
        p.line_segment([corner, corner + egui::vec2(0.0, dy * l)], stroke);
    }
}

/// Text for a frequency: "840 Hz", "1.25 kHz".
pub fn format_hz(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

/// Frequency at a 0..1 height on the log axis (inverse of [`freq_to_y`]).
pub fn y_to_freq(y: f32) -> f32 {
    VIEW_MIN_HZ * (VIEW_MAX_HZ / VIEW_MIN_HZ).powf(y.clamp(0.0, 1.0))
}

/// Left edges and width of `n` snapshot tiles centred in `width`.
pub fn tile_layout(width: f32, n: usize) -> (f32, f32) {
    let n = n.max(1) as f32;
    let w = ((width - TILE_GAP * (n - 1.0)) / n).clamp(4.0, TILE_MAX_W);
    let used = w * n + TILE_GAP * (n - 1.0);
    ((width - used) / 2.0, w)
}

impl SpectrogramView {
    pub fn push(&mut self, col: &Column) {
        let at = self.head * ROWS;
        self.input.hist[at..at + ROWS].copy_from_slice(&col.input);
        self.output.hist[at..at + ROWS].copy_from_slice(&col.output);
        self.col_no += 1;
        for (which, t) in [col.spider, col.freezer].into_iter().enumerate() {
            self.spiders[which] = t;
            track(&mut self.dets[which], &t, self.col_no, which == 1);
        }
        self.head = (self.head + 1) % HISTORY;
    }

    /// The wet delay in ms: the hero then shows each column when you hear it. The lag
    /// glides toward a new delay, so turning Pre-delay doesn't jump the picture.
    pub fn set_wet_delay(&mut self, ms: f32) {
        let target = (ms / 1000.0 / COLUMN_SECONDS).clamp(0.0, HISTORY as f32 / 2.0);
        self.lag = if (target - self.lag).abs() < 0.05 { target } else { self.lag + (target - self.lag) * 0.2 };
    }

    pub fn palette(&self) -> Palette {
        self.palette
    }

    pub fn set_palette(&mut self, p: Palette) {
        if p != self.palette {
            self.palette = p;
            self.lut = p.lut();
        }
    }

    /// A bright colour from the current palette, used as the spectrogram's accent.
    pub fn accent(&self) -> Color32 {
        self.lut[210]
    }

    /// The palette as a small horizontal gradient (a dB legend).
    pub fn paint_legend(&self, p: &egui::Painter, rect: Rect) {
        let mut mesh = egui::Mesh::default();
        let steps = 16;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let x = rect.left() + t * rect.width();
            let c = self.lut[(t * 255.0) as usize];
            mesh.colored_vertex(pos2(x, rect.top()), c);
            mesh.colored_vertex(pos2(x, rect.bottom()), c);
            if i > 0 {
                let k = 2 * i as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(mesh);
        p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0_f32, theme::CARD_BORDER), StrokeKind::Outside);
    }

    /// The wet image with its frequency gutter (labels right-aligned at `gutter_right`)
    /// and a hover readout.
    pub fn paint_hero(&mut self, ui: &egui::Ui, rect: Rect, gutter_right: f32) {
        let ctx = ui.ctx().clone();
        let tex = self.output.render(self.head, &self.lut, &ctx, "spectro-out");
        self.paint_image(ui, rect, tex, self.lag);
        let p = ui.painter();
        for (hz, label, line) in FREQ_LABELS {
            let y = rect.bottom() - freq_to_y(hz) * rect.height();
            let a = if line { 0.08 } else { 0.035 };
            p.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0_f32, alpha(Color32::WHITE, a)));
            p.text(pos2(gutter_right, y), egui::Align2::RIGHT_CENTER, label, theme::mono(9.0), if line { theme::MUTED } else { theme::DIM });
        }
        let time = ui.input(|i| i.time) as f32;
        self.paint_spider(&p.with_clip_rect(rect), rect, 1, time);
        self.paint_spider(&p.with_clip_rect(rect), rect, 0, time);

        self.hover_y = None;
        let Some(pos) = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p)) else { return };
        let fy = (rect.bottom() - pos.y) / rect.height();
        let fx = (pos.x - rect.left()) / rect.width();
        self.hover_y = Some(fy);
        // the picture is shifted right by the lag, so the column under the pointer is older
        let x = fx * HISTORY as f32 - self.lag;
        let row = ((fy * ROWS as f32) as usize).min(ROWS - 1);
        let db = if x < 0.0 { DB_FLOOR } else { self.output.hist[(self.head + (x as usize).min(HISTORY - 1)) % HISTORY * ROWS + row] };
        p.line_segment([pos2(rect.left(), pos.y), pos2(rect.right(), pos.y)], Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.22)));
        p.line_segment([pos2(pos.x, rect.top()), pos2(pos.x, rect.bottom())], Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.10)));
        let text = format!("{}   {:.0} dB", format_hz(y_to_freq(fy)), db.max(DB_FLOOR));
        let galley = p.layout_no_wrap(text, theme::mono(10.0), theme::TEXT);
        let size = galley.size() + egui::vec2(14.0, 8.0);
        // keep the label inside the image, on the side away from the pointer
        let mut at = pos + egui::vec2(12.0, -size.y - 8.0);
        if at.x + size.x > rect.right() - 6.0 {
            at.x = pos.x - size.x - 12.0;
        }
        at.y = at.y.max(rect.top() + 6.0);
        let pill = Rect::from_min_size(at, size);
        p.rect_filled(pill, CornerRadius::same(6), alpha(theme::BG, 0.85));
        p.rect_stroke(pill, CornerRadius::same(6), Stroke::new(1.0_f32, alpha(self.accent(), 0.5)), StrokeKind::Inside);
        p.galley(pill.min + egui::vec2(7.0, 4.0), galley, theme::TEXT);
    }

    /// The detections spider `which` keeps (for tests).
    #[cfg(test)]
    fn detections(&self, which: usize) -> &[Det] {
        &self.dets[which]
    }

    /// A spider over the hero, drawn like a detection display: an orb at the "now"
    /// edge, a square box exactly over every area it took (solid) and every copy it
    /// placed (dotted), each tagged and tied to the orb by one straight line, and every copy to its
    /// source by another. The
    /// Auto Freeze's held bands are dotted boxes running to "now", fading with their gain.
    fn paint_spider(&self, p: &egui::Painter, rect: Rect, which: usize, time: f32) {
        let now = self.spiders[which];
        let k = self.overlay.clamp(0.0, 1.0);
        if !now.on || k <= 0.0 {
            return;
        }
        let c = if which == 0 { theme::SPIDER } else { theme::FREEZER };
        let ink = |a: f32| alpha(c, a * k);
        let col_w = rect.width() / HISTORY as f32;
        // shifted right by the lag, like the image: what was just computed is not heard yet
        let now_col = self.col_no as f64 - self.lag as f64;
        let x_of = |edge: f64| rect.right() - (now_col - edge) as f32 * col_w;
        let y_of = |hz: f32| rect.bottom() - freq_to_y(hz).clamp(-0.05, 1.05) * rect.height();
        let orb = hover(rect, which, time);
        let font = theme::mono(8.0);

        // boxes and their lines, newest first so the line cap keeps the newest
        let mut lines = Vec::with_capacity(MAX_LINES);
        let mut boxes = Vec::with_capacity(self.dets[which].len() + now.held_count as usize);
        let mut links = Vec::with_capacity(self.dets[which].len());
        let rect_of = |d: &Det| Rect::from_min_max(pos2(x_of(d.end - d.cols as f64), y_of(d.hz_hi)), pos2(x_of(d.end), y_of(d.hz_lo)));
        for d in self.dets[which].iter().rev() {
            let r = rect_of(d);
            let age = (self.col_no as f64 - d.born as f64) as f32 * COLUMN_SECONDS;
            let fade = 1.0 - (self.col_no as f64 - d.end) as f32 / HISTORY as f32;
            // the lock-on flash comes as the box enters the image, not when it was scheduled
            let shown = (now_col - (d.born as f64).max(d.end - d.cols as f64)) as f32 * COLUMN_SECONDS;
            let lock = if (0.0..LOCK_SECONDS).contains(&shown) { 2.0 } else { 1.0 };
            let a = ((0.25 + 0.75 * fade.clamp(0.0, 1.0).powf(1.5)) * 0.6 * lock).min(1.0) * if d.lost { 0.45 } else { 1.0 };
            let dotted = d.kind == DetKind::Replica;
            if lines.len() < MAX_LINES && age < LINE_SECONDS && !d.lost {
                lines.push((r, dotted, 0.55 * (1.0 - age / LINE_SECONDS) * lock.min(1.5)));
            }
            if dotted {
                // each copy is also tied to the area it came from
                if let Some(src) = self.dets[which].iter().find(|s| s.kind == DetKind::Source && s.id == d.id) {
                    links.push((rect_of(src), r, 0.7 * a));
                }
            }
            boxes.push((r, dotted, a, d.tag(&self.dets[which]), d.kind == DetKind::Source));
        }
        for h in &now.held[..now.held_count as usize] {
            let x0 = rect.right() - (h.age_s / COLUMN_SECONDS - self.lag) * col_w;
            let r = Rect::from_min_max(pos2(x0, y_of(h.hz_hi)), pos2(rect.right() + self.lag * col_w, y_of(h.hz_lo)));
            let g = h.gain.clamp(0.0, 1.0).sqrt();
            let db = 20.0 * h.gain.max(1e-6).log10();
            lines.push((r, true, 0.45 * g));
            boxes.push((r, true, 0.75 * g, format!("{}  hold {}  {db:.0}dB", arm_name(h.id), note_name((h.hz_lo * h.hz_hi).sqrt())), false));
        }

        for &(r, dotted, a) in &lines {
            let end = pos2(orb.x.clamp(r.left(), r.right()), orb.y.clamp(r.top(), r.bottom()));
            if (end - orb).length() < 3.0 {
                continue;
            }
            let stroke = Stroke::new(1.0_f32, ink(a));
            if dotted {
                p.extend(egui::Shape::dashed_line(&[orb, end], stroke, 2.0, 3.0));
            } else {
                p.line_segment([orb, end], stroke);
            }
        }
        // source to copy: from the side of each box that faces the other
        for &(from, to, a) in &links {
            let (fc, tc) = (from.center(), to.center());
            let start = pos2(tc.x.clamp(from.left(), from.right()), tc.y.clamp(from.top(), from.bottom()));
            let end = pos2(fc.x.clamp(to.left(), to.right()), fc.y.clamp(to.top(), to.bottom()));
            if (end - start).length() < 2.0 {
                continue;
            }
            p.line_segment([start, end], Stroke::new(1.0_f32, ink(a)));
            p.circle_filled(start, 1.5, ink((a * 1.5).min(1.0)));
            p.circle_filled(end, 1.5, ink((a * 1.5).min(1.0)));
        }
        // newest first: a tag that would cover a newer one is left out
        let mut tags: Vec<Rect> = Vec::with_capacity(boxes.len());
        for (r, dotted, a, tag, source) in boxes {
            let stroke = Stroke::new(1.0_f32, ink(a));
            if dotted {
                let path = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                p.extend(egui::Shape::dashed_line(&path, stroke, 2.0, 3.0));
            } else {
                if source {
                    p.rect_filled(r, CornerRadius::ZERO, ink(0.04 * a / 0.6));
                }
                p.rect_stroke(r, CornerRadius::ZERO, stroke, StrokeKind::Middle);
            }
            corner_ticks(p, r, Stroke::new(1.0_f32, ink((a * 1.6).min(1.0))));
            if !self.tags {
                continue;
            }
            // the tag sits on the box's top-left corner, or just inside it at the top of the image
            let above = r.top() - 10.0 >= rect.top();
            let galley = p.layout_no_wrap(tag, font.clone(), ink((a * 1.4).min(1.0)));
            let mut at = if above { pos2(r.left(), r.top() - 1.5 - galley.size().y) } else { pos2(r.left() + 2.0, r.top() + 1.5) };
            // a box running off the left edge (an old hold) keeps its tag in view
            at.x = at.x.max(rect.left() + 3.0);
            let area = Rect::from_min_size(at, galley.size()).expand(1.0);
            if !rect.contains(area.center()) || tags.iter().any(|t| t.intersects(area)) {
                continue;
            }
            tags.push(area);
            p.galley(at, galley, c);
        }

        // the orb: a dot, a ring, crosshair ticks, and a ping at each grab
        let ring = ink(0.85);
        p.circle_filled(orb, 2.2, ink(1.0));
        p.circle_stroke(orb, 4.5, Stroke::new(1.0_f32, ring));
        for v in [egui::vec2(1.0, 0.0), egui::vec2(-1.0, 0.0), egui::vec2(0.0, 1.0), egui::vec2(0.0, -1.0)] {
            p.line_segment([orb + v * 6.5, orb + v * 10.0], Stroke::new(1.0_f32, ring));
        }
        if now.arm_count > 0 {
            let t = now.arms[0].age_s / PING_SECONDS;
            if (0.0..1.0).contains(&t) {
                p.circle_stroke(orb, 5.0 + 16.0 * t, Stroke::new(1.0_f32, ink(0.7 * (1.0 - t))));
            }
        }
    }

    /// The dry input, a smaller image under the hero.
    pub fn paint_input(&mut self, ui: &egui::Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let tex = self.input.render(self.head, &self.lut, &ctx, "spectro-in");
        // the dry input is heard at once
        self.paint_image(ui, rect, tex, 0.0);
        let p = ui.painter();
        let t = p.layout_job(theme::spaced("input", 8.5, alpha(Color32::WHITE, 0.5), 2.0));
        p.galley(pos2(rect.left() + 10.0, rect.top() + 8.0), t, Color32::WHITE);
    }

    /// Where the input strip's label ends, so controls can sit right of it.
    pub const INPUT_LABEL_W: f32 = 52.0;

    fn tile_texture(&mut self, ctx: &egui::Context, f: &FrozenSlot) -> egui::TextureId {
        if let Some(t) = self.tiles.iter().find(|t| t.0 == f.age && t.1 == self.palette) {
            return t.2.id();
        }
        let mut img = ColorImage::new([1, ROWS], Color32::BLACK);
        for (r, &db) in f.rows.iter().enumerate() {
            img.pixels[ROWS - 1 - r] = self.lut[db_to_index(db)];
        }
        let tex = ctx.load_texture(format!("snapshot-{}", f.age), img, TextureOptions::LINEAR);
        let id = tex.id();
        self.tiles.push((f.age, self.palette, tex));
        id
    }

    /// The frozen snapshots as tall tiles on the hero's frequency axis: lit while
    /// held, dimming as they fade out. Empty slots show as sockets. Returns the
    /// rectangle of every tile, in order.
    pub fn paint_tiles(&mut self, ui: &egui::Ui, rect: Rect, frozen: &[FrozenSlot], tiles: usize) -> Vec<Rect> {
        let ctx = ui.ctx().clone();
        self.tiles.retain(|t| frozen.iter().any(|f| f.age == t.0) && t.1 == self.palette);
        let p = ui.painter().clone();
        for (hz, _, line) in FREQ_LABELS {
            if line {
                let y = rect.bottom() - freq_to_y(hz) * rect.height();
                p.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.05)));
            }
        }
        let (x0, w) = tile_layout(rect.width(), tiles);
        let mut rects = Vec::with_capacity(tiles);
        for i in 0..tiles {
            let x = rect.left() + x0 + i as f32 * (w + TILE_GAP);
            let tile = Rect::from_min_max(pos2(x, rect.top()), pos2(x + w, rect.bottom()));
            rects.push(tile);
            let r = CornerRadius::same(5);
            let Some(f) = frozen.get(i) else {
                p.rect_filled(tile, r, alpha(theme::BG, 0.7));
                p.rect_stroke(tile, r, Stroke::new(1.0_f32, alpha(theme::DIM, 0.22)), StrokeKind::Inside);
                continue;
            };
            let g = f.gain.clamp(0.0, 1.0);
            let tex = self.tile_texture(&ctx, f);
            if f.muted {
                // held but silent: a dim ghost with a dashed outline
                let v = (255.0 * (0.25 + 0.15 * g)) as u8;
                p.add(RectShape::filled(tile, r, Color32::from_gray(v)).with_texture(tex, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
                p.rect_filled(tile, r, alpha(theme::BG, 0.35));
                let t = tile.shrink(0.5);
                let corners = [t.left_top(), t.right_top(), t.right_bottom(), t.left_bottom(), t.left_top()];
                p.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0_f32, alpha(theme::ICE, 0.55)), 4.0, 3.0));
                continue;
            }
            if f.active {
                for (e, a) in [(4.0, 0.06), (2.0, 0.12)] {
                    p.rect_filled(tile.expand(e), CornerRadius::same(5 + e as u8), alpha(theme::ICE, a * g));
                }
            }
            // fading tiles darken (perceptually, so the end of the fade stays visible)
            let tint = Color32::from_gray((255.0 * g.sqrt()) as u8);
            p.add(RectShape::filled(tile, r, tint).with_texture(tex, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
            let edge = if f.active { alpha(theme::ICE, 0.35 + 0.45 * g) } else { alpha(theme::DIM, 0.5 * g + 0.15) };
            p.rect_stroke(tile, r, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
        }
        if let Some(fy) = self.hover_y {
            let y = rect.bottom() - fy * rect.height();
            p.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.22)));
        }
        rects
    }

    /// The image, shifted right by `lag` columns: the newest columns wait off the right
    /// edge, and the strip they leave on the left is empty.
    fn paint_image(&self, ui: &egui::Ui, rect: Rect, tex: egui::TextureId, lag: f32) {
        let p = ui.painter();
        let r = CornerRadius::same(6);
        let frac = (lag / HISTORY as f32).clamp(0.0, 0.5);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0 - frac, 1.0));
        if frac > 0.0 {
            p.rect_filled(rect, r, self.lut[0]);
        }
        let shown = Rect::from_min_max(pos2(rect.left() + frac * rect.width(), rect.top()), rect.max);
        p.add(RectShape::filled(shown, r, Color32::WHITE).with_texture(tex, uv));
        // the "now" edge on the right, where new columns appear
        let glow = self.accent();
        let x = rect.right() - 1.5;
        let (y0, y1) = (rect.top() + 4.0, rect.bottom() - 4.0);
        p.line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(3.0_f32, alpha(glow, 0.22)));
        p.line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(1.0_f32, alpha(glow, 0.75)));
        // a soft inner vignette, then a hairline frame
        for (i, a) in [(1.0, 0.30), (3.0, 0.14)] {
            p.rect_stroke(rect.shrink(i), r, Stroke::new(2.0 * i, alpha(theme::BG, a)), StrokeKind::Inside);
        }
        p.rect_stroke(rect, r, Stroke::new(1.0_f32, theme::CARD_BORDER), StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luts_run_dark_to_bright() {
        for p in Palette::ALL {
            let lut = p.lut();
            let lum = |c: Color32| c.r() as u32 + c.g() as u32 + c.b() as u32;
            assert!(lum(lut[0]) < 40, "{p:?}");
            assert!(lum(lut[255]) > 600, "{p:?}");
            assert!(lum(lut[128]) > lum(lut[0]) && lum(lut[255]) > lum(lut[128]));
        }
    }

    #[test]
    fn db_and_frequency_mapping() {
        assert_eq!(db_to_index(DB_FLOOR), 0);
        assert_eq!(db_to_index(0.0), 255);
        assert_eq!(db_to_index(20.0), 255);
        assert!(freq_to_y(VIEW_MIN_HZ).abs() < 1e-6);
        assert!((freq_to_y(VIEW_MAX_HZ) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn tiles_fill_the_card_and_stay_centred() {
        let (x0, w) = tile_layout(176.0, 8);
        assert!(x0 >= 0.0 && w >= 12.0);
        assert!((2.0 * x0 + 8.0 * w + 7.0 * TILE_GAP - 176.0).abs() < 1e-3);
        // few tiles don't turn into wide slabs
        let (x0, w) = tile_layout(176.0, 2);
        assert_eq!(w, TILE_MAX_W);
        assert!(x0 > 40.0);
    }

    #[test]
    fn the_wet_picture_waits_for_the_wet_delay() {
        let mut v = SpectrogramView::default();
        for _ in 0..60 {
            v.set_wet_delay(95.0);
        }
        assert!((v.lag - 9.5).abs() < 1e-3, "95 ms is 9.5 columns, got {}", v.lag);
        // a change glides rather than jumps
        v.set_wet_delay(500.0);
        assert!(v.lag > 9.5 && v.lag < 50.0, "{}", v.lag);
    }

    #[test]
    fn frequency_axis_inverts() {
        for hz in [50.0, 440.0, 1000.0, 12_000.0] {
            assert!((y_to_freq(freq_to_y(hz)) / hz - 1.0).abs() < 1e-4);
        }
        assert_eq!(format_hz(440.0), "440 Hz");
        assert_eq!(format_hz(1250.0), "1.25 kHz");
    }

    #[test]
    fn history_scrolls_oldest_first() {
        let mut v = SpectrogramView::default();
        for i in 0..HISTORY + 3 {
            let mut c = Column::silent(DB_FLOOR);
            c.output[0] = -(i as f32);
            v.push(&c);
        }
        // the oldest remaining column is number 3, at the head
        assert_eq!(v.output.hist[v.head * ROWS], -3.0);
    }
}

#[cfg(test)]
mod detection_tests {
    use super::*;
    use spectral_core::spider::{ArmTrace, PlaceTrace};

    #[test]
    fn boxes_land_where_the_trace_says_and_scroll_off() {
        let mut v = SpectrogramView::default();
        let mut col = Column::silent(DB_FLOOR);
        col.spider.on = true;
        for _ in 0..10 {
            v.push(&col);
        }
        // an area taken 50 ms before this column's end, 100 ms wide; a copy 2 st up, starting here after a 20 ms margin
        col.spider.arm_count = 1;
        col.spider.arms[0] = ArmTrace { active: true, captured: true, id: 9, hz_lo: 900.0, hz_hi: 1100.0, age_s: 0.05, width_s: 0.1, reach_s: 0.0 };
        col.spider.placed_count = 1;
        col.spider.placed[0] = PlaceTrace { hz_lo: 1010.0, hz_hi: 1235.0, width_s: 0.1, lead_s: 0.02, id: 9, rep: 1, shift_st: 2.0 };
        v.push(&col);
        let d = v.detections(0);
        assert_eq!(d.len(), 2);
        let (src, copy) = (d[0], d[1]);
        assert_eq!((src.kind, src.id, src.hz_lo, src.hz_hi), (DetKind::Source, 9, 900.0, 1100.0));
        assert!((src.end - 6.0).abs() < 1e-6 && (src.cols - 10.0).abs() < 1e-4, "{src:?}");
        assert_eq!((copy.kind, copy.id, copy.rep), (DetKind::Replica, 9, 1));
        assert!((copy.end - (10.0 + 2.0 + 10.0)).abs() < 1e-4, "{copy:?}");
        assert_eq!(copy.tag(v.detections(0)), "1b·1  +2st  +160ms");
        assert_eq!(src.tag(v.detections(0)), "1b  A5–C#6");
        // the same arm in later columns is not added again; both boxes go once they scroll off
        col.spider.placed_count = 0;
        for _ in 0..HISTORY {
            col.spider.arms[0].age_s += COLUMN_SECONDS;
            v.push(&col);
        }
        assert_eq!(v.detections(0).iter().map(|d| d.kind).collect::<Vec<_>>(), vec![DetKind::Replica], "the older source went first");
        for _ in 0..30 {
            col.spider.arms[0].age_s += COLUMN_SECONDS;
            v.push(&col);
        }
        assert!(v.detections(0).is_empty());
        // switching the spider off clears them
        col.spider.on = false;
        v.push(&col);
        assert!(v.detections(0).is_empty());
    }
}

#[cfg(test)]
mod alignment_tests {
    use super::*;
    use crate::engine::{Engine, Settings, Triggers};
    use std::sync::Arc;

    /// The real engine: a 1 kHz tone that stops at 1 s, grabbed once and copied an octave up
    /// 0.5 s later into silence. The boxes must sit on the energy the image shows.
    #[test]
    fn boxes_sit_on_the_energy_in_the_image() {
        let (tx, mut rx) = rtrb::RingBuffer::new(8192);
        let mut e = Engine::new(1, 48_000.0, 512, Some(tx), Arc::new(Triggers::default()));
        let mut s = Settings { mix: 1.0, ..Settings::default() };
        let sp = &mut s.uniforms.spider;
        (sp.on, sp.level, sp.rate, sp.roam, sp.feedback) = (true, 1.0, 1.0, 1.0, 0.0);
        (sp.arms, sp.width_ms, sp.height_st) = ((1.0, 1.0), (100.0, 100.0), (12.0, 12.0));
        (sp.repeats, sp.dist_ms, sp.offset_st) = ((1.0, 1.0), (500.0, 500.0), (12.0, 12.0));
        (sp.blur_time, sp.blur_freq) = (0.0, 0.0);
        let mut v = SpectrogramView::default();
        let mut n = 0usize;
        let mut copy = None;
        for _ in 0..160 {
            let mut x: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (n + i) as f32 / 48_000.0;
                    if t < 1.0 { 0.3 * (std::f32::consts::TAU * 1000.0 * t).sin() } else { 0.0 }
                })
                .collect();
            n += 480;
            e.process(&mut [&mut x], &s, true);
            while let Ok(c) = rx.pop() {
                v.push(&c);
            }
            if copy.is_none() {
                copy = v.detections(0).iter().copied().find(|d| d.kind == DetKind::Replica).map(|d| (d, v.col_no));
            }
        }
        let src = *v.detections(0).iter().find(|d| d.kind == DetKind::Source).unwrap();
        let (copy, seen_at) = copy.expect("a copy");
        // the copy's box is known well before it lands: off the right edge, scrolling in
        assert!(copy.end - (copy.cols as f64) > seen_at as f64 + 30.0, "copy at {:.0}, known at {seen_at}", copy.end - copy.cols as f64);
        let peak = |k: u64| {
            let c = &v.output.hist[((k - 1) as usize % HISTORY) * ROWS..][..ROWS];
            let r = (0..ROWS).max_by(|&a, &b| c[a].total_cmp(&c[b])).unwrap();
            (y_to_freq((r as f32 + 0.5) / ROWS as f32), c[r])
        };
        // the tone is inside the source box
        let (hz, _) = peak(src.end as u64 - 2);
        assert!(src.hz_lo < hz && hz < src.hz_hi && (hz / 1000.0 - 1.0).abs() < 0.03, "tone at {hz} Hz, box {src:?}");
        // the copy's energy is inside its box, in time and frequency, and nowhere around it
        for k in (copy.end - copy.cols as f64).ceil() as u64 + 1..copy.end.floor() as u64 {
            let (hz, db) = peak(k);
            assert!(copy.hz_lo < hz && hz < copy.hz_hi && db > -20.0, "column {k}: {hz} Hz {db} dB, box {copy:?}");
        }
        for k in [(copy.end - copy.cols as f64) as u64 - 3, copy.end as u64 + 3] {
            assert!(peak(k).0 < 1100.0, "column {k} is outside the copy's box");
        }
    }
}
