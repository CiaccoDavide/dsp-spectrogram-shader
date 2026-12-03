//! The one table of continuous parameters. Both the plugin (nih-plug params)
//! and the live host (plain atomics) are built from it, so ranges and defaults
//! can't drift apart.

use spectral_core::scale::{self, Key};
use spectral_core::{BlendMode, SpiderBlend, SpiderParams, Uniforms};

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
    GrOn,
    GrLevel,
    GrRate,
    GrRoam,
    GrFeedback,
    GrBlend,
    GrArmsMin,
    GrArmsMax,
    GrWidthMin,
    GrWidthMax,
    GrHeightMin,
    GrHeightMax,
    GrRepeatsMin,
    GrRepeatsMax,
    GrDistMin,
    GrDistMax,
    GrOffsetMin,
    GrOffsetMax,
    GrBlurT,
    GrBlurF,
    GrSnap,
    GrTune,
    FzOn,
    FzLevel,
    FzRate,
    FzRoam,
    FzBlend,
    FzArmsMin,
    FzArmsMax,
    FzWidthMin,
    FzWidthMax,
    FzHeightMin,
    FzHeightMax,
    FzDecay,
    FzBlurF,
    FzTune,
    ScRoot,
    ScScale,
    StackCopies,
    StackInterval,
    StackFalloff,
    StackDetune,
    StutLen,
    StutRepeats,
    StutStep,
    StutGate,
    PartCount,
    PartBalance,
    PartSmooth,
    KalMix,
    KalCenter,
    KalWidth,
    KalMirror,
    GrReachMin,
    GrReachMax,
}

pub const COUNT: usize = 94;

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
    Spider,
    Freezer,
    Scale,
    Stack,
    Stutter,
    Partials,
    Kaleido,
}

impl Group {
    pub const ALL: [Group; 20] = [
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
        Group::Spider,
        Group::Freezer,
        Group::Scale,
        Group::Stack,
        Group::Stutter,
        Group::Partials,
        Group::Kaleido,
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
            Group::Spider => "Granular",
            Group::Freezer => "Auto Freeze",
            Group::Scale => "Scale",
            Group::Stack => "Post: stack",
            Group::Stutter => "Post: stutter",
            Group::Partials => "Post: partials",
            Group::Kaleido => "Post: kaleidoscope",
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
    /// One of a few named options, stored as its index.
    Choice(&'static [&'static str]),
}

impl Scale {
    /// Only whole-number values.
    pub fn stepped(self) -> bool {
        matches!(self, Scale::Int | Scale::Choice(_))
    }
}

/// The spider's blend modes, in `gr_blend` order.
pub const SPIDER_BLENDS: &[&str] = &["Replace", "Max", "Add"];
const ON_OFF: &[&str] = &["Off", "On"];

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
    s(P::Diffusion, "diffusion", "Diffusion", G::Phase, (0.0, 1.0, 0.35), "", Linear, true),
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
    s(P::PreDelay, "predelay", "Pre-delay", G::Output, (1.0, 500.0, 95.0), " ms", Log, false),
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
    s(P::GrOn, "gr_on", "Granular", G::Spider, (0.0, 1.0, 0.0), "", Choice(ON_OFF), false),
    s(P::GrLevel, "gr_level", "Level", G::Spider, (0.0, 1.0, 0.7), "", Linear, true),
    s(P::GrRate, "gr_rate", "Rate", G::Spider, (0.25, 8.0, 1.0), " Hz", Log, false),
    s(P::GrRoam, "gr_roam", "Roam", G::Spider, (0.0, 1.0, 0.5), "", Linear, true),
    s(P::GrFeedback, "gr_feedback", "Feedback", G::Spider, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::GrBlend, "gr_blend", "Blend", G::Spider, (0.0, 2.0, 1.0), "", Choice(SPIDER_BLENDS), false),
    s(P::GrArmsMin, "gr_arms_min", "Arms min", G::Spider, (1.0, 8.0, 2.0), "", Int, false),
    s(P::GrArmsMax, "gr_arms_max", "Arms max", G::Spider, (1.0, 8.0, 4.0), "", Int, false),
    s(P::GrWidthMin, "gr_width_min", "Width min", G::Spider, (10.0, 500.0, 60.0), " ms", Log, false),
    s(P::GrWidthMax, "gr_width_max", "Width max", G::Spider, (10.0, 500.0, 60.0), " ms", Log, false),
    s(P::GrHeightMin, "gr_height_min", "Height min", G::Spider, (1.0, 24.0, 6.0), " st", Linear, false),
    s(P::GrHeightMax, "gr_height_max", "Height max", G::Spider, (1.0, 24.0, 6.0), " st", Linear, false),
    s(P::GrRepeatsMin, "gr_repeats_min", "Repeats min", G::Spider, (1.0, 8.0, 3.0), "", Int, false),
    s(P::GrRepeatsMax, "gr_repeats_max", "Repeats max", G::Spider, (1.0, 8.0, 3.0), "", Int, false),
    s(P::GrDistMin, "gr_dist_min", "Distance min", G::Spider, (20.0, 2000.0, 250.0), " ms", Log, false),
    s(P::GrDistMax, "gr_dist_max", "Distance max", G::Spider, (20.0, 2000.0, 250.0), " ms", Log, false),
    s(P::GrOffsetMin, "gr_offset_min", "Offset min", G::Spider, (-24.0, 24.0, 0.0), " st", Linear, false),
    s(P::GrOffsetMax, "gr_offset_max", "Offset max", G::Spider, (-24.0, 24.0, 0.0), " st", Linear, false),
    s(P::GrBlurT, "gr_blur_t", "Blur time", G::Spider, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::GrBlurF, "gr_blur_f", "Blur freq", G::Spider, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::GrSnap, "gr_snap", "Snap offsets", G::Spider, (0.0, 1.0, 0.0), "", Choice(ON_OFF), false),
    s(P::GrTune, "gr_tune", "Tune", G::Spider, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::FzOn, "fz_on", "Auto Freeze", G::Freezer, (0.0, 1.0, 0.0), "", Choice(ON_OFF), false),
    s(P::FzLevel, "fz_level", "Level", G::Freezer, (0.0, 1.0, 0.7), "", Linear, true),
    s(P::FzRate, "fz_rate", "Rate", G::Freezer, (0.25, 8.0, 0.5), " Hz", Log, false),
    s(P::FzRoam, "fz_roam", "Roam", G::Freezer, (0.0, 1.0, 0.5), "", Linear, true),
    s(P::FzBlend, "fz_blend", "Blend", G::Freezer, (0.0, 2.0, 1.0), "", Choice(SPIDER_BLENDS), false),
    s(P::FzArmsMin, "fz_arms_min", "Arms min", G::Freezer, (1.0, 8.0, 1.0), "", Int, false),
    s(P::FzArmsMax, "fz_arms_max", "Arms max", G::Freezer, (1.0, 8.0, 3.0), "", Int, false),
    s(P::FzWidthMin, "fz_width_min", "Width min", G::Freezer, (10.0, 500.0, 120.0), " ms", Log, false),
    s(P::FzWidthMax, "fz_width_max", "Width max", G::Freezer, (10.0, 500.0, 120.0), " ms", Log, false),
    s(P::FzHeightMin, "fz_height_min", "Height min", G::Freezer, (1.0, 24.0, 4.0), " st", Linear, false),
    s(P::FzHeightMax, "fz_height_max", "Height max", G::Freezer, (1.0, 24.0, 4.0), " st", Linear, false),
    s(P::FzDecay, "fz_decay", "Decay", G::Freezer, (0.2, 30.0, 6.0), " s", Log, false),
    s(P::FzBlurF, "fz_blur_f", "Blur freq", G::Freezer, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::FzTune, "fz_tune", "Tune", G::Freezer, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::ScRoot, "sc_root", "Root", G::Scale, (0.0, 11.0, 0.0), "", Choice(&scale::ROOTS), false),
    s(P::ScScale, "sc_scale", "Scale", G::Scale, (0.0, 11.0, 1.0), "", Choice(&scale::NAMES), false),
    s(P::StackCopies, "stack_copies", "Copies", G::Stack, (0.0, 4.0, 0.0), "", Int, false),
    s(P::StackInterval, "stack_interval", "Interval", G::Stack, (-24.0, 24.0, 12.0), " st", Int, false),
    s(P::StackFalloff, "stack_falloff", "Falloff", G::Stack, (-24.0, 0.0, -6.0), " dB", Linear, false),
    s(P::StackDetune, "stack_detune", "Detune", G::Stack, (0.0, 50.0, 0.0), " ct", Linear, false),
    s(P::StutLen, "stut_len", "Length", G::Stutter, (30.0, 500.0, 125.0), " ms", Log, false),
    s(P::StutRepeats, "stut_repeats", "Repeats", G::Stutter, (0.0, 8.0, 0.0), "", Int, false),
    s(P::StutStep, "stut_step", "Pitch step", G::Stutter, (-12.0, 12.0, 0.0), " st", Int, false),
    s(P::StutGate, "stut_gate", "Gate", G::Stutter, (0.1, 1.0, 1.0), "", Linear, true),
    s(P::PartCount, "part_count", "Count", G::Partials, (0.0, 64.0, 0.0), "", Int, false),
    s(P::PartBalance, "part_balance", "Balance", G::Partials, (-1.0, 1.0, 1.0), "", Linear, false),
    s(P::PartSmooth, "part_smooth", "Smooth", G::Partials, (0.0, 1.0, 0.3), "", Linear, true),
    s(P::KalMix, "kal_mix", "Mix", G::Kaleido, (0.0, 1.0, 0.0), "", Linear, true),
    s(P::KalCenter, "kal_center", "Center", G::Kaleido, (100.0, 4000.0, 500.0), " Hz", Log, false),
    s(P::KalWidth, "kal_width", "Width", G::Kaleido, (0.25, 2.0, 1.0), " oct", Linear, false),
    s(P::KalMirror, "kal_mirror", "Mirror", G::Kaleido, (0.0, 1.0, 1.0), "", Choice(ON_OFF), false),
    s(P::GrReachMin, "gr_reach_min", "Reach min", G::Spider, (0.0, 4000.0, 0.0), " ms", Linear, false),
    s(P::GrReachMax, "gr_reach_max", "Reach max", G::Spider, (0.0, 4000.0, 0.0), " ms", Linear, false),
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
        Scale::Linear | Scale::Int | Scale::Choice(_) => (v - s.min) / (s.max - s.min),
    }
}

pub fn from_norm(s: &Spec, n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    match s.scale {
        Scale::Log => s.min * (s.max / s.min).powf(n),
        Scale::Linear => s.min + n * (s.max - s.min),
        Scale::Int | Scale::Choice(_) => (s.min + n * (s.max - s.min)).round(),
    }
}

/// Short display text for a value.
pub fn format(s: &Spec, v: f32) -> String {
    if let Scale::Choice(names) = s.scale {
        choice_name(names, v).to_string()
    } else if s.percent {
        format!("{:.0}%", v * 100.0)
    } else if s.scale == Scale::Int {
        format!("{v:.0}")
    } else if s.unit == " Hz" && v >= 1000.0 {
        format!("{:.1}k", v / 1000.0)
    } else if v.abs() >= 10.0 || (s.unit == " ms" && v == 0.0) {
        format!("{v:.0}{}", s.unit.trim_start())
    } else {
        format!("{v:.2}{}", s.unit.trim_start())
    }
}

/// The name of option `v` (rounded, clamped).
pub fn choice_name(names: &[&'static str], v: f32) -> &'static str {
    names[(v.round().max(0.0) as usize).min(names.len() - 1)]
}

fn blend(v: f32) -> SpiderBlend {
    match v.round() as i32 {
        0 => SpiderBlend::Replace,
        2 => SpiderBlend::Add,
        _ => SpiderBlend::Max,
    }
}

/// Auto Freeze's settings from parameter values (it has no repeats, distance,
/// offset, feedback or time blur; those keep their defaults).
pub fn freezer(v: impl Fn(P) -> f32) -> SpiderParams {
    SpiderParams {
        on: v(P::FzOn) >= 0.5,
        level: v(P::FzLevel),
        rate: v(P::FzRate),
        roam: v(P::FzRoam),
        blend: blend(v(P::FzBlend)),
        arms: (v(P::FzArmsMin), v(P::FzArmsMax)),
        width_ms: (v(P::FzWidthMin), v(P::FzWidthMax)),
        height_st: (v(P::FzHeightMin), v(P::FzHeightMax)),
        decay: v(P::FzDecay),
        blur_freq: v(P::FzBlurF),
        tune: v(P::FzTune),
        ..SpiderParams::freezer()
    }
}

/// The key both spiders use.
pub fn key(v: impl Fn(P) -> f32) -> Key {
    Key::new(v(P::ScRoot), v(P::ScScale))
}

/// The spider settings from parameter values.
pub fn spider(v: impl Fn(P) -> f32) -> SpiderParams {
    SpiderParams {
        on: v(P::GrOn) >= 0.5,
        level: v(P::GrLevel),
        rate: v(P::GrRate),
        roam: v(P::GrRoam),
        feedback: v(P::GrFeedback),
        blend: blend(v(P::GrBlend)),
        arms: (v(P::GrArmsMin), v(P::GrArmsMax)),
        width_ms: (v(P::GrWidthMin), v(P::GrWidthMax)),
        height_st: (v(P::GrHeightMin), v(P::GrHeightMax)),
        repeats: (v(P::GrRepeatsMin), v(P::GrRepeatsMax)),
        dist_ms: (v(P::GrDistMin), v(P::GrDistMax)),
        reach_ms: (v(P::GrReachMin), v(P::GrReachMax)),
        offset_st: (v(P::GrOffsetMin), v(P::GrOffsetMax)),
        blur_time: v(P::GrBlurT),
        blur_freq: v(P::GrBlurF),
        tune: v(P::GrTune),
        snap: v(P::GrSnap) >= 0.5,
        ..SpiderParams::default()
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
        stack_copies: v(P::StackCopies),
        stack_interval: v(P::StackInterval),
        stack_falloff_db: v(P::StackFalloff),
        stack_detune: v(P::StackDetune),
        stut_len_ms: v(P::StutLen),
        stut_repeats: v(P::StutRepeats),
        stut_step: v(P::StutStep),
        stut_gate: v(P::StutGate),
        part_count: v(P::PartCount),
        part_balance: v(P::PartBalance),
        part_smooth: v(P::PartSmooth),
        kal_mix: v(P::KalMix),
        kal_center_hz: v(P::KalCenter),
        kal_width: v(P::KalWidth),
        kal_mirror: v(P::KalMirror),
        spider: spider(&v),
        freezer: freezer(&v),
        scale: key(&v),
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
            P::GrOn, P::GrLevel, P::GrRate, P::GrRoam, P::GrFeedback, P::GrBlend, P::GrArmsMin, P::GrArmsMax, P::GrWidthMin, P::GrWidthMax, P::GrHeightMin, P::GrHeightMax, P::GrRepeatsMin, P::GrRepeatsMax, P::GrDistMin, P::GrDistMax, P::GrOffsetMin, P::GrOffsetMax, P::GrBlurT, P::GrBlurF,
            P::GrSnap, P::GrTune, P::FzOn, P::FzLevel, P::FzRate, P::FzRoam, P::FzBlend, P::FzArmsMin, P::FzArmsMax, P::FzWidthMin, P::FzWidthMax, P::FzHeightMin, P::FzHeightMax, P::FzDecay, P::FzBlurF, P::FzTune, P::ScRoot, P::ScScale,
            P::StackCopies, P::StackInterval, P::StackFalloff, P::StackDetune, P::StutLen, P::StutRepeats, P::StutStep, P::StutGate, P::PartCount, P::PartBalance, P::PartSmooth, P::KalMix, P::KalCenter, P::KalWidth, P::KalMirror, P::GrReachMin, P::GrReachMax,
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
                if !s.scale.stepped() {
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
        assert_eq!(
            (u.stack_copies, u.stack_interval, u.stack_falloff_db, u.stack_detune),
            (d.stack_copies, d.stack_interval, d.stack_falloff_db, d.stack_detune)
        );
        assert_eq!((u.stut_len_ms, u.stut_repeats, u.stut_step, u.stut_gate), (d.stut_len_ms, d.stut_repeats, d.stut_step, d.stut_gate));
        assert_eq!((u.part_count, u.part_balance, u.part_smooth), (d.part_count, d.part_balance, d.part_smooth));
        assert_eq!((u.kal_mix, u.kal_center_hz, u.kal_width, u.kal_mirror), (d.kal_mix, d.kal_center_hz, d.kal_width, d.kal_mirror));
        assert_eq!(u.spider, d.spider);
        assert_eq!(u.freezer, d.freezer);
        assert_eq!(u.scale, d.scale);
    }

    #[test]
    fn choices_show_their_names() {
        assert_eq!(format(spec(P::GrBlend), 0.0), "Replace");
        assert_eq!(format(spec(P::GrBlend), 2.0), "Add");
        assert_eq!(format(spec(P::GrOn), 1.0), "On");
        assert_eq!(from_norm(spec(P::GrBlend), 0.6), 1.0);
        assert_eq!(format(spec(P::ScRoot), 9.0), "A");
        assert_eq!(format(spec(P::ScScale), 9.0), "Minor pent.");
    }
}
