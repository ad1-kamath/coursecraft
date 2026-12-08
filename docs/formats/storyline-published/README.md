# Published Storyline packages: format notes

These notes describe the course data inside a SCORM, xAPI or web package that Storyline published.
They are written so CourseCraft can **rebuild the slides** when the `.story` project is lost. The
package is often the only copy left. They come from our own look at packages made for this purpose, in
our own words.

Status: **notes written; the rebuild is built (M84)** in `coursecraft-scorm-import`, module
`published`. It runs inside `import_scorm` when the package is Storyline output and its data file
decodes; otherwise the importer keeps the M80 behaviour. What the author gets, and what is left
out: [the SCORM importer](../scorm/importer.md#packages-published-from-storyline). Design:
[M84 design](../../superpowers/specs/2026-12-07-m84-storyline-published-import-design.md).
Packages from other tools, and the player itself, are out of scope.

| Read | What it covers |
|---|---|
| [files.md](files.md) | The package layout: which files hold course data (read) and which are the player (never read), the three wrapper forms, the escaping, and how ids join up |
| [fields.md](fields.md) | The catalog: what every field means, grouped by area, with a confidence mark and what the importer does with it |
| [schema/](schema/README.md) | Generated census of every kind of object and every field, with value kinds, ranges and enum values (`cargo xtask published-schema`) |

## What a published package is

A published package holds the whole course as structured data. A browser player, which we do not
read, turns that data into the running course. The data has:

- one **course file** with scenes, slide records, variables, the quiz, the media list and the
  question definitions;
- one **file per slide** with its layers, objects, rich text, states, timelines and triggers;
- one **shapes file** with the vector drawing of every shape and of rendered text;
- media files, and a captions file for some audio.

So the slides can be rebuilt from data alone. What does not survive publishing is the author's own
structure: layer names, masters and layouts, the slide library and the project settings. Each slide
comes out flattened.

## Ground rules

These follow the `.story` rules in [`../story/README.md`](../story/README.md#ground-rules-for-this-work).

1. **Data, not code.** We read only the files listed as data in [files.md](files.md). We never open,
   run for analysis, copy or describe the player (`html5/lib/**`, `lms/**`, the page scripts) or
   the two author script files. Tools skip those paths.
2. **Own or openly shared samples only.** The samples are never committed and never cited: no file
   names, titles, text, ids, colours or font names from them. These notes use placeholders
   (`<id>`, `<slide id>`, `…`).
3. **Hostile input.** Every count, size and nesting level is bounded when we read; nothing panics.
4. **Names only for interoperability.** Field and action names (`slideLayers`, `show_slidelayer`)
   are quoted only as far as reading needs.
5. **Our words.** Meanings here are our reading. Nothing is copied from the player or from Storyline
   documentation.

## Confidence markers

Every field in [fields.md](fields.md) carries one of these marks.

| Mark | Meaning here |
|---|---|
| ✅ **Confirmed** | Seen consistently across samples, and its meaning is clear from a controlled change |
| 🟡 **Observed** | Seen in samples; the meaning is our best reading but no controlled change proved it yet |
| ❓ **Unknown** | Present but not understood, or only one value was ever seen so the range is unknown |

We have no differential samples for this format. A meaning read from a name, from a value that
equals another field, or from how a field is used stays 🟡. We use ✅ only for structure we checked
directly in every occurrence: wrappers, encoding, and id joins. Promote a mark only with new evidence, and rerun the census
when the sample set grows.

## The Import column

Each row of [fields.md](fields.md) ends with what the importer does with the field.

| Value | Meaning |
|---|---|
| A CourseCraft field (`slide.title`, `object.opacity`, …) | The importer maps it |
| 🟡 before a mapping | The mapping follows our reading of the field, not a confirmed meaning |
| left out | Read but not imported, with a note when it matters |
| not read | The importer does not look at it at all |

## Open questions

Fields still marked ❓ in [fields.md](fields.md), and readings the importer had to guess. Each one
needs a sample that changes only that setting.

| Field or behaviour | What is not known | What the importer does now |
|---|---|---|
| `transDuration`, `transDir`, `wipeTrans` | Always `0` or a single value in the samples, and every transition is `appear`; the meaning of other values | reads the name and the duration; other names are best effort |
| Layer `startTime` | Always `-1` | not read |
| `data.html5data.mask`, picture `maskref` | A short token and a running number on masked pictures | only an ellipse mask is kept |
| `textdata.device` | A device-variant flag | left out |
| `hideOthers` on `show_slidelayer` | Only `oncomplete` and `never` were seen | `never` keeps the other layers |
| Gradient stop positions | The samples have only one stop at 0, so the scale (0–1, 0–100 or 0–255) is a guess | scaled by the largest value |
| `spans[].style.spacing` | The unit of letter spacing | not read |
| Exit timing | Whether a `hide` tick is the moment an exit animation starts or ends | read as the start |
| "Float in" entrances (a fade with a short move) | Whether a closer effect than fly in is meant | fly in |
| `history_prev` | Whether it means the previous slide in order or the last slide viewed | previous slide |
| `user.js` | Author JavaScript; never run or read | named in a note |
