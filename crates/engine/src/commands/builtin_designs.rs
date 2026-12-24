//! Built-in slide designs: layouts with decoration, drawn from the course theme in
//! proportion to the slide. A command that names `builtin:<key>` adds the layout to the
//! course when it is first used (see `docs/spec/course-model.md`, Built-in designs).

use coursecraft_course::{
    Course, Object, PlaceholderKind, RecolorError, Slide, Theme, ThemeReport,
    language_is_right_to_left,
};
use serde_json::{Value as Json, json};

use super::slide::{blank_master, propagate_master_placeholder_edits};
use super::{bad, fresh_id};
use crate::{EngineError, Result, Session};

mod canvas;
mod layouts;

use canvas::Canvas;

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
    let Some(rest) = id
        .strip_prefix("design-")
        .and_then(|rest| rest.strip_prefix(key))
    else {
        return false;
    };
    rest.is_empty()
        || rest
            .strip_prefix('-')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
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
    let layout = build_layout(
        course,
        design,
        id.clone(),
        parent.clone(),
        right_to_left(course),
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
/// `mirrored`.
fn build_layout(
    course: &Course,
    design: &BuiltinDesign,
    id: String,
    parent: String,
    mirrored: bool,
) -> Slide {
    let canvas = Canvas::new(course);
    let mut layout = blank_master(id, design.title.to_owned(), Some(parent));
    // Set on the layout so that a coloured parent master cannot hide the text.
    layout.background = Some(canvas.background.clone());
    // A parent's places and graphics would show through, or turn into stray places.
    layout.hide_master_graphics = true;
    let mut objects = (design.build)(&canvas);
    canvas.finish(&mut objects, mirrored);
    layout.objects = objects;
    layout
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
    coursecraft_course::apply_theme_with(course, theme, redraw_designs)
}

/// The design a layout id names, however numbered.
fn design_of(id: &str) -> Option<&'static BuiltinDesign> {
    DESIGNS.iter().find(|d| is_design_id(id, d.key))
}

/// Draw again every layout that still equals what its builder drew for `old`'s theme, and
/// carry the new places' text formatting to the slides that had the old one.
fn redraw_designs(old: &Course, mapped: &mut Course) {
    let mut fresh: Vec<(usize, Slide)> = Vec::new();
    for (i, layout) in mapped.masters.iter().enumerate() {
        let (Some(design), Some(parent)) = (design_of(&layout.id), layout.master.clone()) else {
            continue;
        };
        let Some(before) = old.master(&layout.id) else {
            continue;
        };
        // The course language may have changed since the design was added.
        let Some(mirrored) = [false, true].into_iter().find(|&mirrored| {
            let drawn = build_layout(old, design, layout.id.clone(), parent.clone(), mirrored);
            drawn.objects == before.objects
                && drawn.background == before.background
                && before.background_fill.is_none()
        }) else {
            continue;
        };
        fresh.push((
            i,
            build_layout(mapped, design, layout.id.clone(), parent, mirrored),
        ));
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

/// Put the objects that fill places of a built-in design in the design's order, which is the
/// order they are read and tabbed. Objects that fill no place keep where they are.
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
        .filter_map(|(i, (p, kind))| Some((slide.place_filler(&p.id, kind)?.id.clone(), i)))
        .collect();
    let Some(slide) = course.play_slide_mut(slide_id) else {
        return;
    };
    let slots: Vec<usize> = slide
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| rank.contains_key(&o.id))
        .map(|(i, _)| i)
        .collect();
    let mut fillers: Vec<Object> = slots
        .iter()
        .filter_map(|&i| slide.objects.get(i).cloned())
        .collect();
    fillers.sort_by_key(|o| rank.get(&o.id).copied());
    for (slot, object) in slots.into_iter().zip(fillers) {
        if let Some(target) = slide.objects.get_mut(slot) {
            *target = object;
        }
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
        editor: course.editor.clone(),
        build_id: None,
        comments: Vec::new(),
    };
    let ids = DESIGNS
        .iter()
        .map(|design| (design.key, ensure(&mut probe, design, master)))
        .collect();
    (probe, ids)
}

/// The key of the built-in design whose layout `id` is, however numbered.
#[must_use]
pub fn builtin_design_key(id: &str) -> Option<&'static str> {
    design_of(id).map(|d| d.key)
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
