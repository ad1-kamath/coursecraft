# M71–M73 plan: gaps from the 0.8.5 gap review (handoff brief)

Source: `docs/testing/gap-review-0.8.5.md` (Neon review of 0.8.5, 2026-12-03). Cross-checked on
2026-12-04 against M69 (open review items) and M70 (PR #24, owner feedback fixes), both released in
**0.8.6**.

Milestone numbers: M69 = open review items, M70 = PR #24. This plan is **M71–M73**.

## 0. Base and ground rules

- **Base:** `main` at `v0.8.6` (`0c59af68`). Run `git pull` first.
- Line numbers below come from the gap review (0.8.5) and were re-checked on 0.8.6 where noted.
  **Re-find every pointer before editing**, because M69 and M70 moved code in `ui-egui`.
- **Font sizes:** since M70, font sizes show in points by default (a Points/Pixels preference). Any
  inspector or ribbon change that shows a font size must use `editor.ui.prefs.text_unit`
  (`crates/ui-egui/src/text_units.rs`), never raw pixels.
- Project rules (`AGENTS.md`, `CLAUDE.md`):
  - no `unwrap`/`expect`/`panic!` outside tests;
  - every editing action is an engine command;
  - play-time behaviour only in `coursecraft-logic`;
  - every user-facing string goes through `tl!`;
  - runtime changes update `docs/spec/triggers.md`;
  - UI changes update `docs/ui/ribbon.md` or `contextual-tabs.md` **and** `docs/ui/feature-parity.md` (with its summary counts) in the same commit;
  - keep wasm building for L0–L5;
  - clean-room: match capabilities, never copy another product's look or wording.
- Gate per step: `cargo xtask ci`, plus
  `cargo clippy -p coursecraft-player --target wasm32-unknown-unknown --no-deps -- -D warnings`.
- One commit per step (`M71 S3: …`). Write changelog lines to `docs/testing/m71-changelog.md`; the lead merges them into `CHANGELOG.md`.
- **Out of scope:** code signing and notarisation, real-LMS certification, `.story` import, and the items M69 deferred (S13, S16, S17, P9, S14 item 45).

## 1. What 0.8.6 already covers (do not redo)

| Gap | After 0.8.6 | Note |
|---|---|---|
| N11 time units | **Done (by owner decision)** | All durations now in seconds. The owner chose to keep time positions (object Start/End, video cues, trigger times) in ms. Not planned. |
| N08 inspector at 260 px | **Partly** | M69 S12 fixed URL errors, Trim, Opacity/Volume, Web Source, Timer rows. Still open: `x₂` clipped, Alt squeezed by Suggest, `ID` above `Name`. Kept in M71 S4. |
| N12 Start screen | **Partly** | M69 S11 restyled File-page rows (disabled ink, hover/pressed). The duplicate `Blank` card and the disabled Close/Version History items remain. Kept in M71 S6. |
| N01 dark checkboxes | **Not fixed** | M69 S1 changed palette colours only. `widgets.inactive.bg_stroke` is still `Stroke::NONE` (`crates/render/src/design.rs:650`). |
| G07 greyed-out ribbon | **Not fixed** | Still 20 `NotYet(WIRING_*)` controls in `crates/ui-egui/src/ribbon/spec.rs`. |

M70 (PR #24: jingle, shadow blur, font size unit, motion path fields, bullets, floating-timeline
shortcuts, timeline seek) fixed **no** gap-review item. Everything else in the gap review is still open on 0.8.6
(re-checked: `design.rs` inactive `bg_stroke` still NONE, `dialog.rs` pivot unchanged, 20 `NotYet(WIRING_*)`,
`DRAWER_WIDTH` still 320, no `StateExtraKind::Icon`).

## 2. M71: first-hour polish (7 steps)

Goal: remove every visual bug and greyed-out-but-built control a new author meets in the first 30 minutes.

**S1. Dark-mode checkboxes and radios (N01), dialog centring (N02)**
- `crates/render/src/design.rs` (`inactive` visuals, about line 646, and `raised_widget_visuals`): give unchecked checkbox and radio rings a visible border, at least 3:1 against `panel` and `raised` (WCAG 1.4.11). Don't make every button outlined: scope the stroke to checkbox/radio, or check that plain buttons still look right.
- `crates/ui-egui/src/dialog.rs:188-196`: `pivot(CENTER_CENTER)` + `default_pos(area.center())` puts windows bottom-right. Compute a centred top-left from the known width and default size (see `command_search.rs` around 1073), or re-centre once on the first frame with a real size.
- Test: a snapshot or unit check that a dialog's rect centre is within a few px of the area centre.

**S2. Home ribbon at 1440 px (N03), zoom pill over dialogs (N04)**
- `crates/ui-egui/src/ribbon/mod.rs` (overflow collapses the rightmost group first): at 1440×900, Preview / Player / Publish must stay visible. Collapse Drawing or Clipboard first, or tighten group padding.
- `crates/ui-egui/src/canvas/mod.rs` (`canvas_zoom_hud` Area, about line 1167): the HUD must not paint over `egui::Window` dialogs. Lower its order, or draw it inside the canvas panel's UI.
- Test: `snapshot-editor --blank` at 1440 width shows a Preview button. Snapshot with `--window validation` shows no HUD over the dialog.

**S3. Player drawer tabs (N05), start screen without a cover (N06)**
- `crates/render/src/player_frame.rs:37` (`DRAWER_WIDTH` 320) and `draw_tab_row` (about 3560): size tabs to their labels, or widen the drawer when 4 tabs show. Menu / Resources / Glossary / Transcript must fit in English with no ellipsis. Check that German strings degrade gracefully.
- `draw_start_gate` (about 2954): with no cover image, render slide 1 in its settled state (entrances done) behind the Play overlay, or draw a clean title card from course title and theme. Never a half-built slide.
- These are runtime/player changes: update `docs/spec/triggers.md` if start-gate behaviour is specified there. Keep wasm green.

**S4. Inspector and settings polish (N08 rest, N09, N10, A10)**
- N08: `crates/ui-egui/src/properties/mod.rs` (ID row, about 4584) puts `Name` first and moves `ID` to an advanced footer. `properties/shape_text.rs` (style toggles, about 2187): all 6 toggles, `x₂` included, fit at 260 px. `properties/inputs.rs` (about 594): Alt is full width, with Suggest below.
- N09: Audio and Video in the Format inspector (`properties/mod.rs`, about 5586 and 5662) still use a raw `Src` TextEdit. Show a read-only filename, `Replace audio…` / `Replace video…` and `From project…`, matching the Image inspector (`properties/media.rs`, about 145).
- N10: Course Settings (`course_settings.rs:623-635`, `tab_width` 600) wraps `Resources` onto a second row. Widen it or use a left rail. Give Glossary its own tab, or make `resources_ui.rs:95` stop nesting it in a collapsed header.
- A10 (Aurélie): on a question slide with nothing selected, show the question's properties instead of an empty Format tab, and give the bottom Question panel more room.

**S5. Wire the 20 `WIRING_*` ribbon controls (G07), Check Course on the ribbon (G08)**
- `crates/ui-egui/src/ribbon/spec.rs`, every `NotYet(WIRING_*)`:
  - Apply Layout (705, 1065)
  - Quick Styles (971)
  - Question Banks (1047, 1657)
  - Hyperlink (1465)
  - Background Styles (1992, 3547)
  - Picture Border / Effects (2900, 2907)
  - Video Volume / Editor / Play / Controls (2969–3017)
  - Audio Volume / Editor (3069, 3076)
  - Question Feedback / Results / Score / Attempts (3375–3413)
- Each one dispatches to the existing command, or opens the existing inspector section or panel. **No new engine behaviour.**
- G08: add Check Course (validate + accessibility, the same window as the status-bar chip) to the ribbon, e.g. on a Review or Publish group.
- Fix the doc drift the review found: `docs/ui/ribbon.md` and `contextual-tabs.md` already claim several of these are ✅. Make the docs match the code, and update the `feature-parity.md` counts.
- If this is too big for one step, split it into S5a (Home/Insert/Design) and S5b (contextual tabs).

**S6. Shell and first-run (G16, N07, N12 rest, N14)**
- G16: wire `File › Close` and `Help › About`.
- N12: remove the `Blank` template card (`welcome.rs`, about 438), since `New blank course` already does it. Make disabled File-sidebar items readable on teal.
- N07: a new blank course shows `0 errors, 1 warning` (no LMS result). Either default to a completion rule (e.g. Slides viewed), or hold that warning until Publish or a second slide. This is a validation/publish default: say which in the changelog.
- N14: in `scripts/package-macos.sh` (Info.plist), add `CFBundleDocumentTypes` and `UTExportedTypeDeclarations` for `.ccraft`. Also make `apps/coursecraft` handle the macOS open-file event if winit doesn't pass it as an argument.

**S7. Clean samples (N15)**
- `examples/healthy-habits/course.json`: add the video description and the q7 hotspot screen-reader labels, so that `coursecraft-cli a11y-check` reports 0 warnings.
- `examples/rich-states/course.json:41`: `media/` prefix bug. Normalise the sample, **and** make bare-JSON loading strip an optional `media/` prefix consistently (`apps/coursecraft-cli/src/lib.rs`, about 980, and the desktop sibling-media loader).
- Every `examples/*` must validate with 0 errors and 0 a11y warnings. Add that as a test.

## 3. M72: learner player and compliance (6 steps)

**S1. Resume mode (G17).** Add `Always / Prompt / Never` to player settings, the model, Course Settings, the LMS bridge and web resume. The learner prompt must be keyboard- and screen-reader-accessible. Spec in `triggers.md` first.

**S2. Player text labels editor (G18).** Add a Course Settings tab to search, edit and reset `course.strings` (player chrome strings), with language presets. Engine command plus UI.

**S3. In-app captions editor (G24).** Create, edit and retime cues synced to audio/video playback, and import/export `.vtt`.

**S4. Preview devices (G20).** Desktop / Tablet / Phone frames (portrait and landscape), Replay slide/scene/course, and Edit Slide from Preview.

**S5. SCORM 1.2 suspend_data compression (G03).** `crates/lms/src/bridge.rs` (about 978) still skips saving past 4,096 chars. Add deflate + base64url as a `cc3:` (or flagged `cc2:`) form when the plain one doesn't fit. Keep old payloads readable. Spec plus round-trip tests.

**S6. Compressed narration (G23).** `record_narration.rs` saves raw WAV. Offer a compressed codec that's available in pure Rust. Check the licence and the patent watch list first (Opus is the safe default).

## 4. M73: interactions, reuse, onboarding (6 steps)

**S1. Icons in object states (N13, Noé #3).** Add `StateExtraKind::Icon` (`crates/course/src/model/objects.rs`, about 3277), sharing the renderer with `ObjectKind::Icon`. Allow `Insert › Icons` in Edit State (`ribbon/mod.rs`, about 357 and 366), and route formatting to the selected extra.

**S2. Standalone hotspot (G10) and selection groups (G11).** Hotspot object (rectangle, oval, freeform), wired at `spec.rs` about 1503. Mutually exclusive button sets in the model, logic and UI.

**S3. Clipboard keeps interactive groups (G13), import slides from `.ccraft` (N17).** Add `groups` to `clipboard.rs`. Add `File › Import › Slides from CourseCraft project…` with a thumbnail picker, bringing media, fonts and variables in one undo step.

**S4. Numeric question and convert to custom question (G21).**

**S5. Reading order in Focus Order (N16).** List non-decorative text and pictures too, with a decorative toggle. The player reads them in that order.

**S6. User guide (G31) and EU spelling dictionaries (G27).** A plain-language getting-started guide behind `Help › Guide` (not the GitHub dev docs). Bundle permissively licensed fr/de/es/it/pt/nl dictionaries.

## 5. Parked (not planned)

G01 real-LMS certification, G02 Windows hand QA, G04 real screen-reader QA, G14 icons inside buttons, G15 master layouts and placeholders, N18 publish scope and player presets, and the remaining "Still open" G items (G22, G28, G30 macOS part) until the owner asks.

## 6. Done means

- Each milestone: every step gated and reviewed, docs and parity counts updated, changelog lines collected.
- `snapshot-editor` / `snapshot-player` before and after shots for every visual fix (N01–N06, N08–N10, N12), saved next to the report.
- Report: `docs/testing/m71-report.md` (and M72/M73), listing what passed, what was cut and why.
