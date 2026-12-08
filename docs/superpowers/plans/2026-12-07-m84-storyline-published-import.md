# M84 Storyline published-package rebuild: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rebuild a course's scenes, slides, objects, states, triggers and questions from a SCORM package that Storyline published. This covers the case where the `.story` source is lost.

**Architecture:** A new `published` module in `coursecraft-scorm-import` (layer 3, wasm-safe) does the work:

- it decodes the `globalProvideData` files;
- it builds course JSON values;
- it plugs into `import_scorm` in place of the one notice slide.

A census module and an xtask command produce the format docs.

**Tech Stack:** Rust; `serde_json` and `craft-zip`, both already dependencies.

**Spec:** `docs/superpowers/specs/2026-12-07-m84-storyline-published-import-design.md`

## Global Constraints

- **Clean room:** read only the data files listed in the spec. Never open or describe
  `html5/lib/**`, `lms/**` or the player scripts in `story.html`. Never commit sample files, and
  never put sample names or content in code, tests or docs. Samples live in
  `/home/luca/Scaricati/Story/*.zip`, which is read-only.
- **Golden rules:**
  - no `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` in non-test code;
  - bound every count, size and depth (the spec's Limits table, as constants in
    `published/limits.rs`);
  - `cargo xtask layers` must keep passing;
  - the crate stays wasm-safe, with no filesystem access.
- **Reuse:** the `.story` importer (`crates/story/src/import/*`) already maps the same concepts to
  `course.json`. Follow its output shapes for text runs and paragraphs, states, triggers,
  questions and forms. Do not invent new model fields. If a mapping needs a model change, stop
  and report.
- **Imports:** the import produces a course that passes `coursecraft_course` validation with no
  errors.
- **Report notes** are plain English sentences, with no sample content beyond what the course
  itself carries.
- **Subagents:** run only focused tests (`cargo test -p coursecraft-scorm-import`, plus xtask
  where touched). The controller runs `cargo xtask ci` once at the end. Commit per task, with
  messages starting `M84:`.

## Review Focus

- A package whose `data.js` is missing or garbled: the import falls back to today's single notice
  slide, with a note, and never fails the import.
- Action groups that call each other in a cycle, or nest past 16 levels: they expand once each, and
  the cut is noted.
- Objects referenced by triggers or questions but left out of the import: the trigger is dropped
  and counted, and there are no dangling ids. Validation stays clean.
- Huge or odd numbers (`3.4e38`, negative sizes, NaN given as a string): they are clamped or the
  object is left out, and there is no panic.
- Font-family strings with publish suffixes, quotes and odd commas: they resolve to a clean family
  name, or to the default font.

---

### Task 1: Decoder, package reader, census and xtask command

**Files:**
- Create: `crates/scorm-import/src/published/{mod.rs,decode.rs,limits.rs,census.rs}`,
  `crates/scorm-import/src/published/tests_decode.rs`
- Modify: `crates/scorm-import/src/lib.rs` (`mod published;` and
  `pub use published::census as published_census;`), `xtask/src/main.rs` (the `published-schema`
  command)
- Create: `docs/formats/storyline-published/schema/README.md`

**Interfaces (Produces):**
- `published::decode::provide_data(text: &str) -> Option<(String, serde_json::Value)>`: the kind
  and the parsed JSON.
- `published::decode::provide_svg(text: &str) -> Option<(String, String)>`: the id and the SVG
  text.
- `published::Published { data: Value, slides: BTreeMap<String, Value>, paths: Option<Value>, svg: BTreeMap<String, String> }`
  - `slides` is keyed by slide id, the file stem.
  - `svg` is keyed by the `assetLib` url.
- `published::read(pkg: &Package, notes: &mut Vec<Note>) -> Option<Published>`: `None` unless
  `data.js` decodes to an object with a `scenes` array.
- `published_census::{Census, Census::add_package(&mut self, zip_bytes: &[u8]) -> Result<(), String>, Census::to_markdown(&self, min_files: usize) -> String, Census::to_json(&self, min_files: usize) -> String}`

**Steps:**
- [ ] Tests first:
  - every escape in the spec's Decoding section;
  - the BOM, a missing `;` and trailing whitespace;
  - a non-matching wrapper gives `None`;
  - over-limit sizes give `None`;
  - surrogate pairs;
  - `\x41`.
- [ ] Implement the decoder and `read`, with the limits from the spec.
- [ ] Census:
  - walk every decoded JSON value, keyed by `kind` (`#root.<file kind>` for roots and `#svg` for
    SVG node trees);
  - record field value kinds, ranges, enum values and project/occurrence counts;
  - apply the `.story` census privacy rules (`docs/formats/story/schema/README.md` and
    `crates/story/src/census.rs`; reuse its logic where it is public, otherwise mirror it);
  - list the fields each action and event kind carries.
- [ ] Add `cargo xtask published-schema <folder> [-o <dir>] [--min-files <n>]`. The default
  output is `docs/formats/storyline-published/schema/`. Write `schema/README.md`, which explains
  regenerating and the privacy rules.
- [ ] Run the census on `/home/luca/Scaricati/Story`. Review the generated files for any content
  (titles, text, names, ids). Fix the privacy filter until it holds none. Then commit the
  generated files.
- [ ] `cargo test -p coursecraft-scorm-import`, then commit.

### Task 2: Format notes

**Files:**
- Create: `docs/formats/storyline-published/{README.md,files.md,fields.md}`
- Modify: `AGENTS.md` (an orientation row), `docs/formats/scorm/importer.md` (a link)

**Steps:**
- [ ] Write the docs as the spec's "Format docs" section describes:
  - use the census and look at the samples' data files (the scratch tools may help: decode with
    Task 1's decoder via a small test or the xtask);
  - give every field a ✅/🟡/❓ mark;
  - add an "Import" column that names the CourseCraft field, or "left out";
  - write in our own words, with no sample content and no player code.
- [ ] Commit.

### Task 3: Course skeleton, detection and fallback

**Files:**
- Create: `crates/scorm-import/src/published/{course.rs,slides.rs}`
- Modify: `crates/scorm-import/src/build.rs` and `lib.rs` (route Storyline output with data to the
  rebuild; keep the M75 notice slide as the fallback), `crates/scorm-import/src/tests.rs`, or a
  new `published/tests_course.rs`

**Interfaces (Produces):** this task fixes the internal builder API that Tasks 4–7 extend:
- a `published::Build` context holding `Published`, `Ctx` access for media, notes, the id map
  (published id → course id), and per-slide counters of left-out items;
- `fn slide(&mut self, scene: &Value, rec: &Value) -> Option<Value>`;
- object, trigger and question hooks that later tasks fill in.

Record the final names in the report.

**Steps:**
- [ ] Tests on built fixtures:
  - scenes and their order, with message scenes skipped;
  - slide titles from HTML;
  - the slide size and the note on a mismatch;
  - layers ("Layer n", modal, pause);
  - backgrounds: solid, linear gradient and picture;
  - variables: types, with `_`/`#` and built-in names skipped;
  - the pass percent;
  - transitions;
  - the first report note;
  - fallback when `data.js` is missing or garbled.
- [ ] Implement; the course validates.
- [ ] Commit.

### Task 4: Objects and media

**Files:**
- Create: `crates/scorm-import/src/published/{objects.rs,text.rs,shapes.rs,media.rs}` and tests

**Steps:**
- [ ] Tests:
  - text: runs, paragraphs, alignment, spacing, lists, valign, insets, font-suffix cleanup (spec
    examples), HTML `vartext`, `vectortext`-only text, `hiddentext`;
  - images through `assetLib`;
  - a plain shape becomes a `path` object: M/L/H/V/C/S/Q/T/Z with absolute and relative commands,
    arcs flattened or the shape falling back to SVG, holes as `subpaths`, fill and stroke;
  - a complex shape becomes an `.svg` image, with its text as a separate object;
  - groups;
  - scroll areas become panels;
  - video;
  - audio with its start tick;
  - captions converted to WebVTT;
  - the object limit;
  - unknown kinds noted.
- [ ] Implement.
- [ ] Commit.

### Task 5: Timeline, states, animations

**Files:**
- Create: `crates/scorm-import/src/published/{timeline.rs,states.rs}` and tests

**Steps:**
- [ ] Tests:
  - show and hide ticks give start and end times;
  - objects never shown start hidden;
  - the state-name map, including custom names;
  - per-state text, picture and fill;
  - entrance and exit animations map to ours or to a fade with a note;
  - motion paths are noted.
- [ ] Implement.
- [ ] Commit.

### Task 6: Triggers

**Files:**
- Create: `crates/scorm-import/src/published/{triggers.rs,conditions.rs}` and tests

**Steps:**
- [ ] Tests:
  - every event and action row of the spec;
  - `exe_actiongroup` inlining, with its depth and cycle limits;
  - `if_action` then/else turned into conditions;
  - object-state and `#_checked` conditions;
  - generated machinery left out with one count note;
  - triggers that name left-out objects are dropped;
  - the triggers-per-slide limit.
- [ ] Implement.
- [ ] Commit.

### Task 7: Questions

**Files:**
- Create: `crates/scorm-import/src/published/questions.rs` and tests

**Steps:**
- [ ] Tests for each type row in the spec:
  - choices with text and correctness;
  - matching pairs;
  - drag-drop to objects;
  - freeform `correct_when`;
  - points and partial scoring;
  - feedback layers;
  - attempts;
  - surveys;
  - the quiz membership from `quizzes[].sliderefs`;
  - the pass mark only when questions exist.
- [ ] Implement, following the `.story` importer's question and form output.
- [ ] Commit.

### Task 8: Corpus test, docs, owner check

**Files:**
- Create: `crates/scorm-import/tests/published_corpus.rs` (`#[ignore]`, env
  `COURSECRAFT_PUBLISHED_SAMPLES`), `docs/testing/m84-pr31-report.md`
- Modify:
  - `docs/formats/scorm/importer.md` (a new section, and the Storyline row);
  - `docs/roadmap.md` (an `## M84 Rebuild slides from published Storyline packages ✅ built`
    section after M77);
  - `CHANGELOG.md`;
  - `docs/ui/feature-parity.md`, only if a row covers SCORM import (update its text, keeping the
    counts consistent).

**Steps:**
- [ ] Write the corpus test, then run it on `/home/luca/Scaricati/Story`.
- [ ] Rebuild both owner packages with
  `cargo run -p coursecraft-cli -- import-scorm <zip> -o <scratch>/x.ccraft`.
- [ ] Render previews with the CLI or MCP `render_preview`, and compare them with the `.story`
  import of the matching source where one exists: slide count, titles, text count, question
  count.
- [ ] Fix real defects found, or list them in the report as open.
- [ ] Write the report (counts and findings, no names or content).
- [ ] Commit.
