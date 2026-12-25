# Interface catalogs

This folder holds CourseCraft's editor interface translations in
[craft-i18n](https://github.com/storytold/craft-i18n)'s tab-separated catalog
format (`locales/<locale>/coursecraft.tsv`).

- Generated and updated by `cargo xtask i18n-import <work-folder>`.
- Built into the desktop editor by default (`crates/ui-egui/build.rs`). Set
  `CRAFT_I18N_DIR` to override with another checkout while testing catalogs.
- On the web editor, catalogs are loaded on demand so the wasm download stays
  small.
- Every catalog carries the clean-room notice required by craft-i18n.
- Generated catalogs end with `# end-of-catalog <count>` (followed by a newline) so web downloads can verify completeness. Older files without that marker still load.
- Rows reused from `craft-i18n` (Apache-2.0) are credited in `ATTRIBUTION.md`.
- See `docs/ui/localization.md` for runtime details and rules.
