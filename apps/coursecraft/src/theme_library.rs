//! The author's theme pack library: one folder of `.cctheme` files under
//! `<config_dir>/theme-packs/`, and the background reading of pack files.
//!
//! A file we cannot read is listed as damaged and left as it is. A file that changed
//! on disk since the list was made is not renamed, replaced or deleted.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::SystemTime;

use coursecraft_ui_egui::{LoadedPack, ThemePackEntry, load_pack, pack_file_name, tl};

/// Largest pack file read: what a pack may unpack to, with room for the container.
const MAX_FILE_BYTES: u64 = coursecraft_format::PACK_LIMITS.max_total_bytes + 1024 * 1024;
/// Most files of the folder that are listed.
const MAX_LISTED: usize = 500;
/// Seconds between two looks at the folder while the manager is open.
const WATCH_SECONDS: f64 = 1.0;

/// Size and time of a file, to tell whether it changed.
type Stamp = (u64, Option<SystemTime>);
type Listed = HashMap<String, (Stamp, ThemePackEntry)>;

/// The folder of the library.
#[must_use]
pub fn theme_packs_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("theme-packs")
}

fn stamp(path: &Path) -> Option<Stamp> {
    // `symlink_metadata` follows symlinks in parent folders (such as a synced config
    // directory) and refuses only a pack file that is itself a symlink.
    let meta = std::fs::symlink_metadata(path).ok()?;
    (!meta.file_type().is_symlink() && meta.file_type().is_file())
        .then(|| (meta.len(), meta.modified().ok()))
}

/// The path of the library file `key`, which must be a plain pack file name of the
/// folder that exists and is not a symbolic link.
#[must_use]
pub fn pack_path(config_dir: &Path, key: &str) -> Option<PathBuf> {
    let name = Path::new(key);
    let plain = name.file_name().is_some_and(|n| n == name.as_os_str());
    if !plain || !coursecraft_format::is_theme_pack_path(name) {
        return None;
    }
    let path = theme_packs_dir(config_dir).join(name);
    stamp(&path).map(|_| path)
}

/// Read a pack file, refusing one larger than a pack can be.
///
/// # Errors
/// A sentence saying why the file cannot be read.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let failed = |e: std::io::Error| {
        coursecraft_ui_egui::i18n::translate_with(
            "The file could not be read: {error}",
            &[("error", &e.to_string())],
        )
    };
    let file = std::fs::File::open(path).map_err(failed)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(tl!("The file is too big to be a theme pack.").to_owned());
    }
    Ok(bytes)
}

fn read_pack(path: &Path) -> Result<LoadedPack, String> {
    load_pack(&read_bytes(path)?)
}

/// Whether opening `path` should show a theme pack: a `.cctheme` file, or a pack that
/// was given a project's extension.
#[must_use]
pub fn is_pack_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    if coursecraft_format::is_theme_pack_path(path) {
        return true;
    }
    let renamed = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ccraft") || e.eq_ignore_ascii_case("zip"));
    renamed
        && std::fs::File::open(path)
            .is_ok_and(|file| coursecraft_format::holds_theme_pack(std::io::BufReader::new(file)))
}

/// List the packs of the folder, reading only files that changed since `before`.
#[must_use]
pub fn list(config_dir: &Path, before: &Listed) -> Listed {
    let mut out = Listed::new();
    let Ok(dir) = std::fs::read_dir(theme_packs_dir(config_dir)) else {
        return out;
    };
    for file in dir.flatten() {
        if out.len() >= MAX_LISTED {
            break;
        }
        let path = file.path();
        let hidden = file.file_name().to_string_lossy().starts_with('.');
        if hidden || !coursecraft_format::is_theme_pack_path(&path) {
            continue;
        }
        let Some(now) = stamp(&path) else {
            continue;
        };
        let key = file.file_name().to_string_lossy().into_owned();
        let entry = match before.get(&key) {
            Some((then, entry)) if *then == now => entry.clone(),
            _ => ThemePackEntry::new(key.clone(), read_pack(&path)),
        };
        out.insert(key, (now, entry));
    }
    out
}

fn verify_unchanged(
    config_dir: &Path,
    key: &str,
    expected: Option<Stamp>,
) -> Result<PathBuf, String> {
    let path = pack_path(config_dir, key)
        .ok_or_else(|| tl!("That theme pack is not in the folder any more.").to_owned())?;
    let Some(then) = expected else {
        return Err(tl!(
            "That theme pack changed on disk. Nothing was done; look at the list again."
        )
        .to_owned());
    };
    if stamp(&path) != Some(then) {
        return Err(tl!(
            "That theme pack changed on disk. Nothing was done; look at the list again."
        )
        .to_owned());
    }
    Ok(path)
}

fn save_to_library_with_stamp(
    config_dir: &Path,
    file_name: &str,
    bytes: &[u8],
    replace: Option<(&str, Option<Stamp>)>,
) -> Result<String, String> {
    let dir = theme_packs_dir(config_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (path, key) = match replace {
        Some((key, expected)) => (verify_unchanged(config_dir, key, expected)?, key.to_owned()),
        None => {
            let key = free_name(&dir, file_name)?;
            (dir.join(&key), key)
        }
    };
    crate::files::write_atomic(&path, bytes).map_err(|e| e.to_string())?;
    Ok(key)
}

fn rename_pack_file(path: &Path, name: &str) -> Result<(), String> {
    let words = |e: &coursecraft_format::PackError| coursecraft_ui_egui::pack_error_words(e);
    let mut pack =
        coursecraft_format::read_theme_pack(&read_bytes(path)?).map_err(|e| words(&e))?;
    name.trim().clone_into(&mut pack.description.name);
    pack.description.clean();
    pack.description.name = pack.description.name.trim().to_owned();
    let bytes = coursecraft_format::write_theme_pack(&pack).map_err(|e| words(&e))?;
    crate::files::write_atomic(path, &bytes).map_err(|e| e.to_string())
}

/// Changes to the library, checked against what the author was shown.
pub struct Library<'a> {
    config_dir: &'a Path,
    seen: &'a Listed,
}

impl Library<'_> {
    /// The file `key`, unless it was not listed or changed since it was listed.
    fn unchanged(&self, key: &str) -> Result<PathBuf, String> {
        verify_unchanged(self.config_dir, key, self.seen.get(key).map(|(s, _)| *s))
    }

    /// Write a pack into the folder: over `replace`, or under a new name made from
    /// `file_name`. Returns the key of the file.
    ///
    /// # Errors
    /// A sentence saying why nothing was written.
    pub fn save(
        &self,
        file_name: &str,
        bytes: &[u8],
        replace: Option<&str>,
    ) -> Result<String, String> {
        let replace = replace.map(|key| (key, self.seen.get(key).map(|(s, _)| *s)));
        save_to_library_with_stamp(self.config_dir, file_name, bytes, replace)
    }

    /// Change the name inside the pack `key`. The file and the pack's id stay.
    ///
    /// # Errors
    /// A sentence saying why nothing was changed.
    pub fn rename(&self, key: &str, name: &str) -> Result<(), String> {
        let path = self.unchanged(key)?;
        rename_pack_file(&path, name)
    }

    /// Remove the pack file `key`, as the author asked and confirmed.
    ///
    /// # Errors
    /// A sentence saying why it is still there.
    pub fn delete(&self, key: &str) -> Result<(), String> {
        std::fs::remove_file(self.unchanged(key)?).map_err(|e| e.to_string())
    }
}

/// A file name in `dir` that no file has, in any letter case.
fn free_name(dir: &Path, wanted: &str) -> Result<String, String> {
    // Keep only a name that is safe on every system, whatever was asked for.
    let base = wanted
        .len()
        .checked_sub(8)
        .filter(|&i| wanted.is_char_boundary(i) && wanted[i..].eq_ignore_ascii_case(".cctheme"))
        .map_or(wanted, |i| &wanted[..i]);
    let safe = pack_file_name(base);
    let stem = safe.strip_suffix(".cctheme").unwrap_or(&safe);
    let taken: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|f| f.file_name().to_string_lossy().to_lowercase())
        .collect();
    std::iter::once(safe.clone())
        .chain((2..10_000).map(|n| format!("{stem}-{n}.cctheme")))
        .find(|name| !taken.contains(&name.to_lowercase()))
        .ok_or_else(|| tl!("Too many theme packs have this name.").to_owned())
}

struct Opening {
    epoch: Option<u64>,
    rx: mpsc::Receiver<Result<LoadedPack, String>>,
    from_file: bool,
}

/// Outcome of a background write job (save, add-to-library, export, or rename).
pub enum WriteResult {
    /// Save from "Save theme as pack": `(result, rescan_library)`.
    Saved(Result<(), String>, bool),
    /// Add-to-library from an opened pack dialog.
    AddedToLibrary(Result<(), String>),
    /// Export of a library pack to a chosen file.
    Exported(Result<(), String>),
    /// Rename of a library pack in place.
    Renamed(Result<(), String>),
}

struct WriteJob {
    rx: mpsc::Receiver<WriteResult>,
    handle: Option<std::thread::JoinHandle<()>>,
}

/// The background jobs of the app: pack files being opened, written, and the folder being
/// listed.
#[derive(Default)]
pub struct Jobs {
    opening: Option<Opening>,
    writing: Vec<WriteJob>,
    scanning: Option<mpsc::Receiver<Listed>>,
    /// Another look was asked for while one ran.
    again: Option<PathBuf>,
    seen: Listed,
    scanned_once: bool,
    last_scan: f64,
}

impl Drop for Jobs {
    fn drop(&mut self) {
        self.wait_for_writes();
    }
}

impl Jobs {
    /// The library, to change it.
    #[must_use]
    pub fn library<'a>(&'a self, config_dir: &'a Path) -> Library<'a> {
        Library {
            config_dir,
            seen: &self.seen,
        }
    }

    /// Read and check `path` on another thread, replacing any earlier in-flight read.
    /// `course_epoch` is `Some(epoch)` when a course is loaded, or `None` on the start page.
    pub fn open(&mut self, path: PathBuf, from_file: bool, course_epoch: Option<u64>) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // The window may be gone or a newer open may have replaced this one.
            let _ = tx.send(read_pack(&path));
        });
        self.opening = Some(Opening {
            epoch: course_epoch,
            rx,
            from_file,
        });
    }

    /// The finished pack read, discarding it when the course switched or closed since
    /// [`Self::open`] was called.
    pub fn opened(
        &mut self,
        current_epoch: Option<u64>,
    ) -> Option<(Result<LoadedPack, String>, bool)> {
        let epoch = self.opening.as_ref()?.epoch;
        if epoch != current_epoch {
            self.opening = None;
            return None;
        }
        let read = match self.opening.as_ref()?.rx.try_recv() {
            Ok(read) => read,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(tl!("The file could not be read.").to_owned())
            }
        };
        let from_file = self.opening.take()?.from_file;
        Some((read, from_file))
    }

    fn spawn_write(&mut self, work: impl FnOnce() -> WriteResult + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        self.writing.push(WriteJob {
            rx,
            handle: Some(handle),
        });
    }

    /// Save a theme pack into the library folder on a background thread.
    pub fn save_to_library(
        &mut self,
        config_dir: &Path,
        file_name: String,
        bytes: Vec<u8>,
        replace: Option<String>,
        from_pack_dialog: bool,
    ) {
        let dir = config_dir.to_owned();
        let expected = replace
            .as_deref()
            .and_then(|key| self.seen.get(key).map(|(s, _)| *s));
        self.spawn_write(move || {
            let replace_arg = replace.as_deref().map(|k| (k, expected));
            let res = save_to_library_with_stamp(&dir, &file_name, &bytes, replace_arg).map(|_| ());
            if from_pack_dialog {
                WriteResult::AddedToLibrary(res)
            } else {
                WriteResult::Saved(res, true)
            }
        });
    }

    /// Write a theme pack atomically to a chosen file path on a background thread.
    pub fn save_to_file(&mut self, path: PathBuf, bytes: Vec<u8>) {
        self.spawn_write(move || {
            let res = crate::files::write_atomic(&path, &bytes).map_err(|e| e.to_string());
            WriteResult::Saved(res, false)
        });
    }

    /// Copy a library pack atomically to a chosen destination on a background thread.
    pub fn export_file(&mut self, from: PathBuf, to: PathBuf) {
        self.spawn_write(move || {
            let res = read_bytes(&from).and_then(|bytes| {
                crate::files::write_atomic(&to, &bytes).map_err(|e| e.to_string())
            });
            WriteResult::Exported(res)
        });
    }

    /// Rename a library pack in place on a background thread, checking the seen stamp.
    pub fn rename_in_library(&mut self, config_dir: &Path, key: String, name: String) {
        let dir = config_dir.to_owned();
        let expected = self.seen.get(&key).map(|(s, _)| *s);
        self.spawn_write(move || {
            let res = verify_unchanged(&dir, &key, expected)
                .and_then(|path| rename_pack_file(&path, &name));
            WriteResult::Renamed(res)
        });
    }

    /// The next completed background write job, if any.
    pub fn written(&mut self) -> Option<WriteResult> {
        let done = self
            .writing
            .iter()
            .enumerate()
            .find_map(|(i, job)| match job.rx.try_recv() {
                Ok(res) => Some((i, res)),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some((
                    i,
                    WriteResult::Saved(
                        Err(tl!("The file could not be written.").to_owned()),
                        false,
                    ),
                )),
            });
        let (i, result) = done?;
        let mut job = self.writing.remove(i);
        if let Some(handle) = job.handle.take() {
            let _ = handle.join();
        }
        Some(result)
    }

    /// Wait for any in-flight atomic write threads to finish cleanly before the app exits.
    pub fn wait_for_writes(&mut self) {
        for mut job in self.writing.drain(..) {
            if let Some(handle) = job.handle.take() {
                let _ = handle.join();
            }
        }
    }

    /// List the folder again on another thread.
    pub fn scan(&mut self, config_dir: &Path) {
        if self.scanning.is_some() {
            self.again = Some(config_dir.to_owned());
            return;
        }
        let (tx, rx) = mpsc::channel();
        let dir = config_dir.to_owned();
        let before = self.seen.clone();
        std::thread::spawn(move || {
            let _ = tx.send(list(&dir, &before));
        });
        self.scanning = Some(rx);
    }

    /// The new list, when a scan finished and found something else than last time.
    pub fn scanned(&mut self) -> Option<Vec<ThemePackEntry>> {
        let found = match self.scanning.as_ref()?.try_recv() {
            Ok(found) => Some(found),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        self.scanning = None;
        let again = self.again.take();
        let changed = found.and_then(|found| {
            let same = self.scanned_once
                && found.len() == self.seen.len()
                && found
                    .iter()
                    .all(|(key, (stamp, _))| self.seen.get(key).is_some_and(|s| s.0 == *stamp));
            self.seen = found;
            self.scanned_once = true;
            (!same).then(|| self.seen.values().map(|(_, e)| e.clone()).collect())
        });
        if let Some(dir) = again {
            self.scan(&dir);
        }
        changed
    }

    /// Whether it is time to look at the folder again, at time `now` in seconds.
    pub fn due(&mut self, now: f64) -> bool {
        if now - self.last_scan < WATCH_SECONDS {
            return false;
        }
        self.last_scan = now;
        true
    }

    /// Whether a job runs.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.opening.is_some() || !self.writing.is_empty() || self.scanning.is_some()
    }
}
