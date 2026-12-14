# M92: The controls M91 left disabled

M91 (`docs/testing/m91-report.md`, "Controls intentionally kept disabled") left six controls
drawn disabled. Owner decision (2026-12-14): build all of them now; M91 and M92 ship together
as the full release 0.13.0.

Implementer: the Neon kit. Neon writes the step briefs, Hydrogen implements each step, Neon
reviews each step and fixes its findings. Worktree `target/wt-m92`, branch `m92` (from `main`,
which already has M91). Claude only orchestrates: it checks progress, verifies the result,
merges into `main` and pushes. No release or tag without the owner. Keep a step small enough to
review (one model change, or one panel, per step).

Rules for every task:
- Model first: a new field gets a default, is omitted when it has the default, rejects unknown
  fields and clamps hostile values on load (`docs/spec/course-model.md` updated). Old courses
  open unchanged and look and play exactly the same.
- Runtime behaviour lives only in `coursecraft-logic`, and every runtime change updates
  `docs/spec/triggers.md` in the same commit. The editor preview, the desktop player and the web
  player must behave the same (one runtime, one renderer).
- Every edit is an engine command with an id (`coursecraft-engine`), undoable as one step, listed
  by `coursecraft-cli commands` and documented in `docs/cli.md`. Prefer extending an existing
  command (`object.set_media`, `table.*`) over adding a new one. UIs only dispatch.
- UI follows `docs/ui/`: update `ribbon.md` / `contextual-tabs.md` / `panels.md` and
  `feature-parity.md` (rows and summary counts) in the same commit. Every user-facing string
  through `tl!`. A control that becomes live loses its "not supported yet" tooltip. Controls must
  stay reachable at 1280×720, 1366×768 and 1536×864 (anything cut off must be inside a scroll
  area); extend the existing laptop-size harness tests of the Media and Table panels.
- Accessibility: new player controls are reachable by keyboard, have an accessible name, and the
  web player's DOM mirror carries them. The Accessibility panel's contrast check follows any new
  table look exactly as the renderer draws it (`check_table_contrast` matches `compose.rs`).
- Clean-room: match the capability of commercial tools, never their look, layout, names or
  wording. Read the patent watch list in `docs/contributing.md` before each task and say in the
  task report that it was checked.
- Never crash (no unwrap/expect/panic in non-test code), never break wasm for L0–L5. Input-derived
  numbers are hostile.
- CHANGELOG `## Unreleased` gets one plain line per user-visible change (it already holds M91's
  lines; add to it, don't start a new section).
- `cargo xtask ci` passes at the end of every step.

## T1 Ribbon Volume buttons

`Video Tools › Video Options › Volume` and `Audio Tools › Audio Options › Audio Volume`
(`crates/ui-egui/src/ribbon/spec.rs`, `NotYet(WIRING_MEDIA)`; `docs/ui/contextual-tabs.md`
rows marked ⛔).

1. Wire both as split buttons: the main part toggles mute-for-this-object (volume 0 ↔ the last
   non-zero volume, or 100% if none is known); the menu offers a short list of levels (for
   example 0%, 25%, 50%, 75%, 100%) with the current one checked, and a last item that opens the
   Media panel at the Video or Audio section. Each choice dispatches `object.set_media
   {volume}` as one undo step. The icon reflects the level (muted, low, high).
2. Disabled with the usual reason when the object is locked or in Edit-State mode, like the
   other media buttons.
3. Docs: `contextual-tabs.md` rows ✅, `feature-parity.md` updated.
4. Tests: each level sets the volume and undoes in one step; the main part mutes and restores the
   previous volume; the button is disabled on a locked object.

## T2 Per-picture compression

`Media › Picture › Compression` is drawn disabled (`crates/ui-egui/src/media_panel.rs`). Audio
and video already have a per-object `compression: Option<MediaCompression>` that
`crates/publish/src/transcode.rs` honours.

1. **Model:** `compression: Option<MediaCompression>` on `Image` (omitted when unset = follow the
   course's Output quality), same values and wording as audio and video.
2. **Publish:** a picture's override is honoured the way audio and video overrides are: when the
   same file is used by several pictures, the highest-quality override wins (reuse
   `higher_compression`); `Original` copies the file untouched. The package size estimate
   (`estimate_package`) counts it. Works for every publish target and the export paths that
   transcode pictures.
3. **Editor:** the Compression row in the Media panel's Picture section becomes a live menu
   ("Course setting", Original, High, Standard, Light) dispatching `object.set_media` (or the
   picture equivalent) `{compression}`; the Picture Tools contextual tab gets the same control if
   the spec already plans one there.
4. Tests: round trip and default omission; publish with an override vs. without gives the
   expected encode for a picture; two pictures sharing a file take the higher override; undo.

## T3 Table style options: total row, first column, last column, banded columns

`Table › Style` in the Table panel draws four disabled checkboxes
(`crates/ui-egui/src/table_panel.rs`). The table model has `header_row` and `banded_rows`.

1. **Model:** on `Table`: `total_row`, `first_column`, `last_column`, `banded_columns`, each a
   bool, default false and omitted when false (same as `banded_rows`).
2. **Render:** each preset gets a look for them, built from its existing header and band looks
   (never copied from another tool): the first and last column take the header's emphasis (bold
   text, and the header's fill or rule where the preset has one); the total row is the last row,
   with bold text and a rule above it (or the header fill on the dark presets); banded columns
   alternate the band tint by column and compose with banded rows. A cell's own fill, border or
   text colour still wins over the style, as today. Same in the editor canvas, thumbnails, both
   players and exports.
3. **Contrast:** `check_table_contrast` follows the new looks exactly.
4. **Engine:** extend the existing table style command (the one that sets `banded_rows`) with the
   four flags, one undo step each.
5. **Editor:** the four checkboxes in the Table panel go live; the Table Tools contextual tab's
   style options (if `contextual-tabs.md` lists them) too.
6. **PowerPoint import:** map `a:tblPr` `firstCol`, `lastCol`, `lastRow` and `bandCol` to the four
   flags (with `firstRow`/`bandRow` as today).
7. Tests: round trip and defaults; each flag changes the right cells' look for at least a light and
   a dark preset; a cell's own fill still wins; banded rows + columns compose; contrast check
   agrees with the renderer; PPTX import of all four; undo.

## T4 Per-video player controls

`Media › Video › Player controls` is drawn disabled. Today a video has no control bar: a click on
it toggles play and pause (`docs/spec/triggers.md`, "Clicking a video").

1. **Model:** on `Video`: `controls` with values `none` (default, today's behaviour, omitted),
   `on_hover` and `always`.
2. **Runtime (spec first in `triggers.md`):** the bar is player chrome drawn over the bottom of
   the video's frame: play/pause, a seek bar with elapsed and total time (of the kept clip), and a
   mute toggle for this video. Play and pause go through the existing `play_media` /
   `pause_media` rules (so a held cue, trim and the author's click trigger behave as today). A
   seek moves the video only, never the slide timeline; it is clamped to the kept clip; cues
   crossed by a forward seek are marked fired without firing (as `player_seek` does) and a
   backward seek re-arms the cues after the new position; a seek to the very end fires
   `media_ends` exactly once. The per-video mute multiplies with the object's volume, fades, the
   player volume and the learner's mute. `on_hover` shows the bar while the pointer is over the
   video or a bar control has keyboard focus, and while the video is paused; `always` always
   shows it. The bar's controls join the focus order right after the video and are reachable by
   keyboard (Space/Enter on play/pause and mute, arrow keys on the seek bar); the web player's DOM
   mirror carries them with accessible names. Its strings are player chrome strings (editable and
   translatable like the other ones in `Text labels`).
3. **Render and players:** one implementation in `coursecraft-render` used by the editor preview
   and the desktop player; the web player draws the same bar (the HTML video element must not show
   its own native controls). The bar follows the player's colours and scales with the slide.
   Hostile sizes (a tiny video) must not panic: below a minimum width the bar drops the time text,
   then the mute button.
4. **Editor:** the Player controls row in the Media panel's Video section becomes a live menu
   (None, On hover, Always) dispatching `object.set_media {controls}`; the canvas shows the bar
   faintly when it is set to Always so authors see the space it takes.
5. Tests: model round trip; play/pause from the bar matches a click; a seek inside a trimmed clip
   clamps and handles cues (forward and backward) and a seek to the end fires `media_ends` once;
   mute composes with volume and fades; keyboard reachability and DOM mirror names; the bar on a
   40×30 video does not panic; preview and web player agree.

## Done when

- All four tasks built, each with its report (`docs/testing/m92-t<N>-report.md`), Neon's review
  findings fixed, `cargo xtask ci` green on the branch, the web player builds.
- `feature-parity.md`, `contextual-tabs.md` and `panels.md` updated with summary counts; no control
  from M91's "kept disabled" list is still disabled.
- `docs/testing/m92-report.md` sums up what was built, the tests, the gate results and anything
  the owner must decide, plus the owner's manual checklist.
