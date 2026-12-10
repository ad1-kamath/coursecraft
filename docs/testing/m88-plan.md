# M88: Open pieces of M38, M40 and M41

Planned on 2026-12-10 after the 0.10.0 release. Closes the parity rows still marked for M38, M40
and M41 that the owner picked: slide layouts inside masters (M41), close project, the scene combo
with mouse-wheel switching and slide-flow arrows (M38), reflection and soft edges on shapes, 3-D
effects, button borders and selection groups (M40).

Implementer: Muse Ember via OpenCode, one task per worktree (`target/wt-m88-tN`, own
`CARGO_TARGET_DIR`). Opus spot-checks each task and merges; Neon reviews the whole milestone at
the end; Ember fixes the findings.

Clean-room: match the capability only, with CourseCraft's own names, presets and look. Patent
watch list: nothing here touches it (layout inheritance, 3-D projection of a flat picture,
radio-style button sets and flow arrows are long-standing, generic techniques).

Every task touches the registry golden lock, the parity summary counts and CHANGELOG: those are
redone at merge (lock recomputed by running the test, rows recounted, CHANGELOG lines united).

Waves (two tasks at a time, disk permitting; a run is stopped under about 15 GB free):

1. T1 layouts model and runtime, T2 shell (close project, scene combo, flow arrows)
2. T3 layouts editor and import (needs T1), T4 shape reflection and soft edges
3. T5 3-D effects (after T4, shares the effect plumbing), T6 button borders and selection groups
4. T7 caption style (author defaults and learner size control)

## T1 Slide layouts inside masters: model, runtime and drawing

Today a master is one `Slide` in `Course.masters`; a slide names it in `Slide.master`. A master's
own `master` link is already followed by `Course::unused_master_ids` but nothing draws it.

- A **layout** is a master whose `master` names another master (its parent). One level only: a
  layout's parent must be a top-level master (no `master` of its own). A deeper chain, a cycle or
  a missing parent is a validation **warning** on `/masters/<i>/master` (files that load today
  must keep loading), and resolution follows at most one step so a hostile file cannot loop.
  Neither importer writes master-to-master links today (`.story` flattens layout and master into
  one master, PowerPoint flattens onto slides), so no existing course draws parent objects twice.
- A slide may use a top-level master or a layout. Drawing order under the slide: parent master
  objects, then layout objects. Background: slide, else layout, else parent master, else theme.
- `hide_master_graphics` on a **layout** hides its parent's objects on that layout (and on the
  slides using it); on a slide it hides both layout and parent objects.
- Placeholders: a slide fills placeholders of its layout, and of the parent when the layout does
  not cover that id. `slide.reset_to_master` resets against the layout first, then the parent.
- Play (`Course::for_play`, `crates/course/src/model/masters_play.rs`): playing objects and
  triggers come from both the parent and the layout (parent first), with the existing rules.
- Engine commands (one undo step each, registered, in `coursecraft-cli commands`, golden lock
  updated): `master.add_layout {master, title?, id?}` returns `{id}` (a new layout under a
  top-level master, inheriting nothing but the link); `master.update` accepts `title` for
  layouts as today; `master.delete` of a top-level master also deletes its layouts, moving
  slides that used them to no master (undo restores); `master.duplicate_layout {layout}`.
  `slide.set_master` accepts a layout id.
- Renderer (`crates/render/src/compose.rs` master drawing, `access.rs`), thumbnails, offscreen,
  publish media collection and XLIFF (`master/{id}/...`, layouts included) follow the chain.
- Docs: `docs/spec/course-model.md` (Slide masters and templates), `docs/spec/triggers.md` (play
  rules for layouts), CHANGELOG.
- Tests: draw order, background fallback, hide flag on layout and slide, placeholder fill and
  reset through a layout, for_play with triggers on both levels, deep chain and cycle rejected
  without panic, delete master removes layouts and undo restores.

## T2 Shell: close project, scene combo, flow arrows

- **Close project** (File page, and Ctrl+W on the main window when no dialog has focus, if
  Ctrl+W is free; check first). Check whether the editor has a no-project state. If it always
  holds a course, build the narrow version: the save prompt, then an empty untitled course with
  the File page Start section shown, rather than threading `Option<Course>` through every panel.
  asks to save unsaved changes (Save, Don't Save, Cancel, the same dialog Quit uses), then shows
  the File page Start section with no project. Every panel and ribbon copes with no project
  (disabled, not crashing). Parity row "Close project (without quitting)".
- **Scene combo** at the top of the Scenes/slides panel (`crates/ui-egui/src/slides.rs`): lists
  the scenes; choosing one scrolls the list to that scene and selects its first slide. With the
  pointer over the combo, the mouse wheel steps to the previous/next scene (one step per wheel
  notch, clamped at the ends). Parity rows "Scenes panel with scene combo" and "Scene combo:
  mouse wheel switches scenes".
- **Slide-flow arrows** in the slide list: for each slide, the slides its triggers can send the
  learner to (`jump_to_slide`, next/previous with branching, layer buttons that jump, question
  feedback Go to), leaving out a plain move to the adjacent next slide (or every slide would get
  one), drawn as thin arrows in the list's left gutter between thumbnails in the same
  scene; a target in another scene, or a scene or URL target, shows a small link icon at the end
  with a tooltip naming the target. A View toggle "Flow arrows" (on by default, saved in prefs).
  Computation is a pure, tested function over the course (no egui), capped so a hostile course
  with thousands of jumps draws at most a bounded number of arrows. Parity row "Slide-flow arrows
  in the Scenes panel".
- Docs: `docs/ui/shell-panels-dialogs.md` rows, `docs/ui/feature-parity.md` rows and counts,
  `docs/ui/ribbon.md` if a ribbon control changes, CHANGELOG. All strings through `tl!`.

## T3 Slide layouts: editor and import (after T1)

- Master View: the masters panel shows layouts indented under their master; Slide Master ribbon
  **Insert Layout**, Rename, Delete, Duplicate Layout and Preserve act on the selected layout;
  the layout's Hide Background Graphics checkbox; the master thumbnail draws its own objects, a
  layout thumbnail draws the parent under it.
- Normal view: **New Slide ▾** and the slide right-click menu offer the layouts grouped by
  master (Apply Layout ▸ the same), and new slides from a layout fill its title placeholder as
  today's masters do. Course Map Reset and Reset slide follow the layout.
- PowerPoint import (`crates/pptx/src/master_layout.rs`): each used slide layout becomes a
  layout under its slide master (today they are flattened). Keep current output for files where
  that changes nothing visible; update fidelity tests that change on purpose.
- `.story` masters import (`crates/story/src/import/masters.rs`): if the notes describe a layout
  link, map it; otherwise leave as today and note it.
- Docs: parity rows "Apply layout; reset slide to layout" and "Slide masters and layouts" to ✅,
  `docs/ui/ribbon.md` / `contextual-tabs.md` for the Slide Master controls, counts, CHANGELOG.

## T4 Reflection and soft edges on shapes

Pictures already have them (`image.set_style {reflection, soft_edge}`, renderer in M83).

- Shapes (and text boxes with a fill, and buttons) get the same `reflection` and `soft_edge`
  settings, reusing the picture types and drawing code; one command path (extend the existing
  style command for shapes or add `object.set_effects`; pick the narrowest, document it).
- Drawing Tools › Format › Shape Effects ▾ › Reflection and Soft Edges presets and the Format
  inspector rows; reset clears them; hit-testing stays the frame; Lite performance mode keeps the
  picture behaviour (whatever pictures do there).
- Import: PowerPoint `a:reflection` and `a:softEdge` on shapes; `.story` if its notes cover it.
- Docs: course-model, parity row "Reflection, soft edges" to ✅, ribbon status, CHANGELOG.

## T5 3-D effects for pictures and shapes (after T4)

- Model: `effect_3d` on pictures and shapes (omitted when unset): `rot_x`, `rot_y` (degrees,
  clamped to ±80), `perspective` (0 = orthographic, up to a sane bound), `depth` (px, 0..=200),
  `depth_color`, `bevel` (none or a few CourseCraft-named profiles with width and height).
  Hostile input clamps on deserialize; non-finite maps to none.
- Renderer: the object's drawn content is projected with the rotation and perspective as a
  subdivided textured grid (about 8×8 cells; egui textures map affinely, so a two-triangle quad
  kinks along its diagonal), or per-vertex projection for tessellated shapes; it stays
  wasm-clean (the web player shares it); depth draws side faces in `depth_color` shaded by angle; bevel
  shades the edge band. Lite performance mode and any backend that cannot do it draw it flat.
  Hit-testing stays the unrotated frame (document it). Native and web players and thumbnails
  share the renderer.
- UI: Picture Tools › Picture Effects ▾ › 3-D Rotation and Bevel presets (own names), the same
  under Drawing Tools › Shape Effects; Format inspector 3-D section with the numbers; reset
  picture / reset shape clear it.
- Import: PowerPoint `a:scene3d` / `a:sp3d` (camera rotation, bevel, extrusion) best effort.
- Docs: course-model, M40 and M60 notes, parity rows, ribbon status, CHANGELOG.

## T6 Button borders, button states check, selection groups

- **Button border**: buttons get an outline (colour, width, dash, reusing the shape outline
  type), editable per state like the fill, from Button Tools › Format › Button Outline ▾ and the
  Format inspector; publish and both players draw it. Parity row "Button styles, fill, border,
  effects" to ✅ if nothing else is missing.
- **Button states**: check that the built-in states (normal, hover, down, selected, visited,
  disabled) each draw, switch and reset as `docs/spec/triggers.md` says; add the missing tests
  and fix gaps. Parity row "Built-in states for every input" to ✅ when done.
- **Selection Group ▸** on the canvas object right-click menu and in Button Tools: Create new
  from the selection (asks for a name, sets `button_set` on each selected button-like object),
  Add to ▸ existing sets, Remove from set. Wraps `object.update {button_set}` in one undo step.
  Parity row "Selection groups" to ✅; `docs/ui/shell-panels-dialogs.md` row.
- Docs and CHANGELOG as usual; all strings through `tl!`.

## T7 Caption style: author defaults and a learner size control (added 2026-12-10, tester request)

Today the caption look is fixed: web video captions are 7.5 % of the video height clamped to
11–28 px (`crates/playback/src/lib.rs`, `create_caption_element` and the layout pass), and audio
captions and Preview/desktop video captions use the body size scaled to the slide
(`crates/render/src/player_frame.rs`, `draw_caption`). Small videos give tiny text and the 28 px
cap keeps captions small on a large display.

- **Author defaults** (Course settings › Player, saved in the course, omitted when default):
  caption font (installed or embedded course fonts, else the player font), size as a share of
  the displayed slide height (not the video's), text colour, background colour and its opacity,
  position (bottom or top). Hostile values clamp on deserialize. One engine command (or the
  existing course/player settings command) in one undo step. Raise the default so captions read
  well on a laptop.
- **Learner control in the player**: the captions (CC) control gets a small menu with Caption
  size (Small, Medium, Large, Extra large — multipliers on the author size, about 0.75×, 1×,
  1.5×, 2×) and Background (author default, solid, none). The choice is the learner's own: kept
  in browser storage for the web player (per course id) and in the native player's prefs, never
  sent to the LMS. Keyboard reachable, read by screen readers, labels through the player's
  editable chrome strings (`CHROME_STRINGS` / Course settings › Text labels).
- **One look everywhere**: the web DOM caption box, the frame-drawn captions (audio, Preview,
  desktop player) and Preview in browser all read the same resolved style (a pure, tested
  function: author style × learner choice × displayed slide height → font px, colours, box), so
  captions grow with the display without a fixed cap (only a sane upper bound).
- Docs: `docs/spec/triggers.md` (captions section), course-model, parity row for captions and
  player settings, `docs/ui/` for the Course settings controls, CHANGELOG.
