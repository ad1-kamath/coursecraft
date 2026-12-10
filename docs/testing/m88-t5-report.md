# M88 T5 report: 3-D effects for pictures and shapes

## What was built

- **Model** (`crates/course/src/model/objects.rs`): `effect_3d: Option<Effect3d>` on `Image`, `Shape`
  and `Button`, omitted when unset. `Effect3d {rot_x, rot_y (-80..=80), perspective (0..=100),
  depth (0..=200), depth_color?, bevel?: Bevel {profile: round|chamfer|step, width, height (0..=60)}}`.
  Clamped on deserialize, non-finite loads as 0, a flat bevel and an all-flat look load as none.
  Validation errors for out-of-range values set in code and for a bad `depth_color`.
- **Commands**: no new id. `image.set_style` (pictures) and `object.set_effects` (shapes and
  buttons) take `effect_3d` (`null` or an all-zero value clears; one undo step; a no-op makes no
  undo step; all-or-nothing kind check; bad colour or unknown field refused). Format painter
  (`slide.rs`) copies a picture's `effect_3d`. Registry param strings changed, golden lock
  recomputed by running the test; `docs/cli.md` and `docs/automation.md` updated.
- **Renderer**: new `crates/render/src/paint/three_d.rs`. `PictureFx` gets `three_d`; every fill
  and picture path already funnels through `add_picture_mesh`, so pictures, solid, gradient,
  pattern and picture fills and buttons all take it. The flat mesh is midpoint-subdivided to cells
  of about 1/8 of the longer side (capped at 20 000 triangles) and every vertex is projected
  (rotation, optional perspective), so a gradient or picture does not kink. Extruded sides are
  quads along the outline (hole-aware), culled when facing away, drawn far to near in `depth_color`
  shaded by angle. The bevel is a mitred band inside the outline with light on top-left edges and
  dark on the others (round ramp, chamfer flat, step two tones). The reflection and soft edge are
  projected with the face. Pure `f32` egui meshes, nothing platform specific, so wasm and the web
  player share it. `effect_margin` grows the clip for tilt and depth.
- **Lite performance mode**: new `PerfProfile/PaintQuality.projected_3d` (false in Lite, true
  elsewhere and for the published players); Lite draws flat.
- **UI**: `effect_3d_ui.rs`. Picture Effects ▾ and Shape Effects ▾ gain 3-D Rotation (Swing
  Left/Right, Lean Back/Forward, Corner Left/Right, Isometric Left/Right, Table Top), Bevel (Soft
  Round, Deep Round, Chiselled, Stepped) and Depth (Shallow, Medium, Deep); each pick merges into
  the current look. Format inspector 3-D rows (tilt, turn, perspective, depth, bevel profile,
  bevel width and height, Reset 3-D) for pictures and for shapes/buttons. Reset Picture clears
  it. The inline text editor no longer drops the field when it rebuilds a shape.
- **PowerPoint import**: `a:scene3d/a:camera` rotation (lat to tilt, lon to turn, folded to
  -180..180 then clamped; orthographic/isometric/oblique presets mean no perspective, others 35),
  `a:sp3d` `extrusionH`, `extrusionClr` (srgbClr) and `bevelT` (w, h, preset mapped to a profile),
  on pictures and shapes. The existing "3D picture effect left out" report row now appears only when
  a 3-D element held nothing mappable.
- **Docs**: course-model ("3-D effects"), contextual-tabs, ribbon, feature-parity (new row, Shapes
  area 30/1/1, total 218/23/5/12), cli, automation, CHANGELOG.

## Choices

- Narrowest command path: extend the two existing commands rather than add one.
- With no tilt and no bevel, depth and perspective change nothing (the extrusion is edge-on), so
  the renderer draws flat and the pixels equal the no-effect pixels.
- Outline, text/label, shadow and glow are not projected (they stay flat in the frame, as T4
  chose for the fill-only effects). A picture inside a designer frame draws flat. Documented.
- Hit-testing, selection box and snapping keep the unprojected frame (documented).
- "Reset shape" keeps meaning "reset adjust handles" (as in T4); shapes get "Reset 3-D" in the
  3-D inspector rows and the "No ..." menu entries instead. Reset Picture clears the picture's.
- States do not override `effect_3d` (as for reflection); no 3-D in state-extra pictures.
- Presets named by CourseCraft (clean-room); sign convention: positive tilt moves the top away,
  positive turn moves the right side away; light from the top left.

## Left out

- `depth_color` has no inspector picker (set by command, import, or default grey).
- Projected outline and text, a back face for concave extrusions, lighting beyond the simple
  top-left light, `.story` import (the notes do not cover it).
- Rotated or flipped objects: the effect is applied in the object's drawn frame as for
  reflection (not separately tested beyond the shared path).

## Tests added

- course `m88_effect_3d_tests` (round trip, omission, clamps, validation, unknown fields).
- engine `m88_effect_3d_tests` (both commands, undo, clears, refusals); golden lock updated.
- render `three_d` unit tests (projection maths, grid subdivision and caps, side culling, bevel
  tones, holes, hostile input) and `m88_effect_3d_render_tests` (pixels for shapes, pictures and
  buttons: depth-only is a no-op, narrowing, perspective, tilt, coloured sides, bevel light and
  dark, every profile, hostile numbers).
- pptx: scene3d/sp3d mapping on shapes and pictures (existing empty-element report row kept).
- ui-egui `ribbon/m88_effect_3d_tests` (menu picks merge, undo steps, clearing).

## Gate

`cargo xtask ci` passes (fmt, clippy -D warnings, all tests, layers), exit 0. Three existing inspector tests (Reset and Draggable rows) needed to scroll further because the new 3-D rows push those rows down.
