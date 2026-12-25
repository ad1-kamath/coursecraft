# Authoring feature status

> Part of [the ribbon plan](README.md). **Written:** 2026-11-23. One row per authoring **feature**
> in CourseCraft, whatever tab or dialog it sits in. The control-by-control view is in
> [ribbon.md](ribbon.md) and [contextual-tabs.md](contextual-tabs.md); this file is the summary
> that drives the roadmap.
>
> Status marks as in README (✅ built, 🟡 partly, ⛔ not yet, 🚫 not planned, — left out).
> **Milestone** is where the work is planned in `docs/roadmap.md`. A row changes in the same commit
> as the code that changes it.

## Summary

| Area | ✅ | 🟡 | ⛔ | 🚫 / — |
|---|---|---|---|---|
| Project and file | 12 | 2 | 0 | 2 |
| Structure: scenes, slides, masters | 21 | 0 | 0 | 0 |
| Text | 25 | 2 | 0 | 0 |
| Shapes, pictures and buttons | 35 | 0 | 0 | 0 |
| Media | 20 | 0 | 1 | 1 |
| Interactivity | 22 | 0 | 0 | 0 |
| Animation, transitions, timeline | 32 | 1 | 1 | 0 |
| Questions and quizzes | 17 | 0 | 0 | 0 |
| Player, preview, publish | 31 | 0 | 0 | 1 |
| Editor shell and panels | 31 | 1 | 0 | 0 |
| AI | 8 | 1 | 1 | 0 |
| Assets and services | 1 | 0 | 0 | 7 |
| **Total** | **255** | **7** | **3** | **11** |

Counted from the tables below; recount when a row changes.

## Project and file

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| New, Open, Save, Save As | File menu | ✅ | — |
| Recent projects | File › Open Recent, first-slide thumbnails on the File page (`recent_previews.rs`) | ✅ | — |
| Start screen / File page with start actions and Recent | File page from the File tab and on launch (`file_page.rs`, its Start section is the welcome screen), Recent with first-slide thumbnails; news to come | 🟡 news | M38 |
| Import PowerPoint | File › Import; fonts the deck uses that are not installed get open-licence stand-ins (desktop and CLI) | ✅ | — |
| Import a SCORM package | File › Import › SCORM Package…, File › Open or drag and drop of a SCORM `.zip` (new unsaved project with an import report); `coursecraft-cli import-scorm`. Restores a CourseCraft package exactly, rebuilds the slides of a package published from Storyline, converts other SCORM 1.2 / 2004 packages (`docs/formats/scorm/importer.md`) | ✅ | M80, M84 |
| Open a Storyline project (`.story`) | File › Open (and drag and drop) imports it as a new unsaved project; `coursecraft-cli import-story`. Experimental since 0.8.0: the import report starts with a partial-support note (`coursecraft_story::EXPERIMENTAL_NOTE`) | 🟡 experimental; gaps in `docs/formats/story/importer.md` and `knowledge-roadmap.md` | M56–M65 |
| Open-licence stand-ins for missing fonts on import | `.story` and PowerPoint import on desktop and in the CLI add OFL faces (`coursecraft-open-fonts`: Carlito for Calibri, Liberation for Arial / Times / Courier, Montserrat for Century Gothic, …) under the file's font names, with their `OFL.txt`, published beside the faces; the import report lists what stood in and what has none. The browser build adds none and says so | ✅ | M82 |
| Import questions (CSV / spreadsheet) | File › Import | ✅ | — |
| Import review feedback (CSV) | File › Import › Import feedback…, or drop review CSV files on the window (`feedback_import.rs`, `comments.import_csv`): merges many files by comment id as one undo step, warns first about comments from another course, then reports new, changed, replies, duplicates skipped, slide deleted, from another course, from an older version and rejected rows with reasons | ✅ | M105 |
| Translation export / import (XLIFF) | File › Translation | ✅ | — |
| Version history, autosave and recovery | `version_history.rs` | ✅ | — |
| Close project (without quitting) | File › Close and Ctrl+W (desktop): the unsaved-changes prompt, then the start page with no course open (`Editor::close_project`, `EditorRequest::Close`) | ✅ | M88 |
| Slide size and default size | Slide Size dialog | ✅ | — |
| Project info (title, author, description) | Course settings | ✅ | — |
| Team Slides (shared cloud library) | — | — | — |
| Record Screen project | — | 🚫 patent watch list | — |

## Structure: scenes, slides, masters

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Scenes; new scene; rename | `scene.*` | ✅ | — |
| Start section (start flag) | `scene.start_slide` through `scene.update {start_slide}` (set or clear): the player lands on a scene's start slide when entering it from outside (jump to scene, Next across the boundary; Previous always goes to the adjacent slide, and a slide-menu row opens the slide it names) and at course start when no course `start_slide` is set (`course.update {start_slide}` still wins and is honoured); Course Map › Start Section toggle (pressed on the start slide), **Set as start slide** in the navigator and Course Map slide menus, and a start flag on the start slide (and the course start slide) in both | ✅ | M41 |
| Course Map: cards, zoom, fit | `course_map.rs`, `course_map_view.rs`: cards in a scrolling area; − / + buttons, Ctrl/⌘ + wheel and pinch (25% to 200%), Fit and Zoom 100%, kept as editor state (not in `course.json`) | ✅ | — |
| Course Map: collapse scene cards, branch lines between scenes | ▾ arrow on each scene card (first slide and slide count when collapsed), Collapse All / Expand All in the map's right-click menu, arrows and drag skip hidden slides; lines between scene cards for jumps and the player's Next across scenes (deduped, hover a scene to light its lines, "Scene lines" switch) | ✅ | — |
| New slide from layout, Basic Layouts gallery | `slide.add_from_layout` | ✅ | — |
| My Templates | `template.*` | ✅ | — |
| Duplicate, delete, move slides | `slide.*` | ✅ | — |
| Apply layout; reset slide to layout | `slide.set_design` (moves content into the layout's places; `slide.design_fit` checks first); `slide.set_master`; `slide.reset_to_master` (Reset in the Course Map ribbon and Reset slide in the navigator menu: restores removed placeholders, clears the slide background override and restores frame and formatting for base objects sharing a master object's id or filling one of its places — filled placeholders included — keeping their content; disabled with no master). Apply Layout ▾ (Home and Course Map ribbons, **Apply layout** in the navigator right-click menu) lists every master and its layouts (and offers **Add standard layouts** via `master.add_standard_layouts` for any master without layouts; new courses start with 9 standard layouts) and applies to all selected slides; **New Slide ▾** lists them too and `slide.add_with_layout` makes a slide on the chosen one with its title placeholder filled; Reset follows the layout, then the parent | ✅ | M41, M64, M88, M110 |
| Built-in slide designs: gallery, hover preview, new slide with a design | Design › Slide designs, New Slide ▾, Insert Slide › Designs, command search and Properties › Slide › Master (`design_gallery.rs`, `slide.set_design`, `design.list`): twenty designs drawn from the course theme, unfitting ones disabled with the reason, one undo step for all selected slides; `coursecraft-cli designs`, `set-design` | ✅ | M110 |
| Slide masters and layouts (insert, rename, delete) | `master.*`; layouts are masters whose `master` names a top-level parent (`master.add_layout`, `master.duplicate_layout`, `master.update {hide_master_graphics}`; model, play, drawing and publishing done in M88 T1); the masters panel shows each layout indented under its master (thumbnail drawn over the parent's); Slide Master ribbon **Insert Layout**, **Duplicate Layout**, Rename, Delete, Preserve and Hide Background Graphics (the layout's own flag) act on the selected master or layout; canvas placeholder hints and clicks read the layout and then its parent; PowerPoint import makes one master per used slide master and one layout per used slide layout (M88 T3) | ✅ | M41, M88 |
| Master triggers, states and interactive objects (Triggers and States panels in Master View; every slide using the master plays them; preview "Why?" links map back to the master or slide that owns the trigger) | `trigger.*`, `object.add_state` and friends with the master id as `slide`; `triggers.rs`, `states.rs`, `preview_why.rs` | ✅ | — |
| Master: Preserve, Title checkbox, Insert Placeholder | `master.update` `{preserve}` (Slide Master ribbon toggle, lock mark in the masters panel, **Delete unused masters** asking first with the count); `master.set_title_placeholder` (Title checkbox); `master.add_placeholder` (Insert Placeholder ▾ Text, Picture, Media, Content); Delete removes a selected placeholder on one slide. Restore placeholders brings it back. Removal is optional because learners never see unfilled placeholders. `slide.fill_placeholder` (clicking inside a dashed hint on a slide fills it with a same-id object at the placeholder's frame — a text or title placeholder fills empty with its formatting and starts typing, and goes back to its prompt, leaving no undo step, if you click away without typing (GitHub #34); content offers text or picture; placeholders never draw or play on a slide) | ✅ | M41 |
| Hide background graphics | `slide.update` `{hide_master_graphics}`: Design › Background checkbox and the Slide tab's Hide background graphics checkbox (both disabled with a reason when the slide has no master); the master's objects and the master triggers that use them leave the slide, its background still applies (`docs/spec/triggers.md` › Slide masters); PowerPoint `showMasterSp="0"` imports as hiding | ✅ | M41 |
| Feedback layouts | `feedback_layouts.init` and `.reset` start with centred dialog cards. `feedback_layouts.apply` updates existing layers from the Feedback Layouts view (Slides, View and Question Tools buttons) and tab | ✅ | M41 |
| Slide layers (new, duplicate, delete, copy/paste, dim, properties) | `layer.*`, `layer.hide_base_object`; copy and paste layers across slides with fresh IDs and Trigger Problems flagging any missing object references; multi-select layers (Shift+click, Ctrl/Cmd+click) and batch-edit shared Layer settings with mixed/indeterminate states in one undo step; hide chosen base-slide objects per layer (`Layer.hidden_base_objects`); modal dialog layers (`presentation: "dialog"`, optionally `dialog_label` / `dialog_description` naming text objects on the layer): a theme-aware scrim dims the slide and lower layers, pointer input outside the top dialog is blocked, player chrome and its shortcuts are disabled, the base timeline pauses and resumes, keyboard focus is trapped with Esc to close and focus return, and stacked dialogs keep only the top one modal. Layer settings has "Show as" (Standard layer / Dialog), "Dialog title" and "Dialog description" pickers listing the layer's text objects (dialog implies Pause the base timeline and Block clicks on the base layer, shown checked and disabled); editing a dialog layer dims everything not on it on the canvas | ✅ | M95, M97 |
| Slide properties: advance, revisit, prev/next/submit | `slide.update`, `slide.set_player_overrides` (Submit button: Course default / Show / Hide on question slides; Course settings › Player › Submit button on question slides); includes **Use the title on the slide** (`title_from_slide`) to sync `Slide.title` from the filled layout title or question prompt | ✅ | — |
| Hide slide from navigation (menu) | `slide.update` `{hide_from_menu}`: Properties › Slide checkbox; the player menu skips the slide; imported from `.story` | ✅ | — |
| Swipe gestures (prev/next) | Properties › Slide › Player on this slide (Swipe Previous / Swipe Next, Course default / On / Off) through `slide.set_player_overrides`; Course settings › Player has "Swipe to navigate" (`course.set_player {swipe_to_navigate}`) | ✅ | — |
| Focus order | Home › Slide › Focus Order window (`focus_order.rs`): the slide's Tab order from `coursecraft_render::focus_order_candidates`, Move Up/Down or drag inside a layer section (base first), Reset to default order; OK writes 1..n as one undo step. Text and pictures are not listed: the player reads them in drawing order, not `focus_order` (gap, not counted) | ✅ | — |
| Themes: colours, fonts, gallery | Design › Themes applies eight complete colour sets to the whole course in one undo step (`theme.apply`: objects, text and states using the old theme follow, and hard-to-read text is corrected). Properties › Course › Theme (and the Theme dialog, kept for `--window theme` snapshots) edits 12 grouped slots with swatches, hex fields, eyedroppers, automatic values for optional slots, and recolour counts (`theme.set_color_slot`). Contrast checks cover the secondary text and background pair and link colours. Design › Fonts ▾ offers font pairs and Create New Theme Fonts… | ✅ | M100 |
| Theme packs (a look in one `.cctheme` file) | Design › Themes, opened list: **Theme packs** and Open theme pack…, Save theme as pack…, Manage theme packs… (`theme_packs.rs`). The pack dialog shows designs, colour variants and what will happen before Apply (`theme.apply_pack`, one undo step); File › Open, drop, launch and recent show the same dialog. The desktop keeps a library folder; the browser opens and downloads files. Six built-in packs (`builtin_designs/packs/`), each with all twenty designs, three colour variants and bundled fonts, are listed first as tiles; the browser build shows their text in Inter; `coursecraft-cli packs`, `apply-pack`, `save-pack`, MCP `theme_pack_save` | ✅ | M110 |

## Text

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Text boxes, point text, placeholders, autofit | `object.add`, `object.set_autofit`, `text.set_paragraph` `{wrap}` (click places point text; Wrap Text in Home › Paragraph and Properties › Object › Text › More… › Text Box converts to area text); a newly placed text box starts empty, and one clicked away (or escaped) while blank or only whitespace is discarded with no undo step, like a click-filled placeholder | ✅ | — |
| Font family and size, grow/shrink | `text.style_range`; Home › Font through `text_format.rs`; sizes shown in points (default) or px per Preferences › Interface › Text size unit | ✅ | — |
| Bold, italic, underline, strikethrough | `text.style_range` | ✅ | — |
| Font weight (Thin 100 … Black 900) | `TextStyle.weight`, `TextRun.weight`, `text.style_range {font, weight}`. The font index resolves unusual stored weights from standard face names. The font picker in the ribbon and Properties › Object › Text exposes weight rows through expansion and search. A weight pick sets both fields in one undo step. Weight ▾ lists the family's weights separately. Bold clears a chosen weight. Course fonts and auto-embedding keep each face's weight. | ✅ | M100 |
| Superscript, subscript | `text.style_range` | ✅ | — |
| Character spacing | `letter_spacing` | ✅ | — |
| Font colour with theme colours and eyedropper | Colour pickers list all 12 theme slots before Palette with named swatches on hover and for screen readers. Text and text box outlines also have hex entry in Properties › Object. | ✅ | — |
| Text styles | `text_style.*` | ✅ | — |
| Bullets, numbering, indent, line spacing, alignment | `text.set_paragraph(s)` (`number_scheme`, `start_at`, `line_height`); Home › Paragraph through `text_format.rs`; Bullets ▾ gallery with ready styles, symbol-font and icon bullets, size and colour; Bullets and Numbering window with indents; bullets shown while editing; Numbering ▾ with 16 schemes and Start at; Line Spacing ▾ with multiples, Exactly and At least | ✅ | — |
| Find and replace | `course.find`, `course.replace` | ✅ | — |
| Spelling | `spell_check.rs` (English dictionary; skips non-English course languages with a note) | ✅ | — |
| Hyperlinks | `text.set_link`. Theme Link supplies the default link colour. Theme Visited link colours links opened in the current learner session. | ✅ | M100 |
| Format painter | `format_painter.rs` | ✅ | — |
| Theme fonts (heading + body) | `theme.apply {font, heading_font, heading_font_weight, font_weight}`; layout titles use the heading settings; weight rows in Properties › Course › Theme, Create New Theme Fonts window and the Theme Fonts section of font lists; publishing embeds the configured weights | ✅ | M100 |
| Paste options (destination theme, keep source, text only) | Home › Paste ▾: Use Destination Theme (default), Keep Source Formatting, Keep Text Only, Paste Special… (`clipboard.rs`); the copy carries its source theme | ✅ | — |
| Vertical text alignment | `text.set_paragraph` `{valign}`: Home › Paragraph › Align Text, Properties › Object | ✅ | — |
| Clear formatting | `text.clear_formatting` (keeps links); Home › Font › Clear Formatting | ✅ | — |
| Text shadow | `TextRun.shadow`, `text.style_range {shadow}`; Home › Font › Text Shadow; Properties › Object › Text › More…; PPTX `outerShdw` | ✅ | — |
| Change case | `text.change_case` (sentence, lower, upper, title, toggle); Home › Font › Change Case ▾ | ✅ | — |
| Highlight colour | `TextRun.highlight`, `text.style_range {highlight}`; Home › Font › Highlight ▾; Properties › Object › Text › More…; PPTX `a:highlight` | ✅ | — |
| Text box fill (colour behind the whole box) | `text.fill`, `text.set_fill` (also a shape's solid fill); Home › Font › Text Fill ▾; Properties › Object › Style › Fill; the Storyline importer reads an empty `<clr />` fill as the theme accent | ✅ | — |
| Text direction (rotate, stacked) | Home › Paragraph › Text Direction ▾: Horizontal, Rotate 90°, Rotate 270° (`text.set_paragraph {direction}`) | 🟡 stacked text | Later |
| Paragraph reading direction | Home › Paragraph › Reading Direction ▾ and Properties › Object › Text: Auto, Left to right, Right to left (`text.set_paragraphs {direction}`); bullets, indents and alignment mirror in right-to-left paragraphs | ✅ | M104 |
| Font and Paragraph settings | Properties › Object › Text (`properties/shape_text.rs`, from Font ↘, Paragraph ↘, View › Text and editing text; the Text settings panel is retired): the common text controls, then behind More… the Character, Paragraph and Text Box rows: space before and after, shadow, highlight, All/Small caps, 6 underline styles + colour, per-paragraph tab stops (L/C/R/Decimal + default interval) and Tab key, and 1–3 columns with gap | ✅ | M39, M91 |
| Slide number field | Insert › Slide Number ▾ (number, or number of total): `%Course.SlideNumber%` at the text caret or in a new text box (`insert_text.rs`) | ✅ | — |
| Symbol picker | Insert › Symbol window with search and groups (60 symbols across Common, Arrows, Shapes and check marks, Maths); inserts at the text caret or in a new text box; in bullet mode (from Bullets and Numbering) it adds tabs for the Wingdings, Wingdings 2, Wingdings 3, Webdings and Symbol character sets and every Unicode symbol the bundled symbol font draws, with a character code field | 🟡 symbols limited to the bundled fonts' glyphs | Later |
| Insert variable reference | Insert › Reference window: built-in and course variables, or a typed name, inserted as `%Name%` | ✅ | — |

## Shapes, pictures and buttons

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Shape gallery, edit points | `shape_gallery.rs` | ✅ | — |
| Shape fill (solid, gradient, picture) | `object.set_fill_style` | ✅ | — |
| Outline, joins | `object.update` | ✅ | — |
| Quick styles / shape styles | `object.apply_style` | ✅ | — |
| Shadow, glow | `object.set_shadow`, `object.set_glow` | ✅ | — |
| Arrange, group, regroup, interactive button groups, align, distribute, match size | `object.*`, `object.regroup`, `group.set_interactive`, `group.update` (Home › Arrange, contextual Arrange and Align, Properties › Object, Timeline Button pill) | ✅ | — |
| Rotate, flip | `object.set_rotation`, `object.flip` | ✅ | — |
| X, Y, width, height | `object.update` | ✅ | — |
| Smart guides, grid, guides, rulers | `snap.rs`, `rulers.rs`; the Grid and Guides panel (`grid_panel.rs`) sets the grid spacing and lists the guides | ✅ | — |
| Lock and hide in editor (hidden objects also start hidden in the player; hidden media stay silent) | `object.lock`, `object.hide_in_editor` | ✅ | — |
| Pictures: insert, replace, crop | a picture, sound, video or animation you insert from a file or drop on the window goes straight onto the slide, selected, centred or where you dropped it, files of one drop cascading 20 px (`Editor::place_imported_media`, GitHub #39); `object.set_crop`, `crop.rs`; a live cropped `W × H` pixel readout pill updates while dragging crop handles and disappears on release; a picture over the decode limits (8192 px a side, 64 MiB decoded) is scaled down on import (`coursecraft_media::shrink_to_limits`), a tiny one is placed at least 48 px; replacing with a picture of another shape offers Crop to fit or Keep picture's shape (`replace_crop.rs`) | ✅ | M102 |
| EMF and WMF clip art, kept as vectors | `coursecraft_media::metafile` converts to SVG on insert, media library import and PowerPoint import | ✅ | — |
| Picture border | `object.update` | ✅ | — |
| States (built-in and custom, items inside states) | M29, M96; automatic built-in states (`hover`, `down`, `visited`, `selected`, `disabled`, `drop_correct`, `drop_incorrect`, `drag_over`) show an `Auto` badge and confirm before renaming away (renaming to a built-in name shows a non-blocking notice); hovering a state card outside Edit-State Mode previews that state on the canvas without changing selection or undo history; Edit-State Mode banner includes a session-remembered **Dim other objects** toggle (eyedropper always samples undimmed colours); **Add states from pictures…** imports multiple pictures onto an image object as states in one undo step | ✅ | — |
| Recolour | `image.set_style` `{adjust.recolor}` for photos (greyscale, sepia, faded, duotone); `course.recolor` for SVG and icons | ✅ photos and vectors | — |
| Reset picture | Picture Tools › Reset Picture clears the crop, the size, adjustments, reflection, soft edges, 3-D effects and designer frames | ✅ | — |
| Picture effects | Picture Tools › Picture Effects: shadow, glow, reflection and soft edge presets (`image.set_style`) | ✅ | — |
| Button styles, fill, border, effects | Button Tools › Format: Button Fill opens Properties › Object, **Button Border ▾** (colour, weight, dashes, No Border: `button.set_outline`, or `object.patch_state` while a state is edited) and the Object tab's Outline rows (colour, width, dash; per state like the fill, `docs/spec/course-model.md` › Button border), Button Effects ▾ has shadow, glow, reflection, soft edge and 3-D presets; button text formatting (font, size, colour, alignment, wrap, direction, insets) in ribbon and Properties › Object › Text; the border is drawn by the published and the desktop players alike | ✅ | M88 |
| On Click on a button | trigger editor with the click event and selected button pre-filled | ✅ | — |
| 3-D effects (rotation, perspective, depth, bevel) | Picture Effects ▾ and Shape Effects ▾: 3-D Rotation, Bevel and Depth presets; Properties › Object 3-D rows (tilt, turn, perspective, depth, bevel profile, width, height, Reset 3-D) (`image.set_style` and `object.set_effects` `{effect_3d}`); the fill or picture is projected on a subdivided grid, with extruded sides and a shaded bevel; Lite performance mode draws it flat; PowerPoint `a:scene3d` / `a:sp3d` import best effort. The outline, text, shadow and glow stay flat | ✅ | M88 |
| Reflection, soft edges | Pictures: Picture Tools › Picture Effects and Properties › Object (`image.set_style` `{reflection, soft_edge}`); shapes and buttons: Drawing Tools and Button Tools › Shape Effects ▾ and the Object tab's Effects rows (`object.set_effects`); the fill is feathered and mirrored, the outline and text are drawn as set | ✅ | M88 |
| Change shape (keep format) | Shape Format › Change Shape and object right-click menu › Change Shape ▸ (`shape.change_kind`, single or multi-selection) | ✅ | — |
| Size and Position dialog | Properties › Object › Size and Position (`properties/size.rs`): X, Y, width and height, rotation and timing, with the aspect lock, position from the top left or the centre, flips, Scale width and height (a percentage of the picture's original size, or of the size the object had when selected), the edited state's scale and the lock behind More… | ✅ | — |
| Brightness, contrast | Picture Tools › Brightness, Contrast and Properties › Object (`image.set_style`, `docs/spec/course-model.md` › Picture adjustments) | ✅ | — |
| Picture styles (frames, bevels) | Picture Tools › Picture Styles gallery: 18 designer vector frames (with frame colour, accent colour and thickness) and 12 Classic looks (`image.set_style`); Brightness, Contrast, Recolour, Picture Shape, Picture Border, Picture Effects and Zoom Picture also apply to one or more selected pictures in one undo step | ✅ | — |
| Crop to shape | Picture Tools › Picture Shape (`image.set_style` `{shape}`) | ✅ | — |
| Zoom picture (learner enlarges) | Picture Tools › Format › Zoom Picture toggle (`image.set_style` `{zoomable}`): click, Enter or Space opens the picture at 90 % of the slide over a dimmed backdrop; × button, backdrop click or Escape closes; focus trap, dialog announcement | ✅ | M83 |
| Button icons (gallery, align, colour, remove) | Button Tools › Button Icons: Icons (picker), Align Icon, Icon Colour, Remove Icon (`button.set_icon`); Properties › Object › Icon section (`docs/spec/course-model.md` › Button icons) | ✅ | M83 |
| Button sets (radio buttons) | States › Button set (`object.set_button_set`, which adds a Selected state when missing); choosing one member deselects the others, the chosen one stays chosen (`docs/spec/triggers.md` › Built-in states after a click) | ✅ | M83 |
| Selection groups | Button Tools › Selection Group ▾, the object right-click menu › Selection group, and States › Button set: Create (asks for a name), Add to (the groups already on the selection's layer), Remove from group; each is `object.set_button_set` on the selected objects, one undo step, automatically adding a theme-derived `Selected` state to any member that lacks one; the group is a button set, so choosing one member deselects the others (`docs/spec/triggers.md` › Button sets) | ✅ | M88, M96 |
| Caption / callout shapes | Insert › Media › Caption (Callouts category in `shape_gallery.rs`) | ✅ | — |
| Export picture | Picture Tools › Save as Picture, Media Library › Save to disk (`ExportMedia`) | ✅ | — |
| Save as Picture… (object, group, or slide) | Object right-click › Save as Picture ▸ (`1×`, `2×`, `4×`, transparent PNG cropped to drawn bounds including shadow and glow); empty canvas and Scenes panel / Course Map › Save Slide as Picture ▸ (`1×`, `2×`, `4×`, clipped to slide) | ✅ | M100 |
| Replace with Picture… (shape, icon, or text box) | Object right-click › Replace with Picture… (`object.replace_with_picture`): fits the picture into the object's frame in one undo step, keeping id, name, triggers, animation, timing and alt-text prompt, and notes any lost text or state formatting | ✅ | M100 |
| Set as Default Shape / Reset Default Shape | Object right-click › Set as Default Shape / Reset Default Shape (`course.set_default_shape`): applies fill, outline, effects, opacity, shadow, glow and text style to newly created shapes only (not buttons or text boxes) | ✅ | M100 |

## Media

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Audio from file | `object.add`; placing a sound or video longer than the slide layer it goes on automatically lengthens that layer (not the base slide) in the same undo step | ✅ | — |
| Record microphone | `record_narration.rs` | ✅ | — |
| Text-to-speech narration | `audio_ai.rs`, `system_voice.rs`, `kokoro_voice.rs` | ✅ | AI provider, ElevenLabs, this computer's own voices, or the free Kokoro voice downloaded once (both offline, desktop only). Kokoro narration automatically attaches its exact predicted word timings as `<src>.transcript.json` when added to a slide — no transcription step — so the Timeline word strip, word right-click actions, Sync to narration and Captions from transcript work immediately (M101 t10) |
| Background audio | `course.set_background_audio` | ✅ | — |
| Video from file, from website | `object.add`, `web_insert.rs`; files `.mp4`, `.webm`, `.mov` and `.m4v` (the last two stored as `.mp4`), up to 512 MiB | ✅ | — |
| Video play options, controls, volume | `object.set_media`, Video Tools › Volume & Video Controls split buttons, Properties › Object › Video, Properties › Object: per-video control bar (`None`, `On hover`, `Always`) with play/pause, seek bar (with elapsed/total time), mute, accessible focus/DOM mirror, and `CHROME_STRINGS` labels | ✅ | M92 |
| Video cue points and in-video questions | `video.*` | ✅ | — |
| Web object | `object.add`, `object.set_web_source`, `object.set_web_trusted` (HTML files, folders, embed code, local PDF); YouTube and Vimeo embeds send a referrer so they play over http(s), and a course opened from disk shows a thumbnail card with a Watch link (`docs/spec/triggers.md` › Video embeds) | ✅ | M87 |
| Media library (list, replace, save to disk, unused) | `media_library.rs` | ✅ | — |
| Lottie animation | `object.set_lottie` | ✅ (CourseCraft extra) | — |
| Audio / video editor | Audio Editor (`audio_editor.rs`) and desktop Video Editor (`video_editor.rs`, disabled on web) | ✅ | M40 |
| Closed captions (add, import WebVTT or SRT, export, delete) | `object.set_captions`, `captions_editor.rs` | ✅ | M40 |
| Offline transcription / word-timed narration | `transcription.rs`, `transcribe_runtime.rs`, `coursecraft-transcribe`: Preferences › Transcription model manager (size, licence, credit, model page, Download/Resume/Cancel/Remove, default model), **Transcribe…** in the timeline clip menu and the Transcript row in Media › Audio/Video inspectors, offline downloads and inference on desktop (Whisper Tiny through Large v3 Turbo, Parakeet TDT 0.6B v2, Cohere Transcribe 2 and Nano, wav2vec2 word-timing helper), transcript saved as `<src>.transcript.json` beside the clip. The Timeline shows a timed word strip under each transcribed clip (`timeline_transcript.rs`): words, sentences, or sentence starts by zoom, click a word to seek (selection unchanged), object/bullet/cue drags snap to word starts (Shift bypasses). Right-clicking a word (or `Shift+F10`) opens a word menu (`timeline_menu.rs::show_word_menu`) — **Start "<object>" here**, **End here**, **Start this bullet here**, **Add cue here** — each in one undo step with the selection and focused bullet preserved. Sync to narration and Captions from transcript (separate rows below) consume the same sidecar; Kokoro narration writes that sidecar itself from its predicted word timings on insert, needing no transcription. On macOS the transcription models run on Metal when it works (CPU fallback per model, remembered for the session; "Use CPU for speech models" in Preferences › Transcription forces the CPU); the Kokoro voice stays on the CPU until its Metal output is within the measured tolerance | ✅ | M101 |
| Sync to narration | `sync_narration.rs`: **Sync to narration…** in the timeline menus and **Sync…** in the Transcript row match selected text boxes and bullets to a transcribed clip's wording (kept parts only: words in removed parts are not used, no phrase matches across a join, and planned times are clip times; clip picker when several clips are transcribed), flag unmatched items for manual entry with editable proposed times, and **Apply** writes them in one `slide.sync_to_transcript` undo step | ✅ | M101 |
| Captions from transcript | `captions_editor.rs`: **Captions from transcript…** in the timeline clip menu, **Captions…** in the Transcript row, and **Fill from transcript** in the Captions Editor toolbar fill the Captions Editor from a clip's word timings; Save writes the WebVTT via one `object.set_captions` undo step | ✅ | M101 |
| AI audio (sound effects, music) | — (left out of M43, 2026-12-09) | ⛔ | later |
| Audio options dialog | Properties › Object › Audio (`fade_in_ms`, `fade_out_ms`, `loop`, volume, trim, autoplay, captions, compression) | ✅ | M40, M91 |
| Export audio / video / picture to disk | Export Video, Export Audio, Save as Picture, Media Library ▸ Save to disk (`ExportMedia`) | ✅ | — |
| Compression setting | Per-object `compression` on pictures (Properties › Object › Picture), audio, and video (`object.set_media`, Video/Audio Tools › Compression, Properties › Object), honoured in publish and package size estimate | ✅ | M40, M92 |
| Show video in a new window | `object.set_media` `{new_window}` (Video Tools › Show Video, Properties › Object); poster + play badge on the slide, modal overlay window in player and preview with focus trap and dialog announcement | ✅ | M40 |
| Record webcam | Record Webcam (`record_webcam.rs`, desktop only; disabled on web) | ✅ | M40 |
| 360° images | — | 🚫 | — |

## Interactivity

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Triggers: actions (including Restart course), events (`double_click` within 500 ms and 8 px with a keyboard-equivalent accessibility warning, `click_outside` on visible objects ignoring player chrome and working on dialog scrims without reaching underneath, `hover_start` with `restore_on_end` "Restore when the mouse leaves", and the learner picking a question choice), conditions | `trigger.*` | ✅ | — |
| Object / slide / layer / player trigger sections | `triggers.rs` | ✅ | — |
| Variables panel: Course and Built-in views, search, add, rename everywhere (triggers, conditions, inputs, `%Name%` text), change type, initial value, duplicate, delete (refused with the reason while used), use counts, copy `%Name%`; slide masters list course and built-in variables too | `variable.*`, `variables.rs` | ✅ | — |
| Built-in variables: course, scene, slide, menu, question, quiz, learner and player values (41, one registry `coursecraft_course::BUILTINS`), "variable changes" triggers on built-ins, time spent per course, scene and slide; imported from `.story` | `Builtin` | ✅ | — |
| Set variable to a random whole number between two values | `ValueSource::Random`; trigger editor › Set variable › Source › A random number (number variables); imported from `.story` (`useRandom`) | ✅ | M57 |
| Buttons, hotspots, markers | `object.add`, `object.set_marker`, `object.set_hotspot`; standalone `Hotspot` objects (rectangle, oval, freeform) with real-shape hit-testing, focus ring and accessible name; Marker Format edits Label width and Label position with Auto, mixed values, and canvas preview | ✅ | M91, M100 |
| Sliders, dials | `Slider`, `Dial`; configurable slider handle size (`Handle size` in the slider's Properties › Object rows, `handle_size` in slide px, 8–96 px, default 20 px, omitted when default, one undo step), drawn and hit-tested within the slider frame in the editor, preview and players while the track and stops keep their layout | ✅ | M97 |
| Text entry, checkbox, radio buttons | `object.set_input` | ✅ | — |
| Drag and drop | `object.set_drag`; an item with no target is a distractor (question panel › Target › No target) | ✅ | — |
| Scrolling panel | `object.set_scroll_panel` | ✅ | — |
| Spotlight (veil with holes around linked objects) | `spotlight.set_targets`, `spotlight.set_style`; Spotlight Tools › Format: Link Selected, Unlink, Linked Objects, veil colour, opacity and padding, hole outline or Change Shape, Reveal and Hide galleries drawn by `sample_spotlight_effect` with Duration, Easing and Preview. Insert › Spotlight links the selection or draws a standalone spotlight from the shape gallery; the canvas draws the veil only on the timeline, inside its timing (never hit) and outlines a selected spotlight's holes, a click on an outline outside the target picking it; a linked spotlight has no move or resize handles (its frame follows its targets) | ✅ | M75 |
| Tables | `table.*`; Table Tools › Design: Header Row, Banded Rows, Table Styles gallery (9 presets in the theme colours), Shading (theme and recent colours, colour bar on the button), Borders with painted set icons, the last set repeated, and pen weight, style (solid, dash, dot, dash-dot) and colour; Properties › Object › Table › More… › Style: Header row, Plain header (keeps the header row for screen readers without the default bold and accent wash), Total row, First column, Last column, Banded rows, Banded columns (with contrast check and PPTX import); › Layout: rows and columns, Split, Height and Width, Distribute Rows and Columns, vertical alignment (per cell, or the whole table with no cell selected), Cell Margins; › Borders: clickable cell border diagram, All / Outside / Inside / None, pen colour, width and dash (the same pen as Table Tools); per-cell fills, edges and margins; a range of cells selected on the canvas (Shift+click, drag, Shift+Arrow) that Table Tools and the Table section format, merge (Merge Cells), insert and delete on | ✅ | — |
| Interactions gallery (tabs, process, flip cards…) | `interaction.insert` | ✅ (CourseCraft extra) | — |
| Timer, meter, motion path | `object.set_timer`, `object.set_meter`, `object.add_motion_path` | ✅ | — |
| Glossary, resources | `glossary.*`, `resource.*` | ✅ | — |
| Copy and paste triggers / layers | `triggers.rs` (multi-select bulk Copy and Paste; pasting onto one or more selected canvas objects pastes one rebound copy per object in one undo step via Triggers panel or `Ctrl+V`, skipping unfit targets with a count), `layers.rs` (Copy/Paste layers across slides with fresh IDs and Trigger Problems warnings for missing references) | ✅ | M94, M95 |
| Trigger dialog (Action / When / Conditions form) | `triggers.rs` (`show_trigger_editor_window`): Action, Target, When, Object and Conditions sections, "Restore when the mouse leaves" checkbox for hover state changes, Double-click / Click outside events, Timeline target picker, live summary banner, stable ID and close button | ✅ | M90 |
| Built-in states for every input | M29; checked in M88, M93 & M96: a button's normal, hover, down, selected, visited and disabled each draw (fill, outline, text, opacity), switch and reset as `docs/spec/triggers.md` says (`m88_button_states_tests`, `m88_button_border_render_tests`); newly inserted buttons start with theme-derived Hover, Down, Visited and Disabled states (`coursecraft_course::default_button_states`); the Submit and Finish buttons the editor adds for questions and results start without states; drop targets also support the automatic `drag_over` built-in state (driven by pointer and keyboard drag in both preview and web player, with a one-click `+ Drag over` chip in States); the States tab leads with a single `Edit state` / `Done` toggle, supports editing `Normal` as well as custom states, switches to clicked or newly added states in place, preserves state text formatting and wraps text within the state's frame during inline editing, supports per-state size and position overrides (`StateDef.frame`) with canvas drag/resize, arrow keys, Size & Position, Properties › Object, contextual ribbon fields and `Reset size and position`, and offers + Hover, + Down, + Selected, + Visited, + Disabled, and + Drag over (on drop targets) | ✅ | M88, M93, M96 |
| Custom mouse cursor | `slide.update` `{cursor}`: Insert › Mouse dialog (`cursor_dialog.rs`) and the Properties › Slide › General Mouse cursor row; built-in kinds (including Hidden) or a PNG/SVG picture with a clickable hotspot, drawn at most 64×64 in the native player and Preview (hand over clickable objects unless Hidden), and as a CSS `url()` cursor with a built-in fallback in the published web player (`docs/spec/triggers.md` › Pointer cursor) | ✅ | M41 |
| Convert slide to custom question | `question.convert_slide`: Insert › Slide › Convert to Custom Question dialog (`convert_question.rs`); pick one or many (text and button objects become the answers), drag and drop, hotspot (picture), text entry (graded by the input's variable) or custom, with optional feedback layers; objects stay where they are, one undo step | ✅ | — |
| Scale in object states | States tab override bar › Scale (10 to 500 %, Reset) through `object.patch_state` `{scale}`; the object and its state extras grow or shrink about the centre, text follows, the scaled frame takes hits, and a shrinking hover keeps its hold (`docs/spec/triggers.md` › State scale) | ✅ | M87 |
| Smooth state changes | States tab › state edit bar › Transition (Instant, 0.1 s, 0.2 s, 0.3 s, 0.5 s) through `object.set_state_transition`; scale, rotation, opacity and flat fill ease with an ease-out curve, hover and press included, instant under reduced motion (`coursecraft_logic::state_tween`) | ✅ | M87 |

## Animation, transitions, timeline

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Entrance and exit animations | `object.set_animation` (on objects, whole groups, and slide masters) | ✅ | — |
| Individual paragraph entrance times | `object.set_paragraph_starts` sets and clears offsets. Canvas animation preview, learner playback and video export use those offsets. The Timeline shows start ticks and expandable paragraph bars with dragging, snapping, keyboard nudging and cue alignment. Properties › Animations › Entrance animation › More… (Paragraph start times) edits the offsets in seconds and offers Reset to even spacing. | ✅ | M100 |
| Animation duration and effect options (8 directions, shape, in/out, spokes, orientation, distance, turn) | `object.set_animation`; the Animations tab's Entrance and Exit cards (`anim_panel.rs`) show one row of icon buttons per option the effect takes (including on a selected group) | ✅ | — |
| Preview an animation on the canvas | `anim_preview.rs`: plays the selected objects' or group's entrance, exit, or emphasis in place through the player's sampler, once on ▶ Preview or a pick, in a loop while an effect tile is hovered (also while the paused playhead is past 0: the preview plays over the resting slide); Auto-preview turns the automatic ones off | ✅ | M46 |
| Motion paths (add, duration, name, options) | `object.*motion_path` | ✅ | — |
| Motion paths start on the timeline | `MotionPath.start_ms`: a new path (Add Motion Path or Properties › Animations) starts at the playhead when it is inside the object's time on screen, else at the object's start; each path card has **On timeline** and **Start** rows (`object.update_motion_path` `start_ms`, `null` for trigger only); the path shows as a violet strip on the object's timeline bar and the canvas moves the object along it when the playhead is scrubbed or the timeline plays (Space), also for paths a timeline trigger starts; a relative path that follows another on the timeline is drawn (dashed, with its handles) from where the one before leaves the object (`timeline_path_from`) | ✅ | — |
| Slide transitions and duration | `slide.set_transition`; a preview opened on a slide plays the transition into it, from the slide before it | ✅ | — |
| Timeline: bars, drag timing, rename, restack | `timeline.rs` (works on slides, layers, and slide masters); dragging one bar of a multi-selection moves every selected bar by the same amount in one undo step, stopping when any of them reaches the start or end of the timeline (a member of one selected group still moves on its own) | ✅ | — |
| Show until end / show always | `timeline.rs` | ✅ | — |
| Cue points, snapping | `slide.add_cue`, `slide.set_cue`, `slide.remove_cue`; slide and layer cue edits preserve Timeline playback and audio. Press C to add cues during playback, even when the Timeline is not focused (provided no text field or modal has focus). Ruler cues show sequential numbers (1, 2, 3, …). Dragging an object bar, a bullet start, or a cue onto a cue point or transcript word start draws a vertical snap guide across all timeline tracks; holding Shift bypasses snapping and hides the guide. Cue drags (and object and bullet start drags) also snap to transcript word starts when a transcribed clip is on the slide | ✅ | M100, M101, M102 |
| Slide duration | `slide.set_duration` | ✅ | — |
| Play / stop / zoom in timeline | `timeline_playback.rs`, `timeline.rs`: Play/Pause, a **Stop** button (ends Play and returns the playhead to where Play started; a no-op when the playhead is already there) and pinch or wheel zoom | ✅ | — |
| Timeline shows current layer; group rows expand | `timeline.rs` (group bars also show group animation strips; while editing a layer, a Base layer objects section offers per-object hide toggles) | ✅ | M95 |
| Playhead line across the layer rows | `timeline.rs`: a thin accent line runs from the ruler's playhead down over every row, above the bars | ✅ | — |
| Timeline: drag an entrance or exit's length on its bar | `timeline_bars.rs`: a selected bar shows a handle where its entrance ends (green) and its exit starts (red); dragging it runs `object.set_animation` with the new duration (100 ms steps, 10 ms with Shift, kept within the bar). Object bars only; group bars to come | ✅ | — |
| Timeline bars show the object's kind and text | `timeline_bars.rs`: kind icon and first line of the text (text, shape text, button label, media file name) at the start of each bar's visible part | ✅ | — |
| Cut audio/video on the timeline | `timeline_cuts.rs`: a clip's bar shows a thin line at each split point and at each join (hover a join for "Removed part, m:ss.d"); **Split at playhead** (timeline header and bar menu, disabled with its reason), click a part to select it, **Alt+drag** across the bar or **Mark start**/**Mark end** at the playhead for a range, **Remove** (header, bar menu, or Delete while a part is selected — never the object), click a join to select the removed part and **Restore** it, or drag either edge of the removed part (only a marker and its time show while dragging; applied on release as one undo step, Escape cancels). The waveform shows only kept parts at real time scale and cue markers sit at their clip time (cues in removed parts are not drawn). Plain bar dragging is unchanged. A selected clip also carries **Trim start** / **Trim end** grips inside its bar ends (only on a wide enough bar), dragging which sets the trim on release (`media.set_trim`, one undo step) while the bar's own edges keep their meaning; parts, joins, edge grips and trim grips are screen-reader named with slider values, Split/Remove/Restore announce the new length, and Tab plus arrow keys (Shift: larger step) work every element without a mouse. Properties lists the removed parts under the Trim rows with exact times, **Restore**/**Restore all** and the new length; the Captions Editor marks rows in removed parts (times stay in file time) and its preview follows the cuts; the word strip hides removed words; the destructive audio/video editors explain that applying makes cuts permanent in the new file; replacing a clip's file says its removed parts were cleared | ✅ | M109 |
| Timeline horizontal scrollbar | `timeline_bars.rs`: always under the track; drag the thumb to pan a zoomed timeline, click the trough to page | ✅ | — |
| Full entrance gallery (26 effects) | Animations › Entrance / Exit galleries (`ribbon/gallery.rs`): 26 effects from the registry, each also as an exit | ✅ | M46 |
| Effect icons and Effect Options menu | Each gallery tile draws its effect with the effect's own sample function (entrance green, exit red, plays on hover); Effect Options ▾ has one section per option of the effect, with icons (`ribbon/effect_art.rs`) | ✅ | M46 |
| Transition effect options | Transitions › Effect Options ▾ and Properties › Slide: direction (eight), orientation, in/out, shape, spokes | ✅ | M46 |
| Transitions pack (15 transitions) | `TransitionEffect`: Fade, Fade through black, Push, Cover, Uncover, Reveal, Wipe, Split, Zoom, Shape, Clock, Dissolve, Random bars, Blinds, Checkerboard, with drawn gallery icons | ✅ | M46 |
| Path options | Properties › Animations, each motion path card: Relative, **Orient to path**, **Reverse**, **Play back to start** (auto-reverse) and **When started again** (`Stay at the end` default, `Start over`; legacy `continue` hidden) rows (`object.update_motion_path` `orient`, `reverse`, `auto_reverse`, `restart`); curved paths (Bézier `controls`) drawn on the canvas as a dashed curve, and moving an anchor carries its controls. Animations › **Path Options ▾** (`ribbon/path_options.rs`) toggles Relative, Orient, Reverse and Play back to start on the object's first path. Loop, speed, path presets and Bézier handle editing are missing | 🟡 | M59 |
| Move back to start from a trigger | `move_to_start {object, duration_ms, easing}` glides (or jumps at 0 ms) an object back to its starting spot before motion paths moved it and clears finished path marks so a `stay` path can run again; trigger editor › Move back to start (object, duration, easing) | ✅ | M92 |
| Emphasis animations | 12 effects (`object.add_emphasis`, `set_emphasis`, `remove_emphasis`); Animations › Emphasis gallery, the Animations tab's Emphasis card, amber strips on object and group timeline bars | ✅ | M46 |
| Emphasize from a trigger | `emphasize {object, emphasis}` plays any of the 12 emphasis effects on an object when the trigger runs (a spotlight's hole follows it); trigger editor › Emphasize (object, effect, duration, repeat); imported from `.story` (Emphasize with pulse and flash emphasis) | ✅ | M46 |
| Animation painter | Animations › Animation Painter (`object.copy_animation`) between objects or groups | ✅ | M46 |
| Sequence by paragraph (build steps) | `Animation.sequence`: as one, by paragraph, by letter (Effect Options ▾ and the Animations tab's cards) | ✅ | M46 |
| Transition: apply to all | `slide.set_transition_all`, Transitions › Apply To All | ✅ | — |
| Timeline: fit to longest, reset, align to playhead/cue | `timeline_timing.rs`, `timeline_menu.rs`: the row menu has Align to Playhead, Align to Cue Point ▸ and Reset Timing; the empty track menu has Fit to Longest (slide or layer duration = end of the longest object or trimmed media, never before the last cue point); each one undo step through `object.update`, `slide.update` or `layer.update` | ✅ | — |
| Timing dialog | `timeline_timing.rs`: Timing… in the row menu or a double-click on a bar; start, duration and Until end / Always / Custom for the selected objects (mixed values show empty), clamped to the slide, with an option to make the slide longer; one undo step | ✅ | — |
| Camera zoom | — (left out 2026-12-09: Zoom Picture, video in a new window, Grow with motion paths and layers cover it) | ⛔ | later |
| C key adds a cue point while playing | `shortcuts.rs`: `C` runs `slide.add_cue` at the playhead during playback even when the Timeline is not focused (provided no text field or modal has focus), and while paused when the Timeline is focused | ✅ | M102 |
| Timeline row context menu complete | `timeline_menu.rs`: Timing…, Align to Playhead, Align to Cue Point ▸, Reset Timing, Show Until End, Show Always, then the shared stacking, Cut, Copy, Paste, Duplicate, Delete entries; the empty track area has Fit to Longest, Add Cue Point at Playhead and Remove All Cue Points (asks first) | ✅ | — |

## Questions and quizzes

All question types with answer rows have built-in, theme-derived states for hover, keyboard focus, pressed, selected and locked answers where applicable. This includes choice, multiple response, true/false, Likert, sequence, matching, word bank, fill-in, numeric, short answer and essay questions. Author-defined custom looks for each answer state are not yet supported.

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Graded question kinds (MC, MR, T/F, fill-in, word bank, matching, sequence, numeric, hotspot, drag and drop) | `question.*` (all built; numeric has accepted answers with a condition each (`question.add_numeric_answer`, `question.update_numeric_answer`, `question.remove_numeric_answer`); word bank has a sentence with `{word}` blanks, distractors and a reuse option (`question.set_word_bank_text`, `question.insert_word_bank_blank`, `question.update_word_bank_blank`, `question.remove_word_bank_blank`, `question.add_word_bank_distractor`, `question.update_word_bank_distractor`, `question.remove_word_bank_distractor`, `question.set_word_bank_reuse`), reported to the LMS as fill-in; hotspot has "Learner must find every correct area", on by default, via `question.set_markers`, and a "Screen-reader label" field per region via `question.update_region`) | ✅ | — |
| Survey questions | `question.insert` | ✅ | — |
| Custom questions | `question.set_kind` | ✅ | — |
| Feedback layers (correct, incorrect, try again) | Editable centred dialog with a themed panel, icon, heading and wrapped message. Continue closes and advances when possible. Try again closes. Both use editable triggers. | ✅ | M100 |
| Shuffle, attempts | `question.set` | ✅ | — |
| Points | `question.set` | ✅ | — |
| Question banks, draw from bank | `bank.*` | ✅ | — |
| Results slide | `results.insert` | ✅ | — |
| Certificate slide | `certificate.insert` | ✅ (CourseCraft extra) | — |
| Feedback by choice | Choose a layer per answer in Form View (`Choice.feedback_layer`). New layers use the same dialog cards. Supports playback and `.story` import. | ✅ | M41 |
| Practice question (not scored) | `question.set` with `practice`: question form checkbox; left out of score and results; imported from `.story` | ✅ | — |
| Place question text and choices freely | `question.set_prompt_frame`, `question.set_choice_frame`, `question.set_choice_object`, `question.reset_layout`: on the canvas the question text and each answer row are picked, dragged and resized (one undo step per drag); the Question panel has Reset layout and a "Use text box…" picker per answer that makes a text or button object draw the answer's text; played, read and hit at the placed positions. Unfilled title and body placeholders supply question frames and styles. Reset slide restores those frames | ✅ | M77, M100 |
| Scoring by choice | `Choice.points` with `scoring: per_answer` (multiple choice, multiple response, true/false): the runtime awards the picked choices' points (negative ones allowed, never below 0, never above `max_points()`), the results slide, `Course.ScorePoints` and LMS scores and interactions use them; the Question panel, the form's Points column and Design › Score ▾ set it, and choosing By choice prices the correct choices (`Question::set_scoring`) so the question is not worth 0; validation warns when it still is. Not for fill-in, numeric, word bank or the other kinds (they grade as a whole; partial credit covers sequence, matching, hotspot, drag and drop, word bank and multiple response) | ✅ | M41 |
| Insert Question dialog with filters and preview | `insert_slide_dialog.rs` (unified Insert Slide / Question dialog with category filters, In use toggle, search, sort, live preview pane, and multi-select batch insertion) | ✅ | M90 |
| Question form view (grid editor) | Form View \| Slide View in the Question panel and Question Tools › Design: a full-canvas form with the question text, a choices grid (Correct, Choice text, Feedback layer, Points), a feedback-and-branching grid (Feedback text, Go to, Points) and the Display and Scoring settings; the panel's own rows for sequence, matching, fill-in, numeric and word bank; a note for hotspot, drag and drop and freeform (`question_form.rs`) | ✅ | M41 |
| Feedback layouts | New questions copy the course’s cards. Apply to Existing Questions also replaces distinct by-choice layers for the selected result in one undo step. | ✅ | M41 |
| Media in question form (per choice / feedback) | `question.set_choice_picture` with `Choice.picture` (a picture beside an answer, alt text read with it, in multiple choice, multiple response, true/false and likert); the form's Picture column, Insert › Media ▾ / Audio ▾ row and feedback Media column add normal picture, video and audio objects with `object.add` and list them with Remove (`question_media.rs`); published, saved and listed like any picture | ✅ | M41 |

## Player, preview, publish

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Player: menu, resources, glossary, notes tabs | Course settings | ✅ | — |
| Player: title, logo, sidebar, seekbar modes, controls | Course settings | ✅ | — |
| Player colours light/dark, accent from theme | Properties › Course › Player colours and effects (and the Theme dialog's Player chrome): Dark and Light presets (`theme.player.mode`, ground, menu, end card) with a matching bar; bar and bar text colours stay free; accent from the theme | ✅ | — |
| Player layouts: classic, fixed side menu (phones fall back to classic) | `course.set_player {layout}` (Course settings › Player layout) | ✅ | — |
| Course image behind the Play button before the course starts | `course.set_player {cover}` (Course settings › General, Add… picks a file) | ✅ | — |
| Publish quality: pictures (Original, JPEG, WebP, PNG; quality; longest side) with presets Original, High, Standard, Light, Custom and a package size estimate | `course.set_publish_settings {output}` (Course settings › General › Output quality) | ✅ | — |
| Navigation modes (free, restricted, locked) | `course.set_player` (Course settings › Menu access) | ✅ | — |
| Caption look: author defaults (font, size as a share of the slide height, text and box colour, box opacity, top or bottom) and a learner menu (Aa button: Small to Extra large, box Course default, Solid or None; kept per course in the browser, or in the desktop player's prefs file; while the menu is open Left, Right and M are held back and a screen reader hears the highlighted row) | `course.set_player {caption_style}` (Course settings › Player › Captions); player `Aa` button and menu in `player_frame/caption_menu.rs` | ✅ | M88 |
| Slides that override a course player setting, named under it, with Use on all slides | Course settings; `course.clear_slide_player_overrides` | ✅ | — |
| Preview slide, scene, selected slides, course | `menu.rs` (`show_preview_menu_items`): Preview this slide, Preview this scene, Preview from here, Preview selected slides, Preview whole course | ✅ | M102 |
| Publish web | `publish.rs` | ✅ | — |
| Publish LMS: SCORM 1.2, SCORM 2004, cmi5, xAPI, LTI | `publish.rs` | ✅ | — |
| Tracking by slides viewed / quiz | `course.set_tracking` (Course settings & Publish dialog); SCORM 1.2 Report status as offers Automatic (quiz result wins) and Automatic (completion stays) | ✅ | — |
| Publish video (MP4), Word, PDF | Export | ✅ | — |
| Notes as learner transcript | player | ✅ | — |
| Text labels (edit the player's own strings) | `course.set_strings` (Course settings › Text labels) | ✅ | M43 |
| Player properties with a live preview | Properties › Course (`properties/course.rs`): Player features (live preview from `player_preview.rs`, layout, controls, Seekbar, Next unlocks), Menu, Resources, Glossary, Player colours and effects, Text labels; Home › Player opens it at Player features (the Player Properties dialog is retired) | ✅ | M90, M101 |
| Publish dialog: list on the left, property links, editable course title | `publish.rs`: the course **Title** field is editable (commits on blur, Enter, and before Publish/Export via `course.update` in one undo step; an empty title is rejected inline and blocks publishing) | ✅ | M102 |
| Preview: Replay slide / scene / course | `preview.rs` (Replay ▾: Slide, Scene, Course) | ✅ | M43 |
| Save player / import player | `course.export_player`, `course.import_player` (`course_settings.rs`) | ✅ | M43 |
| Preview device sizes (desktop, tablet, phone; both orientations) | `preview.rs`, `player_frame.rs` (`PreviewDevice`, Rotate, responsive sidebar/classic fallback) | ✅ | M43 |
| Preview: Edit Slide | `preview.rs` (Edit Slide) | ✅ | M43 |
| Preview: Inspect (variables, trigger log) | `preview.rs`, `preview_why.rs` (Variables `F3`, Effect log `F2`, "Why?" `F4`) | ✅ | M51 |
| Preview: LMS test panel (SCORM 1.2, SCORM 2004, cmi5, xAPI, Close and reopen) | `preview_lms.rs` (`F6`) | ✅ | M51 |
| Logic Guard pre-flight checks and one-click fixes | Check Course (`status.rs`) and Publish pre-flight (`publish.rs`) | ✅ | M51 |
| Course Autopilot automated learner proof (pass, fail, resume, bank draws) | Publish › Test course (`publish.rs`), `coursecraft-cli prove`, MCP `prove` | ✅ | M51 |
| Course report: every publish check and the Test course results in three buckets (Fix before publishing, Check in Preview, Nothing to do), by issue or by slide, as Markdown or JSON | Check Course › Course report (`course_report_ui.rs`: Copy report, Save report…, Save JSON…), `coursecraft-cli report`, `course.report`, MCP `course_report` (`coursecraft_engine::course_report`) | ✅ | — |
| Swipe in player | touch swipe left/right in the published/native player (`apps/coursecraft-player`); the runtime gates it exactly like the Next/Previous buttons (`swipe_next`/`swipe_previous` inputs in `coursecraft-logic`) | ✅ | — |
| Publish quality setting: video (H.264, VP9, AV1; quality; max resolution) and audio (AAC, MP3, Opus; bitrate; channels; sample rate) | `course.set_publish_settings {output}` (Course settings › General › Output quality; the web editor draws the video row disabled: video re-encodes in the desktop app and the CLI) | ✅ | M43 |
| Report to external LRS alongside LMS | `ExternalLrsBridge`, `publish.rs` | ✅ | M43 |
| For review with comments | File › Publish › For review | ✅ | M105, offline HTML and CSV |
| Hosted cloud delivery | — | — | — |

## Editor shell and panels

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Animation and Transition settings (Properties › Animations) | `properties/slide.rs` (`docs/ui/panels.md` step 8): ↘ on Animations › Entrance and Advanced opens Properties › Animations › Entrance animation, ↘ on Exit, Emphasis and Motion Paths opens its own section, each with More… open (Entrance › More…: paragraph start times); ↘ on Transitions › Timing opens Transition (effect, options, duration; More…: Apply to All). The Animation and Transition panels are retired and removed (step 10). Per-layer transitions are left out | ✅ | — |
| Undo / redo with history | `edit.history` | ✅ | — |
| Command search (`Ctrl+K`) | `command_search.rs`, ribbon strip Search button | ✅ | — |
| Live hover previews on the slide | `hover_preview.rs` (Themes, Theme fonts, Text styles, Slide layouts, Transitions; toggled in Preferences) | ✅ | — |
| Keyboard shortcuts sheet | `shortcuts.rs` | ✅ | — |
| Light / dark editor | View › Theme | ✅ | — |
| Scenes panel with scene combo | `slides.rs`: a combo at the top of the panel (with two or more scenes) lists the scenes; choosing one selects its first slide and scrolls the list to its header | ✅ | M88 |
| Triggers panel | `triggers.rs`: multi-select (click, Shift+click, Ctrl/Cmd+click, arrow/Shift+arrow keys, Delete/Backspace, bulk Copy/Delete), drag-and-drop reorder within an owner (`trigger.move`, single or multi-row with drop line and Move Up/Down), inline value pickers in the list, and Group by event toggle | ✅ | M95 |
| Slide layers panel | `layers.rs`: Copy/Paste layers across slides (fresh IDs, Trigger Problems warning for missing references), multi-select layers (Shift+click, Ctrl/Cmd+click), and multi-layer Layer settings with mixed/indeterminate values; docked, a panel of its own to the right of the Timeline's group | ✅ | M95 |
| Timeline, States, Notes tabs | `timeline.rs`, `states.rs`; docked, Timeline, States, Triggers, Variables, Question and Notes are dock panels of their own, tabbed together by default (`dock.rs`); with the Notes panel open Properties › Slide leaves the notes to it | ✅ | — |
| Canvas zoom and fit | | ✅ | — |
| Tooltips with name, shortcut and help | `ribbon/mod.rs`, `ribbon/help.rs` | ✅ | M90 |
| Status bar: slide n of m, size, theme, zoom | `status.rs` (includes **Preview slide** and **Preview course** buttons next to the slide size pill) | ✅ | M90 |
| Scene combo: mouse wheel switches scenes | the wheel over the combo steps to the previous or next scene, one step per notch, stopping at the ends | ✅ | M88 |
| Right-click menus complete (canvas, timeline, scenes) | `menu.rs`, `timeline_menu.rs`, `slides.rs`, `course_map.rs`, `media_library.rs` (including empty-canvas Insert Picture… at pointer, Edit Text, and `Shift+F10` keyboard access) | ✅ | M90, M100 |
| Collapse panels | `dock.rs`, `slides.rs`, `properties/mod.rs`, `timeline.rs`: bottom panel collapses to a one-line bar with tab chips; left (Scenes) and right (Properties) panels collapse to slim rails in both docked and fixed modes, persisted in preferences | ✅ | M90 |
| Slide Properties in the Course Map | `course_map.rs`, `doc_tabs.rs`, `properties/slide.rs`: entering Course Map or selecting a slide focuses `PropertiesTab::Slide` | ✅ | M90 |
| **Tabbed ribbon** with contextual tabs | on by default (`ribbon/`): every main tab and the File page, replacing the menu bar, and the contextual tabs (Drawing, Button, Picture, Video, Audio, Table, Icon, Spotlight, Question Tools; `ribbon/contextual.rs`) and the theme, transition and animation galleries (`ribbon/gallery.rs`), and the Slide Master tab in Master View; the other modes' tab strips to come | 🟡 | M38 |
| Settings panels from the ↘ launchers, opening by themselves for the work in hand | `panels.rs` (`docs/ui/panels.md`): Grid and Guides, AI, plus Triggers, Variables, Question and States launchers/auto-reveal | ✅ | M38–M91 |
| Quick access toolbar | `ribbon/mod.rs`: Save, Undo, Redo, Undo History, pinned ribbon buttons (right-click ribbon buttons to Add/Remove, right-click QAT buttons to Remove), Customize ▾ menu with Reset, persisted in prefs | ✅ | M90 |
| Collapse ribbon | double-click the open tab, Ctrl+F1 (not while a dialog or text field has focus); a click opens a tab and never collapses | ✅ | — |
| View tabs for open slides | `doc_tabs.rs`: a Course Map tab, then a tab per opened slide (× closes it), under the ribbon | ✅ | — |
| Undock / float / redock panels | docked by default (`dock.rs`, craft-ui docking): move, tab, float, close and reopen (View › Panels, or More panels ▾ in the ribbon's View tab), the Properties panel included; a floating panel can leave the app window as its own OS window (desktop, not Wayland); a panel dropped on the window's outer edge takes the whole width (bottom, top) or height (left, right); the arrangement is saved in the preferences; Preferences › Interface turns it off | ✅ | — |
| Properties panel (one home for selection settings) | `properties/` (`PropertiesTab`, `properties/sections.rs`): one dock panel with the tabs Object, Animations, Slide and Course in place of the Format, Animate, Slide and Course inspectors; sections collapse and remember it across selections and sessions; a launcher aimed at a section that does not apply shows a hint; a layout saved before it is reset once with a status message. The Course tab holds General, Theme, Player features (with the live player preview), Menu, Resources, Glossary, Player colours and effects, Text labels and Quiz & tracking, in place of the retired Theme and Course and Player settings panels and the Player Properties dialog (step 6), and Size and Position, Media and Table have folded into Object (steps 3 to 5). The Animation, Transition and Slide Properties panels have folded into the Animations tab (Entrance, Emphasis, Exit, Motion paths, Transition) and the Slide tab (General, Background, Player on this slide, Draw, Question, Notes), each extra a More… row (step 8). The Accessibility panel has folded into Object › Accessibility (More…: Focus order, Bulk alt text…) and Slide › Accessibility (focus and tab order; More…: Check contrast), step 9. Text and Shape Style have folded into Object › Text and Object › Style, each extra a More… row (step 7). The retired panels are removed from the code, View › Panels and Command Search, and a saved layout naming one loads without it ([panels.md](panels.md) step 10) | ✅ | — |
| Copy system info for bug reports | Help › Copy System Info (`system_info.rs`): version, OS, build architecture, Windows x64-on-Arm hints, GPU, backend and driver; desktop only | ✅ | — |
| Remember desktop window geometry | Reopens maximized or at the last normal size and position when the title bar is visible on a connected display. Otherwise the OS chooses the position. | ✅ | — |
| Graphics renderer choice | Preferences › Graphics (Automatic, DirectX 12, Vulkan, Metal, OpenGL; only those the OS has), `--renderer <auto\|dx12\|vulkan\|metal\|gl>`, `COURSECRAFT_RENDERER`; flag beats variable beats preference; takes effect on the next start, falls back to Automatic if the chosen one cannot start; desktop only | ✅ | — |
| Reset panel layout | View › Panels › Reset Panel Layout | ✅ | — |
| Slide-flow arrows in the Scenes panel | `slide_flow.rs` + `slides.rs`: thin arrows in the left gutter for jumps and slide links inside a scene (not the plain move to the next slide); a link icon with a tooltip for another scene or an `open_url`; View › Flow arrows (on by default, saved in the preferences); capped at 400 arrows | ✅ | M88 |
| Work area around the slide (off-slide objects) | `canvas/mod.rs`, `crates/render/src/paint/mod.rs`: objects outside the slide draw and edit in the grey work area (click, marquee, move, resize, rotate, nudge, align, right-click, inline typing, paste, insert and file drops), scrolling reaches them while Fit and the zoom percentages still fit the slide; View › Show objects off the slide (on by default, saved per computer) hides them; Preview, both players, thumbnails, print/PDF/Word and video export stay clipped to the slide and viewport culling skips off-screen media. Objects that rest off the slide and cannot be brought onto it by a motion path, trigger or state get one non-blocking note per slide in Validation and Accessibility (`off-slide-objects`), with a per-object **Jump to this object** button that selects it and scrolls the work area to it | ✅ | M100 |
| Interface in 26 languages (with language picker and right-to-left layout) | `i18n.rs`, `preferences.rs`, `locales/<code>/coursecraft.tsv`: 26 languages besides English, Automatic (system) detection, native-name picker in Preferences › Language and on the start screen, right-to-left mirroring for Arabic and Urdu, layouts and fonts sized for longer and taller scripts, Latin digits (`0`–`9`), thinner dialog scrollbars, and an "Improve this translation" link to [docs/translating.md](../translating.md) (hidden for English) | ✅ | M111 |
| Comments panel | View › Comments (`comments_panel.rs`; `comment.set_status`, `comment.reply`, `comment.delete`, `comments.export_csv`): grouped by slide in course order with deleted slides last and per-group counts, replies in thread order, filters (status, reviewer, round) and search, click or Enter jumps to the slide, layer and timeline time and highlights the pin, reply under the name from Preferences › Your name, delete asks first and undoes in one step, Export comments (CSV) round-trips through Import feedback, right-to-left text aligns right; numbered pins on the canvas (shown slide and layer only, coloured by status, overlapping pins stacked, hover shows the text, click selects the comment and opens the panel, never selected or moved like objects and never exported) with matching marks on the timeline ruler at each comment's time, both behind View › Show comments (on by default while the course has open comments) and pin spots that scale with the slide size | ✅ | M105 |

## AI

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Narration from text | `audio_ai.rs`, `system_voice.rs`, `kokoro_voice.rs` | ✅ | Third source "This computer" (macOS `say`, Windows System.Speech, Linux `espeak-ng`) and fourth source "Kokoro (offline)" (a download of about 330 MB the author starts, with progress, Cancel, resume and Remove; natural-sounding, Apache 2.0, commercial use allowed; its preview starts playing after the first chunk while the rest is made, with a Stop preview button); neither is offered in the web editor; each source shows a "Commercial use" line |
| Alt text suggestions | `alt_text.rs` | ✅ | — |
| Translate course | `translate_ai.rs` | ✅ | — |
| Course from document | File › Import | 🟡 outline, not a quiz | M43 |
| Generate quiz from content | `ai_assess.rs` | ✅ | M43 |
| Generate one question | `ai_assess.rs` | ✅ | M43 |
| Summary slide | `ai_write.rs` | ✅ | M43 |
| Insert / edit text with AI | `ai_write.rs` | ✅ | M43 |
| Generate image | — (left out of M43, 2026-12-09) | ⛔ | later |
| AI panel (chat with the connected agent) | `ai_panel.rs` (dockable AI panel, session-capped chat history, slide/selection context toggle, Copy and Insert as Text Box) | ✅ | M43 |

## Assets and services

| Feature | CourseCraft | Status | Milestone |
|---|---|---|---|
| Icon set | Insert › Icons: Material Design icons by Google (Apache-2.0, `coursecraft-icons`, 2,171 icons, filled, outlined, round and sharp), searchable by name and category (`icon_ui.rs`); `icon.insert`, `icon.set`, `icon.search`; Icon Tools › Format tab and Properties › Object section (style, fill, outline, background shape, padding); drawn as vectors by the shared renderer | ✅ | M40 |
| Characters | — | 🚫 | — |
| Stock photos, illustrations, videos | — | 🚫 | — |
| Stock slide template library | — (the built-in slide designs are layouts, under Structure; there is no library of ready-made slides) | 🚫 | — |
| 360° images and editor | — | 🚫 | — |
| Screen recording, software simulation | — | 🚫 patent watch list | — |
| Hosted review / comments | — | 🚫 | — |
| Shared cloud slides / hosted delivery | — | — | — |
