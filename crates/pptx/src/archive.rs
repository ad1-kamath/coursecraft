//! Zip archive reading, OPC relationship parsing, media naming, and font helpers.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::sync::Arc;

use coursecraft_course::{ObjectKind, Path, Slide};

use crate::xml_tree::{XmlNode, parse_xml_tree};
use crate::{ImportReport, Limits, PptxError, ReportItem, SkipKind};

/// Validate that a relative archive path has no traversal or unsafe components.
#[must_use]
pub fn is_safe_relative_path(path: &str) -> bool {
    coursecraft_course::is_safe_media_path(path)
}

/// Resolves a relationship target relative to a part folder.
///
/// A leading `/` means the package root, as Open Packaging Conventions define it.
/// Returns `None` if the target is external, contains invalid characters,
/// or escapes the root via `..`.
#[must_use]
pub fn resolve_target(part_folder: &str, target: &str) -> Option<String> {
    if target.is_empty()
        || target.contains('\\')
        || target.contains(':')
        || target.chars().any(char::is_control)
    {
        return None;
    }
    let mut segments: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        part_folder.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in target.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if segments.is_empty() {
                return None;
            }
            segments.pop();
        } else {
            segments.push(seg);
        }
    }
    if segments.is_empty() {
        return None;
    }
    let resolved = segments.join("/");
    if !is_safe_relative_path(&resolved) {
        return None;
    }
    Some(resolved)
}

/// Represents an entry in a `_rels` file.
#[derive(Debug, Clone)]
pub(crate) struct Relationship {
    pub(crate) target: Option<String>,
    pub(crate) is_external: bool,
    /// The raw address of an external relationship (`TargetMode="External"`).
    pub(crate) external_target: Option<String>,
}

/// Parse a `_rels` file into a map of relationship id to [`Relationship`].
pub(crate) fn parse_relationships(
    xml_str: &str,
    part_name: &str,
    part_folder: &str,
    max_depth: usize,
) -> Result<HashMap<String, Relationship>, PptxError> {
    let root = parse_xml_tree(xml_str, part_name, max_depth)?;
    let mut map = HashMap::new();
    for child in root.children_named("Relationship") {
        let Some(id) = child.attr("Id") else {
            continue;
        };
        let target_raw = child.attr("Target").unwrap_or_default();
        let target_mode = child.attr("TargetMode");
        let is_external = target_mode == Some("External")
            || target_raw.starts_with("http://")
            || target_raw.starts_with("https://");

        let target = if is_external {
            None
        } else {
            resolve_target(part_folder, target_raw)
        };

        map.insert(
            id.to_string(),
            Relationship {
                target,
                is_external,
                external_target: if is_external && !target_raw.is_empty() {
                    Some(target_raw.to_string())
                } else {
                    None
                },
            },
        );
    }
    Ok(map)
}

/// Sanitise a media file name to `[a-z0-9._-]`, lowercase, and deduplicate with `-2`, `-3`.
pub(crate) fn sanitize_media_name(name: &str, existing: &HashSet<String>) -> String {
    let path = std::path::Path::new(name);
    let raw_stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let raw_ext = path.extension().and_then(|s| s.to_str()).unwrap_or("png");

    let clean_stem: String = raw_stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let stem = if clean_stem.trim_matches('-').is_empty() {
        "image"
    } else {
        clean_stem.trim_matches('-')
    };

    let clean_ext: String = raw_ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let ext = if clean_ext.is_empty() {
        "png"
    } else {
        &clean_ext
    };

    let base = format!("{stem}.{ext}");
    if !existing.contains(&base) {
        return base;
    }

    let mut counter: usize = 2;
    loop {
        let candidate = format!("{stem}-{counter}.{ext}");
        if !existing.contains(&candidate) {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

/// Extract embedded font faces from `p:embeddedFontLst`, deobfuscating
/// `.fntdata` / `.odttf` parts using their ECMA-376 GUID key.
pub(crate) fn import_embedded_fonts(
    pres_tree: &XmlNode,
    pres_rels: &HashMap<String, Relationship>,
    entries: &Entries<'_>,
    imported_media: &mut Vec<(String, Vec<u8>)>,
    report: &mut ImportReport,
) -> Vec<coursecraft_course::FontFace> {
    use coursecraft_course::{FontFace, FontStyle};

    let Some(list) = pres_tree.find_descendant("embeddedFontLst") else {
        return Vec::new();
    };
    let mut faces = Vec::new();
    let mut used_paths: HashSet<String> = imported_media
        .iter()
        .map(|(p, _)| p.to_ascii_lowercase())
        .collect();

    for entry in list.children_named("embeddedFont") {
        let Some(family) = entry
            .child("font")
            .and_then(|n| n.attr("typeface"))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
        else {
            continue;
        };

        let style_nodes = [
            ("regular", FontStyle::Regular),
            ("bold", FontStyle::Bold),
            ("italic", FontStyle::Italic),
            ("boldItalic", FontStyle::BoldItalic),
        ];
        for (tag, style) in style_nodes {
            let Some(node) = entry.child(tag) else {
                continue;
            };
            let Some(rid) = node.attr("r:id").or_else(|| node.attr("id")) else {
                continue;
            };
            let Some(target) = pres_rels.get(rid).and_then(|r| r.target.as_deref()) else {
                continue;
            };
            let Ok(Some(raw_bytes)) = entries.get_checked(target) else {
                report.items.push(ReportItem {
                    slide: 1,
                    kind: SkipKind::Media,
                    note: format!(
                        "Embedded font \"{family}\" ({}) could not be read",
                        style.as_str()
                    ),
                });
                continue;
            };
            let font_key = node.attr("fontKey");
            let Some(bytes) = decode_embedded_font_bytes(&raw_bytes, font_key, target) else {
                report.items.push(ReportItem {
                    slide: 1,
                    kind: SkipKind::Media,
                    note: format!(
                        "Embedded font \"{family}\" ({}) could not be read",
                        style.as_str()
                    ),
                });
                continue;
            };
            if faces
                .iter()
                .any(|f: &FontFace| f.family.eq_ignore_ascii_case(&family) && f.style == style)
            {
                continue;
            }
            let ext = if bytes.starts_with(b"OTTO") {
                "otf"
            } else {
                "ttf"
            };
            let slug = sanitize_font_slug(&family);
            let mut candidate = format!("fonts/{slug}-{}.{ext}", style.as_str());
            let mut n = 2usize;
            while used_paths.contains(&candidate.to_ascii_lowercase()) {
                candidate = format!("fonts/{slug}-{}-{n}.{ext}", style.as_str());
                n += 1;
            }
            used_paths.insert(candidate.to_ascii_lowercase());
            imported_media.push((candidate.clone(), bytes));
            faces.push(FontFace {
                weight: None,
                family: family.clone(),
                style,
                src: candidate,
                fallback: false,
            });
        }
    }
    faces
}

fn sanitize_font_slug(family: &str) -> String {
    let mut slug = String::new();
    for ch in family.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if (ch == ' ' || ch == '-' || ch == '_') && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let trimmed = slug.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "font".to_owned()
    } else {
        trimmed
    }
}

fn parse_guid_bytes(text: &str) -> Option<[u8; 16]> {
    let hex: Vec<u8> = text.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    if hex.len() < 32 {
        return None;
    }
    // Search for a 32-hex-digit GUID run (in case filename has extra chars).
    let start = hex.len().saturating_sub(32);
    let slice = &hex[start..start + 32];
    let mut out = [0u8; 16];
    for i in 0..16 {
        let pair = std::str::from_utf8(&slice[i * 2..i * 2 + 2]).ok()?;
        out[i] = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

fn xor_font_header(raw: &[u8], key: &[u8; 16], reversed: bool) -> Vec<u8> {
    let mut out = raw.to_vec();
    let limit = out.len().min(32);
    for (i, byte) in out.iter_mut().take(limit).enumerate() {
        let k = if reversed {
            key[15 - (i % 16)]
        } else {
            key[i % 16]
        };
        *byte ^= k;
    }
    out
}

fn decode_embedded_font_bytes(
    raw: &[u8],
    font_key: Option<&str>,
    target_path: &str,
) -> Option<Vec<u8>> {
    if coursecraft_media::font_info(raw).is_ok() {
        return Some(raw.to_vec());
    }
    let key = font_key
        .and_then(parse_guid_bytes)
        .or_else(|| parse_guid_bytes(target_path))?;
    let reversed = xor_font_header(raw, &key, true);
    if coursecraft_media::font_info(&reversed).is_ok() {
        return Some(reversed);
    }
    let forward = xor_font_header(raw, &key, false);
    if coursecraft_media::font_info(&forward).is_ok() {
        return Some(forward);
    }
    None
}

/// Fonts named by the presentation's theme parts (`a:majorFont` and
/// `a:minorFont`).
pub(crate) fn collect_theme_fonts(
    entries: &Entries<'_>,
    max_depth: usize,
) -> (HashSet<String>, Option<String>, Option<String>) {
    let mut fonts = HashSet::new();
    let mut major = None;
    let mut minor = None;
    let theme_paths =
        entries.names_matching(|path| path.starts_with("ppt/theme/") && path.ends_with(".xml"));
    for path in theme_paths {
        let Some(bytes) = entries.get(&path) else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let Ok(tree) = parse_xml_tree(text, &path, max_depth) else {
            continue;
        };
        for (scheme_name, slot) in [("majorFont", &mut major), ("minorFont", &mut minor)] {
            if let Some(scheme) = tree.find_descendant(scheme_name)
                && let Some(typeface) = scheme
                    .child("latin")
                    .and_then(|latin| latin.attr("typeface"))
                    .map(str::trim)
                    .filter(|name| !name.is_empty() && !name.starts_with('+'))
            {
                fonts.insert(typeface.to_string());
                if slot.is_none() {
                    *slot = Some(typeface.to_string());
                }
            }
        }
    }
    (fonts, major, minor)
}

/// Replace PowerPoint theme font tokens (`+mj-lt`, `+mn-lt`, and their East
/// Asian / complex-script variants) with the theme's actual Latin typeface.
pub(crate) fn resolve_theme_font_tokens(
    slides: &mut [Slide],
    major: Option<&str>,
    minor: Option<&str>,
) {
    let resolve_str = |font: &str| -> Option<String> {
        if !font.starts_with('+') {
            return None;
        }
        let lower = font.to_ascii_lowercase();
        let chosen = if lower.starts_with("+mj") {
            major
        } else if lower.starts_with("+mn") {
            minor
        } else {
            None
        };
        chosen.map(str::to_owned)
    };
    let resolve = |font: &mut Option<String>| {
        if let Some(token) = font.as_deref()
            && token.starts_with('+')
        {
            *font = resolve_str(token);
        }
    };
    let resolve_kind = |kind: &mut ObjectKind| match kind {
        ObjectKind::Text { style, runs, .. } => {
            if let Some(replacement) = resolve_str(&style.font) {
                style.font = replacement;
            } else if style.font.starts_with('+') {
                style.font = "Inter".to_string();
            }
            for run in runs {
                resolve(&mut run.font);
            }
        }
        ObjectKind::Shape {
            text: Some(text), ..
        }
        | ObjectKind::Path {
            path: Path {
                text: Some(text), ..
            },
        } => {
            if let Some(replacement) = resolve_str(&text.style.font) {
                text.style.font = replacement;
            } else if text.style.font.starts_with('+') {
                text.style.font = "Inter".to_string();
            }
            for run in &mut text.runs {
                resolve(&mut run.font);
            }
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &mut row.cells {
                    if let Some(replacement) = resolve_str(&cell.style.font) {
                        cell.style.font = replacement;
                    }
                    for run in &mut cell.runs {
                        resolve(&mut run.font);
                    }
                }
            }
        }
        _ => {}
    };
    for slide in slides {
        for object in &mut slide.objects {
            resolve_kind(&mut object.kind);
        }
        for layer in &mut slide.layers {
            for object in &mut layer.objects {
                resolve_kind(&mut object.kind);
            }
        }
    }
}

/// Fonts named by text runs on one imported slide.
pub(crate) fn collect_slide_fonts(slide: &Slide, fonts: &mut HashSet<String>) {
    let mut push_name = |font: &str| {
        if !font.trim().is_empty()
            && !font.eq_ignore_ascii_case("Inter")
            && !font.eq_ignore_ascii_case("Open Sans")
        {
            fonts.insert(font.trim().to_owned());
        }
    };
    let mut add_kind = |kind: &ObjectKind| match kind {
        ObjectKind::Text { runs, style, .. } => {
            push_name(&style.font);
            for run in runs {
                if let Some(font) = &run.font {
                    push_name(font);
                }
            }
        }
        ObjectKind::Shape {
            text: Some(text), ..
        }
        | ObjectKind::Path {
            path: Path {
                text: Some(text), ..
            },
        } => {
            push_name(&text.style.font);
            for run in &text.runs {
                if let Some(font) = &run.font {
                    push_name(font);
                }
            }
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &row.cells {
                    push_name(&cell.style.font);
                    for run in &cell.runs {
                        if let Some(font) = &run.font {
                            push_name(font);
                        }
                    }
                }
            }
        }
        _ => {}
    };
    for object in &slide.objects {
        add_kind(&object.kind);
    }
    for layer in &slide.layers {
        for object in &layer.objects {
            add_kind(&object.kind);
        }
    }
}

/// Package parts keyed by path, read lazily from the zip archive so unused
/// entries are never decompressed or buffered.
pub(crate) struct ZipEntries<'a> {
    archive: RefCell<zip::ZipArchive<std::io::Cursor<&'a [u8]>>>,
    names: HashSet<String>,
    cache: RefCell<HashMap<String, Arc<[u8]>>>,
    limits: Limits,
    total_bytes: Cell<u64>,
    error: RefCell<Option<PptxError>>,
}

impl<'a> ZipEntries<'a> {
    pub(crate) fn new(
        archive: zip::ZipArchive<std::io::Cursor<&'a [u8]>>,
        names: HashSet<String>,
        limits: Limits,
    ) -> Self {
        Self {
            archive: RefCell::new(archive),
            names,
            cache: RefCell::new(HashMap::new()),
            limits,
            total_bytes: Cell::new(0),
            error: RefCell::new(None),
        }
    }

    pub(crate) fn contains_key(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub(crate) fn names_matching(&self, mut pred: impl FnMut(&str) -> bool) -> Vec<String> {
        self.names
            .iter()
            .filter(|name| pred(name.as_str()))
            .cloned()
            .collect()
    }

    pub(crate) fn get_checked(&self, name: &str) -> Result<Option<Arc<[u8]>>, PptxError> {
        if let Some(cached) = self.cache.borrow().get(name) {
            return Ok(Some(Arc::clone(cached)));
        }
        if !self.names.contains(name) {
            return Ok(None);
        }
        let mut archive = self.archive.borrow_mut();
        let file = match archive.by_name(name) {
            Ok(file) => file,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        if file.size() > self.limits.max_entry_bytes {
            return Err(PptxError::EntryTooLarge(name.to_string()));
        }
        let mut entry_bytes = Vec::new();
        let read_limit = self.limits.max_entry_bytes.saturating_add(1);
        file.take(read_limit).read_to_end(&mut entry_bytes)?;
        if entry_bytes.len() as u64 > self.limits.max_entry_bytes {
            return Err(PptxError::EntryTooLarge(name.to_string()));
        }
        let total = self
            .total_bytes
            .get()
            .checked_add(entry_bytes.len() as u64)
            .ok_or(PptxError::TooLarge)?;
        if total > self.limits.max_total_bytes {
            return Err(PptxError::TooLarge);
        }
        self.total_bytes.set(total);
        let arc: Arc<[u8]> = Arc::from(entry_bytes);
        self.cache
            .borrow_mut()
            .insert(name.to_string(), Arc::clone(&arc));
        Ok(Some(arc))
    }

    pub(crate) fn get(&self, name: &str) -> Option<Arc<[u8]>> {
        match self.get_checked(name) {
            Ok(bytes) => bytes,
            Err(err) => {
                let mut slot = self.error.borrow_mut();
                if slot.is_none() {
                    *slot = Some(err);
                }
                None
            }
        }
    }

    pub(crate) fn take_error(&self) -> Option<PptxError> {
        self.error.borrow_mut().take()
    }
}

pub(crate) type Entries<'a> = ZipEntries<'a>;
