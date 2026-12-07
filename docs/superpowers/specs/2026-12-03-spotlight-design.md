# Spotlight: a veil with holes that follow objects

Status: approved by the owner on 2026-12-03 (approach A, one hole per group).

## Why

Authors need to steer the learner's eye: "look at this button", a step in a guided tutorial, a
detail of a picture while the narration talks about it. Today they fake it with a dark rectangle
and a hand-cut hole, which breaks as soon as the object moves or the layout changes.

A **Spotlight** dims the whole slide with a semi-transparent veil and leaves one or more holes
over what matters. It lives on the timeline, it follows the objects it is linked to, and its hole
opens and closes with its own effects.

## Goals

- **Insert › Spotlight** in the Interactive Objects group of the Insert tab (after Marker):
  - With one or more objects selected: inserts a spotlight **linked** to them (one hole per
    object).
  - With nothing selected: opens the shape gallery; the author picks a shape and draws it on the
    slide; the drawn outline becomes the hole of a **standalone** spotlight. No visible shape
    object is created.
- A spotlight is an object with its own timeline bar (`Timing` start and end).
- Linked holes **follow their objects** every frame: position, size, rotation, motion paths and
  entrance/exit/emphasis movement, as sampled by the player.
- Configurable: veil colour, veil opacity, padding around linked objects, hole shape.
- Its own reveal and hide effects with their own duration (appear speed and disappear speed):
  Appear, Fade, Grow, Shrink, and room for more in a registry.
- Same behaviour in the editor preview, the player and every publish target (one runtime).
- Everything through commands (CLI, MCP): insert, link/unlink, style, effects.

## Non-goals (first version)

- Soft (feathered/blurred) hole edges.
- Blocking clicks outside the hole (the veil lets clicks through, see Behaviour).
- Linking objects on another layer or slide.
- Import from PowerPoint or `.story`.
- Trigger actions specific to spotlights (the existing show/hide state actions work on it).

## Anti-goals

- A hole that lags a frame behind or jumps when its object moves.
- Grow/Shrink that scale the veil and uncover the slide edges: effects animate **the hole**, the
  veil always covers the whole slide.
- Existing courses change: no field is written unless a spotlight exists.
- A crash or broken render when a linked object is missing, hidden or has zero size.

## Approaches

- **A. New object kind `Spotlight` (chosen).** Own timeline bar, links to objects by id or stands
  alone, runtime samples the linked objects each frame, new effect registry that animates the
  hole. Biggest cost: model, logic, render, editor and docs.
- B. An ordinary even-odd path shape with existing entrance effects. Cheap, but the hole does not
  follow, Grow/Shrink scale the veil, and there is no link. Rejected.
- C. A spotlight property on the target object. Natural link, but no standalone spotlight, a shared
  veil across several objects is awkward, and no bar of its own. Rejected.

## Model (`coursecraft-course`)

New variant `ObjectKind::Spotlight`:

| Field | Type | Default | Meaning |
|---|---|---|---|
| `targets` | `Vec<String>` | empty | Ids of linked objects **or groups** (`slide.groups`) on the same slide/layer. Empty = standalone. |
| `hole` | `SpotlightHole` | `match` | Linked only: `match` (each target's own outline: shape geometry for shapes, frame rectangle otherwise), `rectangle`, `rounded`, `ellipse`. Ignored when standalone. |
| `shape` | `Option<ShapeKind>` + `adjust` | — | Standalone only, required then: the drawn shape, laid out in the object's `frame`. Ignored when linked. |
| `veil` | `Color` | black | Veil colour. |
| `opacity` | `f32` 0..=1 | 0.6 | Veil opacity (separate from `Object.opacity`, which still multiplies). |
| `padding` | `f32` px | 8 | Grows each linked hole outward; clamped to 0..=200. |

- Reveal/hide use the existing `Object.entrance` and `Object.exit` (`Animation`: effect,
  duration, easing). For a spotlight the effect id is checked against a new registry
  `SPOTLIGHT_EFFECTS` (in `coursecraft-course::effects`, next to `EFFECTS`), not against
  `EFFECTS`. Default entrance Fade 500 ms, default exit Fade 500 ms. `sequence` is not allowed.
- `decorative` defaults to true; spotlights are never in focus order.
- The `frame` of a linked spotlight is the union bounds of its targets at rest (kept current by
  the commands, used for selection and the inspector); the runtime ignores it.
- Validation: unknown or cross-layer target → warning, the target is skipped; a target that is
  itself a spotlight → error; numbers out of range clamp with a warning.
- `docs/spec/course-model.md` gains the variant.

## Effects registry

`SPOTLIGHT_EFFECTS`, each with entrance and exit labels and a sample function in
`coursecraft-logic::spotlight` (tests check the two tables match, as for `EFFECTS`):

| Id | Entrance | Exit |
|---|---|---|
| `appear` | veil on at once | veil off at once |
| `fade` | veil opacity 0 → set | set → 0 |
| `grow` | hole opens from its centre (scale 0 → 1) over a full veil | hole widens until the veil leaves the slide |
| `shrink` | hole starts as large as the slide and closes onto the targets | hole closes to nothing, then the veil fades in the last 20 % |

A sample is `{ veil_alpha: f32, hole_scale: f32 }` around each hole's own centre; `hole_scale`
above 1 is capped at the scale that uncovers the whole slide. Easing comes from `Animation`.
Reduced motion: `grow` and `shrink` play as `fade`.

## Behaviour (`coursecraft-logic`, spec in `docs/spec/triggers.md`)

- The spotlight is visible inside its `Timing` like any object; entrance plays at `start_ms`,
  exit ends at `end_ms` (or the timeline end). Show/hide state actions and `initial_state:
  hidden` work as for other objects.
- Every frame, for each target: take its sampled transform (`sample_object` output, including
  motion paths and animation scale/offset/rotation), build its outline per `hole`, grow it by
  `padding`, scale it by the effect's `hole_scale`.
- A target that is not visible at that moment (outside its timing, hidden state, opacity 0)
  gives **no hole**. A target with zero size gives no hole.
- **Groups (owner's decision, 2026-12-03):** a group target gives **one hole** around the whole
  group: its outline is the group's bounds (`rectangle`/`rounded`/`ellipse`; `match` uses the
  bounds rectangle), and it follows the group's own entrance, exit and emphasis transform composed
  with its members' samples. Selecting a group and pressing Spotlight links the group id, not its
  members. Ungrouping replaces the group id with one target per former member in the same command.
- Overlapping holes merge (union), they never cancel each other out.
- Z-order: the veil is drawn at the spotlight's place in the object order. Insert puts it on top.
  Objects above the spotlight are not dimmed.
- Clicks pass through the veil to whatever is below, in and out of the hole.
- Deleting an object removes it from every spotlight's `targets` in the same command (one undo
  step). When the last target goes, the spotlight becomes standalone with a `rounded` hole on the
  removed target's last frame (`shape` = rounded rectangle, `frame` = that frame).
- *(Builder call)* A target's opacity weights its hole: the veil inside the hole is drawn at
  `veil_alpha × (1 − target_opacity)`, so a fading target opens or closes its hole smoothly
  instead of snapping. Mask/clip reveal effects (`wipe`, `shape`) are not followed in v1; only
  opacity and transform are.
- *(Builder call)* Targets inside a scrolling panel are refused in v1: validation warns and skips
  them, and Link selected is disabled with its reason.

## Rendering (`coursecraft-render`)

- The veil is one path: the slide rectangle plus each hole contour, filled even-odd after the
  holes are unioned (the existing `fill_contours`/`even_odd_area` code). Works in the player, the
  editor canvas and offscreen renders; wasm-safe.
- Pixel tests: hole follows a moving target; each effect at 0 %, 50 %, 100 %; hidden target; two
  overlapping targets; the end of each entrance is pixel-identical to the resting spotlight.

## Editor (`coursecraft-ui-egui`, per `docs/ui/`)

- Insert › Interactive Objects › **Spotlight** (L). With a selection it inserts at once; without,
  it opens the shape gallery (draw tools hidden) and enters draw mode.
- New contextual tab **Spotlight Tools › Format** (shown when a spotlight is selected):
  - Targets: **Link selected** (Ctrl-click objects then press), **Unlink**, list of linked names.
  - Veil: colour picker, opacity slider (0–100 %), padding.
  - Hole: Match object / Rectangle / Rounded / Ellipse (standalone: Change shape ▾).
  - Reveal and Hide: effect galleries from `SPOTLIGHT_EFFECTS` with Duration in seconds and
    Easing, ▶ Preview.
- Canvas: the veil draws as at play time but is **not hit-testable**, so objects under it stay
  clickable (needed for Link selected). The spotlight is selected from the timeline, the
  Selection pane, or a click on a hole's dashed outline. *(Builder call)*
- Canvas:  selecting the spotlight outlines each hole with a dashed
  line and thin connector to its target.
- Timeline: one row per spotlight with entrance/exit strips like other objects.
- Updates `ribbon.md`, `contextual-tabs.md`, `feature-parity.md` (with summary counts); every
  string through `tl!`.

## Commands (`coursecraft-engine`)

- `object.add` `{spotlight: {targets?, shape?, veil?, opacity?, padding?, hole?}}`.
- `spotlight.set_targets` `{id, targets}`, `spotlight.set_style` `{id, veil?, opacity?, padding?,
  hole?}`.
- `object.set_animation` accepts spotlight effect ids on a spotlight and refuses them elsewhere.
- `animation.effects` gains a `spotlight` list.

## Left to the builder

- Milestone number and its entry in `docs/roadmap.md`.
- Default `Timing` on insert (suggestion: starts at the earliest target's start, runs to the end).
- Icon for the ribbon button and gallery tiles (drawn by running the sample function, as M46).
- Exact union algorithm for overlapping holes.
