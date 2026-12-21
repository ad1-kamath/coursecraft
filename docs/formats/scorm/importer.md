# The SCORM importer (`coursecraft-scorm-import`)

`coursecraft-scorm-import` (layer 3, wasm-safe, no filesystem) reads a SCORM 1.2 or 2004 package
(a `.zip`) and returns a validated `Course`, its media and an import report. Design:
`docs/superpowers/specs/2026-12-05-m75-scorm-import-design.md`.

Where it is used:

- **Editor:** File › Import › SCORM Package… A SCORM `.zip` opened with File › Open, or dropped on
  the window, imports the same way (a `.zip` without `imsmanifest.xml` at its root is not touched).
  The package opens as a new, unsaved course: Save asks where to write the `.ccraft`, and the
  import report shows what was kept, changed and left out. The web build has the same entry and
  drop handling as PowerPoint import.
- **CLI:** `coursecraft-cli import-scorm <package.zip> -o out.ccraft` (or `-o folder/`) writes the
  project and prints the summary and one line per note.
- **Library:** `coursecraft_scorm_import::import_scorm(bytes, fallback_title)`;
  `looks_like_scorm(bytes)` tells a SCORM zip from any other.

## What the author gets

| In the package | In the course |
|---|---|
| A package CourseCraft published (root `course.json` that parses and has no validation errors, plus `imsmanifest.xml`) | That course, exactly, with every file under `media/` it refers to. No conversion; the report says "Restored". |
| `organizations` > default `organization` (else the first) | Course title (else the manifest's `metadata` title, else the file name); item and organization titles are cut to 200 characters |
| A top-level `item` with child items | A scene named after the item; its descendants' slides in document order |
| Consecutive top-level items without children | One scene named after the course |
| An item with `identifierref` | Slides from its resource (below); an item whose resource is missing or empty gives one title slide |
| `adlcp:masteryscore` (1.2, 0-100) or `imsss:minNormalizedMeasure` on a primary objective with `satisfiedByMeasure="true"` (2004, 0-1) | `quiz.passing_percent`, only when the import produced questions; otherwise a note |
| Resource whose launch page is static HTML | Text, picture, audio and video objects (allow-list below); split across slides when it does not fit |
| Resource whose launch page is interactive | One slide with a `web` object (folder source) over the whole slide, playing the original page with a local SCORM API |
| Resource of a QTI type, or whose launch file is QTI XML | One question slide per item |
| Launch file that is a picture, audio or video | One slide with that object |
| Anything else (Flash, PDF, unknown) | The file kept as media, and a slide that says it can't be shown |
| A package published from Storyline | Its slides rebuilt from the course data the package keeps: scenes, slides, layers, objects, text, states, animations, triggers, questions and question banks ([below](#packages-published-from-storyline)). When the data cannot be read, its pictures, audio and video are kept as media (at most 300) with one slide that says to import the `.story` project |

How a published Storyline package is laid out and what its data fields mean is in [`../storyline-published/`](../storyline-published/README.md).

A package that is not Restored is **Converted**: the course is built from the package's pages, and
the report lists what changed.

## Static HTML

A page is **interactive** when it has, outside `<head>` boilerplate: a `<script>` that is not SCORM
plumbing (a script is plumbing when its `src` file name or its text contains, case-insensitive,
one of `lmsinitialize`, `lmsfinish`, `lmscommit`, `lmsgetvalue`, `lmssetvalue`, `api_1484_11`,
`apiwrapper`, `scormfunctions`, `pipwerks`, `scorm`), an `<iframe>`, `<frame>`, `<frameset>`,
`<object>`, `<embed>`, `<canvas>`, `<form>`, `<input>`, `<select>`, `<textarea>` or `<button>`, or
any `on*` event attribute. Otherwise it is static.

Static pages keep: `h1`-`h6`, `p`, `br`, `ul`, `ol`, `li`, `table` (as text rows, cells joined by
tabs), `b`, `strong`, `i`, `em`, `u`, `a` (text only; `https://` targets become text links),
`img` (`alt` kept), `video`, `audio` (`src` or the first `source`). Everything else contributes its
text only; `script`, `style`, `noscript`, `template` contribute nothing.

Headings: the page's first heading becomes the slide title text at the top. Headings after it stay
bold text in the body, so the body is one text object with one style. (The title takes the built-in
`h1`/`h2` text style for `h1`-`h2`, `h3` for `h3`-`h6`.)

Layout on the course's slide size (default 1280 x 720): 48 px margin; body text in one text object
per slide, estimated at 95 characters per line and 33 px per line at 960 px wide (scaled by slide
width / 960); a slide is full at 440 px of estimated text height (scaled by slide height / 540);
pictures 640 x 360, video 720 x 405, audio 560 x 64, centred, each on a slide of its own after the
text that came before it. Continuation slides are titled "<title> (2)", "(3)" and so on.

### Text encoding

Pages are decoded as UTF-8 (a byte-order mark is accepted), as UTF-16 when a byte-order mark says
so, and otherwise as Windows-1252. A page that declares any other charset is still read this way,
and the report carries a note naming the charset.

## Interactive pages

The resource's files (its `file` elements, its `dependency` resources' files, the launch file, and
every package file the copied HTML and CSS refer to by a relative `src`, `href` or `url()`) are
copied to `media/web/<folder>/` keeping their paths from the package root, so `../shared/x.js` from
`sco1/index.html` still resolves; the object's `entry` is the launch path. When the launch `href`
carries a query or fragment (`index.html?lesson=2`), the entry is a generated
`coursecraft-launch.html` in the folder root that redirects the frame to the full launch address,
so the page still gets its parameters. One web folder per resource, however many items use it.
`<folder>` is `sco-` plus the resource identifier with every character outside `[A-Za-z0-9_-]` as
`-`, deduplicated with `-2`, `-3`.

Every `.html`/`.htm` file copied gets a local SCORM API script inserted right after `<head ...>`
(when there is no `<head>`, after `<html ...>`; when there is neither, after a leading
`<!doctype ...>`, so the page keeps its standards mode; otherwise at the start): `window.API` (1.2) and `window.API_1484_11` (2004),
every call succeeding, values kept in memory for the page's life. The original page therefore never
finds the real LMS: the published player owns all tracking. The `web` object is not `trusted`
(sandboxed, no same origin). A resource over the web folder caps (500 files, 100 MiB), or over
what the import may still keep (below), becomes a title slide and a note. A `url()` or `@import`
reference longer than 2048 bytes is not followed.

Interactive pages play in the published course and in the browser preview. The desktop editor
draws a placeholder for them, and the report says so once.

## QTI quiz items

QTI 2.x `assessmentItem` (and `assessmentTest` > `assessmentItemRef`, one level) and QTI 1.2
`questestinterop` > `item`:

| Interaction | Question |
|---|---|
| `choiceInteraction` with `maxChoices="1"` / 1.2 `response_lid rcardinality="Single"` | `multiple_choice` (two choices reading True/False become `true_false`) |
| `choiceInteraction` with `maxChoices` other than 1 / `rcardinality="Multiple"` | `multiple_response` |
| `textEntryInteraction` / `response_str` | `fill_in`, `accepted` from the correct responses and `mapEntry` keys |
| `inlineChoiceInteraction` | `multiple_choice`, prompt with `____` where the blank was |
| `matchInteraction`, `associateInteraction` | `matching` |
| others (ordering, hotspot, extended text, upload, ...) | left out, noted |

An item with no recoverable correct answer is left out and noted: the importer never guesses.
Points default to 10. A QTI file that several resources refer to is read once, and its questions are
reused. A QTI file over 8 MiB is skipped with a note; all QTI files together are read up to 64 MiB
(the rest are skipped with one note); an `assessmentTest` follows its first 2000
`assessmentItemRef`s.

## Packages published from Storyline

A SCORM package published from Storyline is often the only copy of a course whose `.story`
project was lost. The package keeps the whole course as data, so the importer rebuilds the slides
from it (M84). Design: `docs/superpowers/specs/2026-12-07-m84-storyline-published-import-design.md`.
The field catalog, with what each field means and what the importer does with it:
[`../storyline-published/fields.md`](../storyline-published/fields.md).

**When.** The package is Storyline output and `html5/data/js/data.js` decodes to course data with
scenes. The importer reads only the data files (`data.js`, the slide files, `paths.js`, the SVG and
caption files) and the media, never the player. The report says "Converted", and its first note is
"Rebuilt from a package published from Storyline: N slides in M scenes. Check the course: …".

**The fallback.** When the data is missing or cannot be read, when there is nothing to rebuild,
or when the rebuilt course does not validate, the importer keeps the package's media and makes one
slide that says to import the `.story` project, as before M84. A note says why.

What the author gets:

| In the package | In the course |
|---|---|
| Scenes (the player's message scene is skipped) | Scenes, in order. The title is the scene's name, or "Scene n" |
| Slide records and slide files | Slides with their titles, size (from the first slide), transitions and backgrounds (colour, gradient or picture) |
| Layers | The base layer and feedback layers ("Layer n": the package keeps no layer names), with modal, pause-the-base and revisit settings |
| Shapes | `path` objects for plain vector shapes (fill, outline, holes); other drawings (gradients, clips, several groups) as an `.svg` picture with their text on top. Drop shadows are kept |
| Pictures, SVG pictures, video, audio | `image`, `video` and `audio` objects; audio gets captions (as WebVTT) when the package has a captions file |
| Text | Text objects or shape text with paragraphs, alignment, line spacing, bullets and numbering, and runs (font, size, bold, italic, underline, strike, colour). Sizes are read as points. Font names lose the publisher's suffixes, and M82's open-font stand-ins apply. Variable references become CourseCraft references |
| Groups, state groups, scrolling areas | Groups, interactive groups and scrolling panels |
| Timeline ticks and animations | Start and end times; entrance and exit effects read from what the animation changes (fade, fly, grow, spin, wipe and so on). Objects that only triggers show start hidden |
| States | Built-in states (hover, down, selected, visited, disabled) and custom states, with their own text, picture and fill |
| Triggers | Triggers for clicks, hovers, timeline start and end, timeline moments, variable changes, media end, drops and submit, with show or hide layer, jump to slide, change state, set variable, media, pause and resume, open URL, exit and complete. Conditions on variables and object states map to our conditions; action groups are inlined. When an if/else branch changes what its test reads, the answer is saved first in a generated true/false variable named `Import_If_<n>`, which shows in the variable list |
| Variables | Course variables. The player's own variables and the families Storyline generates are left out. Text references to a quiz's score and pass mark map to the course-wide score built-ins (`Course.ScorePoints`, `Course.ScorePercent` and so on) |
| Questions (`interactions`) | Questions on their slides. Choices drawn as objects on the slide give a `freeform` question graded by the objects' `selected` states (see below); choices that are not on the slide keep their kind. Matching on slide objects gives `drag_drop`; other matching gives `matching`. Points, partial scoring, attempts and the correct, try-again and incorrect layers come from the answers |
| Question banks and random draws | Question banks and random-draw slides; bank slides join the quiz through their draw |
| Quiz | The pass mark, and which questions count: when the quiz lists slides, questions on other slides are practice; surveys are practice |

**Choices on the slide.** Storyline draws every choice as an object (or a group) on the slide,
and the rebuilt objects keep their look and triggers. CourseCraft's choice questions draw their
own rows and cannot point at an object, so these questions become `freeform`, graded by which
choice objects are `selected`. Pick-one sets get triggers that clear the other choices and keep a
clicked choice selected. A Submit object that starts disabled is enabled by a click on any choice.
The costs: the editor shows a condition, not a choice list; the LMS gets correct or incorrect, not
the choice; and "answer required" is never raised.

Left out, with a note where it matters:

- The player: menus, resources, glossary, seekbar, its colours and texts, and its Next and
  Previous buttons. Triggers on those buttons are dropped and counted. A question the package
  submitted with the player's Submit button shows it on the bar (`slide.player.show_submit`).
- Slide masters and layouts: the package flattens them into each slide, so they come back as
  ordinary objects.
- Motion paths, tables, 360° images, JavaScript (`user.js` is not run; a note names it), and
  letter spacing.
- Storyline's own question machinery (review marks, answer review, the built-in feedback
  groups), which CourseCraft's questions replace. Review marks stay hidden.
- Drag items that are groups: CourseCraft cannot drag a group, so such a matching question
  hides the cards and shows a matching list in their place.
- Per-choice feedback on choice objects (the first wrong answer's layers are used), shuffled
  choice order (kept in the authored order), and a draw's exit action.
- A trigger whose object or layer was left out, and conditions our condition language cannot
  say.

Limits (anything past one is left out with one note):

| Limit | Value |
|---|---|
| `data.js` file | 64 MiB |
| One slide file | 32 MiB |
| `paths.js` | 64 MiB |
| Slide, vector picture and caption files read | only those `data.js` names (slide records within the slide limit, `assetLib` files), 256 MiB together per import |
| Slides, scenes | the importer's limits (1 000 slides, 100 scenes) |
| Layers per slide | 500 |
| Objects per slide, nested groups included | 4 000 |
| Triggers per slide | 2 000 |
| Nested action groups | 16 deep, cycles cut |
| Condition | 256 parts per trigger, 500 000 per slide, 5 000 000 per import |
| Expanded trigger actions | 50 000 per slide, 500 000 per import |
| Shape paths per shape; points per path | 200; 2 000 |
| SVG drawings | a work budget of 256 MiB per import; SVG is written through an allow-list, so no script, outside reference or unsafe CSS survives |
| Choices, answers | 64 choices and 100 answers per question; 20 choices per pick-one set get radio triggers |

## Hostile input

The package is hostile input. Every limit below is enforced; a package past one imports what is
inside the limit and notes the rest, or is refused with a message that says why.

| Limit | Value |
|---|---|
| Package entries | 20 000 |
| One entry inflated | 256 MiB (256 MiB in the web build) |
| Whole package inflated | 1 GiB (512 MiB in the web build), and at most 100 x the zip's own size (never below 1 MiB) |
| Media kept | Media and interactive-page copies together at most the whole-package limit (1 GiB; 512 MiB in the web build), so an import holds about the package size at most; past it, the rest is left out with one note |
| Manifest items | 5 000; nesting 32 (iterative walk, no recursion on input depth) |
| Manifest & QTI XML | 16 MiB input, 200 000 nodes; 10 000 resources per manifest, 10 000 files per resource |
| Titles | item and organization titles cut to 200 characters |
| Slides produced | 1 000; scenes 100 |
| HTML converted | 64 MiB across the import, counted once per page; every reading of a static page (one read again after it left the cache of the last 4 too) counts against 4 x that; pages past either keep their title only, with one note. An interactive page is read once per import |
| One HTML page | `craft-html` lexer limits; tags nested past 256 contribute text only |
| QTI | 500 items per resource; 8 MiB per file; 64 MiB across the import; 2000 references per test; XML through `craft-xml` limits |
| Storyline media kept | 300 |
| Interactive resource | 500 files, 100 MiB; each HTML and CSS file is scanned once per import |
| Report | the first 100 notes, then "…and N more", for restored and converted packages alike; each note at most 500 characters, ending with "…" when cut |

A reference that names no entry exactly is looked up again case-insensitively (packages made on
Windows mix `Index.HTML` and `index.html`); query and fragment are ignored for the lookup.

Every reference in the package (`href`, `src`, `xml:base`) is resolved against its file's folder, percent-decoded per path segment (refusing `%2f`, `%5c`, `%00`, and invalid UTF-8), and must stay inside the package: `..` above the root, absolute paths, `\`, `:` and control characters are refused. Media is checked by its bytes (`craft-sniff`), not its name: a picture, sound or
video that a static page uses is left out with a note when its bytes are another kind of file
(bytes `craft-sniff` cannot name, such as SVG, are kept). Media keys replace `\`, `:`, `"`, `?`,
`#` and control characters with `_`, and never start with `web/` in any case. The built course is
validated; any issue is an import error with the issues listed (the importer must never produce an
invalid course).

## Out of scope

The Storyline player and anything listed as left out above, AICC, cmi5 and xAPI package import,
IMS Common Cartridge, sequencing and navigation rules (`imsss` beyond the mastery value), SCORM
tracking from inside an embedded SCO.
