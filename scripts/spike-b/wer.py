#!/usr/bin/env python3
"""Word error rate and hotword recall for spike B (hivecommons/hive#21410).

Scores the hypotheses the scorecard harness emits (hypotheses.jsonl: one JSON object per
utterance with `text`, `reference` and `stt_ms`) against their references. With
--smoke it instead scores a plain reference text file (one line per utterance) against a
single hypothesis block, for the local `say` smoke test only; the scorecard's accuracy
numbers come from the shared consented fixture (hivecommons/hive#21472), never from
synthetic speech.

Usage:
  wer.py hypotheses.jsonl
  wer.py --smoke reference.txt hypothesis.txt
"""

import json
import re
import sys

# The words the RFC's scorecard cares about: wake words, the leave phrase, the project's
# vocabulary. Recall is per term: how many reference occurrences appear in the hypothesis.
HOTWORDS = [
    "betty",
    "betty leave",
    "hive queue",
    "quorum",
    "hive",
    "pull request",
    "homebrew-hive",
    "vllm-d",
    "rfc",
    "issue",
]


def words(text: str) -> list[str]:
    return re.findall(r"[a-z0-9]+(?:[-'][a-z0-9]+)*", text.lower())


def wer(ref: str, hyp: str) -> tuple[int, int]:
    """Levenshtein distance over words; returns (errors, reference words)."""
    r, h = words(ref), words(hyp)
    d = [[0] * (len(h) + 1) for _ in range(len(r) + 1)]
    for i in range(len(r) + 1):
        d[i][0] = i
    for j in range(len(h) + 1):
        d[0][j] = j
    for i in range(1, len(r) + 1):
        for j in range(1, len(h) + 1):
            d[i][j] = min(
                d[i - 1][j] + 1,
                d[i][j - 1] + 1,
                d[i - 1][j - 1] + (r[i - 1] != h[j - 1]),
            )
    return d[len(r)][len(h)], len(r)


def hotword_recall(ref: str, hyp: str) -> dict[str, tuple[int, int]]:
    """Per hotword: (occurrences in the reference, of which present in the hypothesis)."""
    r, h = ref.lower(), hyp.lower()
    out = {}
    for term in HOTWORDS:
        n = r.count(term)
        kept = h.count(term) if n else 0
        out[term] = (n, min(kept, n) if n else 0)
    return out


def score(pairs: list[tuple[str, str]], stt_ms: list[int]) -> None:
    errors = total = 0
    recall = {t: [0, 0] for t in HOTWORDS}
    for ref, hyp in pairs:
        e, t = wer(ref, hyp)
        errors += e
        total += t
        for term, (n, kept) in hotword_recall(ref, hyp).items():
            recall[term][0] += n
            recall[term][1] += kept
    print(f"utterances {len(pairs)}")
    print(f"wer {errors / total:.3f} ({errors} errors over {total} reference words)")
    for term, (n, kept) in recall.items():
        if n:
            print(f"hotword {term!r} recall {kept}/{n} = {kept / n:.2f}")
    if stt_ms:
        stt_ms.sort()
        n = len(stt_ms)
        print(
            f"stt_ms median {stt_ms[n // 2]} p95 {stt_ms[int(n * 0.95)]} max {stt_ms[-1]}"
        )


def main() -> None:
    if len(sys.argv) == 4 and sys.argv[1] == "--smoke":
        refs = open(sys.argv[2]).read().splitlines()
        hyps = [l for l in open(sys.argv[3]).read().splitlines() if l.strip()]
        print("SMOKE (synthetic speech; not the fixture number)")
        score(list(zip(refs, hyps))[: len(hyps)], [])
        return
    pairs = []
    stt = []
    with open(sys.argv[1]) as f:
        for line in f:
            if not line.strip():
                continue
            row = json.loads(line)
            pairs.append((row["reference"], row["text"]))
            stt.append(row.get("stt_ms", 0))
    score(pairs, stt)


if __name__ == "__main__":
    main()
