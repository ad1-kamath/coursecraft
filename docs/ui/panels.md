# Panels: one Properties panel and a scoped dock layout

> Part of [the ribbon plan](README.md). **Status:** ✅ done (steps 0 to 10). Marks as in README.
> **Written:** 2026-11-23. **Rewritten:** 2026-12-20 from the approved design
> [`docs/superpowers/specs/2026-12-20-properties-panel-design.md`](../superpowers/specs/2026-12-20-properties-panel-design.md).
> Everything below describes the built model: the four inspectors and the eleven settings panels are
> one Properties panel; the [Order of work](#order-of-work) table records the steps.

Every setting has **one predictable home**, and the screen is laid out by scope: structure on the
left, what the selection is and does on the right, time and the slide's working tabs at the bottom.

The ↘ in a group's caption reveals the **Properties** panel at the section that holds the group's
settings. Only the course-wide groups of the Design tab open a window instead
([below](#course-settings-not-in-properties)). The panel stays open while the author works, follows the
selection, tabs and docks like any other panel, and closes.

## Before 2026-12-20

The old model had four inspectors (Format, Animate, Slide, Course) and eleven selection-bound
settings panels (Text, Shape Style, Size and Position, Media, Table, Accessibility, Animation,
Transition, Slide Properties, Theme, Course and Player) that the ↘ launchers added as tabs beside
the inspectors. The same setting lived in three or four places, and two ↘ clicks already overflowed
the tab strip. The text of that model, with its launcher table and per-panel contents, is in git
history: `git log --follow docs/ui/panels.md`; the version before the commit "UI spec: one
Properties panel and a scoped dock layout" is the old model.

## Properties panel

`Panel::Properties`, family Properties (`Family::Inspectors` in code until renamed), closable, default place: top of the right column. Its tab
row is **Object | Animations | Slide** (`PropertiesTab`).
No panel is called Format, Animate, Slide Properties, Course and Player, Shape Style or Animation
any more.

**The tab follows the selection.** Selecting an object shows Object, unless Animations is showing,
which stays. Clearing the selection or selecting a slide shows Slide. Entering the Course Map shows
Slide. A selection change only retargets the
tab; it does not bring Properties forward over another panel open beside it (Triggers, Question,
Comments, AI, Grid and Guides) — an explicit tab button or launcher does.

**While a layer is being edited, the Slide tab is the layer's.** It is called **Layer** and shows the
selected layer's settings, not the slide's (`properties/layer.rs`): name, duration and Show as (with
the dialog's title and description), then **While this layer shows** (hide other layers, hide the base
layer's objects, pause the base timeline, block clicks on it, hide when its timeline ends), then **For
the learner** (seeking, revisiting). Each edit applies at once as one `layer.update`. **Edit the slide
instead** goes back to the base layer, and so does a launcher that asks for a slide section. With
several layers selected the tab offers the Layer Settings window, which edits them together.

**Sections.** Each section shows its **common rows**. A **More…** link expands the full rows inline,
under the common ones. Every section collapses. Collapsed and More… states are remembered per
section id in preferences, so they survive restarts and selection changes. Default: every section
expanded, every More… closed. Common and full rows come from one function drawn Quick or Full
(`SectionMode::Quick` / `SectionMode::Full`, or an equivalent `full: bool`); no row is written
twice.

Multi-selection, Master View, Edit-State Mode and question slides behave as the current inspector
does (`show_multi_properties`, master routing, state routing), inside the Object tab.

### Object tab

Only the sections that apply to the selected kind are drawn. Inside a drawn section, a control that
does not apply is disabled with its reason.

| Section | Common rows | More… adds | Was in |
|---|---|---|---|
| Header (no title) | kind icon, name (rename), opacity | none | Format |
| Style | shape kind, fill (a text box's fill behind its text), outline (a picture's border) | gradient and picture fill, outline dashes, line ends, line gradient and corners, a picture's frame and shape, effects (shadow, glow, reflection, soft edge, 3D, blend mode, backdrop blur); a picture's adjustments stay in Picture; a blend mode or a backdrop blur that draws plain says why under its rows, and a shadow's Inside box is disabled with its reason where nothing would show | Format, Shape Style (retired, step 7) |
| Text | font, weight, size, style, colour, align, the text, named text style | Character (character spacing, shadow and highlight, caps, underline), Paragraph (lists, indents, spacing, space before and after, link, tab stops) and Text Box (autofit with scrolling, margins, wrap, columns) sub-headings | Format, Text (retired, step 7) |
| Size and Position | Position X/Y, Size W/H, rotation | Scale width and height, aspect lock, flips, position from, lock | Format, Size and Position panel (retired, step 3) |
| Picture / Video / Audio (one per kind) | the rows Format shows today; Audio made from text has a **Narration** row (engine and voice, **Make again…**, and when the notes changed `Out of date` and **Make all again…**; both windows say beforehand when the new sound loses its trim, removed parts, split points or Audio Editor changes, and that captions may no longer match); Video and Audio add a **Transcript** row under Captions: `None` or `{n} words`, **Transcribe…** / **Re-transcribe…** (opens the Transcribe dialog, desktop only), `Part {done} of {total}` progress with **Cancel** while that clip is transcribed, and **Sync…** and **Captions…** once a transcript exists (M101), and the **Trim start** and **Trim end** rows (M108: always in view, as in the old Format inspector) with a **Removed parts** list under them (M109): one row per removed part with exact start/end fields committed like the Trim rows, **Restore** per row, **Restore all**, the clip's new length, and, with no removed parts, a hint to use Split at playhead on the timeline | Picture: numeric Crop, Compression. Video and Audio: Fade in and out, Loop, Playback speed, Compression, one row for each further caption language (name, file, Edit…, Choose…, Clear) and **Captions in another language** | Format, Media (retired, step 4) |
| Table | rows, columns, cell | Style, Layout and Borders (Borders: pen colour, width and dash with samples; a clickable border diagram of the selected cell, or of the whole table as a 2×2 grid with inside edges, each edge showing its stored line or a faint guide, a tooltip naming the line and where it comes from, a click clearing a stored line or drawing the pen as one `table.format_cells`; All / Outside / Inside / None with icons; Outer and Inner) | Format, Table panel (retired, step 5) |
| Chart | type, title, legend, labels, text size and colour, the data grid, one row per series | none | Insert › Chart |
| Kind-specific (Slider, Marker, Draggable, Input, Timer, Meter, Scroll panel, Button…) | as Format today | none | Format |
| Question | the question's kind and **Edit question**, which opens the Question panel | none | Format |
| States | compact states list | none | Format |
| Component (a copy of a component, or part of one) | the component's name; for each aspect the selection has of its own (text, picture, fill, visibility, look or place) **Same as the component**, one undo step; with the whole copy selected, **Own triggers** when triggers of the component were changed or deleted there, and **Reset the whole copy**, **Edit original**, **Detach** | none | new |
| Accessibility | Description (while a state is edited, that state's own text, with the object's as the hint; off for hover and pressed, which are never read), Decorative (hidden from screen readers); alt text and a hotspot's accessible name stay with their Picture and Behaviour rows | the object's Focus order, Bulk alt text…, and on phones Hide on phones, Keep with the next and Place on phones (off while the slide has no phone layout) | Format, Accessibility panel (retired, step 9) |
| Advanced | ID | none | Format |

The object's name and kind icon head the panel. The technical ID moves to **Advanced**, at the end.
The icon bar that repeats ribbon commands (align, arrange) is removed. The exact common and More…
split of the "as Format today" sections is left to the builder.

**Picture controls have one owner each**, so parallel steps never move the same row:

| Control | Section |
|---|---|
| Replace picture, Reset to natural size, numeric crop, Replace/Crop, compression, adjustments (brightness, contrast, recolour…) | Picture |
| Picture frame, picture shape, border, picture effects | Style |
| X, Y, W, H, rotation, scale %, flips, aspect lock, position from, lock | Size and Position |

### Animations tab

Entrance, Emphasis, Exit and Motion paths (for the selected object), then Transition (for the
slide). The Animate inspector's cards are the common rows. The Animation and Transition panels'
extras are More…: Entrance › More… holds the paragraph start times of a by-paragraph entrance,
Transition › More… holds Apply to All; on a slide master the Transition section says "Slide masters have no transition." Emphasis and Motion paths have no More…. Animations ›
Entrance and Advanced ↘ open Entrance; Exit, Emphasis and Motion Paths ↘ open their own section;
Transitions › Timing ↘ opens Transition.

### Slide tab

Slide (title, master or layout, duration, advance, revisit, hide from navigation), Background,
Player on this slide, Draw, Question (its kind and **Edit question**, which opens the Question panel:
the one place a question is edited in), Notes (only while the Notes panel is closed, as today) and
Accessibility (focus order, contrast check). Slide Properties' extras are More…: General › More…
holds Use the title on the slide (for a slide whose title box or question can name it),
In Master View, General › More… holds Text by list level: the level, then its font, size, colour,
bullet, bullet colour, where the text starts and where the marker stands, each with Automatic to
take it off the level (`properties/text_levels.rs`).

Background also lists the slide's background layers, topmost first: Add Layer (up to 6), and for
each layer Move up, Move down, Remove, Fill type (Solid, Linear gradient, Radial gradient, Picture)
with its rows, and Opacity (`properties/background_layers.rs`). Use theme removes them.
Background › More… holds Hide background graphics. Player on this slide has no More…: Phone layout
(Course default, One column, Whole slide), Swipe
Previous and Swipe Next are common rows there, followed by the navigation rules
(`properties/slide_navigation.rs`): Go on when the timeline ends, Count in slide numbers, Show in
answer review (question and draw slides), and Lock Next / Lock Previous until a condition is true,
each with the trigger form's condition editor under it while it is on (not on a draw slide). Slides › Slide ↘ opens General; Design › Background ↘ and Slide Master ›
Background ↘ open Background. The Slide tab's own ↘ to the Slide Properties panel is gone.

### Course settings: not in Properties

Properties holds what belongs to the selection and its slide. Settings of the whole course are not
a tab of it: each has one window, opened from the command that names it.

| Settings | Window |
|---|---|
| Layout, slide size, picture around the slide, player bar, controls, navigation, swipe, keyboard shortcuts, accessibility settings for the learner, phone layout, Next unlocks, seekbar, logo, menu, menu access, slides in the menu, your own menu (order, levels, headings, links, numbers, search), transcript, resources, glossary, your own buttons and what they do, player colours, captions, text labels, Save Player…, Import Player… | **Player** (Home › Player; the Player link in Publish) |
| Theme colour slots, recolouring, free palette, Reset to defaults | **Theme colours** (Design › Colours; the status bar theme pill): Text and background, Accents, Links, Palette |
| Theme fonts and weights | **Create New Theme Fonts** (Design › Fonts) |
| Title, course ID, language, slide count, slide size | **Course Info** › General (File › Course Info…; Design › Setup ↘) |
| Cover image, background audio | **Course Info** › Cover and sound |
| Output quality | **Course Info** › Output quality; the Quality link in Publish opens it |
| Quiz grading, passing score | **Course Info** › Quiz; the Passing score link in Publish › LMS opens it |
| Tracking and reporting | **Publish** › LMS; **Open Publish…** in Course Info › Quiz leads there |

The former Course tab's section ids may still be in saved preferences: they are ignored.

## Launchers (↘)

`UiAction::PanelAt(Panel, Section)` keeps its shape; the panel is always Properties (or a Tools
panel). A launcher:

1. reveals Properties, if closed or hidden;
2. shows the section's tab;
3. expands the section and opens its More…;
4. scrolls to it and flashes its header.

If the section does not apply to the selection, the tab shows a one-line hint at the top ("Select a
picture to change its style") instead of the section, and in place of the tab's own "select
something" line. The Object tab drawing a multi-selection's rows shows no hint. The hint and the
pending scroll and flash belong to the selection the launcher was used with: a new selection drops
them. With docking off, a launcher also expands a collapsed right edge, where the fixed inspector
draws Properties. Section headers carry no ↘: More… replaces
it.

| Ribbon group | ↘ opens |
|---|---|
| Home › Font | Object › Text, More… open |
| Home › Paragraph | Object › Text, More… open |
| Home › Drawing | Object › Style, More… open |
| Insert › Interactive Objects | Triggers (a panel of the right column, with the Variables button) |
| Slides › Slide | Slide › Slide |
| Slides › Questions | Question panel |
| Design › Setup | the Course Info window |
| Design › Themes, Design › Theme Options | the Theme colours window |
| Design › Background | Slide › Background |
| Animations › Size and Position | Object › Size and Position |
| Animations › Entrance, Exit, Emphasis, Motion Paths, Advanced | Animations tab |
| Transitions › Transition to This Slide, Transitions › Timing | Animations › Transition, More… open |
| View › Show | Grid and Guides (Tools) |
| Contextual: Shape Styles, Button Styles, Picture Styles | Object › Style |
| Contextual: Size and Position (Drawing, Button, Picture tools) | Object › Size and Position |
| Contextual: Picture Adjust, Video Options, Audio Options | Object › Picture, Video or Audio |
| Contextual: Table Tools groups | Object › Table |
| Contextual: Chart Tools › Data | Object › Chart |
| Contextual: Question settings | Question panel |
| Contextual: Background | Slide › Background |

The course-wide launchers open a window because their settings have no place in Properties. Home ›
Player and the status bar theme pill open theirs too. Every other group has no ↘. The contextual groups are listed in
[contextual-tabs.md](contextual-tabs.md).

## Panels that stay

Every panel belongs to one of **three families**. View › Panels lists them in this order, one
heading per family (`panels.rs`, `family()`).

| Family | Panel | Default place |
|---|---|---|
| **Workspace** | Slides | left column |
| | Canvas | centre (not closable) |
| | Triggers | right column, a tab beside Properties; the tab shows its count ("Triggers 5") |
| | Variables | closed; opens as a tab of the right column (Triggers header, Insert › Variables) |
| | Question | right column, a tab beside Properties and Triggers, only while the slide has a question or while the author opened it (Slides › Questions ↘, Question Tools) |
| | Timeline, States, Notes | bottom group, tabs in that order |
| | Slide Layers | right column, under the tabs, at a modest height |
| | Comments (M105) | closed; opens in the right column (View › Comments); floats when docking is off |
| | Phone view | closed; opens in the right column (View › Panels › Phone view); floats when docking is off; shows the current slide as a phone shows it, follows edits, selects objects and question items, and offers Hide on phones, Move up / Move down and Show |
| **Properties** (`Family::Inspectors` in code until renamed) | Properties | right column, first tab |
| **Tools** (new family) | Grid and Guides | closed; opens beside Properties (View › Show ↘) |
| | AI | closed; opens beside Properties (AI › AI Panel) |

Every panel but Canvas closes. The Format, Animate, Slide and Course inspectors and the settings
panels are gone as panels: Text, Shape Style, Size and Position, Media, Table, Accessibility,
Animation, Transition, Slide Properties, Theme and Course and Player are sections of Properties.
When the neighbour a closed panel would join is itself closed, the panel opens as a new split at
the right edge instead, so asking for a panel always opens it.

## Default layout

```
┌────────┬──────────────────────────────┬──────────────┐
│ Slides │ Canvas                       │ Properties │ Triggers 5 │ Question
│        │                              │              │
│        ├──────────────────────────────┤──────────────┤
│        │ Timeline │ States │ Notes  ⌄ │ Slide Layers │
└────────┴──────────────────────────────┴──────────────┘
```

**Right column.** One tab group at nearly the full height: Properties, Triggers and, on a question
slide, Question. Slide Layers sits under it. The **Question** tab follows the slide
(`workspaces.rs`): it joins the group without coming to the front, and leaves on the next slide
without a question. An author who opens it on a slide without one keeps it; an author who closes it
does not get it back until they ask for it.

**Bottom.** Timeline, States and Notes have the whole width under the canvas. The ⌄ at the end of
their tab strip folds them to one line, and ⌃ on that line (or a click on one of its names) opens
them again at the tab that was in front. The fold is remembered.

**A low window gives its room to the slide.** Below 850 px high the slide list starts at 180 px
instead of 220 and the bottom panel at 188 px instead of 220 (three timeline rows), a fitted slide
keeps 8 px around it, and a slide without layers takes the room of the layer chips too. A taller
window brings the usual sizes back. Only a size that is still a default changes: one the author
dragged stays, and the change by itself is never saved.

**A panel is named once,** by its tab. `Panel::bottom_tab()` keeps only Timeline and States, and
code that reveals the others goes through `dock::reveal`.

**Margins.** A panel's content keeps `PANEL_MARGIN` (12 px) from both edges; only a row's highlight
and the lines between rows reach the edge.

## Course Map workspace

While the Course Map is the active view the panels are the map's: the map takes the room, with
Properties at the right on the slide's settings. The slide list, the bottom panel, Triggers and
Slide Layers go away, floating panels too. Leaving the map puts the author's layout back exactly,
with its folded edges. The map's own arrangement is never saved; the saved layout is the author's,
also when CourseCraft closes on the map. With docking off, the fixed slide list and bottom area
hide in the same way.

**Docking off** (Preferences › Appearance, a legacy mode): the fixed right inspector draws
Properties. Triggers, Variables and Question stay tabs of the fixed bottom area in this mode only
(`Panel::bottom_tab()` returns them only with docking off), so asking for one expands a collapsed
bottom area. The floating settings windows are gone
with the settings panels. Grid and Guides and AI still float, with a ×.

**Saved layouts.** A preference `layout_generation` (absent means 1) is added in step 2, so one
reset covers both the new layout and Properties; generation 3 is the one tab group at the right. On
load, a layout saved with a generation below 3 is replaced once by the new default, and a status
toast says "Panel layout updated to the new arrangement. View › Reset Panel Layout restores it any
time." Names the build no longer knows, such as the removed settings panels (`shape_style`, `media`,
…) in a kept layout, are dropped by `dock::forget_unknown_panels`: they leave their tab groups and
stacks, a group left empty gives its space to its neighbour, and a floating window holding nothing
else closes; the rest of the layout is kept. Step 1 changes only the default layout.

## Rules

1. **Every ↘ opens Properties at a section** (or a Tools panel). No launcher opens a dialog. A
   launcher whose feature is not built is not drawn.
2. **One section, many launchers.** Font ↘ and Paragraph ↘ both open Object › Text with its More…
   open, at the section's header; neither scrolls to a sub-heading.
3. **↘ only reveals.** It never collapses or closes.
4. **Every panel closes,** except Canvas. A closed panel comes back from its ↘, from View ›
   Panels, or from a context menu entry that names it. With docking off, Grid and Guides and AI
   open as floating windows with a ×. Tab names stay whole: the Properties tabs are never cut to
   "Ani…". When they do not fit, the rest go to the tab strip's … menu, which lists every name in
   full.
5. **One body of code per section,** drawn Quick or Full.
6. **Properties follows the selection.** Sections that do not apply to the selected kind are not
   drawn. Controls inside a drawn section that do not apply are disabled with their reason.
7. **Missing features are not drawn,** as in the ribbon, and counted in
   [feature-parity.md](feature-parity.md).
8. **Every change is an engine command.** Panels dispatch; undo works as everywhere else.
9. **A saved layout survives new panels.** A panel the saved layout does not know opens at its
   default place; a name the build does not know is dropped. Generation 3 is the one-time reset
   above.
10. **The work opens its section or panel, and never takes the author's tab away.** Editing text
    on the canvas turns Properties to Object › Text, and editing a table cell to Object › Table. If
    Properties is closed it opens; if another tab of the column is in front (Triggers, Question),
    that tab stays, because the ribbon holds the text controls too. Edit-State Mode reveals States.
    The work shows the tab and expands the section, but leaves its More… as the author left it:
    only a launcher opens More….
    Only the start of the work counts: a panel the author closes while working stays closed until
    the next start. Docked panels only: with docking off the fixed inspector already holds the
    controls. Each trigger lives in `panels::wanted`.

## Behaviour that moves with its section

These controls exist today; they keep working in their new home.

- **Font picker.** Closed font pickers display `Family Weight` for non-Regular weights (plain
  `Family` for Regular), truncate long names with `…` and show the full name on hover. The chevron
  or Right Arrow expands a family with weights beyond Regular and Bold; Left Arrow collapses it,
  also from a weight row. Search accepts names such as `montserrat extra`. Up and Down Arrow move
  through the results, Enter applies the highlighted row. The Weight dropdown sits beside the
  picker. The picker is shared by Home › Font and Object › Text.
- **Marker.** Label width is automatic or 80–800 slide pixels; Label position offers Auto and eight
  directions. Both show mixed values for several markers and apply in one undo step; the selected
  marker's open card previews the layout on the canvas.
- **Paragraph start times.** For one text box or shape with a by-paragraph entrance, Animations
  lists each paragraph with its offset in seconds from the object's timeline start. Drag or type a
  time and press Enter or leave the field for one undoable edit; the first edit preserves the other
  paragraphs' times. **Reset to even spacing** restores automatic timing.
- **Timeline** (a Workspace panel, unchanged): cue edits keep it playing, including audio; undo,
  redo and other document edits pause it. The row menu's **One after another…** dialog
  (`timeline_stagger.rs`, also on the Animations tab) starts two or more selected items in turn
  with a gap, an order (selected, reading, stacking) and an optional Fade entrance for items
  without one, previewing the resulting order and times; a group counts as one item and locked
  objects are left out. Details are in
  [shell-panels-dialogs.md](shell-panels-dialogs.md) › Timeline / States / Notes.
- **Question panel with several slides selected.** With two or more slides selected and at least
  two questions among them, the panel shows "{n} questions selected" and only the settings the
  questions share: Points, Points off when wrong, Attempts (0 = unlimited), Shuffle and Limit the
  time. Differing values show **Mixed**, and a setting only some questions have says **Applies to
  {n} of {m}**. Only the control the author touches changes, through `question.set_many` as one
  undo step (turning a mixed **Limit the time** box on gives the 60 s default only to questions
  without a limit, keeping existing limits); opening the panel writes nothing, pending typing in
  the one-question form is saved to its slide first, and a value typed in a multi-question field
  commits to the questions selected when typing began if the selection changes (Escape cancels). The slide list's context menu offers **Question settings…** when several
  question slides are selected. Question-bank list rows can only be selected one at a time.

## Customization (later)

Not part of this plan. Tear-off sections, pin-to-inspector, custom panels and workspace presets
come later, on top of this model. In order:

1. **Sections:** reorder sections in a panel (collapse and More… are built in the plan above).
2. **Pin to inspector:** a section can be pinned, so an author's Properties holds exactly what they
   use.
3. **Workspaces:** View › Workspace ▾ with presets (Build, Animate, Review, Compact) and Save
   Current Workspace. A workspace is a saved dock layout.
4. **Custom panels:** the author picks sections from any tab into a panel of their own.
5. **Ribbon and QAT:** right-click any control › Add to Quick Access Toolbar, Show ↘ section.

## Code

- `crates/ui-egui/src/panels.rs`: the `Panel` registry, families, sections; `panels::wanted`.
- `crates/ui-egui/src/phone_view.rs`: the Phone view panel, its cache and controls (`m116_d3_phone_view_tests.rs`).
- `crates/ui-egui/src/workspaces.rs`: the Course Map workspace and the Question tab that follows the
  slide (tests: `workspace_tests.rs`).
- `crates/ui-egui/src/properties/`: one function per section, `fn show(editor, ui, mode:
  SectionMode)`. Quick and Full come from the same body.
- `ribbon/spec.rs`: `UiAction::PanelAt(Panel, Section)`; launchers point there.
- `dock.rs`: the default layout, `dock::reveal`, `dock::forget_unknown_panels`, the one-time
  `layout_generation` reset.
- Tests (`panels_tests.rs`): every `Panel` has a spec and every spec section exists; every launcher
  opens Properties at one of its sections, or is `NotYet`; ↘ on a closed panel opens it, on a shown
  panel keeps it shown; every panel but Canvas closes and comes back from View › Panels; a layout
  saved without a panel loads and the panel opens at its default place; a layout naming an unknown
  panel loads without it; a layout saved before the current generation is replaced once; a kept
  layout naming removed settings panels, docked or floating, loads without them
  (`m101_properties_tests.rs`).

## Order of work

Every step updates this file, [ribbon.md](ribbon.md) or [contextual-tabs.md](contextual-tabs.md),
[shell-panels-dialogs.md](shell-panels-dialogs.md) and [feature-parity.md](feature-parity.md)
(with its summary counts) in the same commit. Steps 3 to 9 move one category each.

| Step | What | Status |
|---|---|---|
| 0 | Spec: this file, [shell-panels-dialogs.md](shell-panels-dialogs.md) window layout and right panel | ✅ |
| 1 | Scoped dock layout: new default layout, Triggers, Variables and Question out of the docked bottom group, Tools family (`dock.rs`, `panels.rs`, `timeline.rs`, `triggers.rs`, `variables.rs`) | ✅ |
| 2 | Properties skeleton: tabs Object, Animations, Slide, Course; section registry with collapse and More…; launcher routing; Format clean-up (name first, ID in Advanced, icon bar removed); `layout_generation` 2 one-time reset | ✅ |
| 3 | Size and Position into Object (`properties/size.rs`, which also holds the Scale maths; `size_panel.rs` removed) | ✅ |
| 4 | Media into Object: Picture, Video, Audio (`properties/media.rs`; `media_panel.rs` retired) | ✅ |
| 5 | Table into Object (`properties/table_chart.rs`; `table_panel.rs` removed) | ✅ |
| 6 | Theme, Course and Player, Player Properties into the Course tab; Player Properties dialog retired (`properties/course.rs`, `player_preview.rs`) | ✅ |
| 7 | Text and Style into Object (`properties/shape_text.rs`, picture style, shape effects); Text and Shape Style retire as panels | ✅ |
| 8 | Animation, Transition and Slide Properties into the Animations and Slide tabs (`properties/slide.rs`; the panels draw nothing until step 10) | ✅ |
| 9 | Accessibility into Object and Slide (`properties/a11y.rs`; `a11y_panel.rs` removed, the panel draws nothing until step 10) | ✅ |
| 10 | Remove the retired panels and floating settings windows, final docs pass, parity counts (`Panel` keeps only today's panels, `Family::Settings` is gone) | ✅ |
| 11 | The Course tab leaves Properties: Player window with the live player (`player_window.rs`, `player_preview.rs`), Course Info, Theme colours, tracking in Publish (`properties/course.rs` removed) | ✅ |

Steps 0, 1 and 2 run in order. Steps 3 to 9 can run in parallel, except that 8 and 9 both touch the
Slide tab and 3 and 7 both touch Object rows in `properties/mod.rs`; shared registry lines and docs
tables are merged by the controller. Step 10 runs last.
