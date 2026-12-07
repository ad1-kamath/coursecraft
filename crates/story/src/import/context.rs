//! Import-wide state: the project's variables, slides and media library, and the media
//! files copied into the project as objects name them.

use std::collections::{HashMap, HashSet};

use craft_opc::Package;

use crate::hash::{md5_hex, sha256_hex};
use crate::model::{Item, parse_document};
use crate::{ImportReport, Limits, NoteKind, StoryError};

/// One media library entry (`story.xml › mediaLst`).
pub(crate) struct MediaDef {
    pub(crate) bytes: Option<u64>,
    pub(crate) hash: Option<String>,
}

/// A project variable.
pub(crate) struct Var {
    /// The CourseCraft name: a user variable's sanitised name, or the CourseCraft
    /// built-in a built-in maps to.
    pub(crate) name: Option<String>,
    /// The name as the source project spells it.
    pub(crate) source_name: String,
    pub(crate) kind: String,
    pub(crate) user: bool,
}

/// Import-wide state shared by every slide.
pub(crate) struct Ctx<'p> {
    pub(crate) pkg: &'p Package,
    pub(crate) limits: Limits,
    pub(crate) report: ImportReport,
    pub(crate) vars: HashMap<String, Var>,
    pub(crate) slides: HashMap<String, String>,
    /// Scene GUID → the id of its first slide.
    pub(crate) scene_first: HashMap<String, String>,
    /// Slide number → the first slide of the next scene that has slides, and whether
    /// that slide comes right after it in play order (it is its scene's last).
    pub(crate) next_scene: HashMap<usize, (String, bool)>,
    pub(crate) library: HashMap<String, MediaDef>,
    /// Content hash (MD5 or SHA-256 hex) → media part name. Built on first use.
    by_hash: Option<HashMap<String, String>>,
    by_size: HashMap<u64, Vec<String>>,
    /// Media part name → path under `media/` in the project.
    copied: HashMap<String, String>,
    used_names: HashSet<String>,
    pub(crate) media: Vec<(String, Vec<u8>)>,
    /// The player's own strings (`playerProps.xml` › `string@id`), by id.
    pub(crate) player_strings: HashMap<String, String>,
    /// Slide size in pixels.
    pub(crate) slide_size: (u32, u32),
}

impl<'p> Ctx<'p> {
    pub(crate) fn new(pkg: &'p Package, limits: Limits) -> Self {
        Self {
            pkg,
            limits,
            report: ImportReport::default(),
            vars: HashMap::new(),
            slides: HashMap::new(),
            scene_first: HashMap::new(),
            next_scene: HashMap::new(),
            library: HashMap::new(),
            by_hash: None,
            by_size: HashMap::new(),
            copied: HashMap::new(),
            used_names: HashSet::new(),
            media: Vec::new(),
            player_strings: player_strings(pkg),
            slide_size: (720, 540),
        }
    }

    /// The CourseCraft name of a variable usable in conditions and events.
    pub(crate) fn variable_name(&self, g: &str) -> Option<String> {
        self.vars.get(g).and_then(|v| v.name.clone())
    }

    /// The name of an author-made variable (built-ins are read-only).
    pub(crate) fn user_variable_name(&self, g: &str) -> Option<String> {
        self.vars
            .get(g)
            .filter(|v| v.user)
            .and_then(|v| v.name.clone())
    }

    /// `bool`, `num` or `text`.
    pub(crate) fn variable_kind(&self, g: &str) -> Option<&str> {
        self.vars.get(g).map(|v| v.kind.as_str())
    }

    /// A variable named in the source by its display name instead of its GUID.
    pub(crate) fn variable_by_name(&self, source_name: &str) -> Option<String> {
        self.vars
            .values()
            .find(|v| v.source_name == source_name)
            .and_then(|v| v.name.clone())
    }

    pub(crate) fn slide_id(&self, g: &str) -> Option<String> {
        self.slides.get(g).cloned()
    }

    fn hash_index(&mut self) -> &HashMap<String, String> {
        let pkg = self.pkg;
        let by_size = &mut self.by_size;
        self.by_hash.get_or_insert_with(|| {
            let mut map = HashMap::new();
            for name in pkg.names() {
                if !name.to_ascii_lowercase().starts_with("story/media/") {
                    continue;
                }
                let Some(bytes) = pkg.get(name) else { continue };
                map.insert(md5_hex(bytes), name.to_string());
                map.insert(sha256_hex(bytes), name.to_string());
                by_size
                    .entry(bytes.len() as u64)
                    .or_default()
                    .push(name.to_string());
            }
            map
        })
    }

    /// The project path of the file an object's `assetG` names, copying it into the
    /// project on first use. `None` (with a note) when it cannot be found or used.
    pub(crate) fn media_for(
        &mut self,
        asset: Option<&str>,
        slide: usize,
        what: &str,
    ) -> Option<String> {
        let Some(def) = asset.and_then(|g| self.library.get(g)) else {
            self.report.note(
                Some(slide),
                NoteKind::Media,
                format!("{what} without a media entry"),
            );
            return None;
        };
        let hash = def.hash.clone();
        let size = def.bytes;
        let found = hash.and_then(|h| self.hash_index().get(&h).cloned());
        let part = found.or_else(|| {
            self.hash_index();
            size.and_then(|s| self.by_size.get(&s))
                .filter(|parts| parts.len() == 1)
                .and_then(|parts| parts.first().cloned())
        });
        let Some(part) = part else {
            self.report.note(
                Some(slide),
                NoteKind::Media,
                format!("{what} file not found"),
            );
            return None;
        };
        if let Some(path) = self.copied.get(&part) {
            return Some(path.clone());
        }
        let bytes = self.pkg.get(&part)?;
        if coursecraft_media::is_metafile(bytes) {
            return self.metafile_media(part, slide, what);
        }
        let bytes = bytes.to_vec();
        let sniffed = sniff(&bytes)
            .or_else(|| (what == "captions" && looks_like_srt(&bytes)).then_some("srt"));
        let (bytes, sniffed) = if sniffed == Some("srt") {
            match srt_to_vtt(&bytes) {
                Some(vtt) => (vtt, Some("vtt")),
                None => {
                    self.report.note(
                        Some(slide),
                        NoteKind::Media,
                        format!("{what} file has no readable cue"),
                    );
                    return None;
                }
            }
        } else {
            (bytes, sniffed)
        };
        let Some(ext) = sniffed else {
            self.report.note(
                Some(slide),
                NoteKind::Media,
                format!("{what} in an unsupported format"),
            );
            return None;
        };
        if what == "captions" && ext != "vtt" {
            self.report.note(
                Some(slide),
                NoteKind::Media,
                "captions entry is not a caption file".to_string(),
            );
            return None;
        }
        let path = self.unique_name(&part, ext);
        self.copied.insert(part, path.clone());
        self.media.push((path.clone(), bytes));
        Some(path)
    }

    /// The upright pixel size of a picture already copied into the project at `src`,
    /// from its header (the bytes as stored in the source, before any shrinking).
    pub(crate) fn picture_size(&self, src: &str) -> Option<(u32, u32)> {
        self.media
            .iter()
            .find(|(path, _)| path == src)
            .and_then(|(_, bytes)| coursecraft_media::picture_size(bytes))
    }

    /// EMF or WMF clip art, stored as an SVG that keeps its vectors.
    fn metafile_media(&mut self, part: String, slide: usize, what: &str) -> Option<String> {
        let bytes = self.pkg.get(&part)?;
        let converted =
            match coursecraft_media::metafile_to_svg(bytes, &coursecraft_media::BundledFonts) {
                Ok(c) => c,
                Err(e) => {
                    self.report.note(
                        Some(slide),
                        NoteKind::Media,
                        format!("{what} (EMF/WMF) could not be converted: {e}"),
                    );
                    return None;
                }
            };
        let mut lost = Vec::new();
        if converted.skipped_records > 0 {
            lost.push("records the reader does not play");
        }
        if converted.missing_glyphs > 0 {
            lost.push("characters no font draws");
        }
        if !lost.is_empty() {
            self.report.note(
                Some(slide),
                NoteKind::Media,
                format!("{what} (EMF/WMF) imported without {}", lost.join(" and ")),
            );
        }
        let path = self.unique_name(&part, "svg");
        self.copied.insert(part, path.clone());
        self.media.push((path.clone(), converted.svg));
        Some(path)
    }

    fn unique_name(&mut self, part: &str, ext: &str) -> String {
        let stem: String = part
            .rsplit('/')
            .next()
            .unwrap_or("media")
            .split('.')
            .next()
            .unwrap_or("media")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(60)
            .collect();
        let stem = if stem.is_empty() {
            "media".to_string()
        } else {
            stem
        };
        let mut name = format!("{stem}.{ext}");
        let mut n = 1u32;
        while !self.used_names.insert(name.clone()) {
            n = n.saturating_add(1);
            name = format!("{stem}-{n}.{ext}");
        }
        name
    }
}

/// File type from magic bytes; the stored extension is often wrong.
fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if b.starts_with(b"GIF8") {
        Some("gif")
    } else if b.get(8..12) == Some(b"WEBP") && b.starts_with(b"RIFF") {
        Some("webp")
    } else if b.starts_with(b"ID3")
        || b.starts_with(&[0xff, 0xfb])
        || b.starts_with(&[0xff, 0xf3])
        || b.starts_with(&[0xff, 0xf2])
    {
        Some("mp3")
    } else if b.get(4..8) == Some(b"ftyp") {
        Some("mp4")
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WAVE") {
        Some("wav")
    } else if b.starts_with(b"WEBVTT") || b.starts_with(b"\xef\xbb\xbfWEBVTT") {
        Some("vtt")
    } else if is_svg(b) {
        Some("svg")
    } else {
        None
    }
}

/// SubRip text: a timing line with `-->` in the first kilobyte.
fn looks_like_srt(b: &[u8]) -> bool {
    let head = b.get(..b.len().min(1024)).unwrap_or_default();
    String::from_utf8_lossy(head)
        .lines()
        .any(|l| l.contains("-->") && l.contains(':'))
}

/// An SRT file as WebVTT bytes; `None` when it holds no cue.
fn srt_to_vtt(b: &[u8]) -> Option<Vec<u8>> {
    let mut cues = coursecraft_media::parse_srt(b).ok()?;
    coursecraft_media::tidy_cues(&mut cues, None);
    (!cues.is_empty()).then(|| coursecraft_media::to_webvtt(&cues).into_bytes())
}

/// An SVG document: XML text whose first kilobyte opens an `<svg` element.
fn is_svg(b: &[u8]) -> bool {
    let head = b.get(..b.len().min(1024)).unwrap_or_default();
    let head = head.strip_prefix(b"\xef\xbb\xbf").unwrap_or(head);
    let start = head
        .iter()
        .position(|c| !c.is_ascii_whitespace())
        .unwrap_or(0);
    let head = head.get(start..).unwrap_or_default();
    (head.starts_with(b"<?xml") || head.starts_with(b"<svg") || head.starts_with(b"<!--"))
        && head.windows(4).any(|w| w == b"<svg")
}

/// A part the import needs, read into the model; `None` when the package lacks it.
pub(crate) fn xml_part(pkg: &Package, part: &str) -> Result<Option<Item>, StoryError> {
    match pkg.get(part) {
        None => Ok(None),
        Some(bytes) => parse_document(bytes)
            .map(Some)
            .map_err(|message| StoryError::Xml {
                part: part.to_string(),
                message,
            }),
    }
}

/// The player's strings, translated to the course language, by `id`. Empty when
/// the part is missing.
fn player_strings(pkg: &Package) -> HashMap<String, String> {
    let Some(props) = soft_part(pkg, "story/playerProps.xml") else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    let mut stack: Vec<(&Item, usize)> = vec![(&props, 0)];
    while let Some((el, depth)) = stack.pop() {
        if out.len() >= 2_000 {
            break;
        }
        if el.local() == "string"
            && let Some(id) = el.attr("id")
        {
            let text: String = el.text().chars().take(500).collect();
            out.insert(id.to_string(), text);
            continue;
        }
        if depth < 8 {
            stack.extend(el.elements().map(|c| (c, depth + 1)));
        }
    }
    out
}

/// An optional part: unreadable is the same as absent.
pub(crate) fn soft_part(pkg: &Package, part: &str) -> Option<Item> {
    pkg.get(part).and_then(|b| parse_document(b).ok())
}

#[cfg(test)]
mod sniff_tests {
    use super::sniff;

    #[test]
    fn svg_pictures_are_recognised() {
        assert_eq!(
            sniff(b"<?xml version=\"1.0\"?>\n<svg viewBox=\"0 0 1 1\"/>"),
            Some("svg")
        );
        assert_eq!(sniff(b"\xef\xbb\xbf  <svg/>"), Some("svg"));
        assert_eq!(sniff(b"<?xml version=\"1.0\"?><html/>"), None);
    }
}
