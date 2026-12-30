//! Project state, open/save file dialogs, and serialization helpers.

use coursecraft_course::{Course, media_references};
use coursecraft_engine::Session;
use coursecraft_format::translation::TranslationFormat;
use coursecraft_format::{FolderRecord, is_safe_relative_path};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A media entry stored alongside the course.
pub type MediaItem = (String, Vec<u8>);

/// Resulting course and media assets loaded from disk.
pub type LoadedCourse = (Course, Vec<MediaItem>);

/// Active project metadata including path, associated media, and saved revision.
#[derive(Debug, Clone)]
pub struct Project {
    /// Filesystem path to the project archive, or None for untitled courses.
    pub path: Option<PathBuf>,
    /// Course revision recorded at the last save or load.
    pub saved_revision: u64,
    /// The file's size and modified time at the last open or save.
    pub disk_stamp: Option<DiskStamp>,
    /// Set when the project is a folder kept in git: what each file looked like
    /// at the last open or save. `None` for a `.ccraft` or an unsaved course.
    pub folder: Option<FolderRecord>,
}

impl Project {
    /// Create a new project instance for an untitled course.
    #[must_use]
    pub fn new(revision: u64) -> Self {
        Self {
            path: None,
            saved_revision: revision,
            disk_stamp: None,
            folder: None,
        }
    }

    /// Whether this project is a folder (for git) rather than a `.ccraft` file.
    #[must_use]
    pub fn is_folder(&self) -> bool {
        self.folder.is_some()
    }

    /// Remember the file's current size and modified time.
    pub fn record_disk_stamp(&mut self) {
        self.disk_stamp = self.path.as_deref().and_then(disk_stamp);
    }

    /// Whether the file on disk differs from what was last opened or saved:
    /// another app or machine wrote to it. False for an untitled project, a
    /// file we never stamped, or a file that is gone. For a folder, true when
    /// any file the project knows was changed or deleted outside the app.
    #[must_use]
    pub fn changed_on_disk(&mut self) -> bool {
        if self.is_folder() {
            return !self.changed_files().is_empty();
        }
        let (Some(path), Some(seen)) = (self.path.as_deref(), self.disk_stamp) else {
            return false;
        };
        disk_stamp(path).is_some_and(|now| now != seen)
    }

    /// The files of a folder project that changed outside the app, by their path
    /// in the folder (such as `media/logo.png`). Empty for anything else. A cheap
    /// check of size and modified time against what was recorded.
    #[must_use]
    pub fn changed_files(&mut self) -> Vec<String> {
        match (self.path.as_deref(), self.folder.as_mut()) {
            (Some(path), Some(record)) => coursecraft_format::changed_files(path, record),
            _ => Vec::new(),
        }
    }

    /// Whether the session contains unsaved modifications.
    #[must_use]
    pub fn is_dirty(&self, session: &Session) -> bool {
        session.revision != self.saved_revision
    }

    /// Display name of the project file, or `"Untitled"` if not yet saved to disk.
    #[must_use]
    pub fn file_name_display(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| "Untitled".to_string())
    }
}

/// The size and modified time of a project file, recorded when it is opened or
/// saved so a change made by another app (a sync service, another machine) is
/// noticed before it is overwritten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskStamp {
    modified: Option<std::time::SystemTime>,
    len: u64,
}

/// The current stamp of `path`, or `None` when it cannot be read.
#[must_use]
pub fn disk_stamp(path: &Path) -> Option<DiskStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(DiskStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

/// Save a course and its media assets to a `.ccraft` file on disk.
///
/// The new file is written next to the target, flushed, checked (it must open,
/// parse and pass every CRC) and only then renamed over the old one. A file
/// that fails the check is thrown away and the old file is left untouched.
///
/// # Errors
/// Returns an error if serialization, verification or filesystem writing fails.
pub fn save_to(path: &Path, course: &Course, media: &[MediaItem]) -> Result<(), String> {
    save_to_slices(path, course, media)
}

/// Save a course and `Arc`-shared media assets to a `.ccraft` file on disk.
///
/// # Errors
/// Returns an error if serialization, verification or filesystem writing fails.
pub fn save_to_arc(
    path: &Path,
    course: &Course,
    media: &[(String, std::sync::Arc<[u8]>)],
) -> Result<(), String> {
    save_to_slices(path, course, media)
}

fn save_to_slices<B: AsRef<[u8]>>(
    path: &Path,
    course: &Course,
    media: &[(String, B)],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    write_atomic_stream_with(
        path,
        &mut |file| {
            let mut buf = std::io::BufWriter::with_capacity(256 * 1024, file);
            coursecraft_format::save_project_to(course, media, &mut buf)
                .map_err(|e| std::io::Error::other(format!("Save failed: {e}")))?;
            std::io::Write::flush(&mut buf)
        },
        Some(&verify_ccraft_file),
        &Hooks::default(),
    )
    .map_err(|e| format!("Failed to write file: {e}"))?;
    remove_stale_temps(path);
    Ok(())
}

/// Read a `.ccraft` file back from disk and check it is whole.
pub(crate) fn verify_ccraft_file(path: &Path) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    coursecraft_format::verify_project(std::io::BufReader::with_capacity(256 * 1024, file))
        .map_err(|e| plain_error(&e))
}

/// A format error in plain words. A project over the size limits gets the same
/// sentence whether it is a `.ccraft` or a folder.
pub(crate) fn plain_error(error: &coursecraft_format::FormatError) -> String {
    use coursecraft_format::FormatError;
    match error {
        FormatError::TooLarge | FormatError::EntryTooLarge(_) | FormatError::TooManyEntries => {
            format!(
                "this project is too big to open again ({error}). CourseCraft opens projects up \
                 to 4 GB, with no single file over 1 GB. Your previous save was kept"
            )
        }
        other => other.to_string(),
    }
}

/// Save a course into a project folder, writing only the files that changed
/// since `record` was taken, and update `record` to match.
///
/// Media is written first, `course.json` last, then media the course no longer
/// uses is deleted. Only files the record knows under `media/` are ever deleted,
/// never anything else in the folder (`.git`, `.gitattributes`, notes).
///
/// # Errors
/// Returns a plain sentence when the project is too big to open again or a
/// write fails. A failed save leaves the earlier `course.json` and its media.
pub fn save_folder_to(
    dir: &Path,
    course: &Course,
    media: &[MediaItem],
    record: &mut FolderRecord,
) -> Result<coursecraft_format::SaveReport, String> {
    save_folder_to_slices(dir, course, media, record)
}

/// Save a course and `Arc`-shared media into a project folder.
///
/// # Errors
/// Returns a plain sentence when the project is too big to open again or a write fails.
pub fn save_folder_to_arc(
    dir: &Path,
    course: &Course,
    media: &[(String, std::sync::Arc<[u8]>)],
    record: &mut FolderRecord,
) -> Result<coursecraft_format::SaveReport, String> {
    save_folder_to_slices(dir, course, media, record)
}

fn save_folder_to_slices<B: AsRef<[u8]> + Sync>(
    dir: &Path,
    course: &Course,
    media: &[(String, B)],
    record: &mut FolderRecord,
) -> Result<coursecraft_format::SaveReport, String> {
    coursecraft_format::save_project_folder(dir, course, media, record).map_err(|e| match e {
        coursecraft_format::FormatError::Zip(detail) => {
            format!("Failed to write the project folder: {detail}")
        }
        other => format!("Save failed: {}", plain_error(&other)),
    })
}

/// Open a project folder, with the record the next save compares against.
///
/// # Errors
/// Returns a sentence when the folder cannot be read or is not a CourseCraft
/// project.
pub fn open_folder_from(path: &Path) -> Result<(LoadedCourse, FolderRecord), String> {
    let opened = coursecraft_format::open_project_folder(path).map_err(|e| {
        format!(
            "This folder can't be opened. It may be damaged or not a CourseCraft project folder. The folder has not been changed. ({})",
            plain_error(&e)
        )
    })?;
    Ok(((opened.project.course, opened.project.media), opened.record))
}

/// A check run on the written temp file; `Err` carries a plain reason.
pub type Verify<'a> = dyn Fn(&Path) -> Result<(), String> + 'a;

/// Seams the tests use to inject failures. Real saves use [`Hooks::default`].
pub struct Hooks<'a> {
    /// Runs on the flushed temp file just before verification.
    pub after_write: &'a dyn Fn(&Path) -> std::io::Result<()>,
    /// Checked after verification and immediately before the atomic rename.
    /// Returning `false` aborts the commit, removes the temp file, and leaves
    /// the target untouched.
    pub should_commit: &'a dyn Fn() -> bool,
    /// Moves the temp file over the target.
    pub rename: &'a dyn Fn(&Path, &Path) -> std::io::Result<()>,
    /// Pause between retries of a locked file.
    pub retry_delay: std::time::Duration,
}

impl Default for Hooks<'_> {
    fn default() -> Self {
        Self {
            after_write: &|_| Ok(()),
            should_commit: &|| true,
            rename: &|from, to| std::fs::rename(from, to),
            retry_delay: std::time::Duration::from_millis(400),
        }
    }
}

/// How many times a locked file is tried before giving up (about 2 s in all).
const LOCK_ATTEMPTS: u32 = 5;

/// What a person sees when the file stays locked.
pub const LOCKED_MESSAGE: &str =
    "Another app, such as a sync service, is using this file. Try again in a moment.";

/// Whether an error is the kind a sync service or another app holding the file
/// produces: a permission or sharing violation.
fn is_lock_error(error: &std::io::Error) -> bool {
    if matches!(
        error.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ResourceBusy
    ) {
        return true;
    }
    // Windows: ERROR_SHARING_VIOLATION (32) and ERROR_LOCK_VIOLATION (33).
    matches!(error.raw_os_error(), Some(32 | 33))
}

/// Run `step`, trying again while it fails with a lock error.
fn with_retries(
    delay: std::time::Duration,
    mut step: impl FnMut() -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut attempt = 1;
    loop {
        match step() {
            Err(e) if is_lock_error(&e) => {
                if attempt >= LOCK_ATTEMPTS {
                    return Err(std::io::Error::new(e.kind(), LOCKED_MESSAGE));
                }
                attempt += 1;
                std::thread::sleep(delay);
            }
            other => return other,
        }
    }
}

/// Write `bytes` to `path` atomically: write a sibling temp file in the same
/// directory, flush it to disk, then rename it over the target and flush the
/// directory. The temp file is removed on error, so a crash mid-write never
/// leaves a truncated target.
///
/// # Errors
/// Returns the underlying I/O error if the write or rename fails.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_atomic_with(path, bytes, None, &Hooks::default())
}

/// [`write_atomic`] with an optional check of the temp file before the rename
/// and injectable steps. A failed check leaves the target untouched and returns
/// an error carrying the check's message.
///
/// # Errors
/// Returns the underlying I/O error, or `InvalidData` when `verify` fails.
pub fn write_atomic_with(
    path: &Path,
    bytes: &[u8],
    verify: Option<&Verify<'_>>,
    hooks: &Hooks<'_>,
) -> std::io::Result<()> {
    write_atomic_stream_with(
        path,
        &mut |file| std::io::Write::write_all(file, bytes),
        verify,
        hooks,
    )
}

static TMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `private` creates the file readable by its owner only (mode 0600 on Unix), so a
/// secret is never briefly readable by others.
pub(crate) fn create_unique_temp(
    path: &Path,
    private: bool,
) -> std::io::Result<(PathBuf, std::fs::File)> {
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let pid = std::process::id();
    for attempt in 0..16 {
        let tmp = if attempt == 0 {
            path.with_file_name(format!("{file_name}.tmp-{pid}"))
        } else {
            let seq = TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            path.with_file_name(format!("{file_name}.tmp-{pid}-{seq}"))
        };
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        match options.open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                return Err(std::io::Error::new(
                    e.kind(),
                    "This folder is read-only or doesn't allow saving here.",
                ));
            }
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "Couldn't create a temporary file for saving.",
    ))
}

pub(crate) fn write_atomic_stream_with(
    path: &Path,
    write_file: &mut dyn FnMut(&mut std::fs::File) -> std::io::Result<()>,
    verify: Option<&Verify<'_>>,
    hooks: &Hooks<'_>,
) -> std::io::Result<()> {
    write_atomic_stream_mode(path, write_file, verify, hooks, false)
}

/// [`write_atomic`] for a file that holds secrets: the temp file is created readable
/// by its owner only, so there is no moment when others can read it.
///
/// # Errors
/// Returns the underlying I/O error if the write or rename fails.
pub fn write_atomic_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_atomic_stream_mode(
        path,
        &mut |file| std::io::Write::write_all(file, bytes),
        None,
        &Hooks::default(),
        true,
    )
}

fn write_atomic_stream_mode(
    path: &Path,
    write_file: &mut dyn FnMut(&mut std::fs::File) -> std::io::Result<()>,
    verify: Option<&Verify<'_>>,
    hooks: &Hooks<'_>,
    private: bool,
) -> std::io::Result<()> {
    let (tmp, file) = create_unique_temp(path, private)?;
    let result = write_and_swap(path, &tmp, file, write_file, verify, hooks);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn write_and_swap(
    path: &Path,
    tmp: &Path,
    mut file: std::fs::File,
    write_file: &mut dyn FnMut(&mut std::fs::File) -> std::io::Result<()>,
    verify: Option<&Verify<'_>>,
    hooks: &Hooks<'_>,
) -> std::io::Result<()> {
    write_file(&mut file)?;
    file.sync_all()?;
    drop(file);
    (hooks.after_write)(tmp)?;
    if let Some(check) = verify {
        check(tmp).map_err(|msg| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "The saved copy did not pass its check, so the existing file was kept. ({msg})"
                ),
            )
        })?;
    }
    if !(hooks.should_commit)() {
        let _ = std::fs::remove_file(tmp);
        return Ok(());
    }
    with_retries(hooks.retry_delay, || (hooks.rename)(tmp, path))?;
    sync_parent_dir(path);
    Ok(())
}

/// Flush the directory entry so the rename survives a power cut. Unix only; an
/// error is ignored.
fn sync_parent_dir(path: &Path) {
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        let dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        if let Ok(handle) = std::fs::File::open(dir) {
            let _ = handle.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Whether a process with this id is running. Used to tell a temp file left by
/// a crashed save from one another running copy is writing right now.
fn process_alive(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(true)
    }
    #[cfg(windows)]
    {
        std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
            .unwrap_or(true)
    }
    #[cfg(not(any(unix, windows)))]
    {
        true
    }
}

/// Remove `<name>.tmp-<pid>` files next to `path` whose process is gone: the
/// leftovers of a save that was killed. Opening never reads them. A file whose
/// suffix is not a number, or whose process is alive, is left alone.
pub fn remove_stale_temps(path: &Path) {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let prefix = format!("{name}.tmp-");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        let Some(pid) =
            file_name
                .strip_prefix(&prefix)
                .and_then(|rest| match rest.split_once('-') {
                    Some((pid_part, seq_part)) if seq_part.parse::<u64>().is_ok() => {
                        pid_part.parse::<u32>().ok()
                    }
                    Some(_) => None,
                    None => rest.parse::<u32>().ok(),
                })
        else {
            continue;
        };
        if !process_alive(pid) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Open a `.ccraft` archive or bare `.json` course from disk, with any available
/// referenced files from the JSON course's sibling `media/` folder.
///
/// # Errors
/// Returns an error if the file cannot be read or parsed.
pub fn open_from(path: &Path) -> Result<LoadedCourse, String> {
    if path.is_dir() {
        return open_folder_from(path).map(|(loaded, _)| loaded);
    }
    let damaged = |detail: String| {
        format!(
            "This file can't be opened. It may be damaged or not a CourseCraft project. The file has not been changed. ({detail})"
        )
    };
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        let json_str = std::fs::read_to_string(path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::InvalidData {
                damaged(e.to_string())
            } else {
                format!("Failed to read file: {e}")
            }
        })?;
        let mut course = Course::from_json(&json_str).map_err(|e| damaged(e.to_string()))?;
        course.accepted_checks = coursecraft_format::read_sibling_checks(path);
        let media = read_sibling_media(path, &course)?;
        Ok((course, media))
    } else {
        let proj = coursecraft_format::open_ccraft_file_io(path).map_err(|e| match e {
            coursecraft_format::OpenCcraftError::Io(io) => format!("Failed to read file: {io}"),
            coursecraft_format::OpenCcraftError::Format(
                coursecraft_format::FormatError::ThemePack,
            ) => coursecraft_ui_egui::tl!(
                "This is a theme pack, not a course. Open it from Design, Themes, Open theme pack."
            )
            .to_owned(),
            coursecraft_format::OpenCcraftError::Format(fe) => damaged(fe.to_string()),
        })?;
        Ok((proj.course, proj.media))
    }
}

/// Read the files a bare `course.json` uses from the `media/` folder beside it:
/// each single file it names, and every file under each web folder it names.
///
/// # Errors
/// Returns a sentence when a web folder is too big, has an unsafe name, or
/// cannot be read. A single file that is missing is left out, as before.
fn read_sibling_media(path: &Path, course: &Course) -> Result<Vec<MediaItem>, String> {
    let Some(parent) = path.parent() else {
        return Ok(Vec::new());
    };
    let Ok(media_dir) = parent.join("media").canonicalize() else {
        return Ok(Vec::new());
    };

    let mut files = BTreeSet::new();
    let mut folders = BTreeSet::new();
    for reference in media_references(course) {
        match reference.src.strip_suffix('/') {
            // A web folder is listed with a trailing slash.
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

    let mut media: Vec<MediaItem> = files
        .into_iter()
        .filter_map(|src| {
            coursecraft_format::read_contained_media(
                &media_dir,
                &src,
                coursecraft_format::MAX_ENTRY_BYTES,
            )
            .map(|bytes| (src, bytes))
        })
        .collect();
    for folder in folders {
        if !media_dir.join(&folder).is_dir() {
            continue;
        }
        let found = coursecraft_format::read_media_folder(
            &media_dir,
            &folder,
            coursecraft_course::WEB_MAX_FILES,
            coursecraft_course::WEB_MAX_BYTES,
        )
        .map_err(|e| format!("The web folder {folder} can't be read: {}", plain_error(&e)))?;
        for item in found {
            if !media.iter().any(|(name, _)| name == &item.0) {
                media.push(item);
            }
        }
    }
    Ok(media)
}

/// A folder copied into `media/web/<name>/` for a web object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebFolderImport {
    /// The folder path relative to `media/`, always `web/<name>`.
    pub path: String,
    /// The entry file relative to the folder.
    pub entry: String,
    /// The copied files, keyed by their path relative to `media/`.
    pub files: Vec<MediaItem>,
}

/// The result of copying a web folder: either an immediate entry file or
/// several top-level HTML files for the author to choose between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebFolderOutcome {
    Ready(WebFolderImport),
    ChooseEntry {
        path: String,
        entries: Vec<String>,
        files: Vec<MediaItem>,
    },
}

fn allocate_web_path(raw_name: &str, existing: &[String]) -> String {
    let stem: String = raw_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let stem = stem.trim_matches('-');
    let stem = if stem.is_empty() { "web" } else { stem };

    let mut counter = 1u32;
    loop {
        let candidate = if counter == 1 {
            format!("web/{stem}")
        } else {
            format!("web/{stem}-{counter}")
        };
        let taken = existing
            .iter()
            .any(|name| name == &candidate || name.starts_with(&format!("{candidate}/")));
        if !taken {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

fn is_html_filename(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}

/// Copy a folder of HTML, CSS, JavaScript and media into media entries.
///
/// Hidden files and symlinks are skipped. The copy is rejected when it has
/// more than [`coursecraft_course::WEB_MAX_FILES`] files or more than
/// [`coursecraft_course::WEB_MAX_BYTES`] bytes. `existing` holds the current
/// media keys so the new `web/<name>/` does not collide with one already there.
///
/// # Errors
/// Returns a sentence when the folder cannot be read, has no `index.html` at
/// its root, contains a name that is not valid UTF-8, or exceeds the caps.
pub fn import_web_folder(folder: &Path, existing: &[String]) -> Result<WebFolderImport, String> {
    match import_web_folder_or_choose(folder, existing)? {
        WebFolderOutcome::Ready(import) => Ok(import),
        WebFolderOutcome::ChooseEntry { .. } => {
            Err("The folder needs an index.html file at its top level.".to_owned())
        }
    }
}

/// Copy a folder of HTML, CSS, JavaScript and media into media entries,
/// auto-selecting `index.html` or a sole top-level HTML file, or returning the
/// sorted top-level HTML choices when several exist.
///
/// # Errors
/// Returns a sentence when the folder cannot be read, has no top-level HTML
/// file, contains an unsafe or non-UTF-8 name, or exceeds the caps.
pub fn import_web_folder_or_choose(
    folder: &Path,
    existing: &[String],
) -> Result<WebFolderOutcome, String> {
    let raw_name = folder
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("web");
    let path = allocate_web_path(raw_name, existing);

    let mut files = Vec::new();
    let mut bytes: u64 = 0;
    collect_web_folder(folder, &path, 0, &mut files, &mut bytes)
        .map_err(CollectWebError::into_string)?;

    let prefix = format!("{path}/");
    if files
        .iter()
        .any(|(name, _)| name == &format!("{prefix}index.html"))
    {
        return Ok(WebFolderOutcome::Ready(WebFolderImport {
            path,
            entry: "index.html".to_owned(),
            files,
        }));
    }

    let mut html_entries: Vec<String> = files
        .iter()
        .filter_map(|(name, _)| {
            let rel = name.strip_prefix(&prefix)?;
            (!rel.contains('/') && is_html_filename(rel)).then(|| rel.to_owned())
        })
        .collect();
    html_entries.sort();

    match html_entries.as_slice() {
        [] => Err(
            "The folder has no HTML file at its top level. Choose a folder containing an .html or .htm file."
                .to_owned(),
        ),
        [single] => Ok(WebFolderOutcome::Ready(WebFolderImport {
            path,
            entry: single.clone(),
            files,
        })),
        _ => Ok(WebFolderOutcome::ChooseEntry {
            path,
            entries: html_entries,
            files,
        }),
    }
}

/// Copy a single HTML file (and its folder, or just the HTML file and its local
/// relative `src`/`href` assets when the folder exceeds the web caps) into
/// `media/web/<name>/`.
///
/// # Errors
/// Returns a sentence when the file cannot be read, has an unsafe or non-UTF-8
/// name, or exceeds the web file/byte caps.
pub fn import_web_file(file: &Path, existing: &[String]) -> Result<WebFolderImport, String> {
    let metadata = std::fs::symlink_metadata(file)
        .map_err(|e| format!("Couldn't read {}: {e}", file.display()))?;
    let file_type = metadata.file_type();
    if file_type.is_symlink() || !file_type.is_file() {
        return Err(format!("{} is not a regular file.", file.display()));
    }

    let Some(os_name) = file.file_name() else {
        return Err("The chosen path has no file name.".to_owned());
    };
    let Some(entry) = os_name.to_str() else {
        return Err("The file name is not valid UTF-8.".to_owned());
    };
    if entry.starts_with('.') {
        return Err("Hidden files starting with '.' can't be imported.".to_owned());
    }
    if !is_safe_relative_path(entry) {
        return Err(format!(
            "The name {entry:?} can't be used in a project (it has a character such as : or \" in it). Rename it and try again."
        ));
    }
    if metadata.len() > coursecraft_course::WEB_MAX_BYTES {
        return Err(format!(
            "The file is larger than {} MiB.",
            coursecraft_course::WEB_MAX_BYTES / (1024 * 1024)
        ));
    }

    let parent = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let raw_stem =
        if entry.eq_ignore_ascii_case("index.html") || entry.eq_ignore_ascii_case("index.htm") {
            parent
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("web")
        } else {
            file.file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("web")
        };
    let path = allocate_web_path(raw_stem, existing);
    let entry_key = format!("{path}/{entry}");
    if !is_safe_relative_path(&entry_key) {
        return Err(format!(
            "The name {entry:?} can't be used in a project (it has a character such as : or \" in it). Rename it and try again."
        ));
    }

    let mut files = Vec::new();
    let mut bytes: u64 = 0;
    match collect_web_folder(parent, &path, 0, &mut files, &mut bytes) {
        Ok(()) => {
            if files.iter().any(|(name, _)| name == &entry_key) {
                return Ok(WebFolderImport {
                    path,
                    entry: entry.to_owned(),
                    files,
                });
            }
        }
        Err(CollectWebError::Other(err)) => return Err(err),
        Err(CollectWebError::Cap(_)) => {}
    }

    let html_bytes =
        std::fs::read(file).map_err(|e| format!("Couldn't read {}: {e}", file.display()))?;
    let html_len = u64::try_from(html_bytes.len()).unwrap_or(u64::MAX);
    if html_len > coursecraft_course::WEB_MAX_BYTES {
        return Err(format!(
            "The file is larger than {} MiB.",
            coursecraft_course::WEB_MAX_BYTES / (1024 * 1024)
        ));
    }

    let html_text = String::from_utf8_lossy(&html_bytes);
    let refs = extract_html_src_href_refs(&html_text);
    let mut files = vec![(entry_key, html_bytes)];
    let mut bytes = html_len;

    for raw_ref in refs {
        let Some(segments) = normalize_local_ref(&raw_ref) else {
            continue;
        };
        if segments.len() > WEB_MAX_DEPTH + 1 {
            continue;
        }
        let rel = segments.join("/");
        let key = format!("{path}/{rel}");
        if files.iter().any(|(existing_key, _)| existing_key == &key)
            || !is_safe_relative_path(&key)
        {
            continue;
        }

        let mut cur = parent.to_path_buf();
        let mut file_meta = None;
        for (idx, seg) in segments.iter().enumerate() {
            cur.push(seg);
            let Ok(meta) = std::fs::symlink_metadata(&cur) else {
                file_meta = None;
                break;
            };
            let ft = meta.file_type();
            if ft.is_symlink() {
                file_meta = None;
                break;
            }
            let is_last = idx + 1 == segments.len();
            if (is_last && !ft.is_file()) || (!is_last && !ft.is_dir()) {
                file_meta = None;
                break;
            }
            if is_last {
                file_meta = Some(meta);
            }
        }
        let Some(meta) = file_meta else {
            continue;
        };

        if files.len() >= coursecraft_course::WEB_MAX_FILES {
            return Err(format!(
                "The folder has more than {} files.",
                coursecraft_course::WEB_MAX_FILES
            ));
        }
        let declared = meta.len();
        if bytes.saturating_add(declared) > coursecraft_course::WEB_MAX_BYTES {
            return Err(format!(
                "The folder is larger than {} MiB.",
                coursecraft_course::WEB_MAX_BYTES / (1024 * 1024)
            ));
        }
        let data =
            std::fs::read(&cur).map_err(|e| format!("Couldn't read {}: {e}", cur.display()))?;
        let actual_len = u64::try_from(data.len()).unwrap_or(u64::MAX);
        if bytes.saturating_add(actual_len) > coursecraft_course::WEB_MAX_BYTES {
            return Err(format!(
                "The folder is larger than {} MiB.",
                coursecraft_course::WEB_MAX_BYTES / (1024 * 1024)
            ));
        }
        bytes = bytes.saturating_add(actual_len);
        files.push((key, data));
    }

    Ok(WebFolderImport {
        path,
        entry: entry.to_owned(),
        files,
    })
}

/// Copy a local PDF file into `media/web/<name>/` as a single-file web object.
///
/// # Errors
/// Returns a sentence when the file cannot be read, is not a `.pdf` file, has
/// an unsafe or non-UTF-8 name, or exceeds [`coursecraft_course::WEB_MAX_BYTES`].
pub fn import_web_pdf(file: &Path, existing: &[String]) -> Result<WebFolderImport, String> {
    let metadata = std::fs::symlink_metadata(file)
        .map_err(|e| format!("Couldn't read {}: {e}", file.display()))?;
    let file_type = metadata.file_type();
    if file_type.is_symlink() || !file_type.is_file() {
        return Err(format!("{} is not a regular file.", file.display()));
    }

    let Some(os_name) = file.file_name() else {
        return Err("The chosen path has no file name.".to_owned());
    };
    let Some(entry) = os_name.to_str() else {
        return Err("The file name is not valid UTF-8.".to_owned());
    };
    if entry.starts_with('.') {
        return Err("Hidden files starting with '.' can't be imported.".to_owned());
    }
    let is_pdf = Path::new(entry)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
    if !is_pdf {
        return Err("Choose a .pdf file.".to_owned());
    }
    if !is_safe_relative_path(entry) {
        return Err(format!(
            "The name {entry:?} can't be used in a project (it has a character such as : or \" in it). Rename it and try again."
        ));
    }
    if metadata.len() > coursecraft_course::WEB_MAX_BYTES {
        return Err(format!(
            "The file is larger than {} MiB.",
            coursecraft_course::WEB_MAX_BYTES / (1024 * 1024)
        ));
    }

    let raw_stem = file
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("pdf");
    let path = allocate_web_path(raw_stem, existing);
    let entry_key = format!("{path}/{entry}");
    if !is_safe_relative_path(&entry_key) {
        return Err(format!(
            "The name {entry:?} can't be used in a project (it has a character such as : or \" in it). Rename it and try again."
        ));
    }

    let bytes =
        std::fs::read(file).map_err(|e| format!("Couldn't read {}: {e}", file.display()))?;
    let actual_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if actual_len > coursecraft_course::WEB_MAX_BYTES {
        return Err(format!(
            "The file is larger than {} MiB.",
            coursecraft_course::WEB_MAX_BYTES / (1024 * 1024)
        ));
    }

    Ok(WebFolderImport {
        path,
        entry: entry.to_owned(),
        files: vec![(entry_key, bytes)],
    })
}

fn extract_html_src_href_refs(html: &str) -> Vec<String> {
    let bytes = html.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let matched_len = if bytes
            .get(i..i + 4)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"href"))
        {
            4
        } else if bytes
            .get(i..i + 3)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"src"))
        {
            3
        } else {
            i += 1;
            continue;
        };
        if i > 0 {
            let prev = bytes[i - 1];
            if prev.is_ascii_alphanumeric() || prev == b'-' || prev == b'_' || prev == b':' {
                i += 1;
                continue;
            }
        }
        let mut j = i + matched_len;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= bytes.len() || bytes[j] != b'=' {
            i += matched_len;
            continue;
        }
        j += 1;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= bytes.len() {
            break;
        }
        let quote = bytes[j];
        let (start, end, next_i) = if quote == b'"' || quote == b'\'' {
            let start = j + 1;
            let mut k = start;
            while k < bytes.len() && bytes[k] != quote {
                k += 1;
            }
            if k >= bytes.len() {
                break;
            }
            (start, k, k + 1)
        } else {
            let start = j;
            let mut k = start;
            while k < bytes.len()
                && !bytes[k].is_ascii_whitespace()
                && bytes[k] != b'>'
                && !(bytes[k] == b'/' && bytes.get(k + 1) == Some(&b'>'))
            {
                k += 1;
            }
            (start, k, k)
        };
        if let Some(raw) = html.get(start..end) {
            out.push(raw.replace("&amp;", "&"));
        }
        i = next_i;
    }
    out
}

fn normalize_local_ref(raw: &str) -> Option<Vec<&str>> {
    let mut val = raw.trim();
    if let Some((before, _)) = val.split_once('#') {
        val = before;
    }
    if let Some((before, _)) = val.split_once('?') {
        val = before;
    }
    val = val.trim();
    if val.is_empty() || val.starts_with('#') || val.starts_with('/') {
        return None;
    }
    if let Some(colon) = val.find(':')
        && val.find('/').is_none_or(|slash| colon < slash)
    {
        return None;
    }
    while let Some(rest) = val.strip_prefix("./") {
        val = rest;
    }
    if val.is_empty() {
        return None;
    }
    let mut segments = Vec::new();
    for seg in val.split('/') {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || seg.starts_with('.')
            || seg.contains('\\')
            || seg.contains(':')
            || seg.contains('"')
            || seg.chars().any(char::is_control)
        {
            return None;
        }
        segments.push(seg);
    }
    (!segments.is_empty()).then_some(segments)
}

enum CollectWebError {
    Cap(String),
    Other(String),
}

impl CollectWebError {
    fn into_string(self) -> String {
        match self {
            Self::Cap(msg) | Self::Other(msg) => msg,
        }
    }
}

/// How deep a web folder may nest before it is refused.
const WEB_MAX_DEPTH: usize = 32;

fn collect_web_folder(
    dir: &Path,
    prefix: &str,
    depth: usize,
    files: &mut Vec<MediaItem>,
    bytes: &mut u64,
) -> Result<(), CollectWebError> {
    if depth > WEB_MAX_DEPTH {
        return Err(CollectWebError::Cap(format!(
            "The folder is nested more than {WEB_MAX_DEPTH} levels deep."
        )));
    }
    let entries = std::fs::read_dir(dir).map_err(|e| {
        CollectWebError::Other(format!("Couldn't read the folder {}: {e}", dir.display()))
    })?;
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);

    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(CollectWebError::Other(
                "The folder contains a file name that is not valid UTF-8.".to_owned(),
            ));
        };
        if name.starts_with('.') {
            continue;
        }
        let file_type = match entry.path().symlink_metadata() {
            Ok(metadata) => metadata.file_type(),
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        let next_prefix = format!("{prefix}/{name}");
        if !is_safe_relative_path(&next_prefix) {
            return Err(CollectWebError::Other(format!(
                "The name {name:?} can't be used in a project (it has a character such as : or \" in it). Rename it and try again."
            )));
        }
        if file_type.is_dir() {
            collect_web_folder(&entry.path(), &next_prefix, depth + 1, files, bytes)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        if files.len() >= coursecraft_course::WEB_MAX_FILES {
            return Err(CollectWebError::Cap(format!(
                "The folder has more than {} files.",
                coursecraft_course::WEB_MAX_FILES
            )));
        }
        // Check the size before the file is read, so one huge file is never held in memory.
        let declared = entry
            .metadata()
            .map_err(|e| {
                CollectWebError::Other(format!("Couldn't read {}: {e}", entry.path().display()))
            })?
            .len();
        if bytes.saturating_add(declared) > coursecraft_course::WEB_MAX_BYTES {
            return Err(CollectWebError::Cap(format!(
                "The folder is larger than {} MiB.",
                coursecraft_course::WEB_MAX_BYTES / (1024 * 1024)
            )));
        }
        let data = std::fs::read(entry.path()).map_err(|e| {
            CollectWebError::Other(format!("Couldn't read {}: {e}", entry.path().display()))
        })?;
        let actual = u64::try_from(data.len()).unwrap_or(u64::MAX);
        if bytes.saturating_add(actual) > coursecraft_course::WEB_MAX_BYTES {
            return Err(CollectWebError::Cap(format!(
                "The folder is larger than {} MiB.",
                coursecraft_course::WEB_MAX_BYTES / (1024 * 1024)
            )));
        }
        *bytes = bytes.saturating_add(actual);
        files.push((next_prefix, data));
    }
    Ok(())
}

/// Open a native file picker dialog to select an image file.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_image_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!(
                "Images (*.png, *.jpg, *.jpeg, *.webp, *.gif, *.svg, *.emf, *.wmf)"
            ),
            &["png", "jpg", "jpeg", "webp", "gif", "svg", "emf", "wmf"],
        )
        .pick_file()
}

/// Open a native file picker dialog to select one or more image files.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_image_files() -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!(
                "Images (*.png, *.jpg, *.jpeg, *.webp, *.gif, *.svg, *.emf, *.wmf)"
            ),
            &["png", "jpg", "jpeg", "webp", "gif", "svg", "emf", "wmf"],
        )
        .pick_files()
}

/// Open a native file picker dialog to select an audio file.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_audio_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Audio (*.mp3, *.wav, *.ogg, *.m4a)"),
            &["mp3", "wav", "ogg", "m4a"],
        )
        .pick_file()
}

/// Open a native file picker dialog to select a video file.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_video_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Video (*.mp4, *.webm, *.mov, *.m4v)"),
            &coursecraft_ui_egui::VIDEO_IMPORT_EXTENSIONS,
        )
        .pick_file()
}

/// Open a native folder picker for spelling dictionaries.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_dictionary_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}

/// Open a native folder picker for a web object's files.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_web_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}

/// Open a native file picker dialog to select an HTML file for a web object.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_web_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("HTML (*.html, *.htm)"),
            &["html", "htm"],
        )
        .pick_file()
}

/// Open a native file picker dialog to select a PDF file for a web object.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_web_pdf_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(coursecraft_ui_egui::tl!("PDF (*.pdf)"), &["pdf"])
        .pick_file()
}

/// Open a native file picker dialog to select a Lottie animation.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_lottie_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Lottie (*.json, *.lottie)"),
            &["json", "lottie"],
        )
        .pick_file()
}

/// Open a native file picker dialog to select one or more font files.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_font_files() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Fonts (*.ttf, *.otf)"),
            &["ttf", "otf"],
        )
        .pick_files()
        .unwrap_or_default()
}

/// Open a native file picker dialog to select a WebVTT caption file.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_captions_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Captions (*.vtt, *.srt)"),
            &["vtt", "srt"],
        )
        .pick_file()
}

/// Open a native file picker dialog to select a PowerPoint presentation (.pptx).
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_pptx_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("PowerPoint Presentation (*.pptx)"),
            &["pptx"],
        )
        .pick_file()
}

/// Open a native file picker dialog to select a SCORM package (.zip).
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_scorm_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(coursecraft_ui_egui::tl!("SCORM package (*.zip)"), &["zip"])
        .pick_file()
}

/// Open a native file picker dialog to select a document for AI outlining.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_document_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Documents (*.docx, *.txt, *.md)"),
            &["docx", "txt", "md"],
        )
        .pick_file()
}

/// Open a native file picker dialog to select an XLIFF translation.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_xliff_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Translation files (*.xlf, *.xliff, *.csv)"),
            &["xlf", "xliff", "csv"],
        )
        .pick_file()
}

/// Open a native file picker dialog to select a CSV file of quiz questions.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_csv_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(coursecraft_ui_egui::tl!("Questions (*.csv)"), &["csv"])
        .pick_file()
}

/// Open a native file picker dialog to select one or more review CSV files
/// to import as course comments (File › Import feedback…).
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_feedback_csv_files() -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Review feedback (*.csv)"),
            &["csv"],
        )
        .pick_files()
}

/// Open a native save dialog for a translation file.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_xliff_save_file(default_title: &str, format: TranslationFormat) -> Option<PathBuf> {
    let sanitized_title = default_title
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        .trim()
        .to_string();
    let stem = if sanitized_title.is_empty() {
        "course"
    } else {
        &sanitized_title
    };
    let extension = format.extension();
    let filter = match format {
        TranslationFormat::Csv => coursecraft_ui_egui::tl!("Translation CSV (*.csv)"),
        _ => coursecraft_ui_egui::tl!("XLIFF Translation (*.xlf)"),
    };
    let res = rfd::FileDialog::new()
        .add_filter(filter, &[extension])
        .set_file_name(format!("{stem}.{extension}"))
        .save_file();
    res.map(|mut path| {
        if path.extension().is_none() {
            path.set_extension(extension);
        }
        path
    })
}

/// Open a native save dialog for a rendered PNG such as a certificate.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_image_save_file(default_name: &str) -> Option<PathBuf> {
    let name = default_name.trim();
    let name = if name.is_empty() {
        "certificate.png"
    } else {
        name
    };
    let res = rfd::FileDialog::new()
        .add_filter(coursecraft_ui_egui::tl!("PNG image (*.png)"), &["png"])
        .set_file_name(name)
        .save_file();
    res.map(|mut path| {
        if path.extension().is_none() {
            path.set_extension("png");
        }
        path
    })
}

/// Open a native save dialog for a text file the editor made, such as the
/// course report. The filter follows `default_name`'s extension (`.md`,
/// `.json`), which is added back if the author removes it.
pub fn pick_text_save_file(default_name: &str) -> Option<PathBuf> {
    if default_name.ends_with(".ccplayer.json") {
        return rfd::FileDialog::new()
            .add_filter(
                coursecraft_ui_egui::tl!("CourseCraft Player (*.ccplayer.json)"),
                &["ccplayer.json", "json"],
            )
            .set_file_name(default_name)
            .save_file()
            .map(|mut path| {
                let lower = path.to_string_lossy().to_ascii_lowercase();
                if !lower.ends_with(".ccplayer.json") && path.extension().is_none() {
                    let stem = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if !stem.is_empty() {
                        path.set_file_name(format!("{stem}.ccplayer.json"));
                    }
                }
                path
            });
    }
    let ext = Path::new(default_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("txt")
        .to_owned();
    let label = match ext.as_str() {
        "md" => coursecraft_ui_egui::tl!("Markdown (*.md)"),
        "json" => coursecraft_ui_egui::tl!("JSON (*.json)"),
        _ => coursecraft_ui_egui::tl!("Text (*.txt)"),
    };
    rfd::FileDialog::new()
        .add_filter(label, &[ext.as_str()])
        .set_file_name(default_name)
        .save_file()
        .map(|mut path| {
            if path.extension().is_none() {
                path.set_extension(&ext);
            }
            path
        })
}

/// Open a native file picker for a `.ccplayer.json` player preset file.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_player_preset_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("CourseCraft Player (*.ccplayer.json)"),
            &["ccplayer.json", "json"],
        )
        .pick_file()
}

/// Open a native save dialog for a media file taken out of the course.
///
/// The dialog proposes `default_name` and filters on its extension.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_media_save_file(default_name: &str) -> Option<PathBuf> {
    let name = default_name.trim();
    let name = if name.is_empty() { "media" } else { name };
    let mut dialog = rfd::FileDialog::new().set_file_name(name);
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric()));
    if let Some(ref ext) = ext {
        dialog = dialog.add_filter(
            coursecraft_ui_egui::i18n::translate_with(
                "{upper} file (*.{ext})",
                &[("upper", &ext.to_ascii_uppercase()), ("ext", ext)],
            ),
            &[ext],
        );
    }
    dialog.save_file().map(|mut path| {
        if path.extension().is_none()
            && let Some(ref ext) = ext
        {
            path.set_extension(ext);
        }
        path
    })
}

/// Open a native save dialog for a published package: a `.zip`, or an `.imscc` for a Common
/// Cartridge (`extension`).
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_publish_save_file(
    default_title: &str,
    standard: &str,
    extension: &str,
) -> Option<PathBuf> {
    let sanitized_title = default_title
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        .trim()
        .to_string();
    let stem = if sanitized_title.is_empty() {
        "course"
    } else {
        &sanitized_title
    };
    let default_name = format!("{stem}-{standard}.{extension}");
    let filter = if extension == "imscc" {
        coursecraft_ui_egui::tl!("Common Cartridge (*.imscc)")
    } else {
        coursecraft_ui_egui::tl!("Zip archive (*.zip)")
    };
    let res = rfd::FileDialog::new()
        .add_filter(filter, &[extension])
        .set_file_name(&default_name)
        .save_file();
    res.map(|mut path| {
        if path.extension().is_none() {
            path.set_extension(extension);
        }
        path
    })
}

/// Open a native file picker dialog to select a `.ccraft` or `.json` file to open,
/// or a Storyline `.story` project to import.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_open_file() -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new();
    let dialog = if coursecraft_story::IMPORT_ENABLED {
        dialog
            .add_filter(
                coursecraft_ui_egui::tl!("Projects (*.ccraft, *.json, *.story)"),
                &["ccraft", "json", "story", "cctheme"],
            )
            .add_filter(
                coursecraft_ui_egui::tl!("CourseCraft Project (*.ccraft, *.json)"),
                &["ccraft", "json"],
            )
            .add_filter(
                coursecraft_ui_egui::tl!("Storyline Project, experimental (*.story)"),
                &["story"],
            )
            .add_filter(coursecraft_ui_egui::tl!("SCORM package (*.zip)"), &["zip"])
            .add_filter(
                coursecraft_ui_egui::tl!("Theme pack (*.cctheme)"),
                &["cctheme"],
            )
    } else {
        dialog
            .add_filter(
                coursecraft_ui_egui::tl!("CourseCraft Project (*.ccraft, *.json)"),
                &["ccraft", "json", "cctheme"],
            )
            .add_filter(
                coursecraft_ui_egui::tl!("Theme pack (*.cctheme)"),
                &["cctheme"],
            )
    };
    dialog.pick_file()
}

/// Open a native file dialog for a theme pack.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_theme_pack_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Theme pack (*.cctheme)"),
            &["cctheme"],
        )
        .pick_file()
}

/// Open a native save dialog for a theme pack, proposing `file_name`.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_theme_pack_save_file(file_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("Theme pack (*.cctheme)"),
            &["cctheme"],
        )
        .set_file_name(file_name)
        .save_file()
        .map(|mut path| {
            if !coursecraft_format::is_theme_pack_path(&path) {
                path.set_extension(coursecraft_format::PACK_EXTENSION);
            }
            path
        })
}

/// Open a native folder picker to choose a project folder to open.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_project_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}

/// Open a native save dialog to name a new project folder, `<name>.ccraft-folder`.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_save_folder(default_title: &str) -> Option<PathBuf> {
    let sanitized_title = default_title
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        .trim()
        .to_string();
    let title_stem = if sanitized_title.is_empty() {
        "Untitled"
    } else {
        &sanitized_title
    };
    let default_name = format!("{title_stem}.{}", coursecraft_format::FOLDER_EXTENSION);
    rfd::FileDialog::new()
        .set_file_name(&default_name)
        .save_file()
        .map(|mut path| {
            if path.extension().is_none() {
                path.set_extension(coursecraft_format::FOLDER_EXTENSION);
            }
            path
        })
}

/// Open a native file picker dialog to choose a destination `.ccraft` save path.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn pick_save_file(default_title: &str) -> Option<PathBuf> {
    let sanitized_title = default_title
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        .trim()
        .to_string();
    let title_stem = if sanitized_title.is_empty() {
        "Untitled"
    } else {
        &sanitized_title
    };
    let default_name = format!("{title_stem}.ccraft");
    let res = rfd::FileDialog::new()
        .add_filter(
            coursecraft_ui_egui::tl!("CourseCraft Project (*.ccraft)"),
            &["ccraft"],
        )
        .set_file_name(&default_name)
        .save_file();

    res.map(|mut path| {
        if path.extension().is_none() {
            path.set_extension("ccraft");
        }
        path
    })
}
