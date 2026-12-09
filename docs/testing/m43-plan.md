# M43 plan: preview, player settings, LRS and the AI ribbon (no media generation)

Owner approved on 2026-12-09. Handed to the Neon chain: Neon writes the briefs and reviews,
Hydrogen implements. Branch `m43` (worktree `target/wt-m43`) starts at `main` after 0.9.2.
Nothing is pushed: Opus reviews, merges and releases.

Scope decision: **no AI media generation** (image, sound effect, music). Those controls stay drawn
disabled with the reason "Not available yet: AI media generation", and no milestone. Inspect
(variables, trigger log) and the LMS test panel were done in M51. Publish quality was done
earlier.

Read first: `AGENTS.md`, `docs/architecture.md`, `docs/roadmap.md` (M43), `docs/ui/README.md`,
`docs/ui/ribbon.md` (AI tab, Preview rows), `docs/ui/panels.md` (AI row),
`docs/ui/feature-parity.md` rows in "Player, preview, publish" and "AI" marked M43,
`docs/spec/triggers.md`.

What exists (reuse it, don't rebuild it):
- **Preview:**
  - `crates/ui-egui/src/preview.rs` (preview window, `restart`, the "Replay slide(s)" popup button,
    `new_subset`, `new_from_slide`);
  - `preview_why.rs`, `preview_lms.rs`;
  - the player layouts (classic, fixed side menu; phones fall back to classic);
  - `course.set_player`.
- **Player text:**
  - `Course.strings` (overrides) and `Course::chrome_string(key)` with English fallbacks in
    `crates/course/src/lib.rs`;
  - `fill()` for `{n}` placeholders.
  - There is no editor UI or command for them yet.
- **LRS:**
  - `crates/lms/src/lrs.rs` (async xAPI/cmi5 state machine: queue, batch, retry, `LrsApi` trait
    the host implements);
  - `apps/coursecraft-player/src/lrs.rs` (the web host over fetch);
  - `crates/xapi` (statements).
- **AI:**
  - `crates/ai` is pure: `AiConfig`, `ChatRequest`, `build_chat_call`, `parse_chat_response`,
    `agent_chat.rs` (Claude Code and Codex CLI sources), `strip_code_fence`, prompt modules
    (`alt_prompt.rs`, `translate_prompt.rs`, `outline_prompt.rs`).
  - The app owns the transport (`ai_settings.rs`, `connect_agent.rs`, `alt_text.rs`,
    `translate_ai.rs`). Follow the pattern `alt_text.rs` and `translate_ai.rs` use: background
    call, progress, review before apply, one undo step.
- **Questions:** question and quiz model in `crates/course/src/model/questions.rs` and the
  engine's question commands. Find how File › Import builds an outline course and how a quiz
  scene with a result slide is added today.

Rules for every step:
- No `unwrap`, `expect`, `panic!`, `unreachable!` or `todo!` in non-test code.
- Everything an AI model returns, any imported file and any number is hostile: strict parse,
  capped sizes and counts, and a clear message on bad output. It never crashes and never applies
  half a result.
- Editing goes through engine commands with ids (UIs only dispatch), with
  `crates/engine/src/tests.rs` registry golden lock recomputed (`cargo test -p coursecraft-engine
  registry_golden`, copy the "left" values) and `docs/cli.md` updated for new commands.
- Play-time behaviour lives only in `coursecraft-logic` and the player, with `docs/spec/triggers.md`
  (or the LMS section it points to) updated in the same commit.
- Every UI string goes through `tl!`.
- Clean-room: our own names and our own look (`docs/contributing.md`). Check the patent watch
  list there before step 4.
- Wasm builds for L0–L5. Desktop-only features (CLI agents) are drawn disabled on the web editor
  with a reason.
- Every wired control updates `docs/ui/ribbon.md` (or `contextual-tabs.md`, `panels.md`) and its
  `feature-parity.md` row. Recount the Summary only in the last step.
- Add a CHANGELOG line under `## Unreleased` in the existing style.
- Each `mod …tests;` line keeps its own `#[cfg(test)]`.
- `cargo xtask ci` passes before each commit.
- Never put a real key, token or password anywhere: tests use fakes.

## Step 1: Preview device sizes, Replay scopes, Edit Slide
- **Device picker** in the preview window's toolbar:
  - Choices: Desktop (fit to the window, today's behaviour), Tablet (landscape, portrait) and
    Phone (landscape, portrait), with a rotate button.
  - The player is drawn in a frame of that size, scaled down to fit, and laid out as it would be
    on that device: the phone fallback to the classic layout applies, and so does the player's
    own responsive behaviour.
  - The choice is remembered in preferences.
- **Replay ▾** (Replay Slide, Replay Scene, Replay Course): restarts at the current slide, the
  first slide of the current scene, or the start. It keeps the preview's subset where it has one.
  Replay Course always starts at the first slide of the subset or course.
- **Edit Slide** closes the preview and opens the current slide in the editor, selected and
  scrolled into view.
- Works in the desktop and web editors.
- Tests:
  - device frame sizes and scale math;
  - the layout choice per device;
  - the start slide for each Replay scope (with and without a subset);
  - Edit Slide reports the right slide id.

## Step 2: Player text labels
- New engine command `course.set_strings {strings}`: sets or clears overrides. An empty value or
  a key equal to the English default removes the override. Unknown keys are refused. It is one
  undo step and is documented in `course-model.md` and `docs/cli.md`.
- The validator warns when an override drops a `{placeholder}` that the English text has.
- Course settings › Player › **Text labels** (the "Course and Player" area):
  - a searchable table of every chrome string key with its English text, the course's value
    (editable), a reset button per row and Reset All;
  - a live sample of a few labels in the current theme if that's cheap.
  - Every key `chrome_string` knows must be listed. Add a public list of keys with their English
    defaults if there isn't one, and a test that the list and the fallback table match.
- Tests: the command's round trip, unknown keys, placeholder warnings, undo, and the key list
  matches the fallback table.

## Step 3: Save player and Import player
- **Save Player…** writes a `.ccplayer.json` file. It holds:
  - player settings (`course.player`: layout, features, menu, navigation, cover choice by
    reference only, not media bytes);
  - the player chrome colours from the theme (`theme.player`);
  - the text labels (`strings`);
  - a format version.
- **Import Player…** reads one, validates it (version, size cap, every value through the same
  checks as `course.set_player` and `course.set_strings`) and applies it as **one** undo step. It
  reports what was applied and what was skipped (for example a cover picture that isn't in this
  course).
- Engine commands: `course.export_player` (returns the JSON) and `course.import_player {json}`.
  CLI `player export` / `player import`. MCP via the generic command path.
- Buttons in Course settings beside the player settings; the web editor uses its download and
  upload path.
- Tests: the round trip (export → import into another course gives the same player), hostile
  JSON (wrong version, huge strings, unknown fields ignored or refused per serde rules), one undo
  step.

## Step 4: Report to an external LRS alongside the LMS
- Publish settings for SCORM 1.2, SCORM 2004 and web packages: "**Also send xAPI statements to an
  LRS**", with endpoint URL, key and secret (Basic auth) and an activity id base (default from
  the course id). Stored in `course.json` publish settings. Documented in `course-model.md`.
- The Publish dialog says clearly that the **key and secret are readable inside the published
  package**, and tells the author to use a key that can only write statements.
- At run time the player keeps reporting to the LMS exactly as today, and also sends xAPI
  statements (launched, progressed per slide, answered, completed or passed or failed,
  terminated) through the existing `coursecraft-lms::lrs` queue to the configured LRS:
  - no xAPI State API;
  - no cmi5 handshake;
  - statements only.
  - An LRS that is down or slow never blocks play or LMS reporting. The queue cap and backoff
    stay as they are.
- cmi5 and xAPI packages keep their own launch-provided LRS. The extra LRS option is hidden for
  them.
- Document this beside the LMS behaviour in `docs/spec/triggers.md` (or the spec section that
  covers LMS reporting).
- Tests:
  - publish writes the settings into the package;
  - the player with a fake `LrsApi` sends the expected statement verbs;
  - an LRS failure leaves LMS calls unchanged;
  - an invalid URL or empty key means no LRS sender and a publish warning.

## Step 5: AI Write group (Insert Text, Edit Text, Summary)
- New pure prompt builders and strict parsers in `crates/ai` (for example `write_prompt.rs`):
  - plain text replies, with code fences stripped and length capped;
  - the course language passed in the prompt.
- **Insert Text:**
  - the author types what they want;
  - the prompt includes the slide's title and text (capped);
  - the reply is shown for review (Insert, Try Again, Cancel);
  - Insert adds a text box in the theme's body style, placed where Insert › Text Box places one,
    as one undo step.
- **Edit Text:** with a text box or text selected, choose Shorter, Simpler, Fix Spelling and
  Grammar, More Formal, Friendlier, or Custom…. It shows a before/after review, and Replace keeps
  the paragraph formatting where it can (runs mapped by paragraph; if the paragraph count changes,
  the first run's style is used). One undo step.
- **Summary:** choose the scope (this scene, the whole course). It makes a new slide after the
  current one (or at the scene's end) titled "Summary", with bullet points from the slides' text
  and notes, capped input. You review it before it's added. One undo step.
- Uses the source chosen in AI Settings (endpoint, Claude Code, Codex). With no source set up,
  the buttons open AI Settings with a short message.
- Ribbon AI › Write rows go to ✅. Tests: prompt builders, parsers (fences, empty, oversized,
  wrong language not checked), and apply commands with fake replies.

## Step 6: AI Assess group (Quiz, Question)
- JSON prompt and a strict parser in `crates/ai` for questions:
  - multiple choice, multiple response, true/false;
  - stem, choices, correct flags and optional feedback.
  - Caps: questions ≤ 20, choices 2–6, text lengths. Exactly one correct answer for multiple
    choice and true/false, at least one for multiple response.
  - Invalid items are dropped with a note, never fixed by guessing.
- **Quiz…:**
  - pick the source scenes (default: all), the number of questions (default 5), the types and the
    passing score;
  - the reply is shown as a list with checkboxes and each question editable before insert;
  - Insert adds a quiz scene (question slides plus a result slide) the same way the app adds a
    quiz today, as one undo step.
- **Question…:** one question from the current slide's text, reviewed and inserted as a question
  slide after the current slide.
- Ribbon AI › Assess rows go to ✅. Tests: the parser with good, bad and hostile JSON, the drop
  rules, and insert with a fake reply (slide count, correct flags, result slide wired to the
  questions).

## Step 7: AI panel
- A dock panel "AI" (View › Panels, and AI › Agents › AI Panel).
- It chats with the source chosen in AI Settings. Each message can include the current slide's
  text, or the selected text, through a toggle that is on by default. The history lasts for the
  session and is capped. It has Stop and Clear, and each reply has Copy and "Insert as Text Box"
  (one undo step).
- It never edits the course on its own: agents that should edit use the MCP path that exists
  ("Connect an AI Agent…").
- The web editor offers only the endpoint source. CLI agents are drawn disabled there with their
  reason.
- `panels.md` AI row and `feature-parity.md` "AI panel" row go to ✅. AI › Media › Insert Image
  and Insert Audio ▸ Sound Effect / Music stay drawn disabled ("Not available yet: AI media
  generation").
- Tests: history caps, the context toggle builds the right prompt, and insert is one undo step.

## Step 8: docs, recount, gate, report
- Update `docs/roadmap.md` M43 to ✅ with "Built" lines and the left-out list.
- Recount the `feature-parity.md` Summary, and update `ribbon.md`, `panels.md` and `docs/cli.md`.
- Run `cargo xtask ci` clean.
- Write `docs/testing/m43-report.md`.
