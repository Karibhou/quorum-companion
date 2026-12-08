#!/usr/bin/env bash
# Makes local test audio for the spike B measurements (scripts/spike-b/measure.sh): macOS `say`
# synthesizes the lines, afconvert resamples to mono 16 kHz s16le raw PCM. The same lines go to
# a reference text file, so wer.py can score the pipeline end to end on this machine. This is a
# smoke test of the harness, not the scorecard's accuracy number: that waits for the shared
# consented fixture (hivecommons/hive#21472), which this script's output must never replace.
# Usage: make-test-audio.sh <out-dir>
set -euo pipefail

OUT="${1:?usage: make-test-audio.sh <out-dir>}"
mkdir -p "$OUT"

# Hotword-rich lines, the vocabulary the RFC's scorecard cares about.
LINES=(
  "Betty, what is on the schedule today?"
  "Can you check the hive queue for me please?"
  "Betty leave, we are done for now."
  "I opened a pull request on the quorum repository."
  "The homebrew-hive tap needs an update."
  "Let's ask Betty to summarize the RFC."
  "The vllm-d deployment on the cluster is slow."
  "Betty, please draft an issue for the docs."
)

: > "$OUT/reference.txt"
rm -f "$OUT/test.raw" "$OUT/phrase-"*.raw
n=0
for line in "${LINES[@]}"; do
  n=$((n + 1))
  aiff="$OUT/line.$n.aiff"
  say -o "$aiff" "$line"
  afconvert -f WAVE -d LEI16@16000 -c 1 "$aiff" "$OUT/line.wav"
  # afconvert pads its WAV with a fill chunk, so parse it properly instead of guessing the
  # header size: the wave module reads the frames, which are already mono 16 kHz s16le. One
  # phrase file per line, the same unit the shared fixture's phrases come in.
  python3 -c "import sys, wave; sys.stdout.buffer.write(wave.open(sys.argv[1]).readframes(1 << 30))" \
    "$OUT/line.wav" > "$OUT/phrase-$(printf '%02d' "$n").raw"
  cat "$OUT/phrase-$(printf '%02d' "$n").raw" >> "$OUT/test.raw"
  rm -f "$aiff" "$OUT/line.wav"
  printf '%s\n' "$line" >> "$OUT/reference.txt"
done
echo "test audio: $OUT/test.raw ($(wc -c < "$OUT/test.raw" | tr -d ' ') bytes), $n phrases, with $OUT/reference.txt"
