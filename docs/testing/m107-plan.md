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
| s1 | Audio front end: mel FFT and sparse filters (patch 01), resampling inner loop (patch 08) | all |
| s2 | Model loading: reused read buffer, direct-to-device load with dtype (patch 02); quantise linear weights to Q8_0 while streaming, dropping the F32 copy | all |
| s3 | Device choice: Metal contiguity fixes for Parakeet, Cohere and the aligner; one device policy for the app and the CLI (GPU when available, CPU fallback on any GPU error, a setting to force CPU); Kokoro gets the same | Mac GPU, all fallback |
| s4 | Whisper: incremental self-attention cache and last-token projection (patch 03), F16 on Metal | all; F16 Mac |
| s5 | CPU precision policy: Q8_0 for Whisper base.en/small.en (tiny.en stays F32), Cohere and Parakeet where word error and word timing hold on samples A–C; picks per model, recorded in the model registry | all |
| s6 | Cohere fast path (patch 04): folded batch norm, Linear pointwise convs, cached RoPE, batched attention everywhere; vectorised depthwise convs and BF16 on Metal only | all; Metal parts Mac |
| s7 | Parakeet fast path (patch 05): folded batch norm, no per-frame GPU→CPU syncs, cached joint projection; vectorised convs and F16 on Metal only | all; Metal parts Mac |
| s8 | Word aligner (patch 06): BF16 on Metal (never F16: it breaks word timings), F32 log-softmax, 20 s window on machines with 8 GB or less | all; BF16 Mac |
| s9 | Kokoro vocoder (patch 07): GEMM transposed conv, no im2col dilated conv, fused AdaIN, index-select BiLSTM and alignment; Metal F32 on Mac; thread count capped at the performance cores | all; Metal Mac |
| s10 | Kokoro: first sentence plays while the rest is made (preview and the voice dialogs); sentence-level G2P with word offsets so "read" and similar words are said right | all |
| s11 | Chunk overlap 2 s; `coursecraft-cli bench-speech` (load time, time to first audio, real-time factor, peak memory, word error on samples A–C); a manual `speech-bench` workflow running it on macOS, Ubuntu and Windows runners and uploading the numbers | all |
| s12 | Memory on small machines: on computers with 8 GB of memory or less, unload a speech model as soon as its job ends (others keep the 5-minute idle unload); a test that measures process memory before loading, after the job and after unloading, for Kokoro, Whisper and the aligner, and proves the memory is returned | all |
| s13 | Break-it hunt on everything above | |

Every step keeps transcripts, word timings and speech output within the limits Neon measured; a step
that changes them fails. Kokoro F16 and aligner F16 are rejected (Neon measured underflow and 5–10×
worse word timings). No `unsafe`, so no memory-mapped weights (`from_mmaped_safetensors` is unsafe).

## Part B

Fix every bug from the s13 hunt, then release.

## Checks the owner or Claude does

- Kokoro numbers so far used stand-in weights of the right shape. Before s9 lands, Claude compares the real
  Kokoro weights (in `~/Models/coursecraft/kokoro-82m`) output against the current CPU path;
  the owner listens to a before/after pair.
- After s11: the workflow's Linux and Windows numbers are the proof for those platforms.

## Owner decisions (2026-12-21)

1. **No NVIDIA GPU for now:** Windows and Linux get the CPU gains only (owner: "CPU gains are enough for now").
2. **Model files:** Kokoro-82M (pinned revision, hashes checked) and every speech-to-text model used so far are kept in `~/Models/coursecraft/` (`kokoro-82m/`, `stt/`, `samples/`) for reuse; nothing is downloaded twice.
