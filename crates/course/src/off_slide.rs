//! Shared off-slide reachability analysis (M100 s14b).
//!
//! An object that rests completely outside the slide is still reachable by a
//! screen reader, the keyboard or autoplay audio unless a motion path, a trigger
//! or a state can bring it onto the slide. Validation and the accessibility
//! audit both use this module so they always agree.

use crate::{
    Action, Course, MotionPath, Object, ObjectKind, Point, Rect, Slide, StateDef, Trigger,
};

/// One object that stays completely off the slide and cannot be brought onto it
/// by any motion path, trigger or state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffSlideObject {
    pub id: String,
    pub label: String,
    pub layer: Option<String>,
}

/// Most flattened path points sampled for one path.
const MAX_PATH_SAMPLES: usize = 4096;
/// Paths with more anchors than this are sampled by their anchors only, so a
/// hostile course cannot make curve flattening allocate without a bound.
const MAX_CURVE_ANCHORS: usize = 256;
/// Most path points sampled for one object before giving up.
const MAX_OBJECT_SAMPLES: usize = 100_000;

/// Whether `frame` rotated by `rotation` degrees lies completely outside `slide`
/// (touching an edge counts as outside). Non-finite frames or negative sizes are
/// reported as not outside, so hostile input never claims to be off-slide.
pub(crate) fn object_completely_outside_slide(
    frame: Rect,
    rotation: f32,
    slide: crate::Size,
) -> bool {
    if ![frame.x, frame.y, frame.w, frame.h, rotation]
        .iter()
        .all(|v| v.is_finite())
        || frame.w < 0.0
        || frame.h < 0.0
    {
        return false;
    }
    let sw = slide.w as f32;
    let sh = slide.h as f32;
    let cx = frame.x + frame.w * 0.5;
    let cy = frame.y + frame.h * 0.5;
    let hw = frame.w * 0.5;
    let hh = frame.h * 0.5;
    let (sin, cos) = rotation.to_radians().sin_cos();
    let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (lx, ly) in corners {
        let x = cx + lx * cos - ly * sin;
        let y = cy + lx * sin + ly * cos;
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    max_x <= 0.0 || min_x >= sw || max_y <= 0.0 || min_y >= sh
}

/// The objects on `slide` that rest completely off the slide and cannot be
/// brought onto it (or shown on it) by a motion path, trigger or state.
///
/// Audio and spotlight objects, placeholders, scroll-panel children and objects
/// hidden in the editor are skipped. Base-layer objects come first, then each
/// layer in slide order.
#[must_use]
pub fn off_slide_unreachable_objects(course: &Course, slide: &Slide) -> Vec<OffSlideObject> {
    let triggers = collect_triggers(course, slide);
    let slide_size = course.slide_size;
    let mut out = Vec::new();
    let base = slide.objects.iter().map(|o| (o, None::<&str>));
    let layered = slide.layers.iter().flat_map(|layer| {
        layer
            .objects
            .iter()
            .map(move |o| (o, Some(layer.id.as_str())))
    });
    for (object, layer) in base.chain(layered) {
        if skip_object(object) {
            continue;
        }
        if !object_completely_outside_slide(object.frame, object.rotation, slide_size) {
            continue;
        }
        if object_can_reach_slide(slide, slide_size, &triggers, object) {
            continue;
        }
        let label = if object.name.trim().is_empty() {
            object.id.clone()
        } else {
            object.name.clone()
        };
        out.push(OffSlideObject {
            id: object.id.clone(),
            label,
            layer: layer.map(str::to_owned),
        });
    }
    out
}

/// The once-per-slide summary used by Validation and the accessibility audit.
/// At most five names appear inline; `objects` still carries every id.
#[must_use]
pub fn off_slide_summary(off: &[OffSlideObject]) -> String {
    let names: Vec<String> = off
        .iter()
        .take(5)
        .map(|o| format!("{:?}", o.label))
        .collect();
    let mut preview = names.join(", ");
    if off.len() > 5 {
        preview.push_str(", …");
    }
    if off.len() == 1 {
        format!(
            "1 object is off the slide and can still be read by screen readers, reached by keyboard, or play sound: {preview}."
        )
    } else {
        format!(
            "{} objects are off the slide and can still be read by screen readers, reached by keyboard, or play sound: {preview}.",
            off.len()
        )
    }
}

fn skip_object(object: &Object) -> bool {
    matches!(
        object.kind,
        ObjectKind::Audio { .. } | ObjectKind::Spotlight { .. }
    ) || object.is_placeholder()
        || object.panel.is_some()
        || object.editor_hidden
}

fn collect_triggers<'a>(course: &'a Course, slide: &'a Slide) -> Vec<&'a Trigger> {
    let mut out = Vec::new();
    out.extend(slide.triggers.iter().filter(|t| !t.disabled));
    for layer in &slide.layers {
        out.extend(layer.triggers.iter().filter(|t| !t.disabled));
    }
    // A play slide also runs its parent master's and layout's triggers.
    let is_play_slide = course
        .play_slide(&slide.id)
        .is_some_and(|found| found.id == slide.id);
    if is_play_slide && let Some(master_id) = slide.master.as_deref() {
        for master in course.master_chain(master_id) {
            out.extend(master.triggers.iter().filter(|t| !t.disabled));
        }
    }
    out
}

fn is_interactive_group(slide: &Slide, group_id: &str) -> bool {
    slide
        .groups
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.groups.iter()))
        .any(|group| group.id == group_id && group.interactive)
}

fn target_matches(slide: &Slide, object: &Object, target: &str) -> bool {
    if target == object.id {
        return true;
    }
    object.group.as_deref() == Some(target) && is_interactive_group(slide, target)
}

fn object_can_reach_slide(
    slide: &Slide,
    slide_size: crate::Size,
    triggers: &[&Trigger],
    object: &Object,
) -> bool {
    let mut samples = 0usize;

    // Timeline-started motion paths, in start order, each starting from where
    // the one before left the object (the resting offset accumulates).
    let mut timeline: Vec<&MotionPath> = object
        .motion_paths
        .iter()
        .filter(|path| path.start_ms.is_some())
        .collect();
    timeline.sort_by_key(|path| path.start_ms.unwrap_or(0));
    let mut base_offset = (0.0_f32, 0.0_f32);
    for path in timeline {
        let points = sampled_points(path);
        if path_reaches(object, slide_size, path, base_offset, &points, &mut samples) {
            return true;
        }
        if let Some(rest) = resting_point(path, &points) {
            base_offset = if path.relative {
                (base_offset.0 + rest.x, base_offset.1 + rest.y)
            } else {
                (rest.x - object.frame.x, rest.y - object.frame.y)
            };
        }
    }

    // Trigger-started paths and other trigger actions.
    for trigger in triggers {
        match &trigger.action {
            Action::MoveOnPath {
                object: target,
                path: path_id,
            } if target_matches(slide, object, target) => {
                let Some(path) = object.motion_paths.iter().find(|p| p.id == *path_id) else {
                    // A trigger names a path we cannot inspect: exclude conservatively.
                    return true;
                };
                let points = sampled_points(path);
                if path_reaches(object, slide_size, path, (0.0, 0.0), &points, &mut samples)
                    || path_reaches(object, slide_size, path, base_offset, &points, &mut samples)
                {
                    return true;
                }
            }
            Action::Emphasize { object: target, .. } if target_matches(slide, object, target) => {
                // An emphasis effect can grow an edge-adjacent object onto the slide.
                return true;
            }
            _ => {}
        }
    }

    // States reachable through the initial state or a change-state trigger.
    for state in &object.states {
        let reachable = object.initial_state == state.name
            || triggers.iter().any(|trigger| {
                matches!(
                    &trigger.action,
                    Action::ChangeState { object: target, state: to }
                        if to == &state.name && target_matches(slide, object, target)
                )
            });
        if reachable && state_reaches(object, slide_size, state) {
            return true;
        }
    }
    false
}

fn sampled_points(path: &MotionPath) -> Vec<Point> {
    if path.points.len() > MAX_CURVE_ANCHORS {
        path.points.iter().take(MAX_PATH_SAMPLES).copied().collect()
    } else {
        path.flattened()
            .into_iter()
            .take(MAX_PATH_SAMPLES)
            .collect()
    }
}

fn resting_point(path: &MotionPath, points: &[Point]) -> Option<Point> {
    // Without reverse/auto-reverse the object ends at the last point; reverse
    // alone ends at the first; auto-reverse returns to where it started.
    let at_last = path.reverse == path.auto_reverse;
    if at_last {
        points.last().copied()
    } else {
        points.first().copied()
    }
}

fn path_reaches(
    object: &Object,
    slide_size: crate::Size,
    path: &MotionPath,
    base_offset: (f32, f32),
    points: &[Point],
    samples: &mut usize,
) -> bool {
    for point in points {
        if *samples >= MAX_OBJECT_SAMPLES {
            return false;
        }
        *samples = samples.saturating_add(1);
        let (dx, dy) = if path.relative {
            (base_offset.0 + point.x, base_offset.1 + point.y)
        } else {
            (point.x - object.frame.x, point.y - object.frame.y)
        };
        let moved = Rect {
            x: object.frame.x + dx,
            y: object.frame.y + dy,
            w: object.frame.w,
            h: object.frame.h,
        };
        if !object_completely_outside_slide(moved, object.rotation, slide_size) {
            return true;
        }
        if path.orient {
            // Turning along the path can sweep the frame by up to its bounding
            // radius: test a conservative square about the centre.
            let diagonal = object.frame.w * object.frame.w + object.frame.h * object.frame.h;
            let radius = diagonal.max(0.0).sqrt() * 0.5;
            if radius.is_finite() {
                let cx = moved.x + object.frame.w * 0.5;
                let cy = moved.y + object.frame.h * 0.5;
                let swept = Rect {
                    x: cx - radius,
                    y: cy - radius,
                    w: radius * 2.0,
                    h: radius * 2.0,
                };
                if !object_completely_outside_slide(swept, 0.0, slide_size) {
                    return true;
                }
            }
        }
    }
    false
}

fn state_reaches(object: &Object, slide_size: crate::Size, state: &StateDef) -> bool {
    let base = state.frame.unwrap_or(object.frame);
    let scale = state.scale.map_or(1.0, |value| {
        if value.is_finite() {
            value.clamp(crate::MIN_STATE_SCALE, crate::MAX_STATE_SCALE)
        } else {
            1.0
        }
    });
    let cx = base.x + base.w * 0.5;
    let cy = base.y + base.h * 0.5;
    let scaled = Rect {
        x: cx - base.w * scale * 0.5,
        y: cy - base.h * scale * 0.5,
        w: base.w * scale,
        h: base.h * scale,
    };
    let rotation = state.rotation.unwrap_or(object.rotation);
    if !object_completely_outside_slide(scaled, rotation, slide_size) {
        return true;
    }
    for extra in &state.extras {
        let frame = Rect {
            x: scaled.x + extra.frame.x,
            y: scaled.y + extra.frame.y,
            w: extra.frame.w,
            h: extra.frame.h,
        };
        if !object_completely_outside_slide(frame, rotation + extra.rotation, slide_size) {
            return true;
        }
    }
    false
}
