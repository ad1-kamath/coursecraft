# M107 speech benchmark baseline (step s1)

Measured 2026-12-21 on an Apple M5 Mac (24 GiB RAM, macOS 27.4) with the
release build of `coursecraft-cli` at this step's commit. These numbers are
the yardstick for every later M107 step: run the same commands after your
change (median of 3 runs after one warm-up, the defaults) and compare.

## How it was measured

Models were run one per invocation so peak memory is one model's process
peak, for example:

```sh
cargo build --release -p coursecraft-cli
<target>/release/coursecraft-cli bench-speech --model whisper-small-en --device cpu \
  --json target/m107-bench/whisper-small-en-cpu.json
```

- `--models-dir` defaulted to `~/Models/coursecraft`; `--samples` defaulted
  to its `samples/` folder (samples A, B and C, each `spliced.wav` 8.09 s,
  36.36 s and 21.48 s of audio, with `ground_truth.json`).
- Reported run time is the median of 3 runs after one warm-up run. The
  real-time factor is run time divided by audio length. Load time is the
  model load only; audio decoding happens once per sample outside the runs.
- Peak memory is the process peak while the model was loaded and running:
  resident set sampled every 50 ms, plus the macOS physical footprint read
  once at the end (models are still loaded at that point). Numbers are
  process-wide, so they include the CLI itself. New reports sample physical
  footprint throughout loading and inference. Their sampled peaks are not
  directly comparable with these historical snapshots.
- Transcription models are measured on their own: Whisper without the
  word-timing helper (the helper is the `aligner` rows), so Whisper onset
  errors below are its rough built-in times, not the sharpened product
  times. The aligner aligns the ground-truth words, so it has onset errors
  but no word error rate.
- Word error rate compares lower-cased words with punctuation removed
  ("U.K." equals "UK"; apostrophes are kept). Sample B spells out numbers
  ("twelve", "three", …) that models often write as digits, which accounts
  for most of its remaining word error on every model.
- Kokoro speaks the three sample texts joined (846,360 samples, 35.27 s)
  with voice `af_heart` at speed 1.0 in deterministic mode. Its CPU output
  is saved as the reference WAV **target/m107-bench/kokoro-cpu-reference.wav**
  (not committed; SHA-256
  `3f4b961eff915e8c6a5746a2932ae4a98b551967418e7bbff3d901fd39878e42`).
  Comparing a fresh CPU run against it gave max abs diff 0.000046 and mean
  abs diff 0.000015, which is just the 16-bit WAV quantisation.
- Full per-run JSON reports were written to `target/m107-bench/*.json`
  alongside the reference WAV at measurement time (not committed).

## CPU baseline

| Model | Load (ms) | Peak RSS (MiB) | End footprint snapshot (MiB) | A: run ms (rtf) | B: run ms (rtf) | C: run ms (rtf) |
|---|---|---|---|---|---|---|
| whisper-tiny-en | 103 | 457 | 426 | 800 (0.099) | 3,362 (0.092) | 1,678 (0.078) |
| whisper-base-en | 133 | 633 | 474 | 1,531 (0.189) | 5,242 (0.144) | 3,333 (0.155) |
| whisper-small-en | 378 | 1,532 | 1,366 | 4,927 (0.609) | 17,030 (0.468) | 9,218 (0.429) |
| parakeet | 832 | 2,941 | 2,657 | 1,300 (0.161) | 5,784 (0.159) | 3,007 (0.140) |
| cohere-nano | 528 | 2,450 | 2,389 | 1,073 (0.133) | 4,626 (0.127) | 2,450 (0.114) |
| cohere-full | 2,750 | 9,027 | 9,122 | 3,990 (0.493) | 17,562 (0.483) | 9,239 (0.430) |
| aligner | 162 | 3,087 | 1,864 | 1,107 (0.137) | 6,071 (0.167) | 3,248 (0.151) |
| kokoro | 137 | 2,474 | 2,030 | — | run 21,412 ms, rtf 0.607, time to first audio 8,647 ms, RMS 0.0508 | — |

### Quality on CPU (word error rate / median onset error ms / p95 onset error ms)

| Model | A | B | C |
|---|---|---|---|
| whisper-tiny-en | 0.300 / 443.5 / 1,149 | 0.170 / 322 / 974 | 0.000 / 172 / 632 |
| whisper-base-en | 0.300 / 174.5 / 723 | 0.128 / 604 / 1,490 | 0.000 / 120 / 540 |
| whisper-small-en | 0.000 / 160.5 / 658 | 0.128 / 426 / 1,162 | 0.000 / 172 / 632 |
| parakeet | 0.200 / 50.5 / 350 | 0.128 / 44 / 191 | 0.000 / 69 / 139 |
| cohere-nano | 0.000 / 12 / 21 | 0.106 / 13 / 26 | 0.000 / 16 / 24 |
| cohere-full | 0.000 / 16.5 / 30 | 0.128 / 17 / 27 | 0.000 / 18 / 25 |
| aligner | — / 34 / 85 | — / 41 / 151 | — / 27 / 105 |

## Metal today

These historical results predate strict device selection. Recheck with
`--device metal` before using them as evidence of Metal performance.

| Model | Metal result |
|---|---|
| whisper-tiny-en | Works: load 945 ms; runs 279 / 1,005 / 498 ms; reported scores match CPU |
| whisper-base-en | Works: load 161 ms; runs 462 / 1,440 / 895 ms; reported scores match CPU |
| whisper-small-en | Works: load 431 ms; runs 1,272 / 4,252 / 2,322 ms; reported scores match CPU |
| parakeet | Fails: "Metal error Invalid matmul arguments" in the encoder |
| cohere-nano | Fails: "Metal error Invalid matmul arguments" in the audio encoder |
| cohere-full | Fails: "Metal error Invalid matmul arguments" in the audio encoder |
| aligner | Fails: "Metal error Invalid matmul arguments" in the helper |
| kokoro | Runs: load 139 ms, run median 12,201 ms (rtf 0.346), time to first audio 4,939 ms — but see the tolerance note below |

## Tolerances later steps must hold

Compare a later run against this baseline, model by model and sample by
sample:

1. **Transcript identity** requires exact equality of each model and sample's
   ordered `normalized_tokens` array, independently of word error rate.
   The original s1 reports omitted tokens. Capture them on the s1 revision
   with the reporting change before claiming identity. Equal error rates
   alone cannot establish it.
2. **Word onsets:** median onset error within **5 ms** of the table above
   (and p95 no worse than the table by more than 5 ms), for every model
   that measures onsets. Median-of-3 timing noise does not apply here:
   transcripts and times are deterministic on CPU.
3. **Kokoro audio (F32 paths, including Metal F32):** max absolute
   difference against `target/m107-bench/kokoro-cpu-reference.wav` at most
   **1e-3**, same sample count. Note the current Metal path does **not**
   meet this today: measured max abs diff 0.171511, mean abs diff 0.002340
   (same length, RMS 0.0509 vs 0.0508). Step s10 must either bring Metal
   within tolerance or keep Kokoro on the CPU; it must not silently ship
   the current Metal output as "the same".
4. **Speed and memory:** a step must not make CPU load time, median run
   time or peak memory worse than this baseline on the same machine
   (small timing noise aside; re-run back to back, median of 3). Metal-only
   gains must be gated on the device and leave the CPU path at least as
   fast as here.

## After milestone 107 (step s12, chunk overlap 2 s)

Measured 2026-12-21 on the same M5 Mac with the release build after step
s12, one model per invocation, median of 3 runs after one warm-up (the
`target/m107-bench/s12-after/*.json` reports). Another large build ran on
this Mac through the "after" runs (load average about 10–15), so run times
below are conservative and are not directly comparable with the quieter
"before" runs; transcripts and onsets are deterministic and are. The s12
change itself is only the chunk overlap (5 s → 2 s): the aligner bench
aligns whole clips directly, so its rows are unchanged by construction and
serve as a sanity check. On low-memory machines (8 GB or less) the editor
now also unloads each speech model as soon as its job ends (step s12); that
does not affect these numbers.

Quality before → after (s12, both devices): word error never got worse.
Whisper Tiny sample B improved from 0.170 to 0.085 (duplicate words at the
chunk boundary largely gone) and Cohere Full sample B from 0.128 to 0.106;
every other model and sample kept its word error rate. Two onset medians
moved outside the 5 ms tolerance above and are recorded here rather than
hidden: Parakeet sample B median onset error rose by 14 ms (42 → 56 ms on
the CPU, 44 → 58 ms on Metal) with identical tokens, word error and p95;
Whisper Tiny sample B median rose by 39 ms (322 → 361 ms) while its word
error halved and its p95 improved (974 → 951 ms). Every other onset median
and p95 stayed the same or improved (notably Whisper Base sample B). Kokoro
on the CPU is sample-identical to its s12-before run (max abs diff
0.000043, the 16-bit WAV rounding) and unchanged by this step; against the
s1 reference WAV it differs because step s11's sentence-level pronunciation
changed the audio (836,160 samples instead of 846,360). Kokoro on Metal
still differs from the CPU output by max abs diff 0.105, exactly as before
this step, so the app keeps Kokoro on the CPU.

### CPU after

| Model | Load (ms) | Peak RSS (MiB) | Peak footprint (MiB) | A: run ms (rtf) | B: run ms (rtf) | C: run ms (rtf) |
|---|---|---|---|---|---|---|
| whisper-tiny-en | 67 | 401 | 394 | 238 (0.029) | 1,097 (0.030) | 537 (0.025) |
| whisper-base-en | 107 | 610 | 604 | 935 (0.116) | 2,127 (0.058) | 1,179 (0.055) |
| whisper-small-en | 272 | 1,143 | 1,137 | 2,476 (0.306) | 5,825 (0.160) | 2,781 (0.129) |
| parakeet | 531 | 1,999 | 1,994 | 800 (0.099) | 3,356 (0.092) | 1,940 (0.090) |
| cohere-nano | 380 | 1,815 | 1,732 | 554 (0.069) | 3,373 (0.093) | 2,104 (0.098) |
| cohere-full | 1,148 | 8,998 | 8,931 | 3,825 (0.473) | 17,343 (0.477) | 10,175 (0.474) |
| aligner | 143 | 3,019 | 3,014 | 1,205 (0.149) | 5,348 (0.147) | 3,283 (0.153) |
| kokoro | 92 | 1,360 | 1,343 | — | run 26,664 ms, rtf 0.765, time to first audio 10,186 ms, RMS 0.0507 | — |

### Quality on CPU after (word error rate / median onset error ms / p95 onset error ms)

| Model | A | B | C |
|---|---|---|---|
| whisper-tiny-en | 0.300 / 444 / 1,149 | 0.085 / 361 / 951 | 0.000 / 172 / 632 |
| whisper-base-en | 0.300 / 174 / 723 | 0.128 / 465 / 1,070 | 0.000 / 120 / 540 |
| whisper-small-en | 0.000 / 160 / 658 | 0.128 / 426 / 1,003 | 0.000 / 172 / 632 |
| parakeet | 0.200 / 54 / 350 | 0.128 / 56 / 185 | 0.000 / 69 / 139 |
| cohere-nano | 0.000 / 12 / 21 | 0.106 / 13 / 26 | 0.000 / 15 / 24 |
| cohere-full | 0.000 / 16 / 30 | 0.106 / 16 / 27 | 0.000 / 18 / 25 |
| aligner | — / 34 / 85 | — / 41 / 142 | — / 27 / 105 |

### Metal after

| Model | Load (ms) | Peak RSS (MiB) | Peak footprint (MiB) | A: run ms (rtf) | B: run ms (rtf) | C: run ms (rtf) |
|---|---|---|---|---|---|---|
| whisper-tiny-en | 92 | 298 | 495 | 90 (0.011) | 308 (0.008) | 208 (0.010) |
| whisper-base-en | 219 | 458 | 841 | 173 (0.021) | 503 (0.014) | 288 (0.013) |
| whisper-small-en | 423 | 1,158 | 2,366 | 669 (0.083) | 1,348 (0.037) | 710 (0.033) |
| parakeet | 862 | 2,448 | 3,734 | 238 (0.029) | 1,269 (0.035) | 671 (0.031) |
| cohere-nano | 276 | 1,161 | 1,575 | 291 (0.036) | 1,583 (0.044) | 941 (0.044) |
| cohere-full | 2,916 | 4,129 | 17,408 | 1,055 (0.130) | 5,164 (0.142) | 2,557 (0.119) |
| aligner | 211 | 430 | 1,874 | 184 (0.023) | 1,126 (0.031) | 642 (0.030) |
| kokoro | 169 | 795 | 2,408 | — | run 6,297 ms, rtf 0.181, time to first audio 2,511 ms, RMS 0.0507 | — |

### Quality on Metal after (word error rate / median onset error ms / p95 onset error ms)

| Model | A | B | C |
|---|---|---|---|
| whisper-tiny-en | 0.300 / 444 / 1,149 | 0.085 / 361 / 951 | 0.000 / 172 / 632 |
| whisper-base-en | 0.300 / 174 / 723 | 0.128 / 465 / 1,070 | 0.000 / 120 / 540 |
| whisper-small-en | 0.000 / 160 / 658 | 0.128 / 426 / 1,003 | 0.000 / 172 / 632 |
| parakeet | 0.200 / 50 / 350 | 0.128 / 58 / 191 | 0.000 / 69 / 139 |
| cohere-nano | 0.000 / 12 / 21 | 0.106 / 13 / 26 | 0.000 / 16 / 24 |
| cohere-full | 0.000 / 16 / 30 | 0.106 / 16 / 27 | 0.000 / 18 / 25 |
| aligner | — / 34 / 85 | — / 41 / 151 | — / 29 / 105 |

## Step b2: chunk overlap measured per model (finding M1)

Measured 2026-12-21 on the same M5 Mac with the release build, one model
per invocation, `--repeats 1`, samples A–C, at overlaps of 2, 3 and 5 s
(the new `bench-speech --overlap-secs <n>` flag; 0 means the registry
value). Samples A (8.09 s) and C (21.48 s) fit in one 30 s chunk, so
their numbers do not depend on the overlap and are unchanged; only
sample B (36.36 s, two chunks) moves. The table gives sample B's median
and p95 onset error (ms) and word error rate, CPU, with the s1 baseline
in the first row of each group. The registry now carries the smallest
overlap whose median is no more than 5 ms worse than baseline and whose
p95 is no more than 5 ms worse.

| Model | s1 baseline (5 s then) | 2 s | 3 s | 5 s (now) |
|---|---|---|---|---|
| whisper-tiny-en | 322 / 974, WER 0.170 | 361 / 951, 0.085 | 361 / 1412, 0.085 | 361 / 974, 0.085 |
| whisper-base-en | 604 / 1490, 0.128 | 465 / 1070, 0.128 | 409 / 1027, 0.106 | 604 / 1490, 0.128 |
| whisper-small-en | 426 / 1162, 0.128 | 426 / 1003, 0.106 | 366 / 968, 0.106 | 426 / 1162, 0.128 |
| parakeet | 44 / 191, 0.128 | 56 / 185, 0.128 | **42 / 185, 0.128** | 42 / 185, 0.128 |
| cohere-nano | 13 / 26, 0.106 | 13 / 26, 0.085 | 13 / 26, 0.085 | 13 / 26, 0.085 |
| cohere-full | 17 / 27, 0.128 | 16 / 27, 0.106 | 16 / 27, 0.106 | 17 / 27, 0.106 |

Registry values chosen: **Parakeet 3 s** (2 s breaches the tolerance:
56 ms CPU and 58 ms on Metal against the 44 ms baseline; 3 s holds it
on both, 42 ms CPU and 44 ms Metal), and **2 s for every other model**,
the smallest measured overlap, which holds the tolerance for them
(medians the same as or better than baseline, p95 within tolerance).

**Whisper Tiny sample B holds at no measured overlap.** Its median is
361 ms at 2, 3 and 5 s alike — 39 ms past the 322 ms baseline — while
its word error rate halved (0.170 to 0.085) and, at 2 s, its p95
improved (951 vs 974 ms). Returning to a 5 s overlap does not restore
the baseline median, so the shift is not the overlap's doing; it
arrived with the duplicate-word removal at chunk joins (step b1) and
is recorded here rather than hidden, as in the s12 note above. Tiny
keeps 2 s: same median at every overlap, best p95 and least repeated
work there. (At 3 s Tiny's sample B p95 also breaches, 1412 ms.)

## Reproducing

```sh
cargo build --release -p coursecraft-cli
BIN=<target>/release/coursecraft-cli
mkdir -p target/m107-bench
$BIN bench-speech --model kokoro --device cpu \
  --wav-out target/m107-bench/kokoro-cpu-reference.wav
for m in whisper-tiny-en whisper-base-en whisper-small-en parakeet \
         cohere-nano cohere-full aligner; do
  $BIN bench-speech --model $m --device cpu
done
$BIN bench-speech --model kokoro --device cpu --repeats 1 \
  --reference target/m107-bench/kokoro-cpu-reference.wav
```
