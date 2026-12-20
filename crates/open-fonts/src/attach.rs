//! Adding open-licence stand-ins to an imported course.

use coursecraft_course::{Course, FontFace, MAX_FONT_FACES, MAX_FONT_FAMILY_CHARS};

use crate::{Match, OpenFamily, lookup, normalise};

/// A font the course names, drawn with an open family of another name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandIn {
    /// The name the course uses, e.g. `Calibri`. The faces are added under it.
    pub family: String,
    /// The open family whose faces draw it, e.g. `Carlito`.
    pub open_family: &'static str,
}

/// What [`attach`] did, for an import report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontsAdded {
    /// Open families added under their own name (`Lato`).
    pub same: Vec<String>,
    /// Names added with another open family's faces (`Calibri` as Carlito).
    pub stand_ins: Vec<StandIn>,
    /// Names no open family stands in for; they are drawn as Inter.
    pub without: Vec<String>,
    /// Names an open family would stand in for, but this build carries no font files
    /// (the browser build).
    pub not_in_this_build: Vec<StandIn>,
    /// Names left out because the course reached [`MAX_FONT_FACES`].
    pub no_room: Vec<String>,
}

impl FontsAdded {
    /// True when there is nothing to report.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.same.is_empty()
            && self.stand_ins.is_empty()
            && self.without.is_empty()
            && self.not_in_this_build.is_empty()
            && self.no_room.is_empty()
    }

    /// Plain-English lines for an import report, one per kind, joined with `\n`.
    /// Empty when there is nothing to report.
    #[must_use]
    pub fn summary_text(&self) -> String {
        let mut lines = Vec::new();
        if !self.same.is_empty() {
            lines.push(format!(
                "Open-licence fonts added: {}.",
                self.same.join(", ")
            ));
        }
        if !self.stand_ins.is_empty() {
            let parts: Vec<String> = self
                .stand_ins
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    if i == 0 {
                        format!("{} stands in as {}", s.family, s.open_family)
                    } else {
                        format!("{} as {}", s.family, s.open_family)
                    }
                })
                .collect();
            lines.push(format!(
                "Fonts: {} (open-licence fonts, added under the names the file uses).",
                parts.join(", ")
            ));
        }
        if !self.without.is_empty() {
            lines.push(format!(
                "No open font stands in for: {} (shown as Inter).",
                self.without.join(", ")
            ));
        }
        if !self.not_in_this_build.is_empty() {
            let names: Vec<&str> = self
                .not_in_this_build
                .iter()
                .map(|s| s.family.as_str())
                .collect();
            let verb = if names.len() == 1 { "is" } else { "are" };
            lines.push(format!(
                "The browser build has no open fonts: {} {verb} shown as Inter. \
                 Import in the desktop app or the command line to add them.",
                names.join(", ")
            ));
        }
        if !self.no_room.is_empty() {
            lines.push(format!(
                "No room for more fonts ({MAX_FONT_FACES} faces): {}.",
                self.no_room.join(", ")
            ));
        }
        lines.join("\n")
    }
}

/// What a name the course uses resolves to: skipped (Inter, Open Sans), no open family,
/// or an open family and the name to add its faces under: the name itself, or its base
/// name after a weight word (`Lato Light` gives `Lato`).
enum Resolved<'a> {
    Skip,
    Without,
    Found {
        family: &'static OpenFamily,
        same: bool,
        name: &'a str,
    },
}

fn resolve(name: &str) -> Resolved<'_> {
    let found = |m: Match, name| match m {
        Match::Same(family) => Resolved::Found {
            family,
            same: true,
            name,
        },
        Match::StandIn(family) => Resolved::Found {
            family,
            same: false,
            name,
        },
        Match::None => Resolved::Skip,
    };
    if let Some(m) = lookup(name) {
        return found(m, name);
    }
    match coursecraft_course::split_font_weight(name) {
        Some((base, _)) => match lookup(base.trim()) {
            Some(m) => found(m, base.trim()),
            None => Resolved::Without,
        },
        None => Resolved::Without,
    }
}

/// A folder name for a family: lower-case ASCII letters and digits, other runs as `-`.
fn slug(family: &str) -> String {
    let mut out = String::new();
    for ch in family.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "font".to_owned()
    } else {
        out.to_owned()
    }
}

/// Add open-licence faces for the fonts `course` uses but does not carry.
///
/// Each family the course's text names (in first-use order) is skipped when it is Inter
/// or Open Sans, already a course family, or `is_installed` on this computer; otherwise
/// an open family of that name, or one that stands in for it, is added under the name
/// the course uses, as `fonts/<slug>/<face>.ttf` with the family's `OFL.txt` beside
/// them. Whole families are added until the course holds [`MAX_FONT_FACES`] faces.
/// Without the `bundled` feature nothing is added and the report says so.
pub fn attach(
    course: &mut Course,
    media: &mut Vec<(String, Vec<u8>)>,
    is_installed: &dyn Fn(&str) -> bool,
) -> FontsAdded {
    let mut added = FontsAdded::default();
    let mut seen_used: Vec<String> = Vec::new();
    let mut seen_target: Vec<String> = Vec::new();
    let in_course = |course: &Course, name: &str| {
        let key = normalise(name);
        course.fonts.iter().any(|f| normalise(&f.family) == key)
    };
    for (used, _, _) in coursecraft_course::used_font_weights(course) {
        let used = used.trim();
        let key = normalise(used);
        if key.is_empty() || seen_used.contains(&key) {
            continue;
        }
        seen_used.push(key);
        if in_course(course, used) || is_installed(used) {
            continue;
        }
        let (family, same, name) = match resolve(used) {
            Resolved::Skip => continue,
            Resolved::Without => {
                added.without.push(used.to_owned());
                continue;
            }
            Resolved::Found { family, same, name } => (family, same, name),
        };
        // `Lato Light` draws from `Lato` at 300: nothing to add when `Lato` is here.
        if name != used && (in_course(course, name) || is_installed(name)) {
            continue;
        }
        let target = normalise(name);
        if seen_target.contains(&target) {
            continue;
        }
        seen_target.push(target);
        if name.chars().count() > MAX_FONT_FAMILY_CHARS {
            added.without.push(used.to_owned());
            continue;
        }
        let stand_in = StandIn {
            family: name.to_owned(),
            open_family: family.name,
        };
        let Some(files) = family_files(family) else {
            added.not_in_this_build.push(stand_in);
            continue;
        };
        if course.fonts.len().saturating_add(files.faces.len()) > MAX_FONT_FACES {
            added.no_room.push(name.to_owned());
            continue;
        }
        let folder = free_folder(&slug(name), course, media);
        for (style, bytes) in files.faces {
            let src = format!("{folder}/{}", style_file(style));
            course.fonts.push(FontFace {
                family: name.to_owned(),
                style,
                weight: None,
                src: src.clone(),
                fallback: false,
            });
            media.push((src, bytes.to_vec()));
        }
        media.push((
            format!("{folder}/OFL.txt"),
            files.licence.as_bytes().to_vec(),
        ));
        if same {
            added.same.push(name.to_owned());
        } else {
            added.stand_ins.push(stand_in);
        }
    }
    added
}

struct FamilyFiles {
    faces: Vec<(coursecraft_course::FontStyle, &'static [u8])>,
    licence: &'static str,
}

/// Every face's bytes and the licence, or `None` when any is missing (no `bundled`).
fn family_files(family: &OpenFamily) -> Option<FamilyFiles> {
    let licence = crate::licence_text(family)?;
    let mut faces = Vec::with_capacity(family.faces.len());
    for face in family.faces {
        faces.push((face.style, crate::face_bytes(family, face)?));
    }
    Some(FamilyFiles { faces, licence })
}

fn style_file(style: coursecraft_course::FontStyle) -> &'static str {
    use coursecraft_course::FontStyle;
    match style {
        FontStyle::Regular => "regular.ttf",
        FontStyle::Bold => "bold.ttf",
        FontStyle::Italic => "italic.ttf",
        FontStyle::BoldItalic => "bold-italic.ttf",
    }
}

/// `fonts/<slug>`, or `fonts/<slug>-2`, `-3`, … when a media file or course font
/// already sits in that folder (compared without case).
fn free_folder(slug: &str, course: &Course, media: &[(String, Vec<u8>)]) -> String {
    let taken = |folder: &str| {
        let prefix = format!("{}/", folder.to_ascii_lowercase());
        media
            .iter()
            .map(|(p, _)| p.as_str())
            .chain(course.fonts.iter().map(|f| f.src.as_str()))
            .any(|p| p.to_ascii_lowercase().starts_with(&prefix))
    };
    let first = format!("fonts/{slug}");
    if !taken(&first) {
        return first;
    }
    // Each taken folder needs one path, so a free one is found within this many tries.
    let tries = media
        .len()
        .saturating_add(course.fonts.len())
        .saturating_add(2);
    let mut n = 2usize;
    while n <= tries {
        let folder = format!("fonts/{slug}-{n}");
        if !taken(&folder) {
            return folder;
        }
        n = n.saturating_add(1);
    }
    format!("fonts/{slug}-{n}")
}
