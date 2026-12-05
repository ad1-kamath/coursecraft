# `.story` field catalog

Every element and attribute the [census](../schema/README.md) found, grouped by area, with what it
means, how sure we are, and what the importer does with it. Each page opens with a **Features**
table (what an author builds in the authoring tool, which structures hold it, and how far import
goes), then the **Fields**, one block per element.

| Page | Area |
|---|---|
| [package.md](package.md) | Container parts: content types, relationships, properties, feature manifest, summary |
| [project.md](project.md) | The story part: variables, scenes, media library, menu, project settings, publish and LMS settings |
| [player.md](player.md) | Player settings: controls, colours, text labels, menus, resources |
| [slides.md](slides.md) | Slides, layers, transitions, player navigation per slide |
| [objects.md](objects.md) | Objects, geometry, fills, lines, colours, media, inputs, vectors |
| [text.md](text.md) | Rich text documents, paragraphs, placeholders' plain text |
| [states.md](states.md) | Object states and backgrounds |
| [timeline.md](timeline.md) | Timeline, object timing, animations, motion paths |
| [triggers.md](triggers.md) | Triggers, events, actions, parameters, conditions |
| [questions.md](questions.md) | Questions, choices, scoring, feedback, results, banks |
| [masters.md](masters.md) | Masters, layouts, placeholders, theme colours and fonts |

## Reading a row

| Column | Meaning |
|---|---|
| Field | `(element)` for the element itself, `` `@attr` `` for an attribute, `(text)` for its text, `` `@attr` = `value` `` for one value of a token enum |
| Seen | Uses, then projects (in brackets), across the census sample set |
| Kinds | Value kinds and numeric range; for a value row, what appears with that value (`<child>@attr`, `@attr`) |
| Meaning | Our reading, in our own words |
| Mark | ✅ confirmed · 🟡 observed, meaning inferred · ❓ unknown (see the [format notes](../README.md#confidence-markers)) |
| Status | What `coursecraft-story` does with it (below) |

| Status | Meaning |
|---|---|
| `mapped` | Becomes course data (the Meaning names the `course.json` field after →) |
| `parsed` | Read and used (ids, references, choices between branches) but not stored as such |
| `reported` | Recognised; the import report says it was left out |
| `ignored` | Not read by the importer |
| `unreviewed` | The importer's code names it, but nobody has reviewed the row yet |

A value row that is `ignored` while its field is `mapped` means the importer reads the field but
treats that value as the default. A row with no Meaning and ❓ has not been studied yet; the
summary counts them under "To study".

## Keeping it in step

`cargo xtask story-catalog` rewrites every page's **Fields** section from `schema/census.json`.
It keeps the Meaning, Mark and Status cells, adds rows for new elements, attributes and values
(new elements go to `unsorted.md` until someone moves the block to its page), drops rows the census
no longer has, and refreshes the summary below. Everything above `## Fields` is hand-written and
kept as it is.

The typed model (`coursecraft_story::model`) takes its doc comments from these pages. After
editing a Meaning, Mark or Status, or moving a block between pages, run
`cargo xtask story-model` too; its `--check` in `cargo xtask ci` fails until you do.

`cargo xtask story-catalog --check` runs in `cargo xtask ci`. It fails when a page is out of date,
when a Mark or Status is not one of the above, when a row with no Meaning is not marked ❓, or when a row says `mapped` or `parsed` but the
importer's code (`crates/story/src`, except the census, the tests and the generated `model/`) never names the element and the
attribute. Names are found as string literals, through the typed model (the element's generated
type, the attribute's field after a `.`, a value's enum and variant, mapped back to XML names from
`model/generated/`), as DrawingML preset names for shape elements, or in
this list of names the importer reaches without spelling them: a part's root, every child of a
list (timing contexts, palette slots), and the relationships the package reader follows:

<!-- read-without-name: sld layout master story Document Properties tmCtx paraTmCtx sndTmCtx txtTmCtx vidTmCtx accent1 accent2 accent3 accent4 accent5 accent6 dk1 dk2 lt1 lt2 hlink folHlink custom1 custom2 control1 correct incorrect Relationships Relationship Id Target Type -->

The check is coarse: a name like `type` is also a JSON key in the importer. It catches a row that
claims more than the code can do, not every mistake.

## Summary

<!-- summary -->

| Page | Elements | Rows | mapped | parsed | reported | ignored | unreviewed | ✅ | 🟡 | ❓ | To study |
|---|---|---|---|---|---|---|---|---|---|---|---|
| [masters.md](masters.md) | 43 | 369 | 79 | 17 | 0 | 256 | 17 | 97 | 107 | 165 | 135 |
| [objects.md](objects.md) | 149 | 1917 | 419 | 94 | 0 | 1217 | 187 | 473 | 141 | 1303 | 1284 |
| [package.md](package.md) | 42 | 259 | 0 | 8 | 0 | 251 | 0 | 31 | 160 | 68 | 68 |
| [player.md](player.md) | 91 | 318 | 0 | 2 | 0 | 316 | 0 | 0 | 3 | 315 | 315 |
| [project.md](project.md) | 100 | 348 | 11 | 15 | 0 | 322 | 0 | 65 | 148 | 135 | 135 |
| [questions.md](questions.md) | 33 | 546 | 60 | 18 | 2 | 443 | 23 | 77 | 237 | 232 | 224 |
| [slides.md](slides.md) | 18 | 164 | 30 | 7 | 0 | 127 | 0 | 38 | 76 | 50 | 19 |
| [states.md](states.md) | 7 | 81 | 4 | 2 | 0 | 75 | 0 | 8 | 60 | 13 | 2 |
| [text.md](text.md) | 24 | 128 | 56 | 0 | 0 | 72 | 0 | 49 | 9 | 70 | 70 |
| [timeline.md](timeline.md) | 34 | 438 | 166 | 10 | 8 | 215 | 39 | 146 | 211 | 81 | 81 |
| [triggers.md](triggers.md) | 30 | 295 | 94 | 28 | 19 | 140 | 14 | 126 | 132 | 37 | 27 |
| [unsorted.md](unsorted.md) | 44 | 287 | 1 | 0 | 0 | 277 | 9 | 1 | 0 | 286 | 286 |
| **Total** | 615 | 5150 | 920 | 201 | 29 | 3711 | 289 | 1111 | 1284 | 2755 | 2646 |
<!-- /summary -->
