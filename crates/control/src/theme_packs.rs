//! Theme packs and slide designs for callers that hold files: the command line, the MCP
//! server and the control channel. They all go through here, so that a pack applied by a
//! script brings the same files and fills the same places as in the editor.
//!
//! [`expand_params`] lets `theme.apply_pack` and `theme.pack_preview` name a pack
//! (`{"pack": "builtin:<key>" | "<file.cctheme>"}`) instead of carrying it, and gives
//! `slide.set_design` the sizes of the course's pictures.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::Path;

use coursecraft_course::{
    Course, ObjectKind, PACK_FORMAT_VERSION, PackDescription, Severity, font_licence_keys,
    referenced_media_keys, theme_pack_media_keys, transcript_sidecar_keys,
};
use coursecraft_engine::{
    BuiltPack, LeftOut, PackChoice, build_theme_pack, builtin_theme_pack, builtin_theme_pack_list,
    prepare_pack_media,
};
use coursecraft_format::{
    PACK_LIMITS, ThemePack, check_theme_pack, is_theme_pack_path, new_pack_id, read_theme_pack,
    write_file_atomic, write_theme_pack,
};
use serde_json::{Map, Value as Json};

/// Files a pack brings to a course, by their name under `media/`.
pub type PackFiles = Vec<(String, Vec<u8>)>;

/// Read at most the size a pack may be.
fn read_pack_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let shown = path.display();
    let meta = std::fs::metadata(path).map_err(|e| format!("{shown}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{shown}: not a file"));
    }
    let limit = PACK_LIMITS.max_total_bytes;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(limit.saturating_add(1)).read_to_end(&mut bytes))
        .map_err(|e| format!("{shown}: {e}"))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{shown}: the theme pack is too big"));
    }
    Ok(bytes)
}

/// The pack named by `source`: `builtin:<key>` or the path of a `.cctheme` file. A pack
/// with errors is refused.
///
/// # Errors
/// What is wrong with the name or the file, in words to show.
pub fn read_pack(source: &str) -> Result<ThemePack, String> {
    if source.starts_with("builtin:") {
        return builtin_theme_pack(source).ok_or_else(|| {
            let keys: Vec<&str> = builtin_theme_pack_list().iter().map(|p| p.key).collect();
            format!(
                "there is no theme pack {source:?}; the built-in ones are {}",
                keys.join(", ")
            )
        });
    }
    let path = Path::new(source);
    if !is_theme_pack_path(path) {
        return Err(format!(
            "{source:?}: a theme pack is a .cctheme file or builtin:<key>"
        ));
    }
    let pack = read_theme_pack(&read_pack_bytes(path)?).map_err(|e| format!("{source}: {e}"))?;
    if let Some(issue) = check_theme_pack(&pack)
        .into_iter()
        .find(|i| i.severity == Severity::Error)
    {
        return Err(format!(
            "{source}: the theme pack has errors: {} ({})",
            issue.message, issue.path
        ));
    }
    Ok(pack)
}

/// The width and height of a picture's file, as the editor measures it.
fn natural_size(src: &str, bytes: &[u8]) -> Option<(f32, f32)> {
    let lower = src.to_ascii_lowercase();
    let size = if lower.ends_with(".svg") || lower.ends_with(".svgz") {
        coursecraft_media::svg_natural_size(bytes)
    } else {
        coursecraft_media::decode_image(bytes, &coursecraft_media::Limits::default())
            .ok()
            .map(|img| (img.width as f32, img.height as f32))
    };
    size.filter(|(w, h)| w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0)
}

/// `{src: [width, height]}` of every picture on the course's slides (scenes and question
/// banks) that `media` holds.
fn picture_sizes(course: &Course, media: &[(&str, &[u8])]) -> Map<String, Json> {
    let sources: BTreeSet<&str> = course
        .slides()
        .chain(course.banks.iter().flat_map(|b| &b.slides))
        .flat_map(|slide| &slide.objects)
        .filter_map(|object| match &object.kind {
            ObjectKind::Image { src, .. } => Some(src.as_str()),
            _ => None,
        })
        .collect();
    let held: BTreeMap<&str, &[u8]> = media.iter().copied().collect();
    sources
        .into_iter()
        .filter_map(|src| {
            let (w, h) = natural_size(src, held.get(src)?)?;
            Some((src.to_owned(), serde_json::json!([w, h])))
        })
        .collect()
}

/// The names a caller that can only fetch media by name should fetch before
/// [`expand_params`] or [`save_pack`]: everything the course refers to, and everything
/// the pack named in `params` brings.
#[must_use]
pub fn wanted_media(course: &Course, params: Option<&Json>) -> BTreeSet<String> {
    let mut names = referenced_media_keys(course).0;
    names.extend(font_licence_keys(course));
    names.extend(transcript_sidecar_keys(course));
    let pack = params
        .and_then(|p| p.get("pack"))
        .and_then(Json::as_str)
        .and_then(|source| read_pack(source).ok());
    if let Some(pack) = pack {
        names.extend(pack.media.into_iter().map(|(name, _)| name));
    }
    names
}

/// Whether `command` may need files or picture sizes from [`expand_params`].
#[must_use]
pub fn is_theme_command(command: &str) -> bool {
    matches!(
        command,
        "theme.apply_pack" | "theme.pack_preview" | "slide.set_design"
    )
}

/// Turn what a script says into what the engine takes. Returns the files the pack would
/// add to the course; keep those [`used_files`] still names after the command ran.
///
/// # Errors
/// A pack that cannot be read, or settings that contradict each other.
pub fn expand_params(
    command: &str,
    params: &mut Json,
    course: &Course,
    media: &[(&str, &[u8])],
) -> Result<PackFiles, String> {
    if !is_theme_command(command) {
        return Ok(Vec::new());
    }
    let Some(map) = params.as_object_mut() else {
        return Ok(Vec::new());
    };
    let mut files = Vec::new();
    if command != "slide.set_design" {
        let Some(source) = map.remove("pack") else {
            return Ok(Vec::new());
        };
        let Some(source) = source.as_str() else {
            return Err(format!("{command}: `pack` must be a text"));
        };
        if map.contains_key("description") || map.contains_key("course") {
            return Err(format!(
                "{command}: give `pack`, or `description` and `course`, not both"
            ));
        }
        let colors_only = match map.remove("colors_only") {
            None | Some(Json::Null) => false,
            Some(Json::Bool(b)) => b,
            Some(_) => return Err(format!("{command}: `colors_only` must be true or false")),
        };
        if colors_only {
            if map.get("designs").and_then(Json::as_bool) == Some(true)
                || map.get("templates").and_then(Json::as_bool) == Some(true)
            {
                return Err(format!(
                    "{command}: `colors_only` brings no designs or templates"
                ));
            }
            map.insert("designs".to_owned(), Json::Bool(false));
            map.insert("templates".to_owned(), Json::Bool(false));
        }
        let pack = read_pack(source)?;
        let mut course_part = pack.course;
        let added = prepare_pack_media(media.iter().copied(), &mut course_part, pack.media)
            .map_err(|e| e.to_string())?;
        let to_value = |e: serde_json::Error| format!("{command}: {e}");
        map.insert(
            "description".to_owned(),
            serde_json::to_value(&pack.description).map_err(to_value)?,
        );
        map.insert(
            "course".to_owned(),
            serde_json::to_value(&course_part).map_err(to_value)?,
        );
        if command == "theme.apply_pack" {
            files = added;
        }
    }
    if !map.contains_key("sizes") {
        let sizes = picture_sizes(course, media);
        if !sizes.is_empty() {
            map.insert("sizes".to_owned(), Json::Object(sizes));
        }
    }
    Ok(files)
}

/// The files of `added` the course uses after the command.
#[must_use]
pub fn used_files(course: &Course, added: PackFiles) -> PackFiles {
    if added.is_empty() {
        return added;
    }
    let used = theme_pack_media_keys(course);
    added
        .into_iter()
        .filter(|(name, _)| used.contains(name))
        .collect()
}

/// The words of a pack's description that the author gives when saving.
#[derive(Debug, Default, Clone)]
pub struct PackWords {
    /// Empty: the course title.
    pub name: Option<String>,
    pub author: Option<String>,
    pub licence: Option<String>,
    pub description: Option<String>,
}

/// What [`save_pack`] wrote.
#[derive(Debug, Clone)]
pub struct SavedPack {
    pub id: String,
    pub name: String,
    /// What the pack does not carry, one sentence each.
    pub left_out: Vec<String>,
    /// The course had no slide master of its own, so the standard designs went in.
    pub standard_designs: bool,
}

fn left_out_words(item: &LeftOut) -> String {
    let named = |what: &str, name: &str| format!("{what}: {name}");
    match item {
        LeftOut::MasterTriggers(n) => named("triggers of a slide master or design", n),
        LeftOut::TemplateTriggers(n) => named("triggers of a template", n),
        LeftOut::WebObjects(n) => named("web objects or web addresses", n),
        LeftOut::Links(n) => named("links", n),
        LeftOut::MasterInputs(n) => named("input controls of a slide master or design", n),
        LeftOut::NextRules(n) => named("navigation rules", n),
        LeftOut::MissingMedia(n) => named("missing pictures or media", n),
        LeftOut::UnsafeMedia(n) => named("SVG files with scripts or outside links", n),
        LeftOut::MissingFont(n) => named("a font whose file is missing", n),
        LeftOut::Template(n) => named("a template that needs this course", n),
        LeftOut::Renamed(n) => named("a design renamed to", n),
        LeftOut::UnusedFiles(n) => format!("media files the look does not use: {n}"),
    }
}

/// Save the look of `course` (all its slide masters, designs and templates) as the pack
/// file `target`, as "Save theme as pack" does. Writing over a pack keeps its id, so
/// applying the new one updates what the old one brought. A file that is not a pack is
/// never written over.
///
/// # Errors
/// A name that is not `.cctheme`, a look that cannot be a pack, or a file that cannot be
/// written.
pub fn save_pack(
    course: &Course,
    media: &[(&str, &[u8])],
    words: &PackWords,
    target: &Path,
) -> Result<SavedPack, String> {
    let shown = target.display();
    if !is_theme_pack_path(target) {
        return Err(format!(
            "{shown}: a theme pack's file name ends in .cctheme"
        ));
    }
    let id = if target.exists() {
        read_pack_bytes(target)
            .and_then(|bytes| read_theme_pack(&bytes).map_err(|e| e.to_string()))
            .map_err(|_| {
                format!("{shown}: this file is not a theme pack, so it is not written over")
            })?
            .description
            .id
    } else {
        new_pack_id().map_err(|e| e.to_string())?
    };
    let text = |value: &Option<String>| value.as_deref().map(str::trim).unwrap_or("").to_owned();
    let mut name = text(&words.name);
    if name.is_empty() {
        name = course.title.trim().chars().take(80).collect();
    }
    let choice = PackChoice {
        description: PackDescription {
            format_version: PACK_FORMAT_VERSION,
            id,
            name,
            author: text(&words.author),
            description: text(&words.description),
            licence: text(&words.licence),
            credits: Vec::new(),
            variants: Vec::new(),
            made_with: env!("CARGO_PKG_VERSION").to_owned(),
        },
        masters: course.masters.iter().map(|m| m.id.clone()).collect(),
        templates: course.templates.iter().map(|t| t.id.clone()).collect(),
    };
    let BuiltPack {
        pack,
        left_out,
        standard_designs,
    } = build_theme_pack(course, media.iter().copied(), &choice).map_err(|e| e.to_string())?;
    let bytes = write_theme_pack(&pack).map_err(|e| e.to_string())?;
    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    write_file_atomic(target, &bytes).map_err(|e| format!("{shown}: {e}"))?;
    Ok(SavedPack {
        id: pack.description.id,
        name: pack.description.name,
        left_out: left_out.iter().map(left_out_words).collect(),
        standard_designs,
    })
}
