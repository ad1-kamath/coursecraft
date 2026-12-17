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
