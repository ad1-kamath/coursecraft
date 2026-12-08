# M84 Rebuild slides from published Storyline packages: design

Status: approved by the owner on 2026-12-07 ("lo scorm import serve se qualcuno ha perso il
sorgente"). Branch: `feat/scormcraft-features`.

## Why

A SCORM, xAPI or web package published from Storyline is often the only copy of a course left once
the `.story` project is gone. Since M75 the SCORM importer keeps such a package's media and makes
one slide telling the author to import the `.story` file. That does not help when the `.story`
file is lost. SCORMCraft lists the same rebuild as an idea without a release (its issue 99).

A clean-room look at two packages the owner made (2026-12-07) showed that the published output
keeps the whole course as structured data: scenes, slides, layers, objects, rich text, vector
shapes, states, timelines, triggers in a small action language, questions with their answers,
variables and the quiz. CourseCraft can rebuild the slides from that data.

## Clean-room rules

These are the same as the `.story` rules (`docs/formats/story/README.md` › Ground rules). Here they
apply to published packages:

1. **Data, not code.** We read only the files that hold the course data:
   - `html5/data/js/data.js`, `paths.js`, `frame.js` and the per-slide `html5/data/js/<id>.js`;
   - `story_content/*.js` (SVG data and captions);
   - the media.

   We never open, run for analysis, copy or describe the player: `html5/lib/**`, `story.html`
   scripts, `lms/**`. Tools skip those paths.
2. **Own or openly shared samples only.** Samples are never committed and never cited. Docs use
   placeholders (`<id>`, `…`).
3. **Hostile input.** Every count, size and nesting level is bounded; nothing panics.
4. **Names only for interoperability.** Field and action names (`slideLayers`, `show_slidelayer`)
   are quoted only as far as reading them needs.

## Where the code lives

- `crates/scorm-import/src/published/`: a new module in `coursecraft-scorm-import`. It sits in
  layer 3, is wasm-safe, reads no files and adds no new dependencies (`serde_json`, `craft-zip`
  and `craft-xml` are already there).
- `coursecraft_scorm_import::published_census`: the census of one package's data, which is public
  for xtask.
- `xtask`: the command `cargo xtask published-schema <folder> [-o <dir>] [--min-files <n>]`. It
  reads every `.zip` in the folder and writes `docs/formats/storyline-published/schema/census.md`
  and `census.json`.

Every way in stays as it is: File › Import › SCORM Package…, opening a `.zip`, drag and drop, and
`coursecraft-cli import-scorm`. The rebuild runs inside `import_scorm` when the package is Storyline
output.

## Decoding

- Each data file is `window.globalProvideData('<kind>', '<json>')`. The second argument is a
  JavaScript single-quoted string. The decoder:
  - accepts a leading BOM and surrounding whitespace, with an optional `;` at the end;
  - unescapes `\'`, `\"`, `\\`, `\/`, `\n`, `\r`, `\t`, `\b`, `\f`, `\uXXXX` (surrogate pairs
    included), `\xXX` and a backslash before any other character (which stands for that character);
  - then parses the result with `serde_json`.

  A file that does not match this shape is not data. It is skipped with a note.
- SVG assets are `window.globalProvideSvgData('<id>', "<svg…>")`. The second argument is a
  double-quoted string with the same escapes, and it becomes an `.svg` media file.
- Captions are `story_content/<id>_captions.js`. Task 1 records their format in the format notes.
  Task 4 converts them to WebVTT when the format is the one that was recorded. Otherwise they are
  left out with a note.

### Limits

These are constants in `published/limits.rs`:

| Limit | Value |
|---|---|
| Decoded `data.js` | at most 64 MiB |
| One slide file | at most 32 MiB |
| `paths.js` | at most 64 MiB |
| JSON nesting | `serde_json`'s 128 |
| Slides | the importer's `Limits::max_slides` |
| Objects per slide, nested groups included | 4,000 |
| Expansion depth of action groups (`exe_actiongroup` inside an action group) | 16, cycles cut |
| Triggers per slide | 2,000 |
| Shape paths per shape | 200 |
| Points per path | the course limit of 2,000 |

Anything past a limit is left out and gets one note.

## Detection and fallback

- **When to rebuild:** `storyline::is_storyline_output(pkg)` is true and
  `html5/data/js/data.js` decodes to an object that has a `scenes` array. The course then comes
  from `data.js`; the manifest's organization only gives the SCORM version and the pass mark
  fallback.
- **Otherwise:** today's behaviour, meaning the media is kept and one slide says to import the
  `.story` project. When the rebuild path fails as a whole, the importer also falls back, with a
  note that says why.
- **The report:**
  - `ImportKind::Converted`;
  - the first note says: "Rebuilt from a package published from Storyline: N slides in M scenes.
    Check the course: the player, its menus and anything listed below were not rebuilt."

## Mapping

Task 1 documents every field the rebuild uses. Its catalog says what each one is, with the
✅/🟡/❓ marks from the `.story` notes.

### Course

| Published | Course |
|---|---|
| `data.js` `scenes[]` (`isMessageScene: false`), in order | Scenes. The title is the scene's `lmsId` when it does not look like `Scene<n>`, otherwise "Scene n". |
| Scene `slides[]` and the slide file `html5/data/js/<slide id>.js` | Slides, in the scene's order. The slide record in `data.js` brings `interactions`; the slide file brings layers and objects. |
| Slide `title` (an HTML fragment) | Slide title, as plain text with tags removed and entities decoded, cut to 200 characters |
| Slide `width` and `height` | Course slide size, taken from the first slide. A different size on a later slide gets one note. |
| Slide `transition` and `transDuration` | Slide transition when the name maps to one of ours (`appear` = none, `fade`, `push`, `wipe`, `split`, `zoom` and so on); otherwise none, with a note |
| `variables[]` | Course variables: `boolean`, `number` and `text`. Names that start with `_` or `#`, and names of built-in player variables, are left out. |
| `quizzes[]`: `passPercent` and `sliderefs` | Pass mark (`quiz.passing_percent`); the quiz holds the questions of the slides it refers to |
| `scorings`, `resume`, `frame.js` and the player | Not rebuilt; one note |

### Slides and layers

- `slideLayers[0]`, which has `isBaseLayer: true`, becomes the base layer. Every other entry
  becomes a layer named "Layer n", since the data has no layer names.
- Layer props come from:
  - `modal`, which becomes the layer's modal flag where we have one;
  - `pauseParent`, which pauses the base timeline;
  - `hideOthers` on the `show_slidelayer` action, which hides the other layers;
  - `resume`, which resets the layer or resumes its saved state.
- `timeline.duration` gives the slide or layer duration.
- `background`:
  - `fill` with `type: "linear"`, `rotation` and `colors` becomes a linear `background_fill`
    (M77).
  - A solid fill becomes the background colour.
  - `imagedata.assetId` becomes a picture `background_fill`.

### Objects

Positions are `xPos`/`yPos` and sizes `width`/`height`, both in slide pixels. Rotation, `alpha`
(becomes opacity) and depth order (paint order follows `depth`) are kept. Every object keeps the
published `id` as its CourseCraft id, made safe and unique per course.

| Published | Course |
|---|---|
| `vectorshape` with `textLib` and no fill: `accType: "text"`, or an outline with no visible paint | `text` object |
| `vectorshape` with `imagelib` | `image` object. `assetId` points into `data.js` `assetLib[].url`, which gives the media file. A shape mask becomes the image `shape` when it is an ellipse. |
| `vectorshape` whose `paths.js` node is plain: only `path` children with solid `fill` and/or `stroke` and no `image`, gradient `defs` or clip | `path` object: `style: "bezier"`, `closed`, fill and outline, and holes as `subpaths`. Its text, if any, goes in `text`. |
| Any other `vectorshape` (gradients, clips, images, several groups) | `image` object whose source is an `.svg` file serialized from the `paths.js` node tree at the shape's size. Its text, if any, becomes a separate `text` object on top, in the same group. |
| `objgroup` | Group |
| `stategroup` | Group (its `actionstates` are noted when they are left out) |
| `scrollarea` | Scrolling panel (`panel`) holding its `objects` |
| `video` | `video` object. Its src is the `assetLib` media; `autoplay` and controls are kept. |
| `audio` in a layer's `audiolib` | `audio` object on that layer. It starts at the time of the timeline tick whose `media_play` names it, or at 0. It gets captions when a captions file exists. |
| `button` (player prompt objects only) | Left out: it belongs to message scenes |
| `table` | Left out with a note |
| Anything else | Left out; one note per kind and slide |

### Text

- Text comes from `textLib[n].vartext`. The object takes the first `textLib` entry whose
  `linkId` has no state suffix: `txt__default_<id>` or similar. The other entries feed the
  states.
- Paragraphs come from `blocks[]`. Each block gives:
  - `style.justification`, which becomes the alignment;
  - `lineSpacingRule` and `lineSpacing`, which become the line spacing;
  - `spacingBefore` and `spacingAfter`;
  - `listStyle`, which becomes bullets or numbering where the model has it.
- Runs come from `spans[]`, with:
  - `fontFamily`, `fontSize`, `fontIsBold`, `fontIsItalic`, `fontIsUnderline`,
    `fontIsStrikeout` and `foregroundColor`;
  - the base style taken from `defaultBlockStyle.baseSpanStyle`.
- Font names lose the publish suffix. In a family list such as
  `"Name Charset0_v…","Name"`, the font is the last plain entry without `Charset`, or else the
  first entry with ` Charset…` and any `Bold`/`Italic` tail and hex hash removed. M77's open-font
  stand-ins then apply as usual.
- A `vartext` that is an HTML string, as in prompt slides or `richvartext`, becomes plain
  paragraphs, with tags removed and entities decoded.
- Text with only `vectortext`, which has no `vartext`, is read from the `paths.js` `text`/`tspan`
  nodes, or from the object's `altText`.
- `hiddentext` has the same `vartext` structure and is imported as text.
- `valign`, `wordwrap` and the insets (`xPos`/`yPos` of the `textdata`) map to the text style.

### Timeline, states and animations

- **Start and end times.** `timeline.events` of kind `ontimelinetick` with `show` set the start
  time of the object they name (`objRef.value`); `hide` sets its end time. An object that no tick
  shows starts `hidden`; in Storyline, triggers show it.
- **Entrance and exit animations.** A `show`/`hide` with `transition: "custom"` refers to the
  object's `animations[]` entry with that `animationId`. Its tweens give the duration. The effect
  maps to ours by name when it is one of ours, and otherwise to a fade with a note. A motion path
  is left out with a note.
- **States.** `states[]` entries map by name: `_default` → normal, `_default_Hover` → hover,
  `_default_Down` → down, `_default_Visited` → visited, `_default_Selected` → selected,
  `_default_Disabled` → disabled. Custom names stay as custom states. The `_default_` prefix of a
  custom name is removed.
- **What a state changes.** Each state takes its text (from the matching `textLib` entry), its
  picture (`imagelib`) and its fill (a plain node's fill). Objects inside a `stategroup` behave
  like ours.

### Triggers

Events come from the `events[]` of an object, a layer or a slide, and from timeline ticks. The
action language has 60 kinds in the samples; the census lists them all.

**Events:**

| Published event | Our event |
|---|---|
| `onrelease` | `click` |
| `onrollover` | `hover_start` |
| `onrollout` | `hover_end` |
| `ontimelinecomplete` | `timeline_ends` |
| `onslidestart`, or `ontransitionin` on the base layer | `timeline_starts` |
| `ontimelinetick` at `time > 0` with actions other than `show`/`hide` | `timeline_reaches {ms}` |
| `onvarchanged` | `variable_changes` |
| `onmediacomplete` | `media_ends` |
| `ondragconnect` | `dropped_on` |
| `onsubmitslide` | `submit` |
| Others | Left out and counted |

**Actions:**

| Published action | Our action |
|---|---|
| `show_slidelayer` | `show_layer` |
| `hide_slidelayer` | `hide_layer` |
| `gotoplay` to `_player.<scene>.<slide>` | `jump_to_slide {id}` |
| `history_prev` | `jump_to_slide previous` |
| `nextviewedslide` / `playnextdrawslide` | `jump_to_slide next` |
| `setobjstate` | `change_state` |
| `adjustvar` with `set`, `add`, `sub`, `toggle` and so on | `set_variable` with the matching op |
| `media_play` / `media_pause` / `media_seek` to 0 | `play` / `pause` / `stop_media` |
| `pause_animations` | `pause_timeline` |
| `resume_timeline` | `resume_timeline` |
| `open_url` | `open_url` (http, https and mailto only) |
| `close_player` | `exit_course` |
| `set_course_status` | `complete_course` |
| `exe_actiongroup` | The group's actions, inlined (depth limit, cycles cut) |
| `if_action` | A trigger with a `condition` per branch: `else` becomes the negated condition where our condition language can say it, and otherwise the branch is left out with a note. `compare` against variables, `and`, `or` and `varexists` map to the condition language; object-state tests (`<id>.$State`, `#_checked`) map to `object_state`. |
| `show` / `hide` outside timeline ticks | `change_state` to `normal` / `hidden` |

- **Machinery Storyline generates, left out without per-item notes (one count note per slide):**
  - player and frame actions: `enable_frame_control`, `set_frame_layout`,
    `set_window_control_layout`, `enable_window_control`, `setfocus`;
  - the built-in state groups `ActGrpSet*State` and `_setstates`;
  - the question machinery groups `ReviewInt…`, `AnsweredInt_…`, `DisableChoices_…`,
    `…_CheckAnswered` and `eval_interaction`, which our questions replace;
  - `set_volume`, `setdrawreview`, `resetquiz` and `setquizcomplete`.
- A trigger whose objects or layers were left out is dropped and counted.

### Questions

`interactions[]` on a slide record become that slide's question. Storyline draws the question's
objects on the slide, so the objects stay where they are and the question links to them, as the
`.story` importer already does for form-based slides (read `crates/story/src/import/questions.rs`
and `forms.rs`, and follow the same model).

| `type` | Our `kind` |
|---|---|
| `multiplechoice` | `multiple_choice` |
| `multipleresponse` | `multiple_response` |
| `truefalse` | `true_false` |
| `matching` with `statements` | `drag_drop` when its choices and statements are objects on the slide (`choice_<objectid>`), and `matching` otherwise |
| Others | `freeform`, with `correct_when` built from the answer that has `status: "correct"` |

- Choices take their text from `lmstext`, and their correctness from the answer with
  `status: "correct"` (its `evaluate.statements`). Matching pairs come from `kind: "pair"`.
- Points come from `maxpoints` and the answers' `points`. The scoring is `partial` when the quiz
  `scoretype` is `partial` and the kind supports it.
- Feedback: an answer's `actions` that show a layer become our correct and incorrect feedback
  layers. Attempts come from the `$AttemptCount` comparison when it is not 10000, which means
  unlimited.
- `issurvey` questions are not scored.

## Format docs (step 1 of the owner's list)

`docs/formats/storyline-published/`:

- `README.md`: what a published package is, the clean-room rules above, confidence marks and the
  file table, with links.
- `files.md`: the package layout. It lists which files hold data (read) and which are the player
  (never read), how they are encoded (the two wrapper forms and the escaping), how ids join up
  (`slideRefs`, `assetLib` ids, `paths.js` `pr {l, i}`), and how captions work.
- `fields.md`: the catalog of what each field means, grouped by area (course, scenes and slides,
  layers and timeline, objects, text, shapes, states, actions and events, questions, media). Each
  field gets a confidence mark and its import status. It is written from the census and the
  samples, in our own words, with no sample content.
- `schema/README.md`, `schema/census.md` and `schema/census.json`: generated by
  `published-schema`. The census is keyed by the object `kind` (with `#root.<file kind>` for the
  top of each file) and records:
  - each field's value kinds: `bool`, `int`, `float`, `string-token`, `string-text`, `object`,
    `array` and `null`;
  - numeric ranges;
  - enum values under the same privacy rules as the `.story` census (`docs/formats/story/schema/
    README.md` › Privacy rules), applied to JSON keys;
  - the count of projects and occurrences.

  Action and event kinds are listed with the fields each one carries.
- `docs/formats/scorm/importer.md`: the Storyline row now points to the rebuild, and a new
  section "Packages published from Storyline" summarizes the mapping and the limits.

## Tests (step 3 of the owner's list)

- **Unit tests** use small packages that our own test code builds: a `data.js` and slide files
  written as JSON through the encoder the tests own, zipped in memory. They cover the decoder
  escapes, detection and fallback, every mapping row above that has a test value, every limit,
  and hostile input (truncated files, wrong types, cycles in `exe_actiongroup`, huge numbers, NaN
  strings). Nothing in the tests comes from a sample.
- **A corpus test** (`#[ignore]`) reads `COURSECRAFT_PUBLISHED_SAMPLES` (a folder of zips). For
  each package it checks that:
  - the import does not panic;
  - the course validates with no errors;
  - the number of slides equals the content slides in `data.js`;
  - questions ≥ 1 when the package has interactions;
  - every media key resolves.

  It prints a summary table with counts only, never names.
- **Owner check:** the two owner packages are rebuilt with the CLI and compared with:
  - the published package played in a browser;
  - the import of the matching `.story` file, when the owner has one (slide count, titles, text,
    question count).

  The results go in `docs/testing/m84-pr31-report.md`, without sample names or content.

## Out of scope

- The player: menus, resources, glossary, seekbar look, the player's colours and the
  `frame.js` texts.
- Slide masters and layouts. The published output flattens them into each slide, so they come
  back as ordinary objects.
- Motion paths, characters' poses as separate assets (they come in as pictures), 360° images,
  `table` objects, JavaScript triggers (`user.js` is not run and not imported; a note names its
  presence).
- Packages from Rise, Captivate or other tools.

## Amendments after the format notes (2026-12-07)

The format notes (`docs/formats/storyline-published/fields.md`) found eight places where the data
differs from the Mapping above. Where they conflict, these rules win.

1. **`hiddentext` is not visible text.** It repeats the shape's `altText`, so it becomes the
   object's accessible description. It never becomes a text object.
2. **`richvartext` is structured.** Its `vartext` is the same block and span object as
   `acctext`. Only text in message scenes is a markup string.
3. **Starting hidden.** An object that no timeline tick shows:
   - starts `hidden` when some trigger shows it;
   - is left out when its width or height is 0 (a helper object), with no note;
   - otherwise is visible from 0.
4. **Animations have no effect name.** `animationId` is `Entrance`, `Exit` or a generated id, so
   the effect is read from the properties the tweens change:
   - alpha only: fade;
   - position: fly in or out, from the direction of the motion;
   - scale: grow or shrink;
   - rotation: spin;
   - anything else: fade, with a note.
5. **Compound state names.** Names are built from parts such as `_default_Hover_Disabled`. A name
   maps to our built-in state when it has exactly one built-in part after `_default`. Any other
   compound becomes a custom state with the parts joined (`Hover Disabled`). The normal state
   usually does not appear in `states[]`; it is the object's own data.
6. **Kinds the Mapping missed:**
   - `svgimage` becomes an `image` whose source is its SVG asset.
   - `shufflegroup` becomes a group, with a note that its order is not shuffled.
   - Question banks: `data.js` `slideBank.slides` become a CourseCraft question bank, and a
     `slidedraw` becomes our random-draw slide (`docs/spec/course-model.md` › Question banks and
     random draw). The corpus check counts scene slides and bank slides separately.
7. **Smaller corrections:**
   - Slide-level events are in the slide's own `events[]`, not the base layer's.
   - A `linear` background with one colour stop is a solid colour. A background whose `type` is
     `swf` is the picture background (`imagedata`).
   - `variables[]` also holds per-slide and per-quiz variable families that Storyline generates.
     Leave them out by the patterns the format notes record, not only by the `_`/`#` prefix.
   - `gotoplay` can also target `_parent.<slide>`, which means a slide in the same scene.
8. **Paths and transitions.** Path data in the samples uses only absolute `M`, `L`, `C` and `z`.
   The parser still accepts the full command set the spec lists, but tests may stay small. Every
   transition in the samples is `appear`; mapping other names stays best effort.
