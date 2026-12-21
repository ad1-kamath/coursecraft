# Review CSV (`review.csv`, format version 1)

The review CSV is the only exchange format for review comments (see
`docs/testing/m105-plan.md`). A reviewer opens a published `review.html`,
pins comments on slides, and exports this file; the author imports it back
into CourseCraft. The file is plain text a spreadsheet can open, and it is
never embedded in a course or an LMS package.

Source of truth: `crates/format/src/review_csv.rs`
(`coursecraft-format`). The format has a header row: the header names are
the version 1 column set below. There is no separate version row.

## Columns

One row per comment, in this exact order when written. The header row uses
these names, lowercase:

| # | Header | Meaning | Required header |
|---|---|---|---|
| 1 | `comment_id` | Stable id of the comment. The same comment keeps this id in every round. | yes |
| 2 | `reply_to` | `comment_id` of the comment this replies to; empty for a top-level comment. | no |
| 3 | `slide_id` | Id of the slide the pin is on. Identity is the id, never the slide number or title. | yes |
| 4 | `slide` | Display label as exported, e.g. `Slide 3: Title`. For people reading the CSV; an importer must not use it to find the slide. | no |
| 5 | `layer` | Layer id the pin is on; empty for the base slide. | no |
| 6 | `x` | Pin position, slide pixels from the slide's left edge. Empty when the comment has no position. | no |
| 7 | `y` | Pin position, slide pixels from the slide's top edge. Empty when the comment has no position. | no |
| 8 | `time_ms` | Timeline position in whole milliseconds, at least 0. Empty when the comment has no time. | no |
| 9 | `reviewer` | Display name of the reviewer who wrote the comment. | no |
| 10 | `date` | When the comment was written, ISO 8601 (writers use UTC, e.g. `2026-12-21T10:30:00Z`). Readers keep the text as written and do not parse it. | no |
| 11 | `comment` | The comment text. Must not be empty. | yes |
| 12 | `status` | `open`, `fixed`, or `won't fix`. Empty means `open`. | no |
| 13 | `course_id` | Id of the course the comment was exported from. | no |
| 14 | `course_version` | Version of that course when exported, as opaque text. This is the course's version, not the CSV format's. | no |

Header matching on read is case-insensitive and ignores spaces around a
name. A required header that is missing is a fatal error for the file, not
a per-row error. A missing optional header reads as empty in every row.
Unknown columns are ignored. If a known header appears twice, the first
column wins and later ones are ignored, like unknown columns.

## Writing

- UTF-8 with a byte-order mark (BOM), so spreadsheets open non-ASCII text
  correctly.
- Comma delimiter, CRLF line endings, one record per line; the last record
  also ends with CRLF.
- RFC 4180 quoting: a field containing a comma, a double quote, CR or LF
  is wrapped in double quotes, and a double quote inside is written twice.
- Numbers are plain decimal text with no grouping: `x` and `y` use `.` as
  the decimal point, whole values have no decimal point, and `time_ms` is
  a plain integer.
- `status` is written exactly as `open`, `fixed`, or `won't fix`.
- Formula safety: a cell whose first character is `=`, `+`, `-`, `@`, tab,
  or carriage return is written with a leading `'` (see "Formula cells").
- A file with no comments is just the BOM and the header row.
- The writer refuses a cell containing a NUL or another control character
  (C0 and C1 controls, DEL included; tab, CR and LF are allowed), a cell
  over the size cap below, a non-finite `x` or `y`, an empty `comment_id`,
  `slide_id`, or `comment`, or more rows than the row cap, so it never
  writes a file its own reader would reject. The same control-character
  rule is the one `comment.add`, `comment.reply` and import apply, so a
  comment they accept always exports. Unicode noncharacters such as
  U+FFFE and U+FFFF are not control characters: the writer emits them
  and the reader takes them back.

## Reading

- Encodings: UTF-8 with or without BOM, and UTF-16 little-endian or
  big-endian with a BOM (Excel's "Unicode text"). A BOM-less UTF-16 file
  whose pattern of zero bytes is unmistakable is also accepted. Anything
  else, invalid UTF-8, lone UTF-16 surrogates, and an odd trailing byte
  are a fatal encoding error. A leading U+FEFF character left by decoding
  is dropped.
- Delimiter: detected from the header row only, by counting commas, tabs (Excel Unicode Text) and
  semicolons outside quotes there; the more frequent wins and a tie is a
  comma. Excel in many locales re-saves CSV with semicolons, which this
  accepts, including its decimal commas: when the delimiter is `;`, a
  number field such as `12,5` reads as `12.5`.
- Records end with CR, LF, or CRLF. A quoted field may contain delimiters
  and line breaks. Blank lines are skipped. A row with fewer fields than
  the header reads the missing trailing fields as empty; fields past the
  last header column are ignored, which covers the trailing empty columns
  Excel adds when it re-saves a file.
- `x` and `y` may be empty, signed, fractional, or in exponent form
  (`1e3`); a non-finite or unparsable value is a per-row error. `time_ms`
  must be empty or a whole number at least 0.
- `status` reads case-insensitively; `wont fix`, `wontfix`, `wont_fix`,
  `won't_fix`, `won't-fix` and the curly-apostrophe spelling all read as
  `won't fix`.
  Any other non-empty status is a per-row error.
- Text fields (`slide`, `reviewer`, `comment`) keep their exact text
  apart from formula unescaping. Id fields (`comment_id`, `reply_to`,
  `slide_id`, `layer`, `course_id`, `course_version`), `date`, and the
  numeric and status fields are trimmed of surrounding spaces. `date` is
  not parsed, so a date a spreadsheet reformatted while editing still
  imports as written.
- Broken quoting is a per-row error: a quote inside an unquoted field,
  characters after a closing quote, or a quoted field that never closes.
  An unterminated quote ends parsing there, because no later record
  boundary can be trusted; rows read before it are kept.

### Formula cells

Spreadsheets run a cell starting with `=`, `+`, `-`, or `@` as a formula.
Writers therefore write such a cell with a leading `'`; a leading tab or
CR gets the same treatment. If any number of literal apostrophes precede
one of those characters, the writer adds one more apostrophe. The reader
removes exactly one from such a run. Other apostrophes stay unchanged.
The byte cap includes all framing and guards. Cell limits apply to decoded values.

## Limits

All limits apply before and while reading, so a hostile file gets a clear
error instead of exhausting memory:

| Limit | Value | Effect |
|---|---|---|
| File size (`MAX_REVIEW_CSV_BYTES`) | 32 MiB | Fatal `TooLarge`, checked from the byte length (or after reading at most cap + 1 bytes from a stream) before any parsing |
| Comment rows (`MAX_REVIEW_CSV_ROWS`) | 200,000 records after the header, blank lines not counted | Fatal `TooManyRows` |
| Cell size (`MAX_REVIEW_CSV_CELL_BYTES`) | 256 KiB per cell | Per-row error; the row is skipped |
| Columns per record (`MAX_REVIEW_CSV_COLUMNS`) | 128 fields | Per-row error; the row is skipped |

## Errors

Fatal errors refuse the whole file: too large, too many rows, undecodable
text, an empty file, a broken header row, or a missing required header.
The parser counts all refused rows and keeps the first 1,000 diagnostics
alongside the rows that did read successfully: each error names its row
and says what is wrong, and that row is skipped. Row numbers count CSV
records with the header as row 1, so the first comment is row 2; a quoted
field spanning lines is still one record. Reading never panics, whatever
the bytes.

## Merge rules

The reader returns rows as written, in file order, duplicates included;
merging is the importer's job. The contract an importer follows:

- A batch of up to 100 files shares the 32 MiB byte limit. The summary
  counts all rejections and lists up to 1,000 with file and record numbers.
- For conflicting rows the later RFC 3339 instant wins, including fractional
  seconds and UTC offsets. A valid timestamp outranks a missing or reformatted
  one. Ties, including two unreadable dates, keep the stored comment.
- Exports use the build id when available, otherwise the schema version.
  Older-version warnings compare dotted numeric components, ignoring trailing
  zeroes. Opaque build names remain unordered.
- Identity is `comment_id` within a course. The same id in a later round
  is the same comment, updated; a `reply_to` naming another id attaches
  the row to that comment's thread.
- A row identical in every field to one already imported is a duplicate
  and changes nothing. A row with a known id but different fields is a
  change to that comment, not a new one.
- A comment absent from an exported file is not deleted: exports may be
  filtered, so absence proves nothing.
- `slide_id` is the pin's identity. The `slide` label is display text
  only. A comment whose slide id is no longer in the course is kept and
  reported as on a deleted slide, not dropped.
- `course_id` and `course_version` say where a row came from. The reader
  does not reject a row from another course or an older version; the
  importer warns about it.

## Versioning and future columns

Version 1 is the fourteen headers above. `course_version` is the course's
version, copied verbatim; it is not the format version (the code exposes
`REVIEW_CSV_FORMAT_VERSION = 1` for the format itself).

Future writers may append new columns after `course_version` without
breaking version 1 readers, which ignore unknown columns by header name.
Existing columns must not be removed, renamed, or reordered in a way that
changes their meaning without a new format version; a reader that meets a
header set it does not know still reads the columns it knows and ignores
the rest.
