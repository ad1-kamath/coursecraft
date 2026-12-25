//! Interface translations with craft-i18n (docs/ui/localization.md).
//!
//! The code holds the English; translations come only from the craft-i18n
//! catalogs embedded at build time (`build.rs`, `CRAFT_I18N_DIR`). Every
//! user-facing string goes through [`tl!`](crate::tl) or one of the [`I18N`]
//! lookups. A missing translation shows the English; nothing fails.

use std::cell::Cell;
use std::sync::LazyLock;

pub use craft_i18n::{Lang, ltr};

include!(concat!(env!("OUT_DIR"), "/craft_i18n.rs"));

/// The languages CourseCraft offers besides English, once their catalogs exist.
/// Latin script, left to right, covered by the bundled Inter font. Right-to-left
/// and other scripts stay fallback-only until the editor supports them.
pub const OFFERED: &[&str] = &["de", "es", "fr", "it", "nl", "pl", "pt-br"];

/// The saved language setting that follows the system language.
pub const AUTO: &str = "auto";

/// The embedded catalogs, built once.
pub static I18N: LazyLock<craft_i18n::I18n> = LazyLock::new(|| {
    let (i18n, problems) = craft_i18n::I18n::new(CRAFT_I18N, OFFERED);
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

/// Plain lookup in the current language.
#[must_use]
pub fn t(source: &str) -> &str {
    #[cfg(test)]
    record_lookup("", source);
    I18N.t(current(), source)
}

/// Disambiguated lookup in the current language.
#[must_use]
pub fn tc<'a>(context: &str, source: &'a str) -> &'a str {
    #[cfg(test)]
    record_lookup(context, source);
    I18N.tc(current(), context, source)
}

/// `template` (English, the catalog key) in the current language, its `{name}` placeholders
/// filled from `args`. For libraries that take a translate function, such as craft-update's
/// prompts, whose English stays when the catalogs have no row for it.
#[must_use]
pub fn translate_with(template: &str, args: &[(&str, &str)]) -> String {
    #[cfg(test)]
    record_lookup("", template);
    craft_i18n::fmt(I18N.t(current(), template), args)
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

/// Format an integer count in the active region's digits, with LTR isolation for RTL text.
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
    I18N.tid(current(), id, label)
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
        return formatted;
    }
    I18N.trn(current(), n, one, other)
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
        return formatted;
    }
    I18N.trn_decimal(current(), count, decimals, one, other)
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
