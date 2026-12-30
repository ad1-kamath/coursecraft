//! Native filesystem project I/O helpers (not built for wasm).
//!
//! Provides atomic file and `.ccraft` archive writes, symlink-safe sibling
//! `media/` reads and writes, and unified opening across `.ccraft`,
//! `.ccraft-folder`, and bare `.json` courses.

use std::collections::BTreeSet;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use coursecraft_course::{AcceptedCheck, CHECKS_FILE, Course, MAX_CHECKS_BYTES};

use crate::{
    FolderRecord, FormatError, Limits, Project, is_safe_relative_path, open_project_folder,
    open_project_from, read_media_folder, save_project_to, verify_project,
};

static IO_TMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

fn sibling_temp_path(target: &Path, fallback_name: &str) -> PathBuf {
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(fallback_name);
    let counter = IO_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let suffix = format!(".tmp-{}-{counter}", std::process::id());
    // Trim the copied name so the temporary name fits the file system's
    // 255-byte limit even for a destination name at that limit.
    let budget = 255usize.saturating_sub(suffix.len());
    let mut end = budget.min(file_name.len());
    while end > 0 && !file_name.is_char_boundary(end) {
        end -= 1;
    }
    target.with_file_name(format!("{}{suffix}", &file_name[..end]))
}

/// Whether `path` has a `.ccraft` extension (case-insensitive).
#[must_use]
pub fn is_ccraft_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ccraft"))
}

/// Errors returned by [`open_ccraft_file_io`].
#[derive(Debug, thiserror::Error)]
pub enum OpenCcraftError {
    /// Failed to open the file on disk (missing, permission denied, etc.).
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// The file opened, but is not a valid `.ccraft` project archive.
    #[error("{0}")]
    Format(#[from] FormatError),
}

/// Open a `.ccraft` archive by streaming from disk through a 256 KiB buffer,
/// distinguishing file-open [`std::io::Error`] from archive [`FormatError`].
///
/// # Errors
/// Returns [`OpenCcraftError::Io`] if the file cannot be opened on disk, or
/// [`OpenCcraftError::Format`] if it is not a valid `.ccraft` archive.
pub fn open_ccraft_file_io(path: &Path) -> Result<Project, OpenCcraftError> {
    let file = std::fs::File::open(path)?;
    let reader = std::io::BufReader::with_capacity(256 * 1024, file);
    Ok(open_project_from(reader)?)
}

/// Open a `.ccraft` archive by streaming from disk through a 256 KiB buffer.
///
/// # Errors
/// Returns [`FormatError`] if the file cannot be opened or is not a valid `.ccraft` archive.
pub fn open_ccraft_file(path: &Path) -> Result<Project, FormatError> {
    open_ccraft_file_io(path).map_err(|e| match e {
        OpenCcraftError::Io(io) => FormatError::from(io),
        OpenCcraftError::Format(fe) => fe,
    })
}

/// Write `bytes` to `target` via a sibling temporary file, flushing, syncing,
/// and atomically renaming into place. Removes the temporary file on any error.
///
/// # Errors
/// Returns [`std::io::Error`] if creating parent directories, writing, syncing,
/// or renaming fails.
pub fn write_file_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = sibling_temp_path(target, "file");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let res = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, target)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Errors returned by [`save_ccraft_atomic`].
#[derive(Debug, thiserror::Error)]
pub enum SaveCcraftError {
    /// Underlying filesystem I/O error.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// Error serializing or writing the `.ccraft` archive.
    #[error("save failed: {0}")]
    Save(FormatError),
    /// Error verifying the written `.ccraft` archive before replacing the target.
    #[error("save verification failed: {0}")]
    Verify(FormatError),
}

/// Stream a `.ccraft` archive to a sibling temporary file, flush and sync it,
/// verify that it opens again, and atomically rename it to `target`.
///
/// # Errors
/// Returns [`SaveCcraftError`] distinguishing I/O errors, save errors, and
/// verification errors.
pub fn save_ccraft_atomic<B: AsRef<[u8]>>(
    target: &Path,
    course: &Course,
    media: &[(String, B)],
) -> Result<(), SaveCcraftError> {
    if crate::is_theme_pack_path(target) {
        return Err(SaveCcraftError::Save(FormatError::ThemePackName));
    }
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = sibling_temp_path(target, "output.ccraft");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let result = (|| -> Result<(), SaveCcraftError> {
        {
            let mut buf = std::io::BufWriter::with_capacity(256 * 1024, file);
            save_project_to(course, media, &mut buf).map_err(SaveCcraftError::Save)?;
            buf.flush()?;
            let file = buf.into_inner().map_err(|e| e.into_error())?;
            file.sync_all()?;
        }
        {
            let file = std::fs::File::open(&tmp)?;
            let reader = std::io::BufReader::with_capacity(256 * 1024, file);
            verify_project(reader).map_err(SaveCcraftError::Verify)?;
        }
        std::fs::rename(&tmp, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Write `media` into the `media/` folder beside `course_json_path`.
///
/// Validates every media path with [`is_safe_relative_path`], refuses to write
/// through any symlink along `media_dir` or the relative path segments, skips
/// files whose existing bytes already match, and writes each changed file
/// atomically.
///
/// # Errors
/// Returns [`FormatError`] if a media path is unsafe, traverses a symlink, or
/// cannot be written.
pub fn write_sibling_media<B: AsRef<[u8]>>(
    course_json_path: &Path,
    media: &[(String, B)],
) -> Result<(), FormatError> {
    for (name, _) in media {
        if !is_safe_relative_path(name) {
            return Err(FormatError::UnsafePath(name.clone()));
        }
    }
    if media.is_empty() {
        return Ok(());
    }
    let media_dir = course_json_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("media");
    for (name, _) in media {
        let dest = media_dir.join(name);
        let mut walk = media_dir.clone();
        let mut linked = media_dir.is_symlink();
        for segment in name.split('/') {
            walk.push(segment);
            linked |= walk.is_symlink();
        }
        if linked {
            return Err(FormatError::UnsafePath(format!(
                "{}: refusing to write through a link",
                dest.display()
            )));
        }
    }
    for (name, bytes) in media {
        let dest = media_dir.join(name);
        if std::fs::read(&dest).is_ok_and(|old| old == bytes.as_ref()) {
            continue;
        }
        write_file_atomic(&dest, bytes.as_ref())?;
    }
    Ok(())
}

/// Write `course` as `course.json` atomically, writing any sibling `media/`
/// files first so a media failure leaves `target` untouched.
///
/// # Errors
/// Returns [`FormatError`] if JSON serialization fails, a media path is unsafe
/// or symlinked, or writing fails.
pub fn write_course_json_atomic<B: AsRef<[u8]>>(
    target: &Path,
    course: &Course,
    media: &[(String, B)],
) -> Result<(), FormatError> {
    if crate::is_theme_pack_path(target) {
        return Err(FormatError::ThemePackName);
    }
    let mut json = course.to_json()?;
    json.push('\n');
    write_sibling_media(target, media)?;
    write_sibling_checks(target, course)?;
    write_file_atomic(target, json.as_bytes())?;
    Ok(())
}

fn is_course_json_name(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n == std::ffi::OsStr::new(crate::COURSE_FILE))
}

/// Write or remove `checks.json` beside `target` when `target` is named
/// `course.json`. No file is written when there are no live accepted checks
/// (and any stale regular `checks.json` is removed).
///
/// # Errors
/// Returns [`FormatError`] if `checks.json` is a symlink or writing fails.
pub fn write_sibling_checks(target: &Path, course: &Course) -> Result<(), FormatError> {
    if !is_course_json_name(target) {
        return Ok(());
    }
    let checks_path = target.with_file_name(CHECKS_FILE);
    match coursecraft_course::serialize_accepted_checks(course) {
        Some(bytes) => {
            if std::fs::symlink_metadata(&checks_path).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(FormatError::UnsafePath(format!(
                    "{}: refusing to write through a link",
                    checks_path.display()
                )));
            }
            if std::fs::read(&checks_path).is_ok_and(|old| old == bytes) {
                return Ok(());
            }
            write_file_atomic(&checks_path, &bytes)?;
        }
        None => {
            if let Ok(meta) = std::fs::symlink_metadata(&checks_path)
                && (meta.file_type().is_file() || meta.file_type().is_symlink())
            {
                let _ = std::fs::remove_file(&checks_path);
            }
        }
    }
    Ok(())
}

/// Read `checks.json` beside `course_path` when `course_path` is named
/// `course.json`. Returns an empty list on missing, broken, oversized, or
/// escaping-symlink files so a course is never stopped from opening.
#[must_use]
pub fn read_sibling_checks(course_path: &Path) -> Vec<AcceptedCheck> {
    if !is_course_json_name(course_path) {
        return Vec::new();
    }
    let checks_path = course_path.with_file_name(CHECKS_FILE);
    let Ok(meta) = std::fs::symlink_metadata(&checks_path) else {
        return Vec::new();
    };
    if meta.file_type().is_symlink() {
        let Some(parent) = course_path.parent() else {
            return Vec::new();
        };
        let root_dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        let (Ok(root), Ok(target)) = (
            std::fs::canonicalize(root_dir),
            std::fs::canonicalize(&checks_path),
        ) else {
            return Vec::new();
        };
        if !target.starts_with(&root) || !target.is_file() {
            return Vec::new();
        }
    }
    let Ok(file_meta) = std::fs::metadata(&checks_path) else {
        return Vec::new();
    };
    if !file_meta.is_file() || file_meta.len() > MAX_CHECKS_BYTES as u64 {
        return Vec::new();
    }
    let Ok(file) = std::fs::File::open(&checks_path) else {
        return Vec::new();
    };
    let mut bytes = Vec::with_capacity(usize::try_from(file_meta.len()).unwrap_or(0));
    if file
        .take((MAX_CHECKS_BYTES as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() > MAX_CHECKS_BYTES
    {
        return Vec::new();
    }
    coursecraft_course::parse_accepted_checks(&bytes)
}

/// Where `media_dir/src` really is, when `src` is a safe relative path and resolves to a
/// regular file inside `media_dir` (refusing symlinks that escape).
#[must_use]
pub fn contained_media_path(media_dir: &Path, src: &str) -> Option<PathBuf> {
    if !is_safe_relative_path(src) {
        return None;
    }
    let root = std::fs::canonicalize(media_dir).ok()?;
    let file = std::fs::canonicalize(media_dir.join(src)).ok()?;
    (file.starts_with(&root) && file.is_file()).then_some(file)
}

/// The kinds of file a course may hand to the computer's own programs: what a reader, a
/// picture viewer, a media player or a text editor opens. Nothing an office program opens, by
/// name or by content, since those can hold macros, and nothing that runs.
const OPENED_BY_THE_COMPUTER: [&str; 26] = [
    "pdf", "txt", "md", "vtt", "srt", "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff",
    "avif", "heic", "mp3", "wav", "ogg", "m4a", "aac", "flac", "mp4", "m4v", "webm", "mov", "mkv",
];

/// The `file://` address to open for the packaged file that `url` (`media/…`,
/// percent-encoded) names beside a course opened from disk: the file itself when it is of a
/// kind in [`OPENED_BY_THE_COMPUTER`], otherwise the media folder that holds it, where a person
/// can see what it is before opening it. `None` when the file is not there or leads outside
/// `media_dir`.
#[must_use]
pub fn media_file_url(media_dir: &Path, url: &str) -> Option<String> {
    let src = coursecraft_course::media_url_src(url)?;
    let file = contained_media_path(media_dir, &src)?;
    let kind = file.extension().and_then(|kind| kind.to_str());
    let kind = kind.unwrap_or_default().to_ascii_lowercase();
    if OPENED_BY_THE_COMPUTER.contains(&kind.as_str()) {
        return Some(file_url(file.to_str()?));
    }
    let folder = std::fs::canonicalize(media_dir).ok()?;
    // On some systems a folder with an extension is a program.
    if folder.extension().is_some() {
        return None;
    }
    Some(file_url(folder.to_str()?))
}

/// The `file://` address of an absolute path. Windows paths may have a drive or a server,
/// and the prefix that resolving a path gives them.
fn file_url(path: &str) -> String {
    let encoded =
        |path: &str| coursecraft_course::percent_encode_url_path(&path.replace('\\', "/"));
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        return format!("file://{}", encoded(share));
    }
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    match path.split_once(':') {
        Some((drive, rest)) if drive.len() == 1 => format!("file:///{drive}:{}", encoded(rest)),
        _ => format!(
            "file://{}",
            coursecraft_course::percent_encode_url_path(path)
        ),
    }
}

/// Read `media_dir/src` when `src` is a safe relative path, resolves to a
/// regular file inside `media_dir` (refusing symlinks that escape), and is
/// at most `max_bytes` bytes.
#[must_use]
pub fn read_contained_media(media_dir: &Path, src: &str, max_bytes: u64) -> Option<Vec<u8>> {
    let file = contained_media_path(media_dir, src)?;
    let meta = std::fs::metadata(&file).ok()?;
    if meta.len() > max_bytes {
        return None;
    }
    std::fs::read(&file).ok()
}

/// Return the `media/` directory for a course path: `None` for `.ccraft`
/// archives, `<dir>/media` for a project folder, or `<parent>/media` for a
/// JSON file.
#[must_use]
pub fn media_dir_of(course_path: &Path) -> Option<PathBuf> {
    if is_ccraft_path(course_path) {
        return None;
    }
    let course_dir = if course_path.is_dir() {
        course_path
    } else {
        course_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    };
    Some(course_dir.join("media"))
}

/// Read all media referenced by `course` from the `media/` folder associated
/// with `course_path`, refusing symlinks outside `media/`.
///
/// # Errors
/// Returns [`FormatError`] if reading a referenced web folder fails.
pub fn read_sibling_media(
    course_path: &Path,
    course: &Course,
) -> Result<Vec<(String, Vec<u8>)>, FormatError> {
    let Some(media_dir) = media_dir_of(course_path) else {
        return Ok(Vec::new());
    };
    let Ok(root) = std::fs::canonicalize(&media_dir) else {
        return Ok(Vec::new());
    };

    let mut files = BTreeSet::new();
    let mut folders = BTreeSet::new();
    for reference in coursecraft_course::media_references(course) {
        match reference.src.strip_suffix('/') {
            Some(folder) if is_safe_relative_path(folder) => {
                folders.insert(folder.to_owned());
            }
            Some(_) => {}
            None if is_safe_relative_path(&reference.src) => {
                files.insert(reference.src);
            }
            None => {}
        }
    }

    for key in coursecraft_course::transcript_sidecar_keys(course) {
        if is_safe_relative_path(&key) {
            files.insert(key);
        }
    }

    let max_entry_bytes = Limits::default().max_entry_bytes;
    let mut media: Vec<(String, Vec<u8>)> = files
        .into_iter()
        .filter_map(|src| read_contained_media(&root, &src, max_entry_bytes).map(|b| (src, b)))
        .collect();

    for folder in folders {
        if !root.join(&folder).is_dir() {
            continue;
        }
        let found = read_media_folder(
            &root,
            &folder,
            coursecraft_course::WEB_MAX_FILES,
            coursecraft_course::WEB_MAX_BYTES,
        )?;
        for item in found {
            if !media.iter().any(|(name, _)| name == &item.0) {
                media.push(item);
            }
        }
    }

    Ok(media)
}

/// Storage format of an opened project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectSource {
    /// A `.ccraft` zip archive.
    Ccraft,
    /// A project folder (directory or `course.json` inside a project folder).
    Folder,
    /// A bare `.json` course file with optional sibling `media/`.
    JsonFile,
}

/// A project opened from `.ccraft`, a project folder, or a bare `.json` file.
#[derive(Debug, Clone)]
pub struct OpenedProject {
    /// Storage format that was opened.
    pub source: ProjectSource,
    /// Parsed course document model.
    pub course: Course,
    /// Media assets loaded from the project.
    pub media: Vec<(String, Vec<u8>)>,
    /// Folder record when opened as [`ProjectSource::Folder`].
    pub record: Option<FolderRecord>,
}

/// Open a project from a `.ccraft` archive, a project folder (or `course.json`
/// inside it), or a bare `.json` file with contained sibling `media/`.
///
/// # Errors
/// Returns [`FormatError`] if reading or parsing the project fails.
pub fn open_any_project(path: &Path) -> Result<OpenedProject, FormatError> {
    if crate::is_theme_pack_path(path) {
        return Err(FormatError::ThemePack);
    }
    if is_ccraft_path(path) {
        let project = open_ccraft_file(path)?;
        return Ok(OpenedProject {
            source: ProjectSource::Ccraft,
            course: project.course,
            media: project.media,
            record: None,
        });
    }
    let folder = if path.is_dir() {
        Some(path.to_path_buf())
    } else if path.file_name().is_some_and(|n| n == crate::COURSE_FILE) {
        Some(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| PathBuf::from("."), Path::to_path_buf),
        )
    } else {
        None
    };
    if let Some(dir) = folder {
        let opened = open_project_folder(&dir)?;
        return Ok(OpenedProject {
            source: ProjectSource::Folder,
            course: opened.project.course,
            media: opened.project.media,
            record: Some(opened.record),
        });
    }
    let text = std::fs::read_to_string(path)?;
    let mut course = Course::from_json(&text)?;
    course.accepted_checks = read_sibling_checks(path);
    let media = read_sibling_media(path, &course)?;
    Ok(OpenedProject {
        source: ProjectSource::JsonFile,
        course,
        media,
        record: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let counter = IO_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "coursecraft_format_io_{label}_{}_{counter}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn sample_course_with_image(src: &str) -> Course {
        let mut course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json"))
                .expect("hello");
        course.title = "M55a Test".to_owned();
        let obj: coursecraft_course::Object = serde_json::from_str(&format!(
            r#"{{"id":"img1","kind":{{"type":"image","src":"{src}","alt":"test"}},"frame":{{"x":10,"y":10,"w":100,"h":100}}}}"#
        ))
        .expect("image object");
        if let Some(slide) = course
            .scenes
            .first_mut()
            .and_then(|sc| sc.slides.first_mut())
        {
            slide.objects.push(obj);
        }
        course
    }

    #[test]
    fn m55a_m02_save_ccraft_atomic_round_trips_and_leaves_no_temp_file() {
        let dir = temp_dir("save_ccraft");
        let target = dir.join("nested/course.ccraft");
        let course = sample_course_with_image("hero.png");
        let media = vec![("hero.png".to_owned(), b"PNGDATA".to_vec())];

        save_ccraft_atomic(&target, &course, &media).expect("save_ccraft_atomic");
        assert!(target.is_file());

        let parent = target.parent().expect("parent");
        let entries: Vec<_> = std::fs::read_dir(parent)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["course.ccraft"]);

        let reopened = open_ccraft_file(&target).expect("open_ccraft_file");
        assert_eq!(reopened.course.title, "M55a Test");
        assert_eq!(reopened.media, media);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m55a_m02_write_course_json_atomic_writes_sibling_media_and_refuses_unsafe_path() {
        let dir = temp_dir("write_json");
        let target = dir.join("my_course.json");
        let course = sample_course_with_image("pic.png");

        let bad_media = vec![("../escape.png".to_owned(), b"BAD".to_vec())];
        let err = write_course_json_atomic(&target, &course, &bad_media)
            .expect_err("unsafe path must fail");
        assert!(matches!(err, FormatError::UnsafePath(_)));
        assert!(!target.exists(), "course.json must not be written on error");

        let good_media = vec![("sub/pic.png".to_owned(), b"OK".to_vec())];
        write_course_json_atomic(&target, &course, &good_media).expect("write_course_json_atomic");
        assert!(target.is_file());
        assert_eq!(
            std::fs::read(dir.join("media/sub/pic.png")).expect("read media"),
            b"OK"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m55a_m02_read_contained_media_rejects_escape_and_symlink() {
        let dir = temp_dir("contained");
        let media_dir = dir.join("media");
        std::fs::create_dir_all(&media_dir).expect("create media_dir");
        let inside = media_dir.join("ok.png");
        let outside = dir.join("secret.txt");
        std::fs::write(&inside, b"12345").expect("write inside");
        std::fs::write(&outside, b"SECRET").expect("write outside");

        assert_eq!(
            read_contained_media(&media_dir, "ok.png", 1024),
            Some(b"12345".to_vec())
        );
        assert_eq!(read_contained_media(&media_dir, "ok.png", 4), None);
        assert_eq!(
            read_contained_media(&media_dir, "../secret.txt", 1024),
            None
        );

        #[cfg(unix)]
        {
            let link_path = media_dir.join("escape.txt");
            if std::os::unix::fs::symlink(&outside, &link_path).is_ok() {
                assert_eq!(read_contained_media(&media_dir, "escape.txt", 1024), None);
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_packaged_file_opens_from_the_folder_of_the_course_and_from_nowhere_else() {
        let dir = temp_dir("file_url");
        let media_dir = dir.join("media");
        std::fs::create_dir_all(media_dir.join("docs")).expect("create media_dir");
        std::fs::write(media_dir.join("docs/my guide.pdf"), b"guide").expect("write inside");
        std::fs::write(dir.join("secret.txt"), b"SECRET").expect("write outside");

        let url = media_file_url(&media_dir, "media/docs/my%20guide.pdf").expect("the file");
        assert!(url.starts_with("file:///"), "{url}");
        assert!(url.ends_with("/media/docs/my%20guide.pdf"), "{url}");
        for refused in [
            "media/missing.pdf",
            "media/docs",
            "media/../secret.txt",
            "media/%2E%2E/secret.txt",
            "secret.txt",
            "https://example.com",
        ] {
            assert_eq!(media_file_url(&media_dir, refused), None, "{refused}");
        }
        // Anything a program could run or a macro could sit in only shows its folder.
        let folder = media_file_url(&media_dir, "media/docs/my%20guide.pdf").expect("the file");
        let folder = folder.trim_end_matches("/docs/my%20guide.pdf").to_owned();
        for name in [
            "run.desktop",
            "run.EXE",
            "page.html",
            "drawing.svg",
            "letter.docx",
            "run",
        ] {
            std::fs::write(media_dir.join(name), b"run").expect("write inside");
            let url = format!("media/{name}");
            assert_eq!(
                media_file_url(&media_dir, &url).as_ref(),
                Some(&folder),
                "{name}"
            );
        }
        #[cfg(unix)]
        if std::os::unix::fs::symlink(media_dir.join("run.desktop"), media_dir.join("guide.pdf"))
            .is_ok()
        {
            let url = media_file_url(&media_dir, "media/guide.pdf");
            assert_eq!(url, Some(folder), "the kind is that of the file itself");
        }
        #[cfg(unix)]
        if std::os::unix::fs::symlink(dir.join("secret.txt"), media_dir.join("way-out.txt")).is_ok()
        {
            assert_eq!(media_file_url(&media_dir, "media/way-out.txt"), None);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_address_holds_a_drive_or_a_server() {
        assert_eq!(
            file_url("/home/me/a b#.pdf"),
            "file:///home/me/a%20b%23.pdf"
        );
        assert_eq!(file_url("/home/me/a:b.pdf"), "file:///home/me/a%3Ab.pdf");
        assert_eq!(
            file_url(r"\\?\C:\my docs\a.pdf"),
            "file:///C:/my%20docs/a.pdf"
        );
        assert_eq!(
            file_url(r"\\?\UNC\host\share\a.pdf"),
            "file://host/share/a.pdf"
        );
    }

    #[test]
    fn m55a_m02_open_any_project_handles_ccraft_folder_and_json() {
        let dir = temp_dir("open_any");
        let course = sample_course_with_image("hero.png");
        let media = vec![("hero.png".to_owned(), b"HERO".to_vec())];

        // 1. .ccraft
        let ccraft_path = dir.join("proj.ccraft");
        save_ccraft_atomic(&ccraft_path, &course, &media).expect("save ccraft");
        let opened_ccraft = open_any_project(&ccraft_path).expect("open ccraft");
        assert_eq!(opened_ccraft.source, ProjectSource::Ccraft);
        assert_eq!(opened_ccraft.course.title, "M55a Test");
        assert_eq!(opened_ccraft.media, media);
        assert!(opened_ccraft.record.is_none());

        // 2. Folder and course.json inside folder
        let folder_path = dir.join("proj.ccraft-folder");
        let mut record = FolderRecord::new();
        crate::save_project_folder(&folder_path, &course, &media, &mut record)
            .expect("save folder");
        let opened_folder = open_any_project(&folder_path).expect("open folder");
        assert_eq!(opened_folder.source, ProjectSource::Folder);
        assert_eq!(opened_folder.media, media);
        assert!(opened_folder.record.is_some());

        let opened_course_json =
            open_any_project(&folder_path.join("course.json")).expect("open folder course.json");
        assert_eq!(opened_course_json.source, ProjectSource::Folder);
        assert_eq!(opened_course_json.media, media);
        assert!(opened_course_json.record.is_some());

        // 3. Bare .json file
        let bare_dir = dir.join("bare");
        let bare_json = bare_dir.join("custom.json");
        write_course_json_atomic(&bare_json, &course, &media).expect("write bare json");
        let opened_json = open_any_project(&bare_json).expect("open bare json");
        assert_eq!(opened_json.source, ProjectSource::JsonFile);
        assert_eq!(opened_json.course.title, "M55a Test");
        assert_eq!(opened_json.media, media);
        assert!(opened_json.record.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn m55a_m02_write_sibling_media_refuses_symlink_before_writing_any_file() {
        let dir = temp_dir("write_symlink");
        let media_dir = dir.join("media");
        std::fs::create_dir_all(&media_dir).expect("create media_dir");
        let outside = dir.join("victim.txt");
        std::fs::write(&outside, b"ORIGINAL").expect("write victim");
        let link_path = media_dir.join("b.png");
        if std::os::unix::fs::symlink(&outside, &link_path).is_err() {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }

        let target = dir.join("course.json");
        let course = sample_course_with_image("b.png");
        let media = vec![
            ("a.png".to_owned(), b"FIRST".to_vec()),
            ("b.png".to_owned(), b"OVERWRITE".to_vec()),
        ];

        let err = write_course_json_atomic(&target, &course, &media)
            .expect_err("symlinked media target must fail");
        assert!(matches!(err, FormatError::UnsafePath(_)), "{err:?}");
        assert!(
            !media_dir.join("a.png").exists(),
            "earlier media entry must not be written when a later entry hits a symlink"
        );
        assert!(!target.exists(), "course.json must not be written on error");
        assert_eq!(
            std::fs::read(&outside).expect("read victim"),
            b"ORIGINAL",
            "symlink target must remain untouched"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m55a_m02_open_ccraft_file_io_distinguishes_io_from_format_error() {
        let dir = temp_dir("open_io_err");
        let missing = dir.join("missing.ccraft");
        assert!(matches!(
            open_ccraft_file_io(&missing),
            Err(OpenCcraftError::Io(_))
        ));

        let corrupt = dir.join("corrupt.ccraft");
        std::fs::write(&corrupt, b"not a zip archive").expect("write corrupt");
        assert!(matches!(
            open_ccraft_file_io(&corrupt),
            Err(OpenCcraftError::Format(FormatError::Zip(_)))
        ));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = dir.join("locked.ccraft");
            std::fs::write(&locked, b"not a zip archive").expect("write locked");
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000))
                .expect("chmod 000");
            let enforceable = std::fs::File::open(&locked).is_err();
            let res = open_ccraft_file_io(&locked);
            let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644));
            if enforceable {
                assert!(matches!(res, Err(OpenCcraftError::Io(_))));
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t1a_sidecar_preserved_in_format_and_excluded_from_publish() {
        // Format half (publish half lives in coursecraft-publish, same test name):
        // .ccraft and .ccraft-folder keep the sidecar when it is in the media list,
        // read_sibling_media picks up an existing sibling, and a missing sidecar is
        // never reported missing.
        let dir = temp_dir("sidecar");
        let mut course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json"))
                .expect("hello");
        let obj: coursecraft_course::Object = serde_json::from_str(
            r#"{"id":"aud1","kind":{"type":"audio","src":"n.wav"},"frame":{"x":0,"y":0,"w":10,"h":10}}"#,
        )
        .expect("audio object");
        if let Some(slide) = course
            .scenes
            .first_mut()
            .and_then(|sc| sc.slides.first_mut())
        {
            slide.objects.push(obj);
        }
        let sidecar_key = "n.wav.transcript.json";
        let media = vec![
            ("n.wav".to_owned(), b"WAV".to_vec()),
            (sidecar_key.to_owned(), b"{\"schema_version\":1}".to_vec()),
        ];

        let ccraft_path = dir.join("proj.ccraft");
        save_ccraft_atomic(&ccraft_path, &course, &media).expect("save ccraft");
        let opened = open_any_project(&ccraft_path).expect("open ccraft");
        assert!(
            opened.media.iter().any(|(k, _)| k == sidecar_key),
            "{:?}",
            opened.media.iter().map(|(k, _)| k).collect::<Vec<_>>()
        );
        // Verify: archive holds audio but no sidecar -> sidecar not missing.
        let no_sidecar_bytes =
            crate::save_project(&course, &[("n.wav".to_owned(), b"WAV".to_vec())])
                .expect("save no sidecar");
        let report =
            crate::verify_project_report(std::io::Cursor::new(no_sidecar_bytes)).expect("verify");
        assert!(
            !report
                .missing_media
                .iter()
                .any(|m| m.contains(".transcript.json")),
            "{:?}",
            report.missing_media
        );
        assert!(
            !report.missing_media.contains(&"n.wav".to_owned()),
            "audio present: {:?}",
            report.missing_media
        );

        // Folder save/load.
        let folder_path = dir.join("proj.ccraft-folder");
        let mut record = FolderRecord::new();
        crate::save_project_folder(&folder_path, &course, &media, &mut record)
            .expect("save folder");
        let opened_folder = open_any_project(&folder_path).expect("open folder");
        assert!(opened_folder.media.iter().any(|(k, _)| k == sidecar_key));

        // read_sibling_media on a bare json with sibling sidecar on disk.
        let bare_dir = dir.join("bare");
        let bare_json = bare_dir.join("custom.json");
        write_course_json_atomic(&bare_json, &course, &media).expect("write bare");
        let siblings = read_sibling_media(&bare_json, &course).expect("siblings");
        assert!(
            siblings.iter().any(|(k, _)| k == sidecar_key),
            "{siblings:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
