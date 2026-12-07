# PR #30 review (2026-12-07)

Reviewed by three Sonnet reviewers (read-only), summarised by Opus. Head `63191802` (main 0.8.8 already merged in).
Owner approved the open-fonts crate on 2026-12-07. **No blockers found.** Fix before merging:

## Must fix before merge
1. **Percent-encoded hrefs** (`crates/scorm-import/src/package.rs` `resolve()` / `find()`): SCORM hrefs like
   `My%20Page.html` aren't decoded, so those pages go missing. Decode segments after stripping `?`/`#`, then run the
   existing checks on the decoded string; reject `%2f`, `%5c`, `%00`, invalid UTF-8. Tests for `%20`, `%2e%2e/`, `%5c`.
2. **Memory and UI freeze on big packages**: desktop defaults allow 2 GiB inflated (ratio 200), media is copied
   (`bytes.to_vec()`), and the import runs on the UI thread (`finish_import_scorm`). Lower defaults (≈1 GiB total,
   256 MiB per part, ratio ≤100), move media instead of copying, run the import on a worker thread.
3. **Any `.zip` is read whole before the SCORM check** (`desktop_app.rs` `read_scorm_zip`, CLI `import_scorm_to`):
   check file size against a cap before `fs::read`.
4. **XML limits**: manifest/QTI parse with default craft-xml limits (256 MiB, 2M nodes) and no cap on resources /
   files. Set explicit limits (e.g. 16 MiB, 200k nodes) and cap resources and files per resource.
5. **Masters behaviour change**: a button or states already on a slide master now become live (clickable, Tab stop,
   saved in progress) on every slide using it. Keep it (it's what authors expect) but say so plainly in the changelog
   and `triggers.md`; the two edited tests should assert the new behaviour openly.
6. **Untested id-collision rename in `for_play`** (`masters_play.rs` `fresh_master_id`, `rename_*`): add tests for
   slide object / layer object / group / trigger target collisions, `Timer.<id>.Remaining`, the 128-char cut, a master
   lightbox pointing at its own slide, master video cues on a short slide. Spec line: renamed ids in saved progress,
   and confirm resume ignores unknown ids.
7. **Credit Midline** (MPL-2.0) in `ATTRIBUTION.md` and the changelog for the ideas used (form question import facts,
   LMS conformance idea, `writing.md`); author confirms no Midline code/strings/fixtures were copied.
8. **Mark the 12 new `.story` form question kinds experimental** in the changelog; add an import-report note "check
   the correct answer" on each (Word bank's "first listed is right" rule is a guess).

## Should fix (can follow after merge)
- `restore.rs` doesn't apply `max_slides`/`max_scenes` (same trust as opening a `.ccraft`): document or enforce.
- Hostile-input tests: zip bomb at the zip level, `../x` and `/abs` entry names, `<!DOCTYPE>`/`<!ENTITY>` in XML.
- Open fonts: attach only the font faces the course uses (plus Regular) instead of all four (≈2.7 MB each).
- CI: pin `trunk`, add `concurrency` + `cancel-in-progress` and a `paths` filter, `persist-credentials: false`,
  digests for the selenium and nginx images.
- `triggers.md` "Restart course": say random picks repeat.

## Nits
Case-insensitive media key collisions (`A.png`/`a.png`), Windows-1252 fallback for non-UTF-8 pages (documented),
`:` in file names refused (document), API stub returns "" for unset keys (document), rotation wrap at path end,
`Walk::new` re-flattens each frame, group parts turning about their own centre (check visually), SRT tag stripping
eats `a < 5 and b > 3`, a one-line README next to each stand-in font's `OFL.txt`.

## Checked and fine
Golden rules in all new code; layering (scorm-import L3, open-fonts L2); zip safety and path checks; no DTD/entity
expansion; `for_play` deterministic and used by every player host; restart order; curved-path math with bad numbers;
the 737 lines removed from `engine/commands/question.rs` were moved unchanged to `course/src/scaffold.rs`; font
files match their recorded SHA-256s and carry OFL texts; LMS workflow has no secrets and can't leak to forks; the
test-only player hook isn't in shipped builds; course report and caption output escape safely; clean-room OK.
