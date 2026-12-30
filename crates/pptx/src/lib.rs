//! CourseCraft PowerPoint import (L3).
//!
//! Reads a `.pptx` file's bytes and builds a [`coursecraft_course::Course`]
//! plus the media it references. The file is hostile input: entry counts,
//! sizes, paths, shapes per slide, and XML depth are bounded. No filesystem
//! access; the app passes the bytes in.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use std::collections::{BTreeMap, HashMap, HashSet};

use coursecraft_course::{Course, Object, SCHEMA_VERSION, Scene, Slide};

#[doc(hidden)]
pub use zip;

mod archive;
mod charts;
mod docx;
mod master_chain;
mod master_layout;
mod pictures;
mod shapes;
mod tables_charts;
mod text;
mod theme;
mod timing;
mod xml_tree;

pub use archive::{is_safe_relative_path, resolve_target};
pub use docx::{DocxError, MAX_DOCX_BYTES, MAX_DOCX_ENTRIES, MAX_DOCX_XML_DEPTH, docx_to_text};

pub(crate) use master_layout::SlideLayout;
#[cfg(test)]
pub(crate) use shapes::map_adjust;
#[cfg(test)]
pub(crate) use xml_tree::local_name;
pub(crate) use xml_tree::{XmlNode, parse_xml_tree};

use archive::{
    Entries, Relationship, ZipEntries, collect_slide_fonts, collect_theme_fonts,
    import_embedded_fonts, parse_relationships, resolve_theme_font_tokens,
};
use master_layout::{
    GroupTransform, PlaceholderResolver, extract_slide_background, process_group_children,
    slide_layout_from_presentation,
};
use shapes::{PendingConnector, resolve_connector_glues};
use tables_charts::{TableStyleSet, parse_table_styles};
use text::{
    collect_run_languages, drop_links_to_unimported_slides, extract_notes_body,
    most_common_language,
};
use theme::ThemePalette;

#[cfg(test)]
mod bughunt_m26_a13_pptx;
#[cfg(test)]
mod chart_tests;
#[cfg(test)]
mod m100_52_theme_slots_tests;
#[cfg(test)]
mod m104_s7_tests;
#[cfg(test)]
mod m112_s8_chart_tests;
#[cfg(test)]
mod m26_fidelity_tests;
#[cfg(test)]
mod m27_anim_tests;
#[cfg(test)]
mod m27_table_tests;
#[cfg(test)]
mod m39_t_tests;
#[cfg(test)]
mod m83a4_picture_tests;
#[cfg(test)]
mod m83b_bullet_tests;
#[cfg(test)]
mod m88_layout_tests;
#[cfg(test)]
mod tests;

/// Maximum number of archive entries allowed when opening a presentation.
pub const MAX_ENTRIES: usize = 10_000;

/// Maximum uncompressed bytes across all entries in an archive (512 MiB).
pub const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

/// Maximum uncompressed bytes permitted for a single entry (256 MiB).
pub const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;

/// Maximum slides allowed in a presentation.
pub const MAX_SLIDES: usize = 500;

/// Maximum XML element nesting depth.
pub const MAX_XML_DEPTH: usize = 64;

/// Maximum shapes permitted per slide.
pub const MAX_SHAPES_PER_SLIDE: usize = 2000;

/// Resource limits applied when reading a `.pptx` archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum number of entries in the archive.
    pub max_entries: usize,
    /// Maximum total uncompressed bytes across all entries.
    pub max_total_bytes: u64,
    /// Maximum uncompressed bytes permitted for any single entry.
    pub max_entry_bytes: u64,
    /// Maximum number of slides allowed.
    pub max_slides: usize,
    /// Maximum XML element nesting depth.
    pub max_xml_depth: usize,
    /// Maximum shapes allowed on any individual slide.
    pub max_shapes_per_slide: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
            max_total_bytes: MAX_TOTAL_BYTES,
            max_entry_bytes: MAX_ENTRY_BYTES,
            max_slides: MAX_SLIDES,
            max_xml_depth: MAX_XML_DEPTH,
            max_shapes_per_slide: MAX_SHAPES_PER_SLIDE,
        }
    }
}

/// Categorises skipped PPTX elements and notes for reporting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkipKind {
    /// Charts (`graphicFrame` with chart) that could not be read or have no counterpart.
    Chart,
    /// SmartArt diagrams (`dgm`).
    SmartArt,
    /// Tables (`a:tbl`).
    Table,
    /// Media elements (`p:pic` with video or audio).
    Media,
    /// OLE objects.
    OleObject,
    /// Animations or timing tracks (`p:timing`).
    Animation,
    /// Slide transitions (`p:transition`).
    Transition,
    /// Gradient, pattern, or picture shape fills.
    UnsupportedFill,
    /// Connectors or lines (`p:cxnSp`).
    Connector,
    /// Custom shape geometry (`a:custGeom`).
    CustomGeometry,
    /// Placeholders without text.
    EmptyPlaceholder,
    /// Slides hidden by the author (`show="0"`).
    HiddenSlide,
    /// Image parts that could not be decoded.
    UndecodablePicture,
    /// EMF or WMF clip art imported as SVG with part of it left out
    /// (records the reader does not play, or characters no font draws).
    MetafilePart,
    /// Package-escaping or external relationship targets.
    ExternalTarget,
    /// Invalid, huge, or non-numeric EMU values, or a negative size.
    InvalidGeometry,
    /// Rotation or flip attributes on shapes or groups.
    RotationOrFlip,
    /// Adjustment handles (`a:avLst`) ignored on preset geometry.
    ShapeAdjustment,
    /// Scheme colors mapped to default light grey.
    SchemeColor,
    /// A bullet in a symbol font that has no Unicode mapping, drawn as a plain bullet.
    BulletSymbol,
    /// 3D picture effects (scene3d, sp3d) left out.
    Picture3dEffect,
    /// Text whose columns run in an order the course does not have.
    TextDirection,
    /// Charts imported without part of their look or data (stacking, 3-D, combined types).
    SimplifiedChart,
}

impl std::fmt::Display for SkipKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TextDirection => write!(f, "Text direction"),
            Self::Chart => write!(f, "Chart"),
            Self::SmartArt => write!(f, "SmartArt"),
            Self::Table => write!(f, "Table"),
            Self::Media => write!(f, "Audio/video media"),
            Self::OleObject => write!(f, "OLE object"),
            Self::Animation => write!(f, "Animation"),
            Self::Transition => write!(f, "Slide transition"),
            Self::UnsupportedFill => write!(f, "Unsupported fill"),
            Self::Connector => write!(f, "Connector/line"),
            Self::CustomGeometry => write!(f, "Custom geometry"),
            Self::EmptyPlaceholder => write!(f, "Empty placeholder"),
            Self::HiddenSlide => write!(f, "Hidden slide"),
            Self::UndecodablePicture => write!(f, "Undecodable picture"),
            Self::MetafilePart => write!(f, "Partly read clip art"),
            Self::ExternalTarget => write!(f, "External target"),
            Self::InvalidGeometry => write!(f, "Invalid geometry"),
            Self::RotationOrFlip => write!(f, "Rotation/flip"),
            Self::ShapeAdjustment => write!(f, "Shape adjustment"),
            Self::SchemeColor => write!(f, "Scheme colour"),
            Self::BulletSymbol => write!(f, "Bullet symbol"),
            Self::Picture3dEffect => write!(f, "3D picture effect"),
            Self::SimplifiedChart => write!(f, "Simplified chart"),
        }
    }
}

/// A single report entry describing a skipped or transformed element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportItem {
    /// 1-based slide number where the item occurred.
    pub slide: usize,
    /// Category of the skipped item.
    pub kind: SkipKind,
    /// Human-readable explanation.
    pub note: String,
}

/// Diagnostic report collected during presentation import.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    /// Number of slides imported.
    pub slides: usize,
    /// List of skipped or transformed items.
    pub items: Vec<ReportItem>,
    /// Deck fonts that are neither Inter nor a font in the imported course,
    /// sorted and de-duplicated. Adding them keeps the deck's look.
    pub missing_fonts: Vec<String>,
    /// Open-licence fonts added after the import (`apply_open_fonts`); `None` until then.
    pub open_fonts: Option<coursecraft_open_fonts::FontsAdded>,
}

impl ImportReport {
    /// Formats a concise summary string for UI dialogs:
    /// e.g. `"Imported 12 slides. Skipped: 2 charts on slides 3, 5; …"`.
    #[must_use]
    pub fn summary_window_text(&self) -> String {
        let fonts = self.missing_fonts_sentence();
        if self.items.is_empty() {
            let plural = if self.slides == 1 { "slide" } else { "slides" };
            return format!("Imported {} {plural}.{fonts}", self.slides);
        }

        let mut by_kind: BTreeMap<SkipKind, Vec<usize>> = BTreeMap::new();
        for item in &self.items {
            by_kind.entry(item.kind).or_default().push(item.slide);
        }

        let mut parts = Vec::new();
        for (kind, mut slides) in by_kind {
            slides.sort_unstable();
            slides.dedup();
            let count = slides.len();
            let plural_kind = match kind {
                SkipKind::Chart => {
                    if count == 1 {
                        "chart"
                    } else {
                        "charts"
                    }
                }
                SkipKind::SmartArt => "SmartArt",
                SkipKind::TextDirection => "text direction",
                SkipKind::Table => {
                    if count == 1 {
                        "table"
                    } else {
                        "tables"
                    }
                }
                SkipKind::Media => "media",
                SkipKind::OleObject => {
                    if count == 1 {
                        "OLE object"
                    } else {
                        "OLE objects"
                    }
                }
                SkipKind::Animation => {
                    if count == 1 {
                        "animation"
                    } else {
                        "animations"
                    }
                }
                SkipKind::Transition => {
                    if count == 1 {
                        "transition"
                    } else {
                        "transitions"
                    }
                }
                SkipKind::UnsupportedFill => {
                    if count == 1 {
                        "unsupported fill"
                    } else {
                        "unsupported fills"
                    }
                }
                SkipKind::Connector => {
                    if count == 1 {
                        "connector"
                    } else {
                        "connectors"
                    }
                }
                SkipKind::CustomGeometry => "custom geometry",
                SkipKind::EmptyPlaceholder => {
                    if count == 1 {
                        "empty placeholder"
                    } else {
                        "empty placeholders"
                    }
                }
                SkipKind::HiddenSlide => {
                    if count == 1 {
                        "hidden slide"
                    } else {
                        "hidden slides"
                    }
                }
                SkipKind::UndecodablePicture => {
                    if count == 1 {
                        "undecodable picture"
                    } else {
                        "undecodable pictures"
                    }
                }
                SkipKind::MetafilePart => "partly read clip art",
                SkipKind::ExternalTarget => {
                    if count == 1 {
                        "external target"
                    } else {
                        "external targets"
                    }
                }
                SkipKind::InvalidGeometry => "invalid geometry",
                SkipKind::RotationOrFlip => "rotation/flip",
                SkipKind::ShapeAdjustment => "shape adjustment",
                SkipKind::SchemeColor => {
                    if count == 1 {
                        "scheme colour"
                    } else {
                        "scheme colours"
                    }
                }
                SkipKind::BulletSymbol => "bullet symbol replaced",
                SkipKind::Picture3dEffect => {
                    if count == 1 {
                        "3D picture effect"
                    } else {
                        "3D picture effects"
                    }
                }
                SkipKind::SimplifiedChart => {
                    if count == 1 {
                        "simplified chart"
                    } else {
                        "simplified charts"
                    }
                }
            };
            let slide_list: Vec<String> = slides.into_iter().map(|s| s.to_string()).collect();
            let slide_word = if count == 1 { "slide" } else { "slides" };
            parts.push(format!(
                "{count} {plural_kind} on {slide_word} {}",
                slide_list.join(", ")
            ));
        }

        let plural = if self.slides == 1 { "slide" } else { "slides" };
        format!(
            "Imported {} {plural}. Skipped: {}.{fonts}",
            self.slides,
            parts.join("; ")
        )
    }

    fn missing_fonts_sentence(&self) -> String {
        let mut out = String::new();
        if let Some(added) = &self.open_fonts {
            // Fonts with no stand-in are named by the sentence below.
            let lines = coursecraft_open_fonts::FontsAdded {
                without: Vec::new(),
                ..added.clone()
            }
            .summary_text();
            if !lines.is_empty() {
                out.push('\n');
                out.push_str(&lines);
            }
        }
        if !self.missing_fonts.is_empty() {
            out.push_str(&format!(
                "\nAdd these fonts to keep the look: {} (shown as Inter).",
                self.missing_fonts.join(", ")
            ));
        }
        out
    }

    /// Record the open-licence fonts added after the import
    /// (`coursecraft_open_fonts::attach`): families that were added, under their own name
    /// or as a stand-in, leave `missing_fonts` (as do their weight names, `Arial Black`
    /// once `Arial` is added), and the summary lists them.
    pub fn apply_open_fonts(&mut self, added: &coursecraft_open_fonts::FontsAdded) {
        let is_added = |font: &str| {
            added.same.iter().any(|n| n.eq_ignore_ascii_case(font))
                || added
                    .stand_ins
                    .iter()
                    .any(|s| s.family.eq_ignore_ascii_case(font))
        };
        // `Arial Black` draws from the `Arial` faces at 900.
        self.missing_fonts.retain(|font| {
            !is_added(font)
                && !coursecraft_course::split_font_weight(font)
                    .is_some_and(|(base, _)| is_added(base.trim()))
        });
        self.open_fonts = Some(added.clone());
    }

    /// Remove any font family from `missing_fonts` that is installed on the
    /// user's computer (used by desktop/CLI shells after `import_pptx`).
    pub fn filter_installed_fonts(&mut self, is_installed: impl Fn(&str) -> bool) {
        self.missing_fonts.retain(|font| !is_installed(font));
    }
}

/// The result of a successful PowerPoint import.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    /// Validated CourseCraft course document.
    pub course: Course,
    /// Associated media assets stored as `(relative_path, bytes)`.
    pub media: Vec<(String, Vec<u8>)>,
    /// Summary report of imported slides and skipped items.
    pub report: ImportReport,
}

/// Errors produced during PowerPoint import.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PptxError {
    /// The input is not a valid zip archive.
    #[error("not a zip archive: {0}")]
    NotAZip(String),
    /// Archive is missing the mandatory `ppt/presentation.xml` part.
    #[error("missing ppt/presentation.xml")]
    MissingPresentationXml,
    /// Uncompressed archive size exceeds the configured maximum.
    #[error("archive too large")]
    TooLarge,
    /// Archive contains more entries than permitted.
    #[error("too many entries")]
    TooManyEntries,
    /// An entry exceeds the permitted uncompressed size limit.
    #[error("entry too large: {0}")]
    EntryTooLarge(String),
    /// XML element nesting exceeds the depth limit.
    #[error("xml depth exceeded in {0}")]
    XmlDepthExceeded(String),
    /// Malformed XML encountered in a presentation part.
    #[error("malformed XML in {part}: {message}")]
    MalformedXml {
        /// Name of the part containing the invalid XML.
        part: String,
        /// Underlying error description.
        message: String,
    },
    /// The presentation defines no slides.
    #[error("presentation contains no slides")]
    NoSlides,
    /// Number of slides exceeds the configured limit.
    #[error("too many slides: {0}")]
    TooManySlides(usize),
    /// Number of shapes on a slide exceeds the configured limit.
    #[error("too many shapes on slide")]
    TooManyShapes,
    /// An archive entry has an unsafe relative path.
    #[error("unsafe path: {0}")]
    UnsafePath(String),
    /// Archive contains duplicate file names.
    #[error("duplicate entry: {0}")]
    DuplicateEntry(String),
    /// Resulting course failed validation.
    #[error("course validation failed: {0}")]
    Validation(String),
}

impl From<zip::result::ZipError> for PptxError {
    fn from(err: zip::result::ZipError) -> Self {
        PptxError::NotAZip(err.to_string())
    }
}

impl From<std::io::Error> for PptxError {
    fn from(err: std::io::Error) -> Self {
        PptxError::NotAZip(err.to_string())
    }
}

/// Slide import tracker collecting objects and per-slide deduplicated skip reports.
pub(crate) struct SlideTracker {
    pub(crate) slide_idx: usize,
    seen_skips: HashSet<SkipKind>,
    pub(crate) items: Vec<ReportItem>,
    pub(crate) text_count: usize,
    pub(crate) shape_count: usize,
    pub(crate) path_count: usize,
    pub(crate) image_count: usize,
    pub(crate) table_count: usize,
    pub(crate) chart_count: usize,
    /// DrawingML shape id (`cNvPr/@id`) to imported object ids (may be multiple for
    /// multi-subpath custom geometry or flattened `grpSp` groups).
    pub(crate) pptx_ids: HashMap<String, Vec<String>>,
    /// DrawingML group shape id (`grpSp/nvGrpSpPr/cNvPr/@id`) to CourseCraft `group` id.
    pub(crate) pptx_group_ids: HashMap<String, String>,
    pub(crate) pending_connectors: Vec<PendingConnector>,
}

impl SlideTracker {
    pub(crate) fn new(slide_idx: usize) -> Self {
        Self {
            slide_idx,
            seen_skips: HashSet::new(),
            items: Vec::new(),
            text_count: 0,
            shape_count: 0,
            path_count: 0,
            image_count: 0,
            table_count: 0,
            chart_count: 0,
            pptx_ids: HashMap::new(),
            pptx_group_ids: HashMap::new(),
            pending_connectors: Vec::new(),
        }
    }

    pub(crate) fn report_skip(&mut self, kind: SkipKind, note: impl Into<String>) {
        if self.seen_skips.insert(kind) {
            self.items.push(ReportItem {
                slide: self.slide_idx,
                kind,
                note: note.into(),
            });
        }
    }

    /// Report one chart. Each chart gets its own line, as each may lose something else.
    pub(crate) fn report_chart(&mut self, kind: SkipKind, note: impl Into<String>) {
        self.seen_skips.insert(kind);
        self.items.push(ReportItem {
            slide: self.slide_idx,
            kind,
            note: note.into(),
        });
    }

    pub(crate) fn report_animation(&mut self, note: impl Into<String>) {
        self.seen_skips.insert(SkipKind::Animation);
        self.items.push(ReportItem {
            slide: self.slide_idx,
            kind: SkipKind::Animation,
            note: note.into(),
        });
    }
}

/// Context passed through slide content extraction.
pub(crate) struct SlideContext<'a, 'z> {
    pub(crate) layout: &'a SlideLayout,
    pub(crate) slide_rels: &'a HashMap<String, Relationship>,
    pub(crate) entries: &'a Entries<'z>,
    pub(crate) objects: &'a mut Vec<Object>,
    pub(crate) slide_title: &'a mut Option<String>,
    pub(crate) imported_media: &'a mut Vec<(String, Vec<u8>)>,
    pub(crate) existing_media_names: &'a mut HashSet<String>,
    pub(crate) media_by_archive_path: &'a mut HashMap<String, String>,
    pub(crate) tracker: &'a mut SlideTracker,
    pub(crate) limits: &'a Limits,
    pub(crate) resolver: &'a mut PlaceholderResolver,
    pub(crate) layout_path: Option<String>,
    pub(crate) slide_parts: &'a HashMap<String, String>,
    pub(crate) theme: &'a ThemePalette,
    pub(crate) table_styles: &'a TableStyleSet,
}

/// Import a presentation from raw `.pptx` bytes using default limits.
///
/// # Errors
/// Returns [`PptxError`] if the archive is invalid, limits are exceeded, or XML is malformed.
pub fn import_pptx(bytes: &[u8], title: &str) -> Result<Imported, PptxError> {
    import_pptx_with_limits(bytes, title, Limits::default())
}

/// Import a presentation with caller-specified resource limits.
///
/// # Errors
/// Returns [`PptxError`] if the archive violates limits or is malformed.
pub fn import_pptx_with_limits(
    bytes: &[u8],
    title: &str,
    limits: Limits,
) -> Result<Imported, PptxError> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;

    if archive.len() > limits.max_entries {
        return Err(PptxError::TooManyEntries);
    }

    if archive.has_duplicate_names() {
        return Err(PptxError::DuplicateEntry(
            "duplicate central directory entry".to_string(),
        ));
    }

    let mut names: HashSet<String> = HashSet::new();
    for i in 0..archive.len() {
        let file = archive.by_index(i)?;
        let name = file.name()?.to_string();

        if !names.insert(name.clone()) {
            return Err(PptxError::DuplicateEntry(name));
        }

        if let Some(dir_path) = name.strip_suffix('/') {
            if !is_safe_relative_path(dir_path) {
                return Err(PptxError::UnsafePath(name));
            }
            continue;
        }

        if !is_safe_relative_path(&name) {
            return Err(PptxError::UnsafePath(name));
        }
    }

    let entries = ZipEntries::new(archive, names, limits);

    let pres_xml_bytes = entries
        .get_checked("ppt/presentation.xml")?
        .ok_or(PptxError::MissingPresentationXml)?;
    let pres_xml_str =
        std::str::from_utf8(&pres_xml_bytes).map_err(|e| PptxError::MalformedXml {
            part: "ppt/presentation.xml".to_string(),
            message: e.to_string(),
        })?;

    let pres_rels = if let Some(rels_bytes) =
        entries.get_checked("ppt/_rels/presentation.xml.rels")?
    {
        let rels_str = std::str::from_utf8(&rels_bytes).map_err(|e| PptxError::MalformedXml {
            part: "ppt/_rels/presentation.xml.rels".to_string(),
            message: e.to_string(),
        })?;
        parse_relationships(
            rels_str,
            "ppt/_rels/presentation.xml.rels",
            "ppt",
            limits.max_xml_depth,
        )?
    } else {
        HashMap::new()
    };

    let pres_tree = parse_xml_tree(pres_xml_str, "ppt/presentation.xml", limits.max_xml_depth)?;

    let layout = slide_layout_from_presentation(&pres_tree);

    // Read slide order from <p:sldIdLst>
    struct SlideRef {
        part_path: String,
        is_hidden: bool,
    }

    let mut slide_refs: Vec<SlideRef> = Vec::new();
    if let Some(sld_id_lst) = pres_tree.find_descendant("sldIdLst") {
        for sld_id in sld_id_lst.children_named("sldId") {
            let Some(rid) = sld_id.attr("r:id").or_else(|| sld_id.attr("id")) else {
                continue;
            };
            let is_hidden = sld_id
                .attr("show")
                .is_some_and(|s| s == "0" || s == "false");
            if let Some(rel) = pres_rels.get(rid)
                && let Some(ref target) = rel.target
            {
                slide_refs.push(SlideRef {
                    part_path: target.clone(),
                    is_hidden,
                });
            }
        }
    }

    if slide_refs.is_empty() {
        return Err(PptxError::NoSlides);
    }

    if slide_refs.len() > limits.max_slides {
        return Err(PptxError::TooManySlides(slide_refs.len()));
    }

    let mut report = ImportReport::default();

    let mut imported_slides: Vec<Slide> = Vec::new();
    let mut imported_media: Vec<(String, Vec<u8>)> = Vec::new();
    let mut existing_media_names: HashSet<String> = HashSet::new();
    let mut media_by_archive_path: HashMap<String, String> = HashMap::new();

    // Slide part path -> the slide id this import gives it, for slide-jump links.
    let slide_parts: HashMap<String, String> = slide_refs
        .iter()
        .enumerate()
        .filter(|(_, slide)| !slide.is_hidden)
        .map(|(index, slide)| {
            (
                slide.part_path.clone(),
                format!("slide{}", index.saturating_add(1)),
            )
        })
        .collect();

    let mut language_counts: HashMap<String, usize> = HashMap::new();
    let mut resolver = PlaceholderResolver::new(limits.max_xml_depth);
    let mut chain = master_chain::MasterChain::default();
    let mut imported_theme_palette: Option<ThemePalette> = None;

    for (slide_num, sld_ref) in slide_refs.into_iter().enumerate() {
        let slide_idx = slide_num.saturating_add(1);
        let mut tracker = SlideTracker::new(slide_idx);

        if sld_ref.is_hidden {
            tracker.report_skip(SkipKind::HiddenSlide, "Hidden slide skipped");
            report.items.extend(tracker.items);
            continue;
        }

        let Some(slide_xml_bytes) = entries.get_checked(&sld_ref.part_path)? else {
            tracker.report_skip(
                SkipKind::ExternalTarget,
                format!("Missing slide part {}", sld_ref.part_path),
            );
            report.items.extend(tracker.items);
            continue;
        };

        let slide_xml_str =
            std::str::from_utf8(&slide_xml_bytes).map_err(|e| PptxError::MalformedXml {
                part: sld_ref.part_path.clone(),
                message: e.to_string(),
            })?;

        let slide_tree = parse_xml_tree(slide_xml_str, &sld_ref.part_path, limits.max_xml_depth)?;
        collect_run_languages(&slide_tree, &mut language_counts);

        if slide_tree
            .attr("show")
            .is_some_and(|s| s == "0" || s == "false")
        {
            tracker.report_skip(SkipKind::HiddenSlide, "Hidden slide skipped");
            report.items.extend(tracker.items);
            continue;
        }

        // Slide rels
        let slide_folder = std::path::Path::new(&sld_ref.part_path)
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("ppt/slides");
        let slide_file_name = std::path::Path::new(&sld_ref.part_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("slide1.xml");
        let rels_path = format!("{slide_folder}/_rels/{slide_file_name}.rels");

        let slide_rels = if let Some(rels_bytes) = entries.get_checked(&rels_path)? {
            let rels_str =
                std::str::from_utf8(&rels_bytes).map_err(|e| PptxError::MalformedXml {
                    part: rels_path.clone(),
                    message: e.to_string(),
                })?;
            parse_relationships(rels_str, &rels_path, slide_folder, limits.max_xml_depth)?
        } else {
            HashMap::new()
        };

        // Check for slide transition
        if slide_tree.find_descendant("transition").is_some() {
            tracker.report_skip(SkipKind::Transition, "Slide transition skipped");
        }

        // Extract slide notes if present
        let mut slide_notes = String::new();
        for rel in slide_rels.values() {
            if let Some(ref target) = rel.target
                && target.contains("notesSlide")
                && let Some(notes_bytes) = entries.get(target)
                && let Ok(notes_str) = std::str::from_utf8(&notes_bytes)
                && let Ok(notes_tree) = parse_xml_tree(notes_str, target, limits.max_xml_depth)
                && let Some(notes_text) = extract_notes_body(&notes_tree, layout)
            {
                slide_notes = notes_text;
                break;
            }
        }

        let layout_path = slide_rels
            .values()
            .filter_map(|r| r.target.as_deref())
            .filter(|t| t.starts_with("ppt/slideLayouts/") && entries.contains_key(t))
            .min()
            .map(str::to_string);

        let theme_palette = resolver.resolve_palette(&entries, layout_path.as_deref(), &slide_tree);
        if imported_theme_palette.is_none() {
            imported_theme_palette = Some(theme_palette.clone());
        }

        let (slide_background, slide_background_fill) = extract_slide_background(
            &mut resolver,
            &entries,
            &slide_tree,
            &slide_rels,
            layout_path.as_deref(),
            &layout,
            &theme_palette,
            &mut imported_media,
            &mut existing_media_names,
            &mut media_by_archive_path,
            &mut tracker,
            &limits,
            &slide_parts,
        );

        let mut slide_title: Option<String> = None;
        let mut objects: Vec<Object> = Vec::new();

        let table_styles = parse_table_styles(&entries, &theme_palette);

        let slide_hide_master = slide_tree
            .attr("showMasterSp")
            .is_some_and(|s| s == "0" || s == "false");
        let layout_tree_opt = layout_path
            .as_deref()
            .and_then(|lp| resolver.tree(&entries, lp).cloned());
        let layout_hide_master = layout_tree_opt.as_ref().is_some_and(|lt| {
            lt.attr("showMasterSp")
                .is_some_and(|s| s == "0" || s == "false")
        });
        // The layout and master shapes are imported once per part as a master and a layout
        // (`master_chain`); the slide names its layout.
        let master_path = layout_path
            .as_deref()
            .and_then(|lp| resolver.master_of(&entries, lp))
            .or_else(|| {
                entries
                    .contains_key("ppt/slideMasters/slideMaster1.xml")
                    .then(|| "ppt/slideMasters/slideMaster1.xml".to_string())
            });
        let slide_master = {
            let params = master_chain::ChainParams {
                layout: &layout,
                entries: &entries,
                limits: &limits,
                slide_parts: &slide_parts,
                slide_idx,
            };
            let mut media = master_chain::MediaState {
                imported_media: &mut imported_media,
                existing_media_names: &mut existing_media_names,
                media_by_archive_path: &mut media_by_archive_path,
            };
            chain.link(
                layout_path.as_deref(),
                master_path.as_deref(),
                layout_hide_master,
                &params,
                &mut resolver,
                &mut media,
                &mut report.items,
            )?
        };

        if let Some(sp_tree) = slide_tree.find_descendant("spTree") {
            let initial_xfrm = GroupTransform::default();
            let mut cx = SlideContext {
                layout: &layout,
                slide_rels: &slide_rels,
                entries: &entries,
                objects: &mut objects,
                slide_title: &mut slide_title,
                imported_media: &mut imported_media,
                existing_media_names: &mut existing_media_names,
                media_by_archive_path: &mut media_by_archive_path,
                tracker: &mut tracker,
                limits: &limits,
                resolver: &mut resolver,
                layout_path,
                slide_parts: &slide_parts,
                theme: &theme_palette,
                table_styles: &table_styles,
            };
            process_group_children(sp_tree, initial_xfrm, 0, &mut cx)?;
        }
        resolve_connector_glues(&mut objects, &mut tracker);

        let mut groups: Vec<coursecraft_course::Group> = Vec::new();
        let mut triggers: Vec<coursecraft_course::Trigger> = Vec::new();
        let max_anim_end_ms = slide_tree
            .find_descendant("timing")
            .map(|timing_node| {
                timing::apply_slide_timing(
                    timing_node,
                    &layout,
                    &mut objects,
                    &mut groups,
                    &mut triggers,
                    &mut tracker,
                )
            })
            .unwrap_or(0);
        let slide_duration_ms = 5000u32
            .max(max_anim_end_ms.saturating_add(500))
            .min(coursecraft_course::MAX_TIMELINE_DURATION_MS);

        let final_title = slide_title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| format!("Slide {slide_idx}"));

        let slide = Slide {
            hide_from_menu: false,
            hide_master_graphics: slide_hide_master,
            hidden_placeholders: Vec::new(),
            component_copies: Vec::new(),
            preserve: false,
            text_levels: Vec::new(),
            cursor: None,
            title_from_slide: None,
            id: format!("slide{slide_idx}"),
            uid: String::new(),
            title: final_title,
            duration_ms: slide_duration_ms,
            background: slide_background,
            background_fill: slide_background_fill,
            background_layers: Vec::new(),
            objects,
            layers: Vec::new(),
            groups,
            triggers,
            cue_points: Vec::new(),
            question: None,
            draw: None,
            transition: None,
            notes: slide_notes,
            master: slide_master,
            revisit: coursecraft_course::RevisitMode::Auto,
            player: None,
            pack: String::new(),
        };

        imported_slides.push(slide);
        report.items.extend(tracker.items);
    }

    if imported_slides.is_empty() {
        return Err(PptxError::NoSlides);
    }

    drop_links_to_unimported_slides(&mut imported_slides, &mut chain.masters, &mut report.items);

    report.slides = imported_slides.len();

    let embedded_fonts = import_embedded_fonts(
        &pres_tree,
        &pres_rels,
        &entries,
        &mut imported_media,
        &mut report,
    );

    let (mut deck_fonts, major_font, minor_font) =
        collect_theme_fonts(&entries, limits.max_xml_depth);
    if let Some(err) = entries.take_error() {
        return Err(err);
    }
    resolve_theme_font_tokens(
        &mut imported_slides,
        major_font.as_deref(),
        minor_font.as_deref(),
    );
    resolve_theme_font_tokens(
        &mut chain.masters,
        major_font.as_deref(),
        minor_font.as_deref(),
    );
    for slide in imported_slides.iter().chain(chain.masters.iter()) {
        collect_slide_fonts(slide, &mut deck_fonts);
    }
    let mut missing_fonts: Vec<String> = deck_fonts
        .into_iter()
        .filter(|font| {
            !font.eq_ignore_ascii_case("Inter")
                && !font.eq_ignore_ascii_case("Open Sans")
                && !embedded_fonts
                    .iter()
                    .any(|face| face.family.eq_ignore_ascii_case(font))
        })
        .collect();
    missing_fonts.sort_by_key(|font| font.to_ascii_lowercase());
    missing_fonts.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    report.missing_fonts = missing_fonts;

    let clean_title = if title.trim().is_empty() {
        "Imported course".to_string()
    } else {
        title.trim().to_string()
    };

    let mut imported_theme = coursecraft_course::Theme::default();
    if let Some(palette) = &imported_theme_palette {
        palette.apply_to_theme(&mut imported_theme);
    }
    // A freshly imported course has no language, so suggest the deck's most
    // common run language (from `a:rPr`/`a:endParaRPr` `lang` attributes).
    let suggested_language = most_common_language(&language_counts);
    let course = Course {
        schema_version: SCHEMA_VERSION,
        build_id: None,
        id: "imported-course".to_string(),
        title: clean_title,
        slide_size: layout.slide_size,
        variables: Vec::new(),
        scenes: vec![Scene {
            id: "imported".to_string(),
            title: "Imported".to_string(),
            start_slide: None,
            slides: imported_slides,
        }],
        masters: chain.masters,
        templates: Vec::new(),
        feedback_layouts: None,
        components: Vec::new(),
        banks: Vec::new(),
        start_slide: None,
        quiz: None,
        tracking: Default::default(),
        player: coursecraft_course::PlayerSettings::default(),
        theme: imported_theme,
        language: suggested_language,
        strings: std::collections::BTreeMap::new(),
        fonts: embedded_fonts,
        background_audio: None,
        glossary: Vec::new(),
        quizzes: Vec::new(),
        question_defaults: coursecraft_course::QuestionDefaults::default(),
        editor: Default::default(),
        resources: Vec::new(),
        text_styles: Vec::new(),
        comments: Vec::new(),
        menu: None,
        languages: Vec::new(),
        shown: None,
        accepted_checks: Vec::new(),
    };

    // Ensure resulting course is valid
    let issues = course.validate();
    let errors: Vec<String> = issues
        .iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect();
    if !errors.is_empty() {
        return Err(PptxError::Validation(errors.join("; ")));
    }

    Ok(Imported {
        course,
        media: imported_media,
        report,
    })
}
