//! CourseCraft SCORM package import (L3).
//!
//! Reads a SCORM 1.2 or 2004 package (a zip with `imsmanifest.xml`) and builds a
//! course plus the media it uses. Packages published by CourseCraft are restored
//! as authored; packages from other tools are converted as far as CourseCraft can
//! represent them, and the rest is left out and listed in the [`ImportReport`].
//!
//! The package is hostile input: the zip is read under entry-count, part-size,
//! total-size and expansion-ratio limits ([`Limits`]), and nothing is indexed by
//! an input-derived number without a bounds check. No filesystem access; the
//! caller passes the bytes in.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod build;
mod html;
mod manifest;
mod package;
mod published;
mod qti;
mod report;
mod restore;
mod slides;
mod storyline;
#[cfg(test)]
mod tests;
mod web;

pub use published::census as published_census;
pub use report::{ImportKind, ImportReport, Note, ScormVersion};

use coursecraft_course::Course;
use package::Package;
use restore::{Restore, restore};

/// The manifest every SCORM package carries at its root.
const MANIFEST: &str = "imsmanifest.xml";

/// What an import refuses to exceed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Most zip entries.
    pub max_entries: usize,
    /// Largest single entry, inflated.
    pub max_part_bytes: u64,
    /// Most bytes all entries may inflate to.
    pub max_total_bytes: u64,
    /// Most manifest items.
    pub max_items: usize,
    /// Deepest manifest item nesting.
    pub max_item_depth: usize,
    /// Most slides built.
    pub max_slides: usize,
    /// Most scenes built.
    pub max_scenes: usize,
    /// Largest HTML page read.
    pub max_html_bytes: u64,
    /// Largest XML document parsed (manifest or QTI), in bytes.
    pub max_xml_bytes: usize,
    /// Most XML nodes allowed in one parsed document.
    pub max_xml_nodes: usize,
    /// Most `<resource>` elements allowed in `imsmanifest.xml`.
    pub max_resources: usize,
    /// Most `<file>` elements allowed in one `<resource>`.
    pub max_files_per_resource: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 20_000,
            max_part_bytes: 256 * 1024 * 1024,
            max_total_bytes: 1024 * 1024 * 1024,
            max_items: 5_000,
            max_item_depth: 32,
            max_slides: 1_000,
            max_scenes: 100,
            max_html_bytes: 64 * 1024 * 1024,
            max_xml_bytes: 16 * 1024 * 1024,
            max_xml_nodes: 200_000,
            max_resources: 10_000,
            max_files_per_resource: 10_000,
        }
    }
}

/// Why a package was not imported.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ScormImportError {
    /// The bytes are not a readable zip file.
    #[error("This file is not a readable zip package.")]
    NotAZip,
    /// The zip has no `imsmanifest.xml` at its root.
    #[error("This zip is not a SCORM package: imsmanifest.xml is missing at its root.")]
    NoManifest,
    /// The manifest could not be understood.
    #[error("The package manifest could not be read: {0}")]
    BadManifest(String),
    /// A safety limit was exceeded.
    #[error("The package is too large or too complex to import safely ({0}).")]
    Limit(&'static str),
    /// The package holds nothing that can be imported.
    #[error("The package has no content that can be imported.")]
    Empty,
    /// The built course failed validation.
    #[error("The imported course is not valid: {}", .0.join("; "))]
    Invalid(Vec<String>),
}

/// The result of a successful import.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    /// The course, ready to open.
    pub course: Course,
    /// Media files as `(media key, bytes)`, keyed as the course names them.
    pub media: Vec<(String, Vec<u8>)>,
    /// What was built and what was left out.
    pub report: ImportReport,
}

/// Does `bytes` look like a SCORM package: a zip with `imsmanifest.xml` at its root?
pub fn looks_like_scorm(bytes: &[u8]) -> bool {
    let limits = craft_zip::Limits {
        max_entries: Limits::default().max_entries as u64,
        max_total_bytes: 0,
    };
    match craft_zip::Archive::open(bytes, limits) {
        Ok(archive) => archive.contains(MANIFEST),
        Err(_) => false,
    }
}

/// Import a SCORM package with the default [`Limits`]. `fallback_title` names
/// a course whose package carries no title.
pub fn import_scorm(bytes: &[u8], fallback_title: &str) -> Result<Imported, ScormImportError> {
    import_scorm_with_limits(bytes, fallback_title, Limits::default())
}

/// Import a SCORM package under `limits`.
pub fn import_scorm_with_limits(
    bytes: &[u8],
    fallback_title: &str,
    limits: Limits,
) -> Result<Imported, ScormImportError> {
    let mut package = Package::open(bytes, &limits)?;
    let Some(manifest) = package.get(MANIFEST) else {
        return Err(ScormImportError::NoManifest);
    };
    // The restore path never parses the manifest, so it takes the edition from this light
    // read; the conversion path prefers what the full manifest read finds.
    let version = scorm_version(manifest);
    let mut carried = Vec::new();
    match restore(&mut package, &limits) {
        Restore::Course(mut imported) => {
            imported.report.scorm_version = version;
            report::cap_notes(&mut imported.report.notes);
            return Ok(*imported);
        }
        Restore::Unusable(why) => carried.push(Note {
            slide: None,
            detail: why,
        }),
        Restore::Absent => {}
    }
    let manifest = manifest::read(&package, &limits)?;
    let version = manifest.version.or(version);
    let mut imported = build::build(
        &mut package,
        &manifest,
        &limits,
        fallback_title,
        version,
        carried,
    )?;
    report::cap_notes(&mut imported.report.notes);
    Ok(imported)
}

/// A light read of the manifest's `schemaversion`.
fn scorm_version(manifest: &[u8]) -> Option<ScormVersion> {
    let text = String::from_utf8_lossy(manifest);
    let start = text.find("<schemaversion>")? + "<schemaversion>".len();
    let rest = text.get(start..)?;
    let value = rest.get(..rest.find('<')?)?.trim();
    if value == "1.2" {
        Some(ScormVersion::V12)
    } else if value.starts_with("CAM") || value.starts_with("2004") {
        Some(ScormVersion::V2004)
    } else {
        None
    }
}
