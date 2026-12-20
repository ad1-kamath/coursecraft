# Settings panels: what the ↘ launcher opens

> Part of [the ribbon plan](README.md). **Status:** steps 1–8 built.
> **Written:** 2026-11-23. Status marks as in README. Long-term plan: it starts in M38 and grows with every milestone after it.

The ↘ in a group's caption opens a **dock panel** rather than a modal dialog: the author can keep
it open, tab, split, float or close it. A panel is where a category's advanced settings live. The
ribbon keeps the common ones; the panel holds every setting of that category.

Why a panel and not a dialog:

- It stays open while the author works, so changing ten objects needs no reopening.
- It follows the selection, like the inspectors already do.
- It goes where the author wants it: tabbed with the inspectors, beside the canvas, on a second
  screen.
- It closes. Nothing is on screen that the author did not ask for.

## Before this plan (2026-11-23)

What there was when the plan was written. What is built since is under [Order of work](#order-of-work).

### Dock panels

Adding, renaming, moving or removing slide or layer cue points keeps the Timeline playing, including its audio. Undo, redo and other document edits pause it.

Dragging a bar left or right moves every selected object with it, in one undo step. When the selection is one group, the bar of a member still moves only that member.

Objects with a by-paragraph entrance show start ticks on the Timeline. Expand bullets to see the text and timing bar for each paragraph. Drag a bar to change its start, or focus it and use Left or Right to nudge by 100 ms. Shift uses 10 ms steps and turns off snapping while dragging. A start stays within the object's time window and between its neighbours.

The object row's **Align bullets to cues** command assigns cues from the object's start onward in timeline order. A paragraph row's menu can set its time to the playhead or a specific cue, or restore even spacing for the object.

`crates/ui-egui/src/dock.rs`, `Panel`:

| Panel | Holds | Closable |
|---|---|---|
| Slides | scene and slide thumbnails (`slides.rs`) | yes |
| Canvas | the slide being edited | no (protected) |
| Timeline | bottom tabs Timeline (with per-object Base layer objects hide toggles while editing a layer), States, Triggers, Variables, Question (`timeline.rs` `BottomTab`), and Slide Layers on its right (`layers.rs`), with Copy/Paste across slides (new IDs, Trigger Problems warnings for missing references), multi-select, and single- or multi-layer Layer settings (Standard / Dialog, Dialog title and Dialog description, mixed/indeterminate values) | yes |
| Format | inspector: Position & Size, Shape, Text, Image, Path, Effects, Frame, Rotate, Table (Rows, Columns, Cell, Borders), Slider (Direction, Handle size), Marker (Label width, Label position), Draggable, Question, States, Accessibility (`properties.rs`) | yes |
| Animate | inspector: Auto-preview, Entrance, Emphasis and Exit cards (M46: effect picker with drawn icons, search, Recent and category headers; one row of icon buttons per option; Duration in seconds; Easing drawn as curves (seven, with Overshoot, Bounce and Elastic); Sequence for objects with text; ▶ Preview (plays custom paragraph starts when set); Remove), Motion Paths (one card per path: Path with Delete, On timeline and Start (when it starts by itself), Relative, Orient to path, Reverse, Play back to start, When started again (`Stay at the end` / `Start over`), Duration and Easing, one X/Y row per point; curved paths draw as dashed curves on the canvas, M82), Transition | yes |
| Slide | inspector: Draw, Master, Question, Notes, background, advance and revisit | yes |
| Course | inspector: Title, Pass mark, Slides | yes |

Marker label width can be automatic or set to 80–800 slide pixels. Label position offers Auto and eight directions around the dot. Both controls show mixed values for selected markers and apply each change to the selection in one undo step. The selected marker's open card previews the layout on the canvas.

For one text box or shape with a by-paragraph entrance, **Paragraph start times** in Animate and the Animation panel lists each paragraph with its offset in seconds from the object's timeline start. The list scrolls when it grows. Drag a time or type it and press Enter or leave the field to commit one undoable edit. The first edit preserves the other paragraphs' current times. **Reset to even spacing** restores automatic timing.

Closing: craft-ui closes a docked panel from its tab's menu (Close Panel, Close Tab Group, Close
Other Panels in Group); a floating window draws a ×. View › Panels reopens any of them.

### Launchers

| Ribbon group | ↘ today |
|---|---|
| Home › Font | Text panel at Font ✅ |
| Home › Paragraph | Text panel at Paragraph ✅ |
| Home › Drawing | Shape Style panel at Fill ✅ |
| Insert › Interactive Objects | Triggers panel ✅ (`Variables` button in header & group) |
| Slides › Slide | Slide Properties panel at Slide options ✅ |
| Slides › Questions | Question panel ✅ |
| Design › Setup | Course and Player panel at General ✅ |
| Design › Themes | Theme panel at Colours ✅ |
| Design › Theme Options | Theme panel at Colours ✅ |
| Design › Background | Slide Properties panel at Background ✅ |
| Animations › Size and Position | Size and Position panel at Size ✅ (the button too) |
| Animations › Entrance, Exit, Emphasis, Motion Paths, Advanced | Animation panel ✅ |
| Transitions › Timing | Transition panel ✅ |
| Contextual: Shape Styles, Button Styles, Picture Styles, Size and Position (×3), Picture Adjust, Video Options, Audio Options, Question settings, Background | listed in [contextual-tabs.md](contextual-tabs.md); Shape Styles ↘, Button Styles ↘ and Picture Styles ↘ open Shape Style at Fill ✅, Picture Adjust ↘, Video Options ↘ and Audio Options ↘ open the Media panel ✅, Background ↘ opens the Slide Properties panel at Background ✅, Size and Position ↘ (×3) opens Size and Position ✅, Question settings ↘ opens Question ✅ |

Every other group has no ↘.

The Text panel and Format inspector share the font picker with Home › Font. Closed font pickers
in Format, Text, and Theme Fonts display `Family Weight` for non-Regular weights (plain `Family`
for Regular), truncate long names with `…`, and show the full name on hover. Use the chevron
or Right Arrow to expand a family with weights beyond Regular and Bold. Left Arrow collapses
the family, including from a weight row. Search accepts names such as `montserrat extra`.
Left and Right Arrow move the cursor while editing search text. Up and Down Arrow move
through the results, and Enter applies the highlighted row. The Weight dropdown is also
available beside the picker.

## Categories

Every panel belongs to one of three families. View › Panels lists them in this order, one heading
per family. In the code: `crates/ui-egui/src/panels.rs`, `family()`.

| Family | What it is | Panels |
|---|---|---|
| **Workspace** | where the course is built | Slides, Canvas, Timeline, States, Triggers, Variables, Question, Layers, Notes |
| **Inspectors** | quick settings for the selection, as today | Format, Animate, Slide, Course |
| **Settings** | every setting of one category; opened by ↘ | the panels below |

The settings panels, by category. "Today" says where those settings live now. "Adds" is what the
panel holds that nothing holds today.

| Panel | Opened by ↘ in | Today | Adds | Milestone |
|---|---|---|---|---|
| **Text** ✅ (sections Font, Paragraph, Text Box) | Home › Font, Home › Paragraph, Drawing Tools text groups, Format › Text ↘ | Format › Text | character spacing, caps, super/subscript, highlight, underline style and colour; indents, spacing before and after, exact line spacing, tab stops; autofit, margins, columns, direction, vertical alignment | M39, M91 |
| **Shape Style** ✅ (Fill, Outline, Effects) | Home › Drawing, Shape Styles, Button Styles, Picture Styles | Format › Shape, Button Fill/Border, Picture Styles/Border, Effects | solid/gradient/picture fill for shapes and buttons, picture frame & shape & adjustments, outline/border, shadow, glow, reflection, soft edge and 3D effects | M39, M40, M91 |
| **Size and Position** | Size and Position (Drawing, Button, Picture tools), Animations › Size and Position | Format › Position & Size, Rotate, Frame | lock aspect ratio, scale %, reset to original size, numeric crop, anchor point, zoom picture; edits the active custom state's frame in Edit-State Mode | M39, M40, M93 |
| **Media** ✅ (Picture, Video, Audio) | Picture Tools › Adjust, Video Options, Audio Options | Format › Image, Frame; Timeline › media timing | Picture (scale %, reset to original size, numeric crop, replace/crop, compression), Video (volume, fade in/out, trim, autoplay, new window, player controls (None / On hover / Always), captions, compression), Audio (volume, fade in/out, loop, autoplay, trim, captions, compression); both Audio and Video also carry a **Transcript** row under Captions: `None` or `{n} words`, a **Transcribe…** / **Re-transcribe…** button opening the Transcribe dialog (desktop only), and inline `Part {done} of {total}` progress with **Cancel** while that clip is being transcribed (M101); when a transcript exists the row also shows **Sync…** (opens Sync to narration for this clip) and **Captions…** (opens the Captions Editor pre-filled from the transcript's word timings) | M40, M91, M92, M101 |
| **Table** ✅ (Style, Layout, Borders) | Table Tools groups, Format › Table ↘ | Format › Rows, Columns, Cell, Borders | cell margins, merge and split (Merge right/down, Split cell), header row, total row, first column, last column, banded rows, banded columns, table style presets & colour, border presets, pen colour & width | M40, M91, M92 |
| **Animation** ✅ | Animations › Entrance, Exit, Emphasis, Motion, Advanced | Animate › Animations, Motion Paths | the same cards as the Animate inspector (effect, options, duration, easing, sequence, motion paths with orientation, relative, reverse, play back and when started again (`Stay at the end` / `Start over`)); a section Animations | M42 |
| **Transition** ✅ | Transitions › Timing | Animate › Transition | the slide's transition: effect, options, duration, Apply to All, through the inspector's own builder; a section Transition. Per-layer transitions are left out (they need a runtime change) | M42 |
| **Slide Properties** ✅ (Background, Slide options, Player overrides) | Design › Background ↘, Slides › Slide ↘, Slide inspector ↘ | `properties/slide.rs` | solid background, Use theme, Hide background graphics, slide title, Use the title on the slide (on question slides or slides with a layout title placeholder), master/layout, duration, revisit, hide from navigation, mouse cursor, notes, Next unlocks, player chrome overrides, swipe overrides | M41, M91, M100 |
| **Theme** ✅ (Colours, Fonts) | Design › Themes ↘, Design › Theme Options ↘, status bar pill, Course inspector Theme… | `theme_dialog.rs` | Text and background, Accents, and Links above the free palette. Each slot offers a swatch, hex input and eyedropper. Optional slots can reset to automatic. Recolouring shows matching use counts and flags shared colours. Also includes player chrome, font and weight pickers, and Reset to defaults. | M39, M41, M91, M100 |
| **Course and Player** ✅ (General, Player, Text labels, Quiz & tracking) | Design › Setup ↘, Course inspector Course settings… | `course_settings.rs` | course title/ID/language, slide size, cover, background audio, output quality, layout & player features, menu access, seekbar, Next unlocks, captions, resources, text labels, quiz & tracking | M41, M91 |
| **Triggers** ✅ | Insert › Interactive Objects ↘ | Timeline › Triggers tab | workspace panel with ↘ launcher, Variables jump button, multi-select (click, Shift+click, Ctrl/Cmd+click, arrow/Shift+arrow keys, Delete/Backspace, bulk Copy/Delete), drag-and-drop reorder within an owner (single or multi-row, drop line, Move Up/Down), inline value pickers, and Group by event toggle | M41, M91, M95 |
| **States** ✅ | Edit-State Mode (`panels::wanted`) | Timeline › States tab | reveals automatically on entering Edit-State Mode; leading `Edit state` / `Done` toggle at the start of the header, edits `Normal` too, switches or adds states without leaving Edit-State Mode, and offers `Reset size and position` in each custom state's `⋯` menu | M41, M91, M93 |
| **Variables** ✅ | Insert › Interactive Objects › Variables, Triggers header | Timeline › Variables tab | workspace panel reachable from ribbon and Triggers header | M41, M91 |
| **Question** ✅ | Slides › Questions ↘, Question Tools | Timeline › Question tab, Format › Question | workspace panel with ↘ launchers | M41, M91 |
| **Accessibility** ✅ | context menu Accessibility…, Format › Accessibility ↘ | `alt_text.rs` window, `focus_order.rs` window, Format › Accessibility | alt text and accessible name, hidden from screen readers, focus and tab order, WCAG AA contrast check | M39 |
| **Grid and Guides** ✅ | View › Show | View toggles | grid spacing (`view.set` `{grid_spacing}`, saved with the course), show and snap for grid and guides, the guide list (move by number, remove, add at the slide's centre), show rulers; ruler units drawn disabled | M38 |
| **AI** ✅ | AI › Agents › AI Panel | `ai_panel.rs` | read-only chat with the connected AI source (session-capped history, slide/selection context toggle, Copy and Insert as Text Box) | M43 |

Layers and Notes move from the Timeline panel to Workspace panels of their own, as
[shell-panels-dialogs.md](shell-panels-dialogs.md) › step 6 already plans.

## Rules

1. **Every ↘ opens a panel.** In the ribbon spec a launcher is
   `Ui(UiAction::PanelAt(panel, section))` or `NotYet("the <name> panel")`. No launcher opens a
   modal dialog. A launcher whose panel is not built is drawn disabled with its reason.
2. **One panel, many launchers.** Font ↘ and Paragraph ↘ both open Text: one at Font, one at
   Paragraph. The panel scrolls to that section and flashes its header.
3. **↘ only reveals.** A closed panel reopens where it was last, or at its default place: tabbed
   with the inspectors. An open panel comes to the front. ↘ never closes.
4. **Every panel closes,** except Canvas. A closed panel comes back from its ↘, from View ›
   Panels, or from the context menu entry that names it. Docking off (Preferences › Interface):
   the panel opens as a floating window with a ×.
   Tab names stay whole: A tab is never narrower than the longest inspector name (Animate). When
   tabs do not fit, the rest go to the tab strip's … menu, which lists every name in full. A tab cut
   to "Ani…" is a bug (`inspector_tab_names_are_never_cut_to_three_letters`).
5. **One body of code per section.** A section (Font, Fill, Position…) is one function drawn in
   two modes: *quick* in an inspector, *full* in its panel. An inspector section header carries
   its own ↘ that opens the full panel at that section. No control is written twice.
6. **Panels follow the selection.** With nothing that the panel applies to, its controls are drawn
   disabled with the reason ("Select a shape to change its style"). Nothing is hidden.
7. **Missing features are drawn disabled,** as in the ribbon, and counted in
   [feature-parity.md](feature-parity.md).
8. **Every change is an engine command.** Panels dispatch; undo works as everywhere else.
9. **A saved layout survives new panels.** A panel the saved layout does not know opens at its
   default place; a name the build does not know is dropped. The layout never resets for that.
10. **The work opens its panel.** When the author starts work that needs a settings panel, that
    panel opens by itself and comes to the front, at the right section: editing text on the
    canvas opens Text at Font. Only the start of the work counts: a panel the author closes while
    working stays closed until the next start. Docked panels only: with docking off the fixed
    inspector already holds the controls, and a window opening by itself would cover the canvas
    being worked on (a launcher still floats it). Each new panel adds its trigger to
    `panels::wanted` (a table cell to Table, a motion path to Animation, a state to States).

## Customization (later)

The panels are the base for the customization testers ask for. In order:

1. **Sections:** collapse, expand and reorder sections in a panel; remembered per panel.
2. **Pin to inspector:** a full-panel section can be pinned into an inspector, so an author's
   inspector holds exactly what they use.
3. **Workspaces:** View › Workspace ▾ with presets (Build, Animate, Review, Compact) and Save
   Current Workspace. A workspace is a saved dock layout.
4. **Custom panels:** the author picks sections from any category into a panel of their own.
5. **Ribbon and QAT:** right-click any control › Add to Quick Access Toolbar, Show ↘ panel.

## Code

- `crates/ui-egui/src/panels/registry.rs`: one `PanelSpec` per panel: `Panel`, title, icon,
  family, default place, sections. `Panel::ALL`, View › Panels and the default layout come from
  it.
- `crates/ui-egui/src/panels/<category>.rs`: the sections of one category, each
  `fn show(editor, ui, mode: SectionMode)`. The inspectors in `properties.rs` call the same
  functions in `SectionMode::Quick`.
- `ribbon/spec.rs`: `UiAction::PanelAt(Panel, Section)`; launchers point there.
- Tests (`panels_tests.rs`):
  - every `Panel` has a spec, and every spec section exists;
  - every launcher in the spec opens a registered panel at one of its sections, or is `NotYet`;
  - ↘ on a closed panel opens it, on a shown panel keeps it shown;
  - every panel but Canvas closes and comes back from View › Panels;
  - a layout saved without a panel loads, and the panel opens at its default place;
  - a layout naming an unknown panel loads without it.

## Order of work

| Step | What | Closes |
|---|---|---|
| 1 ✅ | Registry (`panels.rs`: families, sections), `UiAction::PanelAt`, the tolerant layout loader (`dock::forget_unknown_panels`), View › Panels in family order, opening by itself (rule 10), floating windows with docking off, `panels_tests.rs`; every launcher moved to `PanelAt` | the infrastructure |
| 2 ✅ | **Text** panel (Font, Paragraph, Text Box sections); Font ↘, Paragraph ↘, and Format › Text ↘ switched on; space before and after a paragraph (only in this panel); Text Box holds Autofit, vertical alignment, Wrap text (including point-text conversion), direction, insets, and 1–3 columns with gap; Font holds caps (All/Small caps), 6 underline styles + colour, shadow, and highlight; Paragraph holds default tab interval and L/C/R/Decimal tab stops | Font and Paragraph dialogs (M39, M91) |
| 3 ✅ | **Size and Position** (✅ `size_panel.rs`: Size with aspect lock, Rotate with flips, Position from the top left or the centre, lock; one object for size and place, every selected object for rotation, flips and lock; canvas context menu `Size and Position…`) and **Shape Style** (✅ Fill, Outline, Effects for shapes, buttons with picture fills, and pictures with frame, picture shape, adjustments, border and effects, state edits included; picture-fill picking wired); Drawing ↘, Animations › Size and Position, Shape Styles ↘, Button Styles ↘ (with Button Fill & Border) and Picture Styles ↘ switched on. Scale % and Reset to original size for pictures (M39, M91) | Size and Position dialog, Format Shape (M39, M91) |
| 4 ✅ | **Triggers**, **States**, **Variables**, **Question** as dock panels of their own (✅: tabbed with Timeline by default; a saved layout gains them beside Timeline; `ui.bottom_tab` brings its panel forward; in Master View Triggers and States edit the master's own, Question says why it is empty, and Variables lists course and built-in variables). Insert › Interactive Objects ↘ opens Triggers, Insert › Interactive Objects › Variables and Triggers header open Variables, Slides › Questions ↘ opens Question, and Edit-State Mode reveals States (`panels::wanted`). **Slide Layers** (✅, right of the Timeline's group) and **Notes** (✅, a tab of that group; the Slide inspector leaves the notes to it while it is open) out of the Timeline panel; a saved layout gains both | shell step 6 (M41, M91) |
| 5 ✅ | **Animation** and **Transition** (`Panel::Animation`, `Panel::Transition`; ↘ on Animations › Entrance, Exit, Emphasis, Motion, Advanced and Transitions › Timing; not opened by the work in hand: no narrow trigger exists, the launchers open them) | M42 |
| 6 ✅ | **Grid and Guides** (✅, `grid_panel.rs`, View › Show ↘), **Slide Properties** (✅, `properties/slide.rs`), **Theme** (✅, `theme_dialog.rs`), **Course and Player** (✅, `course_settings.rs`) | M41, M91 |
| 7 ✅ | **Media** (✅, `media_panel.rs`), **Table** (✅, `table_panel.rs`), **Accessibility** (✅, `a11y_panel.rs`) | M40 |
| 8 ✅ | **AI** panel with agent chat (`ai_panel.rs`, `Panel::Ai`, `AI › Agents › AI Panel`) | M43 |
| 9 | Customization 1–3 | after M43 |

Each step updates this file, [ribbon.md](ribbon.md) or [contextual-tabs.md](contextual-tabs.md),
and [feature-parity.md](feature-parity.md) in the same commit.
