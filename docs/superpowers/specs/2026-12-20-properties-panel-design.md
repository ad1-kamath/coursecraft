# Properties panel and scoped dock layout: design

> **Written:** 2026-12-20. **Status:** approved by the owner (2026-12-20).
> Replaces the inspector + settings-panel model of [`docs/ui/panels.md`](../../ui/panels.md).

## Intent

The owner finds the docked panels confusing, arbitrary and not user friendly. The review
(2026-12-20) found the causes:

1. **The same setting lives in three or four places.** Size and position: ribbon, Format
   inspector, Size and Position panel. Text: ribbon Font, Format › Text, Text panel. Animate
   inspector and Animation panel draw the same cards. Slide inspector and Slide Properties.
   Course inspector, Course and Player panel and the Player Properties dialog.
2. **Settings panels pile up.** `dock::default_anchor` adds each one as a tab beside the
   inspectors and none closes by itself; two ↘ clicks already overflow the tab strip
   ("Size a…", Shape Style hidden in "…").
3. **Look-alike names:** Format / Shape Style / Text, Animate / Animation, Slide / Slide
   Properties, Course / Course and Player.
4. **The bottom group mixes scopes:** Timeline (time), States (object), Triggers and Variables
   (logic), Question and Notes (slide). Triggers, central to authoring, are the third bottom tab,
   while `shell-panels-dialogs.md` › Window layout puts them in the right column.
5. **The Format inspector is one long scroll without priorities:** technical ID first, an
   unlabelled icon bar that repeats the ribbon, Question, States and Accessibility appended.

Goal: **every setting has one predictable home**, and the screen is laid out by scope, so an
author can guess where something is before looking.

## Goals

- **G1 One Properties panel** replaces the four inspectors (Format, Animate, Slide, Course) and
  the selection-bound settings panels (Text, Shape Style, Size and Position, Media, Table,
  Accessibility, Animation, Transition, Slide Properties, Theme, Course and Player).
- **G2 Sections with "More…" in place.** Each section shows its common rows; a **More…** link
  expands the full rows inline, under the common ones. Every section collapses; collapsed and
  expanded states are remembered per section in preferences.
- **G3 One body of code per section.** Common and full rows come from one function
  (`SectionMode::Quick` / `SectionMode::Full`, or an equivalent `full: bool`); no row is
  written twice.
- **G4 Unique names (D).** The panel is **Properties**; its tabs are **Object**,
  **Animations**, **Slide**, **Course**. Each concept has one name; no panel is called Format,
  Animate, Slide Properties, Course and Player, Shape Style or Animation any more.
- **G5 Scoped layout (B).** Left: structure (Slides). Right: what the selection is and does
  (Properties above, Triggers below). Bottom: time and the slide's working tabs (Timeline,
  States, Notes) with Slide Layers at its right.
- **G6 Format clean-up (what is left of A).** In the Object tab the object's name and kind
  icon head the panel; the ID moves to an **Advanced** section at the end; the icon bar that
  repeats ribbon commands (align, arrange) is removed.

## Non-goals

- Section tear-off into floating windows, pin-to-inspector, custom panels and workspace presets
  (`panels.md` › Customization). They come later, on top of this model.
- The preview-slot and auto-close of settings panels proposed as A1/A2: with no settings tabs
  left they have nothing to act on.
- New authoring features. Every control that exists today keeps working; controls drawn
  disabled stay disabled with their reasons.
- Translations. Code carries English only; craft-i18n catalogs are separate
  (`docs/ui/localization.md`).
- Runtime behaviour: nothing changes in `coursecraft-logic`, so `docs/spec/triggers.md` is
  untouched.

## Anti-goals (a failure even if it works)

- A control lost on the way, or reachable only from a place the author cannot guess.
- A Properties panel that is a stack of the old panels under new headers (duplicate rows in
  common and More…).
- Losing an author's place: switching selection must not collapse what they expanded.
- Any `unwrap`/`panic` path, any wasm breakage, any engine bypass (golden rules 1, 2, 7).

## Constraints

- Golden rules in `AGENTS.md`: never crash, everything is an engine command, layering, wasm for
  L0–L5, UI follows `docs/ui/` and every string goes through `tl!`.
- Each step updates `docs/ui/panels.md`, `ribbon.md` / `contextual-tabs.md`,
  `shell-panels-dialogs.md` and `feature-parity.md` (with summary counts) in the same commit.
- `cargo xtask ci` passes at the end of every step (controller runs it; subagents run focused
  tests, per project memory).
- Saved preferences from older builds must load without error (`dock::forget_unknown_panels`
  drops names the build no longer knows).

## Approaches considered

1. **Migrate category by category (chosen).** Add the Properties panel with a section registry,
   then move one category at a time; each step merges quick and full rows into one function,
   deletes the old panel and points its ↘ at the section. Every step is a working commit.
   Cost: old and new coexist for a few commits.
2. **Rewrite in one go.** Cleaner on paper; in practice ~20k lines in one diff, many bughunt
   tests to fix at once, high regression risk.
3. **Container only.** Properties stacks the existing panels as accordion sections without
   merging code. Fast, but keeps duplicate rows — the opposite of the goal.

The owner chose approach 1 and the order: spec → B → C + D together, category by category.
For "full" rows the owner chose **More… in place** over a one-open-at-a-time accordion and over
a sub-page with Back.

## Design

### Properties panel

`Panel::Properties`, family Inspectors, closable, default place: top of the right column.
Tab row: Object | Animations | Slide | Course (`PropertiesTab`, replacing `InspectorTab`).

**Tab follows the selection** (today's behaviour, kept): selecting an object shows Object
unless Animations is showing, which stays; clearing the selection or selecting a slide shows
Slide; entering the Course Map shows Slide. Course is only chosen by the author or a launcher.

**Object tab sections, top to bottom** (only those that apply to the selected kind are drawn;
inside a section, controls that do not apply are disabled with their reason):

| Section | Common rows | More… adds | Today in |
|---|---|---|---|
| header (no title) | kind icon, name (rename), opacity | — | Format |
| Style | shape kind, fill, outline | gradient/picture fill, outline details, effects (shadow, glow, reflection, soft edge, 3D), picture frame/shape/adjustments | Format, Shape Style panel |
| Text | font, weight, size, style, colour, align | Font, Paragraph, Text Box sections of the Text panel | Format › Text, Text panel |
| Size and Position | X, Y, W, H, rotation | aspect lock, flips, position from, lock | Format, Size and Position panel |
| Picture / Video / Audio (per kind) | the rows Format shows today | the Media panel's rows | Format, Media panel |
| Table | rows, columns, cell | Style, Layout, Borders of the Table panel | Format, Table panel |
| kind-specific (Slider, Marker, Draggable, Input, Timer, Meter, Scroll panel, Button…) | as Format today | — | Format |
| Question | as Format today | — | Format |
| States | compact states list | — | Format |
| Accessibility | alt text / accessible name, hidden from screen readers | Accessibility panel's object rows | Format, Accessibility panel |
| Advanced | ID | — | Format |

**Picture controls have one owner each** (planner's call, so parallel steps never move the
same row):

| Control | Section |
|---|---|
| replace picture, reset to original size, scale %, numeric crop, Replace/Crop, compression, adjustments (brightness, contrast, recolour…) | Picture |
| picture frame, picture shape, border, picture effects | Style |
| X, Y, W, H, rotation, flips, aspect lock, position from, lock | Size and Position |

**Animations tab:** Entrance, Emphasis, Exit, Motion paths (the selected object), then
Transition (the slide). The Animate inspector's cards are the common rows; the Animation and
Transition panels' extras are More….

**Slide tab:** Slide (title, master/layout, duration, advance, revisit, hide from navigation),
Background, Player on this slide, Draw, Question, Accessibility (focus order, contrast check),
Notes (only when the Notes panel is closed, as today). Slide Properties' extras are More….

**Course tab:** one collapsible section per former Player Properties tab, each with its own
More… and preferences entry (planner's call): General (title, ID, language, slide size, cover
image, background audio, output quality), Theme (colours, fonts — from the Theme panel), Player
features (with the live player preview at the top of the section), Menu, Resources, Glossary,
Player colours and effects, Text labels, Quiz & tracking. The Other tab's rows (Seekbar, Next
unlocks, Cover image) already exist in Course and Player; they are kept once, in Player
features (Seekbar, Next unlocks) and General (Cover image). The Player Properties dialog is
retired; Home › Player opens Course at Player features.

**More… and collapse state** live in preferences, keyed by section id, so they survive restarts
and selection changes. Default: every section expanded, every More… closed.

**Multi-selection, Master View, Edit-State Mode, question slides:** behave as the current
inspector does (`show_multi_properties`, master routing, state routing), inside the Object tab.

### Launchers (↘)

`UiAction::PanelAt(Panel, Section)` keeps its shape; the panel is always Properties. A launcher:
reveals Properties, shows the section's tab, expands the section, opens its More…, scrolls to it
and flashes its header. If the section does not apply to the selection, the tab shows a one-line
hint at the top ("Select a picture to change its style") instead of the section. Every inspector
section header keeps no ↘ (More… replaces it).

Rule 10 (the work opens its panel) becomes: editing text reveals Properties at Object › Text;
editing a table cell at Object › Table; Edit-State Mode still reveals the States panel.

### Panels that stay

| Panel | Family | Default place |
|---|---|---|
| Slides | Workspace | left column |
| Canvas | Workspace | centre (not closable) |
| Properties | Inspectors | right column, top |
| Triggers | Workspace | right column, bottom |
| Variables | Workspace | closed; opens as a tab beside Triggers (Triggers header, Insert › Variables) |
| Question | Workspace | closed; opens as a tab beside Triggers (Slides › Questions ↘, Question Tools) |
| Timeline, States, Notes | Workspace | bottom group, tabs in that order |
| Slide Layers | Workspace | right of the bottom group |
| Grid and Guides | Tools (new family) | closed; opens beside Properties (View › Show ↘) |
| AI | Tools | closed; opens beside Properties (AI › AI Panel) |

View › Panels lists Workspace, Properties, Tools. Every panel but Canvas closes.

### Default layout (B)

```
┌────────┬──────────────────────────────┬──────────────┐
│ Slides │ Canvas                       │ Properties   │
│        │                              │              │
│        ├───────────────────┬──────────┤──────────────┤
│        │ Timeline│States│Notes│Layers │ Triggers     │
└────────┴───────────────────┴──────────┴──────────────┘
```

Right column split: Properties ~60 %, Triggers ~40 %.

Triggers, Variables and Question stop being `BottomTab`s: `Panel::bottom_tab()` keeps only
Timeline and States, and code that reveals them goes through `dock::reveal`.

**Saved layouts:** a new preference `layout_generation` (absent = 1), added in **step 2**, not
step 1, so one reset covers both the B layout and Properties whether or not builds in between
reach users (planner's call). Step 1 changes only the default layout. On load, a layout saved
with a generation below 2 is replaced by the new default once, and a status toast says
"Panel layout updated to the new arrangement. View › Reset Panel Layout restores it any time."
Removed panel names are dropped by `forget_unknown_panels` as today.

**Docking off** (Preferences › Interface, a legacy mode): the fixed right inspector draws
Properties; Triggers, Variables and Question stay tabs of the fixed bottom area in this mode
only (`BottomTab` keeps them; `Panel::bottom_tab()` returns them only with docking off —
planner's call, smallest change to a legacy mode); floating settings windows are gone with the
settings panels; Grid and Guides and AI still float.

### Rules (replacing `panels.md` › Rules)

1. Every ↘ opens Properties at a section (or a Tools panel). No launcher opens a dialog.
2. One section, many launchers.
3. ↘ only reveals; it never collapses or closes.
4. Every panel closes, except Canvas.
5. One body of code per section, drawn Quick or Full.
6. Properties follows the selection; sections that do not apply to the selected kind are not
   drawn, controls inside a drawn section that do not apply are disabled with their reason.
7. Missing features are drawn disabled and counted in `feature-parity.md`.
8. Every change is an engine command.
9. A saved layout survives new panels; generation 2 is the one-time exception above.
10. The work opens its section (text → Object › Text, table cell → Object › Table) or panel
    (Edit-State Mode → States).

## Order of work

| Step | What | Files mostly touched |
|---|---|---|
| 0 | Spec: rewrite `docs/ui/panels.md`, update `shell-panels-dialogs.md` window layout | docs |
| 1 | Layout B: default layout, Triggers/Variables/Question out of the docked bottom group, Tools family | `dock.rs`, `panels.rs`, `timeline.rs`, `triggers.rs`, `variables.rs`, `ui_state.rs`, prefs |
| 2 | Properties skeleton: `Panel::Properties`, `PropertiesTab`, section registry with collapse/More… state, launcher routing; the four inspectors become its tabs; Object tab G6 clean-up; `layout_generation` 2 with the one-time reset | `properties/mod.rs`, `panels.rs`, `dock.rs`, `ribbon/spec.rs` |
| 3a | Size and Position into Object | `size_panel.rs`, `properties/mod.rs` (position/rotate rows) |
| 3b | Media into Object | `media_panel.rs`, `properties/media.rs` |
| 3c | Table into Object | `table_panel.rs`, `properties/table_chart.rs` |
| 3d | Accessibility into Object and Slide | `a11y_panel.rs`, `alt_text.rs`, `focus_order.rs` |
| 3e | Text and Style into Object | `properties/shape_text.rs`, `picture_style.rs`, `shape_effects.rs` |
| 3f | Animation and Transition into Animations; Slide Properties into Slide | `anim_panel.rs`, `properties/slide.rs` |
| 3g | Theme, Course and Player, Player Properties into Course | `theme_dialog.rs`, `course_settings.rs`, `player_properties.rs` |
| 4 | Remove dead code (settings `Panel` variants, floating settings windows), final docs pass, parity counts | `panels.rs`, `dock.rs`, docs |

Steps 0 → 1 → 2 run in order. Steps 3a–3g touch disjoint code and can run in parallel in
separate worktrees, except that 3d and 3f both touch the Slide tab and 3a and 3e both touch
Object rows in `properties/mod.rs`; shared registry lines (`panels.rs`, `ribbon/spec.rs`) and
docs tables are merged by the controller. Step 4 runs last.

## Left to the builder

- Exact common/More… split inside a section where the table above says "as Format today".
- Section ids and the preferences shape for collapse/More… state.
- How the hint for a non-applicable launcher looks.
- Test names; each step keeps or ports the existing tests of what it moves.
