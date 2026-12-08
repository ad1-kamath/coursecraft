# M83 report: pictures, buttons, and bullets and numbering

Date: 2026-12-08. Plan: `docs/testing/m83-plan.md`. Picture styles design:
`docs/superpowers/specs/2026-12-08-picture-styles-design.md`. Bullets design:
`docs/superpowers/specs/2026-12-03-bullets-and-numbering-design.md`.

## What was built

### Track A1–A4: Pictures and shapes
- **A1 (Picture adjustments and wiring):** `Image.adjust` (`PictureAdjust { brightness, contrast,
  recolor }`) with validation caps; cached CPU pixel pass at decode in `coursecraft-render`
  (`media.rs`, wasm-safe); `image.set_style` engine command with undo; Picture Tools › Brightness,
  Contrast, Recolour, Picture Shape, Picture Border, Picture Effects, Reset Picture, and Format
  inspector sliders.
- **A2 (Reflection, soft edges, change shape):** `Image.reflection` and `Image.soft_edge` in the
  model and renderer (mirrored mesh with alpha fade, feathered edge on rects and shape masks);
  Picture Effects presets; Shape Format › Change Shape (`shape.change_kind`), keeping fill,
  outline, effects, text, and size.
- **A3 (Designer frames and Picture Styles gallery):** `Image.frame` (`PictureFrame` with 18
  `FrameKind`s) and `frame_content_rect()` shared by rendering, crop mode, hit-testing, focus
  ring, and alt-text placeholders; Picture Styles gallery with Designer and Classic rows, frame
  colour, accent colour, thickness, and hover preview; soft-edge jaggies fix and six frame look
  fixes (merged from `m83a3`).
- **A4 (PowerPoint picture import):** `a:blip` adjustments (`lum`, `grayscl`, `duotone`),
  `a:effectLst` (`softEdge`, `reflection`, `glow`, `outerShdw`), picture `prstGeom` shapes, `ln`
  outlines, and a single import report row for `scene3d`/`sp3d`.

### Track B: Bullets and numbering
- `Paragraph` model fields (`bullet_scale`, symbol-font and icon bullets, `margin_left`, `indent`,
  16 `number_scheme`s, `start_at`).
- Bundled Unicode symbol font (Noto Sans Symbols 2, OFL) with symbol table and glyph coverage
  test.
- `text.set_paragraphs` command, Bullets ▾ gallery, Bullets and Numbering dialog, symbol and icon
  bullet pickers, live bullets while editing, and PowerPoint `buFont`/`buSzPct`/`marL`/`indent`/
  `buAutoNum` import.

### Track C: Zoom picture, button icons, button sets
- **Zoom picture:** `Image.zoomable` in `coursecraft-course`, runtime overlay state and effects in
  `coursecraft-logic` (`docs/spec/triggers.md` › Zoom picture), shared renderer overlay (90 % of
  stage, dimmed backdrop, × close button, Escape/backdrop close, focus trap, `role="dialog"`
  announcement), and Picture Tools › Zoom Picture toggle.
- **Button icons:** `Button.icon` (`ButtonIcon { name, style, path, even_odd, position, color }`),
  `button.set_icon` command, icon picker button mode, Button Tools › Button Icons ribbon group,
  and Format inspector › Icon section (the icon follows the label's colour unless `color` is set;
  button states do not restyle it).
- **Button sets:** `Object.button_set` radio behaviour in `coursecraft-logic` (selecting one
  member clears others in the same set on the slide/layer) and Format inspector › Button set
  field.

## Left out on purpose
- **M40 media items:** audio/video editor beyond trim, compression setting, show video in a new
  window, and record webcam.
- **3D picture effects:** bevels and 3D rotation (`scene3d`/`sp3d` reported on PowerPoint import).
- **`.story` bullet mapping:** waits for a sample.
- **State overrides on new M83 picture style fields and button icons:** `adjust`, `reflection`,
  `soft_edge`, `frame`, and `Button.icon` remain object-level (states already override
  `image_shape`, `crop`, `outline`, `shadow`, and `glow`).

## Measured test counts

Observed `cargo test -p <crate> -j 4 -- <filter>` runs (all passed, 0 failed; some tests match more
than one filter, such as `m83b_bullet_*` or `m83c_zoom_*`):

| Crate | `m83` | `picture_style` | `shaped_picture` | `bullet` | `frame` | `zoom` | `button_icon` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `coursecraft-course` | 27 | 0 | 0 | 8 | 14 | 2 | 2 |
| `coursecraft-logic` | 19 | 0 | 0 | 0 | 3 | 13 | 0 |
| `coursecraft-engine` | 25 | 7 | 0 | 6 | 22 | 3 | 2 |
| `coursecraft-render` | 55 | 0 | 7 | 13 | 158 | 9 | 4 |
| `coursecraft-pptx` | 9 | 0 | 0 | 5 | 2 | 0 | 0 |
| `coursecraft-ui-egui` | 10 | 18 | 0 | 9 | 52 | 19 | 1 |
