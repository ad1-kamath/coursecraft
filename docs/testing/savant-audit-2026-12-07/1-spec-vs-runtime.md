# Runtime spec audit: `docs/spec/triggers.md` and `docs/spec/course-model.md` vs `crates/logic` and `crates/course`

Read-only audit. Paths below are repository paths; code is quoted exactly.

## Findings

### 1. A bank draw at the start of a scene is counted in the previous scene
**Severity:** high  
**Where:** `crates/logic/src/builtins.rs` → `Player::play_scenes`  
**Code:** `let own = ...position(|sc| sc.slides.iter().any(|s| s.id == slide.id)); if own.is_some() { current = own; } current`  
**Why:** A drawn bank slide is never literally in a scene, so `current` only changes on the next real scene slide. If a `draw` slide is the first played slide of a scene, its drawn questions inherit the previous scene, or `None` in the first scene. The spec says “A drawn bank question belongs to the scene it is drawn into.” This corrupts `Scene.*`, `Course.ScenesViewed` and `Scene.TimeSpentMs`.

### 2. Closing a marker can jump slides, then the input keeps running
**Severity:** high  
**Where:** `crates/logic/src/run/mod.rs` → `marker_toggled`, `click`, `close_marker`  
**Code:** `close_marker` ends with `self.process(&mut q, out, trace);`. `marker_toggled` then does `self.st.marker_open = Some(object.to_owned());`. `click` does `if let Some(open) = ... { self.close_marker(...); } let check = self.click_check(id);`  
**Why:** A `marker_closed` trigger can jump to another slide, bumping the epoch. The processing contract says a jump ends the event and drops the rest. Here the code then opens the clicked marker on the new slide, or resolves the click against the new slide.

### 3. Two separate links with the same URL collapse into one
**Severity:** medium  
**Where:** `crates/logic/src/run/mod.rs` → `push_run_links`  
**Code:** `let Some(link) = &run.link else { continue; }; if run.text.is_empty() || out.last() == Some(link) { continue; }`  
**Why:** A no-link run is skipped without clearing `out.last()`. So “link A, plain text, link A” is treated as adjacent and only one target is returned. The spec/comment only merges a link split across adjacent runs; the second link loses its keyboard stop.

### 4. `keyboard_objects()` includes decorative objects
**Severity:** medium  
**Where:** `crates/logic/src/run/mod.rs` → `Player::keyboard_objects`  
**Code:** `is_candidate` and `consider` never test `obj.decorative`.  
**Why:** The spec says “`decorative` objects are never in the list.” `crates/render/src/focus.rs` filters them afterwards, but the public runtime API and any other host receive a decorative button as focusable.

### 5. Drag-and-drop target bounds ignore rotation
**Severity:** medium  
**Where:** `crates/logic/src/lib.rs` → `Player::object_current_bounds`, used by `object_dropped` in `crates/logic/src/run/intersections_drag.rs`  
**Code:** `let w = (obj.frame.w * sample.scale.0).abs(); let h = (obj.frame.h * sample.scale.1).abs();`  
**Why:** No rotation is applied. Course-model says hit testing and drag-and-drop targets use the exact rotated frame. A rotated drop target is therefore tested with its unrotated box.

### 6. A bank slide’s `next_requires` variable is never validated
**Severity:** medium  
**Where:** `crates/course/src/validate/mod.rs` → `check_next_rules`; `Player::validate_slide_errors` bank branch  
**Code:** `for (si, scene) in course.scenes.iter().enumerate()` only. The bank branch returns after `check_slide` / `check_bank_slide`.  
**Why:** Course-model allows `Slide.player.next_requires` on a bank slide. A rule naming a missing variable passes validation, and `Player::can_next` stays false forever because the variable resolves to `None`.

### 7. Templates skip full slide validation
**Severity:** medium (unsure)  
**Where:** `crates/course/src/validate/mod.rs` → template branches  
**Code:** The template branch only checks id, duplicate/collision and `draw`: `if !cx.should_stop() && slide.draw.is_some() { cx.err_at("draw", ...) }`.  
**Why:** A template is a deep clone of a slide, including objects, layers, triggers and question. Invalid content in a template is not reported until it is cloned into a scene. If authoring-only templates are intentionally exempt, this is fine; the spec does not say so.

### 8. Masters accept fields beyond objects, groups and background
**Severity:** medium  
**Where:** `crates/course/src/validate/slides.rs` → `check_master`  
**Code:** It rejects triggers, layers, question, draw, audio/video/Lottie, spotlight and interactive groups, but not `notes`, `cue_points`, `transition`, `revisit`, `player`, `hide_from_menu`, `master` or `uid`.  
**Why:** Course-model says “A master is a slide with objects, groups, and a background only.” Such a master validates.

### 9. State names are not trimmed
**Severity:** medium  
**Where:** `crates/course/src/model/objects.rs` → `StateDef::name`; validation in `crates/course/src/validate/objects.rs`  
**Code:** `pub name: String,` with only `s.name.trim().is_empty()` and a length warning.  
**Why:** Course-model says state names are trimmed. `" foo "` is stored untrimmed; `change_state`, `object_state` and suspend group-state lists compare exactly and miss it.

### 10. Long-tick autoplay desynchronises untrimmed audio/video
**Severity:** medium  
**Where:** `crates/logic/src/run/mod.rs` → `advance` / `start_autoplay`  
**Code:** `let elapsed = ... new.saturating_sub(start_ms); self.start_autoplay(&o.id, elapsed, out);`. `start_autoplay` emits only `Media { Play }` for untrimmed media; Lottie gets `elapsed` and trimmed media gets `MediaSeek`.  
**Why:** With one long tick crossing an autoplay start, an untrimmed clip starts at file 0 while the slide clock is already at `new`. Many small ticks would have played it. The spec stresses the same outcome across tick sizes.

### 11. Trimmed media started while paused loses its trim seek
**Severity:** medium  
**Where:** `crates/logic/src/run/mod.rs` → `play_media`, `set_player_paused`  
**Code:** In `play_media`: `if self.st.player_paused { ... PausedByPlayer; return; }` before the `Media { Play }` and trim `MediaSeek`. On resume, `set_player_paused` emits only `Media { Play }`.  
**Why:** The trim spec requires `MediaSeek { ms: trim.start_ms }` after `Media { Play }` for a trimmed object. A clip triggered while paused resumes at file 0 instead of its trim start.

### 12. The loop guard is per nested queue, not per input
**Severity:** medium  
**Where:** `crates/logic/src/run/mod.rs` → `process`, `process_with_budget`  
**Code:** `fn process(...) { let mut budget = MAX_EVENTS_PER_INPUT; self.process_with_budget(...) }`  
**Why:** Nested queues in `close_marker`, `marker_toggled`, `click`, `background_media_ended` and `seek_base` each get a fresh 1024 budget. The spec says at most 1024 events per input. One input can process several thousand events. It is bounded, but not by the documented cap.

### 13. Question frames: the two specs contradict each other, and invalid frames are not ignored
**Severity:** medium  
**Where:** `docs/spec/triggers.md` Renderer → Question layout; `docs/spec/course-model.md` → Questions; `crates/logic/src/lib.rs` → `sample_question`  
**Quote:** triggers: “The model has no frames for questions.” Model: “`frame` is an optional `{x, y, w, h}` in slide pixels.” Code: `let frame = question.frame.unwrap_or(...)`.  
**Why:** The docs disagree and the code supports frames. The model also says a non-finite or non-positive frame is ignored, but `sample_question` passes it straight into sampling.

### 14. Custom-font uniqueness is stated two different ways
**Severity:** medium  
**Where:** `docs/spec/course-model.md` → Custom fonts; `crates/course/src/validate/mod.rs` → `check_course_fonts`  
**Quote:** “`(family, style, weight)` is unique” and later “`(family, style)` is unique, compared case-insensitively.” Code: `let key = (family.to_ascii_lowercase(), face.style, face.weight_value());`  
**Why:** Two faces of one family/style at different weights are legal in code and the first sentence, forbidden by the second.

### 15. An audio report with no trim end: ignored or warned?
**Severity:** low  
**Where:** `docs/spec/triggers.md` → Media / Interactive video cues; `crates/logic/src/run/mod.rs` → `media_time`  
**Quote:** Media: “an audio object without a trim end is ignored.” Cues §8: “An object that is not an audio or video object with a trim end or cues ... emits `Effect::Warning`.”  
**Why:** The code returns silently. Hosts cannot know which contract to follow.

### 16. Lottie speed: renderer or player?
**Severity:** low  
**Where:** `docs/spec/triggers.md` → Media; `docs/spec/course-model.md` → Lottie animations; `crates/logic/src/run/mod.rs` → `advance_media_clocks`  
**Quote:** triggers: “`tick` advances it ... by `ms` (the renderer applies `speed`).” Model: “The player advances the animation at `elapsed × speed`.” Code: `*clock = clock.saturating_add(u64::from(dt));`  
**Why:** The two specs disagree; the code follows the renderer-applies-speed version.

### 17. Pointer cursor names a master trigger, but masters have no triggers
**Severity:** low  
**Where:** `docs/spec/triggers.md` → Renderer / Slide masters  
**Quote:** “an object with any `click` trigger (on the base slide, a visible layer, or its master)” versus “A master has no triggers”.  
**Why:** The master case cannot exist, and validation rejects master triggers.

### 18. Sampling APIs return samples for hidden objects
**Severity:** medium  
**Where:** `crates/logic/src/lib.rs` → `sample_object`, `sample_master_object`; `crates/logic/src/spotlight.rs` → `spotlight_timed_sample`  
**Code:** `sample_object` checks timing and layer but not `object_state`; `sample_master_object` does not check `start_state`; `spotlight_timed_sample` does not check the spotlight’s own hidden state.  
**Why:** The Spotlight spec says `sample_object` follows the `hidden` state; the master spec says `initial_state: "hidden"` hides master objects. Renderers filter in some paths, but the logic APIs return visible samples for hidden objects.

### 20. Input rules not in the spec
**Severity:** low  
**Where:** `crates/logic/src/run/mod.rs` → `key_is_for_control`, `scroll_panel`  
**Code:** `ObjectKind::ScrollPanel { .. } => arrow || lower == "space",`; `if !self.object_is_live(object) { warn(...); return; }`  
**Why:** The key spec gives ScrollPanel arrows only (Space/Enter are listed for button, checkbox, marker, draggable), so a Space trigger cannot fire while a panel is focused. The Inputs table says `panel_scrolled` simply clamps and stores, but an off-screen panel is rejected with a warning.

### 21. Cue scanning has an undocumented 1 ms backward tolerance
**Severity:** low  
**Where:** `crates/logic/src/run/mod.rs` → `scan_cues`  
**Code:** `if at_ms + 1.0 >= old { ... return (false, false); }` inside `if at_ms < old`.  
**Why:** The spec says any backward report re-arms cues at/after the new position and clears the held cue. A 0.5 ms backward report does neither. The rounding workaround is deliberate but undocumented.

### 22. Review and lightbox clock gaps
**Severity:** low (unsure)  
**Where:** `crates/logic/src/run/navigation.rs` → `enter_lightbox_slide`; `crates/logic/src/run/mod.rs` → `seek`  
**Code:** `enter_slide_inner` sets `self.st.player_paused = false;` but `enter_lightbox_slide` does not. `tick` returns on `self.st.reviewing_from.is_some()`, but `seek` has no such check.  
**Why:** The spec says entering another slide clears the pause flag, and clocks do not advance while reviewing. A lightbox can stay paused; `player_seek` during review can move clocks and fire timeline triggers.

### 23. Exiting the course does not stop slide media
**Severity:** low (unsure)  
**Where:** `crates/logic/src/run/mod.rs` → `Action::ExitCourse`  
**Code:** It stops only background audio: `if self.st.background.playing || self.st.background.paused_by_author { ... Media Stop ... } self.st.exited = true;`  
**Why:** The media spec says exiting a slide sends `Media { Stop }` to every playing or paused media object. Exiting the course leaves slide media running. The host likely tears down, but the runtime contract is incomplete.

### 24. Group layout and slide identity invariants are not validated
**Severity:** medium  
**Where:** `crates/course/src/validate/slides.rs`; `crates/course/src/uid.rs` / `Slide.uid`  
**Why:** Course-model says group members sit on one layer with contiguous z-order and that `Slide.uid` is the stable identity in UUID text form. `check_groups_list` only checks that a group record has a member on its owning layer, and no validation checks uid format or uniqueness. A stray member on another layer is silently ignored by `group_members`; duplicate uids break suspend import pairing.

### 25. Dial angles and negative slider steps are silently repaired
**Severity:** low  
**Where:** `crates/course/src/model/objects.rs` → `deserialize_start_angle`, `deserialize_end_angle`, `deserialize_input_step`  
**Code:** `value.clamp(-360.0, 360.0)` and `.max(0.0)`  
**Why:** Course-model says angles must be within `-360..=360` and step at least zero. Only non-finite values were specified as repaired. Finite bad values are hidden and validation sees the repaired value.

### 26. Choice and video-cue ids are not checked against the id rule
**Severity:** low (unsure)  
**Where:** `crates/course/src/validate/questions.rs` → `check_question`; `crates/course/src/validate/objects.rs` → `check_cues`  
**Code:** Choice ids are only checked for duplicates; cue ids only for empty/duplicate.  
**Why:** Course-model’s IDs section says ids are 1–128 characters of `[A-Za-z0-9_-]`. Pair and region ids are checked, but choice ids (used in SCORM interaction patterns) and cue ids are not.

### 27. Undocumented model fields
**Severity:** low  
**Where:** `crates/course/src/model/objects.rs` and `crates/course/src/model/types.rs`  
**Code:** `FillStyle::Pattern { ... }` and `Picture { tile_scale }`; `Paragraph { bullet, bullet_color, bullet_size, ... }`; `Slide.cue_points` / `Layer.cue_points`; `ObjectKind::Spotlight`  
**Why:** Course-model documents only linear/radial/picture fills, omits the paragraph bullet fields, omits cue points from the Slide/Layer trees, and omits Spotlight from the object-kind table. Hand-writers cannot discover or faithfully round-trip them from the spec.

### 28. Course helper disagrees with the expanded start order
**Severity:** low  
**Where:** `crates/course/src/lib.rs` → `Course::start_index`  
**Code:** `Some(id) => self.slide_index(id)`  
**Why:** The question-bank spec says start index is computed from expanded play order. With a draw before the target, or a draw as `start_slide`, this helper differs from `draw::expanded_start`. The runtime uses the latter; other hosts use this.

### 29. Result/tracking helpers miss bank slides and draw selection
**Severity:** low  
**Where:** `crates/course/src/lib.rs` → `reports_result`, `results_slides`, `has_graded_questions`  
**Code:** `reports_result`/`results_slides` walk `self.slides()` (scene slides only); `has_graded_questions` checks any bank question, not the drawn set.  
**Why:** A drawn bank question with an enabled `submit_results` trigger reports at runtime but is invisible to these helpers and validation. A mixed bank can also be called “graded” when the draw yields no graded question.

## Ranked top 10

1. **Bank draw at the start of a scene counted in the previous scene** (high) — wrong `Scene.*`, `Course.ScenesViewed`, time tracking.
2. **Marker close can jump slides, then the input keeps running** (high) — violates the jump-ends-event rule.
3. **Decorative objects appear in `keyboard_objects()`** (medium) — spec says never; only the renderer filters.
4. **Separate same-URL links collapse into one focus target** (medium) — keyboard users lose a link.
5. **Rotated drag-and-drop targets use unrotated bounds** (medium) — contradicts exact rotated-frame hit testing.
6. **Bank slide `next_requires` variable never validated** (medium) — Next can stay locked forever.
7. **Long-tick autoplay desynchronises untrimmed audio/video** (medium) — single long tick differs from many small ones.
8. **Trimmed media started while paused loses its trim seek** (medium) — resumes at file 0.
9. **State names are not trimmed** (medium) — exact lookups miss `" foo "`.
10. **Loop guard is per nested queue, not per input** (medium) — the documented 1024 cap is not enforced globally.
