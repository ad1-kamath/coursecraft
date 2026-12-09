# Drag-and-drop question feature audit

Read-only audit. No files were changed. I read the bundled sources and, from the worktree, the surrounding files needed to check the claims: `crates/logic/src/lib.rs`, `crates/logic/src/run/navigation.rs`, `crates/logic/src/run/layers_states.rs`, `crates/lms/src/bridge.rs`, `crates/lms/src/lrs.rs`, `crates/render/src/focus.rs`, `crates/render/src/compose.rs`, `crates/course/src/audit/tests.rs` and `crates/ui-egui/src/tests.rs`.

**Overall:** the core `drag_dropped` placement contract is implemented faithfully. The serious problems are in authoring and state lifecycle: kind switching can hijack the Submit button, the drag item's identity cannot be edited, a shared target with the default `one_per_target` is silently impossible, and `drop_correct` / `drop_incorrect` states outlive the drops they describe.

---

## 1. Course model and validation

### D1 · Two drag items may share one correct target while `one_per_target` is true, making the question impossible

- **Severity:** high
- **Where:** `crates/course/src/validate/questions.rs` › `check_drag_drop`; `crates/course/src/model/questions.rs` › `Question`; `crates/logic/src/run/intersections_drag.rs` › `drag_dropped`; `crates/logic/src/run/questions.rs` › `grade_answer`
- **Code:**
```rust
// model: the default is true
#[serde(default = "yes", skip_serializing_if = "is_true")]
pub one_per_target: bool,
```
```rust
// runtime: a second item on the same target bumps the first one home
let bumped: Vec<String> = if one_per_target {
    self.st
        .drops
        .iter()
        .filter(|(other, sitting)| other.as_str() != item && sitting.as_str() == target_id)
        .map(|(other, _)| other.clone())
        .collect()
} else {
    Vec::new()
};
```
```rust
// grading: every item must be on its own target
let correct = question.drag_items.iter().all(|drag| {
    drops.get(&drag.item).map(String::as_str) == Some(drag.target.as_str())
});
```
- **Why it matters:** If two items have the same correct target, dropping the second bumps the first home; dropping the first again bumps the second. Only one can ever stay, so the `all` check can never pass. `one_per_target: false` makes the same design valid, so this is a conditional error that validation never reports. The editor lets the author create it with two clicks.

### D2 · Kind-specific drag payload is not rejected on other question kinds

- **Severity:** low
- **Where:** `crates/course/src/validate/questions.rs` › `check_question`; `crates/engine/src/commands/question.rs` › `clear_kind_payload`
- **Code:**
```rust
// Only freeform explicitly checks the drag fields
if !q.drag_items.is_empty() {
    cx.err("freeform must not have drag items");
}
if !q.drop_targets.is_empty() {
    cx.err("freeform must not have drop targets");
}
```
- **Why it matters:** A course written by JSON or an importer can carry `drag_items`, `drop_targets`, `drop_states_on_submit` and the drag options on a multiple-choice question. Validation accepts them, the runtime ignores them, and they stay in the file. If the author later switches that question to Drag and drop, the hidden payload becomes live.

### D3 · A drop target that is a member of an interactive group stops accepting pointer drops

- **Severity:** medium
- **Where:** `crates/course/src/lib.rs` › `is_disallowed_interactive_group_member`; `crates/render/src/compose.rs` › `compose_inner` and `remap_interactive_group_hits`; `crates/render/src/view.rs` › `top_drop_target`
- **Code:**
```rust
// Validation forbids the hotspot image and drag items, but not drop targets
question.is_some_and(|q| {
    q.hotspot_image.as_deref() == Some(obj.id.as_str())
        || q.drag_items.iter().any(|d| d.item == obj.id)
})
```
```rust
remap_interactive_group_hits(player, &mut items);
```
```rust
// target lookup compares against the already-remapped hit
matches!(&item.hit, Hit::Object(id) if targets.iter().any(|target| target == id))
```
- **Why it matters:** Validation accepts a drop target inside an interactive group. Composition then remaps its hit to the group id, which is never in `drop_targets`, so pointer drops never land on it. The keyboard path uses `object_current_bounds` and can still drop there, so pointer and keyboard disagree. Either the group-member rule or the hit remapping must exclude drop targets.

---

## 2. Engine commands and kind defaults

### D4 · Switching a question to Drag and drop can turn the Submit button into a drag item, and `question.set_kind` adds no placeholder objects

- **Severity:** high
- **Where:** `crates/engine/src/commands/question.rs` › `apply_question_kind` and `question_set_kind`; contrast `question_insert`
- **Code:**
```rust
let item_id = by_name("Drag me")
    .or_else(|| base_objects.first().map(|o| o.id.clone()))
    .ok_or_else(|| EngineError::Invalid("drag_drop requires a drag item".into()))?;
let target_id = by_name("Drop target")
    .or_else(|| {
        base_objects
            .iter()
            .map(|o| o.id.clone())
            .find(|id| id != &item_id)
    })
```
```rust
// question_set_kind: no ensure_question_support
apply_question_kind(&slide.objects, q, kind)?;
```
```rust
// question_insert does it the safe way
ensure_question_support(slide, kind, &theme);
...
apply_question_kind(&slide.objects, &mut question, kind)?;
```
- **Why it matters:** A question slide normally has a Submit button among its base objects. Switching kind picks the first base object, which is often Submit. A press on a drag item starts an `ItemDrag`, and release sends `drag_dropped`, not `click` (`crates/render/src/view.rs`), so the Submit button's click trigger never fires again. The question becomes unsubmittable. The UI has no item picker to undo it (D5). On a slide with fewer than two base objects the kind switch simply errors, while `question.insert` would have added placeholders. The existing test `switching_question_kind_to_drag_drop_shows_form_and_updates_target` checks only the target, not the item.

### D5 · A drag item's identity is read-only, and the last item cannot be removed

- **Severity:** high
- **Where:** `crates/ui-egui/src/question.rs` › `show_drag_drop`; `crates/engine/src/commands/question.rs` › `question_remove_drag_item`
- **Code:**
```rust
// the row shows the item as a label and offers only a target combo and trash
ui.label(format!("{} →", obj_name(&d.item)));
```
```rust
if q.drag_items.len() <= 1 {
    return Err(bad(C, "drag_drop needs at least one drag item"));
}
```
- **Why it matters:** There is no control to change which object is the item. If the item is wrong (Submit, a label, a hidden object), the author must remove the row. With one item the trash is disabled, so the only escape is to add a second item first, which may itself be disabled, or delete the whole question. That is a complete dead end.

### D6 · `+ Add item` silently chooses arbitrary objects, and its disabled reason is wrong at the cap

- **Severity:** high
- **Where:** `crates/ui-egui/src/question.rs` › `show_drag_drop` and `new_drag_pair`
- **Code:**
```rust
let new_pair = new_drag_pair(&available_new_items, &target_candidates);
let can_add = n < 20 && new_pair.is_some();
if crate::quiet_button_enabled(
    ui,
    crate::tl!("+ Add item"),
    crate::QuietTone::Accent,
    can_add,
    crate::tl!("Add at least 2 objects on the slide to create drag items (max 20)"),
)
```
```rust
pub(crate) fn new_drag_pair(items: &[String], targets: &[String]) -> Option<(String, String)> {
    items.iter().find_map(|item| {
        targets.iter().find(|t| *t != item).map(|target| (item.clone(), target.clone()))
    })
}
```
- **Why it matters:** On a fresh Drag and drop question the first enabled press makes the "Drop target label" a drag item targeting the existing target; because `one_per_target` defaults true, that immediately creates D1. A later press can make the Submit button a drag item, creating D4. The author is never asked which object to use. At 20 items, or when all objects are already items/targets, the tooltip still says "Add at least 2 objects", which is misleading.

### D7 · Retargeting or removing an item leaves its old target behind as a distractor

- **Severity:** medium
- **Where:** `crates/engine/src/commands/question.rs` › `question_update_drag_item`, `question_remove_drag_item`
- **Code:**
```rust
drag.target = target.clone();
if !q.drop_targets.contains(&target) {
    if q.drop_targets.len() >= 20 {
        return Err(bad(C, "cannot exceed 20 drop targets"));
    }
    q.drop_targets.push(target);
}
```
```rust
q.drag_items.remove(pos); // drop_targets untouched
```
- **Why it matters:** Every retarget adds the new target and keeps the old one. The old target remains a valid drop target, so learners can drop items there and be graded wrong, while the author sees it only as another checked row. After enough edits the 20-target cap is reached and changing to a new target fails; the old targets must be unchecked by hand.

### D8 · `drop_states_on_submit` survives kind changes and has no editor control

- **Severity:** medium
- **Where:** `crates/engine/src/commands/question.rs` › `clear_kind_payload`; `crates/ui-egui/src/question.rs` › `show_drag_drop`
- **Code:**
```rust
fn clear_kind_payload(q: &mut Question) {
    ...
    q.snap_to_center = true;
    q.return_if_wrong = false;
    q.one_per_target = true;
    q.correct_when = None;
}
```
- **Why it matters:** `drop_states_on_submit` is the one drag option not reset when the question kind changes. Switching away from Drag and drop and back silently restores it. The editor buffers and writes it (`QuestionState::to_question`) but `show_drag_drop` never draws a checkbox for it, so the author cannot see or change it. Imported courses can carry it invisibly.

---

## 3. Runtime, grading and scoring

### D9 · A drag item can keep a stale `drop_correct` / `drop_incorrect`

- **Severity:** medium
- **Where:** `crates/logic/src/run/intersections_drag.rs` › `set_drop_state` and `drag_dropped`
- **Code:**
```rust
let applies = match correct {
    Some(_) => object.has_state(want),
    None => matches!(current, Some("drop_correct" | "drop_incorrect")),
};
if applies {
    self.set_state(item, want, q, out);
}
```
```rust
let states_now = !question.drop_states_on_submit;
...
if states_now {
    self.set_drop_state(item, Some(on_own), q, out);
}
```
- **Why it matters:** If an item defines only `drop_correct`, dropping it on a wrong target asks for `drop_incorrect`; that state is absent, so nothing changes and the item keeps `drop_correct`. The same happens in reverse with only `drop_incorrect`. With `drop_states_on_submit`, moving an item after a submit leaves the old state until the next submit. The visual feedback then contradicts where the item actually sits.

### D10 · Retry and resume keep drop states but lose the drops they describe

- **Severity:** medium
- **Where:** `crates/logic/src/run/questions.rs` › `retry_quiz`; `crates/logic/src/suspend/v2.rs` › object-state encoding; `crates/logic/src/lib.rs` › `PlayerState.drops`
- **Code:**
```rust
self.st.drops.clear();
self.st.last_response = None;
// object_offsets and drop_correct / drop_incorrect states are not reset here
```
```rust
// v2 writes object states, including drop_correct / drop_incorrect
let Some(slide_states) = st.object_states.get(&slide.id) else { ... };
...
diffs.push((obj_idx as u64, state_idx));
```
```rust
/// Runtime-only: drag item id → drop target id. Positions live in `object_offsets`.
#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
pub drops: BTreeMap<String, String>,
```
- **Why it matters:** Drops and offsets are deliberately runtime-only, but `drop_correct` / `drop_incorrect` are ordinary durable object states. After a Retry or a suspend/resume, items can be back at their authored positions while still painted as correct/incorrect. On Retry, a normal re-entry clears offsets, but nothing clears the states because `revisit: auto` keeps object states. A resumed unlocked question can show a drop state with no drop recorded, and a resumed review slide has the state but no restored answer.

### D11 · Hidden or disabled drag items are still keyboard stops, draggable and gradeable

- **Severity:** medium
- **Where:** `crates/render/src/focus.rs` › `question_controls`; `crates/render/src/compose.rs` › `retarget_question_hits`; `crates/logic/src/run/intersections_drag.rs` › `drag_dropped`; contrast `object_dropped` in the same file
- **Code:**
```rust
QuestionKind::DragDrop => question
    .drag_items
    .iter()
    .filter(|d| !is_decorative(slide, &d.item))
    .map(|d| FocusTarget::DragItem(d.item.clone()))
    .collect(),
```
```rust
// drag_dropped checks existence, layer and frame, but not liveness or state
let Some((object, layer)) = slide.object(item) else { ... };
```
```rust
// draggable objects do get the check
if !self.object_is_live(object_id) { ... return; }
if self.object_state(object_id) == Some("disabled") ... { return; }
```
- **Why it matters:** A drag item that is hidden, outside its timing window, or scrolled out of a panel still gets a focus stop and an accessibility node. Enter starts a drag, and the runtime records the drop because it never checks liveness. A `disabled` item still shows the Grab cursor and can be dropped. The draggable-object path handles both correctly, so this is a drag-question-only gap.

### D12 · Pointer drops reach targets the pointer path cannot see; keyboard targets are unfiltered

- **Severity:** medium
- **Where:** `crates/render/src/focus.rs` › `open_targets`; `crates/logic/src/lib.rs` › `object_current_bounds`
- **Code:**
```rust
fn open_targets(player: &Player<'_>) -> Vec<String> {
    if player.question_locked() {
        return Vec::new();
    }
    player
        .current_slide()
        .and_then(|s| s.question.as_ref())
        .filter(|q| q.kind == QuestionKind::DragDrop)
        .map(|q| q.drop_targets.clone())
        .unwrap_or_default()
}
```
```rust
// object_current_bounds checks timing / hidden / layer, but not panel viewport
let sample = self.sample_object(object_id)?;
```
- **Why it matters:** The keyboard cycle lists every drop target, including hidden ones and ones outside their timing window. `drop_position` then returns `None`, and `handle_drag_keys` cancels the drag silently. A target clipped out of a scrolling panel still has bounds, so the drop is accepted even though the learner cannot see it. The pointer path filters through composed hit testing, so the two input paths behave differently.

### D13 · Question timing does not gate drag items, drop targets, drag input or submit

- **Severity:** medium (unsure whether question timing is intended to cover object-based question controls)
- **Where:** `crates/logic/src/lib.rs` › `sample_question`; `crates/logic/src/run/intersections_drag.rs` › `drag_dropped`; `crates/render/src/focus.rs` › `question_controls`; `crates/engine/src/autopilot.rs` › `question_ready_ms`
- **Code:**
```rust
/// Sample the current slide question's entrance on the base timeline, over its
/// `frame` (the whole slide when it has none). `None` while the answer rows
/// are not on screen: before `timing.start_ms`, after `timing.end_ms`, or while
/// a layer hides base objects.
pub fn sample_question(&self) -> Option<ObjectSample> {
```
```rust
// drag_dropped has no question timing check
if self.question_locked_on_slide(slide) { ... }
```
- **Why it matters:** With `question.timing.start_ms` set, the prompt is hidden but the drag items, drop targets and Submit button remain active. The learner can answer before the question appears. Autopilot's `question_ready_ms` also ignores question timing and only waits for object/target/Submit start times. The spec's timing paragraph is written around `select_choice` and "answer rows", so whether this is intended for Drag and drop is unclear, but the current split between hidden prompt and live controls is inconsistent.

### D14 · `drag_dropped` contract check

The main rules are followed:

| Spec rule | Result |
|---|---|
| Unknown item / wrong kind / locked question → warning, nothing changes | followed (`intersections_drag.rs` 100–115) |
| Non-finite x or y → warning | followed (116–119) |
| Finite coordinates clamped to `[0, slide width] × [0, slide height]` | followed (140–143) |
| Target not in `drop_targets` treated as none | followed (144–146) |
| Dropped on none → home, drop removed, offset cleared | followed (`send_home`, 250–260) |
| `return_if_wrong` on a wrong target → home, occupant stays | followed (164–167) |
| `one_per_target` bumps the other item, item-id order | followed (206–236) |
| Snap / free offset formula | followed (190–201) |
| `item_dropped` for the moved item first, then returned items | followed (222–236) |
| Recorded drop queues `dropped_on {object, target}` | followed (240–246) |

The gaps are outside that block: item/target liveness and disabled state (D11), question timing (D13), and stale drop states (D9).

---

## 4. Renderer, hit testing, keyboard and accessibility

### D15 · Drag items and hotspot images inside a scrolling panel ignore the panel's scroll and clipping

- **Severity:** medium
- **Where:** `crates/render/src/compose.rs` › `compose_inner` and `apply_panels`
- **Code:**
```rust
retarget_question_hits(player, &mut items);
retarget_review_hits(player, &mut items);
...
apply_panels(player, slide, &mut items, layers_start);
```
```rust
for item in items.iter_mut() {
    let Hit::Object(id) = &item.hit else {
        continue;
    };
```
- **Why it matters:** Retargeting turns a drag item's hit into `Hit::DragItem` (and a hotspot image's into `Hit::HotspotImage`) before panels run. `apply_panels` therefore skips them: no `-offset` translation and no `clip_rect`. A drag item that is a child of a scrolling panel draws and hit-tests outside the viewport and does not move with the scroll, contrary to the panel rules. State extras share the parent hit and are skipped too.

### D16 · A dropped item does not paint above everything

- **Severity:** low-medium
- **Where:** `crates/render/src/compose.rs` › `compose_inner`
- **Spec:** `docs/spec/triggers.md` › Renderer: "A dropped item paints above everything."
- **Code:**
```rust
items.extend(drag);
...
// 2. Question prompt + response rows
push_question_items(player, slide, base_hidden, &mut items);
// 3. Visible layers ...
push_layer_items(...);
```
- **Why it matters:** Drag items are lifted to the end of the base block only. The question prompt and every visible layer are painted after them, and `hit_test` follows the same order. A dropped item under a layer or the prompt is covered and cannot be picked up again. While dragging it is lifted above everything, so the problem appears only after release.

### D17 · In review, a drag item gets two focus stops, and one of them can send a click

- **Severity:** low-medium
- **Where:** `crates/render/src/focus.rs` › `is_control_object`, `question_controls`, `activate`
- **Code:**
```rust
fn is_control_object(player: &Player<'_>, slide: &Slide, id: &str) -> bool {
    if player.question_locked() {
        return false;
    }
```
```rust
// question_controls still adds the DragItem stop in review
QuestionKind::DragDrop => question
    .drag_items
    .iter()
    .filter(|d| !is_decorative(slide, &d.item))
    .map(|d| FocusTarget::DragItem(d.item.clone()))
    .collect(),
```
```rust
// activate's review guard lists DragItem, but not Object
if player.is_reviewing()
    && matches!(self.focused.as_ref(), Some(FocusTarget::Choice(_) | ... | FocusTarget::DragItem(_)))
{
    return;
}
...
_ => inputs.push(Input::Click { object: id }),
```
- **Why it matters:** A drag item that is also a normal object (the default "Drag me" button) appears twice: once as `FocusTarget::Object` and once as `FocusTarget::DragItem`. The `Object` stop is not covered by the review guard, so Enter sends a click for a locked question, which can run the object's click triggers. The spec says reviewed answers are read-only.

### D18 · A pointer click on a drag item with no movement still sends a drop

- **Severity:** low-medium (unsure whether intended)
- **Where:** `crates/render/src/view.rs` › `PointerState::handle_event`, primary release
- **Code:**
```rust
let moved = (drag.current - drag.press).length() > 3.0;
if is_draggable && !moved {
    // A press on a draggable object with <= 3 px movement stays an ordinary click.
    out.push(Input::Click { object: drag.item });
} else if is_draggable {
    ...
} else {
    emit_drag_drop(drag, *pos, t, items, &self.drop_targets, covered, out);
}
```
- **Why it matters:** Draggable objects have a 3 px click threshold; drag question items do not. A plain click on an item always sends `drag_dropped`, which can bump another item, send a wrong drop home under `return_if_wrong`, or emit a spurious `item_dropped`. The spec only says a press starts a drag, so whether a no-movement release should count as a drop is unclear.

### D19 · The default Drag and drop question fails the accessibility audit

- **Severity:** medium
- **Where:** `crates/engine/src/commands/question.rs` › `ensure_question_support` (DragDrop arm); `crates/course/src/audit.rs` › `check_control_name` / `is_interactive`
- **Code:**
```rust
// generated drop target: a shape with no text and no description
kind: ObjectKind::Shape {
    shape: ShapeKind::RoundedRectangle,
    fill: theme.accent.clone(),
    ...
    text: None,
},
...
description: None,
```
```rust
// audit treats every drop target as an interactive control
if !has_label(object) && !has_description(object) {
    self.push(
        AuditSeverity::Error,
        "control-name",
        ...
        "The interactive object has no label.",
```
- **Why it matters:** `is_question_target` includes `drop_targets`, so the default target shape is audited as an unlabeled control and reported as an error. The visible "Drop here" text is a separate text object, not the target's accessible name. A fresh drag-and-drop question therefore starts with an audit error. The same independence means moving the target leaves its label behind.

### D20 · Drag live-region announcements break when a translation reorders `{label}` and `{target}`

- **Severity:** low
- **Where:** `crates/render/src/access.rs` › `split_on_label`
- **Code:**
```rust
let Some(label_at) = template.find("{label}") else { ... };
let Some(after_label) = template.get(label_at.saturating_add(7)..) else { ... };
let Some(target_at) = after_label.find("{target}") else { ... };
```
- **Why it matters:** `fill` substitutes placeholders anywhere, and the localisation contract only requires the same placeholder set, so a valid translation may put `{target}` before `{label}`. `split_on_label` then returns no target and the "picked up / over target / dropped" announcements disappear. The code comment assumes reordering cannot happen, but nothing enforces it.

### D21 · Drag-editor strings bypass `tl!`

- **Severity:** low
- **Where:** `crates/ui-egui/src/question.rs` › `show_drag_drop`, `question_kind_name`
- **Code:**
```rust
ui.checkbox(&mut snap, "Snap to center")
ui.checkbox(&mut ret, "Return if wrong")
ui.checkbox(&mut one, "One per target")
ui.label(RichText::new("Drop targets").strong());
.on_disabled_hover_text("Required because a drag item targets this object");
```
- **Why it matters:** The adjacent `+ Add item` reason goes through `tl!`, but these labels and tooltips are hard-coded English, so they never follow the course language. `question_kind_name` also returns raw English names. AGENTS.md says every user-facing string goes through `tl!`.

### D22 · `is_question_object` ignores the object id

- **Severity:** low
- **Where:** `crates/ui-egui/src/question.rs` › `is_question_object`; used by `crates/ui-egui/src/properties/mod.rs`
- **Code:**
```rust
pub(crate) fn is_question_object(slide: &Slide, _obj_id: &str) -> bool {
    slide.question.is_some()
}
```
- **Why it matters:** The function is documented as checking whether an object is part of the question (hotspot image, drag item or target, submit control), but it returns true for every object on any question slide. The inspector therefore shows the whole Question section for unrelated selections such as a background shape.

### D23 · Drop-target authoring has a silent cap and no canvas affordance

- **Severity:** low
- **Where:** `crates/ui-egui/src/question.rs` › `show_drag_drop`; `crates/ui-egui/src/canvas/mod.rs` › hotspot overlay call
- **Code:**
```rust
if updated_targets.len() < 20 {
    updated_targets.push(o.id.clone());
    targets_changed = true;
}
```
```rust
// canvas/mod.rs only draws hotspot regions
if !base_hidden && let Some(ref q) = slide.question && q.kind == QuestionKind::Hotspot {
    draw_hotspot_regions(editor, &painter, &t, q, ui, current_pointer);
}
```
- **Why it matters:** Checking a 21st drop target looks like it worked for one frame, then silently snaps back with no message. On the canvas, drag items and targets look like ordinary objects; unlike hotspot regions, nothing outlines the item, the target or the correct mapping. The panel row is the only place the relationship is visible.

---

## Ranked top 10

1. **D4 · Kind switch can turn the Submit button into a drag item.** The question can no longer be submitted, and the item cannot be edited.  
2. **D1 · Shared target with the default `one_per_target` makes the question impossible.** No validation warns, and the editor creates it easily.  
3. **D5 · The drag item is read-only, and the last item cannot be removed.** A wrong item becomes a dead end.  
4. **D6 · `+ Add item` silently picks arbitrary objects.** It can create the two problems above, and its disabled reason is wrong.  
5. **D3 · A drop target inside an interactive group stops accepting pointer drops.** Validation accepts a setup the renderer cannot hit.  
6. **D11 · Hidden or disabled drag items are still focusable, draggable and gradeable.** The runtime never checks liveness or state.  
7. **D12 · Keyboard drop targets are unfiltered.** Invisible targets cancel the drag, and panel-clipped targets accept a drop the learner cannot see.  
8. **D9 · A drag item can keep a stale `drop_correct` / `drop_incorrect`.** Visual feedback can contradict the item's real position.  
9. **D10 · Retry and resume keep drop states but lose the drops.** Durable object state and runtime-only drop state disagree after Retry or Resume.  
10. **D15 · Drag items and hotspot images inside a scrolling panel ignore the panel.** They are not scrolled or clipped, contrary to the panel contract.
