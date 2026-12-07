# `.story` project files: format notes

These notes describe how a Storyline 360 project file (`.story`) is laid out on disk, so CourseCraft
can one day **open and import** such a project and, ideally, **save one back**. They are written from
our own analysis of files saved by the application, in our own words.

Status: **import built, export planned.** `coursecraft-story` reads a `.story` project into a
course plus media (File › Open, drag and drop, `coursecraft-cli import-story`, experimental since
0.8.0, `coursecraft_story::IMPORT_ENABLED`); see
[importer.md](importer.md). Writing `.story` is not built. A legal check
(`docs/contributing.md`) is still due before a release ships either direction.

| Read | What it covers |
|---|---|
| [package.md](package.md) | The container: ZIP, OPC parts, content types, relationships, naming, encoding |
| [story-part.md](story-part.md) | The project part: variables, scenes, menu, quiz manager, project settings |
| [slides.md](slides.md) | Slides, layers, objects, text, timeline, states, triggers, questions, masters and layouts |
| [schema/](schema/README.md) | Generated census of every element and attribute, with value kinds and enum values (`cargo xtask story-schema`) |
| [catalog/](catalog/README.md) | Every element, attribute and enum value by area, with features, meaning, confidence and import status (`cargo xtask story-catalog`) |
| [model.md](model.md) | The typed Rust model of every element (`coursecraft_story::model`, `cargo xtask story-model`): how it is generated, typed and kept lossless |
| [importer.md](importer.md) | How `coursecraft-story` maps the format to `course.json`, and what it leaves out |
| [player.md](player.md) | Player and theme settings: where they live, what CourseCraft has, what import keeps, the gaps |
| [writing.md](writing.md) | What a written file needs before the application opens it: package rules, GUID-derived short ids, media, layers, text, freeform questions, and the ladder method for finding a rejected feature |
| [knowledge-roadmap.md](knowledge-roadmap.md) | What we know, what we only suspect, what we don't know, and the samples that will close each gap |

## Confidence markers

Every statement in these notes carries one of these marks, and the roadmap tracks them per area.

| Mark | Meaning |
|---|---|
| ✅ **Confirmed** | Seen consistently across samples, and its meaning is clear from a controlled change |
| 🟡 **Observed** | Seen in samples; the meaning is our best reading but no controlled change proved it yet |
| ❓ **Unknown** | Present but not understood, or expected but never seen |

Promote a statement from 🟡 to ✅ only with a differential sample (see below). Never promote by
guessing from names alone: element names are hints, not proof.

## Ground rules for this work

1. **Own or openly shared samples only.** Analyse `.story` files you authored yourself for this
   purpose, or files their authors published openly for others to download and study (community
   challenge entries, tutorial practice files). Never use client or employer courses, even to "just
   look". Shared files are studied for their **structure** only; their content, text and media never
   enter CourseCraft, its tests or these notes.
2. **Never commit samples.** `.story` files and their unpacked contents stay out of the repository
   (`*.story` is in `.gitignore`). A saved project carries personal data (see "Privacy" below).
   Fixtures for tests, when we write them, are small hand-built packages produced by our own code.
3. **Never cite a sample.** These docs describe the general rules of the format. No file names,
   titles, author names, identifiers, text content or media from any sample appear here. Examples
   use invented placeholders (`R…`, `{guid}`, `…`).
4. **Data, not code.** We study what the application *saves*. We do not decompile, disassemble or
   unpack the application, its player or its installers, and we do not copy its player JS/CSS,
   templates or assets. Element and attribute names are quoted only as far as interoperability needs.
5. **Hostile input.** A `.story` file is untrusted input like any other: bounded sizes, counts and
   nesting, no panics, no path traversal from part names (the same limits as `coursecraft-format`
   and `coursecraft-pptx`).
6. **Lossless is the goal, best effort is the floor.** Import maps what CourseCraft can represent
   and reports the rest. A future writer must keep parts it does not understand rather than drop them.
7. **Public notes from other open-source projects are leads, not proof.** Facts about the format
   that another open-source project publishes (in its docs or code) may seed an importer rule when
   no sample of our own holds the structure. Read them for the facts only: never copy their code,
   text or templates, and respect their licence. Name the source in the module that uses it, mark
   every such rule "from public notes, to verify" in the [knowledge roadmap](knowledge-roadmap.md),
   and check it against a sample of our own before calling it ✅ or 🟡. The form question kinds in
   `crates/story/src/import/forms.rs` came this way, from the Midline importer (MPL-2.0).

## Method: differential samples

The fastest way to learn a field is to change one thing and diff:

1. In the authoring tool, create a new project and save it as `base.story`.
2. Change **one** thing (add a variable, move a shape by 10 px, set a trigger condition) and save as
   `step.story`.
3. Unzip both into separate, empty folders, pretty-print every XML part (and the escaped XML inside
   text and property fields, see `slides.md`), then `diff -r`.
4. Ignore the churn: every save regenerates `verG` version GUIDs and timestamps (see `package.md`).
5. Write what changed into the right page here and update the roadmap row.

Keep the sample set small and named after the feature it proves (`var-number.story`,
`trigger-condition-and.story`), stored outside the repository.

## Privacy

A saved project can hold, in plain text: the author's display name, the OS account name of whoever
created and last saved it, the course title, publish targets (LMS URL, FTP server and user name), and
an encoded LRS password field. An importer must not log these and must not copy publish credentials
into a CourseCraft project; a writer must not invent them.
