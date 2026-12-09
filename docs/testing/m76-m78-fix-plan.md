# M76–M78 fix plan (M76 in progress)

Source: the four SubQ Savant audits (`docs/testing/savant-audit-2026-12-07/`), checked by Claude
(`claude-verification.md`) and by Gemini 4 Neon xhigh (`neon-verification.md`), plus the saved Discord
batch (AAPhysics, yudark, PhilOB). Only findings both checks agree on, or that Claude confirmed in the
code, are here. Findings judged wrong or not worth fixing are listed at the end.

Rules for every step: `cargo xtask ci` passes; runtime changes update `docs/spec/triggers.md`; UI
changes update `docs/ui/` tables and `feature-parity.md` counts; every new string goes through `tl!`;
clean-room (match capabilities, never copy another tool's code, assets or look). Patent watch list
checked 2026-12-07: nothing in M76–M78 touches its areas (SCORM data elements, screen recording,
video codecs). The M77 review comments and free question layout are not on the list either; run a
short patent search for each before building it.

## M76: things users hit (Discord feedback + drag and drop)

1. **Drag and drop setup can't trap the author** (PhilOB; D4, D5, D6)
   - Switching a question to Drag and drop never picks the Submit button (or any object with a
     click trigger) as the drag item. If the slide lacks suitable objects, add the same placeholder
     "Drag me" / "Drop target" objects that `question.insert` adds.
   - Each drag-item row gets an item picker, not fixed text.
   - The last row can be deleted (the question then shows "add a drag item" instead of failing).
   - "+ Add item" asks which object to use; its disabled reason says the real cause ("all objects
     are already used" / "20 items is the maximum").
2. **Impossible drag questions get a warning** (D1, D3)
   - Validation warns when two items share a target while "One per target" is on, and when a drop
     target sits inside an interactive group. The Question panel shows the same warning.
3. **Drag and drop polish** (D8, D16, D19, D21, D22, D11)
   - Checkbox for "Show right/wrong state only after Submit" (`drop_states_on_submit`); the engine's
     kind switch resets it like the other drag options.
   - A dropped item paints above the prompt and layers (as the spec says).
   - The default drop target gets an accessible name, so a new question passes the audit.
   - Drag editor labels go through `tl!`.
   - `is_question_object` checks the object id.
   - Hidden or disabled drag items can't be dragged or focused (same rule as draggable objects).
4. **Web object: pick a single HTML file** (AAPhysics; saved batch 1)
   - "Choose HTML file…" copies the file and the local files it points to; folder picker accepts a
     folder whose only HTML file has any name, and asks when there are several.
   - Dialog and placeholder card say the page plays only in the published course.
5. **Embed anything with an iframe: YouTube, Vimeo, PDFs, Google Drive** (yudark, owner; saved batch 3)
   - The web object dialog accepts pasted `<iframe src="…">` embed code and takes the address out.
   - Ordinary links are turned into their embed form: YouTube `watch?v=` / `youtu.be/` →
     `youtube.com/embed/…` (the `-nocookie` host), Vimeo → `player.vimeo.com/video/…`, Google
     Drive and Docs `/view` / `/edit` → `/preview`.
   - Address frames get an `allow` list (`fullscreen; autoplay; encrypted-media;
     picture-in-picture`), so YouTube's own full-screen and play buttons work. Today the frame has
     none.
   - "Choose PDF file…" copies a local PDF into the course and shows it with the browser's built-in
     PDF viewer. Risk to test first: Chrome won't show PDFs in a locked-down (sandboxed) frame, so a
     PDF-only folder may need the trusted frame settings. Test in Chrome, Edge, Firefox and Safari,
     plus one LMS.
   - Editor and Preview still show the placeholder card ("plays in the published course"), now with
     the site name or file name on it.
6. **Video play/pause trigger** (AAPhysics; saved batch 2)
   - New `toggle_media` action ("Play/pause media") in `coursecraft-logic`, spec, tests and the
     trigger editor list.
   - The trigger editor notes that a click trigger on a video turns off its built-in click-to-pause.
   - Cue default (decided 2026-12-07): the `video.add_cue` command keeps `pause: false`, so CLI/MCP
     scripts and cues used only to fire `cue_reached` triggers don't change. The editor's Cues section
     gets two buttons instead of one: **Add pause point** (Pause ticked) and **Add cue** (no pause).
     Built by Sonnet after the M76 merge: labels through `tl!`, `contextual-tabs.md` and
     `feature-parity.md` updated, one test.
7. **Full screen**: Preview's full-screen button also puts the window into real OS full screen; fix
   the wrong `triggers.md` line ("the editor preview never offers it").

## M77: Windows flicker, offline voices, review link, free question layout (tester feedback 2026-12-07)

1. **Windows flicker** (tester, possibly an ARM Windows PC; recording and specs requested)
   - Today we ship only x64 Windows builds. An ARM PC (Snapdragon) runs them through Windows' x64
     emulation. The editor draws with wgpu, which picks DirectX 12 or Vulkan by itself
     (`desktop_app.rs` uses the default `NativeOptions`). Random flicker usually comes from the GPU
     driver + swap chain, not from our code, but we can't confirm until we have the recording.
   - **Help › Copy system info**: OS, CPU type (and whether the app runs emulated), GPU name, driver,
     graphics backend. Testers paste it into a bug report.
   - **Settings › Graphics › Renderer**: Automatic / DirectX 12 / Vulkan / OpenGL (compatibility),
     used at the next start. Also a `--renderer` launch flag and `COURSECRAFT_RENDERER` env var,
     so a tester whose window flickers too much to reach Settings can still switch.
   - **Native Windows ARM64 build** (installer + portable zip) on GitHub's Windows ARM runner.
     `Cargo.lock` has no C-building `-sys` crates for Windows (only `windows-sys` bindings), so it
     should be a new matrix row plus packaging; test the craft-libs video decoder on ARM (any
     x86-only fast paths).
   - Check our own side too: a panel whose size flips between two values every frame also looks
     like flicker. Run with egui's repaint/discard debug on, in a Windows VM, before blaming drivers.
2. **Offline text-to-speech** (tester: "normal robotic voice without AI")
   - Today Narration from Text only uses an AI provider or ElevenLabs (both online and paid).
   - Every voice source shows a **Commercial use** line, the system voices too.
   - New source **This computer**: the voices already installed in the OS, no download.
     - Windows: the built-in Windows speech voices (WinRT `SpeechSynthesizer`), saved as WAV.
       Commercial use: **Check terms** (Microsoft publishes no clear rule for recorded audio; a
       Microsoft Q&A reply says commercial use needs a separate licence).
     - macOS: the system voices (built-in `say`). Commercial use: **No**. The macOS licence allows
       System Voices only for personal, non-commercial projects and bars publishing them in a
       commercial or public context. Shown with a Non-commercial badge.
     - Linux: `espeak-ng` if installed, run as a separate program (GPL; we never link it).
       Commercial use: Yes for the audio it makes (check terms).
     - Because of these terms, the system voices are best for drafts; Kokoro is the main offline
       choice for published courses.
   - New source **Download a voice**: optional voice packs, each with a licence card (licence name,
     link, "Commercial use: Yes / No / Check terms", size). First pack: **Kokoro-82M** (weights Apache 2.0,
     commercial use allowed; about 80–330 MB). Before shipping, confirm each voice file's terms in
     the model's VOICES.md and credit its CC BY training sets if required. Downloaded only when the author clicks, checksum
     checked, stored in the app data folder, removable.
     - Spike first: run Kokoro in pure Rust (`tract`) to keep the Rust-only rule. If that fails,
       ask the owner before using ONNX Runtime (a C++ library). English text-to-phoneme must avoid
       GPL code (use a lexicon, not espeak-ng linked in).
     - Voices whose licence forbids commercial use are shown with a clear "Non-commercial" badge.
   - Narration keeps its text and voice, so it can be regenerated. The web editor shows only the
     online sources (browsers can't save system speech to a file).
3. **Share a review link: ON HOLD (owner, 2026-12-07).** Not built until the owner and Claude
   discuss it further. Notes below are a draft only. (Tester; today "Share for review with comments"
   is 🚫 in feature-parity.)
   - **Publish for review**: a web package with a small comment tool in the player. Reviewers click
     "Comment", type a note, and it is pinned to the slide and time. They send back a comments file.
   - **Import review comments** in the editor: a Review panel lists comments by slide; click one to
     go there; mark done.
   - **Share on this network**: the editor serves the review package on the local network and shows
     a link and QR code, for quick tests by people on the same Wi-Fi.
   - Without a server, comments can't come back by themselves; reviewers send the comments file.
   - **Public link (owner decision)**: upload to a host the author owns (Netlify, Cloudflare
     Pages, GitHub Pages) with their own token. A hosted CourseCraft review service would need
     servers, costs, sign-in and privacy rules; not planned now.
4. **Place question text and choices freely** (tester; "draggable text boxes")
   - Today a question has one `frame`: the prompt sits at its top and the choices stack below it.
     Only the prompt can be a separate text box (`prompt_object`).
   - On the canvas the prompt and each choice become separate items you can drag and resize
     (stored as an optional `frame` per choice; the question frame still moves all of them).
     **Reset layout** returns to the automatic stack.
   - Option **Use my own text boxes**: each choice can point to a base-layer text box or button
     (`choice.object`, like `prompt_object`), so it takes that object's font, colour and shape; the
     player adds the radio/check mark and handles selection, focus and screen readers.
   - First for multiple choice, multiple response, true/false and Likert. Sequence and matching keep
     the automatic layout (the player moves their rows).
   - One shared layout function (in `coursecraft-course` or `-logic`) gives every choice's rect;
     the canvas, the player's click areas, focus rings and offscreen renders all read it, so they
     can't drift apart. `course-model.md` (new fields) and `triggers.md` (hit and focus rules) are
     updated in the same step.
   - Validation warns when choices overlap or leave the slide; reading order follows the choice order.

## M78: runtime correctness and honest docs

1. **Runtime fixes** (report 1 and drag runtime), each with a test and a spec line:
   - A drawn bank question belongs to the scene it is drawn into (R1-1).
   - A slide jump during a marker close ends the input (R1-2).
   - Media started while the learner has paused keeps its trim start and held cue on resume (R1-11);
     a long tick seeks untrimmed autoplay media to the elapsed time (R1-10).
   - Retry clears `drop_correct` / `drop_incorrect` on quiz slides (D10); a drag item with only one
     of the two states goes back to normal on a wrong drop (D9).
   - Separate links with the same address keep separate focus stops (R1-3).
   - Entering a lightbox slide clears the learner pause; seek is ignored while reviewing (R1-22).
   - Found by Neon, confirmed by Claude: a hidden hotspot image still takes `hotspot_clicked`
     (`run/questions.rs:230`); only `select_choice` checks that the question is on screen
     (`questions.rs:21`), so other answer inputs work before the question appears. Fix both with
     one shared check. Also: the renderer's `link_group_rect` merges same-address links too (fix
     with R1-3), media held by the timeline pause loses its trim start (fix with R1-11), empty choice
     ids pass validation, and hotspot images get a second focus stop in review.
   - From the M76 review: a web object whose `entry` ends in `.pdf` gets no iframe sandbox (Chrome
     won't show PDFs in a sandboxed frame). "Choose PDF file…" makes single-file folders, but a
     hand-made folder could hold a `.pdf` entry next to HTML pages that the PDF links to, and those
     would run unsandboxed. Drop the sandbox only when the folder holds just the PDF; otherwise keep
     it and warn.
2. **Validation gaps** (low, cheap): bank slide `next_requires`, state names trimmed on load,
   choice and cue ids follow the id rule, slide `uid` unique.
3. **Docs tell the truth**:
   - `docs/ui/ribbon.md` and `contextual-tabs.md`: mark the disabled controls ⛔ "use the Format
     inspector / Question panel" (F1–F4), Edit Question and Preview Inspect ✅ (F5, F6), Course Map
     zoom and the scene combo 🟡/⛔ (F12, F13); also Shape Styles, Button Styles and Slide Master
     Background Styles galleries (found by Neon); recount `feature-parity.md`.
   - `docs/spec/triggers.md` and `course-model.md`: question frames, font uniqueness, Lottie speed,
     audio report without trim end, master cursor line, ScrollPanel Space key, 1 ms cue tolerance.
   - `roadmap.md`: remove the stale 110/38/59/12 totals.
4. **Panels and translation**:
   - Ribbon View › Panels gets a "More panels ▾" list of every panel, so closed panels can be
     reopened with the ribbon on (F14).
   - Translate the strings Savant listed (F17): `Form::row` labels, Slide Layers header, save
     prompt, question settings, export dialog; use `trn` for the hand-made plurals (F18).

## Not fixing (or already done)

- `Course::start_index` (R1-28): only the editor uses it to pick a slide; not a bug.
- Windows installer (G1) and first-slide Play button (B7): already shipped.
- Question editor in the right panel (C6/I3) and the layer conflict (K1): Neon found both already
  built (`properties/mod.rs`, `BaseSlideView::Show/Dim/Hide`); the audit was wrong.
- `.story` audio (#25) and media picker (#10): parked until a sample / the reporter returns.
- Master extra fields, template content checks, dial clamping, decorative objects in the logic API,
  sampling hidden objects, loop-guard budget, rotated drop targets, keyboard target filtering,
  scroll-panel drag items, click-without-move drops, translated placeholder order: real but rare or
  harmless; leave for later unless a user reports them.
