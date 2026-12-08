# Published-package schema census

This folder maps every kind of object, and every field on it, that the data files of a package
published from Storyline use. It is the base for the field catalog (`../fields.md`) and for the
rebuild in `coursecraft-scorm-import` (`crates/scorm-import/src/published/`). Read the clean-room
rules in the [M84 design](../../../superpowers/specs/2026-12-07-m84-storyline-published-import-design.md)
first: only data files are read, never the player.

| File | What it is |
|---|---|
| [census.md](census.md) | Generated census, one section per object kind: where it appears, its parents, and each field with its value kinds, numeric range and, for enum-like fields, its values |
| `census.json` | The same census, machine-readable, for tools and checks |

## Regenerating

```sh
cargo xtask published-schema /path/to/samples            # writes census.md and census.json here
cargo xtask published-schema /path/to/samples -o out/ --min-files 3   # list only values seen in 3+ packages
```

The tool (`coursecraft_scorm_import::published_census`) reads every `.zip` under the folder. A zip
without `html5/data/js/data.js` is skipped. For each package it decodes the data files only:
`html5/data/js/*.js` (`data`, `frame`, `paths` and one file per slide) and
`story_content/<id>_captions.js`. SVG assets, scripts (`user.js`, `triggers.js`), the player and
media are not walked. Rerun it when the sample set grows and commit both files together.

## What the census records

- **Object kinds.** Each JSON object is filed under a key:
  - its `kind` field, when it has one that looks like format vocabulary (`vectorshape`,
    `show_slidelayer`, `onrelease`, …); any other `kind` goes under `#other`;
  - `#svg` for the SVG node trees of `paths.js` (objects with a `nodeType`);
  - `#root.<file kind>` for the top of each file (`#root.data`, `#root.slide`, `#root.paths`,
    `#root.frame`, `#root.captions`);
  - `<parent key>.<field>` for any other object, such as a slide's `background`.
  - A field named `*` stands for a map whose keys are not vocabulary (ids, names). Its values are
    merged.
- **Value kinds** per field: `null`, `bool`, `int`, `float`, `string-empty`, `string-token`,
  `string-color`, `string-id`, `string-path`, `string-markup`, `string-text`, `object` and
  `array`. An array's items are recorded on the same field, so a field of numbers in a list shows
  `array` and `int`. Numbers, and strings that hold numbers, also get their range.
- **Values** of enum-like fields: fields with at most 48 distinct short tokens (numbers: at most
  16). A field with more is `open`.
- **What each kind carries.** The Seen column of a field, read against the kind's own count, says
  how often the field is there. This is how the fields of each action and event kind show up.
- **Counts** of occurrences and of packages, per kind and per field.

## Privacy rules (built into the tool)

The output is committed, the samples are not, so the tool never writes file names, titles, text,
object ids, addresses or media. It prints a value only when all of these hold:

1. the value is a short token without spaces. Free text, colours, paths, markup and anything that
   contains an id (eight or more letters and digits with at least one of each, as generated ids
   are) are only counted, as `string-text`, `string-color`, `string-path`, `string-markup` or
   `string-id`;
2. the field's name does not suggest it holds names, titles, text, ids, values typed by an author,
   paths, addresses or credentials (`name`, `title`, `text`, `value`, `id`, `url`, `src`,
   `font…`, `lang…`, `ref`, `link`, `var…`, `data`, `content`, …) and is not a `*` map field;
3. a token starts with a letter, `_` or `$` (a token that starts with a digit is a generated
   reference);
4. a string token was seen in at least two packages, whatever `--min-files` says (a word one
   author typed, or an id with no digit, shows up in one package only);
5. the value was seen in at least `--min-files` packages (default 1: everything seen once is
   catalogued). The exception is an enum-shaped field, where the common values already cover 90 %
   of uses: its rarer values are listed too, with their package count, but only when they look
   like format vocabulary (a number, a boolean, or an identifier of at most 32 characters).

Field names get their own filter. A name or kind of 9 to 13 letters and digits that mixes upper
and lower case (the shape of a generated id, and of many camelCase words) is printed only when seen
in at least two packages; the census says how many names it left out. A name is printed only when it is an identifier (letters first,
then letters, digits and `_ - $ . :`, at most 40 characters, no id). An object with such a key
that is not, or with 60 or more keys, or that sits under a keyed collection (`actionGroups`,
`string_table`, `slideMap`, `colorGroups`), is folded into one `*` field.

Review the diff for anything that looks like content before committing a regenerated census.
