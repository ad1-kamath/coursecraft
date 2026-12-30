# Course model (`course.json`, schema v1–v2)

## Compatibility

`course.json` is a promise to the people and agents who write it by hand or by script.

- **`schema_version`** (currently up to `2`, `SCHEMA_VERSION` in `crates/course/src/model/types.rs`) names the format. This build reads versions `1` and `2`; files saved by any older CourseCraft always open in a newer one.
- **Minimum version on save.** Saving (`Course::to_json` / `Course::to_json_compact`) computes the lowest version the course needs (`Course::required_schema_version`): a course that uses nothing CourseCraft 0.22.1 cannot read keeps writing `schema_version: 1`; a course that uses any version 2 field, variant, or automatic chart series/slice colour writes `schema_version: 2`.
- **A change that old apps cannot read raises the version.** Adding an optional field that old apps would refuse counts: structs use `deny_unknown_fields`, so unknown fields are refused rather than ignored, and typos fail loudly.
- **A file from a newer CourseCraft may not open in an older one.** The app says so in plain words (made with a newer CourseCraft, format version N, update CourseCraft to open it) and does not show a parser error. A same-version file with an unknown field is a typo, and the message names the field.
- Fields that are not required have defaults and are left out when empty or default, so saved files stay short and diff cleanly. The shipped examples under `examples/` are tested to open and validate.
- **Files of earlier builds.** Development builds before 0.22.0 wrote some things in another form. A file that does not read as it is is read again with these turned into the present form, wherever a course, a player preset, a translation file or a copied slide is read; saving writes only the present form. `tracking.rule` is `mode`; `tracking.variable` with a name is the condition that this true/false variable is true; `next_requires` of kind `media_ends` is `videos_watched`; the translations `…/chart/category/N` and `…/chart/series/N` are `…/categories/N` and `…/series/N/name`. A chart with its type in `chart` gets every field of [Charts](#charts): `labels` is `show_values` and `slice_labels`, `style` is `font`, `text_size`, `text_color`, `bold` and `italic` (a weight becomes bold from 600 up), and values missing at the end of a series are `null`. Colours that were automatic stay automatic. So that learners see what they saw, a chart with one series that is no pie gets `legend: none`; a pie without a legend, which wrote the names on its slices, gets the legend that now holds them. What the present format does not allow stays in the course and is an error in the list of issues: a word over 256 bytes, or a chart on a slide master.
- To see what changed between two versions of a course, run `coursecraft-cli diff <a> <b>` (see `docs/cli.md`).

Source of truth: `crates/course/src/model.rs`. Example: `examples/hello-course/course.json`. Unknown fields are rejected, so typos fail loudly.

```text
Course
├─ schema_version (1 or 2), id, title, slide_size {w,h}=1280×720
├─ theme?           {accent="#2F6FEB", background="#FFFFFF", text="#1F1F1F", font="Inter",
│                    player {bar="#1B1B1B", bar_text="#FFFFFF", mode=dark, colors=own (own|theme),
│                    ground?, panel?, panel_text?, accent?, radius? (0..=24), font?, theme_font=false}}
├─ variables[]      {name, value: bool|number|text, random_start?: {min, max}, empty_when_zero?: bool}
│                   (the last two for number variables only; see triggers.md › Variables)
│                   (User variables use [A-Za-z0-9_-]; read-only built-in variables
│                    like Course.Progress and Slide.ElapsedMs are computed by logic)
├─ quiz?            {passing_percent, passing_points?, attempts?, time_limit_s?, review_hide_correct?, review_only_wrong?}
├─ quizzes?         [{id, title, slide, questions[], settings}] (see Quiz options)
├─ question_defaults? {points?, penalty?, attempts?, shuffle?} (see Quiz options)
├─ tracking?        {mode="any" (any|all; omitted when any),
│                    slides_viewed?: {mode:"all"} | {mode:"at_least", count} | {mode:"percent", percent},
│                    quiz?: {slide?}, variable?: Condition} (omitted when default / triggers-only)
├─ player           {show_bar, show_nav, show_submit=false (omitted when false), show_menu, show_seekbar, show_speed, show_fullscreen (default true),
│                    show_transcript=false (notes shown as a transcript tab),
│                    show_title, show_volume, show_captions (default true),
│                    logo? (project-relative image src, shown in the strip, max 28 pt high),
│                    cover? (project-relative image src, the course image behind the web
│                            player's Play button; omitted when unset),
│                    backdrop? (project-relative image src, the picture around the slide),
│                    size=fit (fit|actual|fill; omitted when fit),
│                    layout=classic (classic|sidebar|sidebar_right|top_bar; omitted when classic),
│                    navigation=free (free|restricted|locked),
│                    next_requires={"kind":"nothing"} (nothing|timeline_ends|variable{name}|videos_watched),
│                    seekbar=free (free|locked|until_timeline_ends; omitted when free),
│                    resume=always (always|never|ask; what a returning learner finds; omitted when always),
│                    swipe_prev, swipe_next (default true; touch swipe to previous/next, omitted when true),
│                    keyboard_shortcuts=true (the player's own keys; omitted when true),
│                    phone_layout=scale (scale|column; column shows the slide as one scrolling column on a phone held
│                            upright, see "Phone layout" in triggers.md; omitted when scale),
│                    learner_settings=false (text size, contrast, motion and keys for the learner; omitted when false),
│                    caption_style? {font?, size_permille=38 (15..=150, thousandths of the displayed slide height),
│                            text_color="#FFFFFF", background_color="#000000", background_opacity=78 (0..=100),
│                            position=bottom (bottom|top)} (each field and the whole object omitted at its default;
│                            hostile values clamp or fall back to the default on load),
│                    buttons[]? {id, label, place=bar (bar|tab), steps[] {action, condition?}}
│                            (your own player buttons, at most 8; omitted when none),
│                    english_labels=false (published packages only: the built-in labels show in
│                            English, see Localisation; omitted when false)}
├─ resources[]?     {id, title, target: {kind:"url", url (http|https|mailto)} | {kind:"file", src}}
│                   (omitted when empty; a file is a project-relative path packaged under media/)
├─ glossary[]?      {id, term, definition} (omitted when empty; shown A to Z, stored in author order)
├─ menu?            {numbered=false, search=false, entries[]: {id, title?, slide?, url?, access? (free|restricted|locked),
│                   hidden=false, level=0 (0..=5)}} (omitted when unset; see Menu tree)
├─ comments[]?      {id, reply_to?, slide_id, layer_id?, x?, y?, time_ms?, reviewer?, date?, text,
│                   status="open" (open|fixed|won't fix), round=1, course_id?, course_version?}
│                   (omitted when empty; review comments, stripped from every package, kept in a review copy)
├─ text_styles[]?   {id, name, style: TextStyle, paragraphs?: Paragraph} (omitted when empty; at most 50)
├─ language?        BCP 47 tag for learner-facing text, e.g. "fr-CA" (default: en)
├─ languages[]?     {tag, name?, texts: {unit id: {source, text}}, media: {media slot: {source?, src}}, off?: [part…]}
│                   (omitted when empty; see Several languages)
├─ shown?           {tag, slides, captions} (language tags; written when a course is resolved into one language, never by
│                   the editor, and refused beside languages[]; omitted when unset; see Several languages)
├─ strings          player chrome overrides keyed by CHROME_STRINGS (omitted when empty)
├─ fonts[]?         {family, style: regular|bold|italic|bold_italic, src} (omitted when empty)
├─ background_audio? {src, volume=0.5, loop=true} (omitted when unset)
├─ start_slide?     slide id (default: first slide)
├─ editor?          {last_publish?: {standard, lms_status?="auto", output?, image_quality? (legacy)}, retired_ids?: [id…], default_shape?: DefaultShapeStyle, pack_fonts?: [src…], guides?: [{vertical?, at}], slide_guides?: {slide id: [{vertical?, at}]}} (omitted when default; guides are for the author only: `guides` show on every slide, `slide_guides` on their own slide, and go when it is deleted)
├─ build_id?        identity of the build being played (omitted when unset; authoring files do not carry it).
│                   The player sets it from a hash of the package's course.json text; a value in the file pins it.
├─ scenes[] {id, title, start_slide?}
   └─ slides[] {id, uid?, title, title_from_slide?, duration_ms=5000, background?, background_fill?, background_layers[]?, transition?, notes?, master?, hidden_placeholders?, component_copies?, hide_master_graphics?, preserve? (masters only), text_levels[]? (masters only), cursor?, revisit=auto, draw?, player?}
      ├─ objects[]      base layer, bottom → top (timing, states, entrance?, exit?, motion_paths[])
      ├─ groups[]?      {id, name?, interactive?, initial_state?="normal", focus_order?, description?} (omitted when empty)
      ├─ layers[] {id, name, duration_ms, hide_other_layers=true,   (back → front)
      │            pause_base_timeline=false, prevent_base_clicks=false,
      │            hide_base_objects=false, hidden_base_objects[]?,
      │            hide_when_timeline_ends=false,
      │            allow_seek=auto, revisit=auto,
      │            presentation=standard (standard|dialog; omitted when standard),
      │            dialog_label?, dialog_description?}
      │   ├─ objects[]
      │   ├─ groups[]?
      │   └─ triggers[]
      ├─ triggers[]     base-layer triggers
      └─ question?  {kind, prompt, choices[{id,text,correct,points=0,feedback_layer?,picture?}], points=10,
                     scoring=all_or_nothing (all_or_nothing|per_answer|partial),
                     attempts=1 (0 = unlimited), shuffle, practice=false, correct_layer?, incorrect_layer?,
                     accepted[]?, case_sensitive?, numeric_answers[{condition,value,upper?,tolerance?}]?,
                     word_bank_text?, word_bank_distractors[]?, word_bank_reuse?,
                     pairs[{id,left,right}]?}
├─ masters[]?    Slide (omitted when empty)
├─ templates[]?  Slide (omitted when empty)
└─ banks[]?      {id, title} (omitted when empty)
   └─ slides[]   Slide (every slide has a question)
```

A scene may name its start slide: `start_slide` on the scene is a slide id inside that scene, omitted when unset (the scene's first slide is then its start). Entering the scene from outside (course start, a scene jump, Next crossing the boundary) lands there, while Previous always goes to the adjacent slide and a slide-menu row always opens the slide it names — see "Start slides" in [triggers.md](triggers.md#start-slides); like the course `start_slide`, it is set or cleared by `scene.update {start_slide}` (null clears) in one undo step. Validation rejects a scene start slide that does not name a slide in the same scene. `scene.start_slide` is settable by agents and scripts through that command and appears on the scene in saved files (`"start_slide": "s2"`), while files without it load unchanged.

`editor.retired_ids` (omitted when empty, so courses that never delete a slide or scene are byte-identical) lists the ids of slides, masters, bank slides, templates and scenes the author deleted (by `slide.delete`, `scene.delete`, `master.delete`, `master.delete_unused`, `bank.remove_slide`, `bank.delete` and `template.delete`). The editor never gives a new slide or scene one of those ids (`fresh_id` for slides, masters, layouts, templates, scenes, and the outline and question-bank importers skip them), because learner bookmarks and outside references may still name the old one. An id typed in by hand (`"id"` in `slide.add`) is still accepted. Undo of a delete restores the list with the slide. Object, layer and group ids are not retired: they are only unique on their own slide, and deleting one removes every trigger that names it, whether or not the course was valid before (deleting a slide or scene likewise removes every jump, lightbox and text link to it, on every slide, layer, master and bank slide).

`editor.default_shape` (`Option<DefaultShapeStyle>`, omitted when unset) stores the course-wide default styling for newly inserted shapes (`fill`, `fill_style?`, `outline?`, `shadow?`, `glow?`, `reflection?`, `soft_edge?`, `effect_3d?`, `opacity=1.0`, `text_style?`, `autofit?`). It is authoring-only (never affects existing shapes, buttons, or text boxes, and ignored by the player/publish, though `visit_course_media` in `AllIncludingTemplates` scope tracks any `FillStyle::Picture` reference so save-pruning keeps it). Set or cleared by `course.set_default_shape`.

`editor.pack_fonts` (`BTreeSet<String>`, omitted when empty) records the `src` paths of font faces brought by a theme pack (`theme.apply_pack`). It is authoring-only and ignored by publish. When another pack is applied, faces listed here whose family is no longer used anywhere in the course (text, runs, states, masters, templates, feedback layouts, player captions, questions, named styles or theme) are removed automatically; author-embedded fonts are never listed here and are never removed. Undo restores both `fonts` and `editor.pack_fonts`.

### Review comments

`comments` (omitted when empty, so courses without comments save byte-identical) holds review comments pinned on slides, exchanged with reviewers as a review CSV (see [review-csv.md](review-csv.md)). It is authoring-only: publishing strips it from every SCORM, xAPI, cmi5, LTI and Web package, and play-time logic never reads it. The one copy that keeps it is a review copy (Publish › For review, `publish --standard review`): a single `review.html` for reviewers to open from disk, whose embedded course carries the comments from earlier rounds and never an external LRS endpoint or key.

```json
{ "id": "c1", "slide_id": "slide3", "layer_id": "layer2", "x": 120, "y": 84, "time_ms": 4500,
  "reviewer": "Sam", "date": "2026-12-21T10:30:00Z", "text": "Please fix the typo",
  "status": "open", "round": 2, "course_id": "my-course", "course_version": "3" }
```

- `id` is stable across rounds (1..=128 characters); identity is the id, never the slide number. `reply_to` names the comment this one replies to and is omitted for a top-level comment. A reply chain must not loop or name itself.
- `slide_id` is the pin's slide and `layer_id` its layer (omitted for the base slide). Pins follow slide ids: a comment whose slide was deleted is kept and validation warns `slide deleted: …` for it, instead of the comment being dropped. A `layer_id` that is no longer on its slide is likewise a warning.
- `x` and `y` are slide pixels (omitted when the comment has no position) and must be finite; `time_ms` is a timeline position in whole milliseconds (omitted when none).
- `reviewer` is a display name and `date` is ISO 8601 text kept as written and never parsed.
- `text` must be non-empty and at most 32768 bytes, with no control characters other than tab, CR and LF. A course holds at most 200000 comments (`MAX_COMMENTS`). Other caps: reviewer at most 512 bytes, date at most 128 characters, source course id at most 128 characters.
- `status` is `open` (default, omitted), `fixed`, or `won't fix`.
- `round` starts at 1 (omitted when 1). The review CSV has no round column, so an imported comment takes its parent's round when it replies to a comment already known, and round 1 otherwise; a changed comment keeps the round it already had.
- `course_id` and `course_version` say which course and version the comment was exported from (the CSV columns of the same names). They are omitted when empty.
- Comments change only through engine commands, one undo step each: `comment.add`, `comment.update`, `comment.set_status`, `comment.reply`, `comment.delete`, `comments.import_csv` (one or many CSV texts merged by comment id as one undo step; a row identical to the stored comment is unchanged, a different row replaces it only when its date is strictly newer, and the result reports new, changed, unchanged, replies, slide deleted, other course, older version and rejected rows) and `comments.export_csv` (every comment as a review CSV). An imported row counts as "other course" when its `course_id` names a different course, and as "older version" when its `course_version` reads as a dotted number below this build's schema version. Commands refuse an empty or unknown `status` (the empty-means-open rule is the CSV reader's alone). Editing a comment's text, status or replies never fails because its slide or layer was deleted; only changing its slide or layer validates the new anchor. The id-like fields, `date`, `course_id` and `course_version` are trimmed of surrounding spaces on input (and on export), matching the CSV reader, so exporting and re-importing a comment changes nothing.

## Objects

`{id, name, kind, frame {x,y,w,h}, timing {start_ms, end_ms?}, states[], initial_state="normal", state_transition_ms?, group?, former_group?, panel?, rotation?, flip_h?, flip_v?, opacity?, shadow?, glow?, locked?, editor_hidden?, button_set?, placeholder?, stretch?, place?, phone?}`

`phone` (omitted when unset) is how the object behaves in the phone layout (see "Phone layout" in triggers.md): `{hide=false, keep_with_next=false, order?}`, each omitted at its default. `hide` leaves the object out of the column, `keep_with_next` keeps it in one block with the block that follows, and `order` (1 to 999) is the place of its block in the column. It changes nothing on the whole slide. A `phone` with nothing set is not written.

`former_group` (`Option<String>`, omitted when unset) is authoring-only memory written by `object.ungroup` and consumed by `object.regroup` so surviving ungrouped members on the same slide and layer can be put back into a group. Logic, render and publish ignore it.

`button_set` (`Option<String>`, omitted when unset, at most 64 bytes) names the radio set the object belongs to; see triggers.md, Built-in states after a click. It is separate from `group`. Joining through `object.update` or `object.set_button_set` adds a theme-derived `selected` state if missing and below the state limit.

For freeform dragging, validation warns at each `drag.targets` entry that names the draggable object itself.

`stretch` (omitted when false) makes a picture or video fill its frame whatever the media's own proportions. Unset, the media is drawn aspect-fit and centred, so a frame of other proportions letterboxes it (see "Image crops"). A picture with a `crop` already fills its frame, so `stretch` changes nothing there. The editor, the native player and the web player draw it the same way; the web player's `<video>` element uses `object-fit: fill` for it and `contain` otherwise. Other kinds ignore it. The Storyline and PowerPoint importers set it on pictures and videos, because both programs stretch them to their frame.

`editor_hidden` (omitted when false) is the timeline eye: the object is left off the authoring canvas and starts `hidden` for the learner (preview and published player), whatever its `initial_state`. The eye never changes `initial_state`, so opening it gives back the author's start state. An interactive group starts `hidden` when every member has `editor_hidden`; with only some members hidden it keeps its own `initial_state`. Courses saved before 0.8.5 with a closed eye now start those objects hidden for learners.

| `kind.type` | fields |
|---|---|
| `text` | `text`, `style {font, size, color, bold, italic?, underline?, underline_style?, underline_color?, strikethrough?, baseline?, letter_spacing?, caps?, align?, valign?, wrap?, insets?, direction?, columns?, column_gap?}`, `runs? [{text, bold?, italic?, underline?, underline_style?, underline_color?, strikethrough?, baseline?, letter_spacing?, caps?, size?, color?, font?, link?, highlight?, shadow?}]`, `paragraphs? [Paragraph]`, `autofit?`, `outline? {color, width, dash?}`, `fill?` (see "Text box fill"), `point_text?` |
| `shape` | `shape` (see [Shapes](#shapes)), `fill`, `fill_style?`, `outline? {color, width, dash?}`, `text? {text, style, runs?, paragraphs?, autofit?}`, `adjust? [number]`, `reflection?`, `soft_edge?` (see "Reflection and soft edge"), `effect_3d?` (see "3-D effects") |
| `image` | `src`, `alt`, `crop?`, `outline? {color, width, dash?}`, `shape?` (a shape name such as `ellipse`; `circle` is read as an alias of `ellipse`, as the shape-reveal effect calls it, and is saved as `ellipse`), `adjust?` (see "Picture adjustments"), `reflection?`, `soft_edge?` (see "Reflection and soft edge"), `effect_3d?` (see "3-D effects"), `frame?` (see "Picture frames"), `zoomable?` (bool, omitted when false: the learner can enlarge the picture, see "Zoom picture" in `docs/spec/triggers.md`), `compression?` (`original` \| `high` \| `standard` \| `light`) |
| `audio` / `video` | `src`, `autoplay`, `captions?`, `caption_tracks[]?`, `volume?`, `trim?`, `cuts[]?`, `splits[]?` (see "Trim, cuts and splits"), `narration?` (audio only, see "Narration from text"), `compression?` (`original` \| `high` \| `standard` \| `light`), `cues[]?` (video only, see [Interactive video cues](#interactive-video-cues)), `poster?` (video only), `new_window?` (video only, bool, omitted when false: plays in a modal overlay window instead of inline, see "Video in a new window" in `docs/spec/triggers.md`), `controls?` (video only: `none` \| `on_hover` \| `always`, default `none`, omitted when `none`) |
| `lottie` | `src`, `loop?`, `autoplay?`, `speed?` |
| `web` | `source`, `trusted?`, `single_file?` (see [Web objects](#web-objects)) |
| `text_entry` | `variable`, `placeholder?`, `multiline?`, `max_chars?` (default 0 = no limit, at most 10000) |
| `slider` | `variable`, `min`, `max`, `step` (0 = continuous), `orientation?` (`horizontal` default, `vertical`), `handle_size?` (thumb diameter in slide px, default 20, omitted when default, clamped to 8..=96) |
| `dial` | `variable`, `min`, `max`, `step`, `start_angle?` (default -135), `end_angle?` (default 135) |
| `checkbox` | `variable`, `label?` |
| `radio_group` | `variable`, `options [{label, value}]` (2..=20 unique non-empty values) |
| `marker` | `title`, `body`, `runs?`, `paragraphs?`, `icon?` (`info` default, `plus`, `question`, `star`, `pin`), `color?` (theme accent default) |
| `scroll_panel` | `content_height` (slide px), `bar?` (`visible` default, `hidden`) |
| `timer` | `duration_ms` (1..=86400000, default 60000), `format?` (`mm_ss` default, `seconds`, `hidden`), `autostart?` (default true), `style` (text box style) |
| `progress_meter` | `variable`, `min`, `max`, `style?` (`bar` default, `ring`), `show_value?` (default false) |
| `button` | `label`, `fill`, `fill_style?`, `style?`, `icon?`, `outline?` (see "Button border"), `reflection?`, `soft_edge?` (see "Reflection and soft edge"), `effect_3d?` (see "3-D effects") |
| `path` | `points [{x,y}]`, `style?`, `closed?`, `fill?`, `outline {color, width, dash?}`, `start_end?`, `end_end?`, `connector?` |
| `icon` | `name`, `style?` (`filled` default, `outlined`, `round`, `sharp`), `path`, `even_odd?`, `fill?` (default `#1F1F1F`), `outline? {color, width, dash?}`, `background? {shape?, fill, outline?, padding?}` (see [Icons](#icons)) |
| `table` | `columns [number]`, `rows [{height, cells [{text, style?, runs?, paragraphs?, fill?, row_span?, col_span?, valign?, borders?, margins?}]}]`, `borders?`, `header_row?`, `plain_header?`, `total_row?`, `first_column?`, `last_column?`, `banded_rows?`, `banded_columns?`, `style?` |
| `chart` | `chart_kind` (`column`, `column_stacked`, `bar`, `bar_stacked`, `line`, `pie`, `doughnut`), `title?`, `categories [string]`, `series [{name, values [number\|null], color?, point_colors?}]`, `legend?` (`bottom` default, `top`, `left`, `right`, `none`), `category_axis_title?`, `value_axis_title?`, `show_values?`, `slice_labels?` (`none`, `value`, `percent`, `value_percent`), `patterns?`, `number_format?` (`auto` default, `integer`, `decimal`, `percent`), `prefix?`, `suffix?`, `min?`, `max?`, `font?`, `text_size?`, `bold?`, `italic?`, `text_color?`, `background?` (see [Charts](#charts)) |
| `hotspot` | `shape?` (`rect` default, `oval`, `freeform`), `points? [{x,y}]` (`0..=1` fractions, `freeform` only), `label?` (accessible name) (see [Hotspots](#hotspots)) |

`style.direction` is `horizontal` (the default, omitted), `vertical` (all text turned 90° clockwise), `vertical270` or `stacked`: upright letters one under the other, each paragraph in its own column, columns from left to right. With `wrap`, a column higher than the box goes on in the next one. As for turned text, `align` places the letters along their own direction (`left` at the top, `right` at the bottom) and `valign` across it (`top` at the left edge, `bottom` at the right). Bullets, indents, tab stops and `columns` do not apply to stacked text, and a box with `autofit: grow` keeps its size. Stacked text shows its first 4,000 letters; validation warns about more.

Colours are `#RRGGBB` or `#RRGGBBAA`. `style.font`, a run's `font` and `theme.font` name `Inter` (the legacy `Open Sans` also means Inter) or any family in `course.fonts`; an unknown name falls back to Inter and validation reports a warning. Bold or heavier text in an installed core family (Arial and Helvetica, Times New Roman, Courier New; not one of `course.fonts`) that has only lighter faces on the machine draws with an installed metric-compatible family's bold (Liberation Sans or Arimo, Liberation Serif or Tinos, Liberation Mono or Cousine); any other family with one face draws its bold text with that face. A family the machine lacks entirely draws with an installed family that has the same letter widths when there is one (`Go Noto Current`, `Go Noto Kurrent` and `Go Noto Universal` → Noto Sans), at any weight, so its lines break as authored; otherwise Inter. `style.weight` is the font weight, `100..=900` in steps of 100 (`300` Light, `400` Regular, `700` Bold, `900` Black); other numbers are rounded to the nearest step when read, and it is omitted when unset. Unset, text draws at `700` when `style.bold`, else `400`. A run's `weight` overrides the style's; a run that sets `bold` without a `weight` keeps the style's weight only when it agrees (a Light style made bold draws Bold). `text.style_range {weight}` also sets `bold` (true from 600) unless `bold` is given, and Bold in the editor clears a chosen weight. `style.italic`, `style.underline` and `style.strikethrough` default to false and are omitted when false. `style.underline_style` (`single`, `double`, `dotted`, `dashed`, `thick`, `wavy`; `None` means `single` when `underline` is true) and `style.underline_color` (`#RRGGBB`/`#RRGGBBAA`; `None` uses the text colour) are omitted when unset. `style.caps` (`none` default omitted, `all_caps`, `small_caps`) applies display-only capitalization without changing the stored text. `style.columns` (`1..=3`, default `1` omitted) flows text into multiple columns separated by `style.column_gap` (`0..=500` slide px; `None` defaults to `24` px when `columns > 1`). Italic text in a family with no italic face draws the upright face slanted. `style.baseline` is `normal` (default, omitted), `superscript` or `subscript`; those draw at 65% size, raised or lowered. `style.letter_spacing` is extra space after each letter in slide px (not points), default 0 (omitted), repaired to 0 when not finite and clamped to -5..=50. A run may override each of the three; omitted overrides inherit the style. A run may also set `highlight` (a colour drawn as a filled box behind its letters, one box per line) and `shadow` (`true` draws the letters again behind them, moved by 1.5% of the font size and at least 1 px, in black at 45% of the run's opacity). Both are omitted when unset; there is no style-level default, so `shadow: false` and no highlight collapse back to the plain run. An invalid `highlight` colour is a validation error. `style.align` defaults to `left` (`left`, `center`, `right`) and `style.valign` defaults to `top` (`top`, `middle`, `bottom`), omitted when default. Text taller than its box (after insets) spills past the bottom when `top`, evenly above and below when `middle`, and past the bottom when `bottom`. Media `src` (such as `Image.src`) is a relative path under the project's `media/` folder, and the editor stores imported files there. Files inside `.ccraft` projects and published packages keep their unencoded names; when the published web player builds a relative URL for an asset or file resource, each `/`-separated path segment is percent-encoded per RFC 3986 (`A–Z a–z 0–9 - . _ ~` and `/` kept, other UTF-8 bytes encoded as uppercase `%XX`).

The editor stores a picked face as a family and a numeric weight, for example
`"font": "Montserrat", "weight": 800`. When a legacy combined name such as
`Montserrat ExtraBold` has no matching family of its own, the renderer can resolve it
through the base family and the weight suffix.

`point_text` on `text` objects (and state-extra `text` items) is an optional boolean (default `false`, omitted when `false`). A point-text box uses `style.wrap: false` and `autofit: none`, auto-fits its frame width and height to its content on text or style edits, and converts to fixed-width area text (`point_text: false`) when wrap is turned on or its width is resized.

`button` labels are drawn at 20 px Inter in either white (`#FFFFFF`) or dark ink (`#1F1F1F`), whichever gives the higher WCAG contrast ratio against the effective button fill (composited over the slide background when translucent, or white if the background is unknown). A button may also carry `style?` (`TextStyle`, omitted when unset so unstyled buttons save byte-identically). The first formatting edit materialises a `TextStyle` matching that default look (with the automatic contrast colour computed over the slide background), after which the colour is author-controlled until `text.clear_formatting` clears `style` back to `None`. `style` is shared by all button states.

```json
{ "type": "button", "label": "Continue", "fill": "#2F6FEB", "style": { "font": "Inter", "size": 20, "color": "#FFFFFF", "bold": true, "align": "center", "valign": "middle" } }
```

A state `src` is trimmed of leading and trailing spaces everywhere it is read (drawing, publishing, save, the media list); a blank one is the same as none. Saving a course writes only the media the course references (objects, masters, templates, banks, states, resources, fonts, background audio, the player logo and cover, slide cursor pictures, and web folders); other files are not written. `verify_project_report` reports referenced media missing from a `.ccraft` as `VerifyReport.missing_media`; `verify_project` does not check it, so a save never fails for it.

A word-timed transcript may sit beside an audio or video file as a sidecar named `<media_src>.transcript.json` (for example `narration.wav.transcript.json`) in the same `media/` folder. It is never inside `course.json` and is never included in a published package; saving (editor, control/MCP, and `.ccraft` / `.ccraft-folder` projects) keeps an existing sidecar beside its audio/video file, loading reads an existing sibling sidecar, and a missing sidecar is optional and never reported as missing media (`coursecraft_course::transcript_sidecar_keys`). The sidecar is pretty JSON with 2-space indent and a trailing newline:

```json
{
  "schema_version": 1,
  "model": "whisper-small-en",
  "aligner": "wav2vec2-base-960h",
  "language": "en",
  "duration_ms": 12480,
  "words": [
    { "text": "Welcome", "start_ms": 120, "end_ms": 540, "confidence": 0.96 }
  ]
}
```

`schema_version` must be `1`. `model` may be empty, `language` is omitted when empty, `aligner` is omitted when unset, and each word's `confidence` is omitted when unknown. Parsing caps apply: at most 4 MiB (`MAX_TRANSCRIPT_BYTES`), at most 100000 words (`MAX_TRANSCRIPT_WORDS`), and each word is trimmed and truncated to at most 128 characters (`MAX_WORD_CHARS`); blank words are dropped, a non-finite `confidence` is dropped and a finite one is clamped to `0.0..=1.0`, `end_ms` is clamped to at least `start_ms`, and words are sorted stably by `start_ms`. The writer rejects transcripts exceeding the byte or word caps, or an unsupported schema version. Templates and clipboard pastes keep the recording and optional sidecar together, and Media Library protects sidecars of referenced recordings. Helpers in `coursecraft-course` (`sentence_spans`, `words_to_webvtt_cues`, and the fuzzy `plan_sync` matcher) derive sentence spans, caption cues, and narration-sync proposals from these words; sync results are applied through the `slide.sync_to_transcript` engine command (see `docs/cli.md`).

Audio and video may set `captions` to a WebVTT file path relative to `media/` (the editor converts an imported SRT file to WebVTT first), for example `"captions": "intro.vtt"`. The path follows the same safe-relative-path rule as `src` and must end in `.vtt` (case-insensitive); validation rejects anything else and names the object. The field is omitted when unset, so existing courses stay byte-identical. Captions are presentational: they are never part of `coursecraft-logic` state and never send inputs.

`caption_tracks` holds the same clip's captions in further languages: `{"src": "intro-it.vtt", "language": "it", "name": "Italiano"}`. `src` follows the rules of `captions`; `language` is a language tag, each at most once per clip and never the course's own, which is that of `captions` (`object.set_captions` and `object.update` refuse to add one; in a file, or on an object pasted from another course, it is a validation warning); `name` (at most 60 characters, omitted when empty) is what the learner reads in the player, and without it the player writes the language's own name. A clip has at most 15 (`MAX_CAPTION_TRACKS`), and the field is omitted when empty. `captions` stays the clip's first file, in the course's language. When the file of the language a learner chose cannot be read, the player shows the clip's first one. `object.set_captions {slide, object, captions, language?, name?}` sets the first file, or with `language` the file of that language (`captions: null` takes it away).

### Narration from text

A sound made from text keeps what it was made from in `narration`, so that it can be made again: `{"text": "Good morning.", "engine": "kokoro", "voice": "af_heart", "voice_name": "Heart", "speed": 1.1, "from_notes": true}`. `engine` is `ai_provider`, `eleven_labs`, `this_computer` or `kokoro`; `voice` is that engine's id of the voice and `voice_name` what the editor calls it (both omitted when empty, at most 200 characters); `speed` is finite in `0.25..=4.0` and omitted when 1; `text` has at most 100,000 characters. The field is omitted when the sound was not made from text.

With `from_notes` the words were the notes of the slide. The narration is **out of date** when those notes are not empty and no longer say `text` (space at both ends is ignored). A narration of typed words never is. Nothing in the player uses the field, and publishing leaves it out. Giving the sound another file with `object.set_media` removes it; `media.apply_edits`, which edits the same recording, keeps it. The words are not part of a translation file: they say what the recording says, so a translated course shows its narration as out of date.

### Trim, cuts and splits

Audio and video objects may carry `volume`, `trim`, `cuts` and `splits`; all are omitted from JSON when default, so existing courses stay byte-identical:

```json
{ "type": "audio", "src": "narration.wav", "volume": 0.8, "trim": { "start_ms": 2000, "end_ms": 9500 } }
```

- `volume` is a finite number in `0.0..=1.0`, default `1.0`. An absent value means full volume. A non-finite or out-of-range value is a validation error, not repaired.
- `trim` has `start_ms` and an optional `end_ms`, both at most 86400000 (24 hours). `end_ms` is omitted for "to the end of the file"; when present it must be greater than `start_ms`.
- Trim times are in file time. A trimmed object starts at `start_ms`; the host sees `media_seek { object, ms: start_ms }` after the runtime's `media { Play }`, and playback ends when the host reports `media_time` at or past `end_ms`. Cue points also stay in file time. See [triggers.md](triggers.md#media).
- Two clocks describe a clip. *File time* is a position in the original media file. *Clip time* is the position the learner hears and sees: the trim start is 0 and removed parts take no time. `trim`, `cuts`, `splits` and cue points are stored in file time; conversions between the clocks go through `ClipMap` in `coursecraft-course`, the one time map built from the trim, the cuts and the file length.
- `cuts` is a list of removed parts, each `{ "start_ms", "end_ms" }` in file time, half-open `[start_ms, end_ms)`: a position exactly at a cut's start is removed, and a position exactly at its end is kept. Cuts are sorted by start on load; nothing is merged or dropped there. At most 64 cuts (`MAX_MEDIA_CUTS`); every cut and every kept part it leaves is at least 100 ms (`MIN_MEDIA_CUT_MS`, `MIN_MEDIA_KEPT_MS`); every time is at most 86400000 ms (`MAX_TRIM_MS`). Cuts may not overlap, at least one kept part must remain inside the trim window, a cue point inside a removed part warns and names the cue (it does not fire while that part is removed), and a cut wholly outside the trim window warns. `ClipMap` itself tolerates any input: it clamps to the trim window and the file length, sorts and merges overlapping or touching cuts, and ignores empty ones; a cut touching the trim start or end moves the effective start or end. The `media.cut` and `media.set_cut` commands store only the part of a range inside the trim window, refuse it when that effective part is under 100 ms, and keep stored cuts sorted and merged when they touch; `media.set_cut`'s index counts these effective removed parts. `media.set_trim` never changes stored cuts, so moving the trim in and out brings the same cuts back; a trim move may leave a remainder under 100 ms effective inside the window, which still removes that remainder. Restoring a removed part up to a trim edge restores the hidden rest of its stored cut outside the window too.
- `splits` is a list of author split points in file time, at most 64 (`MAX_MEDIA_SPLITS`), sorted on load. Splits never affect playback and are not published; they exist so that Split at playhead is saved and undoable.
- A video cue point's `at_ms` is in file time, so it is never compared with a slide or layer timeline length directly. Validation, the cue commands and the cue editors compare its *clip time* (through the object's `ClipMap`) with the timeline length and name the clip time in any message. A cue inside a removed part gets only the removed-part warning, and a cue outside the trim window warns by name that it can never fire; neither is an error and neither blocks publishing. A clip with no trim and no cuts compares in file time exactly as before.
- `fade_in_ms` and `fade_out_ms` (audio and video, `0..=86400000` ms, default `0`, omitted when `0`, clamped on load) are non-destructive linear volume fades over the start and end of the kept clip. When `fade_in_ms + fade_out_ms` exceeds the kept clip duration, the runtime scales both proportionally so they fit without clipping.
- `rate` (audio and video, `0.5..=2`, default `1`, omitted when `1`, clamped on load) is the author's playback speed. It is part of clip time: at `2` the clip's bar, its fades and its length are half as long, while trim, cuts, cue points and captions stay in file time. The learner's own playback speed multiplies it.
- `loop` (`bool`, audio and video, default `false`, omitted when `false`) restarts playback at `trim.start_ms` when the kept clip ends instead of stopping or firing `media_ends`.
- `object.set_media` takes `{slide, object, src?, file_duration_ms?, volume?, trim?, compression?, new_window?, controls?, fade_in_ms?, fade_out_ms?, loop?, rate?, autoplay?}` and is one undo step. `rate` moves the end of a bar that ended with the clip, when the clip's length is known or `file_duration_ms` is passed. `src` replaces the clip's file: cuts, split points and trim from the old file are cleared, while cue points, captions and poster are kept; the result reports `kept_cues` and, when `file_duration_ms` (the new file's length) is passed, `cues_past_end` for the cue points past its end. `object.update` reports the same two counts when its `kind` replaces the file and `file_duration_ms` is passed. Absent fields keep their value, `trim: null` clears trim, `compression: null` or `"course"` resets compression to the course's output quality setting (`"original"`, `"high"`, `"standard"`, or `"light"` overrides it for this clip or picture), `new_window` (`bool`, video only; refused on audio) sets whether the video plays in a modal overlay window, `controls` (`"none"`, `"on_hover"`, or `"always"`, video only; refused on audio and image) sets the learner playback bar visibility, and `loop` (`bool`) sets whether the sound or video starts again at its end. On `image` objects, only `compression` is supported (audio/video options are refused); it refuses other object kinds.

### Media edits

Destructive audio and video editing takes a list of `MediaEdit` operations (`op`-tagged JSON, unknown fields rejected) and writes a new asset while keeping the original in the store so undo restores it:

- `{"op": "keep_range", "start_ms", "end_ms"}`: trim to `[start_ms, end_ms)`.
- `{"op": "cut_range", "start_ms", "end_ms"}`: delete `[start_ms, end_ms)` and splice the remainder (cannot delete the whole clip).
- `{"op": "insert_silence", "at_ms", "duration_ms"}`: insert silence at `at_ms` (audio only; `1..=300000` ms, up to 5 minutes per op).
- `{"op": "fade_in", "start_ms", "end_ms"}` / `{"op": "fade_out", "start_ms", "end_ms"}`: linear gain ramp (`0.0 -> 1.0` or `1.0 -> 0.0`) across `[start_ms, end_ms)`.
- `{"op": "volume", "start_ms"?, "end_ms"?, "gain"}`: multiply amplitude by finite linear `gain` (`0.0..=4.0`), either across the whole clip (both times omitted) or over `[start_ms, end_ms)`.
- `{"op": "crop", "rect": {x, y, w, h}}`: normalised `0.0..=1.0` crop window (`w > 0`, `h > 0`, `x + w <= 1`, `y + h <= 1`; video only).

Caps (`coursecraft-course`): at most 64 operations per request (`MAX_MEDIA_EDITS`), maximum clip duration 60 minutes (`MAX_MEDIA_EDIT_DURATION_MS = 3_600_000` ms), maximum inserted silence 5 minutes (`MAX_SILENCE_MS = 300_000` ms), and maximum gain `4.0` (`MAX_GAIN`). Sequential ranges are validated against the running clip duration as each `keep_range`, `cut_range`, and `insert_silence` transforms it.

`media.apply_edits` applies the edit list to the clip's file and clears its trim, removed parts and split points; the edit list is the truth about the new file, so the clip's cue points move through the same edit list (`EditTimeMap` in `coursecraft-course`), whatever the old trim and removed parts were. A cue point inside a part the edits remove is deleted and counted in the result (`removed_cues`), and triggers naming it are removed in the same undo step, as when an author deletes that cue. An optional `captions` asset (a new file the caller retimed through the same edits) is attached in the same step; without it, a captioned clip whose edits move times gets a `warning` result field saying the captions still have the old times. The audio and video editors always pass retimed captions (and a retimed transcript sidecar beside the new file) when the clip has them, never overwriting the original caption file. `caption_tracks` (a list of files, one for each further language, in order) does the same for the captions in other languages. When a replaced file's bytes change under the same name, `media.fit_to_file {src, file_duration_ms}` refits every clip using that file (slides, layers, masters and banks): a removed part wholly past the new end is dropped, one crossing it is shortened, the trim clamps, and when nothing would be left the clip's trim and removed parts are cleared; split points past the end or inside a remaining removed part go too. When nothing needs changing it records no undo step.

### Background audio

A course may carry one track that plays across every slide:

```json
{ "background_audio": { "src": "music.mp3", "volume": 0.35, "loop": false } }
```

- `src` is a non-empty relative path under `media/` following the same safe-relative-path rule as every other media source.
- `volume` is a finite number in `0.0..=1.0`, default `0.5`. `loop` defaults to `true`. Both are omitted from JSON when default, so a course without background audio serializes unchanged.
- `duck_to` (`0.0..=1.0`, omitted when unset) is the share of that volume left while a sound or a video with sound plays on the slide; without it the track stays as loud. `course.set_background_audio` `{duck_to: null}` clears it.
- The runtime addresses it with the reserved media object id `Course.BackgroundAudio`. The dot keeps it apart from every valid user object id; `play_media`, `pause_media`, `toggle_media`, `stop_media` and `media_ends` accept it only when the course has background audio. See [triggers.md](triggers.md#background-audio).
- The player resolves the reserved id to this file and its volume; publishing packages the file like any other media reference.

### Lottie animations

A `lottie` object plays a `.json` or `.lottie` file under `media/` through the shared media runtime. `loop` defaults to `true`, `autoplay` to `true`, and `speed` to `1`; all three are omitted from JSON when default, so existing courses stay byte-identical.

- `speed` is finite and clamped into `0.1..=4` when a file loads and when `object.set_lottie` stores it. The runtime's media clock advances in real time (`tick` ms, unscaled); the renderer multiplies that clock by `speed` to find the animation frame.
- Triggers `play_media`, `pause_media`, `toggle_media` and `stop_media` act on a Lottie object exactly as they do on audio and video. An `autoplay` animation starts when its timeline reaches `timing.start_ms`. `media_ends` fires at the end of a non-looping run; a looping animation never ends.
- Playback position belongs to `coursecraft-logic` (`PlayerState.media_clocks`), is runtime-only, and is never encoded in `suspend_data`. A paused animation keeps its position; a stopped one forgets it and shows frame 0 again.
- The animation is fitted into the object frame preserving its aspect ratio, then rotated, flipped and faded like any object. The canvas, thumbnails and static renders show frame 0; preview and the player follow the media clock, and offscreen player mode advances it with `--at-ms`.
- A `.lottie` file is a zip containing `animations/*.json` and `manifest.json`; the first animation entry is used. Images embedded in the animation are not drawn in this step.
- Hostile-input limits: the file is at most 10 MiB, JSON depth and element count are bounded before parsing, the composition is at most 4096×4096, at most 240 fps and 100,000 frames, and at most 5,000 layers. A file that fails shows a placeholder with the reason; it never crashes.
- Parsed compositions are cached per `src`. A file is refused with a message when precompositions and repeaters would draw more than 500,000 shapes in one frame (repeaters in one group multiply, so four 256-copy repeaters are refused). Rendering stops with a warning when one frame would exceed 120,000 triangles. Fills use the shape code's even-odd triangulator (non-zero is emulated by dropping same-winding nested contours); Lottie masks clip to the mask path's bounding box.
- The editor's Insert ▸ Media menu accepts `.json` and `.lottie`, sizes the new object from the composition and shows Loop, Autoplay and Speed in the inspector. `object.set_lottie` takes `{slide, object|objects, loop?, autoplay?, speed?}` and is one undo step.

### Icons

An `icon` object is a vector glyph from CourseCraft's bundled icon library: Google's Material Design icons (Apache License 2.0, `crates/icons`, about 2,170 icons in 18 categories, each in up to four styles: `filled`, `outlined`, `round` and `sharp`). The object stores its own SVG path data, so the player, exports and every older or newer editor draw it without the library.

- `name` is the library name (`arrow_forward`): 1..=64 characters of `a-z`, `0-9` and `_`. It is what `icon.set` uses to change the style or swap the glyph; drawing never reads it.
- `path` is SVG path data in a 24×24 box (commands `M L H V C S Q T A Z`, upper and lower case, and numbers), at most 64 KiB. Validation rejects any other character. Path data that fails to parse draws only the background and never crashes.
- `even_odd` fills with the even-odd rule; otherwise non-zero. Omitted when false.
- `fill` is the glyph colour (`#1F1F1F` when omitted on load). `outline` strokes the glyph's edges in slide pixels, like a shape outline (`0..=50`).
- `background` draws a shape behind the glyph: `shape` is `circle` (default; a circle of the frame's shorter side, centred), `square` (the frame) or `rounded` (the frame with corners of 20% of the shorter side). `fill` is required, `outline` is optional, and `padding` (default 0.2, `0..=0.4`) insets the glyph by that fraction of the shorter side.
- The 24×24 box is fitted into the frame (inset by the background padding) preserving its aspect ratio and centred. Rotation, flips, opacity, shadow, glow, states, animations and triggers apply as to any visual object. An icon may be an interactive group member.
- Commands: `icon.insert {slide, layer?, name, style?, fill?, frame?, id?}` looks the icon up in the library and adds it (96×96 at the slide centre when `frame` is omitted), selecting the requested style or, when the icon lacks it, the first style it has; `icon.set {slide, object|objects, name?, style?, fill?, outline?: Outline|null, background?: IconBackground|null}` changes glyph, style and colours in one undo step (a name or style the library lacks is an error); `icon.search {query?, category?, limit?}` lists matching library icons and their styles without changing the course. Size, rotation, flips and opacity use `object.set_frame`, `object.set_rotation`, `object.flip` and `object.set_opacity`.

### Button border

A `button` may carry `outline` (omitted when unset, so existing courses save unchanged): the same `{color, width, dash?, dash_pattern?, join?, miter_limit?, cap?, gradient?}` as a shape outline, with the same checks (a `#RRGGBB` or `#RRGGBBAA` colour, `width` finite within `0..=50`). It is drawn along the button's rounded edge, over the fill and under the label and icon, and is clipped, rotated and faded with the button. A state may set its own `outline`, or `clear_outline: true` to hide the base one, exactly as for a shape (see "Outline" in `docs/spec/triggers.md`); `hover` and `down` do the same while the pointer is over or pressing the button, and a `disabled` or `hidden` button ignores them. A zero width draws nothing. The published web player, the desktop player and the editor share one painter, so all three draw it the same way. Commands: `button.set_outline {slide, object | objects, outline: Outline|null}` for the base border (every object must be a button; a repeat that changes nothing leaves no undo step) and `object.patch_state {outline, clear_outline}` for a state's.

### Button icons

A `button` may carry `icon` (omitted when unset, so existing courses save unchanged): a library icon drawn with the label or alone.

```json
{ "type": "button", "label": "Next", "icon": { "name": "arrow_forward", "path": "M12 4l-1.41 1.41L16.17 11H4v2h12.17l-5.58 5.59L12 20l8-8z", "position": "right", "color": "#FFFFFF" } }
```

- `name`, `style?` (omitted when `filled`), `path` and `even_odd?` are the same as an `icon` object and are capped the same way: `name` is 1..=64 characters of `a-z`, `0-9` and `_`, `path` is at most 64 KiB of SVG path commands and numbers. The button keeps its own path data, so the player draws it without the icon library.
- `position` is `left` (default, omitted), `right`, `top` or `only`. Left and right put the icon in a slot at that edge and centre the label in the rest; top puts it above the label; `only` draws the icon alone, centred, at 60% of the button's shorter side. A button whose label is empty also draws just the icon. The label stays the button's accessible name in every position, so validation warns when an icon-only button has an empty label.
- `color` is the icon's colour, omitted when it follows the label: the first label run's colour, else the button style's colour, else the automatic contrast ink over the fill. Invalid colours are errors.
- Button states (hover, down, disabled, custom) restyle the label and fill but never the icon: it keeps its position and colour in every state, and a disabled button dims it with the rest of the button. Flips move the icon and never mirror it, like the label.
- Command: `button.set_icon {slide, object | objects, icon?: null, name?, style?, position?, color?: color|null}`. A name is needed to add a first icon; `icon: null` removes it; a repeat that changes nothing leaves no undo step.

### Interactive video cues

A `video` object may carry cue points, omitted when empty so existing courses save unchanged:

```json
{ "type": "video", "src": "intro.mp4", "cues": [
  { "id": "cue1", "at_ms": 4000, "name": "Pause for a question", "pause": true }
] }
```

- `at_ms` is milliseconds from the start of the video. It is finite, at least 0, and within the video's known duration when that duration is known (the owning slide or layer duration, the only duration in the model). Cues are stably sorted by `at_ms` on load; a non-finite or negative time is repaired to 0.
- `id` is 1-128 characters of `[A-Za-z0-9_-]` and unique within the object, and `name` is non-empty. At most 200 cues are allowed. `pause` is omitted when false. A pausing cue stops playback and holds the video until a trigger resumes it.
- The event `cue_reached { object, cue }` fires when playback crosses the cue going forward. See [triggers.md](triggers.md#interactive-video-cues) for the runtime rules.
- `video.add_cue`, `video.set_cue`, `video.remove_cue` and `video.add_question_cue` edit cues in one undo step. Deleting a cue also deletes every `cue_reached` trigger naming it in the same undo step. `video.add_question_cue` creates a pausing cue, a layer containing a question layout and the triggers that show the layer and resume the video. The layer hides the base objects, because the video element draws above the slide and would otherwise cover the question.

### Web objects

A `web` object shows a page in the published course. It has one of two sources, tagged like other enums:

```json
{ "type": "web", "source": { "type": "url", "url": "https://example.com/lesson" } }
{ "type": "web", "source": { "type": "folder", "path": "web/site", "entry": "index.html" }, "trusted": true }
```

`trusted` is an optional boolean (default `false`, omitted when `false`) that applies only to folder sources.

`single_file` is an optional boolean (default `false`, omitted when `false`) that **publish** writes and the editor never sets: it is `true` on a folder source whose `entry` ends in `.pdf` and whose published folder holds that one file and nothing else. The player drops the iframe sandbox only for such a lone PDF.

- A URL source must start with `https://` and name a non-empty host. `http://`, missing hosts, user info and whitespace are validation errors. `object.add`, `object.set_web_source`, and the editor accept pasted `<iframe … src="…">` embed code (`&amp;` decoded) and rewrite YouTube (`watch`, `youtu.be`, `shorts` with `t=`/`start=`), Vimeo, and Google Drive/Docs/Sheets/Slides links to their clean `https://` embed/preview URLs.
- A folder source is a directory copied into the project's `media/` folder as `web/<name>/`. `path` is relative to `media/` and must be a safe path under `web/`; `entry` is a safe relative file inside it and defaults to `index.html` (omitted from JSON when default). Absolute paths, `..`, backslashes and empty segments are rejected. A folder is limited to 500 files and 100 MiB; the copy step enforces both caps and skips hidden files and symlinks, and validation rejects a missing or unsafe entry.
- The editor copies a chosen folder or single HTML file into media with those caps and inserts the object through `object.add`. Picking a single HTML file copies its containing folder (or just the HTML file and the local files it references by relative `src`/`href` when the folder exceeds the caps) and sets `entry` to the chosen filename. Picking a folder with no `index.html` uses its sole top-level `.html`/`.htm` file as `entry`, or asks the author to choose when several exist. `object.set_web_source` takes `{slide, object|objects, source}` and is one undo step; changing a folder path or switching to a URL resets `trusted` to `false`. `object.set_web_trusted` takes `{slide, object|objects, trusted}` and is one undo step.
- On the authoring canvas, thumbnails, desktop player, preview and offscreen renders the object is a placeholder card showing a globe, the URL site name or entry filename and "Plays only in the published course"; pages are never fetched for that preview. Only the published web player draws a real `<iframe>`.
- Folder sources default to a locked-down iframe sandbox (`allow-scripts allow-forms allow-popups`, without `allow-same-origin`). Folder sources with `trusted: true` and URL sources use `allow-scripts allow-same-origin allow-forms allow-popups`. A local folder source whose `entry` ends in `.pdf` (case-insensitive) **and** whose published folder holds only that file (`single_file: true`, written by publish) omits the `sandbox` attribute on its `<iframe>` (keeping `referrerpolicy="no-referrer"`, `loading="lazy"`, and its accessible `title`) because HTML's `sandbox` attribute unconditionally disables browser plugins (there is no `allow-plugins` token) and causes Chrome and Edge to block their built-in PDF viewer even with `allow-same-origin`; remote `https://` URLs still keep their sandbox, and so does a PDF with other files in its folder (it is shown locked down and may not display in Chrome or Edge; the Publish window lists such PDFs with the note "This PDF's folder has other files; the PDF is shown locked down and may not display in Chrome or Edge"). Choose PDF file… copies the PDF into a folder of its own, so it is a lone PDF. Mobile Safari shows only the first page of an embedded PDF inside an iframe, so the published web player places a small `"Open PDF"` link directly under a PDF frame that opens the PDF in a new tab. URL iframes also carry `allow="fullscreen; autoplay; encrypted-media; picture-in-picture"` and `allowfullscreen`. Every iframe uses `loading="lazy"` and `referrerpolicy="no-referrer"`, except the exact video hosts YouTube (`youtube.com`, `youtube-nocookie.com`) and Vimeo (`vimeo.com`, `player.vimeo.com`), which use `strict-origin-when-cross-origin` (see triggers.md, Video embeds); the iframe, and takes its accessible title from the object's name. Folder content loads from `media/web/<name>/<entry>` relative to the player, with each `/`-separated path segment percent-encoded per RFC 3986 (while files inside `.ccraft` projects and published packages keep their unencoded names). Like the web video element it is positioned over the object's frame and hidden off-slide, while hidden, or during a transition. Object rotation and flips are ignored for the iframe; an iframe (and a web video element) that is not wholly inside its scroll panel's viewport hides, and the canvas shows its clipped poster instead; the frame still follows scroll, zoom and letterboxing.
- Publishing copies every file in the folder, keeps its relative path (`media/web/<name>/...`), includes those files in the manifest, and blocks with a missing-media error when the entry or folder is absent. `.ccraft` save keeps the whole folder, not just the entry, and the whole folder survives undo.

### Input objects

An input object writes a learner's change into a course variable. Every input names one variable, and the variable's type fixes what the input may write:

| Kind | Variable type | Writes |
|---|---|---|
| `text_entry { variable, placeholder?, multiline?, max_chars? }` | text | the typed text, truncated to `max_chars` characters when non-zero |
| `slider { variable, min, max, step?, orientation?, handle_size? }` | number | the chosen number, clamped to `min..=max` and snapped to `step` from `min` |
| `dial { variable, min, max, step?, start_angle?, end_angle? }` | number | the same, chosen by the pointer angle |
| `checkbox { variable, label? }` | true/false | the checked state |
| `radio_group { variable, options }` | text | the selected option's `value` |

- `placeholder`, `multiline`, `max_chars`, and all numeric fields are omitted when default. `step` of zero means continuous. `orientation` is `horizontal` (default) or `vertical`; vertical sliders put `min` at the bottom. A slider's optional `handle_size` is the thumb diameter in slide pixels, default `20`, omitted when default, and clamped to `8..=96` when loaded (overflow saturates, NaN defaults to 20). Validation warns when loading adjusted the size. `object.add`, `object.update` and `object.set_input` refuse overflow and clamp finite values. The track and stops keep their layout.
- Dial angles are clockwise degrees from 12 o'clock. They must be finite, within `-360..=360`, and `start_angle < end_angle`. Defaults are -135 and 135. Non-finite loaded angles become their defaults; non-finite `min`/`max`/`step` become 0, 100 and 0.
- `min` and `max` are finite and `min < max`; `step` is finite and at least zero. A text entry's `max_chars` is at most 10000. A radio group has 2 to 20 options whose values are non-empty and unique.
- A missing variable, or one of the wrong kind, is a validation error. `disabled` is the built-in state: a disabled input ignores changes and draws dimmed.
- The input's displayed value is read from its variable every frame, so a `set_variable` action or a `%var%` reference moves a slider, checks a box or changes the text. The authoring canvas shows the variable's default value and is not interactive.
- Text entry commits on Enter (single-line) or when focus leaves. Slider and dial commit continuously while dragging and on arrow keys; checkbox on click or Space; radio on click or arrows within the group.
- `object.set_input {"slide", "object"|"objects", "patch"}` edits the kind's own fields in one undo step. The inspector also offers a variable picker filtered to the right kind, with "New variable…" creating one in the same batch. See [triggers.md](triggers.md#input-objects).

### Draggable objects

Any non-question object may carry `drag`, omitted when unset, so existing courses stay byte-identical:

```json
{ "targets": ["bin-paper", "bin-glass"], "snap": true, "return_on_miss": true }
```

| field | meaning |
|---|---|
| `targets` | Object ids on the same slide the object may be dropped on. Empty means every drop is a miss. Omitted when empty. |
| `snap` | Centre the object on the target it hits. Default true, omitted when true. |
| `return_on_miss` | Put the object back where it was before the drag when no target is hit. Default true, omitted when true. |

Validation rejects a target id that is not on the slide, and a `drag` spec on a question widget (the hotspot image, a drag item or a drop target). `object.set_drag {"slide", "object"|"objects", "drag": DragSpec|null}` sets or clears it in one undo step. A target object may define the built-in `"drag_over"` state to respond while a draggable object is held over it. Runtime rules are in [triggers.md](triggers.md#draggable-objects).

### Markers

A `marker` is a round dot in `color` (the theme accent when omitted) carrying a small icon. Its `title` and `body` use the same rich-text model as a text box: `body`, optional `runs` and optional `paragraphs`. `icon` is `info` (default), `plus`, `question`, `star` or `pin`, and is omitted from JSON when `info`. `color` is `#RRGGBB`/`#RRGGBBAA` and omitted when the theme accent is used.

- Clicking or focusing the dot opens a label card beside it; clicking it again, pressing Escape, or clicking elsewhere closes it. Only one marker on a slide is open at a time. See [triggers.md](triggers.md#markers).
- Optional `label_width` sets the card width in slide pixels (80–800), capped by the slide width. Text wraps within the card. When omitted, the width fits the text up to 360 px at the default dot size.
- Optional `label_side` prefers `top_left`, `top`, `top_right`, `right`, `bottom_right`, `bottom`, `bottom_left`, or `left`. Omit it for automatic placement.
- On the authoring canvas the selected marker shows its card. The card is authoring-only there; the player shows it while open.
- `object.set_marker {"slide", "object"|"objects", "patch": {title?, body?, runs?, paragraphs?, icon?, color?, label_width?, label_side?}}` edits it in one undo step. Set `color` to `null` to use the theme accent. Set `label_width` or `label_side` to `null` for automatic sizing or placement. Supplying `body` without `runs` clears the runs.
- `marker_opened` and `marker_closed` events can drive triggers. XLIFF and find/replace cover the title and body.

### Scrolling panels

A `scroll_panel` clips a group of child objects to its frame and scrolls them inside it.

```json
{ "type": "scroll_panel", "content_height": 1200, "bar": "visible" }
```

- `content_height` is the total scrollable height in slide pixels, at least the panel's frame height and at most 20000. Non-finite values are repaired to 0 on load.
- `bar` is `visible` (default, omitted) or `hidden`.
- Children stay in the slide's normal object list, in the same layer. `Object.panel` names the panel they scroll inside; it is omitted when the object is free. The panel itself cannot be inside another panel.
- A child's `frame` is authored at scroll 0, relative to the slide. Its y may run past the panel's bottom, up to `content_height` below the panel's top.
- A child whose frame is wholly outside the panel viewport at the current offset is clipped, is not hit-testable, is not in the keyboard focus order and is not announced.
- `object.set_panel {"slide", "object"|"objects", "panel": id|null}` sets or clears membership; `object.set_scroll_panel {"slide", "object"|"objects", "patch": {content_height?, bar?}}` edits the panel. Both are one undo step. Deleting a panel clears `panel` on its children in the same undo step.
- In the editor the panel draws its frame with children shown unclipped, plus a faint outline at the content height, so every child can be selected. Dragging an object over a panel does not parent it.
- Offscreen renders use offset 0. See [triggers.md](triggers.md#scrolling-panels).

### Timers and progress meters

A `timer` counts down from `duration_ms` in `coursecraft-logic` while its owning timeline runs (see [triggers.md](triggers.md#timers)).
```json
{ "type": "timer", "duration_ms": 90000, "format": "mm_ss", "autostart": true,
  "style": { "font": "Inter", "size": 24, "color": "#1F1F1F", "bold": false } }
```
- `duration_ms` is 1..=86400000 (24 hours), default 60000. Out-of-range values are clamped on load.
- `format` is `mm_ss` (default, `minutes:seconds` with minutes rolling up past 60, e.g. `90:00`), `seconds` (a plain whole-second count), or `hidden` (drawn as nothing in the player and as a small labelled placeholder on the canvas).
- `autostart` (default true) begins the countdown when the owning timeline's clock reaches the object's `timing.start_ms`. A timer that does not autostart waits for `start_timer`.
- `style` is the same text style a text box uses; the digits are padded (`05:00`) so they do not jitter as the value changes. The canvas and offscreen renders show the full duration and do not run.
- The read-only variable `Timer.<object id>.Remaining` holds the whole seconds remaining, rounded up. See [triggers.md](triggers.md#timers).

A `progress_meter` draws a number variable between `min` and `max` (finite, `min < max`, like a slider):
```json
{ "type": "progress_meter", "variable": "score", "min": 0, "max": 100, "style": "bar", "show_value": false }
```
- `style` is `bar` (default, fills left to right) or `ring` (fills clockwise from 12 o'clock). `show_value` (default false) centres the percentage in the meter.
- The fill is the theme accent over a design-token track. Values outside the range clamp; the displayed value is read from the variable every frame, so a `set_variable` moves the meter on the canvas, in preview, in the player and in offscreen renders.
- `object.set_timer {"slide", "object"|"objects", "patch": {duration_ms?, format?, autostart?, style?}}` and `object.set_meter {"slide", "object"|"objects", "patch": {variable?, min?, max?, style?, show_value?}}` edit them in one undo step. The editor's Insert ▸ Interaction menu has Timer and Progress meter; the meter creates a new number variable, like the inputs do.

### Interactions

Tabs and accordions are **insertable interactions**, not object kinds. `interaction.insert {"slide": id, "kind": "tabs"|"accordion"|"flip_cards"|"hotspot_reveal"|"process_steps"|"timeline"|"reveal_grid"|"scenario_choice"}` builds them from ordinary buttons, layers and triggers in one undo step and returns `{"objects": [base button ids], "layers": [layer ids], "all_objects": [every inserted id]}`. The editor selects the base buttons afterwards, so the author can edit everything like any other content. The interaction starts below the slide's title and any other text at the top (within the first 35% of the slide's height). Its panels are solid, and the text on a shape is the theme's text colour where that reads on the fill (4.5:1), else white or dark ink.

- **Tabs.** Three buttons across the top, each with a `selected` state in the theme accent, and one layer per tab whose text starts `Content for Tab 1`, and so on. Clicking a tab shows its layer and sets that button's `selected` state while resetting the others to `normal`; the first layer is shown by a `timeline_starts` trigger.
- **Accordion.** Three header buttons stacked on the base layer and one layer per open section. Each open-section layer carries its own copy of the headers and content: the opened section's content sits directly under its header and the headers below it are moved down by the content height. Every layer hides the base headers (`hidden_base_objects`) and nothing else, so the slide's title and its other objects stay visible; it shows the same headers, the open one in the theme accent, opens another section when one is clicked, and hides itself when the open section's own header is clicked.

### Rotation and flips

An object may set `rotation` (clockwise degrees), `flip_h` and `flip_v` (mirror about the frame centre). All three are optional and omitted when default, so old files load and save unchanged.

- `rotation` is normalised into `0..360` when loaded and when a command stores it. A non-finite value in a loaded file is repaired to 0. A value of 0 is omitted.
- `flip_h` and `flip_v` default to false and are omitted when false.
- Rotation and flips are presentational: they are drawn identically on the canvas, in preview, in the player and in the offscreen renderer. Audio objects ignore them because they have no visible body in the player.
- The item is painted as usual, then its meshes are rotated and mirrored about the frame centre. Glyphs are never mirrored by `flip_h` or `flip_v`: the box, its outline and its picture or fill mirror, while the text, its shadow and its glow stay upright and readable and turn with the box. A mirrored object (one flip) turns counter-clockwise on screen for a positive `rotation`, because the flip comes after the rotation; with both flips the text keeps `rotation`. Links on text follow the same transform. Animations and motion paths apply to the already-rotated item.
- Hit testing, hover, the focus ring and drag-and-drop targets use the exact rotated frame. Marquee selection, smart guides and snapping use the rotated bounding box.
- `object.set_rotation` takes `{slide, object|objects, degrees}`; `object.flip` takes `{slide, object|objects, axis}` where `axis` is `horizontal` or `vertical` and flips. Both are undoable and act on every object in `objects`.
- PowerPoint import keeps `a:xfrm@rot` (60000ths of a degree), `flipH` and `flipV` on shapes, pictures and connectors. A group's rotation adds to its children's and rotates their centres about the group centre; a group's flips also compose into the children.

### Text box fill

A `text` object may carry `fill`, a `#RRGGBB`/`#RRGGBBAA` colour drawn over the whole frame behind its text (and under its outline), clipped, rotated, flipped and faded with the box. It is omitted when unset, so a box without one saves as before; an invalid colour is a validation error. It is a solid colour only (a gradient or picture behind text is a shape with text), states do not change it, and a run's `highlight` still draws behind its own letters on top of it. The editor, the native player and the web player share the painter, so all three draw it the same way. The text contrast checks measure a box's text against its own fill (over what lies below when translucent), and a filled box counts as the backdrop of the objects above it, like a shape. Filling a placeholder copies its fill, and master changes and Reset follow it like the outline.

`text.set_fill {slide, object | objects, fill: Color|null}` sets or clears it in one undo step (a repeat that changes nothing leaves none). It also takes shapes, the box behind their text: a colour becomes the shape's solid `fill` and drops its `fill_style`, and `null` leaves the shape unfilled (`#00000000`). A single object of another kind is an error; in `objects` other kinds are skipped.

### Opacity, fills and effects

`opacity` is a number in `0..=1`, omitted when 1. It multiplies every colour the object draws (fill, gradient stops, picture, outline, text and effects) and multiplies with entrance and exit fades. A non-finite value is repaired to 1 and an out-of-range value is clamped when a file loads.

Shapes and buttons keep `fill` as their solid colour. That colour is the fallback, what a state override replaces, and what is drawn when a picture is missing. `fill_style` is optional and omitted when the fill is solid:

```json
{ "type": "linear", "angle": 45, "stops": [
  { "color": "#FF0000", "position": 0 }, { "color": "#0000FF80", "position": 1 } ] }
{ "type": "radial", "center": [0.5, 0.5], "stops": [/* the same stops */] }
{ "type": "picture", "src": "texture.png", "mode": "stretch" }
```

- `linear.angle` is clockwise degrees from left-to-right, normalised into `0..360`.
- `radial.center` is `[x, y]` as fractions of the frame, each clamped into `0..=1`.
- `stops` has 2 to 10 entries. Each `position` is a fraction in `0..=1`; a loaded file is clamped and stably sorted by position, and extra stops are dropped. A stop with an unreadable colour is treated as the solid fill.
- `picture.src` is a media path under `media/`, like an image's `src`. `mode` is `stretch` (default: the whole picture is stretched to the frame), `fill` (the picture covers the shape, keeps its proportions and is centred, and the overflow is cut) or `tile`. A picture fill counts as media: it is kept on `.ccraft` save, checked for missing files, included when publishing, and reported by find-unused. An empty or missing picture draws the solid `fill`; an empty `src` is a validation warning.
- A state whose `fill` is set draws that solid colour and overrides `fill_style` for as long as the state is current. Other states do not change the fill.

`shadow` draws the object's silhouette behind it, offset by `offset_x`/`offset_y` slide pixels, in `color` (its alpha is used), with `blur` slide pixels. `glow` draws the same silhouette without an offset, expanded by `size`. On shapes, buttons, and paths, shadow and glow follow what is visible: when fill is on they cast from the filled silhouette; when fill is off and an outline is visible they follow the outline stroke only; when both fill and outline are off nothing is drawn, while the saved `shadow` and `glow` settings stay intact. Both are omitted when unset and rotate and flip with the object. Offsets are bounded to `-200..=200`; blur and size to `0..=100`. Non-finite values are repaired and out-of-range values clamped on load. A shadow's `blur` softens its edge over about `blur` px (0 is a hard shadow): rectangles and convex shapes (large enough for the blur) draw one feathered fill; concave shapes, paths, icons, small shapes and text draw layered, increasingly transparent copies, bounded by the performance profile (text blur spreads the copies over a disc, and the Lite profile keeps a single sharp copy). Text boxes get their shadow and glow on the glyphs.

Every outline may carry `cap` and `gradient` (both omitted when unset). `cap` finishes open ends, that is the ends of an open line and of every dash: `flat` (default) stops at the end point, `round` adds a half circle and `square` half the line's width. Round dots keep their own shape, and arrowheads cover the end they sit on. `gradient` is a `linear` or `radial` fill style with 2 to 10 stops, laid over the object's whole frame like a gradient fill; any other kind is a validation error. `color` is the plain colour under it: it must still be a visible colour, and it is what the Lite profile, icons, table borders, and shadows that follow the outline draw. Text boxes, shapes, buttons, pictures, and paths draw the gradient.

`shadow.inner` (omitted when `false`) makes the shadow fall inside the silhouette, over the fill or picture and under the outline: it starts at the edges, `offset_x`/`offset_y` move it and `blur` softens it. Shapes, buttons, pictures without a frame, filled paths and tables draw it; text, icons and charts do not, nor does an object with a 3-D look or with no fill. `shadow.more` (omitted when empty) lists further shadows as `{color, offset_x, offset_y, blur, inner}` with the same limits; each is drawn under the one before it. An object has at most 4 shadows in all; the rest are dropped on load. The Lite profile draws the first drop shadow alone, without inner shadows; the published player always draws them all.

`backdrop` (an object field, omitted when unset) is `{blend, blur}`: how the object mixes with everything drawn before it on the slide. `blend` is `normal` (default, omitted), `multiply`, `screen`, `overlay`, `darken`, `lighten`, `soft_light` or `difference`, worked out per sRGB channel over the whole object, its shadow and text included. `blur` (`0..=50` slide pixels, omitted when 0) blurs what shows through the object's body, so a translucent or empty fill reads as frosted glass. Shapes, buttons, text boxes, closed paths, icons and pictures take a blend mode; shapes, buttons, text boxes and closed paths take the blur. The first 4 such objects of a slide, from the bottom, draw their backdrop, each worked out in an image of at most 2048 pixels a side and 2048 × 1152 pixels in all (1024 × 1024 with a blur), so a larger one is worked out coarser; further ones draw plain, and an object that is hidden for now by its opacity keeps its place among the 4. Validation warns when a slide, or a layer with the slide under it, has more. Text that animates in parts counts as one object: its first part blurs what the box lies on, and each part blends, up to 8 parts; text in more parts blends only while it is whole. An object also draws plain in the Lite profile, while it is dimmed on the canvas, and over anything the image cannot show: a web object, a video that plays or has played in its place, and an animated picture. Blending and blur stay on while its group animates. It sees the objects beneath it without their own backdrops, and beside the slide it has nothing to blend with. On screen, while something in the image changes from frame to frame, the image is a small one of at most 256 pixels a side; the full one follows when it rests. Pictures and videos made from a slide are always worked out in full. Contrast checks treat a blended object as an unknown background. `object.set_backdrop {"backdrop": {blend?, blur?}|null}` replaces both; it is not part of a state.

The engine commands are `object.set_opacity {"opacity": number}`, `object.set_fill_style {"fill_style": FillStyle|null}`, `object.set_shadow {"shadow": Shadow|null}` and `object.set_glow {"glow": Glow|null}`. Each takes `object` or `objects`, works on a multi-selection, and is one undo step. Clearing `fill_style`, `shadow` or `glow` is `null`.

### Custom fonts

An author can add TrueType or OpenType files with File ▸ Add font…, or through the font picker's "Add font…" entry. Each file is copied into the project's media as `fonts/<safe-name>.ttf`/`.otf` and registered in `course.fonts`; the family and style come from the file's `name` table (nameID 16/17 when present, else 1/2). The list is omitted when empty, so existing courses stay byte-identical.

```json
"fonts": [
  { "family": "Lato", "style": "regular", "src": "fonts/lato-regular.ttf" },
  { "family": "Lato", "style": "bold", "src": "fonts/lato-bold.ttf" }
]
```

- `style` is `regular`, `bold`, `italic` or `bold_italic`. A family may register any subset of faces.
- `weight` (`100..=900`, optional) is the face's weight read from the file. An OS/2 `usWeightClass` of 100 to 900 in steps of 100 takes precedence. Otherwise CourseCraft checks the face's typographic subfamily, font subfamily, and legacy family names in that order for a standard weight suffix before rounding the stored value or using the style default. The field is omitted when it equals the style's default (`700` for the bold styles, otherwise `400`). A family may register several faces of one style at different weights (Light, Regular, Medium…). `(family, style, weight)` is unique, with the family compared case-insensitively.
- `fallback` (boolean, optional, omitted when false): set by publish on a face it added only to draw characters no bundled or course font has, subset to the glyphs the course uses where subsetting keeps shaping intact, or embedded whole when it would not (Arabic joining, Indic conjuncts and the other shaped scripts). A fallback face is not a family text can pick: the player installs it after Inter in the fallback chain of every text family (before the icon fonts), in the order publish added the faces, and it counts toward the 100-face cap like any other face.
- At most 100 faces per course (40 before 0.12.1).
- Vertical placement: a line is laid out from the face's own metrics, and a face whose ascent there is smaller than its `usWinAscent` (typically a web build with USE_TYPO_METRICS and a typo line gap, such as "Lato Web") moves down by the difference, at most its line gap, so its text sits where Windows apps put it. A paragraph mixing fonts moves by the smallest such shift of its runs. A family name is trimmed, stripped of control characters, and 1–64 characters. Faces are keyed by (family compared case-insensitively, style, weight), as in the line above.
- `src` is a safe relative media path under `fonts/` ending in `.ttf`, `.otf`, `.ttc` or `.otc`. The file must parse as TrueType/OpenType and be at most 15 MiB. The editor validates the bytes before copying them and the `course.add_font` command enforces the model rules.
- `TextStyle.font`, `TextRun.font` and `Theme.font` may name `Inter`, a registered course family, or (on desktop) an installed system font. A run's `font` overrides its style. Rendering resolves a family at the text's weight in order:
  1. course-embedded face: the registered face of that family closest to the weight (CSS order: up to 500, lighter faces first; above, heavier first), upright or italic as asked when the family has it,
  2. installed system face on desktop, chosen the same way (absent in the web player); a name that is one face's legacy family (`Montserrat ExtraBold`) asks for that face's weight when the text is Regular, and at least Bold when it is bold,
  3. when the name ends in a weight word (`ExtraBold`, `SemiBold`, `Bold`, `Black`, `Light`, `Medium`…, after a space or hyphen) and steps 1–2 found nothing, the base family through steps 1–2 once, at the word's weight (`Montserrat ExtraBold` → `Montserrat` 800; bold text at least 700), then Inter at that weight,
  4. `Inter`: Regular, Medium, Semibold or Bold upright, Regular or Bold italic, whichever is closest.
  An unknown or missing family renders in `Inter`.
- Fonts are media: they are kept by `.ccraft` save/load, checked for missing files, and shipped by every publish standard. At publish on desktop, installed system font faces used by the course's text (whose OS/2 `fsType` permits embedding) are auto-embedded into the published package; restricted or missing fonts are warned (`Learners without <font> will see Inter.`) along with `Font licences are your responsibility.`. Characters no bundled or embedded font draws get a fallback face (see `fallback` above): publish finds an installed face covering them, subsets it to those glyphs, or embeds it whole with a warning when subsetting would break joining or shaping; a restricted or unreadable covering face is reported the same way and not embedded. Where no face covers a character at play time (an unembedded character on a machine without a font for it, or in the web player), the character draws as the usual visible missing-glyph box from the bundled Inter faces — every bundled weight carries that box, at the same advance the character silently took before — in slides, both players and exported documents, instead of drawing nothing. Characters dressed to be invisible (combining marks on a drawn base, joiners, variation selectors, bidi controls) stay invisible exactly as before. The player loads embedded fonts from `media/`. Validation warns about a font name that is neither Inter nor a course family, and the issue names the family (`font`, omitted on other issues); the desktop editor leaves out the warnings for installed families that permit embedding, since publishing embeds them, and keeps them for restricted or missing ones.
- `course.add_font` takes `{src, family, style}` and is undoable. `course.remove_font` takes `{family, style?}` or `{src}` and is undoable. Removing a font used by text is confirmed by the editor first; that text then falls back to Inter.
- PowerPoint import extracts `p:embeddedFontLst` (including ECMA-376 `.fntdata` obfuscated parts) into `course.fonts`, keeps each run's `a:latin@typeface` in `TextRun.font`, and reports fonts used by the deck or its theme (`a:majorFont`/`a:minorFont`) that are neither embedded nor installed: `"Add these fonts to keep the look: … (shown as Inter)."`
- Open-licence stand-ins on import (`coursecraft-open-fonts`): after a `.story` or PowerPoint import, the desktop app and the CLI add open-licence (SIL OFL 1.1) faces for each family the course's text uses but neither carries nor finds installed. A family of that name (`Lato`) or the stand-in from a fixed table (`Calibri` → Carlito, `Arial` → Liberation Sans, `Century Gothic` → Montserrat, `Segoe UI` → Source Sans 3, …) is added as ordinary `course.fonts` faces under the name the course uses (a name with a weight word, `Lato Light`, under its base name `Lato`), stored as `fonts/<slug>/{regular,bold,italic,bold-italic}.ttf` with the family's licence beside them as `fonts/<slug>/OFL.txt` (`<slug>-2`, … when that folder is taken). `Inter` and `Open Sans` are never replaced. Whole families are added until the course holds 100 faces; the rest are reported. The browser build carries no font files: it adds nothing and the report says to import in the desktop app or the CLI. Nothing in `course.json` names the licence: saving (editor and control/MCP) keeps the `OFL.txt` that sits in the same media folder as a course font (`fonts/<dir>/<file>`, `coursecraft_course::font_licence_keys`) when the media hold it, it is never reported missing, and publishing ships it at the same path.

### Shapes

A shape is a closed fill with an optional outline and optional text. Detail is cut out as gaps. `shape` is one of the kinds in `crates/course/src/shapes.rs` (`SHAPE_CATALOG`), which is also the source of the gallery, labels, categories and PowerPoint mapping:

| Category | JSON `shape` names |
|---|---|
| Rectangles | `rectangle`, `rounded_rectangle`, `snip_single_corner`, `snip_same_side`, `snip_diagonal`, `snip_round`, `round_single_corner`, `round_same_side`, `round_diagonal` |
| Basic Shapes | `ellipse`, `triangle` |
| Block Arrows | `arrow_right`, `arrow_left`, `arrow_up`, `arrow_down`, `arrow_left_right`, `arrow_up_down`, `arrow_quad`, `arrow_left_right_up`, `arrow_bent`, `arrow_u_turn`, `arrow_left_up`, `arrow_bent_up`, `arrow_curved_right`, `arrow_curved_left`, `arrow_curved_up`, `arrow_curved_down`, `arrow_striped_right`, `arrow_notched_right`, `arrow_pentagon`, `arrow_chevron`, `callout_right_arrow`, `callout_down_arrow`, `callout_left_arrow`, `callout_up_arrow`, `callout_left_right_arrow`, `callout_quad_arrow`, `arrow_circular` |

The later catalog groups — Lines, Equation Shapes, Flowchart, Stars and Banners, Action Buttons and Learning — arrive additively. New kinds are one enum variant, one catalog row and one geometry arm. The first batch's arrow-callout kinds sit in Block Arrows until the full Callouts group lands.

Geometry is computed for the object's frame. Details such as corner radii and arrowheads measure from `min(w, h)`, so an arrowhead keeps its proportions when the frame is stretched. Contours are filled with the even-odd rule, so a contour inside another is a hole. The JSON names stay snake_case; `schema_version` stays 1 because the change is additive, but an older build cannot open a course that uses a new kind.

Hit testing stays the object's frame (rotated and flipped when the object is), not the visible contour, so a click in a hole or beside a concave edge still selects the shape. PowerPoint import maps `prstGeom/@prst` names through each catalog row's `ooxml` list; unknown preset geometry keeps the old custom-geometry fallback. Rotation and flips import as described above.

`adjust` carries the kind's adjustment values, in the order its handles appear. `snip_diagonal` takes two: the top-left/bottom-right cut (default 0.1) and the top-right/bottom-left cut (default 0, so one-value files draw as before). Values are unitless and clamped per kind when a command stores them and again when they are drawn; non-finite values fall back to the kind's default and extra values are ignored. Callout tail points are fractions of the width and height and may sit outside the frame; angle values are radians. An empty list means the kind's defaults, and the field is omitted when empty, so a plain shape saves exactly as before. PowerPoint `a:avLst/a:gd` values import where the preset has a known mapping (most are 1/100000 of `min(w, h)`, star inner radii are 1/50000 of the outer radius, and angles are 60000ths of a degree); unknown presets keep the defaults. A rectangular, rounded or oval callout is a single contour with its wedge spliced into the nearest side, so an outline never draws through the bubble.

### Shape outlines, unfilled shapes and text

A shape may set `outline` to `{color, width, dash, dash_pattern?, join?, miter_limit?}`. `color` is a normal `#RRGGBB`/`#RRGGBBAA` colour, `width` is in slide pixels and must be finite and within `0..=50`, `dash` is `solid` (default), `dash`, `dot`, `dash_dot` or `custom`, and optional `dash_pattern` is an even-length list (2 to 32 entries, each in `(0, 100]`) of alternating dash and gap lengths as multiples of `width` (omitted when using `dash`'s built-in spacing). Optional `join` is `miter` (default, omitted), `round` or `bevel`, and optional `miter_limit` is a positive finite multiple of half-stroke-width (defaults to `4` when omitted). The outline is a band centred on the shape's edge, including a hole's edge; it is a mesh, not an `egui::Stroke`, so the wasm player and the offscreen rasteriser draw it the same way. Miter joins fall back to a bevel past `miter_limit`. Non-finite or zero widths draw nothing. `Lines` kinds keep their filled bands and take neither an outline nor text. `text` and `image` objects may also carry an optional `outline` (and `image` may carry an optional `shape` mask).

An unfilled shape is `fill: "#00000000"`; the shape then draws only its outline and text. `outline` and `text` are omitted when unset, so a plain shape saves exactly as it did before these fields existed.

A shape may set `text` to `{text, style, runs?, paragraphs?, autofit?}` using the same style, run, paragraph and autofit rules as a text object. It moves, animates, translates and imports with the shape. `%name%` substitution, `StateDef.text` overrides, alignment, runs and the accessibility name all treat it as the shape's own text. A `Lines` shape cannot carry text. Text may overflow the shape, as it does in PowerPoint, and sits in a per-kind text rectangle: the frame inset by 6 px by default, with overrides for ellipses, diamonds, triangles, callouts, arrows, stars, flowchart shapes, cloud and heart. A PowerPoint autoshape's `txBody` imports into this field; a plain text box stays a `text` object.

### Paths

A `path` is a drawn line, curve, freeform, scribble or connector. Points are fractions of the object's frame (`0..=1`), so resizing the frame scales the drawing without changing `points`. A frame's width or height may be as small as one pixel: that is how a horizontal or vertical line is stored. A path may extend outside the slide exactly as other objects may.

| field | meaning |
|---|---|
| `points` | 2 to 2000 `{x, y}` fractions in `0..=1` |
| `style` | `straight` (default) joins points with straight segments; `curved` is a Catmull-Rom curve through them; `bezier` reads them as cubic Bézier segments (see below) |
| `closed` | join the last point to the first; default false, omitted |
| `fill` | `#RRGGBB`/`#RRGGBBAA`, only on a closed path; omitted otherwise |
| `outline` | `{color, width, dash?}` with the shape outline rules: width `0..=50` slide px |
| `start_end` | `none` (default), `arrow`, `open_arrow`, `dot` or `diamond` |
| `end_end` | the same values at the far end |
| `connector` | `straight`, `elbow` or `curved`; only a connector uses the next two fields |
| `start_glue` | `{object, site}` attaching the start end to an object's frame; omitted when free |
| `end_glue` | `{object, site}` attaching the end end; omitted when free |

A glue `site` is 0 top centre, 1 right centre, 2 bottom centre or 3 left centre; other values are read as the nearest valid one (`site % 4`). A connector's routed geometry is stored in `points`, so the player draws the stored polyline and never routes at play time. Re-routing happens once after every successful engine command; moving a target slides or resizes its glued ends and leaves a free end where it is. A target that is removed, moves to another owner (base or another layer), or is itself a connector loses its glue and the end stays put. When a loaded or unrouted course has a non-empty `start_glue` or `end_glue` `object` id that is not on the slide, validation reports a warning (`glue target ... is not on slide ...`) and keeps the reference (engine commands detach missing or cross-owner glues during re-routing).

A path may carry `text` (a `ShapeText`, validated like shape text), extra `subpaths` (holes, each with 2..=2000 finite points) and a `fill_style` (gradient, picture or pattern fill for a closed path). Its `description` is its accessible name; a path with no description is ignored by assistive technology, like an unnamed shape. `StateDef.fill` overrides a closed path's fill; other state overrides do not apply. Text localisation ignores paths except for their descriptions.

Straight joins points directly. Curved is a Catmull-Rom spline converted to cubic Béziers and sampled adaptively with a hard cap. Bezier is a chain of cubic segments: the first point starts the path, then each three points are two control points and the segment's end. A straight segment repeats its ends as controls. Points left over after the last full segment join straight, and `subpaths` use the same reading. The renderer samples the curves when it draws, at the size it draws them, so a vector graphic stays smooth at any zoom and carries only its real points. A connector's `points` hold its routed result: straight is a direct line, elbow leaves each glued site along its side for at least 20 px and joins with right-angle segments, and curved uses the site directions for its cubic controls. Near-duplicate points are dropped before geometry, so hostile files cannot divide by zero. Line ends are sized from the stroke width: each head is 3× the width long and wide (1.5× the width each side of the line), never less than 5 slide px, and scales with the slide like the stroke, so a head keeps its proportion to the line at any player size; a filled head stops the band short so a translucent colour does not double up.

A closed path fills with the even-odd rule. A self-intersecting or otherwise degenerate path may fill nothing; its outline still draws and nothing panics or hangs.

`object.set_path` takes `points` in slide coordinates and rewrites both `points` and the object's frame, so tools and agents never duplicate the conversion. It refuses fewer than two, more than 2000, or non-finite points. Its optional `start_glue` and `end_glue` params set or (with `null`) clear one end; omitting a param leaves that end's glue alone. Setting either on a path that is not a connector clears both. `object.add`, `object.update`, `object.set_frame`, duplicate, paste, groups, align, distribute and motion paths all work on the frame as they do for other objects.

PPTX import maps `p:cxnSp` and `prstGeom prst="line"` to two-point paths, and `a:custGeom/a:pathLst` to a flattened path. For a connector, `flipH` and `flipV` choose which corners its ends sit on; its `rot` is kept as the object's rotation. Group rotation and flips also compose into connector ends and centres. An `a:stCxn` or `a:endCxn` whose target imported as an object on the same slide becomes glue; the end keeps its imported position until a later edit re-routes it. Rectangle-like targets map `idx` 0 top, 1 left, 2 bottom, 3 right to our sites; other targets use the nearest of our four sites. With several custom subpaths only the first imports and the report says so.

### Tables

A `table` is a grid of rich-text cells with fills and borders.

```json
{
  "type": "table",
  "columns": [0.25, 0.5, 0.25],
  "rows": [
    { "height": 0.4, "cells": [
      { "text": "Name", "fill": "#2F6FEB" },
      { "text": "Merged", "col_span": 2 }
    ] },
    { "height": 0.6, "cells": [
      { "text": "Ada" }, { "text": "" }, { "text": "10" }
    ] }
  ],
  "borders": {
    "outer": { "color": "#1F1F1F", "width": 2 },
    "inner": { "color": "#808080", "width": 1 }
  },
  "header_row": true
}
```

| field | meaning |
|---|---|
| `columns` | 1 to 50 positive fractions of the width, normalised to sum to 1 on load |
| `rows` | 1 to 50 rows; at most 2500 cells in total |
| `rows[].height` | positive fraction of the height, normalised with the other rows |
| `rows[].cells` | exactly one entry per column; a cell covered by a merge is kept but empty |
| `cell.text` / `style` / `runs` / `paragraphs` | the same rich-text model as a text box; `valign` is top, middle or bottom |
| `cell.fill` | optional `#RRGGBB`/`#RRGGBBAA`; omitted means no fill |
| `cell.row_span` / `cell.col_span` | merge size, 1 to the table bounds; omitted when 1 |
| `cell.borders` | optional `{top?, right?, bottom?, left?}`, each `{color, width, dash?}` with the shape outline rules; a set edge draws over the table lines |
| `cell.margins` | optional `{left, top, right, bottom}` space around the text in slide pixels, `0..=500`; omitted means 6 on every side |
| `borders.outer` / `borders.inner` | optional `{color, width, dash?}` with the shape outline rules |
| `borders.hide_style_edges` | when true, the style's own edges are hidden (Borders › No Border); omitted when false, so tables saved before it existed keep the style's edges |
| `header_row` | the first row is the header; omitted when false |
| `plain_header` | the header row keeps its cells' own look: no default bold text or accent wash; its meaning for assistive technology is unchanged, and a `style` still applies; omitted when false |
| `total_row` | the last row is styled as a total row; omitted when false |
| `first_column` | the first column is styled with header emphasis; omitted when false |
| `last_column` | the last column is styled with header emphasis; omitted when false |
| `banded_rows` | every other body row takes the style's band look; omitted when false |
| `banded_columns` | every other body column takes the style's band look; omitted when false |
| `style` | optional `{preset, color}`: a built-in look drawn in one `#RRGGBB` colour; omitted when unset |

**Table styles.** `preset` is one of `grid`, `light1`, `light2`, `light3`, `medium1`, `medium2`, `medium3`, `dark1`, `dark2` (gallery order, light to dark). A style gives each cell a fill, a text colour, bold for the header and four edges, from tints and shades of `color` (`grid` uses the theme text colour). The cell's own `fill` and `borders` edges win over the style. The style's edges are used only when the table sets no `borders` and `borders.hide_style_edges` is not set. Without a style, a header row is bold and its unfilled cells get a 15 % theme-accent wash, unless `plain_header` is set (imports whose cells already store their exact look use it).

Non-finite or negative fractions are repaired to 0 and then normalised; an all-zero or empty list becomes equal fractions. Spans must stay inside the grid. Covered cells are kept in the JSON so every row still has one entry per column, but they are empty and are not drawn. Table borders honour the outline `dash` and `dash_pattern`. Text wraps inside the cell with 6 slide pixels of padding; a row keeps its fraction and overflowing text is clipped in the player and marked on the editor canvas. Rotation, flips, opacity, shadow and glow apply to the whole table. On the web the access layer emits a real table, with header-row cells as column headers, and keyboard focus treats the table as one stop. XLIFF and find/replace cover each cell's text.

### Spotlight

A `spotlight` object (`"kind": {"type": "spotlight", …}`) draws a veil over the whole slide with holes cut where its targets are. Its own `frame` is only the editor handle; the veil always covers the slide. It is decorative by default (commands set `decorative` when they create it).

| Field | Default | Meaning |
|---|---|---|
| `targets` | `[]` (omitted) | Ids of objects or groups on the same layer. One hole per target. |
| `hole` | `match` (omitted) | `match` follows each target's outline; `rectangle`, `rounded`, `ellipse` force one. |
| `shape` | none (omitted) | The standalone hole's `ShapeKind`, inside the object's frame. Used only when `targets` is empty. |
| `adjust` | `[]` (omitted) | Adjust handles of the standalone `shape`. |
| `veil` | `#000000` (omitted) | Veil colour. |
| `opacity` | `0.6` (omitted) | Veil opacity, 0..=1. |
| `padding` | `8` (omitted) | Extra room around each hole, slide pixels, 0..=200. |

Validation: a spotlight with no `targets` and no `shape` is an error (`kind/shape`). A target that is itself a spotlight is an error. A target that does not exist, is on another layer, or is inside a scrolling panel is a warning on `kind/targets/<i>`; that target is skipped and the spotlight still draws. A group target with a member inside a scrolling panel is a warning on the same path; that member is left out of the group's hole. An invalid `veil` colour is an error; `opacity` outside 0..=1 and `padding` outside 0..=200 are warnings (the runtime clamps). A spotlight's `entrance` and `exit` take only `appear`, `fade`, `grow` and `shrink` (the spotlight effect registry, `SPOTLIGHT_EFFECTS`) with no effect options (`from`, `shape`, `inout`, `spokes`, `orientation`, `distance`, `turn`), and `sequence` must be `as_one`; anything else is an error. A spotlight on a master is an error (`/masters/<i>/objects/<j>/kind`): a master never plays a veil, so `object.add`, `object.update` and `object.paste` refuse one there.

### Charts

A `chart` object stores editable series data and display options (`chart_kind`: `column`,
`column_stacked`, `bar`, `bar_stacked`, `line`, `pie`, `doughnut`).

- `categories`: 1..=100 category labels, each at most 256 bytes.
- `series`: 1..=12 series. Each series has a `name` (at most 256 bytes), `values` (matching
  `categories.len()`, where `null` is a gap and never `0`, and every present number is finite),
  optional `color` (`#RRGGBB` or `#RRGGBBAA`; omitted when automatic), and optional
  `point_colors` (at most one per category, each `#RRGGBB`, `#RRGGBBAA` or `null` for automatic,
  used by pie and doughnut slices; omitted when empty).
- **Automatic colours** start from the theme's six accents and are worked out when the chart is
  drawn, so they follow a theme change. The accents that differ from the others at a glance come
  first, whatever their place in the theme. A colour is made lighter or darker, or replaced by another
  shade of the theme, until it has 3:1 contrast with what is behind the chart (its own
  `background` when that is not mostly clear, else the slide's plain background, else the
  theme's, also when a gradient, picture or pattern covers the slide) and stays apart from every
  other colour in the chart, stored ones included, in normal sight and in simulated red, green and
  blue blindness. The aim is a distance of 0.10 in OKLab; with many colours, or a theme or stored
  colours that leave little room, the colour that comes furthest from the others is taken instead. A theme with too few hues (a grey one) is filled up from a fixed set of safe
  hues. Past twelve automatic colours they repeat, and
  the last slice takes another one of them where it would match the first beside it. New charts start this way.
- A slice past the end of `point_colors` is automatic when the series has no `color`. With one, the
  first slice has the colour of the series and the others go round the theme's accents. `null`
  makes a slice automatic either way.
- `legend`: `bottom` (default, omitted), `top`, `left`, `right`, or `none`.
  A legend whose names do not all have room gets smaller text first, down to 70 % of its size
  (never below 7 slide pixels unless the text of the chart is smaller), and then, at the left or
  right, up to three columns. Names that still have no room are counted at its end (`+3`), and
  validation warns when that is likely.
- `number_format`: `auto` (default, omitted), `integer`, `decimal`, or `percent` (`75` displays
  as `75%`). Optional `prefix` and `suffix` (at most 8 characters each, omitted when empty) wrap
  every formatted value (for example `₹`, `€`, or ` kg`).
- `title`, `category_axis_title`, and `value_axis_title`: optional strings, each at most 256 bytes.
- `show_values` (default `false`, omitted) and `patterns` (default `false`, omitted) control
  value labels and optional bar fill patterns.
- `slice_labels` (omitted when the default applies) is what the slices of a pie or doughnut say:
  `none`, `value`, `percent` or `value_percent`. It wins there over `show_values`; other charts
  ignore it. Left out, a slice says its share, and its value too when `show_values` is `true`.
  `chart.insert` and `chart.set_options` write both fields from `slice_labels`, in as few as it
  takes: `none` is `"slice_labels": "none"`, `value` is `"show_values": true, "slice_labels":
  "value"`, `percent` is neither and `value_percent` is `"show_values": true`. `show_values` alone
  drops a stored `slice_labels`.
- `min` and `max`: optional finite axis bounds; when both are set, `min < max`.
- `font`, `text_size` (slide pixels, positive and at most `MAX_TEXT_SIZE`, omitted for automatic
  sizing from the frame), `text_color` (`#RRGGBB` or `#RRGGBBAA`), and `background`: optional
  styling overrides. `bold` and `italic` (default `false`, omitted) apply to all the text of the
  chart; the title, the axis titles and the value labels are bold either way.
- Numbers are written with the marks of the language the slides are shown in, on the slide, in the
  table for screen readers and in the text of page exports: `1.234,5` where the decimal sign is a
  comma and thousands take a point, `1 234,5` with a no-break space where thousands take a space,
  else `1,234.5`. `prefix` and `suffix` stay as typed. The file always holds plain JSON numbers.
- Validation warns when a pie or doughnut chart contains negative values or more than one series.
- For screen readers, every chart emits a semantic `<table>` whose accessible label is
  `object.description` (with variable substitution) when non-empty, or a generated summary of the
  chart title, kind, series count, and category count. Missing values (`null`) read as `"No data"`
  (`chartNoData`), and pie/doughnut tables include an extra `"Share"` (`chartShare`) column.

### Hotspots

A `hotspot` object (`"kind": {"type": "hotspot", …}`) is a standalone clickable area that is invisible to the learner (except for its keyboard focus ring).

| Field | Default | Meaning |
|---|---|---|
| `shape` | `rect` (omitted) | Hit-test shape: `rect`, `oval`, or `freeform`. |
| `points` | `[]` (omitted) | Normalized `0..=1` polygon vertices inside the frame when `shape` is `freeform`. |
| `label` | `""` (omitted) | Accessible name for screen readers and accessibility audit. |

Validation: a `freeform` hotspot requires 3..=2000 `points` with finite coordinates in `0..=1`. A `rect` or `oval` hotspot must have empty `points`.

### Image crops

An `image` may set `crop` to `{x, y, w, h}`, the kept window of its source picture in fractions of the source (`0..=1`). `x` and `y` are where the window starts and `w` and `h` its size. The field is omitted when unset, and a full-source window is stored as no crop, so existing courses stay byte-identical.

Drawing only changes for a real crop: an image with no crop is still drawn aspect-fit and centred in its frame, so a frame whose proportions differ from the picture's letterboxes it, unless the object sets `stretch`. A kept window fills its frame.

Validation rejects a crop that is non-finite, outside `0..=1`, has `w` or `h` of zero or below, or runs past the source (`x + w > 1` or `y + h > 1`). Draw paths treat a hostile crop in a loaded file as no crop instead of panicking. `object.set_crop` refuses the same windows.

The crop is only about drawing: an image still hit-tests by its frame, and a hotspot region is in slide coordinates, so cropping the hotspot image never moves its regions. `object.paste`, `object.duplicate`, `slide.duplicate`, templates and masters keep the crop. `simulate` output is unchanged.

### Picture adjustments

An `image` may set `adjust` to `{brightness?, contrast?, recolor?}`. `brightness` and `contrast` are numbers in `-1..=1` (default `0`; `0.4` is "+40 %"). `recolor` is `{"type": "none" | "greyscale" | "sepia" | "washout" | "duotone", "color"?}`; `color` (`#RRGGBB[AA]`) is only for `duotone`. The field is omitted when unset, `recolor` is omitted when `none`, and a neutral adjustment (no brightness, no contrast, no recolour) is stored as no `adjust`, so existing courses stay byte-identical.

Numbers outside `-1..=1` (and non-finite ones) are capped to the range when the file is loaded; validation still reports a value set by code that is out of range, and a `duotone` colour that is not `#RRGGBB[AA]`.

The pass is made once on the decoded pixels of a still raster picture (PNG, JPEG, WebP and the first frame of a GIF), so the editor, the web player and a published course show the same picture. Contrast turns each channel around middle grey (factor `1 + 3c` for more, `1 + c` for less), then brightness adds its fraction; `greyscale` keeps the luma, `sepia` uses a warm matrix, `washout` pales every channel towards light grey, and `duotone` ramps dark (15 % of the colour), the colour, then a light tint of it. Alpha is untouched. The result is cached per picture and adjustment rounded to whole percents. Not adjusted: vector (SVG) pictures, playing animated pictures, Lottie and video posters, and the picture of a state extra; they draw as they are. A state's `src` override is adjusted like the base picture, because the object's style stays. `image.set_style` changes the field, `Reset Picture` clears it.

### Reflection and soft edge

An `image` may set `reflection` to `{size?, opacity?, gap?, blur?}` and `soft_edge` to a number. `size` is the part of the picture's height that is mirrored (`0.05..=1`, default `0.5`), `opacity` the strength where the reflection meets the picture (`0..=1`, default `0.5`), `gap` the space between them and `blur` the softening of the reflection's edges, both in slide pixels (`0..=200` and `0..=50`, default `0`). `soft_edge` is the width of the feathered edge in slide pixels (`0..=200`); `0` is stored as unset. Both are omitted when unset, so existing courses stay byte-identical. Out-of-range and non-finite numbers are capped when the file is loaded; validation still reports a value set by code that is out of range.

Drawing: the reflection is the picture mirrored below its bottom edge (the picture's drawn area, so a picture fitted inside its frame reflects its own bottom) after `gap`, fading from `opacity` to nothing across `size` of the height. It follows the crop, the shape mask, the adjustments, the object's rotation and flips, and the editor's dimming, and it is drawn behind the picture, over the shadow and glow. The soft edge fades the picture's opacity to nothing at its outline over the feather width, for plain and shaped pictures alike, capped at half the smaller side; the picture's outline border is drawn as set. `blur` is approximated: the mirrored copy is feathered by the blur width, the pixels inside are not blurred. States do not override either field. The editor, the web player and a published course draw the same mesh.

A `shape` and a `button` take the same two fields, with the same values, ranges, caps and omission rules, set by `object.set_effects` (a picture keeps `image.set_style`). They act on the object's **fill** (a solid colour, a gradient, a pattern or a picture fill; a button's rounded rectangle): the soft edge fades the fill's opacity to nothing at the shape's outline over the feather width (capped at half the smaller side), and the reflection mirrors the fill below the object's bottom edge after `gap`, fading from `opacity` to nothing across `size` of the height, with `blur` approximated as a feather on the mirrored copy. The outline and the text or label are drawn as set, in front, and are not mirrored. A shape with no visible fill has nothing to feather or mirror. The reflection follows the object's rotation, flips and the editor's dimming, is drawn over the shadow and glow, and does not change hit-testing (the frame stays the object). States do not override either field. The performance mode ("Lite") does not change them: pictures and shapes draw the same meshes. Text boxes have no fill, so they take neither field.

### 3-D effects

An `image`, a `shape` and a `button` may set `effect_3d`: `{rot_x?, rot_y?, perspective?, depth?, depth_color?, bevel?}`, omitted when unset. `rot_x` and `rot_y` are tilt and turn in degrees (`-80..=80`; a positive `rot_x` moves the top away from the viewer, a positive `rot_y` the right side), `perspective` is the strength of the perspective (`0..=100`, `0` is orthographic), `depth` the extrusion in slide pixels (`0..=200`) with `depth_color` (a colour, default a neutral grey) on the sides, and `bevel` is `{profile?, width?, height?}` with `profile` `round` (a smooth ramp), `chamfer` (one flat tone) or `step` (two tones), `width` the band width and `height` its relief (`0..=60` each; a bevel with a zero width or height is dropped). Every number is clamped when loaded and a value that is not finite loads as `0`; a look that would change nothing (no tilt, no depth, no bevel) is stored as none. Set by `image.set_style` (pictures) and `object.set_effects` (shapes and buttons).

Drawing: the object's flat content (the picture, or the fill) is projected with the tilt and perspective on a subdivided grid (about 8 by 8 cells over the longer side, split further only where a mesh already has smaller triangles; each vertex is projected, because textures map affinely and a plain quad would kink under perspective). With a tilt, `depth` draws the sides that face the viewer in `depth_color`, shaded by their angle, behind the face; the face is darkened a little as it turns away from the light (top left); `bevel` shades a band along the outline, light on the edges facing the light and dark opposite. Without a tilt and without a bevel, `depth` and `perspective` change nothing (the extrusion is edge-on). The reflection and soft edge are projected with the face. The shadow, glow, outline and the shape's text or the button's label are not projected: they are drawn flat in the object's frame. A picture inside a designer frame draws flat. Hit-testing, the selection box and snapping keep the unprojected frame. The editor's Lite performance mode draws every 3-D effect flat; the published players always project. PowerPoint's `a:scene3d` camera rotation and `a:sp3d` extrusion colour, extrusion height and top bevel are imported best effort.

### Picture frames

An `image` may set `frame` to `{kind, color?, accent?, thickness?}`: a designer frame drawn around the picture as vectors by the shared renderer (no image assets), so the editor, the web player and a published course look the same. `kind` is one of `instant_photo`, `gallery_mat`, `tape_corners`, `photo_stack`, `offset_block`, `gradient_ring`, `sticker`, `browser_window`, `laptop`, `phone`, `film_strip`, `stamp`, `corner_brackets`, `neon`, `torn_paper`, `blob`, `soft_card`, `double_line`. `color` is the frame's main colour (`#RRGGBB[AA]`; omitted means the kind's own default), `accent` the accent colour (omitted means the course theme's accent), and `thickness` a multiplier of the frame's proportions, `0.25..=3` (default `1`, omitted when `1`). The field is omitted when unset, so existing courses stay byte-identical. A non-finite or out-of-range thickness is capped when the file is loaded; validation reports a bad colour or a thickness set by code that is out of range. States do not override `frame`, and a state extra's picture has none.

Geometry: every size is a fraction of `m`, the smaller side of the object, times `thickness`. The decoration sits inside the object's rectangle, and the picture (with its crop, shape, adjustments, soft edge and reflection) is drawn into the frame's content rectangle, which is never smaller than 40 % of the object on either axis (`gradient_ring` uses a centred circle of the smaller side `m`, so its content rectangle is a centred square ≥ 40 % of `m`): the frame thins to make room. Crop mode, hit-testing, the focus ring, the alt-text placeholder and the picture's own border use the content rectangle. Only soft shadows, the reflection and a little tape draw outside the rectangle. `torn_paper` and `blob` are shaped from a hash of the object's id, so they look the same every time. `image.set_style` sets or clears it (one undo step) and Reset Picture clears it.

### Accessibility fields

Every object may also carry three optional fields. They are omitted from JSON when unset, so existing courses and golden files stay byte-identical:

| field | meaning |
|---|---|
| `focus_order: Option<u32>` | Author-set keyboard focus position. Lower numbers run first; equal numbers keep the default reading order. Omitted when unset. |
| `decorative: bool` | The object is ignored by assistive technology and never enters the keyboard focus order. Default false, omitted when false. |
| `description: Option<String>` | The object's text alternative, for any kind. For images the existing `alt` stays and wins while `description` is empty. Omitted from JSON when unset. |

`slide.layers` runs back to front: the last layer draws on top, and the Slide Layers panel lists it first with the base pinned at the bottom. The default reading order is the base layer bottom to top, then visible layers in that same authored order, whatever order they were shown in. Author-ordered objects come first, then question controls, then the default order, then the player chrome. The `keyboard_objects()` query in `coursecraft-logic` lists the objects a click would actually reach right now; the renderer builds the full focus list from it. Exact keyboard semantics are in `triggers.md`.

Layer options beyond the basic flags are omitted from JSON when default, so existing courses stay byte-identical:

- `hide_base_objects` (default false) stops base-layer objects being drawn, clicked, focused or read while the layer is visible. Master items stay.
- `hidden_base_objects` (default empty, omitted when empty) lists base-slide object ids hidden while the layer is visible. At most 500 entries (`MAX_HIDDEN_BASE_OBJECTS`) are allowed, and each entry must be non-empty and at most 4096 bytes (`MAX_HIDDEN_BASE_OBJECT_ID_BYTES`); exceeding these caps or storing an empty/whitespace entry is a validation error. Unknown ids produce a validation warning and are ignored. `hide_base_objects: true` still wins when set.
- `hide_when_timeline_ends` (default false) hides the layer after its `timeline_ends` triggers run. A zero duration does not auto-hide.
- `allow_seek` is `auto` (default), `yes` or `no`, and decides whether the learner's seekbar moves this layer's clock.
- `revisit` is `auto` (default), `reset` or `resume`, and decides what showing the layer again does to its clock and object states.
- Explicit `null` for `presentation`, `allow_seek`, `revisit` or `pause_base_timeline` has the same meaning as omission.
- `presentation` is `standard` (default, omitted when default) or `dialog`. A dialog layer is presented as a modal dialog: it pauses the base timeline and blocks clicks on the base layer and other layers (see `triggers.md` for the runtime rules).
- `dialog_label` is an optional id of an object on the same layer, used as the dialog's accessible name; omitted when unset.
- `dialog_description` is an optional id of an object on the same layer, used as the dialog's accessible description; omitted when unset.
- If `dialog_label` or `dialog_description` does not name an object on the same layer (a missing id, a base-slide object, or an object on another layer), validation reports a warning and the id is ignored at play time; it is never an error and never stops play or publish.

`Slide.player` is an optional struct of per-slide player overrides, omitted when unset. Its `next_requires` (same shape as `player.next_requires`) replaces the course rule on that slide. Its `show_bar`, `show_nav`, `show_submit`, `show_seekbar`, `show_menu`, `swipe_prev` and `swipe_next` (each true, false or unset) replace the course flags of the same name on that slide. `player.swipe_prev` / `player.swipe_next` default to true and are omitted when true, so old files load with swipe navigation on and stay byte-identical; `course.set_player {swipe_to_navigate}` sets both. A swipe still needs the navigation availability and the Next rule, exactly like the buttons (see `triggers.md`). On a draw slide they also apply to every question it draws; a bank slide's own overrides win over them. A `variable` rule must name a true/false variable. Under `videos_watched`, validation warns on YouTube/Vimeo `web` objects, on explicit slide overrides with zero video objects, and on non-editor-hidden videos that have no autoplay, no `new_window`, no learner controls, and no enabled `play_media`/`toggle_media` trigger. `CHROME_STRINGS` includes `nextLockedVideosTooltip` (`"Watch all videos on this slide to continue"`). It also holds rules that have no course-wide value: `auto_advance`, `uncounted` and `skip_in_review` (each omitted when false) and the conditions `next_when` and `previous_when` (the shape of a trigger's `condition`), see "Navigation rules of one slide" in `triggers.md`. `PlayerSettings::for_slide` is the one resolver of these overrides; `course.clear_slide_player_overrides` removes one (or all) on every slide. See "Player navigation modes" in `triggers.md`. Its `phone_layout` (`scale` or `column`) replaces `player.phone_layout` on that slide.

`Slide.revisit` uses the same `auto | reset | resume` values and applies when entering an already-visited slide. See `triggers.md` for the runtime rules.

`Slide.uid` is the slide's stable identity, in UUID text form, omitted when empty. Saved learner progress names slides by it, so it survives a course update: an id can be reused after a delete and a fresh import renumbers ids, a uid cannot. A slide with no stored uid uses one derived from the course id and its slide id (`Slide::effective_uid`), so courses made before uids existed stay byte-identical. The engine gives every scene or bank slide that a command adds (add, duplicate, paste, import, a free id reused) a fresh uid; edits, moves, undo and redo keep it, and a slide that only changed id keeps a stored uid. Fresh uids are derived from the course before and after the command, never from a clock or random source, so the same commands always build the same course. The Storyline importer derives it from the slide's Storyline GUID. A stored uid must be unique across scene and bank slides: two slides with different ids that share one get a validation warning (`duplicate slide uid`; a warning because a slide inserted from the template library keeps the uid it was saved with). Masters and templates are never played and keep none. See "Suspend and resume" in `triggers.md`.

### Groups

`Object.group: Option<String>` assigns an object to a group on its slide layer. It is omitted from JSON when the object is not grouped, so existing courses and golden files stay byte-identical. Plain authoring groups (without a `Group` record, or with `interactive: false` and no animations) are authoring-only: logic, render and publish ignore them, so `simulate` output does not change.

- All members of a group sit on the same slide layer, and their ids are contiguous in z-order.
- Grouping an object that already belongs to a group pulls the whole group in and flattens it; nested groups are not supported.
- A group id with only one member on a slide layer is a validation **warning** (it never blocks play or publish).
- `object.paste` and `object.duplicate` give the copies fresh group ids shared by the copies. `slide.paste` and `slide.duplicate` give recorded `Group`s fresh `grp-N` ids and point their members and any trigger that names an interactive group at the new ids. `layer.duplicate` does the same for the group records of the layer.
- Clicking any member selects the whole group. Double-clicking a member of a selected group focuses just that member for editing; clicking away clears the focus.

`Slide.groups` (for base-layer groups) and `Layer.groups` (for slide-layer groups) hold optional `Vec<Group>` records carrying group-level metadata, animations, and interactive button behaviour. Both lists are omitted from JSON when empty so existing courses stay byte-identical.

```json
{
  "id": "g-back",
  "name": "Back button",
  "interactive": true,
  "initial_state": "normal",
  "focus_order": 1,
  "description": "Returns to the previous slide"
}
```

| field | meaning |
|---|---|
| `id` | Matches `Object.group` on the group's members on this slide/layer. Valid ID (`1–128` chars of `[A-Za-z0-9_-]`), unique across all objects, layers and groups on the slide. |
| `name` | Optional display and accessible name. Default `""`, omitted when empty. |
| `interactive` | When `true`, the group acts as one interactive button sharing runtime and pointer states across all members. Default `false`, omitted when `false`. |
| `initial_state` | Initial runtime state for an interactive group. Default `"normal"`, omitted when `"normal"`. Must be `"normal"`, `"hidden"`, `"disabled"`, or a state defined on at least one member. |
| `focus_order` | Optional author-set keyboard focus position (`Option<u32>`). Omitted when unset. |
| `description` | Optional accessible description override (`Option<String>`). Omitted when unset. |
| `entrance` | Optional entrance [`Animation`](#animation) for the whole group (`Option<Animation>`). Omitted when unset. |
| `exit` | Optional exit [`Animation`](#animation) for the whole group (`Option<Animation>`). Omitted when unset. |
| `emphasis` | Optional list of [`Emphasis`](#emphasis) animations played by the group (`Vec<Emphasis>`). Omitted when empty. |

Group timing and bounding frame are derived from member objects: the group's timing window runs from the minimum member `start_ms` to the maximum member `end_ms` (or open-ended if any member has `end_ms: None`), and its frame is the union of member frames. Non-interactive animated groups (`interactive: false` with `entrance`, `exit`, or `emphasis`) are valid on slides, layers, and masters.

Validation rules for `Group` records and interactive groups:

- Every `Group.id` must be a valid non-empty ID, unique across all groups on the slide, and disjoint from all object and layer IDs on the slide.
- Every `Group` record must have at least one member object on its owning layer (`Slide.objects` for `Slide.groups`, `Layer.objects` for `Layer.groups`); zero members is a validation error.
- Group `entrance`, `exit`, and `emphasis` follow the same effect, duration (`1..=60000`), repeat (`1..=10`), count (`<= 8`), and timing-window checks as object animations.
- Interactive groups (`interactive: true`) are allowed on master slides (see Slide masters and templates). Non-interactive animated groups are allowed there too.
- Interactive group members must be visual objects (`shape`, `text`, `image`, `path`, `button`, `lottie`, `timer`, `progress_meter`). Input widgets (`text_entry`, `slider`, `dial`, `checkbox`, `radio_group`), `scroll_panel`, `web`, `audio`, `video`, `marker`, `table`, `chart`, draggable objects (`drag`), and question hotspot images or drag items are rejected.
- Triggers may target an interactive group ID in `Event::Click`, `Event::HoverStart`, `Event::HoverEnd`, `Event::KeyPressed { object: Some(..) }`, `Event::StateChanges`, `Action::ChangeState`, and `Condition::ObjectState`. Plain (non-interactive) group IDs are rejected by trigger validation.
- For interactive group targets, `initial_state`, `Action::ChangeState`, and `Condition::ObjectState` accept `"normal"`, `"hidden"`, `"disabled"`, or any state defined on at least one member; `Event::StateChanges` also accepts any built-in state name.

### Slide masters and templates

`masters: Vec<Slide>` and `templates: Vec<Slide>` are omitted from JSON when empty, so existing courses and `simulate` output stay byte-identical. `Slide.master: Option<String>` names the master a slide draws under and is omitted when unset.

- A master is a slide with objects, groups, base-layer triggers and a background. It must not have layers, a question, or `draw`; validation reports these as errors. It may hold triggers, object states, interactive groups, and audio, video, Lottie, button, marker and input objects (interactive masters, M81).
- Master triggers go through the same checks as a slide's base-layer triggers, scoped to the master's own objects and groups: an event, action or condition naming an object or group that is not on the master is an error at `/masters/{i}/triggers/{j}/...`. Variable and slide-target references are checked against the course.
- A master trigger must not use `timeline_reaches` with a `cue` (a master's own `cue_points` never play; a time in ms is fine), `choice_selected` or `submit` (a master has no question): each is an error at `/masters/{i}/triggers/{j}/when`, and the engine refuses such an edit.
- A playing master video's cues must fit the timeline of every slide using the master: a cue past a using slide's `duration_ms` is an error at that slide's `.../master`, naming the master, the video, the cue and the slide. A slide that hides the master's graphics (below) never takes the video, so it is exempt from this check.
- `hide_master_graphics` (bool, default false, omitted when false) on a slide leaves its master's objects off that slide: none are drawn, and at play time none of the master's playing objects or groups are copied onto it, and none of the master triggers that name a master object or group (as event object, action target, condition object, or `Timer.<id>.Remaining` timer) are copied either. Master triggers that name no master object — slide-level ones such as a `timeline_starts` that sets a variable or jumps — still play on a hiding slide. The master's background still applies (its colour and `background_fill`, as pinned in [Slide backgrounds](#slide-backgrounds)). `slide.update {slide, hide_master_graphics}` sets it in one undo step and refuses a slide with no master (or a missing one); the editor's Design ribbon checkbox and Slide inspector checkbox are disabled with that reason. PowerPoint import maps a slide's `showMasterSp="0"` to `hide_master_graphics: true` (the imported slide's master shapes are not flattened onto it, as before). Validation still checks the master's triggers on the master itself, so a hiding slide whose master triggers name its objects is accepted, and the resolved course validates cleanly.
- A master object *plays* when any of: it has `states`, `motion_paths`, or an `initial_state` other than `"normal"` and `"hidden"`; its kind is audio, video, Lottie, button, marker or an input widget; it is draggable (`drag`); it belongs to an interactive group; or a master trigger names it (as event object, action target or condition, or as the timer of a `Timer.<id>.Remaining` variable). If any member of a group plays, the whole group and all its members play; a scrolling panel plays with its members and they with it; a playing draggable takes its drop targets. At play time (`Course::for_play`), the master's triggers are prepended to the triggers of each slide using it and its playing objects and groups are copied onto that slide as base-layer objects. Master objects that do not play stay on the master and are drawn under the slide as before. A course with no master triggers and no playing master objects is unchanged.
- Ids: a playing master object or group may share an id with an object, layer or group of a slide that uses the master (older files do). `for_play` renames the copy on that slide only, to `{id}_m`, then `{id}_m2`, `{id}_m3`… (the first not used on the slide, cut to 128 characters), and rewrites the references to it in the master triggers and groups copied onto that slide. New ids from the engine avoid the master link anyway, so renaming is rare. Resolving a valid course with `for_play` yields a course that validates cleanly.
- A master is drawn under the slide's own objects, before the base layer, and stays drawn even when a slide layer sets `hide_base_objects: true`.
- **Slide layouts (M88).** A **layout** is a master whose own `master` names another master, its **parent**. One level only: a layout's parent must be a top-level master (one with no `master` of its own). A link that is not a valid layout link — a missing parent, a parent that has a parent of its own (a deeper chain), a link to itself or a cycle — is a **warning** at `/masters/{i}/master`, never an error, so a file that loads today keeps loading; such a master draws and plays as a plain master with no parent. Resolution follows at most one link (`Course::layout_parent`, `Course::master_chain`, `Course::slide_masters`), so a hostile file cannot loop. A slide may name a top-level master or a layout (`slide.set_master` takes either). Under a slide that names a layout, objects draw parent master first, then the layout, then the slide's own. Background: the slide's, else the layout's, else the parent's, else the theme's (`Course::slide_background`, `slide_background_fill`: at each level a fill wins, and a colour set at a level hides the fills below it). `hide_master_graphics` on a layout hides its parent's objects on that layout and on every slide using it; on a slide it hides both the layout's and the parent's objects. Backgrounds always apply. A slide fills a placeholder of its layout, and of the parent when the layout has no object with that id (`slide.fill_placeholder`); `slide.reset_to_master` resets against the layout first, then the parent. A layout and its parent should not share an object or group id (a warning names the id): animations and clicks look an id up in the layout first. Neither importer writes master-to-master links, so no existing course draws parent objects twice. Engine: `master.add_layout {master, title?, id?}` returns `{id}` (a new empty layout right after its parent's family; the parent must be a top-level master), `master.duplicate_layout {layout, title?}` returns `{id}` (a copy with fresh object ids under the same parent), `master.update {master, preserve?, hide_master_graphics?}` sets the flags (`hide_master_graphics` only on a layout), and `master.delete` of a top-level master also deletes its layouts and clears the master on every slide using any of them (undo restores all). Publishing and XLIFF walk layouts as masters (`master/{id}/...`); the strings labels read `Layout "name"`.
- Master objects and master groups may carry entrance, exit, and emphasis animations and timing, just like slide objects. Each time a slide using the master starts (including when revisiting and resetting a slide, and when navigating between two slides that share the same master), master objects and master groups play on that slide's base timeline from time 0, using their own start times, end times, and durations (with an open `end_ms: None` running to the slide's duration). On a slide with `revisit: resume`, master objects follow the resumed base clock.
- Master objects that do not play (see above) never take a press, never join keyboard focus, carry no states (except `initial_state: "hidden"`, which hides them), and emit no events (including no `AnimationCompletes`). A master object's exit animation hides it once complete until the slide ends.
- A slide's background is its own, else its layout's, else its master's, else `theme.background`. `Course::slide_background` is the one helper every drawing path uses.
- A master is never reachable in play. `Course::play_slide` looks at scenes then bank slides, and `Course::slide_index` looks only at scenes; `Course::slide` and `Course::slide_mut` also find masters so object commands and canvas tools work on them unchanged. They never find templates.
- Slide ids are unique across scenes, masters, templates and banks.
- A warning is reported when `slide.master` names a master that does not exist; the slide then draws with no master.
- Scene slides and question-bank slides take a master. `slide.set_master` sets it on either, and clears it when `master` is omitted or null; `bank.move_slide` keeps the moved slide's master; `master.delete` clears the master on scene slides, bank slides and templates (undo restores it), and clearing a slide's master — by delete or by `slide.set_master` with a null master — also clears its `hide_master_graphics`, so no stale hide flag survives onto the next master. A bank slide naming a master that does not exist gets the same warning as a scene slide.
- `slide.reset_to_master {slide}` resets a scene or bank slide to its master in one undo step: it clears the slide's `background` and `background_fill` (so the master's, else the theme's, shows) and its `hide_master_graphics` (reset means back to the layout: master graphics show again) and, for each base-layer object whose id matches a master object of the same kind — or matches a master placeholder the object validly fills (`PlaceholderKind::matches_kind`, so a content placeholder filled with a picture resets too) — restores the master's frame, rotation, flips, opacity, shadow, glow and kind-specific formatting, keeping the slide object's own content (text, labels, sources, choices, table cells, path points). A filled placeholder (below) is such an id match, so reset works on filled placeholders: their frame and formatting go back to the placeholder's; on text objects the per-run formatting overrides are cleared while the text and any links stay. State frames follow the restored frame. Objects on slide layers, timing, other state properties and triggers are untouched, and a slide with no master (or one naming a missing master) is an error. It returns `{master, reset}` (the master id and how many objects were restored).
- `pack` (string, omitted when empty) on a master or layout a theme pack brought: `<pack id>|<its id in the pack>|<print of what was brought>` (M110, `theme.apply_pack`, `docs/spec/theme-pack.md`). The same pack applied again updates that master only while it still matches the print. Copying a master or slide clears it. As with any new slide field, a CourseCraft older than this refuses a course that carries it.
- **Bringing a layout (M110).** `slide.paste {slide, layouts?, guides?}` takes the layout the slide used and that layout's slide master, and the guides that were on that slide alone. A layout is treated as a built-in design only when it is still the unedited built-in drawing and the destination course draws that design the same way; otherwise (edited built-in designs, different theme packs, different themes or sizes) it travels with the slide like any other layout: reused when the course already has an equal one under an equal slide master, else copied once (links to text styles the course lacks are dropped, the text keeps its look). Without `layouts`, a missing built-in design id is created in the destination theme and any other missing master is cleared from the slide. Saved templates keep their layout in the file's `masters`; files saved without it still open.
- `preserve` (bool, default false, omitted when false) on a master keeps it when unused masters are deleted; it is an error on a slide or template. `master.update {master, preserve}` sets it in one undo step (`preserve` is optional when `hide_master_graphics` is given). `master.delete_unused {}` removes, in one undo step, every master nothing keeps — unpreserved, and not reached from a preserved master, a scene slide, a bank slide or a template, following each kept master's own `master` link to a fixed point (`Course::unused_master_ids`, so a chain or cycle of unused masters all go in one run) — except preserved ones, and returns `{removed: [ids]}`; nothing to remove returns an empty list. The editor's Preserve toggle is on the Slide Master ribbon, preserved masters carry a lock mark in the masters panel, and the panel's **Delete unused masters** action asks first, listing how many.
- **Placeholders.** An object on a master may carry `placeholder` — `"text"`, `"picture"`, `"media"`, `"content"` or `"title"` — omitted when unset. A placeholder is master-only: it is a validation error anywhere else (a scene or bank slide, a template, or a layer), `object.add {placeholder}`, `object.update {placeholder}` (a kind string sets it, `null` clears it) and `object.paste` refuse it off a master, its object kind must match its declared kind (text and title hold text boxes, picture holds a picture, media holds a video, content holds a text box or a picture — an empty `src` on a picture or media placeholder is valid, because the slide that fills it supplies the file), a master holds at most one title placeholder, and no master trigger may name a placeholder. `master.add_placeholder {master, kind, frame?, id?}` adds one (a sensible default frame centred on the slide when `frame` is omitted) and returns `{id}`; `master.set_title_placeholder {master, enabled}` adds or removes the master's title placeholder in one undo step and returns `{id}` (the placeholder's id, or `null` when there is none). `slide.fill_placeholder {slide, placeholder, kind?}` fills one on a scene or bank slide using the master, in one undo step: it creates a base-layer object with the placeholder's id and frame, copying a text placeholder's formatting (style, autofit, outline, named-style link) for a text fill, prefilling a title placeholder's text box with `""` when the slide has an automatic name (`""`, `"Untitled"`, `"Untitled slide"`, or `"Slide <digits>"`) or with the slide's custom title otherwise when no `kind` is given (a supplied text `kind` keeps its own text, even empty: the editor fills a clicked placeholder empty), and taking the caller's `kind` for a picture (`image`), a media video (`video`) or a content choice (text box or picture; omitted means a text box). A slide counts a placeholder as filled when it has an object with that id, and filling refuses cleanly when it already has one. A placeholder itself is never drawn, hit-tested or played on a slide — in the player, in publish, in thumbnails and offscreen renders alike — and resolution (`Course::for_play`) never copies it or a trigger naming it onto a slide; in the editor it draws only as a dashed hint (its kind label in Master View, a click hint on a slide that has not filled it). A text or title placeholder's hint sits where its text will go: inside its insets, at its horizontal and vertical alignment; other kinds centre it.
- **Places (M110).** A layout's (or master's) placeholders are the **places** a slide's content sits in. A base-layer object of a scene, bank or template slide may carry `place`, the id of the place it fills when that differs from its own id; without it an object fills the place with its own id, so courses that never changed design save byte-identically. An empty string (`place: ""`) marks a design leftover that stayed when a smaller design had no room (`leftovers: "keep"`): it claims no place on the current layout and waits to enter a fitting free place on a later design, while objects added by hand (no `place`) on a slide with linked or waiting content stay out. Every reader of that rule (placeholder hints, title lookups, fill, hide, reset, placeholder edit propagation, question layout) asks `Slide::place_claimants` / `place_filler` / `place_is_filled`. When two objects claim one place, one with an explicit `place` wins over an id match, and among explicit claimants the first in z order. `place` on a master, a slide layer or a feedback layout is a validation error; a non-empty `place` the slide's design does not have, a `place` whose placeholder expects a different kind of content (`PlaceholderKind::matches_kind`), `place: ""` on a slide with no master, and a second claim on a place (including an id-matched object shadowed by an explicit `place`) are warnings. It has no effect at play time and publish keeps it. Setting the master to none, deleting the master, switching to a master without a matching place (`slide.set_master`), or changing an object's kind (`object.update`, `object.replace_with_picture`) so it no longer matches its placeholder clears it. Duplicating a slide, templates and bank moves keep it; `object.duplicate` and layer paste drop it, and `object.paste` keeps it only when the place exists, is free and matches the object's kind (`PlaceholderKind::matches_kind`). `slide.fill_placeholder` returns `{id}`; when the place's id is already an object filling another place, the new object takes a fresh id and carries `place`.
- **Changing design (M110).** `slide.set_design {slides, design, leftovers?, sizes?}` gives scene or bank slides a layout (`design`; a top-level master is refused) in one undo step and moves their content into its places. `leftovers` is `"refuse"` (default: if any slide's content does not fit, nothing changes and the error names the slide and what does not fit) or `"keep"` (what does not fit stays where it was). `slide.design_fit {slide, design?}` answers the same question read-only, for one design or all. The rules are fixed, with no scoring (`coursecraft_course::design_fit`):
  1. Content is the base-layer objects filling a place of the current layout plus any waiting leftovers (`place: ""`); a slide with none (no layout, or nothing linked or waiting) offers its free text boxes, pictures and videos that are not locked, grouped, in a panel, draggable, hidden, on a motion path or used by the question. The title is then the object filling the title place, else the one named as the slide's title, else one named "Title", else one with a heading text style (built-in or custom), else the topmost text box.
  2. The title goes to the title place; with no title place it is text. With no title content the title place stays empty.
  3. An object whose place id exists on the new design with a matching kind keeps that place.
  4. The rest go in reading order (rows top to bottom, then left to right, right to left in right-to-left courses; ties by z order) into free places in reading order: the exact kind first, then content places. Text never goes into a picture place. On a question slide only the title and pictures or videos move, one body place is left to the question, and the question layout applies as before.
  5. Empty text boxes nothing refers to do not count; left over, they are removed. Nothing else is deleted or hidden, and other objects do not move.

  A moved object takes the place's frame, rotation, flips, opacity, shadow, glow and text box formatting (states move with the frame); ids, timing, animations, triggers, states, alt text, descriptions and focus order stay. Bold, italic, underline, strike, super and subscript, links, highlights and lists are kept; font, size, colour and weight on the whole text give way to the place's, and on part of the text are kept (a partial size scales with the base size). Pictures and videos are never distorted: they are centred inside the place at their visible proportions, except that an uncropped, unshaped picture in a place touching two or more slide edges fills it, cropped evenly from the centre with `crop` (this needs the picture's size in `sizes`, `{src: [width, height]}`; without it the picture is fitted inside and reported in `fitted_inside`). A picture that already has a crop or shape mask keeps it untouched and is fitted inside the place. Leaving such a place undoes a crop that `slide.set_design` made itself only when the size is known and the crop is exactly that one; otherwise the crop stays. `hidden_placeholders` keeps removals the new design has, and `hide_master_graphics` stays as set. It returns `{slides: [{slide, stayed, removed, fitted_inside}]}`. `slide.fill_placeholder` places a picture the same way when it is given the picture's `size`; without it the picture is fitted inside. A design's line spacing is copied to a filled text that brings no paragraphs of its own.
- **Built-in designs (M110).** Wherever `slide.set_design`, `slide.design_fit` and `slide.add_with_layout` take a layout they also take `builtin:<key>`. A design is an ordinary layout: placeholders (the places) and decoration that is locked, `decorative: true` and made only of shapes and paths, with the layout's `background` set to the theme's. It hides the parent master's own objects (`hide_master_graphics: true` on the layout), so only the design draws and none of the parent master's graphics or placeholders carry through onto it. It is drawn when first used, from the theme's colours and fonts of that moment, in proportion to the slide (a slide at least as tall as wide stacks), and mirrored for a right-to-left course. The twenty keys, in gallery order, are `cover-block`, `cover-band`, `cover-type` (Titles), `section-fill`, `section-number` (Sections), `margin-title`, `text-panel` (Content), `two-cards`, `three-cards`, `two-columns`, `compare` (Columns), `picture-edge`, `picture-top`, `picture-full`, `picture-pair` (Pictures), `quote`, `big-number` (Quotes and numbers), `steps-three`, `steps-four` (Steps) and `closing` (Closing); `design.list {}` returns each one's `key`, `design` (`builtin:<key>`), `title`, `group` and `places` (a count per placeholder kind).
  - The layout goes under the slide's top-level master (its own master, or its layout's parent), else the course's first top-level master, which is created when there is none. Each master family gets its own.
  - **Recognising it:** a layout under that master whose id is `design-<key>` or `design-<key>-<n>` is that design, however the author has edited it, and is reused. Otherwise it is added as `design-<key>`, or with the first free `-2`, `-3`, … when a slide, master, template or deleted slide has the id. No key ends in `-<digits>`.
  - Adding the layout is part of the command's undo step; a refused command adds nothing, and `slide.design_fit` changes nothing.
  - Text on a coloured panel takes the theme's text or background colour, whichever contrasts more. A panel uses the accent when that reaches 4.5:1, else the link colour, else another accent, else the second background.
  - Because a built-in design sets `hide_master_graphics: true`, the parent master's graphics and placeholders are both hidden on it, so no parent placeholder becomes a stray place.
  - **Theme changes.** `theme.apply` redraws a design layout whose objects and background still equal what the design would draw in the old theme (in either direction): it is replaced by the new theme's drawing, and the text on slides that carried the old place's colours and fonts follows. A layout the author has edited, or one drawn at another slide size, is recoloured like any other layout. The hover preview uses the same function.
  - **Right to left.** The mirroring is decided by the course language when the design is added. Changing the language later does not redraw existing layouts.
  - **Order.** A design's places are listed in the order they are read. Content put into places (by switching designs or `slide.fill_placeholder`) is stored in that order, so the learner's Tab and screen-reader order follow it; grouped objects never move and free objects never change their place in the stack relative to any picture (when reading order cannot be had without that, reading order gives way). When switching, side places (numbers, names, next steps, headings and captions) are filled after the main places, and on a design Text content may take a Text or a Content place.
  - `slide.set_design` returns the layout used as `design` in each entry of `slides`.
  - The text contrast checks count what a slide's masters draw under it as the backdrop of the slide's objects (unless the slide hides master graphics).
- **Removed placeholders.** `hidden_placeholders?` lists up to 256 unique, nonblank placeholder ids of at most 128 bytes each. An empty list is omitted. Masters and feedback layouts reject nonempty lists. An id missing from the visible layout and parent chain raises a warning, including when no master applies. `slide.hide_placeholder` removes an unfilled hint on one play slide. `slide.restore_placeholders` restores one id or all ids. Reset slide, clearing the master and deleting the assigned master clear the list. Applying a layout retains only removals defined by the new layout or its visible parent. Duplicate and paste preserve removals unless the destination lacks the master.
- **Slide title from slide content (`title_from_slide?`).** `Slide.title_from_slide: Option<bool>` (omitted when `None`, so existing courses stay byte-identical) controls whether a play slide's `title` follows the plain text of the base-layer object filling its layout's active visible title placeholder (`Course::slide_title_placeholder` / `Course::slide_title_object`). On question slides a separate filled title takes priority, otherwise the source is the prompt object’s text or the question prompt. This works without a layout. Question edits and replacements update the name in the same undo step. When `None`, a slide follows while its `title` is automatic (`""`, `"Untitled"`, `"Untitled slide"`, or `"Slide <digits>"`) or matches the title box's normalised text (`Course::slide_follows_title_box`); `Some(true)` follows and `Some(false)` keeps the author's chosen title. Title text is normalised by collapsing line breaks and whitespace runs to single ASCII spaces, trimming, and cutting at 200 characters (`MAX_SLIDE_TITLE_FROM_TEXT_CHARS`), keeping `%variable%` references as typed; blanking the title box keeps the slide's last non-blank title and preserves following. Editing the title box (`text.set`, `text.change_case`, `object.update`, `object.add`, `slide.fill_placeholder`, `course.replace`) updates `Slide.title` in the same undo step. `slide.update {slide, title}` stops following (`title_from_slide = Some(false)`) when changing to a different title; `slide.update {slide, title_from_slide}` sets `true`, `false`, or `null` (refusing masters/templates, and refusing `true` when the slide has neither a question nor a visible layout title placeholder), and setting `true` immediately copies the current normalised source text into `Slide.title` in the same undo step. Validation rejects `title_from_slide` on masters and `feedback_layouts` as an error, and warns on a play slide with `title_from_slide: true` and neither a question nor a visible layout title placeholder.
- Templates are authoring-only deep clones of a slide, including its objects, layers, triggers and question. They are never played or exported. Adding one to the course clones it with fresh ids using the same id remapping as `slide.duplicate`, keeping `slide.master`.

**Publishing.** Publish collects media from slides and from the masters in use (see below). Templates are stripped from the published `course.json`, and their media is not collected. A course with no templates and no unused masters publishes its `course.json` byte-identically.

**XLIFF.** Translation exports master titles, notes, object text, alt text, descriptions and state text under stable `master/{id}/...` unit ids. Templates are not exported.

A theme pack (`.cctheme`, [theme-pack.md](theme-pack.md)) carries slide masters, their designs and templates from one course to another.

**Publishing leaves out unused designs.** A published course holds only the masters and layouts that a scene slide or a bank slide (drawn or not) names, and the parents of those layouts. Templates and feedback layouts are not played, and `preserve` is an authoring setting, so neither keeps a master in a package. The media of the others is not packaged, clips on them are not encoded, and a font family only they use is left out with its faces. A review copy also keeps a master that a comment is pinned on. The course you edit is unchanged, and a course that uses all its masters publishes the same `course.json` as before. A package whose `course.json` got smaller is a new build (see [triggers.md](triggers.md), Resuming on another build): saved progress is carried over by slide identity.

### Feedback layouts

`Course.feedback_layouts` (optional, omitted from JSON when absent) is one hidden slide, id `feedback_layouts`, that holds the design of the feedback layers. It has no base objects, triggers, question, `draw`, master, groups or cue points, and its layers are only `correct`, `incorrect` and `try_again` (each at most once); a layer follows the rules of any slide layer. It is not a playable slide: it is never in a scene, the slide lists, menus, the Course Map, the published `course.json` (stripped, like templates) or any LMS data, and its media is not packaged.

The generated Correct card of a survey question (`likert`, `short_answer`, `essay`) says "Thank you!" and "Your answer has been saved." instead of "Correct!" and "That's the right answer."; changing the kind swaps these texts, unless the author has edited them.

New question feedback layers copy the layout of their kind (fresh object and group ids, the layer's own triggers pointed at the copies, layer settings kept) when it exists, and use the built-in default otherwise. Editing or deleting a layout never changes existing slides; `feedback_layouts.apply` replaces matching layers on request, including distinct choice layers for that result. The built-in layout is a centred dialog made of a panel, icon, heading (`dialog_label`), wrapped message (`dialog_description`) and button. Continue hides the dialog and jumps to the next slide in play order when one exists. Try again only hides the dialog. Both use ordinary click triggers. Opening a course leaves existing layers intact.

### Components

`Course.components[]` (omitted when empty, at most 500) holds the originals of reusable groups of objects. Each is a slide of its own whose `title` is the component's name, as a master is, so the ordinary slide and object commands edit it. It holds 1 to 500 objects and their triggers, and nothing else: no layers, question, `draw`, master, cue points, `preserve` or placeholder places. A group record with button behaviour or animation must cover every object. A component is never played, listed in a menu, or published.

`Slide.component_copies[]` (omitted when empty) names the groups on a slide and its layers that follow a component: `{group, component, parts, triggers?, moved?}`. `parts` maps an object id of the original to the object id on the slide; an empty value is a part the author deleted from this copy. `triggers` holds, for each trigger of the original in its order, the position of the copy's own in the trigger list of the slide or layer, or `null` when the author deleted it; the session keeps the positions right when triggers are added, moved, changed or deleted. A list of another length than the original's says nothing, and the triggers are then found by comparing them; a position that holds an unrelated trigger is ignored. `moved` lists the parts (ids of the original) the author moved apart from the rest of the copy. **A copy is a group of ordinary objects**, so the player, the renderer, the checks and publishing need to know nothing about components; publishing strips `components` and `component_copies`. Object ids of a copy are written once and never change, so saved learner progress keeps naming the same objects.

- **Expansion.** One function in `coursecraft-course` turns an original into the objects, group record and triggers of a copy. Links between the objects (triggers, drag targets, panels, connectors, spotlights, `Timer.<id>.Remaining`) point inside the copy, and a button set gets a name of its own per copy.
- **Following.** After an edit of the original, each copy is compared with the original before the edit. A value that was the same follows; a value that was different stays. This holds for each field of an object, for triggers, and for the group's own settings. The fill colour and the gradient or picture over it are one value. Lists whose entries have an `id` or a `name`, such as states, are compared entry by entry: entries the author added or changed stay, ones the author deleted stay away. A `name` replaced in place, in a list of the same length, is the same entry renamed: a state renamed in the original keeps the look it has in the copy, and the author's own triggers on it take the new name; a state renamed in the copy keeps its name there, and the original's triggers call it by that name in the copy. When the original gives a state a name that the copy already uses for a state of its own, the copy keeps both: its own one, and the original's under the name it had, which the copy's triggers go on using; from then on that state and those triggers are the copy's own and no longer follow. When a new or changed trigger of the original names a state the copy deleted, the copy gets the state back with the trigger. A state the original deletes, or a reset takes away, stays in the copy while something on the slide still names it. Resetting a part whose state the copy renamed brings back the original's name, and the triggers on the slide take it. Other lists of different length are one value. When a part becomes another kind of object, the copy takes the new kind whole. Frames follow by the distance the part moved, at the size of the copy. New parts are added beside their neighbours, removed parts go. The z order follows only when the original's changed and the copy still had the old one. Nothing marks a difference in the file: it is what differs. So a value of the copy that equals the original's new value is no difference any more, and follows from then on.
- **Where a copy stands** is the placement most of its parts agree on; between equals, the one that fits most parts exactly, then the one of a part not in `moved`. A part that does not fit it was moved inside the copy.
- **Copies in components.** A component can hold copies of other components, whose edits pass through it. It can never contain itself, directly or through others (an error). A copy of the outer component is one flat group.
- **Limit.** All copies of a course together hold at most 20,000 objects, deleted parts included, and 20,000 triggers of their components. An edit that would pass a limit, or add to a course that is over it already, is refused and changes nothing; other edits of such a course work.
- A record whose component does not exist, or whose group has no objects, is a warning; the objects play as they are.
- **Commands.** `component.create` saves the chosen objects of one layer, whole groups included, and leaves them as the first copy; only triggers that name nothing else go along. `component.insert` places a copy, `component.reset` makes a copy or one object the same as the component again (`aspects`: `text`, `picture`, `fill`, `visibility`, `other`; all of them for a whole copy also brings back deleted parts, the original's z order, and the component's triggers, each in place of the one the author changed), `component.detach` makes it ordinary objects, `component.rename` and `component.delete` act on the original (`copies`: `keep` or `delete`; copies on saved slide templates are always kept). Each is one undo step, and so is an edit of the original with everything that follows it. Ungrouping a copy, or grouping it with other objects, detaches it.
- **Copying.** Duplicating or pasting a whole copy, its layer or its slide gives one more copy; part of a copy gives ordinary objects. Duplicating a whole copy takes the triggers it has from the component along, changed ones as they are. `slide.paste`, `object.paste` and `layer.paste` take the originals in `components`, as they were when the copy was taken. `uid` tells whether the course has the same component; an id alone never does. If it has, the pasted copy is brought from the version it came with to the one here, as if it had followed the edits. If not, `slide.paste` brings the component, with those it holds, once (at most 500, and 32 inside one another). A copy whose component is missing from `components`, does not fit it, or is not here for pasted objects and layers, becomes ordinary objects; `detached` in the answer counts them, those inside the components that come along included. A trigger of the author's own that names a part the component no longer has is left out and counted in `skipped`. `ids` of `object.paste` includes the parts a copy gets from the newer version. A paste is refused, and changes nothing, when `components` holds an id or a `uid` twice, when a slide, layer, component or set of objects holds more than 500 copies, when a component that comes along would hold more than 500 objects or 1,000 triggers with its own copies brought up to date, when an id in a record is longer than 128 bytes, when the versions that copies are brought to hold more than 16 MiB of text together, or when the copies would pass a limit of the course; the limits are checked before each copy grows. A record without an object, or a second one for the same group, is ignored. Without `component_copies`, `object.paste` and `layer.paste` read the copies from `source_slide` in this course.
- **Text.** Find and replace lists the strings of components. Translation exports a component's text under `component/{id}/object/...` and leaves out the parts of copies that are the same as the component; import brings those along.

### Slide backgrounds

```json
{ "background": "#1B3A5C",
  "background_fill": { "type": "linear", "angle": 90,
    "stops": [{"color": "#1B3A5C", "position": 0}, {"color": "#4F86C6", "position": 1}] } }
```

- `background` is one colour. `background_fill` is an optional `FillStyle` (linear or radial
  gradient, picture, pattern) on slides and masters, omitted when unset, so a course saved
  without it loads and saves byte-identical.
- It is checked like a shape's `fill_style` (2 to 10 gradient stops, angle in `0..360`, a safe
  relative picture path), with issues reported under `background_fill`.
- The fill draws over the background colour, as one rectangle over the whole slide, and under
  every object, the master's included.
- `Course::slide_background_fill(slide)` is the fill a slide draws: its own; else, when the slide
  sets no `background` colour either, its master's. A colour on the slide hides the master's
  fill, so the colour chosen for one slide always shows.
- A picture fill is a media reference (`MediaRole::PictureFill`, owner
  `MediaOwner::SlideBackground`), so save, copy between courses and publish keep the file.
- `background_layers` stacks up to 6 (`MAX_BACKGROUND_LAYERS`) further rectangles over the
  background, bottom to top and under every object: `{color, fill_style?, opacity=1}`. A layer
  draws its `fill_style` in place of its `color`. The list is omitted when empty; entries past the
  limit are dropped on load. A layer's picture is a media reference like the fill's.
- `Course::slide_background_layers(slide)` is the list a slide draws: its own; else, when the
  slide has neither a `background` nor a `background_fill`, its master's. A slide's own layers
  draw over whatever background it has, its master's included. Contrast checks treat a
  background with a layer that shows as unknown, like one with a fill.
- `slide.set_background` takes `{slide, background?: color|null, fill_style?: FillStyle|null,
  layers?: [BackgroundLayer]|null}`, at least one of the three. Setting `background` without
  `fill_style` clears the fill; setting only `fill_style` keeps the colour. `layers` replaces the
  whole list, so a new order is the same list in that order; the other two leave it alone.

### Mouse cursor

A slide may set the mouse cursor shown over it (`cursor`, omitted when unset, so a course without one loads and saves byte-identical). There is no course-wide default cursor; the setting is per slide. It is a built-in kind or a picture:

```json
{ "cursor": { "type": "builtin", "kind": "crosshair" } }
{ "cursor": { "type": "picture", "src": "cursors/pointer.png", "hotspot_x": 3, "hotspot_y": 1 } }
```

- Built-in kinds are `pointer` (the normal arrow), `hand`, `crosshair`, `text`, `help`, `wait`, `not_allowed` and `none` (the pointer is hidden over the slide). Any other kind is rejected when the file loads.
- A picture cursor names a PNG or SVG under `media/` (`src` follows the same safe-relative-path rule as every other media source; any other extension is a validation error under `cursor/src`). `hotspot_x` and `hotspot_y` are in picture pixels (default 0, at most 8192); every host clamps the hotspot inside the picture it draws (`SlideCursor::clamped_hotspot`).
- A picture cursor is a media reference (`MediaRole::CursorPicture`, owner `MediaOwner::SlideCursor`), so save, copy between courses and publish keep the file, a missing file is reported like other missing media, and publish never re-encodes it (a re-encode would lose its transparency and move its hotspot). In the native player and the editor Preview the picture is drawn at the pointer at most 64×64 (larger pictures are scaled down, keeping their proportions), with the OS cursor hidden; while it has not loaded yet, the normal arrow shows. The published web player instead passes the picture to the CSS `cursor` (`url("media/…") x y, default`, with the hotspot and the arrow as fallback), so the browser sizes cursor images itself.
- `slide.update {slide, cursor}` sets it in one undo step; `cursor: null` clears it (back to the normal arrow and the usual hover cursors) and an absent `cursor` keeps it. The editor's Insert › Mouse dialog and the Slide inspector's Mouse cursor row dispatch the same command.
- Play-time rules (what shows over clickable objects, while dragging, and in Preview) are in [triggers.md](triggers.md#pointer-cursor).

### Question banks and random draw

`banks: Vec<QuestionBank>` is omitted from JSON when empty, so courses that use neither banks nor draw serialize exactly as before. A bank is `{id, title, slides}`, kept outside play order like masters. A scene slide may carry `draw: {bank, count}`, omitted when unset; at play time it is replaced by `count` questions picked at random from that bank (play-time behaviour is not part of this step).

| field | meaning |
|---|---|
| `draw.bank` | The id of the question bank to draw from. It must exist. |
| `draw.count` | How many questions to draw. At least 1 and at most the size of the bank. |
| `draw.always` | Bank questions (slide ids) every draw includes, as part of `count`. Omitted when empty. |
| `draw.never` | Bank questions (slide ids) this draw never picks. Omitted when empty. |
| `question.draw_group` | A name. Questions of one bank with the same name are drawn together or not at all. Omitted when empty; at most 128 characters. |

- Bank ids are valid names (1-128 chars of `[A-Za-z0-9_-]`) and unique among banks. Bank titles follow the same rule scenes use: they must not be empty.
- Every bank slide goes through the same checks as a scene slide, at path `/banks/{i}/slides/{j}`, including its `player.next_requires` rule (a variable that does not exist or is not true/false is an error). Slide ids are unique across scenes, masters, templates and banks.
- Every bank slide must have a question, and must not itself carry `draw`.
- A slide with `draw` must not have a question. Its `bank` must exist, and its `count` must be at least 1 and at most the size of that bank.
- Across the whole course, the `count`s drawn from one bank add up to at most that bank's size, so two draws from one bank never need the same question.
- `always` and `never` name questions of the draw's own bank, and no question or group is in both. The questions always included, whole groups counted, are at most `count`; two draws never always include the same question; and enough questions stay to fill `count`. Each of these is an error under `draw`. A `count` that groups kept together cannot make exactly is a warning that says how many the draw picks.
- Taking a question out of its bank takes it out of `always` and `never`; giving a draw another bank empties both.
- A masters or template slide must not carry `draw`.
- `Course::bank` finds a bank by id and `Course::bank_slide` finds a bank slide by id. `Course::play_slide` also finds bank slides after scene slides; `slides()` and `slide_index()` stay scene slides only. `slide` finds bank slides through `play_slide`, `slide_mut` also finds bank slides, and `all_slide_ids` includes bank slides.

### Accessibility checks

`Course::audit()` returns automated findings plus a fixed list of manual checks. It measures only what a tool can measure. Passing the automated checks does not make a course accessible, and CourseCraft never calls a course WCAG compliant. Master objects are audited too; a master finding names the master and uses the slide background fallback.

| Check id | Severity | Criterion | Rule |
|---|---|---|---|
| `course-title` | error | WCAG 2.4.2 | the course title is empty |
| `slide-title` | error | WCAG 2.4.2 | a slide title is empty |
| `alt-text` | error | WCAG 1.1.1 | an image that isn't decorative has no `alt` and no `description` |
| `control-name` | error / warning | WCAG 4.1.2 | error when a pointer target or button has no label text and no `description`; warning when a bare non-decorative video has no `description` or an interactive group has no label |
| `contrast` | error | WCAG 1.4.3 | text is below 4.5:1, or below 3:1 when large, against its measured background |
| `contrast-unknown` | note | WCAG 1.4.3 | the text sits over an image, a video, a gradient, a control, a table or an icon, or over a partly covering shape, or on a faded or gradient button, so a tool cannot measure it. Text over a control, a table, a marker or an icon that also fails on what is behind that object is a `contrast` error instead. Text over the base layer is measured without the objects its layer hides |
| `text-size` | warning | Best practice | text is under 16 slide px (12 pt) |
| `target-size` | warning | WCAG 2.5.8 (WCAG 2.2) | an interactive object is smaller than 24 by 24 slide px |
| `video-captions` | error | WCAG 1.2.2 | a video has no `captions` |
| `audio-captions` | warning | WCAG 1.2.1 | an audio object has no `captions` |
| `autoplay-control` | warning | WCAG 1.4.2 | autoplay audio or video has no trigger that pauses or stops it |
| `focus-order` | warning | WCAG 2.4.3 | two objects on a slide share a `focus_order` |
| `decorative-interactive` | error | WCAG 4.1.2 | a `decorative` object is a pointer target or button, a control or video, has a drag, is a question target, has an enabled `click`, hover or object `key_pressed` trigger, or carries a text link |
| `hotspot-alternative` | warning | WCAG 1.1.1 / 2.1.1 | a hotspot question has no labelled areas, only labelled correct areas, a labelled area whose centre is outside the hotspot image, or a labelled incorrect area whose centre lies inside a correct area |
| `timed-advance` | warning | WCAG 2.2.1 | a slide's base timeline or a timer automatically jumps, exits, or submits without a pause or reset control |
| `off-slide-objects` | note | WCAG 2.4.3 | one finding per slide when objects rest completely off the slide and no motion path, trigger or state can bring them onto it (a triggered relative path with `restart: continue` counts with its displacement added at every start); `objects` lists every id |

Large text is at least 24 slide px, or at least 18.66 slide px and bold (WCAG's 18 pt and 14 pt bold). Slide pixels are treated as CSS pixels; the player may scale text, so the measured size is a floor. Backgrounds are measured from the slide background and from shapes that fully cover the text frame, with sRGB alpha compositing. Images, videos and partly covering shapes make contrast unknown rather than guessed. So does a shape's own fill when its text can lie off the filled body, as in a ring, a frame or a star. Objects in an interactive group that starts hidden are not counted as background.

The manual list always accompanies the findings: whether the reading order makes sense aloud, whether alt text and descriptions say what matters, whether captions are accurate and include important sounds, whether anything relies on colour or on shape and position alone, whether timed content can be paused, and whether a real screen reader and keyboard pass has been done.

### Rich text runs

A `text` object can define formatted segments via `runs: [TextRun]`. When `runs` is non-empty, the displayed text is the concatenation of the runs, and `text` must equal that concatenation (the engine keeps them in sync; validator warns if they differ; renderer always uses `runs`). Each run may override `bold`, `italic`, `underline`, `size`, and `color`; a `size` is in slide px (the editor shows points by default, 1 pt = 4/3 px, or px per the Preferences text size unit); omitted overrides inherit from the paragraph `style`. An object without runs renders as a single run using `text` and `style`. Limits: at most 1000 runs per text object, and run sizes are clamped to 1–400 at render time.

Run formatting commands. `text.style_range` takes `highlight` (a colour, or `null` to remove it) and `shadow` (bool) with the other run fields. `text.clear_formatting {slide, object, start, end, row?, column?}` removes every run override in the range except `link`; `start == end == 0` means the whole text. `text.change_case {slide, object, start, end, case, row?, column?}` rewrites the letters of the range, run by run, and keeps run formatting and paragraph breaks; `case` is `sentence`, `lower`, `upper`, `title` or `toggle`. A character whose mapping changes the length (such as `ß` to `SS`) stays in its own run, so runs and text remain aligned. Both refit point text and Grow boxes like `text.style_range`, and each is one undo step. `text.set_paragraphs` also takes `number_scheme` (any scheme in the table under Paragraphs, or `null` for the level default) and `start_at` (`1..=99999`, or `null` for 1). A saved file may carry a larger `start_at`: validation gives a warning above 99999, not an error, and Roman schemes write digits for any number above 3999. The format painter (`object.apply_style`) gives the target the highlight and shadow that all runs of the source share, and removes the target's own.

### Paragraphs, links and autofit

`paragraphs: [Paragraph]` styles the `\n`-separated paragraphs of `text`. Entry `i` styles paragraph `i`; missing entries use the defaults and extra entries are ignored. The list is omitted when empty, so old files load and save unchanged.

```json
{ "direction": "auto" | "ltr" | "rtl",
  "list": "bullet" | "number" | "none", "level": 0..4, "line_spacing": 0.8..=3,
  "line_height": { "exactly": 1..=400 } | { "at_least": 1..=400 },
  "space_before": 0..=200, "space_after": 0..=200,
  "bullet": "★", "bullet_icon": { "name", "style"?, "path", "even_odd"? },
  "bullet_color": "#RRGGBB", "bullet_scale": 0.25..=4, "bullet_size": 1..=400,
  "number_scheme": NumberScheme, "start_at": 1..,
  "margin_left": 0..=2000, "indent": -2000..=2000,
  "tab_stops": [{ "pos": 0..=10000, "kind": "left" | "center" | "right" | "decimal" }],
  "default_tab_stop": 1..=2000 }
```

`list` defaults to `none`, `level` to 0, `line_spacing` to 1, and both spaces to 0; every default is omitted. `line_spacing` multiplies the row height, and the spaces are slide pixels above and below the paragraph. `line_height` (omitted when unset) replaces the multiple with a height in slide pixels: `exactly` makes every line of the paragraph that tall whatever its font size (a larger font overlaps the line above), and `at_least` makes every line at least that tall, taller when its font needs it. Empty lines take it too. `text.set_paragraphs` sets it with `line_height` (`null` removes it); setting `line_spacing` removes it. Bullets use `•`, `◦`, `▪` by level; numbers use `1.`, `a.`, `i.` by level and restart after a non-numbered paragraph or a level change. Editing text keeps the list aligned: a paragraph created by splitting copies the style it split from, and joining paragraphs keeps the first one's style. `text.set` and the editor do this automatically.

**Bullets and numbering fields** (all optional, omitted when unset, so old files open unchanged; an older CourseCraft refuses a file that uses the new ones):

| Field | Meaning |
|---|---|
| `bullet` | A custom bullet glyph for `list: bullet`: one character, at most 8 bytes, Unicode only. A symbol-font character (Wingdings, Webdings, Symbol) is stored as its Unicode equivalent and drawn with the bundled Unicode symbol font, so it looks the same everywhere. `None` uses `•`, `◦`, `▪` by level. A longer value is a validation warning and is cut to 8 bytes when drawn. |
| `bullet_icon` | A bullet drawn from a library icon: `{name, style?, path, even_odd?}`, the same self-contained data and limits as an icon object (`name` 1..=64 of `a-z 0-9 _`, `path` at most 64 KiB of SVG path commands, 24×24 box). Wins over `bullet`; the editor and `text.set_paragraphs` keep the two exclusive. Drawn as a square of the marker size on the middle of the lower-case letters, in `bullet_color`. |
| `bullet_color` | Marker colour (`#RRGGBB`/`#RRGGBBAA`). `None` uses the first run's colour. Applies to numbers too. |
| `bullet_scale` | Marker size as a multiple of the first run's size, `0.25..=4`. Wins over `bullet_size`. The window's Size % control writes this and clears `bullet_size`. Not scaled when the slide size changes (it is relative). |
| `bullet_size` | Marker size in slide pixels, `1..=400`. Kept for older files and PowerPoint `buSzPts`; a paragraph with only this shows it in the window as a percentage of its first run's size. |
| `number_scheme` | For `list: number`: `arabic_period` (`1.`), `arabic_paren_r` (`1)`), `arabic_paren_both` (`(1)`), `arabic_plain` (`1`), `alpha_lc_period` (`a.`), `alpha_lc_paren_r` (`a)`), `alpha_lc_paren_both` (`(a)`), `alpha_uc_period` (`A.`), `alpha_uc_paren_r` (`A)`), `alpha_uc_paren_both` (`(A)`), `roman_lc_period` (`i.`), `roman_lc_paren_r` (`i)`), `roman_lc_paren_both` (`(i)`), `roman_uc_period` (`I.`), `roman_uc_paren_r` (`I)`), `roman_uc_paren_both` (`(I)`). `None` uses the level default (`1.`, `a.`, `i.`). Roman schemes write digits above 3999. |
| `start_at` | First number, `1..`; validation warns above 99999. |
| `direction` | Reading direction: `auto` (the default, omitted) takes the direction of the paragraph's first strong character, a paragraph with none (empty, digits or punctuation only) inherits the previous paragraph's direction; `ltr` is always left to right and `rtl` always right to left. In an `rtl` paragraph `margin_left` and `indent` are measured from the right inset, the marker sits on the right of the text, and box alignment `left` means the start (right edge) while `right` means the end; `center` and `justify` behave as for `ltr`, except a justified `rtl` paragraph's last line is flush right. This is the reading direction, not the text's orientation on the slide (`direction` on the text style). `text.set_paragraphs` sets it with `direction`. PowerPoint import maps `a:pPr/@rtl="1"` to `rtl`, and on an `rtl` paragraph `algn="r"` means start alignment (stored as box alignment `left`); the most common `lang` on `a:rPr`/`a:endParaRPr` runs suggests the course language when the imported course has none. |
| `margin_left` | Where the text starts, in slide pixels from the box's left inset, `0..=2000`. Replaces the per-level step (24 px per level, plus one step for a list paragraph). Scaled with the slide size. In an `rtl` paragraph it is measured from the right inset. |
| `indent` | Where the first line starts relative to `margin_left`, `-2000..=2000`; negative hangs the marker to the left of the text. With a marker its left edge sits at `margin_left + indent`; without `indent` the marker keeps its place 6 px left of the text. On a paragraph with no marker a positive `indent` moves the first line right (a negative one is ignored). Scaled with the slide size. |
| `tab_stops` | Up to 64 explicit tab stops (`{ pos, kind? }`), sorted by `pos` (`0..=10000` slide px from the left inset). `kind` is `left` (default, omitted), `center`, `right`, or `decimal`. Omitted when empty. |
| `default_tab_stop` | Custom default tab stop interval in slide px (`1..=2000`); `None` uses `48` px. Omitted when unset. |

Out-of-range, non-finite or malformed values are validation errors (except the long `bullet`, a warning). Named text styles carry all of these fields. Markers drawn from a font that is not a shape in the hand-drawn set (`•`, `★`, `✓`, `➤`, `◆`, `■`, `□`, `●`, `○` and a few more) are moved so the middle of their ink sits on the middle of the lower-case letters.

A run may carry `link`, either `{ "type": "url", "url": "https://…" }` or `{ "type": "slide", "slide": "slide-id" }`. A URL must start with `http://`, `https://` or `mailto:`; a slide must exist. An invalid link is a validation error and is dropped by the renderer. Clicking a link in preview or the player runs the same effect as the `open_url` / `jump_to_slide` actions (see `triggers.md`), and does not fire the object's own click triggers. Links are underlined in the theme accent unless the run sets its own colour, are in the keyboard focus order after their object, and are announced as links on the web.

`autofit` is `none` (the default, omitted), `shrink`, `grow` or `scroll`. `shrink` lays the text out at full size and reduces the font scale until it fits, never below 40 %. `grow` ("Resize box to fit text") keeps the box width fixed and adjusts its frame height to fit the wrapped text (never smaller than one line) whenever text, paragraphs, or style are edited; it is authoring/model-only (the player draws the committed frame as stored). `shrink` applies to runs, list markers and paragraph spacing, and works on text objects and shape text alike. A shape's `text` uses the same `runs`, `paragraphs` and `autofit` fields. `scroll` is for text objects only: the learner scrolls text that is taller than the box (see [triggers.md](triggers.md#scrolling-text)); anywhere else it draws as `none`.

## Animations and Motion Paths

Objects may define entrance and exit animations, and one or more motion paths:
- `entrance`: `Option<Animation>`
- `exit`: `Option<Animation>`
- `motion_paths`: `Vec<MotionPath>`
- `emphasis`: `Vec<Emphasis>` (omitted when empty; at most 16)

```json
{
  "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "ease_out" },
  "exit": { "effect": { "type": "fly_in", "from": "right" }, "duration_ms": 500, "easing": "ease_out" },
  "motion_paths": [
    { "id": "path1", "points": [{"x": 0.0, "y": 0.0}, {"x": 200.0, "y": 0.0}], "duration_ms": 1000, "easing": "ease_out", "relative": true }
  ]
}
```

A curved path, turning to follow its direction, there and back:

```json
{
  "id": "path2",
  "points": [{"x": 0, "y": 0}, {"x": 200, "y": 0}, {"x": 200, "y": 150}],
  "controls": [[{"x": 80, "y": -60}, {"x": 160, "y": -40}], null],
  "duration_ms": 2000,
  "easing": "ease_in_out",
  "relative": true,
  "orient": true,
  "auto_reverse": true
}
```

- **Effects (`AnimEffect`):** `{ "type": id, ...options }`. The ids and the options each one takes come from the effect registry (`crates/course/src/effects.rs`, listed by the `animation.effects` command): 26 effects. Options: `from` (a side or corner: `left`, `right`, `top`, `bottom`, `top_left`, `top_right`, `bottom_left`, `bottom_right`), `shape` (`circle`, `box`, `diamond`, `plus`), `inout` (`in` closes from the edges, `out` opens from the centre), `spokes` (1, 2, 3, 4 or 8), `orientation` (`horizontal`, `vertical`) and `distance` (travel in slide pixels, 1–4000; `float_peek`, default 100, the menu offers 50, 100, 150, 200 and 300; `float`, default 40, the menu offers 20, 40, 80, 120 and 200), `turn` (degrees clockwise, 1–3600; `spin` and `spin_grow`, default 360, the menu offers 90, 180, 360 and 720). Each effect takes only some options and some values (`peek`, `float` and `float_peek` take sides only, `strips` corners only); a value the effect doesn't allow plays its default. `grow` and `wheel` also take an optional `from` side (`left`, `right`, `top` or `bottom`, no default, not offered by the Effect Options menu): with one they fly in from off the slide on that side while they play; without one, or with a corner (a warning), they play in place. Switching effects keeps that side when the new effect takes it. Editors write every option the effect takes, at its default when not chosen. The same stored id is used for `entrance` and `exit` (`fly_in` is shown as "Fly In" for entrances and "Fly Out" for exits). Unknown fields are refused when parsing. An unknown `type` (a file from a newer version) still opens: the validator warns and it plays as `fade`. An option the effect doesn't take is a warning and is ignored. `object.set_animation` refuses both.
- **Emphasis (`Emphasis`):** `{ "effect": { "type": id }, "start_ms": u32, "duration_ms": u32, "easing"?: Easing, "repeat"?: u8 }`. `start_ms` (default 0) is on the object's timeline; `duration_ms` (default 1000, 1–60000) is one pass; `repeat` (default 1, 1–20) passes play back to back; `easing` defaults to `linear` and is omitted then. Ids come from the emphasis registry (`EMPHASIS`, also listed by `animation.effects` under `emphasis`): `pulse`, `grow_shrink`, `teeter`, `spin`, `shake`, `heartbeat`, `jump`, `blink`, `transparency`, `darken`, `lighten`, `color_pulse`. An unknown id warns and plays as `pulse`; `object.add_emphasis` and `object.set_emphasis` refuse it. `object.update` with a new `timing.start_ms` shifts every emphasis `start_ms` by the same amount (saturating, never before the new start). `object.copy_animation` keeps each emphasis offset from the source start (an emphasis before the source start counts as offset 0) and clamps the pass into the target window. Deleting an object clears the id of a plain group (one without a group record) left with a single member.
- **Direction (`Direction`):** `left`, `right`, `top`, `bottom`, `top_left`, `top_right`, `bottom_left`, `bottom_right` (default `bottom`). For exits, `from` indicates the direction the object leaves toward. Transitions that move or wipe (`push`, `cover`, `uncover`, `reveal`, `wipe`) accept every value too (a corner moves or sweeps diagonally).
- **Easing (`Easing`):** `linear`, `ease_in`, `ease_out` (default), `ease_in_out`, `overshoot`, `bounce`, `elastic`.
- **Sequence (`Animation.sequence`):** `as_one` (default, omitted), `by_paragraph`, `by_letter`: how an entrance or exit plays over the object's text.
- **Paragraph starts (`Animation.paragraph_starts_ms`):** optional unsigned millisecond offsets from the object's timeline start, for a `by_paragraph` object entrance. The list may contain up to 2,000 offsets. Decreasing values warn and are sorted for playback. An absent or empty list uses even spacing. Exit, group, spotlight and question animations reject this field.
- **Duration (`duration_ms`):** default 500 ms for animations, 1000 ms for motion paths (allowed 1–60000 ms).
- **Motion paths:** anchor points (`Point {x, y}`). `relative: true` (default) means points are offsets from the object's current position; the first point should be `{0, 0}`, or the last one for a path that brings the object in from elsewhere to where it sits (the object is drawn at the first point while the path runs). `relative: false` means absolute slide coordinates. Limit: 2–100 points per path, at most 20 paths per object.
  - `controls` (omitted when empty): one entry per segment (`points.len() − 1`). `null` is a straight segment; a pair is the cubic Bézier's two control points, in the same space as `points` (offsets when `relative`, slide coordinates otherwise). Every control must be finite and within ±100 000, like the points; any other length than empty or one per segment is a validation error.
  - Presets: `object.add_motion_path` and `object.update_motion_path` take `preset` instead of `points` and `controls`: `line`, `arc`, `turn`, `circle`, `square`, `triangle`, `star`, `figure_eight`, `wave` or `spiral`, `size` pixels across (default 200, 1–10000). Only the resulting points and controls are stored, as offsets starting at `{0, 0}` (`relative` becomes `true`).
  - `start_ms` (omitted when absent): when the path starts by itself, in ms from the start of the object's slide or layer timeline, at most `MAX_TIMELINE_DURATION_MS`. Absent, only a `move_on_path` trigger starts it. `object.add_motion_path` takes it; `object.update_motion_path` sets it, and `null` removes it.
  - `clock` (`object` default and omitted, or `slide`): what `start_ms` follows when the object's own `timing.start_ms` changes. With `object`, `object.update` and `slide.sync_to_transcript` move `start_ms` by the same amount (never below 0 or past the longest timeline); with `slide` it stays. The value of `start_ms` means the same with both, so playback does not depend on `clock`. A course that uses `slide` is saved as `schema_version` 2.
  - `orient` (turn the object to follow the path), `reverse` (travel from the last point to the first) and `auto_reverse` (travel there and back, `duration_ms` each way) default to `false` and are omitted then. `restart` (`stay` default and omitted, `start_over`, or `continue`, from where the object is) controls what happens when the same path starts again on the same object; unknown values are rejected on load. A file without these keys loads and saves byte-identical.
  - `repeat` (1–1000, default 1 and omitted then) travels the path that many times per start. `speed_px_s` (1–10000, omitted when absent) times the path by speed in slide pixels per second instead of `duration_ms`, which is kept but not used. In `object.update_motion_path`, `speed_px_s: null` or a `duration_ms` without a speed goes back to the duration. Changing the slide size with its content scales the speed too.
  - `MotionPath::flattened()` turns a path into the polyline the runtime samples and the editor draws: the anchors, with each curved segment split into `MOTION_CURVE_STEPS` (24) straight steps, so at most 2 377 points. `MotionPath::run_ms()` is the whole run: `duration_ms` (or the length at `speed_px_s`), doubled with `auto_reverse`, times `repeat`. Runtime semantics are in `triggers.md` (Animations › Motion paths).

## Slide Transitions

Slides optionally specify a transition when navigated to:
- `transition`: `Option<Transition>`

```json
{
  "transition": { "type": "fade", "duration_ms": 500 }
}
```

- **Effects (`TransitionEffect`):** `fade`, `fade_black`, `push { from }`, `cover { from }`, `uncover { from }`, `reveal { from }`, `wipe { from }`, `split { orientation, inout }`, `zoom`, `shape { shape, inout }`, `clock { spokes }` (1, 2, 3, 4 or 8; default 1), `dissolve`, `random_bars { orientation }`, `blinds { orientation }`, `checker { orientation }`. Option values and defaults are those of `Direction`, `Orientation`, `InOut` and `RevealShape` (see Animations). The registry (`TRANSITIONS`) lists them in gallery order, each with the entrance effect whose options it takes.
- **Duration (`duration_ms`):** default 500 ms (allowed 1–60000 ms).

## Slide Notes

Slides optionally contain speaker / slide notes:
- `notes`: `String` (defaults to empty, omitted when empty).

## Hidden from the menu

- `hide_from_menu`: `bool` (default false, omitted when false). The player's slide menu lists no row for the slide. It still plays in order and can be reached by Next, Prev, `jump_to_slide` and other triggers. Questions drawn from a bank follow their draw slide: when every draw slide that draws from a bank is hidden from the menu, its drawn questions are hidden too.

When importing presentations from PowerPoint (.pptx), speaker notes defined on the slide's notes page body placeholder are imported into this field. The editor displays notes read-only in slide properties.

## Menu tree

`menu` is the author's own player menu: an outline that does not follow the scenes. Without it, or with no entries, the menu lists the scenes and their slides and `hide_from_menu` says which are left out; with it, the tree counts, and `hide_from_menu` still leaves a slide out of it.

- `numbered` puts outline numbers (1, 1.1, 1.2, 2) before the titles; `search` shows a search field over the menu.
- `entries` run top to bottom, at most 5,000. An entry belongs to the closest one above it with a lower `level`. A level is at most one more than that of the entry above, and at most 5; the first entry is at level 0.
- An entry with `slide` opens that slide, which must be in a scene; a draw slide stands for each question it draws. An entry with `url` (`http`, `https` or `mailto`) opens a link. One with neither is a section heading. An entry never has both.
- `title` is at most 2,000 bytes. A heading and a link need one; a slide's entry without one shows the slide's title, and follows it when it changes. Titles are texts of the course: they are translated (`menu/<id>/title` in XLIFF) and may hold variables.
- `access` says who can open the slide from the menu; unset, it follows `player.navigation`. Only an entry with a slide has it.
- `hidden` leaves the entry out of the player with all that is under it.
- Deleting a slide takes its entries out; what was under them moves up a level. A heading goes when every slide under it went and it has no link under it; a menu left empty goes. A publish of one scene or slide does the same with the slides it leaves out.
- `menu.create` starts from the scenes; its headings keep the translations of the scene titles.
- A slide added to the course is not added to the tree: `menu.add_missing` and the Player window say which are missing and add them.
- A player preset (`course.export_player`) carries how the menu looks, `menu {numbered, search}`, and not its entries: they name this course's slides. Importing it into a course without a menu of its own skips that part and says so. A theme pack carries neither.
- Importing a player preset leaves out every button step that runs JavaScript, and names it in `skipped`: a look from someone else brings no code into the course. A step whose web address is not valid, holds anything but printable ASCII, a backslash, or a host that is not a plain name or number with an optional port, is left out the same way. Other steps that open a web address come in, and the result lists the addresses in `addresses`.
- An exported player preset writes `version: 2` (`PLAYER_PRESET_VERSION`) and holds every part of `player` and `theme.player`, also those at their default. Import accepts versions `1` and `2`. A part an older preset does not know (your own buttons with their translations, the backdrop, the size, the learner's settings, the caption look, the own colours and so on) stays as the course has it; only a preset with a list of `buttons`, even an empty one, replaces them, and the result says how many went. The parts the first presets already had (`logo`, `cover`, `layout`, `mode` and the like) were left out at their default, so a missing one still means the default.

## Theme

`Course.theme` defines global visual styling (`accent`, `background`, `text`, `font`, `heading_font`, and `player`, see [Player layout and look](#player-layout-and-look)), skipped when equal to default values. `theme.player.mode` is `dark` (default, omitted) or `light`: it picks the colours of the player chrome around the slide (the ground, the menu drawer and side column, the end card); the bar keeps `bar` and `bar_text`. The editor's Light and Dark presets set `mode` with a matching bar (`#FFFFFF` / `#1D1D1F` for light, the defaults for dark) in one `course.set_theme` step (`player_mode`), and the colours stay free to change. `theme.heading_font` is an optional family name, omitted when absent: headings use it, and everything else uses `font`. Layout title placeholders and the Results slide title take their font from `heading_font` (falling back to `font`) when the slide is built; text already on a slide keeps its own concrete font. It follows the same naming rule as `font` (Inter or a course font, otherwise a validation warning at `/theme/heading_font`), and publishing embeds its font. `course.set_theme` takes `heading_font`: a string sets it, `null` or an empty string clears it; it joins the other theme keys in one undo step. `Slide.background` optionally overrides `theme.background` for an individual slide.

`theme.font_weight` and `theme.heading_font_weight` are optional weights from 100 to 900 in steps of 100. Both are omitted when unset. The body weight applies to legacy text that uses the theme body font. Text that names a theme family can inherit its weight, with the heading weight taking precedence when a separately configured heading family matches. A text style or run with its own weight, or text that draws bold, uses its own formatting. Built-in Normal Text and Heading 1–4 and new layout text use the weight for their respective roles. A heading can use a separate weight even when it shares the body family. Publishing requests both configured weights.

### Colour slots

A theme also carries nine optional colour slots alongside its three required base colours (`text`, `background`, `accent`): `text_2` (second text), `background_2` (second background), `accent_2` to `accent_6`, `link` and `visited_link`. Together these form the twelve named colour slots (`ThemeColorSlot`). Each optional slot is a colour string (`#RRGGBB` or `#RRGGBBAA`), omitted when unset, so files that do not use them save unchanged. Validation reports an invalid slot colour at `/theme/<key>`. Settings for the nine optional slots are accepted by `course.set_theme` (a colour string is normalised and sets it, `null` clears it), and all twelve slots are accepted by `theme.set_color_slot`.

Objects store plain colours and font names, not links to the theme. `theme.apply` sets theme values and rewrites every use of the old ones in one step. All colours are mapped at once, by exact RGB, keeping alpha. When slots share a colour the use decides: text tries `text`, `text_2`, `link`, `visited_link`, the accents and then the backgrounds; everything else tries the accents, the backgrounds and then the text and link slots. Slots that are set are tried before derived values. Text of the old body or heading font takes the new one (by title placeholder or heading style when both were the same family), and a weight moves only when it was the old theme weight. Pictures, palette entries, caption colours, the player bar (unless given) and colours that match no slot stay.

Every unset slot still has a derived value for pickers and rendering (`Theme::effective_slot`), never stored: `text_2` blends `text` toward `background` by 25 %; `background_2` blends `background` toward `text` by 6 %; `accent_2` to `accent_6` rotate the hue of `accent` by 30°, 60°, 180°, 210° and 330°; `link` is `accent`; `visited_link` blends `accent` toward `text` by 35 %. Short hex values are normalised and invalid base colours fall back to safe defaults instead of failing.

`theme.set_color_slot {slot, color|null, recolor?}` sets one of the twelve slots by key (`text`, `background`, `text_2`, `background_2`, `accent`, `accent_2`–`accent_6`, `link`, `visited_link`). With `recolor` true (the default), when the slot already had a valid concrete colour and the new colour differs in RGB, every object use of the old colour in the course is replaced, keeping each use's alpha exactly as `course.recolor` and `theme.set_palette_color` do; the edit is one undo step. It returns `{changed, ambiguous}`: `changed` counts the object uses replaced, and `ambiguous` is true only during a recolouring call when another of the eleven theme colour slots or a palette entry also had the old RGB — that other value is never changed (only the target slot is set). Setting an unset slot or repairing an invalid stored colour recolours nothing (`changed: 0`, `ambiguous: false`), `null` clears an optional slot without recolouring (and is rejected on the three required base slots `text`, `background`, `accent`), and `recolor: false` updates only the slot (`ambiguous: false`). Unknown slot keys and invalid colours are rejected.

The `link` slot is the default colour of text link runs that have no colour of their own; when unset links use the theme accent (the previous behaviour). A run's own colour always wins. `visited_link`, when set, colours a link the learner has opened during this session (player state only); when unset links never change colour, and an explicit visited colour applies only to link runs with no colour of their own. See `triggers.md` (Text links). Themes keep all slots through save, load, import, merge and theme switching. PowerPoint import fills them from the theme part's `dk2`, `lt2`, `accent2`–`accent6`, `hlink` and `folHlink`; Storyline import fills the matching slots from its master.

The contrast audit checks the secondary pair (`text_2` on `background_2`, using the derived value for whichever half is unset) and explicit `link` / `visited_link` colours against the theme background at 4.5:1; link runs with no colour of their own are checked against the effective link colour.

### Palette

`theme.palette: [{ "id", "name", "color" }]` is a list of named colours, at most 12, omitted when empty. It is an authoring aid: the renderer and player never read it; objects keep concrete colours. `theme.set_palette_color` changes a palette colour and, by default, every use of its old colour in the course. A use is matched on its six RGB digits after normalising (`#abc` becomes `#AABBCC`, case ignored); each use keeps its own alpha, so an 8-digit `#RRGGBBAA` stays 8-digit with the same `AA`. Colours that do not parse are left alone. `course.recolor {from, to}` does the same replacement without a palette entry, and also recolours palette entries. Duplicate palette ids, bad ids and colours that are not `#RRGGBB` or `#RRGGBBAA` are validation errors.

### Named text styles

`Course.text_styles: [{ "id", "name", "style", "paragraphs"? }]` holds up to 50 named styles. `style` is a full `TextStyle` (font, size, colour, bold, italic, underline, strikethrough, baseline, letter spacing, align, valign). `paragraphs` is optional paragraph formatting (line spacing, space before and after, and a list kind and level that are applied only when not the default). A text object may carry `text_style: <id>`, a link to a style; the field is omitted when unset. Like the palette, a style is an authoring aid: the object's own `style` and `paragraphs` are what render, so the renderer and player ignore the link.

Applying a style copies it into the object's base style and sets the link; per-range overrides in `runs` are kept unless `clear_overrides` is set. Changing a linked object by hand keeps the link, and the editor marks it "modified". `text_style.update` rewrites every linked object in the course, hand-changed ones included, and keeps per-range overrides. `text_style.delete` unlinks objects and leaves their look unchanged. A link to a style that does not exist is a validation warning, not an error, and the object keeps its own look.

Every course also offers five built-in styles with reserved ids: `normal` (Normal Text), `h1`, `h2`, `h3` and `h4` (Heading 1 to 4). A course holds one in `text_styles` only once it is changed (or imported); until then its default look comes from the theme: Normal Text is `theme.font` at 20 px, and the headings use the heading font (`theme.heading_font`, else `theme.font`) at 48, 40, 32 and 28 px with space before and after of 32/16, 24/12, 16/8 and 8/8 px, all in `theme.text`. A link to a built-in is never missing. A built-in sets the type only (font, size, colour, weight, italic, underline, strikethrough, baseline, letter spacing, and its paragraph spacing): applying one keeps the box's alignment, wrap and insets, and "modified" compares only those parts. `text_style.apply` with a built-in id applies its current look without storing it; `text_style.update` stores it first. `text_style.delete` on a built-in drops the course's version, so it returns to its default look, and its boxes stay linked (the result says `"reset": true`); it cannot be removed, and deleting one the course does not hold fails.

### Text by list level

`text_levels[]?` on a master or a layout (omitted when empty; at most 5, for the paragraph levels 0 to 4) gives the look of its text by list level: `{font?, size?, color?, list?, bullet?, bullet_color?, margin_left?, indent?}`, with the meaning and limits these fields have on a run or a paragraph. A field left out is as on the first level, and on the first level as the text place has it. `bullet` is read only with `list`. A layout without its own takes those of its master. Anywhere but on a master the field is a validation error.

Like named text styles, the levels are for the author: each text carries its own look, and neither the renderer nor the player reads them. They reach the text and content places of the master and its layouts, and the text boxes that fill those places on slides, bank slides and templates; not titles, not text boxes that fill no place, and not slides that hide the master's graphics.

- `master.set_text_levels {master, levels}` replaces the levels and, in the same undo step, moves that text to the new look. It goes field by field and level by level: a value that is still the one the old levels gave moves, and one the author changed stays. The result counts the texts (`{master, texts}`).
- `text.set_paragraphs` with a `level` gives the paragraphs the look of the new level in the same way.
- **Another layout or master.** `slide.set_design`, and a slide pasted under a slide master with other levels, move the text from the levels it had to those it finds: what the author changed stays. `slide.set_master` gives the text the formatting of its new place, as it does without levels, and then the look of each level; a list the author changed stays. `slide.reset_to_master` gives every paragraph the whole look of its level, its list included.
- A level taken away again leaves the first level's text as it is, because its place has that look by then.

## States

`normal` is the object itself; never redefine it. Every other state is a `StateDef` of property overrides:

- `name` (required), `fill?`, `text?`, `src?` (for `image` / `video`; empty or absent keeps the base picture, base `alt` is kept), `description?` (the text alternative while the state is the runtime state; unset or blank keeps the object's own `description` or `alt`; translated as `state/<name>/description`).
- Widened visual overrides (omitted when `null` / inherit): `fill_style?`, `outline?`, `text_style?`, `runs?`, `paragraphs?`, `autofit?`, `opacity?` (clamped `0..=1` on load), `shadow?`, `glow?`, `crop?`, `image_shape?`, `rotation?` (normalised `0..360` on load), `flip_h?`, `flip_v?`, `scale?` (a size factor about the object's centre, 1 = unchanged; clamped to `0.1..=5` on load, omitted when unset; validation rejects a value outside that range), `frame?` (`Rect {x, y, w, h}` in slide coordinates, omitted when unset; width and height clamped to `1..=100000` and coordinates to `±100000` on load. Overflow saturates at the corresponding bound. Validation warns about load adjustments and rejects invalid values constructed in memory. State creation and patch commands reject overflow and clamp finite values).
- When the editor moves or copies an object, its state frames move by the same distance. Resizing Normal scales each state frame’s offset from Normal’s top-left and its dimensions along each axis, within the frame limits (Normal dimensions below `1 px` are floored at `1 px` when computing the per-axis scale ratio so sub-pixel resizes stay bounded and reversible). If either frame has a zero or non-finite dimension, the editor only translates the state frames.
- Tri-state clear flags for nullable properties (`clear_fill_style`, `clear_outline`, `clear_shadow`, `clear_glow`, `clear_crop`, `clear_image_shape`, omitted when `false`): `None` + `false` inherits from lower layers; `Some(v)` + `false` overrides; `None` + `true` explicitly clears Normal's property. Setting both a field and its `clear_*` flag is a validation error. All new fields have `#[serde(default)]` and `skip_serializing_if` so pre-M29 files round-trip unchanged, while 0.3.x refuses unknown M29 fields loudly (`deny_unknown_fields`).
- `extras` (omitted when empty): up to 16 (`MAX_STATE_EXTRAS`) visual-only `StateExtra` items rendered relative to the parent object's unrotated top-left `(0, 0)` while the state is active. Each `StateExtra` has `id` (`1..=128` `[A-Za-z0-9_-]`, unique within the state), optional `name`, `kind: StateExtraKind` (`shape`, `image`, `text` — including optional `point_text?` — or `path` without `connector`/`start_glue`/`end_glue`), `frame` (negative `x`/`y` or overhanging extents allowed; positive finite `w`/`h`), `rotation` (`0..360`), `flip_h`, `flip_v`, `opacity` (`0..=1`), `shadow?`, and `glow?`.

Built-in names have player meaning:

| state | meaning |
|---|---|
| `hidden` | not drawn, not clickable (needs no definition) |
| `disabled` | drawn, swallows clicks |
| `visited` / `selected` | set automatically after a click (see `triggers.md`) |
| `hover` / `down` | applied by the renderer while hovered or pressed, layered over the current runtime state (`down` wins over `hover`; skipped in `disabled` or `hidden`) |

Any other name is a custom state you change with `change_state`.

`Object.state_transition_ms` (omitted when 0, clamped `0..=2000` on load) is how long the object eases between looks when its state, hover or press changes; see "Smooth state changes" in `triggers.md`.

Validation warns about state names that match a built-in state only after ignoring case, whitespace, or invisible/control characters (unless an enabled `change_state` trigger on the same slide, its layers, or its master targets that object and state), and always warns about control characters in any state name or state names made only of invisible characters. Matching at play time remains exact.

Buttons placed in the editor, including generated Submit and Finish buttons, start with four theme-derived `StateDef` entries (`coursecraft_course::default_button_states`) derived from `theme` and the button's base `fill` (falling back to `theme.accent` or `#2563EB` if invalid):
- `hover`: `fill` blended 16 % toward `#FFFFFF` (or 12 % toward `#000000` if the base fill's relative luminance is above `0.85`).
- `down`: `fill` blended 18 % toward `#000000` (or 18 % toward `#FFFFFF` if the base fill's relative luminance is below `0.08`).
- `visited`: `fill` blended 10 % toward `theme.text` (or `#334155` if `theme.text` is invalid or has relative luminance above `0.85`).
- `disabled`: `fill` blended 55 % toward `theme.background` (or `#FFFFFF` if invalid) with `opacity: 0.55`.

Validation limits and warnings: an object may have at most 32 custom states (`MAX_STATES_PER_OBJECT`), and state names are trimmed, non-empty, and at most 64 characters (`MAX_STATE_NAME_CHARS`). Redefining `normal` is an error; a name with leading or trailing space (only possible in hand-edited JSON, since commands trim) is a warning because trigger targets compare names exactly; defining `hidden` as a `StateDef`, exceeding 32 states, exceeding 64 characters, or placing states on a master slide object produces a validation warning (so older courses still open), while authoring commands refuse to create them.

## Questions

`kind` is one of `multiple_choice`, `multiple_response`, `true_false`, `fill_in`, `numeric`, `word_bank`, `sequence`, `matching`, `hotspot`, `drag_drop`, `likert`, `short_answer`, `essay`, `freeform`.

`accepted`, `numeric_answers`, `word_bank_distractors`, `pairs`, `regions`, `drag_items`, and `drop_targets` are omitted when empty. `word_bank_text` is omitted when empty. `case_sensitive`, `word_bank_reuse` and `return_if_wrong` are omitted when false. `hotspot_image` is omitted when absent. `markers` is omitted when `1`. `require_all_regions` is omitted when true. `snap_to_center` and `one_per_target` are omitted when true. `drop_states_on_submit` is omitted when false. `correct_when` and `input_object` are omitted when absent. `object_feedback` is omitted when empty. A course that does not use these fields serializes unchanged.

`frame` is an optional `{x, y, w, h}` in slide pixels, omitted when unset. Without it the prompt and the answer rows use the whole slide width: the prompt at (80, 60), 80 px high, and the rows from y = 160 down to 24 px above the slide's bottom edge, at most 900 px wide. With a frame, the prompt sits at the frame's top-left, as wide as the frame and at most 80 px high (30 % of the frame's height when that is less), and the rows follow 20 px below it, at most 900 px wide. All rows stay inside the frame: row height and gap shrink as for the default layout, using the frame's height. A frame with a non-finite value or a size that is not positive is ignored. Clicks, focus rings and the accessibility tree use the drawn rows, so they follow the frame. Set it with `question.set`.

`input_object` is an optional id of a base-layer text entry object that a `fill_in` question is bound to, omitted when unset: the player draws no fill-in row and grades the text typed in that object. On any other kind, or naming an object that is not a base-layer text entry, it is a validation error.

`prompt_object` is an optional id of a base-layer object that shows the prompt in its own style, omitted when unset. The player then does not draw the prompt: the answer rows start at the top of `frame` (or at y = 160 without a frame). A blank `prompt` (only spaces, or empty) is drawn the same way: nothing, with the rows from the top. `prompt` still names the question for the LMS record and assistive technology. An id that is not a base-layer object on the slide is a validation warning. Importers use it for a prompt box drawn by the source tool.

**Question layout inheritance.** All question kinds accept optional `layout_prompt_frame` and `answers_frame` rectangles and optional `prompt_style` and `answer_style` text styles. Creating a question, applying a layout or choosing Reset slide copies the visible unfilled title and body (Content first, then Text) frames and styles. A stored rectangle claims its placeholder and hides the empty hint. A separate filled title stays in place and keeps the prompt out of that box. A slide design does not take another text box for the title while the prompt is drawn: the prompt is the title, so the label of a drop target stays with its target. On a drag and drop or hotspot slide the design also moves the objects of the question, with the labels on them and the hotspot regions, into the body place as one block. A drag block keeps its size; a hotspot picture shrinks with its regions when it is too large. They stay where they are when they are inside already, do not fit, or one of them is locked, grouped or on a motion path. The place the answers get ends 12 px above a Submit button that would sit under them, unless less than 96 px would be left. Manual prompt, question and choice frames take precedence until Reset slide clears them. Editing a master refreshes existing inherited fields only. Missing fields stay omitted on save and old questions retain their positions.

**Question layout (placed prompt and answers).** The author can move the drawn prompt of every kind of question. For multiple choice, multiple response, true/false and likert questions each answer row can be placed too; the kinds that draw their answers as one block (fill in, numeric, short answer, essay, sequence, matching and word bank) place that block. The answers of a drag and drop, hotspot or freeform question are objects, placed as any object. All fields are omitted when unset, so older files are unchanged; validation rejects a choice's fields and `rows_frame` on the other kinds.

- `prompt_frame` (optional `{x, y, w, h}`): where the drawn prompt sits. Ignored while `prompt_object` shows the prompt or the prompt is blank. The automatic grid (and the room it keeps for the prompt) is not changed by it.
- `rows_frame` (optional `{x, y, w, h}`): where the answer block sits. It wins over `frame` and `answers_frame`, for the answers only. The rows fill its width and share its height (28 to 56 px each); a block as tall as its rows gives the same rows back, so moving it does not resize them. A typed answer's field takes the whole block. A long prompt still grows, and does not push a placed block.
- Choice `frame` (optional `{x, y, w, h}`): where that answer's row sits.
- Choice `object` (optional id of a base-layer `text` or `button` object): the object draws the answer text in its own style. The row takes the object's frame, the player draws only the radio or check mark at the left inside it (20 px, 12 px in), and a click on the object picks the answer. It wins over `frame`. The object keeps its own timing, so author it to match the question's.
- `time_limit_s` (on the question, any kind, omitted without a limit; 10 to 86400): seconds to answer it in, see triggers.md › Time limit of a question.
- `pick_on_slide` (multiple choice and multiple response only, omitted when false): the answers are the objects themselves, picked where they stand. No radio button or check mark is drawn, and an `object` may then also be a shape, picture, path, icon or Lottie animation. The choice's `text` is its name for a screen reader (used when the object has no text), the LMS and the reports. An answer without an `object` keeps its row, and validation warns.
- Frames are finite, within ±100000, with `w` and `h` above 0 and at most 100000; a frame that fails this is an error (and is ignored by the layout, which then uses the automatic slot). An `object` must be a base-layer text or button object, used by one choice only, not the `prompt_object`, with no click trigger and no `drag`; each is an error. A placed row that overlaps another row or leaves the slide is a warning. Slide resizing scales the frames.
- **The layout function.** `coursecraft_course::question_layout::question_layout(slide, w, h, order)` is the one place that resolves the prompt rect and every answer's rect (and its mark's rect). The renderer (drawing, hit areas, focus rings, review, offscreen), the accessibility tree, validation and the editor canvas all call it. An unplaced row takes the slot of its position in the display order, exactly as before (prompt at (80, 60, w − 160, 80); rows from y = 160, x = 80, width min(900, w − 160), 56 tall with a 16 gap, shrinking to fit), computed over all answers, so placing one row never moves the others. A placed row keeps its place when `shuffle` reorders the rest.
- Commands: `question.set_choice_frame`, `question.set_prompt_frame`, `question.set_rows_frame`, `question.set_choice_object` (each takes `null` to clear) and `question.reset_layout` (clears all four). Deleting an object clears it as a choice object in the same undo step; duplicating a slide points the copy's choices (and `prompt_object`) at the copied objects.

`timing` (`{start_ms, end_ms?}`, omitted when the rows show for the whole slide) and `entrance` (an animation, omitted when none) time the answer rows on the base timeline: they show from `start_ms` and play `entrance` as one block over `frame`. Before then the learner cannot pick a choice. `end_ms` must be after `start_ms`.

A choice may name a `feedback_layer` (a layer id on the slide, omitted when unset). For multiple choice and true/false, submitting that one choice shows its layer instead of the correct or incorrect layer (feedback by choice). A layer id that is not on the slide is a validation error.

**Answer pictures.** A choice may carry `picture` (`{src, alt}`, omitted when unset, so older courses and their JSON are unchanged): a picture the player draws with the answer in the generated answer row. Only multiple choice, multiple response, true/false and likert have generated rows; a picture on any other kind is a validation error, and changing a question to such a kind drops the pictures. `src` is a safe relative media path (`is_safe_media_path`) to an image (`is_image_src`: png, jpg, jpeg, webp, gif, svg, svgz); `alt` is plain text of at most `CHOICE_PICTURE_MAX_ALT` (500) bytes, defaulting to empty; each failure is an error. A choice drawn by an `object` does not draw its picture (the object draws the answer), which is not an error; the editor says so. The picture is a media reference with role `ChoicePicture` and owner `MediaOwner::ChoicePicture` (place "Slide N ▸ Answer picture"), so `media_references`, the media list, save pruning, clipboard media, the web player's prefetch and publish packaging (including the picture transcoding and the `src` rewrite) all include it, and a missing file fails a publish like any other picture. Command: `question.set_choice_picture {slide, choice, src|null, alt?}` (`null` clears; refused for the other kinds, an unsafe path, a non-image, or a long alt; one undo step).

Media on the question itself and on feedback layers needs no model field: they are ordinary `image`, `video` and `audio` objects on the slide's base layer or on a feedback layer, added by `object.add` (with `layer` for a feedback layer), edited by `object.update` and removed by `object.delete`.

`practice` (default false, omitted when false) marks a self-check question: it is answered, locked and given feedback as usual, but it adds nothing to `Course.ScorePoints`, `Course.ScorePercent` or the results, and the course quiz does not wait for it.

Each choice may carry `points` (integer, -1000..=1000, default 0). `scoring` is `all_or_nothing` (default), `per_answer` or `partial`; validation restricts which kinds each applies to. `Question::max_points()` reports the question's value.

**Scoring by choice.** `scoring: per_answer` (multiple choice, multiple response and true/false only) gives each choice its own `points`, negative ones included; the learner's score is the sum over the choices picked, never below 0 and never above `max_points()`. For multiple response `max_points()` is the sum of the positive choice points; for multiple choice and true/false it is the highest choice's points (0 when none is positive). The question's own `points` is not used under `per_answer`. `correct` and the feedback layers are decided as before, by the `correct` flags. `Question::set_scoring` is the one place the editors switch the mode: moving to `per_answer` while every choice is worth 0 gives the correct choices the question's `points` (multiple response: shared among them, the first taking the remainder) so the question is not silently worth nothing, and leaves already priced choices alone; a mode the kind does not offer is ignored. Warnings: a non-practice `per_answer` question worth 0 (no choice above 0 points: it counts for nothing in the score; a practice question is worth nothing on purpose and does not warn), and, for multiple choice and true/false, a correct choice worth fewer points than another choice.

**Feedback mode.** There is no stored feedback mode; `Question::feedback_mode()` reads the layer references: any choice with a `feedback_layer`, or a non-empty `object_feedback`, is by choice, else any of `correct_layer`, `incorrect_layer` or `try_again_layer` is by question, else none. `Question::set_feedback_mode` rewrites the references (by choice copies the correct layer onto the correct choices and the incorrect layer onto the others; by question and none also clear `object_feedback`; none clears every reference and deletes no layer). Deleting a layer or an object drops the `object_feedback` entries that name it. The `question.set_feedback_mode` command switches the mode in one undo step: for by question or by choice it first points the question at its correct and incorrect layers, reconnecting an existing layer with the generated name (`Correct`, `Incorrect`, and `Try Again` for the try again reference) that nothing points at before creating a missing layer, so switching to none and back keeps the author's layers instead of adding duplicates. An editor's "Go to" on a feedback layer is an ordinary `jump_to_slide` trigger on that layer, fired by `timeline_ends` of the layer.

| `kind` | rules |
|---|---|
| `multiple_choice` | `choices`: at least 2, exactly one `correct` |
| `multiple_response` | `choices`: at least 2, at least one `correct` |
| `true_false` | `choices`: exactly 2, exactly one `correct`. The editor creates ids `true` and `false` with texts "True" and "False"; the texts can be edited |
| `fill_in` | `choices` must be empty. `accepted`: 1–50 strings, each 1–500 characters after trimming. `case_sensitive` defaults to false. `input_object` (optional) names a base-layer text entry object on the same slide: the player then draws no fill-in row and grades the text typed in that object (see triggers.md). It is only allowed on `fill_in` and cannot also be `prompt_object` |
| `numeric` | `choices` and `accepted` must be empty. `numeric_answers`: 1–50 `{condition, value, upper?, tolerance?}` where `condition` is `equal_to`, `between`, `greater_than`, `greater_than_or_equal`, `less_than`, `less_than_or_equal` or `not_equal_to`, `value` is a finite number (the lower bound for `between`), and `upper` is a finite number present exactly for `between`, with `value` no greater than `upper`. `tolerance` (omitted when absent) is a finite number above 0, allowed only for `equal_to`: every number from `value - tolerance` to `value + tolerance`, both included, is then right. The learner's number is correct when it satisfies any accepted answer (see triggers.md). `question.add_numeric_answer`, `question.update_numeric_answer` and `question.remove_numeric_answer` edit the list. `how_many` (omitted when false, an error on any other kind): the learner gives a count, a whole number from 0 to 999999; validation warns about an exact answer that is not one |
| `word_bank` | `choices` and `accepted` must be empty. `word_bank_text` is a sentence or short paragraph (at most 4000 characters) with 1–20 blanks, each written as its correct word in braces (`The cat {sat} on the mat.`; the word is trimmed, 1–500 characters, and an unclosed, nested or empty blank or a stray `}` is an error). The bank is each blank's correct word in blank order followed by `word_bank_distractors` (each 1–500 characters after trimming), at most 40 words in all, so every blank's correct word is in the bank by construction. `word_bank_reuse` (default false) allows one bank word in more than one blank. Correct when every blank holds its correct word, exact and case as authored (see triggers.md); `partial` scoring awards the share of blanks correct. `shuffle` is ignored (the bank is shuffled every attempt) and **warns** if set. `question.set_word_bank_text`, `question.insert_word_bank_blank`, `question.update_word_bank_blank`, `question.remove_word_bank_blank`, `question.add_word_bank_distractor`, `question.update_word_bank_distractor`, `question.remove_word_bank_distractor` and `question.set_word_bank_reuse` edit it |
| `sequence` | `choices` are the items **in the correct order** (2–20). `correct` must be false; the validator **warns** if one is set. `shuffle` is ignored (the player always shuffles) and **warns** if set. `drop_downs` (omitted when false, an error on any other kind): each item stands in its own row with a list of the places 1, 2, 3… beside it, and the learner picks a place for each instead of moving the items |
| `matching` | `choices` must be empty. `pairs`: 2–20 `{id, left, right}` with unique ids and non-empty texts. The correct answer pairs each left with its own pair's right. `shuffle` is ignored and **warns** if set |
| `hotspot` | `choices` must be empty. `hotspot_image` names a base-layer `image` object on the same slide. `regions`: 1–20 `{id, shape, x, y, w, h, correct, label?}` in slide coordinates (`label` is an optional screen-reader label, omitted when empty). `shape` is `rect` or `ellipse`. At least one region is `correct`. Each of `x`, `y`, `w`, `h` is finite; `x` and `y` are within ±100000; `w` and `h` are greater than 0 and at most 100000. `markers` is how many markers the learner may place (default 1, range 1–10). `require_all_regions` (default true) makes the learner find every correct region: a marker must be in each correct region, and every marker in a correct region. When false, any set of markers that are all in correct regions is correct. Validation warns when `require_all_regions` is true and `markers` is less than the number of correct regions, because the question can then never be answered correctly. `question.set_markers` sets `markers`, `require_all_regions`, or both |
| `drag_drop` | `choices` must be empty. `drag_items`: 1–20 `{item, target?}`. An item without `target` is a distractor that belongs on no target; at least one item needs a target. `item` and `target` are ids of base-layer objects on the same slide. Item ids are unique. An item is not its own target and is not another item's target. `drop_targets`: 1–20 unique base-layer object ids that accept drops; every `drag_items` target is in the list (extra ids are distractors). No object is both an item and a drop target. `snap_to_center` defaults to true, `return_if_wrong` to false, `one_per_target` to true. A drag item may define the states `drop_correct` and `drop_incorrect`, which the player sets when the item lands on its own target or on another one; `drop_states_on_submit` (default false) makes the player wait for the submit, and a drop target may define `drag_over` to enter while a drag item is held over it (see triggers.md) |
| `likert` | `choices`: 2–11. No choice may be `correct`. A scale of labelled choices, pick one. Not graded and worth no points |
| `short_answer` | `choices` must be empty. One line of free text. Not graded and worth no points |
| `essay` | `choices` must be empty. Several lines of free text. Not graded and worth no points |
| `freeform` | Requires `correct_when`, a trigger-style condition checked against this slide's variables and object states (same rules and depth limit as a trigger condition). May carry `object_feedback`, a list of `{object, layer}` (feedback by choice for objects the learner picks): each `object` is an object or interactive group on the slide, listed once, and each `layer` a layer on the slide; it is not allowed on any other kind. `choices`, `accepted`, `pairs`, `regions`, `drag_items`, and `drop_targets` must be empty. `scoring` must be `all_or_nothing`. Graded by the condition, worth `points` |

Validation warns (not errors, so older courses still open) when two drag items share one target while `one_per_target` is true, and when a drop target is a member of an interactive group (a drop on it is read as a drop on the group and never reaches the target). The Question panel shows the same two warnings. A freshly inserted drag-and-drop question gives its default drop target the description "Drop target", so it has an accessible name.

Authoring a drag-and-drop question (`question.insert`, `question.set_kind`) never picks an object that has a click trigger on the slide or a layer (the submit button included) or the prompt object as a drag item or drop target, because a drag item's press starts a drag instead of a click. When fewer than two other objects exist, the commands add the "Drag me" and "Drop target" placeholders. `question.update_drag_item` takes an optional `new_item` to swap the dragged object: it must be a base-layer object that is not already an item, not a drop target and not the item's own target. The last drag item still cannot be removed (validation needs at least one); the editor offers "change item" instead.

**Converting a slide.** `question.convert_slide {slide, type, ...}` turns a scene slide that has no question into one, using its base-layer objects where they are (no frame, style, id or trigger changes). `type` is `pick_one` or `pick_many` (`answers`: 2-20 objects of the kinds `Choice.object` accepts, with no click trigger or `drag`; `marks`: draw a radio button or check mark on each, by default only when all are text or buttons, else the question is `pick_on_slide`; `correct`: the correct subset, exactly one for `pick_one`; each choice's text is its object's text and its `object` is set), `drag_drop` (`items`: `[{item, target}]`, optional extra `targets`; when two or more items share one target the conversion clears `one_per_target`, so every item can stay on it), `hotspot` (`picture`: an image; the conversion sets the kind, the image and the one starting region a new hotspot question gets), `text_entry` (`input`: a text entry object, `accepted`: texts, optional `case_sensitive`; the result is a `fill_in` question bound to that object through `input_object`, so the learner's typed text in it is graded like any fill-in answer — trimmed, its case rule, and a blank asks for an answer instead of consuming an attempt) or `custom` (a `freeform` question with `condition`, default the first variable or built-in score compared as for a new freeform question). Optional: `prompt_object` (a text object that already asks the question; the prompt takes its text and the player does not draw it), `prompt` (drawn text; blank when neither is given), `feedback` (default true: Correct and Incorrect layers, from the course's feedback layouts when it has them), `submit_button` (default true: a Submit button, skipped when the slide already has a click that submits). It refuses, changing nothing, a slide that has a question, is a master, template, bank slide, the feedback layouts slide or a draw slide, and any object that is missing, on a layer, a master placeholder, of the wrong kind, in an interactive group, used twice, or (as an answer or drag item) clickable or draggable. It is one undo step.

Choice ids, pair ids and hotspot region ids follow the id rule below (1–128 characters of `[A-Za-z0-9_-]`). Grading rules are in `triggers.md`.

## IDs

- Slide ids are unique across scenes, masters and templates. Scene ids are unique per course.
- Object, layer and `Group` record ids share one namespace per slide; triggers can only reference things on their own slide.
- ids are 1–128 characters of `[A-Za-z0-9_-]`, so they are safe in URLs, file names and SCORM identifiers.

## Triggers

`{action, when, condition?, disabled?}`. `disabled` defaults to false and is omitted when false; a disabled trigger never fires. All vocabularies and the processing rules are in `triggers.md`. JSON shape:

```json
{ "action": { "action": "show_layer", "layer": "l1" },
  "when":   { "event": "click", "object": "tab1" },
  "condition": { "all": [
      { "compare": { "variable": "score", "op": "ge", "value": 3 } },
      { "object_state": { "object": "tab2", "state": "visited", "is": false } },
      { "object_visited": { "object": "tab1" } } ] } }
```

Actions: `jump_to_slide {target: "next"|"previous"|{"id": …}}`, `show_layer {layer, others?: "hide" | "keep"}` (what happens to the open layers; the layer's `hide_other_layers` when omitted), `hide_layer`, `change_state`, `set_variable {variable, op, value}` (`op`: `assign`, `add`, `subtract`, `multiply`, `divide`, `modulo`, `min`, `max`, `round`, `absolute`, `append` or `toggle`; `value` a literal, `{"variable": name}` or `{"random": {"min", "max"}}`, each end a number or `{"variable": name}`), `play/pause/toggle/stop_media`, `pause/resume_timeline {timeline?: "slide" | {"layer": id}}` (the owner's timeline when omitted), `seek_timeline {ms, cue?, end?, timeline?}` (`cue` a cue point of that timeline, `end: true` its end), `stop_all_media`, `set_focus {object}`, `reset_object_states`, `submit_question`, `submit_results`, `complete_course {status}`, `exit_course`, `open_url {url, window?: "same" | {"popup": {width, height}}}` (http(s) and mailto only; a new tab when `window` is omitted), `open_file {resource, download?}` (a file of `resources`), `move_on_path {object, path}`, `move_to_start {object, duration_ms?, easing?}` (`duration_ms` defaults to `500`, `0..=60000`, `0` jumps immediately; `easing` defaults to `ease_out`), `emphasize {object, emphasis}` (an `Emphasis` record played from now; its `start_ms` is ignored), `restart_course {confirm?}` (`confirm: true` asks the learner first; see triggers.md › Restart course), `run_javascript {code}`, `lightbox_slide {slide}` and `close_lightbox`.

Events: `timeline_starts`, `timeline_ends`, `timeline_reaches {ms}` (each with optional `layer`), `click`, `double_click {object}`, `click_outside {object}`, `hover_start {object, restore_on_end?}` (`restore_on_end`: bool, default `false`, omitted when `false`), `hover_end`, `media_ends`, `state_changes {object, to?}`, `variable_changes`, `key_pressed {key, object?}`, `dropped_on {object, target}`, `objects_intersect {a, b}`, `objects_stop_intersecting {a, b}`, `submit`, `choice_selected {choice?}` (the slide question's choice becomes selected; no `choice` = any), `animation_completes {object, path?}`, `right_click {object}`, `focus_gained {object}`, `focus_lost {object}`, `slider_released {object}` (a slider or dial), `slide_left`, `player_button_pressed {button, replace?}` (`button`: `next`, `previous`, `submit` or `menu`; `replace`: bool, default `false`, omitted when `false`; see triggers.md › Player buttons), `layer_shown {layer}`, `layer_hidden {layer}` (not on a master), `media_starts {object}`, `media_pauses {object}` (both also `Course.BackgroundAudio`) and `media_reaches {object, ms}` (an audio or video object, `ms` in file time). See triggers.md › Events that follow an input.

## Validation

`Course::validate()` returns issues with a path like `/scenes/0/slides/2/triggers/1/action`. Errors block playing and publishing; warnings and notes don't. Engine commands refuse any edit that would turn a valid course invalid. For example, deleting an object a trigger still uses is refused, and the error names that trigger.

Notes are non-blocking remarks. One per slide (base and layer objects together) is emitted at the slide's path when objects rest completely outside the slide and no timeline or trigger-started motion path, trigger or reachable state can bring them onto it (`objects` lists their ids; audio and spotlight objects, placeholders, scrolling-panel children and editor-hidden objects are skipped). The same check backs the accessibility `off-slide-objects` note.

Animation window warnings (never errors). An object's window runs from `timing.start_ms` to `timing.end_ms`, or to the end of its slide or layer timeline. Validation warns, at the path `…/entrance`, `…/exit` or `…/emphasis/<i>` of the object, when: an entrance does not finish before the window ends (a 1000 ms entrance on an object that starts at 1800 ms on a 2000 ms slide); an exit is longer than the window, so it would start before the object appears; an emphasis starts before the object's start or ends after the window's end, so it is cut off or never plays. Each message names the object id and the slide id (masters name only the object, and the master adds its own prefix).

Further checks. Errors: a `Text` or `Image` object's `outline` (colour and width, like a shape outline); a `Path`'s `fill_style`, `subpaths` (each 2..=2000 finite points) and `text`; non-finite text insets. Warnings (so older files still open): text insets outside `0..=100000`; an `Image`, `Video`, `Audio` or `Lottie` `src` that is not a safe relative path; a scene id that is not a valid name or a scene title that is empty; merged table cells whose spans overlap (`table.merge` refuses to create this); a state `src` on an object that is not an image, video, audio or Lottie object; unknown `%Name%` variable references in slide, layer, bank, master or template text (object text and rich-text runs, shape and path text, button labels, marker titles and bodies, table cells, state text and extras, and question prompts, choices and matching pairs) where `Name` is not a declared course variable, a built-in variable or `Timer.<id>.Remaining` for a timer on that slide (`%%` escapes a literal percent sign and lone `%` signs such as `"80%"` do not warn). A disabled `submit_results`, `complete_course` or `submit_question` trigger never counts as reporting a result or submitting a question. A `decorative` object (base or layer) that an enabled `click`, `double_click`, `hover_start`, `hover_end` or object `key_pressed` trigger targets also warns, because keyboard and screen-reader learners cannot reach it; the playable state does not change, and disabled triggers never warn. Triggers whose event cannot fire on their target also warn without blocking playback: `dropped_on` on a non-draggable object (neither `drag` nor a drag-drop question's `drag_items`), `marker_opened`/`marker_closed` on a non-marker object, and `media_ends` on an object that is not audio, video or Lottie.

Deleting things cleans up what pointed at them, in the same undo step. `object.delete` removes triggers that use the object (including a timer's `Timer.<id>.Remaining` variable) and drops it from every `drag.targets` list. `layer.delete` does the same for the objects and group records on the layer and clears a question's feedback layer that named it. `slide.delete` and `scene.delete` remove jump and lightbox triggers, text links to the slides, the course and per-scene `start_slide`s that named a deleted slide, and `tracking.quiz.slide` (so the graded quiz is evaluated on submit). `slide.move` to another scene likewise clears the source scene's `start_slide` when the moved slide was it, in the same undo step. `course.set_background_audio {"src": null}` removes the triggers that act on `Course.BackgroundAudio`. A reference that only a question holds still makes the command fail with a message that names it. `slide.duplicate`, `slide.paste` and `layer.duplicate` keep `Timer.<id>.Remaining` conditions and `Course.BackgroundAudio` triggers working on the copy, and re-point slide links inside states (and their extras) at the copy.

## Localisation

`language` is an optional BCP 47 tag with a deliberately simple syntax check: hyphen-separated ASCII alphanumeric subtags, the first 2–8 letters long. The web player copies it to `<html lang>`; a missing tag means `en`. Course Settings edits it, and `course.update {"language": string|null}` writes or clears it; an invalid tag is refused.

`strings` overrides the player's own text, keyed by `CHROME_STRINGS` in `coursecraft-course`. Every learner-facing string the player paints itself lives in that table (navigation and drawer tooltips, the completion card, loading, fill-in and matching placeholders, screen-reader labels and hints, and live-region announcements). Unknown keys are a validation warning, and an override that drops a `{name}` placeholder present in the English default also emits a validation warning at `/strings/{key}`. `course.set_strings` sets or clears overrides atomically (clearing keys set to `null`, empty/whitespace, or the default the course shows). `Course::chrome_string(key)` returns the override or that default, and `fill(template, args)` substitutes `{name}` placeholders.

**Labels in the course's language.** Without an override the player shows its built-in label in the course's `language`. `player_label(language, key)` picks it: the exact tag, else the script or base language, else English; upper and lower case and `_` for `-` make no difference. There are catalogs for `ar`, `bn`, `de`, `es`, `fr`, `gu`, `hi`, `id`, `it`, `ja`, `kn`, `ko`, `ml`, `mr`, `nl`, `or`, `pa`, `pl`, `pt-BR`, `ru`, `ta`, `te`, `th`, `tr`, `ur`, `vi`, `zh-Hans` and `zh-Hant` (`crates/course/data/player-labels/`, built into the player). `it-IT` gives Italian, `pt` and `pt-PT` Brazilian Portuguese, `zh` and `zh-CN` Simplified Chinese, and `zh-TW`, `zh-HK` and `zh-MO` Traditional Chinese. A tag that names another script than the catalog's gives English (`hi-Latn`, `pa-Arab`; `pa-PK` counts as `pa-Arab`). An override always wins, also when its text is the English one, so a stored override is never dropped on open; only `course.set_strings`, `course.import_player` and an XLIFF import that write the shown default clear it. Publish counts the characters of these labels when it picks and subsets fallback fonts, and a font the course embeds for its own text also becomes a fallback face for them.

**Labels no font draws.** When the fonts in the package do not draw every built-in label the course shows, all built-in labels are published in English, so a learner sees neither empty boxes nor two languages, and publish gives one warning. The author's own labels in `strings` stay as written and do not count for this. The published `course.json` then has `player.english_labels: true`; `Course::chrome_string` reads the override first, then that switch. The author's course does not change, importing the package clears the switch, and the next publish works it out again. An editor or other tool never sets it. Player presets leave it out. A font the course embeds is cut to all the text it can draw as a fallback, not to the labels alone, and is used only when no single installed face draws more of that text, so captions and labels do not change font between characters. The preview in the web editor, which has no installed fonts either, makes the same decision; the desktop preview draws with the installed fonts and always shows the course's language, also where the package will show English because no installed font covers it or its licence forbids embedding. The Player window shows the course's language in every editor.

**Before the course loads**, the launch page shows `loading` and `reloadPage`, and the loading scripts `playerError`, as publish wrote them into the player files. They follow the same rules, so they are in English when the player's labels are.

XLIFF 1.2 export walks every learner-visible field: course, scene and slide titles, slide notes, object text (runs as `<g>` groups), table cell text, button labels, image alt text, descriptions, state text, question prompts, choices, accepted answers and matching pairs, plus every chrome string as the course shows it (the override, else the label in the course's language). **String variables are not exported**, because triggers can compare them; translating one would change play-time behaviour. A built-in label without an override also accepts, as its source, the English text or the label in the file's `source-language`, so a file exported before the course's language changed still applies. Import refuses units whose `%var%` references or chrome `{name}` placeholders changed, and refuses a result that fails validation. Export writes the course language as the XLIFF `source-language`; import preserves `Course.language` and keeps target text byte for byte, in any script (Arabic, Hebrew, Hindi, Japanese, Chinese, Korean and Thai included). Carriage returns are written as `&#13;`, so a parser does not turn them into line feeds. A source that differs from the course only in its line ends (CRLF, CR or LF) is unchanged, in XLIFF 1.2, XLIFF 2.0 and CSV. Plain validation no longer warns about a script: characters no available font can draw are reported only where fonts are known (the provider-aware undrawable-character check on the CLI and in the editor).

## Several languages

`languages` holds the course's further languages; `language` names the main one (`en` when unset), whose texts are the course itself. The field is left out when empty, so a course in one language stays byte-identical.

```json
"languages": [{
  "tag": "it",
  "name": "Italiano",
  "texts": {
    "slide/s1/title": { "source": "Welcome", "text": "Benvenuti" },
    "slide/s1/object/t1/text": { "source": "<g id=\"r0\">Read </g><g id=\"r1\">this</g>", "text": "<g id=\"r1\">Leggi</g><g id=\"r0\"> qui</g>" }
  },
  "media": {
    "slide/s1/object/v1/video": { "source": "intro.mp4", "src": "intro-it.mp4" },
    "slide/s1/object/v1/captions": { "source": "", "src": "intro-it.vtt" }
  }
}]
```

- `tag` is a language tag, different from the main language's and the others' (case and `_` for `-` do not count). `name` is the name learners see; unset means the language's own name (`language_own_name`), else the tag.
- `texts` is keyed by the unit ids of the translation files (see Localisation), which are the one list of translatable texts. `source` is the main language's text the translation was made from, `text` the translation. Both are in marker form: formatted runs are `<g id="rN">…</g>`, and `&`, `<`, `>` are `&amp;`, `&lt;`, `&gt;`.
- `media` is keyed by media slot: `slide/<slide>/object/<object>/` + `image`, `audio`, `video`, `captions`, `poster` or `fill` (a picture fill), and `state/<state>/image` or `state/<state>/fill` for the pictures of a state, `state/<state>/extra/<extra>/image` or `…/extra/<extra>/fill` for those of its extra items, `slide/<slide>/question/choice/<choice>/picture`, and `resource/<resource>/file`; `master/<master>/object/…` for master objects. A picture's own alternative text is its `…/alt` text. `source` is the main language's file when this one was chosen (`""` for none); unset means the file always applies.
- **Parts.** A language translates four parts, each on unless listed in `off` (left out when empty): `slides`, `media`, `player` and `captions`. `player` is the course, scene and slide titles, the player labels, the menu, the custom player buttons, the glossary and the resources with their files. `captions` is the caption files and the slide notes. `media` is every other media slot. `slides` is every other text, alternative texts included. Masters count as slides do. `language_part` gives the part of a unit id or media slot. What a language holds for a part that is off is kept in the project, and the main language's shows instead. A language with all four off is a validation error, and an unknown part is refused. `language.add` and `language.update` take `parts`, the parts that are on (left out: all for a new language, unchanged otherwise; at least one); `language.report` gives each language's `parts`.
- **The languages of a resolved course.** `language` is the player's: the further language when its `player` part is on, else the main one. The labels, their overrides and the direction of the player follow it. When `slides`, `player` or `captions` is off, `shown` says the rest: `tag`, the language picked; `slides`, that of the texts on the slides; `captions`, that of the captions a clip starts with. A language with these three on has no `shown`, and resolves as before there were parts. A course with both `shown` and `languages` is a validation error. `language.add` is refused while `shown` is there; changing the course language (`course.update`) removes it, and undo brings it back.
- **A language with only captions** is not offered as a language of the course: learners choose it in the captions menu. Its `captions` files become `caption_tracks` of their clips, with its tag and name, in the published course, in the course in every other language and in Preview, unless the clip has a track in that language or already has 15. Captions a clip has no room for are a validation warning that names the clip. It is left out of `languages` in a package and has no package of its own.
- **A language without captions** loses its `caption_tracks` in the same places. Captions made for a sound or video of the language's own are left out while `media` is off, because their times belong to that recording. A video or a document, in the main language or a further one (from the editor or the command line), has no captions menu: it loses these tracks, and never gains those of a language with only captions.
- **A part that is off is not work to do.** Its texts and files are not listed, counted, written to a translation file or sent to the AI translator; neither are captions made for a recording of the language's own while `media` is off. What is stored for it stays, is never reported unused, follows its text or slot to a new id, and a translation file that brings it is taken. The counts of each part that is on are its texts, and its files that are set: a slot without a file of the language's own is not one to fill. A text is done when it is translated, a file when it is not out of date.
- **Switching a part on** is refused when a course that plays would then not play in that language: what was set while the part was off was not checked.
- **Out of date.** A text or file whose `source` is not what the course says now is kept, listed, and not used: the main language's shows. The same goes for a text that is not translated. A translation is never applied to another text: ids that no longer exist are listed and ignored.
- **Components.** A text of a component is translated once, under the component's id (`component/<component>/object/…`), and every text of a copy that reads as the component shows that translation. A text of a copy that differs from the component has an id and a translation of its own. `language.set_text` with the id of a following text sets the component's. A copy that stops following, or is detached, takes the translation along as its own. A package has no components, so publish writes the translation on each copy. Files are chosen for each copy. The caption tracks, poster and narration of a sound or video in a component follow into its copies; a copy with a file of its own keeps its own narration words.
- **A replaced sound or video is a finished clip.** It plays whole, without the main clip's trim and removed parts. Cue points keep their time from the start of the clip as it is heard; one inside a removed part never fires.
- **Captions in several languages.** A clip's `caption_tracks` have no media slot: each names its own language. When the course is shown in a further language, a clip with `caption_tracks` shows, by default, the first of these it has: the `captions` file of that language in `media`, the track in that language (an exact tag first, then the same base language), the main language's file. The main language's file is then offered as a track under its own name, beside the other tracks, so the learner's **Caption language** menu says what each one is. A clip with one caption file keeps it, as before. A language with a recording of its own offers no other tracks, because their times belong to the main recording. The learner's own choice of caption language always wins over these.
- **Player labels** follow the language on their own (see Localisation). A label the author typed (`strings`) applies to the main language; in another language it shows its translation, else that language's built-in label, else, for a language without built-in labels, the author's.
- `english_labels` is written by publish only, as `player.english_labels` is for the main language.
- **Translation files.** A file goes into the language it is asked for (refused when the file names another base language), or else into the further language that is its target language, and changes nothing else. In a course with further languages, a file for none of them, or one that names no language, is refused; one for the main language replaces the main texts, as in a course with one language. An export for a further language holds the translations that are up to date.
- **Bounds:** 40 further languages; 100 000 texts and 20 000 files in each; 256 KiB for one text; 64 MiB for all texts, sources and ids together. Beyond them validation reports an error, and `language.add` refuses a language or a name beyond them in any course.
- **Must play in every language.** A command that sets a translation, and a translation file, are refused when a course that plays would not play in that language. So is publishing, for each language that goes into the package.
- **Title boxes.** In the editor, translating a slide's title box translates the slide's title too while the two read the same in the main language, unless the title was translated in other words.

## Versioning

Any breaking change bumps `SCHEMA_VERSION` and ships a migration in `coursecraft-course`. Never silently reinterpret old files.

## Editor publish settings

`editor.last_publish` is optional and omitted when unset. It stores `{standard, lms_status?, output?, image_quality?, external_lrs?, offline?}`:

- `standard`: last chosen publish target (`"scorm12"`, `"scorm2004"`, `"cmi5"`, `"xapi"`, `"lti"`, `"web"`, `"cartridge"`).
- `lms_status` (optional, default `"auto"`, omitted when default): how SCORM 1.2 maps runtime completion (`Passed`, `Failed`, `Completed`, `Incomplete`) to `cmi.core.lesson_status` (`"auto"`, `"auto_keep_completed"`, `"passed_incomplete"`, `"passed_failed"`, `"completed_incomplete"`, `"completed_failed"`). `"auto"` lets a failed quiz show as `failed` even after `completed`; `"auto_keep_completed"` reports the same values but keeps a reported `completed` (see `docs/spec/triggers.md`). Ignored by SCORM 2004, cmi5, xAPI, LTI, and Web.
- `output` (optional, omitted when unset): the output quality publish writes pictures, video and audio at. Described below.
- `image_quality` (legacy: read, never written; `10..=100`): the JPEG quality older files re-encoded pictures at. When `output` is unset, it loads as a Custom `output` with `pictures` `{"codec": "jpeg", "quality": <image_quality>, "max_side": "original"}` and video and audio `original`. Setting `output` (with `course.set_publish_settings`) drops it.
- `external_lrs` (optional, omitted when unset or default): `{enabled, endpoint?, key?, secret?, activity_id_base?}` for sending xAPI statements to an external LRS alongside SCORM 1.2, SCORM 2004, or Web packages. Ignored and stripped at publish for cmi5, xAPI, and LTI packages, and stripped if disabled or invalid. When `activity_id_base` is empty, publish fills it from the course id.
- `offline` (optional, default `false`, omitted when false): Web and LMS packages carry `coursecraft-offline.js`, a service worker that keeps the package's files in the learner's browser, so the course plays on without a connection. Ignored for a review copy and a Common Cartridge. See "Works offline" in `docs/spec/triggers.md`.

`view.set` with `last_publish` (what the Publish button sends) only takes `standard` and `lms_status`; a key left out keeps its stored value, and the stored output quality is never touched. Any other key (`output`, `image_quality`, `offline`) is refused: set the output quality with `course.set_publish_settings`, which validates it and can be undone.

### Output quality

`editor.last_publish.output` holds every output setting; every object rejects unknown fields and every enum is `snake_case`:

```json
{
  "preset": "high",
  "pictures": { "codec": "jpeg", "quality": 90, "max_side": { "slide_times": 2 } },
  "video": { "codec": "h264", "quality": "high", "max_height": 1080 },
  "audio": { "codec": "aac", "bitrate_kbps": 160, "channels": "keep", "sample_rate": null }
}
```

- `preset`: `"original"`, `"high"`, `"standard"`, `"light"` or `"custom"` (the values match no named preset).
- `pictures.codec`: `"original"` (keep each picture's format), `"jpeg"` (pictures with transparency become WebP instead), `"webp"` (lossy, keeps transparency) or `"png"`. `quality` `1..=100` (ignored by PNG and Original). `max_side`: `"original"` (no resize) or `{"slide_times": n}`, the longest side at most `n` times the slide's longest side.
- `video.codec`: `"original"`, `"h264"` (MP4), `"vp9"` (WebM) or `"av1"` (MP4). `quality`: `"low"`, `"medium"` or `"high"`. `max_height` in pixels, `1..=4320`, or `null` to keep the height.
- `audio.codec`: `"original"`, `"aac"` (M4A), `"mp3"` or `"opus"` (Ogg). `bitrate_kbps` for all channels together, `8..=512`. `channels`: `"keep"`, `"mono_when_voice"` (mono when every channel carries the same signal) or `"mono"`. `sample_rate` in Hz, `8000..=192000`, or `null` to keep the rate.

| Preset | Pictures | Video | Audio |
|---|---|---|---|
| Original | as is | as is | as is |
| High | JPEG 90, longest side ≤ 2× slide | H.264 1080p, high | AAC 160 kbit/s stereo |
| Standard | JPEG 80, ≤ 2× slide | H.264 720p, medium | AAC 96 kbit/s, mono when the voice is mono |
| Light | WebP 70, ≤ 1× slide | H.264 540p, low | AAC 64 kbit/s mono, 32 kHz |

Unset `output` (and no legacy `image_quality`) means Original, so a course saved before output quality existed publishes as it did. New courses (File › New, `coursecraft-cli new`, MCP `--create`) start with `last_publish` = `{"standard": "scorm12", "output": <High>}`. Resource files are downloads and always keep their bytes. A re-encode that is not smaller ships the original file.

## Player layout and look

`player.layout` picks how the player arranges its parts: `classic` (default) lets the slide fill the frame and opens the menu as a drawer over it; `sidebar` keeps the menu open in a column at the left, with the slide and the control strip beside it and no menu button on the strip; `sidebar_right` does the same at the right (both change sides in a right-to-left course); `top_bar` draws the control strip over the slide, with a tab for the menu and for each list the course has. A player without its bar is `show_bar: false`, whatever the layout: the checker then warns about each slide with no way on. The column needs the player bar and the slide menu (`show_bar`, `show_menu`, including their per-slide values); without them, and in a frame narrower than 720 or shorter than 480 points (phones, either way up), the player uses the classic layout. `player.cover` is a picture the published web player shows behind its Play button before the course starts (see `docs/spec/triggers.md`, Start gate). Both are set with `course.set_player`; `cover`, like `logo`, must be a safe relative path to an image.

`player.size` is how large the slide is drawn (`fit`, `actual`, `fill`) and `player.backdrop` the picture around it, both set with `course.set_player`; see `docs/spec/triggers.md`, Size and backdrop. `backdrop` must be a safe relative path to an image, and the checker warns when `fill` hides it.

`player.phone_layout` is how a slide shows on a phone held upright: `scale` (default) draws it whole, `column` as one column that scrolls. Both `course.set_player` and `slide.set_player_overrides` set it, and `object.update` sets an object's `phone`. The checker names the slides that ask for the column but fall back to the whole slide, and the objects whose text stays too small in it.

`player.buttons` are the author's own buttons, edited with `player.button_add`, `player.button_update`, `player.button_move` and `player.button_remove`. What a press does is in `docs/spec/triggers.md`, Your own player buttons. A label is required, at most 200 bytes, and is a text to translate with the id `player_button/<id>/label`. A button has at most 20 steps, and the scripts of all the buttons together at most 64 KiB. Deleting a slide or a scene removes the steps that name it, and a button that is left with none; a variable that a step uses cannot be deleted. Importing a player preset leaves out each step that names a slide, scene or variable the course does not have, or that does not fit the variable's type here, and names it.

`theme.player` is what the player is drawn with. Every field but `bar` and `bar_text` is omitted at its default, so a course that sets none saves as before.

| Field | Meaning |
|---|---|
| `bar`, `bar_text`, `mode` | The bar's colours, and `dark` or `light` for the rest |
| `ground`, `panel`, `panel_text` | Own colours for the ground around the slide, for the menu and the end card, and for the text on them. Unset, `mode` picks them. |
| `accent` | The colour of what is chosen or in focus. Unset, the theme's `accent`. |
| `colors` | `own` (default) uses the fields above. `theme` uses the theme's `background` and `text` for the bar and the menu, `background_2` for the ground (unset, a shade of the background) and `accent`; the own colours stay in the file, unused. |
| `radius` | Corners of the bar in points, 0 to 24. Unset, 12. The buttons, lists and cards follow in proportion. |
| `font`, `theme_font` | The family of the player's texts, or with `theme_font` the theme's `font`. Unset, the player's own font. It must be Inter or a course font, else the checker warns and the player's own is drawn. |

`course.set_theme` and `theme.apply` take them as `player_colors`, `player_ground`, `player_panel`, `player_panel_text`, `player_accent`, `player_radius`, `player_font` and `player_theme_font`; `null` clears one. A colour that is no hex colour or a radius over 24 is refused, and is an error in a loaded file. Player presets carry all of them, **Replace colour** reaches the own colours, and publishing embeds the player's font whole, regular and bold, because the player also shows names, notes and every language of the course.

## Quiz options

`course.quiz` holds the settings of the course-wide quiz, which covers every question. All but the pass mark are optional and omitted at their default:

- `passing_percent` (0..=100): the pass mark.
- `passing_points` (1..=1000000, omitted when unset): the pass mark in points. `passing_percent` is then not used, and packages name no pass mark: the course itself reports passed or failed. A mark above the most points the quiz can give, with the best questions its draws can pick, is a warning: no learner can pass.
- `attempts` (0..=100, omitted at 0, which is no limit): how many times the quiz can be taken. Once the result of the last attempt is reached its questions take no more answers. Starting the course over gives none back (see triggers.md, Retry and answer review).
- `time_limit_s` (10..=86400, omitted without a limit): seconds the learner has, from the first question.
- `review_hide_correct` (default false): answer review marks the learner's answers but does not show the correct ones.
- `review_only_wrong` (default false): answer review visits only the questions answered wrong.

`course.quizzes` (omitted when empty, at most 100) lists quizzes with their own results slide:

```json
{
  "quizzes": [
    {
      "id": "quiz1",
      "title": "First half",
      "slide": "results-1",
      "questions": ["q1", "q2", "draw1"],
      "settings": { "passing_percent": 60, "time_limit_s": 300 }
    }
  ]
}
```

`slide` is the results slide, in a scene and without a question; a slide is the results slide of at most one quiz. `questions` lists question slides and draw slides in scenes; a draw slide stands for every question it draws. `settings` has the fields of `course.quiz`. What each quiz scores and which one reports to the LMS is in [triggers.md](triggers.md#quizzes-with-their-own-results-slide). A quiz whose results slide does not submit results is a **Warning**; the other rules are **Errors**.

`question_defaults` (omitted when empty) is what a new question starts with: `points` (`0..=1000000`), `penalty` (`0..=1000`), `attempts` (`0..=100`, 0 = unlimited) and `shuffle`, each optional. An unset field keeps the built-in value. It covers questions made by any command, including `question.convert_slide` and `course.import_outline`, whose sources carry none of these values. Changing it does not touch questions that exist. Points, penalty and attempts do not apply to survey questions, nor `shuffle` to kinds without a choice order.

A question has two more optional fields:

- `penalty` (0..=1000, omitted when 0): points a wrong answer takes off the quiz score, never below zero in all.
- `draw_group` (text, omitted when empty): in a bank, questions with the same group name are drawn together or not at all.

Commands: `course.set_quiz`, `course.set_question_defaults`, `quiz.insert`, `quiz.update`, `quiz.delete`, and `results.insert` with `questions`.

## Slide size

`slide_size` stores `{w, h}` in slide pixels, defaulting to `1280×720`. `Course::validate()` accepts `1..=8192` on each side, so every project an older version saved still opens. `course.set_slide_size` is stricter on purpose: it accepts only `100..=7680` wide by `100..=4320` high, so a command never makes a slide smaller or larger than the editor offers. A course already outside the command range keeps its size until `course.set_slide_size` sets one inside it. Commands that lay content out (such as `interaction.insert`) keep their margins inside very small slides. `course.set_slide_size` accepts `{"w", "h", "mode"}` with three resize modes:

- `"scale"`: scales all slides, masters, templates, banks, guides (also those of one slide), and text styles by `min(w / old_w, h / old_h)` centred in the new frame (adds letterbox/pillarbox margins when aspect ratio changes).
- `"fill"`: scales by `max(w / old_w, h / old_h)` centred in the new frame so the old canvas fills the new slide edge-to-edge (edges along the longer axis extend past the slide).
- `"keep"`: updates `slide_size` only, leaving all objects, guides, and styles at their existing positions and sizes.

Scaling does not round. Positions and sizes are computed in `f64` and stored as `f32`, and a value within 0.0001 of a whole number snaps to it. So `1280×720` to `1920×1080` still gives whole pixels, and resizing there and back keeps every frame within 0.1 px, even after many cycles. Every scaled length stays inside the model limits (text size 400, outline width 50, paragraph spacing 200, shadow offset 200 and blur 100, glow size 100, cell margin 500, line height 400). Line heights (`exactly` and `at_least`), icon outlines and icon background outlines, and table cell borders and margins scale with the content. A scroll panel's frame height is capped at `20000` (the `content_height` limit), and its `content_height` stays at least the frame height, so an enlarged tall panel still validates.

## Tracking

`tracking` is optional and omitted from `course.json` when default (`mode: "any"`, `slides_viewed: null`, `quiz: null`, `variable: null`), so existing courses stay byte-identical and continue using author triggers (`complete_course` and `submit_results`). When enabled, completion reports to the LMS when **any** (default) or **all** enabled options are met; author triggers always remain active.

```json
{
  "tracking": {
    "mode": "all",
    "slides_viewed": { "mode": "percent", "percent": 80 },
    "quiz": { "slide": "results-1" },
    "variable": {
      "compare": { "variable": "attestation_done", "op": "eq", "value": true }
    }
  }
}
```

- `mode` (optional, default `"any"`, omitted when `"any"`):
  - `"any"`: report completion when any enabled rule is met.
  - `"all"`: report completion only when every enabled rule is met.
- `slides_viewed` (optional, omitted when `null`):
  - `{"mode": "all"}`: complete once the learner has entered every slide in play order.
  - `{"mode": "at_least", "count": N}`: complete once the learner has entered at least `N` distinct slides in play order (`N >= 1`).
  - `{"mode": "percent", "percent": P}`: complete once the learner has entered at least `ceil(slide_count * P / 100)` distinct slides in play order (`1..=100`).
  - **Slide counting:** Every slide in `scenes[].slides[]` counts toward the total; a bank-draw placeholder (`draw: { bank, count }`) counts as `count` slides (matching runtime play order). Masters, templates, and undrawn bank slides are never in play order and never count.
- `quiz` (optional, omitted when `null`):
  - `{ "slide": id }` or `{}` (`slide` omitted when `null`): report quiz pass/fail and score on submit from the named results/question slide, or when all graded questions in play order are locked when `slide` is omitted.
- `variable` (optional, omitted when `null`):
  - A course-level `Condition` evaluated against `course.variables` and course built-in variables. Slide-scoped object states, `Timer.<id>.Remaining`, random values, and empty `all`/`any` groups are disallowed.
- **Validation (`Course::validate`):**
  - `variable` naming a missing variable, or one that is not true/false, is an **Error** at `/tracking/variable`; one no trigger ever changes is a **Warning**.
  - `slides_viewed.count == 0` is an **Error** at `/tracking/slides_viewed/count`.
  - `slides_viewed.percent == 0 || > 100` is an **Error** at `/tracking/slides_viewed/percent`.
  - `slides_viewed.count > play_slide_count()` is a **Warning** (clamped to `play_slide_count()` at runtime).
  - `quiz.slide` pointing outside play order, or to a slide with neither a `submit_results` trigger nor a `question`, is a **Warning**.
  - `quiz` with `slide: null` when the course has no graded questions or results slide, or any `quiz` tracking when the quiz that reports to the LMS has no settings (`course.quiz` unset), is a **Warning**.
  - `variable` conditions that nest deeper than 32, contain `object_state`, empty `all`/`any` groups, `random`, `Timer.<id>.Remaining`, unknown variables, or type/operator mismatches are **Errors** under `/tracking/variable`.
  - `mode: "all"` with no enabled rules, or paired with an enabled `complete_course` trigger on play slides, layers, or kept masters, is a **Warning** at `/tracking`.
