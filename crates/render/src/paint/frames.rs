//! Painters for the designer picture frames (M83).
//!
//! Every frame is drawn as vectors (filled and stroked polygons, blurred rectangles and
//! per-vertex gradients), so the editor, the web player and publish look the same and no
//! image asset is added. All sizes come from [`FrameMetrics`], so they scale with the
//! frame. Colours are the frame colour `C` (a default per kind) and the accent `A`.

use coursecraft_course::{DashStyle, FrameKind};
use egui::epaint::RectShape;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, pos2, vec2};

use crate::compose::ResolvedFrame;
use crate::frame_layout::{
    FrameMetrics, blob_outline_with_detail, frame_metrics, torn_paper_outline,
};
use crate::shape_fill::{fill_contours, fill_contours_shaded, stroke_contours};
use crate::shape_geometry::Pt;

use super::apply_dim;
use super::picture_fx::feather_mesh;

/// Most perforations or sprocket holes drawn along one edge.
const MAX_REPEATS: usize = 160;
/// Target total vertex budget for one scalloped stamp outline before scaling down
/// per-scallop detail, keeping triangulation fast and soft-shadow feathering under
/// [`super::picture_fx::MAX_OUTLINE_EDGES`].
const MAX_STAMP_VERTICES: usize = 1280;

type Contours = Vec<Vec<Pt>>;

fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(
        r,
        g,
        b,
        (f32::from(a) * alpha.clamp(0.0, 1.0)).round() as u8,
    )
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(ar, br), f(ag, bg), f(ab, bb), f(aa, ba))
}

fn lighten(c: Color32, t: f32) -> Color32 {
    mix(c, Color32::WHITE, t)
}

fn darken(c: Color32, t: f32) -> Color32 {
    mix(c, Color32::BLACK, t)
}

/// Turn a colour's hue by `degrees`, keeping its saturation and brightness.
fn hue_shift(c: Color32, degrees: f32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    let (r, g, b) = (
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut h = if d < 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        ((g - b) / d).rem_euclid(6.0)
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    h = (h + degrees).rem_euclid(360.0);
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    let (c1, hp) = (max * s, h / 60.0);
    let x = c1 * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
    let (r1, g1, b1) = match hp as u32 {
        0 => (c1, x, 0.0),
        1 => (x, c1, 0.0),
        2 => (0.0, c1, x),
        3 => (0.0, x, c1),
        4 => (x, 0.0, c1),
        _ => (c1, 0.0, x),
    };
    let m = max - c1;
    let to8 = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(to8(r1), to8(g1), to8(b1), a)
}

fn rect_contour(rect: Rect) -> Vec<Pt> {
    vec![
        (rect.min.x, rect.min.y),
        (rect.max.x, rect.min.y),
        (rect.max.x, rect.max.y),
        (rect.min.x, rect.max.y),
    ]
}

/// A rectangle with its own radius at each corner (top left, top right, bottom right,
/// bottom left), clamped so the corners never overlap.
fn rrect(rect: Rect, radii: [f32; 4], ppp: f32) -> Vec<Pt> {
    if !(rect.width() > 0.0 && rect.height() > 0.0) {
        return Vec::new();
    }
    let cap = rect.width().min(rect.height()) * 0.5;
    let r: Vec<f32> = radii
        .iter()
        .map(|v| {
            if v.is_finite() {
                v.clamp(0.0, cap)
            } else {
                0.0
            }
        })
        .collect();
    let corners = [
        (rect.min.x + r[0], rect.min.y + r[0], std::f32::consts::PI),
        (
            rect.max.x - r[1],
            rect.min.y + r[1],
            std::f32::consts::PI * 1.5,
        ),
        (rect.max.x - r[2], rect.max.y - r[2], 0.0),
        (
            rect.min.x + r[3],
            rect.max.y - r[3],
            std::f32::consts::FRAC_PI_2,
        ),
    ];
    let mut out = Vec::new();
    for (i, (cx, cy, start)) in corners.iter().enumerate() {
        if r[i] < 0.05 {
            let (x, y) = match i {
                0 => (rect.min.x, rect.min.y),
                1 => (rect.max.x, rect.min.y),
                2 => (rect.max.x, rect.max.y),
                _ => (rect.min.x, rect.max.y),
            };
            out.push((x, y));
            continue;
        }
        let physical_radius = r[i] * ppp;
        let steps = if physical_radius <= 8.0 {
            4
        } else {
            super::ellipse_segment_count(physical_radius) / 4
        };
        for k in 0..=steps {
            let a = start + std::f32::consts::FRAC_PI_2 * k as f32 / steps as f32;
            out.push((cx + r[i] * a.cos(), cy + r[i] * a.sin()));
        }
    }
    out
}

fn ellipse_contour(rect: Rect, ppp: f32) -> Vec<Pt> {
    let (rx, ry) = (rect.width() * 0.5, rect.height() * 0.5);
    let n = super::ellipse_segment_count(rx.max(ry) * ppp);
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            (
                rect.center().x + rx * a.cos(),
                rect.center().y + ry * a.sin(),
            )
        })
        .collect()
}

fn rotated_rect(centre: Pos2, w: f32, h: f32, degrees: f32) -> Vec<Pt> {
    let (s, c) = degrees.to_radians().sin_cos();
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        .iter()
        .map(|(x, y)| {
            let (px, py) = (x * w, y * h);
            (centre.x + px * c - py * s, centre.y + px * s + py * c)
        })
        .collect()
}

fn bounds(contour: &[Pt]) -> Rect {
    let mut min = pos2(f32::INFINITY, f32::INFINITY);
    let mut max = pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for (x, y) in contour {
        min = pos2(min.x.min(*x), min.y.min(*y));
        max = pos2(max.x.max(*x), max.y.max(*y));
    }
    if min.x.is_finite() && max.x.is_finite() {
        Rect::from_min_max(min, max)
    } else {
        Rect::NOTHING
    }
}

/// The thing that draws one picture's frame.
pub(super) struct FramePainter<'a> {
    painter: &'a Painter,
    kind: FrameKind,
    metrics: FrameMetrics,
    colour: Option<Color32>,
    accent: Color32,
    seed: u64,
    dimmed: bool,
    opacity: f32,
    ppp: f32,
}

impl<'a> FramePainter<'a> {
    pub(super) fn new(
        painter: &'a Painter,
        frame: &ResolvedFrame,
        rect: Rect,
        theme_accent: Color32,
        dimmed: bool,
        opacity: f32,
    ) -> Self {
        Self {
            painter,
            kind: frame.kind,
            metrics: frame_metrics(frame.kind, rect, frame.thickness),
            colour: frame.color,
            accent: frame.accent.unwrap_or(theme_accent),
            seed: frame.seed,
            dimmed,
            opacity,
            ppp: painter.pixels_per_point().max(0.1),
        }
    }

    /// Where the picture goes.
    pub(super) fn content(&self) -> Rect {
        self.metrics.content
    }

    fn u(&self) -> f32 {
        self.metrics.unit
    }

    fn ring_square(&self) -> Rect {
        let o = self.metrics.outer;
        let m = o.width().min(o.height());
        Rect::from_center_size(o.center(), vec2(m, m))
    }

    fn ink(&self, c: Color32) -> Color32 {
        apply_dim(c, self.dimmed, self.opacity)
    }

    /// A hairline in screen points: one pixel, never thinner.
    fn hair(&self, fraction: f32) -> f32 {
        (fraction * self.u()).max(1.0 / self.ppp)
    }

    fn fill(&self, contours: &[Vec<Pt>], c: Color32) {
        let mesh = fill_contours(contours, self.ink(c), self.ppp);
        if !mesh.is_empty() {
            self.painter.add(egui::Shape::mesh(mesh));
        }
    }

    fn fill_rect(&self, rect: Rect, radius: f32, c: Color32) {
        if rect.width() > 0.0 && rect.height() > 0.0 {
            self.fill(&[rrect(rect, [radius; 4], self.ppp)], c);
        }
    }

    fn gradient(&self, contours: &[Vec<Pt>], f: impl Fn(Pt) -> Color32) {
        let all: Vec<Pt> = contours.iter().flatten().copied().collect();
        let b = bounds(&all);
        if !(b.width() > 0.0 && b.height() > 0.0) {
            return;
        }
        let edge = (b.width().max(b.height()) / 10.0).max(2.0);
        let mesh = fill_contours_shaded(contours, self.ppp, edge, |p| self.ink(f(p)));
        if !mesh.is_empty() {
            self.painter.add(egui::Shape::mesh(mesh));
        }
    }

    /// A vertical gradient over `contours`, `top` to `bottom`.
    fn vgradient(&self, contours: &[Vec<Pt>], top: Color32, bottom: Color32) {
        let all: Vec<Pt> = contours.iter().flatten().copied().collect();
        let b = bounds(&all);
        let h = b.height().max(1e-3);
        self.gradient(contours, move |(_, y)| mix(top, bottom, (y - b.min.y) / h));
    }

    fn stroke(&self, contours: &[Vec<Pt>], c: Color32, width: f32) {
        let mesh = stroke_contours(contours, self.ink(c), width, DashStyle::Solid, self.ppp);
        if !mesh.is_empty() {
            self.painter.add(egui::Shape::mesh(mesh));
        }
    }

    /// A stroked rectangle that keeps its whole width inside `rect`.
    fn stroke_rect_in(&self, rect: Rect, radius: f32, c: Color32, width: f32) {
        let inner = rect.shrink(width * 0.5);
        if inner.width() > 0.0 && inner.height() > 0.0 {
            self.stroke(
                &[rrect(inner, [(radius - width * 0.5).max(0.0); 4], self.ppp)],
                c,
                width,
            );
        }
    }

    /// A blurred rectangle, for soft shadows.
    fn soft_rect(&self, rect: Rect, corner: f32, c: Color32, offset: (f32, f32), blur: f32) {
        let blur = blur.max(0.0);
        let grow = blur * 0.25;
        let r = rect.translate(vec2(offset.0, offset.1)).expand(grow);
        if !(r.width() > 0.0 && r.height() > 0.0) || self.ink(c).a() == 0 {
            return;
        }
        let round = (corner + grow).clamp(0.0, 255.0).round() as u8;
        self.painter.add(
            RectShape::filled(r, CornerRadius::same(round), self.ink(c))
                .with_blur_width(blur * 1.5),
        );
    }

    /// A soft shadow of any polygon: grown a little, then faded to nothing at its edge.
    fn soft_poly(&self, contour: &[Pt], c: Color32, offset: (f32, f32), blur: f32) {
        let b = bounds(contour);
        if !(b.width() > 0.0 && b.height() > 0.0) || blur <= 0.0 {
            return;
        }
        let g = blur * 0.5;
        let centre = b.center();
        let (sx, sy) = (1.0 + g / (b.width() * 0.5), 1.0 + g / (b.height() * 0.5));
        let grown: Vec<Pt> = contour
            .iter()
            .map(|(x, y)| {
                (
                    centre.x + (x - centre.x) * sx + offset.0,
                    centre.y + (y - centre.y) * sy + offset.1,
                )
            })
            .collect();
        let contours = vec![grown];
        let mesh = fill_contours(&contours, self.ink(c), self.ppp);
        let mesh = feather_mesh(&mesh, &contours, blur);
        if !mesh.is_empty() {
            self.painter.add(egui::Shape::mesh(mesh));
        }
    }

    /// A natural two-layer shadow under a rectangle: a wide soft one and a tight one.
    fn drop_shadow(&self, rect: Rect, corner: f32, strength: f32) {
        let u = self.u();
        self.soft_rect(
            rect,
            corner,
            Color32::from_black_alpha((strength * 255.0 * 0.55) as u8),
            (0.0, 0.025 * u),
            0.07 * u,
        );
        self.soft_rect(
            rect,
            corner,
            Color32::from_black_alpha((strength * 255.0 * 0.55) as u8),
            (0.0, 0.006 * u),
            0.014 * u,
        );
    }

    /// The mask the picture is drawn through, or `None` for the whole content rectangle.
    ///
    /// `user` is the picture's own shape, if it has one; most frames keep it, a few
    /// (ring, blob, devices, card) draw their own.
    pub(super) fn mask(&self, user: Option<Contours>) -> Contours {
        let c = self.content();
        let u = self.u();
        match self.kind {
            FrameKind::GradientRing => vec![ellipse_contour(c, self.ppp)],
            FrameKind::Blob => vec![blob_outline_with_detail(c, self.seed, self.ppp)],
            FrameKind::Phone => vec![rrect(c, [(0.085 * u).max(0.0); 4], self.ppp)],
            FrameKind::Laptop => vec![rrect(c, [0.012 * u; 4], self.ppp)],
            FrameKind::SoftCard => vec![rrect(c, [0.06 * u; 4], self.ppp)],
            FrameKind::BrowserWindow => {
                let r = 0.014 * u;
                vec![rrect(c, [0.0, 0.0, r, r], self.ppp)]
            }
            FrameKind::Sticker => user.unwrap_or_else(|| vec![rrect(c, [0.08 * u; 4], self.ppp)]),
            _ => user.unwrap_or_else(|| vec![rect_contour(c)]),
        }
    }

    /// Everything that sits behind the picture.
    pub(super) fn behind(&self, mask: &Contours) {
        let o = self.metrics.outer;
        let c = self.content();
        let u = self.u();
        if u <= 0.0 {
            return;
        }
        match self.kind {
            FrameKind::InstantPhoto => {
                let paper = self.colour.unwrap_or(rgb(0xFFFFFF));
                self.drop_shadow(o, 0.008 * u, 0.30);
                self.vgradient(
                    &[rrect(o, [0.008 * u; 4], self.ppp)],
                    lighten(paper, 0.0),
                    darken(paper, 0.045),
                );
                self.stroke_rect_in(o, 0.008 * u, Color32::from_black_alpha(22), self.hair(0.0));
            }
            FrameKind::GalleryMat => {
                let wood = self.colour.unwrap_or(rgb(0x2B2B2B));
                self.drop_shadow(o, 0.004 * u, 0.34);
                self.vgradient(&[rect_contour(o)], lighten(wood, 0.14), darken(wood, 0.25));
                let mat = o.shrink(0.02 * u);
                self.fill(&[rect_contour(mat)], rgb(0xF6F3EE));
                // The hairline where the moulding meets the mat.
                self.stroke_rect_in(mat, 0.0, Color32::from_black_alpha(40), self.hair(0.0));
                // A bevelled opening.
                let bevel = c.expand(0.008 * u);
                self.fill(&[rect_contour(bevel)], rgb(0xE8E2D8));
                self.fill(&[rect_contour(c.expand(0.002 * u))], rgb(0xFFFFFF));
            }
            FrameKind::TapeCorners => {
                let paper = self.colour.unwrap_or(rgb(0xFFFFFF));
                self.drop_shadow(o, 0.004 * u, 0.30);
                self.fill(&[rect_contour(o)], paper);
                self.stroke_rect_in(o, 0.0, Color32::from_black_alpha(18), self.hair(0.0));
            }
            FrameKind::PhotoStack => self.paint_stack(),
            FrameKind::OffsetBlock => {
                let block = self.colour.unwrap_or(self.accent);
                let b = c.translate(vec2(0.06 * u, 0.06 * u));
                self.fill(&[rect_contour(b)], block);
                // A light edge on the block so it reads as a solid slab.
                self.soft_rect(
                    c,
                    0.0,
                    Color32::from_black_alpha(70),
                    (0.0, 0.012 * u),
                    0.04 * u,
                );
            }
            FrameKind::GradientRing => {
                let sq = self.ring_square();
                let o_c = ellipse_contour(sq, self.ppp);
                self.soft_poly(
                    &o_c,
                    Color32::from_black_alpha(46),
                    (0.0, 0.015 * u),
                    0.05 * u,
                );
                let inner = ellipse_contour(sq.shrink(0.035 * u), self.ppp);
                let (a, b) = (self.accent, hue_shift(self.accent, 40.0));
                let angle = 40.0_f32.to_radians();
                let dir = vec2(angle.cos(), angle.sin());
                let half = sq.size().dot(dir.abs()) * 0.5;
                let centre = sq.center();
                self.gradient(&[o_c, inner.clone()], move |(x, y)| {
                    let t =
                        ((vec2(x - centre.x, y - centre.y).dot(dir)) / half.max(1e-3)) * 0.5 + 0.5;
                    mix(a, b, t)
                });
                let gap = self.colour.unwrap_or(rgb(0xFFFFFF));
                self.fill(&[inner], gap);
            }
            FrameKind::Sticker => {
                let white = self.colour.unwrap_or(rgb(0xFFFFFF));
                let grown = bounds(&mask.iter().flatten().copied().collect::<Vec<_>>());
                let _ = grown;
                for contour in mask {
                    self.soft_poly(
                        contour,
                        Color32::from_black_alpha(80),
                        (0.0, 0.016 * u),
                        0.03 * u,
                    );
                }
                self.fill(mask, white);
                self.stroke(mask, white, 0.08 * u);
            }
            FrameKind::BrowserWindow => {
                let bar = self.colour.unwrap_or(rgb(0xECEEF1));
                let r = 0.02 * u;
                self.drop_shadow(o, r, 0.34);
                self.fill(&[rrect(o, [r; 4], self.ppp)], rgb(0xFFFFFF));
                let title = Rect::from_min_size(o.min, vec2(o.width(), 0.075 * u));
                self.vgradient(
                    &[rrect(title, [r, r, 0.0, 0.0], self.ppp)],
                    lighten(bar, 0.15),
                    darken(bar, 0.04),
                );
                let sep = Rect::from_min_size(
                    pos2(o.min.x, title.max.y - self.hair(0.0)),
                    vec2(o.width(), self.hair(0.0)),
                );
                self.fill(&[rect_contour(sep)], Color32::from_black_alpha(26));
                let cy = o.min.y + 0.0375 * u;
                for (i, col) in [0xE5675F, 0xF1BE4F, 0x61C454].into_iter().enumerate() {
                    let cx = o.min.x + 0.038 * u + i as f32 * 0.038 * u;
                    let dot = Rect::from_center_size(pos2(cx, cy), vec2(0.026 * u, 0.026 * u));
                    self.fill(&[ellipse_contour(dot, self.ppp)], rgb(col));
                }
                let left = o.min.x + 0.165 * u;
                let right = o.max.x - 0.035 * u;
                if right - left > 0.12 * u {
                    let pill =
                        Rect::from_min_max(pos2(left, cy - 0.022 * u), pos2(right, cy + 0.022 * u));
                    self.fill_rect(pill, 0.022 * u, rgb(0xFFFFFF));
                    self.stroke_rect_in(
                        pill,
                        0.022 * u,
                        Color32::from_black_alpha(26),
                        self.hair(0.0),
                    );
                    let text = Rect::from_min_size(
                        pos2(pill.min.x + 0.02 * u, cy - 0.005 * u),
                        vec2(((pill.width() - 0.04 * u) * 0.4).max(0.0), 0.010 * u),
                    );
                    self.fill_rect(text, 0.005 * u, rgb(0xC7CBD1));
                }
            }
            FrameKind::Laptop => {
                let body = self.colour.unwrap_or(rgb(0x26272B));
                let lid = Rect::from_min_max(
                    pos2(o.min.x + 0.03 * u, o.min.y),
                    pos2(o.max.x - 0.03 * u, o.max.y - 0.06 * u),
                );
                let base_top = o.max.y - 0.06 * u;
                // Soft shadow on the desk.
                self.soft_rect(
                    Rect::from_min_max(pos2(o.min.x + 0.02 * u, base_top), o.max),
                    0.01 * u,
                    Color32::from_black_alpha(80),
                    (0.0, 0.018 * u),
                    0.05 * u,
                );
                let base = vec![
                    (o.min.x + 0.012 * u, base_top),
                    (o.max.x - 0.012 * u, base_top),
                    (o.max.x, o.max.y - 0.01 * u),
                    (o.max.x - 0.01 * u, o.max.y),
                    (o.min.x + 0.01 * u, o.max.y),
                    (o.min.x, o.max.y - 0.01 * u),
                ];
                self.vgradient(&[base], rgb(0xE3E5E9), rgb(0xB4B8BF));
                let notch = Rect::from_center_size(
                    pos2(o.center().x, base_top + 0.008 * u),
                    vec2(0.16 * u, 0.014 * u),
                );
                self.fill(
                    &[rrect(notch, [0.0, 0.0, 0.007 * u, 0.007 * u], self.ppp)],
                    rgb(0x9A9EA6),
                );
                self.fill(
                    &[rect_contour(Rect::from_min_size(
                        pos2(o.min.x + 0.012 * u, base_top),
                        vec2(o.width() - 0.024 * u, self.hair(0.0)),
                    ))],
                    Color32::from_white_alpha(150),
                );
                self.vgradient(
                    &[rrect(
                        lid,
                        [0.035 * u, 0.035 * u, 0.008 * u, 0.008 * u],
                        self.ppp,
                    )],
                    lighten(body, 0.12),
                    darken(body, 0.2),
                );
                self.fill(&[rrect(c, [0.012 * u; 4], self.ppp)], rgb(0x0A0A0C));
                let cam = Rect::from_center_size(
                    pos2(o.center().x, o.min.y + 0.02 * u),
                    vec2(0.012 * u, 0.012 * u),
                );
                self.fill(&[ellipse_contour(cam, self.ppp)], rgb(0x3A3B42));
            }
            FrameKind::Phone => {
                let body = self.colour.unwrap_or(rgb(0x1C1C1E));
                let r = 0.12 * u;
                self.drop_shadow(o, r, 0.4);
                self.vgradient(&[rrect(o, [r; 4], self.ppp)], lighten(body, 0.1), body);
                self.stroke_rect_in(o, r, Color32::from_white_alpha(34), self.hair(0.0));
                let landscape = o.width() > o.height();
                let (len, thick) = (0.12 * u, 0.01 * u);
                let slit = if landscape {
                    Rect::from_center_size(
                        pos2(o.min.x + 0.025 * u, o.center().y),
                        vec2(thick, len),
                    )
                } else {
                    Rect::from_center_size(
                        pos2(o.center().x, o.min.y + 0.025 * u),
                        vec2(len, thick),
                    )
                };
                self.fill_rect(slit, thick * 0.5, lighten(body, 0.22));
            }
            FrameKind::FilmStrip => {
                let film = self.colour.unwrap_or(rgb(0x111214));
                self.drop_shadow(o, 0.01 * u, 0.32);
                self.fill(&[rrect(o, [0.01 * u; 4], self.ppp)], film);
                let hole = rgb(0xEDEBE6);
                let (hw, hh) = (0.05 * u, 0.065 * u);
                let usable = (o.width() - 0.06 * u).max(0.0);
                let pitch = (0.095 * u).max(usable / MAX_REPEATS as f32).max(1e-3);
                let n = ((usable / pitch).floor() as usize).min(MAX_REPEATS);
                let start = o.min.x + (o.width() - n as f32 * pitch) * 0.5 + pitch * 0.5;
                for band_y in [o.min.y + 0.06 * u, o.max.y - 0.06 * u] {
                    for i in 0..n {
                        let cx = start + i as f32 * pitch;
                        let r = Rect::from_center_size(pos2(cx, band_y), vec2(hw, hh));
                        self.fill_rect(r, 0.014 * u, hole);
                    }
                }
                // Frame edge lines.
                self.stroke_rect_in(c, 0.0, Color32::from_white_alpha(46), self.hair(0.0));
            }
            FrameKind::Stamp => {
                let paper = self.colour.unwrap_or(rgb(0xFFFFFF));
                let edge = self.stamp_outline();
                self.soft_poly(
                    &edge,
                    Color32::from_black_alpha(64),
                    (0.0, 0.012 * u),
                    0.03 * u,
                );
                self.fill(&[edge], paper);
                let line = c.expand(0.012 * u);
                self.stroke_rect_in(line, 0.0, self.accent, self.hair(0.004));
            }
            FrameKind::CornerBrackets => {}
            FrameKind::Neon => {
                let plate = self.colour.unwrap_or(rgb(0x0E1021));
                let r = 0.04 * u;
                self.drop_shadow(o, r, 0.3);
                self.vgradient(
                    &[rrect(o, [r; 4], self.ppp)],
                    lighten(plate, 0.08),
                    darken(plate, 0.1),
                );
                self.soft_rect(
                    o.shrink(0.02 * u),
                    r,
                    with_alpha(self.accent, 0.42),
                    (0.0, 0.0),
                    0.08 * u,
                );
                // Glow: wide, faint strokes round the outer line.
                let line = o.shrink(0.04 * u);
                for (w, a) in [(0.085, 0.12), (0.055, 0.22), (0.032, 0.36), (0.016, 0.55)] {
                    self.stroke(
                        &[rrect(line, [0.03 * u; 4], self.ppp)],
                        with_alpha(self.accent, a),
                        w * u,
                    );
                }
            }
            FrameKind::TornPaper => {
                let paper = self.colour.unwrap_or(rgb(0xFBF9F4));
                let outline = torn_paper_outline(o.shrink(0.012 * u), u, self.seed);
                self.soft_poly(
                    &outline,
                    Color32::from_black_alpha(70),
                    (0.006 * u, 0.014 * u),
                    0.03 * u,
                );
                self.vgradient(std::slice::from_ref(&outline), paper, darken(paper, 0.05));
                self.stroke(&[outline], Color32::from_black_alpha(14), self.hair(0.0));
            }
            FrameKind::Blob => {
                let back = blob_outline_with_detail(
                    c.translate(vec2(0.05 * u, 0.05 * u)),
                    self.seed ^ 0x5bd1_e995,
                    self.ppp,
                );
                let tint = self.colour.unwrap_or(self.accent);
                self.fill(&[back], with_alpha(tint, 0.35));
                if let Some(front) = mask.first() {
                    self.soft_poly(
                        front,
                        Color32::from_black_alpha(60),
                        (0.0, 0.015 * u),
                        0.04 * u,
                    );
                }
            }
            FrameKind::SoftCard => {
                let r = 0.06 * u;
                self.soft_rect(
                    o,
                    r,
                    Color32::from_black_alpha(66),
                    (0.0, 0.05 * u),
                    0.10 * u,
                );
                self.soft_rect(
                    o,
                    r,
                    Color32::from_black_alpha(38),
                    (0.0, 0.01 * u),
                    0.024 * u,
                );
                self.fill(
                    &[rrect(o, [r; 4], self.ppp)],
                    self.colour.unwrap_or(rgb(0xFFFFFF)),
                );
            }
            FrameKind::DoubleLine => {
                let mat = self.colour.unwrap_or(rgb(0xFFFFFF));
                self.drop_shadow(o, 0.0, 0.2);
                self.fill(&[rect_contour(o)], mat);
            }
        }
    }

    /// Everything that sits in front of the picture.
    pub(super) fn front(&self, mask: &Contours) {
        let o = self.metrics.outer;
        let c = self.content();
        let u = self.u();
        if u <= 0.0 {
            return;
        }
        match self.kind {
            FrameKind::InstantPhoto => {
                self.stroke_rect_in(
                    c.expand(self.hair(0.0)),
                    0.0,
                    Color32::from_black_alpha(34),
                    self.hair(0.0),
                );
            }
            FrameKind::GalleryMat => {
                self.stroke_rect_in(c.expand(self.hair(0.0)), 0.0, rgb(0xCFC8BD), self.hair(0.0));
            }
            FrameKind::TapeCorners => {
                self.stroke_rect_in(c, 0.0, Color32::from_black_alpha(26), self.hair(0.0));
                let paper_tape = mix(rgb(0xF5F0E1), self.accent, 0.18);
                self.paint_tape(o.left_top() + vec2(0.02 * u, 0.02 * u), -38.0, paper_tape);
                self.paint_tape(o.right_top() + vec2(-0.02 * u, 0.02 * u), 38.0, paper_tape);
            }
            FrameKind::PhotoStack => {
                self.stroke_rect_in(c, 0.0, Color32::from_black_alpha(30), self.hair(0.0));
            }
            FrameKind::OffsetBlock => {}
            FrameKind::GradientRing => {}
            FrameKind::Sticker => {
                self.stroke(mask, Color32::from_black_alpha(18), self.hair(0.0));
            }
            FrameKind::BrowserWindow => {
                self.stroke_rect_in(o, 0.02 * u, Color32::from_black_alpha(46), self.hair(0.0));
            }
            FrameKind::Laptop => {
                // A faint glass sheen over the screen.
                self.stroke_rect_in(c, 0.012 * u, Color32::from_white_alpha(18), self.hair(0.0));
            }
            FrameKind::Phone => {
                self.stroke_rect_in(c, 0.085 * u, Color32::from_black_alpha(60), self.hair(0.0));
            }
            FrameKind::FilmStrip => {}
            FrameKind::Stamp => {}
            FrameKind::CornerBrackets => {
                let arm = (0.15 * u).min(o.width() * 0.35).min(o.height() * 0.35);
                let t = (0.012 * u).max(1.5 / self.ppp);
                let (l, tp, r, b) = (o.min.x, o.min.y, o.max.x, o.max.y);
                let corners = [
                    (l, tp, 1.0, 1.0),
                    (r, tp, -1.0, 1.0),
                    (r, b, -1.0, -1.0),
                    (l, b, 1.0, -1.0),
                ];
                for (x, y, sx, sy) in corners {
                    let poly = vec![
                        (x, y),
                        (x + sx * arm, y),
                        (x + sx * arm, y + sy * t),
                        (x + sx * t, y + sy * t),
                        (x + sx * t, y + sy * arm),
                        (x, y + sy * arm),
                    ];
                    self.fill(&[poly], self.colour.unwrap_or(self.accent));
                }
                self.stroke_rect_in(c, 0.0, Color32::from_black_alpha(20), self.hair(0.0));
            }
            FrameKind::Neon => {
                let outer = o.shrink(0.04 * u);
                let inner = o.shrink(0.055 * u);
                // Stroke widths read true since the feather straddles the edge, so the
                // glow lines are a pixel wider than their old minimum to look the same.
                let w = (0.008 * u).max(2.5 / self.ppp);
                self.stroke(
                    &[rrect(outer, [0.03 * u; 4], self.ppp)],
                    lighten(self.accent, 0.50),
                    w,
                );
                self.stroke(
                    &[rrect(inner, [0.02 * u; 4], self.ppp)],
                    lighten(self.accent, 0.78),
                    w * 0.75,
                );
            }
            FrameKind::TornPaper => {
                self.stroke_rect_in(c, 0.0, Color32::from_black_alpha(22), self.hair(0.0));
            }
            FrameKind::Blob => {}
            FrameKind::SoftCard => {
                self.stroke_rect_in(o, 0.06 * u, rgb(0xE3E5E8), self.hair(0.0));
            }
            FrameKind::DoubleLine => {
                let a = self.colour.map_or(self.accent, |_| self.accent);
                let w = self.hair(0.0);
                self.stroke_rect_in(o.shrink(0.025 * u), 0.0, a, w);
                self.stroke_rect_in(o.shrink(0.037 * u), 0.0, with_alpha(a, 0.75), w);
            }
        }
    }

    fn paint_stack(&self) {
        let o = self.metrics.outer;
        let u = self.u();
        let card = o.shrink(0.08 * u);
        let paper = self.colour.unwrap_or(rgb(0xFFFFFF));
        let (cw, ch) = (card.width(), card.height());
        let lean = |deg: f32, shift: (f32, f32), tone: f32| {
            let (s, c) = deg.to_radians().sin_cos();
            let (bw, bh) = (cw * c.abs() + ch * s.abs(), cw * s.abs() + ch * c.abs());
            #[allow(clippy::manual_clamp)] // min/max drop a NaN, clamp would keep it
            let fit = ((o.width() - 0.01 * u) / bw)
                .min((o.height() - 0.01 * u) / bh)
                .min(1.0)
                .max(0.1);
            let poly = rotated_rect(
                card.center() + vec2(shift.0 * u, shift.1 * u),
                cw * fit,
                ch * fit,
                deg,
            );
            self.soft_poly(
                &poly,
                Color32::from_black_alpha(60),
                (0.0, 0.012 * u),
                0.03 * u,
            );
            self.fill(
                std::slice::from_ref(&poly),
                mix(paper, Color32::from_gray(225), tone),
            );
            self.stroke(&[poly], Color32::from_black_alpha(20), self.hair(0.0));
        };
        lean(-4.0, (-0.036, -0.022), 0.35);
        lean(3.0, (0.036, 0.026), 0.12);
        self.drop_shadow(card, 0.0, 0.3);
        self.fill(&[rect_contour(card)], paper);
        self.stroke(
            &[rect_contour(card)],
            Color32::from_black_alpha(18),
            self.hair(0.0),
        );
    }

    fn paint_tape(&self, at: Pos2, degrees: f32, colour: Color32) {
        let u = self.u();
        let (len, wid) = (0.28 * u, 0.09 * u);
        let teeth = 6usize;
        let tooth = 0.008 * u;
        let (s, c) = degrees.to_radians().sin_cos();
        let to_world = |x: f32, y: f32| (at.x + x * c - y * s, at.y + x * s + y * c);
        let mut poly: Vec<Pt> = Vec::new();
        // Top edge left to right, then a zig-zag down the right end, back along the
        // bottom, and a zig-zag up the left end.
        poly.push(to_world(-len * 0.5, -wid * 0.5));
        poly.push(to_world(len * 0.5, -wid * 0.5));
        for i in 0..=teeth {
            let y = -wid * 0.5 + wid * i as f32 / teeth as f32;
            let x = len * 0.5 + if i % 2 == 0 { 0.0 } else { tooth };
            poly.push(to_world(x, y));
        }
        poly.push(to_world(-len * 0.5, wid * 0.5));
        for i in (0..=teeth).rev() {
            let y = -wid * 0.5 + wid * i as f32 / teeth as f32;
            let x = -len * 0.5 - if i % 2 == 0 { 0.0 } else { tooth };
            poly.push(to_world(x, y));
        }
        self.soft_poly(
            &poly,
            Color32::from_black_alpha(28),
            (0.0, 0.006 * u),
            0.014 * u,
        );
        self.fill(std::slice::from_ref(&poly), with_alpha(colour, 0.50));
        self.stroke(
            &[poly],
            with_alpha(darken(colour, 0.22), 0.28),
            self.hair(0.0),
        );
    }

    /// The scalloped outline of the stamp paper.
    fn stamp_outline(&self) -> Vec<Pt> {
        let o = self.metrics.outer;
        let u = self.u();
        if !(o.width().is_finite()
            && o.height().is_finite()
            && o.width() > 0.0
            && o.height() > 0.0
            && o.min.x.is_finite()
            && o.min.y.is_finite()
            && u.is_finite()
            && u > 0.0)
        {
            return Vec::new();
        }
        let r = 0.02 * u;
        let pitch = (0.055 * u).max(1e-3);
        let sides = [
            (
                pos2(o.min.x, o.min.y),
                vec2(1.0, 0.0),
                vec2(0.0, 1.0),
                o.width(),
            ),
            (
                pos2(o.max.x, o.min.y),
                vec2(0.0, 1.0),
                vec2(-1.0, 0.0),
                o.height(),
            ),
            (
                pos2(o.max.x, o.max.y),
                vec2(-1.0, 0.0),
                vec2(0.0, -1.0),
                o.width(),
            ),
            (
                pos2(o.min.x, o.max.y),
                vec2(0.0, -1.0),
                vec2(1.0, 0.0),
                o.height(),
            ),
        ];
        let counts = sides.map(|(_, _, _, len)| {
            let usable = (len - 4.0 * r).max(0.0);
            ((usable / pitch).floor() as usize).clamp(1, MAX_REPEATS)
        });
        let total_scallops: usize = counts.iter().sum();
        let desired_steps = if r * self.ppp <= 20.0 {
            10
        } else {
            super::ellipse_segment_count(r * self.ppp) / 2
        };
        let max_steps = (MAX_STAMP_VERTICES / total_scallops.max(1))
            .saturating_sub(1)
            .clamp(4, 24);
        let arc_steps = desired_steps.min(max_steps);
        let mut out: Vec<Pt> = Vec::with_capacity(4 + total_scallops * (arc_steps + 1));
        for ((start, along, inward, len), n) in sides.into_iter().zip(counts) {
            let usable = (len - 4.0 * r).max(0.0);
            let step = usable / n as f32;
            out.push((start.x, start.y));
            for i in 0..n {
                let centre = start + along * (2.0 * r + step * (i as f32 + 0.5));
                for k in 0..=arc_steps {
                    let a = std::f32::consts::PI * k as f32 / arc_steps as f32;
                    let p = centre - along * (r * a.cos()) + inward * (r * a.sin());
                    out.push((p.x, p.y));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::picture_fx::MAX_OUTLINE_EDGES;

    fn stamp_outline_and_paint(rect: Rect, thickness: f32, ppp: f32) -> Vec<Pt> {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let frame = ResolvedFrame {
            kind: FrameKind::Stamp,
            color: None,
            accent: None,
            thickness,
            seed: 1,
        };
        let mut outline = Vec::new();
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 480.0))),
                ..Default::default()
            },
            |ui| {
                let fp = FramePainter::new(ui.painter(), &frame, rect, Color32::BLUE, false, 1.0);
                outline = fp.stamp_outline();
                let mask = fp.mask(None);
                fp.behind(&mask);
                fp.front(&mask);
            },
        );
        output.drop_without_applying_deltas();
        outline
    }

    #[test]
    fn m100_s12_stamp_outline_stays_smooth_and_bounded_on_hostile_sizes() {
        let large = Rect::from_min_size(pos2(0.0, 0.0), vec2(843.0, 720.0));
        let normal = stamp_outline_and_paint(large, 1.0, 1.0);
        let hidpi = stamp_outline_and_paint(large, 1.0, 2.0);
        assert!(
            hidpi.len() > normal.len(),
            "HiDPI stamp outline should scale up scallop detail ({} vs {})",
            hidpi.len(),
            normal.len()
        );
        assert!(hidpi.len() <= MAX_OUTLINE_EDGES);

        for (rect, thickness, ppp) in [
            (
                Rect::from_min_size(pos2(100.0, 100.0), vec2(99_999.0, 99_999.0)),
                1.0,
                2.0,
            ),
            (
                Rect::from_min_size(pos2(0.0, 0.0), vec2(1_000_000.0, 100_000.0)),
                1.0,
                2.0,
            ),
            (
                Rect::from_min_size(pos2(0.0, 0.0), vec2(1_000_000.0, 100_000.0)),
                0.25,
                2.0,
            ),
        ] {
            let outline = stamp_outline_and_paint(rect, thickness, ppp);
            assert!(
                !outline.is_empty() && outline.len() <= MAX_OUTLINE_EDGES,
                "stamp outline vertex count {} must be in 1..={MAX_OUTLINE_EDGES} for {rect:?}",
                outline.len()
            );
            assert!(
                outline.iter().all(|(x, y)| x.is_finite() && y.is_finite()),
                "stamp outline produced non-finite points for {rect:?}"
            );
        }
        for bad in [
            Rect::from_min_size(pos2(0.0, 0.0), vec2(0.0, 100.0)),
            Rect::from_min_size(pos2(f32::NAN, 0.0), vec2(100.0, 100.0)),
            Rect::from_min_size(pos2(0.0, 0.0), vec2(f32::INFINITY, 100.0)),
        ] {
            let outline = stamp_outline_and_paint(bad, 1.0, 2.0);
            assert!(
                outline.is_empty(),
                "degenerate rect {bad:?} should be empty"
            );
        }
    }
}
