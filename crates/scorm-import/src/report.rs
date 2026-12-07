//! What an import tells the author: what was built and what was left out.

use std::fmt;

/// How the course was obtained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportKind {
    /// The package was published by CourseCraft and the original course was restored.
    Restored,
    /// The package came from another tool and was converted.
    Converted,
}

/// The SCORM edition a package declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScormVersion {
    /// SCORM 1.2.
    V12,
    /// SCORM 2004 (any edition).
    V2004,
}

/// One thing the import left out or changed, optionally tied to a slide (1-based).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The slide it concerns, when it concerns one.
    pub slide: Option<usize>,
    /// What happened, in words the author can act on.
    pub detail: String,
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.slide {
            Some(n) => write!(f, "Slide {n}: {}", self.detail),
            None => f.write_str(&self.detail),
        }
    }
}

/// Most notes kept in a report; the rest are counted in one last note.
pub(crate) const MAX_NOTES: usize = 100;

/// Longest note kept, in characters; a longer one is cut and ends with `…`.
pub(crate) const MAX_NOTE_CHARS: usize = 500;

/// `detail` cut to [`MAX_NOTE_CHARS`] characters, ending with `…` when it was cut.
pub(crate) fn clamp_detail(detail: String) -> String {
    match detail.char_indices().nth(MAX_NOTE_CHARS) {
        Some((at, _)) => {
            let mut cut = detail.get(..at).unwrap_or("").to_owned();
            cut.push('…');
            cut
        }
        None => detail,
    }
}

/// The report's notes as the author gets them: each at most [`MAX_NOTE_CHARS`] characters, the
/// first [`MAX_NOTES`] kept and the rest counted in one last note.
pub(crate) fn cap_notes(notes: &mut Vec<Note>) {
    if notes.len() > MAX_NOTES {
        let more = notes.len() - MAX_NOTES;
        notes.truncate(MAX_NOTES);
        notes.push(Note {
            slide: None,
            detail: format!("…and {more} more."),
        });
    }
    for note in notes.iter_mut() {
        note.detail = clamp_detail(std::mem::take(&mut note.detail));
    }
}

/// The outcome of an import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportReport {
    /// Restored or converted.
    pub kind: ImportKind,
    /// The SCORM edition, when the manifest says.
    pub scorm_version: Option<ScormVersion>,
    /// Slides built.
    pub slides: usize,
    /// Scenes built.
    pub scenes: usize,
    /// Media files kept.
    pub media: usize,
    /// What was left out or changed.
    pub notes: Vec<Note>,
}

impl ImportReport {
    /// A short text for the author: counts, then one line per note.
    pub fn summary_text(&self) -> String {
        let how = match self.kind {
            ImportKind::Restored => "Restored",
            ImportKind::Converted => "Converted",
        };
        let mut out = format!(
            "{how}: {} slide(s), {} scene(s), {} media file(s).",
            self.slides, self.scenes, self.media
        );
        if let Some(v) = self.scorm_version {
            out.push_str(match v {
                ScormVersion::V12 => " SCORM 1.2.",
                ScormVersion::V2004 => " SCORM 2004.",
            });
        }
        for note in &self.notes {
            out.push('\n');
            out.push_str(&note.to_string());
        }
        out
    }
}
