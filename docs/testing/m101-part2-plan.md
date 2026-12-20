# Milestone 101 Part 2: Word-Timed Narration — Architecture & Step Plan

**Status:** Plan ready for execution (`t0` first, then `t1a`..`t10`; `t0` may reorder `t2`–`t5`).
**Owner outline:** `target/m101/transcription-plan.md` (2026-12-19).
**Scope:** English first. Desktop only (Windows, macOS, Linux) for model download and inference. The web editor, desktop player, web player, and SCORM/xAPI/cmi5/LTI publishing are unchanged, because word times only set normal object timings, bullet starts, cues, and WebVTT captions.

---

## 1. Crate Layout & Layering

CourseCraft enforces strict crate layers (`cargo xtask layers`) and wasm builds (`cargo xtask wasm` covers L0–L5, `coursecraft-ui-egui`, `coursecraft-player`, and `coursecraft`).

| Layer | Crate | Role in M101 Part 2 | Wasm? |
|---|---|---|---|
| L0 | `coursecraft-codecs` | Add `decode_mono_resampled` (pure Rust via `craft-audio` + existing Blackman windowed-sinc resampler) to decode audio & video containers (WAV, MP3, OGG, FLAC, AAC/M4A, MP4, MOV, WebM, MKV) to 16 kHz mono `f32`. | Yes |
| L1 | `coursecraft-course` | Add `transcript.rs` (sidecar `.transcript.json` schema, hostile-input parser/writer, sentence splitter, WebVTT cue grouper), `transcript_sync.rs` (fuzzy wording matcher for Sync to narration), and `media.rs::transcript_sidecar_keys` (mirrors `font_licence_keys`). | Yes |
| L3 | `coursecraft-format` | Keep/load optional `<src>.transcript.json` sidecars in `read_sibling_media`, `.ccraft` archives, and `.ccraft-folder` saves without marking them missing. | Yes |
| L5 | `coursecraft-engine` | Add `slide.plan_transcript_sync` (query), `slide.sync_to_transcript` (mutating, `SingleSlide`, 1 undo step), and `transcript.to_webvtt` (query). Existing `object.update`, `object.set_paragraph_starts`, `slide.add_cue`, `object.set_captions` handle word-strip and caption edits. | Yes |
| L6 | `coursecraft-ui-egui` | Wasm-safe UI: `transcription.rs` (Preferences › Transcription, download dialog, Transcribe button/progress/Cancel), `timeline_transcript.rs` (word strip zoom/click/snap + right-click menu), `sync_narration.rs` (Sync to narration modal), `captions_editor.rs` (Fill from transcript), `audio_ai.rs` (store Kokoro sidecar). Never depends on `coursecraft-transcribe` or `candle`. | Yes |
| L6 | `coursecraft-control` | Preserve optional `.transcript.json` sidecars in `collect_media_for_save`. | No |
| L6 | `coursecraft-kokoro` | Standalone, desktop-only. Expose per-token `pred_dur` from `KModel` and return `SynthesisOutput { samples, words }` with exact word timings. | **No** |
| L6 | `coursecraft-transcribe` | **New crate** (`("transcribe", 6, false)` in `xtask/src/main.rs`, NOT in `WASM_CRATES`). Pure-Rust candle inference (Whisper, wav2vec2 CTC aligner, Parakeet TDT 0.6B v2, Cohere Transcribe 2 & Nano), 16 kHz audio prep, silence-aware chunking + overlap merging, pure-Rust mel FFT, model registry, and transport-agnostic resumable SHA-256 downloader (no HTTP dep inside the crate). | **No** |
| apps | `coursecraft` | Desktop-only `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` on `coursecraft-transcribe`. Adds `transcribe_runtime.rs` (`UreqFetch` transport, download worker, background transcription worker with progress & Cancel, 5-min idle warm model cache), `prefs.rs` (`default_transcribe_model`), `desktop_app.rs` request/poll wiring, and Kokoro timed narration wiring. | Desktop only |
| apps | `coursecraft-cli` | Desktop-only binary. Depends on `coursecraft-transcribe`; adds `coursecraft-cli transcribe` subcommand (`--list-models`, standalone file or project media -> `.transcript.json` + optional `--vtt`). | Desktop only |

**No new C/C++ dependencies:** `coursecraft-transcribe` uses `candle-core 0.11`, `candle-nn 0.11`, `safetensors 0.8`, `tokenizers 0.23`, `ring 0.17`, `serde`, `serde_json`, `thiserror` — all already in `Cargo.lock`. Mel filterbanks use a ~70-line pure-Rust radix-2 FFT inside `crates/transcribe/src/mel.rs`.
**`unsafe_code = "forbid"`:** Never call `VarBuilder::from_mmaped_safetensors` (it is `unsafe`). Load safetensors safely via `std::fs::read` + `safetensors::SafeTensors::deserialize` / `VarBuilder::from_buffered_safetensors`, streaming one shard at a time for multi-shard models (such as Cohere 2B) so peak RAM stays bounded.

---

## 2. Sidecar Transcript Format (`<media_src>.transcript.json`)

Stored in `media/` alongside the audio or video asset (e.g. `narration.wav` -> `narration.wav.transcript.json`, `audio/clip.mp3` -> `audio/clip.mp3.transcript.json`), **never** inside `course.json`. Keeping the original extension before `.transcript.json` prevents collisions between `clip.mp4` and `clip.mp3`.

```json
{
  "schema_version": 1,
  "model": "whisper-small-en",
  "aligner": "wav2vec2-base-960h",
  "language": "en",
  "duration_ms": 12480,
  "words": [
    { "text": "Welcome", "start_ms": 120, "end_ms": 540, "confidence": 0.96 },
    { "text": "to", "start_ms": 540, "end_ms": 660, "confidence": 0.99 }
  ]
}
```

### Rules & Hostile-Input Caps (`crates/course/src/transcript.rs`)
- `TRANSCRIPT_SCHEMA_VERSION = 1`; unknown versions return `TranscriptError::UnsupportedVersion`.
- `MAX_TRANSCRIPT_BYTES = 4 * 1024 * 1024` (4 MiB), `MAX_TRANSCRIPT_WORDS = 100_000`, `MAX_WORD_CHARS = 128`.
- `transcript_sidecar_src(media_src)`: rejects empty strings, `..`, leading `/`, backslashes, and `http://`/`https://` URLs.
- On parse: non-finite `confidence` becomes `None`, finite values clamp to `0.0..=1.0`, `end_ms` clamps to `>= start_ms`, words sort stably by `start_ms`, blank words are dropped, long words truncate on a char boundary.
- Deterministic 2-space pretty JSON with trailing `\n` (git-friendly inside `.ccraft-folder`).
- **Persistence:** `transcript_sidecar_keys(course)` mirrors `font_licence_keys(course)`. `Editor::used_media`, `Editor::slide_media`, `ControlHost::collect_media_for_save`, and `coursecraft_format::read_sibling_media` keep/load existing sidecars; `missing_media` never requires them; `coursecraft-publish` never packages them into SCORM/web output.
- **Invalidation:** Replacing an audio/video file under the same `src` key (`Replace audio…` / `Replace video…`) removes any stale `<src>.transcript.json` from `editor.media`.

---

## 3. Models, Registry, Aligner Rule & Licensing

Never bundled. Every model is downloaded on demand from a pinned 40-char commit SHA on Hugging Face, staged in `<config_dir>/models/<id>.partial`, verified by exact byte length + SHA-256, marked with `installed.json`, and atomically renamed to `<config_dir>/models/<id>`. Cancel preserves `.part` files for HTTP `Range` resume.

| `ModelId` | Display Name | Family | Licence | Word Times | Aligner Rule |
|---|---|---|---|---|---|
| `whisper-tiny-en` | Whisper Tiny (English) | Whisper | MIT | Rough; sharpened by aligner | Auto-downloads aligner with first Whisper model; dialog shows combined size |
| `whisper-base-en` | Whisper Base (English) | Whisper | MIT | Rough; sharpened by aligner | Same |
| `whisper-small-en` | Whisper Small (English) | Whisper | MIT | Rough; sharpened by aligner | Same |
| `whisper-medium-en` | Whisper Medium (English) | Whisper | MIT | Rough; sharpened by aligner | Same |
| `whisper-large-v3-turbo` | Whisper Large v3 Turbo | Whisper | MIT | Rough; sharpened by aligner | Same |
| `parakeet-tdt-0.6b-v2` | Parakeet TDT 0.6B v2 | Parakeet | CC-BY-4.0 (credit in UI + `ATTRIBUTION.md`) | Native TDT durations | Helper optional (offered for script alignment) |
| `cohere-transcribe-2-nano` | Cohere Transcribe 2 Nano | Cohere | Apache-2.0 | Native model times | Helper optional (offered for script alignment) |
| `cohere-transcribe-2` | Cohere Transcribe 2 | Cohere | Apache-2.0 | Native model times | Helper optional (offered for script alignment) |
| `wav2vec2-base-960h` | Word-timing helper (wav2vec2) | Aligner | Apache-2.0 | Letter-level CTC forced alignment | Required by Whisper; optional for script alignment with any model |

**Exact files, byte sizes, SHA-256s, repos, and pinned revisions are measured and verified in `t0`.**

**Script-given rule:** Whenever the author supplies a script (slide text or slide notes) and `wav2vec2-base-960h` is installed, `coursecraft-transcribe` aligns that exact script text directly (the most accurate path).

**Device policy:** CPU on Windows and Linux. On macOS, use Metal only where `t0` proves it builds cleanly and accelerates inference without numerical regressions, always falling back cleanly to `Device::Cpu` on error.

---

## 4. Engine Commands & CLI

### New Engine Commands (`crates/engine/src/commands/transcript.rs`)
1. **`slide.plan_transcript_sync`** (`mutates: false`, `UndoScope::FullCourse`)
   - Params: `slide`, `layer?`, `transcript` (JSON `Transcript`), `objects?` (array of object IDs), `clip_start_ms?` (default `0`).
   - Returns: `{ "proposals": [{ "object", "part", "text", "matched_phrase", "start_ms", "score", "flagged" }], "flagged_count": n }`.
2. **`slide.sync_to_transcript`** (`mutates: true`, `UndoScope::SingleSlide`)
   - Params: `slide`, `layer?`, `entries`: array of `{ "object", "start_ms"?, "end_ms"?, "paragraph_starts_ms"?, "enable_by_paragraph"? }`, `extend_owner?` (bool, default `true`).
   - Atomically updates object timings, paragraph starts (optionally attaching a default `fade` `ByParagraph` entrance when `enable_by_paragraph: true` and the object has no entrance), and grows slide/layer `duration_ms` if needed — **one undo step**.
3. **`transcript.to_webvtt`** (`mutates: false`, `UndoScope::FullCourse`)
   - Params: `transcript` (JSON `Transcript`), `max_chars?` (default `84`), `max_duration_ms?` (default `6000`).
   - Returns: `{ "vtt": "WEBVTT\n\n...", "cues": [{ "start_ms", "end_ms", "text" }] }`.

### Existing Engine Commands Reused (One Undo Step Each)
- **Start "\<object\>" here:** `object.update` (+ `slide.update`/`layer.update` if extending) via `run_batch`.
- **End here:** `object.update` setting `timing.end_ms`.
- **Start this bullet here:** `object.set_paragraph_starts`.
- **Add cue here:** `slide.add_cue`.
- **Captions from transcript:** writes `.vtt` into `editor.media` + `object.set_captions` (via Captions Editor Save).

### CLI (`apps/coursecraft-cli`)
- `coursecraft-cli transcribe --list-models [--models-dir <dir>] [--json]`
- `coursecraft-cli transcribe <audio-or-video-or-project> [--media <src>] [--model <id>] [--models-dir <dir>] [--script <file>] [--out <path>] [--vtt <path>] [--json]`

---

## 5. Step-by-Step Design & Execution Order

Steps `t1`, `t4`, `t5`, and `t6` are split into `a`/`b` so every brief fits comfortably in one ~25–40 minute coding run.

| Step | Scope | Key Deliverables | Gate |
|---|---|---|---|
| **t0** | Verification & measurement spike | Verify exact HF repos, pinned 40-char SHAs, files, byte sizes, SHA-256s, licences/credits, safetensors/sharding, candle/Metal support; measure word-time accuracy & RTF on 3 self-made English narrations for Whisper (with/without aligner), Parakeet, Cohere; decide `t2`–`t5` order in `docs/testing/m101-t0-transcription-findings.md`. | Review before `t1a` |
| **t1a** | Sidecar schema, persistence & engine commands | `coursecraft-course` (`transcript.rs`, `transcript_sync.rs`, `transcript_sidecar_keys`), `coursecraft-format`/`coursecraft-control`/`coursecraft-ui-egui` sidecar preservation, `coursecraft-engine` (`slide.plan_transcript_sync`, `slide.sync_to_transcript`, `transcript.to_webvtt` + registry locks), `docs/spec/course-model.md`, `docs/cli.md`. | Crate gate |
| **t1b** | Audio decode, `coursecraft-transcribe` core & CLI | `coursecraft-codecs::decode_mono_resampled`, new desktop-only `crates/transcribe` (traits, `audio.rs`, `chunk.rs`, `mel.rs`, `registry.rs` with `t0` manifests, `download.rs` generalized from Kokoro, `device.rs`), `xtask` layers (NOT wasm), `coursecraft-cli transcribe`, `docs/architecture.md`, `docs/cli.md`. | Crate gate |
| **t2** | Whisper on candle | `crates/transcribe/src/whisper/` supporting all 5 models (`tiny.en`, `base.en`, `small.en`, `medium.en`, `large-v3-turbo`), KV cache, repetition-loop cap, cancel per token, rough word times + confidence. | Crate gate |
| **t3** | Word-timing helper (wav2vec2 CTC aligner) | `crates/transcribe/src/aligner/` (`wav2vec2-base-960h` CNN + Transformer + log-space CTC Viterbi forced alignment), automatic sharpening of Whisper output, exact script alignment, long-audio chunking. | **Full gate #1** (after 5 steps) |
| **t4a** | Parakeet TDT 0.6B v2 — encoder | `crates/transcribe/src/parakeet/` (NeMo 128-mel + 8× Conv2d subsampling + relative positional FastConformer encoder, verified `t0` tensor layout). | Crate gate |
| **t4b** | Parakeet TDT 0.6B v2 — TDT decoder & timestamps | LSTM prediction net, TDT joint net, greedy TDT duration loop with `max_symbols_per_step` cap, SentencePiece subword-to-word grouping, registry dispatch. | Crate gate |
| **t5a** | Cohere Transcribe 2 & Nano — encoder | `crates/transcribe/src/cohere/` (architecture & sharded safe loader per `t0` findings, Nano 450M & Full 2B configs, audio encoder). | Crate gate |
| **t5b** | Cohere Transcribe 2 & Nano — decoder & timestamps | Autoregressive decoder with KV cache, repetition cap, native word timestamp extraction, registry dispatch for Nano & Full. | Crate gate |
| **t6a** | Model manager & Transcribe UI (`coursecraft-ui-egui`) | Preferences › **Transcription** tab (model list, size/combined size, licence + CC-BY-4.0 credit, model page link, speed/accuracy note, Download/Cancel/Resume/Remove, optional aligner offer, default model), **Transcribe…** in clip right-click menu & media inspector with progress & Cancel, stale sidecar cleanup on replace, `ATTRIBUTION.md`, `docs/ui/`. | **Full gate #2** (after 10 steps) |
| **t6b** | Desktop runtime & download manager (`coursecraft`) | `apps/coursecraft/src/transcribe_runtime.rs` (`UreqFetch`, download & transcription workers, 5-min idle warm cache, cancel, course-epoch guard), `prefs.rs` (`default_transcribe_model`), `desktop_app.rs` & `wasm_app.rs` wiring. | Crate gate |
| **t7** | Timeline word strip | `crates/ui-egui/src/timeline_transcript.rs`: `TimelineRow::Transcript` under transcribed clips, 3 zoom levels (words / sentences / 2–3 word sentence starts), trim-aware mapping, click-to-seek without changing selection, snap object starts, bullet starts, and cues to word starts (Shift bypasses). | Crate gate |
| **t8** | Right-click a word | Word context menu (mouse & Shift+F10) keeping selection intact: **Start "\<object\>" here**, **End here**, **Start this bullet here**, **Add cue here** — each one undo step. | Crate gate |
| **t9** | Sync to narration & Captions from transcript | `crates/ui-egui/src/sync_narration.rs` modal (fuzzy match preview, flagged unmatched items, editable times with `.update_while_editing(false)`, Apply in 1 undo step); **Captions from transcript** populating Captions Editor (`captions_editor.rs`). | Crate gate |
| **t10** | Kokoro native word times | `coursecraft-kokoro` exposes `pred_dur` -> `SynthesisOutput { samples, words }`; `apps/coursecraft` & `audio_ai.rs` attach `Transcript` via `AiReply::TimedSpeech` and save `<src>.transcript.json` immediately on insert. | **Full gate #3** (final) |

*Note:* `t2`, `t3`, `t4a/b`, and `t5a/b` live in disjoint modules under `crates/transcribe/src/`. If `t0` recommends shipping Parakeet before Whisper or Cohere Nano before Full, their execution order can be swapped with zero merge conflicts as long as `t1a` and `t1b` precede them.

---

## 6. Risks & Mitigations

1. **Parakeet `.nemo` vs safetensors format:** NVIDIA's primary Parakeet repo uses `.nemo` (tar + PyTorch pickle). *Mitigation:* `t0` verifies whether a clean safetensors repo exists (as Kokoro uses) or if `candle-core::pickle` safely loads it with strict caps; `t4a`/`t4b` consume `t0`'s decision.
2. **Cohere 2B RAM & sharding under `unsafe_code = "forbid"`:** `VarBuilder::from_mmaped_safetensors` is `unsafe` and forbidden by workspace lints. *Mitigation:* Load sharded safetensors sequentially via safe `std::fs::read` + `safetensors::SafeTensors::deserialize`, converting/moving each shard into tensors and dropping the raw buffer before reading the next shard. Document minimum RAM warning in the download dialog for the 4 GB 2B model.
3. **Cohere repo gating / licence confirmation:** Some Cohere models on HF use gated access or CC-BY-NC. *Mitigation:* `t0` verifies both Cohere Transcribe 2 (2B) and Nano (450M) are publicly downloadable without an HF token and carry Apache-2.0. If either is gated or non-Apache, `t0` flags it immediately for the owner before `t5a`.
4. **Autoregressive / TDT infinite loops on silence or noise:** Whisper can repeat the last phrase forever; TDT can emit `duration = 0` forever. *Mitigation:* Energy silence short-circuit before inference (`rms < 1e-5`), strict `max_tokens_per_chunk` + repetition detector in Whisper/Cohere, strict `max_symbols_per_step = 10` in TDT, and `AtomicBool` cancel checked every decoding step.
5. **Hostile multi-hour audio OOM:** Decoding a 4-hour 48 kHz stereo file to full PCM before downmixing can allocate >2.5 GB. *Mitigation:* Stream/chunk decode in `decode_mono_resampled` (or reject >2 hours up front via header/sample ceiling before allocating full buffers) and cap total 16 kHz mono output at `MAX_AUDIO_SECS = 2 * 3600`.
6. **Wasm build regressions:** `coursecraft-ui-egui` and `coursecraft` are in `WASM_CRATES`. *Mitigation:* `coursecraft-transcribe` is strictly desktop-only; pure transcript types live in `coursecraft-course`; `apps/coursecraft/src/wasm_app.rs` handles new `EditorRequest` variants cleanly.
7. **Media-accounting test regressions:** Existing tests (such as `apps/coursecraft/src/tests.rs` line 1070) assert every saved media entry is referenced or `.vtt`. *Mitigation:* Update media-accounting checks cleanly in `t1a` to also allow optional `.transcript.json` sidecars next to referenced audio/video keys.

---

## 7. Reviewer Notes

- **`_common.md` mismatch (action for orchestrator/owner):** `target/m101/_common.md` currently describes M101 part 1 (tester reports #56–#59 and `m101_<issue>_<what>` naming). Every brief in part 2 explicitly overrides test naming to `m101_t<N>_<what>` and states part 2's goal; consider updating `_common.md` before launching `t1a` to avoid confusing implementers.
- **Step `t0` requires network access:** Unlike `t1a`–`t10` (which run completely offline with synthetic weights and in-memory `Fetch`), `t0` must query Hugging Face and download real models into a temporary folder outside the repo to pin exact 40-char revisions, file sizes, SHA-256s, and benchmark 3 sample narrations.
- **Cargo.lock pre-provisioning (if `t0` selects Metal on macOS):** All CPU dependencies (`candle-core 0.11`, `candle-nn 0.11`, `safetensors 0.8`, `tokenizers 0.23`, `ureq`, `ring`, `sha2`) are already in `Cargo.lock`! Only macOS Metal (`candle-core` `metal` feature / `candle-metal-kernels`) is not yet in `Cargo.lock`. If `t0` proves Metal helps and builds cleanly without C/C++ deps, add the macOS-only `metal` feature to `Cargo.lock` before `t1b`; otherwise leave `metal` as an optional disabled-by-default feature on `coursecraft-transcribe`.
- **Full gates:** Run `cargo xtask ci` (fmt + clippy + tests + `layers` + `wasm`) after `t3` (5 steps), after `t6a` (10 steps), and after `t10` (final).
- **Checkpoints for reviewer:**
  - Verify zero `unsafe`, zero `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` in non-test code across every new file in `crates/transcribe` and `crates/course/src/transcript*.rs`.
  - Verify `r5_01_registry_golden_lock`, `crates/engine/src/tests.rs` command count lock (both lines 12534 & 14058), `m27_all_commands_undo_tests.rs`, and `docs/cli.md` stay in lockstep in `t1a`.
  - Verify `docs/ui/feature-parity.md` summary totals are recounted accurately in `t6a`, `t7`, `t8`, `t9`, and `t10`.
  - Verify CC-BY-4.0 credit for NVIDIA Parakeet TDT 0.6B v2 appears in BOTH the download dialog UI (`t6a`) and `ATTRIBUTION.md` (`t6a`).
  - Verify no existing keyboard shortcut changes (`shortcuts.rs`, `C` for cue point in `timeline.rs` / `timeline_bullets.rs`).
