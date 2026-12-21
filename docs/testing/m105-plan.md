# M105 plan: review and comments

Reviewers comment on a course without installing anything and without a server: the author publishes
one `review.html`, reviewers open it in a browser, pin comments on slides and export a CSV, and the
author imports the CSVs into a Comments panel in CourseCraft. Agreed shape: owner, 2026-12-08 (no
server, CSV only, one self-contained file); scheduled 2026-12-20; ships with M107 in 0.19.0.

Follows the milestone rule: **Part A** builds the steps and ends with a break-it hunt; **Part B** fixes
everything the hunt finds.

## Decisions

- **One self-contained file.** Chrome blocks the player's module script from `file://` (tested
  2026-12-08), so `review.html` inlines the player (classic script), its wasm (base64), `course.json`,
  fonts and media. Video above a size cap (default 50 MB in all) is left out of the file: the reviewer
  gets a "Choose the course folder" button that reads the media from the published folder through the
  browser's file picker. The review copy is a separate publish target, never inside an LMS package.
- **CSV is the only exchange format,** readable in Excel. Columns: comment id, reply to, slide id,
  slide ("Slide 3: Title"), layer, x, y (slide pixels), time (ms), reviewer, date (ISO 8601), comment,
  status (open, fixed, won't fix), course id, course version. UTF-8 with BOM; reads `,` and `;`
  delimiters and Excel's re-saved files; cells that start with `=`, `+`, `-`, `@`, tab or carriage
  return are written with a leading `'` so spreadsheets don't run them as formulas, and the `'` is
  removed on import.
- **Comments live in `course.json`** as an optional `comments` list (skipped when empty, so existing
  files load and save byte-identical), changed only through engine commands, one undo step per action,
  and stripped from every LMS publish.
- **Pins follow slide ids,** not slide numbers; a comment whose slide was deleted is listed as "slide
  deleted" instead of dropped.
- **UI:** File › Publish › For review…, File › Import feedback…, View › Comments (panel), and comment
  pins on the canvas and timeline that the View tab can hide. No new ribbon tab.

### Patent and clean-room guardrails (s1, Neon, 2026-12-21)

Neon's check (`target/m105/patent-report.md`, not legal advice; Google Patents blocked my own spot-check, so the claims are as Neon read them): **buildable with design-arounds.** The no-server, CSV-only design already avoids the cloud-review patents. Active patents with local claims near M105 (Microsoft US10657318B2, US9965475B2, US11030395B2, US10019427B2, US10225291B2; Adobe US9785914B2, US8930843B2; Bluebeam US8443280B2; Figma US20240428486A1 pending) are avoided by these rules, which every step follows:

- `review.html` makes no network calls; comments are typed plain text only (no ink, drawing or screenshot markup); comment ids are made locally (random).
- One current text per comment id: edits and newer CSV rows overwrite it; no per-comment version history or "previous text" view. Replies are separate comments linked by `reply_to`.
- Status is a field on each comment; no activity feed or log of status changes, no messages addressed from one person to another.
- Comment lists (reviewer drawer and Comments panel) show every row at normal visibility with its text; never dimmed or hidden rows for other slides that brighten on hover or focus; no automatic "next or previous comment on another slide" preview; no single-thread pager.
- Navigation only on click or Enter: scrolling a comment list never moves the slide or timeline, and no comment is picked out automatically as "significant".
- Pins: one plain numbered pin style; overlapping pins stack or show a count, never hidden; no stamp toolbox with numbered thumbnails; no video thumbnails attached to comments.
- Timeline marks sit on the slide's playback timeline at `time_ms`, never on a comment-edit timeline.
- When the slide size changes, pins move by geometry only (scaled x and y); comment text is never generated or updated from object properties.
- Words: "For review", "Import feedback", "Comments", "Add comment", "Export comments (CSV)". Never "Share for Review", "Review 360", "ReviewLink", "Create mode"/"Review mode" or "Submit review" in the UI; rename the existing "Share for Review" entries in `docs/ui/`.

## Part A

| Step | What |
|---|---|
| s1 | Patent and clean-room check for pinned review comments on rendered content and offline review files (Neon research or Claude); design-arounds written into this plan before s2 |
| s2 | `docs/spec/review-csv.md` and the CSV reader/writer in `coursecraft-format`: hostile input (huge files, broken quoting, wrong encodings, formula cells, 100k rows), round trip through an Excel-style re-save, merge rules |
| s3 | Course model and engine: `comments` with replies and status; `comment.add`, `comment.update`, `comment.set_status`, `comment.reply`, `comment.delete`, `comments.import_csv` (merge many files, no duplicates, report new, changed, duplicate, slide deleted); `docs/spec/course-model.md` |
| s4 | Publish › For review: the self-contained `review.html` (player, wasm, course, fonts, media inlined; video cap and folder picker); CLI `publish --standard review`; checks that it opens from `file://` |
| s5 | Reviewer mode in the web player: name prompt, pin a comment at a spot and time on a slide or layer, list, edit and delete own comments, reply to earlier rounds' threads, autosave in browser storage per course and version, Export CSV; never shown in LMS packages |
| s6 | Reviewer mode details: keyboard-only pinning, screen reader labels, right-to-left courses (M104), player string overrides, small screens, many comments on one slide |
| s7 | Editor: File › Import feedback… (several CSVs at once), the merge summary, warnings for comments from another course or an older version |
| s8 | Comments panel: grouped by slide, filters (status, reviewer, round), click to jump to the slide, layer and time; set status, reply, delete; Export CSV |
| s9 | Pins on the canvas and comment marks on the timeline, a View toggle to hide them, pins follow the object or spot when the slide size changes |
| s10 | CLI and MCP: `comments list`, `comments export`, `import-feedback`; `docs/cli.md`; a recipe `docs/recipes/review-round.md` |
| s11 | Cross-browser check of `review.html` from `file://` in Chrome, Edge, Firefox and Safari (macOS) and Chrome and Edge on Windows through CI, size limits, a sample review round in `examples/` |
| s12 | Break-it hunt on everything above |

## Part B

Fix every bug from the s12 hunt (`docs/bug-hunt/2026-12-21-break-it-m105.md`: 7 high, 15 medium,
10 low). Each hunt test is in the tree with `#[ignore = "M105 Part B bN: …"]`; the step that fixes it
removes the mark. Findings proven only by a browser probe get a new test in the step that fixes them.

| Step | Findings | What |
|---|---|---|
| b1 | H1, H2, H3, L4 | Publish and export never write over their input: refuse the course folder (and any folder holding the source `course.json`) as the output for every standard, compare file identity (device and inode) as well as paths, prune old review copies when a package is published into the same folder, correct CLI messages |
| b2 | H4, H5, H6, M1, M2, M5, L5, L6 | Reviewer mode never touches the course and never loses a draft: pinning swallows the click (quiz, hotspot, slider, link, word bank, drag), Run JavaScript and Open URL run as published (`docs/spec/triggers.md`), a second pin asks before discarding a draft, focus lands in the comment box, unique accessible nodes, the name prompt is a focused dialog drawn above the start overlay, Escape closes boxes, checked and selected states exposed |
| b3 | M3, M4, M7, M8, L7 | Reviewer mode layout and media: pins under windows, the toolbar wraps on narrow screens, web objects render, media names with `?`, `#` or spaces get the right type, pre-1970 dates |
| b4 | M12, M13, M14, M15, L1, L2, L3 | CSV and comment commands: linear reply-chain validation, padded fields round-trip unchanged, comments on deleted layers stay editable, noncharacters handled the same on input and export, delimiter tie is a comma, C1 controls refused, empty status refused |
| b5 | H7, M6, M9, M10, M11, L8, L9, L10 | Editor: Comments panel stays fast at 10,000 comments (no per-frame quadratic work), For review then Web picks Web, first View › Comments click shows the docked panel, pins for extreme positions (clamped), jumping to a master's comment enters Master View, the other-course warning counts what will import, translatable headings, `feature-parity.md` counts |

Then a Neon review of b1–b5 with its fixes, a full gate, the player build and the perf check.

## Owner checks

- Open a `review.html` from a zip on Windows and macOS by double-clicking, add comments, export, import
  them back.
- Re-save the exported CSV in Excel and import it again.
