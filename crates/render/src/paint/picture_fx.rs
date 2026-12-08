//! Soft edges and reflections for pictures.
//!
//! Both work on the picture's triangle mesh, so the editor, the web player and the
//! offscreen renderer draw the same pixels, with or without a shape mask:
//!
//! - A soft edge multiplies every vertex's opacity by a smooth ramp of its distance to
//!   the picture's outline (0 on the edge, 1 at the feather width). Triangles near the
//!   edge are split until they are about a third of the feather wide; triangles that are
//!   certainly inside the full-opacity area are left alone.
//! - A reflection mirrors the (soft-edged) mesh below the picture's bottom edge, cuts it
//!   where the fade reaches nothing, and fades each vertex from the start opacity to 0.
//!   Blur is approximated: the mirrored copy is feathered by the blur width. The picture's
//!   pixels are not blurred.

use egui::epaint::Vertex;
use egui::{Color32, Mesh, Painter, Pos2, pos2};

use crate::shape_fill::MAX_SHADED_FILL_VERTICES;
use crate::shape_geometry::Pt;

/// Feathers narrower than this many screen points are not drawn.
const MIN_FEATHER: f32 = 0.5;
/// The most outline edges a soft edge will measure against.
const MAX_OUTLINE_EDGES: usize = 4096;

/// A reflection in screen points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ReflectionPx {
    /// Opacity at the picture's bottom edge, `0..=1`.
    pub opacity: f32,
    /// Height of the mirrored part.
    pub size: f32,
    /// Space between the picture and its reflection.
    pub gap: f32,
    /// Feather applied to the mirrored copy (the blur approximation).
    pub blur: f32,
}

/// What to add to a picture's plain mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct PictureFx {
    /// Soft edge width in screen points (0 for none).
    pub soft: f32,
    pub reflection: Option<ReflectionPx>,
}

impl PictureFx {
    /// Whether anything needs drawing beyond the plain picture.
    pub(super) fn is_active(&self) -> bool {
        (self.soft.is_finite() && self.soft >= MIN_FEATHER) || self.reflection.is_some()
    }
}

/// Smooth 0..1 ramp.
fn smooth(t: f32) -> f32 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    t * t * (3.0 - 2.0 * t)
}

fn distance_to_segment(p: Pt, a: Pt, b: Pt) -> f32 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let (apx, apy) = (p.0 - a.0, p.1 - a.1);
    let len2 = abx * abx + aby * aby;
    let t = if len2 > 1e-12 {
        ((apx * abx + apy * aby) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (dx, dy) = (apx - abx * t, apy - aby * t);
    (dx * dx + dy * dy).sqrt()
}

fn lerp_vertex(a: &Vertex, b: &Vertex, u: f32) -> Vertex {
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * u).round() as u8;
    Vertex {
        pos: pos2(
            a.pos.x + (b.pos.x - a.pos.x) * u,
            a.pos.y + (b.pos.y - a.pos.y) * u,
        ),
        uv: pos2(
            a.uv.x + (b.uv.x - a.uv.x) * u,
            a.uv.y + (b.uv.y - a.uv.y) * u,
        ),
        color: Color32::from_rgba_premultiplied(
            mix(a.color.r(), b.color.r()),
            mix(a.color.g(), b.color.g()),
            mix(a.color.b(), b.color.b()),
            mix(a.color.a(), b.color.a()),
        ),
    }
}

fn triangles(mesh: &Mesh) -> Vec<[Vertex; 3]> {
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|t| {
            Some([
                *mesh.vertices.get(t[0] as usize)?,
                *mesh.vertices.get(t[1] as usize)?,
                *mesh.vertices.get(t[2] as usize)?,
            ])
        })
        .collect()
}

fn mesh_from(texture_id: egui::TextureId, tris: &[[Vertex; 3]]) -> Mesh {
    let mut out = Mesh {
        texture_id,
        ..Mesh::default()
    };
    for tri in tris {
        let base = out.vertices.len() as u32;
        out.vertices.extend_from_slice(tri);
        out.add_triangle(base, base + 1, base + 2);
    }
    out
}

fn finite_vertex(v: &Vertex) -> bool {
    v.pos.x.is_finite() && v.pos.y.is_finite()
}

/// Fade a picture's mesh to nothing at its outline over `width` points.
///
/// `contours` is the picture's outline in the same space as the mesh. A feather that is
/// too narrow, or an outline that is too detailed to measure, leaves the mesh as it is.
pub(super) fn feather_mesh(mesh: &Mesh, contours: &[Vec<Pt>], width: f32) -> Mesh {
    if !(width.is_finite() && width >= MIN_FEATHER) || mesh.is_empty() {
        return mesh.clone();
    }
    let mut edges: Vec<(Pt, Pt)> = Vec::new();
    for contour in contours {
        let n = contour.len();
        if n < 2 {
            continue;
        }
        for i in 0..n {
            let (a, b) = (contour[i], contour[(i + 1) % n]);
            if [a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
                edges.push((a, b));
            }
        }
    }
    if edges.is_empty() || edges.len() > MAX_OUTLINE_EDGES {
        return mesh.clone();
    }
    let distance = |p: Pos2| -> f32 {
        edges
            .iter()
            .map(|(a, b)| distance_to_segment((p.x, p.y), *a, *b))
            .fold(f32::INFINITY, f32::min)
    };
    let max_edge = (width / 3.0).max(1.0);
    let mut queue: std::collections::VecDeque<[Vertex; 3]> = triangles(mesh)
        .into_iter()
        .filter(|t| t.iter().all(finite_vertex))
        .collect();
    let mut done: Vec<[Vertex; 3]> = Vec::new();
    while let Some(tri) = queue.pop_front() {
        let d = [
            distance(tri[0].pos),
            distance(tri[1].pos),
            distance(tri[2].pos),
        ];
        let sides = [
            (tri[0].pos - tri[1].pos).length(),
            (tri[1].pos - tri[2].pos).length(),
            (tri[2].pos - tri[0].pos).length(),
        ];
        let longest = sides.iter().copied().fold(0.0_f32, f32::max);
        let deepest = d.iter().copied().fold(0.0_f32, f32::max);
        let inside_plateau = deepest - longest >= width;
        let room = (done.len() + queue.len() + 2) * 3 < MAX_SHADED_FILL_VERTICES;
        if !inside_plateau && longest > max_edge && room {
            let split = if sides[0] >= sides[1] && sides[0] >= sides[2] {
                0
            } else if sides[1] >= sides[2] {
                1
            } else {
                2
            };
            let (a, b, c) = (tri[split], tri[(split + 1) % 3], tri[(split + 2) % 3]);
            let m = lerp_vertex(&a, &b, 0.5);
            queue.push_back([a, m, c]);
            queue.push_back([m, b, c]);
            continue;
        }
        let mut out = tri;
        for (vertex, dist) in out.iter_mut().zip(d) {
            vertex.color = vertex.color.gamma_multiply(smooth(dist / width));
        }
        done.push(out);
    }
    mesh_from(mesh.texture_id, &done)
}

/// Mirror a picture mesh below `axis_y`, `gap` points further down, and fade it from
/// `opacity` to nothing over `size` points. Triangles are cut where the fade ends.
pub(super) fn mirror_fade_mesh(mesh: &Mesh, axis_y: f32, reflection: &ReflectionPx) -> Mesh {
    let start = axis_y + reflection.gap.max(0.0);
    let size = reflection.size;
    let mut out = Mesh {
        texture_id: mesh.texture_id,
        ..Mesh::default()
    };
    if !(size.is_finite() && size > 0.0 && axis_y.is_finite() && start.is_finite()) {
        return out;
    }
    let limit = start + size;
    let opacity = if reflection.opacity.is_finite() {
        reflection.opacity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fade = |y: f32| opacity * (1.0 - ((y - start) / size).clamp(0.0, 1.0));
    for tri in triangles(mesh) {
        if !tri.iter().all(finite_vertex) {
            continue;
        }
        // Mirror: y' = 2 * axis + gap - y.
        let mirrored: Vec<Vertex> = tri
            .iter()
            .map(|v| {
                let mut m = *v;
                m.pos.y = 2.0 * axis_y + reflection.gap.max(0.0) - v.pos.y;
                m
            })
            .collect();
        // Keep the part with y' <= limit (Sutherland-Hodgman against one half-plane).
        let mut polygon: Vec<Vertex> = Vec::with_capacity(4);
        for i in 0..3 {
            let (a, b) = (mirrored[i], mirrored[(i + 1) % 3]);
            let (a_in, b_in) = (a.pos.y <= limit, b.pos.y <= limit);
            if a_in {
                polygon.push(a);
            }
            if a_in != b_in {
                let u = (limit - a.pos.y) / (b.pos.y - a.pos.y);
                if u.is_finite() {
                    polygon.push(lerp_vertex(&a, &b, u.clamp(0.0, 1.0)));
                }
            }
        }
        if polygon.len() < 3 {
            continue;
        }
        let base = out.vertices.len() as u32;
        for vertex in &mut polygon {
            vertex.color = vertex.color.gamma_multiply(fade(vertex.pos.y));
        }
        out.vertices.extend_from_slice(&polygon);
        for k in 1..polygon.len() as u32 - 1 {
            out.add_triangle(base, base + k, base + k + 1);
        }
        if out.vertices.len() >= MAX_SHADED_FILL_VERTICES {
            break;
        }
    }
    out
}

/// Add a picture's mesh to `painter` with its soft edge and reflection.
///
/// `mesh` is the plain textured picture (already tinted); `contours` its outline and
/// `axis_y` the picture's bottom edge, all in screen space.
pub(super) fn add_picture_mesh(
    painter: &Painter,
    mesh: Mesh,
    contours: &[Vec<Pt>],
    axis_y: f32,
    fx: &PictureFx,
) {
    if mesh.is_empty() {
        return;
    }
    let soft = if fx.soft.is_finite() { fx.soft } else { 0.0 };
    let base = if soft >= MIN_FEATHER {
        feather_mesh(&mesh, contours, soft)
    } else {
        mesh.clone()
    };
    if let Some(reflection) = &fx.reflection {
        let blur = if reflection.blur.is_finite() {
            reflection.blur
        } else {
            0.0
        };
        let source = if blur >= MIN_FEATHER {
            feather_mesh(&mesh, contours, blur.max(soft))
        } else {
            base.clone()
        };
        let mirrored = mirror_fade_mesh(&source, axis_y, reflection);
        if !mirrored.is_empty() {
            painter.add(egui::Shape::mesh(mirrored));
        }
    }
    painter.add(egui::Shape::mesh(base));
}

/// The largest feather a picture of this size takes: half its smaller side.
pub(super) fn cap_feather(width: f32, size: egui::Vec2) -> f32 {
    let limit = (size.x.min(size.y) * 0.5).max(0.0);
    if width.is_finite() {
        width.clamp(0.0, limit)
    } else {
        0.0
    }
}

/// Turn a picture's model values (slide pixels) into screen-space effects.
pub(super) fn fx_for(
    soft_edge: Option<f32>,
    reflection: Option<&coursecraft_course::Reflection>,
    scale: f32,
    size: egui::Vec2,
) -> PictureFx {
    if !(scale.is_finite() && scale > 0.0) {
        return PictureFx::default();
    }
    let soft = cap_feather(soft_edge.unwrap_or(0.0) * scale, size);
    let reflection = reflection.map(|r| {
        let r = r.sanitised();
        ReflectionPx {
            opacity: r.opacity,
            size: r.size * size.y.max(0.0),
            gap: r.gap * scale,
            blur: cap_feather(r.blur * scale, size),
        }
    });
    PictureFx { soft, reflection }
}

/// Paint a plain rectangular picture as a mesh, so it can take a soft edge and a reflection.
pub(super) fn paint_rect_picture(
    painter: &Painter,
    texture: egui::TextureId,
    rect: egui::Rect,
    window: egui::Rect,
    tint: Color32,
    fx: &PictureFx,
) {
    if !(rect.is_positive() && rect.min.is_finite() && rect.max.is_finite()) {
        return;
    }
    let mut mesh = Mesh::with_texture(texture);
    mesh.add_rect_with_uv(rect, window, tint);
    let contour: Vec<Pt> = vec![
        (rect.min.x, rect.min.y),
        (rect.max.x, rect.min.y),
        (rect.max.x, rect.max.y),
        (rect.min.x, rect.max.y),
    ];
    add_picture_mesh(painter, mesh, &[contour], rect.max.y, fx);
}

#[cfg(test)]
mod debug_tests {
    use super::*;
    use crate::shape_fill::fill_contours_uv;

    #[test]
    fn debug_counts() {
        for (w, h, r, feather) in [(480.0_f32, 340.0, 24.0, 28.0), (240.0, 170.0, 12.0, 14.0)] {
            let rect = egui::Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(w, h));
            let contours = crate::shape_geometry::shape_contours_adjusted(
                coursecraft_course::ShapeKind::RoundedRectangle,
                w,
                h,
                &[r / h.min(w)],
            );
            let contours: Vec<Vec<Pt>> = contours
                .into_iter()
                .map(|c| {
                    c.into_iter()
                        .map(|(x, y)| (x + rect.min.x, y + rect.min.y))
                        .collect()
                })
                .collect();
            let mesh = fill_contours_uv(&contours, 2.0, |_| (0.0, 0.0));
            let out = feather_mesh(&mesh, &contours, feather);
            eprintln!(
                "{w}x{h}: in {} tris, out {} tris, verts {}",
                mesh.indices.len() / 3,
                out.indices.len() / 3,
                out.vertices.len()
            );
        }
    }
}
