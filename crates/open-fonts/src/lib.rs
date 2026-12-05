//! CourseCraft open fonts (L2).
//!
//! A fixed table of open-licence (SIL OFL 1.1) families that stand in for the fonts an
//! imported course names but does not carry: the family of that name (`Lato`), or a
//! metric or look-alike stand-in (`Calibri` gives Carlito). The table is always
//! compiled; the font files and their licences are embedded only with the `bundled`
//! feature, which the desktop app and the CLI enable, so the browser build does not grow.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use coursecraft_course::FontStyle;

pub use attach::{FontsAdded, StandIn, attach};

mod attach;
mod table;
#[cfg(test)]
mod tests;

/// One open family shipped by this crate.
#[derive(Debug, PartialEq, Eq)]
pub struct OpenFamily {
    /// Family name, e.g. `Liberation Sans`.
    pub name: &'static str,
    /// Folder name, e.g. `liberation-sans`; a course stores the faces under
    /// `media/fonts/<slug>/`.
    pub slug: &'static str,
    pub faces: &'static [OpenFace],
}

/// One static face of an open family.
#[derive(Debug, PartialEq, Eq)]
pub struct OpenFace {
    pub style: FontStyle,
    /// Path under the crate's `fonts/`, e.g. `lato/bold-italic.ttf`.
    pub file: &'static str,
}

/// What [`find`] gives for a font name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// An open family of that name.
    Same(&'static OpenFamily),
    /// A different open family that stands in for it.
    StandIn(&'static OpenFamily),
    /// Nothing: an unknown name, or one never replaced (Inter, Open Sans).
    None,
}

/// True when the font files are embedded (the `bundled` feature).
pub const BYTES_AVAILABLE: bool = cfg!(feature = "bundled");

/// Names longer than this are never matched.
const MAX_NAME_LEN: usize = 256;

/// Every open family.
#[must_use]
pub fn families() -> &'static [OpenFamily] {
    table::FAMILIES
}

/// The open family for a font name a course uses. The name is compared trimmed, with
/// case, spaces, `-` and `_` ignored. A name with a weight word (`Lato Light`) falls
/// back to its base family. Inter and Open Sans always give [`Match::None`].
#[must_use]
pub fn find(name: &str) -> Match {
    let name = name.trim();
    if name.is_empty() || name.len() > MAX_NAME_LEN {
        return Match::None;
    }
    match lookup(name) {
        Some(found) => found,
        None => coursecraft_course::split_font_weight(name)
            .and_then(|(base, _)| lookup(base))
            .unwrap_or(Match::None),
    }
}

/// `Some(Match::None)` for a skipped name, so the weight fallback does not run.
fn lookup(name: &str) -> Option<Match> {
    let key = normalise(name);
    if table::SKIPPED.iter().any(|s| normalise(s) == key) {
        return Some(Match::None);
    }
    if let Some(family) = table::FAMILIES.iter().find(|f| normalise(f.name) == key) {
        return Some(Match::Same(family));
    }
    table::STAND_INS
        .iter()
        .find(|(alias, _)| normalise(alias) == key)
        .and_then(|(_, slug)| table::FAMILIES.iter().find(|f| f.slug == *slug))
        .map(Match::StandIn)
}

fn normalise(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_') && !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// True when `file` sits in the family folder `slug` (`lato/bold.ttf` in `lato`), so
/// one slug never matches another that starts with it.
#[cfg(any(feature = "bundled", test))]
fn in_folder(file: &str, slug: &str) -> bool {
    file.strip_prefix(slug)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// The bytes of one face. `None` without the `bundled` feature.
#[must_use]
pub fn face_bytes(family: &OpenFamily, face: &OpenFace) -> Option<&'static [u8]> {
    #[cfg(feature = "bundled")]
    {
        if !in_folder(face.file, family.slug) {
            return None;
        }
        table::bundled::FACES
            .iter()
            .find(|(file, _)| *file == face.file)
            .map(|(_, bytes)| *bytes)
    }
    #[cfg(not(feature = "bundled"))]
    {
        let _ = (family, face);
        None
    }
}

/// The family's licence (`OFL.txt`), to store beside its faces. `None` without the
/// `bundled` feature.
#[must_use]
pub fn licence_text(family: &OpenFamily) -> Option<&'static str> {
    #[cfg(feature = "bundled")]
    {
        table::bundled::LICENCES
            .iter()
            .find(|(slug, _)| *slug == family.slug)
            .map(|(_, text)| *text)
    }
    #[cfg(not(feature = "bundled"))]
    {
        let _ = family;
        None
    }
}
