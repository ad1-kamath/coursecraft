//! CourseCraft `.story` project conversion (L3).
//!
//! Reads a Storyline 360 project file (`.story`) and builds a
//! [`coursecraft_course::Course`] plus the media it uses, ready to be saved as
//! a `.ccraft` project. The format notes this follows are in
//! `docs/formats/story/`. Writing `.story` files is planned and not built yet.
//!
//! [`model`] is a typed, lossless view of every element the format uses,
//! generated from the format catalog (`docs/formats/story/model.md`). The
//! importer reads every part through it, with one transformer per structure.
//!
//! The file is hostile input: the package, every XML part and every escaped
//! inner document are read with size, count and depth limits, and nothing is
//! indexed by an input-derived number without a bounds check. No filesystem
//! access; the caller passes the bytes in.
//!
//! What CourseCraft cannot represent is left out and listed in the
//! [`ImportReport`]. As a last safety net the built course is validated and any
//! trigger, state, object or question the validator refuses is removed and
//! reported, so a damaged or unusual project still opens.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

/// Whether `.story` import is offered to people: File › Open, drag and drop and
/// `coursecraft-cli import-story`. On since 0.8.0 as an experimental feature
/// (owner decision, 2026-11-30); set it to `false` to switch every way in off.
pub const IMPORT_ENABLED: bool = true;

/// What people are told when they try to open a `.story` file while
/// [`IMPORT_ENABLED`] is off.
pub const IMPORT_UNAVAILABLE: &str = "Opening Storyline (.story) projects isn't available yet. It will be switched on in a later version.";

/// The first line of every `.story` import report: the import is partial.
pub const EXPERIMENTAL_NOTE: &str = "Experimental: Storyline import is partial, so some things won't come across or may look different. Check the list below and your slides before you publish.";

/// Added to the import report for every experimental form question kind imported from a `.story` file.
pub const EXPERIMENTAL_QUESTION_NOTE: &str =
    "Check the correct answer: this question type is experimental.";

pub mod census;
mod hash;
mod import;
pub mod model;
mod repair;
mod xml;

#[cfg(test)]
mod m76_master_import_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod form_tests;

use std::collections::BTreeMap;
use std::fmt;

use coursecraft_course::Course;

/// Maximum archive entries in a project.
pub const MAX_ENTRIES: usize = 20_000;
/// Maximum bytes one part may inflate to (512 MiB: large videos).
pub const MAX_PART_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum bytes the whole package may inflate to (2 GiB).
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Maximum slides read from a project.
pub const MAX_SLIDES: usize = 2_000;
/// Maximum objects read from one slide or layer, groups included.
pub const MAX_OBJECTS_PER_SURFACE: usize = 2_000;
/// Maximum values copied from masters onto slides: a master's or layout's objects,
/// groups and triggers that must sit on each slide (a Next Scene button and its
/// trigger), counted once per slide that gets them. A layout over it keeps them on
/// the master, its scene jumps reported. 100 000 is 50 per slide at 2 000 slides.
pub const MAX_PER_SLIDE_MASTER_COPIES: usize = 100_000;
/// Maximum group nesting followed when flattening groups.
pub const MAX_GROUP_DEPTH: usize = 8;

/// Resource limits for [`import_story_with_limits`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Most entries in the archive.
    pub max_entries: usize,
    /// Most bytes one part may inflate to.
    pub max_part_bytes: u64,
    /// Most bytes the whole package may inflate to.
    pub max_total_bytes: u64,
    /// Most slides read.
    pub max_slides: usize,
    /// Most objects read per slide or layer.
    pub max_objects: usize,
    /// Most values copied from masters onto slides, counted per slide.
    pub max_master_copies: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
            max_part_bytes: MAX_PART_BYTES,
            max_total_bytes: MAX_TOTAL_BYTES,
            max_slides: MAX_SLIDES,
            max_objects: MAX_OBJECTS_PER_SURFACE,
            max_master_copies: MAX_PER_SLIDE_MASTER_COPIES,
        }
    }
}

/// What kind of thing an import note is about. Used to group the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoteKind {
    /// An object kind CourseCraft does not import yet.
    Object,
    /// A picture, audio or video whose file could not be found or decoded.
    Media,
    /// A trigger whose event or action has no CourseCraft equivalent yet.
    Trigger,
    /// A trigger condition that could not be converted (the trigger is kept without it
    /// only when that is safe; otherwise the trigger is dropped).
    Condition,
    /// A question that could not be converted; its objects stay on the slide.
    Question,
    /// A question bank or a slide that draws from one.
    Bank,
    /// A motion path that could not be converted.
    MotionPath,
    /// An animation effect replaced by the nearest CourseCraft effect.
    Animation,
    /// Something the validator refused and the importer removed.
    Repaired,
    /// A converted question whose kind is experimental and should be checked by the author.
    Experimental,
}

impl NoteKind {
    fn label(self) -> &'static str {
        match self {
            Self::Object => "objects not imported",
            Self::Media => "missing media",
            Self::Trigger => "triggers not imported",
            Self::Condition => "conditions not imported",
            Self::Question => "questions not converted",
            Self::Bank => "question banks not imported",
            Self::MotionPath => "motion paths not imported",
            Self::Animation => "animations approximated",
            Self::Repaired => "items removed after validation",
            Self::Experimental => "experimental questions to check",
        }
    }
}

/// One thing the import left out or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// 1-based slide number in play order, when the note belongs to a slide.
    pub slide: Option<usize>,
    pub kind: NoteKind,
    /// Plain-English detail, such as `"dial object"` or `"event OnDrop"`.
    pub detail: String,
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.slide {
            Some(n) => write!(f, "Slide {n}: {} ({})", self.detail, self.kind.label()),
            None => write!(f, "{} ({})", self.detail, self.kind.label()),
        }
    }
}

/// Summary of an import: what came in and what was left out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    /// Slides imported in play order.
    pub slides: usize,
    /// Scenes imported.
    pub scenes: usize,
    /// Media files copied into the project.
    pub media: usize,
    /// The application build that saved the file (`docProps/app.xml`), when known.
    pub app_version: Option<String>,
    pub notes: Vec<Note>,
    /// Open-licence fonts added after the import (`coursecraft_open_fonts::attach`, run by
    /// the desktop app and the CLI); `None` until then.
    pub fonts: Option<coursecraft_open_fonts::FontsAdded>,
}

impl ImportReport {
    pub(crate) fn note(&mut self, slide: Option<usize>, kind: NoteKind, detail: impl Into<String>) {
        // A pathological file could repeat one problem a million times; the report keeps
        // the first few thousand, which is plenty to act on.
        if self.notes.len() < 5_000 {
            self.notes.push(Note {
                slide,
                kind,
                detail: detail.into(),
            });
        }
    }

    /// One paragraph for a dialog or the terminal: counts, then what was left out by kind,
    /// then the Fonts lines on their own lines when open fonts were added or reported.
    #[must_use]
    pub fn summary_text(&self) -> String {
        let slides = plural(self.slides, "slide", "slides");
        let scenes = plural(self.scenes, "scene", "scenes");
        let mut out = format!("Imported {slides} in {scenes}");
        if self.media > 0 {
            out.push_str(&format!(
                " with {}",
                plural(self.media, "media file", "media files")
            ));
        }
        out.push('.');
        let mut by_kind: BTreeMap<NoteKind, BTreeMap<&str, usize>> = BTreeMap::new();
        for note in &self.notes {
            let entry = by_kind
                .entry(note.kind)
                .or_default()
                .entry(note.detail.as_str())
                .or_default();
            *entry = entry.saturating_add(1);
        }
        for (kind, details) in by_kind {
            let total: usize = details.values().copied().fold(0, usize::saturating_add);
            let mut parts: Vec<String> = details
                .iter()
                .take(6)
                .map(|(d, n)| {
                    if *n > 1 {
                        format!("{d} ×{n}")
                    } else {
                        (*d).to_string()
                    }
                })
                .collect();
            if details.len() > 6 {
                parts.push("…".to_string());
            }
            out.push_str(&format!(
                " {} {}: {}.",
                total,
                kind.label(),
                parts.join(", ")
            ));
        }
        if let Some(fonts) = self.fonts.as_ref().filter(|f| !f.is_empty()) {
            out.push('\n');
            out.push_str(&fonts.summary_text());
        }
        out
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The result of a successful import.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    /// The course, validated.
    pub course: Course,
    /// Media files as `(path under media/, bytes)`.
    pub media: Vec<(String, Vec<u8>)>,
    pub report: ImportReport,
}

/// Why a file could not be imported at all.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StoryError {
    /// Not a ZIP/OPC package, or a package over a limit.
    #[error("not a readable .story package: {0}")]
    Package(String),
    /// The project part (`story/story.xml`) is missing.
    #[error("the package has no project part (story/story.xml)")]
    MissingProject,
    /// An XML part that the import cannot do without is malformed.
    #[error("{part}: {message}")]
    Xml { part: String, message: String },
    /// The project lists no slides.
    #[error("the project has no slides")]
    NoSlides,
    /// More slides than [`Limits::max_slides`].
    #[error("the project has {0} slides, more than the limit")]
    TooManySlides(usize),
    /// The course could not be built (an internal mapping fault).
    #[error("could not build the course: {0}")]
    Build(String),
}

/// Import a `.story` project with the default [`Limits`].
///
/// `fallback_title` is used when the project carries no title (usually the file stem).
///
/// # Errors
/// Returns [`StoryError`] when the bytes are not a readable project.
pub fn import_story(bytes: &[u8], fallback_title: &str) -> Result<Imported, StoryError> {
    import_story_with_limits(bytes, fallback_title, Limits::default())
}

/// Import a `.story` project with caller-chosen limits.
///
/// # Errors
/// Returns [`StoryError`] when the bytes are not a readable project or break a limit.
pub fn import_story_with_limits(
    bytes: &[u8],
    fallback_title: &str,
    limits: Limits,
) -> Result<Imported, StoryError> {
    import::run(bytes, fallback_title, limits)
}

/// True when `bytes` look like a `.story` package (a ZIP with a `story/story.xml` part),
/// without inflating anything but the central directory.
#[must_use]
pub fn looks_like_story(bytes: &[u8]) -> bool {
    let limits = craft_opc::Limits::new(MAX_ENTRIES, 1, 1);
    craft_opc::LazyPackage::open(bytes, &limits).is_ok_and(|p| p.has("story/story.xml"))
}
