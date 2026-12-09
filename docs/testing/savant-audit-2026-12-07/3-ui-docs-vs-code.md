I'll audit the contract against the code. First, let me see which UI sources exist in this checkout.
Let me verify some numeric claims in the docs against the code (counts of built-ins, effects, transitions, table presets).
Let me systematically diff the ribbon spec's control labels against the docs text to find controls the docs never mention.
# CourseCraft UI contract audit

Read-only audit. I compared `docs/ui/*.md` (dated 2026-11-23/24) with the editor code in `crates/ui-egui` and `apps/coursecraft`. Line numbers are from this checkout. I quote only what I could point to, and I mark anything I could not settle as **unsure**. Nothing was changed.

The docs are older than the code, which explains some drift. It does not explain rows that contradict the same document two lines away.

---

## A. Docs say built, code draws disabled

### F1 · Core ribbon buttons documented built are drawn disabled · **high**

**Where:** `docs/ui/ribbon.md` › Home (Course Map/Slide), Insert, Slides, Design, versus `crates/ui-egui/src/ribbon/spec.rs`.

**Doc:** `| | Apply Layout | SS | slide.set_master | ✅ |` (lines 122 and 154); `| | Quick Styles | LS | object.apply_style | ✅ |` (182); `| | Hyperlink | S | text.set_link | ✅ |` (215); `| | Question Banks | LS | bank.create, ui:banks.manage | ✅ |` (120); `| Background ↘ | Background Styles | SS | slide.set_background | ✅ |` (253).

The same file says the opposite at line 99: `Built features that the ribbon doesn't reach yet (Hyperlink, Apply Layout, Question Banks, Quick Styles) are drawn disabled with "Not available yet: ribbon wiring".`

**Code:** `spec.rs:740` and `:1100` `NotYet(WIRING_SLIDE)` for Apply Layout; `:1006` `NotYet(WIRING_FORMAT)` for Quick Styles; `:1500` `NotYet(WIRING_FORMAT)` for Hyperlink; `:1082` and `:1702` `NotYet(WIRING_BANKS)` for Question Banks; `:2037` `NotYet(WIRING_SLIDE)` for Background Styles. `WIRING_FORMAT` is `"ribbon wiring (use the Format inspector)"` (`spec.rs:535`).

**Why it matters:** the legend defines ✅ as "enabled … dispatches an existing engine command". These five say the opposite. A reader of the docs, or the roadmap, believes the ribbon reaches them. Line 99 and line 249 of the same file already admit it does not.

### F2 · Video and Audio Tools options are documented ✅ but disabled · **high**

**Where:** `docs/ui/contextual-tabs.md` › Video Tools › Options and Audio Tools › Options, versus `crates/ui-egui/src/ribbon/spec.rs` › `VIDEO_OPTIONS` / `AUDIO_OPTIONS`.

**Doc:** `| Play | Preview | L | ui:media.preview | ✅ |` (114 and 131); `| Video Options ↘ | Volume | LS | object.set_media {volume} | ✅ |` (115); `| | Video Controls: Show / Hide | C | object.set_media {controls} | ✅ |` (121); `| Audio Options ↘ | Audio Volume | LS | object.set_media {volume} | ✅ |` (132). The Video Editor and Audio Editor rows are 🟡.

**Code:** `spec.rs:3189` `NotYet("playing one media object in the editor")` for Preview; `:3202` `NotYet(WIRING_MEDIA)` for Volume; `:3243` `NotYet(WIRING_MEDIA)` for Play Video; the Video Controls item follows with `NotYet(WIRING_MEDIA)`; `:3289` and `:3302` repeat this for Audio. `WIRING_MEDIA` is `"ribbon wiring (use the Format inspector's media rows)"` (`spec.rs:2473`).

**Why it matters:** almost the whole contextual media surface is inert, yet the doc presents it as working. Only Replace, Export and Import Captions are wired. This is the largest single block of false ✅s.

### F3 · Question Tools settings are documented ✅/🟡 but disabled · **medium**

**Where:** `docs/ui/contextual-tabs.md` › Question Tools › Design, versus `crates/ui-egui/src/ribbon/spec.rs` › `QUESTION_DESIGN`.

**Doc:** `| Display | Feedback: By Question / By Choice / None | C | question.set {feedback} | 🟡 |` (206); `| | Results Slide | C | question.set {results} | ✅ |` (208); `| Scoring | Score: By Question / By Choice | C | question.set {scoring} | 🟡 |` (209); `| | Attempts | C | question.set {attempts} | ✅ |` (210).

**Code:** `spec.rs:3608` Feedback `NotYet(WIRING_QUESTION)`; `:3625` Results Slide `NotYet(WIRING_QUESTION)`; `:3639` Score `NotYet(WIRING_QUESTION)`; `:3646` Attempts `NotYet(WIRING_QUESTION)`. `WIRING_QUESTION` is `"ribbon wiring (use the Question panel)"` (`spec.rs:2474`).

**Why it matters:** the settings really exist in the Question panel (`question.rs`), but the ribbon controls do not. The status column describes the control, so ✅ is wrong there; the honest entry is ⛔ with "use the Question panel".

### F4 · Picture Tools statuses disagree with the code · **medium**

**Where:** `docs/ui/contextual-tabs.md` › Picture Tools › Format, versus `spec.rs` › `PICTURE_FORMAT`.

**Doc:** `| | Recolour | SS | course.recolor | 🟡 | recolours SVG/icons; photos ⛔ |` (94); `| | Picture Border | SS | object.update {outline} | ✅ | drawn disabled: ribbon wiring (Format inspector) |` (100); Picture Effects is ⛔ with "drawn disabled".

**Code:** `picture_fmt.recolor` is `NotYet("recolouring photos")`; `picture_fmt.border` is `NotYet(WIRING_FORMAT)`; `picture_fmt.effects` is `NotYet(WIRING_FORMAT)`.

**Why it matters:** line 100 is self-contradictory: a ✅ row whose note says it is drawn disabled. The 🟡 rows are fully disabled, not partly enabled. A reader cannot tell which picture controls work.

---

## B. Docs say not built, code has it

### F5 · "Edit Question" is marked ⛔ but is wired · **medium**

**Where:** `docs/ui/contextual-tabs.md` › Question Tools › Design (AI group), versus `spec.rs` › `QUESTION_DESIGN`.

**Doc:** `| AI | Edit Question / Insert Question | L | — | ⛔ | an Edit Question button opens the Question panel |` (211).

**Code:** `spec.rs:3660` `"question_design.edit" … ctx(ContextOp::QuestionPanel)`, and `ribbon/contextual.rs` runs it with `crate::dock::request_bottom_tab(editor, crate::BottomTab::Question);`. The button is enabled when the slide has a question.

**Why it matters:** this is the reverse of F1–F4. The docs hide a working control. The group is also called "Question" in the code, not "AI". The same group's **Insert Question** has no spec item at all, so the ⛔ there is correct but not drawn.

### F6 · Preview "Inspect" is ⛔ in one doc, ✅ in another, and built · **medium**

**Where:** `docs/ui/contextual-tabs.md` › Preview tab, `docs/ui/feature-parity.md` › Player, preview, publish, and `crates/ui-egui/src/preview.rs`.

**Doc:** contextual-tabs says `| | Inspect | L | ui:preview.inspect | ⛔ | variables and trigger log (the simulator has the data) |` (263). feature-parity says `| Preview: Inspect (variables, trigger log) | preview.rs, preview_why.rs (Variables F3, Effect log F2, "Why?" F4) | ✅ | M51 |` (267).

**Code:** `preview.rs` toggles the effect log on `F2`, variables on `F3`, and "Why?" on `F4`, and draws the matching side panels.

**Why it matters:** two docs make opposite claims about one control. The code settles it: it is built. Also, the `ui:preview.inspect` action id does not exist in `UiAction`; the window uses its own buttons and keys.

### F7 · Create New Theme Fonts is marked ⛔ but is built · **low**

**Where:** `docs/ui/shell-panels-dialogs.md` › Dialogs, versus `crates/ui-egui/src/theme_dialog.rs`.

**Doc:** `| Create New Theme Fonts | Design › Fonts ▾ | font_picker.rs | ⛔ heading + body + sample + name |` (140).

**Code:** `theme_dialog.rs` has `show_theme_fonts_window`: heading and body font pickers, a live sample, and Save, dispatched as one `course.set_theme`. `ribbon.md:252` and `feature-parity.md:90` both call it ✅.

**Why it matters:** the shell doc is stale in status, in file (`theme_dialog.rs`, not `font_picker.rs`) and in what it says is missing.

---

## C. Stale reasons and notes

### F8 · Start Section says the model has no start field; it has `start_slide` · **medium**

**Where:** `docs/ui/ribbon.md` › Home (Course Map) and `docs/ui/feature-parity.md` › Structure, versus `crates/engine/src/commands/course.rs` and `crates/logic/src/lib.rs`.

**Doc:** `| | Start Section | T | course.update {start_scene} (new field) | ⛔ | the course model has no start-section field yet; the course starts at the first slide. |` (ribbon.md:119). feature-parity says `| Start section (start flag) | — | ⛔ needs model field + runtime rule | M41 |` (55).

**Code:** `crates/engine/src/commands/course.rs:58` handles `"start_slide"` in `course.update` (set or clear). `crates/logic/src/lib.rs` starts the player from `draw::expanded_start(...)`, and `crates/logic/src/draw.rs:96` reads `course.start_slide`.

**Why it matters:** a start flag, a command to set it, and the runtime rule already exist at slide level. What may be missing is a scene-level "section" command and the map UI. The written reason says none of it exists, which misleads the roadmap. **Unsure** only about whether "section" means a scene; if it does, the model has no `start_scene`, but it does have a start.

### F9 · Stale notes in panels.md, implementation.md and contextual-tabs.md · **low**

**Where:** `docs/ui/panels.md`, `docs/ui/implementation.md`, `docs/ui/contextual-tabs.md`.

- `panels.md:3`: `**Status:** step 1 built, steps 2 (Text) and 4 (bottom tabs) partly built.` Later in the same file, step 3 is 🟡 (Size and Position and Shape Style ✅) and step 6 is 🟡 (Grid and Guides ✅).
- `panels.md:43-44`: `| Home › Font | disabled: "the Font dialog" |` and `| Home › Paragraph | disabled: "the Paragraph dialog" |`. Step 2 of the same file says both are switched on, and `spec.rs` uses `PanelAt(Text, Font)` / `PanelAt(Text, Paragraph)`.
- `panels.md:48`: contextual launchers are `not wired`, but `spec.rs` uses `PanelAt` for Shape Styles, Button Styles, Picture Styles, Size and Position, Video/Audio Options and Question settings.
- `implementation.md:170-171`: `View › Ribbon, off by default`. `ribbon.md` says the ribbon is on by default, and `apps/coursecraft/src/prefs.rs` has `#[serde(default = "default_true")] pub ribbon: bool`.
- contextual-tabs' header quotes the tooltip as `"Not available yet: ribbon wiring (use the Format inspector…)"`. The code's reasons are `WIRING_FORMAT` (no ellipsis), `WIRING_MEDIA` (`…media rows`) and `WIRING_QUESTION` (`…Question panel`).

**Why it matters:** these notes are the instructions a contributor follows. They say work is off or unwired that is on.

### F10 · Timeline and shortcut claims that the code doesn't support · **low**

**Where:** `docs/ui/shell-panels-dialogs.md` › Timeline, Keyboard; `docs/ui/feature-parity.md` › Animation.

- `shell:74`: `| Expand ▸ for paragraph build steps | ⛔ (needs Sequence By Paragraph) |`. Sequence by paragraph is ✅ in feature-parity, and `timeline.rs` expands group rows with `timeline_rows(...)`.
- `shell:75`: C adds a cue `✅ (slide.add_cue) verify the C key`, while feature-parity says `C key adds a cue point while playing | ⛔ verify | M42`. The code consumes `Key::C` in `Editor::handle_canvas_keys` and runs `slide.add_cue` when the timeline has focus.
- `shell:76`: `| Footer: Play, Stop, zoom, duration | ✅ |`. The timeline header draws Play/Pause and a Duration field; there is no Stop button and no zoom control there (zoom is pinch/wheel plus the scrollbar).
- `shell:160`: `Ctrl+F12 preview course (verify)`. `lib.rs:4053` says `Ctrl+F12 … previews from here`, and Shift+F12 previews the whole course.

**Why it matters:** three of these are claimed as built controls, one is a wrong shortcut. The C-key row is inconsistent between two docs.

---

## D. Counts and "built" claims with no code

### F11 · Stale feature-parity rows · **low**

**Where:** `docs/ui/feature-parity.md`.

- Line 205: `| Full entrance gallery (16 effects) | … 26 effects from the registry … | ✅ |`. The title says 16, the note says 26, and `crates/course/src/effects.rs` has 26 `EffectDef` entries.
- Line 37: `| Recent projects | File › Open Recent (names) | 🟡 thumbnails missing |`. `ribbon.md` says recent courses show first-slide thumbnails, and `apps/coursecraft/src/recent_previews.rs` reads them and calls `set_recent_preview`.
- Line 62: `| Slide masters and layouts (insert, rename, delete) | master.* | ✅ |`. contextual-tabs says `Insert Layout … ⛔ masters have no layouts yet`.

**Why it matters:** the first is a count error inside one row. The other two mark features built whose named part is missing or already done.

### F12 · Course Map "zoom, fit" is marked ✅ but there is no zoom code · **medium**

**Where:** `docs/ui/feature-parity.md` › Structure and `docs/ui/shell-panels-dialogs.md` › Course Map, versus `crates/ui-egui/src/course_map.rs`.

**Doc:** `| Course Map: cards, zoom, fit | course_map.rs | ✅ |` (feature-parity:56). The shell doc says Ctrl+wheel zoom is 🟡.

**Code:** `course_map.rs` draws the map in a plain `ScrollArea::both()`. There is no zoom state, no fit function and no Ctrl+wheel handling anywhere in the file (no occurrence of "zoom"). The editor's `ZoomLevel` belongs to the canvas, not the map.

**Why it matters:** a ✅ on a feature whose two named parts are absent. **Unsure** only whether the author counts egui's own scrolling as "fit"; nothing in the file zooms.

### F13 · "Scenes panel with scene combo" is marked ✅/🟡 but there is no combo · **medium**

**Where:** `docs/ui/feature-parity.md` › Editor shell and `docs/ui/shell-panels-dialogs.md` › Scenes panel, versus `crates/ui-egui/src/slides.rs`.

**Doc:** `| Scenes panel with scene combo | slides.rs | ✅ |` (feature-parity:286); `| Scene combo; mouse wheel switches scenes | 🟡 | slides.rs; add wheel |` (shell:41).

**Code:** `slides.rs` has no `ComboBox` and no scene-picker state. The only scene combo in the editor is the trigger target (`triggers.rs:3046 action_jump_scene_combo`).

**Why it matters:** neither the combo nor wheel switching exists, so ✅ is wrong and 🟡 overstates.

### F14 · View › Panels cannot reopen closed panels when the ribbon is on · **medium**

**Where:** `crates/ui-egui/src/lib.rs` › `Editor::show`, `crates/ui-egui/src/menu.rs` › `panels_menu`, `crates/ui-egui/src/ribbon/spec.rs` › `VIEW`, `docs/ui/panels.md`.

**Doc:** `View › Panels reopens any of them` (panels.md:37); `close and reopen (View › Panels)` (feature-parity:302); `View › Panels lists them in this order, one heading per family` (panels.md:54).

**Code:** `let menu_h = if self.ui.ribbon.visible { 0.0 } else { TOP_BAR_HEIGHT };` and `if menu_h > 0.0 { menu::show_menu_bar(...) }` (`lib.rs`). `panels_menu` is only called from that View menu, and it iterates `crate::dock::Panel::ALL` with checkboxes, no family headings. The ribbon's `view.panels` group (`spec.rs:1872`) has only Slides, Timeline, Format, Animate, Slide, Course, Text and Reset Panels.

**Why it matters:** with the default ribbon on, a closed States, Triggers, Variables, Question, Notes or Layers panel cannot be reopened by name. Only Reset Panels brings them back, losing the layout. The family-grouped list the doc describes is not drawn anywhere.

### F15 · Right panel and window layout no longer match the shell doc · **low**

**Where:** `docs/ui/shell-panels-dialogs.md` › Window layout and Right panel, versus `crates/ui-egui/src/dock.rs` › `default_layout`.

**Doc:** layout item 5 is `right panel (Triggers above, Slide Layers below)`. The table says `| Panel tabs: Slide, Comments, AI | 🟡 | Slide ✅ (inspector), Comments 🚫 …, AI ⛔ … |` (90).

**Code:** `default_layout` puts the four inspectors (`Panel::INSPECTORS`: Format, Animate, Slide, Course) on the right, with Triggers and the other bottom tabs at the bottom and Slide Layers beside the timeline. There is no AI tab in that panel.

**Why it matters:** the shell doc describes a different arrangement. If AI is still ⛔, the README rule says it should be drawn disabled, not absent. I read the AI absence as a miss, but that is my interpretation of the plan, not a code fact.

### F16 · Timeline row context menu claims items the shared menu doesn't have · **low**

**Where:** `docs/ui/shell-panels-dialogs.md` › Context menus, versus `crates/ui-egui/src/menu.rs` › `show_object_row_menu` (called by timeline rows).

**Doc:** `… Rename ✅ · … Create Cue Point at Playhead ✅ · … Show Until End / Show Always ✅ · … Accessibility… ✅` (120–123).

**Code:** `show_object_row_menu` draws Cut, Copy, Paste, Duplicate, Delete, Edit points, Edit states…, Order ▸, Align ▸ and Select all. Rename, Create Cue Point, Show Until End/Always and Accessibility are not there.

**Why it matters:** some exist elsewhere (Rename by double-click, C for a cue), so the doc conflates the row menu with other paths. A reader looking for them in the menu won't find them.

---

## E. Localization

`docs/ui/localization.md` rule 2: `Every user-facing string goes through a lookup`. The ribbon spec itself is fine: it stores English source and `ribbon/mod.rs` draws it with `tl!(item.label)`. These are the places that don't.

### F17 · Untranslated user-facing strings · **medium**

**Where / quotes:**

1. Core panels.
   - `crates/ui-egui/src/layers.rs:432` paints `"Slide Layers",`; `:477` paints `"Base layer",`; `:714`/`:716` `"Hide layer"` / `"Show layer"`; `:952` `"+ New layer"`.
   - `crates/ui-egui/src/slides.rs:790` `"Masters",`, `:806` `"No masters yet.",`, `:833` `"+ New master"`, `:2396` `"Question banks"`.
   - `crates/ui-egui/src/course_map.rs:113-118` draws `"Map"`, `"Jump"`, `"Lightbox"`, `"Link"`, `"Next"`, `"Conditional"`; `:520` `"Unreachable: nothing leads to this slide"`.

2. Question editor and dialogs.
   - `crates/ui-egui/src/question.rs:573` `ui.label("No slide selected");`; `:932` `caption("Learners type their own answer. It is not graded.")`; `:2483` `ui.label("Points");`; `:2511` `ui.label("Scoring");`; `:2536` `ui.label("Attempts (0 = unlimited)");`.
   - `crates/ui-egui/src/dialog.rs:392`, in `Form::row`: `let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);` - no lookup. So `course_settings.rs:660 form.row(ui, "Course title", …)` is English while `course_settings.rs` also passes `crate::tl!("Preset")` to the same form.
   - `crates/ui-egui/src/export_dialog.rs:112` `Dialog::new("Export video")`; `:134` `"Frame rate"`; `:150` `"The export follows the linear path. Questions are shown unanswered."`.
   - `crates/ui-egui/src/course_settings.rs:755` `ui.heading("Background audio");`; `nav_mode_label` returns `"Free"` / `"Restricted"` / `"Locked"` and `seekbar_label` returns `"Locked until timeline ends"`, drawn with no `tl!`.

3. App shell.
   - `apps/coursecraft/src/main.rs:851` `ui.heading(format!("Save changes to {name}?"));`; `:854` `egui::Label::new("Your changes will be lost if you don't save them.")`; `:866` `ui.button("Don't Save")`; `:835` `"Drop to import"`.
   - `apps/coursecraft/src/desktop_app.rs:710` `set_status("That version no longer exists.")`; `:839` `format!("File not found: {}", path.display())`; `:1133` `"Deleted template from My library."`.

**Why it matters:** these are visible labels, tooltips, headings and messages. They stay English in every language. The same files use `tl!` elsewhere (and `desktop_app.rs` uses `i18n::translate_with` for media messages), so the coverage is inconsistent even inside one function.

### F18 · Localization anti-patterns: concatenation and hand-made plurals · **medium**

**Where / quotes:**

- `crates/ui-egui/src/properties/shape_text.rs:525-529`, `not_yet_row`: `.on_disabled_hover_text(format!("{} {feature}", tl!("Not available yet:")));` - a sentence built from two pieces, with the order fixed by the code.
- `crates/ui-egui/src/ribbon/widgets.rs:201`: `egui::WidgetInfo::labeled(egui::Role::Button, enabled, format!("{label} options"))` - an accessibility name made by appending an English word to a translated label.
- Manual plurals instead of `trn`: `alt_text.rs:659` `let plural = if written == 1 { "image" } else { "images" };` then `format!("Updated {written} {plural}.")`; `media_library.rs:559` `plural(count, "file", "files")`; `version_history.rs:107-108` `Some(1) => ui.label("1 slide"), Some(n) => ui.label(format!("{n} slides"))`.

**Why it matters:** other languages change word order and have more than two plural forms. `craft_i18n::fmt` and `I18N.trn` exist for exactly these cases, and localization.md forbids concatenating a sentence.

---

## Verified clean

- **feature-parity Summary:** I recounted every table. The area rows and the Total match: **154 / 35 / 42 / 12**. One row is `🟡 reset ⛔` ("Apply layout; reset slide to layout"); it is counted once as 🟡. I found no arithmetic error.
- **Other numbers** quoted in the docs match the code: 41 built-ins (`crates/course/src/builtins.rs`), 26 effects, 15 transitions and 12 emphasis effects (`effects.rs`), 9 table presets (`table_style.rs`), 8 ribbon themes, 7 easings, 7 numbering schemes, 60 symbols (`insert_text.rs`).
- The tab-strip order in `ribbon.md` matches `spec.rs` and its test. The only count I could not verify is the icon total (2,171); `crates/icons` only asserts `> 2000`.

---

## Ranked top 10

1. **F1** Core ribbon buttons (Apply Layout, Hyperlink, Quick Styles, Question Banks, Background Styles) documented ✅ but drawn disabled - **high**.
2. **F2** Video/Audio Tools options documented ✅/🟡 but disabled - **high**.
3. **F14** View › Panels is unreachable with the ribbon on, so closed panels cannot be reopened by name - **medium**.
4. **F3** Question Tools Feedback/Results/Score/Attempts documented ✅/🟡 but disabled - **medium**.
5. **F17** Untranslated user-facing strings in panels, the question editor/dialogs and the app shell - **medium**.
6. **F4** Picture Tools statuses are wrong, including a ✅ row that says it is drawn disabled - **medium**.
7. **F6** Preview Inspect is ⛔ in one doc, ✅ in another, and built - **medium**.
8. **F12** Course Map "zoom, fit" is ✅ but has no zoom code - **medium**.
9. **F13** "Scenes panel with scene combo" is ✅/🟡 but there is no combo - **medium**.
10. **F8** Start Section's reason ("no model field", "starts at the first slide") is stale: `start_slide` exists, is settable and drives the player - **medium**.
