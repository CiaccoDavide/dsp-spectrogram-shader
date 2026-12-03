#!/usr/bin/env python3
"""Write the manual's module pages (chapter 5) from one table, into both
docs/manual/manual.html (between <!-- BEGIN:modules --> and <!-- END:modules -->)
and docs/MANUAL.md (between the same markers). The Markdown's preset table and
parameter list (BEGIN:presets, BEGIN:params) are copied from the HTML's tables,
so the two editions can't drift apart.

Each module shows its card (docs/manual/fx/NAME-card.png), its controls and the
click track before and after it (NAME-before.png, NAME-after.png). The pictures
and the settings captions (fx/showcases.json) come from scripts/build-manual-media.sh,
so the text here never repeats a setting.

    python3 scripts/manual_modules.py
"""
import html
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HTML = ROOT / "docs/manual/manual.html"
MD = ROOT / "docs/MANUAL.md"
FX = ROOT / "docs/manual/fx"

# name, title, dot colour, where it sits, summary, [(control, range, what it does)], extra (html, md) or None
MODULES = [
    ("feedback", "Feedback", "var(--cyan)", "Row 1 · in the loop",
     "Moves the tail around on every repeat: blurs it across frequency, slides it in pitch, or feeds an octave-up copy back in. "
     "In the picture each click's tail spreads, drifts upward and grows a ghost an octave higher.",
     [("Smear", "0–100% (0%)", "Blurs the tail across frequency on every pass. Low values add a chorus-like shimmer; high values turn the tail into coloured noise."),
      ("Glide", "±24 st/s (0)", "A diagonal blur: the tail drifts up (positive) or down (negative) in pitch, measured in semitones per second."),
      ("Shimmer", "0–100% (0%)", "Feeds an octave-up copy back into the tail, so a ghost climbs out of it, octave after octave.")], None),
    ("time-blur", "Time blur", "var(--lav)", "Row 1 · in the loop",
     "The reverb itself: a blur along the time axis. Each column of the spectrogram fades into the next, so every click grows a tail "
     "that falls 60 dB in <b>Decay</b> seconds, darker at the top with <b>Damping</b>.",
     [("Decay (RT60)", "0.1–30 s (3 s)", "The time for the tail to fall by 60 dB: the length of the fade along the time axis. Under a second sounds like a room; above 10 s, like a cathedral or a pad."),
      ("Damping", "0–100% (30%)", "High frequencies fade faster than low ones, like air and wall absorption. 0% keeps the tail bright."),
      ("Diffusion", "0–100% (35%)", "The phase of the tail. At 0% each frequency keeps its exact phase and rings like a tuned, metallic resonator. Up to 70% each partial drifts slowly in pitch, by a few cents, with its bins locked together: notes ring on at their pitch, chorused like a hall, and fade over the Decay. Above 70% random phase takes over, and at 100% the tail is a smooth, dense noise wash.")], None),
    ("freeze", "Freeze", "var(--ice)", "Row 1 · after the loop",
     "A snapshot captures one column, magnitudes and each bin's true pitch, and plays it back on every frame, so it rings for as long as you like. "
     "In the picture, the column taken just after the first click becomes a steady band under the clicks that follow.",
     [("Max", "1–8 (4)", "How many snapshots are held at once. Taking one more releases the oldest."),
      ("Level", "−30 to +6 dB (−3 dB)", "The level of the snapshot layer."),
      ("Release", "0.1–20 s (3 s)", "Fade-out time when a snapshot is released or cleared.")], None),
    ("output", "Output", "#c9c3e0", "Row 1 · right",
     "Mixes the wet image back with the dry signal and sets the wet delay. In the picture, the dry clicks come first and the wet tail follows 150 ms later.",
     [("Mix", "0–100% (50%)", "Dry/wet balance. At 50%, both are at full level; above it the dry signal fades, below it the wet one does."),
      ("Output", "−30 to +12 dB (0 dB)", "Output gain."),
      ("Pre-delay", "1–500 ms (95 ms)", "The delay of the wet signal. Moving it glides the delay like tape. The default is long enough for the classic window at FFT 4096, which keeps the tail's pitches exact. Short values switch to low-delay windows (see page <span data-ref=\"latency\">21</span>).")], None),
    ("edges", "Edges", "var(--rose)", "Default position 1",
     "Edge detection along time: keeps only what changes. In the picture the tails disappear and only the click attacks are left.",
     [("Edges", "0–100% (0%)", "Keeps only what changes, the attacks and transitions, and removes the steady parts.")], None),
    ("shape", "Shape", "var(--rose)", "Default position 2",
     "Sharpens and adds contrast across frequency. In the picture the tails narrow onto their loudest partials.",
     [("Sharpen", "0–100% (0%)", "An unsharp mask across frequency. Peaks stand out from their neighbours: the sound becomes more tonal and focused."),
      ("Contrast", "±1 (0)", "Expands (+) or flattens (−) the dynamics of the spectrum. Positive values leave only the loudest partials; negative values bring up the quiet ones.")], None),
    ("pixelate", "Pixelate", "var(--lime)", "Default position 3",
     "Lowers the image's resolution in frequency and time. In the picture each tail becomes a stack of blocks, held for 120 ms at a time.",
     [("Px freq", "1–64 bins (1)", "Groups neighbouring frequency bins into blocks. The spectrum becomes a staircase: vocoder-like and lo-fi. 1 is off."),
      ("Px time", "0–400 ms (0)", "Holds each column for this long before taking a new one: a rhythmic stutter. 0 is off.")], None),
    ("posterize", "Posterize", "var(--lime)", "Default position 4",
     "Reduces the number of levels, like reducing the colours of an image. In the picture the smooth fade of each tail turns into flat bands.",
     [("Posterize", "0–100% (0%)", "Quantizes levels to fewer steps: a spectral bitcrusher.")], None),
    ("geometry", "Geometry", "var(--sky)", "Default position 5",
     "Bends the frequency axis: flips it around a pivot, stretches it, or makes it wobble. In the picture the 1 kHz and 1.5 kHz pings gain mirror images and move apart.",
     [("Mirror", "0–100% (0%)", "Blends in the spectrum flipped around the pivot: lows become highs and highs become lows, an inharmonic shadow of the sound."),
      ("Pivot", "100 Hz–8 kHz (1 kHz)", "The centre of the flip."),
      ("Warp", "±1 (0)", "Stretches (+) or squeezes (−) the frequency axis, so harmonics no longer line up: bell-like and inharmonic."),
      ("Wobble", "0–100% (0%)", "Slow, watery motion of the frequency axis."),
      ("Rate", "0.05–8 Hz (0.5 Hz)", "Speed of the wobble.")], None),
    ("glow", "Glow", "var(--amber)", "Default position 6",
     "Bloom, as in a renderer: loud partials grow a soft halo in time and frequency. In the picture every tail swells into a wide, bright cloud.",
     [("Glow", "0–100% (0%)", "Bloom: loud partials grow a soft halo in time and frequency, like bright lights in a photo."),
      ("Thresh", "−80 to 0 dB (−30 dB)", "Only partials above this level glow. Lower it to make more of the sound bloom."),
      ("Size", "0–100% (30%)", "How far the halo spreads.")], None),
    ("displace", "Displace", "var(--sky)", "Band displace · add with +",
     "Splits the spectrum into bands and delays each one, like displaced lines in a glitched image: a spectral delay. "
     "In the picture the highs arrive later than the lows, so every click bends into a rising chirp.",
     [("Time", "0–1000 ms (0)", "The longest delay. 0 is off."),
      ("Bands", "2–32 (8)", "Number of bands, evenly spaced on a log-frequency axis from 30 Hz up."),
      ("Shape", "±1 (0)", "−1 delays the lows most, 0 gives each band a random delay, +1 delays the highs most. In between, a mix."),
      ("Rate", "0–4 Hz (0)", "How often the random pattern re-rolls. Each band glides to its new delay, so it never clicks. 0 keeps the pattern fixed.")], None),
    ("fold", "Fold", "var(--amber)", "Gradient fold · add with +",
     "Pushes the levels through a repeating gradient: they reach the top N times faster and loop back. A spectral wavefolder. "
     "In the picture the loudest part of each tail wraps around into bright contour arcs.",
     [("Fold", "1–8× (1×)", "How many times the level gradient repeats. Loud partials cycle down to quiet and up again. 1× is off."),
      ("Shape", "0–100% (0%)", "Smooth triangle fold (0%) to hard saw wrap (100%), where levels jump back to the bottom: contour rings."),
      ("Floor", "−96 to −24 dB (−72 dB)", "Levels this far below each column's loudest bin are left alone, so the noise floor is never lifted.")], None),
    ("dither", "Dither", "var(--lime)", "Add with +",
     "Error diffusion, like a 1-bit image: each column keeps only a few levels and the error spreads to its neighbours. "
     "In the picture the smooth tails break into sparse points at the same overall level.",
     [("Dither", "0–100% (0%)", "Blends in the dithered version of each column. 0 is off."),
      ("Levels", "2–16 (2)", "Levels between the column's peak and 60 dB below it.")], None),
    ("scanlines", "Scanlines", "var(--rose)", "Add with +",
     "Dark stripes across the frequency axis, like a CRT: a comb that can scroll up or down forever. In the picture the stripes cut through the tails and climb.",
     [("Depth", "0–100% (0%)", "How much the bins between the stripes are turned down. 0 is off."),
      ("Lines", "1–24 /oct (6)", "Stripe spacing, per octave."),
      ("Width", "0–100% (50%)", "Stripe width. The edges are soft, so it doesn't buzz."),
      ("Scroll", "±4 Hz (0)", "Moves the stripes up (+) or down (−) the spectrum, endlessly: a barber-pole phaser.")], None),
    ("stack", "Stack", "var(--cyan)", "Vertical copies · add with +",
     "A vertical duplicator: copies of the whole spectrum stacked at a pitch interval, like a harmonizer or an organ's octave stops. "
     "Each partial moves with its whole main lobe and keeps its own phase, so every copy is as clean and as loud as the original. "
     "In the picture each click grows three copies, one, two and three octaves up, each fainter than the last.",
     [("Copies", "0–4 (0)", "How many copies to stack. 0 is off."),
      ("Interval", "±24 st (+12)", "The distance between copies, in semitones. Copy 2 sits two intervals away, and so on. Negative stacks them below: sub-octaves."),
      ("Falloff", "−24 to 0 dB (−6 dB)", "Each copy is this much quieter than the one before it."),
      ("Detune", "0–50 ct (0)", "Pushes the copies off the interval by this many cents, alternately sharp and flat: a chorus-like thickness.")], None),
    ("stutter", "Stutter", "var(--sky)", "Copies in time · add with +",
     "A horizontal duplicator, like a beat-repeat: the first slice of each cycle passes live and is recorded, then it repeats. "
     "Unpitched repeats are exact copies of the slice, attacks and all. "
     "In the picture every other click falls in a live slice and comes back twice, each repeat a fourth higher; the clicks that fall during the repeats are replaced.",
     [("Length", "30–500 ms (125 ms)", "The slice length. One cycle is the live slice plus its repeats."),
      ("Repeats", "0–8 (0)", "How many times each slice is played again. 0 is off."),
      ("Pitch step", "±12 st (0)", "Each repeat moves this many semitones further from the slice: rising or falling stairs."),
      ("Gate", "10–100% (100%)", "How much of each repeat sounds. Short gates chop the repeats into stabs.")], None),
    ("partials", "Partials", "var(--ice)", "Tonal / noise split · add with +",
     "Splits each column into its strongest partials and the noise between them. Keep only the partials and any sound turns into a few pure sines; "
     "keep only the noise and you hear the breath, scrape and room without the notes. "
     "In the picture only the eight strongest lines of each tail survive.",
     [("Count", "0–64 (0)", "How many of the loudest peaks count as partials. 0 is off."),
      ("Balance", "±1 (+1)", "+1 keeps only the partials, −1 only the noise, 0 both (no change)."),
      ("Smooth", "0–100% (30%)", "Holds a partial for a moment after it drops out of the loudest, so the chosen set doesn't flicker.")], None),
    ("kaleidoscope", "Kaleidoscope", "var(--lav)", "Band tiling · add with +",
     "Takes one band of the spectrum and tiles it up and down the whole range, every other tile mirrored, like a kaleidoscope. "
     "Each partial in the band reappears in every tile at its new pitch. "
     "In the picture the octave around 500 Hz repeats as a ladder of copies from the lows to the highs.",
     [("Mix", "0–100% (0%)", "How much of the tiled image replaces the sound. 0 is off."),
      ("Center", "100 Hz–4 kHz (500 Hz)", "The centre of the band that is tiled."),
      ("Width", "0.25–2 oct (1 oct)", "The width of the band, and of every tile."),
      ("Mirror", "Off / On (On)", "Flips every other tile, so neighbouring tiles meet at matching edges.")], None),
    ("granular", "Granular", "var(--spider)", "Row 1 · before Output",
     "The granular spider: a glowing bot that walks over the wet spectrogram, grabs rectangular fragments of it with its arms, and places copies of them later in time, "
     "like a granular delay drawn on the image. Its settings live in a modal: click its card. "
     "In the picture each click is copied three times, 100 ms apart, each copy a fourth higher than the last.",
     [("⏻", "Off / On (Off)", "Switches the spider on. Off, the sound is bit-for-bit untouched."),
      ("Level", "0–100% (70%)", "How loud the copies are."),
      ("Rate", "0.25–8 Hz (1 Hz)", "Grabs per second."),
      ("Roam", "0–100% (50%)", "How fast and how restlessly the spider walks toward the loud part of the spectrum near it. 0 keeps it still."),
      ("Feedback", "0–100% (0%)", "How much of the copies can be grabbed again: echoes of echoes. Bounded, so it never runs away."),
      ("Blend", "Replace / Max / Add (Max)", "How a copy lands. <b>Replace</b> pastes it over what's there (abrupt cut-ups), <b>Max</b> keeps the louder of the two, <b>Add</b> mixes them."),
      ("Arms", "1–8 (2–4)", "Fragments per grab, fanned out up to an octave above and below the spider."),
      ("Width", "10–500 ms (60 ms)", "How long each fragment is."),
      ("Height", "1–24 st (6 st)", "How tall each fragment is."),
      ("Repeats", "1–8 (3)", "How many times each fragment is placed again."),
      ("Distance", "20–2000 ms (250 ms)", "Time between one copy and the next."),
      ("Reach", "0–4000 ms (0)", "How far back each fragment is taken from: 0 is what just played, up to 4 s ago, anywhere in the picture. The copies still land Distance after the grab."),
      ("Offset", "±24 st (0)", "Pitch shift added at each repeat: +5 st makes a rising staircase of fourths."),
      ("Blur time, Blur freq", "0–100% (0%)", "Soften each fragment along time and frequency before it is placed. At 0 it is placed as is: hard edges, glitchy.")], None),
    ("auto-freeze", "Auto Freeze", "var(--ice)", "Row 1 · under Granular",
     "The granular spider's twin, in ice blue. It walks and grabs the same way, but each arm <b>freezes</b> its band where it found it: the band keeps ringing at its own pitch, "
     "fading in over 20 ms and falling 60 dB over <b>Decay</b>, like an automatic, band-limited Freeze. Up to 16 bands are held at once; when it is full, the quietest one gives way. "
     "In the picture it freezes a 6-semitone band of each click and lets it ring out over 1.5 s.",
     [("⏻", "Off / On (Off)", "Switches Auto Freeze on. Off, the sound is bit-for-bit untouched."),
      ("Level", "0–100% (70%)", "How loud the held bands are."),
      ("Rate", "0.25–8 Hz (0.5 Hz)", "Grabs per second."),
      ("Roam", "0–100% (50%)", "How fast and how restlessly it walks toward loud areas. 0 keeps it still."),
      ("Decay", "0.2–30 s (6 s)", "Time for a held band to fall 60 dB."),
      ("Blend", "Replace / Max / Add (Max)", "How a held band sits on the image: over it, the louder of the two, or mixed in."),
      ("Arms", "1–8 (1–3)", "Bands per grab, fanned out up to an octave around the spider."),
      ("Width", "10–500 ms (120 ms)", "How much time each band averages before it is held: short is a snapshot, long is smooth."),
      ("Height", "1–24 st (4 st)", "How tall each band is."),
      ("Blur freq", "0–100% (0%)", "Feathers the band's top and bottom edges."),
      ("Diffusion", "Time blur card", "As for Freeze: 0 holds a still drone, the middle a slowly chorused one, 100% a smooth noise pad.")], None),
]

PICTURES_HTML = ('<p class="small">The pictures: a metronome click track (an impulse plus a short 1 kHz ping, 1.5 kHz on the first beat) '
                 'played through a short, wet-only tail (Decay 0.4 s, Mix 100%, FFT 1024, Max blend, 3 ms pre-delay). <b>Before</b> has the module\'s own knobs at their defaults; '
                 '<b>After</b> uses the settings on the card. Spectrograms span 6 s and 30 Hz–18 kHz.</p>')
PICTURES_MD = ("The pictures: a metronome click track (an impulse plus a short 1 kHz ping, 1.5 kHz on the first beat) played through a short, "
               "wet-only tail (Decay 0.4 s, Mix 100%, FFT 1024, Max blend, 3 ms pre-delay). **Before** has the module's own knobs at their defaults; **After** uses the "
               "settings on the card. Spectrograms span 6 s and 30 Hz–18 kHz.")

DECAY_HTML = '''  <h3>How the decay works</h3>
  <p>On every frame, each frequency bin of the previous output is multiplied by the gain that makes a 60 dB fall take exactly <b>Decay</b> seconds, then combined with the new input using <b>Blend</b>. In tests, the measured RT60 lands within 10% of the setting in every FFT size and window mode.</p>
  <div class="note memo" data-label="TIPS">
    <ul>
      <li>For a hall that sustains notes (guitar, keys, voice), keep <b>Diffusion</b> around 30–50%, add a little <b>Damping</b>, and keep the FFT at 4096 with a Pre-delay of 85 ms or more, as <b>Init</b> and <b>Guitar Hall</b> do: smaller windows can't keep the harmonics of low notes apart. Above 70% the tail turns into a noise wash; at 0% it rings like metal.</li>
      <li><b>Glide</b> at ±3–8 st/s with a long decay gives rising smoke or falling ghosts. Combine a little <b>Smear</b> to soften the steps.</li>
      <li><b>Sum</b> blend builds the tail from what you hold, like a room: a sustained note fills it and a pick attack hardly does. <b>Max</b> holds every peak at full level, clicks included, which suits drums and glitchy sounds. With Sum, long decays build up more: lower <b>Mix</b> or <b>Output</b> to compensate.</li>
    </ul>
  </div>
  <h3>Working with snapshots</h3>
  <table>
    <tr><th style="width:36%">To…</th><th>Do this</th></tr>
    <tr><td class="n">Freeze what's sounding</td><td>Press <b>Snapshot</b> <span class="k">10</span>, send any MIDI note (plug-in), or automate the <b>Snapshot</b> parameter</td></tr>
    <tr><td class="n">Mute or unmute one layer</td><td>Click its tile. It fades out and back in at the same pitch and level</td></tr>
    <tr><td class="n">Release one layer</td><td>Click the <b>✕</b> on its tile, or right-click the tile</td></tr>
    <tr><td class="n">Release everything</td><td><b>Clear all</b> <span class="k">11</span>, MIDI note 0 (C−2), or automate <b>Clear snapshots</b></td></tr>
  </table>
  <div class="note memo" data-label="MEMO"><p>In a DAW, Spectromorph asks the host to keep processing while a snapshot is held, so a drone sustains after the clip ends. Release the snapshots to let the track go quiet.</p></div>
'''
DECAY_MD = '''#### How the decay works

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
'''

IMAGE_FX_HTML = ('  <h2 class="bar" style="margin-top:0">Image FX</h2>\n'
                 '  <p>The image effects work like post-processing in a game renderer: they shape what you hear, but in their normal place they don\'t feed back into the tail. '
                 'The first six make up the default rack and are described in their default order; four more can be added with <b>+</b> (page <span data-ref="fx2">15</span>). '
                 'Chapter 6 explains how to change the rack. Most are off at their default value, so a card only does something once you turn its main knob up.</p>\n')
IMAGE_FX_MD = ("### Image FX\n\nThe image effects work like post-processing in a game renderer: they shape what you hear, but in their normal place they don't feed back into the tail. "
               "The first six make up the default rack and are described in their default order; four more can be added with **+** ([Image FX II](#image-fx-ii)). "
               "[Chapter 6](#6-the-effect-chain) explains how to change the rack. Most are off at their default value, so a card only does something once you turn its main knob up.\n")
FX2_HTML = ('  <h2 class="bar" style="margin-top:0">Image FX II</h2>\n'
            '  <p>Eight more effects that treat the spectrogram as an image: four that reshape it, and four that copy, split or tile it. They aren\'t in the default rack: add them with the <b>+</b> slot at the end of the Image FX row (chapter 6).</p>\n')
FX2_MD = ("### Image FX II\n\nEight more effects that treat the spectrogram as an image: four that reshape it, and four that copy, split or tile it. They aren't in the default rack: add them with the **+** slot "
          "at the end of the Image FX row ([chapter 6](#6-the-effect-chain)).\n")
LOOP_HTML = ('  <div class="chap"><div class="num">5</div><div><div class="kicker">The sound modules</div><h1>The feedback loop</h1></div></div>\n'
             '  <p>The two cards inside the <b>Feedback loop</b> bracket shape the tail. Everything there runs again on every repeat, so small settings add up over time. '
             'Freeze and Output sit after the loop.</p>\n')
LOOP_MD = ("### The feedback loop, Freeze and Output\n\nThe two cards inside the **Feedback loop** bracket shape the tail. Everything there runs again on every repeat, "
           "so small settings add up over time. Freeze and Output sit after the loop.\n")

SPIDER_INTRO_HTML = ('  <h2 class="bar" style="margin-top:0">The spiders</h2>\n'
                     '  <p>The last stage before Output works on the finished wet image. It is not part of the rack: two spiders, <b>Granular</b> and <b>Auto Freeze</b>, '
                     'have small cards stacked at the end of row 1, each with a summary of its settings. Both can run at once. On the spectrogram you can watch them work.</p>\n')
SPIDER_INTRO_MD = ("### The spiders\n\nThe last stage before Output works on the finished wet image. It is not part of the rack: its cards always sit "
                   "at the end of row 1: two spiders, **Granular** and **Auto Freeze**, have small cards stacked there, each with a summary of its settings. "
                   "Both can run at once. On the spectrogram you can watch them work.\n")
SPIDER_HTML = '''  <div class="shot" style="width:56%;margin:1mm auto 3mm"><img src="fx/granular-modal.png" alt="The granular spider's settings"></div>
  <p class="cap" style="margin-top:-2mm">The settings modal. Esc, a click outside or <b>Done</b> closes it; <b>Reset</b> puts the spider's settings back to their defaults (it stays on or off, and the key is kept).</p>
  <h3>Fixed or random</h3>
  <p>Each fragment setting (Arms, Width, Height, Repeats, Distance, Reach, Offset) has a <b>Fixed</b> / <b>Rand</b> switch. Fixed shows one knob. Rand shows <b>Min</b> and <b>Max</b>, and each fragment draws its own value between them; the bar under the switch shows the range. On the card a random setting reads as <b>a–b</b>.</p>
  <h3>On the spectrogram</h3>
  <div class="shot" style="width:84%;margin:1mm auto 2mm"><img src="../media/screenshot-spider.png" alt="The granular spider on the spectrogram"></div>
  <ul>
    <li>The <b>orb</b> is the spider. It roams the top-right corner of the image on its own (where it floats has nothing to do with where it grabs) and pings at each grab.</li>
    <li>Every area it takes gets a <b>solid box</b>, exactly over that part of the image; with Reach up it sits seconds back in the picture.</li>
    <li>Every copy gets a <b>dotted box</b> where it will land, as soon as it is scheduled: it waits off the right edge and scrolls in with the copy.</li>
    <li>A straight line ties each box to the orb, solid or dotted like the box, and another ties each copy back to its source. Lines fade after a few seconds; boxes stay until they scroll off.</li>
    <li>The <b>overlay</b> slider (in the spectrogram header, and at the bottom of both spider modals) sets how strongly all this is drawn (double-click for 100%). <b>Tags</b> (off by default) labels each box: <b>12b E5–G#5</b> is arm b of grab 12 and the notes it covers, <b>12b·2 +5st +250ms</b> its second copy and how far it was shifted and delayed, <b>7a hold C6 −12dB</b> a frozen band's note and level, and <b>lost</b> an arm that found no free slot.</li>
  </ul>
  <div class="note memo" data-label="TIPS">
    <ul>
      <li>For echoes, use Max, a little blur, and Distance on the beat (250 ms is an eighth note at 120 BPM).</li>
      <li>Every copy is played as it is drawn: each partial comes back as one clean, phase-locked tone at its level and pitch, whatever the Offset. For copies of close notes (chords, low strings), keep the FFT at 4096.</li>
      <li>For stutters and cut-ups, use Replace, no blur, and random Width and Distance.</li>
      <li>Offset with a few Repeats makes arpeggios out of single hits; Feedback keeps them climbing.</li>
      <li>Reach with Replace turns the spider into a phrase sampler of the last few seconds: what you played earlier cuts back in over what you play now.</li>
    </ul>
  </div>
'''
SPIDER_MD = '''<img src="manual/fx/granular-modal.png" alt="The granular spider's settings" width="560">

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
'''

SCALE_HTML = '''  <h2 class="bar" style="margin-top:0">Scales</h2>
  <p>Both spiders can put what they grab in key. The key (a <b>root</b> and one of 12 <b>scales</b>) is shared: set it in either modal.</p>
  <div class="shot" style="width:56%;margin:1mm auto 3mm"><img src="fx/auto-freeze-modal.png" alt="Auto Freeze's settings"></div>
  <table>
    <tr><th style="width:20%">Control</th><th style="width:24%">Range (default)</th><th>What it does</th></tr>
    <tr><td class="n">Root</td><td class="r">C … B (C)</td><td>The key's root note.</td></tr>
    <tr><td class="n">Scale</td><td class="r">12 scales (Major)</td><td>Chromatic, Major, Minor, Harmonic minor, Dorian, Phrygian, Lydian, Mixolydian, Major and Minor pentatonic, Blues, Whole tone.</td></tr>
    <tr><td class="n">Tune</td><td class="r">0–100% (0%), each spider</td><td>Moves each grabbed partial toward the nearest note of the scale: at 100% every partial lands on a note, like a spectral autotune. 0 leaves the pitch alone.</td></tr>
    <tr><td class="n">Snap offsets</td><td class="r">Off / On (Off), Granular</td><td>Rounds each repeat's pitch offset to an interval of the scale, counted from the root. +5 st × 3 in C major lands at +5, +9, +14.</td></tr>
  </table>
  <h3>On the spectrogram</h3>
  <ul>
    <li>Auto Freeze's <b>orb</b> is ice blue and roams the same corner. A solid box marks each area it averaged.</li>
    <li>Each <b>held band</b> is a dotted box from where it was frozen to the right edge, and dims as it decays.</li>
  </ul>
  <div class="note memo" data-label="TIPS">
    <ul>
      <li>Low Diffusion and a long Decay turn a passing chord into a drone; high Diffusion into a pad.</li>
      <li>Tune 100% on a pentatonic scale makes anything sound like a chord: try it on noise.</li>
      <li>Auto Freeze with Replace and short Decay gives stuttering, held glitches.</li>
    </ul>
  </div>
'''
SCALE_MD = '''### Scales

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
'''

# pages: (attributes, [items]); an item is a module name or a ("raw", html) block
PAGES = [
    ('data-chapter="5"', [("raw", LOOP_HTML), ("raw", "  " + PICTURES_HTML + "\n"), "feedback"]),
    ("", ["time-blur", "freeze"]),
    ("", ["output", ("raw", DECAY_HTML)]),
    ("", [("raw", IMAGE_FX_HTML), "edges", "shape"]),
    ("", ["pixelate", "posterize"]),
    ("", ["geometry", "glow"]),
    ('data-anchor="fx2"', [("raw", FX2_HTML), "displace", "fold"]),
    ("", ["dither", "scanlines"]),
    ("", ["stack", "stutter"]),
    ("", ["partials", "kaleidoscope"]),
    ('data-anchor="granular"', [("raw", SPIDER_INTRO_HTML), "granular"]),
    ("", [("raw", SPIDER_HTML)]),
    ("", ["auto-freeze"]),
    ('data-anchor="scales"', [("raw", SCALE_HTML)]),
]
# the Markdown keeps the same order, with these headings and blocks in between
MD_ORDER = [("raw", LOOP_MD), ("raw", PICTURES_MD + "\n"), "feedback", "time-blur", "freeze", "output", ("raw", DECAY_MD),
            ("raw", IMAGE_FX_MD), "edges", "shape", "pixelate", "posterize", "geometry", "glow",
            ("raw", FX2_MD), "displace", "fold", "dither", "scanlines", "stack", "stutter", "partials", "kaleidoscope",
            ("raw", SPIDER_INTRO_MD), "granular", ("raw", SPIDER_MD),
            "auto-freeze", ("raw", SCALE_MD)]


def shows():
    return {s["name"]: s for s in json.loads((FX / "showcases.json").read_text())}


def before_label(m, s):
    return "Before: the dry click track" if s["dry_before"] else f"Before: {m[1]} at its defaults"


def module_html(m, s):
    name, title, dot, where, summary, controls, _ = m
    rows = "\n".join(f'    <tr><td class="n">{c}</td><td class="r">{r}</td><td>{w}</td></tr>' for c, r, w in controls)
    border = ";border:.3mm solid var(--ink)" if dot.startswith("#") else ""
    return f'''  <div class="mod"><span class="dot" style="background:{dot}{border}"></span><span class="name">{title}</span><span class="where">{where}</span></div><div class="rule"></div>
  <div class="fx-top"><img src="fx/{name}-card.png" alt="The {title} card"><p>{summary}</p></div>
  <table>
    <tr><th style="width:20%">Control</th><th style="width:24%">Range (default)</th><th>What it does</th></tr>
{rows}
  </table>
  <div class="ba">
    <div><img src="fx/{name}-before.png" alt=""><div class="cap">{before_label(m, s)}</div></div>
    <div><img src="fx/{name}-after.png" alt=""><div class="cap">After: {html.escape(s["after"])}</div></div>
  </div>
'''


def strip_tags(t):
    t = re.sub(r"<b>(.*?)</b>", r"**\1**", t)
    t = re.sub(r'<span data-ref="latency">\d+</span>', "[Latency](#latency-and-pre-delay)", t)
    t = t.replace("see page [Latency]", "see [Latency]")
    return re.sub(r"<[^>]+>", "", t)


def module_md(m, s):
    name, title, _, where, summary, controls, _ = m
    rows = "\n".join(f"| {c} | {r} | {strip_tags(w)} |" for c, r, w in controls)
    return f'''#### {title}

*{where}*

<img src="manual/fx/{name}-card.png" alt="The {title} card" height="110">

{strip_tags(summary)}

| Control | Range (default) | What it does |
|---|---|---|
{rows}

<table><tr>
<td width="50%"><img src="manual/fx/{name}-before.png" alt="{before_label(m, s)}"></td>
<td width="50%"><img src="manual/fx/{name}-after.png" alt="After: {s["after"]}"></td>
</tr><tr>
<td><sub>{before_label(m, s)}</sub></td>
<td><sub>After: {s["after"]}</sub></td>
</tr></table>
'''


def replace_between(text, body, path, key="modules"):
    a, b = f"<!-- BEGIN:{key} -->", f"<!-- END:{key} -->"
    if a not in text or b not in text:
        raise SystemExit(f"{path}: markers {a} … {b} not found")
    return text[: text.index(a) + len(a)] + "\n" + body + text[text.index(b):]


def presets_md(page):
    rows = re.findall(r'<tr><td class="n">(\d+)</td><td><b>(.*?)</b><div class="desc">(.*?)</div></td><td class="chain">(.*?)</td><td><img src="\.\./media/(.*?)"', page)
    out = ["| # | Preset | Sound | Chain | Spectrogram |", "|---|---|---|---|---|"]
    out += [f'| {n} | **{name}** | {desc} | {chain} | <img src="media/{img}" width="300"> |' for n, name, desc, chain, img in rows]
    return "\n".join(out) + "\n"


def params_md(page):
    out = ["| Module | Name | ID | Range | Default | Scale |", "|---|---|---|---|---|---|"]
    for row in re.findall(r"<tr><td(?: class=\"n\")?>([^<]*)</td><td>([^<]*)</td><td class=\"r\">([^<]*)</td><td>([^<]*)</td><td>([^<]*)</td><td>([^<]*)</td></tr>", page):
        mod, name, pid, rng, dflt, scale = row
        pid = f"`{pid}`" if pid != "—" else pid
        out.append(f"| {f'**{mod}**' if mod else ''} | {name} | {pid} | {rng} | {dflt} | {scale} |")
    return "\n".join(out) + "\n"


def main():
    sh = shows()
    mods = {m[0]: m for m in MODULES}
    missing = set(mods) ^ set(sh)
    if missing:
        raise SystemExit(f"modules and showcases differ: {sorted(missing)}")
    pages = []
    for attrs, items in PAGES:
        body = ""
        for i, it in enumerate(items):
            if isinstance(it, tuple):
                body += it[1]
            else:
                block = module_html(mods[it], sh[it])
                if i == 0:
                    block = block.replace('<div class="mod">', '<div class="mod" style="margin-top:0">', 1)
                body += block
        a = f" {attrs}" if attrs else ""
        pages.append(f'''<section class="page odd"{a}>
  <div class="rh"><span><b>Spectromorph</b> Owner's Manual</span><span>5 · The sound modules</span></div>
  <div class="tab t5">Modules</div>
{body}  <div class="pn">0</div>
</section>
''')
    HTML.write_text(replace_between(HTML.read_text(), "\n".join(pages), HTML))
    md = []
    for it in MD_ORDER:
        md.append(it[1] if isinstance(it, tuple) else module_md(mods[it], sh[it]))
    text = replace_between(MD.read_text(), "\n".join(md), MD)
    page = HTML.read_text()
    text = replace_between(text, presets_md(page), MD, "presets")
    text = replace_between(text, params_md(page), MD, "params")
    MD.write_text(text)
    print(f"wrote {len(pages)} module pages and {len(MODULES)} Markdown sections")


if __name__ == "__main__":
    main()
