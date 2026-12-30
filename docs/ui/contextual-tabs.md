# Ribbon: contextual tabs and modes

> Part of [the ribbon plan](README.md). Kinds, actions and status marks as in [ribbon.md](ribbon.md).

> **In the code (M38 step 3, 2026-11-24):** every contextual tab below is drawn from
> `CONTEXT_TABS` in `crates/ui-egui/src/ribbon/spec.rs`; `ribbon/contextual.rs` decides which ones
> the selection shows and runs the controls that act on the selected object. The coloured caption
> sits in the tab strip, left of its tabs. Controls whose feature isn't built are not
> drawn; the ↘
> launchers open the matching section of Properties (or the Grid and Guides panel). **Slide Master mode is
> built** (2026-11-24): Master View opens on the Slide Master tab and the strip shows only Home,
> Insert, Transitions, Animations, View and Help beside it (`MASTER_TAB`, `MASTER_STRIP`);
> closing Master View goes back to Home. **Feedback Layouts is built** the same way
> (`FEEDBACK_TAB`, `FEEDBACK_STRIP`). The Question form view is built (below) and keeps the Question Tools › Design strip; the Preview tab doesn't replace the strip yet.

## When each one shows

Contextual tabs sit right of Help under a coloured caption. Selecting or inserting an object shows
its tab and does **not** open it: the author stays on the tab in use, so several objects can be
inserted in a row.

| Caption | Tab | Shown when the selection contains… |
|---|---|---|
| Drawing Tools | **Format** | a shape, text box, hotspot, marker, slider, dial, input, or text being edited |
| Button Tools | **Format** | a button (instead of Drawing Tools) |
| Picture Tools | **Format** | an image |
| Video Tools | **Options** | a video |
| Audio Tools | **Options** | an audio object |
| Table Tools | **Design**, **Layout** | a table or a table cell |
| Chart Tools | **Design** | a chart |
| Icon Tools | **Format** | a library icon |
| Spotlight Tools | **Format** | a spotlight (also with other objects selected, to link them) |
| Question Tools | **Design** | the slide is a question slide (any selection) |

Several captions can show at once (Question Tools + Drawing Tools). If the open tab disappears
because the selection changed, the ribbon returns to the main tab the author was on before. Starting
to edit text from a contextual tab without font controls opens Home, where they are; nothing moves
the author away from Home (`ribbon/contextual.rs`, `follow_selection`).

Modes replace the tab strip:

| Mode | Tab strip |
|---|---|
| Slide master | File, **Slide Master**, Home, Insert, Transitions, Animations, View, Help |
| Feedback layouts | File, **Feedback Layouts**, Home, Insert, View, Help |
| Question form view | File, **Question**, Slides, Help |
| Preview | File, **Preview** |
| Edit state (canvas state editing, M29, M93) | the normal strip; `Edit state` / `Done` toggle sits at the start of the States panel header (works on `Normal` too, and clicking or adding states switches in place), while the canvas banner keeps `Done editing`. Inline text editing uses the active state's position and width |

## Drawing Tools › Format

The text controls use the shared font picker described in [Panels](panels.md).

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Insert Shapes | shape gallery | G | `object.add` `{shape}` | ✅ | `shape_gallery.rs` |
| | Change Shape | SS | `shape.change_kind` | ✅ | the closed shapes of the shape gallery; keeps frame, fill, fill style, outline, effects and text; the shape's adjustment values go back to the new kind's defaults; refused when the shape holds text and the new kind is a line; one undo step |
| | Edit Points | S | `ContextOp::EditPoints` | ✅ | a freeform (path) selected; not a `bezier` path (an imported vector graphic), which is moved and resized by its frame |
| | Text Box | S | `object.add` `{text}` | ✅ | |
| Shape Styles ↘ | Quick Styles | LS | as Home | ✅ | ▾ styles in the theme's colours, as on Home; ↘ opens Properties › Object › Style with More… open, which sets fill, outline and effects |
| | Shape Fill | SS | `object.set_fill_style` | ✅ | palette below the button, as on Home; More options… opens Properties › Object › Style |
| | Shape Outline | SS | `object.update` `{outline}` | ✅ | palette, weight and dashes, as on Home |
| | Shape Effect | SS | `object.set_shadow`, `object.set_glow`, `object.set_effects` `{reflection, soft_edge, effect_3d}` | ✅ | drawn disabled while a state is being edited (Edit-State Mode: these effects belong to the base object); the whole control opens Shape Effects ▾: Shadow (four drop and two inner presets) and Glow (three sizes) for every selected object; Reflection (five presets), Soft Edges (five widths) and the 3-D Rotation, Bevel and Depth submenus (same presets as pictures) for the selected shapes and buttons, drawn disabled when none is selected; "No …" in each submenu is the reset; Options… (`UiAction::EffectOptions`) opens Properties › Object › Style with More… open, where the Effects rows have the exact values |
| Arrange and Align | Arrange | SS | `object.reorder`, `group.set_interactive` | ✅ | Bring to Front/Forward, Send Backward/to Back, Group/Ungroup/Regroup, Make button from group / Remove button behaviour |
| | Group | SS | `object.group`, `object.ungroup`, `object.regroup` | ✅ | |
| | Make button from group / Remove button behaviour | S | `group.set_interactive` | ✅ | CourseCraft extra; shares button states and triggers across the selected group |
| | Rotate | SS | `object.set_rotation`, `object.flip` | ✅ | opens Properties › Object › Size and Position |
| | align grid (9) | S | `object.align`, `object.distribute`, `object.match_size` | ✅ | in the Arrange ▾ menu; Align to Slide toggle |
| Size and Position ↘ | Position X/Y, Size W/H, rotation; More…: scale, aspect lock, flips, position from, lock | N | `object.set_frame` | ✅ | number fields; one edit is one undo step; ↘ opens Properties › Object › Size and Position. The Lock box (behind More…) locks the object: its size, position, rotation and flip are disabled there (only Lock stays on), and it can't be text-edited or deleted until unlocked, and Lock aspect ratio shrinks both sides to stay under the size limit |

## Button Tools › Format

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Action | On Click | L | `trigger.add` (on click) | ✅ | opens the trigger editor with the click event and this button pre-filled |
| | Selection Group | LS | `object.set_button_set` | ✅ | opens Selection Group ▾ (`selection_group.rs`): Create (type a name, Enter or Create puts the selected buttons in that group), Add to ▸ (the groups already on the selection's layer), Remove from group; one undo step. Also in the object right-click menu under States ▸ Selection group ▸. Disabled with the reason when the selection spans layers (a group belongs to one layer). Joining a selection group automatically adds a theme-derived `Selected` state to any member that lacks one |
| Button Icons | Icons | L | `ContextOp::ButtonIconPick`, then `button.set_icon` `{name, style}` | ✅ | opens the icon window on this button; the pick adds the icon or swaps the glyph |
| | Align Icon | S | `button.set_icon` `{position}` | ✅ | cycles left, right, top, icon only; the Object tab's Icon section has a position list |
| | Icon Colour | S | `UiAction::PanelAt(Properties, ObjectKind)` | ✅ | opens the Icon rows of Properties › Object › Behaviour: colour field, "Follow label colour" |
| | Remove Icon | S | `button.set_icon` `{icon: null}` | ✅ | |
| Button Styles ↘ | Quick Styles | LS | as Home | ✅ | ▾ styles in the theme's colours; ↘ opens Properties › Object › Style with More… open (button fills incl. picture fills, outline and effects, state edits included) |
| | Button Fill | SS | `object.set_fill_style`, `object.patch_state` | ✅ | palette below the button; More options… opens Properties › Object › Style; edits the open state in Edit-State Mode |
| | Button Border | SS | `button.set_outline`, `object.patch_state` `{outline, clear_outline}` | ✅ | the button opens Button Border ▾ (`button_border.rs`): No Border, the colour picker, Weight (1 to 12 px), Dashes (solid, dashed, dotted, dash and dot) and Options… (the Object tab's Outline rows) for the selected buttons, one undo step; while a state of the one selected button is being edited (States tab, Edit-State Mode) a pick goes to that state, so hover, down, selected, visited and disabled can each carry their own border or hide it |
| | Button Effects | SS | as Shape Effect | ✅ | |
| Arrange and Align | as Drawing Tools | | | ✅ | |
| Size and Position ↘ | Position X/Y, Size W/H, rotation; More…: scale, aspect lock, flips, position from, lock | N | `object.update` | ✅ | ↘ opens Properties › Object › Size and Position |

Built-in button states (checked in M88, M93 & M96): a button has Normal as its own look, and a
newly inserted button starts with theme-derived Hover, Down, Visited and Disabled states
(`coursecraft_course::default_button_states`); the Submit and Finish buttons the editor adds for
questions and results start without states. The States tab adds any further state on request
(**+ Add state**). Each state draws its own fill,
border, text and opacity, switches as `docs/spec/triggers.md` says (Selected toggles, Visited sticks,
Disabled swallows clicks, Hidden does not draw) and returns to the initial state on a slide reset.

## Picture Tools › Format

Brightness, Contrast, Recolour, Picture Styles, Picture Shape, Picture Border, Picture Effects
and Zoom Picture work on one or more selected pictures in one undo step, as long as every
selected object is a picture; they are disabled with "Select one or more pictures" otherwise.
Crop and Reset Picture act on one picture only.

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Adjust ↘ | Brightness | SS | `image.set_style` `{adjust}` | ✅ | launcher opens Properties › Object › Picture with More… open ✅; menu of five preview tiles (-40 % … +40 %) and Options… (Properties › Object has the exact percent) |
| | Contrast | SS | `image.set_style` `{adjust}` | ✅ | as Brightness (`contrast` in code is the accessibility checker) |
| | Recolour | SS | `image.set_style` `{adjust.recolor}` | ✅ | none, greyscale, sepia, faded (stored as `washout`), the course accent and five duotones, each tile showing the result; photos (PNG, JPEG, WebP, GIF first frame) only, SVG and icons are recoloured from Properties › Object (`course.recolor`) |
| | Replace Picture | SS | `object.update` `{src}` | ✅ | from a file (▾ From Media Library ⛔); a picture of another shape opens the Replace picture dialog (`replace_crop.rs`): Crop to fit (drag and size the kept area, `{crop}`) or Keep picture's shape (`object.set_frame`), one undo step |
| | Reset Picture | SS | `object.set_crop` (clear) + reset size, `image.set_style` `{adjust, reflection, soft_edge, frame: null}` | ✅ | clears the crop, the adjustments, the reflection, the soft edge and any designer frame, back to the picture's own size; one undo step |
| | Save as Picture | S | `ui:media.export` | ✅ | saves the picture file to disk (a download on the web) |
| Picture Styles ↘ | style gallery | LS | `image.set_style` | ✅ | Designer row (18 vector frames) and Classic row (12 primitive combinations), plus Frame colour, Accent colour, Thickness and Remove style; ↘ opens Properties › Object › Style with More… open (border; then picture frame, shape and effects; the adjustments are in Object › Picture) |
| | Picture Shape | SS | `image.set_style` `{shape}` | ✅ | the closed shapes of the shape gallery as a mask; "Rectangle (no shape)" removes it |
| | Picture Border | SS | `image.set_style` `{outline}` | ✅ | colours (course accent first), Weight, Dashes, No Border, Options… |
| | Picture Effects | SS | `image.set_style` `{shadow, glow, reflection, soft_edge, effect_3d}` | ✅ | Shadow, Glow, Reflection (five presets), Soft Edges (five widths), 3-D Rotation (nine presets: Swing Left/Right, Lean Back/Forward, Corner Left/Right, Isometric Left/Right, Table Top), Bevel (Soft Round, Deep Round, Chiselled, Stepped) and Depth (Shallow, Medium, Deep), each pick merged into the picture's current 3-D look, and Options… (Properties › Object has the exact values) |
| Arrange and Align | as Drawing Tools | | | ✅ | |
| Size and Position ↘ | Zoom Picture | L | `image.set_style` `{zoomable}` | ✅ | toggle: the learner clicks, or presses Enter or Space on, the picture to see it enlarged (see "Zoom picture" in `docs/spec/triggers.md`) |
| | Crop | L | `object.set_crop` | ✅ | starts crop mode on the canvas (`crop.rs`) |
| | Position X/Y, Size W/H | N | `object.update` | ✅ | rotation, scale and the rest are in Properties › Object › Size and Position |

## Video Tools › Options

Mirrors Audio Tools plus video specifics.

| Group | Control | Kind | Action | Status |
|---|---|---|---|---|
| Play | Preview | L | `ui:video_opt.play` | ✅ desktop: play or stop the selected video from the start of its kept clip, with trim, removed parts and volume; stops on deselect, another slide, an edit, Preview or timeline Play; drawn disabled on the web (`clip_play.rs`) |
| Video Options ↘ | Volume | LS | `object.set_media` `{volume}` | ✅ wired (main click toggles mute/restore; ▾ picks 0%/25%/50%/75%/100% or opens Properties › Object › Video; dynamic speaker icon) |
| | Video Editor | L | `ui:videoEditor` | ✅ desktop (`video_editor.rs`); disabled on web ("Video editing needs the desktop app") |
| | Replace Video | SS | `object.update` `{src}` | ✅ wired |
| | Export Video | S | `ui:media.export` | ✅ saves the video file to disk (a download on the web) |
| | Show Video: On Slide / In New Window | SS | `object.set_media` `{new_window}` | ✅ wired (On slide / In new window) |
| | Play Video: Automatically / When clicked or triggered | SS | `object.set_media` `{autoplay}` | ✅ ▾ the choices with a check on the current one |
| | Video Controls: None / On hover / Always | SS | `object.set_media` `{controls}` | ✅ wired (None, On hover, Always) |
| | Compression | SS | `object.set_media` `{compression}` | ✅ wired (Course setting, Original, High, Standard, Light) |
| Closed Captions | Add Captions (L), Import / Export ▾ / Delete (S) | | `object.set_captions` | ✅ wired (Captions Editor, WebVTT or SRT import & export, delete) |
| Cue points | Add Cue / Question at time | | `video.add_cue`, `video.add_question_cue` | ⛔ (no ribbon control; cues are added in the timeline) |

## Audio Tools › Options

| Group | Control | Kind | Action | Status |
|---|---|---|---|---|
| Play | Preview | L | `ui:audio_opt.play` | ✅ desktop: play or stop the selected audio from the start of its kept clip, with trim, removed parts and volume; stops on deselect, another slide, an edit, Preview or timeline Play; drawn disabled on the web (`clip_play.rs`) |
| Audio Options ↘ | Audio Volume | LS | `object.set_media` `{volume}` | ✅ wired (main click toggles mute/restore; ▾ picks 0%/25%/50%/75%/100% or opens Properties › Object › Audio; dynamic speaker icon) |
| | Audio Editor | L | `ui:audioEditor` | ✅ wired |
| | Replace Audio | SS | `object.update` `{src}` | ✅ wired, from a file (▾ Record Mic, Text-to-Speech ⛔ here) |
| | Export Audio | S | `ui:media.export` | ✅ saves the audio file to disk (a download on the web) |
| | Compression | SS | `object.set_media` `{compression}` | ✅ wired (Course setting, Original, High, Standard, Light) |
| Closed Captions | Add Captions | L | `object.set_captions` | ✅ wired (`captions_editor.rs`) |
| | Import / Export ▾ / Delete | S, SS | `object.set_captions` | ✅ wired (WebVTT or SRT import & export, delete) |

## Table Tools › Design and Layout

CourseCraft already has the commands.

Table Tools act on the selected cells. Click a cell of a table to select it, then Shift+click
another cell, drag across cells, or press Shift+Arrow keys to select a rectangle of cells. A range
grows to cover all of any merged cell it partly overlaps. The canvas shows the range with an accent
fill and outline. Press Escape once to leave the cells (the table stays selected). While cells are
selected, drag the table by its edge to move it. With no cell selected, the controls act on the
whole table.

| Tab | Group | Controls | Action | Status |
|---|---|---|---|---|
| Design | Table Style Options ↘ | Header Row (K), Banded Rows (K); ↘ opens Properties › Object › Table (More… open) | `table.set_header_row`, `table.set_options` | ✅ wired |
| | Table Styles ↘ | gallery: No Style, then 9 presets (Grid, Light 1–3, Medium 1–3, Dark 1–2) in the theme text, accent and palette colours; a pick clears the cells' own fills and edges; ↘ opens Properties › Object › Table (More… open) | `table.set_style` | ✅ wired |
| | | Shading ▾: theme, palette and recent colours on top, then the colour wheel, then No Fill; the button repeats the last colour and shows it as a bar under its icon | `table.format_cells` `{fill}` | ✅ wired, on the selected cells or the whole table |
| | | Borders ▾: All, Outside, Inside, Top, Bottom, Left, Right, Inside Horizontal, Inside Vertical, No Border, each with a painted icon (`table_border_icons.rs`); Pen Weight and Pen Style (Solid, Dash, Dot, Dash-dot) with line previews, Pen Colour with its swatch; the button repeats the last set used and its icon shows that set | `table.format_cells` `{border, line}` | ✅ wired, on the selected cells or the whole table |
| Layout | Rows & Columns ↘ | Insert Above/Below/Left/Right, Delete; ↘ opens Properties › Object › Table (More… open) | `table.insert_row`, `table.insert_column`, `table.delete_row`, `table.delete_column` | ✅ wired, at the selected cells: with a range, as many rows or columns as it spans, in one undo step (Delete keeps at least one) |
| | Merge ↘ | Merge Cells, Split Cells; ↘ opens Properties › Object › Table (More… open) (Merge right/down, Split cell) | `table.merge`, `table.split` | ✅ wired: Merge Cells joins the selected range (enabled for two or more cells); Split Cells splits the selected merged cell |
| | Cell Size ↘ | Height, Width of the selected cell's row and column (slide px; the others share the rest), Distribute Rows, Distribute Columns; ↘ opens Properties › Object › Table (More… open) | `table.resize` | ✅ wired |
| | Alignment ↘ | Align Top, Centre Vertically, Align Bottom; Cell Margins ▾ (Normal 6, None 0, Narrow 3, Wide 12 px); ↘ opens Properties › Object › Table (More… open) | `table.format_cells` `{valign, margins}` | ✅ wired, on the selected cells or the whole table |

A new table starts with the Medium 2 style in the theme accent, a header row and banded rows.

## Chart Tools › Design

Shown when a single chart is selected. Double-clicking a chart on the canvas opens the Chart Data
Grid (`chart_data.rs`). Properties › Object › Chart (`properties/table_chart.rs`) holds the full
options, axes, series or slice colours (each with **Auto**: the theme picks it), font, text size, text colour and background. While the canvas
shows a further language, double-clicking opens the translations of the chart's texts instead.

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Type ↘ | Chart Type ▾ | LS | `chart.set_options` `{chart_kind}` | ✅ | menu only: Column chart, Stacked column chart, Bar chart, Stacked bar chart, Line chart, Pie chart, Doughnut chart |
| Data ↘ | Edit Data… | L | `ContextOp::ChartEditData` | ✅ | opens the Chart Data Grid modal (plain labels and numbers, paste TSV/CSV, add/delete/reorder, single `chart.set_data` undo step) |
| Elements ↘ | Legend ▾ | SS | `chart.set_options` `{legend}` | ✅ | menu only: Bottom, Top, Left, Right, None |
| | Value Labels | T | `chart.set_options` `{show_values}`, for a pie or doughnut `{slice_labels}` | ✅ | toggles data values on bars, points and slices; the percentages of a pie stay as they are (Properties › Chart chooses None, Value, Percent or both) |
| | Patterns | T | `chart.set_options` `{patterns}` | ✅ | draws distinct patterns on bars to help people who cannot tell the colours apart |
| | Number Format ▾ | SS | `chart.set_options` `{number_format}` | ✅ | menu only: Auto, Integer, Decimal, Percent (optional prefix and suffix live in Properties › Chart) |
| Size and Position ↘ | Position X/Y, Size W/H | N | `object.set_frame` | ✅ | reuses `SIZE_AND_POSITION`; ↘ opens Properties › Object › Size and Position |

## Icon Tools › Format

Shown for a library icon (Insert › Icons, course-model.md › Icons). Properties › Object has the
matching **Icon** section (`icon_ui::inspector_section`): Icon name, Style, Fill, Outline (with
Outline Colour and Outline Width), Background (None, Circle, Square, Rounded Square) with Background
Colour, Padding and Background Border. Every edit there is one `icon.set`.

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Icon | Change Icon | L | `ContextOp::IconChange`, then `icon.set` `{name}` | ✅ | opens the Icons window on this icon; size, colours and triggers stay |
| | Filled, Outlined, Round, Sharp | S | `icon.set` `{style}` | ✅ | on for the selected icons' style; disabled when an icon lacks the style |
| Icon Styles ↘ | Icon Colours | L | `UiAction::PanelAt(Properties, ObjectKind)` | ✅ | opens the Icon rows of Properties › Object › Behaviour (fill, outline, background colours) |
| | No Background, Circle, Square, Rounded Square | S | `icon.set` `{background}` | ✅ | keeps the background colour; a new background is white with 20% padding |
| Arrange and Align | as Drawing Tools | | | ✅ | Rotate holds the flips (`object.set_rotation`, `object.flip`) |
| Size ↘ | Position X/Y, Size W/H, rotation; More…: scale, aspect lock, flips, position from, lock | N | `object.set_frame` | ✅ | ↘ opens Properties › Object › Size and Position |

## Spotlight Tools › Format

Shown when the selection holds a spotlight (course-model.md › Spotlight). It edits the one
spotlight in the selection, so Ctrl-click the objects to light up while the spotlight stays
selected, then press **Link Selected**. Two spotlights selected are not one to edit: the controls
are disabled with "Select one spotlight". Insert › Spotlight adds one (ribbon.md › Insert), and the
canvas outlines a selected spotlight's holes. A linked spotlight has no move or resize handles on
the canvas (its frame follows its targets; move the targets instead); a standalone spotlight keeps
them.

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Targets | Link Selected | L | `spotlight.set_targets` (current + the other selected objects) | ✅ | a whole selected group links by its group id; disabled with its reason when nothing else is selected or an object sits in a scrolling panel |
| | Unlink | S | `spotlight.set_targets` `[]` | ✅ | the spotlight becomes standalone on its frame |
| | Linked Objects ▾ | SS | — | ✅ | the targets' names (or ids) |
| Veil | Veil Colour ▾ | SS | `spotlight.set_style` `{veil}` | ✅ | colour picker |
| | Opacity | N | `spotlight.set_style` `{opacity}` | ✅ | 0–100 % |
| | Padding | N | `spotlight.set_style` `{padding}` | ✅ | 0–200 px |
| Hole | Match Object, Rectangle, Rounded, Ellipse | S | `spotlight.set_style` `{hole}` | ✅ | drawn only for a linked spotlight; on for the current outline |
| | Change Shape ▾ | SS | `object.update` `{kind}` | ✅ | drawn only for a standalone spotlight: Rectangle, Rounded Rectangle, Oval, Triangle, Diamond, Hexagon, Octagon, Heart |
| Reveal | Reveal Effects gallery | G | `object.set_animation` `{which: entrance}` | ✅ | None (removes the effect) and the four `SPOTLIGHT_EFFECTS` (Appear, Fade in, Grow, Close in); each tile is drawn by `sample_spotlight_effect` and plays on hover, looping on the canvas too; a pick keeps the duration and easing and plays it once on the canvas |
| | Duration, Easing ▾, Preview | N, SS, S | `object.set_animation` | ✅ | Duration in seconds; Preview plays it once on the canvas: the veil and holes at the effect's sample, targets at rest (`spotlight_preview_sample`), the veil hidden again after it |
| Hide | Hide Effects gallery | G | `object.set_animation` `{which: exit}` | ✅ | Disappear, Fade out, Open, Close |
| | Duration, Easing ▾, Preview | N, SS, S | `object.set_animation` | ✅ | as Reveal |

## Question Tools › Design

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Feedback | Feedback Layouts | L | `ui:view.feedback_layouts` | ✅ opens the Feedback Layouts view |
| Display | Feedback ▾: By question / By choice / None | SS | `question.set_feedback_mode` | ✅ | menu only; By choice (multiple choice and true/false) gives each choice the correct or incorrect layer; in the question form, a feedback text several answers use says which ones share it, and **Separate text for** *answer* copies the layer for that answer (one undo step); By question takes the layers off the choices, None clears every layer reference (no layer is deleted, and switching back reconnects the existing Correct/Incorrect/Try Again layers by name instead of creating duplicates); the check mark follows the layer references (`Question::feedback_mode`); every switch is one undo step |
| | Shuffle: Answers / None | C | `question.set` `{shuffle}` | ✅ | Shuffle Answers toggle for multiple choice, multiple response and true/false; disabled with its reason on the others (word bank, sequence and matching are "Shuffled each attempt", the rest have no answers to shuffle) |
| | Results Slide ▾ | SS | `results.insert` | ✅ | menu only: Insert results slide (after this slide) and Go to each existing results slide. A question has no field naming its results slide (every graded question counts toward the one quiz score), so there is no `question.set {results}` |
| Scoring | Score ▾: By question / By choice / Partial credit | SS | `question.set` `{scoring, choices[].points}` | ✅ | menu only, offering what the kind allows (`Question::scoring_options`; only By question for fill in, numeric and freeform, which are right or wrong as a whole); By choice on a question whose choices are all worth 0 prices the correct choices (`Question::set_scoring`) |
| | Attempts ▾: 1, 2, 3, 5, Unlimited | SS | `question.set` `{attempts}` | ✅ | menu only; any other number is set in the Question panel or the form; on a survey question (which locks after one submit) the menu shows "This question is not graded" instead |
| View | Form View, Slide View | T×2 | `ui:question.form_view` (session setting, not in the course) | ✅ | pressed for the current view; also the Form View \| Slide View buttons in the Question panel |
| Question | Edit Question | L | `ContextOp::QuestionPanel` | ✅ | opens the Question panel; the group is called Question in the ribbon. Insert Question has no ribbon control (⛔, not drawn) |

**Question panel, placing text and answers.**
On the canvas the drawn question text of every kind of question is an item, and so are its answers:
each row for multiple choice, multiple response, true/false and likert, the whole block for fill in,
numeric, short answer, essay, sequence, matching and word bank. An object over an item keeps the
click when it is the smaller of the two. A picked item or hotspot region moves with the arrow keys
(Shift: larger steps, one undo step each), Escape lets go of it, Delete removes a hotspot region, and
a double-click on the text or the answers opens the Question panel. On an item: click one to pick it
(a dashed outline shows on all of them while no object is selected), drag to move it, drag a
handle to resize it; each drag ends in one undo step (`question.set_prompt_frame`,
`question.set_choice_frame` or `question.set_rows_frame`). The Question panel's Choices line has
**Reset layout** (`question.reset_layout`), disabled with "Nothing has been moved" until something was
placed (the kinds without choices show it under their answers once something was moved), and
each answer has a **Use text box…** picker (`question.set_choice_object`) listing the base-layer
text and button objects that are free (no click trigger, not draggable, not used by another answer
or as the prompt object) plus None; while the slide has nothing to offer, one disabled line under the
answers reads "Use text box… (add one first)", with the reason (add a text box or button to the slide) on hover (the docked panel
is short, so there is no row per answer). Picked handles show the same resize cursors as objects. An
answer drawn by a text box has no canvas item of its own: the text box is an ordinary object.
For multiple choice and multiple response, **The learner picks objects on the slide**
(`question.set_options {pick_on_slide}`) drops the radio buttons and check marks; the pickers then
also list pictures, icons, shapes and animations. For numeric questions, **How many: the answer is a
count** (`how_many`) asks for a whole number. Every kind has **Limit the time for this question**
(`time_limit_s`) with its minutes and seconds, beside the points off.

The Question panel carries a **Form View | Slide View** toggle (wide panel: right of Remove question's row in the Settings column header; narrow panel: beside Remove question).

**Several question slides at once.** With two or more slides selected and at least two questions
among them, the Question panel shows **{n} questions selected** instead of the one-question form:
Points, Points off when wrong, Attempts (0 = unlimited), Shuffle and Limit the time. A value the
questions disagree on shows **Mixed**; a setting only some of the questions have says **Applies to
{n} of {m}** (survey, practice and per-answer questions have no whole-question points, survey and
practice questions have no points off, survey questions have no attempts, and only multiple choice,
multiple response and true/false have Shuffle; slides without a question are left alone). Only the
setting the author touches is sent, to all selected questions
through `question.set_many` as one undo step; opening the panel writes nothing. Turning a mixed
**Limit the time** box on gives the 60 s default only to the questions without a limit while
keeping existing limits. Typing still waiting
in the one-question form is saved to its own slide before the panel changes over, and a value typed
in a multi-question field commits to the exact questions selected when typing began even if the
selection changes first (Escape cancels). When several
question slides are selected, the slide list's context menu has **Question settings…**, which opens
the Question panel. Question-bank slides cannot be selected together in the list, so the panel
edits one at a time there; `question.set_many` still changes bank questions.

## Question form view (Question tab)

| Group | Controls | Status |
|---|---|---|
| Clipboard | Cut, Copy, Paste | ✅ |
| Text | Bold, Italic, Underline, Spelling | ✅ |
| Feedback | Feedback Layouts | ✅ |
| Display, Scoring | as Question Tools › Design | as there |
| AI | Edit Question, Insert Question | ⛔ |
| Insert | Media ▾, Audio ▾ (per question/feedback) | ✅ (in the form body) |

✅ Built (M41). Form View replaces the canvas area (`question_form::show`, called from
`Editor::canvas_body`) while the selected slide is a question slide in the ordinary slide editor;
Master View, Feedback Layouts, the Course Map and draw slides keep their own views. Form View or
Slide View is remembered for the editor session only (`ui.question_form_view`), never in the
course. The form shares the Question panel's buffers: a field edit is one `question.set`, adding,
removing or re-pointing runs the existing structural commands, so every edit is one undo step.
Question Tools › Design stays as the strip (the Question tab with its own groups is not drawn).

Body layout, top to bottom:
- **Question text** box, then the **Insert** row (M41): **Media ▾** (Picture…, Video…) and **Audio ▾** (Audio clip…) add a normal picture, video or audio object to the question slide's base layer at a free spot (clear of the question text, the answer rows and the other objects; the bottom-right corner when there is none), through the existing file pickers and `object.add`; a video or sound longer than the slide lengthens it, as in Slide View. What the base layer has is listed under the row (kind, file, an Alt text field for a picture, Remove); a hotspot question's own image is not listed. The ribbon is the Question Tools › Design strip while the form is open (the Question tab is not drawn), so the Insert row sits in the form body.
- **Answers**, by kind. Multiple choice, multiple response, true/false and likert get a grid with
  rows A, B, C… and the columns **Correct** (radio or checkbox; none for likert), **Choice text**,
  **Picture**, **Feedback layer** (only while feedback is by choice) and **Points** (only while
  scoring is by choice), plus move up, move down and remove, and **+ Add choice**. Sequence, matching, fill-in,
  numeric and word bank show the Question panel's own rows for that kind in the wide form (items in
  correct order, left and right of each pair, accepted answers, sentence with blanks); they have no
  Correct, Feedback layer or Points columns, because those kinds grade as a whole. Hotspot,
  drag and drop and freeform show a note that their answers are edited on the slide.
  The **Picture** cell (M41): **Add picture…** opens the image picker and sets the answer's picture
  (`question.set_choice_picture`; one undo step, replacing a picture keeps its alt text); once set,
  the cell shows the file, an **Alt text** field (one command per edit) and Remove. An answer drawn
  by an object on the slide shows "Drawn by a text box" (or "Drawn by a button") instead of Add
  picture, and an existing picture on it shows "Not shown: an object on the slide draws this
  answer", because that answer's picture is not drawn.
- **Feedback and branching** grid, rows Correct and Incorrect (feedback by question; one row per
  choice A, B, C… for feedback by choice) and Try again (when attempts is not 1 or the question has a
  Try Again layer); none when feedback is None. Columns: **Layer** (a picker; per choice, the layer is
  picked in the choices grid), **Feedback text** (the text of the layer's first text object, edited
  with `text.set`; "—" when the layer has none), **Media** (M41: the layer's pictures and audio
  clips, each with Remove, and an **Add ▾** menu with Picture… and Audio clip…; a picture gets an
  Alt text field; "—" without a layer; added as ordinary objects on that layer with `object.add`,
  and an audio clip autoplays, so it plays when the layer shows), **Go to** and **Points**. Go to is the jump after the
  layer: Stay on slide, Next slide, Previous slide or a slide, kept as a `jump_to_slide` trigger on the
  layer that fires when the layer's own timeline ends (`trigger.add`, `trigger.update`,
  `trigger.delete`); only that trigger is read as the Go to (a button's click jump on the layer is
  the author's own and is never shown or removed as a Go to); it is the same trigger the Triggers
  panel shows. Points: the question's points on
  the Correct row (editable; the total across the choices when scoring is by choice), 0 on Incorrect,
  and "—" on Try again; by choice, each choice's own points.
- **Display and scoring**: Feedback (By question / By choice / None; also on survey questions,
  which use their correct layer), Shuffle, Attempts (hidden on survey questions, which lock after
  one submit), Points, Score (By question / By choice / Partial credit) and Practice, as ordinary
  controls.

Left out: the Question form tab's own groups (the Design strip stays), and video on a feedback
layer (a picture or an audio clip only; a video can still be added to the layer in Slide View).

## Slide Master tab

Master View keeps the bottom Triggers and States panels: they edit the master's own triggers, states and interactive objects, and every slide using the master plays them (`docs/spec/triggers.md`). Question stays hidden.

Master objects can carry custom paragraph entrance times. The Animations tab previews those times on the master, and learner playback samples them on the slide's clock.

| Group | Control | Kind | Action | Status |
|---|---|---|---|---|
| Edit Master | Insert Slide Master | L | `master.add` | ✅ wired |
| | Insert Layout | L | `master.add_layout` `{master}` | ✅ adds an empty layout under the selected master (under its master when a layout is selected) and selects it; one undo step |
| | Duplicate Layout | S | `master.duplicate_layout` `{layout}` | ✅ copies the selected layout under the same master and selects the copy; disabled with "Select a layout first" on a master |
| | Delete | S | `master.delete` | ✅ wired, asks first when slides use the master |
| | Rename | S | `ui:rename` | ✅ wired, renames a master or a layout in the masters panel |
| | Preserve | T | `master.update` `{preserve}` | ✅ toggle, pressed while the master is preserved; a lock mark on preserved masters in the masters panel, whose **Delete unused masters** action (asking first, with the count) keeps them |
| Master Layout | Insert Placeholder | LS | `master.add_placeholder` `{kind}` | ✅ ▾ Text, Picture, Media, Content (the button itself inserts Content); the placeholder draws dashed with its kind label in Master View |
| | Title | K | `master.set_title_placeholder` `{enabled}` | ✅ checkbox, pressed while the master has a title placeholder; unticking removes it |
| Edit Theme | Themes | G | `course.set_theme` | ✅ the theme gallery applies complete colour sets. The Theme colours window edits the named colour slots; Create New Theme Fonts sets the heading and body fonts and weights. |
| | Colours / Fonts | SS | as Design | as Design |
| Background ↘ | Background Styles | SS | `slide.set_background` | ✅ as on Design (`↘` opens Properties › Slide › Background) |
| | Hide Background Graphics | K | `slide.update` `{hide_master_graphics}`; in Master View `master.update` `{hide_master_graphics}` | ✅ outside Master View the same toggle as Design › Background; in Master View it is the selected layout's own flag (pressed while the layout hides its master's objects), disabled on a master with "Select a layout: a master has no master graphics to hide" |
| Close | Close Master View | L | `ui:view.slide` | ✅ wired |

## Feedback Layouts tab

✅ Built. The Feedback Layouts view is a mode of Master View: the left panel lists Correct,
Incorrect and Try again (the layouts of the course-wide hidden slide `feedback_layouts`), the canvas
edits the chosen layout with the normal Insert and Home tools, and what makes no sense there (slide
transitions, the question panel, slide-level settings) is hidden as in Master View.

| Group | Control | Kind | Action | Status |
|---|---|---|---|---|
| Edit Layout | Reset Layout | L | `feedback_layouts.reset` `{kind}` | ✅ restores the built-in design of the chosen layout |
| | Apply to Existing Questions | L | `feedback_layouts.apply` `{kind}` | ✅ asks first and says how many questions change; one undo step |
| Close | Close Feedback Layouts | L | `ui:view.slide` | ✅ |

Entering the view creates the layouts when the course has none (`feedback_layouts.init`, one undo
step). Slide Master, in this view, switches to the masters.

## Preview tab (preview window)

| Group | Control | Kind | Action | Status |
|---|---|---|---|---|
| Close | Close Preview | L | `ui:preview.close` | ✅ |
| Preview | Select | LS | `ui:preview.scope` | ✅ This Slide / This Scene / Entire Course |
| | Replay | LS | `ui:preview.replay` | ✅ ▾ Replay Slide, Replay Scene, Replay Course |
| | Edit Slide | L | `ui:preview.edit` | ✅ closes the preview and opens its current slide in the editor |
| | Inspect | L | keys F2, F3, F4 in `preview.rs` | ✅ effect log (F2), variables (F3) and "Why?" (F4) side panels; no ribbon action id |
| | Device | combo + S | `ui:preview.device` | ✅ Desktop, Tablet or Phone, and Rotate for landscape or portrait; remembered on this computer |
| (right) | Settings ⚙ | S | `ui:preview.settings` | ✅ `preview_settings.rs`: when the preview opens, Open in full screen, Start with the sound off, Open the side panels used last time; saved with the author's preferences, never in the course |

## 360° image editor

🚫 Not planned. Not drawn: there is no 360° object to select, so its tabs never appear.
