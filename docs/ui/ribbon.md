# Ribbon: main tabs

> Part of [the ribbon plan](README.md). Status marks are explained there.
>
> **Kinds:** `L` large button · `LS` large split button (▾ menu) · `S` small button · `SS` small
> split button · `C` combo box · `G` gallery · `N` number spinner · `K` checkbox · `T` toggle ·
> `↘` dialog launcher in the group caption.
>
> **Action:** an engine command id (`slide.add`), a UI action (`ui:preview.slide`, defined in
> `coursecraft-ui-egui`), or `—` when the control is disabled. Ids marked `(new)` do not exist yet.
> "Existing UI" names where the feature lives today, so the wiring reuses it instead of writing it
> again.

## Tab strip

| Order | Tab | Shown when |
|---|---|---|
| 0 | **File** | always; opens the File page (below), drawn in the accent colour |
| 1 | **Home** | always; Course Map variant or Slide variant |
| 2 | **Insert** | slide open |
| 3 | **Slides** | always (hidden in master mode) |
| 4 | **Design** | always (hidden in master mode) |
| 5 | **Transitions** | slide open |
| 6 | **Animations** | slide open (also in Master View: Entrance, Emphasis, Exit, and Animation Painter; Motion Paths stay disabled) |
| 7 | **View** | always |
| 8 | **AI** | always; CourseCraft's own tab |
| 9 | **Help** | always |
| 10+ | contextual | see [contextual-tabs.md](contextual-tabs.md) |
| end | **Search** button (`Ctrl+K`) | always; a pill beside Preview and Publish (`tab_strip_search_button`). It is the first to shrink, to icon-only and then hidden, so it never overlaps a tab; when all tabs and Search do not fit on one row, overflowing tabs move into a **More tabs** menu (`ribbon_tab_more`) in reading order, reachable by keyboard and screen reader |
| far end | **Preview** ▾ and **Publish** | always, on every tab and in every mode (`ribbon/strip.rs`, `spec::STRIP`); Publish is the primary button. In a narrow window they show their icons only, with the name as tooltip |

In the Course Map, Insert, Transitions and Animations stay in the strip but every control in them is
disabled with the tooltip `Open a slide first`. (This keeps the strip from jumping.)

Preview and Publish are in the strip and in no tab. **Player** is on Home (both variants) and
Design.

## File

**Built** (`file_page.rs`): the File tab opens it over the window; an accent column of entries
(Back, New, Open…, Open Folder…, Save, Save As…, Save As Project Folder…, Save Slide as Template,
Version History…, Start, Recent, Import, Export, Translations…, Fonts, Publish…, Course Info…, Check
Course, Preferences…, Close, Quit), and the chosen section's choices on the right. Every action
closes the page; Esc and Back return. **It is also the launch page** (2026-11-24): with the ribbon
on, CourseCraft opens on the File page at **Start** (new blank course, open, PowerPoint, the
examples, the templates and recent courses, `welcome::start_content`); until a course is open the
column holds only Start, New, Open…, Open Folder…, Recent, Import, Preferences… and Quit, and
Esc does nothing. With a course open every entry shows, in groups divided by thin lines.
Recent courses come first on Start, as cards with a thumbnail, when there are any.
Help › Welcome opens the page again. With the ribbon off the old welcome card is drawn. Recent courses
show their first slide as a thumbnail (the desktop app reads each `course.json` once in the
background, `apps/coursecraft/src/recent_previews.rs`; media isn't loaded, so pictures show as
placeholders). Still to do: news.

Not a ribbon tab: a full-window **File page**, the same page CourseCraft shows on launch
(today's welcome screen, `crates/ui-egui/src/welcome.rs`). It has an accent-coloured left column
with the start actions, Recent and Browse for more…, and a right area with CourseCraft news
(release notes from the app, no network call) and links. Esc or the Back entry returns to the
editor. It replaces today's File menu (`menu.rs` `show_menu_bar`) and keeps all of it:

| Start action (left column, top) | Action | Status | Existing UI |
|---|---|---|---|
| New Project | `ui:file.new` | ✅ | welcome screen, File › New |
| Record Screen | — | 🚫 | Not planned (patent watch list) |
| Import ▾ (PowerPoint…, SCORM Package…, Questions from CSV…, Import feedback…, Course from Document…) | `ui:file.import.*`, `comments.import_csv` | ✅ | File › Import; Import feedback… picks one or more review CSV files (or accepts them dropped on the window), warns first about comments from another course, then shows the merge summary (new, changed, replies, duplicates skipped, slide deleted, from another course, from an older version, rejected rows) |
| Team Slides | — | — | shared cloud library; not drawn |
| Recent (thumbnail + name) | `ui:file.openRecent` | ✅ | first-slide thumbnail and name, in Start and Recent (pictures as placeholders) |
| Browse for more… | `ui:file.open` | ✅ | File › Open… |

Project commands (below the start actions once a course is open):

| Item | Action | Status | Existing UI |
|---|---|---|---|
| New | `ui:file.new` | ✅ | File › New |
| Open… (`.ccraft`, `.json`, a Storyline `.story` imported as a new project (experimental), or a SCORM `.zip` imported as a new project) | `ui:file.open` | ✅ | File › Open… |
| Open Folder… | `ui:file.openFolder` | ✅ | File › Open Folder… (CourseCraft extra, keep) |
| Open Recent ▸ | `ui:file.openRecent` | ✅ | File › Open Recent |
| Save | `ui:file.save` | ✅ | File › Save |
| Save As… | `ui:file.saveAs` | ✅ | File › Save As… |
| Import ▸ PowerPoint…, SCORM Package…, Questions from CSV…, Import feedback…, Course from Document…, Outline, Import report… (while the course has one) | `ui:file.import.*`, `comments.import_csv` | ✅ | File › Import; Import feedback… merges review CSV files into the course comments as one undo step, warns before importing comments from another course (Import anyway or Cancel), and shows the merge summary with rejected rows and a Copy summary button |
| Translations… | `language.*`, `course.export_xliff`, `course.import_xliff`, `ui:translate.ai` | ✅ | File › Translations…, the same window as Slides › Translations: Languages, Texts (with Translate with AI…), Pictures and media, Import and export |
| Publish… | `ui:publish` | ✅ | toolbar Publish |
| Export ▸ Video (MP4)…, Word for review…, PDF for review… | `ui:export.*` | ✅ | File › Export |
| Course Info… | `course.info` | 🟡 | the Course Info window (`course_settings.rs`): General, Cover and sound, Output quality, Quiz |
| Version History… | `ui:versionHistory` | ✅ | `version_history.rs` |
| Preferences… | `ui:preferences` | ✅ | File › Preferences…, a dialog with side categories (shell-panels-dialogs.md › Dialogs); Appearance: theme, Ribbon, Docked panels; Editing: Text size unit (Points by default, or Pixels); Speed and graphics (desktop): renderer Automatic, DirectX 12, Vulkan, Metal or OpenGL, used from the next start; Transcription (desktop): offline model manager and the "Use CPU for speech models" checkbox |
| Close | `ui:file.close` | ✅ | `EditorRequest::Close` (also Ctrl+W, desktop only): asks to save, then shows the start page with no course; disabled with no course open and in the browser |
| Save Slide as Template | `template.save` | ✅ | Project › Save as Template |
| Fonts ▸ Add Font…, Manage Fonts… | `ui:fonts.*` | ✅ | File › Add font…, Manage fonts… |
| Check Course | `course.validate` | ✅ | File › Check Course |
| Quit | `ui:quit` | ✅ | File › Quit |

## Home (Course Map variant)

Shown when the Course Map view tab is active.

> **In the code (M38 steps 1–2):** every main tab (Home in both variants, Insert, Slides, Design,
> Transitions, Animations, View, Help) is drawn from
> `crates/ui-egui/src/ribbon/spec.rs`; the ribbon is on by default (Preferences › Appearance) and
> replaces the flat toolbar, with Save, Undo and Redo in a quick access toolbar left of the tab
> strip. The Status column is the feature's status. Controls whose feature isn't built are not
> drawn. All group captions sit on one line. **Shape Fill, Shape Outline, Button Fill and Button
> Border** open a palette below the button (`ribbon/style_menus.rs`, the Properties colour picker);
> a pick applies to the whole selection as one undo step, and **More options…** opens Properties ›
> Object › Style, as the ↘ does. Groups that
> don't fit the window shrink to one button, rightmost first, which opens the group in a popup.
>
> **Font and Paragraph** go through `crates/ui-egui/src/text_format.rs`, the one place that
> resolves what a text control acts on (the characters selected in the text being edited, its
> caret, or every selected text box and shape whole), the state the toggles and combos show
> (`None` where mixed), and the engine commands a change runs, as one undo step with any typed
> text committed first. Ctrl+B, Ctrl+I and Ctrl+U take the same path. A click on the ribbon
> leaves the in-place editor open. Button labels are formatted through the ribbon's Font and
> Paragraph groups (whole label; lists, spacing, shadow, highlight and text styles stay disabled
> on buttons), while text inside a state stays with Properties › Object › Text.

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Clipboard | Paste | LS | `slide.paste` | ✅ | pastes slides in the map |
| | Cut | S | `ui:edit.cut` | ✅ | |
| | Copy | S | `ui:edit.copy` | ✅ | |
| Scenes | New Scene | L | `scene.add` | ✅ | `toolbar::add_new_scene` |
| | Start Section | T | `scene.update` `{start_slide}` | ✅ | the selected slide becomes its scene's start slide (one undo step); pressed while it already is the scene's start slide (the scene's first slide when no start is stored). The same choice is **Set as start slide** in the slide right-click menus in the navigator and the Course Map, and a small flag marks the start slide (and the course start slide) in both. Disabled in Master View and with no scene slide selected. |
| | Question Banks | LS | `bank.create`, `bank.add_question`, `draw.insert` | ✅ | ▾ New Question Bank, then the course's banks, each with Add question and Draw from this bank (`ribbon/style_menus.rs`); a new bank opens in the slides panel |
| Slide | New Slide | LS | `slide.add`, `slide.add_from_layout`, `slide.add_with_layout`, `template.add_slide` | ✅ | ▾ menu (`slides::show_new_slide_popup`) is one gallery of layout pictures (schematics: a bar for the title, lines for text, boxes for content, a picture sign, in the theme colours over the master's background and pictures, `layout_schematic.rs`), then Slide designs, Question, Import, My templates and **Browse all slides & questions…** (`new_slide_menu.rs`) |
| | Apply Layout | SS | `slide.set_design`, `slide.set_master`, `master.add_standard_layouts` | ✅ | ▾ lists each master and its layouts (a master with layouts shows its title as a heading, then Master and the layouts; a master without layouts also offers **Add standard layouts** to populate the 9 standard layouts in one undo step); picking a layout moves each selected slide's content into its places (`slide.set_design`, keeping what does not fit where it was, with a status line saying how many objects stayed), and picking a top-level master sets it with `slide.set_master`, one undo step; new courses start with 9 standard layouts; disabled in Master View, in state editing and when the course has no masters |
| | Reset | S | `slide.reset_to_master` | ✅ | also **Reset slide** in the navigator slide menu; disabled with "This slide has no master" when the slide has none. Restores removed placeholders. Clears the slide's background override and hidden-master-graphics flag and restores the frame and formatting of base objects sharing a master object's id (their content stays); filled master placeholders match by id too, including a content placeholder filled with a picture. The Design tab has no layout group, so nothing to wire there |
| | Duplicate | S | `slide.duplicate` | ✅ | |
| | Record Screen | LS | — | 🚫 | Not planned (patent watch list: Assima) |
| Player | Player | L | `ui:player.properties` | ✅ | opens the Player window (`player_window.rs`): categories (Features, Menu, Resources, Glossary, Buttons, Colours, Captions, Text labels) on the left, their rows in the middle, and on the right the learner's own player drawn by the shared renderer around the current slide (`player_preview.rs`), with Slide, Menu, Transcript, Resources, Glossary, Captions and Start screen views. Edits run on a draft; **Apply** applies them as one undo step, **Cancel** drops them. **Save Player…** and **Import Player…** work on the draft (`course.set_player`, `course.set_theme`, `course.set_strings`, `slide.update {hide_from_menu}`, `menu.*`, `player.button_*`, `resource.*`, `glossary.*`, `course.export_player`, `course.import_player`) |

**In the tab strip**, at the right end:

| Control | Kind | Action | Status | Notes |
|---|---|---|---|---|
| Preview | SS | `ui:preview.*` | ✅ | ▾ menu (`menu.rs` `show_preview_menu_items`, shared by the top-level Preview menu and this popup): Preview this slide, Preview this scene, Preview from here, Preview selected slides, Preview whole course; the preview window has a device size and orientation selector, Replay ▾ (Slide, Scene, Course), and Edit Slide. Off with a reason in Master View; on a question-bank slide only the ▾ works, for the whole course |
| Publish | S | `ui:publish` | ✅ | primary button; opens the two-pane Publish dialog (`publish.rs`): left output list (For review, Web, Video (MP4), Word (.docx), PDF, LMS) and right settings with the publish scope and links to Player, Quality and Passing score, LMS standard (one list, with a line of help for the chosen one), Tracking and reporting, External LRS, Logic Guard pre-flight, and Test course |

**New Slide ▾** (shared by every tab that has New Slide):

| Item | Action | Status |
|---|---|---|
| Library… | — | 🚫 Not planned: stock asset library |
| Layouts: one gallery of small pictures, the course's own layouts first (headed by the theme name when there are several masters), then the basic layouts the course has no like of | `slide.add_with_layout`, `slide.add_from_layout` | ✅ (`new_slide_menu.rs`; three across, scrolls) |
| Slide designs ▸ (submenu: the twenty built-in ones as pictures) | `slide.add_with_layout` `{layout: "builtin:<key>"}` | ✅ |
| My templates ▸ (the course's templates and My library) | `template.add_slide` | ✅ |
| Team Slides… | — | — not drawn |
| Import ▸ PowerPoint…, SCORM Package…, Questions from CSV…, Course from Document…, Slides from Outline… | `ui:file.import.*` | ✅ |
| Question ▸ the kinds under Graded, Survey and Custom, then Browse questions… | `slide.add` + `question.insert` in one undo step | ✅ |
| Browse all slides & questions… | — | ✅ opens the Insert Slide / Question dialog (`insert_slide_dialog.rs`) |
| Interaction… | `interaction.insert` | ✅ (CourseCraft extra) |
| Results… | `results.insert` | ✅ |
| Record Screen… | — | 🚫 |

## Home (Slide variant)

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Clipboard | Paste | LS | `object.paste` | ✅ | ▾ Use Destination Theme (default), Keep Source Formatting, Keep Text Only, Paste Special… (`clipboard.rs`) |
| | Cut | S | `ui:edit.cut` | ✅ | |
| | Copy | SS | `ui:edit.copy` | ✅ | ▾ Copy, Duplicate (`object.duplicate`) |
| | Format Painter | S | `ui:formatPainter` | ✅ | double-click keeps it on |
| | Select All | S | `ui:edit.selectAll` | ✅ | from Edit › Select All |
| Slide | New Slide | LS | as Course Map | ✅ | |
| | Apply Layout | SS | `slide.set_design`, `slide.set_master`, `master.add_standard_layouts` | ✅ | ▾ lists each master and its layouts (a master with layouts shows its title as a heading, then Master and the layouts; a master without layouts also offers **Add standard layouts** to populate the 9 standard layouts in one undo step); picking a layout moves each selected slide's content into its places (`slide.set_design`, keeping what does not fit where it was, with a status line saying how many objects stayed), and picking a top-level master sets it with `slide.set_master`, one undo step; new courses start with 9 standard layouts; disabled in Master View, in state editing and when the course has no masters |
| | Focus Order | S | `ui:focusOrder` | ✅ | Focus Order window (`focus_order.rs`): grouped by layer (base first, each layer a section; reorder inside a section only), drag, reset; OK sets `focus_order` 1..n in one undo step; closes when the slide or course changes under it. Lists only keyboard-focusable objects: the player reads text and pictures to a screen reader in drawing order, so a reading-order list for them is a feature gap |
| | Duplicate | S | `slide.duplicate` | ✅ | |
| Font ↘ (first row: family, size, Grow, Shrink, Clear Formatting; second: Bold, Italic, Underline, Strikethrough, Shadow, Character Spacing, Change Case; third: Font Colour, Highlight, Text Fill, Spelling) | Text Styles | LS | `text_style.apply`, `text_style.create` | ✅ | ▾ the built-in styles (Normal Text, Heading 1–4) then the course styles (hovering previews on selected text objects), New Style from Selection, Manage Styles… (built-ins can be reset, not renamed or deleted). In a table, the Font and Paragraph controls act on every selected cell |
| | Font family | C | `text.style_range` `{font, weight?, bold?}` | ✅ | ▾ shared picker with search, course, recent and installed fonts, and Add font…. Closed box displays `Family Weight` for non-Regular weights (plain `Family` for Regular), truncating with `…` and showing the full name on hover. Families with weights beyond Regular and Bold expand to show those faces. Search matches face names even when the family is collapsed. A weight pick applies the family and weight together in one undo step. Picking an installed font copies its faces into the course and makes room by removing unused installed families (GitHub #35, #51, #59) |
| | Font size | C | `text.style_range` `{size}` | ✅ | type any size from 1 to 400 px in the box (decimals allowed; Enter, Tab or a click elsewhere applies it to every selected text in one undo step, Escape leaves it), or ▾ 8–96 in the Preferences › Editing text size unit (points by default, or px; the course stores px, 1 pt = 4/3 px) |
| | Grow Font / Shrink Font | S | `text.style_range` `{size}` | ✅ | next size in the list (points or px, as the unit) |
| | Clear Formatting | S | `text.clear_formatting` | ✅ | keeps links; nothing at a bare caret |
| | Bold / Italic / Underline | T | `text.style_range` | ✅ | |
| | Shadow (text) | T | `text.style_range` `{shadow}` | ✅ | on, mixed or off for the selection |
| | Strikethrough | T | `text.style_range` | ✅ | |
| | Character Spacing | SS | `text.style_range` `{letter_spacing}` | ✅ | ▾ Very Tight … Very Loose; exact value in Properties › Object › Text › More… (shown in the text size unit) |
| | Change Case | SS | `text.change_case` | ✅ | ▾ Sentence case, lowercase, UPPERCASE, Capitalise Each Word, tOGGLE cASE |
| | Highlight | SS | `text.style_range` `{highlight}` | ✅ | a bar under the icon shows the last colour picked (yellow at first); the main part applies it, ▾ lists the 12 named theme slots, the free palette, 8 standard colours, and No Colour |
| | Text Fill | SS | `text.set_fill` `{fill}` | ✅ | fills the whole text box behind its text (a shape holding text: its solid fill); a bar under the icon shows the last colour picked (the theme accent at first); the main part applies it, ▾ lists the theme colours, the palette, white and black, and No Fill. Not on buttons, table cells or inside a state. The icon is the Drop glyph until the bundled icon font gains a paint bucket |
| | Font Colour | SS | `text.style_range` `{color}` | ✅ | a bar under the icon shows the last colour picked (the theme accent at first); the main part applies it, ▾ opens the Properties colour picker (`properties::color_picker_body`): the 12 theme colours in one row, the palette, recent colours, a hex field with the eyedropper, and opacity; the spectrum and the red, green and blue values fold under More colours (one change per drag). Properties › Object also accepts a hex code on Enter or when the field loses focus. |
| | Spelling | S | `ui:spellCheck` | ✅ | `spell_check.rs` |
| | ↘ Font | — | `UiAction::PanelAt(Properties, ObjectText)` | ✅ | opens Properties › Object › Text with More… open: Font, Paragraph and Text Box ([panels.md](panels.md)) |
| Paragraph ↘ (lists and indents together, the four alignments in one row) | Bullets | SS | `text.set_paragraphs` `{list, bullet, bullet_icon, bullet_scale, bullet_color}` | ✅ | split: the main part toggles; Properties › Object › Text › More… › Paragraph has a Bullet… button for the same window; ▾ None, 12 ready styles drawn by the renderer, Recently used, and Bullets and Numbering… (window: styles, Symbol…, Icon…, size, colour, indents, live preview) |
| | Numbering | SS | `text.set_paragraphs` `{list, number_scheme, start_at}` | ✅ | split: the main part toggles; ▾ the 16 schemes with samples, Start at and Bullets and Numbering… |
| | Decrease / Increase Indent | S | `text.set_paragraphs` `{level}` | ✅ | levels 0–4 |
| | Line Spacing | SS | `text.set_paragraphs` `{line_spacing}`, `{line_height}` | ✅ | ▾ 1.0–3.0, then Exactly and At least with a height in px |
| | Align Left / Centre / Right / Justify | T | `text.set_paragraph` `{align}` | ✅ | |
| | Text Direction | SS | `text.set_paragraph` `{direction}` | ✅ | ▾ Horizontal, Rotate all text 90°, Rotate all text 270°, Stacked |
| | Reading Direction | SS | `text.set_paragraphs` `{direction}` | ✅ | ▾ Auto, Left to right, Right to left; the selected paragraphs (or the paragraphs the inline-edit selection touches) take the direction in one undo step, and bullets and indents mirror for right-to-left text. The Text inspector's Paragraph section has the same three choices |
| | Align Text | SS | `text.set_paragraph` `{valign}` | ✅ | ▾ top / middle / bottom |
| | Wrap Text | S | `text.set_paragraph` `{wrap}` | ✅ | CourseCraft extra; turning Wrap on converts point text to fixed-width area text |
| | Find / Replace | SS | `course.find`, `course.replace` | ✅ | `find.rs` |
| | ↘ Paragraph | — | `UiAction::PanelAt(Properties, ObjectText)` | ✅ | opens Properties › Object › Text with More… open (its Paragraph sub-heading) |
| Drawing ↘ | Arrange | LS | `object.reorder`, `object.align`, `object.distribute`, `object.group`, `object.regroup`, `group.set_interactive` | ✅ | ▾ Order, Group, Ungroup, Regroup, Make button from group / Remove button behaviour, Align, Rotate (as Edit › Order/Align) |
| | Quick Styles | LS | `object.update`, `object.set_fill_style`, `object.patch_state` | ✅ | ▾ tiles in the theme's colours: filled, soft fill with an outline, outline only (`ribbon/style_menus.rs`); a pick sets fill, outline and text colour of every selected object as one undo step |
| | Shape Fill | SS | `object.set_fill_style`, `object.update`, `object.patch_state` | ✅ | ▾ the colour picker, No Fill, More options… (Properties › Object › Style); one undo step for the selection; edits the open state in Edit-State Mode; off with a reason when nothing selected takes a fill |
| | Shape Outline | SS | `object.update` `{outline}`, `object.patch_state` | ✅ | ▾ the colour picker, No Outline, Weight, Dashes, More options… |
| | Shape Effect | SS | `object.set_shadow`, `object.set_glow`, `object.set_effects` | ✅ | opens Shape Effects ▾ (Shadow, Glow, Reflection, Soft Edges, 3-D Rotation, Bevel, Depth; Options… opens Properties › Object › Style, `UiAction::EffectOptions`); see contextual-tabs.md |
| | ↘ Format Shape | — | `UiAction::PanelAt(Properties, ObjectStyle)` | ✅ | opens Properties › Object › Style with More… open: shape, fill and outline, then gradient and picture fills, dashes and corners, and the effects ([panels.md](panels.md)) |
| Player | Player | L | as Course Map | ✅ | |

## Insert

The controls used most are in view; the rest of each group is in a menu named after what it
holds; rows marked *(in …)* say which. All of them are in Ctrl+K search. While a tool that places an object is armed,
the canvas says beside the pointer what a click and a drag do, as the status bar does.

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Text | Text Box | LS | `object.add` `{text}` | ✅ | `Ctrl+T` / `Cmd+T` inserts a text box at the canvas pointer (or slide centre) and starts typing |
| | Table | LS | `object.add` `{table}` | ✅ | opens a grid of rows and columns (up to 8 × 10, `ribbon/table_grid.rs`); a click inserts the table at that size |
| | Chart | LS | `chart.insert` | ✅ | main click inserts a Column chart centred on the slide; ▾ lists all 7 kinds (Column, Stacked column, Bar, Stacked bar, Line, Pie, Doughnut). It opens Properties › Object › Chart |
| | Special Text | S | menu | ✅ | ▾ Caption, Slide Number, Slide Number of Total, Reference, Symbol, Hyperlink |
| | Caption *(in Special Text)* | LS | `object.add` `{shape: callout}` | ✅ | opens the shape gallery filtered to Callouts (`shape_gallery.rs`) |
| | Slide Number *(in Special Text)* | LS | `ui:insertSlideNumber` | ✅ | ▾ Slide Number, Slide Number of Total; `%Course.SlideNumber%` at the caret or in a new text box |
| | Reference *(in Special Text)* | S | `ui:insertReference` | ✅ | Reference window: the course's variables, then the built-ins under their group headings (descriptions as tooltips), inserted as `%Name%`, with a Number format list for number variables (`%Name:0.00%`); in Master View the built-ins only |
| | Symbol *(in Special Text)* | S | `ui:insertSymbol` | ✅ | Symbol window (`insert_text.rs`; bullet mode adds the symbol-font tabs; 60 symbols across Common, Arrows, Shapes and ticks, Maths); the set is limited to the bundled fonts' glyphs |
| | Hyperlink *(in Special Text)* | S | `text.set_link` | ✅ | Hyperlink window (`ribbon/text_link.rs`): a web address or a slide, for the selected characters or the whole selected text; Remove Link; one undo step |
| Media | Picture | LS | `object.add` `{image}` | ✅ | `Ctrl+J` / `Cmd+J` opens the picture picker; ▾ Picture from File… ✅ (PNG, JPEG, WebP, GIF, SVG; EMF and WMF converted to SVG, `coursecraft_media::metafile`; placed on the slide at once, selected and centred, or where you drop the file on the window, GitHub #39), Media Library… ✅ (`media_library.rs`), Screenshot ✅ (`screenshot.rs`: one still picture of a screen, window or area from the system's own picker; the desktop portal on Linux, `screencapture` on macOS; disabled with its reason on Windows, which gives the picture only through the clipboard, and on the web) |
| | Shape | LS | `object.add` `{shape}` | ✅ | `shape_gallery.rs` |
| | Icons | S | `ui:insert.icon`, then `icon.insert` | ✅ | Icons window (`icon_ui.rs`): Material Design icons by Google (Apache-2.0), search by name, categories at the side, Filled / Outlined / Round / Sharp; a pick inserts a 96×96 vector icon at the slide centre in the theme text colour, selected, and opens Icon Tools › Format |
| | Audio | LS | `object.add` `{audio}` | 🟡 | ▾ Audio from File… ✅ (placed on the slide at once, centred, or where you drop the file), Media Library… ✅, Record Mic… ✅ (`record_narration.rs`), Text-to-Speech… ✅ (`audio_ai.rs`), AI Audio ▸ ⛔, Background Audio ▸ ⛔ (not in the menu; set it in Course Info, `course.set_background_audio`), Options… ✅ (opens Course Info at Cover and sound) |
| | Video | LS | `object.add` `{video}` | ✅ | ▾ Video from File… ✅ (placed on the slide at once, centred, or where you drop the file), From Website (embed) ✅ (`web_insert.rs`), Record Webcam… ✅ (desktop only; disabled on the web), Media Library… ✅ |
| | Web & Animation | S | menu | ✅ | ▾ Web Object, Animation |
| | Web Object *(in Web & Animation)* | L | `object.add` `{web}` | ✅ | `web_insert.rs` |
| | Animation (Lottie) *(in Web & Animation)* | L | `object.set_lottie` | ✅ | CourseCraft extra; place after Web Object |
| | 360° Image | LS | — | 🚫 | Not planned: 360° images |
| Library (not drawn) | Characters | L | — | 🚫 | Not planned: characters |
| | Photos | L | — | 🚫 | Not planned: stock asset library |
| | Illustrations | L | — | 🚫 | |
| | Videos | L | — | 🚫 | |
| Interactive Objects ↘ | Button | LS | `object.add` `{button}` | ✅ | ▾ button styles; ↘ opens Triggers |
| | Input | LS | `object.add` `{text_entry}` / `object.set_input` | ✅ | ▾ Text Entry, Checkbox, Radio Buttons |
| | Hotspot | LS | `object.add` `{hotspot}` | ✅ | split button (`PlacementTool::Hotspot`): Rectangle, Oval and Freeform (click vertices, Backspace removes last, double-click / Enter / click near start finishes with 3+ vertices); Properties › Object edits shape and accessible name (`object.set_hotspot`) |
| | Interaction | L | `interaction.insert` | ✅ | CourseCraft extra (`interaction_gallery.rs`) |
| | Components | L | `component.create`, `component.insert`, `component.rename`, `component.delete` | ✅ | CourseCraft extra: the Components window (`components_ui.rs`). Saves the selected objects under a name, and lists the course's components with how many copies each has: Insert copy (on the open slide or layer), Edit original, Rename, Delete… (asks whether the copies stay as ordinary objects or go too). Edit original is a mode of Master View without a tab of its own: the left panel lists the components and closes the view, and the canvas with Home and Insert edits the original. What a slide master cannot hold cannot be inserted there either. The menu bar's Insert menu has Components… too |
| | Trigger | S | `trigger.add` | ✅ | |
| | Sliders & Markers | S | menu | ✅ | ▾ Slider, Dial, Marker, Spotlight, Scrolling Panel, Variables |
| | Slider *(in Sliders & Markers)* | LS | `object.add` `{slider}` | ✅ | `input_insert.rs`. The handle fits within the slider frame. |
| | Dial *(in Sliders & Markers)* | LS | `object.add` `{dial}` | ✅ | |
| | Marker *(in Sliders & Markers)* | LS | `object.set_marker` | ✅ | |
| | Spotlight *(in Sliders & Markers)* | L | `object.add` `{spotlight}` | ✅ | With objects selected it inserts a spotlight linked to them at once (a wholly selected group by its group id); with none it opens the shape gallery without the draw tools and the pick draws a standalone spotlight (`toolbar::insert_spotlight`, `PlacementTool::Spotlight`). While editing (playhead at 0, paused) the canvas draws no veil; on the timeline (Play, or the playhead scrubbed past 0) the veil shows only inside the spotlight's timing, with its entrance and exit, holes following their targets (`spotlight_timed_sample`), and it never takes a click; a selected spotlight's holes show a dashed outline with a thin connector to each target, and a click on that outline outside the target picks the spotlight (in drawing order, so an object above it wins); otherwise the spotlight is selected from the timeline or the Selection pane |
| | Scrolling Panel *(in Sliders & Markers)* | S | `object.set_scroll_panel` | ✅ | |
| | Variables *(in Sliders & Markers)* | S | `UiAction::PanelAt(Variables)` | ✅ | opens Variables panel |
| Slide | Slide Layer | L | `layer.add` | ✅ | `toolbar::add_new_layer`. **Insert is built in `spec.rs`**; the menu bar's Insert menu is hidden while the ribbon is on |
| | Question & Mouse | S | menu | ✅ | ▾ Convert to Custom Question, Mouse |
| | Convert to Custom Question *(in Question & Mouse)* | L | `question.convert_slide` | ✅ | dialog (`convert_question.rs`): pick one, pick many, drag and drop, hotspot, text entry or custom; disabled with a reason in Master View, inside a state, and on a slide that has a question or is not a normal slide |
| | Mouse *(in Question & Mouse)* | SS | `slide.update` `{cursor}` | ✅ | Mouse dialog (`cursor_dialog.rs`): built-in choices (Default, Pointer, Hand, Crosshair, Text, Help, Wait, Not allowed, Hidden) plus a picture section (pick a PNG/SVG from the course media or Import picture…, then click the preview or type to place the hotspot, in picture pixels); also the Properties › Slide › General "Mouse cursor" row (current setting + Change… opens the same dialog). Disabled in Master View and inside a state. The editor canvas keeps the authoring cursor; Preview and the players show the slide's |
| | Camera Zoom | L | — | ⛔ | camera zoom on part of the slide; left out 2026-12-09, no milestone |
| AI | Insert Text, Edit Text, Insert Image, Insert Audio, Quiz, Question, Summary | | on the AI tab | | |

## Slides

| Group | Control | Kind | Action | Status |
|---|---|---|---|---|
| Slide ↘ | New Slide | LS | `slide.add` | ✅ (built in `spec.rs`, as is the rest of this tab; ↘ opens Properties › Slide › General with More… open) |
| | Import | LS | `ui:file.import.*` | ✅ ▾ PowerPoint…, SCORM Package…, Questions from CSV…, Course from Document…, Slides from Outline… |
| | Duplicate | S | `slide.duplicate` | ✅ |
| Scene | New Scene | L | `scene.add` | ✅ |
| Questions ↘ | Graded / Survey / Custom Question | LS | `question.insert` | ✅ (one Question ▾ with the kinds under Graded, Survey and Custom, then Browse questions… opening `insert_slide_dialog.rs`; a kind adds a slide with the question after the current one, in one undo step, or uses the current slide when nothing is on it; ↘ opens Question) |
| | Question Banks | LS | `bank.*` | ✅ as in Home (Course Map) |
| | Results Slide | L | `results.insert` | ✅ |
| | Certificate | L | `certificate.insert` | ✅ (CourseCraft extra) |
| Masters | Slide Master | L | `ui:view.master` | ✅ |
| | Feedback Layouts | L | `ui:view.feedback_layouts` | ✅ opens the Feedback Layouts view |
| Languages and Captions | Translations | L | `ui:translations` | ✅ globe icon; opens the Translations window (`languages/window.rs`): Languages, Texts (with Translate with AI…), Pictures and media, Import and export |
| | Captions | L | — | ⛔ not drawn until the Captions window exists |

## Design

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Setup ↘ | Slide Size | L | `course.set_slide_size` | ✅ | `slide_size_dialog.rs`; ↘ opens Course Info |
| Themes ↘ | theme gallery | G | `theme.apply` | ✅ | Eight built-in sets fill all 12 slots. Each applies to the whole course in one undo step (objects using the old colours follow) and says how many places changed. The gallery marks the current theme and previews the full set on hover. ↘ opens the Theme colours window. The opened list has the headings **Themes** and **Theme packs** (small tiles in each pack's colours and heading font: the six built-in packs, then, on the desktop, the installed ones; pointing at one previews its colours and fonts), then **Open theme pack…**, **Save theme as pack…** and **Manage theme packs…** (`theme_packs.rs`; command search has the actions and each built-in and installed pack). |
| Slide designs | Slide designs | L | `slide.set_design` | ✅ | opens one panel under the ribbon with all twenty built-in designs in a flat grid under plain headings (Titles, Sections, Content, Columns, Pictures, Quotes and numbers, Steps, Closing), each a thumbnail drawn by the shared renderer in the current theme, then **Designs in this course** (the course's own layouts that are not one of them). The design in use is marked. A design with no place for the selected slides' content stays in the grid, disabled, and says why (with several slides, how many do not fit). Hovering shows the open slide in that design (desktop only); a click applies it to every selected slide in one undo step. Arrows, Home and End move, Enter picks, Escape closes and returns focus to the button. Disabled in Master View, Feedback Layouts, state editing and with no slide. Command search lists the panel and each design (`design_gallery.rs`) |
| Theme options ↘ | Colours | S | `theme.set_color_slot`, `theme.set_palette` | ✅ | Opens the Theme colours window (↘ too), which has the named slots and the free palette in categories and offers optional recolouring with a use count. Colour pickers show named theme swatches before the free palette. |
| | Fonts | SS | `UiAction::ThemeFonts` → `theme.apply` `{font, heading_font, font_weight, heading_font_weight}` | ✅ | the main button opens the Create New Theme Fonts window for heading and body families and weights; ▾ lists font pairs with a live hover preview and Create New Theme Fonts… |
| Background ↘ | Background Styles | SS | `slide.set_background` | ✅ | ▾ the theme's backgrounds, soft tones of its accents, Use theme background, Other colour and More options… (`ribbon/style_menus.rs`). A pick applies to every selected slide, as one undo step. A colour replaces an imported gradient or picture background (`background_fill`); ↘ opens Properties › Slide › Background with More… open |
| | Hide Background Graphics | K | `slide.update` `{hide_master_graphics}` | ✅ | checkbox, pressed while the slide hides its master's objects (the master's background still applies); disabled with "This slide has no master" when the slide has none (also in Properties › Slide › Background › More…) |
| Player | Player | L | `ui:player.properties` | ✅ | as Home |

## Transitions

| Group | Control | Kind | Action | Status |
|---|---|---|---|---|
| Transition to This Slide ↘ | transition gallery | G | `slide.set_transition` | ✅ (`ribbon/gallery.rs`: None plus the 15 transitions of the registry: Fade, Fade through black, Push, Cover, Uncover, Reveal, Wipe, Split, Zoom, Shape, Clock, Dissolve, Random bars, Blinds, Checkerboard; each tile draws its own sample (old slide grey, new slide accent) and plays on hover, and hovering a tile previews the full-size transition on the slide; a pick keeps the options the new transition also takes; the group's ↘, like Timing's, opens Properties › Animations › Transition with More… open) |
| | Effect Options | LS | `slide.set_transition` `{from, orientation, inout, shape, spokes}` | ✅ ▾ built from the registry like the animation menus: a compass of eight arrows for the moving and wiping transitions, rows with icons for orientation, in/out, shape and spokes; off for a transition without options |
| Timing ↘ | Duration | N | `slide.set_transition` `{duration_ms}` | ✅ seconds, one undo step; ↘ opens Properties › Animations › Transition with More… open |
| | Apply To All | S | `slide.set_transition_all` | ✅ every slide of every scene, one undo step (also Properties › Animations › Transition › More… › Apply to All) |

## Animations

Changing an entrance effect, duration or easing preserves custom paragraph starts while the entrance uses By Paragraph. Choosing a different sequence clears the custom starts.

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Advanced ↘ | Animation Painter | L | `ui:animationPainter` → `object.copy_animation` | ✅ | like the Format Painter: click arms it from the selected object or group, double-click keeps it on, a click on an object or group copies its entrance, exit and emphasis (emphasis keeps its offset from the start), Esc disarms |
| Timing | One after another… | L | `ui:stagger` → `timing.stagger`, `object.set_animation` | ✅ | with two or more timeline items selected (a whole group counts as one), opens the One after another dialog (`timeline_stagger.rs`): time between them in seconds (0.5 by default), order (Order I selected them, Top to bottom, as you read, or Back to front), and Give those without one an entrance: Fade (off by default); the dialog lists the result in order with start times while the fields change; Apply is one undo step and leaves locked objects out; disabled with "Select two or more objects first" when fewer than two items are selected. The same entry is in the timeline's row menu |
| Entrance Animations ↘ | effect gallery | G | `object.set_animation` `{entrance}` | ✅ | `ribbon/gallery.rs`: None plus every effect in the registry (26: Appear, Fade, Grow, Fly, Float, Split, Wipe, Shape, Wheel, Random bars, Zoom, Dissolve, Blinds, Peek, Float & peek, Expand, Rise up, Spin, Spin & grow, Grow & turn, Checkerboard, Strips, Flip, Swivel, Bounce, Pop), on every selected object or on a selected whole group; each tile's icon is the effect drawn by its own sample function on a small card (entrance green, exit red; it plays in a loop on hover; `ribbon/effect_art.rs`); hovering a tile also plays it on the selected objects or group on the canvas, and a pick plays once (`anim_preview.rs`, Auto-preview); ↘ opens Properties › Animations › Entrance animation with More… open (Advanced ↘ too; Exit, Emphasis and Motion Paths ↘ open their own sections); Add Motion Path runs `object.add_motion_path`. The open gallery keeps off the selected objects, so the preview is seen: it moves beside them, or gets shorter with a scroll bar when there is no room (`beside_object`; Exit and Emphasis too). A tile can be disabled for the selection, with its reason on hover (`Tile::disabled`): with a spotlight selected the gallery offers None and the spotlight's own effects (Appear, Fade, Grow, Shrink from `SPOTLIGHT_EFFECTS`, drawn as veil and hole) and draws every other effect disabled ("A spotlight plays only Appear, Fade, Grow and Shrink"); a spotlight selected with other objects disables its own effects too ("Select one spotlight on its own"). The Animations tab's cards do the same for a spotlight, without options, emphasis or motion paths |
| | Duration | N | `object.set_animation` `{duration_ms}` | ✅ | seconds; off without a number for Appear and Disappear, which happen at once (by paragraph or letter the duration spreads the parts, so it stays on); the same in Properties › Animations |
| | Effect Options | SS | `object.set_animation` `{from, shape, inout, spokes, orientation, distance, turn, sequence}` | ✅ | ▾ built from the registry, one section per option the current effect takes: Direction as a 3×3 compass of arrows (only the sides and corners the effect takes), Shape, In or out, Spokes, Orientation, Distance (50–300 px; 20–200 px for Float in) and Turn (90°–720°) as rows with icons; for an object with text, a Sequence section (As one object, By paragraph, By letter); off when there is nothing to choose |
| Exit Animations ↘ | (same three) | | `object.set_animation` `{exit}` | ✅ | |
| Emphasis Animations ↘ | Add Emphasis Animation | G | `object.add_emphasis` | ✅ | `ribbon/gallery.rs`: the 12 emphasis effects as amber tiles drawn by their own sample functions; a pick adds one to every selected object or to the selected whole group at the playhead (or at its start when the playhead is outside its time on screen) and plays it once; hovering plays it in a loop on the canvas; disabled with "A spotlight has no emphasis effects" when the selection holds a spotlight |
| | emphasis list | G | `object.set_emphasis` | ✅ | in the Animations tab's Emphasis card (one row each), not in the ribbon |
| | Duration / Effect Options / Delete | | `object.set_emphasis`, `object.remove_emphasis` | ✅ | in the Emphasis card: Start, Duration, Repeat, ▶ and Remove per emphasis |
| Motion Paths ↘ | Add Motion Path | LS | `object.add_motion_path` | ✅ | ▾ (`ribbon/motion_presets.rs`) lists Line, Arc, Turn, Circle, Square, Triangle, Star, Figure eight, Wave and Spiral (`preset`), and **Draw Path**: a drag on the slide draws the path, smoothed into a few curves (`canvas/motion_draw.rs`; ending near the start closes it, Esc puts the tool away; disabled with "Select one object" for several objects or a group); the button adds a line; the new path starts on the timeline at the playhead (at the object's start when the playhead is outside its time on screen or at the end of the timeline) and shows as a violet strip on its bar |
| | Duration, Name | N, C | `object.update_motion_path` | ⛔ | edited in Properties › Animations › Motion paths; no ribbon control yet |
| | Path Options | LS | `object.update_motion_path` | ✅ | ▾ with **Starts** (Object timeline, Slide timeline, Only from a trigger), **Path position** (Relative to the object, Fixed on the slide) and three checked rows (Orient to Path, Reverse, Play Back to Start; `ribbon/path_options.rs`); with several paths on the object the rows act on the first one, as listed in Properties › Animations › Motion paths; off with "Select an object with a motion path" |
| Size and Position ↘ | Size and Position | L | `UiAction::PanelAt(Properties, ObjectSize)` | ✅ | the button and ↘ open Properties › Object › Size and Position with More… open (`object.set_frame`, `object.set_rotation`, `object.flip`, `object.lock`) |

For an entrance with **By paragraph** selected, expand the object's row in the [Timeline](panels.md) to edit or align paragraph starts to cues. Enter offsets in seconds or choose **Reset to even spacing** in Properties › Animations › Entrance animation › More… (Paragraph start times).

## View

| Group | Control | Kind | Action | Status |
|---|---|---|---|---|
| Views | Course Map | L | `ui:view.map` | ✅ (built in `spec.rs`, as is the rest of this tab) |
| | Slide | L | `ui:view.slide` | ✅ |
| | Slide Master | L | `ui:view.master` | ✅ |
| | Feedback Layouts | L | `ui:view.feedback_layouts` | ✅ opens the Feedback Layouts view |
| Zoom | Zoom | L | `ui:zoom.dialog` | 🟡 (Zoom In, Zoom Out, 100% for now) |
| | Fit in Window | L | `ui:zoom.fit` | ✅ |
| Show | Rulers | K | `view.set` `{rulers}` | ✅ |
| | Grid | K | `view.set` `{grid}` | ✅ |
| | Guides | K | `view.set` `{guides}` | ✅ |
| | Snap to Grid / Snap to Guides | K | `view.set` | ✅ |
| | Flow arrows | K | `UiAction::FlowArrows`, `EditorRequest::SetFlowArrows` | ✅ (Scenes panel arrows between slides; saved in the preferences, on by default) |
| | Show objects off the slide | K | `UiAction::ShowOffSlideObjects`, `EditorRequest::SetShowOffSlideObjects` | ✅ (draws objects in the work area around the slide; saved per computer, on by default; learners, Preview, thumbnails and exports stay clipped to the slide) |
| | Show comments | K | `UiAction::ShowComments` | ✅ (`comments_panel.rs`: numbered pins on the canvas for the shown slide and layer, coloured by status (open, fixed, won't fix), overlapping pins stacked so none hides, hover shows the comment text and a click selects the comment and opens the Comments panel; matching marks on the timeline ruler at each comment's time, coloured by status and clickable the same way. On by default while the course has open comments; toggling is editor state only. Pins and marks are never selected or moved like objects and never reach Preview or a published package) |
| | ↘ Show | — | `UiAction::PanelAt(GridGuides, Grid)` | ✅ (opens the Grid and Guides panel, a Tools panel: grid spacing, snapping, the guide list, rulers; [panels.md](panels.md)) |
| Panels | Timeline, States, Notes, Triggers, Layers, Scenes | K | `ui:panel.toggle` | 🟡 (Slides, Timeline, States, Triggers, Variables, Question, Notes, Slide Layers, Properties, Grid and Guides, AI, Comments and Phone view, each its own panel; View › Panels lists them all, the ribbon has buttons for some, and its More panels ▾ lists every panel by family with a check on the open ones; with several question slides selected the Question panel shows their shared settings and the slide menu has **Question settings…**) |
| | Comments | K | `UiAction::Panel(Panel::Comments)` | ✅ (`comments_panel.rs`: the dockable Comments panel, grouped by slide in course order with deleted slides last; status, reviewer and round filters and search; click or Enter jumps to the slide, layer and timeline time and highlights the pin; set status, reply (your name from Preferences), delete, and Export comments (CSV)) |
| | Phone view | K | `UiAction::Panel(Panel::Phone)` | ✅ (`phone_view.rs`: the dockable Phone view panel, closed by default; the current slide as a phone shows it, drawn with the learner's phone column (`PhoneStage`, `PHONE_VIEWPORT`) at the slide's first state with the open layer and no sound or timeline, rebuilt only when the slide, layer, revision, theme, width or scroll changes and at most about ten times a second while an edit is dragging; clicking selects objects and their layer or the question prompt/answers, with the selected object outlined; wheel scrolls the column; Hide on phones, Move up / Move down (`object.phone_move`, one undo step each) and Show under the picture; shows the whole slide and why when Phone layout is off or the slide falls back, with Turn on Phone layout when that is what is missing; says it has nothing to show in Master View) |
| | All triggers | S | `UiAction::AllTriggers` | ✅ (`all_triggers.rs`: every trigger of the course in one window) |
| | More panels ▾ | S | `UiAction::MorePanels` (menu `UiMenu::Panels`) | ✅ (every panel, grouped Workspace, Properties, Tools; ticking one opens or closes it; docked panels are disabled while Docked Panels is off) |
| | Reset Panels | S | `ui:panel.reset` | ✅ |
| Theme | Light / Dark | T | `ui:theme` | ✅ (Light, Dark, Match System) |

## AI

CourseCraft's own tab: every AI control in one place, so Home keeps only editing.

| Group | Control | Kind | Action | Status | Notes |
|---|---|---|---|---|---|
| Write | Insert Text | L | `ui:ai.insertText` | ✅ | draft text on the slide (`ai_write.rs`) |
| | Edit Text | L | `ui:ai.editText` | ✅ | rewrite selected text (`ai_write.rs`) |
| | Summary | L | `ui:ai.summary` | ✅ | generate a bulleted summary slide for this scene or the whole course (`ai_write.rs`) |
| | Suggest Alt Text | L | `ui:alt.suggest` | ✅ | describe the course's pictures for screen readers (`alt_text.rs`) |
| Media | Insert Image | L | — | ⛔ | not drawn: AI media generation isn't built |
| | Insert Audio | LS | `ui:narration.fromText` | 🟡 | ▾ Narration from Text… ✅ (`audio_ai.rs`; sources AI provider, ElevenLabs, This computer (`system_voice.rs`, desktop only), Kokoro (offline) (`kokoro_voice.rs`, desktop only)), Make Narration Again… ✅ (`ui:narration.again`, `narration_again.rs`: the narration whose slide notes changed), Sound Effect ⛔ (`Not available yet: AI media generation`), Music ⛔ (`Not available yet: AI media generation`) |
| Captions and Timing | Transcribe | L | `ui:ai.transcribe` | ✅ | writes down what the selected clip says (or the slide's only clip) with word times, offline, desktop only (`transcription.rs`) |
| | Captions from Transcript…, Sync to Narration… | S×2 | `ui:ai.captionsFromTranscript`, `ui:ai.syncNarration` | ✅ | need a transcribed clip on the slide or layer (`captions_editor.rs`, `sync_narration.rs`) |
| | Speech Models… | S | `ui:preferences.transcription` | ✅ | opens Preferences › Transcription, desktop only; AI Settings › Audio links there too |
| Assess | Quiz | L | `ui:ai.quiz` | ✅ | draft a quiz from selected scenes through the user's AI source (`ai_assess.rs`); from a document instead with File › Import › Course from Document…, **A quiz** |
| | Question | L | `ui:ai.question` | ✅ | draft one question from the current slide (`ai_assess.rs`) |
| Agents | AI Panel, Connect an AI Agent…, AI Settings…, Allow Automation | S×4 | `ui:ai.*` | ✅ | AI Panel opens `Panel::Ai` (`ai_panel.rs`); the tooltip of Allow Automation shows its port while it runs |

## Help

| Group | Control | Action | Status |
|---|---|---|---|
| Help | Help / Guide | `ui:help.guide` | ✅ (opens the docs on GitHub) |
| | Keyboard Shortcuts | `ui:help.shortcuts` | ✅ |
| | Tutorials | `ui:help.tutorials` | ✅ (opens the Tutorials picker; each lesson runs in a new practice course, asking about unsaved changes first; also listed on the Start page) |
| | Welcome Screen | `ui:welcome` | ✅ |
| Community | CourseCraft on GitHub, Report a Problem…, Suggest a Feature… | `ui:help.*` | ✅ |
| Updates | Check for Updates | `ui:updates` | ✅ |
| About | Copy System Info | `ui:help.system_info` | ✅ (desktop: copies version, OS, GPU and backend to the clipboard; drawn disabled on the web) |
| | About CourseCraft | `ui:about` | ✅ (`about.rs`: version, licence, credits link, Copy System Info) |

### Where the menu bar went

With the ribbon on, the menu bar is not drawn. File is the File page; the rest:

| Menu item | Ribbon home |
|---|---|
| Edit › Undo, Redo | quick access toolbar, Ctrl+Z / Ctrl+Y |
| Edit › History… | quick access toolbar › Undo History |
| Edit › Cut, Copy, Paste, Duplicate | Home › Clipboard |
| Edit › Select All | Home › Clipboard › Select All, Ctrl+A |
| Edit › Check Spelling…, Find and Replace… | Home › Font › Spelling, Home › Paragraph › Find / Replace |
| Edit › Delete (object, slide, scene, layer, question) | Delete key and the right-click menus |
| Insert | Insert and Slides tabs |
| Arrange | Home › Drawing › Arrange |
| Project › Course settings, Player Settings, Quiz Settings | Home › Player; File › Course Info… |
| Project › Variables | the Variables tab of the timeline panel |
| Project › Theme… | Design › Themes |
| Project › AI Settings…, Suggest Alt Text… | AI tab |
| Translate with AI… | Slides › Translations, Texts |
| Project › Save as Template | File › Save Slide as Template |
| View | View tab; Ribbon and Docked Panels in Preferences › Appearance |
| Help | Help tab; agent and automation controls on the AI tab |

CourseCraft's old **Project** menu items (Course settings, Variables, Glossary, Resources, Audit,
Accessibility check, Suggest Alt Text…) are grouped by task: Course settings and Player go under
Home › Player; Glossary and Resources sit in the Player window, Variables in the
Triggers panel; Audit and Accessibility go under Review controls in View until a Review tab is
decided.
