# M92 T2 Report: Per-Picture Compression

**Milestone:** M92 (release 0.13.0)  
**Task:** T2 — Per-picture `compression: Option<MediaCompression>` and `Media › Picture › Compression` UI

## Summary of Changes

### Model (`coursecraft-course`)
- Added `compression: Option<MediaCompression>` (default `None`, `skip_serializing_if = "Option::is_none"`) to `ObjectKind::Image` in `crates/course/src/model/objects.rs`, matching `Audio` and `Video`.
- Updated `docs/spec/course-model.md`.

### Engine (`coursecraft-engine`)
- Extended `object.set_media` in `crates/engine/src/commands/object.rs` and `REGISTRY` in `crates/engine/src/commands/mod.rs` to accept `"compression"` on `ObjectKind::Image` with single-step undo.
- Updated `docs/cli.md` for the `object.set_media` parameter documentation.

### Publish (`coursecraft-publish`)
- Honoured per-picture `compression` overrides in `crates/publish/src/transcode.rs` (`Usage`, `higher_compression`, `override_beats_course`, `effective_quality`, and `estimate_package`):
  - `Original` copies the picture file untouched.
  - When multiple pictures share the same source file, the highest-quality override wins via `higher_compression`.
  - Package size estimation (`estimate_package`) reflects per-picture overrides.

### Editor UI & Docs (`coursecraft-ui-egui`, `docs/ui/`, `CHANGELOG.md`)
- Scoped the `ComboBox` ID salt in `show_media_compression_row` (`crates/ui-egui/src/properties/media.rs`) with `ui.scope_id().with(("media_compression", slide_id, object_id))` so Format inspector and Media panel popups never collide.
- Replaced the disabled `"Compression"` button in `show_picture_section` (`crates/ui-egui/src/media_panel.rs`) with `show_media_compression_row` wrapped in `gated_locked(ui, obj.locked, ...)`, offering `Course setting` (`None`), `Original`, `High`, `Standard`, and `Light` via `tl!`, dispatching `object.set_media`.
- Updated `docs/ui/panels.md` (Media panel row), `docs/ui/feature-parity.md` (Compression setting row), and `CHANGELOG.md` (`## Unreleased` › `**Editor**`).

## Tests Added
- `coursecraft-course` (`crates/course/src/m85_compression_tests.rs`):
  - `m92_t2_image_compression_round_trip_and_default_omission`
- `coursecraft-engine` (`crates/engine/src/m85_compression_tests.rs`):
  - `m92_t2_set_media_compression_on_image_and_undo`
- `coursecraft-publish` (`crates/publish/src/m85_compression_tests.rs`):
  - `m92_t2_publish_picture_override_vs_course_setting`
  - `m92_t2_shared_picture_highest_compression_wins`
  - `m92_t2_shared_picture_custom_course_ranking`
- `coursecraft-ui-egui` (`crates/ui-egui/src/panels_tests.rs`):
  - `m92_t2_media_panel_picture_compression_edits_and_undoes`
  - Extended `m91_t3_media_panel_reachable_on_laptop_sizes` to assert `"Compression"` is reachable in `Media › Picture` at `1280×720`, `1366×768`, and `1536×864`.

## Clean-Room & Patent Watch Check
- Checked the patent watch list in `docs/contributing.md` (SCORM data, Screen recording / software simulation, Video codecs). Per-picture publish compression does not touch any listed area and uses clean-room CourseCraft UI wording and behaviour.

## Verification (Step s3)
- `cargo fmt`: passed.
- `cargo clippy -p coursecraft-ui-egui --all-targets -j 4 -- -D warnings`: passed (0 warnings, 0 errors).
- `cargo test -p coursecraft-ui-egui -j 4`: passed (`2577 passed; 0 failed; 15 ignored` unit tests, `5 passed; 0 failed` in `tests/neon_bughunt_tests.rs`, `1 ignored` doctest).
