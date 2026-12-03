<p align="center"><img src="../assets/icon/icon-256.png" width="96" alt=""></p>

# Spectromorph Owner's Manual

*Spectrogram shader: real-time spectral effects as a VST3/CLAP plug-in and a live app.*
This is the Markdown edition of the manual; the print edition is [Spectromorph-Manual.pdf](Spectromorph-Manual.pdf). Both have the same content.

## Contents

1. [Introduction](#1-introduction): what Spectromorph is, main features, important notes
2. [Getting started](#2-getting-started): installing the plug-ins, the live app, DAW compatibility
3. [Panel descriptions](#3-panel-descriptions): every control on the screen, numbered
4. [Signal flow](#4-signal-flow): the order every spectrogram column goes through
5. [The sound modules](#5-the-sound-modules): every module with its card, its controls and a click track before and after it
6. [The effect chain](#6-the-effect-chain): the rack, adding, removing and reordering effects, Loop FX
7. [Presets](#7-presets): the 53 factory presets, saving your own, the file format
8. [DAW and MIDI](#8-daw-and-midi): automation, MIDI implementation, tails, latency
9. [Appendix](#9-appendix): troubleshooting, specifications, parameter list

About this manual: it covers both ways to run Spectromorph, the **plug-in** (VST3 and CLAP) inside a DAW and the standalone **live app**. The two share the same engine, the same interface and the same presets; where they differ, the text says so. Names of on-screen controls are in **bold**, numbers such as ⑩ refer to the panel picture in chapter 3, and defaults are given in brackets after each range, for example *0.1–30 s (3 s)*.

> **Memo:** the screenshots show the plug-in window. The live app adds a footer with the audio device pickers and a latency readout (see [Getting started](#2-getting-started)); everything above the footer is identical.

---

## 1. Introduction

### Sound, treated as an image

Spectromorph turns your audio into a spectrogram while you play, runs image effects over it the way a graphics card runs shaders over pixels, and turns the picture back into sound.

It began as a question: *what happens to audio if you fade out, or motion-blur, its spectrogram?* The answer is that it becomes a reverb. A per-frequency exponential fade along the time axis is exactly the envelope of a reverb tail, and the decay you set in seconds measures within 10% of the target. Randomizing the phase of the tail (**Diffusion**) is what makes it sound like a room instead of a bank of ringing resonators.

Every other image operation turns out to be a musical effect too: blurring across frequency becomes chorus and noise, a diagonal blur makes the tail glide in pitch, bloom gives loud partials a halo, and pixelation becomes a stutter and a spectral bitcrusher.

### Main features

| | |
|---|---|
| **A reverb you can see** | A time-axis blur with a true RT60, frequency-dependent damping and phase diffusion, from metallic to smooth. |
| **Motion in the loop** | Smear, pitch glide and an octave-up shimmer inside the feedback loop. |
| **Fourteen image effects** | Edges, Shape, Pixelate, Posterize, Geometry and Glow, plus Band displace, Gradient fold, Dither, Scanlines, Stack, Stutter, Partials and Kaleidoscope. |
| **Your rack** | Add and remove effects, drag the cards to reorder them, switch each one on or off. Saved with presets and projects. |
| **Loop FX (experimental)** | Drop an effect inside the feedback loop so it acts again on every repeat of the tail. |
| **Freeze** | Capture the current image as a layer that sustains forever. Up to 8 layers, each muted or released on its own. |
| **Near-zero latency** | The dry path is direct; the wet path can be as short as 1.3 ms with low-delay windows. |
| **Plug-in and live app** | VST3 and CLAP with automation, tail reporting and MIDI freezes; a standalone app for any input and output. |
| **53 factory presets** | Reverbs, motion, image effects, reordered chains and Loop FX, plus your own as plain JSON files. |
| **Real-time safe** | The audio thread never allocates, locks or waits. Tests check this in every debug build. |

### Important notes

> [!WARNING]
> **Protect your hearing.** Long decays build up. With **Decay** near 30 s, **Blend** set to **Sum**, and **Glow** or **Shimmer** turned up, the tail can grow much louder than the dry signal and keep sounding after you stop playing. Start with a low monitoring level and raise it gradually. Snapshots sustain forever until you release them.

> [!NOTE]
> **Latency.** Spectromorph adds no latency to the dry signal. The wet signal is delayed by exactly the **Pre-delay** setting (1–500 ms), which is part of the sound. Your audio interface and buffer size add their own delay on top. Bluetooth headphones add 150–250 ms that no software can remove: for playing an instrument through the live app, use wired headphones or an audio interface.

> [!NOTE]
> **Loop FX is experimental.** Effects placed inside the feedback loop act on every repeat of the tail, so their character compounds. An energy guard keeps the loop from running away, and the **Decay** time always bounds the tail, but some combinations narrow the sound to a few partials very quickly. See [chapter 6](#6-the-effect-chain).

> [!NOTE]
> **CPU.** At the normal window settings Spectromorph uses well under 1% of one core per channel. Very short **Pre-delay** values switch to low-delay windows, which run many more frames per second: at FFT 4096 that can reach about 15% of a core per channel.

### What's in the package

| Item | Where it goes |
|---|---|
| Spectromorph.vst3 | `~/Library/Audio/Plug-Ins/VST3` |
| Spectromorph.clap | `~/Library/Audio/Plug-Ins/CLAP` |
| spectromorph_live | The standalone app, run from the project folder or copied anywhere |
| Factory presets | Built in. Your own presets are saved in `~/Library/Application Support/Spectromorph/Presets` |

---

## 2. Getting started

### Build and install the plug-ins

You need Rust (stable), from [rustup.rs](https://rustup.rs). Cargo fetches everything else.

```sh
git clone https://github.com/CiaccoDavide/dsp-spectrogram-shader.git
cd dsp-spectrogram-shader
cargo xtask bundle-universal spectromorph --release
./scripts/install-macos.sh
```

The install script moves any previous version into a dated backup folder first.

### Ableton Live

1. Open *Settings → Plug-Ins*.
2. Turn on **Use VST3 Plug-In User Folder**, then **Rescan**.
3. Spectromorph appears under *Plug-Ins* as an audio effect. Drop it on an audio track.

### Start the live app

```sh
cargo run --release -p spectromorph_live
# choose devices on start (partial names work)
cargo run --release -p spectromorph_live -- --input "MacBook Pro Microphone" --output "Headphones"
# list the devices
cargo run --release -p spectromorph_live -- --list
```

The footer has the device pickers, the **ch** channel picker (`1+2`, `3+4`, or a single input such as a guitar in input 2) and the **Buffer** slider. The app restores your last sound when it starts.

```
48000 Hz  dry ≈ 3 in + 20 buffer + 12 out = 35 ms
          wet +3.0 ms  dsp 6%  glitches 0  drift 0
```

Lower **Buffer** until the glitch counter starts climbing, then back off a little. Input and output can be different devices; an elastic buffer between them absorbs clock drift.

### DAW compatibility

| DAW | Format | Notes |
|---|---|---|
| Ableton Live | VST3 | Live doesn't load CLAP |
| Bitwig Studio, Reaper, Studio One, FL Studio | CLAP or VST3 | |
| Cubase, Nuendo | VST3 | |
| Logic Pro, GarageBand | — | Not yet: these need Audio Units |

### First sound in four steps

1. Insert Spectromorph on a guitar, synth or drum track (or start the live app with your instrument as the input).
2. Play. With the **Init** preset you hear a 3-second hall tail at 50% mix, and see it on the spectrogram.
3. Step through the factory presets with **‹** and **›** in the preset bar.
4. Press **Snapshot** while a chord rings. The chord keeps sounding under whatever you play next; click its tile to mute it.

---

## 3. Panel descriptions

<img src="media/screenshot-main.png" alt="The Spectromorph window" width="100%">

### Header

1. **Preset bar**: **‹** and **›** step through the presets; click the name to open the menu (factory presets, your presets, rename, delete, open folder). The small label says *FACTORY* or *USER*, and an amber dot marks unsaved changes.
2. **Save**: stores the current sound as a new preset, or overwrites the user preset you're editing.
3. **FFT**: window size: 512, 1024, 2048 or 4096 samples. Larger sizes give finer pitch and smoother tails; smaller sizes keep transients sharper. The default, 4096, is fine enough (about 12 Hz) to keep the harmonics of a low guitar note apart. Switching never clicks, and tails carry over.
4. **Blend**: how new input combines with the tail. **Sum** (the default) adds the input's energy, like light on film or sound in a room: held notes build the tail up, short clicks barely touch it. **Max** keeps the louder of the two, like persistence of vision: every peak, clicks and pick attacks included, is held at full level.

### Spectrogram and Frozen

5. **Spectrogram**: the wet output, scrolling right to left at 4.8 s per screen, on a log frequency scale from 30 Hz to 18 kHz. It is drawn in time with what you hear: each column appears at the right edge when its sound comes out, one Pre-delay after it was computed, so the copies, holds and tails you see are the ones you hear. It shows the wet signal at full level; **Mix** sets how loud that is against the dry. Hover to read the frequency and level under the pointer.
6. **Wet delay readout**: the actual delay of the wet signal, which follows **Pre-delay**.
7. **Level scale and palettes**: the dB colour scale, and the palette buttons: **Magma**, **Aurora**, **Ember**. The palette is saved with the project.
8. **Input strip**: the dry input, scrolling under the output, with the **Stereo · L · R · Sum** input selector. It picks which channels feed the effect; the output is always a wide stereo tail.
9. **Frozen tiles**: one tile per snapshot slot, on the same frequency axis. Held snapshots glow, muted ones are dashed ghosts, released ones dim as they fade. **Click** a tile to mute or unmute it; its **✕** releases just that one; **right-click** for a menu. The counter shows *held / max · muted*.
10. **Snapshot**: captures the current image as a new frozen layer.
11. **Clear all**: releases every snapshot; each fades out over **Release**.

### Modules

The modules are laid out as the signal chain they control, left to right.

12. **Feedback loop**: row 1, inside the bracket: **Feedback** ▸ **Time blur** ▸ ↺. Everything in the bracket runs on every repeat of the tail.
13. **Freeze**: snapshot settings: how many are held, their level and their release time.
14. **Loop FX / Reset order**: **Loop FX** opens a drop zone inside the loop bracket (experimental). **Reset order** appears when the rack differs from the default.
15. **Output**: mix, output gain and pre-delay.
16. **Image FX rack**: one card per effect in the rack, in the order they run. Drag a card by its title to move it; an accent bar shows where it will land. **+** at the end adds an effect.
17. **On / off**: the **⏻** button switches that effect off. Its knobs keep their values; the card dims.
18. **Card title**: the drag handle (a grip appears on hover). **Right-click** for Move left, Move right, Move into loop, Switch off, Remove from rack and Reset effect order.
19. **Knobs**: drag vertically to turn, hold <kbd>Shift</kbd> for fine control, scroll to nudge, double-click to reset to the default. The value is printed under the name.

---

## 4. Signal flow

```
in ──┬───────────────────────────────────────────────────── dry (direct, no latency) ──────────┐
     │                                                                                        (+)── out
     └─ STFT ─▶ [ Shift ▶ Smear ▶ Decay ▶ Phase ▶ (Loop FX) ] ─▶ (+) Snapshots ─▶ Image FX ─▶ ISTFT ─▶ Pre-delay ─▶ Mix · Gain ── wet ┘
                   ▲                                         │
                   └──── the previous output column feeds the next frame

Image FX, default rack:  Edges ▶ Shape ▶ Pixelate ▶ Posterize ▶ Geometry ▶ Glow   (drag to reorder)
         add with +:     Displace · Fold · Dither · Scanlines
                         Stack · Stutter · Partials · Kaleidoscope
```

The dry path goes straight to the output. The wet path is processed one spectrogram column at a time, then mixed back in. The order every column goes through:

1. **The feedback loop.** The previous output column is shifted in pitch (**Glide**, **Shimmer**), smeared across frequency (**Smear**), faded (**Decay**, **Damping**) and blended with the new input (**Blend**), then given new phase (**Diffusion**). Any effects you placed in the loop run last.
2. **Snapshots** are added on top. They never feed back into the tail, but the image effects do act on them.
3. **Image FX**, the effects in the rack, in the order of the cards. By default: Edges ▸ Shape ▸ Pixelate ▸ Posterize ▸ Geometry ▸ Glow, so bloom comes last, as in a renderer.
4. Back to audio, then **Pre-delay**, **Mix** and **Output**.

> **Time is always in seconds.** Decay, smear, glide, glow, pixel hold and every fade are defined in seconds, not in frames. Changing the **FFT** size or the **Pre-delay** (which can change the window mode) doesn't change the sound's timing, and tails and snapshots carry across the switch without a jump.

---

## 5. The sound modules

<!-- BEGIN:modules -->
### The feedback loop, Freeze and Output

The two cards inside the **Feedback loop** bracket shape the tail. Everything there runs again on every repeat, so small settings add up over time. Freeze and Output sit after the loop.

The pictures: a metronome click track (an impulse plus a short 1 kHz ping, 1.5 kHz on the first beat) played through a short, wet-only tail (Decay 0.4 s, Mix 100%, FFT 1024, Max blend, 3 ms pre-delay). **Before** has the module's own knobs at their defaults; **After** uses the settings on the card. Spectrograms span 6 s and 30 Hz–18 kHz.

#### Feedback

*Row 1 · in the loop*

<img src="manual/fx/feedback-card.png" alt="The Feedback card" height="110">

Moves the tail around on every repeat: blurs it across frequency, slides it in pitch, or feeds an octave-up copy back in. In the picture each click's tail spreads, drifts upward and grows a ghost an octave higher.

| Control | Range (default) | What it does |
|---|---|---|
| Smear | 0–100% (0%) | Blurs the tail across frequency on every pass. Low values add a chorus-like shimmer; high values turn the tail into coloured noise. |
| Glide | ±24 st/s (0) | A diagonal blur: the tail drifts up (positive) or down (negative) in pitch, measured in semitones per second. |
| Shimmer | 0–100% (0%) | Feeds an octave-up copy back into the tail, so a ghost climbs out of it, octave after octave. |

<table><tr>
<td width="50%"><img src="manual/fx/feedback-before.png" alt="Before: Feedback at its defaults"></td>
<td width="50%"><img src="manual/fx/feedback-after.png" alt="After: Smear 40%, Glide +12 st/s, Shimmer 40%, Decay 1.5 s"></td>
</tr><tr>
<td><sub>Before: Feedback at its defaults</sub></td>
<td><sub>After: Smear 40%, Glide +12 st/s, Shimmer 40%, Decay 1.5 s</sub></td>
</tr></table>

#### Time blur

*Row 1 · in the loop*

<img src="manual/fx/time-blur-card.png" alt="The Time blur card" height="110">

The reverb itself: a blur along the time axis. Each column of the spectrogram fades into the next, so every click grows a tail that falls 60 dB in **Decay** seconds, darker at the top with **Damping**.

| Control | Range (default) | What it does |
|---|---|---|
| Decay (RT60) | 0.1–30 s (3 s) | The time for the tail to fall by 60 dB: the length of the fade along the time axis. Under a second sounds like a room; above 10 s, like a cathedral or a pad. |
| Damping | 0–100% (30%) | High frequencies fade faster than low ones, like air and wall absorption. 0% keeps the tail bright. |
| Diffusion | 0–100% (35%) | The phase of the tail. At 0% each frequency keeps its exact phase and rings like a tuned, metallic resonator. Up to 70% each partial drifts slowly in pitch, by a few cents, with its bins locked together: notes ring on at their pitch, chorused like a hall, and fade over the Decay. Above 70% random phase takes over, and at 100% the tail is a smooth, dense noise wash. |

<table><tr>
<td width="50%"><img src="manual/fx/time-blur-before.png" alt="Before: the dry click track"></td>
<td width="50%"><img src="manual/fx/time-blur-after.png" alt="After: Decay 3 s, Damping 60%, Diffusion 35%"></td>
</tr><tr>
<td><sub>Before: the dry click track</sub></td>
<td><sub>After: Decay 3 s, Damping 60%, Diffusion 35%</sub></td>
</tr></table>

#### Freeze

*Row 1 · after the loop*

<img src="manual/fx/freeze-card.png" alt="The Freeze card" height="110">

A snapshot captures one column, magnitudes and each bin's true pitch, and plays it back on every frame, so it rings for as long as you like. In the picture, the column taken just after the first click becomes a steady band under the clicks that follow.

| Control | Range (default) | What it does |
|---|---|---|
| Max | 1–8 (4) | How many snapshots are held at once. Taking one more releases the oldest. |
| Level | −30 to +6 dB (−3 dB) | The level of the snapshot layer. |
| Release | 0.1–20 s (3 s) | Fade-out time when a snapshot is released or cleared. |

<table><tr>
<td width="50%"><img src="manual/fx/freeze-before.png" alt="Before: Freeze at its defaults"></td>
<td width="50%"><img src="manual/fx/freeze-after.png" alt="After: One snapshot just after the first click, Level 0 dB"></td>
</tr><tr>
<td><sub>Before: Freeze at its defaults</sub></td>
<td><sub>After: One snapshot just after the first click, Level 0 dB</sub></td>
</tr></table>

#### Output

*Row 1 · right*

<img src="manual/fx/output-card.png" alt="The Output card" height="110">

Mixes the wet image back with the dry signal and sets the wet delay. In the picture, the dry clicks come first and the wet tail follows 150 ms later.

| Control | Range (default) | What it does |
|---|---|---|
| Mix | 0–100% (50%) | Dry/wet balance. At 50%, both are at full level; above it the dry signal fades, below it the wet one does. |
| Output | −30 to +12 dB (0 dB) | Output gain. |
| Pre-delay | 1–500 ms (95 ms) | The delay of the wet signal. Moving it glides the delay like tape. The default is long enough for the classic window at FFT 4096, which keeps the tail's pitches exact. Short values switch to low-delay windows (see [Latency](#latency-and-pre-delay)). |

<table><tr>
<td width="50%"><img src="manual/fx/output-before.png" alt="Before: Output at its defaults"></td>
<td width="50%"><img src="manual/fx/output-after.png" alt="After: Mix 50%, Pre-delay 150 ms"></td>
</tr><tr>
<td><sub>Before: Output at its defaults</sub></td>
<td><sub>After: Mix 50%, Pre-delay 150 ms</sub></td>
</tr></table>

#### How the decay works

On every frame, each frequency bin of the previous output is multiplied by the gain that makes a 60 dB fall take exactly **Decay** seconds, then combined with the new input using **Blend**. In tests, the measured RT60 lands within 10% of the setting in every FFT size and window mode.

> **Tips**
> - For a hall that sustains notes (guitar, keys, voice), keep **Diffusion** around 30–50%, add a little **Damping**, and keep the FFT at 4096 with a Pre-delay of 85 ms or more, as **Init** and **Guitar Hall** do: smaller windows can't keep the harmonics of low notes apart. Above 70% the tail turns into a noise wash; at 0% it rings like metal.
> - **Glide** at ±3–8 st/s with a long decay gives rising smoke or falling ghosts. Combine a little **Smear** to soften the steps.
> - **Sum** blend builds the tail from what you hold, like a room: a sustained note fills it and a pick attack hardly does. **Max** holds every peak at full level, clicks included, which suits drums and glitchy sounds. With Sum, long decays build up more: lower **Mix** or **Output** to compensate.

#### Working with snapshots

| To… | Do this |
|---|---|
| Freeze what's sounding | Press **Snapshot**, send any MIDI note (plug-in), or automate the **Snapshot** parameter |
| Mute or unmute one layer | Click its tile. It fades out and back in at the same pitch and level |
| Release one layer | Click the **✕** on its tile, or right-click the tile |
| Release everything | **Clear all**, MIDI note 0 (C−2), or automate **Clear snapshots** |

> **Memo:** in a DAW, Spectromorph asks the host to keep processing while a snapshot is held, so a drone sustains after the clip ends. Release the snapshots to let the track go quiet.

### Image FX

The image effects work like post-processing in a game renderer: they shape what you hear, but in their normal place they don't feed back into the tail. The first six make up the default rack and are described in their default order; four more can be added with **+** ([Image FX II](#image-fx-ii)). [Chapter 6](#6-the-effect-chain) explains how to change the rack. Most are off at their default value, so a card only does something once you turn its main knob up.

#### Edges

*Default position 1*

<img src="manual/fx/edges-card.png" alt="The Edges card" height="110">

Edge detection along time: keeps only what changes. In the picture the tails disappear and only the click attacks are left.

| Control | Range (default) | What it does |
|---|---|---|
| Edges | 0–100% (0%) | Keeps only what changes, the attacks and transitions, and removes the steady parts. |

<table><tr>
<td width="50%"><img src="manual/fx/edges-before.png" alt="Before: Edges at its defaults"></td>
<td width="50%"><img src="manual/fx/edges-after.png" alt="After: Edges 100%, Decay 1 s"></td>
</tr><tr>
<td><sub>Before: Edges at its defaults</sub></td>
<td><sub>After: Edges 100%, Decay 1 s</sub></td>
</tr></table>

#### Shape

*Default position 2*

<img src="manual/fx/shape-card.png" alt="The Shape card" height="110">

Sharpens and adds contrast across frequency. In the picture the tails narrow onto their loudest partials.

| Control | Range (default) | What it does |
|---|---|---|
| Sharpen | 0–100% (0%) | An unsharp mask across frequency. Peaks stand out from their neighbours: the sound becomes more tonal and focused. |
| Contrast | ±1 (0) | Expands (+) or flattens (−) the dynamics of the spectrum. Positive values leave only the loudest partials; negative values bring up the quiet ones. |

<table><tr>
<td width="50%"><img src="manual/fx/shape-before.png" alt="Before: Shape at its defaults"></td>
<td width="50%"><img src="manual/fx/shape-after.png" alt="After: Sharpen 70%, Contrast +0.6, Decay 1 s"></td>
</tr><tr>
<td><sub>Before: Shape at its defaults</sub></td>
<td><sub>After: Sharpen 70%, Contrast +0.6, Decay 1 s</sub></td>
</tr></table>

#### Pixelate

*Default position 3*

<img src="manual/fx/pixelate-card.png" alt="The Pixelate card" height="110">

Lowers the image's resolution in frequency and time. In the picture each tail becomes a stack of blocks, held for 120 ms at a time.

| Control | Range (default) | What it does |
|---|---|---|
| Px freq | 1–64 bins (1) | Groups neighbouring frequency bins into blocks. The spectrum becomes a staircase: vocoder-like and lo-fi. 1 is off. |
| Px time | 0–400 ms (0) | Holds each column for this long before taking a new one: a rhythmic stutter. 0 is off. |

<table><tr>
<td width="50%"><img src="manual/fx/pixelate-before.png" alt="Before: Pixelate at its defaults"></td>
<td width="50%"><img src="manual/fx/pixelate-after.png" alt="After: Px freq 12 bins, Px time 120 ms"></td>
</tr><tr>
<td><sub>Before: Pixelate at its defaults</sub></td>
<td><sub>After: Px freq 12 bins, Px time 120 ms</sub></td>
</tr></table>

#### Posterize

*Default position 4*

<img src="manual/fx/posterize-card.png" alt="The Posterize card" height="110">

Reduces the number of levels, like reducing the colours of an image. In the picture the smooth fade of each tail turns into flat bands.

| Control | Range (default) | What it does |
|---|---|---|
| Posterize | 0–100% (0%) | Quantizes levels to fewer steps: a spectral bitcrusher. |

<table><tr>
<td width="50%"><img src="manual/fx/posterize-before.png" alt="Before: Posterize at its defaults"></td>
<td width="50%"><img src="manual/fx/posterize-after.png" alt="After: Posterize 100%, Decay 1 s"></td>
</tr><tr>
<td><sub>Before: Posterize at its defaults</sub></td>
<td><sub>After: Posterize 100%, Decay 1 s</sub></td>
</tr></table>

#### Geometry

*Default position 5*

<img src="manual/fx/geometry-card.png" alt="The Geometry card" height="110">

Bends the frequency axis: flips it around a pivot, stretches it, or makes it wobble. In the picture the 1 kHz and 1.5 kHz pings gain mirror images and move apart.

| Control | Range (default) | What it does |
|---|---|---|
| Mirror | 0–100% (0%) | Blends in the spectrum flipped around the pivot: lows become highs and highs become lows, an inharmonic shadow of the sound. |
| Pivot | 100 Hz–8 kHz (1 kHz) | The centre of the flip. |
| Warp | ±1 (0) | Stretches (+) or squeezes (−) the frequency axis, so harmonics no longer line up: bell-like and inharmonic. |
| Wobble | 0–100% (0%) | Slow, watery motion of the frequency axis. |
| Rate | 0.05–8 Hz (0.5 Hz) | Speed of the wobble. |

<table><tr>
<td width="50%"><img src="manual/fx/geometry-before.png" alt="Before: Geometry at its defaults"></td>
<td width="50%"><img src="manual/fx/geometry-after.png" alt="After: Mirror 60% around 1 kHz, Warp +0.3"></td>
</tr><tr>
<td><sub>Before: Geometry at its defaults</sub></td>
<td><sub>After: Mirror 60% around 1 kHz, Warp +0.3</sub></td>
</tr></table>

#### Glow

*Default position 6*

<img src="manual/fx/glow-card.png" alt="The Glow card" height="110">

Bloom, as in a renderer: loud partials grow a soft halo in time and frequency. In the picture every tail swells into a wide, bright cloud.

| Control | Range (default) | What it does |
|---|---|---|
| Glow | 0–100% (0%) | Bloom: loud partials grow a soft halo in time and frequency, like bright lights in a photo. |
| Thresh | −80 to 0 dB (−30 dB) | Only partials above this level glow. Lower it to make more of the sound bloom. |
| Size | 0–100% (30%) | How far the halo spreads. |

<table><tr>
<td width="50%"><img src="manual/fx/glow-before.png" alt="Before: Glow at its defaults"></td>
<td width="50%"><img src="manual/fx/glow-after.png" alt="After: Glow 80%, Threshold −45 dB, Size 60%"></td>
</tr><tr>
<td><sub>Before: Glow at its defaults</sub></td>
<td><sub>After: Glow 80%, Threshold −45 dB, Size 60%</sub></td>
</tr></table>

### Image FX II

Eight more effects that treat the spectrogram as an image: four that reshape it, and four that copy, split or tile it. They aren't in the default rack: add them with the **+** slot at the end of the Image FX row ([chapter 6](#6-the-effect-chain)).

#### Displace

*Band displace · add with +*

<img src="manual/fx/displace-card.png" alt="The Displace card" height="110">

Splits the spectrum into bands and delays each one, like displaced lines in a glitched image: a spectral delay. In the picture the highs arrive later than the lows, so every click bends into a rising chirp.

| Control | Range (default) | What it does |
|---|---|---|
| Time | 0–1000 ms (0) | The longest delay. 0 is off. |
| Bands | 2–32 (8) | Number of bands, evenly spaced on a log-frequency axis from 30 Hz up. |
| Shape | ±1 (0) | −1 delays the lows most, 0 gives each band a random delay, +1 delays the highs most. In between, a mix. |
| Rate | 0–4 Hz (0) | How often the random pattern re-rolls. Each band glides to its new delay, so it never clicks. 0 keeps the pattern fixed. |

<table><tr>
<td width="50%"><img src="manual/fx/displace-before.png" alt="Before: Displace at its defaults"></td>
<td width="50%"><img src="manual/fx/displace-after.png" alt="After: Time 300 ms, 16 bands, Shape +1 (highs late)"></td>
</tr><tr>
<td><sub>Before: Displace at its defaults</sub></td>
<td><sub>After: Time 300 ms, 16 bands, Shape +1 (highs late)</sub></td>
</tr></table>

#### Fold

*Gradient fold · add with +*

<img src="manual/fx/fold-card.png" alt="The Fold card" height="110">

Pushes the levels through a repeating gradient: they reach the top N times faster and loop back. A spectral wavefolder. In the picture the loudest part of each tail wraps around into bright contour arcs.

| Control | Range (default) | What it does |
|---|---|---|
| Fold | 1–8× (1×) | How many times the level gradient repeats. Loud partials cycle down to quiet and up again. 1× is off. |
| Shape | 0–100% (0%) | Smooth triangle fold (0%) to hard saw wrap (100%), where levels jump back to the bottom: contour rings. |
| Floor | −96 to −24 dB (−72 dB) | Levels this far below each column's loudest bin are left alone, so the noise floor is never lifted. |

<table><tr>
<td width="50%"><img src="manual/fx/fold-before.png" alt="Before: Fold at its defaults"></td>
<td width="50%"><img src="manual/fx/fold-after.png" alt="After: Fold 3×, Shape 100% (saw), Floor −60 dB, Decay 1 s"></td>
</tr><tr>
<td><sub>Before: Fold at its defaults</sub></td>
<td><sub>After: Fold 3×, Shape 100% (saw), Floor −60 dB, Decay 1 s</sub></td>
</tr></table>

#### Dither

*Add with +*

<img src="manual/fx/dither-card.png" alt="The Dither card" height="110">

Error diffusion, like a 1-bit image: each column keeps only a few levels and the error spreads to its neighbours. In the picture the smooth tails break into sparse points at the same overall level.

| Control | Range (default) | What it does |
|---|---|---|
| Dither | 0–100% (0%) | Blends in the dithered version of each column. 0 is off. |
| Levels | 2–16 (2) | Levels between the column's peak and 60 dB below it. |

<table><tr>
<td width="50%"><img src="manual/fx/dither-before.png" alt="Before: Dither at its defaults"></td>
<td width="50%"><img src="manual/fx/dither-after.png" alt="After: Dither 100%, 2 levels, Decay 1 s"></td>
</tr><tr>
<td><sub>Before: Dither at its defaults</sub></td>
<td><sub>After: Dither 100%, 2 levels, Decay 1 s</sub></td>
</tr></table>

#### Scanlines

*Add with +*

<img src="manual/fx/scanlines-card.png" alt="The Scanlines card" height="110">

Dark stripes across the frequency axis, like a CRT: a comb that can scroll up or down forever. In the picture the stripes cut through the tails and climb.

| Control | Range (default) | What it does |
|---|---|---|
| Depth | 0–100% (0%) | How much the bins between the stripes are turned down. 0 is off. |
| Lines | 1–24 /oct (6) | Stripe spacing, per octave. |
| Width | 0–100% (50%) | Stripe width. The edges are soft, so it doesn't buzz. |
| Scroll | ±4 Hz (0) | Moves the stripes up (+) or down (−) the spectrum, endlessly: a barber-pole phaser. |

<table><tr>
<td width="50%"><img src="manual/fx/scanlines-before.png" alt="Before: Scanlines at its defaults"></td>
<td width="50%"><img src="manual/fx/scanlines-after.png" alt="After: Depth 100%, 1.5 lines/oct, Width 30%, Scroll +0.5 Hz, Decay 2 s"></td>
</tr><tr>
<td><sub>Before: Scanlines at its defaults</sub></td>
<td><sub>After: Depth 100%, 1.5 lines/oct, Width 30%, Scroll +0.5 Hz, Decay 2 s</sub></td>
</tr></table>

#### Stack

*Vertical copies · add with +*

<img src="manual/fx/stack-card.png" alt="The Stack card" height="110">

A vertical duplicator: copies of the whole spectrum stacked at a pitch interval, like a harmonizer or an organ's octave stops. Each partial moves with its whole main lobe and keeps its own phase, so every copy is as clean and as loud as the original. In the picture each click grows three copies, one, two and three octaves up, each fainter than the last.

| Control | Range (default) | What it does |
|---|---|---|
| Copies | 0–4 (0) | How many copies to stack. 0 is off. |
| Interval | ±24 st (+12) | The distance between copies, in semitones. Copy 2 sits two intervals away, and so on. Negative stacks them below: sub-octaves. |
| Falloff | −24 to 0 dB (−6 dB) | Each copy is this much quieter than the one before it. |
| Detune | 0–50 ct (0) | Pushes the copies off the interval by this many cents, alternately sharp and flat: a chorus-like thickness. |

<table><tr>
<td width="50%"><img src="manual/fx/stack-before.png" alt="Before: Stack at its defaults"></td>
<td width="50%"><img src="manual/fx/stack-after.png" alt="After: 3 copies, +12 st, −6 dB each, Decay 1.5 s"></td>
</tr><tr>
<td><sub>Before: Stack at its defaults</sub></td>
<td><sub>After: 3 copies, +12 st, −6 dB each, Decay 1.5 s</sub></td>
</tr></table>

#### Stutter

*Copies in time · add with +*

<img src="manual/fx/stutter-card.png" alt="The Stutter card" height="110">

A horizontal duplicator, like a beat-repeat: the first slice of each cycle passes live and is recorded, then it repeats. Unpitched repeats are exact copies of the slice, attacks and all. In the picture every other click falls in a live slice and comes back twice, each repeat a fourth higher; the clicks that fall during the repeats are replaced.

| Control | Range (default) | What it does |
|---|---|---|
| Length | 30–500 ms (125 ms) | The slice length. One cycle is the live slice plus its repeats. |
| Repeats | 0–8 (0) | How many times each slice is played again. 0 is off. |
| Pitch step | ±12 st (0) | Each repeat moves this many semitones further from the slice: rising or falling stairs. |
| Gate | 10–100% (100%) | How much of each repeat sounds. Short gates chop the repeats into stabs. |

<table><tr>
<td width="50%"><img src="manual/fx/stutter-before.png" alt="Before: Stutter at its defaults"></td>
<td width="50%"><img src="manual/fx/stutter-after.png" alt="After: Length 333 ms × 2 repeats, +5 st per repeat, Decay 0.4 s"></td>
</tr><tr>
<td><sub>Before: Stutter at its defaults</sub></td>
<td><sub>After: Length 333 ms × 2 repeats, +5 st per repeat, Decay 0.4 s</sub></td>
</tr></table>

#### Partials

*Tonal / noise split · add with +*

<img src="manual/fx/partials-card.png" alt="The Partials card" height="110">

Splits each column into its strongest partials and the noise between them. Keep only the partials and any sound turns into a few pure sines; keep only the noise and you hear the breath, scrape and room without the notes. In the picture only the eight strongest lines of each tail survive.

| Control | Range (default) | What it does |
|---|---|---|
| Count | 0–64 (0) | How many of the loudest peaks count as partials. 0 is off. |
| Balance | ±1 (+1) | +1 keeps only the partials, −1 only the noise, 0 both (no change). |
| Smooth | 0–100% (30%) | Holds a partial for a moment after it drops out of the loudest, so the chosen set doesn't flicker. |

<table><tr>
<td width="50%"><img src="manual/fx/partials-before.png" alt="Before: Partials at its defaults"></td>
<td width="50%"><img src="manual/fx/partials-after.png" alt="After: Count 8, Balance +1 (partials only), Smooth 30%, Decay 1.5 s"></td>
</tr><tr>
<td><sub>Before: Partials at its defaults</sub></td>
<td><sub>After: Count 8, Balance +1 (partials only), Smooth 30%, Decay 1.5 s</sub></td>
</tr></table>

#### Kaleidoscope

*Band tiling · add with +*

<img src="manual/fx/kaleidoscope-card.png" alt="The Kaleidoscope card" height="110">

Takes one band of the spectrum and tiles it up and down the whole range, every other tile mirrored, like a kaleidoscope. Each partial in the band reappears in every tile at its new pitch. In the picture the octave around 500 Hz repeats as a ladder of copies from the lows to the highs.

| Control | Range (default) | What it does |
|---|---|---|
| Mix | 0–100% (0%) | How much of the tiled image replaces the sound. 0 is off. |
| Center | 100 Hz–4 kHz (500 Hz) | The centre of the band that is tiled. |
| Width | 0.25–2 oct (1 oct) | The width of the band, and of every tile. |
| Mirror | Off / On (On) | Flips every other tile, so neighbouring tiles meet at matching edges. |

<table><tr>
<td width="50%"><img src="manual/fx/kaleidoscope-before.png" alt="Before: Kaleidoscope at its defaults"></td>
<td width="50%"><img src="manual/fx/kaleidoscope-after.png" alt="After: Mix 80%, Center 500 Hz, Width 1 oct, Mirror on, Decay 1.5 s"></td>
</tr><tr>
<td><sub>Before: Kaleidoscope at its defaults</sub></td>
<td><sub>After: Mix 80%, Center 500 Hz, Width 1 oct, Mirror on, Decay 1.5 s</sub></td>
</tr></table>

### The spiders

The last stage before Output works on the finished wet image. It is not part of the rack: its cards always sit at the end of row 1: two spiders, **Granular** and **Auto Freeze**, have small cards stacked there, each with a summary of its settings. Both can run at once. On the spectrogram you can watch them work.

#### Granular

*Row 1 · before Output*

<img src="manual/fx/granular-card.png" alt="The Granular card" height="110">

The granular spider: a glowing bot that walks over the wet spectrogram, grabs rectangular fragments of it with its arms, and places copies of them later in time, like a granular delay drawn on the image. Its settings live in a modal: click its card. In the picture each click is copied three times, 100 ms apart, each copy a fourth higher than the last.

| Control | Range (default) | What it does |
|---|---|---|
| ⏻ | Off / On (Off) | Switches the spider on. Off, the sound is bit-for-bit untouched. |
| Level | 0–100% (70%) | How loud the copies are. |
| Rate | 0.25–8 Hz (1 Hz) | Grabs per second. |
| Roam | 0–100% (50%) | How fast and how restlessly the spider walks toward the loud part of the spectrum near it. 0 keeps it still. |
| Feedback | 0–100% (0%) | How much of the copies can be grabbed again: echoes of echoes. Bounded, so it never runs away. |
| Blend | Replace / Max / Add (Max) | How a copy lands. **Replace** pastes it over what's there (abrupt cut-ups), **Max** keeps the louder of the two, **Add** mixes them. |
| Arms | 1–8 (2–4) | Fragments per grab, fanned out up to an octave above and below the spider. |
| Width | 10–500 ms (60 ms) | How long each fragment is. |
| Height | 1–24 st (6 st) | How tall each fragment is. |
| Repeats | 1–8 (3) | How many times each fragment is placed again. |
| Distance | 20–2000 ms (250 ms) | Time between one copy and the next. |
| Reach | 0–4000 ms (0) | How far back each fragment is taken from: 0 is what just played, up to 4 s ago, anywhere in the picture. The copies still land Distance after the grab. |
| Offset | ±24 st (0) | Pitch shift added at each repeat: +5 st makes a rising staircase of fourths. |
| Blur time, Blur freq | 0–100% (0%) | Soften each fragment along time and frequency before it is placed. At 0 it is placed as is: hard edges, glitchy. |

<table><tr>
<td width="50%"><img src="manual/fx/granular-before.png" alt="Before: Granular at its defaults"></td>
<td width="50%"><img src="manual/fx/granular-after.png" alt="After: On, Rate 2 Hz, 1 arm of 300 ms × 12 st, ×3 every 100 ms, +5 st per repeat, Roam 0, Decay 0.4 s"></td>
</tr><tr>
<td><sub>Before: Granular at its defaults</sub></td>
<td><sub>After: On, Rate 2 Hz, 1 arm of 300 ms × 12 st, ×3 every 100 ms, +5 st per repeat, Roam 0, Decay 0.4 s</sub></td>
</tr></table>

<img src="manual/fx/granular-modal.png" alt="The granular spider's settings" width="560">

The settings modal. Esc, a click outside or **Done** closes it; **Reset** puts the spider's settings back to their defaults (it stays on or off, and the key is kept).

#### Fixed or random

Each fragment setting (Arms, Width, Height, Repeats, Distance, Reach, Offset) has a **Fixed** / **Rand** switch. Fixed shows one knob. Rand shows **Min** and **Max**, and each fragment draws its own value between them; the bar under the switch shows the range. On the card a random setting reads as **a–b**.

#### On the spectrogram

<img src="media/screenshot-spider.png" alt="The granular spider on the spectrogram" width="700">

- The **orb** is the spider. It roams the top-right corner of the image on its own (where it floats has nothing to do with where it grabs) and pings at each grab.
- Every area it takes gets a **solid box**, exactly over that part of the image; with Reach up it sits seconds back in the picture.
- Every copy gets a **dotted box** where it will land, as soon as it is scheduled: it waits off the right edge and scrolls in with the copy.
- A straight line ties each box to the orb, solid or dotted like the box, and another ties each copy back to its source. Lines fade after a few seconds; boxes stay until they scroll off.
- The **overlay** slider (in the spectrogram header, and at the bottom of both spider modals) sets how strongly all this is drawn (double-click for 100%). **Tags** (off by default) labels each box: **12b E5–G#5** is arm b of grab 12 and the notes it covers, **12b·2 +5st +250ms** its second copy and how far it was shifted and delayed, **7a hold C6 −12dB** a frozen band's note and level, and **lost** an arm that found no free slot.

> **Tips**
> - For echoes, use Max, a little blur, and Distance on the beat (250 ms is an eighth note at 120 BPM).
> - Every copy is played as it is drawn: each partial comes back as one clean, phase-locked tone at its level and pitch, whatever the Offset. For copies of close notes (chords, low strings), keep the FFT at 4096.
> - For stutters and cut-ups, use Replace, no blur, and random Width and Distance.
> - Offset with a few Repeats makes arpeggios out of single hits; Feedback keeps them climbing.
> - Reach with Replace turns the spider into a phrase sampler of the last few seconds: what you played earlier cuts back in over what you play now.

#### Auto Freeze

*Row 1 · under Granular*

<img src="manual/fx/auto-freeze-card.png" alt="The Auto Freeze card" height="110">

The granular spider's twin, in ice blue. It walks and grabs the same way, but each arm **freezes** its band where it found it: the band keeps ringing at its own pitch, fading in over 20 ms and falling 60 dB over **Decay**, like an automatic, band-limited Freeze. Up to 16 bands are held at once; when it is full, the quietest one gives way. In the picture it freezes a 6-semitone band of each click and lets it ring out over 1.5 s.

| Control | Range (default) | What it does |
|---|---|---|
| ⏻ | Off / On (Off) | Switches Auto Freeze on. Off, the sound is bit-for-bit untouched. |
| Level | 0–100% (70%) | How loud the held bands are. |
| Rate | 0.25–8 Hz (0.5 Hz) | Grabs per second. |
| Roam | 0–100% (50%) | How fast and how restlessly it walks toward loud areas. 0 keeps it still. |
| Decay | 0.2–30 s (6 s) | Time for a held band to fall 60 dB. |
| Blend | Replace / Max / Add (Max) | How a held band sits on the image: over it, the louder of the two, or mixed in. |
| Arms | 1–8 (1–3) | Bands per grab, fanned out up to an octave around the spider. |
| Width | 10–500 ms (120 ms) | How much time each band averages before it is held: short is a snapshot, long is smooth. |
| Height | 1–24 st (4 st) | How tall each band is. |
| Blur freq | 0–100% (0%) | Feathers the band's top and bottom edges. |
| Diffusion | Time blur card | As for Freeze: 0 holds a still drone, the middle a slowly chorused one, 100% a smooth noise pad. |

<table><tr>
<td width="50%"><img src="manual/fx/auto-freeze-before.png" alt="Before: Auto Freeze at its defaults"></td>
<td width="50%"><img src="manual/fx/auto-freeze-after.png" alt="After: On, Rate 2 Hz, 1 arm of 120 ms × 6 st, Decay 1.5 s, Roam 0, Diffusion 0, Decay 0.4 s"></td>
</tr><tr>
<td><sub>Before: Auto Freeze at its defaults</sub></td>
<td><sub>After: On, Rate 2 Hz, 1 arm of 120 ms × 6 st, Decay 1.5 s, Roam 0, Diffusion 0, Decay 0.4 s</sub></td>
</tr></table>

### Scales

Both spiders can put what they grab in key. The key (a **root** and one of 12 **scales**) is shared: set it in either modal.

<img src="manual/fx/auto-freeze-modal.png" alt="Auto Freeze's settings" width="560">

| Control | Range (default) | What it does |
|---|---|---|
| Root | C … B (C) | The key's root note. |
| Scale | 12 scales (Major) | Chromatic, Major, Minor, Harmonic minor, Dorian, Phrygian, Lydian, Mixolydian, Major and Minor pentatonic, Blues, Whole tone. |
| Tune | 0–100% (0%), each spider | Moves each grabbed partial toward the nearest note of the scale: at 100% every partial lands on a note, like a spectral autotune. 0 leaves the pitch alone. |
| Snap offsets | Off / On (Off), Granular | Rounds each repeat's pitch offset to an interval of the scale, counted from the root. +5 st × 3 in C major lands at +5, +9, +14. |

On the spectrogram, Auto Freeze's orb is ice blue and roams the same corner. A solid box marks each area it averaged; each held band is a dotted box from where it was frozen to the right edge, and dims as it decays.

> **Tips**
> - Low Diffusion and a long Decay turn a passing chord into a drone; high Diffusion into a pad.
> - Tune 100% on a pentatonic scale makes anything sound like a chord: try it on noise.
> - Auto Freeze with Replace and short Decay gives stuttering, held glitches.
<!-- END:modules -->

---

## 6. The effect chain

### The image-effect rack

The Image FX row is a rack: it shows only the effects you've added, in the order they run. The default rack holds the first six effects; Displace, Fold, Dither and Scanlines wait outside it until you add them. An effect outside the rack costs no CPU.

<img src="media/screenshot-rack.png" alt="The + slot at the end of the rack, with its menu open" width="80%">

**To add an effect**

1. Click the dashed **+** slot at the end of the Image FX row.
2. The menu lists the effects that aren't in the rack, each with a one-line description. Click one.
3. It joins the end of the chain. Drag it to where you want it.

When every effect is in the rack, the + slot disappears. A rack wider than the window scrolls sideways.

**To remove an effect**: right-click its title and choose **Remove from rack**. Its knobs keep their values, so adding it back restores its sound. To keep it in the rack but silent, use **⏻** instead.

**Reset effect order** returns to the default rack: the original six effects in their default order.

### Order matters

The same effects in a different order sound different. Glow, then pixelate, quantizes the halo into blocks; pixelate, then glow, softens the blocks with a halo. Edges, then glow, lights up only the attacks, like neon tubes.

**To reorder**

1. Point at a card's title. A grip appears.
2. Drag the card left or right along the **Image FX** row. An accent bar shows where it will land.
3. Release. The new order applies at the next frame and crossfades over one window, so it never clicks.

Or right-click the title and choose **Move left** or **Move right**.

**To switch an effect off**: click **⏻** on its card. The effect is bypassed exactly; its knobs keep their values, so you can compare with it on and off.

**Where it is saved**: the rack, its order, which effects are off and which sit in the loop are saved with presets and with the DAW project. None of it is an automatable parameter.

### Loop FX (experimental)

<img src="media/screenshot-loop.png" alt="Crystallizing Tail: Pixelate and Posterize inside the feedback loop" width="80%">

1. Click **Loop FX** ⑭. A drop zone opens inside the loop bracket, after Time blur.
2. Drag a card from the Image FX row into it (or right-click its title and choose **Move into loop**).
3. To take it out, drag it back down to the Image FX row.

An effect in the loop acts on the output that becomes the next frame's feedback, so it compounds on every repeat: Pixelate crystallizes the tail, Geometry's warp makes it fan out like a second shimmer, Mirror keeps folding it, Glow keeps blooming it, Dither dissolves it into sparks. An energy guard scales the loop back whenever an effect adds energy, so the **Decay** time still bounds the tail and nothing runs away.

> [!NOTE]
> Effects that boost peaks (Shape's **Sharpen** and **Contrast**) compound on every frame inside the loop, so even small amounts quickly narrow the tail to a few partials. Geometry, Pixelate, Posterize, Glow and Dither are the musical ones there. Loading a preset that uses the loop turns **Loop FX** on automatically.

---

### The end of the chain

After the rack, the wet image passes the **granular spider** and **Auto Freeze**, then Output. The spiders aren't rack effects: they can't be moved or removed, and their cards always sit stacked just before Output at the end of row 1. See [The spiders](#the-spiders).

## 7. Presets

### Factory presets

Each picture is the spectrogram of a 10-second sample, a synthesized guitar, synth or drum part played through that preset (log frequency, 30 Hz–18 kHz). The samples, with MP3s, are in [`docs/media`](media). In the Chain column, *default* is Edges ▸ Shape ▸ Pixelate ▸ Posterize ▸ Geometry ▸ Glow (the default rack), ↺ marks effects inside the loop and + marks effects added to the rack; only effects that are switched on are listed.

<!-- BEGIN:presets -->
| # | Preset | Sound | Chain | Spectrogram |
|---|---|---|---|---|
| 1 | **Init** | Every control at its default: a 3 s hall tail | default | <img src="media/guitar-init.png" width="300"> |
| 2 | **Small Room** | A short, damped decay | default | <img src="media/guitar-small-room.png" width="300"> |
| 3 | **Plate Tail** | A bright 2.5 s plate with a little pre-delay | default | <img src="media/drums-plate-tail.png" width="300"> |
| 4 | **Guitar Hall** | Notes ring on at their pitch, slowly chorused, for 3.5 s: a hall for guitar and keys | default | <img src="media/guitar-hall.png" width="300"> |
| 5 | **Cathedral** | A 12 s tail with smear and 45 ms pre-delay | default | <img src="media/guitar-cathedral.png" width="300"> |
| 6 | **Endless Pad** | A 30 s decay with heavy smear: everything becomes a pad | default | <img src="media/synth-endless-pad.png" width="300"> |
| 7 | **Tape Slap** | A 120 ms slapback with a short tail | default | <img src="media/drums-tape-slap.png" width="300"> |
| 8 | **Tight Halo** | A short decay where loud partials bloom | default | <img src="media/guitar-tight-halo.png" width="300"> |
| 9 | **Shimmer Heaven** | An octave-up ghost climbing out of the tail, with glow | default | <img src="media/guitar-shimmer.png" width="300"> |
| 10 | **Rising Smoke** | The tail glides upward at 5 semitones per second | default | <img src="media/synth-rising-smoke.png" width="300"> |
| 11 | **Falling Ghosts** | The tail sinks while it fades | default | <img src="media/synth-falling-ghosts.png" width="300"> |
| 11 | **Bloom** | A big glow halo in Sum blend mode | default | <img src="media/synth-bloom.png" width="300"> |
| 12 | **Crystal Edges** | Edges, sharpen and contrast: only the attacks ring | default | <img src="media/drums-crystal-edges.png" width="300"> |
| 13 | **8-bit Ghost** | The halo is pixelated and posterized with everything else | Glow ▸ Pixelate ▸ Posterize | <img src="media/drums-8bit-ghost.png" width="300"> |
| 14 | **Mirror World** | The spectrum flipped around 1.2 kHz | default | <img src="media/drums-mirror-world.png" width="300"> |
| 15 | **Seasick** | Warp plus a slow wobble: a watery, detuned tail | default | <img src="media/guitar-seasick.png" width="300"> |
| 16 | **Crystallizing Tail** | Every repeat is re-pixelated and re-quantized | ↺ Pixelate ▸ Posterize | <img src="media/synth-crystallizing-tail.png" width="300"> |
| 17 | **Escher Stairs** | Each repeat is warped again and fans further out from 1 kHz | ↺ Geometry | <img src="media/guitar-escher-stairs.png" width="300"> |
| 18 | **Neon Outline** | Only the attacks survive edge detection, then glow like neon | Edges ▸ Glow | <img src="media/drums-neon-outline.png" width="300"> |
| 19 | **Shattered Mirror** | The mirrored spectrum is broken into blocks | Geometry ▸ Pixelate | <img src="media/drums-shattered-mirror.png" width="300"> |
| 20 | **Lens Flare** | A wide glow pulled back into hard, bright points | Glow ▸ Shape | <img src="media/synth-lens-flare.png" width="300"> |
| 21 | **Hall of Mirrors** | The tail folds around 1.5 kHz on every repeat | ↺ Geometry | <img src="media/guitar-hall-of-mirrors.png" width="300"> |
| 22 | **Halo Choir** | Partials keep blooming into their neighbours: a breathy choir | ↺ Glow | <img src="media/synth-halo-choir.png" width="300"> |
| 23 | **Underwater Bells** | The tail wobbles a little more on every repeat | ↺ Geometry, then Glow | <img src="media/guitar-underwater-bells.png" width="300"> |
| 24 | **Frozen Drone** | Three snapshots keep ringing under the live tail | default | <img src="media/guitar-frozen.png" width="300"> |
| 25 | **Scattered Echoes** | Each of 12 bands arrives at its own random time, re-rolled twice a second | + Displace | <img src="media/drums-scattered-echoes.png" width="300"> |
| 26 | **Spectral Chirp** | The highs arrive later than the lows: every hit becomes a rising sweep | + Displace | <img src="media/drums-spectral-chirp.png" width="300"> |
| 27 | **Wavefolder** | The loudest partials fold back down, the middle levels light up | + Fold | <img src="media/synth-wavefolder.png" width="300"> |
| 28 | **Neon Rings** | Levels wrap around three times, then glow: contour rings | + Fold ▸ Glow | <img src="media/guitar-neon-rings.png" width="300"> |
| 29 | **Glitter** | 1-bit error diffusion breaks the tail into sparkling points | + Dither | <img src="media/drums-glitter.png" width="300"> |
| 30 | **Barber Pole** | Stripes scroll up the spectrum forever over a long tail | + Scanlines | <img src="media/synth-barber-pole.png" width="300"> |
| 31 | **Dissolve** | Dither on every repeat: the tail dissolves into sparks as it fades | ↺ + Dither | <img src="media/guitar-dissolve.png" width="300"> |
| 32 | **Spider Echoes** | The granular spider copies each hit three times, a beat apart, softly blurred | default + Granular | <img src="media/drums-spider-echoes.png" width="300"> |
| 33 | **Glitch Spider** | Fragments pasted as is at random sizes and distances: stutters and cut-ups | default + Granular | <img src="media/drums-glitch-spider.png" width="300"> |
| 34 | **Rising Swarm** | Each copy a fourth above the last, and the copies are copied again | default + Granular | <img src="media/guitar-rising-swarm.png" width="300"> |
| 35 | **Frozen Web** | Auto Freeze catches bands of the guitar mid-note and leaves them hanging for seconds | default + Auto Freeze | <img src="media/guitar-frozen-web.png" width="300"> |
| 36 | **Crystal Choir** | Held bands tuned 100% onto C major pentatonic: the synth turns into a chord pad | default + Auto Freeze | <img src="media/synth-crystal-choir.png" width="300"> |
| 37 | **Scale Runner** | Copies of each hit climb A minor in steps snapped to the scale and tuned onto its notes | default + Granular | <img src="media/drums-scale-runner.png" width="300"> |
| 38 | **Octave Organ** | Every note doubled one and two octaves up, quieter each time, slightly detuned | + Stack | <img src="media/synth-octave-organ.png" width="300"> |
| 39 | **Glitch Repeat** | Each slice comes back three times, a fourth higher each time, gated short | + Stutter | <img src="media/drums-glitch-repeat.png" width="300"> |
| 40 | **Pure Partials** | Only the eight strongest partials ring on: a glassy sine chord | + Partials | <img src="media/guitar-pure-partials.png" width="300"> |
| 41 | **Kaleido Bells** | One octave of the sound tiled across the spectrum, mirrored, with a bloom | Kaleidoscope ▸ Glow | <img src="media/synth-kaleido-bells.png" width="300"> |
| 42 | **Memory Lane** | Blurred fragments of what was played one to three seconds ago drift back under the playing | default + Granular | <img src="media/guitar-memory-lane.png" width="300"> |
| 43 | **Déjà Vu** | One long fragment from two to four seconds ago cuts back in twice, in place of what is playing | default + Granular | <img src="media/synth-deja-vu.png" width="300"> |
| 44 | **Octave Ladder** | Each hit echoes three times, an octave higher each time | default + Granular | <img src="media/drums-octave-ladder.png" width="300"> |
| 45 | **Falling Leaves** | Small fragments fall a minor third at each of five or six softly blurred copies | default + Granular | <img src="media/guitar-falling-leaves.png" width="300"> |
| 46 | **Grain Cloud** | Six to eight tiny fragments eight times a second, scattered an octave either way and up to 1.5 s back: a granular cloud | default + Granular | <img src="media/synth-grain-cloud.png" width="300"> |
| 47 | **Stutter Gun** | A short slice fired back eight times, 60 ms apart, over what is playing | default + Granular | <img src="media/guitar-stutter-gun.png" width="300"> |
| 48 | **Endless Sustain** | Wide bands held for 20 s: every chord piles into a pad | default + Auto Freeze | <img src="media/guitar-endless-sustain.png" width="300"> |
| 49 | **Glass Shards** | Slivers one or two semitones tall, held for 2 s, three grabs a second: twinkling partials | default + Auto Freeze | <img src="media/synth-glass-shards.png" width="300"> |
| 50 | **Ghost Drone** | A slow, quiet bed of wide bands held for 30 s under the dry sound | default + Auto Freeze | <img src="media/guitar-ghost-drone.png" width="300"> |
| 51 | **Sample &amp; Hold** | Bands held for a third of a second, three times a second, in place of the sound: stepped holds | default + Auto Freeze | <img src="media/guitar-sample-and-hold.png" width="300"> |
| 52 | **Minor Haze** | Held bands tuned onto A minor and left ringing for 8 s: a haze that stays in key | default + Auto Freeze | <img src="media/synth-minor-haze.png" width="300"> |
| 53 | **Frozen Stutter** | Tiny grabs held for an instant, six times a second, in place of the sound | default + Auto Freeze | <img src="media/synth-frozen-stutter.png" width="300"> |
<!-- END:presets -->

### Your own presets

| To… | Do this |
|---|---|
| Save a new preset | Press **Save** ② and type a name. If you are editing one of *your* presets, Save overwrites it |
| See unsaved changes | An amber dot next to the preset name. Moving an effect card counts as a change |
| Rename or delete | Open the preset menu ①. Delete asks you to click twice |
| Share a preset | Choose **Open folder** in the menu and send the `.json` file. Add a file to the folder and choose **Rescan** |

**Preset folder**

| | |
|---|---|
| macOS | `~/Library/Application Support/Spectromorph/Presets` |
| Windows | `%APPDATA%\Spectromorph\Presets` |
| Linux | `~/.config/spectromorph/presets` |

**The file format**: a preset is a small JSON file that stores every parameter by its ID (see the [parameter list](#parameter-list)), the blend mode, the FFT size, and the effect rack as readable names.

```json
{
  "name": "8-bit Ghost",
  "blend": "max",
  "fft": 1,
  "params": { "decay": 2.0, "glow": 0.4, "glow_thr": -40.0,
              "pixel_f": 12.0, "pixel_t": 60.0, "posterize": 0.6, "mix": 0.6, … },
  "chain": {
    "order": ["glow", "pixelate", "posterize", "edges", "shape", "geometry"],
    "off":   [],
    "loop":  []
  }
}
```

- Unit names in `chain`: `edges`, `shape`, `pixelate`, `posterize`, `geometry`, `glow`, `displace`, `fold`, `dither`, `scanlines`. `order` lists the rack: effects not listed are out of it, so presets from before the rack, which list the first six, load unchanged.
- Unknown IDs and names are ignored, missing ones use their default, and out-of-range values are clamped. Old presets keep loading as parameters are added.

---

## 8. DAW and MIDI

### In the studio

| Topic | Behaviour |
|---|---|
| Latency | Reported as 0, because the dry path is direct. The wet path is delayed by exactly the Pre-delay, which is part of the sound, so no delay compensation is needed. |
| Tails | The plug-in tells the host how long it rings (Pre-delay + Decay + Release), so exports, bounces and Ableton's Freeze/Flatten keep the whole tail. While a snapshot is held, it asks the host to keep processing. |
| Automation | Every knob, plus **Input**, **FFT size**, **Blend**, **Bypass**, **Snapshot** and **Clear snapshots**. Snapshot and Clear fire once each time they switch on: draw a short pulse in the lane. |
| Bypass | Maps to the host's device on/off. It crossfades over 10 ms and keeps the effect running underneath, so re-enabling it doesn't start from a cold, empty tail. |
| Project state | All parameters, the effect rack and its order, the selected preset name, the palette and the Loop FX switch. |
| Channels | Stereo in/out or mono in/out. On a stereo track, **Input** picks Stereo, L, R or Sum. |

### MIDI implementation

To freeze in time with a clip, route a MIDI track to the effect. In Ableton Live: MIDI track → *MIDI To* → the audio track → *Spectromorph*.

| Function | Received | Remarks |
|---|---|---|
| Note on, notes 1–127 | ○ | Takes a snapshot. Velocity and channel are ignored |
| Note on, note 0 (C−2) | ○ | Releases all snapshots (like **Clear all**) |
| Note off | × | Snapshots are held until released |
| Control change | × | Use your DAW's MIDI-to-parameter mapping instead |
| Program change | × | |
| Pitch bend, aftertouch | × | |
| Transmitted | × | Spectromorph sends no MIDI |

○ : Yes, × : No. MIDI applies to the plug-in only; the live app is controlled from its window.

### Latency and Pre-delay

The dry signal goes straight to the output. The wet signal's delay is the **Pre-delay** knob, and Spectromorph picks the window mode that fits it.

- **Pre-delay at least one FFT window long** (for example 21 ms at FFT 1024, 48 kHz; the default 95 ms covers FFT 4096 at 44.1 and 48 kHz): classic symmetric windows. This is the most efficient mode.
- **Shorter Pre-delay**: low-delay asymmetric windows (after Mauler and Martin). A long analysis window keeps the full frequency resolution, while a short synthesis window brings the delay down. The shortest is 64 samples, about 1.3 ms at 48 kHz.
- A delay line pads the rest to the exact value. Moving the knob glides the delay like tape; crossing a window boundary ducks the wet signal for 10 ms, so it never clicks.

**CPU per 512-sample mono block (Apple Silicon)**

| Mode | FFT 1024 | FFT 2048 | FFT 4096 |
|---|---|---|---|
| Classic windows | 38 µs | 43 µs | 52 µs |
| Low-delay, 2.7 ms | — | 0.40 ms | 0.76 ms |
| Low-delay, 1.3 ms | — | 0.79 ms | 1.6 ms |

All effects on except freeze. The real-time budget for 512 samples at 48 kHz is 10.7 ms.

> **Tip:** for the lowest CPU use, keep Pre-delay at 25 ms or more. The default 95 ms suits a hall, which needs a long window to keep pitches exact and has a natural gap before the reverb anyway. For playing live with no audible gap between dry and wet, use 3 ms at FFT 1024, the base of most factory presets.

### Live app latency

The footer adds up the device side as `dry ≈ in + buffer + out`, and shows the wet delay, DSP load, a glitch counter and clock drift between the two devices.

<p>
<img src="media/screenshot-pixel.png" alt="8-bit Ghost on a drum loop, Aurora palette" width="49%">
<img src="media/screenshot-smoke.png" alt="Rising Smoke with one snapshot, Ember palette" width="49%">
</p>

---

## 9. Appendix

### Troubleshooting

| Problem | Check |
|---|---|
| Ableton doesn't list the plug-in | Turn on **Use VST3 Plug-In User Folder** and **Rescan**. Live doesn't load CLAP. |
| No plug-in in Logic or GarageBand | They need Audio Units, which aren't available yet. |
| The track keeps sounding after the clip ends | A snapshot is held. Press **Clear all** or send MIDI note 0. |
| The tail gets louder and louder | **Blend** is on **Sum** (the default) with a long **Decay**. Lower **Mix**, or switch to **Max**. |
| An image effect does nothing | Its ⏻ is off (the card is dimmed), or its main knob is at the default (off) value. |
| An effect is missing from the row | It isn't in the rack. Add it with **+** at the end of the Image FX row. |
| The tail collapses to a few tones | Shape is inside the loop. Move it back to the Image FX row. |
| Crackles in the live app | Raise **Buffer** until the glitch counter stops climbing. |
| Big delay in the live app | Bluetooth output adds 150–250 ms. Use wired headphones or an interface. |
| High CPU | Pre-delay is very short at a large FFT size. Raise Pre-delay or lower FFT. |

### Specifications

| | |
|---|---|
| Formats | VST3, CLAP, standalone live app |
| Platform | macOS, universal binary (arm64 and x86_64) |
| Channels | Stereo in/out or mono in/out; input Stereo, L, R or Sum |
| Analysis | STFT, window size 512, 1024, 2048 or 4096 samples |
| Latency | Dry 0; wet 1–500 ms (Pre-delay), minimum about 1.3 ms at 48 kHz |
| Reverb time | 0.1–30 s RT60, measured within 10% of the setting |
| Snapshots | Up to 8 held layers, each muted or released on its own |
| Image effects | 10 (6 in the default rack, 4 to add), reorderable, each switchable and placeable in the loop |
| Parameters | 59 continuous + Input, FFT size, Blend, Bypass, Snapshot, Clear |
| Presets | 53 factory, unlimited user presets (JSON) |
| MIDI | Note on: snapshot; note 0: release all |
| Window | 1200 × 760 points |
| License | MIT |

### Parameter list

The ID is the key used in preset files. Scale *log* means the knob moves evenly in ratios (times and frequencies).

<!-- BEGIN:params -->
| Module | Name | ID | Range | Default | Scale |
|---|---|---|---|---|---|
| **Feedback** | Smear | `smear` | 0–100% | 0% | linear |
|  | Glide | `glide` | −24 to +24 st/s | 0 | linear |
|  | Shimmer | `shimmer` | 0–100% | 0% | linear |
| **Time blur** | Decay (RT60) | `decay` | 0.1–30 s | 3 s | log |
|  | Damping | `damping` | 0–100% | 30% | linear |
|  | Diffusion | `diffusion` | 0–100% | 35% | linear |
| **Freeze** | Max | `snap_max` | 1–8 | 4 | integer |
|  | Level | `snap_level` | −30 to +6 dB | −3 dB | linear |
|  | Release | `snap_release` | 0.1–20 s | 3 s | log |
| **Edges** | Edges | `edges` | 0–100% | 0% | linear |
| **Shape** | Sharpen | `sharpen` | 0–100% | 0% | linear |
|  | Contrast | `contrast` | −1 to +1 | 0 | linear |
| **Pixelate** | Pixel freq | `pixel_f` | 1–64 bins | 1 | integer |
|  | Pixel time | `pixel_t` | 0–400 ms | 0 ms | linear |
| **Posterize** | Posterize | `posterize` | 0–100% | 0% | linear |
| **Geometry** | Mirror | `mirror` | 0–100% | 0% | linear |
|  | Mirror pivot | `mirror_hz` | 100 Hz–8 kHz | 1 kHz | log |
|  | Warp | `warp` | −1 to +1 | 0 | linear |
|  | Wobble | `wobble` | 0–100% | 0% | linear |
|  | Wobble rate | `wobble_hz` | 0.05–8 Hz | 0.5 Hz | log |
| **Glow** | Glow | `glow` | 0–100% | 0% | linear |
|  | Threshold | `glow_thr` | −80 to 0 dB | −30 dB | linear |
|  | Size | `glow_size` | 0–100% | 30% | linear |
| **Displace** | Time | `disp_time` | 0–1000 ms | 0 ms | linear |
|  | Bands | `disp_bands` | 2–32 | 8 | integer |
|  | Shape | `disp_shape` | −1 to +1 | 0 | linear |
|  | Rate | `disp_rate` | 0–4 Hz | 0 Hz | linear |
| **Fold** | Fold | `fold` | 1–8× | 1× | linear |
|  | Shape | `fold_shape` | 0–100% | 0% | linear |
|  | Floor | `fold_floor` | −96 to −24 dB | −72 dB | linear |
| **Dither** | Dither | `dither` | 0–100% | 0% | linear |
|  | Levels | `dither_levels` | 2–16 | 2 | integer |
| **Scanlines** | Depth | `scan` | 0–100% | 0% | linear |
|  | Lines | `scan_lines` | 1–24 /oct | 6 /oct | linear |
|  | Width | `scan_width` | 0–100% | 50% | linear |
|  | Scroll | `scan_rate` | −4 to +4 Hz | 0 Hz | linear |
| **Stack** | Copies | `stack_copies` | 0–4 | 0 | integer |
|  | Interval | `stack_interval` | −24 to +24 st | +12 st | integer |
|  | Falloff | `stack_falloff` | −24 to 0 dB | −6 dB | linear |
|  | Detune | `stack_detune` | 0–50 ct | 0 ct | linear |
| **Stutter** | Length | `stut_len` | 30–500 ms | 125 ms | log |
|  | Repeats | `stut_repeats` | 0–8 | 0 | integer |
|  | Pitch step | `stut_step` | −12 to +12 st | 0 st | integer |
|  | Gate | `stut_gate` | 10–100% | 100% | linear |
| **Partials** | Count | `part_count` | 0–64 | 0 | integer |
|  | Balance | `part_balance` | −1 to +1 | +1 | linear |
|  | Smooth | `part_smooth` | 0–100% | 30% | linear |
| **Kaleidoscope** | Mix | `kal_mix` | 0–100% | 0% | linear |
|  | Center | `kal_center` | 100 Hz–4 kHz | 500 Hz | log |
|  | Width | `kal_width` | 0.25–2 oct | 1 oct | linear |
|  | Mirror | `kal_mirror` | Off / On | On | switch |
| **Output** | Mix | `mix` | 0–100% | 50% | linear |
|  | Output | `gain` | −30 to +12 dB | 0 dB | linear |
|  | Pre-delay | `predelay` | 1–500 ms | 95 ms | log |
| **Header** | FFT size | `fft` | 512 / 1024 / 2048 / 4096 | 4096 | choice |
|  | Blend | `blend` | Max / Sum | Sum | choice |
| **Input strip** | Input | — | Stereo / L / R / Sum | Stereo | choice |
| **Host only** | Bypass, Snapshot, Clear snapshots | — | on / off | off | trigger |
| **Granular** | On | `gr_on` | Off / On | Off | choice |
|  | Level | `gr_level` | 0–100% | 70% | linear |
|  | Rate | `gr_rate` | 0.25–8 Hz | 1 Hz | log |
|  | Roam | `gr_roam` | 0–100% | 50% | linear |
|  | Feedback | `gr_feedback` | 0–100% | 0% | linear |
|  | Blend | `gr_blend` | Replace / Max / Add | Max | choice |
|  | Arms min, max | `gr_arms_min, gr_arms_max` | 1–8 | 2, 4 | integer |
|  | Width min, max | `gr_width_min, gr_width_max` | 10–500 ms | 60 ms | log |
|  | Height min, max | `gr_height_min, gr_height_max` | 1–24 st | 6 st | linear |
|  | Repeats min, max | `gr_repeats_min, gr_repeats_max` | 1–8 | 3 | integer |
|  | Distance min, max | `gr_dist_min, gr_dist_max` | 20–2000 ms | 250 ms | log |
|  | Reach min, max | `gr_reach_min, gr_reach_max` | 0–4000 ms | 0 ms | linear |
|  | Offset min, max | `gr_offset_min, gr_offset_max` | −24 to +24 st | 0 st | linear |
|  | Blur time | `gr_blur_t` | 0–100% | 0% | linear |
|  | Blur freq | `gr_blur_f` | 0–100% | 0% | linear |
|  | Snap offsets | `gr_snap` | Off / On | Off | choice |
|  | Tune | `gr_tune` | 0–100% | 0% | linear |
| **Auto Freeze** | On | `fz_on` | Off / On | Off | choice |
|  | Level | `fz_level` | 0–100% | 70% | linear |
|  | Rate | `fz_rate` | 0.25–8 Hz | 0.5 Hz | log |
|  | Roam | `fz_roam` | 0–100% | 50% | linear |
|  | Blend | `fz_blend` | Replace / Max / Add | Max | choice |
|  | Arms min, max | `fz_arms_min, fz_arms_max` | 1–8 | 1, 3 | integer |
|  | Width min, max | `fz_width_min, fz_width_max` | 10–500 ms | 120 ms | log |
|  | Height min, max | `fz_height_min, fz_height_max` | 1–24 st | 4 st | linear |
|  | Decay | `fz_decay` | 0.2–30 s | 6 s | log |
|  | Blur freq | `fz_blur_f` | 0–100% | 0% | linear |
|  | Tune | `fz_tune` | 0–100% | 0% | linear |
| **Scale** | Root | `sc_root` | C … B | C | choice |
|  | Scale | `sc_scale` | 12 scales | Major | choice |
<!-- END:params -->
