# M107 plan: faster speech models on every platform

Source: Neon's research run of 2026-12-21 (`target/neon-perf/report.md`, patches in
`target/neon-perf/patches/`, not committed). Measured on an M5 Mac while another build ran, median of
3 runs, transcripts and word timings unchanged unless noted.

Follows the milestone rule: **Part A** builds the steps and ends with a break-it hunt; **Part B** fixes
everything the hunt finds; one release after Part B.

## What is Mac-only and what helps Windows and Linux

| Change | Mac | Windows / Linux | Measured gain |
|---|---|---|---|
| Faster mel (FFT twiddles, sparse filters) | yes | yes | 10× mel, 1.6–1.8× whole Whisper run |
| Faster resampling (vectorised inner loop) | yes | yes | 1.7× |
| Whisper self-attention cache, last-token projection | yes | yes | 2.4× CPU F32 |
| Whisper 8-bit weights (Q8_0) on CPU | yes | yes | 2.8–4.8× CPU, same words on base.en/small.en |
| Streamed loading, quantise while loading | yes | yes | load 1.1–2.2×; CPU memory −65% (proposal, measured in part) |
| Cohere: folded batch norm, cached RoPE, batched attention | yes | yes | ~25% CPU |
| Kokoro: no 217 MB im2col buffers | yes | yes | −35% CPU memory (speed about the same) |
| Chunk overlap 5 s → 2 s | yes | yes | 2–11%, fewer duplicate words |
| Metal GPU (all models), F16/BF16 | yes | no | 4–16× |

candle 0.11 has only two GPU backends: Metal (Apple) and CUDA (NVIDIA). The owner chose CPU gains only
for Windows and Linux for now. Nothing above was measured on
x86_64 Windows or Linux yet: step s11 measures it on GitHub's Linux and Windows runners.

## Part A

| Step | What | Platforms |
|---|---|---|
| s1 | `coursecraft-cli bench-speech` (load time, run time, real-time factor, peak memory, word error and onset error on samples A–C, Kokoro time to first audio and difference from a reference) and the measured baseline with tolerances (`docs/testing/m107-bench-baseline.md`) | all |
| s2 | Audio front end: mel FFT and sparse filters (patch 01), resampling inner loop (patch 08), bit-exact | all |
| s3 | Model loading: reused read buffer, direct-to-device load with dtype (patch 02); optional Q8_0 while streaming, dropping the F32 copy | all |
| s4 | One device policy: Metal contiguity fixes for Parakeet, Cohere and the aligner; Metal on Macs when it works, CPU fallback, a setting to force CPU; app, CLI and Kokoro | Mac GPU, all fallback |
| s5 | Whisper: incremental self-attention cache, last-token projection (patch 03), F16 on Metal | all; F16 Mac |
| s6 | CPU precision policy: Q8_0 for Whisper base.en/small.en (tiny.en stays F32), and for Parakeet, Cohere nano and the aligner only where quality holds; per model in the registry | all |
| s7 | Cohere fast path (patch 04): device-independent parts everywhere, vectorised convs and BF16 on Metal | all; Metal Mac |
| s8 | Parakeet fast path (patch 05): folded batch norm, no per-frame syncs, cached joint projection; vectorised convs and F16 on Metal | all; Metal Mac |
| s9 | Word aligner (patch 06): BF16 on Metal (never F16), F32 log-softmax, 20 s window on machines with 8 GB or less | all; BF16 Mac |
| s10 | Kokoro vocoder (patch 07): GEMM transposed conv, no im2col, fused AdaIN, index-select BiLSTM; Metal F32; checked with the real weights | all; Metal Mac |
| s11 | Kokoro: first chunk plays while the rest is made; sentence-level G2P with word offsets | all |
| s12 | Chunk overlap 2 s; unload right after a job on machines with 8 GB or less, with a memory test; manual `speech-bench` workflow on macOS, Ubuntu and Windows; "after" bench table | all |
| s13 | Break-it hunt on everything above | |

Reviews by Astra after s4, s8 and s12, with a full gate after each.

Every step keeps transcripts, word timings and speech output within the limits Neon measured; a step
that changes them fails. Kokoro F16 and aligner F16 are rejected (Neon measured underflow and 5–10×
worse word timings). No `unsafe`, so no memory-mapped weights (`from_mmaped_safetensors` is unsafe).

## Part B

Fix every bug from the s13 hunt (`docs/bug-hunt/2026-12-21-break-it-m107.md`: 4 high, 8 medium,
8 low). Each hunt test is in the tree with `#[ignore = "M107 Part B bN: …"]`; the step that fixes it
removes the mark. Findings proven only by command or by reading get a new test in the step that fixes
them. B9 (Kokoro's changed sound) waits for the owner's listening check.

| Step | Findings | What |
|---|---|---|
| b1 | H1, H2, H3, L1 | Chunk merging: compare words without punctuation or case, drop a repeated word whose spans touch or overlap within a small gap, keep transcript order when sharpening falls back, no words from a near-empty clip |
| b2 | H4, M1, L4 | Aligner windows follow the audio, not the script length; word timings back within the 5 ms tolerance (tune the overlap per model, or measure and record why not); leading-zero numbers read digit by digit |
| b3 | M2, M3, M4, M5, L2, L3 | Kokoro text: Cancel stops mid-chunk, inline pronunciation markup keeps sentence-level G2P and stays whole, linear G2P on brackets with a cancel check, abbreviations don't end sentences, long words keep their full timing |
| b4 | M6, M7, M8, L5, L6, L7, L8 | `bench-speech` and device: refuse outputs that are inputs, check the reference's rate and length, report incomplete samples, sane memory parsing, a cap on `--repeats`, `transcribe --device` and the CPU preference, check output paths before the work |

Then a Neon review of b1–b4 with its fixes, a full gate, the player build, the perf check, and a
back-to-back bench of the changed models by Claude.

## Checks the owner or Claude does

- Kokoro numbers so far used stand-in weights of the right shape. Before s9 lands, Claude compares the real
  Kokoro weights (in `~/Models/coursecraft/kokoro-82m`) output against the current CPU path;
  the owner listens to a before/after pair.
- After s11: the workflow's Linux and Windows numbers are the proof for those platforms.

## Owner decisions (2026-12-21)

1. **No NVIDIA GPU for now:** Windows and Linux get the CPU gains only (owner: "CPU gains are enough for now").
2. **Model files:** Kokoro-82M (pinned revision, hashes checked) and every speech-to-text model used so far are kept in `~/Models/coursecraft/` (`kokoro-82m/`, `stt/`, `samples/`) for reuse; nothing is downloaded twice.
