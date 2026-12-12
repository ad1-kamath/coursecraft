# CourseCraft 0.5.1 — Everyday-User Gap Research & Next Roadmap

**Date:** 2026-11-25  
**Target release audited:** CourseCraft `0.5.1` (pre-alpha)  
**Scope:** End-to-end research of what is still missing, fragile, or broken for an everyday instructional designer building and shipping typical compliance, onboarding, and product-training courses to an LMS (SCORM 1.2, SCORM 2004, cmi5) or the web.

---

## 1. Summary

1. **Real-world LMS, Windows, and screen-reader trust is still unproven (`G01`–`G04`):** SCORM Cloud, Moodle, Windows desktop video/recording/MP4, and VoiceOver/NVDA have never been hand-verified; SCORM 1.2 silently drops resume data past 4,096 characters with no compression or pre-publish warning.
2. **The 0.5.x ribbon ships 23+ already-built everyday controls greyed out (`G07`, `G09`):** Selecting a picture, video, audio, table, or question jumps to a contextual tab where most controls are disabled (`WIRING_*`), while silent file-read errors in media pickers drop user files with zero feedback (matching GitHub #10).
3. **Core learner-player essentials are missing (`G17`–`G20`):** There is no *Prompt / Always / Never resume* option, no visual editor for Player Text Labels (`course.strings`), no HTML loading indicator while the ~3.3 MB gzipped WASM player boots, and no phone/tablet device preview.
4. **Everyday authoring has high-friction gaps in media, accessibility, and reuse (`G10`–`G14`, `G23`–`G28`):** Recorded narration saves huge uncompressed WAVs; there is no in-app captions editor, Focus Order dialog, standalone Hotspot object, Selection Group, or slide import between projects (clipboard drops media and interactive group records).
5. **First-run onboarding and distribution block non-technical authors (`G29`–`G33`):** Unsigned installers trigger Gatekeeper/SmartScreen, Intel Mac is missing from CI releases, `.ccraft` files have no OS file association, **Help › Guide** opens a developer GitHub tree, and shipped UI localization has zero catalogs (~77% of UI files lack `tl!`).

---

## 2. Gap Table

Effort scale: **S** (1–2 implementer steps), **M** (3–5 steps), **L** (6+ steps).  
"Planned?" indicates whether the gap is already in **M39–M43** (`docs/roadmap.md:441-476`), **M38** (unfinished ribbon work), **Release checklist**, or **New**.

| ID | Area | What's missing or broken | Evidence | Who it affects | Effort | Risk | Planned? |
|---|---|---|---|---|---|---|---|
| **G01** | Stability / LMS | Zero real-LMS certification (SCORM Cloud, Moodle, Cornerstone/Canvas); all 6 targets tested only on local mocks (`strict-lms`). | `docs/release-checklist.md:20-53`, `README.md:7`, `docs/roadmap.md:21,48,75,206` | All LMS authors (very common) | S (hand QA + fixes) | **High** — silent LMS rejection breaks trust | Checklist / Later |
| **G02** | Stability / Windows | Windows desktop build (video decoding via Media Foundation, mic recording, MP4 export, OneDrive lock-retry, accented paths) compiled but never hand-run. | `docs/release-checklist.md:107-118`, `docs/roadmap.md:167,178,183,205` | Windows authors (~70–80% of IDs) | S–M (hand QA + fixes) | **High** — crashes/green video on primary OS | Checklist |
| **G03** | Stability / LMS | SCORM 1.2 `cmi.suspend_data` silently skips saving resume state past 4,096 chars; `cc1:` has no compression and Publish gives no worst-case size warning. | `crates/lms/src/bridge.rs:14,922-929` (verified test `oversized_suspend_data_is_skipped_with_warning`), `crates/logic/src/suspend.rs:1-62` | Authors of 30+ slide / quiz / text-input SCORM 1.2 courses | S (2 steps) | **High** — learners lose mid-course progress | **New** |
| **G04** | Stability / A11y | Screen-reader DOM layer (`AccessLayer`) never hand-tested with VoiceOver or NVDA; rich text reads as one block. | `docs/release-checklist.md:120-129`, `docs/roadmap.md:75-76`, `apps/coursecraft-player/src/a11y.rs:1-120` | Accessibility / enterprise compliance teams | S–M (QA + fixes) | **High** — false compliance claims | Checklist |
| **G05** | Stability / Media | Desktop `PickImage`, `PickVideo`, `PickCaptions`, and `import_media_files` silently swallow `std::fs::read` errors (no status/error message); `File › Import › Media files…` adds to store without inserting or opening Media Library. | `apps/coursecraft/src/main.rs:625-645,1342-1390`, GitHub #10 (`target-notes/github-issues.md:6,34-35`) | Anyone picking files from protected/cloud folders or using File › Import › Media | S (1 step) | **Medium** — looks completely broken ("media not showing up") | **New** |
| **G06** | Stability / Files | Opening a bare `course.json` on desktop loads `Vec::new()` for media instead of sibling `media/`, causing missing images and blocked Publish (unlike MCP/folder open). | `apps/coursecraft/src/files.rs:484-496`, `docs/roadmap.md:94` | Users opening unpacked/example `course.json` | S (1 step) | **Medium** — broken previews & publish failures | **New** |
| **G07** | Ribbon / UX | 23+ already-built features marked ✅ in `feature-parity.md` are drawn **disabled** on the 0.5.1 ribbon (`WIRING_*`), especially on contextual tabs that auto-open on insert (Video, Audio, Table, Question, Picture Border/Effects, Apply Layout, Quick Styles, Hyperlink, Question Banks, Background Styles). | `crates/ui-egui/src/ribbon/spec.rs:405-407,614,880,956,974,1340,1532,1866,2357-2358,2510,2601,2704-3275`, `contextual.rs:99-108` | Every 0.5.x editor user (100%) | M (3–4 steps) | **High** — makes built features look unimplemented | M38 (unfinished) |
| **G08** | Ribbon / UX | **Check Course** and **Accessibility audit** have no button on any ribbon tab (only hidden on `File` page or status bar); `ribbon.md:354` notes no Review tab exists yet. | `crates/ui-egui/src/file_page.rs:374-377`, `docs/ui/ribbon.md:354`, grep across `crates/ui-egui/src/ribbon/` | Every author preparing to publish | S (1 step) | **Low** — discoverability gap | M38 |
| **G09** | Ribbon / Docs | Stale/misleading UI & docs: `Theme` dialog uses a plain text input for font and still says `"Renders as Inter for now"` (false since M11/M26); `feature-parity.md` claims heading+body theme fonts ✅ (model only has 1 `theme.font`), `word bank`/`numeric` ✅ (not in `QuestionKind`), and `On Click` not pre-filled (already pre-filled in `toolbar.rs:345`); Callout shapes exist in `shapes.rs:1229-1244` but Insert › Caption is disabled. | `crates/ui-egui/src/theme_dialog.rs:146-161`, `crates/course/src/model.rs:3921,4560-4583`, `crates/course/src/shapes.rs:1229-1244`, `crates/ui-egui/src/ribbon/spec.rs:1252,2553`, `crates/ui-egui/src/toolbar.rs:339-346`, `docs/ui/feature-parity.md:87,121,131,211` | Every author customizing themes, captions, or quizzes | S (2 steps) | **Low** — confusing & erodes trust | **New** / M39–M40 |
| **G10** | Interactions | No standalone **Hotspot** object (`Insert › Interactive Objects › Hotspot` is disabled); authors must fake invisible clickable shapes with `#00000000` fill. | `crates/ui-egui/src/ribbon/spec.rs:1378`, `docs/ui/feature-parity.md:165` | Very common (click-to-reveal diagrams, software UI callouts) | S (2 steps) | **Low** | M38 |
| **G11** | Interactions | No **Selection Groups** (mutually exclusive selectable cards/buttons where clicking one deselects siblings automatically). | `docs/ui/feature-parity.md:130`, `docs/ui/shell-panels-dialogs.md:102` | Very common (custom tabs, card selectors, custom radio choices) | S (2 steps) | **Low** | M40 |
| **G12** | Text / Formatting | Missing everyday text actions: **Clear formatting**, **Paste as plain text / Keep source**, **Insert `%variable%` reference** picker, and **Slide number (`%Course.SlideNumber%`)** button (variables exist, but authors must memorize syntax). | `crates/ui-egui/src/ribbon/spec.rs:471-485,681,1319,1333`, `docs/ui/feature-parity.md:88,90,96,98` | Very common (copying from Word/SME docs, dynamic scores/names) | S–M (3 steps) | **Low** | M39 |
| **G13** | Reuse / Clipboard | Clipboard (`clipboard.rs`) drops **interactive `Group` records & group triggers** when copying a grouped button, and carries **no media bytes** across projects. No "Import slides from `.ccraft`" command; only one project can be open per window. | `crates/ui-egui/src/clipboard.rs:25-32,148-156,220-268,499-571` | Very common (reusing branded slides/interactions across courses) | M (3–4 steps) | **Medium** — silent missing media / broken button groups on paste | **New** |
| **G14** | Assets | No **bundled icon set** (`Insert › Library › Icons` disabled) and no **Button icons** — even though Phosphor icons are already bundled and licensed in `coursecraft-render`! | `crates/ui-egui/src/ribbon/spec.rs:1200,2566-2587`, `docs/ui/feature-parity.md:129,302` | Very common (arrows, checks, warning icons on buttons & slides) | S–M (2–3 steps) | **Low** | M40 |
| **G15** | Structure / Masters | Slide Masters lack **layouts inside a master**, **placeholders**, **Reset slide to layout**, and **Hide background graphics** on a slide; no **Start section** flag. | `crates/ui-egui/src/ribbon/spec.rs:949,981,1873,3188,3223`, `docs/ui/feature-parity.md:54,60,62-64` | Common for branded multi-slide templates | M (4–5 steps) | **Medium** — master changes affect model/rendering | M41 |
| **G16** | Editor Shell | M38 shell leftovers: no **Close project** without quitting, no **About** window, no **QAT customization**, no **Trigger dialog** overhaul (current modal works but lacks quick "On Click" polish), and **Preview** lacks a dedicated mode strip. | `crates/ui-egui/src/file_page.rs`, `crates/ui-egui/src/ribbon/spec.rs:2347`, `docs/ui/shell-panels-dialogs.md:21-33,132` | Everyday polish | S–M (2–3 steps) | **Low** | M38 |
| **G17** | Player / LMS | No **Resume behaviour** setting (**Prompt to resume** / **Always resume** / **Never resume**) and no learner resume prompt dialog; player always silently auto-resumes when `suspend_data` exists. | `crates/course/src/model.rs:725-770`, `crates/lms/src/bridge.rs:578-612`, `apps/coursecraft-player/src/session.rs:283-295`, `crates/render/src/player_frame.rs:116-191` | Very common (standard compliance & quiz setting) | M (3 steps) | **Medium** — touches `course-model.md`, `triggers.md`, LMS/web resume | **New** |
| **G18** | Player / i18n | **Player Text Labels (`course.strings`)** have **zero UI editor** despite 70+ `CHROME_STRINGS` existing in `course.json` and the player; non-English courses ship English buttons ("Play", "Course complete", "Type your answer") unless edited via XLIFF/JSON. | `crates/course/src/model.rs:15-90`, `crates/ui-egui/src/course_settings.rs` (0 references), `docs/ui/feature-parity.md:241` | Every non-English course & anyone customizing player wording | S (2 steps) | **Low** | M43 |
| **G19** | Player / Web UX | Published web player (`apps/coursecraft-player/index.html`) shows a **blank `#202124` screen** with no HTML spinner/progress while downloading/compiling the ~3.3 MB gzipped WASM binary; no responsive mobile/phone-friendly layout or touch audit. | `apps/coursecraft-player/index.html:1-17`, `docs/roadmap.md:265,491`, `CHANGELOG.md:231` | Every web/LMS learner, especially on corporate VPN or mobile | S (1 step for loader) / L (for responsive lessons) | **Medium** — learners think course hung on load | **New** / After 1.0 |
| **G20** | Preview | No **Preview device sizes** (Desktop / Tablet / Phone, portrait & landscape), no **Edit Slide** button in Preview, no **Replay Slide / Scene / Course** scope picker, and no **trigger execution trace** alongside the live Variables panel. | `crates/ui-egui/src/preview.rs:157-212`, `docs/ui/contextual-tabs.md:203-214`, `docs/ui/feature-parity.md:244,246-248` | Very common (checking readability & debugging interactions) | M (3 steps) | **Low** | M43 |
| **G21** | Quizzes | Missing **Feedback by choice** (`Choice` has no feedback field), **Numeric** graded question kind (claimed ✅ in `feature-parity.md:211` but absent), **Convert slide to custom question**, and **Question Form View** (grid editor with per-choice/feedback media). | `crates/course/src/model.rs:4560-4583,4637-4644`, `crates/ui-egui/src/question.rs:31-65`, `crates/ui-egui/src/ribbon/spec.rs:1155`, `docs/ui/feature-parity.md:211,220,223,225` | Common (compliance & scenario quizzes) | M–L (4–6 steps) | **Medium** — runtime/model changes need `triggers.md` updates | M41 |
| **G22** | Player / Video | Known web limitation: HTML `<video>` and `<iframe>` web objects paint **above** the egui canvas, covering slide layers/popups over the video area (mitigated only when layer hides base objects). | `docs/roadmap.md:41`, `docs/spec/triggers.md:153-154` | Authors putting overlays/hotspots on top of video | L (architectural) | **Medium** — browser DOM vs WebGL canvas layering | Known limit |
| **G23** | Media / Audio | **Record Narration** encodes uncompressed 16-bit PCM **WAV** (~5.76 MB/min at 48 kHz mono), inflating a 30-minute narrated course to ~170+ MB and risking LMS upload caps (50–100 MB). No publish media compression setting. | `crates/ui-egui/src/record_narration.rs:335,392`, `crates/playback/src/record.rs:21-27,377`, `crates/ui-egui/src/ribbon/spec.rs:2825,2901` | Very common (narrated compliance/onboarding courses) | M (3 steps) | **Medium** — pure-Rust encoder choice / WASM compatibility | M40 |
| **G24** | Media / Captions | No **in-app Closed Captions editor**: authors can only import an external `.vtt` file or call AI transcription, with no way to create, edit, fix typos in, or export captions inside CourseCraft. | `crates/ui-egui/src/properties.rs:11324-11408`, `docs/ui/feature-parity.md:149` | Very common (WCAG 1.2.2 compliance on every narrated/video course) | M (3–4 steps) | **Low** | M40 |
| **G25** | Media / Platform | **Linux desktop video playback & MP4 export** are completely unimplemented (`Err("unsupported")`), and single-media in-editor **Play preview** on the contextual ribbon is disabled. | `crates/video-native/src/lib.rs:194-198`, `crates/export/src/mp4.rs:1-45`, `crates/ui-egui/src/ribbon/spec.rs:2760,2857` | Linux desktop authors (smaller share) & all media authors (ribbon preview) | S (ribbon preview) / L (Linux video) | **Medium** | **New** / M40 |
| **G26** | Accessibility | No **Focus Order dialog** (`Home › Slide › Focus Order` disabled): authors must click every object individually and type raw integers in Format › Accessibility instead of reordering one slide list. | `crates/ui-egui/src/ribbon/spec.rs:621`, `crates/ui-egui/src/properties.rs:4679-4705`, `docs/ui/feature-parity.md:68` | Very common (every WCAG-audited course) | S (2 steps) | **Low** | M39 |
| **G27** | Translation / Scripts | **Spell check is `en_US` only** and ignores `course.language` (red squiggles on every non-English word); **non-Latin scripts & RTL** (Arabic, Hebrew, Hindi, CJK) are unsupported by bundled Inter and lack bidi/shaping. | `crates/spell/dictionaries/`, `crates/ui-egui/src/spell_check.rs`, `crates/course/src/validate.rs:1203-1206`, `docs/roadmap.md:76,490` | Non-English authors worldwide | S (disable/warn for non-en + 3–4 EU dicts) / L (shaping + RTL) | **Low** (spell) / **High** (RTL/CJK) | After 1.0 |
| **G28** | Import | PPTX import skips **slide transitions, SmartArt, charts, audio objects**, and emphasis animations (reported in diagnostics); DOCX import is plain-text-to-AI-outline only (parked). | `crates/pptx/src/lib.rs:1338,2891-2906,5806`, `docs/roadmap.md:496` | Common (migrating existing PowerPoint training decks) | M–L (varies by item) | **Medium** — OOXML edge cases | Later |
| **G29** | Distribution | **Intel Mac (`x86_64`)** is not built by `.github/workflows/release.yml` (0.5.1 Intel DMG was manual) and `README.md:33` still says Apple Silicon only; macOS `.dmg` and Windows `-setup.exe` are **unsigned/unnotarized** (Gatekeeper & SmartScreen warnings). | `.github/workflows/release.yml:27-30`, `scripts/package-macos.sh:36-40`, `README.md:33-37`, GitHub #10 | Intel Mac users & all first-time Mac/Windows installers | S (CI Intel build) / Ext (signing certs) | **High** — SmartScreen/Gatekeeper blocks corporate laptops | **New** |
| **G30** | Distribution | **No `.ccraft` OS file association** on Windows (`coursecraft.iss`), macOS (`Info.plist`), or Linux (`.desktop`), so double-clicking a saved `.ccraft` file does not launch CourseCraft. | `packaging/windows/coursecraft.iss:1-55`, `scripts/package-macos.sh:17-35`, `packaging/linux/coursecraft.desktop:1-9`, `apps/coursecraft/src/main.rs:3693` | Every desktop user reopening saved projects | S (1–2 steps) | **Low** | **New** |
| **G31** | Onboarding / Docs | **Help › Help / Guide** opens the raw GitHub `docs/` developer folder (`architecture.md`, `bug-hunt/`, `testing/`). There is **no user manual or getting-started guide** for instructional designers. | `crates/ui-egui/src/ribbon/mod.rs:142`, `docs/` directory listing | Every new non-technical author | S (1–2 steps) | **Medium** — high first-hour drop-off | **New** |
| **G32** | Localization | **Interface localization is incomplete:** `tl!` is used in only **23 of 100** non-test files in `crates/ui-egui/src`, zero `coursecraft.tsv` catalogs exist, and `.github/workflows/release.yml` does not set `CRAFT_I18N_DIR` (shipped builds are English-only despite 0.5.0 changelog claim). | `crates/ui-egui/src/i18n.rs:18`, `crates/ui-egui/build.rs:24-44`, `.github/workflows/release.yml`, `docs/ui/localization.md:23-24`, `CHANGELOG.md:31`, grep `tl!` count (23/100) | Non-English authors | M–L (4–6 steps + external catalogs) | **Low** | M38 / After 1.0 |
| **G33** | Animation / Timeline | Missing **Sequence by paragraph** (bullet build-ins synced to narration), **Timeline align to playhead/cue & fit to longest**, **Emphasis animations**, and **Animation Painter**. | `crates/ui-egui/src/ribbon/spec.rs:2016,2092`, `docs/ui/feature-parity.md:197-205` | Common (narrated bulleted slides) | M–L (4–6 steps) | **Medium** | M42 |

---

## 3. Everyday Workflow Walkthrough (Task 1)

Every stage below was checked against both `docs/ui/feature-parity.md` and the actual source code in `crates/` and `apps/`.

### 1. Start a project (templates, themes, slide size) — **Partly**
- **Works:** File page / Welcome screen (`crates/ui-egui/src/file_page.rs`, `welcome.rs`) launches cleanly with 4 starter templates (Blank, Quick Knowledge Check, Linear Lesson, Branching Scenario), 3 bundled example courses (including the 36-slide *Healthy Habits at Work* with full media), recent files with first-slide thumbnails (`recent_previews.rs`), and an excellent **Slide Size** dialog (`slide_size_dialog.rs`) with presets, aspect lock, Scale/Fill/Keep modes, live preview, and default persistence. Design › Themes has 8 built-in colour presets (`ribbon/gallery.rs:33-82`).
- **Fragile / Doc-vs-Code mismatch:**
  - `docs/ui/feature-parity.md:87` marks **Theme fonts (heading + body)** as ✅, but `crates/course/src/model.rs:3921` has only a single `theme.font: String` field — no heading/body pair. Worse, `crates/ui-egui/src/theme_dialog.rs:146-161` renders a raw text box for `"Font name"` (not the font picker) and still prints the obsolete M4 note `"Renders as Inter for now"`.
  - **File › Close** is disabled (`file_page.rs`, `docs/ui/feature-parity.md:43`).
  - **Slide Masters** exist, but have no per-master layouts, no placeholders, no Reset to Layout, and no Hide Background Graphics (`ribbon/spec.rs:981,1873,3188,3223`).

### 2. Build slides (text, pictures, shapes, buttons, media, narration recording, captions) — **Partly**
- **Works:** Rich text with runs, bold/italic/underline/strikethrough, super/subscript, letter/line/paragraph spacing, bullets/numbering, lists, links, named text styles, `Autofit::Grow` + live point-text resizing (`0.5.1`), installed & embedded custom fonts, format painter, Find & Replace (with `%var%` protection), shapes + freeform paths + connectors + tables + SVG + animated GIF/WebP + Lottie, image crop, paste image from clipboard, eyedropper, audio/video trim & volume, waveforms & cue points, background audio, and desktop microphone recording (`record_narration.rs`).
- **Missing / Partly / Thin code paths:**
  - **Disabled ribbon wiring on contextual tabs (`G07`):** Inserting a picture, video, audio, or table auto-switches to its contextual tab (`ribbon/contextual.rs:99-108`), where Volume, Video/Audio Editor, Play Video, Video Controls, Picture Border/Effects, Table Shading/Borders/Cell Size/Alignment, Hyperlink, and Quick Styles are **disabled** (`NotYet(WIRING_*)` in `ribbon/spec.rs`).
  - **Callout shapes (`G09`):** `crates/course/src/shapes.rs:1229-1244` already implements `CalloutRectangle`, `CalloutRounded`, and arrow callouts, yet `Insert › Media › Caption` is disabled (`ribbon/spec.rs:1252`).
  - **Silent media read errors (`G05`):** `apps/coursecraft/src/main.rs:633,1354,1372,1386` ignore `Err` from `std::fs::read(&path)`. If macOS TCC or a cloud placeholder blocks reading a file, nothing happens and no message appears.
  - **Uncompressed WAV narration (`G23`):** `record_narration.rs:335,392` encodes mono 16-bit PCM WAV (~5.76 MB/min), rapidly bloating `.ccraft` and SCORM zip sizes.
  - **Captions (`G24`):** Only `.vtt` file import or AI generation (`properties.rs:11324-11408`); no in-app caption editor or export.
  - **Missing everyday helpers:** Clear formatting, Paste as plain text, Insert `%variable%` picker, Slide Number button, bundled Icon set / Button icons (`G12`, `G14`), Linux desktop video playback (`G25`).

### 3. Interactions (states, layers, triggers, variables, drag and drop, hotspots, tabs/accordions) — **Works** *(with specific gaps)*
- **Works:** This is CourseCraft's strongest area. Rich object states (`M29`) with live thumbnail strip, canvas edit-state mode, and items inside states; interactive grouped buttons (`M37`); slide layers with base dimming/hiding/pausing; comprehensive trigger engine (`coursecraft-logic`) with conditions, variable-to-variable compare, disable/copy/paste/filter/problem badges; variables (`bool`, `number`, `text` + built-ins); inputs (text entry, slider, dial, checkbox, radio); markers; scrolling panels; timers; progress meters; lightboxes; draggable objects + overlap triggers; interactive video cues; and 8 ready-made editable interactions (Tabs, Accordion, Flip Cards, Hotspot Reveal, Process Steps, Timeline, Reveal Grid, Scenario Choice).
- **Missing / Partly:**
  - **No standalone Hotspot object (`G10`):** Disabled on Insert ribbon (`ribbon/spec.rs:1378`).
  - **No Selection Groups (`G11`):** Mutually exclusive card/button sets require manual reset triggers on every sibling.
  - **Clipboard drops interactive groups (`G13`):** `crates/ui-egui/src/clipboard.rs:25-32` has no `groups` field, so copying an interactive button group loses its `Group` record and skips group-targeted triggers.
  - **Doc mismatch:** `feature-parity.md:121` claims Button Tools › On Click isn't pre-filled, but `toolbar.rs:339-346` already calls `.with_selected_object(...)` — only the tooltip in `spec.rs:2553` is stale.

### 4. Quizzes (question types, result slide, retry, review, question banks/random draw) — **Works** *(with doc discrepancies & UX gaps)*
- **Works:** 12 question types in `QuestionKind` (`crates/course/src/model.rs:4560-4583`: Multiple Choice, Multiple Response, True/False, Fill-in, Sequence, Matching, Hotspot, Drag & Drop, Likert, Short Answer, Essay, Freeform/Custom); per-answer and partial scoring (`question.rs:48-65`); attempts + Correct/Incorrect/Try Again feedback layers; shuffle; Results slide; Retry Quiz & Review Quiz with visual correct/incorrect markings; Certificate slide with print; Question Banks with random draw; CSV spreadsheet import.
- **Missing / Doc-vs-Code discrepancies:**
  - `docs/ui/feature-parity.md:211` lists **word bank** and **numeric** graded questions as ✅, but **neither exists** in `QuestionKind` (`crates/course/src/model.rs:4560-4583`).
  - **Question Tools › Design** contextual tab (`ribbon/spec.rs:3090-3141`) has Feedback, Results Slide, Score, and Attempts **disabled** (`WIRING_QUESTION`), leaving only Shuffle enabled.
  - **Question Banks** button is **disabled** on Home and Slides tabs (`spec.rs:956,1532`, `WIRING_BANKS`).
  - **Feedback by choice** is missing (`Choice` in `model.rs:4637-4644` has no feedback field), **Convert slide to custom question** is disabled (`spec.rs:1155`), and there is no full-canvas **Question Form View** or per-choice media (`feature-parity.md:223-225`).

### 5. Player (menu, navigation, resume, seekbar, accessibility) — **Partly**
- **Works:** Clean minimal player (`crates/render/src/player_frame.rs`) shared by desktop preview and published web player: outline drawer with Menu, Resources, Glossary (searchable, A–Z), and Transcript (slide notes); Free/Restricted/Locked navigation + "Next unlocks" rules; Seekbar (Free, Locked, Locked until timeline ends); playback speed; full screen; captions toggle; logo; per-slide control overrides; web Play start gate (solves browser audio autoplay, Issue #1); lost-reporting warning banner; keyboard navigation + focus ring + hidden ARIA DOM layer (`a11y.rs`).
- **Missing / Fragile:**
  - **No Resume Prompt / Resume Mode (`G17`):** `PlayerSettings` (`model.rs:725-770`) has no resume mode; both LMS (`bridge.rs:578-612`) and Web (`web_resume.rs:136-145`) silently auto-resume whenever suspend data decodes.
  - **No Player Text Labels UI (`G18`):** 70+ `CHROME_STRINGS` (`model.rs:15-90`) exist, but there is zero UI in `course_settings.rs` to edit them.
  - **Blank dark screen while WASM loads (`G19`):** `apps/coursecraft-player/index.html` has no HTML loading spinner while the ~3.3 MB gzip WASM binary downloads and initializes.
  - **Mobile / phone ergonomics (`G19`):** Fixed-ratio letterboxed canvas only; no phone-friendly layout or touch-target/pinch audit on real phones.
  - **Web video / web object z-order (`G22`):** HTML `<video>` and `<iframe>` draw above the canvas, covering layers placed over them (`triggers.md:153-154`).

### 6. Preview — **Works** *(partly against parity expectations)*
- **Works:** Fast, exact runtime parity with published player (`coursecraft-logic` shared). Preview this slide (`F12`), Preview from here (`Ctrl/⌘+F12`), Preview selected slides, Preview whole course (`Shift+F12`), resizable/fullscreen modal, live Variables panel (`F3`), and effect log (`F2`).
- **Missing (`G20`):** No device/orientation preview toggles (Desktop, Tablet, Phone), no Replay Slide/Scene/Course picker, no **Edit Slide** jump-back button, and no friendly trigger-firing inspector (only raw JSON effect log).

### 7. Publish (SCORM 1.2/2004, cmi5, xAPI, web) and LMS reporting — **Partly** *(strong code, uncertified in real LMSs)*
- **Works:** One-click desktop and chunked web publishing to SCORM 1.2, SCORM 2004 4th ed., cmi5, xAPI, LTI 1.3, and standalone Web (`publish.rs`, `crates/publish/src/lib.rs`); zero-copy streaming zip; pre-flight validation, missing-media block, and accessibility findings; M44 tracking options (Slides viewed All / At least N, Quiz result, Triggers, or combined) with monotonic non-downgrading status across all 5 standards and SCORM 1.2 status mode choices (`Auto`, `AutoKeepCompleted`, `PassedIncomplete`, `PassedFailed`, `CompletedIncomplete`, `CompletedFailed`); `cmi.interactions` question-level reporting; auto-embedding of permitted system fonts; local browser preview server; and `coursecraft-strict-lms` automated conformance tests (verified passing for `tr_08_*`).
- **Missing / Risks:**
  - **No real-LMS verification (`G01`):** SCORM Cloud, Moodle, and LTI platform runs remain unchecked (`docs/release-checklist.md:20-53`).
  - **SCORM 1.2 `suspend_data` 4,096-char cliff (`G03`):** `bridge.rs:922-929` skips writing resume data with a warning if `cc1:` exceeds 4,096 chars; no compression and no pre-publish warning.
  - **No publish scope** (e.g. publish one scene) or **media quality/compression** setting (`feature-parity.md:250`).

### 8. Translation — **Partly**
- **Works:** XLIFF 1.2 export and import (`crates/format/src/xliff.rs`) covering slides, layers, rich-text `<g>` runs, states, state extras, questions, glossary, and `chrome/*` strings; `course.language` sets HTML `lang`; optional AI translation dialog with review table.
- **Missing / Fragile:**
  - **Non-Latin & RTL scripts (`G27`):** Bundled Inter covers Latin, Greek, and Cyrillic only; no CJK/Devanagari/Arabic shaping and no RTL layout (`validate.rs:1203-1206`).
  - **Spell check fights non-English courses (`G27`):** `crates/spell` has `en_US` only and never checks `course.language`.
  - **Player labels (`G18`):** Cannot customize/translate player chrome labels in-app without XLIFF round-trip.

### 9. Accessibility (keyboard, screen reader, alt text, contrast, captions) — **Partly**
- **Works:** Full keyboard navigation across slides, layers, interactive button groups, markers, scroll panels, and all 8 interactive question types (including keyboard drag-and-drop); visible focus ring; hidden ARIA DOM layer + `aria-live` announcements in web player (`a11y.rs`); automated WCAG audit (`crates/course/src/audit.rs`, verified via `coursecraft-cli a11y-check`) checking titles, alt text, control names, contrast (4.5:1 / 3:1), text size, target size (24 px), captions, autoplay, and focus order, honestly paired with manual checks; Alt Text dialog + AI suggestion; WebVTT captions with CC toggle.
- **Missing / Fragile:**
  - **No Focus Order dialog (`G26`):** Must edit per-object numeric `focus_order` fields one by one (`properties.rs:4679-4705`).
  - **No in-app captions editor (`G24`).**
  - **Zero real VoiceOver / NVDA hand verification (`G04`):** Rich text reads as a single block; real screen-reader ergonomics on complex slides/questions are unverified (`docs/release-checklist.md:120-129`).
  - **Accessibility audit not on the ribbon (`G08`):** Only reachable via `File › Check Course`, Publish, or status bar.

### 10. Import (PowerPoint, documents, questions) — **Works** *(with known PPTX ceilings)*
- **Works:** `coursecraft-pptx` imports `.pptx` slides, text runs, lists, margins, themes, backgrounds, masters/layouts, grouped shapes, pictures + crops, custom shapes, tables, video, embedded fonts, and entrance/exit/motion-path/click animations, backed by a permanent pixel-fidelity comparison suite; CSV question import (`csv_import.rs`) with row-numbered errors; Outline-to-slides (no AI required) and Document-to-outline (`.docx`/`.txt`/`.md` via optional AI).
- **Missing (`G28`):** PPTX skips slide transitions, SmartArt, charts, OLE objects, audio objects, and emphasis animations (`crates/pptx/src/lib.rs:1338,2891-2906,5806`).

### 11. Collaboration and reuse (copy between projects, templates, media library) — **Partly**
- **Works:** Shared cross-course `"My library"` slide templates (`apps/coursecraft/src/template_library.rs`) stored as `.ccraft`-style zips carrying their own media; in-project Media Library (`media_library.rs`) with filter, kind, usage places ("Go to"), replace, and delete unused; git-friendly `.ccraft-folder` project format + `coursecraft-cli diff` + `batch`; Word and PDF review exports (`crates/export/src/{docx,pdf}.rs`).
- **Missing (`G13`):**
  - **Cannot copy slides/objects with media between projects** (`clipboard.rs` carries JSON only, no media bytes), and **no "Import slides from another `.ccraft` project"** command.
  - **Only one project per desktop window** (no multi-document tabs or side-by-side copy).
  - **No "Show in Media Library…" or "Export picture/audio/video"** from canvas/timeline context menus (`shell-panels-dialogs.md:105-106`).
  - Hosted comment/review portal is explicitly `🚫 Not planned` (`docs/roadmap.md:504`).

---

## 4. User Feedback Themes (Task 2)

Grouped across all GitHub issues (`target-notes/github-issues.md`), Aurelie V02 (`ScormCraft-feedback/V02/aurelie-v02-issues.md`), Noe V03 (`ScormCraft-feedback/V03/Feedback_Noe.md`), PhilOB (`docs/roadmap.md:304,322`), Luca (`docs/roadmap.md:315,379`), and owner feedback (`docs/roadmap.md:279,299`, `docs/testing/text-resize-0.5.1.md`).

| Theme | Feedback items | Status | Evidence (tests / code / release) |
|---|---|---|---|
| **1. Text editing & sizing ergonomics** | Aurelie A1 (font/spacing inputs reset), owner M26 formatting lost while editing, GitHub #7 (clicked text box fixed 300×60 → point text), owner 0.5.1 (live resize while typing + wrapping area text grow) | **Fixed** | 0.3.0, 0.4.6 (`m37_point_text_ui_tests.rs`, `PT-01`–`PT-10`), 0.5.1 (`text_resize_tests.rs`, `Autofit::Grow`) |
| **2. Object states & grouped buttons** | Noe #1–#3 (bottom States tab with thumbnails, file picker instead of raw `src` text box, canvas edit-state mode & items inside states), GitHub #8 Part A (collapsible group folder rows on timeline) & Part B (shared Hover/Down/Selected/Visited/Disabled across grouped button) | **Fixed** *(1 residual gap)* | 0.3.6 (`u19`/`u20`), 0.4.0 (`m29-report.md`, `ST-13`), 0.4.5, 0.4.6 (`GB-01`–`GB-14`). **Open residual:** `clipboard.rs` drops `Group` metadata on copy/paste (`G13`). |
| **3. LMS tracking, status & player start** | PhilOB u21 (SCORM 1.2 status choice), u22 (player bar off), GitHub #1 / Luca (Play start button for web audio autoplay), Luca (seekbar lock modes), GitHub #9 (LMS tracking by slides viewed / quiz / triggers) | **Fixed** *(real LMS QA open)* | 0.3.6 (`u21`/`u22`), 0.4.0 (start gate + seekbar), 0.5.1 (`m44-report.md`, `TR-01`–`TR-18`; verified `tr_08_*`). **Open residual:** real SCORM Cloud / Moodle hand QA (`G01`) & resume prompt (`G17`). |
| **4. Ribbon & dockable workspace UX** | Aurelie A6 (tiny dialog on reopen), A9 (dim/hide base layer), A10 (question editor in right panel), A11 (format painter), A12 (click outside preview), A14 (slide delete jump), A15 (double replay icon), owner h1–h7 + M28 UI/UX sweep, Luca PR #6 (tabbed ribbon & dockable panels), owner 0.5.1 (narrow question choices) | **Partly fixed** | 0.3.0, 0.3.6 (`m28-uiux-report.md`), 0.5.0 (`pr6-update-report.md`), 0.5.1. **Open:** 23+ `WIRING_*` disabled ribbon controls (`G07`), `Theme` dialog stale text (`G09`), missing Close/About/Focus Order (`G16`, `G26`). |
| **5. Visual fidelity, shapes & PPTX import** | Aurelie A2 (multi-stop gradients), A3 (exit animation + transition), A4 (timeline scrubbing), A5 (real shape drag preview), A13 (Canva/PPTX fidelity), PhilOB u23 (hand cursor, shadow/glow opacity), PhilOB Slide Size | **Fixed** *(PPTX tail open)* | 0.3.0 (fidelity test suite in `crates/pptx/tests/fidelity/`), 0.3.5 (PPTX animations), 0.3.6 (`u23`), 0.4.1 (`m30-report.md`). **Open tail:** PPTX transitions, SmartArt, charts, audio (`G28`). |
| **6. Media stability & file picking** | Aurelie A7 (Windows video select freeze/crash), GitHub #10 comment ("media not showing up in the project after selecting it from the file directory") | **Partly fixed** | A7 fixed in 0.3.0 (`bughunt_m26_a7_native_video`), though Windows never hand-run (`G02`). **Open:** `main.rs:633,1354,1372,1386` silently ignore `std::fs::read` errors & `File › Import › Media files…` gives no visual placement (`G05`). |
| **7. Installation, updates & platforms** | Aurelie A8 (Windows installer), GitHub #5 (in-app update check & install), GitHub #10 (Intel Mac `x86_64` build & TCC/Gatekeeper gotchas) | **Partly fixed** | 0.3.0 (Windows `-setup.exe`), 0.4.4/0.5.0 (`craft-update` + `SHA256SUMS.txt` + Linux `.AppImage`), 0.5.1 (manual Intel DMG). **Open:** Intel Mac missing from `.github/workflows/release.yml` (`G29`), unsigned Gatekeeper/SmartScreen (`G29`), no `.ccraft` file associations (`G30`). |
| **8. `.story` interoperability** | GitHub #2 [OPEN] (open and save `.story` files) | **Open (deferred)** | Explicitly `Not planned for now` pending legal/clean-room review (`docs/contributing.md:49`, `docs/roadmap.md:503`). |

**Repeated cross-user themes:**
1. **Expected tool muscle-memory** (point text, grouped buttons, states tab, slide size, ribbon controls, LMS tracking) drives almost every real issue.
2. **Real-world file & OS friction** (Windows installer, Intel Mac, Gatekeeper/SmartScreen, silent file-read errors, `.ccraft` double-click) stops people before they finish course #1.
3. **LMS certainty** (autoplay Play button, SCORM 1.2 status modes, tracking options) is the #1 deal-breaker for shipping work.

---

## 5. Public Research, Stability & Trust, and Distribution & Onboarding (Tasks 3–5)

### Public Research: What Everyday IDs Need & Complain About (Task 3)
From public industry reviews and instructional design communities (`r/instructionaldesign`, `r/elearning`, LMS vendor guides — summarized in our own words):
- **Must-have in nearly every typical course:** (1) Clean slide layouts & masters with reusable themes/icons; (2) Narration + synced captions + simple audio/video trimming; (3) Click-to-reveal patterns (tabs, accordions, hotspots, markers, states, mutually exclusive selection groups); (4) Graded quizzes with feedback, retry/review, and reliable SCORM 1.2/2004 tracking + **resume behaviour choice** (*Prompt / Always / Never resume*); (5) Keyboard + screen-reader accessibility (especially manageable focus order & accessible drag-and-drop); and (6) Smooth PowerPoint import to kick off SME-supplied decks.
- **Top industry complaints (CourseCraft's competitive advantage if executed cleanly):**
  1. **LMS tracking & resume surprises** — SCORM 1.2 4,096-char `suspend_data` truncation, broken completion marks, and re-upload fatigue. CourseCraft's `strict-lms` + M44 tracking + deterministic CLI/batch republishing already position it ahead here, *once* real-LMS QA and `suspend_data` compression land.
  2. **Accessibility friction** — IDs hate manually fixing tab order and building custom keyboard workarounds for drag-and-drop. CourseCraft already has native keyboard drag-and-drop and automated WCAG audits; adding a **Focus Order dialog** and **in-app captions editor** makes this a genuine strength.
  3. **Fixed-slide mobile readability** — Learners on phones struggle with scaled 16:9 slides. CourseCraft cannot solve full fluid scrolling lessons pre-1.0, so **Preview device sizes** (`G20`) and a clean web loading screen (`G19`) are essential interim guardrails.
  4. **Windows-only heavy desktop tools** — CourseCraft's native Rust speed on macOS, Windows, and Linux is a major differentiator *if* Windows and Intel Mac work reliably.

### Stability & Trust Audit (Task 4)
CourseCraft's engineering foundation is unusually strong (`deny(unwrap_used/panic/...)`, atomic verified saves, background autosave with `save_epoch`, version history, delta undo, 4,137 passing CI tests). The remaining trust risks are **environmental and boundary gaps**:
1. **Untested Windows runtime (`G02`):** Media Foundation video decoding, `cpal` mic recording, MP4 H.264/AAC export, and OneDrive lock-retry (`ERROR_SHARING_VIOLATION` 32/33 in `files.rs:289-290`) have never been run on real Windows hardware.
2. **Uncertified commercial LMS playback (`G01`):** Real LMS wrappers (nested iframes, cross-origin quirks, Moodle SCORM gradebook settings, SCORM Cloud cmi5 `returnURL`) can still reveal edge cases mocks miss.
3. **SCORM 1.2 `suspend_data` overflow (`G03`):** Silently stops saving learner progress once `cc1:` exceeds 4,096 characters (`bridge.rs:924-928`). Text-entry/essay variables stored uncompressed in `suspend_data` (`suspend.rs:53`) can breach 4 KB on a single slide!
4. **Silent file-read drops (`G05`) & bare `course.json` media loss (`G06`):** Dropping user-picked media without an error message erodes trust immediately.
5. **Uncompressed WAV narration bloat (`G23`):** Can quietly push a normal narrated course past corporate LMS zip upload limits (50–100 MB).
6. **Unrun release benchmarks (`m34-report.md:88-95`, `m36-report.md:95-100`, `m44-report.md:78-82`):** `undo_perf_tests` and `big_course` peak-RSS checks were skipped by recent drivers; `docs/performance.md` has not been updated post-M34.

### Distribution & Onboarding Audit (Task 5)
What stops a non-technical instructional designer in their first 15 minutes:
1. **Gatekeeper & SmartScreen (`G29`):** Both macOS `.dmg` (ad-hoc signed, `package-macos.sh:37`) and Windows `-setup.exe` (unsigned) trigger scary OS warnings. On locked-down corporate laptops, unsigned `.exe` installers are often blocked outright by IT policy.
2. **Intel Mac CI gap (`G29`):** `.github/workflows/release.yml:27-30` only runs `macos-15` (ARM64), so future tags will silently omit `macos-x86_64.dmg` unless added to the matrix; `README.md:33` also still says Apple Silicon only.
3. **No `.ccraft` file associations (`G30`):** Double-clicking a saved `.ccraft` file does not open CourseCraft on Windows, macOS, or Linux.
4. **No user guide (`G31`):** **Help › Help / Guide** (`ribbon/mod.rs:142`) opens the raw GitHub `docs/` developer directory. First-time users have no 5-minute "Build your first SCORM course" guide.
5. **Interface languages advertised but absent (`G32`):** `CHANGELOG.md:31` says *"Every interface label is ready for translation"*, yet 77/100 UI files don't use `tl!`, zero `coursecraft.tsv` catalogs exist, and `.github/workflows/release.yml` never sets `CRAFT_I18N_DIR`.
6. **Linux friction (`G25`):** Requires manual `chmod +x` for `.AppImage` and has no desktop video playback or MP4 export.

---

## 6. Recommended Next Milestones

### Critique of Current M39–M43 Plans
The current M39–M43 roadmap (`docs/roadmap.md:441-476`) was derived from walking ribbon buttons tab-by-tab during M38, rather than everyday-user priority. As a result, it **bundles rare decorative features alongside critical daily blockers** and pushes high-value items (Player Text Labels, Preview device sizes) all the way to M43 while putting M43's AI ribbon buttons ahead of real-world trust, resume prompts, and cross-project slide reuse.

**Recommended cuts / deferrals (move to post-1.0 "Later"):**
- **Defer from M39:** Text shadow, change case, highlight colour, rotated/stacked text direction, symbol picker (OS pickers exist), tab stops/columns.
- **Defer from M40:** Photo brightness/contrast/recolor, picture bevels/reflections/soft edges, webcam recording, video in a new window, full waveform audio editor (keep trim + volume + fade/compress).
- **Defer from M41:** Master `Preserve` flag, swipe gestures, custom mouse cursor per slide, dedicated Feedback Layouts master view.
- **Defer from M42:** Full 16-effect entrance/exit gallery, emphasis animations, camera zoom, animation painter, Course Map scene collapse.
- **Defer from M43:** All AI ribbon generation buttons (Insert/Edit text, AI image, AI SFX/music, AI chat panel), external LRS beside LMS, save/import player settings. (Matches the owner's own rule in `docs/roadmap.md:80`: *AI is optional, never required.*)

---

### Proposed Sequence (4 Milestones, Ordered by Everyday Value & Risk)

#### Milestone A (M45): **Trust, Ribbon Wiring & Media Reliability** (~8–9 steps)
- **Goal:** Make everything CourseCraft *already* builds reachable, honest, and trustworthy in real LMSs and on Windows/Mac.
- **Gap IDs closed:** `G03`, `G05`, `G06`, `G07`, `G08`, `G09`, `G13` (clipboard group fix), `G19` (HTML loading indicator); plus owner QA pass on `G01`, `G02`, `G04`.
- **Concrete scope:**
  1. Wire all 23+ `WIRING_*` ribbon controls (Video/Audio/Table/Question/Picture contextual tabs + Apply Layout, Quick Styles, Hyperlink, Question Banks, Background Styles) and wire Insert › Caption to existing `ShapeCategory::Callouts` (`shapes.rs:1229`).
  2. Add **Check Course / Accessibility** button to the ribbon (Home or View).
  3. Fix silent `std::fs::read` error swallowing in `main.rs` media pickers + give `File › Import › Media files…` clear feedback/reveal; load sibling `media/` when opening bare `course.json` (`files.rs:484`).
  4. Fix `Theme` dialog font picker (replace raw `TextEdit` and remove `"Renders as Inter for now"`).
  5. Preserve interactive `Group` records & group triggers in `clipboard.rs`.
  6. Compress `cc1:` `suspend_data` (or add `cc2:` deflate+base64url fallback when >3,500 chars) + pre-publish SCORM 1.2 suspend-budget warning.
  7. Add clean CSS/HTML loading indicator in `apps/coursecraft-player/index.html` while WASM boots.
  8. Owner runs targeted real-world QA (`SCORM Cloud`, `Moodle`, `Windows`, `VoiceOver/NVDA`) and folds any discovered bugs into a follow-up patch.
- **Why first:** Nothing damages first impressions faster than greyed-out buttons for features you already built, silent media failures, or an uncertified SCORM package failing in an enterprise LMS.

#### Milestone B (M46): **Everyday Learner Player & Quiz Polish** (~8–9 steps)
- **Goal:** Close the missing features that show up in almost every compliance, onboarding, and assessment course.
- **Gap IDs closed:** `G17`, `G18`, `G20`, `G21` (Feedback by choice, Numeric question kind, Convert slide to custom question), `G16` (Close project, About dialog).
- **Concrete scope:**
  1. **Resume behaviour setting** (`Always` / `Prompt` / `Never`) in `PlayerSettings`, Course Settings, `docs/spec/triggers.md`, LMS bridge, web resume, and a keyboard/screen-reader-accessible learner resume prompt card.
  2. **Player Text Labels editor** (`course.strings`) inside Course Settings (with search, reset, and built-in language presets for common languages so non-English courses ship localized player buttons in one click).
  3. **Preview upgrades:** Desktop / Tablet / Phone device-frame toggles (portrait & landscape), Replay Slide / Scene / Course, **Edit Slide** button, and human-readable trigger trace tab.
  4. **Quiz completeness:** Add `QuestionKind::Numeric` (closing the `feature-parity.md:211` gap), **Feedback by choice** on `Choice`, and **Convert slide to custom question** on Insert/Slides ribbon.
  5. **Shell finish:** Real **File › Close** (returning to Start page cleanly) and **Help › About CourseCraft**.
- **Why second:** Once the current tool is reliable and wired, resume prompts, localized player chrome, mobile preview, and complete quizzes are the highest-frequency requests for real courses.

#### Milestone C (M47): **Accessibility, Media & Everyday Interactions** (~8–10 steps)
- **Goal:** Remove the daily workarounds when building narrated, accessible, interactive slides.
- **Gap IDs closed:** `G10`, `G11`, `G12`, `G14`, `G23`, `G24`, `G26`.
- **Concrete scope:**
  1. **Focus Order dialog** (`Home › Slide › Focus Order`): slide-level list showing auto vs custom tab order with drag/arrow reorder, decorative toggle, and alt-text inline preview.
  2. **In-app Closed Captions editor:** add/edit/delete/retime `.vtt` cues with audio/video playback sync and `.vtt` export.
  3. **Compressed narration recording:** encode recorded narration as compact audio (e.g. Vorbis/Opus/MP3 or configurable bitrate) instead of raw 16-bit WAV so narrated SCORM zips stay small; add single-media Preview play button on Audio/Video ribbon tabs.
  4. **Standalone Hotspot object** (`object.add {hotspot}` — rectangle/oval/freeform) and **Selection Groups** (mutually exclusive `selected` state across grouped/tagged objects).
  5. **Everyday text & asset helpers:** Clear Formatting, Paste as Plain Text, Insert `%variable%` picker, Slide Number field button, and a **bundled open-licence Icon picker** (reusing Phosphor SVGs) + Button icons.
- **Why third:** Directly cuts authoring time on every slide without touching risky LMS/storage foundations.

#### Milestone D (M48): **Reuse, Distribution & International Readiness** (~7–9 steps)
- **Goal:** Make CourseCraft easy to adopt across multiple courses, machines, and languages.
- **Gap IDs closed:** `G13` (cross-project slide import), `G27` (spell-check language awareness + EU dictionaries), `G29` (Intel Mac CI), `G30`, `G31`, `G32` (complete `tl!` pass + CI catalog wiring).
- **Concrete scope:**
  1. **Import Slides from Course (`.ccraft` / folder):** picker showing thumbnails from another project, copying selected slides along with their referenced media, fonts, and variables cleanly.
  2. **Distribution polish:** Add `macos-15-intel` (or `x86_64-apple-darwin` cross-build) to `.github/workflows/release.yml`, update `README.md`, and add OS `.ccraft` file associations in `coursecraft.iss`, `package-macos.sh`, and `coursecraft.desktop`.
  3. **User Getting-Started Guide:** Create `docs/guide/` (or dedicated `docs/user-guide.md`) covering install, first course, interactions, quizzes, and LMS publishing, and point **Help › Help / Guide** there.
  4. **Non-English authoring:** Auto-disable or switch `coursecraft-spell` based on `course.language` (adding permissive Hunspell dicts for `fr`, `de`, `es`, `pt`, `it`, `nl`), finish `tl!` migration across the remaining ~77 UI files, and wire `CRAFT_I18N_DIR` in `.github/workflows/release.yml` once `coursecraft.tsv` catalogs exist.
- **Why fourth:** Scales adoption once single-course creation, accessibility, and LMS delivery are rock-solid.

---

## 7. Quick Wins (1 Step Each, High Everyday Value)

1. **Report media file-read errors instead of silently ignoring them (`G05`):** Change `if let Ok(bytes) = std::fs::read(&path)` in `apps/coursecraft/src/main.rs:633,1354,1372,1386` to `match` and show a clear status/error message; optionally open Media Library after `File › Import › Media files…`.
2. **Wire `Insert › Media › Caption` to existing callout shapes (`G09`):** `ShapeCategory::Callouts` already exists in `crates/course/src/shapes.rs:1229-1244`; flip `ribbon/spec.rs:1252` from `NotYet` to open the callouts picker.
3. **Fix stale `Theme` dialog font field (`G09`):** Replace the raw `TextEdit` and obsolete `"Renders as Inter for now"` note in `crates/ui-egui/src/theme_dialog.rs:146-161` with the existing font picker (`font_picker.rs`).
4. **Add HTML loading indicator to `apps/coursecraft-player/index.html` (`G19`):** Pure CSS/HTML centered spinner + `"Loading…"` hidden once the canvas initializes — eliminates the blank dark screen on slow LMS connections.
5. **Load sibling `media/` when opening bare `course.json` (`G06`):** Update `apps/coursecraft/src/files.rs:484-496` to read referenced files from `path.parent()/media` if present (matching MCP's M31-06 fix).
6. **Add **Check Course** button to the ribbon (`G08`) & fix `Button Tools › On Click` tooltip (`G09`):** Expose `course.validate` on Home/View and update `ribbon/spec.rs:2553` to reflect that the selected button is already pre-filled (`toolbar.rs:345`).
7. **Respect `course.language` in `spell_check.rs` (`G27`):** Skip English-only as-you-type squiggles (and show a quiet note in Check Spelling) when `course.language` is set to a non-English tag until other dictionaries ship.
8. **Add `.ccraft` file associations (`G30`) & Intel Mac CI job (`G29`):** Small packaging edits in `packaging/windows/coursecraft.iss`, `scripts/package-macos.sh`, `packaging/linux/coursecraft.desktop`, and `.github/workflows/release.yml`, plus updating `README.md:33`.
9. **Sync `docs/ui/feature-parity.md` with actual code (`G09`):** Correct the rows for `word bank`/`numeric` (`model.rs:4560`), `Theme fonts (heading + body)` (`model.rs:3921`), `On Click` (`toolbar.rs:345`), and Callout shapes (`shapes.rs:1229`).

---

## 8. Verified vs. Assumed, and Open Questions

### What Was Directly Verified
- **Docs & feedback read:** `AGENTS.md`, `README.md`, `CHANGELOG.md`, `docs/architecture.md`, `docs/roadmap.md`, `docs/contributing.md`, `docs/release-checklist.md`, `docs/spec/course-model.md`, `docs/spec/triggers.md`, `docs/ui/{README,feature-parity,ribbon,contextual-tabs,shell-panels-dialogs,panels,localization}.md`, `target-notes/github-issues.md`, `ScormCraft-feedback/V02/aurelie-v02-issues.md`, `ScormCraft-feedback/V03/Feedback_Noe.md`, `docs/testing/{m29,m30,m31,m32,m34,m35,m36,m37,m44,pr6-update}-report.md`, `docs/testing/{refactor-proposal,text-resize-0.5.1}.md`.
- **Source code inspected directly (with file & line citations above):** `.github/workflows/release.yml`, `scripts/package-macos.sh`, `packaging/windows/coursecraft.iss`, `packaging/linux/coursecraft.desktop`, `crates/course/src/{model,audit,strings,shapes,validate}.rs`, `crates/logic/src/suspend.rs`, `crates/lms/src/bridge.rs`, `crates/render/src/player_frame.rs`, `crates/engine/src/commands/slide.rs`, `crates/pptx/src/lib.rs`, `crates/video-native/src/lib.rs`, `crates/playback/src/record.rs`, `crates/export/src/mp4.rs`, `crates/spell/dictionaries/`, `crates/ui-egui/src/{build.rs,i18n.rs,clipboard.rs,course_settings.rs,publish.rs,record_narration.rs,media_library.rs,question.rs,preview.rs,file_page.rs,welcome.rs,preferences.rs,triggers.rs,toolbar.rs,theme_dialog.rs,spell_check.rs,course_map.rs}` and `crates/ui-egui/src/ribbon/{spec,mod,contextual,gallery}.rs`, `apps/coursecraft/src/{main,files,template_library}.rs`, `apps/coursecraft-player/{index.html,src/{lms,web_resume,a11y,app,load}.rs}`.
- **Read-only CLI & unit tests executed in this run:**
  - `cargo run -p coursecraft-cli -- validate examples/hello-course/course.json` → `0 error(s), 0 warning(s)`.
  - `cargo run -p coursecraft-cli -- validate examples/healthy-habits/course.json` → `0 error(s), 0 warning(s)`.
  - `cargo run -p coursecraft-cli -- validate examples/showcase/course.json` → `0 error(s), 0 warning(s)`.
  - `cargo run -p coursecraft-cli -- validate examples/rich-states/course.json` → `0 error(s), 0 warning(s)`.
  - `cargo run -p coursecraft-cli -- simulate examples/hello-course/course.json examples/hello-course/pass.inputs.json` → passed (`score: 100`, `completion: passed`).
  - `cargo run -p coursecraft-cli -- a11y-check examples/hello-course/course.json` → `0 error(s), 0 warning(s), 0 note(s)`.
  - `cargo run -p coursecraft-cli -- commands` → 192 lines.
  - `cargo test -p coursecraft-lms --lib -j 4 oversized_suspend_data` → 1 passed.
  - `cargo test -p coursecraft-lms --lib -j 4 tr_08` → 2 passed.
  - `cargo test -p coursecraft-course -j 4 tr_01` → 1 passed.
- **Public web research:** 3 web searches on everyday instructional designer workflows, complaints (`r/elearning`, `r/instructionaldesign`), and SCORM resume best practices.

### What Was Assumed (Not Directly Tested in This Run)
- **GUI, browser, Windows, Linux, and real-LMS runtime behaviour:** Per run rules, no desktop GUI window, browser session, Windows machine, screen reader, or commercial LMS was launched; those gaps rely on `docs/release-checklist.md`, milestone reports, and source inspection.
- **Exact current `.wasm` bundle size after M44:** `CHANGELOG.md:231` and `docs/roadmap.md:265` report 8.9 MB raw / 3.3 MB gzipped (M24) and M34 stripped `epaint_default_fonts` / `coursecraft-format`, but `cargo xtask build-player` was not run here to measure the exact 0.5.1 byte count.
- **External `craft-i18n` repository state:** Verified `docs/ui/localization.md:23-24` and `release.yml`, but could not inspect the external `craft-i18n` repo directly.
- **Git commit history:** Per run rules ("Do not use git"), fixed/open status was verified from source files, tests, milestone reports, and `CHANGELOG.md` rather than `git log`.

### Open Questions for the Owner
1. **Code signing & notarization budget:** Is paying for an Apple Developer account ($99/yr) and/or a Windows code-signing certificate (e.g. SignPath free OSS program for open-source projects) on the table before a wider 0.6/1.0 push? Gatekeeper/SmartScreen is one of the biggest non-technical drop-off points.
2. **Real-LMS QA timing:** Can you run the SCORM Cloud + Moodle + Windows items from `docs/release-checklist.md` before or during M45, so any real-LMS/Windows defects get fixed alongside ribbon wiring rather than discovered by public users?
3. **Narration audio compression format:** For `G23` (replacing uncompressed WAV in Record Narration), do you prefer shipping a pure-Rust encoder (e.g. Ogg Vorbis / Opus — noting Safari/iOS WebAudio quirks with Ogg vs M4A/MP3) or OS-native AAC/MP3 encoding on macOS/Windows (like `video-native`) with WAV fallback on Linux?
4. **Reordering M39–M43:** Are you happy to reorder the ribbon-parity milestones into **M45 (Trust & Ribbon Wiring) → M46 (Player & Quiz Polish) → M47 (A11y, Media & Interactions) → M48 (Reuse, Distribution & i18n)** and push the lower-frequency M39–M43 items (AI ribbon, camera zoom, emphasis animations, photo filters, custom cursors) past 1.0?
5. **Ribbon policy on `NotYet` buttons:** While `WIRING_*` buttons get wired in M45, should rarely-used deferred features (webcam recording, video in new window, custom cursor, AI SFX/music) remain visible-and-disabled on the ribbon, or be hidden like `NotPlanned` until scheduled so the ribbon feels less greyed out?
