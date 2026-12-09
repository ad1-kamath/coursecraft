# Claude's verification of the SubQ Savant audits (2026-12-07)

Checked each finding against `main` (b7a5a934). Verdicts: **Yes** (real, as described), **Partly**
(real, but details or severity are off), **No** (not true), **Likely** (code reading supports it, not
run). Severity is mine: **H** = authors or learners hit it, **M** = less common path or a misleading
doc, **L** = rare, cosmetic or docs-only.

## Report 1: spec vs runtime

| # | Claim | Verdict | Sev | Evidence |
|---|---|---|---|---|
| 1 | Bank draw at the start of a scene counts in the previous scene | Yes | M | `logic/src/builtins.rs:53-69` `play_scenes` keeps `current` from the previous real slide; drawn bank slides are in no scene (`draw.rs:41-67`) |
| 2 | Closing a marker can jump slides, then the click keeps going | Yes | M | `run/mod.rs:2400-2404` and `:2937-2942`: no epoch check after `close_marker` (needs a `marker_closed` trigger that jumps) |
| 3 | "Link A, text, link A" gives one focus stop | Yes | L | `run/mod.rs:145-155` plain runs are skipped without breaking the run |
| 4 | `keyboard_objects()` includes decorative objects | Partly | L | no filter in `run/mod.rs:2689+`; the renderer filters (`render/src/focus.rs:348`), so learners are fine; API only |
| 5 | Rotated drop targets use the unrotated box | Yes | L | `logic/src/lib.rs:2620-2621, 2648-2651` |
| 6 | Bank slide `next_requires` never validated | Yes | L | `validate/mod.rs:1309` loops scenes only; bank branch returns at `:298` |
| 7 | Templates skip full validation | Yes | L | `validate/mod.rs:826-859` id and draw only; content is checked once a slide is made from it |
| 8 | Masters accept extra fields | Yes | L | `validate/slides.rs:338+` checks triggers/layers/question/draw/objects/background only |
| 9 | State names not trimmed | Partly | L | commands trim (`engine/.../object_states.rs:15`); only hand-written JSON can hold `" foo "` |
| 10 | Long tick: untrimmed autoplay starts at 0 | Yes | L | `run/mod.rs:3697-3715` seeks only trimmed media |
| 11 | Trimmed media started while paused loses its trim seek | Yes | L | `run/mod.rs:1849-1853` returns before the seek; resume (`:1913-1918`) sends Play only |
| 12 | Loop guard per nested queue | Yes | L | fresh `MAX_EVENTS_PER_INPUT` per `process` call; still bounded |
| 13 | Question frame docs disagree; bad frames not ignored | Partly | L | `triggers.md:752` is stale (frames exist); renderer ignores bad frames (`render/src/compose.rs:2828`), only `sample_question` doesn't |
| 14 | Font uniqueness stated two ways | Yes | L | `course-model.md:334` vs `:335` |
| 15 | Audio report without trim end: ignored vs warning | Likely | L | doc wording only |
| 16 | Lottie speed: renderer vs player | Likely | L | doc wording only |
| 17 | Pointer cursor mentions master triggers | Likely | L | doc wording only |
| 18 | Sampling returns hidden objects | Partly | L | `lib.rs:2270+` has no hidden check, but renderers filter and the runtime spotlight path checks (`spotlight.rs:776`) |
| 20 | ScrollPanel Space key / off-screen panel rule undocumented | Yes | L | `run/mod.rs:986` |
| 21 | 1 ms backward cue tolerance undocumented | Yes | L | `run/mod.rs:1631` |
| 22 | Lightbox keeps pause; seek during review | Yes | L | `navigation.rs:409+` no `player_paused` reset; `seek` (`run/mod.rs:3760`) has no review check |
| 23 | Exit course leaves slide media playing | Yes | L | `run/mod.rs:~1405-1414` stops background audio only |
| 24 | Group layer and slide uid not validated | Yes | L | no uid check in `course/src/validate` |
| 25 | Dial angles / slider step silently clamped | Yes | L | `model/objects.rs:977, 989` |
| 26 | Choice and cue ids skip the id rule | Likely | L | duplicates checked only |
| 27 | Undocumented model fields | Partly | L | Pattern is mentioned in course-model.md; others likely missing |
| 28 | `Course::start_index` ignores draws | No (not a bug) | – | only the editor host uses it (`control/src/host.rs:304, 418`) to pick a slide to edit |
| 29 | Result helpers miss bank slides | Likely | L | `course/src/lib.rs:489-522` walk scene slides |

## Report 2: drag and drop

| # | Claim | Verdict | Sev | Evidence |
|---|---|---|---|---|
| D1 | Two items with one target + "one per target" = impossible question, no warning | Yes | H | `validate/questions.rs:107-122` no check; runtime bumps the other item |
| D2 | Drag fields allowed on other kinds | Yes | L | only freeform checks (`questions.rs:238-241`) |
| D3 | Drop target inside an interactive group can't take pointer drops | Yes | M | `course/src/lib.rs:793-794` doesn't exclude targets; `render/src/view.rs:782` matches the remapped id |
| D4 | Switching to Drag and drop can make Submit the drag item | Yes | H | `engine/.../question.rs:~983` first base object; no placeholders on `set_kind` |
| D5 | Item can't be changed; last item can't be removed | Yes | H | row label only; `remove_drag_item` refuses the last |
| D6 | "+ Add item" picks objects itself; wrong disabled reason | Yes | H | `ui-egui/src/question.rs` `new_drag_pair` |
| D7 | Retarget/remove leaves old target as a distractor | Partly | L | true (`question.rs:1589, 1614`), but distractors are allowed; mainly the 20 cap |
| D8 | `drop_states_on_submit` survives kind change; no checkbox | Partly | M | editor resets it (`ui-egui/src/question.rs:265`), engine `clear_kind_payload` doesn't; no checkbox: yes |
| D9 | Stale drop_correct/incorrect when only one state exists | Yes | L | `intersections_drag.rs:287-290` |
| D10 | Retry/resume keep drop states but lose drops | Likely | M | `retry_quiz` clears drops and saved slides, not object states (`questions.rs:510-531`) |
| D11 | Hidden/disabled drag items still work | Yes | M | `intersections_drag.rs:~108-120` no live/disabled check |
| D12 | Keyboard target list unfiltered | Yes | L | `render/src/focus.rs:759-769` |
| D13 | Question timing doesn't gate drag items | Yes | L | no timing check in `drag_dropped`; unclear if intended |
| D15 | Drag items in a scroll panel ignore scroll/clip | Yes | L | `compose.rs:4210` retarget runs before `apply_panels` (`:4215`) |
| D16 | Dropped item can sit under the prompt/layers | Yes | M | `compose.rs:4184-4192` drag items pushed before question and layers |
| D17 | Review: drag item has two focus stops | Likely | L | |
| D18 | Click with no movement sends a drop | Yes | L | `render/src/view.rs:488` threshold only for draggables |
| D19 | Default Drag and drop question fails the accessibility audit | Likely | M | target shape has no text/description; `audit.rs:1369` treats targets as controls |
| D20 | Announcements break if a translation swaps placeholders | Yes | L | `render/src/access.rs:1372-1380` |
| D21 | Drag editor strings bypass `tl!` | Yes | L | `ui-egui/src/question.rs:2226, 2238, 2250` |
| D22 | `is_question_object` ignores the id | Yes | L | `ui-egui/src/question.rs:392-394` |
| D23 | Silent 20-target cap; no canvas outline | Yes | L | |

## Report 3: UI docs vs code

| # | Claim | Verdict | Sev | Evidence |
|---|---|---|---|---|
| F1 | Apply Layout, Quick Styles, Hyperlink, Question Banks, Background Styles ✅ in docs, disabled in code | Yes | M | `ribbon/spec.rs` `NotYet(WIRING_*)` |
| F2 | Video/Audio Tools options ✅ but disabled | Yes | M | 8 `NotYet(WIRING_MEDIA)` / media-preview items |
| F3 | Question Tools Feedback/Results/Score/Attempts ✅/🟡 but disabled | Yes | M | 4 `NotYet(WIRING_QUESTION)` |
| F4 | Picture Tools statuses wrong | Yes | L | `spec.rs:3075-3080` |
| F5 | Edit Question marked ⛔ but works | Yes | L | `spec.rs:3660` |
| F6 | Preview Inspect ⛔ in one doc, ✅ in another | Yes | L | |
| F7 | Theme Fonts dialog marked ⛔ but built | Likely | L | |
| F8 | Start Section reason stale | Partly | L | `start_slide` exists; a scene-level start doesn't |
| F9 | Stale notes in panels.md etc. | Likely | L | |
| F10 | Timeline/shortcut claims | Likely | L | |
| F11 | Stale feature-parity rows | Likely | L | |
| F12 | Course Map zoom/fit ✅ but no zoom code | Yes | M | no "zoom" in `course_map.rs` |
| F13 | Scenes panel combo ✅ but no combo | Yes | M | no `ComboBox` in `slides.rs` |
| F14 | Closed panels can't be reopened with the ribbon on | Partly | M | View menu hidden when the ribbon shows (`lib.rs:4141`); ribbon lists 7 panels only; Command Search can still open any panel (`command_search.rs:570`) |
| F15 | Shell doc layout out of date | Likely | L | |
| F16 | Timeline row menu items missing | Likely | L | |
| F17 | Untranslated strings | Yes | M | e.g. `layers.rs:432`, `main.rs:851, 866`, `question.rs:2483, 2536`, `dialog.rs:392` (`Form::row` never translates) |
| F18 | Joined sentences and hand-made plurals | Yes | L | `alt_text.rs:659` |

## Report 4: feedback triage

Mostly a summary of existing notes, so few code checks apply. Corrections:
- **G1 (Windows installer)**: already fixed. The release workflow builds a `-setup.exe` installer (`.github/workflows/release.yml:12, 60`). Not a to-do.
- **B7 (first-slide Play button)**: already fixed. The web player has a start gate with a Play button (`apps/coursecraft-player/src/a11y.rs:68`).
- **A5 (#25) and A6 (#10)**: parked on purpose (need a sample file / the reporter).
- **D1 (gradient third stop)**: the model holds any number of stops and M26 added tests; low risk.
- **C6 (question editor on the right)**: the Question panel is a bottom tab (`dock.rs:133`); the full question form is still M41. Still open as a wish, not a bug.
- **I1 (two different feature totals)**: yes, `roadmap.md:383` is stale.
- A1, A2, B1, B3, I2: real and already in the saved web object/video batch.
