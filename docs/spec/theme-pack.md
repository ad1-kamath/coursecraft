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
| `format_version` | `1` or `2`. Writes `1` when CourseCraft 0.22.1 can read the pack's `course.json`, and `2` when its designs, templates, styles or theme use a version 2 feature. This build reads both; a higher number is refused in plain words as made by a newer version | required |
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
- a template may have triggers that act inside its slide or move to the next, previous or last-visited slide, with no dangling targets, no course-ending or quiz-wide actions, no scripts and no web addresses;
- no web objects, links to web addresses or media outside the pack, anywhere;
- SVG and compressed SVG (`.svgz`) media hold no scripts, event handlers, `<foreignObject>`, custom XML entities, `xml:base` or external URLs. In any attribute, style or animation value, `url(...)` may name only a `#fragment` or an embedded picture or font; `@import`, `image-set()`, `image()`, `src()` and `cross-fade()` are refused.
- SVG is found by its content too: markup with an `<svg` tag anywhere in it, plain or gzipped, whatever the file is called. A gzipped file that cannot be unpacked within 5 MiB is refused.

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

Unsafe paths and repeated entries are refused, as for a course. A pack is also refused for:

- a symbolic link;
- an entry that differs from `theme.json` or `course.json` only in letter case;
- two media names that differ only in letter case, or a media file that is also the folder of another;
- a media name with hidden or text-direction characters, or with a letter spelt as a base letter and separate accent mark (rename the file).

A course with any of these still opens.

## Checking

`coursecraft-cli validate <file.cctheme> [--json]` reads the pack and reports problems.

Errors (the pack cannot be written): anything the course checks report as an error; content that does not belong; no slide master; triggers on a master, scripts, web content or outside addresses; media that is used but missing; two designs of one master with the same name; a bad description.

Warnings: anything the course checks warn about; media nothing uses; a design with no title place; theme or variant text that is hard to read on its background; a font that is neither in the pack nor bundled with the app.

Writing is deterministic (the same pack gives the same bytes), writes only media the course uses, and never produces a file the reader would refuse.

## Applying a pack

`theme.apply_pack {description, course, variant?, designs?, templates?, sizes?}` applies a pack to the open course in one undo step. The caller reads and checks the file; `description` is `theme.json` and `course` is the pack's course part. `theme.pack_preview` takes the same and returns the same report without changing anything. The engine checks the pack again and refuses one with errors. If the course was valid and the result would not be, the command is refused and nothing changes.

**Files.** The engine never touches files. Before the command the caller passes the course's files, the pack's course and the pack's files to `prepare_pack_media`, which returns the files to add: identical content is the same file, other content under a taken name (case ignored) gets `name-2` and the pack's references follow it. Transcripts and font licences stay beside their files.

**Order.**

1. Colours and fonts, as `theme.apply` does them, with the variant's colours in place of the pack's. The course keeps its colour palette when the pack has none, and its player bar when the pack's is the default. Font faces the pack embeds are added unless the course has that family, style and weight. Missing families are listed, never replaced.
2. Unless `designs` is `false`: the pack's slide masters and designs come in, scaled to the course's slide size (built-in designs are drawn again at that size).
3. Each slide moves to the matching design, as `slide.set_design` moves it: content keeps its ids, triggers, states, timing, formatting and crops. Bank slides and saved templates move too. Feedback layouts are only recoloured.

**Matching.** A slide on a layout moves to the pack's design with the same built-in key or the same layout name (spaces trimmed, case ignored) that its content fits (creating no new leftovers; objects already waiting with `place: ""` re-enter if room opens, else stay waiting); else to the only pack design with the same places (same kinds and counts), if its content fits. Otherwise it keeps its layout, recoloured, and the report says why. A slide on no layout or on a slide master of its own stays as it is, except that a slide drawing under the course's main slide master takes the pack's (keeping only `place` values whose placeholder exists with a matching kind).

**Ids and origin.** Pack ids never take ids the course has used; references inside the pack follow. Decorations of designs that are not unedited built-in designs are renamed so that they cannot share an id with slide objects. Named text styles the designs use are reused when the course has an equal one, else added. Each master brought records its pack, its id there and a print of what was brought (`pack` in the course file).

**Applying again.** A pack with the same `id` updates the masters it brought instead of adding copies, and changes nothing (no undo step) when nothing differs. A design the author edited since is kept as it is and listed. `theme.apply`, the theme colour commands, `course.recolor`, changing or deleting a text style and changing the slide size do not count as editing.

**Removal.** After the move, unused masters go if they came from another pack and were not edited, or are unedited built-in designs that slides used until then. Preserved masters and the author's own stay. Font faces brought by an earlier pack (recorded in `editor.pack_fonts`) go when nothing in the course uses their family any more; fonts embedded by the author stay.

**Templates.** Unless `templates` or `designs` is `false`, the pack's slide templates join the course's templates, on the designs brought, with ids the course has not used (a template's references to itself follow). Each records its pack like a master does, so applying again updates an unedited one, keeps one the author edited and lists it, and adds no copies. A slide made from a template, and a template saved to a library, carry no record.

**Report.** `{changed, slides_moved: [{slide, design}], slides_kept: [{slide, reason}], designs_added, designs_updated, designs_kept_edited, designs_removed, templates_added, templates_updated, templates_kept_edited, fonts_added, fonts_missing, fitted_inside, colors_changed, contrast_fixes}`. `slides_moved` lists slides of the course, not its saved slide templates, which move too.

## From the command line and agents

`coursecraft-cli packs`, `apply-pack` and `save-pack`, and a `{"pack": ...}` form of the two commands above in `run`, `batch`, MCP and the control channel, read and write pack files as the editor does. See [cli.md](../cli.md#slide-designs-and-theme-packs).

## In the editor

Design › Themes, opened, lists the installed packs under **Theme packs** and offers **Open theme pack…**, **Save theme as pack…** and **Manage theme packs…**. A `.cctheme` opened with File › Open, double-clicked (Windows and Linux), dropped on the window or given at launch shows the pack first; nothing is added before Apply or **Add to my theme packs**. A pack renamed to `.ccraft` is recognised too.

Six packs are built in (Atlas, Signal, Orchard, Harbour, Kite, Ledger). They are drawn by the engine, listed before the installed ones (in the browser too, where their text shows in Inter because the font files are not carried), and can be applied and exported, but not renamed or deleted.

The desktop library is the folder `theme-packs` in the app's configuration folder, one `.cctheme` per pack. Two packs with one name get two files. A file that cannot be read is listed as damaged and is never changed or removed by the app on its own. A file that changed on disk since it was listed is not renamed, replaced or deleted.

Saving a pack leaves out what a pack may not hold (triggers on masters, web objects, outside addresses, unused media) and lists it first. The course is not changed. Replacing an installed pack of the same name keeps its id; otherwise the new file gets a new one. The browser editor opens and downloads pack files and has no library.
