# M76 plan (Neon part): web objects, embeds, video play/pause, Preview full screen

Source: Discord feedback on 0.8.8 from AAPhysics and yudark (2026-12-06), and the owner's request to
embed YouTube videos and PDFs. Full notes: `ScormCraft-feedback/aaphysics-discord-2026-12-06.md`
(copied below in short). Base: `main` at v0.8.8 (`b7a5a934`).

**Split:** another system is building the drag-and-drop half of M76 at the same time, on branch
`m76b`. **Do not touch** `crates/ui-egui/src/question.rs`, `crates/engine/src/commands/question.rs`,
`crates/course/src/validate/questions.rs`, `crates/logic/src/run/intersections_drag.rs`,
`crates/render/src/focus.rs`, or the drag-item code in `crates/render/src/compose.rs`.

> **Reviewer notes (override the plan):**
> - **Confirm every item in the current code first.** File references were checked on 2026-12-07.
> - Keep every CourseCraft rule: never crash (no unwrap/expect/panic in non-test code; file names,
>   pasted text and URLs are hostile input), everything is a command (editing lives in
>   `coursecraft-engine`), one runtime (play-time behaviour only in `coursecraft-logic`), layering
>   (`cargo xtask layers`), wasm stays working (build the web player at the end), every user-facing
>   string through `tl!`.
> - A runtime behaviour change updates `docs/spec/triggers.md` in the same step. Model changes update
>   `docs/spec/course-model.md`. UI changes update `docs/ui/` tables and `docs/ui/feature-parity.md`
>   (including its summary counts).
> - Add a `CHANGELOG.md` line under "Unreleased" for each user-visible change, in plain words, and
>   credit testers by name only: "Thanks to AAPhysics", "Thanks to yudark".
> - Every step adds tests that fail without the change. Dependencies: only what is already in
>   `Cargo.lock`. No network in tests.
> - Clean-room: match capabilities only; never copy another tool's code, assets, wording or look.

## S1. Insert a single HTML file as a web object (AAPhysics)

Today Insert › Web Object takes an `https://` address or a folder, and the folder must hold
`index.html` at its top level (`apps/coursecraft/src/files.rs` `import_web_folder` ~635,
`pick_web_folder` ~793; dialog `crates/ui-egui/src/web_insert.rs`, request
`EditorRequest::PickWebFolder` in `crates/ui-egui/src/requests.rs`).

- Add **"Choose HTML file…"** to the dialog (new request, e.g. `PickWebFile`). It copies the file's
  folder the same way a folder import does (same 500-file / 100 MB caps, same safety checks) and sets
  `entry` to the chosen file name. If the folder is over the caps, copy just the file and the local
  files it references by relative `src`/`href` (only paths inside that folder; ignore `http(s):`,
  `data:`, `//`, `..`).
- The folder picker accepts a folder with no `index.html` when it has exactly one `.html`/`.htm`
  file at the top level (use it as `entry`). With several, the dialog lists them and asks which one.
  With none, keep today's error but name the problem plainly.
- The dialog and the editor/Preview placeholder card (`crates/render/src/paint/charts_tables.rs`)
  say the page plays only in the published course.
- Tests: file pick with any name, folder with one non-index HTML file, folder with several, hostile
  names, caps.

## S2. Embed by pasting embed code or a normal link (yudark, owner)

- The address field accepts pasted `<iframe … src="…">` embed code and takes out the `src`
  (decode `&amp;`). Work in a pure function in `coursecraft-engine` or `coursecraft-course` so the
  CLI/MCP `object.set_web_source` and the dialog share it; the command stores the clean address.
- Turn common links into their embed address:
  - YouTube `youtube.com/watch?v=ID`, `youtu.be/ID`, `youtube.com/shorts/ID` →
    `https://www.youtube-nocookie.com/embed/ID` (keep a `t=`/`start=` time as `?start=`).
  - Vimeo `vimeo.com/ID` → `https://player.vimeo.com/video/ID`.
  - Google Drive `drive.google.com/file/d/ID/view` (or `/edit`) → `…/preview`; Google Docs, Sheets
    and Slides `/edit` → `/preview`.
  - Anything else is kept as typed (still `https://` only).
- The published web player gives address frames an `allow` attribute
  (`fullscreen; autoplay; encrypted-media; picture-in-picture`) and `allowfullscreen`, so YouTube's
  own full-screen button works (`apps/coursecraft-player/src/web_object.rs` `create_frame` ~150).
- The placeholder card shows the site name (or file name) so the author can tell objects apart.
- Tests: each link form, embed code with extra attributes and quotes, junk input, non-https refused.

## S3. Embed a local PDF file (owner)

- Add **"Choose PDF file…"** to the dialog. Copy the PDF into the course as a web folder whose
  `entry` is the PDF, so the browser's own PDF viewer shows it.
- Check first: Chrome and Edge refuse to show a PDF inside a sandboxed frame without
  `allow-same-origin`/plugins. Make a PDF entry get frame settings that let it show (see
  `web_object_sandbox` in `apps/coursecraft-player/src/main.rs` ~34). Write down in
  `course-model.md` exactly which frame settings a PDF entry gets and why.
- Mobile Safari shows only the first page of an embedded PDF; say so in the docs and add a small
  "Open PDF" link under the frame in the published player (opens the PDF in a new tab).
- Tests: the source and sandbox chosen for a PDF entry; publish includes the file.

## S4. Video play/pause trigger action (AAPhysics)

An author click trigger on a video replaces its built-in click-to-toggle (triggers.md "Clicking a
video"), so a "Pause media on click" trigger pauses forever.

- New trigger action **`toggle_media`** ("Play/pause media") in the course model (next to
  `PauseMedia`, `crates/course/src/model/triggers.rs` ~145) and in `coursecraft-logic`: a playing
  object pauses; a paused or stopped one plays (same rules as `play_media` / `pause_media`,
  including trim and held cues). Spec in `docs/spec/triggers.md`, validation, CLI listing, trigger
  editor action list and wording.
- The trigger editor shows a note when a click trigger targets a video: "A click trigger on a video
  turns off its built-in click-to-pause. Use Play/pause media to keep it."
- Do **not** change the default of new cue points (the owner has not decided).
- Tests: logic toggle from playing/paused/stopped/held-at-cue, validation, editor note.

## S5. Preview full screen fills the screen, and the spec line

- Preview's full-screen toggle (`crates/ui-egui/src/preview.rs`) also sends
  `ViewportCommand::Fullscreen(true)` (and `false` when leaving) so the window fills the screen; the
  web editor keeps today's behaviour. Restore the window state when Preview closes.
- Fix `docs/spec/triggers.md` "Full screen" (~line 740): it says the editor preview never offers it;
  it does.
- Tests: the toggle emits the viewport command; closing Preview leaves full screen.
