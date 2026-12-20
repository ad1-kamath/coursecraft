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
mod progress;
mod transcode;

#[cfg(not(target_arch = "wasm32"))]
pub use cache::{CachedTranscoder, default_cache_dir};
pub use coursecraft_codecs::{Encoded, OutputQuality};
pub use progress::{PublishPhase, PublishProgress};
pub use transcode::{
    DefaultTranscoder, MEDIA_KEYS, MediaTranscoder, TranscodeJob, estimate_package,
    rewrite_media_srcs,
};

use progress::{Tracker, ZIP_WEIGHT};

#[cfg(test)]
mod m85_compression_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod transcode_tests;

/// Root marker naming the package standard. Missing means SCORM 1.2.
pub const PACKAGE_MARKER: &str = "coursecraft-package.json";

/// A package standard: SCORM, one of the xAPI flavors, LTI, or standalone Web.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageStandard {
    Scorm(Standard),
    Xapi(Flavor),
    /// An LTI 1.3 package for the CourseCraft LTI server: the SCORM 1.2 file
    /// set without a manifest, plus a `{"standard":"lti"}` marker.
    Lti,
    /// A standalone web package for any static host: the SCORM 1.2 file set
    /// without a manifest, plus a `{"standard":"web"}` marker.
    Web,
}

/// The id the launch page and the marker file give a package standard.
fn standard_id(standard: PackageStandard) -> &'static str {
    match standard {
        PackageStandard::Scorm(standard) => standard.as_id(),
        PackageStandard::Xapi(flavor) => flavor.as_id(),
        PackageStandard::Lti => "lti",
        PackageStandard::Web => "web",
    }
}

/// `html` with `<meta name="coursecraft-standard" content="{id}">` placed just before
/// `</head>`, or `None` when the page is not UTF-8 or has no `</head>` (the player
/// then falls back to fetching the marker file).
fn inject_standard_meta(html: &[u8], id: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(html).ok()?;
    // ASCII lowercasing keeps byte offsets, so the index is valid in `text`.
    let at = text.to_ascii_lowercase().find("</head>")?;
    let (before, after) = text.split_at_checked(at)?;
    let tag = format!(
        "<meta name=\"{}\" content=\"{id}\">\n",
        coursecraft_xapi::STANDARD_META_NAME
    );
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
/// tag and the course language/direction on its `<html>` tag, every other file
/// is shared unchanged.
fn launch_page_bytes(
    file: &PackageFile,
    standard: PackageStandard,
    language: Option<&str>,
) -> Arc<[u8]> {
    if file.path == "index.html" {
        let with_language =
            inject_language_dir(&file.bytes, language).unwrap_or_else(|| file.bytes.to_vec());
        inject_standard_meta(&with_language, standard_id(standard))
            .map_or_else(|| Arc::from(with_language), Arc::from)
    } else {
        Arc::clone(&file.bytes)
    }
}

/// The `adlcp:masteryscore` a SCORM manifest declares, if any.
///
/// None for a course that tracks slides viewed only, and for SCORM 1.2 in a
/// completed/incomplete status mode: that mode never reports passed or failed, so
/// a mastery score would promise a result the LMS never gets. `Auto` and the
/// passed modes keep it. The mode is read from the course's last publish
/// settings, the same place the runtime reads it from.
fn scorm_mastery_score(course: &Course, standard: Standard) -> Option<u8> {
    let completion_status_mode = matches!(standard, Standard::Scorm12)
        && course.editor.last_publish.as_ref().is_some_and(|p| {
            matches!(
                p.lms_status,
                coursecraft_course::LmsStatus::CompletedIncomplete
                    | coursecraft_course::LmsStatus::CompletedFailed
            )
        });
    let slides_only = course.tracking.slides_viewed.is_some() && course.tracking.quiz.is_none();
    if slides_only || completion_status_mode {
        None
    } else {
        course.quiz.map(|q| q.passing_percent)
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
    build_package_entries(input, standard, web_folder, &tracker, false)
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
    let files = build_package_entries(input, standard, web_folder, &tracker, true)?;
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

fn build_package_entries(
    input: &PackageInput<'_>,
    standard: PackageStandard,
    web_folder: &WebFolderFiles<'_>,
    tracker: &Tracker<'_>,
    zip_follows: bool,
) -> Result<Vec<PackageFile>, PublishError> {
    let course = input.course;
    let input_course_json = input.course_json;
    let player_files = input.player_files;
    let media = input.media;
    tracker.check()?;
    tracker.report(PublishPhase::Collecting, 0, 0, None, 0.0);

    // 1. Validate player files and check for index.html.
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
        let bytes = launch_page_bytes(player_file, standard, course.language.as_deref());
        files.push(PackageFile {
            path: player_file.path.clone(),
            bytes,
        });
    }

    if !has_index {
        return Err(PublishError::MissingIndexHtml);
    }

    // 2. course.json. Templates and feedback layouts are authoring-only and never published. It is added after the
    // media, which may rename files. External LRS settings are kept only for SCORM 1.2,
    // SCORM 2004, and Web when enabled and valid (with activity_id_base filled in if empty),
    // and stripped otherwise.
    let course_json = prepare_published_course_json(course, input_course_json, standard);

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
    let mut usage: HashMap<&str, transcode::Usage> = HashMap::new();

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
        usage.entry(r.src).or_default().add(r.role, &r.owner);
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
            MediaOwner::Resource { id, .. } => resource_refs.push((id, r.src)),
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
    let role_of = |src: &str| {
        if in_web_folder(src) {
            return None;
        }
        usage.get(src).and_then(|u| u.transcode_role(&quality))
    };
    let work_bytes: f64 = entries
        .iter()
        .filter(|e| role_of(e.src).is_some())
        .map(|e| e.bytes.len() as f64)
        .sum();
    if zip_follows {
        let zip_bytes: f64 = entries
            .iter()
            .map(|e| e.bytes.len() as f64)
            .chain(files.iter().map(|f| f.bytes.len() as f64))
            .sum::<f64>()
            * ZIP_WEIGHT;
        let total = work_bytes + zip_bytes;
        let share = if total > 0.0 { work_bytes / total } else { 0.0 };
        tracker.set_span(0.0, share as f32);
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
    let mut renamed: HashMap<String, String> = HashMap::new();
    let default_transcoder = DefaultTranscoder;
    let transcoder: &dyn MediaTranscoder = input.transcoder.unwrap_or(&default_transcoder);
    let never = || false;
    let cancel: &dyn Fn() -> bool = tracker.cancel_fn().unwrap_or(&never);
    let total = entries.len();
    let mut done_bytes = 0.0f64;
    for (index, entry) in entries.into_iter().enumerate() {
        tracker.check()?;
        let Some(role) = role_of(entry.src) else {
            files.push(PackageFile {
                path: format!("media/{}", entry.src),
                bytes: entry.bytes,
            });
            continue;
        };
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
        report(0.0);
        let item_quality = usage
            .get(entry.src)
            .map_or(quality, |u| u.effective_quality(&quality));
        let job = TranscodeJob {
            src: entry.src,
            role,
            bytes: &entry.bytes,
            quality: &item_quality,
            slide_long_side,
            progress: &report,
            cancel,
        };
        let encoded = transcoder
            .transcode(&job)?
            .filter(|e| e.bytes.len() < entry.bytes.len());
        done_bytes += len;
        tracker.report(
            PublishPhase::Transcoding,
            index.saturating_add(1),
            total,
            Some(entry.src),
            local(1.0),
        );
        let Some(encoded) = encoded else {
            files.push(PackageFile {
                path: format!("media/{}", entry.src),
                bytes: entry.bytes,
            });
            continue;
        };
        let resource = usage.get(entry.src).is_some_and(|u| u.resource);
        let new_src = if transcode::same_extension(entry.src, encoded.ext) && !resource {
            entry.src.to_owned()
        } else if let Some(name) = new_media_name(entry.src, encoded.ext, &mut taken, &web_prefixes)
        {
            renamed.insert(entry.src.to_owned(), name.clone());
            name
        } else {
            // No free name: the original ships under its own path.
            files.push(PackageFile {
                path: format!("media/{}", entry.src),
                bytes: entry.bytes,
            });
            continue;
        };
        if resource {
            files.push(PackageFile {
                path: format!("media/{}", entry.src),
                bytes: entry.bytes,
            });
        }
        files.push(PackageFile {
            path: format!("media/{new_src}"),
            bytes: Arc::from(encoded.bytes),
        });
    }

    let course_json = if renamed.is_empty() {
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
            let (move_on, mastery_score) = if course.tracking.is_default() {
                (MoveOn::Auto, course.quiz.map(|q| q.passing_percent))
            } else {
                match (&course.tracking.slides_viewed, &course.tracking.quiz) {
                    (Some(_), None) => (MoveOn::Completed, None),
                    (None, Some(_)) => match course.quiz {
                        Some(q) => (MoveOn::Passed, Some(q.passing_percent)),
                        None => (MoveOn::Completed, None),
                    },
                    (Some(_), Some(_)) => (
                        MoveOn::CompletedOrPassed,
                        course.quiz.map(|q| q.passing_percent),
                    ),
                    (None, None) => (MoveOn::Auto, course.quiz.map(|q| q.passing_percent)),
                }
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
        PackageStandard::Web => {
            files.push(PackageFile {
                path: PACKAGE_MARKER.to_string(),
                bytes: Arc::from(b"{\"standard\":\"web\"}".as_slice()),
            });
        }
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
    course: &Course,
    input_course_json: &str,
    standard: PackageStandard,
) -> String {
    let needs_lrs_change = course
        .editor
        .last_publish
        .as_ref()
        .and_then(|p| p.external_lrs.as_ref())
        .is_some_and(|lrs| {
            !supports_external_lrs(standard)
                || !lrs.is_active_and_valid()
                || lrs.endpoint.trim() != lrs.endpoint
                || lrs.key.trim() != lrs.key
                || lrs.activity_id_base.trim() != lrs.activity_id_base
                || lrs.activity_id_base.trim().is_empty()
        });
    if course.templates.is_empty() && course.feedback_layouts.is_none() && !needs_lrs_change {
        return input_course_json.to_owned();
    }
    let mut published = course.clone();
    published.templates.clear();
    published.feedback_layouts = None;
    if let Some(lp) = published.editor.last_publish.as_mut()
        && let Some(lrs) = lp.external_lrs.as_mut()
    {
        if supports_external_lrs(standard) && lrs.is_active_and_valid() {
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

/// Optional provider of installed fonts for auto-embedding at publish.
pub trait PublishFontProvider {
    fn lookup_font(&self, family: &str, style: FontStyle) -> PublishFontLookup;

    /// The installed face of `family` closest to `weight` (`100..=900`). Defaults
    /// to the regular or bold face.
    fn lookup_font_weighted(&self, family: &str, weight: u16, italic: bool) -> PublishFontLookup {
        self.lookup_font(family, font_style_for(weight >= 600, italic))
    }
}

/// Result of auto-embedding installed fonts used by a course before packaging.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoEmbedResult {
    pub course: Course,
    pub embedded_files: Vec<(FontFace, Vec<u8>)>,
    pub embedded_families: Vec<String>,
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
    used_paths: HashSet<String>,
    embedded_files: Vec<(FontFace, Vec<u8>)>,
    embedded_families: Vec<String>,
    unembedded_families: Vec<String>,
}

impl EmbedState {
    fn new(course: &Course) -> Self {
        let used_paths = course
            .fonts
            .iter()
            .map(|f| f.src.to_ascii_lowercase())
            .collect();
        Self {
            course: course.clone(),
            used_paths,
            embedded_files: Vec::new(),
            embedded_families: Vec::new(),
            unembedded_families: Vec::new(),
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
    let mut state = EmbedState::new(course);

    for (family, weight, italic) in collect_used_font_weights(course) {
        let family_in_course = state.has_family(&family);
        match state.try_embed_face(provider, &family, weight, italic) {
            EmbedAttempt::AlreadyPresent | EmbedAttempt::Embedded => {}
            EmbedAttempt::NotEmbeddable | EmbedAttempt::Missing => {
                if !family_in_course {
                    push_unique_ci(&mut state.unembedded_families, &family);
                }
            }
        }
    }

    for list in collect_svg_font_lists_with_media(course, media) {
        let mut resolved = false;
        let mut first_unavailable: Option<String> = None;
        for family in &list.families {
            let family_in_course = state.has_family(family);
            match state.try_embed_face(provider, family, list.weight, list.italic) {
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

    let mut warnings: Vec<String> = state
        .unembedded_families
        .into_iter()
        .map(|family| format!("Learners without {family} will see Inter."))
        .collect();
    if !state.embedded_families.is_empty() || !warnings.is_empty() {
        warnings.push("Font licences are your responsibility.".to_owned());
    }

    AutoEmbedResult {
        course: state.course,
        embedded_files: state.embedded_files,
        embedded_families: state.embedded_families,
        warnings,
    }
}
