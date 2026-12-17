//! Geometry of the designer picture frames (M83), shared by the painter, the editor's
//! crop mode and hit-testing, and the tests.
//!
//! Everything here is pure: sizes are fractions of `m`, the smaller side of the frame,
//! times the frame's thickness, so the same function gives the same layout in slide
//! pixels and in screen points (only the scale differs). The content rectangle, where the
//! picture is drawn, is never smaller than 40 % of the frame on either axis: when the
//! decoration would need more room than that, the whole frame thins instead.

use coursecraft_course::{FrameKind, clamp_frame_thickness};
use egui::{Rect, pos2};

use crate::shape_geometry::Pt;

/// The content rectangle keeps at least this fraction of the frame on each axis.
pub const MIN_CONTENT_FRACTION: f32 = 0.4;

/// The most points a seeded outline (torn paper, blob) is made of.
const MAX_OUTLINE_POINTS: usize = 400;

/// Where a frame puts the picture, and the unit its decoration is sized in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameMetrics {
    /// The rectangle the picture is drawn into.
    pub content: Rect,
    /// `min(w, h) * thickness * thinning`: one "m" of the design table.
    pub unit: f32,
    /// The whole frame rectangle, as given.
    pub outer: Rect,
}

fn usable(rect: Rect) -> bool {
    [rect.min.x, rect.min.y, rect.max.x, rect.max.y]
        .iter()
        .all(|v| v.is_finite())
        && rect.width() > 0.0
        && rect.height() > 0.0
}

/// Insets `[left, top, right, bottom]` of the content rectangle, in units of `m * thickness`.
#[must_use]
fn insets(kind: FrameKind, landscape: bool) -> [f32; 4] {
    match kind {
        FrameKind::InstantPhoto => [0.05, 0.05, 0.05, 0.18],
        FrameKind::GalleryMat => [0.11, 0.11, 0.11, 0.11],
        FrameKind::TapeCorners => [0.03, 0.03, 0.03, 0.03],
        FrameKind::PhotoStack => [0.11, 0.11, 0.11, 0.11],
        FrameKind::OffsetBlock => [0.0, 0.0, 0.06, 0.06],
        FrameKind::GradientRing => [0.055, 0.055, 0.055, 0.055],
        FrameKind::Sticker => [0.045, 0.045, 0.045, 0.045],
        FrameKind::BrowserWindow => [0.006, 0.075, 0.006, 0.006],
        FrameKind::Laptop => [0.07, 0.04, 0.07, 0.10],
        FrameKind::Phone if landscape => [0.05, 0.035, 0.05, 0.035],
        FrameKind::Phone => [0.035, 0.05, 0.035, 0.05],
        FrameKind::FilmStrip => [0.02, 0.12, 0.02, 0.12],
        FrameKind::Stamp => [0.075, 0.075, 0.075, 0.075],
        FrameKind::CornerBrackets => [0.03, 0.03, 0.03, 0.03],
        FrameKind::Neon => [0.075, 0.075, 0.075, 0.075],
        FrameKind::TornPaper => [0.07, 0.07, 0.07, 0.07],
        FrameKind::Blob => [0.02, 0.02, 0.07, 0.07],
        FrameKind::SoftCard => [0.0, 0.0, 0.0, 0.0],
        FrameKind::DoubleLine => [0.05, 0.05, 0.05, 0.05],
    }
}

/// The layout of `kind` in `rect` at `thickness`.
///
/// A rectangle with no area, or a non-finite one, comes back unchanged with a unit of 0.
#[must_use]
pub fn frame_metrics(kind: FrameKind, rect: Rect, thickness: f32) -> FrameMetrics {
    if !usable(rect) {
        return FrameMetrics {
            content: rect,
            unit: 0.0,
            outer: rect,
        };
    }
    let thickness = clamp_frame_thickness(thickness);
    let (w, h) = (rect.width(), rect.height());
    let m = w.min(h);
    let raw = m * thickness;
    let [l, t, r, b] = insets(kind, w > h);
    let (across, down) = ((l + r) * raw, (t + b) * raw);
    let room = 1.0 - MIN_CONTENT_FRACTION;
    let mut thin = 1.0_f32;
    let (box_rect, bw, bh) = if kind == FrameKind::GradientRing {
        (
            Rect::from_center_size(rect.center(), egui::vec2(m, m)),
            m,
            m,
        )
    } else {
        (rect, w, h)
    };
    if across > room * bw {
        thin = thin.min(room * bw / across);
    }
    if down > room * bh {
        thin = thin.min(room * bh / down);
    }
    let unit = raw * thin;
    let content = Rect::from_min_max(
        pos2(box_rect.min.x + l * unit, box_rect.min.y + t * unit),
        pos2(box_rect.max.x - r * unit, box_rect.max.y - b * unit),
    );
    FrameMetrics {
        content,
        unit,
        outer: rect,
    }
}

/// The rectangle a frame of `kind` leaves for the picture, inside `rect`.
///
/// This is the one place the content rectangle is worked out; crop mode, the alt-text
/// placeholder, the picture's border and the painter all call it.
#[must_use]
pub fn frame_content_rect(kind: FrameKind, rect: Rect, thickness: f32) -> Rect {
    frame_metrics(kind, rect, thickness).content
}

/// The frame rectangle whose content rectangle is `content`: the inverse of
/// [`frame_content_rect`], found by a few rounds of growing `content` by the insets the
/// current guess gives. Used when crop mode resizes the picture inside a frame.
#[must_use]
pub fn frame_outer_for_content(kind: FrameKind, content: Rect, thickness: f32) -> Rect {
    if !usable(content) {
        return content;
    }
    if kind == FrameKind::GradientRing {
        let side = content.width().min(content.height());
        let [l, _, r, _] = insets(kind, false);
        let frac = ((l + r) * clamp_frame_thickness(thickness)).min(1.0 - MIN_CONTENT_FRACTION);
        let outer_side = side / (1.0 - frac);
        if !outer_side.is_finite() || outer_side <= 0.0 {
            return content;
        }
        let outer = Rect::from_center_size(content.center(), egui::vec2(outer_side, outer_side));
        return if usable(outer) { outer } else { content };
    }
    let mut outer = content;
    for _ in 0..12 {
        let m = frame_metrics(kind, outer, thickness);
        let grown = Rect::from_min_max(
            pos2(
                content.min.x - (m.content.min.x - outer.min.x),
                content.min.y - (m.content.min.y - outer.min.y),
            ),
            pos2(
                content.max.x + (outer.max.x - m.content.max.x),
                content.max.y + (outer.max.y - m.content.max.y),
            ),
        );
        if !usable(grown) {
            break;
        }
        outer = grown;
    }
    outer
}

/// The furthest anything of a frame draws outside its rectangle (soft shadows and tape),
/// so the painter's clip can leave room for it.
#[must_use]
pub fn frame_overhang(rect: Rect, thickness: f32) -> f32 {
    if !usable(rect) {
        return 0.0;
    }
    rect.width().min(rect.height()) * clamp_frame_thickness(thickness) * 0.25
}

/// A hash of an object id that is the same on every run, platform and toolchain (FNV-1a).
#[must_use]
pub fn seed_for_id(id: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// A small deterministic generator (SplitMix64), so seeded shapes never change.
#[derive(Clone, Debug)]
pub struct Seeded(u64);

impl Seeded {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number in `0..1`.
    pub fn unit(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / (1u64 << 24) as f32
    }

    /// A number in `lo..hi`.
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// The jagged outline of a scrap of torn paper filling `paper`, clockwise from the top
/// left. `unit` sizes the tear: the edge wanders inward by up to `0.03 * unit`.
#[must_use]
pub fn torn_paper_outline(paper: Rect, unit: f32, seed: u64) -> Vec<Pt> {
    if !usable(paper) || !unit.is_finite() || unit <= 0.0 {
        return Vec::new();
    }
    let mut rng = Seeded::new(seed);
    let amp = 0.03 * unit;
    let step = (0.035 * unit).max(0.5);
    let side_points = |len: f32| -> usize {
        let n = (len / step).ceil();
        if n.is_finite() {
            (n as usize).clamp(4, MAX_OUTLINE_POINTS / 4)
        } else {
            4
        }
    };
    let mut out: Vec<Pt> = Vec::new();
    // Each side is a run of points whose inward offset is a blend of slow and fast noise.
    let mut side = |from: (f32, f32), to: (f32, f32), inward: (f32, f32), out: &mut Vec<Pt>| {
        let len = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
        let n = side_points(len);
        let phase = rng.range(0.0, std::f32::consts::TAU);
        let wave = rng.range(2.0, 4.0);
        for i in 0..n {
            let t = i as f32 / n as f32;
            // Corners stay mostly put so the scrap keeps its shape.
            let edge = (t.min(1.0 - t) * 6.0).min(1.0);
            let slow = 0.5 + 0.5 * (phase + t * wave * std::f32::consts::TAU).sin();
            let fast = rng.unit();
            let d = amp * (0.35 * slow + 0.65 * fast) * (0.25 + 0.75 * edge);
            out.push((
                from.0 + (to.0 - from.0) * t + inward.0 * d,
                from.1 + (to.1 - from.1) * t + inward.1 * d,
            ));
        }
    };
    let (a, b, c, d) = (
        (paper.min.x, paper.min.y),
        (paper.max.x, paper.min.y),
        (paper.max.x, paper.max.y),
        (paper.min.x, paper.max.y),
    );
    side(a, b, (0.0, 1.0), &mut out);
    side(b, c, (-1.0, 0.0), &mut out);
    side(c, d, (0.0, -1.0), &mut out);
    side(d, a, (1.0, 0.0), &mut out);
    out
}

/// A smooth closed blob inside the ellipse that fills `rect`, as a polygon.
///
/// The radius varies by a few harmonics seeded from `seed`, normalised so the blob
/// reaches the ellipse at its widest and never dips below about 80 % of it.
#[must_use]
pub fn blob_outline(rect: Rect, seed: u64) -> Vec<Pt> {
    blob_outline_with_detail(rect, seed, 1.0)
}

/// Seeded blob sampled at the given physical pixels per point.
#[must_use]
pub fn blob_outline_with_detail(rect: Rect, seed: u64, ppp: f32) -> Vec<Pt> {
    if !usable(rect) {
        return Vec::new();
    }
    let mut rng = Seeded::new(seed);
    let harmonics: [(f32, f32, f32); 3] = [
        (
            2.0,
            rng.range(0.03, 0.07),
            rng.range(0.0, std::f32::consts::TAU),
        ),
        (
            3.0,
            rng.range(0.03, 0.07),
            rng.range(0.0, std::f32::consts::TAU),
        ),
        (
            5.0,
            rng.range(0.01, 0.03),
            rng.range(0.0, std::f32::consts::TAU),
        ),
    ];
    let n =
        crate::shape_geometry::ellipse_segment_count(rect.width().max(rect.height()) * ppp).max(96);
    let radii: Vec<f32> = (0..n)
        .map(|i| {
            let theta = i as f32 / n as f32 * std::f32::consts::TAU;
            1.0 + harmonics
                .iter()
                .map(|(k, a, phase)| a * (k * theta + phase).cos())
                .sum::<f32>()
        })
        .collect();
    let peak = radii.iter().copied().fold(f32::MIN, f32::max).max(1e-3);
    let centre = rect.center();
    let (rx, ry) = (rect.width() * 0.5, rect.height() * 0.5);
    radii
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let theta = i as f32 / n as f32 * std::f32::consts::TAU;
            let k = (r / peak).clamp(0.0, 1.0);
            (
                centre.x + rx * k * theta.cos(),
                centre.y + ry * k * theta.sin(),
            )
        })
        .collect()
}
