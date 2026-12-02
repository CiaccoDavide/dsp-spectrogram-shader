//! The spectrogram is the artwork: a large wet "hero" image and a smaller input strip.
//!
//! History is kept as dB values, not pixels, so switching palette recolours the
//! whole image straight away.

use super::theme::{self, alpha};
use crate::engine::{Column, FrozenSlot, ROWS, VIEW_MAX_HZ, VIEW_MIN_HZ};
use nih_plug_egui::egui::{
    self, epaint::RectShape, pos2, Color32, ColorImage, CornerRadius, Rect, Stroke, StrokeKind, TextureHandle,
    TextureOptions,
};

pub const HISTORY: usize = 480;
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
        }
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
        self.head = (self.head + 1) % HISTORY;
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
        self.paint_image(ui, rect, tex);
        let p = ui.painter();
        for (hz, label, line) in FREQ_LABELS {
            let y = rect.bottom() - freq_to_y(hz) * rect.height();
            let a = if line { 0.08 } else { 0.035 };
            p.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0_f32, alpha(Color32::WHITE, a)));
            p.text(pos2(gutter_right, y), egui::Align2::RIGHT_CENTER, label, theme::mono(9.0), if line { theme::MUTED } else { theme::DIM });
        }

        self.hover_y = None;
        let Some(pos) = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p)) else { return };
        let fy = (rect.bottom() - pos.y) / rect.height();
        let fx = (pos.x - rect.left()) / rect.width();
        self.hover_y = Some(fy);
        let col = (self.head + ((fx * HISTORY as f32) as usize).min(HISTORY - 1)) % HISTORY;
        let row = ((fy * ROWS as f32) as usize).min(ROWS - 1);
        let db = self.output.hist[col * ROWS + row];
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

    /// The dry input, a smaller image under the hero.
    pub fn paint_input(&mut self, ui: &egui::Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let tex = self.input.render(self.head, &self.lut, &ctx, "spectro-in");
        self.paint_image(ui, rect, tex);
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

    fn paint_image(&self, ui: &egui::Ui, rect: Rect, tex: egui::TextureId) {
        let p = ui.painter();
        let r = CornerRadius::same(6);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.add(RectShape::filled(rect, r, Color32::WHITE).with_texture(tex, uv));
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
            let mut c = Column { input: [DB_FLOOR; ROWS], output: [DB_FLOOR; ROWS] };
            c.output[0] = -(i as f32);
            v.push(&c);
        }
        // the oldest remaining column is number 3, at the head
        assert_eq!(v.output.hist[v.head * ROWS], -3.0);
    }
}
