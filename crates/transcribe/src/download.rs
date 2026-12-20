//! Transport-agnostic resumable, SHA-256-verified model downloads.
//!
//! Generalized from the Kokoro voice download in the desktop app. The crate
//! itself has no HTTP client: the caller supplies a [`Fetch`]. Files land in
//! a staging folder (`<id>.partial`), are checked against their exact size
//! and SHA-256, get an `installed.json` marker last, and the staging folder
//! is renamed onto the install folder in one step. Cancel keeps `.part`
//! files so the next attempt resumes with an HTTP `Range` offset.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use ring::digest;

use crate::registry::{ManifestFile, ModelSpec};

/// The marker written last into a complete install.
pub const MARKER: &str = "installed.json";

/// Shared between the worker and the caller.
#[derive(Debug, Default)]
pub struct Progress {
    /// Bytes in place (counting files already verified).
    pub done: AtomicU64,
    /// Set by Cancel.
    pub cancel: std::sync::Arc<AtomicBool>,
}

/// How a download ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    /// Cancelled by the author. Partial files are kept for resuming.
    Cancelled,
    /// Anything else, as a plain sentence.
    Failed(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Download cancelled."),
            Self::Failed(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for DownloadError {}

/// What the server answered to a request starting at `offset`.
pub struct Opened {
    /// The body.
    pub reader: Box<dyn Read + Send>,
    /// The body starts at the requested offset (a 206 whose range matches).
    /// When false and the offset was not 0, the body is the whole file.
    pub resumed: bool,
    /// The server says the file is already complete (416).
    pub complete: bool,
}

/// The network, behind a trait so tests run on memory.
pub trait Fetch: Send + Sync {
    /// Start reading `url` from byte `offset`.
    ///
    /// # Errors
    /// A plain sentence.
    fn open(&self, url: &str, offset: u64) -> Result<Opened, String>;
}

/// Where a model's files live under the models folder.
#[derive(Debug, Clone)]
pub struct ModelPaths {
    /// The folder the final install goes in.
    pub install: PathBuf,
    /// The staging folder (a sibling, so the final rename is one step).
    pub staging: PathBuf,
}

impl ModelPaths {
    #[must_use]
    pub fn for_spec(models_root: &Path, spec: &ModelSpec) -> Self {
        Self {
            install: models_root.join(spec.id.as_str()),
            staging: models_root.join(format!("{}.partial", spec.id.as_str())),
        }
    }

    #[must_use]
    pub fn new(install: PathBuf, staging: PathBuf) -> Self {
        Self { install, staging }
    }
}

/// The URL of one file at a pinned revision.
#[must_use]
pub fn file_url(repo: &str, revision: &str, file: &ManifestFile) -> String {
    format!(
        "https://huggingface.co/{repo}/resolve/{revision}/{}",
        file.path
    )
}

/// `bytes 100-199/200` gives 100.
#[must_use]
pub fn parse_content_range_start(value: &str) -> Option<u64> {
    let rest = value.trim().strip_prefix("bytes")?.trim_start();
    rest.split(['-', '/']).next()?.trim().parse().ok()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a file, read in blocks.
///
/// # Errors
/// An I/O error.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    sha256_file_cancellable(path, || false)
}

fn sha256_file_cancellable(path: &Path, cancelled: impl Fn() -> bool) -> std::io::Result<String> {
    // A planted link or special file must never be read through: only a
    // regular file placed at `path` itself counts.
    let meta = path.symlink_metadata()?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    let mut file = File::open(path)?;
    let mut context = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        if cancelled() {
            return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
        }
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        context.update(&buffer[..n]);
    }
    Ok(hex(context.finish().as_ref()))
}

/// The model folder when a complete install is in place: the marker names
/// this revision and every file has its exact size.
#[must_use]
pub fn installed_dir(spec: &ModelSpec, paths: &ModelPaths) -> Option<PathBuf> {
    // Links at the install folder, the marker, or any model file mean the
    // folder was tampered with; never follow them to decide it is installed.
    let install_meta = paths.install.symlink_metadata().ok()?;
    if install_meta.file_type().is_symlink() || !install_meta.is_dir() {
        return None;
    }
    if paths
        .install
        .join(MARKER)
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        return None;
    }
    let marker =
        crate::safetensors_safe::read_model_json(&paths.install, MARKER, 1024 * 1024).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&marker).ok()?;
    if value.get("revision")?.as_str()? != spec.revision {
        return None;
    }
    spec.files
        .iter()
        .all(|f| {
            fs::symlink_metadata(paths.install.join(f.path))
                .is_ok_and(|m| m.is_file() && m.len() == f.size)
        })
        .then(|| paths.install.clone())
}

/// Whether `spec` is completely installed under `models_root`.
#[must_use]
pub fn is_installed(models_root: &Path, spec: &ModelSpec) -> bool {
    installed_dir(spec, &ModelPaths::for_spec(models_root, spec)).is_some()
}

/// Bytes already in the staging folder (finished files and `.part` files).
#[must_use]
pub fn partial_bytes(spec: &ModelSpec, paths: &ModelPaths) -> u64 {
    spec.files
        .iter()
        .map(|f| {
            let done = paths.staging.join(f.path);
            let part = part_path(&done);
            // `symlink_metadata` only counts a regular file placed there;
            // a link's target size never counts as downloaded bytes.
            fs::symlink_metadata(&done)
                .ok()
                .filter(|m| m.is_file())
                .map(|m| m.len())
                .or_else(|| {
                    fs::symlink_metadata(&part)
                        .ok()
                        .filter(|m| m.is_file())
                        .map(|m| m.len())
                })
                .unwrap_or(0)
                .min(f.size)
        })
        .sum()
}

fn part_path(final_path: &Path) -> PathBuf {
    let mut name = final_path
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_default();
    name.push(".part");
    final_path.with_file_name(name)
}

/// Delete the install and the staging folder.
///
/// # Errors
/// A plain sentence when a folder cannot be removed.
pub fn remove(paths: &ModelPaths) -> Result<(), String> {
    for dir in [&paths.install, &paths.staging] {
        match dir.symlink_metadata() {
            // Removing a link itself never touches the file it points at.
            Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
                fs::remove_file(dir).map_err(|_| "Couldn't remove the model files.".to_string())?;
            }
            Ok(_) => {
                fs::remove_dir_all(dir)
                    .map_err(|_| "Couldn't remove the model files.".to_string())?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Couldn't remove the model files.".to_string()),
        }
    }
    Ok(())
}

fn failed(message: &str) -> DownloadError {
    DownloadError::Failed(message.to_string())
}

fn symlink_refused() -> DownloadError {
    failed("The model folder contains a symbolic link. Remove the link and try again.")
}

/// Refuse a path placed there as a symbolic link; a missing path is fine.
fn check_not_symlink(path: &Path) -> Result<(), DownloadError> {
    match path.symlink_metadata() {
        Ok(meta) if meta.file_type().is_symlink() => Err(symlink_refused()),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(failed("Couldn't check the model folder.")),
    }
}

/// Refuse links and special files (such as FIFOs) at a file path; a missing
/// path is fine. Checked before any read, write, truncation or rename that
/// names the path, so a planted link is never followed.
fn check_regular_or_missing(path: &Path) -> Result<(), DownloadError> {
    match path.symlink_metadata() {
        Ok(meta) if meta.file_type().is_symlink() => Err(symlink_refused()),
        Ok(meta) if !meta.is_file() => Err(failed(
            "The model folder contains a file that isn't a regular file. Remove it and try again.",
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(failed("Couldn't check the model folder.")),
    }
}

/// Create the staging folder level by level, refusing every level that was
/// planted as a link instead of following it with `create_dir_all`.
fn ensure_staging_dir(staging: &Path) -> Result<(), DownloadError> {
    check_not_symlink(staging)?;
    if let Some(parent) = staging.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|_| failed("Couldn't create the model folder."))?;
    }
    check_not_symlink(staging)?;
    match staging.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(failed("Couldn't create the model folder.")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(staging).map_err(|_| failed("Couldn't create the model folder."))
        }
        Err(_) => Err(failed("Couldn't check the model folder.")),
    }
}

/// Create each folder level below staging that a downloaded file needs,
/// refusing any level planted as a link.
fn ensure_parent_dirs(staging: &Path, final_path: &Path) -> Result<(), DownloadError> {
    let parent = final_path
        .parent()
        .ok_or_else(|| failed("Couldn't create the model folder."))?;
    let relative = parent
        .strip_prefix(staging)
        .map_err(|_| failed("Couldn't create the model folder."))?;
    let mut current = staging.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(part) => current.push(part),
            Component::CurDir => continue,
            _ => return Err(failed("Couldn't create the model folder.")),
        }
        check_not_symlink(&current)?;
        match current.symlink_metadata() {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(failed("Couldn't create the model folder.")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)
                    .map_err(|_| failed("Couldn't create the model folder."))?;
            }
            Err(_) => return Err(failed("Couldn't check the model folder.")),
        }
    }
    Ok(())
}

/// Open a staging file for writing without ever following a link planted at
/// its path: the caller checked the path is absent or a regular file, a
/// fresh file is created exclusively, and on Unix/macOS the open itself
/// refuses to follow a final-component link.
fn open_for_write(path: &Path, append: bool, error_message: &str) -> Result<File, DownloadError> {
    check_regular_or_missing(path)?;
    let mut options = OpenOptions::new();
    options.write(true);
    if append {
        options.append(true);
    } else {
        options.create_new(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NOFOLLOW: 0x0100 on macOS and other BSDs, 0x20000 on Linux.
        #[cfg(not(target_os = "linux"))]
        options.custom_flags(0x0100);
        #[cfg(target_os = "linux")]
        options.custom_flags(0x2_0000);
    }
    options.open(path).map_err(|_| failed(error_message))
}

/// Write staging text (the install marker) the same link-safe way.
fn write_staging_text(path: &Path, bytes: &[u8]) -> Result<(), DownloadError> {
    check_regular_or_missing(path)?;
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NOFOLLOW: 0x0100 on macOS and other BSDs, 0x20000 on Linux.
        #[cfg(not(target_os = "linux"))]
        options.custom_flags(0x0100);
        #[cfg(target_os = "linux")]
        options.custom_flags(0x2_0000);
    }
    let mut file = options
        .open(path)
        .map_err(|_| failed("Couldn't finish the install."))?;
    file.write_all(bytes)
        .map_err(|_| failed("Couldn't finish the install."))?;
    Ok(())
}

/// Download and install `files` from `repo` at `revision`. Safe to call again
/// after Cancel or a failure: verified files are kept and `.part` files are
/// resumed.
///
/// # Errors
/// [`DownloadError::Cancelled`] on cancel, otherwise a plain sentence.
pub fn download_files(
    repo: &str,
    revision: &str,
    files: &[ManifestFile],
    paths: &ModelPaths,
    fetch: &dyn Fetch,
    progress: &Progress,
    on_progress: &dyn Fn(),
) -> Result<(), DownloadError> {
    ensure_staging_dir(&paths.staging)?;
    progress.done.store(0, Ordering::Relaxed);
    for file in files {
        download_file(repo, revision, paths, file, fetch, progress, on_progress)?;
    }
    check_cancel(progress)?;
    let marker = serde_json::json!({
        "revision": revision,
        "repo": repo,
        "files": files.iter().map(|f| serde_json::json!({"path": f.path, "size": f.size, "sha256": f.sha256})).collect::<Vec<_>>(),
    });
    check_not_symlink(&paths.staging)?;
    write_staging_text(&paths.staging.join(MARKER), marker.to_string().as_bytes())?;
    if let Err(error) = check_cancel(progress) {
        let _ = fs::remove_file(paths.staging.join(MARKER));
        return Err(error);
    }
    if paths.install.symlink_metadata().is_ok() {
        check_not_symlink(&paths.install)?;
        fs::remove_dir_all(&paths.install)
            .map_err(|_| failed("Couldn't replace the old model files."))?;
    }
    if let Err(error) = check_cancel(progress) {
        let _ = fs::remove_file(paths.staging.join(MARKER));
        return Err(error);
    }
    check_not_symlink(&paths.staging)?;
    fs::rename(&paths.staging, &paths.install)
        .map_err(|_| failed("Couldn't finish the install."))?;
    Ok(())
}

fn download_file(
    repo: &str,
    revision: &str,
    paths: &ModelPaths,
    file: &ManifestFile,
    fetch: &dyn Fetch,
    progress: &Progress,
    on_progress: &dyn Fn(),
) -> Result<(), DownloadError> {
    let final_path = paths.staging.join(file.path);
    ensure_parent_dirs(&paths.staging, &final_path)?;
    let part = part_path(&final_path);
    check_regular_or_missing(&final_path)?;
    check_regular_or_missing(&part)?;
    check_cancel(progress)?;
    // Already verified on an earlier run.
    if fs::symlink_metadata(&final_path).is_ok_and(|m| m.is_file() && m.len() == file.size) {
        let hash = sha256_file_cancellable(&final_path, || progress.cancel.load(Ordering::Relaxed));
        check_cancel(progress)?;
        if hash.is_ok_and(|h| h == file.sha256) {
            progress.done.fetch_add(file.size, Ordering::Relaxed);
            on_progress();
            return check_cancel(progress);
        }
    }
    let _ = fs::remove_file(&final_path);
    let mut offset = fs::symlink_metadata(&part).map(|m| m.len()).unwrap_or(0);
    if offset > file.size {
        let _ = fs::remove_file(&part);
        offset = 0;
    }
    if offset == file.size {
        progress.done.fetch_add(offset, Ordering::Relaxed);
        on_progress();
    } else {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let opened = fetch
            .open(&file_url(repo, revision, file), offset)
            .map_err(DownloadError::Failed)?;
        if opened.complete {
            progress.done.fetch_add(offset, Ordering::Relaxed);
            on_progress();
        } else {
            if offset > 0 && !opened.resumed {
                offset = 0;
            }
            copy_body(&part, opened.reader, offset, file, progress, on_progress)?;
        }
    }
    check_regular_or_missing(&part)?;
    let size = fs::symlink_metadata(&part).map(|m| m.len()).unwrap_or(0);
    if size != file.size {
        let _ = fs::remove_file(&part);
        return Err(failed("The download was incomplete. Try again."));
    }
    check_cancel(progress)?;
    let hash = sha256_file_cancellable(&part, || progress.cancel.load(Ordering::Relaxed));
    check_cancel(progress)?;
    let hash = hash.map_err(|_| failed("Couldn't check the downloaded file."))?;
    if hash != file.sha256 {
        let _ = fs::remove_file(&part);
        return Err(failed(
            "A downloaded file didn't match its checksum and was deleted. Try again.",
        ));
    }
    fs::rename(&part, &final_path).map_err(|_| failed("Couldn't save the downloaded file."))?;
    check_cancel(progress)
}

fn check_cancel(progress: &Progress) -> Result<(), DownloadError> {
    if progress.cancel.load(Ordering::Relaxed) {
        Err(DownloadError::Cancelled)
    } else {
        Ok(())
    }
}

fn copy_body(
    part: &Path,
    mut reader: Box<dyn Read + Send>,
    offset: u64,
    file: &ManifestFile,
    progress: &Progress,
    on_progress: &dyn Fn(),
) -> Result<(), DownloadError> {
    // Never write through a planted link: a fresh start removes the old
    // regular `.part` (checked above) and creates its replacement
    // exclusively; a resume only appends to the checked regular file.
    check_regular_or_missing(part)?;
    if offset == 0 && part.symlink_metadata().is_ok() {
        fs::remove_file(part).map_err(|_| failed("Couldn't write the model file."))?;
    }
    let mut out = open_for_write(part, offset > 0, "Couldn't write the model file.")?;
    let mut written = offset;
    progress.done.fetch_add(offset, Ordering::Relaxed);
    let mut buffer = vec![0_u8; 256 * 1024];
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let n = reader
            .read(&mut buffer)
            .map_err(|_| failed("The download was interrupted. Click Download to resume."))?;
        if n == 0 {
            break;
        }
        // The manifest size is the cap: a server cannot send more.
        if written
            .checked_add(n as u64)
            .is_none_or(|next| next > file.size)
        {
            let _ = fs::remove_file(part);
            return Err(failed(
                "The server sent more data than expected. The download was stopped.",
            ));
        }
        out.write_all(&buffer[..n])
            .map_err(|_| failed("Couldn't write the model file. Is the disk full?"))?;
        written += n as u64;
        progress.done.fetch_add(n as u64, Ordering::Relaxed);
        on_progress();
    }
    out.flush()
        .map_err(|_| failed("Couldn't write the model file."))?;
    Ok(())
}

#[cfg(test)]
#[test]
fn m101_final_checksum_checks_cancel_between_blocks() {
    let path = std::env::temp_dir().join(format!(
        "coursecraft-checksum-cancel-{}",
        std::process::id()
    ));
    let file = File::create(&path).unwrap();
    file.set_len(3 * 1024 * 1024).unwrap();
    drop(file);
    let blocks = std::cell::Cell::new(0);
    let error = sha256_file_cancellable(&path, || {
        blocks.set(blocks.get() + 1);
        blocks.get() == 2
    })
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
    assert_eq!(blocks.get(), 2);
    assert!(path.exists());
    let _ = fs::remove_file(path);
}
