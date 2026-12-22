//! Animation and transition sampling math (L2).
//!
//! Pure functions for easing, entrance/exit animation sampling, motion path polyline
//! sampling, and slide transition sampling. Used by the player runtime, editor preview,
//! and headless renderers.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{
    Animation, Easing, MotionPath, MotionPathRestart, Point, Rect, Size, Transition,
    TransitionEffect,
};
use serde::{Deserialize, Serialize};

/// Evaluate an easing curve on normalized time `t` in `[0, 1]`.
///
/// Clamps input to `[0.0, 1.0]`. Returns `0.0` for non-finite values.
#[must_use]
pub fn ease(easing: Easing, t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let t = t.clamp(0.0, 1.0);
    match easing {
        Easing::Linear => t,
        Easing::EaseIn => t * t * t,
        Easing::EaseOut => {
            let inv = 1.0 - t;
            1.0 - inv * inv * inv
        }
        Easing::EaseInOut => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                let inv = 1.0 - t;
                1.0 - 4.0 * inv * inv * inv
            }
        }
        // Back-out: about 10 % past the end, then back.
        Easing::Overshoot => {
            const C1: f32 = 1.701_58;
            let u = t - 1.0;
            1.0 + (C1 + 1.0) * u * u * u + C1 * u * u
        }
        Easing::Bounce => bounce_out(t),
        Easing::Elastic => {
            if t <= 0.0 || t >= 1.0 {
                t
            } else {
                let c4 = std::f32::consts::TAU / 3.0;
                2f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * c4).sin() + 1.0
            }
        }
    }
}

/// Standard bounce-out: lands at 1 and bounces three times, smaller each time.
fn bounce_out(t: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    if t < 1.0 / D {
        N * t * t
    } else if t < 2.0 / D {
        let t = t - 1.5 / D;
        N * t * t + 0.75
    } else if t < 2.5 / D {
        let t = t - 2.25 / D;
        N * t * t + 0.9375
    } else {
        let t = t - 2.625 / D;
        N * t * t + 0.984_375
    }
}

/// Clip rect as fractions `[0, 1]` of the object's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipFrac {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

/// Colour wash over an object: every painted colour moves toward `rgb` by `amount`
/// (0 none, 1 fully that colour; textures are multiplied by it). Alpha is kept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tint {
    pub rgb: [u8; 3],
    pub amount: f32,
}

/// A convex polygon in the object's frame, as fractions: `(0, 0)` top-left, `(1, 1)`
/// bottom-right. Points may lie outside `[0, 1]` (a circle that covers the corners). Either
/// winding works.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvexPoly(pub Vec<(f32, f32)>);

/// Most polygons a [`Mask`] keeps; a sample function that makes more gets no mask (the
/// object shows whole), so a hostile or runaway effect cannot cost unbounded clipping work.
pub const MAX_MASK_POLYS: usize = 64;
/// Most points one [`ConvexPoly`] keeps; longer polygons are dropped.
pub const MAX_POLY_POINTS: usize = 64;

/// The visible part of an object: the union of its polygons, which must not overlap (an
/// overlap paints twice). An empty mask shows nothing. Moves, scales and rotates with the
/// object; it is never mirrored by a flip.
#[derive(Debug, Clone, PartialEq)]
pub struct Mask(pub std::sync::Arc<[ConvexPoly]>);

impl Mask {
    /// A mask of `polys`.
    #[must_use]
    pub fn new(polys: Vec<ConvexPoly>) -> Self {
        Self(polys.into())
    }

    /// The polygons.
    #[must_use]
    pub fn polys(&self) -> &[ConvexPoly] {
        &self.0
    }

    /// Drop polygons with non-finite points, fewer than 3 points, too many points or no
    /// area, and clamp points to `[-1, 2]`. `None` when there are more than
    /// [`MAX_MASK_POLYS`] polygons.
    #[must_use]
    pub fn sanitized(&self) -> Option<Self> {
        if self.0.len() > MAX_MASK_POLYS {
            return None;
        }
        let polys: Vec<ConvexPoly> = self
            .0
            .iter()
            .filter(|p| {
                (3..=MAX_POLY_POINTS).contains(&p.0.len())
                    && p.0.iter().all(|(x, y)| x.is_finite() && y.is_finite())
            })
            .map(|p| {
                ConvexPoly(
                    p.0.iter()
                        .map(|&(x, y)| (x.clamp(-1.0, 2.0), y.clamp(-1.0, 2.0)))
                        .collect(),
                )
            })
            .filter(|p| p.area().abs() > 1e-9)
            .collect();
        Some(Self::new(polys))
    }
}

impl ConvexPoly {
    /// Signed area (positive for clockwise on screen, where y grows down).
    #[must_use]
    pub fn area(&self) -> f32 {
        let n = self.0.len();
        let mut twice = 0.0;
        for i in 0..n {
            let (x0, y0) = self.0[i];
            let (x1, y1) = self.0[(i + 1) % n];
            twice += x0 * y1 - x1 * y0;
        }
        twice * 0.5
    }

    /// The axis-aligned rectangle `[x0, x1] × [y0, y1]`.
    #[must_use]
    pub fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    }
}

/// Sampled look of an object at a point in time, on top of its resting frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectSample {
    /// Translation in slide pixels.
    pub offset: (f32, f32),
    /// Horizontal and vertical scale about the frame centre, in the object's own axes.
    pub scale: (f32, f32),
    /// Extra clockwise rotation in degrees about the frame centre.
    pub rotation_deg: f32,
    pub opacity: f32,
    /// Rectangular reveal (fast path; see also `mask`).
    pub clip: Option<ClipFrac>,
    pub tint: Option<Tint>,
    /// Shaped reveal: only the inside of these polygons shows.
    pub mask: Option<Mask>,
}

impl ObjectSample {
    pub const IDENTITY: Self = Self {
        offset: (0.0, 0.0),
        scale: (1.0, 1.0),
        rotation_deg: 0.0,
        opacity: 1.0,
        clip: None,
        tint: None,
        mask: None,
    };

    /// The same scale on both axes.
    #[must_use]
    pub const fn uniform(s: f32) -> (f32, f32) {
        (s, s)
    }

    /// `self` with `over` layered on top (an emphasis over an entrance or exit): offsets add,
    /// scales and opacities multiply, rotations add, `over`'s tint wins, and the reveal (clip,
    /// mask) stays `self`'s.
    #[must_use]
    pub fn then(self, over: &Self) -> Self {
        Self {
            offset: (self.offset.0 + over.offset.0, self.offset.1 + over.offset.1),
            scale: (self.scale.0 * over.scale.0, self.scale.1 * over.scale.1),
            rotation_deg: self.rotation_deg + over.rotation_deg,
            opacity: self.opacity * over.opacity,
            tint: over.tint.or(self.tint),
            ..self
        }
    }

    /// Repair non-finite numbers (to identity), clamp opacity and tint amount to `[0, 1]`,
    /// scale to `[0, 100]` and rotation to ±3600°, and sanitize the mask, so a sample function
    /// can never hand the renderer hostile values.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
        let scale = |v: f32| fin(v, 1.0).clamp(0.0, 100.0);
        Self {
            offset: (fin(self.offset.0, 0.0), fin(self.offset.1, 0.0)),
            scale: (scale(self.scale.0), scale(self.scale.1)),
            rotation_deg: fin(self.rotation_deg, 0.0).clamp(-3600.0, 3600.0),
            opacity: fin(self.opacity, 1.0).clamp(0.0, 1.0),
            clip: self.clip.map(|c| ClipFrac {
                min_x: fin(c.min_x, 0.0).clamp(0.0, 1.0),
                min_y: fin(c.min_y, 0.0).clamp(0.0, 1.0),
                max_x: fin(c.max_x, 1.0).clamp(0.0, 1.0),
                max_y: fin(c.max_y, 1.0).clamp(0.0, 1.0),
            }),
            tint: self
                .tint
                .map(|t| Tint {
                    rgb: t.rgb,
                    amount: fin(t.amount, 0.0).clamp(0.0, 1.0),
                })
                .filter(|t| t.amount > 0.0),
            mask: self.mask.as_ref().and_then(Mask::sanitized),
        }
    }
}

/// Whether the animation is entering or exiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationPhase {
    Entering,
    Exiting,
}

/// Sample an entrance or exit animation at progress `progress` in `[0, 1]`.
///
/// For `Entering`, progress 0 is off-screen/hidden, 1 is fully entered.
/// For `Exiting`, progress 0 is resting/visible, 1 is fully exited.
/// The effect is looked up in the registry ([`crate::effects`]); an unknown id plays as
/// [`coursecraft_course::FALLBACK_EFFECT`].
#[must_use]
pub fn sample_animation(
    anim: &Animation,
    phase: AnimationPhase,
    progress: f32,
    frame: Rect,
    slide_size: Size,
) -> ObjectSample {
    let ctx = crate::effects::EffectCtx {
        phase,
        eased: ease(anim.easing, progress),
        frame,
        slide_size,
    };
    crate::effects::sample_effect(&anim.effect, &ctx)
}

/// Where a motion path puts an object: its offset from the authored frame and the rotation the
/// path gives it (degrees clockwise; the rotation it had before the path, plus the turn when the
/// path has `orient`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathPose {
    pub offset: (f32, f32),
    pub rotation_deg: f32,
}

/// Sample an active motion path at `elapsed_ms`, returning the offset relative to authored frame.
/// The offset of [`sample_motion_pose`].
#[must_use]
pub fn sample_motion_path(
    path: &MotionPath,
    elapsed_ms: u32,
    from: (f32, f32),
    frame: Rect,
) -> (f32, f32) {
    sample_motion_pose(path, elapsed_ms, from, 0.0, frame).offset
}

/// The flattened polyline of a path with its segment lengths and total length.
struct Walk {
    points: Vec<Point>,
    seg_lens: Vec<f32>,
    total: f32,
}

impl Walk {
    fn new(path: &MotionPath) -> Self {
        let points = path.flattened();
        let seg_lens: Vec<f32> = points
            .windows(2)
            .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
            .collect();
        let total = seg_lens.iter().sum();
        Self {
            points,
            seg_lens,
            total,
        }
    }

    /// Positive and finite, so the path can be walked by length.
    fn walkable(&self) -> bool {
        self.total > 0.0 && self.total.is_finite()
    }

    /// The polyline's forward direction (degrees, clockwise from +x) at `dist`: the segment
    /// holding it, or the nearest one with a length.
    fn direction_at(&self, dist: f32) -> f32 {
        let last = self.seg_lens.len().saturating_sub(1);
        let mut held = last;
        let mut accum = 0.0;
        for (i, &len) in self.seg_lens.iter().enumerate() {
            if dist <= accum + len {
                held = i;
                break;
            }
            accum += len;
        }
        let nearest = (0..self.seg_lens.len())
            .filter(|&i| self.seg_lens.get(i).is_some_and(|l| *l > 0.0))
            .min_by_key(|&i| (i.abs_diff(held), i < held));
        let Some(i) = nearest else { return 0.0 };
        let p0 = self.points.get(i).copied().unwrap_or_default();
        let p1 = self.points.get(i + 1).copied().unwrap_or_default();
        (p1.y - p0.y).atan2(p1.x - p0.x).to_degrees()
    }
}

/// `deg` folded into `(-180, 180]`.
fn wrap_deg(deg: f32) -> f32 {
    let r = deg.rem_euclid(360.0);
    if r > 180.0 { r - 360.0 } else { r }
}

/// `deg` folded into `(-180, 180]`, mapping non-finite values to `0.0`.
#[must_use]
pub(crate) fn wrap_deg_shortest(deg: f32) -> f32 {
    if deg.is_finite() { wrap_deg(deg) } else { 0.0 }
}

/// Sample a `move_to_start` glide back to rest `(0, 0)` and rotation `0.0` at `elapsed_ms`.
#[must_use]
pub fn sample_return_pose(
    from: (f32, f32),
    from_rotation: f32,
    elapsed_ms: u32,
    duration_ms: u32,
    easing: Easing,
) -> PathPose {
    if duration_ms == 0 || elapsed_ms >= duration_ms {
        return PathPose {
            offset: (0.0, 0.0),
            rotation_deg: 0.0,
        };
    }
    let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
    let t = (elapsed_ms as f32 / duration_ms as f32).clamp(0.0, 1.0);
    let rem = 1.0 - ease(easing, t);
    PathPose {
        offset: (fin(from.0) * rem, fin(from.1) * rem),
        rotation_deg: wrap_deg(fin(from_rotation)) * rem,
    }
}

/// Where the travel stands at `elapsed_ms`, as a fraction of the path walked in the direction of
/// travel (0 at its start, 1 at its end; overshoot and elastic run past either end).
fn travel_fraction(path: &MotionPath, elapsed_ms: u32) -> f32 {
    let leg = |ms: u32| {
        if path.duration_ms == 0 {
            1.0
        } else {
            (ms as f32 / path.duration_ms as f32).clamp(0.0, 1.0)
        }
    };
    if path.auto_reverse && elapsed_ms > path.duration_ms {
        // The way back: the easing applied again, walked backwards.
        1.0 - ease(path.easing, leg(elapsed_ms - path.duration_ms))
    } else if path.auto_reverse && path.duration_ms == 0 {
        0.0
    } else {
        ease(path.easing, leg(elapsed_ms))
    }
}

fn place(path: &MotionPath, pt: Point, from: (f32, f32), frame: Rect) -> (f32, f32) {
    if path.relative {
        (from.0 + pt.x, from.1 + pt.y)
    } else {
        (pt.x - frame.x, pt.y - frame.y)
    }
}

/// Sample an active motion path at `elapsed_ms`: the flattened path walked at constant speed by
/// length (from the end with `reverse`, there and back with `auto_reverse`), and with `orient`
/// the turn between the path's direction now and where the travel started, added to
/// `from_rotation`. On the way back of an auto-reverse the object keeps the forward direction.
#[must_use]
pub fn sample_motion_pose(
    path: &MotionPath,
    elapsed_ms: u32,
    from: (f32, f32),
    from_rotation: f32,
    frame: Rect,
) -> PathPose {
    if elapsed_ms >= path.run_ms() {
        return resting_pose(path, from, from_rotation, frame);
    }
    let walk = Walk::new(path);
    if !walk.walkable() {
        return resting_pose(path, from, from_rotation, frame);
    }
    let total = walk.total;
    // Overshoot and elastic easings run past the ends: the point continues along the first or
    // last segment's direction (bounded, so a hostile easing cannot fling it away).
    let travelled = (travel_fraction(path, elapsed_ms) * total).clamp(-total, 2.0 * total);
    let dist = if path.reverse {
        total - travelled
    } else {
        travelled
    };
    let pt = point_at_distance(&walk.points, &walk.seg_lens, dist, total);
    let rotation_deg = if path.orient {
        let start = if path.reverse { total } else { 0.0 };
        from_rotation + wrap_deg(walk.direction_at(dist) - walk.direction_at(start))
    } else {
        from_rotation
    };
    PathPose {
        offset: place(path, pt, from, frame),
        rotation_deg,
    }
}

/// Where the motion paths that start on the object's timeline (`MotionPath::start_ms`) put an
/// object of `frame` at `clock_ms`, as the player leaves it when nothing else moves it: the
/// paths start in start order, each from where the one before left the object (from its pose
/// at that moment when it is still running), and the last one started holds its resting pose.
///
/// A path whose start is the clock itself has not started yet, as in the player: a tick that
/// lands exactly on `start_ms` does not start it, so one starting at the slide's duration
/// never moves the object in the player or on the timeline.
#[must_use]
pub fn timeline_path_pose(paths: &[MotionPath], clock_ms: u32, frame: Rect) -> PathPose {
    timeline_path_pose_inner(paths, clock_ms, frame, false)
}

/// [`timeline_path_pose`] with the paths starting at `clock_ms` counted as started (at their
/// first point), for asking where a path begins: at that moment a path starting with it is
/// already under way at elapsed zero.
fn timeline_path_pose_inner(
    paths: &[MotionPath],
    clock_ms: u32,
    frame: Rect,
    include_start_at_clock: bool,
) -> PathPose {
    let mut started: Vec<(u32, &MotionPath)> = paths
        .iter()
        .filter_map(|p| {
            p.start_ms
                .filter(|&s| s < clock_ms || (include_start_at_clock && s == clock_ms))
                .map(|s| (s, p))
        })
        .collect();
    started.sort_by_key(|(s, _)| *s);
    let mut pose = PathPose {
        offset: (0.0, 0.0),
        rotation_deg: 0.0,
    };
    let mut homes: BTreeMap<&str, PathPose> = BTreeMap::new();
    let mut finished: BTreeSet<&str> = BTreeSet::new();
    let mut running: Option<(u32, &MotionPath, PathPose)> = None;
    for (start, path) in started {
        if let Some((s, p, from)) = running {
            // A path starting at the very moment the running one started is
            // started by the tick that crosses that moment, so it inherits
            // where the running path has travelled by the clock, not its pose
            // at the moment itself.
            let elapsed = if start == s {
                clock_ms.saturating_sub(s)
            } else {
                start.saturating_sub(s)
            };
            pose = sample_motion_pose(p, elapsed, from.offset, from.rotation_deg, frame);
            if elapsed >= p.run_ms() {
                if !p.auto_reverse {
                    finished.insert(p.id.as_str());
                }
                running = None;
            }
        }
        if path.restart == MotionPathRestart::Stay
            && !path.auto_reverse
            && finished.contains(path.id.as_str())
        {
            continue;
        }
        let from = match path.restart {
            MotionPathRestart::Continue => pose,
            MotionPathRestart::Stay | MotionPathRestart::StartOver => {
                *homes.entry(path.id.as_str()).or_insert(pose)
            }
        };
        running = Some((start, path, from));
    }
    if let Some((s, p, from)) = running {
        pose = sample_motion_pose(
            p,
            clock_ms.saturating_sub(s),
            from.offset,
            from.rotation_deg,
            frame,
        );
    }
    pose
}

/// Where the object of `frame` is when `paths[index]` starts on the timeline: the pose the
/// timeline paths before it (earlier `start_ms`, or the same with a lower index) leave it in
/// at that moment. At rest for a path without `start_ms` (a trigger starts it) or an index
/// out of range.
#[must_use]
pub fn timeline_path_from(paths: &[MotionPath], index: usize, frame: Rect) -> PathPose {
    let rest = PathPose {
        offset: (0.0, 0.0),
        rotation_deg: 0.0,
    };
    let Some(start) = paths.get(index).and_then(|p| p.start_ms) else {
        return rest;
    };
    let before: Vec<MotionPath> = paths
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            p.start_ms
                .is_some_and(|s| s < start || (s == start && *i < index))
        })
        .map(|(_, p)| p.clone())
        .collect();
    timeline_path_pose_inner(&before, start, frame, true)
}

/// Where a path leaves the object when it completes: at the end of its travel (back at its
/// start with `auto_reverse`), turned by `orient` as it was at that point.
#[must_use]
pub fn resting_pose(
    path: &MotionPath,
    from: (f32, f32),
    from_rotation: f32,
    frame: Rect,
) -> PathPose {
    let ends_at_last = path.reverse == path.auto_reverse;
    let anchor = if ends_at_last {
        path.points.last()
    } else {
        path.points.first()
    };
    let Some(anchor) = anchor.copied() else {
        return PathPose {
            offset: from,
            rotation_deg: from_rotation,
        };
    };
    let walk = Walk::new(path);
    let rotation_deg = if path.orient && walk.walkable() {
        let (end, start) = if ends_at_last {
            (walk.total, if path.reverse { walk.total } else { 0.0 })
        } else {
            (0.0, if path.reverse { walk.total } else { 0.0 })
        };
        wrap_deg(from_rotation + wrap_deg(walk.direction_at(end) - walk.direction_at(start)))
    } else {
        from_rotation
    };
    PathPose {
        offset: place(path, anchor, from, frame),
        rotation_deg,
    }
}

/// The point `dist` along a polyline whose segments have lengths `seg_lens` (sum `total_len`,
/// which is positive and finite). Before the start or past the end it continues along the first
/// or last segment that has a length.
fn point_at_distance(points: &[Point], seg_lens: &[f32], dist: f32, total_len: f32) -> Point {
    let at = |i: usize, frac: f32| {
        let p0 = points.get(i).copied().unwrap_or_default();
        let p1 = points.get(i + 1).copied().unwrap_or_default();
        Point {
            x: p0.x + frac * (p1.x - p0.x),
            y: p0.y + frac * (p1.y - p0.y),
        }
    };
    if dist < 0.0 {
        if let Some((i, &len)) = seg_lens.iter().enumerate().find(|(_, l)| **l > 0.0) {
            return at(i, dist / len);
        }
    } else if dist > total_len
        && let Some((i, &len)) = seg_lens.iter().enumerate().rfind(|(_, l)| **l > 0.0)
    {
        return at(i, 1.0 + (dist - total_len) / len);
    }
    let mut accum = 0.0;
    let last = seg_lens.len().saturating_sub(1);
    for (i, &seg_len) in seg_lens.iter().enumerate() {
        if dist <= accum + seg_len || i == last {
            let frac = if seg_len > 0.0 {
                ((dist - accum) / seg_len).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return at(i, frac);
        }
        accum += seg_len;
    }
    points.last().copied().unwrap_or_default()
}

/// Result of sampling a slide transition between previous and next slide.
/// How one slide looks during a transition (M46 phase 8).
#[derive(Debug, Clone, PartialEq)]
pub struct SlideLook {
    /// Translation in slide pixels.
    pub offset: (f32, f32),
    pub alpha: f32,
    /// Uniform scale about the slide centre.
    pub scale: f32,
    /// Rectangular reveal, in fractions of the slide.
    pub clip: Option<ClipFrac>,
    /// Shaped reveal, in fractions of the slide.
    pub mask: Option<Mask>,
}

impl SlideLook {
    pub const REST: Self = Self {
        offset: (0.0, 0.0),
        alpha: 1.0,
        scale: 1.0,
        clip: None,
        mask: None,
    };

    /// Only moved (Push and Cover draw without the mesh pass).
    #[must_use]
    pub fn only_moves(&self) -> bool {
        self.alpha >= 1.0 && self.scale == 1.0 && self.clip.is_none() && self.mask.is_none()
    }

    fn moved(offset: (f32, f32)) -> Self {
        Self {
            offset,
            ..Self::REST
        }
    }

    fn faded(alpha: f32) -> Self {
        Self {
            alpha: alpha.clamp(0.0, 1.0),
            ..Self::REST
        }
    }
}

/// Both slides during a transition.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionSample {
    pub prev: SlideLook,
    pub next: SlideLook,
    /// Draw the old slide above the new one (Uncover, Reveal).
    pub prev_on_top: bool,
    /// A colour drawn under both slides (Fade through black).
    pub backdrop: Option<[u8; 3]>,
}

/// `transition` as it plays when the learner prefers reduced motion: a plain [`Fade`]
/// of the same duration, whatever the authored effect.
///
/// [`Fade`]: TransitionEffect::Fade
#[must_use]
pub fn reduced_motion_transition(transition: &Transition) -> Transition {
    Transition {
        effect: TransitionEffect::Fade,
        duration_ms: transition.duration_ms,
    }
}

/// Sample a slide transition at progress `progress` in `[0, 1]`.
#[must_use]
pub fn sample_transition(
    transition: &Transition,
    progress: f32,
    slide_size: Size,
) -> TransitionSample {
    let p = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let w = slide_size.w as f32;
    let h = slide_size.h as f32;
    let plain = |prev: SlideLook, next: SlideLook| TransitionSample {
        prev,
        next,
        prev_on_top: false,
        backdrop: None,
    };
    let away = |from: coursecraft_course::Direction, amount: f32| {
        let (vx, vy) = from.vector();
        (-vx * amount * w, -vy * amount * h)
    };
    match transition.effect {
        // The old slide stays opaque and the new one fades in over it, so no dark backdrop
        // shows through half way.
        TransitionEffect::Fade => plain(SlideLook::REST, SlideLook::faded(p)),
        TransitionEffect::FadeBlack => TransitionSample {
            backdrop: Some([0, 0, 0]),
            ..plain(
                SlideLook::faded(1.0 - 2.0 * p),
                SlideLook::faded(2.0 * p - 1.0),
            )
        },
        // The new slide comes in from `from` (a side or corner); the old one leaves the other
        // way.
        TransitionEffect::Push { from } => {
            let (vx, vy) = from.vector();
            plain(
                SlideLook::moved(away(from, p)),
                SlideLook::moved((vx * (1.0 - p) * w, vy * (1.0 - p) * h)),
            )
        }
        TransitionEffect::Cover { from } => {
            let (vx, vy) = from.vector();
            plain(
                SlideLook::REST,
                SlideLook::moved((vx * (1.0 - p) * w, vy * (1.0 - p) * h)),
            )
        }
        TransitionEffect::Uncover { from } => TransitionSample {
            prev_on_top: true,
            ..plain(SlideLook::moved(away(from, p)), SlideLook::REST)
        },
        TransitionEffect::Reveal { from } => TransitionSample {
            prev_on_top: true,
            ..plain(
                SlideLook {
                    alpha: 1.0 - p,
                    ..SlideLook::moved(away(from, 0.3 * p))
                },
                SlideLook::faded(p),
            )
        },
        TransitionEffect::Zoom => plain(
            SlideLook::REST,
            SlideLook {
                alpha: p,
                scale: 0.3 + 0.7 * p,
                ..SlideLook::REST
            },
        ),
        // The rest reveal the new slide through an entrance effect's mask, on the whole slide.
        _ => {
            let Some(fx) = transition.effect.as_effect().or_else(|| {
                matches!(transition.effect, TransitionEffect::Dissolve)
                    .then(|| coursecraft_course::AnimEffect::new("dissolve"))
            }) else {
                return plain(SlideLook::REST, SlideLook::faded(p));
            };
            let s = crate::effects::sample_effect(
                &fx,
                &crate::effects::EffectCtx {
                    phase: AnimationPhase::Entering,
                    eased: p,
                    frame: coursecraft_course::Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    slide_size,
                },
            );
            plain(
                SlideLook::REST,
                SlideLook {
                    offset: s.offset,
                    alpha: s.opacity,
                    scale: s.scale.0,
                    clip: s.clip,
                    mask: s.mask,
                },
            )
        }
    }
}
