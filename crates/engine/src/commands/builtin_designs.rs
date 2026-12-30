//! Built-in slide designs: layouts with decoration, drawn from the course theme in
//! proportion to the slide. A command that names `builtin:<key>` adds the layout to the
//! course when it is first used (see `docs/spec/course-model.md`, Built-in designs).

use coursecraft_course::{
    BUILTIN_DESIGN_KEYS, Course, Object, ObjectKind, PlaceholderKind, PlayerSettings, RecolorError,
    SCHEMA_VERSION, Slide, Theme, ThemeReport, builtin_design_key, is_builtin_design_id_for,
    language_is_right_to_left,
};
use serde_json::{Value as Json, json};

use super::slide::{blank_master, propagate_master_placeholder_edits};
use super::{bad, fresh_id};
use crate::{EngineError, Result, Session};

mod canvas;
mod layouts;
mod packs;

use canvas::Canvas;
pub use packs::{BuiltinPackInfo, builtin_theme_pack, builtin_theme_pack_list};
use packs::{Style, identify, style_under};

/// What a design is for, as the gallery groups it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Titles,
    Sections,
    Content,
    Columns,
    Pictures,
    Quotes,
    Steps,
    Closing,
}

impl Group {
    const fn label(self) -> &'static str {
        match self {
            Self::Titles => "Titles",
            Self::Sections => "Sections",
            Self::Content => "Content",
            Self::Columns => "Columns",
            Self::Pictures => "Pictures",
            Self::Quotes => "Quotes and numbers",
            Self::Steps => "Steps",
            Self::Closing => "Closing",
        }
    }
}

/// One built-in design. `key` is stable: it is part of the layout id in saved courses, and
/// must not end in `-<digits>` (that ending marks a numbered copy).
pub(super) struct BuiltinDesign {
    pub(super) key: &'static str,
    /// English; the editor passes it through `tl!`.
    pub(super) title: &'static str,
    group: Group,
    build: fn(&Canvas<'_>) -> Vec<Object>,
}

pub(super) const DESIGNS: [BuiltinDesign; 20] = [
    BuiltinDesign {
        key: "cover-block",
        title: "Cover block",
        group: Group::Titles,
        build: layouts::cover_block,
    },
    BuiltinDesign {
        key: "cover-band",
        title: "Cover band",
        group: Group::Titles,
        build: layouts::cover_band,
    },
    BuiltinDesign {
        key: "cover-type",
        title: "Type cover",
        group: Group::Titles,
        build: layouts::cover_type,
    },
    BuiltinDesign {
        key: "section-fill",
        title: "Section colour",
        group: Group::Sections,
        build: layouts::section_fill,
    },
    BuiltinDesign {
        key: "section-number",
        title: "Section number",
        group: Group::Sections,
        build: layouts::section_number,
    },
    BuiltinDesign {
        key: "margin-title",
        title: "Side title",
        group: Group::Content,
        build: layouts::margin_title,
    },
    BuiltinDesign {
        key: "text-panel",
        title: "Text panel",
        group: Group::Content,
        build: layouts::text_panel,
    },
    BuiltinDesign {
        key: "two-cards",
        title: "Two cards",
        group: Group::Columns,
        build: layouts::two_cards,
    },
    BuiltinDesign {
        key: "three-cards",
        title: "Three cards",
        group: Group::Columns,
        build: layouts::three_cards,
    },
    BuiltinDesign {
        key: "two-columns",
        title: "Two columns",
        group: Group::Columns,
        build: layouts::two_columns,
    },
    BuiltinDesign {
        key: "compare",
        title: "Compare",
        group: Group::Columns,
        build: layouts::compare,
    },
    BuiltinDesign {
        key: "picture-edge",
        title: "Picture edge",
        group: Group::Pictures,
        build: layouts::picture_edge,
    },
    BuiltinDesign {
        key: "picture-top",
        title: "Picture top",
        group: Group::Pictures,
        build: layouts::picture_top,
    },
    BuiltinDesign {
        key: "picture-full",
        title: "Full picture",
        group: Group::Pictures,
        build: layouts::picture_full,
    },
    BuiltinDesign {
        key: "picture-pair",
        title: "Picture pair",
        group: Group::Pictures,
        build: layouts::picture_pair,
    },
    BuiltinDesign {
        key: "quote",
        title: "Quote",
        group: Group::Quotes,
        build: layouts::quote,
    },
    BuiltinDesign {
        key: "big-number",
        title: "Big number",
        group: Group::Quotes,
        build: layouts::big_number,
    },
    BuiltinDesign {
        key: "steps-three",
        title: "Three steps",
        group: Group::Steps,
        build: layouts::steps_three,
    },
    BuiltinDesign {
        key: "steps-four",
        title: "Four steps",
        group: Group::Steps,
        build: layouts::steps_four,
    },
    BuiltinDesign {
        key: "closing",
        title: "Closing",
        group: Group::Closing,
        build: layouts::closing,
    },
];

const _: () = {
    const fn same_bytes(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < a.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }
    assert!(DESIGNS.len() == BUILTIN_DESIGN_KEYS.len());
    let mut i = 0;
    while i < DESIGNS.len() {
        assert!(same_bytes(
            DESIGNS[i].key.as_bytes(),
            BUILTIN_DESIGN_KEYS[i].as_bytes()
        ));
        i += 1;
    }
};

/// The prefix a command's `design` or `layout` uses for a built-in design.
pub(super) const PREFIX: &str = "builtin:";

/// The design `name` asks for: `None` when it is not a `builtin:` name.
pub(super) fn requested(cmd: &str, name: &str) -> Result<Option<&'static BuiltinDesign>> {
    let Some(key) = name.strip_prefix(PREFIX) else {
        return Ok(None);
    };
    DESIGNS
        .iter()
        .find(|d| d.key == key)
        .map(Some)
        .ok_or_else(|| {
            let known: Vec<&str> = DESIGNS.iter().map(|d| d.key).collect();
            if key.is_empty() {
                bad(cmd, "`builtin:` needs a design key")
            } else {
                EngineError::NotFound(format!(
                    "no built-in design {key:?} (there are: {})",
                    known.join(", ")
                ))
            }
        })
}

/// Whether `id` marks the layout of design `key`: `design-<key>` or `design-<key>-<n>`.
fn is_design_id(id: &str, key: &str) -> bool {
    is_builtin_design_id_for(id, key)
}

/// The existing layout id of `design` under the top-level master for `master`, if any.
pub(super) fn existing_layout(
    course: &Course,
    design: &BuiltinDesign,
    master: Option<&str>,
) -> Option<String> {
    let parent = top_master(course, master)?;
    course
        .layouts_of(&parent)
        .find(|l| is_design_id(&l.id, design.key))
        .map(|l| l.id.clone())
}

/// A minimal course shell for read-only `slide.design_fit` on a built-in design that is not
/// yet in `course`: carries only `slide`'s master chain, the layout's parent stub, and the
/// built layout, with no scenes, banks or templates cloned.
pub(super) fn preview_for_fit(
    course: &Course,
    slide: &Slide,
    design: &BuiltinDesign,
) -> (Course, String, usize) {
    let mut masters: Vec<Slide> = slide
        .master
        .as_deref()
        .map(|id| course.master_chain(id).into_iter().cloned().collect())
        .unwrap_or_default();
    let copied_masters = masters.len();
    let parent = top_master(course, slide.master.as_deref()).unwrap_or_else(|| {
        let taken = masters.iter().map(|m| m.id.as_str());
        fresh_id("master", taken)
    });
    if !masters.iter().any(|m| m.id == parent) {
        masters.push(blank_master(parent.clone(), "Master 1".to_owned(), None));
    }
    let base = format!("design-{}", design.key);
    let id = std::iter::once(base.clone())
        .chain((2u64..).map(|n| format!("{base}-{n}")))
        .find(|candidate| !masters.iter().any(|m| m.id == *candidate))
        .unwrap_or(base);
    let style = style_under(course, &parent);
    let layout = build_layout(
        course,
        design,
        id.clone(),
        parent,
        right_to_left(course),
        style,
    );
    masters.push(layout);
    let has_blank_box = slide.objects.iter().any(|o| {
        matches!(
            &o.kind,
            ObjectKind::Text {
                text,
                outline: None,
                fill: None,
                ..
            } if text.trim().is_empty()
        )
    });
    let comments = if has_blank_box {
        course.comments.clone()
    } else {
        Vec::new()
    };
    let shell = Course {
        schema_version: SCHEMA_VERSION,
        build_id: None,
        id: String::new(),
        title: String::new(),
        slide_size: course.slide_size,
        theme: course.theme.clone(),
        variables: Vec::new(),
        scenes: Vec::new(),
        masters,
        templates: Vec::new(),
        feedback_layouts: None,
        components: Vec::new(),
        banks: Vec::new(),
        start_slide: None,
        quiz: None,
        tracking: Default::default(),
        player: PlayerSettings::default(),
        language: course.language.clone(),
        strings: std::collections::BTreeMap::new(),
        fonts: Vec::new(),
        background_audio: None,
        glossary: Vec::new(),
        quizzes: Vec::new(),
        question_defaults: coursecraft_course::QuestionDefaults::default(),
        editor: Default::default(),
        resources: Vec::new(),
        text_styles: course.text_styles.clone(),
        comments,
        menu: None,
        languages: Vec::new(),
        shown: None,
        accepted_checks: Vec::new(),
    };
    (shell, id, copied_masters)
}

/// The top-level master a design goes under for a slide naming `master`: that master, or
/// the parent of the layout it names; else the course's first top-level master.
pub(super) fn top_master(course: &Course, master: Option<&str>) -> Option<String> {
    master
        .and_then(|id| course.master(id))
        .and_then(|m| match course.layout_parent(m) {
            Some(parent) => Some(parent.id.clone()),
            None => m.master.is_none().then(|| m.id.clone()),
        })
        .or_else(|| {
            course
                .masters
                .iter()
                .find(|m| m.master.is_none())
                .map(|m| m.id.clone())
        })
}

/// The layout id of `design` under the top-level master for `master`, adding the layout
/// (and a master, when the course has none) if it is missing. An existing one is returned
/// untouched, however the author has edited it.
pub(super) fn ensure(course: &mut Course, design: &BuiltinDesign, master: Option<&str>) -> String {
    let parent = top_master(course, master).unwrap_or_else(|| {
        let id = fresh_id("master", course.taken_slide_ids());
        course
            .masters
            .push(blank_master(id.clone(), "Master 1".to_owned(), None));
        id
    });
    if let Some(found) = course
        .layouts_of(&parent)
        .find(|l| is_design_id(&l.id, design.key))
    {
        return found.id.clone();
    }
    let base = format!("design-{}", design.key);
    let id = {
        let taken: std::collections::BTreeSet<&str> = course.taken_slide_ids().collect();
        std::iter::once(base.clone())
            .chain((2u64..).map(|n| format!("{base}-{n}")))
            .find(|id| !taken.contains(id.as_str()))
            .unwrap_or_else(|| base.clone())
    };
    let style = style_under(course, &parent);
    let layout = build_layout(
        course,
        design,
        id.clone(),
        parent.clone(),
        right_to_left(course),
        style,
    );
    let at = course
        .masters
        .iter()
        .rposition(|m| m.id == parent || m.master.as_deref() == Some(parent.as_str()))
        .map_or(course.masters.len(), |i| i.saturating_add(1));
    course.masters.insert(at.min(course.masters.len()), layout);
    id
}

/// Whether `course` reads right to left, which mirrors a design built for it.
fn right_to_left(course: &Course) -> bool {
    course
        .language
        .as_deref()
        .is_some_and(language_is_right_to_left)
}

/// The layout slide of `design` for `course`, under master `parent`, mirrored when
/// `mirrored`, drawn the way `style` draws it.
fn build_layout(
    course: &Course,
    design: &BuiltinDesign,
    id: String,
    parent: String,
    mirrored: bool,
    style: Style,
) -> Slide {
    let canvas = Canvas::new(course);
    let mut layout = blank_master(id, design.title.to_owned(), Some(parent));
    // Set on the layout so that a coloured parent master cannot hide the text.
    layout.background = Some(canvas.background.clone());
    // A parent's places and graphics would show through, or turn into stray places.
    layout.hide_master_graphics = true;
    let mut objects = match style {
        Style::Standard => (design.build)(&canvas),
        Style::Pack(pack) => pack.draw(&canvas, design.key),
    };
    canvas.finish(&mut objects, mirrored);
    layout.objects = objects;
    layout
}

/// The slide master of a built-in theme pack for `course`, under the id and title of
/// `master`.
fn build_master(
    course: &Course,
    master: &Slide,
    mirrored: bool,
    pack: &'static packs::Pack,
) -> Slide {
    let canvas = Canvas::new(course);
    let mut out = blank_master(master.id.clone(), master.title.clone(), None);
    out.background = Some(canvas.background.clone());
    let mut objects = pack.draw(&canvas, packs::MASTER);
    canvas.finish(&mut objects, mirrored);
    out.objects = objects;
    out
}

/// `slide`, a design or a built-in pack's slide master, drawn again for `course` in the
/// style and direction found by [`identify`].
fn redrawn(course: &Course, slide: &Slide, style: Style, mirrored: bool) -> Option<Slide> {
    match (&slide.master, style) {
        (Some(parent), _) => Some(build_layout(
            course,
            design_of(&slide.id)?,
            slide.id.clone(),
            parent.clone(),
            mirrored,
            style,
        )),
        (None, Style::Pack(pack)) => Some(build_master(course, slide, mirrored, pack)),
        (None, Style::Standard) => None,
    }
}

/// `theme.apply` for a whole course: [`coursecraft_course::apply_theme`], with every built-in
/// design the author has not edited drawn again for the new theme. The command and the
/// editor's preview both use this.
///
/// # Errors
/// As [`coursecraft_course::apply_theme`].
pub fn apply_theme(
    course: &Course,
    theme: &Theme,
) -> std::result::Result<(Course, ThemeReport), RecolorError> {
    let (mut out, report) = coursecraft_course::apply_theme_with(course, theme, redraw_designs)?;
    super::pack::restamp_clean(&super::pack::pack_masters(course), &mut out);
    Ok((out, report))
}

/// Give a theme pack's course the language of the course it is applied to, drawing its
/// unedited built-in designs again in that reading direction.
pub(super) fn face_language(pack: &mut Course, language: Option<&str>) {
    let unedited: Vec<(usize, Style)> = pack
        .masters
        .iter()
        .enumerate()
        .filter_map(|(i, m)| Some((i, unedited(pack, m)?.0)))
        .collect();
    pack.language = language.map(str::to_owned);
    for (i, style) in unedited {
        let Some(slide) = pack.masters.get(i) else {
            continue;
        };
        let Some(drawn) = redrawn(pack, slide, style, right_to_left(pack)) else {
            continue;
        };
        if let Some(slide) = pack.masters.get_mut(i) {
            slide.objects = drawn.objects;
        }
    }
}

/// The style and direction `slide` was drawn in, when it is still exactly that drawing.
fn unedited(course: &Course, slide: &Slide) -> Option<(Style, bool)> {
    let print = super::pack::print_of(slide);
    identify(course, slide, |drawn| super::pack::print_of(drawn) == print)
}

/// Whether `layout` is a built-in design or a built-in pack's slide master, still as it
/// was drawn for `course`.
pub(super) fn is_unedited(course: &Course, layout: &Slide) -> bool {
    unedited(course, layout).is_some()
}

/// Whether `wanted` (brought from another course with a built-in design id) is still the
/// unedited built-in `design` AND `course` draws `design` the exact same way.
pub(super) fn matches_here(course: &Course, design: &BuiltinDesign, wanted: &Slide) -> bool {
    if wanted.master.is_none() {
        return false;
    }
    let wanted_print = super::pack::print_of(wanted);
    if let Some(existing_id) = existing_layout(course, design, None) {
        return course.master(&existing_id).is_some_and(|existing| {
            is_unedited(course, existing) && super::pack::print_of(existing) == wanted_print
        });
    }
    let style = top_master(course, None)
        .map(|parent| style_under(course, &parent))
        .unwrap_or(Style::Standard);
    let drawn = build_layout(
        course,
        design,
        wanted.id.clone(),
        String::new(),
        right_to_left(course),
        style,
    );
    super::pack::print_of(&drawn) == wanted_print
}

/// The design a layout id names, however numbered.
pub(super) fn design_of(id: &str) -> Option<&'static BuiltinDesign> {
    let key = builtin_design_key(id)?;
    DESIGNS.iter().find(|d| d.key == key)
}

/// Draw again every layout that still equals what its builder drew for `old`'s theme, and
/// carry the new places' text formatting to the slides that had the old one.
pub(super) fn redraw_designs(old: &Course, mapped: &mut Course) {
    let mut fresh: Vec<(usize, Slide)> = Vec::new();
    for (i, layout) in mapped.masters.iter().enumerate() {
        let Some(before) = old.master(&layout.id) else {
            continue;
        };
        if before.background_fill.is_some() || !before.background_layers.is_empty() {
            continue;
        }
        // The course language may have changed since the design was added.
        let Some((style, mirrored)) = identify(old, before, |drawn| {
            drawn.objects == before.objects && drawn.background == before.background
        }) else {
            continue;
        };
        if let Some(drawn) = redrawn(mapped, layout, style, mirrored) {
            fresh.push((i, drawn));
        }
    }
    if fresh.is_empty() {
        return;
    }
    let snapshot = mapped.clone();
    for (i, drawn) in fresh {
        if let Some(layout) = mapped.masters.get_mut(i) {
            layout.objects = drawn.objects;
            layout.background = drawn.background;
        }
    }
    propagate_master_placeholder_edits(&snapshot, mapped);
}

/// Where a newly filled placeholder `phid` goes on a built-in design slide: just before the
/// first existing ungrouped filler with a later place, or at the end when there is none.
pub(super) fn insert_index_for_place(course: &Course, slide_id: &str, phid: &str) -> Option<usize> {
    let slide = course.play_slide(slide_id)?;
    let layout = slide
        .master
        .as_deref()
        .filter(|id| design_of(id).is_some())
        .and_then(|id| course.master(id))?;
    let places: Vec<(&Object, PlaceholderKind)> = layout
        .objects
        .iter()
        .filter_map(|p| Some((p, p.placeholder?)))
        .collect();
    let new_rank = places.iter().position(|(p, _)| p.id == phid)?;
    let rank: std::collections::HashMap<&str, usize> = places
        .iter()
        .enumerate()
        .filter_map(|(i, (p, kind))| {
            let filler = slide.place_filler(&p.id, *kind)?;
            filler.group.is_none().then_some((filler.id.as_str(), i))
        })
        .collect();
    slide
        .objects
        .iter()
        .position(|o| rank.get(o.id.as_str()).is_some_and(|&r| r > new_rank))
}

/// Reorder one contiguous ungrouped segment so place fillers follow `rank` without changing
/// any free object's stack position relative to any picture. When reading order cannot be
/// had without that, reading order gives way.
fn order_ungrouped_segment(
    segment: &mut [Object],
    rank: &std::collections::HashMap<String, usize>,
) {
    let mut prev: Option<usize> = None;
    let mut already_ordered = true;
    for o in segment.iter() {
        if let Some(&r) = rank.get(&o.id) {
            if prev.is_some_and(|p| p > r) {
                already_ordered = false;
                break;
            }
            prev = Some(r);
        }
    }
    if already_ordered {
        return;
    }

    let is_picture = |o: &Object| matches!(o.kind, ObjectKind::Image { .. });
    let items: Vec<Object> = segment.to_vec();
    let mut backbone: Vec<Object> = Vec::with_capacity(items.len());
    let mut others: Vec<(usize, usize, usize, Object)> = Vec::new();
    let mut free_seen = 0usize;
    for (orig_pos, obj) in items.into_iter().enumerate() {
        match rank.get(&obj.id) {
            None => {
                free_seen += 1;
                backbone.push(obj);
            }
            Some(_) if is_picture(&obj) => {
                backbone.push(obj);
            }
            Some(&r) => {
                others.push((r, orig_pos, free_seen, obj));
            }
        }
    }

    // Sort contiguous runs of picture fillers between free objects so pictures never cross
    // any free object.
    let mut i = 0;
    while i < backbone.len() {
        if !rank.contains_key(&backbone[i].id) {
            i += 1;
            continue;
        }
        let start = i;
        while i < backbone.len() && rank.contains_key(&backbone[i].id) {
            i += 1;
        }
        if let Some(run) = backbone.get_mut(start..i) {
            run.sort_by_key(|o| rank.get(&o.id).copied());
        }
    }

    others.sort_by_key(|(r, orig_pos, _, _)| (*r, *orig_pos));
    let mut target_free = vec![0usize; others.len()];
    let mut min_free = usize::MAX;
    for k in (0..others.len()).rev() {
        min_free = min_free.min(others[k].2);
        target_free[k] = min_free;
    }

    let mut cur = backbone;
    for ((r, _, _, obj), want_free) in others.into_iter().zip(target_free) {
        let lo = cur
            .iter()
            .rposition(|o| rank.get(&o.id).is_some_and(|&cr| cr < r))
            .map_or(0, |idx| idx + 1);
        let hi = cur
            .iter()
            .position(|o| rank.get(&o.id).is_some_and(|&cr| cr > r))
            .unwrap_or(cur.len());
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        let mut best_idx = a;
        let mut best_dist = usize::MAX;
        let mut free_before = cur.get(..a).map_or(0, |prefix| {
            prefix.iter().filter(|o| !rank.contains_key(&o.id)).count()
        });
        for idx in a..=b {
            let dist = free_before.abs_diff(want_free);
            if dist < best_dist {
                best_dist = dist;
                best_idx = idx;
            }
            if let Some(next_obj) = cur.get(idx)
                && !rank.contains_key(&next_obj.id)
            {
                free_before += 1;
            }
        }
        cur.insert(best_idx, obj);
    }

    for (dst, src) in segment.iter_mut().zip(cur) {
        *dst = src;
    }
}

/// Put the objects that fill places of a built-in design in the design's order, which is the
/// order they are read and tabbed. Grouped objects never move, and free objects never change
/// their place in the stack relative to any picture; when reading order cannot be had without
/// that, reading order gives way.
pub(super) fn order_by_places(course: &mut Course, slide_id: &str) {
    let Some(slide) = course.play_slide(slide_id) else {
        return;
    };
    let Some(layout) = slide
        .master
        .as_deref()
        .filter(|id| design_of(id).is_some())
        .and_then(|id| course.master(id))
    else {
        return;
    };
    let rank: std::collections::HashMap<String, usize> = layout
        .objects
        .iter()
        .filter_map(|p| Some((p, p.placeholder?)))
        .enumerate()
        .filter_map(|(i, (p, kind))| {
            let filler = slide.place_filler(&p.id, kind)?;
            filler.group.is_none().then_some((filler.id.clone(), i))
        })
        .collect();
    if rank.len() < 2 {
        return;
    }
    let Some(slide) = course.play_slide_mut(slide_id) else {
        return;
    };
    let mut start = 0;
    while start < slide.objects.len() {
        if slide.objects.get(start).is_some_and(|o| o.group.is_some()) {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < slide.objects.len() && slide.objects.get(end).is_some_and(|o| o.group.is_none())
        {
            end += 1;
        }
        if let Some(segment) = slide.objects.get_mut(start..end) {
            order_ungrouped_segment(segment, &rank);
        }
        start = end;
    }
}

/// A built-in design as a chooser shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinDesignInfo {
    /// Stable: `builtin:<key>` names it in commands.
    pub key: &'static str,
    /// English; the editor passes it through `tl!`.
    pub title: &'static str,
    /// The English heading it is listed under.
    pub group: &'static str,
}

/// Every built-in design, in the order choosers list them (designs of one group together).
#[must_use]
pub fn builtin_design_list() -> [BuiltinDesignInfo; 20] {
    DESIGNS.each_ref().map(|d| BuiltinDesignInfo {
        key: d.key,
        title: d.title,
        group: d.group.label(),
    })
}

/// A copy of `course` without its slides that holds every built-in design under the master
/// family of `master` (as picking one would add it, edited ones untouched), with the layout
/// id of each design. For pictures of the designs and for asking what fits; never saved.
#[must_use]
pub fn builtin_design_probe(
    course: &Course,
    master: Option<&str>,
) -> (Course, Vec<(&'static str, String)>) {
    // Field by field, so that no slide is copied.
    let mut probe = Course {
        schema_version: course.schema_version,
        id: course.id.clone(),
        title: course.title.clone(),
        slide_size: course.slide_size,
        variables: course.variables.clone(),
        scenes: Vec::new(),
        masters: course.masters.clone(),
        templates: Vec::new(),
        feedback_layouts: course.feedback_layouts.clone(),
        components: course.components.clone(),
        banks: Vec::new(),
        start_slide: course.start_slide.clone(),
        quiz: course.quiz,
        tracking: course.tracking.clone(),
        player: course.player.clone(),
        theme: course.theme.clone(),
        language: course.language.clone(),
        strings: course.strings.clone(),
        fonts: course.fonts.clone(),
        background_audio: course.background_audio.clone(),
        text_styles: course.text_styles.clone(),
        resources: Vec::new(),
        glossary: course.glossary.clone(),
        quizzes: Vec::new(),
        question_defaults: coursecraft_course::QuestionDefaults::default(),
        editor: course.editor.clone(),
        build_id: None,
        comments: Vec::new(),
        menu: None,
        languages: Vec::new(),
        shown: None,
        accepted_checks: Vec::new(),
    };
    let ids = DESIGNS
        .iter()
        .map(|design| (design.key, ensure(&mut probe, design, master)))
        .collect();
    (probe, ids)
}

/// `design.list`: every built-in design, with how many places of each kind it has.
pub(super) fn design_list(s: &mut Session, _p: &Json) -> Result<Json> {
    let out: Vec<Json> = DESIGNS
        .iter()
        .map(|design| {
            let layout = build_layout(
                &s.course,
                design,
                format!("design-{}", design.key),
                String::new(),
                false,
                Style::Standard,
            );
            let count = |kind: PlaceholderKind| {
                layout
                    .objects
                    .iter()
                    .filter(|o| o.placeholder == Some(kind))
                    .count()
            };
            let places: serde_json::Map<String, Json> = PlaceholderKind::ALL
                .into_iter()
                .map(|kind| (kind.id().to_owned(), json!(count(kind))))
                .collect();
            json!({
                "key": design.key,
                "design": format!("{PREFIX}{}", design.key),
                "title": design.title,
                "group": design.group.label(),
                "places": places,
            })
        })
        .collect();
    Ok(json!({ "designs": out }))
}
