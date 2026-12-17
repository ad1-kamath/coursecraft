//! Shadows, glows, reflections, and effect overlays.

use coursecraft_course::{Align, ShapeKind, VAlign};
use egui::{Color32, CornerRadius, Painter, Rect, pos2, vec2};

use crate::compose::{ResolvedOutline, ResolvedTextRun};

use super::shapes::{paint_outline, paint_shape};
use super::{apply_dim, transform_painted_shapes};

pub(super) fn active_max_effect_layers(ctx: &egui::Context) -> usize {
    crate::design::paint_quality(ctx).max_effect_layers.max(1)
}

/// The offset/expansion/alpha copies used to fake a blur.
///
/// A shadow's copies run from `radius / 2` inside the silhouette to `radius`
/// outside it, and a glow's from the edge to `radius` outside. Each copy has the
/// same alpha, chosen so the copies stacked over the middle reach about 90 % of
/// the colour. Where fewer copies overlap the colour fades, so the edge is a soft
/// ramp rather than a hard copy of the shape.
pub(super) fn effect_copies(
    offset: (f32, f32),
    radius: f32,
    glow: bool,
    max_effect_layers: usize,
    opacity: f32,
) -> Vec<(f32, f32, f32, f32)> {
    // An object fading in draws as one picture in the player, so its own fill hides
    // the shadow under it. Drawn apart here, the shadow would show through the
    // half-faded fill and darken it: the effect fades in with the square of the
    // object's opacity, which keeps that show-through faint.
    let strength = {
        let o = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        o * o
    };
    if !radius.is_finite() || radius <= 0.1 {
        return if glow {
            Vec::new()
        } else {
            vec![(offset.0, offset.1, 0.0, strength)]
        };
    }
    let layers = max_effect_layers.max(1).saturating_add(1);
    // The stacked copies cover 90 % at full strength; each copy's alpha is chosen
    // so the stack's coverage scales with `strength`, not each copy's.
    let coverage = 0.9 * strength;
    let alpha = 1.0 - (1.0 - coverage).powf(1.0 / layers as f32);
    let (from, to) = if glow {
        (0.0, radius)
    } else {
        (-radius * 0.5, radius)
    };
    (0..layers)
        .map(|i| {
            let frac = i as f32 / (layers - 1) as f32;
            (offset.0, offset.1, from + (to - from) * frac, alpha)
        })
        .collect()
}

/// Grow `rect` by `amount` on every side; a negative amount shrinks it, never
/// past a 1-point-wide rect around its centre.
pub(super) fn expand_clamped(rect: Rect, amount: f32) -> Rect {
    let floor = -((rect.width().min(rect.height()) - 1.0) * 0.5).max(0.0);
    rect.expand(amount.max(floor))
}

/// Paint a shape or rectangle silhouette behind an object for a shadow or glow.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_shape_effect(
    painter: &Painter,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    color: Color32,
    offset: (f32, f32),
    radius: f32,
    glow: bool,
    dimmed: bool,
    opacity: f32,
) {
    let base = apply_dim(color, dimmed, 1.0);
    if !glow
        && radius.is_finite()
        && radius > 0.1
        && let Some(corner) = rect_corner_radius(rect, kind, adjust)
        && (kind == ShapeKind::Rectangle
            || super::ellipse_segment_count((corner + radius * 0.25) * painter.pixels_per_point())
                == crate::shape_geometry::MIN_CIRCLE_SEGMENTS)
    {
        paint_feathered_rect(painter, rect, corner, base, offset, radius, opacity);
        return;
    }
    if !glow
        && radius.is_finite()
        && radius > 0.1
        && paint_feathered_convex(painter, rect, kind, adjust, base, offset, radius, opacity)
    {
        return;
    }
    let max_layers = active_max_effect_layers(painter.ctx());
    for (dx, dy, expansion, alpha) in effect_copies(offset, radius, glow, max_layers, opacity) {
        if alpha <= 0.0 {
            continue;
        }
        let layer_color = base.gamma_multiply(alpha.clamp(0.0, 1.0));
        let layer_rect = expand_clamped(rect.translate(vec2(dx, dy)), expansion);
        paint_shape(painter, layer_rect, kind, adjust, layer_color);
    }
}

/// The corner radius of a rectangle-like silhouette, or `None` for any other kind.
fn rect_corner_radius(rect: Rect, kind: ShapeKind, adjust: &[f32]) -> Option<f32> {
    match kind {
        ShapeKind::Rectangle => Some(0.0),
        ShapeKind::RoundedRectangle => {
            let fraction = adjust
                .first()
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(0.1)
                .clamp(0.0, 0.5);
            Some(rect.width().min(rect.height()).max(0.0) * fraction)
        }
        _ => None,
    }
}

/// Paint a rectangle shadow as one rectangle with a soft edge.
///
/// The edge fades over `1.5 * radius`: from `radius / 2` inside the silhouette to
/// `radius` outside it, the same span the stacked copies of other shapes cover.
fn paint_feathered_rect(
    painter: &Painter,
    rect: Rect,
    corner: f32,
    color: Color32,
    offset: (f32, f32),
    radius: f32,
    opacity: f32,
) {
    let strength = effect_copies(offset, 0.0, false, 1, opacity)
        .first()
        .map_or(0.0, |c| c.3);
    let tint = color.gamma_multiply(strength.clamp(0.0, 1.0));
    if tint.a() == 0 {
        return;
    }
    // The feathering is centred on the shape's edge, so the shape is grown by a
    // quarter of the radius to put the fade between -radius/2 and +radius.
    let grow = radius * 0.25;
    let shape_rect = expand_clamped(rect.translate(vec2(offset.0, offset.1)), grow);
    if !shape_rect.is_positive() || !shape_rect.min.is_finite() || !shape_rect.max.is_finite() {
        return;
    }
    let round = (corner + grow).clamp(0.0, 255.0).round() as u8;
    painter.add(
        egui::epaint::RectShape::filled(shape_rect, CornerRadius::same(round), tint)
            .with_blur_width(radius * 1.5),
    );
}

/// True when `points` form a convex loop (all turns the same way).
fn is_convex_loop(points: &[egui::Pos2]) -> bool {
    let n = points.len();
    if n < 3 {
        return false;
    }
    let mut sign = 0.0_f32;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        let c = points[(i + 2) % n];
        let cross = (b - a).x * (c - b).y - (b - a).y * (c - b).x;
        if cross.abs() < 1e-4 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    sign != 0.0
}

/// A safe inner radius of a convex loop: the shortest distance from its vertex
/// centroid to an edge. The real inradius can be far below half the short side
/// (a 100 x 100 right triangle has about 29), and the centroid lies inside a
/// convex loop, so this never exceeds the inradius. Infinite for a loop with no
/// edge longer than 1e-4.
fn convex_inradius(points: &[egui::Pos2]) -> f32 {
    let n = points.len();
    if n == 0 {
        return f32::INFINITY;
    }
    let centroid = points
        .iter()
        .fold(vec2(0.0, 0.0), |acc, p| acc + p.to_vec2())
        / n as f32;
    (0..n)
        .filter_map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let edge = b - a;
            let to_centre = centroid - a.to_vec2();
            let len = edge.length();
            (len > 1e-4).then(|| (to_centre.x * edge.y - to_centre.y * edge.x).abs() / len)
        })
        .fold(f32::INFINITY, f32::min)
}

/// Paint a convex silhouette's shadow as one feathered fill. Returns false (nothing
/// painted) when the silhouette is not one convex outline, so the caller falls back
/// to stacked copies.
#[allow(clippy::too_many_arguments)]
fn paint_feathered_convex(
    painter: &Painter,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    color: Color32,
    offset: (f32, f32),
    radius: f32,
    opacity: f32,
) -> bool {
    // The feather reaches 0.75 * radius inside the grown outline; past the shape's
    // inradius (about half its short side) the inner polygon would flip, so a small
    // shape takes the stacked copies instead.
    if !rect.is_positive() || 0.75 * radius > rect.width().min(rect.height()) * 0.5 {
        return false;
    }
    let contours = crate::shape_geometry::shape_contours_with_detail(
        kind,
        rect.width(),
        rect.height(),
        adjust,
        painter.pixels_per_point(),
    );
    let [contour] = contours.as_slice() else {
        return false;
    };
    let origin = rect.min + vec2(offset.0, offset.1);
    let points: Vec<egui::Pos2> = contour
        .iter()
        .map(|&(x, y)| pos2(origin.x + x, origin.y + y))
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .collect();
    if points.len() != contour.len() || !is_convex_loop(&points) {
        return false;
    }
    let inradius = convex_inradius(&points);
    if !inradius.is_finite() || 0.75 * radius > inradius {
        return false;
    }
    let strength = effect_copies(offset, 0.0, false, 1, opacity)
        .first()
        .map_or(0.0, |c| c.3);
    let tint = color.gamma_multiply(strength.clamp(0.0, 1.0));
    if tint.a() == 0 {
        return true;
    }
    // Grow the outline by a quarter of the radius along its miter normals, so the
    // fade (centred on the edge, 1.5 * radius wide) spans -radius/2 .. +radius.
    let grow = radius * 0.25;
    let n = points.len();
    let mut area2 = 0.0_f32;
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        area2 += a.x * b.y - b.x * a.y;
    }
    let outward = if area2 >= 0.0 { 1.0 } else { -1.0 };
    let grown: Vec<egui::Pos2> = (0..n)
        .map(|i| {
            let prev = points[(i + n - 1) % n];
            let cur = points[i];
            let next = points[(i + 1) % n];
            let normal = |from: egui::Pos2, to: egui::Pos2| {
                let d = (to - from).normalized();
                vec2(d.y, -d.x) * outward
            };
            let (n0, n1) = (normal(prev, cur), normal(cur, next));
            let sum = n0 + n1;
            let denom = 1.0 + n0.dot(n1);
            let miter = if denom > 0.25 { sum / denom } else { n1 };
            let miter = if miter.x.is_finite() && miter.y.is_finite() {
                miter
            } else {
                vec2(0.0, 0.0)
            };
            cur + miter * grow
        })
        .collect();
    let mut mesh = egui::Mesh::default();
    let mut path = egui::epaint::tessellator::Path::default();
    path.add_line_loop(&grown);
    path.fill(radius * 1.5, tint, &mut mesh);
    if !mesh.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
    true
}

/// The (dx, dy, alpha) copies of a text shadow or glow.
///
/// A blur spreads the text over a disc: one copy stays at the centre and the rest sit
/// at `reach * sqrt(i / n)` on a golden-angle spiral, so the stack reads as one soft
/// shadow and not as offset ghost letters. When the performance profile leaves fewer
/// than [`MIN_TEXT_SPREAD_COPIES`] spread copies (Lite), spreading would show a few
/// separate ghosts, so a single sharp copy is kept instead, as for a blur of 0.
pub(super) fn text_effect_copies(
    offset: (f32, f32),
    radius: f32,
    glow: bool,
    max_effect_layers: usize,
    opacity: f32,
) -> Vec<(f32, f32, f32)> {
    let copies = effect_copies(offset, radius, glow, max_effect_layers, opacity);
    let spread = copies.len().saturating_sub(1);
    if spread < MIN_TEXT_SPREAD_COPIES {
        let strength = effect_copies(offset, 0.0, false, 1, opacity)
            .first()
            .map_or(0.0, |c| c.3);
        return vec![(offset.0, offset.1, strength)];
    }
    let reach = copies.iter().map(|c| c.2).fold(0.0_f32, f32::max) * 0.5;
    let golden = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
    copies
        .into_iter()
        .enumerate()
        .map(|(i, (dx, dy, _expansion, alpha))| {
            if i == 0 {
                return (dx, dy, alpha);
            }
            let r = reach * (i as f32 / spread as f32).sqrt();
            let angle = golden * i as f32;
            (dx + r * angle.cos(), dy + r * angle.sin(), alpha)
        })
        .collect()
}

/// Fewest spread copies for which a text blur still reads as one soft shadow.
const MIN_TEXT_SPREAD_COPIES: usize = 4;

/// Paint an outline-only shadow or glow behind a shape when its fill is off.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_shape_outline_effect(
    painter: &Painter,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    outline: &ResolvedOutline,
    scale: f32,
    color: Color32,
    offset: (f32, f32),
    radius: f32,
    glow: bool,
    dimmed: bool,
    opacity: f32,
) {
    if !scale.is_finite() || scale <= 0.0 || !outline.width.is_finite() || outline.width <= 0.0 {
        return;
    }
    let base = apply_dim(color, dimmed, 1.0);
    if base.a() == 0 {
        return;
    }
    let max_layers = active_max_effect_layers(painter.ctx());
    for (dx, dy, expansion, alpha) in effect_copies(offset, radius, glow, max_layers, opacity) {
        if alpha <= 0.0 {
            continue;
        }
        let layer_color = base.gamma_multiply(alpha.clamp(0.0, 1.0));
        if layer_color.a() == 0 {
            continue;
        }
        let layer_rect = rect.translate(vec2(dx, dy));
        let layer_width = (outline.width + (expansion * 2.0) / scale).max(0.5 / scale);
        if !layer_width.is_finite() {
            continue;
        }
        let layer_outline = ResolvedOutline {
            color: layer_color,
            width: layer_width,
            dash: outline.dash,
            dash_pattern: outline.dash_pattern.clone(),
            join: outline.join,
            miter_limit: outline.miter_limit,
        };
        paint_outline(painter, layer_rect, kind, adjust, &layer_outline, scale);
    }
}

/// Paint glyph silhouettes behind text for a shadow or glow.
///
/// The same layout, wrapping, bullets and alignment are drawn again in one flat
/// colour, then drawn at every blur copy. Text shadows therefore rotate and
/// mirror with the object exactly like its glyphs.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_text_effect(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    align: &Align,
    valign: &VAlign,
    autofit: coursecraft_course::Autofit,
    color: Color32,
    offset: (f32, f32),
    radius: f32,
    glow: bool,
    (wrap, insets, direction, columns, column_gap): (
        bool,
        Option<coursecraft_course::TextInsets>,
        coursecraft_course::TextDirection,
        u8,
        f32,
    ),
    dimmed: bool,
    opacity: f32,
) {
    if runs.is_empty() {
        return;
    }
    // The same box as the text itself: its insets, its wrap and its direction.
    let Some((text_rect, layout_rect, rot_deg)) =
        crate::text_layout::text_box_layout(screen_rect, scale, insets, direction)
    else {
        return;
    };
    let base = apply_dim(color, dimmed, 1.0);
    let flat: Vec<ResolvedTextRun> = runs
        .iter()
        .map(|run| ResolvedTextRun {
            color: if run.color.a() == 0 {
                Color32::TRANSPARENT
            } else {
                base
            },
            underline: false,
            link: None,
            highlight: None,
            shadow: false,
            ..run.clone()
        })
        .collect();
    let laid = crate::text_layout::layout_text_with_columns(
        painter.ctx(),
        layout_rect,
        scale,
        &flat,
        paragraphs,
        *align,
        *valign,
        autofit,
        wrap,
        columns,
        column_gap,
    );
    let dir_marker = (rot_deg != 0.0).then(|| painter.add(egui::Shape::Noop));
    let max_layers = active_max_effect_layers(painter.ctx());
    for (dx, dy, alpha) in text_effect_copies(offset, radius, glow, max_layers, opacity) {
        if alpha <= 0.0 {
            continue;
        }
        // The offset is on screen; the text is laid out before its quarter turn, so
        // turn the offset back into the layout's axes.
        let shift = crate::compose::rotate_point(pos2(dx, dy), pos2(0.0, 0.0), -rot_deg).to_vec2();
        let tint = base.gamma_multiply(alpha.clamp(0.0, 1.0));
        for paragraph in &laid.paragraphs {
            painter.galley(paragraph.pos + shift, paragraph.galley.clone(), tint);
            if let Some(marker) = &paragraph.marker {
                let shifted = marker.translated(shift).tinted(tint);
                crate::text_layout::paint_marker(painter, &shifted, tint);
            }
        }
    }
    if let Some(marker) = dir_marker {
        transform_painted_shapes(
            painter,
            marker,
            &crate::mesh_post::MeshPost::turn(text_rect.center(), rot_deg, false, false),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{convex_inradius, effect_copies, text_effect_copies};
    use egui::pos2;

    #[test]
    fn text_blur_spreads_over_a_disc_with_enough_layers() {
        let copies = text_effect_copies((3.0, 4.0), 10.0, false, 6, 1.0);
        assert!(copies.len() >= 5);
        let dists: Vec<f32> = copies
            .iter()
            .map(|c| ((c.0 - 3.0).powi(2) + (c.1 - 4.0).powi(2)).sqrt())
            .collect();
        assert!(dists[0] < 1e-4, "first copy stays put");
        // Radii differ: a disc, not one ring.
        let min = dists[1..].iter().cloned().fold(f32::MAX, f32::min);
        let max = dists.iter().cloned().fold(0.0_f32, f32::max);
        assert!(max > min * 1.5, "radii {dists:?}");
        assert!(max <= 10.0 * 0.75 + 0.01, "reach {max}");
    }

    #[test]
    fn text_blur_in_lite_keeps_one_sharp_copy() {
        for glow in [false, true] {
            let blurred = text_effect_copies((3.0, 4.0), 12.0, glow, 2, 1.0);
            assert_eq!(blurred.len(), 1, "no ghost copies in Lite");
            assert_eq!((blurred[0].0, blurred[0].1), (3.0, 4.0));
        }
        let sharp = text_effect_copies((3.0, 4.0), 0.0, false, 2, 1.0);
        let blurred = text_effect_copies((3.0, 4.0), 12.0, false, 2, 1.0);
        assert_eq!(sharp, blurred);
    }

    #[test]
    fn shadow_copies_reach_full_blur_outside() {
        let copies = effect_copies((3.0, 4.0), 10.0, false, 6, 1.0);
        assert!(copies.len() <= 7, "{} copies", copies.len());
        let max = copies.iter().map(|c| c.2).fold(f32::MIN, f32::max);
        let min = copies.iter().map(|c| c.2).fold(f32::MAX, f32::min);
        assert!(max >= 9.9, "outermost copy at {max}");
        assert!(min <= -4.9, "innermost copy at {min}");
        assert!(copies.iter().all(|c| c.3 > 0.0));
    }

    #[test]
    fn shadow_copies_zero_blur_unchanged() {
        assert_eq!(
            effect_copies((3.0, 4.0), 0.0, false, 6, 1.0),
            vec![(3.0, 4.0, 0.0, 1.0)]
        );
    }

    #[test]
    fn convex_inradius_is_small_for_a_right_triangle() {
        let tri = [pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(0.0, 100.0)];
        let r = convex_inradius(&tri);
        // The true inradius is about 29.3; the centroid gives a safe 23.6.
        assert!(r > 20.0 && r < 29.4, "{r}");
        // So a blur of 60 (0.75 * 60 = 45) must take the stacked copies.
        assert!(0.75 * 60.0 > r);
        let square = [
            pos2(0.0, 0.0),
            pos2(100.0, 0.0),
            pos2(100.0, 100.0),
            pos2(0.0, 100.0),
        ];
        assert!((convex_inradius(&square) - 50.0).abs() < 0.01);
        assert!(convex_inradius(&[]).is_infinite());
    }
}
