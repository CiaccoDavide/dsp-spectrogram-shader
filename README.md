<div align="center">

# Spectro Blur

**A real-time spectral effect that treats sound as an image.**<br>
Play a guitar or synth through it, and motion-blur, glow, pixelate, mirror and freeze its spectrogram while you play.

[![Rust](https://img.shields.io/badge/rust-stable-orange?logo=rust)](https://www.rust-lang.org)
[![Formats](https://img.shields.io/badge/plugin-VST3%20%C2%B7%20CLAP-8b5cf6)](#use-in-a-daw)
[![Platform](https://img.shields.io/badge/macOS-arm64%20%C2%B7%20x86__64-lightgrey?logo=apple)](#getting-started)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

<img src="docs/media/screenshot-main.png" alt="Spectro Blur: the Cathedral preset on a fingerpicked guitar, with two frozen snapshots (one muted)" width="900">

</div>

---

## The question

> **What happens to audio if you fade out or motion-blur its spectrogram? Does it behave like a reverb?**

Spectro Blur began as that question and became an instrument. It turns your audio into a spectrogram on the fly with a short-time Fourier transform (STFT). It processes each new column like a fragment shader processes pixels, then turns the image back into sound. The dry signal passes through untouched alongside it.

**The short answer is yes.**
- A per-bin exponential fade along the time axis is exactly the envelope of a reverb tail. The decay you set as an RT60 measures within 10% of the target (Schroeder integration, T30), with any FFT size and window mode.
- What makes it *sound* like a room rather than a ringing oscillator bank is phase. Coherent phase gives a metallic, frozen shimmer. Randomized phase (**Diffusion**) gives the dense, smooth wash of a late reverb.
- From there, every other image operation turns out to be a musical effect too:
  - blurring across frequency becomes chorus and noise
  - a diagonal blur glides the tail in pitch
  - bloom gives loud partials a halo
  - pixelation becomes a stutter and spectral bitcrusher

## Contents

- [Listen](#listen)
- [Features](#features)
- [Getting started](#getting-started)
- [Use in a DAW](#use-in-a-daw)
- [The interface](#the-interface)
- [Controls](#controls)
- [How it works](#how-it-works)
- [Latency](#latency)
- [Performance](#performance)
- [Development](#development)
- [Project layout](#project-layout)
- [Roadmap](#roadmap) · [License](#license) · [Acknowledgements](#acknowledgements)

## Listen

Every sample below is a synthesized source (no third-party audio) played through the real engine with one of the factory presets, exactly as the plugin would process it. The images are spectrograms of the result, on a log frequency axis from 30 Hz to 18 kHz over 10 seconds. Click a name to open the MP3. On GitHub, use the file view's *View raw* or download button to play it.

Regenerate all of them with `cargo run --release -p spectro_blur_demos` (see [Development](#development)).

### Fingerpicked guitar

| | Spectrogram | |
|---|---|---|
| **Dry** | <img src="docs/media/guitar-dry.png" width="480"> | [▶ guitar-dry.mp3](docs/media/guitar-dry.mp3) |
| **Small Room**: a short, damped decay | <img src="docs/media/guitar-small-room.png" width="480"> | [▶ guitar-small-room.mp3](docs/media/guitar-small-room.mp3) |
| **Cathedral**: a 12 s tail with smear | <img src="docs/media/guitar-cathedral.png" width="480"> | [▶ guitar-cathedral.mp3](docs/media/guitar-cathedral.mp3) |
| **Shimmer Heaven**: an octave-up ghost and glow | <img src="docs/media/guitar-shimmer.png" width="480"> | [▶ guitar-shimmer.mp3](docs/media/guitar-shimmer.mp3) |
| **Frozen Drone**: three snapshots taken during the arpeggio | <img src="docs/media/guitar-frozen.png" width="480"> | [▶ guitar-frozen.mp3](docs/media/guitar-frozen.mp3) |

### Synth stabs

| | Spectrogram | |
|---|---|---|
| **Dry** | <img src="docs/media/synth-dry.png" width="480"> | [▶ synth-dry.mp3](docs/media/synth-dry.mp3) |
| **Endless Pad**: a 30 s decay with heavy smear | <img src="docs/media/synth-endless-pad.png" width="480"> | [▶ synth-endless-pad.mp3](docs/media/synth-endless-pad.mp3) |
| **Bloom**: a glow halo in Sum blend mode | <img src="docs/media/synth-bloom.png" width="480"> | [▶ synth-bloom.mp3](docs/media/synth-bloom.mp3) |
| **Rising Smoke**: the tail glides upward | <img src="docs/media/synth-rising-smoke.png" width="480"> | [▶ synth-rising-smoke.mp3](docs/media/synth-rising-smoke.mp3) |

### Drum loop

| | Spectrogram | |
|---|---|---|
| **Dry** | <img src="docs/media/drums-dry.png" width="480"> | [▶ drums-dry.mp3](docs/media/drums-dry.mp3) |
| **Tape Slap**: a 120 ms slapback with a short tail | <img src="docs/media/drums-tape-slap.png" width="480"> | [▶ drums-tape-slap.mp3](docs/media/drums-tape-slap.mp3) |
| **8-bit Ghost**: pixelated and posterized | <img src="docs/media/drums-8bit-ghost.png" width="480"> | [▶ drums-8bit-ghost.mp3](docs/media/drums-8bit-ghost.mp3) |
| **Crystal Edges**: edge detection, sharpen and contrast | <img src="docs/media/drums-crystal-edges.png" width="480"> | [▶ drums-crystal-edges.mp3](docs/media/drums-crystal-edges.mp3) |
| **Mirror World**: the spectrum flipped around 1.2 kHz | <img src="docs/media/drums-mirror-world.png" width="480"> | [▶ drums-mirror-world.mp3](docs/media/drums-mirror-world.mp3) |

## Features

- **A spectral reverb you can see.**
  - Time-axis blur with a true RT60 and frequency-dependent damping.
  - Phase diffusion, from metallic to smooth.
  - Smear, pitch glide and shimmer inside the feedback loop.
- **Image effects as sound effects.** Glow / bloom, sharpen and contrast, edge detection, pixelate in time and frequency, posterize, mirror, warp and wobble, applied after the loop like a post-processing pass.
- **Freeze snapshots.**
  - Capture the current image as a layer that sustains forever while the effect keeps running on your live playing.
  - Up to 8 layers. Mute, unmute or release them one at a time; each fades in and out smoothly.
- **Near-zero latency.**
  - The dry path is direct.
  - The wet path uses low-delay asymmetric STFT windows, down to 1.3 ms, with a gliding **Pre-delay** from 1 to 500 ms.
- **Stereo or mono.** Use left, right, both, or a forced mono sum as the source. The output is always a wide stereo tail.
- **Presets.**
  - 16 factory sounds; save, rename and delete your own.
  - Plain JSON files that are easy to share, and stay compatible as parameters are added.
- **A plugin and a standalone app.**
  - VST3 and CLAP for Ableton Live, Bitwig, Reaper, Studio One, Cubase and more, with tail reporting, bypass, automation and MIDI-triggered freezes.
  - A standalone live app that pairs any input with any output, even a built-in mic with Bluetooth headphones.
- **Real-time safe by construction.** The audio thread never allocates, locks or blocks. Tests check this in every debug build.

## Getting started

You need [Rust](https://rustup.rs) (stable). Everything else is fetched by Cargo.

```sh
git clone https://github.com/CiaccoDavide/dsp-spectrogram-shader.git
cd dsp-spectrogram-shader
```

### The live app

The quickest way to play. Pick the input and output devices in the window's footer.

```sh
cargo run --release -p spectro_blur_live
# or choose devices on start (names can be partial and case-insensitive)
cargo run --release -p spectro_blur_live -- --input "MacBook Pro Microphone" --output "Headphones"
cargo run --release -p spectro_blur_live -- --list
```

The footer has the device pickers and the **ch** channel picker (`1+2`, `3+4`, … or a single input, such as a guitar in input 2). It also has the **Buffer** slider and a live readout:

```
48000 Hz   dry ≈ 3 in + 20 buffer + 12 out = 35 ms   wet +3.0 ms   dsp 6%   glitches 0   drift 0
```

- The input and output devices can be different. An elastic buffer between them absorbs clock drift and Bluetooth bursts.
- Lower **Buffer** until the glitch counter starts climbing, then back off a little.
- Bluetooth headphones add 150–250 ms of their own, which no software can remove. For playing, use wired headphones or an audio interface.
- The app restores your last sound when it starts.

### The plugins

```sh
cargo xtask bundle-universal spectro_blur --release   # VST3 + CLAP, arm64 + x86_64 → target/bundled/
./scripts/install-macos.sh                            # → ~/Library/Audio/Plug-Ins/{VST3,CLAP}
```

The install script moves any previous version into a dated backup folder first. `cargo xtask bundle spectro_blur --release` builds for the current architecture only, which is faster.

## Use in a DAW

| DAW | Format |
|---|---|
| Ableton Live | VST3 (Live doesn't load CLAP) |
| Bitwig Studio, Reaper, Studio One, FL Studio | CLAP or VST3 |
| Cubase, Nuendo | VST3 |
| Logic Pro, GarageBand | Not yet: these need Audio Units |

**Ableton Live:** open *Settings → Plug-Ins*, turn on **Use VST3 Plug-In User Folder**, then **Rescan**. Spectro Blur appears under *Plug-Ins* as an audio effect.

| | |
|---|---|
| **Latency** | Reported as 0, because the dry path is direct. The wet path is delayed by exactly the Pre-delay, which is part of the sound, so no delay compensation is needed. |
| **Tails** | The plugin tells the host how long it rings (Pre-delay + RT60 + Release), so exports, bounces and Ableton's Freeze/Flatten keep the whole tail. While a snapshot is held, it asks the host to keep processing, so a drone sustains after the clip ends. |
| **Automation** | Every knob, plus **Input**, **Bypass**, **Snapshot** and **Clear snapshots**. Snapshot and Clear fire once each time they switch on, so draw a short pulse in the automation lane. |
| **MIDI** | Any note-on takes a snapshot, and note 0 (C-2) releases them all. To freeze in time with a clip, route a MIDI track to the effect (in Ableton: MIDI track → *MIDI To* → the audio track → *Spectro Blur*). |
| **Bypass** | Maps to the host's device on/off. It crossfades over 10 ms and keeps the effect running underneath, so re-enabling it doesn't start from a cold, empty tail. |
| **Project state** | All parameters, plus the selected preset name and the spectrogram palette. |
| **Channels** | Stereo in/out or mono in/out. On a stereo track, the **Input** control picks Stereo, L, R or Sum. |

`./scripts/validate.sh` runs [clap-validator](https://github.com/free-audio/clap-validator), and also [pluginval](https://github.com/Tracktion/pluginval) when it is installed.
- All 33 applicable clap-validator tests pass.
- Four state tests fail because of the plugin framework (nih-plug), not Spectro Blur:
  - It restores every saved value, but notifies the host asynchronously, after the validator has already compared.
  - It doesn't guard against random bytes passed as plugin state.
- The script reports these four separately.

## The interface

<p align="center">
<img src="docs/media/screenshot-pixel.png" alt="8-bit Ghost on a drum loop, Aurora palette" width="49%">
<img src="docs/media/screenshot-smoke.png" alt="Rising Smoke on synth stabs with one snapshot, Ember palette" width="49%">
</p>

- **Header**:
  - the preset bar: ‹ › to step through presets, the menu to browse, **Save**
  - **FFT** size: 512–4096 bins; larger means finer pitch and smoother tails
  - **Blend** mode: *Max* keeps the louder of input and tail, like persistence of vision; *Sum* adds them, like light on film
- **Spectrogram**:
  - The wet output scrolls right to left at a constant 4.8 s per screen, with a frequency scale on the left.
  - Hover to read the frequency and level under the pointer.
  - The title row shows the actual wet delay, a dB colour scale and the palettes (Magma, Aurora, Ember).
  - The dry input runs underneath, with the **Stereo · L · R · Sum** input selector.
- **Frozen**:
  - One tile per snapshot slot, on the same frequency axis as the spectrogram.
  - Held snapshots glow, muted ones are dashed ghosts, and released ones dim as they fade.
  - **Click** a tile to mute or unmute it, its **✕** releases just that snapshot, and **right-click** opens a menu.
  - **Snapshot** captures the current image and **Clear all** releases everything.
- **Modules**: knobs grouped by stage. Drag vertically to turn (hold Shift for fine control), scroll to nudge, double-click to reset.

### Presets

The menu lists 16 factory presets: Init, Small Room, Plate Tail, Cathedral, Endless Pad, Tape Slap, Tight Halo, Shimmer Heaven, Rising Smoke, Falling Ghosts, Bloom, Crystal Edges, 8-bit Ghost, Mirror World, Seasick and Frozen Drone. Your own presets are listed below them.

- **Saving**: **Save** stores the current sound as a new preset. If you've changed one of *your* presets, it overwrites that one; an amber dot next to the name marks unsaved changes.
- **Managing**: the menu can also rename, delete (click twice to confirm), open the folder and rescan it.
- **Files**: user presets are small JSON files keyed by parameter ID:
  - macOS: `~/Library/Application Support/Spectro Blur/Presets`
  - Windows: `%APPDATA%\Spectro Blur\Presets`
  - Linux: `~/.config/spectro-blur/presets`
- **Compatibility**: unknown IDs are ignored, missing ones use the default, and out-of-range values are clamped. Old presets keep loading as parameters are added.

## Controls

| Module | Control | Range (default) | What it does |
|---|---|---|---|
| **Time blur** | Decay (RT60) | 0.1–30 s (3 s) | Time for the tail to fall 60 dB: the length of the time-axis fade |
| | Damping | 0–100% (30%) | Higher frequencies fade faster, like air and wall absorption |
| | Diffusion | 0–100% (100%) | Phase of the tail: 0 rings like a tuned resonator, 100% is a smooth, dense wash |
| **Feedback** | Smear | 0–100% (0%) | Blurs the tail across frequency on every pass: chorus, then noise |
| | Glide | ±24 st/s (0) | Diagonal blur: the tail drifts up or down in pitch |
| | Shimmer | 0–100% (0%) | Feeds an octave-up copy back into the tail |
| **Glow** | Glow | 0–100% (0%) | Bloom: loud partials grow a soft halo in time and frequency |
| | Threshold | −80–0 dB (−30) | Only partials above this level glow |
| | Size | 0–100% (30%) | Halo spread |
| **Freeze** | Max | 1–8 (4) | Snapshots held at once; taking one more releases the oldest |
| | Level | −30–+6 dB (−3) | Snapshot layer level |
| | Release | 0.1–20 s (3 s) | Fade-out time when a snapshot is released or cleared |
| **Shape** | Sharpen | 0–100% (0%) | Unsharp mask across frequency: more tonal and focused |
| | Contrast | ±1 (0) | Expands (+) or flattens (−) the spectrum's dynamics |
| | Edges | 0–100% (0%) | Keeps only what changes: attacks and transitions |
| **Pixel** | Pixel freq | 1–64 bins (1) | Groups bins into blocks: vocoder-like steps |
| | Pixel time | 0–400 ms (0) | Holds each column for this long: stutter |
| | Posterize | 0–100% (0%) | Quantizes levels: spectral bitcrush |
| **Geometry** | Mirror | 0–100% (0%) | Blends in the spectrum flipped around the pivot |
| | Mirror pivot | 100 Hz–8 kHz (1 kHz) | Centre of the flip |
| | Warp | ±1 (0) | Stretches the frequency axis: bell-like, inharmonic |
| | Wobble / Rate | 0–100% (0%) / 0.05–8 Hz (0.5) | Slow, watery motion of the frequency axis |
| **Output** | Mix | 0–100% (50%) | Dry/wet. 50% is both at full level |
| | Output | −30–+12 dB (0) | Output gain |
| | Pre-delay | 1–500 ms (3 ms) | Wet delay. Short values use low-delay windows; see [Latency](#latency) |
| **Header** | FFT | 512 / 1024 / 2048 / 4096 | Frequency resolution versus time resolution |
| | Blend | Max / Sum | How the input combines with the tail |
| **Input strip** | Input | Stereo / L / R / Sum | Which channels feed the effect |

## How it works

```
in ──┬───────────────────────────────────────────────────────── dry ──────────────┐
     │                                                                            (+)── out
     └─ STFT ─▶ [ Shift ▶ Smear ▶ Decay ▶ Phase ] ─▶ Snapshots ─▶ Post FX ─▶ ISTFT ─▶ pre-delay ── wet ┘
                   ▲                             │
                   └──── feedback texture ───────┘   (the previous output column)
```

**Kernels as shaders.** Each STFT hop produces one column of the image.
- The kernels in [`crates/spectral-core/src/kernels`](crates/spectral-core/src/kernels) work like fragment shaders. Each one reads the input column and the *feedback texture* (the previous output column) and writes the next column.
- The decay kernel multiplies each bin by `g = 10^(−3·hop / (RT60·fs))` every frame, the per-hop gain that makes a 60 dB fall take exactly RT60 seconds. It then blends the input in with *Max* or *Sum*.
- Phase comes from a phase vocoder: each bin advances at its measured frequency, plus random jitter scaled by Diffusion.

**Post FX.** The effects in [`post/`](crates/spectral-core/src/post) run after the loop, like bloom in a game renderer. They shape what you hear but never feed back into the tail, so a strong glow can't run away.

**Snapshots.** A snapshot stores a column's magnitudes and each bin's true phase advance. It then resynthesizes that column on every frame, so it rings at the right pitch indefinitely. Snapshots enter after the loop and before Post FX, so glow, warp and the rest affect them too.

**Time is always in seconds.**
- Every time-dependent operation is normalized to a reference frame of 256 samples at 48 kHz: decay, smear, glide, glow, pixel hold, edge memory and fades.
- So the sound doesn't change when the FFT size or window mode changes, and tails and snapshots carry over a switch without a jump in pitch or level.
- Random-phase (noise-like) content is gain-compensated per window mode, because it overlap-adds differently from tones.

**Real-time safety.** Everything is allocated up front.
- Parameters, triggers and spectrogram columns cross between threads only through atomics and lock-free ring buffers.
- A debug-only test wraps the whole audio path, including snapshots, window switches and per-slot commands, in [`assert_no_alloc`](https://crates.io/crates/assert_no_alloc).

## Latency

The dry signal goes straight to the output. The wet signal's delay is the **Pre-delay** knob:

- **When Pre-delay is at least one FFT window (N samples)**, the STFT uses classic symmetric `√hann` windows at hop N/4.
- **When it is shorter**, the STFT switches to *low-delay asymmetric windows* (after Mauler & Martin).
  - A long analysis window keeps all N samples of frequency resolution, while a short synthesis window of 2M samples at hop M brings the latency down to 2M.
  - The engine picks the largest M that fits. The minimum is 64 samples, about 1.3 ms at 48 kHz.
- A delay line pads the rest to the exact value.
  - Moving the knob glides the delay like tape.
  - Crossing a window boundary ducks the wet signal for 10 ms, so it never clicks.

The spectrogram header shows the resulting wet delay ("wet +3.0 ms"). The live app's footer adds up the device side as `dry ≈ in + buffer + out`.

## Performance

`cargo bench -p spectral-core` measured these times per 512-sample mono block on an Apple Silicon laptop. Everything is on except freeze. The real-time budget for 512 samples at 48 kHz is 10.7 ms.

| Mode | FFT 1024 | FFT 2048 | FFT 4096 |
|---|---|---|---|
| Classic windows | 38 µs | 43 µs | 52 µs |
| Low-delay, M = 64 (2.7 ms) | | 0.40 ms | 0.76 ms |
| Low-delay, M = 32 (1.3 ms) | | 0.79 ms | 1.6 ms |

Classic mode costs under 0.5% of a core per channel. The shortest Pre-delay settings run many more frames per second; at FFT 4096 that is up to about 15% of a core per channel.

## Development

```sh
cargo test --workspace --release                 # everything
cargo test -p spectral-core --test no_alloc      # the allocation check (debug builds only)
cargo bench -p spectral-core                     # chain benchmarks
./scripts/validate.sh                            # plugin validators
cargo build -p spectro_blur --features assert_process_allocs # panic if process() allocates (debug)
```

**What the tests cover:**
- **STFT identity**: with an empty chain, the output is the input delayed by exactly N (classic) or 2M (low-delay), with error below −90 dB, for every N and M.
- **Reverb behaviour**: the measured RT60 is within 10% of the setting, in Max and Sum modes and in low-delay mode. 60 s of noise with every feedback control at maximum stays bounded.
- **Kernels and post FX**:
  - glide moves pitch and shimmer adds an octave
  - glow, its threshold, contrast, sharpen, edges, mirror and posterize
  - pixel time holds for the same number of milliseconds in both window modes
  - a warped 2 kHz sine comes out as a clean 4 kHz sine
- **Pre-delay**: the delay is exact on both sides of N, gliding never jumps, and a window switch keeps tails and snapshots at the same pitch and level.
- **Snapshots**:
  - a snapshot holds within 1 dB for 5 s
  - Max replaces the oldest
  - Clear fades out over Release
  - releasing one leaves the others alone
  - mute and unmute return a snapshot at the same pitch and level
  - stale commands are ignored
- **Engine and host**:
  - a full-scale sine reads 0 dB in every window mode
  - the spectrogram scrolls at a fixed rate
  - input routing works, and mode and bypass switches never click
  - tail and KeepAlive reporting, rising-edge automation, and saved UI state
  - presets on disk: save, rename, delete and tolerant loading
  - live buffer sizing and channel choices

**Regenerating the media in this README:**

```sh
cargo run --release -p spectro_blur_demos            # docs/media/*.mp3 + *.png (needs lame or ffmpeg)
cargo run --release -p spectro_blur_live -- --demo guitar --preset Cathedral --palette Magma \
    --snap 1.6,2.8 --mute-first --screenshot docs/media/screenshot-main.png --after 6.5
```

Demo mode plays a synthesized source through the engine at real-time pace instead of using an audio device. It runs the script (snapshots, mutes), then saves the window's own framebuffer and closes. Screenshots are taken at 2× and downscaled to 1600 px with `sips -Z 1600`.

## Project layout

```
crates/
  spectral-core/   DSP engine, no UI or plugin dependencies
    src/stft.rs        streaming STFT/ISTFT, classic and low-delay windows
    src/chain.rs       kernel chain, feedback texture, SpectralProcessor (pre-delay, window switching)
    src/kernels/       decay, phase, smear, shift
    src/post/          glow, contrast, edges, pixelate, posterize, warp
    src/snapshot.rs    freeze snapshots
    src/delay.rs       gliding pad delay line
  plugin/          the VST3/CLAP plugin and everything shared with the live app
    src/engine.rs      dry/wet routing, input modes, bypass, tail, snapshot commands
    src/specs.rs       the one parameter table both hosts are built from
    src/presets.rs     factory presets and the user preset library
    src/demo.rs        synthesized demo instruments
    src/ui/            egui interface: layout, knobs, spectrogram view, preset bar, theme
  live/            standalone app: cpal I/O with an elastic buffer, device and channel pickers, demo mode
  demos/           renders the README's sound samples and spectrograms
scripts/           install-macos.sh, validate.sh
xtask/             nih-plug bundler (cargo xtask bundle …)
```

## Roadmap

Planned work is tracked in the [epic issue](../../issues/8). Next up:
- Audio Units for Logic and GarageBand
- signed and notarized releases
- a Python notebook comparing the spectral blur against measured room impulse responses ([#6](../../issues/6))
- live-coded, hot-reloadable kernels ([#7](../../issues/7))

## License

[MIT](LICENSE)

## Acknowledgements

- [nih-plug](https://github.com/robbert-vdh/nih-plug) for the plugin framework and bundler
- [egui](https://github.com/emilk/egui) for the interface
- [cpal](https://github.com/RustAudio/cpal) for audio I/O
- [realfft](https://github.com/HEnquist/realfft) for the FFTs
- [rtrb](https://github.com/mgeier/rtrb) for the lock-free ring buffers
- D. Mauler and R. Martin, *A low delay, variable resolution, perfect reconstruction spectral analysis-synthesis system for speech enhancement* (EUSIPCO 2007), for the asymmetric windows
- M. R. Schroeder, *New method of measuring reverberation time* (JASA 1965), for the RT60 measurement used in the tests
