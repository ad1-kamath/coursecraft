//! Slide layer commands.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{
    Action, Condition, Course, Event, Layer, LayerPresentation, MAX_HIDDEN_BASE_OBJECTS, Object,
    ObjectKind, RevisitMode, SeekMode, Slide, TimelineTarget, Trigger, ValueSource,
};
use serde_json::{Value as Json, json};

use super::{
    MAX_DURATION_MS, all_former_group_ids, all_group_ids, bad, fresh_id, fresh_id_in, keep_valid,
    kind_prefix, layer_mut, obj, opt, remap_trigger, req, slide_mut, text, validate_id,
};
use crate::{EngineError, Result, Session};

pub(super) fn layer_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "layer.add";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: Option<String> = opt(C, p, "id")?;
    let name: Option<String> = opt(C, p, "name")?;
    let slide = slide_mut(s, &sid)?;
    let id = match id {
        Some(custom) => {
            validate_id(C, &custom)?;
            if slide.local_ids().any(|existing| existing == custom) {
                return Err(EngineError::Invalid(format!(
                    "layer id {custom:?} already exists on slide {sid:?}"
                )));
            }
            custom
        }
        None => fresh_id("layer", slide.local_ids()),
    };
    let name = text(
        C,
        name.unwrap_or_else(|| format!("Layer {}", slide.layers.len() + 1)),
        "name",
    )?;
    if name.trim().is_empty() {
        return Err(bad(C, "name is empty"));
    }
    slide.layers.push(Layer {
        id: id.clone(),
        name,
        duration_ms: 5000,
        objects: Vec::new(),
        triggers: Vec::new(),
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
    });
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

/// `None` when absent (keep unchanged), `Some(None)` for `null` or a blank
/// string (clear), and `Some(Some(value))` for a non-empty string.
fn optional_nullable_id(
    cmd: &str,
    map: &serde_json::Map<String, Json>,
    key: &str,
) -> Result<Option<Option<String>>> {
    match map.get(key) {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(Json::String(s)) if s.trim().is_empty() => Ok(Some(None)),
        Some(Json::String(s)) => Ok(Some(Some(text(cmd, s.clone(), key)?))),
        Some(_) => Err(bad(cmd, format!("`{key}`: expected string or null"))),
    }
}

pub(super) fn layer_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "layer.update";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let lid: String = req(C, p, "layer")?;
    let name: Option<String> = opt(C, p, "name")?;
    let duration_ms: Option<u32> = opt(C, p, "duration_ms")?;
    let hide_other_layers: Option<bool> = opt(C, p, "hide_other_layers")?;
    let pause_base_timeline: Option<bool> = opt(C, p, "pause_base_timeline")?;
    let prevent_base_clicks: Option<bool> = opt(C, p, "prevent_base_clicks")?;
    let hide_base_objects: Option<bool> = opt(C, p, "hide_base_objects")?;
    let hidden_base_objects: Option<Vec<String>> = opt(C, p, "hidden_base_objects")?;
    let hide_when_timeline_ends: Option<bool> = opt(C, p, "hide_when_timeline_ends")?;
    let allow_seek: Option<SeekMode> = opt(C, p, "allow_seek")?;
    let revisit: Option<RevisitMode> = opt(C, p, "revisit")?;
    let presentation: Option<LayerPresentation> = opt(C, p, "presentation")?;
    let map = obj(C, p)?;
    let dialog_label = optional_nullable_id(C, map, "dialog_label")?;
    let dialog_description = optional_nullable_id(C, map, "dialog_description")?;

    let hidden_base_objects = if let Some(ids) = hidden_base_objects {
        if ids.len() > MAX_HIDDEN_BASE_OBJECTS {
            return Err(bad(
                C,
                format!("hidden_base_objects has more than {MAX_HIDDEN_BASE_OBJECTS} entries"),
            ));
        }
        Some(dedupe_hidden_base_objects(C, ids, "hidden_base_objects")?)
    } else {
        None
    };

    let slide = slide_mut(s, &sid)?;
    let layer = layer_mut(slide, &lid)?;
    if let Some(n) = name {
        let n = text(C, n, "name")?;
        if n.trim().is_empty() {
            return Err(bad(C, "name is empty"));
        }
        layer.name = n;
    }
    if let Some(ms) = duration_ms {
        if ms > MAX_DURATION_MS {
            return Err(bad(C, "duration is longer than 24 hours"));
        }
        layer.duration_ms = ms;
    }
    if let Some(v) = hide_other_layers {
        layer.hide_other_layers = v;
    }
    if let Some(v) = pause_base_timeline {
        layer.pause_base_timeline = v;
    }
    if let Some(v) = prevent_base_clicks {
        layer.prevent_base_clicks = v;
    }
    if let Some(v) = hide_base_objects {
        layer.hide_base_objects = v;
    }
    if let Some(v) = hidden_base_objects {
        layer.hidden_base_objects = v;
    }
    if let Some(v) = hide_when_timeline_ends {
        layer.hide_when_timeline_ends = v;
    }
    if let Some(v) = allow_seek {
        layer.allow_seek = v;
    }
    if let Some(v) = revisit {
        layer.revisit = v;
    }
    if let Some(v) = presentation {
        layer.presentation = v;
    }
    if let Some(v) = dialog_label {
        layer.dialog_label = v;
    }
    if let Some(v) = dialog_description {
        layer.dialog_description = v;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn layer_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "layer.delete";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let lid: String = req(C, p, "layer")?;
    let slide = slide_mut(s, &sid)?;
    let (deleted_oids, deleted_timers, deleted_gids): (Vec<String>, Vec<String>, Vec<String>) =
        slide
            .layers
            .iter()
            .find(|l| l.id == lid)
            .map(|l| {
                (
                    l.objects.iter().map(|o| o.id.clone()).collect(),
                    l.objects
                        .iter()
                        .filter(|o| matches!(o.kind, coursecraft_course::ObjectKind::Timer { .. }))
                        .map(|o| o.id.clone())
                        .collect(),
                    l.groups.iter().map(|g| g.id.clone()).collect(),
                )
            })
            .unwrap_or_default();
    let before = slide.layers.len();
    slide.layers.retain(|l| l.id != lid);
    if slide.layers.len() == before {
        return Err(EngineError::NotFound(format!(
            "layer {lid:?} is not on slide {sid:?}"
        )));
    }
    // A drop target on the deleted layer is no longer a target, and a question
    // no longer shows the layer as its feedback.
    let slide = slide_mut(s, &sid)?;
    for object in slide
        .objects
        .iter_mut()
        .chain(slide.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
    {
        if let Some(drag) = object.drag.as_mut() {
            drag.targets.retain(|target| !deleted_oids.contains(target));
        }
    }
    if let Some(question) = slide.question.as_mut() {
        for feedback in [
            &mut question.correct_layer,
            &mut question.incorrect_layer,
            &mut question.try_again_layer,
        ] {
            if feedback.as_deref() == Some(lid.as_str()) {
                *feedback = None;
            }
        }
        question.object_feedback.retain(|entry| entry.layer != lid);
    }
    // Triggers that show, hide or start from the layer (or reference objects on it) go with it.
    let mut gone = super::object_states::GoneRefs::default();
    gone.ids.insert(lid.clone());
    gone.ids.extend(deleted_oids.iter().cloned());
    gone.ids.extend(deleted_gids.iter().cloned());
    for timer in &deleted_timers {
        gone.variables
            .insert(coursecraft_course::timer_remaining_variable(timer));
    }
    let removed = super::object_states::remove_triggers_naming(s, &sid, &gone);
    keep_valid(s, was_valid)?;
    Ok(json!({ "removed_triggers": removed }))
}

pub(super) fn layer_move(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "layer.move";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let lid: String = req(C, p, "layer")?;
    let to: usize = req(C, p, "to")?;

    let slide = slide_mut(s, &sid)?;
    let Some(pos) = slide.layers.iter().position(|l| l.id == lid) else {
        return Err(EngineError::NotFound(format!(
            "layer {lid:?} is not on slide {sid:?}"
        )));
    };
    // `slide.layers` runs back to front: index 0 is the backmost layer.
    let last = slide.layers.len().saturating_sub(1);
    let at = to.min(last);
    if at == pos {
        s.skip_undo = true;
        return Ok(Json::Null);
    }
    let layer = slide.layers.remove(pos);
    slide.layers.insert(at.min(slide.layers.len()), layer);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// A name for a duplicated layer: `<name> copy`, then `<name> copy 2`, …
fn copied_layer_name(slide: &Slide, name: &str) -> String {
    let first = format!("{name} copy");
    if !slide.layers.iter().any(|layer| layer.name == first) {
        return first;
    }
    for n in 2u64..=u32::MAX as u64 {
        let candidate = format!("{name} copy {n}");
        if !slide.layers.iter().any(|layer| layer.name == candidate) {
            return candidate;
        }
    }
    first
}

pub(super) fn layer_duplicate(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "layer.duplicate";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let lid: String = req(C, p, "layer")?;

    // Build the copy against the slide as it is now, then insert it directly in
    // front of its source (a higher index is closer to the front).
    let (mut copy, insert_at, name, object_map, copied_map, layer_map, slide_id) = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let (mut copy, index) = slide
            .layers
            .iter()
            .enumerate()
            .find(|(_, layer)| layer.id == lid)
            .map(|(index, layer)| (layer.clone(), index))
            .ok_or_else(|| {
                EngineError::NotFound(format!("layer {lid:?} is not on slide {sid:?}"))
            })?;

        let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
        taken.extend(all_group_ids(slide));
        taken.extend(all_former_group_ids(slide));
        let new_layer_id = fresh_id_in("layer", &taken);
        taken.insert(new_layer_id.clone());

        // References to anything outside the copy stay pointed at the same ids.
        let mut object_map: BTreeMap<String, String> = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
            .map(|object| (object.id.clone(), object.id.clone()))
            .collect();
        let mut group_map: BTreeMap<String, String> = BTreeMap::new();
        let mut copied_map: BTreeMap<String, String> = BTreeMap::new();
        for object in &mut copy.objects {
            let new_id = fresh_id_in(kind_prefix(&object.kind), &taken);
            taken.insert(new_id.clone());
            object_map.insert(object.id.clone(), new_id.clone());
            copied_map.insert(object.id.clone(), new_id.clone());
            object.id = new_id;
            object.former_group = None;
            if let Some(old_group) = object.group.clone() {
                let new_group = group_map.entry(old_group).or_insert_with(|| {
                    let fresh = fresh_id_in("group", &taken);
                    taken.insert(fresh.clone());
                    fresh
                });
                object.group = Some(new_group.clone());
            }
        }
        // Group records carry the group's id too: give them the copy's ids, and
        // let triggers inside the copy that name an interactive group follow.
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
        // A spotlight in the copy follows the copies of its objects and groups.
        for object in &mut copy.objects {
            super::spotlight::remap_copied_targets(&mut object.kind, &|target| {
                copied_map
                    .get(target)
                    .or_else(|| group_map.get(target))
                    .cloned()
            });
        }

        let mut layer_map: BTreeMap<String, String> = slide
            .layers
            .iter()
            .map(|layer| (layer.id.clone(), layer.id.clone()))
            .collect();
        layer_map.insert(lid.clone(), new_layer_id.clone());

        let name = copied_layer_name(slide, &copy.name);
        (
            copy,
            index.saturating_add(1),
            name,
            object_map,
            copied_map,
            layer_map,
            slide.id.clone(),
        )
    };

    remap_layer_object_refs(&mut copy.objects, &copied_map);
    let mut kept = Vec::with_capacity(copy.triggers.len());
    for mut trigger in std::mem::take(&mut copy.triggers) {
        if remap_trigger(
            &mut trigger,
            &object_map,
            &layer_map,
            &s.course,
            None,
            Some(&lid),
            false,
        ) {
            kept.push(trigger);
        }
    }
    copy.triggers = kept;
    copy.dialog_label = copy
        .dialog_label
        .and_then(|id| copied_map.get(&id).cloned());
    copy.dialog_description = copy
        .dialog_description
        .and_then(|id| copied_map.get(&id).cloned());
    let new_id = layer_map
        .get(&lid)
        .cloned()
        .ok_or_else(|| EngineError::NotFound(format!("layer {lid:?} disappeared")))?;
    copy.id = new_id.clone();
    copy.name = name;

    let slide = slide_mut(s, &slide_id)?;
    let at = insert_at.min(slide.layers.len());
    slide.layers.insert(at, copy);
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": new_id }))
}

/// Paste a copied layer onto a target slide with fresh ids, keeping any triggers
/// that point at objects not on the target slide so Trigger Problems flags them.
pub(super) fn layer_paste(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "layer.paste";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let mut copy: Layer = req(C, p, "layer")?;
    let source_slide: Option<String> = opt(C, p, "source_slide")?;

    if s.course.master(&sid).is_some() {
        return Err(bad(C, "a master has no layers"));
    }
    if s.course.slide(&sid).is_none() {
        return Err(EngineError::NotFound(format!(
            "slide {sid:?} does not exist"
        )));
    }
    if copy.objects.len() > 500
        || copy.triggers.len() > 1000
        || copy.groups.len() > 500
        || copy.cue_points.len() > 500
        || copy.hidden_base_objects.len() > MAX_HIDDEN_BASE_OBJECTS
    {
        return Err(bad(C, "clipboard payload is too large"));
    }
    copy.name = text(C, copy.name, "layer.name")?;
    if copy.name.trim().is_empty() {
        return Err(bad(C, "layer.name is empty"));
    }
    copy.hidden_base_objects = dedupe_hidden_base_objects(
        C,
        std::mem::take(&mut copy.hidden_base_objects),
        "layer.hidden_base_objects",
    )?;
    if source_slide
        .as_deref()
        .is_some_and(|src| src != sid.as_str())
    {
        copy.hidden_base_objects.clear();
    }
    if copy.duration_ms > MAX_DURATION_MS {
        return Err(bad(C, "duration_ms exceeds maximum"));
    }
    for object in &copy.objects {
        let frame = object.frame;
        if ![frame.x, frame.y, frame.w, frame.h]
            .iter()
            .all(|value| value.is_finite())
            || frame.w <= 0.0
            || frame.h <= 0.0
            || frame.x.abs() > 100_000.0
            || frame.y.abs() > 100_000.0
            || frame.w > 100_000.0
            || frame.h > 100_000.0
        {
            return Err(bad(
                C,
                "object frame values must be finite, positive and within ±100000",
            ));
        }
        if object.placeholder.is_some() {
            return Err(bad(C, "placeholders cannot be pasted onto a layer"));
        }
    }

    let (new_layer_id, name, copied_map, group_map, internal_objects) = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
        taken.extend(all_group_ids(slide));
        taken.extend(all_former_group_ids(slide));
        taken.extend(super::master_link_ids(&s.course, &sid));
        taken.insert(copy.id.clone());
        taken.extend(copy.objects.iter().map(|object| object.id.clone()));
        taken.extend(
            copy.objects
                .iter()
                .filter_map(|object| object.group.clone()),
        );
        taken.extend(copy.groups.iter().map(|group| group.id.clone()));

        let new_layer_id = fresh_id_in("layer", &taken);
        taken.insert(new_layer_id.clone());

        let mut copied_map: BTreeMap<String, String> = BTreeMap::new();
        let mut group_map: BTreeMap<String, String> = BTreeMap::new();
        let mut internal_objects: BTreeMap<String, String> = BTreeMap::new();

        for object in &mut copy.objects {
            let new_id = fresh_id_in(kind_prefix(&object.kind), &taken);
            taken.insert(new_id.clone());
            copied_map.insert(object.id.clone(), new_id.clone());
            internal_objects.insert(object.id.clone(), new_id.clone());
            object.id = new_id;
            object.former_group = None;
            object.place = None;
            if let Some(old_group) = object.group.clone() {
                let new_group = group_map.entry(old_group).or_insert_with(|| {
                    let fresh = fresh_id_in("group", &taken);
                    taken.insert(fresh.clone());
                    fresh
                });
                object.group = Some(new_group.clone());
            }
        }
        for record in &mut copy.groups {
            let new_group = group_map
                .entry(record.id.clone())
                .or_insert_with(|| {
                    let fresh = fresh_id_in("group", &taken);
                    taken.insert(fresh.clone());
                    fresh
                })
                .clone();
            internal_objects.insert(record.id.clone(), new_group.clone());
            record.id = new_group;
        }
        for object in &mut copy.objects {
            super::spotlight::remap_copied_targets(&mut object.kind, &|target| {
                copied_map
                    .get(target)
                    .or_else(|| group_map.get(target))
                    .cloned()
            });
        }
        let name = if slide.layers.iter().any(|layer| layer.name == copy.name) {
            copied_layer_name(slide, &copy.name)
        } else {
            copy.name.clone()
        };
        (new_layer_id, name, copied_map, group_map, internal_objects)
    };

    let _ = &group_map;
    remap_layer_object_refs(&mut copy.objects, &copied_map);
    let old_layer_id = copy.id.clone();
    for trigger in &mut copy.triggers {
        remap_pasted_layer_trigger(trigger, &internal_objects, &old_layer_id, &new_layer_id);
    }
    copy.dialog_label = copy
        .dialog_label
        .map(|id| copied_map.get(&id).cloned().unwrap_or(id));
    copy.dialog_description = copy
        .dialog_description
        .map(|id| copied_map.get(&id).cloned().unwrap_or(id));
    copy.id = new_layer_id.clone();
    copy.name = name;

    let new_layer_index = {
        let slide = slide_mut(s, &sid)?;
        slide.layers.push(copy);
        slide.layers.len().saturating_sub(1)
    };

    let missing_triggers = validate_pasted_layer(s, &sid, new_layer_index, was_valid)?;

    Ok(json!({
        "id": new_layer_id,
        "missing_triggers": missing_triggers,
    }))
}

fn slide_path_prefix(course: &Course, slide_id: &str) -> Option<String> {
    course
        .scenes
        .iter()
        .enumerate()
        .find_map(|(si, scene)| {
            scene
                .slides
                .iter()
                .position(|s| s.id == slide_id)
                .map(|li| format!("/scenes/{si}/slides/{li}"))
        })
        .or_else(|| {
            course.banks.iter().enumerate().find_map(|(bi, bank)| {
                bank.slides
                    .iter()
                    .position(|s| s.id == slide_id)
                    .map(|si| format!("/banks/{bi}/slides/{si}"))
            })
        })
        .or_else(|| {
            course
                .feedback_layouts
                .as_ref()
                .filter(|s| s.id == slide_id)
                .map(|_| "/feedback_layouts".to_owned())
        })
}

fn dedupe_hidden_base_objects(cmd: &str, ids: Vec<String>, field: &str) -> Result<Vec<String>> {
    let mut seen = BTreeSet::new();
    let mut deduped = Vec::with_capacity(ids.len());
    for id in ids {
        let id = text(cmd, id, field)?;
        if id.trim().is_empty() {
            return Err(bad(cmd, format!("{field} entry is empty")));
        }
        if seen.insert(id.clone()) {
            deduped.push(id);
        }
    }
    Ok(deduped)
}

/// Remap internal object references (`start_glue`, `end_glue`, `panel`, `drag.targets`)
/// for objects on a duplicated or pasted layer while keeping external references
/// (such as drag targets pointing to base-slide or missing cross-slide objects) intact.
/// Post-command connector re-routing still enforces the same-owner glue rule.
fn remap_layer_object_refs(objects: &mut [Object], copied_map: &BTreeMap<String, String>) {
    for object in objects {
        if let ObjectKind::Path { path } = &mut object.kind {
            for glue in [&mut path.start_glue, &mut path.end_glue]
                .into_iter()
                .flatten()
            {
                if let Some(new_id) = copied_map.get(&glue.object) {
                    glue.object = new_id.clone();
                }
            }
        }
        if let Some(panel) = object.panel.as_deref()
            && let Some(new_id) = copied_map.get(panel)
        {
            object.panel = Some(new_id.clone());
        }
        if let Some(drag) = object.drag.as_mut() {
            for id in &mut drag.targets {
                if let Some(new_id) = copied_map.get(id.as_str()) {
                    *id = new_id.clone();
                }
            }
        }
    }
}

fn validate_pasted_layer(
    s: &mut Session,
    slide_id: &str,
    layer_index: usize,
    was_valid: bool,
) -> Result<usize> {
    let layer_prefix = slide_path_prefix(&s.course, slide_id)
        .map(|slide_prefix| format!("{slide_prefix}/layers/{layer_index}"));
    let layer_subprefix = layer_prefix.as_deref().map(|p| format!("{p}/"));
    let trigger_prefix = layer_prefix.as_deref().map(|p| format!("{p}/triggers/"));
    let objects_prefix = layer_prefix.as_deref().map(|p| format!("{p}/objects/"));
    let mut bad_indices = BTreeSet::new();
    let mut has_missing_refs = false;
    for issue in s.course.validate() {
        if issue.severity != coursecraft_course::Severity::Error {
            continue;
        }
        let is_missing_ref = coursecraft_course::is_missing_slide_reference_issue(&issue);
        if is_missing_ref
            && let Some(prefix) = &trigger_prefix
            && let Some(rest) = issue.path.strip_prefix(prefix)
            && let Some(seg) = rest.split('/').next()
            && !seg.is_empty()
            && seg.bytes().all(|b| b.is_ascii_digit())
        {
            bad_indices.insert(seg.to_owned());
        } else if is_missing_ref
            && let Some(prefix) = &objects_prefix
            && issue.path.starts_with(prefix)
            && issue.path.contains("/drag/targets/")
        {
            has_missing_refs = true;
        } else if was_valid
            || layer_prefix.as_deref() == Some(issue.path.as_str())
            || layer_subprefix
                .as_deref()
                .is_some_and(|p| issue.path.starts_with(p))
        {
            return Err(EngineError::Invalid(format!(
                "{} ({})",
                issue.message, issue.path
            )));
        }
    }
    let missing_triggers = bad_indices.len();
    if was_valid && missing_triggers == 0 && !has_missing_refs {
        s.mark_validated_valid();
    }
    Ok(missing_triggers)
}

fn remap_id_in_place(id: &mut String, internal_objects: &BTreeMap<String, String>) {
    if let Some(new_id) = internal_objects.get(id.as_str()) {
        *id = new_id.clone();
    }
}

fn remap_layer_id_in_place(id: &mut String, old_layer_id: &str, new_layer_id: &str) {
    if id == old_layer_id {
        *id = new_layer_id.to_owned();
    }
}

fn remap_timer_variable_in_place(name: &mut String, internal_objects: &BTreeMap<String, String>) {
    if let Some(timer) = coursecraft_course::timer_id_for_remaining_variable(name)
        && let Some(new_id) = internal_objects.get(timer)
    {
        *name = coursecraft_course::timer_remaining_variable(new_id);
    }
}

fn remap_pasted_condition(condition: &mut Condition, internal_objects: &BTreeMap<String, String>) {
    match condition {
        Condition::All(list) | Condition::Any(list) => {
            for inner in list {
                remap_pasted_condition(inner, internal_objects);
            }
        }
        Condition::Not(inner) => remap_pasted_condition(inner, internal_objects),
        Condition::Compare {
            variable, value, ..
        } => {
            remap_timer_variable_in_place(variable, internal_objects);
            if let ValueSource::Variable { variable } = value {
                remap_timer_variable_in_place(variable, internal_objects);
            }
        }
        Condition::ObjectState { object, .. } => remap_id_in_place(object, internal_objects),
    }
}

/// Remap internal object/group/layer references on a pasted layer's trigger
/// without dropping references to objects or layers outside the pasted layer.
fn remap_pasted_layer_trigger(
    trigger: &mut Trigger,
    internal_objects: &BTreeMap<String, String>,
    old_layer_id: &str,
    new_layer_id: &str,
) {
    match &mut trigger.when {
        Event::TimelineStarts { layer }
        | Event::TimelineEnds { layer }
        | Event::TimelineReaches { layer, .. } => {
            if let Some(id) = layer {
                remap_layer_id_in_place(id, old_layer_id, new_layer_id);
            }
        }
        Event::Click { object }
        | Event::DoubleClick { object }
        | Event::ClickOutside { object }
        | Event::HoverStart { object, .. }
        | Event::HoverEnd { object }
        | Event::MarkerOpened { object }
        | Event::MarkerClosed { object }
        | Event::MediaEnds { object }
        | Event::CueReached { object, .. }
        | Event::StateChanges { object, .. }
        | Event::AnimationCompletes { object, .. } => {
            remap_id_in_place(object, internal_objects);
        }
        Event::VariableChanges { variable } => {
            remap_timer_variable_in_place(variable, internal_objects);
        }
        Event::KeyPressed {
            object: Some(object),
            ..
        } => remap_id_in_place(object, internal_objects),
        Event::DroppedOn { object, target } => {
            remap_id_in_place(object, internal_objects);
            remap_id_in_place(target, internal_objects);
        }
        Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } => {
            remap_id_in_place(a, internal_objects);
            remap_id_in_place(b, internal_objects);
        }
        Event::TimerEnds { timer } => remap_id_in_place(timer, internal_objects),
        Event::KeyPressed { object: None, .. } | Event::Submit | Event::ChoiceSelected { .. } => {}
    }

    match &mut trigger.action {
        Action::ShowLayer { layer } => remap_layer_id_in_place(layer, old_layer_id, new_layer_id),
        Action::HideLayer { layer: Some(id) } => {
            remap_layer_id_in_place(id, old_layer_id, new_layer_id);
        }
        Action::PlayMedia { object }
        | Action::PauseMedia { object }
        | Action::ToggleMedia { object }
        | Action::StopMedia { object }
        | Action::ChangeState { object, .. }
        | Action::StartTimer { timer: object }
        | Action::PauseTimer { timer: object }
        | Action::ResetTimer { timer: object }
        | Action::MoveOnPath { object, .. }
        | Action::MoveToStart { object, .. }
        | Action::Emphasize { object, .. } => remap_id_in_place(object, internal_objects),
        Action::SetVariable {
            variable, value, ..
        } => {
            remap_timer_variable_in_place(variable, internal_objects);
            if let Some(ValueSource::Variable { variable }) = value {
                remap_timer_variable_in_place(variable, internal_objects);
            }
        }
        Action::PauseTimeline {
            timeline: Some(TimelineTarget::Layer(id)),
        }
        | Action::ResumeTimeline {
            timeline: Some(TimelineTarget::Layer(id)),
        } => remap_layer_id_in_place(id, old_layer_id, new_layer_id),
        Action::HideLayer { layer: None }
        | Action::PauseTimeline {
            timeline: None | Some(TimelineTarget::Slide),
        }
        | Action::ResumeTimeline {
            timeline: None | Some(TimelineTarget::Slide),
        }
        | Action::JumpToSlide { .. }
        | Action::SubmitQuestion
        | Action::SubmitResults
        | Action::RetryQuiz
        | Action::ReviewQuiz
        | Action::ExitReview
        | Action::PrintSlide
        | Action::CompleteCourse { .. }
        | Action::ExitCourse
        | Action::RestartCourse
        | Action::OpenUrl { .. }
        | Action::RunJavaScript { .. }
        | Action::LightboxSlide { .. }
        | Action::CloseLightbox => {}
    }

    if let Some(condition) = &mut trigger.condition {
        remap_pasted_condition(condition, internal_objects);
    }
}
