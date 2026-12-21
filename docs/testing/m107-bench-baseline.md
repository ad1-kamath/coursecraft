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
