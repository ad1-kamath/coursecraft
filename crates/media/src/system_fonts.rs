//! Find the fonts installed on this computer (desktop only).
//!
//! Font folders are checked in a fixed order, files are read with `skrifa`
//! (supporting `.ttf`, `.otf`, `.ttc`, and `.otc`), and anything unreadable or
//! oversized is skipped. Font bytes are loaded lazily and cached on first use.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::font::{FontFileStyle, MAX_FONT_BYTES, font_collection_info};

/// How deep below a font folder we walk before stopping.
const MAX_DEPTH: u32 = 6;
/// Maximum number of directory entries examined across all folders.
const MAX_ENTRIES: usize = 10_000;

/// One installed font face on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemFontFace {
    pub style: FontFileStyle,
    /// Weight `100..=900`.
    pub weight: u16,
    pub italic: bool,
    pub path: PathBuf,
    pub face_index: u32,
    pub embedding_restricted: bool,
}

/// One installed font family and the faces found for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemFontFamily {
    pub name: String,
    /// Localized or alternate family names (e.g. East-Asian names) from the `name` table.
    pub aliases: Vec<String>,
    pub faces: Vec<SystemFontFace>,
    /// True when at least one face restricts font embedding.
    pub embedding_restricted: bool,
}

impl SystemFontFamily {
    /// The faces with the ones text needs most first: Regular, Bold, Italic, Bold Italic,
    /// then the other weights nearest to Regular. Copying in this order means a family too
    /// big to fit the course's font list still brings its regular face (GitHub #35).
    #[must_use]
    pub fn faces_by_priority(&self) -> Vec<&SystemFontFace> {
        let mut faces: Vec<&SystemFontFace> = self.faces.iter().collect();
        faces.sort_by_key(|face| {
            let core = match (face.italic, face.weight) {
                (false, 400) => 0u8,
                (false, 700) => 1,
                (true, 400) => 2,
                (true, 700) => 3,
                _ => 4,
            };
            (core, face.weight.abs_diff(400), face.italic)
        });
        faces
    }
}

/// Cached index of installed system fonts with lazy byte loading.
#[derive(Debug, Default)]
pub struct SystemFontIndex {
    families: Vec<SystemFontFamily>,
    /// Lower-cased family name / alias -> index into `families`.
    lookup: HashMap<String, usize>,
    /// Lower-cased legacy name of one face (`montserrat extrabold`) -> that
    /// face's weight. The name also resolves to its family through `lookup`.
    face_weights: HashMap<String, u16>,
    /// Cached file bytes keyed by path, loaded on first use.
    bytes_cache: Mutex<HashMap<PathBuf, Arc<[u8]>>>,
}

/// The font folders to search on this platform, in priority order.
///
/// A folder whose environment variable is not set is simply left out.
#[must_use]
pub fn default_font_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();

    if cfg!(target_os = "macos") {
        folders.push(PathBuf::from("/System/Library/Fonts"));
        folders.push(PathBuf::from("/System/Library/Fonts/Supplemental"));
        folders.push(PathBuf::from("/Library/Fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            folders.push(PathBuf::from(home).join("Library/Fonts"));
        }
    } else if cfg!(target_os = "windows") {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        folders.push(PathBuf::from(windir).join("Fonts"));
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            folders.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
        }
    } else {
        folders.push(PathBuf::from("/usr/share/fonts"));
        folders.push(PathBuf::from("/usr/local/share/fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            folders.push(PathBuf::from(&home).join(".local/share/fonts"));
            folders.push(PathBuf::from(&home).join(".fonts"));
        }
    }

    folders
}

/// Recursively collect candidate font files, never following symlinks.
fn collect_files(dir: &Path, depth: u32, files: &mut Vec<PathBuf>, entries: &mut usize) {
    if depth > MAX_DEPTH || *entries >= MAX_ENTRIES {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = read_dir
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .collect();
    children.sort();
    for path in children {
        if *entries >= MAX_ENTRIES {
            return;
        }
        *entries += 1;
        let Ok(kind) = std::fs::symlink_metadata(&path).map(|meta| meta.file_type()) else {
            continue;
        };
        if kind.is_dir() {
            collect_files(&path, depth.saturating_add(1), files, entries);
        } else if kind.is_file() && is_font_file(&path) {
            let within_cap = std::fs::metadata(&path)
                .map(|meta| meta.len() <= MAX_FONT_BYTES as u64)
                .unwrap_or(false);
            if within_cap {
                files.push(path);
            }
        }
    }
}

/// True when the path ends in `.ttf`, `.otf`, `.ttc`, or `.otc`, in any case.
fn is_font_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".ttf")
        || lower.ends_with(".otf")
        || lower.ends_with(".ttc")
        || lower.ends_with(".otc")
}

fn common_alias(lower: &str) -> Option<&'static str> {
    match lower {
        "times new roman" => Some("times"),
        "times" => Some("times new roman"),
        "courier new" => Some("courier"),
        "courier" => Some("courier new"),
        _ => None,
    }
}

impl SystemFontIndex {
    /// Scan `folders` and build a cached font name index.
    ///
    /// Unreadable folders and corrupt or oversized files are skipped.
    #[must_use]
    pub fn from_folders(folders: &[PathBuf]) -> Self {
        let mut files = Vec::new();
        let mut entries = 0usize;
        for folder in folders {
            if entries >= MAX_ENTRIES {
                break;
            }
            collect_files(folder, 0, &mut files, &mut entries);
        }

        let mut families: Vec<SystemFontFamily> = Vec::new();
        let mut lookup: HashMap<String, usize> = HashMap::new();
        let mut face_weights: HashMap<String, u16> = HashMap::new();

        for path in files {
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Ok(faces) = font_collection_info(&bytes) else {
                continue;
            };
            for (face_index, info, aliases) in faces {
                let face = SystemFontFace {
                    style: info.style,
                    weight: info.weight,
                    italic: info.italic,
                    path: path.clone(),
                    face_index,
                    embedding_restricted: info.embedding_restricted,
                };
                let key = info.family.to_lowercase();
                let idx = if let Some(&existing_idx) = lookup.get(&key) {
                    let family = &mut families[existing_idx];
                    if !family
                        .faces
                        .iter()
                        .any(|f| f.weight == info.weight && f.italic == info.italic)
                    {
                        family.faces.push(face);
                    }
                    family.embedding_restricted |= info.embedding_restricted;
                    for alias in &aliases {
                        if !family.aliases.iter().any(|a| a.eq_ignore_ascii_case(alias)) {
                            family.aliases.push(alias.clone());
                        }
                    }
                    existing_idx
                } else {
                    let existing_idx = families.len();
                    families.push(SystemFontFamily {
                        name: info.family,
                        aliases: aliases.clone(),
                        faces: vec![face],
                        embedding_restricted: info.embedding_restricted,
                    });
                    lookup.insert(key, existing_idx);
                    existing_idx
                };
                for alias in aliases {
                    lookup.entry(alias.to_lowercase()).or_insert(idx);
                }
                if let Some(name) = &info.face_family {
                    face_weights
                        .entry(name.to_lowercase())
                        .or_insert(info.weight);
                }
            }
        }

        families.sort_by_key(|family| family.name.to_lowercase());
        // Rebuild lookup after sorting so indices match `families`.
        // Insert canonical names first so no alias can shadow a real family.
        lookup.clear();
        for (idx, family) in families.iter().enumerate() {
            lookup.insert(family.name.to_lowercase(), idx);
        }
        for (idx, family) in families.iter().enumerate() {
            for alias in &family.aliases {
                lookup.entry(alias.to_lowercase()).or_insert(idx);
            }
        }

        Self {
            families,
            lookup,
            face_weights,
            bytes_cache: Mutex::new(HashMap::new()),
        }
    }

    /// Scan the default platform font folders.
    #[must_use]
    pub fn scan_default() -> Self {
        Self::from_folders(&default_font_folders())
    }

    /// All discovered families, sorted by name.
    #[must_use]
    pub fn families(&self) -> &[SystemFontFamily] {
        &self.families
    }

    /// Look up a family by name (trimmed, case-insensitive, checking localized
    /// aliases and common aliases like Times New Roman <-> Times).
    #[must_use]
    pub fn find_family(&self, family: &str) -> Option<&SystemFontFamily> {
        let trimmed = family.trim();
        if trimmed.is_empty() {
            return None;
        }
        let lower = trimmed.to_lowercase();
        if let Some(&idx) = self.lookup.get(&lower) {
            return self.families.get(idx);
        }
        if let Some(alias) = common_alias(&lower)
            && let Some(&idx) = self.lookup.get(alias)
        {
            return self.families.get(idx);
        }
        None
    }

    /// Return true if `family` (or a common alias) is installed.
    #[must_use]
    pub fn has_family(&self, family: &str) -> bool {
        self.find_family(family).is_some()
    }

    /// Resolve a family and style to a face: the regular or bold weight closest
    /// to the style's, upright or italic as asked when the family has it.
    #[must_use]
    pub fn resolve_face(
        &self,
        family: &str,
        style: FontFileStyle,
    ) -> Option<(&SystemFontFamily, &SystemFontFace)> {
        let bold = matches!(style, FontFileStyle::Bold | FontFileStyle::BoldItalic);
        let italic = matches!(style, FontFileStyle::Italic | FontFileStyle::BoldItalic);
        self.resolve_weighted(family, if bold { 700 } else { 400 }, italic)
    }

    /// Resolve a family to the face closest to `weight` (`100..=900`), upright
    /// or italic as asked when the family has it. A name that is one face's
    /// legacy family (`Montserrat ExtraBold`) asks for that face's weight when
    /// `weight` is the regular 400, and at least it when `weight` is the bold 700.
    #[must_use]
    pub fn resolve_weighted(
        &self,
        family: &str,
        weight: u16,
        italic: bool,
    ) -> Option<(&SystemFontFamily, &SystemFontFace)> {
        let fam = self.find_family(family)?;
        let target = match self.face_weights.get(&family.trim().to_lowercase()) {
            Some(named) if weight == 400 => *named,
            Some(named) if weight == 700 => (*named).max(700),
            _ => weight,
        };
        let same_slant: Vec<&SystemFontFace> =
            fam.faces.iter().filter(|f| f.italic == italic).collect();
        let pool: Vec<&SystemFontFace> = if same_slant.is_empty() {
            fam.faces.iter().collect()
        } else {
            same_slant
        };
        let face = pool.into_iter().min_by_key(|f| {
            let wrong_side = if target <= 500 {
                f.weight > target
            } else {
                f.weight < target
            };
            (f.weight.abs_diff(target), wrong_side)
        })?;
        Some((fam, face))
    }

    /// The weights installed for `family`, upright or italic, lightest first.
    #[must_use]
    pub fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
        let Some(fam) = self.find_family(family) else {
            return Vec::new();
        };
        let mut out: Vec<u16> = fam
            .faces
            .iter()
            .filter(|f| f.italic == italic)
            .map(|f| f.weight)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Load and cache the bytes for `face`. Returns `None` if the file was
    /// removed or exceeds [`MAX_FONT_BYTES`].
    #[must_use]
    pub fn load_face_bytes(&self, face: &SystemFontFace) -> Option<Arc<[u8]>> {
        if let Ok(cache) = self.bytes_cache.lock()
            && let Some(bytes) = cache.get(&face.path)
        {
            return Some(Arc::clone(bytes));
        }
        let meta = std::fs::metadata(&face.path).ok()?;
        if meta.len() > MAX_FONT_BYTES as u64 {
            return None;
        }
        let bytes: Arc<[u8]> = std::fs::read(&face.path).ok()?.into();
        if let Ok(mut cache) = self.bytes_cache.lock() {
            cache.insert(face.path.clone(), Arc::clone(&bytes));
        }
        Some(bytes)
    }
}

#[cfg(test)]
mod priority_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn face(weight: u16, italic: bool) -> SystemFontFace {
        SystemFontFace {
            style: FontFileStyle::Regular,
            weight,
            italic,
            path: PathBuf::from(format!("f{weight}{italic}.ttf")),
            face_index: 0,
            embedding_restricted: false,
        }
    }

    #[test]
    fn core_faces_come_first_then_weights_nearest_regular() {
        let family = SystemFontFamily {
            name: "Open Sans".into(),
            aliases: Vec::new(),
            faces: vec![
                face(300, false),
                face(300, true),
                face(800, true),
                face(700, true),
                face(600, false),
                face(400, true),
                face(700, false),
                face(400, false),
                face(500, false),
            ],
            embedding_restricted: false,
        };
        let order: Vec<(u16, bool)> = family
            .faces_by_priority()
            .iter()
            .map(|f| (f.weight, f.italic))
            .collect();
        assert_eq!(
            &order[..4],
            &[(400, false), (700, false), (400, true), (700, true)]
        );
        assert_eq!(order[4], (300, false));
        assert_eq!(order.len(), 9);
    }
}
