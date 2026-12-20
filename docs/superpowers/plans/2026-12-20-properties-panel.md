# Properties Panel and Scoped Dock Layout Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the four inspectors and the selection-bound settings panels with one Properties panel (tabs Object, Animations, Slide, Course; sections with "More…" in place), and lay the dock out by scope (Properties over Triggers on the right, Timeline/States/Notes + Slide Layers at the bottom).

**Architecture:** A `Panel::Properties` dock panel draws a `PropertiesTab` whose body is a list of `Section`s. Each section is drawn by one function called twice through `panels::show_section`: once with `SectionRows::Common`, once with `SectionRows::More` when its More… is open. Categories migrate one at a time; old settings panels become unreachable as they migrate and their `Panel` variants are deleted in the last task.

**Tech Stack:** Rust 2024, egui 0.37 (storytold fork), `craft_ui::docking`, craft-i18n `tl!`, `TestHarness` (`crates/ui-egui/src/test_harness.rs`).

**Spec:** `docs/superpowers/specs/2026-12-20-properties-panel-design.md` (read it; this plan argues from it).

## Global Constraints

- No `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` outside tests; `unsafe_code = "forbid"`.
- Every edit is an engine command; panels only dispatch.
- Every user-facing string goes through `tl!` (English only in code).
- Never break wasm for L0–L5; `crates/ui-egui` must still build for `wasm32-unknown-unknown`.
- Panel names: **Properties**; tabs **Object**, **Animations**, **Slide**, **Course**. No UI text may say Format, Animate, Slide Properties, Course and Player, Shape Style or Animation as a panel name after Task 10.
- Toast text, verbatim: `Panel layout updated to the new arrangement. View › Reset Panel Layout restores it any time.`
- Each task updates `docs/ui/panels.md`, and `ribbon.md` / `contextual-tabs.md` / `shell-panels-dialogs.md` / `feature-parity.md` (with summary counts) where its change touches them, in the same commit.
- `docs/spec/triggers.md` is not touched (no runtime change).
- Subagents run focused tests only (`cargo test -p coursecraft-ui-egui <filter>`); the controller runs `cargo xtask ci` after each task lands on `main` and before the next wave starts.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never commit `target/`, `.idea/`, `stage/`.

## Review Focus

1. **Old preferences**: a saved layout naming `format`, `animate`, `slide_inspector`, `course_inspector` or a removed settings panel (docked or floating), with or without `layout_generation` → loads, resets once to the new default, shows the toast once, never again. Test in Task 2 (`old_layout_resets_once_with_toast`) and Task 10 (`layout_naming_removed_settings_panels_loads`).
2. **Launcher with a selection the section does not apply to** (Picture Options ↘ with a shape, Table ↘ with nothing selected) → Properties shows the right tab with a one-line hint, no panic, no section drawn. Test in Task 2 (`launcher_for_absent_section_shows_hint`) and in each migration task for its own launcher.
3. **Multi-selection of mixed kinds** → Object tab still draws today's multi-selection rows; opening More… on a section there does not panic or duplicate rows. Test in Task 2 (`multi_selection_object_tab_draws_and_more_toggles`).
4. **Author closes Properties while editing text** → stays closed until the next edit starts, then reopens at Object › Text (rule 10). Test in Task 7 (`closed_properties_reopens_only_on_next_text_edit`).
5. **Narrow right column (260 px)** → tab names Object, Animations, Slide, Course drawn whole; no tab overflow. Test in Task 2 (`properties_tab_names_whole_at_min_width`).

---

## Waves

| Wave | Tasks | How |
|---|---|---|
| 1 | Task 0, Task 1, Task 2 | in order, one subagent each, on `main` |
| 2 | Task 3, Task 4, Task 5, Task 6 | parallel subagents, each in its own worktree (`isolation: "worktree"`); controller merges into `main` in that order, resolving conflicts in `ribbon/spec.rs` and docs tables, then runs `cargo xtask ci` |
| 3 | Task 7, Task 8, Task 9 | same as wave 2 |
| 4 | Task 10 | one subagent on `main` |

Why these waves: Task 3 (Size) and Task 7 (Text/Style) both touch Object rows in `properties/mod.rs`; Task 9 (A11y) and Task 8 (Animations/Slide) both touch the Slide tab in `properties/slide.rs`. Task 2 pre-declares every new `Section` variant so wave tasks never add enum variants; they change only their own arm of `Section::panel()`/`Section::tab()`.

---

### Task 0: Spec in `docs/ui/`

**Files:**
- Modify: `docs/ui/panels.md` (whole file)
- Modify: `docs/ui/shell-panels-dialogs.md` (§ Window layout, § Right panel, § Timeline / States / Notes, Dialogs row "Player Properties")
- Modify: `docs/ui/README.md` (one line pointing to the new model, if it describes inspectors)

- [ ] **Step 1:** Rewrite `docs/ui/panels.md` from the design doc: the Properties panel (tabs, Object/Animations/Slide/Course section tables including the picture-ownership table), Launchers, Panels that stay (with the Tools family), Default layout sketch, the ten Rules, docking-off behaviour, saved layouts (`layout_generation`), Customization (later) kept, and an Order of work table mirroring this plan's tasks with status ⛔ (planned) on every row. Keep a short "Before 2026-12-20" note linking to git history for the old model.
- [ ] **Step 2:** Update `shell-panels-dialogs.md` Window layout item 5 to the new layout; Right panel table: Properties above Triggers; bottom: Timeline, States, Notes with Slide Layers; Player Properties dialog row: "retired, see panels.md › Course tab" marked ⛔ until Task 6.
- [ ] **Step 3:** Commit (docs only: no CI).

```bash
git add docs/ui/panels.md docs/ui/shell-panels-dialogs.md docs/ui/README.md
git commit -m "UI spec: one Properties panel and a scoped dock layout"
```

---

### Task 1: Scoped dock layout (B)

**Files:**
- Modify: `crates/ui-egui/src/dock.rs` (`Panel::BOTTOM`, `default_layout`, `default_anchor`, `Panel::bottom_tab`, `edge_candidates`, `request_bottom_tab`, `reveal_bottom_tab`)
- Modify: `crates/ui-egui/src/panels.rs` (`Family::Tools`, `family()`, `open_at`)
- Modify: `crates/ui-egui/src/timeline.rs`, `triggers.rs`, `variables.rs` where they assume Triggers/Variables/Question are bottom tabs
- Modify: View › Panels menu code (grep `Family::ALL`)
- Test: `crates/ui-egui/src/m101_layout_scoped_tests.rs` (new, registered in `lib.rs` under `#[cfg(test)]`)

**Interfaces:**
- Produces: `Family::Tools` (label `"Tools"`), `Family::ALL == [Workspace, Inspectors, Tools, Settings]` (Settings disappears in Task 10). `default_layout()` shape below. `Panel::bottom_tab(self, docked: bool) -> Option<BottomTab>`: with `docked == true` returns `Some` only for Timeline and States; with `false` also Triggers, Variables, Question.

Default layout after this task (inspectors still separate panels until Task 2):

```
Split H FixedFirst(220): Slides
  | Split H FixedSecond(PROPERTIES_PANEL_WIDTH):
      Split V FixedSecond(220): Canvas
          | Split H FixedSecond(LAYERS_PANEL_WIDTH): Tabs[Timeline, States, Notes] | Tabs[Layers]
    | Split V Ratio(0.6): Tabs[Format, Animate, SlideInspector, CourseInspector] | Tabs[Triggers]
```

(Use whatever `SplitSize` variant craft-ui offers for a proportional split; if none, `FixedSecond(320.0)` for Triggers.)

- [ ] **Step 1: Write failing tests** in `m101_layout_scoped_tests.rs`, using the `harness(docked)` / `group_of` helpers pattern from `panels_tests.rs`:
  - `default_layout_right_column_is_inspectors_over_triggers`: `group_of(h, Panel::Triggers) == vec![Panel::Triggers]`; Triggers' rect is right of Canvas' rect and below Format's rect (`h.editor.ui.dock.rect`).
  - `default_bottom_group_is_timeline_states_notes`: `group_of(h, Panel::Timeline) == vec![Timeline, States, Notes]`.
  - `variables_and_question_closed_by_default_open_beside_triggers`: `!dock::is_open(Variables)`, `!dock::is_open(Question)`; after `panels::open_at(&mut h.editor, Panel::Variables, None)` and a frame, `group_of(h, Variables)` contains `Triggers`.
  - `bottom_tab_request_for_triggers_reveals_right_column`: `dock::request_bottom_tab(&mut h.editor, BottomTab::Triggers)` → Triggers open and active; Timeline group unchanged.
  - `docking_off_keeps_triggers_as_bottom_tab`: `harness(false)`; `Panel::Triggers.bottom_tab(false) == Some(BottomTab::Triggers)`; the fixed bottom area draws a "Triggers" tab (`h.find_text("Triggers").is_some()`).
  - `grid_and_ai_are_tools_family`: `panels::family(Panel::GridGuides) == Family::Tools`, same for `Panel::Ai`.
- [ ] **Step 2:** Run `cargo test -p coursecraft-ui-egui m101_layout_scoped` → FAIL.
- [ ] **Step 3:** Implement. `default_anchor`: Variables and Question anchor to Triggers; Tools panels anchor to the first open inspector. Fix existing tests that asserted the old bottom group (`dock_tests.rs`, `panels_tests.rs`, `m95_layout_tests.rs`, `u11_triggers_vars_question_tests.rs`): update expectations to the new layout, never delete a test's intent.
- [ ] **Step 4:** Run `cargo test -p coursecraft-ui-egui dock panels m95_layout u11 m101_layout_scoped` → PASS.
- [ ] **Step 5:** Update `docs/ui/panels.md` Order of work row Task 1 → ✅, `shell-panels-dialogs.md` Timeline/Right panel rows. Commit `Dock: Properties column over Triggers, bottom keeps Timeline, States, Notes`.

---

### Task 2: Properties skeleton, unique names, Format clean-up, one-time layout reset

**Files:**
- Create: `crates/ui-egui/src/properties/sections.rs` (section wrapper + state)
- Modify: `crates/ui-egui/src/properties/mod.rs` (`InspectorTab` → `PropertiesTab`, tab row, `show_format_tab` → `show_object_tab`, G6)
- Modify: `crates/ui-egui/src/properties/slide.rs` (`show_animate_tab`, `show_slide_tab`, `show_course_tab` wrapped in sections)
- Modify: `crates/ui-egui/src/dock.rs` (`Panel::Properties`, remove `Format`, `Animate`, `SlideInspector`, `CourseInspector`; `INSPECTORS`; `LayoutPrefs`; `load_workspace`)
- Modify: `crates/ui-egui/src/panels.rs` (new `Section` variants, `Section::id`, `Section::tab`, `open_at` for Properties, hint)
- Modify: `crates/ui-egui/src/lib.rs` (`ui.inspector_tab` → `ui.properties_tab`, `set_layout_prefs`, `layout_prefs`, docking-off fixed inspector)
- Modify: `apps/coursecraft/src/prefs.rs` (`layout_generation: u32` `#[serde(default)]`, `properties_sections: SectionPrefs` `#[serde(default)]`, mapping in `layout()`/`set_layout()`)
- Test: `crates/ui-egui/src/m101_properties_tests.rs` (new)

**Interfaces (Produces — every later task relies on these names):**

```rust
// properties/mod.rs
pub enum PropertiesTab { #[default] Object, Animations, Slide, Course }
impl PropertiesTab { pub fn name(self) -> &'static str } // "Object", "Animations", "Slide", "Course"

// properties/sections.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionRows { Common, More }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SectionPrefs { pub collapsed: Vec<String>, pub more_open: Vec<String> } // Section::id strings
/// Header with collapse chevron, then `draw(Common)`; when `has_more`, a "More…"/"Less" link,
/// and `draw(More)` while open. Reads/writes `editor.ui.panels.sections`.
pub fn show_section(editor: &mut Editor, ui: &mut Ui, section: Section, has_more: bool,
                    draw: impl FnMut(&mut Editor, &mut Ui, SectionRows));

// panels.rs — new variants (keep every existing one until Task 10)
ObjectStyle, ObjectText, ObjectSize, ObjectPicture, ObjectVideo, ObjectAudio, ObjectTable,
ObjectKind, ObjectQuestion, ObjectStates, ObjectA11y, ObjectAdvanced,
AnimEntrance, AnimEmphasis, AnimExit, AnimMotionPaths,
SlideGeneral, SlideDraw, SlideQuestion, SlideA11y, SlideNotes,
CourseTheme, CoursePlayerFeatures, CourseMenu, CourseResources, CourseGlossary, CoursePlayerColours
// reused as Properties sections: Transition, SlideBackground, SlidePlayer, CourseGeneral, CourseLabels, CourseQuiz
impl Section {
    pub fn id(self) -> &'static str;              // stable snake_case, e.g. "object_text"
    pub fn tab(self) -> Option<PropertiesTab>;     // None for sections of settings/Tools panels
}
// PanelsState gains: pub sections: SectionPrefs, pub hint: Option<Section>

// dock.rs
Panel::Properties  // serde "properties"; family Inspectors; title "Properties"
pub struct LayoutPrefs { /* existing */ pub layout_generation: u32, pub sections: SectionPrefs }
pub const LAYOUT_GENERATION: u32 = 2;
```

`Section::panel()` returns `Panel::Properties` for every new variant and for the six reused ones **only once their category migrates** (Transition/SlideBackground/SlidePlayer in Task 8, CourseGeneral/CourseLabels/CourseQuiz in Task 6); until then the reused ones keep their old panel.

Object tab order in this task (common rows = what Format draws today, no More… yet): header (kind icon, name, opacity) → ObjectStyle → ObjectText → ObjectSize → ObjectPicture/Video/Audio → ObjectTable → ObjectKind → ObjectQuestion → ObjectStates → ObjectA11y → ObjectAdvanced (ID). Remove the align/arrange icon bar at the top of the Format tab. Animations tab: AnimEntrance, AnimEmphasis, AnimExit, AnimMotionPaths, Transition. Slide tab: SlideGeneral, SlideBackground, SlidePlayer, SlideDraw, SlideQuestion, SlideNotes. Course tab: CourseGeneral, CourseQuiz (others arrive in Task 6). A section that does not apply to the selection's kind is not drawn.

- [ ] **Step 1: Write failing tests** in `m101_properties_tests.rs`:
  - `default_layout_has_properties_over_triggers`: `group_of(h, Panel::Properties) == vec![Panel::Properties]`; Triggers below it.
  - `properties_tab_follows_selection`: select `title` → `properties_tab == Object`; set `Animations`, select another object → stays `Animations`; clear selection → `Slide`.
  - `properties_tab_names_whole_at_min_width`: right column at `PROPERTIES_PANEL_MIN_WIDTH`; `find_text` finds each of "Object", "Animations", "Slide", "Course"; `find_text_containing("…")` finds no tab label.
  - `object_tab_header_first_id_last`: with `title` selected, y of the name field < y of "Style" header; y of "ID" > y of "Accessibility" header.
  - `object_tab_has_no_align_icon_bar`: no `find_icon(Icon::AlignLeft)` inside `dock.rect(Panel::Properties)`.
  - `section_collapse_and_more_survive_selection_and_prefs`: collapse ObjectText, select another text object → still collapsed; `layout_prefs()` → `set_layout_prefs()` on a fresh harness → still collapsed.
  - `old_layout_resets_once_with_toast`: `load` a workspace JSON containing `"format"` and generation absent → layout equals `default_layout()`, status shows the toast text verbatim, `layout_generation == 2`; reload the saved prefs → no toast.
  - `generation_2_layout_is_kept`: a custom layout saved at generation 2 loads unchanged.
  - `launcher_for_absent_section_shows_hint`: nothing selected, `panels::open_at(editor, Panel::Properties, Some(Section::ObjectPicture))` → tab Object, `find_text_containing("Select a picture")` is some, no "Picture" section header.
  - `multi_selection_object_tab_draws_and_more_toggles`: select two objects of different kinds → Object tab draws today's multi rows (a row label present before and after); toggling More… on any drawn section that has one keeps that label count at 1.
  - `docking_off_fixed_inspector_draws_properties`: `harness(false)` → "Object" tab drawn in the fixed right panel.
- [ ] **Step 2:** Run `cargo test -p coursecraft-ui-egui m101_properties` → FAIL.
- [ ] **Step 3:** Implement per the Interfaces block. `load_workspace` takes the saved generation: below `LAYOUT_GENERATION` → default workspace and `editor.set_status(tl!(TOAST))` once; `layout_prefs()` always writes `LAYOUT_GENERATION`. Rename `InspectorTab` usages (≈104) mechanically; rename tests' expectations from "Format"/"Animate" to "Object"/"Animations".
- [ ] **Step 4:** Run `cargo test -p coursecraft-ui-egui` (whole crate: the rename touches many tests) → PASS.
- [ ] **Step 5:** Docs: panels.md Task 2 ✅, the inspector rows in `shell-panels-dialogs.md`, `feature-parity.md` wherever it names Format/Animate/Slide/Course inspectors. Commit `Properties panel: Object, Animations, Slide and Course tabs replace the four inspectors`.

---

### Migration task template (Tasks 3–9)

Every migration task has the same shape; each task below gives only its specifics.

**Interfaces:** Consumes `show_section`, `SectionRows`, `Section::{id,tab}`, `PropertiesTab`, `panels::open_at` from Task 2. Produces nothing new for other tasks.

- [ ] **Step 1: Write failing tests** in `crates/ui-egui/src/m101_<name>_tests.rs`:
  - `<launcher>_opens_properties_at_<section>_with_more_open` for each launcher listed: run the ribbon action (`spec::Action::Ui(UiAction::PanelAt(..))` dispatch as in `panels_tests.rs`) with a matching selection → `dock::is_open(Panel::Properties)`, `properties_tab == <tab>`, section expanded and its More… open, a More-only row label visible.
  - `<section>_rows_drawn_once`: with More… open, each listed More-only label has `find_texts(label).len() == 1` inside Properties.
  - `<section>_more_row_dispatches_<command>`: change one listed More-only control → the engine command named dispatches (assert course state changed, undo restores it).
  - Launcher with a non-matching selection → hint (Review Focus 2).
- [ ] **Step 2:** Run `cargo test -p coursecraft-ui-egui m101_<name>` → FAIL.
- [ ] **Step 3:** Move the old panel's rows into the section function as `SectionRows::More` rows, beside the Format rows that become `SectionRows::Common`; delete rows that would now be drawn twice. Point each listed launcher in `ribbon/spec.rs` (and context menu entries) to `UiAction::PanelAt(Panel::Properties, <section>)`. Change this category's arms of `Section::panel()`/`Section::tab()`. Delete the old panel's `show` body and module; leave its `Panel` variant (removed in Task 10), making `body()` draw nothing for it. Port the old panel's tests to drive Properties; keep every assertion about what a control does.
- [ ] **Step 4:** Run `cargo test -p coursecraft-ui-egui m101_<name> <old test modules listed>` → PASS.
- [ ] **Step 5:** Docs: panels.md row ✅; ribbon.md / contextual-tabs.md launcher cells now say "Properties › <tab> › <section>"; feature-parity.md rows that name the old panel. Commit `Properties: <category> moves into <tab> › <section>`.

---

### Task 3: Size and Position → Object › Size and Position (wave 2)

- Files: `size_panel.rs` (delete), `properties/mod.rs` (Position & Size, Rotate rows), `ribbon/spec.rs`, `menu.rs` / `timeline_menu.rs` context entries "Size and Position…".
- Section: `ObjectSize`. Common: X, Y, W, H, rotation. More: aspect lock, flips, position from, lock. (Scale %, reset size, numeric crop belong to Picture, Task 4.)
- Launchers: Drawing/Button/Picture Tools › Size and Position ↘, Animations › Size and Position (button and ↘), context menu Size and Position….
- More-only labels for tests: "Lock aspect ratio", "Flip horizontal", "From". Command: aspect lock → `object.update`.
- Old tests to port: grep `SizePosition` in `*_tests.rs` (`m39_f_theme_size_tests.rs`, `panels_tests.rs`).

### Task 4: Media → Object › Picture / Video / Audio (wave 2)

- Files: `media_panel.rs` (delete), `properties/media.rs`, `replace_crop.rs`, `ribbon/spec.rs`, `contextual-tabs.md`.
- Sections: `ObjectPicture`, `ObjectVideo`, `ObjectAudio` (per kind). Picture owns: replace, reset to original size, scale %, numeric crop, Replace/Crop, compression, adjustments. Not frame/shape/border/effects (Task 7).
- Launchers: Picture Tools › Adjust ↘, Video Options ↘, Audio Options ↘.
- More-only labels: "Scale", "Reset to original size", "Compression", "Fade in", "Trim". Command: picture scale → `object.update`.
- Old tests: grep `Panel::Media`, `media_panel` (`m85_compression_tests.rs`, `m50_content_media_tests.rs`).

### Task 5: Table → Object › Table (wave 2)

- Files: `table_panel.rs` (delete), `properties/table_chart.rs`, `ribbon/spec.rs`, `panels::wanted` (table cell → `ObjectTable`).
- Section: `ObjectTable`. Common: rows, columns, cell. More: Style (header/total/banded rows and columns, presets, colour), Layout (cell margins, merge right/down, split), Borders (presets, pen colour, width).
- Launchers: Table Tools group ↘s, Format › Table ↘ (now the More… link).
- More-only labels: "Header row", "Merge right", "Pen colour". Command: header row → table command used by the old panel.
- Extra test: `editing_table_cell_opens_object_table`.
- Old tests: grep `Panel::Table`, `table_panel`.

### Task 6: Course: Theme, Course and Player, Player Properties → Course tab (wave 2)

- Files: `theme_dialog.rs` (panel body moves; the separate Theme Fonts window stays), `course_settings.rs` (delete panel), `player_properties.rs` (delete dialog), `properties/slide.rs` (`show_course_tab`), `ribbon/spec.rs`, status bar theme pill (`status.rs`).
- Sections: `CourseGeneral` (title, ID, language, slide size, cover image, background audio, output quality), `CourseTheme`, `CoursePlayerFeatures` (live player preview at its top; Seekbar, Next unlocks), `CourseMenu`, `CourseResources`, `CourseGlossary`, `CoursePlayerColours`, `CourseLabels`, `CourseQuiz`. Each with its own More… where the old panel had more rows than the Course inspector.
- Launchers: Design › Setup ↘ → CourseGeneral; Design › Themes ↘ and Theme Options ↘, status bar theme pill → CourseTheme; Home › Player → CoursePlayerFeatures; Course inspector "Course settings…"/"Theme…" buttons removed (now sections).
- Tests add: `home_player_opens_course_player_features`; `player_properties_other_rows_drawn_once` ("Seekbar", "Next unlocks", "Cover image" each `len() == 1` with all More… open).
- Old tests: `player_properties.rs` tests, `course_settings_tabs_tests.rs`, `m39_f_theme_size_tests.rs`, `u13_core_authoring_dialogs_tests.rs`.

### Task 7: Text and Style → Object › Text, Object › Style (wave 3)

- Files: `properties/shape_text.rs` (`show_text_panel`, `show_shape_style_panel` bodies become More rows; `show_text_controls(full)` → `SectionRows`), `picture_style.rs`, `shape_effects.rs`, `effect_3d_ui.rs`, `button_border.rs`, `panels::wanted` (inline edit → `ObjectText`).
- Sections: `ObjectText` (Common: font, weight, size, style, colour, align; More: Font, Paragraph, Text Box sub-headings with today's Text panel rows). `ObjectStyle` (Common: shape kind, fill, outline; More: gradient/picture fill, outline details, effects, picture frame, picture shape, border, picture effects).
- Launchers: Home › Font ↘, Home › Paragraph ↘, Drawing Tools text groups, Home › Drawing ↘, Shape Styles ↘, Button Styles ↘, Picture Styles ↘.
- More-only labels: "Space before", "Tab stops", "Columns", "Glow", "Soft edges". Command: space before → text style command used by the Text panel.
- Tests add: `editing_text_opens_object_text`; `closed_properties_reopens_only_on_next_text_edit` (Review Focus 4).
- Old tests: `text_format_tests.rs`, `m39_t_text_tests.rs`, `fill_style_tests.rs`, `f22_fill_outline_dash_tests.rs`, `u23_shadow_glow_opacity_tests.rs`, `panels_tests.rs` (Text panel parts).

### Task 8: Animation, Transition, Slide Properties → Animations and Slide tabs (wave 3)

- Files: `anim_panel.rs` (panel shell deleted; `show_card`/`show_emphasis_card` stay as section bodies), `properties/slide.rs` (`show_animate_tab`, `show_slide_tab`, `show_slide_properties_panel` deleted), `ribbon/spec.rs`.
- Sections: `AnimEntrance`, `AnimEmphasis`, `AnimExit`, `AnimMotionPaths`, `Transition` (More: the Animation/Transition panels' extras, paragraph start times); `SlideGeneral` (title, master/layout, duration, advance, revisit, hide from navigation, mouse cursor), `SlideBackground`, `SlidePlayer`, `SlideDraw`, `SlideQuestion`, `SlideNotes`.
- Launchers: Animations › Entrance/Exit/Emphasis/Motion/Advanced ↘ → matching Anim section; Transitions › Timing ↘ → Transition; Slides › Slide ↘ → SlideGeneral; Design › Background ↘ and contextual Background ↘ → SlideBackground.
- More-only labels: "Paragraph start times", "Apply to All", "Hide background graphics", "Use the title on the slide".
- Old tests: `m42_anim_panels_tests.rs`, `m42_path_options_tests.rs`, `m100_*` slide panel tests, `m41_cursor_tests.rs`.

### Task 9: Accessibility → Object › Accessibility, Slide › Accessibility (wave 3)

- Files: `a11y_panel.rs` (delete), `alt_text.rs`, `focus_order.rs`, `properties/mod.rs` (`show_accessibility_section`), `properties/slide.rs` (add `SlideA11y` after `SlideNotes` — coordinate: this is the only Slide-tab line this task adds).
- Sections: `ObjectA11y` (Common: alt text / accessible name, hidden from screen readers; More: the panel's other object rows). `SlideA11y` (focus & tab order, contrast check).
- Launchers: context menu Accessibility…, timeline row Accessibility…, Format › Accessibility ↘ (now More…).
- More-only labels: "Focus order", "Check contrast".
- Old tests: `m27_find_a11y_tests.rs`, `alt_text_tests.rs`, panels tests for Accessibility.

---

### Task 10: Remove dead panels, final docs

**Files:**
- Modify: `crates/ui-egui/src/dock.rs` (delete variants `Text`, `SizePosition`, `ShapeStyle`, `Animation`, `Transition`, `Media`, `Table`, `Accessibility`, `SlideProperties`, `Theme`, `CoursePlayer`; `ALL` length), `panels.rs` (delete `Family::Settings`, old `Section` variants `Font`, `Paragraph`, `TextBox`, `Size`, `Rotate`, `Position`, `Fill`, `Outline`, `Animations`, `MediaPicture`, `MediaVideo`, `MediaAudio`, `TableStyle`, `TableLayout`, `TableBorders`, `A11yObject`, `A11yFocusOrder`, `A11yContrast`, `SlideOptions`, `ThemeColors`, `ThemeFonts`, `CoursePlayer`; `has_floating_body` keeps only `GridGuides`, `Ai`), `toolbar.rs`/`menu.rs` references.
- Modify: all docs listed in Global Constraints; feature-parity summary counts recomputed.
- Test: `m101_properties_tests.rs` adds `layout_naming_removed_settings_panels_loads` (saved layout at generation 2 with `"shape_style"` docked and `"media"` floating → loads, both dropped, Properties open) and `no_panel_title_uses_old_names` (for every `Panel::ALL`, title ∉ {"Format","Animate","Slide Properties","Course and Player","Shape Style","Animation"}).

- [ ] **Step 1:** Write the two tests → run → FAIL (old variants still exist).
- [ ] **Step 2:** Delete the variants and every arm; fix compile errors only by removing dead arms.
- [ ] **Step 3:** Run `cargo test -p coursecraft-ui-egui` → PASS.
- [ ] **Step 4:** Docs final pass: panels.md every row ✅, Customization section intact; ribbon.md / contextual-tabs.md have no launcher naming a removed panel (`grep -n "Shape Style panel\|Media panel\|Text panel\|Course and Player panel" docs/ui` returns nothing).
- [ ] **Step 5:** Controller runs `cargo xtask ci`. Commit `Panels: remove the retired settings panels`.
