//! Packages CourseCraft published carry the authored `course.json` and `media/`
//! at their root; restoring reads them back exactly.

use std::collections::HashSet;

use coursecraft_course::{
    Course, Severity, is_safe_media_path, is_valid_web_folder_path, media_references,
};

use crate::package::Package;
use crate::report::{ImportKind, ImportReport, Note};
use crate::{Imported, Limits};

/// What the root `course.json` gave.
pub(crate) enum Restore {
    /// No root `course.json`.
    Absent,
    /// The package's own course, restored.
    Course(Box<Imported>),
    /// A `course.json` that cannot be used; the reason is a note for the report.
    Unusable(String),
}

const COURSE_JSON: &str = "course.json";

pub(crate) fn restore(pkg: &mut Package, limits: &Limits) -> Restore {
    let Some(bytes) = pkg.get(COURSE_JSON) else {
        return Restore::Absent;
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Restore::Unusable(
            "course.json is not valid text, so the package was converted.".into(),
        );
    };
    let course = match Course::from_json(text) {
        Ok(c) => c,
        Err(e) => {
            return Restore::Unusable(format!(
                "course.json could not be read ({e}), so the package was converted."
            ));
        }
    };
    if course
        .validate()
        .iter()
        .any(|i| i.severity == Severity::Error)
    {
        return Restore::Unusable(
            "course.json is not a valid course, so the package was converted.".into(),
        );
    }

    let mut media: Vec<(String, Vec<u8>)> = Vec::new();
    let mut notes = Vec::new();
    let mut seen = HashSet::new();
    // Package entries already copied, so no entry is copied twice.
    let mut copied: HashSet<String> = HashSet::new();
    let mut bytes_total: u64 = 0;
    let mut processed = 0usize;
    'refs: for r in media_references(&course) {
        if !seen.insert(r.src.clone()) {
            continue;
        }
        processed += 1;
        if processed > limits.max_items {
            notes.push(note(
                "Too many media references; the rest were not restored.".into(),
            ));
            break;
        }
        let folder = r.src.strip_suffix('/');
        let valid = match folder {
            Some(f) => is_valid_web_folder_path(f),
            None => is_safe_media_path(&r.src),
        };
        if !valid || r.src.contains(['?', '#']) {
            notes.push(note(format!(
                "{}: the media path {} is not allowed, so the file was not restored.",
                r.place, r.src
            )));
            continue;
        }
        let mut found = false;
        let candidates: Vec<String> = if folder.is_some() {
            let prefix = format!("media/{}", r.src);
            pkg.paths()
                .filter(|p| p.starts_with(&prefix))
                .map(str::to_owned)
                .collect()
        } else {
            let key = format!("media/{}", r.src);
            pkg.find(&key).map(str::to_owned).into_iter().collect()
        };
        for entry in candidates {
            let Some(rest) = entry.strip_prefix("media/") else {
                continue;
            };
            let name = if folder.is_some() {
                rest.to_owned()
            } else {
                r.src.clone()
            };
            if !is_safe_media_path(&name) {
                continue;
            }
            if copied.contains(&entry) {
                found = true;
                notes.push(note(format!(
                    "{}: {} is the same package file as an earlier media path, so it was not copied again.",
                    r.place, r.src
                )));
                continue;
            }
            let Some(len) = pkg.get(&entry).map(|d| d.len() as u64) else {
                continue;
            };
            found = true;
            bytes_total = bytes_total.saturating_add(len);
            if bytes_total > limits.max_total_bytes {
                notes.push(note(
                    "The media is too large; the rest were not restored.".into(),
                ));
                break 'refs;
            }
            copied.insert(entry.clone());
            if let Some(data) = pkg.take(&entry) {
                media.push((name, data));
            }
        }
        if !found {
            notes.push(missing(&r.src, &r.place));
        }
    }

    let report = ImportReport {
        kind: ImportKind::Restored,
        scorm_version: None,
        slides: course.slides().count(),
        scenes: course.scenes.len(),
        media: media.len(),
        notes,
    };
    Restore::Course(Box::new(Imported {
        course,
        media,
        report,
    }))
}

fn note(detail: String) -> Note {
    Note {
        slide: None,
        detail,
    }
}

fn missing(src: &str, place: &str) -> Note {
    Note {
        slide: None,
        detail: format!(
            "{place}: the file {src} is missing from the package; the reference was kept."
        ),
    }
}
