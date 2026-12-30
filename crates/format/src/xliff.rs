//! XLIFF 1.2 export and import for course text.
//!
//! Export walks every learner-visible string in the model and writes one
//! `<trans-unit>` per string with a stable id. Import reads a hostile file
//! (bounded size, depth, unit count and unit size, no DTD or entity
//! declarations), applies the units whose source still matches the course, and
//! reports everything it skipped.
//!
//! String variables are deliberately not exported: triggers can compare them,
//! so translating one would change play-time behaviour.

use std::collections::BTreeSet;

use coursecraft_course::{
    CHROME_STRINGS, Course, Object, ObjectKind, Paragraph, StateExtraKind, TextRun,
    align_paragraphs, language_part, player_label,
};
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesDecl, BytesStart, BytesText, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

#[cfg(test)]
mod m39_t_tests;
#[cfg(test)]
mod tests;

/// XLIFF 1.2 namespace.
pub const XLIFF_NS: &str = "urn:oasis:names:tc:xliff:document:1.2";
/// Largest XLIFF file accepted by [`parse_xliff`] (32 MiB).
pub const MAX_XLIFF_BYTES: usize = 32 * 1024 * 1024;
/// Largest number of `<trans-unit>` elements accepted.
pub const MAX_UNITS: usize = 200_000;
/// Largest XML nesting depth accepted.
pub const MAX_DEPTH: usize = 16;
/// Largest text (source plus target) accepted for one unit (256 KiB).
pub const MAX_UNIT_BYTES: usize = 256 * 1024;

/// An XLIFF problem. Every hostile input produces one of these, never a panic.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum XliffError {
    /// The file is larger than [`MAX_XLIFF_BYTES`].
    #[error("translation file is too large")]
    TooLarge,
    /// The file has more than [`MAX_UNITS`] translation units.
    #[error("translation file has too many units")]
    TooManyUnits,
    /// XML nesting is deeper than [`MAX_DEPTH`].
    #[error("XLIFF XML is nested too deeply")]
    TooDeep,
    /// One unit's text exceeds [`MAX_UNIT_BYTES`].
    #[error("translation unit is too large")]
    UnitTooLarge,
    /// A unit about to be exported exceeds [`MAX_UNIT_BYTES`], so the file
    /// could not be read back. Names the unit, by its stable id.
    #[error("XLIFF trans-unit {0} is too large to export ({MAX_UNIT_BYTES} bytes at most)")]
    ExportUnitTooLarge(String),
    /// A DOCTYPE or entity declaration was present.
    #[error("XLIFF must not contain a DOCTYPE or entity declaration")]
    Doctype,
    /// The input is not valid UTF-8.
    /// A translation file in another encoding.
    #[error("the file is not UTF-8 or UTF-16 text: save it as CSV UTF-8, or as XLIFF in UTF-8")]
    NotText,
    #[error("XLIFF is not valid UTF-8: {0}")]
    InvalidUtf8(String),
    /// The XML is malformed or contains an unknown entity.
    #[error("invalid XLIFF XML: {0}")]
    Xml(String),
    /// The document is not XLIFF 1.2.
    #[error("unsupported XLIFF version {0:?}; expected 1.2")]
    UnsupportedVersion(String),
    /// The document has no `<xliff>` root or no `<body>`.
    #[error("XLIFF document is missing its xliff/body elements")]
    MissingStructure,
    /// A translation CSV that cannot be read.
    #[error("invalid translation CSV: {0}")]
    Csv(String),
    /// A `<trans-unit>` has no `id`.
    #[error("XLIFF trans-unit is missing its id")]
    MissingId,
}

/// One run of text in a unit. `run` is the index from `<g id="rN">`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextSegment {
    /// Segment text with XML entities already decoded.
    pub text: String,
    /// Run index from a `<g id="rN">`, or `None` for the base style.
    pub run: Option<usize>,
}

/// The text of a `<source>` or `<target>`, split into run segments.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedText {
    /// Segments in document order.
    pub segments: Vec<TextSegment>,
}

impl ParsedText {
    /// The concatenated text, with no markup.
    #[must_use]
    pub fn text(&self) -> String {
        self.segments.iter().map(|s| s.text.as_str()).collect()
    }

    /// True when there is no text at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.iter().all(|s| s.text.is_empty())
    }

    /// True when the text is empty or only white space. A translator who
    /// leaves a blank target has not translated the unit.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.segments.iter().all(|s| s.text.trim().is_empty())
    }

    /// Drop the indentation a pretty-printer puts between `<g>` elements.
    ///
    /// Only whitespace that holds a line break counts as indentation. A plain
    /// space between two `<g>` elements is text the translator typed, so it stays.
    pub(crate) fn drop_gutter(&mut self) {
        if !self.segments.iter().any(|segment| segment.run.is_some()) {
            return;
        }
        self.segments.retain(|segment| {
            segment.run.is_some()
                || !segment.text.trim().is_empty()
                || !segment.text.contains(['\n', '\r'])
        });
    }

    pub(crate) fn push(&mut self, text: &str, run: Option<usize>) {
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.segments.last_mut()
            && last.run == run
        {
            last.text.push_str(text);
            return;
        }
        self.segments.push(TextSegment {
            text: text.to_owned(),
            run,
        });
    }
}

/// One `<trans-unit>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XliffUnit {
    /// Stable unit id, e.g. `slide/s1/title`.
    pub id: String,
    /// The source text as exported.
    pub source: ParsedText,
    /// The translation, when the file has a non-blank `<target>`.
    pub target: Option<ParsedText>,
}

/// A parsed XLIFF 1.2 file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XliffDocument {
    /// Source language from `<file source-language>`.
    pub source_language: String,
    /// Target language from `<file target-language>`.
    pub target_language: String,
    /// Translation units in document order.
    pub units: Vec<XliffUnit>,
}

/// What [`apply_xliff`] changed and skipped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    /// Units applied to the course.
    pub applied: usize,
    /// Units skipped because their target was absent or blank.
    pub missing_target: Vec<String>,
    /// Units skipped because their source no longer matches the course.
    pub source_changed: Vec<String>,
    /// Units whose id is not in this course.
    pub unknown_ids: Vec<String>,
    /// Units skipped because `%var%` or `{name}` placeholders changed.
    pub placeholder_mismatch: Vec<String>,
    /// Units skipped because the translation exceeds a chart field's length limit.
    pub too_long: Vec<String>,
    /// Retained for compatibility with older reports. Text in any script
    /// (including right-to-left and complex shaping) is applied normally,
    /// so this is now always empty.
    pub unsupported_script: Vec<String>,
}

pub(crate) struct ExportUnit<'a> {
    pub(crate) id: String,
    pub(crate) text: &'a str,
    pub(crate) runs: Option<&'a [TextRun]>,
}

impl ExportUnit<'_> {
    /// The text in marker form (see [`TranslationUnit`]).
    pub(crate) fn marked(&self) -> String {
        match self.runs {
            Some(runs) => runs
                .iter()
                .enumerate()
                .map(|(index, run)| {
                    format!("<g id=\"r{index}\">{}</g>", escape_marker_text(&run.text))
                })
                .collect(),
            None => escape_marker_text(self.text),
        }
    }
}

/// Export every learner-visible string to XLIFF 1.2.
///
/// # Errors
/// Returns [`XliffError::Xml`] if writing fails, or
/// [`XliffError::ExportUnitTooLarge`] naming the unit when one unit's text
/// exceeds the [`MAX_UNIT_BYTES`] limit the importer enforces, so an export
/// is never written that its own importer would refuse.
pub fn export_xliff(course: &Course, target_language: &str) -> Result<String, XliffError> {
    let units = units_for_file(course, target_language);
    let source_language = xml_safe_text(course.slides_language().unwrap_or("en"));
    let target_language = xml_safe_text(target_language);
    for unit in &units {
        check_export_unit_size(&unit.id, export_unit_bytes(unit, None))?;
    }

    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    write_decl(&mut writer)?;
    writer
        .create_element("xliff")
        .with_attribute(("version", "1.2"))
        .with_attribute(("xmlns", XLIFF_NS))
        .write_inner_content(|writer| {
            writer
                .create_element("file")
                .with_attribute(("original", "course.json"))
                .with_attribute(("datatype", "plaintext"))
                .with_attribute(attr("source-language", &source_language))
                .with_attribute(attr("target-language", &target_language))
                .write_inner_content(|writer| {
                    writer
                        .create_element("body")
                        .write_inner_content(|writer| {
                            for unit in &units {
                                write_unit(writer, unit, None)?;
                            }
                            Ok(())
                        })?;
                    Ok(())
                })?;
            Ok(())
        })
        .map_err(xml_error)?;

    String::from_utf8(writer.into_inner()).map_err(|e| XliffError::Xml(e.to_string()))
}

/// One learner-visible string an AI translator is asked to translate.
///
/// `source` carries the same formatting markers the XLIFF path understands:
/// a text object with runs becomes `<g id="r0">…</g><g id="r1">…</g>`. Plain
/// text has no markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationUnit {
    /// Stable unit id, as in the exported XLIFF.
    pub id: String,
    /// Source text, with formatting markers and XML-escaped character data.
    pub source: String,
}

/// Every string that [`export_xliff`] would write, as `{ id, source }`.
///
/// When `target_language` is a further language of the course, the texts of
/// the parts it has off are left out.
#[must_use]
pub fn translation_units(course: &Course, target_language: &str) -> Vec<TranslationUnit> {
    units_for_file(course, target_language)
        .into_iter()
        .map(|unit| TranslationUnit {
            source: unit.marked(),
            id: unit.id,
        })
        .collect()
}

/// Build an XLIFF 1.2 file from a course and finished targets.
///
/// `targets` maps unit id to target text, in the same marker form as
/// [`TranslationUnit::source`]. A blank or missing target writes no
/// `<target>` element; the importer treats that unit as untranslated and
/// leaves the course text alone. Target text whose markers are malformed
/// returns [`XliffError::Xml`].
///
/// # Errors
/// Returns [`XliffError::Xml`] if writing fails or a target's markers do not
/// parse, or [`XliffError::ExportUnitTooLarge`] naming the unit when a
/// unit's source plus target exceeds [`MAX_UNIT_BYTES`].
pub fn fill_xliff(
    course: &Course,
    target_language: &str,
    targets: &std::collections::BTreeMap<String, String>,
) -> Result<String, XliffError> {
    let units = units_for_file(course, target_language);
    let source_language = xml_safe_text(course.slides_language().unwrap_or("en"));
    let target_language = xml_safe_text(target_language);
    let mut parsed: Vec<Option<ParsedText>> = Vec::with_capacity(units.len());
    for unit in &units {
        let target = targets
            .get(&unit.id)
            .filter(|text| !text.trim().is_empty())
            .map(|text| parse_marked_text(text))
            .transpose()?;
        parsed.push(target);
    }
    for (unit, target) in units.iter().zip(&parsed) {
        check_export_unit_size(&unit.id, export_unit_bytes(unit, target.as_ref()))?;
    }

    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    write_decl(&mut writer)?;
    writer
        .create_element("xliff")
        .with_attribute(("version", "1.2"))
        .with_attribute(("xmlns", XLIFF_NS))
        .write_inner_content(|writer| {
            writer
                .create_element("file")
                .with_attribute(("original", "course.json"))
                .with_attribute(("datatype", "plaintext"))
                .with_attribute(attr("source-language", &source_language))
                .with_attribute(attr("target-language", &target_language))
                .write_inner_content(|writer| {
                    writer
                        .create_element("body")
                        .write_inner_content(|writer| {
                            for (unit, target) in units.iter().zip(&parsed) {
                                write_unit(writer, unit, target.as_ref())?;
                            }
                            Ok(())
                        })?;
                    Ok(())
                })?;
            Ok(())
        })
        .map_err(xml_error)?;

    String::from_utf8(writer.into_inner()).map_err(|e| XliffError::Xml(e.to_string()))
}

pub(crate) fn escape_marker_text(text: &str) -> String {
    xml_safe_text(text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `text` with every character XML 1.0 cannot carry dropped: the control
/// characters other than tab, newline and carriage return (which XML allows
/// and course text may contain), plus U+FFFE and U+FFFF. This is the same
/// set [`reject_control_chars`] refuses on import, so an export never
/// writes a file its own importer rejects.
pub(crate) fn xml_safe_text(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{0}'..='\u{8}'
                    | '\u{b}'
                    | '\u{c}'
                    | '\u{e}'..='\u{1f}'
                    | '\u{fffe}'
                    | '\u{ffff}'
            )
        })
        .collect()
}

/// The byte length the importer will measure for `unit` (source plus target,
/// after dropping XML-invalid characters, exactly as written).
pub(crate) fn export_unit_bytes(unit: &ExportUnit<'_>, target: Option<&ParsedText>) -> usize {
    let mut bytes = match unit.runs {
        Some(runs) => runs
            .iter()
            .map(|run| xml_safe_text(&run.text).len())
            .fold(0usize, usize::saturating_add),
        None => xml_safe_text(unit.text).len(),
    };
    if let Some(target) = target {
        bytes = bytes.saturating_add(
            target
                .segments
                .iter()
                .map(|segment| xml_safe_text(&segment.text).len())
                .fold(0usize, usize::saturating_add),
        );
    }
    bytes
}

/// Refuse a unit the importer would refuse, naming it.
pub(crate) fn check_export_unit_size(id: &str, bytes: usize) -> Result<(), XliffError> {
    if bytes > MAX_UNIT_BYTES {
        return Err(XliffError::ExportUnitTooLarge(id.to_owned()));
    }
    Ok(())
}

/// Parse the marker form used by [`TranslationUnit`] back into run segments.
pub(crate) fn parse_marked_text(text: &str) -> Result<ParsedText, XliffError> {
    let mut parsed = ParsedText::default();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        let Some(before) = rest.get(..open) else {
            return Err(XliffError::Xml("invalid marker text".to_owned()));
        };
        plain.push_str(before);
        let Some(after) = rest.get(open..) else {
            return Err(XliffError::Xml("invalid marker text".to_owned()));
        };
        if let Some((run, consumed)) = parse_open_tag(after) {
            let plain_unescaped = unescape_marker_text(&plain);
            reject_control_chars(&plain_unescaped)?;
            parsed.push(&plain_unescaped, None);
            plain.clear();
            let Some(inner) = after.get(consumed..) else {
                return Err(XliffError::Xml("invalid formatting marker".to_owned()));
            };
            let Some(close) = inner.find("</g>") else {
                return Err(XliffError::Xml(
                    "formatting marker is not closed".to_owned(),
                ));
            };
            let Some(segment) = inner.get(..close) else {
                return Err(XliffError::Xml("invalid formatting marker".to_owned()));
            };
            let seg_unescaped = unescape_marker_text(segment);
            reject_control_chars(&seg_unescaped)?;
            parsed.push(&seg_unescaped, Some(run));
            rest = inner.get(close.saturating_add(4)..).unwrap_or_default();
        } else if after.starts_with("</g>") {
            return Err(XliffError::Xml(
                "formatting marker closes without opening".to_owned(),
            ));
        } else {
            plain.push('<');
            rest = after.get(1..).unwrap_or_default();
        }
    }
    plain.push_str(rest);
    let tail_unescaped = unescape_marker_text(&plain);
    reject_control_chars(&tail_unescaped)?;
    parsed.push(&tail_unescaped, None);
    Ok(parsed)
}

/// Parse `<g id="rN">` at the start of `text`, returning the run index and the
/// number of bytes consumed.
fn parse_open_tag(text: &str) -> Option<(usize, usize)> {
    let rest = text.strip_prefix("<g")?;
    let mut offset = 2usize;
    let mut cursor = rest;
    let skip_space = |cursor: &mut &str, offset: &mut usize| {
        let trimmed = cursor.trim_start_matches([' ', '\t', '\r', '\n']);
        *offset = offset.saturating_add(cursor.len().saturating_sub(trimmed.len()));
        *cursor = trimmed;
    };
    skip_space(&mut cursor, &mut offset);
    let after_id = cursor.strip_prefix("id")?;
    offset = offset.saturating_add(2);
    cursor = after_id;
    skip_space(&mut cursor, &mut offset);
    let after_eq = cursor.strip_prefix('=')?;
    offset = offset.saturating_add(1);
    cursor = after_eq;
    skip_space(&mut cursor, &mut offset);
    let after_quote = cursor.strip_prefix('"')?;
    offset = offset.saturating_add(1);
    cursor = after_quote;
    let after_r = cursor.strip_prefix('r')?;
    offset = offset.saturating_add(1);
    let digits = after_r.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let index = after_r.get(..digits)?.parse::<usize>().ok()?;
    offset = offset.saturating_add(digits);
    let after_digits = after_r.get(digits..)?;
    let after_close_quote = after_digits.strip_prefix('"')?;
    offset = offset.saturating_add(1);
    let after_space = after_close_quote.trim_start_matches([' ', '\t', '\r', '\n']);
    offset = offset.saturating_add(after_close_quote.len().saturating_sub(after_space.len()));
    let after_gt = after_space.strip_prefix('>')?;
    offset = offset.saturating_add(1);
    let _ = after_gt;
    Some((index, offset))
}

fn unescape_marker_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('&') {
        let Some(before) = rest.get(..open) else {
            break;
        };
        out.push_str(before);
        let Some(after) = rest.get(open..) else {
            break;
        };
        let Some(semi) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let Some(entity) = after.get(1..semi) else {
            out.push_str(after);
            return out;
        };
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                if let Some(character) = numeric_reference(entity) {
                    out.push(character);
                } else {
                    let Some(original) = after.get(..=semi) else {
                        break;
                    };
                    out.push_str(original);
                }
            }
        }
        rest = after.get(semi.saturating_add(1)..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

fn numeric_reference(entity: &str) -> Option<char> {
    let digits = entity.strip_prefix('#')?;
    let code = if let Some(hex) = digits.strip_prefix(['x', 'X']) {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        digits.parse::<u32>().ok()?
    };
    char::from_u32(code)
}

fn write_decl(writer: &mut Writer<Vec<u8>>) -> Result<(), XliffError> {
    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))
        .map_err(xml_error)?;
    Ok(())
}

/// `text` as the content of an element of an XLIFF 1.2 file.
fn character_data(text: &str) -> BytesText<'static> {
    BytesText::from_escaped(crate::xliff2::escape(text))
}

/// An attribute of an XLIFF 1.2 file.
fn attr<'a>(name: &'a str, value: &str) -> Attribute<'a> {
    Attribute {
        key: quick_xml::name::QName(name.as_bytes()),
        value: std::borrow::Cow::Owned(crate::xliff2::escape(value).into_bytes()),
    }
}

/// Whether `source`, as a translation file holds it, is `current`. Line ends do
/// not count: a parser turns `\r\n` and `\r` into `\n`.
pub(crate) fn same_source(source: &str, current: &str) -> bool {
    let lines = |text: &str| text.replace("\r\n", "\n").replace('\r', "\n");
    lines(source) == lines(&xml_safe_text(current))
}

fn write_unit(
    writer: &mut Writer<Vec<u8>>,
    unit: &ExportUnit<'_>,
    target: Option<&ParsedText>,
) -> std::io::Result<()> {
    writer
        .create_element("trans-unit")
        .with_attribute(attr("id", &unit.id))
        .with_attribute(("xml:space", "preserve"))
        .write_inner_content(|writer| {
            writer
                .create_element("source")
                .write_inner_content(|writer| {
                    match unit.runs {
                        Some(runs) => {
                            for (index, run) in runs.iter().enumerate() {
                                writer
                                    .create_element("g")
                                    .with_attribute(("id", format!("r{index}").as_str()))
                                    .write_text_content(character_data(&run.text))?;
                            }
                        }
                        None => {
                            writer.write_event(Event::Text(character_data(unit.text)))?;
                        }
                    }
                    Ok(())
                })?;
            if let Some(target) = target {
                writer
                    .create_element("target")
                    .write_inner_content(|writer| write_segments(writer, target))?;
            }
            Ok(())
        })?;
    Ok(())
}

fn write_segments(writer: &mut Writer<Vec<u8>>, text: &ParsedText) -> std::io::Result<()> {
    for segment in &text.segments {
        match segment.run {
            Some(index) => {
                let id = format!("r{index}");
                writer
                    .create_element("g")
                    .with_attribute(("id", id.as_str()))
                    .write_text_content(character_data(&segment.text))?;
            }
            None if !segment.text.is_empty() => {
                writer.write_event(Event::Text(character_data(&segment.text)))?;
            }
            None => {}
        }
    }
    Ok(())
}

/// The texts a translation file for `target_language` holds: all of them,
/// without those of the parts a further language of the course has off. The player
/// shows its own labels in many languages: for such a language of the course, only the
/// labels the author typed are texts to translate.
pub(crate) fn units_for_file<'a>(course: &'a Course, target_language: &str) -> Vec<ExportUnit<'a>> {
    let mut units = collect_units(course);
    if let Some(language) = course.course_language(target_language) {
        let all_labels = crate::languages::labels_need_translation(target_language);
        units.retain(|unit| {
            language.translates(language_part(&unit.id))
                && unit
                    .id
                    .strip_prefix("chrome/")
                    .is_none_or(|key| all_labels || course.strings.contains_key(key))
        });
    }
    units
}

pub(crate) fn collect_units(course: &Course) -> Vec<ExportUnit<'_>> {
    let mut units = Vec::new();
    if !course.title.is_empty() {
        units.push(ExportUnit {
            id: "course/title".to_owned(),
            text: &course.title,
            runs: None,
        });
    }
    for scene in &course.scenes {
        if !scene.title.is_empty() {
            units.push(ExportUnit {
                id: format!("scene/{}/title", scene.id),
                text: &scene.title,
                runs: None,
            });
        }
        for slide in &scene.slides {
            collect_slide_units(&mut units, course, slide);
        }
    }
    for bank in &course.banks {
        for slide in &bank.slides {
            collect_slide_units(&mut units, course, slide);
        }
    }
    for master in &course.masters {
        if !master.title.is_empty() {
            units.push(ExportUnit {
                id: format!("master/{}/title", master.id),
                text: &master.title,
                runs: None,
            });
        }
        if !master.notes.is_empty() {
            units.push(ExportUnit {
                id: format!("master/{}/notes", master.id),
                text: &master.notes,
                runs: None,
            });
        }
        let following = parts_that_follow(course, master);
        for object in &master.objects {
            if !following.contains(&object.id) {
                collect_object_units(&mut units, "master", &master.id, object);
            }
        }
    }
    for component in &course.components {
        let following = parts_that_follow(course, component);
        for object in &component.objects {
            if !following.contains(&object.id) {
                collect_object_units(&mut units, "component", &component.id, object);
            }
        }
    }
    for entry in &course.glossary {
        if !entry.term.is_empty() {
            units.push(ExportUnit {
                id: format!("glossary/{}/term", entry.id),
                text: &entry.term,
                runs: None,
            });
        }
        if !entry.definition.is_empty() {
            units.push(ExportUnit {
                id: format!("glossary/{}/definition", entry.id),
                text: &entry.definition,
                runs: None,
            });
        }
    }
    collect_player_units(&mut units, course);
    for resource in &course.resources {
        if !resource.title.is_empty() {
            units.push(ExportUnit {
                id: format!("resource/{}/title", resource.id),
                text: &resource.title,
                runs: None,
            });
        }
    }
    for (key, _) in CHROME_STRINGS {
        // Only learners who choose the language see this label.
        if *key == "courseLanguage" && !course.several_languages() {
            continue;
        }
        let text = course.chrome_string(key);
        if !text.is_empty() {
            units.push(ExportUnit {
                id: format!("chrome/{key}"),
                text,
                runs: None,
            });
        }
    }
    units
}

/// The texts of the author's own menu and player buttons.
fn collect_player_units<'a>(units: &mut Vec<ExportUnit<'a>>, course: &'a Course) {
    for entry in course.menu.iter().flat_map(|menu| &menu.entries) {
        if !entry.title.is_empty() {
            units.push(ExportUnit {
                id: format!("menu/{}/title", entry.id),
                text: &entry.title,
                runs: None,
            });
        }
    }
    for button in &course.player.buttons {
        if !button.label.is_empty() {
            units.push(ExportUnit {
                id: format!("player_button/{}/label", button.id),
                text: &button.label,
                runs: None,
            });
        }
    }
}

/// The objects of `slide` that are parts of a component's copy and read the same as the
/// component. Their text is translated once, with the component; importing brings the copies
/// along.
fn parts_that_follow(course: &Course, slide: &coursecraft_course::Slide) -> BTreeSet<String> {
    use coursecraft_course::ComponentAspect;
    slide
        .component_copies
        .iter()
        .flat_map(|copy| course.component_copy_differences(slide, copy))
        .filter(|(_, own)| {
            !own.iter().any(|aspect| {
                matches!(
                    aspect,
                    ComponentAspect::Text | ComponentAspect::Picture | ComponentAspect::Other
                )
            })
        })
        .map(|(id, _)| id)
        .filter(|id| course.languages.is_empty() || reads_as_component(course, slide, id))
        .collect()
}

/// Whether every text of `object`, a part of a copy, is the component's to the letter. A timer
/// has another name in a copy, so `%Timer.t1.Remaining%` in its text can read otherwise: the
/// component's translation would name the wrong timer.
fn reads_as_component(course: &Course, slide: &coursecraft_course::Slide, object: &str) -> bool {
    let texts = |object: &Object| -> Vec<String> {
        let mut units = Vec::new();
        collect_object_units(&mut units, "", "", object);
        units.iter().map(ExportUnit::marked).collect()
    };
    let Some(part) = slide.object(object).map(|(part, _)| part) else {
        return true;
    };
    let source = slide.component_copies.iter().find_map(|copy| {
        let source = copy.source_of(object)?;
        let (source, _) = course.component(&copy.component)?.object(source)?;
        Some(source)
    });
    source.is_none_or(|source| texts(source) == texts(part))
}

/// Export units for one playable slide (a scene slide or a bank slide).
pub(crate) fn collect_slide_units<'a>(
    units: &mut Vec<ExportUnit<'a>>,
    course: &Course,
    slide: &'a coursecraft_course::Slide,
) {
    if !slide.title.is_empty() {
        units.push(ExportUnit {
            id: format!("slide/{}/title", slide.id),
            text: &slide.title,
            runs: None,
        });
    }
    if !slide.notes.is_empty() {
        units.push(ExportUnit {
            id: format!("slide/{}/notes", slide.id),
            text: &slide.notes,
            runs: None,
        });
    }
    let following = parts_that_follow(course, slide);
    for object in slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
    {
        if !following.contains(&object.id) {
            collect_object_units(units, "slide", &slide.id, object);
        }
    }
    if let Some(question) = &slide.question {
        let sid = &slide.id;
        if !question.prompt.is_empty() {
            units.push(ExportUnit {
                id: format!("slide/{sid}/question/prompt"),
                text: &question.prompt,
                runs: None,
            });
        }
        for choice in &question.choices {
            if !choice.text.is_empty() {
                units.push(ExportUnit {
                    id: format!("slide/{sid}/question/choice/{}", choice.id),
                    text: &choice.text,
                    runs: None,
                });
            }
            if let Some(picture) = &choice.picture
                && !picture.alt.is_empty()
            {
                units.push(ExportUnit {
                    id: format!("slide/{sid}/question/choice/{}/picture/alt", choice.id),
                    text: &picture.alt,
                    runs: None,
                });
            }
        }
        for (index, answer) in question.accepted.iter().enumerate() {
            if !answer.is_empty() {
                units.push(ExportUnit {
                    id: format!("slide/{sid}/question/accepted/{index}"),
                    text: answer,
                    runs: None,
                });
            }
        }
        for pair in &question.pairs {
            if !pair.left.is_empty() {
                units.push(ExportUnit {
                    id: format!("slide/{sid}/question/pair/{}/left", pair.id),
                    text: &pair.left,
                    runs: None,
                });
            }
            if !pair.right.is_empty() {
                units.push(ExportUnit {
                    id: format!("slide/{sid}/question/pair/{}/right", pair.id),
                    text: &pair.right,
                    runs: None,
                });
            }
        }
        if !question.word_bank_text.is_empty() {
            units.push(ExportUnit {
                id: format!("slide/{sid}/question/word_bank_text"),
                text: &question.word_bank_text,
                runs: None,
            });
        }
        for (index, word) in question.word_bank_distractors.iter().enumerate() {
            if !word.is_empty() {
                units.push(ExportUnit {
                    id: format!("slide/{sid}/question/word_bank_distractors/{index}"),
                    text: word,
                    runs: None,
                });
            }
        }
        for region in &question.regions {
            if !region.label.is_empty() {
                units.push(ExportUnit {
                    id: format!("slide/{sid}/question/region/{}", region.id),
                    text: &region.label,
                    runs: None,
                });
            }
        }
    }
}

fn collect_object_units<'a>(
    units: &mut Vec<ExportUnit<'a>>,
    owner: &str,
    slide_id: &str,
    object: &'a Object,
) {
    let oid = &object.id;
    let prefix = format!("{owner}/{slide_id}/object/{oid}");
    match &object.kind {
        ObjectKind::Text { text, runs, .. } => {
            if !runs.is_empty() {
                let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
                if !joined.is_empty() {
                    units.push(ExportUnit {
                        id: format!("{prefix}/text"),
                        text,
                        runs: Some(runs.as_slice()),
                    });
                }
            } else if !text.is_empty() {
                units.push(ExportUnit {
                    id: format!("{prefix}/text"),
                    text,
                    runs: None,
                });
            }
        }
        ObjectKind::Button { label, .. } | ObjectKind::Hotspot { label, .. } => {
            if !label.is_empty() {
                units.push(ExportUnit {
                    id: format!("{prefix}/label"),
                    text: label,
                    runs: None,
                });
            }
        }
        ObjectKind::Image { alt, .. } => {
            if !alt.is_empty() {
                units.push(ExportUnit {
                    id: format!("{prefix}/alt"),
                    text: alt,
                    runs: None,
                });
            }
        }
        ObjectKind::Shape {
            text: Some(text), ..
        }
        | ObjectKind::Path {
            path: coursecraft_course::Path {
                text: Some(text), ..
            },
        } => {
            if !text.runs.is_empty() {
                let joined: String = text.runs.iter().map(|run| run.text.as_str()).collect();
                if !joined.is_empty() {
                    units.push(ExportUnit {
                        id: format!("{prefix}/text"),
                        text: &text.text,
                        runs: Some(text.runs.as_slice()),
                    });
                }
            } else if !text.text.is_empty() {
                units.push(ExportUnit {
                    id: format!("{prefix}/text"),
                    text: &text.text,
                    runs: None,
                });
            }
        }
        ObjectKind::Table { rows, .. } => {
            for (row_index, row) in rows.iter().enumerate() {
                for (column, cell) in row.cells.iter().enumerate() {
                    let id = format!("{prefix}/table/{row_index}/{column}/text");
                    if !cell.runs.is_empty() {
                        let joined: String =
                            cell.runs.iter().map(|run| run.text.as_str()).collect();
                        if !joined.is_empty() {
                            units.push(ExportUnit {
                                id,
                                text: &cell.text,
                                runs: Some(cell.runs.as_slice()),
                            });
                        }
                    } else if !cell.text.is_empty() {
                        units.push(ExportUnit {
                            id,
                            text: &cell.text,
                            runs: None,
                        });
                    }
                }
            }
        }
        ObjectKind::Chart { .. } => push_chart_units(units, &prefix, &object.kind),
        ObjectKind::TextEntry { placeholder, .. } => {
            if !placeholder.is_empty() {
                units.push(ExportUnit {
                    id: format!("{prefix}/placeholder"),
                    text: placeholder,
                    runs: None,
                });
            }
        }
        ObjectKind::Checkbox { label, .. } => {
            if !label.is_empty() {
                units.push(ExportUnit {
                    id: format!("{prefix}/label"),
                    text: label,
                    runs: None,
                });
            }
        }
        ObjectKind::RadioGroup { options, .. } => {
            for (index, option) in options.iter().enumerate() {
                if !option.label.is_empty() {
                    units.push(ExportUnit {
                        id: format!("{prefix}/options/{index}/label"),
                        text: &option.label,
                        runs: None,
                    });
                }
            }
        }
        ObjectKind::Marker {
            title, body, runs, ..
        } => push_marker_units(units, &prefix, title, body, runs),
        ObjectKind::Shape { text: None, .. }
        | ObjectKind::Path {
            path: coursecraft_course::Path { text: None, .. },
        }
        | ObjectKind::Icon { .. }
        | ObjectKind::Audio { .. }
        | ObjectKind::Video { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::Timer { .. }
        | ObjectKind::ProgressMeter { .. }
        | ObjectKind::Web { .. }
        | ObjectKind::Spotlight { .. }
        | ObjectKind::Lottie { .. } => {}
    }
    if let Some(description) = &object.description
        && !description.is_empty()
    {
        units.push(ExportUnit {
            id: format!("{prefix}/description"),
            text: description,
            runs: None,
        });
    }
    for state in &object.states {
        push_state_units(units, &prefix, state);
    }
}

fn push_state_units<'a>(
    units: &mut Vec<ExportUnit<'a>>,
    prefix: &str,
    state: &'a coursecraft_course::StateDef,
) {
    let id = format!("{prefix}/state/{}/text", state.name);
    if let Some(runs) = &state.runs
        && !runs.is_empty()
    {
        let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
        if !joined.is_empty() {
            units.push(ExportUnit {
                id,
                text: state.text.as_deref().unwrap_or(""),
                runs: Some(runs.as_slice()),
            });
        }
    } else if let Some(text) = &state.text
        && !text.is_empty()
    {
        units.push(ExportUnit {
            id,
            text,
            runs: None,
        });
    }
    if let Some(description) = &state.description
        && !description.is_empty()
    {
        units.push(ExportUnit {
            id: format!("{prefix}/state/{}/description", state.name),
            text: description,
            runs: None,
        });
    }
    for extra in &state.extras {
        match &extra.kind {
            StateExtraKind::Text { text, runs, .. } => push_runs_or_plain_unit(
                units,
                format!("{prefix}/state/{}/extra/{}/text", state.name, extra.id),
                text,
                runs,
            ),
            StateExtraKind::Shape {
                text: Some(shape_text),
                ..
            }
            | StateExtraKind::Path {
                path:
                    coursecraft_course::Path {
                        text: Some(shape_text),
                        ..
                    },
            } => push_runs_or_plain_unit(
                units,
                format!("{prefix}/state/{}/extra/{}/text", state.name, extra.id),
                &shape_text.text,
                &shape_text.runs,
            ),
            StateExtraKind::Image { alt, .. } if !alt.is_empty() => units.push(ExportUnit {
                id: format!("{prefix}/state/{}/extra/{}/alt", state.name, extra.id),
                text: alt,
                runs: None,
            }),
            StateExtraKind::Shape { text: None, .. }
            | StateExtraKind::Path {
                path: coursecraft_course::Path { text: None, .. },
            }
            | StateExtraKind::Image { .. } => {}
        }
    }
}

fn push_runs_or_plain_unit<'a>(
    units: &mut Vec<ExportUnit<'a>>,
    id: String,
    text: &'a str,
    runs: &'a [TextRun],
) {
    if !runs.is_empty() {
        let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
        if !joined.is_empty() {
            units.push(ExportUnit {
                id,
                text,
                runs: Some(runs),
            });
        }
    } else if !text.is_empty() {
        units.push(ExportUnit {
            id,
            text,
            runs: None,
        });
    }
}

fn push_marker_units<'a>(
    units: &mut Vec<ExportUnit<'a>>,
    prefix: &str,
    title: &'a str,
    body: &'a str,
    runs: &'a [TextRun],
) {
    if !title.is_empty() {
        units.push(ExportUnit {
            id: format!("{prefix}/title"),
            text: title,
            runs: None,
        });
    }
    if !runs.is_empty() {
        let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
        if !joined.is_empty() {
            units.push(ExportUnit {
                id: format!("{prefix}/body"),
                text: body,
                runs: Some(runs),
            });
        }
    } else if !body.is_empty() {
        units.push(ExportUnit {
            id: format!("{prefix}/body"),
            text: body,
            runs: None,
        });
    }
}

fn xml_error(error: std::io::Error) -> XliffError {
    XliffError::Xml(error.to_string())
}

// ---------------------------------------------------------------- parsing

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    None,
    Source,
    Target,
}

pub(crate) struct UnitBuilder {
    pub(crate) id: String,
    pub(crate) source: ParsedText,
    target: Option<ParsedText>,
    target_state: Option<String>,
    bytes: usize,
}

impl UnitBuilder {
    pub(crate) fn new(id: String) -> Self {
        Self {
            id,
            source: ParsedText::default(),
            target: None,
            target_state: None,
            bytes: 0,
        }
    }

    pub(crate) fn push(&mut self, text: &str) -> Result<(), XliffError> {
        self.bytes = self
            .bytes
            .checked_add(text.len())
            .ok_or(XliffError::UnitTooLarge)?;
        if self.bytes > MAX_UNIT_BYTES {
            return Err(XliffError::UnitTooLarge);
        }
        Ok(())
    }
}

/// Parse XLIFF 1.2 bytes.
///
/// # Errors
/// Rejects oversize files, too many units, deep nesting, a DOCTYPE or entity
/// declaration, invalid UTF-8, malformed XML and versions other than 1.2.
pub fn parse_xliff(bytes: &[u8]) -> Result<XliffDocument, XliffError> {
    if bytes.len() > MAX_XLIFF_BYTES {
        return Err(XliffError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|e| XliffError::InvalidUtf8(e.to_string()))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    reject_declarations(text)?;
    reject_control_chars(text)?;

    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);

    let mut depth = 0usize;
    let mut version: Option<String> = None;
    let mut seen_xliff = false;
    let mut seen_file = false;
    let mut seen_body = false;
    let mut source_language = String::from("en");
    let mut target_language = String::new();
    let mut section = Section::None;
    let mut unit: Option<UnitBuilder> = None;
    let mut units = Vec::new();
    let mut g_stack: Vec<Option<usize>> = Vec::new();
    let mut alt_trans_depth = 0usize;

    loop {
        let event = reader
            .read_event()
            .map_err(|e| XliffError::Xml(e.to_string()))?;
        match event {
            Event::Start(start) => {
                depth = depth.saturating_add(1);
                if depth > MAX_DEPTH {
                    return Err(XliffError::TooDeep);
                }
                let name = local_name(start.name().into_inner());
                match name {
                    "xliff" => {
                        seen_xliff = true;
                        if let Some(v) = attribute(&reader, &start, "version")? {
                            if v != "1.2" {
                                return Err(XliffError::UnsupportedVersion(v));
                            }
                            version = Some(v);
                        }
                        if let Some(v) = language_attribute(&reader, &start, &["srcLang"])? {
                            source_language = v;
                        }
                        if let Some(v) = language_attribute(&reader, &start, &["trgLang"])? {
                            target_language = v;
                        }
                    }
                    "file" => {
                        seen_file = true;
                        if let Some(v) =
                            language_attribute(&reader, &start, &["source-language", "srcLang"])?
                        {
                            source_language = v;
                        }
                        if let Some(v) =
                            language_attribute(&reader, &start, &["target-language", "trgLang"])?
                        {
                            target_language = v;
                        }
                    }
                    "body" => seen_body = true,
                    "trans-unit" => {
                        if unit.is_some() {
                            return Err(XliffError::Xml("nested trans-unit".to_owned()));
                        }
                        let id = attribute(&reader, &start, "id")?.ok_or(XliffError::MissingId)?;
                        if units.len() >= MAX_UNITS {
                            return Err(XliffError::TooManyUnits);
                        }
                        // A file of an earlier build may name chart words otherwise.
                        let id = coursecraft_course::present_text_id(&id).into_owned();
                        unit = Some(UnitBuilder::new(id));
                    }
                    "alt-trans" => alt_trans_depth = alt_trans_depth.saturating_add(1),
                    "source" if alt_trans_depth == 0 => section = Section::Source,
                    "target" if alt_trans_depth == 0 => {
                        section = Section::Target;
                        begin_target(&reader, &start, unit.as_mut())?;
                    }
                    "g" if alt_trans_depth == 0 => {
                        let id = attribute(&reader, &start, "id")?;
                        g_stack.push(id.as_deref().and_then(run_index));
                    }
                    _ => {}
                }
            }
            Event::Empty(start) => {
                let name = local_name(start.name().into_inner());
                match name {
                    "xliff" => {
                        if let Some(v) = attribute(&reader, &start, "version")? {
                            if v != "1.2" {
                                return Err(XliffError::UnsupportedVersion(v));
                            }
                            version = Some(v);
                        }
                        if let Some(v) = language_attribute(&reader, &start, &["srcLang"])? {
                            source_language = v;
                        }
                        if let Some(v) = language_attribute(&reader, &start, &["trgLang"])? {
                            target_language = v;
                        }
                    }
                    "file" => {
                        if let Some(v) =
                            language_attribute(&reader, &start, &["source-language", "srcLang"])?
                        {
                            source_language = v;
                        }
                        if let Some(v) =
                            language_attribute(&reader, &start, &["target-language", "trgLang"])?
                        {
                            target_language = v;
                        }
                    }
                    "target" if alt_trans_depth == 0 => {
                        begin_target(&reader, &start, unit.as_mut())?;
                    }
                    _ => {}
                }
            }
            Event::End(end) => {
                let name = local_name(end.name().into_inner());
                match name {
                    "alt-trans" => alt_trans_depth = alt_trans_depth.saturating_sub(1),
                    "source" | "target" if alt_trans_depth == 0 => section = Section::None,
                    "g" if alt_trans_depth == 0 => {
                        let _ = g_stack.pop();
                    }
                    "trans-unit" => {
                        if let Some(built) = unit.take() {
                            units.push(finish_unit(built));
                        }
                    }
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            Event::Text(text) => {
                if section != Section::None
                    && let Some(unit) = &mut unit
                {
                    let decoded = text.decode().map_err(|e| XliffError::Xml(e.to_string()))?;
                    let unescaped = quick_xml::escape::unescape(&decoded)
                        .map_err(|e| XliffError::Xml(e.to_string()))?;
                    reject_control_chars(&unescaped)?;
                    append_text(
                        unit,
                        section,
                        g_stack.first().copied().flatten(),
                        &unescaped,
                    )?;
                }
            }
            Event::CData(text) => {
                if section != Section::None
                    && let Some(unit) = &mut unit
                {
                    let decoded = text.decode().map_err(|e| XliffError::Xml(e.to_string()))?;
                    append_text(unit, section, g_stack.first().copied().flatten(), &decoded)?;
                }
            }
            Event::GeneralRef(reference) => {
                if section != Section::None
                    && let Some(unit) = &mut unit
                {
                    let value = resolve_reference(&reference)?;
                    append_text(unit, section, g_stack.first().copied().flatten(), &value)?;
                }
            }
            Event::Eof => break,
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) => {}
            Event::DocType(_) => return Err(XliffError::Doctype),
        }
    }

    if !seen_xliff || !seen_file || !seen_body || version.is_none() {
        return Err(XliffError::MissingStructure);
    }
    if unit.is_some() {
        return Err(XliffError::Xml("unclosed trans-unit".to_owned()));
    }

    Ok(XliffDocument {
        source_language,
        target_language,
        units,
    })
}

fn append_text(
    unit: &mut UnitBuilder,
    section: Section,
    run: Option<usize>,
    text: &str,
) -> Result<(), XliffError> {
    unit.push(text)?;
    match section {
        Section::Source => unit.source.push(text, run),
        Section::Target => unit
            .target
            .get_or_insert_with(ParsedText::default)
            .push(text, run),
        Section::None => {}
    }
    Ok(())
}

pub(crate) fn resolve_reference(
    reference: &quick_xml::events::BytesRef<'_>,
) -> Result<String, XliffError> {
    if let Some(c) = reference
        .resolve_char_ref()
        .map_err(|e| XliffError::Xml(e.to_string()))?
    {
        let value = c.to_string();
        reject_control_chars(&value)?;
        return Ok(value);
    }
    let name = reference
        .decode()
        .map_err(|e| XliffError::Xml(e.to_string()))?;
    match name.as_ref() {
        "lt" => Ok("<".to_owned()),
        "gt" => Ok(">".to_owned()),
        "amp" => Ok("&".to_owned()),
        "apos" => Ok("'".to_owned()),
        "quot" => Ok("\"".to_owned()),
        other => Err(XliffError::Xml(format!("unknown entity &{other};"))),
    }
}

fn language_attribute<B: std::io::BufRead>(
    reader: &Reader<B>,
    start: &BytesStart<'_>,
    names: &[&str],
) -> Result<Option<String>, XliffError> {
    for name in names {
        if let Some(value) = attribute(reader, start, name)? {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

pub(crate) fn attribute<B: std::io::BufRead>(
    reader: &Reader<B>,
    start: &BytesStart<'_>,
    want: &str,
) -> Result<Option<String>, XliffError> {
    for attr in start.attributes() {
        let attr: Attribute<'_> = attr.map_err(|e| XliffError::Xml(e.to_string()))?;
        let key = local_name(attr.key.into_inner());
        if key == want || (want == "xml:space" && key == "space") {
            let value = attr
                .decoded_and_normalized_value(quick_xml::XmlVersion::Implicit1_0, reader.decoder())
                .map_err(|e| XliffError::Xml(e.to_string()))?;
            reject_control_chars(&value)?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

pub(crate) fn local_name(name: &[u8]) -> &str {
    let name = std::str::from_utf8(name).unwrap_or_default();
    name.rsplit(':').next().unwrap_or(name)
}

pub(crate) fn run_index(id: &str) -> Option<usize> {
    id.strip_prefix('r')?.parse::<usize>().ok()
}

fn begin_target(
    reader: &Reader<&[u8]>,
    start: &quick_xml::events::BytesStart<'_>,
    unit: Option<&mut UnitBuilder>,
) -> Result<(), XliffError> {
    let state = attribute(reader, start, "state")?;
    if let Some(unit) = unit {
        unit.target.get_or_insert_with(ParsedText::default);
        if state.is_some() {
            unit.target_state = state;
        }
    }
    Ok(())
}

fn finish_unit(mut built: UnitBuilder) -> XliffUnit {
    built.source.drop_gutter();
    if let Some(target) = &mut built.target {
        target.drop_gutter();
    }
    if built
        .target_state
        .as_deref()
        .is_some_and(is_untranslated_target_state)
        && built
            .target
            .as_ref()
            .is_some_and(|t| t.text() == built.source.text())
    {
        built.target = None;
    }
    XliffUnit {
        id: built.id,
        source: built.source,
        target: built.target,
    }
}

fn is_untranslated_target_state(state: &str) -> bool {
    matches!(
        state.trim().to_ascii_lowercase().as_str(),
        "new" | "needs-translation" | "needs-l10n"
    )
}

pub(crate) fn reject_declarations(text: &str) -> Result<(), XliffError> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("<!doctype") || lower.contains("<!entity") {
        return Err(XliffError::Doctype);
    }
    if outside_cdata(text).contains("]]>") {
        return Err(XliffError::Xml(
            "raw ]]> is not allowed in character data".to_owned(),
        ));
    }
    Ok(())
}

/// `text` with every `<![CDATA[ ... ]]>` section removed. A `]]>` that ends a
/// CDATA section is valid XML; one anywhere else is not.
fn outside_cdata(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("<![CDATA[") {
        out.push_str(before);
        match after.split_once("]]>") {
            Some((_, tail)) => rest = tail,
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

pub(crate) fn reject_control_chars(text: &str) -> Result<(), XliffError> {
    if text
        .chars()
        .any(|c| matches!(c, '\u{0}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}'))
    {
        return Err(XliffError::Xml(
            "control character in XML text".to_owned(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------- applying

/// Apply every usable unit to a copy of `course`.
///
/// Units with no target, a changed source, an unknown id or different
/// placeholders are left alone and listed in the report. The caller must
/// validate the returned course before saving it.
#[must_use]
pub fn apply_xliff(course: &Course, doc: &XliffDocument) -> (Course, ImportReport) {
    let mut out = course.clone();
    let mut report = ImportReport::default();
    for unit in &doc.units {
        apply_unit(&mut out, unit, &doc.source_language, &mut report);
    }
    // Text a copy shares with its component was translated there. Replacing words cannot grow
    // the course, so the size limit cannot be met here.
    let _ = out.sync_components(&course.components, false);
    // target_language stays document metadata. Import has no language opt-in.
    (out, report)
}

/// The XLIFF unit id for a validation issue path such as `/glossary/2`, so an
/// import error can name the unit the translator must fix. `None` when no
/// single unit matches the path.
#[must_use]
pub fn unit_id_for_issue_path(course: &Course, issue_path: &str) -> Option<String> {
    let parts: Vec<&str> = issue_path.strip_prefix('/')?.split('/').collect();
    match parts.as_slice() {
        ["title"] => Some("course/title".to_owned()),
        ["glossary", i] => {
            let entry = course.glossary.get(i.parse::<usize>().ok()?)?;
            Some(format!("glossary/{}/term", entry.id))
        }
        ["menu", "entries", i, ..] => {
            let entry = course
                .menu
                .as_ref()?
                .entries
                .get(i.parse::<usize>().ok()?)?;
            Some(format!("menu/{}/title", entry.id))
        }
        ["player", "buttons", i, ..] => {
            let button = course.player.buttons.get(i.parse::<usize>().ok()?)?;
            Some(format!("player_button/{}/label", button.id))
        }
        ["resources", i] => {
            let resource = course.resources.get(i.parse::<usize>().ok()?)?;
            Some(format!("resource/{}/title", resource.id))
        }
        ["scenes", si, "slides", li, "question", "accepted", ai] => {
            let scene = course.scenes.get(si.parse::<usize>().ok()?)?;
            let slide = scene.slides.get(li.parse::<usize>().ok()?)?;
            accepted_unit(&slide.id, ai)
        }
        ["banks", bi, "slides", li, "question", "accepted", ai] => {
            let bank = course.banks.get(bi.parse::<usize>().ok()?)?;
            let slide = bank.slides.get(li.parse::<usize>().ok()?)?;
            accepted_unit(&slide.id, ai)
        }
        [
            "scenes",
            si,
            "slides",
            li,
            "question",
            "word_bank_distractors",
            ai,
        ] => {
            let scene = course.scenes.get(si.parse::<usize>().ok()?)?;
            let slide = scene.slides.get(li.parse::<usize>().ok()?)?;
            word_bank_distractor_unit(&slide.id, ai)
        }
        [
            "banks",
            bi,
            "slides",
            li,
            "question",
            "word_bank_distractors",
            ai,
        ] => {
            let bank = course.banks.get(bi.parse::<usize>().ok()?)?;
            let slide = bank.slides.get(li.parse::<usize>().ok()?)?;
            word_bank_distractor_unit(&slide.id, ai)
        }
        ["scenes", si, "slides", li, "question", "word_bank_text", ai] => {
            let scene = course.scenes.get(si.parse::<usize>().ok()?)?;
            let slide = scene.slides.get(li.parse::<usize>().ok()?)?;
            word_bank_text_unit(&slide.id, ai)
        }
        ["banks", bi, "slides", li, "question", "word_bank_text", ai] => {
            let bank = course.banks.get(bi.parse::<usize>().ok()?)?;
            let slide = bank.slides.get(li.parse::<usize>().ok()?)?;
            word_bank_text_unit(&slide.id, ai)
        }
        _ => None,
    }
}

fn accepted_unit(slide_id: &str, index: &str) -> Option<String> {
    let index: usize = index.parse().ok()?;
    Some(format!("slide/{slide_id}/question/accepted/{index}"))
}

/// Validation reports a word bank sentence issue per blank
/// (`word_bank_text/{blank index}`), but the sentence is one XLIFF unit.
fn word_bank_text_unit(slide_id: &str, index: &str) -> Option<String> {
    index.parse::<usize>().ok()?;
    Some(format!("slide/{slide_id}/question/word_bank_text"))
}

fn word_bank_distractor_unit(slide_id: &str, index: &str) -> Option<String> {
    let index: usize = index.parse().ok()?;
    Some(format!(
        "slide/{slide_id}/question/word_bank_distractors/{index}"
    ))
}

/// Whether `source` is what the untouched built-in label `id` read when the
/// file was exported: the English text, or the label in the file's source
/// language. The course may show another one now, because its language was
/// changed or the label was translated since.
pub(crate) fn is_earlier_label_default(
    course: &Course,
    id: &str,
    source: &str,
    source_language: &str,
) -> bool {
    let Some(key) = id.strip_prefix("chrome/") else {
        return false;
    };
    !course.strings.contains_key(key)
        && [None, Some(source_language)].into_iter().any(|language| {
            player_label(language, key).is_some_and(|label| same_source(source, label))
        })
}

fn apply_unit(
    course: &mut Course,
    unit: &XliffUnit,
    source_language: &str,
    report: &mut ImportReport,
) {
    let Some(current) = current_text(course, &unit.id) else {
        report.unknown_ids.push(unit.id.clone());
        return;
    };
    let source = unit.source.text();
    if !same_source(&source, &current)
        && !is_earlier_label_default(course, &unit.id, &source, source_language)
    {
        report.source_changed.push(unit.id.clone());
        return;
    }
    let Some(target) = &unit.target else {
        report.missing_target.push(unit.id.clone());
        return;
    };
    if target.is_blank() {
        report.missing_target.push(unit.id.clone());
        return;
    }
    let target_text = target.text();
    if !placeholders_match(&source, &target_text, unit.id.starts_with("chrome/")) {
        report.placeholder_mismatch.push(unit.id.clone());
        return;
    }
    if unit.id.ends_with("/question/word_bank_text") && !same_blanks(&source, &target_text) {
        report.placeholder_mismatch.push(unit.id.clone());
        return;
    }
    if exceeds_chart_limit(course, &unit.id, &target_text) {
        report.too_long.push(unit.id.clone());
        return;
    }
    if !set_text(course, &unit.id, target) {
        report.unknown_ids.push(unit.id.clone());
        return;
    }
    report.applied = report.applied.saturating_add(1);
}

/// Whether `text` is longer than the chart field `unit_id` may hold.
pub(crate) fn exceeds_chart_limit(course: &Course, unit_id: &str, text: &str) -> bool {
    // Most texts are no chart's: only one that could be too long is looked up.
    let affix = unit_id.ends_with("/prefix") || unit_id.ends_with("/suffix");
    if !affix && text.len() <= coursecraft_course::CHART_MAX_LABEL_BYTES {
        return false;
    }
    coursecraft_course::strings::chart_unit_limit(course, unit_id).is_some_and(
        |(max_bytes, max_chars)| {
            text.len() > max_bytes || max_chars.is_some_and(|max| text.chars().count() > max)
        },
    )
}

fn current_text(course: &Course, id: &str) -> Option<String> {
    if id == "course/title" {
        return Some(course.title.clone());
    }
    if let Some(key) = id.strip_prefix("chrome/") {
        return CHROME_STRINGS
            .iter()
            .any(|(k, _)| *k == key)
            .then(|| course.chrome_string(key).to_owned());
    }
    if let Some(rest) = id.strip_prefix("scene/")
        && let Some(scene_id) = rest.strip_suffix("/title")
    {
        return course
            .scenes
            .iter()
            .find(|scene| scene.id == scene_id)
            .map(|scene| scene.title.clone());
    }
    if let Some(rest) = id.strip_prefix("glossary/") {
        if let Some(glossary_id) = rest.strip_suffix("/term") {
            return course
                .glossary
                .iter()
                .find(|entry| entry.id == glossary_id)
                .map(|entry| entry.term.clone());
        }
        if let Some(glossary_id) = rest.strip_suffix("/definition") {
            return course
                .glossary
                .iter()
                .find(|entry| entry.id == glossary_id)
                .map(|entry| entry.definition.clone());
        }
        return None;
    }
    if let Some(rest) = id.strip_prefix("menu/")
        && let Some(entry_id) = rest.strip_suffix("/title")
    {
        return course
            .menu
            .as_ref()?
            .entries
            .iter()
            .find(|entry| entry.id == entry_id)
            .map(|entry| entry.title.clone());
    }
    if let Some(rest) = id.strip_prefix("player_button/")
        && let Some(button_id) = rest.strip_suffix("/label")
    {
        let mut buttons = course.player.buttons.iter();
        return buttons
            .find(|button| button.id == button_id)
            .map(|button| button.label.clone());
    }
    if let Some(rest) = id.strip_prefix("resource/")
        && let Some(resource_id) = rest.strip_suffix("/title")
    {
        return course
            .resources
            .iter()
            .find(|resource| resource.id == resource_id)
            .map(|resource| resource.title.clone());
    }
    if let Some(rest) = id.strip_prefix("master/") {
        let (master_id, field) = rest.split_once('/')?;
        let master = course
            .masters
            .iter()
            .find(|master| master.id == master_id)?;
        return slide_text(master, field);
    }
    if let Some(rest) = id.strip_prefix("component/") {
        let (component_id, field) = rest.split_once('/')?;
        return slide_text(course.component(component_id)?, field);
    }
    let rest = id.strip_prefix("slide/")?;
    let (slide_id, field) = rest.split_once('/')?;
    let slide = course.play_slide(slide_id)?;
    slide_text(slide, field)
}

fn slide_text(slide: &coursecraft_course::Slide, field: &str) -> Option<String> {
    if field == "title" {
        return Some(slide.title.clone());
    }
    if field == "notes" {
        return Some(slide.notes.clone());
    }
    if let Some(object_field) = field.strip_prefix("object/") {
        let (object_id, field) = object_field.split_once('/')?;
        let (object, _) = slide.object(object_id)?;
        return object_text(object, field);
    }
    let question = slide.question.as_ref()?;
    if field == "question/prompt" {
        return Some(question.prompt.clone());
    }
    if let Some(choice_id) = field
        .strip_prefix("question/choice/")
        .and_then(|rest| rest.strip_suffix("/picture/alt"))
    {
        return question
            .choices
            .iter()
            .find(|choice| choice.id == choice_id)
            .and_then(|choice| choice.picture.as_ref())
            .map(|picture| picture.alt.clone());
    }
    if let Some(choice_id) = field.strip_prefix("question/choice/") {
        return question
            .choices
            .iter()
            .find(|choice| choice.id == choice_id)
            .map(|choice| choice.text.clone());
    }
    if let Some(index) = field.strip_prefix("question/accepted/") {
        let index = index.parse::<usize>().ok()?;
        return question.accepted.get(index).cloned();
    }
    if field == "question/word_bank_text" {
        return Some(question.word_bank_text.clone());
    }
    if let Some(index) = field.strip_prefix("question/word_bank_distractors/") {
        let index = index.parse::<usize>().ok()?;
        return question.word_bank_distractors.get(index).cloned();
    }
    if let Some(region_id) = field.strip_prefix("question/region/") {
        return question
            .regions
            .iter()
            .find(|region| region.id == region_id)
            .map(|region| region.label.clone());
    }
    let pair_field = field.strip_prefix("question/pair/")?;
    let (pair_id, side) = pair_field.split_once('/')?;
    let pair = question.pairs.iter().find(|pair| pair.id == pair_id)?;
    match side {
        "left" => Some(pair.left.clone()),
        "right" => Some(pair.right.clone()),
        _ => None,
    }
}

fn push_chart_units<'a>(units: &mut Vec<ExportUnit<'a>>, prefix: &str, kind: &'a ObjectKind) {
    let ObjectKind::Chart {
        title,
        category_axis_title,
        value_axis_title,
        prefix: val_prefix,
        suffix: val_suffix,
        categories,
        series,
        ..
    } = kind
    else {
        return;
    };
    for (field, opt_text) in [
        ("title", title),
        ("category_axis_title", category_axis_title),
        ("value_axis_title", value_axis_title),
        ("prefix", val_prefix),
        ("suffix", val_suffix),
    ] {
        if let Some(text) = opt_text
            && !text.is_empty()
        {
            units.push(ExportUnit {
                id: format!("{prefix}/{field}"),
                text,
                runs: None,
            });
        }
    }
    for (index, label) in categories.iter().enumerate() {
        if !label.is_empty() {
            units.push(ExportUnit {
                id: format!("{prefix}/categories/{index}"),
                text: label,
                runs: None,
            });
        }
    }
    for (index, item) in series.iter().enumerate() {
        if !item.name.is_empty() {
            units.push(ExportUnit {
                id: format!("{prefix}/series/{index}/name"),
                text: &item.name,
                runs: None,
            });
        }
    }
}

fn chart_text(kind: &ObjectKind, field: &str) -> Option<String> {
    let ObjectKind::Chart {
        title,
        category_axis_title,
        value_axis_title,
        prefix,
        suffix,
        categories,
        series,
        ..
    } = kind
    else {
        return None;
    };
    if let Some(rest) = field.strip_prefix("categories/") {
        let index: usize = rest.parse().ok()?;
        return categories.get(index).cloned();
    }
    if let Some(rest) = field
        .strip_prefix("series/")
        .and_then(|rest| rest.strip_suffix("/name"))
    {
        let index: usize = rest.parse().ok()?;
        return series.get(index).map(|item| item.name.clone());
    }
    match field {
        "title" => title.clone(),
        "category_axis_title" => category_axis_title.clone(),
        "value_axis_title" => value_axis_title.clone(),
        "prefix" => prefix.clone(),
        "suffix" => suffix.clone(),
        _ => None,
    }
}

fn set_chart_text(kind: &mut ObjectKind, field: &str, target: &ParsedText) -> bool {
    let ObjectKind::Chart {
        title,
        category_axis_title,
        value_axis_title,
        prefix,
        suffix,
        categories,
        series,
        ..
    } = kind
    else {
        return false;
    };
    if let Some(rest) = field.strip_prefix("categories/") {
        let Ok(index) = rest.parse::<usize>() else {
            return false;
        };
        let Some(label) = categories.get_mut(index) else {
            return false;
        };
        *label = target.text();
        return true;
    }
    if let Some(rest) = field
        .strip_prefix("series/")
        .and_then(|rest| rest.strip_suffix("/name"))
    {
        let Ok(index) = rest.parse::<usize>() else {
            return false;
        };
        let Some(item) = series.get_mut(index) else {
            return false;
        };
        item.name = target.text();
        return true;
    }
    let slot = match field {
        "title" => title,
        "category_axis_title" => category_axis_title,
        "value_axis_title" => value_axis_title,
        "prefix" => prefix,
        "suffix" => suffix,
        _ => return false,
    };
    if slot.is_some() {
        *slot = Some(target.text());
        true
    } else {
        false
    }
}

fn table_text(kind: &ObjectKind, rest: &str) -> Option<String> {
    let (row, column) = rest.split_once('/')?;
    let row: usize = row.parse().ok()?;
    let column: usize = column.parse().ok()?;
    let ObjectKind::Table { rows, .. } = kind else {
        return None;
    };
    let cell = rows.get(row)?.cells.get(column)?;
    Some(if cell.runs.is_empty() {
        cell.text.clone()
    } else {
        cell.runs.iter().map(|run| run.text.as_str()).collect()
    })
}

fn object_text(object: &Object, field: &str) -> Option<String> {
    if let Some(rest) = field
        .strip_prefix("table/")
        .and_then(|rest| rest.strip_suffix("/text"))
    {
        return table_text(&object.kind, rest);
    }
    if let Some(text) = chart_text(&object.kind, field) {
        return Some(text);
    }
    if field == "title" {
        return match &object.kind {
            ObjectKind::Marker { title, .. } => Some(title.clone()),
            _ => None,
        };
    }
    if field == "body" {
        return match &object.kind {
            ObjectKind::Marker { body, runs, .. } => {
                if runs.is_empty() {
                    Some(body.clone())
                } else {
                    Some(runs.iter().map(|run| run.text.as_str()).collect())
                }
            }
            _ => None,
        };
    }
    if field == "text" {
        return match &object.kind {
            ObjectKind::Text { text, runs, .. } => {
                if runs.is_empty() {
                    Some(text.clone())
                } else {
                    Some(runs.iter().map(|run| run.text.as_str()).collect())
                }
            }
            ObjectKind::Shape {
                text: Some(text), ..
            }
            | ObjectKind::Path {
                path:
                    coursecraft_course::Path {
                        text: Some(text), ..
                    },
            } => {
                if text.runs.is_empty() {
                    Some(text.text.clone())
                } else {
                    Some(text.runs.iter().map(|run| run.text.as_str()).collect())
                }
            }
            _ => None,
        };
    }
    if field == "label" {
        return match &object.kind {
            ObjectKind::Button { label, .. }
            | ObjectKind::Checkbox { label, .. }
            | ObjectKind::Hotspot { label, .. } => Some(label.clone()),
            _ => None,
        };
    }
    if field == "placeholder" {
        return match &object.kind {
            ObjectKind::TextEntry { placeholder, .. } => Some(placeholder.clone()),
            _ => None,
        };
    }
    if let Some(rest) = field
        .strip_prefix("options/")
        .and_then(|rest| rest.strip_suffix("/label"))
    {
        let index: usize = rest.parse().ok()?;
        let ObjectKind::RadioGroup { options, .. } = &object.kind else {
            return None;
        };
        return options.get(index).map(|option| option.label.clone());
    }
    if field == "alt" {
        return match &object.kind {
            ObjectKind::Image { alt, .. } => Some(alt.clone()),
            _ => None,
        };
    }
    if field == "description" {
        return object.description.clone();
    }
    if let Some(rest) = field.strip_prefix("state/") {
        if let Some(before_text) = rest.strip_suffix("/text") {
            if let Some((state_name, extra_id)) = before_text.rsplit_once("/extra/") {
                let extra = object
                    .states
                    .iter()
                    .find(|state| state.name == state_name)?
                    .extras
                    .iter()
                    .find(|extra| extra.id == extra_id)?;
                return match &extra.kind {
                    StateExtraKind::Text { text, runs, .. } => Some(runs_or_plain_text(text, runs)),
                    StateExtraKind::Shape {
                        text: Some(shape_text),
                        ..
                    }
                    | StateExtraKind::Path {
                        path:
                            coursecraft_course::Path {
                                text: Some(shape_text),
                                ..
                            },
                    } => Some(runs_or_plain_text(&shape_text.text, &shape_text.runs)),
                    _ => None,
                };
            }
            return object
                .states
                .iter()
                .find(|state| state.name == before_text)
                .and_then(|state| match &state.runs {
                    Some(runs) if !runs.is_empty() => {
                        Some(runs.iter().map(|run| run.text.as_str()).collect())
                    }
                    _ => state.text.clone(),
                });
        }
        if let Some(state_name) = rest.strip_suffix("/description") {
            return object
                .states
                .iter()
                .find(|state| state.name == state_name)
                .and_then(|state| state.description.clone());
        }
        if let Some(before_alt) = rest.strip_suffix("/alt")
            && let Some((state_name, extra_id)) = before_alt.rsplit_once("/extra/")
        {
            let extra = object
                .states
                .iter()
                .find(|state| state.name == state_name)?
                .extras
                .iter()
                .find(|extra| extra.id == extra_id)?;
            if let StateExtraKind::Image { alt, .. } = &extra.kind {
                return Some(alt.clone());
            }
        }
    }
    None
}

fn runs_or_plain_text(text: &str, runs: &[TextRun]) -> String {
    if runs.is_empty() {
        text.to_owned()
    } else {
        runs.iter().map(|run| run.text.as_str()).collect()
    }
}

pub(crate) fn set_text(course: &mut Course, id: &str, target: &ParsedText) -> bool {
    if id == "course/title" {
        course.title = target.text();
        return true;
    }
    if let Some(key) = id.strip_prefix("chrome/") {
        let Some(default) = course.chrome_default(key) else {
            return false;
        };
        let text = target.text();
        if text == default {
            course.strings.remove(key);
        } else {
            course.strings.insert(key.to_owned(), text);
        }
        return true;
    }
    if let Some(rest) = id.strip_prefix("scene/")
        && let Some(scene_id) = rest.strip_suffix("/title")
    {
        let Some(scene) = course.scenes.iter_mut().find(|scene| scene.id == scene_id) else {
            return false;
        };
        scene.title = target.text();
        return true;
    }
    if let Some(rest) = id.strip_prefix("glossary/") {
        if let Some(glossary_id) = rest.strip_suffix("/term") {
            let Some(entry) = course
                .glossary
                .iter_mut()
                .find(|entry| entry.id == glossary_id)
            else {
                return false;
            };
            entry.term = target.text();
            return true;
        }
        if let Some(glossary_id) = rest.strip_suffix("/definition") {
            let Some(entry) = course
                .glossary
                .iter_mut()
                .find(|entry| entry.id == glossary_id)
            else {
                return false;
            };
            entry.definition = target.text();
            return true;
        }
        return false;
    }
    if let Some(rest) = id.strip_prefix("menu/")
        && let Some(entry_id) = rest.strip_suffix("/title")
    {
        let mut entries = course.menu.iter_mut().flat_map(|menu| &mut menu.entries);
        let Some(entry) = entries.find(|entry| entry.id == entry_id) else {
            return false;
        };
        entry.title = target.text();
        return true;
    }
    if let Some(rest) = id.strip_prefix("player_button/")
        && let Some(button_id) = rest.strip_suffix("/label")
    {
        let mut buttons = course.player.buttons.iter_mut();
        let Some(button) = buttons.find(|button| button.id == button_id) else {
            return false;
        };
        button.label = target.text();
        return true;
    }
    if let Some(rest) = id.strip_prefix("resource/")
        && let Some(resource_id) = rest.strip_suffix("/title")
    {
        let Some(resource) = course
            .resources
            .iter_mut()
            .find(|resource| resource.id == resource_id)
        else {
            return false;
        };
        resource.title = target.text();
        return true;
    }
    if let Some(rest) = id.strip_prefix("master/") {
        let Some((master_id, field)) = rest.split_once('/') else {
            return false;
        };
        let Some(master) = course
            .masters
            .iter_mut()
            .find(|master| master.id == master_id)
        else {
            return false;
        };
        return set_slide_text(master, field, target);
    }
    if let Some(rest) = id.strip_prefix("component/") {
        let Some((component_id, field)) = rest.split_once('/') else {
            return false;
        };
        let Some(component) = course.components.iter_mut().find(|c| c.id == component_id) else {
            return false;
        };
        return set_slide_text(component, field, target);
    }
    let Some(rest) = id.strip_prefix("slide/") else {
        return false;
    };
    let Some((slide_id, field)) = rest.split_once('/') else {
        return false;
    };
    let Some(slide) = course.slide_mut(slide_id) else {
        return false;
    };
    set_slide_text(slide, field, target)
}

fn set_slide_text(slide: &mut coursecraft_course::Slide, field: &str, target: &ParsedText) -> bool {
    if field == "title" {
        slide.title = target.text();
        return true;
    }
    if field == "notes" {
        slide.notes = target.text();
        return true;
    }
    if let Some(object_field) = field.strip_prefix("object/") {
        let Some((object_id, field)) = object_field.split_once('/') else {
            return false;
        };
        let Some(object) = object_mut(slide, object_id) else {
            return false;
        };
        return set_object_text(object, field, target);
    }
    let Some(question) = slide.question.as_mut() else {
        return false;
    };
    if field == "question/prompt" {
        question.prompt = target.text();
        return true;
    }
    if let Some(choice_id) = field
        .strip_prefix("question/choice/")
        .and_then(|rest| rest.strip_suffix("/picture/alt"))
    {
        let Some(choice) = question
            .choices
            .iter_mut()
            .find(|choice| choice.id == choice_id)
        else {
            return false;
        };
        let Some(picture) = choice.picture.as_mut() else {
            return false;
        };
        picture.alt = target.text();
        return true;
    }
    if let Some(choice_id) = field.strip_prefix("question/choice/") {
        let Some(choice) = question
            .choices
            .iter_mut()
            .find(|choice| choice.id == choice_id)
        else {
            return false;
        };
        choice.text = target.text();
        return true;
    }
    if let Some(index) = field.strip_prefix("question/accepted/") {
        let Ok(index) = index.parse::<usize>() else {
            return false;
        };
        let Some(answer) = question.accepted.get_mut(index) else {
            return false;
        };
        *answer = target.text();
        return true;
    }
    if field == "question/word_bank_text" {
        question.word_bank_text = target.text();
        return true;
    }
    if let Some(index) = field.strip_prefix("question/word_bank_distractors/") {
        let Ok(index) = index.parse::<usize>() else {
            return false;
        };
        let Some(word) = question.word_bank_distractors.get_mut(index) else {
            return false;
        };
        *word = target.text();
        return true;
    }
    if let Some(region_id) = field.strip_prefix("question/region/") {
        let Some(region) = question
            .regions
            .iter_mut()
            .find(|region| region.id == region_id)
        else {
            return false;
        };
        region.label = target.text().trim().chars().take(200).collect();
        return true;
    }
    let Some(pair_field) = field.strip_prefix("question/pair/") else {
        return false;
    };
    let Some((pair_id, side)) = pair_field.split_once('/') else {
        return false;
    };
    let Some(pair) = question.pairs.iter_mut().find(|pair| pair.id == pair_id) else {
        return false;
    };
    match side {
        "left" => pair.left = target.text(),
        "right" => pair.right = target.text(),
        _ => return false,
    }
    true
}

fn object_mut<'a>(slide: &'a mut coursecraft_course::Slide, id: &str) -> Option<&'a mut Object> {
    if let Some(index) = slide.objects.iter().position(|object| object.id == id) {
        return slide.objects.get_mut(index);
    }
    for layer in &mut slide.layers {
        if let Some(index) = layer.objects.iter().position(|object| object.id == id) {
            return layer.objects.get_mut(index);
        }
    }
    None
}

fn set_object_text(object: &mut Object, field: &str, target: &ParsedText) -> bool {
    if let Some(rest) = field
        .strip_prefix("table/")
        .and_then(|rest| rest.strip_suffix("/text"))
    {
        let Some((row, column)) = rest.split_once('/') else {
            return false;
        };
        let (Ok(row), Ok(column)) = (row.parse::<usize>(), column.parse::<usize>()) else {
            return false;
        };
        let ObjectKind::Table { rows, .. } = &mut object.kind else {
            return false;
        };
        let Some(cell) = rows
            .get_mut(row)
            .and_then(|line| line.cells.get_mut(column))
        else {
            return false;
        };
        apply_parsed_text_to_runs(&mut cell.text, &mut cell.runs, &mut cell.paragraphs, target);
        return true;
    }
    if field == "text" {
        let (text, runs, paragraphs) = match &mut object.kind {
            ObjectKind::Text {
                text,
                runs,
                paragraphs,
                ..
            } => (text, runs, paragraphs),
            ObjectKind::Shape {
                text: Some(text), ..
            }
            | ObjectKind::Path {
                path:
                    coursecraft_course::Path {
                        text: Some(text), ..
                    },
            } => (&mut text.text, &mut text.runs, &mut text.paragraphs),
            _ => return false,
        };
        apply_parsed_text_to_runs(text, runs, paragraphs, target);
        return true;
    }
    if set_chart_text(&mut object.kind, field, target) {
        return true;
    }
    if field == "title" {
        let title = match &mut object.kind {
            ObjectKind::Marker { title, .. } => title,
            _ => return false,
        };
        *title = target.text();
        return true;
    }
    if field == "body" {
        let ObjectKind::Marker {
            body,
            runs,
            paragraphs,
            ..
        } = &mut object.kind
        else {
            return false;
        };
        apply_parsed_text_to_runs(body, runs, paragraphs, target);
        return true;
    }
    if field == "label" {
        if let ObjectKind::Button { label, .. }
        | ObjectKind::Checkbox { label, .. }
        | ObjectKind::Hotspot { label, .. } = &mut object.kind
        {
            *label = target.text();
            return true;
        }
        return false;
    }
    if field == "placeholder" {
        if let ObjectKind::TextEntry { placeholder, .. } = &mut object.kind {
            *placeholder = target.text();
            return true;
        }
        return false;
    }
    if let Some(rest) = field
        .strip_prefix("options/")
        .and_then(|rest| rest.strip_suffix("/label"))
    {
        let Some(index) = rest.parse::<usize>().ok() else {
            return false;
        };
        let ObjectKind::RadioGroup { options, .. } = &mut object.kind else {
            return false;
        };
        let Some(option) = options.get_mut(index) else {
            return false;
        };
        option.label = target.text();
        return true;
    }
    if field == "alt" {
        if let ObjectKind::Image { alt, .. } = &mut object.kind {
            *alt = target.text();
            return true;
        }
        return false;
    }
    if field == "description" {
        if object.description.is_some() {
            object.description = Some(target.text());
            return true;
        }
        return false;
    }
    if let Some(rest) = field.strip_prefix("state/") {
        if let Some(before_text) = rest.strip_suffix("/text") {
            if let Some((state_name, extra_id)) = before_text.rsplit_once("/extra/")
                && let Some(state) = object
                    .states
                    .iter_mut()
                    .find(|state| state.name == state_name)
                && let Some(extra) = state.extras.iter_mut().find(|e| e.id == extra_id)
            {
                return match &mut extra.kind {
                    StateExtraKind::Text {
                        text,
                        runs,
                        paragraphs,
                        ..
                    } => {
                        apply_parsed_text_to_runs(text, runs, paragraphs, target);
                        true
                    }
                    StateExtraKind::Shape {
                        text: Some(shape_text),
                        ..
                    }
                    | StateExtraKind::Path {
                        path:
                            coursecraft_course::Path {
                                text: Some(shape_text),
                                ..
                            },
                    } => {
                        apply_parsed_text_to_runs(
                            &mut shape_text.text,
                            &mut shape_text.runs,
                            &mut shape_text.paragraphs,
                            target,
                        );
                        true
                    }
                    _ => false,
                };
            }
            if let Some(state) = object
                .states
                .iter_mut()
                .find(|state| state.name == before_text)
            {
                let has_runs = state.runs.as_ref().is_some_and(|r| !r.is_empty());
                if state.text.is_none() && !has_runs {
                    return false;
                }
                let target_has_groups = target.segments.iter().any(|segment| segment.run.is_some());
                let old_text = runs_or_plain_text(
                    state.text.as_deref().unwrap_or(""),
                    state.runs.as_deref().unwrap_or(&[]),
                );
                let new_text = target.text();
                if let Some(paragraphs) = &mut state.paragraphs {
                    *paragraphs = align_paragraphs(&old_text, paragraphs, &new_text);
                }
                state.text = Some(new_text);
                if target_has_groups || has_runs {
                    let formatting = state.runs.clone().unwrap_or_default();
                    state.runs = Some(rebuild_runs(&formatting, target));
                }
                return true;
            }
        }
        if let Some(state_name) = rest.strip_suffix("/description") {
            let Some(description) = object
                .states
                .iter_mut()
                .find(|state| state.name == state_name)
                .and_then(|state| state.description.as_mut())
            else {
                return false;
            };
            *description = target.text();
            return true;
        }
        if let Some(before_alt) = rest.strip_suffix("/alt")
            && let Some((state_name, extra_id)) = before_alt.rsplit_once("/extra/")
            && let Some(state) = object
                .states
                .iter_mut()
                .find(|state| state.name == state_name)
            && let Some(extra) = state.extras.iter_mut().find(|e| e.id == extra_id)
            && let StateExtraKind::Image { alt, .. } = &mut extra.kind
        {
            *alt = target.text();
            return true;
        }
    }
    false
}

fn apply_parsed_text_to_runs(
    text: &mut String,
    runs: &mut Vec<TextRun>,
    paragraphs: &mut Vec<Paragraph>,
    target: &ParsedText,
) {
    let has_runs = !runs.is_empty();
    let target_has_groups = target.segments.iter().any(|segment| segment.run.is_some());
    let formatting: Vec<TextRun> = runs.clone();
    let old_text = runs_or_plain_text(text, runs);
    let new_text = target.text();
    *paragraphs = align_paragraphs(&old_text, paragraphs, &new_text);
    *text = new_text;
    if target_has_groups || has_runs {
        *runs = rebuild_runs(&formatting, target);
    }
}

fn rebuild_runs(formatting: &[TextRun], target: &ParsedText) -> Vec<TextRun> {
    let mut new_runs = Vec::with_capacity(target.segments.len());
    for segment in &target.segments {
        let mut run = segment
            .run
            .and_then(|index| formatting.get(index))
            .cloned()
            .unwrap_or_else(|| TextRun {
                weight: None,
                text: String::new(),
                bold: None,
                italic: None,
                underline: None,
                size: None,
                color: None,
                link: None,
                font: None,
                strikethrough: None,
                baseline: None,
                letter_spacing: None,
                highlight: None,
                shadow: None,
                caps: None,
                underline_style: None,
                underline_color: None,
            });
        run.text = segment.text.clone();
        new_runs.push(run);
    }
    new_runs
}

pub(crate) fn placeholders_match(source: &str, target: &str, braces: bool) -> bool {
    if percent_placeholders(source) != percent_placeholders(target) {
        return false;
    }
    if braces && brace_placeholders(source) != brace_placeholders(target) {
        return false;
    }
    true
}

/// Answers are kept by blank and word number, so a translated word-bank sentence
/// must parse cleanly and keep the same number of `{blank}` placeholders.
pub(crate) fn same_blanks(source: &str, text: &str) -> bool {
    let count = |sentence: &str| {
        coursecraft_course::word_bank_segments(sentence)
            .ok()
            .map(|segments| {
                segments
                    .iter()
                    .filter(|s| matches!(s, coursecraft_course::WordBankSegment::Blank(_)))
                    .count()
            })
    };
    matches!((count(source), count(text)), (Some(a), Some(b)) if a == b)
}

/// Every `%name%` reference in `text` with its number format, sorted, with repeats kept. A literal `%%`
/// is skipped. A `%` that opens nothing (such as the sign in "100% of %name%")
/// is a plain character: the scan moves on one byte, as the player does.
fn percent_placeholders(text: &str) -> Vec<String> {
    let mut list = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes.get(i) != Some(&b'%') {
            i = i.saturating_add(1);
            continue;
        }
        if bytes.get(i.saturating_add(1)) == Some(&b'%') {
            i = i.saturating_add(2);
            continue;
        }
        if let Some((_, next)) = coursecraft_course::parse_variable_reference_at(text, i) {
            list.push(text.get(i..next).unwrap_or_default().to_owned());
            i = next;
        } else {
            i = i.saturating_add(1);
        }
    }
    list.sort();
    list
}

/// Every `{name}` reference in `text`, sorted, with repeats kept.
fn brace_placeholders(text: &str) -> Vec<String> {
    let mut set = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(after) = rest.get(open.saturating_add(1)..) else {
            break;
        };
        let Some(close) = after.find('}') else {
            break;
        };
        if let Some(name) = after.get(..close)
            && !name.is_empty()
        {
            set.push(name.to_owned());
        }
        rest = after.get(close.saturating_add(1)..).unwrap_or_default();
    }
    set.sort();
    set
}
