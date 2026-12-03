//! # spectral-core
//!
//! Spectrogram "shaders" for real-time audio. Audio is turned into a
//! spectrogram (STFT), each new column is passed through a chain of
//! [`Kernel`]s that can read the previous output column (a feedback texture),
//! and the result is turned back into audio (ISTFT).
//!
//! The question behind the project: **if you motion-blur a spectrogram, does it
//! sound like reverb?**

pub mod chain;
pub mod delay;
pub mod frame;
pub mod history;
pub mod kernel;
pub mod kernels;
pub mod order;
pub mod post;
pub mod row_history;
pub mod scale;
pub mod snapshot;
pub mod spider;
pub mod stft;

pub use chain::{default_kernels, default_kernels_seeded, default_post, SpectralChain, SpectralProcessor};
pub use frame::SpectralFrame;
pub use kernel::{BlendMode, FrameCtx, Kernel, KernelIo, PostKernel, SpiderBlend, SpiderParams, Uniforms};
pub use spider::{HeldTrace, Spider, SpiderMode, SpiderTrace};
pub use order::{ChainCell, ChainOrder};
pub use stft::{mode_for, Stft, WindowMode, MIN_M};

/// FFT sizes the plugin offers.
pub const FFT_SIZES: [usize; 4] = [512, 1024, 2048, 4096];
