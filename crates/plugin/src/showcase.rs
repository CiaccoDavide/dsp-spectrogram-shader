//! One example sound per module, used for the manual: the live app screenshots
//! the module's card with these settings (`--showcase NAME --card TITLE`) and the
//! demos renderer draws the click track through them (`--manual`), so the knobs
//! in the picture are exactly the settings that made the spectrogram.

use crate::presets::Preset;
use crate::specs::{self, P::{self, *}};

pub struct Showcase {
    /// File stem and command-line name.
    pub name: &'static str,
    /// Title of the card to screenshot.
    pub card: &'static str,
    /// The settings, as written under the "after" picture.
    pub caption: &'static str,
    pub sound: Preset,
    /// Seconds at which a snapshot is taken.
    pub snapshots: &'static [f32],
}

/// The demo source every showcase plays.
pub const SOURCE: &str = "clicks";

/// The base every showcase starts from: a short, wet-only tail, so the clicks stay
/// apart and the picture shows the effect rather than the dry signal.
fn base(name: &str, rack: &[&str]) -> Preset {
    Preset::tight(name).with(Decay, 0.4).with(Mix, 1.0).order(rack)
}

fn show(name: &'static str, card: &'static str, caption: &'static str, rack: &[&str], set: &[(P, f32)]) -> Showcase {
    let sound = set.iter().fold(base(name, rack), |p, &(k, v)| p.with(k, v));
    Showcase { name, card, caption, sound, snapshots: &[] }
}

pub fn all() -> Vec<Showcase> {
    vec![
        show("feedback", "Feedback", "Smear 40%, Glide +12 st/s, Shimmer 40%, Decay 1.5 s", &[], &[(Smear, 0.4), (Glide, 12.0), (Shimmer, 0.4), (Decay, 1.5)]),
        show("time-blur", "Time blur", "Decay 3 s, Damping 60%, Diffusion 35%", &[], &[(Decay, 3.0), (Damping, 0.6), (Diffusion, 0.35)]),
        Showcase { snapshots: &[0.28], ..show("freeze", "Freeze", "One snapshot just after the first click, Level 0 dB", &[], &[(SnapLevel, 0.0)]) },
        show("edges", "Edges", "Edges 100%, Decay 1 s", &["edges"], &[(Edges, 1.0), (Decay, 1.0)]),
        show("shape", "Shape", "Sharpen 70%, Contrast +0.6, Decay 1 s", &["shape"], &[(Sharpen, 0.7), (Contrast, 0.6), (Decay, 1.0)]),
        show("pixelate", "Pixelate", "Px freq 12 bins, Px time 120 ms", &["pixelate"], &[(PixelFreq, 12.0), (PixelTime, 120.0)]),
        show("posterize", "Posterize", "Posterize 100%, Decay 1 s", &["posterize"], &[(Posterize, 1.0), (Decay, 1.0)]),
        show("geometry", "Geometry", "Mirror 60% around 1 kHz, Warp +0.3", &["geometry"], &[(Mirror, 0.6), (Warp, 0.3)]),
        show("glow", "Glow", "Glow 80%, Threshold −45 dB, Size 60%", &["glow"], &[(Glow, 0.8), (GlowThreshold, -45.0), (GlowSize, 0.6)]),
        show("displace", "Displace", "Time 300 ms, 16 bands, Shape +1 (highs late)", &["displace"], &[(DispTime, 300.0), (DispBands, 16.0), (DispShape, 1.0)]),
        show("fold", "Fold", "Fold 3×, Shape 100% (saw), Floor −60 dB, Decay 1 s", &["fold"], &[(Fold, 3.0), (FoldShape, 1.0), (FoldFloor, -60.0), (Decay, 1.0)]),
        show("dither", "Dither", "Dither 100%, 2 levels, Decay 1 s", &["dither"], &[(Dither, 1.0), (DitherLevels, 2.0), (Decay, 1.0)]),
        show("scanlines", "Scanlines", "Depth 100%, 1.5 lines/oct, Width 30%, Scroll +0.5 Hz, Decay 2 s", &["scanlines"], &[(Scan, 1.0), (ScanLines, 1.5), (ScanWidth, 0.3), (ScanRate, 0.5), (Decay, 2.0)]),
        show("stack", "Stack", "3 copies, +12 st, −6 dB each, Decay 1.5 s", &["stack"], &[(StackCopies, 3.0), (StackInterval, 12.0), (StackFalloff, -6.0), (Decay, 1.5)]),
        show("stutter", "Stutter", "Length 333 ms × 2 repeats, +5 st per repeat, Decay 0.4 s", &["stutter"], &[(StutLen, 333.0), (StutRepeats, 2.0), (StutStep, 5.0), (Decay, 0.4)]),
        show("partials", "Partials", "Count 8, Balance +1 (partials only), Smooth 30%, Decay 1.5 s", &["partials"], &[(PartCount, 8.0), (PartBalance, 1.0), (Decay, 1.5)]),
        show("kaleidoscope", "Kaleidoscope", "Mix 80%, Center 500 Hz, Width 1 oct, Mirror on, Decay 1.5 s", &["kaleidoscope"], &[(KalMix, 0.8), (KalCenter, 500.0), (KalWidth, 1.0), (Decay, 1.5)]),
        show(
            "granular",
            "Granular",
            "On, Rate 2 Hz, 1 arm of 300 ms × 12 st, ×3 every 100 ms, +5 st per repeat, Roam 0, Decay 0.4 s",
            &[],
            &[
                (GrOn, 1.0),
                (GrLevel, 1.0),
                (GrRate, 2.0),
                (GrRoam, 0.0),
                (GrArmsMin, 1.0),
                (GrArmsMax, 1.0),
                (GrWidthMin, 300.0),
                (GrWidthMax, 300.0),
                (GrHeightMin, 12.0),
                (GrHeightMax, 12.0),
                (GrDistMin, 100.0),
                (GrDistMax, 100.0),
                (GrOffsetMin, 5.0),
                (GrOffsetMax, 5.0),
                (Decay, 0.4),
            ],
        ),
        show(
            "auto-freeze",
            "Auto Freeze",
            "On, Rate 2 Hz, 1 arm of 120 ms × 6 st, Decay 1.5 s, Roam 0, Diffusion 0, Decay 0.4 s",
            &[],
            &[
                (FzOn, 1.0),
                (FzLevel, 1.0),
                (FzRate, 2.0),
                (FzRoam, 0.0),
                (FzArmsMin, 1.0),
                (FzArmsMax, 1.0),
                (FzWidthMin, 120.0),
                (FzWidthMax, 120.0),
                (FzHeightMin, 6.0),
                (FzHeightMax, 6.0),
                (FzDecay, 1.5),
                (Diffusion, 0.0),
                (Decay, 0.4),
            ],
        ),
        show("output", "Output", "Mix 50%, Pre-delay 150 ms", &[], &[(Mix, 0.5), (PreDelay, 150.0)]),
    ]
}

impl Showcase {
    /// The same sound with this module's own knobs at their defaults and no
    /// snapshots: the signal before the effect. `None` for Time blur, the tail
    /// itself, whose "before" is the dry click track.
    pub fn before(&self) -> Option<Preset> {
        if self.card == "Time blur" {
            return None;
        }
        let mut p = self.sound.clone();
        for &k in crate::ui::chain::card_params(self.card) {
            if !matches!(k, Decay | Mix) {
                p = p.with(k, specs::spec(k).default);
            }
        }
        if self.card == "Output" {
            p = p.with(Mix, 1.0);
        }
        Some(p)
    }
}

pub fn find(name: &str) -> Option<Showcase> {
    all().into_iter().find(|s| s.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::chain::card_titles;

    #[test]
    fn every_card_has_exactly_one_showcase() {
        let shows = all();
        let titles = card_titles();
        for t in &titles {
            assert_eq!(shows.iter().filter(|s| s.card == *t).count(), 1, "card {t}");
        }
        assert!(!crate::ui::chain::card_params("Glow").is_empty());
        for s in &shows {
            assert!(titles.contains(&s.card), "{} names no card", s.name);
            assert!(crate::demo::SOURCES.contains(&SOURCE));
        }
    }
}
