#!/usr/bin/env bash
# Scores the shared consented fixture through the local Parakeet pipeline (spike B,
# hivecommons/hive#21410). FIXTURE-PENDING: the fixture is the one quorum's
# tools/smart-turn/fixture/prepare.sh produces from the operator's recording
# (hivecommons/hive#21472): phrase-NN.raw (mono 16 kHz s16le, one per utterance) plus
# transcript.jsonl. Until that recording exists this script has nothing to score; the smoke
# path below proves the plumbing on local `say` audio instead (never a scorecard number).
# Usage: score.sh <fixture-dir> [MODEL_DIR]   (or: score.sh --smoke [MODEL_DIR])
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$ROOT/build/spike-b"
MODEL_DIR="${2:-$OUT/model}"
export QUORUM_SPIKE_B_MODEL_DIR="$MODEL_DIR"
mkdir -p "$OUT"

run_harness() { # $1 = fixture dir, $2 = hypotheses file
  ( cd "$ROOT/src-tauri" && \
    QUORUM_SPIKE_B_FIXTURE="$1" QUORUM_SPIKE_B_HYPOTHESES="$2" \
    cargo test --release spike_b_fixture -- --ignored --nocapture ) 2>&1 | grep SCORECARD
}

if [ "${1:-}" = "--smoke" ]; then
  if [ ! -f "$OUT/test.raw" ]; then
    "$ROOT/scripts/spike-b/make-test-audio.sh" "$OUT"
  fi
  mkdir -p "$OUT/smoke"
  rm -f "$OUT/smoke/phrase-"*.raw
  cp "$OUT"/phrase-*.raw "$OUT/smoke/"
  n=0
  : > "$OUT/smoke/transcript.jsonl"
  while IFS= read -r line; do
    n=$((n + 1))
    printf '{"utterance":"u%03d","case_file":"smoke.wav","speaker":"A","text":"%s","start":0,"end":0,"addressed":false}\n' \
      "$n" "$line" >> "$OUT/smoke/transcript.jsonl"
  done < "$OUT/reference.txt"
  run_harness "$OUT/smoke" "$OUT/smoke-hypotheses.jsonl"
  echo "SMOKE (synthetic speech; not the fixture number)"
  python3 "$ROOT/scripts/spike-b/wer.py" "$OUT/smoke-hypotheses.jsonl"
  exit 0
fi

FIXTURE="${1:?usage: score.sh <fixture-dir> [MODEL_DIR] (or --smoke)}"
run_harness "$FIXTURE" "$OUT/hypotheses.jsonl"
python3 "$ROOT/scripts/spike-b/wer.py" "$OUT/hypotheses.jsonl"
