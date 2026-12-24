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
    let meta = std::fs::metadata(path).ok()?;
    meta.is_file().then(|| (meta.len(), meta.modified().ok()))
}

/// The path of the library file `key`, which must be a plain pack file name of the
/// folder that exists.
#[must_use]
pub fn pack_path(config_dir: &Path, key: &str) -> Option<PathBuf> {
    let name = Path::new(key);
    let plain = name.file_name().is_some_and(|n| n == name.as_os_str());
    if !plain || !coursecraft_format::is_theme_pack_path(name) {
        return None;
    }
    let path = theme_packs_dir(config_dir).join(name);
    path.is_file().then_some(path)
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

/// Changes to the library, checked against what the author was shown.
pub struct Library<'a> {
    config_dir: &'a Path,
    seen: &'a Listed,
}

impl Library<'_> {
    /// The file `key`, unless it changed since it was listed.
    fn unchanged(&self, key: &str) -> Result<PathBuf, String> {
        let path = pack_path(self.config_dir, key)
            .ok_or_else(|| tl!("That theme pack is not in the folder any more.").to_owned())?;
        if self
            .seen
            .get(key)
            .is_some_and(|(then, _)| stamp(&path) != Some(*then))
        {
            return Err(tl!(
                "That theme pack changed on disk. Nothing was done; look at the list again."
            )
            .to_owned());
        }
        Ok(path)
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
        let dir = theme_packs_dir(self.config_dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let (path, key) = match replace {
            Some(key) => (self.unchanged(key)?, key.to_owned()),
            None => {
                let key = free_name(&dir, file_name)?;
                (dir.join(&key), key)
            }
        };
        crate::files::write_atomic(&path, bytes).map_err(|e| e.to_string())?;
        Ok(key)
    }

    /// Change the name inside the pack `key`. The file and the pack's id stay.
    ///
    /// # Errors
    /// A sentence saying why nothing was changed.
    pub fn rename(&self, key: &str, name: &str) -> Result<(), String> {
        let path = self.unchanged(key)?;
        let words = |e: &coursecraft_format::PackError| coursecraft_ui_egui::pack_error_words(e);
        let mut pack =
            coursecraft_format::read_theme_pack(&read_bytes(&path)?).map_err(|e| words(&e))?;
        name.trim().clone_into(&mut pack.description.name);
        let bytes = coursecraft_format::write_theme_pack(&pack).map_err(|e| words(&e))?;
        crate::files::write_atomic(&path, &bytes).map_err(|e| e.to_string())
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
    let safe = pack_file_name(wanted.strip_suffix(".cctheme").unwrap_or(wanted));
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

/// The reading jobs of the app: pack files being opened, and the folder being listed.
pub struct Jobs {
    opening: Vec<(mpsc::Receiver<Result<LoadedPack, String>>, bool)>,
    scanning: Option<mpsc::Receiver<Listed>>,
    /// Another look was asked for while one ran.
    again: Option<PathBuf>,
    seen: Listed,
    scanned_once: bool,
    last_scan: f64,
}

impl Default for Jobs {
    fn default() -> Self {
        Self {
            opening: Vec::new(),
            scanning: None,
            again: None,
            seen: Listed::new(),
            scanned_once: false,
            last_scan: 0.0,
        }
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

    /// Read and check `path` on another thread.
    pub fn open(&mut self, path: PathBuf, from_file: bool) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // The window may be gone by now; there is then nobody to tell.
            let _ = tx.send(read_pack(&path));
        });
        self.opening.push((rx, from_file));
    }

    /// The next pack that has been read.
    pub fn opened(&mut self) -> Option<(Result<LoadedPack, String>, bool)> {
        let done =
            self.opening
                .iter()
                .enumerate()
                .find_map(|(i, (rx, from))| match rx.try_recv() {
                    Ok(read) => Some((i, read, *from)),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        Some((i, Err(tl!("The file could not be read.").to_owned()), *from))
                    }
                });
        let (i, read, from_file) = done?;
        self.opening.remove(i);
        Some((read, from_file))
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
        !self.opening.is_empty() || self.scanning.is_some()
    }
}
