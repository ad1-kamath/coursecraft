# Trigger semantics (schema v1)

This is the contract `coursecraft-logic` implements. The editor preview and published packages run the same code, so whatever this file says is what learners get. Where we have not yet checked a rule against what authors expect from established tools, it is marked **[verify]**. Those are parity tasks, not bugs.

## Model

A trigger is: **do** `action` **when** `when` happens, **if** `condition` holds.

Triggers belong to an **owner**: the slide's base layer (`slide.triggers`), a slide layer (`layer.triggers`), or the slide's master (`master.triggers`). Master triggers are resolved into the base layer before play (see Slide masters), so at run time there are two owners. Order inside a list is significant.

## Slide masters

A slide may name a **master** (`slide.master`). A master may carry triggers, and objects that play (states, inputs, media, buttons). It has no layers, no question and no `draw`, and validation rejects one that does.

Buttons and objects with states placed on a slide master are **live** on every slide that uses that master: they are clickable, join the keyboard Tab order as focus stops, and have their state saved in progress (`object_states` and suspend data), even when the master has no triggers of its own. Plain static objects on a master (without states, triggers, motion paths, or interactive kinds) remain non-interactive, unfocusable, and decorative.

**Resolution before play.** Hosts never play the authored course: they play `Course::for_play()`, and every `Player` constructor refuses a course whose masters still need it (`Course::masters_need_play()`), with an error at `/masters` naming `for_play`. A course with no master triggers and no playing master objects comes back borrowed, so it plays, simulates and publishes byte-identically. For each slide that names a master (scene slides and question-bank slides alike), resolution:

- puts the master's triggers first in the slide's base-layer triggers, in master order, before the slide's own. So a master `timeline_starts` trigger runs on every slide using the master, before that slide's own `timeline_starts` triggers. A master `lightbox_slide` that opens the slide itself is left out on that slide (opening a lightbox of the slide you are on does nothing) and kept on the others. On a slide that hides its master's graphics (below) only the master triggers naming none of the master's objects are put there;
- moves the master's **playing objects** into the slide's base layer, at the bottom (after a leading `background*` object, if the slide has one), with the groups they belong to. An object plays when it has `states`, `motion_paths`, or an `initial_state` other than `normal` or `hidden`; when it is audio, video, Lottie, a button, a marker or an input; when it is a member of an interactive group; or when a master trigger names it (as event object, action target or condition object). If one member of a group plays, the whole group moves; a scrolling panel moves with its members, and a draggable with its drop targets. A draggable object plays, and so does a timer a master trigger reads through `Timer.<id>.Remaining`. On a slide that hides its master's graphics no master object or group moves;
- renames a moved object or group whose id the slide already uses, on that slide only (`{id}_m`, `{id}_m2`…), and rewrites the copied master triggers and groups to match;
  - renamed master object and group ids appear under their renamed ids in saved progress (`object_states` and suspend data), and resume ignores object ids it does not know so a saved state with an obsolete or renamed id still resumes without failing;
- removes the triggers and the playing objects from the master itself.

Master triggers cannot use `timeline_reaches` with a `cue` (a master's own cue points never play), `choice_selected` or `submit`: validation rejects them. A playing master video's cues must fit each using slide's timeline.

**Layouts (M88).** A slide may name a **layout**: a master whose own `master` names a top-level parent master (see [course-model.md](course-model.md#slide-masters-and-templates)). Resolution then applies both masters to the slide, the layout first and the parent second, so the parent's triggers come first (parent, layout, slide) and its playing objects sit at the very bottom (parent, then layout, then the slide's own). Each master uses the rules above on its own: its playing objects are those of that master alone, a moved id the slide (or the layout's copies) already uses is renamed for that later copy only, and static objects stay on their masters. `hide_master_graphics` on the layout acts, for the parent, exactly as a slide's flag does for a master: none of the parent's objects or groups move, and only the parent triggers that name none of them are copied; the same flag on the slide does that for both. Static parent and layout objects draw parent first, then layout, play their animations on the slide's base timeline and are read by screen readers in that order. An id that both have is looked up in the layout first. A master link that is not a valid layout link (missing parent, deeper chain, cycle) resolves as no parent at all, and a slide naming a layout whose parent is bad plays with the layout alone.

**Hiding a master's graphics.** A slide may set `hide_master_graphics: true` (see [course-model.md](course-model.md#slide-masters-and-templates)). On that slide the master is background only: its objects — playing and static alike — are not drawn (in the editor canvas, thumbnails, renders and both players), take no press, join no focus order and have no accessibility node, while the master's background colour and `background_fill` still apply exactly as they do when the objects show. Resolution copies none of the master's objects or groups onto the slide, and copies only the master triggers that name none of the master's objects or groups — as event object, action target, condition object, or the timer of a `Timer.<id>.Remaining` variable. A master trigger that names any of them is left out on that slide alone (it plays on the master's other slides as before). Slide-level master triggers that name no master object (for example a `timeline_starts` that sets a variable, jumps, submits results, or pauses the timeline) still play on a hiding slide, before the slide's own triggers. Validation is unchanged for the master itself — its triggers are still checked against its own objects — a hiding slide is exempt from the master-video-cue timeline check (the video never plays there), and the resolved course validates cleanly.

**Focus order.** Moved master objects sit at the bottom of the base layer, so without `focus_order` they come first in the keyboard focus order of the base layer (see Keyboard access).

A playing master object is then an ordinary base-layer object of each slide using the master, one instance per slide: its state is kept per slide, follows the slide's `revisit` (`reset` returns it to `initial_state`, `resume` and `auto` keep it), is saved in suspend data and restored on resume. It takes clicks and keyboard focus, emits events, and a visible layer with `hide_base_objects` hides it and one with `prevent_base_clicks` blocks it.

Every other master object (static) is drawn under the slide's own objects, before the base layer, and stays drawn even when a slide layer sets `hide_base_objects: true` (unless the slide hides its master's graphics). Static master objects and master groups:

- never take a press: they are not clickable and never become a keyboard focus target;
- play entrance, exit, and emphasis animations and timing on each slide's base timeline from time 0 (including when revisiting and resetting a slide, and when navigating between two slides that share the same master), using their own start times, end times, and durations (with an open `end_ms: None` running to the slide's duration). On a slide with `revisit: resume`, master objects follow the resumed base clock. A master object's exit animation hides it once complete until the slide ends;
- carry no states (`initial_state: "hidden"` hides them) and emit no events (including no `AnimationCompletes`).

Question-bank slides take a master like scene slides, and a drawn bank slide draws under it. A master's background applies when the slide has none of its own.

**Placeholders never play.** A master object with `placeholder` set (see [course-model.md](course-model.md#slide-masters-and-templates)) is an authoring hint only: on a slide using its master it is never drawn (in the editor canvas, thumbnails, renders and both players), never takes a press, joins no focus order, has no accessibility node and is never sampled for animation, and publishing plays it exactly the same way (never). Resolution copies no placeholder onto a slide and drops any master trigger naming one; validation rejects a master trigger that names a placeholder. A slide fills a placeholder with its own object sharing the placeholder's id (`slide.fill_placeholder`); the placeholder itself stays on the master. A layout's placeholder never hides a playing object of the same id on its parent master: placeholders are skipped when a master object is looked up for play. `slide.fill_placeholder` offers the same placeholders the canvas shows (those of the masters that draw under the slide, so a parent hidden by its layout offers none). `preserve` on a master is authoring-only (it keeps the master from `master.delete_unused`) and changes nothing at play time.

**Draw order.** The renderer draws a slide bottom to top: the background colour; the
`background_fill` (`Course::slide_background_fill`: the slide's own, else its master's when the
slide sets no colour of its own) as one rectangle over the whole slide that takes no press, joins
no focus order and has no accessibility node; the master's objects (unless the slide hides its
master's graphics, above); the base objects; question
chrome; then the visible layers. The same items draw in the player, the editor canvas, thumbnails,
a lightboxed slide and both sides of a slide transition. After resolution masters are drawing only: `coursecraft-logic` never reaches one, jump targets naming a master are invalid, and a saved suspend state never resumes on one.

## Inputs → events

The renderer sends `Input`s. The runtime turns them into events and queues them:

| Input | Event(s) |
|---|---|
| `start` | enters the start slide → `timeline_starts` (base) |
| `tick {ms}` | advances clocks → `timeline_reaches`, `timeline_ends`, `timer_ends` |
| `click {object}` | `click` (if the object is clickable, see below) |
| `link_clicked {object, link}` | no event; opens a URL or jumps to a slide (see Text links) |
| `hover_start/hover_end {object}` | `hover_start` / `hover_end` |
| `media_ended {object}` | `media_ends` |
| `media_time {object, at_ms}` | `cue_reached` when playback crosses a cue forward (see Interactive video cues); `media_ends` when a trimmed object reaches its trim end (see Media) |
| `key {key}` | `key_pressed` (legacy; the player sends `key_pressed`) |
| `key_pressed {key}` | `key_pressed` (see Key presses) |
| `object_dropped {object, x, y}` | no event by itself; fires `dropped_on` on a hit (see Draggable objects) |
| `focus_changed {object?}` | no event; tells the runtime which object has keyboard focus |
| `submit` | `submit` |
| `select_choice {choice}` | `choice_selected {choice}` when the choice becomes selected (see Questions) |
| `text_entered {text}` | no event; replaces fill-in or numeric text (see Questions) |
| `sequence_moved {choice, to}` | no event; reorders a sequence item (see Questions) |
| `match_selected {left, right}` | no event; sets or clears a match (see Questions) |
| `word_bank_placed {blank, word?}` | no event; puts a bank word in a blank or clears it (see Questions) |
| `hotspot_clicked {x, y}` | no event; places a hotspot marker (see Questions) |
| `hotspot_marker_removed {index}` | no event; removes a hotspot marker by index (see Questions) |
| `drag_dropped {item, target?, x, y}` | `dropped_on {object: item, target}` when the item lands on a target; moves a drag item (see Questions) |
| `set_variable {variable, value}` | no event; writes the variable through the normal assignment path, so `variable_changes` fires (see Run JavaScript) |
| `set_input_value {object, value}` | no event; commits an input object's change through the normal assignment path, so `variable_changes` fires (see Input objects) |
| `marker_toggled {object}` | `marker_opened` or `marker_closed` (see Markers) |
| `markers_closed` | `marker_closed` when a marker was open (see Markers) |
| `panel_scrolled {object, offset}` | no event; clamps and stores the panel offset (see Scrolling panels) |
| `close_lightbox` | closes the open lightbox (see Lightboxes) |
| `close_zoom` | no event; closes the enlarged picture (see Zoom picture) |
| `close_video_window` | no event; closes the modal video window (see Video in a new window) |
| `jump {slide}` | no event; jumps to the slide id (see Run JavaScript) |
| `next` / `previous` / `go_to` / `swipe_next` / `swipe_previous` | player chrome navigation (when enabled in `player`) |
| `player_pause` / `player_resume` | no event; the learner's pause flag (see Learner pause, resume and seek) |
| `player_seek {ms}` | no event; moves the clock of the timeline the seekbar targets (see Learner pause, resume and seek) |

**`submit` is for scripts.** No player control produces `Input::Submit`: the published player, the editor preview and the renderer never send it. A `submit_question` trigger on the `submit` event therefore never fires for a learner. Add a button with a `click` trigger instead; the editor warns when a question's only `submit_question` triggers use `submit`. Scripts and automation may still send `Input::Submit` deliberately.

## Processing order

1. Events are processed **first in, first out**. Events caused by actions (`variable_changes`, `state_changes`, `timeline_starts` of a layer that was shown) go to the back of the queue. They run after the current event's triggers finish (breadth-first).
2. For one event, the runtime **snapshots** the list of owners before any action runs: the base layer first, then visible layers bottom to top. A layer shown by this event does not respond to the same event. A layer hidden by this event still finishes its triggers for it. **[verify]**
3. Within an owner, triggers run in list order. Conditions are evaluated at the moment the trigger is reached, so earlier actions in the same event are visible to later conditions.
4. **Disabled triggers.** A trigger with `disabled: true` never fires and never evaluates its condition. It is not a listener for pointer cursors, key presses or `timeline_reaches` points. Clearing the flag restores it exactly.
5. **Jumping to a slide ends the event.** Remaining triggers are skipped and every queued event from the old slide is dropped. The runtime tracks this with an epoch counter on every queued event. `exit_course` and `restart_course` end the event the same way: no later trigger of that event runs after `exit` or `restarted`.
6. **Loop guard.** At most 1024 events are processed per input. Beyond that the queue is cleared and a `warning` effect is emitted. The course keeps running.

## Clicks

An object is clickable when all of these hold:

- It is on the base layer or on a **visible** layer.
- Its layer's clock is inside its `timing` window: `start_ms <= t < end_ms`.
- Its state is not `hidden`.
- Its state is not `disabled`. Disabled objects swallow the click silently: no warning, no triggers.
- It is not a base-layer object while a visible layer has `prevent_base_clicks`.
- It is not a base-layer object while a visible layer has `hide_base_objects`. (Same for keyboard focus and the accessibility tree; base media and triggers carry on.)

### Built-in states after a click

These run **after** the click's triggers, and only if those triggers left the object's state unchanged and stayed on the slide. **[verify]**

- Object defines `selected` → toggles `normal` ⇄ `selected`.
- Else object defines `visited` → becomes `visited`.

Built-in changes fire `state_changes` like any other state change.

**Button sets (radio behaviour).** An object with `button_set: "<name>"` belongs to that set. The set is separate from the authoring `group`: `group` only moves objects together in the editor (or, for an interactive group, shares one state), and `expand_selection_groups` is an editor selection rule. A set is a runtime rule for the built-in `selected` toggle:

1. The scope of a set is one slide and one owning layer. Members on the base layer form one set per name, and members on a slide layer form another, so two layers can reuse a name without touching each other. A name that is empty or only spaces counts as no set.
2. When a member becomes `selected` through the built-in click rule above, every **other** member of the set that is currently `selected` goes back to `normal` in the same click (one `state_changes` per peer, after the clicked member's own). Peers in any other state (`hidden`, `disabled`, `visited`, custom) are left alone.
3. Clicking the member that is already `selected` keeps it `selected`: a set never toggles its chosen member off, so at most one member is chosen once the learner has picked. A member that is not in a set still toggles `normal` ⇄ `selected` as before.
4. Only the built-in click rule applies the radio rule. A trigger action (`change_state`, a slide reset, a layer show) sets states exactly as written and never deselects peers, so authors keep full control of scripted states.
5. **Groups.** An interactive group is one unit with one state under `group.id`. A group belongs to a set when any of its members names it. Choosing a group deselects peer units through the same state change a click would use, so a group that is a peer changes once and fires one `state_changes`, however many of its members name the set. A non-interactive authoring group has no state of its own, so its members are separate set members.
6. **Saved progress.** Suspend data keeps states exactly as before. On resume, if a set (per layer) has more than one `selected` member, the first in authored order stays `selected` and the others go back to `normal`, so a restored set is consistent. A set with a single selected member, or none, restores as saved.
7. Validation warns when two members of one set start `selected` (`initial_state`).

`hover` and `down` are presentational. The renderer applies them, and they are not stored in runtime state. When an object is hovered or pressed, the renderer resolves its look in two override layers on top of the base (`normal`) object:

1. **Base (`normal`)**: the object's own properties.
2. **Runtime state**: the active state (`selected`, `visited`, custom…), if not `normal`.
3. **Pointer state**: `down` while pressed, or `hover` while hovered (`down` wins over `hover`). Skipped completely when the runtime state is `disabled` or `hidden`.

Each layer resolves independently per property:

| Property | Precedence & clearing rule |
|---|---|
| `fill` | Highest layer with `fill: Some(c)` wins; falls back to base `fill`. On `Text`, overrides `text_style.color`. |
| `fill_style` | Highest layer with `fill_style: Some(fs)` wins. Setting `clear_fill_style: true` **or** setting solid `fill: Some(c)` without `fill_style` suppresses lower layers' `fill_style` (preserving legacy solid-fill precedence). |
| `outline` | Highest layer with `outline: Some(o)` wins; `clear_outline: true` clears any lower layer's outline to `None`. Applies to shapes, text, pictures, icons and (since M88) buttons, whose border is drawn along the rounded edge. |
| `text`, `runs` | Highest layer with non-empty `runs` wins over plain `text`; a higher layer setting `text: Some(s)` without `runs` replaces any lower layer's `runs`. |
| `text_style`, `paragraphs`, `autofit` | Highest layer with `Some(...)` wins per field. |
| `src` | Highest layer with non-empty `src: Some(s)` wins. |
| `crop`, `image_shape` | Highest layer with `Some(...)` wins; `clear_crop: true` / `clear_image_shape: true` clears lower layers back to `None`. |
| `opacity` | Highest layer with `Some(o)` replaces base `opacity` (then multiplied by any active animation sample). |
| `shadow`, `glow` | Highest layer with `Some(...)` wins; `clear_shadow: true` / `clear_glow: true` clears lower layers to `None`. |

Visual extras (`StateDef.extras`) draw immediately after their parent in list order (runtime state extras first, then pointer state extras when not `disabled` or `hidden`). Extras use parent-relative coordinates, inherit the parent's resolved rotation, flip, entrance/exit animation (`offset`, `scale`, `opacity`, `clip`), motion paths, scroll-panel clipping/offset, and drag-and-drop lifting, and substitute `%var%` tokens. All extra `DrawItem`s carry `is_state_extra: true` and the parent's `Hit` (`Hit::Object(parent_id)` or `Hit::DragItem(parent_id)`), so pointer hovers, presses, clicks, and drags on overhanging extras drive the parent without replacing the parent's primary item or drag-target label pills. State extras never create standalone accessibility nodes or keyboard focus stops (`ST-13`); instead, any non-empty extra text or image `alt` (after `%var%` substitution) is appended to the parent's accessible label (comma-separated), unless the parent is `decorative`.
| `rotation`, `flip_h`, `flip_v` | Highest layer with `Some(...)` replaces the base transform value (not additive). |
| `scale` | Highest layer with `Some(f)` replaces the base factor 1 (not additive; clamped `0.1..=5`). |

**State scale (M87).** `scale` grows or shrinks the object's frame about its centre. The renderer applies it as an animation scale on the object's items (the object and its state extras, which move with it about the object's centre), before any entrance, exit or emphasis sample, and the two multiply. The painter lays the content out at the unscaled size and scales what it paints, so text, outline, shadow and glow follow the frame and text does not rewrap. The scaled frame is the box that takes pointer hits, clicks and drags. A scroll-panel child scales about its own centre inside the panel. A by-letter or by-word entrance splits the already scaled item, so every part keeps the state scale. **Hover hold:** so that an object that shrinks under the pointer does not lose its hover (and then grow back and gain it again), the hover stays while the pointer is inside the larger of the unscaled and the scaled box, unless something drawn above the object takes the pointer; something drawn below it, such as a background shape, does not. A press, click or drag uses the scaled box.

### Smooth state changes (M87)

An object may set `state_transition_ms` (`0..=2000`, default 0 = instant, as before). When above 0, a change of the object's resolved look eases instead of jumping. That covers a runtime state change (`change_state`, `selected`, `visited`), hover on and off, and press on and off.

- **What blends.** The state's `scale`, `rotation`, `opacity` and, for a shape or button with a flat colour fill (no gradient, picture or pattern fill style), that solid fill colour. Rotation turns the shortest way (350 degrees to 10 degrees turns 20 degrees). Every other property (text, outline, shadow, glow, crop, picture, state extras) switches at once at the start of the change. A fill that appears or disappears (a flat colour to a gradient, or the reverse) also switches at once.
- **Timing and curve.** The blend runs `state_transition_ms` from the moment the look changes, with an ease-out cubic curve (`1 - (1 - t)^3`). `coursecraft_logic::state_tween::StateTweens` holds it as pure maths on a caller-supplied clock: the first look an object shows is drawn at once (no blend), and a new target starts a blend from the look being drawn right now.
- **Interruption.** A change before the blend ends (hover off early, a second state change) starts the next blend from the current blended look, never from the old state, so nothing jumps.
- **Clock.** The view feeds `StateTweens` its wall clock (egui time), not the slide timeline, so hover blends keep running while the timeline is paused. The view asks the host to keep repainting while any blend runs.
- **Animations.** Entrance, exit and emphasis samples apply on top of the blended look and are not part of the blended look, so a running entrance does not restart a blend.
- **Slide changes and hiding.** A new slide shows each object's look at once; an object that is not composed for a frame (hidden, off the timeline, on another layer) drops its blend, so it reappears at once.
- **Reduced motion.** With the player's reduced-motion preference on (`SlideView::set_reduced_motion`, the same switch that stops the marker pulse), every state change is instant.
- **Triggers.** Triggers on a state change (`Event::StateChanges`) and conditions that read the state use the new state from the start of the change, exactly as before; the blend never delays or repeats them. Hit-testing, the hover hold and clicks use the blended frame.
- **Authoring.** Set with `object.set_state_transition {slide, object|objects, ms}` (one undo step; the same value is no step). The States tab has a "Transition" choice (Instant, 0.1 s, 0.2 s, 0.3 s, 0.5 s). The editor's own canvas in Edit-State Mode shows the state at once.

## Interactive groups

A group record in `slide.groups` or `layer.groups` with `interactive: true` turns its member objects into one interactive button at play time. Plain groups (without an interactive `Group` record) remain authoring-only and have no runtime effect.

- **Shared runtime state.** Every interactive group stores one runtime state in `object_states[slide.id][group.id]`, seeded from `group.initial_state` on slide entry, slide revisit reset (`revisit: reset`), layer revisit reset, and lightbox entry. Reading state (`Player::object_state` or a `Condition::ObjectState` check) for `group.id` or for any member object id returns the group's shared state.
- **State changes.** `change_state` targeting `group.id` or any member id validates the state against the group's valid states (`normal`, `hidden`, `disabled`, or any state defined on at least one member; otherwise it warns and changes nothing). When the state changes, it updates `object_states[slide.id][group.id]`, emits **one** `Effect::StateChanged { object: group.id, state }`, and queues **one** `Event::StateChanges { object: group.id, to: Some(state) }`.
- **Liveness.** An interactive group is live when all of these hold: its owning layer is visible (or it is on the base layer while no visible layer sets `hide_base_objects`), its shared state is not `hidden`, at least one member is inside its timing window (`start_ms <= t < end_ms`) and has not finished an exit animation, and the group's own exit animation (if any) has not finished.
- **Clicks and built-in states.** `Input::Click` targeting `group.id` or any member id resolves to the interactive group:
  - A group that is not live warns and changes nothing.
  - A group whose state is `disabled`, or a base-layer group while a visible layer has `prevent_base_clicks`, swallows the click silently: no warning, no triggers.
  - A live, enabled group queues `Event::Click { object: group.id }` **once**. Existing triggers attached to individual member ids are not silently migrated and keep working: when `Input::Click` targets `group.id`, each member with an enabled `click` trigger on the slide also receives `Event::Click { object: member.id }` once; when `Input::Click` targets a specific member id directly, that member's `click` trigger fires if present. If no member has a `click` trigger, only `Event::Click { object: group.id }` is queued.
  - After click triggers finish, if the slide did not change (`epoch` unchanged and not exited) and the group's state is still equal to its pre-click state, built-in post-click transitions apply **once** to `group.id`: if any member defines a `selected` state, the group toggles `normal` ⇄ `selected`; otherwise, if any member defines a `visited` state and the group is not already `visited`, it becomes `visited`.
- **Hover.** `Input::HoverStart` and `Input::HoverEnd` targeting `group.id` or any member id resolve to the interactive group, require the group to be live (warning otherwise), and queue `hover_start` / `hover_end` **once** for `group.id`, plus any enabled member hover trigger (following the same member-trigger rule as clicks). Presentational `hover` and `down` pointer states are rendered simultaneously across every member of the group, each applying its own `StateDef` or falling back to `normal`, and skipped when the group is `disabled` or `hidden`.
- **Keyboard focus and key triggers.** `Player::keyboard_objects()` emits each reachable interactive group id **once** at the position of its first member in layer order (provided the group is live, not `disabled`, not base-prevented, and at least one member intersects its scrolling panel viewport) and omits all individual member ids. `Input::FocusChanged` accepts interactive group ids so object-scoped `key_pressed { key, object: Some(group.id) }` triggers fire while the group has focus; like buttons, a focused interactive group owns `space` and `enter` so those activation keys do not also fire key triggers.
- **Suspend data.** In `cc1:` section 3 (`modified_object_states`), interactive groups on a slide (base `slide.groups` then each `layer.groups`, filtered by `interactive: true` in authored order) occupy indices starting immediately after all slide objects (`all_objects.len()..`). Each group's state index maps into a deterministic list: `["normal", "hidden", "disabled"]` followed by sorted, deduplicated member `StateDef.name` values excluding those three. Slides with zero interactive groups emit no extra entries and remain byte-identical to pre-M37 `suspend_data`.

## Text links

A run may carry a URL or a slide link. The renderer draws it underlined in the theme accent (unless the run sets its own colour) and reports a press on it as `Input::LinkClicked { object, link }`. The runtime applies the same reachability rules as a click (visible layer, timing window, `hidden`/`disabled`, `prevent_base_clicks`, `hide_base_objects`). A link on a disabled object or under a preventing layer is ignored silently.

`link_clicked` does **not** fire the object's `click` event, built-in selected/visited states or any other trigger. A URL link emits `Effect::OpenUrl`; a slide link performs the same jump as `jump_to_slide`. Links join the keyboard focus order immediately after their object and are announced as links in the access tree. A link on text with no click trigger has no focus stop of its own, so it sits where `focus_order` puts it when the text has one, and otherwise after the interactive objects (see Keyboard access); the access tree lists it in exactly that place, once. A link's focus ring and its DOM rect follow the text's rotation and flips: text is never mirrored, so one flip turns the ring the opposite way and two flips keep the angle, while a table cell link follows the table's full transform. Links resolve the active runtime state's `runs`/`text` overrides on text, text-capable shape, and path objects (while state extras and marker cards do not create standalone link targets, per `ST-13` and Markers). Table cell links are included in row-major order, skipping cells covered by `row_span`/`col_span`. Runs next to each other with the same link are one link (one focus stop, one ring, even when wrapped over lines); plain text between them, or a table cell boundary, makes the next one a separate link with its own focus stop and ring, even with the same address. An invalid URL or a slide that no longer exists emits a `warning` and changes nothing.

## Timelines

- Each slide has a base clock. Each visible layer has its own clock, which starts at 0 when the layer is shown.
- `tick` advances every running clock by `ms`, clamped to that timeline's duration.
- `timeline_reaches {ms, cue?}` fires when a tick crosses `ms` (`old < ms <= new`), or—when `cue` names a `SlideCue` id on that slide or layer—when the clock crosses that cue's `at_ms`. Moving the cue moves when the trigger fires. Use `timeline_starts` for 0.
- `timeline_ends` fires once, when the clock reaches the duration.
- `pause_timeline` / `resume_timeline` act on the **owner's** timeline (the layer for a trigger on a layer, else the base slide) unless `timeline` names another on the same slide: `"slide"` is the base timeline, also from a layer (a popup's Continue button resuming the slide and its video), and `{"layer": id}` is that layer's. Pausing or resuming the base timeline pauses or resumes its media as below. A named layer that is not on the current slide changes nothing and emits a `warning`; validation reports it as an error, so deleting the layer removes the trigger.
- A visible layer with `pause_base_timeline` holds the base clock.
- Audio and video with `autoplay` emit `media {play}` when their `start_ms` is reached (or on entry, for 0).

## Media

- **Playback control and effects:** The runtime communicates media operations via `Effect::Media { object, op: Play | Pause | Stop }`. Triggers control media using actions `play_media { object }`, `pause_media { object }`, `toggle_media { object }`, and `stop_media { object }`. `toggle_media { object }` runs `pause_media` if the object is currently playing (`Playing`, or `background.playing` for `Course.BackgroundAudio`) and runs `play_media` if it is paused (`Paused`, `PausedAtCue`, `PausedByTimeline`, `PausedByPlayer`) or stopped (using the same trim, held-cue, and background-audio rules). Audio, video and Lottie objects configured with `autoplay: true` emit `Media { Play }` when their timeline reaches `timing.start_ms` (or on slide/layer entry for 0 ms). A Lottie object behaves exactly like audio and video for these actions.
- **Hidden media do not autoplay:** An autoplay audio, video or Lottie cue at time T checks the object's state after every trigger whose timeline moment is at or before T has run (`timeline_starts` counts as 0 ms on slide entry, lightbox open, and layer show; at the same moment, triggers run first, then autoplay). The outcome is the same across any tick size, a single long tick, and a forward `player_seek` past T (a backward seek still starts an untracked visible clip whose window contains the target). If the object's state is `hidden` at that moment, it does not start (no `Media { Play }`, and it is not tracked as playing), even if a later trigger shows it during the same tick or forward seek. Showing a hidden media object after its cue has passed does not start it; a `play_media` trigger still can. A state change never stops media that is already playing: hiding a playing clip with `change_state` keeps it playing; `pause_media` or `stop_media` stops it. An object whose timeline eye is closed (`editor_hidden`, set by `object.hide_in_editor`) starts `hidden` without its `initial_state` changing (course-model.md, Object), so media hidden with the eye are silent for the learner and on the editor's timeline playback; an interactive group starts `hidden` when all its members have the eye closed. Suspend data and slide resets compare against this start state.
- **Clicking a video:** Live video objects are clickable and join `Player::keyboard_objects()` so `Enter`/`Space` when focused also sends `Input::Click`. If the slide has an enabled author `click` trigger targeting that video, the author trigger runs and wins (no automatic toggle). Otherwise, clicking a video toggles playback: if it is currently playing it runs `pause_media` (emitting `Media { Pause }`); otherwise it runs `play_media` (emitting `Media { Play }`, seeking past any held cue, and arming cues and `media_ends` identically to a `play_media` trigger). Before playback starts or while paused, preview and player draw the poster or first frame (or dark backing) with a play icon and no `"Video plays in the published course"` placeholder text (which appears only on the editor canvas). A video held by the running player (`PausedByTimeline`, `PausedByPlayer` or `PausedAtCue`) keeps its picture without the play icon: it is part of a paused scene, not waiting for a click. A desktop video paused before its first frame arrived still shows the frame at its position, and a desktop decoder slower than real time shows every frame it decodes rather than dropping them all as late (a single slow frame is still dropped so playback catches up).
- **State pictures:** A state `src` is trimmed of spaces before use. A `src` that is only spaces counts as empty, so the object keeps its base picture and the publish needs no media file for it.
- **Tracking playback state:** The runtime tracks which media objects are playing or paused in `PlayerState`. This state is purely runtime-only and is not stored in durable SCORM `suspend_data` (nor encoded in `crates/logic/src/suspend.rs`). Lottie playback position is also runtime-only, in `PlayerState.media_clocks`; `tick` advances it while the object is `Playing`, by `ms` of real time, unscaled by `speed`; the renderer multiplies the clock by the object's `speed` (clamped `0.1..=4`) when it picks the frame. Pause keeps the position; stop forgets it.
- **Slide exit:** When exiting a slide, every playing or paused media object receives `Media { Stop }`, emitted strictly before the `slide_entered` effect of the newly entered slide.
- **Layer hidden:** When a layer is hidden (either explicitly via `hide_layer` or implicitly by showing another layer with `hide_other_layers`), every media object on that layer receives `Media { Stop }` and is marked stopped.
- **Timeline pausing and resuming:** When the base timeline pauses (either because a visible layer with `pause_base_timeline` is shown, or because an author trigger executes `pause_timeline` on the base slide), all currently playing base-layer media objects receive `Media { Pause }` and are tracked as paused by timeline. When the base timeline resumes (when all `pause_base_timeline` layers are hidden and base timeline is not paused), media objects that were paused by that timeline pause receive `Media { Play }` and resume. Media objects that the author explicitly paused with `pause_media` remain paused. Layer media objects are tied to their own layer's timeline and are not paused by base timeline pauses.
- **Layer timelines:** A layer's own `pause_timeline` action pauses only that layer's clock; it does not pause the layer's media (current behaviour, kept as is).
- **Object ids and lookup:** Object ids are unique per slide only, so a `media` effect is resolved against the current slide (base objects and its layers' objects), never against the rest of the course. The one exception is the reserved background-audio id `Course.BackgroundAudio`, which resolves to the course's `background_audio`.
- **Same id on another slide:** A media object id is unique per slide only: the player never reuses one slide's finished or different file for another slide's object with the same id.
- **Pause while fetching:** If a `Media { Pause }` or `Media { Stop }` arrives for an object whose bytes are still being fetched, the host drops the pending play; it does not start when the bytes arrive (the runtime re-sends `Media { Play }` on resume).
- **Web video layering (known M4 limitation):** On the web a video is an HTML element drawn above the canvas, so slide layers and overlays shown on top of a playing video's area are covered by it. Videos are hidden when their object is not on screen and while a slide transition runs.
- **Web object layering:** The published web player follows the same rule for a `web` object's `<iframe>`; it is hidden when the object is not on screen and while a slide transition runs. The iframe ignores the object's rotation and flips, while the frame itself follows scroll, zoom and letterboxing. Folder web objects default to a locked-down iframe sandbox without `allow-same-origin` unless `trusted` is set, while URL web objects keep `allow-same-origin`. A folder PDF whose published folder holds only that file (`single_file`) has no sandbox, because the sandbox blocks the browser's PDF viewer; a PDF with other files in its folder keeps the normal sandbox. Other hosts draw a placeholder instead.
- **Video embeds (M87):** A web object iframe sends no referrer (`referrerpolicy="no-referrer"`), except for the exact video hosts `youtube.com`, `www.youtube.com`, `youtube-nocookie.com`, `www.youtube-nocookie.com`, `vimeo.com`, `www.vimeo.com` and `player.vimeo.com`, which get `strict-origin-when-cross-origin` because YouTube refuses an embed that carries no referrer (error 153). Look-alike hosts such as `youtube.com.evil.test` keep `no-referrer`. A course opened from disk (`file:`) has no referrer to send, so a YouTube or Vimeo embed is not loaded: the same box shows a card with the YouTube thumbnail (YouTube only), the line from the player string `videoFileNotice` and a link (`watchOnYouTube` or `watchOnVimeo`) that opens the normal watch page in a new tab (`target=_blank`, `rel="noopener noreferrer"`; a YouTube `start` becomes `&t=<s>s`). The three strings are player chrome strings, so authors can edit and translate them. The Preview in browser server and an LMS or web server serve over `http(s)`, so the embed plays there.
- **Media ends:** When audio or video finishes, the host sends `Input::MediaEnded { object }`. For a non-looping Lottie animation the renderer does the same when the media clock reaches the composition's last frame; a looping animation never sends it. If received for an object that is not currently playing (e.g. stale event after slide transition, or an already stopped/paused object), the input is ignored with an `Effect::Warning`. Otherwise, the runtime marks the object stopped and fires triggers matching the `media_ends { object }` event. A finished Lottie keeps its last clock position so the renderer can hold the final frame.
- **Invalid targets:** `play_media`, `pause_media`, `toggle_media`, and `stop_media` actions targeting a missing object or an object that is not audio, video or Lottie emit an `Effect::Warning` and emit no `Media` effect.
- **Failure resilience:** If playback fails to start (e.g. corrupt or unsupported audio format, no audio device available on desktop, missing media bytes, or browser autoplay policy rejection without prior user gesture), the backend logs a warning and reports the media as "ended" right away so subsequent `media_ends` triggers execute and courses do not get stuck.
- **Player volume:** `MediaBackend::set_volume` takes `0.0`–`1.0`. NaN becomes `0.0` and an infinity is clamped to the nearest end, so a hostile value can never reach the audio graph or the DOM. The value applies to all current and later media. Volume is a player setting: not course content and not part of `suspend_data`.
- **Seeking media:** `MediaBackend::seek(object, ms)` moves current media to `ms`. A seek that arrives while the bytes are still being fetched is remembered and applied once that play starts. Seeking past the end ends the media normally, so the host reports `media_ends`; `position_ms` always reports the real position. For an autoplay Lottie object, `player_seek` sets `media_clocks[object]` to `position − start_ms` instead, and a backward seek rewinds it.
- **Trim:** A trimmed audio or video object starts at `trim.start_ms`, so the `MediaSeek` the runtime emits after `Media { Play }` carries `start_ms +` the resume position (the slide clock minus `timing.start_ms`), clamped to `trim.end_ms`. An untrimmed object that autoplays after a long tick or a forward seek gets `MediaSeek { ms: elapsed }` after `Media { Play }`, so it lands where a run of small ticks would have. Media that starts while it is held (by the learner's pause or by the timeline pause) keeps this seek and sends it right after `Media { Play }` when the hold ends; a video held at a cue sends only the cue's seek. `play_media` (as well as `toggle_media` when starting/resuming and a click on a video that plays it) on a trimmed object emits `MediaSeek { ms: trim.start_ms }` after `Media { Play }` too, except when it resumes a video held at a pausing cue. Hosts report `media_time` for every playing audio or video object that has a trim end, as they do for videos with cues. When `at_ms` reaches `end_ms` the runtime first fires every cue crossed up to `end_ms` (a report that steps over both a cue and the end fires the cue), then marks the object stopped, emits `Media { Stop }`, and fires `media_ends { object }` exactly as a natural `media_ended` would; a later `media_ended` for it is ignored with the usual warning. A report before the end changes nothing, and a `media_time` report for an audio object without a trim end is ignored silently (no warning, since it has no cues either). Cue and trim times stay in file time.
- **Trim on `player_seek`:** For an autoplay trimmed object, `player_seek` maps the slide clock to `start_ms + (position − timing.start_ms)` and clamps the seek to `end_ms`, for the same tracked and untracked cases as an untrimmed object.
- **Visible window end:** When a slide or layer timeline crosses an audio or video object's visible window end (`timing.end_ms`, or the timeline duration when the object has an `exit` animation) while that object is tracked in `media_playback`, the runtime removes it from `media_playback`, clears any video cue state, and emits `Effect::Media { object, op: MediaOp::Stop }` (without firing `media_ends`). Objects with no `timing.end_ms` and no `exit` stay live when the timeline reaches its duration. An autoplay object whose bar ends at or before the clock after a tick does not start.

### Background audio

A course may set `background_audio` (see [course-model.md](course-model.md#background-audio)). The runtime plays it as the reserved media object `Course.BackgroundAudio`, whose id cannot collide with a user object id.

- **Starting.** On `start`, including after a resume, the runtime emits `Media { Play }` for `Course.BackgroundAudio`, marks it playing and records that its start is pending. Any `tick` clears the pending flag. The host resolves the id to the course's `src` and `volume`.
- **Across slides and timelines.** It keeps playing across slide entry and exit, layer show and hide, and timeline pause and resume; none of those emit `Media` effects for it. `exit_course` stops it: the runtime emits `Media { Stop }` before `Effect::Exit`. `restart_course` stops it before `Effect::Restarted` and starts it again on the start slide, as at launch.
- **Author control.** `play_media`, `pause_media`, `toggle_media` and `stop_media` accept the reserved id when the course has background audio. They emit the matching `Media` effect and track `playing` / `paused_by_author`: play starts it again, pause marks it paused by the author, and stop clears both. A later play starts it again.
- **Ending.** On `Input::MediaEnded { object: "Course.BackgroundAudio" }` while it is playing, the runtime fires the `media_ends { object: "Course.BackgroundAudio" }` triggers, then: if `loop` is set and the start was not still pending, it emits `Media { Play }` again; if the start was still pending (the host reported the end before the first tick, as a browser autoplay refusal does), it marks the track stopped, emits no play and one `warning` "background audio could not start"; if `loop` is false, it marks it stopped. When it is not playing, a `media_ended` is ignored with the usual stale warning.
- **State.** Playback state lives in `PlayerState.background`, is runtime-only and is never written to `suspend_data`. `is_media_playing("Course.BackgroundAudio")` reports whether it is playing.

## Interactive video cues

A `video` object may declare cue points (`at_ms`, `name`, `pause`; see [course-model.md](course-model.md#interactive-video-cues)). Hosts report the video's playback position, in milliseconds from the start of the clip, as `Input::MediaTime { object, at_ms }`. The runtime is the only place that decides when a cue fires. Cue times stay in file time and do not shift when the video is trimmed.

1. **Crossing.** A cue fires when the reported position moves forward across it (`old < at_ms <= new`). Several cues crossed by one report fire in time order. A cue fires at most once per pass: the runtime records it in runtime-only `cue_progress`.
2. **Backward seeking.** A report that moves backward re-arms every cue at or after the new position and clears any held cue. No event fires for the backward movement itself. A backward step of 1 ms or less is treated as host rounding around a just-seeked cue and is ignored: it re-arms nothing and clears no held cue.
3. **Forward seeking.** `player_seek` moves the cue progress with the timeline clock, marks the cues behind the new position as already fired, and fires none of them. A video started by a trigger, not autoplay, keeps its own backend position but its cue markers still follow the seek.
4. **Pausing cues.** When a cue with `pause: true` fires, the runtime emits `Effect::CueReached { object, cue }`, then `Effect::MediaSeek { object, ms: cue }` and `Effect::Media { Pause }`, and marks the video `PausedAtCue`. Cues later in the same report are not fired until playback resumes. The host seeks the media element back to the cue's exact time.
5. **Resuming.** `play_media { object }` on a held video seeks to the cue and plays again without re-firing that cue. The learner's `player_resume` also resumes it, unless the cue's triggers opened a layer that is still visible: that layer keeps control. A `pause_base_timeline` layer keeps the usual author hold.
6. **Replay.** Entering or replaying a slide re-arms all cues on it. A stop or `media_ends` clears a video's cue progress. Cue progress and the held-cue state are runtime-only and are never written to `suspend_data`; `Player::resume` keeps them for the same session, so a course resumed after a relaunch starts a fresh pass.
7. **Hosts.** The published web player reports the HTML video element's `currentTime` every frame while it plays and seeks it back on a pausing cue. Desktop preview and the desktop player play real video through `coursecraft-video` (MP4/MOV and WebM/MKV with H.264, HEVC, VP9 or AV1, the same decoder on every platform) and report the decoder position (the audio track's position when there is audio); when decoding fails they log once and fall back to a simulated media clock for cue-bearing videos, using the same input, so cues can still be tested. Offscreen renders never report media time and ignore cues.
8. **Effects are the audit trail.** Every crossing emits `Effect::CueReached`, so `simulate` prints it like any other effect. An object that is not an audio or video object, a cue that is not declared on it, or a non-finite or negative position emits `Effect::Warning` and changes nothing. A `media_time` report for an audio object with no trim end, or a video with neither a trim end nor cues, is ignored without a warning.

## Run JavaScript

`run_javascript { code }` is a power-user action. The code is at most 64 KiB; validation warns "Uses JavaScript, which runs only in the published course". The action always emits `Effect::RunJavaScript { code }`; what a host does with it differs:

- **Published web player:** runs the code in the player page (not inside any web object's iframe) with a helper object named `CourseCraft`:
  - `CourseCraft.getVar(name)` returns the current value (`true`/`false`, a number or text) of a user variable, a built-in variable (such as `Course.Progress` or `Learner.Name`) or a `Timer.<id>.Remaining` variable of a timer on the current slide, or `undefined` when the variable does not exist. The values are read when the code starts. `setVar` still accepts user variables only.
  - `CourseCraft.setVar(name, value)` writes a variable. The value must match the variable's kind; a wrong type or unknown name is ignored with a console warning. A write goes back into the runtime as `Input::SetVariable`, so `variable_changes` triggers fire exactly as they would for a `set_variable` action.
  - `CourseCraft.jump(slideId)` goes back into the runtime as `Input::Jump`, which performs the same jump as `jump_to_slide { id }`.
  - A single script execution accepts at most 1,024 `setVar`/`jump` calls; any calls beyond that limit are ignored with a console warning.
  - Per player turn, at most 64 follow-up inputs (from JavaScript or media callbacks) are dispatched iteratively; exceeding that cap stops further follow-up dispatches and emits `Effect::Warning`.
  - The code is wrapped so an exception is caught and logged to the console; the learner keeps playing.
  - A syntax error is caught the same way. The helper works only while the code runs: calls made later (from `setTimeout`, promises or event handlers) do nothing.
- **Desktop player:** ignores the action and logs "JavaScript runs in the published course".
- **Editor preview:** ignores the action and adds "JavaScript runs in the published course" to its effect log.
- **`simulate`:** prints the effect as JSON like any other effect.

JavaScript is not part of `PlayerState` or `suspend_data`. It runs only in the published web player, never in preview, offscreen renders or the desktop player.

## Input objects

`text_entry`, `slider`, `dial`, `checkbox` and `radio_group` objects (see [course-model.md](course-model.md#input-objects)) show a value read from their variable on every frame. A change the learner makes goes to the runtime as `Input::SetInputValue { object, value }`. The runtime does not trust the host:

1. The object must be on the current slide, on screen (visible layer, timing window, not `hidden`), and be an input object. A missing object or a non-input emits a `warning`.
2. A `disabled` input ignores the input silently and changes nothing. So does a base input while a visible layer has `prevent_base_clicks`.
3. The value's kind must match the widget: text for text entry and radio, number for slider and dial, true/false for checkbox. A mismatch emits a `warning`.
4. Text is truncated to `max_chars` characters (on a character boundary) when `max_chars` is non-zero. Slider and dial numbers are clamped to `min..=max` and snapped to `step` measured from `min` (step 0 is continuous). A radio value that is not one of the option values emits a `warning` and changes nothing.
5. The accepted value is assigned to the input's variable through the same path as `set_variable`, so `variable_changes` fires only when the value actually changes. Nothing else fires: there is no `click` and no new effect.

The host commits at these moments:

- **Text entry:** Enter on a single-line field, or when focus leaves the field (including multiline), whether by click, `Tab` or a screen-reader focus change. Typing alone does not commit.
- **Slider and dial:** continuously while dragging, each time the snapped value changes, and on pointer press. Arrow keys move one step (Shift ten); Home and End jump to `min` and `max`. A vertical slider has `min` at the bottom. A dial's angle is measured clockwise from 12 o'clock between `start_angle` and `end_angle`.
- **Checkbox:** a click, or Space/Enter while focused.
- **Radio:** a click on an option, or Left/Up and Right/Down while the group is focused.

Because the displayed value is read from the variable, a `set_variable` or `set_input_value` on the same variable moves the widget on the next frame, on the canvas (with the variable's default), in preview, in the player and in offscreen renders.

## Key presses

`Input::KeyPressed { key }` fires the event `key_pressed {key, object?}`. `key` is one of `a`–`z`, `0`–`9`, `arrow_up`, `arrow_down`, `arrow_left`, `arrow_right`, `enter`, `space` or `escape`. Validation rejects anything else, including uppercase names; matching is case-insensitive at run time.

- Without `object`, the trigger fires anywhere on the current slide. It never fires while a text entry or a fill-in field is taking the learner's typing.
- With `object`, it fires only while that object has keyboard focus. The renderer reports focus with `Input::FocusChanged { object }` and still lets focus-free triggers fire on the same key.
- A focused control owns the keys it already uses, and those keys do not also fire a trigger: Space/Enter on a button, checkbox, marker or draggable object; arrows on a slider, dial, radio group, hotspot or player-chrome slider; arrows and Space on a scroll panel (Space does not fire a Space key trigger while a panel is focused); Tab for focus movement. Previous/Next navigation owns an arrow only when it actually changes slides. Other keys still reach key triggers.
- The editor preview closes on Escape unless the current slide has an `escape` key trigger; a trigger that uses Escape claims it first.
- While a lightbox is open the runtime is on the box slide, so only the box slide's triggers fire. Escape closes the box first.
- Key presses are not stored in `PlayerState` or `suspend_data`.

## Draggable objects

Any non-question object may set `drag: {targets, snap, return_on_miss}` (see [course-model.md](course-model.md#draggable-objects)). `targets` lists object ids on the same slide, `snap` defaults true and `return_on_miss` defaults true. An empty target list means every drop is a miss. Validation rejects unknown targets and a drag spec on a question widget.

The renderer sends `Input::ObjectDropped { object, x, y }` on release, with `x` and `y` the object's new top-left in slide coordinates. A press that moves less than 3 px is an ordinary click and sends no drop. While moving, the object follows the pointer above everything else, clamped inside the slide.

The runtime does not trust the host:

1. The object must be on the current slide, live (visible layer, timing window, not `hidden`), and have a `drag` spec. Otherwise `warning` and nothing changes. A `disabled` object, or a base object while a visible layer has `prevent_base_clicks`, ignores the drop silently: no warning, no movement, no `dropped_on`. The renderer does not offer the pick-up for such an object either.
2. Non-finite coordinates emit `warning` and nothing changes. Finite coordinates are clamped so the object stays inside the slide.
3. The first id in `targets` whose current frame contains the dropped object's centre is the hit. A hidden or absent target is skipped.
4. On a hit the object's offset is stored in runtime-only `object_positions`; with `snap` it is centred on the target, otherwise it stays where released. It emits `Effect::ObjectMoved { object, offset }`, then `Effect::ObjectDropped { object, target }`, then `dropped_on {object, target}` for triggers.
5. On a miss, `return_on_miss` leaves the object at the position it had before the drag (which may itself be an earlier drop); otherwise it stays where released. Either way it emits `ObjectMoved` and no `dropped_on`.

`object_positions` resets on slide entry, is restored when a lightbox closes and is never written to `suspend_data`. Composition and hit testing add that offset, on top of motion paths and entrance/exit animation. The inspector's **Draggable** switch edits the spec through `object.set_drag`; the trigger form's `dropped_on` pickers list draggable objects and their targets.

Keyboard follows drag-and-drop questions: on a focused draggable object, Space or Enter picks it up, arrows (or Tab/Shift+Tab) cycle through its targets, Space or Enter drops it, and Escape cancels and sends nothing. The web access layer announces "draggable" and uses the existing live region for picked up, over target and dropped.

## Object intersections

`objects_intersect {a, b}` fires when two objects' frames start to overlap; `objects_stop_intersecting {a, b}` fires when they stop. Trigger matching treats `(a, b)` and `(b, a)` as the same pair.

- Frames are computed by the runtime after every clock tick, timeline seek, motion-path move, state change (including one made by a trigger action), layer show or hide and drag drop, and after each event the runtime processes, using each object's current position including motion-path and drag offsets.
- Objects start "not intersecting" on slide entry, so a pair that is already overlapping fires `objects_intersect` once at slide start. Events fire once per transition, not every frame.
- Hidden objects never intersect. An object is hidden when its state is `hidden`, when it is outside its timing window or exit animation, when it is on a hidden layer, or when a visible layer has `hide_base_objects`.
- Intersection pairs are runtime-only, reset on slide entry and never written to `suspend_data`.

## Timers

A `timer` counts down from `duration_ms` in `coursecraft-logic` while its owning timeline runs (see [course-model.md](course-model.md#timers-and-progress-meters)). Actions `start_timer { timer }`, `pause_timer { timer }` and `reset_timer { timer }` control it; validation requires the named object to be a timer on the same slide (base layer or any layer).

1. **Slide entry resets every timer on the slide.** Each timer returns to its full duration, stopped, with autostart armed. Leaving the slide and coming back resets them again.
2. **Autostart begins when the owning clock reaches the object's start time.** A base-layer timer follows the base clock; a layer timer follows its layer's clock. Only the part of the tick after the start time counts. A timer with `autostart: false` waits for `start_timer`.
3. **A running timer loses the distance its owning clock moved this tick.** It stops while the player's pause is on, while its base timeline is held (an author `pause_timeline` or a visible `pause_base_timeline` layer), and while a lightbox freezes the base slide. A timer on a hidden layer does not run. Resuming continues from the remaining time. Validation emits a warning when a timer's duration exceeds its owning timeline's duration, since it will stop early and never reach its end.
4. **`timer_ends { timer }` fires exactly once when the countdown reaches zero**, including when one large tick jumps past zero. The final tick clamps the remaining time at zero.
5. **`start_timer`** starts or resumes a timer and emits `Effect::TimerStarted`. On an ended timer it does nothing until the timer is reset.
6. **`pause_timer`** stops a running timer and emits `Effect::TimerPaused`. Pausing an already stopped timer emits nothing.
7. **`reset_timer`** returns the timer to full duration, stopped and un-ended, and emits `Effect::TimerReset`. A reset timer does not autostart again; only `start_timer` restarts it.
8. **Effects are the audit trail:** `timer_started`, `timer_paused`, `timer_ended` and `timer_reset` are effects, so `simulate` prints them like any other effect. Clock ticks in `simulate` drive timers the same way the player does.
9. **Timers are runtime-only.** They are never written to `suspend_data`; resuming always starts them full.

### The `Timer.<id>.Remaining` variable

Each timer exposes a built-in-style read-only variable named `Timer.<object id>.Remaining` holding the whole seconds remaining, rounded up (a fresh 5000 ms timer reads 5 until a whole second elapses).

- It resolves everywhere a built-in variable does: `%Timer.t1.Remaining%` in text references and `compare` conditions. Validation rejects writes to it (`set_variable`, and the editor's set-variable action), exactly like the built-ins.
- It updates each tick without firing `variable_changes` on every tick: the `variable_changes` event for that name fires once per whole-second change, so a trigger listening for it runs once per second, not once per tick. No `VariableChanged` effect is emitted for it.
- `reset_timer` jumps the value back to the full duration; that jump also fires one `variable_changes` when the whole-second value changes.

## Progress meters

A `progress_meter` draws a number variable's current value between `min` and `max` in every target through one code path (see [course-model.md](course-model.md#timers-and-progress-meters)). It is not an input: the learner cannot change it, `set_input_value` on it warns like any non-input, and it never enters the keyboard focus order on its own. Values outside the range clamp; the displayed value is read from the variable every frame, so a `set_variable` action moves it on the next frame. In the access tree it is `role="progressbar"` with `aria-valuemin`, `aria-valuemax` and `aria-valuenow` from the meter's range and the variable's current value.

## Markers

A `marker` opens a small label card. The renderer sends `marker_toggled {object}` when the dot is clicked or activated by keyboard.

1. The object must be on the current slide, on screen (visible layer, timing window, not `hidden`), and be a marker. A missing object or a non-marker emits a `warning`.
2. A `disabled` marker ignores the toggle silently.
3. If this marker is open, it closes. Otherwise any other open marker closes first, then this one opens. If a `marker_closed` trigger jumps to another slide (or exits), the input ends there: the new marker does not open.
4. A base-layer marker ignores `marker_toggled` silently while a visible layer has `prevent_base_clicks`. A marker on a layer is not blocked by its own layer.
5. Opening emits `Effect::MarkerOpened {object}` and the `marker_opened {object}` event. Closing emits `Effect::MarkerClosed {object}` and `marker_closed {object}`. Triggers for both events run normally.
6. Only one marker on a slide is open at a time. The open marker is player state, is reset on slide entry and is never written to `suspend_data`.
7. Clicking any other object closes an open marker before that object's own click triggers run. If a `marker_closed` trigger jumps slides, the click ends there and does not reach the new slide. Background clicks and Escape send `markers_closed`, which closes it if open and does nothing otherwise.
8. If the open marker stops being live (its layer hides, a layer with `hide_base_objects` covers it, its state becomes `hidden`, or it leaves its timing window or finishes an exit animation) or its state becomes `disabled`, `marker_open` clears silently with no event or effect.

The card text follows the dot size. With `dot` the smaller side of the marker's frame, the card scale is `clamp(dot / 36, 0.5, 8)`. The body text is `14 × scale` px, the title is `16 × scale` px, and the card is at most `360 × scale` px wide (never wider than the slide). A default 36 px dot gives exactly 14 px, 16 px and 360 px. An explicit run `size` still wins.

The renderer draws the label card above the other objects of its own layer: a base marker stays below any visible layer, and a marker on a layer is above that layer. The card is not a hit target; the dot remains the marker's target.

## Scrolling panels

A `scroll_panel` clips and moves the objects whose `panel` names it (see [course-model.md](course-model.md#scrolling-panels)).

- `panel_scrolled {object, offset}` for a panel that is not on screen (hidden, outside its timing or on a hidden layer) emits `Effect::Warning` ("scrolling panel … is not on screen") and changes nothing. Otherwise it is clamped to `0..=content_height - frame.height`. Non-finite offsets become 0. A non-finite or negative content height is treated as 0. The offset is player state, resets on slide entry and is never written to `suspend_data`.
- `Player::panel_offset(object)` is the current offset. Children are drawn and hit-tested moved up by it, and clipped to the panel's frame. A child wholly outside the viewport is not hit-testable, not in the keyboard focus order and not announced.
- The renderer sends the input for a mouse wheel over the panel, dragging the scrollbar thumb, dragging the content, and PageUp/PageDown/Home/End/arrows while the panel has keyboard focus. Arrow keys scroll 40 slide pixels, PageUp/PageDown about one viewport, and Home/End jump to the ends. Dragging the scrollbar thumb moves the content the same way as the thumb (down scrolls down); dragging the content itself moves it with the pointer.
- When keyboard focus lands on a partly hidden child, the renderer scrolls the panel just enough to show it.
- Offscreen renders always draw at offset 0.

## Lightboxes

`lightbox_slide { slide }` shows another slide over the current one. `close_lightbox` closes it. The renderer sends `Input::CloseLightbox` for the × button and Escape; a `key_pressed` input of `escape` closes an open lightbox too.

1. The target slide must exist in play order and must not be the slide the trigger belongs to. Validation rejects both statically; at run time a missing slide or the current slide produces `Effect::Warning`.
2. Opening saves the current slide's runtime (clock, visible layers, layer clocks, media state, motion paths, offsets and rotations, selections and panel offsets), pauses its playing media with `Media { Pause }`, and emits `Effect::LightboxOpened { slide }`. The base clock does not advance and its `timeline_starts` does not fire again on close.
3. The lightboxed slide enters from its start (a sequence question gets its shuffled order): its base clock is 0, its layers are hidden, its own triggers run, its `timeline_starts` fires, and autoplay media start. Variables, answers and visited slides are shared. The slide is marked visited. Outside answer review, a locked, already answered question slide shows its outcome layer, by the same rule as Safe resume on answered questions.
4. Only one lightbox is open at a time. `lightbox_slide` while one is open stops the old box's media, emits `LightboxClosed` for it, then opens the new slide over the same paused base. A box cannot open the base slide over itself: that `lightbox_slide` warns and changes nothing.
5. While a lightbox is open, [`Player::current_slide`] is the slide inside the box. The base slide takes no clicks, hover or keyboard focus, and the player's Next/Previous controls are disabled (`Effect::Warning`).
6. `close_lightbox`, `Input::CloseLightbox` or Escape stops the box slide's media, emits `Effect::LightboxClosed { slide }`, and restores the base runtime exactly. A base media object resumes with `Media { Play }` only when it was playing when the box opened; one the author had paused stays paused. No `slide_entered` or `timeline_starts` effect is emitted for the base.
7. `jump_to_slide`, a slide text link, `Input::Jump`, `retry_quiz`, `review_quiz` and `exit_review` inside a lightbox close it first (without resuming base media) and then perform the navigation. `Input::GoTo` from the slide menu still enforces `player.navigation` while a lightbox is open.
8. The box is runtime-only: it is never written to `suspend_data`. Resuming always enters the saved base slide.

The renderer dims the base with black at 55% (fading in unless reduced motion), scales the box slide to 85% of the slide rect, centres it with a soft border, and draws a × close button at its top-right. Inside the box every slide coordinate goes through the box transform, so hit testing, drag, inputs, scrolling panels and markers map correctly. Web video and web object elements hide while a lightbox is open. The backdrop takes no press: only the × button or a `close_lightbox` trigger closes. Focus moves into the box and is trapped there, including the close button, and returns to the object that opened it when the box closes. On the web the box is a `role="dialog"` container with `aria-modal="true"`, labelled by the slide's title.

## Zoom picture

A picture with `zoomable: true` can be shown enlarged over the slide. `Input::Click` on it (a pointer click, or Enter or Space on its keyboard focus) opens it.

1. **One rule, with or without triggers.** The click runs exactly as for any object: its `click` triggers, then the built-in `selected`/`visited` rule (see Built-in states after a click). The picture opens **last**, so a picture with no click trigger opens, and a picture with click triggers runs them first and then opens. It opens only if all of these still hold after the triggers: the slide did not change (`epoch` unchanged, the course has not exited), the lightbox is the same one (a trigger that opened or closed a lightbox leaves no zoom), and the picture can still take a click (not `hidden`, not `disabled`, on screen, not blocked by a `prevent_base_clicks` layer).
2. **Who zooms.** Only a plain picture on the current slide (base or a visible layer, or inside the open lightbox's slide). A `decorative` picture never zooms (it is out of the keyboard order, so a keyboard learner could not reach it; `validate()` warns). A picture that belongs to an **interactive group** does not zoom on its own: the click acts on the group (see Interactive groups) and `validate()` warns. Master pictures are drawing only.
3. **State.** `PlayerState.zoom` holds the enlarged picture's id. It is runtime-only: it is never written to `suspend_data` (it is in the "Not stored" list under Suspend and resume), and a resume never shows it. Opening emits `Effect::ZoomOpened { object }`; closing emits `Effect::ZoomClosed { object }`.
4. **Modal.** While a picture is enlarged the slide takes no `click`, `link_clicked`, `hover_start` or `hover_end`, and `Player::keyboard_objects()` is empty. Every key except Escape is swallowed (no `key_pressed` trigger fires). The timeline, media and timers keep running underneath; the zoom pauses nothing. `Next`, `Previous`, `go_to` and trigger navigation still work, and a slide change clears the zoom.
5. **Closing.** `Input::CloseZoom` (the close button, or a click on the dimmed backdrop outside the picture) and a key `escape` close it. Unlike a lightbox, a backdrop click closes. A zoom opened inside a lightbox closes first on Escape; the lightbox stays until the next Escape. The zoom also clears, with `ZoomClosed`, when the slide changes, a lightbox opens or closes, the course restarts, or the picture stops being able to take a click (for example a timeline trigger hides it).
6. **Drawing.** The renderer dims the whole slide with black at 72 % (no fade, so reduced motion changes nothing), then draws the picture's own composed item fitted inside 90 % of the slide rect, centred, with its aspect ratio (its frame's width over height) kept, upright and fully opaque, so adjustments, shape, border and every other picture style show exactly as on the slide. A round × close button sits on the picture's top-right corner. The picture is not clipped by the slide's panels. Web video and web object elements hide while a picture is enlarged. The shared renderer draws it, so the editor preview and the web player match.
7. **Pointer and keyboard.** A zoomable picture shows the zoom-in cursor on hover, is a keyboard focus stop (in reading order, like a button), and is announced with the picture's alt text. When it opens, focus moves to the × button and is trapped there (it is the only stop); when it closes, focus returns to the picture.
8. **Screen readers.** The enlarged picture is a modal dialog (`role="dialog"`, `aria-modal="true"`) labelled by the picture's alt text (its description, name or the word "Image" when alt is empty). The × button is read inside it, named by the chrome string `closeZoom` (`Close picture`); the slide behind is not read.

## Video in a new window

A video with `new_window: true` stays as a poster with a play button on the slide and plays in a modal overlay window when activated (`Input::Click` via pointer click, or Enter or Space on its keyboard focus).

1. **One rule, with or without triggers.** The click runs the object's `click` triggers and then the built-in `selected`/`visited` rule (without running the inline video click-to-toggle rule). The modal video window opens **last**, only if all of these still hold after triggers: the slide did not change (`epoch` unchanged, the course has not exited), the lightbox is the same one, and the video can still take a click (not `hidden`, not `disabled`, on screen, not blocked by a `prevent_base_clicks` layer).
2. **Who opens.** Only a non-decorative `Video` with `new_window: true` on the current slide (base, a visible layer, or inside the open lightbox's slide). A `decorative` video never opens (it is out of the keyboard order; `validate()` warns). A video in an **interactive group** does not open on its own: the click acts on the group (`validate()` warns).
3. **No inline autoplay.** A video with `new_window: true` never autoplays inline when entering the slide, crossing its `timing.start_ms`, or seeking the timeline.
4. **State and media hand-off.** `PlayerState.video_window` holds the open video's id and is runtime-only (never written to `suspend_data`, so a resume never shows it). Opening closes any open zoom first, pauses every currently `Playing` slide media object (`MediaPlaybackState::PausedByVideoWindow` + `Effect::Media { Pause }`) and course background audio if playing, emits `Effect::VideoWindowOpened { object }`, marks the video `Playing` in `media_playback`, emits `Effect::Media { object, op: MediaOp::Play }`, and if `trim.start_ms > 0` emits `Effect::MediaSeek { object, ms: trim.start_ms }`. While the window is open, other slide media that autoplays or is released from a player or base-timeline pause is held as `PausedByVideoWindow` (retaining any pending start seek) instead of playing over the modal video, and base-timeline pauses do not pause the modal video; `exit_course` also stops background audio held by the window.
5. **Modal.** While the video window is open, the slide takes no `click`, `link_clicked`, `hover_start` or `hover_end`, and `Player::keyboard_objects()` is empty. Every key except `Escape` is swallowed (no `key_pressed` trigger fires). `Next`, `Previous`, `go_to` and trigger navigation still work, and a slide change closes the window.
6. **Closing.** `Input::CloseVideoWindow` and `Escape` close it (closing the video window before any underlying lightbox on `Escape`). It also closes when the slide changes, a lightbox opens or closes, the course restarts, or the video stops being clickable (hidden, disabled, layer hidden, blocked by a modal layer, or its timing window ends). Closing stops the overlay video (`Effect::Media { object, op: MediaOp::Stop }`), resumes media paused by the window (respecting `player_paused` → `PausedByPlayer`, and base-timeline holds → `PausedByTimeline`, plus background audio; slide change and restart do not resume old slide media), and emits `Effect::VideoWindowClosed { object }`.

## Learner pause, resume and seek

These are the learner's controls. They never change the author's `pause_timeline`, `pause_media` or `pause_base_timeline`.

**`player_pause` / `player_resume`** set a runtime-only player-paused flag in `PlayerState`. It is runtime-only and kept out of `suspend_data`, like `media_playback`.

- While the flag is set, `tick` advances no clock, no motion path and no timer: `timeline_reaches`, `timeline_ends`, animation completions and autoplay crossings all stop. Other inputs — clicks, keys, questions, navigation and their triggers — still run.
- `player_pause` gives every media object tracked as `Playing` (base layer or any visible layer) `Media { Pause }` and marks it `PausedByPlayer`. `player_resume` gives exactly those `Media { Play }` and marks them `Playing`. Objects in `Paused` (author `pause_media`) or `PausedByTimeline` are not touched.
- If the author's base timeline is still held when the player resumes (`pause_timeline` on the base, or a visible `pause_base_timeline` layer), a **base-layer** object resumed by the player becomes `PausedByTimeline` again at once and gets no `Play`. The author's hold wins.
- Media started by a trigger while the player is paused (`play_media`, or autoplay on a layer shown during the pause) is tracked as `PausedByPlayer` and emits no `Play` effect; it starts from its trim start (0 when untrimmed) when the player resumes.
- Entering another slide clears the flag before that slide's autoplay, so the next slide plays. Opening a lightbox slide clears it the same way, so the lightbox's own autoplay and clocks run. Closing the lightbox resumes media the pause was holding, unless a visible `pause_base_timeline` layer on the base still holds the slide.
- Both inputs are idempotent: repeating the current state changes and emits nothing.

**`player_seek { ms }`** moves the clock of one timeline, chosen by the visible layers. It is safe for any `ms`: no panic and no overflow.

**Seekbar behaviour.** `player.seekbar` (course-wide) is checked before the target is chosen:

- `free` (default): no extra rule; the target rules below apply.
- `locked`: every `player_seek` is refused with `Effect::Warning` and nothing moves, on every slide and layer. The seekbar still shows progress.
- `until_timeline_ends`: a seek is refused the same way until the current slide's base timeline has reached `slide.duration_ms` on this visit or an earlier one (the `timeline_completed` set from "Player navigation modes", including its resume rule). After that, the target rules below apply, also on later visits. A layer target is gated by the slide's base timeline, not by the layer's.
- `Player::seekbar_locked()` reports whether this rule refuses a seek right now; while it does, `seek_allowed()` and `seek_info().seek_allowed` are false, so every host dims the seekbar and its keys send nothing.

The target is chosen by taking visible layers **front to back** (the topmost first):

1. A layer with `allow_seek: no` refuses the seek: `Effect::Warning`, nothing moves, and `seek_info` reports seeking not allowed.
2. A layer with `allow_seek: yes`, or with `auto` and `pause_base_timeline` on, is the target. Its clock moves, clamped to `0..=layer.duration_ms`, with the forward and back rules below. Its autoplay media follows the same rules as base media.
3. Otherwise the target is the base clock, clamped to `0..=slide.duration_ms`, as before. A visible `pause_base_timeline` layer with `auto` now takes rule 2, so the old refusal only remains for a held base clock that still ends up as the target: a seek of a held base clock is refused with `Effect::Warning` and nothing moves.

`auto` on a layer without `pause_base_timeline` leaves the target as the base, as today. An author `pause_timeline` on the base does not refuse a seek: the clock moves and stays paused.

- **Forward:** every cue crossed fires in time order with the same rules as one `tick` of that length: `timeline_reaches`, entrance/animation completions, autoplay at `timing.start_ms` (with `Media { Play }` and state `Playing`), and `timeline_ends` once on reaching the duration. For a layer target, a layer with `hide_when_timeline_ends` is then hidden after those triggers. The event queue rules apply, including a slide jump during the seek dropping the rest of the old slide's events. The events the seek crossed run first; only then is timeline media repositioned (`MediaSeek`, `Media { Play | Stop }`), and not at all when one of those events left the slide or hid the layer.
- **Back:** the clock moves and is no longer "ended", so cues after it fire again when later crossed and `timeline_ends` can fire again. No event fires for the backward movement itself. Variables, states, visible layers, visited slides, motion paths and offsets are not undone.
- **Media:** after any `Play`, the runtime handles each audio or video object with `autoplay: true` on the target timeline:
  - If its `timing.start_ms` is after the new position, or it is outside its timing window there, it receives `Media { Stop }` if it was tracked and is forgotten.
  - If it starts at or before the position and is on the timeline, it receives `Effect::MediaSeek { object, ms: position - start_ms }`. A tracked paused object (`Paused`, `PausedByTimeline`, `PausedByPlayer`) gets only `MediaSeek`; a stopped object gets `Media { Play }` then `MediaSeek`; while the player is paused an untracked object becomes `PausedByPlayer` and gets only `MediaSeek`.
  - Media started by a trigger (not by `autoplay`) is never moved or stopped by a seek.
- Object visibility follows the new clock on the next frame, including exit animations, because composition samples the clock.
- `Player::seek_info()` is the read-only accessor for the UI. When a layer is the target it reports that layer's elapsed ms and duration; otherwise it reports the base clock and slide duration. It also reports whether the player is paused and whether seeking is allowed (false for a `no` layer, a held base target, or a seekbar locked by `player.seekbar`).

## Layers

- `show_layer` on a visible layer does nothing. Otherwise, if the layer has `hide_other_layers` (default true), every other visible layer is hidden first. The layer's clock is chosen by `revisit` (see below) and `timeline_starts {layer}` is queued only when that clock is 0.
- `slide.layers` runs back to front and `visible_layers` stays in that authored order, not the order layers were shown. A new visible id is inserted at its `slide.layers` position. Resuming a saved state reorders `visible_layers` the same way and drops nothing.
- **`prevent_base_clicks`.** While any visible layer has it, the base layer takes no clicks, input values, drops, marker toggles or question inputs (see Questions), and its controls leave keyboard focus and the accessibility tree. Static master objects stay; playing master objects are base-layer objects (see Slide masters).
- `hide_layer` with no `layer` hides the owner. On the base layer that is a validation error.
- **`hide_base_objects`.** While any visible layer has it, base-layer objects are not drawn, take no clicks, and leave keyboard focus and the accessibility tree. Static master objects stay; playing master objects are base-layer objects (see Slide masters). The base clock, base triggers and base media carry on (`pause_base_timeline` still governs pausing). `Player::base_objects_hidden()` is the read-only accessor; composition, focus, access and hit testing all read it. Questions on the base are treated as base objects for drawing. **[verify]**
- **`hide_when_timeline_ends`.** When the layer's clock reaches its duration, `timeline_ends` for that layer fires first and its triggers run. Then the layer is hidden by the same path as a `hide_layer` action, including base media resume. If a trigger already hid it, nothing more happens. A layer whose `duration_ms` is 0 is not auto-hidden. **[verify]**
- **Layer revisit.** Applies when a layer is shown again within the same slide visit, or on a later visit:
  - `auto`: today's behaviour. The clock restarts at 0 and object states are kept.
  - `reset`: the clock restarts at 0 and the layer's object states return to `initial_state`.
  - `resume`: the clock continues from where it was when the layer was last hidden. Object states are kept. Media that was playing when hidden does not auto-restart unless its timing window is crossed again: autoplay runs only for cues after the resumed position. `timeline_starts` fires only if the clock is at 0. A layer whose saved clock had ended stays ended and never re-fires `timeline_ends`, unless it has `hide_when_timeline_ends`: that one starts over from 0, or it would stay on screen for good. **[verify]**
- Saved layer clocks are runtime-only, kept per layer id, and never encoded in `suspend_data`.

## Slides

On entry the runtime does the following:

1. Bumps the epoch.
2. Resets the base clock (or restores it for `revisit: resume`, below).
3. Hides all layers (or restores them for `revisit: resume`).
4. Clears the choice selection.
5. Marks the slide visited.
6. Initialises object states, on the **first visit only**: later visits resume the saved state, which is what authors expect. **[verify]**
7. Emits `slide_entered`.
8. Queues `timeline_starts` when the base clock is 0.

**Slide revisit** applies on entering a slide already visited:

- `auto`: today's behaviour (the steps above).
- `reset`: as `auto`, plus every object state on the slide and its layers returns to `initial_state`, and saved layer clocks for that slide are forgotten.
- `resume`: object states are kept, the base clock restarts from where the learner left it, and layers that were visible when they left are shown again with their saved clocks. `timeline_starts` is queued only if the clock is 0. On leaving a slide, the runtime saves its clock and visible layers (runtime-only, never in `suspend_data`). `Player::resume` after a relaunch still follows the existing rule above. **[verify]**

Variables, answers and visited slides are never reset by any of these.

`jump_to_slide next` on the last slide and `previous` on the first slide do nothing. `jump_to_slide last_visited` pops entries from the runtime-only `visit_history` (at most 50 entries; never in `suspend_data`, so after a resume `visit_history` starts empty and `last_visited` acts like `previous`) until it finds a slide currently in play order different from the current slide — discarding any missing or same-slide entries along the way — and enters it without pushing the current slide back onto `visit_history`, falling back to `previous` if none remain. `jump_to_slide { scene }` jumps to that scene's start slide (see Start slides).

## Start slides

A scene may name a start slide (`Scene.start_slide`, a slide in that scene; unset means the scene's first slide). The course also has its own `start_slide`. Entering a scene from outside at the course start, by a scene jump, or by Next crossing the boundary lands on its start slide; Previous is not a scene entry and always goes to the adjacent slide in play order (see below). Everything within a scene is unchanged. No slide becomes unreachable: slides before a scene's start slide still play when reached in order inside the scene, or by a jump to them.

- **Course start.** `Input::Start` (and `restart_course`) opens on `course.start_slide` when set (the older rule, unchanged); when it is not set, on the first non-empty scene's start slide; the first slide only when no scene has slides. `course.start_slide` always wins over a scene start.
- **Jump to a scene.** `jump_to_slide { scene }` lands on that scene's start slide.
- **Next across a scene boundary; Previous never.** The Next button, swipe, and the `jump_to_slide next` action when their step crosses from one scene into another land on the destination scene's start slide instead of the adjacent slide. Previous — the button, its swipe, and the `jump_to_slide previous` action — never uses the start slide rule: it always goes to the adjacent slide in play order, even when that step crosses into another scene (so from a scene's first slide it lands on the previous scene's last slide, not its start slide). A step that stays inside a scene, and `last_visited`, behave exactly as before.
- **The slide menu.** A menu row names a specific slide and lands on that slide, from any scene — the start slide rule never redirects a menu pick. Locked and restricted menus gate the named slide (`can_go_to` on the row's own slide id, which is also what the menu renders as locked or unlocked).
- **Unchanged ways in.** A jump to a specific slide (`jump_to_slide { id }`), a text slide link, `CourseCraft.jump`, a lightbox (which opens the specific slide it names), and answer-review navigation all go to the slide they name.
- **Draw slides.** A course or scene start naming a draw slide lands on its first drawn question, computed from the expanded play order — the same resolution as a jump to that draw slide, including in a partial preview, where a scene jump whose start slide drew nothing in the subset sets the preview boundary signal instead of moving. A drawn question belongs to the scene of the draw slide that drew it for the Next-crossing rule above.
- **Partial previews.** A Next step crossing into a scene whose start slide is outside the preview subset falls back to the adjacent slide in the subset, so sequential preview steps still move. Previous steps are always the adjacent slide in the subset, crossing or not. A menu pick names a specific slide and lands on it when it is in the subset.

## Variables

- Types are fixed by the initial value: `bool`, `number` or `text`.
- `set_variable`'s `value` may be a literal constant or `{ "variable": "Name" }` to read another variable (including built-ins).
- `set_variable`'s `value` may also be `{ "random": { "min": a, "max": b } }`: a whole number picked each time the action runs, with both ends included. The bounds are rounded to whole numbers and a reversed range is read the other way round; a bound that is not finite or lies beyond ±2^53 is a validation error and, at play time, a `warning` that leaves the variable unchanged. It needs a number variable and works with every number operation (`assign`, `add`, …; a `divide` whose range includes 0 warns at validation, and a pick of 0 is refused like any divide by zero). A `compare` condition never takes a random value (validation error; at play time it is false).
  - **The pick.** The player keeps a pick counter `random_picks` (runtime-only, never in `suspend_data`, starting at 0). Pick number `k` seeds SplitMix64 with `((draw_seed << 32) XOR k) × 0x2545F4914F6CDD1D` (wrapping), takes its first output `r` and returns `low + r mod (high − low + 1)`; the counter then grows by 1. So a run is repeatable from its draw seed (`simulate` uses seed 0), while the editor preview and the published player seed from the clock and differ from run to run. After a resume the counter starts again at 0.
- `assign` needs the same type. `toggle` is bool only. `add`, `subtract`, `multiply` and `divide` are number only. Divide by zero and non-finite results are refused with a `warning`.
- `variable_changes` fires only when the value actually changes.
- Number equality is exact `f64` equality. Keep counters as whole numbers.
- Built-in variables fire `variable_changes` when their value changes (see [Built-in variables](#built-in-variables)); `Timer.<id>.Remaining` fires once per whole-second change (see [Timers](#timers)).

## Built-in variables

The runtime provides read-only built-in variables computed on read from `PlayerState`. They are never stored in `PlayerState.variables` and never serialized into SCORM `suspend_data`.

The list has one source: the `builtins!` table in `crates/course/src/builtins.rs` (`Builtin`, `BUILTINS`, with each one's name, kind, group and description). The runtime's `Player::builtin_value` matches every `Builtin`, so a built-in cannot exist without a value. The editor, validation and importers read the same table.

"Play order" is the order the course plays after bank draws. A drawn bank question belongs to the scene of the draw slide that drew it, even when the draw slide is the first slide of its scene. Before `start`, numbers are 0, text is empty and true/false is false, except where the table says otherwise.

| Name | Type | Value |
|---|---|---|
| `Course.Title` | text | the course's `title` |
| `Course.Id` | text | the course's `id` (what the LMS or LRS identifies the course by) |
| `Course.Date` | text | the host's date string (`YYYY-MM-DD`); empty string until the host sets it |
| `Course.SlideNumber` | number | 1-based play-order index of the current slide |
| `Course.TotalSlides` | number | number of slides in play order (also before `start`) |
| `Course.SlidesViewed` | number | play-order slides the learner has visited |
| `Course.Progress` | number | `floor(SlidesViewed * 100 / TotalSlides)`, 0–100 (0 when there are no slides) |
| `Course.TotalScenes` | number | number of scenes |
| `Course.ScenesViewed` | number | scenes with at least one visited play-order slide |
| `Course.ScorePoints` | number | sum of points of graded answers so far (same source as `results`); practice questions add nothing |
| `Course.ScorePercent` | number | `floor(ScorePoints * 100 / max points)` clamped to 100; 100 when the course has no questions (same rule as `results`) |
| `Course.TimeSpentMs` | number | milliseconds of ticks since `start` (see Time spent) |
| `Scene.Number` | number | 1-based position of the current slide's scene in `scenes` |
| `Scene.Title` | text | the current slide's scene `title` |
| `Scene.SlideNumber` | number | 1-based position of the current slide among the play-order slides of its scene |
| `Scene.TotalSlides` | number | play-order slides in the current scene |
| `Scene.SlidesViewed` | number | visited play-order slides in the current scene |
| `Scene.Progress` | number | `floor(Scene.SlidesViewed * 100 / Scene.TotalSlides)`, 0–100 |
| `Scene.TimeSpentMs` | number | milliseconds of ticks spent in the current scene |
| `Slide.Id` | text | the current slide's `id` |
| `Slide.Title` | text | the current slide's `title` |
| `Slide.Reference` | text | `Scene.Number` and `Scene.SlideNumber` joined by a dot, such as `2.3` |
| `Slide.ElapsedMs` | number | the base timeline clock of the current slide in ms (also before `start`) |
| `Slide.TimeSpentMs` | number | milliseconds of ticks spent on the current slide, over all its visits |
| `Menu.SlideNumber` | number | 1-based position of the current slide among the play-order slides that are not `hide_from_menu`; 0 when the current slide is hidden from the menu |
| `Menu.TotalSlides` | number | play-order slides that are not `hide_from_menu` |
| `Menu.SlidesViewed` | number | visited slides among those |
| `Menu.Progress` | number | `floor(Menu.SlidesViewed * 100 / Menu.TotalSlides)`, 0–100 |
| `Question.Answered` | true/false | the current slide has a question with a graded answer |
| `Question.Correct` | true/false | that answer is correct (false when there is none) |
| `Question.Attempts` | number | that answer's attempts (0 when there is none) |
| `Question.Points` | number | that answer's points (0 when there is none) |
| `Quiz.Passed` | true/false | true when the course has `quiz.passing_percent` and `Course.ScorePercent` is at or above it; false when the course has no `quiz` |
| `Quiz.PassingPercent` | number | the course's `quiz.passing_percent`; 0 when the course has no `quiz` |
| `Quiz.PassingPoints` | number | the fewest points that pass: `ceil(Quiz.MaxPoints * passing_percent / 100)`; 0 when the course has no `quiz` |
| `Quiz.MaxPoints` | number | the most points the play-order quiz questions can award (practice questions excluded) |
| `Quiz.Attempts` | number | how many times `submit_results` has run this session |
| `Quiz.Reviewing` | true/false | true while answer review is showing (see Retry and answer review) |
| `Learner.Name` | text | the learner's name set by the host; empty string when unknown |
| `Player.Language` | text | the course's `language`; empty when unset |
| `Player.RightToLeft` | true/false | `language` names a right-to-left language or script (Arabic, Hebrew, Persian, Urdu, Yiddish, Pashto, Dhivehi, Sindhi, Uyghur, Sorani, Syriac, or an `Arab`, `Hebr`, `Thaa`, `Syrc` or `Nkoo` script subtag) |
| `Timer.<id>.Remaining` | number | whole seconds remaining on that timer, rounded up (see [Timers](#timers)) |

- **Naming and collision:** Built-in names contain a dot (`.`), whereas user variable names are restricted to `[A-Za-z0-9_-]`. They can never collide.
- **Read-only:** Triggers cannot modify built-in variables. Any `set_variable` targeting a built-in variable is rejected by validation.
- **Change events:** A `variable_changes` trigger may name a built-in. On entering a slide, the runtime records the current value of each built-in that an enabled trigger on the slide or its layers listens to; entering fires nothing. After each event the runtime handles, and at the end of each tick, it compares those values again and queues one `variable_changes` for each built-in whose value moved, in the order the triggers first name them. Clocks (`Course.TimeSpentMs`, `Scene.TimeSpentMs`, `Slide.TimeSpentMs`, `Slide.ElapsedMs`) are compared in whole seconds (`floor(ms / 1000)`), so they fire at most once per second. No `VariableChanged` effect is emitted for a built-in.
- **Time spent:** each `tick` after `start` adds its `ms` to the course total, the current slide's scene and the current slide, at the end of the tick. Ticks ignored because the learner paused or answer review is showing add nothing. The totals are runtime-only (`PlayerState.time_spent`), never in suspend data, so they restart at 0 after a resume.
- **Conditions:** Conditions can inspect built-in variables via `compare { variable, op, value }`, where they are type-checked by the built-in's kind: numbers accept numeric comparisons, true/false accept `eq`/`ne`, text accepts `eq`, `ne`, `contains`, `eq_ignore_case` and `contains_ignore_case`.

**Hosts.** The host sets `Learner.Name` and `Course.Date` with `Player::set_host_info(HostInfo { learner_name, date })`, which replaces both. Names are capped at 200 characters and dates at 32, cut on a character boundary. The SCORM bridge reads `cmi.core.student_name` (1.2) or `cmi.learner_name` (2004), and the xAPI bridge reads the launch actor's `name`; standalone players leave the name empty. Hosts format today's date with `civil_date(unix_secs) -> String`, which returns `YYYY-MM-DD` for years 1970–9999 and an empty string outside that range. Host info is runtime-only (`PlayerState.host`) and never written to suspend data.

## Text references

The runtime provides pure text reference replacement via `Player::display_text(&self, text: &str) -> String`.

- **Substitution:** Replaces `%Name%` with the current value of the referenced user variable or built-in variable `Name`.
- **Formatting:**
  - Numbers: whole numbers print without decimals (`3`, not `3.0`); non-whole numbers format with up to 2 decimal places and trailing zeros trimmed (`2.5`, `0.33`). Non-finite numbers print as `0`.
  - Booleans: `true` or `false`.
  - Strings: inserted as-is.
- **Escapes and unmatched names:**
  - `%%` represents a literal `%` character (for example, `100%%` renders as `100%`).
  - Unknown variable names remain unchanged, including their `%` delimiters (for example, `%nope%` stays `%nope%`).
  - A lone `%` without a closing `%` is left as-is.
  - Names inside `%…%` are matched case-sensitively and capped at 128 characters; longer sequences are left unchanged.
- **Resource protection:** Output string length is strictly capped at 64 KiB (65536 bytes) to prevent hostile input from exhausting memory. Parsing never panics on any input.
- **Render context:** Text substitution is applied at render time in the player and preview only: text object runs, button labels (including the runs of a button state's `runs`), state `text` overrides, question prompts, and question choices. The editor canvas and slide thumbnails preserve authored text with `%Name%` placeholders untouched.
- **Rich text runs:** In text objects with runs, `%var%` substitution is applied per run independently. A reference split across two runs (e.g. `%Cour` in run 1 and `se.Progress%` in run 2) is not substituted.
- **State text overrides:** When an object state defines a `text` override, it replaces the entire content with a single run using the paragraph style defaults.

## Conditions

`all`, `any`, `not`, `compare {variable, op, value}` and `object_state {object, state, is}`. Conditions can be nested at most 32 levels deep. In `compare`, `value` may be a literal constant or `{ "variable": "Name" }` to compare against another variable (comparing variables of different kinds is a validation warning and evaluates to `false`). `lt`, `le`, `gt` and `ge` compare numbers only. `contains`, `eq_ignore_case` and `contains_ignore_case` apply to text only (the ignore-case operators compare Unicode lowercase).

## Questions

**Blocked base questions.** While a visible layer has `prevent_base_clicks`, the base slide's question inputs are ignored silently, with no warning and no state change: `select_choice`, `text_entered`, `sequence_moved`, `match_selected`, `word_bank_placed`, `hotspot_clicked`, `hotspot_marker_removed` and `drag_dropped`. The same rule hides the base question's controls from keyboard focus and the accessibility tree, switches off their hover cursor, and stops a drag from picking up a drag item. `Player::base_clicks_prevented()` reports the rule. The inputs work again when the layer hides. This is the same rule as for base objects (see Clicks and Input objects).

**Feedback layouts.** `Course.feedback_layouts` is authoring-only: the player never plays it, the published `course.json` drops it, and no trigger may target it (`jump_to_slide` to `feedback_layouts` is a validation error). It changes what generation produces, not how feedback runs: a feedback layer copied from a layout behaves exactly as one built from the default, with the same `correct_layer` / `incorrect_layer` / `try_again_layer` rules above.

Learner choices live in runtime state and are cleared on slide entry, together with `selected`:

- `text_entry` (string) — fill-in and numeric text.
- `sequence` (ordered choice ids) — the current sequence order.
- `matches` (pair id of the left → pair id of the chosen right).
- `word_bank` (blank index → bank index in it, `None` for an empty blank) and `word_bank_order` (the bank indices in their shuffled display order) — a word bank question's fills. The bank is the question's correct words in blank order followed by its distractors.
- `hotspot_markers` (slide coordinates) — markers the learner has placed, at most `markers`.
- `drops` (drag item id → drop target id) — which target each item sits on.

Drag item positions are the same `object_offsets` map motion paths use (see Animations). Slide entry clears that map, so drag positions reset with the markers and drops.

None of these are written to suspend data. Resume re-enters the slide, so they start empty and a sequence question is shuffled again.

- `select_choice`: for multiple choice, multiple response, and true/false it selects a choice (multiple choice and true/false replace the selection; multiple response toggles). For fill-in, numeric, word bank, sequence, matching, hotspot, and drag-and-drop it emits `warning` and changes nothing. A choice that becomes selected queues the event `choice_selected {choice}`; a trigger with `choice_selected` and no `choice` matches any choice. Clearing a choice (a multiple response toggle off, or the old pick a multiple choice replaces) fires nothing.
- **Question timing.** The answer rows are on screen while the base clock is inside `question.timing` (from `start_ms`, until `end_ms` when set). Outside it, every answer input (`select_choice`, `text_entered`, `sequence_moved`, `match_selected`, `word_bank_placed`, `hotspot_clicked`, `hotspot_marker_removed` and `drag_dropped`) emits `warning` ("not on screen") and changes nothing, and the renderer draws no rows. `question.entrance` plays over `question.frame` (the whole slide without one) from `start_ms`, all rows as one block, like a group's entrance; reduced motion applies as for objects.
- `text_entered {text}`: fill-in, numeric, short answer, and essay. Replaces `text_entry` and emits `text_entry_changed {text}`. The text is capped at 2000 characters, cut on a character boundary, and never panics on long or odd input. For a fill-in bound to a text entry (`input_object`), the text is also written to that object's variable (silently, with no `variable_changed` event), and typing in the object in turn replaces `text_entry`, so both directions grade the same text.
- `sequence_moved {choice, to}`: sequence only. Moves that choice id to index `to` (clamped into the list) and emits `sequence_changed {order}`.
- `match_selected {left, right}`: matching only. Sets or clears (`right` null) the match for a left pair id and emits `match_changed {left, right}`.
- `word_bank_placed {blank, word}`: word bank only. `blank` is a blank's index in the sentence and `word` is a bank index (an index into the correct words in blank order followed by the distractors), or null to clear the blank, returning its word to the bank. An out-of-range blank or bank index emits `warning` and changes nothing. Putting a word in a blank replaces what was there (the old word returns to the bank). When `word_bank_reuse` is false, putting a word that already sits in another blank moves it there (the other blank clears, and its clearing is emitted first); when true the same word may sit in several blanks. Emits `word_bank_changed {blank, word}`.
- `hotspot_clicked {x, y}`: hotspot only, and only while the question is unlocked. `x` and `y` are slide coordinates. Non-finite coordinates emit `warning` and change nothing. The point must fall inside the hotspot image's current frame (authored frame, plus its `object_offsets` translation, then scaled about the centre, inclusive bounds); otherwise `warning` and no change. If `sample_object` has no frame for that image, or the image is in the `hidden` state (including an editor-hidden start state), `warning` and no change. With `markers == 1` the marker list becomes that single point. With more, the point is appended until the list is full, then the oldest point is dropped. `markers` outside 1–10 emits `warning` and changes nothing. Emits `hotspot_marked {markers}`.
- `hotspot_marker_removed {index}`: hotspot only, and only while the question is unlocked. Removes `hotspot_markers[index]` when `index < hotspot_markers.len()` and emits `hotspot_marked {markers}`; otherwise emits `warning` and changes nothing.
- `drag_dropped {item, target?, x, y}`: drag-and-drop only, and only while the question is unlocked. The host reports where the learner released the item: `x`, `y` are the item frame's new top-left in slide coordinates, and `target` is the drop target under the item's centre (the renderer decides; the runtime re-checks). Unknown item, a question that is not drag-and-drop, or a locked question emits `warning` and changes nothing. Non-finite `x` or `y` emits `warning` and changes nothing. An item that is not live (hidden, on a hidden layer, outside its timing window or past an exit) emits `warning` ("not on screen") and changes nothing; an item in the `disabled` state ignores the drop silently, like a click. The renderer also skips such items in keyboard focus order. Finite coordinates are then clamped into the slide (`x` in `[0, slide width]`, `y` in `[0, slide height]`). A `target` that is not in `drop_targets` is treated as none. Dropped on none (outside every target): the item returns to its authored position (its offset is cleared) and its drop is removed. Dropped on a target: if `return_if_wrong` and that target is not this item's correct target, the item returns to its start immediately and the drop is not recorded (instant feedback; an occupant of that target stays). Otherwise, if `one_per_target` and another item is already on that target, that other item returns to its start. Then the drop is recorded. The item's offset is centred on the target object's authored frame when `snap_to_center` (target origin plus half the target size, minus half the item size, minus the item's authored origin), and otherwise `(x, y)` minus the item's authored frame origin. Emits `item_dropped {item, target?, offset}` for the moved item first, then one for each item sent back, in item-id order. Offset `(0, 0)` and `target` null means the item is back at its authored position. A recorded drop then queues the event `dropped_on {object: item, target}`, so `dropped_on` triggers fire for question items as they do for draggable objects.
- **Drop states.** A drag item that defines the state `drop_correct` or `drop_incorrect` takes it when it lands on a target: `drop_correct` on its own target, `drop_incorrect` on another (through the same path as `change_state`, so `state_changes` fires). With `drop_states_on_submit` the drop sets no state; each graded `submit_question` (correct or not) instead gives every item that sits on a target its state, after `question_answered` and before the feedback layer shows. An item sent home (dropped outside every target, returned because `return_if_wrong`, or bumped by `one_per_target`) goes back to `normal` if it is in one of those two states. Hiding the try-again layer, which sends every item home, also puts every object in either state back to `normal` (an effect per object, no `state_changes` event). An item that defines only one of the two states goes back to `normal` when a later drop would have needed the other one, so it never keeps a stale state.
- Each of those inputs emits `warning` and changes nothing when the slide has no question, the question is a different kind, an id does not exist, or the question is locked (the same lock rule as `select_choice`). Hostile values warn and never panic. While a drag-and-drop question is unlocked, a press on a drag item starts a drag and does not send `click` (the renderer owns that; the runtime still accepts a `click` if one is sent).
- **Choice shuffle.** A multiple choice, multiple response or true/false question with `shuffle: true` shows its choice rows (and orders their focus) in a shuffled order: the same Fisher–Yates over the choice ids, seeded with the FNV-1a hash below over the slide id followed by the session's `draw_seed` (instead of the attempt number). The order is fixed for the session, so it holds across attempts, re-entry and review; a resumed session keeps it when the course saves `draw_seed` (courses with banks) and gets a new one otherwise. Grading, answers and LMS reports use choice ids, so the order never changes a result. Likert and the other kinds ignore `shuffle`.
- **Shuffle.** Sequence (the initial order) and matching (the order of the right-hand options) are shuffled with a seeded PRNG, not `shuffle` on the question. The seed is FNV-1a 64 (offset basis `14695981039346656037`, prime `1099511628211`) over the UTF-8 bytes of the slide id followed by the attempt number as a little-endian `u32`. The attempt number is how many graded attempts are already recorded for that slide (`0` before the first submit). The PRNG is SplitMix64 (`state += 0x9E3779B97F4A7C15`, then the usual xorshift-multiply steps). Fisher–Yates walks from the last index down to `1`, swapping with `next_u64 % (i + 1)`. For a sequence, if that order equals the authored order and there are at least two items, the first item is moved to the end so the learner never starts already correct. A new attempt (an incorrect submit that is not yet locked) re-shuffles the sequence; matching options change with the attempt number because they are computed from the same seed. A word bank question's bank order is the same Fisher–Yates over the bank indices with the same seed (the attempt number logged for that slide), seeded on slide entry and re-shuffled on an incorrect submit that is not yet locked; the fills name bank indices, so re-shuffling never moves a placed word. Simulate and preview are deterministic for the same reason.
- `submit_question` grades the current kind, then records attempts, emits `question_answered {correct, points, attempts_left}`, and shows a feedback layer. A wrong answer while attempts remain shows `try_again_layer` when it is set, even with feedback by choice. Otherwise, multiple choice and true/false with exactly one selected choice whose `feedback_layer` is set show that layer (feedback by choice): for a correct answer, and for a wrong answer on the final attempt (or with no try again layer set). When no choice layer applies: `correct_layer` when correct; otherwise `incorrect_layer`. Re-entering a locked question slide shows it again (see Safe resume). A question is locked once it is answered correctly or its attempts run out (`attempts: 0` = unlimited). Hiding a question's `try_again_layer` (typically via a "Try Again" button wired to `hide_layer`) while the question is still unlocked clears the learner's in-progress choice (`selected`, `text_entry`, `matches`, `word_bank` fills, `hotspot_markers`, `drops` and their `object_offsets`; `sequence` keeps its re-shuffled order) so they can answer again. Grading also stores a copy of the submitted answer state (`selected`, `text_entry`, `sequence`, `matches`, `word_bank` fills and order, `hotspot_markers`, `drops`) in the runtime-only `PlayerState.review_answers` map (slide id → snapshot), before any sequence reshuffle; re-grading replaces it. `review_answers` is never written to suspend data.
  - **multiple choice, multiple response, true/false:** an empty selection emits `answer_required`. Otherwise correct means the selection equals the set of correct choices exactly.
  - **fill-in:** the entry is trimmed; an empty entry emits `answer_required`. Correct when the trimmed entry equals any trimmed accepted answer. Comparison is Unicode `to_lowercase` unless `case_sensitive`. `%var%` is not expanded when grading. With `input_object` set, the entry is the text currently held in that text entry object's variable at submit time (capped at 2000 characters), however it got there; the trimmed text is the reported response, a blank emits `answer_required`, and once the question is locked or under review the object takes no further typed text. The player draws no fill-in row for a bound question: the learner types in the object itself, and in answer review the object's draw item carries the mark (and a wrong answer's accepted text under it).
  - **numeric:** the entry is trimmed; an empty entry emits `answer_required`. The entry is parsed as a plain number: surrounding spaces, one leading `+` or `-`, digits with at most one decimal point (`.5` and `5.` count), and — only when the course language uses a decimal comma (`coursecraft_course::language_uses_decimal_comma`, for example `de-DE`) and no point is present — one decimal comma instead of the point. Anything else (letters, an exponent, a second separator, a lone sign or point, or a value too large to stay finite) is not a number and grades incorrect, with no crash. Correct when the parsed number satisfies any accepted answer in `numeric_answers` (`equal_to`, `between` with both ends inclusive, `greater_than`, `greater_than_or_equal`, `less_than`, `less_than_or_equal`, `not_equal_to`). Attempts, feedback layers, scoring and locking are exactly as for fill-in. `%var%` is not expanded when grading.
  - **word bank:** `answer_required` unless every blank holds a word. Correct when every blank holds its correct word (the word in braces in `word_bank_text`), exact and case as authored. Attempts, feedback layers (by question) and locking are exactly as for matching. After an incorrect submit that is not locked, the fills stay and the bank re-shuffles (see Shuffle above).
  - **sequence:** correct when `sequence` equals the choices' authored order. Never `answer_required` — the list always has an order. An incorrect submit that is not locked replaces `sequence` with a new shuffle (no extra effect; the renderer reads the order).
  - **matching:** `answer_required` unless every left has a match. Correct when every left maps to its own pair id.
  - **hotspot:** `answer_required` when there are no markers. With `require_all_regions` true (the default), correct when every marker lies inside at least one correct region **and** every correct region contains at least one marker, so a learner who finds only some of the correct regions is incorrect, also when `markers` is smaller than the number of correct regions. With `require_all_regions` false, correct when every marker lies inside at least one correct region. A rectangle contains a point when `x <= px <= x + w` and `y <= py <= y + h` (inclusive). An ellipse is centred at `(x + w / 2, y + h / 2)` with radii `w / 2` and `h / 2`, and contains a point when `((px - cx) / rx)² + ((py - cy) / ry)² <= 1`. A non-positive radius does not contain the point. A marker outside every region, or inside only incorrect regions, makes the answer incorrect. A marker that is inside a correct region and also an incorrect one still counts as correct. After an incorrect submit that is not locked, the markers stay so the learner can move them.
  - **drag-and-drop:** `answer_required` when no item has been dropped. Correct when every drag item is on its own authored target (a distractor then holds no item). After an incorrect submit that is not locked, items stay where they are.
  - **likert, short answer, essay:** an empty answer emits `answer_required`; otherwise the question is recorded as answered with `correct: true` and 0 points, shows `correct_layer`, and locks. They add nothing to `raw` or `max`. Short answers are capped at 250 characters and essays at 2000.
  - **freeform:** never emits `answer_required`. Correct when `correct_when` evaluates true against the current variables and object states, using the same condition rules and depth limit as a trigger condition. `all_or_nothing` awards `points` when correct and 0 otherwise. It records the attempt, locks by the normal rule, shows `correct_layer` or `incorrect_layer`, and snapshots the (empty) answer state for review exactly like the other kinds. `last_response` is the text `correct` or `incorrect`.
- **points:** `correct` is decided exactly as above. `Question.scoring` changes only the points awarded: `all_or_nothing` awards `points` when correct and 0 otherwise; `per_answer` (scoring by choice) sums the selected choices' points, negative ones included, and clamps to `0..=max_points()` (so a lone negative pick scores 0; `max_points()` is the sum of the positive choice points for multiple response and the highest choice's points for multiple choice and true/false, and the question's own `points` is not used); the results slide, `Course.ScorePoints`, the SCORM and xAPI scores and the interaction `weighting` all use that earned value and `max_points()`; `partial` awards `points` when correct, otherwise `floor(points * right / total)` with `right` floored at 0 and 0 when `total` is 0 (multiple response: selected correct choices minus selected wrong ones over the number of correct choices; sequence: positions matching the authored order over the number of choices; matching: pairs matched to their own id over the number of pairs; hotspot with `require_all_regions` true: correct regions that contain at least one marker, minus markers outside every correct region, over the number of correct regions; hotspot with `require_all_regions` false: markers inside a correct region over markers placed; drag-and-drop: items on their own target over the number of drag items; word bank: blanks holding their correct word over the number of blanks).
- `submit_results`: `percent = floor(raw * 100 / max)`. If the course has `quiz.passing_percent`, the status is `passed` or `failed`; otherwise it is `completed`. It emits `score` and `completion`, and adds 1 to `PlayerState.quiz_attempts` (read as `Quiz.Attempts`). It does not end the course: follow it with `exit_course` to emit `exit` and show the end card. **[verify rounding]**

## Retry and answer review

Actions `retry_quiz`, `review_quiz` and `exit_review` (no fields) are available on any trigger, typically from buttons on a results slide. They work in `coursecraft-logic` only; no UI for them exists yet beyond dispatching the actions.

- **Quiz questions.** Retry and review act on quiz questions: every question that is not `practice` (in a scene or a bank), or every question when all of them are practice. Practice questions are left alone.
- **`retry_quiz`.** Clears the `answers` and `review_answers` entries of quiz questions (answers to practice questions are kept), the current answer state (`selected`, `text_entry`, `sequence`, `matches`, `word_bank`, `word_bank_order`, `hotspot_markers`, `drops`) and `last_response`. The current slide's leave steps always run first (against the current play order) before clearing the saved slide state (`saved_slides`) for quiz question slides. If the course has banks, `draw_seed` is set to a new value derived from the old one with `seed_for(old_seed_string, quiz_attempts)` truncated to `u32`, and the play order `slides` is rebuilt from that seed, so a retry redraws new questions from the banks. This is repeatable: the same sequence of retries from the same starting state produces the same picks. Then it jumps to the first slide in play order that has a quiz question. With no question anywhere it warns and does nothing (nothing is cleared). Variables are not reset. It also puts every quiz drag item that is in `drop_correct` or `drop_incorrect` back to `normal` silently, because its drop is cleared.
- **`review_quiz`.** Only when at least one question has been answered (a graded `answers` entry on a slide in play order), otherwise it warns and does nothing; it also warns when already reviewing. It sets `PlayerState.reviewing_from` to the current slide id and jumps to the first answered quiz question in play order. It emits `Effect::ReviewChanged { reviewing: true }` on entering.
- **While reviewing** (`Quiz.Reviewing` is true):
  - Entering a slide restores its answer state from `review_answers` (the snapshot taken at grading, including where each dropped item rested, whether or not `snap_to_center` is set), and every question is locked: `select_choice` and the other question inputs warn and change nothing, exactly like an answered-and-locked question.
  - Player `Next` moves to the next slide in play order that has a quiz question with an answer; `Previous` likewise backward. Non-question slides and unanswered questions are skipped. After the last answered question, `Next` runs `ExitReview`. `Previous` before the first answered question does nothing.
  - Entering a slide runs none of its `timeline_starts` or other slide-entry triggers, no autoplay media starts, and no feedback layers are shown (saved visible layers are not restored). The clocks do not advance while reviewing, so `tick` is ignored, and so is `player_seek` (the seekbar reports as unavailable).
  - `review_answers` is runtime-only (`#[serde(skip)]`-style, empty for a fresh state) and is never written to suspend data. After a resume it is empty, so review slides show no restored answers (though the questions are still locked by their graded `answers`).
- **`exit_review`.** Clears the reviewing state, emits `Effect::ReviewChanged { reviewing: false }`, and returns to the slide in `reviewing_from` through the normal slide-entry steps (so its `timeline_starts` and autoplay run again). If not reviewing it warns. `retry_quiz` while reviewing also clears the reviewing state and emits `ReviewChanged { reviewing: false }` before jumping to the first question. The player's **Exit review** button sends `Input::ExitReview`, which runs exactly the same code as this action and warns when not reviewing.
- **Effect.** `Effect::ReviewChanged { reviewing: bool }` is emitted on entering review (`true`) and on leaving it (`false`, via `exit_review`, via `Next` after the last answered question, or via `retry_quiz`). It is not a durable change: the LMS bridge ignores it, and it is not stored in `PlayerState` beyond `reviewing_from`.

## Restart course

`restart_course` (no fields) starts the course again as a new launch would. It runs four steps, in this order:

1. **Lightbox and review.** An open lightbox closes (its media stops and `lightbox_closed` is emitted, as for a jump). While answer review is on, review ends: `reviewing_from` is cleared and `ReviewChanged { reviewing: false }` is emitted.
2. **Stops.** Every playing or paused media object and the course's background audio get `Media { Stop }`. Then `Effect::Restarted` is emitted.
3. **Fresh state.** The state becomes what a new launch with the same `draw_seed` would have: no visited slides, variables at their initial values, no answers, results, `quiz_attempts`, review snapshots, object states, saved slides, timers, offsets, visit history or slides-left-behind timeline completion. It keeps exactly the learner's playback speed (`speed_quarters`, `speed_carry`), `host`, `time_spent`, `slides_tracking_reported` and `draw_seed`, so a retry's redraw stays. The slide-visit epoch keeps counting, so nothing queued before the restart runs afterwards.
4. **Start slide.** The start slide is entered through the normal slide entry, as `Input::Start` does: `slide_entered`, its `timeline_starts` and 0 ms autoplay run, and background audio starts again with `Media { Play }`. In a partial preview the start slide is the subset's first slide, and the restart does not count as leaving the subset. Like `jump_to_slide` and `exit_course`, it ends the event: later triggers of the same event do not run.

After `exit_course` the action does nothing. Hosts:

- **LMS bridge (SCORM 1.2 and 2004).** `restarted` is a durable change: the fresh `suspend_data` is written at once (with the start slide's location) and committed. A status or score already reported stays; SCORM cannot take a completion back. The xAPI and cmi5 progress document is marked dirty the same way.
- **Media driver.** Stops every sound and video, as at `exit`.
- **Web player and editor preview.** Clear their own end-of-course flag; answer review lives in the player state, which the restart already cleared.
- **MP4 export and the autopilot.** Never choose the action (it would loop). A run that meets `restarted` stops there, as at `exit`.

## Printing

`print_slide` (no fields) is available on any trigger, typically on a Print button on a certificate slide. Running it emits `Effect::Print { slide, exclude }`, where `slide` is the current slide's id. `exclude` holds the object of the firing `click` event, so the Print button itself is never printed; for any other event it is empty. The action changes no player state.

Hosts render the current slide as it is now, without the excluded objects, and offer it for printing; the bare desktop player logs that printing works in the published course or the editor preview.

## Animations

Entrance and exit animations and motion paths describe object visual motion and visibility transitions:

- **Easing:** Easing curves transform normalized time `t` in `[0, 1]`:
  - `linear`: `t`
  - `ease_in`: `t³`
  - `ease_out`: `1 - (1 - t)³`
  - `ease_in_out`: cubic in/out (`4t³` for `t < 0.5`, `1 - 4(1 - t)³` for `t >= 0.5`)
- **Effects:** what an entrance or exit looks like comes from the effect registry (`coursecraft-course::EFFECTS`, sample functions in `coursecraft-logic::effects`). An exit plays its effect backwards (a `fly_in` exit leaves toward `from`). An effect id the build doesn't know plays as `fade`; an option the effect doesn't take, or a direction it doesn't allow, plays as the effect's default. A sample says how the object looks at that moment: offset, horizontal and vertical scale (in the object's own axes, about its centre), extra clockwise rotation about its centre, opacity, a rectangular clip, a colour tint (painted colours move toward the tint colour by `amount`, alpha kept, pictures multiplied) and a shaped mask (convex polygons in fractions of the object's frame; only their inside shows, an empty mask hides the object). The mask moves, scales and turns with the object but is never mirrored by a flip, and state extras share their object's mask. Scaled content is laid out at its resting size and then scaled, so text shrinks instead of rewrapping. Samples are sanitised before drawing: non-finite numbers become identity, opacity and tint amount are clamped to `[0, 1]`, scale to `[0, 100]`, rotation to ±3600°, mask points to `[-1, 2]`; mask polygons with fewer than 3 or more than 64 points, non-finite points or no area are dropped, and a mask of more than 64 polygons is dropped whole (the object shows unmasked).
 The effects, as entrances (exits play them backwards):
  - `appear`: shows at once. `fade`: opacity. `grow`: scales up from nothing. `zoom`: scales up and fades in. `fly_in`: comes from off the slide toward `from` (side or corner). `float`: drifts 40 px from `from` while fading in. `rise`: rises 80 px with a small overshoot while fading in.
  - `wipe`: a straight edge sweeps across from `from` (sides use a rectangular clip, corners a diagonal mask). `split`: opens from the centre line (`out`) or closes from both edges (`in`); `orientation` is the split line's. `shape`: a circle, box, diamond or plus opening from the centre (`out`) or closing from the edges (`in`). `wheel`: `spokes` wedges sweep clockwise from 12 o'clock. `random_bars`: 40 bars appear in a fixed shuffled order. `dissolve`: an 8×8 grid of cells in a fixed shuffled order. `blinds`: 6 slats open together. `checkerboard`: staggered 6×6 cells open across (horizontal) or down (vertical). `strips`: a stepped diagonal from the `from` corner. `peek`: slides in from `from` but shows only inside its resting frame. `float_peek`: travels `distance` px (default 100) from `from` over the whole animation, while a clip reveals it from its leading edge over the first half of the eased progress (the travel follows the easing; the clip is gone from half way).
  - `expand`: widens from 30 % while fading in. `spin`: turns `turn` degrees clockwise (default one turn) while fading in. `spin_grow`: turns `turn` degrees clockwise while growing and fading in. `grow_turn`: a quarter turn while growing and fading in. `flip`: turns face-on about the `orientation` axis. `swivel`: one and a quarter turns about the axis while fading in. `bounce`: drops from above the slide and bounces three times. `pop`: grows with an overshoot.
  - Shuffled orders are fixed (the same on every run and platform). Every effect is exactly at rest when it ends.
- **Entrance:** Runs over `[start_ms, start_ms + duration)`.
  - When the clock crosses `start_ms + duration`, event `animation_completes { object, path: None }` fires.
- **Exit:** Runs over `[end - duration, end)`, where `end` is `timing.end_ms` or the owning timeline's duration (`slide.duration_ms` / `layer.duration_ms`). An exit never starts before the object's own `start_ms`: when `duration` is longer than the object's window, the exit starts at `start_ms` and its progress runs over the shorter window.
  - If entrance and exit overlap, exit wins during the overlap.
- **Timeline end cuts animations short.** The clock clamps at the timeline's duration. When it reaches the duration, an entrance, exit, or emphasis still in progress stops at once: an entrance is fully shown (and fires `animation_completes` once, if it has started), an exit is finished (the object is hidden), and an emphasis reverts to rest. So an entrance that runs past the end of the slide never freezes part-way, an exit whose `end_ms` lies past the end hides the object at the end, and an emphasis still running at the end never freezes mid-effect. Exits and emphasis fire no completion event.
  - After exit completes (`t >= end`), the object is not drawn and not live (`object_is_live` is false, and clicks/hovers warn like any off-screen object).
- **Sequence** (`Animation.sequence`, M46 phase 7): `as_one` (default) animates the whole object. `by_paragraph` and `by_letter` animate the object's text in parts, inside the animation's own duration, so its timing, completion event and exit timing are unchanged. The renderer counts the parts: paragraphs are the `\n`-separated lines that hold any non-space character (blank lines join the paragraph before them); letters are the non-space characters, grouped into at most 200 parts. With `n` parts and linear progress `p` of the whole animation, part `k` plays over a window of width `w` starting at `k × (1 − w) / (n − 1)`: by paragraph `w = 1/n` (one after another), by letter `w = max(1/n, 0.25)` (overlapping). The easing applies inside each part's window. The shape's fill, outline, shadow and glow come with the first part; state extras move with the first part; motion paths, drags and emphasis move every part alike. Each part keeps the whole text's layout. A run's highlight and shadow (`TextRun.highlight`, `TextRun.shadow`) belong to its letters: a part draws them only behind its own letters, and they follow the part's opacity, scale, turn and clip like the glyphs. On an object without text, a sequence plays as one.
- **Easings** (`Easing`): `linear`, `ease_in`, `ease_out`, `ease_in_out` (cubic), and from M46 phase 7 `overshoot` (back-out: about 10 % past the end, then back), `bounce` (lands and bounces three times; never passes the end) and `elastic` (springs past the end and wobbles to rest). They apply to entrances, exits, emphasis and motion paths. Overshoot and elastic carry Fly, Float, Grow and Zoom past the resting place; reveal masks, fades and turns stop at the end.
- **Emphasis** (`object.emphasis[]`, registry `coursecraft-course::EMPHASIS`, sample functions in `coursecraft-logic::effects`): each one plays over `[start_ms, start_ms + duration_ms × repeat)` on the object's timeline (slide or layer), pass after pass, with its easing applied inside each pass. It only plays while the object is on screen (between its timing start and end). Its sample is layered over the entrance or exit at that moment: offsets add, scales and opacities multiply, rotations add, the emphasis tint wins, and the entrance's clip and mask stay. Every emphasis starts and ends at the resting look, so passes join and nothing persists after it. A pass is at rest only at its own start and end (raw, un-eased progress `0` and `1`); while it runs, an `overshoot` or `elastic` easing may take the eased progress outside `[0, 1]` and the effect follows it (a pulse dips below its rest size, a spin goes past a full turn) instead of snapping to rest.
  - `pulse` grows 8 % and back; `grow_shrink` 25 %; `teeter` rocks ±7°, settling; `spin` one clockwise turn; `shake` shakes sideways by 6 % of the width (4–24 px), settling; `heartbeat` two beats (14 % then 9 %); `jump` hops 30 % of the height (8–80 px) with a small squash on landing; `blink` goes to 10 % opacity three times; `transparency` fades to 45 % and back; `darken`, `lighten` and `color_pulse` wash with black (45 %), white (55 %) or gold `#F2B13A` (70 %) and back.
  - An unknown emphasis id plays as `pulse` (the validator warns). Emphasis fires no events.
- **Emphasize action** (`emphasize { object, emphasis }`): plays `emphasis` (effect, `duration_ms`, `easing`, `repeat`; its `start_ms` is ignored) on `object` from the moment the action runs. It is kept in runtime `PlayerState.running_emphasis` (never in `suspend_data`) and advances in `tick(dt)` by the distance of the object's own clock: it holds while that timeline is paused (`pause_timeline`, a layer holding the base, a hidden layer) and goes on when it resumes. It ends after `duration_ms × repeat` and fires no event.
  - It is sampled like a timeline emphasis (same registry, easing and reduced-motion rules: with reduced motion only `transparency`, `darken`, `lighten` and `color_pulse` play, one pass) and layered last, over the entrance or exit, motion path and drag. It only shows while the object is on screen; time still runs while the object is off screen.
  - Starting one on an object that already plays one replaces it, from rest. It does not stop or change the object's own `emphasis[]`, which layers with it.
  - Slide entry clears every running emphasize, and so does opening or closing a lightbox. An object not on the current slide warns and changes nothing.
  - A spotlight's holes follow their targets' samples (see Spotlight), so a hole grows and shrinks with a pulsing target. A spotlight itself takes no emphasis: validation rejects `emphasize` on one.
- **Motion paths:**
  - Started by action `move_on_path { object, path }`, or by the object's own clock (slide or layer) when the path has a `start_ms`. Starting a path on an object already moving replaces the running path, starting from the current interpolated offset and rotation.
  - **Timeline start.** A path with `start_ms` starts in the tick whose clock movement covers it (`before ≤ start_ms < after` on its object's clock: the base clock, or the layer's clock for a layer object), already `after − start_ms` along, after the paths already running have advanced; paths reached in the same tick start in `start_ms` order (on one object the later one replaces the earlier). A path that runs its course inside that tick completes in it. A clock that does not move (held, paused, hidden layer, player paused) starts nothing, and a `start_ms` at or past the timeline's duration is never reached. Seeks and a clock going back start nothing and undo nothing; when the clock crosses `start_ms` again (slide revisit or reset, a layer shown again), the path starts again from where the object is. It starts whether or not the object is on screen at that moment. The editor's timeline view (playhead scrubbed or playing) shows the same pose without running the player (`timeline_path_pose`): the paths with `start_ms ≤ playhead`, in start order, each from where the one before left the object.
  - Stored in runtime `PlayerState` (`running_paths`, `object_offsets` and `object_rotations`); runtime-only, never persisted in `suspend_data`.
  - Advanced during `tick(dt)` unless paused by timeline pause (`pause_timeline` or `pause_base_timeline`).
  - When a path completes (`elapsed_ms >= run_ms()`: `duration_ms`, or twice it with `auto_reverse`), resting offset is recorded, and event `animation_completes { object, path: Some(id) }` fires.
  - **Sampling.** The path is sampled on its flattened polyline (`MotionPath::flattened()`: the anchors, with each curved segment split into 24 straight steps). Position travels at constant speed along it by length, eased by the path's easing curve. `reverse` walks it from the last point to the first (distance `total − d`). `auto_reverse` runs `duration_ms` there, then `duration_ms` back, the easing applied to each leg (the way back walks `1 − ease(t − 1)` of the length, `t` in `[1, 2]`); `animation_completes` fires once, after the return, and the object rests where it started. With `overshoot` or `elastic` easing the eased distance may pass the ends: the point then continues along the direction of the first (before the start) or last (past the end) segment that has a length, by at most the path's own length. It is exactly at the end of its travel when the path completes (the last point; the first with `reverse`; the start of travel with `auto_reverse`).
  - **Orient.** With `orient` the object turns by the angle between the path's direction where it is now and the direction where its travel started (the direction of the flattened segment holding the distance, or the nearest one with a length), folded into ±180°; so it keeps its authored look at the start. Directions are taken along the direction of travel, so `reverse` changes which way it turns but not where it starts. On the way back of an auto-reverse the object keeps the forward direction: it backs up, it does not spin round. Without `orient` the path adds no rotation. The rotation adds to the object's own and its animations' rotation, and turns every part of a sequenced text alike.
  - **Resting rotation.** When a path completes, its rotation at the end of travel (`from_rotation` plus the turn there, folded into ±180°) stays with the object in `object_rotations` (an entry of 0 is removed) until another path starts on that object; the new path starts from it (`RunningPath.from_rotation`). It is saved with the base slide while a lightbox is open and put back when it closes.
  - On slide entry (`enter_slide`), running paths, offsets and rotations are reset. Layer hiding does not reset offsets. Drag-and-drop positions are the same `object_offsets` map, so they reset on slide entry too.
  - Motion paths and animated offsets do not move connectors at play time. A glued connector's routed points are fixed authoring data; the runtime draws them unchanged even when its target animates.

- **Reduced motion.** When the learner prefers reduced motion (the web player reads `prefers-reduced-motion: reduce` into `PlayerFrame.reduced_motion`; hosts call `Player::set_reduced_motion`; it is presentation only, never saved), sampling changes and nothing else does: start times, durations, completion events, triggers and liveness stay exactly as authored.
  - An entrance or exit whose effect is not `fade` or `appear` plays as a linear `fade` of the same duration, from the same start. `appear` shows at once and does not move, so it is kept.
  - Emphasis plays one pass only (the first `duration_ms`, never `repeat`), and only effects that change colour or opacity alone play: `transparency`, `darken`, `lighten`, `color_pulse`. Every other emphasis (`pulse`, `grow_shrink`, `teeter`, `spin`, `shake`, `heartbeat`, `jump`, `blink`, and an unknown id) leaves the object at rest.
  - Motion paths are unchanged: they carry meaning.
  - Slide transitions play as a `fade` of the same duration (see Transitions).

- **Group animations** (`Group.entrance`, `Group.exit`, `Group.emphasis`):
  - A `Group` record in `slide.groups` or `layer.groups` can carry its own entrance, exit, and emphasis animations. They sample on the group's union timing window (`Slide::group_timing`) and union bounding box (`Slide::group_frame`), using the same effect and reduced-motion rules as objects.
  - The group's motion, scale, rotation, rectangular clip, shaped mask, and tint apply to the whole group as one unit about the group's shared centre. When a group fades (`opacity < 1.0`) with two or more visible items, the renderer composites the group into a single offscreen layer at full opacity and fades that layer, so overlapping children do not show through each other.
  - Member objects keep their own animations, which play inside the group's animation (the group's transform and opacity apply on top).
  - When a group's exit animation completes (`t >= end_ms` or `t >= duration_ms`), its members are hidden and neither the members nor an interactive group are live (`object_is_live` is false).

## Spotlight

A spotlight object (`ObjectKind::Spotlight`) dims the whole slide with a veil and leaves holes over its targets. `Player::sample_spotlight(id)` gives its look at the current clock (`SpotlightSample`: veil colour, veil alpha, holes); the logic is in `coursecraft-logic::spotlight`.

- **Visibility.** The spotlight follows the rules of any object (`sample_object`): it is on screen inside its `Timing` on its own timeline (slide or layer), while its layer is shown and not hidden by a layer's `hide_base_objects`, and not in the `hidden` state (`initial_state`, the timeline eye, and the show/hide state actions work as for other objects). Outside that the sample is `None` and nothing is drawn. When the spotlight is itself a member of a group, that group's entrance, exit, emphasis, opacity and transform are **not** applied to the veil or its holes: only the spotlight's own effects and opacity drive it (a known limit).
- **Effects.** `Object.entrance` and `Object.exit` take ids from `SPOTLIGHT_EFFECTS`, not `EFFECTS`. They run over the same windows as an object's entrance and exit (entrance from `start_ms`; exit ending at `end_ms` or the timeline end, never starting before `start_ms`; the exit wins an overlap; the timeline end cuts both short), with the animation's easing applied to `t`. The effects animate the veil and **the hole**, never the veil's extent (it always covers the whole slide):
  - `appear`: veil on (entrance) or off (exit) at once. `fade`: veil alpha `0 → 1` (entrance) or `1 → 0` (exit).
  - `grow`: entrance, the hole opens from its centre (hole scale `0 → 1`) under a full veil; exit, the hole widens until it uncovers the whole slide.
  - `shrink`: entrance, the hole starts large enough to uncover the slide and closes onto its targets; exit, the hole closes to nothing over the first 80 %, then the veil fades out over the last 20 %.
  - An unknown id plays as `fade`. Every entrance ends exactly at rest and every exit starts at rest.
  - "Large enough to uncover the slide" is `hole_scale_to_cover`: the scale at which the hole, about its own sampled centre, contains every slide corner (for a turned hole, its inscribed circle must). A hole's final scale is `target scale × lerp(hole_scale, cover, toward_cover)`.
- **Reduced motion.** `grow` and `shrink` play as `fade` of the same duration and timing; `appear` and `fade` are unchanged. Targets follow their own reduced-motion samples.
- **Veil alpha** = the spotlight's `opacity` × `Object.opacity` × the effect's veil alpha, each clamped to `[0, 1]`.
- **Linked holes follow their targets** every frame. For an object target: the hole's frame is the target's resting `frame` grown by `padding` (clamped to `0..=200`) on each side; its offset, scale and rotation are the target's `sample_object` sample (entrance, exit, emphasis, motion path and drag offset), plus the target's resting `rotation`, about the frame centre. When the target is a member of a group that has its own entrance, exit or emphasis, that group's `sample_group` sample is composed on top, approximating how the renderer draws the group: the hole's centre is scaled, then turned clockwise, about the group's resting centre (`Slide::group_frame`), then moved by the group's offset, exactly as the renderer moves the member; the group's scale multiplies the hole's scale, its rotation is added to the hole's, and its opacity multiplies the hole's weight. Two known limits: with a non-uniform group scale and a rotation (the group's or the hole's), the hole's shape is approximated (an axis-aligned scale, then the summed rotation) while its centre stays exact; and a `match` Shape hole of a target with exactly one flip, inside a group that turns, turns the wrong way (the group's rotation is added after the hole's mirroring instead of before). A member of a group that is off screen or fully transparent gives no hole. The outline is the target's shape geometry when `hole` is `match` and the target is a shape (with its `adjust`, mirrored by the target's `flip_h` and `flip_v`), a rectangle for `match` on any other object, otherwise `rectangle`, `rounded` (corner radius 15 % of the shorter side) or `ellipse`. The renderer turns an object and then mirrors it, so a target with exactly one flip shows turned by −`rotation`: a shape outline is turned and then mirrored the same way, and a `rectangle`, `rounded` or `ellipse` outline (or a `match` rectangle) of such a target takes the opposite of the target's own rotation (a group's rotation still adds after it).
- **Opacity weights the hole.** A hole's weight is the target's `Object.opacity` × its sampled opacity; inside the hole the veil is drawn at `veil_alpha × (1 − weight)`, so a fading target opens or closes its hole smoothly. Clip and mask reveals (`wipe`, `shape`, …) are not followed; only opacity and transform are.
- **Groups.** A target that names a group (`slide.groups` or `layer.groups`) gives **one** hole: the union of its shown members' sampled bounds (each member's frame scaled, turned and moved by its `sample_object` sample; hidden, off-screen, fully transparent and unusable members left out), grown by `padding`, then moved by the group's own `sample_group` sample with the same composition as a group member above (about the group's resting centre `Slide::group_frame`, not the union's). The outline is the union rectangle for `match` and `rectangle`, else `rounded` or `ellipse`. Its weight is the group's sampled opacity × the largest member weight.
- **Skipped targets give no hole** (the spotlight still draws its veil, never a crash): an id that names no object or group on the slide, a spotlight, an object or group on another layer than the spotlight, an object in a scrolling panel, a target in the `hidden` state or whose sample is `None` (outside its timing, after its exit, hidden layer), a target of weight 0, a frame with `w` or `h` ≤ 0 or a non-finite number, and a hole whose numbers come out non-finite. A group with no usable member gives no hole.
- **Standalone** (no targets): one hole with the spotlight's own `shape` and `adjust` laid out in its own `frame` (no padding), mirrored by its own `flip_h` and `flip_v`, turned by its own `rotation`, weight 1. Without a `shape` it is a rectangle.
- **Overlaps.** Overlapping holes merge (their union is uncovered); they never cancel each other out. Where holes of different weight overlap, the largest weight wins: the veil there is `veil_alpha × (1 − largest weight)`. The renderer draws the veil at the spotlight's place in the object order: objects above it are not dimmed.
- **Cover.** A hole at or past its cover scale (its scaled frame measured as for `hole_scale_to_cover`, a frame under 2 px counting as 1 px from its centre) clears the whole slide, whatever its outline, so a star or arrow hole leaves no veil in the slide corners at the start of `shrink` or the end of `grow`. With a weight below 1 the whole slide gets `veil_alpha × (1 − weight)`.
- **Limits.** Only the first 64 holes with a weight above 0 are drawn. Past the renderer's budgets (4096 hole edges, 4096 slabs, a cap on edge-crossing tests, 8192 units of slab work and 65 536 mesh vertices) each hole is cut as its bounding box instead of its outline, and if even that failed the whole slide is veiled: a hostile file can get larger holes or too much veil, never a cleared slide.
- **Clicks pass through** the veil, inside and outside the holes, to whatever is below. Spotlights are `decorative`, so they are never in focus order.

## Transitions

Slide transitions are render-only visual effects occurring when a slide with `transition` is entered:
- Each transition gives both slides a look at progress `p` (linear in real time): an offset, an opacity, a uniform scale about the slide centre, and a rectangular or shaped reveal in fractions of the slide (`coursecraft_logic::sample_transition`, M46 phase 8). The new slide is drawn above the old one, except for `uncover` and `reveal`. The registry is `coursecraft-course::TRANSITIONS`.
- **Reduced motion:** every transition plays as `fade` with the authored `duration_ms` (`coursecraft_logic::animation::reduced_motion_transition`).
- `fade`: the old slide stays fully opaque and the new one fades in over it (alpha `p`), so no backdrop shows through at any point (a light slide never dips toward grey). `fade_black`: both over black; the old slide fades out over the first half, the new one in over the second.
- `push { from }`: both slides translate together; the new one enters from `from`, the old one leaves the other way. `cover { from }`: the new slide slides in from `from` over the still old one. `uncover { from }`: the old slide slides away (as for push), uncovering the still new one. `reveal { from }`: the old slide drifts 30 % of the way and fades out over the new one fading in.
- `zoom`: the new slide grows from 30 % while fading in.
- `wipe { from }`, `split { orientation, inout }`, `shape { shape, inout }`, `clock { spokes }`, `dissolve`, `random_bars { orientation }`, `blinds { orientation }` and `checker { orientation }` reveal the new slide through the same mask as the entrance effects `wipe`, `split`, `shape`, `wheel`, `dissolve`, `random_bars`, `blinds` and `checkerboard` (see Animations), applied to the whole slide.
- Every transition ends with the new slide at rest. Background, items, text and media of each slide are moved, faded, scaled and masked together (one mesh pass per slide).
- Transitions run for `duration_ms` of real time. Inputs and logic begin running on the new slide immediately.

## Question banks and the random draw

A course may carry named question banks (`Course.banks`), kept outside play
order like masters. Every bank slide carries a question. A scene slide may
carry `draw: { bank, count }` and has no question of its own.

At play time the player expands the scene order into a play order: a slide
without `draw` is kept; a slide with `draw` is replaced by `count` slides
picked at random from its bank. The picks come from a shuffled list per bank
(one list per bank, seeded from the draw seed and the bank id with the same
FNV-1a / SplitMix64 / Fisher–Yates machinery used for sequence shuffles, via
`shuffled_ids`). Draws take from the front of that list in course order, so two
draws from one bank never pick the same question. A missing or short bank
draws what exists and never panics, and the runtime never crashes on it.

- **Seed.** The draw seed is chosen when the learner starts (`Player::new`
  uses 0; `Player::with_draw_seed` takes an explicit seed) and is stored in
  `PlayerState.draw_seed`. `Player::resume` rebuilds the play order from the
  state's seed before checking the saved slide index. `simulate` uses seed 0.
- **Start slide.** The start index is computed from the expanded order, not
  from the scene order. When `start_slide` names a draw slide, the learner
  starts on its first drawn question. The same resolution applies when a
  scene's start slide names a draw slide (see [Start slides](#start-slides)).
- **Jumps and lightboxes.** A jump, the slide menu and `CourseCraft.jump` to a
  draw slide land on its first drawn question; the same resolution applies to
  lightboxes opening on a draw slide. A jump to a bank slide that was not drawn
  warns as a missing slide does, and changes nothing.
  In a partial preview (a slide subset) a draw slide resolves to the first slide it
  drew that is also in the subset, and the position is the index in the subset. When
  none of its drawn slides is in the subset, the jump, scene jump or lightbox sets the
  preview boundary signal and does not move.
- **Score.** Only drawn questions count: `Course.TotalSlides` counts expanded
  slides and the score `max` (and `ScorePercent`) sums only the questions in
  the expanded play order. Undrawn bank slides and the draw slide itself are
  never scored.
- **Suspend data.** `cc2:` always writes `draw_seed` and `quiz_attempts` (see Suspend and resume); every slide index is an expanded play-order
  index, and each drawn slide is keyed by its own uid, so a drawn question keeps its answer when the course is updated. In legacy `cc1:` data `draw_seed` is present only when `course.banks` is not empty and `quiz_attempts` only when the course has banks or `quiz`. A seed larger
  than `u32::MAX` is an error on decode, not a panic.

## Suspend and resume

The runtime encodes durable learner progress into compact suspend data and restores it across sessions.

- **Durable subset:** current slide index, visited slides, object states differing from initial states, variables, answers, and `quiz_attempts` when the course has `quiz` set or has banks (one varint directly after the draw-seed position; a course with neither encodes byte-for-byte as before).
- **Not stored:** timeline clocks, visible layers, saved slide/layer clocks, selection, fill-in text, sequence order, matches, hotspot markers, drag drops, object offsets, `review_answers` snapshots, the reviewing slide, media playback, timer countdowns, the player-paused flag, open lightboxes, the enlarged picture, the modal video window, epoch, started and exited flags. Resuming re-enters the saved slide, resetting these. Because `review_answers` is empty after a resume, review slides show no restored answers.
- **Indices:** ids are replaced by course-relative indices (play-order slide index, model-order object index, state index in builtins then object states). `cc2:` also writes, so the data can be checked against the course it is read with: the build id, a 16-bit key of each play-order slide's uid, a 16-bit key of each saved slide's object layout (object ids and custom state names, interactive groups and their states), a 32-bit key of each saved variable's name, and a 16-bit key of each answered question's grading (kind, scoring, points, attempts, choice ids and which are correct, and the like; not its wording or layout).
- **Format:** `encode_suspend` writes `cc2:` followed by unpadded base64url of a binary payload with LEB128 varints. `decode_suspend` also reads the legacy `cc1:` format, which has no build id or keys and is read by position as before. See `crates/logic/src/suspend.rs` and `crates/logic/src/suspend/v2.rs` for the exact byte layouts.
- **Build id.** The player sets `Course.build_id` when it loads a package, from a hash of the exact `course.json` text, unless the file pins one. Republishing an unchanged course keeps the build id; any change to the course makes a new one.
- **Slide uid.** Each slide's identity is `Slide.uid`, or, when the slide has none stored, a uid derived from the course id and slide id. The editor gives a new, duplicated, pasted or imported scene or bank slide a fresh uid, so a deleted slide's id reused by a new slide is a different slide. Storyline imports derive the uid from the slide's Storyline GUID, so a re-imported course keeps them.
- **Resuming on the same build:** the saved keys must all match the course. Anything that does not is corrupt data: decode fails, and the LMS layer starts fresh with a warning.
- **Resuming on another build** (the course was updated and republished, and the LMS kept the learner's old `suspend_data`): the progress is imported instead of read by position, and never breaks the new build.
  1. Saved slides are paired with the current play order by uid key, in order (equal keys pair front to back). A saved slide that is gone is dropped with its visited flag, object states and answer.
  2. The current slide is the saved one; if it is gone, the nearest earlier saved slide that remains; else the first slide.
  3. Object states are kept on a slide only when its layout key is unchanged; otherwise that slide starts from its initial states.
  4. Variables are matched by name and type; a variable that is gone or changed type keeps its default.
  5. An answer is kept only when its question's grading key is unchanged, so a reworded question keeps its answer and a regraded one can be answered again. A drawn question that the new build no longer draws loses its answer.
  6. Slides new in this build are unvisited. `draw_seed` and `quiz_attempts` are kept.
  The LMS layer logs one warning saying what was kept and dropped. Without a build id on either side (preview, tests) decoding is always the import above.
- **Resume rule:** the LMS layer restores state via `Player::resume(course, decoded)` (which restores `entered` from `state.started` so leaving a resumed slide runs its leave steps) and sends `start`. The runtime enters the saved slide through the normal slide-entry steps, preserving restored object states, variables, visited slides and answers.
- **Resume whenever suspend data decodes**, whatever `cmi.core.entry` says. A finished learner (`exit` was empty) lands on the last slide again rather than starting a new attempt, so a passed status is never overwritten by a fresh, failed attempt. LMSs that clear suspend data for a new attempt get a fresh start naturally.
- **Web (no LMS):** Courses published for the web (`standard: "web"`) save the same `suspend_data` string to browser `localStorage` under a key derived from `course.id` after each slide change, when the page becomes hidden (`visibilitychange`), and on `pagehide`. On launch, if saved data exists and decodes, the player resumes from it; otherwise it starts fresh. Storage errors (private browsing, quota exceeded) are ignored. The player menu offers a **Start over** control that clears the saved data and restarts the course from the beginning. LMS launches (SCORM, xAPI, cmi5, LTI) never read or write this storage.
- **Safe resume on answered questions:** re-entering a question slide that is already answered and locked (after a suspend/resume, or by navigating back to it) shows its outcome layer again (the picked choice's `feedback_layer` when the `review_answers` snapshot still holds it, which a suspend/resume does not keep; else `correct_layer` if the saved answer was correct, `incorrect_layer` otherwise; else, for a question that only has per-choice feedback layers, the `feedback_layer` of the first choice whose `correct` matches the saved answer, so a reload never leaves an answered question without its Continue button) when that layer is not already visible, so its Continue button is always available. The same rule runs when the slide opens in a lightbox (`lightbox_slide`). This does not run while reviewing answers (`reviewing_from` is set), and does not run for an unlocked question that still has attempts remaining. Showing the layer this way is an ordinary layer show, so the layer's own triggers (for example `timeline_starts` on that layer) run again; put scoring on the question, not on its feedback layer.

## Player navigation modes

Two course-level settings in `player` and one per-slide override restrict how a learner moves. They gate only the learner's own controls (`next` and `go_to` inputs); author navigation (`jump_to_slide` actions, review flow, results slide buttons, `Input::Jump`) is never blocked. Lightbox and review rules are checked first and stay as described elsewhere. Touch swipes (`swipe_next` and `swipe_previous` inputs) are the learner's own controls too: a swipe acts exactly like pressing the Next or Previous button it stands in for — same gates, same jump, same slide-entry triggers — plus its own on/off switches below.

- **`player.navigation`** is `free` (default), `restricted` or `locked`. `free`: any slide opens from the menu. `restricted`: `go_to` works only for a slide already in `visited`, or for the current slide. `locked`: `go_to` is refused for every slide. `next` and `previous` are not affected by this setting.
- **`player.next_requires`** is `{"kind":"nothing"}` (default), `{"kind":"timeline_ends"}` or `{"kind":"variable","name":…}` (a true/false variable). It is the course default for when Next works. `slide.player.next_requires`, when set, replaces it on that slide.
- **Met when.** `nothing` is always met. `timeline_ends` is met once the slide's base timeline has reached `duration_ms` on this visit or any earlier one. `variable` is met while the variable is true.
- **Completed slides.** The runtime keeps a set `timeline_completed` (runtime-only, never in `suspend_data`). A slide joins it when its base clock reaches the end, noted on each tick, on a forward seek reaching `duration_ms`, and when the learner leaves. A slide in the set keeps Next unlocked on a return visit. `Player::resume` treats every visited slide other than the current one as completed when the set is empty; with a lightbox open, the slide under the box counts as current too.
- **Queries.** `Player::can_next()` is false while the current slide's requirement is unmet (always true before start and while reviewing). `Player::can_go_to(slide)` applies the navigation mode (always true while reviewing). Every host uses these. `Player::can_swipe_next()` and `can_swipe_previous()` are false before the course starts, after it exits and while a lightbox is open (where `handle` refuses the input outright), and otherwise add the direction's swipe switch: outside review they are the switch, `nav_available()` and (for Next) `can_next()` together; while reviewing only the switch gates, as with the button.
- **Blocked input.** A blocked `next` or `go_to` changes nothing and returns one `warning` effect ("Next is locked until this slide is complete", "that slide is locked in the slide menu"). `previous` is never blocked by these rules. A blocked swipe changes nothing either: "swipe navigation is turned off on this slide" while its switch is off, and the button's own warning when the bar/nav availability or the Next rule refuses it. The traced `BlockReason::SwipeDisabled` records the switch case.
- **Chrome.** The Next button is drawn disabled with the tooltip "Complete this slide to continue" while `can_next()` is false. Drawer rows the learner cannot reach are dimmed with a lock glyph and send nothing. Both stay in the focus order but do nothing, and the screen reader reads their value as "locked". The `→` key sends nothing while Next is locked.
- **Validation.** A `variable` rule must name an existing true/false variable (user or built-in).
- **Resolving settings.** `PlayerSettings::for_slide` (in `coursecraft-course`, also `Course::player_for`) is the only place a slide's `Slide.player` overrides are applied: `show_bar`, `show_nav`, `show_seekbar`, `show_menu`, `next_requires`, `swipe_prev` and `swipe_next`. `Player::effective_player()` returns it for the current slide (for a question drawn from a bank, the draw slide's overrides are applied first and the question's own on top, so a setting made on the draw slide reaches every question it draws unless the question sets its own), and the runtime, the player frame, focus order, the course map and validation all read it; nothing reads `Slide.player` field by field. `nav_available()` is `show_bar && show_nav`, `menu_available()` is `show_bar && show_menu` and `seekbar_available()` is `show_bar && show_seekbar`, because those controls live on the bar.
- **Bar and flag gates in the runtime.** `next` and `previous` are refused with a warning ("player navigation is turned off on this slide") while `nav_available()` is false, and `go_to` ("the slide menu is turned off on this slide") while `menu_available()` is false. So a slide with the bar off refuses the learner's navigation in every host, not only in the drawn player. Author navigation is unaffected.
- **Authoring.** Because a slide override silently beats the course value, the Course settings dialog names the slides that set their own value under each of these settings and offers "Use on all slides", which runs `course.clear_slide_player_overrides {field}` (one undo step).
- **Swipe switches.** `player.swipe_prev` and `player.swipe_next` (both default true, omitted from JSON when true) are the course-wide "Swipe to navigate" switch split by direction; `course.set_player {swipe_to_navigate}` sets both and `{swipe_prev}` / `{swipe_next}` set one. `slide.player.swipe_prev` / `swipe_next` (true, false or unset) replace the course direction on that slide, so by default a swipe follows the slide's Prev/Next availability: it still needs `nav_available()` and, for Next, the `next_requires` rule, exactly like the buttons, and the navigation mode never gates it, exactly like `next`/`previous`. Turning a direction off on a slide (or the course) refuses only that swipe; the button keeps working. A slide override of `true` turns a direction back on when the course turned swipe navigation off. While a lightbox is open a swipe is refused like the buttons; while reviewing it moves through the reviewed slides like the buttons, switch permitting. There is no swipe-specific trigger event: the swipe takes the button's code path, so it fires the same slide-entry (and any future player-button) triggers the button fires.
- **Swipe detection (player app).** Hosts only report gestures; this section's gates are the runtime's. In the published/native player (`apps/coursecraft-player`, web and native) a swipe is a *touch* gesture (egui touch events only: mouse and trackpad drags never count) that starts on the slide itself and travels at least 50 px horizontally in at most 0.5 s, with vertical travel at most half the horizontal (`|dy| <= 0.5 * |dx|`; the thresholds are named constants in `src/swipe.rs`). Left is Next, right is Previous. A gesture starting on an interactive object never becomes a swipe: a question control (choice, sequence move, hotspot image, drag item, word bank chip or blank, fill-in/matching chrome), a text link, a draggable object, an input widget (slider, dial, text entry, checkbox, radio group, fill-in), a web object, or anything inside a scrolling panel. Gestures starting outside the slide, while the start gate, end card or slide drawer is up, or under a lightbox, enlarged picture or video window are likewise ignored, as is a gesture whose finger is still down when the slide changes or a modal overlay opens (the tracked touch is forgotten). A classified swipe supersedes the same touch release: a wide clickable object a swipe starts and ends inside receives no click (or marker toggle) from that release. The player then sends `swipe_next` / `swipe_previous` and the runtime above decides.

## Playback speed

The learner can run the course faster or slower. This is a player-chrome feature with one runtime rule: time.

- **Rates.** `Player::set_speed(rate)` (or `Input::SetSpeed { rate }`) accepts 0.5, 0.75, 1, 1.25, 1.5 and 2. Any other finite value snaps to the nearest one; NaN and infinity become 1. `Player::speed()` returns the rate in effect.
- **Time.** `tick(ms)` advances every clock (base and layer timelines, timers, Lottie clocks, cue progress, motion paths) by `ms × speed`. The runtime counts quarter milliseconds exactly and carries the remainder between ticks, so 1000 ticks of 1 ms at 1.5× advance exactly 1500 ms. Timers run at speed too; there is no quiz time limit.
- **Scope.** Speed is runtime-only: it is never in `suspend_data` and it stays across slide changes. With `player.show_speed` false it is ignored and always 1.
- **Media.** `MediaBackend::set_rate` and `supports_rate` (default: do nothing, `false`) change the rate of audio and video. `MediaDriver` applies the player's rate whenever it changes and to newly started media. **The speed control is hidden whenever the active backend's `supports_rate()` is false**, so the slide clock never runs at 1.5× while narration plays at 1×. Hosts that offer speed: the web player (HTML media `playbackRate`, which keeps pitch). The native desktop backend and the editor preview do not, so they show no speed control.
- **Chrome.** A speed button after the captions button shows the rate (for example "1×") and opens a list of the six rates; picking one sends `set_speed`. With keyboard focus, Enter cycles to the next rate. It is announced as "Playback speed, 1.5 times". `player.show_speed` and the host flag `PlayerFrame::can_speed` must both be true.
- **Full screen.** A toggle at the right end of the strip (`player.show_fullscreen` and the host flag `PlayerFrame::can_fullscreen`). The render crate calls no platform API: it reports `FrameOutput::fullscreen_toggle` and the host acts. The native player sends `ViewportCommand::Fullscreen`; the web player uses the browser Fullscreen API on the document element and shows the button only when `document.fullscreenEnabled` is true (false inside an LMS iframe without `allowfullscreen`). A refused request is logged, never a crash. The editor preview offers it too (as well as F11, Ctrl+Cmd+F, and its title-bar button): on desktop it fills the preview and sends `ViewportCommand::Fullscreen`, restoring the previous window state on exit or close; in the web editor it fills the editor viewport. `Esc` leaves full screen (platform default). The button is announced as "Full screen", pressed or not.

## Renderer

The renderer draws what the runtime says and reports what the learner does. It never decides play-time behaviour.

- **It sends; the runtime decides.** A press and release on the same item sends `click` for an object or `select_choice` for a question choice. Clickability (layer visibility, timing window, `hidden`/`disabled`, `prevent_base_clicks`, `hide_base_objects`) is the runtime's call, so the renderer never filters clicks and never changes states.
- **One hit path.** Draw order is base objects, then the question prompt and choices, then visible layers in authored order (back to front, `slide.layers` order, whatever order they were shown in). Base objects (playing master objects included) and the question are left out entirely while a visible layer has `hide_base_objects`; static master objects still draw. The topmost item under the pointer wins. Releasing on a different item, or off the slide, sends nothing. Pointer events over other UI drawn above the slide (menus, popups) don't reach it.
- **Image crops.** An image with no `crop` is drawn aspect-fit and centred in its frame, exactly as before crops existed, so a frame whose proportions differ from the picture's letterboxes it. With a `crop`, the kept window of the source texture fills the object's frame. A full-source crop draws exactly like no crop. Crop is presentational: the image still hit-tests by its frame, and hotspot regions stay in slide coordinates, so cropping a hotspot image never moves a region.
- **Shapes hit-test by their frame.** Every shape kind draws its own contours, which may be concave or have holes, but pointer hits and keyboard focus use the object's authored frame. A click in a cut-out hole, or beside a concave edge inside the frame, still reaches the shape. A `path` is the exception: it hits within `max(6 px, stroke width / 2 + 2 px)` of its drawn line, or anywhere inside a closed path that has a fill (a colour, or a gradient or picture fill style; a fully transparent colour still counts). Subpaths count: each one is hit near its line, and closed contours fill together with the even-odd rule, so a hole is not a hit. A diagonal line therefore does not steal a click across its bounding box. The editor's object picking uses the same rule.
- **Hover.** When the topmost object under the pointer changes, the renderer sends `hover_end` for the old one, then `hover_start` for the new one. Choices don't hover. If the slide changes under a hovered object, the hover is dropped without `hover_end`.
- **Pointer cursor.** When the topmost hit under the pointer is actionable, the renderer sets a hand cursor (`PointingHand`): an object with any `click` trigger (on the base slide, a visible layer, or its master), a button, a marker, an enabled input, a hotspot image, a choice or sequence-move control, a text hyperlink, or a player control. A zoomable picture shows `ZoomIn`. Draggable items and draggable objects show `Grab` on hover and `Grabbing` while dragged. Disabled or hidden objects, objects whose only triggers are hover triggers, and the dimmed base slide behind an open lightbox keep the default arrow cursor.
- **Slide cursor.** A slide may set its own cursor (`cursor`, see [course-model.md](course-model.md#mouse-cursor)); resolution is the pure function `coursecraft_render::resolve_cursor(slide_cursor, clickable)` in the renderer, so the native player, the editor Preview and the published web player agree:
  - No slide cursor: unchanged — the hover behaviour above (`ResolvedCursor::HoverDefault`).
  - A built-in `none` hides the pointer over the whole slide, even over a clickable object.
  - Over a clickable object (the same actionable hits as above, drag items and zoomable pictures included) any other slide cursor gives way to the hand, so learners still see what is clickable.
  - Elsewhere the slide cursor shows: the built-in kind (arrow, hand, crosshair, text, help, wait or not-allowed), or a custom picture drawn at the pointer at most 64×64 with its hotspot clamped inside the picture and the OS cursor hidden (the normal arrow shows until the picture loads). The picture's natural pixels map 1:1 to points at any display density (only its rasterisation follows the DPI, so an SVG stays sharp), and a hidden cursor stays hidden over text fields too, whose I-beam does not override it. While an object is being dragged the cursor stays `Grabbing`, as before, whatever the slide sets.
  - The published web player passes the same resolution to the canvas CSS `cursor` — a picture becomes `url("media/…") x y, default` (hotspot, with the arrow as the built-in fallback). Because eframe rewrites the canvas inline `cursor` after every frame with a priority-less `setProperty` (which would replace an inline `!important` value too), the slide cursor rides on the `--cc-cursor` custom property under the stylesheet rule `#coursecraft_canvas[data-cc-cursor] { cursor: var(--cc-cursor) !important; }`, gated by the `data-cc-cursor` attribute; the player injects that rule itself when a published shell predates it. With no slide cursor the attribute and property are removed and egui's handling above runs. The editor canvas never shows the slide cursor (it keeps the authoring cursor); only Preview does.
- **Question layout.** A question may carry a `frame` (see `course-model.md` › Questions); a frame with a non-finite value or a size that is not positive is ignored (`coursecraft_course::usable_frame`), and the renderer, focus rings and accessibility tree then lay the question out as if it had none. `Player::sample_question` (the question's entrance sample) does not apply that check: it takes a stored `frame` as it is. Without a usable frame the renderer uses fixed slide-coordinate rects: prompt at (80, 60, w − 160, 80). Rows start at y = 160, x = 80, width min(900, w − 160). The default row is 56 tall with a 16 gap. If that would pass the bottom margin (24 px above the slide bottom), the row shrinks down to 28 tall with a 4 gap; anything still past the slide is clipped. Multiple choice, multiple response, and true/false are choice rows in model order (true/false is a radio). Fill-in is one text row. Sequence rows follow the current shuffled order and carry up/down buttons. Matching is one row per pair in model order; the dropdown lists the shuffled right-hand texts.
- **Answer pictures.** A choice's `picture` is drawn inside its answer row (the row's rect from `question_layout`, so a placed `frame` moves it with the row): beside the text, a square at the right end of the row (its side the row height less 4 px each way, at most 40% of the row's width) with the answer text wrapping before it; for a picture-only answer (empty text), a square right after the radio or check mark. It scales to fit its square keeping its proportions and is the same picture drawing as an image object (a missing or failed file shows the alt text in a placeholder). A row too small to hold it (under 8 px) draws without it. The picture is not a separate hit, focus stop or node: a click on it, like a click anywhere on the row, picks the answer, the row stays the one focus stop, and the screen reader reads the answer's text followed by the alt text (`Alpha, A red apple`; only the alt text for a picture-only answer; nothing is added when the alt is empty). A choice drawn by an `object` draws no picture and reads no alt. Review marks, shuffle, dimming and the entrance animation treat the picture as part of the row. Playing is otherwise unchanged: a picture does not affect grading or the log.
- **Placed answers.** An answer with a `frame` is drawn, hit, focused and read at that frame; one with an `object` uses that object's frame, draws only its radio or check mark (the object draws the text), and a click anywhere on the object picks the answer. The answer is the one focus stop and screen-reader node, named with the object's text (falling back to the choice text); the object is not a focus stop or a separate node. Focus and reading order stay the (shuffled) choice order whatever the positions. Review mode, offscreen renders and the entrance animation (which spans the placed rows) use the same rects; during review a click on a placed row or its object sends nothing. `prompt_frame` moves the drawn prompt and its reading node. All positions come from `coursecraft_course::question_layout::question_layout` (course-model.md › Question layout).
- **Question widgets.** They are drawn inside the slide transform and send inputs only. Fill-in places a single-line text field over its row (placeholder "Type your answer") and sends `text_entered` when the text changes. Numeric places the same single-line field over its row and sends `text_entered` the same way; pressing Enter in it submits the question — whether the field took keyboard or pointer focus (the slide's submit control on the base slide or a visible layer is pressed, or `submit` when it has none; a submit trigger on a hidden layer is never pressed). Sequence up/down buttons send `sequence_moved`. Matching places a dropdown per pair (a "Choose…" entry plus the shuffled rights) and sends `match_selected`. Word bank draws its sentence with the blanks inline (an empty blank shows a ruled slot), then the bank words as chips in their shuffled order below it: dragging a chip onto a blank places it, dragging a filled blank onto another blank moves its word there and dragging it off every blank returns its word to the bank, clicking a chip picks it up (it stays highlighted, by pointer or by keyboard) and clicking a blank then places it, clicking a filled blank with nothing picked up returns its word to the bank, and clicking a filled blank while a chip is picked up replaces its word; a word used in a blank leaves the bank unless `word_bank_reuse` is on. Once the question is locked (answered, or out of attempts) its chips and blanks are inert: they take no presses and compose as question chrome, as they do in review. All of these send `word_bank_placed`. Hotspot and drag-and-drop draw the prompt and no choice rows. A question with `prompt_object` set draws no prompt (its object shows it), and its rows start at the top of its frame. The editor canvas shows the same layout with no interaction. `%var%` substitution applies to the prompt, choice texts, pair texts, and any accepted-answer text that is drawn, the same way it does for other player text. The learner's own fill-in entry is not substituted, and grading does not expand `%var%`.
- **Hotspot.** Clicking inside the hotspot image while the question is unlocked sends `hotspot_clicked` with slide coordinates (the slide transform's inverse) and does not also send `click`. When the question is locked, that image is an ordinary object again. In review mode the image is not a keyboard stop of its own: the question's Hotspot stop already covers it. Each marker is a filled circle in the theme accent with a white 2 px ring and about a 12 px radius, both scaled by the slide transform, drawn above the image and clipped to the slide. Markers do not take hits. The editor canvas draws every region as a dashed outline (green when correct, grey when incorrect) so authors can see them. The player never draws regions. When a region is selected in the question form, the canvas shows the same move and resize handles objects use; one drag commits one `question.update_region`.
- **Drag-and-drop.** Pressing a drag item while the question is unlocked starts a drag and does not send `click`. While dragging, the item is drawn following the pointer (a render-only offset on top of its logic offset, above everything else, clipped to the slide) and the drop target under the item's centre is outlined in the accent colour. Releasing sends `drag_dropped` with the item's new top-left in slide coordinates and the target under its centre. A release outside the slide sends `target` null. Escape during a drag cancels it and sends nothing. A press and release on the same ordinary object (including a button that is not a drag item) still sends `click`. Items mid-entrance stay draggable. Drop targets stay ordinary objects for hit testing. A dropped item paints (and takes presses) above the base slide and the question prompt and rows; visible layers, such as feedback popups, still paint above it. When a target's text label would be covered by a dropped item, the label and its soft backing pill move just outside the target instead — directly above the target's frame, centred on it and clamped inside the slide, or directly below when there is no room above — and take no presses while moved, so both labels stay fully readable and the item keeps every press. The label moves only while a drag item overlaps it: an empty target keeps its label where the author put it.
- **Button label in a state.** A button keeps its own label style in every state; a state's `text_style` does not apply to it. A state's non-empty `runs` draw the label as rich text in the button's style (an unstyled button uses its automatic contrast ink), and the label text read by assistive technology is the runs joined. Without `runs`, a state's `text` is the plain label.
- **Hover and down visuals** are presentational and are not runtime states. The object's `hover`/`down` state fill is used if it has one; otherwise buttons lighten 12% on hover and darken 15% when pressed. Objects in `disabled` get neither.
- **Time.** The renderer sends `tick` in whole milliseconds, carries the remainder to the next frame, and sends at most 1000 ms per tick.

### Captions

Captions are presentational. They are a chrome preference owned by the player frame, never part of `PlayerState`, and they never send inputs or change any runtime decision.

- **Toggle.** A CC button appears in the control strip only when the current slide has an audio or video object with a `captions` path. It uses the closed-captioning icon, the tooltip `Captions (C)`, and a pressed look while on. The `C` key toggles it unless a text field has focus, or, on the web screen-reader layer, unless the focused DOM control is a text box or select. The button joins the keyboard focus order before the outline button. Captions default to off and the choice persists across slides for the session.
- **What shows.** The media objects on the current slide that declare captions, are playing, and have active cue text are candidates. When more than one qualifies, video wins, then the first in slide order. Text comes from the WebVTT parser in `coursecraft-media`: cues are active while `start <= position < end` and simultaneous cues join with a newline. Cue lookup uses the backend's real position, so a seek moves the captions with the media. The display changes only when the cue text changes and clears when the object stops, when the cue ends, or when captions are turned off.
- **Desktop video and audio.** The player frame draws the text on the slide, centred horizontally, at the margin of the resolved style (see Caption style) above the slide bottom and above the control strip, or below the top edge when the author chose the top. A box in the author's background colour and opacity holds text in the author's colour, wrapped to at most 80% of the slide width. Desktop video plays real video (poster when decoding fails), and its caption position comes from the real decoder or audio clock, so it shows like any other video. A backend that has no DOM caption box (`MediaBackend::shows_video_captions` is false, the default) leaves video captions to the player frame; only the web backend takes them over.
- **Web video.** An HTML video sits above the canvas, so egui text would be hidden behind it. The web backend keeps one `<div>` per video in the same stacking context, positioned over the bottom (or top) of the video's rect, with `pointer-events: none` and `aria-hidden="true"`. Its look is the same resolved style as the canvas box: the media driver resolves it on every layout pass and hands it to the backend (`MediaBackend::set_caption_look`), which paints font, size, colours, padding, corner radius and position from it (`caption_css`). Text is written with `textContent`, never `innerHTML`, and only when the cue changes. The box follows the video's layout rect and hides with the video or when captions are off.
- **Caption style.** One pure function, `resolve_caption_style(author, learner choice, displayed slide height in screen pixels)`, gives every player the same look. The author's defaults are `player.caption_style`: font (an installed or embedded course font, else the player font), size in thousandths of the displayed slide height (default 50, so 5%; 15 to 150), text colour, background colour, background opacity (default 78%) and position (bottom or top). The size is a share of the slide as it is displayed, not of the video, so captions grow with a big display. The resolved font is the share times the learner's multiplier, at least 10 px, at most 200 px and never more than a quarter of the slide height; a non-finite height gives the smallest size. Bad stored values clamp or fall back to their defaults on load.
- **Learner caption menu.** Beside the CC button the strip shows an `Aa` button ("Caption style"; it drops for width before Replay does). It opens a small menu above it with **Caption size** (Small 0.75 times, Medium 1 times, Large 1.5 times, Extra large 2 times the author size) and **Caption background** (Course default, Solid: the author's colour fully opaque, None: no box). A pick applies at once and leaves the menu open; an outside press or Escape closes it. By keyboard: Tab reaches the button after CC, Enter or Space opens the menu, Up and Down move the highlight, Enter or Space picks and closes, Escape closes. The menu is modal for those keys while it is open, and it closes when keyboard focus moves off the button. The button is announced as "Caption style" with the current choice (for example "Large, Solid"); its labels come from the player strings `captionStyle`, `captionSize`, `captionSizeSmall`, `captionSizeMedium`, `captionSizeLarge`, `captionSizeExtraLarge`, `captionBackground`, `captionBackgroundAuthor`, `captionBackgroundSolid` and `captionBackgroundNone`, which the author can edit under Text labels. The choice belongs to the learner (`CaptionPrefs`, never in the course): the web player keeps it in browser `localStorage` under `coursecraft:captions:<course id>` and removes the entry when the choice is the default; the desktop player and the editor Preview keep it for the session. It is never sent to an LMS and never changes runtime state.
- **Assets.** A `.vtt` file lives under `media/` like any other asset. Validation checks its path and extension, publishing fails when a referenced file is missing, and `.ccraft` save, reopen and publish carry it unchanged.

### Keyboard access

Every action available to the pointer is available by keyboard, and the keyboard sends the same `Input`s. The renderer only reports the learner's keys; the runtime still decides. `Player::keyboard_objects()` answers which objects a click would reach right now using the same check as `click` (visible layers, timing window, `hidden`/`disabled`, `prevent_base_clicks`, unlocked questions). It is read-only and changes no state or effects.

**List order.** The renderer rebuilds the list every frame:

1. The notice banner's dismiss button, while a notice is showing (see Lost reporting).
2. Objects with `focus_order`, ascending; equal values keep the default order below.
3. Question controls, top to bottom: choice rows; the fill-in or numeric field; sequence up/down controls that can move (up then down per row); matching rows; word bank blanks in sentence order, then its bank words in display order (a used word is skipped unless reuse is on); the hotspot; drag items. The submit control is a slide object after these, so focus runs sentence → bank → submit.
4. Base-layer objects from `keyboard_objects`, in order. Playing master objects are at the bottom of the base layer after resolution, so they come first here (see Slide masters).
5. Objects on visible layers from `keyboard_objects`, layers bottom to top.
6. Player chrome in strip order: play/pause, replay, the seek slider, mute, the volume slider, captions and the caption style button when the slide has captions, outline, previous, next. Previous and next appear only where navigation is possible. A control dropped for width is not in the list.

`decorative` objects are never in the list, so a decorative object that a click, hover or key trigger targets cannot be reached by keyboard (`validate()` warns, see below). A locked question contributes no question controls. When the outline drawer is open, only its slide rows and close button are listed — with the notice's dismiss button first while a notice is showing — so focus is trapped there.

**Keys.**

| Target | Enter or Space | Arrows / other keys |
|---|---|---|
| `Object` | sends `click` | — |
| `Input` | text entry takes typing and commits on Enter (single-line); checkbox toggles on Space; radio selects the next option on Space | sliders/dials: arrows step (Shift = ten), Home/End go to min/max; radio: arrows move and select within the group; text entry: arrows edit text |
| `Marker` | sends `marker_toggled` | —; `Escape` while any marker is open sends `markers_closed` |
| Lightbox | `Escape` or its × button sends `close_lightbox` | — |
| Enlarged picture | `Escape`, its × button or a click on the backdrop sends `close_zoom` | — |
| Zoomable picture (`Object`) | sends `click`, which opens it (see Zoom picture) | — |
| `ScrollPanel` | — | arrows scroll 40 slide px, PageUp/PageDown about one viewport, Home/End jump to the ends |
| `Choice` | sends `select_choice` | — |
| `SequenceMove` | sends `sequence_moved` with the same `to` a pointer hit uses | — |
| `FillIn` | nothing | focus moves into the text field; typing sends `text_entered` as today. `Tab` leaves the field and keeps its text. In a numeric question (the same stop), `Enter` submits the question instead of doing nothing |
| `MatchRow` | nothing | `ArrowUp` / `ArrowDown` cycle "Choose…" and the rights in displayed order, sending `match_selected`; "Choose…" clears the match |
| `WordBankBlank` | places the picked-up bank word (`word_bank_placed`), or clears a filled blank (its word returns to the bank), or remembers this blank as the target for the next bank word | — |
| `WordBankWord` | places this word in the remembered blank, or picks it up (again picks it back down) | `ArrowUp` / `ArrowDown` / `ArrowLeft` / `ArrowRight` move among the bank words in display order. Picking a word up on a blank first and then choosing one here, or picking a word here and then activating a blank, both complete the blank by keyboard alone |
| `Hotspot` | sends `hotspot_clicked` at the keyboard cursor | arrows move the cursor 16 slide px, or 4 with Shift, clamped inside the image |
| `HotspotChoice` | sends `hotspot_clicked` at a safe point inside the region, or `hotspot_marker_removed` to uncheck when `markers > 1` | used when at least one region has a non-empty `label`; when `markers > 1` and the marker cap is reached, announces `markerLimit`; draws the focus ring around the hotspot image with a caption pill below it |
| `DragItem` | picks the item up; while held, drops it | while held, arrows or `Tab` cycle the open drop targets and then "back to start"; `Enter`/`Space` sends `drag_dropped` through the pointer path, centred on the target or home. `Escape` cancels and sends nothing. Focus stays on the item |
| Object with `drag` | picks the object up; while held, drops it | while held, arrows or `Tab` cycle its listed targets; `Enter`/`Space` sends `object_dropped` through the pointer path, centred on the target or back to its old position. `Escape` cancels and sends nothing. Focus stays on the object |
| `Chrome` | play/pause sends `player_pause` or `player_resume`; replay sends `player_resume` when paused then `player_seek {ms: 0}`; mute and volume change the session volume; previous/next send navigation; outline toggles the drawer; a drawer row sends `go_to`, close closes, the dismiss button hides the notice | on the seek slider, `←`/`→` move one second and `Home`/`End` go to the ends; on the volume slider, arrows nudge and `Home`/`End` go to silence/full |

`Tab` and `Shift+Tab` move through the list and wrap on desktop. On the web the hidden DOM layer owns native focus (see Screen readers), so `Tab` is not wrapped: past the last element it leaves the course, as WCAG 2.1.2 requires. The keys are consumed before egui's own focus handling, so there is one focus order. Moving focus to a chrome button shows the control strip.

**Arrows.** While the hotspot is focused, an item is held, a matching row is focused for up and down, or a word bank word is focused, those arrows belong to the control and never send `previous` or `next`. Otherwise `←` and `→` keep their chrome meaning.

**Focus changes.**

- A slide change resets focus to the first item of the new list.
- A layer becoming visible moves focus to that layer's first item.
- A layer hiding moves focus back to the first item of the list.
- If the focused target otherwise leaves the list, focus moves to the target at the same index, or the last one. An empty list has no focus.
- After a sequence move focus stays on the same choice and direction, or switches to its other direction when that one can no longer move.
- Opening the drawer traps focus inside it. `Escape` closes it and returns focus to the outline button. Slide key triggers (`key_pressed`) hear nothing while the drawer is open.
- With nothing to focus (no controls and no strip), `Enter` and `Space` do not reveal a ring and are not consumed, so a slide's `key_pressed { key: "space" | "enter" }` trigger fires on the first press.
- A reviewed answer is read-only: `Enter`, `Space` and the arrows on a matching row, the hotspot or a drag item send no input while reviewing.

**Ring.** Keyboard mode is on after `Tab`, `Enter` or `Space`, and off after a pointer press; focus identity survives. While it is off the learner can't see what has focus, so the first of those keys only turns the ring on: it neither moves focus nor activates anything. Plain `←` and `→` navigation doesn't turn it on. Once the course has ended, nothing takes focus. While it is on, a 2 px accent ring with a 1 px contrasting outer ring is drawn from design tokens around the focused target's composed rect, following the slide transform above everything on the slide. Chrome buttons get the ring on their own rects. Hotspot focus draws a circular cursor in the same colours. Pointer hover looks unchanged.

**Focus reporting.** The renderer sends `focus_changed { object }` whenever the object it wants the runtime to see as focused differs from the runtime's own: the focused object while keyboard mode is on, otherwise none. A pointer press that ends keyboard mode therefore clears it, and so does a slide change or a restart, which reset the runtime's focus. An object-scoped `key_pressed` trigger stops firing as soon as focus is cleared.

**Hover parity.** When focus lands on an `Object` the renderer sends `hover_start`, and when it leaves it sends `hover_end`. Pointer hover tracking stays separate; neither path sends a duplicate for an object the other already holds. A slide change drops the old hover without `hover_end`.

### Screen readers

A canvas is invisible to assistive technology, so the web player places a hidden HTML layer over it. The layer is a plain `<main>` labelled with the course title, with `opacity: 0`, `overflow: hidden` and `pointer-events: none`; it is not `role="application"`. It exists for every standard, including standalone playback, and is absent on desktop and in the editor preview. The canvas and eframe's text-agent `<input>` are `aria-hidden="true"` with `tabindex="-1"` so neither is announced or tabbed to. `<html lang>` is `course.language` when set, else `en`, and the document title is the course title.

**Tree order.** `coursecraft-render` builds a pure `AccessTree` from the same composition the canvas draws. Reading order is:

1. The notice banner's text, then its dismiss button, while a notice is showing (see Lost reporting).
2. The slide title as a heading.
   While the outline drawer is open it is modal: only the heading and the drawer's own controls (chrome, in focus order) follow, and nothing behind it is read or reachable. Once the course has ended, the tree is the card's two lines, `Course complete` as a heading and `You can close this window.` as text, and nothing else.
3. Interactive objects with `focus_order`, ascending.
4. Non-interactive base objects, bottom to top: text with its displayed text, images with `description`, else `alt`, videos as images with `description` (else `video`, never the file name or id), and described audio as text (undescribed audio is omitted so background narration does not add noise). A shape with neither text nor description, and a text object with empty text, are left out. An image with neither `alt` nor `description` stays with an empty label so a checker can flag it.
5. The question prompt as text, then its controls.
6. Interactive base objects.
7. Visible layers, bottom to top, each layer's objects in order, interactive or not, so feedback is read before its Continue button.
8. Player chrome.

`decorative` objects and anything not currently composed (hidden, outside its timing window, on a hidden layer) are left out. That includes the object's links and hidden master objects. A link on text with no trigger is read at its focus-list position (its `focus_order` place in step 2, else after the interactive objects), not beside its text, so the order of focus targets in the tree always equals the keyboard focus list. A disabled radio group still lists its options, each drawn disabled. An input with no keyboard target (disabled, behind a modal layer, scrolled out of its panel) is still read but the DOM layer draws it `disabled`, with `aria-disabled="true"` and `tabindex="-1"`. In review mode a matching row or fill-in (numeric included) keeps the learner's answer as its value and reports `Correct` or `Incorrect` in its description; a word bank blank keeps its word the same way, per blank. `%var%` substitution applies exactly as it does on the canvas. Course text stays plain text in the DOM: it is set with `textContent`, never `innerHTML`. Interactive nodes appear in exactly the same order as the keyboard focus list.

**Roles.**

| Focus target | DOM role | Label | State and description |
|---|---|---|---|
| `Object` | button | label text or `description` | `checked` when a state named `selected` applies |
| `Input` text entry | text input, or a textarea when `multiline` | the object's name or `description`, else its placeholder | `value` |
| `Input` slider/dial | range input with `role="slider"` | the object's name or `description` | `aria-valuemin`, `aria-valuemax`, `aria-valuenow` |
| `Input` checkbox | checkbox | the object's name or `description`, else its label | `checked` |
| `Input` radio group | `<fieldset role="radiogroup">` with no `tabindex`, holding one `<input type="radio">` per option | the object's name or `description`; each radio is labelled by its option label | each radio is `checked` when it is the selected value, and `disabled` when the group has no keyboard target; the radios share a `name` unique to the object. The radios, not the fieldset, are the Tab stops (the browser gives the group one stop and native arrow-key selection); choosing a radio sends `RadioSelect { object, value }`, which focuses the group and sets that exact option, unlike activating the group, which steps to the next option |
| `Marker` | button | the object's name, `description`, else its title | `aria-expanded` is true while its label is open; the card's title and body are read as text right after it while open |
| `ScrollPanel` | button | the object's name or `description` | children wholly outside the viewport are not read; a child scrolled into view appears in list order |
| `Choice`, multiple choice, true/false or likert | radio inside a `radiogroup` labelled by the prompt | choice text | `checked`; choices share a radio `name` so the web DOM layer gives one Tab stop and native arrow-key selection (desktop canvas `FocusManager` keeps per-choice Tab order) |
| `Choice`, multiple response | checkbox inside a `group` labelled by the prompt | choice text | `checked` |
| `SequenceMove` | button | `Move "{choice}" up` or `down`, then `, position {n} of {m}` | |
| `FillIn` (fill-in, numeric and short answer; an essay is a text area) | text input | the prompt | `value` |
| `MatchRow` | select | left text | options are "Choose…" plus the shuffled rights; `value` is the selected right |
| `WordBankBlank` | button | `Blank {n}, empty` or `Blank {n}, contains {word}` (chrome strings `wordBankBlankEmpty` / `wordBankBlankContains`) | `value` is the word in the blank (empty when blank); in review mode the description reports `Correct` or `Incorrect` for that blank |
| `WordBankWord` | button | the bank word | a used word is not listed unless reuse is on; the sentence's plain words are read as text interleaved with the blanks in sentence order (each plain run between blanks is one text node), before the bank words |
| `Hotspot` | button with `role="slider"` | `Place a marker on the image` | `aria-valuetext` is `{markers} placed`; description `Use the arrow keys, then press Enter.` |
| `HotspotChoice` | radio inside a `radiogroup` (`markers == 1`) or checkbox inside a `group` (`markers > 1`), labelled by the prompt | region `label` | **Screen-reader choices:** used when at least one region has a non-empty `label`. `checked` is true when any marker lies inside the region (`hotspot_choice_point` picks the region centre or an inset grid point inside the hotspot image that avoids other regions when one exists; overlapping regions without a non-overlapping interior point fall back to the centre/image point). In review mode, reports `markCorrect` / `markIncorrect` / `markMissed` without allowing changes. |
| `DragItem` | button | item label | `aria-pressed` while held; description `Press Space to pick up, arrows to choose a target, Space to drop.`; when dropped the label ends with `, on {target label}` |
| Object with `drag` | button | object label | `aria-pressed` while held; description `Press Space to pick up, arrows to choose a target, Space to drop.`; while held or after a successful drop the label ends with `, on {target label}` |
| `Chrome` | button, tab, or slider for seek and volume | `Dismiss`, `Play`, `Pause`, `Replay slide`, `Slide position`, `Mute`, `Unmute`, `Volume`, `Previous slide`, `Next slide`, `Course outline`, `Captions`, `Close outline`, `Close lightbox`, or the slide title | `Captions` and `Mute` set `aria-pressed`; drawer tabs nest inside `role="tablist"` and set `aria-selected` (never `aria-pressed`); locked `Next` and locked drawer rows set `aria-disabled="true"` (staying tabbable) and the current drawer row sets `aria-current="page"`; seek and volume stay `<button role="slider">` with `aria-valuemin`, `aria-valuemax`, `aria-valuenow`, and `aria-valuetext` |
| `Timer` | timer (a `div`) | the object's name or `description`, else `Timer` | its text is the current value; the live region announces it only at each whole minute and in the last 10 seconds |
| `ProgressBar` | progressbar (a `div`) | the object's name or `description`, else `Progress meter` | `aria-valuemin`, `aria-valuemax`, `aria-valuenow` and `aria-valuetext` as a percentage |
| Lightbox container | dialog | the lightboxed slide's title | `aria-modal="true"`; its controls and close button follow in reading order |
| Enlarged picture | dialog | the picture's alt text | `aria-modal="true"`; only its `Close picture` button follows |

These are the English defaults. A course can replace every label, role-word fallback (such as `video`, `shape`, `button`, `item`, `slide`, or `link` — never an internal id), and description through `course.strings` (see Localisation); the placeholders above must stay.

Each element is positioned from its composed slide rect through the slide transform (chrome uses screen coordinates), so a screen reader's highlight and touch exploration land in the right place. Extra hints and descriptions (`access_aria_description`) are rendered as `<span>`s in a visually-hidden `aria-hidden="true"` sibling container and linked via `aria-describedby` (rather than `aria-description`).

**Keys on the DOM layer.** Browser-native keys stay with the browser. The layer forwards to the focus manager: arrows, Enter, Space and Escape on drag items and draggable objects (and Tab while an item is held); arrows and Page keys on a scroll panel; up/down on a matching row; arrows, Home, End and Enter/Space on inputs; and every letter and digit on a control that is not a text field, unless Ctrl, Alt or Meta is down, so `key_pressed` triggers still fire. Left/Right arrows on a `Choice` radio stay with the browser so native radio-group arrow selection works without jumping slides. Enter on a link, and Enter or Space on a glossary term, activate it directly because those elements have no native activation. Links carry `tabindex="0"`; radio-group fieldsets do not, because their child radios are the Tab stops. Arrows, Space, Enter, Home and End on a radio-group option stay with the browser, as for a `Choice` radio, so DOM focus always follows the checked option. After a radio change the layer re-syncs `checked` from the runtime value on the next frame, so a refused or reverted selection snaps back. A held drag is detected from drag controls only, never from toggle buttons such as captions or mute. A focus ring on an object wraps the object, not a state badge, and a link's ring covers every line the link wraps over and follows the text's rotation and flips; a drag item's label includes its state badge text.

**Focus ownership.** The DOM layer owns real focus on the web. `Tab` and `Shift+Tab` walk its elements in DOM order, which is the focus list's order, and native `Tab` is not wrapped: past the last element it leaves the course. `focusin` tells the focus manager which target to focus and turns keyboard mode on, so the canvas ring follows. When a key moves focus in the manager while the canvas has focus, the matching element receives `.focus({preventScroll:true})` and native handling takes over. A pointer press on the canvas keeps today's behaviour: the layer ignores pointer events, the canvas takes focus and keyboard mode goes off. The player never takes DOM focus while keyboard mode is off, so a mouse user and the surrounding LMS page are left alone. A slide change or a newly shown layer pushes focus to the matching element only if focus was already in the layer or on the canvas.

**Live region.** A polite, atomic live region inside the layer announces:

- a slide change: `Slide {n} of {m}: {title}`;
- a graded question submission (non-survey questions; survey kinds `Likert`, `ShortAnswer` and `Essay` add no result prefix): `Correct` (`answerCorrect`), `Incorrect. Try again.` (`answerTryAgain`, when attempts remain), or `Incorrect` (`answerIncorrect`, when locked), merged with any newly visible feedback layer text (`"{result}. {text}"`, avoiding a double period when `result` ends with `.`, and omitting the prefix when the layer text already starts with the result phrase, case-insensitively);
- a newly visible layer: its text nodes joined;
- drag-and-drop, for question items and draggable objects: `Picked up {item}`, then `{item} over {target}` as the target changes, then `{item} dropped on {target}` on the drop frame when landing on a target, or `{item} went back` (`itemReturned`) when `return_if_wrong` or free-drag `return_on_miss` snaps the item back (never on Escape or a deliberate drop-home);
- submitting an unanswered question: `Please answer the question`;
- the notice banner, once, when it appears: its text.

The region clears and re-sets its text so a repeated message is read again.

**Limit to state.** The layer is per-slide, not per-glyph: a rich-text object reads as one block, without its run boundaries, bold, or emphasis.

### Player chrome

The published player and the editor preview share one chrome widget (`crates/render/src/player_frame.rs`). By default it splits the player area into a dedicated slide area above and a persistent bottom control strip below, so the slide (with its videos, captions, layers, lightboxes and focus outlines) scales to fit the space above the strip and is never covered by it. When no control strip is shown (for instance when the course has ended), the slide gets the full area. It draws the letterboxed slide on a neutral ground, the control strip and an outline drawer, and emits only the player inputs already in the runtime: `next`, `previous`, `go_to`, `player_pause`, `player_resume` and `player_seek`. Everything else about the course is drawn from runtime state, never stored in the chrome.

- **Start gate (web player).** Browsers block sound that starts before the learner has used the page. So the published web player sends `start` only when the learner asks for it, whatever the reporting standard (SCORM, xAPI, cmi5, LTI or plain web), and also on a resumed launch. After loading, and after any xAPI/cmi5 handshake, it shows the start slide as it looks before entry, dimmed, under a round Play button labelled with chrome string `startCourse` (default "Play"). When the course has a course image (`player.cover`) and the picture has loaded, the picture fills the whole frame instead (cropped evenly to keep its proportions, under a lighter dim) and the button sits at the frame's centre; a picture that is missing or still loading leaves the dimmed start slide. The control strip is hidden, and no tick, click or key reaches the runtime. Clicking the button, pressing `Enter` or `Space`, or activating the gate's real `<button>` in the accessibility layer (which takes focus and hides the slide's items from screen readers while the gate shows, then moves focus to the slide's `<h1>` heading once the gate closes) sends `start` once. The first slide's `timeline_starts` and autoplay media then run inside that gesture. The session clock still starts when the course loads. The desktop player and the editor preview have no gate and start right away. **Start over** from the menu restarts without the gate, because the learner has already clicked.
- **Strip, left to right.** Play or Pause, Replay, the current slide's seek bar and its `0:03 / 0:10` time label, the speaker button and a small volume slider, captions and the `Aa` caption style button when the slide has any, the outline button with `n / N`, then Previous and Next. The title sits before `n / N` and drops first when space is short, because the outline carries it. It fits from 320 pt up; as width falls it drops `n / N`, then the volume slider (keeping the mute button), the time label and Replay. Play, the seek bar and Next stay the longest.
- **Play and pause.** Play sends `player_pause` when running and `player_resume` when paused. The strip stays visible while paused. `Space` toggles play and pause when the Play/Pause control has focus, or when no control has visible keyboard focus, the control strip is shown, and no `key_pressed` trigger on the current slide listens for `space` (it is never taken from a focused control, text field, drawer, lightbox, or `space` trigger). A separate Replay control sends `player_seek {ms: 0}`, preceded by `player_resume` when paused. At the end of a slide the main button shows the Replay glyph and acts the same way.
- **Seek bar.** It belongs to the current slide. Its 4 px track shows the elapsed part in the course accent with a 12 px handle that grows on hover. A click or drag moves the handle while held and sends one `player_seek` on release. When the control has focus, `←`/`→` move one second and `Home`/`End` go to the ends. It is dimmed and sends nothing when `seek_info().seek_allowed` is false (a visible `pause_base_timeline` layer holds the clock, or `player.seekbar` locks it) or the slide duration is zero.
- **Volume.** The speaker button toggles `Mute` / `Unmute` and the slider sets the level. The frame reports the change in `FrameOutput::volume`; the host applies it through `MediaDriver::set_volume`, which covers current media and media that starts later. Volume is a session preference, default 100%, and never enters course content or `suspend_data`.
- **Per-slide settings.** `Player::effective_player()` is the course's `player` with every one of the current slide's `Slide.player` overrides (`show_bar`, `show_nav`, `show_seekbar`, `show_menu`, `next_requires`) applied (see "Resolving settings" in Player navigation modes). The runtime (the `next` and `go_to` checks) and every host read `effective_player()` instead of `course.player` for those flags, so a slide can hide the player bar, navigation, the seekbar or the menu on its own. `show_title`, `show_volume`, `show_captions` and `logo` are course-wide. `show_title` hides the title in the strip, `show_volume` hides the volume button and slider, `show_captions` hides the captions button. The `logo` picture sits at the left of the strip, at most 28 pt high with its aspect kept (and at most 120 pt wide); it is decorative, so it has no label, no focus stop and no access node. Until its picture loads, or if it fails, the strip shows no logo.
- **Flags.** `player.show_bar` (default `true`, per-slide overridable via `Slide.player.show_bar`) turns the entire bottom player bar on or off. When the effective `show_bar` is `false`, no strip is drawn or reserved and the slide fills the frame (letterboxed as usual); the outline drawer, transcript and other bar-launched panels are not reachable; and keyboard `←`/`→` slide navigation and `M` are disabled so a locked course stays locked (the runtime itself refuses `next`, `previous` and `go_to` there), while trigger `jump_to_slide` (`next`/`previous`/`id`/`scene`) and `exit_course` actions still work. `player.show_nav` gates the previous/next buttons, the `←`/`→` slide keys and drawer navigation. `player.show_menu` gates the outline button, the `M` key and the drawer. `player.show_seekbar` gates the slide seek bar and its time label. Play, pause and volume are shown once the course has started, whatever the flags. While a lightbox is open the Previous and Next controls and the arrow keys send nothing (the runtime warns), and the focus order contains only the box's controls and its close button.
- **Ignored before start.** Every chrome input is dropped until the runtime reports `started`. Before that the strip may be painted, but pressing a button, a key or an outline row sends nothing, because the runtime has not entered the course yet. Once the course has ended the strip is hidden (see Ended).
- **Keyboard.** `Tab` and `Shift+Tab` move through the player's focus order (see Keyboard access) and reach the strip buttons and the open drawer. They wrap at both ends on desktop; on the web native `Tab` is not wrapped and leaves the course past the last element. `Enter` or `Space` activates the focused control, and when no control has visible keyboard focus, the control strip is shown, and no `key_pressed` trigger on the current slide listens for `space`, `Space` toggles play and pause (never taken from a focused control, text field, drawer, lightbox, or `space` trigger). `←` and `→` send `previous` and `next` unless a hotspot, a held drag item, a matching row's up/down arrows, or the focused seek or volume slider own them. `M` toggles the outline drawer and `C` toggles captions. `Escape` closes it and returns focus to the outline button, and during a drag-and-drop question it cancels the drag instead (see above). Keys are ignored while a text field has focus, except `Tab`, which leaves the fill-in field, and `Enter` in a numeric field, which submits the question. At the first and last slide the matching arrow sends nothing. There is no jump-to-slide shortcut.
- **Chrome mode.** `theme.player.mode` picks the colours of the frame around the slide: `dark` paints a near-black ground, a dark drawer and side column and a dark end card with light text; `light` paints a pale grey ground, a white drawer, column and end card with dark text, and hover washes in black instead of white. Accent marks in the drawer and on the end card keep a 3:1 contrast with their ground (lightened on dark, darkened on light). The strip keeps `bar` and `bar_text`.
- **Sidebar layout.** With `player.layout: "sidebar"`, once the course has started and while the effective `show_bar` and `show_menu` are on, the drawer is drawn open in a column at the left of the frame (320 points wide, full height) and the slide and the strip share the space to its right. The column is not modal: it has no close button and no scrim, a press outside it does not close it, slide key triggers keep hearing keys, and `M` and `Escape` do not open or close it. The strip has no outline button. Its tabs, rows and Start over act as in the drawer, and its controls follow the strip in the focus order. A frame narrower than 720 or shorter than 480 points, the start gate and the end card use the classic layout.
- **Reserved strip vs. auto-hide overlay.** By default (`overlay_strip = false`) the control strip stays visible and reserves its bottom band below the slide area. Only when `overlay_strip` is explicitly enabled does the strip float over the slide and auto-hide: in that mode it fades out after 2.5 s without pointer or keyboard activity and fades back in on any pointer movement, press, key press or touch, staying visible while the pointer is over it, while one of its buttons has focus, while paused, while the drawer is open, and permanently when the platform reports reduced motion. Reduced motion also removes the fade and the drawer slide: both switch instantly.
- **Drawer tabs.** The drawer has up to four tabs: Menu (the outline below), Resources, Glossary and Transcript. A tab appears only when it has content and its setting allows it: Resources when `course.resources` is non-empty, Glossary when `course.glossary` is non-empty, Transcript when `player.show_transcript` is on. With only Menu the drawer looks as before, with no tab row. Resources lists each resource; activating one sends `open_resource`, and the runtime answers with the existing `open_url` effect (an external link is emitted unchanged; a file emits `media/<src>` with each `/`-separated path segment percent-encoded per RFC 3986, keeping `A–Z a–z 0–9 - . _ ~` and `/` and encoding other UTF-8 bytes as uppercase `%XX`). Glossary shows a search field and the terms A to Z (stored in author order); the search keeps terms containing the text, ignoring case; choosing a term shows its definition below the list. Transcript shows the current slide's notes, wrapping and scrollable, and follows the slide. The focus order inside the open drawer is close, the tabs, then the chosen tab's items (rows, the search field and terms, or the transcript). The access tree exposes tabs as `tab` (pressed when chosen), resources as `link` and glossary terms as `list item`; slide notes stay in published packages because the transcript reads them.
- **Drawer.** The outline lists scenes and slides in play order (leaving out slides with `hide_from_menu`, and questions drawn from a bank whose every draw slide has it), marks visited slides, highlights the current one, and sends `go_to` for the clicked slide. The header shows the course title (truncated) and a 32 px close button (tooltip "Close outline (Esc)"). The rest of the frame is covered by a black scrim at 35%. Clicking the scrim or the close button, or pressing `Escape`, closes the drawer; a scrim click never reaches the slide and sends no input. The current slide is not a navigation target. The outline scrolls under the header and tabs: rows are clipped to the list, and a row scrolled out of view reports an empty rect to accessibility. While the drawer slides in, its rows take no clicks and its controls report the rects they will have once settled.
- **Ended.** When the course has ended the chrome dims the slide with black at 55% and centres "Course complete" (heading size) over "You can close this window." (small, 8 px below), both white at 70%. The control strip is hidden. Because the strip is gone, no strip input is sent; the ended card's Restart control behaves as before.
- **Input that stays with the chrome.** While the end card shows, the slide and the chrome keys (`M`, `C`, arrows) send nothing. An open speed list covers the slide, so a press on a rate never also clicks what is under it. `M` and `C` are taken only when they act: `M` when the outline is available, `C` when the slide has captions and the bar and captions setting allow them. Otherwise the key reaches the slide's `key_pressed` triggers. During answer review the last answered question still shows an enabled Next, which exits the review. Live text boxes, fill-in boxes and matching menus are drawn as painted text, not as editable widgets, while a `prevent_base_clicks` layer is visible or a visible layer object overlaps them; a text box inside a scroll panel is clipped to the panel; fill-in and matching widgets are read-only once the question is locked.
- **Notice.** When the app reports lost reporting (see Lost reporting) the frame draws a slim banner across the top of the player, above the slide: the strip's bar colour with a 3 px warning accent from the design tokens, a warning icon, the notice text wrapped at the width left over from the icon and the close button, in the strip's text colour. It does not push the layout and takes a pointer only within its own rect. Pressing the close button, or activating it first in the keyboard focus order, hides the notice for the session.

## Localisation

The player's own learner-facing text comes from `CHROME_STRINGS` in `coursecraft-course`, with per-course overrides in `course.strings`. That covers the navigation and drawer tooltips, the completion card, the exit-full-screen tooltip (`exitFullScreen`), the loading label, the fill-in and matching placeholders, the lost-reporting notice and its dismiss button, every screen-reader label and hint, and every live-region announcement. `{name}` placeholders are filled by `coursecraft_course::fill`; a translation must keep the same placeholder set.

`course.language` (BCP 47) sets the web player's `<html lang>`; a missing tag means `en`. The editor writes values in `course.json`, and XLIFF import sets the language from `target-language`.

XLIFF 1.2 export uses the stable ids documented in `docs/spec/course-model.md`; text runs become `<g id="rN">` groups so each run keeps its formatting through a reorder. Import applies only units whose `<source>` still matches the course, refuses `%var%` or chrome `{name}` placeholder changes, and reports missing targets, changed sources, unknown ids and unsupported scripts. The whole import is one engine command, so one undo reverts it.

**Limits.** The bundled font covers Latin, Greek and Cyrillic only. CJK, Arabic, Hebrew, Indic and similar scripts are reported by validation and still applied; right-to-left layout and complex shaping are not supported. String variables are not exported because triggers may compare them.

## Tracking

Course-level LMS completion tracking (`course.tracking`) lets authors choose how `coursecraft-logic` reports completion in addition to explicit triggers. Completion is reported when **any** enabled option is met:

1. **Slides viewed (`tracking.slides_viewed`):**
   - `all`: completes once the learner has entered every slide in the expanded play order (`self.slides.len()`).
   - `at_least { count }`: completes once the learner has entered at least `count.clamp(1, total)` distinct slides in play order.
   - **Play-order counting:** scene slides and expanded question bank draws count toward both `total` and `visited`; masters, templates, and undrawn bank slides never count; unreachable scene slides still count toward `total`; lightboxed scene slides count once entered (`visited` records them).
   - **End-of-input evaluation:** evaluated at the end of every input after event processing finishes (excluding review mode and partial-slide previews where `preview_subset.is_some()`). When the threshold is reached for the first time (`!slides_tracking_reported`), `slides_tracking_reported` is set to `true` and `Effect::Completion { status: Completed }` is emitted unless the same input already emitted `Effect::Completion { status: Passed | Completed }`. It never emits `Effect::Exit`.
2. **Quiz result (`tracking.quiz`):**
   - Evaluates **on submit** using `Player::results` (`score_points_and_max()`, `course.quiz.passing_percent`, incrementing `quiz_attempts`, emitting `Effect::Score` and `Effect::Completion`).
   - If `Action::SubmitResults` already ran during the same input (`quiz_attempts` increased), it is never duplicated.
   - When `quiz.slide` is `Some(id)`: if that slide already has an enabled `submit_results` trigger, that trigger owns submission; if it is a question slide without such a trigger, it submits when `Effect::QuestionAnswered` locks that question; otherwise (a custom summary slide) it submits when the slide is entered (`SlideEntered` or `LightboxOpened`).
   - When `quiz.slide` is `None` (course quiz): submits when an `Effect::QuestionAnswered` for a graded question occurs in the input and every graded question (`max_points() > 0` and not `practice`) in play order is locked (`question_locked_on_slide`). Partial previews (`preview_subset.is_some()`) that omit any graded question in the course (including unincluded graded bank draws) do not auto-submit course-wide quiz tracking. If `course.quiz` is `None` (e.g., survey-only), `results` safely reports `Completed` without panicking.
   - `retry_quiz` clears `answers` (unlocking questions), so a subsequent submit or results-slide entry re-evaluates and emits updated `Score` and `Completion` effects.
3. **Completion triggers (always active):** explicit `complete_course` and `submit_results` triggers always work both alone and alongside `slides_viewed` / `quiz`.

**Combined options:** if a single input both fails a quiz on a results slide and crosses the `slides_viewed` threshold (for example, entering the last slide when it is also a failed results slide), the runtime emits `Score(Failed)`, `Completion(Failed)`, and then `Completion(Completed)` so LMS bridges record the failed quiz score/status while still reporting course completion.

**Suspend and resume:** `slides_tracking_reported` is runtime-only and is never written to `cc1:` `suspend_data`. On `Player::finish_resume`, if `slides_viewed` is active (`preview_subset.is_none()`) and the restored `visited` set already meets the threshold, `slides_tracking_reported` is initialized to `true` so relaunching does not emit a duplicate `Effect::Completion`.

## Effects

The renderer and LMS bridge consume these: `slide_entered`, `layer_shown`, `layer_hidden`, `state_changed`, `variable_changed`, `media`, `media_seek`, `timeline_paused/resumed`, `choice_selected`, `text_entry_changed`, `sequence_changed`, `match_changed`, `hotspot_marked`, `item_dropped`, `object_moved`, `object_dropped`, `answer_required`, `question_answered`, `score`, `completion`, `open_url`, `run_javascript`, `lightbox_opened`, `lightbox_closed`, `review_changed`, `print`, `exit`, `restarted` and `warning`.

`Effect::Print { slide, exclude }` asks the host to render the named slide without the excluded objects and offer it for printing; the LMS bridge ignores it because it changes no durable state. The bare desktop player logs that printing works in the published course or the editor preview.

The LMS bridge maps `score` to `cmi.core.score.raw` (set to `percent`), `cmi.core.score.min` (`0`), `cmi.core.score.max` (`100`), and `cmi.core.lesson_status` (`status`). It maps `completion` to `cmi.core.lesson_status` and `slide_entered` to `cmi.core.lesson_location`. For SCORM 1.2, `course.editor.last_publish.lms_status` controls how the runtime's `CompletionStatus` maps to `cmi.core.lesson_status`:

| `lms_status` | `Passed` | `Completed` | `Failed` | `Incomplete` |
|---|---|---|---|---|
| `auto` (default) | `passed` | `completed` | `failed` | `incomplete` |
| `auto_keep_completed` | `passed` | `completed` | `failed` | `incomplete` |
| `passed_incomplete` | `passed` | `passed` | `incomplete` | `incomplete` |
| `passed_failed` | `passed` | `passed` | `failed` | `incomplete` |
| `completed_incomplete` | `completed` | `completed` | `incomplete` | `incomplete` |
| `completed_failed` | `completed` | `completed` | `failed` | `incomplete` |

Reported status never goes down. SCORM 2004, cmi5, xAPI and LTI 1.3 keep completion and success apart. Once a learner achieves `completed` (or `passed`), a later `incomplete` status never downgrades it. Once a learner achieves `passed`, a later `failed` never downgrades it either. A `failed` result after `completed` (with no pass) is still reported, because it is a success result and not a completion result. A lower score or a relaunch/resume never downgrades either value.

In SCORM 1.2, where `cmi.core.lesson_status` is a single field, the bridge keeps the rank of the highest status it has reported (seeded on `start` from the LMS's `cmi.core.lesson_status`, so it survives a relaunch) and skips any status write of a lower rank. The order depends on `lms_status`:

- `auto` (default): a quiz result outranks a plain completion, `incomplete < completed < failed < passed`. A fail after `completed` writes `failed`; a later `completed` (for example from Slides viewed) never hides a `failed`; a pass still upgrades to `passed`.
- `auto_keep_completed` and the four fixed mappings: `incomplete < failed < completed < passed`, applied to the mapped value. Once `completed` (or `passed`) is reported, a later fail or incomplete never downgrades it, and a fail after `completed` still writes `cmi.core.score.raw`.

Either way the result does not depend on the order of events: in one input `[Score(40, Failed), Completion(Failed), Completion(Completed)]` writes `score.raw = 40` and leaves `lesson_status` `"failed"` under `auto`, `"completed"` under `auto_keep_completed` / `completed_*`, and `"passed"` under `passed_*`. Once `passed` is reported (including via `Completed` under `passed_*`, or `completed` under `completed_*`), a later lower score is not written, while a passing score update (when no score was recorded yet, or with a higher score) still updates `cmi.core.score.raw`.

In SCORM 2004, `ever_completed` is seeded on `start` when `cmi.completion_status` is `"completed"` or `cmi.success_status` is `"passed"`; `cmi.completion_status` never downgrades from `"completed"` to `"incomplete"`, and `cmi.success_status` never downgrades from `"passed"` to `"failed"`.

In SCORM 1.2, durable progress is stored in `cmi.suspend_data` using the compact `cc1:` encoding; writes exceeding the SCORM 1.2 limit of 4096 characters are skipped with a warning. Commits are batched at most once per input. On `start` the bridge calls `LMSInitialize`, turns `not attempted` into `incomplete`, and resumes from `cmi.suspend_data` when it decodes (otherwise it starts fresh with a warning). Finishing (on `exit`, or when the page closes) sets `cmi.core.exit` to `suspend` until a finished status (not `incomplete`) has been written and to an empty string after, sets `cmi.core.session_time` (`HHHH:MM:SS.SS`), commits and calls `LMSFinish`, once.

## SCORM 2004

A package states its standard in `coursecraft-package.json` at its root, for example `{"standard":"scorm2004"}`. A missing file means SCORM 1.2, so existing packages behave exactly as before. A bad or unknown marker logs a console warning and falls back to SCORM 1.2. The runtime is the same player; only the bridge's element names, vocabulary and limits change.

| Meaning | SCORM 1.2 | SCORM 2004 |
|---|---|---|
| API object | `API` | `API_1484_11` |
| Calls | `LMSInitialize` `LMSGetValue` `LMSSetValue` `LMSCommit` `LMSFinish` `LMSGetLastError` `LMSGetErrorString` | `Initialize` `GetValue` `SetValue` `Commit` `Terminate` `GetLastError` `GetErrorString` |
| Status read at start | `cmi.core.lesson_status` | `cmi.completion_status`, `cmi.success_status` |
| First launch | `not attempted` or empty → write `incomplete` | completion of `unknown`, `not attempted`, or empty → write `incomplete` |
| Already finished | status is `passed`, `failed` or `completed` | completion is `completed`, or success is `passed` or `failed` |
| Score | `cmi.core.score.min`, `.max`, `.raw` | `cmi.score.min`, `.max`, `.raw`, plus `cmi.score.scaled` = percent / 100 (`0.85`, `1`, `0`) |
| Passed | `lesson_status` = `passed` | `success_status` = `passed`, `completion_status` = `completed` |
| Failed | `lesson_status` = `failed` | `success_status` = `failed`, `completion_status` = `completed` |
| Completed | `lesson_status` = `completed` | `completion_status` = `completed`; `success_status` untouched |
| Incomplete | `lesson_status` = `incomplete` | `completion_status` = `incomplete`; `success_status` untouched |
| Location | `cmi.core.lesson_location` (255) | `cmi.location` (1000) |
| Suspend data | `cmi.suspend_data` (4096) | `cmi.suspend_data` (64000) |
| Exit, not finished | `cmi.core.exit` = `suspend` | `cmi.exit` = `suspend` |
| Exit, finished | `cmi.core.exit` = empty string | `cmi.exit` = `normal` |
| Session time | `cmi.core.session_time` = `HHHH:MM:SS.SS` | `cmi.session_time` = ISO 8601, e.g. `PT1H2M3.45S` |

- **Unchanged effect rules.** Effects are processed in the same order as SCORM 1.2, with the same "suspend once, commit at most once" rule. Score is written before status. A write the LMS refuses becomes a warning, not a crash.
- **Scaled score.** `cmi.score.scaled` is a plain decimal from the same `percent`: `85` becomes `0.85`, `100` becomes `1`, `0` becomes `0`. It is never written in exponent form.
- **Hostile durations.** The ISO formatter uses wide arithmetic; `u64::MAX` milliseconds produces a valid `PT…H…M…S` string instead of overflowing. A zero duration is `PT0S`.
- **Location limit.** A slide id longer than 255 characters (SCORM 1.2) or 1000 characters (SCORM 2004) is not written to `cmi.core.lesson_location` / `cmi.location`; the bridge logs a length warning and keeps playing.
- **Suspend limit.** Data between 4096 and 64000 characters is written under SCORM 2004 and still refused with a warning under SCORM 1.2.
- **No sequencing, no mastery score.** CourseCraft packages are single-SCO without `imsss:sequencing`. The manifest carries no `adlcp:masteryscore`, because CourseCraft decides pass or fail and reports `success_status` itself; an LMS-side passing score could override it.

## Interactions

Every graded question answer is also reported as one `cmi.interactions.n` record, so LMS quiz reports show what the learner chose. The runtime keeps the last submitted answer in `PlayerState.last_response`; it is captured by `grade` only when an answer is actually graded, before any sequence reshuffle or reset. It is runtime-only and never encoded in suspend data. The effect stream is unchanged: `question_answered` carries the same fields as before.

| Question | Interaction type | Correct answer |
|---|---|---|
| True/false | `true-false` | the correct choice as a boolean: the choice with id `true` maps to true, otherwise the first choice is true |
| Multiple choice | `choice` | one entry for each correct choice |
| Multiple response | `choice` | one entry holding all correct choice ids |
| Fill-in | `fill-in` | one entry per `accepted` value |
| Numeric | `numeric` | one entry per accepted answer with a pattern: `value[:]value` for `equal_to` (an exact answer is a collapsed range, never a bare number), `low[:]high` for `between`, `value[:]` for `greater_than` / `greater_than_or_equal`, `[:]value` for `less_than` / `less_than_or_equal`; `not_equal_to` has no single range pattern and writes none. SCORM 2004 allows only one numeric correct response, so it writes the first pattern only (a second is refused with error 351); a SCORM 1.2 pattern is a plain decimal with no range syntax, so SCORM 1.2 writes only exact answers (`42` for `42[:]42`, up to five) and leaves ranges out; xAPI writes them all. Pattern bounds are inclusive in SCORM 2004 and xAPI, so the strict and inclusive comparisons share a pattern. The learner response is the parsed number in plain decimal notation (a decimal comma becomes a point), or the trimmed entry when it is not a number |
| Word bank | `fill-in` | one entry holding the correct words in blank order, one item per blank, joined with the standard's separator (`,` in SCORM 1.2, `[,]` in SCORM 2004 and xAPI). The items are the words themselves, verbatim: a word used in two blanks appears twice, and multi-word phrases and non-ASCII words are reported as written (each item is text, cut to 250 characters in SCORM 2004 and xAPI, with control characters dropped and literal `[,]`/`[.]` escaped; in SCORM 1.2 a comma inside a word becomes a space so it cannot read as a blank boundary). No `{case_matters=true}` prefix is added: the words are picked from the bank, and only a fill-in question's own case rule is reported. In SCORM 2004 and xAPI the pattern and the learner response carry at most the first 10 blanks (the fill-in array maximum); SCORM 1.2 joins every blank and the usual 255-character cut applies. The learner response is the chosen words in blank order the same way |
| Sequence | `sequencing` | one entry, the choice ids in authored order |
| Matching | `matching` | one entry, each pair id matched to itself |
| Hotspot | `choice` | with one marker, one entry per correct region; with more markers, one entry holding all correct region ids |
| Drag-and-drop | `matching` | one entry, each drag item to its authored target |
| Likert | `likert` | no correct answer |
| Short answer | `fill-in` | no correct answer |
| Essay | `fill-in` | no correct answer |
| Freeform | `other` (SCORM 2004 / xAPI), `performance` (SCORM 1.2) | one entry `correct` |

The record's id is the sanitized slide id plus `_a` and the attempt number (`s-q-mc_a1`, then `s-q-mc_a2`). The description is the question prompt. Weighting is the question's `points`.

**Readable answers.** In learner and correct responses, the choices of multiple choice, multiple response, sequence and Likert questions, and the two sides of matching pairs, are named by their text instead of their id: accented Latin letters lose their accent, every run of other characters outside `[A-Za-z0-9]` becomes one `_`, leading and trailing `_` are dropped, and at most 64 characters are kept (`Saldo positivo, ma in calo…` → `Saldo_positivo_ma_in_calo…`). A choice whose text gives an empty name, or the same name as another choice of the question, keeps its id. A whole response whose names would take more than 250 characters (counting `[,]` / `[.]` separators) keeps its ids. True/false, fill-in, numeric, word bank, hotspot and drag-and-drop responses are unchanged (a word bank response already carries the words themselves). xAPI `answered` statements use the same names. The record's objective is the course title named the same way.

| Element | SCORM 1.2 | SCORM 2004 |
|---|---|---|
| Count | `cmi.interactions._count` | `cmi.interactions._count` |
| Id, written first | `.id` | `.id` |
| Type, written second | `.type` | `.type` |
| Description | not written | `.description`, prompt cut to 250 characters |
| Weighting | `.weighting` (question's maximum points) | `.weighting` (question's maximum points) |
| Correct | `.correct_responses.m.pattern` | `.correct_responses.m.pattern` |
| Learner | `.student_response` | `.learner_response` |
| Result | `.result` = `correct` or `wrong` | `.result` = `correct` or `incorrect` |
| Objective | `.objectives.0.id` (the course title, named as above; not written when empty) | `.objectives.0.id` |
| Latency | `.latency`, `HHHH:MM:SS.SS` from entering the slide to the answer | `.latency`, ISO 8601 duration (`PT7.25S`) |
| Time | `.time`, local time of day `HH:MM:SS` | `.timestamp`, local `YYYY-MM-DDThh:mm:ss+hh:mm` |

Interaction types are `true-false`, `choice`, `fill-in`, `numeric`, `matching`, `sequencing`, `likert` and `other` (SCORM 2004 / xAPI) or `performance` (SCORM 1.2). `numeric` is `numeric` in SCORM 1.2 and xAPI too; a SCORM 1.2 numeric pattern is a plain decimal, so only exact answers are written there. A survey question (Likert, short answer or essay) has no correct answer and no correct responses are written for it; its result is `neutral` in both standards. Free-text answers are reported up to 250 characters. In xAPI, an `answered` statement for a survey omits `success` from its result; graded questions keep it.

| Response | SCORM 1.2 | SCORM 2004 |
|---|---|---|
| Boolean | `t`, `f` | `true`, `false` |
| Ids | `a,b` | `a[,]b` |
| Pairs | `a.b,c.d` | `a[.]b[,]c[.]d` |
| Text | the text | the text; a correct pattern adds `{case_matters=true}` only when the question is case-sensitive |

- **Indexing.** The bridge reads `cmi.interactions._count` once at start. A non-negative integer is the next index, and each record increments it, so a resumed session appends. If the value does not parse, the bridge emits one warning and writes no interactions for the session; scoring continues normally.
- **Timing.** The bridge notes the session time of each `slide_entered`; latency is the session time of `question_answered` minus that, and is not written before a slide has been entered in this session (a resumed slide). The host sets the learner's wall clock and UTC offset (`set_clock`, the browser clock in the published player) before handing over an input's effects; without it the time element is not written.
- **Writing.** A record is written on `question_answered` inside the existing effect loop and persisted by the session's usual commit or finish. A refused write becomes a warning, never a crash.
- **Sanitizing.** Ids in ids and pairs keep only `[A-Za-z0-9_]`; anything else becomes `_`. SCORM allows `-` and `:` there, but Moodle's SCORM 2004 runtime drops a response that has them. Interaction ids keep `[A-Za-z0-9_:-]`. Text drops control characters and, under SCORM 2004, replaces literal `[,]` and `[.]` with `,` and `.`. Word bank words are sanitized as text item by item (never as ids, and never deduplicated), with a comma inside a word becoming a space in SCORM 1.2 where the comma is the blank separator. The cut always lands on a character boundary.
- **Limits.** SCORM 1.2 values are cut to 255 characters; SCORM 2004 text is cut to 250. Correct patterns are capped at 5 for fill-in, matching and sequencing, at 1 for numeric in SCORM 2004 (5 exact values in SCORM 1.2), and at 10 for choice and true-false. A SCORM 2004 or xAPI fill-in pattern and learner response carry at most 10 `[,]`-joined items. An empty id list writes an empty string.

## xAPI and cmi5

A package states its flavor in `coursecraft-package.json`: `{"standard":"cmi5"}` or `{"standard":"xapi"}`. cmi5 packages carry `cmi5.xml`; xAPI packages carry `tincan.xml`. Neither has an `imsmanifest.xml`. The same player runs every standard; `coursecraft-lms` translates effects into statements and never blocks play for the network.

### Launch parameters

The player reads its URL query string (with or without `?`) and percent-decodes it, treating `+` as a space. A query over 16 KiB is refused. Bad escapes stay literal, invalid UTF-8 is replaced, and the parser never panics.

| Field | cmi5 | xAPI | Rule |
|---|---|---|---|
| `endpoint` | `endpoint` | `endpoint` | Required, `http://` or `https://`, stored with exactly one trailing `/` |
| `actor` | `actor` | `actor` | Required JSON object; an old Tin Can array-valued property keeps its first element |
| `registration` | `registration` | `registration` | Required for cmi5, optional for xAPI |
| `activity` | `activityId` | `activity_id` | Required for cmi5; xAPI falls back to the package activity id |
| `fetch` | `fetch` | — | Required for cmi5, `http://` or `https://` |
| `auth` | — | `auth` | Required for xAPI; the full `Authorization` header value |

Debug output and warnings never print `auth`, the token or the fetch URL. A launch error names the parameter, never its value.

### Statements

Every statement has an `id`, `timestamp`, the launch actor, a verb with an `en-US` display, and the course activity as `object` with type `http://adlnet.gov/expapi/activities/course`.

| Verb | Sent when | Result |
|---|---|---|
| `initialized` | Handshake reaches the start | none |
| `answered` | `question_answered` | `success`, `response`, `score` when points > 0, attempt extension |
| `completed` | `completion` of completed/passed/failed, or after a pass/fail | `{completion:true,duration}` |
| `passed` | `score` resolves to a pass | `{success:true,score:{scaled},duration}` |
| `failed` | `score` resolves to a fail | `{success:false,score:{scaled},duration}` |
| `terminated` | Finish, once | `{duration}` |

Verb ids are `http://adlnet.gov/expapi/verbs/{initialized,answered,completed,passed,failed,terminated}`. Durations are the ISO 8601 session time (`PT1H2M3.45S`). `scaled` is `percent / 100`.

**cmi5 context.** Each context starts as a copy of the `LMS.LaunchData` `contextTemplate`; template values are never overwritten. `registration` is set. Template `contextActivities.grouping` and `extensions` — including the session id extension `https://w3id.org/xapi/cmi5/context/extensions/sessionid` — are kept exactly.

- `initialized`, `completed`, `passed`, `failed` and `terminated` add `https://w3id.org/xapi/cmi5/context/categories/cmi5` to `contextActivities.category`, keeping existing entries.
- `completed`, `passed` and `failed` also add `https://w3id.org/xapi/cmi5/context/categories/moveon`. `initialized` and `terminated` never have it.
- `answered` keeps the template and session id but has no cmi5 or moveon category.
- `passed` and `failed` add `https://w3id.org/xapi/cmi5/context/extensions/masteryscore` when a mastery score is set. No other verb has that extension.

**Plain xAPI context.** No categories and no extensions. `registration` is written only when the launch supplied one.

**`answered`.** The object id is `{activity id}/questions/{question_id}`, stable across attempts, with type `http://adlnet.gov/expapi/activities/cmi.interaction`. Its definition holds `interactionType`, `description`, and `correctResponsesPattern`. The result is `success` and `response`, with `score.raw` (points earned), `score.min` 0 and `score.max` (question's maximum points) when points > 0, plus `extensions` `urn:coursecraft:xapi:attempt`. Responses use the SCORM 2004 / xAPI vocabulary: `[,]` between ids, `[.]` between pair members, `true`/`false`, and `{case_matters=true}` on a case-sensitive correct text pattern.

### Handshake

1. cmi5 only: POST the `fetch` URL once, with no auth header. A 200 whose JSON has a string `auth-token` gives `Authorization: Basic {token}`. Anything else — a 200 with `error-code`, another status, bad JSON or a network error — produces one warning, turns reporting off for the session, and plans `Fresh`.
2. cmi5 only: GET state `LMS.LaunchData`. Read `contextTemplate`, `launchMode` (default `Normal`), `masteryScore` (a number in 0..=1, otherwise ignored with a warning) and `returnURL` (only `http://` or `https://`, otherwise ignored with a warning). A failure produces one warning and the defaults. This document is never written.
3. Enqueue `initialized`. It is always first.
4. GET state `coursecraft.progress`. A 404 means fresh. A decodable `suspend` gives `Resume`; bad data gives `Fresh` with a warning. The saved `completed` and `passed` flags are restored either way.
5. Return the plan exactly once.

The plan is returned within `HANDSHAKE_TIMEOUT_MS` (8000) of the first tick. Past that, play starts `Fresh` with one warning, reporting stops, and late responses are ignored. When reporting is off, nothing more is sent.

### Lost reporting

When a launch attempted reporting and it is now off — a failed cmi5 fetch, a handshake timeout, or 401/403 mid-session — the bridge answers `reporting_lost()` true, and the web player shows the notice banner (see Player chrome) for the rest of the session: the translated `reportingLost` text with a dismiss button (`dismissNotice`). It is first in the keyboard focus order and in the access tree, and its text is announced once through the live region when it appears. Browse and Review keep reporting on, so they never show it; a launch with no parameters has no bridge at all, and SCORM never does this.

### Repeat rules

Enforced by the bridge in every flavor:

- `completed`: at most once per registration, using the saved flag.
- `passed`: at most once per registration, using the saved flag.
- `failed`: never after a pass, saved or in this session; at most one of `passed` or `failed` per session.
- Nothing after `terminated`, and `terminated` is sent at most once and is always last.

A score with status `Passed` or `Failed` gives one statement. With a cmi5 mastery score it passes when `scaled >= mastery`; without one, the status decides. A score with status `Completed` (a course with no quiz) gives neither, even when the LMS supplies a mastery score. A pass or fail is always followed by the completed rule, so the LRS sees the same "completed plus passed or failed" shape as the SCORM 2004 bridge.

### Browse and Review

A cmi5 `launchMode` other than `Normal` is Browse/Review: only `initialized` and `terminated` are sent. There are no `answered`, `completed`, `passed` or `failed` statements and no progress writes.

### Sending and retry

- Statements keep their order. At most one POST is in flight and one POST carries up to 50 statements as a JSON array. Statement ids come from `new_uuid` once, so a retry reuses them.
- 2xx and 409 count as sent. Any other 4xx except 401 and 403 drops that batch with a warning. 401 or 403 gives one warning and turns reporting off.
- 5xx or a network error (status 0) keeps the batch and retries after 1, 2, 4, 8, 16 then 30 seconds.
- The queue holds at most 1000 statements. Past that, the oldest statement except `initialized` is dropped with one warning.
- Every request carries `X-Experience-API-Version: 1.0.3` and `Authorization`; a request with a body also carries `Content-Type: application/json`.

### Progress document

Saved progress lives in state `coursecraft.progress` for the launch activity and registration. Its URL is `{endpoint}activities/state?stateId=...&activityId=...&agent=...&registration=...`, percent-encoded, with `registration` omitted when absent.

```json
{"suspend":"cc1:...","completed":false,"passed":false}
```

The document is PUT when dirty, at most once every 5000 ms, with at most one PUT in flight. A failed PUT stays dirty and is retried in a later window. Every PUT carries a concurrency header, which xAPI 2.0 requires and LRSs such as lrsql enforce (409 without one): `If-None-Match: *` while the document is known to be absent (the start-up GET answered 404), `If-Match: *` once it is known to exist (the GET answered 200, or a PUT succeeded). A 409 means the document exists; a 412 flips the guess. Before anything is known (the GET failed), the PUT has no header. `question_answered`, `slide_entered`, state changes, variable changes and the completed/passed flags mark it dirty.

### Finish

`terminated` is enqueued last if the handshake reached it. Everything still unacknowledged — including anything in flight — is sent at once as POST requests with `keepalive: true`, split so each body stays under 60 000 bytes. A dirty progress document is PUT with `keepalive: true` when the player state is available. Responses after this are ignored, and a second finish does nothing. If the handshake never finished, finish sends nothing beyond warnings already made.

### Host behaviour

The web player reads `coursecraft-package.json`. SCORM packages use the SCORM bridge unchanged. For cmi5 or xAPI, the player reads `window.location.search` and parses the launch parameters. A launch that fails logs one error (naming the parameter but never its value), logs the standalone line, and plays with no reporting.

While the handshake runs, the player shows the same "Loading course" screen as the asset loader and ticks the bridge every frame. The plan must arrive within `HANDSHAKE_TIMEOUT_MS` (8000) of the first tick. A `Resume` plan calls `Player::resume`, falling back to a fresh player with one warning; a `Fresh` plan calls `Player::new`. The session start timestamp is taken when the plan arrives, so time spent connecting is never counted as session time. Only then is `Input::Start` sent.

During play the bridge is ticked once per frame and after every input, and its warnings go to the console. The page registers `pagehide` and `beforeunload` once when play begins; either event finishes the session with the last player state and the elapsed session time, so a closed or navigated-away page still sends `terminated` and its final progress.

On `Effect::Exit`, after the effects are forwarded, a `returnURL` from `LMS.LaunchData` navigates the window to that URL. Without one, the player keeps its normal end-of-course behaviour.

### External LRS alongside LMS

SCORM 1.2, SCORM 2004, and Web packages may optionally carry `editor.last_publish.external_lrs` (`ExternalLrsSettings`) to send xAPI statements to a secondary external LRS alongside primary LMS (or standalone Web) playback. cmi5 and xAPI packages omit external LRS settings and never start an external LRS bridge.

When `external_lrs.is_active_and_valid()` is true, the web player starts `ExternalLrsBridge` in statements-only mode:

- **No State API or handshake:** no `LMS.LaunchData` or `coursecraft.progress` GET/PUT requests are sent, and no cmi5 `fetch` handshake runs. The bridge starts ready immediately.
- **Auth:** every request uses `Authorization: Basic <base64(key:secret)>` and `X-Experience-API-Version: 1.0.3`, posting to `{endpoint}statements`.
- **Statements sent:** `launched` on session start, `progressed` on each `Effect::SlideEntered` (deduplicated for consecutive same-slide entries, with `contextActivities.parent` referencing the course activity), `answered` on `Effect::QuestionAnswered`, `passed` / `failed` / `completed` on score and completion transitions (once per terminal outcome), and `terminated` on `Effect::Exit` or page close (`keepalive: true`, capped at 60 000 bytes).
- **Non-blocking failure semantics:** the queue is capped at 1000 statements and retried in batches of up to 50 with exponential backoff (`1000`–`30 000` ms) on 5xx or network errors; 401/403 stops external LRS reporting silently for the session, and other 4xx responses drop the rejected batch. An unreachable or failing external LRS never blocks play, never alters or suppresses SCORM/Web reporting, and never triggers the learner `reportingLost` banner.

## LTI

An LTI package states `{"standard":"lti"}` in `coursecraft-package.json`. It has the SCORM 1.2 file set without an `imsmanifest.xml` and no xAPI or SCORM manifest. The player still runs the same runtime and only reports results differently.

The web player posts each report to `../lti/score`, resolved against `index.html` so a tool mounted under a URL prefix still reaches its own server. The launch cookie is sent with the request. A report is JSON `{"percent": 0..100 | null, "status": "passed" | "failed" | "completed" | "incomplete"}`. Within a single input batch, the highest-rank status (`incomplete < failed < completed < passed`) wins while preserving any `score` effect's `percent` (so `[Score(40, Failed), Completion(Completed)]` emits `{"percent": 40, "status": "completed"}`). A `completion` effect with no score in the same input gives `percent: null` (unless upgrading a previously recorded `failed` score to `completed`, which keeps that score's `percent`), and the server then omits `scoreGiven` and sends only the progress fields. Across inputs, status is monotonic: `completed` never downgrades to `failed` or `incomplete`, `completed` upgrades to `passed` with a passing score, and `passed` only updates on a strictly higher passing score. Only the latest unsent report is kept, and an identical report already sent is ignored.

A `204` means sent. Any other status, or a network error, is retried once (when a newer report is already waiting, it replaces the failed one and the failed one is not retried); a second failure stops reporting for the session and shows the lost-reporting notice banner (the same `reportingLost` chrome as an xAPI launch). LTI 1.3 has no suspend data: nothing is written to `cmi` or an LRS, and a relaunch starts the course fresh.

The launch redirect carries the learner's name as `?name=…` when the platform supplied one. The player reads it from `window.location.search` and sets `HostInfo.learner_name`, so `Learner.Name` works without a SCORM or xAPI launch. The desktop player ignores the marker, as it does for the other standards.
