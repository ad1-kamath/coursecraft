# AGENTS.md: guide for AI agents and contributors

CourseCraft is an open-source, native, Storyline-comparable eLearning authoring tool written in **Rust only**. The product name is always **CourseCraft** in user-facing text. Machine names are lowercase (`coursecraft-*`).

It is built to the conventions of the ArtCraft Crafting Apps (storytold) so it can be offered to that family later. Read `docs/architecture.md` first.

## Orientation

| Read | Why |
|---|---|
| `docs/architecture.md` | Layers, principles, data flow |
| `docs/spec/course-model.md` | `course.json` schema |
| `docs/spec/theme-pack.md` | The `.cctheme` theme pack file: entries, fields, limits, what is refused |
| `docs/spec/triggers.md` | Exact runtime semantics (the contract) |
| `docs/roadmap.md` | Milestones and current focus |
| `docs/ui/README.md` | Editor UI contract: ribbon tabs, groups and buttons (built, or hidden until built), panels, dialogs |
| `docs/ui/localization.md` | Interface localization with craft-i18n: `tl!`, string rules, offered languages |
| `docs/ui/feature-parity.md` | Authoring feature status, feature by feature, with the milestone that closes each gap |
| `docs/formats/story/` | `.story` format notes, the importer (`coursecraft-story`) and the knowledge roadmap; read its rules first |
| `docs/formats/storyline-published/` | Format notes for packages published from Storyline (data files, field catalog, schema census) and the M84 rebuild of slides from them; read its rules first |
| `docs/formats/scorm/importer.md` | SCORM package import (`coursecraft-scorm-import`): mapping, limits, what is left out |
| `docs/cli.md` | CLI and MCP setup for agents, and every command |
| `website/README.md` | The public site getcoursecraft.org: where its texts, films and comparison live, and how to add a language |
| `docs/contributing.md` | Gate, add-a-command checklist, clean-room rules |

## Golden rules

1. **Never crash.** No `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` in non-test code; `unsafe_code = "forbid"` everywhere. Every crate root carries the `#![deny(clippy::unwrap_used, …)]` block. Input-derived numbers are hostile.
2. **Everything is a command.** Editing behaviour lives in `coursecraft-engine` with an id; UIs only dispatch.
3. **One runtime.** Don't add play-time behaviour anywhere but `coursecraft-logic`.
4. **Layering is enforced:** `cargo xtask layers`. Register new crates in `xtask/src/main.rs`.
5. **Spec first.** A runtime behaviour change updates `docs/spec/triggers.md` in the same change.
6. **Clean-room.** Match commercial tools' capabilities, never copy their code, assets or look; mind the patent watch list. Open-source code with a compatible licence (such as the ArtCraft apps) may be reused with its notice and credit. See `docs/contributing.md`.
7. **Never break wasm** for L0–L5.
8. **UI follows `docs/ui/`.** The ribbon layout in `docs/ui/` is the contract: a
   control whose feature is missing is hidden from the UI, kept in the ribbon spec, and listed by
   id in `docs/roadmap.md` › Controls taken out of view, so nothing missing is forgotten (a test
   checks it). A built control that cannot act now is disabled with its reason. Wiring or adding a control updates
   `docs/ui/ribbon.md` (or `contextual-tabs.md`) and `docs/ui/feature-parity.md` in the same
   change. The UI is built on `craft-ui`; every user-facing string goes through `tl!`
   (craft-i18n, `docs/ui/localization.md`).
9. **Never name where a rule came from.** Code, comments, tests, docs and commit messages
   state a rule and the evidence in general terms ("as the published player draws it"). They
   never name the project, course, client, file, path or slide number it was found in, and test
   fixtures use neutral text and made-up GUIDs, not text copied from a real project.
10. **The website stays up to date.** Adding, changing or removing a feature people can see
   updates the site in `website/` in the same change: its texts in **every** language, the
   pictures or films that show it, the comparison table (a feature CourseCraft gains leaves
   "What CourseCraft doesn't have, for now"), and the site's own documentation in
   `website/docs/` (English only for now). Check with
   `pnpm --dir website build`. How each part is made is in `website/README.md`.
   This goes for **every** change to the program, bug fixes and renamed controls included: before
   finishing, search `website/docs/` for the pages that describe what changed, check that their
   steps, names, shortcuts, pictures and films still match the new version, and correct them at
   once, never in a later change. If the site needs no change, say so in the commit or pull
   request.

## Drive it headlessly

```sh
cargo run -p coursecraft-cli -- validate examples/hello-course/course.json
cargo run -p coursecraft-cli -- simulate examples/hello-course/course.json examples/hello-course/pass.inputs.json
cargo run -p coursecraft-cli -- run examples/hello-course/course.json examples/hello-course/build.script.json -o out.json
cargo run -p coursecraft-cli -- commands
```

## Recipes

Step-by-step recipes with exact commands: `docs/recipes/build-from-pdf.md`, `docs/recipes/accessibility-fix.md`, `docs/recipes/translate-and-check.md`, `docs/recipes/rebrand-many.md`. Many courses at once: `coursecraft-cli batch`. Questions from a spreadsheet: `coursecraft-cli import-questions`.
