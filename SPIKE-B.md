# Spike B scorecard: on-device Parakeet transcription in the desktop companion

RFC: [hivecommons/hive#21408](https://github.com/hivecommons/hive/issues/21408). Spike:
[hivecommons/hive#21410](https://github.com/hivecommons/hive/issues/21410). Companion PR:
hivecommons/quorum-companion#103. Quorum route PR: hivecommons/quorum#176.

The question: can the companion transcribe on the laptop with Parakeet and send text, so it
works on hives without a shared Whisper service and is more accurate than the realtime tier's
faster-whisper `base.en`, at an acceptable laptop cost?

## What was built

- **quorum-companion** (`feat/spike-b-parakeet`, PR #103): a default-off setting,
  "Transcribe on this computer and send text, not audio" (`transcribe_locally`). With it on, a
  capture session runs the spike A speech filter as always, then a **Silero segmenter** per
  channel (the same embedded model as the filter) that cuts utterances exactly the way quorum's
  energy segmenter does (`QUORUM_COMPANION_SILENCE_MS`=500, `MIN_SPEECH_MS`=300,
  `MAX_SEGMENT_S`=20), then **Parakeet TDT 0.6B v3 int8 ONNX** on each utterance, and POSTs the
  text with the utterance's times. No audio leaves the laptop in that mode. The model is
  downloaded on first use into the app data directory, validated by exact artifact sizes, never
  bundled; ONNX Runtime is the library the bundle already ships for smart-turn. The inference
  core and the download are adapted from Meetily at `2166bc6` (MIT, headers kept); the model is
  CC-BY-4.0, attributed in the About box and NOTICE.
- **quorum** (`feat/companion-text-segments`, PR #176): `POST /companion/segments` behind
  `QUORUM_COMPANION_TEXT_SEGMENTS` (default false). With the flag on, a companion meeting can
  join without `QUORUM_TRANSCRIBE_URL`. With it off, the route answers 404 and everything is as
  before.

The hive-side relay (`/api/companion/meetings/{id}/segments`, mirroring the audio relay) is the
one follow-up in the hive repo once the direction is accepted; the companion already posts the
hive-shaped path.

## The proposed route (quorum.contract/v1.x addition)

```
POST /companion/segments?meeting_id=&channel=call|mic&seq=N
Authorization: Bearer <token>
Content-Type: application/json

{"start_ms": 1200, "end_ms": 3400, "speech_end_ms": 3100, "text": "hello Betty"}
```

- Times are whole milliseconds on the channel's audio clock, the same clock `/companion/audio`
  chunks advance; `speech_end_ms` (optional) is where the last speech ended, for timing.
- Per channel, segments are accepted in order from `seq=0`, a counter **independent** of the
  audio route's: a gap answers `409 {error, expected_seq}`, a resend `200 {seq, duplicate:true}`.
- Each accepted segment becomes an ordinary final `segment` event with the audio route's
  speaker attribution (`host` for `mic`, `Call` for `call`) and unchanged consent gating (the
  meeting start).
- Validations: 1..2000 characters of `text`, `end_ms >= start_ms`, body under
  `QUORUM_COMPANION_MAX_CHUNK_BYTES`; 400/404/405/409 mirror the audio route.
- Fits `quorum.contract/v1` as an addition: nothing existing changes shape, and with the flag
  off the route does not exist (RFC Q3 answered: additive, flag-gated).

## Method

Machine: Apple M2 Pro (aarch64, 10-core), macOS, release build, ONNX Runtime 1.24.4 CPU EP.
Model: `parakeet-tdt-0.6b-v3-int8` from
`istupakov/parakeet-tdt-0.6b-v3-onnx` at revision `8f23f0c`, four artifacts pinned by exact
byte sizes. Test audio: eight `say`-synthesized lines (17.3 s), the same lines as the smoke
reference. Harness: `scripts/spike-b/` (this repo), ignored tests in
`src-tauri/src/parakeet/scorecard.rs`. Reproduce with `scripts/spike-b/measure.sh` and
`scripts/spike-b/score.sh --smoke`.

## Results

### Model download and first load (measured, Apple silicon)

| | |
|---|---|
| Download size | 670,619,706 bytes (639.5 MiB) in 4 artifacts |
| Download time (first use) | 98.3 s (~6.6 MB/s on a residential gigabit link) |
| Cold first load (3 ONNX sessions) | 0.88 s |
| Warm load (second process) | 0.62 s |
| Added binary size | 0: ONNX Runtime is the library the bundle already ships for smart-turn; the model is never bundled |
| Disk after first use | ~671 MB in the app data directory |

### Transcription speed (measured)

- 0.82 s to transcribe 17.3 s of speech: real-time factor **0.05** (about 20x faster than
  realtime) on one utterance.
- Per-utterance latency on the eight ~2 s smoke lines: see the smoke table below.

### Laptop cost over 30 minutes (measured, on AC)

The soak loop transcribes the test audio (with pauses) continuously for 1800 s. Sampled from
`ps` every 10 s:

- CPU: median **419 % of one core** (about 4.2 cores; the ONNX Runtime's CPU EP runs the
  encoder on several threads), p95 **640 %**, over 143 samples.
- Memory: median RSS **861 MiB**, max **902 MiB** (the int8 encoder plus working buffers;
  this is also the steady-state app footprint with the model loaded).
- Throughput: 1371 utterances (about 8 hours of speech) in 1801 s, real-time factor 0.06.
- Duty cycle (fraction of wall time spent inside `transcribe`): **1.00** - this soak is the
  worst case, back-to-back transcription with no listening pauses.
- Continuous meeting speech is roughly 25% of wall time (an utterance, a pause, ...), so the
  expected steady-state CPU is about a quarter of the soak's.
- Battery: **not measured**; this run was on AC power (the harness recorded `pmset -g batt`
  around it: 100%, AC). An on-battery run fills this row; until then the CPU duty cycle above
  is the proxy. At a meeting-realistic ~25% speech duty the sustained cost is roughly a
  quarter of the soak's.

### Smoke test on synthetic speech (measured; NOT the scorecard's accuracy number)

The eight `say` lines through the whole pipeline, one utterance each (harness plumbing check
only; `say` speech is cleaner than any meeting):

- WER: **0.049** (3 errors over 61 reference words)
- Hotword recall: "Betty" 4/4, "betty leave" 1/1, "hive queue" 1/1, "quorum" 1/1, "hive" 2/2,
  "pull request" 1/1, "RFC" 1/1, "issue" 1/1; **"homebrew-hive" 0/1** (heard as the two words
  "Homebrew Hive", which the scorer's hyphen tokenization counts as a miss) and
  **"vllm-d" 0/1** (heard as "VLLSED").
- Per-utterance `stt_ms` on the ~2 s lines: **median 470 ms, p95 750 ms**.

Notable: "vllm-d" was heard as "VLLSED" with no hotword bias; "Betty", "betty leave",
"hive queue" and "quorum" were all correct. This is a hint, not a measurement: the real
accuracy row needs the fixture.

### Fixture-pending rows

These rows are structured and waiting for the shared consented fixture
([hivecommons/hive#21472](https://github.com/hivecommons/hive/issues/21472)), which
`scripts/spike-b/score.sh <fixture-dir>` scores without further work (it consumes the
`phrase-NN.raw` + `transcript.jsonl` that quorum's `tools/smart-turn/fixture/prepare.sh`
produces):

| Row | Status |
|---|---|
| Word error rate vs the corrected transcript (local Parakeet) | **fixture-pending** |
| Hotword recall ("Betty", "betty leave", "hive queue", repo names) | **fixture-pending** |
| The same fixture through server `base.en` and server Parakeet (the second, server-side measurement) | **fixture-pending** (also needs the transcription deployment) |
| Segmentation: utterances split mid-sentence / merged | **fixture-pending** |
| End of speech to final segment, and `speech_start_ms` for addressed lines | **fixture-pending** (needs a live run; the local components are measured: the 500 ms endpoint window + a median 470 ms inference on a ~2 s utterance + one POST, so roughly 1 s on the laptop before the hive sees the segment) |
| Battery over 30 minutes | **pending an on-battery run** (the harness supports it; this machine was on AC) |

## Licensing

- Meetily code (MIT, commit `2166bc6`): copyright headers kept in
  `src-tauri/src/parakeet/model.rs` and `engine.rs`; NOTICE entry added.
- Parakeet TDT 0.6B v3 weights (CC-BY-4.0, (c) NVIDIA): attribution in the app's About box
  (Settings) and NOTICE; downloaded, not bundled.
- ONNX Runtime (MIT) and `ort` (MIT OR Apache-2.0): already shipped and attributed for
  smart-turn.
- FOSSA: to be confirmed on the PRs before any merge (the two new licenses, MIT and CC-BY-4.0,
  are both already in the project's license set from spike A and the docs site).

## Verdict so far

The laptop cost is far inside the budget: RTF 0.05 means a 30-minute meeting costs about 90
seconds of CPU, the model is a one-time 671 MB download, and first load is under a second.
The open question is accuracy on real meeting audio (fixture-pending) and battery on an
unplugged laptop. The route is additive and both sides default off, so nothing above depends on
a decision.
