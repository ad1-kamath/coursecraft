# M100: Tester requests: cues, bullets, fonts, theme colours, markers (GitHub #49 to #53)

Reported by nexariusol on CourseCraft 0.15.1 (Windows 11, desktop). One bug (#51), one bug filed as a request (#49) and three
features (#50, #52, #53). Branch `m100`, worktree `target/wt-m100`, based on `main`.

Implementer: GPT-6.2 Sol (medium) through Codex CLI. Gemini 4 Neon (agy) writes the briefs, reviews every step and fixes findings.
Claude verifies, gates and pushes to `main`. No release or tag without the owner.

## Reviewer notes (override everything below)
- **Clean-room:** match the capability only. The issues link to another product's video and screenshots: do not open them, and
  never copy that product's look, layout, icons, names or colour-slot wording. Our names come from `docs/ui/`. Check the patent
  watch list in `docs/contributing.md` before designing the timeline rows.
- **Old courses load, look and play exactly as before.** Every new model field is optional, omitted when unset, and has a
  validation rule. Do not edit `examples/`, goldens or existing tests just to pass. If one must change, say which and why.
- **Never change an existing keyboard shortcut**, and don't block an existing key in a new place. C still adds a cue.
- Every edit is an engine command and one undo step. Play-time behaviour lives only in `coursecraft-logic`; drawing in
  `coursecraft-render`. Same result on the canvas, in Preview, in the desktop and web players, and in video export.
- Spec first: `docs/spec/course-model.md` and `docs/spec/triggers.md` change in the same step as the behaviour. UI changes update
  `docs/ui/` (`ribbon.md`, `contextual-tabs.md`, `panels.md` as they apply) and `feature-parity.md` with its counts.
- `tl!` for every user-facing string. New controls must be reachable at 1280×720, 1366×768 and 1536×864, by keyboard, and have
  accessible names. Dragging a value is one undo step.
- **Number fields:** any field with limits or linked values uses `update_while_editing(false)` (see #47), and its test types one
  character per frame.
- Hostile input: NaN, infinity, negative, huge and missing values, and lists longer than the text, must not panic or hang.
- Every item gets tests that fail without the change, named `m100_<issue>_<what>`.
- **Codex sandbox:** the worker can't use git, start servers or use the network. Tests that open a local port may fail inside the
  sandbox only; the driver runs the checks again outside it. Never delete or ignore such a test: name it in the summary.
- CHANGELOG: extend the existing `## Unreleased` section in plain English. End with "Thanks to nexariusol".
- File ownership: steps run in order in one worktree. Keep a step to its own feature.

## Steps

### s1. Cues keep playback running (#49), and every installed weight is found (#51, bug)
**#49.** `Editor` pauses timeline playback on every document revision change (`crates/ui-egui/src/lib.rs`, the
`timeline_last_revision` check; the C key is in `shortcuts.rs`). Adding, renaming, moving or removing a **slide or layer timeline
cue** can't affect what is playing, so playback and its audio must carry on without a gap, jump or restart.
- The cue lands at the live playhead time. Pressing C several times while playing adds several cues.
- Decide from what the commands changed, not from a flag that could let another edit slip through. If any other edit lands in the
  same frame, playback pauses as today. Undo and redo of a cue may pause.
- Check that the playback layer, which is given the revision, doesn't rebuild or reload its media for a cue change.
- The "Add cue at playhead" buttons and menus behave the same as C.

**#51.** Verified with the reporter's files (18 static Montserrat files from Google Fonts): `Montserrat-Thin` and
`Montserrat-ExtraLight`, upright and italic, store OS/2 `usWeightClass` **250**. `step_weight` in `crates/media/src/font.rs`
rounds that to 300, so both collide with Light and `SystemFontIndex::from_folders` drops them. The index reports 300 to 900 only.
- When the face's own name (nameID 17 or 2, or the legacy nameID 1) ends in a standard weight word, and the stored value is an odd
  one that rounds onto a neighbour, use the weight the word means: Thin 100, ExtraLight/UltraLight 200, Light 300, Regular 400,
  Medium 500, SemiBold/DemiBold 600, Bold 700, ExtraBold/UltraBold 800, Black/Heavy 900. Match whole words, ignore case, spaces
  and hyphens. A sane stored value (a multiple of 100) wins over the name.
- Result: 100 to 900 in both styles, and "Montserrat Thin" / "Montserrat ExtraLight" resolve to their own files. The same rule
  applies when a font file is added to a course, and publish embeds the right file.
- Don't commit the reporter's fonts. Build small test fonts the way the existing font tests do.

### s2. Weights in the font list and the theme fonts (#51)
- **Font list:** a family on the computer or in the course with more than regular and bold offers its weights in the font picker, as
  rows under the family (for example "Montserrat ExtraBold"), each drawn in its own weight. Keep the list short: families start
  collapsed with an expand control, and a search that matches ("montserrat extra") shows the matching weight rows directly.
  Left and Right arrows collapse and expand; Up, Down and Enter work as today.
- Picking a weight row sets the family **and** the weight in one undo step, through the existing `weight` field. Picking the family
  row keeps today's behaviour. The row for the current family and weight shows as current. Weight ▾ stays as it is.
- The font stays stored as the family name, never as a made-up family called "Montserrat ExtraBold". Older courses that hold
  such a name keep working.
- It must stay fast with 1,000 families installed (there is a test for this) and must not read font files while the list draws.
- **Theme fonts:** the heading and body fonts each take an optional weight (additive fields on `Theme`, 100 to 900), set in the
  Theme Fonts window and the Theme panel with the same picker. It applies where the theme font applies, under any weight or bold
  the text sets itself. Unset draws as today. Publish embeds the weights the theme uses.

### s3. Marker label width and side: model and drawing (#53)
Today the card sizes to its text, up to 360 px at the default dot size, and goes right of the dot, else left, else below
(`paint_marker` in `crates/render/src/paint/controls.rs`).
- Marker gets two optional fields: a label width in slide pixels (80 to 800; unset is today's automatic width) and a label
  side: top left, top, top right, right, bottom right, bottom, bottom left, left; unset is Auto, today's rule.
- A set width is the card's width, and the text wraps in it. It never goes wider than the slide.
- If the chosen side doesn't fit on the slide, use the opposite side, then the nearest that fits, then clamp onto the slide. The
  card never leaves the slide and covers the dot only when nothing else fits. Write the order in `docs/spec/triggers.md`.
- Hit-testing, focus, the accessibility tree and the web player's mirrored elements use the same rectangle as the drawing: one
  helper, no second copy of the maths. Check markers inside scrolling panels and groups, and with rotation and state scale.
- `object.set_marker` takes both fields, with `null` to clear, for one or several markers.

### s4. Marker label width and side: editor (#53)
- Marker Format inspector: a **Label width** field with an Auto choice, and a **Label position** picker (3 by 3 grid with the dot in
  the middle, plus Auto), usable by keyboard with accessible names. Multi-selection shows mixed values.
- The canvas shows the label at its chosen width and side while the marker's label is being edited or shown, as today.

### s5. Theme colour slots: model, commands and links (#52)
Today a theme has accent, background and text, plus up to 12 free palette colours. Objects store concrete colours, and
`theme.set_palette_color` recolours by matching the old value. **Keep that design:** no theme references inside objects.
- Add optional named slots to the theme, next to the three that exist: a second text colour, a second background colour, accents 2
  to 6, link and visited link. Each unset slot has a sensible derived value from the theme for the pickers to show.
- Add `theme.set_color_slot` `{slot, color|null, recolor?}` in the same style as `theme.set_palette_color`: `recolor` defaults to
  true and replaces the slot's old colour across the course, keeping each use's alpha, in one undo step. **If another slot or
  palette entry holds the same old colour, the match is ambiguous:** report how many uses change, and never alter the other
  slot's own value. Setting a slot that was unset recolours nothing.
- **Link** sets the default colour of text links when the link has no colour of its own; unset is today's colour. **Visited link**
  applies to a text link the learner has opened in this session: player state in `coursecraft-logic`, never written to suspend
  data, cleared by a course restart; unset means links never change colour.
- Themes that are saved, loaded, imported, merged or switched carry the slots. PowerPoint import fills them from the file's theme
  colours where it already reads them; don't add a new PowerPoint reader.
- The contrast checks cover the second text/background pair and the link colours.

### s6. Theme colour slots: editor (#52)
- The theme colours dialog shows the slots in clear groups (text and background, accents, links) above the free palette, each with a
  swatch, a hex field, the eyedropper, Reset to automatic, and the recolour choice with the number of uses it will change.
- Every colour picker offers the theme slots as its first row, with names on hover and for screen readers, then the palette.
- Built-in theme colour sets fill all slots with colours that pass contrast.

### s7. Start time for each bullet: model, player and commands (#50)
Today `Animation.sequence: by_paragraph` spreads the paragraphs evenly over the entrance (`crates/render/src/sequence.rs`, and
`part_progress` / `sample_timed_parts` in `coursecraft-logic`).
- `Animation` gets an optional list of paragraph start times, in ms **after the entrance starts**, for an **entrance** with
  `by_paragraph` only (validation refuses it elsewhere). Unset keeps today's even spread exactly.
- With start times, each paragraph plays the entrance effect from its own start for the entrance's duration. "Paragraph" means the
  same units as today (blank ones join the one before). Times never decrease; validation warns and playback sorts safely.
- Fewer times than paragraphs: the rest follow the last one, spaced by the entrance duration. More: the extra ones are ignored.
- Editing text keeps the times of the paragraphs that stay: adding, removing or splitting a paragraph inserts, removes or splits
  its time in the same undo step.
- A start past the object's end on the timeline is clamped to it. Moving the object on the timeline moves its bullets with it.
- Seeking, pausing, replaying, revisiting a slide, reduced motion, states, layers and video export all show the right bullets at any
  time. With reduced motion a bullet appears at its start without moving. Screen readers get the text as today.
- Engine command to set one, several or all paragraph times, and to clear them back to even spacing.

### s8. Start time for each bullet: timeline (#50)
- An object whose entrance plays by paragraph gets an expand control on its timeline row. Expanded, it shows one sub-row per
  paragraph with the start of its text and a bar from its start to the object's end. Closed rows show small ticks.
- Drag a bar's start to retime it (one undo step). It snaps to cues, the playhead and the other snap points the timeline already has,
  with the same key to turn snapping off. It can't pass its neighbours. Arrow keys nudge a focused bar by the timeline's step.
- Right-click a sub-row: Set to playhead, Align to cue ▸ (the slide's cues), Reset to even spacing. Right-click the object's row:
  **Align bullets to cues**, which gives bullets 1, 2, 3 … the cues at or after the entrance starts, in order, and leaves the rest.
- The first drag on an evenly spaced entrance stores all current times, so nothing jumps.
- Keep the timeline fast with many objects and up to the maximum paragraphs. Timeline virtual rows, selection, reorder, groups and the
  layer view must still line up with the extra rows.

### s9. Start time for each bullet: panel, docs and the whole flow (#50)
- The Animate inspector lists the paragraphs with a start time each (seconds, like the other timing fields) when the entrance plays by
  paragraph, plus Reset to even spacing.
- One end-to-end test of the reporter's flow: audio on the timeline, play, press C three times without playback stopping, Align bullets to
  cues, then the player shows bullet 1, 2 and 3 exactly at the cue times, also after a seek back.
- Finish the docs: user-facing docs if the feature is described there, `docs/ui/` tables, `feature-parity.md` counts, CHANGELOG.

### Gates
Full gate after s3, s6 and s9. Player builds after s3, s5 and s7, and once at the end. Perf after the last gate.

# Steps added while M100 was running

Build order after s10: s14a, s14b, s12, s11, s13a, s13b.

### s10. The slide takes its title from the title box (#54)
Reported by nexariusol. Today `Slide.title` and the text of a filled title placeholder are separate: typing a title on the slide never
renames it in the Course Map, the slide list or the learner menu. Only `slide.fill_placeholder` copies the name the other way.
- When the text of the object that fills the slide's layout **title** placeholder changes, the slide's title takes that text, in the same
  undo step. It is an engine rule, so typing, paste, find and replace, the CLI and MCP all follow it. While typing, the name may update
  when the edit is committed, not on every key.
- It applies only while the slide follows its title box: its name is the automatic one ("Slide 5"), or is equal to what the title box
  last gave it. **A name the author typed is never overwritten.** Renaming a slide by hand (Course Map, slide list, Slide Properties,
  `slide.update {title}`) stops it following.
- Store the choice as one optional slide field, omitted at its default, with validation. Decide whether an existing slide follows
  from the values alone (automatic name, or the name equals the title text), so loading an old course never renames anything.
- The name is the plain text: line breaks and runs of spaces become one space, trimmed, cut at the same length limit as other
  titles. Empty or blank text keeps the last name. `%variable%` references stay as typed.
- Filling the title box for the first time follows the same rule. An empty title box must not be given "Slide 5" as its text by the editor.
- Slide Properties: a **Use the title on the slide** checkbox, shown when the slide's layout has a title placeholder, with its one-line
  explanation. Ticking it takes the current title text at once, in one undo step.
- Duplicate, copy and paste, applying another layout, Reset to layout, bank slides, imports (PowerPoint, SCORM, `.story`), translation
  import and CSV import keep the names they give today. A duplicated slide that followed keeps following.
- Tests named `m100_54_<what>`, including: the Course Map shows the new title; a hand-typed name survives a title edit; undo restores both the
  text and the name in one step; an old course loads with every name unchanged.
- Docs: `docs/spec/course-model.md`, `docs/ui/` tables, `feature-parity.md`, CHANGELOG.

## Discord feedback, 2026-12-17 (Noe and yudark)
Clean-room as above: capability only, our own names, icons and menu order from `docs/ui/`. CHANGELOG credit for these steps: "Thanks to Noe and
yudark". Every new menu entry is also reachable without a mouse (menu key / Shift+F10 opens the menu as today), and gets a row in
`docs/ui/shell-panels-dialogs.md` › Context menus and in `feature-parity.md`.

### s12. Large circles and curves are smooth (bug)
Found in Noe's screenshot: an 843 × 720 px ellipse shows straight edges. Every arc in `crates/render/src/shape_geometry.rs` uses
`CIRCLE_SEGMENTS` = 32 at any size. `ellipse_segment_count(radius_px)` exists in `paint/shapes.rs` but the drawing doesn't use it.
- Pick the segment count from the curve's size on screen (zoom and device pixels included) so the flat error stays under about a
  quarter of a pixel, with a bounded maximum. Covers ellipses, arcs, rounded corners, rings, pies, clouds, callouts, hotspots, shape
  text clipping, picture shapes, outlines, shadows and masks: the fix belongs in the shared geometry, not in one shape.
- Small shapes stay as cheap as today. Hit-testing and the picture cut agree with what is drawn. Mesh caches key on the chosen count, and
  don't rebuild on every frame of a zoom. Same result on the canvas, in Preview, both players, thumbnails and video export.
- Tests: the largest gap between the drawn outline and a true ellipse at several sizes and zooms; a small shape's point count unchanged; the
  perf tests still pass. Update the geometry test that pins 32 only where it describes the new rule.

### s13. Right-click menu: save as picture, replace with a picture, change shape, default shape
The object menu already has Cut, Copy, the paste options, Paste Special, Group, Bring to Front, Send to Back, Selection group, Drag and Drop,
guides, Replace Picture and Export Picture (pictures only, the original file), Rename, Size and Position, Accessibility, Edit States and
Format. Missing, and wanted:
- **Save as Picture…** for any object, several selected objects or a group, and for the whole slide from the empty canvas and the slide list.
  It saves what you see: shape, icon, text, effects, rotation and state shown, on a transparent background (a slide keeps its
  background), cropped to the drawn bounds including shadow and glow. PNG, with a size choice of 1×, 2× (default) or 4×, and a hard
  pixel cap with a clear message. Use the offscreen renderer and `encode_png`; the file request follows `ExportMedia` (a save
  dialog on the desktop, a download on the web). Suggested name: the object's or slide's name. Nothing changes in the course. A video or web
  object saves its poster or placeholder. Export Picture… stays for the original file of a picture.
- Copying that image to the clipboard is out of scope unless the app already has a helper for it.
- **Replace with Picture…** for shapes, icons and text boxes: choose a file, and the object becomes a picture in the same place and size
  (fitted, not stretched), keeping its id, name, triggers, states that still make sense, animation, timing, layer order and alt-text prompt. One undo
  step. If a state or the text would be lost, the status bar says so. Pictures keep their own Replace Picture….
- **Insert Picture…** in the empty-canvas menu places the picture where you right-clicked.
- **Edit Text** (shapes, text boxes, buttons) starts typing. **Change Shape ▸** opens the same gallery as Drawing Tools.
- **Set as Default Shape:** new shapes in this course start with this shape's fill, outline, effects and text style, stored in the course
  (optional field, omitted when unset). Also **Reset default shape**. It doesn't change existing shapes, buttons or text boxes.
- The menu stays tidy: at most one screen high at 1280×720 with submenus for rare entries, disabled entries give their reason, and
  existing entries keep their place and names.

### s14. Work area around the slide
Today objects can sit partly or fully off the slide, but the canvas draws only what is inside it (`paint_items` clips to
`slide_rect`), and clicks and marquee selection outside the slide are ignored. Authors want the grey area as a place to park drafts and spare assets.
- In the editor canvas only, draw the parts of objects that lie outside the slide, at full strength, above the grey area. The slide's
  edge stays clearly visible on top. Master View, layers (with Dim), states and inline text editing follow.
- Objects off the slide can be clicked, marquee-selected, moved, resized, rotated, right-clicked, nudged, aligned, and typed into. Paste,
  insert and dropping files work there at the pointer. A click on empty grey still clears the selection, and panning, the rulers, guides,
  the zoom controls and other overlays work as today.
- Scrolling and panning reach every object. Fit and the zoom percentages still fit the slide.
- **View › Show objects off the slide** (on by default, remembered per computer) hides them for a clean view.
- **Learners never see it:** Preview, both players, thumbnails, Save as Picture of a slide, print/PDF/Word and video export stay clipped to the
  slide, with a test for each path. Play-time behaviour doesn't change: an object can still fly in from outside.
- An object that stays fully off the slide can still be read by screen readers, reached by keyboard or autoplay sound. The Accessibility check
  and Validation list such objects once per slide ("2 objects are off the slide…"), with a jump to each. An object that a motion path, a
  trigger or a state can bring onto the slide isn't listed. It is a note, never an error that blocks publishing.
- Keep the canvas fast: no drawing or media decoding for objects outside the visible window.

## #55 Multiple choice question slides (nexariusol, 2026-12-17): steps s15a to s15d
Clean-room as above: our own names and look. CHANGELOG credit: "(#55). Thanks to nexariusol." Existing courses keep their question positions,
layers and triggers: new layouts apply to new questions, and when an author applies a layout. Only the font fix changes old courses.
Confirmed in the code on 2026-12-17: `Visual::Prompt` and `Visual::ChoiceRow` draw with the built-in slide font at fixed sizes (28 and 22), never the theme
fonts; unfilled placeholders cannot be removed from one slide; the prompt and the layout's title placeholder know nothing of each other; default
feedback layers hold one bare text; an empty Submit emits `answer_required`, which the web player only tells screen readers and the
desktop player and Preview ignore.

### s15a. Question text uses the theme fonts, and an empty Submit says so (bugs)
- The prompt uses the theme's heading font and weight, choices and every other question text (matching, sequence, word bank, fill-in, numeric, drag
  items, likert, Submit and other question buttons) the body font and weight, with the same fallbacks as text objects. Publish embeds those fonts (also
  when only a question uses them) and the missing-font report counts them. Same in editor, form view, Preview, both players, thumbnails, print/PDF/Word
  and video. Long prompts wrap and are measured with the real font, so choices don't overlap them.
- Submit with nothing chosen shows the existing text `answerRequired` (already translated) as a visible notice near Submit in Preview and both
  players, readable on any background, not by colour alone, never over the choices, and it is announced once. It goes away when the learner
  answers, leaves the slide, or after a later graded submit. It costs no attempt. Spec first: `docs/spec/triggers.md`.

### s15b. The question text is the slide's title, and layouts fit question slides
- On a question slide whose layout shows a title placeholder that isn't filled, the question text takes that placeholder's role: no second empty title
  appears, the prompt takes the placeholder's frame and text style (font, size, colour, alignment), and an unfilled body placeholder is taken by the
  answers: its frame, font, size and colour. This happens when a layout is applied to a question slide, when a question slide is created on a
  layout and when a slide becomes a question, in the same undo step. A frame the author moved by hand is kept; Reset slide applies the layout's frames.
  If the author already filled the title placeholder, it stays and the prompt stays where it is.
- The slide's name follows the question text by the rules of s11 (#54): `title_from_slide`, hand-typed names are never overwritten, "%variable%" kept, 200
  characters. The checkbox in Slide Properties is offered here too. One heading for screen readers, not two.
- Add the optional style fields the model needs (omitted when unset). Old courses open unchanged and are not moved.

### s15c. Remove an unused placeholder from one slide
- Clicking an unfilled placeholder's border selects it (clicking inside still starts typing); Delete or right-click › Delete removes it from this slide
  only, in one undo step. Stored as an optional list of placeholder ids on the slide, omitted when empty, with a command, validation and CLI/MCP.
- It comes back with Reset slide, or from a "Restore placeholders" entry in the slide and empty-canvas right-click menus (shown only when one is
  removed). Applying another layout brings back only ids that layout defines and the author did not remove. Duplicating and pasting keep the list.
- Help text on hover: unfilled placeholders are never shown to learners, so removing them is optional. `docs/ui/` says the same.

### s15d. Feedback that looks designed, and answer states
- New Correct, Incorrect and Try Again layers are a centred card built from normal, editable objects: a panel in the theme's background colour, an icon and
  a heading (so never colour alone), the feedback text in the body font, and a **Continue** button. The page behind is dimmed and blocked, and
  focus moves into the card and back (reuse the dialog layers of M97). Readable on light and dark themes (contrast test), wraps long text, and fits small
  and portrait slides. Correct and Incorrect colours come from the theme slots or palette if present, else our success and danger colours.
- Continue on Correct and Incorrect hides the layer and goes to the next slide, as the player's Next would; on the last slide it only hides the layer. On Try
  Again it is **Try again** and only hides the layer. They are normal triggers the author can edit.
- The feedback layouts (`feedback_layouts.init`) start from the same card. Existing feedback layers never change by themselves; Apply to
  Existing Questions does it. Feedback by choice gets the same card. Generated text is translated like today's defaults.
- Answer rows get built-in looks for hover, keyboard focus, pressed, selected and locked, drawn from the theme, with a clear selected look that does not
  rely on colour alone, for every question type with rows. No new trigger semantics. Touch has no sticky hover. Reduced motion respected.
- Not in this step: author-defined custom looks for each answer state. Say so in `feature-parity.md`.

## Player controls and slide content hidden behind a video (owner, 2026-12-17): steps s16a and s16b (bugs)
Found by the owner in a published video course: on a full-slide video, the speed list and the volume control open behind the video.
Cause, confirmed in the code: the published web player draws a video as an HTML `<video>` element (z-index 10) and a web object as an `<iframe>`, both above
the canvas that holds the player's own controls and the slide. `docs/spec/triggers.md` lists it as a "known M4 limitation". The desktop player and Preview
paint video inside the canvas and should be right; tests confirm it. The limitation goes away in the spec and both steps update it first.

Design: whatever the canvas draws above a video or web object must be visible and clickable. Each frame the player knows the rects drawn above each element, and
cuts them out of that element (CSS `clip-path` with the even-odd rule, which also lets clicks through to the canvas). Update the style only when the rects change.
No flicker while a popup fades in or out. Works with letterboxing, zoom, browser zoom, device pixel ratio, full screen, phones (touch), rotated or
cropped videos, video controls in the DOM, posters and the embed thumbnail, and several videos or web objects at once. If a browser cannot cut out
(feature check), hide the element while it would cover something.

### s16a. Everything the player itself draws stays on top
- Audit every overlay of `PlayerFrame` and cover each with a test: control strip (also when it auto-hides over the slide in full screen), speed list, volume
  slider and its collapsed form on narrow players, caption style menu, captions, seek bar and its hover label, every tooltip, menu drawer with its
  scrim, side panel tabs (transcript, glossary, resources), start gate, resume prompt, end card, LMS and review notices, the new `answerRequired`
  notice (s15a), lightbox, zoomed picture, video window and their close buttons, focus rings and the keyboard help.
- `PlayerFrame` already collects `covered` rects for presses: use one shared list, so a future overlay can't be forgotten: a press-blocking overlay is
  automatically also a cut-out. Tooltips and labels outside `covered` are added too. Full-frame overlays (gate, drawer scrim, end card) hide the element fully.
- Presses on a popup over a video reach the popup and never play or pause the video.

### s16b. Slide content above a video shows above it
- Objects, shown layers, markers and their cards, question rows, drag items and captions that are in front of a video or web object in the slide's draw order
  appear in front of it in the published web player too, as they do in Preview. Objects behind it stay behind. Their drawn bounds (with rotation and
  effects) are cut out, and the canvas paints the current still of the video under them (one captured frame, refreshed at a low rate only while something covers a
  playing video; the poster if the browser refuses to read the frame, never an error), so a semi-transparent or round object doesn't show a hole.
  Web objects can't be read: use their thumbnail or the theme background.
- Dialog layers (and the new feedback cards of s15d) dim and cover the video completely: the element is hidden, the canvas shows the still, the dimming and
  the card. The video pauses or keeps playing exactly as the spec says today; only the drawing changes.
- Hit-testing follows what is seen: an object above a video gets its click and hover.
- Keep it cheap: no capture when nothing overlaps, at most one small capture per covered video, nothing allocated per frame when nothing changes.

## Documented limitations the owner wants fixed now (2026-12-17): steps s17a to s17e
Each step updates the spec first and removes the limitation from the docs where it is listed (`docs/spec/triggers.md`, `docs/roadmap.md`, module docs). They run after s16a and s16b.

### s17a. Motion paths that start by themselves start on time (bug, reproduced)
A motion path with `start_ms` on a slide without a seek bar doesn't move until something else wakes the player. Reproduced on `ab09a82c`: 60 s slide, path at 2000 ms,
`show_seekbar = false`: `next_wake_ms()` returns `Some(60000)`, so the host sleeps to the end of the slide and the object jumps there. With a seek bar it wakes every 100 ms, so
the start can be up to 100 ms late. `clock_next_wake` in `crates/logic/src/lib.rs` never looks at `obj.motion_paths`. Wake exactly at the start, then return 0 while it
runs, on the base slide, layers, masters and groups. Tests: wake at t=0 is 2000 with and without other timed objects; drive a player only by its own wake times and check that the object moves
smoothly from 2000 ms to the end; reduced motion; a layer's clock; playback speed. Check that no other timed feature is missed in the same function, and test each one.

### s17b. Web objects follow rotation and flips when published
The published web player places a web object's `<iframe>` (and its video card, thumbnail and PDF link) as an upright box. Apply the object's rotation and flips with a CSS transform around its centre,
also inside rotated groups, with entrance, exit, emphasis and motion path samples, lightbox, zoom and letterboxing. Clicks inside the page keep working (the browser maps them). The s16 cut-outs must be
worked out in the element's own rotated space. Do the same for `<video>` if it has the same gap. Pure, natively tested function for the transform string; no change for unrotated objects.

### s17c. Pictures from SVG files keep their own fonts
SVG text is drawn in Inter whatever font the file names (`crates/media/src/svg.rs`, `bundled_fonts`). Use, in order: fonts embedded in the SVG as data URIs, the course's embedded fonts, the author's installed fonts
(through the existing system font code), then Inter. No look-alike fonts (owner's rule): a missing font is reported like missing text fonts are today. Publishing must make the learner see the same picture: the used
installed fonts are embedded under the existing rules and limits, licensing checks included. Never read files or URLs named in the SVG. The raster cache key includes the fonts. Hostile
font data never panics. Unchanged SVGs without text stay byte-identical in goldens.

### s17d. Lottie animations: exact masks and embedded pictures
`crates/render/src/lottie.rs`: layer masks clip to the mask path's bounding box, and `draw_image` draws nothing. Clip to the real mask shape (add, subtract, intersect, inverted, opacity and animated paths as far as velato exposes
them; track mattes too if they are exposed), and draw embedded (data URI) raster pictures with the existing decode limits. Pictures by file name or URL are still refused and noted in a warning. Same result in canvas, preview, player, offscreen and wasm.
Keep the frame time for a typical file within 20% of today (measure before and after). If velato doesn't expose something, say which in the report instead of approximating silently.

### s17e. Run JavaScript works in the desktop player
Today the desktop player only logs "JavaScript runs in the published course". Run the code with a pure Rust engine (`boa_engine`, MIT or Unlicense; check the licence of everything it brings, and the size it adds), native player only: never in
the wasm builds or the layers below. Same `CourseCraft.getVar`, `setVar` and `jump` contract, limits and error handling as the web player (spec, "Run JavaScript"). No file, network, process or module access. Limit the run time, loop count, recursion and memory, so
endless code can't freeze or crash the player. `window`, `document` and other browser objects don't exist there: such code fails with a logged message and the learner carries on; the spec and the
action's help text say so. Share the contract's tests between both hosts where possible. The editor preview keeps its present behaviour.

## The chosen player speed stays on every slide (owner, 2026-12-17): step s16c (bug, confirmed)
At 2x, the next slide's video or audio plays at 1x while the player shows 2x. Cause: `WebBackend::new_track` (`crates/playback/src/lib.rs`) sets `playbackRate` and then calls `element.load()` for streamed files, and the browser's media load algorithm
resets `playbackRate` to `defaultPlaybackRate` (1). Confirmed in a browser; since M90 (0.12.0).

## Five player bugs from the player review (owner approved all five, 2026-12-17): steps s16d and s16e
All reproduced with a probe test. s16d: a stale end signal finishes the next slide's video or exits the course; a lightbox with a same-named video loses the base video's place.
s16e: a missing desktop video with cue points never ends and the learner is stuck; Retry plays the trimmed-off start; the old video's sound goes on under a Lottie with the same name.
