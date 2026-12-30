//! Object state, state extra, delete, animation, and motion-path commands.

use std::collections::BTreeSet;

use coursecraft_course::{
    Action, Animation, Condition, Easing, Event, MAX_MOTION_REPEAT, MOTION_PRESET_SIZE,
    MOTION_PRESET_SIZE_RANGE, MOTION_SPEED_RANGE, MotionControls, MotionPath, MotionPathClock,
    MotionPathRestart, MotionPreset, MotionShape, ObjectKind, Point, Slide, SlideTarget, StateDef,
    TimelineTarget, Trigger, ValueSource,
};
use serde_json::{Value as Json, json};

use super::{bad, find_object_mut, keep_valid, obj, opt, req, slide_mut};
use crate::{EngineError, Result, Session};

pub(super) fn validate_state_name(cmd: &str, raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(bad(cmd, "state name cannot be empty"));
    }
    if trimmed.chars().count() > coursecraft_course::MAX_STATE_NAME_CHARS {
        return Err(bad(
            cmd,
            format!(
                "state name cannot exceed {} characters",
                coursecraft_course::MAX_STATE_NAME_CHARS
            ),
        ));
    }
    if trimmed.eq_ignore_ascii_case("normal") {
        return Err(bad(cmd, "`normal` is built in and cannot be redefined"));
    }
    if trimmed.eq_ignore_ascii_case("hidden") {
        return Err(bad(
            cmd,
            "`hidden` is built in and needs no state definition",
        ));
    }
    Ok(trimmed.to_owned())
}

fn next_copy_state_name(base: &str, existing: &[StateDef]) -> String {
    let taken: BTreeSet<&str> = existing.iter().map(|s| s.name.as_str()).collect();
    let max_chars = coursecraft_course::MAX_STATE_NAME_CHARS;
    for n in 1usize.. {
        let suffix = if n == 1 {
            " copy".to_owned()
        } else {
            format!(" copy {n}")
        };
        let suffix_chars = suffix.chars().count();
        let max_base = max_chars.saturating_sub(suffix_chars);
        let prefix: String = base.chars().take(max_base).collect();
        let candidate = format!("{prefix}{suffix}");
        if !taken.contains(candidate.as_str()) {
            return candidate;
        }
    }
    format!("{base} copy")
}

fn rewrite_state_in_condition(cond: &mut Condition, oid: &str, from: &str, to: &str) {
    match cond {
        Condition::All(list) | Condition::Any(list) => {
            for item in list {
                rewrite_state_in_condition(item, oid, from, to);
            }
        }
        Condition::Not(inner) => rewrite_state_in_condition(inner, oid, from, to),
        Condition::ObjectState { object, state, .. } if object == oid && state == from => {
            *state = to.to_owned();
        }
        Condition::ObjectState { .. }
        | Condition::ObjectVisited { .. }
        | Condition::Compare { .. } => {}
    }
}

fn rewrite_state_in_triggers(triggers: &mut [Trigger], oid: &str, from: &str, to: &str) {
    for trigger in triggers {
        if let Event::StateChanges {
            object,
            to: Some(state),
        } = &mut trigger.when
            && object == oid
            && state == from
        {
            *state = to.to_owned();
        }
        if let Action::ChangeState { object, state } = &mut trigger.action
            && object == oid
            && state == from
        {
            *state = to.to_owned();
        }
        if let Some(cond) = &mut trigger.condition {
            rewrite_state_in_condition(cond, oid, from, to);
        }
    }
}

// StateDef deserialization clamps frames. Check the input first, as patch_state
// does, so a number that overflows f32 cannot silently change on creation.
pub(super) fn check_frame_input(cmd: &str, state: &Json) -> Result<()> {
    if let Some(frame) = state.get("frame")
        && ["x", "y", "w", "h"].iter().any(|key| {
            frame
                .get(key)
                .and_then(Json::as_f64)
                .is_some_and(|n| !(n as f32).is_finite())
        })
    {
        return Err(bad(cmd, "frame values must be finite"));
    }
    Ok(())
}

pub(super) fn object_add_state(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.add_state";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    check_frame_input(C, &p["state"])?;
    let mut state: StateDef = req(C, p, "state")?;
    state.name = validate_state_name(C, &state.name)?;
    super::state_checks::validate_state_def(C, &state)?;
    let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    if obj.states.len() >= coursecraft_course::MAX_STATES_PER_OBJECT {
        return Err(bad(
            C,
            format!(
                "an object may have at most {} states",
                coursecraft_course::MAX_STATES_PER_OBJECT
            ),
        ));
    }
    if obj
        .states
        .iter()
        .any(|existing| existing.name == state.name)
    {
        return Err(bad(C, format!("state {:?} already exists", state.name)));
    }
    obj.states.push(state);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_update_state(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.update_state";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    check_frame_input(C, &p["state"])?;
    let state: StateDef = req(C, p, "state")?;
    super::state_checks::validate_state_def(C, &state)?;

    let slide = slide_mut(s, &sid)?;
    let obj = find_object_mut(slide, &oid)?;
    let target = obj
        .states
        .iter_mut()
        .find(|s| s.name == state.name)
        .ok_or_else(|| {
            EngineError::NotFound(format!(
                "state {:?} not found on object {oid:?}",
                state.name
            ))
        })?;
    *target = state;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

fn patch_opt<T: serde::de::DeserializeOwned>(
    cmd: &str,
    map: &serde_json::Map<String, Json>,
    key: &str,
    dst: &mut Option<T>,
) -> Result<()> {
    let Some(val) = map.get(key) else {
        return Ok(());
    };
    if val.is_null() {
        *dst = None;
    } else {
        *dst = Some(
            serde_json::from_value(val.clone())
                .map_err(|e| EngineError::Invalid(format!("{cmd}: invalid {key}: {e}")))?,
        );
    }
    Ok(())
}

fn patch_nullable<T: serde::de::DeserializeOwned>(
    cmd: &str,
    map: &serde_json::Map<String, Json>,
    key: &str,
    clear_key: &str,
    dst: &mut Option<T>,
    clear_dst: &mut bool,
) -> Result<()> {
    if let Some(val) = map.get(key) {
        if val.is_null() {
            *dst = None;
            *clear_dst = false;
        } else {
            *dst = Some(
                serde_json::from_value(val.clone())
                    .map_err(|e| EngineError::Invalid(format!("{cmd}: invalid {key}: {e}")))?,
            );
            *clear_dst = false;
        }
    }
    if let Some(clear_val) = map.get(clear_key) {
        let flag = clear_val
            .as_bool()
            .ok_or_else(|| EngineError::Invalid(format!("{cmd}: {clear_key} must be a boolean")))?;
        *clear_dst = flag;
        if flag {
            *dst = None;
        }
    }
    Ok(())
}

pub(super) fn object_patch_state(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.patch_state";
    const ALLOWED_KEYS: &[&str] = &[
        "fill",
        "text",
        "description",
        "src",
        "fill_style",
        "clear_fill_style",
        "outline",
        "clear_outline",
        "text_style",
        "runs",
        "paragraphs",
        "autofit",
        "opacity",
        "shadow",
        "clear_shadow",
        "glow",
        "clear_glow",
        "crop",
        "clear_crop",
        "image_shape",
        "clear_image_shape",
        "rotation",
        "flip_h",
        "flip_v",
        "scale",
        "frame",
    ];
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let name: String = req(C, p, "name")?;
    let reset_all: bool = opt(C, p, "reset_all")?.unwrap_or(false);
    let patch_val: Option<Json> = opt(C, p, "patch")?;
    let empty_map = serde_json::Map::new();
    let patch_map = match &patch_val {
        Some(v) => v
            .as_object()
            .ok_or_else(|| EngineError::Invalid(format!("{C}: patch must be a JSON object")))?,
        None => &empty_map,
    };

    for k in patch_map.keys() {
        if !ALLOWED_KEYS.contains(&k.as_str()) {
            return Err(EngineError::Invalid(format!(
                "{C}: unknown patch field {k:?}"
            )));
        }
    }
    for (field_key, clear_key) in [
        ("fill_style", "clear_fill_style"),
        ("outline", "clear_outline"),
        ("shadow", "clear_shadow"),
        ("glow", "clear_glow"),
        ("crop", "clear_crop"),
        ("image_shape", "clear_image_shape"),
    ] {
        let sets_val = patch_map.get(field_key).is_some_and(|v| !v.is_null());
        let sets_clear = patch_map.get(clear_key).and_then(Json::as_bool) == Some(true);
        if sets_val && sets_clear {
            return Err(EngineError::Invalid(format!(
                "{C}: cannot set both {field_key} and {clear_key}: true"
            )));
        }
    }

    let slide = slide_mut(s, &sid)?;
    let obj = find_object_mut(slide, &oid)?;
    let target = obj
        .states
        .iter_mut()
        .find(|st| st.name == name)
        .ok_or_else(|| {
            EngineError::NotFound(format!("state {name:?} not found on object {oid:?}"))
        })?;

    if reset_all {
        let extras = std::mem::take(&mut target.extras);
        *target = StateDef {
            name: target.name.clone(),
            extras,
            ..Default::default()
        };
    }

    patch_opt(C, patch_map, "fill", &mut target.fill)?;
    patch_opt(C, patch_map, "text", &mut target.text)?;
    patch_opt(C, patch_map, "description", &mut target.description)?;
    if target
        .description
        .as_deref()
        .is_some_and(|text| text.trim().is_empty())
    {
        target.description = None;
    }
    patch_opt(C, patch_map, "src", &mut target.src)?;
    patch_nullable(
        C,
        patch_map,
        "fill_style",
        "clear_fill_style",
        &mut target.fill_style,
        &mut target.clear_fill_style,
    )?;
    patch_nullable(
        C,
        patch_map,
        "outline",
        "clear_outline",
        &mut target.outline,
        &mut target.clear_outline,
    )?;
    patch_opt(C, patch_map, "text_style", &mut target.text_style)?;
    patch_opt(C, patch_map, "runs", &mut target.runs)?;
    patch_opt(C, patch_map, "paragraphs", &mut target.paragraphs)?;
    patch_opt(C, patch_map, "autofit", &mut target.autofit)?;
    patch_opt(C, patch_map, "opacity", &mut target.opacity)?;
    if let Some(op) = target.opacity {
        target.opacity = Some(coursecraft_course::clamp_opacity(op));
    }
    patch_nullable(
        C,
        patch_map,
        "shadow",
        "clear_shadow",
        &mut target.shadow,
        &mut target.clear_shadow,
    )?;
    patch_nullable(
        C,
        patch_map,
        "glow",
        "clear_glow",
        &mut target.glow,
        &mut target.clear_glow,
    )?;
    patch_nullable(
        C,
        patch_map,
        "crop",
        "clear_crop",
        &mut target.crop,
        &mut target.clear_crop,
    )?;
    patch_nullable(
        C,
        patch_map,
        "image_shape",
        "clear_image_shape",
        &mut target.image_shape,
        &mut target.clear_image_shape,
    )?;
    patch_opt(C, patch_map, "rotation", &mut target.rotation)?;
    if let Some(rot) = target.rotation {
        target.rotation = Some(coursecraft_course::normalize_rotation(rot));
    }
    patch_opt(C, patch_map, "flip_h", &mut target.flip_h)?;
    patch_opt(C, patch_map, "flip_v", &mut target.flip_v)?;
    patch_opt(C, patch_map, "scale", &mut target.scale)?;
    if let Some(scale) = target.scale {
        if !scale.is_finite() {
            return Err(EngineError::Invalid(format!("{C}: scale must be finite")));
        }
        target.scale = Some(coursecraft_course::clamp_state_scale(scale));
    }
    patch_opt(C, patch_map, "frame", &mut target.frame)?;
    if patch_map.get("frame").is_some_and(|v| !v.is_null())
        && let Some(frame) = target.frame
    {
        if !frame.x.is_finite()
            || !frame.y.is_finite()
            || !frame.w.is_finite()
            || !frame.h.is_finite()
        {
            return Err(EngineError::Invalid(format!(
                "{C}: frame values must be finite"
            )));
        }
        target.frame = Some(coursecraft_course::clamp_state_frame(frame));
    }

    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_delete_state(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.delete_state";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let name: String = req(C, p, "name")?;

    let slide = slide_mut(s, &sid)?;
    let obj = find_object_mut(slide, &oid)?;
    let before = obj.states.len();
    obj.states.retain(|s| s.name != name);
    if obj.states.len() == before {
        return Err(EngineError::NotFound(format!(
            "state {name:?} not found on object {oid:?}"
        )));
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_duplicate_state(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.duplicate_state";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let name: String = req(C, p, "name")?;
    let new_name: Option<String> = opt(C, p, "new_name")?;

    let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    if obj.states.len() >= coursecraft_course::MAX_STATES_PER_OBJECT {
        return Err(bad(
            C,
            format!(
                "an object may have at most {} states",
                coursecraft_course::MAX_STATES_PER_OBJECT
            ),
        ));
    }
    let idx = obj
        .states
        .iter()
        .position(|st| st.name == name)
        .ok_or_else(|| {
            EngineError::NotFound(format!("state {name:?} not found on object {oid:?}"))
        })?;
    let created_name = match new_name {
        Some(raw) => {
            let validated = validate_state_name(C, &raw)?;
            if obj.states.iter().any(|st| st.name == validated) {
                return Err(bad(C, format!("state {validated:?} already exists")));
            }
            validated
        }
        None => next_copy_state_name(&name, &obj.states),
    };
    let mut dup = obj.states[idx].clone();
    dup.name = created_name.clone();
    obj.states.insert(idx + 1, dup);
    keep_valid(s, was_valid)?;
    Ok(json!({ "name": created_name }))
}

pub(super) fn object_rename_state(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.rename_state";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let from: String = req(C, p, "from")?;
    let to_raw: String = req(C, p, "to")?;
    let to = validate_state_name(C, &to_raw)?;

    let slide = slide_mut(s, &sid)?;
    let group_owner = slide
        .interactive_group_of_object(&oid)
        .map(|(g, owner)| (g.id.clone(), owner.map(str::to_owned)));
    {
        let obj = find_object_mut(slide, &oid)?;
        if obj.states.iter().any(|st| st.name == to) {
            return Err(bad(C, format!("state {to:?} already exists")));
        }
        let target = obj
            .states
            .iter_mut()
            .find(|st| st.name == from)
            .ok_or_else(|| {
                EngineError::NotFound(format!("state {from:?} not found on object {oid:?}"))
            })?;
        target.name = to.clone();
        if obj.initial_state == from {
            obj.initial_state = to.clone();
        }
    }
    rewrite_state_in_triggers(&mut slide.triggers, &oid, &from, &to);
    for layer in &mut slide.layers {
        rewrite_state_in_triggers(&mut layer.triggers, &oid, &from, &to);
    }
    if let Some(question) = &mut slide.question
        && let Some(cond) = &mut question.correct_when
    {
        rewrite_state_in_condition(cond, &oid, &from, &to);
    }
    for cond in slide.lock_conditions_mut() {
        rewrite_state_in_condition(cond, &oid, &from, &to);
    }
    if let Some((gid, owner)) = group_owner
        && !slide.group_has_state(&gid, &from)
    {
        let groups = match owner.as_deref() {
            None => Some(&mut slide.groups),
            Some(layer_id) => slide
                .layers
                .iter_mut()
                .find(|l| l.id == layer_id)
                .map(|l| &mut l.groups),
        };
        if let Some(groups) = groups
            && let Some(group) = groups.iter_mut().find(|g| g.id == gid)
            && group.initial_state == from
        {
            group.initial_state = to.clone();
        }
        rewrite_state_in_triggers(&mut slide.triggers, &gid, &from, &to);
        for layer in &mut slide.layers {
            rewrite_state_in_triggers(&mut layer.triggers, &gid, &from, &to);
        }
        if let Some(question) = &mut slide.question
            && let Some(cond) = &mut question.correct_when
        {
            rewrite_state_in_condition(cond, &gid, &from, &to);
        }
        for cond in slide.lock_conditions_mut() {
            rewrite_state_in_condition(cond, &gid, &from, &to);
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_reorder_state(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.reorder_state";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let name: String = req(C, p, "name")?;
    let index: usize = req(C, p, "index")?;

    let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    let pos = obj
        .states
        .iter()
        .position(|st| st.name == name)
        .ok_or_else(|| {
            EngineError::NotFound(format!("state {name:?} not found on object {oid:?}"))
        })?;
    if index >= obj.states.len() {
        return Err(bad(
            C,
            format!("index {index} out of range (0..{})", obj.states.len()),
        ));
    }
    let item = obj.states.remove(pos);
    obj.states.insert(index, item);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

fn next_extra_id(existing: &[coursecraft_course::StateExtra]) -> String {
    let taken: BTreeSet<&str> = existing.iter().map(|e| e.id.as_str()).collect();
    for n in 1usize.. {
        let candidate = format!("extra_{n}");
        if !taken.contains(candidate.as_str()) {
            return candidate;
        }
    }
    "extra_1".to_owned()
}

fn patch_req<T: serde::de::DeserializeOwned>(
    cmd: &str,
    map: &serde_json::Map<String, Json>,
    key: &str,
    dst: &mut T,
) -> Result<()> {
    let Some(val) = map.get(key) else {
        return Ok(());
    };
    *dst = serde_json::from_value(val.clone())
        .map_err(|e| EngineError::Invalid(format!("{cmd}: invalid {key}: {e}")))?;
    Ok(())
}

pub(super) fn object_state_add_extra(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.state_add_extra";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let state_name: String = req(C, p, "state")?;
    let mut extra: coursecraft_course::StateExtra = req(C, p, "extra")?;
    super::state_checks::validate_state_extra(C, &extra, true)?;

    let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    let st = obj
        .states
        .iter_mut()
        .find(|st| st.name == state_name)
        .ok_or_else(|| {
            EngineError::NotFound(format!("state {state_name:?} not found on object {oid:?}"))
        })?;
    if st.extras.len() >= coursecraft_course::MAX_STATE_EXTRAS {
        return Err(bad(
            C,
            format!(
                "a state may have at most {} extras",
                coursecraft_course::MAX_STATE_EXTRAS
            ),
        ));
    }
    if extra.id.trim().is_empty() {
        extra.id = next_extra_id(&st.extras);
    } else if st.extras.iter().any(|e| e.id == extra.id) {
        return Err(bad(C, format!("duplicate extra id {:?}", extra.id)));
    }
    if let coursecraft_course::StateExtraKind::Text {
        text,
        style,
        runs,
        paragraphs,
        autofit,
        point_text,
        ..
    } = &mut extra.kind
    {
        if *point_text {
            style.wrap = false;
            *autofit = coursecraft_course::Autofit::None;
            super::text::fit_point_text_frame(
                &mut extra.frame,
                text,
                runs,
                style,
                paragraphs,
                super::text::parse_measured_size(p),
                true,
            );
        } else if *autofit == coursecraft_course::Autofit::Grow {
            super::text::fit_grow_text_frame(
                &mut extra.frame,
                text,
                runs,
                style,
                paragraphs,
                super::text::parse_measured_size(p),
                true,
            );
        }
    }
    let id = extra.id.clone();
    st.extras.push(extra);
    keep_valid(s, was_valid)?;
    Ok(serde_json::json!({ "id": id }))
}

pub(super) fn object_state_update_extra(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.state_update_extra";
    const ALLOWED_KEYS: &[&str] = &[
        "name", "frame", "kind", "rotation", "flip_h", "flip_v", "opacity", "shadow", "glow",
    ];
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let state_name: String = req(C, p, "state")?;
    let extra_id: String = req(C, p, "extra")?;
    let patch_val: Json = req(C, p, "patch")?;
    let patch_map = patch_val
        .as_object()
        .ok_or_else(|| EngineError::Invalid(format!("{C}: patch must be a JSON object")))?;
    for k in patch_map.keys() {
        if !ALLOWED_KEYS.contains(&k.as_str()) {
            return Err(EngineError::Invalid(format!(
                "{C}: unknown patch field {k:?}"
            )));
        }
    }

    let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    let st = obj
        .states
        .iter_mut()
        .find(|st| st.name == state_name)
        .ok_or_else(|| {
            EngineError::NotFound(format!("state {state_name:?} not found on object {oid:?}"))
        })?;
    let target = st
        .extras
        .iter_mut()
        .find(|e| e.id == extra_id)
        .ok_or_else(|| {
            EngineError::NotFound(format!(
                "extra {extra_id:?} not found in state {state_name:?}"
            ))
        })?;

    let old_w = target.frame.w;
    let frame_supplied = patch_map.contains_key("frame");
    let kind_supplied = patch_map.contains_key("kind");
    let measured = super::text::parse_measured_size(p);

    patch_req(C, patch_map, "name", &mut target.name)?;
    patch_req(C, patch_map, "frame", &mut target.frame)?;
    patch_req(C, patch_map, "kind", &mut target.kind)?;
    if patch_map.contains_key("rotation") {
        patch_req(C, patch_map, "rotation", &mut target.rotation)?;
        if !target.rotation.is_finite() {
            return Err(EngineError::Invalid(format!(
                "{C}: rotation must be finite"
            )));
        }
        target.rotation = coursecraft_course::normalize_rotation(target.rotation);
    }
    patch_req(C, patch_map, "flip_h", &mut target.flip_h)?;
    patch_req(C, patch_map, "flip_v", &mut target.flip_v)?;
    if patch_map.contains_key("opacity") {
        patch_req(C, patch_map, "opacity", &mut target.opacity)?;
        if !target.opacity.is_finite() {
            return Err(EngineError::Invalid(format!("{C}: opacity must be finite")));
        }
        target.opacity = coursecraft_course::clamp_opacity(target.opacity);
    }
    patch_opt(C, patch_map, "shadow", &mut target.shadow)?;
    patch_opt(C, patch_map, "glow", &mut target.glow)?;

    let width_changed = frame_supplied
        && target.frame.w.is_finite()
        && old_w.is_finite()
        && (target.frame.w - old_w).abs() > 0.5;
    let mut refit_point = false;
    let mut refit_grow = false;
    if let coursecraft_course::StateExtraKind::Text {
        style,
        autofit,
        point_text,
        ..
    } = &mut target.kind
    {
        if *point_text {
            if style.wrap || width_changed || *autofit != coursecraft_course::Autofit::None {
                *point_text = false;
                if width_changed {
                    style.wrap = true;
                }
                if *autofit == coursecraft_course::Autofit::Grow {
                    refit_grow = kind_supplied || measured.is_some();
                }
            } else {
                style.wrap = false;
                *autofit = coursecraft_course::Autofit::None;
                refit_point = kind_supplied || measured.is_some();
            }
        } else if *autofit == coursecraft_course::Autofit::Grow {
            refit_grow = kind_supplied || measured.is_some();
        }
    }
    if (refit_point || refit_grow)
        && let coursecraft_course::StateExtraKind::Text {
            text,
            style,
            runs,
            paragraphs,
            ..
        } = &target.kind
    {
        if refit_point {
            super::text::fit_point_text_frame(
                &mut target.frame,
                text,
                runs,
                style,
                paragraphs,
                measured,
                false,
            );
        } else {
            super::text::fit_grow_text_frame(
                &mut target.frame,
                text,
                runs,
                style,
                paragraphs,
                measured,
                false,
            );
        }
    }

    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_state_delete_extra(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.state_delete_extra";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let state_name: String = req(C, p, "state")?;
    let extra_id: String = req(C, p, "extra")?;

    let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    let st = obj
        .states
        .iter_mut()
        .find(|st| st.name == state_name)
        .ok_or_else(|| {
            EngineError::NotFound(format!("state {state_name:?} not found on object {oid:?}"))
        })?;
    let before = st.extras.len();
    st.extras.retain(|e| e.id != extra_id);
    if st.extras.len() == before {
        return Err(EngineError::NotFound(format!(
            "extra {extra_id:?} not found in state {state_name:?}"
        )));
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_state_reorder_extra(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.state_reorder_extra";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let state_name: String = req(C, p, "state")?;
    let extra_id: String = req(C, p, "extra")?;
    let index: usize = req(C, p, "index")?;

    let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    let st = obj
        .states
        .iter_mut()
        .find(|st| st.name == state_name)
        .ok_or_else(|| {
            EngineError::NotFound(format!("state {state_name:?} not found on object {oid:?}"))
        })?;
    let pos = st
        .extras
        .iter()
        .position(|e| e.id == extra_id)
        .ok_or_else(|| {
            EngineError::NotFound(format!(
                "extra {extra_id:?} not found in state {state_name:?}"
            ))
        })?;
    if index >= st.extras.len() {
        return Err(bad(
            C,
            format!("index {index} out of range (0..{})", st.extras.len()),
        ));
    }
    let item = st.extras.remove(pos);
    st.extras.insert(index, item);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_delete(s: &mut Session, p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    let sid: String = req("object.delete", p, "slide")?;
    // One object, or several deleted as a single validated step (a whole interactive group
    // can only be removed together).
    let oids = super::object::object_or_objects_param("object.delete", p)?;
    let follow_before = super::slide::TitleFollowBefore::capture(&s.course, &sid);
    let slide = slide_mut(s, &sid)?;
    let mut gone = GoneRefs::default();
    for oid in &oids {
        let is_panel = slide
            .object(oid)
            .is_some_and(|(object, _)| matches!(object.kind, ObjectKind::ScrollPanel { .. }));
        let is_timer = slide
            .object(oid)
            .is_some_and(|(object, _)| matches!(object.kind, ObjectKind::Timer { .. }));
        let removed_frame = slide.object(oid).map(|(object, _)| object.frame);
        let before = slide.local_ids().count();
        slide.objects.retain(|o| &o.id != oid);
        for l in &mut slide.layers {
            l.objects.retain(|o| &o.id != oid);
            l.hidden_base_objects.retain(|h| h != oid);
            if l.dialog_label.as_deref() == Some(oid.as_str()) {
                l.dialog_label = None;
            }
            if l.dialog_description.as_deref() == Some(oid.as_str()) {
                l.dialog_description = None;
            }
        }
        if slide.local_ids().count() == before {
            return Err(EngineError::NotFound(format!(
                "object {oid:?} is not on slide {sid:?}"
            )));
        }
        let removed_groups = super::remove_empty_group_records(slide);
        // A spotlight stops following the deleted object (or the group that went with it); the
        // last target going leaves a standalone rounded spotlight on its frame.
        {
            let gone_ids: Vec<&str> = std::iter::once(oid.as_str())
                .chain(removed_groups.iter().map(String::as_str))
                .collect();
            super::spotlight::rewrite_targets(slide, removed_frame, &|target| {
                gone_ids.contains(&target).then(Vec::new)
            });
            super::spotlight::sync_frames(slide);
        }
        // A draggable object no longer lists the deleted object as a drop target.
        for object in slide
            .objects
            .iter_mut()
            .chain(slide.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
        {
            if let Some(drag) = object.drag.as_mut() {
                drag.targets.retain(|target| target != oid);
            }
        }
        // An answer no longer takes its text from the deleted object, and the question no
        // longer points at it as its prompt or text entry.
        if let Some(question) = slide.question.as_mut() {
            for choice in &mut question.choices {
                if choice.object.as_deref() == Some(oid.as_str()) {
                    choice.object = None;
                }
            }
            if question.prompt_object.as_deref() == Some(oid.as_str()) {
                question.prompt_object = None;
            }
            if question.input_object.as_deref() == Some(oid.as_str()) {
                question.input_object = None;
            }
            question
                .object_feedback
                .retain(|entry| entry.object != *oid && !removed_groups.contains(&entry.object));
        }
        // Deleting a panel releases every child in the same undo step.
        if is_panel {
            for object in &mut slide.objects {
                if object.panel.as_deref() == Some(oid.as_str()) {
                    object.panel = None;
                }
            }
            for layer in &mut slide.layers {
                for object in &mut layer.objects {
                    if object.panel.as_deref() == Some(oid.as_str()) {
                        object.panel = None;
                    }
                }
            }
        }
        gone.ids.insert(oid.clone());
        gone.ids.extend(removed_groups);
        if is_timer {
            gone.variables
                .insert(coursecraft_course::timer_remaining_variable(oid));
        }
    }
    // Triggers that start from the object or act on it (or on any group record
    // left empty by this delete) go with it, in the same undo step, whether or
    // not the course was valid before. Anything else that still needs it (a
    // question) makes keep_valid refuse the delete and name it.
    let removed = remove_triggers_naming(s, &sid, &gone);
    if let Some(follow) = follow_before {
        for oid in &oids {
            if !s
                .course
                .play_slide(&sid)
                .is_some_and(|sl| sl.objects.iter().any(|o| o.id == *oid))
            {
                follow.clone().apply(&mut s.course, &sid, oid);
            }
        }
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "removed_triggers": removed }))
}

/// Ids a delete has taken away, for [`remove_triggers_naming`]. `ids` are object,
/// group, layer and timer ids on one slide; `variables`, `slides` and `scenes`
/// are course-wide.
#[derive(Default)]
pub(super) struct GoneRefs {
    pub ids: BTreeSet<String>,
    pub variables: BTreeSet<String>,
    pub slides: BTreeSet<String>,
    pub scenes: BTreeSet<String>,
}

impl GoneRefs {
    fn id(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    fn variable(&self, name: &str) -> bool {
        self.variables.contains(name)
    }

    fn source(&self, source: &ValueSource) -> bool {
        source
            .variables()
            .into_iter()
            .any(|name| self.variable(name))
    }

    fn condition(&self, condition: &Condition) -> bool {
        match condition {
            Condition::All(list) | Condition::Any(list) => list.iter().any(|c| self.condition(c)),
            Condition::Not(inner) => self.condition(inner),
            Condition::Compare {
                variable, value, ..
            } => self.variable(variable) || self.source(value),
            Condition::ObjectState { object, .. } | Condition::ObjectVisited { object, .. } => {
                self.id(object)
            }
        }
    }

    fn event(&self, event: &Event) -> bool {
        let layer = |l: &Option<String>| l.as_deref().is_some_and(|l| self.id(l));
        match event {
            Event::TimelineStarts { layer: l } | Event::TimelineEnds { layer: l } => layer(l),
            Event::TimelineReaches { layer: l, .. } => layer(l),
            Event::Click { object }
            | Event::DoubleClick { object }
            | Event::ClickOutside { object }
            | Event::HoverStart { object, .. }
            | Event::HoverEnd { object }
            | Event::StateChanges { object, .. }
            | Event::MediaEnds { object }
            | Event::CueReached { object, .. }
            | Event::AnimationCompletes { object, .. }
            | Event::MarkerOpened { object }
            | Event::FocusGained { object }
            | Event::FocusLost { object }
            | Event::MediaStarts { object }
            | Event::MediaPauses { object }
            | Event::MediaReaches { object, .. }
            | Event::RightClick { object }
            | Event::SliderReleased { object }
            | Event::MarkerClosed { object } => self.id(object),
            Event::LayerShown { layer } | Event::LayerHidden { layer } => self.id(layer),
            Event::VariableChanges { variable } => self.variable(variable),
            Event::KeyPressed { object, .. } => layer(object),
            Event::DroppedOn { object, target } => self.id(object) || self.id(target),
            Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } => {
                self.id(a) || self.id(b)
            }
            Event::TimerEnds { timer } => self.id(timer),
            Event::Submit
            | Event::SlideLeft
            | Event::PlayerButtonPressed { .. }
            | Event::ChoiceSelected { .. } => false,
        }
    }

    fn action(&self, action: &Action) -> bool {
        match action {
            Action::JumpToSlide {
                target: SlideTarget::Id(id),
            } => self.slides.contains(id),
            Action::JumpToSlide {
                target: SlideTarget::Scene(id),
            } => self.scenes.contains(id),
            Action::LightboxSlide { slide } => self.slides.contains(slide),
            Action::ShowLayer { layer, .. } | Action::HideLayer { layer: Some(layer) } => {
                self.id(layer)
            }
            Action::PauseTimeline {
                timeline: Some(TimelineTarget::Layer(layer)),
            }
            | Action::ResumeTimeline {
                timeline: Some(TimelineTarget::Layer(layer)),
            }
            | Action::SeekTimeline {
                timeline: Some(TimelineTarget::Layer(layer)),
                ..
            } => self.id(layer),
            Action::ChangeState { object, .. }
            | Action::PlayMedia { object }
            | Action::PauseMedia { object }
            | Action::ToggleMedia { object }
            | Action::StopMedia { object }
            | Action::MoveOnPath { object, .. }
            | Action::MoveToStart { object, .. }
            | Action::Emphasize { object, .. }
            | Action::SetFocus { object } => self.id(object),
            Action::StartTimer { timer }
            | Action::PauseTimer { timer }
            | Action::ResetTimer { timer } => self.id(timer),
            Action::SetVariable {
                variable, value, ..
            } => self.variable(variable) || value.as_ref().is_some_and(|v| self.source(v)),
            _ => false,
        }
    }

    fn trigger(&self, trigger: &Trigger) -> bool {
        self.event(&trigger.when)
            || self.action(&trigger.action)
            || trigger
                .condition
                .as_ref()
                .is_some_and(|c| self.condition(c))
    }
}

/// Remove, from the base layer and every layer of `slide`, the triggers that name
/// anything in `gone`, by walking the trigger structure. Unlike
/// [`remove_dangling_triggers`] it does not depend on the course having been valid
/// or on validation message text. A condition that locks Next or Previous and names
/// something gone goes too, so the button is not locked for good. Returns how many
/// triggers were removed.
pub(super) fn remove_triggers_naming_in(slide: &mut Slide, gone: &GoneRefs) -> usize {
    let mut removed = 0;
    let mut sweep = |triggers: &mut Vec<Trigger>| {
        let before = triggers.len();
        triggers.retain(|t| !gone.trigger(t));
        removed += before - triggers.len();
    };
    sweep(&mut slide.triggers);
    for layer in &mut slide.layers {
        sweep(&mut layer.triggers);
    }
    slide.drop_lock_conditions(|_, condition| gone.condition(condition));
    removed
}

/// [`remove_triggers_naming_in`] for slide `sid`; `0` when there is no such slide.
pub(super) fn remove_triggers_naming(s: &mut Session, sid: &str, gone: &GoneRefs) -> usize {
    s.course
        .slide_mut(sid)
        .map_or(0, |slide| remove_triggers_naming_in(slide, gone))
}

/// [`remove_triggers_naming_in`] on every slide of the course: scenes, banks,
/// masters, templates, components and the feedback layouts.
pub(super) fn remove_triggers_naming_everywhere(s: &mut Session, gone: &GoneRefs) -> usize {
    let course = &mut s.course;
    let mut removed = 0;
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
        removed += remove_triggers_naming_in(slide, gone);
    }
    removed.saturating_add(course.drop_custom_button_steps(|step| {
        gone.action(&step.action)
            || step
                .condition
                .as_ref()
                .is_some_and(|condition| gone.condition(condition))
    }))
}

/// Remove the triggers on slide `sid` (base or layers) that validation
/// reports with a message starting with one of `needles`, one at a time
/// until none is left. Returns how many were removed.
///
/// Validation is the single source of truth for what a trigger refers to,
/// so the event, the action and the condition are all covered.
pub(super) fn remove_dangling_triggers(s: &mut Session, sid: &str, needles: &[String]) -> usize {
    let Some(slide_path) = s
        .course
        .scenes
        .iter()
        .enumerate()
        .find_map(|(si, scene)| {
            scene
                .slides
                .iter()
                .position(|slide| slide.id == sid)
                .map(|li| format!("/scenes/{si}/slides/{li}/"))
        })
        .or_else(|| {
            s.course.banks.iter().enumerate().find_map(|(bi, bank)| {
                bank.slides
                    .iter()
                    .position(|slide| slide.id == sid)
                    .map(|si| format!("/banks/{bi}/slides/{si}/"))
            })
        })
    else {
        return 0;
    };
    let targets: BTreeSet<(Option<usize>, usize)> = s
        .course
        .validate()
        .into_iter()
        .filter_map(|issue| {
            if issue.severity != coursecraft_course::Severity::Error
                || !needles
                    .iter()
                    .any(|n| issue.message.starts_with(n.as_str()))
            {
                return None;
            }
            let rest = issue.path.strip_prefix(slide_path.as_str())?;
            let mut parts = rest.split('/');
            match (parts.next(), parts.next(), parts.next(), parts.next()) {
                (Some("triggers"), Some(t), _, _) => Some((None, t.parse::<usize>().ok()?)),
                (Some("layers"), Some(l), Some("triggers"), Some(t)) => {
                    Some((Some(l.parse::<usize>().ok()?), t.parse::<usize>().ok()?))
                }
                _ => None,
            }
        })
        .collect();
    if targets.is_empty() {
        return 0;
    }
    let Some(slide) = s.course.slide_mut(sid) else {
        return 0;
    };
    let mut removed = 0;
    // Remove in descending index order so earlier removals do not shift later indices.
    for (layer, index) in targets.into_iter().rev() {
        let triggers = match layer {
            None => &mut slide.triggers,
            Some(l) => match slide.layers.get_mut(l) {
                Some(layer) => &mut layer.triggers,
                None => continue,
            },
        };
        if index < triggers.len() {
            triggers.remove(index);
            removed += 1;
        }
    }
    removed
}

/// Resolve `id` on `slide` as either an object or a group (returning `Some(owner)`
/// where `owner` is `None` for the base layer or `Some(layer_id)` for a slide layer).
fn resolve_group_owner(slide: &Slide, id: &str) -> Option<Option<String>> {
    if let Some((_, owner)) = slide.group(id) {
        return Some(owner.map(str::to_owned));
    }
    if slide.objects.iter().any(|o| o.group.as_deref() == Some(id)) {
        return Some(None);
    }
    slide
        .layers
        .iter()
        .find(|l| l.objects.iter().any(|o| o.group.as_deref() == Some(id)))
        .map(|l| Some(l.id.clone()))
}

fn groups_list_mut<'a>(
    slide: &'a mut Slide,
    owner: Option<&str>,
) -> Option<&'a mut Vec<coursecraft_course::Group>> {
    match owner {
        None => Some(&mut slide.groups),
        Some(lid) => slide
            .layers
            .iter_mut()
            .find(|l| l.id == lid)
            .map(|l| &mut l.groups),
    }
}

fn ensure_group_record_mut<'a>(
    slide: &'a mut Slide,
    id: &str,
    owner: Option<&str>,
) -> Result<&'a mut coursecraft_course::Group> {
    let sid = slide.id.clone();
    let groups = groups_list_mut(slide, owner).ok_or_else(|| {
        crate::EngineError::NotFound(format!("layer {owner:?} is not on slide {sid:?}"))
    })?;
    if let Some(pos) = groups.iter().position(|g| g.id == id) {
        return Ok(&mut groups[pos]);
    }
    groups.push(coursecraft_course::Group {
        id: id.to_owned(),
        name: String::new(),
        interactive: false,
        initial_state: "normal".to_owned(),
        focus_order: None,
        description: None,
        entrance: None,
        exit: None,
        emphasis: Vec::new(),
    });
    let last = groups.len() - 1;
    Ok(&mut groups[last])
}

fn prune_plain_empty_group(slide: &mut Slide, id: &str, owner: Option<&str>) {
    if let Some(groups) = groups_list_mut(slide, owner) {
        groups.retain(|g| g.id != id || !g.is_plain_empty());
    }
}

pub(super) fn object_set_animation(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_animation";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let which: String = req(C, p, "which")?;
    if which != "entrance" && which != "exit" {
        return Err(bad(
            C,
            format!("which must be 'entrance' or 'exit', got {which:?}"),
        ));
    }
    let map = obj(C, p)?;
    let anim_val = map
        .get("animation")
        .ok_or_else(|| bad(C, "missing `animation`"))?;
    let anim: Option<Animation> = match anim_val {
        Json::Null => None,
        val => {
            let mut a: Animation = serde_json::from_value(val.clone())
                .map_err(|e| bad(C, format!("invalid animation: {e}")))?;
            if a.duration_ms < 1 || a.duration_ms > 60000 {
                return Err(bad(C, "animation duration_ms must be 1..=60000"));
            }
            let target = s
                .course
                .slide(&sid)
                .and_then(|slide| slide.object(&oid))
                .map(|(object, _)| object);
            let supports_starts = which == "entrance"
                && a.sequence == coursecraft_course::Sequence::ByParagraph
                && target.is_some_and(|object| object.kind.allows_paragraph_starts());
            if a.paragraph_starts_ms.is_some() && !supports_starts {
                return Err(bad(
                    C,
                    "paragraph starts require a by-paragraph object entrance",
                ));
            }
            if supports_starts && val.get("paragraph_starts_ms").is_none() {
                a.paragraph_starts_ms = target
                    .and_then(|object| object.entrance.as_ref())
                    .and_then(|old| old.paragraph_starts_ms.clone());
            }
            check_paragraph_start_limit(C, a.paragraph_starts_ms.as_deref())?;
            let is_spotlight =
                target.is_some_and(|object| matches!(object.kind, ObjectKind::Spotlight { .. }));
            if is_spotlight {
                check_spotlight_effect(C, &a)?;
            } else {
                check_effect(C, &a.effect)?;
            }
            Some(a)
        }
    };
    let slide = slide_mut(s, &sid)?;
    if slide.object(&oid).is_some() {
        let target = find_object_mut(slide, &oid)?;
        if which == "entrance" {
            target.entrance = anim;
        } else {
            target.exit = anim;
        }
    } else if let Some(owner) = resolve_group_owner(slide, &oid) {
        if let Some(a) = anim {
            let g = ensure_group_record_mut(slide, &oid, owner.as_deref())?;
            if which == "entrance" {
                g.entrance = Some(a);
            } else {
                g.exit = Some(a);
            }
        } else {
            if let Some(groups) = groups_list_mut(slide, owner.as_deref())
                && let Some(g) = groups.iter_mut().find(|g| g.id == oid)
            {
                if which == "entrance" {
                    g.entrance = None;
                } else {
                    g.exit = None;
                }
            }
            prune_plain_empty_group(slide, &oid, owner.as_deref());
        }
    } else {
        find_object_mut(slide, &oid)?;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

fn check_paragraph_start_limit(cmd: &str, starts: Option<&[u32]>) -> Result<()> {
    if starts.is_some_and(|starts| starts.len() > coursecraft_course::MAX_PARAGRAPH_STARTS) {
        return Err(bad(cmd, "at most 2000 paragraph starts are allowed"));
    }
    Ok(())
}

pub(super) fn object_set_paragraph_starts(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_paragraph_starts";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let map = obj(C, p)?;
    let object = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    let anim = object
        .entrance
        .as_mut()
        .filter(|anim| {
            anim.sequence == coursecraft_course::Sequence::ByParagraph
                && object.kind.allows_paragraph_starts()
        })
        .ok_or_else(|| bad(C, "paragraph starts require a by-paragraph object entrance"))?;
    let has_list = map.contains_key("starts_ms");
    let has_set = map.contains_key("set");
    let has_index = map.contains_key("index") || map.contains_key("start_ms");
    if [has_list, has_set, has_index]
        .into_iter()
        .filter(|present| *present)
        .count()
        != 1
    {
        return Err(bad(C, "pass starts_ms, set, or index with start_ms"));
    }
    if has_list {
        let starts: Option<Vec<u32>> = opt(C, p, "starts_ms")?;
        check_paragraph_start_limit(C, starts.as_deref())?;
        anim.paragraph_starts_ms = starts.filter(|starts| !starts.is_empty());
    } else {
        let count = object
            .kind
            .paragraph_animation_text()
            .map_or(1, |text| coursecraft_course::bullet_paragraph_count(&text));
        let mut starts = anim
            .paragraph_starts_ms
            .as_ref()
            .filter(|starts| !starts.is_empty())
            .cloned()
            .unwrap_or_else(|| {
                coursecraft_course::even_paragraph_starts_ms(count, anim.duration_ms)
            });
        check_paragraph_start_limit(C, Some(&starts))?;
        if starts.len() < count {
            let missing: Vec<_> = (starts.len()..count)
                .map(|index| {
                    coursecraft_course::resolve_paragraph_start_ms(&starts, index, anim.duration_ms)
                })
                .collect();
            starts.extend(missing);
        }
        let mut set = |index, ms| {
            let start = starts
                .get_mut(index)
                .filter(|_| index < count)
                .ok_or_else(|| bad(C, "paragraph index is out of range"))?;
            *start = ms;
            Ok(())
        };
        if has_set {
            let patches: std::collections::BTreeMap<String, u32> = req(C, p, "set")?;
            for (index, ms) in patches {
                let index = index
                    .parse::<usize>()
                    .map_err(|_| bad(C, "invalid paragraph index"))?;
                set(index, ms)?;
            }
        } else {
            set(req::<usize>(C, p, "index")?, req::<u32>(C, p, "start_ms")?)?;
        }
        anim.paragraph_starts_ms = Some(starts);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Refuse an effect id the registry doesn't know, or an option the effect doesn't take, so
/// authoring never stores what the runtime would ignore. (Files from newer versions still open:
/// the parser and validator only warn.)
fn check_effect(cmd: &str, effect: &coursecraft_course::AnimEffect) -> Result<()> {
    let Some(def) = effect.def() else {
        if coursecraft_course::spotlight_effect_def(&effect.id).is_some() {
            return Err(bad(
                cmd,
                format!("effect {:?} is only for a spotlight", effect.id),
            ));
        }
        return Err(bad(
            cmd,
            format!(
                "unknown effect {:?}; `animation.effects` lists them",
                effect.id
            ),
        ));
    };
    if let Some((_, message)) = def.option_problems(effect).into_iter().next() {
        return Err(bad(
            cmd,
            format!("{message}; `animation.effects` lists its options"),
        ));
    }
    Ok(())
}

/// A spotlight takes only the effects of the spotlight registry, with no options or text
/// sequence.
fn check_spotlight_effect(cmd: &str, animation: &Animation) -> Result<()> {
    if coursecraft_course::spotlight_effect_def(&animation.effect.id).is_none() {
        return Err(bad(
            cmd,
            format!(
                "a spotlight cannot use the effect {:?}; `animation.effects` lists them under `spotlight`",
                animation.effect.id
            ),
        ));
    }
    let bare = coursecraft_course::AnimEffect {
        id: animation.effect.id.clone(),
        ..coursecraft_course::AnimEffect::default()
    };
    if animation.effect != bare {
        return Err(bad(
            cmd,
            "a spotlight effect takes no options (no direction, shape, spokes, orientation, distance or turn)",
        ));
    }
    if !animation.sequence.is_as_one() {
        return Err(bad(
            cmd,
            "a spotlight plays as one object; sequence must be as_one",
        ));
    }
    Ok(())
}

/// `animation.effects`: the effect registries (entrance/exit and emphasis), for agents and
/// tools.
pub(super) fn animation_effects(_s: &mut Session, _p: &Json) -> Result<Json> {
    Ok(serde_json::json!({
        "effects": coursecraft_course::EFFECTS,
        "fallback": coursecraft_course::FALLBACK_EFFECT,
        "emphasis": coursecraft_course::EMPHASIS,
        "emphasis_fallback": coursecraft_course::FALLBACK_EMPHASIS,
        "spotlight": coursecraft_course::SPOTLIGHT_EFFECTS,
    }))
}

/// Refuse an emphasis the registry doesn't know or whose numbers are out of range.
fn check_emphasis(cmd: &str, e: &coursecraft_course::Emphasis) -> Result<()> {
    if e.effect.def().is_none() {
        return Err(bad(
            cmd,
            format!(
                "unknown emphasis {:?}; `animation.effects` lists them under `emphasis`",
                e.effect.id
            ),
        ));
    }
    if e.duration_ms < 1 || e.duration_ms > 60_000 {
        return Err(bad(cmd, "emphasis duration_ms must be 1..=60000"));
    }
    if e.repeat == 0 || e.repeat > coursecraft_course::MAX_EMPHASIS_REPEAT {
        return Err(bad(
            cmd,
            format!(
                "emphasis repeat must be 1..={}",
                coursecraft_course::MAX_EMPHASIS_REPEAT
            ),
        ));
    }
    Ok(())
}

/// `object.add_emphasis`: append an emphasis (registry defaults for what is left out).
/// Returns its index.
pub(super) fn object_add_emphasis(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.add_emphasis";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let effect: String = req(C, p, "effect")?;
    let start_ms: Option<u32> = opt(C, p, "start_ms")?;
    let duration_ms: Option<u32> = opt(C, p, "duration_ms")?;
    let easing: Option<Easing> = opt(C, p, "easing")?;
    let repeat: Option<u8> = opt(C, p, "repeat")?;
    let slide = slide_mut(s, &sid)?;
    let index = if slide.object(&oid).is_some() {
        let target = find_object_mut(slide, &oid)?;
        if target.emphasis.len() >= coursecraft_course::MAX_EMPHASIS_PER_OBJECT {
            return Err(bad(
                C,
                format!(
                    "an object has at most {} emphasis animations",
                    coursecraft_course::MAX_EMPHASIS_PER_OBJECT
                ),
            ));
        }
        let mut e =
            coursecraft_course::Emphasis::new(&effect, start_ms.unwrap_or(target.timing.start_ms));
        if let Some(d) = duration_ms {
            e.duration_ms = d;
        }
        if let Some(easing) = easing {
            e.easing = easing;
        }
        if let Some(r) = repeat {
            e.repeat = r;
        }
        check_emphasis(C, &e)?;
        target.emphasis.push(e);
        target.emphasis.len() - 1
    } else if let Some(owner) = resolve_group_owner(slide, &oid) {
        let existing_len = slide.group(&oid).map_or(0, |(g, _)| g.emphasis.len());
        if existing_len >= coursecraft_course::MAX_EMPHASIS_PER_OBJECT {
            return Err(bad(
                C,
                format!(
                    "a group has at most {} emphasis animations",
                    coursecraft_course::MAX_EMPHASIS_PER_OBJECT
                ),
            ));
        }
        let default_start = slide
            .group_timing(&oid, owner.as_deref())
            .map_or(0, |t| t.start_ms);
        let mut e = coursecraft_course::Emphasis::new(&effect, start_ms.unwrap_or(default_start));
        if let Some(d) = duration_ms {
            e.duration_ms = d;
        }
        if let Some(easing) = easing {
            e.easing = easing;
        }
        if let Some(r) = repeat {
            e.repeat = r;
        }
        check_emphasis(C, &e)?;
        let g = ensure_group_record_mut(slide, &oid, owner.as_deref())?;
        g.emphasis.push(e);
        g.emphasis.len() - 1
    } else {
        find_object_mut(slide, &oid)?;
        0
    };
    keep_valid(s, was_valid)?;
    Ok(json!({ "index": index }))
}

/// `object.set_emphasis`: replace emphasis `index` of an object or group.
pub(super) fn object_set_emphasis(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_emphasis";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let index: usize = req(C, p, "index")?;
    let e: coursecraft_course::Emphasis = req(C, p, "emphasis")?;
    check_emphasis(C, &e)?;
    let slide = slide_mut(s, &sid)?;
    if slide.object(&oid).is_some() {
        let target = find_object_mut(slide, &oid)?;
        let slot = target
            .emphasis
            .get_mut(index)
            .ok_or_else(|| bad(C, format!("object {oid:?} has no emphasis {index}")))?;
        *slot = e;
    } else if let Some(owner) = resolve_group_owner(slide, &oid) {
        let slot = groups_list_mut(slide, owner.as_deref())
            .and_then(|groups| groups.iter_mut().find(|g| g.id == oid))
            .and_then(|g| g.emphasis.get_mut(index))
            .ok_or_else(|| bad(C, format!("group {oid:?} has no emphasis {index}")))?;
        *slot = e;
    } else {
        find_object_mut(slide, &oid)?;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// `object.remove_emphasis`: remove emphasis `index` of an object or group.
pub(super) fn object_remove_emphasis(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.remove_emphasis";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let index: usize = req(C, p, "index")?;
    let slide = slide_mut(s, &sid)?;
    if slide.object(&oid).is_some() {
        let target = find_object_mut(slide, &oid)?;
        if index >= target.emphasis.len() {
            return Err(bad(C, format!("object {oid:?} has no emphasis {index}")));
        }
        target.emphasis.remove(index);
    } else if let Some(owner) = resolve_group_owner(slide, &oid) {
        let g = groups_list_mut(slide, owner.as_deref())
            .and_then(|groups| groups.iter_mut().find(|g| g.id == oid))
            .ok_or_else(|| bad(C, format!("group {oid:?} has no emphasis {index}")))?;
        if index >= g.emphasis.len() {
            return Err(bad(C, format!("group {oid:?} has no emphasis {index}")));
        }
        g.emphasis.remove(index);
        prune_plain_empty_group(slide, &oid, owner.as_deref());
    } else {
        find_object_mut(slide, &oid)?;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Start of a copied emphasis on the target. It keeps its offset from the source object's start
/// (an old file may hold one before that start; it counts as offset 0). The whole pass then
/// clamps into the target's window: not before its start, and, when the target has an end, not
/// so late that the pass runs past it.
fn copied_emphasis_start(
    e: &coursecraft_course::Emphasis,
    source_start: u32,
    target_start: u32,
    target_end: Option<u32>,
) -> u32 {
    let start = target_start.saturating_add(e.start_ms.saturating_sub(source_start));
    match target_end {
        Some(end) => {
            let pass = e.end_ms().saturating_sub(e.start_ms);
            start.min(end.saturating_sub(pass).max(target_start))
        }
        None => start,
    }
}

/// `object.copy_animation` (Animation Painter): give `objects` the entrance, exit and emphasis
/// of `from`. Emphasis keeps its offset from the object's start, so it lands at the same moment
/// of each target's timing. Motion paths stay where they are.
pub(super) fn object_copy_animation(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.copy_animation";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let from: String = req(C, p, "from")?;
    let from_slide: Option<String> = opt(C, p, "from_slide")?;
    let targets: Vec<String> = req(C, p, "objects")?;
    if targets.is_empty() {
        return Err(bad(C, "`objects` lists no object"));
    }
    let source_slide = from_slide.unwrap_or_else(|| sid.clone());
    let (entrance, exit, emphasis, start) = {
        let slide = slide_mut(s, &source_slide)?;
        if slide.object(&from).is_some() {
            let o = find_object_mut(slide, &from)?;
            (
                o.entrance.clone(),
                o.exit.clone(),
                o.emphasis.clone(),
                o.timing.start_ms,
            )
        } else if let Some(owner) = resolve_group_owner(slide, &from) {
            let start = slide
                .group_timing(&from, owner.as_deref())
                .map_or(0, |t| t.start_ms);
            if let Some((g, _)) = slide.group(&from) {
                (
                    g.entrance.clone(),
                    g.exit.clone(),
                    g.emphasis.clone(),
                    start,
                )
            } else {
                (None, None, Vec::new(), start)
            }
        } else {
            find_object_mut(slide, &from)?;
            (None, None, Vec::new(), 0)
        }
    };
    let mut exit = exit;
    if let Some(anim) = &mut exit {
        anim.paragraph_starts_ms = None;
    }
    let entrance_for = |allows_starts: bool| {
        entrance.clone().map(|mut anim| {
            if !allows_starts && anim.paragraph_starts_ms.take().is_some() {
                anim.sequence = coursecraft_course::Sequence::AsOne;
            } else if anim.sequence != coursecraft_course::Sequence::ByParagraph {
                anim.paragraph_starts_ms = None;
            }
            anim
        })
    };
    let slide = slide_mut(s, &sid)?;
    let mut copied = 0;
    for id in &targets {
        if *id == from && source_slide == sid {
            continue;
        }
        if slide.object(id).is_some() {
            let o = find_object_mut(slide, id)?;
            o.entrance = entrance_for(o.kind.allows_paragraph_starts());
            o.exit = exit.clone();
            let (t_start, t_end) = (o.timing.start_ms, o.timing.end_ms);
            o.emphasis = emphasis
                .iter()
                .map(|e| coursecraft_course::Emphasis {
                    start_ms: copied_emphasis_start(e, start, t_start, t_end),
                    ..e.clone()
                })
                .collect();
        } else if let Some(owner) = resolve_group_owner(slide, id) {
            let timing =
                slide
                    .group_timing(id, owner.as_deref())
                    .unwrap_or(coursecraft_course::Timing {
                        start_ms: 0,
                        end_ms: None,
                    });
            let new_emphasis: Vec<coursecraft_course::Emphasis> = emphasis
                .iter()
                .map(|e| coursecraft_course::Emphasis {
                    start_ms: copied_emphasis_start(e, start, timing.start_ms, timing.end_ms),
                    ..e.clone()
                })
                .collect();
            if entrance.is_some() || exit.is_some() || !new_emphasis.is_empty() {
                let g = ensure_group_record_mut(slide, id, owner.as_deref())?;
                g.entrance = entrance_for(false);
                g.exit = exit.clone();
                g.emphasis = new_emphasis;
            } else {
                if let Some(groups) = groups_list_mut(slide, owner.as_deref())
                    && let Some(g) = groups.iter_mut().find(|g| g.id == *id)
                {
                    g.entrance = None;
                    g.exit = None;
                    g.emphasis.clear();
                }
                prune_plain_empty_group(slide, id, owner.as_deref());
            }
        } else {
            find_object_mut(slide, id)?;
        }
        copied += 1;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "copied": copied }))
}

const MOTION_COORD_LIMIT: f32 = 100000.0;

fn motion_coord_ok(pt: &Point) -> bool {
    pt.x.is_finite()
        && pt.y.is_finite()
        && pt.x.abs() <= MOTION_COORD_LIMIT
        && pt.y.abs() <= MOTION_COORD_LIMIT
}

fn check_motion_points(cmd: &str, points: &[Point]) -> Result<()> {
    if points.len() < 2 || points.len() > 100 {
        return Err(bad(cmd, "motion path points must be 2..=100"));
    }
    if !points.iter().all(motion_coord_ok) {
        return Err(bad(
            cmd,
            "motion path points must be finite and within ±100000",
        ));
    }
    Ok(())
}

/// Same bounds as the validator: empty, or one entry per segment, every
/// control finite and within ±100000.
fn check_motion_controls(cmd: &str, controls: &[Option<[Point; 2]>], points: usize) -> Result<()> {
    if !controls.is_empty() && controls.len() != points.saturating_sub(1) {
        return Err(bad(
            cmd,
            "motion path controls must be empty or one entry per segment",
        ));
    }
    if !controls.iter().flatten().flatten().all(motion_coord_ok) {
        return Err(bad(
            cmd,
            "motion path controls must be finite and within ±100000",
        ));
    }
    Ok(())
}

/// The shape a `preset` (with its optional `size`) asks for. It replaces the points and the
/// controls, so it cannot come with either, nor with `relative: false`: a preset's points are
/// offsets.
fn motion_preset_shape(cmd: &str, p: &Json) -> Result<Option<MotionShape>> {
    let preset: Option<MotionPreset> = opt(cmd, p, "preset")?;
    let size: Option<f32> = opt(cmd, p, "size")?;
    let Some(preset) = preset else {
        return if size.is_some() {
            Err(bad(cmd, "size only goes with a preset"))
        } else {
            Ok(None)
        };
    };
    if ["points", "controls"].iter().any(|k| p.get(*k).is_some()) {
        return Err(bad(cmd, "give either a preset or points, not both"));
    }
    if p.get("relative").and_then(Json::as_bool) == Some(false) {
        return Err(bad(cmd, "a preset path is relative to the object"));
    }
    let size = size.unwrap_or(MOTION_PRESET_SIZE);
    if !(MOTION_PRESET_SIZE_RANGE.0..=MOTION_PRESET_SIZE_RANGE.1).contains(&size) {
        return Err(bad(cmd, "preset size must be 1..=10000"));
    }
    Ok(Some(preset.shape(size)))
}

/// Same bounds as the validator for a motion path's `repeat` and `speed_px_s`.
fn check_motion_timing(cmd: &str, repeat: Option<u32>, speed_px_s: Option<f32>) -> Result<()> {
    if repeat.is_some_and(|n| !(1..=MAX_MOTION_REPEAT).contains(&n)) {
        return Err(bad(cmd, "motion path repeat must be 1..=1000"));
    }
    if speed_px_s.is_some_and(|s| !(MOTION_SPEED_RANGE.0..=MOTION_SPEED_RANGE.1).contains(&s)) {
        return Err(bad(cmd, "motion path speed_px_s must be 1..=10000"));
    }
    Ok(())
}

/// A motion path's timeline start: at most the longest timeline.
fn check_motion_start(cmd: &str, start_ms: Option<u32>) -> Result<()> {
    if start_ms.is_some_and(|ms| ms > coursecraft_course::MAX_TIMELINE_DURATION_MS) {
        return Err(bad(
            cmd,
            "motion path start_ms is past the longest timeline",
        ));
    }
    Ok(())
}

pub(super) fn object_add_motion_path(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.add_motion_path";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let points: Option<Vec<Point>> = opt(C, p, "points")?;
    let duration_ms: Option<u32> = opt(C, p, "duration_ms")?;
    let easing: Option<Easing> = opt(C, p, "easing")?;
    let relative: Option<bool> = opt(C, p, "relative")?;
    let controls: Option<MotionControls> = opt(C, p, "controls")?;
    let orient: Option<bool> = opt(C, p, "orient")?;
    let reverse: Option<bool> = opt(C, p, "reverse")?;
    let auto_reverse: Option<bool> = opt(C, p, "auto_reverse")?;
    let start_ms: Option<u32> = opt(C, p, "start_ms")?;
    let clock: Option<MotionPathClock> = opt(C, p, "clock")?;
    let restart: Option<MotionPathRestart> = opt(C, p, "restart")?;
    let repeat: Option<u32> = opt(C, p, "repeat")?;
    let speed_px_s: Option<f32> = opt(C, p, "speed_px_s")?;
    check_motion_timing(C, repeat, speed_px_s)?;
    check_motion_start(C, start_ms)?;
    let (points, controls) = match motion_preset_shape(C, p)? {
        Some(shape) => (Some(shape.points), Some(shape.controls)),
        None => (points, controls),
    };

    let points =
        points.unwrap_or_else(|| vec![Point { x: 0.0, y: 0.0 }, Point { x: 200.0, y: 0.0 }]);
    check_motion_points(C, &points)?;
    let controls = controls.unwrap_or_default();
    check_motion_controls(C, &controls, points.len())?;
    let duration_ms = duration_ms.unwrap_or(1000);
    if !(1..=60000).contains(&duration_ms) {
        return Err(bad(C, "motion path duration_ms must be 1..=60000"));
    }
    let easing = easing.unwrap_or_default();
    let relative = relative.unwrap_or(true);

    let slide = slide_mut(s, &sid)?;
    let target = find_object_mut(slide, &oid)?;
    if target.motion_paths.len() >= 20 {
        return Err(bad(C, "object cannot have more than 20 motion paths"));
    }

    let next_num = (1..)
        .find(|n| {
            let candidate = format!("path{n}");
            !target.motion_paths.iter().any(|mp| mp.id == candidate)
        })
        .unwrap_or(1);
    let id = format!("path{next_num}");

    target.motion_paths.push(MotionPath {
        clock: clock.unwrap_or_default(),
        id: id.clone(),
        start_ms,
        points,
        duration_ms,
        easing,
        relative,
        controls,
        orient: orient.unwrap_or(false),
        reverse: reverse.unwrap_or(false),
        auto_reverse: auto_reverse.unwrap_or(false),
        restart: restart.unwrap_or_default(),
        repeat: repeat.unwrap_or(1),
        speed_px_s,
    });
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn object_update_motion_path(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.update_motion_path";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let path_id: String = req(C, p, "path")?;
    let points: Option<Vec<Point>> = opt(C, p, "points")?;
    let duration_ms: Option<u32> = opt(C, p, "duration_ms")?;
    let easing: Option<Easing> = opt(C, p, "easing")?;
    let relative: Option<bool> = opt(C, p, "relative")?;
    let controls: Option<MotionControls> = opt(C, p, "controls")?;
    let orient: Option<bool> = opt(C, p, "orient")?;
    let reverse: Option<bool> = opt(C, p, "reverse")?;
    let auto_reverse: Option<bool> = opt(C, p, "auto_reverse")?;
    let restart: Option<MotionPathRestart> = opt(C, p, "restart")?;
    let repeat: Option<u32> = opt(C, p, "repeat")?;
    let speed_px_s: Option<f32> = opt(C, p, "speed_px_s")?;
    check_motion_timing(C, repeat, speed_px_s)?;
    let start_ms: Option<Option<u32>> = match p.get("start_ms") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(_) => Some(opt(C, p, "start_ms")?),
    };
    if let Some(start) = start_ms {
        check_motion_start(C, start)?;
    }
    let clock: Option<MotionPathClock> = opt(C, p, "clock")?;
    let (points, controls, relative) = match motion_preset_shape(C, p)? {
        Some(shape) => (Some(shape.points), Some(shape.controls), Some(true)),
        None => (points, controls, relative),
    };

    if let Some(ref pts) = points {
        check_motion_points(C, pts)?;
    }
    if let Some(d) = duration_ms
        && !(1..=60000).contains(&d)
    {
        return Err(bad(C, "motion path duration_ms must be 1..=60000"));
    }

    let slide = slide_mut(s, &sid)?;
    let target = find_object_mut(slide, &oid)?;
    let path = target
        .motion_paths
        .iter_mut()
        .find(|mp| mp.id == path_id)
        .ok_or_else(|| {
            EngineError::NotFound(format!(
                "motion path {path_id:?} not found on object {oid:?}"
            ))
        })?;

    let new_controls = match (controls, points.as_ref()) {
        (Some(c), _) => Some(c),
        (None, Some(pts)) => Some(path.controls_for_points(pts)),
        (None, None) => None,
    };
    if let Some(ref c) = new_controls {
        let count = points.as_ref().map_or(path.points.len(), Vec::len);
        check_motion_controls(C, c, count)?;
    }
    if let Some(pts) = points {
        path.points = pts;
    }
    if let Some(c) = new_controls {
        path.controls = c;
    }
    if let Some(v) = orient {
        path.orient = v;
    }
    if let Some(v) = reverse {
        path.reverse = v;
    }
    if let Some(v) = auto_reverse {
        path.auto_reverse = v;
    }
    if let Some(d) = duration_ms {
        path.duration_ms = d;
    }
    // A new duration times the path again; a speed given with it wins.
    if p.get("speed_px_s").is_some() || duration_ms.is_some() {
        path.speed_px_s = speed_px_s;
    }
    if let Some(n) = repeat {
        path.repeat = n;
    }
    if let Some(e) = easing {
        path.easing = e;
    }
    if let Some(r) = relative {
        path.relative = r;
    }
    if let Some(start) = start_ms {
        path.start_ms = start;
    }
    if let Some(c) = clock {
        path.clock = c;
    }
    if let Some(r) = restart {
        path.restart = r;
    }

    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_remove_motion_path(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.remove_motion_path";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let path_id: String = req(C, p, "path")?;

    let slide = slide_mut(s, &sid)?;
    let target = find_object_mut(slide, &oid)?;
    let pos = target
        .motion_paths
        .iter()
        .position(|mp| mp.id == path_id)
        .ok_or_else(|| {
            EngineError::NotFound(format!(
                "motion path {path_id:?} not found on object {oid:?}"
            ))
        })?;
    target.motion_paths.remove(pos);

    // Triggers naming the removed path cannot run again: remove them in the
    // same undo step so the course stays valid.
    slide
        .triggers
        .retain(|t| !trigger_references_path(t, &oid, &path_id));
    for l in &mut slide.layers {
        l.triggers
            .retain(|t| !trigger_references_path(t, &oid, &path_id));
    }

    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

fn trigger_references_path(t: &Trigger, obj_id: &str, path_id: &str) -> bool {
    if let Action::MoveOnPath {
        ref object,
        ref path,
    } = t.action
        && object == obj_id
        && path == path_id
    {
        return true;
    }
    if let Event::AnimationCompletes {
        ref object,
        path: Some(ref path),
    } = t.when
        && object == obj_id
        && path == path_id
    {
        return true;
    }
    false
}
