#!/usr/bin/env bash
# Spectromorph as a voice changer for calls (Google Meet, Zoom, Teams…).
#
#   mic -> Spectromorph -> BlackHole 2ch -> the call's microphone
#                       \-> your headphones (optional monitor)
#
# usage: scripts/voice-call.sh [PRESET]            (default "Voice Robot")
#   MIC="MacBook Pro Microphone"   input device (default: the system default input)
#   MONITOR="Headphones"           also play the processed voice here, to hear yourself
#   VIRTUAL="BlackHole 2ch"        the virtual device the call listens to
#   BUFFER_MS=30                   safety buffer; raise it if the footer shows glitches
#
# In the call app, choose the virtual device as the microphone and your headphones as the
# speakers (otherwise the call's sound feeds back into the mic). Wear headphones.
# Presets: Voice Whisper, Voice Robot, Voice Demon, Voice Pixie, Voice Alien, Voice Glitch,
# or any preset name, user presets included. List devices with: scripts/voice-call.sh --list
set -euo pipefail
cd "$(dirname "$0")/.."

bin=target/release/spectromorph_live
if [ ! -x "$bin" ]; then
    cargo build --release -p spectromorph_live
fi
if [ "${1:-}" = "--list" ]; then
    exec "$bin" --list
fi

preset="${1:-Voice Robot}"
virtual="${VIRTUAL:-BlackHole 2ch}"
if ! "$bin" --list | grep -qiF "$virtual"; then
    echo "No '$virtual' device found. Install BlackHole (https://existential.audio/blackhole/) or set VIRTUAL." >&2
    exit 1
fi

args=(--output "$virtual" --sound "$preset" --mix 1 --latency-ms "${BUFFER_MS:-30}")
[ -n "${MIC:-}" ] && args+=(--input "$MIC")
[ -n "${MONITOR:-}" ] && args+=(--monitor "$MONITOR")
exec "$bin" "${args[@]}"
