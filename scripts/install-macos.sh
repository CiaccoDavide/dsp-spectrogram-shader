#!/usr/bin/env bash
# Install the built Spectro Blur plugins for the current user, so DAWs find them:
#   VST3 -> ~/Library/Audio/Plug-Ins/VST3   (Ableton Live, Reaper, Bitwig, Studio One, Cubase…)
#   CLAP -> ~/Library/Audio/Plug-Ins/CLAP   (Bitwig, Reaper, Studio One, FL Studio…)
# Build first: cargo xtask bundle-universal spectro_blur --release
set -euo pipefail
cd "$(dirname "$0")/.."
src=target/bundled
backup="$HOME/Library/Audio/Plug-Ins/.spectro-blur-backup/$(date +%Y%m%d-%H%M%S)"
for kind in vst3 clap; do
    bundle="$src/Spectro Blur.$kind"
    [ -d "$bundle" ] || { echo "missing $bundle (run: cargo xtask bundle-universal spectro_blur --release)"; exit 1; }
    dest="$HOME/Library/Audio/Plug-Ins/$(echo "$kind" | tr a-z A-Z)"
    mkdir -p "$dest"
    if [ -e "$dest/Spectro Blur.$kind" ]; then
        mkdir -p "$backup"
        mv "$dest/Spectro Blur.$kind" "$backup/"
    fi
    cp -R "$bundle" "$dest/"
    # locally built bundles aren't quarantined, but copies from elsewhere can be
    xattr -dr com.apple.quarantine "$dest/Spectro Blur.$kind" 2>/dev/null || true
    echo "installed $dest/Spectro Blur.$kind"
done
[ -d "$backup" ] && echo "previous versions moved to $backup"
echo "Now rescan plugins in your DAW (Ableton: Settings > Plug-Ins > enable 'Use VST3 Plug-In User Folder', then Rescan)."
