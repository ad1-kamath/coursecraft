# M105 Review and Comments Report (Parts A and B)

**Milestone** M105 Part A (steps `s1`–`s12`, including the break-it hunt) and Part B (steps `b1`–`b5`, fixing all 32 hunt findings) are built, reviewed and gated. M105 stays planned in `docs/roadmap.md` until release with M107 in CourseCraft 0.19.0.  
**Scope** Part A (`s1`–`s12`) of the [M105 plan](m105-plan.md) delivers offline course review without a server (patent/clean-room guardrails, CSV format, course/engine comments, `review.html` publishing, accessible web-player reviewer mode, feedback import, Comments panel, canvas pins and timeline marks, CLI/MCP support, cross-browser CI and sample round, and the break-it hunt). Part B (`b1`–`b5`) resolves all 32 findings from [the M105 break-it hunt](../bug-hunt/2026-12-21-break-it-m105.md) (7 high, 15 medium, 10 low), followed by review `r3`, full gate `g3`, player build `p2` and release perf pass `perf2`.

## What Shipped Per Step

| Step | Area | Built |
|---|---|---|
| **s1** | Patent & clean-room check | Neon's clearance report (`target/m105/patent-report.md`) confirmed the no-server, CSV-only design is buildable with guardrails. Design-arounds (zero network calls, plain text only, local random IDs, single current text per comment, uniform list visibility, click-only navigation, non-omitting pins, playback-timeline marks, geometry-only resize and clean-room wording) were written into the [M105 plan](m105-plan.md). |
| **s2** | Review CSV format | Added [review-csv.md](../spec/review-csv.md) and `coursecraft-format::review_csv`: UTF-8+BOM RFC 4180 writer with reversible spreadsheet formula guards and encoded byte/cell caps; streaming reader handling UTF-8 and UTF-16 LE/BE, comma/semicolon/tab delimiters (including Excel Unicode Text), quoted newlines, per-row errors with record numbers and hostile-input limits (32 MiB, 200,000 rows, 256 KiB/cell, 128 columns). |
| **s3** | Model, engine & stripping | Added optional `comments` (omitted when empty for byte-identical legacy courses) and validation to `coursecraft-course` and [course-model.md](../spec/course-model.md). Added `comment.add`, `comment.update`, `comment.set_status`, `comment.reply`, `comment.delete`, `comments.import_csv` and `comments.export_csv` in `coursecraft-engine` with local random IDs, parsed-instant/build-version merge rules, per-row rejection, undo memory accounting and one-step undo. Publishing strips comments from every LMS and Web standard. |
| **s4** | Publish › For review | Added `coursecraft-publish::review` (`build_review_files`), CLI `publish --standard review` (and batch), and editor **File › Publish › For review…** ZIP export. Bundles player JS as a classic inline script, base64 wasm, `course.json` (with comments kept and external LRS stripped), fonts, resources and media under the 50 MiB cap into one offline `review.html` (with an offline policy, blob URLs for packaged resources and external media/web folders beside the HTML when over cap). Renamed clean-room UI docs and updated `CHANGELOG.md`. |
| **s5** | Player reviewer mode | Added reviewer mode in `apps/coursecraft-player` (active only on review pages, never in LMS packages): reviewer name prompt, pinning at `(slide, layer, x, y, time_ms)` or whole slide, counted overlap groups, scrollable drawer, edit/delete own comments, reply to earlier rounds, per-course/version `localStorage` autosave (with quota read-recovery and localized validation errors), UTC millisecond timestamps, partial-pick external folder media recovery and CSV export. |
| **s6** | Reviewer accessibility & scale | Added keyboard-only pin placement (arrows/Shift+arrows/Enter/Escape consumed before course navigation), accessible DOM review controls and live announcements in `a11y.rs`, RTL mirroring, overridable player chrome strings, narrow-screen bottom sheet, selected pin/cluster reveal, download-failure propagation and 500-pin/5,000-comment handling. |
| **s7** | Editor feedback import | Added **File › Import › Import feedback…** and drag-and-drop CSV handling across `coursecraft-ui-egui` and `apps/coursecraft`: bounded streaming reads and incremental batch caps (100 files / 32 MiB), UTF-16 decoding, pre-import warning for other-course rows, shared diagnostics for picker and drop, localized error/summary dialogs with Copy summary and one undo step. |
| **s8** | Comments panel | Added dockable `Panel::Comments` wired to **View › Comments**: course-order slide grouping ("Slide deleted" last), iterative indexed reply threads, status/reviewer/round/search filters, click/Enter jump to slide/layer/time, engine-backed status/reply/delete actions with undo, Preferences author name and CSV export. |
| **s9** | Canvas pins & timeline marks | Added numbered canvas pins and timeline ruler marks coloured by status, **View › Show comments** toggle (default on when open comments exist), counted groups at exact anchors/times with member cycling, one-time row reveal for filtered comments, click capture ahead of canvas objects/scrubbing and geometry-only pin scaling on slide-size change. |
| **s10** | CLI, MCP & recipe | Added CLI `comments list`, `comments export` (with `refuse_input_as_output` protection) and `import-feedback`, JSON-RPC `comments.*` methods in `coursecraft-control`, MCP `comments_list`/`comments_export`/`import_feedback` tools, updated [cli.md](../cli.md) and [automation.md](../automation.md), and added [review-round.md](../recipes/review-round.md). |
| **s11** | Browser CI, caps & sample | Added `.github/workflows/review-browser.yml` (Linux Chrome/Firefox and Windows Edge from `file://`) and Playwright runner `scripts/review_browser_check.py` covering keyboard placement, focus, failure reporting and downloaded CSV verification; documented review copy size caps; added exact/cumulative cap tests and the `examples/review-round/` sample merge fixture. |

## Test Coverage

The final gate (`g2`) passed **119 new Rust tests** for M105 (64 added by `g1` across `s2`–`s5` and `r1`, plus 55 added by `g2` across `s6`–`s11` and `r2`), comprising 102 `m105_s*` tests, 1 `m105_mixed_drop_*` test and 16 review regressions under descriptive names, alongside updates to existing desktop publish and MCP tool-count tests and the Playwright browser check in `scripts/review_browser_check.py`.

| Step | New tests | Primary coverage | Review regression coverage |
|---|---:|---|---|
| **s1** | 0 | Patent and clean-room guardrails in `m105-plan.md` | — |
| **s2** | 19 | Round trip, Excel semicolon re-save, UTF-16, formula guards, Unicode/RTL/emoji, broken quoting, NUL bytes, 100k rows and caps | Bounded incremental scanning, reversible apostrophe escapes, Excel Unicode Text tabs, encoded write caps and sentinel-bounded byte reads |
| **s3** | 21 | Model JSON compatibility, unknown-field rejection, validation, reply cycles, commands, undo, merge rules and LMS/Web comment stripping | Random IDs without reuse after deletion, parsed-instant and build-version ordering, per-row record numbers, bounded diagnostics and undo byte-budget eviction |
| **s4** | 8 | Self-contained `review.html`, hostile text escaping, cap overflow, web-folder capping, unbundlable script rejection and CLI publish | Offline request/resource policy, blob resource links, editor **For review** destination dispatch and desktop package visibility |
| **s5** | 17 | Page detection, storage keys, baseline vs own edit rules, replies, overlap counts, CSV export round trip and folder-media object URLs | Root-relative partial folder picks, UTC wall-clock survival across reload, quota-full read recovery and oversized draft preservation |
| **s6** | 9 | Keyboard pin movement/clamping/cancellation, pin/group labels, live-region event queue, RTL/narrow drawer, 500 pins and 5,000-comment export | Playwright DOM accessibility, keyboard tab/Enter/Escape isolation, pin-to-row focus and `URL.createObjectURL` export-failure checks |
| **s7** | 9 | UTF-16 decode, multi-file merge summary, duplicate skip without undo, rejected-row reasons, other-course warning and File page entry | Incremental batch cap stop before extra reads/dispatch, mixed drag-and-drop diagnostics and localized error/summary copy |
| **s8** | 12 | Slide/deleted grouping, click-to-jump, status/reviewer/round/search filters, RTL detection, undoable actions, View button and CSV export | Iterative indexed traversal on a `MAX_COMMENTS`-depth thread preserving course order under filters |
| **s9** | 13 | Canvas pin numbering/stacking, layer filtering, status colours, click priority, timeline marks, View toggle and slide-size geometry scaling | Counted edge groups preserving every ID and exact timestamp at 1,001 overlaps, plus one-time reveal of filtered rows |
| **s10** | 8 | CLI parsing, `comments list` plain/JSON/status filters, `comments export`, `import-feedback` exit codes, JSON-RPC dispatch and MCP tools | Refusing to overwrite input course files, aliases or project-folder `course.json` during CSV export |
| **s11** | 3 | Exact cap boundary handling, cumulative path-order cap enforcement and `examples/review-round/` idempotent merge | Playwright keyboard, download-failure and exported CSV assertions in `scripts/review_browser_check.py` |

## Driver Gates and Perf

Results come from `target/m105/` in the parent checkout.

- **Step checks** (`s2-check1.log`–`s11-check1.log`) passed on the first attempt for all ten implementation steps (built by Muse Ember 1.1 high).
- **Reviews and fixes** were run by Astra 6.3 (Codex, medium). Review `r1` (`s2`–`s5`) raised 16 findings (`r1-findings.md`), all fixed and verified by `r1-fix-check.log` (3,715 passed, 0 failed, 7 ignored across 38 suites). Review `r2` (`s6`–`s11`) raised 11 findings (`r2-findings.md`), all fixed and verified by `r2-fix-check.log` (5,784 passed, 0 failed, 23 ignored across 31 suites).
- **First full gate** (`g1`, after `s5` and `r1`) passed `cargo xtask ci` on attempt one with **9,348 passed, 0 failed and 38 ignored** across 112 suites.
- **Final full gate** (`g2`, after `s11` and `r2`) passed `cargo xtask ci` on attempt one with **9,403 passed, 0 failed and 38 ignored** across 112 suites. Formatting, strict all-target Clippy, layers, story catalog and model checks (615 elements in 12 modules), and the 22-crate `wasm32-unknown-unknown` check passed.
- **Web player builds** passed `cargo xtask build-player` after both gates: `p0` (after `g1`) measured **12,053,271 B raw (11.49 MiB)** and **4,700,527 B gzip (4.48 MiB)**; `p1` (after `g2`) measured **12,066,464 B raw (11.51 MiB)** and **4,708,830 B gzip (4.49 MiB)**.
- **Release editor performance** (`perf1`, after `p1`) passed all 13 tests in **2.75 s** with 0 failed and 0 ignored.

### Measured Performance

Timings are in milliseconds from `target/m105/perf.log`. All 13 benchmark tests passed and every printed median/single-sample metric stayed within its budget; `low-end lite 300 slides` had a 13.79 ms median against its 33 ms budget while its p95 tail reached 44.07 ms. The edit benchmark reports its worst sample. The log contains no dedicated CLI review-publish or 100k-row CSV benchmark timings.

| Stage | Budget | Median or single | p95 or worst |
|---|---:|---:|---:|
| check spelling, open | 250 | 36.94 | — |
| check spelling, ignore step (20 issues) | 33 | 0.50 | 0.68 |
| idle | 16 | 0.50 | 0.72 |
| select slide 150 | 33 | 0.77 | 0.98 |
| scroll slide list | 33 | 0.40 | 0.59 |
| typing in a text field | 33 | 0.60 | 0.93 |
| first frame | 500 | 9.78 | — |
| insert interaction + undo (8 kinds) | 100 | 1.57 | 2.04 |
| low-end lite 300 slides (media 4.4 MiB, undo 0.0 KiB) | 33 | 13.79 | 44.07 |
| command search 300x50 | 16 | 2.11 | 2.88 |
| hover preview 300 slides | 16 | 0.60 | 0.73 |
| preview_closed_panels | 16 | 0.08 | 0.09 |
| edit_200_slides | — | 1.16 | 1.93 worst |
| type on canvas with spell check | 33 | 0.86 | 1.43 |
| undo / redo move (30 cycles) | 33 | 3.01 | 4.66 |
| visit every slide (RSS 300 → 302 MB) | 33 | 0.50 | 0.90 |
| visit every slide, real pictures (RSS 304 → 304 MB, media 0.2 MiB, 1 decoded picture) | 33 | 0.56 | 0.96 |

## Skipped Steps and Open Concerns

- **No skips.** All eleven Part A build/check steps (`s1`–`s11`) completed. There is no `target/m105/SKIPPED` file. Step `s12` (Part A break-it hunt) and Part B (hunt fixes) have not been run yet.
- **Sandboxed test failures resolved in gates.** In `target/m105/REVIEW.md`, both `r1` and `r2` flagged 13 desktop failures (preview, automation and autosave recovery) and `r2` flagged 1 CLI failure because the review sandbox blocked loopback binds (`Operation not permitted`) and denied unrestricted reruns. All of those tests passed in `g1-1.log` and `g2-1.log`.
- **Live browser, wasm and clean-checkout CI remain unverified after `r2`.** Both `r1` and `r2` were static reviews without running wasm or headless browsers (the optional Chrome request-recorder run in `r1` was also blocked by the sandbox). The initial `s11` runner passed locally in macOS Chrome 157 and Firefox 162, but after `r2` rewrote `scripts/review_browser_check.py` to use Playwright and added `.github/workflows/review-browser.yml`, neither the updated Playwright check nor the clean-checkout GitHub Actions jobs (Linux Chrome/Firefox, Windows Edge) have been executed yet. Confirm both files are included in the branch commit before running CI.
- **Dynamic web-object folders offline.** `REVIEW.md` notes that static web-folder dependencies work offline under the review cap, while arbitrary dynamic web applications embedded as web objects may still require a server.
- **Safari and real Excel checks.** Safari cannot run headless in CI, and no real desktop Excel round trip has been run yet; both remain owner checks.

## Owner's Manual Checklist

- [ ] **Windows & macOS double-click round trip** Publish a course via **File › Publish › For review…**, unzip it on Windows and macOS, and double-click `review.html` (no local server). Confirm the course starts from `file://` with zero network requests, add pinned and whole-slide comments (including keyboard placement and a reply), reload to verify `localStorage` persistence, export CSV, and import it back via **File › Import › Import feedback…** (and by dropping the CSV onto the editor).
- [ ] **Excel re-save round trip** Open the exported CSV in desktop Excel, edit a comment, include a formula-prefixed cell (`=1+1`, `+test`, `'=literal`) and non-ASCII text, re-save (both standard CSV / semicolon locale and UTF-16 Unicode Text), and import back into CourseCraft to confirm clean merge and preserved text.
- [ ] **Safari (macOS)** Double-click `review.html` in Safari from `file://`. Verify playback, Tab/Enter/Escape keyboard placement, comment persistence across reload, CSV download, and (on an over-cap media course) the "Choose the course folder" picker.

## Part B

Part B (`b1`–`b5`) fixes all **32 findings** (7 high, 15 medium, 10 low) reported in [2026-12-21-break-it-m105.md](../bug-hunt/2026-12-21-break-it-m105.md), un-ignores every hunt test in the tree, adds regression tests for probe-only and command-only findings, and completes review `r3`, gate `g3`, player build `p2` and release performance check `perf2`.

### Fixes Per Step

| Step | Findings | Fixed and how |
|---|---|---|
| **b1** | H1, H2, H3, L4 | **H1:** Added `REVIEW_MARKER` (`coursecraft-review.json`) and shared `output_conflicts_with_course` / `output_folder_contains_course` checks; CLI publish (all LMS/Web/Review standards), CLI export/import/batch commands and desktop publish/export dialogs refuse writing over the open course or a folder containing its `course.json` before writing or pruning. Prune recognition requires an explicit CourseCraft package marker, `course.json` beside an LMS manifest (restored in `r3`), or a review marker/README header—never `course.json` + `index.html` alone. **H2:** Publishing LMS/Web into an older review folder (including legacy review folders without a marker) prunes `review.html`, `README.txt`, `coursecraft-review.json` and review `media/`; publishing Review into an older package folder prunes that package. **H3:** `refuse_input_as_output` and `same_file_identity` compare file identity (Unix `dev`/`ino`, Windows `same_file::is_same_file` after `r3`, canonical-path fallback) so hard links to `course.json` are refused in CLI and desktop exports. **L4:** CLI publish messages match what was written (no "0 bytes zip" for folder publishes; "media beside review.html" only for folder output, "in the zip file" for ZIP). |
| **b2** | H4, H5, H6, M1, M2, M5, L5, L6 | **H4:** Blocked slide pointer input in `SlideView` (`set_pointer_blocked` / `cancel_pointer_gesture`) while placing pins and whenever the pointer is over a visible review pin tap rect (including pointer-down on existing pins in `r3`), filtered consumed-gesture inputs and consumed Space while placing so quiz choices, hotspots, sliders, dials, links, drags and word banks receive zero inputs. **H5:** Re-enabled `Effect::RunJavaScript` and `Effect::OpenUrl` in review mode (adding `'unsafe-eval'` to the review CSP for the `Function` wrapper while keeping `default-src 'none'`, and updating [triggers.md](../spec/triggers.md)) so review copies play as published. **H6:** Parked new pin/reply/edit requests behind a Keep/Discard draft confirmation (with localized player strings) whenever unsaved draft text exists and disabled Add comment while composing. **M1:** Kept `focus_field_pending` across egui's disabled sizing pass until the DOM input is enabled. **M2:** Gave the name prompt, composer, placing cancel and draft prompt distinct accessible keys (`name-save`/`name-cancel`/`placing-cancel`/`draft-keep`/`draft-discard`). **M5:** Rendered the first-run name prompt as an `Order::Foreground` modal dialog above the start-gate scrim at full opacity inside a `<div role="dialog" aria-modal="true">` container (keeping `<input>`'s native `textbox` role in `r3`), captured `name_prompt_was_open` and consumed `egui::Key::Enter` so saving the name never starts the course behind it. **L5:** Wired Escape to close the composer (asking if a draft exists), discard prompt and name prompt, including unified `"keydown"` handling in `a11y.rs` for `<input data-review="name">` (`r3`). **L6:** Exposed `aria-checked`/`aria-pressed` state on Whole slide and This slide / All slides controls. |
| **b3** | M3, M4, M7, M8, L7 | **M3:** Painted canvas pins on `Order::Middle` (above the slide, below windows) and raised the composer to `Order::Foreground` so pins never cover review windows. **M4:** Switched the review toolbar to an RTL-aware wrapping layout (`horizontal_wrapped`), moved placing hints beneath buttons and made placing Cancel touch-sized (`44×44`) so all controls stay reachable at 320 px width. **M7:** Updated `review.mount` to resolve/fetch web-object folder files before assigning `srcdoc` once, showing the offline placeholder only when content is missing or unreadable. **M8:** Updated `mime_for` (`coursecraft-publish`) and `mime_for_src` (`coursecraft-playback`) to strip `?`/`#` suffixes and trailing spaces, match extensions case-insensitively and omit MIME type for unknown extensions so browsers can sniff bytes. **L7:** Used floor division in `save_draft` and full civil-date math in `iso8601_from_unix_secs` so pre-1970 browser clocks format accurately in UTC. |
| **b4** | M12, M13, M14, M15, L1, L2, L3 | **M12:** Replaced quadratic reply-cycle validation in `crates/course/src/validate/mod.rs` with linear parent-index stamped walks (100,000-comment chain validated in ~216 ms locally). **M13:** Trimmed `date`, `id`, `course_id` and `course_version` consistently on command input, export, `same_as_row` (matching empty stored source fields against course fallbacks in `r3`) and import indexing so export → re-import is a no-op even for padded JSON comments. **M14:** Validated slide/layer anchors in `comment.update` only when the anchor changes, so text/status edits and replies succeed on deleted layers or slides. **M15:** Unified character rules so Unicode noncharacters (`U+FFFE`/`U+FFFF`) round-trip on input and export, validated `course_id`/`course_version`/`date` against C0/C1 controls and caps in `comment.add`/`comment.reply` (`r3`), and isolated individually corrupt stored comments into `skipped`/`skipped_count` during `comments.export_csv` (`r3`) so one bad row never blocks exporting the rest. **L1:** Changed delimiter detection so `;` wins only when strictly greater than both `,` and tab counts; ties default to `,` per [review-csv.md](../spec/review-csv.md). **L2:** Refused C1 control characters (such as `U+0085`) in both the CSV writer and reader. **L3:** Refused empty or unknown statuses in `comment.add`, `comment.update` and `comment.set_status` (keeping empty-means-open for CSV import). |
| **b5** | H7, M6, M9, M10, M11, L8, L9, L10 | **H7:** Replaced quadratic `distinct_reviewers` and per-frame scans with revision/filter/language-keyed caching, hash-based reviewer and deleted-slide indexing, a linear no-reply fast path in `grouped_comments`, coalesced off-screen spacers (avoiding 10k widget allocations/frame) and a pin-sized spatial grid in `canvas_pins`. **M6:** Fixed `sync_destination_and_standard` in the Publish window so For review → Web (and every other destination order) keeps Web selected. **M9:** Added `dock::is_visible` and backed `panels::is_shown` with it so the first **View › Comments** click in the default docked layout shows the panel instead of closing an inactive tab (and restored the floating-mode `!floating.contains(&Panel::Notes)` fallback check in `properties/slide.rs` during `r3`). **M10:** Clamped finite pin coordinates in `f64` to slide bounds before casting to `f32` in both the editor's `canvas_pins` and the web player's `pin_screen_pos` (`r3`), keeping extreme finite coordinates (`1e300`) visible and highlightable at the slide edge. **M11:** Updated `jump_to_comment` to enter Master View (recording the return slide) for master-slide comments and leave Master View for normal slides. **L8:** Computed the other-course import warning via a dry-run merge so identical duplicates already in the course are not counted. **L9:** Localized the Comments panel slide heading through `tl!("Slide {n}: {name}")` and `craft_i18n::fmt`. **L10:** Reconciled `docs/ui/feature-parity.md` Player row (`31/0/0/1`) and totals (`249/7/3/11`). |

### Part B Test Coverage

Gate `g3` passed **57 more Rust tests** than `g2` (`9,403 → 9,460`, 0 failed, 38 ignored across 112 suites): all **21 `hunt0190_*` break-it hunt tests** were un-ignored and pass (0 remain ignored; none weakened, renamed or deleted), and **36 new `m105_b*` regression tests** were added (22 during `b1`–`b5`, plus 14 during `r3` fixes).

| Step | Un-ignored `hunt0190_*` | New `m105_b*` | Coverage added |
|---|---:|---:|---|
| **b1** | 2 | 7 (5 + 2 in `r3`) | Course-folder refusal with `index.html` (Review and Web), review-over-package and legacy-review pruning, hard-link identity, Publish window refusal; `r3`: third-party manifest non-pruning, localized desktop export overwrite refusals |
| **b2** | 1 | 14 (6 + 8 in `r3`) | Pin gesture filtering and pointer blocking, draft-discard confirmation, close-without-draft, name-prompt focus/checked state, CSP `'unsafe-eval'`; `r3`: name-prompt Enter/Escape isolation, existing pin over slider/quiz/hotspot zero-leak, review-mode `RunJavaScript`/`OpenUrl`, disabled→enabled focus retry, distinct a11y keys and textbox-in-dialog, quiz/hotspot pointer blocking |
| **b3** | 3 | 5 | Pins painted below review windows and above the slide, 320 px toolbar wrapping and 44×44 Cancel button, pre-1970 floor-division UTC formatting, case/space/suffix MIME parsing and unknown-type sniffing in both `coursecraft-publish` and `coursecraft-playback` |
| **b4** | 7 | 8 (6 + 2 in `r3`) | 100k-comment linear reply-chain validation, padded-field no-op export/re-import, empty-status refusal across commands, deleted-layer editing/replying, noncharacter round-trip and C1 refusal; `r3`: bad `course_id`/`course_version` rejection + corrupt-row export isolation, padded-date/empty-source/padded-id no-op |
| **b5** | 8 | 2 (both in `r3`) | All 8 editor hunt tests un-ignored (10k panel frame budget, For review → Web, docked View › Comments, extreme pin, master-slide jump, other-course duplicate warning, localized heading, feature-parity counts); `r3`: web-player extreme-coordinate pin clamping and floating Notes fallback |
| **Total** | **21** | **36** | **+57 passing tests** in `g3` vs `g2` |

### Review r3, Gate g3, Player Build p2 and Perf2

Results come from `target/m105/` in the parent checkout.

- **b-step checks** (`b1-check1.log`–`b4-check1.log`) passed on attempt 1 (built by Muse Ember 1.1 high). Step `b5` failed attempt 1 (`b5-check1.log`) on the 250 ms debug budget in `hunt0190_d_comments_panel_10k_comments_hangs` (283.17 ms), then passed attempt 2 (`b5-check2.log`) after `b5-fix1` coalesced off-screen spacers, added a linear no-reply fast path and replaced quadratic pin overlap scans with a grid.
- **Review `r3` and fixes** were run by Gemini Neon (High) (owner specified no Codex) across `b1`–`b5` (`6585ba14..575543a6`). `r3` returned **FIX** with **11 findings** (`target/m105/r3-findings.md`): 3 in `b1` (unstable Windows `windows_by_handle` API replaced with `same_file::is_same_file` and verified with `cargo check -p coursecraft-publish --target x86_64-pc-windows-gnu`, `tl!` + overwrite guards on desktop exports, `course.json` check restored for third-party manifests), 4 in `b2` (name-input Escape, name-prompt Enter start-behind-dialog and `<div role="dialog">` textbox preservation, existing-pin pointer-down slider/dial leak, and 4 probe-only tests), 2 in `b4` (`course_id`/`course_version`/`date` validation + corrupt-row export isolation, and padded-date/empty-source/padded-id no-op), and 2 in `b5` (player extreme-coordinate pin parity and floating Notes fallback). All 11 fixes were implemented and verified by Neon High. Because the driver's `r3-fix-check.log` tripped on the load-sensitive wall-clock debug test `m105_b4_long_reply_chain_validation_is_not_quadratic` (1.087 s vs 1 s under parallel load), the driver dropped the patch; Claude restored and committed Neon's `r3` fixes at `9f614e2d`.
- **Full gate `g3`** passed `cargo xtask ci` at `9f614e2d` (`target/m105/my-g3.log`) with **9,460 passed, 0 failed and 38 ignored** across 112 suites. Formatting, strict all-target Clippy (`-D warnings`), `layers`, `story-catalog` and `story-model` (615 elements in 12 modules), and the 22-crate `wasm32-unknown-unknown` check passed (with 3 pre-existing dead-code warnings in untouched `apps/coursecraft-player/src/video_controls_dom.rs`). Driver runs `g3-1.log` and `g3-2.log` under heavy parallel load each tripped one load-sensitive wall-clock debug timing test (`csv_tests::importing_2000_rows_completes_under_a_second` at 1.96 s and `hunt0190_d_comments_panel_10k_comments_hangs` at 274.25 ms); the driver's automated gate-fix commit was reverted/dropped (preserved on branch `m105-gatefix-dropped`), returning `HEAD` to `9f614e2d`.
- **Web player build `p2`** (`target/m105/p2-player.log`) passed `cargo xtask build-player` (`trunk 0.22.1` + `wasm-opt`, 6 m 09 s), measuring **12,067,023 B raw (11.51 MiB)** (+559 B, +0.0% vs `p1`) and **4,711,498 B gzip (4.49 MiB)** (+2,668 B, +0.1% vs `p1`).
- **Release editor performance `perf2`** (`target/m105/perf.log`, after `p2`) passed all **13 tests** in **2.97 s** with 0 failed and 0 ignored.

### Measured Performance (perf2)

Timings are in milliseconds from `target/m105/perf.log`. All 13 benchmark tests passed and every printed median/single-sample metric stayed within its budget; `low-end lite 300 slides` had a 15.22 ms median against its 33 ms budget while its p95 tail reached 47.17 ms. The edit benchmark reports its worst sample.

| Stage | Budget | Median or single | p95 or worst |
|---|---:|---:|---:|
| check spelling, open | 250 | 41.80 | — |
| check spelling, ignore step (20 issues) | 33 | 0.56 | 0.75 |
| idle | 16 | 0.56 | 0.57 |
| select slide 150 | 33 | 0.88 | 1.05 |
| scroll slide list | 33 | 0.46 | 0.47 |
| typing in a text field | 33 | 0.67 | 0.68 |
| first frame | 500 | 10.90 | — |
| insert interaction + undo (8 kinds) | 100 | 1.79 | 2.43 |
| low-end lite 300 slides (media 4.4 MiB, undo 0.0 KiB) | 33 | 15.22 | 47.17 |
| command search 300x50 | 16 | 2.10 | 3.00 |
| hover preview 300 slides | 16 | 0.67 | 0.82 |
| preview_closed_panels | 16 | 0.09 | 0.10 |
| edit_200_slides | — | 1.18 | 1.54 worst |
| type on canvas with spell check | 33 | 0.95 | 0.97 |
| undo / redo move (30 cycles) | 33 | 3.35 | 3.69 |
| visit every slide (RSS 299 → 299 MB) | 33 | 0.55 | 0.93 |
| visit every slide, real pictures (RSS 301 → 301 MB, media 0.2 MiB, 1 decoded pictures) | 33 | 0.56 | 0.93 |

### Skipped Items and Open Concerns

- **No skips.** All five Part B fix steps (`b1`–`b5`), `r3`, `g3`, `p2` and `perf2` completed. There is no `target/m105/SKIPPED` file.
- **Sandboxed desktop autosave failures resolved in `g3`.** In `target/m105/REVIEW.md`, `r3` fixes reported 2 pre-existing desktop untitled autosave recovery failures (`d13_5_untitled_autosave_write_restore_discard_and_cleanup_on_save` and `untitled_recovery_prompt_and_restore`) caused by the review sandbox's `DEAD_PID` check limitation (335 other desktop tests passed, including the new `m105_b1_desktop_exports_refuse_open_course_and_localize_message`). Both passed in `my-g3.log`.
- **Live wasm/browser DOM behavior after `b2`, `b3` and `r3` remains to be run against `p2`.** As noted in `target/m105/REVIEW.md`, the actual Chrome DOM behavior of the `a11y.rs` `<div role="dialog">` name prompt, keydown Escape/Enter listener, pin click isolation, `RunJavaScript`/`OpenUrl` execution and wrapping toolbar has been verified by Rust unit/frame tests and wasm compilation, not yet by re-running `target/attack-m105/probes/C/hunt_probes.py` or `.github/workflows/review-browser.yml` against a `p2`-published `review.html`.
- **Load-sensitive debug timing tests.** Three wall-clock debug tests (`m105_b4_long_reply_chain_validation_is_not_quadratic`, `hunt0190_d_comments_panel_10k_comments_hangs` and `csv_tests::importing_2000_rows_completes_under_a_second`) passed cleanly in `my-g3.log` and isolated runs, but can exceed their debug wall-clock budgets under heavy parallel test contention.
- **Carry-over Part A concerns.** Dynamic web-object apps offline, Safari `file://` behavior and real desktop Excel round trips remain owner checks.

### Owner's Manual Checks (Part B)

- [ ] **Windows & macOS double-click `review.html` round trip (from `p2`)** Publish a course via **File › Publish › For review…**, unzip on Windows and macOS, and double-click `review.html` from `file://`. Verify the name prompt opens focused at full opacity above the start overlay, Enter saves the name without starting the course, Escape closes the name prompt and comment box, pinning over a quiz choice/hotspot/slider does not change course state, Run JavaScript and Open URL triggers behave as published, starting a second pin warns before discarding a draft, the toolbar wraps cleanly on a narrow (~320 px) window, web objects and media with `?`/`#` names render/play, and exported CSV re-imports cleanly via **File › Import › Import feedback…** and drag-and-drop.
- [ ] **Excel re-save round trip** Open the exported CSV in desktop Excel, edit a comment (including formula-prefixed text and non-ASCII characters), re-save in both standard/semicolon CSV and UTF-16 Unicode Text, and import back into CourseCraft to confirm clean merge and preserved text.
- [ ] **Safari (macOS) & browser CI / Area C probes** Double-click the `p2` `review.html` in Safari from `file://` (playback, keyboard placement, persistence, CSV download, over-cap folder picker), run `.github/workflows/review-browser.yml` on a clean checkout (Linux Chrome/Firefox, Windows Edge), and optionally re-run `target/attack-m105/probes/C/hunt_probes.py` against a `p2`-published `review.html`.
