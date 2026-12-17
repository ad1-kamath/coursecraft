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

type Aabb = (f64, f64, f64, f64);

fn rotated_aabb_f64(x: f64, y: f64, w: f64, h: f64, rotation_deg: f64) -> Option<Aabb> {
    if ![x, y, w, h, rotation_deg].iter().all(|v| v.is_finite()) || w < 0.0 || h < 0.0 {
        return None;
    }
    let hw = w * 0.5;
    let hh = h * 0.5;
    let cx = x + hw;
    let cy = y + hh;
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let ex = hw * cos.abs() + hh * sin.abs();
    let ey = hw * sin.abs() + hh * cos.abs();
    let min_x = cx - ex;
    let max_x = cx + ex;
    let min_y = cy - ey;
    let max_y = cy + ey;
    if ![min_x, max_x, min_y, max_y].iter().all(|v| v.is_finite()) {
        return None;
    }
    Some((min_x, max_x, min_y, max_y))
}

fn rotated_aabb(frame: Rect, rotation: f32) -> Option<Aabb> {
    rotated_aabb_f64(
        f64::from(frame.x),
        f64::from(frame.y),
        f64::from(frame.w),
        f64::from(frame.h),
        f64::from(rotation),
    )
}

fn translate_aabb(aabb: Aabb, dx: f64, dy: f64) -> Option<Aabb> {
    let translated = (aabb.0 + dx, aabb.1 + dx, aabb.2 + dy, aabb.3 + dy);
    [translated.0, translated.1, translated.2, translated.3]
        .iter()
        .all(|v| v.is_finite())
        .then_some(translated)
}

fn aabb_intersects_slide(aabb: Aabb, slide: crate::Size) -> bool {
    let (min_x, max_x, min_y, max_y) = aabb;
    let sw = f64::from(slide.w);
    let sh = f64::from(slide.h);
    max_x > 0.0 && min_x < sw && max_y > 0.0 && min_y < sh
}

/// Whether translating `aabb` linearly from offset `start` to `end` intersects
/// the open slide interior `(0, slide.w) × (0, slide.h)` at any `t ∈ [0, 1]`.
fn segment_aabb_intersects_slide(
    aabb: Aabb,
    start: (f64, f64),
    end: (f64, f64),
    slide: crate::Size,
) -> bool {
    let (min_x, max_x, min_y, max_y) = aabb;
    let sw = f64::from(slide.w);
    let sh = f64::from(slide.h);
    let rx_min = -max_x;
    let rx_max = sw - min_x;
    let ry_min = -max_y;
    let ry_max = sh - min_y;
    if ![
        rx_min, rx_max, ry_min, ry_max, start.0, start.1, end.0, end.1,
    ]
    .iter()
    .all(|v| v.is_finite())
        || rx_min >= rx_max
        || ry_min >= ry_max
    {
        return false;
    }

    let mut t_min = 0.0_f64;
    let mut t_min_strict = false;
    let mut t_max = 1.0_f64;
    let mut t_max_strict = false;

    for (u0, u1, lo, hi) in [
        (start.0, end.0, rx_min, rx_max),
        (start.1, end.1, ry_min, ry_max),
    ] {
        let du = u1 - u0;
        if !du.is_finite() {
            return false;
        }
        if du == 0.0 {
            if !(u0 > lo && u0 < hi) {
                return false;
            }
            continue;
        }
        let (a, b) = if du > 0.0 {
            ((lo - u0) / du, (hi - u0) / du)
        } else {
            ((hi - u0) / du, (lo - u0) / du)
        };
        if a.is_nan() || b.is_nan() {
            return false;
        }
        if a > t_min {
            t_min = a;
            t_min_strict = true;
        } else if a == t_min {
            t_min_strict = true;
        }
        if b < t_max {
            t_max = b;
            t_max_strict = true;
        } else if b == t_max {
            t_max_strict = true;
        }
    }

    t_min < t_max || (t_min == t_max && !t_min_strict && !t_max_strict)
}

/// Whether `frame` rotated by `rotation` degrees lies completely outside `slide`
/// (touching an edge counts as outside). Non-finite frames or negative sizes are
/// reported as not outside, so hostile input never claims to be off-slide.
pub(crate) fn object_completely_outside_slide(
    frame: Rect,
    rotation: f32,
    slide: crate::Size,
) -> bool {
    rotated_aabb(frame, rotation).is_some_and(|aabb| !aabb_intersects_slide(aabb, slide))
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
    let mut base_offset = (0.0_f64, 0.0_f64);
    for path in timeline {
        let points = sampled_points(path);
        if path_reaches(object, slide_size, path, base_offset, &points, &mut samples) {
            return true;
        }
        if let Some(rest) = resting_point(path, &points)
            && rest.x.is_finite()
            && rest.y.is_finite()
        {
            let next = if path.relative {
                (
                    base_offset.0 + f64::from(rest.x),
                    base_offset.1 + f64::from(rest.y),
                )
            } else {
                (
                    f64::from(rest.x) - f64::from(object.frame.x),
                    f64::from(rest.y) - f64::from(object.frame.y),
                )
            };
            if next.0.is_finite() && next.1.is_finite() {
                base_offset = next;
            }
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
    base_offset: (f64, f64),
    points: &[Point],
    samples: &mut usize,
) -> bool {
    let Some(base_aabb) = rotated_aabb(object.frame, object.rotation) else {
        return false;
    };
    let orient_aabb = if path.orient {
        let w = f64::from(object.frame.w);
        let h = f64::from(object.frame.h);
        let cx = f64::from(object.frame.x) + w * 0.5;
        let cy = f64::from(object.frame.y) + h * 0.5;
        let radius = w.hypot(h) * 0.5;
        let swept = (cx - radius, cx + radius, cy - radius, cy + radius);
        [swept.0, swept.1, swept.2, swept.3]
            .iter()
            .all(|v| v.is_finite())
            .then_some(swept)
    } else {
        None
    };

    let mut prev_offset: Option<(f64, f64)> = None;
    for point in points {
        if *samples >= MAX_OBJECT_SAMPLES {
            return false;
        }
        *samples = samples.saturating_add(1);
        if !point.x.is_finite() || !point.y.is_finite() {
            prev_offset = None;
            continue;
        }
        let (dx, dy) = if path.relative {
            (
                base_offset.0 + f64::from(point.x),
                base_offset.1 + f64::from(point.y),
            )
        } else {
            (
                f64::from(point.x) - f64::from(object.frame.x),
                f64::from(point.y) - f64::from(object.frame.y),
            )
        };
        if !dx.is_finite() || !dy.is_finite() {
            prev_offset = None;
            continue;
        }
        if translate_aabb(base_aabb, dx, dy)
            .is_some_and(|aabb| aabb_intersects_slide(aabb, slide_size))
        {
            return true;
        }
        if let Some(swept) = orient_aabb
            && translate_aabb(swept, dx, dy)
                .is_some_and(|aabb| aabb_intersects_slide(aabb, slide_size))
        {
            return true;
        }
        if let Some(prev) = prev_offset {
            if segment_aabb_intersects_slide(base_aabb, prev, (dx, dy), slide_size) {
                return true;
            }
            if let Some(swept) = orient_aabb
                && segment_aabb_intersects_slide(swept, prev, (dx, dy), slide_size)
            {
                return true;
            }
        }
        prev_offset = Some((dx, dy));
    }
    false
}

fn state_reaches(object: &Object, slide_size: crate::Size, state: &StateDef) -> bool {
    let base = state.frame.unwrap_or(object.frame);
    let rotation = state.rotation.unwrap_or(object.rotation);
    if ![base.x, base.y, base.w, base.h, rotation]
        .iter()
        .all(|v| v.is_finite())
        || base.w < 0.0
        || base.h < 0.0
    {
        return false;
    }
    let scale = state.scale.map_or(1.0_f64, |value| {
        if value.is_finite() {
            f64::from(value.clamp(crate::MIN_STATE_SCALE, crate::MAX_STATE_SCALE))
        } else {
            1.0
        }
    });
    let bw = f64::from(base.w);
    let bh = f64::from(base.h);
    let sw = bw * scale;
    let sh = bh * scale;
    let cx = f64::from(base.x) + bw * 0.5;
    let cy = f64::from(base.y) + bh * 0.5;
    let sx = cx - sw * 0.5;
    let sy = cy - sh * 0.5;
    let rot = f64::from(rotation);
    if rotated_aabb_f64(sx, sy, sw, sh, rot)
        .is_some_and(|aabb| aabb_intersects_slide(aabb, slide_size))
    {
        return true;
    }
    for extra in &state.extras {
        if ![
            extra.frame.x,
            extra.frame.y,
            extra.frame.w,
            extra.frame.h,
            extra.rotation,
        ]
        .iter()
        .all(|v| v.is_finite())
            || extra.frame.w < 0.0
            || extra.frame.h < 0.0
        {
            continue;
        }
        let ex = sx + f64::from(extra.frame.x);
        let ey = sy + f64::from(extra.frame.y);
        let ew = f64::from(extra.frame.w);
        let eh = f64::from(extra.frame.h);
        let erot = rot + f64::from(extra.rotation);
        if rotated_aabb_f64(ex, ey, ew, eh, erot)
            .is_some_and(|aabb| aabb_intersects_slide(aabb, slide_size))
        {
            return true;
        }
    }
    false
}
