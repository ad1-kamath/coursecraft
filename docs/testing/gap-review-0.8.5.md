# CourseCraft 0.8.5 — Everyday Author Gap Review

*Audited version: `0.8.5` on `main`. Read-only review of source code, docs, CLI output, and 29 real UI screenshots in `target/gap-085/shots/`.*

---

## 1. Summary

CourseCraft 0.8.5 has made huge strides since 0.5.1: animations, icons, tables, output compression, cross-project media paste, screen-reader upgrades, and the "Why?" / LMS preview tools are genuinely impressive, and a patient author can build and publish a complete course today.
However, everyday instructional designers will still hit jarring visual bugs and missing standard controls during their very first hour — notably invisible dark-mode checkboxes, dialogs opening in the bottom-right corner, Preview hidden behind a collapsed button on a 1440px screen, and 20 already-built features still greyed out on the ribbon.
On the learner side, non-English and compliance courses still lack a "Prompt to resume" option, an in-app editor for player button labels, and an in-app closed-captions editor.

**Top 5 things to do next:**
1. **Fix the first-hour UI glitches:** make dark-mode checkboxes/radio buttons visible (`N01`), center dialogs properly (`N02`), keep Preview and Player visible on the 1440px Home ribbon (`N03`), stop the zoom pill painting over dialogs (`N04`), and stop drawer tabs truncating (`N05`).
2. **Finish wiring the 20 greyed-out ribbon buttons (`G07`) and add Check Course to the ribbon (`G08`)** so features that already work stop looking unbuilt.
3. **Add Resume behaviour (`Prompt / Always / Never`, `G17`) and an in-app Player Text Labels editor (`G18`)** — two essentials for compliance and non-English courses.
4. **Add an in-app Closed Captions editor (`G24`) and Preview device sizes (`G20`)** so authors can fix captions and check phone/tablet readability without external tools.
5. **Close everyday interaction & onboarding gaps:** allow library icons inside Object States (`N13`), add standalone Hotspots (`G10`) and Selection Groups (`G11`), add macOS `.ccraft` file associations (`N14`), and replace the developer GitHub link in `Help › Guide` with a real user guide (`G31`).

---

## 2. Old List Re-check (`docs/testing/next-research.md`, G01–G33)

| ID | Title | Status | Evidence |
|---|---|---|---|
| **G01** | Real-LMS certification (SCORM Cloud, Moodle, LTI) | **Still open** *(parked)* | Parked by owner; `docs/roadmap.md:206` still marks real-LMS checklist open. |
| **G02** | Windows desktop runtime QA | **Partly fixed** | Windows video crash fixed in 0.6.4 (`CHANGELOG.md:265`), cross-platform `craft-video` in 0.8.0 (`CHANGELOG.md:148`), true portable mode in 0.7.0 (`CHANGELOG.md:204`); full Windows hand QA still open (`docs/roadmap.md:206`). |
| **G03** | SCORM 1.2 `suspend_data` 4,096-char cliff | **Partly fixed** | Preview LMS panel (`win-lms.png`) shows live char budget and Publish › Test course flags overflow (`crates/ui-egui/src/publish.rs:1075-1086`); `cc2:` added in 0.8.4 for version-safe resume (`crates/logic/src/suspend.rs:7-11`), but payload is still uncompressed and `crates/lms/src/bridge.rs:978-984` still skips saving past 4,096 chars. |
| **G04** | Screen-reader real QA (VoiceOver/NVDA) & rich-text block | **Partly fixed** | 0.8.4 added major screen-reader improvements (hotspot labels, drag/drop & feedback announcements, choice groups, video alt text; `CHANGELOG.md:28-39`); real VoiceOver/NVDA hand testing remains open (`docs/roadmap.md:75,206`) and rich text still reads as one block (`docs/roadmap.md:76`). |
| **G05** | Silent media file-read errors in desktop pickers | **Fixed** | 0.5.2 reports unreadable media files with filename and reason (`CHANGELOG.md:482`; `apps/coursecraft/src/main.rs:584-588`). |
| **G06** | Bare `course.json` ignores sibling `media/` folder | **Fixed** | 0.5.2 loads sibling `media/` via `read_sibling_media` (`apps/coursecraft/src/files.rs:542,559-575`, `CHANGELOG.md:486`). |
| **G07** | 23+ already-built features drawn disabled on ribbon (`WIRING_*`) | **Partly fixed** | Table Tools, Caption, and Icons were wired (0.5.2, 0.8.0), **but 20 built controls still carry `NotYet(WIRING_*)`** in `crates/ui-egui/src/ribbon/spec.rs` (Apply Layout L705/L1065, Quick Styles L971, Question Banks L1047/L1657, Hyperlink L1465, Background Styles L1992/L3547, Picture Border/Effects L2900/L2907, Video Volume/Editor/Play/Controls L2969–L3017, Audio Volume/Editor L3069/L3076, Question Feedback/Results/Score/Attempts L3375–L3413; visible greyed out in `04-editor-dark.png`). |
| **G08** | Check Course / Accessibility missing from ribbon | **Still open** | Zero matches for `validate`/`audit`/`Check Course` in `crates/ui-egui/src/ribbon/`; still only on `File` page (`01-welcome-dark.png`) or status bar (`04-editor-dark.png`). |
| **G09** | Stale Theme dialog font box & ribbon/parity doc mismatches | **Partly fixed** | Theme dialog uses `show_font_picker` (`crates/ui-egui/src/theme_dialog.rs:156,426`, 0.5.2), heading+body theme fonts added in 0.6.1, Callouts wired in 0.5.2, `feature-parity.md:222` corrected for word bank/numeric; **however**, `docs/ui/ribbon.md:122,154,182,215,252` and `contextual-tabs.md:113,130` still claim `Apply Layout`, `Quick Styles`, `Hyperlink`, `Background Styles`, and `Video/Audio Play` are `✅` while `spec.rs` still disables them. |
| **G10** | No standalone Hotspot object | **Still open** | `crates/ui-egui/src/ribbon/spec.rs:1503` still `NotYet("hotspot objects (a hotspot question has its own)")`. |
| **G11** | No Selection Groups (mutually exclusive button sets) | **Still open** | `docs/ui/feature-parity.md:134` still `⛔`; deferred to M64 (`docs/roadmap.md:750`). |
| **G12** | Missing Clear Formatting, Paste options, `%var%` Reference, Slide Number | **Fixed** | All four shipped in 0.6.1 / M39 (`CHANGELOG.md:384-397`, `docs/ui/feature-parity.md:91,93,99,101`). |
| **G13** | Clipboard drops media & interactive groups; no Import Slides from `.ccraft` | **Partly fixed** | 0.8.5 added media bytes to clipboard (`crates/ui-egui/src/clipboard.rs:94`, `CHANGELOG.md:15`); `clipboard.rs` still has no `groups` field (drops interactive button groups on paste), and there is still no "Import slides from `.ccraft`" picker. |
| **G14** | No bundled Icon set & no Button icons | **Partly fixed** | 0.8.0 added `Insert › Icons` with 2,171 Material icons (`win-icons.png`, `CHANGELOG.md:137`); Button icons remain `NotYet("icons inside buttons")` (`crates/ui-egui/src/ribbon/spec.rs:2633-2654`). |
| **G15** | Slide Masters lack layouts, placeholders, Reset to layout, Hide background graphics, Start section | **Still open** | All still `NotYet(...)` in `crates/ui-egui/src/ribbon/spec.rs:1040,1072,1999,3460,3481,3495,3502,3554`. |
| **G16** | Shell leftovers: Close project, About window, QAT customize, Preview strip | **Still open** | `File › Close` disabled (`crates/ui-egui/src/file_page.rs:428`, `01-welcome-dark.png`), `Help › About` disabled (`ribbon/spec.rs:2414`), QAT customize & Preview mode strip still open (`docs/ui/contextual-tabs.md:13-14`). |
| **G17** | No Resume behaviour setting (Prompt / Always / Never) | **Still open** | No resume mode field or prompt dialog exists in `crates/course/`, `crates/lms/`, or `crates/render/`; scheduled for M58 (`docs/roadmap.md:663`). |
| **G18** | No UI editor for Player Text Labels (`course.strings`) | **Still open** | Zero UI editor references to `course.strings` in `crates/ui-egui/src/`; `docs/ui/feature-parity.md:257` still `⛔`. |
| **G19** | Blank screen while WASM loads; mobile/phone ergonomics | **Partly fixed** | HTML/CSS loading spinner shipped in 0.5.2 (`apps/coursecraft-player/index.html:43-46`, `CHANGELOG.md:487`); phone/mobile layout ergonomics remain open (`docs/roadmap.md:772`). |
| **G20** | Preview device sizes, Edit Slide, Replay scopes, trigger trace | **Partly fixed** | 0.7.0 added the `"Why?"` trigger-trace panel with clickable `"Open trigger"` links (`win-why.png`) and the `"LMS"` panel (`win-lms.png`); Preview device/orientation toggles, Replay Slide/Scene/Course picker, and Edit Slide remain open (`docs/ui/feature-parity.md:260,262-263`). |
| **G21** | Feedback by choice, Numeric question kind, Convert to custom question, Form View | **Partly fixed** | 0.8.0 added Feedback by choice (`CHANGELOG.md:144`, `docs/ui/feature-parity.md:231`); Numeric/Word Bank kinds (`crates/course/src/validate/questions.rs:266-339`), Convert to custom question (`ribbon/spec.rs:1263`), Form View, and per-choice media remain open. |
| **G22** | Web `<video>` / `<iframe>` paints above slide layers | **Still open** | Known browser DOM vs canvas architectural limitation (`docs/roadmap.md:41`). |
| **G23** | Uncompressed WAV narration recording & no publish media compression | **Partly fixed** | 0.8.2 added Output quality publish compression presets for pictures, video, and audio (`win-course-settings.png`, `CHANGELOG.md:86-90`); `crates/ui-egui/src/record_narration.rs:21,49` still stores recorded takes as uncompressed mono WAV in the project file, and ribbon `Compression` buttons stay `NotYet` (`spec.rs:3024,3103`). |
| **G24** | No in-app Closed Captions editor or `.vtt` export | **Still open** | Format inspector (`10-video-obj.png`) still offers only `Choose…`, `Generate…`, and `Clear` (`docs/ui/feature-parity.md:153`). |
| **G25** | Linux desktop video playback/MP4 export; ribbon single-media Play | **Partly fixed** | 0.8.0 moved video decode & MP4 export to cross-platform `craft-video`, enabling Linux (`CHANGELOG.md:148`, `crates/export/src/mp4.rs:19-20`); Video/Audio Tools › `Play` ribbon buttons remain `NotYet("playing one media object in the editor")` (`spec.rs:2956,3056`). |
| **G26** | No Focus Order dialog | **Fixed** | Shipped in 0.6.1 / M39 (`win-focus-order.png`, `CHANGELOG.md:397`). *(Lists keyboard-focusable controls only; see `N16`.)* |
| **G27** | Spell check ignores `course.language` & en_US-only; non-Latin/RTL scripts | **Partly fixed** | 0.5.2 skips spell check on non-English courses cleanly (`crates/ui-egui/src/spell_check.rs:347,515`, `CHANGELOG.md:488`); only `en_US` ships in `crates/spell/dictionaries/` and non-Latin/RTL scripts remain open (`docs/roadmap.md:771`). |
| **G28** | PPTX import skips transitions, SmartArt, charts, audio, emphasis | **Still open** | `crates/pptx/src/lib.rs:122-134,703-704` still reports transitions, SmartArt, charts, and audio as skipped. |
| **G29** | Intel Mac CI release build & README *(signing parked)* | **Fixed** *(in-scope)* | 0.5.2 added `x86_64-apple-darwin` build to `.github/workflows/release.yml:51-59` and updated `README.md:33` (`CHANGELOG.md:490`). Code signing/notarization is parked. |
| **G30** | No `.ccraft` OS file association | **Partly fixed** | Windows (`packaging/windows/coursecraft.iss:56-57`) and Linux (`packaging/linux/coursecraft.desktop:8`) shipped in 0.5.2 (`CHANGELOG.md:489`); **macOS is still missing** (`scripts/package-macos.sh:17-35` has no `CFBundleDocumentTypes` — see `N14`). |
| **G31** | `Help › Guide` opens raw GitHub developer `docs/` folder | **Still open** | `crates/ui-egui/src/ribbon/mod.rs:204` still links to `https://github.com/ad1-kamath/coursecraft/tree/main/docs`; no everyday author user guide exists. |
| **G32** | Incomplete UI localization (`tl!` coverage & shipped catalogs) | **Partly fixed** | `tl!` coverage grew from 23/100 to 54/130 non-test files in `crates/ui-egui/src`, but 76 files still lack `tl!`, no `coursecraft.tsv` catalogs ship, and `win-preferences.png` states *"This build has no translations yet, so the interface is in English."* |
| **G33** | Emphasis animations, Sequence by paragraph, Animation Painter, Timeline align/fit | **Partly fixed** | 0.6.0 / M46 shipped 26 entrance/exit effects, 12 emphasis effects, Animation Painter, and Sequence by paragraph/letter (`CHANGELOG.md:411-435`); Timeline align to playhead/cue, Fit to longest, Reset timeline, and Timing dialog remain `⛔` (`docs/ui/feature-parity.md:212-216`). |

---

## 3. Tester Feedback Re-check

### Noé (`ScormCraft-feedback/V03/Feedback_Noe.md`)

| # | Request | Status | Evidence |
|---|---|---|---|
| **No. 1** | States discoverability & layout: bottom `States` tab with live side-by-side thumbnails, quick-win compact Format row, right-click `Edit States…` | **Fixed** | Dedicated `States` tab sits right next to `Timeline` and `Triggers` (`04-editor-dark.png`, `crates/ui-egui/src/states.rs:1081`) with live thumbnail cards (`states.rs:806-853`), quick-add chips (`+ Hover`, `+ Down`, `+ Selected`, `+ Visited`, `+ Disabled`), Duplicate and Rename; Format inspector shrinks to a compact `Initial` + `Open States tab (N)` row (`states.rs:472-535`); canvas right-click menu includes `Edit States…` (`docs/ui/shell-panels-dialogs.md:115`). |
| **No. 2** | Replace raw `Src` text box with a file picker when setting an image for a state | **Fixed** | States tab shows filename + `Choose image…` / `Replace…` / `From project…` buttons and flags invalid paths (`crates/ui-egui/src/states.rs:1585-1650`); Format inspector for Images shows read-only `Src` + `Replace image…` (`crates/ui-egui/src/properties/media.rs:145-153`). *(Note: Audio and Video objects still have raw editable `Src` text boxes — see `N09`.)* |
| **No. 3** | Direct canvas "Edit State" mode & mixing shapes, text, pictures, and icons inside a state (e.g., checkmark icon on a Visited button) | **Partly fixed** | Canvas Edit State mode (`crates/ui-egui/src/canvas/overlays.rs:1083-1176`), full visual property overrides (`object.patch_state`), and adding shapes, images, text, and paths inside a state (`StateExtraKind` in `crates/course/src/model/objects.rs:3253-3299`) are built and working. **Still missing:** (1) **`Insert › Icons` is disabled inside Edit State mode** (`crates/ui-egui/src/ribbon/mod.rs:357,366` returns `"Not available inside a state"` and `StateExtraKind` has no `Icon` variant), directly blocking Noé's checkmark-icon-on-Visited-button use case (`N13`); (2) Home ribbon Font/Paragraph controls do not format text inside a state (`docs/ui/ribbon.md:111`), and there is no contextual `Editing State` ribbon tab (`docs/ui/contextual-tabs.md:45`). |

### Aurélie (`ScormCraft-feedback/V02/aurelie-v02-issues.md`)

| # | Issue | Status | Evidence |
|---|---|---|---|
| **A1** | Text format panel numeric inputs (size, spacing) reset or ignore drag | **Fixed** | Verified in `crates/ui-egui/src/properties/shape_text.rs:1975-2001` and `CHANGELOG.md:463-464` (0.3.0 & 0.5.3). |
| **A2** | Gradients limited to 2 colours; stops cannot be reordered | **Fixed** | Multi-stop linear/radial gradients with stop add/delete/position/reorder in `crates/ui-egui/src/properties/shape_text.rs:2912-3080` (0.3.0). |
| **A3** | Fly out exit fails when slide has a transition | **Fixed** | Fixed in 0.3.0; regression suite in `crates/logic/src/bughunt_m26_a3_exit_transitions.rs`. |
| **A4** | Dragging timeline playhead does not update canvas preview | **Fixed** | Scrubbing evaluates entrance/exit/timing on canvas (`CHANGELOG.md` 0.3.0; `docs/roadmap.md:281`). |
| **A5** | Shape drag preview is always a rectangle | **Fixed** | Real shape outline renders during drag (0.3.0; `docs/roadmap.md:281`). |
| **A6** | `Insert ▸ Interaction` opens tiny on second open | **Fixed** | Uses unified `Dialog` sizing (`crates/ui-egui/src/interaction_gallery.rs`, `dialog.rs`, 0.3.0). |
| **A7** | Selecting a dropped video freezes/crashes on Windows | **Fixed** *(code)* | Fixed in 0.3.0, Windows video crash `#16` fixed in 0.6.4 (`CHANGELOG.md:265`), and cross-platform `craft-video` landed in 0.8.0 (`CHANGELOG.md:148`). *(Windows hand QA checklist still open.)* |
| **A8** | Windows installer missing (bare `.exe` hard to find) | **Fixed** | Inno Setup `-setup.exe` (`packaging/windows/coursecraft.iss`) plus clearly labelled `-portable.zip` with true portable data folder in 0.7.0 (`CHANGELOG.md:204`, `README.md:33`). |
| **A9** | Editing a slide layer mixes base slide visually | **Fixed** | Layer bar has `Base` + `Dim` toggle (`04-editor-dark.png`, `07-question.png`, `crates/ui-egui/src/layers.rs`), plus 0.6.1 issue `#12` isolates the focused layer. |
| **A10** | Question editor only in bottom panel; expected in right side panel | **Partly fixed** | The question editor **is** wired in the right `Slide` inspector (`crates/ui-egui/src/properties/slide.rs:434-438`) and in `Format` when a question-bound object is selected (`properties/mod.rs:3373-3380`). **However**, clicking a question slide with nothing selected leaves the right panel on an empty `Format` tab (`"Select an object on the slide to edit it"`, see `12-q1-right-panel.png`, `14-hotspot-q7.png`), and clicking Submit shows button styles (`07-question.png`) while the dedicated `Question` dock panel defaults to the cramped bottom strip where even the first answer choice is cut in half (`07-question.png`). |
| **A11** | Format painter does nothing | **Fixed** | Wired in `crates/ui-egui/src/format_painter.rs` and `ribbon/mod.rs:207-230,526` (0.3.0, extended to highlight/shadow in 0.6.1). |
| **A12** | Preview window doesn't close when clicking outside | **Fixed** | Backdrop click closes preview (`crates/ui-egui/src/preview.rs:1129-1144`, `bughunt_m26_a12_preview_close.rs`, 0.3.0). |
| **A13** | Canva / PowerPoint import loses colours, images, groups, formatting | **Fixed** | Permanent pixel-fidelity reference suite in `crates/pptx/tests/fidelity/` (0.3.0, animations in 0.3.5/0.6.0). |
| **A14** | Deleting slide 35 jumps selection and scroll back to slide 1 | **Fixed** | Keeps replacement slide selected and scrolled into view (`crates/ui-egui/src/slide_delete_tests.rs`, 0.3.0). |
| **A15** | Double replay icon at end of slide in player bar | **Fixed** | Pause turns into Play (replays current slide) rather than a second Replay icon (`crates/render/src/player_frame.rs`, 0.3.0). |

---

## 4. New Gaps (0.8.5)

Sorted by **How common** (Very common → Common → Rare), then **Effort** (S → M → L).

### N01 — Unchecked checkboxes and radio buttons are nearly invisible in Dark Mode
- **Where:** `crates/render/src/design.rs:647-654`; screenshots `win-publish.png`, `win-preferences.png`, `win-slide-size.png`, `win-trigger-editor.png`, `03-blank-dark.png`, `08-triggers-animate.png`, `09-variables-course.png`, `10-video-obj.png`.
- **What the author would notice:** In Dark Mode (the default theme), unchecked radio buttons and checkboxes across Publish, Preferences, Slide Size, Triggers, Variables, and Inspectors blend into the dark background so it looks like there is no box or circle to click.
- **Evidence:** `crates/render/src/design.rs:647-654` sets `widgets.inactive.bg_stroke: Stroke::NONE` with `bg_fill: palette.input` (near-black charcoal). On dark panels and raised dialogs (`win-publish.png`: SCORM 2004 / cmi5 / xAPI / LTI / Web radios and `Slides viewed` / `Quiz result` checkboxes; `win-trigger-editor.png`: `Enable condition`), unchecked controls have no outline and almost zero contrast against the dialog surface.
- **Suggested fix:** Give `widgets.inactive.bg_stroke` a subtle visible stroke (e.g. `Stroke::new(1.0, palette.border_strong)`) or override checkbox/radio borders in Dark Mode (and inside `raised_widget_visuals`) so every unchecked box and radio ring meets WCAG 1.4.11 non-text contrast (≥ 3:1).
- **How common:** Very common · **Effort:** S · **Confidence:** Sure

### N02 — Modal dialogs open pushed into the bottom-right corner instead of centered
- **Where:** `crates/ui-egui/src/dialog.rs:188-196`; screenshots `win-course-settings.png`, `win-publish.png`, `win-theme.png`, `win-slide-size.png`, `win-focus-order.png`, `win-trigger-editor.png`, `win-media-library.png`, `win-preferences.png`, `win-validation.png`, `win-icons.png`.
- **What the author would notice:** Almost every dialog (Publish, Course Settings, Theme, Focus Order, New Trigger, Media Library, Preferences, Icons) opens jammed into the bottom-right corner covering the inspector instead of centered over the workspace.
- **Evidence:** `crates/ui-egui/src/dialog.rs:193-195` chains `.pivot(Align2::CENTER_CENTER).default_pos(area.center())` on an `egui::Window`. Because `egui` resolves `default_pos` before the window's dynamic size settles, `AreaState` pins the window's top-left corner near `area.center()` (clamped to `area.max`), pushing all 10 `Dialog`-based windows into the bottom-right quadrant even after 6 layout passes (`render_ui`). By contrast, `command_search.rs:1073-1083` computes explicit centered `fixed_pos` and renders centered (`win-command-search.png`).
- **Suggested fix:** Compute an explicit centered initial top-left position from the known `width`/`default_size` (or use `Window::anchor` / recenter once on first non-zero size before letting the user drag) so every dialog opens centered in `dialog_area`.
- **How common:** Very common · **Effort:** S · **Confidence:** Sure

### N03 — At standard 1440×900 width, the Home ribbon hides Preview and Player inside a collapsed "Publish" button
- **Where:** `crates/ui-egui/src/ribbon/mod.rs:44-46` and `crates/ui-egui/src/ribbon/spec.rs` (Home Slide tab); screenshots `03-blank-dark.png`, `04-editor-dark.png`, `05-editor-light.png`.
- **What the author would notice:** On a standard 1440px laptop screen, the `Preview` and `Player` buttons completely disappear from the Home tab — all you see on the right is a single collapsed `Publish ▾` button.
- **Evidence:** In `03-blank-dark.png`, `04-editor-dark.png`, and `05-editor-light.png` (captured at 1440×900 points), the Home tab's six groups overflow slightly, so the rightmost `Publish` group (`Player`, `Preview`, `Publish`) collapses into one overflow button (`ribbon/mod.rs:45`: *"groups that don't fit shrink to one button, rightmost first"*). Everyday authors click `Preview` constantly and expect it visible on the Home tab without hunting inside a `Publish ▾` dropdown.
- **Suggested fix:** Tighten horizontal padding/widths slightly across the Home tab's Font/Paragraph/Clipboard groups so all 6 groups fit at 1440px (or collapse `Drawing` / `Clipboard` before collapsing `Publish`, or pin `Preview` in the Quick Access Toolbar beside Undo/Redo).
- **How common:** Very common · **Effort:** S · **Confidence:** Sure

### N04 — Floating canvas zoom pill paints on top of open dialogs
- **Where:** `crates/ui-egui/src/canvas/mod.rs:1167-1169`; screenshot `win-validation.png`.
- **What the author would notice:** When a dialog such as `Check course` overlaps the bottom-right of the slide canvas, the floating `Fit` zoom pill floats right on top of the dialog's text and obscures it.
- **Evidence:** `crates/ui-egui/src/canvas/mod.rs:1167` creates `Area::new(Id::unique("canvas_zoom_hud")).fixed_pos(zoom_hud_pos)` at the default `Order::Middle` (the same layer order as `egui::Window` dialogs). In `win-validation.png`, the `− Fit ▾ +` pill is drawn directly over the fourth WCAG finding in the `Check course` window.
- **Suggested fix:** Paint the zoom HUD inside the canvas panel's own child UI (or lower its layer order / suppress interaction when `dialog::any_open(ctx)` is true) so modal windows always stay cleanly above canvas overlays.
- **How common:** Very common · **Effort:** S · **Confidence:** Sure

### N05 — Player outline drawer truncates "Resources" and "Transcript" tab labels in English
- **Where:** `crates/render/src/player_frame.rs:37,3560-3593`; screenshot `player-drawer.png`.
- **What the author would notice:** When a course uses Menu, Resources, Glossary, and Transcript together (as in the flagship `Healthy Habits at Work` sample), learners see broken labels `Resour...` and `Transc...` in the player sidebar even at 1280×720 / 2560×1440.
- **Evidence:** `DRAWER_WIDTH` is fixed at `320.0` (`player_frame.rs:37`) and `draw_tab_row` (`player_frame.rs:3562-3563`) splits the inner width into 4 equal cells (~68 px each), forcing `paint_truncated_text` to clip `Resources` and `Transcript` into `Resour...` and `Transc...` (`player-drawer.png`). Translated languages (German, French, Spanish) will clip even worse.
- **Suggested fix:** Allocate tab widths proportionally to label width (not equal quarters), widen `DRAWER_WIDTH` slightly (e.g. 340–360 px) when 4 tabs are active, or use icon + short label / slightly tighter horizontal tab padding so all four English labels fit without ellipsis.
- **How common:** Very common · **Effort:** S · **Confidence:** Sure

### N06 — Published player Start screen without a cover image shows a blank grey screen with stray t=0 buttons
- **Where:** `crates/render/src/player_frame.rs:2954-2979`; screenshot `player-start.png`.
- **What the author would notice:** When a learner launches a published course that has entrance animations on slide 1 and no custom Cover Image set, they land on an empty grey screen with a Play button and two orphaned `Listen again` / `Pause` buttons floating in the bottom corner.
- **Evidence:** In `player-start.png` (`examples/healthy-habits/course.json` with `--state start`), `draw_start_gate` dims slide 1 at `t = 0 ms` before entrance animations have appeared — hiding the title, hero illustration, and Start button while leaving two non-animated buttons (`Listen again`, `Pause`) visible behind a grey veil.
- **Suggested fix:** When no course `cover` image is set, either render slide 1 at its settled resting state (entrances finished) behind the dimmed Play overlay, or draw a clean branded title card using the course's title, theme background, and accent colour so learners never see half-populated slides at launch.
- **How common:** Very common · **Effort:** S · **Confidence:** Sure

### N07 — A brand-new blank course immediately shows a warning badge (`0 errors, 1 warning`)
- **Where:** `03-blank-dark.png`; `coursecraft-cli new` + `validate` (`warning: /scenes — this course never reports a result to the LMS: add a Finish button on the last slide`).
- **What the author would notice:** The moment an author clicks "New blank course", the status bar lights up with a yellow warning dot (`0 errors, 1 warning`), making it feel like something is already broken before they have added a single word.
- **Evidence:** `03-blank-dark.png` shows the yellow warning indicator on an untouched blank course. Additionally, new courses default to `Triggers only` tracking rather than `Slides viewed`, so every non-quiz course triggers this warning until the author manually adds a Finish button or changes Tracking settings.
- **Suggested fix:** Either default new blank courses to a sensible completion rule (or suppress the "never reports a result" warning while a course is still a single empty slide, showing it as a pre-publish check when the author opens Publish or adds slides).
- **How common:** Very common · **Effort:** S · **Confidence:** Sure

### N08 — Format inspector clips the Subscript (`x₂`) button, squeezes Alt text, and puts developer `ID` at the top
- **Where:** `crates/ui-egui/src/properties/mod.rs:4584`, `crates/ui-egui/src/properties/shape_text.rs:2187-2205`, `crates/ui-egui/src/properties/inputs.rs:594`; screenshots `04-editor-dark.png`, `05-editor-light.png`, `06-states-char.png`.
- **What the author would notice:** At the default right-panel width, the Subscript (`x₂`) button is clipped off the right edge, the image `Alt` field is squeezed to ~12 characters next to `Suggest`, and the prime top row of the Format inspector shows a raw developer code (`w_start`, `obj-character`) instead of the object's friendly Name.
- **Evidence:** In `04-editor-dark.png` and `05-editor-light.png`, the `Style` row's sixth toggle (`x₂`) is cut off on the right border; in `06-states-char.png`, `Alt` displays only `Guide charact` beside `Suggest`; and `properties/mod.rs:4584` renders `ID` above `Name` on every object.
- **Suggested fix:** Move `ID` down into an advanced/accessibility footer (or behind a tooltip/collapsible row) so `Name` leads the inspector, allow the 6 text-style toggles to use tighter widths or wrap cleanly within the default 260 px inspector width, and put `Suggest` below or on a clean second line under a full-width `Alt` text box.
- **How common:** Very common · **Effort:** S · **Confidence:** Sure

### N09 — Audio and Video Format inspectors still expose a raw `Src` text box with no Replace file picker
- **Where:** `crates/ui-egui/src/properties/mod.rs:5586-5591,5662-5667`; screenshot `10-video-obj.png`.
- **What the author would notice:** While Images and Object States let you click `Replace image…` to pick a file from disk, selecting a Video or Audio object shows a raw editable `Src` filename box (`stretch.mp4`) with no `Replace…` button in the inspector.
- **Evidence:** `properties/mod.rs:5586-5591` (Audio) and `5662-5667` (Video) render `TextEdit::singleline(&mut props.media_src)`, unlike `properties/media.rs:145-153` (Image), which renders a read-only label plus a `Replace image…` button. An author who edits the text box manually can easily break the link, and must discover the contextual `Video/Audio Tools` ribbon tab to replace the file.
- **Suggested fix:** Match the Image inspector pattern for Audio and Video: show the filename as a read-only label with a `Replace video…` / `Replace audio…` file picker button (and a `From project…` picker) directly in the Format inspector.
- **How common:** Common · **Effort:** S · **Confidence:** Sure

### N10 — Course Settings wraps its 6th tab (`Resources`) onto a second row and hides Glossary inside a collapsed header
- **Where:** `crates/ui-egui/src/course_settings.rs:623-635`, `crates/ui-egui/src/resources_ui.rs:95`; screenshot `win-course-settings.png`.
- **What the author would notice:** In Course Settings, `Resources` wraps awkwardly onto a second tab line by itself, and there is no visible `Glossary` tab anywhere — authors have to guess that Glossary is hidden inside `Resources` under a collapsed `"Resources & glossary"` section.
- **Evidence:** `win-course-settings.png` shows `General | Player layout | Player settings | Quiz settings | Tracking` on line 1 and `Resources` alone on line 2 (`tab_width = 600.0`, `course_settings.rs:623-634`). `resources_ui.rs:95` wraps both Resources and Glossary inside an `egui::CollapsingHeader::new("Resources & glossary")`.
- **Suggested fix:** Widen Course Settings slightly (e.g. 680 px) or switch to a clean left-hand vertical navigation rail (matching standard desktop settings dialogs), and give `Glossary` its own top-level tab (or label the tab `Resources & Glossary` and expand the content by default instead of nesting a collapsible header inside a dedicated tab).
- **How common:** Common · **Effort:** S · **Confidence:** Sure

### N11 — Time units are inconsistent across panels (`5000 ms`, `4700 ms`, `0:00.0`, and `5.0 s`)
- **Where:** `03-blank-dark.png` (Slide inspector `Duration: 5000 ms` vs Timeline `Duration: 5.0 s`), `06-states-char.png` (`Start (ms): 0 ms`), `10-video-obj.png` (`Trim: 0:00.0` directly above `Cues: 300 ms / 4700 ms / 9100 ms`).
- **What the author would notice:** One panel asks for seconds (`5.0 s`), the next asks for `m:ss.d` (`0:00.0`), and the inspector right next to it asks for raw milliseconds (`5000 ms`, `9100 ms`).
- **Evidence:** M24 converted Timeline durations to seconds (`CHANGELOG.md` / `docs/roadmap.md:261`), and M46 converted Animation durations to seconds (`08-triggers-animate.png`), but Slide Duration (`03-blank-dark.png`), Object Timing Start (`06-states-char.png`), and Video Cues (`10-video-obj.png`) still display and edit raw milliseconds.
- **Suggested fix:** Standardize all author-facing timing controls on seconds (e.g. `5.0 s` or `0:04.7` with `0.1 s` drag steps), keeping milliseconds only in the JSON schema underneath.
- **How common:** Common · **Effort:** S · **Confidence:** Sure

### N12 — Start screen duplicates "Blank" and shows disabled, low-contrast sidebar entries
- **Where:** `crates/ui-egui/src/welcome.rs:438`, `crates/ui-egui/src/file_page.rs:425-434`; screenshot `01-welcome-dark.png`.
- **What the author would notice:** On the Start screen, both the top action (`New blank course`) and the first template card (`Blank`) do the exact same thing, while `Version History…` and `Close` appear as dark-grey-on-teal disabled items in the left column.
- **Evidence:** `01-welcome-dark.png` shows `New blank course` at top left and `Blank — One clean slide ready to author` right below it under `Start from a template`; in the left teal rail, `Version History…` and `Close` are disabled with low contrast against the teal background.
- **Suggested fix:** Remove `Blank` from the `Start from a template` list (leaving the 3 real starter templates, or adding a 4th distinct one like "Compliance Module"), wire `Close` (G16), and give disabled items on the teal File sidebar higher-contrast muted white text.
- **How common:** Common · **Effort:** S · **Confidence:** Sure

### N13 — Bundled library icons cannot be inserted inside Object States
- **Where:** `crates/course/src/model/objects.rs:3253-3299`, `crates/ui-egui/src/ribbon/mod.rs:357,366`.
- **What the author would notice:** When editing a button's `Visited` or `Hover` state on the canvas to add a checkmark or arrow icon, `Insert › Icons` is greyed out with `"Not available inside a state"`.
- **Evidence:** `StateExtraKind` (`objects.rs:3253-3299`) supports `Shape`, `Image`, `Text`, and `Path`, but has no `Icon` variant; `ribbon/mod.rs:357,366` explicitly blocks `UiAction::Icon` whenever `editing_state.is_some()`. Adding a checkmark icon to a Visited button is one of the most common state edits in eLearning (and was Noé's exact example).
- **Suggested fix:** Add an `Icon` variant to `StateExtraKind` (sharing the same icon data and vector renderer as `ObjectKind::Icon`), allow `Insert › Icons` in Edit State mode, and route icon formatting in Edit State to the selected extra.
- **How common:** Common · **Effort:** M · **Confidence:** Sure

### N14 — macOS `.app` bundle still lacks `.ccraft` file association
- **Where:** `scripts/package-macos.sh:17-35`.
- **What the author would notice:** On macOS, double-clicking a saved `.ccraft` project in Finder does not open it in CourseCraft (even though Windows and Linux gained `.ccraft` associations in 0.5.2).
- **Evidence:** `packaging/windows/coursecraft.iss:56-57` and `packaging/linux/coursecraft.desktop:8` register `.ccraft`, but `scripts/package-macos.sh:17-35` writes an `Info.plist` with zero `CFBundleDocumentTypes` or `UTExportedTypeDeclarations` keys.
- **Suggested fix:** Add `CFBundleDocumentTypes` and `UTExportedTypeDeclarations` for `.ccraft` (and handle macOS open-file events in `apps/coursecraft` if eframe/winit doesn't already forward them as args) so Mac users can double-click `.ccraft` projects in Finder.
- **How common:** Common · **Effort:** S · **Confidence:** Sure

### N15 — Bundled example courses ship with accessibility warnings and broken image paths
- **Where:** `examples/healthy-habits/course.json` (`a11y-check` output); `examples/rich-states/course.json:41` (`06-states-char.png`).
- **What the author would notice:** Opening the flagship `Healthy Habits at Work` sample and running Check Course reports 2 accessibility warnings (missing video description on slide `video` and missing hotspot screen-reader labels on `q7`), and opening `examples/rich-states/course.json` shows `"No image yet"` placeholders and `5 warnings` even though the SVG files sit in `examples/rich-states/media/`.
- **Evidence:** `coursecraft-cli a11y-check examples/healthy-habits/course.json` prints 2 warnings (`v_video` has no description; `q7` hotspot areas lack screen-reader labels). `examples/rich-states/course.json:41` sets `"src": "media/char-neutral.svg"` while sibling media loaders index files without a leading `media/` prefix (`apps/coursecraft-cli/src/lib.rs:980-993`), producing `"No image yet"` and `0 errors, 5 warnings` in `06-states-char.png`.
- **Suggested fix:** Add the missing video alt text and hotspot screen-reader labels to `examples/healthy-habits/course.json` so the flagship sample passes `a11y-check` with 0 warnings, and normalize `examples/rich-states/course.json` (and strip any optional `media/` prefix consistently when loading bare JSON courses) so all bundled examples open cleanly.
- **How common:** Common · **Effort:** S · **Confidence:** Sure

### N16 — Focus Order dialog only reorders interactive controls, not reading order for text and images
- **Where:** `docs/ui/feature-parity.md:70`, `win-focus-order.png` (`crates/ui-egui/src/focus_order.rs`).
- **What the author would notice:** Opening Focus Order on a slide with headings, body text, pictures, and 3 buttons shows only the 3 buttons — there is no way to verify or adjust the screen-reader reading order of text and pictures without restacking layers on the timeline.
- **Evidence:** `win-focus-order.png` on `Healthy Habits` slide `welcome` lists only `1. Start the course button`, `2. Listen again button`, `3. Pause narration button`. `docs/ui/feature-parity.md:70` explicitly notes: *"Text and pictures are not listed: the player reads them in drawing order, not `focus_order`"*. For WCAG-audited compliance courses, authors expect one Focus/Reading Order dialog to control both Tab order and screen-reader reading order (plus mark decorative items).
- **Suggested fix:** Extend `focus_order` (or add a slide `reading_order`) in the player's `AccessLayer` and Focus Order window so non-decorative text and pictures appear alongside interactive controls with a quick "Decorative / Hide from screen reader" toggle.
- **How common:** Common · **Effort:** M · **Confidence:** Sure

### N17 — No "Import slides from another CourseCraft project" flow
- **Where:** `crates/ui-egui/src/file_page.rs`, `docs/ui/ribbon.md:77,138`.
- **What the author would notice:** Reusing 5 slides from a previous `.ccraft` course requires launching two separate CourseCraft windows and copy-pasting slides manually, because `File › Import` supports PowerPoint, CSV, Document, and Outline — but not another `.ccraft` file.
- **Evidence:** 0.8.5 enabled cross-project clipboard paste with media (`CHANGELOG.md:15`), which is a great step, yet `Import` (`docs/ui/ribbon.md:77`) still has no `CourseCraft Project (.ccraft)…` option, and only one course can be open per window.
- **Suggested fix:** Add `File › Import › Slides from CourseCraft Project…`, opening a thumbnail picker for scenes/slides in another `.ccraft` or project folder and importing selected slides with their media, fonts, and referenced variables in one undo step.
- **How common:** Common · **Effort:** M · **Confidence:** Sure

### N18 — No "Publish scope" (single scene/slide) or "Save/Import Player preset"
- **Where:** `crates/ui-egui/src/publish.rs`, `docs/ui/feature-parity.md:261`, `docs/ui/shell-panels-dialogs.md:144`.
- **What the author would notice:** Authors cannot publish a single scene for SME review without duplicating and trimming the whole course, nor save a company-branded player configuration (logo, colours, sidebar layout, controls, labels) to reuse across new courses.
- **Evidence:** `publish.rs:1150` always publishes the entire course; `docs/ui/feature-parity.md:261` marks Save/Import player as `🟡 verify` / M43.
- **Suggested fix:** Add a `Publish: Entire course / One scene` selector in Publish and `Save player preset… / Load player preset…` buttons in Course Settings.
- **How common:** Rare · **Effort:** M · **Confidence:** Sure

---

## 5. Suggested Next Milestones

Grouped into 3 prioritized milestones of 6–7 steps each, combining the highest-impact new gaps (`N*`) with the still-open everyday gaps from the old list (`G*`) and tester feedback.

### Milestone A: First-Hour Polish, Visual Bugs & Ribbon Wiring (7 steps)
*Goal: Remove every jarring visual bug and greyed-out built control an author sees in their first 30 minutes.*

1. **Fix dark-mode checkbox/radio visibility (`N01`) and dialog centering (`N02`)** — add visible inactive borders in `design.rs` and fix `Dialog` initial center positioning in `dialog.rs`.
2. **Fix Home ribbon 1440px overflow (`N03`) and canvas zoom HUD z-order (`N04`)** — keep `Preview` and `Player` visible at 1440px and stop the zoom pill painting over dialogs.
3. **Fix Player drawer tab truncation (`N05`) and Start screen without cover image (`N06`)** — fit `Menu / Resources / Glossary / Transcript` cleanly without ellipsis and show a clean start state at `t = 0`.
4. **Polish inspectors & settings (`N08`, `N09`, `N10`, `N11`, `A10`)** — fix `x₂` clipping and demote `ID`, add `Replace…` file pickers on Audio/Video, stop Course Settings tab wrapping and promote Glossary, standardize on seconds, and show Question properties automatically in the right panel on question slides.
5. **Wire the remaining 20 `WIRING_*` ribbon controls (`G07`) and add Check Course to the ribbon (`G08`)** — enable Apply Layout, Quick Styles, Hyperlink, Question Banks, Background Styles, Picture Border/Effects, Video/Audio options, and Question Tools controls, and sync `docs/ui/ribbon.md`.
6. **Shell & first-run cleanup (`G16`, `N07`, `N12`, `N14`)** — wire `File › Close` and `Help › About`, remove duplicate `Blank` template card, avoid warning badge on an empty new slide, and add macOS `.ccraft` file associations in `package-macos.sh`.
7. **Clean up bundled samples (`N15`)** — fix the 2 accessibility warnings in `examples/healthy-habits` and the `media/` prefix in `examples/rich-states`.

### Milestone B: Learner Player & Compliance Essentials (6 steps)
*Goal: Close the high-frequency gaps that compliance, global, and LMS course authors hit before shipping.*

1. **Resume behaviour setting (`G17`)** — add `Always / Prompt / Never` resume mode to `PlayerSettings`, Course Settings, `docs/spec/triggers.md`, LMS bridge, web resume, and a keyboard/screen-reader-accessible learner resume prompt.
2. **Player Text Labels editor (`G18`)** — add a `Text labels` tab in Course Settings to search, edit, reset, and apply language presets to `course.strings` (`CHROME_STRINGS`).
3. **In-app Closed Captions editor (`G24`)** — allow creating, editing, retiming, and exporting `.vtt` caption cues inside CourseCraft synced with audio/video playback.
4. **Preview device sizes, Replay scopes, and Edit Slide (`G20`)** — add Desktop / Tablet / Phone (portrait & landscape) frame toggles, `Replay Slide / Scene / Course`, and an `Edit Slide` button to the Preview window.
5. **SCORM 1.2 `suspend_data` compression (`G03`)** — add deflate+base64url fallback when `cc2:` approaches 4,096 chars so large courses and text-input fields stop silently losing learner progress.
6. **Compressed narration recording (`G23`)** — offer compressed audio encoding (e.g. Opus/AAC/MP3) when saving microphone takes in `record_narration.rs` so `.ccraft` projects don't balloon with raw WAVs.

### Milestone C: Everyday Interactions, States, Accessibility & Onboarding (6 steps)
*Goal: Smooth out daily slide building, reuse across courses, and new-author onboarding.*

1. **Icons inside Object States & Edit State ribbon polish (`N13`, Noé #3)** — add `StateExtraKind::Icon`, enable `Insert › Icons` in Edit State mode, and allow Home ribbon text formatting inside states.
2. **Standalone Hotspot object (`G10`) and Selection Groups (`G11`)** — wire `Insert › Interactive Objects › Hotspot` (rectangle/oval/freeform) and mutually exclusive Selection Groups (button sets) so click-to-reveal and tabbed interactions need far fewer manual triggers.
3. **Preserve interactive `Group` records on clipboard copy/paste (`G13`) & Import Slides from `.ccraft` (`N17`)** — keep button-group metadata/triggers on copy/paste and add a thumbnail slide importer for other `.ccraft` projects.
4. **Numeric question kind & Convert slide to custom question (`G21`)** — add `QuestionKind::Numeric` (exact/range grading + LMS reporting) and wire `Insert › Convert to Custom Question`.
5. **Reading order in Focus Order (`N16`)** — include non-decorative text and pictures in Focus Order with a decorative toggle, matching screen-reader output.
6. **Getting-Started User Guide (`G31`) & EU spell-check dictionaries (`G27`)** — write a concise plain-language author guide for `Help › Guide` and bundle permissive spell-check dictionaries for common European languages (fr, de, es, it, pt, nl).
