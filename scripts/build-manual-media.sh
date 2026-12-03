#!/bin/sh
# Regenerate the manual's per-module pictures in docs/manual/fx:
#   NAME-card.png    the module's card, screenshotted from the live app with the showcase settings
#   NAME-before.png  the click track before the effect (the module's own knobs at their defaults)
#   NAME-after.png   the click track through the showcase
#   granular-modal.png, auto-freeze-modal.png  the spiders' settings modals
# The showcases live in crates/plugin/src/showcase.rs. Opens a window per card (about 3 s each).
set -e
cd "$(dirname "$0")/.."
OUT=docs/manual/fx
cargo build --release -q -p spectromorph_live -p spectromorph_demos
# the renderer prints one "name:card title" line per showcase
cargo run --release -q -p spectromorph_demos -- --manual "$OUT" | while IFS=: read -r name card; do
  target/release/spectromorph_live --showcase "$name" --card "$card" --screenshot "$OUT/$name-card.png" --after 2 >/dev/null
  echo "$OUT/$name-card.png"
done
# the spider's settings modal, and the spider on the spectrogram
target/release/spectromorph_live --showcase granular --spider-modal granular --card "Granular settings" --screenshot "$OUT/granular-modal.png" --after 2 >/dev/null
echo "$OUT/granular-modal.png"
target/release/spectromorph_live --showcase auto-freeze --spider-modal freeze --card "Auto Freeze settings" --screenshot "$OUT/auto-freeze-modal.png" --after 2 >/dev/null
echo "$OUT/auto-freeze-modal.png"
