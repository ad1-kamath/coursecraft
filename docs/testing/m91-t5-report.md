# Milestone 91 — T5 Report: Variables Table Narrow Layout & Overflow Menu

## Summary

Updated the Course and Built-in tables in `crates/ui-egui/src/variables.rs` so all columns fit cleanly in narrow panels and at laptop screen sizes without sideways scrolling:

1. **Proportional column layout (`compute_course_cols`, `compute_builtin_cols`):**
   - Replaced fixed column widths and wide `24.0` px grid spacing with compact `8.0` px spacing and proportional `Name` and `Initial value` (or `Description` for Built-in) widths with sensible minimums (`416.0` px compact minimum for Course variables, `414.0` px for Built-in).
   - `Name` and `Description` cells truncate with ellipsis and show full text in hover tooltips.
   - The top "Add variable" bar uses `horizontal_wrapped` so it wraps cleanly when narrow instead of forcing a wide minimum width.
   - `ScrollArea::both()` remains as a last resort when the panel is squeezed below the absolute minimum width.
2. **Compact `"⋯"` overflow menu (`course_variable_actions`):**
   - Below the full-actions threshold (`472.0` px), the three row action buttons collapse into a single `"⋯"` (`Icon::DotsThree`) menu button pinned at the right edge of each row.
   - In full-actions mode, the three `26.0` px action buttons use a `4.0` px cluster gap (`86.0` px exact total width) so they fit cleanly inside the Actions column without spilling into `Uses`.
   - The popup menu provides **Duplicate variable**, **Copy reference**, and **Delete variable** (disabled with the blocked-by-uses hover reason when `field_uses > 0`).

## Tests Added

In `crates/ui-egui/src/variables.rs`:
- `m91_t5_course_cols_fit_and_switch_to_compact_when_narrow`: verifies proportional column sums stay within available width in both full-actions and compact-actions modes.
- `m91_t5_builtin_cols_fit_within_available_width`: verifies Built-in column sums stay within available width across narrow and wide widths.

In `crates/ui-egui/src/variables_panel_tests.rs`:
- `m91_t5_variables_delete_stays_visible_on_laptop_sizes`: verifies at `(1280.0, 720.0)`, `(1366.0, 768.0)`, and `(1536.0, 864.0)` with `dock.enabled = true` and `ribbon.visible = true` that every rendered row (including a 40-character variable name) has its full action button span inside `dock.rect(Panel::Variables)` and its clip rect without horizontal scrolling, clicks `"⋯"` in compact mode to confirm **Delete variable** stays inside the window, and checks the 3-button cluster width and separation from `Uses` in full-actions mode.
- `m91_t5_full_actions_cluster_fits_right_above_threshold`: verifies right above the `472.0` px full-actions threshold that all three action buttons fit within the allocated `86.0` px cell, inside the panel and clip rect, without spilling into `Uses`.
- `m91_t5_narrow_variables_panel_uses_overflow_menu_with_all_actions`: verifies that below the compact threshold rows render `"⋯"` with its full button span inside the panel and clip rect, and clicking it exposes **Duplicate variable**, **Copy reference**, and **Delete variable** (with Delete disabled for in-use variables and working for unused variables).
- `m91_t5_builtin_variables_table_fits_on_laptop_sizes`: verifies at `(1280.0, 720.0)`, `(1366.0, 768.0)`, and `(1536.0, 864.0)` that Built-in copy-reference buttons sit completely inside `dock.rect(Panel::Variables)` and their clip rect without sideways scrolling.

## Clean-Room & Patent Watch List Check

Checked the patent watch list in `docs/contributing.md` (SCORM data-model elements, screen recording/software simulation, video codecs). T5 only adjusts editor UI layout in `coursecraft-ui-egui` and does not touch SCORM data, screen recording, or video codecs; no conflicts.
