# M83a3 plan: finish the designer frames and gallery, then PowerPoint picture import

Handed to the Neon chain on 2026-12-08 because the Claude weekly limit is nearly used up. Branch
`m83a3` (this worktree). Nothing is pushed or merged into `m83`/`main`: Opus merges later.

Read first: `AGENTS.md`, `docs/testing/m83-plan.md` ("Rules for every step", steps A3 and A4) and
`docs/superpowers/specs/2026-12-08-picture-styles-design.md` (frames table, geometry rule, Editor).
Already done on this branch: `Image.frame` model, `image.set_style {frame}`, 18 frame painters and
`frame_content_rect` (commit 6d8c3ff8). Commit e975ec90 is unfinished gallery work and **may not
build**. Rules: no unwrap/expect/panic in non-test code, hostile numbers capped, every UI string via
`tl!`, own names (clean-room), feature-parity rows only (not the Summary counts), CHANGELOG line
under `## Unreleased`, `cargo xtask ci` passes before each commit.

## Step 1: make it build and finish the gallery
- Fix the build errors left in e975ec90 (private fields and similar).
- Picture Styles large split (`picture_fmt.styles`, `crates/ui-egui/src/ribbon/spec.rs`,
  `crates/ui-egui/src/picture_gallery.rs`): **Designer** row (18 frames) and **Classic** row (8–12
  combinations of existing primitives only: outline, shape, shadow, glow, reflection, soft edge).
  Tiles drawn by the renderer with the procedural sample picture. Click applies one undo step.
  Menu ends with Frame colour, Accent colour, Thickness, Remove style. Reset Picture clears `frame`.
- Crop mode, hit-testing, focus ring and alt-text placeholder use `frame_content_rect`.
- Tests: gallery click is one undo step; Classic tiles set only primitives; Reset clears frame.

## Step 2: frame look fixes (owner review of the contact sheet)
1. `tape_corners`: real paper tape, ~0.28m × 0.09m, translucent warm off-white lightly tinted with
   the accent (45–55 % alpha), zig-zag torn ends, crossing the corners, faint shadow.
2. `photo_stack`: back prints clearly visible (−4° and +3°, offsets so both peek out on two sides),
   each with its own soft shadow.
3. `gradient_ring`: a centred circle of the smaller side, not an ellipse.
4. `browser_window`: title bar ~0.075m, dots and address pill sized to it.
5. `neon`: visible wide soft accent glow and a bright inner line.
6. `soft_card`: the long soft shadow clearly present but subtle.
7. **Bug:** soft edge (`crates/render/src/paint/picture_fx.rs`) shows saw-tooth jaggies along the
   left and bottom edges on a rounded/framed picture. Find and fix the cause; add a pixel test that
   alpha along an edge row changes smoothly (no saw-tooth).
Keep the look of the other frames. Tests: every frame kind paints with rotation/flip/dim/hostile
sizes without panics; content rect ≥ 40 % at tiny sizes; seeded shapes stable.
Render a contact sheet of all frames and the Classic row to `target/m83-frames-sheet.png` (not
committed) with the offscreen renderer the tests use.

## Step 3: PowerPoint picture import (A4)
In `crates/pptx` (pictures, `p:pic`): `a:blip` children `a:lum bright/contrast` → `adjust`
brightness/contrast, `a:grayscl` → greyscale, `a:duotone` → duotone (first colour); `a:effectLst`
`softEdge rad` → `soft_edge`, `reflection` → `reflection` (size from `endPos`, opacity from `stA`,
gap from `dist`, blur from `blurRad`), `glow` → glow, `outerShdw` as today; picture `prstGeom` →
`Image.shape`; `a:ln` → `outline`. `scene3d`/`sp3d` → one import-report row ("3D picture effect
left out"). EMU and per-mille conversions capped. Tests with small hand-written XML fixtures.

Docs for all steps: course-model.md, contextual-tabs.md, feature-parity rows, docs/cli.md where
commands change, `docs/formats/` notes for the PowerPoint mapping if such a page exists.
