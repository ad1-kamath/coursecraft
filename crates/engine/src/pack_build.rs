//! Making a theme pack out of a course: only the look is copied, and what a pack may not
//! hold is left out of the copy and reported. The course is never changed. The caller
//! checks and writes the result (`coursecraft_format::write_theme_pack`).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use coursecraft_course::{
    Course, PackColors, PackDescription, SCHEMA_VERSION, Slide, Theme, theme_pack_media_keys,
    used_font_weights,
};
use coursecraft_format::ThemePack;
use serde_json::Value as Json;

use crate::commands::builtin_design_probe;
use crate::{EngineError, Result};

/// What to put in the pack.
#[derive(Debug, Clone, Default)]
pub struct PackChoice {
    pub description: PackDescription,
    /// Ids of the slide masters and designs to include. A design brings its slide master.
    pub masters: BTreeSet<String>,
    /// Ids of the slide templates to include. A template brings its design.
    pub templates: BTreeSet<String>,
}

/// Something of the course that the pack does not hold, or holds differently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftOut {
    /// Triggers of the named slide master or design.
    MasterTriggers(String),
    /// Triggers of the named template that need something outside its slide, run a
    /// script or open a web address.
    TemplateTriggers(String),
    /// Web objects on the named master or template.
    WebObjects(String),
    /// Links to web addresses or other slides on the named master or template.
    Links(String),
    /// The named template cannot work outside this course.
    Template(String),
    /// A design name used twice, so the second got another name.
    Renamed(String),
    /// Media files of the course that the look does not use.
    UnusedFiles(usize),
}

/// The pack, and what was left out of it.
#[derive(Debug, Clone)]
pub struct BuiltPack {
    pub pack: ThemePack,
    pub left_out: Vec<LeftOut>,
    /// The course has no slide master of its own, so the standard designs went in.
    pub standard_designs: bool,
}

/// The colours of `theme` as a colour variant holds them.
#[must_use]
pub fn pack_colors(theme: &Theme) -> Option<PackColors> {
    serde_json::from_value(serde_json::to_value(theme).ok()?).ok()
}

#[derive(Default)]
struct Cleaned {
    web: bool,
    links: bool,
    triggers: bool,
}

fn is_forbidden_action(value: &Json) -> bool {
    match value {
        Json::Array(items) => items.iter().any(is_forbidden_action),
        Json::Object(map) => {
            matches!(
                map.get("action").and_then(Json::as_str),
                Some("run_javascript" | "open_url")
            ) || map.values().any(is_forbidden_action)
        }
        _ => false,
    }
}

fn is_outside_address(value: &Json) -> bool {
    ["src", "poster", "captions"].into_iter().any(|key| {
        value
            .get(key)
            .and_then(Json::as_str)
            .is_some_and(|s| s.contains(':') || s.starts_with("//"))
    })
}

/// Remove web objects, addresses, scripts and links that leave the slide. The depth is
/// that of a course that was read.
fn clean(value: &mut Json, self_id: &str, found: &mut Cleaned) {
    match value {
        Json::Array(items) => {
            items.retain(|item| {
                let kind = item.get("kind").unwrap_or(item);
                let web = item.get("frame").is_some()
                    && (kind.get("type").and_then(Json::as_str) == Some("web")
                        || is_outside_address(kind));
                found.web |= web;
                !web
            });
            for item in items {
                clean(item, self_id, found);
            }
        }
        Json::Object(map) => {
            if let Some(Json::Array(triggers)) = map.get_mut("triggers") {
                let before = triggers.len();
                triggers.retain(|t| !is_forbidden_action(t));
                found.triggers |= triggers.len() != before;
            }
            let leaves =
                map.get("link")
                    .is_some_and(|link| match link.get("type").and_then(Json::as_str) {
                        Some("url") => true,
                        Some("slide") => link.get("slide").and_then(Json::as_str) != Some(self_id),
                        _ => false,
                    });
            if leaves {
                map.remove("link");
                found.links = true;
            }
            for child in map.values_mut() {
                clean(child, self_id, found);
            }
        }
        _ => {}
    }
}

fn cleaned(slide: &Slide, found: &mut Cleaned) -> Result<Slide> {
    let failed = |e: serde_json::Error| EngineError::Invalid(format!("theme pack: {e}"));
    let mut value = serde_json::to_value(slide).map_err(failed)?;
    clean(&mut value, &slide.id, found);
    let mut out: Slide = serde_json::from_value(value).map_err(failed)?;
    out.pack.clear();
    out.uid.clear();
    Ok(out)
}

fn name_of(slide: &Slide) -> String {
    let title = slide.title.trim();
    if title.is_empty() {
        slide.id.clone()
    } else {
        title.to_owned()
    }
}

/// The index `n` of an issue path `/<list>/n/...`.
fn index_in(path: &str, list: &str) -> Option<(usize, Option<usize>)> {
    let mut parts = path.strip_prefix('/')?.split('/');
    if parts.next()? != list {
        return None;
    }
    let slide = parts.next()?.parse().ok()?;
    let trigger = match (parts.next(), parts.next()) {
        (Some("triggers"), Some(n)) => n.parse().ok(),
        _ => None,
    };
    Some((slide, trigger))
}

/// Drop template triggers, then whole templates, that cannot work in a course that holds
/// only the look.
fn make_self_contained(course: &mut Course, left_out: &mut Vec<LeftOut>) {
    // Each round removes something, so this ends.
    loop {
        let found = course
            .validate()
            .into_iter()
            .filter(|i| i.severity == coursecraft_course::Severity::Error)
            .find_map(|i| index_in(&i.path, "templates"));
        let Some((at, trigger)) = found else {
            return;
        };
        let Some(template) = course.templates.get_mut(at) else {
            return;
        };
        let name = name_of(template);
        match trigger {
            Some(n) if n < template.triggers.len() => {
                template.triggers.remove(n);
                let entry = LeftOut::TemplateTriggers(name);
                if !left_out.contains(&entry) {
                    left_out.push(entry);
                }
            }
            _ => {
                course.templates.remove(at);
                left_out.push(LeftOut::Template(name));
            }
        }
    }
}

/// The pack that holds the chosen parts of `course`'s look. `media` is the course's files.
///
/// # Errors
/// [`EngineError::Invalid`] when the copy cannot be made.
pub fn build_theme_pack<'a>(
    course: &Course,
    media: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    choice: &PackChoice,
) -> Result<BuiltPack> {
    let mut left_out = Vec::new();
    let standard_designs = course.masters.is_empty();
    let templates: Vec<&Slide> = course
        .templates
        .iter()
        .filter(|t| choice.templates.contains(&t.id))
        .collect();
    let masters: Vec<Slide> = if standard_designs {
        builtin_design_probe(course, None).0.masters
    } else {
        let mut wanted: HashSet<&str> = choice.masters.iter().map(String::as_str).collect();
        wanted.extend(templates.iter().filter_map(|t| t.master.as_deref()));
        let parents: Vec<&str> = course
            .masters
            .iter()
            .filter(|m| wanted.contains(m.id.as_str()))
            .filter_map(|m| m.master.as_deref())
            .collect();
        wanted.extend(parents);
        course
            .masters
            .iter()
            .filter(|m| wanted.contains(m.id.as_str()))
            .cloned()
            .collect()
    };

    let mut pack_masters = Vec::with_capacity(masters.len());
    let mut names: HashSet<(Option<String>, String)> = HashSet::new();
    for mut master in masters {
        let name = name_of(&master);
        if !master.triggers.is_empty() || master.layers.iter().any(|l| !l.triggers.is_empty()) {
            master.triggers.clear();
            master.layers.iter_mut().for_each(|l| l.triggers.clear());
            left_out.push(LeftOut::MasterTriggers(name.clone()));
        }
        let mut found = Cleaned::default();
        let mut master = cleaned(&master, &mut found)?;
        if found.web {
            left_out.push(LeftOut::WebObjects(name.clone()));
        }
        if found.links {
            left_out.push(LeftOut::Links(name.clone()));
        }
        if master.master.is_some()
            && !names.insert((master.master.clone(), master.title.trim().to_lowercase()))
        {
            let base = master.title.trim().to_owned();
            let title = (2u32..)
                .map(|n| format!("{base} {n}"))
                .find(|t| !names.contains(&(master.master.clone(), t.to_lowercase())))
                .unwrap_or(base);
            names.insert((master.master.clone(), title.to_lowercase()));
            master.title.clone_from(&title);
            left_out.push(LeftOut::Renamed(title));
        }
        pack_masters.push(master);
    }

    let mut pack_templates = Vec::with_capacity(templates.len());
    for template in templates {
        let name = name_of(template);
        let mut found = Cleaned::default();
        let template = cleaned(template, &mut found)?;
        if found.triggers {
            left_out.push(LeftOut::TemplateTriggers(name.clone()));
        }
        if found.web {
            left_out.push(LeftOut::WebObjects(name.clone()));
        }
        if found.links {
            left_out.push(LeftOut::Links(name));
        }
        pack_templates.push(template);
    }

    let mut description = choice.description.clone();
    description.clean();
    let mut out = Course {
        schema_version: SCHEMA_VERSION,
        build_id: None,
        id: "theme-pack".to_owned(),
        title: description.name.clone(),
        slide_size: course.slide_size,
        variables: Vec::new(),
        scenes: Vec::new(),
        masters: pack_masters,
        templates: pack_templates,
        feedback_layouts: None,
        banks: Vec::new(),
        start_slide: None,
        quiz: None,
        tracking: Default::default(),
        player: Default::default(),
        theme: course.theme.clone(),
        language: course.language.clone(),
        strings: BTreeMap::new(),
        fonts: course.fonts.clone(),
        background_audio: None,
        text_styles: course.text_styles.clone(),
        comments: Vec::new(),
        resources: Vec::new(),
        glossary: Vec::new(),
        editor: Default::default(),
    };
    make_self_contained(&mut out, &mut left_out);

    // Only the named text styles and font faces the look uses.
    let used_styles: HashSet<String> = out
        .masters
        .iter()
        .chain(&out.templates)
        .flat_map(|s| {
            s.objects
                .iter()
                .chain(s.layers.iter().flat_map(|l| &l.objects))
        })
        .filter_map(|o| match &o.kind {
            coursecraft_course::ObjectKind::Text { text_style, .. } => text_style.clone(),
            _ => None,
        })
        .collect();
    out.text_styles.retain(|s| used_styles.contains(&s.id));
    let mut families: HashSet<String> = used_font_weights(&out)
        .into_iter()
        .map(|(family, _, _)| family.trim().to_lowercase())
        .collect();
    families.insert(out.theme.font.trim().to_lowercase());
    families.extend(
        out.theme
            .heading_font
            .as_ref()
            .map(|f| f.trim().to_lowercase()),
    );
    out.fonts
        .retain(|f| families.contains(&f.family.trim().to_lowercase()));

    let keys = theme_pack_media_keys(&out);
    let mut files = Vec::new();
    let mut unused = 0usize;
    for (name, bytes) in media {
        if keys.contains(name) {
            files.push((name.to_owned(), bytes.to_vec()));
        } else {
            unused = unused.saturating_add(1);
        }
    }
    if unused > 0 {
        left_out.push(LeftOut::UnusedFiles(unused));
    }
    Ok(BuiltPack {
        pack: ThemePack {
            description,
            course: out,
            media: files,
        },
        left_out,
        standard_designs,
    })
}
