# Shell, panels, context menus and dialogs

> Part of [the ribbon plan](README.md). Status marks as in README.

## Window layout

Top to bottom:

1. **Title bar** with the quick access toolbar (QAT) on the left and the document title centred:
   `<course name>* - CourseCraft`. The asterisk marks unsaved changes.
2. **Tab strip** (File + tabs + contextual tabs; help `?` at the far right).
3. **Ribbon** (one row of groups, about 95 px; can be collapsed to the tab strip).
4. **View tabs row**: Course Map tab, pinned slide tabs (closable ×), at most one italic preview tab for the currently selected slide (pinned on double-click or edit, not undo/redo or new/duplicated slides), horizontal scroll with ‹ › buttons on overflow, and breadcrumb tabs for sub-editors. Right side: preview device toggles and a settings gear.
5. **Work area** (layout: [panels.md](panels.md) › Default layout): Slides panel (left), canvas (centre), one tab group with Properties, Triggers and, on a question slide, Question (right column) over Slide Layers, and Timeline, States and Notes under the whole canvas. In the Course Map the map takes the room, with Properties at the right. The canvas has a work area around the slide:
   objects outside the slide draw faded (about a quarter of their strength, also the part of an object that crosses the edge) and edit there, View › Show objects off the slide hides them,
   and learners, Preview, thumbnails and exports stay clipped to the slide.
6. **Status bar**.

| Element | CourseCraft today | Status | Work |
|---|---|---|---|
| QAT: Save, Undo, Redo, Customize ▾ | Save, Undo, Redo, Undo History, pinned ribbon buttons, and Customize ▾ left of the ribbon tab strip (`ribbon/mod.rs`): right-click ribbon buttons to Add/Remove, right-click QAT buttons to Remove, Customize ▾ menu with Reset, persisted in prefs | ✅ | |
| Title `name* - App` | window title | 🟡 | add the `*` |
| Menu bar | drawn only when Preferences › Appearance › Ribbon is off; with the ribbon, File is the File page and every other item has a ribbon home (ribbon.md › Where the menu bar went) | — | delete the code with the flat toolbar (step 4) |
| Flat toolbar | `toolbar.rs`, drawn only when Preferences › Appearance › Ribbon is off | — | its buttons are on Home, Insert, Slides and View; its Object, Animations, Slide and Course toggles pick the tab of the Properties panel (which draws its own tab row whenever the ribbon is on or docking is on); delete the code with the menu bar (step 4) |
| Collapse ribbon (Ctrl+F1, double-click a tab) | double-click the open tab, Ctrl+F1 (not while a dialog or text field has focus); a click opens a tab and never collapses | ✅ | |
| File page = start screen (left action column, Recent with thumbnails, news) | `file_page.rs` from the File tab and on launch (accent column with 2 px active indicator bar and pressed/selected-hover states, Start with the welcome screen's content, Recent with first-slide thumbnails, Import, Export, Translation, Fonts) | 🟡 | news |
| Tooltips: name, shortcut, one sentence | `ribbon/mod.rs`, `ribbon/help.rs`: every visible ribbon control, split menu item, gallery and group `↘` launcher shows name, shortcut (shortcuts table and engine registry) and one sentence | ✅ | |
| View tabs row with open slides | `doc_tabs.rs`: Course Map tab, pinned slide tabs, and one italic preview tab (pinned on double-click or edit; × closes; closing the shown one shows its neighbour, the last one the map; horizontal scroll with ‹ › buttons on overflow) | ✅ | breadcrumb tabs for sub-editors |
| Device toggles in view row | — | ⛔ | they set the preview device |
| Panels undock / float / dock back | docked by default (`dock.rs`); View › Panels closes and reopens; saved in prefs; Timeline, States, Triggers, Variables, Question and Notes are dock panels of their own, and Slide Layers sits beside them; undocked floating panels (`panels.rs`; with docking off, Grid and Guides and AI) enforce a 240×160 px minimum size, can be dragged out of the app window into their own OS window (desktop; off on Wayland, which reports no window positions), and keys typed there reach the editor's shortcuts. The layout is plain splits with craft-ui's side-edge zones (no dock columns): dropping a panel on the thin band along the window's bottom or top edge gives it a row across the whole width (the Timeline under Slides, canvas and Properties), on the left or right edge a full-height column; layouts saved with dock columns are converted on load | ✅ | — |
| Check Course window | `status.rs`: validation issues (with Logic Guard one-click fixes) and accessibility findings, in a dialog with side categories (Problems, Accessibility, Check by hand; the first two with their count), each a button to its place; notes draw in secondary text, never block publishing, and any issue or finding with objects (such as the once-per-slide off-slide-objects note) lists a compact **Jump to this object** button under it that selects the object's slide and layer, selects the object and scrolls the canvas work area straight to it; at the left of the footer the Course report row (`course_report_ui.rs`): **By slide**, **Copy report** (Markdown), **Save report…** (`.md`) and **Save JSON…**. The report is checked for the Publish dialog's standard and includes the latest Test course run when it belongs to this revision and standard | ✅ | — |
| Status bar: Slide n of m, size, theme | `status.rs`: Slide n of m (or Master view / Feedback layouts / Question bank), slide size pill (opens Slide Size), theme name pill (opens Theme), check chip in words ("No problems", "2 things to check"; it leaves out advice about unfinished work, such as an empty new slide or layer or a course with no Finish button yet, which Check Course and Publish still list; accent fill and border while Check Course is open), 5 s toasts (truncated with … and full hover; clicking an error opens error history), finished export banners with Dismiss `×` | ✅ | |
| Status bar: view buttons, zoom %, slider, fit | `status.rs`: Fit button, zoom % button (resets to 100%), and zoom slider with − and + buttons for both Slide View and Course Map | ✅ | |

**Drag cursors.** Hovering a draggable slide thumbnail (Slides, Course Map), a Slide Layers row body, or a table inner border previews its drag cursor (an open hand to grab, or column/row resize arrows on table borders). While a drag is active, the pointer keeps its cursor even when it leaves the handle that started the drag: a closed hand to move, rotate or pan, Copy for an Alt-drag duplicate, the matching resize arrow (turned with the object) for a handle, and column or row arrows for a table border. Canvas, crop, rulers and guides, timeline bars and handles, Slides, Course Map, Slide Layers and Focus Order rows all follow this.

## Panels

### Scenes panel (left)

| Feature | Status | Notes |
|---|---|---|
| Scene combo; mouse wheel switches scenes | ✅ | `show_scene_combo` in `slides.rs`; shown with two or more scenes; the wheel steps one scene per notch, clamped |
| Thumbnails numbered `scene.slide Title` | ✅ | |
| Flow arrows between slides; link icon at the end | ✅ | `slide_flow.rs` (pure, capped) from the course map: jumps and slide links; View › Flow arrows |
| Right-click: New Slide ▸ layouts, Apply Layout ▸, Duplicate, Delete, Rename, Preview, Set as start slide | ✅ | **Apply layout** ▸ lists each master and its layouts (`show_layout_choices` in `slides.rs`) and applies to every selected slide; **New slide with layout** ▸ (same list, after this slide) and the New Slide ▾ menu add on a layout through `slide.add_with_layout`; New slide after stays a plain `slide.add` |
| Masters panel (Master View): masters and, indented under each, its layouts | ✅ | `master_panel_rows` in `slides.rs`; a layout's thumbnail draws its parent underneath; the ⋯ menu has Rename, **Insert layout** (on a master), **Duplicate layout** (on a layout) and Delete (asks first, counting slides on the master and its layouts) |
| Undock | ⛔ | |

### Course Map

✅ exists (`course_map.rs`). Parity items: scene cards with a header menu ▾ ⛔, start-section flag ✅ (a small flag on each scene's start slide and on the course start slide, in the Course Map and the navigator; **Set as start slide** in the slide right-click menus of both sets it),
scene name, slide count and + (new slide at the end of the scene) on each card ✅, zoom (status bar, Ctrl/⌘ + wheel, pinch), Fit (also when the map is first opened), collapsible scene cards ✅ (`course_map_view.rs`; editor state only), jump lines for the selected slide and the one under the pointer, or for all with **Show all lines** ✅ (`course_map_lines.rs`: they run between and above the cards, never across a thumbnail), double-click a scene title to rename it ✅, double-click a slide's title to rename it inline in the map ✅ (the same inline rename starts with `F2` while a slide is selected), double-click a slide's thumbnail opens and pins a
slide tab ✅ (Enter opens it in the preview tab; single-click selects it). Entering the Course Map or selecting a slide on it focuses the Slide tab of Properties in the right panel (`PropertiesTab::Slide`):

| Field | Values | Action | Status |
|---|---|---|---|
| Slide advances | By user / Automatically | `slide.update` `{advance}` | ✅ |
| When revisiting | Automatically decide / Resume saved state / Reset to initial state | `slide.update` `{revisit}` | ✅ |
| Hide from navigation | checkbox | `slide.update` `{hide_from_menu}` | ✅ |
| Mouse cursor | current cursor + Change… (opens the Mouse dialog: built-ins, picture from media or import, hotspot picker) | `slide.update` `{cursor}` | ✅ Properties › Slide row; editor canvas keeps the authoring cursor, Preview shows the slide's |
| Buttons: Prev, Next, Submit | checkboxes | `slide.set_player_overrides` | ✅ |
| Swipe: Prev, Next | checkboxes (Course default / On / Off, like the other player rows) | `slide.set_player_overrides` | ✅ Properties › Slide, "Player on this slide" rows |
| Player features | Player defaults / Custom | `slide.set_player_overrides` | ✅ |

### Timeline / States / Notes (bottom)

CourseCraft has Timeline (`timeline.rs`), States (`states.rs`, M29) and Notes. Parity items:

| Feature | Status |
|---|---|
| Tabs Timeline, States, Notes; collapse to a one-line bar; undock | ✅ (docked: Timeline, States and Notes undock as dock panels; Slide Layers, Triggers, Variables and Question are in the right column; the ⌄ at the end of the tab strip folds the bottom panel to one line under the canvas with the names of its tabs, one click opens it again at the tab that was in front, and side panels collapse to slim rails, persisted in preferences) |
| Eye and lock columns | ✅ (`object.hide_in_editor`, `object.lock`) |
| Double-click a row to rename | ✅ |
| Bars with entrance/exit wedges; drag start, end, ends | ✅ (a selected bar's entrance and exit lengths drag from handles on their strips; dragging a bar left or right moves every selected object with it, in one undo step; when the selection is one group, the bar of a member still moves only that member) |
| Bars show the object's kind icon and text preview | ✅ |
| Horizontal scrollbar under the track | ✅ |
| Expand ▸ for paragraph build steps | ✅ (collapsed objects show start ticks; expanded rows have draggable, keyboard-adjustable starts and a cue alignment menu) |
| Cue points: **C** while playing, snap, Add Cue Point at Playhead | ✅ (`slide.add_cue`; `C` works during playback even when the Timeline is not focused, provided no text field or modal has focus, and also with the timeline focused while paused. Ruler cues display sequential numbers (1, 2, 3, …), and snapping to a cue or transcript word draws a vertical snap guide across the tracks. Cue edits preserve playback.) |
| Timed word strip under transcribed audio/video clips | ✅ (`timeline_transcript.rs`: a **Transcript** row directly below each clip with a transcript sidecar; three zoom levels — single words at ≥80 px/s, whole sentences at 25–80 px/s, and the first 2–3 words of each sentence below 25 px/s; clicking a word seeks the playhead there without changing the selection; dragging an object start/end, a bullet start, or a slide/layer or video cue within snap distance lands exactly on a word start, and holding Shift disables word snapping; right-clicking a word — or `Shift+F10` on a focused word — opens the word menu below without changing the selection or the focused bullet; words in a clip's removed parts are not shown and the rest sit at their clip time, right after each join) |
| Header: Play/Pause and duration | ✅ |
| Stop button, zoom control | 🟡 (Stop button built in `timeline.rs`; zoom is pinch or wheel plus the scrollbar) |
| Row right-click menu (below) | 🟡 |

Notes tab: per-slide text, background follows the player colours, optional learner-facing tab
(Player › Menu › Transcript) 🟡 — notes exist; check the player tab and the background.
Rows restack by drag and groups expand with ▸ ✅ (verify group rows).

States tab: leading `Edit state` / `Done` toggle at the start of the header (alongside the canvas banner's `Done editing` button), Initial state combo, one card per state, whole at the default panel height (built-in states show a translated name such as `Hover` or `Drag over`, custom states the name as typed; stored names do not change), then the **+ Add state** tile, the one way to add a state: its menu lists the built-in states the object lacks (`Drag over` on drop targets only), then **New state…**, which asks for a name in the tile (the strip shows whole cards only; in a panel too narrow for a card, the tile and the state's fields together, the tile gives way to **Add state** in each card's menu), `Auto` pill badges with hover tooltips on automatic built-in states (`hover`, `down`, `visited`, `selected`, `disabled`, `drop_correct`, `drop_incorrect`, `drag_over`), a confirmation modal when renaming a built-in state to a custom name (and a non-blocking status notice when renaming a custom state to a built-in name), and **Add states from pictures…** in the same menu for picture objects (imports multiple pictures in one undo step, automatically matching built-in state names such as `hover`, `down`, `visited`, `selected`, `disabled`, and drag states from file names) ✅ (M29, M93, M96). Hovering a state card outside Edit-State Mode previews that state on the canvas without changing selection or history. Edit-State Mode works on `Normal` as well as custom states, and clicking another state card or adding a state while in Edit-State Mode switches editing to it without leaving the mode. The Edit-State Mode banner includes a **Dim other objects** toggle (on by default, remembered per session; the colour eyedropper always samples undimmed colours). Double-clicking an object while one of its custom states is showing enters Edit-State Mode for that state, so the typed text goes to the state (GitHub #33), and changing a state's wording preserves its formatting.

### Comments panel

View › Comments (`comments_panel.rs`, dock panel `Panel::Comments` in the Workspace family; it also floats when docking is off). The review comments in the course, grouped by slide in course order with a "Slide deleted" group last and a count on each heading; replies indent under the comment they answer. Filters for status, reviewer and round plus a search box, with a "Showing X of Y comments" count and **Clear filters**. Every row shows reviewer, date, round, status and time at normal visibility. Clicking a comment (or its reviewer button, the keyboard path) selects its slide and layer, moves the timeline playhead to its time and highlights its pin; a comment on a deleted slide keeps the selection and shows a note instead. Actions per comment: set status (`comment.set_status`), Reply (`comment.reply`, one undo step; the name defaults to **Your name** in Preferences and can be edited in the reply box), and Delete (asks first, then `comment.delete`, undoable). **Export comments (CSV)** writes every comment through the save picker (`comments.export_csv`, `SaveText`). Right-to-left comment text aligns right. The panel has no keyboard shortcut of its own; its controls are ordinary buttons, combos and text fields.

The canvas shows a numbered pin for each positioned comment on the shown slide and layer (a comment on another layer pins only while that layer is shown), coloured by status, and the timeline ruler shows a coloured mark at each timed comment's time on the shown slide and layer. Hovering a pin or mark shows the comment text; clicking one jumps to the comment and opens this panel on it. Pins that would overlap step aside so none is hidden, and a highlighted comment's pin or mark carries an outline. Pins and marks are editor chrome: they are never selected or moved like slide objects, never reach Preview, thumbnails or any published package, and a pin's stored spot (slide pixels) scales with the slide when the slide size changes (`course.set_slide_size` scale and fill modes). **View › Show comments** shows or hides both together; it is on by default while the course has open comments and is editor state only, not saved in the course.

### Right panel

| Feature | Status | Notes |
|---|---|---|
| Panel tabs: Slide, Comments, AI | 🟡 | Slide ✅ (a tab of Properties), Comments ✅ (its own dockable panel, below), AI ⛔ (chat with the connected agent) |
| Triggers (a tab beside Properties in the right column; the tab shows the count, "Triggers 5"): the header names the slide or layer the triggers are on and holds **+ Add trigger**, **Variables** and, once triggers are copied, **Paste**. From three triggers on, a row with the filter box and one grouping menu (No grouping, By object, By event) follows. Each trigger is its action, then "When …" and, with a condition, "If …" indented below it; the lines wrap and are never cut, and their links work on every line (formatted from localized whole-sentence templates so translations can reorder clauses freely). Edit, Up, Down, Delete and ⋯ stand beside the text in a wide panel (on the row under the pointer and the selected row) and on a line of their own under the selected row in a narrow one. The selected object (or interactive group) highlights its rows: rows whose event object it is get an accent tint and a 3 px accent bar, rows whose actions or conditions name it get a lighter tint, and with By object chosen its group header is highlighted. The list scrolls the first highlighted row into view once per selection change, only when the Triggers panel is already visible; the panel is never opened or switched to | ✅ | `triggers.rs`, `triggers_inline.rs`; `ui_polish_triggers_tests.rs` |
| Sections Object / Slide / Layer / Player triggers, sentence rows with inline links | ✅ | |
| Variables: Course (n) and Built-in (n) views with one search box, and **Open in window**, which moves the same table to a wide, resizable window until it is closed or **Show here** is pressed. Course: **+ Add variable** opens a small form (name, type, initial value; Enter adds, Esc cancels); then Name (double-click or ✎ renames everywhere), Type (locked with the reason while triggers, conditions or objects use it), Initial value, Uses, and Duplicate, Copy `%Name%`, Delete (disabled with the reason while used). A panel too narrow for the table shows each variable on two lines, its name and ⋯ menu above its type, initial value and uses; built-in variables wrap their description there. Built-in: grouped by Course, Scene, Slide, Menu, Question, Quiz, Learner, Player with type, uses, description and Copy `%Name%`. In Master View the panel stays with both views: master triggers set course variables, and built-ins such as `%Slide.Reference%` are filled per slide. Every variable picker in the trigger editor lists the course's variables, then the built-ins under their group headings with descriptions as tooltips | ✅ | `variables.rs` (`variable_choices` is the shared picker) |
| Slide Layers: base last, eye, New, Duplicate, Delete, properties ⚙. The layer chips above the canvas show only on a slide with layers; the **Base slide** choice beside them (Show, Dim, Hide) is the one control for how the base slide shows while a layer is edited. The first layer is added from this panel or Insert. Selecting a layer shows only that layer and the base slide; every other layer is hidden. Properties then shows that layer's settings ([panels.md](panels.md) › Properties panel). An eye is off by default and is manual: turning it on draws that layer beside the focused one, faded. The focused layer's eye is always on. The eyes clear when the slide changes; the base view never shows layers | ✅ | `layers.rs` |
| Properties (tabs Object, Animations, Slide), the first tab of the right column | CourseCraft extra | ✅ One dock panel `properties` (title Properties) with the tab row Object, Animations, Slide (✅, step 2) replaces the Format / Animate / Slide / Course inspectors. Each tab is a list of sections that collapse (chevron header) and remember it per section across selections and sessions (layout prefs); a section that does not apply to the selection is not drawn, and a launcher aimed at one shows a hint instead ("Select a picture to change its settings"). Object: name with the kind's icon and opacity first, then Style, Text, Size and Position, Picture / Video / Audio, Table, Behaviour, Question, States, Accessibility, Advanced (ID last); the align icon bar is gone (Arrange holds it). Animations: Entrance, Emphasis, Exit, Motion paths, Transition. Slide: General, Background, Player on this slide, Draw, Question, Notes. Course-wide settings have windows of their own: Player, Course Info, Theme colours and Publish (step 11). Tab names are always whole (smaller type, then a second row, at narrow widths). A layout saved before the current layout generation is reset once to the default, with a status message. Animations and Slide (✅, step 8): the Animation, Transition and Slide Properties panels are folded in; Entrance › More… holds the paragraph entrance times (edit, preview, reset to even spacing), Transition › More… Apply to All, General › More… Use the title on the slide, Background › More… Hide background graphics, Player on this slide the swipes (common rows); Animations ↘, Transitions › Timing ↘, Slides › Slide ↘ and Background ↘ open them. Accessibility (✅, step 9): Object › Accessibility (Description, Decorative; More…: Focus order, Bulk alt text…) and Slide › Accessibility (the slide's focus and tab order; More…: Check contrast of the selected object); the context menu's Accessibility… opens the Object one. Text and Style (✅, step 7): Text and Shape Style are folded in; Object › Text › More… holds Character, Paragraph and Text Box, Object › Style › More… the fill and outline details, effects and the picture frame and shape; Home › Font ↘, Paragraph ↘, Drawing ↘ and the Shape, Button and Picture Styles ↘ open them, and starting to edit text opens Object › Text. The text font picker (expandable, searchable weight rows) moved with its section. The retired settings panels are gone from the code, View › Panels, More panels ▾ and Command Search (step 10); a saved layout that names one loads without it. |

### What objects are called

Timeline rows, the States header, trigger sentences and pickers, the question panel, Convert to
Custom Question, Sync to narration, the problem list, the preview's "Why?" and Focus Order call an object by the same name (`object_names.rs`): the name the author gave it (the name a layout's place came with, "Title placeholder", is not one: an empty title reads "Title"); else the first line of the text it shows, shortened; else its kind and a
number, such as "Button 1" or "Picture 2". The empty Name field in Properties shows that name as
its hint. Objects of one layer that would read the same get " (2)", " (3)" and so on, and pickers
add the layer. Only the display changes: the course file, the CLI and MCP keep the id and the
stored name.

## Context menus

Pressing `Shift+F10` opens the canvas context menu (anchored at the selected object or slide centre) when the canvas is active, or the selected slide's context menu when the Scenes panel is active.

### Object on the canvas

The first level holds about ten entries, most used first. Everything else is in a submenu named
after what it holds. An entry that makes no sense for the selection is not shown; one the author
could make work is disabled and says why. The same menu, below the timing entries, serves the
timeline rows (`menu/object_menu.rs`).

| Item | Action | Shown for | Status |
|---|---|---|---|
| Add trigger… | `trigger.add` (opens the New trigger dialog on the object or group) | always | ✅ |
| Triggers on this object (n) | opens the Triggers panel | an object or group that has triggers | ✅ |
| Cut, Copy, Paste, Duplicate, Delete | `ui:edit.*`, `object.duplicate`, `object.delete` | always | ✅ |
| Edit Text | `inline_edit::start_inline_edit` | one text box, button or shape that holds text | ✅ |
| Edit points | `canvas::start_path_edit` | one drawing | ✅ |
| Arrange ▸ Bring to front, Bring forward, Send backward, Send to back | `object.reorder` | always | ✅ |
| Arrange ▸ Align and distribute ▸ | `object.align`, `object.distribute`, `object.match_size` | always | ✅ |
| Arrange ▸ Size and Position… | `UiAction::PanelAt(Properties, ObjectSize)` | always | ✅ |
| Group ▸ Group / Ungroup / Regroup / Make button from group | `object.group`, `object.ungroup`, `object.regroup`, `group.set_interactive` | several objects, or one that is or was in a group | ✅ |
| Edit states… (in States ▸ when there is more than this) | `ui:states` | one object, not in slide masters | ✅ |
| States ▸ Add states from pictures… | `object.add_state` | one picture | ✅ |
| Selection group ▸ Create, Add to ▸, Remove from group (in States ▸ for one object) | `object.set_button_set` | a button, or an object with a Selected state; one undo step | ✅ |
| Timing and animation ▸ Timing…, Align to Playhead, Align to Cue Point ▸, Reset Timing, Show Until End, Show Always, Animations… | the timeline's own entries (`timeline_menu::show_timing_items`), with those that cut and transcribe a clip | objects on the timeline | ✅ |
| Accessibility… | `panels::open_at(Properties, ObjectA11y)` | one object | ✅ |
| Shape ▸ (Shapes ▸ for several) Change Shape ▸ | `shape.change_kind` | shapes | ✅ |
| Shape ▸ Set as Default Shape / Reset Default Shape | `course.set_default_shape` | one shape | ✅ |
| Shape ▸, Icon ▸, Text box ▸ Replace with Picture… | `object.replace_with_picture` | one shape, icon or text box | ✅ |
| Picture ▸ Replace Picture… / Export Picture… | `object.update` / `ui:media.export` | one picture | ✅ |
| Picture ▸, Video ▸, Audio ▸, Lottie animation ▸ Show in Media Library… | `ui:mediaLibrary.reveal` | one object with a media file | ✅ |
| Save as Picture ▸ (`1×`, `2×`, `4×`), in the submenu above when there is one | `coursecraft_render::render_objects_picture_png` (`SaveImage`, transparent PNG) | always | ✅ |

Paste Special… and Select all are in the menu of the empty canvas and in the ribbon and menu bar.

### Unfilled placeholder

Unfilled placeholders are never shown to learners, so removing them is optional.
Click inside to fill one, or click its border to select it and press Delete or Backspace.
Right-click anywhere on the placeholder and choose **Delete**, or open the selected
placeholder's menu with Shift+F10 or the Menu key. Only the current slide changes.

### Empty canvas

Paste ✅ · Paste Special… ✅ · Insert Picture… (places at the right-clicked point) ✅ · Save Slide as Picture ▸ (`1×`, `2×`, `4×`) ✅ · Select all ✅.
**Restore placeholders** appears on the base canvas only when the slide has removed placeholders. It restores them together in one undo step.

### Timeline row

The timing entries stand at the top level, then the object menu above without its Timing and
animation submenu.

Rename ✅ · Create Cue Point at Playhead ✅ (empty track menu) · Fit Timeline to Longest
Object ✅ (empty track menu) · Reset Timeline to Default ✅ (Reset Timing) · Alignment ▸ (to playhead,
to cue point) ✅ · Show Until End / Show Always ✅ · Timing… ✅ (dialog, `timeline_timing.rs`) ·
Split at playhead / Mark start / Mark end / Remove / Restore ✅ (audio/video rows, `timeline_cuts.rs`;
Split at playhead and Remove are also in the timeline header, each disabled with its reason) ·
Transcribe… / Re-transcribe… ✅ on audio and video rows (desktop only; disabled with a reason on
the web editor or when the clip file is missing; opens the Transcribe dialog, `transcription.rs`) ·
Animations… ✅ (the Animation section of Properties).

| Menu entry | Availability |
|---|---|
| Align bullets to cues | On an object with a by-paragraph entrance and cues at or after its timeline start. Assigns those cues to paragraphs in time order. |
| Set to playhead, Align to cue ▸, Reset to even spacing | On an expanded paragraph row. Reset restores even spacing for the whole object. |
| Start "<object>" here / Start selected objects here | Right-click (or `Shift+F10`) a word on the Transcript row with one (named in the entry) or more objects selected. Starts the selection at the word's start in one undo step; disabled with "Select an object first" when nothing is selected or a custom state is being edited. |
| End here | Same menu. Ends the selection at the word's end in one undo step, growing the slide or layer first when needed; disabled with "Word ends before the selected object starts" when the word would make a bar shorter than the minimum. |
| Start this bullet here | Same menu, when a by-paragraph bullet row is focused. Starts that bullet at the word in one undo step; disabled with "Focus a bullet row first" or "Word is before the object starts". |
| Add cue here | Same menu. Adds a cue point at the word's start on the slide (or layer being edited) in one undo step. |
| Split at playhead | Audio/video row menu and the timeline header. Splits the selected clip at the playhead (`media.split`); disabled with its reason when no single clip is selected, the playhead is not inside the clip, or it is too close to another mark. |
| Mark start / Mark end | Audio/video row menu. Marks the playhead as the start/end of a range on the selected clip; with both marks on one clip the range is selected. Alt+dragging across the bar (listed in Help › Keyboard shortcuts) selects a range the same way, and the plain drag that moves a bar is unchanged. |
| Remove | Audio/video row menu, the timeline header, or Delete while a part or range is selected (then Delete never deletes the object). Removes the selected part or range (`media.cut`). |
| Restore | Audio/video row menu, offered when a removed part is selected by clicking its join on the bar. Restores the removed part (`media.restore`); its edges can also be dragged (only a marker and its time show while dragging; one undo step on release, Escape cancels). |
| Trim start / Trim end | A selected audio/video bar carries a small grip inside each end (only on a wide enough bar; the bar's own edges keep meaning "start later" and "end earlier"). Dragging a grip sets the trim on release (`media.set_trim`, one undo step, Escape cancels); the bar's left end stays where it is. Parts, joins, edge grips and trim grips are named for screen readers ("Part 2 of 3, 0:12.0 to 0:20.5", "Removed part, 0:10.0", "Trim start, 0:01.0") with slider values on the grips, Split/Remove/Restore announce the new clip length, and Tab plus the arrow keys (Shift for a larger step; listed in Help › Keyboard shortcuts) reach and move every element without a mouse. |

### Scenes panel / Course Map

New Slide ▸, New Scene, Apply Layout ▸, Duplicate, Delete, Rename, Move to Scene ▸, Save as template, Save Slide as Picture ▸ (`1×`, `2×`, `4×`), Preview ▸
✅.
**Restore placeholders** appears beside **Reset slide** only on slides with removed placeholders.

## Dialogs

Every dialog goes through `Dialog` (`dialog.rs`), and its rows through `dialog_form.rs`. The
numbers are those of `DESIGN.md`, "The Three Rules of a Busy Screen".

**Frame.** 4 px corners. A 38 px title bar: the title at the left (the dialog moves when it is
dragged), the close button at the right. The body has a 20 px margin and scrolls on its own, with a
slim scrollbar in the right margin. The footer is a strip of its own, set apart by a line, and never
scrolls away. The dialog stays below the ribbon and inside the window. Escape closes it, or first an
open menu inside it.

**Size.** One of four widths, never another number:

| Constant | Width | For |
|---|---|---|
| `DIALOG_SMALL` | 420 | a question, a warning, one or two short fields |
| `DIALOG_MEDIUM` | 600 | one form or one list |
| `DIALOG_LARGE` | 820 | side categories, a preview beside the settings, a table |
| `DIALOG_WIDE` | 1160 | side categories, rows and a preview together |

A dialog with categories has a fixed height (`DIALOG_LARGE_HEIGHT`, 560, or what the window has
room for), so nothing moves when the category changes.

**Three kinds.**

- *Categories*: from three groups of settings on, or when a list is filtered by kind. Names with an
  icon in a 188 px column at the left, the content at the right (`DialogUi::categories`). The column
  is one Tab stop; Up, Down, Home and End move in it. The editor keeps the chosen category while the
  app runs. A category that cannot be chosen now is disabled, with the reason in its
  tooltip. A long list of names (the actions of a trigger) has no icons and stands under headings
  (`Category::plain`, `Category::under`). In a narrow window the column shrinks to 148 px, then to icons with tooltips. No row of
  tabs inside a dialog.
- *Form*: one subject. Label column at the left, fields aligned in the next. No side column. A long
  form in a large dialog stands in two columns (`two_columns`), or has its preview at the right
  (`body_beside`).
- *Question*: `dialog::confirm`. The title says what is about to happen, and the button repeats the
  verb. A question the app must have answered before it goes on (unsaved changes, a file changed on
  disk) uses `confirm_blocking`: the same frame, with the rest of the window dimmed.

A dialog follows the height of its content. A window that is mostly a list (media library, find)
is resizable and calls `Dialog::fills`, so the list takes the height the user gives it.

**Buttons** (`Actions`), at the right of the footer in this order: other choices, Cancel, the
primary action last. Help and secondary commands stand at the far left. The primary button is a verb
that says what happens ("Delete scene", "Apply order"), never "OK". What destroys something is drawn
in the danger colour. A window that applies each change at once has one Close button. A button that
cannot be used stays in place, disabled, and its tooltip gives the reason.

**Rows** (`dialog_form.rs`). `section` is a bold heading with 24 above it. `Form::row` puts the
label in a column as wide as the longest label and gives the field the rest; rows are 8 apart.
`Form::help` and `check_help` put the explanation 4 under its field, starting where the field
starts. `check_row` is a checkbox on a row of its own. No lines between groups.

| Dialog | Opened from | CourseCraft | Status |
|---|---|---|---|
| Preferences | File › Preferences… | `preferences.rs` | ✅ categories: General (your name, default slide size of new courses, updates), Appearance (theme, ribbon, docked panels), Editing (spelling while typing, text size unit, preview of choices on hover), Saving and versions (autosave, versions to keep), Speed and graphics (performance mode, renderer), Language, Transcription (desktop). Each change applies at once |
| Slide Size | Design › Slide Size | `slide_size_dialog.rs` | ✅ Lock aspect ratio, Current Default Size (Use as default for new courses), and Scale existing content (Scale to fit, Fill, Keep) are built; the preview shows layer objects |
| Preferences › Transcription | Preferences (desktop only) | `preferences.rs`, `transcription.rs` | ✅ model manager: every offline model grouped (Whisper, Parakeet, Cohere, Word-timing helper) with size, licence, CC-BY-4.0 credit where required, model-page link, speed note, Download/Resume/Cancel/Remove and a Default model radio; a "Use CPU for speech models" checkbox (automatic by default: Metal on macOS when it works, CPU otherwise, with a per-model CPU fallback remembered for the session); the download confirmation shows the combined Whisper + helper size or the optional helper offer |
| Transcribe… | Timeline clip right-click menu, Media › Audio/Video Transcript row | `transcription.rs` | ✅ dialog: installed-model picker (or a jump to Preferences › Transcription when none is installed), optional script alignment (Audio only / Align to slide text / Align to slide notes), progress (`Part {done} of {total}`) and Cancel while running |
| Sync to narration | Timeline right-click menu on a transcribed clip or on selected text/shape objects (when the slide/layer has a transcribed clip), or **Sync…** in the Media › Audio/Video Transcript row | `sync_narration.rs` | ✅ modal matching the selected text boxes and bullets (all text on the slide/layer when none of the selection has text) against the clip's transcript, tolerating slightly different wording; each row shows its match (or an amber **Not matched** badge, unchecked for manual entry) and an editable start time committed on blur/Enter; **Apply** writes object starts and by-paragraph bullet starts in one `slide.sync_to_transcript` undo step. A clip picker appears when the slide/layer has more than one transcribed clip. Words in the clip's removed parts are not used, a phrase is not matched across a join, and planned times are clip times (right after a cut, not at file time)
| Captions from transcript | Timeline right-click menu on a transcribed clip, **Captions…** in the Media › Audio/Video Transcript row, or **Fill from transcript** in the Captions Editor toolbar | `captions_editor.rs` | ✅ opens the Captions Editor pre-filled with WebVTT cue rows generated from the clip's word timings (84 characters / 6 s per cue); nothing is written until **Save**, which stores the `.vtt` via one `object.set_captions` undo step. Caption times stay in file time in the stored file; rows in a removed part are marked **Removed part**, and editor preview playback follows the cuts. Generating captions and re-transcribing still work on the whole original file and keep the cuts |
| Theme pack | Design › Themes list, command search, File › Open or drop of a `.cctheme` | `theme_packs.rs` | ✅ name, author, licence, credits, pictures of the designs in the chosen colours, colour variants, **Colours and fonts only**, a switch for the pack's slide templates, what will happen (`theme.pack_preview`), Apply (one undo step) and Cancel; **Add to my theme packs** or **Replace my copy** for a pack opened from a file; on the start page it offers a new course with the pack |
| Save theme as pack | Design › Themes list, command search | `theme_packs.rs` | ✅ name, author, description, licence, credits, which masters, designs and templates to include, up to six colour variants, what is left out; saves to the library or a file (browser: download) |
| Manage theme packs | Design › Themes list, command search (desktop) | `theme_packs.rs` | ✅ picture, name and author of each pack; Apply, Export…, Rename, Delete (asks first), Show in folder; damaged files are listed with the reason and left alone |
| Theme colours | Design › Theme Options › Colours | `theme_dialog.rs` | ✅ Text, Background, Secondary text, Secondary background, Accent 1–6, Link, and Visited link. Each offers a swatch, hex field, and eyedropper. Optional slots can reset to automatic. The recolour toggle shows matching course uses. |
| Theme colours (window) | Design › Colours, Design › Themes ↘ and Theme Options ↘, the status bar pill | `theme_dialog.rs` | ✅ categories at the left (Text and background, Accents, Links, Palette): the slots, one aligned row each, with Recolour matching uses, then the free palette, and **Reset to defaults**, which asks first and resets the whole theme. Fonts have their own window (Create New Theme Fonts); the player bar's colours are in the Player window |
| Version History | File › Version History… | `version_history.rs` | ✅ Open as copy; **Delete** asks first, because a deleted version cannot be restored |
| Saving… | File › Save, Save As, Save as folder | `crates/ui-egui/src/saving_modal.rs`, `apps/coursecraft/src/save_job.rs` | ✅ blocking box with a spinner while the save runs on a worker thread; keys, clicks and drops are ignored; a window close waits for the save; autosave never shows it |
| Restore autosave | opening a project with a newer autosave | `apps/coursecraft` | ✅ Restore or Discard; Escape or a click outside opens the saved file and keeps the autosave |
| Create New Theme Fonts | Design › Fonts ▾ | `theme_dialog.rs` (`show_theme_fonts_window`) | ✅ separate heading and body families and weights, expandable weight rows in the shared font picker, live sample, Save as one `course.set_theme` command |
| Trigger | Triggers › New / Edit | `triggers.rs` | ✅ a wide form of one size (820 px) alongside quick edits in the panel: the live summary on top, the actions in a list at the left under headings, the most used first (`trigger_pickers.rs`), and at the right the settings of the chosen action, When and Condition. The events are a pick list under headings. It starts on the selected object; with none selected the object fields say "Choose an object" and the primary button stays off, with the reason beside it, until one is chosen. States show the names the States tab gives them. Cancel and Add (Save for an existing trigger) are at the bottom right |
| Insert Slide | New Slide ▾ | `insert_slide_dialog.rs`, `new_slide_menu.rs`, `interaction_gallery.rs` | ✅ unified dialog with side categories (All, Layouts, Designs, Graded, Survey, Custom, Templates, Interactions), In use toggle, search, sort, live preview pane, and multi-select batch insertion in one undo step |
| Insert Question | New Slide ▾ / Question ▾ | `insert_slide_dialog.rs`, `toolbar::insert_question` | ✅ Browse questions… opens the same unified dialog at Graded questions, with question tiles and use-count badges; a question goes on a slide of its own after the current one |
| Player | Home › Player, the Player link in Publish (closing it returns to Publish) | `player_window.rs`, `player_preview.rs` | ✅ resizable, 1160×700 where the screen allows. Categories on the left (Features, Menu, Resources, Glossary, Colours, Captions, Text labels), rows with help in the middle, the live player with the current slide on the right. Changes go to a draft: **Apply** applies them as one undo step, **Cancel** and × drop them, Escape closes only an unchanged window. An edit or undo behind the window is kept and the draft is replayed on top of it; a change that no longer applies is left out and said. Opening another course closes the window. **Save Player…** and **Import Player…** in the footer |
| Course Info | File › Course Info…, Design › Setup ↘ | `course_settings.rs` | ✅ categories at the left: General (title, course ID, language, slide count, slide size), Cover and sound, Output quality, and Quiz (grading, passing score, and **Open Publish…**, where completion is set) |
| Import feedback (other-course warning) | File › Import feedback…, review CSVs dropped on the window | `feedback_import.rs` | ✅ when picked rows name another course, nothing imports until **Import anyway** is clicked (**Cancel** keeps the course untouched); shows the course ids and how many comments came from them |
| Import feedback (summary) | after a feedback import | `feedback_import.rs` | ✅ counts for new, changed, replies, duplicates skipped, on deleted slides, from another course, from an older version and rejected rows, with each rejected row's file, row and reason; **Copy summary** copies the whole report as text |
| Publish | Publish, at the right of the tab strip | `publish.rs` | ✅ left list: For review (offline ZIP containing review.html), Web, Video (MP4), Word (.docx), PDF, LMS (SCORM 1.2, SCORM 2004, cmi5, xAPI, LTI 1.3); editable course **Title** field (commits on blur, Enter, and before Publish/Export as one `course.update` undo step; an empty title is rejected inline and blocks publishing); for LMS, one **LMS standard** list (SCORM 1.2 first) with a line of help for the chosen one, then **Tracking and reporting** (`tracking_ui.rs`); the passing score is a link to Course Info › Quiz, beside the Player and Quality links; what stops publishing is said above the choices and what is only worth checking below them; **Test course** is at the left of the footer, and, when nothing can mark the course complete, a warning with one-click fixes; actions right-aligned at the bottom; SCORM 1.2 Report status as, six choices with a hint for the two Automatic ones; Logic Guard warnings and **Test course** (Course Autopilot) pre-flight check; progress while publishing (step: Preparing, Re-encoding media, Writing package; bar with percentage; file N of M and the current file) with **Cancel** (stops the job, writes nothing, shows a neutral "Publish cancelled" note), desktop and web alike; choosing the open course file itself as the publish or export destination is refused with a message in the window; Properties section with clickable Player and Quality links and inline Publish scope selector |
| Font, Paragraph | ↘ launchers, editing text | Properties › Object › Text (`properties/shape_text.rs`) | ✅ font, weight, size, style, colour, alignment and the text, with Character (character spacing, shadow and highlight, caps, underline styles), Paragraph (lists, indents, spacing, space before and after, link, tab stops) and Text Box (autofit, margins, wrap, columns) behind More…; the Text settings panel is retired (step 7, [panels.md](panels.md)) |
| Size and Position | ↘ launchers, Animations button, context menu | Properties › Object › Size and Position | ✅ X, Y, W, H, rotation and timing, with scale %, the aspect lock, position from, flips, state scale and lock behind More… |
| Find and Replace | Home › Find / Replace | `find.rs` | ✅ |
| Characters, Photos, Illustrations, Videos | Insert › Library | — | 🚫 |
| Media Library | Insert › Picture ▾ | `media_library.rs` | ✅ |
| Spelling | Home › Spelling | `spell_check.rs` | ✅ English only: a course in another language is not marked, and with no language set, text that does not look English is left out, also a short text without one English word while nothing in the course is English yet; the window says so |
| Accessibility (Alt text) | context menu | `alt_text.rs` | ✅ |
| Command Search | `Ctrl+K` / `Cmd+K`, ribbon strip Search button | `command_search.rs` | ✅ |
| Preview | Preview this slide (`F12`), Preview whole course (`Shift+F12`) | `preview.rs`, `preview_why.rs`, `preview_lms.rs`: hidden-by-default side panels Effect log (`F2`), Variables (`F3`), "Why?" (`F4`) with trigger links, and LMS test panel (`F6`) with Close and reopen resume check | ✅ |

## Keyboard

Keep the existing shortcuts (`shortcuts.rs`; `Ctrl+Alt+N` for New Course on web when no text field or modal has focus; no existing shortcut changed). Add: Ctrl+K / Cmd+K Command Search ✅, Ctrl+F1 collapse ribbon ✅, Alt key tips on
Windows ⛔, **C** add a cue point at the live playhead while the timeline plays ✅, F12 preview slide ✅,
Ctrl+F12 preview from here, Shift+F12 preview the whole course, Ctrl+T / Cmd+T insert text box at pointer or slide centre, Ctrl+J / Cmd+J insert picture, Ctrl+wheel zoom in Course Map and canvas, Shift+wheel zoom
canvas ⛔. Pressing **Escape** during canvas inline text edit commits and keeps typed text in one undo step while keeping the object selected; a second **Escape** clears selection.
