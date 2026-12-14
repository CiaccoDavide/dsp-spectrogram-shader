<div align="center">

<img src="assets/icon/icon-256.png" alt="Spectromorph icon" width="128">

# SPECTROMORPH

**A real-time spectral effect that treats sound as an image.**<br>
Play a guitar or synth through it, and motion-blur, glow, pixelate, mirror and freeze its spectrogram while you play.

[![Rust](https://img.shields.io/badge/rust-stable-orange?logo=rust)](https://www.rust-lang.org)
[![Formats](https://img.shields.io/badge/plugin-VST3%20%C2%B7%20CLAP-8b5cf6)](#use-in-a-daw)
[![Platform](https://img.shields.io/badge/macOS-arm64%20%C2%B7%20x86__64-lightgrey?logo=apple)](#getting-started)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

**📖 Owner's Manual: [PDF](docs/Spectromorph-Manual.pdf) · [Markdown](docs/MANUAL.md)**

<img src="docs/media/screenshot-main.png" alt="Spectromorph: the Cathedral preset on a fingerpicked guitar, with two frozen snapshots (one muted)" width="900">

</div>

---

## The question

> **What happens to audio if you fade out or motion-blur its spectrogram? Does it behave like a reverb?**

Spectromorph began as that question and became an instrument. It turns your audio into a spectrogram on the fly with a short-time Fourier transform (STFT). It processes each new column like a fragment shader processes pixels, then turns the image back into sound. The dry signal passes through untouched alongside it.

**The short answer is yes.**
- A per-bin exponential fade along the time axis is exactly the envelope of a reverb tail. The decay you set as an RT60 measures within 10% of the target (Schroeder integration, T30), with any FFT size and window mode.
- What makes it *sound* like a room rather than a ringing oscillator bank is phase. Coherent phase gives a metallic, frozen shimmer. **Diffusion** first lets each partial drift slowly in pitch, the sustained, chorused bloom of a hall, and at the top randomizes phase into the dense noise wash of a late reverb.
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

Every factory preset is below. Each sample is a synthesized source (no third-party audio) played through the real engine with that preset, exactly as the plugin would process it. The images are spectrograms of the result, on a log frequency axis from 30 Hz to 18 kHz over 10 seconds. Click a name to open the MP3. On GitHub, use the file view's *View raw* or download button to play it.

Regenerate all of them with `cargo run --release -p spectromorph_demos` (see [Development](#development)).

**More samples:** the [sample gallery](docs/SAMPLES.md) plays every preset on three of six more instruments (piano, string pad, FM bells, bass line, a sung vowel line and a square-wave arpeggio): 165 more clips, regenerated with `--gallery`.

### The dry sources

The three instruments every preset is played on, unprocessed.

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **Guitar** | A fingerpicked Am–F–C–G arpeggio and a strum (Karplus-Strong) | — | <img src="docs/media/guitar-dry.png" width="420"> | [▶ guitar-dry.mp3](docs/media/guitar-dry.mp3) |
| **Synth** | Three detuned-saw chord stabs through a closing filter | — | <img src="docs/media/synth-dry.png" width="420"> | [▶ synth-dry.mp3](docs/media/synth-dry.mp3) |
| **Drums** | Two bars of kick, snare and hats at 100 BPM | — | <img src="docs/media/drums-dry.png" width="420"> | [▶ drums-dry.mp3](docs/media/drums-dry.mp3) |

### Reverbs

Plain spectral reverbs: the time blur alone, from a small room to an endless pad.

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **Init** | Every control at its default: a 3 s hall tail | default | <img src="docs/media/guitar-init.png" width="420"> | [▶ guitar-init.mp3](docs/media/guitar-init.mp3) |
| **Small Room** | A short, damped decay | default | <img src="docs/media/guitar-small-room.png" width="420"> | [▶ guitar-small-room.mp3](docs/media/guitar-small-room.mp3) |
| **Plate Tail** | A bright 2.5 s plate with a little pre-delay | default | <img src="docs/media/drums-plate-tail.png" width="420"> | [▶ drums-plate-tail.mp3](docs/media/drums-plate-tail.mp3) |
| **Guitar Hall** | Notes ring on at their pitch, slowly chorused, for 3.5 s: a hall for guitar and keys | default | <img src="docs/media/guitar-hall.png" width="420"> | [▶ guitar-hall.mp3](docs/media/guitar-hall.mp3) |
| **Cathedral** | A 12 s tail with smear and 45 ms pre-delay | default | <img src="docs/media/guitar-cathedral.png" width="420"> | [▶ guitar-cathedral.mp3](docs/media/guitar-cathedral.mp3) |
| **Endless Pad** | A 30 s decay with heavy smear: everything becomes a pad | default | <img src="docs/media/synth-endless-pad.png" width="420"> | [▶ synth-endless-pad.mp3](docs/media/synth-endless-pad.mp3) |
| **Tape Slap** | A 120 ms slapback with a short tail | default | <img src="docs/media/drums-tape-slap.png" width="420"> | [▶ drums-tape-slap.mp3](docs/media/drums-tape-slap.mp3) |

### Motion

The feedback loop moves the tail in pitch.

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **Shimmer Heaven** | An octave-up ghost climbing out of the tail, with glow | default | <img src="docs/media/guitar-shimmer.png" width="420"> | [▶ guitar-shimmer.mp3](docs/media/guitar-shimmer.mp3) |
| **Rising Smoke** | The tail glides upward at 5 semitones per second | default | <img src="docs/media/synth-rising-smoke.png" width="420"> | [▶ synth-rising-smoke.mp3](docs/media/synth-rising-smoke.mp3) |
| **Falling Ghosts** | The tail sinks while it fades | default | <img src="docs/media/synth-falling-ghosts.png" width="420"> | [▶ synth-falling-ghosts.mp3](docs/media/synth-falling-ghosts.mp3) |
| **Seasick** | Warp plus a slow wobble: a watery, detuned tail | default | <img src="docs/media/guitar-seasick.png" width="420"> | [▶ guitar-seasick.mp3](docs/media/guitar-seasick.mp3) |

### Image effects

The post-processing pass in its default order.

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **Tight Halo** | A short decay where loud partials bloom | default | <img src="docs/media/guitar-tight-halo.png" width="420"> | [▶ guitar-tight-halo.mp3](docs/media/guitar-tight-halo.mp3) |
| **Bloom** | A big glow halo in Sum blend mode | default | <img src="docs/media/synth-bloom.png" width="420"> | [▶ synth-bloom.mp3](docs/media/synth-bloom.mp3) |
| **Crystal Edges** | Edge detection, sharpen and contrast: only the attacks ring | default | <img src="docs/media/drums-crystal-edges.png" width="420"> | [▶ drums-crystal-edges.mp3](docs/media/drums-crystal-edges.mp3) |
| **Mirror World** | The spectrum flipped around 1.2 kHz | default | <img src="docs/media/drums-mirror-world.png" width="420"> | [▶ drums-mirror-world.mp3](docs/media/drums-mirror-world.mp3) |

### Reordered chains

The same effects in a different order sound different. These presets move cards in the image-FX row.

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **8-bit Ghost** | The halo is pixelated and posterized with everything else | Glow ▸ Pixelate ▸ Posterize | <img src="docs/media/drums-8bit-ghost.png" width="420"> | [▶ drums-8bit-ghost.mp3](docs/media/drums-8bit-ghost.mp3) |
| **Neon Outline** | Only the attacks survive edge detection, and then they glow like neon tubes | Edges ▸ Glow | <img src="docs/media/drums-neon-outline.png" width="420"> | [▶ drums-neon-outline.mp3](docs/media/drums-neon-outline.mp3) |
| **Shattered Mirror** | The mirrored spectrum is broken into blocks | Geometry ▸ Pixelate | <img src="docs/media/drums-shattered-mirror.png" width="420"> | [▶ drums-shattered-mirror.mp3](docs/media/drums-shattered-mirror.mp3) |
| **Lens Flare** | A wide glow pulled back into hard, bright points by contrast | Glow ▸ Shape | <img src="docs/media/synth-lens-flare.png" width="420"> | [▶ synth-lens-flare.mp3](docs/media/synth-lens-flare.mp3) |

### Image effects II

Eight more effects that treat the spectrogram as an image. They aren't in the default rack: these presets add them with the **+** slot.

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **Scattered Echoes** | Each of 12 bands arrives at its own random time, re-rolled twice a second | + Displace | <img src="docs/media/drums-scattered-echoes.png" width="420"> | [▶ drums-scattered-echoes.mp3](docs/media/drums-scattered-echoes.mp3) |
| **Spectral Chirp** | The highs arrive later than the lows, so every hit becomes a rising sweep | + Displace | <img src="docs/media/drums-spectral-chirp.png" width="420"> | [▶ drums-spectral-chirp.mp3](docs/media/drums-spectral-chirp.mp3) |
| **Wavefolder** | The loudest partials fold back down and the middle levels light up: a hollow, inside-out tail | + Fold | <img src="docs/media/synth-wavefolder.png" width="420"> | [▶ synth-wavefolder.mp3](docs/media/synth-wavefolder.mp3) |
| **Neon Rings** | Levels wrap around three times, then glow: bright contour rings in the decay | + Fold ▸ Glow | <img src="docs/media/guitar-neon-rings.png" width="420"> | [▶ guitar-neon-rings.mp3](docs/media/guitar-neon-rings.mp3) |
| **Glitter** | 1-bit error diffusion breaks the tail into sparkling points | + Dither | <img src="docs/media/drums-glitter.png" width="420"> | [▶ drums-glitter.mp3](docs/media/drums-glitter.mp3) |
| **Barber Pole** | Stripes scroll up the spectrum forever over a long tail | + Scanlines | <img src="docs/media/synth-barber-pole.png" width="420"> | [▶ synth-barber-pole.mp3](docs/media/synth-barber-pole.mp3) |
| **Dissolve** | Dither on every repeat: the tail dissolves into sparks as it fades | ↺ + Dither | <img src="docs/media/guitar-dissolve.png" width="420"> | [▶ guitar-dissolve.mp3](docs/media/guitar-dissolve.mp3) |
| **Octave Organ** | Every note doubled one and two octaves up, quieter each time, slightly detuned | + Stack | <img src="docs/media/synth-octave-organ.png" width="420"> | [▶ synth-octave-organ.mp3](docs/media/synth-octave-organ.mp3) |
| **Glitch Repeat** | Each slice comes back three times, a fourth higher each time, gated short | + Stutter | <img src="docs/media/drums-glitch-repeat.png" width="420"> | [▶ drums-glitch-repeat.mp3](docs/media/drums-glitch-repeat.mp3) |
| **Pure Partials** | Only the eight strongest partials ring on: a glassy sine chord | + Partials | <img src="docs/media/guitar-pure-partials.png" width="420"> | [▶ guitar-pure-partials.mp3](docs/media/guitar-pure-partials.mp3) |
| **Kaleido Bells** | One octave of the sound tiled across the spectrum, mirrored, with a bloom | Kaleidoscope ▸ Glow | <img src="docs/media/synth-kaleido-bells.png" width="420"> | [▶ synth-kaleido-bells.mp3](docs/media/synth-kaleido-bells.mp3) |

### The spiders

The granular spider copies fragments of the wet image and places them later in time, like a granular delay drawn on the spectrogram. Auto Freeze holds bands of it in place, ringing and fading. Both can tune what they grab onto a musical scale (see [The spiders](#the-spiders)).

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **Spider Echoes** | Each hit is copied three times, a beat apart, softly blurred | default + Granular | <img src="docs/media/drums-spider-echoes.png" width="420"> | [▶ drums-spider-echoes.mp3](docs/media/drums-spider-echoes.mp3) |
| **Glitch Spider** | Fragments pasted as is, at random sizes and distances: stutters and cut-ups | default + Granular | <img src="docs/media/drums-glitch-spider.png" width="420"> | [▶ drums-glitch-spider.mp3](docs/media/drums-glitch-spider.mp3) |
| **Rising Swarm** | Each copy a fourth above the last, and the copies are copied again | default + Granular | <img src="docs/media/guitar-rising-swarm.png" width="420"> | [▶ guitar-rising-swarm.mp3](docs/media/guitar-rising-swarm.mp3) |
| **Scale Runner** | Copies of each hit climb A minor in steps snapped to the scale and tuned onto its notes | default + Granular | <img src="docs/media/drums-scale-runner.png" width="420"> | [▶ drums-scale-runner.mp3](docs/media/drums-scale-runner.mp3) |
| **Frozen Web** | Auto Freeze catches bands of the guitar mid-note and leaves them hanging for seconds | default + Auto Freeze | <img src="docs/media/guitar-frozen-web.png" width="420"> | [▶ guitar-frozen-web.mp3](docs/media/guitar-frozen-web.mp3) |
| **Crystal Choir** | Held bands tuned 100% onto C major pentatonic: the synth turns into a chord pad | default + Auto Freeze | <img src="docs/media/synth-crystal-choir.png" width="420"> | [▶ synth-crystal-choir.mp3](docs/media/synth-crystal-choir.mp3) |
| **Memory Lane** | Blurred fragments of what was played one to three seconds ago drift back under the playing | default + Granular | <img src="docs/media/guitar-memory-lane.png" width="420"> | [▶ guitar-memory-lane.mp3](docs/media/guitar-memory-lane.mp3) |
| **Déjà Vu** | One long fragment from two to four seconds ago cuts back in twice, in place of what is playing | default + Granular | <img src="docs/media/synth-deja-vu.png" width="420"> | [▶ synth-deja-vu.mp3](docs/media/synth-deja-vu.mp3) |
| **Octave Ladder** | Each hit echoes three times, an octave higher each time | default + Granular | <img src="docs/media/drums-octave-ladder.png" width="420"> | [▶ drums-octave-ladder.mp3](docs/media/drums-octave-ladder.mp3) |
| **Falling Leaves** | Small fragments fall a minor third at each of five or six softly blurred copies | default + Granular | <img src="docs/media/guitar-falling-leaves.png" width="420"> | [▶ guitar-falling-leaves.mp3](docs/media/guitar-falling-leaves.mp3) |
| **Grain Cloud** | Six to eight tiny fragments eight times a second, scattered an octave either way and up to 1.5 s back: a granular cloud | default + Granular | <img src="docs/media/synth-grain-cloud.png" width="420"> | [▶ synth-grain-cloud.mp3](docs/media/synth-grain-cloud.mp3) |
| **Stutter Gun** | A short slice fired back eight times, 60 ms apart, over what is playing | default + Granular | <img src="docs/media/guitar-stutter-gun.png" width="420"> | [▶ guitar-stutter-gun.mp3](docs/media/guitar-stutter-gun.mp3) |
| **Endless Sustain** | Wide bands held for 20 s: every chord piles into a pad | default + Auto Freeze | <img src="docs/media/guitar-endless-sustain.png" width="420"> | [▶ guitar-endless-sustain.mp3](docs/media/guitar-endless-sustain.mp3) |
| **Glass Shards** | Slivers one or two semitones tall, held for 2 s, three grabs a second: twinkling partials | default + Auto Freeze | <img src="docs/media/synth-glass-shards.png" width="420"> | [▶ synth-glass-shards.mp3](docs/media/synth-glass-shards.mp3) |
| **Ghost Drone** | A slow, quiet bed of wide bands held for 30 s under the dry sound | default + Auto Freeze | <img src="docs/media/guitar-ghost-drone.png" width="420"> | [▶ guitar-ghost-drone.mp3](docs/media/guitar-ghost-drone.mp3) |
| **Sample & Hold** | Bands held for a third of a second, three times a second, in place of the sound: stepped holds | default + Auto Freeze | <img src="docs/media/guitar-sample-and-hold.png" width="420"> | [▶ guitar-sample-and-hold.mp3](docs/media/guitar-sample-and-hold.mp3) |
| **Minor Haze** | Held bands tuned onto A minor and left ringing for 8 s: a haze that stays in key | default + Auto Freeze | <img src="docs/media/synth-minor-haze.png" width="420"> | [▶ synth-minor-haze.mp3](docs/media/synth-minor-haze.mp3) |
| **Frozen Stutter** | Tiny grabs held for an instant, six times a second, in place of the sound | default + Auto Freeze | <img src="docs/media/synth-frozen-stutter.png" width="420"> | [▶ synth-frozen-stutter.mp3](docs/media/synth-frozen-stutter.mp3) |

### Loop FX (experimental)

These effects sit inside the feedback loop, so they act again on every repeat of the tail.

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **Crystallizing Tail** | Every repeat is re-pixelated and re-quantized | ↺ Pixelate ▸ Posterize | <img src="docs/media/synth-crystallizing-tail.png" width="420"> | [▶ synth-crystallizing-tail.mp3](docs/media/synth-crystallizing-tail.mp3) |
| **Escher Stairs** | Each repeat is warped again and fans further out from 1 kHz | ↺ Geometry | <img src="docs/media/guitar-escher-stairs.png" width="420"> | [▶ guitar-escher-stairs.mp3](docs/media/guitar-escher-stairs.mp3) |
| **Hall of Mirrors** | The tail folds around 1.5 kHz on every repeat, filling in mirror-image partials | ↺ Geometry | <img src="docs/media/guitar-hall-of-mirrors.png" width="420"> | [▶ guitar-hall-of-mirrors.mp3](docs/media/guitar-hall-of-mirrors.mp3) |
| **Halo Choir** | Partials keep blooming into their neighbours: a breathy choir | ↺ Glow | <img src="docs/media/synth-halo-choir.png" width="420"> | [▶ synth-halo-choir.mp3](docs/media/synth-halo-choir.mp3) |
| **Underwater Bells** | The tail wobbles a little more on every repeat | ↺ Geometry, then Glow | <img src="docs/media/guitar-underwater-bells.png" width="420"> | [▶ guitar-underwater-bells.mp3](docs/media/guitar-underwater-bells.mp3) |

### Freeze

| Preset | Sound | Chain | Spectrogram | Listen |
|---|---|---|---|---|
| **Frozen Drone** | Three snapshots taken during the arpeggio keep ringing under the live tail | default | <img src="docs/media/guitar-frozen.png" width="420"> | [▶ guitar-frozen.mp3](docs/media/guitar-frozen.mp3) |

In the **Chain** column, *default* means Edges ▸ Shape ▸ Pixelate ▸ Posterize ▸ Geometry ▸ Glow, ↺ marks effects placed inside the feedback loop, and + marks effects added to the rack. Only the effects that are switched on are listed.

### On screen

<p align="center">
<img src="docs/media/screenshot-neon.png" alt="Neon Outline on the drum loop: Edges moved before Glow" width="49%">
<img src="docs/media/screenshot-choir.png" alt="Halo Choir on synth stabs: Glow placed inside the feedback loop" width="49%">
</p>
<p align="center">
<img src="docs/media/screenshot-shatter.png" alt="Shattered Mirror on the drum loop: Geometry moved to the front" width="49%">
<img src="docs/media/screenshot-mirrors.png" alt="Hall of Mirrors on guitar: Geometry inside the feedback loop" width="49%">
</p>

## Features

- **A spectral reverb you can see.**
  - Time-axis blur with a true RT60 and frequency-dependent damping.
  - Phase diffusion, from metallic to smooth.
  - Smear, pitch glide and shimmer inside the feedback loop.
- **Image effects as sound effects.**
  - Glow / bloom, sharpen and contrast, edge detection, pixelate in time and frequency, posterize, mirror, warp and wobble, applied after the loop like a post-processing pass.
  - Eight more to add from the rack's **+** slot: **Band displace** (a spectral delay per band), **Gradient fold** (levels loop N times, a spectral wavefolder), **Dither** (error diffusion) **Scanlines** (scrolling stripes), **Stack** (copies stacked at a pitch interval: a harmonizer), **Stutter** (a spectral beat-repeat), **Partials** (keep only the strongest partials, or only the noise) and **Kaleidoscope** (one band tiled up and down the spectrum).
  - **Your rack, your order**: add and remove effects, drag the cards to reorder them, and switch each one on or off.
  - **Loop FX** (experimental): drop an effect *inside* the feedback loop, so it acts again on every repeat of the tail.
- **Two spiders.**
  - A glowing bot walks over the wet spectrogram toward loud areas, grabs fragments with its arms and places copies of them later in time: echoes, stutters, cut-ups and pitch staircases.
  - Arms, fragment size, repeats, distance and pitch offset can each be fixed or random between a min and a max; copies can be blurred or placed as is.
  - Its ice-blue twin, **Auto Freeze**, holds the bands it grabs in place instead, each ringing at its own pitch and fading over a Decay time.
  - **Scales**: both can tune what they grab onto the notes of a key (12 scales, any root), and the granular spider can snap its pitch offsets to the scale's intervals.
- **Freeze snapshots.**
  - Capture the current image as a layer that sustains forever while the effect keeps running on your live playing.
  - Up to 8 layers. Mute, unmute or release them one at a time; each fades in and out smoothly.
- **Near-zero latency.**
  - The dry path is direct.
  - The wet path uses low-delay asymmetric STFT windows, down to 1.3 ms, with a gliding **Pre-delay** from 1 to 500 ms.
- **Stereo or mono.** Use left, right, both, or a forced mono sum as the source. The output is always a wide stereo tail.
- **Presets.**
  - 53 factory sounds, including reordered chains, the added effects, both spiders and Loop FX; save, rename and delete your own.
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
cargo run --release -p spectromorph_live
# or choose devices on start (names can be partial and case-insensitive)
cargo run --release -p spectromorph_live -- --input "MacBook Pro Microphone" --output "Headphones"
cargo run --release -p spectromorph_live -- --list
```

The footer has the device pickers and the **ch** channel picker (`1+2`, `3+4`, … or a single input, such as a guitar in input 2). It also has the **Buffer** slider and a live readout:

```
48000 Hz   dry ≈ 3 in + 20 buffer + 12 out = 35 ms   wet +3.0 ms   dsp 6%   glitches 0   drift 0
```

- The input and output devices can be different. An elastic buffer between them absorbs clock drift and Bluetooth bursts.
- Lower **Buffer** until the glitch counter starts climbing, then back off a little.
- Bluetooth headphones add 150–250 ms of their own, which no software can remove. For playing, use wired headphones or an audio interface.
- The app restores your last sound when it starts.
- **monitor** plays the processed sound on a second output, so you can hear yourself while the main output goes elsewhere. `--monitor NAME` sets it on start; the pickers' sample rate must suit all three devices.
- `--sound NAME` loads a factory or user preset on start, and `--mix 0..1` overrides its dry/wet mix.

#### As a voice changer in a call

Spectromorph can sit between your microphone and Google Meet, Zoom or Teams through a virtual audio device such as [BlackHole 2ch](https://existential.audio/blackhole/) (free, macOS):

```
mic → Spectromorph → BlackHole 2ch → the call's microphone
                  ↘ your headphones (monitor, optional)
```

```sh
scripts/voice-call.sh "Voice Demon"                      # the default is "Voice Robot"
MIC="MacBook Pro Microphone" MONITOR="Headphones" scripts/voice-call.sh
```

1. In the call (Meet: Settings ▸ Audio), set the **microphone to BlackHole 2ch** and the **speakers to your headphones**, so the call's sound doesn't feed back into your mic. Wear headphones.
2. Keep the **Mix** at 100% (the script does this), or your unprocessed voice goes out too.
3. Turn off the call's own noise suppression if it eats the effect.
4. Keep the mic, BlackHole and headphones at the same sample rate (48 kHz) in *Audio MIDI Setup* to avoid a rate switch when the app starts.

The factory presets named **Voice …** are made for this: *Whisper* (only the noise between the partials), *Robot* (a handful of held partials), *Demon* and *Pixie* (stacked copies below and above), *Alien* (a mirrored spectrum) and *Glitch* (short repeats). They are fully wet, with a short decay and a 3 ms pre-delay, so the whole path stays at roughly 40–80 ms. Speech stays understandable, but these are effects, not a natural-sounding pitch shifter.

### The plugins

```sh
cargo xtask bundle-universal spectromorph --release   # VST3 + CLAP, arm64 + x86_64 → target/bundled/
./scripts/install-macos.sh                            # → ~/Library/Audio/Plug-Ins/{VST3,CLAP}
```

The install script moves any previous version into a dated backup folder first. `cargo xtask bundle spectromorph --release` builds for the current architecture only, which is faster.

## Use in a DAW

| DAW | Format |
|---|---|
| Ableton Live | VST3 (Live doesn't load CLAP) |
| Bitwig Studio, Reaper, Studio One, FL Studio | CLAP or VST3 |
| Cubase, Nuendo | VST3 |
| Logic Pro, GarageBand | Not yet: these need Audio Units |

**Ableton Live:** open *Settings → Plug-Ins*, turn on **Use VST3 Plug-In User Folder**, then **Rescan**. Spectromorph appears under *Plug-Ins* as an audio effect.

| | |
|---|---|
| **Latency** | Reported as 0, because the dry path is direct. The wet path is delayed by exactly the Pre-delay, which is part of the sound, so no delay compensation is needed. |
| **Tails** | The plugin tells the host how long it rings (Pre-delay + RT60 + Release), so exports, bounces and Ableton's Freeze/Flatten keep the whole tail. While a snapshot is held, it asks the host to keep processing, so a drone sustains after the clip ends. |
| **Automation** | Every knob, plus **Input**, **Bypass**, **Snapshot** and **Clear snapshots**. Snapshot and Clear fire once each time they switch on, so draw a short pulse in the automation lane. |
| **MIDI** | Any note-on takes a snapshot, and note 0 (C-2) releases them all. To freeze in time with a clip, route a MIDI track to the effect (in Ableton: MIDI track → *MIDI To* → the audio track → *Spectromorph*). |
| **Bypass** | Maps to the host's device on/off. It crossfades over 10 ms and keeps the effect running underneath, so re-enabling it doesn't start from a cold, empty tail. |
| **Project state** | All parameters, plus the selected preset name and the spectrogram palette. |
| **Channels** | Stereo in/out or mono in/out. On a stereo track, the **Input** control picks Stereo, L, R or Sum. |

`./scripts/validate.sh` runs [clap-validator](https://github.com/free-audio/clap-validator), and also [pluginval](https://github.com/Tracktion/pluginval) when it is installed.
- All 33 applicable clap-validator tests pass.
- Four state tests fail because of the plugin framework (nih-plug), not Spectromorph:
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
  - **FFT** size: 512–4096 bins; larger means finer pitch and smoother tails. The default, 4096 (about 12 Hz per bin), keeps the harmonics of a low guitar note apart
  - **Blend** mode: *Sum* (the default) adds the input's energy, like light on film or sound in a room, so held notes build the tail and clicks barely touch it; *Max* keeps the louder of input and tail, like persistence of vision, so every peak is held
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
- **Modules**, laid out as the signal chain they control:
  - **Row 1, the feedback loop**: Feedback ▸ Time blur ▸ ↺, then Freeze, with the two spiders' cards (**Granular** and **Auto Freeze**, stacked) and Output on the right.
  - **Row 2, the image-effect rack**: one card per effect in the rack, in the order they run. Drag a card by its title to reorder; the accent bar shows where it will land. A rack wider than the window scrolls sideways.
  - **+** at the end of the rack lists the effects that aren't in it, each with a one-line description. Pick one and it joins the end of the chain.
  - **⏻** on a card switches that effect off (the knobs keep their values). Right-click a title for Move left / right, Switch off, Remove from rack, and Reset effect order (back to the default six). A removed effect keeps its knob settings for when you add it back.
  - **Loop FX** (top right, experimental) opens a drop zone inside the loop bracket. Effects dropped there run on the fed-back tail.
  - Knobs: drag vertically to turn (hold Shift for fine control), scroll to nudge, double-click to reset.

<p align="center">
<img src="docs/media/screenshot-rack.png" alt="The image-effect rack with the + menu open, listing Displace, Fold, Dither and Scanlines" width="70%">
</p>

<p align="center">
<img src="docs/media/screenshot-loop.png" alt="Crystallizing Tail: Pixelate and Posterize dropped inside the feedback loop" width="70%">
</p>

### The spiders

<p align="center">
<img src="docs/media/screenshot-spider.png" alt="Glitch Spider on the drum loop: the orb, solid boxes over the areas it took, dotted boxes where the copies landed, each tied to the orb by a line" width="90%">
</p>

- **On the spectrogram**, drawn like a detection display: the **orb** is the spider, roaming the top-right corner on its own (not where it grabs) and pinging at each grab. Every area it takes gets a solid square box exactly over that part of the image, every copy a dotted box where it will land, drawn ahead of time so it scrolls in with the copy, a straight line ties each box to the orb, and another ties each copy back to its source. Lines fade after a few seconds; boxes stay until they scroll off. The **overlay** slider (in the spectrogram header, and at the bottom of both spider modals) sets the overlay's opacity; **Tags** (off by default) labels each box: `12b E5–G#5` is arm b of grab 12 and the notes it covers, `12b·2 +5st +250ms` its second copy with its shift and delay, `7a hold C6 −12dB` a frozen band.
- **The cards** at the end of row 1, Granular above Auto Freeze, sum up each spider's settings in two lines; **⏻** switches a spider on and off. Click a card for its settings.
- **Auto Freeze** draws in ice blue, its orb roaming the same corner. A solid box marks each area it averaged; each band it holds is a dotted box from where it was frozen to the right edge, dimming as it decays.
- **Scales**: both modals have the same key (root and scale, shared) and a **Tune** amount per spider that moves grabbed partials onto the scale's notes. The granular spider also has **Snap offsets**, which rounds each repeat's offset to an interval of the scale (+5 st × 3 in C major lands at +5, +9, +14).
- **The settings** open in a modal. Each fragment setting has a **Fixed / Rand** switch: Fixed shows one knob, Rand shows **Min** and **Max**, and each fragment draws its own value between them.
- **What you see is what you hear.** The copies and holds are part of the wet signal that goes back to audio. Each fragment is stored on a grid of 4 rows per semitone; on playback a steady partial is redrawn as a sine's main lobe at its measured pitch (the same width in bins at any Offset), and the copy is phase-locked like the Time Blur tail. Tests re-analyse the output audio: a copied or held tone sounds within about 1.5 dB of how it is drawn, with over 95% of its energy at its pitch.

<p align="center">
<img src="docs/manual/fx/granular-modal.png" alt="The granular spider's settings: Level, Rate, Roam, Feedback, Blend, Blur, a Fixed or Random range for each fragment setting, and the scale" width="70%">
</p>

### Presets

The menu lists 53 factory presets, all of them shown with audio under [Listen](#listen). Your own presets are listed below them.

- **Saving**: **Save** stores the current sound as a new preset. If you've changed one of *your* presets, it overwrites that one; an amber dot next to the name marks unsaved changes.
- **Managing**: the menu can also rename, delete (click twice to confirm), open the folder and rescan it.
- **Files**: user presets are small JSON files keyed by parameter ID:
  - macOS: `~/Library/Application Support/Spectromorph/Presets`
  - Windows: `%APPDATA%\Spectromorph\Presets`
  - Linux: `~/.config/spectromorph/presets`
- **Effect rack**: a preset also stores the image-effect rack (which effects are in it, in order), which are off and which sit in the loop, as readable names (`"chain": {"order": ["glow", "pixelate", …], "off": [], "loop": []}`). Effects not listed in `order` are out of the rack, so older presets, which list the original six, load unchanged.
- **Compatibility**: unknown IDs are ignored, missing ones use the default, and out-of-range values are clamped. Old presets keep loading as parameters are added.

## Controls

| Module | Control | Range (default) | What it does |
|---|---|---|---|
| **Time blur** | Decay (RT60) | 0.1–30 s (3 s) | Time for the tail to fall 60 dB: the length of the time-axis fade |
| | Damping | 0–100% (30%) | Higher frequencies fade faster, like air and wall absorption |
| | Diffusion | 0–100% (35%) | Phase of the tail: 0 rings like a tuned resonator, up to 70% notes sustain with a slow, chorused drift (a hall), 100% is a dense noise wash |
| **Feedback** | Smear | 0–100% (0%) | Blurs the tail across frequency on every pass: chorus, then noise |
| | Glide | ±24 st/s (0) | Diagonal blur: the tail drifts up or down in pitch |
| | Shimmer | 0–100% (0%) | Feeds an octave-up copy back into the tail |
| **Freeze** | Max | 1–8 (4) | Snapshots held at once; taking one more releases the oldest |
| | Level | −30–+6 dB (−3) | Snapshot layer level |
| | Release | 0.1–20 s (3 s) | Fade-out time when a snapshot is released or cleared |
| **Edges** | Edges | 0–100% (0%) | Keeps only what changes: attacks and transitions |
| **Shape** | Sharpen | 0–100% (0%) | Unsharp mask across frequency: more tonal and focused |
| | Contrast | ±1 (0) | Expands (+) or flattens (−) the spectrum's dynamics |
| **Pixelate** | Pixel freq | 1–64 bins (1) | Groups bins into blocks: vocoder-like steps |
| | Pixel time | 0–400 ms (0) | Holds each column for this long: stutter |
| **Posterize** | Posterize | 0–100% (0%) | Quantizes levels: spectral bitcrush |
| **Geometry** | Mirror | 0–100% (0%) | Blends in the spectrum flipped around the pivot |
| | Mirror pivot | 100 Hz–8 kHz (1 kHz) | Centre of the flip |
| | Warp | ±1 (0) | Stretches the frequency axis: bell-like, inharmonic |
| | Wobble / Rate | 0–100% (0%) / 0.05–8 Hz (0.5) | Slow, watery motion of the frequency axis |
| **Glow** | Glow | 0–100% (0%) | Bloom: loud partials grow a soft halo in time and frequency |
| | Threshold | −80–0 dB (−30) | Only partials above this level glow |
| | Size | 0–100% (30%) | Halo spread |
| **Displace** | Time | 0–1000 ms (0) | The longest band delay. 0 is off |
| | Bands | 2–32 (8) | Number of bands, evenly spaced on a log-frequency axis |
| | Shape | ±1 (0) | −1 delays the lows most, 0 gives each band a random delay, +1 delays the highs most |
| | Rate | 0–4 Hz (0) | How often the random pattern re-rolls (each band glides to its new delay) |
| **Fold** | Fold | 1–8× (1×) | How many times the level gradient repeats: levels reach the top N times faster and loop back. 1 is off |
| | Shape | 0–100% (0%) | Smooth triangle fold (0) to hard saw wrap (100%) |
| | Floor | −96 to −24 dB (−72) | Levels this far below the column's loudest bin are left alone |
| **Dither** | Dither | 0–100% (0%) | Blends in an error-diffused version with few levels: sparse, sparkling partials |
| | Levels | 2–16 (2) | Levels between the column's peak and 60 dB below it |
| **Scanlines** | Depth | 0–100% (0%) | How much the bins between the stripes are turned down |
| | Lines | 1–24 /oct (6) | Stripe spacing |
| | Width | 0–100% (50%) | Stripe width |
| | Scroll | ±4 Hz (0) | Moves the stripes up (+) or down (−) the spectrum, endlessly |
| **Stack** | Copies | 0–4 (0) | Copies of the spectrum stacked at the interval. 0 is off |
| | Interval | ±24 st (+12) | Distance between copies; negative stacks them below |
| | Falloff | −24 to 0 dB (−6) | Each copy this much quieter than the last |
| | Detune | 0–50 ct (0) | Copies alternately sharp and flat: chorus |
| **Stutter** | Length | 30–500 ms (125) | Slice length |
| | Repeats | 0–8 (0) | Times each slice is replayed after it plays live. 0 is off |
| | Pitch step | ±12 st (0) | Each repeat this much further up (or down) |
| | Gate | 10–100% (100%) | How much of each repeat sounds |
| **Partials** | Count | 0–64 (0) | How many of the loudest peaks count as partials. 0 is off |
| | Balance | ±1 (+1) | +1 partials only, −1 noise only, 0 both |
| | Smooth | 0–100% (30%) | Holds partials so the set doesn't flicker |
| **Kaleidoscope** | Mix | 0–100% (0%) | How much of the tiled image replaces the sound. 0 is off |
| | Center | 100 Hz–4 kHz (500 Hz) | Centre of the tiled band |
| | Width | 0.25–2 oct (1 oct) | Width of the band and of every tile |
| | Mirror | Off / On (On) | Flips every other tile |
| **Granular** | ⏻ | Off / On (Off) | Switches the spider on. Off, the sound is untouched |
| | Level | 0–100% (70%) | How loud the copies are |
| | Rate | 0.25–8 Hz (1 Hz) | Grabs per second |
| | Roam | 0–100% (50%) | How fast and restlessly the spider walks toward loud areas. 0 keeps it still |
| | Feedback | 0–100% (0%) | How much of the copies can be grabbed again: echoes of echoes |
| | Blend | Replace / Max / Add (Max) | Paste over what's there, keep the louder, or mix |
| | Arms | 1–8 (2–4) | Fragments per grab, fanned out up to an octave around the spider |
| | Width | 10–500 ms (60 ms) | Fragment length |
| | Height | 1–24 st (6 st) | Fragment height |
| | Repeats | 1–8 (3) | Copies of each fragment |
| | Distance | 20–2000 ms (250 ms) | Time between copies |
| | Reach | 0–4000 ms (0) | How far back each fragment is taken from: 0 is what just played, up to 4 s ago. The copies still land Distance after the grab |
| | Offset | ±24 st (0) | Pitch shift added at each repeat |
| | Blur time, Blur freq | 0–100% (0%) | Soften each fragment before it is placed; 0 places it as is |
| | Snap offsets | Off / On (Off) | Round each repeat's offset to an interval of the scale |
| | Tune | 0–100% (0%) | Move the copies' partials onto the scale's notes |
| **Auto Freeze** | ⏻ | Off / On (Off) | Switches Auto Freeze on. Off, the sound is untouched |
| | Level | 0–100% (70%) | How loud the held bands are |
| | Rate | 0.25–8 Hz (0.5 Hz) | Grabs per second |
| | Roam | 0–100% (50%) | How fast and restlessly it walks toward loud areas |
| | Decay | 0.2–30 s (6 s) | Time for a held band to fall 60 dB |
| | Blend | Replace / Max / Add (Max) | Over the image, the louder of the two, or mixed in |
| | Arms | 1–8 (1–3) | Bands per grab |
| | Width | 10–500 ms (120 ms) | How much time each band averages before it is held |
| | Height | 1–24 st (4 st) | Band height |
| | Blur freq | 0–100% (0%) | Feathers the band's edges |
| | Tune | 0–100% (0%) | Move the held partials onto the scale's notes |
| **Scale** (both spiders) | Root | C … B (C) | The key's root |
| | Scale | 12 scales (Major) | Chromatic, Major, Minor, Harmonic minor, Dorian, Phrygian, Lydian, Mixolydian, Major and Minor pentatonic, Blues, Whole tone |
| **Output** | Mix | 0–100% (50%) | Dry/wet. 50% is both at full level |
| | Output | −30–+12 dB (0) | Output gain |
| | Pre-delay | 1–500 ms (95 ms) | Wet delay. The default fits the classic window at FFT 4096; short values use low-delay windows; see [Latency](#latency) |
| **Header** | FFT | 512 / 1024 / 2048 / 4096 (4096) | Frequency resolution versus time resolution |
| | Blend | Max / Sum (Sum) | How the input combines with the tail |
| **Input strip** | Input | Stereo / L / R / Sum | Which channels feed the effect |

The spiders' Arms, Width, Height, Repeats, Distance, Reach and Offset are each a min/max pair (`gr_arms_min`, `gr_arms_max`, `fz_arms_min`, …): equal values are fixed, different ones draw a random value per fragment.

The first six image effects (Edges to Glow) make up the default rack and are listed in their default order; Displace, Fold, Dither, Scanlines, Stack, Stutter, Partials and Kaleidoscope are added with **+**. Drag the cards to change the order. The order is saved in presets and with the DAW project, but it isn't an automatable parameter.

## How it works

```
in ──┬───────────────────────────────────────────────────────── dry ──────────────┐
     │                                                                            (+)── out
     └─ STFT ─▶ [ Shift ▶ Smear ▶ Decay ▶ Phase ▶ (Loop FX) ] ─▶ Snapshots ─▶ Image FX ─▶ Spider ─▶ ISTFT ─▶ pre-delay ── wet ┘
                   ▲                                         │
                   └──────────── feedback texture ───────────┘   (the previous output column)

Image FX, default rack:  Edges ▶ Shape ▶ Pixelate ▶ Posterize ▶ Geometry ▶ Glow   (drag to reorder)
          add with +:    Displace · Fold · Dither · Scanlines
                         Stack · Stutter · Partials · Kaleidoscope
```

The order every column goes through:
1. **The feedback loop**: Shift (Glide, Shimmer) ▸ Smear ▸ Decay (RT60, Damping, Max/Sum blend with the input) ▸ Phase (Diffusion), then any effects you placed in the loop.
2. **Snapshots** are added on top. They never feed back into the tail.
3. **Image FX**, the effects in the rack, in the order of the cards: by default Edges ▸ Shape (Sharpen, Contrast) ▸ Pixelate ▸ Posterize ▸ Geometry (Mirror, Warp, Wobble) ▸ Glow, so bloom comes last as in a renderer.
4. **The spiders**, when on: the granular spider copies fragments of the result into its future, then Auto Freeze holds bands of it in place.
5. Back to audio, then Pre-delay, Mix and Output.

**Kernels as shaders.** Each STFT hop produces one column of the image.
- The kernels in [`crates/spectral-core/src/kernels`](crates/spectral-core/src/kernels) work like fragment shaders. Each one reads the input column and the *feedback texture* (the previous output column) and writes the next column.
- The decay kernel multiplies each bin by `g = 10^(−3·hop / (RT60·fs))` every frame, the per-hop gain that makes a 60 dB fall take exactly RT60 seconds. It then blends the input in with *Max* or *Sum*.
- Phase comes from a phase vocoder with identity phase locking (Laroche & Dolson): each spectral peak advances at its measured frequency (an energy-weighted average over the last 30 ms, so the cut-off frames at a note's end don't detune it), and the bins of its main lobe turn by the same angle, so a partial stays one clean sine instead of beating against itself. Diffusion up to 70% adds a slow random walk to each partial's frequency (up to 10 cents, over about 0.25 s); above it white phase jitter fades in, up to ±π.
- On a window-mode switch the stored phases are turned by the shift between the two windows' centres, so a locked tail lands where the new synthesis window plays it.

**Image FX.** The effects in [`post/`](crates/spectral-core/src/post) run after the loop, like post-processing in a game renderer. They shape what you hear but don't feed back into the tail.
- The rack is a [`ChainOrder`](crates/spectral-core/src/order.rs): a permutation of all ten effects whose first `len` entries are the rack, plus "off" and "in loop" bitmasks, packed into one `u64` so the UI hands it to the audio thread through an atomic. Effects outside the rack cost nothing; one that joins the rack starts with cleared state. Order matters: glow before pixelate quantizes the halo too, and pixelate before glow keeps it soft.
- **Loop FX (experimental).** An effect placed in the loop runs on the output that becomes the next frame's feedback, so it compounds on every repeat: pixelate crystallizes the tail, warp makes it fan out like a second shimmer. Glow, edges and contrast can add energy, so an energy guard scales the loop back to its energy before those effects. That way the Decay kernel's RT60 still bounds the tail and nothing runs away. An effect that changes sides starts with cleared state. Effects that boost peaks (Shape's sharpen and contrast) compound on every frame inside the loop, so even small amounts quickly narrow the tail to a few partials; effects that move or quantize energy (Geometry, Pixelate, Posterize, Glow) are the musical ones there.

**The image effects II.**
- **Band displace** records past columns on the fixed 5.33 ms reference grid (up to 1 s) and reads each band from its own delay, interpolating between columns. Each delayed bin accumulates its true phase advance, as in a phase vocoder, so delayed partials keep their pitch.
- **Gradient fold** maps each bin's level, from Floor to the column's peak, to 0–1, multiplies it by N and folds it back with a triangle or wraps it with a saw: the "gradient doubling" of an image's levels. The output never rises above the input's peak.
- **Dither** quantizes each column to a few levels below its peak with Floyd–Steinberg error diffusion: the error spreads to the next bin and to the next column, so partials sparkle in time as well as frequency. The result is scaled back to the column's power.
- **Stack**, **Stutter** (pitched repeats) and **Kaleidoscope** move partials by peak shifting (Laroche & Dolson): each partial moves with its whole main lobe by a whole number of bins, its peak's phase advances at the new frequency and the lobe keeps its phase offsets, so copies keep the level and cleanness of the original. Unpitched Stutter repeats replay the stored frames as they were, a sample-exact copy of the slice.
- **Partials** finds peaks as in phase locking, keeps the main lobes of the N loudest as the tonal part, and scales the tonal and the residual parts by the balance.
- **Scanlines** is a gain mask of raised-cosine stripes on the log-frequency axis that can scroll, so it can only remove energy.

**The granular spider.** A fixed stage at the end of the wet chain ([`spider.rs`](crates/spectral-core/src/spider.rs)).
- It keeps the last 4.75 s of wet columns (0.75 s for Auto Freeze) on the reference time grid, already reduced to its own log-frequency grid of 48 rows per octave from 30 Hz: each row keeps its loudest bin (or the interpolation at its centre, when narrower than a bin) and that bin's true phase advance. A cell is 4 bytes, the level as a 16-bit log and the advance as a 16-bit offset from the row's centre frequency, so the 4 s that Reach can go back cost about 2 MB per spider whatever the FFT size ([`row_history.rs`](crates/spectral-core/src/row_history.rs)).
- Reach reads that history further back: a fragment ends Reach before the grab, and its copies still land Distance after the grab. On the spectrogram its solid box sits that far back in the picture.
- At each grab it draws the arms' settings, then captures one fragment per frame (so a grab never spikes the CPU) into a pool of 16, read row by row from that history. Offset is then a true pitch shift: a row shift by `st × 4`, with each row's phase advance scaled by `2^(st/12)`.
- Blur is three box passes along time and frequency at capture; the fragment's coverage is the blurred rectangle, so Replace feathers its edges.
- Each placement reads its fragment column by column and resynthesizes phase per bin like a phase vocoder, so copies keep their pitch. Bins no copy touches follow the frame's phase, so a copy that lands later starts in phase.
- The bot glides toward the loudness centroid within an octave around it, with a random walk scaled by Roam.
- Feedback grabs from the frame after the copies, capped at the recent energy of the frame before them, so cascades can move energy around but never add it.

**Auto Freeze** is the same engine in its other mode: it walks and grabs alike, after the granular spider.
- Each arm becomes a one-column fragment: the band's power mean over Width, with each row's phase advance taken from its loudest column. It is held at once, unshifted.
- A held band fades in over 20 ms, then its gain falls as `exp(−6.9·t / Decay)`, 60 dB over Decay; below −60 dB its slot is freed. When all 16 are in use, the quietest is retired with a 50 ms fade so new grabs always land.
- Phase is resynthesized per bin as for the copies, plus Diffusion's slow drift and jitter, so a held band is a drone, a chorused drone or a pad. It grabs from the frame before its own bands, so it never re-freezes them.

**Scales** ([`scale.rs`](crates/spectral-core/src/scale.rs)). Twelve scales as semitone masks, equal temperament, A4 = 440 Hz.
- *Tune* runs once per capture: each cell's true frequency comes from its phase advance (or its row, if the two disagree by more than 2 semitones); it moves toward the nearest scale note by Tune, on the 48-rows-per-octave grid, and its advance is scaled by the same ratio, so the partial really sounds on the note. Cells that meet keep the louder.
- *Snap offsets* replaces each repeat's offset `i × offset` with the nearest interval of the scale counted from the root; ties go toward the source pitch.
- Off, the stage returns before touching anything: the output is bit-identical.

**Snapshots.** A snapshot stores a column's magnitudes and each bin's true phase advance. It then resynthesizes that column on every frame, so it rings at the right pitch indefinitely. Snapshots enter after the loop and before the image FX, so glow, warp and the rest affect them too.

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

The default 95 ms is at least one window at FFT 4096 at 44.1 and 48 kHz, so a hall gets the classic windows and exact pitches; for a tight, low-latency sound use 3 ms at FFT 1024, as most factory presets do.

The spectrogram header shows the resulting wet delay ("wet +95.0 ms"), and the output spectrogram waits for it: each column reaches the right edge when its sound comes out, so what you see is what you hear (the dry input strip stays immediate). The live app's footer adds up the device side as `dry ≈ in + buffer + out`.

## Performance

`cargo bench -p spectral-core` measured these times per 512-sample mono block on an Apple Silicon laptop. Everything is on except freeze. The real-time budget for 512 samples at 48 kHz is 10.7 ms.

| Mode | FFT 1024 | FFT 2048 | FFT 4096 |
|---|---|---|---|
| Classic windows | 38 µs | 43 µs | 52 µs |
| Low-delay, M = 64 (2.7 ms) | | 0.40 ms | 0.76 ms |
| Low-delay, M = 32 (1.3 ms) | | 0.79 ms | 1.6 ms |

The granular spider adds about 11 µs per block with a preset-like setting (2–3 arms) and 35–50 µs at its busiest (8 arms, 8 repeats of 500 ms × 24 st fragments, full blur), measured at FFT 2048. Auto Freeze at its busiest (8 arms, 16 held 24 st bands, tuning on) adds about 23 µs; both at their busiest with tuning, about 75 µs.

Classic mode costs under 0.5% of a core per channel. The shortest Pre-delay settings run many more frames per second; at FFT 4096 that is up to about 15% of a core per channel.

## Development

```sh
cargo test --workspace --release                 # everything
cargo test -p spectral-core --test no_alloc      # the allocation check (debug builds only)
cargo bench -p spectral-core                     # chain benchmarks
./scripts/validate.sh                            # plugin validators
cargo build -p spectromorph --features assert_process_allocs # panic if process() allocates (debug)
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
./scripts/build-icon.sh                              # assets/icon/*.png + Spectromorph.icns from icon-source.png (needs ImageMagick)
./scripts/build-manual-media.sh                      # the manual's card screenshots and click-track spectrograms (docs/manual/fx)
./scripts/build-manual.sh                            # fills chapter 5 and docs/MANUAL.md, then prints docs/Spectromorph-Manual.pdf (needs Chrome)
cargo run --release -p spectromorph_demos            # docs/media/*.mp3 + *.png (needs lame or ffmpeg)
cargo run --release -p spectromorph_live -- --demo guitar --preset Cathedral --palette Magma \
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
    src/order.rs       ChainOrder: the image-effect order, bypass and loop placement
    src/snapshot.rs    freeze snapshots
    src/spider.rs      both spiders (copy and freeze modes); src/scale.rs, the scales; src/history.rs, the column history shared with Band displace; src/row_history.rs, the spiders' long history on their row grid
    src/delay.rs       gliding pad delay line
  plugin/          the VST3/CLAP plugin and everything shared with the live app
    src/engine.rs      dry/wet routing, input modes, bypass, tail, snapshot commands
    src/specs.rs       the one parameter table both hosts are built from
    src/presets.rs     factory presets and the user preset library
    src/demo.rs        synthesized demo instruments
    src/ui/            egui interface: layout, draggable effect chain, spider card and modal, knobs, spectrogram view, preset bar, theme
  live/            standalone app: cpal I/O with an elastic buffer, device and channel pickers, demo mode
  demos/           renders the README's sound samples and spectrograms
assets/icon/       the app icon: source image, PNGs and .icns (scripts/build-icon.sh)
docs/manual/       the owner's manual source (HTML, printed to docs/Spectromorph-Manual.pdf); fx/ holds its per-module pictures
docs/MANUAL.md     the owner's manual in Markdown
scripts/           install-macos.sh, validate.sh, build-manual.sh, build-manual-media.sh, build-icon.sh,
                   manual_modules.py (chapter 5 of both manuals), number_manual.py (page numbers)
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
