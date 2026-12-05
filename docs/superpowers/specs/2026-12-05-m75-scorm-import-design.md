# M75 Import SCORM packages: design

Status: approved for planning by the owner on 2026-12-05. Plan:
`docs/superpowers/plans/2026-12-05-m75-scorm-import.md`.

## Why

Authors who leave another tool bring old SCORM packages, often with no source project. Today
CourseCraft can publish SCORM but not read it: `coursecraft-scorm` only writes manifests. The
SCORMCraft comparison of 2026-12-05 showed a working importer (MIT, Rust); this design takes the
capability, written for our model, layers and safety rules.

## What the author gets

File › Import › SCORM Package… (and a SCORM `.zip` dropped on the window, and
`coursecraft-cli import-scorm <package.zip> -o <out>`) opens the package as a new, unsaved
course, with an import report, as `.story` and `.pptx` imports do.

| In the package | In the course |
|---|---|
| A package CourseCraft published (root `course.json` that parses and has no validation errors, plus `imsmanifest.xml`) | That course, exactly, with every file under `media/` it refers to. No conversion. |
| `organizations` › default `organization` (else the first) | Course title (else the manifest's `metadata` title, else the file name); item and organization titles are cut to 200 characters |
| A top-level `item` with child items | A scene named after the item; its descendants' slides in document order |
| Consecutive top-level items without children | One scene named after the course |
| An item with `identifierref` | Slides from its resource (below); an item whose resource is missing or empty gives one title slide |
| `adlcp:masteryscore` (1.2, 0–100) or `imsss:minNormalizedMeasure` on a primary objective with `satisfiedByMeasure="true"` (2004, 0–1) | `quiz.passing_percent`, only when the import produced questions; otherwise a note |
| Resource whose launch page is static HTML | Text, picture, audio and video objects (allow-list below); split across slides when it does not fit |
| Resource whose launch page is interactive | One slide with a `web` object (folder source) over the whole slide, playing the original page with a local SCORM API |
| Resource of a QTI type, or whose launch file is QTI XML | One question slide per item |
| Launch file that is a picture, audio or video | One slide with that object |
| Anything else (Flash, PDF, unknown) | The file kept as media, and a slide that says it can't be shown |
| A package published from Storyline | Its pictures, audio and video kept as media (at most 300); one slide that says to import the `.story` project; nothing of its player |

### Static HTML

A page is **interactive** when it has, outside `<head>` boilerplate: a `<script>` that is not SCORM
plumbing (a script is plumbing when its `src` file name or its text contains, case-insensitive,
one of `lmsinitialize`, `lmsfinish`, `lmscommit`, `lmsgetvalue`, `lmssetvalue`, `api_1484_11`,
`apiwrapper`, `scormfunctions`, `pipwerks`, `scorm`), an `<iframe>`, `<frame>`, `<frameset>`,
`<object>`, `<embed>`, `<canvas>`, `<form>`, `<input>`, `<select>`, `<textarea>` or `<button>`, or
any `on*` event attribute. Otherwise it is static.

Static pages keep: `h1`–`h6`, `p`, `br`, `ul`, `ol`, `li`, `table` (as text rows, cells joined by
tabs), `b`, `strong`, `i`, `em`, `u`, `a` (text only; `https://` targets become text links),
`img` (`alt` kept), `video`, `audio` (`src` or the first `source`). Everything else contributes its
text only; `script`, `style`, `noscript`, `template` contribute nothing. `h1`–`h2` take the
built-in `h1`/`h2` text styles, `h3`–`h6` `h3`, the rest `normal`.

Layout on the course's slide size (default 1280 × 720): 48 px margin; the page's first heading
becomes the slide title text at the top; body text in one text object per slide, estimated at
95 characters per line and 33 px per line at 960 px wide (scaled by slide width ÷ 960); a slide
is full at 440 px of estimated text height (scaled by slide height ÷ 540); pictures 640 × 360,
video 720 × 405, audio 560 × 64, centred, each on a slide of its own after the text that came
before it. Continuation slides are titled "<title> (2)", "(3)" and so on.

### Interactive pages

The resource's files (its `file` elements, its `dependency` resources' files, the launch file,
and every package file the copied HTML and CSS refer to by a relative `src`, `href` or `url()`)
are copied to `media/web/<folder>/` keeping their paths from the package root, so `../shared/x.js`
from `sco1/index.html` still resolves; the object's `entry` is the launch path. When the launch
`href` carries a query or fragment (`index.html?lesson=2`), the entry is a generated
`coursecraft-launch.html` in the folder root that redirects the frame to the full launch address
(`<meta http-equiv="refresh">`), so the page still gets its parameters. One web folder per
resource, however many items use it. `<folder>` is
`sco-` plus the resource identifier with every character outside `[A-Za-z0-9_-]` as `-`,
deduplicated with `-2`, `-3`. Every `.html`/`.htm` file copied gets the local SCORM API script
inserted right after `<head …>` (when there is no `<head>`, after `<html …>`; when there is
neither, after a leading `<!doctype …>`, so the page keeps its standards mode; otherwise at the
start): `window.API` (1.2)
and `window.API_1484_11` (2004), every call succeeding, values kept in memory for the page's
life. The original page therefore never finds the real LMS: the published player owns all
tracking. The `web` object is not `trusted` (sandboxed, no same origin). A resource over the web
folder caps (`WEB_MAX_FILES` 500, `WEB_MAX_BYTES` 100 MiB) becomes a title slide and a note.
The object plays in the published web player and browser preview; the desktop draws its
placeholder, and the report says so once.

### QTI

QTI 2.x `assessmentItem` (and `assessmentTest` › `assessmentItemRef`, one level) and QTI 1.2
`questestinterop` › `item`:

| Interaction | Question |
|---|---|
| `choiceInteraction` with `maxChoices="1"` / 1.2 `response_lid rcardinality="Single"` | `multiple_choice` (two choices reading True/False → `true_false`) |
| `choiceInteraction` with `maxChoices` ≠ 1 / `rcardinality="Multiple"` | `multiple_response` |
| `textEntryInteraction` / `response_str` | `fill_in`, `accepted` from the correct responses and `mapEntry` keys |
| `inlineChoiceInteraction` | `multiple_choice`, prompt with `____` where the blank was |
| `matchInteraction`, `associateInteraction` | `matching` |
| others (ordering, hotspot, extended text, upload, …) | left out, noted |

An item with no recoverable correct answer is left out and noted. Points default to 10.

## Hostile input

| Limit | Value |
|---|---|
| Package entries | 20 000 |
| One entry inflated | 512 MiB (256 MiB in the web build) |
| Whole package inflated | 2 GiB (512 MiB in the web build), and at most 200 × the zip's own size (never below 1 MiB) |
| Media kept | media and interactive-page copies together at most the whole-package limit; the rest left out with one note |
| Manifest items | 5 000; nesting 32 (iterative walk, no recursion on input depth) |
| Titles | item and organization titles cut to 200 characters |
| Slides produced | 1 000; scenes 100 |
| HTML converted | 64 MiB across the import, counted once per page; every reading of a static page (re-reads after it left the 4-page cache too) counts against 4 × that; pages past either keep their title only. Interactive pages are read once |
| One HTML page | `craft-html` lexer limits; tags nested past 256 contribute text only |
| QTI | 500 items per resource; 8 MiB per file; 64 MiB across the import; 2000 references per test; XML through `craft-xml` limits |
| Storyline media kept | 300 |
| Report | the first 100 notes, then "…and N more", restored or converted; each note at most 500 characters |

Pages are decoded as UTF-8 (with or without a byte-order mark), else in the charset they declare
(`craft_html::declared_charset`), else as Windows-1252. A reference that names no entry exactly is
looked up again case-insensitively (packages made on Windows mix `Index.HTML` and `index.html`);
query and fragment are ignored for the lookup.

Every reference in the package (`href`, `src`, `xml:base`) is resolved against its file's folder
and must stay inside the package: `..` above the root, absolute paths, `\`, `:` and control
characters are refused, as `coursecraft_format::is_safe_relative_path` refuses them. Media is
checked by its bytes (`craft-sniff`), not its name: page media whose bytes are another kind of
file is left out with a note. The built course is validated; any issue is
an import error with the issues listed (the converter must never produce one).

## Architecture

New crate `coursecraft-scorm-import` (L3, wasm-safe, no filesystem; registered in
`xtask/src/main.rs`). L3 may not depend on `coursecraft-format` (same layer), so the safe-path
rule is the course crate's `is_safe_media_path`. Dependencies: `coursecraft-course`,
`craft-zip`, `craft-xml`, `craft-html`, `craft-sniff`, `serde_json`, `thiserror`.

```rust
pub fn import_scorm(bytes: &[u8], fallback_title: &str) -> Result<Imported, ScormImportError>;
pub fn import_scorm_with_limits(bytes: &[u8], fallback_title: &str, limits: Limits) -> Result<Imported, ScormImportError>;
pub fn looks_like_scorm(bytes: &[u8]) -> bool; // a zip with imsmanifest.xml at its root
pub struct Imported { pub course: Course, pub media: Vec<(String, Vec<u8>)>, pub report: ImportReport }
```

A question slide needs the same scaffolding the editor gives a new one (choice objects, Correct
and Incorrect feedback layers, a Submit button). That code lives in `coursecraft-engine`
(`commands/slide.rs`, `new_bank_slide_with_id` and its helpers), which L3 cannot use, so it moves
to `coursecraft-course` as a pure builder that the engine and the importer both call.

`media` paths are relative to `media/`, the contract `coursecraft_format::save_project` and the
CLI's `write_imported` already take.

No runtime change: the local API script lives in the imported web folder, not in the player, so
`docs/spec/triggers.md` is unchanged.

## Out of scope

Running Storyline-published output, AICC, cmi5 and xAPI package import, IMS Common Cartridge,
sequencing and navigation rules (`imsss` beyond the mastery value), SCORM tracking from inside an
embedded SCO.
