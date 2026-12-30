//! CourseCraft project format (L3).
//!
//! A `.ccraft` file is a zip holding `course.json` and the course's
//! `media/`. Opening one treats the file as hostile: entry counts, sizes and
//! paths are bounded and checked. No filesystem access; the app reads and
//! writes the bytes.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use std::collections::HashSet;
use std::io::{Read as _, Write as _};

use coursecraft_course::{CHECKS_FILE, Course, MAX_CHECKS_BYTES};

mod pack;
mod pack_svg;
pub use pack::{
    MAX_PACK_COURSE_BYTES, MAX_PACK_DESCRIPTION_BYTES, PACK_DESCRIPTION_FILE, PACK_EXTENSION,
    PACK_LIMITS, PackError, ThemePack, check_theme_pack, holds_theme_pack, is_bundled_font,
    is_safe_pack_media_name, is_theme_pack_path, new_pack_id, pack_media_key, read_theme_pack,
    write_theme_pack,
};
pub use pack_svg::{check_pack_svg_entry, is_safe_pack_svg_entry};
pub mod languages;
#[cfg(test)]
mod languages_tests;
#[cfg(test)]
mod m115_content_tests;
pub mod review_csv;
pub mod translation;
pub mod translation_csv;
pub mod xliff;
pub mod xliff2;

#[cfg(not(target_arch = "wasm32"))]
mod folder;
#[cfg(not(target_arch = "wasm32"))]
pub use folder::{
    COURSE_FILE, FOLDER_EXTENSION, FileRecord, FolderRecord, MEDIA_DIR, OpenedFolder, SaveHooks,
    SaveReport, changed_files, fast_hash64, fnv1a64, is_project_folder, open_project_folder,
    open_project_folder_with_limits, read_media_folder, save_project_folder,
    save_project_folder_with,
};
#[cfg(not(target_arch = "wasm32"))]
mod io;
#[cfg(not(target_arch = "wasm32"))]
pub use io::{
    OpenCcraftError, OpenedProject, ProjectSource, SaveCcraftError, contained_media_path,
    is_ccraft_path, media_dir_of, media_file_url, open_any_project, open_ccraft_file,
    open_ccraft_file_io, read_contained_media, read_sibling_checks, read_sibling_media,
    save_ccraft_atomic, write_course_json_atomic, write_file_atomic, write_sibling_checks,
    write_sibling_media,
};

#[cfg(test)]
mod folder_tests;
#[cfg(test)]
mod m110_s6_tests;
#[cfg(test)]
mod review_csv_guard_tests;
#[cfg(test)]
mod tests;

/// Maximum number of archive entries allowed when opening a project archive.
pub const MAX_ENTRIES: usize = 10_000;

/// Maximum uncompressed bytes across all entries in a project archive (4 GiB).
///
/// Only entries that are stored (not deflated) can use more than
/// [`MAX_DEFLATED_TOTAL_BYTES`]: a stored entry cannot expand, so it is no
/// decompression bomb.
pub const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Maximum uncompressed bytes permitted for a single entry (1 GiB).
pub const MAX_ENTRY_BYTES: u64 = 1024 * 1024 * 1024;

/// Maximum uncompressed bytes across all deflated entries (512 MiB).
pub const MAX_DEFLATED_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

/// Maximum uncompressed bytes permitted for a single deflated entry (256 MiB).
pub const MAX_DEFLATED_ENTRY_BYTES: u64 = 256 * 1024 * 1024;

/// Whether a file is stored without deflating. Picture, video, audio, font,
/// archive and document files qualify: their formats are already compressed,
/// so deflating them again only costs time. Uncompressed WAV and AIFF audio
/// qualifies too, because long narration would otherwise hit the tighter caps
/// on deflated entries and the project could not be opened. The check is on
/// the extension, case-insensitive.
#[must_use]
pub fn is_precompressed(path: &str) -> bool {
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
    [
        "png", "jpg", "jpeg", "gif", "webp", "avif", "heic", "mp4", "m4v", "mov", "webm", "mkv",
        "mp3", "m4a", "aac", "ogg", "oga", "opus", "flac", "wav", "aif", "aiff", "woff", "woff2",
        "zip", "gz", "pdf", "docx", "pptx", "xlsx",
    ]
    .iter()
    .any(|known| ext.eq_ignore_ascii_case(known))
}

/// Zip write options for a file: stored when the format is already
/// compressed, deflated otherwise. A fixed timestamp keeps output
/// deterministic.
#[must_use]
pub fn zip_options_for(path: &str) -> zip::write::SimpleFileOptions {
    let method = if is_precompressed(path) {
        zip::CompressionMethod::Stored
    } else {
        zip::CompressionMethod::Deflated
    };
    zip::write::SimpleFileOptions::default()
        .compression_method(method)
        .last_modified_time(zip::DateTime::default())
}

/// Resource limits applied when reading a `.ccraft` project archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum number of entries permitted.
    pub max_entries: usize,
    /// Maximum total uncompressed bytes permitted across all entries.
    pub max_total_bytes: u64,
    /// Maximum uncompressed bytes permitted for any single entry.
    pub max_entry_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
            max_total_bytes: MAX_TOTAL_BYTES,
            max_entry_bytes: MAX_ENTRY_BYTES,
        }
    }
}

/// An open CourseCraft project holding its parsed course model and media files.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    /// The course document model parsed from `course.json`.
    pub course: Course,
    /// Media assets stored in the project, relative to `media/` with the prefix stripped.
    pub media: Vec<(String, Vec<u8>)>,
}

/// Project format errors. Every hostile or invalid input produces an error, never a panic.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FormatError {
    /// The file is a theme pack, which holds a look and no course.
    #[error("this is a theme pack, not a course")]
    ThemePack,
    /// The course would be written under a theme pack's file name.
    #[error("a course cannot be written to a theme pack's file name")]
    ThemePackName,
    /// Archive is missing the required `course.json` file.
    #[error("missing course.json")]
    MissingCourseJson,
    /// Failed to parse `course.json` into a [`Course`].
    #[error("invalid course.json: {0}")]
    CourseJson(String),
    /// An entry path is unsafe (e.g. contains `..`, leading slash, or drive letter).
    #[error("unsafe path: {0}")]
    UnsafePath(String),
    /// A duplicate entry was encountered.
    #[error("duplicate entry: {0}")]
    DuplicateEntry(String),
    /// Archive contains more entries than permitted.
    #[error("too many entries")]
    TooManyEntries,
    /// A single entry exceeds the maximum permitted byte size.
    #[error("entry too large: {0}")]
    EntryTooLarge(String),
    /// Total uncompressed size of archive entries exceeds the permitted maximum.
    #[error("archive too large")]
    TooLarge,
    /// Zip archive format error or decompression failure.
    #[error("zip error: {0}")]
    Zip(String),
}

impl From<zip::result::ZipError> for FormatError {
    fn from(err: zip::result::ZipError) -> Self {
        FormatError::Zip(err.to_string())
    }
}

impl From<std::io::Error> for FormatError {
    fn from(err: std::io::Error) -> Self {
        FormatError::Zip(err.to_string())
    }
}

impl From<serde_json::Error> for FormatError {
    fn from(err: serde_json::Error) -> Self {
        FormatError::CourseJson(err.to_string())
    }
}

/// Validate whether a relative path is safe for package inclusion and project archives.
///
/// Rejects empty paths, leading slashes, backslashes, colons (drive letters and
/// URL schemes), double quotes, control characters, and any segment that is empty, `.` or `..`.
#[must_use]
pub fn is_safe_relative_path(path: &str) -> bool {
    coursecraft_course::is_safe_media_path(path)
}

/// Save a course and its media files to a deterministic `.ccraft` zip archive.
///
/// Serialises `course` to `course.json` with a trailing newline, validates each
/// media path with [`is_safe_relative_path`], rejects duplicate media paths,
/// and stores media under `media/<path>`. Deflates text and stores media that is already
/// compressed (see [`is_precompressed`]). Uses a fixed
/// 1980-01-01 timestamp for deterministic output.
///
/// # Errors
/// Returns [`FormatError`] if JSON serialization fails, a media path is unsafe,
/// duplicate media paths are provided, or zip writing fails.
pub fn save_project<B: AsRef<[u8]>>(
    course: &Course,
    media: &[(String, B)],
) -> Result<Vec<u8>, FormatError> {
    // Size the buffer once so a 1 GB project is not copied again on every
    // doubling. Stored media is the bulk and stays its own size.
    let capacity = media
        .iter()
        .map(|(_, bytes)| bytes.as_ref().len().saturating_add(256))
        .fold(1 << 20, usize::saturating_add);
    let mut out = Vec::with_capacity(capacity);
    save_project_to(course, media, std::io::Cursor::new(&mut out))?;
    Ok(out)
}

/// Save a project straight into a seekable writer such as a file, without
/// holding the whole archive in memory. Same bytes as [`save_project`].
///
/// # Errors
/// Returns [`FormatError`] for the same reasons as [`save_project`], plus any
/// write error from `out`.
pub fn save_project_to<W: std::io::Write + std::io::Seek, B: AsRef<[u8]>>(
    course: &Course,
    media: &[(String, B)],
    out: W,
) -> Result<(), FormatError> {
    let mut course_json = course.to_json()?;
    course_json.push('\n');

    let mut seen_media = HashSet::new();
    for (path, _) in media {
        if !is_safe_relative_path(path) {
            return Err(FormatError::UnsafePath(path.clone()));
        }
        if !seen_media.insert(path.as_str()) {
            return Err(FormatError::DuplicateEntry(path.clone()));
        }
    }

    let mut writer = zip::ZipWriter::new(out);
    writer.start_file("course.json", zip_options_for("course.json"))?;
    writer.write_all(course_json.as_bytes())?;

    if let Some(checks_bytes) = coursecraft_course::serialize_accepted_checks(course) {
        writer.start_file(CHECKS_FILE, zip_options_for(CHECKS_FILE))?;
        writer.write_all(&checks_bytes)?;
    }

    for (path, bytes) in media {
        let zip_path = format!("media/{path}");
        writer.start_file(&zip_path, zip_options_for(path))?;
        writer.write_all(bytes.as_ref())?;
    }

    writer.finish()?;
    Ok(())
}

/// Read just the course out of a `.ccraft` without loading any media. Cheap
/// enough to describe many large files, for example a list of versions.
///
/// # Errors
/// Returns [`FormatError`] when the zip is unreadable or `course.json` is
/// missing or invalid.
pub fn read_course<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Course, FormatError> {
    let mut archive = zip::ZipArchive::new(reader)?;
    if archive.index_for_name(PACK_DESCRIPTION_FILE).is_some() {
        return Err(FormatError::ThemePack);
    }
    let file = archive
        .by_name("course.json")
        .map_err(|_| FormatError::MissingCourseJson)?;
    // course.json is deflated text, so keep the same bomb cap as a full open.
    let mut text = String::new();
    file.take(MAX_DEFLATED_ENTRY_BYTES)
        .read_to_string(&mut text)
        .map_err(|e| FormatError::Zip(format!("course.json: {e}")))?;
    Ok(Course::from_json(&text)?)
}

/// What [`verify_project`] found besides damage: facts that do not fail a save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerifyReport {
    /// Media the course points at that the archive does not hold, in sorted
    /// order. A web folder is listed as `web/<name>/`. Remote URLs and empty
    /// optional slots are not counted.
    pub missing_media: Vec<String>,
}

/// Check that a saved project is whole and can be opened again: the zip opens,
/// `course.json` parses, every entry reads to the end with its CRC matching,
/// and the sizes are within the limits [`open_project`] enforces. Entries are
/// streamed to a sink, so media is never held in memory. Used to verify a
/// file on disk before it replaces an earlier save.
///
/// # Errors
/// Returns [`FormatError`] naming the first problem found.
pub fn verify_project<R: std::io::Read + std::io::Seek>(reader: R) -> Result<(), FormatError> {
    verify_project_with_limits(reader, Limits::default())
}

/// [`verify_project`] with custom limits.
///
/// # Errors
/// Returns [`FormatError`] naming the first problem found.
pub fn verify_project_with_limits<R: std::io::Read + std::io::Seek>(
    reader: R,
    limits: Limits,
) -> Result<(), FormatError> {
    verify_project_report_with_limits(reader, limits).map(|_| ())
}

/// [`verify_project`] that also reports referenced media the archive lacks.
/// Missing media is not an error, because a course may be saved before all its
/// media is imported.
///
/// # Errors
/// Returns [`FormatError`] naming the first problem found.
pub fn verify_project_report<R: std::io::Read + std::io::Seek>(
    reader: R,
) -> Result<VerifyReport, FormatError> {
    verify_project_report_with_limits(reader, Limits::default())
}

/// [`verify_project_report`] with custom limits.
///
/// # Errors
/// Returns [`FormatError`] naming the first problem found.
pub fn verify_project_report_with_limits<R: std::io::Read + std::io::Seek>(
    reader: R,
    limits: Limits,
) -> Result<VerifyReport, FormatError> {
    let mut archive = zip::ZipArchive::new(reader)?;
    if archive.len() > limits.max_entries {
        return Err(FormatError::TooManyEntries);
    }
    if archive.has_duplicate_names() {
        let mut reader = archive.into_inner();
        let _ = check_zip_duplicates(&mut reader, limits.max_entries)?;
        reader.seek(std::io::SeekFrom::Start(0))?;
        archive = zip::ZipArchive::new(reader)?;
    }
    let mut seen_entries = HashSet::new();
    let mut course: Option<Course> = None;
    let mut sizes = EntrySizes::default();
    for i in 0..archive.len() {
        let is_checks = matches!(archive.name_for_index(i), Some(Ok(ref n)) if n == CHECKS_FILE);
        let file = match archive.by_index(i) {
            Ok(f) => f,
            Err(_) if is_checks => continue,
            Err(e) => return Err(e.into()),
        };
        let name = file.name()?.to_string();
        if !seen_entries.insert(name.clone()) {
            if name == CHECKS_FILE {
                continue;
            }
            return Err(FormatError::DuplicateEntry(name));
        }
        // Same path rules as `open_project`, so a file that verifies also opens.
        if let Some(dir_path) = name.strip_suffix('/') {
            if !is_safe_relative_path(dir_path) {
                return Err(FormatError::UnsafePath(name));
            }
            continue;
        }
        if !is_safe_relative_path(&name) {
            return Err(FormatError::UnsafePath(name));
        }
        let stored = file.compression() == zip::CompressionMethod::Stored;
        let entry_limit = entry_limit(stored, limits);
        if name == CHECKS_FILE {
            // Hostile or oversized checks.json is ignored on open, so it never
            // fails verification or consumes the course's size budget.
            continue;
        }
        if file.size() > entry_limit {
            return Err(FormatError::EntryTooLarge(name));
        }
        // Read at most one byte past the limit, so a deflate bomb that lies
        // about its size stops here instead of exhausting memory or time.
        let mut bounded = file.take(entry_limit.saturating_add(1));
        let size = if name == "course.json" {
            let mut bytes = Vec::new();
            bounded
                .read_to_end(&mut bytes)
                .map_err(|e| FormatError::Zip(format!("{name}: {e}")))?;
            if bytes.len() as u64 > entry_limit {
                return Err(FormatError::EntryTooLarge(name));
            }
            let text =
                std::str::from_utf8(&bytes).map_err(|e| FormatError::CourseJson(e.to_string()))?;
            course = Some(Course::from_json(text)?);
            bytes.len() as u64
        } else {
            std::io::copy(&mut bounded, &mut std::io::sink())
                .map_err(|e| FormatError::Zip(format!("{name}: {e}")))?
        };
        if size > entry_limit {
            return Err(FormatError::EntryTooLarge(name));
        }
        sizes.add(size, stored, limits)?;
    }
    if seen_entries.contains(PACK_DESCRIPTION_FILE) {
        return Err(FormatError::ThemePack);
    }
    let course = course.ok_or(FormatError::MissingCourseJson)?;
    Ok(VerifyReport {
        missing_media: missing_media(&course, &seen_entries),
    })
}

/// The media `course` references that `entries` (archive entry names) lack.
fn missing_media(course: &Course, entries: &HashSet<String>) -> Vec<String> {
    let (files, web_prefixes) = coursecraft_course::referenced_media_keys(course);
    let mut missing: Vec<String> = files
        .into_iter()
        .filter(|key| !entries.contains(&format!("media/{key}")))
        .collect();
    for prefix in web_prefixes {
        let full = format!("media/{prefix}");
        if !entries.iter().any(|e| e.starts_with(&full)) {
            missing.push(prefix);
        }
    }
    missing.sort();
    missing
}

/// The largest a single entry may be. A stored entry cannot expand, so it may
/// use the full limits. A deflated entry is a possible bomb and keeps the
/// older, tighter caps.
fn entry_limit(stored: bool, limits: Limits) -> u64 {
    if stored {
        limits.max_entry_bytes
    } else {
        limits.max_entry_bytes.min(MAX_DEFLATED_ENTRY_BYTES)
    }
}

/// Running totals of entry sizes, checked against the archive-wide limits.
#[derive(Default)]
struct EntrySizes {
    total: u64,
    deflated: u64,
}

impl EntrySizes {
    fn add(&mut self, size: u64, stored: bool, limits: Limits) -> Result<(), FormatError> {
        if !stored {
            self.deflated = self
                .deflated
                .checked_add(size)
                .ok_or(FormatError::TooLarge)?;
            if self.deflated > limits.max_total_bytes.min(MAX_DEFLATED_TOTAL_BYTES) {
                return Err(FormatError::TooLarge);
            }
        }
        self.total = self.total.checked_add(size).ok_or(FormatError::TooLarge)?;
        if self.total > limits.max_total_bytes {
            return Err(FormatError::TooLarge);
        }
        Ok(())
    }
}

/// Open a `.ccraft` project archive from memory using default limits.
///
/// # Errors
/// Returns [`FormatError`] if the archive violates limits, contains unsafe paths,
/// has invalid or missing `course.json`, or contains duplicate entries.
pub fn open_project(bytes: &[u8]) -> Result<Project, FormatError> {
    open_project_with_limits(bytes, Limits::default())
}

/// Open a `.ccraft` project archive from memory with custom limits.
///
/// Binds entry count and entry sizes to guard against hostile inputs like zip bombs.
/// Directory entries (ending in `/`) are skipped. Unknown non-media files are ignored.
///
/// # Errors
/// Returns [`FormatError`] if the archive violates limits, contains unsafe paths,
/// has invalid or missing `course.json`, or contains duplicate entries.
pub fn open_project_with_limits(bytes: &[u8], limits: Limits) -> Result<Project, FormatError> {
    open_project_from_with_limits(std::io::Cursor::new(bytes), limits)
}

/// Open a `.ccraft` project archive by streaming from a seekable reader using
/// default limits, without holding the full compressed archive in memory.
///
/// # Errors
/// Returns [`FormatError`] if the archive violates limits, contains unsafe paths,
/// has invalid or missing `course.json`, or contains duplicate entries.
pub fn open_project_from<R: std::io::Read + std::io::Seek>(
    reader: R,
) -> Result<Project, FormatError> {
    open_project_from_with_limits(reader, Limits::default())
}

/// Open a `.ccraft` project archive by streaming from a seekable reader with
/// custom limits.
///
/// Binds entry count and entry sizes to guard against hostile inputs like zip bombs.
/// Directory entries (ending in `/`) are skipped. Unknown non-media files are ignored.
///
/// # Errors
/// Returns [`FormatError`] if the archive violates limits, contains unsafe paths,
/// has invalid or missing `course.json`, or contains duplicate entries.
pub fn open_project_from_with_limits<R: std::io::Read + std::io::Seek>(
    reader: R,
    limits: Limits,
) -> Result<Project, FormatError> {
    let entries = read_entries(reader, limits)?;
    if entries.theme_json.is_some() {
        return Err(FormatError::ThemePack);
    }
    let mut course = parse_course(entries.course_json.as_deref())?;
    if let Some(checks_bytes) = entries.checks_json.as_deref() {
        course.accepted_checks = coursecraft_course::parse_accepted_checks(checks_bytes);
    }
    Ok(Project {
        course,
        media: entries.media,
    })
}

fn parse_course(bytes: Option<&[u8]>) -> Result<Course, FormatError> {
    let bytes = bytes.ok_or(FormatError::MissingCourseJson)?;
    let text = std::str::from_utf8(bytes).map_err(|e| FormatError::CourseJson(e.to_string()))?;
    Ok(Course::from_json(text)?)
}

/// What an archive holds, read under `limits` with every path checked.
struct Entries {
    course_json: Option<Vec<u8>>,
    checks_json: Option<Vec<u8>>,
    theme_json: Option<Vec<u8>>,
    media: Vec<(String, Vec<u8>)>,
    /// Every entry name, and the first that is a symbolic link: only a theme pack
    /// is refused for them.
    names: HashSet<String>,
    link: Option<String>,
}

fn read_entries<R: std::io::Read + std::io::Seek>(
    reader: R,
    limits: Limits,
) -> Result<Entries, FormatError> {
    let mut archive = zip::ZipArchive::new(reader)?;

    if archive.len() > limits.max_entries {
        return Err(FormatError::TooManyEntries);
    }

    let mut checks_poisoned = false;
    if archive.has_duplicate_names() {
        let mut reader = archive.into_inner();
        checks_poisoned = check_zip_duplicates(&mut reader, limits.max_entries)?;
        reader.seek(std::io::SeekFrom::Start(0))?;
        archive = zip::ZipArchive::new(reader)?;
    }

    let mut seen_entries = HashSet::new();
    let mut course_json_bytes = None;
    let mut checks_json_bytes = None;
    let mut theme_json_bytes = None;
    let mut media = Vec::new();
    let mut link = None;
    let mut sizes = EntrySizes::default();

    for i in 0..archive.len() {
        let is_checks = matches!(archive.name_for_index(i), Some(Ok(ref n)) if n == CHECKS_FILE);
        let file = match archive.by_index(i) {
            Ok(f) => f,
            Err(_) if is_checks => {
                checks_json_bytes = None;
                checks_poisoned = true;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let name = file.name()?.to_string();

        if !seen_entries.insert(name.clone()) {
            if name == CHECKS_FILE {
                checks_json_bytes = None;
                checks_poisoned = true;
                continue;
            }
            return Err(FormatError::DuplicateEntry(name));
        }
        if file
            .unix_mode()
            .is_some_and(|mode| mode & 0o170_000 == 0o120_000)
        {
            link.get_or_insert_with(|| name.clone());
        }

        if let Some(dir_path) = name.strip_suffix('/') {
            if !is_safe_relative_path(dir_path) {
                return Err(FormatError::UnsafePath(name));
            }
            continue;
        }

        if !is_safe_relative_path(&name) {
            return Err(FormatError::UnsafePath(name));
        }

        let stored = file.compression() == zip::CompressionMethod::Stored;
        let entry_limit = entry_limit(stored, limits);

        if name == CHECKS_FILE {
            // A broken, huge, duplicate or hostile checks.json never stops a
            // course from opening or consumes the course's size budget.
            if checks_poisoned {
                continue;
            }
            let checks_cap = entry_limit.min(MAX_CHECKS_BYTES as u64);
            let declared_size = file.size();
            if declared_size > checks_cap {
                continue;
            }
            const MAX_CHECKS_PREALLOC: u64 = 1024 * 1024;
            let reserve = usize::try_from(declared_size.min(MAX_CHECKS_PREALLOC)).unwrap_or(0);
            let mut entry_bytes = Vec::with_capacity(reserve);
            let read_limit = checks_cap.saturating_add(1);
            if file.take(read_limit).read_to_end(&mut entry_bytes).is_ok()
                && entry_bytes.len() as u64 <= checks_cap
            {
                checks_json_bytes = Some(entry_bytes);
            }
            continue;
        }

        let declared_size = file.size();
        if declared_size > entry_limit {
            return Err(FormatError::EntryTooLarge(name));
        }

        // Count the declared size before allocating or reading, so a zip that
        // declares huge entries is refused with TooLarge rather than reading.
        sizes.add(declared_size, stored, limits)?;

        // Never reserve more than 1 MiB up front: a hostile zip can declare up
        // to entry_limit per entry while holding only a few bytes.
        const MAX_ENTRY_PREALLOC: u64 = 1024 * 1024;
        let reserve = usize::try_from(declared_size.min(MAX_ENTRY_PREALLOC)).unwrap_or(0);
        let mut entry_bytes = Vec::with_capacity(reserve);
        let read_limit = entry_limit.saturating_add(1);
        file.take(read_limit).read_to_end(&mut entry_bytes)?;

        if entry_bytes.len() as u64 > entry_limit {
            return Err(FormatError::EntryTooLarge(name));
        }

        let extra = (entry_bytes.len() as u64).saturating_sub(declared_size);
        if extra > 0 {
            sizes.add(extra, stored, limits)?;
        }

        if name == "course.json" {
            course_json_bytes = Some(entry_bytes);
        } else if name == PACK_DESCRIPTION_FILE {
            theme_json_bytes = Some(entry_bytes);
        } else if let Some(media_rel) = name.strip_prefix("media/") {
            media.push((media_rel.to_string(), entry_bytes));
        }
    }

    Ok(Entries {
        course_json: course_json_bytes,
        checks_json: checks_json_bytes,
        theme_json: theme_json_bytes,
        media,
        names: seen_entries,
        link,
    })
}

/// Inspect a zip's central directory after `ZipArchive::has_duplicate_names`
/// returned true. Returns `Ok(true)` if the only duplicated name is
/// [`CHECKS_FILE`] (so the caller can ignore `checks.json` and still open the
/// course), or `Err(FormatError::DuplicateEntry)` for any other duplicate or
/// unreadable directory.
fn check_zip_duplicates<R: std::io::Read + std::io::Seek>(
    reader: &mut R,
    max_entries: usize,
) -> Result<bool, FormatError> {
    use std::io::SeekFrom;
    let fallback = || FormatError::DuplicateEntry("duplicate central directory entry".to_string());
    let end = reader.seek(SeekFrom::End(0)).map_err(|_| fallback())?;
    let tail_len = end.min(65_535 + 22);
    let tail_start = end.saturating_sub(tail_len);
    let mut tail = vec![0u8; usize::try_from(tail_len).map_err(|_| fallback())?];
    reader
        .seek(SeekFrom::Start(tail_start))
        .map_err(|_| fallback())?;
    reader.read_exact(&mut tail).map_err(|_| fallback())?;
    // Find EOCD signature (0x06054b50) from the end.
    let eocd_pos = tail
        .windows(4)
        .rposition(|w| w == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(fallback)?;
    let eocd = tail.get(eocd_pos..eocd_pos + 22).ok_or_else(fallback)?;
    let cd_size = u64::from(u32::from_le_bytes([eocd[12], eocd[13], eocd[14], eocd[15]]));
    let cd_offset = u64::from(u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]));
    const MAX_CD_BYTES: u64 = 16 * 1024 * 1024;
    if cd_size > MAX_CD_BYTES || cd_offset.saturating_add(cd_size) > end {
        return Err(fallback());
    }
    let mut cd = vec![0u8; usize::try_from(cd_size).map_err(|_| fallback())?];
    reader
        .seek(SeekFrom::Start(cd_offset))
        .map_err(|_| fallback())?;
    reader.read_exact(&mut cd).map_err(|_| fallback())?;
    let mut pos = 0usize;
    let mut count = 0usize;
    let mut seen = HashSet::new();
    let mut checks_dup = false;
    while pos < cd.len() {
        if count > max_entries.saturating_add(16) {
            return Err(FormatError::TooManyEntries);
        }
        let header = cd.get(pos..pos + 46).ok_or_else(fallback)?;
        if header.get(..4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
            return Err(fallback());
        }
        let name_len = usize::from(u16::from_le_bytes([header[28], header[29]]));
        let extra_len = usize::from(u16::from_le_bytes([header[30], header[31]]));
        let comment_len = usize::from(u16::from_le_bytes([header[32], header[33]]));
        let name_start = pos.checked_add(46).ok_or_else(fallback)?;
        let name_end = name_start.checked_add(name_len).ok_or_else(fallback)?;
        let next = name_end
            .checked_add(extra_len)
            .and_then(|n| n.checked_add(comment_len))
            .ok_or_else(fallback)?;
        let name_bytes = cd.get(name_start..name_end).ok_or_else(fallback)?;
        let name = std::str::from_utf8(name_bytes).map_err(|_| fallback())?;
        if !seen.insert(name.to_owned()) {
            if name == CHECKS_FILE {
                checks_dup = true;
            } else {
                return Err(FormatError::DuplicateEntry(name.to_owned()));
            }
        }
        pos = next;
        count = count.saturating_add(1);
    }
    Ok(checks_dup)
}
