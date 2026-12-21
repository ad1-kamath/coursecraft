# M107 Part A Faster Speech Models Report

**Milestone** M107 Part A (steps s1–s12) is done, reviewed and gated. Part B (step s13 break-it hunt and hunt fixes) is not done yet, so M107 remains open in [docs/roadmap.md](../roadmap.md).  
**Scope** The [twelve Part A steps](m107-plan.md) benchmarked and accelerated local speech-to-text (Whisper, Parakeet, Cohere), the word aligner and Kokoro text-to-speech on CPU and Apple Metal, tracking speed, memory and quality tolerances in [m107-bench-baseline.md](m107-bench-baseline.md).

## What Shipped Per Step

All benchmark timings below were measured on an Apple M5 Mac (24 GiB RAM, macOS 27.4) with release `coursecraft-cli bench-speech` (median of 3 runs after 1 warm-up unless noted). Several steps ran alongside other builds on the same machine, so noisy timings are flagged; transcript and onset quality numbers are deterministic.

| Step | What changed | Measured before → after (CPU / Metal) |
|---|---|---|
| **s1** | Added `coursecraft-cli bench-speech`, Kokoro deterministic synthesis and macOS Metal probe, and recorded baseline + tolerances in `m107-bench-baseline.md`. `r1` moved portable Kokoro deps back off the macOS-only table, saved `normalized_tokens`, bounded onset DP memory, sampled macOS footprint peak and enforced fixed A–C texts. | **CPU baseline** (load / peak RSS / B run): tiny 103 ms / 457 MiB / 3,362 ms; base 133 ms / 633 MiB / 5,242 ms; small 378 ms / 1,532 MiB / 17,030 ms; parakeet 832 ms / 2,941 MiB / 5,784 ms; cohere-nano 528 ms / 2,450 MiB / 4,626 ms; cohere-full 2,750 ms / 9,027 MiB / 17,562 ms; aligner 162 ms / 3,087 MiB / 6,071 ms; kokoro 137 ms / 2,474 MiB / 21,412 ms (TTFA 8,647 ms, RTF 0.607). **Metal baseline**: Whisper 3–4× faster with matching scores (small B 4,252 ms); parakeet, cohere and aligner failed with Metal matmul errors; kokoro ran (12,201 ms, RTF 0.346) but failed tolerance (max abs diff 0.171511 > 1e-3). |
| **s2** | Precomputed FFT twiddles/bit-reversal, reused scratch buffers and sparse mel filterbank in `mel.rs`; interior-slice fast path in `codecs/audio.rs` resampling. Bit-exact vs reference. | **CPU** (30 s audio mel): Whisper-80 97.1 → 14.8 ms, Whisper-128 121.8 → 16.0 ms, NeMo 125.3 → 17.1 ms. **CPU** (60 s 48k stereo → 16k mono resample): 107.4 → 66.2 ms. **CPU** `whisper-base-en` end-to-end: A 1,484 → 1,477, B 5,152 → 5,154, C 3,330 → 3,291 ms (exact baseline WER/onsets). |
| **s3** | Streamed safetensors loader with reused read buffer, direct-to-device loading, conditional dtype cast, and optional on-the-fly Q8_0 quantization dropping the F32 copy. `r1` forced `QMatMul::QTensor` directly so Candle dequant env vars cannot silently expand Q8 weights. | **CPU load** (peak RSS): parakeet 838 → 458 ms (2,940 → 2,940 MiB); cohere-nano 488 → 409 ms (2,451 → 2,409 MiB); whisper-small-en 362 → 284 ms (1,524 → 1,513 MiB). **Metal load**: parakeet 820 → 631 ms, cohere-nano 531 → 404 ms, whisper-small-en 403 → 297 ms. WER/onsets identical. |
| **s4** | Added Metal contiguity fixes for Parakeet, Cohere and the aligner; unified `SpeechDevicePolicy` with automatic Metal + CPU fallback + session memory and Preferences › Transcription `"Use CPU for speech models"` toggle. Kokoro stays on CPU by default due to Metal diff > 1e-3. `r1` gated `.contiguous()` copies to Metal only, made explicit `--device metal` fail rather than silently fall back, tracked fallback state under the lock and keyed caches by policy. | **Metal F32** (all 7 STT models now run, exact baseline WER/onsets; shared-Mac load 3–7): aligner B 1,478 ms vs **CPU** 4,987 ms; whisper-small-en B 2,988 ms vs **CPU** 10,668 ms; parakeet B 13,652 vs **CPU** 5,768 ms, cohere-nano B 7,622 vs **CPU** 4,770 ms, cohere-full B 26,567 vs **CPU** 18,406 ms (slower on Metal F32 before s7/s8 conv fast paths). **Metal** kokoro 9,357 vs **CPU** 20,529 ms (same 0.171511 diff). |
| **s5** | Replaced full-prefix Whisper decoding with incremental `FastWhisper` (self-attention KV cache, single cross-attention K/V projection per chunk, last-token vocab projection) and F16 weights on Metal (F32 on CPU). Removed `candle-transformers` source use. | **CPU F32** (A / B / C): tiny 442→432 / 2,139→1,132 / 1,053→564 ms; base 920→691 / 3,258→2,117 / 2,478→1,115 ms; small 3,063→2,843 / 10,991→6,901 / 7,573→3,614 ms. **Metal F16** (A / B / C): tiny 137→91 / 567→297 / 298→163 ms; base 245→124 / 851→361 / 544→216 ms; small 900→470 / 3,020→1,103 / 1,643→582 ms (small Metal load 161 → ~270–285 ms from F16 cast). All 18 token/onset cells identical. |
| **s6** | Added per-model `CpuWeights` (`Dense`/`Q8`) and `QLinear` streamed Q8_0 weights on CPU (Metal never quantized). Kept Whisper Tiny and Cohere Full dense; Whisper Small keeps a dense vocab head. `r2` reverted Whisper Base CPU back to dense (Q8 moved Base C onset median/p95 from 120/540 to 172/632 ms) and added Q8 weight-shape checks on load. | **CPU Q8** (before → after; noisy load up to ~29): whisper-small-en A 2,693→1,794, B 19,619→4,245, C 3,588→2,014 ms, RSS 1,425→1,146 MiB (dense-head exp report; 1,230 MiB in earlier report), identical tokens/onsets; parakeet B 4,669→3,038 ms, RSS 2,941→2,035 MiB, B onset 44→42 ms; cohere-nano B 4,484→2,131 ms, RSS 2,371→1,849 MiB, onsets within 1 ms; aligner A rerun 1,013→725 ms, RSS 3,086→2,951 MiB, medians identical (B p95 151→142 ms). Base restored to **CPU dense** in `r2` (matched s1 onsets 174.5/723, 604/1,490, 120/540 ms). |
| **s7** | Added `fast_ops.rs` (Metal-only vectorized depthwise Conv1d/Conv2d and load-time `fold_batch_norm`), cached RoPE, batched GQA attention, linear pointwise convs and F32-variance RMSNorm for Cohere. `r2` restricted Metal BF16 to Nano only and restored Metal F32 for Full because Full BF16 split `"Course Craft"` on sample A and pushed A p95 to 290 ms (> 35 ms ceiling). | **CPU**: nano B 1,717→1,673 ms, full B 10,545→10,765 ms (unchanged; Q8 dominates nano). **Metal**: nano BF16 B 5,274→913 ms, footprint 3,325→1,560 MiB (tokens/onsets identical); full BF16 in s7 ran B 29,514→2,527 ms (footprint 16,384→4,795 MiB) before `r2` restored **Metal F32**, which measured in `s12-before` at A 1,166 / B 4,266 / C 2,285 ms (footprint 16,384 MiB) with exact baseline A/B/C WER and onsets (16.5/30, 17/27, 18/25 ms). |
| **s8** | Parakeet fast path: load-time folded batch norm, linear pointwise convs, Metal-only vectorized depthwise convs, precomputed `rel_pos_emb` frequencies, cached joint prediction projection, F16 on Metal (CPU stays F32 + s6 Q8 linears), and removal of intermediate per-frame GPU→CPU sanitization syncs (final logits still read back once per step). `r2` added readback counters and corrected the changelog claim. | **Metal F16** (before Metal F32 → after): load 296→376 ms, A 4,175→171 ms, B 7,829→977 ms, C 4,016→512 ms, peak RSS 2,448 MiB, exact baseline tokens/onsets. **CPU** (contended load 12–16): first tight pair A 406→427, B 2,231→2,438, C 1,342→1,265 ms (within noise; no CPU delta claimed), tokens identical, A onset median 54.0 ms (+3.5 ms, within 5 ms). |
| **s9** | Aligner: BF16 on Metal (never F16), F32 `fused_pos_weight` and `log_softmax`, and 20 s alignment window on machines with ≤ 8 GiB RAM via `device::total_memory_bytes()`. `r3` added Windows `CREATE_NO_WINDOW` + `Stdio::null()` for `systeminfo`, rejected zero totals in Linux/Windows parsers, and clarified the changelog. | **CPU**: load 88→64 ms, RSS 3,135→3,024 MiB, A/B/C 801/4,424/1,974 → 464/3,988/1,878 ms, onsets unchanged. **Metal F32 → BF16**: B 1,736→866 ms, footprint 3,566→1,873 MiB, onsets within 5 ms (B 41/151, C 29/105). Forced 20 s window (≤ 8 GiB test): **CPU** RSS 3,024→1,891 MiB (B median 41→52 ms), **Metal** footprint 1,873→1,153 MiB (B median 41→46 ms). |
| **s10** | Kokoro vocoder: GEMM transposed-conv upsamplers, shifted-GEMM dilated conv (eliminates 217 MiB im2col buffers), vectorized depthwise pool, `index_select` BiLSTM/alignment, and Metal-only fused AdaIN + CPU sine/STFT gates. Real-weight probes showed upstream Metal divergence still exceeds 1e-3, so Kokoro stays on CPU. | **CPU** (real weights, shared Mac): run 15,571→14,408 ms, peak RSS 2,641→1,500 MiB (−1.1 GiB), max abs diff 0.000045 vs s1 reference (WAV quantization only). **Metal F32**: run 9,310→4,894 ms, max abs diff 0.1715→0.0834 (mean 0.00132, still fails 1e-3 tolerance; kept off by default). |
| **s11** | Kokoro streaming preview API + UI queue (first chunk plays while remaining chunks synthesize; full narration WAV unchanged) and sentence-level G2P with per-word alignment and fallback. `r3` fixed same-frame completion dropping the final preview chunk, cleared stale channels/queues on completion or error, and wrapped `"Stop preview"` in `tl!`. | **CPU** (bench 3-sample text): median run 18,543 ms, time to first audio **7,534 ms** vs s1 baseline 21,412 ms total (TTFA 8,647 ms monolithic chunk timing; first audible chunk now arrives 2.5× before completion). Single context-free chunk `"Hello world."` is bit-identical to s10 (36,600 samples, FNV `0x6c188e48441e132b`); 3-sample text changed (836,160 vs 846,360 samples, max diff 0.555) due to sentence-context pronunciation. |
| **s12** | Reduced default chunk overlap 5 s → 2 s everywhere; unloaded speech models immediately after each job on ≤ 8 GiB machines; added manual `.github/workflows/speech-bench.yml` (macOS/Ubuntu/Windows) and recorded the post-M107 benchmark tables. `r3` added Linux `libasound2-dev`/`pkg-config` to the workflow, skipped `is_low_memory_machine()` on empty caches, and fixed the changelog wording. | Local workflow simulation (real models, 13.65 s clip): Whisper Base **CPU** WER 0.111, **Metal** RTF 0.019. Small-machine unload child-process test: RSS 9.1 → 278.4 MiB loaded (Linux/Windows assert RSS drop; macOS asserts page reuse). Full s12 before/after tables below (ran under host load 10–15). |

## End-to-End Before/After and Quality

The table compares the s1 baseline against the post-s12 benchmark tables in [m107-bench-baseline.md](m107-bench-baseline.md). Sample B (36.36 s audio) is shown as the main multi-chunk STT comparison; Kokoro speaks all three sample texts joined (35.27 s in s1; 34.84 s after s11 sentence-level G2P). Note that `s12-after` ran while another large build kept host load average at 10–15, so its run times are conservative; `s1` peak memory was an end-of-run footprint snapshot while `s12-after` sampled footprint throughout loading and inference.

| Model | Device | Load ms (s1 → s12) | Peak RSS MiB (s1 → s12) | Sample B / Kokoro run ms (s1 → s12) | Sample B RTF (s1 → s12) | Quality outcome (A / B / C WER; onsets) |
|---|---|---:|---:|---:|---:|---|
| **whisper-tiny-en** | CPU | 103 → 67 | 457 → 401 | 3,362 → 1,097 | 0.092 → 0.030 | B WER **0.170 → 0.085**; B p95 974 → 951 ms; B median 322 → 361 ms (+39 ms) |
| **whisper-tiny-en** | Metal | 945 → 92 | — → 298 | 1,005 → 308 | — → 0.008 | Identical to CPU after |
| **whisper-base-en** | CPU | 133 → 107 | 633 → 610 | 5,242 → 2,127 | 0.144 → 0.058 | WER unchanged (0.300 / 0.128 / 0.000); B onset improved 604/1,490 → 465/1,070 ms |
| **whisper-base-en** | Metal | 161 → 219 | — → 458 | 1,440 → 503 | — → 0.014 | Identical to CPU after |
| **whisper-small-en** | CPU | 378 → 272 | 1,532 → 1,143 | 17,030 → 5,825 | 0.468 → 0.160 | WER unchanged (0.000 / 0.128 / 0.000); B p95 improved 1,162 → 1,003 ms |
| **whisper-small-en** | Metal | 431 → 423 | — → 1,158 | 4,252 → 1,348 | — → 0.037 | Identical to CPU after |
| **parakeet** | CPU | 832 → 531 | 2,941 → 1,999 | 5,784 → 3,356 | 0.159 → 0.092 | WER unchanged (0.200 / 0.128 / 0.000); B median 44 → 56 ms (+12 ms vs s1, +14 ms vs s12-before), B p95 191 → 185 ms |
| **parakeet** | Metal | fail → 862 | — → 2,448 | fail → 1,269 | — → 0.035 | WER unchanged; B median 44 → 58 ms (+14 ms), B p95 191 ms unchanged |
| **cohere-nano** | CPU | 528 → 380 | 2,450 → 1,815 | 4,626 → 3,373 | 0.127 → 0.093 | WER unchanged (0.000 / 0.106 / 0.000); onsets within 1 ms of baseline |
| **cohere-nano** | Metal | fail → 276 | — → 1,161 | fail → 1,583 | — → 0.044 | Identical to baseline WER and onsets |
| **cohere-full** | CPU | 2,750 → 1,148 | 9,027 → 8,998 | 17,562 → 17,343 | 0.483 → 0.477 | B WER **0.128 → 0.106**; onsets within 1 ms of baseline |
| **cohere-full** | Metal | fail → 2,916 | — → 4,129 | fail → 5,164 | — → 0.142 | Identical to CPU after (F32 restored in `r2`; no `"Course Craft"` split) |
| **aligner** | CPU | 162 → 143 | 3,087 → 3,019 | 6,071 → 5,348 | 0.167 → 0.147 | Medians unchanged (34 / 41 / 27 ms); B p95 improved 151 → 142 ms |
| **aligner** | Metal | fail → 211 | — → 430 | fail → 1,126 | — → 0.031 | Within 5 ms of baseline (34/85, 41/151, 29/105 ms) |
| **kokoro** | CPU | 137 → 92 | 2,474 → 1,360 | 21,412 → 26,664* | 0.607 → 0.765* | Sample-identical to `s12-before` (max diff 0.000043); differs from s1 ref due to s11 sentence G2P (836,160 vs 846,360 samples). *Contended run (was 14,408 ms in s10, 18,543 ms in s11, 20,373 ms in `s12-before`). |
| **kokoro** | Metal | 139 → 169 | — → 795 | 12,201 → 6,297 | 0.346 → 0.181 | Max abs diff 0.105 vs CPU (> 1e-3); kept on CPU in the app |

**Quality summary:**
- Word error rate never regressed on any model or sample, and improved on Whisper Tiny B (0.170 → 0.085) and Cohere Full B (0.128 → 0.106).
- Two onset medians exceeded the 5 ms tolerance after s12's 5 s → 2 s chunk overlap change: Parakeet B (44 → 56 ms CPU / 58 ms Metal, with identical tokens, WER and p95) and Whisper Tiny B (322 → 361 ms while halving WER and improving p95).
- On machines with ≤ 8 GiB RAM, the forced 20 s aligner window (s9) cut peak memory by ~37% while shifting sample B median onset by +11 ms CPU (41 → 52 ms) / +5 ms Metal (41 → 46 ms).
- Kokoro stays on CPU in the app because Metal F32 divergence (0.0834 in s10, 0.105 in s12) remains above the 1e-3 limit.

## Test Coverage

The final gate (`g3-1.log`) includes **72 tests named `m107_s*`** (66 passing in the default workspace run and 6 `#[ignore]` real-model tests/probes), plus **9 review regression tests** added under other names during `r1` (`81` new tests in total).

| Step | `m107_s*` (active / ignored) | Additional review tests | Coverage |
|---|---:|---:|---|
| **s1** | 15 / 1 | 5 | CLI arg parsing, defaults, model dir layout, WER, onset alignment, WAV parser, RMS/diff, memory parsers, JSON shape, Metal off-macOS check, Kokoro determinism (ignored); `r1` portable Kokoro deps, token identity independent of WER, onset budget cap, intermediate footprint peak, fixed A–C text check |
| **s2** | 2 / 0 | 0 | Bit-exact mel (Whisper 80/128, NeMo, Parakeet, Cohere, FFT sizes, NaN/inf) and bit-exact resampling across ratios and streaming bases |
| **s3** | 1 / 0 | 0 | Streamed Q8_0 quantization drops F32 copy, resident byte accounting, dense fallback, `VarBuilder` guard; `r1` verified under both Candle dequant env vars |
| **s4** | 7 / 0 | 4 | Device policy, per-model failure memory, Kokoro CPU load, Preferences checkbox and persistence, warm-cache eviction on toggle; `r1` strict Metal failure vs auto CPU restart, no reload on subsequent CPU error, Metal-only `.contiguous()` copies, policy-keyed cache race |
| **s5** | 2 / 0 | 0 | Incremental vs full-prefix Whisper equivalence (< 1e-4) + cache reset, Metal-only F16 precision |
| **s6** | 2 / 1 | 0 | Registry `CpuWeights` policy, `QLinear` dense/Q8 equivalence, bias preservation and no-bias shape mismatch checks (`r2`), unassisted Base CPU A–C regression (ignored) |
| **s7** | 6 / 1 | 0 | Metal-only BF16 on Nano (`r2`), F32-variance RMSNorm, cached RoPE, batched attention, fast depthwise Conv1d/Conv2d + fused BN, unassisted Full Metal A–C regression (ignored) |
| **s8** | 7 / 0 | 0 | Metal-only F16, precomputed `rel_pos_emb`, linear pointwise + folded BN conv module, cached joint projection logits and end-to-end decode, CPU sanitize dtype preservation, blank/nonblank readback count (`r2`) |
| **s9** | 5 / 0 | 0 | Metal BF16 / never F16, F32 `fused_pos_weight`, 20 s low-memory window plan and frame coverage, Linux/Windows/macOS total-memory parsers including zero-total rejection (`r3`) |
| **s10** | 3 / 2 | 0 | GEMM upsampler, shifted-GEMM dilated conv and vectorized depthwise pool equivalence (< 1e-5 vs stock); two real-model CPU-vs-Metal stage/decoder probes (ignored) |
| **s11** | 8 / 1 | 0 | Sentence-level G2P context (`read` → `ɹˈɛd`), word-slot mapping and mismatch fallback, UI preview queue ordering, streaming rejoin + early first chunk (ignored); `r3` same-frame completion chunk preservation, channel/queue cleanup on error/timeout/disconnect, `"Stop preview"` `tl!` pseudo-locale check |
| **s12** | 8 / 0 | 0 | Default 2 s overlap, low-memory helper, zero idle TTL for transcribe and Kokoro, child-process memory release/reuse test; `r3` empty-cache TTL skip and `speech-bench.yml` trigger/Linux ALSA/pinned-SHA validation |

## Driver Gates and Perf

Results come from `target/m107/` in the parent checkout.

- **Step checks** (`s1-check1.log` through `s12-check1.log`) passed on attempt one for all twelve steps.
- **Reviews** led to fixes and regression tests before each gate: `r1` closed 10 findings across s1–s4, `r2` closed 4 findings across s5–s8, and `r3` closed 5 findings across s9–s12.
- **First full gate** (`g1`, after `r1`) passed on attempt one with **9,317 passed, 0 failed and 39 ignored** across 112 suites.
- **Second full gate** (`g2`, after `r2`) failed on attempt one (`E0063`: missing `cpu_weights` in one `ModelSpec` test initializer in `apps/coursecraft/src/transcribe_runtime.rs`), was fixed and passed on attempt two (`g2-2.log`) with **9,334 passed, 0 failed and 41 ignored** across 112 suites.
- **Final full gate** (`g3`, after `r3`) passed `cargo xtask ci` on attempt one (`g3-1.log`) with **9,358 passed, 0 failed and 44 ignored** across 112 suites. Formatting, strict workspace all-target Clippy, `layers`, `story-catalog` and `story-model` (615 elements in 12 modules), and the 22-crate `wasm32-unknown-unknown` check all passed.
- **Web player** (`p1`, `p1-player.log`) passed `cargo xtask build-player` after `g3`, measuring **11,958,178 B raw (11.40 MiB)** and **4,661,357 B gzip (4.45 MiB)**.
- **Release editor performance** (`perf1`, `perf.log`) passed all **13 tests** in 3.58 s with 0 failed and 0 ignored (plus 0 tests / 5 filtered in `neon_bughunt_tests`).

### Measured Performance

Timings are in milliseconds from `target/m107/perf.log`. Every stage's median met its printed budget; `low-end lite 300 slides` reported a p95 of 61.35 ms against its 33 ms budget (median 19.46 ms; test passed). The edit benchmark reports its worst sample.

| Stage | Budget | Median or single | p95 or worst |
|---|---:|---:|---:|
| check spelling, open | 250 | 52.16 | — |
| check spelling, ignore step (20 issues) | 33 | 0.71 | 1.00 |
| idle | 16 | 0.81 | 1.00 |
| select slide 150 | 33 | 1.08 | 1.66 |
| scroll slide list | 33 | 0.56 | 0.67 |
| typing in a text field | 33 | 0.95 | 1.03 |
| first frame | 500 | 15.05 | — |
| insert interaction + undo (8 kinds) | 100 | 2.63 | 2.97 |
| low-end lite 300 slides (media 4.4 MiB, undo 0.0 KiB) | 33 | 19.46 | 61.35 |
| command search 300x50 | 16 | 2.36 | 3.44 |
| hover preview 300 slides | 16 | 0.78 | 0.96 |
| preview_closed_panels | 16 | 0.11 | 0.11 |
| edit_200_slides | — | 1.38 | 1.82 worst |
| type on canvas with spell check | 33 | 1.12 | 1.15 |
| undo / redo move (30 cycles) | 33 | 3.97 | 4.37 |
| visit every slide (RSS 304 → 304 MB) | 33 | 0.64 | 1.07 |
| visit every slide, real pictures (RSS 306 → 306 MB, media 0.2 MiB, 1 decoded picture) | 33 | 0.65 | 1.08 |

## Skipped Steps and Open Concerns

- **No skips.** All twelve Part A steps completed. There is no `target/m107/SKIPPED` file.
- **Linux and Windows unverified on real runners.** No Linux or Windows machine ran during Part A. The Linux `libasound2-dev` build step in `.github/workflows/speech-bench.yml`, the Windows `CREATE_NO_WINDOW` `systeminfo` call, and x86_64 CPU speedups await the manual workflow run. Also note that `parse_systeminfo_total_bytes` matches English `systeminfo` output only (non-English Windows falls back safely to the > 8 GiB path).
- **Historical s1 token baseline missing.** The original s1 JSON reports did not record `normalized_tokens`; later steps proved token identity against pre-step captures rather than against s1 directly.
- **Noisy benchmark timings.** `s12-after` (and parts of s4, s6, s8, s10, s11) ran while another large build kept load average at 10–15, inflating wall-clock timings (for example, Kokoro CPU measured 26,664 ms in `s12-after` vs 14,408 ms in s10 and 20,373 ms in `s12-before`).
- **Onset trade-offs need owner sign-off.** The s12 2 s chunk overlap raised Parakeet sample B median onset from 44 ms (s1 baseline; 42 ms `s12-before` CPU) to 56 ms CPU / 58 ms Metal (+12/+14 ms, beyond the 5 ms limit) with unchanged tokens, WER and p95; Whisper Tiny B rose 322 → 361 ms while halving WER. On ≤ 8 GiB machines, the s9 20 s aligner window shifted sample B median onset 41 → 52 ms CPU / 46 ms Metal.
- **Kokoro Metal and s11 audio change.** Kokoro Metal F32 still diverges from CPU (max abs diff 0.0834 in s10 / 0.105 in s12 > 1e-3), so Kokoro stays on CPU in the app. Step s11 sentence-level G2P changed the 3-sample output length and waveform (836,160 vs 846,360 samples, max abs diff 0.555 vs `kokoro-cpu-reference.wav`).
- **Sandbox limits during review runs.** Review sandboxes in `r1`, `r2` and `r3` blocked local-socket tests, two pre-existing recovery-prompt tests (`d13_5_untitled_autosave_write_restore_discard_and_cleanup_on_save`, `untitled_recovery_prompt_and_restore`) and Metal GPU access. The socket and recovery tests all passed in the unsandboxed full gates (`g1`, `g2`, `g3`), and Cohere Full Metal F32 ran in `s12-before`/`s12-after`, but Parakeet's GPU readback counter test (`m107_s8_metal_reads_only_final_logits_on_blank_and_nonblank_steps`) only executed its CPU control path inside the `r2` sandbox.

## Owner's Manual Checklist

- [ ] **Kokoro before/after listening pair** Listen to `target/m107-bench/kokoro-cpu-reference.wav` (and `kokoro-s10-before-cpu.wav`) against `target/m107-bench/kokoro-s10-after-cpu.wav` (vocoder rewrite) and `target/m107-bench/s12-after/kokoro-cpu.wav` (s11 sentence-level G2P). Check naturalness on reduced function words and decide whether to refresh `kokoro-cpu-reference.wav`. Optionally audition `kokoro-s10-after-metal.wav` / `s12-after/kokoro-metal.wav` to judge the remaining 0.083–0.105 Metal difference.
- [ ] **Run the `speech-bench` workflow** Trigger `.github/workflows/speech-bench.yml` manually (`workflow_dispatch`) on GitHub to confirm `macos-15`, `ubuntu-24.04` (with `libasound2-dev`/`pkg-config`) and `windows-2022` builds, verify SHA-256 downloads/caching, and collect x86_64 Linux/Windows CPU timings alongside macOS Metal.
- [ ] **Decide on onset trade-offs and quiet rerun** Confirm whether to accept the s12 2 s chunk overlap onset shift on Parakeet B (44 → 58 ms Metal / 42 → 56 ms CPU) and the s9 20 s ≤ 8 GiB aligner trade-off. If clean before/after wall-clock ratios are wanted, rerun `bench-speech` on an idle Mac.
- [ ] **Proceed to Part B (s13)** Run the M107 break-it hunt and Part B fixes before marking M107 done in [docs/roadmap.md](../roadmap.md).
