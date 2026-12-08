# Picture styles and frames (M83)

Owner brief (2026-12-08): picture styles must open PowerPoint pictures faithfully, but the ready-made
looks in other tools are dull. CourseCraft adds its own frames that people actually want to use.

## Two layers

1. **Compatibility: primitives.** A `.pptx` never stores a style *name*. Each picture style is saved
   as plain parts: border (`a:ln`), picture shape (`a:prstGeom`), effects (`a:effectLst`: outer
   shadow, glow, soft edge, reflection) and 3D (`a:scene3d`, `a:sp3d`). CourseCraft has, or gets in
   this milestone, the same primitives on a picture: `outline`, `shape`, `shadow`, `glow`, plus new
   `reflection`, `soft_edge` and `adjust` (brightness, contrast, recolour). The PowerPoint importer
   maps each part. Bevels and 3D rotation are not drawn: one import report row ("3D picture effect
   left out").
   The **Classic** row of the gallery is a set of tiles built only from these primitives (white
   border, thick black mat, soft-edge rectangle, rounded with reflection, oval with soft edge, drop
   shadow, centre shadow, double line, ...). Our own names and order; no other product's names,
   icons or layout (clean-room).
2. **Designer frames: a new `frame` field.** Drawn procedurally as vectors by `coursecraft-render`,
   so the editor, the web player and publish all look the same and no image assets are added (wasm
   size). Colours come from the course theme (`theme.accent`, background and text colours) unless the
   author picks one, so a frame matches the course.

## Model (additive, `#[serde(default, skip_serializing_if)]`)

On `ObjectKind::Image`:

| Field | Type | Meaning |
|---|---|---|
| `adjust` | `Option<PictureAdjust>` | `brightness` −1..=1, `contrast` −1..=1, `recolor`: `none` / `greyscale` / `sepia` / `washout` / `duotone {color}` |
| `reflection` | `Option<Reflection>` | `size` 0.05..=1 (part of the height mirrored), `opacity` 0..=1 (start), `gap` 0..=200 px, `blur` 0..=50 px |
| `soft_edge` | `Option<f32>` | feather width in slide px, 0..=200 |
| `frame` | `Option<PictureFrame>` | `{ kind: FrameKind, color: Option<Color>, accent: Option<Color>, thickness: f32 = 1.0 (0.25..=3) }` |

Validation caps every number (hostile input). States do **not** override these fields in this
milestone (written in `course-model.md`); a state's own picture keeps the base object's style.

## Geometry rule (one function)

`frame_content_rect(kind, rect, thickness) -> Rect` in `coursecraft-render`. Decorations sit
**inside** the object's frame; the picture is drawn into the content rect. Crop mode, hit-testing,
the focus ring, alt-text placeholder and the picture's own shape mask all use the content rect. Only
shadows, reflection and the small tape overhang may draw outside the frame.

## Designer frames (first set: 18)

All sizes are fractions of `m = min(width, height)` times `thickness`, so a frame scales cleanly.
`A` = accent (theme accent unless set), `C` = frame colour (default given per frame).

| Kind | Look | Drawing |
|---|---|---|
| `instant_photo` | white instant-print card, deep bottom margin for a caption feel | card `C`=#FFFFFF; inset 0.05m sides/top, 0.18m bottom; soft shadow 0.03m |
| `gallery_mat` | museum mat: thin dark moulding, wide off-white mat, fine inner line | outer 0.02m `C`=#2B2B2B, mat 0.09m #F6F3EE, inner hairline 1px #CFC8BD |
| `tape_corners` | photo stuck on with two strips of translucent tape | picture with 0.015m white edge; two tape bands A@55% alpha, 0.28m long, rotated ±38° over top-left and top-right corners, slightly torn ends (zig-zag) |
| `photo_stack` | a small pile of prints | two white cards behind, rotated −4° and +3°, offset; front card white edge 0.03m; soft shadows |
| `offset_block` | flat modern: solid colour block offset behind | block `A`, offset (0.06m, 0.06m), picture inset so block stays inside frame |
| `gradient_ring` | round avatar with a colour ring and a gap | circle mask; ring 0.035m with linear gradient A → A rotated 40° hue; 0.02m white gap |
| `sticker` | die-cut sticker: thick white outline following the picture shape, small shadow | outline 0.04m white around the shape mask (works with any `shape`), shadow 0.015m |
| `browser_window` | generic browser window for software screenshots | rounded 0.02m; title bar 0.075m #ECEEF1 with three dots (#E5675F, #F1BE4F, #61C454) and an address pill; thin border |
| `laptop` | generic laptop | dark bezel 0.04m rounded, camera dot, trapezoid base 0.06m below with a notch; no brand marks |
| `phone` | generic phone | rounded body radius 0.12m, bezel 0.035m `C`=#1C1C1E, small speaker slit; portrait or landscape follows the frame |
| `film_strip` | 35mm film | black bands 0.12m top and bottom with evenly spaced rounded sprocket holes |
| `stamp` | postage stamp | white border 0.06m with semicircle perforations along every edge, thin inner line `A` |
| `corner_brackets` | minimal tech: four L-shaped corners | 0.15m arms, 0.012m stroke `A`, picture inset 0.03m |
| `neon` | glowing double line | two rounded outlines `A`, outer glow `A` 0.04m |
| `torn_paper` | picture on a torn paper scrap | white paper with a jagged edge from a seeded noise (seed = object id hash, so it is stable); faint shadow |
| `blob` | organic soft blob mask with a colour blob behind | smooth closed spline (seeded), second blob `A`@35% offset behind |
| `soft_card` | modern UI card | radius 0.06m, 1px #E3E5E8 border, long soft shadow (0, 0.04m, blur 0.08m, 18%) |
| `double_line` | elegant thin double frame | two hairlines `A` 0.012m apart, inset 0.025m, on a white mat 0.05m |

Rules: no real brand shapes or logos; device frames are generic. Every frame draws correctly at any
aspect ratio, with rotation and flips, with dimming in the editor, and at small sizes (the frame
thins rather than covering the picture: content rect never below 40% of the frame in either axis).

## Editor

- Picture Format › **Picture Styles** gallery (large split): rows **Designer** (the 18 frames) and
  **Classic** (primitive combinations). Tiles are drawn by the renderer with a procedural sample
  picture (sky gradient, sun, hills; no asset). Hover previews on the canvas; click applies as one
  undo step. Ends with "Frame colour", "Accent colour", "Thickness" and "Remove style".
- **Picture Shape** gallery: the existing shape set, sets `Image.shape`.
- **Picture Border / Picture Effects**: wire to outline, shadow, glow, reflection, soft edge with
  preset menus and "Options…" opening the Format panel.
- **Brightness / Contrast / Recolour** split buttons: preset grid (−40 % … +40 %) and "Options…".
- **Reset Picture** also clears `adjust`, `reflection`, `soft_edge`, `frame` (crop and size as now).
- Commands (`coursecraft-engine`): `image.set_style { adjust?, reflection?, soft_edge?, frame?,
  shape?, outline?, shadow?, glow? }` with `null` to clear each, one undo step, for CLI and MCP.
