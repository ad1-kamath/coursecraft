# M83 check: slides rebuilt from published Storyline packages

Date: 2026-12-07. Milestone: `docs/roadmap.md` › M83. Contract: `docs/formats/scorm/importer.md` ›
Packages published from Storyline.

This report gives counts and findings only. It names no sample and quotes no title, text, id or
other content: the two owner packages are "package A" and "package B".

## Method

1. **Corpus test.** `crates/scorm-import/tests/published_corpus.rs` (ignored by default) rebuilds
   every package published from Storyline in the folder named by `COURSECRAFT_PUBLISHED_SAMPLES`
   and checks each against its own `data.js`:

   ```sh
   COURSECRAFT_PUBLISHED_SAMPLES=/path/to/zips \
     cargo test -p coursecraft-scorm-import --test published_corpus -- --ignored --nocapture
   ```

   For each package: no panic; the course was rebuilt (the first report note starts with "Rebuilt
   from…", so the fallback was not taken); no validation errors; scene slides equal the slide
   records of the non-message scenes; bank slides (counted apart) are at most the bank's slide
   records; draw slides equal the draws; at least one question when the package has interactions;
   every media key the course uses is in the imported media.
2. **Owner check.** Both owner packages were rebuilt with `coursecraft-cli import-scorm`, and their
   matching `.story` sources were imported with `coursecraft-cli import-story`. Package A's source
   is the same version as the package. Package B's source is an **older version** than the
   package, so its differences mix import differences and content changes.
3. **Counts** were read from each course's `course.json` (slides, scenes, layers, objects by kind,
   questions by kind, triggers, states, variables, slide titles compared as a multiset and by
   position).
4. **Look.** Four slides of each package were rendered to PNG with `coursecraft-cli render --mode
   player` at the same moment for both imports, and compared side by side.
5. **Radio re-select check.** `coursecraft-cli simulate` on a rebuilt question slide (below).

## Corpus test

The folder holds three zips: the two owner packages and one that is not a SCORM package (skipped).

| Package | Scenes | Scene slides | `data.js` slides | Bank slides | `data.js` bank slides | Draws | `data.js` draws | Objects | Questions | Media |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| B | 10 | 222 | 222 | 20 | 20 | 1 | 1 | 8,192 | 68 | 659 |
| A | 1 | 30 | 30 | 0 | 0 | 0 | 0 | 982 | 11 | 201 |

Both were rebuilt, both validate with 0 errors, and every media key resolves.

## Owner check

Counts after the fixes below. "Published" is the rebuild from the package; "`.story`" is the import
of the source.

| | A published | A `.story` | B published | B `.story` (older version) |
|---|---:|---:|---:|---:|
| Scenes | 1 | 1 | 10 | 10 |
| Slides (with draw slides) | 30 | 30 | 223 | 223 |
| Bank slides | 0 | 0 | 20 | 20 |
| Slide titles equal, same position | 30 | — | 172 | — |
| Layers | 89 | 89 | 274 | 274 |
| Objects | 982 | 671 | 8,192 | 4,652 |
| Text objects | 149 | 80 | 2,915 | 2,093 |
| Shapes and paths with text | 231 | 225 | 372 | 417 |
| Pictures (SVG drawings included) | 188 | 50 | 904 | 359 |
| Groups | 126 | 85 | 744 | 657 |
| Questions | 11 | 11 | 68 | 68 |
| Question kinds | 9 freeform, 2 matching | 5 freeform, 3 true/false, 1 multiple choice, 2 drag and drop | 68 freeform | 68 multiple choice |
| Triggers | 830 | 425 | 2,827 | 1,387 |
| Object states | 379 | 301 | 1,730 | 1,045 |
| Variables | 45 | 41 | 2 | 2 |
| Validation | 0 errors, 499 warnings | 0 errors, 534 warnings | 0 errors, 3,525 warnings | 0 errors, 2,958 warnings |

Why the counts differ where they do:

- **Objects, text and pictures.** The published output flattens masters into each slide, splits a
  text animated by paragraph into one object per paragraph, and keeps a shape's text apart from a
  drawing that is rebuilt as an SVG picture. Drawings with gradients or clips become pictures, so
  the published side has more pictures and fewer plain shapes.
- **Question kinds.** Choices are objects on the slide in the published output, so choice
  questions become `freeform`, graded by the objects' `selected` states (by design; see the
  importer contract). Package A's two drag-and-drop questions use groups as drag items, which
  CourseCraft cannot drag, so they become a matching list drawn where the cards were.
- **Triggers.** The rebuild adds the question triggers (submit, radio clear and re-select,
  enabling Submit: 78 radio triggers in A and 1,360 in B) and splits Storyline's action lists into
  one trigger per action.
- **Variables.** Package A's four extra variables are the helper flags the importer makes for
  if/else branches that change their own test.
- **Titles in B.** 51 titles differ because the source is an older version.

What the side-by-side renders showed:

- Layout, positions, colours, pictures, icons, shadows and backgrounds match the `.story` import
  on every compared slide. On one slide the published rebuild draws better than the `.story`
  import (the `.story` side shows a grey box over the content).
- Before the fixes, package B's headings were drawn in a default face without their weight,
  footer texts showed raw variable references, and some bullet lists had stacked bullets and an
  extra empty bullet. All three are fixed (below) and re-rendered.
- Left: letter spacing (tracked capitals) is not applied; some entrance effects differ from the
  `.story` import (a wipe where the source uses a float in); radio markers on one question slide
  are a little smaller and closer to their text.

## Radio re-select check

Task 7 added, for each pick-one choice, a `state_changes → normal` trigger that selects the choice
again when no other choice is selected (so a second click does not clear it). The worry: a reset
that fires `state_changes` would leave a choice selected after the reset.

- The runtime's resets (slide revisit `reset`, layer revisit `reset`, hiding a try-again layer,
  `retry_quiz`) put object states back without firing `state_changes`: only `change_state` and the
  built-in click and drop states do (`coursecraft-logic` `set_state`).
- `simulate` on a rebuilt pick-one slide of package A: a wrong choice, Submit (try-again layer),
  the try-again button (layer hidden: no choice state change), the right choice (the wrong one is
  cleared, no re-select), Submit gives correct. With the slide and its layers set to `revisit:
  reset`: answer, leave, come back (states reset, no event), click a choice twice: it stays
  selected, and nothing else is re-selected.
- No trigger in either package sets a choice to `normal` other than the radio clears, which run
  after the clicked choice is selected.

Verified: no reset leaves a choice re-selected. The limit in the importer contract stays: an author
trigger that sets a choice to `normal` while no other choice is selected re-selects it.

## Fixes made

| Defect | Fix | Test |
|---|---|---|
| A font list whose first entry is an embedded face with a style word and a hex hash but no `Charset` part was taken as the family, so text lost its face and weight (1,225 text objects in B) | Such entries give way to the first plain family; a list of generated entries only gives the first one without its hash, ` Cha…` part and style words | `hashed_face_entries_give_way_to_the_plain_family` |
| `%_player.<name>%` (author variable) and `%_playerVars.<name>%` (player variable) were not mapped; only the second form was read, and as an author variable (548 references in B) | Author references point at the course variable; player variables become their built-in; quiz score and pass properties become the score built-ins | `author_player_and_quiz_references_become_course_references` |
| Each block followed by another ends with a paragraph mark; the importer kept it and also broke between blocks, so every paragraph got an empty one after it (15 texts in A, 164 in B) | The mark is dropped | `a_paragraph_mark_before_the_next_block_is_not_a_second_break` |

## Known limits

- Choice questions are `freeform` when their choices are objects: the editor shows a condition,
  not a choice list; the LMS gets correct or incorrect, not the choice; "answer required" is never
  raised.
- Drag items that are groups fall back to a matching list in their place.
- Review marks stay hidden, and answer review does not restore object states.
- Per-choice feedback on object choices uses the first wrong answer's layers.
- The player's Next, Previous and Submit buttons and their triggers are left out (22 triggers in
  A, 96 in B).
- Motion paths, tables, letter spacing, shuffled choice order and a draw's exit action are left
  out.
- The report keeps 100 notes, so package B's later notes are cut off.

## Open defects

None found that block the rebuild. Smaller differences to look at later:

- Letter spacing (`spans[].style.spacing`): its unit is unknown, so it is not read.
- Entrance effects read as wipe or fly in where the source uses a float in.
- One compared text box has no vertical alignment in the rebuild where the `.story` import has
  middle; the package's own value may differ, so this needs a closer look.
- Not compared here: the published package played in a browser (the design's first comparison).
