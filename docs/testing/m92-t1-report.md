# M92 T1 Report: Ribbon Volume Split Buttons

## Summary of Changes

- **Ribbon spec (`crates/ui-egui/src/ribbon/spec.rs`):**
  - Added `ContextOp::MediaVolume` and `UiMenu::MediaVolume`.
  - Replaced `NotYet(WIRING_MEDIA)` on `video_opt.volume` (`Video Tools › Video Options › Volume`) and `audio_opt.volume` (`Audio Tools › Audio Options › Audio Volume`) with `helped(split(...), ...)` using `LargeSplit`, `ctx(ContextOp::MediaVolume)`, and `Menu::Ui(UiMenu::MediaVolume)`.
- **Ribbon state, icon, and menu dispatch (`crates/ui-egui/src/ribbon/mod.rs`):**
  - Added `RibbonState::last_media_volume: HashMap<(String, String), f32>` to remember the last non-zero volume per `(slide_id, object_id)`.
  - Added `item_icon(editor, item)` and used it in `control()` so `ContextOp::MediaVolume` renders `Icon::SpeakerSlash` (`<= 0.0` or non-finite), `Icon::SpeakerLow` (`<= 0.5`), or `Icon::SpeakerHigh` (`> 0.5`).
  - Routed `Menu::Ui(UiMenu::MediaVolume)` to `contextual::media_volume_menu(editor, ui)`.
- **Contextual availability, mute toggle, and menu (`crates/ui-egui/src/ribbon/contextual.rs`):**
  - Added `media_volume_available` in `available(editor, ContextOp::MediaVolume)`: requires one selected `Video` or `Audio` object, rejects Edit-State Mode (`STATE`), and rejects locked objects (`LOCKED_TOOLTIP`).
  - Added `toggle_media_mute` on main button click: saves current non-zero finite volume and sets `0.0`, or restores the remembered volume (falling back to `1.0`) via `object.set_media` as one undo step.
  - Added `media_volume_menu`: lists `0% (Muted)`, `25%`, `50%`, `75%`, and `100%` (with `"✓"` on the matching level), dispatches `object.set_media {volume}` as one undo step, and ends with `Video options…` / `Audio options…` opening `Panel::Media` at `Section::MediaVideo` / `Section::MediaAudio`.
- **Docs & Changelog:**
  - Updated `docs/ui/contextual-tabs.md` (`Volume` and `Audio Volume` marked `✅ wired`).
  - Updated `docs/ui/feature-parity.md` (Media row notes `Video Tools › Volume split button`).
  - Added an entry under `## Unreleased` › `**Editor**` in `CHANGELOG.md`.

## Tests Added (`crates/ui-egui/src/ribbon/contextual_tests.rs`)

- `m92_t1_volume_menu_levels_set_volume_and_undo_in_one_step`: verifies all 5 presets (`0% (Muted)` through `100%`) and the `Audio options…` / `Video options…` Media panel shortcut on both Audio and Video objects, with single-step undo/redo.
- `m92_t1_volume_split_main_toggles_mute_and_restores_previous_volume`: verifies main click mute/restore (0.75 ↔ 0.0), fallback to 1.0 when starting muted with no history, and dynamic speaker icon transitions (`SpeakerHigh`, `SpeakerLow`, `SpeakerSlash`).
- `m92_t1_volume_disabled_when_locked_or_edit_state`: verifies `contextual::available(..., ContextOp::MediaVolume)` returns `Err(LOCKED_TOOLTIP)` when locked and `Err(STATE)` in Edit-State Mode.

## Clean-Room & Patent Watch Check

Checked the patent watch list in `docs/contributing.md` (SCORM data, automatic course from documents, screen recording/simulation, learner classification/adaptive content, video codecs). T1 only wires editor ribbon volume UI controls to `object.set_media`; no conflicts.

## Verification Results

- `cargo fmt`: passed (exit 0).
- `cargo clippy -p coursecraft-ui-egui --all-targets -j 4 -- -D warnings`: passed (0 warnings, 0 errors).
- `cargo test -p coursecraft-ui-egui -j 4`: passed (`2574 passed; 0 failed; 15 ignored` unit tests; `5 passed; 0 failed` in `tests/neon_bughunt_tests.rs`).
