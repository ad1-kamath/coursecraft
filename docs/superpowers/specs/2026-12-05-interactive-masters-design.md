# Interactive slide masters: design

Date: 2026-12-05. Status: approved approach (A), design awaiting approval.

## Intent

A Storyline slide master (and each of its layouts) can hold triggers and interactive objects:
Back/Next buttons, objects with states, a "when the timeline starts, set variable `Title`"
trigger. In the published course they behave as if they were on every slide made from that
layout. Authors expect to edit them **once, on the master**.

Today CourseCraft forbids play-time behaviour on a master, so the `.story` importer copies the
master's triggers and its interactive objects onto every slide. The course plays correctly, but
the author has to edit N copies, and a change on the master never reaches the slides.

The goal: masters carry triggers and interactive objects, the runtime runs them on every slide
that uses the master, the editor edits them in Master view, and the importer keeps them on the
master.

"Variables on the master" means triggers on the master that read and write course variables.
Variables stay course-level, as in Storyline.

## Goals

- A master may hold triggers (any event and action a slide's base layer allows), objects with
  states, interactive groups, clickable objects (buttons, input objects, objects with click
  triggers), and audio, video and Lottie objects.
- At play time each slide using a master behaves as if the master's objects, groups and
  triggers were on its base layer: clicks, hover, keyboard focus, states, events
  (`AnimationCompletes`, `MediaEnds`, …), conditions and variable changes all work.
- Master state is per slide: entering a slide starts the master's objects in their initial
  states, like Storyline's per-slide instances. Revisit and resume follow the slide's own rules.
- Master triggers run **before** the slide's own triggers for the same event (the order the
  importer uses today).
- Editor: the Triggers and States panels work in Master view. Master triggers may target only
  the master's own objects, course variables, navigation and player actions.
- `.story` import: master and layout triggers, and objects that play, stay on the CourseCraft
  master made for the layout. Nothing is copied per slide any more.

## Non-goals

- Layers, questions and `draw` on a master stay forbidden.
- A master trigger never targets an object of a slide (in Storyline it can't either).
- No change to publishing formats, XLIFF unit ids or the `.ccraft` container.

## Anti-goals

- A course with no master triggers and no interactive master objects must play, simulate and
  publish byte-identically to today.
- No host may be able to build a player that skips master resolution. If one could, master
  triggers would silently not run in that host.

## Approach

### Considered

- **A. Resolve masters into each slide before play (chosen).** One function in
  `coursecraft-course` produces a playable course in which every scene slide and bank slide that
  names a master carries the master's objects (under its own base objects), groups and triggers
  (before its own). `coursecraft-logic` and the renderer then run unchanged code: clicks, states,
  focus, events and suspend already work for base-layer objects. Low risk, one place to test.
- **B. Master as a third trigger owner in the runtime**, next to the base layer and layers. Every
  object and trigger lookup, hit test, focus order, state and suspend path learns about the
  master. Same behaviour as A, but it touches dozens of call sites in logic and render. Rejected
  for regression risk with no user-visible gain.

### Resolution (`Course::resolve_masters`)

- Input: an authored course. Output: a course for play (`Cow`, borrowed when no slide's master
  has triggers, objects that need play, or groups that need play, so courses without them pay
  nothing and stay identical).
- For each scene and bank slide naming an existing master:
  - the master's objects are inserted at the bottom of the slide's base objects (after a
    full-slide background object if the slide has one, as `place_on_slide` does today);
  - the master's groups are appended to the slide's groups;
  - the master's triggers are inserted before the slide's own triggers;
  - the slide records how many leading base objects came from the master (a field skipped by
    serde, e.g. `#[serde(skip)] master_objects: Range<usize>` or a set of ids; builder's call),
    so the renderer keeps today's master drawing rules for them: drawn even under a
    `hide_base_objects` layer.
- In the resolved course each master keeps its background but loses its objects, groups and
  triggers, so the renderer's master path draws nothing twice. The slide keeps naming its master
  so the background fallback still works.
- Ids: a master object, group or trigger-owned id colliding with an object, layer or group id of
  a slide that uses the master is a **validation error**, so resolution never sees a collision.
  Engine commands that add or rename objects on a master or a slide refuse a colliding id. The
  importer already generates unique ids per course; it must keep master and slide ids apart.
- Master animation semantics are unchanged: master objects play on the slide's base timeline
  from time 0, which is exactly what base objects do. `revisit: resume` follows the base clock.

### Where resolution runs

Every `Player` must play a resolved course. Builder's call between:

1. `Player` owns a `Cow<'c, Course>` and resolves in its constructors (its slide list moves from
   `&'c Slide` to indices, which `PlayRef` already models), or
2. a single constructor path that takes the authored course, resolves it, and is the only public
   way to build a `Player`.

Either way the anti-goal holds: there is no public path to a `Player` on an unresolved course.
`simulate`, the editor preview, the published player and the CLI all inherit it.

### Validation

- Allowed on a master now: triggers, object states, interactive groups, audio, video, Lottie.
- Still errors: layers, question, `draw`.
- Master triggers are validated as base-layer triggers of a slide whose objects are the master's
  objects only. A target naming no master object is an error, as on a slide.
- New error: an id clash between a master and any slide (scene or bank) that uses it.
- Variable references (`%Name%`) and unknown-variable warnings apply to master triggers as to
  slide triggers.

### Editor

- Master view enables the Triggers and States panels (today they show
  "Slide masters have no triggers." and are hidden). Trigger target pickers list the master's
  objects. Layer-related actions are not offered on a master.
- Every edit is an engine command (`trigger.*`, `state.*` already take a slide id; masters are
  found by `Course::slide_mut`). Commands refuse what validation forbids.
- `docs/ui/` status tables (`contextual-tabs.md` or `ribbon.md`, `feature-parity.md` and its
  summary counts) are updated in the same change.

### Importer (`coursecraft-story`)

- `masters.rs`: stop partitioning objects into `per_slide`; every object stays on the master,
  interactive groups included. Master and layout triggers (`own_triggers`) are converted onto the
  CourseCraft master for that layout, master's first, then the layout's.
- `slides.rs`: stop splicing inherited triggers into each slide. `place_on_slide` only sets
  `slide.master`.
- A layout used by slides that need different masters today (none known) is out of scope.
- The import report no longer mentions per-slide copies.
- Tests: the `Introduzione_IA_v1.story` shapes that matter (a master `OnStart` → `adjustVar` with
  a condition; a layout `OnStart` → motion path; layout Back/Next buttons) are covered with small
  synthetic fixtures, and simulating a converted course gives the same effects as before the
  change.

### Spec updates (same change)

- `docs/spec/triggers.md` § Slide masters and § Model: owners become base layer, layer, and the
  slide's master (resolved into the base layer); ordering; per-slide master state.
- `docs/spec/course-model.md` § Slide masters and templates: what a master may hold, the id rule.
- `docs/formats/story/` notes on masters.

## Constraints

- Golden rules: no panics, all editing through engine commands, play-time behaviour only in
  `coursecraft-logic` (resolution is a pure model transform in `coursecraft-course`, L0),
  layering (`cargo xtask layers`), wasm stays green.
- Work happens on branch `feat/interactive-masters` in its own worktree; other agents work on
  `main` and other worktrees.
- `cargo xtask ci` passes before every commit.

## Left to the builder

- How the resolved slide marks master objects (range vs. id set).
- Which of the two "where resolution runs" options; pick the one with fewer call sites changed.
- Exact names of new validation messages and engine refusals.

## Calls made while writing (check these)

- A visible `prevent_base_clicks` layer blocks master objects, as it blocks base objects today.
- A slide's Triggers panel does not list its master's triggers; they are edited in Master view.
- Courses already imported keep their per-slide copies; re-importing the `.story` gives the new
  shape. No migration of saved `.ccraft` files.
- Refined in the plan: only master objects that *play* (states, media, buttons, inputs,
  interactive groups, objects master triggers name) move to the slide's base layer, so they
  follow base-layer rules (`hide_base_objects`, `prevent_base_clicks`), as imported courses do
  today. Static master objects stay on the master and draw as before. No marker field is added.
- Refined in the plan: hosts call `Course::for_play()`; `Player` refuses an unresolved course.
