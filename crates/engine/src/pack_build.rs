//! Making a theme pack out of a course: only the look is copied, and what a pack may not
//! hold is left out of the copy and reported. The course is never changed. The caller
//! checks and writes the result (`coursecraft_format::write_theme_pack`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use coursecraft_course::{
    Course, FillStyle, NextRequirement, Object, ObjectKind, PackColors, PackDescription,
    SCHEMA_VERSION, Slide, SlideCursor, SlidePlayerOverrides, StateExtraKind, Theme,
    builtin_variable_kind, theme_pack_course_issues, theme_pack_media_keys, used_font_weights,
};
use coursecraft_format::{
    ThemePack, is_bundled_font, is_safe_pack_svg_entry, is_safe_relative_path,
};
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
    /// Web objects or outside web addresses on the named master or template.
    WebObjects(String),
    /// Links to web addresses or slides on the named master or template.
    Links(String),
    /// Variable-bound input controls on the named slide master or design.
    MasterInputs(String),
    /// Slide navigation rules tied to course variables on the named master or template.
    NextRules(String),
    /// Pictures, media or fills on the named master or template whose file is missing.
    MissingMedia(String),
    /// SVG files on the named master or template that carry scripts or outside links.
    UnsafeMedia(String),
    /// A custom font whose file is missing or cannot be packed.
    MissingFont(String),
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
    master_inputs: bool,
    next_rules: bool,
    missing_media: bool,
    unsafe_media: bool,
}

impl Cleaned {
    fn record_media(&mut self, check: MediaCheck) {
        match check {
            MediaCheck::Ok => {}
            MediaCheck::Outside => self.web = true,
            MediaCheck::Unsafe => self.unsafe_media = true,
            MediaCheck::Missing => self.missing_media = true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MediaCheck {
    Ok,
    Outside,
    Unsafe,
    Missing,
}

struct MediaPool<'a> {
    safe: HashMap<&'a str, &'a [u8]>,
    unsafe_keys: HashSet<&'a str>,
}

impl<'a> MediaPool<'a> {
    fn check(&self, src: &str, require_present: bool) -> MediaCheck {
        if is_outside_src(src) {
            return MediaCheck::Outside;
        }
        let trimmed = src.trim();
        if trimmed.is_empty() {
            return MediaCheck::Ok;
        }
        if self.unsafe_keys.contains(src) || self.unsafe_keys.contains(trimmed) {
            return MediaCheck::Unsafe;
        }
        if require_present && !self.safe.contains_key(src) && !self.safe.contains_key(trimmed) {
            return MediaCheck::Missing;
        }
        MediaCheck::Ok
    }
}

fn is_outside_src(src: &str) -> bool {
    src.contains(':') || src.starts_with("//")
}

fn is_variable_input(kind: &ObjectKind) -> bool {
    matches!(
        kind,
        ObjectKind::TextEntry { .. }
            | ObjectKind::Slider { .. }
            | ObjectKind::Dial { .. }
            | ObjectKind::Checkbox { .. }
            | ObjectKind::RadioGroup { .. }
            | ObjectKind::ProgressMeter { .. }
    )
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

/// Remove scripts and links (URL and slide) from a serialised slide.
fn clean_json(value: &mut Json, found: &mut Cleaned) {
    match value {
        Json::Array(items) => {
            for item in items {
                clean_json(item, found);
            }
        }
        Json::Object(map) => {
            if let Some(Json::Array(triggers)) = map.get_mut("triggers") {
                let before = triggers.len();
                triggers.retain(|t| !is_forbidden_action(t));
                found.triggers |= triggers.len() != before;
            }
            let has_link = map.get("link").is_some_and(|link| {
                matches!(
                    link.get("type").and_then(Json::as_str),
                    Some("url" | "slide")
                )
            });
            if has_link {
                map.remove("link");
                found.links = true;
            }
            for child in map.values_mut() {
                clean_json(child, found);
            }
        }
        _ => {}
    }
}

fn clean_fill(
    fill_style: &mut Option<FillStyle>,
    pool: &MediaPool<'_>,
    require_present: bool,
    found: &mut Cleaned,
) {
    if let Some(FillStyle::Picture { src, .. }) = fill_style.as_ref() {
        let check = pool.check(src, require_present);
        if check != MediaCheck::Ok {
            *fill_style = None;
            found.record_media(check);
        }
    }
}

/// Clean one object; returns `false` when the whole object must be removed.
fn clean_object(
    obj: &mut Object,
    is_master: bool,
    pool: &MediaPool<'_>,
    found: &mut Cleaned,
) -> bool {
    if is_master && is_variable_input(&obj.kind) {
        found.master_inputs = true;
        return false;
    }
    if matches!(obj.kind, ObjectKind::Web { .. }) {
        found.web = true;
        return false;
    }
    let require_present = !obj.is_placeholder();
    match &mut obj.kind {
        ObjectKind::Image { src, .. } | ObjectKind::Lottie { src, .. } => {
            let check = pool.check(src, require_present);
            if check != MediaCheck::Ok {
                found.record_media(check);
                return false;
            }
        }
        ObjectKind::Audio { src, captions, .. } => {
            let check = pool.check(src, require_present);
            if check != MediaCheck::Ok {
                found.record_media(check);
                return false;
            }
            if let Some(cap) = captions.as_deref() {
                let c = pool.check(cap, require_present);
                if c != MediaCheck::Ok {
                    *captions = None;
                    found.record_media(c);
                }
            }
        }
        ObjectKind::Video {
            src,
            captions,
            poster,
            ..
        } => {
            let check = pool.check(src, require_present);
            if check != MediaCheck::Ok {
                found.record_media(check);
                return false;
            }
            if let Some(cap) = captions.as_deref() {
                let c = pool.check(cap, require_present);
                if c != MediaCheck::Ok {
                    *captions = None;
                    found.record_media(c);
                }
            }
            if let Some(pos) = poster.as_deref() {
                let c = pool.check(pos, require_present);
                if c != MediaCheck::Ok {
                    *poster = None;
                    found.record_media(c);
                }
            }
        }
        ObjectKind::Shape { fill_style, .. } | ObjectKind::Button { fill_style, .. } => {
            clean_fill(fill_style, pool, require_present, found);
        }
        ObjectKind::Path { path } => {
            clean_fill(&mut path.fill_style, pool, require_present, found);
        }
        _ => {}
    }

    for state in &mut obj.states {
        if let Some(src) = state.src.as_deref() {
            let c = pool.check(src.trim(), require_present);
            if c != MediaCheck::Ok {
                state.src = None;
                found.record_media(c);
            }
        }
        clean_fill(&mut state.fill_style, pool, require_present, found);
        state.extras.retain_mut(|extra| match &mut extra.kind {
            StateExtraKind::Image { src, .. } => {
                let c = pool.check(src, require_present);
                if c != MediaCheck::Ok {
                    found.record_media(c);
                    return false;
                }
                true
            }
            StateExtraKind::Shape { fill_style, .. } => {
                clean_fill(fill_style, pool, require_present, found);
                true
            }
            StateExtraKind::Path { path } => {
                clean_fill(&mut path.fill_style, pool, require_present, found);
                true
            }
            StateExtraKind::Text { .. } => true,
        });
    }
    true
}

fn clean_object_list(
    objects: &mut Vec<Object>,
    groups: &mut Vec<coursecraft_course::Group>,
    is_master: bool,
    pool: &MediaPool<'_>,
    found: &mut Cleaned,
) -> HashSet<String> {
    let mut removed = HashSet::new();
    objects.retain_mut(|obj| {
        if clean_object(obj, is_master, pool, found) {
            true
        } else {
            removed.insert(obj.id.clone());
            false
        }
    });
    if !removed.is_empty() {
        for obj in objects.iter_mut() {
            if obj.panel.as_deref().is_some_and(|p| removed.contains(p)) {
                obj.panel = None;
            }
        }
        let used_groups: HashSet<&str> =
            objects.iter().filter_map(|o| o.group.as_deref()).collect();
        groups.retain(|g| used_groups.contains(g.id.as_str()));
    }
    removed
}

fn cleaned(
    slide: &Slide,
    is_master: bool,
    pool: &MediaPool<'_>,
    found: &mut Cleaned,
) -> Result<Slide> {
    let failed = |e: serde_json::Error| EngineError::Invalid(format!("theme pack: {e}"));
    let mut value = serde_json::to_value(slide).map_err(failed)?;
    clean_json(&mut value, found);
    let mut out: Slide = serde_json::from_value(value).map_err(failed)?;
    out.pack.clear();
    out.uid.clear();
    out.notes.clear();

    if let Some(overrides) = &mut out.player
        && let Some(NextRequirement::Variable { name }) = &overrides.next_requires
        && builtin_variable_kind(name).is_none()
    {
        overrides.next_requires = None;
        found.next_rules = true;
        if *overrides == SlidePlayerOverrides::default() {
            out.player = None;
        }
    }

    clean_fill(&mut out.background_fill, pool, true, found);
    if let Some(SlideCursor::Picture { src, .. }) = out.cursor.as_ref() {
        let check = pool.check(src, true);
        if check != MediaCheck::Ok {
            out.cursor = None;
            found.record_media(check);
        }
    }
    if let Some(question) = &mut out.question {
        for choice in &mut question.choices {
            if let Some(picture) = &choice.picture {
                let check = pool.check(&picture.src, true);
                if check != MediaCheck::Ok {
                    choice.picture = None;
                    found.record_media(check);
                }
            }
        }
    }

    let removed_base = clean_object_list(&mut out.objects, &mut out.groups, is_master, pool, found);
    for layer in &mut out.layers {
        let removed_layer = clean_object_list(
            &mut layer.objects,
            &mut layer.groups,
            is_master,
            pool,
            found,
        );
        if !removed_base.is_empty() {
            layer
                .hidden_base_objects
                .retain(|id| !removed_base.contains(id));
        }
        if !removed_layer.is_empty() {
            if layer
                .dialog_label
                .as_deref()
                .is_some_and(|id| removed_layer.contains(id))
            {
                layer.dialog_label = None;
            }
            if layer
                .dialog_description
                .as_deref()
                .is_some_and(|id| removed_layer.contains(id))
            {
                layer.dialog_description = None;
            }
        }
    }
    Ok(out)
}

fn push_unique(left_out: &mut Vec<LeftOut>, item: LeftOut) {
    if !left_out.contains(&item) {
        left_out.push(item);
    }
}

fn push_cleaned(left_out: &mut Vec<LeftOut>, name: &str, found: &Cleaned) {
    if found.triggers {
        push_unique(left_out, LeftOut::TemplateTriggers(name.to_owned()));
    }
    if found.web {
        push_unique(left_out, LeftOut::WebObjects(name.to_owned()));
    }
    if found.links {
        push_unique(left_out, LeftOut::Links(name.to_owned()));
    }
    if found.master_inputs {
        push_unique(left_out, LeftOut::MasterInputs(name.to_owned()));
    }
    if found.next_rules {
        push_unique(left_out, LeftOut::NextRules(name.to_owned()));
    }
    if found.missing_media {
        push_unique(left_out, LeftOut::MissingMedia(name.to_owned()));
    }
    if found.unsafe_media {
        push_unique(left_out, LeftOut::UnsafeMedia(name.to_owned()));
    }
}

fn name_of(slide: &Slide) -> String {
    let title = slide.title.trim();
    if title.is_empty() {
        slide.id.clone()
    } else {
        title.to_owned()
    }
}

enum TemplateIssue {
    Trigger(usize, usize),
    LayerTrigger(usize, usize, usize),
    Whole(usize),
}

/// The template (and optional base or layer trigger) named by an issue path.
fn template_issue(path: &str) -> Option<TemplateIssue> {
    let mut parts = path.strip_prefix('/')?.split('/');
    if parts.next()? != "templates" {
        return None;
    }
    let slide = parts.next()?.parse().ok()?;
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("triggers"), Some(n), _, _) => Some(TemplateIssue::Trigger(slide, n.parse().ok()?)),
        (Some("layers"), Some(layer), Some("triggers"), Some(n)) => Some(
            TemplateIssue::LayerTrigger(slide, layer.parse().ok()?, n.parse().ok()?),
        ),
        _ => Some(TemplateIssue::Whole(slide)),
    }
}

/// Drop template triggers (base and layer), then whole templates, that cannot work in a
/// pack course.
fn make_self_contained(course: &mut Course, media_names: &[&str], left_out: &mut Vec<LeftOut>) {
    // Each round removes something, so this ends.
    loop {
        let found = theme_pack_course_issues(course, media_names, &is_bundled_font)
            .into_iter()
            .filter(|i| i.severity == coursecraft_course::Severity::Error)
            .find_map(|i| template_issue(&i.path));
        let Some(issue) = found else {
            return;
        };
        match issue {
            TemplateIssue::Trigger(at, n) => {
                let Some(template) = course.templates.get_mut(at) else {
                    return;
                };
                let name = name_of(template);
                if n < template.triggers.len() {
                    template.triggers.remove(n);
                    push_unique(left_out, LeftOut::TemplateTriggers(name));
                } else {
                    course.templates.remove(at);
                    left_out.push(LeftOut::Template(name));
                }
            }
            TemplateIssue::LayerTrigger(at, layer_idx, n) => {
                let Some(template) = course.templates.get_mut(at) else {
                    return;
                };
                let name = name_of(template);
                if let Some(layer) = template.layers.get_mut(layer_idx)
                    && n < layer.triggers.len()
                {
                    layer.triggers.remove(n);
                    push_unique(left_out, LeftOut::TemplateTriggers(name));
                } else {
                    course.templates.remove(at);
                    left_out.push(LeftOut::Template(name));
                }
            }
            TemplateIssue::Whole(at) => {
                let Some(template) = course.templates.get(at) else {
                    return;
                };
                let name = name_of(template);
                course.templates.remove(at);
                left_out.push(LeftOut::Template(name));
            }
        }
    }
}

fn filter_styles_and_fonts(out: &mut Course, pool: &MediaPool<'_>, left_out: &mut Vec<LeftOut>) {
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
            ObjectKind::Text { text_style, .. } => text_style.clone(),
            _ => None,
        })
        .collect();
    out.text_styles.retain(|s| used_styles.contains(&s.id));
    let mut families: HashSet<String> = used_font_weights(out)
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
    out.fonts.retain(|f| {
        if !families.contains(&f.family.trim().to_lowercase()) {
            return false;
        }
        if pool.check(&f.src, true) == MediaCheck::Ok && !f.src.trim().is_empty() {
            true
        } else {
            push_unique(left_out, LeftOut::MissingFont(f.family.clone()));
            false
        }
    });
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
    let raw_media: Vec<(&'a str, &'a [u8])> = media.into_iter().collect();
    let mut safe = HashMap::new();
    let mut unsafe_keys = HashSet::new();
    let mut seen_lower = HashSet::new();
    for &(name, bytes) in &raw_media {
        if !is_safe_relative_path(name)
            || !seen_lower.insert(name.to_ascii_lowercase())
            || !is_safe_pack_svg_entry(name, bytes)
        {
            unsafe_keys.insert(name);
        } else {
            safe.insert(name, bytes);
        }
    }
    let pool = MediaPool { safe, unsafe_keys };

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
        let mut master = cleaned(&master, true, &pool, &mut found)?;
        push_cleaned(&mut left_out, &name, &found);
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
        let template = cleaned(template, false, &pool, &mut found)?;
        push_cleaned(&mut left_out, &name, &found);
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
    filter_styles_and_fonts(&mut out, &pool, &mut left_out);
    let safe_names: Vec<&str> = pool.safe.keys().copied().collect();
    make_self_contained(&mut out, &safe_names, &mut left_out);
    filter_styles_and_fonts(&mut out, &pool, &mut left_out);

    let keys = theme_pack_media_keys(&out);
    let mut files = Vec::new();
    let mut unused = 0usize;
    for (name, bytes) in raw_media {
        if pool.unsafe_keys.contains(name) {
            continue;
        }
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
