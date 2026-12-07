# M77 spike: Kokoro-82M as an optional offline voice

Date: 2026-12-07. Spike only: no code or models were committed. Spike code lives outside git in `target/kokoro-spike/`.

## Verdict

1. **Licence: yes.** Weights and voice packs are Apache-2.0 and commercial use of the audio is fine. Credit the two CC BY training sets in the credits screen.
2. **Pure Rust works, but with candle, not tract.** `tract-onnx` could not run the ONNX export (blocked after 5 graph patches). A candle port (`voice-kokoro`, MIT) plus a GPL-free G2P (`loqui-g2p`, MIT, misaki data) made a 6.75 s, non-silent WAV from a hard-coded sentence.
3. **Not ready to ship as is.** It runs slower than real time (RTF about 2.2, measured on a busy Mac), the download is 327 MB, and wasm is not realistic. Fit: an optional, desktop-only "generate narration" voice pack that renders to audio files at authoring time, after a perf pass.

## Licences

| Item | Licence | Commercial use | Notes |
|---|---|---|---|
| Kokoro-82M weights (hexgrad) | Apache-2.0 (model card metadata) | Yes. The card says it "has been deployed in numerous projects and commercial APIs" | The repo has no separate LICENSE file; the licence is stated in the card only |
| Voice packs (`voices/*.pt`, `*.bin`) | Same repo, Apache-2.0, no separate terms | Yes | VOICES.md has a CC BY column only for Japanese and French voices; English voices have none |
| Training data | Card: "permissive/non-copyrighted" audio, plus synthetic audio from closed TTS models | Not a restriction on us | Two CC BY sets are listed: Koniwa `tnc` (CC BY 3.0, under 1 h) and SIWIS (CC BY 4.0, under 11 h). Add a credit line for both |
| ONNX export (onnx-community) | Apache-2.0 (card metadata) | Yes | Same weights, 8 variants |
| Candle safetensors (prince-canuma) | Apache-2.0 (card metadata) | Yes | Third-party conversion of the same weights |
| misaki (G2P code and lexicons) | Apache-2.0 | Yes | Lexicon provenance is not documented in the repo (risk, low) |
| `loqui-g2p` 0.4 | MIT; embeds misaki lexicons (Apache-2.0), BART G2P models (Apache-2.0), spaCy tokenizer rules (MIT) | Yes | Needs a NOTICE entry |
| `voice-kokoro` 0.1.0 (candle port) | MIT | Yes | Needs a NOTICE entry |
| candle, tract | MIT or Apache-2.0 | Yes | |
| espeak-ng | GPL-3.0 | Must not be linked | `misaki-rs` has an optional `espeak-rs` feature: keep it off |

Not legal advice. Apache-2.0 puts no restriction on generated audio. The only open point is whether to treat the CC BY credit as required; credit them anyway.

## Phonemes (English, GPL-free)

- misaki's lexicons (`us_gold.json` 3.0 MB, `us_silver.json` 3.1 MB, 183,561 entries together) load as a plain dictionary. A 60-line loader with suffix stripping and letter spelling for unknown words already gave correct output on my test sentence (0 unknown words, 0 dropped symbols). It picks the `DEFAULT` pronunciation, so heteronyms are not handled.
- Better: `loqui-g2p` is a Rust port of misaki's English pipeline (tokenizer, POS tags, heteronyms, stress, numbers) with a small embedded neural model for unknown words instead of espeak. Init 340 ms, about 6 ms per sentence, 20 MB of embedded data, no downloads.
- Quality check (US English): "SCORM" is spelled as letters, "85%" and "3" are spoken as numbers, "read/lead" get stress marks, "xAPI" is spelled out. Rare names ("Okonkwo", "Kubernetes") come out approximate but readable. Good enough for course narration; a per-word pronunciation override table in the editor would cover the rest.

## Inference results

Machine: Apple M5, 10 cores. **The machine was heavily loaded by other builds (load average 48 to 55)**, so every timing below is inflated. Ratios against ORT, measured at the same time, are more reliable than absolute numbers.

Test sentence: "Welcome to this course. In this lesson, you will learn how to complete the safety checklist before every shift." Voice `af_heart`, 106 to 108 tokens.

| Variant (onnx-community) | Size |
|---|---|
| `model.onnx` (fp32) | 325.5 MB |
| `model_fp16.onnx` | 163.2 MB |
| `model_uint8.onnx` | 177.5 MB |
| `model_uint8f16.onnx` | 114.2 MB |
| `model_quantized.onnx` (int8) | 92.4 MB |
| `model_q8f16.onnx` | 86.0 MB |
| `model_q4.onnx` / `model_q4f16.onnx` | 305.2 MB / 154.6 MB |
| Candle `kokoro-v1_0.safetensors` (fp32) | 327.1 MB |
| One voice pack (510 style rows x 256 floats) | 0.5 MB (54 voices, about 28 MB) |

### tract-onnx 0.23 (pure Rust): blocked

Used the fp32 `model.onnx`. Load takes 0.5 s to parse; tract's optimizer needs 7 to 14 s. Failures in order, each with the workaround I applied by editing the ONNX graph (script: `code/patch_stft.py`):

1. `STFT`: "Impossible to unify 2 with 3". The export passes a rank-2 signal (ONNX wants rank 3). Fix: insert `Unsqueeze`.
2. `Concat`: shapes `range` and `(1+2*range)/2` do not unify. tract cannot prove they are equal. Fix: `Slice` the F0 and N paths to the length of the other input.
3. `Resize`: "Can not compute output shape" with a scale on a symbolic length. Fix: switch all 6 `Resize` nodes from `scales` to computed `sizes`.
4. `CumSum`: "TDim is not a number" (tract turned the duration tensor into a symbolic dimension). Fix: cast to f32 around it.
5. `Slice` in the iSTFT window: end index beyond the length is not clamped (ONNX says it must be). Fix: replace with `Identity`.
6. **Still blocked.** At run time `Resize` fails with "Undetermined symbol in expression: 2*range". The frame count comes from the predicted durations (`Range` on a cumulative sum), so `range` is a data-dependent symbol that tract never binds. The iSTFT tail also uses `NonZero` and `ScatterND`, which are data-dependent as well.

Conclusion: not fixable with small patches. Options are splitting the graph into a duration stage and a decoder stage (rebuilding and re-optimizing the second one per length, 7 to 14 s each) or producing our own fixed-shape export. Both are weeks of fragile work. The other cached export (`kokoro-v1.0.onnx`, thewh1teagle) has the identical graph, so a different export does not help. The `onnx-community` fp16 and quantized files were not tried: they add `Cast` and quantized operators on top of the same dynamic shapes.

### candle (pure Rust): works

`voice-kokoro` 0.1.0 (candle 0.11, CPU, fp32) loaded `kokoro-v1_0.safetensors` and ran the full model (text encoder, duration and pitch predictors, iSTFT decoder), fed by `loqui-g2p`.

| Measure | Result |
|---|---|
| Model load | 0.75 s |
| G2P init / per sentence | 0.34 s / 6 ms |
| Audio | 6.75 s at 24 kHz, 106 tokens, peak 0.42, rms 0.051 (not silent, plausible length) |
| Time to synthesize (3 runs) | 14.5 s, 14.9 s, 14.7 s |
| Real-time factor | about 2.2 (slower than real time) |
| Reference: onnxruntime (Python, fp32 CPU), same time, same load | 6.83 s of audio in 6.3 to 8.2 s, RTF 0.92 to 1.20 |

So candle is about 2x slower than ONNX Runtime on CPU in the same conditions. On an idle machine both should be several times faster, but I did not get an idle window; do not quote the absolute RTF. I could not listen to the audio; the length matches ORT's output within 1 percent (6.75 s vs 6.83 s) and the level is normal speech.

Issues found:
- `voice-tts` (the wrapper) pulls `hf-hub` and TLS C code (`aws-lc-sys`), which failed to build here. I vendored `voice-kokoro` without `hf-hub` (it never uses it) and it built fine. We would vendor it anyway and do our own download.
- The crate is young (v0.1.0, one maintainer). Pin it and own the copy.
- Stochastic mode adds random noise and phase (matches upstream); a deterministic mode exists for tests.

### Other options (not run)

- **burn**: its ONNX importer would hit the same dynamic operators (`STFT`, `NonZero`, `ScatterND`, `Range`, `LSTM`) and has no Kokoro port. More work than finishing the candle port. Not recommended.
- **ONNX Runtime via `ort`** (2.0.0-rc.15; not pure Rust, **not used here**): runs the stock export and the 86 MB `q8f16` file, and is about 2x faster than candle on CPU. It means shipping the C++ `libonnxruntime` (about 10 to 20 MB per platform, a dll/dylib/so next to the app), an extra build and signing step per platform, and no wasm. It breaks the Rust-only rule, so it is a fallback only if the owner relaxes that rule for an optional download.

## Download size and wasm

- User download with candle: 327 MB model plus 0.5 MB per voice (about 330 MB for the model and one or two voices; all 28 English voices add about 14 MB). The weights barely compress. Possible cut to about 165 MB by storing the file as fp16 (candle can load f16 weights into f32); I did not test the quality impact.
- With ORT it would be 86 MB (q8f16) plus the runtime library.
- **wasm: not realistic.** Candle can compile to wasm, but this model needs 327 MB of weights in browser memory (no mmap), single-threaded wasm without SIMD tuning would be far slower than the 2.2x real-time already seen, and the first-run download would be too large for a web editor. Offer the voice in the desktop editor only; the web editor can play audio that was already generated.

## Recommended path and effort

Offer Kokoro as an optional **desktop-only** voice pack, used at authoring time ("Generate narration" writes an audio file into the course, so play-time and wasm are unaffected).

1. New crate (layer above the engine, not in L0 to L5 so wasm stays intact) that vendors `voice-kokoro` (MIT) and depends on `loqui-g2p`: 2 to 3 days including NOTICE entries and the CI layers entry.
2. Voice-pack download manager with SHA-256 check, resume and a progress dialog: 2 days.
3. Sentence splitting (Kokoro is weak under 10 to 20 tokens, long text must be chunked), WAV to the course's audio format, per-word pronunciation overrides: 3 days.
4. Performance pass (threading, fp16 weights, candle conv speed, reusing buffers) to reach real time or better on an idle Mac, and a check on Windows and Linux CPUs: 1 to 2 weeks, with real risk it only gets part of the way. Without it, a 5 minute narration takes about 10 minutes to render on a busy machine; acceptable as a background job with a progress bar.

Total: about 1 week for a usable first version, plus the perf work.

## Risks

- **Speed**: slower than real time in the only measurement; unproven on an idle machine and on non-Apple CPUs.
- **Candle port maturity**: one maintainer, v0.1.0, no tests we control. Output quality was only checked by length and level, not by ear. Someone must listen before any decision, and compare with the ORT output for the same phonemes.
- **Hosted-file stability**: weights come from third-party Hugging Face repos (prince-canuma for safetensors). Mirror them under our own release with pinned SHA-256 (allowed by Apache-2.0).
- **Licence notes**: CC BY credits; the repo has no LICENSE file (licence only in card metadata); misaki lexicon provenance is undocumented.
- **Quality limits**: weak on very short lines, uses one fixed style vector per length, voice grades vary on VOICES.md (for example af_jessica is graded D), so choose the voices we offer from its grades.
- **Reproducibility**: all numbers come from one busy machine; re-run `target/kokoro-spike/target2/release/kokoro-candle-spike` on an idle Mac before quoting speed.
