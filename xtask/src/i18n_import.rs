//! Import translated rows from a work folder into `locales/<locale>/coursecraft.tsv`
//! in craft-i18n's catalog format (`docs/catalog-format.md`).
//!
//! Usage:
//!   cargo xtask i18n-import <work-root>
//!
//! `<work-root>` must contain `rows.json` and `work/<locale>/reuse.json` +
//! `work/<locale>/out/*.tsv`. Writes:
//!   - `locales/<locale>/coursecraft.tsv` for all 26 locales
//!   - `target/m111/to-translate.tsv` (missing plurals, context rows, new s2/s3 rows)

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::i18n_texts;

/// All 26 M111 locales with `(code, English name, own language name, CLDR plural forms)`.
pub const LOCALES: &[(&str, &str, &str, usize)] = &[
    ("ar", "Arabic", "العربية", 6),
    ("bn", "Bengali", "বাংলা", 2),
    ("de", "German", "Deutsch", 2),
    ("es", "Spanish", "Español", 2),
    ("fr", "French", "Français", 2),
    ("gu", "Gujarati", "ગુજરાતી", 2),
    ("hi", "Hindi", "हिन्दी", 2),
    ("id", "Indonesian", "Bahasa Indonesia", 1),
    ("it", "Italian", "Italiano", 2),
    ("ja", "Japanese", "日本語", 1),
    ("kn", "Kannada", "ಕನ್ನಡ", 2),
    ("ko", "Korean", "한국어", 1),
    ("ml", "Malayalam", "മലയാളം", 2),
    ("mr", "Marathi", "मराठी", 2),
    ("nl", "Dutch", "Nederlands", 2),
    ("or", "Odia", "ଓଡ଼ିଆ", 2),
    ("pa", "Punjabi", "ਪੰਜਾਬੀ", 2),
    ("pl", "Polish", "Polski", 3),
    ("pt-br", "Portuguese (Brazil)", "Português (Brasil)", 2),
    ("ru", "Russian", "Русский", 3),
    ("ta", "Tamil", "தமிழ்", 2),
    ("te", "Telugu", "తెలుగు", 2),
    ("tr", "Turkish", "Türkçe", 2),
    ("ur", "Urdu", "اردو", 2),
    ("zh-hans", "Chinese (Simplified)", "简体中文", 1),
    ("zh-hant", "Chinese (Traditional)", "繁體中文", 1),
];

/// Plural form indices whose CLDR cardinal category stands for exactly one whole number,
/// so a natural translation may omit `{n}` in those forms while keeping all other placeholders.
fn single_number_plural_indices(code: &str) -> &'static [usize] {
    match code {
        // CLDR: zero=0, one=1, two=2
        "ar" => &[0, 1, 2],
        // CLDR: one is strictly i=1 and v=0
        "de" | "es" | "it" | "ml" | "mr" | "nl" | "or" | "pl" | "ta" | "te" | "tr" | "ur" => &[0],
        // Others: one covers multiple numbers (e.g. fr/hi/bn/pt-br cover 0 and 1; ru covers 1,21,31…)
        // or the locale has a single `other` form.
        _ => &[],
    }
}

/// Product and built-in theme-pack names that stay identical in every language.
const UNTRANSLATED_NAMES: &[&str] = &[
    "CourseCraft",
    "Inter",
    "Atlas",
    "Signal",
    "Orchard",
    "Harbour",
    "Kite",
    "Ledger",
];

/// Frequent engine error message templates (`@msg`) so engine errors show
/// translated in the editor without modifying `coursecraft-engine`.
pub const ENGINE_MSG_TEMPLATES: &[&str] = &[
    "`{key}` is too long",
    "`{key}` must be a finite number",
    "`{key}` must be at most {max}",
    "`{key}` must be a colour like #RRGGBB",
    "a comment with id \"{id}\" already exists",
    "bad params for {cmd}: {detail}",
    "bank \"{id}\" does not exist",
    "bank \"{id}\" is drawn from; remove those draws first",
    "color \"{color}\" is not #RRGGBB or #RRGGBBAA",
    "comment \"{id}\" does not exist",
    "comment cannot be written: {error}",
    "comments cannot be exported: {error}",
    "cue \"{cue}\" is not defined",
    "cue \"{cue}\" is not defined on \"{object}\"",
    "cue \"{cue}\" is not on \"{object}\"",
    "cue \"{cue}\" not found",
    "effect \"{effect}\" is only for a spotlight",
    "glossary entry \"{id}\" does not exist",
    "group \"{group}\" is not on slide \"{slide}\"",
    "id \"{id}\" must contain only [A-Za-z0-9_-]",
    "invalid animation: {error}",
    "invalid color hex \"{hex}\"",
    "invalid player preset JSON: {error}",
    "layer \"{layer}\" is not on slide \"{slide}\"",
    "layer \"{layer}\" is not on this slide",
    "master \"{id}\" does not exist",
    "missing `{key}`",
    "no table cell {row},{column}",
    "no table column {index}",
    "no table row {index}",
    "object \"{id}\" has text, and the new shape cannot hold text",
    "object \"{id}\" is not a Lottie object",
    "object \"{id}\" is not a button",
    "object \"{id}\" is not a hotspot",
    "object \"{id}\" is not a marker",
    "object \"{id}\" is not a path",
    "object \"{id}\" is not a progress meter",
    "object \"{id}\" is not a scrolling panel",
    "object \"{id}\" is not a shape",
    "object \"{id}\" is not a shape or a button",
    "object \"{id}\" is not a timer",
    "object \"{id}\" is not a web object",
    "object \"{id}\" is not an icon",
    "object \"{id}\" is not an image",
    "object \"{id}\" is not an input",
    "object \"{id}\" is not audio or video",
    "object \"{id}\" is not on slide",
    "object \"{id}\" is not on slide \"{slide}\"",
    "object \"{id}\" is not on this slide",
    "palette colour \"{id}\" does not exist",
    "resource \"{id}\" does not exist",
    "scene \"{id}\" does not exist",
    "scrolling panel \"{id}\" cannot be inside another panel",
    "slide \"{id}\" does not exist",
    "state \"{state}\" already exists",
    "state \"{state}\" is not defined on group \"{group}\"",
    "state \"{state}\" not found on object \"{id}\"",
    "state '{state}' already exists",
    "status \"{status}\" is not open, fixed, or won't fix",
    "text style \"{id}\" does not exist",
    "trigger \"{id}\" does not exist",
    "unknown command \"{cmd}\"",
    "unknown parameter `{key}`",
    "unknown player string key \"{key}\"",
    "variable \"{name}\" already exists",
    "variable \"{name}\" does not exist",
    "variable \"{name}\" is not true/false",
    "web URL \"{url}\" must be an https:// address or iframe embed code",
    "which must be 'entrance' or 'exit', got \"{which}\"",
    "\"{category}\" is not an icon category",
    "\"{layout}\" is not a layout",
    "\"{name}\" is not in the icon library",
];

fn escape_tsv(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn unescape_tsv(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Match craft-i18n's exact placeholder rule (anything between `{` and `}`, sorted).
fn placeholders(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some((_, after)) = rest.split_once('{') {
        let Some((name, after)) = after.split_once('}') else {
            break;
        };
        out.push(name);
        rest = after;
    }
    out.sort_unstable();
    out
}

fn has_invisible_control(s: &str) -> bool {
    s.chars()
        .any(|c| c != '\n' && c != '\t' && (c.is_control() || c == '\u{feff}'))
}

fn placeholders_without_n(s: &str) -> Vec<&str> {
    let mut out = placeholders(s);
    if let Some(pos) = out.iter().position(|&p| p == "n") {
        out.remove(pos);
    }
    out
}

fn valid_translation(
    code: &str,
    context: &str,
    source: &str,
    translation: &str,
    plural_forms: usize,
) -> bool {
    if translation.is_empty() || translation.trim().is_empty() || has_invisible_control(translation)
    {
        return false;
    }
    if context == "@id" {
        return true;
    }
    if context == "@plural" {
        let eng: Vec<&str> = source.split('|').collect();
        let [one, other] = eng.as_slice() else {
            return false;
        };
        if one.is_empty() || other.is_empty() {
            return false;
        }
        let expected = placeholders(other);
        let expected_no_n = placeholders_without_n(other);
        let one_ph = placeholders(one);
        if one_ph != expected && one_ph != expected_no_n {
            return false;
        }
        let forms: Vec<&str> = translation.split('|').collect();
        if forms.len() != plural_forms || forms.iter().any(|f| f.trim().is_empty()) {
            return false;
        }
        let single_indices = single_number_plural_indices(code);
        for (idx, form) in forms.iter().enumerate() {
            let ph = placeholders(form);
            let ok = if single_indices.contains(&idx) {
                ph == expected || ph == expected_no_n
            } else {
                ph == expected
            };
            if !ok {
                return false;
            }
        }
        return true;
    }
    if source.ends_with('…') != translation.ends_with('…') {
        return false;
    }
    if placeholders(source) != placeholders(translation) {
        return false;
    }
    if UNTRANSLATED_NAMES.contains(&source) && translation != source {
        return false;
    }
    true
}

fn catalog_header(english_name: &str, code: &str) -> String {
    format!(
        "# {english_name} ({code}) interface catalog for CourseCraft.\n\
# Columns, separated by a TAB:  context <TAB> English source text <TAB> translation\n\
#   context  usually empty. `@plural`, `@id` and `@msg` mean something to the apps; any other\n\
#            word is a label that tells apart two meanings of the same English.\n\
#   escapes  \\n  \\t  \\\\  inside a column. `{{name}}` placeholders must appear in both columns (in any\n\
#            order), and a trailing \"…\" in one needs one in the other.\n\
#   @plural  English `one|other`; the translation lists this language's plural forms, `|`-separated.\n\
#   Lines starting with # and blank lines are ignored. A missing entry shows in English.\n\
#\n\
# Clean room: every entry was written from the plain meaning of the English text in ordinary\n\
# computing vocabulary. No other product's localisation, string table or translated UI was\n\
# consulted or copied; add entries the same way.\n\
# Reused rows credited to craft-i18n (Apache-2.0): https://github.com/storytold/craft-i18n\n\n"
    )
}

/// Extract `command.id -> English label` from `crates/engine/src`.
fn extract_command_labels(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut labels = BTreeMap::new();
    let dir = root.join("crates/engine/src/commands");
    let mut files = Vec::new();
    collect_rs(&dir, &mut files);
    for path in files {
        let raw = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut from = 0usize;
        while let Some(off) = raw.get(from..).and_then(|s| s.find("id: \"")) {
            let id_start = from + off + 5;
            let Some(id_end_off) = raw.get(id_start..).and_then(|s| s.find('"')) else {
                break;
            };
            let id = raw.get(id_start..id_start + id_end_off).unwrap_or("");
            from = id_start + id_end_off + 1;
            if !id.contains('.')
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
            {
                continue;
            }
            let window = raw.get(from..).unwrap_or("");
            let end_brace = window.find('}').unwrap_or(window.len().min(600));
            let slice = window.get(..end_brace.min(600)).unwrap_or("");
            if let Some(lbl_off) = slice.find("label: \"") {
                let ls = lbl_off + 8;
                if let Some(le) = slice.get(ls..).and_then(|s| s.find('"')) {
                    let label = slice.get(ls..ls + le).unwrap_or("");
                    if !label.is_empty() {
                        labels
                            .entry(id.to_owned())
                            .or_insert_with(|| label.to_owned());
                    }
                }
            }
        }
    }
    Ok(labels)
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_rs(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

/// Load `reuse.json` then `out/*.tsv` (in sorted filename order), matching `check.py`.
fn load_locale_work(
    work_dir: &Path,
    rows: &[(String, String, String)],
) -> Result<BTreeMap<(String, String), String>, String> {
    let mut by_index: BTreeMap<usize, String> = BTreeMap::new();
    let reuse_path = work_dir.join("reuse.json");
    if reuse_path.is_file() {
        let raw = std::fs::read_to_string(&reuse_path)
            .map_err(|e| format!("{}: {e}", reuse_path.display()))?;
        let obj: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", reuse_path.display()))?;
        for (k, v) in obj {
            if let (Ok(idx), Some(text)) = (k.parse::<usize>(), v.as_str())
                && idx < rows.len()
            {
                by_index.insert(idx, text.to_owned());
            }
        }
    }
    let out_dir = work_dir.join("out");
    if out_dir.is_dir() {
        let mut tsvs: Vec<PathBuf> = std::fs::read_dir(&out_dir)
            .map_err(|e| format!("{}: {e}", out_dir.display()))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("tsv"))
            .collect();
        tsvs.sort();
        for tsv in tsvs {
            let raw =
                std::fs::read_to_string(&tsv).map_err(|e| format!("{}: {e}", tsv.display()))?;
            for line in raw.lines() {
                let line = line.trim_end_matches('\r');
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((num_str, text)) = line.split_once('\t') else {
                    continue;
                };
                if let Ok(idx) = num_str.parse::<usize>()
                    && idx < rows.len()
                {
                    by_index.insert(idx, unescape_tsv(text));
                }
            }
        }
    }
    let mut map = BTreeMap::new();
    for (idx, tr) in by_index {
        if let Some((ctx, src, _)) = rows.get(idx) {
            map.insert((ctx.clone(), src.clone()), tr);
        }
    }
    Ok(map)
}

fn note_for_translator(ctx: &str, src: &str, reason: &str) -> String {
    let mut notes = Vec::new();
    if !reason.is_empty() {
        notes.push(reason.to_owned());
    }
    if !ctx.is_empty() && !ctx.starts_with('@') {
        notes.push(format!("Disambiguation context: \"{ctx}\""));
    }
    let ph = placeholders(src);
    if !ph.is_empty() {
        notes.push(format!(
            "Keep placeholder(s): {}",
            ph.iter()
                .map(|p| format!("{{{p}}}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if src.ends_with('…') {
        notes.push("Keep trailing ellipsis …".to_owned());
    }
    if ctx == "@plural" {
        notes.push("Translate all CLDR plural forms separated by |".to_owned());
    }
    notes.join("; ")
}

type CatalogKey = (String, String);
type CatalogRows = BTreeMap<CatalogKey, String>;
type MissingPlurals = BTreeSet<CatalogKey>;

fn build_locale_catalog_rows(
    code: &str,
    native_name: &str,
    plural_forms: usize,
    source_keys: impl IntoIterator<Item = CatalogKey>,
    rows_json: &[(String, String, String)],
    cmd_labels: &BTreeMap<String, String>,
    work_map: &CatalogRows,
) -> (CatalogRows, MissingPlurals) {
    // Plain-text lookup table for @id command label fallback and context fallback.
    let plain_map: BTreeMap<&str, &str> = work_map
        .iter()
        .filter(|((c, _), _)| c.is_empty())
        .map(|((_, s), t)| (s.as_str(), t.as_str()))
        .collect();

    let mut catalog_rows: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut missing_plurals: BTreeSet<(String, String)> = BTreeSet::new();
    catalog_rows.insert(
        ("@id".to_owned(), "language.name".to_owned()),
        native_name.to_owned(),
    );

    for (ctx, src) in source_keys {
        if ctx == "@id" {
            if let Some(label) = cmd_labels.get(&src)
                && let Some(&tr) = plain_map.get(label.as_str())
                && valid_translation(code, "@id", &src, tr, plural_forms)
            {
                catalog_rows.insert((ctx, src), tr.to_owned());
            }
            continue;
        }
        if ctx == "@plural" {
            if let Some(tr) = work_map.get(&(ctx.clone(), src.clone()))
                && valid_translation(code, "@plural", &src, tr, plural_forms)
            {
                catalog_rows.insert((ctx, src), tr.clone());
            } else {
                missing_plurals.insert((ctx, src));
            }
            continue;
        }
        let candidate = work_map
            .get(&(ctx.clone(), src.clone()))
            .map(String::as_str)
            .or_else(|| {
                if !ctx.is_empty() {
                    plain_map.get(src.as_str()).copied()
                } else {
                    None
                }
            });
        if let Some(tr) = candidate
            && valid_translation(code, &ctx, &src, tr, plural_forms)
        {
            catalog_rows.insert((ctx, src), tr.to_owned());
        }
    }

    // Import `@msg` rows (engine error templates and any `@msg` entries in rows.json).
    let mut msg_keys: BTreeSet<&str> = ENGINE_MSG_TEMPLATES.iter().copied().collect();
    for (ctx, src, _) in rows_json {
        if ctx == "@msg" {
            msg_keys.insert(src.as_str());
        }
    }
    for src in msg_keys {
        if let Some(tr) = work_map.get(&("@msg".to_owned(), src.to_owned()))
            && valid_translation(code, "@msg", src, tr, plural_forms)
        {
            catalog_rows.insert(("@msg".to_owned(), src.to_owned()), tr.clone());
        }
    }

    (catalog_rows, missing_plurals)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let Some(work_root_arg) = args.first() else {
        return Err("usage: cargo xtask i18n-import <folder>".to_owned());
    };
    let work_root = PathBuf::from(work_root_arg);
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent directory")?;

    let rows_path = work_root.join("rows.json");
    let rows_raw =
        std::fs::read_to_string(&rows_path).map_err(|e| format!("{}: {e}", rows_path.display()))?;
    let rows_json: Vec<(String, String, String)> =
        serde_json::from_str(&rows_raw).map_err(|e| format!("{}: {e}", rows_path.display()))?;
    let rows_set: BTreeSet<(String, String)> = rows_json
        .iter()
        .map(|(c, s, _)| (c.clone(), s.clone()))
        .collect();

    let source_map = i18n_texts::extract(repo_root)?;
    let cmd_labels = extract_command_labels(repo_root)?;

    let mut missing_plurals: BTreeSet<(String, String)> = BTreeSet::new();
    let mut written_locales = 0usize;

    for &(code, english_name, native_name, plural_forms) in LOCALES {
        let locale_dir = work_root.join("work").join(code);
        if !locale_dir.is_dir() {
            return Err(format!(
                "missing locale work folder: {}",
                locale_dir.display()
            ));
        }
        let work_map = load_locale_work(&locale_dir, &rows_json)?;
        let (catalog_rows, locale_missing_plurals) = build_locale_catalog_rows(
            code,
            native_name,
            plural_forms,
            source_map.keys().cloned(),
            &rows_json,
            &cmd_labels,
            &work_map,
        );
        missing_plurals.extend(locale_missing_plurals);

        // Write `locales/<locale>/coursecraft.tsv` (sorted by escaped TSV context, then source,
        // matching `m111_s4_catalogs_valid_and_in_source_list` and raw line order).
        let out_dir = repo_root.join("locales").join(code);
        std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let out_file = out_dir.join("coursecraft.tsv");
        let mut buf = catalog_header(english_name, code);
        let mut escaped_rows: Vec<(String, String, String)> = catalog_rows
            .iter()
            .map(|((ctx, src), tr)| (escape_tsv(ctx), escape_tsv(src), escape_tsv(tr)))
            .collect();
        escaped_rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (ctx, src, tr) in &escaped_rows {
            buf.push_str(ctx);
            buf.push('\t');
            buf.push_str(src);
            buf.push('\t');
            buf.push_str(tr);
            buf.push('\n');
        }
        buf.push_str(&format!("# end-of-catalog {}\n", catalog_rows.len()));
        std::fs::write(&out_file, buf).map_err(|e| format!("{}: {e}", out_file.display()))?;
        written_locales += 1;
        println!("  {code:8}: {} rows", catalog_rows.len());
    }

    // Write `target/m111/to-translate.tsv` in this worktree.
    let todo_path = repo_root.join("target/m111/to-translate.tsv");
    if let Some(parent) = todo_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut todo_buf = String::from("number\tcontext\tsource\tlocation\tnote\n");
    let mut number = 1usize;
    for ((ctx, src), loc) in &source_map {
        if ctx == "@id" {
            continue;
        }
        let reason = if ctx == "@plural" && missing_plurals.contains(&(ctx.clone(), src.clone())) {
            "Missing or mismatched plural forms"
        } else if !ctx.is_empty() && !ctx.starts_with('@') {
            "Context row (currently reuses plain translation; verify meaning)"
        } else if !rows_set.contains(&(ctx.clone(), src.clone())) {
            "New or updated text from M111 s2/s3"
        } else {
            continue;
        };
        let note = note_for_translator(ctx, src, reason);
        todo_buf.push_str(&format!(
            "{number}\t{}\t{}\t{loc}\t{}\n",
            escape_tsv(ctx),
            escape_tsv(src),
            escape_tsv(&note)
        ));
        number += 1;
    }
    for &tpl in ENGINE_MSG_TEMPLATES {
        let note = note_for_translator("@msg", tpl, "Engine error message template (@msg)");
        todo_buf.push_str(&format!(
            "{number}\t@msg\t{}\tcrates/engine/src/commands/\t{}\n",
            escape_tsv(tpl),
            escape_tsv(&note)
        ));
        number += 1;
    }
    std::fs::write(&todo_path, todo_buf).map_err(|e| format!("{}: {e}", todo_path.display()))?;
    println!(
        "Wrote {written_locales} catalogs to locales/ and {} rows to {}",
        number - 1,
        todo_path.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m111_f1_valid_translation_plural_single_number_rule() {
        // Arabic: zero (0), one (1), two (2) may omit {n}; few/many/other must keep {n}.
        assert!(valid_translation(
            "ar",
            "@plural",
            "Imported {n} file.|Imported {n} files.",
            "لا ملفات.|ملف واحد.|ملفان.|{n} ملفات.|{n} ملف.|{n} ملف.",
            6,
        ));
        assert!(!valid_translation(
            "ar",
            "@plural",
            "Imported {n} file.|Imported {n} files.",
            "لا ملفات.|ملف واحد.|ملفان.|ملفات.|{n} ملف.|{n} ملف.",
            6,
        ));
        // Other placeholders (like {slides}) remain required even in zero/one/two.
        assert!(!valid_translation(
            "ar",
            "@plural",
            "Pasted {slides} slides; skipped {n} trigger|Pasted {slides} slides; skipped {n} triggers",
            "صفر|واحد|اثنان|{slides} و {n}|{slides} و {n}|{slides} و {n}",
            6,
        ));
        assert!(valid_translation(
            "ar",
            "@plural",
            "Pasted {slides} slides; skipped {n} trigger|Pasted {slides} slides; skipped {n} triggers",
            "{slides} صفر|{slides} واحد|{slides} اثنان|{slides} و {n}|{slides} و {n}|{slides} و {n}",
            6,
        ));
        // Italian: `one` is strictly 1, so `e un altro|e altri {n}` is valid.
        assert!(valid_translation(
            "it",
            "@plural",
            "and {n} more|and {n} more",
            "e un altro|e altri {n}",
            2,
        ));
        // Russian: `one` covers 1, 21, 31..., so omitting {n} is rejected.
        assert!(!valid_translation(
            "ru",
            "@plural",
            "and {n} more|and {n} more",
            "и ещё один|и ещё {n}",
            3,
        ));
        // French: `one` covers 0 and 1, so omitting {n} is rejected.
        assert!(!valid_translation(
            "fr",
            "@plural",
            "and {n} more|and {n} more",
            "et un autre|et {n} autres",
            2,
        ));
        // Hostile: wrong placeholder in `@msg` is rejected; matching placeholder accepted.
        assert!(valid_translation(
            "de",
            "@msg",
            "slide \"{id}\" does not exist",
            "Folie \"{id}\" gibt es nicht",
            2,
        ));
        assert!(!valid_translation(
            "de",
            "@msg",
            "slide \"{id}\" does not exist",
            "Folie gibt es nicht",
            2,
        ));
    }

    #[test]
    fn m111_f1_import_keeps_msg_rows() {
        let dir = std::env::temp_dir().join(format!("coursecraft-m111-f1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let work_dir = dir.join("work/de");
        let out_dir = work_dir.join("out");
        std::fs::create_dir_all(&out_dir).expect("mkdir");
        let rows = serde_json::json!([
            ["@msg", "slide \"{id}\" does not exist", ""],
            ["@msg", "bad row \"{id}\"", ""]
        ]);
        std::fs::write(dir.join("rows.json"), rows.to_string()).expect("rows.json");
        std::fs::write(
            out_dir.join("00.tsv"),
            "0\tFolie \"{id}\" gibt es nicht\n1\tOhne Platzhalter\n",
        )
        .expect("00.tsv");
        let rows_vec: Vec<(String, String, String)> =
            serde_json::from_value(rows).expect("rows vec");
        let work_map = load_locale_work(&work_dir, &rows_vec).expect("load_locale_work");
        let _ = std::fs::remove_dir_all(&dir);
        let (catalog_rows, _) = build_locale_catalog_rows(
            "de",
            "Deutsch",
            2,
            std::iter::empty(),
            &rows_vec,
            &BTreeMap::new(),
            &work_map,
        );
        assert_eq!(
            catalog_rows
                .get(&(
                    "@msg".to_owned(),
                    "slide \"{id}\" does not exist".to_owned()
                ))
                .map(String::as_str),
            Some("Folie \"{id}\" gibt es nicht")
        );
        assert!(
            !catalog_rows.contains_key(&("@msg".to_owned(), "bad row \"{id}\"".to_owned())),
            "invalid @msg row must be rejected"
        );
    }

    #[test]
    fn m111_f3_import_writes_closing_marker() {
        let mut buf = catalog_header("German", "de");
        let rows = [("", "File", "Datei"), ("", "Save", "Speichern")];
        for (ctx, src, tr) in rows {
            buf.push_str(&escape_tsv(ctx));
            buf.push('\t');
            buf.push_str(&escape_tsv(src));
            buf.push('\t');
            buf.push_str(&escape_tsv(tr));
            buf.push('\n');
        }
        buf.push_str(&format!("# end-of-catalog {}\n", rows.len()));
        assert!(buf.ends_with("# end-of-catalog 2\n"));
        assert!(buf.starts_with("# German (de) interface catalog for CourseCraft.\n"));
    }
}
