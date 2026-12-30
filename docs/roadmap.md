# Roadmap

Stage: **pre-alpha.** The model, runtime, engine, CLI, the visual player (desktop and browser), SCORM 1.2 and 2004, cmi5 and xAPI publishing with LMS and LRS bridges (tested against mocks) and the egui editor (desktop and browser) exist and are tested.

## M0 Foundation ✅

- Course model + validator, trigger runtime, command engine with undo, CLI (`validate`, `simulate`, `run`, `manifest`, `commands`), layering check.

## M1 Player ✅

- `coursecraft-render` (L3): slide compositor on egui, covering text, shapes, buttons, states, hover/down, question choices, and timeline-driven entrance (no animations yet). Player chrome: menu, seekbar, prev/next.
- `apps/coursecraft-player`: desktop (eframe/wgpu) and browser (wasm, trunk) player with an effect log.
- `crates/render/tests/parity.rs` clicks through `hello-course` with real pointer events at four screen sizes and matches `simulate` line for line. Checked by hand in a browser too.
- Carried forward: images draw as placeholders and audio/video don't play (media arrives with `media/` in M2); `font` and `shuffle` are ignored; the seekbar is read-only.

## M2 Publish to an LMS ✅

- `coursecraft-publish` (L4) + `coursecraft-cli publish`: player + `course.json` + `media/` + `imsmanifest.xml` → folder and/or deterministic zip. ✅
- `coursecraft-lms` (L4): effects → `cmi` writes (score as percent of 100, `lesson_status`, `lesson_location`), compact `cc1:` suspend data from `coursecraft-logic`, start/resume, finish. The web player finds `window.API` across frames and drives it. ✅
- Tested green against the mock LMS (`cargo xtask package-example`, launch config `mock-lms`): pass (passed, 100), fail (failed, 0), resume after a mid-course relaunch (same slide, states kept), exit = suspend until complete. ✅
- Done bar accepted: the mock LMS. Real-LMS certification moved to "Later".
- Known LMS-dependent behaviour: resume happens whenever suspend data decodes, ignoring `cmi.core.entry` (see `triggers.md`, "Suspend and resume"); LMSs that clear suspend data per attempt start fresh.
- Follow-up: after a relaunch on an answered question slide, the feedback layer is gone, so a course without player navigation can trap the learner there (**[verify]** in `triggers.md`).

## M3 Editor ✅

- `coursecraft-ui-egui` (L6): menus and shortcuts from the command registry, slides panel with thumbnails, canvas (select, move, resize, insert tools), properties, layers, states, timeline, triggers (form with condition builder: compare, object state, all/any/not), variables, question form, course settings, validation list, in-editor preview with effect log. Every edit goes through engine commands (undo/redo, refusals shown in the status bar).
- `coursecraft-format`: `.ccraft` projects (zip of `course.json` + `media/`, hostile-input limits). `apps/coursecraft`: desktop open/save/save-as, recent files, atomic writes, 60 s autosave with restore, unsaved-changes prompt; browser build with file operations disabled.
- Done bar met: `walkthrough_tests::walkthrough_builds_hello_course_through_ui` builds all four slides of `hello-course` from a blank editor with UI input only and matches `simulate` line for line; `rebuild_script_recreates_hello_course` proves the command set. In the browser editor, slides 1–2 were built by hand and previewed (effects match `simulate`), slide 3's layers and triggers were built by hand, and the question form, course settings and preview were checked on the sample course. The by-hand browser course was lost when the pane closed (the web build can't save), so the quiz question and results slide were only built through the UI in the headless test.
- Carried forward: native file dialogs are covered by tests only (not driven by hand); bold text doesn't render bold (font has no bold face; fixed by the bundled font in M4); the trigger/combo popups need a pointer move before their list appears in very slow frames.

## M4 MVP: authoring essentials + automation ✅

Plan: `docs/plans/m4-mvp.md`.

**M3 + M4 is the MVP.** Priority is what course authors use most, built solidly; rarely used features wait (see "Not planned for now").

- Media: images render in the player and on the canvas from the packaged `media/`; audio and video play (autoplay, play/pause/stop triggers, `media_ends`). Desktop video: poster only in M4; plays in published (web) courses.
- Built-in variables (`Course.SlideNumber`, `Course.TotalSlides`, `Course.Progress`, `Course.ScorePoints`, `Course.ScorePercent`, `Slide.ElapsedMs`), `%var%` text references in player/preview, and bundled Inter font (regular, bold, italic, bold-italic) with real bold/italic rendering and editor property support.
- Rich text runs (`TextRun` with bold, italic, underline, size, color), paragraph alignment (`align`, `valign`), course theme (`accent`, `background`, `text`, `font`, `player`), slide background overrides, and editor formatting toolbar + Theme dialog.
- Known M4 limitation: on the web a video is an HTML element drawn above the canvas, so slide layers and overlays shown on top of a playing video's area are covered by it; videos are hidden when their object is not on screen.
- PPTX import: `coursecraft-pptx` (L3) reads `.pptx` slides, text runs, basic shapes with solid fills, pictures with media extraction, group flattening, slide notes and titles, bounded safely against hostile inputs; CLI `import-pptx` command; editor **File ▸ Import PowerPoint…** opens as new untitled dirty project with diagnostic report. ✅
- Animations (entrance/exit: fade, fly-in, zoom, wipe, float; motion paths with polyline editing and easing), slide transitions (fade, push, cover).
- Question types are done: true/false, fill-in, sequence, matching, hotspot, and drag-and-drop (model, grading and attempts, player widgets, question form).
- Built-in variables (progress, slide number), player themes, text formatting runs.
- Automation (step 8 complete ✅: 8a control channel + MCP + editor CLI; 8b CPU offscreen rasteriser `render_slide_rgba` + safe PNG encoding in `coursecraft-render` and `coursecraft-media`, JSON-RPC `render.slide`, `coursecraft-cli render`, MCP `render_preview` tool).
- MVP check (step 9): CourseCraft Showcase demo course (`examples/showcase/`) covering media, layers, states, variables, motion paths, transitions, all 8 question kinds, and SCORM reporting; mock LMS upgraded to host both hello-course and showcase; passes validation, pass/fail simulation, packaging, and offscreen render smoke tests. Played by hand in the mock LMS (web player): showcase pass (passed, 100) with every question kind answered through the UI, fail (failed, 0), resume after a mid-course relaunch (same slide, states and variables kept); hello-course pass (passed, 100); the two courses keep separate LMS records. SCORM Cloud run pending (needs the user's account).
- Marked done on 2026-11-01 at the user's call; the SCORM Cloud run of `target/showcase.zip` and `target/hello-course.zip` is still open (the user will test it).

## M5 Look and feel (UI/UX) ✅

Plan: `docs/plans/m5-look-and-feel.md`. Design system record: `DESIGN.md`. Direction (the user's choice): the category standard at Keynote's level of craft, dark by default with light one click away, and a minimal, content-first player.

- Step 1: design tokens and dark/light themes (`coursecraft-render::design`, WCAG AA tested), offscreen UI rasterising and `coursecraft-cli snapshot-editor`, the View ▸ Theme preference, and a global restyle.
- Step 2: Phosphor icon fonts with an `Icon` helper, icon buttons with tooltips and shortcuts, and a Keynote-style toolbar (icons only at narrow widths).
- Step 3: panels. Numbered navigator thumbnails with a "⋯" or right-click menu, an inspector with Format, Animate, Slide and Course views, canvas zoom (Fit to 200%, ⌘0, ⌘= and ⌘−) with layer pills, and a timeline with a ruler and zebra rows.
- Step 4: a welcome screen (new, open, PowerPoint import, bundled examples, recent files), empty-state hints, three first-run coach marks, and a `?` shortcut sheet.
- Step 5: the learner player's frame, shared by the published player and the editor preview: a letterboxed slide, a floating strip that hides when idle, a segmented progress rule, an outline drawer, keyboard control, and loading and "Course complete" screens. Adds `coursecraft-cli snapshot-player`.
- Step 6: a polish pass (labels, shortcut sheet, inspector header, player end card), the M4 polish list (question prompt overlap warning, fill-in padding, one-line matching dropdowns, readable drag-drop labels, smooth ellipses), Phosphor icons in place of emoji buttons, and `DESIGN.md`.
- Implementers: agy (Gemini 3.8 Flash) for steps 1–4 until its weekly quota ran out, then opencode (DeepSeek V4.1 Flash, free, falling back to paid) for steps 5–6, with review fixes by Sonnet and opencode.
- Not yet checked by hand in the desktop app or a browser; snapshot review only.

## M6 Standards & reach ✅

Plan: `docs/plans/m6-standards.md`. A course now works beyond SCORM 1.2, can be used by keyboard and screen reader, and can be translated.

- SCORM 2004 4th edition runtime and packaging, with one player binary reading a package marker. Question-level reporting (`cmi.interactions`) in SCORM 1.2 and 2004.
- xAPI and cmi5: `coursecraft-xapi`, a non-blocking bridge with retry and resume, `cmi5.xml` and `tincan.xml`, and `cargo xtask mock-lrs`, which validates every statement against the cmi5 rules.
- Keyboard access: everything a pointer can do, in author-set focus order, with a visible ring. On the web, a hidden HTML layer gives screen readers a real tree and live announcements, and holds real focus, so Tab can leave the course.
- Captions (WebVTT) with a CC toggle, on audio and on web video.
- Accessibility checker: `coursecraft-cli a11y-check`, `course.audit` and an editor section. It reports what a tool can measure, lists what a person must check, and never calls a course compliant.
- XLIFF 1.2 export and import, `course.language`, and `course.strings` for the player's own text.
- Played by hand in the mock LMS and mock LRS: 2004 pass, fail and resume with all eight question kinds; cmi5 pass, resume, retry after server errors, Browse, a reused launch; xAPI pass; keyboard entry and exit inside an iframe; video captions; a pseudo-translated course's `lang` and labels.
- Implementer: opencode (DeepSeek V4.1 Flash, paid), about $3 for the milestone, with review fixes by Claude.
- Still open: a real screen-reader pass (VoiceOver, the user); SCORM Cloud or another real LMS and LRS with `target/showcase.zip`, `target/hello-course.zip`, `target/showcase-2004.zip`, `target/showcase-cmi5.zip` and `target/showcase-xapi.zip` (the user). Covered by unit tests only, not played: cmi5 fail, `returnURL`, audio captions. The editor's Accessibility section, Captions row and translation dialogs have tests but no hand check, so they join M7's hand test.
- Known limits: rich text reads as one block to a screen reader; fonts cover Latin, Greek and Cyrillic only, with no right-to-left.

## Road to the first release

Priority (the user's): people can use CourseCraft themselves, in the visual editor, without spending any money. AI is optional help on top and is never required, because requiring it would mean paying for an AI subscription. The first release comes after M9, and later milestones aim to bring it as close to Storyline 360 as possible.

## M7 Usable without the command line ✅

Plan: `docs/plans/m7-usable.md`. A course can now be built, checked and published from the visual editor.

- Publish from the editor: File ▸ Publish… and a toolbar button, a standard picker, validation errors and missing media that block, accessibility findings that don't, and Show in folder. The player ships inside the desktop app through `cargo xtask build-player` and `apps/coursecraft/build.rs`.
- Found by walking the editor by hand and fixed: a question made in the editor had no way to be submitted; nothing told an author how to report a result to the LMS, so there's now a warning and a one-click Finish button; learners got no response to Submit, so questions start with Correct and Incorrect feedback layers; text couldn't be typed on the slide; scenes couldn't be renamed or deleted; menu items that could never work; dialogs at the window's top left; Esc not closing the preview; a cramped bottom panel; an inspector that could grow off screen.
- Hotspot and drag-and-drop questions start in a state an author can understand: a "No image yet" placeholder with Choose image…, and a labelled item and target.
- Preview from the start, an editable course title, and a language field.
- From M6: a dropped drag item and its target's label are both readable, and a launched course that loses reporting tells the learner.
- Played by hand in the web editor: a new course with typed text, a scene rename, a graded question, feedback, Finish and the end card in preview, all from the UI; the Captions row and the Accessibility section. Played in the mock LRS: the lost-reporting banner after a refreshed cmi5 launch, and its dismiss button; the dropped drag label.
- Implementers: opencode with DeepSeek V4.1 Flash for steps 1 and 2 and the fixes, GLM 5.3 Flash for step 3 as a trial, about $2.53 in all. Review fixes by Claude.
- Still open, for the user: the desktop app by hand. It starts with the player embedded, but its native dialogs couldn't be driven here, so **Publish in the desktop app, Show in folder and the translation dialogs have tests only**. A zip made that way should go through SCORM Cloud with the M6 zips.
- Known limits: the web editor doesn't publish. A Finish button is usable before the question is answered, so an author may want to move it to a later slide. A brand-new blank course starts with one warning until it has a Finish button. Opening a bare `course.json` on the desktop doesn't load a `media/` folder beside it, and Publish then lists the files as missing; `.ccraft` projects are the normal path.

## M8 Faster authoring ✅

Plan: `docs/plans/m8-authoring.md`. An author can select many things, line them up, reuse layouts and fix text across a course without touching slides one at a time.

- Multi-select, marquee, group move and resize, and copy, cut and paste of objects and slides, through the system clipboard.
- Align, distribute and match size, with a group moving as one unit. Smart guides while dragging, and grouping with double-click to reach a member.
- Slide masters: a logo and background carried by every slide that uses the master, with no play-time logic. Six slide layouts, and templates saved from any slide.
- Find and replace across a course: formatting kept, `%variable%` references protected, every result clickable, including one on a master or in a question.
- Image crop on the canvas, kept by the object, with PowerPoint crops imported. An uncropped image draws exactly as it did before.
- Played by hand in the web editor: marquee, group move, align, distribute, snapping to a neighbour, grouping, undo; master view, a logo and background reaching slides and preview, a layout, a template; find, Replace, Replace All, skipped references, Esc; crop with a handle, Enter, Reset, undo, Esc. `simulate` output on the examples didn't change.
- Implementers: opencode with DeepSeek V4.1 Flash for steps 1 to 3, Haiku 5.5 at low effort for step 4 as a trial, DeepSeek direct for step 5. Costs are in the run report kept outside the repository.
- **Tests only, not played:** the guide line drawn during a drag (the result of snapping was played); moving the picture under a crop frame, and Shift to keep a crop's proportions; a PowerPoint crop, from a fixture rather than a real file; real Cmd+C and Cmd+V, which were simulated.
- Known limits: a template lives in its course, not across courses. A master can't hold audio, video, triggers, a question or layers. Replace on one row replaces every match in that text. After undo, the Find window still says `Replaced 3.` until the search changes.

## M9 AI-assisted authoring ✅

Plan: `docs/plans/m9-ai.md`. Optional help that's off by default, with any OpenAI-compatible endpoint, including free local servers. Everything still works without it.

- Slides from a pasted outline, with no AI at all.
- AI Settings with presets and a connection test. A key stays in the desktop app's owner-only prefs, or for the session on the web, and a test holds it out of courses, packages, logs and errors.
- A document to a course, from pasted text or `.docx`, `.txt` or `.md`. The answer opens in the outline review window. A quiz can be made from the document instead (added later): it is reviewed in the Generate quiz window.
- Suggested alt text, translation through the existing XLIFF importer, captions from audio, and narration from text.
- Each feature says what's being sent and where before the first request, and shows the result for review. Accepting is one undo step, and an answer never gets past the checks a loaded file gets.
- Played by hand in the web editor against `cargo xtask mock-ai`: settings and connection test, not-set-up state, document to outline to slides, suggest and apply alt text, 162 units translated and applied on the showcase, narration added to a slide, captions used and undone.
- Implementers: opencode with DeepSeek direct, about $0.70 for steps 2 to 6. Review fixes by Claude.
- **Not tested at all: a real AI provider.** Every run used the mock, so real answers, real speed, the quality of a translation or description, real speech and captions, and a provider's real errors are unknown. **Tests only:** a real `.docx` (fixtures only), the desktop app's key file, the 404 message for a server with no audio, and Cancel by hand.
- Known limits: the web editor can reach only servers that allow browser requests. A document over 60,000 characters is cut, not summarised in parts. Narration has no Play button in its window, so listen in preview. Undoing a generated narration or captions leaves the file in the project's media until it's closed. Translating isn't useful for scripts the bundled font lacks yet. At a small window the translation table shows about five rows at once and scrolls.

## First release

Once M6 to M9 are tested and verified: upload to GitHub and publish `.dmg`, `.exe` and the Linux packages, built after `cargo xtask build-player` so the player is inside them. **Ask the user when the M9 steps are done, before starting this.**

## Toward Storyline 360 and Captivate

The user's order (2026-11-06), started straight away without waiting for review between milestones. Spell check, a free content library, more AI presets, and the big features (screen recording, characters, 360° images, review workflow, phone layouts) wait until later.

## M10 AI through agents and subscriptions ✅

Plan: `docs/plans/m10-ai-agents.md`.

- AI Settings has two tabs. **Agents** finds Claude Code, Codex, Claude Desktop, Cursor and Gemini CLI (also with the bare `PATH` a Mac app gets) and connects, tests or disconnects each with a click; the old copy lines sit under "Set up by hand". **AI features** picks an installed Claude Code or Codex on the author's own plan, or an API endpoint as before.
- Played on this Mac: detection found Claude Code, Codex and Claude Desktop; Codex answered a text request and described an image through the real CLI; Claude Code, not signed in on this Mac, gave the "isn't signed in" sentence.
- Implementer: opencode with DeepSeek direct, about $0.38. Review fix by Claude: run the CLI that was found, not whatever `PATH` finds first.
- **Tests only:** Connect and Disconnect against the real Claude Code, Codex and Claude Desktop settings (they change the user's own settings, so they're left for the user), Claude Code answering while signed in, Cursor and Gemini CLI, Windows.

## M11 The basics ✅

Plan: `docs/plans/m11-basics.md`.

- Rotate and flip, with a canvas rotate handle (Shift snaps to 15°) and resizing in the object's own axes.
- Opacity, linear, radial and picture fills, shadow and glow.
- Bulleted and numbered lists with levels, line spacing, space before and after, links in text (a web address or a slide), and text that shrinks to fit.
- Custom fonts: TrueType and OpenType files added to the course, embedded, published and listed in the font picker.
- SVG images, rasterised at the size they're drawn; animated GIF and WebP that loop in the player.
- Lottie animations (`.json` and `.lottie`) drawn by CourseCraft's own renderer through velato, with play, pause, stop and `media_ends`.
- Tables with rich-text cells, merged cells, fills, borders and a header row, edited on the canvas, read as real tables by screen readers.
- PowerPoint import picks up each of these where the deck has them.
- Checked by Claude in offscreen renders of a test slide for every step. Review fixes by Claude: run the found agent CLI (M10), soft shadow edges, link underlines on the baseline, list markers on the first baseline, and `.lottie` read with the zip crate instead of a hand-written inflate.
- Implementer: opencode with DeepSeek direct, about $2.40 for the seven steps.
- **Not played by hand yet** in the web editor or the desktop app: the rotate handle, inspector controls for fills and effects, the formatting toolbar's list and link buttons, Add font…, table editing on the canvas, and Lottie in preview. No real PowerPoint deck with these features has been imported yet.
- Known limits: spell check is left for later. Lottie outlines show small spikes at some joins, and `velato 0.12` does not expose Luma vs Alpha track-matte distinction, mask feather/expansion, or `Lighten`/`Darken`/`Difference` mask modes. Glows show faint rings. Find and replace that adds or removes line breaks doesn't realign paragraph styles. The autofit control sits at the bottom of the inspector.

## M12 Richer interactions ✅

- Web object (a URL or a folder of HTML), with a first-frame preview in the editor if that's not too much work, otherwise a placeholder.
- Run JavaScript as a trigger action (web and desktop players).
- Text entry fields, sliders, dials, checkboxes and radio buttons that write to variables.
- Tabs, accordions, markers, scrolling panels, lightbox slides.
- Triggers: key pressed, dropped on an object, objects overlap, timer ends. Timer and progress-meter objects.
- Interactive video: questions and hotspots at times in a video.
- A map of the whole course.
- Checked: inputs, panels, lightboxes, triggers, timers and video cues played in a published course; the course map has automated tests and `course.map` output, and its look still needs a review in the app. Desktop video colour and sync were measured on the real decoder on macOS; Windows has been compiled but not run.

## M13 Deeper quizzes ✅

- Question banks, random draw, results slides, retry, answer review, certificates.
- Survey questions (Likert, short answer, essay), points per answer and partial credit, any slide as a graded question.
- Checked: scoring by simulation; surveys, results, retry and marked review played in a published course. Question banks by automated tests and simulation. The editor controls and the certificate print dialog still need a look in the app.

## M14 Media ✅

- Video in the desktop editor and preview; trim and volume for audio and video; recording narration from the microphone; background audio across slides; a media library panel. **Update (M12, 2026-11-09): "Video in the desktop editor and preview" moved earlier and is done in M12** (decoder step 1 plus timeline playback step 2). The rest stays here.
- Checked: automated tests and the gate. Recording on a real microphone, background audio by ear and the library panel still need a look in the app. Windows has been compiled but not run.

## M15 Publishing ✅

- Export as MP4 video, as a PDF or Word document for review, and LTI 1.3 through a self-hosted tool server.
- Checked: automated tests and the gate; a real MP4, PDF and Word file of the sample course opened and looked right. The Export dialog still needs a look in the app, and LTI has not been launched from a real LMS. Windows has been compiled but not run.

## M16 Everyday polish ✅

- Record Narration on the toolbar, a colour picker on every colour field with theme and recent colours, a format painter, lock and hide for objects, rulers, a grid and guides, slide size with content scaling, copy, paste, duplicate and disable for triggers, strikethrough, superscript, subscript and letter spacing, and a Preferences window (autosave interval, default slide size).
- Checked: automated tests and the gate. None of it has been tried in the app by hand yet. Lock, hide, rulers, grid and guides last for the session only.
- Left for later: spell check, image paste from the clipboard, an eyedropper, and strike and baseline in the Word export.

## M17 Learner player parity ✅

- Navigation modes (free, restricted, locked) and "Next unlocks" rules (when the timeline ends or a variable is true), per course with per-slide overrides. Playback speed and full screen. Resources, glossary and transcript tabs in the player drawer. Player logo, title and control toggles, and per-slide show or hide for Next/Previous, seekbar and menu.
- Checked: automated tests and the gate. Not tried by hand: full screen in a real window or browser, playback speed in a browser, and the new editor settings.
- Limits: playback speed is offered only in the web player, because the desktop audio cannot change speed yet. File resources open only in the web player. Full screen hides itself inside an LMS frame that does not allow it.
- Left for later: learner text zoom, speed in the desktop player, and choosing a resource file in the browser editor.

## M18 Proof before release (partly done)

Code done; the checks that need accounts, a Windows machine or a person are in `docs/release-checklist.md`.

- Big-course test: 300 slides and 1.3 GB of media, numbers in `docs/performance.md`. Save went from 34 s to under a second, publish from 35 s to half a second. A project over 512 MB used to save and then refuse to open; that is fixed, and a save is now refused if the file could not be opened again.
- Safe saving: the file is synced and checked on disk before it replaces the last save, retries when a sync service holds it, warns if the file changed since it was opened, and damaged files give a plain message. Version history keeps the last 10 saves outside the project folder and restores them as a copy.
- Limits: a project opens up to 4 GB, with no single file over 1 GB.
- Checked: automated tests, including a kill-during-save test, and the gate. Not tried by hand: the new dialogs in the real app. The retry for locked files compiles for Windows but has not run there.
- Still open, for the user (the checklist): SCORM Cloud and a real LMS, LTI from a real LMS, the Windows and macOS hand tests, VoiceOver and NVDA, a real AI provider, and saving inside Dropbox, OneDrive and iCloud.

## M19 Agents and the open format ✅

Goal: things Storyline and Captivate can't do at all, built on the command engine and the open `course.json`.

- A written promise for the `course.json` format (`docs/spec/course-model.md`); a file from a newer CourseCraft gives a plain message. `coursecraft-cli diff` says in plain words what changed between two versions.
- A project can be a folder instead of a zip, for git (`docs/git.md`). Saves write only changed files; files changed outside the app go to the changed-on-disk dialog. `pack` and `unpack` convert between the two. On the 300-slide course: first save 2.8 s, unchanged save 0.27 s, open 1.4 s.
- Named text styles and a theme palette. Changing a palette colour or a style updates the whole course in one undo step.
- `coursecraft-cli batch` runs one script over many courses (rebrand, replace a logo, update a date, republish), with a dry run that shows the diff. Questions import from a CSV file, all or nothing, with row-numbered problems. Four agent recipes in `docs/recipes/`, checked by a test against the command list.
- Checked: automated tests and the gate. Not tried by hand: the folder open and save dialogs, the text style and palette controls, and the CSV import menu item.

## M20 Everyday authoring (release 0.2) ✅

Plan: `docs/plans/m20-everyday-authoring.md`.

- Spell check as you type and across the whole course, with a personal dictionary (English to start).
- Any font installed on the computer, copied into the course when picked, with a note when its maker restricts embedding.
- Paste images from the clipboard, and an eyedropper in every colour picker.
- A gallery of ready-made interactions: flip cards, hotspot reveal, process steps, timeline, reveal grid and scenario choice, all built from ordinary editable objects and triggers.

## M21 Optimization pass ✅

Measure first, then fix only what the numbers show, and leave count-based tests so the speed holds. See `docs/plans/m21-optimization.md`.

- One command (`cargo xtask perf`) and a manual GitHub workflow for big-course timings, with a recorded baseline.
- No redrawing when nothing changes, including the welcome screen and open dialogs.
- Fixes for every stage over budget, quicker start-up and a memory ceiling for pictures.
- Count-based guard tests in the normal test run.

## M22 Editor upgrades ✅

Plan: `docs/plans/m22-editor-upgrades.md`. Implemented by Gemini 4 Hydrogen, reviewed by Opus.

- Named undo steps and a History panel that jumps to any step.
- Equal-spacing smart guides with gap labels.
- The Triggers tab marks triggers with problems, with the reason.
- A live variables panel in Preview (read-only; no runtime change).
- A tester-style bug hunt (`docs/bug-hunt/2026-11-20.md`) found a crash and three more bugs, all fixed with tests; a 2,000-step random-click test is kept for release checks.

## M23 Week-one authoring ✅

Plan: `docs/plans/m23-week-one-authoring.md`. Steps 1–2 by Gemini 4 Neon, step 3 started by Neon and finished by Gemini 4 Hydrogen, steps 4–5 by Hydrogen; reviewed by Opus.

- Publish to Web (no LMS); web runs have no resume yet.
- Lock, hide, guides, rulers and grid saved with the course; four starter templates.
- Try Again layer, and answered questions re-show their feedback layer on resume.
- Variable-to-variable set and compare, ignore-case text checks, jump to last visited slide or a scene.
- Audio waveforms (desktop) and named slide cue points that triggers can fire on.

## M24 Everyday speed ✅

Plan: `docs/plans/m24-everyday-speed.md`. All steps by Gemini 4 Hydrogen; reviewed by Opus, who fixed the wasm build profile.

- Faster editor on big courses (no per-frame course copies; accessibility check waits until edits pause); save streams to disk; publish no longer copies all media first.
- Rename slides and timeline objects in place; timeline durations in seconds.
- Publish remembers its settings, finishes at once, and can open the result in the browser through a local preview server (desktop).
- Faster triggers: selected object by default, double-click to edit, Esc / Cmd+Enter, filter, group by object.
- Canvas: Alt-drag duplicates, Shift-drag keeps one axis, Space-drag pans, Cmd+B/I/U while typing; animation, outline, opacity and font for many objects at once.
- Web player 8.9 MB (was 13.0 MB), start-up files fetched together, next slide's pictures fetched early, quiet console unless `?debug=1`.
- Small fixes: dropping a `.ccraft` opens it, state preset buttons, Enter adds a variable, double-click inserts media, SVG text warning, history limit note, CLI `simulate --strict`, clearer `validate` errors, `publish` finds the built player.

## M25 Code review fixes ✅

Review: `docs/bug-hunt/2026-11-20-code-review.md`. 20 steps by Gemini 4 Hydrogen (agy CLI); checked by Opus.

- Sections 1–4: data loss, crashes, Windows video streams, wrong behaviour, LMS and LTI security fixes, each with a test.
- Section 5: speed-ups in the engine, runtime, editor, save/open and LTI server.
- Section 6: validation limits and a safe clamp, desktop playback speed, editor settings persistence checked, Web resume, long AI documents in parts, shared template library, web editor open/save/publish.
- Open decisions (spec rules, not changed): 3.16 timers keep the "only while its timeline runs" rule (a validation warning was added); 4.2 cmi5 pass after a fail in the same session; 4.9 SCORM 1.2 response identifiers.

## M26 Tester feedback round 2 ✅

Feedback: `ScormCraft-feedback/aurelie-v02-issues.md` (A1–A13 from Aurelie, A14–A15 from the owner). Steps by Gemini 4 Hydrogen (agy CLI); test plan by Gemini 4 Neon; checked by Opus.

- A1–A15 fixed, each reproduced through the real user path first.
- PowerPoint fidelity: a reference deck (`crates/pptx/tests/fidelity/`) compared slide by slide with PowerPoint's own pictures in a permanent test.
- Test round from all angles (`docs/testing/m26-test-plan.md`, `docs/bug-hunt/2026-11-21-m26-tests.md`): 19 more bugs found and fixed.
- Installed fonts in the editor, fonts from PowerPoint files, fonts embedded automatically at publish (respecting the licence flag).
- Owner testing: formatting kept while editing, bigger font picker, justify, Fill/Outline switches, dash spacing, timeline past a video, exit effect names.

## M27 Our own testing first ✅

Test plan by Gemini 4 Neon (`docs/testing/m27-plan.md`, reviewed by Opus); 25 steps by Gemini 4 Hydrogen (agy CLI); checked by Opus. Log: `docs/bug-hunt/2026-11-21-m27.md`.

- Strict test LMS (`crates/strict-lms`): SCORM 1.2, SCORM 2004 3rd/4th, cmi5/xAPI, package manifests, and a local LTI 1.3 platform. No installs, no network. The browser mock LMS and mock LRS use the same Rust rules.
- Reference course (`examples/reference-course/`) using every runtime feature, run by scripted learners through all six publish targets with zero violations.
- PowerPoint: animations (entrance, exit, motion paths, click triggers) and default table borders; animated slide 20 in the fidelity deck.
- Editor sweep: triggers, states, timeline, media, undo/redo (every editing command), clipboard, layers, questions, masters, scenes, find, accessibility, save/open/autosave/versions.
- 48 bugs found and fixed: all 27 suspected by the plan, plus 21 more found by the tests.

## M28 Owner feedback and the UI/UX pass ✅

Owner feedback (h1–h7), then the UI/UX plan by Gemini 4 Neon (`docs/testing/m28-uiux-plan.md`, reviewed by Opus); steps by Gemini 4 Hydrogen (agy CLI). Log: `docs/bug-hunt/2026-11-22-m28.md`.

- Player outline drawer inside the player, even shape outlines (corners and miter limit from PowerPoint), resizable full-screen preview with a darker backdrop, preview of one slide or selected slides, true text-style buttons, a control bar that never covers the slide, clickable video, revisit warning.
- UI/UX pass over every surface (u1–u18): hit targets, tooltips, contrast, dialogs, menus, inspector, panels, player chrome.
- Tester feedback on states (Noe, `docs/testing/m28-noe-states-analysis.md`): hover and down states change images and text on every object (u19), and a state's image is picked, not typed, and checked (u20). The States layout change waits for M29.
- Tester requests (PhilOB): SCORM 1.2 status choice (u21), player bar off for the course or a slide (u22), hand pointer over clickable objects and shadow/glow opacity (u23).
- Released as 0.3.6.

## M29 Rich object states ✅

From Noe's feedback; design in `docs/testing/m28-noe-states-analysis.md` (Suggestions 1 and 3, Phase B). Plan: `docs/testing/m29-plan.md`; log: `docs/bug-hunt/2026-11-22-m29.md`; report: `docs/testing/m29-report.md`. Clean-room: match the capability, our own look and wording.

1. **States tab** at the bottom, next to Timeline and Triggers: every state of the selected object as a live thumbnail, side by side; duplicate and rename states (renaming rewrites the triggers that use them). The two Format panel sections ("State" and "States") shrink to one compact Initial row with a link to the tab; right-click → Edit states… opens the tab; the "Hidden" quick-add chip goes. (2 steps)
2. **Wider states and canvas state editing:** a state can change fill style, outline, text style, opacity, shadow, glow, crop, rotation and flips, not only fill, text and image (backward-compatible fields, one undoable `object.patch_state`). An edit-state mode on the canvas sends normal toolbar and inspector edits into the active state, shows which properties the state overrides and lets each be reset. (4–5 steps)
3. **Items inside a state:** a state can add its own shapes, images, text or icons (a check mark on a visited button, a new face on a character), positioned relative to the object, drawn and hit-tested as part of it, included in publish, the web player and translation export. (4–5 steps)

- Contributions from Luca: seekbar behaviour and the web Play button.
- Released as 0.4.0.

## M30 Slide size, 0.4.0 fixes and polish ✅

Plan by Gemini 4 Neon: `docs/testing/m30-plan.md`; log: `docs/bug-hunt/2026-11-23-m30.md`; report: `docs/testing/m30-report.md`.

- Slide size, from a tester request (PhilOB): a redesigned dialog (presets including Full HD and portrait, aspect lock, use as default for new courses, Scale to fit / Fill slide / Keep as is, live preview), resizing that scales everything including states and state items, a Check Course warning for objects left outside the slide, and the dialog reachable from the Slide menu, Course tab, Course settings and status bar.
- Eight 0.4.0 bugs fixed (states, the web start gate, seekbar completion).
- Glossary in Find and Replace, Spell Check and translation; sort the glossary A to Z; Timeline Show all and Unlock all.
- Released as 0.4.1.

## M31 Urgent fixes from an external review ✅

Plan by Gemini 4 Neon: `docs/testing/m31-plan.md`; log: `docs/bug-hunt/2026-11-23-m31.md`; report: `docs/testing/m31-report.md`.

- Save, Save As, Open and New shortcuts; MCP keeps a `.ccraft` file's media; no crashes on tiny slides, tall scroll panels or crossed clamp bounds; publish with an empty state picture; SCORM 1.2 never downgrades a reported pass or completion; Last visited slide never loops; the web editor asks before replacing unsaved changes and publishes without freezing the tab.
- Released as 0.4.2.

## M32 UI quick wins and a faster slide list ✅

Plan by Gemini 4 Neon: `docs/testing/m32-plan.md`; report: `docs/testing/m32-report.md`.

- Sentence-case labels with one name per action; shortcuts in tooltips from one table; a reason on every disabled control; a Preview menu with Preview from here; File → Import and Export; the slide list composes only visible thumbnails and caches them by revision.
- Released as 0.4.3.

## M33 Undo that stores changes, not copies ✅

Plan by Gemini 4 Neon: `docs/testing/m33-plan.md`; report: `docs/testing/m33-report.md`.

- Undo stores a delta per edit (one slide, the course settings, or the whole course when in doubt) instead of a full course copy; 140 commands annotated; a differential test checks every command against the old full-copy undo.
- Released as 0.4.3.

## M34 Fast on low-end hardware ✅

Plan by Gemini 4 Neon: `docs/testing/m34-plan.md`; report: `docs/testing/m34-report.md`; refactor proposal (awaiting owner approval): `docs/testing/refactor-proposal.md`.

- Player and Preview repaint only when something changes; pictures decoded at display size and shared; scoped, allocation-free validation; streaming Open and Publish; autosave off the UI thread; text, shape and canvas caches; faster Check Spelling; Performance mode (Auto, Standard, Lite).
- Released as 0.4.4.

## M35 Check for updates ✅

Plan by Gemini 4 Neon: `docs/testing/m35-plan.md`; report: `docs/testing/m35-report.md`. From GitHub issue #5.

- Desktop-only Help → Check for updates… plus an optional daily check; release notes in the app; Download update picks the right installer, verifies its SHA-256 and reveals it; releases publish `SHA256SUMS.txt`.
- Released as 0.4.4.

## M36 Refactor A ✅

Plan by Gemini 4 Neon: `docs/testing/m36-plan.md`; report: `docs/testing/m36-report.md`. Implemented and reviewed by Gemini 4 Neon.

- One shared media walker and an indexed `MediaStore`; one zero-copy publish path; `crates/engine/src/commands.rs` split into modules by area, with each command's undo scope and validation declared in the registry. No behaviour change.
- Splitting `apps/coursecraft/src/main.rs` (R8) waits until after the dockable-windows UI overhaul.

## M37 Point text and grouped buttons ✅

Plan by Gemini 4 Neon: `docs/testing/m37-plan.md`; report: `docs/testing/m37-report.md`. Implemented and reviewed by Gemini 4 Neon. From GitHub issues #7 and #8 (part B).

- Point text: a click places a one-line text box that fits its text; wrap, a width drag or Shrink turns it into area text.
- Interactive groups: a group can act as one button with one shared state, one click trigger, one Tab stop, one focus ring and one screen-reader button.
- Released as 0.4.6.

## M38 Ribbon UI (first release in 0.5.0)

PR #6 by LucaFontanot, updated and cleaned up for clean-room by Gemini 4 Neon (`docs/testing/pr6-update-report.md`). Released as 0.5.0; the work below continues.

CourseCraft's tabbed ribbon and dockable panel workspace. Plan and full inventory:
`docs/ui/` (start at `docs/ui/README.md`). Feature-level status and its current counts:
`docs/ui/feature-parity.md` (summary table). Layout and look follow
`DESIGN.md`. Hand checks: `docs/release-checklist.md` § 9.

0. **Foundation** (owner decision 2026-11-23): the new UI is built on `craft-ui` and localized
   with `craft-i18n`, both from `storytold/craft-libs`, pinned to one rev, with DeckCraft's egui
   fork patch. `build.rs` embeds the craft-i18n catalogs when `CRAFT_I18N_DIR` is set (English
   otherwise); `tl!` for every interface string; Preferences › Language. See
   `docs/ui/implementation.md` § 0 and `docs/ui/localization.md`. **Built (2026-11-23):**
   craft-libs `63196e66`, the fork patch, `crates/ui-egui/build.rs`, `crates/ui-egui/src/i18n.rs`
   and the Language picker; the Preferences window is the first one drawn through `tl!`. Still
   open: the before/after look at the web player in a browser.
1. Workspace on `craft-ui` docking and panes with today's panels inside. Ribbon drawn from one
   declarative spec (`crates/ui-egui/src/ribbon/spec.rs`), ribbon widgets ported from DeckCraft
   onto `craft-ui`; Home first, beside the old toolbar. **Ribbon part built (2026-11-23):**
   `crates/ui-egui/src/ribbon/` (`spec.rs`, `widgets.rs`, `mod.rs`), View › Ribbon, Home in both
   variants, the other tabs drawn with a "being built" note. **Docking built (2026-11-23):**
   `crates/ui-egui/src/dock.rs` hosts slides, canvas, timeline and Inspector in a
   `craft_ui::docking` workspace, with Reset Panel Layout. **Saved and on by default
   (2026-11-23):** the arrangement goes to `prefs.json`, View › Panels closes and reopens
   panels, and Preferences › Interface turns the ribbon and docking off.
2. Every main tab (File, Home, Insert, Slides, Design, Transitions, Animations, View, Help) with
   built controls wired and planned unbuilt controls **drawn disabled** with a "Not available yet"
   tooltip (`NotPlanned` placeholders stay in the spec and are hidden from the UI); the shared
   New Slide ▾ menu. **Insert, Slides and View built (2026-11-23)**, with a
   quick access toolbar (Save, Undo, Redo), Ctrl+F1, and groups that shrink to one button when
   the window is narrow. The ribbon replaces the flat toolbar and the menu bar's Insert menu;
   Format, Animate, Slide and Course are dock panels of their own, and the AI controls have
   their own tab. Design, Transitions,
   Animations and Help followed: their buttons open the dialog or inspector that does the work
   until the galleries are wired. Then the File page (from the File tab; the menu bar is no
   longer drawn under the ribbon) and the view tabs row (Course Map, then each opened slide).
   The launch screen is the File page's Start section, and Design, Transitions and Animations
   have their galleries (2026-11-24).
3. Contextual tabs (Drawing, Picture, Button, Audio/Video, Table, Question Tools) and modes (Slide
   Master, Preview); then the menu bar and flat toolbar go, the quick access toolbar arrives.
   **Contextual tabs built (2026-11-24):** `CONTEXT_TABS` in `ribbon/spec.rs` and
   `ribbon/contextual.rs`: each shows for its selection under a coloured caption, opens by itself
   right after the object is inserted, and goes back to Home when deselected; X, Y, Width and
   Height fields, Edit Points, Crop, Replace and Reset Picture, Replace media, Import Captions,
   the table's rows, columns, header row and split, Shuffle Answers. Slide Master mode has its
   tab and strip. Still open: Feedback Layouts, Question form view and the Preview tab strips.
4. File page (the welcome screen restyled: start actions, Recent with thumbnails, Close project).
5. Shell: view tabs for open slides, status bar, right panel (Triggers over Slide Layers), Slide
   Properties in the Course Map, collapsible and undockable panels, Reset Panels, tooltips with
   shortcut and help, complete right-click menus.
6. Dialog front-ends over existing commands: Trigger, Insert Slide / Insert Question, Player
   Properties, Publish.
7. Settings panels (`docs/ui/panels.md`): every ↘ launcher opens a closable dock panel with all
   the settings of its category, in place of modal dialogs. M38 builds the registry, the
   launcher wiring and Grid and Guides; the category panels follow in M39–M43, then
   customization (sections, pinning, workspaces). **Built (2026-11-23):** the registry, every
   launcher opening a panel, saved layouts that survive new panels, and the Text panel (Font ↘,
   Paragraph ↘), which also opens by itself when text editing starts on the canvas.

The milestones after M38 switch the disabled buttons on, one area at a time. Each one moves rows
in `docs/ui/feature-parity.md` to ✅ and flips the matching `NotYet` actions in the ribbon spec.
Order follows what testers ask for; this is the default.

## M39 Text and formatting gaps ✅

Clear formatting, text shadow, change case, highlight colour (new run fields), text direction
(horizontal, 90°, 270°), numbering styles with Start at, paste options (Use Destination Theme,
Keep Source Formatting, Keep Text Only, Paste Special), theme heading and body fonts with the
Create New Theme Fonts dialog, scale % and reset to original size, slide number field, symbol
picker, insert variable reference, focus order dialog. Also issues #11 (trigger rows highlight
the selected object; the Triggers list scrolls only while it is the open tab) and #12 (a focused
layer shows only itself; the eye adds other layers by hand). Plan:
`docs/plans/m39-text-and-formatting.md`; report: `docs/testing/m39-report.md`. Left for later:
stacked text, caps, underline styles, tab stops, columns, a wider symbol set (needs a bundled
symbol font).

## M40 Pictures, buttons and media polish (partly built; pictures and buttons in M83; media in M85)

Built in M83: brightness and contrast, picture styles (designer frames and Classic looks), crop to
shape, zoom picture, recolour photos, reset picture (extended for adjustments, reflection, soft
edges and frames), reflection and soft edges on pictures, change shape, button icons (gallery,
align, colour, remove), and button sets.

Built in M85: audio and video editor beyond trim, captions add/export/delete, compression, video in a
new window, and webcam recording.

Built earlier: callout shapes, export picture/audio/video, On Click pre-filled, and a bundled
open-licence icon set (Insert › Icons, Material Design icons).

Built in M88: reflection and soft edges on shapes, 3D picture effects, button
borders, and selection groups.

## M41 Structure, masters and questions ✅

Start section (model field and runtime rule in `docs/spec/triggers.md`), reset slide
to layout, master Preserve / Title / Insert Placeholder, hide background graphics, feedback layouts,
swipe gestures (editor and player), custom mouse cursor, convert slide to custom question, question
form view, feedback and scoring by choice, media per choice and feedback.

Built:
- Reset slide to layout: `slide.reset_to_master` restores the frame and formatting of slide objects that share a master object's id (content kept) and clears the background override, in one undo step, from Course Map › Reset and the navigator's Reset slide.
- Swipe gestures: `Input::SwipeNext` / `Input::SwipePrevious` follow the Next/Previous rules (blocked with `SwipeDisabled` when off), a course-wide Swipe to navigate switch and per-slide Swipe Previous / Swipe Next settings; the web and native players read a horizontal swipe (at least 50 px, under 0.5 s, mostly horizontal) that does not start on a control.
- Numeric question: `numeric` with accepted answers (equal to, between, greater/less than, not equal to; `question.add_numeric_answer`, `question.update_numeric_answer`, `question.remove_numeric_answer`), a decimal comma accepted, Enter to submit, and LMS `numeric` interactions (`v[:]v` and ranges in SCORM 2004 and xAPI, exact values only in SCORM 1.2).
- Custom mouse cursor: `Slide.cursor` (a built-in kind — pointer, hand, crosshair, text, help, wait, not-allowed or hidden — or a PNG/SVG picture with a hotspot), set or cleared by `slide.update {cursor}` in one undo step; the native player and Preview draw the picture at most 64×64 at the pointer (hand over clickable objects, unless the cursor is Hidden) and the published web player uses a CSS `url()` cursor with a built-in fallback, publishing the picture like other media; Insert › Mouse dialog (built-ins, pick from media or import, clickable hotspot picker) and a Mouse cursor row in Slide Properties.
- Hide background graphics: `hide_master_graphics` on a slide (set by `slide.update {hide_master_graphics}`, one undo step), the Design ribbon and Slide inspector checkboxes (disabled with a reason when the slide has no master), the master's background still applying while its objects and its object triggers leave the slide (slide-level master triggers still play), and PowerPoint `showMasterSp="0"` importing as hiding.
- Start section: `scene.start_slide` (set or cleared by `scene.update {start_slide}`), the player
  landing on it when a scene is entered from outside (jump to scene, Next across the
  boundary, and course start when no course start slide is set;
  Previous always goes to the adjacent slide, and a slide-menu row opens the slide it names),
  the Course Map Start Section ribbon toggle, Set as start slide in the navigator and Course Map
  slide menus, and a start flag on the start slide (and the course start slide) in both.
- Word Bank question (the last graded kind): `word_bank` with a sentence whose blanks are written as the correct word in braces, extra bank words and a reuse option (`question.set_word_bank_text`, `question.insert_word_bank_blank`, `question.update_word_bank_blank`, `question.remove_word_bank_blank`, `question.add_word_bank_distractor`, `question.update_word_bank_distractor`, `question.remove_word_bank_distractor`, `question.set_word_bank_reuse`); the player draws the sentence with inline blanks and the shuffled bank, by drag, click-then-click or keyboard alone, grading every blank exact; LMS reports it as fill-in (SCORM 1.2, SCORM 2004, xAPI), CSV import takes a `word_bank` type, and `.story` word bank questions import as a one-blank word bank.
- Master Preserve, Title and Insert Placeholder: `Slide.preserve` (set by `master.update`, kept by `master.delete_unused`, a lock mark in the masters panel), master `placeholder` objects (text, picture, media, content, title; `master.add_placeholder`, `master.set_title_placeholder` for the Title checkbox) that never draw or play on a slide and are filled per slide by `slide.fill_placeholder` with a same-id object at the placeholder's frame (a title prefilled with the slide title, so Reset slide to layout works on filled placeholders for free); dashed hints on the canvas and in Master View, with picture and video filled through the usual import pickers.
- Feedback layouts: a course-wide hidden slide `Course.feedback_layouts` with one layer per kind (`correct`, `incorrect`, `try_again`), omitted from JSON when absent and never played, listed, published or sent to an LMS; `question.add_feedback_layers`, `question.add_try_again_layer`, `question.insert`, `slide.add_from_layout`, the bank, CSV and outline generators copy the layout (fresh ids, layer triggers re-pointed) and use the built-in default when there is none; commands `feedback_layouts.init`, `feedback_layouts.reset` and `feedback_layouts.apply` (replaces that layer of every existing question, one undo step, returns the count); the Feedback Layouts view (a Master View mode) from Slides, View and Question Tools, with its own contextual tab (Reset Layout, Apply to Existing Questions asking first with the count, Close).
- Question form view and scoring by choice: Form View | Slide View (session setting) replacing the canvas with a form (question text, choices grid with Correct, Choice text, Feedback layer and Points, feedback-and-branching grid with Feedback text, Go to and Points, Display and Scoring settings) and Question Tools › Design Feedback, Results Slide, Score and Attempts wired; scoring by choice already ran in the runtime, results slide and LMS, so the gap closed was authoring (`Question::set_scoring` prices the correct choices when switching to per-answer, warnings for a question worth 0), with simulate tests for negative points, the clamp and `max_points()`. No new engine command: feedback text is `text.set`, Go to is a `jump_to_slide` trigger on the layer. Media per choice and feedback stays open.
- Media per choice, question and feedback: `Choice.picture` (`{src, alt}`, omitted when unset; multiple choice, multiple response, true/false and likert; validated as a safe image path and a bounded alt) set by `question.set_choice_picture` (one undo step), drawn by the renderer inside the generated answer row (beside the text, or alone for a picture-only answer; not for an answer drawn by an object) with the row still the one hit, focus stop and access node, which reads the alt text; the picture is a `MediaRole::ChoicePicture` reference (media list, save pruning, clipboard media, web prefetch, publish packaging). The question form adds a Picture column, an Insert › Media ▾ / Audio ▾ row for the question slide and a Media cell per feedback row, all through `object.add`, `object.update`, `object.delete` and the existing import-image and audio flows (`question_media.rs`). `.story` import of answer pictures is left out: the `.story` notes in `docs/formats/story/` do not describe that data.
- Convert slide to custom question: `question.convert_slide` turns a normal slide's own objects into pick one, pick many, drag and drop, hotspot, text entry or custom question without moving or restyling them (one undo step; Correct and Incorrect feedback layers from the course feedback layouts and a Submit button by default), from the Insert › Slide › Convert to Custom Question dialog. Answers are text or button objects (the kinds `Choice.object` accepts); a text entry question is a custom question graded by the input's variable.

## M42 Animation and timeline depth ✅

Plan: `docs/testing/m42-plan.md`. The effects themselves (full entrance/exit gallery, emphasis,
animation painter, sequence by paragraph, transition effects) moved to M46. Here, editor work
only: timeline Stop, Fit to longest, Reset timing, align to playhead or cue point, the Timing
dialog and a complete right-click menu; a Path Options button in the ribbon; Course Map zoom and
fit, collapsible scene cards and branch lines between scenes; the Animation and Transition
settings panels. (C already adds a cue point while playing.)

- Camera zoom is left out (owner decision, 2026-12-09): Zoom Picture, video in a new window, the
  Grow effect with motion paths, and layers already cover enlarging content, and a camera layer
  under hit-testing, focus and captions costs more than it gives. The ribbon keeps it drawn
  disabled, with no milestone.

Built (2026-12-09), editor only, no runtime change and no new engine command:
- Timeline Stop (back to where Play started), the Timing dialog (start, duration, until end or
  always, in one undo step), Fit to Longest, Reset Timing, Align to Playhead and to a cue point,
  and a complete right-click menu with the empty track menu.
- Animations › Path Options ▾ with the four checked rows (Relative, Orient to Path, Reverse, Play
  Back to Start).
- Course Map zoom (buttons, Ctrl/⌘ wheel, pinch), Fit, collapsible scene cards, Collapse All and
  Expand All, and lines between scene cards (editor state, never in `course.json`).
- Animation and Transition settings panels with their ↘ launchers. Per-layer transitions are left
  out. Report: `docs/testing/m42-report.md`.

## M43 Preview and AI ribbon ✅

Plan: `docs/testing/m43-plan.md`; report: `docs/testing/m43-report.md`. Preview device sizes and orientations, Replay scopes, Edit
Slide, LRS beside an LMS, editable player text labels, save and import player settings, and the
AI group through the user's own agent or API endpoint: Insert Text, Edit Text, Summary, Quiz,
Question and a dockable AI panel. Inspect (variables and trigger log) was done in M51.

- **Built:**
  - **Preview device sizes, Replay scopes, and Edit Slide:** Desktop, Tablet (landscape/portrait) and Phone (landscape/portrait) presets with Rotate, remembered in preferences; responsive player layout with phone classic fallback; Replay ▾ (Slide, Scene, Course keeping subset scope); and Edit Slide jumping straight to the previewed slide.
  - **Player text labels:** `course.set_strings` for editing `CHROME_STRINGS` overrides, validation warnings when a `{name}` placeholder is dropped, and a searchable Course settings › Text labels tab with Reset and live sample preview.
  - **Save Player… / Import Player…:** `.ccplayer.json` preset export and import (`course.export_player`, `course.import_player`, CLI `player export` / `player import`), desktop and web UI, skipped-item report for missing media or variables, applied in one undo step.
  - **External LRS reporting alongside LMS:** optional `ExternalLrsSettings` (`course.set_publish_settings {external_lrs}`) for SCORM 1.2, SCORM 2004 and Web packages (statements only: launched, progressed, answered, completed/passed/failed, terminated; Basic auth; non-blocking queue with backoff; omitted for cmi5, xAPI and LTI; clear credential notice in the Publish dialog).
  - **AI Write, Assess, and AI panel:** Insert Text, Edit Text (preserving paragraph styles), and Summary slide (`ai_write.rs`); Quiz (scene + wired Results slide) and single Question slide (`ai_assess.rs`); and the dockable AI panel (`ai_panel.rs`, `Panel::Ai`) with session-capped history, slide/selection context toggle, Stop/Clear, Copy, and Insert as Text Box (one undo step), with desktop-only CLI agent sources drawn disabled on web.
- Publish quality **built (2026-11-30)**: Course settings › General › Output quality has presets
  (Original, High, Standard, Light, Custom), a package size estimate, and codec, quality and size
  knobs for pictures, video and audio (`course.set_publish_settings {output}`).
- Left out (owner decision, 2026-12-09): AI image, sound effect and music generation. The
  controls stay drawn disabled (`"Not available yet: AI media generation"`), with no milestone;
  agents such as Codex, Antigravity or Claude Code with a media connector can make the files,
  which Insert › Picture or Audio then adds.

## M44 LMS tracking options ✅

Plan by Gemini 4 Neon: `docs/testing/m44-plan.md`; report: `docs/testing/m44-report.md`. Implemented by Gemini 4 Hydrogen, reviewed step by step by Gemini 4 Neon. From GitHub issue #9.

- Tracking by slides viewed (all or at least N), by quiz result, or both, alongside completion triggers; set in Course Settings, Publish and the Course panel, and by `course.set_tracking`.
- cmi5 `moveOn` and SCORM mastery score follow the tracking choice; reported status never goes down.
- SCORM 1.2 gains Automatic (completion stays) beside the default Automatic (quiz result wins).
- Released as 0.5.1 with the quiz choices layout fix and live text box resizing.

## M45 Quick wins ✅

Plan: `docs/testing/m45-plan.md`; report: `docs/testing/m45-report.md`. Briefs and step reviews by Gemini 4 Neon, implemented by Gemini 4 Hydrogen. From the everyday-user research and owner feedback.

- Caption opens the callout shapes; web player loading indicator; spell check follows the course language.
- `.ccraft` file association on Windows and Linux; Intel Mac dmg built by the release workflow.
- The Fill toggle restores the previous colour; trimming an audio bar on the timeline stops the audio at the bar end.
- Released as 0.5.2 with the media read errors, `course.json` media folder and Theme font picker fixes.

## M46 Animation system ✅

Plan: `docs/plans/m46-animation-system.md`. One effect registry that the player, renderer,
editor, validator, CLI and MCP all read; more effects with icons for each effect and option; a
rebuilt Animations panel; live preview on the canvas.

- Phase 1 (registry, no visible change) **built (2026-11-25)**: `coursecraft-course::effects`
  (`EFFECTS`, `EffectDef`, `effect_def`), `AnimEffect` is a registry id plus typed options (same
  JSON), `coursecraft-logic::effects` (one sample function per id, tests that the two tables
  match), the ribbon galleries and the Animate inspector list effects from the registry, the
  `animation.effects` command, and `object.set_animation` refuses unknown effects and options.
  Unknown ids in a file warn and play as Fade.
- Phase 2 (renderer) **built (2026-11-25)**: animation samples carry x/y scale, rotation, tint
  and shaped masks (convex polygons). The renderer applies them in one mesh pass
  (`coursecraft-render` `mesh_post`: scale, turn, flip, Sutherland–Hodgman clip, tint) on the
  player, the editor's timeline preview and offscreen renders; scaled text shrinks instead of
  rewrapping. Pixel tests cover each part, and every effect ends pixel-identical to its resting
  object. No effect uses the new parts yet.
- Phase 3 (effect pack 1) **built (2026-11-25)**: 25 effects (Appear, Fade, Grow, Fly, Float,
  Split, Wipe, Shape, Wheel, Random bars, Zoom, Dissolve, Blinds, Peek, Expand, Rise up, Spin,
  Spin & grow, Grow & turn, Checkerboard, Strips, Flip, Swivel, Bounce, Pop), each also an exit.
  Directions gain the four corners. New options: shape, in/out, spokes, orientation. The Animate
  inspector shows every option the effect takes, and PowerPoint import maps the matching presets
  instead of falling back to Fade.
- Phase 4 (icons) **built (2026-11-26)**: every gallery tile draws its effect by running the
  effect's own sample function on a small card (a ghost trail for movement, the mask for
  reveals), green for entrances and red for exits, playing in a loop on hover. Effect Options ▾
  of the Entrance and Exit galleries is built from the registry: a compass of arrows for
  directions and rows with Phosphor icons for shape, in/out, spokes and orientation.
- Phase 5 (Animations panel and canvas preview) **built (2026-11-26)**: the Animate inspector's
  Entrance and Exit cards (effect picker with drawn icons, search, Recent and category headers;
  icon buttons per option; Duration in seconds; Easing as curves; ▶ Preview; Remove) and a live
  preview on the canvas through the player's sampler: once on ▶ or a pick, looping while an effect
  tile is hovered in the ribbon or the picker, stopped by a click on the slide or a new selection.
  Auto-preview turns the automatic previews off.
- Phase 6 (emphasis and Animation Painter) **built (2026-11-26)**: `Object.emphasis` (12 effects:
  Pulse, Grow and shrink, Teeter, Spin, Shake, Heartbeat, Jump, Blink, Transparency, Darken, Lighten,
  Colour pulse) with start, duration and repeat, layered over the entrance or exit at runtime;
  `object.add_emphasis`, `object.set_emphasis`, `object.remove_emphasis` and
  `object.copy_animation`; the Emphasis gallery in the ribbon, the Emphasis card in the Animate
  inspector, amber, green and red strips on timeline bars, and the Animation Painter.
- Phase 7 (sequence and easings) **built (2026-11-26)**: entrances and exits play as one, by
  paragraph or by letter (`Animation.sequence`) inside their duration; the renderer splits the
  text into parts that keep its layout. New easings: Overshoot, Bounce, Elastic. Sequence in
  Effect Options and the Animate cards; the easing picker shows all seven as curves.
- Phase 8 (transitions pack) **built (2026-11-26)**: 15 slide transitions (Fade, Fade through
  black, Push, Cover, Uncover, Reveal, Wipe, Split, Zoom, Shape, Clock, Dissolve, Random bars,
  Blinds, Checkerboard) from a registry; mask transitions reuse the entrance effects' masks on the
  whole slide; the player draws each slide through one mesh pass (offset, opacity, scale, mask).
  The gallery draws every transition; Effect Options and the Slide inspector show its options
  with icons; Apply To All was already there.
- Emphasis trigger action **built (2026-12-04)**: `emphasize {object, emphasis}` plays an
  emphasis when a trigger runs, in the trigger editor and imported from `.story` (Emphasize);
  spotlight holes follow it.
- Next: the follow-ups listed in the plan (by word, PowerPoint emphasis and build import, 3-D
  transitions).

## M69 Open review items ✅

Plan: `docs/testing/m69-plan.md`; report for S10–S12: `docs/testing/m69-report-a.md`.

- Built: the open items from the 0.8.1 and 0.8.2 reviews (steps S1–S12, S14, and S15 reduced to a
  blocking "Saving…" window).
- Built since: S13, autosave of the web editor in the browser's storage (`web_autosave.rs`).
- Dropped: S16 (picture decode off the UI thread), after measuring: 0.16 to 0.23 s for 12 MP, once.
- Deferred: S17 (clipped web overlays), P9 (autosave clone) and item 45 (web player access-tree cache).

## M70 Owner feedback, 2026-12-03 (fixes built; bullets and numbering in M83)

Merged from PR #24, whose commits and plan still say M69 (both were written before M69 above
landed).

Design: `docs/superpowers/specs/2026-12-03-m69-feedback-fixes-design.md`; plan:
`docs/superpowers/plans/2026-12-03-m69-feedback-fixes.md`.

- Built: the web player never replays a finished sound under another slide's object with the
  same id; shadow blur feathers the edge (rectangles and convex shapes as one feathered fill,
  concave shapes and text as spread copies); vector bullets centre on the text's x-height; motion
  path point X/Y fields commit; clicking the timeline during playback seeks; shortcuts work from
  the floating timeline window; Preferences ▸ Interface ▸ Text size unit (points by default,
  display only, the model stays in slide px).
- Built later in M83: bullets and numbering (`docs/superpowers/specs/2026-12-03-bullets-and-numbering-design.md`).
- Hand check still due: the floating timeline window's shortcuts on a second screen (not
  reachable from the test harness).

## M75 Spotlight ✅

Design: `docs/superpowers/specs/2026-12-03-spotlight-design.md`. A veil over the slide with holes
cut where chosen objects or groups are, to draw the learner's eye. Example: `examples/spotlight/`.

- **Built (2026-12-04)**: the `spotlight` object kind (`targets`, `hole`, `shape`, `adjust`, `veil`,
  `opacity`, `padding`; `docs/spec/course-model.md`) with its validation; the entrance and exit
  effects Appear, Fade, Grow and Shrink (`SPOTLIGHT_EFFECTS`); one rest sampler in
  `coursecraft-logic`; veil rendering in `coursecraft-render`; the engine commands; the Insert
  button and canvas handling; the Spotlight Tools contextual tab.
- Follow-ups, built: loop preview on the canvas when hovering a gallery tile; a None tile in the
  gallery; a flipped shape hole turns the right way inside a rotating group.
- Follow-ups, open: soft edges; click blocking under the veil; PowerPoint and `.story` import.

## M80 Import SCORM packages ✅ built

Design: `docs/superpowers/specs/2026-12-05-m75-scorm-import-design.md`; plan:
`docs/superpowers/plans/2026-12-05-m75-scorm-import.md`.

Bring old SCORM 1.2 and 2004 packages (`.zip`) into CourseCraft and keep editing them. From the
SCORMCraft comparison of 2026-12-05: their importer is the reference for the capability; ours is
written for our model and our layers, and their code (MIT) is reused only with its notice.

- **Our own packages come back exactly.** A package CourseCraft published carries `course.json`
  and `media/`; importing it restores the course and its files, with no conversion.
- **Structure**: the manifest's organization becomes scenes and slides, in order; the mastery
  score becomes the quiz pass mark.
- **Static pages become real slides**: headings, paragraphs, lists, tables, pictures, audio and
  video from an allow-list of tags; long pages split over several slides.
- **Interactive pages keep working**: the SCO's folder goes in as a `web` object with a folder
  source, behind a small page that answers the SCORM API locally, so the page never reaches the
  real LMS and still finds an API.
- **Quiz items (IMS QTI 1.2 and 2.x)** become question slides: multiple choice, multiple
  response, true/false, fill-in and matching; an item with no recoverable answer is reported,
  not guessed.
- **Packages published from Storyline**: their media are kept and the report says to import the
  `.story` file instead.
- Everything else (Flash, PDF, unknown files) is kept as media, with a slide that says so.
- Where: File › Import › SCORM Package…, drag and drop of a SCORM `.zip`, and
  `coursecraft-cli import-scorm` (agents use the CLI, as for the other importers).
- Hostile input: the zip, the manifest, every page and every QTI file are bounded (sizes, counts,
  depth, expansion ratio, a work budget), as the other importers are.
- Built: crate `coursecraft-scorm-import` (L3), `coursecraft-cli import-scorm`, File › Import ›
  SCORM Package…, File › Open and drag and drop of a SCORM `.zip`, and the web build. Contract:
  `docs/formats/scorm/importer.md`.
- Checked 2026-12-05: the published hello-course round trip (`publish --standard scorm2004`, then
  `import-scorm`) reports "Restored: 4 slide(s), 1 scene(s), 0 media file(s). SCORM 2004."
- Left: a hand check with a real third-party package (open it in the desktop app and preview it
  in the browser build).

## M81 Interactive slide masters ✅

Design: `docs/superpowers/specs/2026-12-05-interactive-masters-design.md`; plan:
`docs/superpowers/plans/2026-12-05-interactive-masters.md`.

- Built: a slide master may carry triggers, object states, interactive groups, media, buttons,
  markers and inputs; they play on every slide that uses it (`docs/spec/triggers.md` § Slide
  masters).
- Hosts play `Course::for_play()`: master triggers go first in each using slide's base triggers
  and playing master objects move onto the slide; every `Player` refuses an unresolved course and
  re-validates the resolved one. A course with nothing to resolve plays byte-identically.
- Validation: master triggers are checked against the master; cue-point `timeline_reaches`,
  `choice_selected` and `submit` are not allowed on a master; a master video cue must fit each
  using slide's timeline. A valid course always resolves to a valid course.
- Ids: a master id that a using slide also has is renamed at play (`{id}_m`…); new ids from the
  engine avoid the master link.
- Editor: Master view edits master triggers and states (no layer actions in the master trigger
  form); the preview "Why?" link maps a master trigger back to the master.
- Storyline import keeps master and layout triggers and interactive objects on the master; a
  scene-relative jump (next/previous scene) is converted per slide, with its button and the
  button's whole group, within a copy budget.
- Hand check (2026-12-05): a sample course with 10 scenes imports 243 slides, validates with
  0 errors and simulates (the player accepts the resolved course).

## M82 .story quick gaps and open fonts ✅ built

Design: `docs/superpowers/specs/2026-12-05-m77-story-gaps-open-fonts-design.md`; plan:
`docs/superpowers/plans/2026-12-05-m77-story-gaps-open-fonts.md`.

From the SCORMCraft comparison of 2026-12-05: the `.story` gaps that are cheap now, with the
model and runtime features they need, and open-licence fonts for imported courses.

- **Curved motion paths**: Bézier segments, orient to the path, reverse and play back to start, in
  the model, the runtime (`triggers.md`), the canvas and the Animate panel. `.story` `customPath`,
  `turnPath` and circle `shapePath` import; PowerPoint curves stay curves. Arcs stay reported
  until a sample pins their geometry.
- **Restart course**: a trigger action (progress, variables, question results and suspend data
  start again; no confirmation option yet); `.story` `restartProject` maps to it.
- **Slide backgrounds**: a gradient or picture fill under everything, on slides and masters;
  PowerPoint and `.story` gradient backgrounds import into it.
- **`.story` objects**: every gradient stop and the angle, picture crop and mirroring, oval
  hotspots (`clkAreaOval`) as clear ellipses that take clicks.
- **Captions**: the editor also takes SRT files (converted to WebVTT); `.story` caption files link
  to their audio, text-to-speech and video.
- **Open fonts**: crate `coursecraft-open-fonts` (L2) ships nine OFL families from the
  `google/fonts` repository (Lato, Montserrat, Poppins, Nunito, Raleway, Merriweather, Source
  Sans 3, Carlito, Gelasio) and Liberation Sans, Serif and Mono from the official 2.1.5 release,
  about 14.7 MB of static TTF, in the desktop app and the CLI only (not the web build). After a
  `.story` or `.pptx` import, each font the course uses that is neither in the course nor
  installed gets its open family, or the closest one, under the name the author chose; the report
  says which fonts stood in and which have nothing. Licences go with the files and in
  `ATTRIBUTION.md`. Open Sans and Roboto are not shipped: their only static files in the
  repository are Apache 2.0, so Segoe UI, Tahoma, Verdana, Trebuchet MS and Articulate stand in
  with Source Sans 3 (the files are Source Sans Pro 2.045).
- Taken from the parity milestones: M56 (every gradient stop and angle, picture crop and
  mirroring, gradient slide backgrounds, oval hotspots, captions linked to their media), M57
  (restart course, without its confirmation option), M59 (Bézier segments, orient, reverse,
  auto-reverse and the `.story` `customPath`, `turnPath` and circle `shapePath` import; `arcPath`
  stays there), M62 (caption files read as WebVTT or SRT, with its trimming rules), M63 (open fonts for imports).
- Built: model and runtime (`MotionPath` controls, `orient`, `reverse`, `auto_reverse`; the
  `restart_course` action; `background_fill` on slides and masters), the renderer, the Animate panel, the `.story` importer (gradients, backgrounds, crop and flips, `clkAreaOval`,
  motion paths, `restartProject`, captions linked to audio, text-to-speech and video), the PowerPoint
  importer (curves, gradient backgrounds), SRT caption import, and the open fonts. Contracts:
  `docs/spec/triggers.md`, `docs/spec/course-model.md`, `docs/formats/story/importer.md`.
- Checked 2026-12-05: `cargo xtask story-import --compare` on the 33-project private corpus
  against the pre-M82 baseline: 23 projects differ, 549 changed JSON paths, all in the areas this
  milestone set out to change (fill styles and fills, crops, motion paths and their path triggers,
  restart actions, hotspot objects, caption links and the media they add, report notes).
- Left: `arcPath`, other `shapePath` shapes, rotated paths, lightbox actions and YouTube or Vimeo
  videos (no sample) stay reported; gradient outlines (M60); no gradient editor control for slide
  backgrounds yet (the fill is set through commands and imports); no confirmation option on
  restart course; no Open Sans or Roboto (an OFL static source is needed); hand check of the open fonts in a built desktop release.

## M83 Pictures, buttons, and bullets and numbering ✅

Plan: `docs/testing/m83-plan.md`; report: `docs/testing/m83-report.md`; picture styles design:
`docs/superpowers/specs/2026-12-08-picture-styles-design.md`; bullets design:
`docs/superpowers/specs/2026-12-03-bullets-and-numbering-design.md`.

Built the M40 pictures and buttons items (except the media items and 3D effects) and the M70
bullets and numbering design:

- **Picture adjustments, effects, and shapes (tracks A1–A2)**: `Image.adjust` (brightness,
  contrast, recolour: greyscale, sepia, faded, duotone) with cached CPU pixel pass; `Image.reflection`
  and `Image.soft_edge` with feathered edge rendering; `image.set_style` command; Picture Tools ›
  Brightness, Contrast, Recolour, Picture Shape, Picture Border, Picture Effects, Reset Picture,
  and Format inspector sliders; Shape Format › Change Shape (`shape.change_kind`).
- **Designer frames and Picture Styles gallery (track A3)**: `Image.frame` (`PictureFrame` with
  18 `FrameKind`s) and `frame_content_rect()` used by rendering, crop mode, hit-testing, focus
  ring, and alt-text placeholders; Picture Styles gallery with Designer and Classic rows, frame
  colour, accent colour, thickness, and hover preview; soft-edge jaggies fix and six frame look
  fixes.
- **PowerPoint picture import (track A4)**: `a:blip` adjustments (`lum`, `grayscl`, `duotone`),
  `a:effectLst` (`softEdge`, `reflection`, `glow`, `outerShdw`), picture `prstGeom` shapes, `ln`
  outlines, and a single import report row for `scene3d`/`sp3d`.
- **Bullets and numbering (track B)**: `Paragraph` model extensions (`bullet_scale`, symbol-font
  and icon bullets, `margin_left`, `indent`, 16 `number_scheme`s, `start_at`); bundled Unicode
  symbol font (Noto Sans Symbols 2, OFL) with symbol table and glyph test; `text.set_paragraphs`;
  Bullets ▾ gallery, Bullets and Numbering dialog, symbol and icon bullet pickers, live bullets
  while editing, and PowerPoint `buFont`/`buSzPct`/`marL`/`indent`/`buAutoNum` import.
- **Zoom picture, button icons, button sets (track C)**: `Image.zoomable` with player overlay
  (90 % of stage, dimmed backdrop, Escape/close button, focus trap, dialog announcement) and
  Picture Tools › Zoom Picture toggle; `Button.icon` (`button.set_icon`, icon picker button mode,
  Button Tools › Button Icons; icon follows label colour unless set, and states do not restyle it);
  `Object.button_set` radio behaviour in `coursecraft-logic` and Format inspector.
- **Left out on purpose**: M40 media items (audio/video editor beyond trim, compression, video in a
  new window, webcam), 3D picture effects, `.story` bullet mapping (waits for a sample), and
  state overrides on button icons or the new M83 picture style fields (`adjust`, `reflection`,
  `soft_edge`, `frame`).

## M84 Rebuild slides from published Storyline packages ✅

Plan: `docs/testing/m84-plan.md`; report: `docs/testing/m84-report.md`; PR #31 design:
`docs/superpowers/specs/2026-12-07-m84-storyline-published-import-design.md`; PR #31 plan:
`docs/superpowers/plans/2026-12-07-m84-storyline-published-import.md`; check report:
`docs/testing/m84-pr31-report.md`.

Merged `m83a3` (designer frames and PowerPoint picture import) and PR #31 by Luca into `m84` for
the 0.9.1 release (thanks to Luca):

A SCORM package published from Storyline is often the only copy of a course once the
`.story` project is lost ("lo scorm import serve se qualcuno ha perso il sorgente", owner,
2026-12-07). Since M80 the SCORM importer only kept such a package's media. The package keeps the
whole course as structured data, so the importer now rebuilds the slides from it. SCORMCraft lists
the same rebuild as an idea without a release.

- **Format notes first** (clean-room, from the owner's own packages, never the player):
  `docs/formats/storyline-published/` with the package layout, a field catalog with confidence
  marks, and a generated census (`cargo xtask published-schema`).
- **Decoder and detection**: the data files are decoded under size and nesting limits; the
  rebuild runs inside `import_scorm` when the package is Storyline output and its data decodes,
  and falls back to the M80 behaviour (with a note saying why) otherwise.
- **Course skeleton**: scenes, slides, titles, size, layers, transitions, backgrounds, variables
  and the pass mark.
- **Objects and media**: plain vector shapes as `path` objects, other drawings as sanitized SVG
  pictures, pictures, video, audio with WebVTT captions, groups, interactive groups, scrolling
  panels, and rich text (fonts read as points, publish suffixes removed, variable references).
- **Timeline, states and animations**: start and end times, entrance and exit effects read from
  what the animation changes, built-in and custom states.
- **Triggers**: events, actions, conditions and action groups mapped to ours, within condition
  and trigger budgets; Storyline's generated machinery is left out and counted.
- **Questions**: questions on their slides (choices drawn as objects become `freeform` graded by
  object states, with radio and Submit triggers), drag and drop, matching, feedback layers,
  attempts, points, question banks and random draws, practice and survey questions.
- **Other PR #31 fixes**: timeline cursor scrubbing/playback fixes, motion path runtime fixes,
  and `.story` audio import fix.
- Built: module `published` of `coursecraft-scorm-import`, the census in `xtask`, the corpus test
  `crates/scorm-import/tests/published_corpus.rs` (ignored; `COURSECRAFT_PUBLISHED_SAMPLES`).
  Contract: `docs/formats/scorm/importer.md` › Packages published from Storyline.
- Checked 2026-12-07 (`docs/testing/m84-pr31-report.md`): both owner packages rebuild (not the
  fallback) and validate with 0 errors; slide, scene, layer and question counts equal the `.story`
  import of the matching source (for one package, an older version of the source). The check
  found and fixed three text defects (embedded-face font names, variable references, doubled
  paragraph breaks).
- Left out / follow-ups:
  - choices linked to objects in the model (`Choice.object`), so choice questions keep their kind
    and report the chosen answer to the LMS;
  - dragging interactive groups (drag cards that are groups fall back to a matching list);
  - answer review of object states (review marks stay hidden);
  - per-choice feedback on object choices, the player's Next, Previous and Submit buttons, motion
    paths, tables, letter spacing, shuffled choice order;
  - the open questions in `docs/formats/storyline-published/README.md`, which need new samples.

## M87 Tester feedback, 2026-12-09 ✅

Plan: `docs/testing/m87-plan.md`; report: `docs/testing/m87-report.md`. From Discord feedback by
yudark.

- **Built:**
  - **YouTube and Vimeo embeds play in the published player (S1):** the player's web-object iframes send a referrer to the exact video hosts (YouTube refuses an embed without one, error 153), and a course opened from disk shows a thumbnail card with a "Watch on YouTube" or "Watch on Vimeo" link. The card text is three player strings, editable under Course settings › Text labels.
  - **Scale in object states (S2):** `StateDef.scale` (10 to 500 %), set in the States tab, applied to the object and its state extras about the centre, with text following; hit-testing uses the scaled frame, and a shrinking hover keeps its hold.
  - **Smooth state changes (S3):** `Object.state_transition_ms` (Instant, 0.1, 0.2, 0.3, 0.5 s in the States tab), with `coursecraft_logic::state_tween::StateTweens` easing scale, rotation, opacity and flat fill colour (ease-out cubic, interruptions continue from the current look, instant under reduced motion).
- **Waiting for a sample file:** the `.story` slide size report from SirWeasel; a `.story` state size to `scale` mapping was left out.

## M88 Open pieces of M38, M40 and M41 ✅

Plan: `docs/testing/m88-plan.md`. Slide layouts inside masters (M41); close project, the scene
combo with mouse-wheel switching and slide-flow arrows (M38); reflection and soft edges on shapes,
3-D effects, button borders, the button states check and selection groups (M40); caption style
with a learner caption size menu (tester request). Reports: `docs/testing/m88-t1-report.md` to
`m88-t7-report.md`; Neon's milestone review `docs/testing/m88-neon-findings.md` (24 findings) and
the fixes `m88-fixa-report.md`, `m88-fixb-report.md`. Left open: bevel clipping on acute shapes,
default angles for PowerPoint preset-only 3-D cameras.

## M89 Trust fixes from the external review ✅

Plan: `docs/testing/m89-plan.md`. Learner tracking reliability (SCORM 1.2 mastery score, silent
tracking loss, media failures, session end, finished status, player load errors), author data safety
(autosave of inline text, reference cleanup and id reuse, damaged prefs, atomic CLI imports, snapshot
pruning), and security and limits (control write roots, scoped agent MCP config, trigger action cap,
preview Host check). Ships with M88. Reports: `docs/testing/m89-t1-report.md` … `m89-t3-report.md`,
`m89-neon-findings.md` (10 findings, all fixed: `m89-fix-report.md`). Left: Windows `control.json`
owner-only ACL (needs unsafe code; documented); object and layer ids are not retired.

## M90 Faster and finished ✅

Plan: `docs/testing/m90-plan.md`; report: `docs/testing/m90-report.md`. Performance from an outside optimization report (MP4 export that
reuses video decoding and one renderer, intersection triggers that check only watched pairs, a web
player that streams media and stops redrawing while it downloads, no editor drawn behind the
preview, quieter spinners, validation off the hot path), with a benchmark set so every claim has a
number; and the everyday editor controls left over from M38 (trigger dialog, Insert Slide and
Question dialog, Publish and Player Properties dialogs, tooltips, status bar, right-click menus,
collapsing panels, Quick Access customize). Media imports stay at 512 MiB per file. Released in 0.12.0 with M90b (tester feedback from Prism and yudark: masters and layouts update their slides, placeholder prompts, caption button order and box) and M90c (feedback from Aurelie: live drag values, status bar Preview buttons, Slide size dialog). Reports: `docs/testing/m90-report.md`, `m90b-report.md`, `m90c-report.md`.

## M91 Common gaps ✅ (done, pending release)

Plan: `docs/testing/m91-plan.md`; report: `docs/testing/m91-report.md` (task reports `m91-t1-report.md`–`m91-t5-report.md`). Built by the Neon kit on branch `m91` (14 steps, all gates and perf green; pending owner verification and release). Five tasks: a Hotspot object anyone can draw (rectangle, oval, freeform) and give triggers to with real-shape hit-testing and keyboard/DOM-mirror access; audio and video fades plus audio loop across preview, desktop and web players; the remaining settings panels (Media, Table, Accessibility with WCAG AA contrast check, Slide Properties, Theme, Course and Player, Shape Style for buttons and pictures, and the Triggers, Variables, States and Question launchers); display-only text caps, 6 underline styles with colour, tab stops with inline Tab key, 1–3 columns and PowerPoint import; and a Variables table that fits narrow panels with a `"⋯"` overflow menu.

## M92 The controls M91 left disabled ✅ (done, pending release)

Plan: `docs/testing/m92-plan.md`; report: `docs/testing/m92-report.md` (task reports `m92-t1-report.md`–`m92-t4-report.md`). Owner decision (2026-12-14): build the six controls M91 left disabled, then release M91 + M92 together as 0.13.0. Built by the Neon kit on branch `m92` (10 steps, all gates and perf green; pending owner verification, clean web player rebuild on `main`, and release). Four tasks: the ribbon Volume split buttons for video and audio; per-picture compression at publish; table style options (total row, first column, last column, banded columns) with contrast check and PowerPoint import; and per-video player controls (play/pause, seek, time, mute; none, on hover or always) in preview, desktop and web players.

M92b ✅ (done, pending release — bug fix shipped with M92; plan `docs/testing/m92b-plan.md`, report `docs/testing/m92b-report.md`): built by the Neon kit on branch `m92b` (5 steps, all gates, web player build and perf green; pending owner verification and release). Motion paths no longer drift when started again (default: start from the path's original spot and stay at the end; "Start over" option; legacy "continue" kept but hidden) and a new "Move back to start" trigger action. Reported by yudark.

## M93 States editing ✅

Plan: `docs/testing/m93-plan.md`; report: `docs/testing/m93-report.md`. From GitHub #41 (nexariusol): new buttons come with their states, Edit state works on every state and switches between them directly, a Dim other objects switch, and a state can move and resize its object. Released in 0.14.0.

## M94 Trigger and shortcut ergonomics ✅

Plan: `docs/testing/m94-plan.md`; report: `docs/testing/m94-report.md`. Paste triggers onto the selected objects, hover changes that restore when the pointer leaves, double-click and click-outside events, and Ctrl+T / Ctrl+J to insert a text box or a picture. Released in 0.15.0.

## M95 Triggers and Layers panel productivity ✅

Plan: `docs/testing/m95-plan.md`; report: `docs/testing/m95-report.md`. Select, reorder and edit triggers in the list, group them by event, copy layers between slides, change several layers at once, and hide single base-slide objects while a layer shows. Released in 0.15.0.

## M96 State and group polish ✅

Plan: `docs/testing/m96-plan.md`; report: `docs/testing/m96-report.md`. Hover a state card to preview it, add states from pictures, the automatic Drag over state, Auto badges, and Regroup. Released in 0.14.0.

## M97 Dialog layers and slider handle size ✅

Plan: `docs/testing/m97-plan.md`; report: `docs/testing/m97-report.md`. A slide layer can open as a modal dialog with focus kept inside and screen-reader support, and a slider's handle size can be set. Released in 0.14.0.

## M98 Fixes from the 0.15.0 break-it hunt ✅

All 40 findings in `docs/bug-hunt/2026-12-16-break-it-0.15.0.md` (2 high, 22 medium, 16 low), each with a regression test. Released in 0.15.1 with GitHub #46 and #47.

## M99 Smooth edges on rotated pictures ✅ (pending release)

GitHub #48 (nexariusol): the renderer feathers the slanted outline of rotated pictures and video frames by about one pixel, on the canvas, in Preview, in published courses and in thumbnails.

## M100 Tester requests: cues, bullets, fonts, theme colours, markers ✅

Plan: `docs/testing/m100-plan.md`; report: `docs/testing/m100-report.md`. Built on branch `m100` (31 steps `s1`–`s17e`, all gates, web player builds and perf green; released in 0.16.0). Covers GitHub #49 to #55 (nexariusol: adding a cue keeps timeline playback running; each bullet of a by-paragraph entrance gets its own start time on the timeline; installed font weights are all found and listed in the font list and the theme fonts; more theme colour slots and session visited links; marker label width and side; slide titles synced from the title placeholder; and question theme fonts, layout fitting, per-slide placeholder removal, designed feedback cards and built-in answer row states), Discord feedback (Noe and yudark: smooth large curves, expanded context menus with Save as Picture, Replace with Picture, Insert Picture, Edit Text, Change Shape and Default Shape, and an off-slide canvas work area with reachable-object notes), owner and player-review fixes (player chrome and foreground slide content clipped above web videos and web objects, persistent playback speed across slides, and five media-playback bugs), and five documented limitations removed (motion-path wake scheduling without a seek bar, rotated/flipped published web objects and videos, SVG font resolution and publish embedding, Lottie exact masks/track mattes/embedded raster images, and sandboxed desktop `run_javascript` via `boa_engine`).

## M101 Editor fixes and word-timed narration ✅

CourseCraft fixes selection, Question Form View and font controls (#56–#59) and adds offline transcription, Timeline word controls, narration sync, captions and Kokoro word times. Released in 0.17.0. See the [M101 report](testing/m101-report.md).

## M102 Beginner-tutorial fixes ✅

Plan: `docs/testing/m102-plan.md`; report: `docs/testing/m102-report.md`. Five steps cover eight of the nine fixes found in beginner tutorials (the ninth, a Continue button on feedback, was already done in M100): picture styles on several pictures at once, Course Map rename in place and Preview this scene, layers that grow to fit their media, blank text boxes discarded, C adds cues while playing with numbered ruler cues and a snap guide, a live crop size pill, and an editable course title in Publish. Also the thought balloon fix (#60). Released in 0.17.0.

## M103 Fixes for the 0.17.0 break-it hunt ✅

Plan: `docs/testing/m103-plan.md`. Fixes all 28 bugs from `docs/bug-hunt/2026-12-20-break-it-0.17.0.md` (4 high, 20 medium, 4 low) in eight steps, built by Muse Ember 1.1 (high) with one batch review after steps 1–4 and one after steps 5–8. Report: `docs/testing/m103-report.md`. Released in 0.17.1.

### Languages and scripts (owner, 2026-12-17, still planned)

Hindi and other Indic scripts, Arabic, Hebrew, Chinese, Japanese, Korean and similar: shaping, right-to-left text and layout, fonts, editing, publishing, translation.
Later, not M101 (owner: lower priority): screen readers reading formatted text in parts. Dropped: loading large pictures in the background (measured: 0.16 to 0.23 s for 12 MP, once).

## Ideas from the SCORMCraft comparison (2026-12-19, not scheduled)

Second comparison, against SCORMCraft 0.2.3 (2026-12-17); it replaces the list of 2026-12-05. On that
day, of 48 SCORMCraft features, CourseCraft had 17, had 20 in part and lacked 11; what was built
since is marked in the list below. SCORMCraft is MIT licensed:
logic and data may be reused with its notice and credit (AGENTS.md rule 6). Its UI (Dioxus, DOM
renderer) and its multi-tenant server do not fit our egui editor and file-based model and are not
candidates. Each idea needs a decision by the owner before it gets a milestone.

Already done since the first comparison: local text to speech (Kokoro, `kokoro_voice.rs`).

**Suggested first (small, code or data largely reusable):**

- **Player labels in the course's language: built (2026-12-26).** Next, Submit, Correct, results,
  menus and screen-reader labels in 14 languages, chosen by the course language; author overrides
  still win (`crates/course/src/player_labels.rs`). All are
  in English when no font draws them. Open: a native speaker's review of each catalog,
  Traditional Chinese, and the loading page's texts for a browser without JavaScript or WebGL and
  for a course that takes too long to load, which are English only.
- ✅ **All triggers in the course in one list** (`all_triggers.rs`, `trigger.edit_many`): search, show
  only those with a problem or of one kind, open one to fix it, enable, disable or delete many as
  one undo step.
- ✅ **Contrast fixer** (`contrast_fix.rs`, `course.fix_contrast`): after an import (and from Check
  course › Accessibility), one row per hard-to-read colour with Keep, the nearest readable shade,
  white, black or a picked colour, applied as one undo step.
- **Signed updates**: Ed25519 signatures checked against a key built into the app, and
  self-update on Windows. Today `updates.rs` checks `SHA256SUMS.txt` only. SCORMCraft's `updater`
  crate is reusable.
- ✅ **Package check and contact sheet** (built as `package.check`, `render.slide` with `device`, and
  `render.contact_sheet`): MCP `export_check` (is the zip ready for an LMS: manifest, identifier, launch page, every
  listed file, safe paths), built on `crates/strict-lms`; and `render_preview` with a phone mode
  and a numbered contact sheet of the whole course.

**Larger, each a milestone:**

- ✅ **Components**: reusable object groups with instances, per-instance overrides (text, picture,
  fill, visibility) with "same as the component", and editing the original once for every copy.
  Built: `docs/spec/course-model.md` › Components. Still open: components in saved slide templates
  and theme packs.
- **Combined completion rules and video guard**: all or any of slides finished, a share of slides
  viewed, a quiz score and a variable (today `TrackingSettings` is "any" and has no variable
  rule); a `NextRequirement` that holds Next until each video on the slide has played its whole
  length. Runtime change: specify in `docs/spec/triggers.md` first.
  **Built** in M112: `TrackingSettings.mode` and `.variable`, a percentage of slides viewed, and
  `NextRequirement::VideosWatched`.
- **Rise 360 import** ✅ built: a Rise SCORM package becomes an editable course (text, lists, media,
  quizzes, tabs and accordions as layers) instead of one `web` object. Contract:
  `docs/formats/scorm/importer.md` › Packages published from Rise. Not checked against a real
  package yet; fonts, other block kinds and other question kinds are left for later.
- **Offline review copy**: a copy of the course a reviewer opens in a browser, comments on slides
  (or a spot on one) and sends back as a small file that the editor puts on the right slides.
  Today "review/comment workflow" is under "Not planned for now".
- **Web editor beta** (owner, 2026-12-15: keep, not planned yet): ship the browser build of the
  editor as a hosted page, so Chromebooks, tablets with a keyboard and locked-down PCs can use
  CourseCraft without installing it (and as the answer to requests like #40, Android). It already
  opens, saves (download) and publishes; still needed: direct file
  saving where the browser allows it, a font upload flow, publish without desktop transcoding
  (as-is media, browser encoding later), large-media warnings, an audit of editor features that
  break in the browser, and hosting from the release workflow.

**Architecture decision first:**

- **Flow layout**: row, column and grid containers with gap, padding and hug/fill sizing.
  (**Built** without containers: the phone layout, which draws a slide as one scrolling column on a
  phone held upright, `docs/spec/triggers.md`, Phone layout.) Still open: the containers, and
  **slide designs** on top of them (one slide's
  content by role laid out by any of several designs, switched without losing a word or an object
  id). This overlaps "Phone-friendly, scrolling lessons" under "After the first release".
- **Theme packs**: one file holding a course theme, colourways, fonts, slide templates and
  components, with a checker and "save this slide to a theme". Best after components.

**Small gaps, each a few steps:**

- The checker's warning for a video hidden on phones that Next waits for is also given when the learner is not stuck: the video is on a layer that can be closed, or stays in the `hidden` state.
- Glossary terms marked in slide text, with a tooltip on point, press or Tab.
- Learner caption colours and position. (**Built:** volume, mute, speed and the caption choices are
  remembered across visits.)
- Sequence questions dragged freely (today up/down buttons); matching as draggable tiles with
  pick-then-place from the keyboard.
- Several questions on one slide; question look (header band, answer border, picked colour, Submit
  label) owned by the theme; a points penalty for a wrong answer; a "Back to the question" button
  after a remediation jump.
- ✅ Move objects between the base slide and a layer, keeping their triggers and effects
  (`object.move_to_layer`). Still open: Copy as CSS; a Simple / Advanced interface switch.
- Named button and shape styles (today text styles only). ✅ Guides saved per slide, beside those
  of every slide.
- ✅ Find and replace also in captions (in the window; not the command line) and in the player
  labels the author changed. Still open: slide templates.
- A high-contrast editor skin.

Docs out of step with the code, found in this comparison: `docs/ui/localization.md` says player
labels follow the course language (English only today).

## `.story` import parity (M56–M65, planned)

Renumbered from M52–M61 at the 0.8.0 merge, since M52–M54 (code review fixes) and M55 (refactor, on hold) were taken. The importer ships as experimental from 0.8.0 (owner decision); `.story` export still waits for the legal check (`docs/contributing.md`).

Analysis of 2026-11-29: what the `.story` importer leaves out and why. Sources: the importer's
mapping and "left out" list (`docs/formats/story/importer.md`), the Features table of every
catalog page (`docs/formats/story/catalog/`), the knowledge roadmap, and the course model.

The gaps are of two kinds, and the milestones keep them apart:

- **Importer only**: CourseCraft already has the feature and the importer does not map it yet.
  These are M56. No model or runtime change.
- **Missing in CourseCraft**: the project uses something CourseCraft cannot express, so the
  importer can only report it. These are M57–M64. Each one is designed as a feature of its own,
  wider than what the import needs, so authors get it in the editor too and not only on import.

Rules for every milestone below: model field and validator first, then the runtime rule in
`coursecraft-logic` with `docs/spec/triggers.md` in the same change, then the engine command, the
editor control (following `docs/ui/`, updating `ribbon.md` or `contextual-tabs.md` and
`feature-parity.md`), the PowerPoint import where it has the same thing, and last the `.story`
mapping with its catalog rows moved to `mapped`. Clean-room: match the capability, our own
names, look and wording. Each `.story` gap needs a sample from the backlog in
`docs/formats/story/knowledge-roadmap.md` before its mapping is written.

### M56 Import catch-up (importer only)

Map what CourseCraft already has; each row comes out of the import report.

**Built:** glow and soft edges, line arrow ends, text direction, text links (to a slide,
a scene or a web address), `OnDrop` and `OnIntersect`, `@seek`, `@resetMode`, dialog layers, cue
points, `@hideToc`, the swipes in `navData`, the start scene, the publish standard and
LMS status, the player's logo, its Transcript tab, its resources that are web addresses, and the
language of its strings.

**Waiting for a sample** (the field is not documented, or no project seen so far uses it): `@opac`,
`keyPress`, `LightboxSlide`, `@top`, slide-level clicks, "stop intersecting", web objects, scrolling
panels, markers, timers, meters, YouTube and Vimeo, radial gradients, reflections, the rest of the
effect registry, background audio, glossary terms, resources that are files, media trim
(`@assetStart` is `0` everywhere), autofit (`shrink` and `resize`: two projects that differ only in
`UseNewAutofitDefaults` and `autofitUpgraded`), the sound options `loop` and
`mute`, drag-and-drop snap and return.

- Objects: `@opac` → `opacity`; every gradient stop and angle (linear) instead of the
  first stop (done in M82; radial stays); glow (`bG/glow`) → `glow`; picture crop → `crop` (done in M82); line arrow ends; standalone radio
  buttons (✅ as label, circle and button-set triggers, like check boxes); web objects → `web`; scrolling panels, markers, timers and progress
  meters once a sample shows them; gradient slide backgrounds (done in M82; a picture background was already
  imported as a rectangle); oval hotspots (`clkAreaOval`) → a clear `ellipse` shape that still
  takes clicks (done in M82); a pasted YouTube or Vimeo
  video → `web` with a `url` source (its embed `https://` address).
- Triggers: `OnDrop` → `dropped_on` (with the drag item's targets, snap and return on miss),
  `OnIntersect` → `objects_intersect` (and its "stop intersecting" form), `keyPress` →
  `key_pressed`, slide-level clicks; `LightboxSlide` → `lightbox_slide` (and its close action →
  `close_lightbox`).
- Layers: `@top` → `hide_other_layers`, `@seek` → `allow_seek`, `@resetMode` → `revisit` on slides
  and layers, `@stop` (see M62 for the media rule if the meaning differs).
- Timeline: cue points (`markers/marker`) → `cue_points`; media trim from `sndTmCtx`/`vidTmCtx`;
  captions linked to their audio or video → `captions` (done in M82); by-paragraph builds (`@lvl`) →
  `Animation.sequence` instead of starting the whole object with its first paragraph.
- Animations and transitions: map the rest of the effect registry (25 entrance and exit effects,
  12 emphasis effects, 15 transitions) instead of playing unknown ones as Fade.
- Text: hyperlinks (`hLinkLst`, `txtHlink`) → text links; `@autoFit` → `autofit`; `@textDir` →
  text direction; scheme-colour variants (`dk1,07`) decoded through the palette.
- Questions: drag-and-drop (`dragDropIntr`) → `drag_drop` (✅); freeform pick one / pick many →
  `freeform` with `correct_when` built from the selected objects (✅); true/false (✅); fill-in,
  matching, sequence, hotspot and survey kinds as soon as a sample shows their structure.
- Project and player: publish and LMS settings (prop 3, never the credentials) → `tracking`,
  SCORM 1.2 status choice, mastery score; background audio; the player options CourseCraft
  already has (navigation mode, Next rules, seekbar, controls shown, logo, title, glossary,
  resources, transcript) and per-slide overrides from `navData`.
- Done when: the corpus import report has no row for a feature CourseCraft has, and
  `cargo xtask story-import --compare` shows only the intended changes.

### M57 Triggers and variables, extended

The importer reports events and actions CourseCraft has no word for. Add them, and round out
the trigger language so it covers what other tools do and more.

- New events, **built (2026-12-26)**: **focus lost** and **focus gained** on any focusable object (text entry, slider,
  button; also for keyboard-only learners); **leaves slide** (fires before the next slide's
  entry, can still change variables and report); **layer shown** and **layer hidden**; **media
  starts**, **media paused** and **media reaches a time** (cue on audio, not only video);
  **double click** and **right click / long press**; **slider released** (once per drag, beside
  the existing variable change); **player button pressed** (Next, Previous, Submit, Menu) so an
  author can replace the player's own action on one slide (see M58).
- New actions (**built (2026-12-26)**: seek to a time on the base or a layer timeline, set focus,
  stop all media, reset object states, seek to a cue point or the end, open file, the window of
  Open URL, the other layers of show layer; the background audio pauses and resumes with the
  media actions):
  **seek timeline** to a time, a cue point or the end, on the base or a layer
  timeline; **restart course** (built in M82: clears progress, variables, question results and
  suspend data; asking first **built (2026-12-26)**); **open file** (a course resource) and window options for Open URL
  (same window, new tab, popup with a size; browser controls on or off); **set focus** to an
  object (accessibility); **stop all media**; **pause / resume background audio**; **reset
  object states** on the slide; **show layer** with per-action options (hide others, keep).
- Variables: **random start value** and **empty text when zero**, both **built (2026-12-26)**.
- Set variable: **random number** (whole numbers between two values **built (2026-12-03)**:
  `{ "random": { "min", "max" } }`, editor and `.story` import; an end may be a
  variable), **append text**, **round** (to n decimals), **modulo**, **min / max** (one after
  the other clamp a number), **absolute value**, all **built (2026-12-26)**; and **format** for
  `%var%` references (decimals, thousands separator, leading zeros, time `mm:ss` from
  milliseconds), **built (2026-12-26)**.
- Variables: the remaining built-ins the importer reports (menu, results,
  project and slide fields that have no CourseCraft built-in yet; list them from `story-part.md`).
- Conditions: native **between** (today two compares), **does not contain** (today `not` around
  contains), **starts with**, **ends with** and **is empty** (**built (2026-12-26)**), and an object "has been visited" test (**built (2026-12-26)**).
- Trigger order rules and `actSubType` behaviour checked against published output and written
  into `triggers.md`.

### M58 Navigation and player, a full revision

Today the player has navigation modes, Next rules, control toggles and per-slide overrides; the
`.story` player settings (`player.md`, 318 fields) are not read at all. This milestone reworks
the whole player and navigation model so it can hold what those settings say, and goes further.

**Built before this revision:** navigation modes (free, restricted, locked), Next rules (always,
timeline, videos, a true/false variable) for the course and per slide, the control toggles and
their per-slide overrides, the two swipe directions, the seekbar modes, the classic and left
sidebar layouts, light and dark with the bar's colours, `player.resume`, text labels in every
player language, the caption style, start slides of scenes, and player preset files.

- **Player layouts**: a minimal bar (today), a sidebar (left or right) with the menu, a top bar
  with tabs, and none; colour schemes and custom colours from the theme; fonts; corner radius;
  light and dark. Previewed live in a rebuilt Player Properties window (M38 step 6).
  **Built (2026-12-26):** `player.layout` `sidebar_right` and `top_bar`, a player without its bar,
  and the colours, corners and font of `theme.player` (Player › Features and Player › Colours).
  The project import reads the side of the menu, the font, and the accent and page colour linked
  to a theme colour.
- **Menu tree**: an outline the author edits (rename, reorder, indent, nest, hide entries, add
  section headings and links), independent of scene order; numbering; restricted and locked
  modes per entry, not only per course; search in the menu. **Built (2026-12-26):** `course.menu`,
  the `menu.*` commands and Player › Menu › Your own menu. The project import
  makes one where the project's menu is not the list of scenes and slides.
- **Navigation rules**: per slide "advance automatically at the end / wait for the learner"
  (`@advMode`); prev/next locked until a condition (any trigger condition, not only a variable);
  "counted in slide numbers" and "shown in review" per slide (`@includeInSlideCounts`,
  `@showInReview`); swipe and keyboard shortcuts on or off; a start slide (M41's start section).
  **Built (2026-12-26):** `slide.player` `auto_advance`, `next_when`, `previous_when`,
  `uncounted` and `skip_in_review` (Properties › Slide › Player on this slide) and
  `player.keyboard_shortcuts` (Player › Features). The project import reads
  `auto_advance`, `uncounted` and `skip_in_review`.
- **Player buttons with triggers**: Next, Previous, Submit and Menu raise the
  "player button pressed" event (M57), so a slide can replace or extend the default action
  (**built (2026-12-26)**: `player_button_pressed`), and custom player buttons (a tab or a bar button) can run triggers or open a lightbox slide
  (**built (2026-12-26)**: `player.buttons`, Player › Buttons; the project import reports them).
- **Resume**: always, never or ask the learner, per course; a resume prompt the author can
  word; resume works the same on Web, SCORM, cmi5 and xAPI. **Built:** `player.resume` (Player ›
  Features › When a learner comes back).
- **Browser and size**: scale to fit, keep at size, fill the window, and the backdrop colour or
  picture around the slide; behaviour inside an LMS frame. **Built (2026-12-26):** `player.size` and
  `player.backdrop` (Player › Features), with `theme.player.ground` for the colour. The project
  import reads the colour only: which size setting counts is not known yet.
- **Text labels**: every player string editable and translatable (M43's text labels), saved and
  loaded as a player preset with the colours and layout. **Built (2026-12-26):** Save Player… and
  Import Player… also carry the own buttons, the size and backdrop, the learner's settings switch
  and the look of the own menu. A theme pack stays look only: its player colours, corners and font.
- **Player accessibility**: learner text size, high-contrast player, reduce motion, captions
  style, keyboard shortcut list in the player, focus-visible settings. **Built (2026-12-26):**
  `player.learner_settings` (Player › Features › Accessibility settings): text size, high contrast,
  less motion and the list of keys. The focus ring always shows for keyboard learners and has no
  setting.
- Import: `playerProps.xml` → all of the above; `navData` → per-slide overrides;
  `resumesettings`, `browsersettings`, `textlabels`, `links`, `logo`, `accessibilitysettings`.

### M59 Motion paths and the timeline, in depth

Only straight two-point paths import; arcs, turns, circles, shapes and freeforms are reported.
M42 holds path options and timeline tools; this milestone widens the path model itself.

- **Curved paths** ✅: Bézier segments in `MotionPath` (M82); handles on the canvas that bend a
  segment; presets for arc, turn, circle, square, triangle, star, figure eight, wave and spiral;
  freeform drawing (Draw Path) that simplifies to curves.
- **Path options** ✅: orient the object to the path, relative or absolute start, reverse and
  auto-reverse (M82); `repeat` (loop n times), speed by duration or by pixels per second
  (`speed_px_s`), easing per path, and moving on from where it stopped (`restart: continue`).
- **Timeline**: objects that show until the end or always (`@untilEnd`, `@alwysShw`) checked
  against the model; zoom region / camera (`panRect`, `panTime`, M42's camera zoom) as a real
  timeline track with pan and zoom keys; media timing with an offset into the file.
- Import: `turnPath`, `customPath` and the circle `shapePath` are built (M82); `arcPath` and the
  other `shapePath` shapes (and `circlePath`, `loopPath` once a sample shows them) → curved paths
  stay here, as does `panRect` → camera. A `customPath` keeps its points in
  `pts`, each from 0 to 1 across the path's `loc` box; `orientShape` is "orient to the path",
  `relativeStart` the relative start. SCORMCraft (MIT) already maps these
  (`crates/story/src/path.rs` in its repository), a useful cross-check for our own samples.

### M60 Shape, line and picture effects

Effects the importer reports, and the M40 picture list, as one effect stack.

- Reflection and soft edges (M40), and **3-D**: bevel, depth, extrusion colour, perspective
  rotation (`frmt3d`, `rot3d`), drawn by the renderer's mesh pass with a flat fallback in Lite
  performance mode.
- **Gradient outlines** and line caps (built), pattern outlines, compound
  lines, arrowheads with size and style on every line and path.
- Shadow kinds: inner shadows and several shadows on one object (built), and perspective shadows; glow and shadow in states.
- Pictures: brightness, contrast, recolour, transparency, picture styles (M40).
- Several background layers, blend modes and backdrop blur (built: `slide.set_background`
  `{layers}`, `object.set_backdrop`), and alt text per state (built).
- Import: `reflection`, `softEdge`, `frmt3d`, `rot3d`, `gradLine`, inner shadows.

### M61 Questions and quizzes, complete

- ✅ Built: **numeric** (exact with a tolerance, range, greater/less than, several accepted
  answers), **word bank** (words dragged or picked into gaps, extra words, reuse), **ranking with
  drop-downs** (`drop_downs` on a sequence), **pick one and pick many on the slide**
  (`pick_on_slide`: pictures, shapes and any other drawn object are the answers), **how many**
  (`how_many` on a numeric question: a count, typed or stepped).
- Banks: **always include** and **never include** questions in a draw and draws that keep groups
  of questions together, and the questions of a bank in a new order for each learner (✅ built).
- Quiz options: a **time limit** per quiz, **several results slides** each with its own question
  set and pass mark in percent, points off for a wrong answer, and review options (show or hide
  the correct answers, show only the wrong ones), a **time limit per question**, a pass mark in
  points, a number of attempts per quiz and **print results** (✅ built).
- Feedback: feedback layouts (M41), feedback and points per choice (M41), media in feedback,
  quiz defaults per course (✅ built: `course.set_question_defaults`).
- Import: `freePickOneIntr`, `freePickManyIntr` (as freeform questions), `dragDropIntr` and a
  quiz's time limit from `.story`, ordering questions from QTI (✅ built). Left: the quiz defaults,
  the other results-slide options, bank include and exclude lists.

### M62 Media in depth

- ✅ Built: fades, loop, start offset (trim), volume and the author's playback speed for sounds
  and videos, in the player, the preview and the MP4 export; a video's poster frame, its player
  controls (none, on hover, always) and its own window; the course's caption style with the
  learner's own choice over it; captions burned into the MP4 export; background audio that
  goes down while a sound or video plays; captions in several languages for one clip, with
  the learner choosing in the player; narration that keeps its text, voice and engine, says
  when it is out of date and is made again, one or all of a course.
- Audio: fade in and out, loop, start offset, ducking under narration, volume per slide.
- Video: player controls under the video (show, hide, on hover), loop, start offset, poster
  frame, playback rate, video from a web address (embed), "show in a new window" (M40).
- Captions: SRT files read next to WebVTT (built in M82). Caption style, captions edited
  in the editor (add, export, delete, from M40), and burned-in captions for MP4 export.
- Layers: the "stop media on other layers" rule spelled out in `triggers.md` (`@stop`).
- Import: every `sndProps` / `vidProps` option, VTT tracks, `tts` text and voice. Caption files
  read as WebVTT or SRT, built in M82 (byte-order mark and CR line ends tolerated, cue settings ignored,
  overlapping cues trimmed to start when the one before ends, times cut at the media's end).

### M63 Text and languages

- ✅ Built: a text box with its own scrollbar when the text is too long, for wheel, touch,
  keyboard and screen reader (Autofit › Scroll text on overflow).
- ✅ Built: a master's text by list level (font, size, colour, bullet and indent), which slide text
  follows until it is changed; tab stops, columns, caps and underline styles.
- **Several languages in one course** (`localizedText`, `langText`, `languages`): built. One
  course with translated text, media and captions per language, a language picker in the player,
  and XLIFF and CSV per language; publish one package per language or one with all. What stays
  here: the learner's language from an xAPI or cmi5 launch, a language picker in the
  editor's Preview, which plays the language the canvas shows, and a file per language for the
  background audio, slide backgrounds, the extra pictures of states, cursors and Lottie files.
  Closing the Translations window asks about typed translations that were refused; closing the
  course or the app does not ask yet, and they are lost.
- **Open fonts for imports**: built in M82 (`coursecraft-open-fonts`; a set of OFL families in
  the desktop app and the CLI, stand-ins under the author's names, report lines, licences in
  `ATTRIBUTION.md`). What stays here: more families, and Open Sans and Roboto once an OFL static
  source is approved.
- Import: localized slots → languages; text styles by level → named text styles.

### M64 Masters, layouts and object kinds

- M41's start section, reset to layout, placeholders (Preserve, Title, Insert Placeholder), hide
  background graphics and feedback layouts, read from `.story` masters and layouts.
- Layout scaling (`szCalc`) when a master and the slide size differ.
- ✅ **Button sets** (`object.set_button_set`): buttons where selecting one deselects the others, as one object setting.
- **Characters** stay pictures (not planned as posable characters), and their states import as
  picture states.
- Object kinds with no CourseCraft match found by new samples (360° images, zoom regions, others)
  get a row here and a reason, or join "Not planned for now".

### M65 Import confidence and tooling

- ✅ **K1 inspector** (`cargo xtask story-inspect`): unpack, pretty-print escaped inner XML, strip
  `verG` churn and diff two saves, so each sample in the backlog is cheap to study.
- The sample backlog in `knowledge-roadmap.md` worked through, one differential sample per
  open row, to turn 🟡 and ❓ marks into ✅ (today 1 810 of 4 155 catalog rows have no meaning).
- ✅ **Import report window** (2026-12-26): grouped by area, each row linking to its slide and,
  from a `.story`, its object; what to do instead where that is known; a filter; and the rows
  copied as text or kept in the course as comments. Still open: advice for SCORM notes, which
  have no kind, and the object of a PowerPoint note.
- ✅ **Fidelity test** (`cargo xtask story-fidelity`): each project of a folder outside the
  repository is imported, and its slides are compared with pictures of the same project's
  published output, slide by slide, with a report page and a baseline of scores without names
  ([how it works](formats/story/importer.md#fidelity-imported-slides-against-the-published-ones)).
  Still open: the reference pictures of the sample set, which are made by hand, and its first
  baseline.

## After the first release

- Interface translations: `coursecraft.tsv` catalogs in the craft-i18n data repository, starting with de, fr, es, it, pt-br, nl, pl (Latin script); the wiring lands in M38 (`docs/ui/localization.md`).
- More languages: fonts and text layout for Hindi, Arabic, Chinese, Japanese and Korean, so more testers can join. Right-to-left interface languages wait for a mirrored layout. Until then, testing uses English and the other scripts the bundled font supports.
- Phone-friendly, scrolling lessons: slides made for a wide screen reflow into one scrolling column on a phone (**built**, the phone layout). Lessons that scroll on every screen, made of containers, wait until CourseCraft can compete with Storyline 360. This is where it starts to stand apart from the competition.

## Later

- Wider real-LMS certification: a local Moodle and other LMSs (completion, pass/fail, score, resume).
- Word import fidelity (rarely needed; parked by the owner).
- Find and Replace in glossary entries.

### Controls taken out of view (UI review, 2026-12-25)

The review ([ui-review-2026-12-25](testing/ui-review-2026-12-25/README.md)) hides controls whose
feature is not built instead of drawing them disabled. They stay in `ribbon/spec.rs` and come back
into view when the feature is built.

This is the full list, and a test keeps it so: a hidden control whose id is missing here fails the
build. Remove a row when its control is built.

| Control | Id | What is missing |
|---|---|---|
| Slides › Captions | `slides.captions` | the Captions window (delivery 2 of the translations plan) |

Left out by the owner on 2026-12-09, no milestone:

| Control | Id | What is missing |
|---|---|---|
| Insert › Camera Zoom | `insert.camera_zoom` | zoom into a part of the slide |
| AI › Insert Image | `ai.insert_image` | AI pictures |
| AI › Sound Effect | `ai.audio.effect` | AI sound effects |
| AI › Music | `ai.audio.music` | AI music |
| Insert › Audio › AI Audio | `audio.ai` | AI sound effects and music |

Not planned for now (see below):

| Control | Id | What is missing |
|---|---|---|
| Course Map › Record Screen | `map.record_screen` | screen recording |
| Insert › 360° Image | `insert.image_360` | 360° images |
| Insert › Characters | `insert.characters` | characters |
| Insert › Photos | `insert.photos` | a stock library |
| Insert › Illustrations | `insert.illustrations` | a stock library |
| Insert › Videos | `insert.videos` | a stock library |

Also missing, without a control of its own: news on the start page, which shows none today.

Start page without a course: these entries are hidden and come back as soon as a course is open.
Nothing has to be built for them: Back to course, Save, Save As…, Save As Project Folder…, Save
Slide as Template, Version History…, Export, Translations…, Fonts, Publish…, Course Info…, Check
Course and Close. The Blank template tile and the second Open went for good, because New blank course and
Open… do the same.

## Not planned for now

Rarely used in practice; revisit only once the core is complete and stable.

- `.story` export (interop only; needs the legal check in `contributing.md`). Import is built (`coursecraft-story`, File › Open and `import-story`) and experimental since 0.8.0; what it covers: `docs/formats/story/knowledge-roadmap.md`; what it still needs: "`.story` import parity (M56–M65)" above.
- Screen recording, characters, 360° images. (The review/comment workflow was built in M105.)
- A free content library of templates, interactions and illustrations.

## M104 Languages and scripts ✅

Plan: `docs/testing/m104-plan.md`. Arabic, Hebrew, Persian and Urdu (right to left), Hindi and the other Indic scripts, Chinese, Japanese, Korean and Thai in course text: the course language reaches text layout, paragraph direction with mirrored bullets and indents, line breaking for every script (craft-text), installed fonts found by character coverage, publish embeds those fonts subset to the glyphs used, editing details, translation and PowerPoint import, mirrored player controls, sample courses. The editor's own menus stay left to right. Built by Muse Ember 1.1 (high) in nine steps with batch reviews after steps 1–5 and 6–9.

## M106 Fixes for the 0.18.0 break-it hunt ✅

The [M106 plan](testing/m106-plan.md) covers all 34 bugs from the [0.18.0 hunt](bug-hunt/2026-12-21-break-it-0.18.0.md) (9 high, 20 medium, 5 low). Muse Ember 1.1 (high) completed nine steps with reviews after steps 4, 8 and 9. Step 9 completed M12 by preserving font layout tables during subsetting. See the [M106 report](testing/m106-report.md). Released in 0.18.0 with M104.

## M105 Review and comments ✅

Plan: `docs/testing/m105-plan.md`. Publish › For review writes one self-contained `review.html`; reviewers pin comments and export CSV; the editor imports and merges the CSVs into a Comments panel. No server. Part A (11 steps and a break-it hunt), Part B (hunt fixes); ships with M107 in 0.19.0.

## M107 Faster speech models ✅

Plan: `docs/testing/m107-plan.md`. From Neon's research of 2026-12-21: faster mel and resampling, Whisper attention cache, 8-bit CPU weights, faster Cohere, Parakeet, aligner and Kokoro, Metal on Macs, CPU gains on Windows and Linux (measured on their runners), models unloaded right after use on small machines. Part A (12 steps and a break-it hunt), Part B (hunt fixes), one release.

## M108 Stability ✅

Plan: `docs/testing/m108-plan.md`. Tests on Windows for every change, a gate that catches platform mistakes, steadier timing tests, a wider browser check, then a break-it hunt on the Properties panel, tables, player questions, motion and `.story` import (Part A) and every fix (Part B). Released in 0.19.1.

## M109 Cut video and audio on the timeline ✅

Plan: `docs/testing/m109-plan.md`. Remove any part of a clip and trim its start and end on the slide's timeline; the course keeps the whole file, and publishing renders the clip without the removed parts. First part of 0.20.0.

## M110 Slide designs and theme packs ✅

Plan: `docs/testing/m110-plan.md`. Themes that recolour the whole course, 20 slide designs that keep every word when switched, and theme packs in one file. Second part of 0.20.0. Built by Sonnet with Neon reviews; a six-area break-it hunt and all its fixes are in. Released in 0.20.0.

## M111 CourseCraft in your language ✅

Plan: `docs/testing/m111-plan.md`. The editor interface in 26 languages besides English (`locales/<code>/coursecraft.tsv`, built in on desktop and fetched on demand on the web), a language picker with Automatic (system) detection in Preferences and on the start screen, right-to-left layout for Arabic and Urdu, thinner translucent scrollbars in dialogs, layouts and fonts that fit longer and taller scripts (including Indian, Arabic, Cyrillic, Japanese, Chinese and Korean), whole-sentence translations with proper plurals, and a guide for native speakers (`docs/translating.md`) with a GitHub issue form. Released in 0.21.0, with Luca's redesign of the editor interface.

## M112 Completion rules and charts ✅

Plan: `docs/testing/m112-plan.md`. Combine completion rules with ANY or ALL (slides viewed by all, count or percentage, quiz result, and a course-level variable condition), hold quiz outcomes under ALL until all remaining rules are met across SCORM 1.2, SCORM 2004, cmi5 (`CompletedAndPassed`), xAPI, LTI 1.3 and `cc3:` suspend/resume, lock Next until slide videos have been watched contiguously (across trims, cuts, speed and revisits, unlocking on broken or unreachable videos), and add editable data charts (seven kinds) rendered identically across canvas, Preview, players, thumbnails, PDF, Word and MP4 with a semantic screen-reader `<table>`, Chart Tools, a spreadsheet-style data grid, PowerPoint cached-value import, CLI/MCP commands, and the `examples/completion-and-charts/` sample course. Released in 0.22.0.

## M113 Questions that behave ✅

Every question type checked in the editor, Preview and the published course after 0.22.0: question text and answer blocks that move on every type, slide designs that carry drag and drop and hotspot parts along, readable answers, clean kind changes, keyboard editing of picked items, and correct retry, resume and review. Released in 0.22.1. Open: editing Freeform feedback by choice (`object_feedback`) has no control yet; it plays when a course file has it.

## M114 Translations, captions and player per language

Design: `docs/superpowers/specs/2026-12-27-translations-captions-player-design.md`.

1. ✅ **Translations window.** One window from the Slides tab for the languages of the course; each language chooses what is translated (slide texts, media, player, captions); a globe at the bottom right changes the language shown. Built, pending release.
2. **Texts and media on the slide.** With another language shown, a text or a clip changed on the slide changes that language only. Texts work now with a double-click; media and Properties do not yet.
3. **Captions window.** One place to make, translate and manage captions, for a clip or for a slide.
4. **Player per language.** Appearance, pictures and settings of the player for one language.

Idea, not approved: a layout of its own (positions, sizes, masters) for a language.

## M116 Fewer clicks, and the player in more languages ✅

Plan: `docs/testing/m116-plan.md`. The learner's player speaks the 14 languages it lacked; accessibility findings get Fix, Fix all and This is fine; settings of many questions at once; objects one after another; a phone view beside the slide; guided tutorials in the editor.
