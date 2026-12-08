# M86: web object and video fixes (already built in M76)

Planned on 2026-12-08 from the Discord tester feedback of 2026-12-06, then found already built and
released in 0.9.0 as M76 (see `docs/testing/m76-report.md`): HTML file or any-folder web objects,
the `toggle_media` trigger action with its trigger-editor note, and `<iframe>` embed code with
Google Drive `/view` → `/preview` (`normalize_web_url`).

M86 adds only the one gap left: the Storyline-published importer maps `media_toggle` to
`toggle_media` (`crates/scorm-import/src/published/triggers.rs`).
