# M92 T4 Report: Per-Video Player Controls (`None`, `On hover`, `Always`)

**Milestone:** M92 (release 0.13.0)  
**Task:** T4 — `controls: VideoControls` (`none`, `on_hover`, `always`) across model, runtime/spec, engine, render/focus/access, media driver/playback, web DOM overlay, preview, and editor UI

## Summary of Changes

### Model & Chrome Strings (`coursecraft-course`)
- Added `VideoControls` (`None` default, `OnHover`, `Always`) and `controls: VideoControls` (`skip_serializing_if = "VideoControls::is_none"`) on `ObjectKind::Video` in `crates/course/src/model/objects.rs`, with `docs/spec/course-model.md` updated.
- Added player chrome strings (`videoPlay`, `videoPosition`, etc.) in `crates/course/src/model/types.rs` (`CHROME_STRINGS`).

### Runtime & Spec (`coursecraft-logic`)
- Implemented per-video control bar playback, seek clamping (with trim and cue handling), mute toggle, and single-fire `media_ends` semantics in `crates/logic/src/lib.rs` and `crates/logic/src/run/mod.rs`, with `docs/spec/triggers.md` updated.

### Engine (`coursecraft-engine`)
- Extended `object.set_media` in `crates/engine/src/commands/object.rs` and `REGISTRY` in `crates/engine/src/commands/mod.rs` to accept `controls` (`"none"`, `"on_hover"`, `"always"`) on `ObjectKind::Video` with single-step undo, and updated `docs/cli.md`.

### Render, Focus, Access & Media Playback (`coursecraft-render`, `coursecraft-playback`, `apps/coursecraft-player`, `preview.rs`)
- Implemented shared video control bar layout, visibility (`None`, `OnHover`, `Always`), pointer hit-testing, focus order (`FocusTarget`, `FocusManager`), accessibility tree (`AccessTree`, `AccessNode`), and compose/paint in `crates/render/src/compose.rs`, `crates/render/src/paint/mod.rs`, `crates/render/src/view.rs`, `crates/render/src/focus.rs`, `crates/render/src/access.rs`, and `crates/render/src/media_driver.rs`.
- Added web DOM overlay controls above `<video>` (`z-index: 10`) and accessibility mirror in `apps/coursecraft-player/src/`, and verified editor preview parity in `crates/ui-egui/src/preview.rs`.

### Editor UI & Docs (`coursecraft-ui-egui`, `docs/ui/`, `CHANGELOG.md`)
- Added `video_controls_label`, `video_controls_param`, and `show_video_controls_row` in `crates/ui-egui/src/properties/media.rs`.
- Replaced the disabled `"Player controls"` checkbox in `crates/ui-egui/src/media_panel.rs` (`show_video_section`) with `show_video_controls_row` gated by `gated_locked_or_state` (disabled when locked or in Edit-State Mode).
- Added `show_video_controls_row` to the Format inspector's `ObjectKind::Video` section in `crates/ui-egui/src/properties/mod.rs`.
- Wired `Video Tools › Video Options › Video Controls` (`ContextOp::VideoControls`, `UiMenu::VideoControls`, `video_opt.controls`) in `crates/ui-egui/src/ribbon/spec.rs`, `crates/ui-egui/src/ribbon/contextual.rs` (`video_controls_available`, `video_controls_menu`), and `crates/ui-egui/src/ribbon/mod.rs`.
- Updated `docs/ui/contextual-tabs.md`, `docs/ui/panels.md`, `docs/ui/feature-parity.md` (with recounted Summary table totals), and `CHANGELOG.md` (`## Unreleased` › `**Editor**`).

## Tests Added
- `coursecraft-course`:
  - `crates/course/src/m85_video_window_tests.rs`: `m92_t4_video_controls_model_round_trip_and_default_omission`
- `coursecraft-logic`:
  - `crates/logic/src/m92_video_controls_tests.rs`: `m92_t4_video_play_pause_matches_click_and_resumes_held_cue`, `m92_t4_video_seek_trimmed_clamps_handles_cues_and_never_moves_slide`, `m92_t4_video_seek_to_end_fires_media_ends_exactly_once`, `m92_t4_video_toggle_mute_emits_effect_and_resets_on_slide_change`, `m92_t4_video_play_from_timeline_hold_releases_pending_trim_seek`, `m92_t4_video_play_while_player_paused_preserves_seeked_trim_position`, `m92_t4_video_window_reopen_rearms_seek_to_end_media_ends`, `m92_t4_video_natural_end_suppresses_duplicate_seek_to_end_until_replayed`
- `coursecraft-engine`:
  - `crates/engine/src/m85_video_window_tests.rs`: `m92_t4_set_media_controls_video_ok_audio_image_err_and_undo`
- `coursecraft-render`:
  - `crates/render/src/m92_video_controls_tests.rs`: `m92_t4_video_bar_hostile_40x30_and_zero_sizes_do_not_panic`, `m92_t4_video_bar_visibility_none_on_hover_and_always`, `m92_t4_video_bar_paint_at_small_and_hostile_scales_does_not_panic`, `m92_t4_media_driver_video_mute_composes_with_volume_fades_and_player_mute`, `m92_t4_focus_order_keyboard_and_access_tree_video_controls`, `m92_t4_video_window_focus_and_access_tree_states`, `m92_t4_slide_view_video_bar_pointer_cover_and_modal_layer`, `m92_t4_authoring_canvas_draws_faint_bar_only_when_always`
- `coursecraft-player`:
  - `apps/coursecraft-player/src/tests.rs`: `m92_t4_video_controls_dom_z_index_css_and_progress_clamping`, `m92_t4_video_controls_dom_hostile_scale_and_degenerate_seek_rects`, `m92_t4_player_video_controls_parity_play_seek_mute_and_dom_mirror`
- `coursecraft-ui-egui`:
  - `crates/ui-egui/src/preview.rs`: `m92_t4_preview_video_controls_agree_with_player`
  - `crates/ui-egui/src/panels_tests.rs`: `m92_t4_media_panel_and_ribbon_video_controls_edit_undo_and_guards`
  - Extended `m91_t3_media_panel_reachable_on_laptop_sizes` in `crates/ui-egui/src/panels_tests.rs` to assert `"Player controls"` is reachable in `Media › Video` at `1280×720`, `1366×768`, and `1536×864`.

## Clean-Room & Patent Watch Check
- Checked the patent watch list in `docs/contributing.md` (SCORM data, screen recording and software simulation, video codecs). Per-video player controls use clean-room CourseCraft UI, runtime, and rendering without introducing any new video codec or screen-recording functionality.

## Verification (Step s10)
- `cargo fmt`: passed (exit 0).
- `cargo clippy -p coursecraft-ui-egui --all-targets -j 4 -- -D warnings`: passed (0 warnings, 0 errors).
- `cargo test -p coursecraft-ui-egui -j 4`: passed (`2580 passed; 0 failed; 15 ignored` unit tests, `5 passed; 0 failed` in `tests/neon_bughunt_tests.rs`, `1 ignored` doctest).
