//! The 3-D look of pictures and shapes: tilt, perspective, extruded sides and a bevel.
//!
//! The object's flat content (the same mesh the soft edge and reflection work on) is
//! projected vertex by vertex. egui maps textures affinely inside a triangle, so a plain
//! two-triangle quad would kink along its diagonal under perspective; the mesh is split
//! first (about 8 cells across the object's longer side) and then every vertex is projected.
//! Everything is plain `f32` maths on egui meshes, so the editor, the web player and the
//! offscreen renderer draw the same pixels.
//!
//! The frame the object occupies on the slide stays the unprojected rectangle (hit-testing,
//! the selection box, snapping); the projected picture may reach outside it.
//!
//! Conventions: the object lies in the plane `z = 0` around its centre, `z` grows towards
//! the viewer. A positive `rot_x` moves the top away, a positive `rot_y` the right side away.
//! Extrusion grows away from the viewer (`z < 0`). The light comes from the top left.

use egui::epaint::{Vertex, WHITE_UV};
use egui::{Color32, Mesh, Painter, Pos2, pos2};

use super::picture_fx::{lerp_vertex, mesh_from, triangles};
use crate::shape_geometry::Pt;
use coursecraft_course::{BevelProfile, Effect3d};

/// Most outline edges that get sides and a bevel.
const MAX_EDGES: usize = 4096;
/// Most triangles a projected mesh may grow to.
const MAX_TRIANGLES: usize = 20_000;
/// Deepest midpoint split of one triangle.
const MAX_SPLIT_DEPTH: u32 = 5;
/// Cells along the object's longer side.
const GRID_CELLS: f32 = 8.0;
/// The grey of the extruded sides when the effect names no colour.
const DEFAULT_DEPTH_COLOR: Color32 = Color32::from_rgb(107, 107, 107);
/// Direction the light comes from (unit, x right, y down, z towards the viewer).
const LIGHT: [f32; 3] = [-0.42, -0.52, 0.745];

/// A bevel in screen points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BevelPx {
    profile: BevelProfile,
    width: f32,
    height: f32,
}

/// A 3-D look resolved for one object, in screen points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Projection3d {
    center: Pos2,
    sin_x: f32,
    cos_x: f32,
    sin_y: f32,
    cos_y: f32,
    /// Distance of the camera from the object's plane; `None` is orthographic.
    focal: Option<f32>,
    /// Extrusion depth.
    depth: f32,
    depth_color: Color32,
    bevel: Option<BevelPx>,
    /// The object's longer side.
    extent: f32,
}

impl Projection3d {
    /// Resolve `effect` for an object drawn in `rect` at `scale` screen points per slide pixel.
    /// `None` when the effect changes nothing or the rectangle is unusable.
    pub(super) fn new(effect: &Effect3d, rect: egui::Rect, scale: f32) -> Option<Self> {
        let effect = effect.sanitised();
        // Without tilt or bevel the extrusion is edge-on and nothing changes.
        let tilted = effect.rot_x != 0.0 || effect.rot_y != 0.0;
        if !(tilted || effect.bevel.is_some())
            || !(scale.is_finite() && scale > 0.0)
            || !(rect.min.is_finite() && rect.max.is_finite() && rect.is_positive())
        {
            return None;
        }
        let extent = rect.width().max(rect.height());
        let (sin_x, cos_x) = effect.rot_x.to_radians().sin_cos();
        let (sin_y, cos_y) = effect.rot_y.to_radians().sin_cos();
        // A tiny positive perspective (or a huge rectangle) can overflow the focal distance;
        // fall back to an orthographic projection instead of producing NaN vertices.
        let focal = (effect.perspective > 0.0)
            .then(|| extent * (150.0 / effect.perspective))
            .filter(|d| d.is_finite() && *d > 0.0);
        let max_band = (rect.width().min(rect.height()) * 0.5).max(0.0);
        Some(Self {
            center: rect.center(),
            sin_x,
            cos_x,
            sin_y,
            cos_y,
            focal,
            depth: (effect.depth * scale).max(0.0),
            depth_color: effect
                .depth_color
                .as_ref()
                .and_then(crate::color::parse_color)
                .unwrap_or(DEFAULT_DEPTH_COLOR),
            bevel: effect.bevel.map(|b| BevelPx {
                profile: b.profile,
                width: (b.width * scale).min(max_band),
                height: b.height * scale,
            }),
            extent,
        })
    }

    /// Rotate a vector (relative to the centre).
    fn rotate(&self, v: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = v;
        let x1 = x * self.cos_y + z * self.sin_y;
        let z1 = -x * self.sin_y + z * self.cos_y;
        let y2 = y * self.cos_x - z1 * self.sin_x;
        let z2 = y * self.sin_x + z1 * self.cos_x;
        [x1, y2, z2]
    }

    /// Screen position of a rotated point.
    fn flatten(&self, p: [f32; 3]) -> Pos2 {
        let f = match self.focal {
            Some(d) => d / (d - p[2]).max(d * 0.2),
            None => 1.0,
        };
        let out = pos2(self.center.x + p[0] * f, self.center.y + p[1] * f);
        if out.is_finite() { out } else { self.center }
    }

    /// Project the object-plane point `(x, y)` lifted by `z`.
    pub(super) fn project(&self, x: f32, y: f32, z: f32) -> Pos2 {
        self.flatten(self.rotate([x - self.center.x, y - self.center.y, z]))
    }

    /// Brightness factor of the front face, `1` when it faces the viewer.
    fn front_shade(&self) -> f32 {
        let n = self.rotate([0.0, 0.0, 1.0]);
        let ratio = (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]) / LIGHT[2];
        (0.72 + 0.28 * ratio).clamp(0.5, 1.0)
    }
}

fn scale_rgb(color: Color32, k: f32) -> Color32 {
    if k >= 0.999 {
        return color;
    }
    let k = k.clamp(0.0, 1.0);
    let ch = |v: u8| (f32::from(v) * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(ch(color.r()), ch(color.g()), ch(color.b()), color.a())
}

fn longest_edge_sq(t: &[Vertex; 3]) -> f32 {
    let d = |a: &Vertex, b: &Vertex| {
        let (dx, dy) = (a.pos.x - b.pos.x, a.pos.y - b.pos.y);
        dx * dx + dy * dy
    };
    d(&t[0], &t[1]).max(d(&t[1], &t[2])).max(d(&t[2], &t[0]))
}

/// Split triangles with midpoint subdivision until no edge is longer than `max_edge`.
fn subdivide(tris: Vec<[Vertex; 3]>, max_edge: f32) -> Vec<[Vertex; 3]> {
    let max_sq = max_edge * max_edge;
    let mut out: Vec<[Vertex; 3]> = Vec::with_capacity(tris.len());
    let mut stack: Vec<([Vertex; 3], u32)> = tris.into_iter().map(|t| (t, 0)).collect();
    while let Some((tri, depth)) = stack.pop() {
        let too_long = longest_edge_sq(&tri) > max_sq;
        if !too_long || depth >= MAX_SPLIT_DEPTH || out.len() + stack.len() + 4 > MAX_TRIANGLES {
            out.push(tri);
            continue;
        }
        let [a, b, c] = tri;
        let ab = lerp_vertex(&a, &b, 0.5);
        let bc = lerp_vertex(&b, &c, 0.5);
        let ca = lerp_vertex(&c, &a, 0.5);
        stack.push(([a, ab, ca], depth + 1));
        stack.push(([ab, b, bc], depth + 1));
        stack.push(([ca, bc, c], depth + 1));
        stack.push(([ab, bc, ca], depth + 1));
    }
    out
}

/// Project a flat mesh: split it into a grid of small triangles, then move every vertex.
fn project_mesh(proj: &Projection3d, mesh: &Mesh) -> Mesh {
    let max_edge = (proj.extent / GRID_CELLS).max(4.0);
    let tris = subdivide(triangles(mesh), max_edge);
    let mut out = mesh_from(mesh.texture_id, &tris);
    let shade = proj.front_shade();
    for vertex in &mut out.vertices {
        vertex.pos = proj.project(vertex.pos.x, vertex.pos.y, 0.0);
        vertex.color = scale_rgb(vertex.color, shade);
    }
    out
}

fn finite_pt(p: Pt) -> bool {
    p.0.is_finite() && p.1.is_finite()
}

/// A contour without non-finite points, repeated points or a repeated closing point.
fn clean(contour: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(contour.len());
    for &p in contour {
        if !finite_pt(p) {
            continue;
        }
        if out
            .last()
            .is_none_or(|q| (q.0 - p.0).abs() > 1e-3 || (q.1 - p.1).abs() > 1e-3)
        {
            out.push(p);
        }
    }
    while out.len() > 1 {
        let (Some(first), Some(last)) = (out.first(), out.last()) else {
            break;
        };
        if (first.0 - last.0).abs() <= 1e-3 && (first.1 - last.1).abs() <= 1e-3 {
            out.pop();
        } else {
            break;
        }
    }
    out
}

fn inside(point: Pt, poly: &[Pt]) -> bool {
    let mut hit = false;
    for (i, &a) in poly.iter().enumerate() {
        let Some(&b) = poly.get((i + 1) % poly.len()) else {
            continue;
        };
        if (a.1 > point.1) != (b.1 > point.1) {
            let t = (point.1 - a.1) / (b.1 - a.1);
            if point.0 < a.0 + t * (b.0 - a.0) {
                hit = !hit;
            }
        }
    }
    hit
}

fn signed_area(poly: &[Pt]) -> f32 {
    let mut sum = 0.0;
    for (i, a) in poly.iter().enumerate() {
        if let Some(b) = poly.get((i + 1) % poly.len()) {
            sum += a.0 * b.1 - b.0 * a.1;
        }
    }
    sum * 0.5
}

/// A cleaned contour with the side of its edges that faces into the fill.
struct Ring {
    pts: Vec<Pt>,
    /// Multiplies the left normal `(-dy, dx)` of an edge to point into the fill.
    inward: f32,
}

fn rings(contours: &[Vec<Pt>]) -> Vec<Ring> {
    let cleaned: Vec<Vec<Pt>> = contours
        .iter()
        .map(|c| clean(c))
        .filter(|c| c.len() >= 3)
        .collect();
    if cleaned.iter().map(Vec::len).sum::<usize>() > MAX_EDGES {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(cleaned.len());
    for (i, pts) in cleaned.iter().enumerate() {
        let Some(&sample) = pts.first() else {
            continue;
        };
        let nesting = cleaned
            .iter()
            .enumerate()
            .filter(|(j, other)| *j != i && inside(sample, other))
            .count();
        let hole = nesting % 2 == 1;
        let counter = signed_area(pts) > 0.0;
        let inward = if counter != hole { 1.0 } else { -1.0 };
        out.push(Ring {
            pts: pts.clone(),
            inward,
        });
    }
    out
}

/// Unit inward normal of the edge `a -> b`, or `None` when it has no length.
fn edge_inward(ring: &Ring, a: Pt, b: Pt) -> Option<(f32, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if !(len.is_finite() && len > 1e-4) {
        return None;
    }
    Some((-dy / len * ring.inward, dx / len * ring.inward))
}

fn push_quad(mesh: &mut Mesh, corners: [Pos2; 4], colors: [Color32; 4]) {
    if corners
        .iter()
        .any(|p| !(p.x.is_finite() && p.y.is_finite()))
    {
        return;
    }
    let base = mesh.vertices.len() as u32;
    for (pos, color) in corners.into_iter().zip(colors) {
        mesh.vertices.push(Vertex {
            pos,
            uv: WHITE_UV,
            color,
        });
    }
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base, base + 2, base + 3);
}

fn with_alpha(color: Color32, k: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let a = (f32::from(a) * k.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// The extruded sides, far ones first, in one mesh.
fn side_mesh(proj: &Projection3d, rings: &[Ring], opacity: f32) -> Mesh {
    let mut mesh = Mesh::default();
    if proj.depth < 0.5 {
        return mesh;
    }
    let mut quads: Vec<(f32, [Pos2; 4], Color32)> = Vec::new();
    for ring in rings {
        let n = ring.pts.len();
        for (i, &a) in ring.pts.iter().enumerate() {
            let Some(&b) = ring.pts.get((i + 1) % n) else {
                continue;
            };
            let Some(inward) = edge_inward(ring, a, b) else {
                continue;
            };
            let normal = proj.rotate([-inward.0, -inward.1, 0.0]);
            let mid = proj.rotate([
                (a.0 + b.0) * 0.5 - proj.center.x,
                (a.1 + b.1) * 0.5 - proj.center.y,
                -proj.depth * 0.5,
            ]);
            let to_camera = match proj.focal {
                Some(d) => [-mid[0], -mid[1], d - mid[2]],
                None => [0.0, 0.0, 1.0],
            };
            let facing =
                normal[0] * to_camera[0] + normal[1] * to_camera[1] + normal[2] * to_camera[2];
            if facing <= 1e-3 {
                continue;
            }
            let lit = (normal[0] * LIGHT[0] + normal[1] * LIGHT[1] + normal[2] * LIGHT[2])
                .clamp(0.0, 1.0);
            let color = with_alpha(scale_rgb(proj.depth_color, 0.55 + 0.45 * lit), opacity);
            quads.push((
                mid[2],
                [
                    proj.project(a.0, a.1, 0.0),
                    proj.project(b.0, b.1, 0.0),
                    proj.project(b.0, b.1, -proj.depth),
                    proj.project(a.0, a.1, -proj.depth),
                ],
                color,
            ));
        }
    }
    quads.sort_by(|x, y| x.0.total_cmp(&y.0));
    for (_, corners, color) in quads {
        push_quad(&mut mesh, corners, [color; 4]);
    }
    mesh
}

/// The shaded band along the edge: light on the edges facing the top left, dark opposite.
fn bevel_mesh(proj: &Projection3d, rings: &[Ring], bevel: &BevelPx, opacity: f32) -> Mesh {
    let mut mesh = Mesh::default();
    if !(bevel.width >= 0.5 && bevel.height > 0.0) {
        return mesh;
    }
    let strength = (bevel.height / 24.0).clamp(0.1, 1.0) * 0.6;
    for ring in rings {
        let n = ring.pts.len();
        // Inward normal of every edge, and the mitred inset of every vertex.
        let normals: Vec<Option<(f32, f32)>> = ring
            .pts
            .iter()
            .enumerate()
            .map(|(i, &a)| {
                ring.pts
                    .get((i + 1) % n)
                    .and_then(|&b| edge_inward(ring, a, b))
            })
            .collect();
        let inset: Vec<Pt> = ring
            .pts
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let prev = normals.get((i + n - 1) % n).copied().flatten();
                let next = normals.get(i).copied().flatten();
                let (nx, ny) = match (prev, next) {
                    (Some(p), Some(q)) => {
                        let (sx, sy) = (p.0 + q.0, p.1 + q.1);
                        let len = (sx * sx + sy * sy).sqrt();
                        if len < 1e-3 {
                            q
                        } else {
                            let k = 1.0 / (len * 0.5).max(0.5);
                            (sx / len * k, sy / len * k)
                        }
                    }
                    (Some(v), None) | (None, Some(v)) => v,
                    (None, None) => (0.0, 0.0),
                };
                (p.0 + nx * bevel.width, p.1 + ny * bevel.width)
            })
            .collect();
        for (i, &a) in ring.pts.iter().enumerate() {
            let j = (i + 1) % n;
            let (Some(&b), Some(&ia), Some(&ib), Some(Some(inward))) =
                (ring.pts.get(j), inset.get(i), inset.get(j), normals.get(i))
            else {
                continue;
            };
            // Facing the light (top left) lightens, facing away darkens.
            let facing = -inward.0 * -0.6 + -inward.1 * -0.8;
            if facing.abs() < 0.08 {
                continue;
            }
            let tone = if facing > 0.0 {
                Color32::WHITE
            } else {
                Color32::BLACK
            };
            let a_edge = (strength * facing.abs() * opacity).clamp(0.0, 1.0);
            let at = |k: f32| with_alpha(tone, a_edge * k);
            let p = |q: Pt| proj.project(q.0, q.1, 0.0);
            match bevel.profile {
                BevelProfile::Round => {
                    push_quad(
                        &mut mesh,
                        [p(a), p(b), p(ib), p(ia)],
                        [at(1.0), at(1.0), at(0.0), at(0.0)],
                    );
                }
                BevelProfile::Chamfer => {
                    push_quad(
                        &mut mesh,
                        [p(a), p(b), p(ib), p(ia)],
                        [at(0.8), at(0.8), at(0.8), at(0.8)],
                    );
                }
                BevelProfile::Step => {
                    let ma = ((a.0 + ia.0) * 0.5, (a.1 + ia.1) * 0.5);
                    let mb = ((b.0 + ib.0) * 0.5, (b.1 + ib.1) * 0.5);
                    push_quad(
                        &mut mesh,
                        [p(a), p(b), p(mb), p(ma)],
                        [at(1.0), at(1.0), at(1.0), at(1.0)],
                    );
                    push_quad(
                        &mut mesh,
                        [p(ma), p(mb), p(ib), p(ia)],
                        [at(0.5), at(0.5), at(0.5), at(0.5)],
                    );
                }
            }
        }
    }
    mesh
}

/// Draw the projected object: sides, reflection, face, bevel.
///
/// `base` and `reflection` are the flat meshes in screen space; `contours` the outline.
pub(super) fn paint(
    painter: &Painter,
    proj: &Projection3d,
    base: &Mesh,
    reflection: Option<&Mesh>,
    contours: &[Vec<Pt>],
) {
    let opacity = f32::from(base.vertices.iter().map(|v| v.color.a()).max().unwrap_or(0)) / 255.0;
    let rings = rings(contours);
    let sides = side_mesh(proj, &rings, opacity);
    // The reflection lies behind the object, so it goes down first and the extruded
    // sides and the face cover it where they overlap.
    if let Some(reflection) = reflection.filter(|m| !m.is_empty()) {
        painter.add(egui::Shape::mesh(project_mesh(proj, reflection)));
    }
    if !sides.is_empty() {
        painter.add(egui::Shape::mesh(sides));
    }
    painter.add(egui::Shape::mesh(project_mesh(proj, base)));
    if let Some(bevel) = &proj.bevel {
        let band = bevel_mesh(proj, &rings, bevel, opacity);
        if !band.is_empty() {
            painter.add(egui::Shape::mesh(band));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::Bevel;

    fn rect() -> egui::Rect {
        egui::Rect::from_min_size(pos2(100.0, 100.0), egui::vec2(200.0, 100.0))
    }

    fn effect(rot_x: f32, rot_y: f32, perspective: f32) -> Effect3d {
        Effect3d {
            rot_x,
            rot_y,
            perspective,
            depth: 10.0,
            bevel: Some(Bevel {
                profile: BevelProfile::Round,
                width: 4.0,
                height: 4.0,
            }),
            ..Effect3d::default()
        }
    }

    #[test]
    fn a_tiny_perspective_falls_back_to_orthographic_and_stays_finite() {
        for (persp, r) in [
            (1e-38_f32, rect()),
            (
                1.0,
                egui::Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1e37, 1e37)),
            ),
        ] {
            let proj = Projection3d::new(&effect(20.0, 0.0, persp), r, 1.0).unwrap();
            assert!(proj.focal.is_none(), "overflowing focal distance dropped");
            let p = proj.project(r.min.x + 10.0, r.min.y + 10.0, 5.0);
            assert!(p.x.is_finite() && p.y.is_finite());
        }
    }

    #[test]
    fn zero_tilt_projects_to_the_same_point() {
        let proj = Projection3d::new(&effect(0.0, 0.0, 0.0), rect(), 1.0).unwrap();
        let p = proj.project(120.0, 130.0, 0.0);
        assert!((p.x - 120.0).abs() < 1e-3 && (p.y - 130.0).abs() < 1e-3);
    }

    #[test]
    fn turning_about_the_vertical_axis_narrows_the_width() {
        let proj = Projection3d::new(&effect(0.0, 60.0, 0.0), rect(), 1.0).unwrap();
        let left = proj.project(100.0, 150.0, 0.0);
        let right = proj.project(300.0, 150.0, 0.0);
        assert!(
            (right.x - left.x - 100.0).abs() < 1e-2,
            "{left:?} {right:?}"
        );
        assert!((left.y - 150.0).abs() < 1e-3);
    }

    #[test]
    fn perspective_makes_the_near_side_larger() {
        // rot_y positive moves the right side away, so the left edge is taller.
        let proj = Projection3d::new(&effect(0.0, 50.0, 60.0), rect(), 1.0).unwrap();
        let left_h = proj.project(100.0, 200.0, 0.0).y - proj.project(100.0, 100.0, 0.0).y;
        let right_h = proj.project(300.0, 200.0, 0.0).y - proj.project(300.0, 100.0, 0.0).y;
        assert!(left_h > right_h + 5.0, "{left_h} {right_h}");
    }

    #[test]
    fn positive_rot_x_moves_the_top_away() {
        let proj = Projection3d::new(&effect(50.0, 0.0, 60.0), rect(), 1.0).unwrap();
        let top_w = proj.project(300.0, 100.0, 0.0).x - proj.project(100.0, 100.0, 0.0).x;
        let bottom_w = proj.project(300.0, 200.0, 0.0).x - proj.project(100.0, 200.0, 0.0).x;
        assert!(bottom_w > top_w + 5.0, "{top_w} {bottom_w}");
    }

    #[test]
    fn inert_or_hostile_input_gives_nothing_to_project() {
        assert!(Projection3d::new(&Effect3d::default(), rect(), 1.0).is_none());
        let depth_only = Effect3d {
            depth: 50.0,
            perspective: 50.0,
            ..Effect3d::default()
        };
        assert!(Projection3d::new(&depth_only, rect(), 1.0).is_none());
        assert!(Projection3d::new(&effect(10.0, 0.0, 0.0), rect(), f32::NAN).is_none());
        assert!(Projection3d::new(&effect(10.0, 0.0, 0.0), rect(), 0.0).is_none());
        let empty = egui::Rect::from_min_size(pos2(f32::NAN, 0.0), egui::vec2(10.0, 10.0));
        assert!(Projection3d::new(&effect(10.0, 0.0, 0.0), empty, 1.0).is_none());
        // Out of range numbers are clamped, not rejected.
        let proj = Projection3d::new(&effect(500.0, 0.0, 1.0e9), rect(), 1.0).unwrap();
        let p = proj.project(300.0, 200.0, 0.0);
        assert!(p.x.is_finite() && p.y.is_finite());
    }

    #[test]
    fn subdividing_a_quad_gives_about_an_eight_by_eight_grid() {
        let mut mesh = Mesh::default();
        mesh.add_rect_with_uv(
            rect(),
            egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let proj = Projection3d::new(&effect(0.0, 40.0, 50.0), rect(), 1.0).unwrap();
        let out = project_mesh(&proj, &mesh);
        let tris = out.indices.len() / 3;
        assert!((64..=1024).contains(&tris), "{tris}");
        assert!(out.vertices.iter().all(|v| v.pos.x.is_finite()));
    }

    #[test]
    fn subdivision_is_capped() {
        let mut mesh = Mesh::default();
        let huge = egui::Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1.0e7, 1.0e7));
        mesh.add_rect_with_uv(
            huge,
            egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let tris = subdivide(triangles(&mesh), 4.0);
        assert!(tris.len() <= MAX_TRIANGLES);
    }

    #[test]
    fn sides_show_only_faces_turned_to_the_viewer() {
        let contour = vec![vec![
            (100.0, 100.0),
            (300.0, 100.0),
            (300.0, 200.0),
            (100.0, 200.0),
        ]];
        let rings = rings(&contour);
        assert_eq!(rings.len(), 1);
        // Turned right side away: the left side (hidden) and the right side swap visibility.
        let proj = Projection3d::new(&effect(0.0, 40.0, 0.0), rect(), 1.0).unwrap();
        let sides = side_mesh(&proj, &rings, 1.0);
        // One visible side face: one quad.
        assert_eq!(sides.indices.len(), 6, "{}", sides.indices.len());
        // No tilt and an orthographic view: the sides face away or edge-on, nothing is drawn.
        let flat = Projection3d::new(&effect(0.0, 0.0, 0.0), rect(), 1.0).unwrap();
        assert!(side_mesh(&flat, &rings, 1.0).is_empty());
    }

    #[test]
    fn a_bevel_shades_light_and_dark_edges() {
        let contour = vec![vec![
            (100.0, 100.0),
            (300.0, 100.0),
            (300.0, 200.0),
            (100.0, 200.0),
        ]];
        let rings = rings(&contour);
        let e = Effect3d {
            bevel: Some(Bevel {
                profile: BevelProfile::Chamfer,
                width: 10.0,
                height: 10.0,
            }),
            ..Effect3d::default()
        };
        let proj = Projection3d::new(&e, rect(), 1.0).unwrap();
        let bevel = proj.bevel.unwrap();
        let mesh = bevel_mesh(&proj, &rings, &bevel, 1.0);
        assert_eq!(mesh.indices.len(), 4 * 6);
        let light = mesh.vertices.iter().filter(|v| v.color.r() > 0).count();
        let dark = mesh
            .vertices
            .iter()
            .filter(|v| v.color.r() == 0 && v.color.a() > 0)
            .count();
        assert!(light > 0 && dark > 0);
    }

    #[test]
    fn a_hole_is_beveled_towards_the_fill() {
        let outer = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        let hole = vec![(30.0, 30.0), (70.0, 30.0), (70.0, 70.0), (30.0, 70.0)];
        let r = rings(&[outer, hole]);
        assert_eq!(r.len(), 2);
        let outer_edge = edge_inward(&r[0], r[0].pts[0], r[0].pts[1]).unwrap();
        let hole_edge = edge_inward(&r[1], r[1].pts[0], r[1].pts[1]).unwrap();
        // Top edges: the outer one's fill is below it, the hole's fill is above it.
        assert!(
            outer_edge.1 > 0.0 && hole_edge.1 < 0.0,
            "{outer_edge:?} {hole_edge:?}"
        );
    }
}
