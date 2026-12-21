//! Shape outlines as closed contours in frame units.
//!
//! Every function here works on plain `(f32, f32)` values, never egui types, so
//! the same geometry drives the editor gallery, the canvas, offscreen rendering
//! and the wasm player. Contours are filled with the even-odd rule: a contour
//! inside another is a hole.
//!
//! Details are measured from `w.min(h)` rather than stretched from a unit shape,
//! so an arrowhead keeps its proportions when its frame is stretched.

use std::f32::consts::TAU;

use coursecraft_course::{ShapeKind, adjust_spec, clamp_adjust};

/// A point in frame units.
pub type Pt = (f32, f32);

pub(crate) const MIN_CIRCLE_SEGMENTS: usize = 32;
pub(crate) const MAX_CIRCLE_SEGMENTS: usize = 256;
pub(crate) const CURVE_FLAT_TOLERANCE_PX: f64 = 0.25;

/// Segments for a full ellipse, using its larger radius in physical pixels.
#[must_use]
pub fn ellipse_segment_count(radius_px: f32) -> usize {
    let radius = f64::from(radius_px);
    if !radius.is_finite() || radius <= CURVE_FLAT_TOLERANCE_PX {
        return MIN_CIRCLE_SEGMENTS;
    }
    let cos_half = (1.0 - CURVE_FLAT_TOLERANCE_PX / radius).clamp(-1.0, 1.0);
    let exact = (std::f64::consts::PI / cos_half.acos()).ceil() as usize;
    [
        MIN_CIRCLE_SEGMENTS,
        48,
        64,
        96,
        128,
        160,
        192,
        MAX_CIRCLE_SEGMENTS,
    ]
    .into_iter()
    .find(|&steps| steps >= exact)
    .unwrap_or(MAX_CIRCLE_SEGMENTS)
}

fn curve_scale(pixels_per_unit: f32) -> f32 {
    if pixels_per_unit.is_finite() && pixels_per_unit > 0.0 {
        pixels_per_unit.min(16.0)
    } else {
        1.0
    }
}

fn bezier_segment_count(
    a: Pt,
    control: Pt,
    b: Pt,
    pixels_per_unit: f32,
    min_steps: usize,
    max_steps: usize,
) -> usize {
    let x = f64::from(a.0) - 2.0 * f64::from(control.0) + f64::from(b.0);
    let y = f64::from(a.1) - 2.0 * f64::from(control.1) + f64::from(b.1);
    let exact = (x.hypot(y) * f64::from(pixels_per_unit) / (8.0 * CURVE_FLAT_TOLERANCE_PX))
        .sqrt()
        .ceil() as usize;
    if exact <= min_steps {
        return min_steps;
    }
    [4, 8, 12, 16, 24, 32, 48, 64]
        .into_iter()
        .find(|&steps| steps >= exact)
        .unwrap_or(max_steps)
        .min(max_steps)
}

fn finite(value: f32) -> bool {
    value.is_finite()
}

/// A usable adjustment value, falling back to the kind's default.
fn value(adjust: &[f32], index: usize, fallback: f32) -> f32 {
    adjust
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(fallback)
}

/// Whether `kind` is a line shape (the gallery's Lines category). Line
/// shapes may have one zero frame dimension: validation allows a
/// horizontal line at height 0 and a vertical line at width 0.
pub(crate) fn is_line_shape(kind: ShapeKind) -> bool {
    coursecraft_course::shape_info(kind)
        .is_some_and(|info| info.category == coursecraft_course::ShapeCategory::Lines)
}

/// Expand empty values to the kind's defaults and clamp everything else.
fn effective_adjust(kind: ShapeKind, adjust: &[f32]) -> Vec<f32> {
    let spec = adjust_spec(kind);
    if spec.count() == 0 {
        return Vec::new();
    }
    let clamped = clamp_adjust(kind, adjust);
    if clamped.len() == spec.count() {
        clamped
    } else {
        spec.defaults.to_vec()
    }
}

fn add(a: Pt, b: Pt) -> Pt {
    (a.0 + b.0, a.1 + b.1)
}

fn sub(a: Pt, b: Pt) -> Pt {
    (a.0 - b.0, a.1 - b.1)
}

fn mul(a: Pt, scale: f32) -> Pt {
    (a.0 * scale, a.1 * scale)
}

fn dot(a: Pt, b: Pt) -> f32 {
    a.0 * b.0 + a.1 * b.1
}

fn length(a: Pt) -> f32 {
    dot(a, a).sqrt()
}

fn normalize(a: Pt) -> Option<Pt> {
    let len = length(a);
    if len.is_finite() && len > 1e-6 {
        Some((a.0 / len, a.1 / len))
    } else {
        None
    }
}

fn distance(a: Pt, b: Pt) -> f32 {
    length(sub(a, b))
}

/// Map every point with `f`, dropping non-finite results.
fn map_points<F: Fn(Pt) -> Pt>(points: &[Pt], f: F) -> Vec<Pt> {
    points
        .iter()
        .copied()
        .map(f)
        .filter(|(x, y)| finite(*x) && finite(*y))
        .collect()
}

/// Translate points by `(dx, dy)`.
#[must_use]
pub fn translate(points: &[Pt], dx: f32, dy: f32) -> Vec<Pt> {
    map_points(points, |(x, y)| (x + dx, y + dy))
}

/// Scale points by `(sx, sy)`.
#[must_use]
pub fn scale(points: &[Pt], sx: f32, sy: f32) -> Vec<Pt> {
    map_points(points, |(x, y)| (x * sx, y * sy))
}

/// A circular or elliptical arc flattened at one pixel per frame unit.
///
/// A full turn omits the repeated first point. A partial arc includes both endpoints.
#[must_use]
pub fn arc(cx: f32, cy: f32, rx: f32, ry: f32, start: f32, end: f32) -> Vec<Pt> {
    arc_with_detail(cx, cy, rx, ry, start, end, 1.0)
}

/// Flatten an arc at the given physical pixels per frame unit.
#[must_use]
pub fn arc_with_detail(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    start: f32,
    end: f32,
    pixels_per_unit: f32,
) -> Vec<Pt> {
    if !(finite(cx) && finite(cy) && finite(rx) && finite(ry) && finite(start) && finite(end))
        || rx <= 0.0
        || ry <= 0.0
    {
        return Vec::new();
    }
    let sweep = end - start;
    if !finite(sweep) || sweep.abs() < 1e-6 {
        return vec![(cx + rx * start.cos(), cy + ry * start.sin())];
    }
    let full = (sweep.abs() - TAU).abs() < 1e-4;
    let radius_px = (f64::from(rx.max(ry)) * f64::from(curve_scale(pixels_per_unit)))
        .min(f64::from(f32::MAX)) as f32;
    let segments = ellipse_segment_count(radius_px);
    let steps = if full {
        segments
    } else {
        ((sweep.abs() / (TAU / segments as f32)).ceil() as usize).clamp(1, MAX_CIRCLE_SEGMENTS)
    };
    let count = if full { steps } else { steps + 1 };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / steps as f32;
        let angle = start + sweep * t;
        out.push((cx + rx * angle.cos(), cy + ry * angle.sin()));
    }
    out
}

/// A normalised regular polygon with `n` points, radius 1, apex at the top.
#[must_use]
pub fn regular_polygon(n: usize) -> Vec<Pt> {
    if !(3..=256).contains(&n) {
        return Vec::new();
    }
    let step = TAU / n as f32;
    let start = -TAU / 4.0;
    (0..n)
        .map(|i| {
            let angle = start + i as f32 * step;
            (angle.cos(), angle.sin())
        })
        .collect()
}

/// A star with `points` outer points and radius 1, apex at the top.
#[must_use]
pub fn star(points: usize, inner_ratio: f32) -> Vec<Pt> {
    if !(3..=256).contains(&points) || !finite(inner_ratio) || !(0.0..1.0).contains(&inner_ratio) {
        return Vec::new();
    }
    let step = TAU / (points * 2) as f32;
    let start = -TAU / 4.0;
    let mut out = Vec::with_capacity(points * 2);
    for i in 0..(points * 2) {
        let radius = if i % 2 == 0 { 1.0 } else { inner_ratio };
        let angle = start + i as f32 * step;
        out.push((radius * angle.cos(), radius * angle.sin()));
    }
    out
}

/// A closed band around an open polyline, `thickness` wide.
///
/// Useful for brackets, braces and other open glyphs. Returns an empty band for
/// fewer than two points or a non-positive thickness.
#[must_use]
pub fn stroke_polyline(points: &[Pt], thickness: f32) -> Vec<Pt> {
    if points.len() < 2 || !finite(thickness) || thickness <= 0.0 {
        return Vec::new();
    }
    let half = thickness * 0.5;
    let mut left = Vec::with_capacity(points.len());
    let mut right = Vec::with_capacity(points.len());
    for (i, &point) in points.iter().enumerate() {
        if !finite(point.0) || !finite(point.1) {
            return Vec::new();
        }
        let tangent = if i == 0 {
            sub(points[1], points[0])
        } else if i + 1 == points.len() {
            sub(points[i], points[i - 1])
        } else {
            let before = normalize(sub(points[i], points[i - 1]));
            let after = normalize(sub(points[i + 1], points[i]));
            match (before, after) {
                (Some(a), Some(b)) => normalize(add(a, b)).unwrap_or(a),
                (Some(a), _) => a,
                (_, Some(b)) => b,
                _ => return Vec::new(),
            }
        };
        let Some(unit) = normalize(tangent) else {
            continue;
        };
        let normal = (-unit.1, unit.0);
        left.push(add(point, mul(normal, half)));
        right.push(sub(point, mul(normal, half)));
    }
    if left.len() < 2 {
        return Vec::new();
    }
    right.reverse();
    left.extend(right);
    left
}

fn bezier2(a: Pt, control: Pt, b: Pt, min_steps: usize, ppu: f32) -> Vec<Pt> {
    let steps = bezier_segment_count(a, control, b, ppu, min_steps, 64);
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            (
                u * u * a.0 + 2.0 * u * t * control.0 + t * t * b.0,
                u * u * a.1 + 2.0 * u * t * control.1 + t * t * b.1,
            )
        })
        .collect()
}

fn push_corner(
    out: &mut Vec<Pt>,
    vertex: usize,
    points: &[Pt],
    snip: &[usize],
    round: &[usize],
    radius: f32,
    ppu: f32,
) {
    let n = points.len();
    if n < 3 {
        return;
    }
    let Some(&p) = points.get(vertex) else {
        return;
    };
    let Some(&prev) = points.get((vertex + n - 1) % n) else {
        return;
    };
    let Some(&next) = points.get((vertex + 1) % n) else {
        return;
    };
    let Some(v_in) = normalize(sub(p, prev)) else {
        out.push(p);
        return;
    };
    let Some(v_out) = normalize(sub(next, p)) else {
        out.push(p);
        return;
    };
    let len_in = distance(prev, p);
    let len_out = distance(p, next);

    if snip.contains(&vertex) {
        let cut = (radius.max(0.0)).min(len_in * 0.5).min(len_out * 0.5);
        out.push(sub(p, mul(v_in, cut)));
        out.push(add(p, mul(v_out, cut)));
    } else if round.contains(&vertex) {
        let cut = (radius.max(0.0)).min(len_in * 0.5).min(len_out * 0.5);
        let a = sub(p, mul(v_in, cut));
        let b = add(p, mul(v_out, cut));
        out.extend(bezier2(a, p, b, 12, ppu));
    } else {
        out.push(p);
    }
}

/// A polygon with the listed corners rounded by `radius`.
#[must_use]
pub fn rounded_polygon(points: &[Pt], radius: f32) -> Vec<Pt> {
    rounded_polygon_with_detail(points, radius, 1.0)
}

fn rounded_polygon_with_detail(points: &[Pt], radius: f32, ppu: f32) -> Vec<Pt> {
    let all: Vec<usize> = (0..points.len()).collect();
    rounded_polygon_masked(points, &all, radius, ppu)
}

fn rounded_polygon_masked(points: &[Pt], round: &[usize], radius: f32, ppu: f32) -> Vec<Pt> {
    if points.len() < 3 || !finite(radius) || radius <= 0.0 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * 3);
    for i in 0..points.len() {
        push_corner(&mut out, i, points, &[], round, radius, ppu);
    }
    out
}

fn snip_polygon(points: &[Pt], snip: &[usize], cut_size: f32) -> Vec<Pt> {
    let mut out = Vec::with_capacity(points.len() + snip.len());
    for i in 0..points.len() {
        push_corner(&mut out, i, points, snip, &[], cut_size, 1.0);
    }
    out
}

fn rectangle_points(w: f32, h: f32) -> Vec<Pt> {
    vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
}

fn detail(w: f32, h: f32) -> f32 {
    w.min(h).max(0.0)
}

fn rect_at(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Pt> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32, ppu: f32) -> Vec<Pt> {
    arc_with_detail(cx, cy, rx, ry, 0.0, TAU, ppu)
}

fn ellipse_from_top(cx: f32, cy: f32, rx: f32, ry: f32, ppu: f32) -> Vec<Pt> {
    arc_with_detail(cx, cy, rx, ry, -TAU * 0.25, TAU * 0.75, ppu)
}

fn ellipse_in_frame(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    ellipse(w * 0.5, h * 0.5, w * 0.5, h * 0.5, ppu)
}

fn regular_in_frame(n: usize, w: f32, h: f32) -> Vec<Pt> {
    if !(3..=256).contains(&n) {
        return Vec::new();
    }
    // Odd polygons point up like PowerPoint's pentagon and heptagon; even ones
    // sit on a flat top like its hexagon, octagon and dodecagon.
    let step = TAU / n as f32;
    let start = if n.is_multiple_of(2) {
        -TAU * 0.25 + step * 0.5
    } else {
        -TAU * 0.25
    };
    (0..n)
        .map(|i| {
            let angle = start + i as f32 * step;
            (
                w * 0.5 + angle.cos() * w * 0.5,
                h * 0.5 + angle.sin() * h * 0.5,
            )
        })
        .collect()
}

fn star_in_frame(points: usize, inner_ratio: f32, w: f32, h: f32) -> Vec<Pt> {
    map_points(&star(points, inner_ratio), |(x, y)| {
        (w * 0.5 + x * w * 0.5, h * 0.5 + y * h * 0.5)
    })
}

fn star_in_circle(points: usize, inner_ratio: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Pt> {
    map_points(&star(points, inner_ratio), |(x, y)| {
        (cx + x * rx, cy + y * ry)
    })
}

fn rotate_about(point: Pt, center: Pt, angle: f32) -> Pt {
    let (sin, cos) = angle.sin_cos();
    let dx = point.0 - center.0;
    let dy = point.1 - center.1;
    (
        center.0 + dx * cos - dy * sin,
        center.1 + dx * sin + dy * cos,
    )
}

/// A plus/cross with arm half-length `arm` and half-thickness `half`.
///
/// Rotating it by 45 degrees gives the union of two crossing diagonal bands,
/// which is the only practical way to cut a single X-shaped hole.
fn plus_polygon(cx: f32, cy: f32, arm: f32, half: f32, angle: f32) -> Vec<Pt> {
    let arm = arm.max(half);
    let base = [
        (-half, -arm),
        (half, -arm),
        (half, -half),
        (arm, -half),
        (arm, half),
        (half, half),
        (half, arm),
        (-half, arm),
        (-half, half),
        (-arm, half),
        (-arm, -half),
        (-half, -half),
    ];
    map_points(&base, |(x, y)| {
        rotate_about((cx + x, cy + y), (cx, cy), angle)
    })
}

/// A band along an elliptical arc, from `start` to `end`, `thickness` wide.
#[allow(clippy::too_many_arguments)]
fn arc_band(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    start: f32,
    end: f32,
    thickness: f32,
    ppu: f32,
) -> Vec<Pt> {
    let thin = thickness.max(0.0).min(rx * 0.8).min(ry * 0.8);
    if thin <= 0.0 || rx <= 0.0 || ry <= 0.0 {
        return Vec::new();
    }
    let inner_rx = (rx - thin).max(rx * 0.05);
    let inner_ry = (ry - thin).max(ry * 0.05);
    let mut out = arc_with_detail(cx, cy, rx, ry, start, end, ppu);
    out.extend(arc_with_detail(cx, cy, inner_rx, inner_ry, end, start, ppu));
    out
}

fn ring_contours(cx: f32, cy: f32, rx: f32, ry: f32, inner: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let ratio = inner.clamp(0.05, 0.95);
    vec![
        ellipse(cx, cy, rx, ry, ppu),
        ellipse(cx, cy, rx * ratio, ry * ratio, ppu),
    ]
}

fn shrink_polygon(points: &[Pt], amount: f32) -> Vec<Pt> {
    if points.len() < 3 || !finite(amount) || amount <= 0.0 {
        return points.to_vec();
    }
    let mut cx = 0.0;
    let mut cy = 0.0;
    for &(x, y) in points {
        cx += x;
        cy += y;
    }
    let n = points.len() as f32;
    cx /= n;
    cy /= n;
    map_points(points, |(x, y)| {
        let dx = x - cx;
        let dy = y - cy;
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 1e-6 {
            (x, y)
        } else {
            let step = amount.min(len * 0.45);
            (x - dx / len * step, y - dy / len * step)
        }
    })
}

fn wavy_document(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let mut out = vec![(0.0, 0.0), (w, 0.0), (w, h * 0.82)];
    let mut first = bezier2(
        (w, h * 0.82),
        (w * 0.75, h * 1.02),
        (w * 0.5, h * 0.92),
        12,
        ppu,
    );
    if !first.is_empty() {
        first.remove(0);
    }
    out.extend(first);
    let mut second = bezier2(
        (w * 0.5, h * 0.92),
        (w * 0.25, h * 0.82),
        (0.0, h * 0.9),
        12,
        ppu,
    );
    if !second.is_empty() {
        second.remove(0);
    }
    out.extend(second);
    out.push((0.0, 0.0));
    out
}

fn wave_edge(
    x0: f32,
    x1: f32,
    y: f32,
    amplitude: f32,
    cycles: f32,
    invert: bool,
    ppu: f32,
) -> Vec<Pt> {
    let steps = ellipse_segment_count((x1 - x0).abs().max(amplitude.abs()) * 0.5 * ppu).max(48);
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let x = x0 + (x1 - x0) * t;
            let bump = (t * TAU * cycles).sin() * amplitude;
            (x, if invert { y - bump } else { y + bump })
        })
        .collect()
}

/// A solid flag about 75% of the frame tall. The top and bottom edges carry
/// the same sine wave, so the body keeps a constant height.
fn solid_wave(w: f32, h: f32, cycles: f32, ppu: f32) -> Vec<Pt> {
    let half = h * 0.375;
    let amplitude = h * 0.08;
    let mid = h * 0.5;
    let steps = ellipse_segment_count(w.max(h) * 0.5 * ppu).max(64);
    let mut out = Vec::with_capacity(steps * 2 + 2);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let bump = (t * TAU * cycles).sin() * amplitude;
        out.push((w * t, mid - half + bump));
    }
    for i in (0..=steps).rev() {
        let t = i as f32 / steps as f32;
        let bump = (t * TAU * cycles).sin() * amplitude;
        out.push((w * t, mid + half + bump));
    }
    out
}

fn punched_tape(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let amp = h * 0.08;
    let mut out = wave_edge(0.0, w, h * 0.12, amp, 2.0, false, ppu);
    out.push((w, h * 0.88));
    let bottom = wave_edge(0.0, w, h * 0.88, amp, 2.0, true, ppu);
    out.extend(bottom.into_iter().rev().skip(1));
    out
}

fn stored_data(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let d = detail(w, h);
    let cap = (d * 0.18).min(w * 0.25).max(0.01);
    let bow = (d * 0.18).min(w * 0.3).max(0.01);
    let cy = h * 0.5;
    let pi = std::f32::consts::PI;
    // Round on the left: a half ellipse from top to bottom via the left
    // edge. Neither arc's first point is repeated, so the top and bottom
    // edges each carry just their two end points instead of a flat run of
    // near-duplicate vertices along the frame edge.
    let mut out = arc_with_detail(cap, cy, cap, h * 0.5, -pi * 0.5, -pi * 1.5, ppu);
    // The right edge bows inward, towards the left; it starts at the
    // bottom-right corner the bottom edge ends at, so skip that point.
    let mut right = arc_with_detail(w, cy, bow, h * 0.5, pi * 0.5, pi * 1.5, ppu);
    if !right.is_empty() {
        right.remove(0);
    }
    out.extend(right);
    out
}

/// The outer intersection of two overlapping circles, picked away from the
/// cloud's centre so the arcs trace the outside of the union.
fn outer_circle_hit(a: (f32, f32, f32), b: (f32, f32, f32), center: Pt) -> Pt {
    let (ax, ay, ar) = a;
    let (bx, by, br) = b;
    let dx = bx - ax;
    let dy = by - ay;
    let d = (dx * dx + dy * dy).sqrt();
    if finite(d) && d > 1e-6 && finite(ar) && finite(br) {
        let along = (ar * ar - br * br + d * d) / (2.0 * d);
        let h2 = ar * ar - along * along;
        if finite(along) && h2 >= 0.0 {
            let h = h2.sqrt();
            let mx = ax + along * dx / d;
            let my = ay + along * dy / d;
            let first = (mx - dy / d * h, my + dx / d * h);
            let second = (mx + dy / d * h, my - dx / d * h);
            return if distance(first, center) >= distance(second, center) {
                first
            } else {
                second
            };
        }
    }
    let Some(dir) = normalize((ax - center.0, ay - center.1)) else {
        return (ax, ay);
    };
    (ax + dir.0 * ar, ay + dir.1 * ar)
}

/// The cloud body: seven overlapping circles whose outer arcs meet in sharp
/// inward creases. Intersections are found in unit space, then the lobes are
/// sampled in frame units.
fn cloud_body(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    const CIRCLES: [(f32, f32, f32); 7] = [
        (0.24, 0.40, 0.18),
        (0.45, 0.25, 0.21),
        (0.69, 0.30, 0.19),
        (0.84, 0.52, 0.15),
        (0.67, 0.72, 0.19),
        (0.43, 0.76, 0.18),
        (0.21, 0.62, 0.17),
    ];
    let n = CIRCLES.len();
    let mut gx = 0.0;
    let mut gy = 0.0;
    for &(x, y, _) in &CIRCLES {
        gx += x;
        gy += y;
    }
    let count = n as f32;
    gx /= count;
    gy /= count;
    let center = (gx, gy);
    let mut out: Vec<Pt> = Vec::new();
    for i in 0..n {
        let Some(&(cx, cy, r)) = CIRCLES.get(i) else {
            continue;
        };
        let Some(&prev) = CIRCLES.get((i + n - 1) % n) else {
            continue;
        };
        let Some(&next) = CIRCLES.get((i + 1) % n) else {
            continue;
        };
        let start = outer_circle_hit((cx, cy, r), prev, center);
        let end = outer_circle_hit((cx, cy, r), next, center);
        let a0 = (start.1 - cy).atan2(start.0 - cx);
        let a1 = (end.1 - cy).atan2(end.0 - cx);
        let sweep = a1 - a0;
        let other = if sweep >= 0.0 {
            sweep - TAU
        } else {
            sweep + TAU
        };
        let mid_distance = |turn: f32| {
            let (sin, cos) = (a0 + turn * 0.5).sin_cos();
            distance((cx + r * cos, cy + r * sin), center)
        };
        let turn = if mid_distance(sweep) >= mid_distance(other) {
            sweep
        } else {
            other
        };
        let lobe = arc_with_detail(cx * w, cy * h, r * w, r * h, a0, a0 + turn, ppu);
        // The next lobe starts at this lobe's endpoint.
        let count = lobe.len().saturating_sub(1);
        out.extend(lobe.into_iter().take(count));
    }
    out
}

fn heart(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let steps = ellipse_segment_count(w.max(h) * ppu).max(72);
    let mut points = Vec::with_capacity(steps);
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for i in 0..steps {
        let t = i as f32 / steps as f32 * TAU;
        let x = 16.0 * t.sin().powi(3);
        let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        points.push((x, y));
    }
    let span_x = (max_x - min_x).max(1e-6);
    let span_y = (max_y - min_y).max(1e-6);
    map_points(&points, |(x, y)| {
        ((x - min_x) / span_x * w, (max_y - y) / span_y * h)
    })
}

fn lightning_bolt(w: f32, h: f32) -> Vec<Pt> {
    let base = [
        (0.62, 0.0),
        (0.2, 0.54),
        (0.5, 0.54),
        (0.34, 1.0),
        (0.86, 0.42),
        (0.56, 0.42),
    ];
    map_points(&base, |(x, y)| (x * w, y * h))
}

fn moon(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let rx = w * 0.5;
    let ry = h * 0.5;
    let mut out = arc_with_detail(cx, cy, rx, ry, TAU * 0.25, TAU * 0.75, ppu);
    let r2x = rx * 0.95;
    let r2y = ry * 0.95;
    out.extend(arc_with_detail(
        cx + rx * 0.45,
        cy,
        r2x,
        r2y,
        -TAU * 0.25,
        -TAU * 0.75,
        ppu,
    ));
    out
}

fn ribbon(w: f32, h: f32, up: bool) -> Vec<Vec<Pt>> {
    // One clean silhouette for the raised-centre case, mirrored for
    // `ribbon_down`: a centre panel with a folded tail hanging behind each
    // side, the folds showing as short diagonals where each tail's inner
    // edge meets the panel's bottom corners, and a swallowtail notch in
    // the foot of each tail.
    let contour = vec![
        (w * 0.24, h * 0.22),
        (w * 0.76, h * 0.22),
        (w * 0.76, h * 0.38),
        (w, h * 0.38),
        (w, h * 0.84),
        (w * 0.93, h * 0.72),
        (w * 0.80, h * 0.84),
        (w * 0.80, h * 0.44),
        (w * 0.76, h * 0.56),
        (w * 0.24, h * 0.56),
        (w * 0.20, h * 0.44),
        (w * 0.20, h * 0.84),
        (w * 0.07, h * 0.72),
        (0.0, h * 0.84),
        (0.0, h * 0.38),
        (w * 0.24, h * 0.38),
    ];
    if up {
        vec![contour]
    } else {
        vec![map_points(&contour, |(x, y)| (x, h - y))]
    }
}

fn curved_ribbon(w: f32, h: f32, up: bool, ppu: f32) -> Vec<Vec<Pt>> {
    // Bend the clean straight ribbon silhouette along a shallow sine arc:
    // edges are subdivided by their horizontal travel (the bend depends
    // only on x, so a vertical edge bends uniformly as one straight
    // segment instead of spiking at its corners or piling points along
    // the frame edge), the height is squeezed a little so the raised
    // middle stays inside the frame, then the result is mirrored for
    // the downward form.
    let amplitude = h * 0.10;
    let pi = std::f32::consts::PI;
    let span_steps = ellipse_segment_count(w.max(h) * 0.5 * ppu).max(48);
    let bent: Vec<Vec<Pt>> = ribbon(w, h, true)
        .into_iter()
        .map(|contour| {
            let mut out = Vec::new();
            let n = contour.len();
            for i in 0..n {
                let Some(&(x0, y0)) = contour.get(i) else {
                    continue;
                };
                let Some(&(x1, y1)) = contour.get((i + 1) % n) else {
                    continue;
                };
                let steps = (((x1 - x0).abs() / w.max(1e-6)) * span_steps as f32).ceil() as usize;
                let steps = steps.clamp(1, span_steps);
                for step in 0..steps {
                    let t = step as f32 / steps as f32;
                    let x = x0 + (x1 - x0) * t;
                    let y = y0 + (y1 - y0) * t;
                    let bend = (pi * x / w.max(1e-6)).sin() * amplitude;
                    let bent_y = h * 0.5 + (y - h * 0.5) * 0.76 - bend;
                    out.push((x, bent_y.clamp(0.0, h)));
                }
            }
            out
        })
        .collect();
    if up {
        bent
    } else {
        bent.into_iter()
            .map(|contour| map_points(&contour, |(x, y)| (x, h - y)))
            .collect()
    }
}

fn scroll_vertical(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let body = rect_at(w * 0.16, h * 0.18, w * 0.84, h * 0.82);
    let roll = |y0: f32, y1: f32| {
        rounded_polygon_with_detail(
            &rect_at(w * 0.06, y0, w * 0.94, y1),
            detail(w, h) * 0.08,
            ppu,
        )
    };
    vec![body, roll(0.0, h * 0.16), roll(h * 0.84, h)]
}

fn scroll_horizontal(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let body = rect_at(w * 0.18, h * 0.16, w * 0.82, h * 0.84);
    let roll = |x0: f32, x1: f32| {
        rounded_polygon_with_detail(
            &rect_at(x0, h * 0.06, x1, h * 0.94),
            detail(w, h) * 0.08,
            ppu,
        )
    };
    vec![body, roll(0.0, w * 0.16), roll(w * 0.84, w)]
}

fn cross(a: Pt, b: Pt) -> f32 {
    a.0 * b.1 - a.1 * b.0
}

/// The edge (and fraction along it) closest to `point`.
fn nearest_edge(points: &[Pt], point: Pt) -> (usize, f32) {
    let n = points.len();
    let mut best = (0usize, 0.0f32);
    let mut best_distance = f32::INFINITY;
    for i in 0..n {
        let Some(&a) = points.get(i) else {
            continue;
        };
        let Some(&b) = points.get((i + 1) % n) else {
            continue;
        };
        let edge = sub(b, a);
        let len2 = dot(edge, edge);
        let frac = if len2 > 1e-12 {
            (dot(sub(point, a), edge) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let hit = add(a, mul(edge, frac));
        let d = distance(hit, point);
        if finite(d) && d < best_distance {
            best_distance = d;
            best = (i, frac);
        }
    }
    best
}

fn point_at(
    points: &[Pt],
    cumulative: &[f32],
    lengths: &[f32],
    total: f32,
    distance_along: f32,
) -> Pt {
    if total <= 0.0 || points.is_empty() {
        return points.first().copied().unwrap_or((0.0, 0.0));
    }
    let s = distance_along.rem_euclid(total);
    for i in 0..points.len() {
        let Some(&start) = cumulative.get(i) else {
            continue;
        };
        let Some(&len) = lengths.get(i) else {
            continue;
        };
        if len <= 0.0 || s < start || s > start + len {
            continue;
        }
        let Some(&a) = points.get(i) else {
            continue;
        };
        let Some(&b) = points.get((i + 1) % points.len()) else {
            continue;
        };
        return add(a, mul(sub(b, a), (s - start) / len));
    }
    points.first().copied().unwrap_or((0.0, 0.0))
}

/// Walk forward along the boundary from `from` to `to`, returning every vertex
/// passed and the end point (but not the start point).
fn walk_boundary(
    points: &[Pt],
    cumulative: &[f32],
    lengths: &[f32],
    total: f32,
    from: f32,
    to: f32,
) -> Vec<Pt> {
    let mut out = Vec::new();
    if total <= 0.0 {
        return out;
    }
    let span = (to - from).rem_euclid(total);
    if span <= 1e-6 {
        return out;
    }
    let limit = from + span;
    let mut passed: Vec<(f32, Pt)> = Vec::new();
    for i in 0..points.len() {
        let Some(&start) = cumulative.get(i) else {
            continue;
        };
        let Some(&point) = points.get(i) else {
            continue;
        };
        let mut at = start;
        while at <= from + 1e-6 {
            at += total;
        }
        if at < limit - 1e-6 {
            passed.push((at, point));
        }
    }
    passed.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.extend(passed.into_iter().map(|(_, point)| point));
    out.push(point_at(points, cumulative, lengths, total, to));
    out
}

/// Splice a wedge with its tip at `tip` into the nearest part of `body`.
///
/// The body's boundary is cut between two points a fixed distance either side of
/// where the ray from `center` to `tip` leaves the body; the gap is replaced by
/// the tip. The result is one simple contour, so an outline never draws through
/// the bubble.
fn splice_wedge(body: &[Pt], center: Pt, tip: Pt, half: f32) -> Vec<Pt> {
    let points: Vec<Pt> = body
        .iter()
        .copied()
        .filter(|(x, y)| finite(*x) && finite(*y))
        .collect();
    let n = points.len();
    if n < 3 || !finite(tip.0) || !finite(tip.1) {
        return points;
    }
    let mut lengths = Vec::with_capacity(n);
    let mut cumulative = Vec::with_capacity(n);
    let mut total = 0.0f32;
    for i in 0..n {
        let Some(&a) = points.get(i) else {
            continue;
        };
        let Some(&b) = points.get((i + 1) % n) else {
            continue;
        };
        cumulative.push(total);
        let len = distance(a, b);
        lengths.push(len);
        total += len;
    }
    if !finite(total) || total <= 1e-6 {
        return points;
    }

    let direction = sub(tip, center);
    let mut hit: Option<(f32, usize, f32)> = None;
    if length(direction) > 1e-6 {
        for i in 0..n {
            let Some(&a) = points.get(i) else {
                continue;
            };
            let Some(&b) = points.get((i + 1) % n) else {
                continue;
            };
            let edge = sub(b, a);
            let denom = cross(direction, edge);
            if denom.abs() <= 1e-9 {
                continue;
            }
            let offset = sub(a, center);
            let t = cross(offset, edge) / denom;
            let u = cross(offset, direction) / denom;
            if finite(t)
                && finite(u)
                && t > 1e-6
                && (-1e-6..=1.0 + 1e-6).contains(&u)
                && hit.is_none_or(|(best, _, _)| t < best)
            {
                hit = Some((t, i, u.clamp(0.0, 1.0)));
            }
        }
    }
    let (edge, fraction) = hit
        .map(|(_, edge, fraction)| (edge, fraction))
        .unwrap_or_else(|| nearest_edge(&points, tip));
    let start = cumulative.get(edge).copied().unwrap_or(0.0);
    let len = lengths.get(edge).copied().unwrap_or(0.0);
    let attach = start + len * fraction;
    let half = half.max(0.0).min(total * 0.45);
    let forward = (attach + half).rem_euclid(total);
    let backward = (attach - half).rem_euclid(total);

    let first = point_at(&points, &cumulative, &lengths, total, forward);
    let mut out = Vec::with_capacity(n + 2);
    out.push(tip);
    out.push(first);
    out.extend(walk_boundary(
        &points,
        &cumulative,
        &lengths,
        total,
        forward,
        backward,
    ));
    out
}

fn callout_wedge(w: f32, h: f32, body: &[Pt], tip: Pt) -> Vec<Vec<Pt>> {
    let half = detail(w, h) * 0.10;
    let center = (w * 0.5, h * 0.36);
    vec![splice_wedge(body, center, tip, half)]
}

fn line_callout_tail(w: f32, h: f32, kind: ShapeKind, adjust: &[f32]) -> Vec<Pt> {
    let t = callout_line_thickness(w, h);
    // The leader starts under the box's bottom edge, inset from the
    // bottom-left corner with clear horizontal room, so its top end
    // emerges from under the box instead of merging into the corner
    // as a wedge. Its centreline begins half a thickness below the
    // edge, so the band just meets the box outline there.
    let start_x = (w * 0.10).max(t * 2.0).min(w * 0.5);
    let y0 = h * 0.7 + t * 0.5;
    let point = |index: usize, fallback: (f32, f32)| -> Pt {
        (
            value(adjust, index * 2, fallback.0) * w,
            value(adjust, index * 2 + 1, fallback.1) * h,
        )
    };
    match kind {
        ShapeKind::CalloutLine => vec![(start_x, y0), point(0, (0.18, 0.97))],
        ShapeKind::CalloutLineBent => {
            vec![(start_x, y0), point(0, (0.17, 0.7)), point(1, (0.17, 0.97))]
        }
        _ => vec![
            (start_x, y0),
            point(0, (0.13, 0.8)),
            point(1, (0.24, 0.8)),
            point(2, (0.24, 0.97)),
        ],
    }
}

/// One box with a right-pointing block arrow fused to its right side, drawn
/// as a single closed silhouette so no outline cuts across the join.
fn arrow_callout_right(w: f32, h: f32) -> Vec<Pt> {
    let body = w * 0.62;
    let mid = h * 0.5;
    let shaft = h * 0.12;
    let head_half = h * 0.27;
    let head_start = w - (w - body) * 0.55;
    vec![
        (0.0, 0.0),
        (body, 0.0),
        (body, mid - shaft),
        (head_start, mid - shaft),
        (head_start, mid - head_half),
        (w, mid),
        (head_start, mid + head_half),
        (head_start, mid + shaft),
        (body, mid + shaft),
        (body, h),
        (0.0, h),
    ]
}

/// The same fused box-and-arrow pointing down.
fn arrow_callout_down(w: f32, h: f32) -> Vec<Pt> {
    let body = h * 0.62;
    let mid = w * 0.5;
    let shaft = w * 0.12;
    let head_half = w * 0.27;
    let head_start = h - (h - body) * 0.55;
    vec![
        (0.0, 0.0),
        (w, 0.0),
        (w, body),
        (mid + shaft, body),
        (mid + shaft, head_start),
        (mid + head_half, head_start),
        (mid, h),
        (mid - head_half, head_start),
        (mid - shaft, head_start),
        (mid - shaft, body),
        (0.0, body),
    ]
}

fn arrow_callout(w: f32, h: f32, kind: ShapeKind) -> Vec<Vec<Pt>> {
    match kind {
        ShapeKind::CalloutRightArrow => vec![arrow_callout_right(w, h)],
        ShapeKind::CalloutLeftArrow => {
            vec![map_points(&arrow_callout_right(w, h), |(x, y)| (w - x, y))]
        }
        ShapeKind::CalloutDownArrow => vec![arrow_callout_down(w, h)],
        ShapeKind::CalloutUpArrow => {
            vec![map_points(&arrow_callout_down(w, h), |(x, y)| (x, h - y))]
        }
        _ => vec![arrow_quad(w, h)],
    }
}

fn arrow_callout_left_right(w: f32, h: f32) -> Vec<Vec<Pt>> {
    let box_left = w * 0.30;
    let box_right = w * 0.70;
    let mid = h * 0.5;
    let shaft = h * 0.12;
    let head_half = h * 0.27;
    let right_head_start = w - (w - box_right) * 0.55;
    let left_head_start = box_left * 0.55;
    vec![vec![
        (box_left, 0.0),
        (box_right, 0.0),
        (box_right, mid - shaft),
        (right_head_start, mid - shaft),
        (right_head_start, mid - head_half),
        (w, mid),
        (right_head_start, mid + head_half),
        (right_head_start, mid + shaft),
        (box_right, mid + shaft),
        (box_right, h),
        (box_left, h),
        (box_left, mid + shaft),
        (left_head_start, mid + shaft),
        (left_head_start, mid + head_half),
        (0.0, mid),
        (left_head_start, mid - head_half),
        (left_head_start, mid - shaft),
        (box_left, mid - shaft),
    ]]
}

/// A central box with a block arrow fused to each side, as one silhouette.
fn arrow_callout_quad(w: f32, h: f32) -> Vec<Vec<Pt>> {
    let left = w * 0.28;
    let right = w * 0.72;
    let top = h * 0.28;
    let bottom = h * 0.72;
    let mx = w * 0.5;
    let my = h * 0.5;
    let shaft_x = w * 0.085;
    let shaft_y = h * 0.085;
    let head_x = w * 0.20;
    let head_y = h * 0.20;
    // Each head base sits partway between its box edge and the frame edge.
    let up_base = top * 0.45;
    let down_base = h - (h - bottom) * 0.45;
    let right_base = w - (w - right) * 0.45;
    let left_base = left * 0.45;
    vec![vec![
        (left, top),
        (mx - shaft_x, top),
        (mx - shaft_x, up_base),
        (mx - head_x, up_base),
        (mx, 0.0),
        (mx + head_x, up_base),
        (mx + shaft_x, up_base),
        (mx + shaft_x, top),
        (right, top),
        (right, my - shaft_y),
        (right_base, my - shaft_y),
        (right_base, my - head_y),
        (w, my),
        (right_base, my + head_y),
        (right_base, my + shaft_y),
        (right, my + shaft_y),
        (right, bottom),
        (mx + shaft_x, bottom),
        (mx + shaft_x, down_base),
        (mx + head_x, down_base),
        (mx, h),
        (mx - head_x, down_base),
        (mx - shaft_x, down_base),
        (mx - shaft_x, bottom),
        (left, bottom),
        (left, my + shaft_y),
        (left_base, my + shaft_y),
        (left_base, my + head_y),
        (0.0, my),
        (left_base, my - head_y),
        (left_base, my - shaft_y),
        (left, my - shaft_y),
    ]]
}

fn arrow_points(direction: ArrowDirection, w: f32, h: f32, adjust: &[f32]) -> Vec<Pt> {
    match direction {
        ArrowDirection::Right => arrow_right_adjusted(w, h, adjust),
        ArrowDirection::Left => {
            let source = arrow_right_adjusted(w, h, adjust);
            map_points(&source, |(x, y)| (w - x, y))
        }
        ArrowDirection::Up => {
            let source = arrow_right_adjusted(h, w, adjust);
            map_points(&source, |(x, y)| (y, h - x))
        }
        ArrowDirection::Down => {
            let source = arrow_right_adjusted(h, w, adjust);
            map_points(&source, |(x, y)| (w - y, x))
        }
    }
}

#[derive(Clone, Copy)]
enum ArrowDirection {
    Right,
    Left,
    Up,
    Down,
}

fn arrow_right_from(w: f32, h: f32, x0: f32, head_frac: f32, tail_frac: f32) -> Vec<Pt> {
    let d = w.min(h);
    let mid = h * 0.5;
    let tail = (d * tail_frac).min(h * 0.45);
    let x0 = coursecraft_course::safe_clamp(x0, 0.0, w * 0.5);
    let head = (d * head_frac).min((w - x0) * 0.9);
    vec![
        (x0, mid - tail),
        (w - head, mid - tail),
        (w - head, 0.0),
        (w, mid),
        (w - head, h),
        (w - head, mid + tail),
        (x0, mid + tail),
    ]
}

fn arrow_right(w: f32, h: f32) -> Vec<Pt> {
    arrow_right_from(w, h, 0.0, 0.5, 0.25)
}

fn arrow_right_adjusted(w: f32, h: f32, adjust: &[f32]) -> Vec<Pt> {
    arrow_right_from(w, h, 0.0, value(adjust, 0, 0.5), value(adjust, 1, 0.25))
}

fn arrow_left_right_adjusted(w: f32, h: f32, adjust: &[f32]) -> Vec<Pt> {
    let d = w.min(h);
    let mid = h * 0.5;
    // Clamp the shaft half-thickness to the head's base half-height
    // (`h * 0.5`), and join the shaft exactly at the head's base
    // vertices once it reaches them: below 80% of the base the shaft
    // corner sits on the head-base line with a clear step segment up
    // to the base vertex, and at or past 80% the corner snaps onto the
    // base vertex itself, so no hairline step is left for the outline
    // to spike at thick widths. (Snapping rather than stopping at
    // 80% is what removes the notch: a step of a few percent of the
    // frame reads as a nick, not as a shaft.)
    let requested = (d * value(adjust, 1, 0.25)).max(0.0);
    let hh = h * 0.5;
    let tail = if requested >= hh * 0.8 { hh } else { requested };
    let head = (d * value(adjust, 0, 0.5)).min(w * 0.4).max(0.0);
    vec![
        (0.0, mid),
        (head, mid - hh),
        (head, mid - tail),
        (w - head, mid - tail),
        (w - head, mid - hh),
        (w, mid),
        (w - head, mid + hh),
        (w - head, mid + tail),
        (head, mid + tail),
        (head, mid + hh),
    ]
}

fn arrow_up_down_adjusted(w: f32, h: f32, adjust: &[f32]) -> Vec<Pt> {
    // The up-down form of `arrow_left_right_adjusted`, drawn directly in
    // its own orientation instead of rotated through the swapped frame:
    // rotating meant the shaft-thickness snap was judged against the
    // other frame side (`h * 0.5` before the swap), so on a wide frame
    // at maximum shaft the step to the head base stayed a short
    // rectangle instead of snapping onto the base vertices, leaving
    // notches and hairline spikes at the head bases. Here the snap is
    // judged against this shape's own head-base half-width (`w * 0.5`);
    // the threshold is lower because at maximum shaft on a wide frame
    // (130x100) the requested thickness is only about 69% of that
    // half-width, yet the short step it leaves there is exactly the
    // notch seen on the adjustment sheet.
    let d = w.min(h);
    let mid = w * 0.5;
    let requested = (d * value(adjust, 1, 0.25)).max(0.0);
    let hh = w * 0.5;
    let tail = if requested >= hh * 0.65 {
        hh
    } else {
        requested
    };
    let head = (d * value(adjust, 0, 0.5)).min(h * 0.4).max(0.0);
    vec![
        (mid, h),
        (mid - hh, h - head),
        (mid - tail, h - head),
        (mid - tail, head),
        (mid - hh, head),
        (mid, 0.0),
        (mid + hh, head),
        (mid + tail, head),
        (mid + tail, h - head),
        (mid + hh, h - head),
    ]
}

/// Quad arrow in unit space: a 16% shaft, 36%-wide and 18%-long heads.
fn arrow_quad(w: f32, h: f32) -> Vec<Pt> {
    let points = [
        (0.50, 0.00),
        (0.68, 0.18),
        (0.58, 0.18),
        (0.58, 0.42),
        (0.82, 0.42),
        (0.82, 0.32),
        (1.00, 0.50),
        (0.82, 0.68),
        (0.82, 0.58),
        (0.58, 0.58),
        (0.58, 0.82),
        (0.68, 0.82),
        (0.50, 1.00),
        (0.32, 0.82),
        (0.42, 0.82),
        (0.42, 0.58),
        (0.18, 0.58),
        (0.18, 0.68),
        (0.00, 0.50),
        (0.18, 0.32),
        (0.18, 0.42),
        (0.42, 0.42),
        (0.42, 0.18),
        (0.32, 0.18),
    ];
    map_points(&points, |(x, y)| (x * w, y * h))
}

fn arrow_left_right_up(w: f32, h: f32) -> Vec<Pt> {
    let points = [
        (0.50, 0.00),
        (0.68, 0.18),
        (0.58, 0.18),
        (0.58, 0.42),
        (0.82, 0.42),
        (0.82, 0.32),
        (1.00, 0.50),
        (0.82, 0.68),
        (0.82, 0.58),
        (0.58, 0.58),
        (0.58, 1.00),
        (0.42, 1.00),
        (0.42, 0.58),
        (0.18, 0.58),
        (0.18, 0.68),
        (0.00, 0.50),
        (0.18, 0.32),
        (0.18, 0.42),
        (0.42, 0.42),
        (0.42, 0.18),
        (0.32, 0.18),
    ];
    map_points(&points, |(x, y)| (x * w, y * h))
}

fn arrow_bent(w: f32, h: f32) -> Vec<Pt> {
    let d = w.min(h);
    let tail = (d * 0.3).min(h * 0.4);
    let head = (d * 0.5).min(w * 0.4);
    let hh = (d * 0.35).min(h * 0.45);
    let arm = hh - tail * 0.5;
    vec![
        (0.0, h),
        (0.0, arm),
        (w - head, arm),
        (w - head, 0.0),
        (w, hh),
        (w - head, hh * 2.0),
        (w - head, arm + tail),
        (tail, arm + tail),
        (tail, h),
    ]
}

fn arrow_u_turn(w: f32, h: f32) -> Vec<Pt> {
    let d = w.min(h);
    let tail = (d * 0.18).min(w * 0.2).min(h * 0.2);
    let head = (d * 0.35).min(h * 0.4);
    let hh = ((w - tail) * 0.5).min(d * 0.35);
    let center = w - hh;
    vec![
        (0.0, h),
        (0.0, 0.0),
        (center + tail * 0.5, 0.0),
        (center + tail * 0.5, h - head),
        (center + hh, h - head),
        (center, h),
        (center - hh, h - head),
        (center - tail * 0.5, h - head),
        (center - tail * 0.5, tail),
        (tail, tail),
        (tail, h),
    ]
}

fn arrow_left_up(w: f32, h: f32) -> Vec<Pt> {
    let d = w.min(h);
    let tail = d * 0.2;
    let head = (d * 0.35).min(w * 0.3);
    let hh = (d * 0.3).min(h * 0.25);
    let center = w - hh;
    let y0 = (h * 0.62).max(hh + tail).min(h - hh - tail);
    vec![
        (center, 0.0),
        (center + hh, head),
        (center + tail * 0.5, head),
        (center + tail * 0.5, h),
        (center - tail * 0.5, h),
        (center - tail * 0.5, y0 + tail * 0.5),
        (head, y0 + tail * 0.5),
        (head, y0 + hh),
        (0.0, y0),
        (head, y0 - hh),
        (head, y0 - tail * 0.5),
        (center - tail * 0.5, y0 - tail * 0.5),
        (center - tail * 0.5, head),
        (center - hh, head),
    ]
}

fn arrow_bent_up(w: f32, h: f32) -> Vec<Pt> {
    let d = w.min(h);
    let tail = d * 0.2;
    let head = (d * 0.35).min(h * 0.4);
    let hh = (d * 0.3).min(w * 0.3);
    let center = w * 0.5;
    vec![
        (0.0, h),
        (0.0, h - tail),
        (center - tail * 0.5, h - tail),
        (center - tail * 0.5, head),
        (center - hh, head),
        (center, 0.0),
        (center + hh, head),
        (center + tail * 0.5, head),
        (center + tail * 0.5, h),
    ]
}

fn sample_quad(p0: Pt, p1: Pt, p2: Pt, ppu: f32) -> Vec<Pt> {
    bezier2(p0, p1, p2, 20, ppu)
}

fn tapered_arrow(centerline: &[Pt], thickness: f32, head_half: f32, head_len: f32) -> Vec<Pt> {
    if centerline.len() < 2 || !finite(thickness) || thickness <= 0.0 {
        return Vec::new();
    }
    let half = thickness * 0.5;
    let mut base = 0;
    let mut walked = 0.0;
    for i in (0..centerline.len() - 1).rev() {
        walked += distance(centerline[i], centerline[i + 1]);
        if walked >= head_len {
            base = i;
            break;
        }
    }
    if base == 0 {
        base = centerline.len().saturating_sub(2);
    }
    if base == 0 {
        return Vec::new();
    }

    let mut left = Vec::with_capacity(base + 1);
    let mut right = Vec::with_capacity(base + 1);
    let mut base_normal = (0.0, 0.0);
    for i in 0..=base {
        let tangent = if i == 0 {
            sub(centerline[1], centerline[0])
        } else if i + 1 == centerline.len() {
            sub(centerline[i], centerline[i - 1])
        } else {
            sub(centerline[i + 1], centerline[i - 1])
        };
        let Some(unit) = normalize(tangent) else {
            continue;
        };
        let normal = (-unit.1, unit.0);
        if i == base {
            base_normal = normal;
        }
        left.push(add(centerline[i], mul(normal, half)));
        right.push(sub(centerline[i], mul(normal, half)));
    }
    if left.len() < 2 || right.len() < 2 {
        return Vec::new();
    }
    let tip = *centerline.last().unwrap_or(&(0.0, 0.0));
    let base_point = centerline[base];
    let head_left = add(base_point, mul(base_normal, head_half));
    let head_right = sub(base_point, mul(base_normal, head_half));

    let mut out = left;
    out.push(head_left);
    out.push(tip);
    out.push(head_right);
    out.extend(right.into_iter().rev());
    out
}

fn curved_arrow(w: f32, h: f32, kind: ShapeKind, ppu: f32) -> Vec<Pt> {
    let d = w.min(h);
    let thickness = d * 0.18;
    let head_half = d * 0.3;
    let head_len = d * 0.3;
    let (centerline, _direction) = match kind {
        ShapeKind::ArrowCurvedRight => (
            sample_quad((0.0, h * 0.6), (w * 0.5, h * 0.75), (w, h * 0.45), ppu),
            ArrowDirection::Right,
        ),
        ShapeKind::ArrowCurvedLeft => (
            sample_quad((w, h * 0.6), (w * 0.5, h * 0.75), (0.0, h * 0.45), ppu),
            ArrowDirection::Left,
        ),
        ShapeKind::ArrowCurvedUp => (
            sample_quad((w * 0.3, h), (w * 0.5, h * 0.55), (w * 0.55, 0.0), ppu),
            ArrowDirection::Up,
        ),
        _ => (
            sample_quad((w * 0.3, 0.0), (w * 0.5, h * 0.45), (w * 0.55, h), ppu),
            ArrowDirection::Down,
        ),
    };
    tapered_arrow(&centerline, thickness, head_half, head_len)
}

fn striped_right_arrow(w: f32, h: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    let mid = h * 0.5;
    let tail = (d * 0.25).min(h * 0.45);
    let bar = (d * 0.05).max(0.0);
    // Wide enough that a thick outline on the neighbouring bars does not
    // bridge the gap and fuse the stripes into one block.
    let gap = (d * 0.08).max(0.0);
    let start = (bar * 2.0 + gap * 2.0).min(w * 0.45);
    if bar <= 0.0 || gap <= 0.0 || tail <= 0.0 {
        return vec![arrow_right(w, h)];
    }
    vec![
        rect_at(0.0, mid - tail, bar, mid + tail),
        rect_at(bar + gap, mid - tail, bar * 2.0 + gap, mid + tail),
        arrow_right_from(w, h, start, 0.5, 0.25),
    ]
}

fn notched_right_arrow(w: f32, h: f32) -> Vec<Pt> {
    let d = w.min(h);
    let mid = h * 0.5;
    let tail = (d * 0.25).min(h * 0.45);
    let head = (d * 0.5).min(w * 0.9);
    let notch = (d * 0.25).min(w * 0.2);
    vec![
        (0.0, mid - tail),
        (w - head, mid - tail),
        (w - head, 0.0),
        (w, mid),
        (w - head, h),
        (w - head, mid + tail),
        (0.0, mid + tail),
        (notch, mid),
    ]
}

fn pentagon_arrow(w: f32, h: f32, adjust: &[f32]) -> Vec<Pt> {
    let d = w.min(h);
    let head = (d * value(adjust, 0, 0.5)).min(w * 0.9);
    vec![
        (0.0, 0.0),
        (w - head, 0.0),
        (w, h * 0.5),
        (w - head, h),
        (0.0, h),
    ]
}

fn chevron(w: f32, h: f32, adjust: &[f32]) -> Vec<Pt> {
    let d = w.min(h);
    let default_head = (d * 0.35).min(w * 0.45);
    let default_notch = (d * 0.25).min(w * 0.35);
    let head = (d * value(adjust, 0, 0.35)).min(w * 0.45);
    // Keep the default notch while moving the point with the handle.
    let notch = if default_head > 1e-6 {
        (default_notch * (head / default_head)).min(w * 0.35)
    } else {
        default_notch
    };
    vec![
        (0.0, 0.0),
        (w - head, 0.0),
        (w, h * 0.5),
        (w - head, h),
        (0.0, h),
        (notch, h * 0.5),
    ]
}

fn circular_arrow(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let d = w.min(h);
    let cx = w * 0.5;
    let cy = h * 0.5;
    let radius = d * 0.34;
    let centerline = arc_with_detail(cx, cy, radius, radius, -TAU * 0.17, TAU * 0.66, ppu);
    tapered_arrow(&centerline, d * 0.18, d * 0.32, d * 0.32)
}

fn line_thickness(w: f32, h: f32) -> f32 {
    // A line shape with one zero dimension (a horizontal line at height 0)
    // has no smaller side to measure from, so its thickness comes from
    // the length instead; with both sides positive this is unchanged.
    let d = if w == 0.0 || h == 0.0 {
        w.max(h).max(0.0)
    } else {
        detail(w, h)
    };
    (3.0_f32.min(d * 0.5)).max(d * 0.04).max(0.01)
}

fn line_band(w: f32, h: f32, points: &[Pt]) -> Vec<Pt> {
    stroke_polyline(points, line_thickness(w, h))
}

fn line_arrow_horizontal(w: f32, h: f32, both: bool) -> Vec<Pt> {
    let t = line_thickness(w, h);
    let mid = h * 0.5;
    let head = (12.0_f32.min(w * 0.42)).max(t * 3.0).min(w * 0.48);
    let head_half = (t * 2.4).min(h * 0.35).max(t * 1.2);
    if both {
        vec![
            (0.0, mid),
            (head, mid - head_half),
            (head, mid - t * 0.5),
            (w - head, mid - t * 0.5),
            (w - head, mid - head_half),
            (w, mid),
            (w - head, mid + head_half),
            (w - head, mid + t * 0.5),
            (head, mid + t * 0.5),
            (head, mid + head_half),
        ]
    } else {
        vec![
            (0.0, mid - t * 0.5),
            (w - head, mid - t * 0.5),
            (w - head, mid - head_half),
            (w, mid),
            (w - head, mid + head_half),
            (w - head, mid + t * 0.5),
            (0.0, mid + t * 0.5),
        ]
    }
}

fn line_arrow_vertical(w: f32, h: f32, both: bool) -> Vec<Pt> {
    let source = line_arrow_horizontal(h, w, both);
    map_points(&source, |(x, y)| (y, h - x))
}

/// A start angle and a sweep in `(0, TAU]` for angle-driven shapes.
///
/// Handle drags can wrap an angle past a full turn, and the stored ranges
/// allow `start == end`. Wrapping the raw difference into one turn means a
/// zero or whole-turn difference draws the full ellipse/ring instead of
/// nothing, and a difference past one turn never spirals over itself.
fn normalized_sweep(start: f32, end: f32) -> (f32, f32) {
    if !finite(start) || !finite(end) {
        return (0.0, TAU);
    }
    let sweep = (end - start).rem_euclid(TAU);
    let sweep = if sweep <= 1e-4 || sweep >= TAU - 1e-4 {
        TAU
    } else {
        sweep.max(0.02)
    };
    (start, start + sweep)
}

fn pie(w: f32, h: f32, adjust: &[f32], ppu: f32) -> Vec<Pt> {
    let (start, end) = normalized_sweep(value(adjust, 0, 0.0), value(adjust, 1, TAU * 0.75));
    let mut out = vec![(w * 0.5, h * 0.5)];
    out.extend(arc_with_detail(
        w * 0.5,
        h * 0.5,
        w * 0.5,
        h * 0.5,
        start,
        end,
        ppu,
    ));
    out
}

fn chord(w: f32, h: f32, adjust: &[f32], ppu: f32) -> Vec<Pt> {
    let (start, end) = normalized_sweep(value(adjust, 0, 0.0), value(adjust, 1, TAU * 0.75));
    arc_with_detail(w * 0.5, h * 0.5, w * 0.5, h * 0.5, start, end, ppu)
}

fn teardrop(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    // An elliptical body scaled with the frame, whose upper-right quarter is
    // stretched into a point at the frame's top-right corner. Each joining
    // curve leaves its ellipse point along the ellipse tangent (vertical at
    // the right point, horizontal at the top point) so the join stays smooth
    // at any aspect ratio and nothing is flattened against the frame edge.
    let rx = w * 0.46;
    let ry = h * 0.46;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let tip = (w, 0.0);
    let right = (cx + rx, cy);
    let top = (cx, cy - ry);
    let mut out = vec![tip];
    let right_control = (right.0, cy * 0.3);
    let mut right_curve = bezier2(tip, right_control, right, 12, ppu);
    if !right_curve.is_empty() {
        right_curve.remove(0);
    }
    out.extend(right_curve);
    let mut body = arc_with_detail(cx, cy, rx, ry, 0.0, TAU * 0.75, ppu);
    if !body.is_empty() {
        body.remove(0);
    }
    out.extend(body);
    let top_control = (cx + rx * 0.75, top.1);
    let mut top_curve = bezier2(top, top_control, tip, 12, ppu);
    if !top_curve.is_empty() {
        top_curve.remove(0);
    }
    out.extend(top_curve);
    out
}

fn frame_contours(w: f32, h: f32, adjust: &[f32]) -> Vec<Vec<Pt>> {
    let inset = detail(w, h) * value(adjust, 0, 0.125);
    if inset <= 0.0 || inset * 2.0 >= w.min(h) {
        return vec![rectangle_points(w, h)];
    }
    vec![
        rectangle_points(w, h),
        rect_at(inset, inset, w - inset, h - inset),
    ]
}

fn half_frame(w: f32, h: f32) -> Vec<Pt> {
    // Top bar and left bar only, meeting at the top-left, with the two free
    // ends cut at an angle.
    let d = detail(w, h);
    let bar = (d * 0.18).min(w * 0.45).min(h * 0.45);
    let slant = (bar * 0.8).min(w * 0.4).min(h * 0.4);
    vec![
        (0.0, 0.0),
        (w, 0.0),
        (w - slant, bar),
        (bar, bar),
        (bar, h - slant),
        (0.0, h),
    ]
}

fn corner_shape(w: f32, h: f32) -> Vec<Pt> {
    let arm = detail(w, h) * 0.3;
    vec![
        (0.0, 0.0),
        (w, 0.0),
        (w, arm),
        (arm, arm),
        (arm, h),
        (0.0, h),
    ]
}

fn plaque(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    // Concave corners: quarter circles centred on the frame corners, so the
    // material is cut back into the shape rather than snip-cut out of it.
    let r = (detail(w, h) * 0.18).min(w * 0.45).min(h * 0.45);
    let pi = std::f32::consts::PI;
    let mut out = vec![(r, 0.0)];
    out.extend(arc_with_detail(w, 0.0, r, r, pi, pi * 0.5, ppu));
    out.extend(arc_with_detail(w, h, r, r, -pi * 0.5, -pi, ppu));
    out.extend(arc_with_detail(0.0, h, r, r, 0.0, -pi * 0.5, ppu));
    out.extend(arc_with_detail(0.0, 0.0, r, r, pi * 0.5, 0.0, ppu));
    out
}

/// The can lid's half-height, clamped so the lid, the gap below it and the
/// body arc always fit inside the frame with room to spare: at most 22% of
/// the height, so the body's straight walls (from below the lid gap down
/// to where the bottom arc starts) keep at least 30% of the frame height
/// even at the maximum adjustment, and at least a visible sliver even at
/// the smallest adjustment.
fn can_lid_radius(w: f32, h: f32, adjust: &[f32]) -> f32 {
    let d = detail(w, h);
    let requested = (h * value(adjust, 0, 0.12)).min(w * 0.4);
    let floor = (d * 0.035).max(0.01).min(h * 0.22);
    requested.clamp(floor, (h * 0.22).max(floor))
}

fn can(w: f32, h: f32, adjust: &[f32], ppu: f32) -> Vec<Vec<Pt>> {
    let ry = can_lid_radius(w, h, adjust);
    let gap = detail(w, h) * 0.04;
    let top = ellipse(w * 0.5, ry, w * 0.5, ry, ppu);
    let cy_bottom = h - ry;
    let body_top = (ry * 2.0 + gap).min(cy_bottom);
    let mut body = vec![(0.0, body_top), (w, body_top)];
    body.extend(arc_with_detail(
        w * 0.5,
        cy_bottom,
        w * 0.5,
        ry,
        0.0,
        std::f32::consts::PI,
        ppu,
    ));
    vec![top, body]
}

fn cube(w: f32, h: f32, adjust: &[f32]) -> Vec<Vec<Pt>> {
    let depth = value(adjust, 0, 0.25);
    let top = (w * 0.5, 0.0);
    let top_right = (w, h * depth);
    let bottom_right = (w, h * (1.0 - depth));
    let bottom = (w * 0.5, h);
    let bottom_left = (0.0, h * (1.0 - depth));
    let top_left = (0.0, h * depth);
    let center = (w * 0.5, h * 0.5);
    let gap = detail(w, h) * 0.02;
    let faces = [
        vec![top_left, top, top_right, center],
        vec![top_left, center, bottom, bottom_left],
        vec![center, top_right, bottom_right, bottom],
    ];
    faces.iter().map(|face| shrink_polygon(face, gap)).collect()
}

fn folded_corner(w: f32, h: f32, adjust: &[f32]) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    let fold = (d * value(adjust, 0, 0.28)).min(w * 0.45).min(h * 0.45);
    // One small plump triangle in the cut-off corner, sharing the page's
    // cut edge exactly (like the two halves of `FlowSort` share theirs),
    // so the fold reads as a single crease line instead of a thin double
    // sliver between two parallel outlines. The flap starts at the frame
    // corner, clear of the page polygon, so the filler's nesting test
    // never samples a point on the page's edge.
    let page = vec![(0.0, 0.0), (w, 0.0), (w, h - fold), (w - fold, h), (0.0, h)];
    let triangle = vec![(w, h), (w - fold, h), (w, h - fold)];
    vec![page, triangle]
}

fn smiley(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    let mut contours = vec![ellipse_in_frame(w, h, ppu)];
    let eye = (d * 0.075).max(0.01);
    contours.push(ellipse(w * 0.34, h * 0.36, eye, eye, ppu));
    contours.push(ellipse(w * 0.66, h * 0.36, eye, eye, ppu));
    // A smile low on the face: the lower arc of a circle, opening upward.
    contours.push(arc_band(
        w * 0.5,
        h * 0.45,
        w * 0.30,
        h * 0.30,
        std::f32::consts::PI * 0.18,
        std::f32::consts::PI * 0.82,
        (d * 0.09).max(0.01),
        ppu,
    ));
    contours
}

fn sun(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let body_x = w * 0.26;
    let body_y = h * 0.26;
    let mut contours = vec![ellipse(cx, cy, body_x, body_y, ppu)];
    let rays = 8usize;
    let inner = 0.36;
    let outer = 0.5;
    for i in 0..rays {
        let angle = -TAU * 0.25 + i as f32 * TAU / rays as f32;
        let half = TAU / rays as f32 * 0.16;
        let a = (cx + angle.cos() * w * inner, cy + angle.sin() * h * inner);
        let b = (
            cx + (angle - half).cos() * w * outer,
            cy + (angle - half).sin() * h * outer,
        );
        let c = (
            cx + (angle + half).cos() * w * outer,
            cy + (angle + half).sin() * h * outer,
        );
        contours.push(vec![a, b, c]);
    }
    contours
}

fn arc_shape(w: f32, h: f32, adjust: &[f32], ppu: f32) -> Vec<Pt> {
    // The top-right quarter of the frame's ellipse by default, drawn as a
    // band. The sweep is wrapped into one turn so extreme handle values
    // draw a ring sector instead of nothing or a spiral.
    let (start, end) = normalized_sweep(
        value(adjust, 0, -std::f32::consts::PI * 0.5),
        value(adjust, 1, 0.0),
    );
    arc_band(
        w * 0.5,
        h * 0.5,
        w * 0.5,
        h * 0.5,
        start,
        end,
        (detail(w, h) * 0.12).max(0.01),
        ppu,
    )
}

fn block_arc(w: f32, h: f32, adjust: &[f32], ppu: f32) -> Vec<Pt> {
    let d = detail(w, h);
    let cx = w * 0.5;
    let cy = h * 0.5;
    let rx = w * 0.5;
    let ry = h * 0.5;
    let thickness = (d * value(adjust, 0, 0.2))
        .max(0.01)
        .min(rx * 0.9)
        .min(ry * 0.9);
    let inner_rx = (rx - thickness).max(rx * 0.05);
    let inner_ry = (ry - thickness).max(ry * 0.05);
    let (start, end) = normalized_sweep(
        value(adjust, 1, std::f32::consts::PI),
        value(adjust, 2, TAU),
    );
    let mut out = arc_with_detail(cx, cy, rx, ry, start, end, ppu);
    out.extend(arc_with_detail(cx, cy, inner_rx, inner_ry, end, start, ppu));
    out
}

fn bracket(w: f32, h: f32, left: bool, arm_frac: f32) -> Vec<Pt> {
    // An axis-aligned eight-vertex band: a vertical spine with a flat
    // horizontal arm at each end. Building the polygon directly (rather
    // than stroking the centreline) keeps every edge horizontal or
    // vertical, so the arms never taper or slant inward.
    let thickness = (detail(w, h) * 0.14).max(0.01).min(w * 0.45).min(h * 0.45);
    let arm = (w * arm_frac)
        .max(thickness * 1.5)
        .min(w * 0.95)
        .max(thickness);
    if left {
        vec![
            (arm, 0.0),
            (0.0, 0.0),
            (0.0, h),
            (arm, h),
            (arm, h - thickness),
            (thickness, h - thickness),
            (thickness, thickness),
            (arm, thickness),
        ]
    } else {
        vec![
            (w - arm, 0.0),
            (w, 0.0),
            (w, h),
            (w - arm, h),
            (w - arm, h - thickness),
            (w - thickness, h - thickness),
            (w - thickness, thickness),
            (w - arm, thickness),
        ]
    }
}

fn brace(w: f32, h: f32, left: bool, arm: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // One closed outline: the outer boundary runs down the spine side to
    // the centre point and back, then the inner boundary returns up the
    // hollow side to a shallower notch, so the two sides never cross and
    // no band is flattened against the top or bottom of the frame. The
    // top and bottom ends sit a fraction of the thickness inside the
    // frame instead of on its edges.
    let thickness = (detail(w, h) * 0.11).max(0.01);
    let arm = arm.max(thickness * 2.0).min(w * 0.92).max(0.01);
    let spine = (arm * 0.32)
        .max(thickness * 0.65)
        .min(arm - thickness * 0.6);
    let outer_x = spine - thickness * 0.5;
    let inner_x = spine + thickness * 0.5;
    let mid = h * 0.5;
    let neck = h * 0.10;
    let corner = h * 0.12;
    let top_y = thickness * 0.6;
    let bottom_y = h - top_y;
    let mut tip_x = (outer_x - arm * 0.18).max(thickness * 0.25);
    let mut notch_x = tip_x + thickness * 0.9;
    if notch_x > inner_x - thickness * 0.1 {
        notch_x = (inner_x - thickness * 0.1).max(thickness * 0.3);
        tip_x = (notch_x - thickness * 0.9).max(thickness * 0.08);
    }
    let mut out: Vec<Pt> = Vec::new();
    fn push_chain(out: &mut Vec<Pt>, points: Vec<Pt>) {
        let skip = if out.is_empty() { 0 } else { 1 };
        out.extend(points.into_iter().skip(skip));
    }
    // Outer boundary: top end, down to the centre point, and back.
    push_chain(
        &mut out,
        bezier2(
            (arm, top_y),
            (outer_x, top_y),
            (outer_x, top_y + corner),
            12,
            ppu,
        ),
    );
    push_chain(
        &mut out,
        bezier2(
            (outer_x, top_y + corner),
            (outer_x, mid - neck),
            (tip_x, mid),
            16,
            ppu,
        ),
    );
    push_chain(
        &mut out,
        bezier2(
            (tip_x, mid),
            (outer_x, mid + neck),
            (outer_x, bottom_y - corner),
            16,
            ppu,
        ),
    );
    push_chain(
        &mut out,
        bezier2(
            (outer_x, bottom_y - corner),
            (outer_x, bottom_y),
            (arm, bottom_y),
            12,
            ppu,
        ),
    );
    // Bottom end face, then the inner boundary back up to the top end.
    out.push((arm, bottom_y - thickness));
    push_chain(
        &mut out,
        bezier2(
            (arm, bottom_y - thickness),
            (inner_x, bottom_y - thickness),
            (inner_x, bottom_y - corner),
            12,
            ppu,
        ),
    );
    push_chain(
        &mut out,
        bezier2(
            (inner_x, bottom_y - corner),
            (inner_x, mid + neck),
            (notch_x, mid),
            16,
            ppu,
        ),
    );
    push_chain(
        &mut out,
        bezier2(
            (notch_x, mid),
            (inner_x, mid - neck),
            (inner_x, top_y + thickness + corner),
            16,
            ppu,
        ),
    );
    push_chain(
        &mut out,
        bezier2(
            (inner_x, top_y + thickness + corner),
            (inner_x, top_y + thickness),
            (arm, top_y + thickness),
            12,
            ppu,
        ),
    );
    if left {
        vec![out]
    } else {
        vec![map_points(&out, |(x, y)| (w - x, y))]
    }
}

fn math_bars(w: f32, h: f32, count: usize) -> Vec<Vec<Pt>> {
    let mut contours = Vec::new();
    let bar_h = h * 0.13;
    let start = if count == 2 { 0.3 } else { 0.44 };
    for i in 0..count {
        let y = h * (start + i as f32 * 0.26);
        contours.push(rect_at(w * 0.12, y, w * 0.88, y + bar_h));
    }
    contours
}

fn flow_predefined(w: f32, h: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    let bar = (d * 0.03).max(0.01);
    let left = w * 0.14;
    let right = w * 0.86;
    vec![
        rect_at(0.0, 0.0, left - bar, h),
        rect_at(left + bar, 0.0, right - bar, h),
        rect_at(right + bar, 0.0, w, h),
    ]
}

fn flow_internal_storage(w: f32, h: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    let bar = (d * 0.025).max(0.01);
    let left = w * 0.14;
    let top = h * 0.14;
    vec![
        rect_at(0.0, 0.0, left - bar, h),
        rect_at(left + bar, 0.0, w, top - bar),
        rect_at(left + bar, top + bar, w, h),
    ]
}

fn flow_multidocument(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    let step = (d * 0.16).min(w * 0.2).min(h * 0.2).max(0.01);
    let gap = (d * 0.08).min(step * 0.5).max(0.001);
    let front = translate(
        &wavy_document(w - 2.0 * step, h - 2.0 * step, ppu),
        0.0,
        2.0 * step,
    );
    let middle = vec![
        (step, step),
        (w - step, step),
        (w - step, h - step),
        (w - 2.0 * step + gap, h - step),
        (w - 2.0 * step + gap, 2.0 * step - gap),
        (step, 2.0 * step - gap),
    ];
    let back = vec![
        (2.0 * step, 0.0),
        (w, 0.0),
        (w, h - 2.0 * step),
        (w - step + gap, h - 2.0 * step),
        (w - step + gap, step - gap),
        (2.0 * step, step - gap),
    ];
    vec![front, middle, back]
}

fn flow_collate(w: f32, h: f32) -> Vec<Vec<Pt>> {
    // Two triangles meeting at the centre point, the classic hourglass.
    let centre = (w * 0.5, h * 0.5);
    vec![
        vec![(0.0, 0.0), (w, 0.0), centre],
        vec![centre, (w, h), (0.0, h)],
    ]
}

fn flow_sort(w: f32, h: f32) -> Vec<Vec<Pt>> {
    // Two triangles sharing the middle horizontal edge: one diamond
    // divided by a bar.
    let mid_left = (0.0, h * 0.5);
    let mid_right = (w, h * 0.5);
    vec![
        vec![(w * 0.5, 0.0), mid_right, mid_left],
        vec![mid_left, mid_right, (w * 0.5, h)],
    ]
}

fn flow_delay(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let r = (h * 0.5).min(w * 0.45);
    let mut out = vec![(0.0, 0.0), (w - r, 0.0)];
    // Skip the arc's first point: it is the same top seam vertex just
    // pushed, so repeating it left a three-point run along the top edge.
    let mut cap = arc_with_detail(w - r, h * 0.5, r, h * 0.5, -TAU * 0.25, TAU * 0.25, ppu);
    if !cap.is_empty() {
        cap.remove(0);
    }
    out.extend(cap);
    out.push((0.0, h));
    out
}

fn flow_terminator(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let pi = std::f32::consts::PI;
    if w >= h {
        let r = h * 0.5;
        let cy = h * 0.5;
        let mut out = arc_with_detail(r, cy, r, r, pi * 0.5, pi * 1.5, ppu);
        // Skip the second arc's first point: at `w == h` it is the same
        // top seam vertex the first arc just ended on, and the repeated
        // near-identical point crossed itself in the sweep.
        let mut right = arc_with_detail(w - r, cy, r, r, -pi * 0.5, pi * 0.5, ppu);
        if !right.is_empty() {
            right.remove(0);
        }
        out.extend(right);
        out
    } else {
        let r = w * 0.5;
        let cx = w * 0.5;
        let mut out = arc_with_detail(cx, r, r, r, 0.0, -pi, ppu);
        out.extend(arc_with_detail(cx, h - r, r, r, pi, 0.0, ppu));
        out
    }
}

fn flow_sequential_access(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // A circle whose lower right quadrant is squared off into the tape's tail.
    let cx = w * 0.5;
    let cy = h * 0.5;
    let r = (detail(w, h) * 0.5).max(0.01);
    let mut out = arc_with_detail(cx, cy, r, r, std::f32::consts::FRAC_PI_2, TAU, ppu);
    out.push((cx + r, cy + r));
    vec![out]
}

fn flow_magnetic_disk(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // A vertical cylinder, with the gap under the top ellipse that `can` has.
    can(w, h, &[], ppu)
}

fn flow_direct_access(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    stored_data_split(w, h, ppu)
}

fn stored_data_split(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // A horizontal cylinder (the drum turned on its side, as in `can`):
    // a long straight top and bottom, a curved half-ellipse end on the
    // left, and a full elliptical end face on the right. The silhouette
    // is split into the body and the face along the face's left arc, so
    // the two filled parts share that seam exactly, the body's outline
    // and the face's outline draw it once as the face line, and the
    // silhouette's right side is the face's right arc instead of a
    // straight edge with a floating rim crescent inside it.
    let d = detail(w, h);
    let cy = h * 0.5;
    let pi = std::f32::consts::PI;
    let cap = (d * 0.20).min(w * 0.25).min(h * 0.5).max(0.01);
    let face_cx = w - cap;
    // The face's left arc, from its top point to its bottom point; the
    // body walks it backwards, from the bottom point to the top point.
    let face_left = arc_with_detail(face_cx, cy, cap, h * 0.5, -pi * 0.5, -pi * 1.5, ppu);
    let face_right = arc_with_detail(face_cx, cy, cap, h * 0.5, pi * 0.5, -pi * 0.5, ppu);
    // Body: the left cap from the top point down round the left side,
    // the straight bottom, then the face's left arc back up to the top.
    let mut body = arc_with_detail(cap, cy, cap, h * 0.5, -pi * 0.5, -pi * 1.5, ppu);
    body.push((face_cx, h));
    let mut seam: Vec<Pt> = face_left.iter().rev().copied().collect();
    if !seam.is_empty() {
        seam.remove(0);
    }
    body.extend(seam);
    // Face: the same left arc from the top point down, then the right
    // arc back up, rejoining at the bottom point.
    let mut face = face_left;
    let mut right_arc = face_right;
    if !right_arc.is_empty() {
        right_arc.remove(0);
    }
    face.extend(right_arc);
    // Start the face at its leftmost point, clear of the body's top and
    // bottom edges, so the filler's nesting test never samples them.
    if let Some((leftmost, _)) = face.iter().enumerate().min_by(|a, b| {
        a.1.0
            .partial_cmp(&b.1.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        face.rotate_left(leftmost);
    }
    vec![body, face]
}

fn flow_display(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    let d = detail(w, h);
    let cap = (h * 0.5).min(w * 0.45).max(0.01);
    let point = (d * 0.15).max(0.01).min(w * 0.3);
    let right = (w - cap).max(point);
    let mut out = vec![(point, 0.0), (right, 0.0)];
    // Skip the arc's first point, the same top seam vertex just pushed.
    let mut cap_arc = arc_with_detail(
        right,
        h * 0.5,
        cap,
        h * 0.5,
        -std::f32::consts::PI * 0.5,
        std::f32::consts::PI * 0.5,
        ppu,
    );
    if !cap_arc.is_empty() {
        cap_arc.remove(0);
    }
    out.extend(cap_arc);
    out.push((point, h));
    out.push((0.0, h * 0.5));
    out
}

/// Fixed, uneven burst vertices as `(turns, radius)`. Angles only increase, so
/// the polygon is star-shaped and cannot self-intersect.
const BURST_1: [(f32, f32); 24] = [
    (0.000, 1.00),
    (0.045, 0.46),
    (0.090, 0.86),
    (0.130, 0.54),
    (0.170, 0.97),
    (0.220, 0.40),
    (0.270, 0.78),
    (0.305, 0.52),
    (0.340, 0.93),
    (0.390, 0.44),
    (0.440, 0.88),
    (0.485, 0.56),
    (0.530, 1.00),
    (0.570, 0.41),
    (0.610, 0.82),
    (0.655, 0.50),
    (0.700, 0.95),
    (0.745, 0.45),
    (0.790, 0.84),
    (0.830, 0.53),
    (0.870, 0.98),
    (0.910, 0.42),
    (0.950, 0.87),
    (0.985, 0.55),
];

const BURST_2: [(f32, f32); 28] = [
    (0.000, 0.98),
    (0.035, 0.45),
    (0.070, 0.84),
    (0.105, 0.53),
    (0.140, 0.95),
    (0.180, 0.41),
    (0.215, 0.79),
    (0.250, 0.55),
    (0.285, 1.00),
    (0.325, 0.43),
    (0.360, 0.86),
    (0.395, 0.50),
    (0.430, 0.92),
    (0.470, 0.46),
    (0.505, 0.81),
    (0.540, 0.54),
    (0.575, 0.97),
    (0.615, 0.42),
    (0.650, 0.83),
    (0.690, 0.51),
    (0.725, 0.99),
    (0.760, 0.44),
    (0.795, 0.85),
    (0.835, 0.56),
    (0.870, 0.94),
    (0.905, 0.40),
    (0.940, 0.80),
    (0.975, 0.52),
];

fn burst(w: f32, h: f32, table: &[(f32, f32)]) -> Vec<Pt> {
    let mut out = Vec::with_capacity(table.len());
    for &(turn, radius) in table {
        let angle = turn * TAU;
        out.push((
            w * 0.5 + angle.cos() * radius * w * 0.5,
            h * 0.5 + angle.sin() * radius * h * 0.5,
        ));
    }
    out
}

fn callout_line_thickness(w: f32, h: f32) -> f32 {
    // A leader reads as a drawn line, not a band: about 1.5% of the
    // frame's shorter side, and never under a pixel at ordinary frame
    // sizes, so a normal outline covers its fill instead of leaving a
    // hollow tube between two outline strokes. The pixel floor is
    // capped at a quarter of the smaller side so a hostile tiny frame
    // stays inside itself, and the cap keeps it a line in very large
    // frames.
    let d = detail(w, h);
    (d * 0.015).max((d * 0.25).min(1.0)).min(3.0)
}

fn segments_cross_properly(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let orient = |p: Pt, q: Pt, r: Pt| {
        (f64::from(q.0) - f64::from(p.0)) * (f64::from(r.1) - f64::from(p.1))
            - (f64::from(q.1) - f64::from(p.1)) * (f64::from(r.0) - f64::from(p.0))
    };
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    ((o1 > 1e-6 && o2 < -1e-6) || (o1 < -1e-6 && o2 > 1e-6))
        && ((o3 > 1e-6 && o4 < -1e-6) || (o3 < -1e-6 && o4 > 1e-6))
}

fn contour_crosses_itself(contour: &[Pt]) -> bool {
    let n = contour.len();
    if n < 4 {
        return false;
    }
    for i in 0..n {
        let Some(&a) = contour.get(i) else {
            continue;
        };
        let Some(&b) = contour.get((i + 1) % n) else {
            continue;
        };
        for j in (i + 2)..n {
            if i == 0 && j + 1 == n {
                continue;
            }
            let Some(&c) = contour.get(j) else {
                continue;
            };
            let Some(&d) = contour.get((j + 1) % n) else {
                continue;
            };
            if segments_cross_properly(a, b, c, d) {
                return true;
            }
        }
    }
    false
}

/// One rectangular band quad along a single straight segment.
fn line_segment_quad(a: Pt, b: Pt, half: f32) -> Vec<Pt> {
    match normalize(sub(b, a)) {
        Some(unit) => {
            let normal = (-unit.1, unit.0);
            let offset = mul(normal, half);
            vec![
                add(a, offset),
                add(b, offset),
                sub(b, offset),
                sub(a, offset),
            ]
        }
        None => vec![
            (a.0 - half, a.1 - half),
            (a.0 + half, a.1 - half),
            (a.0 + half, a.1 + half),
            (a.0 - half, a.1 + half),
        ],
    }
}

/// Bands for a line-callout leader: one clean miter-joined band for ordinary
/// bends, and one quad per segment when the polyline folds back on itself,
/// turns too sharply, or has a segment too short for a joined band. Coincident
/// points are dropped first, so equal adjustments still draw the segment from
/// the box to that shared point instead of vanishing.
fn line_callout_bands(raw: &[Pt], thickness: f32) -> Vec<Vec<Pt>> {
    if !finite(thickness) || thickness <= 0.0 {
        return Vec::new();
    }
    let half = thickness * 0.5;
    let mut points: Vec<Pt> = Vec::with_capacity(raw.len());
    for &point in raw {
        if finite(point.0)
            && finite(point.1)
            && points
                .last()
                .is_none_or(|last: &Pt| distance(*last, point) > 1e-6)
        {
            points.push(point);
        }
    }
    if points.len() < 2 {
        let Some(&start) = points.first().or_else(|| raw.first()) else {
            return Vec::new();
        };
        if !finite(start.0) || !finite(start.1) {
            return Vec::new();
        }
        let tip = (start.0, start.1 + thickness * 4.0);
        return vec![line_segment_quad(start, tip, half)];
    }
    let mut use_band = true;
    for pair in points.windows(2) {
        if let [a, b] = pair
            && distance(*a, *b) < thickness * 1.5
        {
            use_band = false;
        }
    }
    for triple in points.windows(3) {
        if let [a, b, c] = triple
            && let (Some(first_dir), Some(second_dir)) =
                (normalize(sub(*b, *a)), normalize(sub(*c, *b)))
            && dot(first_dir, second_dir) < -0.35
        {
            use_band = false;
        }
    }
    if use_band {
        let mut left: Vec<Pt> = Vec::with_capacity(points.len() * 2);
        let mut right: Vec<Pt> = Vec::with_capacity(points.len() * 2);
        let mut built = true;
        for (index, &point) in points.iter().enumerate() {
            if index == 0 || index + 1 == points.len() {
                let direction = if index == 0 {
                    points.get(1).and_then(|&next| normalize(sub(next, point)))
                } else {
                    points
                        .get(index - 1)
                        .and_then(|&previous| normalize(sub(point, previous)))
                };
                match direction {
                    Some(unit) => {
                        let offset = mul((-unit.1, unit.0), half);
                        left.push(add(point, offset));
                        right.push(sub(point, offset));
                    }
                    None => built = false,
                }
            } else {
                let before = points.get(index - 1).copied();
                let after = points.get(index + 1).copied();
                match (
                    before.and_then(|other| normalize(sub(point, other))),
                    after.and_then(|other| normalize(sub(other, point))),
                ) {
                    (Some(incoming), Some(outgoing)) => {
                        // Miter join: both offset lines meet at one point on
                        // each side. A bevel on the inside of a bend would
                        // overshoot and cross the neighbouring segment.
                        let denom = 1.0 + dot(incoming, outgoing);
                        if denom <= 0.2 {
                            built = false;
                        } else {
                            let in_normal = (-incoming.1, incoming.0);
                            let out_normal = (-outgoing.1, outgoing.0);
                            let miter = mul(add(in_normal, out_normal), half / denom);
                            left.push(add(point, miter));
                            right.push(sub(point, miter));
                        }
                    }
                    _ => built = false,
                }
            }
        }
        if built && left.len() >= 2 && right.len() == left.len() {
            right.reverse();
            left.extend(right);
            if !contour_crosses_itself(&left) {
                return vec![left];
            }
        }
    }
    let mut out: Vec<Vec<Pt>> = Vec::new();
    for pair in points.windows(2) {
        if let [a, b] = pair {
            out.push(line_segment_quad(*a, *b, half));
        }
    }
    if out.is_empty()
        && let Some(&start) = points.first()
    {
        let tip = (start.0, start.1 + thickness * 4.0);
        out.push(line_segment_quad(start, tip, half));
    }
    out
}

/// The side of the callout box a segment first enters, if it does.
///
/// The box is `(0, 0)..(w, bh)`. A segment that only touches the box at
/// its end (a bent leader's bend point on the bottom edge, say) does not
/// count as entering: only a positive-length stretch inside the box does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum BoxEdge {
    Top,
    Bottom,
    Left,
    Right,
}

fn box_entry(a: Pt, b: Pt, w: f32, bh: f32) -> Option<(f32, BoxEdge)> {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let slab = |from: f32, to: f32, delta: f32| -> Option<(f32, f32)> {
        if delta.abs() <= 1e-12 {
            if from < 0.0 || from > to {
                None
            } else {
                Some((f32::NEG_INFINITY, f32::INFINITY))
            }
        } else {
            let t0 = (0.0 - from) / delta;
            let t1 = (to - from) / delta;
            Some((t0.min(t1), t0.max(t1)))
        }
    };
    let (tx_enter, tx_exit) = slab(a.0, w, dx)?;
    let (ty_enter, ty_exit) = slab(a.1, bh, dy)?;
    let t_enter = tx_enter.max(ty_enter);
    let t_exit = tx_exit.min(ty_exit);
    // The stretch of this segment that lies inside the box.
    let inside_from = t_enter.max(0.0);
    let inside_to = t_exit.min(1.0);
    if inside_to - inside_from <= 1e-9 {
        return None;
    }
    let edge = if tx_enter > ty_enter {
        if dx > 0.0 {
            BoxEdge::Left
        } else {
            BoxEdge::Right
        }
    } else if dy > 0.0 {
        BoxEdge::Top
    } else {
        BoxEdge::Bottom
    };
    Some((inside_from, edge))
}

/// Stop a leader centreline where it first enters the callout box,
/// returning the shortened line and the entry side. Dragging a tail
/// inside the box must not run the leader through the box: with the
/// even-odd fill that would cut a hole in the bubble and draw a seam
/// across it. The leader simply stops at the box edge.
fn stop_at_box(raw: &[Pt], w: f32, bh: f32) -> (Vec<Pt>, Option<BoxEdge>) {
    let mut out: Vec<Pt> = Vec::with_capacity(raw.len());
    for pair in raw.windows(2) {
        let [a, b] = pair else {
            continue;
        };
        if out.is_empty() {
            out.push(*a);
        }
        if let Some((t, edge)) = box_entry(*a, *b, w, bh) {
            let point = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            if out
                .last()
                .is_none_or(|last: &Pt| distance(*last, point) > 1e-6)
            {
                out.push(point);
            }
            return (out, Some(edge));
        }
        if out
            .last()
            .is_none_or(|last: &Pt| distance(*last, *b) > 1e-6)
        {
            out.push(*b);
        }
    }
    if out.is_empty() {
        out.extend(raw.iter().copied());
    }
    (out, None)
}

/// Clip a leader band to the half-plane outside `edge` of the box, so
/// the band's end cap stops flush at the box edge instead of poking
/// into the box and crossing its outline.
fn clip_band_outside_edge(contour: &[Pt], edge: BoxEdge, w: f32, bh: f32) -> Vec<Pt> {
    let inside = |p: Pt| match edge {
        BoxEdge::Bottom => p.1 >= bh,
        BoxEdge::Top => p.1 <= 0.0,
        BoxEdge::Left => p.0 <= 0.0,
        BoxEdge::Right => p.0 >= w,
    };
    let crossing = |a: Pt, b: Pt| -> Pt {
        let t = match edge {
            BoxEdge::Bottom => (bh - a.1) / (b.1 - a.1),
            BoxEdge::Top => (0.0 - a.1) / (b.1 - a.1),
            BoxEdge::Left => (0.0 - a.0) / (b.0 - a.0),
            BoxEdge::Right => (w - a.0) / (b.0 - a.0),
        };
        if finite(t) {
            (
                a.0 + (b.0 - a.0) * t.clamp(0.0, 1.0),
                a.1 + (b.1 - a.1) * t.clamp(0.0, 1.0),
            )
        } else {
            b
        }
    };
    let mut out: Vec<Pt> = Vec::with_capacity(contour.len() + 2);
    let n = contour.len();
    for i in 0..n {
        let Some(&cur) = contour.get(i) else {
            continue;
        };
        let prev = contour.get((i + n - 1) % n).copied().unwrap_or(cur);
        let cur_in = inside(cur);
        let prev_in = inside(prev);
        if cur_in && !prev_in {
            out.push(crossing(prev, cur));
            out.push(cur);
        } else if cur_in {
            out.push(cur);
        } else if prev_in {
            out.push(crossing(prev, cur));
        }
    }
    out
}

fn callout_body(w: f32, h: f32, kind: ShapeKind, adjust: &[f32], ppu: f32) -> Vec<Vec<Pt>> {
    let tip = (value(adjust, 0, 0.14) * w, value(adjust, 1, 1.0) * h);
    match kind {
        ShapeKind::CalloutRectangle => callout_wedge(w, h, &rect_at(0.0, 0.0, w, h * 0.72), tip),
        ShapeKind::CalloutRounded => callout_wedge(
            w,
            h,
            &rounded_polygon_with_detail(&rect_at(0.0, 0.0, w, h * 0.72), detail(w, h) * 0.12, ppu),
            tip,
        ),
        ShapeKind::CalloutOval => callout_wedge(
            w,
            h,
            &ellipse(w * 0.5, h * 0.36, w * 0.5, h * 0.36, ppu),
            tip,
        ),
        ShapeKind::CalloutCloud => {
            let d = detail(w, h);
            // Trailing circles sit fully inside the frame, so the bottom one is
            // never cut off (#61, the callout twin of #60).
            let circle = |cx: f32, cy: f32, r: f32| ellipse(cx, cy.min(h - r), r, r, ppu);
            vec![
                cloud_body(w, h * 0.74, ppu),
                circle(w * 0.34, h * 0.85, d * 0.07),
                circle(w * 0.21, h * 0.93, d * 0.05),
                circle(w * 0.11, h * 0.99, d * 0.035),
            ]
        }
        ShapeKind::CalloutLine | ShapeKind::CalloutLineBent | ShapeKind::CalloutLineDoubleBent => {
            let t = callout_line_thickness(w, h);
            let bh = h * 0.7;
            let mut contours = vec![rect_at(0.0, 0.0, w, bh)];
            let (tail, entry) = stop_at_box(&line_callout_tail(w, h, kind, adjust), w, bh);
            let mut bands = line_callout_bands(&tail, t);
            if let Some(edge) = entry {
                bands = bands
                    .into_iter()
                    .map(|band| clip_band_outside_edge(&band, edge, w, bh))
                    .collect();
            }
            contours.extend(bands);
            contours
        }
        _ => Vec::new(),
    }
}

fn action_base(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    rounded_polygon_with_detail(&rectangle_points(w, h), detail(w, h) * 0.18, ppu)
}

fn glyph_box(w: f32, h: f32) -> (f32, f32, f32) {
    let s = detail(w, h) * 0.62;
    (w * 0.5 - s * 0.5, h * 0.5 - s * 0.5, s)
}

fn glyph_point(w: f32, h: f32, x: f32, y: f32) -> Pt {
    let (x0, y0, s) = glyph_box(w, h);
    (x0 + x * s, y0 + y * s)
}

fn glyph_rect(w: f32, h: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Pt> {
    let a = glyph_point(w, h, x0, y0);
    let b = glyph_point(w, h, x1, y1);
    rect_at(a.0, a.1, b.0, b.1)
}

fn glyph_polygon(w: f32, h: f32, points: &[(f32, f32)]) -> Vec<Pt> {
    map_points(points, |(x, y)| glyph_point(w, h, x, y))
}

fn glyph_band(w: f32, h: f32, points: &[(f32, f32)], thickness: f32) -> Vec<Pt> {
    let mapped = glyph_polygon(w, h, points);
    let (_, _, s) = glyph_box(w, h);
    stroke_polyline(&mapped, s * thickness)
}

fn question_holes(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    vec![
        glyph_band(
            w,
            h,
            &[
                (0.3, 0.32),
                (0.34, 0.16),
                (0.5, 0.08),
                (0.66, 0.16),
                (0.7, 0.32),
                (0.64, 0.44),
                (0.5, 0.52),
                (0.5, 0.58),
            ],
            0.15,
        ),
        glyph_circle(w, h, 0.5, 0.86, 0.07, ppu),
    ]
}

fn glyph_circle(w: f32, h: f32, x: f32, y: f32, r: f32, ppu: f32) -> Vec<Pt> {
    let (_, _, s) = glyph_box(w, h);
    let c = glyph_point(w, h, x, y);
    ellipse(c.0, c.1, s * r, s * r, ppu)
}

fn info_holes(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    vec![
        glyph_circle(w, h, 0.5, 0.18, 0.07, ppu),
        glyph_rect(w, h, 0.44, 0.34, 0.56, 0.86),
    ]
}

fn action_holes(w: f32, h: f32, kind: ShapeKind, ppu: f32) -> Vec<Vec<Pt>> {
    match kind {
        ShapeKind::ActionBlank => Vec::new(),
        ShapeKind::ActionHome => vec![glyph_polygon(
            w,
            h,
            &[
                (0.5, 0.05),
                (0.95, 0.44),
                (0.82, 0.44),
                (0.82, 0.95),
                (0.58, 0.95),
                (0.58, 0.66),
                (0.42, 0.66),
                (0.42, 0.95),
                (0.18, 0.95),
                (0.18, 0.44),
                (0.05, 0.44),
            ],
        )],
        ShapeKind::ActionHelp => question_holes(w, h, ppu),
        ShapeKind::ActionInformation => info_holes(w, h, ppu),
        ShapeKind::ActionBack => vec![glyph_polygon(
            w,
            h,
            &[
                (0.18, 0.5),
                (0.46, 0.18),
                (0.46, 0.38),
                (0.86, 0.38),
                (0.86, 0.62),
                (0.46, 0.62),
                (0.46, 0.82),
            ],
        )],
        ShapeKind::ActionForward => vec![glyph_polygon(
            w,
            h,
            &[
                (0.82, 0.5),
                (0.54, 0.18),
                (0.54, 0.38),
                (0.14, 0.38),
                (0.14, 0.62),
                (0.54, 0.62),
                (0.54, 0.82),
            ],
        )],
        ShapeKind::ActionBeginning => vec![
            glyph_rect(w, h, 0.14, 0.2, 0.24, 0.8),
            glyph_polygon(w, h, &[(0.3, 0.5), (0.84, 0.2), (0.84, 0.8)]),
        ],
        ShapeKind::ActionEnd => vec![
            glyph_polygon(w, h, &[(0.16, 0.2), (0.7, 0.5), (0.16, 0.8)]),
            glyph_rect(w, h, 0.76, 0.2, 0.86, 0.8),
        ],
        ShapeKind::ActionReturn => {
            let start = glyph_point(w, h, 0.82, 0.8);
            let control = glyph_point(w, h, 0.82, 0.18);
            let end = glyph_point(w, h, 0.3, 0.28);
            let centerline = bezier2(start, control, end, 20, ppu);
            let (_, _, s) = glyph_box(w, h);
            vec![tapered_arrow(&centerline, s * 0.16, s * 0.22, s * 0.22)]
        }
        ShapeKind::ActionDocument => vec![glyph_polygon(
            w,
            h,
            &[
                (0.15, 0.1),
                (0.68, 0.1),
                (0.85, 0.27),
                (0.85, 0.9),
                (0.15, 0.9),
            ],
        )],
        ShapeKind::ActionSound => {
            // The speaker is kept narrow and the two wave arcs are spaced
            // well clear of it and of each other, so they stay separate
            // marks even in narrow frames with thick outlines.
            let (_, _, s) = glyph_box(w, h);
            let mut holes = vec![glyph_polygon(
                w,
                h,
                &[
                    (0.08, 0.40),
                    (0.22, 0.40),
                    (0.32, 0.24),
                    (0.32, 0.76),
                    (0.22, 0.60),
                    (0.08, 0.60),
                ],
            )];
            let c = glyph_point(w, h, 0.32, 0.5);
            holes.push(arc_band(
                c.0,
                c.1,
                s * 0.24,
                s * 0.27,
                -TAU * 0.16,
                TAU * 0.16,
                s * 0.038,
                ppu,
            ));
            holes.push(arc_band(
                c.0,
                c.1,
                s * 0.42,
                s * 0.40,
                -TAU * 0.16,
                TAU * 0.16,
                s * 0.038,
                ppu,
            ));
            holes
        }
        ShapeKind::ActionMovie => {
            // A taller film strip with larger, well-spaced sprocket holes
            // that stay visible under a thick outline.
            let mut holes = vec![glyph_rect(w, h, 0.10, 0.24, 0.90, 0.76)];
            for i in 0..3 {
                let x = 0.14 + i as f32 * 0.27;
                holes.push(glyph_rect(w, h, x, 0.30, x + 0.18, 0.47));
                holes.push(glyph_rect(w, h, x, 0.53, x + 0.18, 0.70));
            }
            holes
        }
        _ => Vec::new(),
    }
}

fn action_button(w: f32, h: f32, kind: ShapeKind, ppu: f32) -> Vec<Vec<Pt>> {
    let mut contours = vec![action_base(w, h, ppu)];
    contours.extend(action_holes(w, h, kind, ppu));
    contours
}

fn check_hole(w: f32, h: f32) -> Vec<Pt> {
    let d = detail(w, h);
    stroke_polyline(
        &[
            (w * 0.26, h * 0.52),
            (w * 0.43, h * 0.7),
            (w * 0.74, h * 0.32),
        ],
        (d * 0.11).max(0.01),
    )
}

fn cross_hole(w: f32, h: f32) -> Vec<Pt> {
    let d = detail(w, h);
    plus_polygon(
        w * 0.5,
        h * 0.5,
        d * 0.28,
        (d * 0.055).max(0.01),
        TAU * 0.125,
    )
}

fn question_mark_hole(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    vec![
        stroke_polyline(
            &[
                (w * 0.34, h * 0.36),
                (w * 0.38, h * 0.22),
                (w * 0.5, h * 0.16),
                (w * 0.62, h * 0.22),
                (w * 0.66, h * 0.36),
                (w * 0.6, h * 0.48),
                (w * 0.5, h * 0.56),
                (w * 0.5, h * 0.66),
            ],
            (d * 0.11).max(0.01),
        ),
        ellipse(w * 0.5, h * 0.86, d * 0.06, d * 0.06, ppu),
    ]
}

fn info_holes_frame(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    vec![
        ellipse(w * 0.5, h * 0.2, d * 0.06, d * 0.06, ppu),
        rect_at(w * 0.44, h * 0.34, w * 0.56, h * 0.84),
    ]
}

fn warning_triangle(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    let top = (d * 0.10).max(0.01);
    let bottom = (d * 0.14).max(top);
    let cx = w * 0.5;
    let y0 = h * 0.32;
    let y1 = h * 0.68;
    vec![
        vec![(cx, 0.0), (w, h), (0.0, h)],
        vec![
            (cx - top * 0.5, y0),
            (cx + top * 0.5, y0),
            (cx + bottom * 0.5, y1),
            (cx - bottom * 0.5, y1),
        ],
        ellipse(cx, h * 0.84, d * 0.07, d * 0.07, ppu),
    ]
}

fn lightbulb(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // The whole assembly (bulb, neck and the two screw bars below it) is
    // sized from the smaller frame side and centred vertically, so in a
    // tall frame the bulb sits in the middle instead of the top half.
    // Bar heights follow the bulb radius: from the bulb's top to the
    // second bar's underside spans 2.88 radii.
    let cx = w * 0.5;
    let r = (w.min(h) * 0.34).max(0.01);
    let lo = r.min(h * 0.5);
    let hi = (h - r * 1.88).max(lo);
    let cy = (h * 0.5 - r * 0.44).clamp(lo, hi);
    let neck_half = r * 0.48;
    let neck_y = cy + r * 1.2;
    let mut bulb = arc_with_detail(
        cx,
        cy,
        r,
        r,
        std::f32::consts::PI * 0.8,
        std::f32::consts::PI * 2.2,
        ppu,
    );
    bulb.push((cx + neck_half, neck_y));
    bulb.push((cx - neck_half, neck_y));
    let bar_h = (r * 0.24).max(0.01);
    let gap = (r * 0.10).max(0.01);
    let y1 = neck_y + gap;
    let y2 = y1 + bar_h + gap;
    vec![
        bulb,
        rect_at(cx - neck_half, y1, cx + neck_half, (y1 + bar_h).min(h)),
        rect_at(
            cx - neck_half * 0.75,
            y2.min(h - 0.01),
            cx + neck_half * 0.75,
            (y2 + bar_h).min(h),
        ),
    ]
}

fn target(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let ratios = [1.0, 0.78, 0.56, 0.34, 0.14];
    let cx = w * 0.5;
    let cy = h * 0.5;
    ratios
        .iter()
        .map(|r| ellipse(cx, cy, w * 0.5 * r, h * 0.5 * r, ppu))
        .collect()
}

fn trophy(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // Cup, stem and base are one silhouette. Each handle is a solid ear
    // meeting the cup's side at two points, with an open loop cut
    // through it as a hole.
    let d = detail(w, h);
    let pi = std::f32::consts::PI;
    let handle_r = (d * 0.16).min(w * 0.17).max(0.01);
    let handle_ry = (h * 0.12).max(0.01);
    let handle_cy = h * 0.25;
    let attach = pi * (50.0 / 180.0);
    let attach_dx = handle_r * attach.cos();
    let attach_dy = handle_ry * attach.sin();
    let left_cx = w * 0.20;
    let left_top = (left_cx + attach_dx, handle_cy - attach_dy);
    let left_bot = (left_cx + attach_dx, handle_cy + attach_dy);
    let right_top = (w - left_top.0, left_top.1);
    let right_bot = (w - left_bot.0, left_bot.1);
    // The cup edge between each pair of handle attach points is pushed
    // slightly into the cup, so each ear meets the cup only at its two
    // end points and the loop's opening stays open between them.
    let indent = (handle_r * 0.28).max(0.01);
    let left_mid = (left_top.0 + indent, handle_cy);
    let right_mid = (right_top.0 - indent, handle_cy);
    let body_points = vec![
        (w * 0.18, h * 0.08),
        (w * 0.82, h * 0.08),
        right_top,
        right_mid,
        right_bot,
        (w * 0.68, h * 0.48),
        (w * 0.60, h * 0.54),
        (w * 0.58, h * 0.58),
        (w * 0.58, h * 0.68),
        (w * 0.68, h * 0.74),
        (w * 0.68, h * 0.88),
        (w * 0.32, h * 0.88),
        (w * 0.32, h * 0.74),
        (w * 0.42, h * 0.68),
        (w * 0.42, h * 0.58),
        (w * 0.40, h * 0.54),
        (w * 0.32, h * 0.48),
        left_bot,
        left_mid,
        left_top,
    ];
    // Round only the rim and base corners; the handle attach points stay
    // exact so each ear meets the cup cleanly at its two ends.
    let body = rounded_polygon_masked(
        &body_points,
        &[0, 1, 9, 10, 11, 12],
        (d * 0.025).max(0.01),
        ppu,
    );
    let ear = |cx: f32, mirror: bool| -> Vec<Vec<Pt>> {
        let t = (d * 0.05).max(0.01).min(handle_r * 0.45);
        let inner_rx = (handle_r - t).max(handle_r * 0.3);
        let inner_ry = (handle_ry - t * 0.7).max(handle_ry * 0.3);
        let mut outer = arc_with_detail(
            cx,
            handle_cy,
            handle_r,
            handle_ry,
            -attach,
            attach - TAU,
            ppu,
        );
        let mut hole = arc_with_detail(
            cx,
            handle_cy,
            inner_rx,
            inner_ry,
            -attach,
            attach - TAU,
            ppu,
        );
        // Start each at its outermost point, clear of the cup edge, so
        // the filler's nesting test never samples a point on the cup.
        let outer_mid = outer.len() / 2;
        outer.rotate_left(outer_mid);
        let hole_mid = hole.len() / 2;
        hole.rotate_left(hole_mid);
        if mirror {
            vec![
                map_points(&outer, |(x, y)| (w - x, y)),
                map_points(&hole, |(x, y)| (w - x, y)),
            ]
        } else {
            vec![outer, hole]
        }
    };
    let mut contours = vec![body];
    contours.extend(ear(left_cx, false));
    contours.extend(ear(left_cx, true));
    contours
}

fn medal(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // Each ribbon strap runs from the top of the frame down to the
    // disc's rim, so the straps meet the medal with no visible gap.
    let d = detail(w, h);
    let cx = w * 0.5;
    let cy = h * 0.58;
    let r = (d * 0.30).max(0.01).min(w * 0.45).min(h * 0.45);
    let deg = std::f32::consts::PI / 180.0;
    // The strap feet follow an arc a hair outside the disc's own circle,
    // so the two outlines meet cleanly without their chords crossing.
    let foot_r = r * 1.03;
    let mut left_strap = vec![(w * 0.30, 0.0), (w * 0.42, 0.0)];
    left_strap.extend(arc_with_detail(
        cx,
        cy,
        foot_r,
        foot_r,
        -95.0 * deg,
        -140.0 * deg,
        ppu,
    ));
    let mut right_strap = vec![(w * 0.58, 0.0), (w * 0.70, 0.0)];
    right_strap.extend(arc_with_detail(
        cx,
        cy,
        foot_r,
        foot_r,
        -40.0 * deg,
        -85.0 * deg,
        ppu,
    ));
    // The star cut-out is shrunk and lifted above the disc centre,
    // leaving the disc's lower half as a clear band for text (see the
    // `Medal` arm of `shape_text_rect`).
    let star = star_in_circle(5, 0.40, cx, cy - r * 0.30, r * 0.38, r * 0.38);
    vec![left_strap, right_strap, ellipse(cx, cy, r, r, ppu), star]
}

fn flag(w: f32, h: f32) -> Vec<Vec<Pt>> {
    vec![
        rect_at(w * 0.12, 0.0, w * 0.2, h),
        vec![
            (w * 0.2, h * 0.05),
            (w * 0.92, h * 0.12),
            (w * 0.76, h * 0.32),
            (w * 0.92, h * 0.52),
            (w * 0.2, h * 0.52),
        ],
    ]
}

fn location_pin(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let cx = w * 0.5;
    let cy = h * 0.38;
    let rx = w * 0.4;
    let ry = h * 0.38;
    let mut outline = arc_with_detail(cx, cy, rx, ry, std::f32::consts::PI * 0.8, TAU * 1.2, ppu);
    outline.push((w * 0.5, h));
    let hole_r = (detail(w, h) * 0.15).max(0.01);
    vec![outline, ellipse(cx, cy, hole_r, hole_r, ppu)]
}

fn clock(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    vec![
        ellipse_in_frame(w, h, ppu),
        stroke_polyline(
            &[(w * 0.5, h * 0.22), (w * 0.5, h * 0.5), (w * 0.72, h * 0.5)],
            (d * 0.09).max(0.01),
        ),
    ]
}

fn lock(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // Sized from the smaller frame side and centred, so the shackle keeps
    // its arch at any aspect ratio. The shackle's diameter line is the
    // body's top edge: the band ends exactly there and never crosses
    // into the body. The keyhole is one contour: a round top flowing
    // into a flaring slot.
    let d = detail(w, h);
    let cx = w * 0.5;
    let body_w = d * 0.64;
    let body_h = d * 0.52;
    let shackle_ry = d * 0.24;
    let body_top = (h - shackle_ry - body_h) * 0.5 + shackle_ry;
    let body = rounded_polygon_with_detail(
        &rect_at(
            cx - body_w * 0.5,
            body_top,
            cx + body_w * 0.5,
            body_top + body_h,
        ),
        (d * 0.08).max(0.01),
        ppu,
    );
    let mut shackle = arc_band(
        cx,
        body_top,
        (d * 0.24).min(body_w * 0.45),
        shackle_ry,
        std::f32::consts::PI,
        TAU,
        (d * 0.07).max(0.01),
        ppu,
    );
    // Start the shackle at its topmost point, clear of the body's top
    // edge, so the filler's nesting test never samples that edge.
    if let Some((top, _)) = shackle.iter().enumerate().min_by(|a, b| {
        a.1.1
            .partial_cmp(&b.1.1)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        shackle.rotate_left(top);
    }
    // The keyhole sits in the upper part of the body, so the body
    // below its slot is a clear band for text (see the `Lock` arm of
    // `shape_text_rect`).
    let key_cy = body_top + body_h * 0.30;
    let key_r = (d * 0.05).max(0.01);
    let mut keyhole = arc_with_detail(cx, key_cy, key_r, key_r, std::f32::consts::PI, TAU, ppu);
    keyhole.push((cx + key_r * 0.8, body_top + body_h * 0.52));
    keyhole.push((cx - key_r * 0.8, body_top + body_h * 0.52));
    vec![shackle, body, keyhole]
}

fn key(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let mut contours = vec![
        ellipse_from_top(w * 0.28, h * 0.5, w * 0.2, h * 0.2, ppu),
        ellipse_from_top(w * 0.28, h * 0.5, w * 0.1, h * 0.1, ppu),
        vec![
            (w * 0.96, h * 0.44),
            (w * 0.96, h * 0.56),
            (w * 0.42, h * 0.56),
            (w * 0.42, h * 0.44),
        ],
    ];
    contours.push(vec![
        (w * 0.78, h * 0.72),
        (w * 0.86, h * 0.72),
        (w * 0.86, h * 0.56),
        (w * 0.78, h * 0.56),
    ]);
    contours.push(vec![
        (w * 0.88, h * 0.7),
        (w * 0.96, h * 0.7),
        (w * 0.96, h * 0.56),
        (w * 0.88, h * 0.56),
    ]);
    contours
}

fn shield(w: f32, h: f32) -> Vec<Pt> {
    vec![
        (w * 0.5, 0.0),
        (w * 0.92, h * 0.14),
        (w * 0.86, h * 0.6),
        (w * 0.5, h),
        (w * 0.14, h * 0.6),
        (w * 0.08, h * 0.14),
    ]
}

fn book(w: f32, h: f32) -> Vec<Vec<Pt>> {
    vec![
        vec![
            (w * 0.06, h * 0.18),
            (w * 0.48, h * 0.12),
            (w * 0.48, h * 0.84),
            (w * 0.06, h * 0.92),
        ],
        vec![
            (w * 0.52, h * 0.12),
            (w * 0.94, h * 0.18),
            (w * 0.94, h * 0.92),
            (w * 0.52, h * 0.84),
        ],
    ]
}

fn graduation_cap(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // The mortarboard, the head band under it (its top edge traced along
    // the board's lower V so the two share an edge instead of
    // overlapping), and one tassel contour: a cord starting just outside
    // the board's right corner, hanging straight down to a round bobble.
    let d = detail(w, h);
    let pi = std::f32::consts::PI;
    let tassel_half = (d * 0.016).max(0.01);
    let bobble_r = (d * 0.045).max(0.01);
    // The cord's right side aligns with the board's right corner, and
    // its top edge runs along the board's lower-right edge from that
    // corner, so the tassel hangs from the corner without crossing it.
    let bobble_cx = w * 0.97 - tassel_half;
    let bobble_cy = h * 0.75;
    let left_top_y = h * 0.34 + h * 0.24 * ((w * 0.97 - (bobble_cx - tassel_half)) / (w * 0.47));
    let mut tassel = vec![
        (bobble_cx - tassel_half, left_top_y),
        (bobble_cx - tassel_half, bobble_cy),
        (bobble_cx - bobble_r, bobble_cy),
    ];
    tassel.extend(
        arc_with_detail(bobble_cx, bobble_cy, bobble_r, bobble_r, pi, 0.0, ppu)
            .into_iter()
            .skip(1),
    );
    tassel.push((bobble_cx + tassel_half, bobble_cy));
    tassel.push((bobble_cx + tassel_half, h * 0.34));
    // Start the tassel at the bobble's leftmost point, clear of the
    // board edge its top runs along.
    if let Some((leftmost, _)) = tassel.iter().enumerate().min_by(|a, b| {
        a.1.0
            .partial_cmp(&b.1.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        tassel.rotate_left(leftmost);
    }
    vec![
        vec![
            (w * 0.5, h * 0.1),
            (w * 0.97, h * 0.34),
            (w * 0.5, h * 0.58),
            (w * 0.03, h * 0.34),
        ],
        vec![
            (w * 0.34, h * 0.78),
            (w * 0.32, h * 0.488),
            (w * 0.5, h * 0.58),
            (w * 0.68, h * 0.488),
            (w * 0.66, h * 0.78),
        ],
        tassel,
    ]
}

fn person_body(w: f32, h: f32, ppu: f32) -> Vec<Pt> {
    rounded_polygon_with_detail(
        &[
            (w * 0.18, h),
            (w * 0.24, h * 0.62),
            (w * 0.4, h * 0.5),
            (w * 0.6, h * 0.5),
            (w * 0.76, h * 0.62),
            (w * 0.82, h),
        ],
        detail(w, h) * 0.1,
        ppu,
    )
}

fn person_parts(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    vec![
        ellipse(w * 0.5, h * 0.2, w * 0.2, h * 0.2, ppu),
        person_body(w, h, ppu),
    ]
}

fn person(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    person_parts(w, h, ppu)
}

fn people(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let half = w * 0.5;
    let left_h = h * 0.92;
    let left_offset = h * 0.08;
    let left_head_r = (half.min(left_h) * 0.2).max(0.01);
    let right_head_r = (half.min(h) * 0.2).max(0.01);
    vec![
        ellipse(
            half * 0.5,
            left_offset + left_h * 0.2,
            left_head_r,
            left_head_r,
            ppu,
        ),
        translate(&person_body(half, left_h, ppu), 0.0, left_offset),
        ellipse(half * 1.5, h * 0.2, right_head_r, right_head_r, ppu),
        translate(&person_body(half, h, ppu), half, 0.0),
    ]
}

fn thumbs_up(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    // One simple hand silhouette, sized from the smaller frame side and
    // centred so it keeps its proportions in a wide or tall frame
    // instead of stretching into a lump: a thumb raised straight up
    // from the left side of the fist, the curled fingers as two shallow
    // knuckle shelves along the fist's top, and a plain cuff stepped out
    // at the lower left where the wrist comes in.
    let d = detail(w, h);
    let ox = (w - d) * 0.5;
    let oy = (h - d) * 0.5;
    let unit = [
        (0.32, 0.22),
        (0.35, 0.08),
        (0.42, 0.03),
        (0.52, 0.04),
        (0.57, 0.12),
        (0.57, 0.30),
        (0.65, 0.27),
        (0.73, 0.32),
        (0.81, 0.28),
        (0.89, 0.35),
        (0.94, 0.50),
        (0.94, 0.78),
        (0.90, 0.90),
        (0.44, 0.90),
        (0.44, 0.97),
        (0.14, 0.97),
        (0.09, 0.90),
        (0.09, 0.74),
        (0.13, 0.68),
        (0.30, 0.68),
        (0.29, 0.50),
        (0.30, 0.44),
    ];
    let points: Vec<Pt> = unit
        .iter()
        .map(|&(x, y)| (ox + d * x, oy + d * y))
        .collect();
    vec![rounded_polygon_with_detail(
        &points,
        (d * 0.045).max(0.01),
        ppu,
    )]
}

fn speech_bubble(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let body = rounded_polygon_with_detail(
        &rect_at(w * 0.04, h * 0.06, w * 0.96, h * 0.7),
        detail(w, h) * 0.12,
        ppu,
    );
    vec![splice_wedge(
        &body,
        (w * 0.5, h * 0.38),
        (w * 0.2, h * 0.94),
        detail(w, h) * 0.08,
    )]
}

fn thought_bubble(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    // Trailing circles sit fully inside the frame, so clamping never flattens
    // their bottoms (#60).
    let circle = |cx: f32, cy: f32, r: f32| ellipse(cx, cy.min(h - r), r, r, ppu);
    vec![
        cloud_body(w, h * 0.74, ppu),
        circle(w * 0.34, h * 0.85, d * 0.07),
        circle(w * 0.21, h * 0.92, d * 0.05),
        circle(w * 0.11, h * 0.97, d * 0.035),
    ]
}

fn play_circle(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    vec![
        ellipse_in_frame(w, h, ppu),
        vec![
            (w * 0.38, h * 0.28),
            (w * 0.38, h * 0.72),
            (w * 0.72, h * 0.5),
        ],
    ]
}

fn pause_circle(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    vec![
        ellipse_in_frame(w, h, ppu),
        rect_at(w * 0.34, h * 0.28, w * 0.44, h * 0.72),
        rect_at(w * 0.56, h * 0.28, w * 0.66, h * 0.72),
    ]
}

fn gear(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let teeth = 8usize;
    let step = TAU / teeth as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let rx = w * 0.48;
    let ry = h * 0.48;
    let mut points = Vec::with_capacity(teeth * 4);
    for i in 0..teeth {
        let a = -TAU * 0.25 + i as f32 * step;
        for (offset, radius) in [(0.1, 0.72), (0.25, 1.0), (0.75, 1.0), (0.9, 0.72)] {
            let angle = a + step * offset;
            points.push((
                cx + angle.cos() * rx * radius,
                cy + angle.sin() * ry * radius,
            ));
        }
    }
    vec![points, ellipse(cx, cy, w * 0.22, h * 0.22, ppu)]
}

fn magnifier(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    let d = detail(w, h);
    vec![
        ellipse(w * 0.42, h * 0.4, w * 0.3, h * 0.3, ppu),
        ellipse(w * 0.42, h * 0.4, w * 0.2, h * 0.2, ppu),
        stroke_polyline(
            &[(w * 0.92, h * 0.92), (w * 0.64, h * 0.62)],
            (d * 0.09).max(0.01),
        ),
    ]
}

fn star_badge(w: f32, h: f32, ppu: f32) -> Vec<Vec<Pt>> {
    vec![
        ellipse_in_frame(w, h, ppu),
        ellipse(w * 0.5, h * 0.5, w * 0.4, h * 0.4, ppu),
        star_in_circle(5, 0.45, w * 0.5, h * 0.5, w * 0.28, h * 0.28),
    ]
}

/// The frame text occupies inside a shape, in frame units: `(x, y, w, h)`.
///
/// The default is the frame inset by 6 slide px. Kinds whose usable area is
/// smaller or off-centre override it so text sits on the visible body: inside
/// an ellipse's inscribed rectangle, a diamond's middle, a callout's bubble,
/// a block arrow's shaft, and so on. The result always lies inside the frame;
/// `Lines` kinds return an empty rect because they take no text.
#[must_use]
pub fn shape_text_rect(kind: ShapeKind, w: f32, h: f32, adjust: &[f32]) -> (f32, f32, f32, f32) {
    if !finite(w) || !finite(h) || w <= 0.0 || h <= 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    if !coursecraft_course::shape_allows_text(kind) {
        return (0.0, 0.0, 0.0, 0.0);
    }
    // Adjustment values move some shapes' usable area (a pie's wedge
    // angle, a rounded rectangle's corner radius), so the text rect
    // follows them; kinds that do not use an adjustment simply ignore it.
    let adj = effective_adjust(kind, adjust);
    let inset = 6.0_f32.min(w * 0.25).min(h * 0.25);
    let (mut x, mut y, mut rw, mut rh) = (inset, inset, w - inset * 2.0, h - inset * 2.0);
    let mut set = |fx: f32, fy: f32, fw: f32, fh: f32| {
        x = w * fx;
        y = h * fy;
        rw = w * fw;
        rh = h * fh;
    };
    match kind {
        // The largest axis-aligned rectangle inside an ellipse.
        ShapeKind::Ellipse
        | ShapeKind::FlowConnector
        | ShapeKind::CheckCircle
        | ShapeKind::CrossCircle
        | ShapeKind::InfoCircle
        | ShapeKind::QuestionCircle
        | ShapeKind::PlayCircle
        | ShapeKind::PauseCircle => {
            let side = std::f32::consts::FRAC_1_SQRT_2;
            let margin = (1.0 - side) * 0.5;
            set(margin, margin, side, side);
        }
        ShapeKind::Diamond | ShapeKind::FlowDecision => set(0.25, 0.25, 0.5, 0.5),
        ShapeKind::Triangle | ShapeKind::FlowExtract => set(0.18, 0.42, 0.64, 0.52),
        // In the lower-left body, below the hypotenuse. Sized from the
        // smaller frame side so the top-right corner stays below the
        // hypotenuse at wide as well as tall aspect ratios.
        ShapeKind::RightTriangle => {
            let d = w.min(h);
            x = w * 0.03;
            y = h - d * 0.48;
            rw = d * 0.44;
            rh = d * 0.44;
        }
        // Inside the cube's left-hand face, clear of its slanted top and
        // bottom edges.
        ShapeKind::Cube => set(0.07, 0.50, 0.30, 0.26),
        // Shapes too thin to hold words inside their band (the arc, the
        // curved and bent arrows, the lightning bolt): centre the text
        // on the whole frame, as PowerPoint does, rather than squeezing
        // it into a slit that wraps one letter per line and spills out
        // of the frame.
        ShapeKind::Arc
        | ShapeKind::LightningBolt
        | ShapeKind::ArrowBent
        | ShapeKind::ArrowUTurn
        | ShapeKind::ArrowCircular
        | ShapeKind::ArrowCurvedRight
        | ShapeKind::ArrowCurvedLeft
        | ShapeKind::ArrowCurvedUp
        | ShapeKind::ArrowCurvedDown => set(0.03, 0.04, 0.94, 0.92),
        // On the top bar only, sized to that bar (see `half_frame` and
        // `corner_shape` for the bar thicknesses): a little inset from
        // the bar's edges, clear of the half frame's slanted right end,
        // and wide along the bar so words sit on one line. The height
        // floor below is waived for these two kinds (see the floor).
        ShapeKind::HalfFrame => {
            let d = w.min(h);
            let bar = (d * 0.18).min(w * 0.45).min(h * 0.45);
            let slant = (bar * 0.8).min(w * 0.4).min(h * 0.4);
            x = w * 0.06;
            y = bar * 0.18;
            rw = (w - slant - w * 0.12).max(w * 0.40).min(w - x);
            rh = bar * 0.64;
        }
        ShapeKind::Corner => {
            let arm = w.min(h) * 0.3;
            x = w * 0.06;
            y = arm * 0.18;
            rw = w * 0.88;
            rh = arm * 0.64;
        }
        // The hexagon's corners are cut away; keep text in its middle band.
        ShapeKind::Hexagon => set(0.22, 0.22, 0.56, 0.56),
        ShapeKind::FlowMerge => set(0.2, 0.1, 0.6, 0.5),
        ShapeKind::CalloutRectangle | ShapeKind::CalloutRounded => {
            set(0.08, 0.06, 0.84, 0.6);
        }
        // Inside the cloud body (the top 74% of the frame), clear of the
        // concave lobes at its edges and well above the trailing circles.
        ShapeKind::CalloutCloud | ShapeKind::ThoughtBubble => set(0.26, 0.18, 0.48, 0.28),
        // Inside the rounded bubble body, above its tail.
        ShapeKind::SpeechBubble => set(0.20, 0.18, 0.60, 0.36),
        // The oval bubble is only 72% of the frame tall; use its inscribed
        // rectangle so the text stays inside the ellipse.
        ShapeKind::CalloutOval => set(
            0.5 - std::f32::consts::FRAC_1_SQRT_2 * 0.5,
            0.36 - std::f32::consts::FRAC_1_SQRT_2 * 0.36,
            std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2 * 0.72,
        ),
        ShapeKind::CalloutLine | ShapeKind::CalloutLineBent | ShapeKind::CalloutLineDoubleBent => {
            set(0.06, 0.05, 0.88, 0.6)
        }
        // Arrow callouts: text sits in the box, not out on the arrowhead.
        ShapeKind::CalloutRightArrow => set(0.06, 0.08, 0.50, 0.84),
        ShapeKind::CalloutLeftArrow => set(0.44, 0.08, 0.50, 0.84),
        ShapeKind::CalloutDownArrow => set(0.08, 0.06, 0.84, 0.50),
        ShapeKind::CalloutUpArrow => set(0.08, 0.44, 0.84, 0.50),
        ShapeKind::CalloutLeftRightArrow => set(0.325, 0.08, 0.35, 0.84),
        ShapeKind::CalloutQuadArrow => set(0.34, 0.34, 0.32, 0.32),
        ShapeKind::ArrowRight | ShapeKind::ArrowStripedRight | ShapeKind::ArrowNotchedRight => {
            set(0.05, 0.28, 0.65, 0.44);
        }
        ShapeKind::ArrowLeft => set(0.3, 0.28, 0.65, 0.44),
        // On the shaft, not in the head: the up arrow's shaft is its lower
        // part and the down arrow's shaft is its upper part. The width is
        // sized from the smaller frame side to match the shaft width.
        // On the shaft, centred on it and wide enough for words even
        // where the shaft itself is narrower than the floor width.
        ShapeKind::ArrowUp => set(0.28, 0.55, 0.44, 0.38),
        ShapeKind::ArrowDown => set(0.28, 0.07, 0.44, 0.38),
        ShapeKind::ArrowLeftRight => set(0.18, 0.3, 0.64, 0.4),
        ShapeKind::ArrowUpDown => set(0.3, 0.18, 0.4, 0.64),
        // On the centre square where the shafts cross (`arrow_quad`'s
        // crossing is the middle 16% in each direction), sized to that
        // square; the usable floor below then widens it around its
        // centre, still centred on the crossing.
        ShapeKind::ArrowQuad => set(0.42, 0.42, 0.16, 0.16),
        ShapeKind::ArrowChevron => set(0.22, 0.15, 0.6, 0.7),
        ShapeKind::ArrowPentagon | ShapeKind::Pentagon => set(0.18, 0.22, 0.64, 0.62),
        // The 4-point star's waist is narrow: its inner points sit only
        // 30% of the way out on the diagonals, so its box is sized to stay
        // between them. The first explosion's notches also reach in close
        // to the centre, so it gets a smaller box than the fuller stars.
        ShapeKind::Star4 => set(0.28, 0.375, 0.44, 0.25),
        ShapeKind::Explosion1 => set(0.34, 0.34, 0.32, 0.32),
        ShapeKind::Star5
        | ShapeKind::Star6
        | ShapeKind::Star7
        | ShapeKind::Star8
        | ShapeKind::Star10
        | ShapeKind::Star12
        | ShapeKind::Star16
        | ShapeKind::Star24
        | ShapeKind::Star32
        | ShapeKind::Explosion2
        | ShapeKind::StarBadge
        | ShapeKind::Sun => set(0.28, 0.28, 0.44, 0.44),
        ShapeKind::Cloud => set(0.15, 0.28, 0.7, 0.45),
        ShapeKind::Heart => set(0.18, 0.18, 0.64, 0.5),
        ShapeKind::Plus | ShapeKind::MathPlus | ShapeKind::MathMultiply => {
            set(0.28, 0.28, 0.44, 0.44);
        }
        ShapeKind::MathMinus | ShapeKind::MathEqual | ShapeKind::MathNotEqual => {
            set(0.18, 0.38, 0.64, 0.24);
        }
        ShapeKind::FlowTerminator => set(0.1, 0.1, 0.8, 0.8),
        ShapeKind::FlowInputOutput => set(0.12, 0.1, 0.76, 0.8),
        ShapeKind::FlowInternalStorage => set(0.12, 0.12, 0.76, 0.76),
        ShapeKind::FlowDocument | ShapeKind::FlowMultidocument => set(0.08, 0.05, 0.84, 0.7),
        ShapeKind::FlowPreparation => set(0.2, 0.15, 0.6, 0.7),
        ShapeKind::FlowManualInput => set(0.08, 0.15, 0.84, 0.75),
        ShapeKind::FlowManualOperation => set(0.15, 0.08, 0.7, 0.84),
        ShapeKind::FlowOffpageConnector => set(0.1, 0.05, 0.8, 0.55),
        ShapeKind::FlowCard => set(0.08, 0.12, 0.84, 0.8),
        ShapeKind::FlowPunchedTape => set(0.1, 0.15, 0.8, 0.65),
        ShapeKind::FlowSummingJunction | ShapeKind::FlowOr => set(0.22, 0.22, 0.56, 0.56),
        // Inside the top triangle of each symbol, clear of the
        // collate hourglass's centre vertex and of the sort diamond's
        // shared middle bar; the height floor below keeps each rect
        // inside the top half. The sort rect sits lower in its top
        // half, where that triangle is wider (it narrows to its apex
        // at the top), while the collate rect sits higher, where its
        // top triangle is widest.
        ShapeKind::FlowCollate => set(0.25, 0.08, 0.50, 0.24),
        ShapeKind::FlowSort => set(0.30, 0.22, 0.40, 0.24),
        ShapeKind::FlowStoredData => set(0.12, 0.18, 0.68, 0.64),
        ShapeKind::FlowDelay => set(0.12, 0.15, 0.7, 0.7),
        ShapeKind::FlowSequentialAccess | ShapeKind::FlowMagneticDisk => {
            set(0.12, 0.12, 0.76, 0.76)
        }
        // Keep clear of the direct-access cylinder's rim line at the right.
        ShapeKind::FlowDirectAccess => set(0.12, 0.14, 0.62, 0.72),
        // Ribbon text sits on the centre panel, not out on the tails.
        ShapeKind::RibbonUp => set(0.30, 0.30, 0.40, 0.20),
        ShapeKind::RibbonDown => set(0.30, 0.50, 0.40, 0.20),
        ShapeKind::CurvedRibbonUp => set(0.32, 0.24, 0.36, 0.16),
        ShapeKind::CurvedRibbonDown => set(0.32, 0.60, 0.36, 0.16),
        // Inside the bulb glass, centred on the bulb (see `lightbulb`).
        ShapeKind::Lightbulb => {
            let r = (w.min(h) * 0.34).max(0.01);
            let lo = r.min(h * 0.5);
            let hi = (h - r * 1.88).max(lo);
            let cy = (h * 0.5 - r * 0.44).clamp(lo, hi);
            let half = r * 0.60;
            x = w * 0.5 - half;
            y = cy - half;
            rw = half * 2.0;
            rh = half * 2.0;
        }
        // In the lock body below the keyhole slot (see `lock` for the
        // layout, which now keeps the keyhole in the body's upper
        // part): fully below the slot and inside the body, inset from
        // the body's bottom edge so the rounded corners stay clear.
        // Sized from the smaller frame side, like the body itself, so
        // it stays inside the body in wide frames too; the usable
        // floor below is waived for this kind (see the floor).
        ShapeKind::Lock => {
            let d = w.min(h);
            let body_h = d * 0.52;
            let body_top = (h - d * 0.24 - body_h) * 0.5 + d * 0.24;
            rw = d * 0.44;
            x = w * 0.5 - rw * 0.5;
            y = body_top + body_h * 0.58;
            rh = (body_top + body_h - d * 0.05 - y).max(0.01);
        }
        // On the mortarboard's middle band.
        ShapeKind::GraduationCap => set(0.35, 0.24, 0.30, 0.20),
        // Inside the trophy cup, centred on it and wide enough for
        // words instead of breaking them near the rim.
        ShapeKind::Trophy => set(0.29, 0.15, 0.42, 0.28),
        // On the medal disc below the star cut-out (see `medal`, which
        // shrinks and lifts the star into the disc's upper part):
        // centred in the disc's lower half, fully below the star's
        // lowest points, sized from the disc radius. The usable
        // floor below is waived for this kind (see the floor)
        // because no floor-sized rect fits in that half-disc.
        ShapeKind::Medal => {
            let d = w.min(h);
            let r = (d * 0.30).max(0.01).min(w * 0.45).min(h * 0.45);
            let cy = h * 0.58;
            rw = r * 1.5;
            rh = r * 0.84;
            x = w * 0.5 - rw * 0.5;
            y = cy + r * 0.06;
        }
        // On the fist, below the knuckles, centred on the d-sized hand
        // box the shape is drawn in (see `thumbs_up`).
        ShapeKind::ThumbsUp => {
            let d = w.min(h);
            rw = d * 0.44;
            rh = d * 0.44;
            x = (w - d) * 0.5 + d * 0.62 - rw * 0.5;
            y = (h - d) * 0.5 + d * 0.60 - rh * 0.5;
        }
        // In the pin's round head, below its centre hole, wide enough
        // for words instead of breaking them over the hole and tip.
        ShapeKind::LocationPin => set(0.28, 0.49, 0.44, 0.26),
        ShapeKind::FlowDisplay => set(0.15, 0.1, 0.7, 0.7),
        // Centred on the wedge's mid-angle ray, at the distance the
        // default pie's rect sits from the centre, so the rect follows
        // the angle handles instead of staying in the default wedge's
        // lower-left part. The default sweep (0 to 3/4 turn) puts the
        // centre at (0.33, 0.67) of the frame, exactly as before.
        ShapeKind::Pie => {
            let (start, end) = normalized_sweep(value(&adj, 0, 0.0), value(&adj, 1, TAU * 0.75));
            let mid = (start + end) * 0.5;
            let reach = 0.17 / std::f32::consts::FRAC_1_SQRT_2;
            let cx = w * 0.5 + w * reach * mid.cos();
            let cy = h * 0.5 + h * reach * mid.sin();
            x = cx - w * 0.15;
            y = cy - h * 0.15;
            rw = w * 0.3;
            rh = h * 0.3;
        }
        // In the crescent's thick middle part, between its outer edge
        // and its inner curve, where the crescent is widest; the
        // usable floor below is waived for this kind (see the floor)
        // because the thick part is narrower than the floor width.
        ShapeKind::Moon => set(0.03, 0.38, 0.20, 0.24),
        // In the person's torso, below the neck gap.
        ShapeKind::Person => set(0.32, 0.58, 0.36, 0.30),
        ShapeKind::ActionBlank
        | ShapeKind::ActionHome
        | ShapeKind::ActionHelp
        | ShapeKind::ActionInformation
        | ShapeKind::ActionBack
        | ShapeKind::ActionForward
        | ShapeKind::ActionBeginning
        | ShapeKind::ActionEnd
        | ShapeKind::ActionReturn
        | ShapeKind::ActionDocument
        | ShapeKind::ActionSound
        | ShapeKind::ActionMovie
        | ShapeKind::CheckMark
        | ShapeKind::CrossMark
        | ShapeKind::Target
        | ShapeKind::Flag
        | ShapeKind::Clock
        | ShapeKind::Key
        | ShapeKind::Shield
        | ShapeKind::Book
        | ShapeKind::People
        | ShapeKind::Gear
        | ShapeKind::Magnifier => set(0.25, 0.25, 0.5, 0.5),
        _ => {}
    }
    // Corner shapes: inset the sides next to a rounded or snipped
    // corner by that corner's adjustment, so the text rect's corners
    // stay on the solid part instead of over the cut-away corner.
    // A rounded corner of radius `r` keeps a corner point `(n, n)`
    // inside its arc once `n` passes `r * (1 - 1/sqrt(2))`; a snipped
    // corner of cut `c` needs the sum of its two side insets to pass
    // `c`, so `0.52 * c` on each side. At the default adjustments both
    // needs fall below the plain 6 px inset, so default rects are
    // unchanged.
    {
        let d = w.min(h);
        let round_need = |index: usize, fallback: f32| d * value(&adj, index, fallback) * 0.30;
        let snip_need = |index: usize, fallback: f32| d * value(&adj, index, fallback) * 0.52;
        // (top, left, right, bottom) minimum insets for this kind.
        let (need_top, need_left, need_right, need_bottom) = match kind {
            ShapeKind::RoundedRectangle => {
                let n = round_need(0, 0.1);
                (n, n, n, n)
            }
            ShapeKind::RoundSingleCorner => {
                let n = round_need(0, 0.1);
                (n, 0.0, n, 0.0)
            }
            ShapeKind::RoundSameSide => {
                let n = round_need(0, 0.1);
                (n, n, n, 0.0)
            }
            ShapeKind::RoundDiagonal => {
                let n = round_need(0, 0.1);
                (n, n, n, n)
            }
            ShapeKind::SnipSingleCorner => {
                let n = snip_need(0, 0.1);
                (n, 0.0, n, 0.0)
            }
            ShapeKind::SnipSameSide => {
                let n = snip_need(0, 0.1);
                (n, n, n, 0.0)
            }
            ShapeKind::SnipDiagonal => {
                let n = snip_need(0, 0.1).max(snip_need(1, 0.0));
                (n, n, n, n)
            }
            ShapeKind::SnipRound => {
                let snip = snip_need(0, 0.1);
                let round = round_need(1, 0.1);
                let side = snip.max(round);
                (side, side, round, round)
            }
            _ => (0.0, 0.0, 0.0, 0.0),
        };
        if need_top > 0.0 || need_left > 0.0 || need_right > 0.0 || need_bottom > 0.0 {
            let new_left = x.max(need_left);
            let new_top = y.max(need_top);
            let new_right = (w - x - rw).max(need_right);
            let new_bottom = (h - y - rh).max(need_bottom);
            x = new_left;
            y = new_top;
            rw = (w - new_left - new_right).max(0.0);
            rh = (h - new_top - new_bottom).max(0.0);
        }
    }
    // Usable-width floor: authors type words into shapes, so every
    // text rect is at least 40% of the frame wide and 25% of it tall.
    // A narrower override (a shaft, a waist, a band) is widened around
    // its own centre, kept inside the frame, even where that puts its
    // corners over the shape's edge or the background; a slit that
    // wraps one letter per line is worse. The half frame and corner
    // top bars (thinner than the height floor) and the shapes whose
    // text must sit fully inside a band the floor would overflow --
    // the moon's thick part, the lock body below its keyhole and the
    // medal disc below its star -- are exempt in the waived dimension
    // only: the half frame and corner keep the width floor, and each
    // of their rects stays inside the filled body instead.
    let waive_width_floor = matches!(kind, ShapeKind::Moon | ShapeKind::Lock | ShapeKind::Medal);
    let waive_height_floor = matches!(
        kind,
        ShapeKind::HalfFrame
            | ShapeKind::Corner
            | ShapeKind::Moon
            | ShapeKind::Lock
            | ShapeKind::Medal
    );
    let min_rw = w * 0.40;
    if rw < min_rw && !waive_width_floor {
        x = coursecraft_course::safe_clamp(x + rw * 0.5 - min_rw * 0.5, 0.0, w - min_rw);
        rw = min_rw;
    }
    let min_rh = h * 0.25;
    if rh < min_rh && !waive_height_floor {
        y = coursecraft_course::safe_clamp(y + rh * 0.5 - min_rh * 0.5, 0.0, h - min_rh);
        rh = min_rh;
    }
    // Clamp to the frame so hostile sizes and overrides never escape it.
    let x = coursecraft_course::safe_clamp(x, 0.0, w);
    let y = coursecraft_course::safe_clamp(y, 0.0, h);
    let rw = coursecraft_course::safe_clamp(rw, 0.0, w - x);
    let rh = coursecraft_course::safe_clamp(rh, 0.0, h - y);
    (x, y, rw, rh)
}

fn clean_contour(mut points: Vec<Pt>, w: f32, h: f32, allow_outside: bool) -> Vec<Pt> {
    points.retain(|(x, y)| finite(*x) && finite(*y));
    if !allow_outside {
        for point in &mut points {
            point.0 = coursecraft_course::safe_clamp(point.0, 0.0, w);
            point.1 = coursecraft_course::safe_clamp(point.1, 0.0, h);
        }
    }
    let mut out: Vec<Pt> = Vec::with_capacity(points.len());
    for point in points {
        if out
            .last()
            .is_none_or(|last: &Pt| distance(*last, point) > 1e-6)
        {
            out.push(point);
        }
    }
    if out.len() > 2
        && out
            .first()
            .zip(out.last())
            .is_some_and(|(&first, &last)| distance(first, last) <= 1e-6)
    {
        out.pop();
    }
    out
}

fn nearest_angle(current: f32, raw: f32) -> f32 {
    if !finite(raw) {
        return current;
    }
    raw + ((current - raw) / TAU).round() * TAU
}

fn star_handle(points: usize, inner: f32, w: f32, h: f32) -> Pt {
    let step = TAU / (points * 2) as f32;
    let angle = -TAU / 4.0 + step;
    (
        w * 0.5 + angle.cos() * inner * w * 0.5,
        h * 0.5 + angle.sin() * inner * h * 0.5,
    )
}

/// Names shown while hovering an adjustment handle.
#[must_use]
pub fn adjust_handle_name(kind: ShapeKind, index: usize) -> &'static str {
    match kind {
        ShapeKind::SnipRound => match index {
            0 => "Corner cut",
            1 => "Corner radius",
            _ => "Adjust",
        },
        ShapeKind::RoundedRectangle
        | ShapeKind::SnipSingleCorner
        | ShapeKind::SnipSameSide
        | ShapeKind::SnipDiagonal
        | ShapeKind::RoundSingleCorner
        | ShapeKind::RoundSameSide
        | ShapeKind::RoundDiagonal => "Corner size",
        ShapeKind::CalloutRectangle | ShapeKind::CalloutRounded | ShapeKind::CalloutOval => {
            "Tail tip"
        }
        ShapeKind::CalloutLine => "Tail point",
        ShapeKind::CalloutLineBent | ShapeKind::CalloutLineDoubleBent => {
            if index + 2 >= 4 {
                "Tail point"
            } else {
                "Bend point"
            }
        }
        ShapeKind::ArrowRight
        | ShapeKind::ArrowLeft
        | ShapeKind::ArrowUp
        | ShapeKind::ArrowDown
        | ShapeKind::ArrowLeftRight
        | ShapeKind::ArrowUpDown => {
            if index == 0 {
                "Head length"
            } else {
                "Shaft thickness"
            }
        }
        ShapeKind::ArrowPentagon | ShapeKind::ArrowChevron => "Point depth",
        ShapeKind::Parallelogram | ShapeKind::Trapezoid => "Slant",
        ShapeKind::Hexagon | ShapeKind::Octagon | ShapeKind::Plus => "Corner cut",
        ShapeKind::Star4
        | ShapeKind::Star5
        | ShapeKind::Star6
        | ShapeKind::Star7
        | ShapeKind::Star8
        | ShapeKind::Star10
        | ShapeKind::Star12
        | ShapeKind::Star16 => "Inner radius",
        ShapeKind::Donut => "Thickness",
        ShapeKind::BlockArc => match index {
            0 => "Thickness",
            1 => "Start angle",
            _ => "End angle",
        },
        ShapeKind::Pie | ShapeKind::Chord | ShapeKind::Arc => {
            if index == 0 {
                "Start angle"
            } else {
                "End angle"
            }
        }
        ShapeKind::Frame | ShapeKind::Can | ShapeKind::Bevel => "Band",
        ShapeKind::FoldedCorner | ShapeKind::Cube => "Depth",
        ShapeKind::LeftBracket
        | ShapeKind::RightBracket
        | ShapeKind::LeftBrace
        | ShapeKind::RightBrace => "Curve size",
        _ => "Adjust",
    }
}

/// Where each adjustment handle sits, in frame units.
///
/// A callout tail handle can lie outside the frame. Kinds without adjustments,
/// invalid sizes and hostile values return an empty list.
#[must_use]
pub fn adjust_handles(kind: ShapeKind, w: f32, h: f32, adjust: &[f32]) -> Vec<Pt> {
    if !finite(w) || !finite(h) || w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let a = effective_adjust(kind, adjust);
    let d = detail(w, h);
    let mid = (w * 0.5, h * 0.5);
    match kind {
        ShapeKind::RoundedRectangle => vec![(d * value(&a, 0, 0.1), 0.0)],
        ShapeKind::SnipSingleCorner | ShapeKind::RoundSingleCorner => {
            vec![(w - d * value(&a, 0, 0.1), 0.0)]
        }
        ShapeKind::SnipSameSide | ShapeKind::RoundSameSide => {
            vec![(w - d * value(&a, 0, 0.1), 0.0)]
        }
        ShapeKind::SnipDiagonal => vec![
            (d * value(&a, 0, 0.1), 0.0),
            (w - d * value(&a, 1, 0.0), 0.0),
        ],
        ShapeKind::RoundDiagonal => vec![(d * value(&a, 0, 0.1), 0.0)],
        ShapeKind::SnipRound => vec![
            (d * value(&a, 0, 0.1), 0.0),
            (w - d * value(&a, 1, 0.1), 0.0),
        ],
        ShapeKind::CalloutRectangle | ShapeKind::CalloutRounded | ShapeKind::CalloutOval => {
            vec![(value(&a, 0, 0.14) * w, value(&a, 1, 1.0) * h)]
        }
        ShapeKind::CalloutLine => vec![(value(&a, 0, 0.18) * w, value(&a, 1, 0.97) * h)],
        ShapeKind::CalloutLineBent => vec![
            (value(&a, 0, 0.17) * w, value(&a, 1, 0.7) * h),
            (value(&a, 2, 0.17) * w, value(&a, 3, 0.97) * h),
        ],
        ShapeKind::CalloutLineDoubleBent => vec![
            (value(&a, 0, 0.13) * w, value(&a, 1, 0.8) * h),
            (value(&a, 2, 0.24) * w, value(&a, 3, 0.8) * h),
            (value(&a, 4, 0.24) * w, value(&a, 5, 0.97) * h),
        ],
        ShapeKind::ArrowRight => vec![
            (w - d * value(&a, 0, 0.5), h * 0.5),
            (w * 0.5, h * 0.5 - d * value(&a, 1, 0.25)),
        ],
        ShapeKind::ArrowLeft => vec![
            (d * value(&a, 0, 0.5), h * 0.5),
            (w * 0.5, h * 0.5 - d * value(&a, 1, 0.25)),
        ],
        ShapeKind::ArrowUp => vec![
            (w * 0.5, d * value(&a, 0, 0.5)),
            (w * 0.5 + d * value(&a, 1, 0.25), h * 0.5),
        ],
        ShapeKind::ArrowDown => vec![
            (w * 0.5, h - d * value(&a, 0, 0.5)),
            (w * 0.5 + d * value(&a, 1, 0.25), h * 0.5),
        ],
        ShapeKind::ArrowLeftRight => vec![
            (w - d * value(&a, 0, 0.5), h * 0.5),
            (w * 0.5, h * 0.5 - d * value(&a, 1, 0.25)),
        ],
        ShapeKind::ArrowUpDown => vec![
            (w * 0.5, d * value(&a, 0, 0.5)),
            (w * 0.5 + d * value(&a, 1, 0.25), h * 0.5),
        ],
        ShapeKind::ArrowPentagon | ShapeKind::ArrowChevron => {
            vec![(w - d * value(&a, 0, 0.5), h * 0.5)]
        }
        ShapeKind::Parallelogram => {
            vec![(d * value(&a, 0, 0.25), 0.0)]
        }
        ShapeKind::Trapezoid => {
            vec![((d * value(&a, 0, 0.25)).min(w * 0.5), 0.0)]
        }
        ShapeKind::Hexagon | ShapeKind::Octagon | ShapeKind::Plus => {
            vec![(w * 0.5 + d * value(&a, 0, 0.0), 0.0)]
        }
        ShapeKind::Star4 => vec![star_handle(4, value(&a, 0, 0.3), w, h)],
        ShapeKind::Star5 => vec![star_handle(5, value(&a, 0, 0.38), w, h)],
        ShapeKind::Star6 => vec![star_handle(6, value(&a, 0, 0.42), w, h)],
        ShapeKind::Star7 => vec![star_handle(7, value(&a, 0, 0.45), w, h)],
        ShapeKind::Star8 => vec![star_handle(8, value(&a, 0, 0.42), w, h)],
        ShapeKind::Star10 => vec![star_handle(10, value(&a, 0, 0.48), w, h)],
        ShapeKind::Star12 => vec![star_handle(12, value(&a, 0, 0.5), w, h)],
        ShapeKind::Star16 => vec![star_handle(16, value(&a, 0, 0.52), w, h)],
        ShapeKind::Donut => {
            let thickness = value(&a, 0, 0.45);
            vec![(w * 0.5 + (1.0 - thickness) * w * 0.5, h * 0.5)]
        }
        ShapeKind::BlockArc => {
            let thickness = value(&a, 0, 0.2);
            let start = value(&a, 1, std::f32::consts::PI);
            let end = value(&a, 2, TAU);
            let (cx, cy) = (w * 0.5, h * 0.5);
            let rx = w * 0.5;
            let ry = h * 0.5;
            let mid_angle = (start + end) * 0.5;
            let t = thickness * d;
            let mid_scale = (1.0 - t / (2.0 * ry.max(1e-6))).clamp(0.0, 1.0);
            vec![
                (
                    cx + mid_angle.cos() * mid_scale * rx,
                    cy + mid_angle.sin() * mid_scale * ry,
                ),
                (cx + start.cos() * rx, cy + start.sin() * ry),
                (cx + end.cos() * rx, cy + end.sin() * ry),
            ]
        }
        ShapeKind::Pie | ShapeKind::Chord | ShapeKind::Arc => {
            let start = value(&a, 0, 0.0);
            let end = value(&a, 1, TAU * 0.75);
            vec![
                (mid.0 + start.cos() * w * 0.5, mid.1 + start.sin() * h * 0.5),
                (mid.0 + end.cos() * w * 0.5, mid.1 + end.sin() * h * 0.5),
            ]
        }
        ShapeKind::Frame => vec![(d * value(&a, 0, 0.125), h * 0.5)],
        ShapeKind::Bevel => vec![(d * value(&a, 0, 0.16), h * 0.5)],
        ShapeKind::FoldedCorner => vec![(w - d * value(&a, 0, 0.28), h)],
        ShapeKind::Can => vec![(w * 0.5, can_lid_radius(w, h, &a))],
        ShapeKind::Cube => vec![(w, h * value(&a, 0, 0.25))],
        ShapeKind::LeftBracket => vec![(w * value(&a, 0, 0.3), h * 0.5)],
        ShapeKind::LeftBrace => vec![(w * value(&a, 0, 0.85), h * 0.5)],
        ShapeKind::RightBracket => vec![(w - w * value(&a, 0, 0.3), h * 0.5)],
        ShapeKind::RightBrace => vec![(w - w * value(&a, 0, 0.85), h * 0.5)],
        _ => Vec::new(),
    }
}

/// New values for the handle at `index` dragged to `point` in frame units.
///
/// The result is clamped exactly like a stored value. Out-of-range indices and
/// hostile points leave the values unchanged.
#[must_use]
#[allow(clippy::cognitive_complexity)]
pub fn adjust_from_point(
    kind: ShapeKind,
    w: f32,
    h: f32,
    adjust: &[f32],
    index: usize,
    point: Pt,
) -> Vec<f32> {
    let mut values = effective_adjust(kind, adjust);
    if values.is_empty()
        || !finite(w)
        || !finite(h)
        || w <= 0.0
        || h <= 0.0
        || !finite(point.0)
        || !finite(point.1)
    {
        return values;
    }
    let d = detail(w, h);
    let (x, y) = point;
    match kind {
        ShapeKind::RoundedRectangle | ShapeKind::SnipDiagonal | ShapeKind::RoundDiagonal => {
            if index == 0 && d > 1e-6 {
                values[0] = x / d;
            } else if index == 1
                && kind == ShapeKind::SnipDiagonal
                && d > 1e-6
                && let Some(v) = values.get_mut(1)
            {
                *v = (w - x) / d;
            }
        }
        ShapeKind::SnipSingleCorner
        | ShapeKind::SnipSameSide
        | ShapeKind::RoundSingleCorner
        | ShapeKind::RoundSameSide => {
            if index == 0 && d > 1e-6 {
                values[0] = (w - x) / d;
            }
        }
        ShapeKind::SnipRound => {
            if d > 1e-6 {
                match index {
                    0 => values[0] = x / d,
                    1 => values[1] = (w - x) / d,
                    _ => {}
                }
            }
        }
        ShapeKind::CalloutRectangle | ShapeKind::CalloutRounded | ShapeKind::CalloutOval => {
            if index == 0 {
                values[0] = x / w;
                values[1] = y / h;
            }
        }
        ShapeKind::CalloutLine => {
            if index == 0 {
                values[0] = x / w;
                values[1] = y / h;
            }
        }
        ShapeKind::CalloutLineBent | ShapeKind::CalloutLineDoubleBent => {
            if let Some(pair) = index.checked_mul(2) {
                if let Some(px) = values.get_mut(pair) {
                    *px = x / w;
                }
                if let Some(py) = values.get_mut(pair + 1) {
                    *py = y / h;
                }
            }
        }
        ShapeKind::ArrowRight => match index {
            0 if d > 1e-6 => values[0] = (w - x) / d,
            1 if d > 1e-6 => values[1] = (h * 0.5 - y) / d,
            _ => {}
        },
        ShapeKind::ArrowLeft => match index {
            0 if d > 1e-6 => values[0] = x / d,
            1 if d > 1e-6 => values[1] = (h * 0.5 - y) / d,
            _ => {}
        },
        ShapeKind::ArrowUp => match index {
            0 if d > 1e-6 => values[0] = y / d,
            1 if d > 1e-6 => values[1] = (x - w * 0.5) / d,
            _ => {}
        },
        ShapeKind::ArrowDown => match index {
            0 if d > 1e-6 => values[0] = (h - y) / d,
            1 if d > 1e-6 => values[1] = (x - w * 0.5) / d,
            _ => {}
        },
        ShapeKind::ArrowLeftRight => match index {
            0 if d > 1e-6 => values[0] = (w - x) / d,
            1 if d > 1e-6 => values[1] = (h * 0.5 - y) / d,
            _ => {}
        },
        ShapeKind::ArrowUpDown => match index {
            0 if d > 1e-6 => values[0] = y / d,
            1 if d > 1e-6 => values[1] = (x - w * 0.5) / d,
            _ => {}
        },
        ShapeKind::ArrowPentagon | ShapeKind::ArrowChevron => {
            if index == 0 && d > 1e-6 {
                values[0] = (w - x) / d;
            }
        }
        ShapeKind::Parallelogram | ShapeKind::Trapezoid => {
            if index == 0 && d > 1e-6 {
                values[0] = x / d;
            }
        }
        ShapeKind::Hexagon | ShapeKind::Octagon | ShapeKind::Plus => {
            if index == 0 && d > 1e-6 {
                values[0] = (x - w * 0.5) / d;
            }
        }
        ShapeKind::Star4
        | ShapeKind::Star5
        | ShapeKind::Star6
        | ShapeKind::Star7
        | ShapeKind::Star8
        | ShapeKind::Star10
        | ShapeKind::Star12
        | ShapeKind::Star16 => {
            if index == 0 {
                let nx = (x - w * 0.5) / (w * 0.5);
                let ny = (y - h * 0.5) / (h * 0.5);
                let radius = (nx * nx + ny * ny).sqrt();
                if finite(radius) {
                    values[0] = radius;
                }
            }
        }
        ShapeKind::Donut => {
            if index == 0 && w > 1e-6 {
                values[0] = 1.0 - 2.0 * (x - w * 0.5) / w;
            }
        }
        ShapeKind::BlockArc => {
            let (cx, cy) = (w * 0.5, h * 0.5);
            let rx = (w * 0.5).max(1e-6);
            let ry = (h * 0.5).max(1e-6);
            match index {
                0 => {
                    let nx = (x - cx) / rx;
                    let ny = (y - cy) / ry;
                    let radius = (nx * nx + ny * ny).sqrt();
                    if finite(radius) && d > 1e-6 {
                        values[0] = 2.0 * ry * (1.0 - radius) / d;
                    }
                }
                1 => {
                    values[1] = nearest_angle(values[1], ((y - cy) / ry).atan2((x - cx) / rx));
                }
                2 => {
                    values[2] = nearest_angle(values[2], ((y - cy) / ry).atan2((x - cx) / rx));
                }
                _ => {}
            }
        }
        ShapeKind::Pie | ShapeKind::Chord | ShapeKind::Arc => {
            let (cx, cy) = (w * 0.5, h * 0.5);
            let rx = (w * 0.5).max(1e-6);
            let ry = (h * 0.5).max(1e-6);
            let raw = ((y - cy) / ry).atan2((x - cx) / rx);
            match index {
                0 => values[0] = nearest_angle(values[0], raw),
                1 => values[1] = nearest_angle(values[1], raw),
                _ => {}
            }
        }
        ShapeKind::Frame => {
            if index == 0 && d > 1e-6 {
                values[0] = x / d;
            }
        }
        ShapeKind::Bevel => {
            if index == 0 && d > 1e-6 {
                values[0] = x / d;
            }
        }
        ShapeKind::FoldedCorner => {
            if index == 0 && d > 1e-6 {
                values[0] = (w - x) / d;
            }
        }
        ShapeKind::Can => {
            if index == 0 && h > 1e-6 {
                values[0] = y / h;
            }
        }
        ShapeKind::Cube => {
            if index == 0 && h > 1e-6 {
                values[0] = y / h;
            }
        }
        ShapeKind::LeftBracket | ShapeKind::LeftBrace => {
            if index == 0 && w > 1e-6 {
                values[0] = x / w;
            }
        }
        ShapeKind::RightBracket | ShapeKind::RightBrace if index == 0 && w > 1e-6 => {
            values[0] = (w - x) / w;
        }
        ShapeKind::RightBracket | ShapeKind::RightBrace => {}
        _ => {}
    }
    clamp_adjust(kind, &values)
}

/// Closed contours for `kind` in a `w` by `h` frame, in frame units.
///
/// The contours are filled with the even-odd rule. Non-finite or negative
/// sizes return an empty list, as does a zero size for any shape but a line
/// shape, which may have one zero dimension. Every returned point lies inside
/// the frame except a callout tail, which may reach outside it by design,
/// and a zero-dimension line's band, which reaches past the zero edge.
#[must_use]
pub fn shape_contours(kind: ShapeKind, w: f32, h: f32) -> Vec<Vec<Pt>> {
    shape_contours_adjusted(kind, w, h, &[])
}

/// Closed contours with per-kind adjustment values. Empty values use the
/// kind's defaults, so they draw exactly like [`shape_contours`].
#[must_use]
pub fn shape_contours_adjusted(kind: ShapeKind, w: f32, h: f32, adjust: &[f32]) -> Vec<Vec<Pt>> {
    shape_contours_with_detail(kind, w, h, adjust, 1.0)
}

/// Closed contours flattened at the given physical pixels per frame unit.
#[must_use]
pub fn shape_contours_with_detail(
    kind: ShapeKind,
    w: f32,
    h: f32,
    adjust: &[f32],
    pixels_per_unit: f32,
) -> Vec<Vec<Pt>> {
    // Line shapes may have one zero dimension (validation allows it):
    // a horizontal line at height 0 still draws its band, centred on
    // the frame's edge and reaching past it. Every other shape, and a
    // line with both sides zero, draws nothing.
    let line_shape = is_line_shape(kind);
    if !finite(w)
        || !finite(h)
        || w < 0.0
        || h < 0.0
        || (w == 0.0 && h == 0.0)
        || (!line_shape && (w <= 0.0 || h <= 0.0))
    {
        return Vec::new();
    }
    let ppu = curve_scale(pixels_per_unit);
    let d = detail(w, h);
    let a = effective_adjust(kind, adjust);
    let raw: Vec<Vec<Pt>> = match kind {
        ShapeKind::LineHorizontal => {
            vec![line_band(w, h, &[(0.0, h * 0.5), (w, h * 0.5)])]
        }
        ShapeKind::LineVertical => {
            vec![line_band(w, h, &[(w * 0.5, 0.0), (w * 0.5, h)])]
        }
        ShapeKind::LineDiagonalDown => vec![line_band(w, h, &[(0.0, 0.0), (w, h)])],
        ShapeKind::LineDiagonalUp => vec![line_band(w, h, &[(0.0, h), (w, 0.0)])],
        ShapeKind::LineArrowRight => vec![line_arrow_horizontal(w, h, false)],
        ShapeKind::LineArrowLeft => {
            let source = line_arrow_horizontal(w, h, false);
            vec![map_points(&source, |(x, y)| (w - x, y))]
        }
        ShapeKind::LineArrowUp => vec![line_arrow_vertical(w, h, false)],
        ShapeKind::LineArrowDown => {
            let source = line_arrow_horizontal(h, w, false);
            vec![map_points(&source, |(x, y)| (w - y, x))]
        }
        ShapeKind::LineArrowBothHorizontal => vec![line_arrow_horizontal(w, h, true)],
        ShapeKind::LineArrowBothVertical => vec![line_arrow_vertical(w, h, true)],
        ShapeKind::Rectangle => vec![rectangle_points(w, h)],
        ShapeKind::RoundedRectangle => {
            let radius = d * value(&a, 0, 0.1);
            vec![rounded_polygon_with_detail(
                &rectangle_points(w, h),
                radius,
                ppu,
            )]
        }
        ShapeKind::SnipSingleCorner => {
            let cut = d * value(&a, 0, 0.1);
            vec![snip_polygon(&rectangle_points(w, h), &[1], cut)]
        }
        ShapeKind::SnipSameSide => {
            let cut = d * value(&a, 0, 0.1);
            vec![snip_polygon(&rectangle_points(w, h), &[0, 1], cut)]
        }
        ShapeKind::SnipDiagonal => {
            // `adjust[0]` cuts top-left and bottom-right, `adjust[1]` top-right and
            // bottom-left (0 by default, so one-value files draw as before).
            let first = d * value(&a, 0, 0.1);
            let second = d * value(&a, 1, 0.0);
            let mut points = rectangle_points(w, h);
            let mut other = [1, 3];
            if first > 0.0 {
                points = snip_polygon(&points, &[0, 2], first);
                other = [2, 5];
            }
            if second > 0.0 {
                points = snip_polygon(&points, &other, second);
            }
            vec![points]
        }
        ShapeKind::SnipRound => {
            let snip = d * value(&a, 0, 0.1);
            let radius = d * value(&a, 1, 0.1);
            let points = snip_polygon(&rectangle_points(w, h), &[0], snip);
            // After the snip the old bottom-right and bottom-left vertices moved
            // by one: round the three remaining corners.
            let n = points.len();
            let round = [1, 2, n.saturating_sub(1)];
            vec![rounded_polygon_masked(&points, &round, radius, ppu)]
        }
        ShapeKind::RoundSingleCorner => {
            let radius = d * value(&a, 0, 0.1);
            vec![rounded_polygon_masked(
                &rectangle_points(w, h),
                &[1],
                radius,
                ppu,
            )]
        }
        ShapeKind::RoundSameSide => {
            let radius = d * value(&a, 0, 0.1);
            vec![rounded_polygon_masked(
                &rectangle_points(w, h),
                &[0, 1],
                radius,
                ppu,
            )]
        }
        ShapeKind::RoundDiagonal => {
            let radius = d * value(&a, 0, 0.1);
            vec![rounded_polygon_masked(
                &rectangle_points(w, h),
                &[0, 2],
                radius,
                ppu,
            )]
        }
        ShapeKind::Ellipse => vec![ellipse_in_frame(w, h, ppu)],
        ShapeKind::Triangle => {
            let apex = value(&a, 0, 0.5);
            vec![vec![(w * apex, 0.0), (w, h), (0.0, h)]]
        }
        ShapeKind::RightTriangle => vec![vec![(0.0, 0.0), (0.0, h), (w, h)]],
        ShapeKind::Parallelogram => {
            let slant = d * value(&a, 0, 0.25);
            vec![vec![(slant, 0.0), (w, 0.0), (w - slant, h), (0.0, h)]]
        }
        ShapeKind::Trapezoid => {
            // Clamp the slant to half the width so the top edge never
            // reverses into a bowtie at large adjustments.
            let slant = (d * value(&a, 0, 0.25)).min(w * 0.5);
            vec![vec![(slant, 0.0), (w - slant, 0.0), (w, h), (0.0, h)]]
        }
        ShapeKind::Diamond => vec![vec![
            (w * 0.5, 0.0),
            (w, h * 0.5),
            (w * 0.5, h),
            (0.0, h * 0.5),
        ]],
        ShapeKind::Pentagon => vec![regular_in_frame(5, w, h)],
        ShapeKind::Hexagon => {
            let inset = (d * value(&a, 0, 0.25)).min(w * 0.5);
            vec![vec![
                (inset, 0.0),
                (w - inset, 0.0),
                (w, h * 0.5),
                (w - inset, h),
                (inset, h),
                (0.0, h * 0.5),
            ]]
        }
        ShapeKind::Heptagon => vec![regular_in_frame(7, w, h)],
        ShapeKind::Octagon => {
            let points = regular_in_frame(8, w, h);
            let all: Vec<usize> = (0..points.len()).collect();
            vec![snip_polygon(&points, &all, d * value(&a, 0, 0.0))]
        }
        ShapeKind::Decagon => vec![regular_in_frame(10, w, h)],
        ShapeKind::Dodecagon => vec![regular_in_frame(12, w, h)],
        ShapeKind::Pie => vec![pie(w, h, &a, ppu)],
        ShapeKind::Chord => vec![chord(w, h, &a, ppu)],
        ShapeKind::Teardrop => vec![teardrop(w, h, ppu)],
        ShapeKind::Frame => frame_contours(w, h, &a),
        ShapeKind::HalfFrame => vec![half_frame(w, h)],
        ShapeKind::Corner => vec![corner_shape(w, h)],
        ShapeKind::DiagonalStripe => {
            vec![stroke_polyline(&[(0.0, h), (w, 0.0)], detail(w, h) * 0.18)]
        }
        ShapeKind::Plus => {
            let points = plus_polygon(w * 0.5, h * 0.5, d * 0.38, d * 0.16, 0.0);
            let all: Vec<usize> = (0..points.len()).collect();
            vec![snip_polygon(&points, &all, d * value(&a, 0, 0.0))]
        }
        ShapeKind::Plaque => vec![plaque(w, h, ppu)],
        ShapeKind::Can => can(w, h, &a, ppu),
        ShapeKind::Cube => cube(w, h, &a),
        ShapeKind::Bevel => {
            // A raised button: four edge bands around a centre panel,
            // meeting at exact 45-degree mitres from the frame corners
            // to the centre's corners, so no band leaves a diagonal
            // corner gap at any outline width. The bands and the centre
            // share their edges (like a cube's faces), each band
            // starting at a frame corner so the filler's nesting test
            // never samples a point on a neighbour's edge. The band
            // width is clamped to at most 40% of each frame side, so
            // the centre panel keeps at least 20% of each side (well
            // over the required tenth) at the maximum adjustment
            // instead of collapsing to a slit.
            let t = (d * value(&a, 0, 0.16))
                .min(w * 0.40)
                .min(h * 0.40)
                .max(0.0);
            let (x0, y0, x1, y1) = (t, t, w - t, h - t);
            vec![
                rect_at(x0, y0, x1, y1),
                vec![(0.0, 0.0), (w, 0.0), (x1, y0), (x0, y0)],
                vec![(0.0, h), (w, h), (x1, y1), (x0, y1)],
                vec![(0.0, h), (0.0, 0.0), (x0, y0), (x0, y1)],
                vec![(w, 0.0), (w, h), (x1, y1), (x1, y0)],
            ]
        }
        ShapeKind::Donut => ring_contours(
            w * 0.5,
            h * 0.5,
            w * 0.5,
            h * 0.5,
            1.0 - value(&a, 0, 0.45),
            ppu,
        ),
        ShapeKind::NoSymbol => vec![
            ellipse_in_frame(w, h, ppu),
            plus_polygon(
                w * 0.5,
                h * 0.5,
                detail(w, h) * 0.42,
                (detail(w, h) * 0.045).max(0.01),
                -TAU * 0.125,
            ),
        ],
        ShapeKind::BlockArc => vec![block_arc(w, h, &a, ppu)],
        ShapeKind::FoldedCorner => folded_corner(w, h, &a),
        ShapeKind::Smiley => smiley(w, h, ppu),
        ShapeKind::Heart => vec![heart(w, h, ppu)],
        ShapeKind::LightningBolt => vec![lightning_bolt(w, h)],
        ShapeKind::Sun => sun(w, h, ppu),
        ShapeKind::Moon => vec![moon(w, h, ppu)],
        ShapeKind::Cloud => vec![cloud_body(w, h, ppu)],
        ShapeKind::Arc => vec![arc_shape(w, h, &a, ppu)],
        ShapeKind::BracketPair => {
            vec![bracket(w, h, true, 0.3), bracket(w, h, false, 0.3)]
        }
        ShapeKind::BracePair => {
            let mut contours = brace(w, h, true, w * 0.40, ppu);
            contours.extend(brace(w, h, false, w * 0.40, ppu));
            contours
        }
        ShapeKind::LeftBracket => vec![bracket(w, h, true, value(&a, 0, 0.3))],
        ShapeKind::RightBracket => vec![bracket(w, h, false, value(&a, 0, 0.3))],
        ShapeKind::LeftBrace => brace(w, h, true, w * value(&a, 0, 0.85), ppu),
        ShapeKind::RightBrace => brace(w, h, false, w * value(&a, 0, 0.85), ppu),
        ShapeKind::ArrowRight => vec![arrow_right_adjusted(w, h, &a)],
        ShapeKind::ArrowLeft => vec![arrow_points(ArrowDirection::Left, w, h, &a)],
        ShapeKind::ArrowUp => vec![arrow_points(ArrowDirection::Up, w, h, &a)],
        ShapeKind::ArrowDown => vec![arrow_points(ArrowDirection::Down, w, h, &a)],
        ShapeKind::ArrowLeftRight => vec![arrow_left_right_adjusted(w, h, &a)],
        ShapeKind::ArrowUpDown => vec![arrow_up_down_adjusted(w, h, &a)],
        ShapeKind::ArrowQuad => vec![arrow_quad(w, h)],
        ShapeKind::ArrowLeftRightUp => vec![arrow_left_right_up(w, h)],
        ShapeKind::ArrowBent => vec![arrow_bent(w, h)],
        ShapeKind::ArrowUTurn => vec![arrow_u_turn(w, h)],
        ShapeKind::ArrowLeftUp => vec![arrow_left_up(w, h)],
        ShapeKind::ArrowBentUp => vec![arrow_bent_up(w, h)],
        ShapeKind::ArrowCurvedRight
        | ShapeKind::ArrowCurvedLeft
        | ShapeKind::ArrowCurvedUp
        | ShapeKind::ArrowCurvedDown => vec![curved_arrow(w, h, kind, ppu)],
        ShapeKind::ArrowStripedRight => striped_right_arrow(w, h),
        ShapeKind::ArrowNotchedRight => vec![notched_right_arrow(w, h)],
        ShapeKind::ArrowPentagon => vec![pentagon_arrow(w, h, &a)],
        ShapeKind::ArrowChevron => vec![chevron(w, h, &a)],
        ShapeKind::CalloutRightArrow
        | ShapeKind::CalloutDownArrow
        | ShapeKind::CalloutLeftArrow
        | ShapeKind::CalloutUpArrow => arrow_callout(w, h, kind),
        ShapeKind::CalloutLeftRightArrow => arrow_callout_left_right(w, h),
        ShapeKind::CalloutQuadArrow => arrow_callout_quad(w, h),
        ShapeKind::ArrowCircular => vec![circular_arrow(w, h, ppu)],
        ShapeKind::MathPlus => vec![plus_polygon(
            w * 0.5,
            h * 0.5,
            detail(w, h) * 0.38,
            detail(w, h) * 0.16,
            0.0,
        )],
        ShapeKind::MathMinus => vec![rect_at(w * 0.12, h * 0.44, w * 0.88, h * 0.56)],
        ShapeKind::MathMultiply => vec![plus_polygon(
            w * 0.5,
            h * 0.5,
            detail(w, h) * 0.36,
            detail(w, h) * 0.14,
            TAU * 0.125,
        )],
        ShapeKind::MathDivide => {
            let d = detail(w, h);
            vec![
                rect_at(w * 0.14, h * 0.44, w * 0.86, h * 0.56),
                ellipse(w * 0.5, h * 0.2, d * 0.09, d * 0.09, ppu),
                ellipse(w * 0.5, h * 0.8, d * 0.09, d * 0.09, ppu),
            ]
        }
        ShapeKind::MathEqual => math_bars(w, h, 2),
        ShapeKind::MathNotEqual => {
            let mut bars = math_bars(w, h, 2);
            bars.push(line_band(
                w,
                h,
                &[(w * 0.22, h * 0.86), (w * 0.78, h * 0.14)],
            ));
            bars
        }
        ShapeKind::FlowProcess => vec![rectangle_points(w, h)],
        ShapeKind::FlowAlternateProcess => {
            vec![rounded_polygon_with_detail(
                &rectangle_points(w, h),
                detail(w, h) * 0.12,
                ppu,
            )]
        }
        ShapeKind::FlowDecision => vec![vec![
            (w * 0.5, 0.0),
            (w, h * 0.5),
            (w * 0.5, h),
            (0.0, h * 0.5),
        ]],
        ShapeKind::FlowInputOutput => {
            let slant = detail(w, h) * 0.22;
            vec![vec![(slant, 0.0), (w, 0.0), (w - slant, h), (0.0, h)]]
        }
        ShapeKind::FlowPredefinedProcess => flow_predefined(w, h),
        ShapeKind::FlowInternalStorage => flow_internal_storage(w, h),
        ShapeKind::FlowDocument => vec![wavy_document(w, h, ppu)],
        ShapeKind::FlowMultidocument => flow_multidocument(w, h, ppu),
        ShapeKind::FlowTerminator => vec![flow_terminator(w, h, ppu)],
        ShapeKind::FlowPreparation => vec![vec![
            (w * 0.2, 0.0),
            (w * 0.8, 0.0),
            (w, h * 0.5),
            (w * 0.8, h),
            (w * 0.2, h),
            (0.0, h * 0.5),
        ]],
        ShapeKind::FlowManualInput => vec![vec![(0.0, h * 0.22), (w, 0.0), (w, h), (0.0, h)]],
        ShapeKind::FlowManualOperation => {
            vec![vec![(0.0, 0.0), (w, 0.0), (w * 0.8, h), (w * 0.2, h)]]
        }
        ShapeKind::FlowConnector => vec![ellipse_in_frame(w, h, ppu)],
        ShapeKind::FlowOffpageConnector => vec![vec![
            (0.0, 0.0),
            (w, 0.0),
            (w, h * 0.65),
            (w * 0.5, h),
            (0.0, h * 0.65),
        ]],
        ShapeKind::FlowCard => {
            let f = detail(w, h) * 0.2;
            vec![vec![(f, 0.0), (w, 0.0), (w, h), (0.0, h), (0.0, f)]]
        }
        ShapeKind::FlowPunchedTape => vec![punched_tape(w, h, ppu)],
        ShapeKind::FlowSummingJunction => vec![
            ellipse_in_frame(w, h, ppu),
            plus_polygon(
                w * 0.5,
                h * 0.5,
                detail(w, h) * 0.32,
                (detail(w, h) * 0.035).max(0.01),
                TAU * 0.125,
            ),
        ],
        ShapeKind::FlowOr => vec![
            ellipse_in_frame(w, h, ppu),
            plus_polygon(
                w * 0.5,
                h * 0.5,
                detail(w, h) * 0.32,
                (detail(w, h) * 0.035).max(0.01),
                0.0,
            ),
        ],
        ShapeKind::FlowCollate => flow_collate(w, h),
        ShapeKind::FlowSort => flow_sort(w, h),
        ShapeKind::FlowExtract => vec![vec![(w * 0.5, 0.0), (w, h), (0.0, h)]],
        ShapeKind::FlowMerge => vec![vec![(0.0, 0.0), (w, 0.0), (w * 0.5, h)]],
        ShapeKind::FlowStoredData => vec![stored_data(w, h, ppu)],
        ShapeKind::FlowDelay => vec![flow_delay(w, h, ppu)],
        ShapeKind::FlowSequentialAccess => flow_sequential_access(w, h, ppu),
        ShapeKind::FlowMagneticDisk => flow_magnetic_disk(w, h, ppu),
        ShapeKind::FlowDirectAccess => flow_direct_access(w, h, ppu),
        ShapeKind::FlowDisplay => vec![flow_display(w, h, ppu)],
        ShapeKind::Explosion1 => vec![burst(w, h, &BURST_1)],
        ShapeKind::Explosion2 => vec![burst(w, h, &BURST_2)],
        ShapeKind::Star4 => vec![star_in_frame(4, value(&a, 0, 0.3), w, h)],
        ShapeKind::Star5 => vec![star_in_frame(5, value(&a, 0, 0.38), w, h)],
        ShapeKind::Star6 => vec![star_in_frame(6, value(&a, 0, 0.42), w, h)],
        ShapeKind::Star7 => vec![star_in_frame(7, value(&a, 0, 0.45), w, h)],
        ShapeKind::Star8 => vec![star_in_frame(8, value(&a, 0, 0.42), w, h)],
        ShapeKind::Star10 => vec![star_in_frame(10, value(&a, 0, 0.48), w, h)],
        ShapeKind::Star12 => vec![star_in_frame(12, value(&a, 0, 0.5), w, h)],
        ShapeKind::Star16 => vec![star_in_frame(16, value(&a, 0, 0.52), w, h)],
        ShapeKind::Star24 => vec![star_in_frame(24, 0.55, w, h)],
        ShapeKind::Star32 => vec![star_in_frame(32, 0.58, w, h)],
        ShapeKind::RibbonUp => ribbon(w, h, true),
        ShapeKind::RibbonDown => ribbon(w, h, false),
        ShapeKind::CurvedRibbonUp => curved_ribbon(w, h, true, ppu),
        ShapeKind::CurvedRibbonDown => curved_ribbon(w, h, false, ppu),
        ShapeKind::ScrollVertical => scroll_vertical(w, h, ppu),
        ShapeKind::ScrollHorizontal => scroll_horizontal(w, h, ppu),
        ShapeKind::Wave => vec![solid_wave(w, h, 1.0, ppu)],
        ShapeKind::DoubleWave => vec![solid_wave(w, h, 2.0, ppu)],
        ShapeKind::CalloutRectangle
        | ShapeKind::CalloutRounded
        | ShapeKind::CalloutOval
        | ShapeKind::CalloutCloud
        | ShapeKind::CalloutLine
        | ShapeKind::CalloutLineBent
        | ShapeKind::CalloutLineDoubleBent => callout_body(w, h, kind, &a, ppu),
        ShapeKind::ActionBlank
        | ShapeKind::ActionHome
        | ShapeKind::ActionHelp
        | ShapeKind::ActionInformation
        | ShapeKind::ActionBack
        | ShapeKind::ActionForward
        | ShapeKind::ActionBeginning
        | ShapeKind::ActionEnd
        | ShapeKind::ActionReturn
        | ShapeKind::ActionDocument
        | ShapeKind::ActionSound
        | ShapeKind::ActionMovie => action_button(w, h, kind, ppu),
        ShapeKind::CheckMark => vec![stroke_polyline(
            &[
                (w * 0.15, h * 0.55),
                (w * 0.4, h * 0.82),
                (w * 0.86, h * 0.22),
            ],
            detail(w, h) * 0.14,
        )],
        ShapeKind::CrossMark => vec![plus_polygon(
            w * 0.5,
            h * 0.5,
            detail(w, h) * 0.38,
            detail(w, h) * 0.1,
            TAU * 0.125,
        )],
        ShapeKind::CheckCircle => vec![ellipse_in_frame(w, h, ppu), check_hole(w, h)],
        ShapeKind::CrossCircle => vec![ellipse_in_frame(w, h, ppu), cross_hole(w, h)],
        ShapeKind::InfoCircle => {
            let mut contours = vec![ellipse_in_frame(w, h, ppu)];
            contours.extend(info_holes_frame(w, h, ppu));
            contours
        }
        ShapeKind::QuestionCircle => {
            let mut contours = vec![ellipse_in_frame(w, h, ppu)];
            contours.extend(question_mark_hole(w, h, ppu));
            contours
        }
        ShapeKind::WarningTriangle => warning_triangle(w, h, ppu),
        ShapeKind::Lightbulb => lightbulb(w, h, ppu),
        ShapeKind::Target => target(w, h, ppu),
        ShapeKind::Trophy => trophy(w, h, ppu),
        ShapeKind::Medal => medal(w, h, ppu),
        ShapeKind::Flag => flag(w, h),
        ShapeKind::LocationPin => location_pin(w, h, ppu),
        ShapeKind::Clock => clock(w, h, ppu),
        ShapeKind::Lock => lock(w, h, ppu),
        ShapeKind::Key => key(w, h, ppu),
        ShapeKind::Shield => vec![shield(w, h)],
        ShapeKind::Book => book(w, h),
        ShapeKind::GraduationCap => graduation_cap(w, h, ppu),
        ShapeKind::Person => person(w, h, ppu),
        ShapeKind::People => people(w, h, ppu),
        ShapeKind::ThumbsUp => thumbs_up(w, h, ppu),
        ShapeKind::SpeechBubble => speech_bubble(w, h, ppu),
        ShapeKind::ThoughtBubble => thought_bubble(w, h, ppu),
        ShapeKind::PlayCircle => play_circle(w, h, ppu),
        ShapeKind::PauseCircle => pause_circle(w, h, ppu),
        ShapeKind::Gear => gear(w, h, ppu),
        ShapeKind::Magnifier => magnifier(w, h, ppu),
        ShapeKind::StarBadge => star_badge(w, h, ppu),
    };
    let tail_may_escape = matches!(
        kind,
        ShapeKind::CalloutRectangle
            | ShapeKind::CalloutRounded
            | ShapeKind::CalloutOval
            | ShapeKind::CalloutLine
            | ShapeKind::CalloutLineBent
            | ShapeKind::CalloutLineDoubleBent
    ) || (line_shape && (w == 0.0 || h == 0.0));
    raw.into_iter()
        .map(|contour| clean_contour(contour, w, h, tail_may_escape))
        .filter(|contour| contour.len() >= 3)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thought_bubble_circles_stay_round_inside_the_frame() {
        // #60: the smallest circle used to hang below the frame and get flattened.
        for (w, h) in [(200.0, 160.0), (100.0, 100.0), (60.0, 180.0), (300.0, 80.0)] {
            for contour in thought_bubble(w, h, 1.0) {
                for &(x, y) in &contour {
                    assert!(x >= -0.01 && x <= w + 0.01, "x {x} outside {w}x{h}");
                    assert!(y >= -0.01 && y <= h + 0.01, "y {y} outside {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn cloud_callout_circles_stay_inside_the_frame() {
        // #61: the cloud callout's smallest circle hung below the frame and was cut off.
        for (w, h) in [(200.0, 160.0), (100.0, 100.0), (60.0, 180.0), (300.0, 80.0)] {
            for contour in shape_contours(ShapeKind::CalloutCloud, w, h) {
                for &(x, y) in &contour {
                    assert!(x >= -0.01 && x <= w + 0.01, "x {x} outside {w}x{h}");
                    assert!(y >= -0.01 && y <= h + 0.01, "y {y} outside {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn diagonal_snip_cuts_each_pair_of_corners_on_its_own() {
        // Only the second pair: top-left stays square, top-right is cut.
        let c = shape_contours_adjusted(ShapeKind::SnipDiagonal, 100.0, 100.0, &[0.0, 0.25]);
        let pts = &c[0];
        assert_eq!(pts.len(), 6);
        assert!(pts.contains(&(0.0, 0.0)));
        assert!(pts.contains(&(75.0, 0.0)) && pts.contains(&(100.0, 25.0)));
        assert!(pts.contains(&(100.0, 100.0)));
        // One value draws as before: the first pair only.
        let c = shape_contours_adjusted(ShapeKind::SnipDiagonal, 100.0, 100.0, &[0.25]);
        assert!(!c[0].contains(&(0.0, 0.0)) && c[0].contains(&(100.0, 0.0)));
    }

    #[test]
    fn invalid_sizes_return_nothing() {
        for &kind in ShapeKind::ALL {
            assert!(shape_contours(kind, 0.0, 0.0).is_empty());
            assert!(shape_contours(kind, f32::NAN, 10.0).is_empty());
            assert!(shape_contours(kind, 10.0, f32::INFINITY).is_empty());
            assert!(shape_contours(kind, -1.0, 10.0).is_empty());
            if is_line_shape(kind) {
                // Line shapes may have one zero dimension: a horizontal
                // line at height 0 and a vertical line at width 0 draw.
                if kind == ShapeKind::LineHorizontal {
                    assert!(!shape_contours(kind, 10.0, 0.0).is_empty());
                }
                if kind == ShapeKind::LineVertical {
                    assert!(!shape_contours(kind, 0.0, 10.0).is_empty());
                }
            } else {
                assert!(shape_contours(kind, 0.0, 10.0).is_empty());
                assert!(shape_contours(kind, 10.0, 0.0).is_empty());
            }
        }
    }

    #[test]
    fn helpers_are_sane() {
        assert_eq!(
            arc(10.0, 10.0, 5.0, 5.0, 0.0, TAU).len(),
            MIN_CIRCLE_SEGMENTS
        );
        assert_eq!(regular_polygon(5).len(), 5);
        assert_eq!(star(5, 0.5).len(), 10);
        let band = stroke_polyline(&[(0.0, 0.0), (10.0, 0.0)], 2.0);
        assert_eq!(band.len(), 4);
        assert!(stroke_polyline(&[(0.0, 0.0)], 2.0).is_empty());
        assert!(star(2, 0.5).is_empty());
    }

    #[test]
    fn m100_s12_ellipse_flat_error_under_quarter_pixel_across_sizes_and_zooms() {
        let max_gap = |points: &[Pt], w: f32, h: f32, ppu: f32| {
            let (rx, ry) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
            points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .map(|(&(ax, ay), &(bx, by))| {
                    let x = (f64::from(ax) + f64::from(bx)) / 2.0 - rx;
                    let y = (f64::from(ay) + f64::from(by)) / 2.0 - ry;
                    let normalized_radius = (x / rx).hypot(y / ry);
                    x.hypot(y) * (normalized_radius.recip() - 1.0) * f64::from(ppu)
                })
                .fold(0.0, f64::max)
        };
        for (w, h) in [(843.0, 720.0), (400.0, 400.0), (1200.0, 300.0)] {
            let coarse = shape_contours_with_detail(ShapeKind::Ellipse, w, h, &[], 0.001);
            assert_eq!(coarse[0].len(), 32);
            let mut previous = coarse[0].len();
            for ppu in [0.5, 1.0, 2.0, 4.0] {
                let contours = shape_contours_with_detail(ShapeKind::Ellipse, w, h, &[], ppu);
                let points = &contours[0];
                let gap = max_gap(points, w, h, ppu);
                assert!(points.len() >= previous && points.len() <= MAX_CIRCLE_SEGMENTS);
                assert!(gap < max_gap(&coarse[0], w, h, ppu));
                assert!(
                    gap <= 0.25 || points.len() == MAX_CIRCLE_SEGMENTS,
                    "{w}×{h} at {ppu}: {gap}"
                );
                previous = points.len();
            }
        }
        assert_eq!(ellipse_segment_count(421.5), 96);
    }

    #[test]
    fn m100_s12_small_shapes_keep_exact_point_count() {
        for size in [20.0, 60.0] {
            let ellipse = shape_contours(ShapeKind::Ellipse, size, size);
            assert_eq!(ellipse[0].len(), 32);
            let rounded = shape_contours(ShapeKind::RoundedRectangle, size, size);
            // Each corner has 12 chords and both endpoints.
            assert_eq!(rounded[0].len(), 4 * 13);
        }
        assert_eq!(ellipse_segment_count(50.0), 32);
        assert_eq!(
            shape_contours(ShapeKind::Ellipse, 843.0, 720.0)[0].len(),
            96
        );
    }

    #[test]
    fn m100_s12_curves_across_shapes_scale_with_detail() {
        for kind in [
            ShapeKind::Donut,
            ShapeKind::Pie,
            ShapeKind::Arc,
            ShapeKind::Cloud,
            ShapeKind::CalloutOval,
            ShapeKind::RoundedRectangle,
            ShapeKind::Heart,
        ] {
            let adjust: &[f32] = if kind == ShapeKind::RoundedRectangle {
                &[0.25]
            } else {
                &[]
            };
            let count = |ppu| {
                let contours = shape_contours_with_detail(kind, 843.0, 720.0, adjust, ppu);
                assert!(
                    contours
                        .iter()
                        .flatten()
                        .all(|&(x, y)| x.is_finite() && y.is_finite())
                );
                let count = contours.iter().map(Vec::len).sum::<usize>();
                assert!(count <= MAX_CIRCLE_SEGMENTS * 7, "{kind:?}: {count}");
                count
            };
            assert!(count(2.0) > count(1.0), "{kind:?}");
            for invalid in [f32::NAN, f32::INFINITY, 0.0, -5.0] {
                assert_eq!(count(invalid), count(1.0));
                assert!(shape_contours_with_detail(kind, invalid, 720.0, adjust, 2.0).is_empty());
            }
            assert_eq!(count(1e9), count(16.0));
            let huge = shape_contours_with_detail(kind, 1e9, 1.0, adjust, 1e9);
            assert!(huge.iter().flatten().count() <= MAX_CIRCLE_SEGMENTS * 7);
            assert!(
                huge.iter()
                    .flatten()
                    .all(|&(x, y)| x.is_finite() && y.is_finite())
            );
        }
    }

    #[test]
    fn m31_11_hostile_geometry_bounds_do_not_panic() {
        let _ = arrow_callout_right(-10.0, -5.0);
        let _ = arrow_callout_right(f32::NAN, 10.0);
        let _ = arrow_right_from(-10.0, -5.0, f32::NAN, 0.5, 0.25);
        let _ = shape_text_rect(ShapeKind::CalloutRightArrow, -10.0, -5.0, &[]);
        let _ = shape_text_rect(ShapeKind::Rectangle, f32::NAN, -5.0, &[f32::NAN]);
        let cleaned = clean_contour(
            vec![(1.0, 2.0), (f32::NAN, 0.0), (5.0, 5.0)],
            -10.0,
            -5.0,
            false,
        );
        assert!(cleaned.iter().all(|(x, y)| x.is_finite() && y.is_finite()));
    }

    fn shapefix_f1_area(contour: &[Pt]) -> f32 {
        let mut sum = 0.0_f64;
        for i in 0..contour.len() {
            let a = contour[i];
            let b = contour[(i + 1) % contour.len()];
            sum += f64::from(a.0) * f64::from(b.1) - f64::from(b.0) * f64::from(a.1);
        }
        (sum.abs() * 0.5) as f32
    }

    fn shapefix_f1_crosses(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
        let orient = |p: Pt, q: Pt, r: Pt| {
            (f64::from(q.0) - f64::from(p.0)) * (f64::from(r.1) - f64::from(p.1))
                - (f64::from(q.1) - f64::from(p.1)) * (f64::from(r.0) - f64::from(p.0))
        };
        let o1 = orient(a, b, c);
        let o2 = orient(a, b, d);
        let o3 = orient(c, d, a);
        let o4 = orient(c, d, b);
        ((o1 > 1e-6 && o2 < -1e-6) || (o1 < -1e-6 && o2 > 1e-6))
            && ((o3 > 1e-6 && o4 < -1e-6) || (o3 < -1e-6 && o4 > 1e-6))
    }

    fn shapefix_f1_has_crossing(contour: &[Pt]) -> bool {
        let n = contour.len();
        if n < 4 {
            return false;
        }
        for i in 0..n {
            for j in (i + 2)..n {
                if i == 0 && j + 1 == n {
                    continue;
                }
                if shapefix_f1_crosses(
                    contour[i],
                    contour[(i + 1) % n],
                    contour[j],
                    contour[(j + 1) % n],
                ) {
                    return true;
                }
            }
        }
        false
    }

    fn shapefix_f1_inside(contours: &[Vec<Pt>], point: Pt) -> bool {
        let mut inside = false;
        for contour in contours {
            let n = contour.len();
            if n < 3 {
                continue;
            }
            let mut j = n - 1;
            for i in 0..n {
                let (xi, yi) = contour[i];
                let (xj, yj) = contour[j];
                if (yi > point.1) != (yj > point.1)
                    && point.0 < (xj - xi) * (point.1 - yi) / (yj - yi) + xi
                {
                    inside = !inside;
                }
                j = i;
            }
        }
        inside
    }

    fn shapefix_f1_flat_run(contour: &[Pt], h: f32) -> bool {
        let n = contour.len();
        if n < 6 {
            return false;
        }
        for on_edge in [0.0_f32, h] {
            let mut run = 0usize;
            for step in 0..=(2 * n) {
                let p = contour[step % n];
                if (p.1 - on_edge).abs() < 1e-4 {
                    run += 1;
                    if run >= 3 {
                        return true;
                    }
                } else {
                    run = 0;
                }
            }
        }
        false
    }

    #[test]
    fn shapefix_f1_hexagon_default_draws_a_hexagon() {
        assert_eq!(adjust_spec(ShapeKind::Hexagon).defaults, &[0.25_f32]);
        let contours = shape_contours(ShapeKind::Hexagon, 100.0, 100.0);
        assert_eq!(contours.len(), 1);
        assert!(contours[0].contains(&(25.0, 0.0)));
        assert!(contours[0].contains(&(75.0, 0.0)));
        assert!(contours[0].contains(&(100.0, 50.0)));
        assert!(shapefix_f1_area(&contours[0]) > 5000.0);
    }

    #[test]
    fn shapefix_f1_trapezoid_does_not_bowtie_at_max() {
        for (w, h) in [(200.0, 160.0), (100.0, 100.0), (60.0, 180.0), (24.0, 24.0)] {
            let max = adjust_spec(ShapeKind::Trapezoid).max;
            let contours = shape_contours_adjusted(ShapeKind::Trapezoid, w, h, max);
            assert_eq!(contours.len(), 1, "{w}x{h}");
            let pts = &contours[0];
            assert!(pts[0].0 <= pts[1].0, "{w}x{h}: top edge reversed {pts:?}");
            assert!(shapefix_f1_area(pts) > 0.0, "{w}x{h}");
            assert!(!shapefix_f1_has_crossing(pts), "{w}x{h}");
        }
    }

    #[test]
    fn shapefix_f1_brackets_have_flat_arms() {
        for kind in [
            ShapeKind::BracketPair,
            ShapeKind::LeftBracket,
            ShapeKind::RightBracket,
        ] {
            for (w, h) in [(200.0, 160.0), (100.0, 100.0), (60.0, 180.0), (300.0, 80.0)] {
                for contour in shape_contours(kind, w, h) {
                    assert!(shapefix_f1_area(&contour) > 0.0, "{kind:?} {w}x{h}");
                    for i in 0..contour.len() {
                        let a = contour[i];
                        let b = contour[(i + 1) % contour.len()];
                        assert!(
                            (a.0 - b.0).abs() < 1e-4 || (a.1 - b.1).abs() < 1e-4,
                            "{kind:?} {w}x{h}: slanted edge {a:?}->{b:?}"
                        );
                    }
                }
            }
            for adj in [adjust_spec(kind).min, adjust_spec(kind).max] {
                for contour in shape_contours_adjusted(kind, 140.0, 140.0, adj) {
                    assert!(shapefix_f1_area(&contour) > 0.0, "{kind:?} {adj:?}");
                }
            }
        }
    }

    #[test]
    fn shapefix_f1_braces_are_single_clean_contours() {
        let sizes = [
            (200.0, 160.0),
            (100.0, 100.0),
            (60.0, 180.0),
            (300.0, 80.0),
            (24.0, 24.0),
            (1000.0, 40.0),
        ];
        for (kind, expected) in [
            (ShapeKind::LeftBrace, 1usize),
            (ShapeKind::RightBrace, 1usize),
            (ShapeKind::BracePair, 2usize),
        ] {
            let mut cases: Vec<Vec<f32>> = vec![Vec::new()];
            let spec = adjust_spec(kind);
            if !spec.min.is_empty() {
                cases.push(spec.min.to_vec());
                cases.push(spec.max.to_vec());
            }
            for (w, h) in sizes {
                for adj in &cases {
                    let contours = shape_contours_adjusted(kind, w, h, adj);
                    assert_eq!(contours.len(), expected, "{kind:?} {w}x{h} {adj:?}");
                    for contour in &contours {
                        assert!(shapefix_f1_area(contour) > 0.0, "{kind:?} {w}x{h}");
                        assert!(
                            !shapefix_f1_has_crossing(contour),
                            "{kind:?} {w}x{h} {adj:?}: crossed"
                        );
                        assert!(
                            !shapefix_f1_flat_run(contour, h),
                            "{kind:?} {w}x{h} {adj:?}: flattened end"
                        );
                        for &(x, y) in contour {
                            assert!(
                                x >= -0.01 && x <= w + 0.01 && y >= -0.01 && y <= h + 0.01,
                                "{kind:?} {w}x{h}: outside ({x},{y})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn shapefix_f1_folded_corner_flap_stays_off_the_page() {
        for (w, h) in [(200.0, 160.0), (100.0, 100.0), (60.0, 180.0), (300.0, 80.0)] {
            for adj in [
                adjust_spec(ShapeKind::FoldedCorner).defaults,
                adjust_spec(ShapeKind::FoldedCorner).min,
                adjust_spec(ShapeKind::FoldedCorner).max,
            ] {
                let contours = shape_contours_adjusted(ShapeKind::FoldedCorner, w, h, adj);
                assert_eq!(contours.len(), 2, "{w}x{h} {adj:?}");
                let page = &contours[0];
                let flap = &contours[1];
                assert!(shapefix_f1_area(flap) > 0.0, "{w}x{h} {adj:?}");
                let fold = (w.min(h) * adj[0]).min(w * 0.45).min(h * 0.45);
                let (ax, ay) = flap[0];
                let (bx, by) = flap[1];
                let (qx, qy) = flap[2];
                let base = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
                let height = ((qx - ax) * (by - ay) - (qy - ay) * (bx - ax)).abs() / base;
                assert!(
                    height >= fold * 0.22,
                    "{w}x{h} {adj:?}: flap is a sliver (height {height}, fold {fold})"
                );
                for i in 0..flap.len() {
                    for j in 0..page.len() {
                        assert!(
                            !shapefix_f1_crosses(
                                flap[i],
                                flap[(i + 1) % flap.len()],
                                page[j],
                                page[(j + 1) % page.len()],
                            ),
                            "{w}x{h} {adj:?}: flap edge crosses page"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn shapefix_f1_teardrop_scales_with_the_frame() {
        for (w, h) in [(200.0, 100.0), (100.0, 200.0), (180.0, 90.0), (76.0, 152.0)] {
            let contours = shape_contours(ShapeKind::Teardrop, w, h);
            assert_eq!(contours.len(), 1, "{w}x{h}");
            let pts = &contours[0];
            assert!(pts.contains(&(w, 0.0)), "{w}x{h}: tip missing");
            let min_x = pts.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            let max_x = pts.iter().map(|p| p.0).fold(f32::MIN, f32::max);
            let min_y = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            let max_y = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
            assert!(
                max_x - min_x >= w * 0.85,
                "{w}x{h}: body too narrow {}",
                max_x - min_x
            );
            assert!(
                max_y - min_y >= h * 0.85,
                "{w}x{h}: body too short {}",
                max_y - min_y
            );
            assert!(!shapefix_f1_has_crossing(pts), "{w}x{h}");
        }
    }

    #[test]
    fn shapefix_f1_angle_shapes_are_never_empty_or_crossed() {
        let sizes = [
            (200.0, 160.0),
            (100.0, 100.0),
            (60.0, 180.0),
            (300.0, 80.0),
            (24.0, 24.0),
            (1000.0, 40.0),
        ];
        for kind in [
            ShapeKind::Pie,
            ShapeKind::Chord,
            ShapeKind::Arc,
            ShapeKind::BlockArc,
        ] {
            let spec = adjust_spec(kind);
            let mut cases: Vec<Vec<f32>> = vec![Vec::new(), spec.min.to_vec(), spec.max.to_vec()];
            for i in 0..spec.count() {
                let mut at_min = spec.defaults.to_vec();
                at_min[i] = spec.min[i];
                cases.push(at_min);
                let mut at_max = spec.defaults.to_vec();
                at_max[i] = spec.max[i];
                cases.push(at_max);
            }
            for (w, h) in sizes {
                for adj in &cases {
                    let contours = shape_contours_adjusted(kind, w, h, adj);
                    assert!(!contours.is_empty(), "{kind:?} {w}x{h} {adj:?}: empty");
                    let total: f32 = contours.iter().map(|c| shapefix_f1_area(c)).sum();
                    assert!(total > 0.0, "{kind:?} {w}x{h} {adj:?}: zero area");
                    for contour in &contours {
                        assert!(contour.len() >= 3, "{kind:?} {w}x{h} {adj:?}: tiny contour");
                        assert!(
                            !shapefix_f1_has_crossing(contour),
                            "{kind:?} {w}x{h} {adj:?}: crossed"
                        );
                        for &(x, y) in contour {
                            assert!(
                                x >= -0.01 && x <= w + 0.01 && y >= -0.01 && y <= h + 0.01,
                                "{kind:?} {w}x{h} {adj:?}: outside ({x},{y})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn shapefix_f1_can_is_valid_at_both_extremes() {
        let sizes: [(f32, f32); 6] = [
            (200.0, 160.0),
            (100.0, 100.0),
            (60.0, 180.0),
            (300.0, 80.0),
            (24.0, 24.0),
            (1000.0, 40.0),
        ];
        for (w, h) in sizes {
            let d: f32 = w.min(h);
            for adj in [
                adjust_spec(ShapeKind::Can).min,
                adjust_spec(ShapeKind::Can).max,
                adjust_spec(ShapeKind::Can).defaults,
            ] {
                let contours = shape_contours_adjusted(ShapeKind::Can, w, h, adj);
                assert_eq!(contours.len(), 2, "{w}x{h} {adj:?}");
                for contour in &contours {
                    assert!(
                        !shapefix_f1_has_crossing(contour),
                        "{w}x{h} {adj:?}: crossed"
                    );
                    for &(x, y) in contour {
                        assert!(
                            x >= -0.01 && x <= w + 0.01 && y >= -0.01 && y <= h + 0.01,
                            "{w}x{h}: outside ({x},{y})"
                        );
                    }
                }
                let lid_min_y = contours[0].iter().map(|p| p.1).fold(f32::MAX, f32::min);
                let lid_max_y = contours[0].iter().map(|p| p.1).fold(f32::MIN, f32::max);
                let lid_h = lid_max_y - lid_min_y;
                if adj == adjust_spec(ShapeKind::Can).max {
                    assert!(lid_h <= h * 0.61, "{w}x{h}: lid too tall {lid_h}");
                }
                if adj == adjust_spec(ShapeKind::Can).min {
                    assert!(lid_h >= d * 0.05, "{w}x{h}: lid vanished {lid_h}");
                }
            }
        }
    }

    #[test]
    fn shapefix_f1_bevel_miters_meet_at_the_corners() {
        for (w, h) in [
            (200.0, 160.0),
            (100.0, 100.0),
            (60.0, 180.0),
            (1000.0, 40.0),
        ] {
            for adj in [
                adjust_spec(ShapeKind::Bevel).defaults,
                adjust_spec(ShapeKind::Bevel).min,
                adjust_spec(ShapeKind::Bevel).max,
            ] {
                let contours = shape_contours_adjusted(ShapeKind::Bevel, w, h, adj);
                assert!(!contours.is_empty(), "{w}x{h} {adj:?}");
                for contour in &contours {
                    assert!(shapefix_f1_area(contour) > 0.0, "{w}x{h} {adj:?}");
                    assert!(
                        !shapefix_f1_has_crossing(contour),
                        "{w}x{h} {adj:?}: crossed"
                    );
                }
                // Adjacent bands share their mitre edges exactly (the
                // f6 redraw), so points on a shared seam appear in both
                // contours; interiors must still stay disjoint.
                let near_corner = |corner: Pt| {
                    contours.iter().flatten().any(|p| {
                        (p.0 - corner.0).powi(2) + (p.1 - corner.1).powi(2)
                            <= (w.min(h) * 0.03).powi(2)
                    })
                };
                assert!(
                    near_corner((0.0, 0.0))
                        && near_corner((w, 0.0))
                        && near_corner((w, h))
                        && near_corner((0.0, h)),
                    "{w}x{h} {adj:?}: a band stops short of a frame corner"
                );
                let centre = &contours[0];
                let cw = centre.iter().map(|p| p.0).fold(f32::MIN, f32::max)
                    - centre.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                let ch = centre.iter().map(|p| p.1).fold(f32::MIN, f32::max)
                    - centre.iter().map(|p| p.1).fold(f32::MAX, f32::min);
                assert!(
                    cw >= w * 0.10 - 0.01 && ch >= h * 0.10 - 0.01,
                    "{w}x{h} {adj:?}: centre panel {cw}x{ch} under 10% of the frame"
                );
            }
        }
    }

    #[test]
    fn shapefix_f2_arrow_callouts_are_single_silhouettes() {
        let sizes = [
            (200.0, 160.0),
            (100.0, 100.0),
            (60.0, 180.0),
            (300.0, 80.0),
            (24.0, 24.0),
            (1000.0, 40.0),
        ];
        for (kind, tips) in [
            (ShapeKind::CalloutRightArrow, vec![(1.0, 0.5)]),
            (ShapeKind::CalloutLeftArrow, vec![(0.0, 0.5)]),
            (ShapeKind::CalloutDownArrow, vec![(0.5, 1.0)]),
            (ShapeKind::CalloutUpArrow, vec![(0.5, 0.0)]),
            (
                ShapeKind::CalloutLeftRightArrow,
                vec![(0.0, 0.5), (1.0, 0.5)],
            ),
            (
                ShapeKind::CalloutQuadArrow,
                vec![(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)],
            ),
        ] {
            for (w, h) in sizes {
                let contours = shape_contours(kind, w, h);
                assert_eq!(contours.len(), 1, "{kind:?} {w}x{h}: not one silhouette");
                let contour = &contours[0];
                assert!(
                    shapefix_f1_area(contour) > 0.0,
                    "{kind:?} {w}x{h}: zero area"
                );
                assert!(
                    !shapefix_f1_has_crossing(contour),
                    "{kind:?} {w}x{h}: crossed"
                );
                assert!(
                    !shapefix_f1_flat_run(contour, h),
                    "{kind:?} {w}x{h}: flattened end"
                );
                for &(x, y) in contour {
                    assert!(
                        x >= -0.01 && x <= w + 0.01 && y >= -0.01 && y <= h + 0.01,
                        "{kind:?} {w}x{h}: outside ({x},{y})"
                    );
                }
                for &(fx, fy) in &tips {
                    assert!(
                        contour.contains(&(w * fx, h * fy)),
                        "{kind:?} {w}x{h}: tip ({fx},{fy}) missing"
                    );
                }
                // The text rectangle sits inside the box at every size.
                let (tx, ty, tw, th) = shape_text_rect(kind, w, h, &[]);
                assert!(tw > 0.0 && th > 0.0, "{kind:?} {w}x{h}: empty text rect");
                let inset = 2.0_f32.min(tw * 0.25).min(th * 0.25);
                for corner in [
                    (tx + inset, ty + inset),
                    (tx + tw - inset, ty + inset),
                    (tx + tw - inset, ty + th - inset),
                    (tx + inset, ty + th - inset),
                    (tx + tw * 0.5, ty + th * 0.5),
                ] {
                    assert!(
                        shapefix_f1_inside(&contours, corner),
                        "{kind:?} {w}x{h}: text point {corner:?} outside the box"
                    );
                }
            }
        }
    }

    #[test]
    fn shapefix_f2_line_callouts_never_cross_or_vanish() {
        let sizes = [
            (200.0, 160.0),
            (100.0, 100.0),
            (60.0, 180.0),
            (300.0, 80.0),
            (24.0, 24.0),
            (1000.0, 40.0),
        ];
        assert!(
            callout_line_thickness(140.0, 140.0) <= 2.5,
            "leader band is too thick to read as a line"
        );
        for kind in [
            ShapeKind::CalloutLine,
            ShapeKind::CalloutLineBent,
            ShapeKind::CalloutLineDoubleBent,
        ] {
            let spec = adjust_spec(kind);
            let mut cases: Vec<Vec<f32>> = vec![Vec::new(), spec.min.to_vec(), spec.max.to_vec()];
            for value in [-2.0_f32, 3.0_f32, 0.5] {
                cases.push(vec![value; spec.count()]);
            }
            for i in 0..spec.count() {
                let mut at_min = spec.defaults.to_vec();
                at_min[i] = spec.min[i];
                cases.push(at_min);
                let mut at_max = spec.defaults.to_vec();
                at_max[i] = spec.max[i];
                cases.push(at_max);
            }
            for (w, h) in sizes {
                for adj in &cases {
                    let contours = shape_contours_adjusted(kind, w, h, adj);
                    assert!(
                        contours.len() >= 2,
                        "{kind:?} {w}x{h} {adj:?}: leader vanished ({contours:?})"
                    );
                    let total: f32 = contours.iter().map(|c| shapefix_f1_area(c)).sum();
                    let box_area = w * h * 0.7;
                    assert!(
                        total > box_area,
                        "{kind:?} {w}x{h} {adj:?}: leader adds no area"
                    );
                    for contour in &contours {
                        assert!(
                            shapefix_f1_area(contour) > 0.0,
                            "{kind:?} {w}x{h} {adj:?}: zero-area contour"
                        );
                        assert!(
                            !shapefix_f1_has_crossing(contour),
                            "{kind:?} {w}x{h} {adj:?}: crossed contour {contour:?}"
                        );
                        assert!(
                            !shapefix_f1_flat_run(contour, h),
                            "{kind:?} {w}x{h} {adj:?}: flattened contour"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn shapefix_f2_double_arrow_shaft_stays_inside_the_head() {
        let sizes = [
            (200.0, 160.0),
            (100.0, 100.0),
            (60.0, 180.0),
            (300.0, 80.0),
            (24.0, 24.0),
            (1000.0, 40.0),
        ];
        for kind in [ShapeKind::ArrowLeftRight, ShapeKind::ArrowUpDown] {
            let spec = adjust_spec(kind);
            let mut cases: Vec<Vec<f32>> = vec![Vec::new(), spec.min.to_vec(), spec.max.to_vec()];
            for i in 0..spec.count() {
                let mut at_max = spec.defaults.to_vec();
                at_max[i] = spec.max[i];
                cases.push(at_max);
            }
            // The report's fin case: longest head together with thickest shaft.
            cases.push(vec![spec.max[0], spec.max[1]]);
            for (w, h) in sizes {
                for adj in &cases {
                    let contours = shape_contours_adjusted(kind, w, h, adj);
                    assert_eq!(contours.len(), 1, "{kind:?} {w}x{h} {adj:?}");
                    let contour = &contours[0];
                    assert!(shapefix_f1_area(contour) > 0.0, "{kind:?} {w}x{h} {adj:?}");
                    assert!(
                        !shapefix_f1_has_crossing(contour),
                        "{kind:?} {w}x{h} {adj:?}: crossed"
                    );
                    if kind == ShapeKind::ArrowLeftRight {
                        let widest_shaft = contour
                            .iter()
                            .filter(|&&(x, y)| x > 0.01 && x < w - 0.01 && y > 0.01 && y < h - 0.01)
                            .map(|&(_, y)| (y - h * 0.5).abs())
                            .fold(0.0_f32, f32::max);
                        assert!(
                            widest_shaft <= h * 0.40 + 0.01,
                            "{kind:?} {w}x{h} {adj:?}: shaft half {widest_shaft} swells past head"
                        );
                        let head_bases: Vec<f32> = contour
                            .iter()
                            .filter(|&&(_, y)| y == 0.0)
                            .map(|&(x, _)| x)
                            .collect();
                        assert_eq!(head_bases.len(), 2, "{kind:?} {w}x{h} {adj:?}");
                        let gap = head_bases.iter().copied().fold(f32::MIN, f32::max)
                            - head_bases.iter().copied().fold(f32::MAX, f32::min);
                        assert!(
                            gap >= w * 0.19,
                            "{kind:?} {w}x{h} {adj:?}: heads nearly collide (gap {gap})"
                        );
                    } else {
                        let widest_shaft = contour
                            .iter()
                            .filter(|&&(x, y)| y > 0.01 && y < h - 0.01 && x > 0.01 && x < w - 0.01)
                            .map(|&(x, _)| (x - w * 0.5).abs())
                            .fold(0.0_f32, f32::max);
                        assert!(
                            widest_shaft <= w * 0.40 + 0.01,
                            "{kind:?} {w}x{h} {adj:?}: shaft half {widest_shaft} swells past head"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn shapefix_f2_striped_arrow_gaps_stay_open() {
        for (w, h) in [
            (200.0, 160.0),
            (100.0, 100.0),
            (60.0, 180.0),
            (300.0, 80.0),
            (24.0, 24.0),
            (1000.0, 40.0),
        ] {
            let contours = shape_contours(ShapeKind::ArrowStripedRight, w, h);
            assert_eq!(contours.len(), 3, "{w}x{h}");
            let mut spans: Vec<(f32, f32)> = contours
                .iter()
                .map(|contour| {
                    let min_x = contour.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                    let max_x = contour.iter().map(|p| p.0).fold(f32::MIN, f32::max);
                    (min_x, max_x)
                })
                .collect();
            spans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let d = w.min(h);
            for pair in spans.windows(2) {
                if let [first, second] = pair {
                    let gap = second.0 - first.1;
                    assert!(gap >= d * 0.06, "{w}x{h}: stripe gap {gap} too narrow");
                }
            }
            for contour in &contours {
                assert!(shapefix_f1_area(contour) > 0.0, "{w}x{h}");
                assert!(!shapefix_f1_has_crossing(contour), "{w}x{h}");
            }
        }
    }

    #[test]
    fn shapefix_f1_pie_text_rect_sits_in_the_default_wedge() {
        for (w, h) in [(200.0, 160.0), (100.0, 100.0)] {
            let contours = shape_contours(ShapeKind::Pie, w, h);
            let (tx, ty, tw, th) = shape_text_rect(ShapeKind::Pie, w, h, &[]);
            let centre = (tx + tw * 0.5, ty + th * 0.5);
            assert!(
                shapefix_f1_inside(&contours, centre),
                "{w}x{h}: text centre outside pie"
            );
            for corner in [
                (tx + 2.0, ty + 2.0),
                (tx + tw - 2.0, ty + 2.0),
                (tx + tw - 2.0, ty + th - 2.0),
                (tx + 2.0, ty + th - 2.0),
            ] {
                assert!(
                    shapefix_f1_inside(&contours, corner),
                    "{w}x{h}: text corner {corner:?} outside pie"
                );
            }
        }
    }

    const SHAPEFIX_F3_SIZES: [(f32, f32); 6] = [
        (200.0, 160.0),
        (100.0, 100.0),
        (60.0, 180.0),
        (300.0, 80.0),
        (24.0, 24.0),
        (1000.0, 40.0),
    ];

    fn shapefix_f3_check_kinds(kinds: &[ShapeKind]) {
        for &kind in kinds {
            for (w, h) in SHAPEFIX_F3_SIZES {
                let contours = shape_contours(kind, w, h);
                assert!(!contours.is_empty(), "{kind:?} {w}x{h}: empty");
                for contour in &contours {
                    assert!(
                        shapefix_f1_area(contour) > 0.0,
                        "{kind:?} {w}x{h}: zero area"
                    );
                    assert!(
                        !shapefix_f1_has_crossing(contour),
                        "{kind:?} {w}x{h}: crossed"
                    );
                    for &(x, y) in contour {
                        assert!(
                            x >= -0.01 && x <= w + 0.01 && y >= -0.01 && y <= h + 0.01,
                            "{kind:?} {w}x{h}: outside ({x},{y})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn shapefix_f3_ribbons_are_single_clean_silhouettes() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            for kind in [
                ShapeKind::RibbonUp,
                ShapeKind::RibbonDown,
                ShapeKind::CurvedRibbonUp,
                ShapeKind::CurvedRibbonDown,
            ] {
                let contours = shape_contours(kind, w, h);
                assert_eq!(contours.len(), 1, "{kind:?} {w}x{h}: not one silhouette");
            }
            // The straight ribbons carry their panel corners and tail notches.
            let up = shape_contours(ShapeKind::RibbonUp, w, h);
            for point in [
                (w * 0.24, h * 0.22),
                (w * 0.76, h * 0.22),
                (w * 0.07, h * 0.72),
                (w * 0.93, h * 0.72),
            ] {
                assert!(
                    up[0].contains(&point),
                    "RibbonUp {w}x{h}: missing {point:?}"
                );
            }
            let down = shape_contours(ShapeKind::RibbonDown, w, h);
            assert!(
                down[0]
                    .iter()
                    .any(|&p| (p.0 - w * 0.24).abs() < 0.01 && (p.1 - h * 0.78).abs() < 0.01),
                "RibbonDown {w}x{h}: panel corner missing"
            );
            // The curved up ribbon peaks in the middle.
            let curved = shape_contours(ShapeKind::CurvedRibbonUp, w, h);
            let peak = curved[0]
                .iter()
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            if let Some(&(px, _)) = peak {
                assert!(
                    px > w * 0.30 && px < w * 0.70,
                    "CurvedRibbonUp {w}x{h}: peak at x={px}"
                );
            }
            // The bend must not pile subdivided points along the frame's
            // left or right edge: each outer edge carries its two ends only.
            for kind in [ShapeKind::CurvedRibbonUp, ShapeKind::CurvedRibbonDown] {
                let contours = shape_contours(kind, w, h);
                let on_left = contours[0].iter().filter(|&&(x, _)| x.abs() < 1e-4).count();
                let on_right = contours[0]
                    .iter()
                    .filter(|&&(x, _)| (x - w).abs() < 1e-4)
                    .count();
                assert!(
                    on_left <= 2 && on_right <= 2,
                    "{kind:?} {w}x{h}: {on_left} pts on left edge, {on_right} on right"
                );
            }
        }
        shapefix_f3_check_kinds(&[
            ShapeKind::RibbonUp,
            ShapeKind::RibbonDown,
            ShapeKind::CurvedRibbonUp,
            ShapeKind::CurvedRibbonDown,
        ]);
    }

    #[test]
    fn shapefix_f3_trophy_cup_stem_and_base_join() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let contours = shape_contours(ShapeKind::Trophy, w, h);
            // Body, two ears, two handle holes.
            assert_eq!(contours.len(), 5, "{w}x{h}");
            let body = &contours[0];
            for point in [
                (w * 0.5, h * 0.12),
                (w * 0.5, h * 0.63),
                (w * 0.5, h * 0.84),
            ] {
                assert!(
                    shapefix_f1_inside(std::slice::from_ref(body), point),
                    "{w}x{h}: body point {point:?} outside the cup/stem/base silhouette"
                );
            }
            // Each ear meets the body at two shared cup-edge points.
            for (ear, is_left) in [(&contours[1], true), (&contours[3], false)] {
                let shared = ear
                    .iter()
                    .filter(|&&point| {
                        body.iter()
                            .any(|&b| (b.0 - point.0).powi(2) + (b.1 - point.1).powi(2) <= 0.04)
                    })
                    .count();
                assert!(shared >= 2, "{w}x{h}: ear meets cup at {shared} points");
                if is_left {
                    let ear_min_x = ear.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                    assert!(ear_min_x < w * 0.20, "{w}x{h}: ear does not bulge out");
                } else {
                    let ear_max_x = ear.iter().map(|p| p.0).fold(f32::MIN, f32::max);
                    assert!(ear_max_x > w * 0.80, "{w}x{h}: ear does not bulge out");
                }
            }
        }
        shapefix_f3_check_kinds(&[ShapeKind::Trophy]);
    }

    #[test]
    fn shapefix_f3_thumbs_up_is_one_hand_silhouette() {
        // The f6 redraw sizes the hand from the smaller frame side and
        // centres it, so the probe points are taken inside that box.
        for (w, h) in SHAPEFIX_F3_SIZES {
            let d = w.min(h);
            let ox = (w - d) * 0.5;
            let oy = (h - d) * 0.5;
            let contours = shape_contours(ShapeKind::ThumbsUp, w, h);
            assert_eq!(
                contours.len(),
                1,
                "{w}x{h}: fist, cuff and slots are separate"
            );
            let hand = &contours[0];
            let min_y = hand.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            let min_x = hand.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            assert!(
                min_y <= oy + d * 0.10,
                "{w}x{h}: thumb tip too low ({min_y})"
            );
            assert!(
                min_x <= ox + d * 0.12,
                "{w}x{h}: cuff missing (min_x {min_x})"
            );
            assert!(
                shapefix_f1_inside(&contours, (ox + d * 0.44, oy + d * 0.16)),
                "{w}x{h}: thumb interior empty"
            );
            assert!(
                shapefix_f1_inside(&contours, (ox + d * 0.65, oy + d * 0.65)),
                "{w}x{h}: fist interior empty"
            );
        }
    }

    #[test]
    fn shapefix_f3_medal_straps_meet_the_disc() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let contours = shape_contours(ShapeKind::Medal, w, h);
            assert_eq!(contours.len(), 4, "{w}x{h}");
            let disc = &contours[2];
            let r = (disc.iter().map(|p| p.0).fold(f32::MIN, f32::max)
                - disc.iter().map(|p| p.0).fold(f32::MAX, f32::min))
                * 0.5;
            assert!(r > 0.0, "{w}x{h}");
            for strap in [&contours[0], &contours[1]] {
                let mut on_rim = 0usize;
                for &(x, y) in strap.iter().filter(|&&(_, y)| y > 0.01) {
                    let dist = ((x - w * 0.5).powi(2) + (y - h * 0.58).powi(2)).sqrt();
                    assert!(
                        dist >= r * 0.96 && dist <= r * 1.04,
                        "{w}x{h}: strap point ({x},{y}) at {dist} from centre, rim {r}"
                    );
                    on_rim += 1;
                }
                assert!(on_rim >= 3, "{w}x{h}: strap never reaches the disc");
            }
        }
        shapefix_f3_check_kinds(&[ShapeKind::Medal]);
    }

    #[test]
    fn shapefix_f3_lock_shackle_sits_on_the_body() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let d = w.min(h);
            let contours = shape_contours(ShapeKind::Lock, w, h);
            // Shackle, body, and one keyhole contour.
            assert_eq!(contours.len(), 3, "{w}x{h}");
            let shackle_max_y = contours[0].iter().map(|p| p.1).fold(f32::MIN, f32::max);
            let body_min_y = contours[1].iter().map(|p| p.1).fold(f32::MAX, f32::min);
            assert!(
                (body_min_y - shackle_max_y).abs() <= d * 0.02,
                "{w}x{h}: shackle ends at {shackle_max_y}, body top {body_min_y}"
            );
            let keyhole = &contours[2];
            let key_h = keyhole.iter().map(|p| p.1).fold(f32::MIN, f32::max)
                - keyhole.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            let key_w = keyhole.iter().map(|p| p.0).fold(f32::MIN, f32::max)
                - keyhole.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            assert!(
                key_h > key_w * 1.4,
                "{w}x{h}: keyhole is not one round-top slot ({key_w}x{key_h})"
            );
        }
        shapefix_f3_check_kinds(&[ShapeKind::Lock]);
    }

    #[test]
    fn shapefix_f3_lightbulb_is_centred_in_a_tall_frame() {
        for (w, h) in [(76.0, 152.0), (60.0, 180.0), (140.0, 140.0), (180.0, 90.0)] {
            let contours = shape_contours(ShapeKind::Lightbulb, w, h);
            let points: Vec<Pt> = contours.iter().flatten().copied().collect();
            let min_y = points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            let max_y = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
            assert!(
                max_y - min_y >= w.min(h) * 0.85,
                "{w}x{h}: bulb assembly spans only {}",
                max_y - min_y
            );
            assert!(
                ((min_y + max_y) * 0.5 - h * 0.5).abs() <= h * 0.07,
                "{w}x{h}: bulb off-centre ({}..{max_y})",
                min_y
            );
        }
        shapefix_f3_check_kinds(&[ShapeKind::Lightbulb]);
    }

    #[test]
    fn shapefix_f3_graduation_tassel_hangs_clear_of_the_board() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let contours = shape_contours(ShapeKind::GraduationCap, w, h);
            assert_eq!(contours.len(), 3, "{w}x{h}: board, band, one tassel");
            // The board's lower-right edge runs from (0.97w, 0.34h) to
            // (0.5w, 0.58h); every tassel point must lie on or below it.
            for &(x, y) in &contours[2] {
                let edge_y = h * 0.34 + h * 0.24 * ((w * 0.97 - x) / (w * 0.47));
                assert!(
                    y >= edge_y - h * 0.01,
                    "{w}x{h}: tassel point ({x},{y}) crosses the board edge ({edge_y})"
                );
            }
            let bobble_top = contours[2].iter().map(|p| p.1).fold(f32::MAX, f32::min);
            assert!(bobble_top <= h * 0.40, "{w}x{h}: tassel barely hangs");
        }
        shapefix_f3_check_kinds(&[ShapeKind::GraduationCap]);
    }

    #[test]
    fn shapefix_f3_action_sound_waves_clear_the_speaker() {
        let sizes: [(f32, f32); 4] = [(76.0, 152.0), (140.0, 140.0), (24.0, 24.0), (300.0, 80.0)];
        for (w, h) in sizes {
            let s = w.min(h) * 0.62;
            let contours = shape_contours(ShapeKind::ActionSound, w, h);
            assert_eq!(contours.len(), 4, "{w}x{h}: base, speaker, two waves");
            let speaker_max_x = contours[1].iter().map(|p| p.0).fold(f32::MIN, f32::max);
            let wave1_min_x = contours[2].iter().map(|p| p.0).fold(f32::MAX, f32::min);
            let wave2_min_x = contours[3].iter().map(|p| p.0).fold(f32::MAX, f32::min);
            assert!(
                wave1_min_x - speaker_max_x >= s * 0.065,
                "{w}x{h}: wave fuses with speaker (gap {})",
                wave1_min_x - speaker_max_x
            );
            assert!(
                wave2_min_x - wave1_min_x >= s * 0.06,
                "{w}x{h}: waves fuse together (gap {})",
                wave2_min_x - wave1_min_x
            );
        }
        shapefix_f3_check_kinds(&[ShapeKind::ActionSound]);
    }

    #[test]
    fn shapefix_f3_action_movie_sprockets_stay_visible() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let s = w.min(h) * 0.62;
            let contours = shape_contours(ShapeKind::ActionMovie, w, h);
            assert_eq!(contours.len(), 8, "{w}x{h}: base, strip, six sprockets");
            for sprocket in &contours[2..] {
                let sw = sprocket.iter().map(|p| p.0).fold(f32::MIN, f32::max)
                    - sprocket.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                let sh = sprocket.iter().map(|p| p.1).fold(f32::MIN, f32::max)
                    - sprocket.iter().map(|p| p.1).fold(f32::MAX, f32::min);
                assert!(
                    sw >= s * 0.15 && sh >= s * 0.15,
                    "{w}x{h}: sprocket {sw}x{sh} too small to survive an outline"
                );
            }
        }
        shapefix_f3_check_kinds(&[ShapeKind::ActionMovie]);
    }

    #[test]
    fn shapefix_f3_flow_direct_access_is_a_horizontal_cylinder() {
        // The f6 redraw: a body plus a full elliptical face on the right
        // sharing the face's left arc, instead of a straight right edge
        // with a floating rim crescent inside it.
        for (w, h) in SHAPEFIX_F3_SIZES {
            let contours = shape_contours(ShapeKind::FlowDirectAccess, w, h);
            assert_eq!(contours.len(), 2, "{w}x{h}: body and face");
            let face = &contours[1];
            let face_max_x = face.iter().map(|p| p.0).fold(f32::MIN, f32::max);
            let face_min_x = face.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            assert!(
                (face_max_x - w).abs() <= 0.01,
                "{w}x{h}: face never curves out to the right edge ({face_max_x})"
            );
            assert!(
                face_min_x < face_max_x - w.min(h) * 0.1,
                "{w}x{h}: face is a sliver ({face_min_x}..{face_max_x})"
            );
            assert!(
                face.iter()
                    .any(|&(x, y)| (y - h * 0.5).abs() < 0.01 && x > w - 0.01),
                "{w}x{h}: face has no rightmost point at mid-height"
            );
            let top_span = contours[0]
                .iter()
                .filter(|&&(_, y)| y.abs() < 1e-4)
                .map(|&(x, _)| x)
                .fold(f32::MIN, f32::max)
                - contours[0]
                    .iter()
                    .filter(|&&(_, y)| y.abs() < 1e-4)
                    .map(|&(x, _)| x)
                    .fold(f32::MAX, f32::min);
            assert!(
                top_span >= w * 0.4,
                "{w}x{h}: top straight side only {top_span}"
            );
        }
    }

    #[test]
    fn shapefix_f3_flow_stored_data_has_no_flat_top_run() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let contours = shape_contours(ShapeKind::FlowStoredData, w, h);
            assert_eq!(contours.len(), 1, "{w}x{h}");
            assert!(
                !shapefix_f1_flat_run(&contours[0], h),
                "{w}x{h}: flat run along a frame edge"
            );
        }
        shapefix_f3_check_kinds(&[ShapeKind::FlowStoredData]);
    }

    #[test]
    fn shapefix_f3_collate_and_sort_meet_at_the_centre() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let collate = shape_contours(ShapeKind::FlowCollate, w, h);
            assert_eq!(collate.len(), 2, "{w}x{h}");
            for triangle in &collate {
                assert!(
                    triangle.contains(&(w * 0.5, h * 0.5)),
                    "FlowCollate {w}x{h}: triangles do not meet at the centre point"
                );
            }
            let sort = shape_contours(ShapeKind::FlowSort, w, h);
            assert_eq!(sort.len(), 2, "{w}x{h}");
            for triangle in &sort {
                assert!(
                    triangle.contains(&(0.0, h * 0.5)) && triangle.contains(&(w, h * 0.5)),
                    "FlowSort {w}x{h}: triangles do not share the middle bar"
                );
            }
        }
    }

    #[test]
    fn shapefix_f3_location_pin_hole_is_round() {
        for (w, h) in [(140.0, 140.0), (60.0, 180.0), (300.0, 80.0), (200.0, 160.0)] {
            let contours = shape_contours(ShapeKind::LocationPin, w, h);
            let empty: Vec<Pt> = Vec::new();
            let hole = contours.last().unwrap_or(&empty);
            assert!(!hole.is_empty(), "{w}x{h}: hole missing");
            let bw = hole.iter().map(|p| p.0).fold(f32::MIN, f32::max)
                - hole.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            let bh = hole.iter().map(|p| p.1).fold(f32::MIN, f32::max)
                - hole.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            assert!(
                (bw - bh).abs() <= bw * 0.03,
                "{w}x{h}: hole is {bw}x{bh}, not round"
            );
        }
        shapefix_f3_check_kinds(&[ShapeKind::LocationPin]);
    }

    #[test]
    fn shapefix_f4_text_rects_sit_inside_the_filled_body() {
        // Every kind whose text rect this step owns, plus the hexagon
        // (redrawn in f1, which left its old full-frame rect hanging over
        // the cut corners) and the kinds whose rects f3 set, checked the
        // same way so a later geometry change cannot strand them either.
        // Frame and Donut are intentionally centred on their hole and are
        // not in the list.
        let kinds = [
            ShapeKind::RightTriangle,
            ShapeKind::Cube,
            ShapeKind::LightningBolt,
            ShapeKind::ArrowUp,
            ShapeKind::ArrowDown,
            ShapeKind::ArrowQuad,
            ShapeKind::ArrowBent,
            ShapeKind::ArrowUTurn,
            ShapeKind::ArrowCircular,
            ShapeKind::ArrowCurvedRight,
            ShapeKind::ArrowCurvedLeft,
            ShapeKind::ArrowCurvedUp,
            ShapeKind::ArrowCurvedDown,
            ShapeKind::ThoughtBubble,
            ShapeKind::SpeechBubble,
            ShapeKind::CalloutCloud,
            ShapeKind::HalfFrame,
            ShapeKind::Corner,
            ShapeKind::Moon,
            ShapeKind::Star4,
            ShapeKind::Explosion1,
            ShapeKind::Person,
            ShapeKind::Lightbulb,
            ShapeKind::Lock,
            ShapeKind::GraduationCap,
            ShapeKind::Pie,
            ShapeKind::Arc,
            ShapeKind::Hexagon,
            ShapeKind::RibbonUp,
            ShapeKind::RibbonDown,
            ShapeKind::CurvedRibbonUp,
            ShapeKind::CurvedRibbonDown,
            ShapeKind::Trophy,
            ShapeKind::Medal,
            ShapeKind::ThumbsUp,
            ShapeKind::LocationPin,
            ShapeKind::FlowCollate,
            ShapeKind::FlowSort,
            ShapeKind::FlowStoredData,
            ShapeKind::FlowDirectAccess,
        ];
        // Relaxed for f5: the usable-width floor (see
        // `shapefix_f5_text_rect_floor`) can be wider than a shaft or
        // waist, so only the rect's centre must sit in the filled
        // body, unless the shape is on the centre-on-frame list:
        // shapes too thin to hold words in their band, plus the
        // collate and sort symbols, whose text is centred on the
        // whole frame across their meeting point or shared bar.
        let centred_on_frame = [
            ShapeKind::Arc,
            ShapeKind::LightningBolt,
            ShapeKind::ArrowBent,
            ShapeKind::ArrowUTurn,
            ShapeKind::ArrowCircular,
            ShapeKind::ArrowCurvedRight,
            ShapeKind::ArrowCurvedLeft,
            ShapeKind::ArrowCurvedUp,
            ShapeKind::ArrowCurvedDown,
            ShapeKind::HalfFrame,
            ShapeKind::Corner,
            ShapeKind::FlowCollate,
            ShapeKind::FlowSort,
        ];
        let mut failures: Vec<String> = Vec::new();
        for &kind in &kinds {
            for (w, h) in [(140.0, 140.0), (180.0, 90.0), (76.0, 152.0)] {
                let contours = shape_contours(kind, w, h);
                let (tx, ty, tw, th) = shape_text_rect(kind, w, h, &[]);
                if tw <= 0.0 || th <= 0.0 {
                    failures.push(format!("{kind:?} {w}x{h}: empty text rect"));
                    continue;
                }
                let centre = (tx + tw * 0.5, ty + th * 0.5);
                if !centred_on_frame.contains(&kind) && !shapefix_f1_inside(&contours, centre) {
                    failures.push(format!(
                        "{kind:?} {w}x{h}: centre ({:.1},{:.1}) outside the filled body \
                         (rect {tx:.1},{ty:.1},{tw:.1},{th:.1})",
                        centre.0, centre.1
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "text rects off the body:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn shapefix_f3_text_rects_sit_on_the_body() {
        let kinds = [
            ShapeKind::RibbonUp,
            ShapeKind::RibbonDown,
            ShapeKind::CurvedRibbonUp,
            ShapeKind::CurvedRibbonDown,
            ShapeKind::Lightbulb,
            ShapeKind::Lock,
            ShapeKind::GraduationCap,
            ShapeKind::Trophy,
            ShapeKind::Medal,
            ShapeKind::ThumbsUp,
            ShapeKind::LocationPin,
            ShapeKind::FlowCollate,
            ShapeKind::FlowSort,
            ShapeKind::FlowStoredData,
            ShapeKind::FlowDirectAccess,
        ];
        // Relaxed for f5 like the f4 test above: only the centre must
        // sit in the filled body, except for the collate and sort
        // symbols, whose text is centred on the whole frame.
        let centred_on_frame = [ShapeKind::FlowCollate, ShapeKind::FlowSort];
        for kind in kinds {
            for (w, h) in [(140.0, 140.0), (180.0, 90.0), (76.0, 152.0)] {
                let contours = shape_contours(kind, w, h);
                let (tx, ty, tw, th) = shape_text_rect(kind, w, h, &[]);
                assert!(tw > 0.0 && th > 0.0, "{kind:?} {w}x{h}: empty text rect");
                let centre = (tx + tw * 0.5, ty + th * 0.5);
                assert!(
                    centred_on_frame.contains(&kind) || shapefix_f1_inside(&contours, centre),
                    "{kind:?} {w}x{h}: text centre {centre:?} outside the filled body"
                );
            }
        }
    }

    #[test]
    fn shapefix_f5_text_rect_floor() {
        // Every text-capable shape, at the sizes the brief names: the
        // rect is at least 40% of the frame wide and 25% of it tall,
        // so two short words fit without breaking inside a word, and
        // it stays inside the frame. Relaxed in f7 for the kinds whose
        // rect is sized to a band thinner than the floor (the half
        // frame and corner top bars keep the width floor but not the
        // height floor) or must stay fully inside a narrow body (the
        // moon's thick part, the lock below its keyhole and the medal
        // disc below its star waive the floor in the dimension their
        // band cannot reach; their full containment is checked by
        // `shapefix_f7_text_rects_stay_inside_their_band`).
        let mut failures: Vec<String> = Vec::new();
        for &kind in ShapeKind::ALL {
            if !coursecraft_course::shape_allows_text(kind) {
                continue;
            }
            let waive_width = matches!(kind, ShapeKind::Moon | ShapeKind::Lock | ShapeKind::Medal);
            let waive_height = matches!(
                kind,
                ShapeKind::HalfFrame
                    | ShapeKind::Corner
                    | ShapeKind::Moon
                    | ShapeKind::Lock
                    | ShapeKind::Medal
            );
            for (w, h) in [(160.0, 120.0), (200.0, 80.0), (80.0, 160.0)] {
                let (x, y, rw, rh) = shape_text_rect(kind, w, h, &[]);
                if (!waive_width && rw + 0.01 < w * 0.40) || (!waive_height && rh + 0.01 < h * 0.25)
                {
                    failures.push(format!(
                        "{kind:?} {w}x{h}: rect {rw:.1}x{rh:.1} under the \
                         {:.1}x{:.1} floor",
                        w * 0.40,
                        h * 0.25
                    ));
                }
                if x < 0.0 || y < 0.0 || x + rw > w + 0.01 || y + rh > h + 0.01 {
                    failures.push(format!(
                        "{kind:?} {w}x{h}: rect ({x:.1},{y:.1},{rw:.1},{rh:.1}) \
                         escapes the frame"
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "text rects under the usable floor:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn shapefix_f6_flow_direct_access_face_curves_out_to_the_right() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let contours = shape_contours(ShapeKind::FlowDirectAccess, w, h);
            assert_eq!(contours.len(), 2, "{w}x{h}: body and face");
            for contour in &contours {
                assert!(shapefix_f1_area(contour) > 0.0, "{w}x{h}");
                assert!(!shapefix_f1_has_crossing(contour), "{w}x{h}: crossed");
                for &(x, y) in contour {
                    assert!(
                        x >= -0.01 && x <= w + 0.01 && y >= -0.01 && y <= h + 0.01,
                        "{w}x{h}: outside ({x},{y})"
                    );
                }
            }
            let (body, face) = (&contours[0], &contours[1]);
            // The silhouette's right side is the face's right arc.
            let face_max_x = face.iter().map(|p| p.0).fold(f32::MIN, f32::max);
            assert!(
                (face_max_x - w).abs() <= 0.01,
                "{w}x{h}: face stops at {face_max_x}, not the right edge"
            );
            // Body and face share the face-line seam arc exactly.
            let shared = body.iter().filter(|point| face.contains(point)).count();
            assert!(shared >= 3, "{w}x{h}: face seam shares {shared} points");
            // Straight top and bottom runs stay long.
            for edge_y in [0.0_f32, h] {
                let span = body
                    .iter()
                    .filter(|&&(_, y)| (y - edge_y).abs() < 1e-4)
                    .map(|&(x, _)| x)
                    .fold(f32::MIN, f32::max)
                    - body
                        .iter()
                        .filter(|&&(_, y)| (y - edge_y).abs() < 1e-4)
                        .map(|&(x, _)| x)
                        .fold(f32::MAX, f32::min);
                assert!(span >= w * 0.4, "{w}x{h}: straight run only {span}");
            }
            // The drum's left end curves out to the frame's left edge.
            let body_min_x = body.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            assert!(
                body_min_x.abs() <= 0.01,
                "{w}x{h}: left end at {body_min_x}"
            );
        }
    }

    #[test]
    fn shapefix_f6_bevel_centre_and_corners_survive_every_width() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            for adj in [
                adjust_spec(ShapeKind::Bevel).min,
                adjust_spec(ShapeKind::Bevel).defaults,
                adjust_spec(ShapeKind::Bevel).max,
            ] {
                let contours = shape_contours_adjusted(ShapeKind::Bevel, w, h, adj);
                assert_eq!(contours.len(), 5, "{w}x{h} {adj:?}");
                for contour in &contours {
                    assert!(shapefix_f1_area(contour) > 0.0, "{w}x{h} {adj:?}");
                    assert!(
                        !shapefix_f1_has_crossing(contour),
                        "{w}x{h} {adj:?}: crossed"
                    );
                }
                // Every frame corner belongs to the bands, with no inset.
                for corner in [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)] {
                    assert!(
                        contours.iter().any(|c| c.contains(&corner)),
                        "{w}x{h} {adj:?}: corner {corner:?} uncovered"
                    );
                }
                let centre = &contours[0];
                let cw = centre.iter().map(|p| p.0).fold(f32::MIN, f32::max)
                    - centre.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                let ch = centre.iter().map(|p| p.1).fold(f32::MIN, f32::max)
                    - centre.iter().map(|p| p.1).fold(f32::MAX, f32::min);
                assert!(
                    cw >= w * 0.09 && ch >= h * 0.09,
                    "{w}x{h} {adj:?}: centre panel {cw}x{ch} collapsed"
                );
            }
        }
    }

    #[test]
    fn shapefix_f6_can_keeps_visible_straight_walls_at_max() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let contours =
                shape_contours_adjusted(ShapeKind::Can, w, h, adjust_spec(ShapeKind::Can).max);
            assert_eq!(contours.len(), 2, "{w}x{h}");
            let body = &contours[1];
            // The body's first edge drops vertically from its top-right
            // corner to where the bottom arc begins: that straight wall.
            let wall = match (body.first(), body.get(1), body.get(2)) {
                (Some(top), Some(next), _) if (next.0 - top.0).abs() < 0.01 => {
                    (next.1 - top.1).abs()
                }
                _ => body
                    .windows(2)
                    .filter(|pair| (pair[0].0 - pair[1].0).abs() < 0.01 && pair[0].0 > w * 0.99)
                    .map(|pair| (pair[1].1 - pair[0].1).abs())
                    .fold(0.0_f32, f32::max),
            };
            assert!(
                wall >= h * 0.28,
                "{w}x{h}: straight wall only {wall} of {h}"
            );
            for contour in &contours {
                assert!(!shapefix_f1_has_crossing(contour), "{w}x{h}: crossed");
            }
        }
    }

    #[test]
    fn shapefix_f6_folded_corner_flap_shares_the_crease() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let contours = shape_contours(ShapeKind::FoldedCorner, w, h);
            assert_eq!(contours.len(), 2, "{w}x{h}");
            let (page, flap) = (&contours[0], &contours[1]);
            assert!(flap.contains(&(w, h)), "{w}x{h}: flap misses the corner");
            let shared = flap.iter().filter(|point| page.contains(point)).count();
            assert!(
                shared >= 2,
                "{w}x{h}: flap shares {shared} crease points with the page"
            );
            for contour in &contours {
                assert!(shapefix_f1_area(contour) > 0.0, "{w}x{h}");
                assert!(!shapefix_f1_has_crossing(contour), "{w}x{h}: crossed");
                for &(x, y) in contour {
                    assert!(
                        x >= -0.01 && x <= w + 0.01 && y >= -0.01 && y <= h + 0.01,
                        "{w}x{h}: outside ({x},{y})"
                    );
                }
            }
        }
    }

    #[test]
    fn shapefix_f6_line_callout_leader_is_thin_and_clear_of_the_corner() {
        assert!(
            callout_line_thickness(24.0, 24.0) >= 1.0,
            "leader under a pixel at a tiny frame"
        );
        for (w, h) in [(140.0, 140.0), (200.0, 160.0)] {
            let t = callout_line_thickness(w, h);
            let expect = w.min(h) * 0.015;
            assert!(
                (t - expect).abs() <= 0.05,
                "{w}x{h}: thickness {t}, expected about {expect}"
            );
        }
        // Below that size the one-pixel floor takes over.
        assert!(callout_line_thickness(60.0, 180.0) >= 1.0);
        for (w, h) in SHAPEFIX_F3_SIZES {
            for kind in [
                ShapeKind::CalloutLine,
                ShapeKind::CalloutLineBent,
                ShapeKind::CalloutLineDoubleBent,
            ] {
                let contours = shape_contours(kind, w, h);
                assert!(contours.len() >= 2, "{kind:?} {w}x{h}: leader vanished");
                for contour in &contours[1..] {
                    assert!(!shapefix_f1_has_crossing(contour), "{kind:?} {w}x{h}");
                }
            }
            // The plain line leader starts inset from the corner and
            // clear below the box's bottom edge.
            let contours = shape_contours(ShapeKind::CalloutLine, w, h);
            let leader = &contours[1];
            let min_x = leader.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            let min_y = leader.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            assert!(
                min_x >= w * 0.08,
                "{w}x{h}: leader starts jammed at x={min_x}"
            );
            assert!(
                min_y >= h * 0.7 && min_y <= h * 0.7 + w.min(h) * 0.02,
                "{w}x{h}: leader starts at y={min_y}, not under the box edge"
            );
        }
    }

    #[test]
    fn shapefix_f6_double_arrows_keep_a_clear_head_step() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            for adj in [
                adjust_spec(ShapeKind::ArrowLeftRight).max,
                adjust_spec(ShapeKind::ArrowLeftRight).defaults,
            ] {
                let contours = shape_contours_adjusted(ShapeKind::ArrowLeftRight, w, h, adj);
                assert_eq!(contours.len(), 1, "{w}x{h} {adj:?}");
                let contour = &contours[0];
                assert!(!shapefix_f1_has_crossing(contour), "{w}x{h} {adj:?}");
                let shaft_half = contour
                    .iter()
                    .filter(|&&(x, y)| x > 0.01 && x < w - 0.01 && y > 0.01 && y < h - 0.01)
                    .map(|&(_, y)| (y - h * 0.5).abs())
                    .fold(0.0_f32, f32::max);
                // Either the shaft stops at 80% of the head base (a
                // clear step) or it snapped onto the base vertices
                // (no interior shaft points at all).
                assert!(
                    shaft_half <= h * 0.40 + 0.01,
                    "{w}x{h} {adj:?}: shaft half {shaft_half} leaves a hairline step"
                );
                let up = shape_contours_adjusted(ShapeKind::ArrowUpDown, w, h, adj);
                assert_eq!(up.len(), 1, "{w}x{h} {adj:?}");
                assert!(!shapefix_f1_has_crossing(&up[0]), "{w}x{h} {adj:?}");
                let shaft_half_up = up[0]
                    .iter()
                    .filter(|&&(x, y)| y > 0.01 && y < h - 0.01 && x > 0.01 && x < w - 0.01)
                    .map(|&(x, _)| (x - w * 0.5).abs())
                    .fold(0.0_f32, f32::max);
                assert!(
                    shaft_half_up <= w * 0.40 + 0.01,
                    "{w}x{h} {adj:?}: up-down shaft half {shaft_half_up} leaves a hairline step"
                );
            }
        }
    }

    #[test]
    fn shapefix_f6_thumbs_up_is_an_upright_hand_at_any_aspect() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            let d = w.min(h);
            let ox = (w - d) * 0.5;
            let oy = (h - d) * 0.5;
            let contours = shape_contours(ShapeKind::ThumbsUp, w, h);
            assert_eq!(contours.len(), 1, "{w}x{h}");
            let hand = &contours[0];
            assert!(!shapefix_f1_has_crossing(hand), "{w}x{h}: crossed");
            let bw = hand.iter().map(|p| p.0).fold(f32::MIN, f32::max)
                - hand.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            let bh = hand.iter().map(|p| p.1).fold(f32::MIN, f32::max)
                - hand.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            assert!(bw <= bh * 1.2, "{w}x{h}: hand stretched to {bw}x{bh}");
            // Thumb raised straight up: a narrow column in the top fifth.
            let top: Vec<Pt> = hand
                .iter()
                .copied()
                .filter(|&(_, y)| y < oy + d * 0.2)
                .collect();
            assert!(!top.is_empty(), "{w}x{h}: thumb missing");
            let top_span = top.iter().map(|p| p.0).fold(f32::MIN, f32::max)
                - top.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            assert!(top_span <= d * 0.4, "{w}x{h}: thumb top spans {top_span}");
            assert!(
                shapefix_f1_inside(&contours, (ox + d * 0.44, oy + d * 0.16)),
                "{w}x{h}: thumb interior empty"
            );
            assert!(
                shapefix_f1_inside(&contours, (ox + d * 0.65, oy + d * 0.65)),
                "{w}x{h}: fist interior empty"
            );
            assert!(
                shapefix_f1_inside(&contours, (ox + d * 0.2, oy + d * 0.82)),
                "{w}x{h}: cuff interior empty"
            );
            assert!(
                !shapefix_f1_inside(&contours, (ox + d * 0.18, oy + d * 0.55)),
                "{w}x{h}: wrist notch filled in"
            );
        }
    }

    #[test]
    fn shapefix_f6_flowchart_seams_have_no_duplicate_vertices() {
        for (w, h) in SHAPEFIX_F3_SIZES {
            for kind in [
                ShapeKind::FlowTerminator,
                ShapeKind::FlowDelay,
                ShapeKind::FlowDisplay,
            ] {
                let contours = shape_contours(kind, w, h);
                assert_eq!(contours.len(), 1, "{kind:?} {w}x{h}");
                let contour = &contours[0];
                assert!(
                    !shapefix_f1_has_crossing(contour),
                    "{kind:?} {w}x{h}: crossed"
                );
                assert!(
                    !shapefix_f1_flat_run(contour, h),
                    "{kind:?} {w}x{h}: flat seam run"
                );
                let n = contour.len();
                for i in 0..n {
                    let a = contour[i];
                    let b = contour[(i + 1) % n];
                    assert!(
                        distance(a, b) > 1e-4,
                        "{kind:?} {w}x{h}: seam points {a:?} and {b:?} coincide"
                    );
                }
            }
        }
    }

    #[test]
    fn shapefix_f7_text_rects_stay_inside_their_band() {
        // The half frame and corner text sits on the top bar, the
        // moon's inside the crescent's thick part, and the lock's and
        // medal's fully below their cut-outs and inside the body or
        // disc: every rect corner (and edge midpoint and centre) is
        // inside the filled body, and no rect hangs below its band.
        for (w, h) in [
            (160.0_f32, 120.0),
            (140.0, 140.0),
            (180.0, 90.0),
            (76.0, 152.0),
        ] {
            let d = w.min(h);
            for kind in [
                ShapeKind::HalfFrame,
                ShapeKind::Corner,
                ShapeKind::Moon,
                ShapeKind::Lock,
                ShapeKind::Medal,
            ] {
                let contours = shape_contours(kind, w, h);
                let (tx, ty, tw, th) = shape_text_rect(kind, w, h, &[]);
                assert!(tw > 0.0 && th > 0.0, "{kind:?} {w}x{h}: empty text rect");
                // The medal rect is centred in the disc's lower half
                // and wider than the half-disc's lower corners, so
                // its own corners leave the disc; the band where the
                // words sit (inset by a quarter on every side) is
                // what must stay inside. Every other kind's whole
                // rect must stay inside.
                let points: Vec<Pt> = if kind == ShapeKind::Medal {
                    vec![
                        (tx + tw * 0.25, ty + th * 0.25),
                        (tx + tw * 0.75, ty + th * 0.25),
                        (tx + tw * 0.25, ty + th * 0.75),
                        (tx + tw * 0.75, ty + th * 0.75),
                        (tx + tw * 0.5, ty + th * 0.5),
                    ]
                } else {
                    vec![
                        (tx, ty),
                        (tx + tw, ty),
                        (tx, ty + th),
                        (tx + tw, ty + th),
                        (tx + tw * 0.5, ty),
                        (tx + tw * 0.5, ty + th),
                        (tx, ty + th * 0.5),
                        (tx + tw, ty + th * 0.5),
                        (tx + tw * 0.5, ty + th * 0.5),
                    ]
                };
                for point in points {
                    assert!(
                        shapefix_f1_inside(&contours, point),
                        "{kind:?} {w}x{h}: text rect point {point:?} outside the \
                         filled body (rect {tx:.1},{ty:.1},{tw:.1},{th:.1})"
                    );
                }
                match kind {
                    ShapeKind::HalfFrame => {
                        let bar = (d * 0.18).min(w * 0.45).min(h * 0.45);
                        assert!(
                            ty + th <= bar + 0.01,
                            "{w}x{h}: half frame text bottom {} below its top bar {bar}",
                            ty + th
                        );
                        assert!(
                            tw + 0.01 >= w * 0.40,
                            "{w}x{h}: half frame text width {tw} under the floor"
                        );
                    }
                    ShapeKind::Corner => {
                        let arm = d * 0.3;
                        assert!(
                            ty + th <= arm + 0.01,
                            "{w}x{h}: corner text bottom {} below its top bar {arm}",
                            ty + th
                        );
                        assert!(
                            tw + 0.01 >= w * 0.40,
                            "{w}x{h}: corner text width {tw} under the floor"
                        );
                    }
                    ShapeKind::Lock => {
                        let empty: Vec<Pt> = Vec::new();
                        let keyhole = contours.last().unwrap_or(&empty);
                        let slot_bottom = keyhole.iter().map(|p| p.1).fold(f32::MIN, f32::max);
                        assert!(
                            ty >= slot_bottom - 0.01,
                            "{w}x{h}: lock text top {ty} above keyhole bottom {slot_bottom}"
                        );
                    }
                    ShapeKind::Medal => {
                        let empty: Vec<Pt> = Vec::new();
                        let star = contours.last().unwrap_or(&empty);
                        let star_bottom = star.iter().map(|p| p.1).fold(f32::MIN, f32::max);
                        assert!(
                            ty >= star_bottom - 0.01,
                            "{w}x{h}: medal text top {ty} above star bottom {star_bottom}"
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn shapefix_f7_flow_text_sits_in_the_top_triangle() {
        // Collate text stays in the top triangle, clear of the centre
        // vertex; sort text stays in the top half, clear of the shared
        // middle bar.
        for (w, h) in [(160.0, 120.0), (140.0, 140.0), (180.0, 90.0), (76.0, 152.0)] {
            for kind in [ShapeKind::FlowCollate, ShapeKind::FlowSort] {
                let contours = shape_contours(kind, w, h);
                let (tx, ty, tw, th) = shape_text_rect(kind, w, h, &[]);
                assert!(tw > 0.0 && th > 0.0, "{kind:?} {w}x{h}: empty text rect");
                assert!(
                    ty + th < h * 0.5,
                    "{kind:?} {w}x{h}: text bottom {} reaches the centre line",
                    ty + th
                );
                let centre = (tx + tw * 0.5, ty + th * 0.5);
                assert!(
                    shapefix_f1_inside(&contours, centre),
                    "{kind:?} {w}x{h}: text centre {centre:?} outside the top triangle"
                );
            }
        }
    }

    #[test]
    fn shapefix_f7_arrow_quad_text_is_centred_on_the_crossing() {
        // The quad arrow's text rect is centred on the square where
        // the shafts cross, at the usable floor size.
        for (w, h) in [(160.0, 120.0), (140.0, 140.0), (180.0, 90.0)] {
            let contours = shape_contours(ShapeKind::ArrowQuad, w, h);
            let (tx, ty, tw, th) = shape_text_rect(ShapeKind::ArrowQuad, w, h, &[]);
            let centre = (tx + tw * 0.5, ty + th * 0.5);
            assert!(
                (centre.0 - w * 0.5).abs() <= 0.01 && (centre.1 - h * 0.5).abs() <= 0.01,
                "{w}x{h}: quad text centre {centre:?} off the crossing"
            );
            assert!(
                shapefix_f1_inside(&contours, centre),
                "{w}x{h}: quad text centre {centre:?} outside the crossing"
            );
            assert!(
                (tw - w * 0.40).abs() <= 0.01 && (th - h * 0.25).abs() <= 0.01,
                "{w}x{h}: quad text rect {tw:.1}x{th:.1} is not the floor size \
                 centred on the middle square"
            );
        }
    }

    #[test]
    fn shapefix_f7_arrow_up_down_max_has_no_head_step_notch() {
        // At maximum adjustments the up-down shaft joins the
        // arrowhead bases cleanly (as the left-right arrow does since
        // f6): either it has snapped onto the base vertices, leaving
        // no interior shaft points short of the frame sides, or the
        // shaft is thin enough that the step is a clear step, not a
        // short rectangular notch.
        for (w, h) in [(130.0, 100.0), (200.0, 160.0), (140.0, 140.0)] {
            let adj = adjust_spec(ShapeKind::ArrowUpDown).max;
            let contours = shape_contours_adjusted(ShapeKind::ArrowUpDown, w, h, adj);
            assert_eq!(contours.len(), 1, "{w}x{h}");
            let contour = &contours[0];
            assert!(
                !shapefix_f1_has_crossing(contour),
                "{w}x{h}: up-down arrow crossed at max"
            );
            let shaft_half = contour
                .iter()
                .filter(|&&(x, y)| y > 0.01 && y < h - 0.01 && x > 0.01 && x < w - 0.01)
                .map(|&(x, _)| (x - w * 0.5).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                shaft_half <= 0.01 || shaft_half <= w * 0.30,
                "{w}x{h}: up-down shaft half {shaft_half} leaves a head-base notch at max"
            );
        }
    }
}
