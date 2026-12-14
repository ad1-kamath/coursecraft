# M92 T3 Report: Table Style Options (Total Row, First Column, Last Column, Banded Columns)

**Milestone:** M92 (release 0.13.0)  
**Task:** T3 — `total_row`, `first_column`, `last_column`, and `banded_columns` across model, preset looks, contrast check, engine, render, PPTX import, and `Panel::Table › Style` UI

## Summary of Changes

### Model & Contrast (`coursecraft-course`)
- Added `total_row`, `first_column`, `last_column`, and `banded_columns` (`bool`, default `false`, `skip_serializing_if = "is_false"`) to `ObjectKind::Table` in `crates/course/src/model/objects.rs`, with `docs/spec/course-model.md` updated.
- Updated `crates/course/src/table_style.rs` (`CellPlace`, `CellLook`, `cell_look`) to resolve total row, first column, last column, and banded column looks across all 9 `TablePreset` styles, composing banded rows and columns and preserving cell-level overrides.
- Updated `check_table_contrast` in `crates/course/src/audit.rs` to match `compose.rs` table rendering for all four flags.

### Engine (`coursecraft-engine`)
- Extended `table.set_options` in `crates/engine/src/commands/table.rs` and `REGISTRY` in `crates/engine/src/commands/mod.rs` to accept `total_row`, `first_column`, `last_column`, and `banded_columns` with single-step undo.
- Updated `docs/cli.md` for the `table.set_options` parameters.

### Render (`coursecraft-render`)
- Updated `crates/render/src/compose.rs` (`TableLook`, `resolve_table`) and `crates/render/src/paint/mod.rs` so total row, first column, last column, and banded columns render consistently across editor canvas, thumbnails, preview, players, and exports, with cell-level fills/borders/text colours taking precedence.

### PowerPoint Import (`coursecraft-pptx`)
- Mapped `a:tblPr` `lastRow`, `firstCol`, `lastCol`, and `bandCol` attributes to `total_row`, `first_column`, `last_column`, and `banded_columns` in `crates/pptx/src/tables_charts.rs`.

### Editor UI & Docs (`coursecraft-ui-egui`, `docs/ui/`, `CHANGELOG.md`)
- Added `total_row`, `first_column`, `last_column`, and `banded_columns` to `SelectedTable` in `crates/ui-egui/src/table_panel.rs`.
- Replaced the four disabled checkboxes in `show_style_section` with live checkboxes dispatching `table.set_options` (`total_row`, `first_column`, `last_column`, `banded_columns`) as single undo steps, inheriting the same `STATE_LOCK_TOOLTIP` / selection gating as `Header row` and `Banded rows`, and removed the unused `NOT_SUPPORTED_REASON` constant.
- Updated `docs/ui/panels.md` (Table panel row), `docs/ui/feature-parity.md` (Tables row; summary counts unchanged), and `CHANGELOG.md` (`## Unreleased` › `**Editor**`).

## Tests Added
- `coursecraft-course`:
  - `crates/course/src/tests.rs`: `m92_t3_table_flags_round_trip_and_default_omission`
  - `crates/course/src/table_style.rs`: `m92_t3_table_style_flags_light_and_dark_presets`, `m92_t3_cell_place_at_handles_extreme_indices_without_overflow`
  - `crates/course/src/audit/tests.rs`: `m92_t3_table_contrast_follows_total_first_last_and_banded_columns`
- `coursecraft-engine`:
  - `crates/engine/src/tests.rs`: `m92_t3_table_set_options_four_flags_and_undo`
- `coursecraft-render`:
  - `crates/render/src/tests.rs`: `m92_t3_render_table_style_flags_light_and_dark_and_cell_override`, `m92_t3_render_and_contrast_check_agree_on_table_flags`
- `coursecraft-pptx`:
  - `crates/pptx/src/m27_table_tests.rs`: `m92_t3_pptx_imports_total_first_last_and_banded_column_flags`
- `coursecraft-ui-egui` (`crates/ui-egui/src/panels_tests.rs`):
  - `m92_t3_table_panel_toggles_total_first_last_banded_columns_and_undoes`
  - Extended `m91_t3_table_panel_reachable_on_laptop_sizes` to assert `"Total row"`, `"First column"`, `"Last column"`, and `"Banded columns"` are reachable in `Table › Style` at `1280×720`, `1366×768`, and `1536×864`.

## Clean-Room & Patent Watch Check
- Checked the patent watch list in `docs/contributing.md` (SCORM data, automatic course from documents, screen recording / software simulation, learner classification / adaptive content, video codecs). Table style options do not touch any listed area and use clean-room CourseCraft UI wording and preset looks.

## Verification (Step s6)
- `cargo fmt`: passed (exit 0).
- `cargo clippy -p coursecraft-ui-egui --all-targets -j 4 -- -D warnings`: passed (0 warnings, 0 errors).
- `cargo test -p coursecraft-ui-egui -j 4`: passed (`2578 passed; 0 failed; 15 ignored` unit tests, `5 passed; 0 failed` in `tests/neon_bughunt_tests.rs`, `1 ignored` doctest).
