//! The player's own labels in the course's language: one catalog per
//! language in `data/player-labels/<code>.tsv`, built into the binary so the
//! published web player needs no file for them.
//!
//! The keys are those of [`CHROME_STRINGS`](crate::CHROME_STRINGS), which
//! stays the English text.

use std::collections::HashMap;
use std::sync::OnceLock;

struct Catalog {
    tag: &'static str,
    text: &'static str,
    labels: OnceLock<HashMap<&'static str, &'static str>>,
}

impl Catalog {
    const fn new(tag: &'static str, text: &'static str) -> Self {
        Self {
            tag,
            text,
            labels: OnceLock::new(),
        }
    }

    fn label(&self, key: &str) -> Option<&'static str> {
        self.labels
            .get_or_init(|| rows(self.text).collect())
            .get(key)
            .copied()
    }
}

/// The `(key, text)` rows of a catalog. Comments start with `#`.
fn rows(text: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'))
}

macro_rules! catalogs {
    ($($tag:literal),+ $(,)?) => {
        [$(Catalog::new(
            $tag,
            include_str!(concat!("../data/player-labels/", $tag, ".tsv")),
        )),+]
    };
}

static CATALOGS: [Catalog; 28] = catalogs![
    "ar", "bn", "de", "es", "fr", "gu", "hi", "id", "it", "ja", "kn", "ko", "ml", "mr", "nl", "or",
    "pa", "pl", "pt-BR", "ru", "ta", "te", "th", "tr", "ur", "vi", "zh-Hans", "zh-Hant",
];

/// The script a catalog is written in, as the subtag of a language tag names it. A few
/// languages have two: a Hindi course in Latin letters has no use for Devanagari buttons.
fn script(catalog: &str) -> &'static str {
    match catalog {
        "ar" | "ur" => "Arab",
        "bn" => "Beng",
        "gu" => "Gujr",
        "hi" | "mr" => "Deva",
        "ja" => "Jpan",
        "kn" => "Knda",
        "ko" => "Kore",
        "ml" => "Mlym",
        "or" => "Orya",
        "pa" => "Guru",
        "ru" => "Cyrl",
        "ta" => "Taml",
        "te" => "Telu",
        "th" => "Thai",
        "zh-Hans" => "Hans",
        "zh-Hant" => "Hant",
        _ => "Latn",
    }
}

/// The catalog for a language tag: the exact tag, else its script or base
/// language. `None` means English, also for a language written in another script
/// than its catalog. The player asks for each label in every frame, so nothing is
/// allocated here.
fn catalog(language: &str) -> Option<&'static Catalog> {
    let language = language.trim();
    if language.len() > crate::MAX_LANGUAGE_TAG_BYTES {
        return None;
    }
    let parts = language.split(['-', '_']);
    let exact = CATALOGS.iter().find(|catalog| {
        let mut tag = catalog.tag.split('-');
        parts
            .clone()
            .all(|part| tag.next().is_some_and(|t| t.eq_ignore_ascii_case(part)))
            && tag.next().is_none()
    });
    if exact.is_some() {
        return exact;
    }
    let base = parts.clone().next()?;
    // Extension and private-use subtags start with a single-character singleton
    // (such as `x` or `u`); nothing from that point on is a script or region.
    let subtags = parts.clone().skip(1).take_while(|part| part.len() > 1);
    let has = |names: &[&str]| {
        subtags
            .clone()
            .any(|part| names.iter().any(|name| part.eq_ignore_ascii_case(name)))
    };
    let written = subtags
        .clone()
        .find(|part| part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()))
        // Taiwan, Hong Kong and Macao write Chinese in the traditional script, and
        // Pakistan writes Punjabi in the Arabic one, unless the tag says otherwise.
        .or_else(|| match base {
            zh if zh.eq_ignore_ascii_case("zh") => Some(if has(&["TW", "HK", "MO"]) {
                "Hant"
            } else {
                "Hans"
            }),
            pa if pa.eq_ignore_ascii_case("pa") && has(&["PK"]) => Some("Arab"),
            _ => None,
        });
    CATALOGS.iter().find(|catalog| {
        catalog
            .tag
            .split('-')
            .next()
            .is_some_and(|t| t.eq_ignore_ascii_case(base))
            && written.is_none_or(|written| script(catalog.tag).eq_ignore_ascii_case(written))
    })
}

/// The tag of the built-in labels a course in `language` shows: `en` when
/// there is no catalog for it.
#[must_use]
pub fn player_label_language(language: Option<&str>) -> &'static str {
    language
        .and_then(catalog)
        .map_or("en", |catalog| catalog.tag)
}

/// The player's built-in text for `key` in a course's `language`: the exact
/// tag, else its script or base language, else English. `None` for a key
/// that is not in [`CHROME_STRINGS`](crate::CHROME_STRINGS).
///
/// Course overrides are not looked at here: see
/// [`Course::chrome_string`](crate::Course::chrome_string).
#[must_use]
pub fn player_label(language: Option<&str>, key: &str) -> Option<&'static str> {
    language
        .and_then(catalog)
        .and_then(|catalog| catalog.label(key))
        .or_else(|| crate::chrome_string_default(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CHROME_STRINGS, Course};
    use std::collections::BTreeSet;

    fn course(language: Option<&str>) -> Course {
        let mut course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json")).unwrap();
        course.language = language.map(str::to_owned);
        course
    }

    #[test]
    fn every_catalog_has_the_keys_and_placeholders_of_the_english_table() {
        let english: Vec<&str> = CHROME_STRINGS.iter().map(|&(key, _)| key).collect();
        for catalog in &CATALOGS {
            let keys: Vec<&str> = rows(catalog.text).map(|(key, _)| key).collect();
            assert_eq!(keys, english, "{}", catalog.tag);
            for (&(key, default), (_, text)) in CHROME_STRINGS.iter().zip(rows(catalog.text)) {
                assert!(!text.trim().is_empty(), "{} {key}", catalog.tag);
                assert!(!text.contains('\t'), "{} {key}", catalog.tag);
                let set = |template| {
                    crate::placeholders(template)
                        .into_iter()
                        .map(str::to_owned)
                        .collect::<BTreeSet<String>>()
                };
                assert_eq!(set(text), set(default), "{} {key}", catalog.tag);
            }
        }
    }

    #[test]
    fn a_tag_resolves_to_its_exact_script_or_base_catalog() {
        for (tag, expected) in [
            ("it", "it"),
            ("it-IT", "it"),
            ("pt_br", "pt-BR"),
            ("pt", "pt-BR"),
            ("ZH-hans", "zh-Hans"),
            ("zh", "zh-Hans"),
            ("zh-CN", "zh-Hans"),
            ("zh-Hans-HK", "zh-Hans"),
            ("zh-TW", "zh-Hant"),
            ("zh-HK", "zh-Hant"),
            ("zh_mo", "zh-Hant"),
            ("zh-Hant", "zh-Hant"),
            ("zh-Hant-CN", "zh-Hant"),
            ("zh-Hans-TW", "zh-Hans"),
            ("zh-SG", "zh-Hans"),
            ("hi-IN", "hi"),
            ("hi-Deva", "hi"),
            ("hi-Latn", "en"),
            ("kn", "kn"),
            ("pa", "pa"),
            ("pa-Guru-IN", "pa"),
            ("pa-Arab", "en"),
            ("pa-PK", "en"),
            ("ar-EG", "ar"),
            ("ar-Latn", "en"),
            ("ur-PK", "ur"),
            ("ru-RU", "ru"),
            ("de-Latn-DE", "de"),
            ("fr-CA-x-test", "fr"),
            ("fr-u-ca-gregory", "fr"),
            ("ar-x-Latn", "ar"),
            ("zh-TW-x-Hans", "zh-Hant"),
            ("zh-x-TW", "zh-Hans"),
            ("pa-x-PK", "pa"),
            ("en-GB", "en"),
            ("xx", "en"),
            ("i", "en"),
            ("", "en"),
            ("-", "en"),
        ] {
            assert_eq!(player_label_language(Some(tag)), expected, "{tag:?}");
        }
        assert_eq!(player_label_language(None), "en");
        // Longer than any tag the validator accepts.
        let long = format!("it{}", "-aa".repeat(21));
        assert_eq!(long.len(), 65);
        assert_eq!(player_label_language(Some(&long)), "en");
        assert_eq!(player_label_language(Some(&long[..62])), "it");
        assert_eq!(player_label(Some("it-IT"), "submit"), Some("Invia"));
        assert_eq!(player_label(Some("ZH-hans"), "submit"), Some("提交"));
        assert_eq!(player_label(Some("xx"), "submit"), Some("Submit"));
        assert_eq!(player_label(None, "submit"), Some("Submit"));
        assert_eq!(player_label(Some("it"), "unknown"), None);
    }

    #[test]
    fn a_course_shows_its_language_and_an_override_wins() {
        let mut course = course(Some("it-IT"));
        assert_eq!(course.chrome_string("submit"), "Invia");
        assert_eq!(course.chrome_string("unknown"), "");
        // English typed by the author stays English.
        course.strings.insert("submit".into(), "Submit".into());
        assert_eq!(course.chrome_string("submit"), "Submit");
        let saved = Course::from_json(&course.to_json().unwrap()).unwrap();
        assert_eq!(saved.chrome_string("submit"), "Submit");
        assert_eq!(saved.chrome_string("pause"), "Pausa");
    }

    #[test]
    fn a_package_without_a_font_shows_english_and_a_typed_label_wins() {
        let mut course = course(Some("it"));
        assert!(!course.to_json().unwrap().contains("english_labels"));
        course.player.english_labels = true;
        course.strings.insert("pause".into(), "Ferma".into());
        assert_eq!(course.chrome_string("submit"), "Submit");
        assert_eq!(course.chrome_string("pause"), "Ferma");
        assert_eq!(course.chrome_string("play"), "Play");
        assert_eq!(course.chrome_string("unknown"), "");
        assert_eq!(course.chrome_default("submit"), Some("Invia"));
        let read = Course::from_json(&course.to_json().unwrap()).unwrap();
        assert_eq!(read.chrome_string("submit"), "Submit");
    }

    #[test]
    fn a_course_without_a_language_shows_english() {
        let course = course(None);
        for &(key, english) in CHROME_STRINGS {
            assert_eq!(course.chrome_string(key), english);
        }
    }
}
