# M88 T6 report: button borders, button states check, selection groups

## What was built

- **Button border (model)**: `ObjectKind::Button` gets `outline: Option<Outline>` (the shape outline
  type, omitted when unset, so old files save byte-identical). Validation reuses `check_outline`
  (colour, width `0..=50`, dash pattern, miter limit). States already had `outline` and
  `clear_outline`; they now apply to buttons. The format painter copies a button's border.
- **Renderer**: `Visual::Button` has `outline`, resolved like a shape's (state set, cleared or
  inherited; hover and down go through the same state resolver, skipped when disabled or hidden).
  The painter strokes `paint_outline` on the button's rounded rectangle (same 6 px radius as the
  fill) after the fill and before the label, on both the plain and the soft-edge/3-D fill paths,
  dimmed with the object. `outline_margin` counts the button so rotated or grouped items do not clip
  it. The web player, native player, Preview and the editor share this painter, so all draw it.
- **Commands** (both registered, golden lock recomputed by running the test, `docs/cli.md`,
  `docs/automation.md`, undo/delta tables updated):
  - `button.set_outline {slide, object|objects, outline: Outline|null}`: all-or-nothing check that
    every object is a button, hostile width and unknown fields refused, one undo step, no step for a
    repeat.
  - `object.set_button_set {slide, object|objects, button_set: string|null}`: trims, 64 byte cap,
    empty or `null` leaves the set, one undo step for any number of objects. This is the
    multi-object, single-undo wrapper over what `object.update {button_set}` does for one object.
- **UI**:
  - `button_border.rs`: Button Tools › Format › Button Border ▾ (No Border, colour swatches with the
    course accent first, Weight, Dashes, Options…). While a state of the one selected button is
    being edited it patches that state (`object.patch_state` `outline` / `clear_outline`), so each
    state has its own border or hides the base one, like the fill.
  - Format inspector: the shape Outline rows (on/off, colour, width, dash) now show for buttons too,
    per state (`shape_outline_rows` takes an optional shape; the corners control stays shape-only).
  - `selection_group.rs`: Selection Group ▾ in Button Tools › Format › Action, and "Selection group"
    in the object right-click menu (shown when a button or an object with a Selected state is
    selected). Create (name field, Enter or Create), Add to ▸ (sets already on the selection's
    layer), Remove from group. Disabled with a reason in masters and when the selection spans
    layers.
- **Button states check**: no gaps found. Added tests for all six built-in states: logic
  (`m88_button_states_tests`: selected toggles, visited sticks, disabled swallows the click, hidden
  warns, change_state to each state and back, slide reset returns each button to its initial state,
  and no reset keeps them) and render (`m88_button_border_render_tests`: fill/outline per state,
  hover and down, disabled and hidden suppress pointer looks).
- **Docs**: course-model ("Button border", button kind row), triggers (outline row mentions buttons),
  contextual-tabs (Button Border ✅, Selection Group row, corrected states note), shell-panels-dialogs
  (Selection group row ✅), feature-parity (3 rows to ✅; summary Shapes 32/0/0/0, Interactivity
  20/2/0/0, total 221/21/4/12), cli, automation, CHANGELOG.

## Choices

- Name: "Button Border" in the ribbon (the existing doc row), "Selection group" in menus.
- The state check found the doc claim "a new button gets five built-in states" untrue: states are
  opt-in through the States tab chips (+ Hover, + Down, + Selected, + Visited, + Disabled). I
  corrected the doc instead of auto-adding states (that would change every new button's JSON and
  many snapshots). Normal is the button itself, so the six states are all reachable.
- The border sits outside the button's frame, like a shape outline (the shared stroke band), and the
  clip margin was extended to match.
- Shadow and glow on buttons stay gated on a visible fill (as before); the border does not count.
- Create sets the name on every selected button (and objects with a Selected state) even if some
  have no `selected` state: they join the set but only toggle once the state exists (documented in
  the menu's row). An interactive group in the selection: its members are all selected ids, so each
  member gets the name; the runtime treats the group as one unit, as the spec says.
- Multi-selection in the Format inspector still has no Outline row for buttons (single button only);
  the ribbon menu covers many buttons.
- Right-click menu entry covered by `applies`/menu code and the ribbon tests, not by a canvas
  right-click test.

## Left out

- A hover/down border preview in the States tab thumbnails beyond what the renderer already draws.
- Border corners (join) for buttons: the rounded rectangle has fixed corners.
- `.story` / PowerPoint import of button borders (no source mapping in the notes).

## Files

Model/validation: `crates/course/src/model/objects.rs`, `validate/objects.rs`, literals in
`scaffold.rs` and tests. Render: `compose.rs`, `paint/mod.rs`. Engine: `commands/object.rs`,
`commands/mod.rs`, `commands/slide.rs` (format painter), interaction/question literals. UI:
`button_border.rs`, `selection_group.rs`, `menu.rs`, `ribbon/spec.rs`, `ribbon/mod.rs`,
`properties/mod.rs`, `properties/shape_text.rs`, `picture_style.rs` (shared constants).

## Tests added

course `m88_button_border_tests`; engine `m88_button_border_tests` plus registry golden lock, undo
and delta tables; render `m88_button_border_render_tests` (pixels, states, pointer); logic
`m88_button_states_tests`; ui-egui `ribbon/m88_button_border_group_tests` and an inspector test in
`f22_fill_outline_dash_tests`.

## Gate

`cargo xtask ci` passes (fmt, clippy -D warnings, workspace tests, layers, wasm check). Two existing tests were adjusted for the new border: `n94_button_format_controls_do_not_open_shape_style` (Button Border is no longer NotYet) and `m66_format_inspector_shows_button_text_section_and_edits_insets` (taller harness, the inspector gained Outline rows). Two clippy cognitive-complexity splits (`check_button_outline`, `resolve_outline_override`).
