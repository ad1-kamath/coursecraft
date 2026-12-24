# Theme packs (`.cctheme`)

A theme pack is a look in one file: colours, colour variants, fonts, slide masters with their designs, and slide templates. It is the `.ccraft` container (a zip of `course.json` and `media/`) with one more entry, `theme.json`. A pack is not a course: opening one as a course is refused with a message that says so. A `.ccraft` renamed to `.cctheme` has no `theme.json` and is refused.

## Entries

| Entry | Content |
|---|---|
| `theme.json` | The description below |
| `course.json` | A [course](course-model.md) that holds only the look |
| `media/...` | The files that course uses, with font licences and transcript files |

## `theme.json`

One object. Unknown fields are ignored on reading.

| Field | Meaning | Limit |
|---|---|---|
| `format_version` | `1`. A higher number is refused as made by a newer version | required |
| `id` | Stable id, made when the pack is created: ASCII letters, digits, `-` | required, 64 |
| `name` | Name of the pack | required, 80 |
| `author` | | 120 |
| `description` | May hold line breaks | 1000 |
| `licence` | | 200 |
| `credits` | List of text | 50 entries of 200 |
| `variants` | `{ "name", "colors" }`. `colors` has the theme colour fields (`accent`, `background`, `text` required; `text_2`, `background_2`, `accent_2` to `accent_6`, `link`, `visited_link` optional) as `#` hex. No fonts. The pack's own theme is shown first and is not repeated here | 6, names 80 and different |
| `made_with` | App version that wrote the pack | 40 |

Control characters and text-direction override characters are removed on reading and are an error when writing. A text over its limit is refused.

## The course part

Allowed: `schema_version`, `id`, `title`, `slide_size`, `language`, `theme`, `masters`, `templates`, `fonts`, `text_styles`. `scenes` is an empty list. Everything else (banks, variables, feedback layouts, start slide, quiz, tracking, player settings, strings, background audio, resources, glossary, editor settings, build id, comments) is an error.

A pack is look only:

- a slide master or design has no triggers;
- a template may have triggers that act inside its slide, but no scripts and no web addresses;
- no web objects, links to web addresses or media outside the pack, anywhere.

## Limits

| | Most |
|---|---|
| Entries | 500 |
| All entries, uncompressed | 256 MiB |
| One entry | 64 MiB |
| `theme.json` | 256 KiB |
| `course.json` | 16 MiB |
| Slide masters and designs together | 100 |
| Templates | 100 |

Unsafe paths and repeated entries are refused, as for a course.

## Checking

`coursecraft-cli validate <file.cctheme> [--json]` reads the pack and reports problems.

Errors (the pack cannot be written): anything the course checks report as an error; content that does not belong; no slide master; triggers on a master, scripts, web content or outside addresses; media that is used but missing; two designs of one master with the same name; a bad description.

Warnings: anything the course checks warn about; media nothing uses; a design with no title place; theme or variant text that is hard to read on its background; a font that is neither in the pack nor bundled with the app.

Writing is deterministic (the same pack gives the same bytes), writes only media the course uses, and never produces a file the reader would refuse.
