#!/bin/sh
# StarScreen voice helper for Linux. Reads lines on stdin, the same ones voice.ps1 reads on Windows:
#   SAY <text>         speak it (speech-dispatcher's spd-say, else espeak-ng or espeak)
#   VOICE <name>       use that voice
#   VOLUME <0-100>     how loud
#   PHRASES <...>      voice commands: not available on Linux yet, so it answers NOREC
# Writes READY when it starts.
if command -v spd-say >/dev/null 2>&1; then TTS=spd-say
elif command -v espeak-ng >/dev/null 2>&1; then TTS=espeak-ng
elif command -v espeak >/dev/null 2>&1; then TTS=espeak
else TTS=""
fi
VOICE=""
VOL=100
echo READY
speak() {
  case "$TTS" in
    spd-say) I=$((VOL * 2 - 100)); if [ -n "$VOICE" ]; then spd-say -w -i "$I" -y "$VOICE" -- "$1"; else spd-say -w -i "$I" -- "$1"; fi ;;
    espeak-ng|espeak) A=$((VOL * 2)); if [ -n "$VOICE" ]; then "$TTS" -a "$A" -v "$VOICE" -- "$1"; else "$TTS" -a "$A" -- "$1"; fi ;;
  esac >/dev/null 2>&1
}
while IFS= read -r line; do
  case "$line" in
    "SAY "*) speak "${line#SAY }" ;;
    "VOICE "*) VOICE="${line#VOICE }" ;;
    "VOLUME "*) VOL="${line#VOLUME }" ;;
    "PHRASES "*)
      if [ -z "$TTS" ]; then
        echo "NOREC voice commands need Windows; for spoken warnings install speech-dispatcher or espeak-ng"
      else
        echo "NOREC on Linux voice commands use Vosk (Options › Voice › Speech engine); spoken warnings still work"
      fi ;;
  esac
done
