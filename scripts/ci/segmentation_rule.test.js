// The gate for quorum's segmentation rule (#570): how quorum's companion segmenter
// (src/companion/segmenter.ts in hivecommons/quorum) cuts utterances is mirrored by hand in the
// four files below, and a change to one copy alone compiles and passes that copy's own tests. This
// check reads the constants out of all four and fails when they disagree — see docs/design.md,
// "Shared helper logic decision". It compares the copies with each other, not with quorum, which
// this repository's CI does not check out. Not a docs claim: it rides
// `node --test scripts/ci/docs_claims.test.js`, which requires it, so it needs no workflow step.
// It needs only Node, no build.
"use strict";

const { test } = require("node:test");
const assert = require("node:assert");

const { read, designSection } = require("./docs_claims.test.js");

// Each copy's name for each value of the rule. A file that leaves a value out does not use it:
// segment.rs decides speech with Silero, not a frame RMS, and only the smart-turn gate and its
// scorecard have the early pause.
const COPIES = {
  "src-tauri/src/turn.rs": {
    "speech threshold": "SPEECH_RMS",
    "silence ms": "SILENCE_MS",
    "min-speech ms": "MIN_SPEECH_MS",
    "max-segment ms": "MAX_SEGMENT_MS",
    "early ms": "EARLY_MS",
  },
  "src-tauri/src/parakeet/segment.rs": {
    "silence ms": "DEFAULT_SILENCE_MS",
    "min-speech ms": "DEFAULT_MIN_SPEECH_MS",
    "max-segment ms": "DEFAULT_MAX_SEGMENT_MS",
  },
  "scripts/spike-a/src/main.rs": {
    "speech threshold": "SEG_THRESHOLD",
    "silence ms": "SEG_SILENCE_MS",
    "min-speech ms": "SEG_MIN_SPEECH_MS",
    "max-segment ms": "SEG_MAX_MS",
  },
  "scripts/synthetic-fixture/score-turn.py": {
    "speech threshold": "SPEECH_RMS",
    "silence ms": "SILENCE_MS",
    "min-speech ms": "MIN_SPEECH_MS",
    "max-segment ms": "MAX_SEGMENT_MS",
    "early ms": "EARLY_MS",
  },
};

// The number a top-level constant is declared as, in Rust (`const NAME: type = 20_000;`) or Python
// (`NAME = 20_000`). Anything but exactly one plain-number declaration fails, so a renamed, moved
// or computed constant is reported instead of silently leaving the comparison.
function constant(source, name, file) {
  const declaration = file.endsWith(".py")
    ? `^${name}[ \\t]*=[ \\t]*([\\d_.]+)[ \\t]*(?:#.*)?$`
    : `^(?:pub(?:\\([^)]*\\))?[ \\t]+)?const ${name}:[ \\t]*\\w+[ \\t]*=[ \\t]*([\\d_.]+);`;
  const found = [...source.matchAll(new RegExp(declaration, "gm"))];
  assert.equal(
    found.length,
    1,
    `${file} declares ${name} as a plain number ${found.length} times, expected once — if the ` +
      "constant moved or was renamed, update COPIES in scripts/ci/segmentation_rule.test.js"
  );
  return Number(found[0][1].replaceAll("_", ""));
}

test("constant reads Rust and Python declarations, not comments, other names or expressions", () => {
  const rust = [
    "// const SILENCE_MS: usize = 1;",
    "pub const DEFAULT_SILENCE_MS: u32 = 2;",
    "const SILENCE_MS: usize = 20_000;",
    "pub(crate) const SPEECH_RMS: f64 = 500.0;",
    "const EARLY_MS: usize = 5 * FRAME_MS;",
  ].join("\n");
  assert.equal(constant(rust, "SILENCE_MS", "a.rs"), 20000);
  assert.equal(constant(rust, "DEFAULT_SILENCE_MS", "a.rs"), 2);
  assert.equal(constant(rust, "SPEECH_RMS", "a.rs"), 500);
  assert.throws(() => constant(rust, "EARLY_MS", "a.rs"), /EARLY_MS as a plain number 0 times/);
  assert.throws(() => constant(rust, "MISSING", "a.rs"), /MISSING as a plain number 0 times/);

  const python = "# EARLY_MS = 1\nEARLY_MS = 1_00  # quorum's default\nif EARLY_MS == 3:\n";
  assert.equal(constant(python, "EARLY_MS", "a.py"), 100);
  assert.throws(() => constant(python + "EARLY_MS = 4\n", "EARLY_MS", "a.py"), /2 times/);
});

test("every copy of quorum's segmentation rule declares the same values", () => {
  const byValue = new Map();
  for (const [file, names] of Object.entries(COPIES)) {
    const source = read(file);
    for (const [value, name] of Object.entries(names)) {
      if (!byValue.has(value)) byValue.set(value, []);
      byValue.get(value).push({ file, name, is: constant(source, name, file) });
    }
  }
  const disagreements = [...byValue]
    .filter(([, copies]) => new Set(copies.map((copy) => copy.is)).size > 1)
    .map(([value, copies]) => `${value}: ${copies.map((c) => `${c.file} ${c.name} = ${c.is}`).join(", ")}`);
  assert.deepEqual(
    disagreements,
    [],
    "the copies of quorum's segmentation rule disagree — change every copy in the same pull " +
      `request (docs/design.md, "Shared helper logic decision"):\n${disagreements.join("\n")}`
  );
});

test("design.md's shared helper logic decision names every copy of the segmentation rule", () => {
  const decision = designSection("Shared helper logic decision");
  for (const file of Object.keys(COPIES)) {
    assert.ok(
      decision.includes(`\`${file}\``),
      `docs/design.md "Shared helper logic decision" does not name \`${file}\`, a copy of the ` +
        "segmentation rule scripts/ci/segmentation_rule.test.js checks"
    );
  }
});
