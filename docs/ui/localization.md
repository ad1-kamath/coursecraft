# Localizing the editor interface

> Part of [the ribbon plan](README.md). **Decision (2026-11-23, owner):** the editor's own
> interface is localized with **`craft-i18n`** (runtime in `storytold/craft-libs`, catalogs in
> the `craft-i18n` data repository), as the other Craft apps are. Built together with the UI
> rewrite (M38 step 0) so every new string goes through it from the start.

## What this covers, and what it doesn't

| Text | Localized by |
|---|---|
| Editor interface: ribbon, menus, panels, dialogs, tooltips, messages, Preferences | **craft-i18n** (this file) |
| Engine command labels shown in the UI, the palette and tooltips | **craft-i18n**, keyed by command id (`tid`) |
| Numbers in the interface (X, Y, sizes, durations, file sizes, counts) | **craft-i18n** `Format` via `craft-ui::localized` |
| The author's course content (slide text, questions, feedback) | XLIFF export/import and Translate with AI, as today. Not craft-i18n |
| The learner player's built-in labels (Next, Prev, Submit, Menu…) | the player label catalogs, chosen by the course language, and the course's own text labels. Not craft-i18n: see [Player labels](#player-labels) |
| CLI and MCP output, logs, error codes | English (machine-facing) |

## How it works

- The catalogs are tab-separated files checked directly into this repository:
  `locales/<locale>/coursecraft.tsv` (26 locales). They follow craft-i18n's catalog format;
  rows reused from `craft-i18n` (Apache-2.0) are credited in `ATTRIBUTION.md` and
  `locales/README.md`.
- On **desktop**, `crates/ui-egui/build.rs` always embeds `locales/` of this repository with
  no environment variable required. `CRAFT_I18N_DIR` may still be set to an absolute path to try
  out catalogs from another folder or `craft-i18n` checkout.
- On the **web editor** (`wasm32`), because all 26 full catalogs exceed 1.5 MB compressed
  (~2.3 MB gzip, ~9.1 MB uncompressed), `build.rs` embeds only each locale's `@id language.name`
  row so the picker shows native language names immediately; full catalogs are fetched on demand
  from `./locales/<code>/coursecraft.tsv` when a language is picked or auto-detected and saved in
  `localStorage`. Generated catalogs start with `# <Language> (<code>) interface catalog for CourseCraft.`
  and end with `# end-of-catalog <count>` followed by a newline. On the web, the loader checks
  the header, every data row, the trailing newline, and that no fewer rows arrived than the closing marker declares;
  only the response to the newest request is applied. The current language stays shown until the
  new catalog passes those checks. If fetching or parsing fails, the editor stays in the current
  language, shows an English status message, and never persists a language it could not load.
  Older embedded catalogs without the closing marker line still load.
- At start-up the UI builds one `I18n` from `CRAFT_I18N` and **CourseCraft's own list of offered
  languages** (`OFFERED` in `crates/ui-egui/src/i18n.rs`). Only offered languages appear in the
  picker; an embedded locale that is not offered still serves as a fallback.
- Numbers keep Latin digits `0`–`9` in every language (`Digits::Latin`).
- Lookup falls back `pt-br` app → `pt-br` shared → `pt` app → `pt` shared → English. A missing
  translation shows the English; nothing fails.

The code is `crates/ui-egui/src/i18n.rs`:

- `I18N`: the one `craft_i18n::I18n`, built on first use from `CRAFT_I18N` and `OFFERED`;
  catalog problems are logged.
- `current()` / `set_current(lang)`: the language of the drawing thread. `Editor::show` sets it
  at the start of every frame from `Editor::language`, so a change applies on the next frame.
- `resolve(setting)`: `"auto"` → `I18N.system_lang()`, a known code → that language, anything
  else → English. `normalize` keeps unknown codes, so a setting made by a build with more
  languages survives one with fewer.
- `tl!("…")`: `I18N.t(current(), "…")`, exported from the crate for the app's own strings.
- `tc!("context", "…")`: `I18N.tc(current(), "context", "…")`, exported for words with two meanings.
- `tid(id, label)`: `I18N.tid(current(), id, label)`, for engine command labels (`@id` row, then English label).
- `t_msg(message)`: translates dynamic engine error and status messages using exact lookup first,
  then `@msg` template matching (e.g. `slide "{id}" does not exist`).
  Placeholders named `{reason}`, `{note}` and `{subject}` hold a message of their own, which is
  translated too. Accessibility notes, Check course, the **Test course** report and **Why?** use it.
- `trn_count` / `trn_decimal`: pluralised counts with Latin digits (`0`–`9`).
- `translate_with(template, args)`: looks up `template` and fills `{name}` placeholders.
- `picker_languages()`: English first, then `OFFERED` grouped by script.
- `install_runtime_catalog(code, tsv)` / `is_catalog_loaded(code)`: runtime catalog loading on web.

```rust
ui.label(tl!("Language"));
let title = tl!("Preferences");
```

## Rules for code

1. **English in the code, translations only in craft-i18n.** A PR that adds or changes
   interface text adds the English only; it never blocks on translations.
2. **Every user-facing string goes through a lookup:** `tl!("Save")` (plain), `tc` with a context
   when one English word has two meanings (`"Open"` the verb vs. a state), `tid(lang, id, label)`
   for engine command labels, `trn` for counts ("1 slide" / "{n} slides"), `fmt` for `{name}`
   placeholders. Never build a sentence by concatenating pieces; one message, one lookup.
3. **Placeholders** are `{name}` and must survive translation; wrap file names, paths and codes in
   `ltr()` before passing them so right-to-left text can't reorder them.
4. **Numbers** shown or edited in the UI use the region `Format` (`craft-ui::localized`
   `NumberField` / `LocalizedDragValue`). Numbers written into the course file stay plain (`trn_plain`).
5. **No layout by English width.** Ribbon groups, tab heights, buttons, captions, the status bar,
   the canvas zoom pill, and panel footers size from the measured text (German is about 30%
   longer; Indian scripts are taller); never fixed pixel widths or heights for labels. The
   ribbon's shrink rules (implementation.md › Narrow windows) measure the real width of each
   shrunk group button, reset cached group widths on language or font change, and handle the
   rest. Gallery tiles elide to their tile width with the full label in the tooltip. Properties
   labels grow up to a cap and then wrap, checkboxes wrap, and trigger rows wrap while keeping
   every wrapped fragment of a clickable token interactive. English dimensions stay unchanged.
6. **Keyboard shortcuts stay** on the same physical keys in every language; menu hints use
   localized key names (`get(lang, "key", …)`).
7. **Product and feature names:** "CourseCraft" is never translated. Coined CourseCraft names
   (Course Map, Custom Question) are translated as ordinary words, consistently.
8. **Clean-room for translations:** entries are written from the plain meaning of the English in
   ordinary computing vocabulary; no other product's localisation or string table is consulted
   (as the craft-i18n catalog headers require).
9. **House English spelling:** user-facing English strings use UK English (`Colour`, `Centre`,
   `Behaviour`) consistently across labels, tooltips, and dialogs. Never change JSON or command
   keys.

## Languages and scripts

- **Offered list** (`OFFERED` in `i18n.rs`): 26 languages besides English (Latin, Cyrillic,
  Indian scripts, East Asian, and Arabic/Urdu right-to-left): `de`, `es`, `fr`, `id`, `it`, `nl`,
  `pl`, `pt-br`, `tr`, `ru`, `bn`, `gu`, `hi`, `kn`, `ml`, `mr`, `or`, `pa`, `ta`, `te`, `ja`,
  `ko`, `zh-hans`, `zh-hant`, `ar`, `ur`.
- **Right-to-left** (`ar`, `ur`): `i18n::is_rtl()` reads `craft_i18n::direction` through
  `craft_ui::direction::resolve` (so `CRAFT_UI_DIRECTION=rtl|ltr` overrides for testing).
  `Editor::show` calls `craft_ui::direction::apply(ctx, dir)` (which sets `Style::right_to_left`
  on every theme so egui mirrors menus, submenus, popups, combo boxes, checkboxes, scroll bars,
  and window title bars). `dock.rs` sets `DockStyle::right_to_left` and mirrors horizontal dock
  splits for display while unmirroring resize/move actions back onto the canonical saved layout.
  Shared helpers in `i18n.rs` (`column_layout`, `column`, `row_layout`, `trailing_layout`,
  `start_align`, `start_align2`, `start_x`, `end_x`, `text_edit_align`, `dir_sep`,
  `mirror_breadcrumbs`, `mirror_icon`) mirror the ribbon tab strip and groups, document tabs,
  panel bodies (Properties rows and section arrows, Triggers headers and rows, Slide Layers,
  Slides, Question banks), dialog bodies and footers, the status bar, File/Start page, and
  directional interface icons (back/next, collapse/expand, undo/redo, indent/outdent). Number
  fields with localized units (`{n} min`, `{n} per file`, `{n} s`) format the number and unit
  as one message so spacing and order hold in every language. The timeline, ruler, slide canvas,
  media transport, alignment icons, and brand marks stay left-to-right.
- **Text direction & epaint limits:** The patched `epaint` fork shapes Arabic and Urdu with
  `harfrust`, reorders mixed lines via `unicode_bidi` (keeping `"SCORM 1.2"`, numbers, and `ltr()`
  file names left-to-right inside RTL text), places overflow `…` at the visual left end of RTL
  rows, and steps the caret leftward through logical RTL characters. Known limits: `egui::TextEdit`
  uses `TextDirection::Auto` rather than inheriting `Style::right_to_left` (so neutral or
  ASCII-leading input in an RTL UI keeps an LTR base direction unless isolated); `egui::Grid`
  asserts finite `initial_available.min.x` inside `Layout::right_to_left` (two-column forms use
  `dialog::Form` instead); `ScrollArea::horizontal` with `Layout::right_to_left` piles children
  at `x = 0` (the ribbon reverses groups and prepends leading space instead); and `egui::Checkbox`
  places its box and label 7 px closer to the outer edge in `chrome_direction() == RightToLeft`
  than in LTR.
- **Other scripts**: Indian scripts and Cyrillic are covered by the bundled Google Sans fallback
  font behind Inter. Japanese, Chinese and Korean load installed system fonts lazily on desktop
  (`install_ui_locale_font`), and dedicated preview fonts (`install_ui_picker_fonts`) load when
  the language picker opens so their names render properly before switching. When no font for
  Japanese, Chinese or Korean is installed, a bilingual notice appears beside the picker.

## Language setting

Preferences › **Language** and the **start screen language button** (globe icon with the active
language's own name) list "Automatic (system)" (default, `I18N.system_lang()`, with region
fall-back such as `pt` → `pt-br`, `zh-TW` → `zh-hant`, `es-MX` → `es`) and every offered
language named in itself (`I18N.name(lang)`). Saved as a code (`"auto"`, `"fr"`) in
`prefs.json` › `language` on desktop and `localStorage` on web. Changing it loads its font,
redraws the UI on the next frame, and needs no restart.
Dialog windows keep an id made from the English title, so they keep their place across languages.

## Testing

- **Pseudo locale:** `Lang::PSEUDO` marks every looked-up string as `⟦…⟧`; debug builds accept
  the setting `"pseudo"`. `crates/ui-egui/src/i18n_tests.rs` draws the Preferences window,
  tracking UI, start screen, file page sections, and core dialogs in it, and checks every ribbon
  tab, contextual tab, and panel label.
- **Plain-literal checker:** `m111_s2_no_plain_ui_literals` in `crates/ui-egui/src/i18n_tests.rs`
  scans `crates/ui-egui/src` and `apps/coursecraft/src` (non-test code) for plain string literals
  passed to egui widgets, dialogs, status messages, and file dialog filters without a lookup, with
  an explicit allow-list where each entry states its reason.
- **Source-text extraction:** `cargo xtask i18n-texts` writes every extracted lookup,
  disambiguation context, command id and label, plural, table label, and template with one source
  location to `target/m111/source-texts.tsv` (columns: `context`, `source`, `location`). Pass
  `--check-recorded <path>` after running tests with `COURSECRAFT_I18N_RECORD=<path>` to verify
  every looked-up string is present in the list.
- **`I18N.looked_up()`** lists the English source texts the app used; with `CRAFT_I18N_DIR` set,
  the build prints which have no translation and which translations are no longer used. The report
  never fails the build.
- **`I18N.check_all()`** in a test with `CRAFT_I18N_DIR` set: no malformed rows in
  `coursecraft.tsv`.
- **Long and tall text sweep:** `crates/ui-egui/src/i18n_layout_tests.rs` checks that English
  ribbon and status-bar dimensions stay unchanged, taller fonts grow the ribbon cleanly,
  Triggers headers/warnings/wrapped clickable spans do not overlap or clip, Properties
  checkboxes wrap, Slide Layers `Dim` stays visible, and the canvas zoom pill never overlaps
  the Triggers panel. `m111_s6_sweep_all_surfaces_no_clip_or_overlap` renders every main ribbon
  tab, contextual tab, Properties tab, and core dialog at `1440×900` and `1280×720` in `de`,
  `ru`, `ta`, `kn`, and `ja`, failing on horizontal clips, fixed-chrome vertical clips,
  overlaps, or elided text without a tooltip. Translations that remain too long for compact
  slots are listed in `target/m111/too-long.tsv`.
- **Web asset test:** `m111_s6_web_index_copies_fetched_files` in `apps/coursecraft/src/wasm_app.rs`
  verifies that every relative file fetched by `wasm_app.rs` is copied by `apps/coursecraft/index.html`,
  and `m111_s6_web_catalog_fetch_failure_keeps_previous_and_never_saves` checks failed and hostile
  catalog responses.
- Hand checks: release checklist § 9 › Localization.

## Player labels

What learners read in the player follows the **course** language, not the editor's. The texts are
`crates/course/data/player-labels/<code>.tsv`, one `key<TAB>text` row per key of `CHROME_STRINGS`
(`crates/course/src/model/types.rs`), in the same order. They are built into the player;
`docs/spec/course-model.md` › Localisation says which catalog a language tag gets.

- **The translations are AI-made**, apart from the rows reused from SCORMCraft (`ATTRIBUTION.md`);
  no native speaker has reviewed them yet.
- **To correct one**, edit its text in the catalog and send the change. Keep the key and every
  `{name}` placeholder. For one course only, type the text in Player › Text labels instead.
- **Fonts.** When the fonts in the package do not draw every built-in label, all of them are
  published in English, with a warning. The bundled fonts draw the catalogs in Latin letters (but `vi`) and `ru`; every other script
  needs an installed font that covers it, which publish embeds. The web editor cannot read installed fonts, so there the course needs a font
  of its own. The web editor's preview follows this rule too; the desktop preview and the Player
  window always show the course's language (`docs/spec/course-model.md` › Localisation).
- **A new key** in `CHROME_STRINGS` needs a row in every catalog, and **a new language** a file
  with every key and its tag in `CATALOGS` (`crates/course/src/player_labels.rs`). A test there
  compares keys and placeholders.

## Getting translations

1. The English source texts come from the code (`cargo xtask i18n-texts`, written to
   `target/m111/source-texts.tsv`); there is no English catalog file.
2. `cargo xtask i18n-import <work-folder>` imports translated rows from `rows.json` and
   `work/<locale>/` into `locales/<locale>/coursecraft.tsv` (sorted, validated, with `@id`
   command labels and the clean-room header) and lists remaining work in
   `target/m111/to-translate.tsv`.
3. `crates/ui-egui/build.rs` embeds `locales/` automatically on desktop builds; no external
   checkout or pinned commit is required. Set `CRAFT_I18N_DIR` only to test alternative catalogs.
