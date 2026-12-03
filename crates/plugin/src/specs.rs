//! The one table of continuous parameters. Both the plugin (nih-plug params)
//! and the live host (plain atomics) are built from it, so ranges and defaults
//! can't drift apart.

use spectral_core::{BlendMode, Uniforms};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum P {
    Decay,
    Damping,
    Diffusion,
    Smear,
    Glide,
    Shimmer,
    Glow,
    GlowThreshold,
    GlowSize,
    Sharpen,
    Contrast,
    PixelFreq,
    PixelTime,
    Posterize,
    Edges,
    Mirror,
    MirrorHz,
    Warp,
    Wobble,
    WobbleHz,
    SnapMax,
    SnapLevel,
    SnapRelease,
    Mix,
    Gain,
    PreDelay,
    DispTime,
    DispBands,
    DispShape,
    DispRate,
    Fold,
    FoldShape,
    FoldFloor,
    Dither,
    DitherLevels,
    Scan,
    ScanLines,
    ScanWidth,
    ScanRate,
}

pub const COUNT: usize = 39;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Blur,
    Phase,
    Image,
    Glow,
    Shape,
    Pixel,
    Geometry,
    Freeze,
    Output,
    Displace,
    Fold,
    Dither,
    Scanlines,
}

impl Group {
    pub const ALL: [Group; 13] = [
        Group::Blur,
        Group::Phase,
        Group::Image,
        Group::Glow,
        Group::Shape,
        Group::Pixel,
        Group::Geometry,
        Group::Freeze,
        Group::Output,
        Group::Displace,
        Group::Fold,
        Group::Dither,
        Group::Scanlines,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Blur => "Time-axis blur (fade-out)",
            Group::Phase => "Phase",
            Group::Image => "Feedback blur",
            Group::Glow => "Post: glow / bloom",
            Group::Shape => "Post: sharpen / contrast / edges",
            Group::Pixel => "Post: pixelate / posterize",
            Group::Geometry => "Post: mirror / warp",
            Group::Freeze => "Freeze snapshots",
            Group::Output => "Output",
            Group::Displace => "Post: band displace",
            Group::Fold => "Post: gradient fold",
            Group::Dither => "Post: dither",
            Group::Scanlines => "Post: scanlines",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scale {
    Linear,
    /// Logarithmic, for times and frequencies.
    Log,
    /// Whole numbers only.
    Int,
}

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub p: P,
    pub id: &'static str,
    pub name: &'static str,
    pub group: Group,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
    pub scale: Scale,
    /// Shown as 0–100 %.
    pub percent: bool,
}

const fn s(
    p: P,
    id: &'static str,
    name: &'static str,
    group: Group,
    range: (f32, f32, f32),
    unit: &'static str,
    scale: Scale,
    percent: bool,
) -> Spec {
    Spec { p, id, name, group, min: range.0, max: range.1, default: range.2, unit, scale, percent }
}

use Group as G;
use Scale::*;

/// Indexed by `P as usize`.
pub const SPECS: [Spec; COUNT] = [
    s(P::Decay, "decay", "Decay (RT60)", G::Blur, (0.1, 30.0, 3.0), " s", Log, false),
    s(P::Damping, "damping", "Damping", G::Blur, (0.0, 1.0, 0.3), "", Linear, true),
    s(P::Diffusion, "diffusion", "Diffusion", G::Phase, (0.0, 1.0, 1.0), "", Linear, true),
    s(P::Smear, "smear", "Smear", G::Image, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::Glide, "glide", "Glide", G::Image, (-24.0, 24.0, 0.0), " st/s", Linear, false),
    s(P::Shimmer, "shimmer", "Shimmer", G::Image, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::Glow, "glow", "Glow", G::Glow, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::GlowThreshold, "glow_thr", "Threshold", G::Glow, (-80.0, 0.0, -30.0), " dB", Linear, false),
    s(P::GlowSize, "glow_size", "Size", G::Glow, (0.0, 1.0, 0.3), "", Linear, true),
    s(P::Sharpen, "sharpen", "Sharpen", G::Shape, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::Contrast, "contrast", "Contrast", G::Shape, (-1.0, 1.0, 0.0), "", Linear, false),
    s(P::Edges, "edges", "Edges", G::Shape, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::PixelFreq, "pixel_f", "Pixel freq", G::Pixel, (1.0, 64.0, 1.0), " bins", Int, false),
    s(P::PixelTime, "pixel_t", "Pixel time", G::Pixel, (0.0, 400.0, 0.0), " ms", Linear, false),
    s(P::Posterize, "posterize", "Posterize", G::Pixel, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::Mirror, "mirror", "Mirror", G::Geometry, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::MirrorHz, "mirror_hz", "Mirror pivot", G::Geometry, (100.0, 8000.0, 1000.0), " Hz", Log, false),
    s(P::Warp, "warp", "Warp", G::Geometry, (-1.0, 1.0, 0.0), "", Linear, false),
    s(P::Wobble, "wobble", "Wobble", G::Geometry, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::WobbleHz, "wobble_hz", "Wobble rate", G::Geometry, (0.05, 8.0, 0.5), " Hz", Log, false),
    s(P::SnapMax, "snap_max", "Max", G::Freeze, (1.0, 8.0, 4.0), "", Int, false),
    s(P::SnapLevel, "snap_level", "Level", G::Freeze, (-30.0, 6.0, -3.0), " dB", Linear, false),
    s(P::SnapRelease, "snap_release", "Release", G::Freeze, (0.1, 20.0, 3.0), " s", Log, false),
    s(P::Mix, "mix", "Mix", G::Output, (0.0, 1.0, 0.5), "", Linear, true),
    s(P::Gain, "gain", "Output", G::Output, (-30.0, 12.0, 0.0), " dB", Linear, false),
    s(P::PreDelay, "predelay", "Pre-delay", G::Output, (1.0, 500.0, 3.0), " ms", Log, false),
    s(P::DispTime, "disp_time", "Time", G::Displace, (0.0, 1000.0, 0.0), " ms", Linear, false),
    s(P::DispBands, "disp_bands", "Bands", G::Displace, (2.0, 32.0, 8.0), "", Int, false),
    s(P::DispShape, "disp_shape", "Shape", G::Displace, (-1.0, 1.0, 0.0), "", Linear, false),
    s(P::DispRate, "disp_rate", "Rate", G::Displace, (0.0, 4.0, 0.0), " Hz", Linear, false),
    s(P::Fold, "fold", "Fold", G::Fold, (1.0, 8.0, 1.0), "x", Linear, false),
    s(P::FoldShape, "fold_shape", "Shape", G::Fold, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::FoldFloor, "fold_floor", "Floor", G::Fold, (-96.0, -24.0, -72.0), " dB", Linear, false),
    s(P::Dither, "dither", "Dither", G::Dither, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::DitherLevels, "dither_levels", "Levels", G::Dither, (2.0, 16.0, 2.0), "", Int, false),
    s(P::Scan, "scan", "Depth", G::Scanlines, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::ScanLines, "scan_lines", "Lines", G::Scanlines, (1.0, 24.0, 6.0), "/oct", Linear, false),
    s(P::ScanWidth, "scan_width", "Width", G::Scanlines, (0.0, 1.0, 0.5), "", Linear, true),
    s(P::ScanRate, "scan_rate", "Scroll", G::Scanlines, (-4.0, 4.0, 0.0), " Hz", Linear, false),
];

// the table order doesn't have to match the enum order, so look specs up through this
pub fn spec(p: P) -> &'static Spec {
    SPECS.iter().find(|s| s.p == p).expect("every P has a spec")
}

/// Index of `p` in `SPECS`.
pub fn index(p: P) -> usize {
    SPECS.iter().position(|s| s.p == p).expect("every P has a spec")
}

/// Plain value to the 0..1 position used by knobs. Log parameters are logarithmic.
pub fn to_norm(s: &Spec, v: f32) -> f32 {
    let v = v.clamp(s.min, s.max);
    match s.scale {
        Scale::Log => (v / s.min).ln() / (s.max / s.min).ln(),
        Scale::Linear | Scale::Int => (v - s.min) / (s.max - s.min),
    }
}

pub fn from_norm(s: &Spec, n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    match s.scale {
        Scale::Log => s.min * (s.max / s.min).powf(n),
        Scale::Linear => s.min + n * (s.max - s.min),
        Scale::Int => (s.min + n * (s.max - s.min)).round(),
    }
}

/// Short display text for a value.
pub fn format(s: &Spec, v: f32) -> String {
    if s.percent {
        format!("{:.0}%", v * 100.0)
    } else if s.scale == Scale::Int {
        format!("{v:.0}")
    } else if s.unit == " Hz" && v >= 1000.0 {
        format!("{:.1}k", v / 1000.0)
    } else if v.abs() >= 10.0 {
        format!("{v:.0}{}", s.unit.trim_start())
    } else {
        format!("{v:.2}{}", s.unit.trim_start())
    }
}

/// Build the kernel uniforms from parameter values.
pub fn uniforms(v: impl Fn(P) -> f32, blend: BlendMode) -> Uniforms {
    Uniforms {
        rt60: v(P::Decay),
        damping: v(P::Damping),
        diffusion: v(P::Diffusion),
        smear: v(P::Smear),
        glide: v(P::Glide),
        shimmer: v(P::Shimmer),
        blend,
        snapshot_max: v(P::SnapMax),
        snapshot_level_db: v(P::SnapLevel),
        snapshot_release: v(P::SnapRelease),
        glow: v(P::Glow),
        glow_threshold_db: v(P::GlowThreshold),
        glow_size: v(P::GlowSize),
        sharpen: v(P::Sharpen),
        contrast: v(P::Contrast),
        pixel_freq: v(P::PixelFreq),
        pixel_time: v(P::PixelTime),
        posterize: v(P::Posterize),
        edges: v(P::Edges),
        mirror: v(P::Mirror),
        mirror_hz: v(P::MirrorHz),
        warp: v(P::Warp),
        wobble: v(P::Wobble),
        wobble_hz: v(P::WobbleHz),
        disp_time: v(P::DispTime),
        disp_bands: v(P::DispBands),
        disp_shape: v(P::DispShape),
        disp_rate: v(P::DispRate),
        fold: v(P::Fold),
        fold_shape: v(P::FoldShape),
        fold_floor_db: v(P::FoldFloor),
        dither: v(P::Dither),
        dither_levels: v(P::DitherLevels),
        scan: v(P::Scan),
        scan_lines: v(P::ScanLines),
        scan_width: v(P::ScanWidth),
        scan_rate: v(P::ScanRate),
        chain: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_param_has_exactly_one_spec_and_sane_ranges() {
        let all = [
            P::Decay, P::Damping, P::Diffusion, P::Smear, P::Glide, P::Shimmer, P::Glow,
            P::GlowThreshold, P::GlowSize, P::Sharpen, P::Contrast, P::PixelFreq, P::PixelTime,
            P::Posterize, P::Edges, P::Mirror, P::MirrorHz, P::Warp, P::Wobble, P::WobbleHz,
            P::SnapMax, P::SnapLevel, P::SnapRelease, P::Mix, P::Gain, P::PreDelay, P::DispTime,
            P::DispBands, P::DispShape, P::DispRate, P::Fold, P::FoldShape, P::FoldFloor, P::Dither,
            P::DitherLevels, P::Scan, P::ScanLines, P::ScanWidth, P::ScanRate,
        ];
        assert_eq!(all.len(), COUNT);
        for p in all {
            assert_eq!(SPECS.iter().filter(|s| s.p == p).count(), 1, "{p:?}");
            let s = spec(p);
            assert!(s.min < s.max && s.default >= s.min && s.default <= s.max, "{p:?}");
        }
        let mut ids: Vec<_> = SPECS.iter().map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), COUNT);
    }

    #[test]
    fn norm_roundtrip() {
        for s in SPECS.iter() {
            for n in [0.0, 0.25, 0.5, 1.0] {
                let v = from_norm(s, n);
                assert!(v >= s.min - 1e-4 && v <= s.max + 1e-4);
                if s.scale != Scale::Int {
                    assert!((to_norm(s, v) - n).abs() < 1e-4, "{:?} {n}", s.p);
                }
            }
        }
        let d = spec(P::Decay);
        assert!((from_norm(d, 0.5) - (0.1f32 * 30.0).sqrt()).abs() < 1e-3); // geometric middle
        assert_eq!(format(spec(P::Mix), 0.5), "50%");
        assert_eq!(format(spec(P::MirrorHz), 2500.0), "2.5k");
    }

    #[test]
    fn defaults_match_core_defaults() {
        let u = uniforms(|p| spec(p).default, BlendMode::Max);
        let d = Uniforms::default();
        assert_eq!(u.rt60, d.rt60);
        assert_eq!(u.glow_threshold_db, d.glow_threshold_db);
        assert_eq!(u.pixel_freq, d.pixel_freq);
        assert_eq!(u.pixel_time, d.pixel_time);
        assert_eq!(u.mirror_hz, d.mirror_hz);
        assert_eq!(u.snapshot_max, d.snapshot_max);
        assert_eq!(u.snapshot_level_db, d.snapshot_level_db);
        assert_eq!(u.snapshot_release, d.snapshot_release);
        assert_eq!((u.disp_time, u.disp_bands, u.disp_shape, u.disp_rate), (d.disp_time, d.disp_bands, d.disp_shape, d.disp_rate));
        assert_eq!((u.fold, u.fold_shape, u.fold_floor_db), (d.fold, d.fold_shape, d.fold_floor_db));
        assert_eq!((u.dither, u.dither_levels), (d.dither, d.dither_levels));
        assert_eq!((u.scan, u.scan_lines, u.scan_width, u.scan_rate), (d.scan, d.scan_lines, d.scan_width, d.scan_rate));
    }
}
