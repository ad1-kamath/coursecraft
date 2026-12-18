//! The post-pass on an item's painted meshes: animation scale, rotation and flips, the
//! shaped-reveal mask and the colour tint.
//!
//! Everything an item paints is tessellated into meshes (text and images become textured
//! meshes), so the same pass turns, scales, masks and tints shapes, text, pictures and video
//! alike, on native, wasm and the offscreen rasteriser. Masks clip the triangles against
//! convex polygons (Sutherland–Hodgman), interpolating position, texture coordinate and colour,
//! so no render-to-texture is needed.

use std::collections::{HashMap, HashSet};

use coursecraft_logic::Tint;
use egui::emath::Rot2;
use egui::epaint::{Mesh, Vertex};
use egui::{Color32, Pos2, Rect, pos2};

use crate::paint::{MAX_OUTLINE_EDGES, edge_key, pos_key};
use crate::shape_fill::MAX_SHADED_FILL_VERTICES;

/// How to change the meshes an item painted.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MeshPost<'a> {
    /// Pivot for scale, rotation and flips (the item's frame centre, on screen).
    pub centre: Pos2,
    /// Horizontal and vertical scale, applied first, in the item's own axes.
    pub scale: (f32, f32),
    /// Clockwise degrees, applied after the scale.
    pub rotation: f32,
    pub flip_h: bool,
    pub flip_v: bool,
    /// Screen-space translation applied after scale/rotation/flips and before mask.
    pub offset: egui::Vec2,
    /// Screen-space convex polygons; only their inside is kept. Applied after the transform.
    pub mask: Option<&'a [Vec<Pos2>]>,
    pub tint: Option<Tint>,
    /// Multiplies every colour (premultiplied), for whole-slide fades in transitions.
    pub opacity: f32,
}

impl MeshPost<'_> {
    /// Only a rotation and flips.
    pub(crate) const fn turn(centre: Pos2, rotation: f32, flip_h: bool, flip_v: bool) -> Self {
        Self {
            centre,
            scale: (1.0, 1.0),
            rotation,
            flip_h,
            flip_v,
            offset: egui::Vec2::ZERO,
            mask: None,
            tint: None,
            opacity: 1.0,
        }
    }

    /// The pass for the text of a flipped item: never mirrored. The item's own
    /// pass rotates and then mirrors; one mirror turns the object the other way
    /// on screen, so text that skips it is turned by the opposite angle to stay
    /// glued to its object. Two mirrors cancel and the text keeps the angle.
    pub(crate) fn unmirrored_text(self) -> Self {
        // One flip turns the object the other way; two flips cancel out.
        let rotation = if self.flip_h == self.flip_v {
            self.rotation
        } else {
            -self.rotation
        };
        Self {
            rotation,
            flip_h: false,
            flip_v: false,
            ..self
        }
    }

    /// Whether the scale changes anything.
    pub(crate) fn scales(&self) -> bool {
        self.scale != (1.0, 1.0)
    }

    /// Apply the pass to `mesh`, returning the result (empty when the mask hides it all).
    pub(crate) fn apply(&self, mut mesh: Mesh, pixels_per_point: f32) -> Mesh {
        if self.scales() {
            let (sx, sy) = self.scale;
            let c = self.centre;
            for v in &mut mesh.vertices {
                v.pos = pos2(c.x + (v.pos.x - c.x) * sx, c.y + (v.pos.y - c.y) * sy);
            }
        }
        let radians = if self.rotation.is_finite() {
            self.rotation.to_radians()
        } else {
            0.0
        };
        if radians != 0.0 {
            mesh.rotate(Rot2::from_angle(radians), self.centre);
        }
        if self.flip_h || self.flip_v {
            let c = self.centre;
            for vertex in &mut mesh.vertices {
                if self.flip_h {
                    vertex.pos.x = 2.0 * c.x - vertex.pos.x;
                }
                if self.flip_v {
                    vertex.pos.y = 2.0 * c.y - vertex.pos.y;
                }
            }
            if self.flip_h != self.flip_v {
                for triangle in mesh.indices.as_chunks_mut::<3>().0 {
                    let [a, _, c] = triangle;
                    std::mem::swap(a, c);
                }
            }
        }
        if self.offset != egui::Vec2::ZERO && self.offset.x.is_finite() && self.offset.y.is_finite()
        {
            for v in &mut mesh.vertices {
                v.pos += self.offset;
            }
        }
        if let Some(polys) = self.mask {
            mesh = clip_mesh(&mesh, polys);
        }
        if let Some(tint) = self.tint {
            tint_mesh(&mut mesh, tint);
        }
        if self.opacity < 1.0 {
            let a = if self.opacity.is_finite() {
                self.opacity.max(0.0)
            } else {
                1.0
            };
            for v in &mut mesh.vertices {
                v.color = v.color.linear_multiply(a);
            }
        }
        let sx = if self.scale.0.is_finite() {
            self.scale.0.abs()
        } else {
            1.0
        };
        let sy = if self.scale.1.is_finite() {
            self.scale.1.abs()
        } else {
            1.0
        };
        let max_scale = sx.max(sy).max(1.0);
        feather_textured_outline(&mut mesh, pixels_per_point, max_scale);
        mesh
    }
}

type PosKey = (u32, u32);
type EdgeKey = (PosKey, PosKey);
type CornerOffsets = HashMap<PosKey, (egui::Vec2, egui::Vec2)>;

struct FeatheredEdge {
    a: Vertex,
    b: Vertex,
    normal: egui::Vec2,
    len: f32,
}

/// Add a ~1 physical pixel anti-aliasing feather strip along non-axis-aligned outline
/// edges of textured, non-font meshes.
fn feather_textured_outline(mesh: &mut Mesh, pixels_per_point: f32, max_scale: f32) {
    if mesh.texture_id == egui::TextureId::default()
        || mesh.is_empty()
        || mesh.indices.len() < 3
        || !pixels_per_point.is_finite()
        || pixels_per_point <= 0.0
    {
        return;
    }
    let pixel_size = 1.0 / pixels_per_point;
    if !pixel_size.is_finite() || pixel_size <= 0.0 {
        return;
    }
    if mesh.vertices.len() >= MAX_SHADED_FILL_VERTICES {
        return;
    }
    let tris = mesh.indices.as_chunks::<3>().0;
    if tris.is_empty() || tris.len() > MAX_SHADED_FILL_VERTICES / 3 {
        return;
    }

    let Some(outline_edges) = collect_outline_edges(mesh, tris) else {
        return;
    };
    let (pinned, feathered) = filter_feathered_edges(&outline_edges, pixel_size, max_scale);
    if feathered.is_empty() {
        return;
    }

    let new_verts = feathered.len().saturating_mul(4);
    let total_verts = mesh.vertices.len().saturating_add(new_verts);
    if total_verts > MAX_SHADED_FILL_VERTICES || u32::try_from(total_verts).is_err() {
        return;
    }

    let offsets = compute_corner_offsets(&feathered, &pinned, pixel_size);
    for v in &mut mesh.vertices {
        if let Some(&(inset, _)) = offsets.get(&pos_key(v.pos)) {
            v.pos += inset;
        }
    }
    emit_feather_strips(mesh, &feathered, &offsets);
}

fn is_finite_pos(p: Pos2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn collect_outline_edges(mesh: &Mesh, tris: &[[u32; 3]]) -> Option<Vec<(Vertex, Vertex, Pos2)>> {
    let mut edge_counts: HashMap<EdgeKey, u8> = HashMap::new();
    for tri in tris {
        let (Some(a), Some(b), Some(c)) = (
            mesh.vertices.get(tri[0] as usize),
            mesh.vertices.get(tri[1] as usize),
            mesh.vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        if !is_finite_pos(a.pos) || !is_finite_pos(b.pos) || !is_finite_pos(c.pos) {
            continue;
        }
        for (p, q) in [(a.pos, b.pos), (b.pos, c.pos), (c.pos, a.pos)] {
            if pos_key(p) == pos_key(q) {
                continue;
            }
            let count = edge_counts.entry(edge_key(p, q)).or_insert(0);
            *count = (*count).saturating_add(1).min(2);
        }
    }

    let mut outline_edges = Vec::new();
    for tri in tris {
        let (Some(&a), Some(&b), Some(&c)) = (
            mesh.vertices.get(tri[0] as usize),
            mesh.vertices.get(tri[1] as usize),
            mesh.vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        if !is_finite_pos(a.pos) || !is_finite_pos(b.pos) || !is_finite_pos(c.pos) {
            continue;
        }
        for (u, v, opp) in [(a, b, c.pos), (b, c, a.pos), (c, a, b.pos)] {
            if pos_key(u.pos) == pos_key(v.pos) {
                continue;
            }
            if edge_counts.get(&edge_key(u.pos, v.pos)).copied() == Some(1) {
                outline_edges.push((u, v, opp));
                if outline_edges.len() > MAX_OUTLINE_EDGES {
                    return None;
                }
            }
        }
    }
    (!outline_edges.is_empty()).then_some(outline_edges)
}

fn filter_feathered_edges(
    outline_edges: &[(Vertex, Vertex, Pos2)],
    pixel_size: f32,
    max_scale: f32,
) -> (HashSet<PosKey>, Vec<FeatheredEdge>) {
    const AXIS_SIN_TOL: f32 = 0.005;
    let endcap_limit = 2.0 * pixel_size * max_scale;

    let mut pinned = HashSet::new();
    let mut feathered = Vec::new();
    for &(a, b, opp) in outline_edges {
        let d = b.pos - a.pos;
        let len = d.length();
        if !len.is_finite() || len <= 1e-5 {
            continue;
        }
        let perp = egui::vec2(-d.y / len, d.x / len);
        let side = perp.dot(opp - a.pos);
        if !side.is_finite() || side.abs() <= 1e-6 {
            continue;
        }
        let normal = if side > 0.0 { -perp } else { perp };
        if a.color.a() == 0 && b.color.a() == 0 {
            continue;
        }
        if (a.color.a() == 0 || b.color.a() == 0) && len <= endcap_limit {
            continue;
        }
        if d.x.abs().min(d.y.abs()) <= len * AXIS_SIN_TOL {
            pinned.insert(pos_key(a.pos));
            pinned.insert(pos_key(b.pos));
            continue;
        }
        feathered.push(FeatheredEdge { a, b, normal, len });
    }
    (pinned, feathered)
}

fn compute_corner_offsets(
    feathered: &[FeatheredEdge],
    pinned: &HashSet<PosKey>,
    pixel_size: f32,
) -> CornerOffsets {
    struct CornerAccum {
        normals: Vec<egui::Vec2>,
        min_len: f32,
    }

    let half = 0.5 * pixel_size;
    let mut corners: HashMap<PosKey, CornerAccum> = HashMap::new();
    for edge in feathered {
        for p in [edge.a.pos, edge.b.pos] {
            let entry = corners.entry(pos_key(p)).or_insert_with(|| CornerAccum {
                normals: Vec::with_capacity(2),
                min_len: edge.len,
            });
            entry.normals.push(edge.normal);
            entry.min_len = entry.min_len.min(edge.len);
        }
    }

    let mut offsets = HashMap::with_capacity(corners.len());
    for (key, acc) in corners {
        let miter = miter_from_normals(&acc.normals);
        let (inset, outset) = if pinned.contains(&key) {
            (egui::Vec2::ZERO, miter * pixel_size)
        } else {
            let in_d = half.min(acc.min_len * 0.25);
            (-miter * in_d, miter * half)
        };
        let inset = if inset.x.is_finite() && inset.y.is_finite() {
            inset
        } else {
            egui::Vec2::ZERO
        };
        let outset = if outset.x.is_finite() && outset.y.is_finite() {
            outset
        } else {
            egui::Vec2::ZERO
        };
        offsets.insert(key, (inset, outset));
    }
    offsets
}

fn miter_from_normals(normals: &[egui::Vec2]) -> egui::Vec2 {
    match normals {
        [] => egui::Vec2::ZERO,
        [n1] => *n1,
        [n1, n2] => {
            let sum = *n1 + *n2;
            let denom = 1.0 + n1.dot(*n2);
            if denom > 0.25 {
                let m = sum / denom;
                let m_len = m.length();
                if m_len > 2.0 && m_len.is_finite() {
                    m * (2.0 / m_len)
                } else {
                    m
                }
            } else {
                let s_len = sum.length();
                if s_len > 1e-6 && s_len.is_finite() {
                    sum * (2.0 / s_len)
                } else {
                    *n1 * 2.0
                }
            }
        }
        [first, ..] => {
            let avg = normals
                .iter()
                .copied()
                .fold(egui::Vec2::ZERO, |sum, n| sum + n);
            let len = avg.length();
            if len > 1e-6 && len.is_finite() {
                avg / len
            } else {
                *first
            }
        }
    }
}

fn emit_feather_strips(mesh: &mut Mesh, feathered: &[FeatheredEdge], offsets: &CornerOffsets) {
    for edge in feathered {
        let (a, b) = (edge.a, edge.b);
        let (inset_a, outset_a) = offsets
            .get(&pos_key(a.pos))
            .copied()
            .unwrap_or((egui::Vec2::ZERO, egui::Vec2::ZERO));
        let (inset_b, outset_b) = offsets
            .get(&pos_key(b.pos))
            .copied()
            .unwrap_or((egui::Vec2::ZERO, egui::Vec2::ZERO));
        let Ok(base) = u32::try_from(mesh.vertices.len()) else {
            break;
        };
        let a_in = Vertex {
            pos: a.pos + inset_a,
            uv: a.uv,
            color: a.color,
        };
        let b_in = Vertex {
            pos: b.pos + inset_b,
            uv: b.uv,
            color: b.color,
        };
        let b_out = Vertex {
            pos: b.pos + outset_b,
            uv: b.uv,
            color: Color32::TRANSPARENT,
        };
        let a_out = Vertex {
            pos: a.pos + outset_a,
            uv: a.uv,
            color: Color32::TRANSPARENT,
        };
        mesh.vertices.extend([a_in, b_in, b_out, a_out]);
        mesh.indices.extend([
            base,
            base.saturating_add(1),
            base.saturating_add(2),
            base,
            base.saturating_add(2),
            base.saturating_add(3),
        ]);
    }
}

/// Move every vertex colour toward the tint colour, keeping alpha (colours are premultiplied).
pub(crate) fn tint_mesh(mesh: &mut Mesh, tint: Tint) {
    let k = if tint.amount.is_finite() {
        tint.amount.clamp(0.0, 1.0)
    } else {
        return;
    };
    if k == 0.0 {
        return;
    }
    for v in &mut mesh.vertices {
        let [r, g, b, a] = v.color.to_array();
        let target = |t: u8| f32::from(t) * f32::from(a) / 255.0;
        let mix = |c: u8, t: u8| (f32::from(c) + (target(t) - f32::from(c)) * k).round() as u8;
        v.color = Color32::from_rgba_premultiplied(
            mix(r, tint.rgb[0]),
            mix(g, tint.rgb[1]),
            mix(b, tint.rgb[2]),
            a,
        );
    }
}

/// Keep only the parts of `mesh` inside `polys` (convex, either winding, not overlapping).
pub(crate) fn clip_mesh(mesh: &Mesh, polys: &[Vec<Pos2>]) -> Mesh {
    let mut out = Mesh::with_texture(mesh.texture_id);
    if mesh.vertices.is_empty() || mesh.indices.is_empty() {
        return out;
    }
    let clips: Vec<Clip<'_>> = polys.iter().filter_map(|p| Clip::new(p)).collect();
    let Some(first_clip) = clips.first() else {
        return out;
    };
    let mut overall = first_clip.bounds;
    for clip in &clips[1..] {
        overall = overall.union(clip.bounds);
    }
    let mut work: Vec<Vertex> = Vec::with_capacity(16);
    let mut next: Vec<Vertex> = Vec::with_capacity(16);
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (Some(a), Some(b), Some(c)) = (
            mesh.vertices.get(tri[0] as usize),
            mesh.vertices.get(tri[1] as usize),
            mesh.vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        let bounds = Rect::from_points(&[a.pos, b.pos, c.pos]);
        if !overall.intersects(bounds) {
            continue;
        }
        for clip in &clips {
            if !clip.bounds.intersects(bounds) {
                continue;
            }
            work.clear();
            work.extend([*a, *b, *c]);
            if !clip.contains_all(&work) {
                for edge in 0..clip.points.len() {
                    clip.cut(edge, &work, &mut next);
                    std::mem::swap(&mut work, &mut next);
                    if work.len() < 3 {
                        break;
                    }
                }
            }
            push_fan(&mut out, &work);
        }
    }
    out
}

/// The part of convex polygon `subject` inside convex polygon `clip` (either winding).
/// Empty when they do not overlap or `clip` is degenerate.
pub(crate) fn intersect_convex(subject: &[Pos2], clip: &[Pos2]) -> Vec<Pos2> {
    let Some(edges) = Clip::new(clip) else {
        return Vec::new();
    };
    let mut work: Vec<Pos2> = subject.to_vec();
    for i in 0..edges.points.len() {
        if work.len() < 3 {
            return Vec::new();
        }
        let mut next = Vec::with_capacity(work.len() + 2);
        let mut prev = work[work.len() - 1];
        let mut prev_d = edges.side(i, prev);
        for &cur in &work {
            let d = edges.side(i, cur);
            if d >= 0.0 {
                if prev_d < 0.0 {
                    let k = prev_d / (prev_d - d);
                    next.push(pos2(
                        prev.x + (cur.x - prev.x) * k,
                        prev.y + (cur.y - prev.y) * k,
                    ));
                }
                next.push(cur);
            } else if prev_d >= 0.0 {
                let k = prev_d / (prev_d - d);
                next.push(pos2(
                    prev.x + (cur.x - prev.x) * k,
                    prev.y + (cur.y - prev.y) * k,
                ));
            }
            prev = cur;
            prev_d = d;
        }
        work = next;
    }
    if work.len() < 3 { Vec::new() } else { work }
}

/// One convex clip polygon with its winding sign.
struct Clip<'a> {
    points: &'a [Pos2],
    sign: f32,
    bounds: Rect,
}

impl<'a> Clip<'a> {
    fn new(points: &'a [Pos2]) -> Option<Self> {
        if points.len() < 3 || points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return None;
        }
        let mut twice = 0.0;
        for (i, p) in points.iter().enumerate() {
            let q = points[(i + 1) % points.len()];
            twice += p.x * q.y - q.x * p.y;
        }
        if twice.abs() < 1e-6 {
            return None;
        }
        Some(Self {
            points,
            sign: twice.signum(),
            bounds: Rect::from_points(points),
        })
    }

    /// Signed distance-like value of `v` against edge `i`: `>= 0` inside.
    fn side(&self, i: usize, v: Pos2) -> f32 {
        let p = self.points[i];
        let q = self.points[(i + 1) % self.points.len()];
        ((q.x - p.x) * (v.y - p.y) - (q.y - p.y) * (v.x - p.x)) * self.sign
    }

    fn contains_all(&self, vs: &[Vertex]) -> bool {
        (0..self.points.len()).all(|i| vs.iter().all(|v| self.side(i, v.pos) >= 0.0))
    }

    /// Clip polygon `input` against edge `i` into `out`.
    fn cut(&self, i: usize, input: &[Vertex], out: &mut Vec<Vertex>) {
        out.clear();
        let Some(&last) = input.last() else {
            return;
        };
        let mut prev = last;
        let mut prev_d = self.side(i, prev.pos);
        for &cur in input {
            let d = self.side(i, cur.pos);
            if d >= 0.0 {
                if prev_d < 0.0 {
                    out.push(cut_intersection(prev, prev_d, cur, d));
                }
                out.push(cur);
            } else if prev_d >= 0.0 {
                out.push(cut_intersection(prev, prev_d, cur, d));
            }
            prev = cur;
            prev_d = d;
        }
    }
}

fn cut_intersection(prev: Vertex, prev_d: f32, cur: Vertex, d: f32) -> Vertex {
    if pos_key(prev.pos) <= pos_key(cur.pos) {
        lerp_vertex(prev, cur, prev_d / (prev_d - d))
    } else {
        lerp_vertex(cur, prev, d / (d - prev_d))
    }
}

fn lerp_vertex(a: Vertex, b: Vertex, t: f32) -> Vertex {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let l = |x: f32, y: f32| x + (y - x) * t;
    let ca = a.color.to_array();
    let cb = b.color.to_array();
    let lc = |i: usize| l(f32::from(ca[i]), f32::from(cb[i])).round() as u8;
    Vertex {
        pos: pos2(l(a.pos.x, b.pos.x), l(a.pos.y, b.pos.y)),
        uv: pos2(l(a.uv.x, b.uv.x), l(a.uv.y, b.uv.y)),
        color: Color32::from_rgba_premultiplied(lc(0), lc(1), lc(2), lc(3)),
    }
}

fn push_fan(out: &mut Mesh, poly: &[Vertex]) {
    if poly.len() < 3 {
        return;
    }
    let Ok(base) = u32::try_from(out.vertices.len()) else {
        return;
    };
    let Ok(n) = u32::try_from(poly.len()) else {
        return;
    };
    out.vertices.extend_from_slice(poly);
    for k in 1..n.saturating_sub(1) {
        out.indices
            .extend([base, base.saturating_add(k), base.saturating_add(k + 1)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_of_a_flipped_item_is_never_mirrored() {
        let c = pos2(50.0, 50.0);
        let one = MeshPost::turn(c, 30.0, false, true).unmirrored_text();
        assert!(!one.flip_h && !one.flip_v);
        assert_eq!(one.rotation, -30.0, "one flip turns the other way");
        let both = MeshPost::turn(c, 30.0, true, true).unmirrored_text();
        assert!(!both.flip_h && !both.flip_v);
        assert_eq!(both.rotation, 30.0, "two flips cancel");
    }

    fn quad(rect: Rect, color: Color32) -> Mesh {
        let mut m = Mesh::default();
        m.add_colored_rect(rect, color);
        m
    }

    fn area(mesh: &Mesh) -> f32 {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| mesh.vertices[i as usize].pos);
                ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() * 0.5
            })
            .sum()
    }

    #[test]
    fn clipping_keeps_the_area_inside_the_polygon() {
        let m = quad(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0)),
            Color32::RED,
        );
        // Left half, as a square in either winding.
        for poly in [
            vec![
                pos2(-10.0, -10.0),
                pos2(50.0, -10.0),
                pos2(50.0, 110.0),
                pos2(-10.0, 110.0),
            ],
            vec![
                pos2(-10.0, 110.0),
                pos2(50.0, 110.0),
                pos2(50.0, -10.0),
                pos2(-10.0, -10.0),
            ],
        ] {
            let out = clip_mesh(&m, &[poly]);
            assert!((area(&out) - 5000.0).abs() < 0.5, "{}", area(&out));
        }
        // A diamond inscribed in the square keeps half its area.
        let diamond = vec![
            pos2(50.0, 0.0),
            pos2(100.0, 50.0),
            pos2(50.0, 100.0),
            pos2(0.0, 50.0),
        ];
        assert!((area(&clip_mesh(&m, &[diamond])) - 5000.0).abs() < 0.5);
        // No polygons, or degenerate ones, hide everything.
        assert!(clip_mesh(&m, &[]).is_empty());
        let line = vec![pos2(0.0, 0.0), pos2(50.0, 50.0), pos2(100.0, 100.0)];
        assert!(clip_mesh(&m, &[line]).is_empty());
        let nan = vec![pos2(f32::NAN, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0)];
        assert!(clip_mesh(&m, &[nan]).is_empty());
    }

    #[test]
    fn clipping_interpolates_uv() {
        let mut m = Mesh::with_texture(egui::TextureId::Managed(1));
        m.add_rect_with_uv(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0)),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let half = vec![
            pos2(0.0, 0.0),
            pos2(50.0, 0.0),
            pos2(50.0, 100.0),
            pos2(0.0, 100.0),
        ];
        let out = clip_mesh(&m, &[half]);
        assert_eq!(out.texture_id, m.texture_id);
        for v in &out.vertices {
            assert!((v.uv.x - v.pos.x / 100.0).abs() < 1e-4);
            assert!((v.uv.y - v.pos.y / 100.0).abs() < 1e-4);
        }
    }

    #[test]
    fn scale_then_turn_about_the_centre() {
        let m = quad(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 50.0)),
            Color32::RED,
        );
        let post = MeshPost {
            scale: (0.5, 1.0),
            ..MeshPost::turn(pos2(50.0, 25.0), 90.0, false, false)
        };
        let out = post.apply(m, 1.0);
        let b = Rect::from_points(&out.vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
        // 50×50 after the scale, still 50×50 after a quarter turn about the centre.
        assert!((b.width() - 50.0).abs() < 1e-3 && (b.height() - 50.0).abs() < 1e-3);
        assert!((b.center() - pos2(50.0, 25.0)).length() < 1e-3);
    }

    #[test]
    fn tint_moves_colour_and_keeps_alpha() {
        let mut m = quad(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::from_rgba_premultiplied(0, 0, 0, 128),
        );
        tint_mesh(
            &mut m,
            Tint {
                rgb: [255, 0, 0],
                amount: 1.0,
            },
        );
        for v in &m.vertices {
            assert_eq!(v.color.to_array(), [128, 0, 0, 128]);
        }
        tint_mesh(
            &mut m,
            Tint {
                rgb: [0, 0, 255],
                amount: f32::NAN,
            },
        );
        assert_eq!(m.vertices[0].color.to_array(), [128, 0, 0, 128]);
    }

    fn textured_quad(rect: Rect, color: Color32) -> Mesh {
        let mut m = Mesh::with_texture(egui::TextureId::Managed(1));
        m.add_rect_with_uv(
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            color,
        );
        m
    }

    #[test]
    fn m99_rotated_textured_mesh_gets_transparent_outer_feather_strip() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 100.0));
        let centre = rect.center();
        let angle = 17.0_f32;
        let inv_rot = Rot2::from_angle(-angle.to_radians());

        for ppp in [1.0_f32, 2.0_f32] {
            let m = textured_quad(rect, Color32::WHITE);
            let out = MeshPost::turn(centre, angle, false, false).apply(m, ppp);

            assert_eq!(out.vertices.len(), 20, "4 original + 16 feather vertices");
            assert_eq!(out.indices.len(), 30, "2 original + 8 feather triangles");

            let mut transparent_count = 0usize;
            let expected_outset = 0.5 / ppp;
            for v in &out.vertices {
                assert!(
                    v.uv.x >= -1e-5 && v.uv.x <= 1.0 + 1e-5,
                    "uv.x out of range: {}",
                    v.uv.x
                );
                assert!(
                    v.uv.y >= -1e-5 && v.uv.y <= 1.0 + 1e-5,
                    "uv.y out of range: {}",
                    v.uv.y
                );
                if v.color.a() == 0 {
                    transparent_count += 1;
                    let local = inv_rot * (v.pos - centre);
                    let outside_dist = (local.x.abs() - 100.0).max(local.y.abs() - 50.0);
                    assert!(
                        (outside_dist - expected_outset).abs() < 0.05,
                        "ppp={ppp}: expected outside distance ~{expected_outset}, got {outside_dist}"
                    );
                }
            }
            assert_eq!(transparent_count, 8, "2 transparent outer verts per edge");
        }
    }

    #[test]
    fn m99_axis_aligned_textured_mesh_is_unchanged() {
        let rect = Rect::from_min_max(pos2(10.0, 20.0), pos2(210.0, 120.0));
        let centre = rect.center();
        for angle in [0.0_f32, 90.0, 180.0, 270.0] {
            let m = textured_quad(rect, Color32::WHITE);
            let out = MeshPost::turn(centre, angle, false, false).apply(m, 1.0);
            assert_eq!(out.vertices.len(), 4, "angle {angle} should stay crisp");
            assert_eq!(out.indices.len(), 6, "angle {angle} should stay crisp");
        }
    }

    #[test]
    fn m99_font_and_soft_edged_meshes_are_not_feathered() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 100.0));
        let centre = rect.center();

        // Untextured/font mesh (TextureId::default()) stays untouched.
        let font_mesh = quad(rect, Color32::WHITE);
        let out_font = MeshPost::turn(centre, 17.0, false, false).apply(font_mesh, 1.0);
        assert_eq!(out_font.vertices.len(), 4);
        assert_eq!(out_font.indices.len(), 6);

        // Textured mesh whose outline vertices already have alpha == 0 stays untouched.
        let soft_mesh = textured_quad(rect, Color32::TRANSPARENT);
        let out_soft = MeshPost::turn(centre, 17.0, false, false).apply(soft_mesh, 1.0);
        assert_eq!(out_soft.vertices.len(), 4);
        assert_eq!(out_soft.indices.len(), 6);
    }

    #[test]
    fn m99_hostile_textured_mesh_inputs_do_not_panic_or_blow_up() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0));
        let centre = rect.center();

        for angle in [17.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for ppp in [1.0, f32::NAN, 0.0, -2.0, f32::INFINITY] {
                let m = textured_quad(rect, Color32::WHITE);
                let out = MeshPost::turn(centre, angle, false, false).apply(m, ppp);
                assert!(out.vertices.len() <= MAX_SHADED_FILL_VERTICES);
                if !ppp.is_finite() || ppp <= 0.0 {
                    assert_eq!(
                        out.vertices.len(),
                        4,
                        "angle={angle}, ppp={ppp}: invalid ppp must not emit feather strips"
                    );
                }
            }
        }

        let zero_rect = Rect::from_min_max(pos2(50.0, 50.0), pos2(50.0, 50.0));
        let out_zero = MeshPost::turn(pos2(50.0, 50.0), 17.0, false, false)
            .apply(textured_quad(zero_rect, Color32::WHITE), 1.0);
        assert_eq!(out_zero.vertices.len(), 4);

        // Huge mesh exceeding MAX_OUTLINE_EDGES returns cleanly without exceeding the cap.
        let mut huge = Mesh::with_texture(egui::TextureId::Managed(1));
        let n = MAX_OUTLINE_EDGES + 10;
        for i in 0..n {
            let x = (i as f32) * 3.0;
            let base = huge.vertices.len() as u32;
            huge.vertices.extend([
                Vertex {
                    pos: pos2(x, 0.0),
                    uv: pos2(0.0, 0.0),
                    color: Color32::WHITE,
                },
                Vertex {
                    pos: pos2(x + 2.0, 0.0),
                    uv: pos2(1.0, 0.0),
                    color: Color32::WHITE,
                },
                Vertex {
                    pos: pos2(x + 1.0, 2.0),
                    uv: pos2(0.5, 1.0),
                    color: Color32::WHITE,
                },
            ]);
            huge.indices.extend([base, base + 1, base + 2]);
        }
        let orig_verts = huge.vertices.len();
        let out_huge = MeshPost::turn(pos2(0.0, 0.0), 17.0, false, false).apply(huge, 1.0);
        assert_eq!(out_huge.vertices.len(), orig_verts);
    }
}
