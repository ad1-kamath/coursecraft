# M89: Trust fixes from the external review (2026-12-10)

Source: an outside static review of `main` at 0.10.0 (kept outside the repo). Opus checked findings
1, 2, 4, 6, 7, 8, 9 and 11 in the code: all real. The others are marked plausible: confirm each in
the code and with a failing test before fixing; if one is not real, leave it and say why. Ships
with M88.

Implementer: Sonnet, one task at a time (`target/wt-m89-tN`). Neon reviews the milestone; Sonnet fixes.
Clean-room and patent watch list: nothing here touches them (SCORM fixes use only spec-defined
elements). Every task touches CHANGELOG and maybe the golden lock: redone at merge.

## T1 Learner tracking reliability

1. **SCORM 1.2 mastery score follows the status mode** (`crates/publish/src/lib.rs`, the
   `mastery_score` choice). Write `adlcp:masteryscore` only when the course's SCORM 1.2 status mode
   (`LmsStatus`, `crates/course/src/model/types.rs`) is a passed/failed kind; omit it for
   completed/incomplete modes. Manifest test per mode.
2. **Tracking never turns off silently.** (a) Publish writes the package standard into the launch
   page (a `<meta>` or inline JSON the player reads first), so a failed `coursecraft-package.json`
   fetch no longer falls back to SCORM 1.2 (`apps/coursecraft-player/src/load.rs`,
   `crates/lms/src/marker.rs`); keep the fetch as a fallback, with one retry. (b) A package published
   for an LMS (SCORM, cmi5, xAPI-with-LMS) that finds no API shows the learner a dismissible
   "Progress is not being recorded" banner (player chrome string, editable and translatable) and
   keeps playing. Web publishes stay silent.
3. **Media failures are not "media ended"** (`apps/coursecraft-player/src/media.rs`,
   `media_driver.rs`, `crates/playback`). Retry a failed fetch with backoff (bounded, e.g. 3 tries).
   Keep three states apart: failed to load, blocked by autoplay, ended. Blocked autoplay shows a
   tap-to-play control; a failed load shows an error with Retry; neither fires `MediaEnded`.
   `docs/spec/triggers.md` says what "media completes" means in each case.
4. **Session ends on `pagehide` only** (`apps/coursecraft-player/src/lms.rs`, `crates/lms/src/lrs.rs`).
   Commit on `beforeunload` and on `visibilitychange` to hidden; terminate only on `pagehide` that is
   not persisted. On `pageshow` with `persisted`, re-initialise where the standard allows, else ask
   the learner to reload.
5. **SCORM 2004 never lowers a finished status** (`crates/lms/src/bridge.rs`): reopening a
   completed or passed course must not write `incomplete`. Test.
6. **The web player never spins forever** (`apps/coursecraft-player/index.html`, `src/main.rs`):
   `<noscript>` text, a load timeout with a readable message, `window.onerror` and
   `unhandledrejection` handlers, and a panic hook that draws an error overlay with Reload.

## T2 Author data safety

1. **Autosave includes text being typed** (`apps/coursecraft/src/desktop_app.rs`, `update_autosave`):
   flush pending inline edits (or snapshot the inline buffer) before cloning the course, and count
   pending inline edits as dirty so autosave runs at all during long typing.
2. **Deleting a slide, scene or object cleans every reference** (`crates/engine/src/commands/slide.rs`,
   `object_states.rs`): walk the course structure for references to the deleted ids whether or not
   the course was valid before; stop matching validation message strings. Stop reusing ids:
   `fresh_id` must not hand out an id that was used earlier in the session (a monotonic counter kept
   in the course, omitted from JSON when unset, or an equivalent that survives save/load). Tests:
   delete with an unrelated validation error present; delete then add does not inherit triggers.
3. **A damaged `prefs.json` is kept and reported** (`apps/coursecraft/src/prefs.rs`): on parse
   failure rename it to `prefs.json.corrupt-<timestamp>`, tell the user once, read field by field
   where possible so one bad field doesn't drop the rest, and keep automation off after a recovery.
   Create the file with mode 0600 on Unix (no world-readable window).
4. **CLI imports write atomically** (`apps/coursecraft-cli/src/lib.rs`, `write_imported`): reuse the
   app's atomic save (temp file in the same folder, fsync, rename), compare `.ccraft` case-insensitively.
5. **Version snapshots prune by parsed time** (`apps/coursecraft/src/versions.rs`): sort by
   `(timestamp, n)`, not by string.

## T3 Security and limits

1. **The control/MCP write sandbox drops the current folder** (`crates/control/src/host.rs`,
   `default_write_roots`; `apps/coursecraft/src/control_adapter.rs`): write roots are the open
   course's folder plus the app's own data folder. Media writes refuse a symlinked `media/` folder.
2. **Agent CLIs start with a scoped MCP config** (`crates/ai/src/agent_chat.rs`, `agents.rs`): start
   Claude Code / Codex with `--strict-mcp-config` (or the tool's equivalent) and a generated config
   naming only CourseCraft's server, where the CLI supports it; check the flags each CLI accepts and
   fall back cleanly.
3. **Trigger budget counts actions** (`crates/logic/src/run/mod.rs`): add a cap on actions run per
   input beside `MAX_EVENTS_PER_INPUT`, stop cleanly when hit, and have the validator warn about
   variable-trigger cycles that could hit it. Spec in `docs/spec/triggers.md`.
4. **Preview server checks `Host`** (`apps/coursecraft/src/preview_server.rs`): only `127.0.0.1:<port>`
   and `localhost:<port>`.
5. **Windows `control.json` token** gets an owner-only ACL where the platform API allows without
   new unsafe code; otherwise document the limit.
6. **LRS key warning** in the Publish dialog recommends a scoped, write-only key.
