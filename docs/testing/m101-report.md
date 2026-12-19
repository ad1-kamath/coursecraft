# M101 Editor Fixes and Word-Timed Narration Report

**Milestone:** M101 (built, reviewed and gated; not released)

**Scope:** 19 steps covering [editor fixes #56–#59](m101-plan.md) and [offline transcription and narration timing](m101-part2-plan.md). Authors can use a recording or Kokoro speech to time objects, bullets, cues and captions.

## What shipped and test coverage

The pre-final-review workspace gate ran 139 tests named `m101_*`. Of these, 134 passed and five need downloaded models. Counts below are passes. The five ignored tests are listed under owner verification. Steps follow the driver's execution order.

| Step | Crate / area | What shipped | Passed | Coverage added |
|---|---|---|---:|---|
| S1 #56 | `coursecraft-ui-egui` | Ribbon popups and inspector controls keep the inline selection visible and apply formatting in one undo step. | 8 | Two-line selections, popup search and Escape, zoom, state fonts, dirty text, bullets and tab stops |
| S2 #57 | Question Form View | Choice, answer, feedback and alt-text fields use the available width. Buttons stay on one line. | 3 | Three window sizes, long translations and filenames, attached media, other question types and narrow inspector |
| S3 #58 | Media, UI, publish | Font lists separate Aptos Display and Narrow from Aptos while grouping weight variants. Canonical names take precedence over aliases. | 6 | Synthetic OpenType names with and without WWS records, alias collisions, Roman suffix, picker search and embedded face |
| S4 #59 | Font picker and ribbon | Closed controls show non-Regular weights and elide long labels with a full-name tooltip. | 3 | Regular and weighted labels, mixed selections and fixed width at 1280×720 |
| T0 | [Model study](m101-t0-transcription-findings.md) | Checked model files, licences, Candle support and word timing. The results put Cohere ahead of Parakeet in the build order. | — | Three sample narrations, manifest checks and synchronized CPU/Metal measurements |
| T1a | Course, engine, format, UI, publish | Projects keep `.transcript.json` beside the media. Published courses omit it. Commands apply timings and captions. | 9 | Hostile input, contractions, fuzzy matches, WebVTT, layer boundaries, undo, save and publish |
| T1b | Codecs, transcribe, CLI | Desktop transcription decodes 16 kHz mono audio, chunks long recordings and supports resumable model downloads and CLI `transcribe`. | 8 | Resampling, mel features, overlap, silence, cancellation, manifests, checksums, missing models and archive updates |
| T2 | Whisper | Five Whisper models produce initial word times. | 7 | Synthetic 80/128-bin models, silence padding, timestamp order, token grouping, damaged files and loop limits |
| T3 | wav2vec2 | CTC alignment refines Whisper times or follows a supplied script. | 10 | Known spans and confidence, window joins, long paths, punctuation, infeasible scripts and cancellation |
| T5a | Cohere encoder | Nano and Full load single or sharded weights and encode audio. | 11 | Feature equations, tensor layout, required biases, shard containment, workspace caps and cancellation |
| T5b | Cohere decoder | Both models decode speech and derive native word boundaries. | 9 | Synthetic end-to-end decoding, attention, tokenizer fallback, boundary refinement, repetition and hard limits |
| T4a | Parakeet encoder | Parakeet TDT 0.6B v2 processes mel features through FastConformer. | 9 | Reference features, short inputs, batch lengths, attention, damaged weights and memory limits |
| T4b | Parakeet decoder | TDT decoding groups tokens into timed words. | 7 | Vocabulary pair, duration skips, zero-duration loops, invalid files and synthetic speech output |
| T6a | Preferences and clip controls | Authors can manage models, choose a default and start or cancel transcription from the inspector or clip menu. | 12 | Combined Whisper download size, helper availability, dialog fit, stale results, cache and replacement media |
| T6b | Desktop app | Background jobs report progress, support cancellation and reuse recently loaded models. | 8 | Startup state, download overlap and resume, script alignment, stale jobs and idle eviction |
| T7 | Timeline | The word strip changes detail with zoom. Clicking seeks and dragging snaps to word starts. | 7 | Trim offsets, scrolling, row order, large transcripts, Shift bypass and cue shortcut |
| T8 | Word menu | Right-click sets an object start or end, starts a bullet or adds a cue in one undo step. | 5 | All four actions, invalid ends, selection and keyboard focus |
| T9 | Sync and captions | Sync to narration proposes editable matches and flags unmatched text. Captions from transcript fills the caption editor. | 8 | Fuzzy matches, partial bullets, clip selection, trim and start offsets, typed times, dialog fit and undo |
| T10 | Kokoro and editor | Generated narration carries word times straight to the Timeline. | 4 | Word and sentence boundaries, pauses, zero durations, sidecar creation and strip display |

## Driver gates and perf

Before the final review fixes, all five `cargo xtask ci` gates passed, including formatting, strict Clippy, workspace tests, layers, Story catalog and model checks, and wasm. The driver repeated G2 after the T3 review fixes. T6b completed the desktop request handling flagged at T6a.

| Gate | Through | Passed | Failed | Ignored |
|---|---|---:|---:|---:|
| G1 | S4 | 8,826 | 0 | 30 |
| G2 | T3 | 8,860 | 0 | 32 |
| G3 | T4b | 8,896 | 0 | 34 |
| G4 | T9 | 8,936 | 0 | 34 |
| G5 | T10 | 8,940 | 0 | 35 |

Both `cargo xtask build-player` runs passed, after G1 and G5. The final release editor run in `target/m101/perf.log` passed all 13 tests in **2.96 s** with zero failures or ignores.

Neither M101 plan specifies a numeric editor baseline. The table uses the budgets printed by the test suite. Times are milliseconds. Single measurements appear in the first column of results. The 200-slide edit benchmark reports a worst case instead of a p95.

| Operation | Median or single | p95 | Budget |
|---|---:|---:|---:|
| Open spelling check | 44.32 | — | 250 |
| Ignore spelling issue (20 issues) | 0.56 | 0.75 | 33 |
| Idle, 300 slides | 0.56 | 0.58 | 16 |
| Select slide 150 | 0.87 | 1.06 | 33 |
| Scroll slide list | 0.46 | 0.46 | 33 |
| Type in a text field | 0.67 | 0.68 | 33 |
| First frame | 11.12 | — | 500 |
| Insert interaction and undo (8 kinds) | 1.78 | 2.42 | 100 |
| Low-end lite mode, 300 slides | 15.15 | **45.33** | 33 |
| Command search, 300 slides × 50 objects | 1.97 | 2.91 | 16 |
| Hover preview, 300 slides | 0.67 | 0.82 | 16 |
| Preview with panels closed | 0.09 | 0.10 | 16 |
| Edit 200 slides | 1.14 | — | — |
| Type on canvas with spell check | 0.87 | 0.90 | 33 |
| Undo/redo move (30 cycles) | 3.53 | 3.85 | 33 |
| Visit every slide | 0.55 | 0.93 | 33 |
| Visit every slide with real pictures | 0.56 | 0.93 | 33 |

The lite-mode test passed. Its median was below 33 ms, but its p95 exceeded that budget. The earlier part-one report recorded 15.07 ms median and 47.87 ms p95. The final run used 4.4 MiB of media and 0.0 KiB of undo storage in lite mode. The worst 200-slide edit took 1.59 ms. Visiting every slide took RSS from 298 to 299 MB, or 301 to 301 MB with real pictures (0.2 MiB of media, one decoded picture).

The [T0 reference measurements](m101-t0-transcription-findings.md) give a separate baseline for speech. Across samples A–C, median word onset error ranged from 110–499 ms for raw Whisper, 27–44 ms after alignment, 27–41 ms for an exact script, 34–73 ms for Parakeet, 12–15 ms for Cohere Nano and 16–19 ms for Full. The editor perf suite did not measure the shipped models, so a like-for-like accuracy comparison remains open.

## Skipped steps and open concerns

No steps were skipped. All 19 have completion markers and the driver produced no `SKIPPED` file. Issue #55 was resolved during planning as expected behaviour. Built-in answer states appear during playback.

`target/m101/REVIEW.md` records 18 requests for fixes, each followed by a fixed verdict. S4 passed first review. The following owner checks remain.

### Final review repairs

- Audio preparation now streams decoded PCM through continuous resampling filters with an independent output budget and cancellation checks. Chunking borrows the recording's samples and limits chunks to 30 seconds with at most half overlap. Whisper and wav2vec2 use the capped, contained tensor loader and bounded JSON/tokenizer reads.
- The CLI resolves the model directory through the desktop configuration resolver, including portable mode. Transcript serialization enforces the reader's 4 MiB limit. Implicit project output refuses linked or special files and uses an atomic replacement. The CLI, engine and caption editor share checked WebVTT generation.
- Template and clipboard insertion pair the recording with its transcript when renaming or deduplicating. Media Library protects referenced sidecars and invalidates its transcript cache when deleting files.
- Sync preserves exact milliseconds and unchecked bullet times, rejects conflicting starts and validates the full entrance against the object's timing window. A zero-confidence proportional fallback keeps Whisper's original timings. Script-only alignment can run with the helper alone, reads authored rich text and reports an empty script.
- Model switching releases mismatched warm weights before loading another model. The Cohere Full note recommends 16 GB RAM or more. Combined download cancellation is shared through checksum verification and the install commit. Model descriptions, helper labels and runtime messages use the editor's localization lookup. The existing attribution table is included in the final fix.

### Final gate and real-recording check

After the final review fixes, the full gate (G6) and the web player build passed outside the sandbox, including the 21 localhost-dependent tests the reviewer's sandbox could not run.

Real-recording check with the release CLI on spliced samples A–C (median word-start error against the annotated onsets, CPU on this Mac):

| Model | Words matched | Median error | Peak memory |
|---|---|---|---|
| Whisper Tiny + word-timing helper | 87/90 | 27–43 ms | 1.2–3.0 GB |
| Cohere Transcribe 2 Nano | 86/90 | 12–16 ms | 2.1–2.5 GB |
| Parakeet TDT 0.6B v2 | 85/90 | 46–69 ms | 2.6–3.1 GB |

These agree with the T0 measurements. Rust holds weights in 32-bit floats, so peak memory is higher than the T0 Python runs.

### Who built and reviewed

Muse Ember 1.1 (OpenCode Go) built every part 2 step (high effort; xhigh for T5a–T4b). Gemini 4 Neon reviewed and fixed T0–T2. Astra 6.3 (Codex, medium) reviewed and fixed T3 and T4b and reviewed T6a. Sol 6.2 (Codex, high) reviewed and fixed T5a, T5b and T4a, and did the final whole-milestone review and fixes. While the Codex five-hour window was full, Gemini 4 Neon made the T6a fixes and reviewed and fixed T6b–T10; those commits are labelled Astra 6.3 by mistake.

### Remaining owner checks

- **Live models.** The final reviewer ran CPU smoke tests using sample A with Parakeet, Cohere Nano and Cohere Full (24.17 s for Full). After the fixes, the strengthened Rust CPU test passed on the supplied spliced sample A for Tiny (3.91 s), Base (6.80 s) and Small (21.51 s). The real wav2vec2 helper also passed on that sample (4.86 s), matching the exact script with positive confidence and word starts within 300 ms of the fixture's annotated onsets. Parakeet (7.11 s), Cohere Nano (5.95 s) and Cohere Full (24.56 s) passed fresh sample A CPU runs. These are checkpoint smoke-test wall times. The T0 Python/MLX accuracy and RTF measurements are separate. Full accuracy and CPU/Metal parity plus peak memory remain unverified. Whisper Medium and Turbo weights were absent from the supplied spike directories. The helper's dedicated hello/world fixture, installed Kokoro weights and manual UI acceptance remain outstanding.
- **Licensing.** Decided 2026-12-19: Whisper is shown under its upstream MIT licence, not the Apache-2.0 tag on some Hugging Face model cards.
- **Local test variability.** Earlier review recorded two debug font-picker timing spikes and two sandbox process-check failures. The original full gates passed. After the final review fixes, strict Clippy passed for all nine affected crates. The final focused run across those crates passed 152 M101 tests with six model-dependent tests ignored, and seven real-model CPU smoke tests passed separately. The full library and UI suites also passed (including 2,865 UI tests). The desktop and CLI full suites encountered 21 existing localhost-dependent test failures under the sandbox, including preview, control, recovery and LTI tests. The request for socket-access escalation could not proceed. The driver reran the full gate afterwards and it passed (G6).

## Owner’s manual checklist

Adapted from the [editor plan](m101-plan.md), [narration outline](m101-part2-outline.md), [implementation plan](m101-part2-plan.md) and review acceptance notes.

- [ ] **#56** Select line two of a two-line text box. Search the font popup, press Escape, then try weight, colour, highlight, case, bullets, numbering, spacing and tabs from the ribbon and inspector. Check visible selection, one undo per change, caret-only edits and panel clicks at 150% zoom.
- [ ] **#57** Try Form View at 1280×720, 1366×768 and 1536×864 with long translations, per-choice scoring and feedback, pictures and long filenames. Check field growth, single-line buttons and right edges, including the 320 px inspector. Repeat with Fill-in, Sequence, Matching and Word Bank.
- [ ] **#58** With real Aptos, Display, Narrow and Montserrat fonts installed, check search, weights and Theme Fonts. Publish and verify the actual Display face is embedded.
- [ ] **#59** Check Regular, non-Regular and mixed selections across the ribbon, inspector, Text and Theme panels and Theme Fonts dialog. Verify the separate weight control, selected row, 128 px ribbon width and full hover label at 1280×720.
- [ ] **Models** Check size, source, licence, NVIDIA credit, RAM warning and default in Preferences. Cancel and resume a download, remove and reinstall a model. Check the bundled helper size for Whisper and optional script alignment for Cohere and Parakeet.
- [ ] **Live accuracy** Run the ignored Whisper, aligner, Parakeet and Cohere tests with downloaded weights. For Whisper use `COURSECRAFT_WHISPER_DIR` and `COURSECRAFT_WHISPER_WAV` pointing to the spliced sample A. For the aligner use “hello” at 0.5–1 s and “world” at 1.5–2 s. Check both Cohere sizes with sample A. Compare A–C word starts with T0 and compare CPU and Metal where available.
- [ ] **Recording and storage** Transcribe from both clip controls and the CLI. Try a supplied script, long audio, silence, noise, damaged files and Cancel. Save and reopen archive and folder projects. On a copy, try Delete unused. Check the transcript survives and stays out of published output.
- [ ] **Timeline** Try all three zoom levels on a trimmed, offset clip. Seek, snap objects, bullets and cues, bypass with Shift, then try all four word-menu actions. Check selection, Space, C and single-step undo.
- [ ] **Sync and captions** Match slightly different wording, inspect unmatched text, edit a proposed time and leave one bullet unchecked. Apply and undo once. Generate captions, edit, save and verify playback.
- [ ] **Kokoro** Run `m101_t10_real_kokoro_produces_word_timings` with `COURSECRAFT_KOKORO_DIR`. Generate multi-sentence speech and check word positions across pauses without transcribing again.
