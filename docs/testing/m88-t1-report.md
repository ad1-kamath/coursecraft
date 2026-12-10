# M88 T1 report: slide layouts inside masters (model, runtime, drawing)

Branch `m88-t1`. Gate: `cargo xtask ci` passes (fmt, clippy -D warnings, tests, layers).

## What was built

- **Model helpers** (`crates/course/src/lib.rs`): `Course::layout_parent`, `is_layout`, `layouts_of`,
  `master_chain` (parent then layout), `slide_masters` / `slide_masters_with` (chain with the hide
  flags applied), `master_layers` (chain with a per-master "hidden" flag). One level only; a missing
  parent, a deeper chain, a self-link or a cycle gives "no parent", so nothing loops.
  `slide_background` and `slide_background_fill(_with_master)` follow slide, layout, parent, theme
  (a fill wins at each level; a colour at a level hides the fills below it, as a slide colour does).
- **Validation**: warning at `/masters/<i>/master` for any non-layout link; warning when a layout
  and its parent share an object or group id; the master-video-cue check walks the whole chain.
- **Play** (`masters_play.rs`): `for_play` applies the layout, then its parent (parent triggers first,
  parent objects at the very bottom, ids renamed for the later copy). `Slide::master_triggers_kept`
  takes the hidden flag per master (the old `master_triggers_kept_on_slide` delegates).
  `Course::kept_master_triggers` / `slide_submits_results` follow the chain.
- **Logic**: `sample_master_object(_parts)`, `sample_master_group` and the wake clock look through
  the chain (layout first).
- **Render**: authoring and play draw parent, layout, slide; access nodes, hit/click checks, and the
  override background follow the chain. Preview override keeps its meaning.
- **Engine commands** (registered, in `commands`, golden lock updated): `master.add_layout`,
  `master.duplicate_layout`; `master.update` now takes optional `preserve` and `hide_master_graphics`
  (the latter only on a layout; `preserve` still required when `hide_master_graphics` is absent);
  `master.delete` also deletes layouts (and anything chained below) and clears slides using them;
  `slide.set_master` already accepted a layout id; `slide.fill_placeholder` and
  `slide.reset_to_master` look in the layout first, then the parent; placeholder and new-object ids
  avoid the whole parent/layout/slide family (`master_link_ids`).
- Docs: `docs/spec/course-model.md`, `docs/spec/triggers.md`, `docs/automation.md`, `docs/cli.md`,
  `docs/ui/feature-parity.md` (rows 63 and 64 text only, status unchanged until T3), CHANGELOG
  (new "## Unreleased").

## Choices made

- "Check first" items: `master.update` had no `title` support (only `preserve`), so I did not add
  one; layout titles are set by `add_layout`/`duplicate_layout`. The layout hide flag is set through
  `master.update {hide_master_graphics}` (the slide `hide_master_graphics` setter only works on
  scene/bank slides).
- Same-id objects in layout and parent are only a validation warning; animation sampling by id looks
  in the layout first (the narrowest option; making every sampler take a master id would change
  public signatures).
- Layouts are inserted right after their parent family in `masters`; a copy goes right after its
  original. Publish media and XLIFF needed no change because layouts are ordinary entries in
  `masters`; only the strings label reads `Layout "name"`.
- `master.delete_unused` unchanged: an unused layout counts as unused, a used layout keeps its parent.

## Tests added

- `crates/course/src/model/masters_layout_tests.rs` (15): chain, deep/cycle/self/missing without
  panic plus warnings, draw/trigger order in `for_play`, id clash renaming, hide flags (layout and
  slide), trigger filtering, background and fill fallback, unused masters, strings and media.
- `crates/logic/src/m88_layout_tests.rs` (4): sampling and clicks through a layout, hide flags.
- `crates/render/src/m88_layout_tests.rs` (4): authoring and play draw order, hide flags, background.
- `crates/engine/src/m88_layout_tests.rs` (10): add (id/title/undo), refusals, set_master, delete
  with undo, duplicate, update flag, placeholder fill and reset through the chain.
- Golden lock: count 247, table length 34_746, hash 4_072_497_561_335_817_807; command count in
  `registry_labels_and_menu_leaves_use_sentence_case` 247; D5.1 undo table has both commands.

## Left out (T3)

Masters panel, New Slide menu, ribbon, canvas placeholder hints through a layout (the editor's
"unfilled placeholder" hint still reads the slide's direct master only), and PowerPoint import.
