//! CourseCraft publishing (L4).
//!
//! Builds a SCORM 1.2 package in memory from a course, the compiled web player
//! and the course's media, and zips it. No filesystem access, so it also runs
//! in the browser; the CLI does the reading and writing.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::sync::Arc;

use coursecraft_course::{
    BACKGROUND_AUDIO_ID, Course, FontFace, FontStyle, MediaOwner, MediaRole, MediaScope,
    SlideContainer, visit_course_media,
};
use coursecraft_scorm::Standard;
pub use coursecraft_xapi::activity_id_for;
use coursecraft_xapi::{Flavor, MoveOn, PackageSpec, cmi5_xml, tincan_xml};

#[cfg(not(target_arch = "wasm32"))]
mod cache;
mod cartridge;
mod languages;
mod loading_labels;
mod offline;
mod progress;
mod review;
mod transcode;

#[cfg(not(target_arch = "wasm32"))]
pub use cache::{CachedTranscoder, default_cache_dir};
pub use cartridge::{CartridgeLoss, CartridgeNote, cartridge_notes};
pub use coursecraft_codecs::{Encoded, OutputQuality};
pub use languages::{LanguagePackage, language_packages};
pub use progress::{PublishPhase, PublishProgress};
pub use review::{DEFAULT_REVIEW_INLINE_CAP_BYTES, ReviewBuild, ReviewOptions, build_review_files};
pub use transcode::{
    DefaultTranscoder, MEDIA_KEYS, MediaTranscoder, TranscodeJob, estimate_package,
    rewrite_media_srcs,
};

use progress::{Tracker, ZIP_WEIGHT};

#[cfg(test)]
mod language_tests;
#[cfg(test)]
mod m110_s6_tests;
#[cfg(test)]
mod m115_player_tests;
#[cfg(test)]
mod m85_compression_tests;
#[cfg(test)]
mod player_label_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod transcode_tests;

/// Root marker naming the package standard. Missing means SCORM 1.2.
pub const PACKAGE_MARKER: &str = "coursecraft-package.json";

/// Root marker of an offline review copy. A folder holding it is a review
/// copy one of ours wrote, so a later publish into that folder may prune it.
pub const REVIEW_MARKER: &str = "coursecraft-review.json";

/// Resolve `p` for a same-file check even when it does not exist yet.
///
/// The path is made absolute, then walked component by component: each
/// existing prefix is canonicalized (so links in it resolve to their real
/// target before a following `..` pops), and a prefix that does not exist
/// yet is kept lexically, where a following `..` simply pops it. That sees
/// through `<dir>/nonexistent/../course.json` even though neither the whole
/// path nor its parent can be canonicalized.
#[must_use]
pub fn resolve_for_compare(p: &std::path::Path) -> std::path::PathBuf {
    if let Ok(real) = std::fs::canonicalize(p) {
        return real;
    }
    let absolute = if p.is_absolute() {
        p.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(p),
            Err(_) => return p.to_path_buf(),
        }
    };
    let mut resolved = std::path::PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                resolved.pop();
            }
            std::path::Component::Normal(name) => {
                resolved.push(name);
                if let Ok(real) = std::fs::canonicalize(&resolved) {
                    resolved = real;
                }
            }
            other => {
                resolved.push(other.as_os_str());
            }
        }
    }
    if let Ok(real) = std::fs::canonicalize(&resolved) {
        return real;
    }
    resolved
}

/// Whether two existing paths name the same file, by identity (device and
/// inode on Unix, volume and file index on Windows), so a hard link or a
/// symbolic-link alias counts as the same file. Paths that cannot be read
/// fall back to the canonical-path comparison in the callers.
#[must_use]
#[cfg(all(not(target_arch = "wasm32"), unix))]
pub fn same_file_identity(a: &std::path::Path, b: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
        return false;
    };
    ma.dev() == mb.dev() && ma.ino() == mb.ino()
}

/// Windows twin of [`same_file_identity`].
#[must_use]
#[cfg(all(not(target_arch = "wasm32"), windows))]
pub fn same_file_identity(a: &std::path::Path, b: &std::path::Path) -> bool {
    same_file::is_same_file(a, b).unwrap_or(false)
}

/// No file identity to compare on this target; paths decide.
#[must_use]
#[cfg(all(not(target_arch = "wasm32"), not(unix), not(windows)))]
pub fn same_file_identity(_a: &std::path::Path, _b: &std::path::Path) -> bool {
    false
}

/// No filesystem targets exist in the browser build.
#[must_use]
#[cfg(target_arch = "wasm32")]
pub fn same_file_identity(_a: &std::path::Path, _b: &std::path::Path) -> bool {
    false
}

/// The `course.json` a course path names: the file itself, or the one inside
/// a project folder.
fn course_source_file(course: &std::path::Path) -> std::path::PathBuf {
    if course.is_dir() {
        course.join("course.json")
    } else {
        course.to_path_buf()
    }
}

/// Whether writing `out` (a file, or a folder) would land on the course at
/// `course` (a `.ccraft`, a `.json` or a project folder): `out` is the course
/// or its `course.json`, by path or by file identity.
#[must_use]
pub fn output_conflicts_with_course(course: &std::path::Path, out: &std::path::Path) -> bool {
    let source = course_source_file(course);
    let source_resolved = resolve_for_compare(&source);
    let course_resolved = resolve_for_compare(course);
    let out_resolved = resolve_for_compare(out);
    let out_course_file = resolve_for_compare(&out.join("course.json"));
    out_resolved == course_resolved
        || out_resolved == source_resolved
        || out_course_file == source_resolved
        || same_file_identity(out, course)
        || same_file_identity(out, &source)
        || same_file_identity(&out.join("course.json"), &source)
}

/// Whether the folder `dir` is the course's folder or holds the course file
/// at `course` anywhere inside it, so publishing into `dir` (and pruning an
/// old publish there) could overwrite or delete the source course.
///
/// A folder inside the course's own project folder conflicts too: the
/// project's `media/` folder holds the course's media, so publishing there
/// would write over the author's project even though `course.json` itself
/// is not inside `dir`. For a course given as a project folder, any folder
/// inside that project conflicts. For a bare `course.json` (or a `.ccraft`),
/// the project's `media/` folder beside it conflicts — but an ordinary
/// sister folder beside the file (a publish `out/` folder next to a loose
/// `course.json`) stays publishable.
#[must_use]
pub fn output_folder_contains_course(course: &std::path::Path, dir: &std::path::Path) -> bool {
    let source = course_source_file(course);
    let source_resolved = resolve_for_compare(&source);
    let dir_resolved = resolve_for_compare(dir);
    if source_resolved.starts_with(&dir_resolved) || same_file_identity(dir, course) {
        return true;
    }
    if course.is_dir() && dir_resolved.starts_with(resolve_for_compare(course)) {
        return true;
    }
    match source_resolved.parent() {
        Some(parent) => dir_resolved.starts_with(resolve_for_compare(&parent.join("media"))),
        None => false,
    }
}

/// A package standard: SCORM, one of the xAPI flavors, LTI, or standalone Web.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageStandard {
    /// Offline review copy including earlier comments.
    Review,
    Scorm(Standard),
    Xapi(Flavor),
    /// An LTI 1.3 package for the CourseCraft LTI server: the SCORM 1.2 file
    /// set without a manifest, plus a `{"standard":"lti"}` marker.
    Lti,
    /// A standalone web package for any static host: the SCORM 1.2 file set
    /// without a manifest, plus a `{"standard":"web"}` marker.
    Web,
    /// A Common Cartridge 1.1 (`.imscc`): pages and quizzes for the LMS to
    /// hold itself, without the player ([`cartridge_notes`] lists what is lost).
    Cartridge,
}

impl PackageStandard {
    /// The file extension of the zipped package, without the dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Cartridge => "imscc",
            _ => "zip",
        }
    }
}

/// The id the launch page and the marker file give a package standard.
fn standard_id(standard: PackageStandard) -> &'static str {
    match standard {
        PackageStandard::Scorm(standard) => standard.as_id(),
        PackageStandard::Xapi(flavor) => flavor.as_id(),
        PackageStandard::Lti => "lti",
        PackageStandard::Review => "review",
        PackageStandard::Web => "web",
        PackageStandard::Cartridge => "cartridge",
    }
}

/// `html` with `<meta name="coursecraft-standard" content="{id}">` placed just before
/// `</head>`, or `None` when the page is not UTF-8 or has no `</head>` (the player
/// then falls back to fetching the marker file).
fn inject_standard_meta(html: &[u8], id: &str) -> Option<Vec<u8>> {
    inject_meta(html, coursecraft_xapi::STANDARD_META_NAME, id)
}

/// `html` with `<meta name="{name}" content="{content}">` placed just before `</head>`.
/// Both values must already be attribute-safe.
fn inject_meta(html: &[u8], name: &str, content: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(html).ok()?;
    // ASCII lowercasing keeps byte offsets, so the index is valid in `text`.
    let at = text.to_ascii_lowercase().find("</head>")?;
    let (before, after) = text.split_at_checked(at)?;
    let tag = format!("<meta name=\"{name}\" content=\"{content}\">\n");
    let mut out = String::with_capacity(text.len() + tag.len());
    out.push_str(before);
    out.push_str(&tag);
    out.push_str(after);
    Some(out.into_bytes())
}

/// Set one attribute on an `<html ...>` tag string (including its angle
/// brackets), replacing its value when present and appending it otherwise.
/// `value` must already be attribute-safe (a normalised language tag, or
/// `ltr`/`rtl`).
fn set_html_tag_attr(tag: &str, name: &str, value: &str) -> String {
    let lower = tag.to_ascii_lowercase();
    let mut search_from = "<html".len();
    while let Some(rel) = lower.get(search_from..).and_then(|rest| rest.find(name)) {
        let at = search_from + rel;
        let before_ok = tag[..at].chars().last().is_some_and(|c| c.is_whitespace());
        let after_char = tag
            .get(at + name.len()..)
            .and_then(|rest| rest.chars().next());
        let after_ok = after_char.is_none_or(|c| c.is_whitespace() || matches!(c, '=' | '/' | '>'));
        if before_ok && after_ok {
            let mut pos = at + name.len();
            let bytes = tag.as_bytes();
            while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if bytes.get(pos) == Some(&b'=') {
                pos += 1;
                while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                let (value_start, value_end) = match bytes.get(pos) {
                    // Quoted: replace only the inside, keeping both quotes.
                    Some(&quote @ (b'"' | b'\'')) => (
                        pos + 1,
                        tag[pos + 1..]
                            .find(char::from(quote))
                            .map_or(tag.len(), |rel_end| pos + 1 + rel_end),
                    ),
                    _ => (
                        pos,
                        tag[pos..]
                            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
                            .map_or(tag.len(), |rel_end| pos + rel_end),
                    ),
                };
                if value_start <= value_end && value_end <= tag.len() {
                    let mut out = String::with_capacity(tag.len() + value.len());
                    out.push_str(&tag[..value_start]);
                    out.push_str(value);
                    out.push_str(&tag[value_end..]);
                    return out;
                }
            }
            // A valueless attribute (`<html lang>`): give it the value.
            let mut out = String::with_capacity(tag.len() + value.len() + 3);
            out.push_str(&tag[..at]);
            out.push_str(name);
            out.push_str("=\"");
            out.push_str(value);
            out.push('"');
            out.push_str(&tag[at + name.len()..]);
            return out;
        }
        search_from = at + name.len();
    }
    let insert_at = if tag.ends_with("/>") {
        tag.len().saturating_sub(2)
    } else {
        tag.len().saturating_sub(1)
    };
    let mut out = String::with_capacity(tag.len() + name.len() + value.len() + 4);
    out.push_str(&tag[..insert_at]);
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    out.push_str(value);
    out.push('"');
    out.push_str(&tag[insert_at..]);
    out
}

/// `html` with its `<html>` tag carrying the course language as `lang` and
/// `dir="rtl"`/`dir="ltr"` by [`coursecraft_course::language_is_right_to_left`],
/// so the page is correct before the player script runs. A missing or hostile
/// language falls back to `lang="en" dir="ltr"`, matching the player. `None`
/// when the page is not UTF-8 or has no `<html>` tag.
fn inject_language_dir(html: &[u8], language: Option<&str>) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(html).ok()?;
    let lang = language
        .and_then(coursecraft_course::normalize_language_tag)
        .unwrap_or_else(|| "en".to_owned());
    let dir = if coursecraft_course::language_is_right_to_left(&lang) {
        "rtl"
    } else {
        "ltr"
    };
    // ASCII lowercasing keeps byte offsets, so the index is valid in `text`.
    let lower = text.to_ascii_lowercase();
    let mut search_from = 0usize;
    let start = loop {
        let rel = lower.get(search_from..)?.find("<html")?;
        let at = search_from + rel;
        let next = text.get(at + 5..).and_then(|rest| rest.chars().next());
        if next.is_none_or(|c| c.is_whitespace() || matches!(c, '/' | '>')) {
            break at;
        }
        search_from = at + 5;
    };
    let end_rel = text.get(start..)?.find('>')?;
    let tag_end = start + end_rel + 1;
    let tag = text.get(start..tag_end)?;
    let new_tag = set_html_tag_attr(tag, "lang", &lang);
    let new_tag = set_html_tag_attr(&new_tag, "dir", dir);
    let mut out = String::with_capacity(text.len() + new_tag.len());
    out.push_str(&text[..start]);
    out.push_str(&new_tag);
    out.push_str(&text[tag_end..]);
    Some(out.into_bytes())
}

/// The bytes a player file is packaged as: `index.html` gains the standard meta
/// tag and the course language/direction on its `<html>` tag, it and
/// `loading_guard.js` the course's labels ([`loading_labels`]), and every other
/// file is shared unchanged.
fn launch_page_bytes(file: &PackageFile, standard: PackageStandard, course: &Course) -> Arc<[u8]> {
    if file.path == "loading_guard.js" {
        loading_labels::in_script(&file.bytes, course)
            .map_or_else(|| Arc::clone(&file.bytes), Arc::from)
    } else if file.path == "index.html" {
        let with_labels =
            loading_labels::in_page(&file.bytes, course).unwrap_or_else(|| file.bytes.to_vec());
        let with_language =
            inject_language_dir(&with_labels, course.language.as_deref()).unwrap_or(with_labels);
        inject_standard_meta(&with_language, standard_id(standard))
            .map_or_else(|| Arc::from(with_language), Arc::from)
    } else {
        Arc::clone(&file.bytes)
    }
}

/// The `adlcp:masteryscore` a SCORM manifest declares, if any.
///
/// None for a course that tracks slides viewed or a variable only, for one whose
/// quiz result waits for other completion conditions, and for SCORM 1.2 in a
/// completed/incomplete status mode: that mode never reports passed or failed, so
/// a mastery score would promise a result the LMS never gets. `Auto` and the
/// passed modes keep it. The mode is read from the course's last publish
/// settings, the same place the runtime reads it from.
fn scorm_mastery_score(course: &Course, standard: Standard) -> Option<u8> {
    match standard {
        Standard::Scorm12 => {
            let lms_status = course
                .editor
                .last_publish
                .as_ref()
                .map_or(coursecraft_course::LmsStatus::Auto, |p| p.lms_status);
            course.scorm12_mastery_score(lms_status)
        }
        Standard::Scorm2004 => None,
    }
}

/// A single file in a package, holding its relative package path and contents
/// backed by a shared [`Arc`] buffer so media and player bytes are never copied
/// during packaging.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageFile {
    pub path: String,
    pub bytes: Arc<[u8]>,
}

/// In-memory inputs needed to build a package using shared [`Arc`] buffers.
pub struct PackageInput<'a> {
    pub course: &'a Course,
    pub course_json: &'a str,
    pub player_files: &'a [PackageFile],
    pub media: &'a dyn Fn(&str) -> Option<Arc<[u8]>>,
    /// Re-encodes media at the course's output quality; `None` uses [`DefaultTranscoder`]
    /// (pictures and audio). Desktop and CLI pass a [`CachedTranscoder`], which adds video.
    pub transcoder: Option<&'a dyn MediaTranscoder>,
    /// Receives progress reports on the publishing thread.
    pub progress: Option<&'a dyn Fn(&PublishProgress)>,
    /// Polled between files and video frames; `true` stops the publish with
    /// [`PublishError::Cancelled`].
    pub cancel: Option<&'a dyn Fn() -> bool>,
}

/// Publishing errors. Every invalid input is an error, never a panic.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PublishError {
    #[error("player files must contain index.html")]
    MissingIndexHtml,
    #[error(
        "the web player and CourseCraft are from different versions, so the published course may not open. Build the player again with `cargo xtask build-player`, then publish again"
    )]
    OtherPlayer,
    #[error("unsafe path for object {object}: {src}")]
    UnsafePath { object: String, src: String },
    #[error("missing media file for object {object}: {src}")]
    MissingMedia { object: String, src: String },
    #[error("duplicate package file: {0}")]
    DuplicateFile(String),
    #[error("scorm manifest error: {0}")]
    Manifest(#[from] coursecraft_scorm::ScormError),
    #[error("zip error: {0}")]
    Zip(String),
    #[error("course.json could not be rewritten: {0}")]
    CourseJson(String),
    #[error("publishing was cancelled")]
    Cancelled,
    #[error("review publish: {0}")]
    Review(String),
    #[error("Common Cartridge: {0}")]
    Cartridge(String),
    #[error("the package can't be made to work offline: {0}")]
    Offline(String),
    /// A clip with removed parts could not be encoded without them, so
    /// the publish stops instead of shipping the original file. `slide`
    /// names where the clip is used, in plain words.
    #[error(
        "Couldn't remove the cut parts from '{src}' on {slide}: {reason}. Remove the cuts from that clip or replace its file, then publish again."
    )]
    CutEncode {
        src: String,
        slide: String,
        reason: String,
    },
}

impl From<zip::result::ZipError> for PublishError {
    fn from(err: zip::result::ZipError) -> Self {
        PublishError::Zip(err.to_string())
    }
}

impl From<std::io::Error> for PublishError {
    fn from(err: std::io::Error) -> Self {
        PublishError::Zip(err.to_string())
    }
}

pub use coursecraft_format::is_safe_relative_path;

fn add_web_folders(
    web_folders: HashSet<String>,
    web_entries: &HashMap<String, String>,
    files: &mut Vec<PackageFile>,
    web_folder: &WebFolderFiles<'_>,
) -> Result<Vec<String>, PublishError> {
    let mut folders: Vec<String> = web_folders.into_iter().collect();
    folders.sort();
    // Folders whose only file is a PDF entry: the player shows those unsandboxed.
    let mut single_pdf: Vec<String> = Vec::new();
    for folder in folders {
        if !is_safe_relative_path(&folder) || !folder.starts_with("web/") {
            return Err(PublishError::UnsafePath {
                object: "web".to_string(),
                src: folder,
            });
        }
        let entry = web_entries.get(&folder).cloned();
        let folder_files = web_folder(&folder).ok_or_else(|| PublishError::MissingMedia {
            object: "web".to_string(),
            src: entry.clone().unwrap_or_else(|| folder.clone()),
        })?;
        let prefix = format!("{folder}/");
        let mut found_entry = entry.is_none();
        if folder_files.len() == 1
            && entry.as_deref().is_some_and(|e| {
                folder_files.iter().any(|(relative, _)| relative == e)
                    && e.rsplit('.')
                        .next()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
            })
        {
            single_pdf.push(folder.clone());
        }
        for (relative, bytes) in folder_files {
            if !is_safe_relative_path(&relative) || !relative.starts_with(&prefix) {
                return Err(PublishError::UnsafePath {
                    object: "web".to_string(),
                    src: relative,
                });
            }
            if entry.as_deref() == Some(relative.as_str()) {
                found_entry = true;
            }
            files.push(PackageFile {
                path: format!("media/{relative}"),
                bytes,
            });
        }
        if !found_entry {
            return Err(PublishError::MissingMedia {
                object: "web".to_string(),
                src: entry.unwrap_or(folder),
            });
        }
    }
    Ok(single_pdf)
}

/// Mark every web object that shows a lone PDF from one of `folders`
/// (`single_file: true`), so the player can drop its iframe sandbox, and clear
/// the flag on every other web object (a hand-edited `course.json` must not drop
/// the sandbox for a folder with other files). Returns `course_json` unchanged
/// when it cannot be read.
fn mark_single_file_web_objects(course_json: &str, folders: &[String]) -> String {
    fn walk(value: &mut serde_json::Value, folders: &[String]) {
        match value {
            serde_json::Value::Object(map) => {
                let is_lone = map.get("type").and_then(|t| t.as_str()) == Some("web")
                    && map.get("source").is_some_and(|source| {
                        source.get("type").and_then(|t| t.as_str()) == Some("folder")
                            && source
                                .get("path")
                                .and_then(|p| p.as_str())
                                .is_some_and(|path| folders.iter().any(|f| f == path))
                    });
                if is_lone {
                    map.insert("single_file".to_owned(), serde_json::Value::Bool(true));
                } else if map.get("type").and_then(|t| t.as_str()) == Some("web") {
                    map.remove("single_file");
                }
                for child in map.values_mut() {
                    walk(child, folders);
                }
            }
            serde_json::Value::Array(items) => {
                for child in items {
                    walk(child, folders);
                }
            }
            _ => {}
        }
    }
    if !course_json.contains("single_file") && folders.is_empty() {
        return course_json.to_owned();
    }
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(course_json) else {
        return course_json.to_owned();
    };
    walk(&mut value, folders);
    serde_json::to_string(&value).unwrap_or_else(|_| course_json.to_owned())
}

/// Build the full SCORM 1.2 file set in memory.
///
/// This keeps its original signature and behaviour; it calls
/// [`build_package_for`] with [`Standard::Scorm12`].
///
/// # Errors
/// Returns [`PublishError`] if `index.html` is missing, any path is unsafe,
/// a media file cannot be resolved, or manifest generation fails.
pub fn build_package(input: &PackageInput<'_>) -> Result<Vec<PackageFile>, PublishError> {
    build_package_for(input, Standard::Scorm12)
}

/// Build a package for a SCORM standard in memory.
///
/// This delegates to [`build_package_standard`] with
/// [`PackageStandard::Scorm`], so existing SCORM output is unchanged.
///
/// # Errors
/// Returns [`PublishError`] if `index.html` is missing, any path is unsafe,
/// a media file cannot be resolved, or manifest generation fails.
pub fn build_package_for(
    input: &PackageInput<'_>,
    standard: Standard,
) -> Result<Vec<PackageFile>, PublishError> {
    build_package_standard(input, PackageStandard::Scorm(standard))
}

/// Build a package for any supported standard in memory.
///
/// Validates player files and course media paths, replaces any player
/// `course.json` with the current course, and returns the files sorted by
/// path with no duplicates.
///
/// - SCORM packages get `imsmanifest.xml`; 2004 also gets a standard marker.
/// - cmi5 gets `cmi5.xml` and a `{"standard":"cmi5"}` marker.
/// - xAPI gets `tincan.xml` and a `{"standard":"xapi"}` marker.
/// - LTI gets the SCORM 1.2 file set without a manifest and a
///   `{"standard":"lti"}` marker.
///
/// xAPI and LTI packages have no `imsmanifest.xml`.
///
/// # Errors
/// Returns [`PublishError`] if `index.html` is missing, any path is unsafe,
/// a media file cannot be resolved, or manifest generation fails.
pub fn build_package_standard(
    input: &PackageInput<'_>,
    standard: PackageStandard,
) -> Result<Vec<PackageFile>, PublishError> {
    build_package_standard_with_folders(input, standard, &|_| None)
}

/// Build a package and include every file in each web object's folder.
///
/// `web_folder` receives a folder path relative to `media/` (for example
/// `web/site`) and returns its files keyed the same way (`web/site/index.html`).
/// Returning `None` is reported as missing media. Use this from hosts that can
/// list a folder; the plain [`build_package_standard`] cannot and rejects a
/// course that uses a folder source.
///
/// # Errors
/// Returns [`PublishError`] for the same reasons as [`build_package_standard`],
/// plus unsafe or missing web-folder files.
/// Lists a web object's folder files by media-relative path using shared [`Arc`] buffers.
pub type WebFolderFiles<'a> = dyn Fn(&str) -> Option<Vec<(String, Arc<[u8]>)>> + 'a;

pub fn build_package_standard_with_folders(
    input: &PackageInput<'_>,
    standard: PackageStandard,
    web_folder: &WebFolderFiles<'_>,
) -> Result<Vec<PackageFile>, PublishError> {
    let tracker = Tracker::new(input.progress, input.cancel);
    build_package_entries(input, standard, web_folder, &tracker, false, false)
}

/// Build a package and zip it into `out`, reporting progress over both steps (re-encoding and
/// zipping, weighted by bytes) and ending with [`PublishPhase::Done`]. Returns the package
/// files, for hosts that also write a folder.
///
/// # Errors
/// As [`build_package_standard_with_folders`], plus zip errors and
/// [`PublishError::Cancelled`].
pub fn write_package_to<W: std::io::Write + std::io::Seek>(
    input: &PackageInput<'_>,
    standard: PackageStandard,
    web_folder: &WebFolderFiles<'_>,
    out: W,
) -> Result<Vec<PackageFile>, PublishError> {
    let tracker = Tracker::new(input.progress, input.cancel);
    let files = build_package_entries(input, standard, web_folder, &tracker, true, false)?;
    tracker.set_span(tracker.hi(), 1.0);
    zip_with_tracker(&files, out, &tracker)?;
    tracker.report(PublishPhase::Done, files.len(), files.len(), None, 1.0);
    Ok(files)
}

/// Build a package and write its zip to `path`: through a temporary file next to it, renamed
/// into place only when complete, so a failed or cancelled publish leaves no partial file.
/// Returns the package files and the zip's size in bytes.
///
/// # Errors
/// As [`write_package_to`], plus file errors (as [`PublishError::Zip`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn write_package_file(
    input: &PackageInput<'_>,
    standard: PackageStandard,
    web_folder: &WebFolderFiles<'_>,
    path: &std::path::Path,
) -> Result<(Vec<PackageFile>, u64), PublishError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = cache::tmp_sibling(path);
    let result = (|| {
        let file = std::fs::File::create(&tmp)?;
        let mut writer = std::io::BufWriter::with_capacity(256 * 1024, file);
        let files = write_package_to(input, standard, web_folder, &mut writer)?;
        writer.flush()?;
        let file = writer
            .into_inner()
            .map_err(|e| PublishError::Zip(e.error().to_string()))?;
        file.sync_all()?;
        let len = file.metadata().map_or(0, |m| m.len());
        drop(file);
        std::fs::rename(&tmp, path)?;
        Ok((files, len))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// One media file of the package, before re-encoding.
struct MediaEntry<'c> {
    src: &'c str,
    bytes: Arc<[u8]>,
}

/// The `fonts/<dir>/OFL.txt` beside each published course font `fonts/<dir>/<file>`
/// that the project media hold.
fn font_licences(course: &Course, media: &dyn Fn(&str) -> Option<Arc<[u8]>>) -> Vec<String> {
    coursecraft_course::font_licence_keys(course)
        .into_iter()
        .filter(|licence| media(licence).is_some())
        .collect()
}

/// The encoded result for one file: a larger result is kept for a clip
/// with cuts, another clip's original stays when it is not smaller, and
/// a clip with cuts that produced no file is an error.
fn finish_encoded(
    encoded: Option<Encoded>,
    has_cuts: bool,
    original_len: usize,
    src: &str,
    slide_label: &str,
) -> Result<Option<Encoded>, PublishError> {
    // An empty result is no result: a damaged cache entry must never be
    // the rendered clip, and for a clip with cuts it stops the publish.
    let encoded = encoded.filter(|e| !e.bytes.is_empty());
    if has_cuts && encoded.is_none() {
        return Err(PublishError::CutEncode {
            src: src.to_owned(),
            slide: slide_or_default(slide_label),
            reason: "the encoder produced no file".to_owned(),
        });
    }
    Ok(if has_cuts {
        encoded
    } else {
        encoded.filter(|e| e.bytes.len() < original_len)
    })
}

fn slide_or_default(label: &str) -> String {
    if label.is_empty() {
        "the slide it is used on".to_owned()
    } else {
        label.to_owned()
    }
}

/// The declared length of a media file in milliseconds, from its headers:
/// a video's container length, or an audio file's header length. A zero
/// or unreadable length counts as unknown (`None`): headers that declare
/// no samples say nothing about how long the clip is.
#[must_use]
pub fn probe_media_ms(src: &str, bytes: &[u8], video: bool) -> Option<u64> {
    if video {
        transcode::video_probe(bytes)
            .0
            .filter(|s| s.is_finite() && *s > 0.0)
            .map(|s| (s * 1000.0).round() as u64)
            .filter(|ms| *ms > 0)
    } else {
        coursecraft_codecs::header_duration_ms(bytes, transcode::extension(src).as_deref())
            .ok()
            .flatten()
            .filter(|ms| *ms > 0)
    }
}

/// [`probe_media_ms`] for a file whose kind is not known: the audio
/// header first, then the video container length. Zero counts as unknown.
#[must_use]
pub fn probe_media_ms_any(src: &str, bytes: &[u8]) -> Option<u64> {
    probe_media_ms(src, bytes, false).or_else(|| probe_media_ms(src, bytes, true))
}

/// The declared length of a media file in milliseconds, from its headers.
fn probe_file_ms(src: &str, bytes: &Arc<[u8]>, kind: Option<transcode::Kind>) -> Option<u64> {
    match kind {
        Some(transcode::Kind::Audio) => probe_media_ms(src, bytes, false),
        Some(transcode::Kind::Video) => probe_media_ms(src, bytes, true),
        _ => None,
    }
}

/// The kept parts of a clip in file time, as the time map reports them.
type KeptParts = Vec<(u64, Option<u64>)>;

/// Converted caption file names by `(caption file, kept parts)`.
type CaptionNames = HashMap<(String, KeptParts), String>;

/// Where one audio or video object sits, for matching it to the same
/// object in the published course: its slide, its layer (`None` for the
/// base layer) and its own id.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ClipKey {
    slide_id: String,
    layer_id: Option<String>,
    object_id: String,
}

/// One audio or video object that uses a media file, as collected before
/// the file lengths (and so the kept parts) are known.
struct ClipUseRaw<'c> {
    key: ClipKey,
    src: &'c str,
    role: MediaRole,
    owner: MediaOwner<'c>,
    trim: Option<coursecraft_course::Trim>,
    cuts: Vec<coursecraft_course::MediaCut>,
    /// Its caption file and those further languages give it.
    captions: Vec<String>,
    label: String,
}

/// One audio or video object that uses a media file, with its kept parts
/// and effective quality resolved.
#[derive(Clone)]
struct ClipUse {
    key: ClipKey,
    src: String,
    role: MediaRole,
    kept: KeptParts,
    has_cuts: bool,
    /// Stored removed parts that remove nothing in the real file (past
    /// its end, or outside the trim): publish strips them from the
    /// published course and ships the clip as it is.
    strip_cuts: bool,
    quality: OutputQuality,
    map: coursecraft_course::ClipMap,
    /// Its caption file and those further languages give it.
    captions: Vec<String>,
    label: String,
}

/// One distinct rendered clip: a source file with one set of kept parts at
/// one effective quality. Objects that agree on all three share the file.
struct ClipVariant {
    role: MediaRole,
    kept: KeptParts,
    quality: OutputQuality,
    label: String,
    keys: Vec<ClipKey>,
}

/// One distinct converted caption file: a caption file with one set of
/// kept parts from the clip that uses it.
struct CaptionVariant {
    kept: KeptParts,
    map: coursecraft_course::ClipMap,
    label: String,
}

/// Convert one video cue time (file time) to clip time for the published
/// course. A cue inside a removed part is left out (`None`); a cue before
/// the trim start snaps to the start of the clip, as it fires there in the
/// original; a cue past a finite clip end never fires.
fn convert_cue_ms(map: &coursecraft_course::ClipMap, at_ms: f64) -> Option<f64> {
    if !at_ms.is_finite() || at_ms < 0.0 {
        return Some(0.0);
    }
    if map.removed_at_f64(at_ms).is_some() {
        return None;
    }
    if map.effective_end_ms().is_some_and(|end| at_ms > end as f64) {
        return None;
    }
    if at_ms < map.effective_start_ms() as f64 {
        return Some(0.0);
    }
    let whole = at_ms.floor();
    let frac = at_ms - whole;
    let whole_ms = whole as u64;
    map.file_to_clip_ms(whole_ms)
        .map(|clip_ms| clip_ms as f64 + frac)
}

// Caption retiming for rendered clips lives in `coursecraft-course`
// (`retime_webvtt`), shared with the destructive editors, so a
// published caption file and an editor-saved one move by the same map.

/// Whether any audio or video object on a publishable slide, master or
/// bank slide (placeholders and layers included) carries authoring-only
/// split points that must be stripped from the published `course.json`.
fn course_has_splits(course: &Course) -> bool {
    course
        .scenes
        .iter()
        .flat_map(|scene| scene.slides.iter())
        .chain(course.masters.iter())
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()))
        .flat_map(|slide| {
            slide
                .objects
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        })
        .any(|object| match &object.kind {
            coursecraft_course::ObjectKind::Audio { splits, .. }
            | coursecraft_course::ObjectKind::Video { splits, .. } => !splits.is_empty(),
            _ => false,
        })
}

/// Rewrite the published course for the rendered clips, object by object:
/// a clip with removed parts points at its rendered file with its removed
/// parts and split points gone and its cue times in clip time; a rendered
/// video that keeps cues also keeps a trim from 0 to its rendered length,
/// so the runtime knows where it ends (a cue at that end could otherwise
/// be lost when a host stops reporting positions); split points are
/// removed from every audio and video object; a plain clip keeps the name
/// the plain re-encode gave it. Triggers that name a cue left out with a
/// removed part are removed too, so the published course still validates
/// (a trigger naming a missing cue is an error, and a disabled one is
/// still checked).
fn rewrite_published_clips(
    course_json: &str,
    uses: &HashMap<ClipKey, ClipUse>,
    variant_names: &HashMap<ClipKey, String>,
    variant_ends: &HashMap<ClipKey, u64>,
    caption_names: &CaptionNames,
    renamed: &HashMap<String, String>,
) -> Result<String, PublishError> {
    let mut published =
        Course::from_json(course_json).map_err(|e| PublishError::CourseJson(e.to_string()))?;
    let mut removed_cues: HashMap<(String, String), std::collections::HashSet<String>> =
        HashMap::new();
    let slides: Vec<&mut coursecraft_course::Slide> = published
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .chain(published.masters.iter_mut())
        .chain(
            published
                .banks
                .iter_mut()
                .flat_map(|bank| bank.slides.iter_mut()),
        )
        .collect();
    for slide in slides {
        let slide_id = slide.id.clone();
        for object in &mut slide.objects {
            let key = ClipKey {
                slide_id: slide_id.clone(),
                layer_id: None,
                object_id: object.id.clone(),
            };
            rewrite_clip_object(
                object,
                &key,
                uses,
                variant_names,
                variant_ends,
                caption_names,
                renamed,
                &mut removed_cues,
            );
        }
        for layer in &mut slide.layers {
            let layer_id = layer.id.clone();
            for object in &mut layer.objects {
                let key = ClipKey {
                    slide_id: slide_id.clone(),
                    layer_id: Some(layer_id.clone()),
                    object_id: object.id.clone(),
                };
                rewrite_clip_object(
                    object,
                    &key,
                    uses,
                    variant_names,
                    variant_ends,
                    caption_names,
                    renamed,
                    &mut removed_cues,
                );
            }
        }
        retain_live_cue_triggers(&mut slide.triggers, &slide_id, &removed_cues);
        for layer in &mut slide.layers {
            retain_live_cue_triggers(&mut layer.triggers, &slide_id, &removed_cues);
        }
    }
    languages::rename_captions(&mut published, uses, caption_names);
    published
        .to_json_compact()
        .map_err(|e| PublishError::CourseJson(e.to_string()))
}

/// Drop triggers whose cue was left out with a removed part on this slide.
fn retain_live_cue_triggers(
    triggers: &mut Vec<coursecraft_course::Trigger>,
    slide_id: &str,
    removed_cues: &HashMap<(String, String), std::collections::HashSet<String>>,
) {
    triggers.retain(|trigger| {
        !matches!(
            &trigger.when,
            coursecraft_course::Event::CueReached { object, cue }
                if removed_cues
                    .get(&(slide_id.to_owned(), object.clone()))
                    .is_some_and(|gone| gone.contains(cue))
        )
    });
}

/// Rewrite one audio or video object in the published course; other
/// objects are untouched.
#[allow(clippy::too_many_arguments)]
fn rewrite_clip_object(
    object: &mut coursecraft_course::Object,
    key: &ClipKey,
    uses: &HashMap<ClipKey, ClipUse>,
    variant_names: &HashMap<ClipKey, String>,
    variant_ends: &HashMap<ClipKey, u64>,
    caption_names: &CaptionNames,
    renamed: &HashMap<String, String>,
    removed_cues: &mut HashMap<(String, String), std::collections::HashSet<String>>,
) {
    // Split points are authoring-only and leave every published object,
    // placeholders included; a placeholder is in no clip use, so nothing
    // else about it is rewritten.
    match &mut object.kind {
        coursecraft_course::ObjectKind::Audio {
            src,
            trim,
            cuts,
            splits,
            captions,
            caption_tracks,
            ..
        } => {
            splits.clear();
            rewrite_clip_fields(
                src,
                trim,
                cuts,
                captions,
                caption_tracks,
                key,
                uses,
                variant_names,
                caption_names,
                renamed,
            );
        }
        coursecraft_course::ObjectKind::Video {
            src,
            trim,
            cuts,
            splits,
            captions,
            caption_tracks,
            cues,
            ..
        } => {
            splits.clear();
            rewrite_clip_fields(
                src,
                trim,
                cuts,
                captions,
                caption_tracks,
                key,
                uses,
                variant_names,
                caption_names,
                renamed,
            );
            if let Some(u) = uses.get(key)
                && u.has_cuts
            {
                let mut kept_cues = Vec::with_capacity(cues.len());
                for cue in cues.drain(..) {
                    match convert_cue_ms(&u.map, cue.at_ms) {
                        Some(at_ms) => kept_cues.push(coursecraft_course::Cue { at_ms, ..cue }),
                        None => {
                            removed_cues
                                .entry((key.slide_id.clone(), key.object_id.clone()))
                                .or_default()
                                .insert(cue.id);
                        }
                    }
                }
                *cues = kept_cues;
                // A rendered video that keeps cues gets a trim from 0 to
                // its rendered length, so the runtime knows its end even
                // when the host reports no position there. The end is the
                // longer of the kept length and the length probed from
                // the encoded file, and never before a kept cue (rounding
                // must not put it before a cue at the clip's end). Sounds
                // and cue-less videos keep no trim.
                if !cues.is_empty() {
                    let known_end = [u.map.clip_length_ms(), variant_ends.get(key).copied()]
                        .into_iter()
                        .flatten()
                        .max();
                    if let Some(mut end_ms) = known_end {
                        for cue in cues.iter() {
                            if cue.at_ms.is_finite() && cue.at_ms > 0.0 {
                                let ceil = cue.at_ms.ceil();
                                let cue_end = if ceil >= u64::MAX as f64 {
                                    u64::MAX
                                } else {
                                    ceil as u64
                                };
                                end_ms = end_ms.max(cue_end);
                            }
                        }
                        *trim = Some(coursecraft_course::Trim {
                            start_ms: 0,
                            end_ms: Some(end_ms.min(coursecraft_course::MAX_TRIM_MS)),
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

/// The shared audio/video rewrite: a clip with removed parts points at its
/// rendered file without removed parts and with its converted captions
/// (its trim goes too; a rendered video with cues gets its rendered-length
/// trim in the caller); a plain clip takes the plain re-encode's name, if
/// any.
#[allow(clippy::too_many_arguments)]
fn rewrite_clip_fields(
    src: &mut String,
    trim: &mut Option<coursecraft_course::Trim>,
    cuts: &mut Vec<coursecraft_course::MediaCut>,
    captions: &mut Option<String>,
    caption_tracks: &mut [coursecraft_course::CaptionTrack],
    key: &ClipKey,
    uses: &HashMap<ClipKey, ClipUse>,
    variant_names: &HashMap<ClipKey, String>,
    caption_names: &CaptionNames,
    renamed: &HashMap<String, String>,
) {
    let Some(u) = uses.get(key) else {
        return;
    };
    if u.has_cuts {
        if let Some(name) = variant_names.get(key) {
            name.clone_into(src);
        }
        *trim = None;
        cuts.clear();
        let files = captions
            .iter_mut()
            .chain(caption_tracks.iter_mut().map(|track| &mut track.src));
        for cap in files {
            if let Some(name) = caption_names.get(&(cap.clone(), u.kept.clone())) {
                cap.clone_from(name);
            }
        }
    } else {
        if u.strip_cuts {
            cuts.clear();
        }
        if let Some(name) = renamed.get(src.as_str()) {
            name.clone_into(src);
        }
    }
}

/// The fraction of the reported publish progress that transcoding spans.
fn transcode_share(work_bytes: f64, zip_bytes: f64) -> f32 {
    let total = work_bytes + zip_bytes;
    if total > 0.0 {
        (work_bytes / total) as f32
    } else {
        0.0
    }
}

/// The clip uses resolved against the collected files: per-object uses,
/// distinct rendered clips and caption conversions per source file, and
/// whether each file's own path must still ship.
struct ResolvedClips {
    uses_by_key: HashMap<ClipKey, ClipUse>,
    variants_by_src: HashMap<String, Vec<ClipVariant>>,
    caption_variants_by_src: HashMap<String, Vec<CaptionVariant>>,
    plain_needed_by_src: HashMap<String, bool>,
}

/// Resolve every clip object's kept parts from the one time map over its
/// file's declared length. A clip inside a web folder or with a remote
/// source is not packaged as a file of its own and is left out (it ships
/// as it is, as before).
#[allow(clippy::too_many_arguments)]
fn resolve_clip_uses(
    raw_uses: &[ClipUseRaw<'_>],
    bytes_by_src: &HashMap<&str, Arc<[u8]>>,
    entry_srcs: &[&str],
    ref_clips: &HashMap<&str, Vec<Option<ClipKey>>>,
    quality: &OutputQuality,
    in_web_folder: &dyn Fn(&str) -> bool,
) -> Result<ResolvedClips, PublishError> {
    let mut clip_uses: Vec<ClipUse> = Vec::new();
    for raw in raw_uses {
        let Some(bytes) = bytes_by_src.get(raw.src) else {
            continue;
        };
        if in_web_folder(raw.src) {
            continue;
        }
        let Some(kind) = transcode::kind_of(raw.role) else {
            return Err(PublishError::CutEncode {
                src: raw.src.to_owned(),
                slide: raw.label.clone(),
                reason: "this publisher cannot encode it without the removed parts".to_owned(),
            });
        };
        let file_ms = probe_file_ms(raw.src, bytes, Some(kind));
        let map = coursecraft_course::ClipMap::new(raw.trim, &raw.cuts, file_ms);
        let has_cuts = !map.is_plain();
        let strip_cuts = !raw.cuts.is_empty() && map.is_plain();
        if strip_cuts {
            #[cfg(not(target_arch = "wasm32"))]
            log::warn!(
                "removed part(s) on '{}' ({}) remove nothing in the file; publishing ships the clip as it is and drops them from the published course",
                raw.src,
                raw.label
            );
        }
        let kept: KeptParts = map
            .kept_parts()
            .iter()
            .map(|p| (p.start_ms, p.end_ms))
            .collect();
        if has_cuts && kept.is_empty() {
            return Err(PublishError::CutEncode {
                src: raw.src.to_owned(),
                slide: raw.label.clone(),
                reason: "the removed parts leave nothing of the clip to keep".to_owned(),
            });
        }
        let mut one = transcode::Usage::default();
        one.add(raw.role, &raw.owner);
        clip_uses.push(ClipUse {
            key: raw.key.clone(),
            src: raw.src.to_owned(),
            role: raw.role,
            kept: if has_cuts { kept } else { Vec::new() },
            has_cuts,
            strip_cuts,
            quality: one.effective_quality(quality),
            map,
            captions: raw.captions.clone(),
            label: raw.label.clone(),
        });
    }
    let uses_by_key: HashMap<ClipKey, ClipUse> = clip_uses
        .iter()
        .map(|u| (u.key.clone(), u.clone()))
        .collect();
    // Distinct rendered clips per source file, in first-use order.
    let mut variants_by_src: HashMap<String, Vec<ClipVariant>> = HashMap::new();
    for u in &clip_uses {
        if !u.has_cuts {
            continue;
        }
        let list = variants_by_src.entry(u.src.clone()).or_default();
        if let Some(variant) = list
            .iter_mut()
            .find(|v| v.role == u.role && v.kept == u.kept && v.quality == u.quality)
        {
            variant.keys.push(u.key.clone());
        } else {
            list.push(ClipVariant {
                role: u.role,
                kept: u.kept.clone(),
                quality: u.quality,
                label: u.label.clone(),
                keys: vec![u.key.clone()],
            });
        }
    }
    // Distinct converted caption files per caption file, by kept parts.
    let mut caption_variants_by_src: HashMap<String, Vec<CaptionVariant>> = HashMap::new();
    for u in &clip_uses {
        if !u.has_cuts {
            continue;
        }
        for cap in &u.captions {
            let list = caption_variants_by_src.entry(cap.clone()).or_default();
            if !list.iter().any(|v| v.kept == u.kept) {
                list.push(CaptionVariant {
                    kept: u.kept.clone(),
                    map: u.map.clone(),
                    label: u.label.clone(),
                });
            }
        }
    }
    // Whether the file at its own path must still ship: something other
    // than a clip with removed parts uses it (a plain clip, background
    // audio, a Resource download, a poster, ...). Caption files use the
    // same test against the clips that caption them.
    let plain_needed_for = |src: &str| -> bool {
        let cut_keys: HashSet<&ClipKey> = if caption_variants_by_src.contains_key(src) {
            clip_uses
                .iter()
                .filter(|u| u.has_cuts && u.captions.iter().any(|cap| cap == src))
                .map(|u| &u.key)
                .collect()
        } else {
            clip_uses
                .iter()
                .filter(|u| u.has_cuts && u.src == src)
                .map(|u| &u.key)
                .collect()
        };
        ref_clips.get(src).is_none_or(|refs| {
            refs.iter()
                .any(|k| k.as_ref().is_none_or(|key| !cut_keys.contains(key)))
        })
    };
    let plain_needed_by_src: HashMap<String, bool> = entry_srcs
        .iter()
        .map(|src| ((*src).to_owned(), plain_needed_for(src)))
        .collect();
    Ok(ResolvedClips {
        uses_by_key,
        variants_by_src,
        caption_variants_by_src,
        plain_needed_by_src,
    })
}

/// Package one media entry: its converted caption files when a clip with
/// removed parts captions it, otherwise its plain copy when something
/// still needs the file itself, plus one rendered file per distinct set
/// of kept parts. Returns the transcoding work done after this entry.
#[allow(clippy::too_many_arguments)]
fn push_media_entry(
    entry: MediaEntry<'_>,
    index: usize,
    total: usize,
    role: Option<MediaRole>,
    plain_needed: bool,
    variants: &[ClipVariant],
    caption_variants: Option<&[CaptionVariant]>,
    transcoder: &dyn MediaTranscoder,
    cancel: &dyn Fn() -> bool,
    tracker: &Tracker<'_>,
    work_bytes: f64,
    done_bytes: f64,
    slide_long_side: u32,
    item_quality: OutputQuality,
    resource: bool,
    taken: &mut HashSet<String>,
    web_prefixes: &[String],
    files: &mut Vec<PackageFile>,
    renamed: &mut HashMap<String, String>,
    variant_name_by_key: &mut HashMap<ClipKey, String>,
    variant_end_by_key: &mut HashMap<ClipKey, u64>,
    caption_name_by_variant: &mut CaptionNames,
) -> Result<f64, PublishError> {
    let mut done_bytes = done_bytes;
    // Captions of a clip with removed parts get a converted file per set
    // of kept parts; the original caption file ships only when a plain
    // clip (or another reference) still uses it.
    if let Some(caption_variants) = caption_variants {
        if plain_needed {
            files.push(PackageFile {
                path: format!("media/{}", entry.src),
                bytes: Arc::clone(&entry.bytes),
            });
        }
        for variant in caption_variants {
            let converted = coursecraft_course::retime_webvtt(&entry.bytes, &variant.map);
            let ext = transcode::extension(entry.src).unwrap_or_else(|| "vtt".to_owned());
            let Some(name) = new_media_name(entry.src, &ext, taken, web_prefixes) else {
                return Err(PublishError::CutEncode {
                    src: entry.src.to_owned(),
                    slide: variant.label.clone(),
                    reason: "no free file name was found for the converted captions".to_owned(),
                });
            };
            caption_name_by_variant
                .insert((entry.src.to_owned(), variant.kept.clone()), name.clone());
            files.push(PackageFile {
                path: format!("media/{name}"),
                bytes: Arc::from(converted),
            });
        }
        return Ok(done_bytes);
    }
    // The plain copy: shipped only when something other than a clip with
    // removed parts still needs this file at its own path, or when no
    // clip with removed parts uses it at all.
    if plain_needed || variants.is_empty() {
        if let Some(role) = role {
            let len = entry.bytes.len() as f64;
            let start = done_bytes;
            let local = |p: f64| {
                if work_bytes > 0.0 {
                    (start + p.clamp(0.0, 1.0) * len) / work_bytes
                } else {
                    1.0
                }
            };
            let report = |p: f32| {
                tracker.report(
                    PublishPhase::Transcoding,
                    index,
                    total,
                    Some(entry.src),
                    local(f64::from(p)),
                );
            };
            let hits_before = transcoder.cache_hits();
            let job = TranscodeJob {
                src: entry.src,
                role,
                bytes: &entry.bytes,
                quality: &item_quality,
                slide_long_side,
                progress: &report,
                cancel,
                kept_parts: &[],
                slide_label: "",
            };
            let encoded = transcoder.transcode(&job)?;
            done_bytes += len;
            if transcoder.cache_hits() > hits_before {
                tracker.report_cached(
                    PublishPhase::Transcoding,
                    index.saturating_add(1),
                    total,
                    Some(entry.src),
                    local(1.0),
                );
            } else {
                tracker.report(
                    PublishPhase::Transcoding,
                    index.saturating_add(1),
                    total,
                    Some(entry.src),
                    local(1.0),
                );
            }
            match encoded.filter(|e| !e.bytes.is_empty() && e.bytes.len() < entry.bytes.len()) {
                Some(encoded) => {
                    if transcode::same_extension(entry.src, encoded.ext) && !resource {
                        files.push(PackageFile {
                            path: format!("media/{}", entry.src),
                            bytes: Arc::from(encoded.bytes),
                        });
                    } else if let Some(name) =
                        new_media_name(entry.src, encoded.ext, taken, web_prefixes)
                    {
                        renamed.insert(entry.src.to_owned(), name.clone());
                        if resource {
                            files.push(PackageFile {
                                path: format!("media/{}", entry.src),
                                bytes: Arc::clone(&entry.bytes),
                            });
                        }
                        files.push(PackageFile {
                            path: format!("media/{name}"),
                            bytes: Arc::from(encoded.bytes),
                        });
                    } else {
                        // No free name: the original ships under its own path.
                        files.push(PackageFile {
                            path: format!("media/{}", entry.src),
                            bytes: Arc::clone(&entry.bytes),
                        });
                    }
                }
                None => {
                    files.push(PackageFile {
                        path: format!("media/{}", entry.src),
                        bytes: Arc::clone(&entry.bytes),
                    });
                }
            }
        } else {
            files.push(PackageFile {
                path: format!("media/{}", entry.src),
                bytes: Arc::clone(&entry.bytes),
            });
        }
    }
    // One rendered file per distinct set of kept parts (and effective
    // quality): encoded without the removed parts, trim included, or the
    // publish stops naming the clip. A larger result is kept.
    for variant in variants {
        let len = entry.bytes.len() as f64;
        let start = done_bytes;
        let local = |p: f64| {
            if work_bytes > 0.0 {
                (start + p.clamp(0.0, 1.0) * len) / work_bytes
            } else {
                1.0
            }
        };
        let report = |p: f32| {
            tracker.report(
                PublishPhase::Transcoding,
                index,
                total,
                Some(entry.src),
                local(f64::from(p)),
            );
        };
        let hits_before = transcoder.cache_hits();
        let job = TranscodeJob {
            src: entry.src,
            role: variant.role,
            bytes: &entry.bytes,
            quality: &variant.quality,
            slide_long_side,
            progress: &report,
            cancel,
            kept_parts: &variant.kept,
            slide_label: &variant.label,
        };
        let encoded = finish_encoded(
            transcoder.transcode(&job)?,
            true,
            entry.bytes.len(),
            entry.src,
            &variant.label,
        )?;
        done_bytes += len;
        if transcoder.cache_hits() > hits_before {
            tracker.report_cached(
                PublishPhase::Transcoding,
                index.saturating_add(1),
                total,
                Some(entry.src),
                local(1.0),
            );
        } else {
            tracker.report(
                PublishPhase::Transcoding,
                index.saturating_add(1),
                total,
                Some(entry.src),
                local(1.0),
            );
        }
        let Some(encoded) = encoded else {
            return Err(PublishError::CutEncode {
                src: entry.src.to_owned(),
                slide: variant.label.clone(),
                reason: "the encoder produced no file".to_owned(),
            });
        };
        let Some(name) = new_media_name(entry.src, encoded.ext, taken, web_prefixes) else {
            return Err(PublishError::CutEncode {
                src: entry.src.to_owned(),
                slide: variant.label.clone(),
                reason: "no free file name was found for the encoded clip".to_owned(),
            });
        };
        // The rendered length as its headers declare it, for the trim a
        // rendered video with cues gets when its course is rewritten.
        let rendered_ms = (variant.role == MediaRole::Video).then(|| {
            probe_file_ms(
                entry.src,
                &Arc::from(encoded.bytes.as_slice()),
                Some(transcode::Kind::Video),
            )
        });
        for key in &variant.keys {
            variant_name_by_key.insert(key.clone(), name.clone());
            if let Some(Some(end_ms)) = rendered_ms {
                variant_end_by_key.insert(key.clone(), end_ms);
            }
        }
        files.push(PackageFile {
            path: format!("media/{name}"),
            bytes: Arc::from(encoded.bytes),
        });
    }
    Ok(done_bytes)
}

/// A player's wasm file is far larger than this; anything smaller is not one.
const MIN_PLAYER_WASM: usize = 1024 * 1024;

/// Whether the player was built from other sources than this program. Its wasm file carries
/// the format it reads ([`coursecraft_course::FORMAT_STAMP`]); an old one carries none.
fn is_other_player(player_files: &[PackageFile]) -> bool {
    let stamp = coursecraft_course::FORMAT_STAMP.as_bytes();
    player_files
        .iter()
        .filter(|f| f.path.to_ascii_lowercase().ends_with(".wasm"))
        .filter(|f| f.bytes.len() >= MIN_PLAYER_WASM && f.bytes.starts_with(b"\0asm"))
        .any(|f| !f.bytes.windows(stamp.len()).any(|part| part == stamp))
}

/// The files of the player folder, checked: every path is safe and `index.html` is there.
fn player_package_files(
    player_files: &[PackageFile],
    standard: PackageStandard,
    course: &Course,
) -> Result<Vec<PackageFile>, PublishError> {
    let mut has_index = false;
    let mut files: Vec<PackageFile> = Vec::new();

    for player_file in player_files {
        if !is_safe_relative_path(&player_file.path) {
            return Err(PublishError::UnsafePath {
                object: "player".to_string(),
                src: player_file.path.clone(),
            });
        }
        if player_file.path == "index.html" {
            has_index = true;
        }
        if player_file.path == "course.json" || player_file.path == PACKAGE_MARKER {
            // Ours replace any course.json or standard marker in the player folder.
            continue;
        }
        // The launch page states the package standard itself, so a failed fetch of
        // the marker file can never turn tracking into SCORM 1.2 by accident.
        let bytes = launch_page_bytes(player_file, standard, course);
        files.push(PackageFile {
            path: player_file.path.clone(),
            bytes,
        });
    }

    if !has_index {
        return Err(PublishError::MissingIndexHtml);
    }
    if is_other_player(player_files) {
        return Err(PublishError::OtherPlayer);
    }
    Ok(files)
}

fn build_package_entries(
    input: &PackageInput<'_>,
    standard: PackageStandard,
    web_folder: &WebFolderFiles<'_>,
    tracker: &Tracker<'_>,
    zip_follows: bool,
    for_review: bool,
) -> Result<Vec<PackageFile>, PublishError> {
    if standard == PackageStandard::Review {
        return Ok(review::build_with_tracker(
            input,
            web_folder,
            &ReviewOptions::default(),
            tracker,
            zip_follows,
        )?
        .files);
    }
    if standard == PackageStandard::Cartridge {
        return cartridge::build(input, web_folder, tracker, zip_follows);
    }
    let input_course_json = input.course_json;
    let media = input.media;
    // Everything below (course.json, media, fonts, subsets, video work) comes from
    // the course as it is played: without the masters and layouts nothing uses.
    let view = languages::shown_only(published_view(input.course, for_review, media));
    let course: &Course = &view;
    tracker.check()?;
    tracker.report(PublishPhase::Collecting, 0, 0, None, 0.0);

    // 1. Validate player files and check for index.html.
    let mut files = player_package_files(input.player_files, standard, course)?;

    // 2. course.json. Templates, feedback layouts and (outside a review copy)
    // review comments are authoring-only and never published. It is added after the
    // media, which may rename files. External LRS settings are kept only for SCORM 1.2,
    // SCORM 2004, and Web when enabled and valid (with activity_id_base filled in if empty),
    // and stripped otherwise (a review copy goes to reviewers, so it never
    // carries an LRS endpoint or key either).
    let course_json = prepare_published_course_json(
        input.course,
        course,
        input_course_json,
        standard,
        for_review,
    );

    // 3. Collect media references from base objects and layer objects, and from
    // masters, which draw under every slide that names them. Template media is
    // not collected: a template is not played.
    let mut object_refs: Vec<(&str, &str)> = Vec::new();
    let mut bg_audio_refs: Vec<(&str, &str)> = Vec::new();
    let mut font_refs: Vec<(&str, &str)> = Vec::new();
    let mut logo_refs: Vec<(&str, &str)> = Vec::new();
    let mut resource_refs: Vec<(&str, &str)> = Vec::new();
    let mut web_folders: HashSet<String> = HashSet::new();
    let mut web_entries: HashMap<String, String> = HashMap::new();
    let mut non_fonts = HashSet::new();
    let mut plain_usage: HashMap<&str, transcode::Usage> = HashMap::new();
    // Every audio/video object and every reference to a media path, so the
    // clips with removed parts can each be rendered into their own file
    // while a path something else still needs keeps its original file.
    let mut clip_uses_raw: Vec<ClipUseRaw<'_>> = Vec::new();
    let mut ref_clips: HashMap<&str, Vec<Option<ClipKey>>> = HashMap::new();
    let language_captions = languages::LanguageCaptions::new(course);

    visit_course_media(course, MediaScope::Publishable, &mut |r| {
        if matches!(
            r.owner,
            MediaOwner::Object {
                container: SlideContainer::Master,
                layer: Some(_),
                ..
            }
        ) {
            return;
        }
        if r.role == MediaRole::WebFolder {
            let folder = r.src.to_owned();
            web_entries
                .entry(folder.clone())
                .or_insert_with(|| format!("{}/{}", r.src, r.web_entry.unwrap_or("")));
            web_folders.insert(folder);
            return;
        }
        if r.src.is_empty()
            && matches!(
                r.role,
                MediaRole::VideoPoster
                    | MediaRole::PictureFill
                    | MediaRole::StateImage
                    | MediaRole::StateExtraImage
            )
        {
            return;
        }
        if !matches!(r.owner, MediaOwner::Font { .. }) {
            non_fonts.insert(r.src);
        }
        // Classify this reference: it belongs to a clip object when its
        // owner is an audio or video object (its own file, poster and
        // captions hold distinct roles, only the first is the clip).
        let clip_key = match (&r.owner, r.role) {
            (
                MediaOwner::Object {
                    slide: Some(slide),
                    layer,
                    object,
                    ..
                },
                MediaRole::Audio | MediaRole::Video | MediaRole::Caption,
            ) if matches!(
                object.kind,
                coursecraft_course::ObjectKind::Audio { .. }
                    | coursecraft_course::ObjectKind::Video { .. }
            ) && !object.is_placeholder() =>
            {
                Some(ClipKey {
                    slide_id: slide.id.clone(),
                    layer_id: layer.map(|l| l.id.clone()),
                    object_id: object.id.clone(),
                })
            }
            (MediaOwner::Language { language, slot }, MediaRole::Caption) => {
                language_captions.clip(language, slot).cloned()
            }
            _ => None,
        };
        ref_clips.entry(r.src).or_default().push(clip_key.clone());
        let mut is_clip_use = false;
        if matches!(r.role, MediaRole::Audio | MediaRole::Video)
            && let (
                Some(key),
                MediaOwner::Object {
                    container,
                    slide,
                    object,
                    ..
                },
            ) = (&clip_key, &r.owner)
        {
            let (trim, cuts) = match &object.kind {
                coursecraft_course::ObjectKind::Audio { trim, cuts, .. }
                | coursecraft_course::ObjectKind::Video { trim, cuts, .. } => (*trim, cuts.clone()),
                _ => (None, Vec::new()),
            };
            clip_uses_raw.push(ClipUseRaw {
                key: key.clone(),
                src: r.src,
                role: r.role,
                owner: r.owner,
                trim,
                cuts,
                captions: object
                    .kind
                    .caption_files()
                    .map(str::to_owned)
                    .chain(language_captions.files(key).iter().cloned())
                    .collect(),
                label: transcode::slide_label_for(*container, *slide, object),
            });
            is_clip_use = true;
        }
        if !is_clip_use {
            plain_usage.entry(r.src).or_default().add(r.role, &r.owner);
        }
        match r.owner {
            MediaOwner::Object { object, .. } => object_refs.push((object.id.as_str(), r.src)),
            MediaOwner::SlideBackground { slide, .. } => {
                object_refs.push((slide.id.as_str(), r.src));
            }
            MediaOwner::SlideCursor { slide, .. } | MediaOwner::ChoicePicture { slide, .. } => {
                object_refs.push((slide.id.as_str(), r.src));
            }
            MediaOwner::BackgroundAudio => bg_audio_refs.push((BACKGROUND_AUDIO_ID, r.src)),
            MediaOwner::Font { .. } => font_refs.push(("font", r.src)),
            MediaOwner::PlayerLogo => logo_refs.push(("player-logo", r.src)),
            MediaOwner::PlayerCover => logo_refs.push(("player-cover", r.src)),
            MediaOwner::PlayerBackdrop => logo_refs.push(("player-backdrop", r.src)),
            MediaOwner::Resource { id, .. } => resource_refs.push((id, r.src)),
            MediaOwner::Language { slot, .. } => object_refs.push((slot, r.src)),
            MediaOwner::DefaultShape => {}
        }
    });

    // An open font's licence (`fonts/<dir>/OFL.txt`) travels with its faces.
    let licence_srcs = font_licences(course, media);

    // Remote http:// and https:// sources are not packaged.
    let refs: Vec<(&str, &str)> = object_refs
        .into_iter()
        .chain(bg_audio_refs)
        .chain(font_refs)
        .chain(licence_srcs.iter().map(|src| ("font", src.as_str())))
        .chain(logo_refs)
        .chain(resource_refs)
        .filter(|(_, src)| !(src.starts_with("http://") || src.starts_with("https://")))
        .collect();
    let unique_total = refs
        .iter()
        .map(|(_, src)| *src)
        .collect::<HashSet<_>>()
        .len();
    let mut seen_sources = HashSet::new();
    let mut entries: Vec<MediaEntry<'_>> = Vec::new();
    for (object_id, src) in refs {
        if !is_safe_relative_path(src) {
            return Err(PublishError::UnsafePath {
                object: object_id.to_string(),
                src: src.to_string(),
            });
        }
        if !seen_sources.insert(src) {
            continue;
        }
        tracker.check()?;
        tracker.report(
            PublishPhase::Collecting,
            entries.len(),
            unique_total,
            Some(src),
            0.0,
        );
        let bytes = media(src).ok_or_else(|| PublishError::MissingMedia {
            object: object_id.to_string(),
            src: src.to_string(),
        })?;
        entries.push(MediaEntry { src, bytes });
    }

    // 3a. Re-encode player media at the output quality. A changed format gets a new name; a
    // file that is also a Resource keeps its original bytes at its path for the download.
    let quality = course
        .editor
        .last_publish
        .as_ref()
        .map(coursecraft_course::PublishSettings::effective_output)
        .unwrap_or_default();
    let slide_long_side = course.slide_size.w.max(course.slide_size.h);
    // A file inside a web folder belongs to that web object and always ships as it is.
    let web_prefixes: Vec<String> = web_folders
        .iter()
        .map(|w| format!("media/{}/", w.to_ascii_lowercase()))
        .collect();
    let in_web_folder = |src: &str| {
        let path = format!("media/{src}").to_ascii_lowercase();
        web_prefixes.iter().any(|w| path.starts_with(w.as_str()))
    };
    // Resolve every clip object's kept parts from the one time map over
    // its file's declared length. A clip inside a web folder or with a
    // remote source is not packaged as a file of its own and keeps the
    // behaviour it had: it ships as it is.
    let bytes_by_src: HashMap<&str, Arc<[u8]>> = entries
        .iter()
        .map(|e| (e.src, Arc::clone(&e.bytes)))
        .collect();
    let entry_srcs: Vec<&str> = entries.iter().map(|e| e.src).collect();
    let ResolvedClips {
        uses_by_key,
        variants_by_src,
        caption_variants_by_src,
        plain_needed_by_src,
    } = resolve_clip_uses(
        &clip_uses_raw,
        &bytes_by_src,
        &entry_srcs,
        &ref_clips,
        &quality,
        &in_web_folder,
    )?;
    // Only non-cut clip references contribute player roles and per-object
    // quality overrides to `plain_usage`, so a cut clip never forces a
    // plain transcode for a shared Resource or pollutes a plain clip's quality.
    for raw in &clip_uses_raw {
        if !uses_by_key.get(&raw.key).is_some_and(|u| u.has_cuts) {
            plain_usage
                .entry(raw.src)
                .or_default()
                .add(raw.role, &raw.owner);
        }
    }
    let role_of = |src: &str| {
        if in_web_folder(src) {
            return None;
        }
        plain_usage
            .get(src)
            .and_then(|u| u.transcode_role(&quality))
    };
    let any_splits = course_has_splits(course);
    let plain_needed_for = |src: &str| plain_needed_by_src.get(src).copied().unwrap_or(true);
    let work_bytes: f64 = entries
        .iter()
        .map(|e| {
            let plain_jobs = f64::from(plain_needed_for(e.src) && role_of(e.src).is_some());
            let variant_jobs = variants_by_src.get(e.src).map_or(0.0, |v| v.len() as f64);
            e.bytes.len() as f64 * (plain_jobs + variant_jobs)
        })
        .sum();
    if zip_follows {
        let zip_bytes: f64 = entries
            .iter()
            .map(|e| e.bytes.len() as f64)
            .chain(files.iter().map(|f| f.bytes.len() as f64))
            .sum::<f64>()
            * ZIP_WEIGHT;
        tracker.set_span(0.0, transcode_share(work_bytes, zip_bytes));
    }
    // Package paths in use, lower case: LMS file servers may ignore case.
    let mut taken: HashSet<String> = files
        .iter()
        .map(|f| f.path.to_ascii_lowercase())
        .chain(
            entries
                .iter()
                .map(|e| format!("media/{}", e.src).to_ascii_lowercase()),
        )
        .collect();
    // Only replace dedicated font media. Preserve shared downloads and aliases.
    let svg_media: Vec<_> = entries
        .iter()
        .filter(|e| is_svg_path(e.src))
        .map(|e| (e.src.to_owned(), e.bytes.clone()))
        .collect();
    let svg_fonts = collect_svg_font_lists_with_media(course, &svg_media);
    let caption_media: Vec<_> = entries
        .iter()
        .filter(|e| {
            e.src
                .trim()
                .rsplit('.')
                .next()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("vtt"))
        })
        .map(|e| (e.src.to_owned(), e.bytes.clone()))
        .collect();
    let all_texts = if course.fonts.is_empty() {
        Cow::Borrowed(course)
    } else {
        languages::all_texts(course)
    };
    for entry in &mut entries {
        let mut faces = course.fonts.iter().filter(|face| face.src == entry.src);
        if let Some(face) = faces.next()
            && !face.fallback
            && faces.next().is_none()
            && !in_web_folder(entry.src)
            && !non_fonts.contains(entry.src)
            && let Ok(Some(subset)) = author_subset(
                &all_texts,
                &face.family,
                &entry.bytes,
                &svg_fonts,
                &caption_media,
            )
            && subset.len() < entry.bytes.len()
        {
            entry.bytes = subset.into();
        }
    }
    let mut renamed: HashMap<String, String> = HashMap::new();
    let default_transcoder = DefaultTranscoder;
    let transcoder: &dyn MediaTranscoder = input.transcoder.unwrap_or(&default_transcoder);
    let never = || false;
    let cancel: &dyn Fn() -> bool = tracker.cancel_fn().unwrap_or(&never);
    let total = entries.len();
    let mut done_bytes = 0.0f64;
    let mut variant_name_by_key: HashMap<ClipKey, String> = HashMap::new();
    let mut variant_end_by_key: HashMap<ClipKey, u64> = HashMap::new();
    let mut caption_name_by_variant: CaptionNames = HashMap::new();
    for (index, entry) in entries.into_iter().enumerate() {
        tracker.check()?;
        let variants: &[ClipVariant] = variants_by_src.get(entry.src).map_or(&[], Vec::as_slice);
        let caption_variants = caption_variants_by_src.get(entry.src).map(|v| v.as_slice());
        let item_quality = plain_usage
            .get(entry.src)
            .map_or(quality, |u| u.effective_quality(&quality));
        let resource = plain_usage.get(entry.src).is_some_and(|u| u.resource);
        let role = role_of(entry.src);
        let plain_needed = plain_needed_for(entry.src);
        done_bytes = push_media_entry(
            entry,
            index,
            total,
            role,
            plain_needed,
            variants,
            caption_variants,
            transcoder,
            cancel,
            tracker,
            work_bytes,
            done_bytes,
            slide_long_side,
            item_quality,
            resource,
            &mut taken,
            &web_prefixes,
            &mut files,
            &mut renamed,
            &mut variant_name_by_key,
            &mut variant_end_by_key,
            &mut caption_name_by_variant,
        )?;
    }

    let needs_clip_rewrite = !variant_name_by_key.is_empty()
        || !caption_name_by_variant.is_empty()
        || any_splits
        || uses_by_key.values().any(|u| u.strip_cuts);
    let course_json = if needs_clip_rewrite {
        let rewritten = rewrite_published_clips(
            &course_json,
            &uses_by_key,
            &variant_name_by_key,
            &variant_end_by_key,
            &caption_name_by_variant,
            &renamed,
        )?;
        if renamed.is_empty() {
            rewritten
        } else {
            rewrite_media_srcs(&rewritten, &renamed)?
        }
    } else if renamed.is_empty() {
        course_json
    } else {
        rewrite_media_srcs(&course_json, &renamed)?
    };
    files.push(PackageFile {
        path: "course.json".to_string(),
        bytes: Arc::from(course_json.into_bytes()),
    });

    // 3b. Web object folders: every file ships under media/<path>/ and keeps
    // its relative path, so the iframe can load `media/web/<name>/<entry>`.
    let single_pdf = add_web_folders(web_folders, &web_entries, &mut files, web_folder)?;
    if let Some(file) = files.iter_mut().find(|f| f.path == "course.json") {
        let marked = mark_single_file_web_objects(
            std::str::from_utf8(&file.bytes).unwrap_or_default(),
            &single_pdf,
        );
        if !marked.is_empty() {
            file.bytes = Arc::from(marked.into_bytes());
        }
    }

    // 4. State the standard for the player. SCORM 1.2 stays marker-free so its
    // packages are unchanged; a missing file means 1.2.
    match standard {
        PackageStandard::Scorm(Standard::Scorm12) => {}
        PackageStandard::Scorm(Standard::Scorm2004) => {
            files.push(PackageFile {
                path: PACKAGE_MARKER.to_string(),
                bytes: Arc::from(b"{\"standard\":\"scorm2004\"}".as_slice()),
            });
        }
        PackageStandard::Xapi(flavor) => {
            let marker = format!("{{\"standard\":\"{}\"}}", flavor.as_id());
            files.push(PackageFile {
                path: PACKAGE_MARKER.to_string(),
                bytes: Arc::from(marker.into_bytes()),
            });
            let (move_on_str, mastery_score) = course.cmi5_move_on_and_mastery();
            let move_on = match move_on_str {
                "Completed" => MoveOn::Completed,
                "Passed" => MoveOn::Passed,
                "CompletedOrPassed" => MoveOn::CompletedOrPassed,
                "CompletedAndPassed" => MoveOn::CompletedAndPassed,
                _ => MoveOn::Auto,
            };
            let spec = PackageSpec {
                course_id: course.id.clone(),
                title: course.title.clone(),
                mastery_score,
                move_on,
                language: course.language.clone(),
            };
            let (path, xml) = match flavor {
                Flavor::Cmi5 => ("cmi5.xml", cmi5_xml(&spec)),
                Flavor::Xapi => ("tincan.xml", tincan_xml(&spec)),
            };
            files.push(PackageFile {
                path: path.to_string(),
                bytes: Arc::from(xml.into_bytes()),
            });
        }
        PackageStandard::Lti => {
            files.push(PackageFile {
                path: PACKAGE_MARKER.to_string(),
                bytes: Arc::from(b"{\"standard\":\"lti\"}".as_slice()),
            });
        }
        // A review copy and a cartridge are built above and never get here.
        PackageStandard::Review | PackageStandard::Cartridge | PackageStandard::Web => {
            files.push(PackageFile {
                path: PACKAGE_MARKER.to_string(),
                bytes: Arc::from(b"{\"standard\":\"web\"}".as_slice()),
            });
        }
    }

    // 4b. The offline worker lists the files above, and is itself listed below.
    if offline::wanted(course, standard, for_review) {
        offline::add(course, standard, &mut files)?;
    }

    // 5. Generate imsmanifest.xml with the full file list, sorted. xAPI
    // packages carry no imsmanifest.
    if let PackageStandard::Scorm(scorm_standard) = standard {
        let mut manifest_files: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        manifest_files.sort();
        manifest_files.dedup();

        let mastery_score = scorm_mastery_score(course, scorm_standard);

        let spec = coursecraft_scorm::ManifestSpec {
            identifier: format!("coursecraft.{}", course.id),
            title: course.title.clone(),
            launch: "index.html".to_string(),
            files: manifest_files,
            mastery_score,
        };

        let manifest_xml = match scorm_standard {
            Standard::Scorm12 => coursecraft_scorm::manifest_scorm12(&spec)?,
            Standard::Scorm2004 => coursecraft_scorm::manifest_scorm2004(&spec)?,
        };
        files.push(PackageFile {
            path: "imsmanifest.xml".to_string(),
            bytes: Arc::from(manifest_xml.into_bytes()),
        });
    }

    // 6. Return the files sorted by path with no duplicates.
    files.sort_by(|a, b| a.path.cmp(&b.path));

    for window in files.windows(2) {
        if let (Some(first), Some(second)) = (window.first(), window.get(1))
            && first.path == second.path
        {
            return Err(PublishError::DuplicateFile(first.path.clone()));
        }
    }

    Ok(files)
}

/// `course` as a package plays it: without unused masters and layouts
/// ([`Course::without_unused_masters`]), and without the font faces only they
/// needed. Borrowed, and so published byte for byte as before, when every master
/// is used.
fn published_view<'c>(
    course: &'c Course,
    for_review: bool,
    media: &dyn Fn(&str) -> Option<Arc<[u8]>>,
) -> Cow<'c, Course> {
    // A review copy also keeps a master that a comment is pinned on.
    let commented: Vec<&str> = course
        .comments
        .iter()
        .filter(|_| for_review)
        .map(|c| c.slide_id.as_str())
        .collect();
    let Cow::Owned(mut view) = course.without_unused_masters(&commented) else {
        return Cow::Borrowed(course);
    };
    if !view.fonts.is_empty() {
        let before = used_families(course, media);
        let after = used_families(&view, media);
        // A second check, in case a use is not one the font walk knows: a family
        // the published course still names anywhere keeps its faces.
        let mut rest = view.clone();
        rest.fonts.clear();
        rest.templates.clear();
        rest.feedback_layouts = None;
        rest.drop_components();
        rest.comments.clear();
        if let Ok(json) = rest.to_json_compact() {
            let json = json.to_lowercase();
            view.fonts.retain(|face| {
                let family = face.family.trim().to_lowercase();
                face.fallback
                    || !before.contains(&family)
                    || after.contains(&family)
                    || json.contains(&family)
            });
        }
    }
    Cow::Owned(view)
}

/// The font families, lower case, that text and SVG pictures in `course` use.
fn used_families(course: &Course, media: &dyn Fn(&str) -> Option<Arc<[u8]>>) -> HashSet<String> {
    let mut svg: Vec<(String, Arc<[u8]>)> = Vec::new();
    visit_course_media(course, MediaScope::Publishable, &mut |r| {
        let src = r.src.trim();
        if is_svg_path(src)
            && is_safe_relative_path(src)
            && let Some(bytes) = media(src)
        {
            svg.push((src.to_owned(), bytes));
        }
    });
    collect_used_font_weights_with_media(course, &svg)
        .into_iter()
        .map(|(family, _, _)| family.trim().to_lowercase())
        .collect()
}

fn supports_external_lrs(standard: PackageStandard) -> bool {
    matches!(
        standard,
        PackageStandard::Scorm(Standard::Scorm12 | Standard::Scorm2004) | PackageStandard::Web
    )
}

/// Returns a warning message when `standard` supports an external LRS and the
/// course has external LRS reporting enabled with an invalid configuration.
#[must_use]
pub fn publish_lrs_warning(course: &Course, standard: PackageStandard) -> Option<String> {
    if !supports_external_lrs(standard) {
        return None;
    }
    let lrs = course
        .editor
        .last_publish
        .as_ref()
        .and_then(|p| p.external_lrs.as_ref())?;
    if !lrs.enabled {
        return None;
    }
    let reason = lrs.validation_problem()?;
    Some(format!(
        "External LRS reporting will be skipped because {reason}."
    ))
}

fn prepare_published_course_json(
    authored: &Course,
    course: &Course,
    input_course_json: &str,
    standard: PackageStandard,
    for_review: bool,
) -> String {
    // Unused masters, and translations no learner sees, were left out, so the
    // course as written is stale.
    let pruned = course.masters.len() < authored.masters.len() || !authored.languages.is_empty();
    // A review copy keeps its comments (earlier rounds show) but still loses
    // any external LRS settings: reviewers must never receive an endpoint key.
    let keep_lrs = !for_review && supports_external_lrs(standard);
    let needs_lrs_change = course
        .editor
        .last_publish
        .as_ref()
        .and_then(|p| p.external_lrs.as_ref())
        .is_some_and(|lrs| {
            !keep_lrs
                || !lrs.is_active_and_valid()
                || lrs.endpoint.trim() != lrs.endpoint
                || lrs.key.trim() != lrs.key
                || lrs.activity_id_base.trim() != lrs.activity_id_base
                || lrs.activity_id_base.trim().is_empty()
        });
    if !pruned
        && course.templates.is_empty()
        && course.feedback_layouts.is_none()
        && !course.has_component_data()
        && !course.has_narrations()
        && (for_review || course.comments.is_empty())
        && !needs_lrs_change
    {
        return input_course_json.to_owned();
    }
    let mut published = course.clone();
    published.templates.clear();
    published.feedback_layouts = None;
    published.drop_components();
    published.drop_narrations();
    // Review comments are authoring-only and never travel in a package. A
    // review copy is the one exception: it carries them so earlier rounds show.
    if !for_review {
        published.comments.clear();
    }
    if let Some(lp) = published.editor.last_publish.as_mut()
        && let Some(lrs) = lp.external_lrs.as_mut()
    {
        if keep_lrs && lrs.is_active_and_valid() {
            lrs.endpoint = lrs.endpoint.trim().to_owned();
            lrs.key = lrs.key.trim().to_owned();
            let trimmed_base = lrs.activity_id_base.trim();
            lrs.activity_id_base = if trimmed_base.is_empty() {
                activity_id_for(&published.id)
            } else {
                trimmed_base.to_owned()
            };
        } else {
            lp.external_lrs = None;
        }
    }
    published
        .to_json_compact()
        .unwrap_or_else(|_| input_course_json.to_owned())
}

/// A free media path for `src` re-encoded as `ext`: not a package path in `taken` (lower case,
/// with `media/`) and not inside a web folder. The package path is added to `taken`. `None`
/// when no free name is found within a bounded number of tries.
fn new_media_name(
    src: &str,
    ext: &str,
    taken: &mut HashSet<String>,
    web_prefixes: &[String],
) -> Option<String> {
    transcode::unique_name(src, ext, |candidate| {
        let path = format!("media/{candidate}").to_ascii_lowercase();
        !web_prefixes.iter().any(|w| path.starts_with(w.as_str())) && taken.insert(path)
    })
}

/// Pack package files into a deterministic SCORM 1.2 zip archive.
///
/// Text is deflated; pictures, video, audio and fonts, which are already
/// compressed, are stored (see [`coursecraft_format::is_precompressed`]).
/// Uses a fixed timestamp of 1980-01-01 00:00:00 for reproducible,
/// byte-identical output.
///
/// # Errors
/// Returns [`PublishError`] if writing or compressing any file fails.
pub fn zip_package(files: &[PackageFile]) -> Result<Vec<u8>, PublishError> {
    let capacity = files
        .iter()
        .map(|f| f.bytes.len().saturating_add(128))
        .fold(1 << 16, usize::saturating_add);
    let mut out = Vec::with_capacity(capacity);
    zip_package_to(files, std::io::Cursor::new(&mut out))?;
    Ok(out)
}

/// Pack package files into a zip written straight to `out` (a file, say), so
/// a large package is never held in memory a second time. Same bytes as
/// [`zip_package`].
///
/// # Errors
/// Returns [`PublishError`] if writing or compressing any file fails.
pub fn zip_package_to<W: std::io::Write + std::io::Seek>(
    files: &[PackageFile],
    out: W,
) -> Result<(), PublishError> {
    let mut writer = zip::ZipWriter::new(out);
    for file in files {
        writer.start_file(&file.path, coursecraft_format::zip_options_for(&file.path))?;
        writer.write_all(&file.bytes)?;
    }
    writer.finish()?;
    Ok(())
}

/// [`zip_package_to`] with progress ([`PublishPhase::Writing`], then [`PublishPhase::Done`];
/// `fraction` by bytes) and a cancel flag polled between files. Same bytes as
/// [`zip_package`].
///
/// # Errors
/// Returns [`PublishError`] if writing or compressing any file fails, or
/// [`PublishError::Cancelled`].
pub fn zip_package_to_with_progress<W: std::io::Write + std::io::Seek>(
    files: &[PackageFile],
    out: W,
    progress: &dyn Fn(&PublishProgress),
    cancel: &dyn Fn() -> bool,
) -> Result<(), PublishError> {
    let tracker = Tracker::new(Some(progress), Some(cancel));
    zip_with_tracker(files, out, &tracker)?;
    tracker.report(PublishPhase::Done, files.len(), files.len(), None, 1.0);
    Ok(())
}

fn zip_with_tracker<W: std::io::Write + std::io::Seek>(
    files: &[PackageFile],
    out: W,
    tracker: &Tracker<'_>,
) -> Result<(), PublishError> {
    let total_bytes: f64 = files.iter().map(|f| f.bytes.len() as f64).sum();
    let local = |done: f64| {
        if total_bytes > 0.0 {
            done / total_bytes
        } else {
            1.0
        }
    };
    let mut done = 0.0f64;
    let mut writer = zip::ZipWriter::new(out);
    for (index, file) in files.iter().enumerate() {
        tracker.check()?;
        tracker.report(
            PublishPhase::Writing,
            index,
            files.len(),
            Some(&file.path),
            local(done),
        );
        writer.start_file(&file.path, coursecraft_format::zip_options_for(&file.path))?;
        writer.write_all(&file.bytes)?;
        done += file.bytes.len() as f64;
    }
    tracker.check()?;
    writer.finish()?;
    tracker.report(
        PublishPhase::Writing,
        files.len(),
        files.len(),
        None,
        local(done),
    );
    Ok(())
}

/// Progress or completion from [`PackageZipper::step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZipStep {
    /// More bytes remain to be written.
    InProgress { bytes_done: u64, bytes_total: u64 },
    /// Archive finished; contains the complete zip bytes.
    Done(Vec<u8>),
}

/// Incremental zero-copy zip writer that writes a bounded number of input bytes
/// per [`step`](Self::step) call so callers on single-threaded targets (such as
/// the web editor) can yield between animation frames without copying media or
/// player bytes.
///
/// Produces bytes identical to [`zip_package`].
pub struct PackageZipper {
    files: Vec<PackageFile>,
    writer: Option<zip::ZipWriter<std::io::Cursor<Vec<u8>>>>,
    file_index: usize,
    file_offset: usize,
    bytes_done: u64,
    bytes_total: u64,
}

impl PackageZipper {
    /// Start zipping `files` incrementally.
    #[must_use]
    pub fn new(files: Vec<PackageFile>) -> Self {
        let capacity = files
            .iter()
            .map(|f| f.bytes.len().saturating_add(128))
            .fold(1 << 16, usize::saturating_add);
        let bytes_total = files.iter().map(|f| f.bytes.len() as u64).sum();
        let writer = Some(zip::ZipWriter::new(std::io::Cursor::new(
            Vec::with_capacity(capacity),
        )));
        Self {
            files,
            writer,
            file_index: 0,
            file_offset: 0,
            bytes_done: 0,
            bytes_total,
        }
    }

    /// Write up to `max_bytes` of input file data (at least 1 byte) and return
    /// either [`ZipStep::InProgress`] or [`ZipStep::Done`].
    ///
    /// # Errors
    /// Returns [`PublishError::Zip`] if writing, compressing, or finishing fails,
    /// or if called again after [`ZipStep::Done`].
    pub fn step(&mut self, max_bytes: usize) -> Result<ZipStep, PublishError> {
        let mut budget = max_bytes.max(1);
        let Some(writer) = self.writer.as_mut() else {
            return Err(PublishError::Zip("zipper already finished".to_string()));
        };

        while self.file_index < self.files.len() && budget > 0 {
            let Some(file) = self.files.get(self.file_index) else {
                break;
            };
            let path = file.path.as_str();
            let bytes = file.bytes.as_ref();
            if self.file_offset == 0 {
                writer.start_file(path, coursecraft_format::zip_options_for(path))?;
            }
            if bytes.is_empty() {
                self.file_index += 1;
                self.file_offset = 0;
                continue;
            }
            if !coursecraft_format::is_precompressed(path) {
                // DeflateEncoder's block boundaries depend on input slice size,
                // so deflated entries are written whole to stay byte-identical
                // to `zip_package`.
                writer.write_all(bytes)?;
                self.bytes_done = self.bytes_done.saturating_add(bytes.len() as u64);
                budget = budget.saturating_sub(bytes.len());
                self.file_index += 1;
                self.file_offset = 0;
                continue;
            }
            let remaining = bytes.len().saturating_sub(self.file_offset);
            let take = remaining.min(budget);
            let end = self.file_offset.saturating_add(take);
            if let Some(chunk) = bytes.get(self.file_offset..end) {
                writer.write_all(chunk)?;
            }
            self.file_offset = end;
            self.bytes_done = self.bytes_done.saturating_add(take as u64);
            budget = budget.saturating_sub(take);
            if self.file_offset >= bytes.len() {
                self.file_index += 1;
                self.file_offset = 0;
            }
        }

        if self.file_index >= self.files.len() {
            let Some(writer) = self.writer.take() else {
                return Err(PublishError::Zip("zipper already finished".to_string()));
            };
            let cursor = writer.finish()?;
            return Ok(ZipStep::Done(cursor.into_inner()));
        }

        Ok(ZipStep::InProgress {
            bytes_done: self.bytes_done,
            bytes_total: self.bytes_total,
        })
    }
}

/// Outcome of looking up an installed font face for auto-embedding at publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishFontLookup {
    /// Embeddable font bytes (already validated).
    Found {
        style: FontStyle,
        /// The face's weight `100..=900`; `None` means the style's (400 or 700).
        weight: Option<u16>,
        bytes: Vec<u8>,
        extension: &'static str,
    },
    /// Installed on this computer, but its OS/2 `fsType` restricts embedding.
    Restricted,
    /// Installed on this computer, but could not be read.
    Unreadable,
    /// Not installed on this computer.
    Missing,
}

/// One installed face found because it covers a character no bundled or
/// course font draws (M104 s5). Bytes are shared so probing many characters
/// of one large face does not copy it per character.
#[derive(Debug, Clone, PartialEq)]
pub struct PublishCoveringFont {
    /// The installed family the face belongs to.
    pub family: String,
    pub style: FontStyle,
    /// The face's weight (`100..=900`); `None` means the style's (400 or 700).
    pub weight: Option<u16>,
    pub bytes: Arc<[u8]>,
    /// File extension of the whole face (`ttf`, `otf`, `ttc`, `otc`).
    pub extension: &'static str,
    /// The face's index in its file, for collections.
    pub face_index: u32,
}

/// Outcome of looking up an installed covering face for one character.
#[derive(Debug, Clone, PartialEq)]
pub enum PublishCoveringLookup {
    /// Embeddable covering face bytes (already validated).
    Found(PublishCoveringFont),
    /// Covering face exists, but its OS/2 `fsType` restricts embedding.
    Restricted {
        /// The restricted face's family.
        family: String,
    },
    /// Covering face exists, but could not be read.
    Unreadable {
        /// The unreadable face's family.
        family: String,
    },
    /// No installed face covers the character.
    Missing,
}

/// Optional provider of installed fonts for auto-embedding at publish.
pub trait PublishFontProvider {
    fn lookup_font(&self, family: &str, style: FontStyle) -> PublishFontLookup;

    /// The installed face of `family` closest to `weight` (`100..=900`). Defaults
    /// to the regular or bold face.
    fn lookup_font_weighted(&self, family: &str, weight: u16, italic: bool) -> PublishFontLookup {
        self.lookup_font(family, font_style_for(weight >= 600, italic))
    }

    /// An installed face covering `ch`, preferring script fonts for its
    /// script. Providers without coverage lookup keep the default (`Missing`),
    /// and publish then embeds no fallback faces for the course.
    fn lookup_covering(&self, _ch: char, _prefer: Option<&str>) -> PublishCoveringLookup {
        PublishCoveringLookup::Missing
    }

    /// Like [`Self::lookup_covering`], for text drawn at `weight`
    /// (`100..=900`), upright or italic as asked, so bold text embeds a
    /// bold covering face when one covers. The default asks at weight 400.
    fn lookup_covering_weighted(
        &self,
        ch: char,
        prefer: Option<&str>,
        _weight: u16,
        _italic: bool,
    ) -> PublishCoveringLookup {
        self.lookup_covering(ch, prefer)
    }

    /// One installed face covering every character in `chars`, so a run of
    /// text embeds as a single face instead of a patchwork (M104 s10). The
    /// default asks [`Self::lookup_covering`] per character and accepts the
    /// answer only when every character gets the same face; anything else
    /// is `Missing`, and publish then groups the characters one by one.
    fn lookup_covering_all(&self, chars: &[char], prefer: Option<&str>) -> PublishCoveringLookup {
        let mut found_face: Option<PublishCoveringFont> = None;
        for &ch in chars {
            if ch.is_whitespace() || ch.is_control() {
                continue;
            }
            let PublishCoveringLookup::Found(face) = self.lookup_covering(ch, prefer) else {
                return PublishCoveringLookup::Missing;
            };
            match &found_face {
                None => found_face = Some(face),
                Some(current) => {
                    if current.family != face.family
                        || current.face_index != face.face_index
                        || current.style != face.style
                        || current.weight != face.weight
                        || (!Arc::ptr_eq(&current.bytes, &face.bytes)
                            && current.bytes != face.bytes)
                    {
                        return PublishCoveringLookup::Missing;
                    }
                }
            }
        }
        found_face.map_or(PublishCoveringLookup::Missing, PublishCoveringLookup::Found)
    }

    /// Like [`Self::lookup_covering_all`], at the asked weight and slant.
    /// The default asks [`Self::lookup_covering_weighted`] per character.
    fn lookup_covering_all_weighted(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> PublishCoveringLookup {
        if weight == 400 && !italic {
            return self.lookup_covering_all(chars, prefer);
        }
        let mut found_face: Option<PublishCoveringFont> = None;
        for &ch in chars {
            if ch.is_whitespace() || ch.is_control() {
                continue;
            }
            let PublishCoveringLookup::Found(face) =
                self.lookup_covering_weighted(ch, prefer, weight, italic)
            else {
                return PublishCoveringLookup::Missing;
            };
            match &found_face {
                None => found_face = Some(face),
                Some(current) => {
                    if current.family != face.family
                        || current.face_index != face.face_index
                        || current.style != face.style
                        || current.weight != face.weight
                        || (!Arc::ptr_eq(&current.bytes, &face.bytes)
                            && current.bytes != face.bytes)
                    {
                        return PublishCoveringLookup::Missing;
                    }
                }
            }
        }
        found_face.map_or(PublishCoveringLookup::Missing, PublishCoveringLookup::Found)
    }

    /// Like [`Self::lookup_covering_all_weighted`], also preferring the
    /// regional CJK face implied by `lang` (for example `zh-Hans`, `zh-Hant`,
    /// `zh-HK`, `ja`, or `ko`) when known.
    fn lookup_covering_all_weighted_for_lang(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        _lang: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> PublishCoveringLookup {
        self.lookup_covering_all_weighted(chars, prefer, weight, italic)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FontWarning {
    #[error("Learners without {0} will see Inter.")]
    Missing(String),
    #[error("{0} is embedded whole to preserve text shaping.")]
    Shaping(String),
    #[error("{0} is embedded whole because its licence prohibits subsetting.")]
    NoSubsetting(String),
    #[error("{0} is embedded whole because subsetting failed.")]
    SubsetFailed(String),
    #[error(
        "no bundled font can draw U+{code:04X} ({ch}); it shows as an empty box unless the font is embedded"
    )]
    Uncovered { code: u32, ch: char },
    /// The built-in player labels are published in English, by the tag of the
    /// language they would be in.
    #[error(
        "no available font can draw all of the player's own labels in {0}, so the player's labels are published in English. Add a font for that language to the course, or type the labels in Player > Text labels"
    )]
    UncoveredLabels(String),
    #[error("Font licences are your responsibility.")]
    Licences,
}

/// Result of auto-embedding installed fonts used by a course before packaging.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoEmbedResult {
    pub course: Course,
    pub embedded_files: Vec<(FontFace, Vec<u8>)>,
    pub embedded_families: Vec<String>,
    /// Fallback faces (subsets, or whole faces where subsetting would break
    /// shaping) registered in `course.fonts` with `fallback: true`. Kept
    /// apart from `embedded_files` so they ship in the package but are never
    /// offered as fonts to save back into the author's project.
    pub fallback_files: Vec<(FontFace, Vec<u8>)>,
    pub warning_details: Vec<FontWarning>,
    pub warnings: Vec<String>,
}

fn font_style_for(bold: bool, italic: bool) -> FontStyle {
    match (bold, italic) {
        (false, false) => FontStyle::Regular,
        (true, false) => FontStyle::Bold,
        (false, true) => FontStyle::Italic,
        (true, true) => FontStyle::BoldItalic,
    }
}

/// Collect every non-Inter `(family, style)` face used by text in `course`
/// (excluding authoring-only templates and feedback layouts, which are not
/// published). Weights of 600 and up count as bold.
#[must_use]
pub fn collect_used_font_faces(course: &Course) -> Vec<(String, FontStyle)> {
    let mut out: Vec<(String, FontStyle)> = Vec::new();
    for (family, weight, italic) in collect_used_font_weights(course) {
        let style = font_style_for(weight >= 600, italic);
        if !out
            .iter()
            .any(|(f, s)| f.eq_ignore_ascii_case(&family) && *s == style)
        {
            out.push((family, style));
        }
    }
    out
}

/// Collect every non-Inter `(family, weight, italic)` face used by text in
/// `course` (excluding authoring-only templates and feedback layouts, which
/// are not published).
#[must_use]
pub fn collect_used_font_weights(course: &Course) -> Vec<(String, u16, bool)> {
    coursecraft_course::used_font_weights(course)
}

fn is_svg_path(src: &str) -> bool {
    let trimmed = src.trim();
    trimmed
        .as_bytes()
        .get(trimmed.len().saturating_sub(4)..)
        .is_some_and(|t| t.eq_ignore_ascii_case(b".svg"))
        || trimmed
            .as_bytes()
            .get(trimmed.len().saturating_sub(5)..)
            .is_some_and(|t| t.eq_ignore_ascii_case(b".svgz"))
}

fn collect_svg_font_lists_with_media(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
) -> Vec<coursecraft_media::SvgFontListUse> {
    if media.is_empty() {
        return Vec::new();
    }
    let media_map: HashMap<&str, &Arc<[u8]>> = media.iter().map(|(k, v)| (k.as_str(), v)).collect();
    let mut seen_srcs: HashSet<String> = HashSet::new();
    let mut out: Vec<coursecraft_media::SvgFontListUse> = Vec::new();
    visit_course_media(course, MediaScope::Publishable, &mut |r| {
        let src = r.src.trim();
        if !is_svg_path(src) || !seen_srcs.insert(src.to_owned()) {
            return;
        }
        let Some(bytes) = media_map.get(src).or_else(|| media_map.get(r.src)) else {
            return;
        };
        for item in coursecraft_media::svg_used_font_lists(bytes) {
            if !out.iter().any(|existing| {
                existing.weight == item.weight
                    && existing.italic == item.italic
                    && existing.has_svg_fallback == item.has_svg_fallback
                    && existing.families.len() == item.families.len()
                    && existing
                        .families
                        .iter()
                        .zip(&item.families)
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
            }) {
                out.push(item);
            }
        }
    });
    out
}

/// Collect every non-Inter `(family, weight, italic)` face used by text or
/// publishable SVG pictures in `course` (excluding authoring-only templates and
/// feedback layouts, which are not published).
#[must_use]
pub fn collect_used_font_weights_with_media(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
) -> Vec<(String, u16, bool)> {
    let mut out = collect_used_font_weights(course);
    for list in collect_svg_font_lists_with_media(course, media) {
        for family in list.families {
            if !out.iter().any(|(f, w, i)| {
                f.eq_ignore_ascii_case(&family) && *w == list.weight && *i == list.italic
            }) {
                out.push((family, list.weight, list.italic));
            }
        }
    }
    out
}

fn sanitize_font_slug(family: &str) -> String {
    let mut slug = String::new();
    for ch in family.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if (ch == ' ' || ch == '-' || ch == '_') && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let trimmed = slug.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "font".to_owned()
    } else {
        trimmed
    }
}

fn push_unique_ci(list: &mut Vec<String>, name: &str) {
    if !list
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(name))
    {
        list.push(name.to_owned());
    }
}

fn same_course_face(f: &FontFace, family: &str, weight: u16, italic: bool) -> bool {
    f.family.trim().eq_ignore_ascii_case(family.trim())
        && f.weight_value() == weight
        && f.style.is_italic() == italic
}

enum EmbedAttempt {
    AlreadyPresent,
    Embedded,
    NotEmbeddable,
    Missing,
}

struct EmbedState {
    course: Course,
    /// The course with the texts of all its languages, when it has several.
    all_texts: Option<Course>,
    used_paths: HashSet<String>,
    embedded_files: Vec<(FontFace, Vec<u8>)>,
    embedded_families: Vec<String>,
    unembedded_families: Vec<String>,
    fallback_files: Vec<(FontFace, Vec<u8>)>,
    fallback_warnings: Vec<FontWarning>,
}

impl EmbedState {
    fn new(course: &Course) -> Self {
        let used_paths = course
            .fonts
            .iter()
            .map(|f| f.src.to_ascii_lowercase())
            .collect();
        Self {
            course: {
                let mut course = course.clone();
                // Worked out again for the fonts of this publish.
                course.player.english_labels = false;
                for language in &mut course.languages {
                    language.english_labels = false;
                }
                course
            },
            all_texts: match languages::all_texts(course) {
                Cow::Borrowed(_) => None,
                Cow::Owned(all) => Some(all),
            },
            used_paths,
            embedded_files: Vec::new(),
            embedded_families: Vec::new(),
            unembedded_families: Vec::new(),
            fallback_files: Vec::new(),
            fallback_warnings: Vec::new(),
        }
    }

    fn has_family(&self, family: &str) -> bool {
        self.course
            .fonts
            .iter()
            .any(|f| f.family.trim().eq_ignore_ascii_case(family.trim()))
    }

    fn try_embed_face(
        &mut self,
        provider: Option<&dyn PublishFontProvider>,
        family: &str,
        weight: u16,
        italic: bool,
        svg_fonts: &[coursecraft_media::SvgFontListUse],
        media: &[(String, Arc<[u8]>)],
    ) -> EmbedAttempt {
        if self
            .course
            .fonts
            .iter()
            .any(|f| same_course_face(f, family, weight, italic))
        {
            return EmbedAttempt::AlreadyPresent;
        }

        let lookup = provider
            .map(|p| p.lookup_font_weighted(family, weight, italic))
            .unwrap_or(PublishFontLookup::Missing);

        match lookup {
            PublishFontLookup::Found {
                style: actual_style,
                weight: actual_weight,
                bytes,
                extension,
            } => {
                let default_weight = if actual_style.is_bold() { 700 } else { 400 };
                let face_weight = actual_weight.filter(|w| *w != default_weight);
                let drawn = face_weight.unwrap_or(default_weight);
                if self
                    .course
                    .fonts
                    .iter()
                    .any(|f| same_course_face(f, family, drawn, actual_style.is_italic()))
                {
                    return EmbedAttempt::AlreadyPresent;
                }
                if self.course.fonts.len() >= coursecraft_course::MAX_FONT_FACES {
                    return EmbedAttempt::NotEmbeddable;
                }
                if let Some(all) = &mut self.all_texts {
                    all.fonts.clone_from(&self.course.fonts);
                }
                let texts = self.all_texts.as_ref().unwrap_or(&self.course);
                let (bytes, extension) =
                    match author_subset(texts, family, &bytes, svg_fonts, media) {
                        Ok(Some(subset)) => {
                            let ext = if subset.starts_with(b"OTTO") {
                                "otf"
                            } else {
                                extension
                            };
                            (subset, ext)
                        }
                        Ok(None) => (bytes, extension),
                        Err(()) => {
                            self.fallback_warnings
                                .push(FontWarning::SubsetFailed(family.to_owned()));
                            (bytes, extension)
                        }
                    };
                let slug = sanitize_font_slug(family);
                let tag = match face_weight {
                    Some(w) => format!("{}-w{w}", actual_style.as_str()),
                    None => actual_style.as_str().to_owned(),
                };
                let mut candidate = format!("fonts/{slug}-{tag}.{extension}");
                let mut n = 2usize;
                while self.used_paths.contains(&candidate.to_ascii_lowercase()) {
                    candidate = format!("fonts/{slug}-{tag}-{n}.{extension}");
                    n += 1;
                }
                self.used_paths.insert(candidate.to_ascii_lowercase());
                let face = FontFace {
                    family: family.to_owned(),
                    style: actual_style,
                    weight: face_weight,
                    src: candidate,
                    fallback: false,
                };
                self.course.fonts.push(face.clone());
                self.embedded_files.push((face, bytes));
                push_unique_ci(&mut self.embedded_families, family);
                EmbedAttempt::Embedded
            }
            PublishFontLookup::Restricted | PublishFontLookup::Unreadable => {
                EmbedAttempt::NotEmbeddable
            }
            PublishFontLookup::Missing => EmbedAttempt::Missing,
        }
    }
}

impl EmbedState {
    /// Embed the fallback faces, with the player's built-in labels in the
    /// course's language when the fonts draw every one of them. A player in two
    /// languages reads worse than one in English, so a single label that is not
    /// covered gives them all in English, and no face is shipped for them. Each
    /// language of the course is judged for itself.
    fn embed_fallback_faces_and_labels(
        &mut self,
        media: &[(String, Arc<[u8]>)],
        provider: Option<&dyn PublishFontProvider>,
    ) {
        let fonts = self.course.fonts.len();
        let files = self.fallback_files.len();
        let warnings = self.fallback_warnings.len();
        let families = self.unembedded_families.len();
        let used_paths = self.used_paths.clone();
        let mut english: Vec<String> = Vec::new();
        self.embed_fallback_faces(media, provider);
        // Each round gives at least one more language English labels, which
        // need no font.
        for _ in 0..=self.course.languages.len() {
            let uncovered = self.put_uncovered_labels_in_english(media);
            if uncovered.is_empty() {
                break;
            }
            english.extend(uncovered);
            self.course.fonts.truncate(fonts);
            self.fallback_files.truncate(files);
            self.fallback_warnings.truncate(warnings);
            self.unembedded_families.truncate(families);
            self.used_paths.clone_from(&used_paths);
            self.embed_fallback_faces(media, provider);
        }
        self.fallback_warnings
            .extend(english.into_iter().map(FontWarning::UncoveredLabels));
    }

    /// Give every language with a built-in label the fonts do not draw its
    /// labels in English. Returns those languages.
    fn put_uncovered_labels_in_english(&mut self, media: &[(String, Arc<[u8]>)]) -> Vec<String> {
        let missing = self.missing_label_chars(media);
        if missing.is_empty() {
            return Vec::new();
        }
        let uncovered = |labels: &[String]| {
            labels
                .iter()
                .any(|label| label.chars().any(|ch| missing.contains(&ch)))
        };
        let mut english = Vec::new();
        let shown = languages::shown_labels(&self.course);
        let several = self.course.several_languages();
        if uncovered(&main_labels(&self.course, several)) {
            self.course.player.english_labels = true;
            let language =
                coursecraft_course::player_label_language(self.course.language.as_deref());
            english.push(language.to_owned());
        }
        let labelled = self
            .course
            .languages
            .iter_mut()
            .filter(|language| languages::has_labels(language));
        for (language, shown) in labelled.zip(&shown) {
            if uncovered(&main_labels(shown, several)) {
                language.english_labels = true;
                let language = coursecraft_course::player_label_language(Some(&language.tag));
                english.push(language.to_owned());
            }
        }
        english
    }

    /// Embed covering faces for characters no bundled or course font draws,
    /// subset to the glyphs those characters need where that keeps shaping
    /// intact, and register them as `fallback: true` faces (M104 s5).
    fn embed_fallback_faces(
        &mut self,
        media: &[(String, Arc<[u8]>)],
        provider: Option<&dyn PublishFontProvider>,
    ) {
        let commented: Vec<&str> = self
            .course
            .comments
            .iter()
            .map(|c| c.slide_id.as_str())
            .collect();
        let course = {
            let played = self.course.without_unused_masters(&commented);
            languages::all_texts(&played).into_owned()
        };
        let mut needed = fallback_groups_needed(&course, media, &self.embedded_files);
        let own = self.embed_course_faces_for_labels(media, &needed, provider);
        for group in &mut needed {
            if group.shares_face_with_labels(provider) {
                group.chars.retain(|ch| !own.contains(ch));
            }
        }
        needed.retain(|group| !group.chars.is_empty());
        let Some(provider) = provider else {
            let mut seen: HashSet<char> = HashSet::new();
            let uncovered: Vec<char> = needed
                .iter()
                .flat_map(|group| &group.chars)
                .copied()
                .filter(|ch| seen.insert(*ch))
                .collect();
            self.warn_uncovered(&course, media, &uncovered);
            return;
        };
        if needed.is_empty() {
            return;
        }
        struct Group {
            face: PublishCoveringFont,
            chars: Vec<char>,
        }
        let effective_weight = |face: &PublishCoveringFont| {
            face.weight
                .unwrap_or(if face.style.is_bold() { 700 } else { 400 })
        };
        let merge_group = |groups: &mut Vec<Group>, face: PublishCoveringFont, chars: &[char]| {
            // Two faces can share family, index, style and weight yet be
            // different files (M106 s6), so the bytes are part of a group's
            // identity too: same allocation, or equal contents when a provider
            // hands out a fresh copy per call.
            let face_weight = effective_weight(&face);
            let existing = groups.iter().position(|group| {
                group
                    .face
                    .family
                    .trim()
                    .eq_ignore_ascii_case(face.family.trim())
                    && group.face.face_index == face.face_index
                    && group.face.style == face.style
                    && effective_weight(&group.face) == face_weight
                    && (Arc::ptr_eq(&group.face.bytes, &face.bytes)
                        || group.face.bytes == face.bytes)
            });
            match existing {
                // Several run groups (for example semibold 600 and bold 700
                // served by the same bold face) merge into one subset so the
                // same face is embedded once without duplicate characters.
                Some(index) => {
                    if let Some(group) = groups.get_mut(index) {
                        for &ch in chars {
                            if !group.chars.contains(&ch) {
                                group.chars.push(ch);
                            }
                        }
                    }
                }
                None => {
                    let mut deduped = Vec::with_capacity(chars.len());
                    for &ch in chars {
                        if !deduped.contains(&ch) {
                            deduped.push(ch);
                        }
                    }
                    groups.push(Group {
                        face,
                        chars: deduped,
                    });
                }
            }
        };
        let mut groups: Vec<Group> = Vec::new();
        let mut warned: HashSet<char> = HashSet::new();
        let mut uncovered: Vec<char> = Vec::new();
        // Each run group is covered at its own weight and slant,
        // preferring the run's own family, so bold text embeds the bold
        // covering face and regular text the regular one.
        for needed_group in &needed {
            let prefer = if needed_group.family.trim().is_empty() {
                None
            } else {
                Some(needed_group.family.trim())
            };
            let chars = &needed_group.chars;
            // One face covering every uncovered character wins over a face
            // per character, so the run keeps one look (M104 s10).
            if let PublishCoveringLookup::Found(face) = provider
                .lookup_covering_all_weighted_for_lang(
                    chars,
                    prefer,
                    self.course.slides_language(),
                    needed_group.weight,
                    needed_group.italic,
                )
            {
                merge_group(&mut groups, face, chars);
                continue;
            }
            for ch in chars.iter().copied() {
                match provider.lookup_covering_weighted(
                    ch,
                    prefer,
                    needed_group.weight,
                    needed_group.italic,
                ) {
                    PublishCoveringLookup::Found(face) => {
                        merge_group(&mut groups, face, &[ch]);
                    }
                    PublishCoveringLookup::Restricted { family }
                    | PublishCoveringLookup::Unreadable { family } => {
                        push_unique_ci(&mut self.unembedded_families, &family);
                    }
                    // No installed font draws this character: say so in
                    // the same words validate uses, instead of dropping
                    // the glyph silently (M106 s6, M13).
                    PublishCoveringLookup::Missing => {
                        if warned.insert(ch) {
                            uncovered.push(ch);
                        }
                    }
                }
            }
        }
        self.warn_uncovered(&course, media, &uncovered);
        for group in groups {
            self.embed_fallback_group(group.face, &group.chars);
        }
    }

    /// One warning per character of the course's own text. Characters only the
    /// player's built-in labels need are left to [`Self::embed_fallback_faces_and_labels`]:
    /// the author did not type those, so a list of them would say nothing.
    fn warn_uncovered(
        &mut self,
        course: &Course,
        media: &[(String, Arc<[u8]>)],
        uncovered: &[char],
    ) {
        if uncovered.is_empty() {
            return;
        }
        let texts = fallback_texts(course, media);
        let own: HashSet<char> = missing_chars(course, media, &self.embedded_files, &texts)
            .into_iter()
            .collect();
        self.fallback_warnings
            .extend(uncovered.iter().filter(|ch| own.contains(*ch)).map(|&ch| {
                FontWarning::Uncovered {
                    code: u32::from(ch),
                    ch,
                }
            }));
    }

    /// The player draws its labels with the bundled fonts and the fallback
    /// faces only, so a font the author embedded for the course's text would
    /// leave them uncovered. Register it as a fallback face as well.
    ///
    /// The labels share that face with other text (captions, typed labels,
    /// text in the default font), and a run must not change font between
    /// characters. So the choice looks at every character of `needed` that the
    /// face will draw: a course font that has them all, else one installed
    /// face that does (left to the caller), else what the course's fonts have.
    /// Returns the characters covered here.
    fn embed_course_faces_for_labels(
        &mut self,
        media: &[(String, Arc<[u8]>)],
        needed: &[FallbackGroupNeeded],
        provider: Option<&dyn PublishFontProvider>,
    ) -> HashSet<char> {
        let mut covered = HashSet::new();
        // With installed fonts, a course whose labels are drawn already keeps
        // the faces it always got. Without them, the course's fonts are all
        // there is for any text.
        if provider.is_some() && self.missing_label_chars(media).is_empty() {
            return covered;
        }
        let mut seen = HashSet::new();
        let mut wanted: Vec<char> = needed
            .iter()
            .filter(|group| group.shares_face_with_labels(provider))
            .flat_map(|group| &group.chars)
            .copied()
            .filter(|ch| seen.insert(*ch))
            .collect();
        if wanted.is_empty() {
            return covered;
        }
        let mut faces: Vec<(FontFace, Arc<[u8]>, u32)> = self
            .course
            .fonts
            .iter()
            .filter(|face| !face.fallback)
            .filter_map(|face| {
                let (_, bytes) = media.iter().find(|(name, _)| *name == face.src)?;
                let index = matching_face_index(bytes, face)?;
                Some((face.clone(), Arc::clone(bytes), index))
            })
            .collect();
        // The labels are upright regular text.
        faces.sort_by_key(|(face, _, _)| {
            (face.style.is_italic(), face.weight_value().abs_diff(400))
        });
        let complete = faces.iter().position(|(_, bytes, index)| {
            coursecraft_media::font_covers_chars(bytes, *index, &wanted)
                .into_iter()
                .all(|ok| ok)
        });
        if let Some(at) = complete {
            faces.swap(0, at);
        } else if let Some(provider) = provider
            && let PublishCoveringLookup::Found(face) = provider
                .lookup_covering_all_weighted_for_lang(
                    &wanted,
                    Some("Inter"),
                    self.course.language.as_deref(),
                    400,
                    false,
                )
            && skrifa::FontRef::from_index(&face.bytes, face.face_index)
                .is_ok_and(|font| may_embed(&font))
        {
            return covered;
        }
        for (face, bytes, index) in faces {
            if wanted.is_empty() || self.course.fonts.len() >= coursecraft_course::MAX_FONT_FACES {
                break;
            }
            let flags = coursecraft_media::font_covers_chars(&bytes, index, &wanted);
            let drawn: Vec<char> = wanted
                .iter()
                .zip(flags)
                .filter_map(|(&ch, ok)| ok.then_some(ch))
                .collect();
            if drawn.is_empty() {
                continue;
            }
            let subset = (skrifa::FontRef::from_index(&bytes, index)
                .is_ok_and(|font| may_subset(&font))
                && !needs_whole_font(&bytes, index))
            .then(|| subset_face(&bytes, index, &drawn))
            .flatten();
            let src = match &subset {
                Some(subset) => {
                    let extension = if subset.starts_with(b"OTTO") {
                        "otf"
                    } else if subset.starts_with(b"ttcf") {
                        "ttc"
                    } else {
                        "ttf"
                    };
                    self.new_fallback_src(&face.family, extension)
                }
                // The course ships this file whole already: use it again.
                None => face.src.clone(),
            };
            let entry = FontFace {
                src,
                fallback: true,
                ..face
            };
            self.course.fonts.push(entry.clone());
            if let Some(subset) = subset {
                self.fallback_files.push((entry, subset));
            }
            wanted.retain(|ch| !drawn.contains(ch));
            covered.extend(drawn);
        }
        covered
    }

    /// The characters of the built-in labels that neither a bundled font nor a
    /// fallback face registered so far draws.
    fn missing_label_chars(&mut self, media: &[(String, Arc<[u8]>)]) -> Vec<char> {
        let labels = built_in_labels(&self.course);
        if labels.is_empty() {
            return Vec::new();
        }
        let split = self.embedded_files.len();
        self.embedded_files.append(&mut self.fallback_files);
        let mut missing = missing_chars(&self.course, media, &self.embedded_files, &labels);
        self.fallback_files = self.embedded_files.split_off(split);
        // The scan reports the course's own text as well.
        missing.retain(|ch| labels.iter().any(|label| label.contains(*ch)));
        missing
    }

    /// A free path for a fallback face of `family`, marked as used.
    fn new_fallback_src(&mut self, family: &str, extension: &str) -> String {
        let slug = sanitize_font_slug(family);
        let mut candidate = format!("fonts/{slug}-fallback.{extension}");
        let mut n = 2usize;
        while self.used_paths.contains(&candidate.to_ascii_lowercase()) {
            candidate = format!("fonts/{slug}-fallback-{n}.{extension}");
            n += 1;
        }
        self.used_paths.insert(candidate.to_ascii_lowercase());
        candidate
    }

    /// True when the fallback faces added earlier in this run at the
    /// same weight and slant already draw every character in `chars`
    /// (coverage, not names). A regular fallback already embedded does
    /// not make a bold one unnecessary: bold text would draw it instead.
    fn fallback_files_cover(&self, chars: &[char], weight: u16, italic: bool) -> bool {
        if chars.is_empty() {
            return true;
        }
        let mut covered: HashSet<char> = HashSet::new();
        for (face, bytes) in self
            .fallback_files
            .iter()
            .filter(|(face, _)| face.weight_value() == weight && face.style.is_italic() == italic)
        {
            let index = matching_face_index(bytes, face).unwrap_or(0);
            let flags = coursecraft_media::font_covers_chars(bytes, index, chars);
            for (ch, ok) in chars.iter().zip(flags.iter()) {
                if *ok {
                    covered.insert(*ch);
                }
            }
            if covered.len() == chars.len() {
                return true;
            }
        }
        false
    }

    fn embed_fallback_group(&mut self, face: PublishCoveringFont, chars: &[char]) {
        let family = face.family.clone();
        let default_weight = if face.style.is_bold() { 700 } else { 400 };
        let face_weight = face.weight.filter(|w| *w != default_weight);
        // Whether a fallback is still needed is decided by glyph coverage,
        // not by family name (M106 s6): the characters reaching here are
        // the ones `fallback_chars_needed` found no bundled, course or
        // already-embedded font draws, so an author face that merely
        // shares this family name but lacks the glyphs must not block the
        // embed. Faces embedded earlier in this same run are re-checked
        // by coverage so a second group they already draw is not doubled.
        let drawn_weight = face_weight.unwrap_or(default_weight);
        if self.fallback_files_cover(chars, drawn_weight, face.style.is_italic()) {
            return;
        }
        if self.course.fonts.len() >= coursecraft_course::MAX_FONT_FACES {
            push_unique_ci(&mut self.unembedded_families, &family);
            return;
        }
        let bytes: &[u8] = &face.bytes;
        let Ok(font) = skrifa::FontRef::from_index(bytes, face.face_index) else {
            push_unique_ci(&mut self.unembedded_families, &family);
            return;
        };
        let flags = licence_flags(&font);
        if !may_embed(&font) {
            push_unique_ci(&mut self.unembedded_families, &family);
            return;
        }
        // Subset with skera (M106 s9, M12): it keeps the layout tables the
        // editor shapes with (GSUB/GPOS/GDEF, cmap, glyf/CFF, hmtx/hhea,
        // vmtx/vhea, OS/2, name, post) and closes over them, so published
        // text spaces and joins as in the editor at subset size. A face is
        // embedded whole only when its licence forbids subsetting, when it
        // carries unsupported shaping tables, or when subsetting fails.
        //
        // Large installed system collections (above MAX_FONT_BYTES) are never
        // embedded whole: subset the single face even when it carries legacy
        // shaping tables, or fall back to extracting that single face only if
        // it fits within MAX_FONT_BYTES.
        let is_large_collection = bytes.len() > coursecraft_media::MAX_FONT_BYTES;
        let single_face_within_cap = |raw: &[u8], idx: u32| -> Option<(Vec<u8>, &'static str)> {
            let single = coursecraft_media::extract_single_face(raw, idx).ok()?;
            if single.len() <= coursecraft_media::MAX_FONT_BYTES {
                let ext = if single.starts_with(b"OTTO") {
                    "otf"
                } else {
                    "ttf"
                };
                Some((single, ext))
            } else {
                None
            }
        };
        let (out_bytes, extension, warning) = if flags & 0x0100 != 0 {
            if is_large_collection {
                match single_face_within_cap(bytes, face.face_index) {
                    Some((single, ext)) => {
                        (single, ext, Some(FontWarning::NoSubsetting(family.clone())))
                    }
                    None => {
                        push_unique_ci(&mut self.unembedded_families, &family);
                        return;
                    }
                }
            } else {
                (
                    bytes.to_vec(),
                    face.extension,
                    Some(FontWarning::NoSubsetting(family.clone())),
                )
            }
        } else if needs_whole_font(bytes, face.face_index) && !is_large_collection {
            (
                bytes.to_vec(),
                face.extension,
                Some(FontWarning::Shaping(family.clone())),
            )
        } else {
            let shaping_note = needs_whole_font(bytes, face.face_index)
                .then(|| FontWarning::Shaping(family.clone()));
            match subset_face(bytes, face.face_index, chars) {
                Some(subset) => {
                    let extension = if subset.starts_with(b"OTTO") {
                        "otf"
                    } else if subset.starts_with(b"ttcf") {
                        "ttc"
                    } else {
                        "ttf"
                    };
                    (subset, extension, shaping_note)
                }
                None if is_large_collection => match single_face_within_cap(bytes, face.face_index)
                {
                    Some((single, ext)) => {
                        (single, ext, Some(FontWarning::SubsetFailed(family.clone())))
                    }
                    None => {
                        push_unique_ci(&mut self.unembedded_families, &family);
                        return;
                    }
                },
                None => (
                    bytes.to_vec(),
                    face.extension,
                    Some(FontWarning::SubsetFailed(family.clone())),
                ),
            }
        };
        if let Some(warning) = warning {
            self.fallback_warnings.push(warning);
        }
        let candidate = self.new_fallback_src(&family, extension);
        let entry = FontFace {
            family: family.clone(),
            style: face.style,
            weight: face_weight,
            src: candidate,
            fallback: true,
        };
        self.course.fonts.push(entry.clone());
        self.fallback_files.push((entry, out_bytes));
    }
}

/// Every character of learner-visible course text that no bundled font and
/// no course font (embedded, auto-embedded, or already-registered fallback)
/// in `media` / `embedded` draws, in first-use order. Includes the player's
/// labels, built in or set by the course, and the text of caption (`.vtt`)
/// media. Whitespace and controls need no glyph. A package whose labels were
/// published in English needs the font step again: a font may cover them now.
#[must_use]
pub fn course_needs_fallback_fonts(course: &Course, media: &[(String, Arc<[u8]>)]) -> bool {
    course.player.english_labels
        || course.languages.iter().any(|l| l.english_labels)
        || !fallback_chars_needed(&languages::all_texts(course), media, &[]).is_empty()
}

fn collect_marker_and_variable_text(course: &Course, texts: &mut Vec<String>) {
    for variable in &course.variables {
        if let coursecraft_course::Value::Text(value) = &variable.value {
            texts.push(value.clone());
        }
    }
    for slide in course
        .slides()
        .chain(&course.masters)
        .chain(course.banks.iter().flat_map(|bank| &bank.slides))
    {
        use coursecraft_course::{Action, ObjectKind, StateExtraKind, Value, ValueSource};
        for trigger in slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| &l.triggers))
        {
            if let Action::SetVariable {
                value: Some(ValueSource::Constant(Value::Text(value))),
                ..
            } = &trigger.action
            {
                texts.push(value.clone());
            }
        }
        let mut markers = |paragraphs: &[coursecraft_course::Paragraph]| {
            use coursecraft_course::{ListKind, NumberScheme as N};
            for p in paragraphs {
                if let Some(bullet) = &p.bullet {
                    texts.push(bullet.clone());
                } else if p.list == ListKind::Bullet {
                    texts.push("\u{2022}".to_owned());
                }
                if p.list == ListKind::Number {
                    let chars = match p.number_scheme.unwrap_or(N::ArabicPeriod) {
                        N::ArabicPeriod | N::ArabicParenR | N::ArabicParenBoth | N::ArabicPlain => {
                            "0123456789.()"
                        }
                        N::AlphaLcPeriod | N::AlphaLcParenR | N::AlphaLcParenBoth => {
                            "abcdefghijklmnopqrstuvwxyz.()"
                        }
                        N::AlphaUcPeriod | N::AlphaUcParenR | N::AlphaUcParenBoth => {
                            "ABCDEFGHIJKLMNOPQRSTUVWXYZ.()"
                        }
                        N::RomanLcPeriod | N::RomanLcParenR | N::RomanLcParenBoth => {
                            "ivxlcdm0123456789.()"
                        }
                        N::RomanUcPeriod | N::RomanUcParenR | N::RomanUcParenBoth => {
                            "IVXLCDM0123456789.()"
                        }
                    };
                    texts.push(chars.to_owned());
                }
            }
        };
        for object in slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| &l.objects))
        {
            match &object.kind {
                ObjectKind::Text { paragraphs, .. } | ObjectKind::Marker { paragraphs, .. } => {
                    markers(paragraphs)
                }
                ObjectKind::Shape {
                    text: Some(text), ..
                } => markers(&text.paragraphs),
                ObjectKind::Path { path } => {
                    if let Some(text) = &path.text {
                        markers(&text.paragraphs);
                    }
                }
                ObjectKind::Table { rows, .. } => {
                    for cell in rows.iter().flat_map(|row| &row.cells) {
                        markers(&cell.paragraphs);
                    }
                }
                _ => {}
            }
            for state in &object.states {
                if let Some(paragraphs) = &state.paragraphs {
                    markers(paragraphs);
                }
                for extra in &state.extras {
                    match &extra.kind {
                        StateExtraKind::Text { paragraphs, .. } => markers(paragraphs),
                        StateExtraKind::Shape {
                            text: Some(text), ..
                        } => markers(&text.paragraphs),
                        StateExtraKind::Path { path } => {
                            if let Some(text) = &path.text {
                                markers(&text.paragraphs);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// The learner-visible text outside the runs [`visit_missing_styled`] walks:
/// list markers, text variables, answer-review lines, captions and the names of its languages.
fn fallback_texts(course: &Course, media: &[(String, Arc<[u8]>)]) -> Vec<String> {
    let mut texts: Vec<String> = languages::names(course).collect();
    collect_marker_and_variable_text(course, &mut texts);
    for slide in course
        .slides()
        .chain(&course.masters)
        .chain(course.banks.iter().flat_map(|bank| &bank.slides))
    {
        if let Some(q) = &slide.question {
            let right = right_answer_text(slide, q);
            if !right.is_empty() {
                texts.push(right);
            }
        }
    }
    for (name, bytes) in media {
        if name.trim().eq_ignore_ascii_case("vtt")
            || name
                .trim()
                .rsplit('.')
                .next()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("vtt"))
        {
            texts.push(String::from_utf8_lossy(bytes).into_owned());
        }
    }
    texts
}

/// The built-in player labels the course shows in any of its languages.
fn built_in_labels(course: &Course) -> Vec<String> {
    let several = course.several_languages();
    let mut labels = main_labels(course, several);
    for shown in languages::shown_labels(course) {
        labels.extend(main_labels(&shown, several));
    }
    labels
}

/// The built-in player labels of the course's main language. The English ones
/// need no entry: the bundled fonts draw them. `several`: whether learners
/// choose the language; only then does the player show the label of the list.
fn main_labels(course: &Course, several: bool) -> Vec<String> {
    if course.player.english_labels
        || coursecraft_course::player_label_language(course.language.as_deref()) == "en"
    {
        return Vec::new();
    }
    coursecraft_course::CHROME_STRINGS
        .iter()
        .filter(|(key, _)| several || *key != "courseLanguage")
        .filter(|(key, _)| !course.strings.contains_key(*key))
        .filter_map(|(key, _)| course.chrome_default(key))
        .map(ToOwned::to_owned)
        .collect()
}

/// Whether publishing `course` with only its own fonts puts the built-in
/// labels in English: some label has a character that neither a bundled font
/// nor a font of the course draws. For a preview that has no installed fonts.
#[must_use]
pub fn labels_need_english(course: &Course, media: &[(String, Arc<[u8]>)]) -> bool {
    let mut seen = HashSet::new();
    let mut missing: Vec<char> = main_labels(course, course.several_languages())
        .iter()
        .flat_map(|label| label.chars())
        .filter(|&ch| {
            seen.insert(ch) && !coursecraft_media::text_metrics::bundled_fonts_can_draw(ch)
        })
        .collect();
    for face in &course.fonts {
        if missing.is_empty() {
            return false;
        }
        let Some((_, bytes)) = media.iter().find(|(name, _)| *name == face.src) else {
            continue;
        };
        let Some(index) = matching_face_index(bytes, face) else {
            continue;
        };
        let flags = coursecraft_media::font_covers_chars(bytes, index, &missing);
        missing = missing
            .into_iter()
            .zip(flags)
            .filter_map(|(ch, covered)| (!covered).then_some(ch))
            .collect();
    }
    !missing.is_empty()
}

fn fallback_chars_needed(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    embedded: &[(FontFace, Vec<u8>)],
) -> Vec<char> {
    let mut texts = fallback_texts(course, media);
    texts.extend(built_in_labels(course));
    missing_chars(course, media, embedded, &texts)
}

fn missing_chars(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    embedded: &[(FontFace, Vec<u8>)],
    texts: &[String],
) -> Vec<char> {
    let mut seen = HashSet::new();
    let mut chars = Vec::new();
    visit_missing(course, media, embedded, texts, |_, ch| {
        if seen.insert(ch) {
            chars.push(ch);
        }
    });
    chars
}

/// The licence bits of a face (OS/2 `fsType`), none when it has no such table.
fn licence_flags(font: &skrifa::FontRef<'_>) -> u16 {
    use skrifa::raw::TableProvider as _;
    font.os2().map_or(0, |os2| os2.fs_type())
}

/// Whether a font of the course may be cut into a new file: its licence bits
/// are not restricted, no-subsetting or bitmap-only.
fn may_subset(font: &skrifa::FontRef<'_>) -> bool {
    licence_flags(font) & 0x0302 == 0
}

/// Whether the licence bits let the outlines of an installed face be shipped:
/// not restricted (unless a more permissive bit is set too), not bitmap-only.
fn may_embed(font: &skrifa::FontRef<'_>) -> bool {
    let flags = licence_flags(font);
    (flags & 0x0002 == 0 || flags & 0x000c != 0) && flags & 0x0200 == 0
}

/// The missing characters grouped by the family, weight and slant of the
/// runs that need them, in first-use order, so each group embeds a
/// covering face at its own weight (regular text embeds the regular
/// face, bold text the bold one) preferring the runs' own family.
struct FallbackGroupNeeded {
    family: String,
    weight: u16,
    italic: bool,
    chars: Vec<char>,
}

impl FallbackGroupNeeded {
    /// Whether these characters are drawn by the fallback face the player's
    /// labels use: upright regular text of every family. An installed font can
    /// still give bold or slanted text its own face; without one, that face is
    /// what draws it.
    fn shares_face_with_labels(&self, provider: Option<&dyn PublishFontProvider>) -> bool {
        provider.is_none() || (self.weight == 400 && !self.italic)
    }
}

fn fallback_groups_needed(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    embedded: &[(FontFace, Vec<u8>)],
) -> Vec<FallbackGroupNeeded> {
    let mut texts = fallback_texts(course, media);
    texts.extend(built_in_labels(course));
    let mut groups: Vec<FallbackGroupNeeded> = Vec::new();
    visit_missing_styled(
        course,
        media,
        embedded,
        &texts,
        |_, ch, family, weight, italic| {
            let family = family.trim();
            let group = groups.iter_mut().find(|group| {
                group.family.eq_ignore_ascii_case(family)
                    && group.weight == weight
                    && group.italic == italic
            });
            match group {
                Some(group) => {
                    if !group.chars.contains(&ch) {
                        group.chars.push(ch);
                    }
                }
                None => groups.push(FallbackGroupNeeded {
                    family: family.to_owned(),
                    weight,
                    italic,
                    chars: vec![ch],
                }),
            }
        },
    );
    groups
}

/// Report missing glyphs at their course locations after project fonts
/// have been resolved. Captions and variables have no object location.
pub fn visit_missing_glyphs(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    mut report: impl FnMut(&coursecraft_course::Location, char),
) {
    visit_missing(course, media, &[], &[], |loc, ch| {
        if let Some(loc) = loc {
            report(loc, ch);
        }
    });
}

fn visit_missing(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    embedded: &[(FontFace, Vec<u8>)],
    extra: &[String],
    mut report: impl FnMut(Option<&coursecraft_course::Location>, char),
) {
    visit_missing_styled(course, media, embedded, extra, |loc, ch, _, _, _| {
        report(loc, ch);
    });
}

fn visit_missing_styled(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    embedded: &[(FontFace, Vec<u8>)],
    extra: &[String],
    mut report: impl FnMut(Option<&coursecraft_course::Location>, char, &str, u16, bool),
) {
    use coursecraft_course::{Location, nearest_weight, visit_text_runs};
    let mut files: HashMap<_, _> = media
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_ref()))
        .collect();
    files.extend(
        embedded
            .iter()
            .map(|(face, bytes)| (face.src.as_str(), bytes.as_slice())),
    );
    let faces: Vec<_> = course
        .fonts
        .iter()
        .filter_map(|face| {
            let bytes = *files.get(face.src.as_str())?;
            Some((face, bytes, matching_face_index(bytes, face)?))
        })
        .collect();
    // "Open Sans" is the legacy default drawn with Inter (or `course.theme.font`)
    // unless the course holds Open Sans faces of its own, matching
    // `coursecraft_course::used_font_weights` and `coursecraft-render`.
    let real_open_sans = course
        .fonts
        .iter()
        .any(|face| face.family.trim().eq_ignore_ascii_case("Open Sans"));
    let theme_font = course.theme.font.trim();
    let default_family = if !theme_font.is_empty()
        && (real_open_sans || !theme_font.eq_ignore_ascii_case("Open Sans"))
    {
        theme_font
    } else {
        "Inter"
    };
    // Each named face belongs to one chain. Only fallback faces are
    // visible to every run, including player chrome and captions.
    let mut checked = HashMap::new();
    let mut scan = |loc: Option<&Location>, text: &str, family: &str, weight, italic| {
        let trimmed = family.trim();
        let family = if trimmed.is_empty()
            || (!real_open_sans && trimmed.eq_ignore_ascii_case("Open Sans"))
        {
            default_family
        } else {
            trimmed
        };
        let named = |face: &FontFace| {
            !face.fallback
                && !family.eq_ignore_ascii_case("Inter")
                && face.family.trim().eq_ignore_ascii_case(family)
        };
        let same = faces
            .iter()
            .any(|(f, _, _)| named(f) && f.style.is_italic() == italic);
        let matches = |face: &FontFace| named(face) && (!same || face.style.is_italic() == italic);
        let weights = faces
            .iter()
            .filter(|(f, _, _)| matches(f))
            .map(|(f, _, _)| f.weight_value());
        let chosen = nearest_weight(weights, weight);
        let selected = faces
            .iter()
            .rposition(|(f, _, _)| matches(f) && Some(f.weight_value()) == chosen);
        let mut pending = Vec::new();
        for ch in text.chars() {
            if ch.is_whitespace()
                || ch.is_control()
                || coursecraft_media::text_metrics::bundled_fonts_can_draw(ch)
            {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = checked.entry((selected, ch)) {
                slot.insert(false);
                pending.push(ch);
            }
        }
        if !pending.is_empty() {
            for (i, (face, bytes, index)) in faces.iter().enumerate() {
                if face.fallback || Some(i) == selected {
                    let flags = coursecraft_media::font_covers_chars(bytes, *index, &pending);
                    for (&ch, covered) in pending.iter().zip(flags) {
                        if covered {
                            checked.insert((selected, ch), true);
                        }
                    }
                }
            }
        }
        for ch in text.chars() {
            if checked.get(&(selected, ch)) == Some(&false) {
                report(loc, ch, family, weight, italic);
            }
        }
    };
    visit_text_runs(course, |loc, text, family, weight, italic| {
        scan(Some(loc), text, family, weight, italic);
    });
    for (key, text) in &course.strings {
        let loc = Location {
            slide: None,
            layer: None,
            object: Some(format!("strings/{key}")),
            field: key.clone(),
        };
        scan(Some(&loc), text, "Inter", 400, false);
    }
    for text in extra {
        scan(None, text, "Inter", 400, false);
    }
}

/// The index of the face in `bytes` matching `face`'s family, style and
/// weight, as [`coursecraft_media::font_collection_info`] reports it.
fn matching_face_index(bytes: &[u8], face: &FontFace) -> Option<u32> {
    let faces = coursecraft_media::font_collection_info(bytes).ok()?;
    let style_of = |style: coursecraft_media::FontFileStyle| match style {
        coursecraft_media::FontFileStyle::Regular => FontStyle::Regular,
        coursecraft_media::FontFileStyle::Bold => FontStyle::Bold,
        coursecraft_media::FontFileStyle::Italic => FontStyle::Italic,
        coursecraft_media::FontFileStyle::BoldItalic => FontStyle::BoldItalic,
    };
    Some(coursecraft_media::font::collection_face_index(
        &faces,
        &face.family,
        Some(face.weight_value()),
        |style| style_of(style) == face.style,
    ))
}

/// SVG family lists lack glyph coverage. Preserve these faces intact.
fn author_subset(
    course: &Course,
    family: &str,
    bytes: &[u8],
    svg_fonts: &[coursecraft_media::SvgFontListUse],
    media: &[(String, Arc<[u8]>)],
) -> Result<Option<Vec<u8>>, ()> {
    let Ok(font) = skrifa::FontRef::new(bytes) else {
        return Ok(None);
    };
    if !may_subset(&font)
        || needs_whole_font(bytes, 0)
        || svg_fonts
            .iter()
            .flat_map(|list| &list.families)
            .any(|name| name.trim().eq_ignore_ascii_case(family.trim()))
    {
        return Ok(None);
    }
    let Some(chars) = author_face_chars(course, family, bytes, media) else {
        return Ok(None);
    };
    if chars.is_empty() {
        return Ok(None);
    }
    subset_face(bytes, 0, &chars).map(Some).ok_or(())
}

/// The run visitor omits caps styling, so include both displayed variants.
/// Arbitrary text substitutions and learner input require the full face.
fn author_face_chars(
    course: &Course,
    family: &str,
    bytes: &[u8],
    media: &[(String, Arc<[u8]>)],
) -> Option<Vec<char>> {
    use coursecraft_course::{
        ObjectKind, QuestionKind, ValueKind, builtin_variable_kind, variable_reference_name,
        variable_reference_spans,
    };
    let labels = languages::shown_labels(course);
    let label = |key: &str| languages::label_in_all(course, &labels, key);
    let mut seen = std::collections::BTreeSet::new();
    let mut unbounded = false;
    let mut push_text = |text: &str| {
        seen.extend(text.chars().filter(|ch| !ch.is_control()));
        for span in variable_reference_spans(text) {
            let name = variable_reference_name(&text[span]);
            let kind = builtin_variable_kind(name).or_else(|| {
                course
                    .variables
                    .iter()
                    .find(|v| v.name == name)
                    .map(|v| v.value.kind())
            });
            match kind {
                Some(ValueKind::Number) => seen.extend("-0123456789.,:%".chars()),
                Some(ValueKind::Bool) => seen.extend("truefalse".chars()),
                Some(ValueKind::Text) | None => unbounded = true,
            }
        }
    };
    let target = family.trim();
    // The player's font draws titles, notes, labels and lists in every language and
    // whatever a variable holds: keep all of it.
    if course
        .theme
        .player_font()
        .is_some_and(|font| font.eq_ignore_ascii_case(target))
    {
        return None;
    }
    let real_open_sans = course
        .fonts
        .iter()
        .any(|face| face.family.trim().eq_ignore_ascii_case("Open Sans"));
    let theme_body = {
        let raw = course.theme.font.trim();
        if !raw.is_empty() && (real_open_sans || !raw.eq_ignore_ascii_case("Open Sans")) {
            raw
        } else {
            "Inter"
        }
    };
    let is_target = |fam: &str| fam.trim().eq_ignore_ascii_case(target);
    coursecraft_course::visit_text_runs(course, |_, text, run_family, _, _| {
        if is_target(run_family) {
            push_text(text);
        }
    });
    // Captions drawn in a custom caption font.
    let mut missing_caption = false;
    if course
        .player
        .caption_style
        .font
        .as_deref()
        .is_some_and(is_target)
    {
        let mut vtt_paths = Vec::new();
        visit_course_media(course, MediaScope::Publishable, &mut |r| {
            if r.role == MediaRole::Caption {
                let src = r.src.trim();
                if !src.is_empty() {
                    vtt_paths.push(src.to_owned());
                }
            }
        });
        for src in vtt_paths {
            if let Some((_, vtt_bytes)) = media.iter().find(|(p, _)| p == &src) {
                push_text(&String::from_utf8_lossy(vtt_bytes));
            } else {
                // Caption file not available at subset time: keep the full font.
                missing_caption = true;
            }
        }
    }
    drop(push_text);
    let mut texts = Vec::new();
    collect_marker_and_variable_text(course, &mut texts);
    for text in course.strings.values().chain(&texts) {
        seen.extend(text.chars().filter(|ch| !ch.is_control()));
    }
    if missing_caption {
        unbounded = true;
    }
    // Learner-typed input and dynamic question digits/labels.
    for slide in course
        .slides()
        .chain(&course.masters)
        .chain(course.banks.iter().flat_map(|b| &b.slides))
    {
        if is_target(theme_body)
            && slide
                .objects
                .iter()
                .chain(slide.layers.iter().flat_map(|l| &l.objects))
                .any(|o| matches!(o.kind, ObjectKind::TextEntry { .. }))
        {
            unbounded = true;
        }
        if let Some(q) = &slide.question {
            let answer_family = q
                .answer_style
                .as_ref()
                .map(|s| s.font.trim())
                .filter(|f| {
                    !f.is_empty() && (real_open_sans || !f.eq_ignore_ascii_case("Open Sans"))
                })
                .unwrap_or(theme_body);
            if is_target(answer_family) {
                match q.kind {
                    QuestionKind::FillIn | QuestionKind::ShortAnswer | QuestionKind::Essay => {
                        unbounded = true;
                    }
                    QuestionKind::Numeric => {
                        seen.extend("-0123456789.,+eE ".chars());
                        seen.extend(label("fillInPlaceholder").chars());
                    }
                    QuestionKind::Sequence => {
                        seen.extend("0123456789.".chars());
                        seen.extend(list_words(q, &label("choosePlaceholder")));
                    }
                    QuestionKind::Matching => {
                        seen.extend(label("choosePlaceholder").chars());
                    }
                    QuestionKind::WordBank => {
                        seen.insert('_');
                    }
                    _ => {}
                }
            }
            if is_target(theme_body) {
                if names_the_right_answer(q) {
                    seen.extend(label("correctAnswer").chars());
                }
                let texts = right_answer_text(slide, q);
                // A variable in an answer can hold any text.
                unbounded |= texts.contains('%');
                seen.extend(texts.chars().filter(|ch| !ch.is_control()));
            }
        }
    }
    if unbounded || seen.len() > 30_000 {
        return None;
    }
    let has_smcp = coursecraft_media::text_metrics::font_small_caps_info(bytes).has_smcp;
    for ch in seen.iter().copied().collect::<Vec<_>>() {
        seen.extend(ch.to_uppercase());
        if has_smcp
            && ch.is_lowercase()
            && let Some(sc) = coursecraft_media::text_metrics::smcp_encoded_char(bytes, ch)
        {
            seen.insert(sc);
        }
    }
    Some(seen.into_iter().collect())
}

/// The characters of `words` when `q` is a sequence whose places are picked from lists.
fn list_words(q: &coursecraft_course::Question, words: &str) -> Vec<char> {
    if q.ranks_with_lists() {
        words.chars().collect()
    } else {
        Vec::new()
    }
}

/// Whether answer review writes the right answer of `q` beside a wrong one.
fn names_the_right_answer(q: &coursecraft_course::Question) -> bool {
    use coursecraft_course::QuestionKind;
    matches!(
        q.kind,
        QuestionKind::FillIn
            | QuestionKind::Numeric
            | QuestionKind::Matching
            | QuestionKind::Sequence
            | QuestionKind::WordBank
            | QuestionKind::DragDrop
    )
}

/// Everything the lines with the right answer can show in answer review. They use the theme's
/// body font, whatever font the answers themselves are in.
fn right_answer_text(
    slide: &coursecraft_course::Slide,
    q: &coursecraft_course::Question,
) -> String {
    use coursecraft_course::QuestionKind;
    let mut out = String::new();
    match q.kind {
        QuestionKind::FillIn => out.extend(q.accepted.iter().map(String::as_str)),
        QuestionKind::Numeric => {
            out.push(',');
            for answer in &q.numeric_answers {
                out.push_str(&answer.shown());
                out.push_str(&answer.shown_in(true));
            }
        }
        QuestionKind::Matching => out.extend(q.pairs.iter().map(|pair| pair.right.as_str())),
        QuestionKind::Sequence => out.extend(q.choices.iter().map(|c| c.text.as_str())),
        QuestionKind::WordBank => out.extend(q.word_bank_blanks()),
        QuestionKind::DragDrop => {
            out.push_str("\u{2192};");
            let ids = q
                .drag_items
                .iter()
                .flat_map(|drag| [Some(&drag.item), drag.target.as_ref()])
                .flatten();
            for (object, _) in ids.filter_map(|id| slide.object(id)) {
                out.push_str(&object.name);
                out.extend(object.description.as_deref());
                out.extend(coursecraft_course::object_words(&object.kind));
                if let coursecraft_course::ObjectKind::Image { alt, .. } = &object.kind {
                    out.push_str(alt);
                }
            }
        }
        _ => return out,
    }
    out.push_str("0123456789. ");
    out
}

fn be_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    bytes
        .get(offset..offset.checked_add(2)?)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    bytes
        .get(offset..offset.checked_add(4)?)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Offset of face `face_index`'s table directory inside `bytes` (past a
/// collection header when present).
fn sfnt_offset(bytes: &[u8], face_index: u32) -> Option<usize> {
    if bytes.starts_with(b"ttcf") {
        let at = 12usize.checked_add((face_index as usize).checked_mul(4)?)?;
        be_u32(bytes, at).map(|o| o as usize)
    } else {
        Some(0)
    }
}

/// Skera drops AAT and legacy kerning. GPOS can position marks alone,
/// and even its kern feature need not duplicate every legacy pair.
fn needs_whole_font(bytes: &[u8], face_index: u32) -> bool {
    [b"morx", b"mort", b"kerx", b"kern"]
        .iter()
        .any(|tag| font_has_table(bytes, face_index, tag))
}

/// True when the face carries any shaping table subsetting would drop:
/// OpenType `GSUB`/`GPOS`, Apple AAT `morx`/`mort`/`kerx`, or `GDEF`.
#[cfg(test)]
fn font_has_shaping_table(bytes: &[u8], face_index: u32) -> bool {
    [b"GSUB", b"GPOS", b"morx", b"mort", b"kerx", b"GDEF"]
        .iter()
        .any(|tag| font_has_table(bytes, face_index, tag))
}

fn font_has_table(bytes: &[u8], face_index: u32, tag: &[u8; 4]) -> bool {
    let Some(base) = sfnt_offset(bytes, face_index) else {
        return false;
    };
    let Some(count) = be_u16(bytes, base.saturating_add(4)) else {
        return false;
    };
    (0..usize::from(count)).any(|i| {
        let at = base.saturating_add(12).saturating_add(i.saturating_mul(16));
        bytes.get(at..at.saturating_add(4)) == Some(tag.as_slice())
    })
}

/// Every table record of the face points inside `bytes`. Hostile or
/// truncated faces that fail this are never handed to the subsetter.
fn tables_within_bounds(bytes: &[u8], face_index: u32) -> bool {
    let Some(base) = sfnt_offset(bytes, face_index) else {
        return false;
    };
    let Some(count) = be_u16(bytes, base.saturating_add(4)) else {
        return false;
    };
    (0..usize::from(count)).all(|i| {
        let at = base.saturating_add(12).saturating_add(i.saturating_mul(16));
        match (
            be_u32(bytes, at.saturating_add(8)),
            be_u32(bytes, at.saturating_add(12)),
        ) {
            (Some(offset), Some(len)) => offset
                .checked_add(len)
                .is_some_and(|end| (end as usize) <= bytes.len()),
            _ => false,
        }
    })
}

/// Subset the face at `face_index` to glyph 0 plus the glyphs the editor's
/// shaping can reach from `chars`, with skera (M106 s9, M12): GSUB/GPOS/
/// GDEF and the other shaping tables survive, and glyphs reachable only
/// through layout (ligatures, contextual and joining forms, Indic
/// conjuncts, `palt`/`vert` alternates) are kept by closure over the
/// default layout features. `None` when the face does not parse, maps none
/// of the characters, a table range runs past the input, subsetting fails,
/// or a character the face draws is lost in the result; the caller embeds
/// the whole face then.
pub(crate) fn subset_face(bytes: &[u8], face_index: u32, chars: &[char]) -> Option<Vec<u8>> {
    subset_with_plan(bytes, face_index, chars, |_| {})
}

fn subset_with_plan(
    bytes: &[u8],
    face_index: u32,
    chars: &[char],
    inspect: impl FnOnce(&skera::Plan),
) -> Option<Vec<u8>> {
    use read_fonts::collections::IntSet;
    use read_fonts::types::{NameId, Tag};
    use skrifa::MetadataProvider as _;
    use skrifa::raw::TableProvider as _;
    if chars.len() > 30_000 {
        return None;
    }
    let font = skrifa::FontRef::from_index(bytes, face_index).ok()?;
    font.maxp().ok()?;
    let charmap = font.charmap();
    let mut mapped: Vec<char> = Vec::new();
    for ch in chars {
        if !mapped.contains(ch) && charmap.map(*ch).is_some_and(|gid| gid.to_u32() != 0) {
            mapped.push(*ch);
        }
    }
    if mapped.is_empty() || !tables_within_bounds(bytes, face_index) {
        return None;
    }
    let read_font = read_fonts::FontRef::from_index(bytes, face_index).ok()?;
    let unicodes: IntSet<u32> = mapped.iter().map(|ch| u32::from(*ch)).collect();
    let mut layout_features: IntSet<Tag> = skera::DEFAULT_LAYOUT_FEATURES.iter().copied().collect();
    layout_features.insert(Tag::new(b"smcp"));
    let plan = skera::Plan::new(
        &IntSet::empty(),
        &unicodes,
        &read_font,
        skera::SubsetFlags::default(),
        &IntSet::empty(),
        &IntSet::all(),
        &layout_features,
        &IntSet::<NameId>::all(),
        &IntSet::all(),
    );
    inspect(&plan);
    let subset = skera::subset_font(&read_font, &plan).ok()?;
    // The result must still draw every character the face drew before.
    let check = skrifa::FontRef::new(&subset).ok()?;
    let check_charmap = check.charmap();
    for ch in &mapped {
        if !check_charmap.map(*ch).is_some_and(|gid| gid.to_u32() != 0) {
            return None;
        }
    }
    Some(subset)
}

/// A Unicode cmap table (platform 3, encoding 10, format 12) mapping each
/// character to `gid`, merging runs of consecutive characters and glyphs.
#[cfg(test)]
fn build_cmap_format12(mappings: &[(char, u32)]) -> Option<Vec<u8>> {
    let mut sorted: Vec<(u32, u32)> = mappings
        .iter()
        .map(|(ch, gid)| (u32::from(*ch), *gid))
        .collect();
    sorted.sort_unstable();
    sorted.dedup_by_key(|(ch, _)| *ch);
    if sorted.is_empty() {
        return None;
    }
    let mut groups: Vec<(u32, u32, u32)> = Vec::new();
    for (ch, gid) in sorted {
        match groups.last_mut() {
            Some((start, end, start_gid))
                if ch == *end + 1 && gid == *start_gid + (ch - *start) =>
            {
                *end = ch;
            }
            _ => groups.push((ch, ch, gid)),
        }
    }
    let sub_len = 16u32.checked_add((groups.len() as u32).checked_mul(12)?)?;
    let mut out = Vec::new();
    out.extend(0u16.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend(3u16.to_be_bytes());
    out.extend(10u16.to_be_bytes());
    out.extend(12u32.to_be_bytes());
    out.extend(12u16.to_be_bytes());
    out.extend(0u16.to_be_bytes());
    out.extend(sub_len.to_be_bytes());
    out.extend(0u32.to_be_bytes());
    out.extend(u32::try_from(groups.len()).ok()?.to_be_bytes());
    for (start, end, start_gid) in groups {
        out.extend(start.to_be_bytes());
        out.extend(end.to_be_bytes());
        out.extend(start_gid.to_be_bytes());
    }
    Some(out)
}

#[cfg(test)]
fn table_checksum(bytes: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in bytes.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(word));
    }
    sum
}

/// Rebuild the single-face font `subset` with `cmap` spliced into its table
/// directory, recomputing checksums and the head adjustment.
#[cfg(test)]
fn rebuild_font_with_cmap(subset: &[u8], cmap: Vec<u8>) -> Option<Vec<u8>> {
    let scalar: [u8; 4] = subset.get(0..4)?.try_into().ok()?;
    if scalar == *b"ttcf" {
        return None;
    }
    let count = usize::from(be_u16(subset, 4)?);
    let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for i in 0..count {
        let at = 12usize.checked_add(i.checked_mul(16)?)?;
        let tag: [u8; 4] = subset.get(at..at.checked_add(4)?)?.try_into().ok()?;
        let offset = be_u32(subset, at.checked_add(8)?)? as usize;
        let len = be_u32(subset, at.checked_add(12)?)? as usize;
        let data = subset.get(offset..offset.checked_add(len)?)?;
        tables.push((tag, data.to_vec()));
    }
    tables.retain(|(tag, _)| tag != b"cmap");
    tables.push((*b"cmap", cmap));
    for (tag, data) in &mut tables {
        if tag == b"head" {
            if data.len() < 54 {
                return None;
            }
            data[8..12].fill(0);
        }
    }
    tables.sort_by_key(|(tag, _)| *tag);
    let n = tables.len();
    let entry_selector = (usize::BITS - n.leading_zeros()) as u16 - 1;
    let search_range = 16u16.checked_mul(1u16 << entry_selector)?;
    let range_shift = (16 * n).checked_sub(usize::from(search_range))? as u16;
    let header_len = 12usize.checked_add(n.checked_mul(16)?)?;
    let mut offsets: Vec<u32> = Vec::with_capacity(n);
    let mut cursor = header_len;
    for (_, data) in &tables {
        cursor = cursor.checked_add(3)? & !3;
        offsets.push(u32::try_from(cursor).ok()?);
        cursor = cursor.checked_add(data.len())?;
    }
    let total = cursor.checked_add(3)? & !3;
    let mut out = vec![0u8; total];
    out[0..4].copy_from_slice(&scalar);
    out[4..6].copy_from_slice(&(n as u16).to_be_bytes());
    out[6..8].copy_from_slice(&search_range.to_be_bytes());
    out[8..10].copy_from_slice(&entry_selector.to_be_bytes());
    out[10..12].copy_from_slice(&range_shift.to_be_bytes());
    let mut head_offset: Option<usize> = None;
    for (i, ((tag, data), offset)) in tables.iter().zip(offsets.iter()).enumerate() {
        let at = 12 + i * 16;
        out[at..at + 4].copy_from_slice(tag);
        out[at + 4..at + 8].copy_from_slice(&table_checksum(data).to_be_bytes());
        out[at + 8..at + 12].copy_from_slice(&offset.to_be_bytes());
        out[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        let start = *offset as usize;
        out[start..start + data.len()].copy_from_slice(data);
        if tag == b"head" {
            head_offset = Some(start);
        }
    }
    let adjustment = 0xb1b0_afbau32.wrapping_sub(table_checksum(&out));
    let head = head_offset?;
    out[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    Some(out)
}

/// Auto-embed installed font faces used by `course` that are not yet in
/// `course.fonts`, respecting embedding permissions.
///
/// For any font that could not be embedded (restricted, missing, or unreadable),
/// adds `"Learners without <font> will see Inter."` to `warnings`, followed by
/// `"Font licences are your responsibility."` when any font was embedded or warned.
#[must_use]
pub fn auto_embed_fonts(
    course: &Course,
    provider: Option<&dyn PublishFontProvider>,
) -> AutoEmbedResult {
    auto_embed_fonts_with_media(course, &[], provider)
}

/// Auto-embed installed font faces used by `course` text and publishable SVG
/// pictures in `media` that are not yet in `course.fonts`, respecting embedding
/// permissions and `MAX_FONT_FACES`.
#[must_use]
pub fn auto_embed_fonts_with_media(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    provider: Option<&dyn PublishFontProvider>,
) -> AutoEmbedResult {
    // Keep masters pinned by review comments too so review-copy publishing has their fonts;
    // non-review packages prune unused masters and their fonts in `published_view`.
    let commented: Vec<&str> = course
        .comments
        .iter()
        .map(|c| c.slide_id.as_str())
        .collect();
    let played = course.without_unused_masters(&commented);
    let svg_fonts = collect_svg_font_lists_with_media(&played, media);
    let mut state = EmbedState::new(course);

    for (family, weight, italic) in collect_used_font_weights(&played) {
        let family_in_course = state.has_family(&family);
        match state.try_embed_face(provider, &family, weight, italic, &svg_fonts, media) {
            EmbedAttempt::AlreadyPresent | EmbedAttempt::Embedded => {}
            EmbedAttempt::NotEmbeddable | EmbedAttempt::Missing => {
                if !family_in_course {
                    push_unique_ci(&mut state.unembedded_families, &family);
                }
            }
        }
    }

    for list in &svg_fonts {
        let mut resolved = false;
        let mut first_unavailable: Option<String> = None;
        for family in &list.families {
            let family_in_course = state.has_family(family);
            match state.try_embed_face(
                provider,
                family,
                list.weight,
                list.italic,
                &svg_fonts,
                media,
            ) {
                EmbedAttempt::AlreadyPresent | EmbedAttempt::Embedded => {
                    resolved = true;
                    break;
                }
                EmbedAttempt::NotEmbeddable => {
                    if family_in_course {
                        resolved = true;
                    } else {
                        first_unavailable = first_unavailable.or_else(|| Some(family.clone()));
                    }
                    break;
                }
                EmbedAttempt::Missing => {
                    if family_in_course {
                        resolved = true;
                        break;
                    }
                    first_unavailable = first_unavailable.or_else(|| Some(family.clone()));
                }
            }
        }
        if !resolved
            && !list.has_svg_fallback
            && let Some(first) = first_unavailable
        {
            push_unique_ci(&mut state.unembedded_families, &first);
        }
    }

    state.embed_fallback_faces_and_labels(media, provider);

    let mut warnings: Vec<_> = state
        .unembedded_families
        .into_iter()
        .map(FontWarning::Missing)
        .chain(state.fallback_warnings)
        .collect();
    if !state.embedded_families.is_empty()
        || !state.fallback_files.is_empty()
        || !warnings.is_empty()
    {
        warnings.push(FontWarning::Licences);
    }

    AutoEmbedResult {
        course: state.course,
        embedded_files: state.embedded_files,
        embedded_families: state.embedded_families,
        fallback_files: state.fallback_files,
        warnings: warnings.iter().map(ToString::to_string).collect(),
        warning_details: warnings,
    }
}
