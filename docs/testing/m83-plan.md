# M83 plan: pictures and buttons (M40 without media) + bullets and numbering (M70)

Owner go: 2026-12-08 ("implement M40 and M70, apart from the media one; don't wait for my go").
Left out on purpose: the audio/video editor, compression, video in a new window, webcam (M40 media).

Base: `main` at 994f2e97 (0.9.0). Branch `m83`; each step on its own branch `m83<x>` from `m83`, in
its own worktree `target/wt-m83<x>` with its own `CARGO_TARGET_DIR=target/ct-m83<x>`. Nothing is
pushed. Opus plans and reviews; Sonnet builds.

## Rules for every step
- Golden rules in `AGENTS.md`: no unwrap/expect/panic in non-test code, hostile numbers capped,
  everything is a command (`coursecraft-engine`), one runtime (`coursecraft-logic`), wasm-clean L0–L5.
- Every user-facing string through `tl!`. Plain, short UK English.
- Runtime changes update `docs/spec/triggers.md`; model changes update `docs/spec/course-model.md`;
  ribbon changes update `docs/ui/ribbon.md` or `contextual-tabs.md` and the rows of
  `docs/ui/feature-parity.md`. **Do not edit the feature-parity Summary counts** (Opus recounts at
  merge). A CHANGELOG line under `## Unreleased` in plain words.
- Clean-room: same capability, our own look, names and order. No other product's names, icons,
  strings or layouts. Check `docs/patents/` (watch list) when a step touches it. No brand shapes.
- Tests for every behaviour (fails without the change). `cargo xtask ci` passes before each commit.
- Commit trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`, email
  `134202607+ad1-kamath@users.noreply.github.com`.
- macOS build env: `source ~/.cargo/env; export SDKROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX27.2.sdk`.

## A1 — Picture adjustments and wiring (track A)
Design: `docs/superpowers/specs/2026-12-08-picture-styles-design.md`.
1. Model: `Image.adjust` (`PictureAdjust {brightness, contrast, recolor}`), validation, course-model.md.
2. Render: CPU pixel pass at decode in `coursecraft-render` `media.rs`; the texture cache key adds the
   adjustment (quantised, e.g. to 1 %), so the pixels are made once, not per frame. wasm-safe (no
   rayon, no fs). Works for raster, SVG and animated frames, or documents what it skips.
3. Command `image.set_style` (all style fields, `null` clears, one undo step); `docs/cli.md`.
4. Ribbon: Brightness / Contrast / Recolour split buttons (preset grids and "Options…" to the Format
   panel, which gets the sliders); **Picture Shape** gallery (sets existing `Image.shape`);
   **Picture Border** and **Picture Effects** wired to existing `outline` / `shadow` / `glow`
   (reflection and soft edge entries arrive in A2). Reset Picture also clears `adjust`.
5. Tests: model round-trip, caps, pixel maths (brightness/contrast/greyscale/sepia/washout/duotone on
   a 2×2 image), cache key, command undo, ribbon enabled state.

## A2 — Reflection, soft edges, change shape (track A, after A1)
1. Model: `Image.reflection`, `Image.soft_edge`.
2. Render: reflection = mirrored mesh below the picture with per-vertex alpha fade (start opacity →
   0 over `size`), `gap`, optional blur; soft edge = feathered alpha at the picture's edge (same
   technique as `paint_feathered_rect`; for non-rectangular shapes use the mask path), editor and
   player identical.
3. Ribbon: Picture Effects menu gains Reflection and Soft Edges presets. **Change Shape** (Shape
   Format) keeps fill, outline, effects, text and size (command `shape.change_kind`).
4. Reset Picture clears these too. Tests.

## A3 — Designer frames and the Picture Styles gallery (track A, after A2)
1. Model: `Image.frame` (`PictureFrame {kind, color, accent, thickness}`), the 18 `FrameKind`s.
2. Render: `frame_content_rect()` (one function) and a painter per frame, from the design table.
   Crop mode, hit-test, focus ring and alt-text placeholder use the content rect. Seeded shapes
   (torn paper, blob) use a stable hash of the object id.
3. Gallery: Picture Styles large split with **Designer** and **Classic** rows (Classic = primitive
   combinations only), tiles drawn by the renderer with a procedural sample picture, hover preview,
   "Frame colour", "Accent colour", "Thickness", "Remove style".
4. Tests: content rect at odd aspect ratios and tiny sizes (never below 40 %), each frame paints
   without panics with rotation/flip/dim, seeded shapes stable, gallery applies one undo step.

## A4 — PowerPoint picture import (track A, after A3)
Map `a:blip` → `a:lum bright/contrast`, `a:grayscl`, `a:duotone`; `a:effectLst` → `softEdge`,
`reflection`, `glow`, `outerShdw` (already); picture `prstGeom` → `Image.shape`; `ln` → `outline`.
`scene3d`/`sp3d` → one import report row. Tests with small hand-written XML fixtures (our own).

## B — Bullets and numbering (track B, parallel with A)
Design (approved): `docs/superpowers/specs/2026-12-03-bullets-and-numbering-design.md`, including its
"Rules settled" section. Build all of it except the `.story` mapping (waits for a sample):
model fields, render (`bullet_scale`, icon bullets, symbol-font fallback, `margin_left`/`indent`),
bundled Unicode symbol font subset (Noto Sans Symbols 2, OFL; ATTRIBUTION and font README; call it a
Unicode symbol font, never a match for any commercial font), symbol table built from Unicode data
with a test that every mapped character exists in the bundled font, `text.set_paragraphs` fields,
Bullets ▾ gallery (ToggleSplit), Numbering formats, Bullets and Numbering window, Symbol window
bullet mode, icon picker bullet mode, bullets visible while editing text, PowerPoint `buFont`
/`buSzPct`/`marL`/`indent`/more `buAutoNum`. Split into commits per part.

## C — Zoom picture, button icons, button sets (track C, after A1 is merged into m83)
1. **Zoom picture**: `Image.zoomable: bool`. Player: clicking (or Enter/Space on) a zoomable picture
   opens an overlay with the picture enlarged to fit 90 % of the stage, dimmed backdrop, close button,
   Esc closes, focus moves into it and returns after; screen readers announce it as a dialog. A
   zoomable picture is a focus stop and shows a zoom cursor. Runtime in `coursecraft-logic`
   (state + effect), drawn by the shared renderer; triggers.md section. Ribbon "Zoom Picture" toggle.
2. **Button icons**: `Button.icon: Option<ButtonIcon {name, style, path, even_odd, position:
   left|right|top|only, color}>`; render beside the label; icon picker "button" mode; ribbon Button
   Tools gallery, align, colour, remove; states can override the icon colour only.
3. **Button sets** (radio behaviour): `Object.button_set: Option<String>` (not `group`, which is the
   editor's grouping). When an object in a set becomes `selected` by the built-in click rule, every
   other object in the same set on the same slide/layer returns to `normal`; clicking the selected one
   keeps it selected. Interaction with authoring groups (triggers.md "Built-in states after a click")
   written out; saved progress keeps states as today. Ribbon/inspector field "Button set".
4. Tests and triggers.md for 1 and 3.

## Merge and finish (Opus)
Merge order: B and A1 → m83, then C, A2, A3, A4. Recount feature-parity Summary, update roadmap
(M40 rows, M70 bullets, new M83 section). Full gate in a fresh target dir, a web-editor visual pass of
the frame gallery and framed pictures (one round), report `docs/testing/m83-report.md`.
