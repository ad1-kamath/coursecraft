//! Find the fonts installed on this computer (desktop only).
//!
//! Font folders are checked in a fixed order, files are read with `skrifa`
//! (supporting `.ttf`, `.otf`, `.ttc`, and `.otc`), and anything unreadable or
//! oversized is skipped. Font bytes are loaded lazily and cached on first use.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use skrifa::MetadataProvider as _;

use crate::font::{FontFileStyle, MAX_FONT_BYTES, inspect_collection};

/// How deep below a font folder we walk before stopping.
const MAX_DEPTH: u32 = 6;
/// Maximum number of directory entries examined across all folders.
const MAX_ENTRIES: usize = 10_000;
/// Maximum number of cmap mappings collected for one face.
const MAX_CMAP_MAPPINGS: usize = 300_000;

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

/// Per-face character sets read from cmaps, keyed by `(path, face_index)`.
/// Each set is a sorted, deduplicated list so coverage checks are a binary
/// search and the memory per face stays at four bytes per codepoint.
type CmapCache = HashMap<PathBuf, HashMap<u32, Box<[char]>>>;
type RankOrders = Mutex<HashMap<(Option<String>, Vec<String>, u16, bool), Arc<[(usize, usize)]>>>;

#[cfg(test)]
thread_local! {
    pub(crate) static SCANS: std::cell::RefCell<HashMap<PathBuf, (usize, usize)>> = Default::default();
}

/// Lower-cased family data the coverage ranking needs, computed once per
/// index instead of on every lookup.
#[derive(Debug, Default)]
struct RankData {
    /// True for UI-only "Interface" families, per family index.
    interface: Vec<bool>,
    lower_name: Vec<String>,
    lower_aliases: Vec<Vec<String>>,
}

impl RankData {
    fn build(families: &[SystemFontFamily]) -> Self {
        let mut data = RankData::default();
        for family in families {
            data.interface.push(family_is_ui_interface(family));
            data.lower_name.push(family.name.trim().to_lowercase());
            data.lower_aliases.push(
                family
                    .aliases
                    .iter()
                    .map(|alias| alias.trim().to_lowercase())
                    .collect(),
            );
        }
        data
    }

    /// Whether family `family_idx` (or an alias) is `wanted_lower` (already
    /// trimmed and lower-cased); a weight suffix such as " W3" also matches,
    /// as in `family_matches_name` before.
    fn matches(&self, family_idx: usize, wanted_lower: &str) -> bool {
        if wanted_lower.is_empty() {
            return false;
        }
        let matches_one = |lower: &str| {
            lower == wanted_lower
                || lower
                    .strip_prefix(wanted_lower)
                    .is_some_and(|rest| rest.starts_with(' '))
        };
        let name_matches = self
            .lower_name
            .get(family_idx)
            .is_some_and(|lower| matches_one(lower));
        name_matches
            || self
                .lower_aliases
                .get(family_idx)
                .is_some_and(|aliases| aliases.iter().any(|lower| matches_one(lower)))
    }

    fn lower_name(&self, family_idx: usize) -> &str {
        self.lower_name.get(family_idx).map_or("", String::as_str)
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
    /// Whether a face's glyphs can be scaled at all (its units per em are
    /// usable), decided once per face. Only the verdict is kept, never the
    /// bytes a probe had to read to reach it.
    drawable_cache: Mutex<HashMap<(PathBuf, u32), bool>>,
    cmap_cache: CmapCache,
    orders: RankOrders,
    /// Lower-cased family names and ranking flags, built on first coverage
    /// lookup and reused by every later one.
    rank_data: OnceLock<RankData>,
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

        let mut cmap_cache = CmapCache::new();
        for path in files {
            if cmap_cache.contains_key(&path) {
                continue;
            }
            #[cfg(test)]
            SCANS.with_borrow_mut(|counts| counts.entry(path.clone()).or_default().0 += 1);
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Ok(faces) = inspect_collection(&bytes, |index, font| {
                #[cfg(test)]
                SCANS.with_borrow_mut(|counts| counts.entry(path.clone()).or_default().1 += 1);
                cmap_cache
                    .entry(path.clone())
                    .or_default()
                    .insert(index, charset_of(font).into_boxed_slice());
            }) else {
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
                if let Some(&existing_idx) = lookup.get(&key) {
                    let family = &mut families[existing_idx];
                    // Keep every distinct file: two copies of one face can
                    // differ (one broken or partial, one good), and coverage
                    // must be able to reach the second (M106 s6). Only the
                    // exact same file and face index is a duplicate.
                    if !family
                        .faces
                        .iter()
                        .any(|f| f.path == face.path && f.face_index == face.face_index)
                    {
                        family.faces.push(face);
                    }
                    family.embedding_restricted |= info.embedding_restricted;
                    for alias in &aliases {
                        if !family.aliases.iter().any(|a| a.eq_ignore_ascii_case(alias)) {
                            family.aliases.push(alias.clone());
                        }
                    }
                } else {
                    let existing_idx = families.len();
                    families.push(SystemFontFamily {
                        name: info.family,
                        aliases,
                        faces: vec![face],
                        embedding_restricted: info.embedding_restricted,
                    });
                    lookup.insert(key, existing_idx);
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
            drawable_cache: Mutex::new(HashMap::new()),
            cmap_cache,
            orders: Mutex::default(),
            rank_data: OnceLock::new(),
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
        let mut pool = pool;
        pool.sort_by_key(|f| {
            let wrong_side = if target <= 500 {
                f.weight > target
            } else {
                f.weight < target
            };
            (f.weight.abs_diff(target), wrong_side)
        });
        // Two files can carry the same family, weight and style (M106 s6):
        // when the best-ranked one does not load or draws nothing, try the
        // next file instead of handing callers a dead face. A face whose
        // cmap is empty for another reason still wins when nothing better
        // exists, keeping the old answer.
        let face = pool
            .iter()
            .copied()
            .find(|f| !self.face_charset(f).is_empty())
            .or_else(|| pool.first().copied())?;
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

    fn face_charset(&self, face: &SystemFontFace) -> &[char] {
        self.cmap_cache
            .get(&face.path)
            .and_then(|faces| faces.get(&face.face_index))
            .map_or(&[], Box::as_ref)
    }

    /// True when the indexed face has a glyph for `ch`.
    #[must_use]
    pub fn face_covers(&self, face: &SystemFontFace, ch: char) -> bool {
        self.face_charset(face).binary_search(&ch).is_ok()
    }

    /// Find an installed face that covers `ch`, preferring the weight nearest
    /// `target_weight` among the candidates the ranking admits.
    ///
    /// Preference order (M104 s10): one face covering everything asked for
    /// beats a patchwork of faces; UI-only "Interface" faces and thin faces
    /// (under weight 300, when a regular-weight text is wanted) lose to a
    /// regular face; then the family named by `prefer`, then the well-known
    /// script fonts for the characters' scripts, then any covering face,
    /// upright and nearest the wanted weight first. Coverage queries never open files.
    #[must_use]
    pub fn covering_face(
        &self,
        ch: char,
        prefer: Option<&str>,
    ) -> Option<(&SystemFontFamily, &SystemFontFace)> {
        self.covering_face_for_weight(ch, prefer, 400)
    }

    /// Like [`Self::covering_face`], for text drawn at `target_weight`
    /// (`100..=900`).
    #[must_use]
    pub fn covering_face_for_weight(
        &self,
        ch: char,
        prefer: Option<&str>,
        target_weight: u16,
    ) -> Option<(&SystemFontFamily, &SystemFontFace)> {
        self.covering_face_styled(ch, prefer, target_weight, false)
    }

    /// Like [`Self::covering_face`], for text drawn at `target_weight`
    /// (`100..=900`), upright or italic as asked. Preferred families stay
    /// ahead of unpreferred/decorative ones, while within the preferred
    /// tier matching boldness and slant beats a regular-only preferred
    /// family.
    #[must_use]
    pub fn covering_face_styled(
        &self,
        ch: char,
        prefer: Option<&str>,
        target_weight: u16,
        italic: bool,
    ) -> Option<(&SystemFontFamily, &SystemFontFace)> {
        if ch.is_whitespace() || ch.is_control() {
            return None;
        }
        self.face_covering_chars_styled(&[ch], prefer, target_weight, italic)
    }

    /// Find one installed face covering every character in `chars`
    /// (whitespace and controls are ignored), ranked as
    /// [`Self::covering_face`]. `None` when no single face covers them all,
    /// so callers can fall back to covering the characters one by one.
    #[must_use]
    pub fn face_covering_chars(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        target_weight: u16,
    ) -> Option<(&SystemFontFamily, &SystemFontFace)> {
        self.face_covering_chars_styled(chars, prefer, target_weight, false)
    }

    /// Like [`Self::face_covering_chars`], for text drawn at
    /// `target_weight` (`100..=900`), upright or italic as asked. The face
    /// returned is the ranked one: its own weight, slant and collection
    /// index are the ones that will be drawn.
    #[must_use]
    pub fn face_covering_chars_styled(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        target_weight: u16,
        italic: bool,
    ) -> Option<(&SystemFontFamily, &SystemFontFace)> {
        let mut wanted: Vec<char> = Vec::new();
        let mut seen: HashSet<char> = HashSet::new();
        for &ch in chars {
            if !ch.is_whitespace() && !ch.is_control() && seen.insert(ch) {
                wanted.push(ch);
            }
        }
        if wanted.is_empty() {
            return None;
        }
        let prefer_lower = prefer
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty());
        let serif = prefer_lower.as_deref().is_some_and(is_known_serif_family);
        let pref_names = preferred_family_names_for_chars(&wanted, serif);
        let key = (prefer_lower, pref_names, target_weight, italic);
        let cached = self
            .orders
            .lock()
            .ok()
            .and_then(|orders| orders.get(&key).cloned());
        let order = cached.unwrap_or_else(|| {
            let order = self.rank_faces(&key.0, &key.1, target_weight, italic);
            if let Ok(mut orders) = self.orders.lock() {
                if orders.len() >= 64 {
                    orders.clear();
                }
                orders.insert(key, Arc::clone(&order));
            }
            order
        });
        for &(family_idx, face_idx) in order.iter() {
            let family = self.families.get(family_idx)?;
            let face = family.faces.get(face_idx)?;
            let set = self.face_charset(face);
            if wanted.iter().all(|ch| set.binary_search(ch).is_ok()) {
                // A bitmap-only face has a cmap but no scale metrics: a
                // layouter handed it divides by zero units per em. Skip to
                // the next covering face, which draws the same characters.
                if self.face_is_drawable(face) {
                    return Some((family, face));
                }
            }
        }
        None
    }

    fn rank_faces(
        &self,
        prefer_lower: &Option<String>,
        pref_names: &[String],
        target_weight: u16,
        target_italic: bool,
    ) -> Arc<[(usize, usize)]> {
        let pref_lowers: Vec<String> = pref_names
            .iter()
            .map(|name| name.trim().to_lowercase())
            .collect();
        let rank_data = self
            .rank_data
            .get_or_init(|| RankData::build(&self.families));
        // Rank every face once, here, instead of inside the sort: sorting
        // keys are recomputed on comparisons, so a key that lower-cases
        // family names made each comparison allocate. The ranking itself
        // is unchanged (see `CoverageRank`).
        struct Candidate {
            key: CoverageRank,
            family: usize,
            face: usize,
            pos: usize,
        }
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut pos = 0usize;
        for (family_idx, family) in self.families.iter().enumerate() {
            let interface = rank_data
                .interface
                .get(family_idx)
                .copied()
                .unwrap_or(false);
            let (unpreferred, pref_rank) = match prefer_lower {
                Some(wanted_name) if rank_data.matches(family_idx, wanted_name) => (false, -1),
                _ => match pref_lowers
                    .iter()
                    .position(|name| rank_data.matches(family_idx, name))
                {
                    Some(rank) => (false, rank as i32),
                    None => (true, pref_lowers.len() as i32),
                },
            };
            for (face_idx, face) in family.faces.iter().enumerate() {
                let thin = face.weight < 300 && target_weight >= 300;
                let wrong_boldness = (face.weight >= 600) != (target_weight >= 600);
                let wrong_slant = face.italic != target_italic;
                candidates.push(Candidate {
                    key: (
                        u8::from(interface),
                        u8::from(thin),
                        u8::from(unpreferred),
                        wrong_boldness,
                        wrong_slant,
                        pref_rank,
                        face.weight.abs_diff(target_weight),
                    ),
                    family: family_idx,
                    face: face_idx,
                    pos,
                });
                pos = pos.saturating_add(1);
            }
        }
        candidates.sort_unstable_by(|a, b| {
            a.key
                .cmp(&b.key)
                .then_with(|| {
                    rank_data
                        .lower_name(a.family)
                        .cmp(rank_data.lower_name(b.family))
                })
                .then_with(|| a.pos.cmp(&b.pos))
        });
        candidates.into_iter().map(|c| (c.family, c.face)).collect()
    }

    /// Find an installed face that covers `ch`; see [`Self::covering_face`]
    /// for the preference order.
    #[must_use]
    pub fn face_covering(&self, ch: char, prefer: Option<&str>) -> Option<&SystemFontFace> {
        self.covering_face(ch, prefer).map(|(_, face)| face)
    }

    /// Find one installed face covering every character in `chars`, at the
    /// regular weight's ranking; see [`Self::face_covering_chars`].
    #[must_use]
    pub fn face_covering_all(
        &self,
        chars: &[char],
        prefer: Option<&str>,
    ) -> Option<&SystemFontFace> {
        self.face_covering_chars(chars, prefer, 400)
            .map(|(_, face)| face)
    }

    /// One installed face covering every character in `chars`, at the
    /// asked weight and slant; see [`Self::face_covering_chars_styled`].
    #[must_use]
    pub fn face_covering_all_styled(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        target_weight: u16,
        italic: bool,
    ) -> Option<&SystemFontFace> {
        self.face_covering_chars_styled(chars, prefer, target_weight, italic)
            .map(|(_, face)| face)
    }

    /// The distinct installed faces covering the characters of `text`, in
    /// first-use order. Whitespace and control characters are skipped. One
    /// face covering the whole text is returned alone when there is one.
    #[must_use]
    pub fn faces_covering(
        &self,
        text: &str,
        prefer: Option<&str>,
    ) -> Vec<(&SystemFontFamily, &SystemFontFace)> {
        self.faces_covering_styled(text, prefer, 400, false)
    }

    /// Like [`Self::faces_covering`], for text drawn at `target_weight`
    /// (`100..=900`), upright or italic as asked.
    #[must_use]
    pub fn faces_covering_styled(
        &self,
        text: &str,
        prefer: Option<&str>,
        target_weight: u16,
        italic: bool,
    ) -> Vec<(&SystemFontFamily, &SystemFontFace)> {
        let mut chars: Vec<char> = Vec::new();
        let mut seen_chars: HashSet<char> = HashSet::new();
        for ch in text.chars() {
            if seen_chars.insert(ch) {
                chars.push(ch);
            }
        }
        if let Some(found) = self.face_covering_chars_styled(&chars, prefer, target_weight, italic)
        {
            return vec![found];
        }
        let mut seen_faces: HashSet<(PathBuf, u32)> = HashSet::new();
        let mut out = Vec::new();
        for ch in chars {
            if let Some(found) = self.covering_face_styled(ch, prefer, target_weight, italic)
                && seen_faces.insert((found.1.path.clone(), found.1.face_index))
            {
                out.push(found);
            }
        }
        out
    }

    /// Whether `face`'s glyphs can be scaled by a layouter (it parses with
    /// usable scale metrics). The verdict is cached per face; the bytes a
    /// probe reads are not retained, so probing many faces stays cheap.
    fn face_is_drawable(&self, face: &SystemFontFace) -> bool {
        let key = (face.path.clone(), face.face_index);
        if let Ok(cache) = self.drawable_cache.lock()
            && let Some(drawable) = cache.get(&key)
        {
            return *drawable;
        }
        let cached_bytes = self
            .bytes_cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(&face.path).cloned());
        let drawable = match cached_bytes {
            Some(bytes) => crate::font::font_face_drawable(&bytes, face.face_index),
            None => {
                let meta_ok = std::fs::metadata(&face.path)
                    .map(|meta| meta.len() <= MAX_FONT_BYTES as u64)
                    .unwrap_or(false);
                meta_ok
                    && std::fs::read(&face.path)
                        .is_ok_and(|bytes| crate::font::font_face_drawable(&bytes, face.face_index))
            }
        };
        if let Ok(mut cache) = self.drawable_cache.lock() {
            if cache.len() >= 4096 {
                cache.clear();
            }
            cache.insert(key, drawable);
        }
        drawable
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

/// How a candidate face ranks for a coverage lookup, best first (M104 s10):
/// not a UI-only "Interface" face, not an ultra-thin face when regular text
/// is wanted, preferred tier (requested family or well-known script font)
/// before unpreferred families, matching boldness (`>= 600` vs `< 600`),
/// matching slant, preference order within the tier, nearest the wanted
/// weight, then by family name (compared from the precomputed lower-cased
/// names, then by position).
type CoverageRank = (u8, u8, u8, bool, bool, i32, u16);

/// True for UI-only faces such as "Hiragino Kaku Gothic Interface": the
/// platform's interface font, whose look clashes with the document fonts
/// beside it in the same run of text.
fn family_is_ui_interface(family: &SystemFontFamily) -> bool {
    std::iter::once(&family.name)
        .chain(family.aliases.iter())
        .any(|name| name.to_lowercase().contains("interface"))
}

/// The characters a face can draw, from its cmap, sorted and deduplicated
/// so callers can binary-search the list.
fn charset_of(font: &skrifa::FontRef<'_>) -> Vec<char> {
    let mut chars: Vec<char> = font
        .charmap()
        .mappings()
        .take(MAX_CMAP_MAPPINGS)
        .filter(|(_, gid)| *gid != skrifa::prelude::GlyphId::NOTDEF)
        .filter_map(|(codepoint, _)| char::from_u32(codepoint))
        .collect();
    chars.sort_unstable();
    chars.dedup();
    chars
}

/// The script `ch` belongs to, for choosing well-known covering fonts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScriptKind {
    Arabic,
    Hebrew,
    Devanagari,
    Bengali,
    Tamil,
    Telugu,
    Kannada,
    Malayalam,
    Gujarati,
    Thai,
    Japanese,
    Chinese,
    Korean,
    Cyrillic,
    Greek,
    European,
    Other,
}

fn script_kind(ch: char) -> ScriptKind {
    match ch {
        '\u{0600}'..='\u{06ff}'
        | '\u{0750}'..='\u{077f}'
        | '\u{08a0}'..='\u{08ff}'
        | '\u{fb50}'..='\u{fdff}'
        | '\u{fe70}'..='\u{feff}' => ScriptKind::Arabic,
        '\u{0590}'..='\u{05ff}' | '\u{fb1d}'..='\u{fb4f}' => ScriptKind::Hebrew,
        '\u{0900}'..='\u{097f}' => ScriptKind::Devanagari,
        '\u{0980}'..='\u{09ff}' => ScriptKind::Bengali,
        '\u{0a80}'..='\u{0aff}' => ScriptKind::Gujarati,
        '\u{0b80}'..='\u{0bff}' => ScriptKind::Tamil,
        '\u{0c00}'..='\u{0c7f}' => ScriptKind::Telugu,
        '\u{0c80}'..='\u{0cff}' => ScriptKind::Kannada,
        '\u{0d00}'..='\u{0d7f}' => ScriptKind::Malayalam,
        '\u{0e00}'..='\u{0e7f}' => ScriptKind::Thai,
        '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{ff66}'..='\u{ff9f}' => {
            ScriptKind::Japanese
        }
        '\u{1100}'..='\u{11ff}'
        | '\u{3130}'..='\u{318f}'
        | '\u{a960}'..='\u{a97f}'
        | '\u{ac00}'..='\u{d7af}'
        | '\u{d7b0}'..='\u{d7ff}' => ScriptKind::Korean,
        '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{2fa1f}' => ScriptKind::Chinese,
        '\u{0400}'..='\u{052f}'
        | '\u{2de0}'..='\u{2dff}'
        | '\u{a640}'..='\u{a69f}'
        | '\u{1c80}'..='\u{1c8f}' => ScriptKind::Cyrillic,
        '\u{0370}'..='\u{03ff}' | '\u{1f00}'..='\u{1fff}' => ScriptKind::Greek,
        // Other European letters: accented and extended Latin, Armenian
        // and Georgian.
        '\u{00c0}'..='\u{00ff}'
        | '\u{0100}'..='\u{024f}'
        | '\u{1e00}'..='\u{1eff}'
        | '\u{0530}'..='\u{058f}'
        | '\u{10a0}'..='\u{10ff}' => ScriptKind::European,
        _ => ScriptKind::Other,
    }
}

/// Plain sans families found on Windows, macOS and Linux alike, most
/// preferred first, for Cyrillic, Greek and other European letters.
// Arial goes before Helvetica: both embed whole in a published course to keep
// their kerning, and an Arial file holds one face (under 1 MB) where the
// Helvetica collections hold them all (4 MB).
const PLAIN_SANS_FAMILIES: &[&str] = &[
    "Inter",
    "Segoe UI",
    "Arial",
    "Helvetica Neue",
    "Helvetica",
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
];

/// Plain serif families found on Windows, macOS and Linux alike, most
/// preferred first, for serif Cyrillic, Greek and other European text.
const PLAIN_SERIF_FAMILIES: &[&str] = &[
    "Georgia",
    "Times New Roman",
    "Times",
    "PT Serif",
    "Liberation Serif",
    "DejaVu Serif",
    "Noto Serif",
    "Tinos",
    "Gelasio",
];

/// Whether the lower-cased family name `lower` is a known serif family,
/// so serif text prefers serif fallback families.
fn is_known_serif_family(lower: &str) -> bool {
    if lower.contains("sans") {
        return false;
    }
    if lower.contains("serif") {
        return true;
    }
    const KNOWN: &[&str] = &[
        "times",
        "times new roman",
        "georgia",
        "tinos",
        "gelasio",
        "merriweather",
        "playfair display",
        "lora",
        "garamond",
        "eb garamond",
        "cormorant garamond",
        "libre baskerville",
        "palatino",
        "book antiqua",
        "charis sil",
        "gentium",
        "source serif",
    ];
    KNOWN.iter().any(|known| {
        lower == *known
            || lower
                .strip_prefix(known)
                .is_some_and(|rest| rest.starts_with(' '))
    })
}

/// Well-known fonts for the scripts in `chars`, most preferred first. A
/// run mixing kana with kanji is Japanese text, so the Japanese fonts come
/// before the Chinese ones a lone kanji would suggest (M104 s10). Serif
/// text (whose own family is a known serif) prefers serif families for
/// the European scripts.
fn preferred_family_names_for_chars(chars: &[char], serif: bool) -> Vec<String> {
    let mut scripts: Vec<ScriptKind> = Vec::new();
    for &ch in chars {
        let script = script_kind(ch);
        if !scripts.contains(&script) {
            scripts.push(script);
        }
    }
    if scripts.contains(&ScriptKind::Japanese) {
        scripts.retain(|script| *script != ScriptKind::Japanese);
        scripts.insert(0, ScriptKind::Japanese);
    }
    let mut out: Vec<String> = Vec::new();
    for script in scripts {
        for name in preferred_family_names_for_script(script, serif) {
            if !out
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&name))
            {
                out.push(name);
            }
        }
    }
    out
}

/// Well-known fonts for `script`, most preferred first: the fonts the
/// platform ships for it, then the Noto fonts other platforms carry.
/// Cyrillic, Greek and other European letters use one fixed plain list
/// that exists on every platform; serif text prefers serif families.
fn preferred_family_names_for_script(script: ScriptKind, serif: bool) -> Vec<String> {
    match script {
        ScriptKind::Cyrillic | ScriptKind::Greek | ScriptKind::European => {
            let list = if serif {
                PLAIN_SERIF_FAMILIES
            } else {
                PLAIN_SANS_FAMILIES
            };
            return list.iter().map(|name| (*name).to_owned()).collect();
        }
        _ => {}
    }
    let platform: &[&str] = if cfg!(target_os = "macos") {
        match script {
            ScriptKind::Arabic => &["Geeza Pro", "Arial"],
            ScriptKind::Hebrew => &["Arial Hebrew", "Arial"],
            ScriptKind::Devanagari => &["Kohinoor Devanagari", "Devanagari MT"],
            ScriptKind::Bengali => &["Kohinoor Bengali", "Bangla MN"],
            ScriptKind::Tamil => &["Kohinoor Tamil", "Tamil MN"],
            ScriptKind::Telugu => &["Kohinoor Telugu"],
            ScriptKind::Kannada => &["Kohinoor Kannada"],
            ScriptKind::Malayalam => &["Kohinoor Malayalam"],
            ScriptKind::Gujarati => &["Kohinoor Gujarati"],
            ScriptKind::Thai => &["Thonburi", "Ayuthaya"],
            ScriptKind::Japanese => &["Hiragino Sans", "Hiragino Kaku Gothic ProN"],
            ScriptKind::Chinese => &["PingFang SC", "Songti SC", "STHeiti"],
            ScriptKind::Korean => &["Apple SD Gothic Neo", "AppleGothic"],
            ScriptKind::Cyrillic | ScriptKind::Greek | ScriptKind::European => &[],
            ScriptKind::Other => &[],
        }
    } else if cfg!(target_os = "windows") {
        match script {
            ScriptKind::Arabic => &["Segoe UI", "Traditional Arabic", "Simplified Arabic"],
            ScriptKind::Hebrew => &["Segoe UI", "Arial"],
            ScriptKind::Devanagari => &["Nirmala UI", "Mangal"],
            ScriptKind::Bengali => &["Nirmala UI", "Vrinda"],
            ScriptKind::Tamil => &["Nirmala UI", "Latha"],
            ScriptKind::Telugu => &["Nirmala UI", "Gautami"],
            ScriptKind::Kannada => &["Nirmala UI", "Tunga"],
            ScriptKind::Malayalam => &["Nirmala UI", "Kartika"],
            ScriptKind::Gujarati => &["Nirmala UI", "Shruti"],
            ScriptKind::Thai => &["Leelawadee UI", "Tahoma"],
            ScriptKind::Japanese => &["Yu Gothic", "Yu Gothic UI", "MS Gothic"],
            ScriptKind::Chinese => &["Microsoft YaHei", "SimSun"],
            ScriptKind::Korean => &["Malgun Gothic", "Gulim"],
            ScriptKind::Cyrillic | ScriptKind::Greek | ScriptKind::European => &[],
            ScriptKind::Other => &["Segoe UI"],
        }
    } else {
        &[]
    };
    let noto: &[&str] = match script {
        ScriptKind::Arabic => &["Noto Sans Arabic", "Noto Naskh Arabic"],
        ScriptKind::Hebrew => &["Noto Sans Hebrew"],
        ScriptKind::Devanagari => &["Noto Sans Devanagari"],
        ScriptKind::Bengali => &["Noto Sans Bengali"],
        ScriptKind::Tamil => &["Noto Sans Tamil"],
        ScriptKind::Telugu => &["Noto Sans Telugu"],
        ScriptKind::Kannada => &["Noto Sans Kannada"],
        ScriptKind::Malayalam => &["Noto Sans Malayalam"],
        ScriptKind::Gujarati => &["Noto Sans Gujarati"],
        ScriptKind::Thai => &["Noto Sans Thai"],
        ScriptKind::Japanese => &["Noto Sans JP", "Noto Sans CJK JP"],
        ScriptKind::Chinese => &["Noto Sans SC", "Noto Sans CJK SC"],
        ScriptKind::Korean => &["Noto Sans KR", "Noto Sans CJK KR"],
        ScriptKind::Cyrillic | ScriptKind::Greek | ScriptKind::European => &[],
        ScriptKind::Other => &[],
    };
    let mut out: Vec<String> = platform.iter().map(|name| (*name).to_owned()).collect();
    for name in noto.iter().chain(["Noto Sans CJK", "Noto Sans"].iter()) {
        if !out
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(name))
        {
            out.push((*name).to_owned());
        }
    }
    out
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

    /// An index over in-memory font bytes: `load_face_bytes` serves the
    /// pre-filled cache, so no font files on disk are needed.
    fn index_with(entries: &[(&str, u16, bool, &[u8])]) -> SystemFontIndex {
        let mut families = Vec::new();
        let mut lookup = HashMap::new();
        let mut cmap_cache = CmapCache::new();
        let mut bytes: HashMap<PathBuf, Arc<[u8]>> = HashMap::new();
        for (name, weight, italic, font_bytes) in entries {
            let path = PathBuf::from(format!("{name}-{weight}-{italic}.ttf"));
            let chars = skrifa::FontRef::new(font_bytes)
                .map(|font| charset_of(&font))
                .unwrap_or_default();
            cmap_cache
                .entry(path.clone())
                .or_default()
                .insert(0, chars.into_boxed_slice());
            bytes.insert(path.clone(), Arc::from(*font_bytes));
            lookup.insert(name.to_lowercase(), families.len());
            families.push(SystemFontFamily {
                name: (*name).to_owned(),
                aliases: Vec::new(),
                faces: vec![SystemFontFace {
                    style: FontFileStyle::Regular,
                    weight: *weight,
                    italic: *italic,
                    path,
                    face_index: 0,
                    embedding_restricted: false,
                }],
                embedding_restricted: false,
            });
        }
        SystemFontIndex {
            families,
            lookup,
            face_weights: HashMap::new(),
            bytes_cache: Mutex::new(bytes),
            drawable_cache: Mutex::new(HashMap::new()),
            cmap_cache,
            orders: Mutex::default(),
            rank_data: OnceLock::new(),
        }
    }

    #[test]
    fn m104_s4_face_cmap_is_read_at_most_once() {
        let index = index_with(&[("Fake Sans", 400, false, crate::text_metrics::INTER_REGULAR)]);
        let face = &index.families[0].faces[0];
        assert!(index.face_covers(face, 'A'));
        assert!(!index.face_covers(face, '\u{0645}'));
        // Poison the byte cache: a second cmap read would now see garbage
        // and lose the glyph, so staying covered proves the cmap was reused.
        if let Ok(mut cache) = index.bytes_cache.lock() {
            cache.insert(face.path.clone(), Arc::from(&b"garbage"[..]));
        }
        assert!(index.face_covers(face, 'A'));
        let cached = Some(index.cmap_cache.len());
        assert_eq!(cached, Some(1));
    }

    #[test]
    fn m104_s4_garbage_font_bytes_are_skipped_without_crashing() {
        let index = index_with(&[
            ("Broken", 400, false, b"this is not a font"),
            ("Fake Sans", 400, false, crate::text_metrics::INTER_REGULAR),
        ]);
        let found = index.covering_face('A', Some("Broken"));
        assert_eq!(
            found.map(|(family, _)| family.name.as_str()),
            Some("Fake Sans")
        );
        assert!(index.face_covering('\u{10ffff}', None).is_none());
        let empty = index_with(&[("Broken", 400, false, b"")]);
        assert!(empty.face_covering('A', None).is_none());
    }

    #[test]
    fn m104_s4_preferred_family_wins_then_script_font() {
        let index = index_with(&[
            ("Alpha", 400, false, crate::text_metrics::INTER_REGULAR),
            ("Zebra", 400, false, crate::text_metrics::INTER_REGULAR),
        ]);
        let preferred = index.covering_face('A', Some("Zebra"));
        assert_eq!(preferred.map(|(f, _)| f.name.as_str()), Some("Zebra"));
        // No preference: the regular face of the earlier family wins.
        let plain = index.covering_face('A', None);
        assert_eq!(plain.map(|(f, _)| f.name.as_str()), Some("Alpha"));
        // The cross is in the symbol font only. Its well-known name
        // wins over a plainer regular face even though it is bold italic.
        let scripted = index_with(&[
            ("Alpha", 400, false, crate::text_metrics::SYMBOLS_FALLBACK),
            (
                "Noto Sans",
                700,
                true,
                crate::text_metrics::SYMBOLS_FALLBACK,
            ),
        ]);
        let found = scripted.covering_face('\u{2715}', None);
        assert_eq!(found.map(|(f, _)| f.name.as_str()), Some("Noto Sans"));
    }

    #[test]
    fn m104_s4_cold_and_warm_lookup_reach_face_401() {
        let mut entries: Vec<(String, u16, bool, &[u8])> = (0..400)
            .map(|i| (format!("Aaa{i:03}"), 400, false, &b"garbage"[..]))
            .collect();
        entries.push((
            "Zzz Good".to_owned(),
            400,
            false,
            include_bytes!("../../open-fonts/fonts/lato/regular.ttf"),
        ));
        let refs: Vec<(&str, u16, bool, &[u8])> = entries
            .iter()
            .map(|(name, weight, italic, bytes)| (name.as_str(), *weight, *italic, *bytes))
            .collect();
        let index = index_with(&refs);
        for _ in 0..3 {
            let (family, face) = index.face_covering_chars(&['ƀ'], None, 400).unwrap();
            assert_eq!(family.name, "Zzz Good");
            assert!(index.face_covers(face, 'ƀ'));
        }
    }

    #[test]
    fn m104_s10_one_face_covering_all_chars_wins_over_interface_and_thin() {
        // Every fake face carries the same bytes, so each covers 'A' and 'B';
        // the ranking alone decides. The Interface face is regular weight and
        // the W0 face is a well-known Japanese name, yet the W3 face wins.
        let index = index_with(&[
            (
                "Hiragino Kaku Gothic Interface",
                400,
                false,
                crate::text_metrics::INTER_REGULAR,
            ),
            (
                "Hiragino Sans W0",
                100,
                false,
                crate::text_metrics::INTER_REGULAR,
            ),
            (
                "Hiragino Sans W3",
                300,
                false,
                crate::text_metrics::INTER_REGULAR,
            ),
        ]);
        let found = index.face_covering_chars(&['A', 'B'], None, 400);
        assert_eq!(
            found.map(|(family, _)| family.name.as_str()),
            Some("Hiragino Sans W3")
        );
        // A lone character of the same text takes the same face, not the
        // Interface face or the W0 face.
        let single = index.covering_face('A', None);
        assert_eq!(
            single.map(|(family, _)| family.name.as_str()),
            Some("Hiragino Sans W3")
        );
    }

    #[test]
    fn m104_s10_no_single_face_covering_all_chars_returns_none() {
        // Inter draws 'A' but not the cross; the symbol font is the reverse.
        let index = index_with(&[
            ("Fake Sans", 400, false, crate::text_metrics::INTER_REGULAR),
            ("Symbols", 400, false, crate::text_metrics::SYMBOLS_FALLBACK),
        ]);
        assert!(
            index
                .face_covering_chars(&['A', '\u{2715}'], None, 400)
                .is_none()
        );
        assert!(
            index
                .face_covering_chars(&['な', '職'], None, 400)
                .is_none()
        );
        // faces_covering still reports both faces for the mixed string.
        let found = index.faces_covering("A\u{2715}", None);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn m104_s10_regular_weight_beats_thin_and_well_known_beats_plain() {
        let thin_vs_regular = index_with(&[
            ("Thin", 100, false, crate::text_metrics::INTER_REGULAR),
            ("Regular", 400, false, crate::text_metrics::INTER_REGULAR),
        ]);
        let found = thin_vs_regular.face_covering_chars(&['A'], None, 400);
        assert_eq!(
            found.map(|(family, _)| family.name.as_str()),
            Some("Regular")
        );
        // Asking for thin text itself lifts the thin penalty.
        let light = thin_vs_regular.face_covering_chars(&['A'], None, 100);
        assert_eq!(light.map(|(family, _)| family.name.as_str()), Some("Thin"));

        // "Noto Sans" is a well-known fallback name, so it wins for the whole
        // run even though it is bold italic and the plain face is regular.
        let scripted = index_with(&[
            ("Alpha", 400, false, crate::text_metrics::INTER_REGULAR),
            ("Noto Sans", 700, true, crate::text_metrics::INTER_REGULAR),
        ]);
        let found = scripted.face_covering_chars(&['A', 'B'], None, 400);
        assert_eq!(
            found.map(|(family, _)| family.name.as_str()),
            Some("Noto Sans")
        );
    }

    #[test]
    fn m104_s10_mixed_kana_kanji_run_prefers_japanese_fonts() {
        // "職場の安全の基本" mixes kanji (Chinese script range) with kana; the
        // run is Japanese, so Hiragino ranks before PingFang.
        let names = preferred_family_names_for_chars(&['職', '場', 'の', '安', '全'], false);
        let rank = |wanted: &str| {
            names
                .iter()
                .position(|name| name.eq_ignore_ascii_case(wanted))
        };
        if cfg!(target_os = "macos") {
            assert!(
                rank("Hiragino Sans") < rank("PingFang SC"),
                "Japanese fonts first: {names:?}"
            );
        } else if cfg!(target_os = "windows") {
            assert!(
                rank("Yu Gothic") < rank("Microsoft YaHei"),
                "Japanese fonts first: {names:?}"
            );
        }
    }

    #[test]
    fn m104_s10_generic_regular_name_does_not_override_os2_weight() {
        // Hiragino Sans W2 declares OS/2 weight 250 with subfamily
        // "Regular": the stepped OS/2 weight wins over the generic name,
        // while an informative name still beats an off-step OS/2 weight.
        assert_eq!(
            crate::font::resolve_weight(250.0, "regular", || Some(400)),
            300
        );
        assert_eq!(
            crate::font::resolve_weight(250.0, "extra-light italic", || Some(200)),
            200
        );
        assert_eq!(
            crate::font::resolve_weight(400.0, "regular", || Some(400)),
            400
        );
    }

    #[test]
    fn m104_s4_faces_covering_a_string_are_distinct() {
        let index = index_with(&[
            ("Fake Sans", 400, false, crate::text_metrics::INTER_REGULAR),
            ("Symbols", 400, false, crate::text_metrics::SYMBOLS_FALLBACK),
        ]);
        let found = index.faces_covering("A\u{2715}A", None);
        let names: Vec<&str> = found
            .iter()
            .map(|(family, _)| family.name.as_str())
            .collect();
        assert_eq!(names, ["Fake Sans", "Symbols"]);
    }

    #[test]
    fn m106_s5_many_distinct_chars_keep_single_lookup_answers() {
        // Thousands of distinct characters must get the same answers the
        // one-by-one lookups gave before coverage was sped up: no single
        // face here covers the private-use range, 'A'/'B' come from the
        // text face, and the cross still comes from the symbol face.
        let index = index_with(&[
            ("Fake Sans", 400, false, crate::text_metrics::INTER_REGULAR),
            ("Symbols", 400, false, crate::text_metrics::SYMBOLS_FALLBACK),
        ]);
        let mut chars: Vec<char> = (0..3000)
            .filter_map(|i| char::from_u32(0xe000 + i))
            .collect();
        chars.push('A');
        chars.push('\u{2715}');
        assert_eq!(index.face_covering_chars(&chars, None, 400), None);
        let pair = index.face_covering_chars(&['A', 'B'], None, 400);
        assert_eq!(
            pair.map(|(family, _)| family.name.as_str()),
            Some("Fake Sans")
        );
        let mut text: String = chars.iter().collect();
        text.push('A');
        let names: Vec<&str> = index
            .faces_covering(&text, None)
            .iter()
            .map(|(family, _)| family.name.as_str())
            .collect();
        assert_eq!(names, ["Fake Sans", "Symbols"]);
        // Every face was probed many times above but read only once.
        let cached = Some(index.cmap_cache.len());
        assert_eq!(cached, Some(2));
    }

    #[test]
    fn m106_s5_probing_faces_does_not_keep_their_file_bytes() {
        // Coverage probes walk many installed faces. Their cmaps stay
        // cached, but the file bytes of a merely probed face must not pile
        // up in memory (7 uncovered characters once held 326 MB of font
        // files). A chosen face can still be loaded on demand afterwards.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-m106-s5-probe-{}-{stamp}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let write_ok = std::fs::create_dir_all(&dir).is_ok()
            && std::fs::write(dir.join("only.ttf"), crate::text_metrics::INTER_REGULAR).is_ok();
        assert!(write_ok, "temp font folder must be writable");
        let index = SystemFontIndex::from_folders(std::slice::from_ref(&dir));
        assert!(index.face_covering('A', None).is_some());
        for i in 0..300u32 {
            if let Some(ch) = char::from_u32(0x10f000 + i) {
                assert!(index.face_covering(ch, None).is_none());
            }
        }
        let probed = Some(index.cmap_cache.len());
        assert_eq!(probed, Some(1), "the one face is read exactly once");
        let retained_bytes = index.bytes_cache.lock().ok().map(|cache| cache.len());
        assert_eq!(
            retained_bytes,
            Some(0),
            "probed faces must not keep their file bytes in memory"
        );
        let face = index.families.first().and_then(|f| f.faces.first());
        assert!(
            face.is_some_and(|face| index.load_face_bytes(face).is_some()),
            "a chosen face still loads its bytes on demand"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    const B11_SANS_REGULAR: &[u8] =
        include_bytes!("../../open-fonts/fonts/liberation-sans/regular.ttf");
    const B11_SANS_BOLD: &[u8] = include_bytes!("../../open-fonts/fonts/liberation-sans/bold.ttf");
    const B11_SANS_ITALIC: &[u8] =
        include_bytes!("../../open-fonts/fonts/liberation-sans/italic.ttf");
    const B11_SERIF_BOLD: &[u8] =
        include_bytes!("../../open-fonts/fonts/liberation-serif/bold.ttf");

    #[test]
    fn m108_b11_bold_cyrillic_picks_bold_preferred_sans_not_earlier_serif() {
        let index = index_with(&[
            ("Alpha Decorative", 700, false, B11_SERIF_BOLD),
            ("Noto Sans", 400, false, B11_SANS_REGULAR),
            ("Noto Sans", 600, false, B11_SANS_BOLD),
            ("Noto Sans", 700, false, B11_SANS_BOLD),
        ]);
        let bold = index.covering_face_styled('Ж', Some("Inter"), 700, false);
        assert_eq!(
            bold.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Noto Sans", 700)),
            "bold Cyrillic takes the bold face of the preferred sans"
        );
        let greek = index.covering_face_styled('Ω', Some("Inter"), 700, false);
        assert_eq!(
            greek.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Noto Sans", 700)),
            "bold Greek takes the bold face of the preferred sans"
        );
        // Regular text is unchanged: the regular face of the same family.
        let regular = index.covering_face_styled('Ж', Some("Inter"), 400, false);
        assert_eq!(
            regular.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Noto Sans", 400))
        );
        let plain = index.covering_face('Ж', Some("Inter"));
        assert_eq!(
            plain.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Noto Sans", 400)),
            "the unweighted lookup still ranks at regular"
        );
    }

    #[test]
    fn m108_b11_semibold_cyrillic_picks_the_semibold_face() {
        let index = index_with(&[
            ("Alpha Decorative", 700, false, B11_SERIF_BOLD),
            ("Noto Sans", 400, false, B11_SANS_REGULAR),
            ("Noto Sans", 600, false, B11_SANS_BOLD),
            ("Noto Sans", 700, false, B11_SANS_BOLD),
        ]);
        let found = index.covering_face_styled('Д', Some("Inter"), 600, false);
        assert_eq!(
            found.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Noto Sans", 600))
        );
        // The whole run at semibold takes the same face.
        let run = index.face_covering_chars_styled(&['Д', 'ж', 'Ω'], Some("Inter"), 600, false);
        assert_eq!(
            run.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Noto Sans", 600))
        );
    }

    #[test]
    fn m108_b11_only_regular_preferred_face_beats_decorative_bold() {
        // Family preference comes before weight distance: the regular face
        // of the preferred sans wins over a bold decorative serif.
        let index = index_with(&[
            ("Alpha Decorative", 700, false, B11_SERIF_BOLD),
            ("Noto Sans", 400, false, B11_SANS_REGULAR),
        ]);
        let found = index.covering_face_styled('Ж', Some("Inter"), 700, false);
        assert_eq!(
            found.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Noto Sans", 400))
        );
    }

    #[test]
    fn m108_b11_italic_cyrillic_picks_the_italic_face() {
        let index = index_with(&[
            ("Noto Sans", 400, false, B11_SANS_REGULAR),
            ("Noto Sans", 400, true, B11_SANS_ITALIC),
            ("Noto Sans", 700, false, B11_SANS_BOLD),
        ]);
        let found = index.covering_face_styled('Ж', Some("Inter"), 400, true);
        assert_eq!(
            found.map(|(family, face)| (family.name.as_str(), face.weight, face.italic)),
            Some(("Noto Sans", 400, true))
        );
    }

    #[test]
    fn m108_b11_serif_text_prefers_a_serif_family_for_cyrillic() {
        let index = index_with(&[
            ("Alpha Sans", 700, false, B11_SANS_BOLD),
            ("Liberation Serif", 700, false, B11_SERIF_BOLD),
            ("Noto Sans", 700, false, B11_SANS_BOLD),
        ]);
        let found = index.covering_face_styled('Ж', Some("Times New Roman"), 700, false);
        assert_eq!(
            found.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Liberation Serif", 700)),
            "serif text takes a serif fallback, not the alphabetically earlier sans"
        );
    }

    #[test]
    fn m108_b11_preferred_names_cover_cyrillic_greek_and_european() {
        let sans = preferred_family_names_for_chars(&['Ж'], false);
        assert!(sans.iter().any(|name| name == "Segoe UI"), "{sans:?}");
        assert!(sans.iter().any(|name| name == "DejaVu Sans"), "{sans:?}");
        let serif = preferred_family_names_for_chars(&['Ω'], true);
        assert!(
            serif.iter().any(|name| name == "Liberation Serif"),
            "{serif:?}"
        );
        assert!(!serif.iter().any(|name| name == "Segoe UI"), "{serif:?}");
        let european = preferred_family_names_for_chars(&['ă'], false);
        assert!(european.iter().any(|name| name == "Arial"), "{european:?}");
    }

    #[test]
    fn m108_b11_regular_only_preferred_family_does_not_block_bold_plain_sans() {
        let index = index_with(&[
            ("Inter", 400, false, B11_SANS_REGULAR),
            ("Helvetica Neue", 400, false, B11_SANS_REGULAR),
            ("Helvetica Neue", 700, false, B11_SANS_BOLD),
            ("Alpha Decorative", 700, false, B11_SERIF_BOLD),
        ]);
        let bold = index.covering_face_styled('Ж', Some("Inter"), 700, false);
        assert_eq!(
            bold.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Helvetica Neue", 700)),
            "bold Cyrillic must take a bold preferred sans over a regular-only Inter"
        );
        let semibold = index.covering_face_styled('Ω', Some("Inter"), 600, false);
        assert_eq!(
            semibold.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Helvetica Neue", 700)),
            "semibold Greek must also take the bold preferred sans over regular-only Inter"
        );
        let regular = index.covering_face_styled('Ж', Some("Inter"), 400, false);
        assert_eq!(
            regular.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Inter", 400)),
            "regular Cyrillic still prefers Inter 400"
        );
        // When no preferred family has a bold face, a preferred regular face
        // still beats an unpreferred decorative bold face.
        let regular_only = index_with(&[
            ("Noto Sans", 400, false, B11_SANS_REGULAR),
            ("Alpha Decorative", 700, false, B11_SERIF_BOLD),
        ]);
        let fallback = regular_only.covering_face_styled('Ж', Some("Inter"), 700, false);
        assert_eq!(
            fallback.map(|(family, face)| (family.name.as_str(), face.weight)),
            Some(("Noto Sans", 400))
        );
    }

    #[test]
    fn m108_b11_sans_serif_names_are_not_treated_as_serif() {
        let index = index_with(&[
            ("Liberation Serif", 700, false, B11_SERIF_BOLD),
            ("Noto Sans", 700, false, B11_SANS_BOLD),
        ]);
        for sans in ["Microsoft Sans Serif", "MS Sans Serif", "sans-serif"] {
            assert!(
                !is_known_serif_family(&sans.to_lowercase()),
                "{sans} must not be classified as serif"
            );
            let found = index.covering_face_styled('Ж', Some(sans), 700, false);
            assert_eq!(
                found.map(|(family, _)| family.name.as_str()),
                Some("Noto Sans"),
                "{sans} must get sans fallback"
            );
        }
        for serif in ["Times New Roman", "Liberation Serif", "Noto Serif"] {
            assert!(
                is_known_serif_family(&serif.to_lowercase()),
                "{serif} must be classified as serif"
            );
            let found = index.covering_face_styled('Ж', Some(serif), 700, false);
            assert_eq!(
                found.map(|(family, _)| family.name.as_str()),
                Some("Liberation Serif"),
                "{serif} must get serif fallback"
            );
        }
    }
}
