//! Spotlight commands and the helpers that keep a spotlight's targets and frame consistent
//! when objects are deleted, ungrouped, pasted or moved.

use coursecraft_course::{
    AnimEffect, Animation, Easing, Object, ObjectKind, Rect, SPOTLIGHT_DEFAULT_OPACITY,
    SPOTLIGHT_DEFAULT_PADDING, SPOTLIGHT_MAX_PADDING, Sequence, ShapeKind, Slide, SpotlightHole,
};
use serde_json::Value as Json;

use super::object::{all_group_ids, find_object_mut, frame_bbox, layer_objects_ref};
use super::{bad, keep_valid, obj, opt, req, slide_mut};
use crate::{EngineError, Result, Session};

/// The default entrance or exit of a new spotlight: Fade, 500 ms.
pub(super) fn default_fade() -> Animation {
    Animation {
        effect: AnimEffect {
            id: "fade".into(),
            ..AnimEffect::default()
        },
        duration_ms: 500,
        easing: Easing::default(),
        sequence: Sequence::default(),
        paragraph_starts_ms: None,
    }
}

/// Clamp a spotlight's opacity to 0..=1 (not-a-number falls back to the default).
pub(super) fn clamp_opacity(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        SPOTLIGHT_DEFAULT_OPACITY
    }
}

/// Clamp a spotlight's padding to 0..=[`SPOTLIGHT_MAX_PADDING`] (not-a-number falls back to the
/// default).
pub(super) fn clamp_padding(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, SPOTLIGHT_MAX_PADDING)
    } else {
        SPOTLIGHT_DEFAULT_PADDING
    }
}

fn finite(rect: Rect) -> bool {
    [rect.x, rect.y, rect.w, rect.h]
        .iter()
        .all(|v| v.is_finite())
}

/// The resting frame of one target: an object's frame, or the bounds of a group's members.
fn target_rect(objects: &[Object], target: &str) -> Option<Rect> {
    if let Some(found) = objects.iter().find(|o| o.id == target) {
        if matches!(found.kind, ObjectKind::Spotlight { .. }) || !finite(found.frame) {
            return None;
        }
        return Some(found.frame);
    }
    frame_bbox(
        objects
            .iter()
            .filter(|o| o.group.as_deref() == Some(target) && finite(o.frame))
            .map(|o| o.frame),
    )
}

/// The first moment a target shows: an object's start, or the earliest start in its group.
fn target_start(objects: &[Object], target: &str) -> Option<u32> {
    if let Some(found) = objects.iter().find(|o| o.id == target) {
        return Some(found.timing.start_ms);
    }
    objects
        .iter()
        .filter(|o| o.group.as_deref() == Some(target))
        .map(|o| o.timing.start_ms)
        .min()
}

/// The union of the targets' resting frames; targets that do not resolve are left out.
pub(super) fn union_of_targets(objects: &[Object], targets: &[String]) -> Option<Rect> {
    frame_bbox(targets.iter().filter_map(|t| target_rect(objects, t)))
}

/// The earliest start among the targets.
pub(super) fn earliest_start(objects: &[Object], targets: &[String]) -> Option<u32> {
    targets
        .iter()
        .filter_map(|t| target_start(objects, t))
        .min()
}

/// Refuse targets a spotlight cannot follow, naming the offending id, and return the list
/// without duplicates. Targets are objects or groups on the spotlight's own layer.
pub(super) fn check_targets(
    cmd: &str,
    slide: &Slide,
    layer: Option<&str>,
    targets: &[String],
) -> Result<Vec<String>> {
    let objects = layer_objects_ref(slide, layer)?;
    let mut kept: Vec<String> = Vec::new();
    for target in targets {
        if let Some(found) = objects.iter().find(|o| o.id == *target) {
            if matches!(found.kind, ObjectKind::Spotlight { .. }) {
                return Err(bad(
                    cmd,
                    format!("target {target:?} is a spotlight; a spotlight cannot target another"),
                ));
            }
            if found.panel.is_some() {
                return Err(bad(
                    cmd,
                    format!("target {target:?} is inside a scrolling panel; it cannot be a target"),
                ));
            }
        } else if objects.iter().any(|o| o.group.as_deref() == Some(target)) {
            // A group on this layer; a member inside a scrolling panel cannot be followed.
            if objects
                .iter()
                .any(|o| o.group.as_deref() == Some(target) && o.panel.is_some())
            {
                return Err(bad(
                    cmd,
                    format!(
                        "target {target:?} has a member inside a scrolling panel; it cannot be a target"
                    ),
                ));
            }
        } else if slide.object(target).is_some() || all_group_ids(slide).contains(target) {
            return Err(bad(
                cmd,
                format!("target {target:?} is on another layer than the spotlight"),
            ));
        } else {
            return Err(EngineError::NotFound(format!(
                "target {target:?} is not on slide {:?}",
                slide.id
            )));
        }
        if !kept.contains(target) {
            kept.push(target.clone());
        }
    }
    Ok(kept)
}

/// Keep every linked spotlight's `frame` equal to the union of its targets' frames. Called by
/// the commands that move or resize objects, in the same step, so undo stays one step.
pub(super) fn sync_frames(slide: &mut Slide) {
    sync_list(&mut slide.objects);
    for layer in &mut slide.layers {
        sync_list(&mut layer.objects);
    }
}

fn sync_list(objects: &mut [Object]) {
    let updates: Vec<(usize, Rect)> = objects
        .iter()
        .enumerate()
        .filter_map(|(index, o)| {
            let ObjectKind::Spotlight { targets, .. } = &o.kind else {
                return None;
            };
            let union = union_of_targets(objects, targets)?;
            (union != o.frame).then_some((index, union))
        })
        .collect();
    for (index, frame) in updates {
        if let Some(o) = objects.get_mut(index) {
            o.set_frame_moving_states(frame);
        }
    }
}

/// Rewrite every spotlight's targets: `replace` maps a target id to the ids that take its
/// place (an empty list drops it). A spotlight left without targets becomes standalone with a
/// rounded rectangle on `emptied_frame` (or on its current frame when that is `None`).
pub(super) fn rewrite_targets(
    slide: &mut Slide,
    emptied_frame: Option<Rect>,
    replace: &dyn Fn(&str) -> Option<Vec<String>>,
) {
    rewrite_list(&mut slide.objects, emptied_frame, replace);
    for layer in &mut slide.layers {
        rewrite_list(&mut layer.objects, emptied_frame, replace);
    }
}

fn rewrite_list(
    objects: &mut [Object],
    emptied_frame: Option<Rect>,
    replace: &dyn Fn(&str) -> Option<Vec<String>>,
) {
    for o in objects {
        let ObjectKind::Spotlight {
            targets,
            shape,
            adjust,
            ..
        } = &mut o.kind
        else {
            continue;
        };
        if targets.is_empty() || !targets.iter().any(|t| replace(t).is_some()) {
            continue;
        }
        let mut next: Vec<String> = Vec::with_capacity(targets.len());
        for target in targets.iter() {
            let ids = replace(target).unwrap_or_else(|| vec![target.clone()]);
            for id in ids {
                if !next.contains(&id) {
                    next.push(id);
                }
            }
        }
        *targets = next;
        if targets.is_empty() {
            *shape = Some(ShapeKind::RoundedRectangle);
            adjust.clear();
            if let Some(frame) = emptied_frame {
                o.set_frame_moving_states(frame);
            }
        }
    }
}

/// Point pasted or duplicated spotlights at the copies: a target that was copied together with
/// the spotlight maps to its copy, any other target keeps its id.
pub(super) fn remap_copied_targets(kind: &mut ObjectKind, map: &dyn Fn(&str) -> Option<String>) {
    let ObjectKind::Spotlight { targets, .. } = kind else {
        return;
    };
    for target in targets.iter_mut() {
        if let Some(copy) = map(target) {
            *target = copy;
        }
    }
}

fn spotlight_ref<'a>(
    cmd: &str,
    slide: &'a Slide,
    id: &str,
) -> Result<(&'a Object, Option<String>)> {
    let (object, layer) = slide.object(id).ok_or_else(|| {
        EngineError::NotFound(format!("object {id:?} is not on slide {:?}", slide.id))
    })?;
    if !matches!(object.kind, ObjectKind::Spotlight { .. }) {
        return Err(bad(cmd, format!("object {id:?} is not a spotlight")));
    }
    Ok((object, layer.map(str::to_owned)))
}

/// `spotlight.set_targets`: replace the objects or groups a spotlight follows.
pub(super) fn spotlight_set_targets(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "spotlight.set_targets";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let targets: Vec<String> = req(C, p, "targets")?;
    let slide = slide_mut(s, &sid)?;
    let layer = spotlight_ref(C, slide, &oid)?.1;
    let targets = check_targets(C, slide, layer.as_deref(), &targets)?;
    let union = union_of_targets(layer_objects_ref(slide, layer.as_deref())?, &targets);
    let object = find_object_mut(slide, &oid)?;
    let ObjectKind::Spotlight {
        targets: stored,
        shape,
        adjust,
        ..
    } = &mut object.kind
    else {
        return Err(bad(C, format!("object {oid:?} is not a spotlight")));
    };
    *stored = targets;
    if stored.is_empty() {
        // Standalone: keep a shape it already has, otherwise a rounded rectangle on its frame.
        if shape.is_none() {
            *shape = Some(ShapeKind::RoundedRectangle);
            adjust.clear();
        }
    } else if let Some(union) = union {
        object.set_frame_moving_states(union);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// `spotlight.set_style`: veil colour, opacity, padding and hole outline (numbers clamp).
pub(super) fn spotlight_set_style(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "spotlight.set_style";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let new_veil: Option<coursecraft_course::Color> = opt(C, p, "veil")?;
    let new_opacity: Option<f32> = opt(C, p, "opacity")?;
    let new_padding: Option<f32> = opt(C, p, "padding")?;
    let new_hole: Option<SpotlightHole> = opt(C, p, "hole")?;
    obj(C, p)?;
    if new_veil.is_none() && new_opacity.is_none() && new_padding.is_none() && new_hole.is_none() {
        return Err(bad(
            C,
            "give at least one of `veil`, `opacity`, `padding`, `hole`",
        ));
    }
    if let Some(veil) = &new_veil
        && !veil.is_valid()
    {
        return Err(bad(
            C,
            format!("veil {:?} is not #RRGGBB or #RRGGBBAA", veil.0),
        ));
    }
    for (name, value) in [("opacity", new_opacity), ("padding", new_padding)] {
        if value.is_some_and(|v| !v.is_finite()) {
            return Err(bad(C, format!("{name} must be a finite number")));
        }
    }
    let slide = slide_mut(s, &sid)?;
    spotlight_ref(C, slide, &oid)?;
    let object = find_object_mut(slide, &oid)?;
    let ObjectKind::Spotlight {
        veil,
        opacity,
        padding,
        hole,
        ..
    } = &mut object.kind
    else {
        return Err(bad(C, format!("object {oid:?} is not a spotlight")));
    };
    if let Some(v) = new_veil {
        *veil = v;
    }
    if let Some(v) = new_opacity {
        *opacity = clamp_opacity(v);
    }
    if let Some(v) = new_padding {
        *padding = clamp_padding(v);
    }
    if let Some(v) = new_hole {
        *hole = v;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}
