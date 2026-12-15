//! Spotlight entrance and exit effect samples (L2).
//!
//! Pure functions of eased time: how opaque the veil is, how big the hole is
//! relative to its resting size, and how far it has grown toward uncovering
//! the whole slide; and [`Player::sample_spotlight`]'s veil and holes, which
//! follow the spotlight's targets. Semantics: `docs/spec/triggers.md` › Spotlight.

use coursecraft_course::{
    Animation, Color, Object, ObjectKind, Rect, ShapeKind, Size, Slide, SpotlightHole, Timing,
};

use crate::{ObjectSample, Player, ease};

/// What an effect does to the veil and hole at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpotlightEffectSample {
    /// Veil opacity multiplier, `0..=1`.
    pub veil_alpha: f32,
    /// Multiplier on the resting hole, `0..=1`.
    pub hole_scale: f32,
    /// `0` = resting size, `1` = big enough to uncover the whole slide.
    pub toward_cover: f32,
}

/// The spotlight at rest: full veil, resting hole.
pub const AT_REST: SpotlightEffectSample = SpotlightEffectSample {
    veil_alpha: 1.0,
    hole_scale: 1.0,
    toward_cover: 0.0,
};

/// Which animation is playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpotlightPhase {
    Entrance,
    Exit,
}

/// Ids with their own sample; must match `SPOTLIGHT_EFFECTS` (tested).
const KNOWN: &[&str] = &["appear", "fade", "grow", "shrink"];

fn sample_of(alpha: f32, scale: f32, cover: f32) -> SpotlightEffectSample {
    SpotlightEffectSample {
        veil_alpha: alpha.clamp(0.0, 1.0),
        hole_scale: scale.clamp(0.0, 1.0),
        toward_cover: cover.clamp(0.0, 1.0),
    }
}

/// Sample effect `id` at `t` in `0..=1` (after easing). Unknown ids play as
/// fade; with `reduced` motion `grow` and `shrink` play as fade.
#[must_use]
pub fn sample_spotlight_effect(
    id: &str,
    phase: SpotlightPhase,
    t: f32,
    reduced: bool,
) -> SpotlightEffectSample {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let id = match id {
        "grow" | "shrink" if reduced => "fade",
        known if KNOWN.contains(&known) => known,
        _ => "fade",
    };
    match (phase, id) {
        (SpotlightPhase::Entrance, "appear") => {
            if t > 0.0 {
                AT_REST
            } else {
                sample_of(0.0, 1.0, 0.0)
            }
        }
        (SpotlightPhase::Entrance, "grow") => sample_of(1.0, t, 0.0),
        (SpotlightPhase::Entrance, "shrink") => sample_of(1.0, 1.0, 1.0 - t),
        (SpotlightPhase::Entrance, _) => sample_of(t, 1.0, 0.0),
        (SpotlightPhase::Exit, "appear") => {
            if t > 0.0 {
                sample_of(0.0, 1.0, 0.0)
            } else {
                AT_REST
            }
        }
        (SpotlightPhase::Exit, "grow") => sample_of(1.0, 1.0, t),
        (SpotlightPhase::Exit, "shrink") => {
            let alpha = if t < 0.8 { 1.0 } else { (1.0 - t) / 0.2 };
            sample_of(alpha, 1.0 - (t / 0.8).min(1.0), 0.0)
        }
        (SpotlightPhase::Exit, _) => sample_of(1.0 - t, 1.0, 0.0),
    }
}

/// Scale at which a hole centred at `centre` with half-extent `half` covers
/// the slide, for rectangular and elliptical holes alike (the farthest slide
/// corner must fall inside the scaled ellipse). Never below 1; non-finite
/// input gives 1.
#[must_use]
pub fn hole_scale_to_cover(centre: (f32, f32), half: (f32, f32), slide: Size) -> f32 {
    let (cx, cy) = centre;
    let hx = half.0.abs().max(1.0);
    let hy = half.1.abs().max(1.0);
    let (w, h) = (slide.w as f32, slide.h as f32);
    let mut scale = 1.0_f32;
    for (x, y) in [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)] {
        let s = ((x - cx) / hx).hypot((y - cy) / hy);
        if s.is_finite() {
            scale = scale.max(s);
        }
    }
    scale
}

/// The outline of one hole.
#[derive(Clone, Debug, PartialEq)]
pub enum HoleOutline {
    /// A shape's own geometry, laid out in the hole's frame and mirrored about
    /// its centre like the object it comes from (`flip_h`, `flip_v`).
    Shape {
        kind: ShapeKind,
        adjust: Vec<f32>,
        flip_h: bool,
        flip_v: bool,
    },
    Rectangle,
    Rounded,
    Ellipse,
}

/// One hole at one instant. The outline is laid out in `frame`, then scaled by
/// `scale` and rotated by `rotation_deg` about the frame centre, then moved by
/// `offset`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpotlightHoleSample {
    pub outline: HoleOutline,
    /// The resting frame grown by the spotlight's padding.
    pub frame: Rect,
    /// The target's sampled translation, in slide pixels.
    pub offset: (f32, f32),
    /// The target's sampled scale times the effect's hole scale.
    pub scale: (f32, f32),
    /// The target's resting plus sampled rotation, clockwise degrees.
    pub rotation_deg: f32,
    /// The target's opacity, `0..=1`: inside the hole the veil is drawn at
    /// `veil_alpha × (1 − weight)`.
    pub weight: f32,
}

/// A spotlight at one instant: the veil over the whole slide and its holes.
#[derive(Clone, Debug, PartialEq)]
pub struct SpotlightSample {
    pub veil: Color,
    /// `opacity × Object.opacity × effect alpha`, `0..=1`.
    pub veil_alpha: f32,
    pub holes: Vec<SpotlightHoleSample>,
}

/// The spotlight's entrance or exit at `clock_ms` on a timeline of
/// `duration_ms`, with the timing rules of an object's entrance and exit.
/// `None` when it is not on screen.
pub(crate) fn effect_at(
    timing: Timing,
    entrance: Option<&Animation>,
    exit: Option<&Animation>,
    clock_ms: u32,
    duration_ms: u32,
    reduced: bool,
) -> Option<SpotlightEffectSample> {
    if clock_ms < timing.start_ms {
        return None;
    }
    let timeline_over = clock_ms >= duration_ms;
    let end_ms = timing.end_ms.unwrap_or(duration_ms);
    if timing.end_ms.is_some_and(|end| clock_ms >= end) {
        return None;
    }
    if exit.is_some() && (clock_ms >= end_ms || timeline_over) {
        return None;
    }
    let play = |anim: &Animation, phase, start: u32, window: u32| {
        let raw = if window == 0 {
            1.0
        } else {
            (clock_ms.saturating_sub(start) as f32 / window as f32).clamp(0.0, 1.0)
        };
        sample_spotlight_effect(&anim.effect.id, phase, ease(anim.easing, raw), reduced)
    };
    if let Some(anim) = exit {
        // As for objects: the exit never starts before the spotlight does.
        let start = end_ms.saturating_sub(anim.duration_ms).max(timing.start_ms);
        if clock_ms >= start && clock_ms < end_ms {
            let window = end_ms.saturating_sub(start);
            return Some(play(anim, SpotlightPhase::Exit, start, window));
        }
    }
    if !timeline_over && let Some(anim) = entrance {
        let start = timing.start_ms;
        let end = start.saturating_add(anim.duration_ms);
        if clock_ms >= start && clock_ms < end {
            return Some(play(
                anim,
                SpotlightPhase::Entrance,
                start,
                anim.duration_ms,
            ));
        }
    }
    Some(AT_REST)
}

/// Whether `r` has a finite position and a positive finite size.
fn usable(r: Rect) -> bool {
    [r.x, r.y, r.w, r.h, r.x + r.w, r.y + r.h]
        .iter()
        .all(|v| v.is_finite())
        && r.w > 0.0
        && r.h > 0.0
}

/// `r` grown by `pad` on each side; `pad` is clamped to `0..=200`.
fn grown(r: Rect, pad: f32) -> Rect {
    let pad = if pad.is_finite() {
        pad.clamp(0.0, 200.0)
    } else {
        0.0
    };
    Rect {
        x: r.x - pad,
        y: r.y - pad,
        w: r.w + 2.0 * pad,
        h: r.h + 2.0 * pad,
    }
}

/// Axis-aligned bounds of `frame` scaled and rotated about its centre, then
/// moved by `offset`. `None` when not finite.
fn moved_bounds(
    frame: Rect,
    offset: (f32, f32),
    scale: (f32, f32),
    rotation_deg: f32,
) -> Option<Rect> {
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let hw = frame.w / 2.0 * scale.0.abs();
    let hh = frame.h / 2.0 * scale.1.abs();
    let ex = (hw * cos).abs() + (hh * sin).abs();
    let ey = (hw * sin).abs() + (hh * cos).abs();
    let cx = frame.x + frame.w / 2.0 + offset.0;
    let cy = frame.y + frame.h / 2.0 + offset.1;
    let r = Rect {
        x: cx - ex,
        y: cy - ey,
        w: 2.0 * ex,
        h: 2.0 * ey,
    };
    [r.x, r.y, r.w, r.h]
        .iter()
        .all(|v| v.is_finite())
        .then_some(r)
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        w: (a.x + a.w).max(b.x + b.w) - x,
        h: (a.y + a.h).max(b.y + b.h) - y,
    }
}

fn opacity01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn finite_or_zero(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Where a hole's target is at this instant.
struct Placed {
    frame: Rect,
    offset: (f32, f32),
    scale: (f32, f32),
    rotation_deg: f32,
    weight: f32,
}

/// `placed` moved by group sample `g` about `pivot` (the group's resting
/// `Slide::group_frame` centre), as the renderer moves a group's members:
/// scale, then turn clockwise, about the pivot, then offset. The group's
/// opacity multiplies the weight.
fn through_group(placed: Placed, g: &ObjectSample, pivot: (f32, f32)) -> Placed {
    let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
    let sx = fin(g.scale.0, 1.0).max(0.0);
    let sy = fin(g.scale.1, 1.0).max(0.0);
    let rot = fin(g.rotation_deg, 0.0);
    let rest = (
        placed.frame.x + placed.frame.w / 2.0,
        placed.frame.y + placed.frame.h / 2.0,
    );
    let dx = (rest.0 + placed.offset.0 - pivot.0) * sx;
    let dy = (rest.1 + placed.offset.1 - pivot.1) * sy;
    let (sin, cos) = rot.to_radians().sin_cos();
    let moved = (
        pivot.0 + dx * cos - dy * sin + fin(g.offset.0, 0.0),
        pivot.1 + dx * sin + dy * cos + fin(g.offset.1, 0.0),
    );
    Placed {
        frame: placed.frame,
        offset: (moved.0 - rest.0, moved.1 - rest.1),
        scale: (placed.scale.0 * sx, placed.scale.1 * sy),
        rotation_deg: placed.rotation_deg + rot,
        weight: placed.weight * opacity01(g.opacity),
    }
}

/// The finished hole: the effect's hole scale, grown toward covering the
/// slide, times the target's own scale. `None` when the target is fully
/// transparent, its frame is unusable, or a number is not finite.
fn finish(
    outline: HoleOutline,
    placed: Placed,
    effect: SpotlightEffectSample,
    slide: Size,
) -> Option<SpotlightHoleSample> {
    let Placed {
        frame,
        offset,
        scale,
        rotation_deg,
        weight,
    } = placed;
    if !usable(frame) || weight.is_nan() || weight <= 0.0 {
        return None;
    }
    let centre = (
        frame.x + frame.w / 2.0 + offset.0,
        frame.y + frame.h / 2.0 + offset.1,
    );
    let (hx, hy) = (frame.w / 2.0 * scale.0.abs(), frame.h / 2.0 * scale.1.abs());
    // A turned hole is only sure to cover what its inscribed circle covers.
    let half = if (rotation_deg % 180.0).abs() < 1e-3 {
        (hx, hy)
    } else {
        (hx.min(hy), hx.min(hy))
    };
    let cover = hole_scale_to_cover(centre, half, slide);
    let k = effect.hole_scale + (cover - effect.hole_scale) * effect.toward_cover;
    let hole = SpotlightHoleSample {
        outline,
        frame,
        offset,
        scale: (scale.0 * k, scale.1 * k),
        rotation_deg,
        weight: weight.min(1.0),
    };
    [
        hole.offset.0,
        hole.offset.1,
        hole.scale.0,
        hole.scale.1,
        hole.rotation_deg,
    ]
    .iter()
    .all(|v| v.is_finite())
    .then_some(hole)
}

/// Where objects and groups are at one instant: the player's samples, or every one at
/// rest. The spotlight's holes are laid out from it the same way in both cases.
trait Pose {
    /// `obj`'s sample; `None` when it is not on screen.
    fn object(&self, obj: &Object) -> Option<ObjectSample>;
    /// Whether `obj` is in its `hidden` state.
    fn hidden(&self, obj: &Object) -> bool;
    /// Group `id`'s own sample; `None` when it is off screen.
    fn group(&self, id: &str) -> Option<ObjectSample>;
    /// `obj`'s resolved frame in slide coordinates.
    fn frame(&self, obj: &Object) -> coursecraft_course::Rect {
        obj.resolved_frame(obj.start_state())
    }
}

impl Pose for Player<'_> {
    fn object(&self, obj: &Object) -> Option<ObjectSample> {
        self.sample_object(&obj.id)
    }

    fn hidden(&self, obj: &Object) -> bool {
        !self.not_hidden(obj)
    }

    fn group(&self, id: &str) -> Option<ObjectSample> {
        self.sample_group(id)
    }

    fn frame(&self, obj: &Object) -> coursecraft_course::Rect {
        self.effective_object_frame(obj)
    }
}

/// Every object at its resting frame in its start state, every group still.
struct Rest;

impl Pose for Rest {
    fn object(&self, _: &Object) -> Option<ObjectSample> {
        Some(ObjectSample::IDENTITY)
    }

    fn hidden(&self, obj: &Object) -> bool {
        obj.start_state() == "hidden"
    }

    fn group(&self, _: &str) -> Option<ObjectSample> {
        Some(ObjectSample::IDENTITY)
    }
}

/// Every object and group at the editor's playhead on its own timeline: entrance, exit,
/// emphasis and motion as the timeline preview shows them, with no player running (no
/// triggers, states or layers toggled). Objects in their `hidden` start state stay hidden.
struct Timed<'s> {
    slide: &'s Slide,
    clock_ms: u32,
    size: Size,
}

impl Timed<'_> {
    /// Duration of the timeline that owns layer `layer` (`None` = base).
    fn duration(&self, layer: Option<&str>) -> u32 {
        layer
            .and_then(|l| self.slide.layer(l))
            .map_or(self.slide.duration_ms, |l| l.duration_ms)
    }
}

impl Pose for Timed<'_> {
    fn object(&self, obj: &Object) -> Option<ObjectSample> {
        let (_, layer) = self.slide.object(&obj.id)?;
        crate::sample_timed_animation(obj, self.clock_ms, self.duration(layer), self.size)
    }

    fn hidden(&self, obj: &Object) -> bool {
        obj.start_state() == "hidden"
    }

    fn group(&self, id: &str) -> Option<ObjectSample> {
        let (group, layer) = self.slide.group(id)?;
        let timing = self.slide.group_timing(id, layer)?;
        let frame = self.slide.group_frame(id, layer)?;
        crate::sample_group_animation(
            group,
            timing,
            frame,
            self.clock_ms,
            self.duration(layer),
            self.size,
        )
    }
}

/// A hole with the target it follows (an object or group id); `None` for a standalone
/// spotlight's own shape.
pub type TargetedHole = (Option<String>, SpotlightHoleSample);

/// The holes of spotlight `obj` on `layer_id` of `slide` posed by `pose`, with the effect
/// at `effect`. `None` when `obj` is not a spotlight.
fn holes_of(
    pose: &impl Pose,
    slide: &Slide,
    layer_id: Option<&str>,
    obj: &Object,
    effect: SpotlightEffectSample,
    size: Size,
) -> Option<Vec<TargetedHole>> {
    let ObjectKind::Spotlight {
        targets,
        hole,
        shape,
        adjust,
        padding,
        ..
    } = &obj.kind
    else {
        return None;
    };
    let mut holes = Vec::new();
    if targets.is_empty() {
        let outline = shape.map_or(HoleOutline::Rectangle, |kind| HoleOutline::Shape {
            kind,
            adjust: adjust.clone(),
            flip_h: obj.flip_h,
            flip_v: obj.flip_v,
        });
        let placed = Placed {
            frame: pose.frame(obj),
            offset: (0.0, 0.0),
            scale: (1.0, 1.0),
            rotation_deg: finite_or_zero(obj.rotation),
            weight: 1.0,
        };
        if let Some(h) = finish(outline, placed, effect, size) {
            holes.push((None, h));
        }
    } else {
        for target in targets {
            let found = object_hole(pose, slide, layer_id, target, *hole, *padding)
                .or_else(|| group_hole(pose, slide, layer_id, target, *hole, *padding));
            if let Some((outline, placed)) = found
                && let Some(h) = finish(outline, placed, effect, size)
            {
                holes.push((Some(target.clone()), h));
            }
        }
    }
    Some(holes)
}

/// The veil of spotlight `obj` with `holes`, at effect alpha `effect_alpha`.
fn sample_with(
    obj: &Object,
    effect_alpha: f32,
    holes: Vec<TargetedHole>,
) -> Option<SpotlightSample> {
    let ObjectKind::Spotlight { veil, opacity, .. } = &obj.kind else {
        return None;
    };
    Some(SpotlightSample {
        veil: veil.clone(),
        veil_alpha: opacity01(*opacity) * opacity01(obj.opacity) * effect_alpha,
        holes: holes.into_iter().map(|(_, h)| h).collect(),
    })
}

/// Spotlight `obj` (on `layer_id` of `slide`) at rest, for the authoring canvas where no
/// player runs: the effect at [`AT_REST`] and every target at its resting frame in its
/// start state, which is what [`Player::sample_spotlight`] gives once nothing moves. The
/// spotlight's own start state is not checked. `None` when `obj` is not a spotlight.
#[must_use]
pub fn spotlight_rest_sample(
    slide: &Slide,
    layer_id: Option<&str>,
    obj: &Object,
    size: Size,
) -> Option<SpotlightSample> {
    let holes = spotlight_rest_holes(slide, layer_id, obj, size)?;
    sample_with(obj, AT_REST.veil_alpha, holes)
}

/// Spotlight `obj` with its targets at rest and the veil and holes at `effect`, for the
/// editor's effect preview (▶ Preview, a pick, a hovered tile). `None` when `obj` is not a
/// spotlight.
#[must_use]
pub fn spotlight_preview_sample(
    slide: &Slide,
    layer_id: Option<&str>,
    obj: &Object,
    size: Size,
    effect: SpotlightEffectSample,
) -> Option<SpotlightSample> {
    let holes = holes_of(&Rest, slide, layer_id, obj, effect, size)?;
    sample_with(obj, effect.veil_alpha, holes)
}

/// The holes of [`spotlight_rest_sample`], each with the target it follows.
#[must_use]
pub fn spotlight_rest_holes(
    slide: &Slide,
    layer_id: Option<&str>,
    obj: &Object,
    size: Size,
) -> Option<Vec<TargetedHole>> {
    holes_of(&Rest, slide, layer_id, obj, AT_REST, size)
}

/// Spotlight `obj` (on `layer_id` of `slide`) at `clock_ms` on its own timeline, for the
/// editor's timeline preview where no player runs: its entrance and exit play as at play
/// time and its holes follow their targets' timed animation. `None` when `obj` is not a
/// spotlight or is not on screen at `clock_ms` (before its start, after its end).
#[must_use]
pub fn spotlight_timed_sample(
    slide: &Slide,
    layer_id: Option<&str>,
    obj: &Object,
    size: Size,
    clock_ms: u32,
) -> Option<SpotlightSample> {
    if !matches!(obj.kind, ObjectKind::Spotlight { .. }) {
        return None;
    }
    let pose = Timed {
        slide,
        clock_ms,
        size,
    };
    let duration_ms = pose.duration(layer_id);
    if slide
        .group_of_object(&obj.id)
        .is_some_and(|(group, group_layer)| {
            crate::run::group_finished_exit(slide, group, group_layer, clock_ms, duration_ms)
        })
    {
        return None;
    }
    let effect = effect_at(
        obj.timing,
        obj.entrance.as_ref(),
        obj.exit.as_ref(),
        clock_ms,
        duration_ms,
        false,
    )?;
    let holes = holes_of(&pose, slide, layer_id, obj, effect, size)?;
    sample_with(obj, effect.veil_alpha, holes)
}

/// An object that can give a hole: on `layer_id`, not a spotlight, not in a
/// scrolling panel, not hidden, on screen, with a usable frame.
fn placed_object<'s>(
    pose: &impl Pose,
    slide: &'s Slide,
    layer_id: Option<&str>,
    id: &str,
) -> Option<(&'s Object, Placed)> {
    let (obj, owner) = slide.object(id)?;
    let frame = pose.frame(obj);
    if owner != layer_id
        || obj.panel.is_some()
        || matches!(obj.kind, ObjectKind::Spotlight { .. })
        || !usable(frame)
        || pose.hidden(obj)
    {
        return None;
    }
    let s = pose.object(obj)?;
    Some((
        obj,
        Placed {
            frame,
            offset: s.offset,
            scale: s.scale,
            rotation_deg: finite_or_zero(obj.rotation) + s.rotation_deg,
            weight: opacity01(obj.opacity) * opacity01(s.opacity),
        },
    ))
}

fn object_hole(
    pose: &impl Pose,
    slide: &Slide,
    layer_id: Option<&str>,
    id: &str,
    hole: SpotlightHole,
    padding: f32,
) -> Option<(HoleOutline, Placed)> {
    let (obj, mut placed) = placed_object(pose, slide, layer_id, id)?;
    let outline = match (hole, &obj.kind) {
        (SpotlightHole::Match, ObjectKind::Shape { shape, adjust, .. }) => HoleOutline::Shape {
            kind: *shape,
            adjust: adjust.clone(),
            flip_h: obj.flip_h,
            flip_v: obj.flip_v,
        },
        (SpotlightHole::Match | SpotlightHole::Rectangle, _) => HoleOutline::Rectangle,
        (SpotlightHole::Rounded, _) => HoleOutline::Rounded,
        (SpotlightHole::Ellipse, _) => HoleOutline::Ellipse,
    };
    // The painter turns an object, then mirrors it, so one flip shows it
    // turned the other way. A shape outline carries the flips and is
    // mirrored the same way; a symmetric outline is not, so it takes the
    // opposite angle (before any group turn, which comes after the mirror).
    if obj.flip_h != obj.flip_v && !matches!(outline, HoleOutline::Shape { .. }) {
        placed.rotation_deg = -placed.rotation_deg;
    }
    let placed = in_group(pose, slide, obj, placed)?;
    Some((
        outline,
        Placed {
            frame: grown(placed.frame, padding),
            ..placed
        },
    ))
}

/// `placed` for `obj` moved by its group's own animation, as the renderer
/// draws it (only a group with an animation moves its members). `None`
/// when that group is off screen or fully transparent.
fn in_group(pose: &impl Pose, slide: &Slide, obj: &Object, placed: Placed) -> Option<Placed> {
    let Some((group, owner)) = slide.group_of_object(&obj.id) else {
        return Some(placed);
    };
    if !group.has_animation() {
        return Some(placed);
    }
    let g = pose.group(&group.id)?;
    if g.opacity.is_nan() || g.opacity <= 0.0 {
        return None;
    }
    let Some(f) = slide.group_frame(&group.id, owner) else {
        return Some(placed);
    };
    Some(through_group(
        placed,
        &g,
        (f.x + f.w / 2.0, f.y + f.h / 2.0),
    ))
}

/// One hole around a whole group: the union of its shown members' sampled
/// bounds, moved by the group's own sample about the group's resting
/// centre (`Slide::group_frame`), as the renderer moves the group.
fn group_hole(
    pose: &impl Pose,
    slide: &Slide,
    layer_id: Option<&str>,
    id: &str,
    hole: SpotlightHole,
    padding: f32,
) -> Option<(HoleOutline, Placed)> {
    let (_, owner) = slide.group(id)?;
    if owner != layer_id {
        return None;
    }
    let mut bounds: Option<Rect> = None;
    let mut weight = 0.0_f32;
    for member in slide.group_members(id) {
        let Some((_, p)) = placed_object(pose, slide, layer_id, &member.id) else {
            continue;
        };
        if p.weight.is_nan() || p.weight <= 0.0 {
            continue;
        }
        let Some(b) = moved_bounds(p.frame, p.offset, p.scale, p.rotation_deg) else {
            continue;
        };
        weight = weight.max(p.weight);
        bounds = Some(bounds.map_or(b, |u| union(u, b)));
    }
    let bounds = bounds.filter(|b| usable(*b))?;
    let g = pose.group(id)?;
    let pivot = slide.group_frame(id, owner).map_or(
        (bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0),
        |f| (f.x + f.w / 2.0, f.y + f.h / 2.0),
    );
    let outline = match hole {
        SpotlightHole::Match | SpotlightHole::Rectangle => HoleOutline::Rectangle,
        SpotlightHole::Rounded => HoleOutline::Rounded,
        SpotlightHole::Ellipse => HoleOutline::Ellipse,
    };
    let union = Placed {
        frame: grown(bounds, padding),
        offset: (0.0, 0.0),
        scale: (1.0, 1.0),
        rotation_deg: 0.0,
        weight,
    };
    Some((outline, through_group(union, &g, pivot)))
}

impl<'c> Player<'c> {
    /// Clock and duration of the timeline that owns `layer_id` (`None` =
    /// base), or `None` when that layer's objects are not on screen.
    fn spotlight_clock(&self, slide: &Slide, layer_id: Option<&str>) -> Option<(u32, u32)> {
        match layer_id {
            None => (!self.base_objects_hidden()).then_some((self.st.base.ms, slide.duration_ms)),
            Some(l) => {
                if !self.st.visible_layers.iter().any(|vl| vl == l) {
                    return None;
                }
                let c = self.st.layer_clocks.get(l)?;
                Some((c.ms, slide.layer(l)?.duration_ms))
            }
        }
    }

    fn not_hidden(&self, obj: &Object) -> bool {
        self.object_state(&obj.id).unwrap_or(obj.start_state()) != "hidden"
    }

    /// See [`Player::sample_spotlight`].
    pub(crate) fn spotlight_sample(&self, object_id: &str) -> Option<SpotlightSample> {
        let slide = self.current_slide()?;
        let (obj, layer_id) = slide.object(object_id)?;
        if !matches!(obj.kind, ObjectKind::Spotlight { .. }) || !self.not_hidden(obj) {
            return None;
        }
        if layer_id.is_none() && self.base_object_hidden(&obj.id) {
            return None;
        }
        let (clock_ms, duration_ms) = self.spotlight_clock(slide, layer_id)?;
        if slide
            .group_of_object(&obj.id)
            .is_some_and(|(group, group_layer)| {
                crate::run::group_finished_exit(slide, group, group_layer, clock_ms, duration_ms)
            })
        {
            return None;
        }
        let effect = effect_at(
            obj.timing,
            obj.entrance.as_ref(),
            obj.exit.as_ref(),
            clock_ms,
            duration_ms,
            self.reduced_motion(),
        )?;
        let holes = holes_of(self, slide, layer_id, obj, effect, self.course.slide_size)?;
        sample_with(obj, effect.veil_alpha, holes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::{SPOTLIGHT_EFFECTS, Size};

    #[test]
    fn registry_and_samples_match() {
        for def in SPOTLIGHT_EFFECTS {
            assert!(KNOWN.contains(&def.id), "no sample for `{}`", def.id);
        }
        for id in KNOWN {
            assert!(
                coursecraft_course::spotlight_effect_def(id).is_some(),
                "sample `{id}` is not in the registry"
            );
        }
    }

    #[test]
    fn entrance_ends_at_rest() {
        for def in SPOTLIGHT_EFFECTS {
            let s = sample_spotlight_effect(def.id, SpotlightPhase::Entrance, 1.0, false);
            assert_eq!(s, AT_REST, "{}", def.id);
        }
    }

    #[test]
    fn exit_starts_at_rest() {
        for def in SPOTLIGHT_EFFECTS {
            let s = sample_spotlight_effect(def.id, SpotlightPhase::Exit, 0.0, false);
            assert_eq!(s, AT_REST, "{}", def.id);
        }
    }

    #[test]
    fn reduced_motion_grow_is_fade() {
        let s = sample_spotlight_effect("grow", SpotlightPhase::Entrance, 0.5, true);
        assert_eq!(s.veil_alpha, 0.5);
        assert_eq!(s.hole_scale, 1.0);
        assert_eq!(s.toward_cover, 0.0);
    }

    #[test]
    fn unknown_id_plays_fade() {
        let s = sample_spotlight_effect("nope", SpotlightPhase::Entrance, 0.25, false);
        assert_eq!(s.veil_alpha, 0.25);
    }

    #[test]
    fn shrink_exit_fades_last_fifth() {
        let s = sample_spotlight_effect("shrink", SpotlightPhase::Exit, 0.9, false);
        assert!((s.veil_alpha - 0.5).abs() < 1e-5);
        assert_eq!(s.hole_scale, 0.0);
    }

    #[test]
    fn hole_scale_to_cover_corner() {
        let s = hole_scale_to_cover((0.0, 0.0), (10.0, 10.0), Size { w: 100, h: 100 });
        assert!(s >= 10.0 * std::f32::consts::SQRT_2 - 1e-3, "{s}");
    }
}
