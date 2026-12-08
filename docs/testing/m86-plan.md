# M86 plan: web object and video fixes (Discord tester feedback, 2026-12-06)

Branch `m86` (worktree `target/wt-m86`) from `main` after 0.9.1. Built by one Sonnet agent, reviewed
and merged by Opus. Nothing is pushed by the builder. Background: the untracked report
`docs/user-feedback/aaphysics-discord-2026-12-06.md` in the main checkout (read it, do not commit
it). Some of this may be partly done already (for example `import_web_folder_or_choose` already
returns a choice of HTML files, and the triggers.md Full screen line already reads correctly):
check the code first and build only what is missing.

Rules: AGENTS.md golden rules (no unwrap/expect/panic in non-test code, hostile input capped,
everything a command in `coursecraft-engine`, play-time behaviour only in `coursecraft-logic`
with `docs/spec/triggers.md` in the same commit, `tl!` for every UI string, wasm keeps building,
clean-room). UI changes update `docs/ui/ribbon.md` or `contextual-tabs.md` and the
`feature-parity.md` row (not the Summary counts). New trigger actions update the registry golden
lock if commands change (`cargo test -p coursecraft-engine registry_golden`, copy the "left"
values). CHANGELOG line under `## Unreleased`, crediting the testers by name only ("Thanks to
AAPhysics and yudark"). `cargo xtask ci` passes before each commit. Commit per step with the
trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>` and author email
`134202607+ad1-kamath@users.noreply.github.com`. Use `CARGO_TARGET_DIR=../verify-rel090` (warm
cache) for builds.

## Step 1: web object from an HTML file or any folder
- Insert › Web Object dialog: a "Choose HTML file…" button next to the folder picker. It copies
  that file plus the local files it references (relative `src`/`href` in HTML and `url(...)` in
  CSS it links, inside the file's folder only; capped count and size; links that leave the folder
  are skipped and listed) and sets the web object's `entry` to that file.
- Folder picker: a folder whose only top-level HTML file has any name uses it as `entry`; several
  HTML files → ask which one (a small chooser in the dialog). No more "needs index.html" error.
- The dialog and the canvas placeholder card say the page plays only in the published course (and
  in preview where it can).
- Tests: entry chosen for one non-index HTML file, chooser for several, referenced files copied,
  escaping links skipped, caps.

## Step 2: Play/pause media trigger action
- New trigger action `toggle_media` ("Play/pause media"): plays the target audio/video if it is
  paused or stopped, pauses it if playing. Runtime in `coursecraft-logic`, spec in
  `docs/spec/triggers.md`, listed in the trigger editor's action list with its target picker,
  validation, `.story`/PowerPoint import mapping where an equivalent exists, `docs/cli.md`.
- Trigger editor note: when a click trigger on a video uses Pause media on that same video, show a
  short note that it replaces the built-in click-to-play/pause, and suggest Play/pause media.
- Tests: logic tests for each state (playing, paused, stopped, ended), the note's condition.

## Step 3: embed code in the web object dialog
- The web address field accepts pasted `<iframe … src="…">` embed code: pull out the `src` and use
  it (HTML-entity decode it; reject non-http(s) schemes). Google Drive file links ending in
  `/view` (with or without query) become `/preview` so they embed.
- It works in the published output, and in preview where the platform can show web pages.
- Tests: iframe code with single/double quotes and extra attributes, entities, Drive
  `/view` → `/preview`, javascript:/data: rejected, plain URLs unchanged.
