# M97: Dialog layers and slider handle size (tutorial gap report)

Source: the tutorial gap report (2026-12-15), built from clean-room behaviour notes of a public
beginner tutorial series about a commercial authoring tool that new CourseCraft users follow.
Two gaps: a layer cannot be shown as a modal dialog, and a slider's handle size cannot be set.

Clean-room: match behaviour only, never another product's look, layout, icons or coined names.
Our UI names come from `docs/ui/`; "dialog" is a generic term. Accessibility follows public
specs: WAI-ARIA (`role="dialog"`, `aria-modal`, `aria-labelledby`, `aria-describedby`) and the
WAI-ARIA Authoring Practices dialog pattern (focus moves in, Tab stays inside, Esc closes, focus
returns). The patent watch list has nothing on layers or sliders.

Implementer: DeepSeek V4.1 Flash Fast through OpenCode (owner's choice, to see its speed); Neon
(agy) writes the briefs and reviews. Worktree `target/wt-m97`, branch `m97` from `main`, own
build folder (runs alongside M93). Claude verifies, merges into `main` and pushes. No release or
tag without the owner. Usual rules: model first with defaults (old courses unchanged), runtime
only in `coursecraft-logic` / drawing in `coursecraft-render` with `docs/spec/triggers.md` and
`docs/spec/course-model.md` updated in the same commit, every edit an engine command with one
undo step, `docs/ui/` status tables and `feature-parity.md` counts updated, `tl!` for every
string, reachable at 1280×720 / 1366×768 / 1536×864, never crash, never break wasm, CHANGELOG
`## Unreleased` lines, `cargo xtask ci` green after every step. Do not touch the States panel
(`crates/ui-egui/src/states.rs`): M93 is changing it in parallel.

## T1 Dialog layers

1. **Model:** on `Layer`, `presentation: standard | dialog` (default `standard`, omitted when
   default) and, for dialog, optional `dialog_label: Option<String>` and
   `dialog_description: Option<String>` (ids of objects on that layer). Validation: ids must
   name objects on the same layer, otherwise a warning and they are ignored (never a crash).
2. **Runtime (learner):** while a dialog layer is visible:
   - Everything outside it is dimmed (a translucent scrim drawn under the layer, above the base
     slide and lower layers; one theme-aware colour, documented) and takes no pointer input,
     like `prevent_base_clicks` but also covering the other visible layers.
   - The player's own controls (prev/next, seek bar, menu, other chrome) are disabled until the
     dialog is hidden; keyboard shortcuts for them are ignored too.
   - The base timeline pauses while it is open (as `pause_base_timeline`) and resumes when it
     closes, unless a trigger changed it meanwhile.
   - Keyboard: focus moves to the first focusable object in the layer (or the layer itself);
     Tab and Shift+Tab stay inside the layer; Esc hides the layer; when it hides, focus returns
     to the object that had it before.
   - Two dialog layers open at once: the top one is the modal one; hiding it hands modality to
     the next dialog layer still open.
   - Lightboxes, timers and other non-pointer triggers keep working as today.
   Document every rule in `docs/spec/triggers.md` (Layers).
3. **Accessibility:** web player: the layer's container gets `role="dialog"`, `aria-modal="true"`,
   `aria-labelledby`/`aria-describedby` pointing at the chosen objects (fallback: the layer name as
   `aria-label`); content outside is `inert`/hidden from assistive tech while open. Desktop
   player: the same through the accessibility tree the player already builds.
4. **Editor:** in Layer settings, a "Show as" choice (Standard layer / Dialog). Choosing Dialog
   turns on and greys out "Prevent clicks on other layers" and "Pause base timeline" (they are
   implied), and enables two pickers, "Dialog title" and "Dialog description", that list the
   layer's text objects. While editing a dialog layer, the canvas dims everything not on it.
5. **CLI/MCP:** reachable like other layer settings (`coursecraft-cli commands` lists it).
6. Tests: model round trip and validation; logic (clicks outside ignored, chrome disabled, base
   timeline pause/resume, Esc hides, focus in/out, two dialogs stacked); render (scrim order);
   web player DOM attributes and `inert`; editor settings and undo; preview and web player agree.

## T2 Slider handle size

1. **Model:** on the slider object, `handle_size: Option<f32>` in slide pixels (default = today's
   size; omitted when default), clamped to a documented range (for example 8–96).
2. Drawing and hit testing use it in the editor, preview, web and desktop players; the track and
   stops keep their layout; a bigger handle is easier to grab on touch screens.
3. Editor: a "Handle size" field in the slider's settings (the existing slider panel), with undo.
4. Tests: round trip, clamp, hit box grows with the size, render parity.

## Report

`docs/testing/m97-report.md`: what changed per task, tests added, timings, anything left open.
CHANGELOG `## Unreleased`: one line per user-visible change.
