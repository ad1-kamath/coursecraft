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
    msg_templates: Vec<MsgTemplate>,
}

/// Compiled `@msg` templates per locale from `CRAFT_I18N`.
static EMBEDDED_MSGS: LazyLock<HashMap<String, Vec<MsgTemplate>>> = LazyLock::new(|| {
    let mut by_locale = HashMap::new();
    for &(code, shared, app) in CRAFT_I18N {
        let mut templates = Vec::new();
        for text in [shared, app] {
            parse_msg_templates_from_tsv(text, &mut templates);
        }
        sort_msg_templates(&mut templates);
        if !templates.is_empty() {
            by_locale.insert(code.to_ascii_lowercase(), templates);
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

/// Install a fetched catalog TSV for `code` at runtime (web on-demand loading).
pub fn install_runtime_catalog(code: &str, tsv: &str) {
    let lower = code.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "en" || lower == "pseudo" {
        return;
    }
    let mut cat = RuntimeCatalog::default();
    let text = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cols = line.splitn(3, '\t');
        let (Some(ctx), Some(src), Some(tr)) = (cols.next(), cols.next(), cols.next()) else {
            continue;
        };
        if tr.is_empty() || tr.contains('\t') {
            continue;
        }
        let ctx = unescape_tsv(ctx);
        let src = unescape_tsv(src);
        let tr = unescape_tsv(tr);
        if src.is_empty() || tr.is_empty() {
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

fn parse_msg_templates_from_tsv(tsv: &str, out: &mut Vec<MsgTemplate>) {
    let text = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if !line.starts_with("@msg\t") {
            continue;
        }
        let mut cols = line.splitn(3, '\t');
        let (Some(_ctx), Some(src), Some(tr)) = (cols.next(), cols.next(), cols.next()) else {
            continue;
        };
        let src = unescape_tsv(src);
        let tr = unescape_tsv(tr);
        if src.contains('{')
            && !tr.is_empty()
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
    if let Some(exact) = I18N.get(lang, "", message) {
        return with_rtl_mark_owned(exact.to_owned());
    }
    if let Some(exact) = I18N.get(lang, "@msg", message) {
        return with_rtl_mark_owned(exact.to_owned());
    }
    let code = I18N.code(lang);
    if let Ok(map) = RUNTIME_CATALOGS.read()
        && let Some(cat) = map.get(code)
    {
        for tpl in &cat.msg_templates {
            if let Some(args) = match_msg_template(tpl, message) {
                return with_rtl_mark_owned(craft_i18n::fmt(&tpl.translation, &args));
            }
        }
    }
    if let Some(templates) = EMBEDDED_MSGS.get(code) {
        for tpl in templates {
            if let Some(args) = match_msg_template(tpl, message) {
                return with_rtl_mark_owned(craft_i18n::fmt(&tpl.translation, &args));
            }
        }
    }
    message.to_owned()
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

/// `one` or `other` (English, with `{n}` in `other`) by `count`, in the current language.
#[must_use]
pub fn trn_count(count: usize, one: &str, other: &str) -> String {
    #[cfg(test)]
    record_lookup("@plural", &format!("{one}|{other}"));
    let n = u64::try_from(count).unwrap_or(u64::MAX);
    #[cfg(test)]
    if let Some(formatted) = TEST_I18N.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|i18n| i18n.trn(current(), n, one, other))
    }) {
        return with_rtl_mark_owned(formatted);
    }
    with_rtl_mark_owned(I18N.trn(current(), n, one, other))
}

/// `one` or `other` (English, with `{n}` in `other`) by decimal `count`, in the current language.
#[must_use]
pub fn trn_decimal(count: f64, decimals: usize, one: &str, other: &str) -> String {
    #[cfg(test)]
    record_lookup("@plural", &format!("{one}|{other}"));
    #[cfg(test)]
    if let Some(formatted) = TEST_I18N.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|i18n| i18n.trn_decimal(current(), count, decimals, one, other))
    }) {
        return with_rtl_mark_owned(formatted);
    }
    with_rtl_mark_owned(I18N.trn_decimal(current(), count, decimals, one, other))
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
