//! The spotlight veil: the whole slide dimmed except the union of the holes.
//!
//! The holes are laid out from their [`SpotlightHoleSample`]s and the slide is
//! cut into horizontal slabs at every vertex and every crossing of two edges.
//! Inside a slab no edges cross, so sorting them by `x` gives intervals with a
//! fixed set of covering holes (even-odd per hole, so a shape's own inner
//! contours stay open). Each interval is drawn at
//! `veil_alpha × (1 − largest covering weight)`: outside every hole that is the
//! full veil, inside a hole of weight 1 it is nothing, and overlapping holes
//! merge instead of cancelling out. Pure geometry with no dependency beyond
//! egui's mesh, so it builds for wasm. Semantics: `docs/spec/triggers.md` ›
//! Spotlight.

use coursecraft_course::{ShapeKind, Size};
use coursecraft_logic::{HoleOutline, SpotlightHoleSample, SpotlightSample};
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Pos2, pos2};

use crate::shape_geometry::{Pt, shape_contours_with_detail};

/// Holes beyond this many (counting only holes with a weight) are left out,
/// so a hostile file stays bounded.
pub const MAX_HOLES: usize = 64;
/// Past this many hole edges the veil is cut around the holes' bounding boxes.
const MAX_EDGES: usize = 4096;
/// Past this many slabs the veil is cut around the holes' bounding boxes.
pub const MAX_SLABS: usize = 4096;
/// Past this many edge-pair crossing tests the veil is cut around the holes'
/// bounding boxes.
const MAX_CROSSING_TESTS: usize = 1 << 20;
/// Past this many active edges summed over all slabs the veil is cut around
/// the holes' bounding boxes.
pub(crate) const MAX_SLAB_WORK: usize = 1 << 13;
/// The most vertices a veil mesh has (about 64k, one mesh a frame); past it
/// the veil is cut around the holes' bounding boxes. A slab emits at most 8
/// vertices per active edge, so a sweep within [`MAX_SLAB_WORK`] stays within
/// this cap.
pub const MAX_VEIL_VERTICES: usize = 8 * MAX_SLAB_WORK;
/// Corner radius of a `rounded` hole, as a fraction of its shorter side.
const ROUNDED_RADIUS: f32 = 0.15;
/// Slack on the cover test, for the float error in `hole_scale_to_cover`.
const COVER_SLACK: f32 = 1e-3;
/// The widest the anti-aliasing fringe gets along a nearly horizontal edge,
/// in fringe widths.
const MAX_FEATHER_STRETCH: f32 = 4.0;

fn finite(v: f32) -> bool {
    v.is_finite()
}

/// Every contour of `hole`'s outline in slide space: laid out in its frame,
/// scaled and turned clockwise about the frame centre, mirrored like its
/// object (as the object's own painter does: scale, turn, then mirror), then
/// moved by the offset. Empty when any number is unusable.
#[must_use]
pub fn hole_contours(hole: &SpotlightHoleSample) -> Vec<Vec<Pt>> {
    hole_contours_with_detail(hole, 1.0)
}

/// Hole contours in slide space at the given physical pixels per slide unit.
#[must_use]
pub fn hole_contours_with_detail(hole: &SpotlightHoleSample, pixels_per_unit: f32) -> Vec<Vec<Pt>> {
    let f = hole.frame;
    if ![f.x, f.y, f.w, f.h].into_iter().all(finite) || f.w <= 0.0 || f.h <= 0.0 {
        return Vec::new();
    }
    let (kind, adjust, flip_h, flip_v): (ShapeKind, &[f32], bool, bool) = match &hole.outline {
        HoleOutline::Shape {
            kind,
            adjust,
            flip_h,
            flip_v,
        } => (*kind, adjust.as_slice(), *flip_h, *flip_v),
        HoleOutline::Rectangle => (ShapeKind::Rectangle, &[], false, false),
        HoleOutline::Rounded => (ShapeKind::RoundedRectangle, &[ROUNDED_RADIUS], false, false),
        HoleOutline::Ellipse => (ShapeKind::Ellipse, &[], false, false),
    };
    let (sx, sy) = hole.scale;
    let (ox, oy) = hole.offset;
    let turn = hole.rotation_deg;
    if ![sx, sy, ox, oy, turn].into_iter().all(finite) {
        return Vec::new();
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (cx, cy) = (f.w / 2.0, f.h / 2.0);
    let (centre_x, centre_y) = (f.x + cx, f.y + cy);
    let contours: Vec<Vec<Pt>> = shape_contours_with_detail(
        kind,
        f.w,
        f.h,
        adjust,
        pixels_per_unit * sx.abs().max(sy.abs()),
    )
    .into_iter()
    .map(|contour| {
        contour
            .into_iter()
            .map(|(x, y)| {
                let (dx, dy) = ((x - cx) * sx, (y - cy) * sy);
                let (mut dx, mut dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
                if flip_h {
                    dx = -dx;
                }
                if flip_v {
                    dy = -dy;
                }
                (centre_x + dx + ox, centre_y + dy + oy)
            })
            .collect()
    })
    .collect();
    let all_finite = contours
        .iter()
        .flatten()
        .all(|&(x, y)| finite(x) && finite(y));
    if all_finite { contours } else { Vec::new() }
}

/// The outer contour of `hole` in slide space (the one enclosing the largest
/// area), for outlining it; see [`hole_contours`].
#[must_use]
pub fn hole_contour(hole: &SpotlightHoleSample) -> Vec<Pt> {
    hole_contour_with_detail(hole, 1.0)
}

/// Outer hole contour at the given physical pixels per slide unit.
#[must_use]
pub fn hole_contour_with_detail(hole: &SpotlightHoleSample, pixels_per_unit: f32) -> Vec<Pt> {
    hole_contours_with_detail(hole, pixels_per_unit)
        .into_iter()
        .map(|c| (area(&c).abs(), c))
        .fold(None::<(f32, Vec<Pt>)>, |best, (a, c)| match best {
            Some((b, _)) if b >= a => best,
            _ => Some((a, c)),
        })
        .map(|(_, c)| c)
        .unwrap_or_default()
}

fn area(contour: &[Pt]) -> f32 {
    let n = contour.len();
    let mut sum = 0.0;
    for i in 0..n {
        let (Some(a), Some(b)) = (contour.get(i), contour.get((i + 1) % n)) else {
            continue;
        };
        sum += a.0 * b.1 - b.0 * a.1;
    }
    sum / 2.0
}

/// Whether `hole` is at or past the scale that uncovers the whole slide.
///
/// The runtime grows a hole until the ellipse inscribed in its frame (or, for
/// a turned hole, the circle) contains every slide corner. A shape that does
/// not contain that ellipse (a star, an arrow) would still leave slivers at
/// the corners, so a hole at that scale counts as covering the slide outright.
fn covers_slide(hole: &SpotlightHoleSample, slide: egui::Rect) -> bool {
    let f = hole.frame;
    let centre = (
        f.x + f.w / 2.0 + hole.offset.0,
        f.y + f.h / 2.0 + hole.offset.1,
    );
    // As `hole_scale_to_cover`, a frame under 2 px counts as 1 px from its
    // centre, so a tiny hole at its cover scale still clears the slide.
    let hx = (f.w / 2.0).max(1.0) * hole.scale.0.abs();
    let hy = (f.h / 2.0).max(1.0) * hole.scale.1.abs();
    let half = if (hole.rotation_deg % 180.0).abs() < 1e-3 {
        (hx, hy)
    } else {
        (hx.min(hy), hx.min(hy))
    };
    if ![centre.0, centre.1, half.0, half.1].into_iter().all(finite)
        || half.0 <= 0.0
        || half.1 <= 0.0
    {
        return false;
    }
    let corners = [
        slide.left_top(),
        slide.right_top(),
        slide.left_bottom(),
        slide.right_bottom(),
    ];
    corners.iter().all(|c| {
        let s = ((c.x - centre.0) / half.0).hypot((c.y - centre.1) / half.1);
        s.is_finite() && s <= 1.0 + COVER_SLACK
    })
}

/// One non-horizontal edge, top to bottom, of polygon `poly`.
#[derive(Clone, Copy)]
struct Edge {
    top: Pt,
    bottom: Pt,
    poly: usize,
}

impl Edge {
    fn x_at(&self, y: f32) -> f32 {
        let dy = self.bottom.1 - self.top.1;
        if dy.abs() < f32::EPSILON {
            return self.top.0;
        }
        let t = ((y - self.top.1) / dy).clamp(0.0, 1.0);
        self.top.0 + (self.bottom.0 - self.top.0) * t
    }

    /// Horizontal run per unit of height.
    fn slope(&self) -> f32 {
        let dy = self.bottom.1 - self.top.1;
        if dy.abs() < f32::EPSILON {
            0.0
        } else {
            (self.bottom.0 - self.top.0) / dy
        }
    }
}

fn push_edges(contour: &[Pt], poly: usize, out: &mut Vec<Edge>) {
    let n = contour.len();
    if n < 3 {
        return;
    }
    for i in 0..n {
        let (Some(&a), Some(&b)) = (contour.get(i), contour.get((i + 1) % n)) else {
            continue;
        };
        if a.1 == b.1 {
            continue;
        }
        let (top, bottom) = if a.1 < b.1 { (a, b) } else { (b, a) };
        out.push(Edge { top, bottom, poly });
    }
}

/// The `y` where the two edges cross strictly inside both, if they do.
fn crossing_y(a: &Edge, b: &Edge) -> Option<f32> {
    let (p, r) = (a.top, (a.bottom.0 - a.top.0, a.bottom.1 - a.top.1));
    let (q, s) = (b.top, (b.bottom.0 - b.top.0, b.bottom.1 - b.top.1));
    let denom = r.0 * s.1 - r.1 * s.0;
    if denom.abs() < 1e-12 {
        return None;
    }
    let qp = (q.0 - p.0, q.1 - p.1);
    let t = (qp.0 * s.1 - qp.1 * s.0) / denom;
    let u = (qp.0 * r.1 - qp.1 * r.0) / denom;
    let y = p.1 + t * r.1;
    (t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0 && y.is_finite()).then_some(y)
}

/// A run of one veil strength across a slab, between two boundaries.
struct Span {
    /// Left boundary at the slab's top and bottom.
    left: (f32, f32),
    right: (f32, f32),
    /// Slope of the edge at the left boundary.
    left_slope: f32,
    /// Veil strength, `0..=1` (`None` = outside the slide).
    strength: Option<f32>,
}

/// The veil of `sample` over `slide` (both in slide units) as one mesh, with a
/// one-physical-pixel anti-aliasing fringe along the hole edges when
/// `pixels_per_unit` (physical pixels per slide unit) is positive and finite.
/// Never contains a non-finite vertex; empty when there is nothing to draw.
///
/// Work is bounded: past [`MAX_EDGES`], [`MAX_SLABS`], the crossing-test
/// budget, the slab-work budget or [`MAX_VEIL_VERTICES`], the veil is cut
/// around each hole's bounding box instead, and if even that is over budget
/// (dozens of staggered, overlapping boxes) the whole slide is veiled. A
/// hostile file can only show too much veil or too large a hole, never a
/// cleared slide.
#[must_use]
pub fn veil_mesh(sample: &SpotlightSample, slide: egui::Rect, pixels_per_unit: f32) -> Mesh {
    veil_build(sample, slide, pixels_per_unit).0
}

/// How a veil was built.
#[derive(Clone, Copy, Debug, Default)]
pub struct VeilStats {
    /// Slabs swept by the pass that produced the mesh.
    pub slabs: usize,
    /// The exact outlines were over budget: bounding boxes (or a plain veil)
    /// were used.
    pub fallback: bool,
}

/// How the veil is coloured and anti-aliased.
#[derive(Clone, Copy)]
struct Style {
    base: Color32,
    alpha: f32,
    feather: f32,
}

/// A hole's contours with its weight.
type Poly = (Vec<Vec<Pt>>, f32);

/// [`veil_mesh`] with how it was built.
#[must_use]
pub fn veil_build(
    sample: &SpotlightSample,
    slide: egui::Rect,
    pixels_per_unit: f32,
) -> (Mesh, VeilStats) {
    let alpha = if sample.veil_alpha.is_finite() {
        sample.veil_alpha.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let slide_ok = [slide.min.x, slide.min.y, slide.max.x, slide.max.y]
        .into_iter()
        .all(finite)
        && slide.width() > 0.0
        && slide.height() > 0.0;
    if alpha <= 0.0 || !slide_ok {
        return (Mesh::default(), VeilStats::default());
    }
    let style = Style {
        base: crate::color::parse_color(&sample.veil).unwrap_or(Color32::BLACK),
        alpha,
        feather: if pixels_per_unit.is_finite() && pixels_per_unit > 0.0 {
            1.0 / pixels_per_unit
        } else {
            0.0
        },
    };
    let polys = hole_polys(sample, slide, pixels_per_unit);
    if let Some((mesh, slabs)) = sweep(&polys, slide, style) {
        return (
            mesh,
            VeilStats {
                slabs,
                fallback: false,
            },
        );
    }
    let bounds = slide.expand(1.0);
    let boxes: Vec<Poly> = polys
        .iter()
        .filter_map(|(contours, weight)| {
            let points = contours.iter().flatten().map(|&(x, y)| pos2(x, y));
            let r = egui::Rect::from_points(&points.collect::<Vec<_>>()).intersect(bounds);
            r.is_positive().then(|| (vec![rect_contour(r)], *weight))
        })
        .collect();
    if let Some((mesh, slabs)) = sweep(&boxes, slide, style) {
        return (
            mesh,
            VeilStats {
                slabs,
                fallback: true,
            },
        );
    }
    let mut mesh = Mesh::default();
    let c = style.base.gamma_multiply(style.alpha);
    push_quad(
        &mut mesh,
        [
            slide.left_top(),
            slide.right_top(),
            slide.right_bottom(),
            slide.left_bottom(),
        ],
        [c; 4],
    );
    (
        mesh,
        VeilStats {
            slabs: 1,
            fallback: true,
        },
    )
}

/// The contours of the first [`MAX_HOLES`] holes that have a weight and an
/// outline. A hole at its cover scale is the slide grown by 1 px, so no edge
/// ties with the slide's own.
fn hole_polys(sample: &SpotlightSample, slide: egui::Rect, pixels_per_unit: f32) -> Vec<Poly> {
    let mut polys = Vec::new();
    for hole in &sample.holes {
        if polys.len() >= MAX_HOLES {
            break;
        }
        let weight = if hole.weight.is_finite() {
            hole.weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if weight <= 0.0 {
            continue;
        }
        let contours = if covers_slide(hole, slide) {
            vec![rect_contour(slide.expand(1.0))]
        } else {
            hole_contours_with_detail(hole, pixels_per_unit)
        };
        if contours.iter().any(|c| c.len() >= 3) {
            polys.push((contours, weight));
        }
    }
    polys
}

/// The veil over `slide` with `polys` cut out, and the number of slabs swept;
/// `None` when any budget is exceeded.
fn sweep(polys: &[Poly], slide: egui::Rect, style: Style) -> Option<(Mesh, usize)> {
    let (mut edges, weights) = collect_edges(polys, slide)?;
    let ys = slab_breaks(&mut edges, slide)?;
    let mut mesh = Mesh::default();
    let mut parity = vec![false; weights.len()];
    let mut active: Vec<(f32, Edge)> = Vec::new();
    let mut next = 0usize;
    let mut work = 0usize;
    let mut slabs = 0usize;
    for pair in ys.windows(2) {
        let (Some(&y0), Some(&y1)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        if y1 - y0 < 1e-4 {
            continue;
        }
        slabs += 1;
        let ym = (y0 + y1) / 2.0;
        // Edges are sorted by top: add the ones that have started, drop the
        // ones that have ended.
        while let Some(e) = edges.get(next).filter(|e| e.top.1 < ym) {
            active.push((0.0, *e));
            next += 1;
        }
        active.retain(|(_, e)| e.bottom.1 > ym);
        work = work.saturating_add(active.len());
        if work > MAX_SLAB_WORK {
            return None;
        }
        for (x, e) in &mut active {
            *x = e.x_at(ym);
        }
        active.sort_by(|a, b| a.0.total_cmp(&b.0));
        parity.iter_mut().for_each(|p| *p = false);
        let spans = slab_spans(&active, &mut parity, &weights, (y0, y1));
        emit_slab(&mut mesh, &spans, (y0, y1), style);
        if mesh.vertices.len() > MAX_VEIL_VERTICES {
            return None;
        }
    }
    Some((mesh, slabs))
}

fn rect_contour(r: egui::Rect) -> Vec<Pt> {
    vec![
        (r.min.x, r.min.y),
        (r.max.x, r.min.y),
        (r.max.x, r.max.y),
        (r.min.x, r.max.y),
    ]
}

/// The edges of the slide (polygon 0) and of each hole (polygon `i + 1`, of
/// weight `weights[i + 1]`); `None` past [`MAX_EDGES`].
fn collect_edges(polys: &[Poly], slide: egui::Rect) -> Option<(Vec<Edge>, Vec<f32>)> {
    let mut edges = Vec::new();
    push_edges(&rect_contour(slide), 0, &mut edges);
    let mut weights = vec![0.0_f32];
    for (contours, weight) in polys {
        let poly = weights.len();
        for contour in contours {
            push_edges(contour, poly, &mut edges);
        }
        if edges.len() > MAX_EDGES {
            return None;
        }
        weights.push(*weight);
    }
    Some((edges, weights))
}

/// Sorts `edges` by their top and returns the slab boundaries inside the
/// slide: its top and bottom, every vertex and every crossing of two edges.
/// `None` past [`MAX_CROSSING_TESTS`] or [`MAX_SLABS`].
fn slab_breaks(edges: &mut [Edge], slide: egui::Rect) -> Option<Vec<f32>> {
    let (y_min, y_max) = (slide.min.y, slide.max.y);
    let mut ys = vec![y_min, y_max];
    for e in edges.iter() {
        ys.push(e.top.1);
        ys.push(e.bottom.1);
    }
    edges.sort_by(|a, b| a.top.1.total_cmp(&b.top.1));
    let mut tests = 0usize;
    for (i, a) in edges.iter().enumerate() {
        let (a_lo, a_hi) = (a.top.0.min(a.bottom.0), a.top.0.max(a.bottom.0));
        let below = edges
            .iter()
            .skip(i + 1)
            .take_while(|b| b.top.1 < a.bottom.1);
        for b in below {
            tests += 1;
            if tests > MAX_CROSSING_TESTS {
                return None;
            }
            let (b_lo, b_hi) = (b.top.0.min(b.bottom.0), b.top.0.max(b.bottom.0));
            if a_hi < b_lo || b_hi < a_lo {
                continue;
            }
            if let Some(y) = crossing_y(a, b) {
                ys.push(y);
                // Far more boundaries than slabs allowed, even before
                // duplicates go: stop early.
                if ys.len() > MAX_SLABS.saturating_mul(4) {
                    return None;
                }
            }
        }
    }
    ys.retain(|y| y.is_finite() && *y >= y_min && *y <= y_max);
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    (ys.len() <= MAX_SLABS.saturating_add(1)).then_some(ys)
}

/// Veil strength between two edges given which polygons cover it: `None`
/// outside the slide, else `1 −` the largest covering hole weight.
fn strength(parity: &[bool], weights: &[f32]) -> Option<f32> {
    parity.first().copied().unwrap_or(false).then(|| {
        let covered = parity
            .iter()
            .zip(weights)
            .skip(1)
            .filter(|(inside, _)| **inside)
            .fold(0.0_f32, |m, (_, w)| m.max(*w));
        1.0 - covered
    })
}

fn same_strength(a: Option<f32>, b: Option<f32>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-6,
        (None, None) => true,
        _ => false,
    }
}

/// The spans of one slab, left to right, with runs of equal strength merged.
/// `active` is sorted by `x` at the slab's middle; `parity` starts all false.
fn slab_spans(
    active: &[(f32, Edge)],
    parity: &mut [bool],
    weights: &[f32],
    (y0, y1): (f32, f32),
) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for pair in active.windows(2) {
        let (Some((_, left)), Some((_, right))) = (pair.first(), pair.get(1)) else {
            continue;
        };
        if let Some(p) = parity.get_mut(left.poly) {
            *p = !*p;
        }
        let strength = strength(parity, weights);
        let right_at = (right.x_at(y0), right.x_at(y1));
        match spans.last_mut() {
            Some(last) if same_strength(last.strength, strength) => last.right = right_at,
            _ => spans.push(Span {
                left: (left.x_at(y0), left.x_at(y1)),
                right: right_at,
                left_slope: left.slope(),
                strength,
            }),
        }
    }
    spans
}

/// Horizontal half-width of a fringe one `feather` wide across an edge of
/// `slope`, capped so it never eats more than half of either neighbour.
fn half_width(feather: f32, slope: f32, left_room: f32, right_room: f32) -> f32 {
    if feather <= 0.0 {
        return 0.0;
    }
    let stretch = slope.hypot(1.0).min(MAX_FEATHER_STRETCH);
    (feather * stretch / 2.0)
        .min(left_room.max(0.0) / 2.0)
        .min(right_room.max(0.0) / 2.0)
}

fn emit_slab(mesh: &mut Mesh, spans: &[Span], (y0, y1): (f32, f32), style: Style) {
    let Style {
        base,
        alpha,
        feather,
    } = style;
    let colour = |s: f32| base.gamma_multiply(alpha * s.clamp(0.0, 1.0));
    // Fringe half-widths at each span's left and right boundary, top and bottom.
    let n = spans.len();
    let mut cut_left = vec![(0.0_f32, 0.0_f32); n];
    let mut cut_right = vec![(0.0_f32, 0.0_f32); n];
    for i in 1..n {
        let (Some(a), Some(b)) = (spans.get(i - 1), spans.get(i)) else {
            continue;
        };
        // No fringe where the slide ends.
        if a.strength.is_none() || b.strength.is_none() {
            continue;
        }
        let top = half_width(
            feather,
            b.left_slope,
            a.right.0 - a.left.0,
            b.right.0 - b.left.0,
        );
        let bottom = half_width(
            feather,
            b.left_slope,
            a.right.1 - a.left.1,
            b.right.1 - b.left.1,
        );
        if let Some(c) = cut_right.get_mut(i - 1) {
            *c = (top, bottom);
        }
        if let Some(c) = cut_left.get_mut(i) {
            *c = (top, bottom);
        }
        let (ca, cb) = (
            a.strength.map_or(Color32::TRANSPARENT, colour),
            b.strength.map_or(Color32::TRANSPARENT, colour),
        );
        if (top > 0.0 || bottom > 0.0) && (ca.a() > 0 || cb.a() > 0) {
            let x = b.left;
            push_quad(
                mesh,
                [
                    pos2(x.0 - top, y0),
                    pos2(x.0 + top, y0),
                    pos2(x.1 + bottom, y1),
                    pos2(x.1 - bottom, y1),
                ],
                [ca, cb, cb, ca],
            );
        }
    }
    for (i, span) in spans.iter().enumerate() {
        let Some(s) = span.strength else { continue };
        let c = colour(s);
        let empty = span.right.0 - span.left.0 <= 0.0 && span.right.1 - span.left.1 <= 0.0;
        if c.a() == 0 || empty {
            continue;
        }
        let (lt, lb) = cut_left.get(i).copied().unwrap_or_default();
        let (rt, rb) = cut_right.get(i).copied().unwrap_or_default();
        push_quad(
            mesh,
            [
                pos2(span.left.0 + lt, y0),
                pos2(span.right.0 - rt, y0),
                pos2(span.right.1 - rb, y1),
                pos2(span.left.1 + lb, y1),
            ],
            [c; 4],
        );
    }
}

fn push_quad(mesh: &mut Mesh, corners: [Pos2; 4], colours: [Color32; 4]) {
    if !corners.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
        return;
    }
    let Ok(start) = u32::try_from(mesh.vertices.len()) else {
        return;
    };
    for (pos, color) in corners.into_iter().zip(colours) {
        mesh.vertices.push(Vertex {
            pos,
            uv: WHITE_UV,
            color,
        });
    }
    mesh.indices
        .extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
}

/// The slide size as an egui rect at the origin, in slide units.
#[must_use]
pub fn slide_rect(size: Size) -> egui::Rect {
    egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(size.w as f32, size.h as f32))
}
