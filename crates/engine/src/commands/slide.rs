//! Scene, slide, master, bank, draw, layout, outline, template, copy/remap, results, and certificate commands.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{
    Action, Align, Autofit, BankDraw, Choice, CmpOp, Color, Condition, Course, CourseOutline,
    DashStyle, Event, FillStyle, Glue, Layer, LayerPresentation, Link, Object, ObjectKind, Outline,
    OutlineProblem, OutlineQuestion, OutlineSlide, PlaceholderKind, Question, QuestionBank,
    QuestionKind, QuizSettings, Rect, RevisitMode, Scene, SeekMode, ShapeKind, Size, Slide,
    SlideTarget, TextRun, TextStyle, Theme, TimelineTarget, Timing, Transition, Trigger, VAlign,
    Value,
};
use coursecraft_format::languages::{languages_of_slide, paste_slide_languages};
use serde_json::{Value as Json, json};

use super::text_levels_follow::Followed;
use super::{
    MAX_DURATION_MS, add_feedback_layers, add_submit_button, bad, builtin_designs, course,
    default_multiple_choice_question, fresh_id, keep_valid, obj, opt, question_insert, req,
    slide_mut, text, validate_color, validate_id,
};
use crate::{EngineError, Result, Session};

pub(super) fn scene_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "scene.add";
    let was_valid = s.is_playable();
    let id: Option<String> = opt(C, p, "id")?;
    let id = match id {
        Some(custom) => {
            validate_id(C, &custom)?;
            if s.course.scenes.iter().any(|sc| sc.id == custom) {
                return Err(EngineError::Invalid(format!(
                    "scene id {custom:?} already exists"
                )));
            }
            custom
        }
        None => fresh_id("scene", s.course.taken_scene_ids()),
    };
    let title =
        opt(C, p, "title")?.unwrap_or_else(|| format!("Scene {}", s.course.scenes.len() + 1));
    let title = text(C, title, "title")?;
    s.course.scenes.push(Scene {
        id: id.clone(),
        title,
        start_slide: None,
        slides: Vec::new(),
    });
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn scene_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "scene.update";
    let was_valid = s.is_playable();
    let map = obj(C, p)?;
    let sid: String = req(C, p, "scene")?;
    let title: Option<String> = opt(C, p, "title")?;
    // Validate a new start slide against the scene before mutating anything:
    // it must name a slide in this scene (`null` clears it, absent keeps it).
    let new_start: Option<Option<String>> = match map.get("start_slide") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(Json::String(id)) => {
            if id.trim().is_empty() {
                return Err(bad(C, "start_slide cannot be empty"));
            }
            let scene = s
                .course
                .scenes
                .iter()
                .find(|sc| sc.id == sid)
                .ok_or_else(|| EngineError::NotFound(format!("scene {sid:?} does not exist")))?;
            if !scene.slides.iter().any(|slide| slide.id == *id) {
                return Err(bad(
                    C,
                    format!("start_slide {id:?} does not exist in scene {sid:?}"),
                ));
            }
            Some(Some(id.clone()))
        }
        Some(_) => return Err(bad(C, "`start_slide`: expected string or null")),
    };
    let scene = s
        .course
        .scenes
        .iter_mut()
        .find(|sc| sc.id == sid)
        .ok_or_else(|| EngineError::NotFound(format!("scene {sid:?} does not exist")))?;
    if let Some(t) = title {
        let t = text(C, t, "title")?;
        if t.trim().is_empty() {
            return Err(bad(C, "title is empty"));
        }
        scene.title = t;
    }
    if let Some(start) = new_start {
        scene.start_slide = start;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Put a scene at another place in the course. An index past the end is the end.
pub(super) fn scene_move(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "scene.move";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "scene")?;
    let index: usize = req(C, p, "index")?;
    let from = s
        .course
        .scenes
        .iter()
        .position(|sc| sc.id == sid)
        .ok_or_else(|| EngineError::NotFound(format!("scene {sid:?} does not exist")))?;
    let to = index.min(s.course.scenes.len().saturating_sub(1));
    if to == from {
        s.skip_undo = true;
        return Ok(Json::Null);
    }
    let scene = s.course.scenes.remove(from);
    s.course.scenes.insert(to, scene);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn scene_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "scene.delete";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "scene")?;
    if s.course.scenes.len() <= 1 {
        return Err(EngineError::Invalid(
            "a course needs at least one scene".into(),
        ));
    }
    let pos = s
        .course
        .scenes
        .iter()
        .position(|sc| sc.id == sid)
        .ok_or_else(|| EngineError::NotFound(format!("scene {sid:?} does not exist")))?;
    let deleted_sids: Vec<String> = s.course.scenes[pos]
        .slides
        .iter()
        .map(|sl| sl.id.clone())
        .collect();
    s.course.scenes.remove(pos);
    s.course.retire_id(&sid);
    for deleted in &deleted_sids {
        s.course.retire_id(deleted);
    }
    let removed = clean_after_slides_removed(s, &deleted_sids, Some(&sid));
    keep_valid(s, was_valid)?;
    Ok(json!({ "removed_triggers": removed }))
}

/// Remove everything that pointed at slides (or a scene) that are gone, in the
/// same undo step: jump and lightbox triggers, text links, the course and
/// per-scene `start_slide`s, the player menu and the quiz tracking slide. Returns how many
/// triggers were removed.
fn clean_after_slides_removed(
    s: &mut Session,
    deleted_sids: &[String],
    deleted_scene: Option<&str>,
) -> usize {
    let gone: BTreeSet<&str> = deleted_sids.iter().map(String::as_str).collect();
    if s.course
        .start_slide
        .as_deref()
        .is_some_and(|id| gone.contains(id))
    {
        s.course.start_slide = None;
    }
    for scene in &mut s.course.scenes {
        if scene
            .start_slide
            .as_deref()
            .is_some_and(|id| gone.contains(id))
        {
            scene.start_slide = None;
        }
    }
    if let Some(quiz) = s.course.tracking.quiz.as_mut()
        && quiz.slide.as_deref().is_some_and(|id| gone.contains(id))
    {
        // No slide means the course's graded quiz is evaluated on submit.
        quiz.slide = None;
    }
    s.course.drop_quiz_references(|id| gone.contains(id));
    s.course.drop_menu_references(|id| gone.contains(id));
    clear_links_to_slides(&mut s.course, &gone);
    // Triggers that jump to or open a deleted slide or scene go too, found by
    // walking every slide's triggers, not by validation messages.
    let mut refs = super::object_states::GoneRefs::default();
    refs.slides.extend(deleted_sids.iter().cloned());
    refs.scenes.extend(deleted_scene.map(str::to_owned));
    super::object_states::remove_triggers_naming_everywhere(s, &refs)
}

/// Drop every `Link::Slide` text link whose slide is in `gone`.
fn clear_links_to_slides(course: &mut Course, gone: &BTreeSet<&str>) {
    fn clear(runs: &mut [TextRun], gone: &BTreeSet<&str>) {
        for run in runs {
            if matches!(&run.link, Some(Link::Slide { slide }) if gone.contains(slide.as_str())) {
                run.link = None;
            }
        }
    }
    fn clear_shape_text(text: &mut Option<coursecraft_course::ShapeText>, gone: &BTreeSet<&str>) {
        if let Some(text) = text {
            clear(&mut text.runs, gone);
        }
    }
    fn clear_object(object: &mut Object, gone: &BTreeSet<&str>) {
        match &mut object.kind {
            ObjectKind::Text { runs, .. } | ObjectKind::Marker { runs, .. } => clear(runs, gone),
            ObjectKind::Shape { text, .. } => clear_shape_text(text, gone),
            ObjectKind::Path { path } => clear_shape_text(&mut path.text, gone),
            ObjectKind::Table { rows, .. } => {
                for cell in rows.iter_mut().flat_map(|row| row.cells.iter_mut()) {
                    clear(&mut cell.runs, gone);
                }
            }
            _ => {}
        }
        for state in &mut object.states {
            if let Some(runs) = &mut state.runs {
                clear(runs, gone);
            }
            for extra in &mut state.extras {
                match &mut extra.kind {
                    coursecraft_course::StateExtraKind::Text { runs, .. } => clear(runs, gone),
                    coursecraft_course::StateExtraKind::Shape { text, .. } => {
                        clear_shape_text(text, gone);
                    }
                    coursecraft_course::StateExtraKind::Path { path } => {
                        clear_shape_text(&mut path.text, gone);
                    }
                    coursecraft_course::StateExtraKind::Image { .. } => {}
                }
            }
        }
    }
    fn clear_slide(slide: &mut Slide, gone: &BTreeSet<&str>) {
        for object in &mut slide.objects {
            clear_object(object, gone);
        }
        for layer in &mut slide.layers {
            for object in &mut layer.objects {
                clear_object(object, gone);
            }
        }
    }
    for slide in course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .chain(course.masters.iter_mut())
        .chain(course.templates.iter_mut())
        .chain(course.feedback_layouts.iter_mut())
        .chain(course.components.iter_mut())
        .chain(
            course
                .banks
                .iter_mut()
                .flat_map(|bank| bank.slides.iter_mut()),
        )
    {
        clear_slide(slide, gone);
    }
}

pub(super) fn slide_add(s: &mut Session, p: &Json) -> Result<Json> {
    slide_add_with_master(s, p, None)
}

/// `slide.add`, the new slide using `master` when given instead of inheriting `after`'s,
/// so validation sees the final master link.
/// Snapshot of a play slide's title-following state captured before an edit
/// to a base-layer object, so a subsequent edit can sync `Slide.title` in
/// the same undo step when appropriate.
#[derive(Debug, Clone)]
pub(super) struct TitleFollowBefore {
    title_placeholder_id: Option<String>,
    prompt_object_id: Option<String>,
    was_following: bool,
    old_box_text: Option<String>,
}

impl TitleFollowBefore {
    pub(super) fn watches(&self, object_id: &str) -> bool {
        self.title_placeholder_id.as_deref() == Some(object_id)
            || self.prompt_object_id.as_deref() == Some(object_id)
    }

    pub(super) fn capture(course: &Course, slide_id: &str) -> Option<Self> {
        let slide = course.play_slide(slide_id)?;
        // The object that shows the title; an unfilled title place is named by its id,
        // which is the id a fill gives the new object.
        let title_placeholder_id = course
            .slide_title_object(slide)
            .map(|o| o.id.clone())
            .or_else(|| course.slide_title_placeholder(slide).map(|o| o.id.clone()));
        let prompt_object_id = slide
            .question
            .as_ref()
            .and_then(|q| q.prompt_object.clone());
        Some(Self {
            title_placeholder_id,
            prompt_object_id,
            was_following: course.slide_follows_title_box(slide),
            old_box_text: course.slide_title_source_text(slide),
        })
    }

    pub(super) fn apply(self, course: &mut Course, slide_id: &str, object_id: &str) {
        if !self.was_following || !self.watches(object_id) {
            return;
        }
        self.apply_source(course, slide_id);
    }

    pub(super) fn apply_source(self, course: &mut Course, slide_id: &str) {
        if !self.was_following {
            return;
        }
        let new_box_text = course
            .play_slide(slide_id)
            .and_then(|sl| course.slide_title_source_text(sl));
        let Some(slide) = course.play_slide_mut(slide_id) else {
            return;
        };
        if new_box_text == self.old_box_text {
            return;
        }
        match new_box_text {
            Some(new_title) => {
                slide.title = new_title;
            }
            None => {
                if slide.title_from_slide.is_none()
                    && !coursecraft_course::is_automatic_slide_title(&slide.title)
                {
                    slide.title_from_slide = Some(true);
                }
            }
        }
    }
}

fn effective_title_placeholder<'a>(
    course: &'a Course,
    slide: &Slide,
    hide_master_graphics: bool,
) -> Option<&'a Object> {
    let mut placeholders: Vec<&'a Object> = Vec::new();
    for master in course.slide_masters_with(slide.master.as_deref(), hide_master_graphics) {
        for object in master.objects.iter().filter(|o| o.is_placeholder()) {
            match placeholders.iter().position(|o| o.id == object.id) {
                Some(i) => {
                    if let Some(slot) = placeholders.get_mut(i) {
                        *slot = object;
                    }
                }
                None => placeholders.push(object),
            }
        }
    }
    placeholders.into_iter().rev().find(|o| {
        o.placeholder == Some(PlaceholderKind::Title)
            && !o.editor_hidden
            && !slide.hidden_placeholders.contains(&o.id)
    })
}

fn slide_add_with_master(s: &mut Session, p: &Json, master: Option<&str>) -> Result<Json> {
    const C: &str = "slide.add";
    let was_valid = s.is_playable();
    let scene: Option<String> = opt(C, p, "scene")?;
    let after: Option<String> = opt(C, p, "after")?;
    let id: Option<String> = opt(C, p, "id")?;
    let id = match id {
        Some(custom) => {
            validate_id(C, &custom)?;
            if s.course.slides().any(|sl| sl.id == custom) {
                return Err(EngineError::Invalid(format!(
                    "slide id {custom:?} already exists"
                )));
            }
            custom
        }
        None => fresh_id("slide", s.course.taken_slide_ids()),
    };
    let title = text(
        C,
        opt(C, p, "title")?.unwrap_or_else(|| "Untitled".to_owned()),
        "title",
    )?;
    let new = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id: id.clone(),
        uid: String::new(),
        title,
        duration_ms: 5000,
        background: None,
        background_fill: None,
        background_layers: Vec::new(),
        objects: Vec::new(),
        layers: Vec::new(),
        groups: Vec::new(),
        triggers: Vec::new(),
        cue_points: Vec::new(),
        transition: None,
        question: None,
        draw: None,
        notes: String::new(),
        master: match master {
            Some(m) => Some(m.to_owned()),
            None => after
                .as_deref()
                .and_then(|after| s.course.play_slide(after))
                .and_then(|slide| slide.master.clone()),
        },
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    };
    // Where: after a given slide, else at the end of the given scene, else of the last scene.
    let (si, pos) = if let Some(after) = &after {
        s.course
            .scenes
            .iter()
            .enumerate()
            .find_map(|(si, sc)| {
                sc.slides
                    .iter()
                    .position(|sl| sl.id == *after)
                    .map(|i| (si, i + 1))
            })
            .ok_or_else(|| EngineError::NotFound(format!("slide {after:?} does not exist")))?
    } else {
        let si = match &scene {
            Some(sc) => s
                .course
                .scenes
                .iter()
                .position(|x| x.id == *sc)
                .ok_or_else(|| EngineError::NotFound(format!("scene {sc:?} does not exist")))?,
            None => s
                .course
                .scenes
                .len()
                .checked_sub(1)
                .ok_or_else(|| EngineError::Invalid("course has no scenes".into()))?,
        };
        (si, s.course.scenes.get(si).map_or(0, |sc| sc.slides.len()))
    };
    let scene = s
        .course
        .scenes
        .get_mut(si)
        .ok_or_else(|| EngineError::Invalid("scene index out of range".into()))?;
    scene.slides.insert(pos.min(scene.slides.len()), new);
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn slide_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.update";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let title: Option<String> = opt(C, p, "title")?;
    let duration_ms: Option<u32> = opt(C, p, "duration_ms")?;
    let revisit: Option<RevisitMode> = opt(C, p, "revisit")?;
    let notes: Option<String> = opt(C, p, "notes")?;
    let notes = notes.map(|n| text(C, n, "notes")).transpose()?;
    let hide_from_menu: Option<bool> = opt(C, p, "hide_from_menu")?;
    let hide_master_graphics: Option<bool> = opt(C, p, "hide_master_graphics")?;
    let title_from_slide: Option<Option<bool>> = match obj(C, p)?.get("title_from_slide") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(Json::Bool(b)) => Some(Some(*b)),
        Some(_) => return Err(bad(C, "`title_from_slide` must be boolean or null")),
    };
    // `cursor`: absent keeps it, `null` clears it, a value sets it (one undo step).
    let cursor: Option<Option<coursecraft_course::SlideCursor>> = match obj(C, p)?.get("cursor") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(value) => {
            let parsed: coursecraft_course::SlideCursor = serde_json::from_value(value.clone())
                .map_err(|e| bad(C, format!("`cursor`: {e}")))?;
            if let coursecraft_course::SlideCursor::Picture {
                src,
                hotspot_x,
                hotspot_y,
            } = &parsed
            {
                if src.trim().is_empty() || !coursecraft_course::is_safe_media_path(src) {
                    return Err(bad(C, "`cursor.src`: not a safe media path"));
                }
                let extension = src
                    .rsplit_once('.')
                    .map(|(_, ext)| ext.to_ascii_lowercase())
                    .unwrap_or_default();
                if !matches!(extension.as_str(), "png" | "svg") {
                    return Err(bad(C, "`cursor.src`: must be a PNG or SVG picture"));
                }
                if *hotspot_x > 8192 || *hotspot_y > 8192 {
                    return Err(bad(C, "`cursor`: hotspot is outside the picture"));
                }
            }
            Some(Some(parsed))
        }
    };
    if hide_master_graphics.is_some() {
        // Hiding is per using slide: the slide must name a master that exists.
        let target = s
            .course
            .play_slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        match target.master.as_deref() {
            Some(master) if s.course.master(master).is_some() => {}
            Some(master) => {
                return Err(EngineError::NotFound(format!(
                    "master {master:?} does not exist"
                )));
            }
            None => {
                return Err(EngineError::Invalid(format!("slide {sid:?} has no master")));
            }
        }
    }
    let mut box_title = None;
    if let Some(tfs) = title_from_slide {
        let Some(target) = s.course.play_slide(&sid) else {
            if s.course.slide(&sid).is_some() {
                return Err(EngineError::Invalid(format!(
                    "slide {sid:?} is not a play slide; only play slides can set title_from_slide"
                )));
            }
            return Err(EngineError::NotFound(format!(
                "slide {sid:?} does not exist"
            )));
        };
        if tfs == Some(true) && target.question.is_some() {
            if title.is_none() {
                let effective_hide = hide_master_graphics.unwrap_or(target.hide_master_graphics);
                let ph_text = effective_title_placeholder(&s.course, target, effective_hide)
                    .and_then(|ph| target.place_filler(&ph.id, PlaceholderKind::Title))
                    .and_then(|o| coursecraft_course::object_text_plain(&o.kind))
                    .and_then(|raw| coursecraft_course::normalize_slide_title_from_text(&raw));
                let question_text = target.question.as_ref().and_then(|q| {
                    if let Some(id) = &q.prompt_object {
                        let obj = target.objects.iter().find(|o| &o.id == id)?;
                        let raw = coursecraft_course::object_text_plain(&obj.kind)?;
                        coursecraft_course::normalize_slide_title_from_text(&raw)
                    } else {
                        coursecraft_course::normalize_slide_title_from_text(&q.prompt)
                    }
                });
                box_title = ph_text.or(question_text);
            }
        } else if tfs == Some(true) {
            let effective_hide = hide_master_graphics.unwrap_or(target.hide_master_graphics);
            let Some(ph) = effective_title_placeholder(&s.course, target, effective_hide) else {
                return Err(EngineError::Invalid(
                    "slide has no layout title placeholder".into(),
                ));
            };
            if title.is_none() {
                box_title = target
                    .place_filler(&ph.id, PlaceholderKind::Title)
                    .and_then(|o| coursecraft_course::object_text_plain(&o.kind))
                    .and_then(|raw| coursecraft_course::normalize_slide_title_from_text(&raw));
            }
        }
    }
    let is_play = s.course.play_slide(&sid).is_some();
    let slide = slide_mut(s, &sid)?;
    if let Some(value) = cursor {
        slide.cursor = value;
    }
    if let Some(hide) = hide_master_graphics {
        slide.hide_master_graphics = hide;
    }
    if let Some(hide) = hide_from_menu {
        slide.hide_from_menu = hide;
    }
    if let Some(n) = notes {
        slide.notes = n;
    }
    if let Some(t) = title {
        let t = text(C, t, "title")?;
        if t.trim().is_empty() {
            return Err(bad(C, "title is empty"));
        }
        if is_play && t != slide.title && title_from_slide != Some(Some(true)) {
            slide.title_from_slide = Some(false);
        }
        slide.title = t;
    }
    if let Some(value) = title_from_slide {
        slide.title_from_slide = value;
        if value == Some(true)
            && let Some(box_title) = box_title
        {
            slide.title = box_title;
        }
    }
    if let Some(ms) = duration_ms {
        if ms > MAX_DURATION_MS {
            return Err(bad(C, "duration is longer than 24 hours"));
        }
        slide.duration_ms = ms;
    }
    if let Some(mode) = revisit {
        slide.revisit = mode;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn slide_delete(s: &mut Session, p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    let id: String = req("slide.delete", p, "slide")?;
    if s.course.slides().count() <= 1 {
        return Err(EngineError::Invalid(
            "a course needs at least one slide".into(),
        ));
    }
    let mut found = false;
    for sc in &mut s.course.scenes {
        let before = sc.slides.len();
        sc.slides.retain(|sl| sl.id != id);
        found |= sc.slides.len() != before;
    }
    if !found {
        return Err(EngineError::NotFound(format!(
            "slide {id:?} does not exist"
        )));
    }
    s.course.retire_id(&id);
    let removed = clean_after_slides_removed(s, std::slice::from_ref(&id), None);
    keep_valid(s, was_valid)?;
    Ok(json!({ "removed_triggers": removed }))
}

pub(super) fn slide_move(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.move";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let target_scene_id: Option<String> = opt(C, p, "scene")?;
    let index: usize = req(C, p, "index")?;

    if let Some(tid) = target_scene_id.as_deref()
        && !s.course.scenes.iter().any(|sc| sc.id == tid)
    {
        return Err(EngineError::NotFound(format!(
            "scene {tid:?} does not exist"
        )));
    }

    let mut found = None;
    for sc in &mut s.course.scenes {
        if let Some(pos) = sc.slides.iter().position(|sl| sl.id == sid) {
            let slide = sc.slides.remove(pos);
            found = Some((sc.id.clone(), slide));
            break;
        }
    }
    let (source_scene_id, slide) =
        found.ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;

    let target_id = target_scene_id.as_deref().unwrap_or(&source_scene_id);
    let target_scene = s
        .course
        .scenes
        .iter_mut()
        .find(|sc| sc.id == target_id)
        .ok_or_else(|| EngineError::NotFound(format!("scene {target_id:?} does not exist")))?;

    let at = index.min(target_scene.slides.len());
    target_scene.slides.insert(at, slide);
    // Moving the scene's start slide to another scene clears that scene's
    // start slide in the same undo step (it falls back to its first slide).
    if target_id != source_scene_id
        && let Some(source) = s
            .course
            .scenes
            .iter_mut()
            .find(|sc| sc.id == source_scene_id)
        && source.start_slide.as_deref() == Some(sid.as_str())
    {
        source.start_slide = None;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn slide_duplicate(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.duplicate";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let after: Option<String> = opt(C, p, "after")?;
    let source = s
        .course
        .slide(&sid)
        .cloned()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    let source_followed = s.course.play_slide(&sid).is_some_and(|sl| {
        s.course.slide_has_title_source(sl) && s.course.slide_follows_title_box(sl)
    });
    let mut copy = copy_slide(&s.course, source, &sid, false);
    if source_followed {
        copy.slide.title_from_slide = Some(true);
    }
    let new_id = copy.slide.id.clone();
    let after = after.as_deref().or(Some(sid.as_str()));
    let original = s.course.slide(&sid).cloned();
    insert_slide_after(s, copy.slide, None, after)?;
    if let Some(original) = original {
        let languages = languages_of_slide(&s.course, &original);
        paste_slide_languages(&mut s.course, &original, &new_id, &languages);
    }
    if let Some(guides) = s.course.editor.slide_guides.get(&sid).cloned() {
        s.course.editor.slide_guides.insert(new_id.clone(), guides);
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": new_id, "skipped": copy.skipped }))
}

pub(super) fn slide_paste(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.paste";
    let was_valid = s.is_playable();
    let p = super::resource_copy::with_files_here(C, p, &mut s.course, true)?;
    let p: &Json = &p;
    let scene: Option<String> = opt(C, p, "scene")?;
    let after: Option<String> = opt(C, p, "after")?;
    let mut source: Slide = req(C, p, "slide")?;
    let old_id = source.id.clone();
    // Its translations and files in the languages of the course it came from.
    let languages: Vec<coursecraft_course::CourseLanguage> =
        opt(C, p, "languages")?.unwrap_or_default();
    let copied = (!languages.is_empty()).then(|| source.clone());
    // The layout the slide used where it came from, and that layout's slide master.
    let layouts: Vec<Slide> = opt(C, p, "layouts")?.unwrap_or_default();
    // The guides that were on this slide alone.
    let mut guides: Vec<coursecraft_course::Guide> = opt(C, p, "guides")?.unwrap_or_default();
    for guide in &guides {
        super::course::check_guide_pos(C, guide.at)?;
    }
    let followed = Followed::brought(&source, &layouts);
    if let Some(mid) = source.master.clone() {
        let same_builtin = super::builtin_designs::design_of(&mid).filter(|design| {
            layouts.iter().find(|m| m.id == mid).is_some_and(|wanted| {
                super::builtin_designs::matches_here(&s.course, design, wanted)
            })
        });
        if let Some(design) = same_builtin {
            source.master = Some(super::builtin_designs::ensure(&mut s.course, design, None));
        } else if let Some(id) = super::layout_copy::bring_layout(&mut s.course, &mid, &layouts) {
            source.master = Some(id);
        }
    }
    if let Some(mid) = source.master.clone()
        && s.course.master(&mid).is_none()
    {
        if let Some(design) = super::builtin_designs::design_of(&mid) {
            let ensured = super::builtin_designs::ensure(&mut s.course, design, None);
            source.master = Some(ensured);
        } else {
            source.master = None;
            source.hide_master_graphics = false;
            source.hidden_placeholders.clear();
            for obj in &mut source.objects {
                obj.place = None;
            }
            if source.question.is_none() && source.title_from_slide == Some(true) {
                source.title_from_slide = None;
            }
        }
    }
    if let Some(mid) = source.master.as_deref() {
        let places = s.course.design_places(mid);
        for obj in &mut source.objects {
            if obj.place.as_deref().is_some_and(|p| {
                !p.is_empty()
                    && !places.iter().any(|ph| {
                        ph.id == p && ph.placeholder.is_some_and(|k| k.matches_kind(&obj.kind))
                    })
            }) {
                obj.place = None;
            }
        }
    }
    // The layout it found here can belong to a slide master with other text levels.
    let levels_here = Followed::on(&s.course, &source);
    super::text_levels_follow::go_to(&mut source, &followed, None, &levels_here)?;
    let brought = super::component::bring_components(C, p, &mut s.course, &mut source)?;
    let source_followed = s.course.master(&old_id).is_none()
        && s.course.slide_has_title_source(&source)
        && s.course.slide_follows_title_box(&source);
    let mut copy = copy_slide(&s.course, source, &old_id, false);
    if source_followed {
        copy.slide.title_from_slide = Some(true);
    }
    let new_id = copy.slide.id.clone();
    insert_slide_after(s, copy.slide, scene.as_deref(), after.as_deref())?;
    if let Some(copied) = copied {
        paste_slide_languages(&mut s.course, &copied, &new_id, &languages);
    }
    let room = super::course::MAX_GUIDES.saturating_sub(s.course.editor.guides.len());
    guides.truncate(room);
    if !guides.is_empty() {
        s.course.editor.slide_guides.insert(new_id.clone(), guides);
    }
    keep_valid(s, was_valid)?;
    Ok(json!({
        "id": new_id,
        "skipped": copy.skipped.saturating_add(brought.skipped),
        "detached": brought.detached,
    }))
}

pub(super) fn slide_set_duration(s: &mut Session, p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    let id: String = req("slide.set_duration", p, "slide")?;
    let ms: u32 = req("slide.set_duration", p, "ms")?;
    if ms > MAX_DURATION_MS {
        return Err(bad(
            "slide.set_duration",
            "duration is longer than 24 hours",
        ));
    }
    slide_mut(s, &id)?.duration_ms = ms;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn slide_set_background(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.set_background";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let map = obj(C, p)?;
    let bg = match map.get("background") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(Json::String(hex)) => {
            let col = Color(hex.clone());
            validate_color(C, &col)?;
            Some(Some(col))
        }
        Some(_) => return Err(bad(C, "`background` must be string or null")),
    };
    let fill: Option<Option<FillStyle>> = match map.get("fill_style") {
        None => None,
        Some(value) => Some(
            serde_json::from_value(value.clone())
                .map_err(|e| bad(C, format!("`fill_style`: {e}")))?,
        ),
    };
    let layers: Option<Vec<coursecraft_course::BackgroundLayer>> = match map.get("layers") {
        None => None,
        Some(Json::Null) => Some(Vec::new()),
        Some(Json::Array(list)) if list.len() > coursecraft_course::MAX_BACKGROUND_LAYERS => {
            return Err(bad(
                C,
                format!(
                    "a slide can have at most {} background layers",
                    coursecraft_course::MAX_BACKGROUND_LAYERS
                ),
            ));
        }
        Some(value) => {
            if let Some(arr) = value.as_array() {
                for item in arr {
                    if let Some(op) = item.as_object().and_then(|m| m.get("opacity"))
                        && !op
                            .as_f64()
                            .is_some_and(|v| v.is_finite() && (0.0..=1.0).contains(&v))
                    {
                        return Err(bad(C, "`layers[].opacity` must be 0..=1"));
                    }
                }
            }
            Some(
                serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("`layers`: {e}")))?,
            )
        }
    };
    if bg.is_none() && fill.is_none() && layers.is_none() {
        return Err(bad(
            C,
            "give at least one of `background`, `fill_style` and `layers`",
        ));
    }
    let sl = slide_mut(s, &sid)?;
    if let Some(bg) = bg {
        sl.background = bg;
        // A colour without a fill replaces an imported gradient or picture, so the
        // colour picked in Background Styles is the one that shows.
        if fill.is_none() {
            sl.background_fill = None;
        }
    }
    if let Some(fill) = fill {
        sl.background_fill = fill;
    }
    if let Some(layers) = layers {
        sl.background_layers = layers;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn slide_set_transition(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.set_transition";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let transition = transition_param(C, p)?;
    let sl = slide_mut(s, &sid)?;
    sl.transition = transition;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Give every slide of every scene the same transition (Apply To All).
pub(super) fn slide_set_transition_all(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.set_transition_all";
    let was_valid = s.is_playable();
    let transition = transition_param(C, p)?;
    let mut count = 0usize;
    for slide in s
        .course
        .scenes
        .iter_mut()
        .flat_map(|sc| sc.slides.iter_mut())
    {
        slide.transition = transition.clone();
        count += 1;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "slides": count }))
}

/// The `transition` param: `null` for none, or a checked [`Transition`].
fn transition_param(cmd: &str, p: &Json) -> Result<Option<Transition>> {
    let map = obj(cmd, p)?;
    let trans_val = map
        .get("transition")
        .ok_or_else(|| bad(cmd, "missing `transition`"))?;
    let transition: Option<Transition> = match trans_val {
        Json::Null => None,
        val => {
            let t: Transition = serde_json::from_value(val.clone())
                .map_err(|e| bad(cmd, format!("invalid transition: {e}")))?;
            if t.duration_ms < 1 || t.duration_ms > 60000 {
                return Err(bad(cmd, "transition duration_ms must be 1..=60000"));
            }
            Some(t)
        }
    };
    Ok(transition)
}

/// An optional true/false override in a command's params: absent leaves it
/// alone, `null` clears it, a bool sets it.
fn flag_override(
    cmd: &str,
    map: &serde_json::Map<String, Json>,
    key: &str,
) -> Result<Option<Option<bool>>> {
    match map.get(key) {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(Json::Bool(value)) => Ok(Some(Some(*value))),
        Some(_) => Err(bad(cmd, format!("`{key}`: expected true, false or null"))),
    }
}

/// A condition in a command's params: absent leaves the slide's own alone, `null`
/// takes it away.
fn condition_param(
    cmd: &str,
    map: &serde_json::Map<String, Json>,
    key: &str,
) -> Result<Option<Option<Condition>>> {
    match map.get(key) {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(value) => serde_json::from_value(value.clone())
            .map(|condition| Some(Some(condition)))
            .map_err(|e| bad(cmd, format!("`{key}`: {e}"))),
    }
}

/// The navigation rules a slide has of its own, from the params of
/// `slide.set_player_overrides`.
fn set_navigation_rules(
    cmd: &str,
    p: &Json,
    overrides: &mut coursecraft_course::SlidePlayerOverrides,
) -> Result<()> {
    let map = obj(cmd, p)?;
    if let Some(condition) = condition_param(cmd, map, "next_when")? {
        overrides.next_when = condition;
    }
    if let Some(condition) = condition_param(cmd, map, "previous_when")? {
        overrides.previous_when = condition;
    }
    for (key, slot) in [
        ("auto_advance", &mut overrides.auto_advance),
        ("uncounted", &mut overrides.uncounted),
        ("skip_in_review", &mut overrides.skip_in_review),
    ] {
        if let Some(value) = opt::<bool>(cmd, p, key)? {
            *slot = value;
        }
    }
    Ok(())
}

pub(super) fn slide_set_player_overrides(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.set_player_overrides";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let map = obj(C, p)?;
    let next_requires: Option<Option<coursecraft_course::NextRequirement>> = match map
        .get("next_requires")
    {
        None => None,
        Some(Json::Null) => Some(None),
        Some(v) => {
            let rule: coursecraft_course::NextRequirement = serde_json::from_value(v.clone())
                .map_err(|e| bad(C, format!("`next_requires`: {e}")))?;
            course::check_next_requirement(s, C, &rule)?;
            Some(Some(rule))
        }
    };
    let phone_layout: Option<Option<coursecraft_course::PhoneLayout>> =
        match map.get("phone_layout") {
            None => None,
            Some(Json::Null) => Some(None),
            Some(v) => Some(Some(serde_json::from_value(v.clone()).map_err(|_| {
                bad(C, "`phone_layout` must be \"scale\", \"column\" or null")
            })?)),
        };
    let flags = [
        flag_override(C, map, "show_bar")?,
        flag_override(C, map, "show_nav")?,
        flag_override(C, map, "show_seekbar")?,
        flag_override(C, map, "show_menu")?,
        flag_override(C, map, "swipe_prev")?,
        flag_override(C, map, "swipe_next")?,
        flag_override(C, map, "show_submit")?,
    ];
    let sl = slide_mut(s, &sid)?;
    let mut overrides = sl.player.clone().unwrap_or_default();
    set_navigation_rules(C, p, &mut overrides)?;
    if let Some(rule) = next_requires {
        overrides.next_requires = rule;
    }
    if let Some(value) = flags[0] {
        overrides.show_bar = value;
    }
    if let Some(value) = flags[1] {
        overrides.show_nav = value;
    }
    if let Some(value) = flags[2] {
        overrides.show_seekbar = value;
    }
    if let Some(value) = flags[3] {
        overrides.show_menu = value;
    }
    if let Some(value) = flags[4] {
        overrides.swipe_prev = value;
    }
    if let Some(value) = flags[5] {
        overrides.swipe_next = value;
    }
    if let Some(value) = flags[6] {
        overrides.show_submit = value;
    }
    if let Some(value) = phone_layout {
        overrides.phone_layout = value;
    }
    sl.player = if overrides == coursecraft_course::SlidePlayerOverrides::default() {
        None
    } else {
        Some(overrides)
    };
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

// ---------------------------------------------------------------- masters

/// A new empty master record with `id` and `title`.
pub(crate) fn blank_master(id: String, title: String, parent: Option<String>) -> Slide {
    Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id,
        uid: String::new(),
        title,
        duration_ms: 5000,
        background: None,
        background_fill: None,
        background_layers: Vec::new(),
        objects: Vec::new(),
        layers: Vec::new(),
        groups: Vec::new(),
        triggers: Vec::new(),
        cue_points: Vec::new(),
        transition: None,
        question: None,
        draw: None,
        notes: String::new(),
        master: parent,
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    }
}

pub(super) fn master_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "master.add";
    let was_valid = s.is_playable();
    let id = fresh_id("master", s.course.taken_slide_ids());
    let title = text(
        C,
        opt(C, p, "title")?.unwrap_or_else(|| format!("Master {}", s.course.masters.len() + 1)),
        "title",
    )?;
    if title.trim().is_empty() {
        return Err(bad(C, "title is empty"));
    }
    s.course.masters.push(blank_master(id.clone(), title, None));
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

/// The top-level master `parent` that a layout may hang under: it must exist and have no
/// `master` of its own (one level only).
fn require_top_level_master(s: &Session, cmd: &str, parent: &str) -> Result<()> {
    let master = s
        .course
        .master(parent)
        .ok_or_else(|| EngineError::NotFound(format!("master {parent:?} does not exist")))?;
    if master.master.is_some() {
        return Err(bad(
            cmd,
            format!("master {parent:?} is itself a layout; a layout goes under a top-level master"),
        ));
    }
    Ok(())
}

/// Add a layout under a top-level master: a master whose `master` names it, inheriting
/// nothing else, in one undo step. `id` is optional (a fresh one otherwise); `title`
/// defaults to "Layout N".
pub(super) fn master_add_layout(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "master.add_layout";
    let was_valid = s.is_playable();
    let parent: String = req(C, p, "master")?;
    require_top_level_master(s, C, &parent)?;
    let given: Option<String> = opt(C, p, "id")?;
    let id = match given {
        Some(id) => {
            validate_id(C, &id)?;
            if s.course.all_slide_ids().any(|taken| taken == id) {
                return Err(bad(
                    C,
                    format!("id {id:?} is already used by a slide or master"),
                ));
            }
            id
        }
        None => fresh_id("layout", s.course.taken_slide_ids()),
    };
    let count = s.course.layouts_of(&parent).count();
    let title = text(
        C,
        opt(C, p, "title")?.unwrap_or_else(|| format!("Layout {}", count.saturating_add(1))),
        "title",
    )?;
    if title.trim().is_empty() {
        return Err(bad(C, "title is empty"));
    }
    // Keep a layout next to its siblings: right after the last master of the family.
    let at = s
        .course
        .masters
        .iter()
        .rposition(|m| m.id == parent || m.master.as_deref() == Some(parent.as_str()))
        .map_or(s.course.masters.len(), |i| i.saturating_add(1));
    s.course
        .masters
        .insert(at, blank_master(id.clone(), title, Some(parent)));
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

struct StdPlaceholderSpec {
    id: &'static str,
    kind: PlaceholderKind,
    rect: (f32, f32, f32, f32),
    size: Option<f32>,
    bold: Option<bool>,
    align: Option<coursecraft_course::Align>,
}

fn std_placeholder(course: &Course, spec: StdPlaceholderSpec) -> Object {
    let w = if course.slide_size.w > 0 {
        course.slide_size.w as f32
    } else {
        1280.0
    };
    let h = if course.slide_size.h > 0 {
        course.slide_size.h as f32
    } else {
        720.0
    };
    let (fx, fy, fw, fh) = spec.rect;
    let mut frame = Rect {
        x: w * fx,
        y: h * fy,
        w: w * fw,
        h: h * fh,
    };
    clamp_frame(&mut frame, course.slide_size);
    let mut obj = placeholder_object(course, spec.kind, frame, spec.id.into());
    if let ObjectKind::Text { style, .. } = &mut obj.kind {
        if let Some(size) = spec.size {
            style.size = size;
        }
        if let Some(bold) = spec.bold {
            style.bold = bold;
        }
        if let Some(align) = spec.align {
            style.align = align;
        }
    }
    obj
}

fn build_std_layout(
    course: &Course,
    id: String,
    title: &str,
    parent_id: &str,
    specs: Vec<StdPlaceholderSpec>,
) -> Slide {
    let mut layout = blank_master(id, title.into(), Some(parent_id.into()));
    layout.objects = specs
        .into_iter()
        .map(|spec| std_placeholder(course, spec))
        .collect();
    layout
}

/// Build the 9 clean-room standard slide layouts proportionally to `course.slide_size`
/// under top-level master `parent_id`, assigning each a fresh unique layout id.
pub(crate) fn build_standard_layouts(course: &Course, parent_id: &str) -> Vec<Slide> {
    use coursecraft_course::Align;

    let mut taken: BTreeSet<String> = course.taken_slide_ids().map(str::to_owned).collect();
    let mut next_id = || {
        let id = fresh_id_in("layout", &taken);
        taken.insert(id.clone());
        id
    };

    let definitions: [(&str, Vec<StdPlaceholderSpec>); 9] = [
        (
            "Title Slide",
            vec![
                StdPlaceholderSpec {
                    id: "title",
                    kind: PlaceholderKind::Title,
                    rect: (0.08, 0.28, 0.84, 0.22),
                    size: Some(44.0),
                    bold: None,
                    align: Some(Align::Center),
                },
                StdPlaceholderSpec {
                    id: "subtitle",
                    kind: PlaceholderKind::Text,
                    rect: (0.12, 0.54, 0.76, 0.16),
                    size: Some(22.0),
                    bold: None,
                    align: Some(Align::Center),
                },
            ],
        ),
        (
            "Title and Content",
            vec![
                StdPlaceholderSpec {
                    id: "title",
                    kind: PlaceholderKind::Title,
                    rect: (0.06, 0.06, 0.88, 0.15),
                    size: None,
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "content",
                    kind: PlaceholderKind::Content,
                    rect: (0.06, 0.25, 0.88, 0.67),
                    size: Some(20.0),
                    bold: None,
                    align: None,
                },
            ],
        ),
        (
            "Section Header",
            vec![
                StdPlaceholderSpec {
                    id: "title",
                    kind: PlaceholderKind::Title,
                    rect: (0.08, 0.34, 0.84, 0.20),
                    size: Some(42.0),
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "subtitle",
                    kind: PlaceholderKind::Text,
                    rect: (0.08, 0.57, 0.84, 0.16),
                    size: Some(22.0),
                    bold: None,
                    align: None,
                },
            ],
        ),
        (
            "Two Content",
            vec![
                StdPlaceholderSpec {
                    id: "title",
                    kind: PlaceholderKind::Title,
                    rect: (0.06, 0.06, 0.88, 0.15),
                    size: None,
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "content",
                    kind: PlaceholderKind::Content,
                    rect: (0.06, 0.25, 0.42, 0.67),
                    size: Some(20.0),
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "content2",
                    kind: PlaceholderKind::Content,
                    rect: (0.52, 0.25, 0.42, 0.67),
                    size: Some(20.0),
                    bold: None,
                    align: None,
                },
            ],
        ),
        (
            "Comparison",
            vec![
                StdPlaceholderSpec {
                    id: "title",
                    kind: PlaceholderKind::Title,
                    rect: (0.06, 0.06, 0.88, 0.15),
                    size: None,
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "heading1",
                    kind: PlaceholderKind::Text,
                    rect: (0.06, 0.24, 0.42, 0.10),
                    size: Some(22.0),
                    bold: Some(true),
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "heading2",
                    kind: PlaceholderKind::Text,
                    rect: (0.52, 0.24, 0.42, 0.10),
                    size: Some(22.0),
                    bold: Some(true),
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "content",
                    kind: PlaceholderKind::Content,
                    rect: (0.06, 0.36, 0.42, 0.56),
                    size: Some(20.0),
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "content2",
                    kind: PlaceholderKind::Content,
                    rect: (0.52, 0.36, 0.42, 0.56),
                    size: Some(20.0),
                    bold: None,
                    align: None,
                },
            ],
        ),
        (
            "Title Only",
            vec![StdPlaceholderSpec {
                id: "title",
                kind: PlaceholderKind::Title,
                rect: (0.06, 0.06, 0.88, 0.15),
                size: None,
                bold: None,
                align: None,
            }],
        ),
        ("Blank", Vec::new()),
        (
            "Content with Caption",
            vec![
                StdPlaceholderSpec {
                    id: "title",
                    kind: PlaceholderKind::Title,
                    rect: (0.06, 0.08, 0.34, 0.18),
                    size: Some(30.0),
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "caption",
                    kind: PlaceholderKind::Text,
                    rect: (0.06, 0.30, 0.34, 0.60),
                    size: Some(18.0),
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "content",
                    kind: PlaceholderKind::Content,
                    rect: (0.44, 0.08, 0.50, 0.82),
                    size: Some(20.0),
                    bold: None,
                    align: None,
                },
            ],
        ),
        (
            "Picture with Caption",
            vec![
                StdPlaceholderSpec {
                    id: "picture",
                    kind: PlaceholderKind::Picture,
                    rect: (0.06, 0.06, 0.88, 0.56),
                    size: None,
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "title",
                    kind: PlaceholderKind::Title,
                    rect: (0.06, 0.65, 0.88, 0.12),
                    size: Some(28.0),
                    bold: None,
                    align: None,
                },
                StdPlaceholderSpec {
                    id: "caption",
                    kind: PlaceholderKind::Text,
                    rect: (0.06, 0.79, 0.88, 0.15),
                    size: Some(18.0),
                    bold: None,
                    align: None,
                },
            ],
        ),
    ];

    definitions
        .into_iter()
        .map(|(title, specs)| build_std_layout(course, next_id(), title, parent_id, specs))
        .collect()
}

/// Add the 9 standard slide layouts under an existing top-level master that has no layouts yet,
/// in one undo step; returns `{ids}`.
pub(super) fn master_add_standard_layouts(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "master.add_standard_layouts";
    let was_valid = s.is_playable();
    let parent: String = req(C, p, "master")?;
    require_top_level_master(s, C, &parent)?;
    if s.course.layouts_of(&parent).next().is_some() {
        return Err(bad(C, format!("master {parent:?} already has layouts")));
    }
    let layouts = build_standard_layouts(&s.course, &parent);
    let created_ids: Vec<String> = layouts.iter().map(|l| l.id.clone()).collect();
    let at = s
        .course
        .masters
        .iter()
        .position(|m| m.id == parent)
        .map_or(s.course.masters.len(), |i| i.saturating_add(1));
    s.course.masters.splice(at..at, layouts);
    keep_valid(s, was_valid)?;
    Ok(json!({ "ids": created_ids }))
}

/// Copy a layout (objects, groups, triggers, background) under the same parent, in one
/// undo step; returns `{id}`. The copy's objects get fresh ids, like a duplicated slide.
pub(super) fn master_duplicate_layout(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "master.duplicate_layout";
    let was_valid = s.is_playable();
    let layout: String = req(C, p, "layout")?;
    let source = s
        .course
        .master(&layout)
        .cloned()
        .ok_or_else(|| EngineError::NotFound(format!("master {layout:?} does not exist")))?;
    if s.course.layout_parent(&source).is_none() {
        return Err(bad(C, format!("master {layout:?} is not a layout")));
    }
    let title: Option<String> = opt(C, p, "title")?;
    let title = match title {
        Some(t) => text(C, t, "title")?,
        None => format!("{} copy", source.title),
    };
    if title.trim().is_empty() {
        return Err(bad(C, "title is empty"));
    }
    let mut copy = copy_slide(&s.course, source, &layout, false).slide;
    copy.id = fresh_id("layout", s.course.taken_slide_ids());
    copy.title = title;
    copy.preserve = false;
    let new_id = copy.id.clone();
    let at = s
        .course
        .masters
        .iter()
        .position(|m| m.id == layout)
        .map_or(s.course.masters.len(), |i| i.saturating_add(1));
    s.course.masters.insert(at, copy);
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": new_id }))
}

pub(super) fn master_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "master.delete";
    let was_valid = s.is_playable();
    let id: String = req(C, p, "master")?;
    if s.course.master(&id).is_none() {
        return Err(EngineError::NotFound(format!(
            "master {id:?} does not exist"
        )));
    }
    // A master takes its layouts (and anything chained below them) with it.
    let mut gone: BTreeSet<String> = BTreeSet::from([id.clone()]);
    loop {
        let before = gone.len();
        let more: Vec<String> = s
            .course
            .masters
            .iter()
            .filter(|m| m.master.as_deref().is_some_and(|p| gone.contains(p)))
            .map(|m| m.id.clone())
            .collect();
        gone.extend(more);
        if gone.len() == before {
            break;
        }
    }
    s.course.masters.retain(|m| !gone.contains(&m.id));
    for id in &gone {
        s.course.retire_id(id);
    }
    let uses_gone = |slide: &Slide| slide.master.as_deref().is_some_and(|m| gone.contains(m));
    for scene in &mut s.course.scenes {
        for slide in &mut scene.slides {
            if uses_gone(slide) {
                slide.master = None;
                slide.hidden_placeholders.clear();
                slide.hide_master_graphics = false;
                slide.objects.iter_mut().for_each(|o| o.place = None);
                if slide.title_from_slide == Some(true) {
                    slide.title_from_slide = None;
                }
            }
        }
    }
    for template in &mut s.course.templates {
        if uses_gone(template) {
            template.master = None;
            template.hidden_placeholders.clear();
            template.hide_master_graphics = false;
            template.objects.iter_mut().for_each(|o| o.place = None);
            if template.title_from_slide == Some(true) {
                template.title_from_slide = None;
            }
        }
    }
    for bank in &mut s.course.banks {
        for slide in &mut bank.slides {
            if uses_gone(slide) {
                slide.objects.iter_mut().for_each(|o| o.place = None);
                slide.master = None;
                slide.hidden_placeholders.clear();
                slide.hide_master_graphics = false;
                if slide.title_from_slide == Some(true) {
                    slide.title_from_slide = None;
                }
            }
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn master_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "master.update";
    let was_valid = s.is_playable();
    let mid: String = req(C, p, "master")?;
    let map = obj(C, p)?;
    let hide = match map.get("hide_master_graphics") {
        None => None,
        Some(Json::Bool(value)) => Some(*value),
        Some(_) => return Err(bad(C, "`hide_master_graphics` must be a bool")),
    };
    let preserve = match map.get("preserve") {
        Some(Json::Bool(value)) => Some(*value),
        None if hide.is_some() => None,
        _ => return Err(bad(C, "`preserve` (bool) is required")),
    };
    let is_layout = s
        .course
        .master(&mid)
        .ok_or_else(|| EngineError::NotFound(format!("master {mid:?} does not exist")))
        .map(|m| s.course.layout_parent(m).is_some())?;
    if hide.is_some() && !is_layout {
        return Err(bad(
            C,
            "`hide_master_graphics` applies to a layout: it hides the parent master's objects",
        ));
    }
    let master = s
        .course
        .masters
        .iter_mut()
        .find(|master| master.id == mid)
        .ok_or_else(|| EngineError::NotFound(format!("master {mid:?} does not exist")))?;
    if let Some(preserve) = preserve {
        master.preserve = preserve;
    }
    if let Some(hide) = hide {
        master.hide_master_graphics = hide;
    }
    let (preserve, hide) = (master.preserve, master.hide_master_graphics);
    keep_valid(s, was_valid)?;
    Ok(json!({ "master": mid, "preserve": preserve, "hide_master_graphics": hide }))
}

/// Remove every master that no slide, bank slide, template or other master uses,
/// except preserved ones, in one undo step. Nothing to remove returns an empty
/// list, not an error.
pub(super) fn master_delete_unused(s: &mut Session, p: &Json) -> Result<Json> {
    let _ = p;
    let was_valid = s.is_playable();
    let removed: Vec<String> = s.course.unused_master_ids();
    if !removed.is_empty() {
        s.course
            .masters
            .retain(|master| !removed.iter().any(|id| id == &master.id));
        for id in &removed {
            s.course.retire_id(id);
        }
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "removed": removed }))
}

fn placeholder_kind_param(cmd: &str, raw: &str) -> Result<PlaceholderKind> {
    PlaceholderKind::from_id(raw.trim()).ok_or_else(|| {
        bad(
            cmd,
            format!(
                "`kind` must be \"text\", \"picture\", \"media\", \"content\" or \"title\" (was {raw:?})"
            ),
        )
    })
}

/// A sensible default frame for a new placeholder: fractions of the slide size.
fn placeholder_default_frame(course: &Course, kind: PlaceholderKind) -> Rect {
    let w = if course.slide_size.w > 0 {
        course.slide_size.w as f32
    } else {
        1280.0
    };
    let h = if course.slide_size.h > 0 {
        course.slide_size.h as f32
    } else {
        720.0
    };
    let (fx, fy, fw, fh) = match kind {
        PlaceholderKind::Text => (0.10, 0.16, 0.80, 0.20),
        PlaceholderKind::Title => (0.08, 0.05, 0.84, 0.16),
        PlaceholderKind::Picture | PlaceholderKind::Media => (0.24, 0.20, 0.52, 0.60),
        PlaceholderKind::Content => (0.10, 0.32, 0.80, 0.52),
    };
    Rect {
        x: w * fx,
        y: h * fy,
        w: w * fw,
        h: h * fh,
    }
}

/// The object a new placeholder of `kind` starts as: a text box (text, title and
/// content), a picture with no source (picture) or a video with no source
/// (media). The empty sources are valid only because the object is a placeholder.
fn placeholder_underlying_kind(course: &Course, kind: PlaceholderKind) -> ObjectKind {
    match kind {
        PlaceholderKind::Text | PlaceholderKind::Content | PlaceholderKind::Title => {
            let mut style = TextStyle::default();
            style.font.clone_from(&course.theme.font);
            style.color.clone_from(&course.theme.text);
            if kind == PlaceholderKind::Title {
                style.size = 36.0;
                style.bold = true;
            } else {
                style.size = 24.0;
            }
            ObjectKind::Text {
                fill: None,
                text: String::new(),
                style,
                runs: Vec::new(),
                paragraphs: Vec::new(),
                autofit: Autofit::None,
                text_style: None,
                outline: None,
                point_text: false,
            }
        }
        PlaceholderKind::Picture => ObjectKind::Image {
            src: String::new(),
            alt: String::new(),
            crop: None,
            outline: None,
            shape: None,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            zoomable: false,
            frame: None,
            compression: None,
        },
        PlaceholderKind::Media => ObjectKind::Video {
            src: String::new(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            cues: Vec::new(),
            poster: None,
            compression: None,
            new_window: false,
            fade_in_ms: 0,
            fade_out_ms: 0,
            controls: coursecraft_course::VideoControls::None,
            rate: 1.0,
            loop_playback: false,
            caption_tracks: Vec::new(),
        },
    }
}

pub(super) fn placeholder_object(
    course: &Course,
    kind: PlaceholderKind,
    frame: Rect,
    id: String,
) -> Object {
    Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        placeholder: Some(kind),
        id,
        name: format!("{} placeholder", kind.label()),
        kind: placeholder_underlying_kind(course, kind),
        frame,
        timing: Timing::default(),
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        stretch: false,
    }
}

fn title_placeholder_id(master: &Slide) -> Option<String> {
    master
        .objects
        .iter()
        .find(|object| object.placeholder == Some(PlaceholderKind::Title))
        .map(|object| object.id.clone())
}

/// The id for a new placeholder on master `mid`: the caller's (`validate_id`
/// checked, no clash on the master) or a fresh one avoiding the master's own
/// and its linked slides' ids.
fn placeholder_new_id(
    course: &Course,
    cmd: &str,
    mid: &str,
    master: &Slide,
    kind: PlaceholderKind,
    custom: Option<String>,
) -> Result<String> {
    match custom {
        Some(custom) => {
            validate_id(cmd, &custom)?;
            if master.local_ids().any(|existing| existing == custom) {
                return Err(EngineError::Invalid(format!(
                    "object id {custom:?} already exists on master {mid:?}"
                )));
            }
            Ok(custom)
        }
        None => {
            let prefix = match kind {
                PlaceholderKind::Text | PlaceholderKind::Content => "text",
                PlaceholderKind::Title => "title",
                PlaceholderKind::Picture => "image",
                PlaceholderKind::Media => "video",
            };
            let mut taken: BTreeSet<String> = master.local_ids().map(str::to_owned).collect();
            taken.extend(super::master_link_ids(course, mid));
            Ok(fresh_id(prefix, taken.iter().map(String::as_str)))
        }
    }
}

/// Add a placeholder object of `kind` to a master, in one undo step. A title
/// placeholder is refused when the master already has one (at most one per master).
pub(super) fn master_add_placeholder(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "master.add_placeholder";
    let was_valid = s.is_playable();
    let mid: String = req(C, p, "master")?;
    let raw_kind: String = req(C, p, "kind")?;
    let kind = placeholder_kind_param(C, &raw_kind)?;
    let custom_id: Option<String> = opt(C, p, "id")?;
    let mut frame: Rect =
        opt(C, p, "frame")?.unwrap_or_else(|| placeholder_default_frame(&s.course, kind));
    clamp_frame(&mut frame, s.course.slide_size);
    let pos = s
        .course
        .masters
        .iter()
        .position(|master| master.id == mid)
        .ok_or_else(|| EngineError::NotFound(format!("master {mid:?} does not exist")))?;
    let id = {
        let master = s
            .course
            .masters
            .get(pos)
            .ok_or_else(|| EngineError::NotFound(format!("master {mid:?} does not exist")))?;
        if kind == PlaceholderKind::Title
            && let Some(existing) = title_placeholder_id(master)
        {
            return Err(bad(
                C,
                format!("master {mid:?} already has a title placeholder ({existing:?})"),
            ));
        }
        placeholder_new_id(&s.course, C, &mid, master, kind, custom_id)?
    };
    let object = placeholder_object(&s.course, kind, frame, id.clone());
    if let Some(master) = s.course.masters.get_mut(pos) {
        master.objects.push(object);
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

/// Add or remove a master's title placeholder (at most one), in one undo step.
/// Enabling when one already exists changes nothing. Returns the title
/// placeholder's id after the step, or `null` when there is none.
pub(super) fn master_set_title_placeholder(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "master.set_title_placeholder";
    let was_valid = s.is_playable();
    let mid: String = req(C, p, "master")?;
    let enabled: bool = req(C, p, "enabled")?;
    let pos = s
        .course
        .masters
        .iter()
        .position(|master| master.id == mid)
        .ok_or_else(|| EngineError::NotFound(format!("master {mid:?} does not exist")))?;
    if enabled {
        let existing = s.course.masters.get(pos).and_then(title_placeholder_id);
        if let Some(id) = existing {
            return Ok(json!({ "id": id }));
        }
        let frame = placeholder_default_frame(&s.course, PlaceholderKind::Title);
        let id = {
            let master =
                s.course.masters.get(pos).ok_or_else(|| {
                    EngineError::NotFound(format!("master {mid:?} does not exist"))
                })?;
            placeholder_new_id(&s.course, C, &mid, master, PlaceholderKind::Title, None)?
        };
        let object = placeholder_object(&s.course, PlaceholderKind::Title, frame, id.clone());
        if let Some(master) = s.course.masters.get_mut(pos) {
            master.objects.push(object);
        }
        keep_valid(s, was_valid)?;
        return Ok(json!({ "id": id }));
    }
    let removed_ids: Vec<String> = {
        let Some(master) = s.course.masters.get_mut(pos) else {
            return Err(EngineError::NotFound(format!(
                "master {mid:?} does not exist"
            )));
        };
        let removed_ids: Vec<String> = master
            .objects
            .iter()
            .filter(|object| object.placeholder == Some(PlaceholderKind::Title))
            .map(|object| object.id.clone())
            .collect();
        master
            .objects
            .retain(|object| object.placeholder != Some(PlaceholderKind::Title));
        // Removing an object leaves no dangling group record or drop target
        // behind, exactly as `object.delete` cleans up.
        let _ = super::remove_empty_group_records(master);
        for object in master.objects.iter_mut().chain(
            master
                .layers
                .iter_mut()
                .flat_map(|layer| layer.objects.iter_mut()),
        ) {
            if let Some(drag) = object.drag.as_mut() {
                drag.targets.retain(|target| !removed_ids.contains(target));
            }
        }
        removed_ids
    };
    let _ = removed_ids;
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": Option::<String>::None }))
}

pub(super) fn slide_hide_placeholder(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.hide_placeholder";
    let sid: String = req(C, p, "slide")?;
    let ph: String = req(C, p, "placeholder")?;
    let slide = s
        .course
        .play_slide(&sid)
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    if slide.hidden_placeholders.contains(&ph) {
        s.skip_undo = true;
        return Ok(json!({"hidden":false}));
    }
    if slide.place_is_filled(&ph)
        || !s
            .course
            .all_slide_placeholders(slide)
            .iter()
            .any(|o| o.id == ph && !o.editor_hidden)
    {
        return Err(bad(C, "expected a visible unfilled placeholder"));
    }
    let was_valid = s.is_playable();
    slide_mut(s, &sid)?.hidden_placeholders.push(ph);
    let clear_title_from_slide = s.course.play_slide(&sid).is_some_and(|slide| {
        slide.title_from_slide == Some(true) && !s.course.slide_has_title_source(slide)
    });
    if clear_title_from_slide {
        slide_mut(s, &sid)?.title_from_slide = None;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({"hidden":true}))
}

pub(super) fn slide_restore_placeholders(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.restore_placeholders";
    let sid: String = req(C, p, "slide")?;
    let ph: Option<String> = opt(C, p, "placeholder")?;
    if s.course.play_slide(&sid).is_none() {
        return Err(EngineError::NotFound(format!(
            "slide {sid:?} does not exist"
        )));
    }
    let was_valid = s.is_playable();
    let ids = &mut slide_mut(s, &sid)?.hidden_placeholders;
    let before = ids.len();
    if let Some(ph) = ph {
        ids.retain(|id| *id != ph);
    } else {
        ids.clear();
    }
    let restored = before - ids.len();
    if restored == 0 {
        s.skip_undo = true;
    } else {
        keep_valid(s, was_valid)?;
    }
    Ok(json!({"restored":restored}))
}

/// Fill one placeholder of the slide's master: create a normal slide object with
/// the placeholder's id and frame (and, for text, its formatting), in one undo
/// step. `kind` is the filled object kind the caller picked (a picture or video
/// with its `src`); without it, text, title and content placeholders fill with a
/// text box. Filling a title placeholder without `kind` prefills the slide's title; a
/// supplied text `kind` keeps its own text, even when empty. Refuses
/// cleanly when the slide already has an object with that id.
pub(super) fn slide_fill_placeholder(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.fill_placeholder";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let phid: String = req(C, p, "placeholder")?;
    super::object::check_handle_input(C, p)?;
    let mut supplied: Option<ObjectKind> = opt(C, p, "kind")?;
    if let Some(ref mut kind) = supplied {
        super::object::normalize_slider_handle_size(kind);
    }
    // The picture's own size, which the engine cannot read, to fill a full-bleed place.
    let ratio = match opt::<[f32; 2]>(C, p, "size")? {
        None => None,
        Some([w, h]) if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 => {
            Some(w / h).filter(|r| r.is_finite() && *r > 0.0)
        }
        Some(_) => {
            return Err(bad(
                C,
                "`size` must be a positive finite [width, height] pair",
            ));
        }
    };
    let (master_id, slide_title) = {
        let slide = s
            .course
            .play_slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let master_id = slide
            .master
            .clone()
            .ok_or_else(|| EngineError::Invalid(format!("slide {sid:?} has no master")))?;
        (master_id, slide.title.clone())
    };
    if s.course.master(&master_id).is_none() {
        return Err(EngineError::NotFound(format!(
            "master {master_id:?} does not exist"
        )));
    }
    // The placeholders the slide can actually fill (`Course::slide_placeholders`): those of
    // the masters that draw under it, so a hidden parent's placeholder is out, and a
    // non-placeholder object of the same id elsewhere in the chain never shadows one.
    let placeholder = s
        .course
        .play_slide(&sid)
        .and_then(|slide| {
            s.course
                .slide_placeholders(slide)
                .into_iter()
                .find(|object| object.id == phid)
        })
        .cloned()
        .ok_or_else(|| {
            EngineError::NotFound(format!(
                "object {phid:?} is not a visible placeholder of master {master_id:?}"
            ))
        })?;
    let ph_kind = placeholder.placeholder.ok_or_else(|| {
        EngineError::Invalid(format!(
            "object {phid:?} on master {master_id:?} is not a placeholder"
        ))
    })?;
    // An object with the placeholder's id that fills another place keeps its id, so the
    // new object gets a fresh one and names the place.
    let (id_in_use, filled) = s.course.play_slide(&sid).map_or((false, false), |slide| {
        let moved_away = slide
            .objects
            .iter()
            .any(|o| o.id == phid && o.place.as_deref().is_some_and(|p| p != phid));
        (
            !moved_away && slide.local_ids().any(|id| id == phid),
            slide.place_claimants(&phid).next().is_some(),
        )
    });
    if id_in_use || filled {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} already has an object, layer or group {phid:?}"
        )));
    }
    let id = s
        .course
        .play_slide(&sid)
        .filter(|slide| slide.local_ids().any(|id| id == phid))
        .map_or_else(
            || phid.clone(),
            |slide| {
                let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
                taken.extend(super::master_link_ids(&s.course, &sid));
                fresh_id(
                    kind_prefix(&placeholder.kind),
                    taken.iter().map(String::as_str),
                )
            },
        );
    // The placeholder's own text formatting, when it holds a text box.
    let from_placeholder = match &placeholder.kind {
        ObjectKind::Text {
            style,
            autofit,
            outline,
            fill,
            text_style,
            point_text,
            ..
        } => Some((
            style.clone(),
            *autofit,
            (outline.clone(), fill.clone()),
            text_style.clone(),
            *point_text,
        )),
        _ => None,
    };
    let expected = match ph_kind {
        PlaceholderKind::Text | PlaceholderKind::Title => "a text box",
        PlaceholderKind::Picture => "a picture",
        PlaceholderKind::Media => "a video",
        PlaceholderKind::Content => "a text box or a picture",
    };
    let text_fill = |text: String,
                     runs: Vec<TextRun>,
                     paragraphs: Vec<coursecraft_course::Paragraph>,
                     style: TextStyle,
                     autofit: Autofit,
                     outline: (Option<Outline>, Option<coursecraft_course::Color>),
                     text_style: Option<String>,
                     point_text: bool|
     -> ObjectKind {
        let (style, autofit, (outline, fill), text_style, point_text) = from_placeholder
            .clone()
            .unwrap_or((style, autofit, outline, text_style, point_text));
        ObjectKind::Text {
            text,
            style,
            runs,
            paragraphs,
            autofit,
            text_style,
            outline,
            fill,
            point_text,
        }
    };
    let kind = match supplied {
        Some(ObjectKind::Text {
            text,
            style,
            runs,
            paragraphs,
            autofit,
            text_style,
            outline,
            fill,
            point_text,
        }) if matches!(
            ph_kind,
            PlaceholderKind::Text | PlaceholderKind::Title | PlaceholderKind::Content
        ) =>
        {
            // The supplied text wins, an empty one included: the editor fills a placeholder
            // empty when you click it, so you type the title yourself (GitHub #34).
            text_fill(
                text,
                runs,
                paragraphs,
                style,
                autofit,
                (outline, fill),
                text_style,
                point_text,
            )
        }
        Some(k @ ObjectKind::Image { .. })
            if matches!(ph_kind, PlaceholderKind::Picture | PlaceholderKind::Content) =>
        {
            k
        }
        Some(k @ ObjectKind::Video { .. }) if ph_kind == PlaceholderKind::Media => k,
        Some(_) => {
            return Err(bad(
                C,
                format!(
                    "`kind` must be {expected} for a {} placeholder",
                    ph_kind.id()
                ),
            ));
        }
        None => match ph_kind {
            PlaceholderKind::Text | PlaceholderKind::Content => {
                let Some((style, autofit, (outline, fill), text_style, point_text)) =
                    from_placeholder
                else {
                    return Err(bad(
                        C,
                        format!(
                            "the {} placeholder {phid:?} holds no text to copy its formatting from",
                            ph_kind.id()
                        ),
                    ));
                };
                ObjectKind::Text {
                    text: String::new(),
                    style,
                    runs: Vec::new(),
                    paragraphs: Vec::new(),
                    autofit,
                    text_style,
                    outline,
                    fill,
                    point_text,
                }
            }
            PlaceholderKind::Title => {
                let Some((style, autofit, (outline, fill), text_style, point_text)) =
                    from_placeholder
                else {
                    return Err(bad(
                        C,
                        format!(
                            "the title placeholder {phid:?} holds no text to copy its formatting from"
                        ),
                    ));
                };
                ObjectKind::Text {
                    text: if coursecraft_course::is_automatic_slide_title(&slide_title) {
                        String::new()
                    } else {
                        slide_title.clone()
                    },
                    style,
                    runs: Vec::new(),
                    paragraphs: Vec::new(),
                    autofit,
                    text_style,
                    outline,
                    fill,
                    point_text,
                }
            }
            PlaceholderKind::Picture => {
                return Err(bad(
                    C,
                    "`kind` (a picture with a `src`) is required to fill a picture placeholder",
                ));
            }
            PlaceholderKind::Media => {
                return Err(bad(
                    C,
                    "`kind` (a video with a `src`) is required to fill a media placeholder",
                ));
            }
        },
    };
    let mut kind = kind;
    // A place that gives its text a spacing (a built-in design) passes it on.
    if let (
        ObjectKind::Text {
            text, paragraphs, ..
        },
        ObjectKind::Text {
            paragraphs: given, ..
        },
    ) = (&mut kind, &placeholder.kind)
        && paragraphs.is_empty()
        && let Some(first) = given.first()
    {
        *paragraphs = vec![first.clone(); text.split('\n').count()];
    }
    let slide_size = s.course.slide_size;
    let insert_at = super::builtin_designs::insert_index_for_place(&s.course, &sid, &phid);
    let follow_before = TitleFollowBefore::capture(&s.course, &sid);
    let slide = slide_mut(s, &sid)?;
    let mut filled = Object {
        former_group: None,
        place: (id != phid).then(|| phid.clone()),
        phone: None,
        button_set: None,
        placeholder: None,
        id: id.clone(),
        name: placeholder.name.clone(),
        kind,
        frame: placeholder.frame,
        timing: placeholder.timing,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: placeholder.rotation,
        flip_h: placeholder.flip_h,
        flip_v: placeholder.flip_v,
        opacity: placeholder.opacity,
        shadow: placeholder.shadow.clone(),
        backdrop: placeholder.backdrop,
        glow: placeholder.glow.clone(),
        drag: None,
        locked: false,
        editor_hidden: false,
        stretch: false,
    };
    if let Some(ratio) = ratio {
        super::design::place_filled_media(&mut filled, placeholder.frame, slide_size, ratio);
    }
    match insert_at {
        Some(at) if at <= slide.objects.len() => slide.objects.insert(at, filled),
        _ => slide.objects.push(filled),
    }
    if let Some(follow) = follow_before {
        follow.apply(&mut s.course, &sid, &phid);
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn apply_layout_to_question(course: &mut Course, id: &str, reset: bool, creating: bool) {
    let Some(mut slide) = course
        .play_slide(id)
        .filter(|s| s.question.is_some())
        .cloned()
    else {
        return;
    };
    if creating
        && let Some(title) = course.slide_title_object(&slide)
        && course.slide_title_box_text(&slide).is_none()
        && title.states.is_empty()
        && title.group.is_none()
        && !title.locked
        && title.entrance.is_none()
        && title.exit.is_none()
        && slide.question.as_ref().is_some_and(|q| {
            q.prompt_object.as_ref() != Some(&title.id)
                && !q
                    .choices
                    .iter()
                    .any(|c| c.object.as_ref() == Some(&title.id))
        })
        && !slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| &l.triggers))
            .any(|t| t.rebind_object(&title.id, "") != *t)
    {
        let id = title.id.clone();
        slide.objects.retain(|o| o.id != id);
    }
    course.fit_question_to_layout(&mut slide, reset);
    if let Some(target) = course.play_slide_mut(id) {
        *target = slide;
    }
}

pub(super) fn slide_set_master(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.set_master";
    let was_valid = s.is_playable();
    let slides: Vec<String> = req(C, p, "slides")?;
    let master: Option<String> = opt(C, p, "master")?;
    if slides.is_empty() {
        return Err(bad(C, "`slides` is empty"));
    }
    if let Some(ref master) = master
        && s.course.master(master).is_none()
    {
        return Err(EngineError::NotFound(format!(
            "master {master:?} does not exist"
        )));
    }
    // Scene slides and question-bank slides take a master; masters and templates do not.
    for id in &slides {
        if s.course.play_slide(id).is_none() {
            return Err(EngineError::NotFound(format!(
                "slide {id:?} does not exist"
            )));
        }
    }
    let effective_placeholders: Vec<Object> = master
        .as_deref()
        .map(|master_id| {
            let mut out: Vec<Object> = Vec::new();
            for m in s.course.slide_masters_with(Some(master_id), false) {
                for object in m.objects.iter().filter(|o| o.is_placeholder()) {
                    match out.iter().position(|o| o.id == object.id) {
                        Some(i) => {
                            if let Some(slot) = out.get_mut(i) {
                                *slot = object.clone();
                            }
                        }
                        None => out.push(object.clone()),
                    }
                }
            }
            out
        })
        .unwrap_or_default();
    let followed: Vec<(String, Followed)> = slides
        .iter()
        .filter_map(|id| {
            let slide = s.course.play_slide(id)?;
            Some((id.clone(), Followed::on(&s.course, slide)))
        })
        .collect();
    let banks = s
        .course
        .banks
        .iter_mut()
        .flat_map(|bank| bank.slides.iter_mut());
    for slide in s
        .course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .chain(banks)
    {
        if slides.iter().any(|id| id == &slide.id) {
            if master.is_none() {
                slide.hide_master_graphics = false;
                for obj in &mut slide.objects {
                    obj.place = None;
                }
            } else {
                for obj in &mut slide.objects {
                    if obj.place.as_deref().is_some_and(|p| {
                        p.is_empty()
                            || !effective_placeholders.iter().any(|ph| {
                                ph.id == p
                                    && ph.placeholder.is_some_and(|k| k.matches_kind(&obj.kind))
                            })
                    }) {
                        obj.place = None;
                    }
                }
            }
            slide
                .hidden_placeholders
                .retain(|id| effective_placeholders.iter().any(|ph| ph.id == *id));
            slide.master = master.clone();
            if master.is_some() && !slide.hide_master_graphics {
                let fillers: Vec<(String, usize)> = effective_placeholders
                    .iter()
                    .enumerate()
                    .filter_map(|(i, ph)| {
                        let filler = slide.place_filler(&ph.id, ph.placeholder?)?;
                        Some((filler.id.clone(), i))
                    })
                    .collect();
                for obj in &mut slide.objects {
                    if let Some(ph) = fillers
                        .iter()
                        .find(|(id, _)| *id == obj.id)
                        .and_then(|(_, i)| effective_placeholders.get(*i))
                    {
                        reset_object_to_master(obj, ph);
                    }
                }
            }
        }
    }
    super::text_levels_follow::after_new_master(&mut s.course, &followed)?;
    for id in slides {
        apply_layout_to_question(&mut s.course, &id, false, false);
        let lost_title = s.course.play_slide(&id).is_some_and(|slide| {
            slide.title_from_slide == Some(true) && !s.course.slide_has_title_source(slide)
        });
        if lost_title && let Some(slide) = s.course.play_slide_mut(&id) {
            slide.title_from_slide = None;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Propagate master/layout placeholder edits (geometry and formatting) to existing
/// play slides whose filled placeholder still matches the previous master value,
/// preserving each slide's own content and explicit per-field overrides.
pub(crate) fn propagate_master_placeholder_edits(before: &Course, after: &mut Course) {
    if before.masters == after.masters {
        return;
    }
    let mut changed: Vec<(String, Object, Object)> = Vec::new();
    for after_m in &after.masters {
        let Some(before_m) = before.masters.iter().find(|m| m.id == after_m.id) else {
            continue;
        };
        if before_m.objects == after_m.objects {
            continue;
        }
        for after_ph in after_m.objects.iter().filter(|o| o.is_placeholder()) {
            let Some(before_ph) = before_m
                .objects
                .iter()
                .find(|o| o.is_placeholder() && o.id == after_ph.id)
            else {
                continue;
            };
            if before_ph != after_ph {
                changed.push((after_m.id.clone(), before_ph.clone(), after_ph.clone()));
            }
        }
    }
    if changed.is_empty() {
        return;
    }

    let slide_updates: std::collections::HashMap<String, Vec<usize>> = after
        .scenes
        .iter()
        .flat_map(|scene| scene.slides.iter())
        .chain(after.banks.iter().flat_map(|bank| bank.slides.iter()))
        .chain(after.templates.iter())
        .filter_map(|slide| {
            let masters = after.slide_masters(slide);
            if masters.is_empty() {
                return None;
            }
            let indices: Vec<usize> = changed
                .iter()
                .enumerate()
                .filter_map(|(idx, (master_id, _, after_ph))| {
                    let active_master_id = masters
                        .iter()
                        .rev()
                        .find(|m| {
                            m.objects
                                .iter()
                                .any(|o| o.is_placeholder() && o.id == after_ph.id)
                        })
                        .map(|m| m.id.as_str());
                    (active_master_id == Some(master_id.as_str())).then_some(idx)
                })
                .collect();
            (!indices.is_empty()).then(|| (slide.id.clone(), indices))
        })
        .collect();

    if slide_updates.is_empty() {
        return;
    }

    for id in slide_updates.keys() {
        let Some(mut copy) = after
            .play_slide(id)
            .or_else(|| after.templates.iter().find(|t| t.id == *id))
            .filter(|s| {
                s.question.as_ref().is_some_and(|q| {
                    q.layout_prompt_frame.is_some()
                        || q.answers_frame.is_some()
                        || q.prompt_style.is_some()
                        || q.answer_style.is_some()
                })
            })
            .cloned()
        else {
            continue;
        };
        let ph_color = |obj: &Object| match &obj.kind {
            ObjectKind::Text { style, .. } => Some(style.color.clone()),
            _ => None,
        };
        let before_slide = before
            .play_slide(id)
            .or_else(|| before.templates.iter().find(|t| t.id == *id));
        let before_title_color = before_slide
            .and_then(|s| before.slide_title_placeholder(s))
            .and_then(ph_color);
        let before_body_color = before_slide
            .and_then(|s| before.slide_body_placeholder(s))
            .and_then(ph_color);
        after.fit_question_to_layout(&mut copy, false);
        let target_question = if let Some(s) = after.play_slide_mut(id) {
            s.question.as_mut()
        } else {
            after
                .templates
                .iter_mut()
                .find(|t| t.id == *id)
                .and_then(|s| s.question.as_mut())
        };
        if let Some(mut updated) = copy.question
            && let Some(q) = target_question
        {
            if q.layout_prompt_frame.is_some() {
                q.layout_prompt_frame = updated.layout_prompt_frame;
            }
            if q.answers_frame.is_some() {
                q.answers_frame = updated.answers_frame;
            }
            if let Some(existing) = q.prompt_style.as_ref() {
                if let Some(next) = updated.prompt_style.as_mut()
                    && before_title_color
                        .as_ref()
                        .is_some_and(|was| *was != existing.color)
                {
                    next.color = existing.color.clone();
                }
                q.prompt_style = updated.prompt_style;
            }
            if let Some(existing) = q.answer_style.as_ref() {
                if let Some(next) = updated.answer_style.as_mut()
                    && before_body_color
                        .as_ref()
                        .is_some_and(|was| *was != existing.color)
                {
                    next.color = existing.color.clone();
                }
                q.answer_style = updated.answer_style;
            }
        }
    }
    // With text by list level a part of a text that has the size of its box has it by its own
    // level, so it does not go with the box.
    let leveled: Vec<String> = after
        .masters
        .iter()
        .filter(|master| !after.text_levels(master).is_empty())
        .map(|master| master.id.clone())
        .collect();
    let banks = after
        .banks
        .iter_mut()
        .flat_map(|bank| bank.slides.iter_mut());
    for slide in after
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .chain(banks)
        .chain(after.templates.iter_mut())
    {
        let keep_runs = slide.master.as_ref().is_some_and(|id| leveled.contains(id));
        let Some(indices) = slide_updates.get(&slide.id) else {
            continue;
        };
        for &idx in indices {
            let Some((_, before_ph, after_ph)) = changed.get(idx) else {
                continue;
            };
            let filler = after_ph
                .placeholder
                .and_then(|pk| slide.place_filler(&after_ph.id, pk))
                .map(|obj| obj.id.clone());
            if let Some(obj) = slide
                .objects
                .iter_mut()
                .find(|obj| Some(&obj.id) == filler.as_ref())
            {
                let runs = match &obj.kind {
                    ObjectKind::Text { runs, .. } if keep_runs => Some(runs.clone()),
                    _ => None,
                };
                sync_filled_placeholder_from_master(obj, before_ph, after_ph);
                if let (Some(kept), ObjectKind::Text { runs, .. }) = (runs, &mut obj.kind) {
                    *runs = kept;
                }
            }
        }
    }
}

pub(super) fn sync_filled_placeholder_from_master(
    obj: &mut Object,
    before: &Object,
    after: &Object,
) {
    let refit = super::design::refit_after_place_edit(obj, before.frame, after.frame);
    sync_shared_from_master(obj, before, after);
    if let Some(frame) = refit {
        obj.set_frame_moving_states(frame);
    }
    match (&mut obj.kind, &before.kind, &after.kind) {
        (
            ObjectKind::Text {
                style,
                runs,
                autofit,
                outline,
                fill,
                text_style,
                point_text,
                ..
            },
            ObjectKind::Text {
                style: b_style,
                autofit: b_autofit,
                outline: b_outline,
                fill: b_fill,
                text_style: b_text_style,
                point_text: b_point_text,
                ..
            },
            ObjectKind::Text {
                style: a_style,
                autofit: a_autofit,
                outline: a_outline,
                fill: a_fill,
                text_style: a_text_style,
                point_text: a_point_text,
                ..
            },
        ) => {
            sync_text_style_from_master(style, b_style, a_style);
            if *autofit == *b_autofit {
                *autofit = *a_autofit;
            }
            if *outline == *b_outline {
                outline.clone_from(a_outline);
            }
            if *fill == *b_fill {
                fill.clone_from(a_fill);
            }
            if *text_style == *b_text_style {
                text_style.clone_from(a_text_style);
            }
            if *point_text == *b_point_text {
                *point_text = *a_point_text;
            }
            sync_text_runs_from_master(runs, b_style, a_style);
        }
        (
            ObjectKind::Image {
                crop,
                outline,
                shape,
                adjust,
                reflection,
                soft_edge,
                effect_3d,
                zoomable,
                frame,
                compression,
                ..
            },
            ObjectKind::Image {
                crop: b_crop,
                outline: b_outline,
                shape: b_shape,
                adjust: b_adjust,
                reflection: b_reflection,
                soft_edge: b_soft_edge,
                effect_3d: b_effect_3d,
                zoomable: b_zoomable,
                frame: b_frame,
                compression: b_compression,
                ..
            },
            ObjectKind::Image {
                crop: a_crop,
                outline: a_outline,
                shape: a_shape,
                adjust: a_adjust,
                reflection: a_reflection,
                soft_edge: a_soft_edge,
                effect_3d: a_effect_3d,
                zoomable: a_zoomable,
                frame: a_frame,
                compression: a_compression,
                ..
            },
        ) => {
            if *crop == *b_crop {
                crop.clone_from(a_crop);
            }
            if *outline == *b_outline {
                outline.clone_from(a_outline);
            }
            if *shape == *b_shape {
                shape.clone_from(a_shape);
            }
            if *adjust == *b_adjust {
                adjust.clone_from(a_adjust);
            }
            if *reflection == *b_reflection {
                reflection.clone_from(a_reflection);
            }
            if *soft_edge == *b_soft_edge {
                soft_edge.clone_from(a_soft_edge);
            }
            if *effect_3d == *b_effect_3d {
                effect_3d.clone_from(a_effect_3d);
            }
            if *zoomable == *b_zoomable {
                *zoomable = *a_zoomable;
            }
            if *frame == *b_frame {
                frame.clone_from(a_frame);
            }
            if *compression == *b_compression {
                *compression = *a_compression;
            }
        }
        _ => {}
    }
}

fn sync_shared_from_master(obj: &mut Object, before: &Object, after: &Object) {
    let mut frame = obj.frame;
    if frame.x == before.frame.x {
        frame.x = after.frame.x;
    }
    if frame.y == before.frame.y {
        frame.y = after.frame.y;
    }
    if frame.w == before.frame.w {
        frame.w = after.frame.w;
    }
    if frame.h == before.frame.h {
        frame.h = after.frame.h;
    }
    obj.set_frame_moving_states(frame);
    if obj.rotation == before.rotation {
        obj.rotation = after.rotation;
    }
    if obj.flip_h == before.flip_h {
        obj.flip_h = after.flip_h;
    }
    if obj.flip_v == before.flip_v {
        obj.flip_v = after.flip_v;
    }
    if obj.opacity == before.opacity {
        obj.opacity = after.opacity;
    }
    if obj.shadow == before.shadow {
        obj.shadow.clone_from(&after.shadow);
    }
    if obj.glow == before.glow {
        obj.glow.clone_from(&after.glow);
    }
    if obj.backdrop == before.backdrop {
        obj.backdrop = after.backdrop;
    }
}

fn sync_text_style_from_master(
    style: &mut coursecraft_course::TextStyle,
    b_style: &coursecraft_course::TextStyle,
    a_style: &coursecraft_course::TextStyle,
) {
    if style.font == b_style.font {
        style.font.clone_from(&a_style.font);
    }
    if style.size == b_style.size {
        style.size = a_style.size;
    }
    if style.color == b_style.color {
        style.color.clone_from(&a_style.color);
    }
    if style.bold == b_style.bold {
        style.bold = a_style.bold;
    }
    if style.weight == b_style.weight {
        style.weight = a_style.weight;
    }
    if style.italic == b_style.italic {
        style.italic = a_style.italic;
    }
    if style.underline == b_style.underline {
        style.underline = a_style.underline;
    }
    if style.strikethrough == b_style.strikethrough {
        style.strikethrough = a_style.strikethrough;
    }
    if style.baseline == b_style.baseline {
        style.baseline = a_style.baseline;
    }
    if style.letter_spacing == b_style.letter_spacing {
        style.letter_spacing = a_style.letter_spacing;
    }
    if style.align == b_style.align {
        style.align = a_style.align;
    }
    if style.valign == b_style.valign {
        style.valign = a_style.valign;
    }
    if style.wrap == b_style.wrap {
        style.wrap = a_style.wrap;
    }
    if style.insets == b_style.insets {
        style.insets = a_style.insets;
    }
    if style.direction == b_style.direction {
        style.direction = a_style.direction;
    }
}

fn sync_text_runs_from_master(
    runs: &mut [coursecraft_course::TextRun],
    b_style: &coursecraft_course::TextStyle,
    a_style: &coursecraft_course::TextStyle,
) {
    for run in runs.iter_mut() {
        if a_style.font != b_style.font && run.font.as_deref() == Some(b_style.font.as_str()) {
            run.font = Some(a_style.font.clone());
        }
        if a_style.size != b_style.size && run.size == Some(b_style.size) {
            run.size = Some(a_style.size);
        }
        if a_style.color != b_style.color && run.color.as_ref() == Some(&b_style.color) {
            run.color = Some(a_style.color.clone());
        }
        if a_style.bold != b_style.bold && run.bold == Some(b_style.bold) {
            run.bold = Some(a_style.bold);
        }
        if a_style.weight != b_style.weight
            && let Some(old_w) = b_style.weight
            && run.weight == Some(old_w)
        {
            run.weight = a_style.weight;
        }
        if a_style.italic != b_style.italic && run.italic == Some(b_style.italic) {
            run.italic = Some(a_style.italic);
        }
        if a_style.underline != b_style.underline && run.underline == Some(b_style.underline) {
            run.underline = Some(a_style.underline);
        }
        if a_style.strikethrough != b_style.strikethrough
            && run.strikethrough == Some(b_style.strikethrough)
        {
            run.strikethrough = Some(a_style.strikethrough);
        }
        if a_style.baseline != b_style.baseline && run.baseline == Some(b_style.baseline) {
            run.baseline = Some(a_style.baseline);
        }
        if a_style.letter_spacing != b_style.letter_spacing
            && run.letter_spacing == Some(b_style.letter_spacing)
        {
            run.letter_spacing = Some(a_style.letter_spacing);
        }
    }
}

/// Restore one base-layer slide object from the master object sharing its id.
///
/// Content stays the slide object's own (text, labels, sources, choices, table
/// cells, path points and the like); only geometry (frame, rotation, flips)
/// and appearance (opacity, shadow, glow, and the formatting fields handled
/// below) come from the master. Returns `false` when the kinds differ and
/// the slide object is not a valid fill of a master placeholder, so a
/// slide object that merely reuses a master id is left alone.
fn reset_object_to_master(object: &mut Object, master: &Object) -> bool {
    // A filled content placeholder may hold the other kind (a picture on a
    // text-shaped master placeholder, or text on a picture one): it is
    // still this object, so its shared geometry and appearance reset too.
    let same_kind = std::mem::discriminant(&object.kind) == std::mem::discriminant(&master.kind);
    let fills_placeholder = master
        .placeholder
        .is_some_and(|pk| pk.matches_kind(&object.kind));
    if !same_kind && !fills_placeholder {
        return false;
    }
    object.set_frame_moving_states(master.frame);
    object.rotation = master.rotation;
    object.flip_h = master.flip_h;
    object.flip_v = master.flip_v;
    object.opacity = master.opacity;
    object.shadow.clone_from(&master.shadow);
    object.glow.clone_from(&master.glow);
    object.backdrop = master.backdrop;
    match (&mut object.kind, &master.kind) {
        (
            ObjectKind::Text {
                text,
                runs,
                style,
                autofit,
                outline,
                fill,
                text_style,
                point_text,
                ..
            },
            ObjectKind::Text {
                style: m_style,
                autofit: m_autofit,
                outline: m_outline,
                fill: m_fill,
                text_style: m_text_style,
                point_text: m_point,
                ..
            },
        ) => {
            style.clone_from(m_style);
            *autofit = *m_autofit;
            outline.clone_from(m_outline);
            fill.clone_from(m_fill);
            text_style.clone_from(m_text_style);
            *point_text = *m_point;
            // Editor formatting lives in per-run overrides, not `style`:
            // clear them so the master's formatting shows, keeping the
            // text itself and any links.
            if !runs.is_empty() {
                *runs = coursecraft_course::clear_formatting_in_range(runs, text, (0, 0));
            }
        }
        (
            ObjectKind::Shape {
                shape,
                fill,
                fill_style,
                outline,
                adjust,
                reflection,
                soft_edge,
                effect_3d,
                ..
            },
            ObjectKind::Shape {
                shape: m_shape,
                fill: m_fill,
                fill_style: m_fill_style,
                outline: m_outline,
                adjust: m_adjust,
                reflection: m_reflection,
                soft_edge: m_soft_edge,
                effect_3d: m_effect_3d,
                ..
            },
        ) => {
            *shape = *m_shape;
            fill.clone_from(m_fill);
            fill_style.clone_from(m_fill_style);
            outline.clone_from(m_outline);
            adjust.clone_from(m_adjust);
            reflection.clone_from(m_reflection);
            *soft_edge = *m_soft_edge;
            effect_3d.clone_from(m_effect_3d);
        }
        (
            ObjectKind::Button {
                fill,
                fill_style,
                style,
                icon,
                outline,
                reflection,
                soft_edge,
                effect_3d,
                ..
            },
            ObjectKind::Button {
                fill: m_fill,
                fill_style: m_fill_style,
                style: m_style,
                icon: m_icon,
                outline: m_outline,
                reflection: m_reflection,
                soft_edge: m_soft_edge,
                effect_3d: m_effect_3d,
                ..
            },
        ) => {
            fill.clone_from(m_fill);
            fill_style.clone_from(m_fill_style);
            style.clone_from(m_style);
            icon.clone_from(m_icon);
            outline.clone_from(m_outline);
            reflection.clone_from(m_reflection);
            *soft_edge = *m_soft_edge;
            effect_3d.clone_from(m_effect_3d);
        }
        (
            ObjectKind::Image {
                crop,
                outline,
                shape,
                adjust,
                reflection,
                soft_edge,
                effect_3d,
                zoomable,
                frame,
                compression,
                ..
            },
            ObjectKind::Image {
                crop: m_crop,
                outline: m_outline,
                shape: m_shape,
                adjust: m_adjust,
                reflection: m_reflection,
                soft_edge: m_soft_edge,
                effect_3d: m_effect_3d,
                zoomable: m_zoomable,
                frame: m_frame,
                compression: m_compression,
                ..
            },
        ) => {
            crop.clone_from(m_crop);
            outline.clone_from(m_outline);
            shape.clone_from(m_shape);
            adjust.clone_from(m_adjust);
            reflection.clone_from(m_reflection);
            soft_edge.clone_from(m_soft_edge);
            effect_3d.clone_from(m_effect_3d);
            *zoomable = *m_zoomable;
            frame.clone_from(m_frame);
            *compression = *m_compression;
        }
        (
            ObjectKind::Icon {
                fill,
                outline,
                background,
                ..
            },
            ObjectKind::Icon {
                fill: m_fill,
                outline: m_outline,
                background: m_background,
                ..
            },
        ) => {
            // `name`, `style`, `path` and `even_odd` are one coupled glyph
            // tuple (the winding rule belongs to the slide icon's own
            // path); only pure appearance formatting resets.
            fill.clone_from(m_fill);
            outline.clone_from(m_outline);
            background.clone_from(m_background);
        }
        (
            ObjectKind::Marker {
                icon,
                color,
                label_width,
                label_side,
                ..
            },
            ObjectKind::Marker {
                icon: m_icon,
                color: m_color,
                label_width: m_label_width,
                label_side: m_label_side,
                ..
            },
        ) => {
            *icon = *m_icon;
            color.clone_from(m_color);
            *label_width = *m_label_width;
            *label_side = *m_label_side;
        }
        (
            ObjectKind::Timer { format, style, .. },
            ObjectKind::Timer {
                format: m_format,
                style: m_style,
                ..
            },
        ) => {
            *format = *m_format;
            style.clone_from(m_style);
        }
        (
            ObjectKind::ProgressMeter {
                style, show_value, ..
            },
            ObjectKind::ProgressMeter {
                style: m_style,
                show_value: m_show,
                ..
            },
        ) => {
            *style = *m_style;
            *show_value = *m_show;
        }
        (
            ObjectKind::Table {
                borders,
                header_row,
                plain_header,
                total_row,
                first_column,
                last_column,
                banded_rows,
                banded_columns,
                style,
                ..
            },
            ObjectKind::Table {
                borders: m_borders,
                header_row: m_header,
                plain_header: m_plain,
                total_row: m_total,
                first_column: m_first_col,
                last_column: m_last_col,
                banded_rows: m_banded,
                banded_columns: m_banded_cols,
                style: m_style,
                ..
            },
        ) => {
            borders.clone_from(m_borders);
            *header_row = *m_header;
            *plain_header = *m_plain;
            *total_row = *m_total;
            *first_column = *m_first_col;
            *last_column = *m_last_col;
            *banded_rows = *m_banded;
            *banded_columns = *m_banded_cols;
            style.clone_from(m_style);
        }
        (ObjectKind::Path { path }, ObjectKind::Path { path: m }) => {
            path.style.clone_from(&m.style);
            path.closed = m.closed;
            path.fill.clone_from(&m.fill);
            path.fill_style.clone_from(&m.fill_style);
            path.outline.clone_from(&m.outline);
            path.start_end = m.start_end;
            path.end_end = m.end_end;
        }
        // Charts cannot be placed on slide masters (enforced by chart commands and validation).
        _ => {}
    }
    true
}

/// Reset a slide to its master: the slide-level background override is
/// cleared, hidden master graphics are unhidden again, and each base-layer
/// object sharing an id with a master object gets the master's frame and
/// formatting back while keeping its own content.
///
/// Master objects are drawn under the slide, not copied onto it, so the
/// only slide objects that can be "from the master" are id matches: the
/// same kind, or a filled placeholder of the matching kind. Objects on
/// slide layers, timing, states, triggers and everything else on the
/// slide are untouched. One undo step; a slide with no master (or a
/// missing one) is an error.
pub(super) fn slide_reset_to_master(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.reset_to_master";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let master_id = {
        let slide = s
            .course
            .play_slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        slide
            .master
            .clone()
            .ok_or_else(|| EngineError::Invalid(format!("slide {sid:?} has no master")))?
    };
    if s.course.master(&master_id).is_none() {
        return Err(EngineError::NotFound(format!(
            "master {master_id:?} does not exist"
        )));
    }
    // Layout first, then its parent master unless the layout hides master graphics (the
    // slide's own hide flag is cleared below, so only the layout's counts).
    let chain: Vec<Slide> = s
        .course
        .slide_masters_with(Some(&master_id), false)
        .into_iter()
        .rev()
        .cloned()
        .collect();
    let slide_size = s.course.slide_size;
    let slide = slide_mut(s, &sid)?;
    slide.background = None;
    slide.background_fill = None;
    slide.background_layers.clear();
    // Reset means "back to the layout": master graphics show again.
    // (`keep_valid` re-runs the master media cue check for this slide, so
    // unhiding past a cue limit is refused like any other invalid edit.)
    slide.hide_master_graphics = false;
    slide.hidden_placeholders.clear();
    let mut reset = 0usize;
    // Which object fills each placeholder, and which placeholder ids are taken by another.
    let mut fillers: BTreeMap<String, String> = BTreeMap::new();
    let mut claimed: BTreeSet<String> = BTreeSet::new();
    for ph in chain.iter().flat_map(|m| m.objects.iter()) {
        if let Some(filler) = ph.placeholder.and_then(|pk| slide.place_filler(&ph.id, pk)) {
            fillers
                .entry(filler.id.clone())
                .or_insert_with(|| ph.id.clone());
            claimed.insert(ph.id.clone());
        }
    }
    for object in &mut slide.objects {
        let source = match fillers.get(&object.id) {
            Some(place) => Some(place.as_str()),
            None => (object.place.is_none() && !claimed.contains(&object.id))
                .then_some(object.id.as_str()),
        };
        let Some(master_object) = source.and_then(|source| {
            chain
                .iter()
                .find_map(|m| m.objects.iter().find(|m| m.id == source))
        }) else {
            continue;
        };
        let before = object.clone();
        if reset_object_to_master(object, master_object) {
            super::design::keep_proportions_after_reset(object, &before, slide_size);
            reset = reset.saturating_add(1);
        }
    }
    if let Some(slide) = s.course.play_slide(&sid) {
        let after = Followed::on(&s.course, slide);
        super::text_levels_follow::after_reset(slide_mut(s, &sid)?, None, &after)?;
    }
    apply_layout_to_question(&mut s.course, &sid, true, false);
    keep_valid(s, was_valid)?;
    Ok(json!({ "master": master_id, "reset": reset }))
}

// ---------------------------------------------------------------- banks and draws

fn bank_mut<'a>(s: &'a mut Session, id: &str) -> Result<&'a mut QuestionBank> {
    s.course
        .banks
        .iter_mut()
        .find(|bank| bank.id == id)
        .ok_or_else(|| EngineError::NotFound(format!("bank {id:?} does not exist")))
}

/// Total number of questions drawn from `bank_id` across all scene slides.
fn draw_total_for(s: &Session, bank_id: &str) -> usize {
    s.course
        .slides()
        .filter_map(|slide| slide.draw.as_ref())
        .filter(|draw| draw.bank == bank_id)
        .map(|draw| draw.count as usize)
        .sum()
}

pub(super) fn bank_create(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "bank.create";
    let was_valid = s.is_playable();
    let id = fresh_id("bank", s.course.banks.iter().map(|bank| bank.id.as_str()));
    let title = text(
        C,
        opt(C, p, "title")?
            .unwrap_or_else(|| format!("Question Bank {}", s.course.banks.len() + 1)),
        "title",
    )?;
    if title.trim().is_empty() {
        return Err(bad(C, "title is empty"));
    }
    s.course.banks.push(QuestionBank {
        id: id.clone(),
        title,
        slides: Vec::new(),
    });
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn bank_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "bank.update";
    let was_valid = s.is_playable();
    let bank_id: String = req(C, p, "bank")?;
    let title: Option<String> = opt(C, p, "title")?;
    let bank = bank_mut(s, &bank_id)?;
    if let Some(t) = title {
        let t = text(C, t, "title")?;
        if t.trim().is_empty() {
            return Err(bad(C, "title is empty"));
        }
        bank.title = t;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn bank_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "bank.delete";
    let was_valid = s.is_playable();
    let bank_id: String = req(C, p, "bank")?;
    let pos = s
        .course
        .banks
        .iter()
        .position(|bank| bank.id == bank_id)
        .ok_or_else(|| EngineError::NotFound(format!("bank {bank_id:?} does not exist")))?;
    if s.course
        .slides()
        .any(|slide| slide.draw.as_ref().is_some_and(|draw| draw.bank == bank_id))
    {
        return Err(EngineError::Invalid(format!(
            "bank {bank_id:?} is drawn from; remove those draws first"
        )));
    }
    let removed = s.course.banks.remove(pos);
    // Its slides took their ids from the same pool as every slide: never hand them out again.
    for slide in &removed.slides {
        s.course.retire_id(&slide.id);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn next_fresh_id(prefix: &str, taken: &mut BTreeSet<String>, next: &mut u64) -> String {
    loop {
        let id = format!("{prefix}{}", *next);
        *next = next.saturating_add(1);
        if taken.insert(id.clone()) {
            return id;
        }
    }
}

/// A question slide as `question.insert` builds it, ready to put in a bank.
/// `customise` edits the question before the feedback layers are laid out.
fn new_bank_slide(
    course: &Course,
    kind: QuestionKind,
    title: String,
    customise: &dyn Fn(&mut Question),
) -> Result<Slide> {
    let id = fresh_id("slide", course.taken_slide_ids());
    new_bank_slide_with_id(course, id, kind, title, customise)
}

/// A new question slide for a bank, its feedback layers taken from the course's feedback
/// layouts when it has them.
pub(super) fn new_bank_slide_with_id(
    course: &Course,
    id: String,
    kind: QuestionKind,
    title: String,
    customise: &dyn Fn(&mut Question),
) -> Result<Slide> {
    let defaults = course.question_defaults;
    let mut slide = coursecraft_course::scaffold::question_slide(
        &course.theme,
        course.slide_size,
        id,
        kind,
        title,
        &|question| {
            defaults.apply(question);
            customise(question);
        },
    )
    .map_err(EngineError::Invalid)?;
    super::feedback_layouts::fill_detached(
        course,
        &mut slide,
        &[
            coursecraft_course::FeedbackKind::Correct,
            coursecraft_course::FeedbackKind::Incorrect,
        ],
    );
    Ok(slide)
}

pub(super) fn bank_add_question(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "bank.add_question";
    let was_valid = s.is_playable();
    let bank_id: String = req(C, p, "bank")?;
    let kind: QuestionKind = opt(C, p, "kind")?.unwrap_or(QuestionKind::MultipleChoice);
    let title = text(
        C,
        opt(C, p, "title")?.unwrap_or_else(|| "Untitled".to_owned()),
        "title",
    )?;
    if title.trim().is_empty() {
        return Err(bad(C, "title is empty"));
    }
    let bank_pos = s
        .course
        .banks
        .iter()
        .position(|bank| bank.id == bank_id)
        .ok_or_else(|| EngineError::NotFound(format!("bank {bank_id:?} does not exist")))?;
    let slide = new_bank_slide(&s.course, kind, title, &|_| {})?;
    let id = slide.id.clone();
    let bank = s
        .course
        .banks
        .get_mut(bank_pos)
        .ok_or_else(|| EngineError::Invalid("bank index out of range".into()))?;
    bank.slides.push(slide);
    drop_submit_the_bar_has(&mut s.course, &bank_id, std::slice::from_ref(&id));
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

/// Take the generated Submit button off the new bank slides `ids` when the player bar already
/// has one wherever the bank is drawn, as a question added to a scene slide does.
pub(super) fn drop_submit_the_bar_has(course: &mut Course, bank: &str, ids: &[String]) {
    let bar_everywhere = course
        .slides()
        .filter(|slide| slide.draw.as_ref().is_some_and(|draw| draw.bank == bank))
        .all(|draw| course.player.for_slide(Some(draw)).submit_available());
    if !bar_everywhere {
        return;
    }
    for id in ids {
        if !course
            .slide(id)
            .is_some_and(|slide| course.bar_submits(slide))
        {
            continue;
        }
        let Some(slide) = course.slide_mut(id) else {
            continue;
        };
        let submits = |t: &Trigger| t.action == Action::SubmitQuestion;
        let buttons: BTreeSet<String> = slide
            .triggers
            .iter()
            .filter(|t| submits(t))
            .filter_map(|t| match &t.when {
                Event::Click { object } => Some(object.clone()),
                _ => None,
            })
            .collect();
        slide.triggers.retain(|t| !submits(t));
        slide.objects.retain(|o| !buttons.contains(&o.id));
    }
}

pub(super) fn bank_move_slide(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "bank.move_slide";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let bank_id: String = req(C, p, "bank")?;
    let index: Option<usize> = opt(C, p, "index")?;
    if s.course.slides().count() <= 1 {
        return Err(EngineError::Invalid(
            "a course needs at least one slide".into(),
        ));
    }
    if s.course.bank(&bank_id).is_none() {
        return Err(EngineError::NotFound(format!(
            "bank {bank_id:?} does not exist"
        )));
    }
    let (scene_idx, slide_idx) = s
        .course
        .scenes
        .iter()
        .enumerate()
        .find_map(|(si, scene)| {
            scene
                .slides
                .iter()
                .position(|slide| slide.id == sid)
                .map(|pi| (si, pi))
        })
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    let slide_ref = s
        .course
        .scenes
        .get(scene_idx)
        .and_then(|sc| sc.slides.get(slide_idx))
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    if slide_ref.question.is_none() {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} has no question; only question slides can move into a bank"
        )));
    }
    if slide_ref.draw.is_some() {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} is a draw slide; it cannot move into a bank"
        )));
    }
    let slide = s
        .course
        .scenes
        .get_mut(scene_idx)
        .map(|sc| sc.slides.remove(slide_idx))
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    clean_after_slides_removed(s, std::slice::from_ref(&sid), None);
    let bank = bank_mut(s, &bank_id)?;
    let at = index.unwrap_or(bank.slides.len()).min(bank.slides.len());
    bank.slides.insert(at, slide);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn bank_remove_slide(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "bank.remove_slide";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let bank_id = s
        .course
        .banks
        .iter()
        .find(|bank| bank.slides.iter().any(|slide| slide.id == sid))
        .map(|bank| bank.id.clone())
        .ok_or_else(|| EngineError::NotFound(format!("bank slide {sid:?} does not exist")))?;
    let bank_size = s.course.bank(&bank_id).map_or(0, |bank| bank.slides.len());
    let remaining = bank_size.saturating_sub(1);
    let drawn = draw_total_for(s, &bank_id);
    if drawn > remaining {
        return Err(EngineError::Invalid(format!(
            "removing bank slide {sid:?} would leave draws asking for {drawn} questions from a bank of {remaining}"
        )));
    }
    let bank = bank_mut(s, &bank_id)?;
    bank.slides.retain(|slide| slide.id != sid);
    s.course.drop_quiz_references(|id| id == sid);
    s.course.retire_id(&sid);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn draw_insert(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "draw.insert";
    let was_valid = s.is_playable();
    let bank_id: String = req(C, p, "bank")?;
    let count: u32 = req(C, p, "count")?;
    let scene_id: Option<String> = opt(C, p, "scene")?;
    let index: Option<usize> = opt(C, p, "index")?;
    let bank_title = s
        .course
        .bank(&bank_id)
        .map(|bank| bank.title.clone())
        .ok_or_else(|| EngineError::NotFound(format!("bank {bank_id:?} does not exist")))?;
    if count == 0 {
        return Err(bad(C, "`count` must be at least 1"));
    }
    let id = fresh_id("slide", s.course.taken_slide_ids());
    let slide = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id: id.clone(),
        uid: String::new(),
        title: bank_title,
        duration_ms: 5000,
        background: None,
        background_fill: None,
        background_layers: Vec::new(),
        objects: Vec::new(),
        layers: Vec::new(),
        groups: Vec::new(),
        triggers: Vec::new(),
        cue_points: Vec::new(),
        transition: None,
        question: None,
        draw: Some(BankDraw {
            bank: bank_id.clone(),
            count,
            always: opt(C, p, "always")?.unwrap_or_default(),
            never: opt(C, p, "never")?.unwrap_or_default(),
        }),
        notes: String::new(),
        master: None,
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    };
    let scene_pos = match &scene_id {
        Some(scene) => s
            .course
            .scenes
            .iter()
            .position(|x| x.id == *scene)
            .ok_or_else(|| EngineError::NotFound(format!("scene {scene:?} does not exist")))?,
        None => s
            .course
            .scenes
            .len()
            .checked_sub(1)
            .ok_or_else(|| EngineError::Invalid("course has no scenes".into()))?,
    };
    let scene = s
        .course
        .scenes
        .get_mut(scene_pos)
        .ok_or_else(|| EngineError::Invalid("scene index out of range".into()))?;
    let at = index.unwrap_or(scene.slides.len()).min(scene.slides.len());
    scene.slides.insert(at, slide);
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn draw_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "draw.update";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let bank_id: Option<String> = opt(C, p, "bank")?;
    let count: Option<u32> = opt(C, p, "count")?;
    let always: Option<Vec<String>> = opt(C, p, "always")?;
    let never: Option<Vec<String>> = opt(C, p, "never")?;
    if let Some(bank) = &bank_id
        && s.course.bank(bank).is_none()
    {
        return Err(EngineError::NotFound(format!(
            "bank {bank:?} does not exist"
        )));
    }
    if let Some(count) = count
        && count == 0
    {
        return Err(bad(C, "`count` must be at least 1"));
    }
    let slide = slide_mut(s, &sid)?;
    let draw = slide
        .draw
        .as_mut()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} is not a draw slide")))?;
    if let Some(bank) = bank_id
        && bank != draw.bank
    {
        // The lists name questions of the bank the draw leaves.
        draw.bank = bank;
        draw.always.clear();
        draw.never.clear();
    }
    if let Some(count) = count {
        draw.count = count;
    }
    if let Some(always) = always {
        draw.always = always;
    }
    if let Some(never) = never {
        draw.never = never;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

// ---------------------------------------------------------------- layouts

const LAYOUT_MARGIN: f32 = 40.0;

fn layout_rect(x: f32, y: f32, w: f32, h: f32, size: Size) -> Rect {
    let slide_w = size.w.max(1) as f32;
    let slide_h = size.h.max(1) as f32;
    let x = if x.is_finite() {
        x.clamp(0.0, (slide_w - 1.0).max(0.0))
    } else {
        0.0
    };
    let y = if y.is_finite() {
        y.clamp(0.0, (slide_h - 1.0).max(0.0))
    } else {
        0.0
    };
    let w = if w.is_finite() { w } else { 1.0 };
    let h = if h.is_finite() { h } else { 1.0 };
    Rect {
        x,
        y,
        w: w.max(1.0).min((slide_w - x).max(1.0)),
        h: h.max(1.0).min((slide_h - y).max(1.0)),
    }
}

fn layout_text(
    id: String,
    name: &str,
    text: String,
    size: f32,
    frame: Rect,
    theme: &Theme,
    heading: bool,
) -> Object {
    Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id,
        name: name.to_owned(),
        kind: ObjectKind::Text {
            fill: None,
            text,
            style: coursecraft_course::TextStyle {
                font: if heading {
                    theme.heading_font_or_body().to_owned()
                } else {
                    theme.font.clone()
                },
                weight: if heading {
                    theme.heading_font_weight
                } else {
                    theme.font_weight
                },
                size,
                color: theme.text.clone(),
                ..coursecraft_course::TextStyle::default()
            },
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        },
        frame,
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    }
}

/// What a layout placeholder is for. The layout chooses frames; this says which
/// placeholder the importer fills with an outline slide's title and body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutRole {
    Title,
    Content,
    /// Decorative or media placeholder, never filled with text.
    Media,
}

/// One placeholder of a starting layout: an object id prefix, the object name,
/// the role, and the frame.
struct Placeholder {
    prefix: &'static str,
    name: &'static str,
    role: LayoutRole,
    frame: Rect,
}

/// The full list of layout names `slide.add_from_layout` accepts.
const LAYOUTS: [&str; 6] = [
    "blank",
    "title",
    "title_content",
    "two_columns",
    "picture_text",
    "question",
];

/// Placeholders of a starting layout, all inside the slide.
fn layout_placeholders(layout: &str, size: Size) -> Vec<Placeholder> {
    let slide_w = size.w.max(1) as f32;
    let slide_h = size.h.max(1) as f32;
    let left = LAYOUT_MARGIN.min(slide_w * 0.4);
    let top = LAYOUT_MARGIN.min(slide_h * 0.4);
    let inner_w = (slide_w - left * 2.0).max(1.0);
    let inner_h = (slide_h - top * 2.0).max(1.0);
    let gap = (inner_h * 0.04).clamp(8.0, 24.0).min(inner_h * 0.25);
    let title_h = (inner_h * 0.22).clamp(24.0, 90.0).min(inner_h);
    let body_y = top + title_h + gap;
    let body_h = (top + inner_h - body_y).max(1.0);
    let title = |y: f32| Placeholder {
        prefix: "text",
        name: "Title",
        role: LayoutRole::Title,
        frame: layout_rect(left, y, inner_w, title_h, size),
    };
    let content = |x: f32, w: f32, name: &'static str| Placeholder {
        prefix: "text",
        name,
        role: LayoutRole::Content,
        frame: layout_rect(x, body_y, w, body_h, size),
    };

    match layout {
        "title" => {
            let title_y = top + (inner_h - title_h).max(0.0) * 0.5;
            vec![title(title_y)]
        }
        "title_content" => vec![title(top), content(left, inner_w, "Text")],
        "two_columns" => {
            let col_gap = (inner_w * 0.04).clamp(8.0, 32.0).min(inner_w * 0.2);
            let col_w = ((inner_w - col_gap) * 0.5).max(1.0);
            vec![
                title(top),
                content(left, col_w, "Text"),
                content(left + col_w + col_gap, col_w, "Text 2"),
            ]
        }
        "picture_text" => {
            let col_gap = (inner_w * 0.04).clamp(8.0, 32.0).min(inner_w * 0.2);
            let image_w = ((inner_w - col_gap) * 0.45).max(1.0);
            let text_w = (inner_w - image_w - col_gap).max(1.0);
            vec![
                title(top),
                Placeholder {
                    prefix: "image",
                    name: "Picture",
                    role: LayoutRole::Media,
                    frame: layout_rect(left, body_y, image_w, body_h, size),
                },
                content(left + image_w + col_gap, text_w, "Text"),
            ]
        }
        _ => Vec::new(),
    }
}

/// Font size a layout placeholder starts with, by role.
fn layout_font_size(role: LayoutRole, frame: Rect) -> f32 {
    match role {
        LayoutRole::Title => 40.0_f32.min(frame.h.max(8.0)),
        _ => 20.0_f32,
    }
}

/// Objects for one of the six starting layouts, all inside the slide.
fn layout_objects(layout: &str, slide: &Slide, size: Size, theme: &Theme) -> Vec<Object> {
    let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
    let mut next = |prefix: &str| {
        let id = fresh_id_in(prefix, &taken);
        taken.insert(id.clone());
        id
    };
    layout_placeholders(layout, size)
        .into_iter()
        .map(|p| match p.role {
            LayoutRole::Media => Object {
                former_group: None,
                place: None,
                phone: None,
                button_set: None,
                id: next(p.prefix),
                name: p.name.to_owned(),
                kind: ObjectKind::Image {
                    zoomable: false,
                    adjust: None,
                    reflection: None,
                    soft_edge: None,
                    effect_3d: None,
                    frame: None,
                    src: "placeholder.png".to_owned(),
                    alt: "Choose an image".to_owned(),
                    crop: None,
                    outline: None,
                    shape: None,
                    compression: None,
                },
                frame: p.frame,
                timing: Timing::default(),
                states: Vec::new(),
                initial_state: "normal".into(),
                state_transition_ms: 0,
                entrance: None,
                exit: None,
                motion_paths: Vec::new(),
                emphasis: Vec::new(),
                focus_order: None,
                decorative: false,
                description: None,
                group: None,
                panel: None,
                rotation: 0.0,
                flip_h: false,
                flip_v: false,
                opacity: 1.0,
                shadow: None,
                backdrop: None,
                glow: None,
                drag: None,
                locked: false,
                editor_hidden: false,
                placeholder: None,
                stretch: false,
            },
            role => layout_text(
                next(p.prefix),
                p.name,
                // Empty until the author writes: a prompt here would show to the learner.
                String::new(),
                layout_font_size(role, p.frame),
                p.frame,
                theme,
                role == LayoutRole::Title,
            ),
        })
        .collect()
}

pub(super) fn slide_add_from_layout(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.add_from_layout";
    let was_valid = s.is_playable();
    let layout: String = req(C, p, "layout")?;
    if !LAYOUTS.contains(&layout.as_str()) {
        return Err(bad(
            C,
            "`layout` must be blank, title, title_content, two_columns, picture_text or question",
        ));
    }
    let after: Option<String> = opt(C, p, "after")?;
    let scene: Option<String> = opt(C, p, "scene")?;
    let master: Option<String> = opt(C, p, "master")?;
    if let Some(ref master) = master
        && s.course.master(master).is_none()
    {
        return Err(EngineError::NotFound(format!(
            "master {master:?} does not exist"
        )));
    }
    let title = format!("Slide {}", s.course.slides().count().saturating_add(1));
    let mut params = json!({ "title": title });
    if let Some(ref after) = after {
        params["after"] = json!(after);
    }
    if let Some(ref scene) = scene {
        params["scene"] = json!(scene);
    }
    let added = slide_add(s, &params)?;
    let id = added
        .get("id")
        .and_then(Json::as_str)
        .ok_or_else(|| EngineError::Invalid("new slide has no id".into()))?
        .to_owned();
    let theme = s.course.theme.clone();
    let size = s.course.slide_size;
    let new_id = {
        let slide = s
            .course
            .slide_mut(&id)
            .ok_or_else(|| EngineError::Invalid("new slide is missing".into()))?;
        if let Some(ref master) = master {
            slide.master = Some(master.clone());
        }
        let objects = layout_objects(&layout, slide, size, &theme);
        slide.objects.extend(objects);
        id.clone()
    };
    if layout == "question" {
        question_insert(s, &json!({ "slide": new_id, "kind": "multiple_choice" }))?;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

/// A new slide that uses master or layout `layout`, in one undo step: the master chain's
/// title placeholder (the layout's own first) is filled, so the slide starts with its title
/// text, as clicking the placeholder's hint would. `after`/`scene` place it like `slide.add`.
pub(super) fn slide_add_with_layout(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.add_with_layout";
    let was_valid = s.is_playable();
    let mut layout: String = req(C, p, "layout")?;
    if let Some(design) = builtin_designs::requested(C, &layout)? {
        // The new slide follows `after`'s master family, as `slide.add` does.
        let anchor = opt::<String>(C, p, "after")?
            .and_then(|after| s.course.play_slide(&after).and_then(|sl| sl.master.clone()));
        layout = builtin_designs::ensure(&mut s.course, design, anchor.as_deref());
    }
    if s.course.master(&layout).is_none() {
        return Err(EngineError::NotFound(format!(
            "master {layout:?} does not exist"
        )));
    }
    let title = format!("Slide {}", s.course.slides().count().saturating_add(1));
    let mut params = json!({ "title": title });
    for key in ["after", "scene"] {
        if let Some(v) = opt::<String>(C, p, key)? {
            params[key] = json!(v);
        }
    }
    let added = slide_add_with_master(s, &params, Some(&layout))?;
    let id = added
        .get("id")
        .and_then(Json::as_str)
        .ok_or_else(|| EngineError::Invalid("new slide has no id".into()))?
        .to_owned();
    // The placeholders the slide can show: a layout that hides its master's graphics offers
    // only its own, as the canvas does.
    let title_placeholder = s
        .course
        .play_slide(&id)
        .and_then(|slide| {
            s.course
                .slide_placeholders(slide)
                .into_iter()
                .rev()
                .find(|o| o.placeholder == Some(PlaceholderKind::Title) && !o.editor_hidden)
        })
        .map(|o| o.id.clone());
    if let Some(ph) = title_placeholder {
        // A title placeholder that holds no text cannot be filled; it stays a click hint.
        let _ = slide_fill_placeholder(s, &json!({ "slide": id, "placeholder": ph }));
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

// ---------------------------------------------------------------- outline import

/// Turn an outline into slides in one undo step.
///
/// Everything happens here rather than by calling `scene.add` / `slide.add` /
/// `question.insert` so the whole import is a single `Session::execute` call:
/// one undo step, and any failure leaves the course exactly as it was (the
/// session also rolls back, but nothing is per-command undoable here).
pub(super) fn course_import_outline(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.import_outline";
    let was_valid = s.is_playable();
    let outline: CourseOutline = req(C, p, "outline")?;
    let after: Option<String> = opt(C, p, "after")?;
    if let Some(ref after) = after
        && s.course.play_slide(after).is_none()
    {
        return Err(EngineError::NotFound(format!(
            "slide {after:?} does not exist"
        )));
    }
    let problems = outline.check();
    if !problems.is_empty() {
        return Err(EngineError::Invalid(describe_problems(&problems)));
    }
    // A checked outline with no slides is the dialog's empty field: nothing to
    // add, so no undo step rather than an empty one.
    if outline.slides().next().is_none() {
        s.skip_undo = true;
        return Ok(json!({ "scenes": 0, "slides": 0, "first_slide": null, "body_in_notes": 0 }));
    }

    let scene_at = insertion_point(s, after.as_deref())?;
    let theme = s.course.theme.clone();
    let size = s.course.slide_size;
    // New slides take the master of the slide they follow: the last slide of
    // the scene just before the insertion point. With no `after`, that is the
    // course's last slide.
    let anchor_master = s
        .course
        .scenes
        .iter()
        .take(scene_at)
        .rev()
        .find_map(|scene| scene.slides.last())
        .and_then(|slide| slide.master.clone());

    let mut imported_scenes = 0usize;
    let mut imported_slides = 0usize;
    let mut body_in_notes = 0usize;
    let mut first_slide: Option<String> = None;
    let mut taken: BTreeSet<String> = s.course.taken_slide_ids().map(str::to_owned).collect();
    let mut taken_scenes: BTreeSet<String> =
        s.course.taken_scene_ids().map(str::to_owned).collect();
    let mut new_scenes = Vec::with_capacity(outline.scenes.len());
    for scene in &outline.scenes {
        let mut slides = Vec::with_capacity(scene.slides.len());
        for os in &scene.slides {
            let id = fresh_id_in("slide", &taken);
            taken.insert(id.clone());
            if first_slide.is_none() {
                first_slide = Some(id.clone());
            }
            let (slide, moved) =
                outline_slide(os, &id, &s.course, &theme, size, anchor_master.clone());
            slides.push(slide);
            body_in_notes += usize::from(moved);
            imported_slides += 1;
        }
        if slides.is_empty() {
            continue;
        }
        imported_scenes += 1;
        let scene_id = fresh_id_in("scene", &taken_scenes);
        taken_scenes.insert(scene_id.clone());
        new_scenes.push(Scene {
            id: scene_id,
            title: scene.title.clone(),
            start_slide: None,
            slides,
        });
    }
    let pos = scene_at.min(s.course.scenes.len());
    s.course.scenes.splice(pos..pos, new_scenes);
    keep_valid(s, was_valid)?;
    Ok(json!({
        "scenes": imported_scenes,
        "slides": imported_slides,
        "first_slide": first_slide,
        "body_in_notes": body_in_notes,
    }))
}

/// One sentence listing the first few outline problems, then a count of the
/// rest. Outline problems carry no line numbers once parsed from JSON, so the
/// slide's own title says where to look.
fn describe_problems(problems: &[OutlineProblem]) -> String {
    const SHOWN: usize = 5;
    let mut message = match problems.len() {
        1 => "The outline has a problem: ".to_owned(),
        n => format!("The outline has {n} problems: "),
    };
    let shown: Vec<String> = problems
        .iter()
        .take(SHOWN)
        .map(|p| p.message.clone())
        .collect();
    message.push_str(&shown.join("; "));
    if problems.len() > SHOWN {
        message.push_str(&format!("; and {} more", problems.len() - SHOWN));
    }
    message
}

/// Where the import goes: the scene index the new scenes start at.
///
/// With `after`, the new scenes follow the scene that contains that slide, so
/// the imported slides stay together under their outline scene headings. With
/// no `after`, they follow every existing scene.
fn insertion_point(s: &Session, after: Option<&str>) -> Result<usize> {
    if let Some(after) = after {
        for (si, scene) in s.course.scenes.iter().enumerate() {
            if scene.slides.iter().any(|sl| sl.id == after) {
                return Ok(si + 1);
            }
        }
        return Err(EngineError::NotFound(format!(
            "slide {after:?} does not exist"
        )));
    }
    Ok(s.course.scenes.len())
}

/// The layout for an imported slide with a body or a question: the master `anchor` when it has
/// a title above one large box, else the first layout of its family that does, else `anchor`.
fn outline_master(course: &Course, anchor: Option<String>) -> Option<String> {
    let anchor = anchor?;
    let fits = |id: &str| {
        let slide = blank_master(String::new(), String::new(), Some(id.to_owned()));
        let (titles, others): (Vec<&Object>, Vec<&Object>) = course
            .slide_placeholders(&slide)
            .into_iter()
            .filter(|o| !o.editor_hidden)
            .partition(|o| o.placeholder == Some(PlaceholderKind::Title));
        match (titles.last(), others.as_slice()) {
            (Some(title), [body]) => {
                matches!(body.kind, ObjectKind::Text { .. })
                    && title.frame.y + title.frame.h <= body.frame.y
                    && body.frame.h >= course.slide_size.h as f32 * 0.4
            }
            _ => false,
        }
    };
    if fits(&anchor) {
        return Some(anchor);
    }
    builtin_designs::top_master(course, Some(&anchor))
        .and_then(|top| {
            course
                .layouts_of(&top)
                .find(|layout| fits(&layout.id))
                .map(|layout| layout.id.clone())
        })
        .or(Some(anchor))
}

/// Put `lines` in a text object: several lines are a bulleted list.
fn set_outline_text(object: &mut Object, lines: &[String]) {
    if let ObjectKind::Text {
        text,
        runs,
        paragraphs,
        ..
    } = &mut object.kind
    {
        let given = paragraphs.first().cloned();
        *text = lines.join("\n");
        runs.clear();
        *paragraphs = if lines.len() >= 2 {
            let bullet = coursecraft_course::Paragraph {
                list: coursecraft_course::ListKind::Bullet,
                ..given.unwrap_or_default()
            };
            vec![bullet; lines.len()]
        } else {
            given.into_iter().collect()
        };
    }
}

/// The object that fills the text place `place` with `lines`.
fn fill_outline_place(place: &Object, lines: &[String]) -> Object {
    let mut object = place.clone();
    object.placeholder = None;
    object.former_group = None;
    object.phone = None;
    object.states.clear();
    object.initial_state = "normal".into();
    object.entrance = None;
    object.exit = None;
    object.motion_paths.clear();
    object.emphasis.clear();
    object.focus_order = None;
    object.decorative = false;
    object.description = None;
    object.group = None;
    object.panel = None;
    object.drag = None;
    object.locked = false;
    set_outline_text(&mut object, lines);
    object
}

/// The room text of `size` needs, as a height in slide units, wrapped to `width`.
fn outline_text_height(lines: &[String], size: f32, width: f32) -> f32 {
    let wrapped: f32 = lines
        .iter()
        .map(|line| {
            let em: f32 = line
                .chars()
                .map(|c| if u32::from(c) >= 0x1100 { 1.0 } else { 0.55 })
                .sum();
            (em * size / width.max(1.0)).ceil().max(1.0)
        })
        .sum();
    wrapped * size * 1.4 + 16.0
}

/// Show an imported question slide's body between the question and its answers. Returns whether
/// there was room for the text and for every answer; the slide is unchanged when there was not.
fn place_question_body(slide: &mut Slide, lines: &[String], theme: &Theme, size: Size) -> bool {
    const GAP: f32 = 12.0;
    let (w, h) = (size.w as f32, size.h as f32);
    let Some(layout) = coursecraft_course::question_layout::question_layout(slide, w, h, &[])
    else {
        return false;
    };
    let Some(question) = &slide.question else {
        return false;
    };
    let top = layout
        .grid
        .row_top
        .max(layout.prompt.y + layout.prompt.h + GAP);
    let area = Rect {
        x: layout.grid.row_x,
        y: top,
        w: layout.grid.row_w,
        h: layout.grid.bottom - top,
    };
    let row_size = question.answer_style.as_ref().map_or(20.0, |s| s.size);
    let row_h = question
        .choices
        .iter()
        .map(|c| outline_text_height(std::slice::from_ref(&c.text), row_size, area.w - 64.0))
        .fold(40.0_f32, f32::max);
    let rows = (row_h + 4.0) * question.choices.len() as f32;
    let Some((font, text_h)) = [20.0_f32, 18.0, 16.0].into_iter().find_map(|font| {
        let text_h = outline_text_height(lines, font, area.w - 48.0);
        (text_h + GAP + rows <= area.h).then_some((font, text_h))
    }) else {
        return false;
    };
    let id = fresh_id("text", slide.local_ids());
    let mut body = layout_text(
        id,
        "Text",
        String::new(),
        font,
        Rect { h: text_h, ..area },
        theme,
        false,
    );
    if let (ObjectKind::Text { style, .. }, Some(answers)) =
        (&mut body.kind, &question.answer_style)
    {
        style.font.clone_from(&answers.font);
        style.weight = answers.weight;
        style.color = answers.color.clone();
    }
    set_outline_text(&mut body, lines);
    slide.objects.insert(0, body);
    if let Some(question) = &mut slide.question {
        question.answers_frame = Some(Rect {
            y: area.y + text_h + GAP,
            h: area.h - text_h - GAP,
            ..area
        });
    }
    true
}

/// Build one slide from an outline slide: its title and body fill the layout's places, or
/// boxes of their own when it has none, with notes and an optional graded question. Also
/// returns whether a question slide's body had to go to the notes.
fn outline_slide(
    os: &OutlineSlide,
    id: &str,
    course: &Course,
    theme: &Theme,
    size: Size,
    master: Option<String>,
) -> (Slide, bool) {
    let master = if os.question.is_some() || !os.body.is_empty() {
        outline_master(course, master)
    } else {
        master
    };
    let mut slide = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id: id.to_owned(),
        uid: String::new(),
        title: os.title.clone(),
        duration_ms: 5000,
        background: None,
        background_fill: None,
        background_layers: Vec::new(),
        objects: Vec::new(),
        layers: Vec::new(),
        groups: Vec::new(),
        triggers: Vec::new(),
        cue_points: Vec::new(),
        transition: None,
        question: None,
        draw: None,
        notes: os.notes.clone().unwrap_or_default(),
        master,
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    };
    let Some(q) = &os.question else {
        outline_texts(&mut slide, os, course, theme, size);
        return (slide, false);
    };
    let mut question = outline_question(q);
    course.question_defaults.apply(&mut question);
    slide.question = Some(question);
    add_feedback_layers(&mut slide, theme, size);
    super::feedback_layouts::fill_detached(
        course,
        &mut slide,
        &[
            coursecraft_course::FeedbackKind::Correct,
            coursecraft_course::FeedbackKind::Incorrect,
        ],
    );
    if !course.bar_submits(&slide) {
        add_submit_button(&mut slide, theme, size);
    }
    course.fit_question_to_layout(&mut slide, false);
    if os.body.is_empty() || place_question_body(&mut slide, &os.body, theme, size) {
        return (slide, false);
    }
    if !slide.notes.is_empty() {
        slide.notes.push_str("\n\n");
    }
    slide.notes.push_str(&os.body.join("\n"));
    (slide, true)
}

/// Put an imported slide's title and body on it.
fn outline_texts(slide: &mut Slide, os: &OutlineSlide, course: &Course, theme: &Theme, size: Size) {
    let text_place = |place: Option<&Object>| {
        place
            .filter(|o| matches!(o.kind, ObjectKind::Text { .. }))
            .cloned()
    };
    let title_place = text_place(course.slide_title_placeholder(slide));
    let body_place = text_place(course.slide_body_placeholder(slide));
    let layout = if os.body.is_empty() {
        "title"
    } else {
        "title_content"
    };
    let boxes = layout_objects(layout, slide, size, theme);
    for (mut object, spec) in boxes.into_iter().zip(layout_placeholders(layout, size)) {
        let (place, lines) = match spec.role {
            LayoutRole::Title => (&title_place, std::slice::from_ref(&os.title)),
            LayoutRole::Content => (&body_place, os.body.as_slice()),
            LayoutRole::Media => continue,
        };
        if let Some(place) = place {
            slide.objects.push(fill_outline_place(place, lines));
            continue;
        }
        // A box of its own goes below the title's place.
        if spec.role == LayoutRole::Content
            && let Some(title) = &title_place
        {
            let top = title.frame.y + title.frame.h + 16.0;
            let room = size.h as f32 - LAYOUT_MARGIN - top;
            if room >= size.h as f32 * 0.25 {
                object.frame = layout_rect(title.frame.x, top, title.frame.w, room, size);
            }
        }
        set_outline_text(&mut object, lines);
        if slide.local_ids().any(|id| id == object.id) {
            object.id = fresh_id("text", slide.local_ids());
        }
        slide.objects.push(object);
    }
}

/// A multiple-choice question from an outline question. Choices get ids `a`,
/// `b`, `c`, … which are unique because ids only need to be unique per slide.
fn outline_question(q: &OutlineQuestion) -> Question {
    let mut base = default_multiple_choice_question();
    base.prompt = q.prompt.clone();
    base.choices = q
        .choices
        .iter()
        .enumerate()
        .map(|(i, c)| Choice {
            feedback_layer: None,
            picture: None,
            frame: None,
            object: None,
            id: choice_id(i),
            text: c.text.clone(),
            correct: c.correct,
            points: 0,
        })
        .collect();
    base
}

/// `a`..`z`, then `a1`, `b1`, … — short, readable, unique.
fn choice_id(i: usize) -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    let letter = LETTERS.get(i % LETTERS.len()).copied().unwrap_or(b'x');
    let round = i / LETTERS.len();
    let mut id = String::with_capacity(2);
    id.push(char::from(letter));
    if round > 0 {
        id.push_str(&round.to_string());
    }
    id
}

// ---------------------------------------------------------------- templates

pub(super) fn template_save(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "template.save";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    if s.course.master(&sid).is_some() {
        return Err(bad(C, "a master cannot be saved as a template"));
    }
    let source = s
        .course
        .play_slide(&sid)
        .cloned()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    let title = text(
        C,
        opt(C, p, "title")?.unwrap_or_else(|| source.title.clone()),
        "title",
    )?;
    if title.trim().is_empty() {
        return Err(bad(C, "title is empty"));
    }
    let id = fresh_id("template", s.course.taken_slide_ids());
    let mut template = source;
    template.id = id.clone();
    template.title = title;
    s.course.templates.push(template);
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn template_add_slide(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "template.add_slide";
    let was_valid = s.is_playable();
    let tid: String = req(C, p, "template")?;
    let after: Option<String> = opt(C, p, "after")?;
    let scene: Option<String> = opt(C, p, "scene")?;
    let source = s
        .course
        .template(&tid)
        .cloned()
        .ok_or_else(|| EngineError::NotFound(format!("template {tid:?} does not exist")))?;
    let mut copy = copy_slide(&s.course, source, &tid, true);
    // A slide made from a template is a new slide, not a copy of one.
    copy.slide.title = format!("Slide {}", s.course.slides().count().saturating_add(1));
    let new_id = copy.slide.id.clone();
    insert_slide_after(s, copy.slide, scene.as_deref(), after.as_deref())?;
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": new_id, "skipped": copy.skipped }))
}

pub(super) fn template_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "template.delete";
    let was_valid = s.is_playable();
    let tid: String = req(C, p, "template")?;
    let pos = s
        .course
        .templates
        .iter()
        .position(|template| template.id == tid)
        .ok_or_else(|| EngineError::NotFound(format!("template {tid:?} does not exist")))?;
    s.course.templates.remove(pos);
    s.course.retire_id(&tid);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

// ---------------------------------------------------------------- copy/paste helpers

pub(super) fn kind_prefix(kind: &ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Text { .. } => "text",
        ObjectKind::Shape { .. } => "shape",
        ObjectKind::Image { .. } => "image",
        ObjectKind::Audio { .. } => "audio",
        ObjectKind::Video { .. } => "video",
        ObjectKind::Web { .. } => "web",
        ObjectKind::TextEntry { .. } => "text_entry",
        ObjectKind::Slider { .. } => "slider",
        ObjectKind::Dial { .. } => "dial",
        ObjectKind::Checkbox { .. } => "checkbox",
        ObjectKind::RadioGroup { .. } => "radio",
        ObjectKind::Marker { .. } => "marker",
        ObjectKind::ScrollPanel { .. } => "panel",
        ObjectKind::Timer { .. } => "timer",
        ObjectKind::ProgressMeter { .. } => "meter",
        ObjectKind::Lottie { .. } => "lottie",
        ObjectKind::Button { .. } => "button",
        ObjectKind::Path { .. } => "path",
        ObjectKind::Icon { .. } => "icon",
        ObjectKind::Table { .. } => "table",
        ObjectKind::Chart { .. } => "chart",
        ObjectKind::Spotlight { .. } => "spotlight",
        ObjectKind::Hotspot { .. } => "hotspot",
    }
}

pub(super) fn fresh_id_in(prefix: &str, taken: &BTreeSet<String>) -> String {
    (1u64..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !taken.contains(id))
        .unwrap_or_else(|| prefix.to_owned())
}

/// Keep at least one pixel of a pasted frame on the slide.
pub(super) fn clamp_frame(frame: &mut Rect, size: Size) {
    let slide_w = size.w as f32;
    let slide_h = size.h as f32;
    if !frame.x.is_finite() {
        frame.x = 0.0;
    }
    if !frame.y.is_finite() {
        frame.y = 0.0;
    }
    if !frame.w.is_finite() || frame.w <= 0.0 {
        frame.w = 4.0;
    }
    if !frame.h.is_finite() || frame.h <= 0.0 {
        frame.h = 4.0;
    }
    if frame.w > slide_w.max(4.0) {
        frame.w = slide_w.max(4.0);
    }
    if frame.h > slide_h.max(4.0) {
        frame.h = slide_h.max(4.0);
    }
    let min_x = 1.0 - frame.w;
    let max_x = (slide_w - 1.0).max(min_x);
    let min_y = 1.0 - frame.h;
    let max_y = (slide_h - 1.0).max(min_y);
    frame.x = frame.x.clamp(min_x, max_x);
    frame.y = frame.y.clamp(min_y, max_y);
}

struct Remap<'a> {
    objects: &'a BTreeMap<String, String>,
    layers: &'a BTreeMap<String, String>,
    course: &'a Course,
    /// `(old, new)` when duplicating or pasting a whole slide.
    self_slide: Option<(&'a str, &'a str)>,
    /// Layer that owns the trigger being rewritten.
    owner_layer: Option<&'a str>,
    /// Keep a jump target that no longer exists so validation reports it.
    allow_missing_jump: bool,
}

fn remap_object(id: &mut String, r: &Remap<'_>) -> bool {
    match r.objects.get(id) {
        Some(new_id) => {
            *id = new_id.clone();
            true
        }
        None => false,
    }
}

fn remap_layer(id: &mut String, r: &Remap<'_>) -> bool {
    match r.layers.get(id) {
        Some(new_id) => {
            *id = new_id.clone();
            true
        }
        None => false,
    }
}

/// Keep a connector's glue only when its target was copied too, remapped to the
/// new id. Otherwise clear it; the end stays where it is.
fn remap_glue(glue: &mut Option<Glue>, objects: &BTreeMap<String, String>) {
    if let Some(current) = glue.as_mut() {
        match objects.get(&current.object) {
            Some(new_id) => current.object = new_id.clone(),
            None => *glue = None,
        }
    }
}

pub(super) fn remap_object_glue(object: &mut Object, map: &BTreeMap<String, String>) {
    if let ObjectKind::Path { path } = &mut object.kind {
        remap_glue(&mut path.start_glue, map);
        remap_glue(&mut path.end_glue, map);
    }
    object.panel = object.panel.as_deref().and_then(|id| map.get(id).cloned());
    if let Some(drag) = object.drag.as_mut() {
        drag.targets = drag
            .targets
            .iter()
            .filter_map(|id| map.get(id).cloned())
            .collect();
    }
}

pub(super) fn remap_object_glues(objects: &mut [Object], map: &BTreeMap<String, String>) {
    for object in objects {
        remap_object_glue(object, map);
    }
}

fn variable_exists(course: &Course, name: &str) -> bool {
    coursecraft_course::builtin_variable_kind(name).is_some() || course.variable(name).is_some()
}

/// A variable name inside a copy. A `Timer.<id>.Remaining` variable belongs to
/// a timer on the slide, so it follows that timer to its new id (and the
/// trigger goes when the timer was not copied). Any other name must exist.
fn remap_variable_name(
    name: &mut String,
    objects: &BTreeMap<String, String>,
    course: &Course,
) -> bool {
    if let Some(timer) = coursecraft_course::timer_id_for_remaining_variable(name) {
        let Some(new_id) = objects.get(timer) else {
            return false;
        };
        *name = coursecraft_course::timer_remaining_variable(new_id);
        return true;
    }
    variable_exists(course, name)
}

fn remap_value_source(
    value: &mut coursecraft_course::ValueSource,
    objects: &BTreeMap<String, String>,
    course: &Course,
) -> bool {
    value
        .variables_mut()
        .into_iter()
        .all(|variable| remap_variable_name(variable, objects, course))
}

/// A media target: the course's background audio is not on any slide, so it
/// stays as it is while the course still has it.
fn remap_media_object(id: &mut String, r: &Remap<'_>) -> bool {
    if id == coursecraft_course::BACKGROUND_AUDIO_ID {
        return r.course.background_audio.is_some();
    }
    remap_object(id, r)
}

fn remap_event(event: &mut Event, r: &Remap<'_>) -> bool {
    match event {
        Event::TimelineStarts { layer }
        | Event::TimelineEnds { layer }
        | Event::TimelineReaches { layer, .. } => match layer {
            Some(id) => remap_layer(id, r),
            None => true,
        },
        Event::Click { object }
        | Event::DoubleClick { object }
        | Event::ClickOutside { object }
        | Event::HoverStart { object, .. }
        | Event::HoverEnd { object }
        | Event::MarkerOpened { object }
        | Event::FocusGained { object }
        | Event::FocusLost { object }
        | Event::MediaReaches { object, .. }
        | Event::RightClick { object }
        | Event::SliderReleased { object }
        | Event::MarkerClosed { object } => remap_object(object, r),
        Event::MediaEnds { object }
        | Event::MediaStarts { object }
        | Event::MediaPauses { object } => remap_media_object(object, r),
        Event::LayerShown { layer } | Event::LayerHidden { layer } => remap_layer(layer, r),
        Event::CueReached { object, .. } => remap_object(object, r),
        Event::StateChanges { object, .. } | Event::AnimationCompletes { object, .. } => {
            remap_object(object, r)
        }
        Event::VariableChanges { variable } => remap_variable_name(variable, r.objects, r.course),
        Event::KeyPressed { object, .. } => match object {
            Some(obj) => remap_object(obj, r),
            None => true,
        },
        Event::DroppedOn { object, target } => remap_object(object, r) && remap_object(target, r),
        Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } => {
            remap_object(a, r) && remap_object(b, r)
        }
        Event::TimerEnds { timer } => remap_object(timer, r),
        Event::Submit
        | Event::SlideLeft
        | Event::PlayerButtonPressed { .. }
        | Event::ChoiceSelected { .. } => true,
    }
}

fn remap_action(action: &mut Action, r: &Remap<'_>) -> bool {
    match action {
        Action::JumpToSlide { target } => match target {
            SlideTarget::Next | SlideTarget::Previous | SlideTarget::LastVisited => true,
            SlideTarget::Id(id) => {
                if let Some((old, new)) = r.self_slide
                    && id == old
                {
                    *id = new.to_owned();
                    return true;
                }
                r.allow_missing_jump || r.course.play_slide(id).is_some()
            }
            SlideTarget::Scene(id) => {
                r.allow_missing_jump || r.course.scenes.iter().any(|s| s.id == *id)
            }
        },
        Action::ShowLayer { layer, .. } => remap_layer(layer, r),
        Action::HideLayer { layer } => match layer {
            Some(id) => remap_layer(id, r),
            None => r.owner_layer.is_some(),
        },
        Action::PlayMedia { object }
        | Action::PauseMedia { object }
        | Action::ToggleMedia { object }
        | Action::StopMedia { object } => remap_media_object(object, r),
        Action::ChangeState { object, .. }
        | Action::StartTimer { timer: object }
        | Action::PauseTimer { timer: object }
        | Action::ResetTimer { timer: object }
        | Action::MoveOnPath { object, .. }
        | Action::MoveToStart { object, .. }
        | Action::Emphasize { object, .. }
        | Action::SetFocus { object } => remap_object(object, r),
        Action::SetVariable {
            variable, value, ..
        } => {
            remap_variable_name(variable, r.objects, r.course)
                && value
                    .as_mut()
                    .is_none_or(|v| remap_value_source(v, r.objects, r.course))
        }
        Action::PauseTimeline { timeline }
        | Action::ResumeTimeline { timeline }
        | Action::SeekTimeline { timeline, .. } => match timeline {
            Some(TimelineTarget::Layer(id)) => remap_layer(id, r),
            None | Some(TimelineTarget::Slide) => true,
        },
        Action::StopAllMedia
        | Action::ResetObjectStates
        | Action::SubmitQuestion
        | Action::SubmitResults
        | Action::RetryQuiz
        | Action::ReviewQuiz
        | Action::ExitReview
        | Action::PrintSlide
        | Action::PrintResults
        | Action::CompleteCourse { .. }
        | Action::ExitCourse
        | Action::RestartCourse { .. }
        | Action::OpenUrl { .. }
        | Action::RunJavaScript { .. }
        | Action::CloseLightbox => true,
        // Pasted into a course without the file, the action would open nothing. A paste from
        // another course has this course's ids by now (`resource_copy`).
        Action::OpenFile { resource, .. } => {
            r.allow_missing_jump || r.course.file_resource(resource).is_some()
        }
        Action::LightboxSlide { slide } => {
            if let Some((old, new)) = r.self_slide
                && slide == old
            {
                *slide = new.to_owned();
                return true;
            }
            r.allow_missing_jump || r.course.play_slide(slide).is_some()
        }
    }
}

fn remap_condition(condition: &mut Condition, r: &Remap<'_>) -> bool {
    match condition {
        Condition::All(list) | Condition::Any(list) => {
            list.iter_mut().all(|inner| remap_condition(inner, r))
        }
        Condition::Not(inner) => remap_condition(inner, r),
        Condition::Compare {
            variable, value, ..
        } => {
            remap_variable_name(variable, r.objects, r.course)
                && remap_value_source(value, r.objects, r.course)
        }
        Condition::ObjectState { object, .. } | Condition::ObjectVisited { object, .. } => {
            remap_object(object, r)
        }
    }
}

pub(super) fn remap_trigger(
    trigger: &mut Trigger,
    objects: &BTreeMap<String, String>,
    layers: &BTreeMap<String, String>,
    course: &Course,
    self_slide: Option<(&str, &str)>,
    owner_layer: Option<&str>,
    allow_missing_jump: bool,
) -> bool {
    let r = Remap {
        objects,
        layers,
        course,
        self_slide,
        owner_layer,
        allow_missing_jump,
    };
    if !remap_event(&mut trigger.when, &r) || !remap_action(&mut trigger.action, &r) {
        return false;
    }
    match &mut trigger.condition {
        Some(condition) => remap_condition(condition, &r),
        None => true,
    }
}

struct SlideCopy {
    slide: Slide,
    skipped: usize,
}

/// Remap self-referential `Link::Slide` links and, when `allow_missing_jump` is
/// `false`, drop `Link::Slide` targets that do not exist in `course`.
fn sanitize_copied_runs(
    runs: &mut [TextRun],
    course: &Course,
    self_pair: (&str, &str),
    allow_missing_jump: bool,
) {
    for run in runs {
        if let Some(Link::Slide { slide }) = &mut run.link {
            if slide == self_pair.0 {
                *slide = self_pair.1.to_owned();
            } else if !allow_missing_jump && course.play_slide(slide).is_none() {
                run.link = None;
            }
        }
    }
}

fn sanitize_copied_object_links(
    obj: &mut Object,
    course: &Course,
    self_pair: (&str, &str),
    allow_missing_jump: bool,
) {
    match &mut obj.kind {
        ObjectKind::Text { runs, .. } | ObjectKind::Marker { runs, .. } => {
            sanitize_copied_runs(runs, course, self_pair, allow_missing_jump);
        }
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => {
            sanitize_copied_runs(&mut shape_text.runs, course, self_pair, allow_missing_jump);
        }
        ObjectKind::Path { path } => {
            if let Some(shape_text) = &mut path.text {
                sanitize_copied_runs(&mut shape_text.runs, course, self_pair, allow_missing_jump);
            }
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &mut row.cells {
                    sanitize_copied_runs(&mut cell.runs, course, self_pair, allow_missing_jump);
                }
            }
        }
        _ => {}
    }
    for state in &mut obj.states {
        if let Some(runs) = &mut state.runs {
            sanitize_copied_runs(runs, course, self_pair, allow_missing_jump);
        }
        for extra in &mut state.extras {
            match &mut extra.kind {
                coursecraft_course::StateExtraKind::Text { runs, .. } => {
                    sanitize_copied_runs(runs, course, self_pair, allow_missing_jump);
                }
                coursecraft_course::StateExtraKind::Shape {
                    text: Some(shape_text),
                    ..
                } => {
                    sanitize_copied_runs(
                        &mut shape_text.runs,
                        course,
                        self_pair,
                        allow_missing_jump,
                    );
                }
                coursecraft_course::StateExtraKind::Path { path } => {
                    if let Some(shape_text) = &mut path.text {
                        sanitize_copied_runs(
                            &mut shape_text.runs,
                            course,
                            self_pair,
                            allow_missing_jump,
                        );
                    }
                }
                _ => {}
            }
        }
    }
}

fn sanitize_copied_slide_links_and_player(
    slide: &mut Slide,
    course: &Course,
    self_pair: (&str, &str),
    allow_missing_jump: bool,
) {
    if slide
        .master
        .as_deref()
        .and_then(|id| course.master(id))
        .is_none()
    {
        slide.hidden_placeholders.clear();
        slide.objects.iter_mut().for_each(|o| o.place = None);
    }
    for obj in &mut slide.objects {
        sanitize_copied_object_links(obj, course, self_pair, allow_missing_jump);
    }
    for layer in &mut slide.layers {
        for obj in &mut layer.objects {
            sanitize_copied_object_links(obj, course, self_pair, allow_missing_jump);
        }
    }
    if !allow_missing_jump
        && let Some(overrides) = &mut slide.player
        && let Some(coursecraft_course::NextRequirement::Variable { name }) =
            &overrides.next_requires
        && coursecraft_course::builtin_variable_kind(name).is_none()
        && course.variable(name).is_none()
    {
        overrides.next_requires = None;
    }
}

/// Point the conditions that lock Next and Previous at the copied objects. From
/// another course, one that reads a variable `course` does not have is dropped.
fn remap_lock_conditions(
    slide: &mut Slide,
    targets: &BTreeMap<String, String>,
    course: &Course,
    keep_all: bool,
) {
    for condition in slide.lock_conditions_mut() {
        remap_condition_targets(condition, targets);
    }
    if keep_all {
        return;
    }
    slide.drop_lock_conditions(|held, condition| {
        condition.variables().into_iter().any(|name| {
            course.variable(name).is_none()
                && coursecraft_course::builtin_variable_kind(name).is_none()
                && !coursecraft_course::is_timer_remaining_variable_on(held, name)
        })
    });
}

fn remap_condition_targets(condition: &mut Condition, targets: &BTreeMap<String, String>) {
    match condition {
        Condition::All(list) | Condition::Any(list) => {
            for inner in list {
                remap_condition_targets(inner, targets);
            }
        }
        Condition::Not(inner) => remap_condition_targets(inner, targets),
        Condition::ObjectState { object, .. } | Condition::ObjectVisited { object, .. } => {
            if let Some(new_id) = targets.get(object) {
                *object = new_id.clone();
            }
        }
        Condition::Compare {
            variable, value, ..
        } => {
            // A timer variable follows its timer. A name with no copied timer
            // stays as it is, and validation reports it.
            if let Some(new_id) = coursecraft_course::timer_id_for_remaining_variable(variable)
                .and_then(|timer| targets.get(timer))
            {
                *variable = coursecraft_course::timer_remaining_variable(new_id);
            }
            for variable in value.variables_mut() {
                if let Some(new_id) = coursecraft_course::timer_id_for_remaining_variable(variable)
                    .and_then(|timer| targets.get(timer))
                {
                    *variable = coursecraft_course::timer_remaining_variable(new_id);
                }
            }
        }
    }
}

fn remap_copied_group_list(
    groups: &mut [coursecraft_course::Group],
    objects: &mut [Object],
    taken: &mut BTreeSet<String>,
    object_map: &BTreeMap<String, String>,
    trigger_targets: &mut BTreeMap<String, String>,
    all_groups: &mut BTreeMap<String, String>,
) {
    if groups.is_empty() {
        return;
    }
    let mut group_map: BTreeMap<String, String> = BTreeMap::new();
    for group in groups {
        let old_id = group.id.clone();
        let new_id = fresh_id_in("grp-", taken);
        taken.insert(new_id.clone());
        group.id = new_id.clone();
        group_map.insert(old_id.clone(), new_id.clone());
        all_groups.insert(old_id.clone(), new_id.clone());
        if group.interactive && !object_map.contains_key(&old_id) {
            trigger_targets.insert(old_id, new_id);
        }
    }
    for object in objects {
        if let Some(new_group) = object.group.as_deref().and_then(|old| group_map.get(old)) {
            object.group = Some(new_group.clone());
        }
    }
}

/// Give the copied slide's groups fresh ids. Returns the trigger-target map (objects and
/// interactive groups) and the map of every copied group.
fn remap_copied_slide_groups(
    slide: &mut Slide,
    taken: &mut BTreeSet<String>,
    object_map: &BTreeMap<String, String>,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let mut trigger_targets = object_map.clone();
    let mut all_groups = BTreeMap::new();
    if slide.groups.is_empty() && slide.layers.iter().all(|l| l.groups.is_empty()) {
        return (trigger_targets, all_groups);
    }
    taken.extend(super::all_group_ids(slide));
    remap_copied_group_list(
        &mut slide.groups,
        &mut slide.objects,
        taken,
        object_map,
        &mut trigger_targets,
        &mut all_groups,
    );
    for layer in &mut slide.layers {
        remap_copied_group_list(
            &mut layer.groups,
            &mut layer.objects,
            taken,
            object_map,
            &mut trigger_targets,
            &mut all_groups,
        );
    }
    (trigger_targets, all_groups)
}

fn remap_copied_base_objects(
    course: &Course,
    slide: &mut Slide,
    self_slide: &str,
    taken: &mut BTreeSet<String>,
    object_map: &mut BTreeMap<String, String>,
) {
    let placeholder_kinds: BTreeMap<String, PlaceholderKind> =
        if course.master(self_slide).is_none() {
            course
                .slide_placeholders(slide)
                .into_iter()
                .filter_map(|ph| ph.placeholder.map(|pk| (ph.id.clone(), pk)))
                .collect()
        } else {
            BTreeMap::new()
        };
    let mut claimed_placeholders: BTreeSet<String> = BTreeSet::new();
    let named_places: BTreeSet<String> = slide
        .objects
        .iter()
        .filter_map(|o| o.place.clone())
        .collect();
    for object in &mut slide.objects {
        let keep_placeholder_id = object.place.is_none()
            && placeholder_kinds
                .get(&object.id)
                .is_some_and(|pk| pk.matches_kind(&object.kind))
            && !named_places.contains(&object.id)
            && claimed_placeholders.insert(object.id.clone());
        if keep_placeholder_id {
            object_map.insert(object.id.clone(), object.id.clone());
        } else {
            let new_id = fresh_id_in(kind_prefix(&object.kind), taken);
            taken.insert(new_id.clone());
            object_map.insert(object.id.clone(), new_id.clone());
            object.id = new_id;
        }
    }
}

/// Give a slide, its layers and objects fresh ids, then rewrite every internal
/// reference. `self_slide` is the slide id the triggers originally used.
fn copy_slide(
    course: &Course,
    mut slide: Slide,
    self_slide: &str,
    allow_missing_jump: bool,
) -> SlideCopy {
    // Seed with the source ids so the copy gets genuinely fresh ids too.
    // Also keep clear of the ids a master link already uses (a layout's parent, a slide's
    // master chain), so the copy never clashes with what it inherits.
    let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
    taken.extend(super::master_link_ids(course, self_slide));
    // A slide from elsewhere names its master without being in the course yet.
    if let Some(master) = slide.master.as_deref() {
        for master in course.master_chain(master) {
            taken.extend(master.local_ids().map(str::to_owned));
        }
    }
    // Only a master or design says which theme pack it came from.
    slide.pack.clear();
    let mut layer_map: BTreeMap<String, String> = BTreeMap::new();
    let mut object_map: BTreeMap<String, String> = BTreeMap::new();

    for layer in &mut slide.layers {
        let new_id = fresh_id_in("layer", &taken);
        taken.insert(new_id.clone());
        layer_map.insert(layer.id.clone(), new_id.clone());
        layer.id = new_id;
    }
    remap_copied_base_objects(course, &mut slide, self_slide, &mut taken, &mut object_map);
    for layer in &mut slide.layers {
        let mut layer_objects: BTreeMap<String, String> = BTreeMap::new();
        for object in &mut layer.objects {
            let new_id = fresh_id_in(kind_prefix(&object.kind), &taken);
            taken.insert(new_id.clone());
            object_map.insert(object.id.clone(), new_id.clone());
            layer_objects.insert(object.id.clone(), new_id.clone());
            object.id = new_id;
        }
        layer.dialog_label = layer
            .dialog_label
            .take()
            .and_then(|id| layer_objects.get(&id).cloned());
        layer.dialog_description = layer
            .dialog_description
            .take()
            .and_then(|id| layer_objects.get(&id).cloned());
        layer.hidden_base_objects = layer
            .hidden_base_objects
            .iter()
            .filter_map(|id| object_map.get(id).cloned())
            .collect();
    }

    let (trigger_targets, group_map) =
        remap_copied_slide_groups(&mut slide, &mut taken, &object_map);

    remap_object_glues(&mut slide.objects, &object_map);
    for layer in &mut slide.layers {
        remap_object_glues(&mut layer.objects, &object_map);
    }
    // A spotlight follows the copies of its objects and groups.
    for object in slide
        .objects
        .iter_mut()
        .chain(slide.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
    {
        super::spotlight::remap_copied_targets(&mut object.kind, &|target| {
            object_map
                .get(target)
                .or_else(|| group_map.get(target))
                .cloned()
        });
    }

    let new_slide_id = fresh_id("slide", course.taken_slide_ids());
    let self_pair = (self_slide, new_slide_id.as_str());
    sanitize_copied_slide_links_and_player(&mut slide, course, self_pair, allow_missing_jump);
    let mut skipped = 0;
    // Which triggers of each list came along, for the links of component copies.
    let mut came: Vec<(Option<String>, Vec<bool>)> = Vec::new();

    let mut kept = Vec::with_capacity(slide.triggers.len());
    let mut flags = Vec::with_capacity(slide.triggers.len());
    for mut trigger in std::mem::take(&mut slide.triggers) {
        let before = kept.len();
        if remap_trigger(
            &mut trigger,
            &trigger_targets,
            &layer_map,
            course,
            Some(self_pair),
            None,
            allow_missing_jump,
        ) {
            kept.push(trigger);
        } else {
            skipped += 1;
        }
        flags.push(kept.len() > before);
    }
    slide.triggers = kept;
    came.push((None, flags));

    for layer in &mut slide.layers {
        let owner = layer.id.clone();
        let mut kept = Vec::with_capacity(layer.triggers.len());
        let mut flags = Vec::with_capacity(layer.triggers.len());
        for mut trigger in std::mem::take(&mut layer.triggers) {
            let before = kept.len();
            if remap_trigger(
                &mut trigger,
                &trigger_targets,
                &layer_map,
                course,
                Some(self_pair),
                Some(&owner),
                allow_missing_jump,
            ) {
                kept.push(trigger);
            } else {
                skipped += 1;
            }
            flags.push(kept.len() > before);
        }
        layer.triggers = kept;
        came.push((Some(owner), flags));
    }

    if let Some(question) = &mut slide.question {
        if let Some(layer) = &mut question.correct_layer {
            *layer = layer_map.get(layer).cloned().unwrap_or_default();
            if layer.is_empty() {
                question.correct_layer = None;
            }
        }
        if let Some(layer) = &mut question.incorrect_layer {
            *layer = layer_map.get(layer).cloned().unwrap_or_default();
            if layer.is_empty() {
                question.incorrect_layer = None;
            }
        }
        if let Some(layer) = &mut question.try_again_layer {
            *layer = layer_map.get(layer).cloned().unwrap_or_default();
            if layer.is_empty() {
                question.try_again_layer = None;
            }
        }
        if let Some(image) = &mut question.hotspot_image {
            *image = object_map.get(image).cloned().unwrap_or_default();
            if image.is_empty() {
                question.hotspot_image = None;
            }
        }
        remap_question_feedback(question, &layer_map, &trigger_targets);
        remap_question_objects(question, &object_map);
        question.drag_items.retain_mut(|drag| {
            let target = drag.target.as_ref().map(|t| object_map.get(t));
            match (object_map.get(&drag.item), target) {
                (_, Some(None)) | (None, _) => false,
                (Some(item), target) => {
                    drag.item = item.clone();
                    drag.target = target.flatten().cloned();
                    true
                }
            }
        });
        let mut targets = Vec::with_capacity(question.drop_targets.len());
        for target in std::mem::take(&mut question.drop_targets) {
            if let Some(new_target) = object_map.get(&target)
                && !targets.contains(new_target)
            {
                targets.push(new_target.clone());
            }
        }
        question.drop_targets = targets;
        if let Some(condition) = &mut question.correct_when {
            remap_condition_targets(condition, &trigger_targets);
        }
    }
    remap_lock_conditions(&mut slide, &trigger_targets, course, allow_missing_jump);

    // Copies of components stay copies, under the ids their groups and objects got here.
    let copies: Vec<_> = std::mem::take(&mut slide.component_copies)
        .into_iter()
        .filter(|c| course.component(&c.component).is_some())
        .collect();
    let copy_groups: BTreeMap<String, String> = copies
        .iter()
        .map(|c| {
            let group = group_map.get(&c.group).unwrap_or(&c.group);
            (c.group.clone(), group.clone())
        })
        .collect();
    slide.add_component_copies(&copies, &copy_groups, &object_map);
    came.iter()
        .for_each(|(layer, kept)| slide.keep_component_triggers(layer.as_deref(), kept));

    slide.id = new_slide_id;
    slide.title = format!("{} copy", slide.title);

    SlideCopy { slide, skipped }
}

/// Point the prompt object and the answers' text boxes at the copied objects.
fn remap_question_objects(question: &mut Question, object_map: &BTreeMap<String, String>) {
    let remap = |slot: &mut Option<String>| {
        if let Some(id) = slot.as_mut() {
            *id = object_map.get(id).cloned().unwrap_or_default();
            if id.is_empty() {
                *slot = None;
            }
        }
    };
    remap(&mut question.prompt_object);
    remap(&mut question.input_object);
    for choice in &mut question.choices {
        remap(&mut choice.object);
    }
}

/// Point feedback by choice at the copied layers, and a freeform question's
/// per-object feedback at the copied objects (or groups) and layers. Entries
/// whose object or layer did not copy are dropped.
fn remap_question_feedback(
    question: &mut Question,
    layer_map: &BTreeMap<String, String>,
    trigger_targets: &BTreeMap<String, String>,
) {
    for choice in &mut question.choices {
        if let Some(layer) = &mut choice.feedback_layer {
            *layer = layer_map.get(layer).cloned().unwrap_or_default();
            if layer.is_empty() {
                choice.feedback_layer = None;
            }
        }
    }
    question.object_feedback.retain_mut(|entry| {
        match (
            trigger_targets.get(&entry.object),
            layer_map.get(&entry.layer),
        ) {
            (Some(object), Some(layer)) => {
                entry.object = object.clone();
                entry.layer = layer.clone();
                true
            }
            _ => false,
        }
    });
}

fn insert_slide_after(
    s: &mut Session,
    slide: Slide,
    scene: Option<&str>,
    after: Option<&str>,
) -> Result<()> {
    let (si, pos) = if let Some(after) = after {
        s.course
            .scenes
            .iter()
            .enumerate()
            .find_map(|(si, sc)| {
                sc.slides
                    .iter()
                    .position(|sl| sl.id == after)
                    .map(|i| (si, i + 1))
            })
            .ok_or_else(|| EngineError::NotFound(format!("slide {after:?} does not exist")))?
    } else {
        let si = match scene {
            Some(sc) => s
                .course
                .scenes
                .iter()
                .position(|x| x.id == sc)
                .ok_or_else(|| EngineError::NotFound(format!("scene {sc:?} does not exist")))?,
            None => s
                .course
                .scenes
                .len()
                .checked_sub(1)
                .ok_or_else(|| EngineError::Invalid("course has no scenes".into()))?,
        };
        (si, s.course.scenes.get(si).map_or(0, |sc| sc.slides.len()))
    };
    let target_scene = s
        .course
        .scenes
        .get_mut(si)
        .ok_or_else(|| EngineError::Invalid("scene index out of range".into()))?;
    let at = pos.min(target_scene.slides.len());
    target_scene.slides.insert(at, slide);
    Ok(())
}

/// A button with `label`, filled with the theme accent.
pub(super) fn results_button(id: String, label: &str, fill: Color, frame: Rect) -> Object {
    Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id,
        name: label.to_owned(),
        kind: ObjectKind::Button {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            icon: None,
            label: label.to_owned(),
            fill,
            fill_style: None,
            style: None,
            outline: None,
        },
        frame,
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    }
}

/// One outcome layer of a results slide: a message and two action buttons.
#[allow(clippy::too_many_arguments)]
fn results_layer(
    slide: &Slide,
    layer_id: &str,
    name: &str,
    message: &str,
    message_frame: Rect,
    buttons: [(&str, &str, Rect, Action); 2],
    theme: &Theme,
) -> Layer {
    let message_id = fresh_id("message", slide.local_ids());
    let mut objects = vec![layout_text(
        message_id,
        &format!("{name} message"),
        message.to_owned(),
        28.0,
        message_frame,
        theme,
        false,
    )];
    let mut triggers = Vec::new();
    for (prefix, label, frame, action) in buttons {
        let object_id = fresh_id(prefix, slide.local_ids());
        let mut button = results_button(object_id.clone(), label, theme.accent.clone(), frame);
        if action == Action::ExitCourse {
            button.states = coursecraft_course::default_button_states(theme, &theme.accent);
        }
        objects.push(button);
        triggers.push(Trigger {
            action,
            when: Event::Click { object: object_id },
            condition: None,
            disabled: false,
        });
    }
    Layer {
        id: layer_id.to_owned(),
        name: name.to_owned(),
        duration_ms: 5000,
        objects,
        triggers,
        hide_other_layers: true,
        pause_base_timeline: false,
        prevent_base_clicks: false,
        hide_base_objects: false,
        hidden_base_objects: Vec::new(),
        hide_when_timeline_ends: false,
        allow_seek: SeekMode::Auto,
        revisit: RevisitMode::Auto,
        cue_points: Vec::new(),
        groups: Vec::new(),
        presentation: LayerPresentation::Standard,
        dialog_label: None,
        dialog_description: None,
    }
}

/// A slide with the score, a Passed layer and a Failed layer.
fn build_results_slide(id: &str, theme: &Theme, size: Size) -> Slide {
    let w = size.w.max(1) as f32;
    let h = size.h.max(1) as f32;
    let frame = |x: f32, y: f32, fw: f32, fh: f32| Rect {
        x: x * w,
        y: y * h,
        w: fw * w,
        h: fh * h,
    };
    let button_width = 160.0;
    let button_height = 48.0;
    let gap = 12.0;
    let margin = 40.0;
    let button_y = (h - margin - button_height).max(0.0);
    let first_x = (w - margin - button_width * 2.0 - gap).max(0.0);
    let second_x = first_x + button_width + gap;

    let mut slide = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id: id.to_owned(),
        uid: String::new(),
        title: "Results".to_owned(),
        duration_ms: 5000,
        background: None,
        background_fill: None,
        background_layers: Vec::new(),
        objects: Vec::new(),
        layers: Vec::new(),
        groups: Vec::new(),
        triggers: Vec::new(),
        cue_points: Vec::new(),
        transition: None,
        question: None,
        draw: None,
        notes: String::new(),
        master: None,
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    };

    let mut push =
        |prefix: &str, name: &str, text: String, text_size: f32, bold: bool, frame: Rect| {
            let object_id = fresh_id(prefix, slide.local_ids());
            let mut object = layout_text(
                object_id,
                name,
                text,
                text_size,
                frame,
                theme,
                prefix == "title",
            );
            if let ObjectKind::Text { style, .. } = &mut object.kind {
                style.bold = bold;
            }
            slide.objects.push(object);
        };
    push(
        "title",
        "Results title",
        "Results".to_owned(),
        44.0,
        true,
        frame(0.08, 0.10, 0.84, 0.12),
    );
    push(
        "score",
        "Score",
        "Your score: %Course.ScorePercent%%".to_owned(),
        32.0,
        false,
        frame(0.08, 0.30, 0.84, 0.10),
    );
    push(
        "points",
        "Points",
        "Points: %Course.ScorePoints%".to_owned(),
        24.0,
        false,
        frame(0.08, 0.42, 0.84, 0.08),
    );
    push(
        "passing",
        "Passing score",
        "Passing score: %Quiz.PassingPercent%%".to_owned(),
        24.0,
        false,
        frame(0.08, 0.50, 0.84, 0.08),
    );

    let message_frame = frame(0.08, 0.62, 0.84, 0.08);
    let first = Rect {
        x: first_x,
        y: button_y,
        w: button_width,
        h: button_height,
    };
    let second = Rect {
        x: second_x,
        y: button_y,
        w: button_width,
        h: button_height,
    };
    slide.layers.push(results_layer(
        &slide,
        "passed",
        "Passed",
        "Congratulations, you passed.",
        message_frame,
        [
            ("passed_review", "Review quiz", first, Action::ReviewQuiz),
            ("passed_finish", "Finish", second, Action::ExitCourse),
        ],
        theme,
    ));
    slide.layers.push(results_layer(
        &slide,
        "failed",
        "Failed",
        "You did not pass this time.",
        message_frame,
        [
            ("failed_retry", "Retry quiz", first, Action::RetryQuiz),
            ("failed_review", "Review quiz", second, Action::ReviewQuiz),
        ],
        theme,
    ));

    slide.triggers.push(Trigger {
        action: Action::SubmitResults,
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    slide.triggers.push(Trigger {
        action: Action::ShowLayer {
            layer: "passed".to_owned(),
            others: None,
        },
        when: Event::TimelineStarts { layer: None },
        condition: Some(Condition::Compare {
            variable: "Quiz.Passed".to_owned(),
            op: CmpOp::Eq,
            value: Value::Bool(true).into(),
        }),
        disabled: false,
    });
    slide.triggers.push(Trigger {
        action: Action::ShowLayer {
            layer: "failed".to_owned(),
            others: None,
        },
        when: Event::TimelineStarts { layer: None },
        condition: Some(Condition::Compare {
            variable: "Quiz.Passed".to_owned(),
            op: CmpOp::Eq,
            value: Value::Bool(false).into(),
        }),
        disabled: false,
    });
    slide
}

pub(super) fn results_insert(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "results.insert";
    let was_valid = s.is_playable();
    let after: Option<String> = opt(C, p, "after")?;
    let has_question = s.course.has_graded_questions()
        || s.course.slides().any(|slide| {
            slide.question.is_some()
                || slide.draw.as_ref().is_some_and(|draw| {
                    draw.count > 0
                        && s.course
                            .bank(&draw.bank)
                            .is_some_and(|bank| bank.slides.iter().any(|bs| bs.question.is_some()))
                })
        });
    if !has_question {
        return Err(EngineError::Invalid(
            "the course has no question to report".into(),
        ));
    }
    let questions: Option<Vec<String>> = opt(C, p, "questions")?;
    if questions.is_none() && s.course.quiz.is_none() {
        s.course.quiz = Some(QuizSettings::default());
    }
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;
    let id = fresh_id("results", s.course.taken_slide_ids());
    let mut slide = build_results_slide(&id, &theme, slide_size);
    if questions.is_some() {
        // The slide shows its own quiz, not the course's total.
        for object in &mut slide.objects {
            if let ObjectKind::Text { text, .. } = &mut object.kind {
                *text = text.replace("%Course.Score", "%Quiz.Score");
            }
        }
    }
    insert_slide_after(s, slide, None, after.as_deref())?;
    let quiz = match questions {
        Some(questions) => Some(super::quiz::add_quiz(s, C, p, id.clone(), questions)?),
        None => None,
    };
    keep_valid(s, was_valid)?;
    Ok(json!({
        "slide": id,
        "quiz": quiz,
        "passed_layer": "passed",
        "failed_layer": "failed",
    }))
}

/// A centred text object for the certificate.
fn certificate_text(
    id: String,
    name: &str,
    text: String,
    size: f32,
    bold: bool,
    frame: Rect,
    theme: &Theme,
) -> Object {
    Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id,
        name: name.to_owned(),
        kind: ObjectKind::Text {
            fill: None,
            text,
            style: TextStyle {
                font: theme.font.clone(),
                size,
                color: theme.text.clone(),
                bold,
                align: Align::Center,
                valign: VAlign::Middle,
                ..TextStyle::default()
            },
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        },
        frame,
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    }
}

/// A certificate slide: a border, the learner's name, the course and a Print button.
fn build_certificate_slide(id: &str, theme: &Theme, size: Size) -> Slide {
    let w = size.w.max(1) as f32;
    let h = size.h.max(1) as f32;
    let frame = |x: f32, y: f32, fw: f32, fh: f32| Rect {
        x: x * w,
        y: y * h,
        w: fw * w,
        h: fh * h,
    };

    let mut slide = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id: id.to_owned(),
        uid: String::new(),
        title: "Certificate".to_owned(),
        duration_ms: 5000,
        background: Some(theme.background.clone()),
        background_fill: None,
        background_layers: Vec::new(),
        objects: Vec::new(),
        layers: Vec::new(),
        groups: Vec::new(),
        triggers: Vec::new(),
        cue_points: Vec::new(),
        transition: None,
        question: None,
        draw: None,
        notes: String::new(),
        master: None,
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    };

    let border_id = fresh_id("border", slide.local_ids());
    slide.objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: border_id,
        name: "Border".to_owned(),
        kind: ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: ShapeKind::RoundedRectangle,
            fill: Color("#00000000".to_owned()),
            fill_style: None,
            outline: Some(Outline {
                color: theme.accent.clone(),
                width: 6.0,
                dash: DashStyle::Solid,
                dash_pattern: None,
                join: Default::default(),
                miter_limit: None,
                cap: Default::default(),
                gradient: None,
            }),
            text: None,
            adjust: Vec::new(),
        },
        frame: frame(0.05, 0.05, 0.90, 0.90),
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: true,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let mut push = |prefix: &str, name: &str, text: String, size: f32, bold: bool, frame: Rect| {
        let text_id = fresh_id(prefix, slide.local_ids());
        slide.objects.push(certificate_text(
            text_id, name, text, size, bold, frame, theme,
        ));
    };
    push(
        "title",
        "Certificate title",
        "Certificate of Completion".to_owned(),
        44.0,
        true,
        frame(0.10, 0.14, 0.80, 0.12),
    );
    push(
        "certifies",
        "Certifies",
        "This certifies that".to_owned(),
        22.0,
        false,
        frame(0.10, 0.30, 0.80, 0.06),
    );
    push(
        "learner",
        "Learner name",
        "%Learner.Name%".to_owned(),
        36.0,
        true,
        frame(0.10, 0.38, 0.80, 0.07),
    );
    push(
        "completed",
        "Has completed",
        "has completed".to_owned(),
        22.0,
        false,
        frame(0.10, 0.50, 0.80, 0.06),
    );
    push(
        "course",
        "Course title",
        "%Course.Title%".to_owned(),
        30.0,
        true,
        frame(0.10, 0.57, 0.80, 0.07),
    );
    push(
        "score",
        "Score",
        "Score: %Course.ScorePercent%%".to_owned(),
        22.0,
        false,
        frame(0.10, 0.68, 0.80, 0.06),
    );
    push(
        "date",
        "Date",
        "%Course.Date%".to_owned(),
        20.0,
        false,
        frame(0.10, 0.76, 0.80, 0.05),
    );

    // Clear of the border, whose corner is at 95 % of the slide.
    let inset = 28.0;
    let button_id = fresh_id("print", slide.local_ids());
    slide.objects.push(results_button(
        button_id.clone(),
        "Print",
        theme.accent.clone(),
        Rect {
            x: (w * 0.95 - inset - 160.0).max(0.0),
            y: (h * 0.95 - inset - 48.0).max(0.0),
            w: 160.0,
            h: 48.0,
        },
    ));
    slide.triggers.push(Trigger {
        action: Action::PrintSlide,
        when: Event::Click { object: button_id },
        condition: None,
        disabled: false,
    });
    slide
}

pub(super) fn certificate_insert(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "certificate.insert";
    let was_valid = s.is_playable();
    let after: Option<String> = opt(C, p, "after")?;
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;
    let id = fresh_id("certificate", s.course.taken_slide_ids());
    let slide = build_certificate_slide(&id, &theme, slide_size);
    insert_slide_after(s, slide, None, after.as_deref())?;
    keep_valid(s, was_valid)?;
    Ok(json!({ "slide": id }))
}
