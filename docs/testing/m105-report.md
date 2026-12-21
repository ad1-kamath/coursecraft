# M105 Review and Comments Report (Part A)

**Milestone** M105 Part A implementation (steps `s1`–`s11`) is built, reviewed and gated. Step `s12` (the Part A break-it hunt) and Part B (hunt fixes) remain open, so M105 stays planned in `docs/roadmap.md` ahead of release with M107 in CourseCraft 0.19.0.  
**Scope** Steps `s1`–`s11` of the [M105 plan](m105-plan.md) deliver offline course review without a server: patent and clean-room guardrails, the CSV exchange format, course-model comments and engine commands, self-contained `review.html` publishing, accessible reviewer mode in the web player, multi-file feedback import, the Comments panel, canvas pins and timeline marks, CLI and MCP support, and cross-browser CI plus a sample review round.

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
