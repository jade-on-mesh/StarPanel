#!/bin/sh
# Renders the panels' sound packs to bridge/assets/sounds/*.wav for the app's previews.
# Run again after changing firmware/lib/vmfd_core/src/vmfd_audio.c.
set -e
cd "$(dirname "$0")/.."
out=bridge/assets/sounds
mkdir -p "$out"
cc -O2 -Ifirmware/lib/vmfd_core/src -o /tmp/render_sounds tools/render_sounds.c -lm
/tmp/render_sounds "$out"
echo "wrote $(ls "$out"/*.wav | wc -l) sounds to $out"
