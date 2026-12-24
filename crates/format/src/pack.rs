//! Theme packs (`.cctheme`, `docs/spec/theme-pack.md`): the `.ccraft` container plus one
//! `theme.json`. A pack is read as hostile, with tighter limits than a course.

use std::collections::HashSet;
use std::io::{Cursor, Read, Seek, Write as _};
use std::path::Path;

use coursecraft_course::{
    Course, Issue, PACK_FORMAT_VERSION, PackDescription, Severity, pack_variant_issues,
    theme_pack_course_issues, theme_pack_media_keys,
};
use serde_json::Value as Json;

use crate::{FormatError, Limits, is_safe_relative_path, read_entries, zip_options_for};

/// The file name extension of a theme pack.
pub const PACK_EXTENSION: &str = "cctheme";
/// The entry that describes a pack.
pub const PACK_DESCRIPTION_FILE: &str = "theme.json";
/// Entries, total size and single entry size of a pack.
pub const PACK_LIMITS: Limits = Limits {
    max_entries: 500,
    max_total_bytes: 256 * 1024 * 1024,
    max_entry_bytes: 64 * 1024 * 1024,
};
/// Largest `theme.json`.
pub const MAX_PACK_DESCRIPTION_BYTES: usize = 256 * 1024;
/// Largest `course.json` of a pack.
pub const MAX_PACK_COURSE_BYTES: usize = 16 * 1024 * 1024;

/// A theme pack: its description, the course part that holds the look, and the media.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemePack {
    pub description: PackDescription,
    pub course: Course,
    /// Media relative to `media/`.
    pub media: Vec<(String, Vec<u8>)>,
}

/// Why a pack could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// The file has no `theme.json`.
    #[error("this is not a theme pack: it has no theme.json")]
    NotAThemePack,
    /// The pack was made by a newer version of the app.
    #[error(
        "this theme pack needs a newer version of CourseCraft (pack format {0}, this version reads {PACK_FORMAT_VERSION})"
    )]
    NewerVersion(u64),
    /// `theme.json` cannot be used.
    #[error("theme.json: {0}")]
    Description(String),
    /// More slide masters, designs or templates than a pack may hold.
    #[error("the theme pack holds too many {0}")]
    TooMany(&'static str),
    /// The checker found errors, so nothing was written.
    #[error("the theme pack has errors: {}", first_error(.0))]
    Refused(Vec<Issue>),
    /// The container is damaged, unsafe or too big.
    #[error(transparent)]
    Format(#[from] FormatError),
}

fn first_error(issues: &[Issue]) -> String {
    issues
        .iter()
        .find(|i| i.severity == Severity::Error)
        .map_or_else(String::new, |i| format!("{}: {}", i.path, i.message))
}

/// Whether `path` names a theme pack (any letter case).
#[must_use]
pub fn is_theme_pack_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(PACK_EXTENSION))
}

/// Whether the archive `reader` holds a theme pack, whatever its file is called. Only
/// the list of entries is read.
#[must_use]
pub fn holds_theme_pack(reader: impl Read + Seek) -> bool {
    zip::ZipArchive::new(reader)
        .is_ok_and(|zip| zip.index_for_name(PACK_DESCRIPTION_FILE).is_some())
}

/// A new stable pack id: letters, digits and `-`.
///
/// # Errors
/// Returns [`PackError`] when the system gives no random numbers.
pub fn new_pack_id() -> Result<String, PackError> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes)
        .map_err(|e| PackError::Description(format!("no random id: {e}")))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("pack-{hex}"))
}

/// Parse `theme.json`. The version is read first, so a newer pack says so even when
/// the rest has changed shape.
fn read_description(bytes: &[u8]) -> Result<PackDescription, PackError> {
    if bytes.len() > MAX_PACK_DESCRIPTION_BYTES {
        return Err(FormatError::EntryTooLarge(PACK_DESCRIPTION_FILE.to_owned()).into());
    }
    let bad = |e: serde_json::Error| PackError::Description(e.to_string());
    let value: Json = serde_json::from_slice(bytes).map_err(bad)?;
    // A JSON array would otherwise be read as the fields in order.
    let Some(map) = value.as_object() else {
        return Err(PackError::Description("must be an object".to_owned()));
    };
    let version = map
        .get("format_version")
        .and_then(Json::as_u64)
        .ok_or_else(|| PackError::Description("has no format_version".to_owned()))?;
    if version > u64::from(PACK_FORMAT_VERSION) {
        return Err(PackError::NewerVersion(version));
    }
    if map
        .get("variants")
        .and_then(Json::as_array)
        .is_some_and(|v| {
            v.iter()
                .any(|v| !v.is_object() || !v.get("colors").is_some_and(Json::is_object))
        })
    {
        return Err(PackError::Description(
            "a variant and its colors must be objects".to_owned(),
        ));
    }
    let mut description: PackDescription = serde_json::from_value(value).map_err(bad)?;
    description.clean();
    match description.problems().into_iter().next() {
        Some(problem) => Err(PackError::Description(format!(
            "{}: {}",
            problem.path, problem.message
        ))),
        None => Ok(description),
    }
}

/// Read a theme pack from memory.
///
/// The course part is parsed but not checked: see [`check_theme_pack`].
///
/// # Errors
/// Returns [`PackError`] for a file that is not a pack, is from a newer version, or
/// is damaged, unsafe or over the limits.
pub fn read_theme_pack(bytes: &[u8]) -> Result<ThemePack, PackError> {
    let entries = read_entries(Cursor::new(bytes), PACK_LIMITS)?;
    let theme = entries.theme_json.ok_or(PackError::NotAThemePack)?;
    let description = read_description(&theme)?;
    if entries
        .course_json
        .as_ref()
        .is_some_and(|c| c.len() > MAX_PACK_COURSE_BYTES)
    {
        return Err(FormatError::EntryTooLarge("course.json".to_owned()).into());
    }
    let course = crate::parse_course(entries.course_json.as_deref())?;
    if course.masters.len() > coursecraft_course::MAX_PACK_MASTERS {
        return Err(PackError::TooMany("slide masters and designs"));
    }
    if course.templates.len() > coursecraft_course::MAX_PACK_TEMPLATES {
        return Err(PackError::TooMany("templates"));
    }
    Ok(ThemePack {
        description,
        course,
        media: entries.media,
    })
}

/// Whether the app comes with font family `family`, so a course need not carry it.
#[must_use]
pub fn is_bundled_font(family: &str) -> bool {
    matches!(
        coursecraft_open_fonts::find(family),
        coursecraft_open_fonts::Match::Same(_)
    )
}

/// Everything wrong with a pack. Errors make it unusable; warnings do not.
#[must_use]
pub fn check_theme_pack(pack: &ThemePack) -> Vec<Issue> {
    let names: Vec<&str> = pack.media.iter().map(|(name, _)| name.as_str()).collect();
    let mut out = pack.description.problems();
    out.extend(pack_variant_issues(&pack.description));
    out.extend(theme_pack_course_issues(
        &pack.course,
        &names,
        &is_bundled_font,
    ));
    let mut seen = HashSet::new();
    for name in &names {
        if !is_safe_relative_path(name) || !seen.insert(name.to_ascii_lowercase()) {
            out.push(Issue {
                severity: Severity::Error,
                path: "/media".to_owned(),
                message: format!("{name:?} is an unsafe or repeated media name"),
                font: None,
                objects: Vec::new(),
            });
        }
    }
    crate::pack_svg::check_pack_svg_media(&pack.media, &mut out);
    out
}

/// Write a pack. The same pack always gives the same bytes, and only media the
/// course uses is written.
///
/// # Errors
/// [`PackError::Refused`] when [`check_theme_pack`] finds an error; other errors
/// when the result would be over the limits a reader enforces.
pub fn write_theme_pack(pack: &ThemePack) -> Result<Vec<u8>, PackError> {
    let issues = check_theme_pack(pack);
    if issues.iter().any(|i| i.severity == Severity::Error) {
        return Err(PackError::Refused(issues));
    }
    let used = theme_pack_media_keys(&pack.course);
    let mut media: Vec<&(String, Vec<u8>)> = pack
        .media
        .iter()
        .filter(|(name, _)| used.contains(name))
        .collect();
    media.sort_by(|a, b| a.0.cmp(&b.0));

    let mut theme = serde_json::to_string_pretty(&pack.description)
        .map_err(|e| PackError::Description(e.to_string()))?;
    theme.push('\n');
    let mut course = pack.course.to_json().map_err(FormatError::from)?;
    course.push('\n');

    let mut out = Vec::new();
    let mut writer = zip::ZipWriter::new(Cursor::new(&mut out));
    let mut add = |name: &str, bytes: &[u8]| -> Result<(), FormatError> {
        writer.start_file(name, zip_options_for(name))?;
        writer.write_all(bytes)?;
        Ok(())
    };
    add(PACK_DESCRIPTION_FILE, theme.as_bytes())?;
    add("course.json", course.as_bytes())?;
    for (name, bytes) in media {
        add(&format!("media/{name}"), bytes)?;
    }
    writer.finish().map_err(FormatError::from)?;
    // Never write a pack that cannot be read back.
    read_theme_pack(&out)?;
    Ok(out)
}
