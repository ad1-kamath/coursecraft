# M88 T3 report: slide layouts, editor and import

Branch `m88-t3`, on top of T1 (model, play, drawing, `master.add_layout`, `master.duplicate_layout`,
`master.update {hide_master_graphics}`).

## What was built

- **Masters panel** (`crates/ui-egui/src/slides.rs`): `master_panel_rows` lists each top-level master
  followed by its layouts (any stored order; a master with an invalid layout link is a top-level row,
  so every entry shows once). A layout row is indented with a narrower 16:9 thumbnail; its thumbnail
  draws the parent underneath (the compose path already did that for a master that names a parent).
  The row's ⋯ menu has Rename, Insert layout (master), Duplicate layout (layout) and Delete. The
  delete dialog counts slides on the master and on its layouts.
- **Slide Master ribbon**: Insert Layout (`master.add_layout`, under the selected master, or under
  the master of the selected layout; selects the new layout), new Duplicate Layout
  (`master.duplicate_layout`, disabled on a master), Rename and Delete already worked on layouts,
  Hide Background Graphics in Master View is the selected layout's own flag
  (`master.update {hide_master_graphics}`; disabled on a master with the reason).
- **Normal view**: `New Slide ▾` gets a "Master layouts" section; the slide right-click menu gets
  "Apply layout ▸"; the Home and Course Map ribbon "Apply Layout ▾" buttons are wired. All three use
  `layout_groups` / `show_layout_choices` (a master without layouts is one entry; a master with
  layouts is a heading, "Master", then each layout). Apply acts on all selected slides
  (`slide.set_master`, one undo step). Slide inspector's master combo now lists layouts indented and
  names a closed choice "Master › Layout".
- **New command `slide.add_with_layout {layout, after?, scene?}`**: new slide whose master is the
  given master or layout, with the chain's title placeholder (layout first) filled with the slide
  title, in one undo step. Registered, in `commands`, golden lock updated (248 commands, table length
  35_069), D5.1 undo table has it. Documented in `docs/automation.md` and `docs/cli.md`.
- **Canvas placeholder hints**: new `Course::slide_placeholders(slide)` (placeholders of the masters
  that draw under the slide, a layout's replacing its parent's of the same id, nothing when the slide
  hides master graphics). The dashed hints, the click-to-fill hit test and the open content-choice
  check all use it, so they read the layout and then the parent (T1 left this open).
- **Thumbnail cache fix**: the fingerprint now covers the whole master chain (and a layout's hide
  flag), and the single-slide fast path no longer skips a slide whose layout's parent was edited.
- **PowerPoint import** (`crates/pptx/src/master_chain.rs`, wired in `lib.rs`): the non-placeholder
  shapes of each used slide master and slide layout are imported once. Each used master becomes a
  course master (`masterN`), each used layout a layout under it (`layoutN`, titled from the layout's
  `cSld name`), and `slide.master` names the layout (or the master for a slide with no layout). A
  layout with `showMasterSp="0"` sets the layout's hide flag; a slide's `showMasterSp="0"` keeps the
  existing `hide_master_graphics`. Object ids are prefixed (`mN_`, `lN_`, connector glue too) so a
  master, its layout and the slides never share an id (a shared id means "fills/overrides" in the
  model). A layout and master that draw nothing link to nothing, so decks without shared shapes import
  as before. Font tokens and slide-links in master and layout objects are resolved like slides'.
- Docs: `docs/ui/feature-parity.md` (rows "Apply layout; reset slide to layout" and "Slide masters and
  layouts" to ✅; summary Structure 19/0/0/0, Total 216/24/5/12, recounted), `docs/ui/ribbon.md`,
  `docs/ui/contextual-tabs.md`, `docs/ui/shell-panels-dialogs.md`, `docs/pptx-import.md`,
  `docs/formats/story/importer.md`, CHANGELOG.

## Choices made

- `.story` import is **left as today** (one flat course master per layout used). The notes do
  describe the layout link, but the importer's per-slide scene-jump copies and layers that draw
  another layout's objects depend on the merged master; the flat form draws and plays the same as a
  parent plus layout. Noted in `docs/formats/story/importer.md`.
- PowerPoint: placeholders on layouts and masters are not imported as CourseCraft placeholders (they
  were not before either; each slide keeps its own filled objects, positioned from the layout). Master
  and layout backgrounds stay folded into each slide's background as before. Animation `timing` on
  master or layout shapes is not imported (as before).
- A master/layout is built the first time any slide uses it, with that slide's theme palette, even if
  that slide hides master graphics (the flag is kept, the link is kept).
- New Slide ▾ and Apply Layout offer the master itself too ("Master" entry) because a plain master was
  already assignable through the inspector.
- Hide Background Graphics in Master View reuses the ribbon control rather than adding a checkbox
  elsewhere.
- **Intended fidelity change in PowerPoint import:** a slide with `showMasterSp="0"` used to still get
  its layout's shapes copied in (only the master's were skipped); it now hides both, which is what
  PowerPoint's Hide Background Graphics does. Shared parts are built with the theme plus the master's
  and layout's colour maps only, never a slide's `clrMapOvr` (known limit: a slide with its own colour
  override draws shared master shapes in the deck's normal colours).
- The slide right-click menu also has "New slide with layout ▸" (`slide.add_with_layout` after that
  slide); `slide.add_with_layout` picks the title from `Course::slide_placeholders`, so a layout that
  hides its master's graphics never fills the hidden parent title.
- Timeline scrubbing on the canvas animates master objects of a slide's direct master only
  (`timeline_animated_items` takes one master): for a slide on a layout, parent and layout objects
  show at rest while scrubbing. Play and preview (the logic crate) are unaffected. Left out as the
  narrowest option.

## Tests added

- `crates/pptx/src/m88_layout_tests.rs` (4): layouts under a master, shared layout, unused layout not
  imported, unique ids, no validation issues; layout and slide hide flags; empty parts link to nothing;
  master without layout. Three older tests changed on purpose
  (`a13_5_master_and_layout_inheritance_cascade`, `show_master_sp_zero_maps_to_hide_master_graphics`,
  `pptx_animation_target_id_does_not_leak_to_master_shapes`): master shapes now live on the master.
- `crates/ui-egui/src/m88_t3_tests.rs` (12): panel rows, groups, panel drawing, Insert Layout (one
  undo step), Duplicate Layout availability and run, layout hide flag, Apply Layout to a selection and
  availability, canvas hints and click-to-fill through layout and parent (and a hiding layout), new
  slide with a layout, delete dialog counting through layouts, thumbnail following the parent master.
- `crates/engine/src/m88_layout_tests.rs` (+3): `slide.add_with_layout` (parent title, layout title,
  plain master, undo, unknown layout).

## Files changed (main)

`crates/course/src/lib.rs`, `crates/engine/src/commands/{mod,slide}.rs`, engine tests and golden lock,
`crates/pptx/src/{lib,master_chain,text}.rs`, pptx tests, `crates/ui-egui/src/{slides,lib,command_search}.rs`,
`crates/ui-egui/src/canvas/{overlays,hit_test}.rs`, `crates/ui-egui/src/properties/slide.rs`,
`crates/ui-egui/src/ribbon/{spec,mod}.rs`, docs and CHANGELOG as listed.

## Left out

- `.story` layout-to-master mapping (see choices); CourseCraft placeholders from PowerPoint layouts;
  animated scrubbing of layout objects in the authoring timeline; per-layout "Master View" bookkeeping
  beyond the panel (no drag-reorder of layouts).

## Gate

`cargo xtask ci` passed (fmt, clippy -D warnings, workspace tests, layers) on the final tree.
