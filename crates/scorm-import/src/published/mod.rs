//! Packages published from Storyline keep the whole course as structured data. This module
//! reads those data files (never the player) into JSON values. The rebuild of a course from
//! them comes on top of [`read`].
//!
//! Clean-room: only `html5/data/js/*.js` and `story_content/*.js` data files are opened. Every
//! size is bounded ([`limits`]) and nothing panics on hostile input.

use std::collections::BTreeMap;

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
pub(crate) fn read(pkg: &Package, notes: &mut Vec<Note>) -> Option<Published> {
    read_with(pkg, notes, &Caps::default())
}

/// [`read`] under explicit byte caps.
pub(crate) fn read_with(pkg: &Package, notes: &mut Vec<Note>, caps: &Caps) -> Option<Published> {
    let data_path = pkg.find(&format!("{DATA_DIR}data.js"))?.to_string();
    let bytes = pkg.get(&data_path)?;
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
    let (mut bad_slides, mut bad_svg, mut bad_captions) = (0usize, 0usize, 0usize);
    for name in pkg.paths() {
        let lower = name.to_ascii_lowercase();
        let Some(bytes) = pkg.get(name) else { continue };
        if let Some(file) = lower.strip_prefix(DATA_DIR)
            && let Some(stem) = file.strip_suffix(".js")
            && !stem.contains('/')
        {
            let kind = match stem {
                "" | "data" | "frame" => continue,
                "paths" => "paths",
                _ => "slide",
            };
            let cap = if kind == "paths" {
                caps.paths
            } else {
                caps.slide
            };
            match decode_file(bytes, cap, kind) {
                Some((_, value)) if kind == "paths" => out.paths = Some(value),
                Some((_, value)) => {
                    // Keep the stem's own case: slide references use it.
                    let id = name
                        .get(DATA_DIR.len()..name.len() - 3)
                        .unwrap_or(stem)
                        .to_string();
                    out.slides.insert(id, value);
                }
                None if kind == "paths" => notes.push(note(
                    "The shape data file (paths.js) could not be read; vector shapes that need it will be left out."
                        .to_string(),
                )),
                None => bad_slides += 1,
            }
        } else if let Some(file) = lower.strip_prefix(CONTENT_DIR)
            && file.ends_with(".js")
            && !file.contains('/')
        {
            let Some(text) = text_of(bytes, caps.slide) else {
                if file.ends_with("_captions.js") {
                    bad_captions += 1;
                }
                continue;
            };
            if file.ends_with("_captions.js") {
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
            // Anything else (`user.js`, `triggers.js`) is script, not data.
        }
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
    Some(out)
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
