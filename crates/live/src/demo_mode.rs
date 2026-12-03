//! Scripted demo mode, used to make the README screenshots:
//!
//! ```text
//! spectromorph_live --demo guitar --preset "Cathedral" --palette Aurora \
//!     --snap 1.5,3.2 --mute-first --screenshot docs/media/screenshot.png --after 7
//! ```
//!
//! A synthesized source (`spectromorph::demo`) is played through the engine at
//! real-time pace instead of an audio device (nothing is heard), the script takes
//! and mutes snapshots, and the window saves its own framebuffer and closes.

use crate::shared::Shared;
use eframe::egui;
use spectromorph::{demo, Column, Engine, SlotCommand};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct DemoScript {
    pub source: String,
    pub preset: Option<String>,
    pub palette: Option<String>,
    /// Seconds (from start) at which to take a snapshot.
    pub snapshots: Vec<f32>,
    /// Mute the first snapshot once the last one is taken.
    pub mute_first: bool,
    /// Hold the image-effect rack's "+" menu open.
    pub add_menu: bool,
    /// Hold a spider's settings modal open (0 = granular, 1 = freeze).
    pub spider_modal: Option<usize>,
    /// A module showcase (`spectromorph::showcase`) to play instead of a preset.
    pub showcase: Option<String>,
    /// Crop the screenshot to the card with this title.
    pub card: Option<String>,
    pub screenshot: Option<PathBuf>,
    /// Seconds before the screenshot.
    pub after: f32,
}

const SR: f32 = 48_000.0;
const BLOCK: usize = 512;

/// Play the demo source (looped) through a fresh engine on its own thread, forever.
pub fn start(script: &DemoScript, shared: Arc<Shared>, columns: rtrb::Producer<Column>) -> Result<(), String> {
    let source = demo::source(&script.source, SR, 10.0)
        .ok_or_else(|| format!("unknown demo source '{}' (try: {})", script.source, demo::SOURCES.join(", ")))?;
    let script = script.clone();
    std::thread::spawn(move || {
        let t = shared.triggers.clone();
        let mut engine = Engine::new(2, SR, BLOCK, Some(columns), t.clone());
        let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        let start = Instant::now();
        let mut pos = 0;
        let mut snaps = 0;
        let mut muted = false;
        let mut block = 0u64;
        loop {
            let now = block as f32 * BLOCK as f32 / SR;
            while snaps < script.snapshots.len() && script.snapshots[snaps] <= now {
                t.snapshot();
                snaps += 1;
            }
            if script.mute_first && !muted && snaps == script.snapshots.len() && now > script.snapshots.last().copied().unwrap_or(0.0) + 0.3 {
                if let Some(first) = t.frozen().first() {
                    if let Some(slot) = t.slot_index(first.age) {
                        t.command(slot, first.age, SlotCommand::Mute);
                    }
                }
                muted = true;
            }
            for i in 0..BLOCK {
                l[i] = source[pos];
                r[i] = source[pos];
                pos = (pos + 1) % source.len();
            }
            engine.process(&mut [&mut l, &mut r], &shared.settings(), true);
            block += 1;
            // keep real-time pace, so the spectrogram scrolls as it does live
            let due = start + Duration::from_secs_f64(block as f64 * BLOCK as f64 / SR as f64);
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
        }
    });
    Ok(())
}

/// Ask for a screenshot once `after` seconds have passed, save it when it arrives,
/// then close the window. Returns true once the screenshot has been saved.
pub fn screenshot_step(ctx: &egui::Context, script: &DemoScript, started: Instant, requested: &mut bool, cards: &[(&str, egui::Rect)]) {
    let Some(path) = &script.screenshot else { return };
    if !*requested && started.elapsed().as_secs_f32() >= script.after {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        *requested = true;
    }
    let shot = ctx.input(|i| {
        i.raw.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    if let Some(mut image) = shot {
        if let Some(title) = &script.card {
            match cards.iter().find(|c| c.0.eq_ignore_ascii_case(title)) {
                Some(&(_, rect)) => image = std::sync::Arc::new(crop(&image, rect.expand(3.0), ctx.pixels_per_point())),
                None => eprintln!("no card titled '{title}' on screen"),
            }
        }
        match save_png(path, &image) {
            Ok(()) => println!("saved {}", path.display()),
            Err(e) => eprintln!("screenshot: {e}"),
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// The part of `img` (in pixels) under `rect` (in points).
fn crop(img: &egui::ColorImage, rect: egui::Rect, ppp: f32) -> egui::ColorImage {
    let [w, h] = img.size;
    let x0 = ((rect.left() * ppp).round().max(0.0) as usize).min(w);
    let y0 = ((rect.top() * ppp).round().max(0.0) as usize).min(h);
    let x1 = ((rect.right() * ppp).round().max(0.0) as usize).clamp(x0, w);
    let y1 = ((rect.bottom() * ppp).round().max(0.0) as usize).clamp(y0, h);
    let mut pixels = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        pixels.extend_from_slice(&img.pixels[y * w + x0..y * w + x1]);
    }
    egui::ColorImage { size: [x1 - x0, y1 - y0], pixels }
}

fn save_png(path: &std::path::Path, img: &egui::ColorImage) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let [w, h] = img.size;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    enc.write_header().and_then(|mut w| w.write_image_data(&bytes)).map_err(|e| e.to_string())
}
