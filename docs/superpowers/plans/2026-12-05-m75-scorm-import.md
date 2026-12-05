# M75 Import SCORM Packages Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Open a SCORM 1.2 or 2004 package (`.zip`) as a new, unsaved CourseCraft course with an import report.

**Architecture:** A new L3 crate `coursecraft-scorm-import` turns zip bytes into `Course` + media + report, with no filesystem access. Our own published packages are restored from their `course.json`; other packages are converted per resource (static HTML → native objects, interactive HTML → `web` folder object with a local SCORM API, QTI → question slides, media → media slides). The CLI and the desktop app call it the way they call `coursecraft-story`.

**Tech Stack:** Rust 2024, `coursecraft-course`, craft-libs at rev `a83c3b4e3487186b359dec7dbee16c4e7f9d4b42` (`craft-zip`, `craft-xml`, `craft-html`, `craft-sniff`), `serde_json`, `thiserror`.

**Spec:** `docs/superpowers/specs/2026-12-05-m75-scorm-import-design.md` (every value below comes from it; read it first).

## Global Constraints

- Golden rules in `AGENTS.md`: no `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` outside tests; the `#![deny(clippy::unwrap_used, …)]` block at the crate root; `[lints] workspace = true`.
- The crate builds for `wasm32-unknown-unknown` (L3): no `std::fs`, no threads, no new native dependency.
- `cargo xtask layers` passes: the crate is L3 and depends on nothing at L3 or above (not `coursecraft-format`, `coursecraft-story`, `coursecraft-pptx`).
- Report notes are plain English sentences (as `coursecraft-story`'s are); every new editor string goes through `tl!`.
- Clean-room: SCORMCraft (MIT) is the capability reference. Its code is not copied; if any piece is ported, add its notice to `NOTICE` in that commit.
- Every commit passes `cargo xtask ci` (the controller runs it at the end of each task; subagents run focused tests only).
- Commit messages: `M75: <what>`, ending with the attribution line from the session.

## Review Focus

1. A launch `href` with a query (`index.html?lesson=2`): the SCO must still get its parameters. Test in Task 7.
2. Hrefs whose case differs from the zip entry (`Index.HTML` vs `index.html`). Test in Task 2.
3. A page in Windows-1252 with no charset (accented Italian text): text must read right, not as `�`. Test in Task 6.
4. A SCO that loads `../shared/api.js` from outside its own folder: the web folder must include it. Test in Task 7.
5. A package we published ourselves after media were renamed by transcoding: lossless restore must use the renamed files the package's `course.json` names. Test in Task 3.

---

### Task 1: Question-slide builder moves to `coursecraft-course`

**Files:**
- Create: `crates/course/src/scaffold.rs` (pub mod in `crates/course/src/lib.rs`)
- Modify: `crates/engine/src/commands/question.rs` (`default_multiple_choice_question`, `ensure_question_support`, `add_submit_button`, `add_feedback_layers`, `apply_question_kind` become calls into `coursecraft_course::scaffold`), `crates/engine/src/commands/slide.rs:806` (`new_bank_slide_with_id` calls the builder)
- Test: `crates/course/src/scaffold.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Produces: `pub fn question_slide(theme: &Theme, slide_size: Size, id: String, kind: QuestionKind, title: String, customise: &dyn Fn(&mut Question)) -> Result<Slide, String>` returning a slide with the question, its choice objects, Correct and Incorrect feedback layers and a Submit button, exactly what `new_bank_slide_with_id` builds today.

- [ ] **Step 1: Write the failing test** `question_slide_matches_the_editor_scaffold`: for each `QuestionKind` except `Hotspot` and `DragDrop`, `question_slide(&Theme::default(), Size { w: 1280, h: 720 }, "s1".into(), kind, "Q".into(), &|_| {})` is `Ok`, the slide has `question.kind == kind`, two layers, and `Course` holding only that slide has no validation issues.
- [ ] **Step 2: Run** `cargo test -p coursecraft-course question_slide_matches_the_editor_scaffold`. Expected: FAIL, `scaffold` not found.
- [ ] **Step 3: Move the helpers** into `scaffold.rs` unchanged in behaviour; engine-only errors become `String` and the engine maps them to `EngineError` at the call site. A helper that needs `Session` stays in the engine as a thin wrapper.
- [ ] **Step 4: Run** `cargo test -p coursecraft-course question_slide` and `cargo test -p coursecraft-engine`. Expected: PASS, engine tests unchanged.
- [ ] **Step 5: Commit** `M75: question-slide builder in coursecraft-course`.

### Task 2: Crate, package reading and the public API

**Files:**
- Create: `crates/scorm-import/Cargo.toml`, `src/lib.rs`, `src/package.rs`, `src/report.rs`, `src/tests.rs`
- Modify: `Cargo.toml` (workspace member and `coursecraft-scorm-import` path dep; `craft-zip`, `craft-html`, `craft-sniff` at rev `a83c3b4…` next to `craft-xml`), `xtask/src/main.rs` (register at L3 in the layer list near line 152), `docs/architecture.md` (L3 row)

**Interfaces:**
- Produces (in `lib.rs`): `import_scorm`, `import_scorm_with_limits`, `looks_like_scorm`, `Imported`, as in the spec; `pub struct Limits { max_entries: usize, max_part_bytes: u64, max_total_bytes: u64, max_items: usize, max_item_depth: usize, max_slides: usize, max_scenes: usize, max_html_bytes: u64 }` with `Default` = 20 000, 512 MiB, 2 GiB, 5 000, 32, 1 000, 100, 64 MiB; `pub enum ScormImportError { NotAZip, NoManifest, BadManifest(String), Limit(&'static str), Empty, Invalid(Vec<String>) }` (thiserror, user-readable messages).
- Produces (in `report.rs`): `pub struct ImportReport { pub kind: ImportKind, pub scorm_version: Option<ScormVersion>, pub slides: usize, pub scenes: usize, pub media: usize, pub notes: Vec<Note> }`, `pub enum ImportKind { Restored, Converted }`, `pub enum ScormVersion { V12, V2004 }`, `pub struct Note { pub slide: Option<usize>, pub detail: String }` with `Display` (`Slide N: detail`), `ImportReport::summary_text(&self) -> String`.
- Produces (in `package.rs`, crate-private): `struct Package` over `craft_zip::Archive` with `fn open(bytes: &[u8], limits: &Limits) -> Result<Package, ScormImportError>`, `fn get(&self, path: &str) -> Option<&[u8]>`, `fn find(&self, path: &str) -> Option<&str>` (exact name, else case-insensitive; query and fragment stripped), `fn resolve(base_file: &str, reference: &str) -> Option<String>` (relative to the file's folder; `None` for absolute, `..` above root, `\`, `:`, control characters, or a scheme), `fn paths(&self) -> impl Iterator<Item = &str>`.

- [ ] **Step 1: Write the failing tests** in `src/tests.rs`: `not_a_zip_is_refused` (`b"hello"` → `NotAZip`); `zip_without_manifest_is_refused` (`NoManifest`); `looks_like_scorm_needs_a_root_manifest` (`sub/imsmanifest.xml` only → false); `highly_compressible_package_is_refused` (40 MiB of zeros, zip under 1 MB → `Limit("expansion ratio")`); `resolve_stays_inside_the_package` (`resolve("a/b.html", "../c.png") == Some("c.png")`, `resolve("a/b.html", "../../c.png") == None`, `"https://x/y.png"` → `None`, `"C:/x"` → `None`); `find_falls_back_to_case_insensitive` (entry `Index.HTML`, `find("index.html?x=1") == Some("Index.HTML")`). Build zips in tests with `craft_zip::Writer`.
- [ ] **Step 2: Run** `cargo test -p coursecraft-scorm-import`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `Package` (inflated-total cap = max(64 MiB, 200 × `bytes.len()`) and `max_total_bytes`, whichever is lower; entries read through a `craft_zip::Budget`), the errors, `Limits`, `report.rs`, and `import_scorm*` returning `NoManifest`/`Empty` until later tasks fill them in.
- [ ] **Step 4: Run** `cargo test -p coursecraft-scorm-import`, `cargo build -p coursecraft-scorm-import --target wasm32-unknown-unknown`, `cargo xtask layers`. Expected: PASS.
- [ ] **Step 5: Commit** `M75: coursecraft-scorm-import crate and bounded package reading`.

### Task 3: Our own packages come back exactly

**Files:**
- Create: `crates/scorm-import/src/restore.rs`
- Test: `crates/scorm-import/src/tests.rs`

**Interfaces:**
- Produces: `fn restore(pkg: &Package) -> Restore` where `enum Restore { Absent, Course(Imported), Unusable(String) }`. `Absent` when there is no root `course.json`; `Unusable` (a note, then conversion) when it doesn't parse with `Course::from_json` or has validation issues.
- Media: each `coursecraft_course::media_references(&course)` source found under `media/<src>` is returned as `(src, bytes)`; a web-folder reference (`web/<name>/`) takes every file under `media/web/<name>/`; a missing file is a note, the reference is kept.

- [ ] **Step 1: Write the failing tests**: `published_package_is_restored_exactly`: publish `examples/hello-course/course.json` with `coursecraft_publish` in a dev-dependency (or a hand-built zip with `imsmanifest.xml`, `course.json`, `media/logo.png`), import, assert `report.kind == ImportKind::Restored`, `serde_json::to_value(course)` equals the source's, media paths equal the referenced ones. `restore_uses_the_names_the_package_course_names`: the package's `course.json` names `media/clip-720.mp4` (renamed at publish) and only that file exists → restored with that name, no note. `broken_course_json_falls_back_to_conversion`: `course.json` = `{}` plus one HTML SCO → `ImportKind::Converted`, a note naming `course.json`.
- [ ] **Step 2: Run** `cargo test -p coursecraft-scorm-import restore`. Expected: FAIL.
- [ ] **Step 3: Implement** `restore` and call it first in `import_scorm_with_limits`.
- [ ] **Step 4: Run** the same tests. Expected: PASS.
- [ ] **Step 5: Commit** `M75: restore packages CourseCraft published`.

### Task 4: Manifest

**Files:**
- Create: `crates/scorm-import/src/manifest.rs`
- Test: same file, `#[cfg(test)] mod tests`

**Interfaces:**
- Produces: `struct Manifest { version: Option<ScormVersion>, title: Option<String>, language: Option<String>, mastery_percent: Option<f64>, items: Vec<Item>, resources: Vec<Resource>, notes: Vec<String> }`, `struct Item { title: String, resource: Option<String>, mastery_percent: Option<f64>, children: Vec<Item> }`, `struct Resource { id: String, kind: String, href: Option<String>, files: Vec<String>, dependencies: Vec<String> }` (`href` and `files` already joined with `xml:base` of manifest, resources and resource, and resolved through `Package::resolve`), `fn read(pkg: &Package, limits: &Limits) -> Result<Manifest, ScormImportError>`, `Manifest::resource(&self, id: &str) -> Option<&Resource>`.
- Version: `schemaversion` `1.2` → `V12`; `2004 …` or `CAM 1.3` → `V2004`; else the `adlcp` namespace URI decides; else `None`.
- Mastery: 1.2 `adlcp:masteryscore` as is (0–100); 2004 `imsss:minNormalizedMeasure` × 100 on a `primaryObjective` with `satisfiedByMeasure="true"`; out-of-range values ignored with a note.

- [ ] **Step 1: Write the failing tests**: `reads_scorm12_organization_and_mastery` (two top-level items, one with two children, `masteryscore` 80 → items tree, version `V12`, `mastery_percent == Some(80.0)` on the item); `reads_scorm2004_minimum_measure` (`0.75` → `75.0`, `V2004`); `default_organization_wins` (two organizations, `default` names the second); `xml_base_is_applied` (`xml:base="content/"` on resources, `href="a.html"` → `content/a.html`); `deep_nesting_is_refused_without_recursion` (40 000 nested items on a 2 MB thread stack → `Limit("item nesting depth")`); `items_at_the_depth_limit_read` (32 levels ok, 33 refused); `too_many_items_are_refused` (5 001 → `Limit("manifest item count")`).
- [ ] **Step 2: Run** `cargo test -p coursecraft-scorm-import manifest`. Expected: FAIL.
- [ ] **Step 3: Implement** with `craft-xml` (local names, its depth/node limits) and an explicit stack for the item tree.
- [ ] **Step 4: Run** the same tests. Expected: PASS.
- [ ] **Step 5: Commit** `M75: read SCORM 1.2 and 2004 manifests`.

### Task 5: Scenes, slides, media and the fallbacks

**Files:**
- Create: `crates/scorm-import/src/build.rs` (orchestration and `Ctx`), `src/slides.rs` (JSON builders for title, text, picture, audio, video and web objects on the course's slide size)
- Test: `crates/scorm-import/src/tests.rs`

**Interfaces:**
- Consumes: `Manifest`, `Package`, `scaffold::question_slide` (Task 1).
- Produces: `struct Ctx<'a> { pkg: &'a Package, manifest: &'a Manifest, limits: &'a Limits, media: MediaSink, notes: Vec<Note>, html_work: u64, slides_made: usize, has_questions: bool }`; `struct MediaSink` with `fn add(&mut self, package_path: &str, bytes: &[u8]) -> String` (returns the course `src`, unique, kept under the package path) and `fn add_web_file(&mut self, folder: &str, path: &str, bytes: Vec<u8>)`; `enum Launch { Html, Qti, Picture, Audio, Video, Other }` from the resource type (contains `qti`) and the launch file's bytes (`craft_sniff::identify`), extension only for HTML/XML; `fn resource_slides(&mut self, title: &str, res: &Resource) -> Vec<Value>` with the HTML, QTI and Storyline arms stubbed to a title slide until Tasks 6–9.
- Scene and slide rules, caps and notes exactly as the spec's table; mastery → `quiz.passing_percent` only when `has_questions`.

- [ ] **Step 1: Write the failing tests**: `items_become_scenes_and_slides` (spec's 1.2 sample: scene "Safety 101" with 1 slide, scene "Module A" with 2); `missing_resource_gives_a_title_slide`; `picture_launch_becomes_a_picture_slide` (a PNG named `.html` is still a picture: bytes win); `unknown_file_is_kept_with_a_slide_that_says_so` (`b.swf` in `media`, one note); `slide_cap_stops_at_the_limit` (5 000 items → at most 1 000 slides, one "Only the first 1000 slides" note, under 30 s); `mastery_without_questions_is_noted`; `converted_course_has_no_validation_issues` (every test above also asserts `course.validate().is_empty()`).
- [ ] **Step 2: Run** `cargo test -p coursecraft-scorm-import`. Expected: new tests FAIL.
- [ ] **Step 3: Implement** `build.rs`, `slides.rs`; the final course goes through `Course::from_json` and `validate`, issues → `ScormImportError::Invalid`.
- [ ] **Step 4: Run** the crate tests. Expected: PASS.
- [ ] **Step 5: Commit** `M75: scenes, slides and media from the manifest`.

### Task 6: Static HTML pages become native slides

**Files:**
- Create: `crates/scorm-import/src/html.rs`
- Test: same file

**Interfaces:**
- Produces: `enum Page { Static(Vec<Piece>), Interactive(String) }` (`String` = the reason, for the note), `enum Piece { Heading { level: u8, runs: Vec<Run> }, Paragraph { runs: Vec<Run>, list: Option<ListKind> }, Picture { src: String, alt: String }, Media { kind: MediaKind, src: String } }`, `struct Run { text: String, bold: bool, italic: bool, underline: bool, link: Option<String> }`, `fn read_page(bytes: &[u8]) -> Page`, `fn layout(pieces: &[Piece], title: &str, size: Size) -> Vec<SlidePlan>` (pagination values from the spec), `fn decode(bytes: &[u8]) -> String` (UTF-8 → declared charset → Windows-1252).
- Pages are parsed once per path (cache of 4, `Rc`), counted once against `max_html_bytes`; past it, title-only slides and one note.

- [ ] **Step 1: Write the failing tests**: `headings_paragraphs_and_lists_are_kept` (`<h1>Hi</h1><p>A <b>b</b></p><ul><li>x</li></ul>` → title "Hi", runs with bold, one bulleted paragraph); `scorm_plumbing_scripts_keep_a_page_static` (`<script src="APIWrapper.js">` → `Static`); `own_script_makes_a_page_interactive` (`<script>run()</script>` → `Interactive`); `event_attribute_makes_a_page_interactive` (`<div onclick="x()">`); `long_page_splits_with_numbered_titles` (8 000 paragraphs → titles "T", "T (2)", …, each text object ≤ 440 px estimated at 960 × 540); `windows_1252_page_reads_right` (bytes `0xE8` in "perch\xE8" → "perché"); `pictures_resolve_inside_the_package` (`<img src="../img/a.png">` from `sco/p.html` → media `img/a.png`; `<img src="https://x/y.png">` dropped with a note); `deep_tags_stay_linear` (50 000 nested `div`s parse in under 5 s).
- [ ] **Step 2: Run** `cargo test -p coursecraft-scorm-import html`. Expected: FAIL.
- [ ] **Step 3: Implement** on `craft_html::Lexer` (drop `script`, `style`, `noscript`, `template`; tags past depth 256 give text only).
- [ ] **Step 4: Run** the same tests. Expected: PASS.
- [ ] **Step 5: Commit** `M75: static SCO pages become text, picture and media slides`.

### Task 7: Interactive pages play in a web object with a local SCORM API

**Files:**
- Create: `crates/scorm-import/src/web.rs`, `crates/scorm-import/src/api_stub.js` (included with `include_str!`; the only JavaScript, shipped as data inside imported courses)
- Test: same file

**Interfaces:**
- Produces: `fn web_slide(cx: &mut Ctx, title: &str, res: &Resource) -> Option<Value>` (`None` over the web caps, with a note); `fn folder_name(resource_id: &str, taken: &mut BTreeSet<String>) -> String` (`sco-` + id with `[^A-Za-z0-9_-]` → `-`, `-2`, `-3` on clashes); `fn inject_api(html: &str) -> String` (after the first `<head …>`, else at the start).
- File set, entry, `coursecraft-launch.html` redirect and the not-`trusted` object as in the spec. One folder per resource id; later items reuse it.
- `api_stub.js` defines `window.API` (`LMSInitialize`, `LMSFinish`, `LMSGetValue`, `LMSSetValue`, `LMSCommit`, `LMSGetLastError` → `"0"`, `LMSGetErrorString`, `LMSGetDiagnostic`) and `window.API_1484_11` (`Initialize`, `Terminate`, `GetValue`, `SetValue`, `Commit`, `GetLastError`, `GetErrorString`, `GetDiagnostic`) over one in-memory object; every call returns `"true"` or the stored value (`""` when unset).

- [ ] **Step 1: Write the failing tests**: `interactive_sco_becomes_a_web_folder_object` (object kind `web`, source `{type: folder, path: "web/sco-r1", entry: "sco1/index.html"}`, `trusted` absent, every copied `.html` contains `API_1484_11`); `files_outside_the_sco_folder_are_copied` (`sco1/index.html` loads `../shared/api.js` → media has `web/sco-r1/shared/api.js`); `launch_query_goes_through_a_redirect_page` (`href="index.html?lesson=2"` → entry `coursecraft-launch.html`, whose text contains `url=index.html?lesson=2`); `two_items_share_one_folder` (two items → two slides, one folder); `folder_over_the_caps_is_a_title_slide` (501 files → title slide, one note); `desktop_placeholder_is_noted_once`.
- [ ] **Step 2: Run** `cargo test -p coursecraft-scorm-import web`. Expected: FAIL.
- [ ] **Step 3: Implement** `web.rs` and wire the `Interactive` arm of Task 5.
- [ ] **Step 4: Run** the same tests and `cargo xtask ci`'s wasm build. Expected: PASS.
- [ ] **Step 5: Commit** `M75: interactive SCOs play in a web object with a local SCORM API`.

### Task 8: QTI items become question slides

**Files:**
- Create: `crates/scorm-import/src/qti.rs`
- Test: same file

**Interfaces:**
- Consumes: `scaffold::question_slide` (Task 1).
- Produces: `struct QtiItem { title: String, kind: QuestionKind, prompt: String, choices: Vec<(String, bool)>, accepted: Vec<String>, pairs: Vec<(String, String)> }`, `fn read(pkg: &Package, href: &str) -> (Vec<QtiItem>, Vec<String>)` (items, notes); mapping table, 500-item cap and "no correct answer → left out" exactly as in the spec; points 10. A QTI resource that yields no item falls back to the "unknown file" slide.

- [ ] **Step 1: Write the failing tests**: `qti2_single_choice` (correct `A` of `A`/`B` → `MultipleChoice`, choice A correct); `qti2_true_false_by_labels` (choices "True"/"False" → `TrueFalse`); `qti2_multiple_response` (`maxChoices="0"`); `qti2_text_entry_takes_mapped_answers` (`correctResponse` "Rome" plus `mapEntry` "roma" → `accepted == ["Rome", "roma"]`); `qti2_match` (two pairs → `Matching`); `qti12_single_choice` (`response_lid rcardinality="Single"`, `respcondition` with `varequal` → correct choice); `item_without_answer_is_left_out`; `ordering_is_left_out_with_a_note`; `assessment_test_reads_its_items_once` (`assessmentItemRef` → two slides; a test referring to a test is not followed); `quiz_mastery_applies` (QTI resource + `masteryscore` 70 → `quiz.passing_percent == 70`).
- [ ] **Step 2: Run** `cargo test -p coursecraft-scorm-import qti`. Expected: FAIL.
- [ ] **Step 3: Implement** with `craft-xml`; fill `Question` through the `customise` closure.
- [ ] **Step 4: Run** the same tests. Expected: PASS.
- [ ] **Step 5: Commit** `M75: QTI 1.2 and 2.x items become question slides`.

### Task 9: Packages published from Storyline

**Files:**
- Create: `crates/scorm-import/src/storyline.rs`
- Test: same file

**Interfaces:**
- Produces: `fn is_storyline_output(pkg: &Package) -> bool` (an entry under `story_content/` and one of `html5/lib/scripts/` or a root `story.html`); `fn storyline_slides(cx: &mut Ctx, title: &str) -> Vec<Value>`: one slide whose text says to import the original `.story` project; pictures, audio and video under `story_content/` (by bytes, at most 300) added to `media`; no script, stylesheet or HTML kept; one note with the count kept.
- Checked before any HTML arm in Task 5, once per import (later items add nothing).

- [ ] **Step 1: Write the failing test** `storyline_package_keeps_media_and_says_to_import_the_story_file` (files `html5/lib/scripts/bootstrapper.min.js`, `story_content/intro.mp4` with MP4 bytes, `story_content/logo.png` with PNG bytes, `story_content/user.js`, `lms/scormdriver.js` → media exactly the MP4 and PNG, one slide, one note containing ".story", no `web` object).
- [ ] **Step 2: Run** `cargo test -p coursecraft-scorm-import storyline`. Expected: FAIL.
- [ ] **Step 3: Implement** `storyline.rs` and wire it.
- [ ] **Step 4: Run** the crate tests. Expected: PASS.
- [ ] **Step 5: Commit** `M75: Storyline-published packages keep their media`.

### Task 10: CLI, editor and docs

**Files:**
- Modify: `apps/coursecraft-cli/src/lib.rs` (`Cmd::ImportScorm { package: PathBuf, #[arg(short, long)] out: PathBuf }` named `import-scorm`, `run_import_scorm` modelled on `run_import_story` at line 2193, through `write_imported`), `apps/coursecraft-cli/src/tests.rs`
- Modify: `crates/ui-egui/src/ribbon/spec.rs` (`UiAction::ImportScorm`), `crates/ui-egui/src/ribbon/mod.rs` (File › Import list and `EditorRequest::PickScorm`, next to `ImportPptx` at lines 456 and 691), `apps/coursecraft/src/desktop_app.rs` (`PendingAction::ImportScorm`, `import_scorm_file`; `initiate_open` at line 811 routes a `.zip` for which `looks_like_scorm` is true), `apps/coursecraft/src/main.rs` (`finish_import_scorm` modelled on `finish_import_story` at line 602: new unsaved course, report window), `apps/coursecraft/src/files.rs` (picker filter "SCORM package (*.zip)")
- Modify docs: `docs/cli.md` (command table), `docs/ui/ribbon.md` (File › Import rows at lines 62, 77, 138, 233), `docs/ui/feature-parity.md` (new row "Import a SCORM package" ✅ and the summary counts), create `docs/formats/scorm/importer.md` (the spec's mapping and limits, written as the user-facing contract, like `docs/formats/story/importer.md`), `docs/roadmap.md` (M75 ✅ with what was built and what is left), `AGENTS.md` orientation table (one row for the new importer doc)

**Interfaces:**
- Consumes: `coursecraft_scorm_import::{import_scorm, looks_like_scorm, Imported}`.

- [ ] **Step 1: Write the failing tests**: CLI `import_scorm_writes_a_project_and_lists_notes` (a fixture zip from Task 5's test helper written to a scratch dir → exit 0, `out.ccraft` opens with `coursecraft_format::open_project`, stdout has the summary line); CLI `import_scorm_of_a_non_package_fails_cleanly` (a `.zip` without manifest → non-zero exit, message names the file and "imsmanifest.xml"); editor `file_import_lists_scorm_package` (ribbon spec has the action, enabled).
- [ ] **Step 2: Run** `cargo test -p coursecraft-cli import_scorm` and `cargo test -p coursecraft-ui-egui file_import_lists_scorm_package`. Expected: FAIL.
- [ ] **Step 3: Implement** the CLI command, the UI action (label through `tl!`), the app wiring and the docs.
- [ ] **Step 4: Run** `cargo xtask ci`. Expected: PASS.
- [ ] **Step 5: Check by hand**: `cargo run -p coursecraft-cli -- publish examples/hello-course/course.json -o target/m75/hello.zip --standard scorm2004`, then `cargo run -p coursecraft-cli -- import-scorm target/m75/hello.zip -o target/m75/hello.ccraft` reports "restored"; open a third-party sample package in the desktop app through File › Import › SCORM Package… and preview it in the browser build. Record what was checked in the M75 roadmap entry.
- [ ] **Step 6: Commit** `M75: import SCORM packages from the CLI and File › Import`.
