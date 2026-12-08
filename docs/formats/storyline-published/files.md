# Package layout

A published package is a ZIP. Besides the SCORM, xAPI or web wrapper files, it holds the course
data, the player and the media. This page says which is which, how the data files are encoded, and
how ids in one file point into another.

## Files

| Path in the ZIP | What it is | Read? |
|---|---|---|
| `imsmanifest.xml` (SCORM) | The package manifest. Gives the SCORM version and the pass-mark fallback | Yes (by the SCORM importer) |
| `html5/data/js/data.js` | The **course file**: scenes, slide records, variables, quiz, scoring, media list, question definitions, player settings | Yes |
| `html5/data/js/<slide id>.js` | The **slide file**: layers, objects, text, states, timelines, triggers, animations. One per content slide and per question-bank slide | Yes |
| `html5/data/js/paths.js` | The **shapes file**: vector drawings of shapes and of rendered text | Yes |
| `html5/data/js/frame.js` | Player settings: controls, sidebar, menu, colours, labels | Left out; the player is not rebuilt |
| `story_content/<id>_captions.js` | Captions for one audio file | Yes |
| `story_content/<svg id>.js` | One SVG picture (see [SVG assets](#svg-assets)) | Yes |
| `story_content/<id>.mp3`, `.mp4`, … | Audio and video | Media, kept |
| `mobile/<id>.png`, `.jpg` | Pictures. Some are pre-rendered text, with `txt_` in the name | Media, kept |
| `story_content/thumbnail.jpg` | Course thumbnail | Not read |
| `story_content/user.js`, `story_content/triggers.js` | Scripts the author wrote or the tool generated | **Never read** (a note names their presence) |
| `story.html`, `index_lms.html`, `analytics-frame.html` | Launch pages | **Never read** |
| `html5/lib/**` | The player (scripts, styles, fonts) | **Never read** |
| `lms/**` | LMS communication code | **Never read** |
| `html5/data/css/**` | Player styles | **Never read** |
| `*.xsd`, `*.dtd`, `common/`, `extend/`, `unique/`, `vocab/` | SCORM schema files | Not read |

The importer's file reader skips everything marked "Never read". It does not open those files even
to look at their size.

## Wrapper forms

Every data file is one JavaScript call that hands a value to the player. There are three forms. A
file may start with a byte order mark and may have a `;` at the end. Anything else is not data.

| Form | Where | Second argument |
|---|---|---|
| `window.globalProvideData('<kind>', '<json>')` | `html5/data/js/*.js` | A JSON document inside a JavaScript **single-quoted** string. `<kind>` is `data`, `frame`, `paths` or `slide` ✅ |
| `window.globalProvideSvgData('<id>', "<svg…>")` | `story_content/<svg id>.js` | An SVG document inside a JavaScript **double-quoted** string ✅ |
| `globalLoadJsAsset('<path>', {"captions":[{"langCode":"…","data":"…"}]})` | `story_content/<id>_captions.js` | A plain JSON object (not a string). `<path>` repeats the file's own path ✅ |

The `<kind>` of a slide file is `slide`. The kind never tells which slide it is; the file name does.

## Escaping

The string forms use JavaScript escapes. A decoder needs all of these ✅:

- `\'`, `\"`, `\\`, `\/`, `\n`, `\r`, `\t`, `\b`, `\f`;
- `\uXXXX`, with surrogate pairs for characters outside the basic plane;
- `\xXX`;
- a backslash before any other character, which stands for that character.

After unescaping, the result is plain JSON (or SVG). Read the files as UTF-8.

## Captions

A captions file holds one `captions` array. Each entry has `langCode` (a language tag) and `data`.
`data` is a **percent-encoded** WebVTT document: after decoding, it starts with `WEBVTT` and has
`-->` cues, with `\r\n` line ends ✅. In the samples each file has one entry. The asset it belongs to
names the captions file in its `captions` field ([fields.md](fields.md#media-assets)). The importer
decodes the text and keeps it as WebVTT.

## SVG assets

An asset with `jsType: "jssvg"` has no picture file. Its `dataId` (`svg-<id>`) is the first
argument of a `globalProvideSvgData` call, and its `url` is the file that holds the call ✅. The SVG
elements carry an `svg:` prefix in the samples 🟡, so a reader must handle namespaces rather than
match plain `<svg>` or `<path>` text.

## How ids join up

| From | To | Rule |
|---|---|---|
| `scenes[].slides[].html5url` | The slide file | A path under the package root. The slide file's own `id` equals the slide record's `id` ✅ |
| `scenes[].slides[]` of a message scene | Itself | The layers and objects are inline in `data.js`; there is no slide file ✅ |
| `slideMap.slideRefs[].id` | A slide | `<scene id>.<slide id>` ✅ |
| `slideMap.slideRefs[].linksTo[]` | A slide or an action | Entries with `type` `slide` or `action`; the player's navigation graph, not needed for the rebuild 🟡 |
| `quizzes[].sliderefs[].id` and `scenes[].startingSlide` | A slide | `_player.<scene id>.<slide id>` ✅ |
| `gotoplay` target | A slide | `_player.<scene id>.<slide id>`, or `_parent.<slide id>` for a slide of the same scene ✅ |
| `slidedraws[].sliderefs[].id` | A slide of the question bank | The bare slide id ✅ |
| Object reference (`objRef.value`) | An object, layer or group | A bare id; `<group id>.<object id>` for a child of a group; `_this`, `_parent` and `_parent._parent` are relative paths (`_children` shows up in action-group ids); `_player.…` reaches the player ✅ |
| Layer reference (`show_slidelayer`, `hide_slidelayer` `objRef.value`) | A layer | A layer id, or `_parent`, which we read as the layer the action runs in 🟡 |
| `imagedata.assetId`, `audio.assetId`, `videodata.assetId`, `background.imagedata.assetId` | `assetLib[].id` | The `id` of an asset ✅ |
| `assetLib[].url` | A file in the ZIP | A relative path ✅ |
| `assetLib[].maskref` | Not an asset id | A running number, one per masked picture; it points at nothing we could find ❓ |
| `vectorData.pr`, `vectortext.pr` `{l, i}` | A shape in `paths.js` | `paths.<l>["commandset-<i>"]`, with `l` equal to `Lib` or `common` ✅ |
| `<use data-reference-type="text" data-reference-id>` in a shape | A text block of the same object | The `id` of one of the object's `textLib` entries ✅ |
| `textdata.linkId` | The state the text belongs to | `txt_<id>` or `txt__default_<state tokens>_<id>` ([fields.md](fields.md#text-blocks)) |
| `interactions[].choices[].id` | A slide object | `choice_<object id>`; `statements[].id` is `statement_<object id>` ✅ |
| `asset.captions` | A captions file | A path under `story_content/` ✅ |

Ids are short mixed-case strings (about eleven letters and digits) made by the tool. They are
unique inside the package, not across packages.

## Limits on reading

The decoder and the reader bound size, depth and counts before they allocate: a decoded course file,
a slide file and the shapes file each have a byte limit, JSON nesting is capped, and the number of
slides, objects, triggers and shape paths is capped. Past a limit, the rest is left out with one
note. The values are in the [M84 design](../../superpowers/specs/2026-12-07-m84-storyline-published-import-design.md#limits).
