//! Applying a theme pack to a course: `theme.apply_pack` and the read-only
//! `theme.pack_preview`, both over one function, and [`prepare_pack_media`] for the caller
//! that holds the files. See `docs/spec/theme-pack.md`, Applying a pack.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use coursecraft_course::{
    ALL_THEME_COLOR_SLOTS, Course, FontStyle, Object, PackDescription, PlaceholderKind,
    PlayerTheme, Scene, Severity, Slide, Theme, all_used_font_families, builtin_design_key,
    design_contrast_snapshot, design_fit, fix_design_contrast, is_builtin_text_style,
    normalize_hex, stable_uid, theme_pack_course_issues, theme_pack_media_keys,
    transcript_sidecar_src, used_font_weights,
};
use serde_json::{Value as Json, json};

use super::design::{apply_design, natural_sizes};
use super::slide::remap_object_glues;
use super::{bad, builtin_designs, opt, req, spotlight};
use crate::slide_size::{ResizeMode, set_slide_size};
use crate::{EngineError, Result, Session};

/// Longest object id kept as it is under the pack's prefix.
const MAX_PREFIXED_ID: usize = 100;

// ---------------------------------------------------------------- where a master came from

/// `(pack id, id in the pack, print)` of a master a pack brought.
fn origin(slide: &Slide) -> Option<(&str, &str, &str)> {
    let mut parts = slide.pack.splitn(3, '|');
    Some((parts.next()?, parts.next()?, parts.next()?))
}

/// A print of what a master looks like, whatever its id and parent.
pub(super) fn print_of(slide: &Slide) -> String {
    let mut plain = slide.clone();
    plain.id.clear();
    plain.uid.clear();
    plain.pack.clear();
    plain.master = None;
    plain.preserve = false;
    stable_uid(&[&serde_json::to_vec(&plain).unwrap_or_default()])
}

fn stamp(master: &mut Slide, pack: &str, source: &str) {
    master.pack = format!("{pack}|{source}|{}", print_of(master));
}

/// Whether a pack master is still as it was brought.
fn is_clean(master: &Slide) -> bool {
    origin(master).is_some_and(|(_, _, print)| print == print_of(master))
}

/// The masters and templates to hand to [`restamp_clean`], taken before a course-wide
/// change: none when the course holds nothing from a theme pack.
pub(crate) fn pack_masters(course: &Course) -> Vec<Slide> {
    let stamped = || course.masters.iter().chain(&course.templates);
    if stamped().all(|m| m.pack.is_empty()) {
        Vec::new()
    } else {
        stamped().filter(|m| !m.pack.is_empty()).cloned().collect()
    }
}

/// After a change that recolours or rescales the whole course, keep the pack masters and
/// templates the author had not edited counting as not edited.
pub(crate) fn restamp_clean(before: &[Slide], after: &mut Course) {
    let clean: HashSet<&str> = before
        .iter()
        .filter(|m| !m.pack.is_empty() && is_clean(m))
        .map(|m| m.id.as_str())
        .collect();
    for master in after.masters.iter_mut().chain(&mut after.templates) {
        if clean.contains(master.id.as_str())
            && let Some((pack, source, _)) = origin(master)
        {
            let (pack, source) = (pack.to_owned(), source.to_owned());
            stamp(master, &pack, &source);
        }
    }
}

// ---------------------------------------------------------------- what the command did

#[derive(Debug, Default)]
struct Report {
    moved: Vec<Json>,
    kept: Vec<Json>,
    added: Vec<String>,
    updated: Vec<String>,
    edited: Vec<String>,
    removed: Vec<String>,
    templates_added: Vec<String>,
    templates_updated: Vec<String>,
    templates_edited: Vec<String>,
    fonts_added: Vec<String>,
    fonts_missing: Vec<String>,
    fitted_inside: Vec<String>,
    colors: usize,
    contrast_fixes: usize,
}

impl Report {
    fn keep(&mut self, slide: &str, reason: impl Into<String>) {
        self.kept
            .push(json!({ "slide": slide, "reason": reason.into() }));
    }

    fn into_json(self, changed: bool) -> Json {
        json!({
            "changed": changed,
            "slides_moved": self.moved,
            "slides_kept": self.kept,
            "designs_added": self.added,
            "designs_updated": self.updated,
            "designs_kept_edited": self.edited,
            "designs_removed": self.removed,
            "templates_added": self.templates_added,
            "templates_updated": self.templates_updated,
            "templates_kept_edited": self.templates_edited,
            "fonts_added": self.fonts_added,
            "fonts_missing": self.fonts_missing,
            "fitted_inside": self.fitted_inside,
            "colors_changed": self.colors,
            "contrast_fixes": self.contrast_fixes,
        })
    }
}

#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PackWork {
    /// Layouts of the course matched against the pack's designs.
    pub(crate) layouts_matched: usize,
    /// Slides asked whether they fit a design.
    pub(crate) fits: usize,
}

#[cfg(test)]
thread_local! {
    static PACK_WORK: std::cell::Cell<PackWork> = const {
        std::cell::Cell::new(PackWork { layouts_matched: 0, fits: 0 })
    };
}

#[cfg(test)]
pub(crate) fn reset_pack_work() {
    PACK_WORK.set(PackWork::default());
}

#[cfg(test)]
pub(crate) fn pack_work() -> PackWork {
    PACK_WORK.get()
}

#[cfg(test)]
fn count(change: impl FnOnce(&mut PackWork)) {
    PACK_WORK.with(|cell| {
        let mut work = cell.get();
        change(&mut work);
        cell.set(work);
    });
}

// ---------------------------------------------------------------- reading the request

struct Request {
    description: PackDescription,
    pack: Course,
    variant: Option<String>,
    designs: bool,
    templates: bool,
    sizes: BTreeMap<String, f32>,
}

fn read_request(cmd: &str, p: &Json) -> Result<Request> {
    if !p.get("description").is_some_and(Json::is_object) {
        return Err(bad(cmd, "`description` must be an object"));
    }
    let mut description: PackDescription = req(cmd, p, "description")?;
    description.clean();
    if let Some(problem) = description.problems().first() {
        return Err(bad(cmd, format!("{}: {}", problem.path, problem.message)));
    }
    let pack: Course = req(cmd, p, "course")?;
    let held = theme_pack_media_keys(&pack);
    let held: Vec<&str> = held.iter().map(String::as_str).collect();
    let issues = theme_pack_course_issues(&pack, &held, &coursecraft_format::is_bundled_font);
    if let Some(issue) = issues.iter().find(|i| i.severity == Severity::Error) {
        return Err(EngineError::Invalid(format!(
            "the theme pack has errors: {} ({})",
            issue.message, issue.path
        )));
    }
    Ok(Request {
        description,
        pack,
        variant: opt(cmd, p, "variant")?,
        designs: opt(cmd, p, "designs")?.unwrap_or(true),
        templates: opt(cmd, p, "templates")?.unwrap_or(true),
        sizes: natural_sizes(cmd, p)?,
    })
}

/// The pack's course at this course's slide size and in the asked variant's colours.
fn prepare(cmd: &str, course: &Course, request: &Request) -> Result<Course> {
    let failed = |e: coursecraft_course::RecolorError| EngineError::Invalid(format!("{cmd}: {e}"));
    let mut pack = request.pack.clone();
    if pack.slide_size != course.slide_size {
        let before = pack.clone();
        set_slide_size(
            &mut pack,
            course.slide_size.w,
            course.slide_size.h,
            ResizeMode::Scale,
        );
        // Built-in designs are drawn in proportion to the slide, so they are drawn
        // again rather than left scaled.
        builtin_designs::redraw_designs(&before, &mut pack);
    }
    if let Some(name) = &request.variant {
        let colors = request
            .description
            .variants
            .iter()
            .find(|v| v.name == *name)
            .map(|v| &v.colors)
            .ok_or_else(|| {
                EngineError::NotFound(format!("the theme pack has no colour variant {name:?}"))
            })?;
        let value = serde_json::to_value(colors)
            .map_err(|e| EngineError::Invalid(format!("{cmd}: {e}")))?;
        let mut theme = pack.theme.clone();
        for slot in ALL_THEME_COLOR_SLOTS {
            let color = match value.get(slot.key()).and_then(Json::as_str) {
                Some(raw) => Some(coursecraft_course::Color(normalize_hex(raw).ok_or_else(
                    || bad(cmd, format!("variant colour {raw:?} is not a colour")),
                )?)),
                None => None,
            };
            theme.set_slot(slot, color);
        }
        pack = builtin_designs::apply_theme(&pack, &theme)
            .map_err(failed)?
            .0;
    }
    builtin_designs::face_language(&mut pack, course.language.as_deref());
    for master in &mut pack.masters {
        crate::connectors::reroute_connectors_in_slide(master);
    }
    Ok(pack)
}

/// The theme the course takes: the pack's colours and fonts. The author's colour palette
/// and player bar stay where the pack does not set its own.
fn target_theme(course: &Theme, pack: &Theme) -> Theme {
    let mut theme = course.clone();
    for slot in ALL_THEME_COLOR_SLOTS {
        let new = pack.slot(slot).cloned();
        // The same colour written another way is not a change.
        let same = match (course.slot(slot), &new) {
            (Some(old), Some(new)) => normalize_hex(&old.0)
                .is_some_and(|old| normalize_hex(&new.0).as_ref() == Some(&old)),
            _ => false,
        };
        if !same {
            theme.set_slot(slot, new);
        }
    }
    theme.font.clone_from(&pack.font);
    theme.heading_font.clone_from(&pack.heading_font);
    theme.font_weight = pack.font_weight;
    theme.heading_font_weight = pack.heading_font_weight;
    if pack.player != PlayerTheme::default() {
        theme.player = pack.player.clone();
    }
    if !pack.palette.is_empty() {
        theme.palette.clone_from(&pack.palette);
    }
    theme
}

// ---------------------------------------------------------------- fonts

fn font_key(face: &coursecraft_course::FontFace) -> (String, String, u16) {
    let bold = matches!(face.style, FontStyle::Bold | FontStyle::BoldItalic);
    (
        face.family.trim().to_lowercase(),
        format!("{:?}", face.style),
        face.weight.unwrap_or(if bold { 700 } else { 400 }),
    )
}

/// Drop font faces brought by earlier packs when nothing in `course` uses their family any
/// more (and the incoming pack does not bring the same face). Author-embedded faces are
/// never in `earlier_pack_fonts` and are never removed.
fn remove_unused_pack_fonts(
    course: &mut Course,
    pack: &Course,
    earlier_pack_fonts: &BTreeSet<String>,
) {
    if earlier_pack_fonts.is_empty() {
        return;
    }
    let used = all_used_font_families(course);
    let incoming: HashSet<_> = pack.fonts.iter().map(font_key).collect();
    course.fonts.retain(|face| {
        !earlier_pack_fonts.contains(&face.src)
            || incoming.contains(&font_key(face))
            || used.contains(&face.family.trim().to_lowercase())
    });
    course
        .editor
        .pack_fonts
        .retain(|src| course.fonts.iter().any(|face| face.src == *src));
}

fn add_fonts(course: &mut Course, pack: &Course, report: &mut Report) {
    let mut have: HashSet<_> = course.fonts.iter().map(font_key).collect();
    for face in &pack.fonts {
        if have.insert(font_key(face)) {
            let author_owns_src = course
                .fonts
                .iter()
                .any(|f| f.src == face.src && !course.editor.pack_fonts.contains(&f.src));
            course.fonts.push(face.clone());
            if !author_owns_src {
                course.editor.pack_fonts.insert(face.src.clone());
            }
            report.fonts_added.push(face.family.clone());
        }
    }
    let mut wanted: Vec<String> = used_font_weights(pack)
        .into_iter()
        .map(|(family, _, _)| family)
        .collect();
    wanted.push(pack.theme.font.clone());
    wanted.extend(pack.theme.heading_font.clone());
    let mut seen = HashSet::new();
    for family in wanted {
        let family = family.trim();
        if !family.is_empty()
            && seen.insert(family.to_lowercase())
            && !course.has_font_family(family)
            && !coursecraft_format::is_bundled_font(family)
        {
            report.fonts_missing.push(family.to_owned());
        }
    }
}

// ---------------------------------------------------------------- bringing masters in

/// `base`, or `base-2`, `base-3` and so on: the first not in `taken`.
fn free_id(base: &str, taken: &mut BTreeSet<String>) -> String {
    let base: String = base.chars().take(100).collect();
    let id = std::iter::once(base.clone())
        .chain((2u64..).map(|n| format!("{base}-{n}")))
        .find(|id| !taken.contains(id))
        .unwrap_or_else(|| base.clone());
    taken.insert(id.clone());
    id
}

/// Rename the decorations, groups and other fixed objects of the pack's own designs, so
/// that they cannot share an id with an object or group on a slide. Places and layers
/// keep their ids; unedited built-in designs stay as their builder draws them.
fn prefix_objects(master: &mut Slide, pack_id: &str, is_builtin: bool) {
    if is_builtin {
        return;
    }
    let tag: String = stable_uid(&[b"pack", pack_id.as_bytes()])
        .chars()
        .take(8)
        .collect();
    let base_for = |id: &str| {
        let new = format!("p{tag}-{id}");
        if new.len() <= MAX_PREFIXED_ID {
            new
        } else {
            format!("p{tag}-{}", stable_uid(&[id.as_bytes()]))
        }
    };
    // Seed with every id that stays as it is (places and layers) so renamed objects and
    // groups never collide with them or with one another.
    let mut taken: BTreeSet<String> = master
        .objects
        .iter()
        .chain(master.layers.iter().flat_map(|l| &l.objects))
        .filter(|o| o.is_placeholder())
        .map(|o| o.id.clone())
        .chain(master.layers.iter().map(|l| l.id.clone()))
        .collect();
    // Places map to themselves: a reference to one would otherwise be dropped.
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for o in master
        .objects
        .iter()
        .chain(master.layers.iter().flat_map(|l| &l.objects))
    {
        let new = if o.is_placeholder() {
            o.id.clone()
        } else {
            free_id(&base_for(&o.id), &mut taken)
        };
        map.insert(o.id.clone(), new);
    }
    let mut group_map: BTreeMap<String, String> = BTreeMap::new();
    for gid in master
        .groups
        .iter()
        .map(|g| &g.id)
        .chain(
            master
                .layers
                .iter()
                .flat_map(|l| l.groups.iter().map(|g| &g.id)),
        )
        .chain(master.objects.iter().filter_map(|o| o.group.as_ref()))
        .chain(
            master
                .layers
                .iter()
                .flat_map(|l| l.objects.iter().filter_map(|o| o.group.as_ref())),
        )
    {
        if !group_map.contains_key(gid) {
            let new = free_id(&base_for(gid), &mut taken);
            group_map.insert(gid.clone(), new);
        }
    }
    let apply = |objects: &mut Vec<Object>, groups: &mut [coursecraft_course::Group]| {
        remap_object_glues(objects, &map);
        for group in groups {
            if let Some(new) = group_map.get(&group.id) {
                group.id.clone_from(new);
            }
        }
        for object in objects {
            if let Some(new) = map.get(&object.id) {
                object.id.clone_from(new);
            }
            if let Some(gid) = &mut object.group
                && let Some(new) = group_map.get(gid)
            {
                gid.clone_from(new);
            }
            spotlight::remap_copied_targets(&mut object.kind, &|id| {
                map.get(id).or_else(|| group_map.get(id)).cloned()
            });
        }
    };
    apply(&mut master.objects, &mut master.groups);
    for layer in &mut master.layers {
        apply(&mut layer.objects, &mut layer.groups);
        for id in layer
            .dialog_label
            .iter_mut()
            .chain(layer.dialog_description.iter_mut())
            .chain(layer.hidden_base_objects.iter_mut())
        {
            if let Some(new) = map.get(id) {
                id.clone_from(new);
            }
        }
    }
}

fn each_text_style(value: &mut Json, map: &BTreeMap<String, Option<String>>) {
    match value {
        Json::Array(items) => items.iter_mut().for_each(|v| each_text_style(v, map)),
        Json::Object(object) => {
            if let Some(new) = object
                .get("text_style")
                .and_then(Json::as_str)
                .and_then(|id| map.get(id))
            {
                match new {
                    Some(new) => object.insert("text_style".to_owned(), json!(new)),
                    None => object.remove("text_style"),
                };
            }
            object.values_mut().for_each(|v| each_text_style(v, map));
        }
        _ => {}
    }
}

/// Bring the named text styles the pack's designs use, and point the designs at them.
fn bring_text_styles(course: &mut Course, pack: &Course, masters: &mut [Slide]) -> Result<()> {
    let mut used = BTreeSet::new();
    for master in masters.iter() {
        for object in master
            .objects
            .iter()
            .chain(master.layers.iter().flat_map(|l| &l.objects))
        {
            if let coursecraft_course::ObjectKind::Text {
                text_style: Some(id),
                ..
            } = &object.kind
            {
                used.insert(id.clone());
            }
        }
    }
    let mut taken: BTreeSet<String> = course.text_styles.iter().map(|s| s.id.clone()).collect();
    let mut map: BTreeMap<String, Option<String>> = BTreeMap::new();
    for style in &pack.text_styles {
        if is_builtin_text_style(&style.id) || !used.contains(&style.id) {
            continue;
        }
        let same = course.text_styles.iter().find(|s| {
            s.name == style.name && s.style == style.style && s.paragraphs == style.paragraphs
        });
        let new = if let Some(same) = same {
            Some(same.id.clone())
        } else if course.text_styles.len() < coursecraft_course::MAX_TEXT_STYLES {
            let id = free_id(&style.id, &mut taken);
            let mut added = style.clone();
            added.id.clone_from(&id);
            course.text_styles.push(added);
            Some(id)
        } else {
            None
        };
        if new.as_deref() != Some(style.id.as_str()) {
            map.insert(style.id.clone(), new);
        }
    }
    if map.is_empty() {
        return Ok(());
    }
    for master in masters {
        let mut value = serde_json::to_value(&*master)
            .map_err(|e| EngineError::Invalid(format!("theme pack design: {e}")))?;
        each_text_style(&mut value, &map);
        *master = serde_json::from_value(value)
            .map_err(|e| EngineError::Invalid(format!("theme pack design: {e}")))?;
    }
    Ok(())
}

/// The pack's masters in the course, in the pack's order: parents first.
struct Brought {
    /// The course ids of the pack's designs.
    layouts: Vec<String>,
    /// The course ids of all of the pack's masters.
    all: HashSet<String>,
    /// The course ids of pack masters updated in place during this apply.
    updated: HashSet<String>,
    /// The pack's first slide master.
    main: Option<String>,
    /// The course id of each of the pack's masters, by its id in the pack.
    ids: HashMap<String, String>,
}

/// Add the pack's slide masters and designs, or update the ones this pack brought before.
/// `clean` holds the masters the author had not changed before the colours moved.
fn bring_masters(
    course: &mut Course,
    pack: &Course,
    pack_id: &str,
    clean: &HashSet<String>,
    report: &mut Report,
) -> Result<Brought> {
    let tops = pack.masters.iter().filter(|m| m.master.is_none());
    let layouts = pack
        .masters
        .iter()
        .filter(|m| pack.layout_parent(m).is_some());
    let mut sources: Vec<Slide> = tops.chain(layouts).cloned().collect();
    let source_ids: Vec<String> = sources.iter().map(|m| m.id.clone()).collect();
    for master in &mut sources {
        let is_builtin = builtin_designs::is_unedited(pack, master);
        prefix_objects(master, pack_id, is_builtin);
        master.pack.clear();
        master.uid.clear();
    }
    bring_text_styles(course, pack, &mut sources)?;

    let existing: HashMap<String, usize> = course
        .masters
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let (pack, source, _) = origin(m)?;
            (pack == pack_id).then(|| (source.to_owned(), i))
        })
        .collect();
    let mut taken: BTreeSet<String> = course.taken_slide_ids().map(str::to_owned).collect();
    let mut ids: HashMap<&str, String> = HashMap::new();
    let mut brought = Brought {
        layouts: Vec::new(),
        all: HashSet::new(),
        updated: HashSet::new(),
        main: None,
        ids: HashMap::new(),
    };
    let mut new_families: Vec<Slide> = Vec::new();
    let mut new_layouts: Vec<Slide> = Vec::new();
    for (mut master, source) in sources.into_iter().zip(&source_ids) {
        let parent = match &master.master {
            Some(parent) => ids.get(parent.as_str()).cloned(),
            None => None,
        };
        let is_layout = master.master.is_some();
        let found = existing.get(source).copied();
        let id = match found.and_then(|i| course.masters.get(i)) {
            Some(m) => m.id.clone(),
            None => {
                let base = builtin_design_key(source)
                    .map_or_else(|| source.clone(), |key| format!("design-{key}"));
                free_id(&base, &mut taken)
            }
        };
        ids.insert(source.as_str(), id.clone());
        master.id.clone_from(&id);
        master.master = parent;
        brought.all.insert(id.clone());
        if is_layout {
            brought.layouts.push(id.clone());
        } else if brought.main.is_none() {
            brought.main = Some(id.clone());
        }
        stamp(&mut master, pack_id, source);
        let Some(current) = found.and_then(|i| course.masters.get_mut(i)) else {
            report.added.push(id);
            let in_course = master
                .master
                .as_deref()
                .is_some_and(|p| course.master(p).is_some());
            if in_course {
                new_layouts.push(master);
            } else {
                new_families.push(master);
            }
            continue;
        };
        if print_of(current) == print_of(&master) {
            current.pack = master.pack;
        } else if clean.contains(&current.id) {
            master.master.clone_from(&current.master);
            master.uid.clone_from(&current.uid);
            master.preserve = current.preserve;
            *current = master;
            brought.updated.insert(id.clone());
            report.updated.push(id);
        } else {
            report.edited.push(id);
        }
    }
    for layout in new_layouts {
        let at = course
            .masters
            .iter()
            .rposition(|m| {
                Some(m.id.as_str()) == layout.master.as_deref() || m.master == layout.master
            })
            .map_or(course.masters.len(), |i| i.saturating_add(1));
        course.masters.insert(at.min(course.masters.len()), layout);
    }
    // In front, so that the pack's slide master is the one new slides and designs use.
    course.masters.splice(0..0, new_families);
    brought.ids = ids
        .into_iter()
        .map(|(source, id)| (source.to_owned(), id))
        .collect();
    Ok(brought)
}

// ---------------------------------------------------------------- bringing templates in

/// Point a template's references to its own slide id at its new one.
fn rename_self(value: &mut Json, old: &str, new: &str) {
    match value {
        Json::Array(items) => items.iter_mut().for_each(|v| rename_self(v, old, new)),
        Json::Object(map) => {
            for (key, child) in map {
                if key == "slide" && child.as_str() == Some(old) {
                    *child = json!(new);
                } else if key == "target" && child.get("id").and_then(Json::as_str) == Some(old) {
                    *child = json!({ "id": new });
                } else {
                    rename_self(child, old, new);
                }
            }
        }
        _ => {}
    }
}

/// Add the pack's slide templates on the designs it brought, or update the ones this pack
/// brought before. `clean` holds the templates the author had not changed.
fn bring_templates(
    course: &mut Course,
    pack: &Course,
    pack_id: &str,
    brought: &Brought,
    clean: &HashSet<String>,
    report: &mut Report,
) -> Result<()> {
    if pack.templates.is_empty() {
        return Ok(());
    }
    let mut sources = pack.templates.clone();
    let source_ids: Vec<String> = sources.iter().map(|t| t.id.clone()).collect();
    bring_text_styles(course, pack, &mut sources)?;
    let existing: HashMap<String, usize> = course
        .templates
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let (pack, source, _) = origin(t)?;
            (pack == pack_id).then(|| (source.to_owned(), i))
        })
        .collect();
    let mut taken: BTreeSet<String> = course.taken_slide_ids().map(str::to_owned).collect();
    for (mut template, source) in sources.into_iter().zip(&source_ids) {
        let found = existing.get(source).copied();
        let id = match found.and_then(|i| course.templates.get(i)) {
            Some(t) => t.id.clone(),
            None => free_id(source, &mut taken),
        };
        template.uid.clear();
        template.pack.clear();
        template.master = template
            .master
            .take()
            .and_then(|m| brought.ids.get(&m).cloned());
        if id != *source {
            let failed =
                |e: serde_json::Error| EngineError::Invalid(format!("theme pack template: {e}"));
            let mut value = serde_json::to_value(&template).map_err(failed)?;
            rename_self(&mut value, source, &id);
            template = serde_json::from_value(value).map_err(failed)?;
        }
        template.id.clone_from(&id);
        stamp(&mut template, pack_id, source);
        let Some(current) = found.and_then(|i| course.templates.get_mut(i)) else {
            report.templates_added.push(id);
            course.templates.push(template);
            continue;
        };
        if print_of(current) == print_of(&template) && current.master == template.master {
            current.pack = template.pack;
        } else if clean.contains(&current.id) {
            template.uid.clone_from(&current.uid);
            *current = template;
            report.templates_updated.push(id);
        } else {
            report.templates_edited.push(id);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- moving slides

/// The places of a design, as how many of each kind.
fn places_of(course: &Course, layout: &str) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for place in course.design_places(layout) {
        if let Some(kind) = place.placeholder
            && !place.editor_hidden
        {
            *out.entry(PlaceholderKind::id(kind)).or_insert(0) += 1;
        }
    }
    out
}

/// The designs of the pack a layout of the course may move to, best first.
fn candidates(course: &Course, brought: &Brought, layout: &str) -> Vec<String> {
    #[cfg(test)]
    count(|w| w.layouts_matched += 1);
    let key = builtin_design_key(layout);
    let name = course
        .master(layout)
        .map(|m| m.title.trim().to_lowercase())
        .unwrap_or_default();
    let mut out: Vec<String> = brought
        .layouts
        .iter()
        .filter(|id| {
            course.master(id).is_some_and(|m| {
                (key.is_some() && builtin_design_key(id) == key)
                    || (!name.is_empty() && m.title.trim().to_lowercase() == name)
            })
        })
        .cloned()
        .collect();
    let places = places_of(course, layout);
    let mut same = brought
        .layouts
        .iter()
        .filter(|id| places_of(course, id) == places);
    if let (Some(only), None) = (same.next(), same.next())
        && !out.contains(only)
    {
        out.push(only.clone());
    }
    out
}

/// Re-link and propagate placeholders on `sid` whose id changed or disappeared when
/// `master` was updated in place, preserving any frame or style the author changed by hand.
fn relink_updated_placeholders(s: &mut Session, before: &Course, sid: &str, master: &str) {
    let old_places: Vec<Object> = before.design_places(master).into_iter().cloned().collect();
    let new_places: Vec<Object> = s
        .course
        .design_places(master)
        .into_iter()
        .cloned()
        .collect();
    let new_by_id: HashMap<&str, &Object> = new_places.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut claimed: HashSet<String> = HashSet::new();
    let mut orphans: Vec<(String, Object)> = Vec::new();
    if let Some(before_slide) = before.play_slide(sid) {
        for old_ph in old_places {
            let Some(kind) = old_ph.placeholder else {
                continue;
            };
            let Some(filler) = before_slide.place_filler(&old_ph.id, kind) else {
                continue;
            };
            let still_same = new_by_id
                .get(old_ph.id.as_str())
                .is_some_and(|p| p.placeholder.is_some_and(|k| k.matches_kind(&filler.kind)));
            if still_same {
                claimed.insert(old_ph.id);
            } else {
                orphans.push((filler.id.clone(), old_ph));
            }
        }
    }
    let Some(slide) = s.course.play_slide_mut(sid) else {
        return;
    };
    for obj in &slide.objects {
        let pid = obj.place_id();
        if new_by_id
            .get(pid)
            .is_some_and(|p| p.placeholder.is_some_and(|k| k.matches_kind(&obj.kind)))
        {
            claimed.insert(pid.to_owned());
        }
    }
    let visible_new: Vec<&Object> = new_places.iter().filter(|p| !p.editor_hidden).collect();
    for (obj_id, old_ph) in orphans {
        let Some(obj) = slide.objects.iter_mut().find(|o| o.id == obj_id) else {
            continue;
        };
        let target = visible_new
            .iter()
            .copied()
            .find(|p| !claimed.contains(&p.id) && p.placeholder == old_ph.placeholder)
            .or_else(|| {
                visible_new.iter().copied().find(|p| {
                    !claimed.contains(&p.id)
                        && p.placeholder.is_some_and(|k| k.matches_kind(&obj.kind))
                })
            });
        if let Some(new_ph) = target {
            claimed.insert(new_ph.id.clone());
            obj.place = (obj.id != new_ph.id).then(|| new_ph.id.clone());
            super::slide::sync_filled_placeholder_from_master(obj, &old_ph, new_ph);
        } else {
            obj.place = None;
        }
    }
    slide
        .hidden_placeholders
        .retain(|p| new_by_id.contains_key(p.as_str()));
    for obj in &mut slide.objects {
        if let Some(p) = obj.place.as_deref()
            && !p.is_empty()
            && !new_by_id
                .get(p)
                .is_some_and(|pl| pl.placeholder.is_some_and(|k| k.matches_kind(&obj.kind)))
        {
            obj.place = None;
        }
    }
}

/// Propagate placeholder edits and contrast fixes onto slides already using a pack master
/// or layout that `bring_masters` updated in place.
fn update_slides_on_updated_masters(
    s: &mut Session,
    before_bring: &Course,
    updated: &HashSet<String>,
    report: &mut Report,
) {
    if updated.is_empty() {
        return;
    }
    let mut before = before_bring.clone();
    let before_templates = std::mem::take(&mut before.templates);
    before.scenes.push(Scene {
        id: String::new(),
        title: String::new(),
        start_slide: None,
        slides: before_templates,
    });
    // Propagate edits for placeholders that kept the same id (preserving author overrides).
    super::propagate_master_placeholder_edits(&before, &mut s.course);
    let affected: Vec<(String, String)> = s
        .course
        .scenes
        .iter()
        .flat_map(|scene| &scene.slides)
        .chain(s.course.banks.iter().flat_map(|b| &b.slides))
        .filter_map(|slide| {
            let master = slide.master.as_ref()?;
            let parent_updated = s
                .course
                .master(master)
                .and_then(|m| m.master.as_ref())
                .is_some_and(|p| updated.contains(p));
            (updated.contains(master) || parent_updated).then(|| (slide.id.clone(), master.clone()))
        })
        .collect();
    for (id, master) in affected {
        let contrast_before = design_contrast_snapshot(&before, &id);
        relink_updated_placeholders(s, &before, &id, &master);
        let lost_title = s.course.play_slide(&id).is_some_and(|slide| {
            slide.title_from_slide == Some(true) && !s.course.slide_has_title_source(slide)
        });
        if lost_title && let Some(slide) = s.course.play_slide_mut(&id) {
            slide.title_from_slide = None;
        }
        if let Some(slide) = s.course.play_slide_mut(&id) {
            super::spotlight::sync_frames(slide);
        }
        report.contrast_fixes = report.contrast_fixes.saturating_add(fix_design_contrast(
            &mut s.course,
            &id,
            &BTreeSet::new(),
            &contrast_before,
        ));
    }
}

/// Move every slide, bank slide and course template to the pack's matching design.
fn move_slides(
    s: &mut Session,
    brought: &Brought,
    before_bring: Option<&Course>,
    old_main: Option<&str>,
    sizes: &BTreeMap<String, f32>,
    report: &mut Report,
) -> Result<()> {
    // Templates are not found by the commands that move slides, so they sit in a scene
    // of their own while they move.
    let templates = std::mem::take(&mut s.course.templates);
    s.course.scenes.push(Scene {
        id: String::new(),
        title: String::new(),
        start_slide: None,
        slides: templates,
    });
    if let Some(before) = before_bring {
        update_slides_on_updated_masters(s, before, &brought.updated, report);
    }
    let slides: Vec<(String, String)> = s
        .course
        .scenes
        .iter()
        .flat_map(|scene| &scene.slides)
        .chain(s.course.banks.iter().flat_map(|b| &b.slides))
        .filter_map(|slide| Some((slide.id.clone(), slide.master.clone()?)))
        .collect();
    let mut matched: HashMap<String, Vec<String>> = HashMap::new();
    let mut top: Vec<String> = Vec::new();
    for (id, master) in slides {
        if brought.all.contains(&master) {
            continue;
        }
        if !s.course.is_layout(&master) {
            if brought.main.is_some() && old_main == Some(master.as_str()) {
                top.push(id);
            } else if s.course.master(&master).is_some() {
                report.keep(&id, "it uses a slide master of its own");
            }
            continue;
        }
        let designs = matched
            .entry(master.clone())
            .or_insert_with(|| candidates(&s.course, brought, &master));
        let mut chosen = None;
        let mut keeping_waiting = None;
        let mut reason = None;
        if let Some(slide) = s.course.play_slide(&id) {
            for design in designs.iter() {
                #[cfg(test)]
                count(|w| w.fits += 1);
                match design_fit(&s.course, slide, design) {
                    Some(fit) if fit.fits() => {
                        chosen = Some((design.clone(), fit));
                        break;
                    }
                    Some(fit) => {
                        let only_existing_waiting = !fit.leftovers.is_empty()
                            && fit.leftovers.iter().all(|oid| {
                                slide
                                    .object(oid)
                                    .is_some_and(|(o, _)| o.place.as_deref() == Some(""))
                            });
                        if only_existing_waiting && keeping_waiting.is_none() {
                            keeping_waiting = Some((design.clone(), fit));
                        } else {
                            reason = reason.or(fit.reason);
                        }
                    }
                    None => {}
                }
            }
        }
        let Some((design, fit)) = chosen.or(keeping_waiting) else {
            report.keep(
                &id,
                reason.unwrap_or_else(|| {
                    "the pack has no design with the same name or places".to_owned()
                }),
            );
            continue;
        };
        let changed = apply_design(s, &id, &design, &fit, sizes)?;
        report.fitted_inside.extend(changed.unsized_pictures);
        report.contrast_fixes = report.contrast_fixes.saturating_add(changed.contrast_fixes);
        report.moved.push(json!({ "slide": id, "design": design }));
    }
    if let Some(main) = &brought.main
        && !top.is_empty()
    {
        let places: HashMap<String, PlaceholderKind> = s
            .course
            .design_places(main)
            .iter()
            .filter_map(|p| Some((p.id.clone(), p.placeholder?)))
            .collect();
        for id in &top {
            let contrast_before = design_contrast_snapshot(&s.course, id);
            if let Some(slide) = s.course.play_slide_mut(id) {
                slide.master = Some(main.clone());
                slide.hidden_placeholders.retain(|p| places.contains_key(p));
                for object in &mut slide.objects {
                    if object.place.as_deref().is_some_and(|p| {
                        !places
                            .get(p)
                            .is_some_and(|kind| kind.matches_kind(&object.kind))
                    }) {
                        object.place = None;
                    }
                }
            }
            let lost_title = s.course.play_slide(id).is_some_and(|slide| {
                slide.title_from_slide == Some(true) && !s.course.slide_has_title_source(slide)
            });
            if lost_title && let Some(slide) = s.course.play_slide_mut(id) {
                slide.title_from_slide = None;
            }
            report.contrast_fixes = report.contrast_fixes.saturating_add(fix_design_contrast(
                &mut s.course,
                id,
                &BTreeSet::new(),
                &contrast_before,
            ));
            report.moved.push(json!({ "slide": id, "design": main }));
        }
    }
    if let Some(scene) = s.course.scenes.pop() {
        // Saved templates move too, but the author counts the slides of the course.
        report.moved.retain(|moved| {
            !scene
                .slides
                .iter()
                .any(|template| moved["slide"].as_str() == Some(template.id.as_str()))
        });
        s.course.templates = scene.slides;
    }
    Ok(())
}

// ---------------------------------------------------------------- removing what is left over

/// Every master some slide uses, with the parents of those.
fn used_masters(course: &Course) -> HashSet<String> {
    let mut out: HashSet<String> = course
        .scenes
        .iter()
        .flat_map(|s| &s.slides)
        .chain(course.banks.iter().flat_map(|b| &b.slides))
        .chain(&course.templates)
        .chain(course.feedback_layouts.as_ref())
        .filter_map(|s| s.master.clone())
        .collect();
    let parents: Vec<String> = course
        .masters
        .iter()
        .filter(|m| out.contains(&m.id))
        .filter_map(|m| m.master.clone())
        .collect();
    out.extend(parents);
    out
}

/// Remove designs the move left unused: another pack's that the author had not edited,
/// and unedited built-in ones that were in use.
fn remove_unused(
    course: &mut Course,
    brought: &Brought,
    removable: &HashSet<String>,
    report: &mut Report,
) {
    let used = used_masters(course);
    let goes = |m: &Slide| {
        removable.contains(&m.id)
            && !m.preserve
            && !used.contains(&m.id)
            && !brought.all.contains(&m.id)
    };
    let mut gone: HashSet<String> = course
        .masters
        .iter()
        .filter(|m| m.master.is_some() && goes(m))
        .map(|m| m.id.clone())
        .collect();
    // A slide master goes only when none of its designs stays.
    let parents: HashSet<&str> = course
        .masters
        .iter()
        .filter(|m| !gone.contains(&m.id))
        .filter_map(|m| m.master.as_deref())
        .collect();
    let tops: Vec<String> = course
        .masters
        .iter()
        .filter(|m| m.master.is_none() && goes(m) && !parents.contains(m.id.as_str()))
        .map(|m| m.id.clone())
        .collect();
    gone.extend(tops);
    let in_order: Vec<String> = course
        .masters
        .iter()
        .filter(|m| gone.contains(&m.id))
        .map(|m| m.id.clone())
        .collect();
    course.masters.retain(|m| !gone.contains(&m.id));
    for id in &in_order {
        course.retire_id(id);
    }
    report.removed = in_order;
}

// ---------------------------------------------------------------- the commands

/// The course after applying the pack, and what that did. `was_valid` refuses a result
/// that would no longer play.
fn plan(course: &Course, was_valid: bool, cmd: &str, p: &Json) -> Result<(Course, Report)> {
    let request = read_request(cmd, p)?;
    let pack_id = request.description.id.clone();
    let pack = prepare(cmd, course, &request)?;
    let mut report = Report::default();

    // Judged before the colours move.
    let clean: HashSet<String> = course
        .masters
        .iter()
        .chain(&course.templates)
        .filter(|m| !m.pack.is_empty() && is_clean(m))
        .map(|m| m.id.clone())
        .collect();
    let used_before = used_masters(course);
    let removable: HashSet<String> = course
        .masters
        .iter()
        .filter(|m| match origin(m) {
            Some((from, _, _)) => from != pack_id && clean.contains(&m.id),
            None => used_before.contains(&m.id) && builtin_designs::is_unedited(course, m),
        })
        .map(|m| m.id.clone())
        .collect();
    let old_main = course
        .masters
        .iter()
        .find(|m| m.master.is_none())
        .map(|m| m.id.clone());

    let earlier_pack_fonts = course.editor.pack_fonts.clone();
    let theme = target_theme(&course.theme, &pack.theme);
    let (mut out, themed) = builtin_designs::apply_theme(course, &theme)
        .map_err(|e| EngineError::Invalid(format!("{cmd}: {e}")))?;
    report.colors = themed.changed;
    report.contrast_fixes = themed.contrast_fixes;

    if request.designs {
        let before_bring = (!clean.is_empty()).then(|| out.clone());
        let brought = bring_masters(&mut out, &pack, &pack_id, &clean, &mut report)?;
        let mut work = Session::new(out);
        move_slides(
            &mut work,
            &brought,
            before_bring.as_ref(),
            old_main.as_deref(),
            &request.sizes,
            &mut report,
        )?;
        out = work.course;
        // Moving its own templates is not the author editing them.
        for template in &mut out.templates {
            if clean.contains(&template.id)
                && let Some((from, source, _)) = origin(template)
            {
                let (from, source) = (from.to_owned(), source.to_owned());
                stamp(template, &from, &source);
            }
        }
        if request.templates {
            bring_templates(&mut out, &pack, &pack_id, &brought, &clean, &mut report)?;
        }
        remove_unused(&mut out, &brought, &removable, &mut report);
    }
    remove_unused_pack_fonts(&mut out, &pack, &earlier_pack_fonts);
    add_fonts(&mut out, &pack, &mut report);
    crate::connectors::reroute_connectors(&mut out);
    if was_valid && let Some(issue) = out.first_error() {
        return Err(EngineError::Invalid(format!(
            "{} ({})",
            issue.message, issue.path
        )));
    }
    Ok((out, report))
}

#[cfg(test)]
pub(crate) fn pack_preview_plan(s: &mut Session, p: &Json) -> Result<(Course, Json)> {
    let was_valid = s.is_playable();
    let (course, report) = plan(&s.course, was_valid, "theme.pack_preview", p)?;
    let changed = course != s.course;
    Ok((course, report.into_json(changed)))
}

pub(super) fn theme_apply_pack(s: &mut Session, p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    let (course, report) = plan(&s.course, was_valid, "theme.apply_pack", p)?;
    let changed = course != s.course;
    s.course = course;
    Ok(report.into_json(changed))
}

/// Read-only: what `theme.apply_pack` would do.
pub(super) fn theme_pack_preview(s: &mut Session, p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    let (course, report) = plan(&s.course, was_valid, "theme.pack_preview", p)?;
    Ok(report.into_json(course != s.course))
}

/// Read-only: the built-in theme packs, with their colour variants.
pub(super) fn theme_pack_list(_s: &mut Session, _p: &Json) -> Result<Json> {
    let packs: Vec<Json> = builtin_designs::builtin_theme_pack_list()
        .iter()
        .map(|info| {
            let variants: Vec<String> = builtin_designs::builtin_theme_pack(info.key)
                .map(|pack| {
                    pack.description
                        .variants
                        .into_iter()
                        .map(|v| v.name)
                        .collect()
                })
                .unwrap_or_default();
            json!({ "key": info.key, "name": info.name, "variants": variants })
        })
        .collect();
    Ok(json!({ "packs": packs }))
}

// ---------------------------------------------------------------- the pack's files

fn lower_taken<'a>(files: &'a BTreeMap<String, (String, &[u8])>, name: &str) -> Option<&'a [u8]> {
    files.get(&name.to_lowercase()).map(|(_, bytes)| *bytes)
}

/// `name` with `-n` before its extension (or on its folder, for a font).
fn numbered(name: &str, n: u64) -> String {
    let parts: Vec<&str> = name.split('/').collect();
    if let ["fonts", family, file] = parts.as_slice() {
        return format!("fonts/{family}-{n}/{file}");
    }
    let slash = name.rfind('/').map_or(0, |i| i.saturating_add(1));
    match name.rfind('.').filter(|i| *i > slash) {
        Some(dot) => {
            let (stem, extension) = name.split_at(dot);
            format!("{stem}-{n}{extension}")
        }
        None => format!("{name}-{n}"),
    }
}

fn licence_of(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.split('/').collect();
    match parts.as_slice() {
        ["fonts", family, _] => Some(format!("fonts/{family}/OFL.txt")),
        _ => None,
    }
}

fn rename_sources(value: &mut Json, renames: &HashMap<String, String>) {
    match value {
        Json::Array(items) => items.iter_mut().for_each(|v| rename_sources(v, renames)),
        Json::Object(map) => {
            for (key, child) in map {
                if matches!(key.as_str(), "src" | "poster" | "captions")
                    && let Some(new) = child.as_str().and_then(|s| renames.get(s))
                {
                    *child = json!(new);
                } else {
                    rename_sources(child, renames);
                }
            }
        }
        _ => {}
    }
}

/// Fit a pack's files into a course's, before `theme.apply_pack`: the same content is the
/// same file, other content under a taken name gets a new name and `pack` follows it.
/// Transcripts and font licences stay beside their files. Returns the files to add.
///
/// # Errors
/// [`EngineError::Invalid`] when the pack's course cannot be written and read back.
pub fn prepare_pack_media<'a>(
    course_media: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    pack: &mut Course,
    pack_media: Vec<(String, Vec<u8>)>,
) -> Result<Vec<(String, Vec<u8>)>> {
    let used = theme_pack_media_keys(pack);
    let pack_files: BTreeMap<String, Vec<u8>> = pack_media
        .into_iter()
        .filter(|(name, _)| used.contains(name))
        .collect();
    let companions: HashSet<String> = pack_files
        .keys()
        .flat_map(|name| [transcript_sidecar_src(name), licence_of(name)])
        .flatten()
        .collect();
    // Keyed by lower-case name: names differing only in case cannot both be saved.
    let mut held: BTreeMap<String, (String, &[u8])> = course_media
        .into_iter()
        .map(|(name, bytes)| (name.to_lowercase(), (name.to_owned(), bytes)))
        .collect();
    let mut by_content: BTreeMap<&[u8], Vec<String>> = BTreeMap::new();
    for (name, bytes) in held.values() {
        by_content.entry(bytes).or_default().push(name.clone());
    }
    let mut added: Vec<(String, Vec<u8>)> = Vec::new();
    let mut renames: HashMap<String, String> = HashMap::new();
    let mut new_names: HashMap<String, Vec<u8>> = HashMap::new();
    for (name, bytes) in &pack_files {
        if companions.contains(name) {
            continue;
        }
        let sidecar = transcript_sidecar_src(name).and_then(|k| pack_files.get(&k));
        let licence = licence_of(name).and_then(|k| pack_files.get(&k));
        // Whether the files that travel with `name` can sit beside `dest`.
        let fits = |held: &BTreeMap<String, (String, &[u8])>, dest: &str| {
            let beside = |key: Option<String>, mine: Option<&Vec<u8>>| match (key, mine) {
                (Some(key), Some(mine)) => {
                    lower_taken(held, &key).is_none_or(|old| old == mine.as_slice())
                }
                _ => true,
            };
            beside(transcript_sidecar_src(dest), sidecar) && beside(licence_of(dest), licence)
        };
        let same = by_content.get(bytes.as_slice()).and_then(|names| {
            names
                .iter()
                .find(|n| n.eq_ignore_ascii_case(name) && fits(&held, n))
                .or_else(|| names.iter().find(|n| fits(&held, n)))
                .cloned()
        });
        let (dest, is_new) = match same {
            Some(dest) => (dest, false),
            None => {
                let free = |n: &str| lower_taken(&held, n).is_none() && fits(&held, n);
                let dest = std::iter::once(name.clone())
                    .chain((2u64..).map(|n| numbered(name, n)))
                    .find(|n| free(n))
                    .unwrap_or_else(|| name.clone());
                (dest, true)
            }
        };
        if dest != *name {
            renames.insert(name.clone(), dest.clone());
        }
        let beside = [
            (transcript_sidecar_src(&dest), sidecar),
            (licence_of(&dest), licence),
        ];
        let mine = is_new.then(|| (dest.clone(), bytes.clone()));
        let with = beside
            .into_iter()
            .filter_map(|(key, bytes)| Some((key?, bytes?.clone())));
        for (file, data) in mine.into_iter().chain(with) {
            if lower_taken(&held, &file).is_none() && !new_names.contains_key(&file.to_lowercase())
            {
                new_names.insert(file.to_lowercase(), data.clone());
                added.push((file, data));
            }
        }
        // A later file of the pack with the same content, or wanting the same name.
        if is_new {
            held.insert(dest.to_lowercase(), (dest.clone(), bytes.as_slice()));
            by_content.entry(bytes).or_default().push(dest);
        }
    }
    if !renames.is_empty() {
        let failed = |e: serde_json::Error| EngineError::Invalid(format!("theme pack files: {e}"));
        let mut value = serde_json::to_value(&*pack).map_err(failed)?;
        rename_sources(&mut value, &renames);
        *pack = serde_json::from_value(value).map_err(failed)?;
    }
    Ok(added)
}
