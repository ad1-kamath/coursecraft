//! Find the fonts installed on this computer (desktop only).
//!
//! Font folders are checked in a fixed order, files are read with `skrifa`
//! (supporting `.ttf`, `.otf`, `.ttc`, and `.otc`), and anything unreadable or
//! oversized is skipped. Font bytes are loaded lazily and cached on first use.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use skrifa::MetadataProvider as _;

use crate::font::{FontFileStyle, MAX_FONT_BYTES, font_collection_info};

/// How deep below a font folder we walk before stopping.
const MAX_DEPTH: u32 = 6;
/// Maximum number of directory entries examined across all folders.
const MAX_ENTRIES: usize = 10_000;
/// Maximum number of never-before-read faces probed by one coverage lookup.
/// Faces whose cmap is already cached do not count, so repeated lookups keep
/// making progress through the index instead of stopping at the same place.
const MAX_FACES_PROBED_PER_LOOKUP: usize = 192;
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
type CmapCache = Mutex<HashMap<(PathBuf, u32), Arc<HashSet<char>>>>;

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
    /// Character sets read from each probed face's cmap, keyed by
    /// `(path, face_index)`. A face that does not parse caches an empty set,
    /// so its file is opened at most once however often it is probed.
    cmap_cache: CmapCache,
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
                if let Some(&existing_idx) = lookup.get(&key) {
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
            cmap_cache: Mutex::new(HashMap::new()),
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

    /// The character set of `face`, read from its cmap on first use and
    /// cached afterwards. The second value is false when the cached set was
    /// reused, so callers can bound how many new files one lookup opens.
    fn face_charset(&self, face: &SystemFontFace) -> (Arc<HashSet<char>>, bool) {
        let key = (face.path.clone(), face.face_index);
        if let Ok(cache) = self.cmap_cache.lock()
            && let Some(set) = cache.get(&key)
        {
            return (Arc::clone(set), false);
        }
        let set: Arc<HashSet<char>> = Arc::new(
            self.load_face_bytes(face)
                .map_or_else(HashSet::default, |bytes| {
                    charset_of(&bytes, face.face_index)
                }),
        );
        if let Ok(mut cache) = self.cmap_cache.lock() {
            cache.insert(key, Arc::clone(&set));
        }
        (set, true)
    }

    fn cmap_cached(&self, face: &SystemFontFace) -> bool {
        self.cmap_cache
            .lock()
            .is_ok_and(|cache| cache.contains_key(&(face.path.clone(), face.face_index)))
    }

    /// True when `face` has a glyph for `ch`, reading and caching its cmap
    /// on first use. Garbage or oversized files cover nothing.
    #[must_use]
    pub fn face_covers(&self, face: &SystemFontFace, ch: char) -> bool {
        self.face_charset(face).0.contains(&ch)
    }

    /// Probe one face for every character in `chars`. Returns `Some(false)`
    /// only when the probe budget ran out before this face could be read.
    fn probe_face_chars(
        &self,
        face: &SystemFontFace,
        chars: &[char],
        probed_new: &mut usize,
    ) -> Option<bool> {
        if !self.cmap_cached(face) && *probed_new >= MAX_FACES_PROBED_PER_LOOKUP {
            return None;
        }
        let (set, loaded_now) = self.face_charset(face);
        if loaded_now {
            *probed_new = probed_new.saturating_add(1);
        }
        Some(chars.iter().all(|ch| set.contains(ch)))
    }

    /// Find an installed face that covers `ch`, preferring the weight nearest
    /// `target_weight` among the candidates the ranking admits.
    ///
    /// Preference order (M104 s10): one face covering everything asked for
    /// beats a patchwork of faces; UI-only "Interface" faces and thin faces
    /// (under weight 300, when a regular-weight text is wanted) lose to a
    /// regular face; then the family named by `prefer`, then the well-known
    /// script fonts for the characters' scripts, then any covering face,
    /// upright and nearest the wanted weight first. At most
    /// [`MAX_FACES_PROBED_PER_LOOKUP`] never-read faces are opened.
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
        if ch.is_whitespace() || ch.is_control() {
            return None;
        }
        self.face_covering_chars(&[ch], prefer, target_weight)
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
        let mut wanted: Vec<char> = Vec::new();
        for &ch in chars {
            if !ch.is_whitespace() && !ch.is_control() && !wanted.contains(&ch) {
                wanted.push(ch);
            }
        }
        if wanted.is_empty() {
            return None;
        }
        let pref_names = preferred_family_names_for_chars(&wanted);
        let prefer_name = prefer.filter(|name| !name.trim().is_empty());
        let mut candidates: Vec<(&SystemFontFamily, &SystemFontFace)> = Vec::new();
        for family in &self.families {
            for face in &family.faces {
                candidates.push((family, face));
            }
        }
        candidates.sort_by_key(|(family, face)| {
            coverage_rank(family, face, prefer_name, &pref_names, target_weight)
        });
        let mut probed_new = 0usize;
        for (family, face) in candidates {
            if self.probe_face_chars(face, &wanted, &mut probed_new) == Some(true) {
                return Some((family, face));
            }
        }
        None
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

    /// The distinct installed faces covering the characters of `text`, in
    /// first-use order. Whitespace and control characters are skipped. One
    /// face covering the whole text is returned alone when there is one.
    #[must_use]
    pub fn faces_covering(
        &self,
        text: &str,
        prefer: Option<&str>,
    ) -> Vec<(&SystemFontFamily, &SystemFontFace)> {
        let mut chars: Vec<char> = Vec::new();
        for ch in text.chars() {
            if !chars.contains(&ch) {
                chars.push(ch);
            }
        }
        if let Some(found) = self.face_covering_chars(&chars, prefer, 400) {
            return vec![found];
        }
        let mut seen_chars: HashSet<char> = HashSet::new();
        let mut seen_faces: HashSet<(PathBuf, u32)> = HashSet::new();
        let mut out = Vec::new();
        for ch in chars {
            if !seen_chars.insert(ch) {
                continue;
            }
            if let Some(found) = self.covering_face(ch, prefer)
                && seen_faces.insert((found.1.path.clone(), found.1.face_index))
            {
                out.push(found);
            }
        }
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

/// How a candidate face ranks for a coverage lookup, best first (M104 s10):
/// not a UI-only "Interface" face, not an ultra-thin face when regular text
/// is wanted, then the requested family, then the well-known script fonts,
/// then upright, then nearest the wanted weight, then by family name.
type CoverageRank = (u8, u8, i32, bool, u16, String);

fn coverage_rank(
    family: &SystemFontFamily,
    face: &SystemFontFace,
    prefer: Option<&str>,
    pref_names: &[String],
    target_weight: u16,
) -> CoverageRank {
    let interface = family_is_ui_interface(family);
    let thin = face.weight < 300 && target_weight >= 300;
    let pref_rank = if prefer.is_some_and(|name| family_matches_name(family, name, true)) {
        -1
    } else {
        pref_names
            .iter()
            .position(|name| family_matches_name(family, name, true))
            .map_or(pref_names.len() as i32, |rank| rank as i32)
    };
    (
        u8::from(interface),
        u8::from(thin),
        pref_rank,
        face.italic,
        face.weight.abs_diff(target_weight),
        family.name.to_lowercase(),
    )
}

/// True for UI-only faces such as "Hiragino Kaku Gothic Interface": the
/// platform's interface font, whose look clashes with the document fonts
/// beside it in the same run of text.
fn family_is_ui_interface(family: &SystemFontFamily) -> bool {
    std::iter::once(&family.name)
        .chain(family.aliases.iter())
        .any(|name| name.to_lowercase().contains("interface"))
}

/// Whether `family` (or an alias) is `name`; with `allow_weight_suffix`, a
/// family shipped per weight under suffixed names ("Hiragino Sans W3" for
/// "Hiragino Sans") also matches.
fn family_matches_name(family: &SystemFontFamily, name: &str, allow_weight_suffix: bool) -> bool {
    let wanted = name.trim().to_lowercase();
    if wanted.is_empty() {
        return false;
    }
    std::iter::once(&family.name)
        .chain(family.aliases.iter())
        .any(|candidate| {
            let lower = candidate.trim().to_lowercase();
            lower == wanted
                || (allow_weight_suffix
                    && lower
                        .strip_prefix(wanted.as_str())
                        .is_some_and(|rest| rest.starts_with(' ')))
        })
}

/// The characters a face can draw, from its cmap. Unreadable input, an
/// oversized file and a collection index past the end all yield an empty set.
fn charset_of(bytes: &[u8], face_index: u32) -> HashSet<char> {
    if bytes.is_empty() || bytes.len() > MAX_FONT_BYTES {
        return HashSet::new();
    }
    let Ok(font) = skrifa::FontRef::from_index(bytes, face_index) else {
        return HashSet::new();
    };
    font.charmap()
        .mappings()
        .take(MAX_CMAP_MAPPINGS)
        .filter_map(|(codepoint, _)| char::from_u32(codepoint))
        .collect()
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
        _ => ScriptKind::Other,
    }
}

/// Well-known fonts for the scripts in `chars`, most preferred first. A
/// run mixing kana with kanji is Japanese text, so the Japanese fonts come
/// before the Chinese ones a lone kanji would suggest (M104 s10).
fn preferred_family_names_for_chars(chars: &[char]) -> Vec<String> {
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
        for name in preferred_family_names_for_script(script) {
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
fn preferred_family_names_for_script(script: ScriptKind) -> Vec<String> {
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
        let mut bytes: HashMap<PathBuf, Arc<[u8]>> = HashMap::new();
        for (name, weight, italic, font_bytes) in entries {
            let path = PathBuf::from(format!("{name}-{weight}-{italic}.ttf"));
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
            cmap_cache: Mutex::new(HashMap::new()),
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
        let cached = index.cmap_cache.lock().ok().map(|cache| cache.len());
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
    fn m104_s4_probe_budget_bounds_new_faces_read() {
        let mut entries: Vec<(String, u16, bool, &[u8])> = (0..250)
            .map(|i| (format!("Aaa{i:03}"), 400, false, &b"garbage"[..]))
            .collect();
        entries.push((
            "Zzz Good".to_owned(),
            400,
            false,
            crate::text_metrics::INTER_REGULAR,
        ));
        let refs: Vec<(&str, u16, bool, &[u8])> = entries
            .iter()
            .map(|(name, weight, italic, bytes)| (name.as_str(), *weight, *italic, *bytes))
            .collect();
        let index = index_with(&refs);
        assert!(index.face_covering('A', None).is_none());
        let probed = index.cmap_cache.lock().ok().map(|cache| cache.len());
        assert_eq!(probed, Some(MAX_FACES_PROBED_PER_LOOKUP));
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
        let names = preferred_family_names_for_chars(&['職', '場', 'の', '安', '全']);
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
}
