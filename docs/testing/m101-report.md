# M101 Editor Fixes and Word-Timed Narration Report

**Milestone:** M101 ✅ (pending release)

**Scope:** 19 steps covering [editor fixes #56–#59](m101-plan.md) and [offline transcription and narration timing](m101-part2-plan.md). Authors can use a recording or Kokoro speech to time objects, bullets, cues and captions.

## What shipped and test coverage

The final workspace gate ran 139 tests named `m101_*`. Of these, 134 passed and five need downloaded models. Counts below are passes. The five ignored tests are listed under owner verification. Steps follow the driver's execution order.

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

All five `cargo xtask ci` gates passed, including formatting, strict Clippy, workspace tests, layers, Story catalog and model checks, and wasm. The driver repeated G2 after the T3 review fixes. T6b completed the desktop request handling flagged at T6a.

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

- **Transcript retention.** Media Library’s `used_count` and `unused_srcs` account for font licences but do not explicitly protect transcript sidecars. **Delete unused** may remove a transcript belonging to a clip still in use.
- **Cohere Full memory.** The registry says at least 8 GB of RAM. Review estimates about 8.6 GB for F32 weights alone, before workspaces and the app. Verify peak use and the download warning.
- **Live models.** A separate Parakeet CPU smoke test recognized “Welcome” in sample A. Full word timing accuracy and CPU/Metal parity remain unverified. Confirm the Whisper `.en` MIT licence wording flagged at T0.
- **Local test variability.** Review recorded two debug font-picker timing spikes and two sandbox process-check failures. The full gates passed.

## Owner’s manual checklist

Adapted from the [editor plan](m101-plan.md), [narration outline](m101-part2-outline.md), [implementation plan](m101-part2-plan.md) and review acceptance notes.

- [ ] **#56** Select line two of a two-line text box. Search the font popup, press Escape, then try weight, colour, highlight, case, bullets, numbering, spacing and tabs from the ribbon and inspector. Check visible selection, one undo per change, caret-only edits and panel clicks at 150% zoom.
- [ ] **#57** Try Form View at 1280×720, 1366×768 and 1536×864 with long translations, per-choice scoring and feedback, pictures and long filenames. Check field growth, single-line buttons and right edges, including the 320 px inspector. Repeat with Fill-in, Sequence, Matching and Word Bank.
- [ ] **#58** With real Aptos, Display, Narrow and Montserrat fonts installed, check search, weights and Theme Fonts. Publish and verify the actual Display face is embedded.
- [ ] **#59** Check Regular, non-Regular and mixed selections across the ribbon, inspector, Text and Theme panels and Theme Fonts dialog. Verify the separate weight control, selected row, 128 px ribbon width and full hover label at 1280×720.
- [ ] **Models** Check size, source, licence, NVIDIA credit, RAM warning and default in Preferences. Cancel and resume a download, remove and reinstall a model. Check the bundled helper size for Whisper and optional script alignment for Cohere and Parakeet.
- [ ] **Live accuracy** Run the ignored Whisper, aligner, Parakeet and Cohere tests with downloaded weights. For the aligner use “hello” at 0.5–1 s and “world” at 1.5–2 s. Check both Cohere sizes with sample A. Compare A–C word starts with T0 and compare CPU and Metal where available.
- [ ] **Recording and storage** Transcribe from both clip controls and the CLI. Try a supplied script, long audio, silence, noise, damaged files and Cancel. Save and reopen archive and folder projects. On a copy, try Delete unused. Check the transcript survives and stays out of published output.
- [ ] **Timeline** Try all three zoom levels on a trimmed, offset clip. Seek, snap objects, bullets and cues, bypass with Shift, then try all four word-menu actions. Check selection, Space, C and single-step undo.
- [ ] **Sync and captions** Match slightly different wording, inspect unmatched text, edit a proposed time and leave one bullet unchecked. Apply and undo once. Generate captions, edit, save and verify playback.
- [ ] **Kokoro** Run `m101_t10_real_kokoro_produces_word_timings` with `COURSECRAFT_KOKORO_DIR`. Generate multi-sentence speech and check word positions across pauses without transcribing again.
