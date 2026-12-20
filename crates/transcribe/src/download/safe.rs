//! Resolve each component without following links, including after a fetch callback.
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Error, ErrorKind, Result};
use std::path::{Component, Path};

#[derive(PartialEq)]
pub(super) enum Kind {
    Directory,
    Regular,
    Other,
}

pub(super) enum Access {
    Read,
    Create,
    Append,
}

fn invalid() -> Error {
    ErrorKind::InvalidInput.into()
}

fn split(path: &Path) -> Result<(&Path, &OsStr)> {
    Ok((
        path.parent().ok_or_else(invalid)?,
        path.file_name().ok_or_else(invalid)?,
    ))
}

pub(super) fn size(path: &Path) -> Result<u64> {
    Ok(open(path, Access::Read)?.metadata()?.len())
}

pub(super) use platform::{create_dirs, kind, open, remove_file, remove_tree, rename};

#[cfg(unix)]
mod platform {
    use super::{Access, Component, File, Kind, OsStr, Path, Result, invalid, split};
    use rustix::fd::OwnedFd;
    use rustix::fs::{self, AtFlags, Dir, Mode, OFlags};

    fn directory(path: &Path, create: bool) -> Result<OwnedFd> {
        let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::RDONLY;
        // macOS exposes its system temporary folders through these aliases.
        #[cfg(target_os = "macos")]
        let normalized = ["/var", "/tmp"].iter().find_map(|prefix| {
            path.strip_prefix(prefix).ok().map(|tail| {
                Path::new("/private")
                    .join(prefix.trim_start_matches('/'))
                    .join(tail)
            })
        });
        #[cfg(target_os = "macos")]
        let path = normalized.as_deref().unwrap_or(path);
        let mut dir = fs::open(
            if path.is_absolute() { "/" } else { "." },
            flags,
            Mode::empty(),
        )?;
        for component in path.components() {
            let name = match component {
                Component::RootDir | Component::CurDir => continue,
                // A configured root may contain "..". Resolve it from the
                // checked handle. Manifest paths disallow it in model_file.
                Component::ParentDir => OsStr::new(".."),
                Component::Normal(name) => name,
                _ => return Err(invalid()),
            };
            if create && component != Component::ParentDir {
                match fs::mkdirat(&dir, name, Mode::RWXU) {
                    Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            dir = fs::openat(&dir, name, flags, Mode::empty())?;
        }
        Ok(dir)
    }

    pub(in crate::download) fn create_dirs(path: &Path) -> Result<()> {
        directory(path, true).map(drop)
    }

    pub(in crate::download) fn open(path: &Path, access: Access) -> Result<File> {
        use std::os::unix::fs::MetadataExt;
        let (parent, name) = split(path)?;
        let flags = match access {
            Access::Read => OFlags::RDONLY,
            Access::Create => OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL,
            Access::Append => OFlags::WRONLY | OFlags::APPEND,
        };
        let file = File::from(fs::openat(
            directory(parent, false)?,
            name,
            flags | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::RUSR | Mode::WUSR,
        )?);
        let meta = file.metadata()?;
        if !meta.is_file() || (matches!(access, Access::Append) && meta.nlink() != 1) {
            return Err(invalid());
        }
        Ok(file)
    }

    pub(in crate::download) fn remove_file(path: &Path) -> Result<()> {
        let (parent, name) = split(path)?;
        Ok(fs::unlinkat(
            directory(parent, false)?,
            name,
            AtFlags::empty(),
        )?)
    }

    pub(in crate::download) fn kind(path: &Path) -> Result<Kind> {
        let (parent, name) = split(path)?;
        let stat = fs::statat(directory(parent, false)?, name, AtFlags::SYMLINK_NOFOLLOW)?;
        Ok(match fs::FileType::from_raw_mode(stat.st_mode) {
            fs::FileType::Directory => Kind::Directory,
            fs::FileType::RegularFile => Kind::Regular,
            _ => Kind::Other,
        })
    }

    fn clear(parent: &OwnedFd, name: &OsStr, depth: usize) -> Result<()> {
        use std::os::unix::ffi::OsStrExt;
        if depth > 128 {
            return Err(invalid());
        }
        let stat = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if fs::FileType::from_raw_mode(stat.st_mode) != fs::FileType::Directory {
            return Ok(fs::unlinkat(parent, name, AtFlags::empty())?);
        }
        let dir = fs::openat(
            parent,
            name,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        for entry in Dir::read_from(&dir)? {
            let entry = entry?;
            let child = entry.file_name().to_bytes();
            if child != b"." && child != b".." {
                clear(&dir, OsStr::from_bytes(child), depth + 1)?;
            }
        }
        Ok(fs::unlinkat(parent, name, AtFlags::REMOVEDIR)?)
    }

    pub(in crate::download) fn remove_tree(path: &Path) -> Result<()> {
        let (parent, name) = split(path)?;
        clear(&directory(parent, false)?, name, 0)
    }

    pub(in crate::download) fn rename(from: &Path, to: &Path) -> Result<()> {
        let (a, old) = split(from)?;
        let (b, new) = split(to)?;
        Ok(fs::renameat(
            directory(a, false)?,
            old,
            directory(b, false)?,
            new,
        )?)
    }
}

#[cfg(not(unix))]
mod platform {
    use super::{Access, Component, File, Kind, Path, Result, invalid, split};
    use std::fs::{self, OpenOptions};

    // Keep every parent open without delete sharing across the operation.
    fn directory(path: &Path, create: bool) -> Result<Vec<File>> {
        let mut guards = Vec::new();
        let mut current = std::path::PathBuf::new();
        for part in path.components() {
            current.push(part);
            match part {
                Component::ParentDir | Component::Normal(_) => {}
                _ => continue,
            }
            if create && part != Component::ParentDir {
                match current.symlink_metadata() {
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::create_dir(&current)?,
                    Err(e) => return Err(e),
                }
            }
            let mut opts = OpenOptions::new();
            opts.read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                // BACKUP_SEMANTICS | OPEN_REPARSE_POINT
                opts.share_mode(3).custom_flags(0x0220_0000);
            }
            let dir = opts.open(&current)?;
            let meta = dir.metadata()?;
            if !meta.is_dir() || reparse(&meta) {
                return Err(invalid());
            }
            guards.push(dir);
        }
        Ok(guards)
    }

    pub(in crate::download) fn kind(path: &Path) -> Result<Kind> {
        let _guards = directory(split(path)?.0, false)?;
        let meta = path.symlink_metadata()?;
        Ok(if reparse(&meta) {
            Kind::Other
        } else if meta.is_dir() {
            Kind::Directory
        } else if meta.is_file() {
            Kind::Regular
        } else {
            Kind::Other
        })
    }

    fn reparse(meta: &fs::Metadata) -> bool {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            meta.file_attributes() & 0x400 != 0
        }
        #[cfg(not(windows))]
        meta.is_symlink()
    }

    pub(in crate::download) fn create_dirs(path: &Path) -> Result<()> {
        directory(path, true).map(drop)
    }

    pub(in crate::download) fn open(path: &Path, access: Access) -> Result<File> {
        let _guards = directory(split(path)?.0, false)?;
        let mut options = OpenOptions::new();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x0020_0000);
        }
        let file = match access {
            Access::Read => options.read(true),
            Access::Create => options.write(true).create_new(true),
            Access::Append => options.append(true),
        }
        .open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || reparse(&meta) {
            return Err(invalid());
        }
        Ok(file)
    }

    pub(in crate::download) fn remove_file(path: &Path) -> Result<()> {
        let _guards = directory(split(path)?.0, false)?;
        fs::remove_file(path)
    }

    pub(in crate::download) fn remove_tree(path: &Path) -> Result<()> {
        let _guards = directory(split(path)?.0, false)?;
        let meta = path.symlink_metadata()?;
        if reparse(&meta) {
            return Err(invalid());
        }
        fs::remove_dir_all(path)
    }

    pub(in crate::download) fn rename(from: &Path, to: &Path) -> Result<()> {
        let _from = directory(split(from)?.0, false)?;
        let _to = directory(split(to)?.0, false)?;
        fs::rename(from, to)
    }
}
