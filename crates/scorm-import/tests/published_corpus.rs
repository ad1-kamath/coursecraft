//! Rebuilds every package published from Storyline in the folder named by
//! `COURSECRAFT_PUBLISHED_SAMPLES` and checks each one against its own `data.js`. Samples never
//! live in the repository (see `docs/formats/storyline-published/README.md`), so this test is
//! ignored by default:
//!
//! ```sh
//! COURSECRAFT_PUBLISHED_SAMPLES=/path/to/zips \
//!   cargo test -p coursecraft-scorm-import --test published_corpus -- --ignored --nocapture
//! ```
//!
//! Zips that are not packages published from Storyline (no `html5/data/js/data.js`) are skipped.
//! The summary prints counts only, never names or content.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::Severity;
use coursecraft_course::referenced_media_keys;
use serde_json::Value;

const DATA_JS: &str = "html5/data/js/data.js";

/// What `data.js` says the package holds.
#[derive(Default)]
struct Expected {
    scene_slides: usize,
    bank_slides: usize,
    draws: usize,
    interactions: usize,
}

/// Unescape the JavaScript single-quoted string literal that starts at `s`'s first character
/// after the opening quote, up to its closing quote.
fn js_string(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => return Some(out),
            '\\' => {
                let e = chars.next()?;
                match e {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'x' => {
                        let hex: String = chars.by_ref().take(2).collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    'u' => {
                        let hex: String = chars.by_ref().take(4).collect();
                        let hi = u32::from_str_radix(&hex, 16).ok()?;
                        if (0xD800..0xDC00).contains(&hi) {
                            let rest: String = chars.by_ref().take(6).collect();
                            let lo = u32::from_str_radix(rest.get(2..)?, 16).ok()?;
                            let code =
                                0x10000 + ((hi - 0xD800) << 10) + (lo.checked_sub(0xDC00)?);
                            out.push(char::from_u32(code)?);
                        } else {
                            out.push(char::from_u32(hi).unwrap_or('\u{FFFD}'));
                        }
                    }
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
    None
}

/// The JSON of a `window.globalProvideData('data', '…')` file.
fn decode(bytes: &[u8]) -> Option<Value> {
    let text = String::from_utf8_lossy(bytes);
    let start = text.find("globalProvideData(")?;
    let rest = text.get(start..)?;
    let comma = rest.find(',')?;
    let rest = rest.get(comma + 1..)?.trim_start();
    let body = js_string(rest.strip_prefix('\'')?)?;
    serde_json::from_str(&body).ok()
}

fn expected(data: &Value) -> Expected {
    let mut e = Expected::default();
    for scene in data["scenes"].as_array().into_iter().flatten() {
        if scene["isMessageScene"].as_bool() == Some(true) {
            continue;
        }
        for slide in scene["slides"].as_array().into_iter().flatten() {
            e.scene_slides += 1;
            e.interactions += slide["interactions"].as_array().map_or(0, Vec::len);
        }
        e.draws += scene["slidedraws"].as_array().map_or(0, Vec::len);
    }
    for slide in data["slideBank"]["slides"].as_array().into_iter().flatten() {
        e.bank_slides += 1;
        e.interactions += slide["interactions"].as_array().map_or(0, Vec::len);
    }
    e
}

#[test]
#[ignore = "needs COURSECRAFT_PUBLISHED_SAMPLES pointing at local sample zips"]
fn every_published_storyline_package_is_rebuilt() {
    let Ok(dir) = std::env::var("COURSECRAFT_PUBLISHED_SAMPLES") else {
        panic!("set COURSECRAFT_PUBLISHED_SAMPLES to a folder of .zip packages");
    };
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")))
        .collect();
    paths.sort();
    println!(
        "{:<8} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>7} {:>6} {:>6}",
        "package",
        "scenes",
        "slides",
        "data",
        "banksl",
        "dbank",
        "draws",
        "ddraws",
        "objects",
        "quest",
        "media"
    );
    let mut rebuilt = 0;
    let mut failures = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        let bytes = std::fs::read(path).unwrap();
        let limits = craft_zip::Limits {
            max_entries: 20_000,
            max_total_bytes: 4 * 1024 * 1024 * 1024,
        };
        let Ok(mut archive) = craft_zip::Archive::open(&bytes, limits) else {
            continue;
        };
        let Ok(Some(data)) = archive.read(DATA_JS, 512 * 1024 * 1024) else {
            continue;
        };
        if !archive.contains("imsmanifest.xml") {
            continue;
        }
        let Some(data) = decode(&data) else {
            failures.push(format!(
                "package {i:02}: data.js could not be decoded by the test"
            ));
            continue;
        };
        let want = expected(&data);
        let imported = match coursecraft_scorm_import::import_scorm(&bytes, "Sample") {
            Ok(imported) => imported,
            Err(e) => {
                failures.push(format!("package {i:02}: import failed: {e}"));
                continue;
            }
        };
        let course = &imported.course;
        let first = imported.report.notes.first().map(|n| n.detail.as_str());
        if !first.is_some_and(|n| n.starts_with("Rebuilt from a package published from Storyline"))
        {
            failures.push(format!(
                "package {i:02}: not rebuilt (the fallback was taken)"
            ));
            continue;
        }
        // Only real rebuilds count.
        rebuilt += 1;
        let errors = course
            .validate()
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .count();
        if errors > 0 {
            failures.push(format!("package {i:02}: {errors} validation errors"));
        }
        let scene_slides: Vec<_> = course.scenes.iter().flat_map(|s| &s.slides).collect();
        let content = scene_slides.iter().filter(|s| s.draw.is_none()).count();
        let draws = scene_slides.len() - content;
        let bank_slides: usize = course.banks.iter().map(|b| b.slides.len()).sum();
        let questions = course
            .slides()
            .chain(course.banks.iter().flat_map(|b| &b.slides))
            .filter(|s| s.question.is_some())
            .count();
        let objects: usize = course
            .slides()
            .chain(course.banks.iter().flat_map(|b| &b.slides))
            .map(|s| s.objects.len() + s.layers.iter().map(|l| l.objects.len()).sum::<usize>())
            .sum();
        if content != want.scene_slides {
            failures.push(format!(
                "package {i:02}: {content} scene slides, data.js has {}",
                want.scene_slides
            ));
        }
        // A bank slide with no question is left out with a note, so a bank may keep fewer.
        if bank_slides > want.bank_slides {
            failures.push(format!(
                "package {i:02}: {bank_slides} bank slides, data.js has {}",
                want.bank_slides
            ));
        }
        if draws != want.draws {
            failures.push(format!(
                "package {i:02}: {draws} draw slides, data.js has {}",
                want.draws
            ));
        }
        if want.interactions > 0 && questions == 0 {
            failures.push(format!(
                "package {i:02}: {} interactions but no question",
                want.interactions
            ));
        }
        let keys: std::collections::BTreeSet<&str> =
            imported.media.iter().map(|(k, _)| k.as_str()).collect();
        let (files, _) = referenced_media_keys(course);
        let missing = files.iter().filter(|f| !keys.contains(f.as_str())).count();
        if missing > 0 {
            failures.push(format!(
                "package {i:02}: {missing} media keys do not resolve"
            ));
        }
        println!(
            "{:<8} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>7} {:>6} {:>6}",
            format!("{i:02}"),
            course.scenes.len(),
            content,
            want.scene_slides,
            bank_slides,
            want.bank_slides,
            draws,
            want.draws,
            objects,
            questions,
            imported.media.len()
        );
    }
    println!(
        "{rebuilt} packages rebuilt, {} skipped",
        paths.len() - rebuilt
    );
    assert!(
        rebuilt > 0,
        "no package published from Storyline in the folder"
    );
    assert!(failures.is_empty(), "{failures:#?}");
}
