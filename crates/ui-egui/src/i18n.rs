//! Interface translations with craft-i18n (docs/ui/localization.md).
//!
//! The code holds the English; translations come from `locales/<locale>/coursecraft.tsv`
//! embedded at build time on desktop (`build.rs`; `CRAFT_I18N_DIR` may override)
//! and fetched on demand in the web editor. Every user-facing string goes through
//! [`tl!`](crate::tl) or one of the [`I18N`] lookups. A missing translation shows
//! the English; nothing fails.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, RwLock};

pub use craft_i18n::{Lang, ltr};

include!(concat!(env!("OUT_DIR"), "/craft_i18n.rs"));

/// The languages CourseCraft offers besides English, in sensible display order
/// (Latin scripts, Cyrillic, Indian scripts, East Asian).
/// Arabic (`ar`) and Urdu (`ur`) wait for right-to-left layout (M111 step 7):
/// adding them here is a single line.
pub const OFFERED: &[&str] = &[
    "de", "es", "fr", "id", "it", "nl", "pl", "pt-br", "tr", "ru", "bn", "gu", "hi", "kn", "ml",
    "mr", "or", "pa", "ta", "te", "ja", "ko", "zh-hans", "zh-hant", "ar", "ur",
];

/// The saved language setting that follows the system language.
pub const AUTO: &str = "auto";

/// Parsed `@msg` template for matching dynamic engine error messages.
#[derive(Clone, Debug)]
struct MsgTemplate {
    /// Alternating literal segments: `literals.len() == placeholders.len() + 1`.
    literals: Vec<String>,
    placeholders: Vec<String>,
    translation: String,
    /// Total byte length of literal text, used to prefer more specific templates.
    literal_len: usize,
}

/// Runtime catalog loaded on demand (used by the web editor and tests).
#[derive(Default)]
struct RuntimeCatalog {
    rows: HashMap<(String, String), String>,
    plurals: HashMap<String, String>,
    msg_templates: Vec<MsgTemplate>,
}

/// Probe catalogs returning each CLDR plural category index as ASCII digits (`0`..`5`).
static PLURAL_PROBE_EMBEDDED: &craft_i18n::Embedded = &[
    ("ar", "@plural\t1|2\t0|1|2|3|4|5\n", ""),
    ("bn", "@plural\t1|2\t0|1\n", ""),
    ("de", "@plural\t1|2\t0|1\n", ""),
    ("es", "@plural\t1|2\t0|1\n", ""),
    ("fr", "@plural\t1|2\t0|1\n", ""),
    ("gu", "@plural\t1|2\t0|1\n", ""),
    ("hi", "@plural\t1|2\t0|1\n", ""),
    ("id", "@plural\t1|2\t0\n", ""),
    ("it", "@plural\t1|2\t0|1\n", ""),
    ("ja", "@plural\t1|2\t0\n", ""),
    ("kn", "@plural\t1|2\t0|1\n", ""),
    ("ko", "@plural\t1|2\t0\n", ""),
    ("ml", "@plural\t1|2\t0|1\n", ""),
    ("mr", "@plural\t1|2\t0|1\n", ""),
    ("nl", "@plural\t1|2\t0|1\n", ""),
    ("or", "@plural\t1|2\t0|1\n", ""),
    ("pa", "@plural\t1|2\t0|1\n", ""),
    ("pl", "@plural\t1|2\t0|1|2\n", ""),
    ("pt-br", "@plural\t1|2\t0|1\n", ""),
    ("ru", "@plural\t1|2\t0|1|2\n", ""),
    ("ta", "@plural\t1|2\t0|1\n", ""),
    ("te", "@plural\t1|2\t0|1\n", ""),
    ("tr", "@plural\t1|2\t0|1\n", ""),
    ("ur", "@plural\t1|2\t0|1\n", ""),
    ("zh-hans", "@plural\t1|2\t0\n", ""),
    ("zh-hant", "@plural\t1|2\t0\n", ""),
];

static PLURAL_PROBE_I18N: LazyLock<craft_i18n::I18n> = LazyLock::new(|| {
    let (i18n, _) = craft_i18n::I18n::new(PLURAL_PROBE_EMBEDDED, OFFERED);
    i18n
});

/// Expected number of CLDR cardinal plural forms for `code`.
#[must_use]
pub fn plural_form_count(code: &str) -> usize {
    match code.trim().to_ascii_lowercase().as_str() {
        "ar" => 6,
        "pl" | "ru" | "uk" | "cs" | "sk" | "hr" | "sr" | "sr-latn" | "ro" | "lt" | "he" => 3,
        "id" | "ja" | "ko" | "vi" | "th" | "ms" | "zh-hans" | "zh-hant" => 1,
        _ => 2,
    }
}

/// Plural form indices whose CLDR cardinal category stands for exactly one whole number,
/// so a natural translation may omit `{n}` in those forms while keeping all other placeholders.
pub(crate) fn single_number_plural_indices(code: &str) -> &'static [usize] {
    match code.trim().to_ascii_lowercase().as_str() {
        // CLDR: zero=0, one=1, two=2
        "ar" => &[0, 1, 2],
        // CLDR: one is strictly i=1 and v=0
        "de" | "es" | "it" | "ml" | "mr" | "nl" | "or" | "pl" | "ta" | "te" | "tr" | "ur" => &[0],
        // Others: one covers multiple numbers (e.g. fr/hi/bn/pt-br cover 0 and 1; ru covers 1,21,31…)
        // or the locale has a single `other` form.
        _ => &[],
    }
}

fn sorted_placeholders(s: &str) -> Vec<&str> {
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

fn sorted_placeholders_without_n(s: &str) -> Vec<&str> {
    let mut out = sorted_placeholders(s);
    if let Some(pos) = out.iter().position(|&p| p == "n") {
        out.remove(pos);
    }
    out
}

fn check_plural_row(code: &str, source: &str, translation: &str) -> Result<(), String> {
    let eng: Vec<&str> = source.split('|').collect();
    let [one, other] = eng.as_slice() else {
        return Err("plural source text must be one|other".to_owned());
    };
    if one.is_empty() || other.is_empty() {
        return Err("plural source forms must be nonempty".to_owned());
    }
    let expected = sorted_placeholders(other);
    let expected_no_n = sorted_placeholders_without_n(other);
    let one_ph = sorted_placeholders(one);
    if one_ph != expected && one_ph != expected_no_n {
        return Err("plural source forms must have the same placeholders".to_owned());
    }
    let forms_expected = plural_form_count(code);
    let forms: Vec<&str> = translation.split('|').collect();
    if forms.len() != forms_expected || forms.iter().any(|f| f.trim().is_empty()) {
        return Err(format!("expected {forms_expected} nonempty plural forms"));
    }
    let single_indices = single_number_plural_indices(code);
    for (idx, form) in forms.iter().enumerate() {
        let ph = sorted_placeholders(form);
        let ok = if single_indices.contains(&idx) {
            ph == expected || ph == expected_no_n
        } else {
            ph == expected
        };
        if !ok {
            return Err("plural form placeholders differ from the source text".to_owned());
        }
    }
    Ok(())
}

/// Compiled `@plural` rows per locale from `CRAFT_I18N`, accepting single-number forms
/// that omit `{n}` (which `craft-i18n` v0.1.0 skips).
static EMBEDDED_PLURALS: LazyLock<HashMap<String, HashMap<String, String>>> = LazyLock::new(|| {
    let mut by_locale = HashMap::new();
    for &(code, shared, app) in CRAFT_I18N {
        let lower = code.to_ascii_lowercase();
        let mut plurals = HashMap::new();
        for text in [shared, app] {
            let text = text.strip_prefix('\u{feff}').unwrap_or(text);
            for line in text.split('\n') {
                let line = line.strip_suffix('\r').unwrap_or(line);
                if !line.starts_with("@plural\t") {
                    continue;
                }
                if let Ok((_, src, tr)) = parse_catalog_row(&lower, line) {
                    plurals.insert(src, tr);
                }
            }
        }
        if !plurals.is_empty() {
            by_locale.insert(lower, plurals);
        }
    }
    by_locale
});

/// Compiled `@msg` templates per locale from `CRAFT_I18N`.
static EMBEDDED_MSGS: LazyLock<HashMap<String, Vec<MsgTemplate>>> = LazyLock::new(|| {
    let mut by_locale = HashMap::new();
    for &(code, shared, app) in CRAFT_I18N {
        let lower = code.to_ascii_lowercase();
        let mut templates = Vec::new();
        for text in [shared, app] {
            parse_msg_templates_from_tsv(&lower, text, &mut templates);
        }
        sort_msg_templates(&mut templates);
        if !templates.is_empty() {
            by_locale.insert(lower, templates);
        }
    }
    by_locale
});

/// Bumped whenever a runtime catalog is installed (web on-demand loading).
static CATALOG_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Monotonic generation counter for runtime-loaded catalogs.
#[must_use]
pub fn catalog_generation() -> u64 {
    CATALOG_GEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Representative words from `code`'s loaded catalog for measuring the font's
/// real vertical ink extent. Selects words that introduce unseen non-ASCII
/// characters or non-ASCII `(prev, ch)` pairs (covering conjuncts, stacked
/// consonants, and diacritics in any script without a hardcoded language list).
/// Returns an empty list for English or when no catalog is loaded.
#[must_use]
pub fn sample_strings_for_metrics(code: &str) -> Vec<String> {
    use std::collections::HashSet;
    let lower = code.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "en" || lower == "pseudo" {
        return Vec::new();
    }
    const MAX_WORDS: usize = 500;
    const MAX_BYTES: usize = 8_000;
    let mut seen_chars: HashSet<char> = HashSet::new();
    let mut seen_pairs: HashSet<(char, char)> = HashSet::new();
    let mut samples: Vec<String> = Vec::new();
    let mut total_bytes = 0usize;

    let mut visit = |text: &str| {
        if samples.len() >= MAX_WORDS || total_bytes >= MAX_BYTES {
            return;
        }
        for raw_word in text.split_whitespace() {
            let word = raw_word.trim_matches(|c: char| {
                c.is_ascii_punctuation() || matches!(c, '…' | '“' | '”' | '‘' | '’' | '।' | '॥')
            });
            if word.is_empty() || word.is_ascii() {
                continue;
            }
            let mut contributes = false;
            let mut prev: Option<char> = None;
            for ch in word.chars() {
                if !ch.is_ascii() && seen_chars.insert(ch) {
                    contributes = true;
                }
                if let Some(p) = prev
                    && (!p.is_ascii() || !ch.is_ascii())
                    && seen_pairs.insert((p, ch))
                {
                    contributes = true;
                }
                prev = Some(ch);
            }
            if contributes {
                total_bytes = total_bytes.saturating_add(word.len());
                samples.push(word.to_owned());
                if samples.len() >= MAX_WORDS || total_bytes >= MAX_BYTES {
                    return;
                }
            }
        }
    };

    if !cfg!(target_arch = "wasm32") {
        if let Some(&(_, shared, app)) = CRAFT_I18N
            .iter()
            .find(|(c, _, _)| c.eq_ignore_ascii_case(&lower))
        {
            for tsv in [app, shared] {
                let tsv = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
                for line in tsv.split('\n') {
                    let line = line.strip_suffix('\r').unwrap_or(line);
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    let mut cols = line.splitn(3, '\t');
                    if let (Some(_), Some(_), Some(tr)) = (cols.next(), cols.next(), cols.next())
                        && !tr.is_empty()
                    {
                        visit(&unescape_tsv(tr));
                    }
                }
            }
        }
    } else if let Ok(map) = RUNTIME_CATALOGS.read()
        && let Some(cat) = map.get(&lower)
    {
        for tr in cat.rows.values() {
            visit(tr);
        }
    }
    samples
}

/// Runtime catalogs installed on demand (web editor fetches `./locales/<code>/coursecraft.tsv`).
static RUNTIME_CATALOGS: LazyLock<RwLock<BTreeMap<String, RuntimeCatalog>>> =
    LazyLock::new(|| RwLock::new(BTreeMap::new()));

/// Build the global [`I18N`] with Latin digits (`0-9`) in every language.
pub static I18N: LazyLock<craft_i18n::I18n> = LazyLock::new(|| {
    let (i18n, problems) = craft_i18n::I18n::new(CRAFT_I18N, OFFERED);
    i18n.set_format(craft_i18n::Format::new(
        &craft_i18n::Region::system(),
        craft_i18n::Digits::Latin,
    ));
    for problem in &problems {
        log::warn!("translation catalog: {problem}");
    }
    i18n
});

thread_local! {
    /// The language the editor draws in on this thread. The editor sets it at
    /// the start of every frame from the saved setting.
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::EN) };
}

/// The language strings are looked up in on this thread.
#[must_use]
pub fn current() -> Lang {
    CURRENT.with(Cell::get)
}

/// Draw in `lang` on this thread from now on.
pub fn set_current(lang: Lang) {
    CURRENT.with(|c| c.set(lang));
}

/// Interface direction for the current language (reads `craft_i18n::direction`
/// through `craft_ui::direction::resolve`, so `CRAFT_UI_DIRECTION=rtl|ltr`
/// overrides for testing).
#[must_use]
pub fn direction() -> craft_i18n::Direction {
    let code = I18N.code(current());
    craft_ui::direction::resolve(code, craft_ui::direction::Setting::Language)
}

/// True when the editor interface is drawn right to left (`ar`, `ur`, …).
#[must_use]
pub fn is_rtl() -> bool {
    direction() == craft_i18n::Direction::Rtl
}

/// A vertically centred horizontal row in reading order.
#[must_use]
pub fn row_layout() -> egui::Layout {
    if is_rtl() {
        egui::Layout::right_to_left(egui::Align::Center)
    } else {
        egui::Layout::left_to_right(egui::Align::Center)
    }
}

/// A vertically centred horizontal row pinned to the reading end (dialog footer
/// buttons, status bar zoom/info strip, panel collapse buttons).
#[must_use]
pub fn trailing_layout() -> egui::Layout {
    if is_rtl() {
        egui::Layout::left_to_right(egui::Align::Center)
    } else {
        egui::Layout::right_to_left(egui::Align::Center)
    }
}

/// Horizontal alignment at the reading start (`Min` in LTR, `Max` in RTL).
#[must_use]
pub fn start_align() -> egui::Align {
    if is_rtl() {
        egui::Align::Max
    } else {
        egui::Align::Min
    }
}

/// A top-down column whose items align against the reading start (`Min` in LTR,
/// `Max` in RTL). Nested `ui.horizontal*` calls inside it follow automatically.
#[must_use]
pub fn column_layout() -> egui::Layout {
    egui::Layout::top_down(start_align())
}

/// Draw `add_contents` in a top-down column aligned to the reading start.
/// Drop-in replacement for `ui.vertical(...)` inside panels and dialogs.
pub fn column<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    ui.scope_builder(egui::UiBuilder::new().layout(column_layout()), add_contents)
}

/// Two-axis alignment anchored at the reading start (`LEFT` in LTR, `RIGHT` in RTL).
#[must_use]
pub fn start_align2(valign: egui::Align) -> egui::Align2 {
    egui::Align2([start_align(), valign])
}

/// The x coordinate of `rect`'s reading-start edge (`left` in LTR, `right` in RTL).
#[must_use]
pub fn start_x(rect: egui::Rect) -> f32 {
    if is_rtl() { rect.right() } else { rect.left() }
}

/// The x coordinate of `rect`'s reading-end edge (`right` in LTR, `left` in RTL).
#[must_use]
pub fn end_x(rect: egui::Rect) -> f32 {
    if is_rtl() { rect.left() } else { rect.right() }
}

/// Single-line text edit alignment at the reading start, vertically centred.
#[must_use]
pub fn text_edit_align() -> egui::Align2 {
    if is_rtl() {
        egui::Align2::RIGHT_CENTER
    } else {
        egui::Align2::LEFT_CENTER
    }
}

/// `1.0` in LTR or `-1.0` in RTL, for reading-order offsets.
#[must_use]
pub fn forward() -> f32 {
    if is_rtl() { -1.0 } else { 1.0 }
}

/// Breadcrumb chevron separator in reading order (`›` in LTR, `‹` in RTL).
#[must_use]
pub fn dir_sep() -> &'static str {
    if is_rtl() { "‹" } else { "›" }
}

/// Replace LTR breadcrumb chevrons (`›`) with `‹` when drawing right to left.
#[must_use]
pub fn mirror_breadcrumbs(text: &str) -> String {
    if is_rtl() && text.contains('›') {
        text.replace('›', "‹")
    } else {
        text.to_owned()
    }
}

/// Mirror a directional interface icon (back/next, collapse/expand, undo/redo,
/// indent/outdent) when drawing right to left. Never call this for media
/// transport, canvas rotation, dials, refresh, alignment pictures, or brand marks.
#[must_use]
pub fn mirror_icon(icon: coursecraft_render::Icon) -> coursecraft_render::Icon {
    if !is_rtl() {
        return icon;
    }
    match icon {
        coursecraft_render::Icon::ArrowLeft => coursecraft_render::Icon::ArrowRight,
        coursecraft_render::Icon::ArrowRight => coursecraft_render::Icon::ArrowLeft,
        coursecraft_render::Icon::CaretLeft => coursecraft_render::Icon::CaretRight,
        coursecraft_render::Icon::CaretRight => coursecraft_render::Icon::CaretLeft,
        coursecraft_render::Icon::ArrowCounterClockwise => coursecraft_render::Icon::ArrowClockwise,
        coursecraft_render::Icon::ArrowClockwise => coursecraft_render::Icon::ArrowCounterClockwise,
        other => other,
    }
}

/// Offered languages in picker display order (English first, then [`OFFERED`]).
#[must_use]
pub fn picker_languages() -> Vec<Lang> {
    let mut out = vec![Lang::EN];
    for code in OFFERED {
        if let Some(lang) = I18N.from_code(code)
            && !out.contains(&lang)
        {
            out.push(lang);
        }
    }
    out
}

/// True when `code` needs an installed system font on desktop (Japanese, Chinese, Korean).
#[must_use]
pub fn needs_cjk_font(code: &str) -> bool {
    let lower = code.trim().to_ascii_lowercase().replace('_', "-");
    lower == "ja"
        || lower.starts_with("ja-")
        || lower == "ko"
        || lower.starts_with("ko-")
        || lower == "zh"
        || lower.starts_with("zh-")
}

/// Bilingual missing-font notice for Japanese, Chinese or Korean.
#[must_use]
pub fn missing_cjk_font_notice(code: &str) -> Option<&'static str> {
    let lower = code.trim().to_ascii_lowercase().replace('_', "-");
    if lower == "ja" || lower.starts_with("ja-") {
        Some(
            "No Japanese font is installed on this computer. 日本語フォントがインストールされていません。",
        )
    } else if lower == "ko" || lower.starts_with("ko-") {
        Some("No Korean font is installed on this computer. 한국어 글꼴이 설치되어 있지 않습니다.")
    } else if lower == "zh-hant"
        || lower.starts_with("zh-hant-")
        || lower == "zh-tw"
        || lower.starts_with("zh-tw-")
        || lower == "zh-hk"
        || lower.starts_with("zh-hk-")
    {
        Some(
            "No Traditional Chinese font is installed on this computer. 這台電腦未安裝繁體中文字型。",
        )
    } else if lower == "zh" || lower.starts_with("zh-") {
        Some("No Simplified Chinese font is installed on this computer. 此电脑未安装简体中文字体。")
    } else {
        None
    }
}

/// True when a full catalog for `code` is already available without fetching.
#[must_use]
pub fn is_catalog_loaded(code: &str) -> bool {
    let lower = code.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "en" || lower == "pseudo" {
        return true;
    }
    if !cfg!(target_arch = "wasm32") {
        return CRAFT_I18N
            .iter()
            .any(|(c, _, app)| c.eq_ignore_ascii_case(&lower) && app.lines().count() > 2);
    }
    RUNTIME_CATALOGS
        .read()
        .ok()
        .is_some_and(|map| map.contains_key(&lower))
}

/// Validate and parse one catalog TSV row using the same rules as `craft-i18n`,
/// except that `@plural` forms whose CLDR category stands for exactly one whole
/// number may omit `{n}` while preserving every other placeholder.
fn parse_catalog_row(code: &str, line: &str) -> Result<(String, String, String), String> {
    let mut cols = line.split('\t');
    let (Some(raw_ctx), Some(raw_src), Some(raw_tr), None) =
        (cols.next(), cols.next(), cols.next(), cols.next())
    else {
        let count = line.split('\t').count();
        return Err(format!("{count} columns; expected 3"));
    };
    if line
        .chars()
        .any(|c| c != '\t' && (c.is_control() || c == '\u{feff}'))
    {
        return Err("invisible character in the row".to_owned());
    }
    let ctx = unescape_tsv_strict(raw_ctx)?;
    let src = unescape_tsv_strict(raw_src)?;
    let tr = unescape_tsv_strict(raw_tr)?;
    if src.is_empty() || tr.is_empty() || tr.trim().is_empty() {
        return Err("empty source text or translation".to_owned());
    }
    match ctx.as_str() {
        "@id" => {}
        "@plural" => check_plural_row(code, &src, &tr)?,
        c if c.starts_with('@') && c != "@msg" => {
            return Err(format!("unknown reserved context {c:?}"));
        }
        _ => {
            if sorted_placeholders(&src) != sorted_placeholders(&tr) {
                return Err("placeholders differ from the source text".to_owned());
            }
            if src.ends_with('…') != tr.ends_with('…') {
                return Err("trailing … differs from the source text".to_owned());
            }
        }
    }
    Ok((ctx, src, tr))
}

/// Validate all embedded catalogs under CourseCraft's catalog rules (including
/// single-number `@plural` forms omitting `{n}`).
#[cfg(test)]
pub(crate) fn check_embedded_catalogs() -> Vec<String> {
    use std::collections::HashSet;
    let mut problems = Vec::new();
    for &(code, shared, app) in CRAFT_I18N {
        let lower = code.to_ascii_lowercase();
        for (name, tsv) in [("common", shared), ("app", app)] {
            let text = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
            let mut seen = HashSet::new();
            for (i, line) in text.split('\n').enumerate() {
                let line = line.strip_suffix('\r').unwrap_or(line);
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                match parse_catalog_row(&lower, line) {
                    Ok((ctx, src, _)) => {
                        if !seen.insert((ctx, src)) {
                            problems.push(format!(
                                "{lower}/{name}: line {}: defined twice (same context and source text); the first is kept",
                                i + 1
                            ));
                        }
                    }
                    Err(e) => problems.push(format!("{lower}/{name}: line {}: {e}", i + 1)),
                }
            }
        }
    }
    problems
}

/// Prefix of the closing marker line appended to complete generated catalogs.
pub const END_OF_CATALOG_PREFIX: &str = "# end-of-catalog ";

/// True when `first_line` is the CourseCraft catalog header for `code`.
#[must_use]
pub fn catalog_header_matches(code: &str, first_line: &str) -> bool {
    let lower = code.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    let line = first_line.trim_end_matches('\r');
    let suffix = format!("({lower}) interface catalog for CourseCraft.");
    line.starts_with("# ") && line.ends_with(&suffix)
}

/// Validate a complete fetched catalog TSV from header line to closing marker.
///
/// Rejects empty bodies, missing trailing newlines, wrong or missing headers,
/// non-comment garbage lines (such as HTML error pages), malformed rows, and
/// a missing `# end-of-catalog <count>` closing line or fewer rows than it declares.
/// Returns the validated data-row count on success.
pub fn validate_catalog_tsv(code: &str, tsv: &str) -> Result<usize, String> {
    let lower = code.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "en" || lower == "pseudo" {
        return Err(format!("invalid catalog locale {code:?}"));
    }
    let text = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
    let body = text
        .strip_suffix('\n')
        .ok_or_else(|| "catalog does not end with a newline".to_owned())?;
    let lines: Vec<&str> = body
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let Some(first) = lines.first() else {
        return Err("catalog is empty".to_owned());
    };
    if !catalog_header_matches(&lower, first) {
        return Err(format!("missing or mismatched catalog header for {lower}"));
    }
    let Some(end_idx) = lines.iter().rposition(|l| !l.is_empty()) else {
        return Err("catalog is empty".to_owned());
    };
    if end_idx == 0 {
        return Err("catalog has no closing marker".to_owned());
    }
    let marker_line = lines.get(end_idx).copied().unwrap_or_default();
    let count_str = marker_line
        .strip_prefix(END_OF_CATALOG_PREFIX)
        .ok_or_else(|| "missing closing end-of-catalog marker".to_owned())?;
    if count_str.is_empty() || !count_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid end-of-catalog row count".to_owned());
    }
    let expected: usize = count_str
        .parse()
        .map_err(|_| "invalid end-of-catalog row count".to_owned())?;
    if expected == 0 {
        return Err("catalog declares zero rows".to_owned());
    }
    let mut rows = 0usize;
    for (i, &line) in lines.iter().enumerate().take(end_idx).skip(1) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        parse_catalog_row(&lower, line).map_err(|e| format!("line {}: {e}", i + 1))?;
        rows = rows.saturating_add(1);
    }
    // More rows than declared is fine: somebody added a line by hand. Fewer means lost text.
    if rows < expected {
        return Err(format!(
            "catalog is incomplete: found {rows} rows, expected {expected}"
        ));
    }
    Ok(rows)
}

/// Validate a complete catalog TSV and, only if valid, install it for `code`.
pub fn install_runtime_catalog_checked(code: &str, tsv: &str) -> Result<usize, String> {
    let count = validate_catalog_tsv(code, tsv)?;
    install_runtime_catalog(code, tsv);
    Ok(count)
}

/// Install a fetched catalog TSV for `code` at runtime (web on-demand loading).
/// Rows are validated one by one using the same rules as embedded catalogs;
/// invalid rows are skipped and logged. Older files without the closing marker
/// line are still accepted here.
pub fn install_runtime_catalog(code: &str, tsv: &str) {
    use std::collections::HashSet;
    let lower = code.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "en" || lower == "pseudo" {
        return;
    }
    let mut cat = RuntimeCatalog::default();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let text = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
    for (i, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (ctx, src, tr) = match parse_catalog_row(&lower, line) {
            Ok(row) => row,
            Err(e) => {
                log::warn!("runtime catalog {lower}: line {}: {e}; row skipped", i + 1);
                continue;
            }
        };
        if !seen.insert((ctx.clone(), src.clone())) {
            log::warn!(
                "runtime catalog {lower}: line {}: duplicate row; the first is kept",
                i + 1
            );
            continue;
        }
        if ctx == "@plural" {
            cat.plurals.insert(src, tr);
            continue;
        }
        if ctx == "@msg"
            && src.contains('{')
            && let Some(tpl) = parse_msg_template(&src, &tr)
        {
            cat.msg_templates.push(tpl);
        }
        cat.rows.insert((ctx, src), tr);
    }
    sort_msg_templates(&mut cat.msg_templates);
    if let Ok(mut map) = RUNTIME_CATALOGS.write() {
        map.insert(lower, cat);
        CATALOG_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

fn unescape_tsv_strict(s: &str) -> Result<String, String> {
    if !s.contains('\\') {
        return Ok(s.to_owned());
    }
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
            Some(other) => return Err(format!("unknown escape \\{other}")),
            None => return Err("trailing backslash".to_owned()),
        }
    }
    Ok(out)
}

fn unescape_tsv(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_owned();
    }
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

fn parse_msg_template(source: &str, translation: &str) -> Option<MsgTemplate> {
    let mut literals = Vec::new();
    let mut placeholders = Vec::new();
    let mut rest = source;
    while let Some((before, after_open)) = rest.split_once('{') {
        if before.is_empty() && !placeholders.is_empty() {
            // Adjacent placeholders `{a}{b}` can never match reliably.
            return None;
        }
        let (name, after_close) = after_open.split_once('}')?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        if placeholders.len() >= 16 {
            return None;
        }
        literals.push(before.to_owned());
        placeholders.push(name.to_owned());
        rest = after_close;
    }
    if rest.contains('{') {
        return None;
    }
    literals.push(rest.to_owned());
    let literal_len: usize = literals.iter().map(String::len).sum();
    if literal_len == 0 || placeholders.is_empty() {
        return None;
    }
    Some(MsgTemplate {
        literals,
        placeholders,
        translation: translation.to_owned(),
        literal_len,
    })
}

fn parse_msg_templates_from_tsv(code: &str, tsv: &str, out: &mut Vec<MsgTemplate>) {
    let text = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if !line.starts_with("@msg\t") {
            continue;
        }
        let Ok((_, src, tr)) = parse_catalog_row(code, line) else {
            continue;
        };
        if src.contains('{')
            && let Some(tpl) = parse_msg_template(&src, &tr)
        {
            out.push(tpl);
        }
    }
}

fn sort_msg_templates(templates: &mut [MsgTemplate]) {
    templates.sort_by_key(|a| std::cmp::Reverse(a.literal_len));
}

fn match_msg_template<'a>(tpl: &'a MsgTemplate, input: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    if input.len() > 8192 {
        return None;
    }
    let first = tpl.literals.first()?;
    let mut rest = input.strip_prefix(first.as_str())?;
    let mut args = Vec::with_capacity(tpl.placeholders.len());
    for (i, name) in tpl.placeholders.iter().enumerate() {
        let next_lit = tpl.literals.get(i + 1)?;
        let is_last = i + 1 == tpl.placeholders.len();
        if is_last && next_lit.is_empty() {
            args.push((name.as_str(), rest));
            rest = "";
        } else if is_last {
            let value = rest.strip_suffix(next_lit.as_str())?;
            args.push((name.as_str(), value));
            rest = "";
        } else {
            let pos = rest.find(next_lit.as_str())?;
            let value = rest.get(..pos)?;
            args.push((name.as_str(), value));
            rest = rest.get(pos + next_lit.len()..)?;
        }
    }
    rest.is_empty().then_some(args)
}

/// Look up a runtime-installed string (web on-demand catalog).
fn runtime_lookup(lang: Lang, context: &str, source: &str) -> Option<String> {
    if !cfg!(target_arch = "wasm32") && RUNTIME_CATALOGS.read().ok()?.is_empty() {
        return None;
    }
    let code = I18N.code(lang);
    let map = RUNTIME_CATALOGS.read().ok()?;
    let cat = map.get(code)?;
    cat.rows
        .get(&(context.to_owned(), source.to_owned()))
        .cloned()
        .or_else(|| {
            if !context.is_empty() && !context.starts_with('@') {
                cat.rows.get(&(String::new(), source.to_owned())).cloned()
            } else {
                None
            }
        })
}

/// Record a `(context, source)` lookup when `COURSECRAFT_I18N_RECORD` is set in tests.
#[cfg(test)]
pub(crate) fn record_lookup(context: &str, source: &str) {
    use std::collections::HashSet;
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};

    struct Recorder {
        path: std::path::PathBuf,
        seen: HashSet<(String, String)>,
    }

    static RECORDER: OnceLock<Option<Mutex<Recorder>>> = OnceLock::new();
    let Some(lock) = RECORDER
        .get_or_init(|| {
            let path = std::env::var_os("COURSECRAFT_I18N_RECORD")?;
            if path.is_empty() {
                return None;
            }
            Some(Mutex::new(Recorder {
                path: std::path::PathBuf::from(path),
                seen: HashSet::new(),
            }))
        })
        .as_ref()
    else {
        return;
    };

    if source.is_empty() {
        return;
    }
    if let Ok(mut rec) = lock.lock()
        && rec.seen.insert((context.to_owned(), source.to_owned()))
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&rec.path)
    {
        let esc_ctx = context
            .replace('\\', "\\\\")
            .replace('\t', "\\t")
            .replace('\n', "\\n")
            .replace('\r', "");
        let esc_src = source
            .replace('\\', "\\\\")
            .replace('\t', "\\t")
            .replace('\n', "\\n")
            .replace('\r', "");
        let _ = writeln!(file, "{esc_ctx}\t{esc_src}");
    }
}

/// Right-to-left mark (UAX #9 strong R, zero width).
pub const RLM: char = '\u{200F}';

/// True when `c` is an Arabic-script letter (excluding digits, spaces, and punctuation).
#[must_use]
pub const fn is_arabic_letter(c: char) -> bool {
    matches!(
        c as u32,
        0x0620..=0x064A
            | 0x066E..=0x06D3
            | 0x06D5
            | 0x06EE..=0x06EF
            | 0x06FA..=0x06FC
            | 0x06FF
            | 0x0750..=0x077F
            | 0x0870..=0x08FF
            | 0xFB50..=0xFD3D
            | 0xFD40..=0xFDFF
            | 0xFE70..=0xFEFC
    )
}

/// True when `s` contains at least one Arabic-script letter.
#[must_use]
pub fn has_arabic_letter(s: &str) -> bool {
    s.chars().any(is_arabic_letter)
}

/// True when `c` is a strong right-to-left script letter (Arabic, Hebrew, Syriac, Thaana, etc.).
const fn is_rtl_letter(c: char) -> bool {
    is_arabic_letter(c)
        || matches!(
            c as u32,
            0x0590..=0x05FF | 0x0700..=0x074F | 0x0780..=0x07BF | 0xFB1D..=0xFB4F
        )
}

/// True when a paragraph containing an Arabic letter needs a leading RLM so its
/// base direction is RTL even if it begins with a Latin word, `{name}` placeholder,
/// quoted/bracketed Latin word, or number followed by a Latin token.
fn paragraph_needs_rlm(para: &str) -> bool {
    if para.starts_with(RLM) || !has_arabic_letter(para) {
        return false;
    }
    for c in para.chars() {
        if c == RLM {
            return false;
        }
        // A leading placeholder may be filled with a strong LTR value later.
        if c == '{' {
            return true;
        }
        if is_rtl_letter(c) {
            return false;
        }
        if c.is_alphabetic() {
            return true;
        }
    }
    false
}

/// Remove RLM marks inserted for interface RTL paragraph direction.
#[must_use]
pub fn strip_rlm(s: &str) -> String {
    if !s.contains(RLM) {
        return s.to_owned();
    }
    s.chars().filter(|&c| c != RLM).collect()
}

/// Apply leading RLM marks to any paragraph containing an Arabic letter whose
/// UAX #9 auto direction would otherwise be LTR. Returns `None` when no mark is needed.
fn apply_rtl_marks_if_needed(s: &str) -> Option<String> {
    if !is_rtl() || !has_arabic_letter(s) {
        return None;
    }
    if !s.split('\n').any(paragraph_needs_rlm) {
        return None;
    }
    let mut out = String::with_capacity(s.len() + 6);
    for (idx, para) in s.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        if paragraph_needs_rlm(para) {
            out.push(RLM);
        }
        out.push_str(para);
    }
    Some(out)
}

fn with_rtl_mark_owned(s: String) -> String {
    apply_rtl_marks_if_needed(&s).unwrap_or(s)
}

fn with_rtl_mark_str(s: &str) -> &str {
    let Some(marked) = apply_rtl_marks_if_needed(s) else {
        return s;
    };
    intern_marked_str(marked)
}

/// Intern RLM-marked catalog strings (bounded by the small subset of ar/ur rows
/// that contain Arabic letters and begin with a non-RTL character or `{placeholder}`).
fn intern_marked_str(s: String) -> &'static str {
    static INTERN: LazyLock<RwLock<HashMap<String, &'static str>>> =
        LazyLock::new(|| RwLock::new(HashMap::new()));
    if let Ok(map) = INTERN.read()
        && let Some(&cached) = map.get(&s)
    {
        return cached;
    }
    if let Ok(mut map) = INTERN.write() {
        if let Some(&cached) = map.get(&s) {
            return cached;
        }
        let leaked: &'static str = Box::leak(s.clone().into_boxed_str());
        map.insert(s, leaked);
        return leaked;
    }
    Box::leak(s.into_boxed_str())
}

/// egui plugin that strips RLM marks added for RTL interface text from AccessKit
/// node labels and non-editable values so screen readers and tests never see them.
pub(crate) struct StripAccessKitRlmPlugin;

impl egui::Plugin for StripAccessKitRlmPlugin {
    fn debug_name(&self) -> &'static str {
        "coursecraft_strip_accesskit_rlm"
    }

    fn output_hook(&mut self, _ctx: &egui::Context, output: &mut egui::FullOutput) {
        let Some(update) = output.platform_output.accesskit_update.as_mut() else {
            return;
        };
        for (_, node) in &mut update.nodes {
            if let Some(label) = node.label()
                && label.contains(RLM)
            {
                let clean = strip_rlm(label);
                node.set_label(clean);
            }
            if !matches!(
                node.role(),
                egui::Role::TextInput | egui::Role::MultilineTextInput
            ) && let Some(value) = node.value()
                && value.contains(RLM)
            {
                let clean = strip_rlm(value);
                node.set_value(clean);
            }
        }
    }
}

/// Plain lookup in the current language.
#[must_use]
pub fn t(source: &str) -> &str {
    #[cfg(test)]
    record_lookup("", source);
    let lang = current();
    if let Some(owned) = runtime_lookup(lang, "", source) {
        return leak_runtime_str(with_rtl_mark_owned(owned));
    }
    with_rtl_mark_str(I18N.t(lang, source))
}

/// Disambiguated lookup in the current language.
#[must_use]
pub fn tc<'a>(context: &str, source: &'a str) -> &'a str {
    #[cfg(test)]
    record_lookup(context, source);
    let lang = current();
    if let Some(owned) = runtime_lookup(lang, context, source) {
        return leak_runtime_str(with_rtl_mark_owned(owned));
    }
    with_rtl_mark_str(I18N.tc(lang, context, source))
}

/// `message` without the ` (2 of 3)` at its end, and the two numbers.
fn split_numbered(message: &str) -> Option<(&str, u32, u32)> {
    let (base, tail) = message.strip_suffix(')')?.rsplit_once(" (")?;
    let (number, total) = tail.split_once(" of ")?;
    Some((base, number.parse().ok()?, total.parse().ok()?))
}

/// Translate a dynamic engine error or status message using exact match first,
/// then `@msg` template matching (e.g. `slide "{id}" does not exist`).
#[must_use]
pub fn t_msg(message: &str) -> String {
    #[cfg(test)]
    record_lookup("", message);
    let lang = current();
    if lang == Lang::EN {
        return message.to_owned();
    }
    if lang == Lang::PSEUDO {
        return I18N.t(Lang::PSEUDO, message).to_owned();
    }
    if let Some(exact) = runtime_lookup(lang, "", message) {
        return with_rtl_mark_owned(exact);
    }
    if let Some(exact) = runtime_lookup(lang, "@msg", message) {
        return with_rtl_mark_owned(exact);
    }
    if let Some(exact) = I18N.get(lang, "", message) {
        return with_rtl_mark_owned(exact.to_owned());
    }
    if let Some(exact) = I18N.get(lang, "@msg", message) {
        return with_rtl_mark_owned(exact.to_owned());
    }
    // The accessibility check numbers findings that read the same: "… (1 of 2)".
    if let Some((base, number, total)) = split_numbered(message) {
        let translated = t_msg(base);
        if translated != base {
            return format!("{translated} {}", ltr(&format!("({number}/{total})")));
        }
    }
    let code = I18N.code(lang);
    if let Ok(map) = RUNTIME_CATALOGS.read()
        && let Some(cat) = map.get(code)
    {
        for tpl in &cat.msg_templates {
            if let Some(args) = match_msg_template(tpl, message) {
                return with_rtl_mark_owned(fill_msg(tpl, &args, message));
            }
        }
    }
    if let Some(templates) = EMBEDDED_MSGS.get(code) {
        for tpl in templates {
            if let Some(args) = match_msg_template(tpl, message) {
                return with_rtl_mark_owned(fill_msg(tpl, &args, message));
            }
        }
    }
    message.to_owned()
}

/// The placeholders that hold a message of their own, which is translated too.
const MSG_PARTS: [&str; 3] = ["note", "reason", "subject"];

fn fill_msg(tpl: &MsgTemplate, args: &[(&str, &str)], message: &str) -> String {
    let filled: Vec<(&str, String)> = args
        .iter()
        .map(|&(name, value)| {
            // A part is always shorter than the whole, so this ends.
            let part = MSG_PARTS.contains(&name) && value.len() < message.len();
            let value = if part { t_msg(value) } else { value.to_owned() };
            (name, value)
        })
        .collect();
    let filled: Vec<(&str, &str)> = filled.iter().map(|(n, v)| (*n, v.as_str())).collect();
    craft_i18n::fmt(&tpl.translation, &filled)
}

/// Intern a runtime-loaded string so `&str`-returning `tl!`/`tc!` work on web.
/// Only used when a catalog is fetched at runtime on wasm (bounded by catalog size).
fn leak_runtime_str(s: String) -> &'static str {
    static INTERN: LazyLock<RwLock<HashMap<String, &'static str>>> =
        LazyLock::new(|| RwLock::new(HashMap::new()));
    if let Ok(map) = INTERN.read()
        && let Some(&cached) = map.get(&s)
    {
        return cached;
    }
    if let Ok(mut map) = INTERN.write() {
        if let Some(&cached) = map.get(&s) {
            return cached;
        }
        let leaked: &'static str = Box::leak(s.clone().into_boxed_str());
        map.insert(s, leaked);
        return leaked;
    }
    Box::leak(s.into_boxed_str())
}

/// `template` (English, the catalog key) in the current language, its `{name}` placeholders
/// filled from `args`. For libraries that take a translate function, such as craft-update's
/// prompts, whose English stays when the catalogs have no row for it.
#[must_use]
pub fn translate_with(template: &str, args: &[(&str, &str)]) -> String {
    #[cfg(test)]
    record_lookup("", template);
    craft_i18n::fmt(t(template), args)
}

/// List separator for joining items in the current language (`", "` in English).
#[must_use]
pub fn list_sep() -> &'static str {
    crate::tc!("list separator", ", ")
}

/// Join items using the current language's list separator.
#[must_use]
pub fn join_list(items: &[String]) -> String {
    items.join(list_sep())
}

/// Join borrowed string slices using the current language's list separator.
#[must_use]
pub fn join_list_str(items: &[&str]) -> String {
    items.join(list_sep())
}

#[cfg(test)]
thread_local! {
    static TEST_I18N: std::cell::RefCell<Option<craft_i18n::I18n>> =
        const { std::cell::RefCell::new(None) };
}

/// Override the number format on the current test thread without mutating global [`I18N`].
#[cfg(test)]
pub fn set_test_format(format: Option<craft_i18n::Format>) {
    TEST_I18N.with(|cell| {
        *cell.borrow_mut() = format.map(|f| {
            let (i18n, _) = craft_i18n::I18n::new(CRAFT_I18N, OFFERED);
            i18n.set_format(f);
            i18n
        });
    });
}

/// Format an integer count using Latin digits (`0-9`) in every language.
#[must_use]
pub fn format_integer(count: usize) -> String {
    let n = u64::try_from(count).unwrap_or(u64::MAX);
    #[cfg(test)]
    if let Some(formatted) = TEST_I18N.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|i18n| craft_i18n::ltr(&i18n.format().integer(n)))
    }) {
        return formatted;
    }
    craft_i18n::ltr(&I18N.format().integer(n))
}

/// `label` for engine command `id` in the current language (`@id` row, then plain `label`).
#[must_use]
pub fn tid<'a>(id: &str, label: &'a str) -> &'a str {
    #[cfg(test)]
    {
        record_lookup("@id", id);
        record_lookup("", label);
    }
    let lang = current();
    if let Some(owned) = runtime_lookup(lang, "@id", id) {
        return leak_runtime_str(with_rtl_mark_owned(owned));
    }
    if let Some(owned) = runtime_lookup(lang, "", label) {
        return leak_runtime_str(with_rtl_mark_owned(owned));
    }
    with_rtl_mark_str(I18N.tid(lang, id, label))
}

fn lookup_plural_forms(lang: Lang, key: &str) -> Option<String> {
    let code = I18N.code(lang);
    if (cfg!(target_arch = "wasm32") || RUNTIME_CATALOGS.read().ok().is_some_and(|m| !m.is_empty()))
        && let Ok(map) = RUNTIME_CATALOGS.read()
        && let Some(forms) = map.get(code).and_then(|c| c.plurals.get(key))
    {
        return Some(forms.clone());
    }
    EMBEDDED_PLURALS.get(code).and_then(|m| m.get(key)).cloned()
}

fn plural_index_for_integer(code: &str, n: u64) -> Option<usize> {
    let probe_lang = PLURAL_PROBE_I18N.from_code(code)?;
    let idx_str = PLURAL_PROBE_I18N.trn(probe_lang, n, "1", "2");
    idx_str.parse::<usize>().ok()
}

#[cfg(test)]
pub(crate) fn plural_index_for_integer_for_test(code: &str, n: u64) -> Option<usize> {
    plural_index_for_integer(code, n)
}

fn plural_index_for_decimal(code: &str, count: f64, decimals: usize) -> Option<usize> {
    // Polish CLDR cardinal decimals are `other`, which is absent from Polish's 3-form
    // `[one, few, many]` catalog; use `many` (index 2, e.g. `1.5 plików`) instead of
    // `craft-i18n`'s `few` fallback (which is for Russian/Ukrainian genitive singular).
    if code.eq_ignore_ascii_case("pl") && (decimals > 0 || !count.is_finite()) {
        return Some(2);
    }
    let probe_lang = PLURAL_PROBE_I18N.from_code(code)?;
    let idx_str = PLURAL_PROBE_I18N.trn_decimal(probe_lang, count, decimals, "1", "2");
    idx_str.parse::<usize>().ok()
}

fn format_integer_with_current_format(n: u64) -> String {
    #[cfg(test)]
    if let Some(formatted) =
        TEST_I18N.with(|cell| cell.borrow().as_ref().map(|i18n| i18n.format().integer(n)))
    {
        return formatted;
    }
    I18N.format().integer(n)
}

fn format_decimal_with_current_format(count: f64, decimals: usize) -> String {
    #[cfg(test)]
    if let Some(formatted) = TEST_I18N.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|i18n| i18n.format().number(count, decimals))
    }) {
        return formatted;
    }
    I18N.format().number(count, decimals)
}

/// `one` or `other` (English, with `{n}` in `other`) by `count`, in the current language.
#[must_use]
pub fn trn_count(count: usize, one: &str, other: &str) -> String {
    #[cfg(test)]
    record_lookup("@plural", &format!("{one}|{other}"));
    let lang = current();
    let n = u64::try_from(count).unwrap_or(u64::MAX);
    if lang != Lang::EN && lang != Lang::PSEUDO {
        let key = format!("{one}|{other}");
        let code = I18N.code(lang);
        if let Some(forms) = lookup_plural_forms(lang, &key)
            && let Some(idx) = plural_index_for_integer(code, n)
            && let Some(form) = forms.split('|').nth(idx)
        {
            let formatted = format_integer_with_current_format(n);
            return with_rtl_mark_owned(craft_i18n::fmt(form, &[("n", &ltr(&formatted))]));
        }
    }
    #[cfg(test)]
    if let Some(formatted) = TEST_I18N.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|i18n| i18n.trn(lang, n, one, other))
    }) {
        return with_rtl_mark_owned(formatted);
    }
    with_rtl_mark_owned(I18N.trn(lang, n, one, other))
}

/// `one` or `other` (English, with `{n}` in `other`) by decimal `count`, in the current language.
#[must_use]
pub fn trn_decimal(count: f64, decimals: usize, one: &str, other: &str) -> String {
    #[cfg(test)]
    record_lookup("@plural", &format!("{one}|{other}"));
    let lang = current();
    if lang != Lang::EN && lang != Lang::PSEUDO {
        let key = format!("{one}|{other}");
        let code = I18N.code(lang);
        if let Some(forms) = lookup_plural_forms(lang, &key)
            && let Some(idx) = plural_index_for_decimal(code, count, decimals)
            && let Some(form) = forms.split('|').nth(idx)
        {
            let formatted = format_decimal_with_current_format(count, decimals);
            return with_rtl_mark_owned(craft_i18n::fmt(form, &[("n", &ltr(&formatted))]));
        }
    }
    #[cfg(test)]
    if let Some(formatted) = TEST_I18N.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|i18n| i18n.trn_decimal(lang, count, decimals, one, other))
    }) {
        return with_rtl_mark_owned(formatted);
    }
    with_rtl_mark_owned(I18N.trn_decimal(lang, count, decimals, one, other))
}

/// The language for a saved setting: [`AUTO`] (or empty) follows the system,
/// a known code picks that language, anything else is English.
#[must_use]
pub fn resolve(setting: &str) -> Lang {
    let setting = setting.trim();
    if setting.is_empty() || setting.eq_ignore_ascii_case(AUTO) {
        I18N.system_lang()
    } else {
        I18N.from_code(setting).unwrap_or(Lang::EN)
    }
}

/// The saved form of a setting: [`AUTO`] or a lowercase code the build offers.
/// Unknown codes are kept, so a setting made by a build with more languages
/// survives a build with fewer.
#[must_use]
pub fn normalize(setting: &str) -> String {
    let setting = setting.trim();
    if setting.is_empty() {
        AUTO.to_owned()
    } else {
        setting.to_ascii_lowercase()
    }
}

/// `source` as it is, for a text that the row drawing it looks up: `cargo xtask i18n-texts`
/// lists what is passed here.
#[must_use]
pub const fn looked_up_later(source: &'static str) -> &'static str {
    source
}

/// `source` in the current language.
///
/// ```ignore
/// ui.label(tl!("Preferences"));
/// ```
#[macro_export]
macro_rules! tl {
    ($source:expr) => {
        $crate::i18n::t($source)
    };
}

/// `source` in the current language with a disambiguating `context` (for words with two meanings).
///
/// ```ignore
/// ui.label(tc!("comment status", "Open"));
/// ```
#[macro_export]
macro_rules! tc {
    ($context:expr, $source:expr) => {
        $crate::i18n::tc($context, $source)
    };
}
