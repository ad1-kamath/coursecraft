//! Packages published from Storyline keep the whole course as structured data. This module
//! reads those data files (never the player) into JSON values. The rebuild of a course from
//! them comes on top of [`read`].
//!
//! Clean-room: only `html5/data/js/*.js` and `story_content/*.js` data files are opened. Every
//! size is bounded ([`limits`]) and nothing panics on hostile input.

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

use crate::package::Package;
use crate::report::Note;

pub mod census;
mod conditions;
mod course;
pub(crate) mod decode;
pub(crate) mod limits;
mod media;
mod objects;
mod questions;
mod shapes;
mod slides;
mod states;
#[cfg(test)]
mod tests_course;
#[cfg(test)]
mod tests_decode;
#[cfg(test)]
mod tests_objects;
#[cfg(test)]
mod tests_questions;
#[cfg(test)]
mod tests_timeline;
#[cfg(test)]
mod tests_triggers;
mod text;
mod timeline;
mod triggers;

pub(crate) use course::import;
use limits::Caps;

const DATA_DIR: &str = "html5/data/js/";
const CONTENT_DIR: &str = "story_content/";

/// What the data files of one published package hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Published {
    /// `html5/data/js/data.js`: an object with a `scenes` array.
    pub(crate) data: Value,
    /// `html5/data/js/<id>.js`, keyed by slide id (the file stem).
    pub(crate) slides: BTreeMap<String, Value>,
    /// `html5/data/js/paths.js`: SVG node trees.
    pub(crate) paths: Option<Value>,
    /// SVG assets (`story_content/<id>.js`), keyed by the package path, which is the
    /// `assetLib` url.
    pub(crate) svg: BTreeMap<String, String>,
    /// Caption files (`story_content/<id>_captions.js`), keyed by package path.
    pub(crate) captions: BTreeMap<String, Value>,
}

/// Read the data files of `pkg`. `None` unless `data.js` decodes to an object with a `scenes`
/// array. Files that cannot be read are skipped and counted in `notes`.
#[cfg(test)]
pub(crate) fn read(pkg: &Package, notes: &mut Vec<Note>) -> Option<Published> {
    read_with(pkg, notes, &Caps::default())
}

/// [`read`] under explicit caps. Only the files `data.js` refers to are decoded: the slide
/// files of the first `caps.slides` scene and bank records, and the vector pictures and
/// captions `assetLib` names. All of them together stay within `caps.total` bytes.
pub(crate) fn read_with(pkg: &Package, notes: &mut Vec<Note>, caps: &Caps) -> Option<Published> {
    let Some(data_path) = pkg.find(&format!("{DATA_DIR}data.js")) else {
        notes.push(note(
            "The package has no course data file (html5/data/js/data.js), so it was not rebuilt."
                .to_string(),
        ));
        return None;
    };
    let bytes = pkg.get(data_path)?;
    let Some((_, data)) = decode_file(bytes, caps.data, "data") else {
        notes.push(note(
            "The course data file (data.js) could not be read, so the package was not rebuilt."
                .to_string(),
        ));
        return None;
    };
    if !data.get("scenes").is_some_and(Value::is_array) {
        notes.push(note(
            "The course data file (data.js) has no scenes, so the package was not rebuilt."
                .to_string(),
        ));
        return None;
    }
    let mut out = Published {
        data,
        ..Published::default()
    };
    if let Some(name) = pkg.find(&format!("{DATA_DIR}paths.js"))
        && let Some(bytes) = pkg.get(name)
    {
        match decode_file(bytes, caps.paths, "paths") {
            Some((_, value)) => out.paths = Some(value),
            None => notes.push(note(
                "The shape data file (paths.js) could not be read; vector shapes that need it will be left out."
                    .to_string(),
            )),
        }
    }
    let mut budget = Budget {
        left: caps.total,
        over: 0,
    };
    let (mut bad_slides, mut bad_svg, mut bad_captions) = (0usize, 0usize, 0usize);
    for candidates in slide_refs(&out.data, caps.slides) {
        for stem in candidates {
            if out.slides.contains_key(&stem) {
                break;
            }
            let Some(bytes) = slide_file(pkg, &stem) else {
                continue;
            };
            if !budget.take(bytes.len()) {
                break;
            }
            match decode_file(bytes, caps.slide, "slide") {
                Some((_, value)) => {
                    out.slides.insert(stem, value);
                    break;
                }
                None => bad_slides += 1,
            }
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    for path in asset_files(&out.data) {
        let Some(name) = pkg.find(&path) else {
            continue;
        };
        if !seen.insert(name.to_string()) {
            continue;
        }
        let Some(bytes) = pkg.get(name) else { continue };
        let captions = name.to_ascii_lowercase().ends_with("_captions.js");
        if !budget.take(bytes.len()) {
            continue;
        }
        let Some(text) = text_of(bytes, caps.slide) else {
            if captions {
                bad_captions += 1;
            } else {
                bad_svg += 1;
            }
            continue;
        };
        if captions {
            match decode::provide_captions(text) {
                Some((_, value)) => {
                    out.captions.insert(name.to_string(), value);
                }
                None => bad_captions += 1,
            }
        } else if let Some((_, svg)) = decode::provide_svg(text) {
            out.svg.insert(name.to_string(), svg);
        } else if text.contains("globalProvideSvgData") {
            bad_svg += 1;
        }
        // Anything else is script, not data.
    }
    for (count, what) in [
        (bad_slides, "slide data files"),
        (bad_svg, "vector picture files"),
        (bad_captions, "caption files"),
    ] {
        if count > 0 {
            notes.push(note(format!(
                "{count} {what} could not be read and were left out."
            )));
        }
    }
    if budget.over > 0 {
        let mib = caps.total / (1024 * 1024);
        notes.push(note(format!(
            "The data files passed the limit of {mib} MiB per import; {} slide, picture or caption files were left out.",
            budget.over
        )));
    }
    Some(out)
}

/// What is left of the import's decoded-bytes cap ([`Caps::total`]).
struct Budget {
    left: u64,
    /// Files refused because the cap was reached.
    over: usize,
}

impl Budget {
    /// Charge `len` bytes; `false` (and counted) when they do not fit.
    fn take(&mut self, len: usize) -> bool {
        let len = len as u64;
        if len > self.left {
            self.over += 1;
            return false;
        }
        self.left -= len;
        true
    }
}

/// The bytes of the slide file `html5/data/js/<stem>.js`, unless `stem` names another kind of
/// data file or a path.
fn slide_file<'p>(pkg: &'p Package, stem: &str) -> Option<&'p [u8]> {
    let lower = stem.to_ascii_lowercase();
    if matches!(lower.as_str(), "" | "data" | "frame" | "paths")
        || stem.contains(['/', '\\', '?', '#'])
    {
        return None;
    }
    pkg.get(pkg.find(&format!("{DATA_DIR}{stem}.js"))?)
}

/// For each slide record `data.js` plans (content scenes first, then the question bank), in
/// order and at most `max`: the file stems that may hold it (its `id`, then its `html5url`).
fn slide_refs(data: &Value, max: usize) -> Vec<Vec<String>> {
    let content = data
        .get("scenes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s.get("isMessageScene").and_then(Value::as_bool) != Some(true))
        .flat_map(|s| {
            s.get("slides")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        });
    let bank = data
        .get("slideBank")
        .and_then(|b| b.get("slides"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for record in content.chain(bank) {
        if out.len() >= max {
            break;
        }
        let Some(id) = record
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        let mut stems = vec![id.to_string()];
        if let Some(stem) = record
            .get("html5url")
            .and_then(Value::as_str)
            .and_then(|u| u.rsplit('/').next())
            .and_then(|f| f.strip_suffix(".js"))
            .filter(|s| *s != id)
        {
            stems.push(stem.to_string());
        }
        out.push(stems);
    }
    out
}

/// The `story_content/*.js` files `assetLib` names (`url` and `captions`), in order.
fn asset_files(data: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for asset in data
        .get("assetLib")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for key in ["url", "captions"] {
            let Some(path) = asset.get(key).and_then(Value::as_str) else {
                continue;
            };
            let path = path.trim_start_matches("./");
            let lower = path.to_ascii_lowercase();
            if let Some(file) = lower.strip_prefix(CONTENT_DIR)
                && file.ends_with(".js")
                && !file.contains(['/', '\\'])
            {
                out.push(path.to_string());
            }
        }
    }
    out
}

fn note(detail: String) -> Note {
    Note {
        slide: None,
        detail,
    }
}

/// `bytes` as text when it is within `cap` and valid UTF-8.
fn text_of(bytes: &[u8], cap: u64) -> Option<&str> {
    if bytes.len() as u64 > cap {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// A data file: the text within `cap`, decoded, whose wrapper kind is `expect`.
fn decode_file(bytes: &[u8], cap: u64, expect: &str) -> Option<(String, Value)> {
    let (kind, value) = decode::provide_data(text_of(bytes, cap)?)?;
    (kind == expect).then_some((kind, value))
}
