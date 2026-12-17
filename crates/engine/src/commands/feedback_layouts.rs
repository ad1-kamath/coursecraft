//! Course-wide feedback layouts: the commands that create, reset and apply them, and the
//! copy every feedback-layer generator uses when the course has a layout.
//!
//! The layouts are one hidden slide ([`Course::feedback_layouts`]) with a layer per
//! [`FeedbackKind`]. The ordinary `object.*` and `layer.*` commands edit it with the slide id
//! `feedback_layouts`. Nothing here changes an existing slide except `feedback_layouts.apply`.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{
    Course, FEEDBACK_LAYOUTS_ID, FeedbackKind, Layer, ObjectKind, QuestionKind, Slide,
    scaffold::question_slide,
};
use serde_json::{Value as Json, json};

use super::question::add_try_again_layer;
use super::slide::{fresh_id_in, kind_prefix, remap_object_glues, remap_trigger};
use super::{all_group_ids, keep_valid, master_link_ids, remove_dangling_triggers, req, slide_mut};
use crate::{EngineError, Result, Session};

/// The built-in default layers, one per kind, with the layouts slide's fixed layer ids.
pub(super) fn default_layers(course: &Course) -> Result<Vec<(FeedbackKind, Layer)>> {
    let mut scratch = question_slide(
        &course.theme,
        course.slide_size,
        "scratch".to_owned(),
        QuestionKind::MultipleChoice,
        "Feedback layouts".to_owned(),
        &|_| {},
    )
    .map_err(EngineError::Invalid)?;
    add_try_again_layer(&mut scratch, &course.theme, course.slide_size);
    let mut layers = std::mem::take(&mut scratch.layers).into_iter();
    let mut out = Vec::new();
    for kind in FeedbackKind::ALL {
        let mut layer = layers
            .next()
            .ok_or_else(|| EngineError::Invalid("default feedback layers are missing".into()))?;
        layer.id = kind.layer_id().to_owned();
        out.push((kind, layer));
    }
    Ok(out)
}

/// A new layouts slide holding the built-in default for every kind.
fn default_layouts_slide(course: &Course) -> Result<Slide> {
    let mut slide = question_slide(
        &course.theme,
        course.slide_size,
        FEEDBACK_LAYOUTS_ID.to_owned(),
        QuestionKind::MultipleChoice,
        "Feedback layouts".to_owned(),
        &|_| {},
    )
    .map_err(EngineError::Invalid)?;
    slide.objects.clear();
    slide.triggers.clear();
    slide.question = None;
    slide.layers = default_layers(course)?
        .into_iter()
        .map(|(_, layer)| layer)
        .collect();
    Ok(slide)
}

/// Copy `layout` into a layer for `dest_id` on `slide`: fresh object and group ids that are
/// unique on the slide, the layer's own triggers re-pointed to the copied ids, and every
/// layer setting copied. The destination layer's current content is not counted as taken,
/// so copying the same layout again gives the same ids.
fn copy_layout(
    course: &Course,
    slide: &Slide,
    dest_id: &str,
    layout: &Layer,
    extra_taken: &BTreeSet<String>,
) -> Layer {
    let old = slide.layers.iter().find(|layer| layer.id == dest_id);
    let own: BTreeSet<&str> = old
        .map(|layer| {
            layer
                .objects
                .iter()
                .map(|o| o.id.as_str())
                .chain(layer.groups.iter().map(|g| g.id.as_str()))
                .chain(layer.objects.iter().filter_map(|o| o.group.as_deref()))
                .collect()
        })
        .unwrap_or_default();
    let mut taken: BTreeSet<String> = slide
        .local_ids()
        .filter(|id| !own.contains(id))
        .map(str::to_owned)
        .collect();
    // Plain group ids are not in `local_ids`, but a copied group must not
    // reuse one another layer (or the base layer) already uses.
    taken.extend(
        all_group_ids(slide)
            .into_iter()
            .filter(|id| !own.contains(id.as_str())),
    );
    taken.extend(extra_taken.iter().cloned());

    let mut copy = layout.clone();
    let mut object_map: BTreeMap<String, String> = BTreeMap::new();
    let mut group_map: BTreeMap<String, String> = BTreeMap::new();
    for object in &mut copy.objects {
        let new_id = fresh_id_in(kind_prefix(&object.kind), &taken);
        taken.insert(new_id.clone());
        object_map.insert(object.id.clone(), new_id.clone());
        object.id = new_id;
        if let Some(old_group) = object.group.clone() {
            let new_group = group_map
                .entry(old_group)
                .or_insert_with(|| {
                    let fresh = fresh_id_in("group", &taken);
                    taken.insert(fresh.clone());
                    fresh
                })
                .clone();
            object.group = Some(new_group);
        }
    }
    copy.dialog_label = copy
        .dialog_label
        .and_then(|id| object_map.get(&id).cloned());
    copy.dialog_description = copy
        .dialog_description
        .and_then(|id| object_map.get(&id).cloned());
    for record in &mut copy.groups {
        let new_group = group_map
            .entry(record.id.clone())
            .or_insert_with(|| {
                let fresh = fresh_id_in("group", &taken);
                taken.insert(fresh.clone());
                fresh
            })
            .clone();
        object_map.insert(record.id.clone(), new_group.clone());
        record.id = new_group;
    }
    let copied = object_map.clone();
    for object in &mut copy.objects {
        super::spotlight::remap_copied_targets(&mut object.kind, &|target| {
            copied
                .get(target)
                .or_else(|| group_map.get(target))
                .cloned()
        });
    }
    remap_object_glues(&mut copy.objects, &object_map);

    // Layer references: the layer itself, and the other kinds' layers when this slide's
    // question has them. Anything else a layout trigger names is dropped.
    let mut layer_map: BTreeMap<String, String> = BTreeMap::new();
    for kind in FeedbackKind::ALL {
        if let Some(id) = Course::feedback_layer_id(slide, kind) {
            layer_map.insert(kind.layer_id().to_owned(), id.to_owned());
        }
    }
    layer_map.insert(layout.id.clone(), dest_id.to_owned());

    let mut kept = Vec::with_capacity(copy.triggers.len());
    for mut trigger in std::mem::take(&mut copy.triggers) {
        if remap_trigger(
            &mut trigger,
            &object_map,
            &layer_map,
            course,
            None,
            Some(&layout.id),
            false,
        ) {
            // A cue on another layer only survives when that layer on this
            // slide actually has the cue; a layout can name cues the
            // destination slide's other feedback layers do not carry.
            let dangling_cue = matches!(&trigger.when, coursecraft_course::Event::TimelineReaches {
                layer: Some(target),
                cue: Some(cue_id),
                ..
            } if target != dest_id
                && slide.layer(target).is_none_or(|layer| {
                    !layer.cue_points.iter().any(|cue| &cue.id == cue_id)
                }));
            if !dangling_cue {
                kept.push(trigger);
            }
        }
    }
    copy.triggers = kept;
    copy.id = dest_id.to_owned();
    copy.name = old.map_or_else(
        || {
            FeedbackKind::from_layer_id(&layout.id).map_or_else(
                || layout.name.clone(),
                |kind| kind.generated_name().to_owned(),
            )
        },
        |layer| layer.name.clone(),
    );
    copy
}

/// The layers of `kinds` on `slide` rebuilt from the course's layouts: `(layer id, layer)`.
/// A kind with no layout or no layer on the slide is skipped.
fn rebuilt_layers(
    course: &Course,
    slide: &Slide,
    link_ids: &BTreeSet<String>,
    kinds: &[FeedbackKind],
    include_choices: bool,
) -> Vec<(FeedbackKind, Layer)> {
    let mut taken = link_ids.clone();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for &kind in kinds {
        let Some(layout) = course.feedback_layout(kind) else {
            continue;
        };
        let choices = slide
            .question
            .iter()
            .filter(|q| {
                include_choices
                    && q.feedback_mode() == coursecraft_course::FeedbackMode::ByChoice
                    && kind != FeedbackKind::TryAgain
            })
            .flat_map(|q| {
                q.choices.iter().filter_map(move |choice| {
                    let id = choice.feedback_layer.as_deref()?;
                    (choice.correct == (kind == FeedbackKind::Correct)
                        && Some(id) != q.correct_layer.as_deref()
                        && Some(id) != q.incorrect_layer.as_deref())
                    .then_some(id)
                })
            });
        for dest_id in Course::feedback_layer_id(slide, kind)
            .into_iter()
            .chain(choices)
            .filter(|id| seen.insert(*id))
        {
            if !slide.layers.iter().any(|layer| layer.id == dest_id) {
                continue;
            }
            let layer = copy_layout(course, slide, dest_id, layout, &taken);
            taken.extend(
                layer
                    .objects
                    .iter()
                    .map(|o| o.id.clone())
                    .chain(layer.groups.iter().map(|g| g.id.clone()))
                    .chain(layer.objects.iter().filter_map(|o| o.group.clone())),
            );
            out.push((kind, layer));
        }
    }
    out
}

/// Put `layer` in place of the slide's layer of the same id; true when that changed it.
fn replace_layer(slide: &mut Slide, layer: Layer) -> bool {
    match slide.layers.iter_mut().find(|l| l.id == layer.id) {
        Some(slot) if *slot != layer => {
            *slot = layer;
            true
        }
        _ => false,
    }
}

/// After a generator made default feedback layers on course slide `sid`, give the layers of
/// `kinds` the course's layout when it has one. A no-op for a course without layouts.
pub(super) fn fill_generated(s: &mut Session, sid: &str, kinds: &[FeedbackKind]) -> Result<()> {
    if s.course.feedback_layouts.is_none() {
        return Ok(());
    }
    let rebuilt = {
        let slide = s
            .course
            .slide(sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        rebuilt_layers(
            &s.course,
            slide,
            &master_link_ids(&s.course, sid),
            kinds,
            false,
        )
    };
    let slide = slide_mut(s, sid)?;
    for (_, layer) in rebuilt {
        replace_layer(slide, layer);
    }
    Ok(())
}

/// [`fill_generated`] for a slide that is not in the course yet (a new bank slide).
pub(super) fn fill_detached(course: &Course, slide: &mut Slide, kinds: &[FeedbackKind]) {
    if course.feedback_layouts.is_none() {
        return;
    }
    let rebuilt = rebuilt_layers(course, slide, &BTreeSet::new(), kinds, false);
    for (_, layer) in rebuilt {
        replace_layer(slide, layer);
    }
}

/// Whether `layer` has the same design as `layout`, ignoring ids: same settings and the same
/// objects and triggers after remapping local references.
pub(super) fn same_design(course: &Course, layer: &Layer, layout: &Layer) -> bool {
    let blank = |layer: &Layer| {
        let mut copy = layer.clone();
        copy.id = String::new();
        copy.name = String::new();
        let mut id_map = BTreeMap::new();
        for (i, object) in copy.objects.iter_mut().enumerate() {
            let norm = format!("o{i}");
            id_map.insert(object.id.clone(), norm.clone());
            object.id = norm;
            object.group = None;
        }
        copy.dialog_label = copy.dialog_label.and_then(|id| id_map.get(&id).cloned());
        copy.dialog_description = copy
            .dialog_description
            .and_then(|id| id_map.get(&id).cloned());
        let layers = BTreeMap::from([(layer.id.clone(), String::new())]);
        for trigger in &mut copy.triggers {
            if !remap_trigger(
                trigger,
                &id_map,
                &layers,
                course,
                None,
                Some(&layer.id),
                true,
            ) {
                return None;
            }
        }
        copy.groups.clear();
        Some(copy)
    };
    blank(layer).is_some_and(|design| Some(design) == blank(layout))
}

pub(super) fn feedback_layouts_init(s: &mut Session, _p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    if s.course.feedback_layouts.is_some() {
        s.skip_undo = true;
        return Ok(json!({ "created": false }));
    }
    s.course.feedback_layouts = Some(default_layouts_slide(&s.course)?);
    keep_valid(s, was_valid)?;
    Ok(json!({ "created": true }))
}

pub(super) fn feedback_layouts_reset(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "feedback_layouts.reset";
    let was_valid = s.is_playable();
    let kind: FeedbackKind = req(C, p, "kind")?;
    if s.course.feedback_layouts.is_none() {
        s.course.feedback_layouts = Some(default_layouts_slide(&s.course)?);
        keep_valid(s, was_valid)?;
        return Ok(json!({ "changed": true }));
    }
    let default = default_layers(&s.course)?
        .into_iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, layer)| layer)
        .ok_or_else(|| EngineError::Invalid("default feedback layer is missing".into()))?;
    let changed = {
        let slide = slide_mut(s, FEEDBACK_LAYOUTS_ID)?;
        if let Some(slot) = slide.layers.iter_mut().find(|l| l.id == default.id) {
            let changed = *slot != default;
            *slot = default;
            changed
        } else {
            slide.layers.push(default);
            slide.layers.sort_by_key(|layer| {
                FeedbackKind::from_layer_id(&layer.id).map_or(usize::MAX, |k| k as usize)
            });
            true
        }
    };
    if !changed {
        s.skip_undo = true;
        return Ok(json!({ "changed": false }));
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": true }))
}

pub(super) fn feedback_layouts_apply(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "feedback_layouts.apply";
    let was_valid = s.is_playable();
    let kind: FeedbackKind = req(C, p, "kind")?;
    if s.course.feedback_layout(kind).is_none() {
        return Err(EngineError::NotFound(format!(
            "the course has no {} feedback layout",
            kind.layer_id()
        )));
    }
    let ids: Vec<String> = s
        .course
        .slides()
        .chain(s.course.banks.iter().flat_map(|b| b.slides.iter()))
        .filter(|slide| slide.question.is_some())
        .map(|slide| slide.id.clone())
        .collect();
    let mut changed = 0usize;
    for sid in ids {
        let (rebuilt, removed) = {
            let Some(slide) = s.course.play_slide(&sid) else {
                continue;
            };
            let rebuilt = rebuilt_layers(
                &s.course,
                slide,
                &master_link_ids(&s.course, &sid),
                &[kind],
                true,
            );
            // What the replacement removes: the replaced layers' objects,
            // groups, timers and cue points that the copy does not bring
            // back under the same id. Other triggers (and drag targets) on
            // the slide may still name them.
            let mut removed_objects: Vec<String> = Vec::new();
            let mut removed_plain_groups: Vec<String> = Vec::new();
            let mut removed_timers: Vec<String> = Vec::new();
            let mut removed_cues: Vec<String> = Vec::new();
            for (_, layer) in &rebuilt {
                let Some(old) = slide.layers.iter().find(|l| l.id == layer.id) else {
                    continue;
                };
                let new_cues: BTreeSet<&str> =
                    layer.cue_points.iter().map(|cue| cue.id.as_str()).collect();
                for cue in &old.cue_points {
                    if !new_cues.contains(cue.id.as_str()) {
                        removed_cues.push(cue.id.clone());
                    }
                }
                for object in &old.objects {
                    let gone = layer.objects.iter().all(|o| o.id != object.id)
                        && !layer.groups.iter().any(|g| g.id == object.id);
                    if gone {
                        removed_objects.push(object.id.clone());
                        if matches!(object.kind, ObjectKind::Timer { .. }) {
                            removed_timers.push(object.id.clone());
                        }
                    }
                    if let Some(group) = &object.group
                        && layer
                            .objects
                            .iter()
                            .all(|o| o.group.as_deref() != Some(group.as_str()))
                        && !removed_plain_groups.contains(group)
                    {
                        removed_plain_groups.push(group.clone());
                    }
                }
                for group in &old.groups {
                    if layer.groups.iter().all(|g| g.id != group.id)
                        && !removed_objects.contains(&group.id)
                    {
                        removed_objects.push(group.id.clone());
                    }
                }
            }
            (
                rebuilt,
                (
                    removed_objects,
                    removed_plain_groups,
                    removed_timers,
                    removed_cues,
                ),
            )
        };
        let slide = slide_mut(s, &sid)?;
        let mut changed_here = false;
        for (_, layer) in rebuilt {
            if replace_layer(slide, layer) {
                changed += 1;
                changed_here = true;
            }
        }
        if changed_here {
            let (removed_objects, removed_plain_groups, removed_timers, removed_cues) = removed;
            for object in slide
                .objects
                .iter_mut()
                .chain(slide.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
            {
                if let Some(drag) = object.drag.as_mut() {
                    drag.targets
                        .retain(|target| !removed_objects.contains(target));
                }
            }
            if was_valid {
                let mut needles: Vec<String> = Vec::new();
                for id in removed_objects.iter().chain(removed_plain_groups.iter()) {
                    needles.push(format!("object {id:?} is not on slide"));
                }
                for group in &removed_plain_groups {
                    needles.push(format!("group {group:?} on slide"));
                }
                for timer in &removed_timers {
                    needles.push(format!(
                        "variable {:?} does not exist",
                        coursecraft_course::timer_remaining_variable(timer)
                    ));
                }
                for cue in &removed_cues {
                    needles.push(format!("cue {cue:?} is not defined"));
                }
                // One pass removes every trigger validation reports now;
                // repeat, because a trigger's second dangling reference is
                // only reported once the first is gone.
                let mut passes = 0usize;
                while passes < 100 && remove_dangling_triggers(s, &sid, &needles) > 0 {
                    passes += 1;
                }
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
        return Ok(json!({ "changed": 0 }));
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

/// How many question layers `feedback_layouts.apply` would change for `kind`.
#[must_use]
pub fn apply_count(course: &Course, kind: FeedbackKind) -> usize {
    if course.feedback_layout(kind).is_none() {
        return 0;
    }
    course
        .slides()
        .chain(course.banks.iter().flat_map(|b| b.slides.iter()))
        .filter(|slide| slide.question.is_some())
        .map(|slide| {
            let link = master_link_ids(course, &slide.id);
            rebuilt_layers(course, slide, &link, &[kind], true)
                .into_iter()
                .filter(|(_, layer)| slide.layers.iter().any(|l| l.id == layer.id && l != layer))
                .count()
        })
        .sum()
}
